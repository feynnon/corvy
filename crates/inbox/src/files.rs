//! Sending files, as the owner. Only the app does this: a file is a message in
//! the user's name, so there is no command and no MCP tool for it.
//!
//! First a file is made ready: copied to a folder of Corvy's own, turned into
//! what the chat takes, and rid of the place it was taken. That happens as soon
//! as the user has chosen it, so that what doesn't work shows before anything is
//! sent. Then it goes to the local server, and a message with it from there to
//! the bridge (`Packing`).

use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::{json, Map, Value};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::matrix::{answer_to, Client};
use crate::sound::Format;
use crate::store::Store;
use crate::{kinds, moving, picture, video};

const PICTURE: &str = "m.image";
const VIDEO: &str = "m.video";
const SOUND: &str = "m.audio";
const FILE: &str = "m.file";
/// What the user recorded: sent as `m.audio`, but a bridge says apart how it wants it.
const VOICE: &str = "org.matrix.msc3245.voice";

/// Signal takes no larger pictures, and WhatsApp makes them smaller itself.
const LONGEST: u32 = 4096;
/// A picture this large isn't opened.
const MOST_PICTURE: u64 = 500 << 20;
/// A video is made smaller if it has to be; one above this isn't even copied.
const MOST_VIDEO: u64 = 10 << 30;

/// Which files a chat takes, as its bridge says it: per kind of message the
/// formats with a level from -2 (refused) to 2, how large they may be, and
/// whether a text can go with them.
#[derive(Debug, Clone)]
pub struct Taken(Map<String, Value>);

/// What of `com.beeper.room_features` is kept for that; None: no files.
pub(crate) fn taken_in(features: &Value) -> Option<String> {
    let all = features["file"].as_object()?;
    let kept: Map<String, Value> = [PICTURE, VIDEO, SOUND, FILE, VOICE]
        .into_iter()
        .filter_map(|kind| {
            let mut one = Map::new();
            for key in ["mime_types", "caption", "max_caption_length", "max_size", "max_duration"] {
                if let Some(v) = all.get(kind)?.get(key) {
                    one.insert(key.into(), v.clone());
                }
            }
            Some((kind.to_string(), one.into()))
        })
        .collect();
    let taken = Taken(kept);
    taken.any().then(|| Value::Object(taken.0).to_string())
}

impl Taken {
    /// None if the chat takes no files, or nobody has said yet.
    pub fn of(store: &Store, room: &str) -> Result<Option<Taken>> {
        let Some(text) = store.files_taken(room)? else { return Ok(None) };
        let taken = Taken(serde_json::from_str(&text)?);
        Ok(taken.any().then_some(taken))
    }

    /// The same out of what the store has about a chat.
    pub(crate) fn said(text: &str) -> Option<Taken> {
        serde_json::from_str(text).ok().map(Taken).filter(Taken::any)
    }

    fn any(&self) -> bool {
        self.0.iter().any(|(name, kind)| name != VOICE && kind["mime_types"].as_object().is_some_and(|m| m.values().any(|l| l.as_i64() > Some(0))))
    }

    /// The first of these formats that arrives as a voice message, not as a file
    /// with a sound in it; with the largest size in bytes and the length in
    /// seconds, if the bridge says one. None: the chat takes no voice messages.
    pub(crate) fn voice(&self, formats: &[Format]) -> Option<(Format, u64, Option<u64>)> {
        let format = *formats.iter().find(|f| self.level(VOICE, f.mime()) > 1)?;
        Some((format, self.most(VOICE, u64::MAX), self.0[VOICE]["max_duration"].as_u64().filter(|s| *s > 0)))
    }

    /// Why the chat doesn't take a file, in a few words, as far as one can say so
    /// before it is made ready: pictures and videos are turned into what it takes.
    pub(crate) fn refuses(&self, mime: &str, size: u64, server: u64) -> Option<String> {
        let (kind, mime, fitted) = match mime {
            "image/gif" => (PICTURE, mime, false),
            "video/mp4" | "video/quicktime" | "video/3gpp" => (VIDEO, "video/mp4", true),
            _ if mime.starts_with("image/") && mime != "image/svg+xml" => (PICTURE, "image/jpeg", true),
            _ if mime.starts_with("video/") => (VIDEO, mime, false),
            _ if mime.starts_with("audio/") => (SOUND, mime, false),
            _ => (FILE, mime, false),
        };
        let most = [kind, FILE].into_iter().filter(|kind| self.level(kind, mime) > 0).map(|kind| self.most(kind, server)).max();
        match most {
            None => Some("Takes no files like this".into()),
            Some(most) if size > most && !fitted => Some(format!("Takes up to {}", megabytes(most))),
            Some(_) => None,
        }
    }

    /// The bridge looks a format up in the same order.
    fn level(&self, kind: &str, mime: &str) -> i64 {
        let types = &self.0.get(kind).unwrap_or(&Value::Null)["mime_types"];
        let base = mime.split(';').next().unwrap_or(mime).trim();
        let family = format!("{}/*", base.split('/').next().unwrap_or(base));
        [mime, base, &family, "*/*"].iter().find_map(|m| types.get(*m)?.as_i64()).unwrap_or(-2)
    }

    /// How large such a file may be, for the network and the local server.
    fn most(&self, kind: &str, server: u64) -> u64 {
        let network = self.0.get(kind).and_then(|k| k["max_size"].as_u64()).filter(|n| *n > 0);
        network.map_or(server, |n| n.min(server))
    }

