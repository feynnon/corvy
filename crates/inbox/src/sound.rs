//! Turns a recording into the format a network takes for a voice message.
//! The encoders are the ones in macOS, so nothing has to be installed; Ogg,
//! which macOS doesn't write in all its versions, is put together here.

use anyhow::{ensure, Result};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::{heard, ocr};

/// Everything is recorded and encoded with one channel at this rate.
pub const RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    /// Opus in Ogg: WhatsApp and Telegram.
    Opus,
    /// AAC with ADTS headers: Signal.
    Aac,
    /// AAC in an MPEG-4 file: Slack, Messenger, Instagram.
    M4a,
}

impl Format {
    pub fn mime(self) -> &'static str {
        match self {
            Format::Opus => "audio/ogg; codecs=opus",
            Format::Aac => "audio/aac",
            Format::M4a => "audio/mp4",
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            Format::Opus => "ogg",
            Format::Aac => "aac",
            Format::M4a => "m4a",
        }
    }
}

/// How many bars a waveform has. WhatsApp's own have 64.
const BARS: usize = 64;

/// How loud a stretch of sound is, 0 to 100: 60 dB below the loudest there can
/// be is 0. Speech comes to 50 to 80 this way, as in WhatsApp's own waveforms.
pub fn loudness(decibels: f32) -> u32 {
    ((decibels + 60.0) / 60.0 * 100.0).clamp(0.0, 100.0) as u32
}

/// Seconds and waveform of a sound file.
pub fn measure(file: &Path) -> Result<(f64, Vec<u32>)> {
    // Loudness per hundredth of a second, then as many bars as there are.
    const STEP: usize = RATE as usize / 100;
    let mut frames = 0usize;
    let mut steps: Vec<f32> = Vec::new();
    let (mut sum, mut n) = (0f32, 0usize);
    os::read(file, |samples| {
        frames += samples.len();
        for s in samples {
            sum += s * s;
            n += 1;
            if n == STEP {
                steps.push(sum / STEP as f32);
                (sum, n) = (0.0, 0);
            }
        }
        Ok(())
    })?;
    if steps.is_empty() {
        steps.push(sum / n.max(1) as f32);
    }
    let bars = BARS.min(steps.len());
    let wave = (0..bars)
        .map(|i| {
            let part = &steps[i * steps.len() / bars..(i + 1) * steps.len() / bars];
            let mean = part.iter().sum::<f32>() / part.len() as f32;
            loudness(10.0 * mean.max(1e-9).log10())
        })
        .collect();
    Ok((frames as f64 / RATE as f64, wave))
}

/// Writes `from` in `format` to the file `to`, for this user alone.
pub fn encode(from: &Path, format: Format, to: &Path) -> Result<()> {
    if format == Format::Opus {
        let scratch = to.with_extension("caf");
        let packets = os::write_as(from, format, &scratch).and_then(|()| os::packets(&scratch));
        let _ = std::fs::remove_file(&scratch);
        let (packets, skip, frames) = packets?;
        std::fs::write(to, ogg(&packets, skip, frames))?;
    } else {
        os::write_as(from, format, to)?;
    }
    Ok(std::fs::set_permissions(to, std::fs::Permissions::from_mode(0o600))?)
}

/// The longest sound that is read whole, in seconds: no network takes a longer voice
/// message.
const LONGEST: usize = 3600;

/// Where macOS says what decodes the formats of voice messages. The rest is closed as it
/// is for the program that writes them down (speech.rs).
const DECODERS: &str = r#"(allow mach-lookup (global-name "com.apple.audio.AudioComponentRegistrar"))
(deny sysctl-read (sysctl-name-prefix "kern.proc"))
(deny process-info*)
(allow process-info* (target self))
(deny mach-lookup (global-name "com.apple.trustd") (global-name "com.apple.trustd.agent")
  (global-name "com.apple.cfprefsd.agent") (global-name "com.apple.cfprefsd.daemon") (local-name "com.apple.cfprefsd.agent"))"#;

