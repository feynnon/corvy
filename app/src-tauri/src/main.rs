//! The inbox window. It reads the same index as the MCP server and, unlike
//! the MCP server, may send: replies and read markers go to the local Matrix
//! server as the owner, and the bridges pass them on.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod recorder;

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Emitter, Manager};

use inbox::config::{self, AgentAccess, Owner};
use inbox::kinds;
use inbox::matrix::Client;
use inbox::query::{ChatFilter, Reader, SearchFilter};
use inbox::store::{Before, Label, Put, Store, Workspace};
use inbox::voice::{self, Recording};
use inbox::sokki;

// Commands are `async` so they run off the main thread: a slow bridge or a
// busy disk must not freeze the window.
type Res = Result<Value, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The window is on its way out of full screen and goes away after that.
#[cfg(target_os = "macos")]
static LEAVING: AtomicBool = AtomicBool::new(false);

/// Hides the window. Hidden while it fills the screen, it would leave that
/// screen black, so then it takes its own size back first.
fn put_away(w: &tauri::Window) {
    #[cfg(target_os = "macos")]
    if w.is_fullscreen().unwrap_or(false) && w.set_fullscreen(false).is_ok() {
        LEAVING.store(true, Ordering::Relaxed);
        return;
    }
    let _ = w.hide();
}

/// The second half of `put_away`: macOS says when full screen has ended.
#[cfg(target_os = "macos")]
fn after_full_screen(app: tauri::AppHandle) {
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
    let ended = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        if LEAVING.swap(false, Ordering::Relaxed) {
            // From a thread, so that it comes after what the window itself
            // still does at the end of full screen.
            let app = app.clone();
            std::thread::spawn(move || app.get_webview_window("main").map(|w| w.hide()));
        }
    });
    let name = NSString::from_str("NSWindowDidExitFullScreenNotification");
    // The centre keeps the observer for as long as the app runs.
    unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(&name), None, None, &ended) };
}

fn with_reader<T>(f: impl FnOnce(&Reader) -> anyhow::Result<T>) -> Result<T, String> {
    let owner = Owner::load().map_err(err)?;
    let store = Store::open_read(&config::index_path()).map_err(err)?;
    let r = Reader { store: &store, owner: owner.user_id, blocked: Default::default(), pictures: true };
    f(&r).map_err(err)
}

fn workspace_from(name: Option<String>) -> Result<Option<Workspace>, String> {
    name.map(|n| n.parse()).transpose().map_err(err)
}

#[tauri::command(async)]
fn list_chats(view: String, network: Option<String>, query: Option<String>, workspace: Option<String>) -> Res {
    let workspace = workspace_from(workspace)?;
    let mut f = ChatFilter { limit: 5000, network, query, workspace, ..Default::default() };
    match view.as_str() {
        "review" => f.to_review = true,
        "reply" => f.needs_reply = true,
        "unread" => f.unread_only = true,
        "official" => f.networks = ["elster", "ba", "gmail"].map(String::from).to_vec(),
        _ => {}
    }
    with_reader(|r| r.list_chats(&f))
}

#[tauri::command(async)]
fn read_chat(chat_id: String, before: Option<i64>) -> Res {
    with_reader(|r| r.read_chat(&chat_id, 80, before, None, None))
}

#[tauri::command(async)]
fn search(query: String, workspace: Option<String>) -> Res {
    let workspace = workspace_from(workspace)?;
    with_reader(|r| r.search(&query, &SearchFilter { workspace, limit: 100, ..Default::default() }))
}

/// The user puts a chat into a workspace; agents leave it there.
#[tauri::command(async)]
fn set_workspace(chat_id: String, workspace: String) -> Res {
    let label = Label { workspace: workspace.parse().map_err(err)?, by_you: true, reason: None, sure: true, seen: None };
    let store = Store::open(&config::index_path()).map_err(err)?;
    store.set_workspace(&chat_id, &label).map_err(err)?;
    Ok(Value::Null)
}

/// What is known about one chat, without its messages.
#[tauri::command(async)]
fn chat(chat_id: String) -> Res {
    with_reader(|r| r.chat_info(&chat_id))
}