    /// Whether this text can go with such a file, or has to go on its own.
    fn caption(&self, kind: &str, text: &str) -> bool {
        text.chars().count() as u64 <= self.words(kind)
    }

    /// So many letters can go with such a file; 0: none.
    fn words(&self, kind: &str) -> u64 {
        let Some(kind) = self.0.get(kind).filter(|k| k["caption"].as_i64() > Some(0)) else { return 0 };
        kind["max_caption_length"].as_u64().filter(|n| *n > 0).unwrap_or(1 << 40)
    }

    /// The same for a file that looks like this (`Ready::looks`). The window
    /// goes by it when it draws a message before it is sent.
    pub fn words_with(&self, looks: &str) -> u64 {
        self.words(match looks {
            "picture" => PICTURE,
            "video" => VIDEO,
            "sound" => SOUND,
            "voice" => return 0,
            _ => FILE,
        })
    }
}

/// A file as it will be sent.
#[derive(Debug, Clone)]
pub struct Ready {
    kind: &'static str,
    pub name: String,
    pub mime: String,
    pub path: PathBuf,
    pub size: u64,
    pub sides: Option<(u32, u32)>,
    pub ms: Option<u64>,
    /// A small picture of it, and what it is (image/jpeg or image/png).
    pub small: Option<(Vec<u8>, String, (u32, u32))>,
    /// Only of a voice message: how loud it is from start to end (voice.rs).
    pub wave: Option<Vec<u32>>,
}

impl Ready {
    /// A plain file, as it is.
    pub fn file(name: &str, mime: &str, path: PathBuf) -> Ready {
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        Ready { kind: FILE, name: name.into(), mime: mime.into(), path, size, sides: None, ms: None, small: None, wave: None }
    }

    pub fn voice(name: &str, mime: &str, path: PathBuf, ms: u64, wave: Vec<u32>) -> Ready {
        Ready { kind: SOUND, ms: Some(ms), wave: Some(wave), ..Ready::file(name, mime, path) }
    }

    fn called(&self) -> String {
        if self.wave.is_some() { "The voice message".into() } else { format!("“{}”", self.name) }
    }

    /// How the window shows it: picture, video, voice, sound or file.
    pub fn looks(&self) -> &'static str {
        match self.kind {
            _ if self.wave.is_some() => "voice",
            PICTURE => "picture",
            VIDEO => "video",
            SOUND => "sound",
            _ => "file",
        }
    }
}

/// Where the copies lie that this program makes of files. They are needed no longer than it runs.
pub fn copies() -> PathBuf {
    std::env::temp_dir().join("corvy-files").join(std::process::id().to_string())
}

/// Deletes the copies of programs that don't run any more: they were killed, or crashed.
pub fn sweep() {
    for old in copies().parent().and_then(|all| std::fs::read_dir(all).ok()).into_iter().flatten().flatten() {
        let program = old.file_name().to_str().and_then(|name| name.parse::<i32>().ok()).filter(|program| *program > 0);
        // No signal is sent: this only asks whether there is such a program.
        let is_gone = |program| unsafe { libc::kill(program, 0) } == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
        if program.is_some_and(is_gone) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
}

/// What can be said about a file at once, without reading it: that opening it
/// may take long, if it first has to come from iCloud.
pub fn glance(file: &Path) -> Result<(String, u64)> {
    let name = name_of(file);
    let about = match std::fs::metadata(file) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => bail!("{}", kept_from_us(&name)),
        Err(_) => bail!("“{name}” isn’t there any more."),
    };
    ensure!(!about.is_dir(), "“{name}” is a folder. Compress it first, then send that file.");
    ensure!(about.is_file(), "“{name}” is not a file.");
    ensure!(about.len() > 0, "“{name}” is empty.");
    Ok((name, about.len()))
}

/// The name it is sent with. The Mac writes "ü" as two characters, which look
/// wrong elsewhere.
fn name_of(file: &Path) -> String {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    kinds::file_name(&composed(&name))
}

#[cfg(target_os = "macos")]
fn composed(name: &str) -> String {
    objc2_foundation::NSString::from_str(name).precomposedStringWithCanonicalMapping().to_string()
}

#[cfg(not(target_os = "macos"))]
fn composed(name: &str) -> String {
    name.into()
}

/// A file that can't be read, or there was no room for a copy of it.
#[derive(Debug)]
pub struct Unread(pub(crate) String, pub std::io::Error);

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Unread(name, e) = self;
        match e.kind() {
            _ if is_full(e) => write!(f, "{}", no_room_for(name)),
            ErrorKind::PermissionDenied => write!(f, "{}", kept_from_us(name)),
            _ => write!(f, "“{name}” can’t be read: {e}."),
        }
    }
}

impl std::error::Error for Unread {}

/// What a program of Corvy's or macOS's should have done in a sandbox didn't even begin.
#[derive(Debug)]
struct NotBegun;

impl std::fmt::Display for NotBegun {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the sandbox didn't start")
    }
}

impl std::error::Error for NotBegun {}

/// sandbox-exec ends with numbers of its own if it can't start, or can't start the program
/// in it (sysexits.h). None of those programs uses them.
pub(crate) fn has_begun(ended: std::process::ExitStatus) -> Result<()> {
    if matches!(ended.code(), Some(64..=78)) { Err(NotBegun.into()) } else { Ok(()) }
}

