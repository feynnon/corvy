//! What a file from a chat is, told by its first bytes and not by what the
//! message calls it.

/// The five formats people send as pictures.
pub fn is_picture(file: &[u8]) -> bool {
    // HEIC, as iPhones write it. The same box holds videos and AVIF.
    const HEIC: [&[u8]; 6] = [b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1"];
    file.starts_with(b"\xff\xd8\xff")
        || file.starts_with(b"\x89PNG\r\n\x1a\n")
        || file.starts_with(b"GIF87a")
        || file.starts_with(b"GIF89a")
        || (file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP"))
        || (file.get(4..8) == Some(b"ftyp") && file.get(8..12).is_some_and(|b| HEIC.contains(&b)))
}

/// Ogg, MP3, AAC, MP4, WAV and WebM: what the networks send as voice messages.
pub fn is_sound(file: &[u8]) -> bool {
    file.starts_with(b"OggS")
        || file.starts_with(b"ID3")
        || file.starts_with(b"\x1a\x45\xdf\xa3")
        || (file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WAVE"))
        || file.get(4..8) == Some(b"ftyp")
        // MP3 and AAC without a header start with eleven ones.
        || matches!(file, [0xff, b, ..] if b & 0xe0 == 0xe0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_people_send_counts() {
        let picture = include_bytes!("../tests/screenshot.png");
        assert!(is_picture(picture) && !is_sound(picture));
        for yes in [&b"\xff\xd8\xff\xe0"[..], b"GIF89a..", b"RIFF\0\0\0\0WEBPVP8 ", b"\0\0\0\x18ftypheic\0\0"] {
            assert!(is_picture(yes), "{yes:?}");
        }
        for yes in [
            &b"OggS\0"[..], b"ID3\x04", b"\xff\xfb\x90", b"\xff\xf1\x50", b"\0\0\0\x18ftypM4A ", b"RIFF\0\0\0\0WAVE",
            b"\x1a\x45\xdf\xa3",
        ] {
            assert!(is_sound(yes), "{yes:?}");
        }
        // TIFF, JPEG 2000, PSD, BMP, PDF, SVG, AVIF, films, text, nothing.
        for no in [
            &b"II*\0"[..], b"MM\0*", b"\0\0\0\x0cjP  \r\n\x87\n", b"8BPS\0\x01", b"BM\0\0", b"%PDF-1.7", b"<svg xmlns=",
            b"\0\0\0\x18avif", b"RIFF\0\0\0\0AVI ", b"RIFF", b"#EXTM3U\n", b"hello", b"", b"\xff",
        ] {
            assert!(!is_picture(no) && !is_sound(no), "{no:?}");
        }
        assert!(!is_picture(b"\0\0\0\x18ftypavif") && !is_picture(b"\0\0\0\x18ftypisom"));
    }
}
