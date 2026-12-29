//! Making real files ready to be sent, with the real program.
#![cfg(target_os = "macos")]

use inbox::files::{Preparing, Ready, Taken};
use inbox::store::Store;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const INBOX: &str = env!("CARGO_BIN_EXE_inbox");
const SCREENSHOT: &[u8] = include_bytes!("screenshot.png");
/// Where the fixtures say they were made.
const PLACE: &[u8] = b"+10.0000+020.0000";

/// What the bridges say today, as Corvy keeps it.
const WHATSAPP: &str = r#"{
  "m.image": {"mime_types":{"image/jpeg":2,"image/png":1,"image/webp":1,"image/gif":-2},"caption":2,"max_size":2097152000},
  "m.video": {"mime_types":{"video/mp4":2,"video/3gpp":2,"video/webm":-2,"video/quicktime":-2},"caption":2,"max_size":2097152000},
  "m.audio": {"mime_types":{"audio/mpeg":2,"audio/mp4":2,"audio/ogg":2,"audio/aac":2},"caption":-1,"max_size":2097152000},
  "m.file": {"mime_types":{"*/*":2},"caption":2,"max_size":2097152000}}"#;
const SIGNAL: &str = r#"{
  "m.image": {"mime_types":{"image/gif":2,"image/png":2,"image/jpeg":2,"image/webp":2,"image/bmp":2,"image/avif":2},"caption":2,"max_size":104857600},
  "m.video": {"mime_types":{"video/mp4":2,"video/ogg":2,"video/webm":2},"caption":2,"max_size":104857600},
  "m.audio": {"mime_types":{"audio/aac":2,"audio/mp4":2,"audio/mpeg":2},"max_size":104857600},
  "m.file": {"mime_types":{"*/*":2},"caption":2,"max_size":104857600}}"#;
const ONLY_PDF: &str = r#"{"m.file": {"mime_types":{"application/pdf":2,"image/jpeg":2,"video/mp4":2},"max_size":1000000}}"#;

struct Chat {
    dir: tempfile::TempDir,
    taken: Taken,
    server: u64,
    percent: RefCell<Vec<u8>>,
    stop: AtomicBool,
}

impl Chat {
    fn new(takes: &str) -> Chat {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
        store.ensure_room("!r:x", "join").unwrap();
        store.set_files_taken("!r:x", Some(takes)).unwrap();
        let taken = Taken::of(&store, "!r:x").unwrap().unwrap();
        Chat { dir, taken, server: 200 << 20, percent: Default::default(), stop: Default::default() }
    }

    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn ready(&self, file: &Path) -> Result<Ready, String> {
        static N: AtomicU32 = AtomicU32::new(0);
        let folder = self.dir.path().join(format!("folder{}", N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&folder).unwrap();
        let percent = |n| self.percent.borrow_mut().push(n);
        let how = Preparing {
            taken: &self.taken, server: self.server, program: Path::new(INBOX), folder: &folder, percent: &percent, stop: &self.stop,
        };
        how.ready(file).map_err(|e| e.to_string())
    }

    fn of(&self, name: &str, bytes: &[u8]) -> Result<Ready, String> {
        self.ready(&self.put(name, bytes))
    }
}

fn sips(from: &Path, args: &[&str], to: &Path) {
    let done = Command::new("/usr/bin/sips").args(args).arg(from).arg("--out").arg(to).output().unwrap();
    assert!(done.status.success() && to.exists(), "{done:?}");
}

fn has(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|w| w == what)
}

/// A JPEG as a phone writes it: held upright (the picture lies on its side and
/// has to be turned), with a place and a camera.
fn photo(chat: &Chat) -> Vec<u8> {
    let jpeg = chat.dir.path().join("plain.jpg");
    sips(&chat.put("s.png", SCREENSHOT), &["-s", "format", "jpeg"], &jpeg);
    let plain = std::fs::read(jpeg).unwrap();
    let entry = |tag: u16, kind: u16, count: u32, value: u32| {
        [tag.to_be_bytes().as_slice(), &kind.to_be_bytes(), &count.to_be_bytes(), &value.to_be_bytes()].concat()
    };
    let words = [PLACE, b"\0"].concat();
    // Header 8, two directories: 3 and 4 entries, each 2 + 12 n + 4.
    let (gps, text) = (8 + 2 + 36 + 4, 8 + 2 + 36 + 4 + 2 + 48 + 4);
    let numbers = text + words.len() as u32;
    let exif = [
        b"Exif\0\0MM\0*\0\0\0\x08".to_vec(),
        3u16.to_be_bytes().to_vec(),
        entry(0x010e, 2, words.len() as u32, text),
        entry(0x0112, 3, 1, 6 << 16),
        entry(0x8825, 4, 1, gps),
        vec![0; 4],
        4u16.to_be_bytes().to_vec(),
        entry(1, 2, 2, u32::from_be_bytes(*b"N\0\0\0")),
        entry(2, 5, 3, numbers),
        entry(3, 2, 2, u32::from_be_bytes(*b"E\0\0\0")),
        entry(4, 5, 3, numbers),
        vec![0; 4],
        words,
        [10u32, 1, 0, 1, 0, 1].iter().flat_map(|n| n.to_be_bytes()).collect(),
    ]
    .concat();
    let mark = [b"\xff\xe1".as_slice(), &(exif.len() as u16 + 2).to_be_bytes(), &exif].concat();
    [&plain[..2], &mark, &plain[2..]].concat()
}