/// It was the Mac: the disk, or a program that is being updated. That says nothing about the
/// file, and passes. What macOS says has a number, what a broken file says has none.
pub(crate) fn by_the_mac(e: &anyhow::Error) -> bool {
    let has_number = |e: &std::io::Error| e.raw_os_error().is_some();
    e.chain().any(|e| e.is::<rusqlite::Error>() || e.is::<NotBegun>() || e.downcast_ref().is_some_and(has_number))
}

pub(crate) fn is_full(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::ReadOnlyFilesystem)
}

/// There was no room for something: in a folder, in a database, or for a copy of a file.
pub(crate) fn no_room(e: &anyhow::Error) -> bool {
    e.chain().any(|e| {
        e.downcast_ref().is_some_and(is_full)
            || e.downcast_ref().is_some_and(|Unread(_, e)| is_full(e))
            || e.downcast_ref::<rusqlite::Error>().is_some_and(|e| e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull))
    })
}

fn no_room_for(name: &str) -> String {
    format!("“{name}” can’t be sent: this Mac’s disk is full.")
}

fn kept_from_us(name: &str) -> String {
    format!("macOS doesn’t let Corvy read “{name}”.")
}

/// Why something can't be made of this file: it is to blame, or the Mac.
fn blames(name: &str, what: &str) -> impl Fn(anyhow::Error) -> anyhow::Error {
    let why = unreadable(name, what);
    move |e| if by_the_mac(&e) { e } else { anyhow!("{why}") }
}

/// Making files ready for one chat.
pub struct Preparing<'a> {
    pub taken: &'a Taken,
    /// The largest file the local server takes.
    pub server: u64,
    /// `inbox` or the window's program: pictures are drawn in its sandbox.
    pub program: &'a Path,
    /// A folder for this file alone.
    pub folder: &'a Path,
    /// Hears how far a video is.
    pub percent: &'a dyn Fn(u8),
    /// Set when the user takes the file away again.
    pub stop: &'a AtomicBool,
}