/// Settles, snoozes, mutes or pins chats, or takes that back. Returns where
/// they were, for `put_back`.
#[tauri::command(async)]
fn put(chat_ids: Vec<String>, how: Put) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    let before = store.put(&chat_ids, how, jiff::Timestamp::now().as_millisecond()).map_err(err)?;
    serde_json::to_value(before).map_err(err)
}

#[tauri::command(async)]
fn put_back(before: Vec<Before>) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    store.put_back(&before).map_err(err)?;
    Ok(Value::Null)
}

/// A voice message's words as they were heard, before they were tidied.
#[tauri::command(async)]
fn heard(message_id: String) -> Res {
    let store = Store::open_read(&config::index_path()).map_err(err)?;
    Ok(json!(store.heard(&message_id).map_err(err)?))
}

/// The user takes a word put right in a voice message back, or takes one the
/// model wasn't sure of. Returns the text and the fixes as they are now.
#[tauri::command(async)]
fn set_fix(message_id: String, index: usize, on: bool) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    store.set_fix(&message_id, index, on).map_err(err)?;
    let text: String = store
        .db
        .query_row("SELECT body FROM events WHERE event_id = ?1", [&message_id], |r| r.get(0))
        .map_err(err)?;
    Ok(json!({ "text": text, "fixes": store.fixes(&message_id).map_err(err)? }))
}

/// Whether the user's Claude Code checks voice messages for misheard words.
#[tauri::command(async)]
fn set_ask_claude(on: bool) -> Res {
    let mut s = config::Settings::load();
    s.ask_claude = on;
    s.save().map_err(err)?;
    Ok(Value::Null)
}

/// The user agrees with how agents sorted these chats.
#[tauri::command(async)]
fn confirm_workspaces(chat_ids: Vec<String>) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    store.confirm_workspaces(&chat_ids).map_err(err)?;
    Ok(Value::Null)
}

#[tauri::command(async)]
fn status(workspace: Option<String>) -> Res {
    let workspace = workspace_from(workspace)?;
    let mut s = with_reader(|r| r.stats(workspace))?;
    s["agent_access"] = serde_json::to_value(AgentAccess::load().ok()).map_err(err)?;
    s["ask_claude"] = json!(config::Settings::load().ask_claude);
    s["can_tidy"] = json!(sokki::tidier().is_some());
    Ok(s)
}

/// Which networks are connected. On its own, because it asks the bridges and
/// may take seconds while they start.
#[tauri::command(async)]
fn accounts() -> Res {
    Ok(inbox::accounts(&Owner::load().map_err(err)?))
}

#[tauri::command(async)]
fn send(chat_id: String, text: String, reply_to: Option<String>) -> Res {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty message".into());
    }
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let txn = format!("app{}", jiff::Timestamp::now().as_nanosecond());
    client.send_text(&chat_id, text, reply_to.as_deref(), &txn).map_err(err)
}

#[tauri::command(async)]
fn mark_read(chat_id: String, event_id: String) -> Res {
    // The window test opens real chats; the other side must not see that.
    if std::env::var_os("LOCAL_INBOX_SELFTEST").is_some() {
        return Ok(Value::Null);
    }
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    client.mark_read(&chat_id, &event_id).map_err(err)
}

// --- voice messages and dictating ---------------------------------------------
// Errors in one word ("no-sokki") are cases the window has its own words for.

/// Runs something that takes a while on a thread no other command needs.
async fn apart<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

/// Whether there is something on this Mac now that writes down what is said.
fn writer() -> Result<std::path::PathBuf, String> {
    let program = sokki::transcriber().ok_or("no-sokki")?;
    // It would wait for the end of the meeting.
    if sokki::in_meeting() { Err("meeting".into()) } else { Ok(program) }
}

#[tauri::command]
async fn record_start(app: tauri::AppHandle, chat_id: String, dictated: bool) -> Result<Recording, String> {
    apart(move || {
        if dictated {
            writer()?; // said before they speak, not after
        }
        recorder::start(app, &chat_id, dictated)
    })
    .await
}

