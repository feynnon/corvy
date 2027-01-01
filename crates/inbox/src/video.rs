//! Makes a video ready to be sent, with what is part of macOS: as an MP4 that
//! every phone plays, and without the place it was taken. iPhones film in
//! formats that WhatsApp and Signal refuse, and note where they were.

use anyhow::{bail, ensure, Context, Result};
use std::ffi::CString;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::files::{confined, has_begun, within};

/// What an MP4 or a MOV says about itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Film {
    pub width: u32,
    pub height: u32,
    pub ms: u64,
    /// H.264 with AAC or without sound: what every phone plays.
    pub everywhere: bool,
    /// Something else lies in it beside pictures and sound: titles, chapters, or
    /// where the camera was at each moment, as drones note it.
    pub more: bool,
}

/// From the largest to the smallest, and how much a second of it can take.
const SIZES: [(&str, u64); 3] = [("Preset1920x1080", 12_000_000 / 8), ("Preset1280x720", 8_000_000 / 8), ("Preset640x480", 3_000_000 / 8)];

/// Writes the video as an MP4 of at most `most` bytes into `folder`. If its
/// pictures can stay as they are, they do; else it is as large as fits.
/// avconvert leaves out what the camera noted: the place, its name, the time.
/// But with the pictures it can leave a track of notes, so nothing is taken
/// that has more than pictures and sound.
/// `percent` hears how far it is; `stop` ends it. None: too long for that.
pub fn made_ready(video: &Path, folder: &Path, most: u64, percent: &dyn Fn(u8), stop: &AtomicBool) -> Result<Option<(PathBuf, Film)>> {
    let film = look(video)?.context("not a video this Mac can read")?;
    let out = folder.join("ready.mp4");
    let seconds = film.ms / 1000 + 1;
    let same = film.everywhere.then_some("PresetPassthrough");
    let mut noted = false;
    // The smallest one is tried even if it looks too long for it.
    let size = std::fs::metadata(video)?.len();
    let sizes = SIZES.iter().enumerate().map(|(i, (preset, rate))| (i + 1 == SIZES.len(), *preset, rate.saturating_mul(seconds)));
    let fitting = sizes.filter(|(is_smallest, _, size)| *is_smallest || *size <= most).map(|(_, preset, size)| (preset, size));
    for (preset, size) in same.map(|same| (same, size)).into_iter().chain(fitting) {
        // Only without its pictures being touched is the size known before.
        if preset == "PresetPassthrough" && size > most.saturating_add(most / 10) {
            continue;
        }
        let full = || std::io::Error::from_raw_os_error(libc::ENOSPC).into();
        convert(video, preset, folder, &out, percent, stop).map_err(|e| if has_room(folder, size) { e } else { full() })?;
        // What comes out is looked at, not believed.
        let film = look(&out)?.filter(|f| f.everywhere && f.width > 0).context("the video can't be converted")?;
        noted = film.more;
        if !noted && std::fs::metadata(&out)?.len() <= most {
            return Ok(Some((out, film)));
        }
    }
    ensure!(!noted, "it keeps what the camera noted");
    Ok(None)
}

/// avconvert doesn't say that the disk was full, and deletes what it had written. So it was
/// if what it makes, which is no larger than `size`, has no room there.
fn has_room(folder: &Path, size: u64) -> bool {
    const SPARE: u64 = 10 << 20;
    let Ok(at) = CString::new(folder.as_os_str().as_bytes()) else { return true };
    // SAFETY: it is filled by the call, and only read if that says so.
    let mut disk = unsafe { std::mem::zeroed::<libc::statvfs>() };
    let asked = unsafe { libc::statvfs(at.as_ptr(), &mut disk) };
    asked != 0 || disk.f_bavail as u64 * disk.f_frsize as u64 >= size.saturating_add(SPARE)
}

/// So long it may get no further, not by a hundredth of a percent.
const STUCK: Duration = Duration::from_secs(120);

