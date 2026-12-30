//! Opus in Ogg is what most voice messages are. Not every macOS that Corvy runs
//! on opens Ogg files, but all of them know Opus, and Apple's own container for
//! it, CAF. So the packets are taken out of the one and put into the other.

use anyhow::{bail, ensure, Context, Result};

/// Opus counts time in samples of this rate, whatever was recorded.
const RATE: u32 = 48_000;

struct Opus {
    channels: u8,
    /// Samples before the sound begins.
    skip: u16,
    packets: Vec<Vec<u8>>,
}

/// A sound file for macOS out of one with Opus in Ogg. None if it is something else.
pub fn as_caf(file: &[u8]) -> Result<Option<Vec<u8>>> {
    if !file.starts_with(b"OggS") {
        return Ok(None);
    }
    read(file).and_then(|o| o.map(|o| caf(&o)).transpose())
}

/// The packets of the first stream in the file (RFC 3533, RFC 7845).
fn read(mut file: &[u8]) -> Result<Option<Opus>> {
    let (mut packets, mut open, mut stream) = (Vec::new(), Vec::new(), None);
    // Cut off in the middle: what came is a sound too.
    while let Some((head, rest)) = file.split_at_checked(27) {
        if !head.starts_with(b"OggS") {
            break;
        }
        let serial = &head[14..18];
        let Some((sizes, mut body)) = rest.split_at_checked(head[26] as usize) else { break };
        let ours = *stream.get_or_insert(serial) == serial;
        for &size in sizes {
            let Some((part, more)) = body.split_at_checked(size as usize) else { return finish(packets) };
            body = more;
            if ours {
                open.extend_from_slice(part);
                // 255: it goes on in the next one.
                if size < 255 {
                    packets.push(std::mem::take(&mut open));
                }
            }
        }
        file = body;
    }
    finish(packets)
}

fn finish(mut packets: Vec<Vec<u8>>) -> Result<Option<Opus>> {
    let Some(head) = packets.first() else { bail!("an Ogg file without anything in it") };
    if !head.starts_with(b"OpusHead") {
        return Ok(None);
    }
    ensure!(head.len() >= 19 && matches!(head[9], 1 | 2), "an odd kind of Opus");
    let (channels, skip) = (head[9], u16::from_le_bytes([head[10], head[11]]));
    // The second one has the names of who made it.
    packets.drain(..packets.len().min(2));
    packets.retain(|p| !p.is_empty());
    Ok(Some(Opus { channels, skip, packets }))
}

/// How many samples a packet holds (RFC 6716, 3.1).
fn length(packet: &[u8]) -> Result<u32> {
    let kind = *packet.first().context("an empty packet")?;
    let one = match kind >> 3 {
        k @ 0..12 => [480, 960, 1920, 2880][k as usize % 4],
        k @ 12..16 => [480, 960][k as usize % 2],
        k => [120, 240, 480, 960][k as usize % 4],
    };
    let frames = match kind & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => *packet.get(1).context("a packet that was cut off")? as u32 & 63,
    };
    let all = one * frames;
    ensure!((120..=5760).contains(&all), "an odd packet");
    Ok(all)
}

/// Core Audio Format: a header, then chunks with a name and a size, all numbers
/// with the largest part first.
fn caf(opus: &Opus) -> Result<Vec<u8>> {
    let lengths = opus.packets.iter().map(|p| length(p)).collect::<Result<Vec<_>>>()?;
    // The file says it once if all are the same, or else for each.
    let same = lengths.first().copied().filter(|first| lengths.iter().all(|l| l == first));
    let all: i64 = lengths.iter().map(|&l| l as i64).sum();
    let skip = (opus.skip as i64).min(all);

    let mut out = b"caff\0\x01\0\0".to_vec();
    let chunk = |out: &mut Vec<u8>, name: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(name);
        out.extend_from_slice(&(body.len() as i64).to_be_bytes());
        out.extend_from_slice(body);
    };
    let mut about = (RATE as f64).to_be_bytes().to_vec();
    about.extend_from_slice(b"opus");
    for n in [0, 0, same.unwrap_or(0), opus.channels as u32, 0] {
        about.extend_from_slice(&n.to_be_bytes()); // flags, bytes and samples in a packet, channels, bits
    }
    chunk(&mut out, b"desc", &about);

    let mut table = Vec::new();
    table.extend_from_slice(&(opus.packets.len() as i64).to_be_bytes());
    table.extend_from_slice(&(all - skip).to_be_bytes());
    table.extend_from_slice(&(skip as i32).to_be_bytes());
    table.extend_from_slice(&0i32.to_be_bytes());
    for (packet, length) in opus.packets.iter().zip(&lengths) {
        number(&mut table, packet.len() as u32);
        if same.is_none() {
            number(&mut table, *length);
        }
    }
    chunk(&mut out, b"pakt", &table);

    let mut data = 0u32.to_be_bytes().to_vec(); // how often it was edited
    data.extend(opus.packets.iter().flatten());
    chunk(&mut out, b"data", &data);
    Ok(out)
}

/// Seven bits a byte, and the highest says that more follow.
fn number(out: &mut Vec<u8>, n: u32) {
    for shift in [28, 21, 14, 7] {
        if n >> shift > 0 {
            out.push((n >> shift) as u8 & 127 | 128);
        }
    }
    out.push(n as u8 & 127);
}

#[cfg(test)]
mod tests {
    use super::*;

    const TONE: &[u8] = include_bytes!("../../inbox/tests/tone.ogg");

    #[test]
    fn a_voice_message_is_taken_apart() {
        let opus = read(TONE).unwrap().unwrap();
        assert_eq!(opus.channels, 1);
        let all: u32 = opus.packets.iter().map(|p| length(p).unwrap()).sum();
        let second = all - opus.skip as u32;
        assert!((RATE..RATE + RATE / 10).contains(&second), "{second}");
    }

    #[test]
    fn numbers_as_caf_writes_them() {
        for (n, bytes) in [(0, &[0u8][..]), (127, &[127]), (128, &[129, 0]), (1275, &[137, 123]), (16384, &[129, 128, 0])] {
            let mut out = Vec::new();
            number(&mut out, n);
            assert_eq!(out, bytes);
        }
    }

    // Whatever a stranger sends: an error or a sound, never a crash.
    #[test]
    fn broken_files_do_no_harm() {
        assert!(as_caf(b"ID3 something else").unwrap().is_none());
        assert!(as_caf(b"OggS").is_err());
        for end in 0..TONE.len() {
            let _ = as_caf(&TONE[..end]);
        }
        for at in 0..TONE.len() {
            for with in [0, 1, 127, 255] {
                let mut file = TONE.to_vec();
                file[at] = with;
                let _ = as_caf(&file);
            }
        }
    }
}