/// A sound from someone else, like one that was recorded here. It is read in the
/// sandbox (ocr.rs), in a process of its own that can reach nothing, and written
/// anew from its samples: nothing else that is in the file comes along. `program`
/// is this one or `inbox`.
pub fn plain(program: &Path, sound: &[u8]) -> Result<Vec<u8>> {
    // A second more, so that one that is too long can be told from one that fits.
    let most = 44 + 2 * RATE as u64 * (LONGEST as u64 + 1);
    let wav = ocr::ask(ocr::in_sandbox_with(program, DECODERS)?, &["sound-plain"], sound, most)?;
    let says = wav.get(40..44).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize);
    ensure!(says.is_some_and(|n| n > 0 && n + 44 == wav.len()), "the sound is not complete");
    Ok(wav)
}

/// `inbox sound-plain`: the sound on stdin as a WAV file on stdout. The window's
/// own program answers to it too.
pub fn answer() -> Result<()> {
    let samples = heard::sound::samples(&ocr::given_in_sandbox()?, RATE as usize, LONGEST)?;
    Ok(std::io::stdout().lock().write_all(&wav(&samples))?)
}

/// Puts a recording right that wasn't finished, because the Mac or Corvy went
/// down in the middle of it: its head doesn't say then how much there is. The
/// sound is the last part of the file. False if there is no sound in it; what
/// can't be read, or not be written, is an error and may well have one.
pub fn mend(wav: &Path) -> Result<bool> {
    const HEAD: u64 = 64 << 10; // less than any recording that was meant
    let file = match std::fs::File::open(wav) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        file => file?,
    };
    let size = file.metadata()?.len();
    let mut start = Vec::new();
    file.take(HEAD).read_to_end(&mut start)?;
    let number = |at: usize| Some(u32::from_le_bytes(start.get(at..at + 4)?.try_into().ok()?));
    let mut at = 12;
    while start.get(at..at + 4).is_some_and(|name| name != b"data") {
        at += 8 + (number(at + 4).unwrap_or(0) as usize).next_multiple_of(2);
    }
    if number(at + 4).is_none() {
        ensure!(size <= HEAD, "its beginning is damaged");
        return Ok(false);
    }
    for (place, long) in [(4, size - 8), (at + 4, size.saturating_sub(at as u64 + 8))] {
        let long = u32::try_from(long)?;
        // One that is right already needs no room on a full disk.
        if number(place) != Some(long) {
            let mut file = std::fs::OpenOptions::new().write(true).open(wav)?;
            file.seek(SeekFrom::Start(place as u64))?;
            file.write_all(&long.to_le_bytes())?;
        }
    }
    Ok(true)
}

/// A sound file with one channel of 16-bit samples.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for s in samples {
        out.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// All of a sound file as samples.
pub fn samples(file: &Path) -> Result<Vec<f32>> {
    let mut all = Vec::new();
    os::read(file, |s| {
        all.extend_from_slice(s);
        Ok(())
    })?;
    Ok(all)
}

/// Samples in one Opus packet: 20 ms.
const PACKET: u32 = RATE / 50;

/// Opus packets as an Ogg file (RFC 3533 and RFC 7845). `skip`: how many
/// samples the encoder put before the sound; `frames`: how long that is.
fn ogg(packets: &[Vec<u8>], skip: u16, frames: u64) -> Vec<u8> {
    let mut head = b"OpusHead\x01\x01".to_vec(); // version, channels
    head.extend(skip.to_le_bytes());
    head.extend(RATE.to_le_bytes());
    head.extend([0, 0, 0]); // no gain, one stream
    let mut tags = b"OpusTags".to_vec();
    let vendor = b"CoreAudio";
    tags.extend((vendor.len() as u32).to_le_bytes());
    tags.extend(vendor);
    tags.extend(0u32.to_le_bytes());

    const FIRST: u8 = 2;
    const LAST: u8 = 4;
    let mut out = Vec::new();
    page(&mut out, FIRST, 0, 0, &[&head]);
    page(&mut out, 0, 0, 1, &[&tags]);
    // A second of sound on each page.
    let pages: Vec<&[Vec<u8>]> = packets.chunks(50).collect();
    let mut at = 0u64;
    for (i, p) in pages.iter().enumerate() {
        at += p.len() as u64 * PACKET as u64;
        let last = i + 1 == pages.len();
        // The last page says where the sound ends, inside its last packet.
        let end = if last { at.min(skip as u64 + frames) } else { at };
        let parts: Vec<&[u8]> = p.iter().map(|x| x.as_slice()).collect();
        page(&mut out, if last { LAST } else { 0 }, end, i as u32 + 2, &parts);
    }
    out
}