/// Width and height as macOS sees them.
fn sides(file: &Path) -> (u32, u32) {
    let said = Command::new("/usr/bin/sips").args(["-g", "pixelWidth", "-g", "pixelHeight"]).arg(file).output().unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    let mut numbers = said.lines().filter_map(|l| l.rsplit(' ').next()?.parse().ok());
    (numbers.next().unwrap(), numbers.next().unwrap())
}

/// What a JPEG's camera notes are about, by number: 0x8825 is the place.
fn notes_in(jpeg: &[u8]) -> Vec<u16> {
    let two = |b: &[u8], at: usize, little: bool| {
        let two = [b[at], b[at + 1]];
        if little { u16::from_le_bytes(two) } else { u16::from_be_bytes(two) }
    };
    let mut at = 2;
    while jpeg[at + 1] != 0xda {
        let long = usize::from(two(jpeg, at + 2, false));
        let part = &jpeg[at + 4..at + 2 + long];
        if let Some(tiff) = part.strip_prefix(b"Exif\0\0") {
            let little = tiff[0] == b'I';
            return (0..usize::from(two(tiff, 8, little))).map(|n| two(tiff, 10 + 12 * n, little)).collect();
        }
        at += 2 + long;
    }
    Vec::new()
}

#[test]
fn a_photo_goes_upright_and_without_the_place_it_was_taken() {
    let chat = Chat::new(WHATSAPP);
    let photo = photo(&chat);
    let original = chat.put("IMG_1.jpeg", &photo);
    let (w, h) = sides(&original);
    let ready = chat.ready(&original).unwrap();
    assert_eq!((ready.looks(), ready.name.as_str(), ready.mime.as_str()), ("picture", "IMG_1.jpeg", "image/jpeg"));
    let sent = std::fs::read(&ready.path).unwrap();
    assert!(has(&photo, PLACE) && !has(&sent, PLACE));
    let jpeg = chat.dir.path().join("sent.jpg");
    std::fs::write(&jpeg, &sent).unwrap();
    let notes = notes_in(&sent);
    assert!(notes_in(&photo).contains(&0x8825) && !notes.contains(&0x8825) && !notes.contains(&0x010e), "{notes:x?}");
    assert_eq!(ready.sides, Some((h, w)), "turned upright");
    assert_eq!(sides(&jpeg), (h, w));
    assert_eq!(ready.size, sent.len() as u64);
    let (small, mime, (sw, sh)) = ready.small.unwrap();
    assert!(small.starts_with(b"\xff\xd8\xff") && mime == "image/jpeg" && sw < sh && sh == 256);
    assert!(!has(&small, PLACE));
}

