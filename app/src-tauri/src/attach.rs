//! Files on their way into the reply field and out of it (inbox::files does the
//! rest). They come in by three ways only: dropped onto the window, pasted, or
//! picked in the panel of macOS. The window can't name a file: it says which way
//! one came and gets a number for it, with its name, its size and a small
//! picture. Each belongs to the chat it was put into and goes to no other.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::Emitter;

use crate::{err, Res};
use inbox::config::{self, Owner};
use inbox::files::{self, Outgoing, Preparing, Sending, Taken};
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
    for file in came.files {
        if items().values().filter(|i| i.chat == chat).count() >= MOST {
            errors.push(format!("Only {MOST} files go at once, so some were left out."));
            break;
        }
        match files::glance(&file) {
            Err(e) => errors.push(e.to_string()),
            Ok((name, size)) => {
                let (id, folder) = new_folder().map_err(err)?;
                put.push(json!({ "id": id, "name": name, "size": size, "looks": looks(&name) }));
                let item = Item { chat: chat.into(), folder, from: Some(file), out: None, stop: Default::default() };
                items().insert(id, item);
            }
        }
    }
    Ok(json!({ "files": put, "errors": errors }))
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
        // One after the other, so that thirty photos don't stop the Mac. They
        // don't wait for a long video.
        static VIDEOS: Mutex<()> = Mutex::new(());
        static OTHERS: Mutex<()> = Mutex::new(());
        let gone = "The file was taken away.";
        let video = items().get(&id).and_then(|i| Some(looks(&i.from.as_ref()?.to_string_lossy()) == "video")).ok_or(gone)?;
        let turn = if video { &VIDEOS } else { &OTHERS }.lock().unwrap_or_else(|broken| broken.into_inner());
        let (chat, folder, from, stop) = {
            let mut items = items();
            let item = items.get_mut(&id).ok_or(gone)?;
            (item.chat.clone(), item.folder.clone(), item.from.take().ok_or(gone)?, item.stop.clone())
        };
        let store = Store::open_read(&config::index_path()).map_err(err)?;
        let taken = Taken::of(&store, &chat).map_err(err)?.ok_or("This chat takes no files.")?;
        let owner = Owner::load().map_err(err)?;
        let server = Client::new(&owner.homeserver, &owner.access_token).upload_limit().ok().flatten().unwrap_or(SERVER);
        let percent = |n: u8| { let _ = app.emit("getting-ready", json!({ "id": id, "percent": n })); };
        let program = std::env::current_exe().map_err(err)?;
        let how = Preparing { taken: &taken, server, program: &program, folder: &folder, percent: &percent, stop: &stop };
        let ready = how.ready(&from);
        drop(turn);
        // A pasted picture was only written down for this. The last one there
        // takes the folder along.
        if from.starts_with(waiting()) {
            let _ = std::fs::remove_file(&from);
            let _ = from.parent().map(std::fs::remove_dir);
        }
        let mut items = items();
        match ready {
            Err(e) => {
                items.remove(&id);
                Err(e.to_string())
            }
            Ok(ready) => {
                // Taken away meanwhile: its folder is already gone.
                let item = items.get_mut(&id).ok_or(gone)?;
                let about = json!({ "id": id, "name": ready.name, "size": ready.size, "looks": ready.looks(), "picture": ready.small.is_some() });
                item.out = Some(Outgoing::new(ready, &id));
                Ok(about)
            }
        }
    })
    .await
    .map_err(err)?
}

/// The user took a file out of the reply field.
#[tauri::command(async)]
pub fn detach(id: String) {
    let gone = items().remove(&id);
    drop(gone); // deletes its copy, without holding up the others
}

