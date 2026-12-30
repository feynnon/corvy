//! Files on their way into the reply field and out of it (inbox::files does the
//! rest). They come in by three ways only: dropped onto the window, pasted, or
//! picked in the panel of macOS. The window can't name a file: it says which way
//! one came and gets a number for it, with its name, its size and a small
//! picture. Each belongs to the chat it was put into and goes to no other. With
//! ↩ it becomes part of a message (outbox.rs), which asks for it here.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::Emitter;

use crate::{err, voice, Res};
use inbox::config::{self, Owner};
use inbox::files::{self, Preparing, Ready, Taken};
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
    /// Once it is ready to go; or why it can't.
    ready: Option<Result<Ready, String>>,
    /// The message it goes with, once ↩ was pressed.
    with: Option<String>,
    stop: Arc<AtomicBool>,
    /// The user's own words (voice.rs): there is no other copy of them.
    recorded: bool,
}

impl Item {
    /// Whether it is still there when Corvy starts again.
    fn outlasts(&self) -> bool {
        self.recorded && voice::waits(&self.folder)
    }
}

#[cfg(test)]
pub fn outlasts(id: &str) -> bool {
    items().get(id).is_some_and(Item::outlasts)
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
/// One was made ready, or can't be, or was taken away.
static DONE: Condvar = Condvar::new();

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

/// At the end: nothing of what waited stays, but recordings that weren't sent.
pub fn leave() {
    items().retain(|_, item| item.outlasts());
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
        let Some(taken) = Taken::of(&store, &chat_id).map_err(err)? else { return Err("This chat takes no files.".into()) };
        let mut came = match from.as_str() {
            "drop" => dropped().all(),
            "paste" => mac::pasted(&window)?,
            "pick" => mac::picked(&window)?,
            _ => return Err("drop, paste or pick".into()),
        };
        if came.files.is_empty() && came.errors.is_empty() && from != "pick" {
            came.errors.push("That is no file and no picture.".into());
        }
        put_in(&chat_id, came, |looks| taken.words_with(looks))
    })
    .await
    .map_err(err)?
}

/// `words`: how many letters can go along with a file that looks like this.
fn put_in(chat: &str, came: Came, words: impl Fn(&str) -> u64) -> Res {
    let (mut put, mut errors) = (Vec::new(), came.errors);
    let mut left_out = false;
    for file in came.files {
        if items().values().filter(|i| i.chat == chat && i.with.is_none()).count() >= MOST {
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
                put.push(json!({ "id": id, "name": name, "size": size, "looks": looks(&name), "words": words(looks(&name)) }));
                let item = Item { chat: chat.into(), folder, from: Some(file), ready: None, with: None, stop: Default::default(), recorded: false };
                items().insert(id, item);
            }
        }
    }
    if left_out {
        errors.push(format!("Only {MOST} files go at once, so some were left out."));
    }
    Ok(json!({ "files": put, "errors": errors }))
}

/// A recording is a file from its first moment (voice.rs), under the number it has
/// for good: also after a restart the server knows whether it already got it.
pub fn recorded(id: &str, chat: &str, folder: PathBuf) {
    let from = Some(folder.join("sound.wav"));
    items().entry(id.into()).or_insert_with(|| Item { chat: chat.into(), folder, from, ready: None, with: None, stop: Default::default(), recorded: true });
}

/// Whether it left the reply field: it belongs to a message now.
pub fn goes(id: &str) -> bool {
    items().get(id).is_some_and(|item| item.with.is_some())
}

/// The sound of a recording that waits.
pub fn sound(id: &str) -> Option<PathBuf> {
    items().get(id).filter(|item| item.recorded).map(|item| item.folder.join("sound.wav"))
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
        make(&app, &id);
        let items = wait_for(&id);
        let Some(item) = items.get(&id) else { return Err(GONE.into()) };
        match &item.ready {
            Some(Ok(ready)) => Ok(about(&id, ready, Taken::of(&Store::open_read(&config::index_path()).map_err(err)?, &item.chat).map_err(err)?)),
            Some(Err(why)) => Err(why.clone()),
            None => Err(GONE.into()),
        }
    })
    .await
    .map_err(err)?
}