#[test]
fn every_kind_of_picture_becomes_one_the_chat_takes() {
    let (whatsapp, signal) = (Chat::new(WHATSAPP), Chat::new(SIGNAL));
    let png = whatsapp.put("Shot.png", SCREENSHOT);
    // Without the PNG's channel for what is see-through, as from a camera.
    let plain = whatsapp.dir.path().join("plain.jpg");
    sips(&png, &["-s", "format", "jpeg"], &plain);
    for (format, name) in [("heic", "IMG_2.HEIC"), ("tiff", "Scan 1.2"), ("bmp", "old.bmp"), ("png", "Shot.png"), ("jpeg", "a.jpg")] {
        let file = whatsapp.dir.path().join("in").join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        sips(if format == "png" { &png } else { &plain }, &["-s", "format", format], &file);
        let stem = name.strip_suffix(".HEIC").or(name.strip_suffix(".bmp")).or(name.strip_suffix(".png")).or(name.strip_suffix(".jpg")).unwrap_or(name);
        let ready = whatsapp.ready(&file).unwrap();
        assert_eq!((ready.name.as_str(), ready.mime.as_str(), ready.looks()), (&*format!("{stem}.jpg"), "image/jpeg", "picture"), "{format}");
        assert!(std::fs::read(&ready.path).unwrap().starts_with(b"\xff\xd8\xff"));
        // Signal takes a PNG as it is, so letters stay sharp.
        let ready = signal.ready(&file).unwrap();
        let ending = if format == "png" { "png" } else { "jpg" };
        assert_eq!(ready.name, format!("{stem}.{ending}"));
    }
    // Large ones are made smaller, small ones aren't made larger.
    let large = whatsapp.dir.path().join("large.png");
    sips(&png, &["-z", "3000", "6000"], &large);
    assert_eq!(whatsapp.ready(&large).unwrap().sides, Some((4096, 2048)));
    let tiny = whatsapp.dir.path().join("tiny.png");
    sips(&png, &["-z", "3", "1"], &tiny);
    assert_eq!(whatsapp.ready(&tiny).unwrap().sides, Some((1, 3)));
}

/// Two pixels, one see-through.
const SEE_THROUGH: &[u8] = b"GIF89a\x02\0\x01\0\x80\0\0\0\0\0\xff\0\0!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x02\0\x01\0\0\x02\x02D\n\0;";

#[test]
fn what_is_see_through_becomes_white_and_not_black() {
    let chat = Chat::new(WHATSAPP);
    let ready = chat.of("a.gif", SEE_THROUGH).unwrap();
    assert_eq!((ready.name.as_str(), ready.looks()), ("a.jpg", "picture"), "one that doesn't move is a picture");
    let bmp = ready.path.with_extension("bmp");
    sips(&ready.path, &["-s", "format", "bmp"], &bmp);
    let bmp = std::fs::read(bmp).unwrap();
    let pixels = &bmp[u32::from_le_bytes(bmp[10..14].try_into().unwrap()) as usize..];
    assert!(pixels[..3].iter().all(|c| *c > 200) || pixels[3..6].iter().all(|c| *c > 200), "{pixels:?}");
    assert_eq!(Chat::new(SIGNAL).of("a.gif", SEE_THROUGH).unwrap().mime, "image/png");
}

#[test]
fn one_that_moves_keeps_moving_without_what_is_written_in_it() {
    let frame = &SEE_THROUGH[19..SEE_THROUGH.len() - 1];
    let moves = [&SEE_THROUGH[..SEE_THROUGH.len() - 1], frame, b";"].concat();
    let noted = [&moves[..moves.len() - 1], b"!\xfe\x11", PLACE, b"\0;"].concat();
    let chat = Chat::new(SIGNAL);
    let signal = chat.of("a.gif", &noted).unwrap();
    assert_eq!((signal.looks(), signal.mime.as_str(), signal.size), ("picture", "image/gif", moves.len() as u64));
    assert_eq!(std::fs::read(&signal.path).unwrap(), moves);
    let film = include_bytes!("moving.webp");
    let webp = chat.of("a.webp", film).unwrap();
    let sent = std::fs::read(&webp.path).unwrap();
    assert_eq!((webp.looks(), webp.mime.as_str(), webp.size), ("picture", "image/webp", sent.len() as u64));
    assert!(has(film, b"PLACEMARK") && !has(&sent, b"PLACEMARK") && !has(&sent, b"EXIF"));
    let frames = |file: &[u8]| file.windows(4).filter(|w| w == b"ANMF").count();
    assert_eq!((frames(&sent), sides(&webp.path)), (frames(film), sides(Path::new("tests/moving.webp"))), "macOS can still read it");
    // The WhatsApp bridge refuses a GIF, even as a file, if it is called one.
    let whatsapp = Chat::new(WHATSAPP).of("a.gif", &moves).unwrap();
    assert_eq!((whatsapp.looks(), whatsapp.name.as_str(), whatsapp.mime.as_str()), ("file", "a.gif", "application/octet-stream"));
}