/// Errors are whole sentences: the window shows them as they are.
impl Preparing<'_> {
    pub fn ready(&self, original: &Path) -> Result<Ready> {
        let (name, size) = glance(original)?;
        self.made(original, &name, size).map_err(|e| {
            if e.is::<Unread>() || !by_the_mac(&e) {
                return e;
            }
            let why = if no_room(&e) { no_room_for(&name) } else { format!("“{name}” couldn’t be added. Try again.") };
            e.context(why)
        })
    }

    /// Says no to what can't go, or is too large, before more of it is read than its beginning.
    pub fn takes(&self, original: &Path) -> Result<()> {
        let (name, size) = glance(original)?;
        self.kind(original, &name, size).map(drop)
    }

    /// What it is, and how large it may be.
    fn kind(&self, original: &Path, name: &str, size: u64) -> Result<(&'static str, u64)> {
        let mime = kind_of(original, name).map_err(|e| Unread(name.into(), e))?;
        if let ("application/octet-stream", Some(what)) = (mime, kinds::named_like(name)) {
            bail!("{}", unreadable(name, what));
        }
        let most = match mime {
            "image/jpeg" | "image/png" | "image/webp" | "image/heic" | "image/tiff" | "image/bmp" | "image/avif" | "image/gif" | "image/jxl"
            | "image/jp2" => MOST_PICTURE,
            "video/mp4" | "video/quicktime" | "video/3gpp" => MOST_VIDEO,
            _ => self.taken.most(FILE, self.server).max(self.taken.most(SOUND, self.server)),
        };
        ensure!(size <= most, too_large(name, size, most));
        Ok((mime, most))
    }

    fn made(&self, original: &Path, name: &str, size: u64) -> Result<Ready> {
        let (mime, most) = self.kind(original, name, size)?;
        let unread = |e: std::io::Error| Unread(name.into(), e);
        // A copy, so that what is sent is what was chosen, also if the original
        // changes or goes. On the same disk it takes no room. avconvert goes by
        // the ending.
        let path = self.folder.join(match mime {
            "video/quicktime" => "original.mov",
            "video/mp4" | "video/3gpp" => "original.mp4",
            _ => "original",
        });
        std::fs::copy(original, &path).map_err(unread)?;
        unlock(&path);
        let file = Ready::file(name, mime, path);
        // From here on only the copy counts: the original may have been saved
        // anew, or swapped, while it was made.
        ensure!(file.size <= most && kind_of(&file.path, name).map_err(unread)? == mime, "“{name}” was changed just now. Add it again.");
        match mime {
            "image/gif" => self.gif(file),
            _ if most == MOST_PICTURE => self.picture(file),
            // A recording may call itself a video, and has no picture in it.
            "video/mp4" if video::only_sound(&file.path) => self.sound(Ready { mime: "audio/mp4".into(), ..file }),
            _ if most == MOST_VIDEO => self.video(file),
            _ if mime.starts_with("video/") => self.as_file(file, VIDEO),
            _ if mime.starts_with("audio/") => self.sound(file),
            _ => self.as_file(file, FILE),
        }
    }

    fn sound(&self, file: Ready) -> Result<Ready> {
        let ms = seconds_of(&file.path, self.folder).map(|s| (s * 1000.0) as u64);
        self.as_file(Ready { ms, ..file }, SOUND)
    }

    /// As this kind of message if the chat takes that, else as a plain file.
    fn as_file(&self, mut file: Ready, kind: &'static str) -> Result<Ready> {
        let fits = |kind: &str| file.size <= self.taken.most(kind, self.server);
        if kind != FILE && self.taken.level(kind, &file.mime) > 0 && fits(kind) {
            file.kind = kind;
            return Ok(file);
        }
        // The WhatsApp bridge takes every GIF for a video, sent as a file too,
        // and refuses it then.
        if file.mime == "image/gif" {
            file.mime = "application/octet-stream".into();
        }
        ensure!(self.taken.level(FILE, &file.mime) > 0, "This chat doesn’t take files like “{}”.", file.name);
        ensure!(fits(FILE), too_large(&file.name, file.size, self.taken.most(FILE, self.server)));
        file.kind = FILE;
        Ok(file)
    }

    /// Always drawn anew, because a photo says where it was taken. If that
    /// doesn't work it is not sent: nobody would notice the place in it.
    fn picture(&self, file: Ready) -> Result<Ready> {
        let original = std::fs::read(&file.path)?;
        let png = self.taken.level(PICTURE, "image/png") > 1;
        let draw = |png| picture::made_ready(self.program, &original, png, LONGEST).map_err(blames(&file.name, "picture"));
        let mut made = draw(png)?;
        // Drawn anew, one of its pages would be left; and each can say where it
        // was taken.
        ensure!(
            made.about.frames < 2 || file.mime != "image/tiff",
            "“{}” has several pages. Save it as a PDF, or compress it to send it as it is.",
            file.name
        );
        if made.about.frames > 1 && file.mime == "image/webp" {
            return self.moving(file, &original, &made);
        }
        if made.about.mime == "image/png" && made.bytes.len() as u64 > self.taken.most(PICTURE, self.server) {
            made = draw(false)?;
        }
        let path = self.folder.join(if made.about.mime == "image/png" { "ready.png" } else { "ready.jpg" });
        std::fs::write(&path, &made.bytes)?;
        let name = with_ending(&file.name, &made.about.mime);
        let ready = Ready { name, mime: made.about.mime.clone(), size: made.bytes.len() as u64, path, ..file };
        self.as_file(with_picture(ready, &made), PICTURE)
    }

    fn gif(&self, file: Ready) -> Result<Ready> {
        let original = std::fs::read(&file.path)?;
        let made = picture::made_ready(self.program, &original, true, LONGEST).map_err(blames(&file.name, "picture"))?;
        if made.about.frames < 2 { self.picture(file) } else { self.moving(file, &original, &made) }
    }

    /// Its pictures go as they are, and nothing that is written beside them.
    fn moving(&self, file: Ready, original: &[u8], made: &picture::Made) -> Result<Ready> {
        let bare = moving::bare(original).map_err(blames(&file.name, "picture"))?;
        // Not over the copy: that is read-only if the original is.
        let path = self.folder.join("ready");
        std::fs::write(&path, &bare)?;
        self.as_file(with_picture(Ready { path, size: bare.len() as u64, ..file }, made), PICTURE)
    }

    fn video(&self, file: Ready) -> Result<Ready> {
        // A chat that takes no videos gets the same as a file.
        let kind = if self.taken.level(VIDEO, "video/mp4") > 0 { VIDEO } else { FILE };
        let most = self.taken.most(kind, self.server);
        let (path, film) = video::made_ready(&file.path, self.folder, most, self.percent, self.stop)
            .map_err(blames(&file.name, "video"))?
            .with_context(|| format!("“{}” is too long: even made small, it is larger than {}.", file.name, megabytes(most)))?;
        // While the Mac is very busy there is sometimes none. Without it the
        // video goes all the same, but shows nothing until it is played.
        let still = || video::still(&path, self.folder, 640).and_then(|png| picture::made_ready(self.program, &png, false, 640)).ok();
        let small = still().or_else(still).map(|made| (made.small, made.about.mime, small_sides(made.about.width, made.about.height)));
        let name = with_ending(&file.name, "video/mp4");
        let size = std::fs::metadata(&path)?.len();
        let sides = Some((film.width, film.height));
        self.as_file(Ready { name, mime: "video/mp4".into(), path, size, sides, ms: Some(film.ms), small, ..file }, kind)
    }
}

fn kind_of(file: &Path, name: &str) -> std::io::Result<&'static str> {
    let mut start = Vec::new();
    std::fs::File::open(file)?.take(4096).read_to_end(&mut start)?;
    Ok(kinds::mime(&start, name))
}

/// The copy of a locked file is locked too, and one from another disk keeps who
/// may delete it: then it would stay here for good.
fn unlock(copy: &Path) {
    for (program, how) in [("/usr/bin/chflags", "0"), ("/bin/chmod", "-N")] {
        let _ = Command::new(program).arg(how).arg(copy).stderr(Stdio::null()).status();
    }
}

fn unreadable(name: &str, what: &str) -> String {
    format!("“{name}” can’t be read as a {what}. To send it as it is, compress it first.")
}

fn with_picture(file: Ready, made: &picture::Made) -> Ready {
    let sides = (made.about.width, made.about.height);
    let small = Some((made.small.clone(), made.about.mime.clone(), small_sides(sides.0, sides.1)));
    Ready { sides: Some(sides), small, ..file }
}

fn small_sides(width: u32, height: u32) -> (u32, u32) {
    let part = f64::from(picture::SMALL) / f64::from(width.max(height)).max(picture::SMALL.into());
    let side = |n: u32| ((f64::from(n) * part).round() as u32).max(1);
    (side(width), side(height))
}