/// What the window needs to show it as it will look in the chat.
fn about(id: &str, ready: &Ready, taken: Option<Taken>) -> Value {
    let words = taken.map(|t| t.words_with(ready.looks()));
    json!({ "id": id, "name": ready.name, "size": ready.size, "looks": ready.looks(), "picture": ready.small.is_some(), "type": ready.mime,
        "w": ready.sides.map(|s| s.0), "h": ready.sides.map(|s| s.1), "duration": ready.ms, "words": words })
}

const GONE: &str = "The file was taken away.";

fn make(app: &tauri::AppHandle, id: &str) {
    if sound(id).is_some() {
        return prepare(id, |chat, _, folder, _| voice::ready(chat, folder));
    }
    let percent = |n: u8| { let _ = app.emit("getting-ready", json!({ "id": id, "percent": n })); };
    prepare(id, |chat, from, folder, stop| {
        let store = Store::open_read(&config::index_path())?;
        let taken = Taken::of(&store, chat)?.ok_or_else(|| anyhow::anyhow!("This chat takes no files."))?;
        let owner = Owner::load()?;
        let server = Client::new(&owner.homeserver, &owner.access_token).upload_limit().ok().flatten().unwrap_or(SERVER);
        let program = std::env::current_exe()?;
        Preparing { taken: &taken, server, program: &program, folder, percent: &percent, stop }.ready(from)
    });
}

/// One file's way to being ready, whatever `work` does to it. If that fails,
/// nothing of it stays but the reason. Whoever comes second finds nothing to do.
fn prepare(id: &str, work: impl FnOnce(&str, &Path, &Path, &AtomicBool) -> anyhow::Result<Ready>) {
    // One after the other, so that thirty photos don't stop the Mac. They don't
    // wait for a long video, and what you just said waits for neither.
    static VIDEOS: Mutex<()> = Mutex::new(());
    static VOICES: Mutex<()> = Mutex::new(());
    static OTHERS: Mutex<()> = Mutex::new(());
    let turn_of = |item: &Item| match &item.from {
        None => None,
        Some(_) if item.recorded => Some(&VOICES),
        Some(from) if looks(&from.to_string_lossy()) == "video" => Some(&VIDEOS),
        Some(_) => Some(&OTHERS),
    };
    let Some(turn) = items().get(id).and_then(turn_of) else { return };
    let turn = turn.lock().unwrap_or_else(|broken| broken.into_inner());
    let (chat, folder, from, stop) = {
        let mut items = items();
        let Some(item) = items.get_mut(id) else { return };
        let Some(from) = item.from.take() else { return };
        item.ready = None;
        (item.chat.clone(), item.folder.clone(), from, item.stop.clone())
    };
    let ready = work(&chat, &from, &folder, &stop);
    drop(turn);
    tidy(&from);
    let mut items = items();
    match items.get_mut(id) {
        Some(item) => {
            match &ready {
                Err(_) if item.recorded => item.from = Some(from), // there is no other copy, so it can be tried again
                Err(_) => { let _ = std::fs::remove_dir_all(&folder); }
                Ok(_) => {}
            }
            item.ready = Some(ready.map_err(|e| e.to_string()));
        }
        // Taken away meanwhile, and its folder with it; what was written after
        // that goes too.
        None => { let _ = std::fs::remove_dir_all(&folder); }
    }
    DONE.notify_all();
}

/// Returns once this file is ready, can't be, or is gone.
fn wait_for(id: &str) -> MutexGuard<'static, BTreeMap<String, Item>> {
    let still = |items: &mut BTreeMap<String, Item>| items.get(id).is_some_and(|i| i.ready.is_none());
    DONE.wait_while(items(), still).unwrap_or_else(|broken| broken.into_inner())
}

/// The file for a message that is about to go. The window has it made ready as
/// soon as it is there; if it was loaded anew before, that happens here.
pub fn ready(app: &tauri::AppHandle, chat: &str, id: &str) -> Result<Ready, String> {
    make(app, id);
    taken_from(chat, id)
}

fn taken_from(chat: &str, id: &str) -> Result<Ready, String> {
    match wait_for(id).get(id) {
        Some(item) if item.chat == chat => item.ready.clone().unwrap_or_else(|| Err(GONE.into())),
        Some(_) => Err(ELSEWHERE.into()),
        None => Err("The file isn’t there any more.".into()),
    }
}

const ELSEWHERE: &str = "That file belongs to another chat.";