fn page(out: &mut Vec<u8>, flags: u8, at: u64, number: u32, packets: &[&[u8]]) {
    let start = out.len();
    out.extend(b"OggS\0");
    out.push(flags);
    out.extend(at.to_le_bytes());
    out.extend(1u32.to_le_bytes()); // the only stream in the file
    out.extend(number.to_le_bytes());
    out.extend([0; 4]); // the checksum, below
    let sizes: Vec<u8> = packets
        .iter()
        .flat_map(|p| std::iter::repeat_n(255, p.len() / 255).chain([(p.len() % 255) as u8]))
        .collect();
    out.push(sizes.len() as u8);
    out.extend(&sizes);
    for p in packets {
        out.extend(*p);
    }
    let sum = checksum(&out[start..]);
    out[start + 22..start + 26].copy_from_slice(&sum.to_le_bytes());
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |sum, b| {
        (0..8).fold(sum ^ (*b as u32) << 24, |s, _| if s >> 31 == 1 { s << 1 ^ 0x04c1_1db7 } else { s << 1 })
    })
}

#[cfg(target_os = "macos")]
mod os {
    use super::{Format, PACKET, RATE};
    use anyhow::{anyhow, bail, Context, Result};
    use objc2_audio_toolbox as at;
    use objc2_core_audio_types::{
        kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM, kAudioFormatMPEG4AAC,
        kAudioFormatOpus, AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioStreamPacketDescription,
    };
    use objc2_core_foundation::{CFRetained, CFURL};
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr::{null, null_mut, NonNull};

    /// Samples handled at once: a second.
    const CHUNK: usize = RATE as usize;

    fn check(status: i32, what: &str) -> Result<()> {
        match status {
            0 => Ok(()),
            s => bail!("{what} failed ({s})"),
        }
    }

    fn url(file: &Path) -> Result<CFRetained<CFURL>> {
        CFURL::from_file_path(file).ok_or_else(|| anyhow!("not a file name"))
    }

    fn pointer<T>(x: &mut T) -> NonNull<T> {
        NonNull::from(x)
    }

    /// What we read and write: one channel of 32-bit samples.
    fn plain() -> AudioStreamBasicDescription {
        AudioStreamBasicDescription {
            mSampleRate: RATE as f64,
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
            mBytesPerPacket: 4,
            mFramesPerPacket: 1,
            mBytesPerFrame: 4,
            mChannelsPerFrame: 1,
            mBitsPerChannel: 32,
            mReserved: 0,
        }
    }

    fn list(samples: &mut [f32]) -> AudioBufferList {
        AudioBufferList {
            mNumberBuffers: 1,
            mBuffers: [AudioBuffer {
                mNumberChannels: 1,
                mDataByteSize: size_of_val(samples) as u32,
                mData: samples.as_mut_ptr().cast(),
            }],
        }
    }

    /// An open sound file that converts to or from plain samples.
    struct File(at::ExtAudioFileRef);

    impl File {
        fn set<T>(&self, what: at::ExtAudioFilePropertyID, value: &T) -> Result<()> {
            // SAFETY: the size is the value's own; it is only read.
            let status = unsafe {
                at::ExtAudioFileSetProperty(self.0, what, size_of::<T>() as u32, NonNull::from(value).cast())
            };
            check(status, "setting up the sound")
        }

        /// Closing a file that is written finishes it, so that can fail too.
        fn close(self) -> Result<()> {
            let file = std::mem::ManuallyDrop::new(self);
            // SAFETY: disposed of once, because the drop is skipped.
            check(unsafe { at::ExtAudioFileDispose(file.0) }, "finishing the sound file")
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            // SAFETY: open since it was made, closed only here or in `close`.
            unsafe { at::ExtAudioFileDispose(self.0) };
        }
    }