/// Ends a recording. None if it was too short to be meant.
#[tauri::command]
async fn record_stop(id: String) -> Result<Option<Recording>, String> {
    apart(move || {
        recorder::stop();
        let rec = Recording::load(&id).map_err(err)?.finish().map_err(err)?;
        if rec.seconds < Some(voice::SHORTEST) {
            rec.delete();
            return Ok(None);
        }
        Ok(Some(rec))
    })
    .await
}

/// Deletes a recording. `undoable`: only when Corvy starts again, unless
/// `record_keep` takes it back.
#[tauri::command(async)]
fn record_drop(id: String, undoable: bool) -> Res {
    if recorder::now().as_ref() == Some(&id) {
        recorder::stop();
    }
    if undoable {
        return record_over(&id, true);
    }
    if let Ok(rec) = Recording::load(&id) {
        rec.delete();
    }
    Ok(Value::Null)
}

#[tauri::command(async)]
fn record_keep(id: String) -> Res {
    record_over(&id, false)
}

fn record_over(id: &str, over: bool) -> Res {
    let mut rec = Recording::load(id).map_err(err)?;
    rec.over = over;
    rec.save().map_err(err)?;
    Ok(Value::Null)
}

/// What was recorded and not sent, also before the last start.
#[tauri::command(async)]
fn recordings() -> Vec<Recording> {
    voice::waiting(recorder::now().as_deref(), jiff::Timestamp::now().as_second())
}

/// What is said in a recording.
#[tauri::command]
async fn recording_text(id: String) -> Result<String, String> {
    apart(move || {
        let rec = Recording::load(&id).map_err(err)?;
        if let Some(text) = rec.text {
            return Ok(text);
        }
        let text = sokki::transcribe(&writer()?, &rec.file()).map_err(|e| match e.to_string() {
            e if e == sokki::NO_SPEECH => "no-speech".into(),
            e => e,
        })?;
        // Meanwhile it may have been sent, or deleted: then it stays that way.
        if let Ok(now) = Recording::load(&id) {
            Recording { text: Some(text.clone()), ..now }.save().map_err(err)?;
        }
        Ok(text)
    })
    .await
}

/// The user's words made readable, on this Mac only. None if they are fine as
/// they are, or if there is no room for a language model now.
#[tauri::command]
async fn tidy_words(chat_id: String, text: String) -> Result<Option<String>, String> {
    apart(move || {
        let Some(program) = sokki::tidier().filter(|_| !sokki::in_meeting() && sokki::memory_free()) else { return Ok(None) };
        let owner = Owner::load().map_err(err)?;
        let store = Store::open_read(&config::index_path()).map_err(err)?;
        let people = store.people(&chat_id, &owner.user_id).map_err(err)?;
        let (tidied, _) = sokki::tidy(&program, &text, &people, false).map_err(err)?;
        Ok(Some(tidied).filter(|t| *t != text))
    })
    .await
}

fn owner_client() -> Result<Client, String> {
    let owner = Owner::load().map_err(err)?;
    Ok(Client::new(&owner.homeserver, &owner.access_token))
}

/// Sends a recording as a voice message, `text` with it. `text_follows`: it
/// isn't written down yet and comes with `send_voice_text`.
#[tauri::command]
async fn send_voice(id: String, text: Option<String>, reply_to: Option<String>, text_follows: bool) -> Result<voice::Sent, String> {
    apart(move || {
        let mut rec = Recording::load(&id).map_err(err)?;
        let network = with_reader(|r| r.chat_info(&rec.chat_id))?["network"].as_str().unwrap_or_default().to_string();
        let text = text.as_deref().map(str::trim).filter(|t| !t.is_empty());
        let sent = voice::send(&owner_client()?, &network, &rec, text, reply_to.as_deref()).map_err(err)?;
        if text_follows {
            rec.over = true;
            rec.save().map_err(err)?;
        } else {
            rec.delete();
        }
        Ok(sent)
    })
    .await
}

/// The text of a voice message that went ahead of it, as an answer to it.
#[tauri::command]
async fn send_voice_text(id: String, voice_id: String, text: String) -> Res {
    apart(move || {
        let rec = Recording::load(&id).map_err(err)?;
        voice::send_text(&owner_client()?, &rec, &voice_id, text.trim()).map_err(err)?;
        let store = Store::open(&config::index_path()).map_err(err)?;
        store.set_said(&voice_id, text.trim(), jiff::Timestamp::now().as_second()).map_err(err)?;
        rec.delete();
        Ok(Value::Null)
    })
    .await
}