fn convert(video: &Path, preset: &str, folder: &Path, out: &Path, percent: &dyn Fn(u8), stop: &AtomicBool) -> Result<()> {
    let mut child = confined("/usr/bin/avconvert", video, folder)?
        .args(["--preset", preset, "--replace", "--progress", "--source"])
        .arg(video)
        .arg("--output")
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut said = child.stdout.take().context("no stdout")?;
    std::thread::scope(|s| {
        // "avconvert progress:  42.00% complete", each over the one before.
        let (tx, rx) = std::sync::mpsc::channel();
        s.spawn(move || {
            let mut some = [0; 200];
            while let Ok(n @ 1..) = said.read(&mut some) {
                let text = String::from_utf8_lossy(&some[..n]).into_owned();
                let number = text.rsplit_once('%').and_then(|(before, _)| before.rsplit(' ').next()?.parse::<f32>().ok());
                if let Some(n) = number {
                    let _ = tx.send(n);
                }
            }
        });
        let mut last = (-1.0, Instant::now());
        let ended = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if stop.load(Ordering::Relaxed) || last.1.elapsed() > STUCK {
                child.kill()?;
                child.wait()?;
                bail!("taken away, or stuck");
            }
            if let Ok(n) = rx.recv_timeout(Duration::from_millis(50)) {
                if n != last.0 {
                    last = (n, Instant::now());
                }
                percent(n.clamp(0.0, 100.0) as u8);
            } else {
                // Without its voice the channel doesn't wait.
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        has_begun(ended)?;
        ensure!(ended.success(), "the video can't be converted ({ended})");
        Ok(())
    })
}

/// One picture of the video, as a PNG no longer than `longest`. qlmanage goes into a
/// sandbox by itself, and one within another isn't possible.
pub fn still(video: &Path, folder: &Path, longest: u32) -> Result<Vec<u8>> {
    let mut command = Command::new("/usr/bin/qlmanage");
    within(Duration::from_secs(20), command.args(["-t", "-s", &longest.to_string(), "-o"]).arg(folder).arg(video))?;
    let mut name = video.file_name().context("no name")?.to_os_string();
    name.push(".png");
    let picture = folder.join(name);
    let bytes = std::fs::read(&picture)?;
    let _ = std::fs::remove_file(picture);
    Ok(bytes)
}

/// The table of contents of a long film is some megabytes.
const MOST_CONTENTS: u64 = 64 << 20;

/// None if it isn't an MP4 or a MOV, or has no picture in it.
pub fn look(video: &Path) -> Result<Option<Film>> {
    Ok(contents(video)?.and_then(|c| film_in(&c)))
}

/// Whether it is built like a film and holds nothing but sound.
pub fn only_sound(file: &Path) -> bool {
    let kinds = |c: Vec<u8>| tracks(&c).map(|t| kind(t).map(<[u8]>::to_vec)).collect::<Vec<_>>();
    let kinds = contents(file).ok().flatten().map(kinds).unwrap_or_default();
    !kinds.is_empty() && kinds.iter().all(|k| k.as_deref() == Some(b"soun"))
}

/// Its table of contents.
fn contents(video: &Path) -> Result<Option<Vec<u8>>> {
    let mut file = std::fs::File::open(video)?;
    let end = file.metadata()?.len();
    let mut at = 0u64;
    // The parts of the file follow one another: length, name, content.
    while at.saturating_add(8) <= end {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8])?;
        let (mut long, mut skip) = (u64::from(number(&head, 0)), 8);
        match long {
            0 => long = end - at,
            1 if at.saturating_add(16) <= end => {
                file.read_exact(&mut head[8..])?;
                long = u64::from(number(&head, 8)) << 32 | u64::from(number(&head, 12));
                skip = 16;
            }
            _ => {}
        }
        if long < skip {
            return Ok(None);
        }
        if &head[4..8] == b"moov" {
            let mut contents = Vec::new();
            file.take((long - skip).min(MOST_CONTENTS)).read_to_end(&mut contents)?;
            return Ok(Some(contents));
        }
        at = at.saturating_add(long);
    }
    Ok(None)
}

/// Four bytes as a number; 0 where the file has already ended.
fn number(bytes: &[u8], at: usize) -> u32 {
    let four = at.checked_add(4).and_then(|to| bytes.get(at..to));
    four.and_then(|b| b.try_into().ok()).map_or(0, u32::from_be_bytes)
}

/// The parts inside a part: name and content.
fn parts(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let long = number(bytes, 0) as usize;
        let one = bytes.get(8..long)?;
        let name = &bytes[4..8];
        bytes = &bytes[long..];
        Some((name, one))
    })
}

fn part<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(bytes, |inside, name| parts(inside).find(|(n, _)| n == &name.as_slice()).map(|(_, p)| p))
}

fn tracks(contents: &[u8]) -> impl Iterator<Item = &[u8]> {
    parts(contents).filter(|(name, _)| *name == b"trak").map(|(_, track)| track)
}

/// "vide", "soun", or something else.
fn kind(track: &[u8]) -> Option<&[u8]> {
    part(track, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12))
}