    pub fn read(file: &Path, mut each: impl FnMut(&[f32]) -> Result<()>) -> Result<()> {
        let mut raw: at::ExtAudioFileRef = null_mut();
        // SAFETY: both pointers are valid for the call.
        check(unsafe { at::ExtAudioFileOpenURL(&*url(file)?, pointer(&mut raw)) }, "opening the recording")?;
        let from = File(raw);
        from.set(at::kExtAudioFileProperty_ClientDataFormat, &plain())?;
        let mut samples = vec![0f32; CHUNK];
        loop {
            let mut n = CHUNK as u32;
            let mut buffers = list(&mut samples);
            // SAFETY: `buffers` points into `samples`, which has room for `n`.
            check(unsafe { at::ExtAudioFileRead(from.0, pointer(&mut n), pointer(&mut buffers)) }, "reading the recording")?;
            if n == 0 {
                return Ok(());
            }
            each(&samples[..n as usize])?;
        }
    }

    pub fn write_as(from: &Path, format: Format, to: &Path) -> Result<()> {
        let (kind, codec, rate, frames, bits) = match format {
            // Opus goes into a CAF first; `packets` takes it out again.
            Format::Opus => (at::kAudioFileCAFType, kAudioFormatOpus, RATE, PACKET, 32_000u32),
            Format::Aac => (at::kAudioFileAAC_ADTSType, kAudioFormatMPEG4AAC, 44_100, 1024, 48_000),
            Format::M4a => (at::kAudioFileM4AType, kAudioFormatMPEG4AAC, 44_100, 1024, 48_000),
        };
        let mut shape = AudioStreamBasicDescription {
            mSampleRate: rate as f64,
            mFormatID: codec,
            mFormatFlags: 0,
            mBytesPerPacket: 0,
            mFramesPerPacket: frames,
            mBytesPerFrame: 0,
            mChannelsPerFrame: 1,
            mBitsPerChannel: 0,
            mReserved: 0,
        };
        const REPLACE: u32 = 1;
        let mut raw: at::ExtAudioFileRef = null_mut();
        // SAFETY: all pointers are valid for the call; no layout is allowed.
        let status = unsafe {
            at::ExtAudioFileCreateWithURL(&*url(to)?, kind, pointer(&mut shape), null(), REPLACE, pointer(&mut raw))
        };
        check(status, "making the sound file")?;
        let file = File(raw);
        file.set(at::kExtAudioFileProperty_ClientDataFormat, &plain())?;
        let mut converter: at::AudioConverterRef = null_mut();
        let mut size = size_of::<at::AudioConverterRef>() as u32;
        // SAFETY: the converter belongs to `file` and is used while it is open.
        unsafe {
            let out = pointer(&mut converter).cast();
            check(
                at::ExtAudioFileGetProperty(file.0, at::kExtAudioFileProperty_AudioConverter, pointer(&mut size), out),
                "finding the encoder",
            )?;
            let bits = NonNull::from(&bits).cast();
            check(at::AudioConverterSetProperty(converter, at::kAudioConverterEncodeBitRate, 4, bits), "setting up the encoder")?;
        }
        // Tells the file that its encoder was changed.
        file.set(at::kExtAudioFileProperty_ConverterConfig, &null::<c_void>())?;
        read(from, |samples| {
            let mut samples = samples.to_vec();
            let mut buffers = list(&mut samples);
            // SAFETY: `buffers` points into `samples`; it is only read.
            let status = unsafe { at::ExtAudioFileWrite(file.0, samples.len() as u32, pointer(&mut buffers)) };
            check(status, "encoding the recording")
        })?;
        file.close()
    }