/// Opens the place where the user can put right what recording is missing.
#[tauri::command(async)]
fn open_help(what: String) -> Res {
    let place = match what.as_str() {
        "no-permission" => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        "no-sokki" => "https://sokki.org",
        _ => return Err("unknown".into()),
    };
    Command::new("/usr/bin/open").arg(place).status().map_err(err)?;
    Ok(Value::Null)
}

/// Shares (or stops sharing) a chat or a whole network with agents.
#[tauri::command(async)]
fn set_agent_access(chat_id: Option<String>, network: Option<String>, allowed: bool) -> Res {
    let mut a = AgentAccess::load().map_err(|e| format!("{e:#}"))?;
    let (list, key) = match (chat_id, network) {
        (Some(c), _) => (&mut a.chats, c),
        (None, Some(n)) => (&mut a.networks, n),
        _ => return Err("chat_id or network".into()),
    };
    list.retain(|x| *x != key);
    if !allowed {
        list.push(key);
    }
    a.save().map_err(err)?;
    serde_json::to_value(&a).map_err(err)
}

/// Opens the login window for a network (the `inbox login` helper) and
/// reports how it ended as a `login-finished` event.
#[tauri::command]
async fn connect(app: tauri::AppHandle, bridge: String) -> Res {
    // Waits for the person, so not on a thread the other commands need.
    tauri::async_runtime::spawn_blocking(move || log_in(app, bridge)).await.map_err(err)?
}

fn log_in(app: tauri::AppHandle, bridge: String) -> Res {
    static OPEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if !config::BRIDGES.iter().any(|(b, _)| *b == bridge) {
        return Err(format!("unknown network {bridge}"));
    }
    if !OPEN.lock().map_err(err)?.insert(bridge.clone()) {
        return Err("the login window is already open".into());
    }
    let run = || -> anyhow::Result<std::process::Output> {
        Ok(Command::new(config::data_dir().join("bin/inbox"))
            .args(["login", &bridge])
            .stdin(Stdio::null())
            .output()?)
    };
    let done = run();
    if let Ok(mut open) = OPEN.lock() {
        open.remove(&bridge);
    }
    let (ok, message) = match done {
        Ok(o) if o.status.success() => (true, String::from_utf8_lossy(&o.stdout).trim().to_string()),
        Ok(o) => {
            let log = String::from_utf8_lossy(&o.stderr);
            let last = log.lines().last().unwrap_or("the login did not finish");
            (false, last.trim_start_matches("inbox: ").to_string())
        }
        Err(e) => (false, e.to_string()),
    };
    let out = json!({ "network": bridge, "ok": ok, "message": message });
    let _ = app.emit("login-finished", &out);
    Ok(out)
}

struct Media {
    url: String,
    mime: String,
    name: String,
}

fn media_of(message_id: &str) -> anyhow::Result<Media> {
    let store = Store::open_read(&config::index_path())?;
    Ok(store.db.query_row(
        "SELECT media_url, coalesce(mimetype, ''), coalesce(file_name, '') FROM events
         WHERE event_id = ?1 AND media_url IS NOT NULL",
        [message_id],
        |r| Ok(Media { url: r.get(0)?, mime: r.get(1)?, name: r.get(2)? }),
    )?)
}

fn download(m: &Media) -> anyhow::Result<Vec<u8>> {
    let owner = Owner::load()?;
    Client::new(&owner.homeserver, &owner.access_token).download(&m.url)
}

/// What the window shows or plays inline: pictures and sounds. Everything
/// else is a file. app.js has the same list.
const INLINE: [&str; 14] = [
    "image/jpeg", "image/png", "image/gif", "image/webp", "image/heic",
    "audio/ogg", "audio/opus", "audio/mpeg", "audio/mp4", "audio/m4a", "audio/x-m4a", "audio/aac", "audio/wav",
    "audio/webm",
];

