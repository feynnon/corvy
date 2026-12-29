//! Sending files, as the owner. Only the app does this: a file is a message in
//! the user's name, so there is no command and no MCP tool for it.
//!
//! First a file is made ready: copied to a folder of Corvy's own, turned into
//! what the chat takes, and rid of the place it was taken. That happens as soon
//! as the user has chosen it, so that what doesn't work shows before anything is
//! sent. Then it goes to the local server and from there to the bridge.

use anyhow::{anyhow, bail, ensure, Context, Result};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crate::matrix::{answer_to, text_message, Client, NoAnswer};
use crate::store::Store;
use crate::{kinds, moving, picture, video};

const PICTURE: &str = "m.image";
const VIDEO: &str = "m.video";
const SOUND: &str = "m.audio";
const FILE: &str = "m.file";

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
    let kept: Map<String, Value> = [PICTURE, VIDEO, SOUND, FILE]
        .into_iter()
        .filter_map(|kind| {
            let mut one = Map::new();
            for key in ["mime_types", "caption", "max_caption_length", "max_size"] {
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

    fn any(&self) -> bool {
        self.0.values().any(|kind| kind["mime_types"].as_object().is_some_and(|m| m.values().any(|l| l.as_i64() > Some(0))))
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
        let Some(kind) = self.0.get(kind) else { return false };
        let most = kind["max_caption_length"].as_u64().filter(|n| *n > 0).unwrap_or(u64::MAX);
        kind["caption"].as_i64() > Some(0) && text.chars().count() as u64 <= most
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
}

impl Ready {
    /// A plain file, as it is.
    pub fn file(name: &str, mime: &str, path: PathBuf) -> Ready {
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        Ready { kind: FILE, name: name.into(), mime: mime.into(), path, size, sides: None, ms: None, small: None }
    }

    /// How the window shows it: picture, video, sound or file.
    pub fn looks(&self) -> &'static str {
        match self.kind {
            PICTURE => "picture",
            VIDEO => "video",
            SOUND => "sound",
            _ => "file",
        }
    }
}

/// What can be said about a file at once, without reading it: that opening it
/// may take long, if it first has to come from iCloud.
pub fn glance(file: &Path) -> Result<(String, u64)> {
    let name = name_of(file);
    let about = match std::fs::metadata(file) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => bail!("macOS doesn’t let Corvy read “{name}”."),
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
        let unread = |e: std::io::Error| anyhow!("“{name}” can’t be read: {e}.");
        let mime = kind_of(original, &name).map_err(unread)?;
        if let ("application/octet-stream", Some(what)) = (mime, kinds::named_like(&name)) {
            bail!("{}", unreadable(&name, what));
        }
        let most = match mime {
            "image/jpeg" | "image/png" | "image/webp" | "image/heic" | "image/tiff" | "image/bmp" | "image/avif" | "image/gif" | "image/jxl"
            | "image/jp2" => MOST_PICTURE,
            "video/mp4" | "video/quicktime" | "video/3gpp" => MOST_VIDEO,
            _ => self.taken.most(FILE, self.server).max(self.taken.most(SOUND, self.server)),
        };
        ensure!(size <= most, too_large(&name, size, most));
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
        let file = Ready::file(&name, mime, path);
        // From here on only the copy counts: the original may have been saved
        // anew, or swapped, while it was made.
        ensure!(file.size <= most && kind_of(&file.path, &name).map_err(unread)? == mime, "“{name}” was changed just now. Add it again.");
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
        let ms = seconds_of(&file.path).map(|s| (s * 1000.0) as u64);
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
        let draw = |png| {
            picture::made_ready(self.program, &original, png, LONGEST)
                .map_err(|_| anyhow!(unreadable(&file.name, "picture")))
        };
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
        let made = picture::made_ready(self.program, &original, true, LONGEST).map_err(|_| anyhow!(unreadable(&file.name, "picture")))?;
        if made.about.frames < 2 { self.picture(file) } else { self.moving(file, &original, &made) }
    }

    /// Its pictures go as they are, and nothing that is written beside them.
    fn moving(&self, file: Ready, original: &[u8], made: &picture::Made) -> Result<Ready> {
        let bare = moving::bare(original).map_err(|_| anyhow!(unreadable(&file.name, "picture")))?;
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
            .map_err(|_| anyhow!(unreadable(&file.name, "video")))?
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

fn megabytes(size: u64) -> String {
    match size {
        0..1_000_000 => format!("{} KB", size.div_ceil(1000)),
        1_000_000..10_000_000 => format!("{:.1} MB", size as f64 / 1e6),
        10_000_000..1_000_000_000 => format!("{} MB", size / 1_000_000),
        _ => format!("{:.1} GB", size as f64 / 1e9),
    }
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
    ensure!(ended.success(), "it didn't work ({ended})");
    let mut said = Vec::new();
    child.stdout.take().context("no stdout")?.take(64 << 10).read_to_end(&mut said)?;
    Ok(said)
}

/// "estimated duration: 1.650083 sec"
fn seconds_of(sound: &Path) -> Option<f64> {
    let said = within(Duration::from_secs(10), Command::new("/usr/bin/afinfo").arg(sound)).ok()?;
    let said = String::from_utf8_lossy(&said);
    said.split("estimated duration: ").nth(1)?.split(' ').next()?.parse().ok()
}

/// A file on its way out, over every try.
pub struct Outgoing {
    /// The number the window knows it by.
    pub id: String,
    pub ready: Ready,
    /// Set when the user takes it away: it doesn't go then, unless it just has.
    gone: Arc<AtomicBool>,
    /// Its own for good: the server sends nothing twice under the same one.
    txn: String,
    /// Where it and its small picture are on the local server.
    uploaded: Option<(String, Option<String>)>,
    /// What was sent when the server gave no answer. Nobody knows whether it
    /// got it, so exactly this is sent again before anything else. With it, the
    /// text that went along.
    unsure: Option<(Value, Option<String>)>,
    /// The same about that text alone, for when the file is taken away. Goes
    /// before that if the user empties the field.
    pub doubt: Option<Unsure>,
}

impl Outgoing {
    pub fn new(ready: Ready, id: &str, gone: Arc<AtomicBool>) -> Outgoing {
        let txn = format!("file{}-{id}", jiff::Timestamp::now().as_nanosecond());
        Outgoing { id: id.into(), ready, gone, txn, uploaded: None, unsure: None, doubt: None }
    }

    fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }
}

/// A text nobody knows the fate of: it went alone and got no answer, or with a
/// file that was taken away since. It stays that until it is settled, whatever
/// goes wrong meanwhile. The same text again, to the same message, is the same.
/// The window writes it down with the text, so it outlasts a restart too.
#[derive(Clone, Serialize, Deserialize)]
pub struct Unsure {
    content: Value,
    txn: String,
    when: SystemTime,
    /// The text in the field was another one since.
    #[serde(skip)]
    changed: bool,
}

impl Unsure {
    /// Later the same words are meant as a new message. As long as the text just
    /// stands there it is the same one, also over days and a restart.
    const LASTS: Duration = Duration::from_secs(7 * 24 * 3600);
    /// Changed and changed back it is probably a slip that was put right.
    const CHANGED: Duration = Duration::from_secs(3600);

    fn now(content: Value, txn: String) -> Unsure {
        Unsure { content, txn, when: SystemTime::now(), changed: false }
    }

    fn new(text: &str, reply_to: Option<&str>) -> Unsure {
        Unsure::now(text_message(text, None, reply_to), format!("app{}", jiff::Timestamp::now().as_nanosecond()))
    }

    pub fn text(&self) -> &str {
        self.content["body"].as_str().unwrap_or_default()
    }

    pub fn reply_to(&self) -> Option<&str> {
        self.content["m.relates_to"]["m.in_reply_to"]["event_id"].as_str()
    }

    /// This stands in the field now.
    pub fn stands(&mut self, text: &str) {
        self.changed |= text.trim() != self.text();
    }

    fn is(&self, text: &str, reply_to: Option<&str>) -> bool {
        let answers = self.content.get("m.relates_to") == reply_to.map(answer_to).as_ref();
        let lasts = if self.changed { Self::CHANGED } else { Self::LASTS };
        self.text() == text && answers && self.when.elapsed().unwrap_or_default() < lasts
    }
}

/// Sends a text on its own. `unsure` is what the last try in this chat left, and
/// what this one leaves. `goes` hears what is sent right before it is: until
/// this returns, nobody knows whether it arrived. Returns the id of the message.
pub fn send_text(client: &Client, room: &str, text: &str, reply_to: Option<&str>, unsure: &mut Option<Unsure>, goes: &dyn Fn(&Unsure)) -> Result<String> {
    let (mut one, mut again) = match unsure.take() {
        Some(before) if before.is(text, reply_to) => (before, true),
        _ => (Unsure::new(text, reply_to), false),
    };
    let sent = (|| {
        // The file it went with isn't wanted any more, so that message can't be
        // sent again; but the server knows whether it got it.
        if let Some(file) = one.content["url"].as_str() {
            if let Some(id) = client.message_with(room, file)? {
                return Ok(id);
            }
            (one, again) = (Unsure::new(text, reply_to), false);
        }
        goes(&one);
        client.send_message(room, &one.content, &one.txn)
    })();
    sent.map_err(|e| {
        let unknown = again || e.is::<NoAnswer>();
        if unknown {
            *unsure = Some(one);
        }
        not_sent("The text", e, unknown)
    })
}

pub struct Sending<'a> {
    pub store: &'a Store,
    pub client: &'a Client,
    /// Whether the user can send on this network now (`can_send`).
    pub ready: &'a dyn Fn(&str) -> Result<()>,
    /// Hears of the text right before it goes, alone or with a file (`send_text`).
    pub goes: &'a dyn Fn(&Unsure),
}

/// How far it got. What was sent is out; the rest stays with the user.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// The numbers of the files that went.
    pub sent: Vec<String>,
    pub text_sent: bool,
    pub error: Option<String>,
}

