//! Files on their way into the reply field and out of it (inbox::files does the
//! rest). They come in by three ways only: dropped onto the window, pasted, or
//! picked in the panel of macOS. The window can't name a file: it says which way
//! one came and gets a number for it, with its name, its size and a small
//! picture. Each belongs to the chat it was put into and goes to no other.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};
use tauri::Emitter;

use crate::{drafts, err, Res};
use inbox::config::{self, Owner};
use inbox::files::{self, Outgoing, Preparing, Ready, Sending, Taken, Unsure};
use inbox::matrix::Client;
use inbox::store::Store;

/// So many in one chat at once, as WhatsApp does it.
const MOST: usize = 30;
/// If the server doesn't say how much it takes: as much as Corvy sets up.
const SERVER: u64 = 200 << 20;

struct Item {
    chat: String,
    /// A folder of its own, gone with it.
    folder: PathBuf,
    /// The user's file, until it is made ready.
    from: Option<PathBuf>,
    /// Ready to go; away while it is being sent.
    out: Option<Outgoing>,
    stop: Arc<AtomicBool>,
}

impl Drop for Item {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&self.folder);
        self.from.iter().for_each(|from| tidy(from));
    }
}

/// A pasted picture and a promised file were only written down for Corvy. The
/// last one in a folder takes that along. The user's own files aren't touched.
fn tidy(from: &Path) {
    if from.starts_with(waiting()) {
        let _ = std::fs::remove_file(from);
        let _ = from.parent().map(std::fs::remove_dir);
    }
}

static ITEMS: Mutex<BTreeMap<String, Item>> = Mutex::new(BTreeMap::new());

fn items() -> MutexGuard<'static, BTreeMap<String, Item>> {
    ITEMS.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Where the copies lie while they wait: one folder for each Corvy that runs.
fn waiting() -> PathBuf {
    std::env::temp_dir().join("corvy-files").join(std::process::id().to_string())
}

fn new_folder() -> std::io::Result<(String, PathBuf)> {
    use std::os::unix::fs::DirBuilderExt;
    static LAST: AtomicU64 = AtomicU64::new(0);
    let id = format!("f{}", LAST.fetch_add(1, Ordering::Relaxed) + 1);
    let folder = waiting().join(&id);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    Ok((id, folder))
}

/// What a Corvy that no longer runs has left there.
pub fn sweep() {
    let mine = waiting();
    for old in mine.parent().and_then(|all| std::fs::read_dir(all).ok()).into_iter().flatten().flatten() {
        let runs = std::process::Command::new("/bin/kill").arg("-0").arg(old.file_name()).stderr(std::process::Stdio::null()).status();
        if old.path() == mine || !runs.is_ok_and(|s| s.success()) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
}

/// At the end: nothing of what waited stays.
pub fn leave() {
    items().clear();
    let _ = std::fs::remove_dir_all(waiting());
}

/// Files that came in one of the three ways, and what went wrong with others.
#[derive(Default)]
struct Came {
    files: Vec<PathBuf>,
    errors: Vec<String>,
    /// Photos and Mail only promise a file and write it down when it is let go.
    promised: Option<(usize, Receiver<Result<PathBuf, String>>)>,
}

impl Came {
    /// Waits for what was promised. Photos may have to fetch it from iCloud.
    fn all(mut self) -> Came {
        const PATIENCE: Duration = Duration::from_secs(120);
        let Some((count, written)) = self.promised.take() else { return self };
        let start = Instant::now();
        for _ in 0..count {
            match written.recv_timeout(PATIENCE.saturating_sub(start.elapsed())) {
                Ok(Ok(file)) => self.files.push(file),
                Ok(Err(e)) => self.errors.push(format!("A file didn’t arrive: {e}")),
                Err(_) => {
                    self.errors.push("Not every file arrived. Save them first, then drag them from the Finder.".into());
                    break;
                }
            }
        }
        self
    }
}

/// Puts what was just dropped, pasted or picked into this chat. Each file comes
/// back with its number; `make_ready` does the work. What can't be sent is said
/// here and leaves no trace.
#[tauri::command]
pub async fn attach(window: tauri::WebviewWindow, chat_id: String, from: String) -> Res {
    // The panel waits for the user, so not on a thread the other commands need.
    tauri::async_runtime::spawn_blocking(move || {
        let store = Store::open_read(&config::index_path()).map_err(err)?;
        if Taken::of(&store, &chat_id).map_err(err)?.is_none() {
            return Err("This chat takes no files.".into());
        }
        let mut came = match from.as_str() {
            "drop" => dropped().all(),
            "paste" => mac::pasted(&window)?,
            "pick" => mac::picked(&window)?,
            _ => return Err("drop, paste or pick".into()),
        };
        if came.files.is_empty() && came.errors.is_empty() && from != "pick" {
            came.errors.push("That is no file and no picture.".into());
        }
        put_in(&chat_id, came)
    })
    .await
    .map_err(err)?
}

fn put_in(chat: &str, came: Came) -> Res {
    let (mut put, mut errors) = (Vec::new(), came.errors);
    let mut left_out = false;
    for file in came.files {
        if items().values().filter(|i| i.chat == chat).count() >= MOST {
            left_out = true;
            tidy(&file);
            continue;
        }
        match files::glance(&file) {
            Err(e) => {
                errors.push(e.to_string());
                tidy(&file);
            }
            Ok((name, size)) => {
                let (id, folder) = new_folder().map_err(err)?;
                put.push(json!({ "id": id, "name": name, "size": size, "looks": looks(&name) }));
                let item = Item { chat: chat.into(), folder, from: Some(file), out: None, stop: Default::default() };
                items().insert(id, item);
            }
        }
    }
    if left_out {
        errors.push(format!("Only {MOST} files go at once, so some were left out."));
    }
    Ok(json!({ "files": put, "errors": errors }))
}

/// Files that were let go where nothing takes them.
#[tauri::command]
pub async fn forget_drop() {
    let _ = tauri::async_runtime::spawn_blocking(|| dropped().all().files.iter().for_each(|file| tidy(file))).await;
}

/// How it probably looks, until its content is read.
fn looks(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ending.as_str() {
        "jpg" | "jpeg" | "png" | "heic" | "heif" | "gif" | "webp" | "tif" | "tiff" | "bmp" | "avif" => "picture",
        "mov" | "mp4" | "m4v" | "webm" | "mkv" | "3gp" => "video",
        _ => "file",
    }
}

/// Turns a file into what the chat takes. Long videos take a while: how far one
/// is comes as the event `getting-ready`.
#[tauri::command]
pub async fn make_ready(app: tauri::AppHandle, id: String) -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        let percent = |n: u8| { let _ = app.emit("getting-ready", json!({ "id": id, "percent": n })); };
        prepare(&id, |chat, from, folder, stop| {
            let store = Store::open_read(&config::index_path())?;
            let taken = Taken::of(&store, chat)?.ok_or_else(|| anyhow::anyhow!("This chat takes no files."))?;
            let owner = Owner::load()?;
            let server = Client::new(&owner.homeserver, &owner.access_token).upload_limit().ok().flatten().unwrap_or(SERVER);
            let program = std::env::current_exe()?;
            Preparing { taken: &taken, server, program: &program, folder, percent: &percent, stop }.ready(from)
        })
    })
    .await
    .map_err(err)?
}

