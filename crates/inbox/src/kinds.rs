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

/// The kind of a file someone picked, as the networks name it: told by its first
/// bytes where that decides what is done with it, else by its ending.
pub fn mime(start: &[u8], name: &str) -> &'static str {
    let at = |from: usize, what: &[u8]| start.get(from..from + what.len()) == Some(what);
    // The parts of a film start with their length, a text ("The wide …") doesn't.
    let part = start.get(..4).is_some_and(|long| !long.iter().all(|b| matches!(b, b' '..=b'~' | b'\t' | b'\n' | b'\r')));
    // MP4 and what is built like it say who they are for.
    let brand = if at(4, b"ftyp") { start.get(8..12).unwrap_or(b"") } else { b"" };
    match brand {
        b"" => {}
        b"heic" | b"heix" | b"heim" | b"heis" | b"mif1" | b"msf1" => return "image/heic",
        b"avif" | b"avis" => return "image/avif",
        b"qt  " => return "video/quicktime",
        b"M4A " | b"M4B " => return "audio/mp4",
        b"3gp4" | b"3gp5" | b"3gp6" => return "video/3gpp",
        // Canon's raw pictures.
        b"crx " => return "application/octet-stream",
        _ => return "video/mp4",
    }
    let known: [(usize, &[u8], &str); 27] = [
        (0, b"\xff\xd8\xff", "image/jpeg"),
        (0, b"\x89PNG\r\n\x1a\n", "image/png"),
        (0, b"GIF87a", "image/gif"),
        (0, b"GIF89a", "image/gif"),
        (8, b"WEBP", "image/webp"),
        (0, b"II*\0", "image/tiff"),
        (0, b"MM\0*", "image/tiff"),
        // Films from before "ftyp".
        (4, b"moov", "video/quicktime"),
        (4, b"mdat", "video/quicktime"),
        (4, b"wide", "video/quicktime"),
        (4, b"free", "video/quicktime"),
        (4, b"skip", "video/quicktime"),
        (4, b"pnot", "video/quicktime"),
        (0, b"\xff\x0a", "image/jxl"),
        (0, b"\0\0\0\x0cJXL \r\n\x87\n", "image/jxl"),
        (0, b"\0\0\0\x0cjP  \r\n\x87\n", "image/jp2"),
        (0, b"\xff\x4f\xff\x51", "image/jp2"),
        (0, b"OggS", "audio/ogg"),
        (0, b"ID3", "audio/mpeg"),
        (0, b"\xff\xfb", "audio/mpeg"),
        (0, b"\xff\xf3", "audio/mpeg"),
        (0, b"\xff\xf1", "audio/aac"),
        (0, b"\xff\xf9", "audio/aac"),
        (8, b"WAVE", "audio/wav"),
        (0, b"fLaC", "audio/flac"),
        (0, b"%PDF-", "application/pdf"),
        (6, b"\0\0\0\0", "image/bmp"),
    ];
    let found = known.iter().find(|(from, what, mime)| {
        at(*from, what) && (*from != 8 || at(0, b"RIFF")) && (*mime != "image/bmp" || at(0, b"BM")) && (*from != 4 || part)
    });
    // Raw photos of many cameras are TIFFs inside. Who sends one wants just that.
    const RAW: [&str; 14] = ["nef", "nrw", "cr2", "arw", "sr2", "dng", "pef", "srw", "3fr", "iiq", "erf", "kdc", "dcr", "mos"];
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match found {
        Some((_, _, "image/tiff")) if RAW.contains(&ending.as_str()) => return "application/octet-stream",
        Some((_, _, mime)) => return mime,
        None => {}
    }
    if start.starts_with(b"\x1a\x45\xdf\xa3") {
        let webm = start.iter().take(64).copied().collect::<Vec<_>>().windows(4).any(|w| w == b"webm");
        return if webm { "video/webm" } else { "video/x-matroska" };
    }
    match ending.as_str() {
        "txt" | "log" | "md" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "ics" => "text/calendar",
        "vcf" => "text/vcard",
        "rtf" => "application/rtf",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        "epub" => "application/epub+zip",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "pages" => "application/vnd.apple.pages",
        "numbers" => "application/vnd.apple.numbers",
        "key" => "application/vnd.apple.keynote",
        _ => "application/octet-stream",
    }
}

/// What a file is by its name alone, for one whose content says nothing: a
/// "picture" or a "video". Not those that are made for further work, such as a
/// camera's raw pictures: who sends one wants just that.
pub fn named_like(name: &str) -> Option<&'static str> {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ending.as_str() {
        "jpg" | "jpeg" | "jpe" | "png" | "heic" | "heif" | "hif" | "gif" | "webp" | "tif" | "tiff" | "bmp" | "avif" | "jxl" | "jp2" | "j2k" => Some("picture"),
        "mov" | "mp4" | "m4v" | "qt" | "3gp" | "3g2" | "avi" | "mkv" | "webm" | "mpg" | "mpeg" | "mts" | "m2ts" | "wmv" | "flv" => Some("video"),
        _ => None,
    }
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
    fn what_a_file_is_doesnt_depend_on_what_it_is_called() {
        for (start, name, is) in [
            (&include_bytes!("../tests/screenshot.png")[..64], "plan.pdf", "image/png"),
            (b"\xff\xd8\xff\xe1", "", "image/jpeg"),
            (b"\0\0\0\x18ftypheic\0\0", "IMG_1.HEIC", "image/heic"),
            (b"\0\0\0\x14ftypqt  \0\0", "a.mp4", "video/quicktime"),
            (b"\0\0\0\x18ftypisom\0\0", "a.mov", "video/mp4"),
            (b"\0\0\0\x18ftypM4A \0\0", "a", "audio/mp4"),
            (b"\0\0\x10\0moov", "old.mov", "video/quicktime"),
            (b"RIFF\0\0\0\0WEBPVP8 ", "a", "image/webp"),
            (b"RIFF\0\0\0\0AVI LIST", "a.avi", "application/octet-stream"),
            (b"\x1a\x45\xdf\xa3\x9f\x42\x82\x84webm", "a", "video/webm"),
            (b"BM\x36\0\x0c\0\0\0\0\0", "a", "image/bmp"),
            (b"BMW drives", "cars.txt", "text/plain"),
            (b"Get free tickets", "a.txt", "text/plain"),
            (b"The wide sea", "a.txt", "text/plain"),
            (b"Hi,\nfree tickets", "a.txt", "text/plain"),
            (b"\0\0\0\x08free\0\0", "a.mov", "video/quicktime"),
            (b"\xff\x0a\x41", "a.jxl", "image/jxl"),
            (b"\0\0\0\x0cjP  \r\n\x87\n\0", "a", "image/jp2"),
            // A raw photo and a Word file.
            (b"II*\0\x08\0", "DSC1.NEF", "application/octet-stream"),
            (b"II*\0\x08\0", "Scan 1.2", "image/tiff"),
            (b"PK\x03\x04", "Letter.DOCX", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            (b"%PDF-1.7", "a", "application/pdf"),
            (b"", "", "application/octet-stream"),
            (b"\0\0\0\x18ftyp", "", "application/octet-stream"),
        ] {
            assert_eq!(mime(start, name), is, "{name} {start:?}");
        }
    }

    #[test]
    fn a_name_can_promise_a_picture_or_a_video() {
        for (name, what) in [("a.JPG", Some("picture")), ("b.m2ts", Some("video")), ("c.nef", None), ("d.psd", None), ("app.ts", None), ("mov", None)] {
            assert_eq!(named_like(name), what, "{name}");
        }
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