/// "IMG_1.HEIC" was turned into a JPEG: "IMG_1.jpg". An ending that says the
/// same stays, as in "photo.jpeg".
fn with_ending(name: &str, mime: &str) -> String {
    const OTHERS: [&str; 17] =
        ["heic", "heif", "hif", "tif", "tiff", "bmp", "webp", "avif", "jxl", "jp2", "j2k", "jpe", "gif", "mov", "qt", "3gp", "3g2"];
    let good: &[&str] = match mime {
        "image/png" => &["png"],
        "image/jpeg" => &["jpg", "jpeg"],
        _ => &["mp4", "m4v"],
    };
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    if good.contains(&ending.as_str()) {
        return name.into();
    }
    // "Plan 1.2" has no ending.
    let known = OTHERS.contains(&ending.as_str()) || ["png", "jpg", "jpeg", "mp4", "m4v"].contains(&ending.as_str());
    let stem = if known { &name[..name.len() - ending.len() - 1] } else { name };
    format!("{stem}.{}", good[0])
}

fn too_large(name: &str, size: u64, most: u64) -> String {
    format!("“{name}” is too large: {}, and this chat takes {}.", megabytes(size), megabytes(most))
}

pub(crate) fn megabytes(size: u64) -> String {
    match size {
        0..1_000_000 => format!("{} KB", size.div_ceil(1000)),
        1_000_000..10_000_000 => format!("{:.1} MB", size as f64 / 1e6),
        10_000_000..1_000_000_000 => format!("{} MB", size / 1_000_000),
        _ => format!("{:.1} GB", size as f64 / 1e9),
    }
}

/// A program of macOS that opens a film or a sound, which may be a stranger's: of what
/// belongs to the user it can read only this file, it writes only into this folder, and
/// it reaches no network and starts nothing. Nor does it reach the parts of macOS that hand
/// out what others copied and what all programs have set, or load something for whoever
/// asks. What else it needs of macOS differs from Mac to Mac, so that stays open; our own
/// programs get less (ocr.rs).
pub(crate) fn confined(tool: &str, file: &Path, folder: &Path) -> Result<Command> {
    const SANDBOX: &str = r#"(version 1)
(allow default)
(deny network*)
(deny appleevent-send)
(deny lsopen)
(deny process-exec)
(allow process-exec (literal (param "TOOL")))
(deny file-write*)
(allow file-write* (literal "/dev/null") (subpath (param "FOLDER")))
(deny file-read-data (subpath "/Users") (subpath "/Volumes") (subpath "/private/var/folders") (subpath "/private/tmp"))
(allow file-read-data (literal (param "FILE")) (subpath (param "FOLDER")))
(deny mach-lookup
  (global-name-prefix "com.apple.pasteboard") (global-name "com.apple.pboard") (global-name-prefix "com.apple.nsurlsessiond")
  (global-name "com.apple.cfprefsd.agent") (global-name "com.apple.cfprefsd.daemon") (local-name "com.apple.cfprefsd.agent"))
"#;
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command.args(["-p", SANDBOX]);
    let (file, folder) = (file.canonicalize()?, folder.canonicalize()?);
    for (name, path) in [("TOOL", Path::new(tool)), ("FILE", &*file), ("FOLDER", &*folder)] {
        let mut value = std::ffi::OsString::from(name);
        value.push("=");
        value.push(path);
        command.arg("-D").arg(value);
    }
    command.arg(tool).env_clear().env("TMPDIR", &*folder).current_dir("/");
    Ok(command)
}

/// What a program of macOS says, if it is done in time and all went well: a
/// broken file mustn't stop everything that waits behind it. No more than a few
/// lines, as nobody reads them before the end.
pub(crate) fn within(patience: Duration, command: &mut Command) -> Result<Vec<u8>> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let start = Instant::now();
    let ended = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None if start.elapsed() > patience => {
                child.kill()?;
                child.wait()?;
                bail!("it took too long");
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    has_begun(ended)?;
    ensure!(ended.success(), "it didn't work ({ended})");
    let mut said = Vec::new();
    child.stdout.take().context("no stdout")?.take(64 << 10).read_to_end(&mut said)?;
    Ok(said)
}

/// "estimated duration: 1.650083 sec"
fn seconds_of(sound: &Path, folder: &Path) -> Option<f64> {
    let said = within(Duration::from_secs(10), confined("/usr/bin/afinfo", sound, folder).ok()?.arg(sound)).ok()?;
    let said = String::from_utf8_lossy(&said);
    said.split("estimated duration: ").nth(1)?.split(' ').next()?.parse().ok()
}

/// Makes messages out of files, for one chat after the other. What comes out is
/// written down and sent as it is, also if it has to be sent again (outbox.rs).
pub struct Packing<'a> {
    pub store: &'a Store,
    pub client: &'a Client,
    /// Whether the user can send on this network now (`can_send`).
    pub ready: &'a dyn Fn(&str) -> Result<()>,
    /// Set when it isn't to go any more: then the server doesn't get the rest of it.
    pub stop: &'a AtomicBool,
}

/// Reads on until that is set.
pub(crate) struct Stops<'a, R>(pub R, pub &'a AtomicBool);

impl<R: Read> Read for Stops<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if self.1.load(Ordering::Relaxed) { Err(std::io::Error::other("it was taken back")) } else { self.0.read(into) }
    }
}