/// One file's way to being ready, whatever `work` does to it. If that fails,
/// nothing of it stays.
fn prepare(id: &str, work: impl FnOnce(&str, &Path, &Path, &AtomicBool) -> anyhow::Result<Ready>) -> Res {
    // One after the other, so that thirty photos don't stop the Mac. They don't
    // wait for a long video.
    static VIDEOS: Mutex<()> = Mutex::new(());
    static OTHERS: Mutex<()> = Mutex::new(());
    let gone = "The file was taken away.";
    let video = items().get(id).and_then(|i| Some(looks(&i.from.as_ref()?.to_string_lossy()) == "video")).ok_or(gone)?;
    let turn = if video { &VIDEOS } else { &OTHERS }.lock().unwrap_or_else(|broken| broken.into_inner());
    let (chat, folder, from, stop) = {
        let mut items = items();
        let item = items.get_mut(id).ok_or(gone)?;
        (item.chat.clone(), item.folder.clone(), item.from.take().ok_or(gone)?, item.stop.clone())
    };
    let ready = work(&chat, &from, &folder, &stop);
    drop(turn);
    tidy(&from);
    let mut items = items();
    match ready {
        Err(e) => {
            let item = items.remove(id);
            drop(items);
            drop(item);
            Err(e.to_string())
        }
        Ok(ready) => {
            let Some(item) = items.get_mut(id) else {
                // Taken away meanwhile, and its folder with it; what was written
                // after that goes too.
                let _ = std::fs::remove_dir_all(&folder);
                return Err(gone.into());
            };
            let about = json!({ "id": id, "name": ready.name, "size": ready.size, "looks": ready.looks(), "picture": ready.small.is_some() });
            item.out = Some(Outgoing::new(ready, id, item.stop.clone()));
            Ok(about)
        }
    }
}

/// The user took a file out of the reply field.
#[tauri::command(async)]
pub fn detach(id: String) {
    let mut items = items();
    let mut gone = items.remove(&id);
    if let Some((chat, doubt)) = gone.as_mut().and_then(|i| Some((&i.chat, i.out.as_mut()?.doubt.take()?))) {
        all_unsure().insert(chat.clone(), doubt);
    }
    drop(items);
    drop(gone); // deletes its copy, without holding up the others
}

/// A text that may have arrived, by chat: the same again is the same message.
/// Also one that was on its way when Corvy last ended. One that went with a file
/// is there (`Outgoing::doubt`) until that is taken away. Who needs both locks
/// takes `items` first.
static UNSURE: LazyLock<Mutex<BTreeMap<String, Unsure>>> = LazyLock::new(|| Mutex::new(drafts::unsure()));

fn all_unsure() -> MutexGuard<'static, BTreeMap<String, Unsure>> {
    UNSURE.lock().unwrap_or_else(|broken| broken.into_inner())
}

fn with_unsure<T>(chat: &str, send: impl FnOnce(&mut Option<Unsure>) -> T) -> T {
    let mut unsure = all_unsure().remove(chat);
    let done = send(&mut unsure);
    if let Some(unsure) = unsure {
        all_unsure().insert(chat.into(), unsure);
    }
    done
}

/// Something became of the text in the field: the same for what is known of it
/// here and at the files that wait with it.
fn every_doubt(chat: &str, how: impl Fn(&mut Option<Unsure>)) {
    let mut items = items();
    items.values_mut().filter(|i| i.chat == chat).filter_map(|i| i.out.as_mut()).for_each(|file| how(&mut file.doubt));
    let mut all = all_unsure();
    let mut alone = all.remove(chat);
    how(&mut alone);
    all.extend(alone.map(|unsure| (chat.to_string(), unsure)));
}

/// The user emptied the field: what is written there next is a new message, even
/// if it is the same words.
#[tauri::command(async)]
pub fn forget_text(chat_id: String) {
    every_doubt(&chat_id, |doubt| *doubt = None);
    drafts::forget(&chat_id);
}

/// What stands in the reply field now, for a restart (drafts.rs).
#[tauri::command(async)]
pub fn keep_draft(chat_id: String, text: String, reply_to: Option<String>) -> Res {
    every_doubt(&chat_id, |doubt| doubt.iter_mut().for_each(|d| d.stands(&text)));
    drafts::keep(&chat_id, text, reply_to).map_err(err)?;
    Ok(Value::Null)
}

/// What came of sending. A text that arrived is no longer unsure anywhere.
fn tried(chat: &str, arrived: bool, doubt: Option<Unsure>) {
    let mut all = all_unsure();
    if arrived {
        all.remove(chat);
    }
    drafts::tried(chat, arrived, all.get(chat).cloned().or(doubt));
}

/// The last ↩ in each chat, by their numbers, and what came of each, the newest
/// first; locked as long as one is on its way.
type Last = Arc<Mutex<Vec<(String, Res)>>>;
/// So many are known, not only the last one: who waits longest isn't always next,
/// so another ↩ may come before the one that is called again.
const KNOWN: usize = 20;
static LAST: Mutex<BTreeMap<String, Last>> = Mutex::new(BTreeMap::new());