/// Sends files from the reply field with the text there, in this order. Which
/// one it is at comes as the event `sending`.
#[tauri::command]
pub async fn send_files(app: tauri::AppHandle, chat_id: String, ids: Vec<String>, text: String, reply_to: Option<String>) -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = take_out(&chat_id, &ids)?;
        let sent = (|| -> anyhow::Result<files::Outcome> {
            let owner = Owner::load()?;
            let store = Store::open_read(&config::index_path())?;
            let client = Client::new(&owner.homeserver, &owner.access_token);
            let sending = Sending { store: &store, client: &client, ready: &|network| inbox::can_send(network, &owner) };
            let step = |at: usize| { let _ = app.emit("sending", json!({ "chat_id": chat_id, "at": at + 1, "of": ids.len() })); };
            Ok(sending.send(&chat_id, &mut out, text.trim(), reply_to.as_deref(), &step))
        })();
        let sent = sent.unwrap_or_else(|e| files::Outcome { error: Some(e.to_string()), ..Default::default() });
        put_back(&ids, out, sent.sent);
        Ok(json!({ "sent": ids[..sent.sent], "text_sent": sent.text_sent, "error": sent.error }))
    })
    .await
    .map_err(err)?
}

/// All of them or none. While they are out nobody else can send them.
fn take_out(chat: &str, ids: &[String]) -> Result<Vec<Outgoing>, String> {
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

/// What wasn't sent waits again, the rest is gone.
fn put_back(ids: &[String], out: Vec<Outgoing>, sent: usize) {
    let mut items = items();
    for (n, (id, file)) in ids.iter().zip(out).enumerate() {
        if n < sent {
            items.remove(id);
        } else if let Some(item) = items.get_mut(id) {
            item.out = Some(file);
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
    fn on(board: &NSPasteboard) -> Came {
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

    /// As if `make_ready` had been there.
    fn ready(id: &str) {
        let path = items()[id].folder.join("ready");
        std::fs::write(&path, "made up").unwrap();
        let ready = files::Ready::file("a.txt", "text/plain", path);
        items().get_mut(id).unwrap().out = Some(Outgoing::new(ready, id));
    }

    #[test]
    fn a_file_goes_only_where_it_was_put_and_only_once() {
        let (_d, ids, errors) = put("!a:x", &["a.txt", "b.jpg"]);
        assert_eq!((ids.len(), errors), (2, vec!["before".to_string()]));
        let no = |chat: &str, ids: &[String]| take_out(chat, ids).err().unwrap();
        assert_eq!(no("!a:x", &ids), "A file isn’t ready yet.");
        ids.iter().for_each(|id| ready(id));
        assert_eq!(no("!b:x", &ids), "That file belongs to another chat.");
        assert_eq!(no("!a:x", &[ids[0].clone(), ids[0].clone()]), "A file isn’t ready yet.");
        assert_eq!(no("!a:x", &["f0".into()]), "A file isn’t there any more.");

        let folder = items()[&ids[0]].folder.clone();
        let out = take_out("!a:x", &ids).unwrap();
        assert_eq!(no("!a:x", &ids), "A file isn’t ready yet.", "it is being sent already");
        // The second one wasn't sent: it waits again, the first is gone.
        put_back(&ids, out, 1);
        assert!(!folder.exists() && !items().contains_key(&ids[0]));
        assert_eq!(take_out("!a:x", &ids[1..]).unwrap().len(), 1);
        detach(ids[1].clone());
        assert!(!items().contains_key(&ids[1]));
    }

    #[test]
    fn what_cannot_be_sent_is_said_at_once() {
        let many: Vec<String> = (0..MOST + 3).map(|n| format!("{n}.txt")).collect();
        let (dir, ids, errors) = put("!many:x", &many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((ids.len(), errors.last().unwrap().as_str()), (MOST, "Only 30 files go at once, so some were left out."));
        std::fs::create_dir(dir.path().join("Trip")).unwrap();
        let said = put_in("!c:x", Came { files: vec![dir.path().join("Trip"), dir.path().join("gone")], ..Default::default() }).unwrap();
        assert_eq!((said["files"].as_array().unwrap().len(), said["errors"].as_array().unwrap().len()), (0, 2));
        ids.into_iter().for_each(detach);
    }

    #[test]
    fn the_window_gets_pictures_and_nothing_else() {
        let (_d, ids, _) = put("!d:x", &["a.txt"]);
        assert!(picture(&ids[0]).is_none(), "not ready");
        ready(&ids[0]);
        for path in [ids[0].clone(), format!("{}/large", ids[0]), "../../etc/passwd".into()] {
            assert!(picture(&path).is_none(), "{path}");
        }
        detach(ids[0].clone());
    }
}