/// From now on it belongs to this message, and to no other.
pub fn claim(chat: &str, id: &str, message: &str) -> Result<(), String> {
    match items().get_mut(id) {
        None => Err("The file isn’t there any more.".into()),
        Some(item) if item.chat != chat => Err(ELSEWHERE.into()),
        Some(item) if item.with.as_ref().is_some_and(|with| with != message) => Err("That file is being sent already.".into()),
        Some(item) => { item.with = Some(message.into()); Ok(()) }
    }
}

/// The user took a file out of the reply field.
#[tauri::command(async)]
pub fn detach(id: String) {
    // With ↩ it became part of a message; that is taken back as a whole.
    if items().get(&id).is_some_and(|i| i.with.is_none()) {
        remove(&id, Duration::ZERO);
    }
}

/// Its message was taken back. A recording is in the reply field again: there is
/// no other copy, so only the user throws it away (voice.rs).
pub fn give_back(id: &str) {
    if let Some(item) = items().get_mut(id).filter(|item| item.recorded) {
        item.with = None;
        return;
    }
    remove(id, Duration::ZERO);
}

/// It isn't needed any more, after a while.
pub fn remove(id: &str, after: Duration) {
    if let Some(item) = items().get(id).filter(|item| item.recorded) {
        voice::done(&item.folder);
    }
    let id = id.to_string();
    let gone = move || {
        let gone = items().remove(&id);
        DONE.notify_all();
        drop(gone); // deletes its copy, without holding up the others
    };
    if after.is_zero() {
        gone();
    } else {
        std::thread::spawn(move || { std::thread::sleep(after); gone() });
    }
}

