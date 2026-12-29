//! What a file from a chat is, told by its first bytes and not by what the
//! message calls it, and what it may be called here.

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

/// Whether a character shows nothing and can change how the text around it reads.
pub fn unseen(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Text from someone else as a part of one line in a terminal: no line breaks,
/// no control codes, nothing unseen.
pub fn in_a_line(text: &str) -> String {
    text.chars().filter(|c| !unseen(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// A file's name from someone else's message, as it is shown and saved: no
/// folders, no marks that make "fdp.exe" look like "exe.pdf", and still with
/// its ending when it is shortened.
pub fn file_name(name: &str) -> String {
    const LONGEST: usize = 120;
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last.chars().filter(|c| !unseen(*c) && *c != ':').collect();
    let words: Vec<&str> = clean.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    let clean = words.join(" ");
    let clean = clean.trim_start_matches(['.', ' ']);
    if clean.is_empty() {
        return "attachment".into();
    }
    if clean.chars().count() <= LONGEST {
        return clean.into();
    }
    let (name, ending) = match clean.rsplit_once('.') {
        Some((name, e)) if e.len() < 20 => (name, format!(".{e}")),
        _ => (clean, String::new()),
    };
    name.chars().take(LONGEST - ending.chars().count()).chain(ending.chars()).collect()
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

    #[test]
    fn file_names_say_what_the_file_is_and_stay_in_the_folder() {
        for (sent, shown) in [
            ("../../.zshrc", "zshrc"),
            ("a\\b\\..\\Bescheid 2025.pdf", "Bescheid 2025.pdf"),
            ("...", "attachment"),
            ("", "attachment"),
            ("x\n:y.pdf", "x y.pdf"),
            // Looks like "Rechnung_exe.pdf".
            ("Rechnung_\u{202e}fdp.exe", "Rechnung_fdp.exe"),
            // The ending is not pushed out of sight.
            (&format!("Rechnung.pdf{}.exe", " ".repeat(300)), "Rechnung.pdf .exe"),
            ("👩🏽‍💻 Zeugnis.pdf", "👩🏽‍💻 Zeugnis.pdf"),
        ] {
            assert_eq!(file_name(sent), shown);
        }
        // Shortened, it doesn't become another kind of file.
        let long = file_name(&format!("{}.command{}.pdf", "a".repeat(112), "b".repeat(200)));
        assert_eq!(long, "a".repeat(112) + ".com.pdf");
    }
}