/// `media://localhost/picture/<mxc address>`: the small picture of a chat or
/// a person. An address always means the same picture, so they are kept.
fn picture(mxc: &str) -> tauri::http::Response<Vec<u8>> {
    static KEPT: Mutex<BTreeMap<String, (Vec<u8>, &'static str)>> = Mutex::new(BTreeMap::new());
    let kept = KEPT.lock().ok().and_then(|k| k.get(mxc).cloned());
    let found = kept.or_else(|| {
        let owner = Owner::load().ok()?;
        let (bytes, mime) = Client::new(&owner.homeserver, &owner.access_token).thumbnail(mxc, 96).ok()?;
        let mime = INLINE.into_iter().find(|t| t.starts_with("image/") && *t == mime)?;
        if let Ok(mut k) = KEPT.lock() {
            // About 20 MB.
            if k.len() >= 1000 {
                k.clear();
            }
            k.insert(mxc.to_string(), (bytes.clone(), mime));
        }
        Some((bytes, mime))
    });
    let reply = tauri::http::Response::builder();
    match found {
        Some((bytes, mime)) => reply
            .header("Content-Type", mime)
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "private, max-age=86400, immutable")
            .body(bytes),
        None => reply.status(404).body(Vec::new()),
    }
    .unwrap_or_default()
}

/// `media://localhost/<message id>`: a message's picture or sound, for
/// `<img>` and `<audio>`; `media://localhost/recording/<id>`: one that waits to
/// be sent. Players ask for a sound in ranges.
fn media(path: &str, range: Option<&str>) -> tauri::http::Response<Vec<u8>> {
    let id = percent_decode(path.trim_start_matches('/'));
    if let Some(mxc) = id.strip_prefix("picture/") {
        return picture(mxc);
    }
    if let Some(id) = id.strip_prefix("recording/") {
        let bytes = Recording::load(id).ok().and_then(|r| std::fs::read(r.file()).ok());
        return in_parts(bytes.map(|b| (b, "audio/wav")), range);
    }
    let found = media_of(&id).ok().and_then(|m| {
        // "audio/ogg; codecs=opus"
        let base = m.mime.split(';').next().unwrap_or("").trim();
        let mime = INLINE.into_iter().find(|t| *t == base)?;
        Some((download(&m).ok()?, mime))
    });
    in_parts(found, range)
}

fn in_parts(found: Option<(Vec<u8>, &str)>, range: Option<&str>) -> tauri::http::Response<Vec<u8>> {
    let reply = tauri::http::Response::builder();
    let Some((bytes, mime)) = found else { return reply.status(404).body(Vec::new()).unwrap_or_default() };
    let reply = reply
        .header("Content-Type", mime)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "private, max-age=86400")
        // The window reads a sound itself to draw its wave.
        .header("Access-Control-Allow-Origin", "tauri://localhost")
        .header("Accept-Ranges", "bytes");
    match range.map(|r| part(r, bytes.len())) {
        None => reply.body(bytes),
        Some(Some((from, to))) => reply
            .status(206)
            .header("Content-Range", format!("bytes {from}-{to}/{}", bytes.len()))
            .body(bytes[from..=to].to_vec()),
        Some(None) => reply.status(416).header("Content-Range", format!("bytes */{}", bytes.len())).body(Vec::new()),
    }
    .unwrap_or_default()
}

/// First and last byte of a `Range` header ("bytes=0-1", "bytes=500-",
/// "bytes=-500") in a file of `len` bytes; None if there is no such part.
fn part(range: &str, len: usize) -> Option<(usize, usize)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = len.checked_sub(1)?;
    let (from, to) = match (from.trim(), to.trim()) {
        ("", n) => (len.saturating_sub(n.parse().ok()?), last),
        (a, "") => (a.parse().ok()?, last),
        (a, b) => (a.parse().ok()?, b.parse::<usize>().ok()?.min(last)),
    };
    (from <= to).then_some((from, to))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten();
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Saves an attachment to Downloads and shows it in the Finder. It is never
/// opened from here.
#[tauri::command(async)]
fn save_attachment(message_id: String) -> Res {
    let m = media_of(&message_id).map_err(err)?;
    let bytes = download(&m).map_err(err)?;
    let dir = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Downloads");
    let path = save(&dir, &kinds::file_name(&m.name), &bytes).map_err(err)?;
    let _ = Command::new("/usr/bin/open").arg("-R").arg(&path).status();
    Ok(json!({ "saved": path }))
}