    /// The packets in a sound file, how many samples stand before the sound,
    /// and how many the sound has.
    pub fn packets(file: &Path) -> Result<(Vec<Vec<u8>>, u16, u64)> {
        struct Open(at::AudioFileID);
        impl Drop for Open {
            fn drop(&mut self) {
                // SAFETY: open since it was made, closed only here.
                unsafe { at::AudioFileClose(self.0) };
            }
        }
        fn get<T: Default>(file: &Open, what: at::AudioFilePropertyID) -> Result<T> {
            let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
            // SAFETY: `value` has room for `size` bytes and is plain numbers.
            let status = unsafe { at::AudioFileGetProperty(file.0, what, pointer(&mut size), pointer(&mut value).cast()) };
            check(status, "reading the encoded sound")?;
            Ok(value)
        }
        let mut raw: at::AudioFileID = null_mut();
        let read = at::AudioFilePermissions::ReadPermission;
        // SAFETY: both pointers are valid for the call.
        check(unsafe { at::AudioFileOpenURL(&*url(file)?, read, 0, pointer(&mut raw)) }, "opening the encoded sound")?;
        let from = Open(raw);
        let largest: u32 = get(&from, at::kAudioFilePropertyMaximumPacketSize)?;
        // Valid samples (8 bytes), then those before and after them (4 each).
        let table: [u32; 4] = get(&from, at::kAudioFilePropertyPacketTableInfo)?;
        let frames = table[0] as u64 | (table[1] as u64) << 32;
        let skip = u16::try_from(table[2]).context("an odd start of the sound")?;
        let mut out = Vec::new();
        let mut room = vec![0u8; largest as usize];
        loop {
            let (mut size, mut n) = (largest, 1u32);
            let mut about = AudioStreamPacketDescription { mStartOffset: 0, mVariableFramesInPacket: 0, mDataByteSize: 0 };
            // SAFETY: `room` has `size` bytes and `about` is one description.
            let status = unsafe {
                at::AudioFileReadPacketData(
                    from.0, false, pointer(&mut size), &mut about, out.len() as i64, pointer(&mut n), room.as_mut_ptr().cast(),
                )
            };
            // After the last packet there are none, or it says "end of file".
            const END: i32 = -39;
            if n == 0 || status == END {
                return Ok((out, skip, frames));
            }
            check(status, "reading the encoded sound")?;
            out.push(room[..size as usize].to_vec());
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    use super::Format;
    use anyhow::{bail, Result};
    use std::path::Path;

    pub fn read(_: &Path, _: impl FnMut(&[f32]) -> Result<()>) -> Result<()> {
        bail!("recording needs macOS")
    }
    pub fn write_as(_: &Path, _: Format, _: &Path) -> Result<()> {
        bail!("recording needs macOS")
    }
    pub fn packets(_: &Path) -> Result<(Vec<Vec<u8>>, u16, u64)> {
        bail!("recording needs macOS")
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// `seconds` of a tone that gets louder.
    fn tone(seconds: f32) -> Vec<f32> {
        let n = (seconds * RATE as f32) as usize;
        (0..n).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * i as f32 / n as f32).collect()
    }

    /// The pages of an Ogg file: flags, position and packets.
    fn pages(mut file: &[u8]) -> Vec<(u8, u64, Vec<Vec<u8>>)> {
        let mut out = vec![];
        while !file.is_empty() {
            assert_eq!(&file[..5], b"OggS\0");
            let sizes = &file[27..27 + file[26] as usize];
            let (head, len) = (27 + sizes.len(), sizes.iter().map(|s| *s as usize).sum::<usize>());
            let mut whole = file[..head + len].to_vec();
            let sum = u32::from_le_bytes(whole[22..26].try_into().unwrap());
            whole[22..26].fill(0);
            assert_eq!(checksum(&whole), sum, "the checksum fits");
            let (mut packets, mut packet, mut at) = (vec![], vec![], head);
            for s in sizes {
                packet.extend(&file[at..at + *s as usize]);
                at += *s as usize;
                if *s < 255 {
                    packets.push(std::mem::take(&mut packet));
                }
            }
            out.push((file[5], u64::from_le_bytes(file[6..14].try_into().unwrap()), packets));
            file = &file[head + len..];
        }
        out
    }

    #[test]
    fn the_checksum_is_the_one_ogg_uses() {
        // CRC-32 with 0x04c11db7, nothing reflected, starting at 0.
        assert_eq!(checksum(b"123456789"), 0x89a1_897f);
    }

    #[test]
    fn a_recording_becomes_opus_in_ogg_of_the_same_length() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("a.wav");
        std::fs::write(&from, wav(&tone(2.5))).unwrap();
        let to = dir.path().join("ready");
        encode(&from, Format::Opus, &to).unwrap();
        let bytes = std::fs::read(&to).unwrap();
        let pages = pages(&bytes);
        assert_eq!((pages[0].0, pages.last().unwrap().0), (2, 4), "a first and a last page");
        let head = &pages[0].2[0];
        assert!(head.starts_with(b"OpusHead\x01\x01") && head.len() == 19);
        assert!(pages[1].2[0].starts_with(b"OpusTags"));
        let skip = u16::from_le_bytes([head[10], head[11]]) as u64;
        assert_eq!(pages.last().unwrap().1 - skip, 120_000, "2.5 seconds");
        let packets: usize = pages[2..].iter().map(|p| p.2.len()).sum();
        assert!((125..=128).contains(&packets), "20 ms each: {packets}");
        assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "nothing else is left");
    }