fn all_last() -> MutexGuard<'static, BTreeMap<String, Last>> {
    LAST.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// One after the other in each chat, and nothing twice for one ↩ (`press`): if
/// the window is loaded anew while it waits for the answer, Tauri takes that for
/// a failure and calls the same command again (its ipc-protocol.js).
fn once(chat: &str, press: String, send: impl FnOnce() -> Res) -> Res {
    let last = all_last().entry(chat.into()).or_default().clone();
    let mut last = last.lock().unwrap_or_else(|broken| broken.into_inner());
    if let Some((_, came)) = last.iter().find(|(before, _)| *before == press) {
        return came.clone();
    }
    let came = send();
    last.insert(0, (press, came.clone()));
    last.truncate(KNOWN);
    came
}

/// The chats from which something is on its way now.
pub fn on_the_way() -> Vec<String> {
    let goes = |last: &Last| matches!(last.try_lock(), Err(TryLockError::WouldBlock));
    all_last().iter().filter(|(_, last)| goes(last)).map(|(chat, _)| chat.clone()).collect()
}

/// Returns when nothing from this chat is on its way any more.
pub fn went(chat: &str) {
    let last = all_last().get(chat).cloned();
    if let Some(last) = last {
        drop(last.lock());
    }
}

/// The window sends every file it has. One that a try left unsure and that isn't
/// among them (`ids`) is from before it was loaded anew: it is taken away, and
/// what is known of its text counts.
fn left_behind(chat: &str, ids: &[String]) {
    let lost = |(id, i): &(&String, &Item)| i.chat == chat && !ids.contains(id) && i.out.as_ref().is_some_and(|file| file.doubt.is_some());
    let lost: Vec<String> = items().iter().filter(lost).map(|(id, _)| id.clone()).collect();
    lost.into_iter().for_each(detach);
}

/// Sends what is in the reply field without files. `press` is the number of
/// this ↩.
#[tauri::command(async)]
pub fn send(chat_id: String, text: String, reply_to: Option<String>, press: String) -> Res {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty message".into());
    }
    once(&chat_id, press, || {
        let owner = Owner::load().map_err(err)?;
        let client = Client::new(&owner.homeserver, &owner.access_token);
        send_alone(&client, &chat_id, text, reply_to.as_deref()).map_err(|e| format!("{e:#}"))?;
        Ok(Value::Null)
    })
}

fn send_alone(client: &Client, chat: &str, text: &str, reply_to: Option<&str>) -> anyhow::Result<()> {
    left_behind(chat, &[]);
    let sent = with_unsure(chat, |unsure| files::send_text(client, chat, text, reply_to, unsure, &|what| drafts::goes(chat, what)));
    tried(chat, sent.is_ok(), None);
    sent.map(|_| ())
}

/// Sends files from the reply field with the text there, in this order. Which
/// one it is at comes as the event `sending`; which ones went, in the answer.
#[tauri::command]
pub async fn send_files(app: tauri::AppHandle, chat_id: String, ids: Vec<String>, text: String, reply_to: Option<String>, press: String) -> Res {
    let chat = chat_id.clone();
    let send = move || {
        left_behind(&chat_id, &ids);
        let mut out = take_out(&chat_id, &ids)?;
        let sent = (|| -> anyhow::Result<files::Outcome> {
            let owner = Owner::load()?;
            let store = Store::open_read(&config::index_path())?;
            let client = Client::new(&owner.homeserver, &owner.access_token);
            let sending = Sending { store: &store, client: &client, ready: &|network| inbox::can_send(network, &owner), goes: &|what| drafts::goes(&chat_id, what) };
            let step = |at: usize| { let _ = app.emit("sending", json!({ "chat_id": chat_id, "at": at + 1, "of": ids.len() })); };
            Ok(with_unsure(&chat_id, |unsure| sending.send(&chat_id, &mut out, text.trim(), reply_to.as_deref(), unsure, &step)))
        })();
        let sent = sent.unwrap_or_else(|e| files::Outcome { error: Some(e.to_string()), ..Default::default() });
        let doubt = out.iter().find_map(|file| file.doubt.clone());
        put_back(&chat_id, out, &sent);
        tried(&chat_id, sent.text_sent, doubt);
        Ok(json!({ "sent": sent.sent, "text_sent": sent.text_sent, "error": sent.error }))
    };
    tauri::async_runtime::spawn_blocking(move || once(&chat, press, send)).await.map_err(err)?
}

/// All of them or none. While they are out nobody else can send them.
fn take_out(chat: &str, ids: &[String]) -> Result<Vec<Outgoing>, String> {
    if ids.is_empty() {
        return Err("There is no file to send.".into());
    }
    let mut items = items();
    for (n, id) in ids.iter().enumerate() {
        match items.get(id) {
            Some(i) if i.chat != chat => return Err("That file belongs to another chat.".into()),
            Some(i) if i.out.is_some() && !ids[..n].contains(id) => {}
            Some(_) => return Err("A file isn’t ready yet.".into()),
            None => return Err("A file isn’t there any more.".into()),
        }
    }
    Ok(ids.iter().filter_map(|id| items.get_mut(id)?.out.take()).collect())
}

/// What wasn't sent waits again, unless it was taken away; the rest is gone.
fn put_back(chat: &str, out: Vec<Outgoing>, done: &files::Outcome) {
    let mut items = items();
    for mut file in out {
        if done.sent.contains(&file.id) {
            items.remove(&file.id);
        } else if let Some(item) = items.get_mut(&file.id) {
            item.out = Some(file);
        } else if let Some(doubt) = file.doubt.take().filter(|_| !done.text_sent) {
            all_unsure().insert(chat.into(), doubt);
        }
    }
}