impl Sending<'_> {
    /// Sends the files in their order, the text with the first of them; both
    /// as an answer to `reply_to`, if there is one. What the last try left
    /// unsure goes before all others. `step` hears which one it is at. A file
    /// that is taken away meanwhile is passed over. Ends at the first thing that
    /// doesn't work.
    pub fn send(&self, room: &str, files: &mut [Outgoing], text: &str, reply_to: Option<&str>, unsure: &mut Option<Unsure>, step: &dyn Fn(usize)) -> Outcome {
        let mut done = Outcome { text_sent: text.is_empty(), ..Default::default() };
        if let Err(e) = self.all(room, files, text, reply_to, unsure, step, &mut done) {
            done.error = Some(format!("{e:#}"));
        }
        done
    }

    #[allow(clippy::too_many_arguments)]
    fn all(
        &self,
        room: &str,
        files: &mut [Outgoing],
        text: &str,
        reply_to: Option<&str>,
        unsure: &mut Option<Unsure>,
        step: &dyn Fn(usize),
        done: &mut Outcome,
    ) -> Result<()> {
        let taken = Taken::of(self.store, room)?.context("this chat takes no files")?;
        self.logged_in(room)?;
        let mut quote = reply_to;
        // Changed, it is another one.
        *unsure = unsure.take().filter(|u| u.is(text, reply_to));
        files.sort_by_key(|f| f.unsure.is_none());
        for (n, file) in files.iter_mut().enumerate() {
            if file.is_gone() {
                *unsure = file.doubt.take().filter(|u| u.is(text, quote)).or(unsure.take());
                continue;
            }
            step(n);
            let name = file.ready.name.clone();
            let failed = |e, unknown| not_sent(&format!("“{name}”"), e, unknown);
            if let Some((content, with)) = &file.unsure {
                let doubt = (with.as_deref() == Some(text)).then(|| Unsure::now(content.clone(), file.txn.clone()));
                doubt.iter().for_each(self.goes);
                if let Err(e) = self.client.send_message(room, content, &file.txn) {
                    file.doubt = doubt.or(file.doubt.take());
                    return Err(failed(e, true));
                }
                done.text_sent |= doubt.is_some();
                quote = quote.filter(|id| content["m.relates_to"] != answer_to(id));
                done.sent.push(file.id.clone());
                continue;
            }
            let up = self.upload(file);
            // Its copy went with it, so that is no error.
            if file.is_gone() {
                continue;
            }
            up.with_context(|| format!("“{name}” wasn’t sent"))?;
            // A text that may be there already goes first and alone: with a file
            // it would be there twice.
            let together = !done.text_sent && unsure.is_none() && taken.caption(file.ready.kind, text) && text != file.ready.name;
            if !done.text_sent && !together {
                send_text(self.client, room, text, quote.take(), unsure, self.goes)?;
                done.text_sent = true;
            }
            let content = content_of(file, together.then_some(text), quote);
            if file.is_gone() {
                continue;
            }
            let doubt = together.then(|| Unsure::now(content.clone(), file.txn.clone()));
            doubt.iter().for_each(self.goes);
            if let Err(e) = self.client.send_message(room, &content, &file.txn) {
                let unknown = e.is::<NoAnswer>();
                file.doubt = doubt.filter(|_| unknown);
                file.unsure = unknown.then(|| (content, together.then(|| text.to_string())));
                return Err(failed(e, unknown));
            }
            done.text_sent |= together;
            quote = None;
            done.sent.push(file.id.clone());
        }
        // With every file taken away the text waits too: it was about them.
        if !done.text_sent && !done.sent.is_empty() {
            send_text(self.client, room, text, quote, unsure, self.goes)?;
            done.text_sent = true;
        }
        Ok(())
    }

    fn logged_in(&self, room: &str) -> Result<()> {
        let network: Option<String> =
            self.store.db.query_row("SELECT network FROM rooms WHERE room_id = ?1", [room], |r| r.get(0)).optional()?.flatten();
        network.map_or(Ok(()), |n| (self.ready)(&n))
    }

    fn upload(&self, file: &mut Outgoing) -> Result<()> {
        if file.uploaded.is_some() {
            return Ok(());
        }
        let ready = &file.ready;
        let bytes = std::fs::File::open(&ready.path).context("it isn’t on this Mac any more")?;
        // Only a video needs the small one: the bridges can't make it here.
        let small = match &ready.small {
            Some((bytes, mime, _)) if ready.kind == VIDEO => Some(self.client.upload(&bytes[..], bytes.len() as u64, mime)?),
            _ => None,
        };
        file.uploaded = Some((self.client.upload(bytes, ready.size, &ready.mime)?, small));
        Ok(())
    }
}