/// `media://localhost/attached/<number>`: the picture of a waiting file, and
/// `…/large` the file that will be sent, if the window shows or plays it: a
/// picture, a sound.
pub fn picture(id: &str) -> Option<(Vec<u8>, &'static str)> {
    let (id, large) = id.strip_suffix("/large").map_or((id, false), |id| (id, true));
    let items = items();
    let ready = items.get(id)?.ready.as_ref()?.as_ref().ok()?;
    let shown = |mime: &str, kinds: &[&str]| crate::INLINE.into_iter().find(|t| kinds.iter().any(|k| t.starts_with(k)) && *t == mime);
    if large && matches!(ready.looks(), "picture" | "sound") {
        let (path, mime) = (ready.path.clone(), shown(&ready.mime, &["image/", "audio/"])?);
        drop(items);
        return Some((std::fs::read(path).ok()?, mime));
    }
    let (bytes, mime, _) = ready.small.as_ref()?;
    Some((bytes.clone(), shown(mime, &["image/"])?))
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
        let said = put_in(chat, Came { files, errors: vec!["before".into()], ..Default::default() }, |_| 7).unwrap();
        let text = |v: &Value| v.as_str().unwrap().to_string();
        let ids = said["files"].as_array().unwrap().iter().map(|f| text(&f["id"])).collect();
        (dir, ids, said["errors"].as_array().unwrap().iter().map(text).collect())
    }

    /// Through `prepare`, with a small picture, as if it had one.
    fn ready(id: &str) {
        prepare(id, |_, from, folder, _| {
            let path = folder.join("ready");
            std::fs::copy(from, &path)?;
            let mut ready = Ready::file("a.txt", "text/plain", path);
            ready.small = Some((b"small".to_vec(), "image/png".into(), (1, 1)));
            Ok(ready)
        });
        let items = items();
        let Some(Ok(ready)) = &items[id].ready else { panic!("{id} isn't ready") };
        assert_eq!(about(id, ready, None), json!({ "id": id, "name": "a.txt", "size": 7, "looks": "file", "picture": true,
            "type": "text/plain", "w": null, "h": null, "duration": null, "words": null }));
    }

    #[test]
    fn a_file_goes_only_where_it_was_put_and_with_one_message() {
        let (_d, ids, errors) = put("!a:x", &["a.txt", "b.jpg"]);
        assert_eq!((ids.len(), errors), (2, vec!["before".to_string()]));
        ready(&ids[0]);
        assert_eq!(claim("!b:x", &ids[0], "1").unwrap_err(), "That file belongs to another chat.");
        assert_eq!(taken_from("!b:x", &ids[0]).unwrap_err(), "That file belongs to another chat.");
        assert_eq!(claim("!a:x", "f0", "1").unwrap_err(), "The file isn’t there any more.");
        // The same ↩ may come twice, another one can't have it.
        assert_eq!((claim("!a:x", &ids[0], "1"), claim("!a:x", &ids[0], "1")), (Ok(()), Ok(())));
        assert_eq!(claim("!a:x", &ids[0], "2").unwrap_err(), "That file is being sent already.");
        let copy = taken_from("!a:x", &ids[0]).unwrap().path;
        // It isn't in the field any more, so it can't be taken out of that.
        detach(ids[0].clone());
        assert!(copy.exists());
        remove(&ids[0], Duration::ZERO);
        assert!(!copy.exists() && taken_from("!a:x", &ids[0]).is_err());
        detach(ids[1].clone());
        assert!(!items().contains_key(&ids[1]));
    }

    /// ↩ doesn't wait until a file is ready; its message does.
    #[test]
    fn a_message_waits_for_its_file_until_it_is_ready_or_cannot_be() {
        for (how, comes) in [("ready", Ok("a.txt")), ("broken", Err("no !f:x")), ("taken back", Err("The file isn’t there any more."))] {
            let (_d, ids, _) = put("!f:x", &["a.txt"]);
            std::thread::scope(|threads| {
                let file = threads.spawn(|| taken_from("!f:x", &ids[0]).map(|f| f.name));
                std::thread::sleep(Duration::from_millis(30));
                assert!(!file.is_finished());
                match how {
                    "ready" => ready(&ids[0]),
                    "broken" => prepare(&ids[0], |chat, _, _, _| anyhow::bail!("no {chat}")),
                    _ => remove(&ids[0], Duration::ZERO),
                }
                assert_eq!(file.join().unwrap(), comes.map(String::from).map_err(String::from), "{how}");
            });
            remove(&ids[0], Duration::ZERO);
        }
    }

    #[test]
    fn what_cannot_be_sent_is_said_at_once() {
        let many: Vec<String> = (0..MOST + 3).map(|n| format!("{n}.txt")).collect();
        let (dir, ids, errors) = put("!many:x", &many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((ids.len(), errors.last().unwrap().as_str()), (MOST, "Only 30 files go at once, so some were left out."));
        assert!(many.iter().all(|n| dir.path().join(n).exists()), "the user's own files stay");
        // Once they are on their way there is room for others.
        claim("!many:x", &ids[0], "1").unwrap();
        let more = put("!many:x", &["more.txt", "one too many.txt"]).1;
        assert_eq!(more.len(), 1);
        detach(more[0].clone());
        remove(&ids[0], Duration::ZERO);
        std::fs::create_dir(dir.path().join("Trip")).unwrap();
        let said = put_in("!c:x", Came { files: vec![dir.path().join("Trip"), dir.path().join("gone")], ..Default::default() }, |_| 0).unwrap();
        assert_eq!((said["files"].as_array().unwrap().len(), said["errors"].as_array().unwrap().len()), (0, 2));
        ids.into_iter().for_each(detach);
    }

    #[test]
    fn what_doesnt_get_ready_leaves_nothing_but_the_reason() {
        let (_d, ids, _) = put("!e:x", &["a.txt", "b.txt"]);
        let folder = items()[&ids[0]].folder.clone();
        prepare(&ids[0], |chat, _, _, _| anyhow::bail!("no {chat}"));
        assert_eq!(taken_from("!e:x", &ids[0]).unwrap_err(), "no !e:x");
        assert!(!folder.exists());
        detach(ids[0].clone());
        assert!(!items().contains_key(&ids[0]));
        // Taken away while it is made: it hears of it, and what it wrote goes.
        let folder = items()[&ids[1]].folder.clone();
        prepare(&ids[1], |_, _, folder, stop| {
            detach(ids[1].clone());
            assert!(stop.load(Ordering::Relaxed));
            std::fs::create_dir_all(folder)?;
            std::fs::write(folder.join("ready"), "made up")?;
            Ok(Ready::file("b.txt", "text/plain", folder.join("ready")))
        });
        assert!(!folder.exists() && taken_from("!e:x", &ids[1]).is_err());
        prepare(&ids[1], |_, _, _, _| unreachable!());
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
            let said = put_in("!p:x", Came { files: vec![file.clone()], ..Default::default() }, |_| 0).unwrap();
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
        put_in("!p:x", Came { files: vec![empty.clone()], ..Default::default() }, |_| 0).unwrap();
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
        let change = |how: &dyn Fn(&mut Ready)| how(items().get_mut(&ids[0]).unwrap().ready.as_mut().unwrap().as_mut().unwrap());
        change(&|ready| ready.small.as_mut().unwrap().1 = "text/html".into());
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