/// `media://localhost/attached/<number>`: the picture of a waiting file, and
/// `…/large` the one that will be sent, if it is a picture.
pub fn picture(id: &str) -> Option<(Vec<u8>, &'static str)> {
    let (id, large) = id.strip_suffix("/large").map_or((id, false), |id| (id, true));
    let items = items();
    let ready = &items.get(id)?.out.as_ref()?.ready;
    let (bytes, mime) = if large && ready.looks() == "picture" {
        let (path, mime) = (ready.path.clone(), ready.mime.clone());
        drop(items);
        (std::fs::read(path).ok()?, mime)
    } else {
        let (bytes, mime, _) = ready.small.as_ref()?;
        (bytes.clone(), mime.clone())
    };
    crate::INLINE.into_iter().find(|t| t.starts_with("image/") && *t == mime).map(|mime| (bytes, mime))
}

/// What was last let go over the window, until the window has said which chat
/// was below it.
static DROPPED: Mutex<Option<Came>> = Mutex::new(None);

fn dropped() -> Came {
    DROPPED.lock().ok().and_then(|mut d| d.take()).unwrap_or_default()
}

/// Something is dragged over the window. The window hears where, not what:
/// `{ over: true, x, y }`, `{ over: false }`, and `{ dropped: true, x, y }`.
pub fn dragged(window: &tauri::Window, event: &tauri::DragDropEvent) {
    use tauri::DragDropEvent::{Drop, Enter, Leave, Over};
    /// Whether it is something Corvy can take.
    static TAKES: AtomicBool = AtomicBool::new(false);
    let tell = |what: Value| { let _ = window.emit("dragged", what); };
    match event {
        Enter { paths, position } => {
            TAKES.store(!paths.is_empty() || mac::drags_something(), Ordering::Relaxed);
            if TAKES.load(Ordering::Relaxed) {
                tell(json!({ "over": true, "x": position.x, "y": position.y }));
            }
        }
        Over { position } if TAKES.load(Ordering::Relaxed) => tell(json!({ "over": true, "x": position.x, "y": position.y })),
        Drop { paths, position } if TAKES.swap(false, Ordering::Relaxed) => {
            let came = if paths.is_empty() { mac::dragged() } else { Came { files: paths.clone(), ..Default::default() } };
            if let Ok(mut d) = DROPPED.lock() {
                *d = Some(came);
            }
            tell(json!({ "dropped": true, "x": position.x, "y": position.y }));
        }
        Leave => {
            TAKES.store(false, Ordering::Relaxed);
            tell(json!({ "over": false }));
        }
        _ => {}
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use objc2::rc::Retained;
    use objc2::{ClassType, MainThreadMarker};
    use objc2_app_kit::{
        NSFilePromiseReceiver, NSModalResponseOK, NSOpenPanel, NSPasteboard, NSPasteboardNameDrag, NSPasteboardURLReadingFileURLsOnlyKey,
        NSWindow,
    };
    use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSOperationQueue, NSString, NSURL};
    use std::ptr::NonNull;
    use std::sync::mpsc::{channel, Sender};

    /// The best one first: what is a picture for many apps is a TIFF as well.
    const PICTURES: [(&str, &str); 6] = [
        ("public.png", "png"),
        ("public.jpeg", "jpg"),
        ("public.heic", "heic"),
        ("com.compuserve.gif", "gif"),
        ("org.webmproject.webp", "webp"),
        ("public.tiff", "tiff"),
    ];

    /// The files on a pasteboard, else the picture on it.
    pub fn on(board: &NSPasteboard) -> Came {
        let only_files = NSDictionary::from_slices(&[unsafe { NSPasteboardURLReadingFileURLsOnlyKey }], &[&*NSNumber::new_bool(true)]);
        let only_files = unsafe { only_files.cast_unchecked() };
        let urls = unsafe { board.readObjectsForClasses_options(&NSArray::from_slice(&[NSURL::class()]), Some(only_files)) };
        let files: Vec<PathBuf> = urls.iter().flat_map(|all| all.iter()).filter_map(|url| path_of(url.downcast_ref::<NSURL>()?)).collect();
        if !files.is_empty() {
            return Came { files, ..Default::default() };
        }
        let found = PICTURES.iter().find_map(|(kind, ending)| Some((board.dataForType(&NSString::from_str(kind))?.to_vec(), *ending)));
        let Some((bytes, ending)) = found else { return Came::default() };
        // Written down first, so that all files go one way.
        let kept = || -> std::io::Result<PathBuf> {
            let file = new_folder()?.1.join(format!("Picture.{ending}"));
            std::fs::write(&file, bytes)?;
            Ok(file)
        };
        match kept() {
            Ok(file) => Came { files: vec![file], ..Default::default() },
            Err(e) => Came { errors: vec![format!("The picture can’t be kept: {e}.")], ..Default::default() },
        }
    }

    fn path_of(url: &NSURL) -> Option<PathBuf> {
        Some(PathBuf::from(url.path()?.to_string()))
    }

    /// What is being dragged.
    fn board() -> Retained<NSPasteboard> {
        NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag })
    }

    /// Whether what is dragged without being a file is something for Corvy.
    pub fn drags_something() -> bool {
        let pictures: Vec<Retained<NSString>> = PICTURES.iter().map(|(kind, _)| NSString::from_str(kind)).collect();
        [NSArray::from_retained_slice(&pictures), NSFilePromiseReceiver::readableDraggedTypes()]
            .iter()
            .any(|kinds| board().availableTypeFromArray(kinds).is_some())
    }

    pub fn dragged() -> Came {
        let board = board();
        let promises = unsafe { board.readObjectsForClasses_options(&NSArray::from_slice(&[NSFilePromiseReceiver::class()]), None) };
        let promises: Vec<Retained<NSFilePromiseReceiver>> =
            promises.iter().flat_map(|all| all.iter()).filter_map(|p| p.downcast::<NSFilePromiseReceiver>().ok()).collect();
        if promises.is_empty() {
            return on(&board);
        }
        let folder = match new_folder() {
            Ok((_, folder)) => NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy())),
            Err(e) => return Came { errors: vec![format!("The files can’t be kept: {e}.")], ..Default::default() },
        };
        let (tx, written) = channel();
        let queue = NSOperationQueue::new();
        // Both have to stay until everything is written down.
        let kept = (promises.clone(), queue.clone());
        let done = block2::RcBlock::new(move |url: NonNull<NSURL>, error: *mut NSError| {
            let _ = &kept;
            let failed = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
            let file = path_of(unsafe { url.as_ref() }).ok_or_else(|| "it has no name".to_string());
            let _ = tx.send(failed.map_or(file, Err));
        });
        let mut count = 0;
        for promise in &promises {
            unsafe { promise.receivePromisedFilesAtDestination_options_operationQueue_reader(&folder, &NSDictionary::new(), &queue, &done) };
            count += promise.fileNames().len().max(1);
        }
        Came { promised: Some((count, written)), ..Default::default() }
    }

    /// Does something on the main thread, where macOS wants its windows, and
    /// waits for the answer.
    fn on_main<T: Send + 'static>(window: &tauri::WebviewWindow, f: impl FnOnce(&tauri::WebviewWindow, Sender<T>) + Send + 'static) -> Result<T, String> {
        let (tx, rx) = channel();
        let w = window.clone();
        window.run_on_main_thread(move || f(&w, tx)).map_err(err)?;
        rx.recv().map_err(|_| "macOS gave no answer".to_string())
    }

    /// What was copied. Tests don't touch the user's: LOCAL_INBOX_PASTEBOARD
    /// names another.
    pub fn pasted(window: &tauri::WebviewWindow) -> Result<Came, String> {
        on_main(window, |_, tx| {
            let board = match std::env::var("LOCAL_INBOX_PASTEBOARD") {
                Ok(name) => NSPasteboard::pasteboardWithName(&NSString::from_str(&name)),
                Err(_) => NSPasteboard::generalPasteboard(),
            };
            let _ = tx.send(on(&board));
        })
    }

    /// Asks which files, in the panel of macOS on the window. None: cancelled.
    pub fn picked(window: &tauri::WebviewWindow) -> Result<Came, String> {
        static OPEN: AtomicBool = AtomicBool::new(false);
        if OPEN.swap(true, Ordering::Relaxed) {
            return Ok(Came::default());
        }
        let files = on_main(window, |window, tx| {
            let (Some(main), Ok(on)) = (MainThreadMarker::new(), window.ns_window()) else { return };
            // The window lives as long as the app.
            let Some(on) = (unsafe { on.cast::<NSWindow>().as_ref() }) else { return };
            let panel = NSOpenPanel::openPanel(main);
            panel.setAllowsMultipleSelection(true);
            panel.setPrompt(Some(&NSString::from_str("Attach")));
            let asked = panel.clone();
            let done = block2::RcBlock::new(move |answer| {
                let urls = (answer == NSModalResponseOK).then(|| asked.URLs());
                let _ = tx.send(urls.iter().flat_map(|all| all.iter()).filter_map(|url| path_of(&url)).collect::<Vec<_>>());
            });
            panel.beginSheetModalForWindow_completionHandler(on, &done);
        });
        OPEN.store(false, Ordering::Relaxed);
        Ok(Came { files: files?, ..Default::default() })
    }
}