fn film_in(contents: &[u8]) -> Option<Film> {
    let about = part(contents, &[b"mvhd"])?;
    // Newer ones have times twice as long.
    let long = |p: &[u8]| p.first() == Some(&1);
    let (scale, length) = if long(about) {
        (number(about, 20), u64::from(number(about, 24)) << 32 | u64::from(number(about, 28)))
    } else {
        (number(about, 12), u64::from(number(about, 16)))
    };
    let mut film = Film { ms: length.saturating_mul(1000) / u64::from(scale).max(1), ..Default::default() };
    let (mut pictures, mut plays) = (false, true);
    for track in tracks(contents) {
        let format = part(track, &[b"mdia", b"minf", b"stbl", b"stsd"]).and_then(|s| s.get(12..16));
        match kind(track) {
            Some(b"vide") => {
                plays &= matches!(format, Some(b"avc1" | b"avc3"));
                let head = part(track, &[b"tkhd"])?;
                let from = if long(head) { 52 } else { 40 };
                let side = |at| number(head, at) >> 16;
                let (width, height) = (side(from + 36), side(from + 40));
                // Filmed upright, it lies on its side and is turned when shown.
                let turned = number(head, from) == 0 && number(head, from + 4) != 0;
                if !pictures {
                    (film.width, film.height) = if turned { (height, width) } else { (width, height) };
                }
                pictures = true;
            }
            Some(b"soun") => plays &= format == Some(b"mp4a"),
            _ => film.more = true,
        }
    }
    film.everywhere = plays;
    pictures.then_some(film)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn a(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        [&(content.len() as u32 + 8).to_be_bytes(), name.as_slice(), content].concat()
    }

    /// A film of 12.5 seconds, 1920 × 1080, turned or not.
    fn film(picture: &[u8; 4], sound: Option<&[u8; 4]>, turned: bool) -> Vec<u8> {
        let sound = sound.map(|s| (b"soun", s));
        with_tracks(&[Some((b"vide", picture)), sound].into_iter().flatten().collect::<Vec<_>>(), turned)
    }

    fn with_tracks(tracks: &[(&[u8; 4], &[u8; 4])], turned: bool) -> Vec<u8> {
        let track = |kind: &[u8; 4], format: &[u8; 4]| {
            let mut head = vec![0; 84];
            let one = 0x10000u32.to_be_bytes();
            head[if turned { 44 } else { 40 }..][..4].copy_from_slice(&one);
            head[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
            head[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
            let table = a(b"stbl", &a(b"stsd", &[&[0, 0, 0, 0, 0, 0, 0, 1], a(format, &[0; 8]).as_slice()].concat()));
            let media = [a(b"hdlr", &[&[0; 8], kind.as_slice(), &[0; 12]].concat()), a(b"minf", &table)].concat();
            a(b"trak", &[a(b"tkhd", &head), a(b"mdia", &media)].concat())
        };
        let mut about = vec![0; 100];
        about[12..16].copy_from_slice(&600u32.to_be_bytes());
        about[16..20].copy_from_slice(&7500u32.to_be_bytes());
        let tracks: Vec<u8> = tracks.iter().flat_map(|(kind, format)| track(kind, format)).collect();
        a(b"moov", &[a(b"mvhd", &about), tracks].concat())
    }

    fn seen(bytes: &[u8]) -> Option<Film> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), bytes).unwrap();
        look(file.path()).unwrap()
    }

    #[test]
    fn what_a_film_says() {
        let start = a(b"ftyp", b"isom\0\0\0\0");
        // Its pictures come first, with a length for very large files.
        let data = [&[0, 0, 0, 1], b"mdat".as_slice(), &20u64.to_be_bytes(), &[7; 4]].concat();
        let all = |f: Vec<u8>| [start.clone(), data.clone(), f].concat();
        let normal = Film { width: 1920, height: 1080, ms: 12_500, everywhere: true, more: false };
        assert_eq!(seen(&all(film(b"avc1", Some(b"mp4a"), false))), Some(normal));
        assert_eq!(seen(&all(film(b"avc1", None, true))), Some(Film { width: 1080, height: 1920, ..normal }));
        for (picture, sound) in [(b"hvc1", None), (b"avc1", Some(b"lpcm")), (b"ap4h", Some(b"mp4a"))] {
            assert_eq!(seen(&all(film(picture, sound, false))), Some(Film { everywhere: false, ..normal }));
        }
        for note in [b"text", b"meta", b"tmcd"] {
            let noted = with_tracks(&[(b"vide", b"avc1"), (note, b"some")], false);
            assert_eq!(seen(&all(noted)), Some(Film { more: true, ..normal }), "{note:?}");
        }
        for no in [&b""[..], b"moov", &start, b"\0\0\0\x02moov1234", &a(b"moov", b""), b"hello, this is text"] {
            assert_eq!(seen(no), None, "{no:?}");
        }
    }

    #[test]
    fn a_recording_has_no_pictures() {
        let file = tempfile::NamedTempFile::new().unwrap();
        for (tracks, is) in [(&[(b"soun", b"mp4a")][..], true), (&[(b"soun", b"mp4a"), (b"text", b"some")], false), (&[(b"vide", b"avc1"), (b"soun", b"mp4a")], false), (&[], false)] {
            std::fs::write(file.path(), with_tracks(tracks, false)).unwrap();
            assert_eq!(only_sound(file.path()), is, "{tracks:?}");
        }
        std::fs::write(file.path(), "hello").unwrap();
        assert!(!only_sound(file.path()));
    }

    proptest! {
        /// A broken file is no film, or an odd one; it stops nothing.
        #[test]
        fn a_broken_film_does_no_harm(at in 0usize..700, with in any::<u8>(), cut in 0usize..700) {
            let mut f = film(b"avc1", Some(b"mp4a"), false);
            let n = f.len();
            f[at % n] = with;
            f.truncate(n - cut % n);
            seen(&f);
        }
    }
}