    #[test]
    fn aac_can_be_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("a.wav");
        std::fs::write(&from, wav(&tone(2.0))).unwrap();
        for format in [Format::Aac, Format::M4a] {
            let back = dir.path().join(format!("b.{}", format.ending()));
            encode(&from, format, &back).unwrap();
            let bytes = std::fs::read(&back).unwrap();
            match format {
                Format::Aac => assert!(bytes[0] == 0xff && bytes[1] & 0xf0 == 0xf0 && bytes.len() < 20_000, "ADTS, small"),
                _ => assert_eq!(&bytes[4..8], b"ftyp"),
            }
            let (seconds, wave) = measure(&back).unwrap();
            assert!((1.9..2.2).contains(&seconds), "{seconds}");
            assert!(wave[60] > wave[4], "it gets louder");
        }
    }

    #[test]
    fn the_waveform_shows_how_loud_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.wav");
        let mut sound = vec![0.0; RATE as usize];
        sound.extend(tone(1.0).iter().map(|_| 0.5));
        std::fs::write(&file, wav(&sound)).unwrap();
        let (seconds, wave) = measure(&file).unwrap();
        assert_eq!((seconds, wave.len()), (2.0, 64));
        assert_eq!((wave[0], wave[31]), (0, 0));
        assert!((88..=90).contains(&wave[40]), "6 dB below the loudest: {}", wave[40]);
        // Shorter than a hundredth of a second.
        std::fs::write(&file, wav(&[0.5; 100])).unwrap();
        assert_eq!(measure(&file).unwrap().1.len(), 1);
        assert!(measure(&dir.path().join("none.wav")).is_err());
    }

    #[test]
    fn a_recording_that_was_cut_off_is_whole_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.wav");
        // As macOS writes it: a part that only fills up, before the sound.
        let mut bytes = wav(&tone(2.0));
        let filler = [b"FLLR".as_slice(), &4000u32.to_le_bytes(), &[0; 4000]].concat();
        bytes.splice(36..36, filler);
        let whole = bytes.clone();
        bytes[4..8].fill(0);
        bytes[4048..4052].fill(0);
        std::fs::write(&file, &bytes).unwrap();
        assert!(mend(&file).unwrap());
        assert_eq!(measure(&file).unwrap().0, 2.0);
        // One that is whole stays as it is.
        let mended = std::fs::read(&file).unwrap();
        let may = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        may(0o400);
        assert!(mend(&file).unwrap(), "and nothing is written");
        assert!(std::fs::read(&file).unwrap() == mended && mended[4048..] == whole[4048..]);
        // No sound in it: that is nothing. Anything else may well be a recording.
        may(0o000);
        assert!(mend(&file).is_err());
        may(0o600);
        for odd in [&b""[..], b"RIFF", &bytes[..40], &[0; 200]] {
            std::fs::write(&file, odd).unwrap();
            assert!(!mend(&file).unwrap());
        }
        std::fs::write(&file, vec![0; 200_000]).unwrap();
        assert!(mend(&file).unwrap_err().to_string().contains("damaged"));
        assert!(!mend(&dir.path().join("none.wav")).unwrap());
    }
}