#[cfg(not(target_os = "macos"))]
mod mac {
    use super::*;

    pub fn drags_something() -> bool {
        false
    }

    pub fn dragged() -> Came {
        Came::default()
    }

    pub fn pasted(_: &tauri::WebviewWindow) -> Result<Came, String> {
        Err("Pasting files needs macOS.".into())
    }

    pub fn picked(_: &tauri::WebviewWindow) -> Result<Came, String> {
        Err("Picking files needs macOS.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(chat: &str, names: &[&str]) -> (tempfile::TempDir, Vec<String>, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let files = names.iter().map(|n| dir.path().join(n)).collect::<Vec<_>>();
        for f in &files {
            std::fs::write(f, "made up").unwrap();
        }
        let said = put_in(chat, Came { files, errors: vec!["before".into()], ..Default::default() }).unwrap();
        let text = |v: &Value| v.as_str().unwrap().to_string();
        let ids = said["files"].as_array().unwrap().iter().map(|f| text(&f["id"])).collect();
        (dir, ids, said["errors"].as_array().unwrap().iter().map(text).collect())
    }

    /// Through `prepare`, with a small picture, as if it had one.
    fn ready(id: &str) {
        let said = prepare(id, |_, from, folder, _| {
            let path = folder.join("ready");
            std::fs::copy(from, &path)?;
            let mut ready = Ready::file("a.txt", "text/plain", path);
            ready.small = Some((b"small".to_vec(), "image/png".into(), (1, 1)));
            Ok(ready)
        });
        assert_eq!(said.unwrap(), json!({ "id": id, "name": "a.txt", "size": 7, "looks": "file", "picture": true }));
    }

    #[test]
    fn a_file_goes_only_where_it_was_put_and_only_once() {
        let (_d, ids, errors) = put("!a:x", &["a.txt", "b.jpg", "c.txt"]);
        assert_eq!((ids.len(), errors), (3, vec!["before".to_string()]));
        let no = |chat: &str, ids: &[String]| take_out(chat, ids).err().unwrap();
        assert_eq!(no("!a:x", &ids), "A file isn’t ready yet.");
        ids.iter().for_each(|id| ready(id));
        assert_eq!(no("!b:x", &ids), "That file belongs to another chat.");
        assert_eq!(no("!a:x", &[ids[0].clone(), ids[0].clone()]), "A file isn’t ready yet.");
        assert_eq!(no("!a:x", &["f0".into()]), "A file isn’t there any more.");
        assert_eq!(no("!a:x", &[]), "There is no file to send.");

        let folder = |id: &String| items()[id].folder.clone();
        let folders: Vec<_> = ids.iter().map(folder).collect();
        let out = take_out("!a:x", &ids).unwrap();
        assert_eq!(no("!a:x", &ids), "A file isn’t ready yet.", "it is being sent already");
        // Only the last one went. The first was taken away meanwhile, the second
        // waits again.
        detach(ids[0].clone());
        put_back("!a:x", out, &files::Outcome { sent: ids[2..].to_vec(), ..Default::default() });
        assert_eq!(folders.iter().map(|f| f.exists()).collect::<Vec<_>>(), [false, true, false]);
        assert!(!items().contains_key(&ids[0]) && !items().contains_key(&ids[2]));
        assert_eq!(take_out("!a:x", &ids[1..2]).unwrap().len(), 1);
        detach(ids[1].clone());
        assert!(!items().contains_key(&ids[1]));
    }

    /// A server that takes files and keeps each message once, by its number. Told
    /// to break off, it gives no answer to a message it got.
    struct Server {
        client: Client,
        breaks: Arc<AtomicBool>,
        got: Arc<Mutex<BTreeMap<String, Value>>>,
    }

    impl Server {
        fn new() -> Server {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let client = Client::new(&format!("http://{}", server.local_addr().unwrap()), "token");
            let (breaks, got) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(BTreeMap::new())));
            let (off, log) = (breaks.clone(), got.clone());
            std::thread::spawn(move || {
                for (n, conn) in server.incoming().enumerate() {
                    use std::io::{BufRead, BufReader, Read, Write};
                    let (mut conn, mut head) = (BufReader::new(conn.unwrap()), String::new());
                    while !head.ends_with("\r\n\r\n") {
                        conn.read_line(&mut head).unwrap();
                    }
                    let long = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:")?.trim().parse().ok()).unwrap_or(0);
                    let mut body = vec![0; long];
                    conn.read_exact(&mut body).unwrap();
                    let answer = if head.contains("/upload") {
                        json!({ "content_uri": format!("mxc://x/{n}") })
                    } else if head.starts_with("GET") {
                        let all = log.lock().unwrap().values().map(|content| json!({ "event_id": "$e", "content": content })).collect::<Vec<_>>();
                        json!({ "chunk": all })
                    } else {
                        log.lock().unwrap().insert(head.split(' ').nth(1).unwrap().into(), serde_json::from_slice(&body).unwrap());
                        if off.load(Ordering::Relaxed) {
                            continue;
                        }
                        json!({ "event_id": "$e" })
                    }
                    .to_string();
                    let _ = write!(conn.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
                }
            });
            Server { client, breaks, got }
        }

        fn breaks(&self, off: bool) {
            self.breaks.store(off, Ordering::Relaxed);
        }

        /// The texts of what arrived since this was last asked.
        fn arrived(&self) -> Vec<String> {
            std::mem::take(&mut *self.got.lock().unwrap()).into_values().map(|content| content["body"].as_str().unwrap().into()).collect()
        }

        /// A file whose text may have arrived with it. `meanwhile` happens while
        /// the answer is awaited.
        fn unsure_with_file(&self, chat: &str, text: &str, meanwhile: impl FnOnce(&str)) -> String {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
            store.ensure_room(chat, "join").unwrap();
            store.set_files_taken(chat, Some(r#"{"m.file":{"mime_types":{"*/*":2},"caption":2}}"#)).unwrap();
            let (_d, ids, _) = put(chat, &["a.txt"]);
            ready(&ids[0]);
            let mut out = take_out(chat, &ids).unwrap();
            let sending = Sending { store: &store, client: &self.client, ready: &|_| Ok(()), goes: &|_| () };
            self.breaks(true);
            let done = with_unsure(chat, |unsure| sending.send(chat, &mut out, text, None, unsure, &|_| ()));
            self.breaks(false);
            assert!(done.error.as_ref().unwrap().starts_with("“a.txt” may not have been sent"), "{done:?}");
            assert!(!all_unsure().contains_key(chat), "as long as the file is there, it is the one that is unsure");
            meanwhile(&ids[0]);
            put_back(chat, out, &done);
            ids[0].clone()
        }
    }

    /// A picture may have arrived with its text. Taken away now, or while the
    /// answer is still awaited, it leaves that behind; the emptied field ends it.
    #[test]
    fn what_a_file_taken_away_leaves_unsure() {
        const CHAT: &str = "!u:x";
        let server = Server::new();
        for early in [true, false] {
            let id = server.unsure_with_file(CHAT, "Look", |id| if early { detach(id.into()) });
            detach(id);
            assert!(all_unsure().contains_key(CHAT), "early: {early}");
            forget_text(CHAT.into());
            assert!(!all_unsure().contains_key(CHAT));
        }
    }

    /// The same, but the field is emptied or changed while the file still waits.
    #[test]
    fn what_became_of_the_text_counts_for_a_file_that_is_taken_away_after_it() {
        const CHAT: &str = "!after:x";
        let server = Server::new();
        let field = |text: &str| { keep_draft(CHAT.into(), text.into(), None).unwrap(); };
        let happens = |what: &str| match what {
            "emptied" => forget_text(CHAT.into()),
            "changed" => field("Look here"),
            _ => (),
        };
        // How many hours later the same words stand there again, all at once, and
        // how often they have arrived then.
        for (what, hours, arrives) in [("nothing", 0, 1), ("nothing", 2, 1), ("emptied", 0, 2), ("emptied", 2, 2), ("changed", 0, 1), ("changed", 2, 2)] {
            for file_first in [false, true] {
                let id = server.unsure_with_file(CHAT, "Look", |_| ());
                let older = |unsure: &mut Option<Unsure>| {
                    let Some(before) = unsure else { return };
                    let mut then = serde_json::to_value(&*before).unwrap();
                    then["when"]["secs_since_epoch"] = json!(then["when"]["secs_since_epoch"].as_u64().unwrap() - 3600 * hours);
                    *before = serde_json::from_value(then).unwrap();
                };
                every_doubt(CHAT, older);
                field("Look");
                if file_first {
                    detach(id);
                    happens(what);
                } else {
                    happens(what);
                    detach(id);
                }
                field("Look");
                send_alone(&server.client, CHAT, "Look", None).unwrap();
                assert_eq!(server.arrived(), vec!["Look"; arrives], "{what}, {hours} hours, the file first: {file_first}");
            }
        }
    }

    /// The window was loaded anew: it has the text again, but not the file.
    #[test]
    fn a_file_the_window_lost_leaves_its_text_unsure() {
        const CHAT: &str = "!lost:x";
        let server = Server::new();
        let id = server.unsure_with_file(CHAT, "Look", |_| ());
        let (_d, new, _) = put(CHAT, &["new.txt"]);
        ready(&new[0]);
        left_behind(CHAT, std::slice::from_ref(&id));
        assert!(items().contains_key(&id), "the window has it");
        send_alone(&server.client, CHAT, "Look", None).unwrap();
        assert_eq!(server.arrived(), ["Look"]);
        assert!(!items().contains_key(&id) && items().contains_key(&new[0]), "one that never went stays for the next message");
        detach(new[0].clone());
    }

    /// Loaded anew while it waits for the answer, the window calls again, before
    /// or after the next ↩.
    #[test]
    fn one_press_sends_once() {
        const CHAT: &str = "!press:x";
        let press = |n: usize| once(CHAT, n.to_string(), || Ok(json!(n)));
        let again = |n: usize| once(CHAT, n.to_string(), || panic!("{n} was sent twice"));
        assert_eq!((press(1), again(1), press(2), again(2)), (Ok(json!(1)), Ok(json!(1)), Ok(json!(2)), Ok(json!(2))));
        assert_eq!(again(1), Ok(json!(1)), "though another came before it");
        assert_eq!(once(CHAT, "failed".into(), || Err("no answer".into())), Err("no answer".into()));
        assert_eq!((press(3), once(CHAT, "failed".into(), || unreachable!())), (Ok(json!(3)), Err("no answer".into())));
        // Not every ↩ is kept for good.
        (4..4 + KNOWN).for_each(|n| assert!(press(n).is_ok()));
        assert_eq!(again(4), Ok(json!(4)));
        let last = all_last()[CHAT].clone();
        assert_eq!(last.lock().unwrap().len(), KNOWN);
    }

    /// The first one waits until it is told that the answer is there, so nothing
    /// here goes by how fast the Mac is.
    #[test]
    fn what_is_on_its_way_is_waited_for() {
        use std::sync::mpsc::channel;
        const CHAT: &str = "!way:x";
        let kept = |only: Option<&str>| drafts::waiting(only.map(str::to_string), |_, _| None);
        let ok = |goes: bool| json!({ "text": "Ok", "reply_to": null, "goes": goes });
        let answered = AtomicBool::new(false);
        keep_draft(CHAT.into(), "Ok".into(), None).unwrap();
        for others in [false, true] {
            answered.store(false, Ordering::Relaxed);
            let ((begins, begun), (answers, answer)) = (channel(), channel());
            let press = |n: &str| format!("{n}, {others}");
            std::thread::scope(|threads| {
                let first = threads.spawn(|| {
                    let answer = answer; // it can't be shared
                    once(CHAT, press("1"), || {
                        begins.send(()).unwrap();
                        answer.recv().unwrap();
                        answered.store(true, Ordering::Relaxed);
                        Err("no answer".into())
                    })
                });
                begun.recv().unwrap();
                assert_eq!(kept(None)[CHAT], ok(true), "asked at once, it is on its way");
                assert_eq!(once("!other:x", press("1"), || Ok(json!("other"))), Ok(json!("other")), "another chat doesn't wait");
                // The answer comes a moment after the others began to wait.
                let later = threads.spawn(move || {
                    std::thread::sleep(Duration::from_millis(100));
                    answers.send(()).unwrap();
                });
                if others {
                    let again = threads.spawn(|| once(CHAT, press("1"), || panic!("sent twice")));
                    let next = threads.spawn(|| once(CHAT, press("2"), || Ok(json!(answered.load(Ordering::Relaxed)))));
                    assert_eq!(again.join().unwrap(), Err("no answer".into()));
                    assert_eq!(next.join().unwrap(), Ok(json!(true)), "another ↩ comes after it");
                } else {
                    assert_eq!(kept(Some(CHAT)), json!({ CHAT: ok(false) }));
                    assert!(answered.load(Ordering::Relaxed), "asked for this one, it waits");
                }
                later.join().unwrap();
                assert_eq!(first.join().unwrap(), Err("no answer".into()));
            });
        }
    }

    /// As after a restart: only what was written down is known.
    fn restart(chat: &str) {
        let mut all = all_unsure();
        all.remove(chat);
        all.extend(drafts::unsure().remove(chat).map(|unsure| (chat.to_string(), unsure)));
    }

    #[test]
    fn a_text_that_outlasts_a_restart_arrives_once_and_the_same_words_later_again() {
        const CHAT: &str = "!once:x";
        let server = Server::new();
        let arrived = || server.arrived();
        let send = |text: &str| send_alone(&server.client, CHAT, text, Some("$q"));
        let field = |text: &str| { keep_draft(CHAT.into(), text.into(), Some("$q".into())).unwrap(); };
        // The real index isn't asked for the message it answers.
        let kept = || drafts::waiting(None, |chat, id| Some(json!([chat, id])));
        // `mid`: it was still waiting for the answer. Else it had said that there
        // was none.
        let ends_while_it_goes = |mid: bool| {
            server.breaks(true);
            field("O"); // the rest was typed right before ↩
            if mid {
                let goes = |what: &Unsure| drafts::goes(CHAT, what);
                assert!(files::send_text(&server.client, CHAT, "Ok", Some("$q"), &mut None, &goes).is_err());
            } else {
                assert!(send("Ok").is_err());
            }
            server.breaks(false);
            restart(CHAT);
            assert_eq!(kept()[CHAT], json!({ "text": "Ok", "reply_to": [CHAT, "$q"], "goes": false }), "it stands in the field again");
        };

        // Sent again as it stands there, also after a second restart.
        for mid in [true, false] {
            ends_while_it_goes(mid);
            field("Ok ");
            restart(CHAT);
            send("Ok").unwrap();
            assert_eq!(arrived(), ["Ok"], "ended while it waited: {mid}");
        }
        // It arrived, so the same words are a new message, now and later.
        assert_eq!(kept()[CHAT], Value::Null);
        for _ in 0..2 {
            restart(CHAT);
            field("Ok");
            send("Ok").unwrap();
        }
        assert_eq!(arrived(), ["Ok", "Ok"]);
        // The field was emptied, or another text stood there, before Corvy ended
        // once more: what is written then is new, whatever became of the first.
        let changes: [&dyn Fn(); 3] = [&|| forget_text(CHAT.into()), &|| field(""), &|| field("Okay")];
        for (change, mid) in changes.iter().flat_map(|c| [(c, true), (c, false)]) {
            ends_while_it_goes(mid);
            change();
            restart(CHAT);
            field("Ok");
            send("Ok").unwrap();
            assert_eq!(arrived(), ["Ok", "Ok"]);
        }
        // If nothing can be written down, it is sent all the same.
        field("Ok");
        let folder = drafts::path().parent().unwrap().to_path_buf();
        let may = |mode| std::fs::set_permissions(&folder, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        may(0o500);
        assert!(keep_draft(CHAT.into(), "Okay".into(), None).is_err());
        send("Ok").unwrap();
        may(0o700);
        assert_eq!(arrived(), ["Ok"]);
    }

    #[test]
    fn what_cannot_be_sent_is_said_at_once() {
        let many: Vec<String> = (0..MOST + 3).map(|n| format!("{n}.txt")).collect();
        let (dir, ids, errors) = put("!many:x", &many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((ids.len(), errors.last().unwrap().as_str()), (MOST, "Only 30 files go at once, so some were left out."));
        assert!(many.iter().all(|n| dir.path().join(n).exists()), "the user's own files stay");
        std::fs::create_dir(dir.path().join("Trip")).unwrap();
        let said = put_in("!c:x", Came { files: vec![dir.path().join("Trip"), dir.path().join("gone")], ..Default::default() }).unwrap();
        assert_eq!((said["files"].as_array().unwrap().len(), said["errors"].as_array().unwrap().len()), (0, 2));
        ids.into_iter().for_each(detach);
    }

    #[test]
    fn what_doesnt_get_ready_leaves_nothing() {
        let (_d, ids, _) = put("!e:x", &["a.txt", "b.txt"]);
        let folder = items()[&ids[0]].folder.clone();
        assert_eq!(prepare(&ids[0], |chat, _, _, _| anyhow::bail!("no {chat}")).unwrap_err(), "no !e:x");
        assert!(!items().contains_key(&ids[0]) && !folder.exists());
        // Taken away while it is made: it hears of it, and what it wrote goes.
        let folder = items()[&ids[1]].folder.clone();
        let said = prepare(&ids[1], |_, _, folder, stop| {
            detach(ids[1].clone());
            assert!(stop.load(Ordering::Relaxed));
            std::fs::create_dir_all(folder)?;
            std::fs::write(folder.join("ready"), "made up")?;
            Ok(Ready::file("b.txt", "text/plain", folder.join("ready")))
        });
        assert_eq!(said.unwrap_err(), "The file was taken away.");
        assert!(!folder.exists() && prepare(&ids[1], |_, _, _, _| unreachable!()).is_err());
    }

    /// What Corvy itself wrote down on the way in goes on every way out.
    #[test]
    fn pasted_pictures_and_promised_files_are_tidied_away() {
        let written = || {
            let file = new_folder().unwrap().1.join("Picture.png");
            std::fs::write(&file, "made up").unwrap();
            file
        };
        let put = |file: &PathBuf| {
            let said = put_in("!p:x", Came { files: vec![file.clone()], ..Default::default() }).unwrap();
            said["files"][0]["id"].as_str().unwrap().to_string()
        };
        let gone = |file: &PathBuf| !file.parent().unwrap().exists();
        let made = written();
        ready(&put(&made));
        assert!(gone(&made), "made ready");
        let taken = written();
        detach(put(&taken));
        assert!(gone(&taken), "taken away before");
        let empty = written();
        std::fs::write(&empty, "").unwrap();
        put_in("!p:x", Came { files: vec![empty.clone()], ..Default::default() }).unwrap();
        assert!(gone(&empty), "refused");
        // Photos writes several into one folder.
        let (one, two) = (written(), "Second.png");
        let two = one.with_file_name(two);
        std::fs::write(&two, "made up").unwrap();
        tidy(&one);
        assert!(!one.exists() && two.exists());
        tidy(&two);
        assert!(gone(&two));
        items().retain(|_, i| i.chat != "!p:x");
    }

    #[test]
    fn the_window_gets_pictures_and_nothing_else() {
        let (_d, ids, _) = put("!d:x", &["a.txt"]);
        let large = format!("{}/large", ids[0]);
        assert!(picture(&ids[0]).is_none(), "not ready");
        ready(&ids[0]);
        // The text itself stays here, however it is asked for.
        for path in [&ids[0], &large] {
            assert_eq!(picture(path), Some((b"small".to_vec(), "image/png")));
        }
        assert!(picture("../../etc/passwd").is_none());
        items().get_mut(&ids[0]).unwrap().out.as_mut().unwrap().ready.small.as_mut().unwrap().1 = "text/html".into();
        assert!(picture(&ids[0]).is_none(), "a picture and nothing else");
        detach(ids[0].clone());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_pasteboard_gives_files_before_pictures() {
        use objc2_app_kit::{NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardTypeTIFF};
        use objc2_foundation::{NSArray, NSData, NSString};
        // One of its own, so that the user's isn't touched.
        let board = NSPasteboard::pasteboardWithUniqueName();
        let (text, png, tiff, url) = unsafe { (NSPasteboardTypeString, NSPasteboardTypePNG, NSPasteboardTypeTIFF, NSPasteboardTypeFileURL) };
        let kinds = |kinds: &[&NSString]| unsafe { board.declareTypes_owner(&NSArray::from_slice(kinds), None) };
        kinds(&[text]);
        board.setString_forType(&NSString::from_str("words"), text);
        assert!(mac::on(&board).files.is_empty());
        kinds(&[tiff, png]);
        board.setData_forType(Some(&NSData::with_bytes(b"a tiff")), tiff);
        board.setData_forType(Some(&NSData::with_bytes(b"a png")), png);
        let came = mac::on(&board).files;
        assert!(came.len() == 1 && came[0].ends_with("Picture.png") && std::fs::read(&came[0]).unwrap() == b"a png");
        came.iter().for_each(|file| tidy(file));
        // The Finder puts a picture of the file beside it.
        kinds(&[png, url]);
        board.setData_forType(Some(&NSData::with_bytes(b"a png")), png);
        board.setString_forType(&NSString::from_str("file:///Library/Made%20up.pdf"), url);
        assert_eq!(mac::on(&board).files, [PathBuf::from("/Library/Made up.pdf")]);
        board.clearContents();
    }
}
