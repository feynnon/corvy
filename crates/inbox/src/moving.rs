//! Pictures that move, GIF and WebP, without what is written into them beside
//! the picture: drawn anew like the others (picture.rs) they would stand still.
//! Only the parts that make up the picture are kept, so a kind of note nobody
//! thought of here doesn't come along either.

use anyhow::{bail, ensure, Context, Result};

/// The picture with nothing but its pictures.
pub fn bare(picture: &[u8]) -> Result<Vec<u8>> {
    if picture.starts_with(b"GIF8") {
        gif(picture)
    } else {
        webp(picture)
    }
}

/// One part after the other: name, length, content, and a byte to make it even.
fn webp(picture: &[u8]) -> Result<Vec<u8>> {
    ensure!(picture.starts_with(b"RIFF") && picture.get(8..12) == Some(b"WEBP"), "not a WebP");
    let parts = parts(&picture[12..], &[b"VP8X", b"ICCP", b"ANIM", b"ANMF"])?;
    ensure!(!parts.is_empty(), "an empty WebP");
    let long = u32::try_from(parts.len() + 4)?;
    Ok([b"RIFF", long.to_le_bytes().as_slice(), b"WEBP", &parts].concat())
}

fn parts(mut bytes: &[u8], kept: &[&[u8; 4]]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let name: [u8; 4] = bytes.get(..4).context("a part without a name")?.try_into()?;
        let long = u32::from_le_bytes(bytes.get(4..8).context("a part without a length")?.try_into()?) as usize;
        let mut content = bytes.get(8..8 + long).context("a part that ends too early")?.to_vec();
        bytes = bytes.get(8 + long + long % 2..).unwrap_or_default();
        if !kept.contains(&&name) {
            continue;
        }
        match &name {
            // Its first byte says what else is in the file: EXIF is 8, XMP 4.
            b"VP8X" => *content.first_mut().context("an empty head")? &= !0b1100,
            // 16 bytes about where and how long, then parts of its own.
            b"ANMF" => {
                let (about, inside) = content.split_at_checked(16).context("an empty picture")?;
                content = [about, &self::parts(inside, &[b"ALPH", b"VP8 ", b"VP8L"])?].concat();
            }
            _ => {}
        }
        out.extend(name);
        out.extend(u32::try_from(content.len())?.to_le_bytes());
        out.extend(&content);
        if content.len() % 2 == 1 {
            out.push(0);
        }
    }
    Ok(out)
}

/// A head, then blocks: pictures, and additions with a number. Each block is
/// made of pieces of up to 255 bytes and ends with an empty one.
fn gif(picture: &[u8]) -> Result<Vec<u8>> {
    let table = |flags: u8| if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 7) + 1) };
    let byte = |at: usize| picture.get(at).copied().context("a GIF that ends too early");
    let pieces = |mut at: usize| -> Result<usize> {
        loop {
            match byte(at)? {
                0 => return Ok(at + 1),
                n => at += 1 + usize::from(n),
            }
        }
    };
    let mut at = 13 + table(byte(10)?);
    let mut out = picture.get(..at).context("a GIF that ends too early")?.to_vec();
    loop {
        let (end, keep) = match byte(at)? {
            // The picture: 9 bytes about it, its own colours, one more byte.
            0x2c => (pieces(at + 10 + table(byte(at + 9)?) + 1)?, true),
            0x21 => {
                // How long it shows and what is see-through; and how often it
                // all runs. Words, comments and other programs' notes go.
                let runs = picture.get(at + 3..at + 14).is_some_and(|name| [b"NETSCAPE2.0", b"ANIMEXTS1.0"].contains(&name.try_into().unwrap_or(&[0; 11])));
                let kind = byte(at + 1)?;
                (pieces(at + 2)?, kind == 0xf9 || (kind == 0xff && runs))
            }
            0x3b => {
                out.push(0x3b);
                return Ok(out);
            }
            _ => bail!("not a part of a GIF"),
        };
        let block = picture.get(at..end).context("a GIF that ends too early")?;
        if keep {
            out.extend(block);
        }
        at = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn part(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let even = if content.len() % 2 == 1 { &[0][..] } else { &[] };
        [name, (content.len() as u32).to_le_bytes().as_slice(), content, even].concat()
    }

    fn webp_with(parts: &[Vec<u8>]) -> Vec<u8> {
        let all = parts.concat();
        [b"RIFF", (all.len() as u32 + 4).to_le_bytes().as_slice(), b"WEBP", &all].concat()
    }

    #[test]
    fn a_webp_keeps_its_pictures_and_loses_its_notes() {
        let frame = |more: &[u8]| part(b"ANMF", &[&[1; 16], part(b"VP8 ", b"pic").as_slice(), more].concat());
        let head = |flags| part(b"VP8X", &[flags, 0, 0, 0, 9, 0, 0, 9, 0, 0]);
        let anim = part(b"ANIM", &[0; 6]);
        let full = webp_with(&[head(0x1e), anim.clone(), frame(&part(b"note", b"here")), part(b"EXIF", b"+10.0+020.0/"), part(b"XMP ", b"<x/>"), part(b"ABCD", b"?")]);
        assert_eq!(bare(&full).unwrap(), webp_with(&[head(0x12), anim, frame(b"")]));
        for no in [&b"RIFF\0\0\0\0WEBP"[..], b"RIFF", &full[..full.len() - 3], b"hello"] {
            assert!(bare(no).is_err(), "{no:?}");
        }
    }

    const START: &[u8] = b"GIF89a\x02\0\x01\0\x80\0\0\0\0\0\xff\0\0";
    const FRAME: &[u8] = b"!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x02\0\x01\0\0\x02\x02D\n\0";

    #[test]
    fn a_gif_keeps_its_pictures_and_loses_its_notes() {
        let runs = b"!\xff\x0bNETSCAPE2.0\x03\x01\0\0\0".as_slice();
        let xmp = b"!\xff\x0bXMP DataXMP\x05<x/>.\0".as_slice();
        let words = b"!\xfe\x0c+10.0+020.0/\0".as_slice();
        let full = [START, runs, xmp, FRAME, words, FRAME, b";", b"after the end"].concat();
        assert_eq!(bare(&full).unwrap(), [START, runs, FRAME, FRAME, b";"].concat());
        for no in [START, &full[..full.len() - 20], b"GIF89a", b"GIF8"] {
            assert!(bare(no).is_err(), "{no:?}");
        }
    }

    proptest! {
        /// A broken one is refused or odd; it stops nothing.
        #[test]
        fn a_broken_one_does_no_harm(at in 0usize..200, with in any::<u8>(), cut in 0usize..200) {
            for mut p in [[START, FRAME, FRAME, b";"].concat(), webp_with(&[part(b"VP8X", &[0x1e; 10]), part(b"ANMF", &[&[1; 16], part(b"VP8 ", b"pic").as_slice()].concat())])] {
                let n = p.len();
                p[at % n] = with;
                p.truncate(n - cut % n);
                let _ = bare(&p);
            }
        }
    }
}