#[test]
fn a_video_becomes_an_mp4_without_the_place() {
    for (film, name) in [(&include_bytes!("film-hevc.mov")[..], "IMG_3.MOV"), (include_bytes!("film-h264.mov"), "clip.mov")] {
        let chat = Chat::new(WHATSAPP);
        assert!(has(film, PLACE));
        let ready = chat.of(name, film).unwrap();
        let percent = chat.percent.borrow().clone();
        assert!(percent.first() == Some(&0) && percent.is_sorted(), "it says how far it is: {percent:?}");
        assert_eq!((ready.looks(), ready.mime.as_str()), ("video", "video/mp4"));
        assert!(ready.name == "IMG_3.mp4" || ready.name == "clip.mp4", "{}", ready.name);
        let sent = std::fs::read(&ready.path).unwrap();
        assert!(!has(&sent, PLACE) && !has(&sent, b"Made-up") && has(&sent, b"avc1"));
        assert_eq!(ready.sides, Some((192, 144)));
        assert!((1000..1500).contains(&ready.ms.unwrap()));
        let (still, mime, sides) = ready.small.unwrap();
        assert!(still.starts_with(b"\xff\xd8\xff") && mime == "image/jpeg" && sides == (192, 144));
    }
}

/// A drone writes where it is into a track of its own, moment by moment. With
/// its pictures untouched the track stays, so then they are made anew.
#[test]
fn a_video_with_notes_beside_the_pictures_loses_them() {
    let film = include_bytes!("film-notes.mov");
    assert!(has(film, b"latitude") && has(film, b"avc1"));
    let chat = Chat::new(WHATSAPP);
    let ready = chat.of("DJI_1.MOV", film).unwrap();
    let sent = std::fs::read(&ready.path).unwrap();
    assert_eq!((ready.looks(), ready.mime.as_str()), ("video", "video/mp4"));
    assert!(!has(&sent, b"latitude") && !has(&sent, b"PLACEMARK") && !has(&sent, b"text"));
}

#[test]
fn a_video_is_made_as_small_as_it_has_to_be_or_refused() {
    let film = include_bytes!("film-h264.mov");
    let mut chat = Chat::new(WHATSAPP);
    chat.server = 1000;
    let no = chat.of("clip.mov", film).unwrap_err();
    assert_eq!(no, "“clip.mov” is too long: even made small, it is larger than 1 KB.");
    // Taken away while it is being converted.
    chat.stop.store(true, Ordering::Relaxed);
    chat.server = 1 << 20;
    assert!(chat.of("clip.mov", film).is_err());
}

#[test]
fn a_broken_picture_or_video_is_never_sent_as_it_is() {
    let chat = Chat::new(WHATSAPP);
    let photo = photo(&chat);
    let film = include_bytes!("film-hevc.mov");
    for (name, bytes) in [("a.jpg", &photo[..300]), ("b.mov", &film[..film.len() / 3]), ("c.gif", b"GIF89a"), ("d.heic", b"\0\0\0\x18ftypheic\0\0\0\0")] {
        let no = chat.of(name, bytes).unwrap_err();
        assert!(no.starts_with(&format!("“{name}” can’t be read as a ")) && no.ends_with("compress it first."), "{no}");
    }
}

#[test]
fn what_nobody_here_can_read_is_not_sent_as_if_all_were_well() {
    let chat = Chat::new(WHATSAPP);
    for (name, what) in [("a.avi", "video"), ("b.MTS", "video"), ("c.jpg", "picture"), ("d.wmv", "video"), ("e.jxl", "picture")] {
        let no = chat.of(name, b"\x01\x02 not known here").unwrap_err();
        assert_eq!(no, format!("“{name}” can’t be read as a {what}. To send it as it is, compress it first."));
    }
    // Two pages, each with its own notes.
    let (page, pages) = (chat.dir.path().join("page.tiff"), chat.dir.path().join("Scan.tiff"));
    sips(&chat.put("s.png", SCREENSHOT), &["-s", "format", "tiff"], &page);
    let made = Command::new("/usr/bin/tiffutil").arg("-cat").args([&page, &page]).arg("-out").arg(&pages).output().unwrap();
    assert!(made.status.success(), "{made:?}");
    assert_eq!(chat.ready(&pages).unwrap_err(), "“Scan.tiff” has several pages. Save it as a PDF, or compress it to send it as it is.");
    assert_eq!(chat.ready(&page).unwrap().mime, "image/jpeg");
    // One of the newer formats is drawn anew like the others.
    let jp2 = chat.dir.path().join("a.jp2");
    sips(&page, &["-s", "format", "jp2"], &jp2);
    let ready = chat.ready(&jp2).unwrap();
    assert_eq!((ready.name.as_str(), ready.mime.as_str()), ("a.jpg", "image/jpeg"));
}