/// `unknown`: without an answer to this try or one before, it would be wrong to
/// say it wasn't sent.
fn not_sent(what: &str, e: anyhow::Error, unknown: bool) -> anyhow::Error {
    if !unknown {
        return e.context(format!("{what} wasn’t sent"));
    }
    let why = if e.is::<NoAnswer>() { "Corvy’s server gave no answer".into() } else { format!("{e:#}") };
    anyhow!("{what} may not have been sent: {why}. Send it again; it doesn’t arrive twice.")
}

/// The message. A `body` that isn't the file's name is the text to it.
fn content_of(file: &Outgoing, text: Option<&str>, reply_to: Option<&str>) -> Value {
    let ready = &file.ready;
    let (url, small) = file.uploaded.clone().unwrap_or_default();
    let mut info = json!({ "mimetype": ready.mime, "size": ready.size });
    if let (Some((w, h)), true) = (ready.sides, ready.kind != FILE) {
        info["w"] = w.into();
        info["h"] = h.into();
    }
    if let Some(ms) = ready.ms {
        info["duration"] = ms.into();
    }
    if let (Some(url), Some((bytes, mime, (w, h)))) = (small, &ready.small) {
        info["thumbnail_url"] = url.into();
        info["thumbnail_info"] = json!({ "mimetype": mime, "size": bytes.len(), "w": w, "h": h });
    }
    let mut content = json!({ "msgtype": ready.kind, "body": text.unwrap_or(&ready.name), "filename": ready.name, "url": url, "info": info });
    if let Some(id) = reply_to {
        content["m.relates_to"] = answer_to(id);
    }
    content
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// What the server does with the next message.
    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        Fine,
        /// Says no.
        Refuses,
        /// Takes it, and the connection breaks off.
        Silent,
        /// The connection breaks off before it has taken it.
        Deaf,
    }

    #[derive(Default)]
    struct Heard {
        uploads: Vec<(String, Vec<u8>)>,
        /// Each message once, by its transaction, as Tuwunel does it.
        messages: Vec<(String, Value)>,
        moods: Vec<Mood>,
        /// What the user does as soon as a message has arrived.
        then: Option<Box<dyn FnMut() + Send>>,
    }

    fn server() -> (String, Arc<Mutex<Heard>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(Heard::default()));
        let log = heard.clone();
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
                let path = head.split(' ').nth(1).unwrap().to_string();
                let mut heard = log.lock().unwrap();
                let mut code = "200 OK";
                let answer;
                if path.ends_with("/media/v3/upload") {
                    heard.uploads.push((field("content-type:").unwrap(), body));
                    answer = json!({ "content_uri": format!("mxc://x/{}", heard.uploads.len()) });
                } else if path.ends_with("/media/config") {
                    answer = json!({ "m.upload.size": 25_165_824 });
                } else if path.contains("/rooms/%21r%3Ax/messages?dir=b") {
                    let all = heard.messages.iter().rev().enumerate();
                    answer = json!({ "chunk": all.map(|(n, (_, m))| json!({ "event_id": format!("$m{n}"), "content": m })).collect::<Vec<_>>() });
                } else {
                    assert!(path.contains("/rooms/%21r%3Ax/send/m.room.message/"), "{path}");
                    let txn = path.rsplit('/').next().unwrap().to_string();
                    let mood = if heard.moods.is_empty() { Mood::Fine } else { heard.moods.remove(0) };
                    if mood == Mood::Refuses {
                        code = "500 Internal Server Error";
                        answer = json!({ "error": "disk full" });
                    } else {
                        let known = heard.messages.iter().position(|(t, _)| *t == txn);
                        let n = match known {
                            Some(n) => n,
                            None if mood == Mood::Deaf => 0,
                            None => {
                                heard.messages.push((txn, serde_json::from_slice(&body).unwrap()));
                                heard.then.iter_mut().for_each(|then| then());
                                heard.messages.len() - 1
                            }
                        };
                        if mood != Mood::Fine {
                            continue;
                        }
                        answer = json!({ "event_id": format!("$e{n}") });
                    }
                }
                let answer = answer.to_string();
                write!(conn.get_mut(), "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
        (at, heard)
    }

    struct Chat {
        dir: tempfile::TempDir,
        store: Store,
        client: Client,
        heard: Arc<Mutex<Heard>>,
        logged_out: Cell<bool>,
        steps: RefCell<Vec<usize>>,
        unsure: RefCell<Option<Unsure>>,
        /// What was said right before a text went, as it is written down.
        went: RefCell<Vec<String>>,
        /// What the user does while it is at this file.
        at_step: RefCell<Box<dyn FnMut(usize)>>,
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
            let (at, heard) = server();
            let client = Client::new(&at, "token");
            Chat { dir, store, client, heard, logged_out: Cell::new(false), steps: Default::default(), unsure: Default::default(), went: Default::default(), at_step: RefCell::new(Box::new(|_| ())) }
        }

        fn file(&self, kind: &'static str, name: &str, mime: &str) -> Outgoing {
            let path = self.dir.path().join(name);
            std::fs::write(&path, name).unwrap();
            let small = (kind == VIDEO).then(|| (b"still".to_vec(), "image/jpeg".to_string(), (256, 144)));
            let (sides, ms) = ((kind != FILE).then_some((1920, 1080)), (kind == VIDEO).then_some(12_500));
            Outgoing::new(Ready { kind, name: name.into(), mime: mime.into(), path, size: name.len() as u64, sides, ms, small }, name, Default::default())
        }

        fn picture(&self, name: &str) -> Outgoing {
            self.file(PICTURE, name, "image/jpeg")
        }

        fn send(&self, files: &mut [Outgoing], text: &str, reply_to: Option<&str>) -> Outcome {
            let ready = |network: &str| if self.logged_out.get() { bail!("{network} is logged out") } else { Ok(()) };
            let sending = Sending { store: &self.store, client: &self.client, ready: &ready, goes: &|u| self.went.borrow_mut().push(serde_json::to_string(u).unwrap()) };
            sending.send("!r:x", files, text, reply_to, &mut self.unsure.borrow_mut(), &|n| {
                self.steps.borrow_mut().push(n);
                (self.at_step.borrow_mut())(n);
            })
        }

        fn moods(&self, moods: &[Mood]) {
            self.heard.lock().unwrap().moods = moods.to_vec();
        }

        /// Each message as "kind: text", with ↩ if it is an answer.
        fn sent(&self) -> Vec<String> {
            let heard = self.heard.lock().unwrap();
            let one = |m: &Value| {
                let answer = if m["m.relates_to"]["m.in_reply_to"]["event_id"] == "$q" { "↩ " } else { "" };
                let file = m["filename"].as_str().filter(|f| *f != m["body"]).map(|f| format!(" [{f}]")).unwrap_or_default();
                format!("{answer}{}: {}{file}", m["msgtype"].as_str().unwrap(), m["body"].as_str().unwrap())
            };
            heard.messages.iter().map(|(_, m)| one(m)).collect()
        }
    }

    fn all(ids: &[&str]) -> Outcome {
        Outcome { sent: ids.iter().map(|id| id.to_string()).collect(), text_sent: true, error: None }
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
    fn the_text_goes_with_the_first_file() {
        let c = Chat::new();
        let mut files = [c.picture("a.jpg"), c.file(VIDEO, "b.mp4", "video/mp4"), c.file(FILE, "c.pdf", "application/pdf")];
        assert_eq!(c.send(&mut files, "From today", Some("$q")), all(&["a.jpg", "b.mp4", "c.pdf"]));
        assert_eq!(c.sent(), ["↩ m.image: From today [a.jpg]", "m.video: b.mp4", "m.file: c.pdf"]);
        assert_eq!(*c.steps.borrow(), [0, 1, 2]);
        let heard = c.heard.lock().unwrap();
        let types: Vec<_> = heard.uploads.iter().map(|(mime, bytes)| (mime.as_str(), bytes.as_slice())).collect();
        assert_eq!(types, [("image/jpeg", &b"a.jpg"[..]), ("image/jpeg", b"still"), ("video/mp4", b"b.mp4"), ("application/pdf", b"c.pdf")]);
        assert_eq!(heard.messages[0].1["info"], json!({ "mimetype": "image/jpeg", "size": 5, "w": 1920, "h": 1080 }));
        assert_eq!(heard.messages[1].1["url"], "mxc://x/3");
        assert_eq!(heard.messages[1].1["info"], json!({ "mimetype": "video/mp4", "size": 5, "w": 1920, "h": 1080, "duration": 12_500,
            "thumbnail_url": "mxc://x/2", "thumbnail_info": { "mimetype": "image/jpeg", "size": 5, "w": 256, "h": 144 } }));
    }

    #[test]
    fn a_text_that_cannot_go_with_the_file_goes_before_it() {
        // Dropped with a sound, too long for a picture, and one the network
        // would take for the file's name.
        let c = Chat::new();
        for (file, text) in [(c.file(SOUND, "a.mp3", "audio/mpeg"), "Listen"), (c.picture("b.jpg"), "longer than twenty letters"), (c.picture("c.jpg"), "c.jpg")] {
            c.heard.lock().unwrap().messages.clear();
            let (kind, name) = (file.ready.kind, file.ready.name.clone());
            assert_eq!(c.send(&mut [file], text, Some("$q")), all(&[&name]));
            assert_eq!(c.sent(), [format!("↩ m.text: {text}"), format!("{kind}: {name}")]);
        }
        // Read back, a file without a text has none.
        assert_eq!(c.send(&mut [c.picture("d.jpg")], "", Some("$q")), all(&["d.jpg"]));
        assert_eq!(c.sent().last().unwrap(), "↩ m.image: d.jpg");
    }

    #[test]
    fn nothing_goes_out_twice_and_nothing_gets_lost() {
        let c = Chat::new();
        let mut files = vec![c.picture("a.jpg"), c.picture("b.jpg")];
        // The server says no to the second one.
        c.moods(&[Mood::Fine, Mood::Refuses]);
        let no = "“b.jpg” wasn’t sent: Matrix server answered 500: {\"error\":\"disk full\"}".to_string();
        assert_eq!(c.send(&mut files, "Hi", None), Outcome { error: Some(no), ..all(&["a.jpg"]) });
        files.remove(0);
        assert_eq!(c.send(&mut files, "", None), all(&["b.jpg"]));
        assert_eq!(c.sent(), ["m.image: Hi [a.jpg]", "m.image: b.jpg"]);
        assert_eq!(c.heard.lock().unwrap().uploads.len(), 2, "what is up there isn't put there again");

        // It got the message, but nobody knows: the same again changes nothing.
        for (text, after) in [("Look", vec!["m.image: Look [c.jpg]"]), ("Look here", vec!["m.image: Look [c.jpg]", "m.text: Look here"])] {
            c.heard.lock().unwrap().messages.clear();
            let mut files = [c.picture("c.jpg")];
            c.moods(&[Mood::Silent]);
            let first = c.send(&mut files, "Look", None);
            assert!(first.sent.is_empty() && !first.text_sent && first.error.unwrap().starts_with("“c.jpg” may not have been sent"));
            assert_eq!(c.send(&mut files, text, None), all(&["c.jpg"]));
            assert_eq!(c.sent(), after);
        }
        // It didn't get it: then it does now.
        c.heard.lock().unwrap().messages.clear();
        let mut files = [c.picture("d.jpg")];
        c.moods(&[Mood::Deaf]);
        assert!(c.send(&mut files, "One", None).sent.is_empty());
        assert_eq!(c.send(&mut files, "One", None), all(&["d.jpg"]));
        assert_eq!(c.sent(), ["m.image: One [d.jpg]"]);
        // After a clear no, a corrected text is the one that goes.
        let mut files = [c.picture("e.jpg")];
        c.moods(&[Mood::Refuses]);
        c.send(&mut files, "Teh", None);
        assert_eq!(c.send(&mut files, "The", None), all(&["e.jpg"]));
        assert_eq!(c.sent().last().unwrap(), "m.image: The [e.jpg]");
        // A text of its own is not sent twice either.
        c.heard.lock().unwrap().messages.clear();
        let mut files = [c.file(SOUND, "f.mp3", "audio/mpeg")];
        c.moods(&[Mood::Silent]);
        let first = c.send(&mut files, "Listen", None);
        assert!(!first.text_sent && first.error.unwrap().starts_with("The text may not have been sent"));
        assert_eq!(c.send(&mut files, "Listen", None), all(&["f.mp3"]));
        assert_eq!(c.sent(), ["m.text: Listen", "m.audio: f.mp3"]);
    }

    /// After a break the user may add a file, and the cards stand in another
    /// order. The text must not go once with each.
    #[test]
    fn what_is_unsure_goes_first_wherever_it_stands_now() {
        let c = Chat::new();
        // The picture went with the text. Now a sharper one stands before it.
        c.moods(&[Mood::Silent]);
        let first = c.picture("a.jpg");
        let mut files = [c.picture("b.jpg"), first];
        c.send(&mut files[1..], "Look", Some("$q"));
        assert_eq!(c.send(&mut files, "Look", Some("$q")), all(&["a.jpg", "b.jpg"]));
        assert_eq!(c.sent(), ["↩ m.image: Look [a.jpg]", "m.image: b.jpg"]);

        // The text went on its own, because it was with a sound. With a picture
        // it would go along, or it is sent without any file after all.
        for more in [vec![c.picture("d.jpg")], vec![]] {
            c.heard.lock().unwrap().messages.clear();
            c.moods(&[Mood::Silent]);
            let mut files = more;
            files.push(c.file(SOUND, "c.mp3", "audio/mpeg"));
            let last = files.len() - 1;
            assert!(!c.send(&mut files[last..], "Listen", None).text_sent);
            if last > 0 {
                assert_eq!(c.send(&mut files, "Listen", None), all(&["d.jpg", "c.mp3"]));
                assert_eq!(c.sent(), ["m.text: Listen", "m.image: d.jpg", "m.audio: c.mp3"]);
            } else {
                send_text(&c.client, "!r:x", "Listen", None, &mut c.unsure.borrow_mut(), &|_| ()).unwrap();
                assert_eq!(c.sent(), ["m.text: Listen"]);
            }
            assert!(c.unsure.borrow().is_none());
        }
    }

    /// The second try meets a server that isn't there or says no. That says
    /// nothing about the first.
    #[test]
    fn what_was_unsure_stays_it_whatever_the_next_try_meets() {
        let c = Chat::new();
        let gone = Client::new("http://127.0.0.1:1", "token");
        let away = |files: &mut [Outgoing], text| {
            Sending { store: &c.store, client: &gone, ready: &|_| Ok(()), goes: &|_| () }.send("!r:x", files, text, None, &mut c.unsure.borrow_mut(), &|_| ())
        };
        let may = |done: Outcome, what: &str| {
            let error = done.error.unwrap();
            assert!(error.starts_with(&format!("{what} may not have been sent: ")) && error.ends_with("it doesn’t arrive twice."), "{error}");
            assert!(done.sent.is_empty());
        };
        for (kind, name, what, sent) in [(SOUND, "a.mp3", "The text", vec!["m.text: Hi", "m.audio: a.mp3"]), (PICTURE, "b.jpg", "“b.jpg”", vec!["m.image: Hi [b.jpg]"])] {
            c.heard.lock().unwrap().messages.clear();
            let mut files = [c.file(kind, name, if kind == SOUND { "audio/mpeg" } else { "image/jpeg" })];
            c.moods(&[Mood::Silent, Mood::Refuses]);
            may(c.send(&mut files, "Hi", None), what);
            may(c.send(&mut files, "Hi", None), what);
            may(away(&mut files, "Hi"), what);
            assert_eq!(c.send(&mut files, "Hi", None), all(&[name]));
            assert_eq!(c.sent(), sent);
        }
        let mut unsure = None;
        c.heard.lock().unwrap().messages.clear();
        c.moods(&[Mood::Silent, Mood::Refuses]);
        for (client, why) in [(&c.client, "gave no answer"), (&gone, "isn’t running right now"), (&c.client, "answered 500")] {
            let error = send_text(client, "!r:x", "Yes", None, &mut unsure, &|_| ()).unwrap_err().to_string();
            assert!(error.starts_with("The text may not have been sent: ") && error.contains(why), "{error}");
        }
        send_text(&c.client, "!r:x", "Yes", None, &mut unsure, &|_| ()).unwrap();
        assert!(c.sent() == ["m.text: Yes"] && unsure.is_none());
    }

    /// The picture may be there with the text, and the user takes it away. Then
    /// the text goes only if it isn't.
    #[test]
    fn a_text_whose_file_was_taken_away_arrives_once() {
        for (mood, there) in [(Mood::Silent, true), (Mood::Deaf, false)] {
            let c = Chat::new();
            let mut unsure = None;
            let start = || {
                c.heard.lock().unwrap().messages.clear();
                let mut files = [c.picture("a.jpg")];
                c.moods(&[mood]);
                assert!(!c.send(&mut files, "Look", Some("$q")).text_sent);
                files
            };
            let [mut file] = start();
            unsure = file.doubt.take().or(unsure);
            let gone = Client::new("http://127.0.0.1:1", "token");
            let error = send_text(&gone, "!r:x", "Look", Some("$q"), &mut unsure, &|_| ()).unwrap_err().to_string();
            assert!(error.starts_with("The text may not have been sent") && unsure.is_some());
            send_text(&c.client, "!r:x", "Look", Some("$q"), &mut unsure, &|_| ()).unwrap();
            assert_eq!(c.sent(), [if there { "↩ m.image: Look [a.jpg]" } else { "↩ m.text: Look" }]);

            // It is taken away while the next try begins, and there is another.
            let [file] = start();
            file.gone.store(true, Ordering::Relaxed);
            let mut files = [file, c.picture("b.jpg")];
            assert_eq!(c.send(&mut files, "Look", Some("$q")), all(&["b.jpg"]));
            assert_eq!(c.sent(), [if there { "↩ m.image: Look [a.jpg]" } else { "↩ m.text: Look" }, "m.image: b.jpg"]);
            // The field was emptied and the same is written again: once the file
            // was tried with it, that is unsure anew.
            let mut files = start();
            files[0].doubt = None;
            c.moods(&[mood]);
            assert!(!c.send(&mut files, "Look", Some("$q")).text_sent && files[0].doubt.as_ref().is_some_and(|u| u.is("Look", Some("$q"))));
            // With another text there is nothing to be unsure about.
            let [file] = start();
            file.gone.store(true, Ordering::Relaxed);
            let mut files = [file, c.picture("b.jpg")];
            assert_eq!(c.send(&mut files, "Look here", None), all(&["b.jpg"]));
            assert_eq!(c.sent().last().unwrap(), "m.image: Look here [b.jpg]");
        }
        // One without a text leaves no doubt about any.
        let c = Chat::new();
        let mut files = [c.picture("a.jpg")];
        c.moods(&[Mood::Silent]);
        c.send(&mut files, "", None);
        assert!(files[0].unsure.is_some() && files[0].doubt.is_none());
    }

    #[test]
    fn a_text_alone_arrives_once_too() {
        let c = Chat::new();
        let send = |text: &str, reply_to| send_text(&c.client, "!r:x", text, reply_to, &mut c.unsure.borrow_mut(), &|_| ()).map_err(|e| format!("{e:#}"));
        for mood in [Mood::Silent, Mood::Deaf] {
            c.heard.lock().unwrap().messages.clear();
            c.moods(&[mood]);
            assert!(send("Hi", Some("$q")).unwrap_err().starts_with("The text may not have been sent"));
            send("Hi", Some("$q")).unwrap();
            assert_eq!(c.sent(), ["↩ m.text: Hi"]);
            // Once it is through, the same words are a new message.
            send("Hi", Some("$q")).unwrap();
            assert_eq!(c.sent(), ["↩ m.text: Hi", "↩ m.text: Hi"]);
        }
        // To another message they mean something else.
        c.heard.lock().unwrap().messages.clear();
        for (before, now) in [(None, Some("$q")), (Some("$q"), None), (Some("$p"), Some("$q"))] {
            c.moods(&[Mood::Silent]);
            assert!(send("Yes", before).is_err());
            send("Yes", now).unwrap();
        }
        assert_eq!(c.sent(), ["m.text: Yes", "↩ m.text: Yes", "↩ m.text: Yes", "m.text: Yes", "m.text: Yes", "↩ m.text: Yes"]);
        // Another text, or the same much later, is another message.
        c.heard.lock().unwrap().messages.clear();
        c.moods(&[Mood::Silent, Mood::Fine, Mood::Silent]);
        assert!(send("Hi", None).is_err());
        send("Hi Ada", None).unwrap();
        assert!(send("Hi", None).is_err());
        let long_ago = SystemTime::now().checked_sub(Unsure::LASTS).unwrap();
        c.unsure.borrow_mut().as_mut().unwrap().when = long_ago;
        send("Hi", None).unwrap();
        assert_eq!(c.sent(), ["m.text: Hi", "m.text: Hi Ada", "m.text: Hi", "m.text: Hi"]);
        // A slip that was put right is the same soon after, but not hours later.
        c.heard.lock().unwrap().messages.clear();
        for (later, times) in [(0, 1), (3600, 3)] {
            c.moods(&[Mood::Silent]);
            assert!(send("Ok", None).is_err());
            if let Some(u) = c.unsure.borrow_mut().as_mut() {
                u.when = SystemTime::now().checked_sub(Duration::from_secs(later)).unwrap();
                u.stands("Okk");
                u.stands("Ok");
            }
            send("Ok", None).unwrap();
            assert_eq!(c.sent().len(), times);
        }
        // A clear no leaves nothing behind.
        c.moods(&[Mood::Refuses]);
        assert!(send("Hi", None).unwrap_err().starts_with("The text wasn’t sent: Matrix server answered 500"));
        assert!(c.unsure.borrow().is_none());
    }

    #[test]
    fn a_text_arrives_once_also_if_corvy_ended_while_it_went() {
        // Alone, then with a file, which is gone after the restart. The server got
        // it, or it didn't.
        for (with_file, mood) in [(false, Mood::Silent), (false, Mood::Deaf), (true, Mood::Silent), (true, Mood::Deaf)] {
            let c = Chat::new();
            c.moods(&[mood]);
            if with_file {
                assert!(c.send(&mut [c.picture("a.jpg")], "Look", Some("$q")).error.is_some());
            } else {
                let goes = |u: &Unsure| c.went.borrow_mut().push(serde_json::to_string(u).unwrap());
                assert!(send_text(&c.client, "!r:x", "Look", Some("$q"), &mut None, &goes).is_err());
            }
            // Only what was written down before it went is left.
            let written = c.went.borrow().concat();
            let mut unsure = Some(serde_json::from_str(&written).unwrap());
            send_text(&c.client, "!r:x", "Look", Some("$q"), &mut unsure, &|_| ()).unwrap();
            let arrived = if with_file && mood == Mood::Silent { "↩ m.image: Look [a.jpg]" } else { "↩ m.text: Look" };
            assert_eq!(c.sent(), [arrived], "with a file: {with_file}");
            assert!(unsure.is_none());
        }
        // A file without a text has nothing to say about one.
        let c = Chat::new();
        c.send(&mut [c.picture("a.jpg")], "", None);
        assert!(c.went.borrow().is_empty());
    }

    #[test]
    fn a_file_taken_away_meanwhile_doesnt_go() {
        let c = Chat::new();
        // While the first goes out, the user takes the second away; its copy
        // goes at once.
        let mut files = [c.picture("a.jpg"), c.picture("b.jpg"), c.picture("c.jpg")];
        let take = |file: &Outgoing| {
            let (gone, path) = (file.gone.clone(), file.ready.path.clone());
            move || {
                gone.store(true, Ordering::Relaxed);
                let _ = std::fs::remove_file(&path);
            }
        };
        let second = take(&files[1]);
        *c.at_step.borrow_mut() = Box::new(move |n| if n == 0 { second() });
        assert_eq!(c.send(&mut files, "Hi", None), all(&["a.jpg", "c.jpg"]));
        assert_eq!(c.sent(), ["m.image: Hi [a.jpg]", "m.image: c.jpg"]);
        assert_eq!(*c.steps.borrow(), [0, 2]);

        // The first, while it is being uploaded: the text goes with the next.
        c.heard.lock().unwrap().messages.clear();
        let mut files = [c.picture("d.jpg"), c.picture("e.jpg")];
        let first = take(&files[0]);
        *c.at_step.borrow_mut() = Box::new(move |n| if n == 0 { first() });
        assert_eq!(c.send(&mut files, "Hi", None), all(&["e.jpg"]));
        assert_eq!(c.sent(), ["m.image: Hi [e.jpg]"]);

        // All of them: then the text waits as well.
        for (file, text) in [(c.picture("f.jpg"), "Hi"), (c.file(SOUND, "g.mp3", "audio/mpeg"), "Hi")] {
            c.heard.lock().unwrap().messages.clear();
            let only = take(&file);
            *c.at_step.borrow_mut() = Box::new(move |_| only());
            assert_eq!(c.send(&mut [file], text, None), Outcome::default());
            assert!(c.sent().is_empty());
        }

        // A sound, in the moment its text has gone before it.
        *c.at_step.borrow_mut() = Box::new(|_| ());
        let file = c.file(SOUND, "h.mp3", "audio/mpeg");
        c.heard.lock().unwrap().then = Some(Box::new(take(&file)));
        assert_eq!(c.send(&mut [file], "Listen", None), all(&[]));
        assert_eq!(c.sent(), ["m.text: Listen"]);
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
    fn without_a_login_or_a_server_nothing_starts() {
        let c = Chat::new();
        let mut files = [c.picture("a.jpg")];
        c.logged_out.set(true);
        assert_eq!(c.send(&mut files, "Hi", None), Outcome { error: Some("whatsapp is logged out".into()), ..Default::default() });
        c.logged_out.set(false);
        assert!(c.heard.lock().unwrap().uploads.is_empty());
        // The server isn't running: the text can still be corrected.
        let gone = Client::new("http://127.0.0.1:1", "token");
        let sending = Sending { store: &c.store, client: &gone, ready: &|_| Ok(()), goes: &|_| () };
        let no = sending.send("!r:x", &mut files, "Teh", None, &mut None, &|_| ());
        assert!(no.sent.is_empty() && !no.text_sent && no.error.unwrap().ends_with("isn’t running right now. Try again in a moment"));
        assert_eq!(c.send(&mut files, "The", None), all(&["a.jpg"]));
        assert_eq!(c.sent(), ["m.image: The [a.jpg]"]);
        // Swept away behind Corvy's back.
        let mut files = [c.picture("b.jpg")];
        std::fs::remove_file(&files[0].ready.path).unwrap();
        assert!(c.send(&mut files, "", None).error.unwrap().contains("isn’t on this Mac any more"));
        // The chat has stopped taking files.
        c.store.set_files_taken("!r:x", None).unwrap();
        assert_eq!(c.send(&mut files, "", None).error.as_deref(), Some("this chat takes no files"));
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