impl Packing<'_> {
    /// Whether this text can go along with the file. If not, it goes before it on
    /// its own; so does one that is the file's name, because the network would
    /// take it for just that.
    pub fn together(&self, room: &str, file: &Ready, text: &str) -> Result<bool> {
        Ok(text.is_empty() || (file.wave.is_none() && self.taken(room)?.caption(file.kind, text) && text != file.name))
    }

    /// Puts the file onto the local server and returns the message with it.
    pub fn file(&self, room: &str, file: &Ready, text: &str, reply_to: Option<&str>) -> Result<Value> {
        self.taken(room)?;
        self.store.network(room)?.map_or(Ok(()), |n| (self.ready)(&n))?;
        let bytes = std::fs::File::open(&file.path).with_context(|| format!("{} isn’t on this Mac any more", file.called()))?;
        // Only a video needs the small one: the bridges can't make it here.
        let small = match &file.small {
            Some((bytes, mime, _)) if file.kind == VIDEO => Some(self.client.upload(Stops(&bytes[..], self.stop), bytes.len() as u64, mime)?),
            _ => None,
        };
        let url = self.client.upload(Stops(bytes, self.stop), file.size, &file.mime)?;
        Ok(content_of(file, &url, small.as_deref(), text, reply_to))
    }

    fn taken(&self, room: &str) -> Result<Taken> {
        Taken::of(self.store, room)?.context("This chat takes no files any more")
    }
}