/// The copy of a file nobody may write to can't be written over either.
#[test]
fn a_read_only_picture_that_moves_goes_too() {
    use std::os::unix::fs::PermissionsExt;
    let chat = Chat::new(SIGNAL);
    let frame = &SEE_THROUGH[19..SEE_THROUGH.len() - 1];
    let gif = [&SEE_THROUGH[..SEE_THROUGH.len() - 1], frame, b";"].concat();
    for (name, bytes) in [("a.gif", &gif[..]), ("b.webp", include_bytes!("moving.webp"))] {
        let file = chat.put(name, bytes);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
        let ready = chat.ready(&file).unwrap();
        assert_eq!((ready.looks(), ready.size), ("picture", std::fs::metadata(&ready.path).unwrap().len()));
    }
}

/// Locked in the Finder, a file can't be deleted, and neither can its copy.
#[test]
fn the_copy_of_a_locked_file_can_go_again() {
    let chat = Chat::new(WHATSAPP);
    let file = chat.put("a.pdf", b"%PDF-1.7 made up");
    let lock = |how: &str| assert!(Command::new("/usr/bin/chflags").arg(how).arg(&file).status().unwrap().success());
    lock("uchg");
    let ready = chat.ready(&file).unwrap();
    let gone = std::fs::remove_dir_all(ready.path.parent().unwrap());
    assert!(std::fs::remove_file(&file).is_err(), "the user's own stays locked");
    lock("nouchg");
    gone.unwrap();
}

#[test]
fn other_files_go_as_they_are_if_the_chat_takes_them() {
    let chat = Chat::new(WHATSAPP);
    // "ü" as the Mac writes it into file names, and as everyone else does.
    let pdf = chat.of("Übersicht fu\u{308}r Ada.pdf", b"%PDF-1.7 made up").unwrap();
    assert_eq!((pdf.name.as_str(), pdf.mime.as_str(), pdf.looks()), ("Übersicht für Ada.pdf", "application/pdf", "file"));
    assert_eq!(std::fs::read(&pdf.path).unwrap(), b"%PDF-1.7 made up");
    // The copy is sent, whatever happens to the original.
    std::fs::remove_file(chat.dir.path().join("Übersicht fu\u{308}r Ada.pdf")).unwrap();
    assert!(pdf.path.exists());

    let glass = std::fs::read("/System/Library/Sounds/Glass.aiff").unwrap();
    assert_eq!(chat.of("Glass.aiff", &glass).unwrap().looks(), "file");
    let m4a = chat.dir.path().join("Glass.m4a");
    let made = Command::new("/usr/bin/afconvert").args(["-f", "m4af", "-d", "aac", "/System/Library/Sounds/Glass.aiff"]).arg(&m4a).status();
    assert!(made.unwrap().success());
    let sound = chat.ready(&m4a).unwrap();
    assert_eq!((sound.looks(), sound.mime.as_str()), ("sound", "audio/mp4"));
    assert!((1500..1800).contains(&sound.ms.unwrap()), "{:?}", sound.ms);
    // The same from a recorder that calls all it writes a film.
    let mut film = std::fs::read(&m4a).unwrap();
    film[8..12].copy_from_slice(b"mp42");
    let sound = chat.of("Memo.m4a", &film).unwrap();
    assert_eq!((sound.looks(), sound.name.as_str(), sound.mime.as_str()), ("sound", "Memo.m4a", "audio/mp4"));

    let few = Chat::new(ONLY_PDF);
    assert_eq!(few.of("a.pdf", b"%PDF-1.7").unwrap().looks(), "file");
    assert_eq!(few.of("a.zip", b"PK\x03\x04").unwrap_err(), "This chat doesn’t take files like “a.zip”.");
    assert_eq!(few.of("b.pdf", &[b"%PDF-1.7".to_vec(), vec![0; 2_000_000]].concat()).unwrap_err(), "“b.pdf” is too large: 2.0 MB, and this chat takes 1.0 MB.");
    // Where a picture can only be a file, it still says nothing about the place.
    let photo = few.of("a.jpg", &photo(&few)).unwrap();
    assert!(photo.looks() == "file" && !has(&std::fs::read(photo.path).unwrap(), PLACE));
}

#[test]
fn what_is_no_file_says_so() {
    let chat = Chat::new(SIGNAL);
    assert_eq!(chat.of("a.txt", b"").unwrap_err(), "“a.txt” is empty.");
    std::fs::create_dir(chat.dir.path().join("Trip")).unwrap();
    assert_eq!(chat.ready(&chat.dir.path().join("Trip")).unwrap_err(), "“Trip” is a folder. Compress it first, then send that file.");
    assert_eq!(chat.ready(&chat.dir.path().join("gone.pdf")).unwrap_err(), "“gone.pdf” isn’t there any more.");
    assert_eq!(chat.ready(Path::new("/dev/null")).unwrap_err(), "“null” is not a file.");
}