/// Writes a new file, replacing none. It is marked as downloaded, so macOS
/// checks it before anything in it can run.
fn save(dir: &Path, name: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut n = 1;
    let (path, mut file) = loop {
        let p = dir.join(if n == 1 { name.to_string() } else { format!("{stem} {n}{ext}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => break (p, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e.into()),
        }
    };
    // Mark first: what was sent is never there without the mark.
    let stamp = format!("0081;{:x};Corvy;", jiff::Timestamp::now().as_second());
    let marked = Command::new("/usr/bin/xattr").args(["-w", "com.apple.quarantine", &stamp]).arg(&path).status();
    if !marked.is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_file(&path);
        anyhow::bail!("the file could not be marked as downloaded, so it was not saved");
    }
    file.write_all(bytes)?;
    Ok(path)
}

/// Tells the window when the indexer has written something new.
fn watch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last = -1i64;
        loop {
            if let Ok(store) = Store::open_read(&config::index_path()) {
                loop {
                    let v: i64 = match store.db.query_row("PRAGMA data_version", [], |r| r.get(0)) {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                    if v != last {
                        if last >= 0 {
                            let _ = app.emit("index-changed", ());
                        }
                        last = v;
                    }
                    std::thread::sleep(Duration::from_millis(1000));
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// Tests: LOCAL_INBOX_SELFTEST=FILE writes what the real window shows, and
/// how long after the start it first showed it, to FILE and quits.
fn self_check(app: tauri::AppHandle) {
    let Some(file) = std::env::var_os("LOCAL_INBOX_SELFTEST") else { return };
    // Opens the first chat (or LOCAL_INBOX_OPEN) and its first picture, so
    // messages, pictures and sounds are checked too. Sounds play muted. Only counts come back,
    // never what a chat says. In a block, because it runs many times over.
    let open = json!(std::env::var("LOCAL_INBOX_OPEN").ok());
    let js = "{ if (!document.querySelector('.msg')) { const c = OPEN; c ? openChat(c) : document.querySelector('.row .main')?.click(); } \
              for (const a of document.querySelectorAll('audio')) if (a.paused && !a.currentTime) { a.muted = true; a.play().catch(() => {}); } \
              document.querySelector('.small[aria-pressed=false]')?.click(); \
              if (!viewer.box.open) document.querySelector('.enlarge')?.click(); \
              const large = viewer.box.querySelector('img'); \
              JSON.stringify({ messages: document.querySelectorAll('.msg').length, \
              large: { picture: [large.offsetWidth, large.offsetHeight], room: [large.parentElement.clientWidth, large.parentElement.clientHeight] }, \
              texts: document.querySelectorAll('.read').length, \
              pictures: [...document.querySelectorAll('img.pic')].map((i) => i.naturalWidth), \
              sounds: [...document.querySelectorAll('audio')].map((a) => ({ seconds: Math.round(a.duration), played: a.currentTime > 0, error: a.error?.code })), \
              waves: [...document.querySelectorAll('.sound audio')].map((a) => wave(a.getAttribute('src')).bars?.length), \
              originals: document.querySelectorAll('.small[aria-pressed=true]').length, \
              files: document.querySelectorAll('.file').length, views: document.querySelectorAll('#spaces button').length, \
              networks: (state.status?.networks || []).map((n) => n.network + ' ' + n.chats), ended: document.querySelectorAll('#ended .notice').length, \
              faces: ((all) => ({ rows: all.filter((i) => i.closest('.row')).length, shown: all.filter((i) => i.naturalWidth).length, chat: all.filter((i) => i.closest('#chat') && i.naturalWidth).length }))([...document.querySelectorAll('.avatar img')]), \
              groups: [...document.querySelectorAll('.group')].map((g) => g.innerText.replace(/\\s+/g, ' ')), column: [document.querySelector('.side').offsetWidth, document.getElementById('sidebar').getBoundingClientRect().top], buttons: document.querySelectorAll('#acts button').length, menu: menuBar.ready ? Object.keys(inMenu).length : 0, \
              rows: document.querySelectorAll('.row').length, errors: document.querySelectorAll('.error').length, list: document.getElementById('chats').innerText.length, \
              foot: document.getElementById('foot').innerText, styled: getComputedStyle(document.querySelector('.app')).display, \
              size: [innerWidth, innerHeight], visible: document.visibilityState, voice: window.tape }) }"
        .replace("OPEN", &open.to_string());
    // On a copy of the index it may also change something: it snoozes a chat,
    // settles another and takes that back; then it corrects the first chat in
    // the review and confirms the rest.
    let js = if std::env::var_os("LOCAL_INBOX_DATA").is_some() {
        format!(
            "{{ const b = (s, t) => [...document.querySelectorAll(s)].find((x) => x.textContent.startsWith(t)); \
             const ids = [...document.querySelectorAll('.row[data-state=active]')].map((r) => r.dataset.id); \
             if (!window.tried) {{ if (ids.length > 1) {{ window.tried = 1; \
               put([ids[0]], {{ do: 'snooze', until: FOREVER }}).then(() => put([ids[1]], {{ do: 'settle' }})).then(() => undo.run()).then(() => {{ window.tried = 2; }}); }} }} \
             else if (window.tried === 1) ; \
             else if (!document.querySelector('.checkhead')) b('#review button', 'Check sorting')?.click(); \
             else if (!document.querySelector('.decided')) document.querySelector('.row.check button[aria-pressed=false]')?.click(); \
             else document.querySelector('.checkhead .btn')?.click(); }} {js}"
        )
    } else {
        js
    };
    // With a sound file for a microphone, it records two seconds of it, has them
    // written down, plays them muted and discards them.
    let js = if std::env::var_os("LOCAL_INBOX_MICROPHONE").is_some() {
        "window.tape ??= {}; if ($('reply') && !tape.began) { tape.began = 1; record(false).then(() => setTimeout(stopTake, 2000)); } \
         { const t = takeOf(state.chat), a = t?.player?.audio; if (a && !a.currentTime) { a.muted = true; a.play().catch(() => {}); } \
         if (t) Object.assign(tape, { stage: t.stage, why: t.why, seconds: t.seconds, levels: new Set(t.levels).size, words: t.text === 'ready' ? $('reply').value.split(/\\s+/).length : 0, \
           played: !!a?.currentTime, wave: t.player?.querySelector('.wave path').getAttribute('d')?.length }); \
         if (t?.text === 'ready' && tape.played && tape.wave > 1000) { $('reply').value = ''; discard(t); } } "
            .to_string()
            + &js
    } else {
        js
    };
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut shown = json!({});
        let mut last = Value::Null;
        while start.elapsed() < Duration::from_secs(8) {
            let (tx, rx) = std::sync::mpsc::channel();
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval_with_callback(js.as_str(), move |r| {
                    let _ = tx.send(r);
                });
            }
            // The answer is a JSON string that holds JSON.
            let page: Value = rx
                .recv_timeout(Duration::from_secs(2))
                .ok()
                .and_then(|r| serde_json::from_str::<String>(&r).ok())
                .and_then(|r| serde_json::from_str(&r).ok())
                .unwrap_or_default();
            let ms = start.elapsed().as_millis() as u64;
            for (what, there) in [
                ("views", page["views"].as_u64() > Some(0)),
                ("list", page["list"].as_u64() > Some(0)),
                ("networks", page["networks"].as_array().is_some_and(|n| !n.is_empty())),
            ] {
                if there && shown[what].is_null() {
                    shown[what] = json!(ms);
                }
            }
            last = page;
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::write(&file, json!({ "ms_until_shown": shown, "page": last }).to_string());
        app.exit(0);
    });
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_chats,
            read_chat,
            search,
            set_workspace,
            chat,
            put,
            put_back,
            heard,
            set_fix,
            set_ask_claude,
            confirm_workspaces,
            status,
            accounts,
            send,
            record_start,
            record_stop,
            record_drop,
            record_keep,
            recordings,
            recording_text,
            tidy_words,
            send_voice,
            send_voice_text,
            open_help,
            mark_read,
            set_agent_access,
            connect,
            save_attachment
        ])
        .register_asynchronous_uri_scheme_protocol("media", |_ctx, req, responder| {
            let path = req.uri().path().to_string();
            let range = req.headers().get("Range").and_then(|r| r.to_str().ok()).map(str::to_string);
            std::thread::spawn(move || responder.respond(media(&path, range.as_deref())));
        })
        .setup(|app| {
            // Brings an index from an older version up to date.
            if config::index_path().exists() {
                let _ = Store::open(&config::index_path());
            }
            watch(app.handle().clone());
            if let Some(w) = app.get_webview_window("main") {
                // Tests (backstage) put the window on a hidden display before
                // it is ever shown: LOCAL_INBOX_WINDOW_AT=x,y.
                let at = std::env::var("LOCAL_INBOX_WINDOW_AT").ok().and_then(|v| {
                    let (x, y) = v.split_once(',')?;
                    Some((x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?))
                });
                if let Some((x, y)) = at {
                    let _ = w.set_position(tauri::LogicalPosition::new(x, y));
                    let _ = w.show();
                } else {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            #[cfg(target_os = "macos")]
            after_full_screen(app.handle().clone());
            self_check(app.handle().clone());
            Ok(())
        })
        // As in other Mac apps, closing the window leaves the app running, and a
        // click in the Dock brings the window back.
        .on_window_event(|w, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                put_away(w);
                // Nothing listens while no window shows it. The recording stays.
                if let Some(id) = recorder::now() {
                    recorder::stop();
                    let _ = w.emit("recording", json!({ "id": id, "ended": true }));
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("the inbox window failed to start")
        .run(|app, event| {
            match event {
                tauri::RunEvent::Reopen { has_visible_windows: false, .. } => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                // Completes the file; the next start offers it again.
                tauri::RunEvent::Exit => recorder::stop(),
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn a_saved_file_is_marked_as_downloaded_and_replaces_none() {
        let dir = std::env::temp_dir().join(format!("corvy-saved-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (n, name) in ["Plan.pdf", "Plan 2.pdf", "Plan 3.pdf"].into_iter().enumerate() {
            let path = save(&dir, "Plan.pdf", &[n as u8]).unwrap();
            assert_eq!(path, dir.join(name));
            assert_eq!(std::fs::read(&path).unwrap(), [n as u8]);
            let mark = Command::new("/usr/bin/xattr").args(["-p", "com.apple.quarantine"]).arg(&path).output().unwrap();
            assert!(String::from_utf8_lossy(&mark.stdout).starts_with("0081;"), "{mark:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn players_get_the_part_they_ask_for() {
        assert_eq!(part("bytes=0-1", 10), Some((0, 1)));
        assert_eq!(part("bytes=4-", 10), Some((4, 9)));
        assert_eq!(part("bytes=-3", 10), Some((7, 9)));
        assert_eq!(part("bytes=5-99", 10), Some((5, 9)));
        for no in ["bytes=10-", "bytes=6-5", "bytes=a-b", "lines=0-1"] {
            assert_eq!(part(no, 10), None, "{no}");
        }
        assert_eq!(part("bytes=0-", 0), None);
    }

    /// Every range there is of short files, and the largest numbers: what comes
    /// out is always inside the file.
    #[test]
    fn no_range_leaves_the_file() {
        let numbers: Vec<String> = (0..12).chain([usize::MAX - 1, usize::MAX]).map(|n| n.to_string()).chain(["".into()]).collect();
        for len in 0..10 {
            let bytes = vec![0u8; len];
            for (from, to) in numbers.iter().flat_map(|a| numbers.iter().map(move |b| (a, b))) {
                if let Some((a, b)) = part(&format!("bytes={from}-{to}"), len) {
                    assert!(!bytes[a..=b].is_empty(), "{from}-{to} of {len}");
                }
            }
        }
    }

    #[test]
    fn message_ids_survive_the_address() {
        assert_eq!(percent_decode("%24abc%3Ax"), "$abc:x");
        assert_eq!(percent_decode("100%"), "100%");
        for odd in ["%", "%é", "%+1", "a%2", "%%41", "📎%"] {
            assert_eq!(percent_decode(&inbox::matrix::encode(odd)), odd);
            percent_decode(odd);
        }
    }
}