/// The message. A `body` that isn't the file's name is the text to it.
fn content_of(file: &Ready, url: &str, small: Option<&str>, text: &str, reply_to: Option<&str>) -> Value {
    let mut info = json!({ "mimetype": file.mime, "size": file.size });
    if let (Some((w, h)), true) = (file.sides, file.kind != FILE) {
        info["w"] = w.into();
        info["h"] = h.into();
    }
    if let Some(ms) = file.ms {
        info["duration"] = ms.into();
    }
    if let (Some(url), Some((bytes, mime, (w, h)))) = (small, &file.small) {
        info["thumbnail_url"] = url.into();
        info["thumbnail_info"] = json!({ "mimetype": mime, "size": bytes.len(), "w": w, "h": h });
    }
    let body = if text.is_empty() { &file.name } else { text };
    let mut content = json!({ "msgtype": file.kind, "body": body, "filename": file.name, "url": url, "info": info });
    if let Some(wave) = &file.wave {
        content["org.matrix.msc3245.voice"] = json!({});
        content["org.matrix.msc1767.audio"] = json!({ "duration": file.ms, "waveform": wave });
    }
    if let Some(id) = reply_to {
        content["m.relates_to"] = answer_to(id);
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{passes, reason};
    use std::cell::Cell;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_full_disk_and_a_file_that_is_kept_from_corvy_are_said_in_plain_words() {
        let said = |number| {
            let e = anyhow::Error::from(Unread("plan.pdf".into(), std::io::Error::from_raw_os_error(number)));
            (e.to_string(), no_room(&e.context("more")))
        };
        assert_eq!(said(libc::ENOSPC), ("“plan.pdf” can’t be sent: this Mac’s disk is full.".into(), true));
        assert_eq!(said(libc::EACCES), ("macOS doesn’t let Corvy read “plan.pdf”.".into(), false));
        assert_eq!(said(libc::EPERM), ("macOS doesn’t let Corvy read “plan.pdf”.".into(), false));
        assert!(no_room(&anyhow::Error::from(std::io::Error::from_raw_os_error(libc::ENOSPC)).context("more")));
        assert!(!no_room(&anyhow::anyhow!("something else")));
    }

    /// Takes files and says how large they may be.
    fn server() -> (String, Arc<Mutex<Vec<(String, Vec<u8>)>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let uploads = Arc::new(Mutex::new(Vec::new()));
        let log = uploads.clone();
        std::thread::spawn(move || {
            for conn in l.incoming() {
                let mut conn = BufReader::new(conn.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    conn.read_line(&mut head).unwrap();
                }
                let field = |name: &str| head.lines().find_map(|l| l.to_lowercase().strip_prefix(name).map(|v| v.trim().to_string()));
                assert!(field("transfer-encoding:").is_none(), "its length is said before");
                let mut body = vec![0; field("content-length:").map_or(0, |l| l.parse().unwrap())];
                conn.read_exact(&mut body).unwrap();
                let answer = if head.contains("/media/config") {
                    json!({ "m.upload.size": 25_165_824 })
                } else {
                    assert!(head.starts_with("POST /_matrix/media/v3/upload "), "{head}");
                    let mut all = log.lock().unwrap();
                    all.push((field("content-type:").unwrap(), body));
                    json!({ "content_uri": format!("mxc://x/{}", all.len()) })
                }
                .to_string();
                write!(conn.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
        (at, uploads)
    }

    struct Chat {
        dir: tempfile::TempDir,
        store: Store,
        client: Client,
        uploads: Arc<Mutex<Vec<(String, Vec<u8>)>>>,
        logged_out: Cell<bool>,
    }

    impl Chat {
        fn new() -> Chat {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
            store.ensure_room("!r:x", "join").unwrap();
            store.db.execute("UPDATE rooms SET network = 'whatsapp'", []).unwrap();
            let features = json!({ "file": {
                "m.image": { "mime_types": { "image/jpeg": 2, "image/gif": -2 }, "caption": 2, "max_caption_length": 20, "max_size": 9_000_000, "more": 1 },
                "m.video": { "mime_types": { "video/mp4": 2 }, "caption": 1 },
                "m.audio": { "mime_types": { "audio/mpeg": 2 }, "caption": -1 },
                "m.file": { "mime_types": { "*/*": 2 }, "caption": 2 },
                "m.sticker": { "mime_types": { "image/webp": 2 } } } });
            store.set_files_taken("!r:x", taken_in(&features).as_deref()).unwrap();
            let (at, uploads) = server();
            Chat { dir, store, client: Client::new(&at, "token"), uploads, logged_out: Cell::new(false) }
        }

        fn file(&self, kind: &'static str, name: &str, mime: &str) -> Ready {
            let path = self.dir.path().join(name);
            std::fs::write(&path, name).unwrap();
            let small = (kind == VIDEO).then(|| (b"still".to_vec(), "image/jpeg".to_string(), (256, 144)));
            let (sides, ms) = ((kind != FILE).then_some((1920, 1080)), (kind == VIDEO).then_some(12_500));
            Ready { kind, name: name.into(), mime: mime.into(), path, size: name.len() as u64, sides, ms, small, wave: None }
        }

        fn packing<T>(&self, client: &Client, how: impl FnOnce(&Packing) -> T) -> T {
            let ready = |network: &str| if self.logged_out.get() { bail!("{network} is logged out") } else { Ok(()) };
            how(&Packing { store: &self.store, client, ready: &ready, stop: &AtomicBool::new(false) })
        }

        fn pack(&self, file: &Ready, text: &str, reply_to: Option<&str>) -> Result<Value> {
            self.packing(&self.client, |p| p.file("!r:x", file, text, reply_to))
        }
    }

    #[test]
    fn what_a_chat_takes() {
        let c = Chat::new();
        let kept = c.store.files_taken("!r:x").unwrap().unwrap();
        assert!(!kept.contains("sticker") && !kept.contains("more"), "{kept}");
        let taken = Taken::of(&c.store, "!r:x").unwrap().unwrap();
        for (kind, mime, level) in [
            (PICTURE, "image/jpeg", 2), (PICTURE, "image/jpeg; q=1", 2), (PICTURE, "image/gif", -2), (PICTURE, "image/tiff", -2),
            (FILE, "anything/else", 2), (SOUND, "audio/ogg", -2), ("m.sticker", "image/webp", -2),
        ] {
            assert_eq!(taken.level(kind, mime), level, "{kind} {mime}");
        }
        let family = Taken(serde_json::from_str(r#"{"m.image":{"mime_types":{"image/*":1,"image/png":0}}}"#).unwrap());
        assert_eq!((family.level(PICTURE, "image/jpeg"), family.level(PICTURE, "image/png")), (1, 0));
        assert_eq!((taken.most(PICTURE, 20), taken.most(PICTURE, 1 << 40), taken.most(VIDEO, 20)), (20, 9_000_000, 20));
        assert!(taken.caption(PICTURE, &"ü".repeat(20)) && !taken.caption(PICTURE, &"ü".repeat(21)) && !taken.caption(SOUND, "a"));
        for no in [json!({}), json!({ "file": {} }), json!({ "file": { "m.file": { "mime_types": { "*/*": 0 } } } }), json!({ "file": 2 })] {
            assert_eq!(taken_in(&no), None);
        }
        assert!(Taken::of(&c.store, "!unknown:x").unwrap().is_none());
        assert_eq!(c.client.upload_limit().unwrap(), Some(25_165_824));
    }

    #[test]
    fn a_file_is_put_onto_the_server_and_its_message_says_what_it_is() {
        let c = Chat::new();
        let picture = c.pack(&c.file(PICTURE, "a.jpg", "image/jpeg"), "From today", Some("$q")).unwrap();
        assert_eq!(picture, json!({ "msgtype": "m.image", "body": "From today", "filename": "a.jpg", "url": "mxc://x/1",
            "info": { "mimetype": "image/jpeg", "size": 5, "w": 1920, "h": 1080 }, "m.relates_to": { "m.in_reply_to": { "event_id": "$q" } } }));
        // Read back, one without a text has none: its name stands there.
        let video = c.pack(&c.file(VIDEO, "b.mp4", "video/mp4"), "", None).unwrap();
        assert_eq!(video, json!({ "msgtype": "m.video", "body": "b.mp4", "filename": "b.mp4", "url": "mxc://x/3",
            "info": { "mimetype": "video/mp4", "size": 5, "w": 1920, "h": 1080, "duration": 12_500,
                "thumbnail_url": "mxc://x/2", "thumbnail_info": { "mimetype": "image/jpeg", "size": 5, "w": 256, "h": 144 } } }));
        let uploads = c.uploads.lock().unwrap();
        let types: Vec<_> = uploads.iter().map(|(mime, bytes)| (mime.as_str(), bytes.as_slice())).collect();
        assert_eq!(types, [("image/jpeg", &b"a.jpg"[..]), ("image/jpeg", b"still"), ("video/mp4", b"b.mp4")]);
    }

    /// What was recorded is a voice message for every bridge, and nothing goes
    /// along with it: the words in the field are a message of their own.
    #[test]
    fn a_voice_message_is_one_and_goes_alone() {
        let c = Chat::new();
        let path = c.dir.path().join("ready");
        std::fs::write(&path, "opus").unwrap();
        let ready = Ready::voice("Voice message.ogg", "audio/ogg; codecs=opus", path, 12_346, vec![0, 50, 100]);
        assert!(!c.packing(&c.client, |p| p.together("!r:x", &ready, "Listen")).unwrap());
        assert_eq!(c.pack(&ready, "", None).unwrap(), json!({
            "msgtype": "m.audio", "body": "Voice message.ogg", "filename": "Voice message.ogg", "url": "mxc://x/1",
            "info": { "mimetype": "audio/ogg; codecs=opus", "size": 4, "duration": 12_346 },
            "org.matrix.msc3245.voice": {},
            "org.matrix.msc1767.audio": { "duration": 12_346, "waveform": [0, 50, 100] },
        }));
    }

    #[test]
    fn a_text_goes_along_where_the_network_takes_it_and_shows_it_as_one() {
        let c = Chat::new();
        let taken = Taken::of(&c.store, "!r:x").unwrap().unwrap();
        assert_eq!(["picture", "video", "sound", "file"].map(|looks| taken.words_with(looks)), [20, 1 << 40, 0, 1 << 40]);
        // With a sound, too long for a picture, and one that would be taken for
        // the file's name.
        for (kind, name, text, along) in [
            (PICTURE, "a.jpg", "Look", true), (SOUND, "a.mp3", "Listen", false), (SOUND, "a.mp3", "", true),
            (PICTURE, "b.jpg", "longer than twenty letters", false), (PICTURE, "c.jpg", "c.jpg", false),
        ] {
            let file = c.file(kind, name, "a/b");
            assert_eq!(c.packing(&c.client, |p| p.together("!r:x", &file, text)).unwrap(), along, "{name}: {text}");
        }
    }

    #[test]
    fn what_doesnt_go_says_why_and_whether_it_may_soon() {
        let c = Chat::new();
        let file = c.file(PICTURE, "a.jpg", "image/jpeg");
        let no = |sent: Result<Value>| { let e = sent.unwrap_err(); (reason(&e), passes(&e)) };
        c.logged_out.set(true);
        assert_eq!(no(c.pack(&file, "Hi", None)), ("Whatsapp is logged out.".into(), false));
        c.logged_out.set(false);
        assert!(c.uploads.lock().unwrap().is_empty());
        let gone = Client::new("http://127.0.0.1:1", "token");
        assert_eq!(no(c.packing(&gone, |p| p.file("!r:x", &file, "Hi", None))), ("Corvy’s server isn’t running right now.".into(), true));
        // Swept away behind Corvy's back.
        std::fs::remove_file(&file.path).unwrap();
        let (why, soon) = no(c.pack(&file, "", None));
        assert!(why.starts_with("“a.jpg” isn’t on this Mac any more") && !soon, "{why}");
        c.store.set_files_taken("!r:x", None).unwrap();
        assert_eq!(no(c.pack(&file, "", None)), ("This chat takes no files any more.".into(), false));
    }

    /// It opens what strangers sent.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_of_macos_reads_only_this_file_and_writes_only_there() {
        let (mine, theirs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let put = |dir: &tempfile::TempDir, name: &str| { let file = dir.path().join(name); std::fs::write(&file, b"made up").unwrap(); file };
        let (file, beside, there) = (put(&mine, "a"), put(&mine, "b"), theirs.path().to_path_buf());
        let does = |tool: &str, args: &[&Path]| within(Duration::from_secs(5), confined(tool, &file, &there).unwrap().args(args)).ok();
        assert_eq!(does("/bin/cat", &[&file]).as_deref(), Some(&b"made up"[..]));
        assert_eq!(does("/bin/cat", &[&beside]), None);
        assert!(does("/bin/cp", &[&file, &there.join("a")]).is_some() && there.join("a").exists());
        assert_eq!(does("/bin/cp", &[&file, &mine.path().join("c")]), None);
        assert_eq!(does("/usr/bin/env", &[Path::new("/bin/cat"), &file]), None);
        let listens = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listens.local_addr().unwrap().port().to_string();
        assert_eq!(does("/usr/bin/nc", &[Path::new("-z"), Path::new("127.0.0.1"), Path::new(&port)]), None);
        // The settings of all programs, which macOS tells whoever asks.
        let settings = [Path::new("read"), Path::new("-g")];
        assert!(within(Duration::from_secs(5), Command::new("/usr/bin/defaults").args(settings)).is_ok_and(|all| !all.is_empty()));
        assert_eq!(does("/usr/bin/defaults", &settings), None);
    }

    #[test]
    fn a_program_that_never_ends_is_ended() {
        let start = Instant::now();
        assert!(within(Duration::from_millis(100), Command::new("/bin/sleep").arg("30")).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(within(Duration::from_secs(9), Command::new("/bin/echo").arg("made up")).unwrap(), b"made up\n");
        assert!(within(Duration::from_secs(9), &mut Command::new("/usr/bin/false")).is_err());
    }

    #[test]
    fn a_name_says_what_the_file_is_now() {
        for (name, mime, now) in [
            ("IMG_1.HEIC", "image/jpeg", "IMG_1.jpg"), ("a.JPEG", "image/jpeg", "a.JPEG"), ("a.jpg", "image/png", "a.png"),
            ("Plan 1.2", "image/png", "Plan 1.2.png"), ("clip.MOV", "video/mp4", "clip.mp4"), ("a.m4v", "video/mp4", "a.m4v"),
            ("photo", "image/jpeg", "photo.jpg"), ("İ.İ", "image/jpeg", "İ.İ.jpg"),
        ] {
            assert_eq!(with_ending(name, mime), now);
        }
        assert_eq!([megabytes(1), megabytes(2_500_000), megabytes(104_857_600), megabytes(2_097_152_000)], ["1 KB", "2.5 MB", "104 MB", "2.1 GB"]);
    }
}
