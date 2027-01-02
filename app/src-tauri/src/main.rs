//! The inbox window. It reads the same index as the MCP server and, unlike
//! the MCP server, may send: replies and read markers go to the local Matrix
//! server as the owner, and the bridges pass them on.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{Emitter, Manager};

mod settings;
mod updates;
mod person;
mod viewing;

use inbox::config::{self, AgentAccess, Owner};
use inbox::kinds;
use inbox::matrix::Client;
use inbox::query::{ChatFilter, Reader, SearchFilter};
use inbox::polls::Voting;
use inbox::react::Reacting;
use inbox::setup;
use inbox::store::{Before, Label, Put, Store};

mod attach;
mod drafts;
mod locked;
mod outbox;
mod programs;
mod recorder;
mod typing;
mod voice;

// Commands are `async` so they run off the main thread: a slow bridge or a
// busy disk must not freeze the window.
type Res = Result<Value, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The window goes away, or its page does: nothing listens, and the locked chats are shut.
fn out_of_sight(app: &tauri::AppHandle) {
    voice::out_of_sight();
    locked::shut(app);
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
            std::thread::spawn(move || {
                out_of_sight(&app);
                app.get_webview_window("main").map(|w| w.hide())
            });
        }
    });
    let name = NSString::from_str("NSWindowDidExitFullScreenNotification");
    // The centre keeps the observer for as long as the app runs.
    unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(&name), None, None, &ended) };
}

fn with_reader<T>(f: impl FnOnce(&Reader) -> anyhow::Result<T>) -> Result<T, String> {
    let owner = Owner::load().map_err(err)?;
    let store = locked::index().map_err(err)?;
    let r = Reader { store: &store, owner: owner.user_id, blocked: Default::default(), pictures: true };
    f(&r).map_err(err)
}

/// What the filter lets through; `workspace` is the id of a space.
fn filter(view: &str, network: Option<String>, workspace: Option<String>) -> ChatFilter {
    let mut f = ChatFilter { limit: 5000, network, workspace, ..Default::default() };
    match view {
        "review" => f.to_review = true,
        "reply" => f.needs_reply = true,
        "unread" => f.unread_only = true,
        "locked" => f.locked = true,
        "official" => f.networks = ["elster", "ba", "gmail"].map(String::from).to_vec(),
        _ => {}
    }
    f
}

#[tauri::command(async)]
fn list_chats(view: String, network: Option<String>, query: Option<String>, workspace: Option<String>) -> Res {
    with_reader(|r| r.list_chats(&ChatFilter { query, ..filter(&view, network, workspace) }))
}

#[tauri::command(async)]
fn read_chat(chat_id: String, before: Option<i64>) -> Res {
    let chat = with_reader(|r| r.read_chat(&chat_id, 80, before, None, None))?;
    outbox::arrived(&chat_id, &chat["messages"]);
    Ok(chat)
}

/// Messages with these words, in the chats the filter lets through. While it
/// isn't on, also in those the user has left: the list doesn't have them.
#[tauri::command(async)]
fn search(query: String, view: String, network: Option<String>, workspace: Option<String>) -> Res {
    with_reader(|r| find(r, &query, &view, network, workspace))
}

fn find(r: &Reader, query: &str, view: &str, network: Option<String>, workspace: Option<String>) -> anyhow::Result<Value> {
    let on = view != "all" || network.is_some() || workspace.is_some();
    let within = on.then(|| filter(view, network, workspace));
    r.search(query, &SearchFilter { within: within.as_ref(), limit: 100, ..Default::default() })
}

/// The user puts a chat into a space; agents leave it there.
#[tauri::command(async)]
fn set_workspace(chat_id: String, workspace: String) -> Res {
    let label = Label { workspace, by_you: true, reason: None, sure: true, seen: None };
    let store = Store::open(&config::index_path()).map_err(err)?;
    store.set_workspace(&chat_id, &label).map_err(err)?;
    Ok(Value::Null)
}

/// Makes a space, renames it, deletes it (its chats are in Private then), or
/// takes that back. Making and renaming return it: its id follows its name.
#[tauri::command(async)]
fn add_space(name: String) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    serde_json::to_value(store.add_space(&name, true).map_err(err)?).map_err(err)
}

#[tauri::command(async)]
fn rename_space(id: String, name: String) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    serde_json::to_value(store.rename_space(&id, &name).map_err(err)?).map_err(err)
}

#[tauri::command(async)]
fn delete_space(id: String, on: bool) -> Res {
    use inbox::settings::{set, By, What};
    let store = Store::open(&config::index_path()).map_err(err)?;
    set(&store, &What::Space(id), !on, By::Window).map_err(err)?;
    Ok(Value::Null)
}

/// What is known about one chat, without its messages; `shut` if it was locked meanwhile.
#[tauri::command(async)]
fn chat(chat_id: String) -> Res {
    with_reader(|r| if r.hides(&chat_id, None)? { Ok(json!({ "shut": true })) } else { r.chat_info(&chat_id) })
}

/// What a group is about and who is in it (`Reader::group`).
#[tauri::command(async)]
fn group(chat_id: String) -> Res {
    with_reader(|r| r.group(&chat_id))
}

/// Who has read one of your messages in a group.
#[tauri::command(async)]
fn read_by(chat_id: String, message_id: String) -> Res {
    with_reader(|r| r.read_by(&chat_id, &message_id)).map(Value::from)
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
    let store = locked::index_of(&message_id).map_err(err)?;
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

/// The user agrees with how agents sorted these chats.
#[tauri::command(async)]
fn confirm_workspaces(chat_ids: Vec<String>) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    store.confirm_workspaces(&chat_ids).map_err(err)?;
    Ok(Value::Null)
}

#[tauri::command(async)]
fn status() -> Res {
    let mut s = with_reader(|r| r.stats(None))?;
    s["agent_access"] = serde_json::to_value(AgentAccess::load().ok()).map_err(err)?;
    // What a command let others see or deleted, until the user has answered.
    s["notices"] = json!(with_reader(inbox::settings::notices).unwrap_or_default());
    let on = config::Settings::load();
    s["maps"] = json!(on.maps);
    s["records_voice"] = json!(on.record_voice);
    s["locked"] = with_reader(|r| r.locked())?;
    Ok(s)
}

/// Which networks are connected. On its own, because it asks the bridges and
/// may take seconds while they start.
#[tauri::command(async)]
fn accounts() -> Res {
    Ok(inbox::accounts(&Owner::load().map_err(err)?))
}

/// Gives a message an emoji as the user, or takes it back. Returns who has
/// reacted to it now.
#[tauri::command(async)]
fn react(chat_id: String, message_id: String, emoji: String, on: bool) -> Res {
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let store = Store::open(&config::index_path()).map_err(err)?;
    let r = Reacting { store: &store, client: &client, owner: &owner.user_id, ready: &|network| inbox::can_send(network, &owner) };
    if on { r.react(&chat_id, &message_id, &emoji) } else { r.take_back(&chat_id, &message_id, &emoji) }.map_err(err)?;
    with_reader(|r| r.reactions_to(&chat_id, &message_id))
}

/// Takes a message of the user's out of the chat that its network refused.
#[tauri::command(async)]
fn take_out(chat_id: String, message_id: String) -> Result<(), String> {
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let store = Store::open(&config::index_path()).map_err(err)?;
    inbox::marks::take_out(&store, &client, &owner.user_id, &chat_id, &message_id).map_err(err)
}

/// The user chooses these answers in a poll, or none. Returns how it stands now.
#[tauri::command(async)]
fn vote(chat_id: String, message_id: String, answers: Vec<String>) -> Res {
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let store = Store::open(&config::index_path()).map_err(err)?;
    let v = Voting { store: &store, client: &client, owner: &owner.user_id, ready: &|network| inbox::can_send(network, &owner) };
    v.vote(&chat_id, &message_id, &answers).map_err(err)?;
    with_reader(|r| r.poll_in(&chat_id, &message_id))
}

/// The reactions, votes and ticks in a chat that is scrolled up, and what wasn't sent.
#[tauri::command(async)]
fn reactions(chat_id: String, after: i64, said: i64) -> Res {
    with_reader(|r| r.reactions_since(&chat_id, after, said))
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

/// Has the map around a place loaded, unless the user turned maps off. The service
/// is asked for the whole area, never for the place (inbox::map).
#[tauri::command]
async fn load_map(lat: f64, long: f64) -> Res {
    // Waits for the service, so not on a thread the other commands need.
    let on = tauri::async_runtime::spawn_blocking(move || inbox::map::load(lat, long)).await.map_err(err)?.map_err(err)?;
    Ok(json!({ "on": on }))
}

/// Shows under which licence the map's data is free to use. Whose it is has to
/// be said with a way there.
#[tauri::command(async)]
fn open_licence() -> Res {
    open(&["https://www.openstreetmap.org/copyright"], "The page could not be opened")
}

/// Shows the place of a message in the Maps app. The window only says which
/// message; where that is, the index knows.
#[tauri::command(async)]
fn open_place(message_id: String) -> Res {
    locked::index_of(&message_id).map_err(err)?;
    let place = with_reader(|r| r.place(&message_id))?;
    let (Some(lat), Some(long)) = (place["at"][0].as_f64(), place["at"][1].as_f64()) else { return Err("this place has no coordinates".into()) };
    let name = inbox::matrix::encode(place["name"].as_str().unwrap_or("Location"));
    // By its name: another app may have taken `maps:`.
    open(&["-b", "com.apple.Maps", &format!("maps://?ll={lat},{long}&q={name}")], "Maps could not be opened")
}

/// Opens a link that stands in a message: in the browser, or in the mail app. The window
/// has looked at it (links.js), but a stranger wrote it, so it is looked at again here.
#[tauri::command(async)]
fn open_link(address: String) -> Res {
    let trouble = "link-not-opened";
    // `-u`: as an address, also if there is a file of that name.
    open(&["-u", &link(&address).ok_or(trouble)?], trouble)
}

/// The address as it is opened, if it is one for the browser or the mail app: http and https
/// whose server is the one that stands there, without a name to log in with, or nothing but
/// an e-mail address.
fn link(address: &str) -> Option<String> {
    // The window writes it out with %20 and xn--, so there is nothing else in it. Its text may
    // have 4,096 characters, each at most nine long then.
    if address.len() > 9 * 4096 || !address.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    if let Some((name, host)) = address.strip_prefix("mailto:").and_then(|a| a.split_once('@')) {
        let plain = |s: &str, more: &str| s.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
        return (plain(name, "._+'-") && plain(host, ".-") && host.contains('.')).then(|| address.to_string());
    }
    let url = tauri::Url::parse(address).ok()?;
    let (host, says) = (url.host_str()?, address.split_once("://")?.1);
    let opens = matches!(url.scheme(), "http" | "https") && url.username().is_empty() && url.password().is_none() && host.contains('.') && says.starts_with(host);
    opens.then(|| url.into())
}

/// The window shows its own pages and never goes anywhere else, whatever a link, something
/// dropped on it or a menu of the system would have it do.
fn stays(url: &tauri::Url) -> bool {
    url.scheme() == "tauri" || url.as_str() == "about:blank"
}

fn open(what: &[&str], trouble: &str) -> Res {
    // A test puts nothing in front of the user.
    let quiet: &[&str] = if std::env::var_os("LOCAL_INBOX_SELFTEST").is_some() { &["-g", "-j"] } else { &[] };
    let done = Command::new("/usr/bin/open").args(quiet).args(what).status().map_err(err)?;
    if done.success() { Ok(Value::Null) } else { Err(trouble.into()) }
}

/// Shares (or stops sharing) a chat or a whole network with agents.
#[tauri::command(async)]
fn set_agent_access(chat_id: Option<String>, network: Option<String>, allowed: bool) -> Res {
    use inbox::settings::{set, By, What};
    let what = chat_id.map(What::Chat).or(network.map(What::Network)).ok_or("chat_id or network")?;
    let store = Store::open(&config::index_path()).map_err(err)?;
    set(&store, &what, allowed, By::Window).map_err(|e| format!("{e:#}"))?;
    serde_json::to_value(AgentAccess::load().map_err(|e| format!("{e:#}"))?).map_err(err)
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
    if !config::BRIDGES.contains(&bridge.as_str()) {
        return Err(format!("unknown network {bridge}"));
    }
    if !OPEN.lock().map_err(err)?.insert(bridge.clone()) {
        return Err("connect-open".into());
    }
    let run = || -> anyhow::Result<std::process::Output> {
        Ok(Command::new(config::programs_dir().join("inbox"))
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
    // The user closed the window, or the one with the code: they know.
    let closed = !ok && (message.contains("login window closed") || message.contains("Broken pipe"));
    let out = json!({ "network": bridge, "ok": ok, "message": message, "closed": closed });
    let _ = app.emit("login-finished", &out);
    Ok(out)
}

/// Whether Corvy is set up on this Mac, for the first screen (setup.js).
#[tauri::command(async)]
fn setup_state() -> Res {
    serde_json::to_value(setup::state()).map_err(err)
}

/// Sets it up. Tells the window each step as `setup-step`.
#[tauri::command]
async fn set_up(app: tauri::AppHandle) -> Res {
    let work = move || {
        setup::run(&[], &|step| {
            let _ = app.emit("setup-step", step);
        })
    };
    match tauri::async_runtime::spawn_blocking(work).await.map_err(err)? {
        Ok(()) => Ok(json!({ "ok": true })),
        Err(e) => {
            Ok(json!({ "ok": false, "message": format!("{e:#}"), "not_allowed": e.is::<setup::NotAllowed>() }))
        }
    }
}

/// What went wrong with the services when the app was opened. Said once as
/// `services-trouble`, and kept here in case the window wasn't there yet.
#[derive(Default)]
struct Trouble(Mutex<Option<String>>);

#[tauri::command(async)]
fn services_trouble(app: tauri::AppHandle) -> Res {
    Ok(json!(app.state::<Trouble>().0.lock().map_err(err)?.take()))
}

/// What was behind something the window has said.
#[tauri::command(async)]
fn note_down(what: String) -> Res {
    inbox::says::note_down(&config::logs_dir().join("window.log"), &what).map_err(err)?;
    Ok(Value::Null)
}

#[tauri::command(async)]
fn open_login_items() -> Res {
    let pane = "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";
    Command::new("/usr/bin/open").arg(pane).status().map_err(err)?;
    Ok(Value::Null)
}

/// Opened from the disk image: moves to the Applications folder and goes on there.
#[tauri::command]
async fn move_app(app: tauri::AppHandle) -> Res {
    tauri::async_runtime::spawn_blocking(setup::move_app).await.map_err(err)?.map_err(|e| format!("{e:#}"))?;
    app.exit(0);
    Ok(Value::Null)
}

/// Logs out, stops the services and moves everything to the Trash. The window
/// has asked before. Gives back the networks that still list this Mac.
#[tauri::command]
async fn uninstall() -> Res {
    let still_in = tauri::async_runtime::spawn_blocking(setup::uninstall).await.map_err(err)?;
    Ok(json!(still_in.map_err(|e| format!("{e:#}"))?))
}

#[tauri::command(async)]
fn show_app_and_quit(app: tauri::AppHandle) -> Res {
    if let Some(bundle) = config::app_bundle() {
        Command::new("/usr/bin/open").arg("-R").arg(bundle).status().map_err(err)?;
    }
    app.exit(0);
    Ok(Value::Null)
}

struct Media {
    url: String,
    mime: String,
    name: String,
}

fn media_of(message_id: &str) -> anyhow::Result<Media> {
    Ok(locked::index_of(message_id)?.db.query_row(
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

/// The picture that came along with a link (inbox::links). Its first bytes say what it is,
/// not who sent it.
fn link_picture(message: &str) -> Option<(Arc<Vec<u8>>, &'static str)> {
    let url = locked::index_of(message).ok()?.link_picture(message).ok()??;
    let owner = Owner::load().ok()?;
    let bytes = Client::new(&owner.homeserver, &owner.access_token).download_up_to(&url, 5 << 20).ok()?;
    let is = inbox::kinds::mime(&bytes, "");
    let mime = INLINE.into_iter().find(|t| t.starts_with("image/") && *t == is)?;
    Some((Arc::new(bytes), mime))
}

/// What the window shows or plays inline: pictures, sounds and videos.
/// Everything else is a file. app.js has the same list.
const INLINE: [&str; 22] = [
    "image/jpeg", "image/png", "image/gif", "image/webp", "image/heic", "image/avif", "image/bmp", "image/tiff",
    "audio/ogg", "audio/opus", "audio/mpeg", "audio/mp4", "audio/m4a", "audio/x-m4a", "audio/aac", "audio/wav",
    "audio/webm", "audio/flac",
    "video/mp4", "video/quicktime", "video/webm", "video/3gpp",
];

type Played = Arc<OnceLock<Option<Arc<Vec<u8>>>>>;
/// How much of what was played last stays in memory.
const PLAYED: usize = 64 << 20;

/// The file of a sound or a video. A player asks for it in many parts, several
/// at the same time, and the server only has it as a whole: so it is fetched
/// once, and the last ones stay for a while.
fn played(m: &Media) -> Option<Arc<Vec<u8>>> {
    static KEPT: Mutex<Vec<(String, Played)>> = Mutex::new(Vec::new());
    let file = {
        let mut kept = KEPT.lock().ok()?;
        let known = kept.iter().position(|(url, _)| *url == m.url).map(|i| kept.remove(i).1);
        let file = known.unwrap_or_default();
        kept.push((m.url.clone(), file.clone()));
        file
    };
    let bytes = file.get_or_init(|| download(m).ok().map(Arc::new)).clone();
    if let Ok(mut kept) = KEPT.lock() {
        keep(&mut kept, PLAYED);
    }
    bytes
}

/// Forgets what couldn't be fetched, and the oldest beyond `most` bytes. The
/// newest always stays, however large.
fn keep(kept: &mut Vec<(String, Played)>, most: usize) {
    let mut sum = 0;
    let mut newest = true;
    kept.reverse();
    kept.retain(|(_, file)| match file.get() {
        None => true, // on its way
        Some(None) => false,
        Some(Some(bytes)) => {
            sum += bytes.len();
            std::mem::take(&mut newest) || sum <= most
        }
    });
    kept.reverse();
}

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

/// `media://localhost/<message id>`: a message's picture, sound or video, for
/// `<img>`, `<audio>` and `<video>`. Players ask for ranges. `still/<message id>`
/// is the first picture of a video, once `keep_still` has it, `link/<message id>` the
/// one of the page a link leads to.
fn media(path: &str, range: Option<&str>) -> tauri::http::Response<Vec<u8>> {
    let id = percent_decode(path.trim_start_matches('/'));
    let mut answer = what_lies_at(&id, range);
    // The page would have it still, after the folder has shut.
    if answer.status().is_success() && locked::is_secret(id.split_once('/').map_or(&id, |(_, message)| message)) {
        answer.headers_mut().insert("Cache-Control", tauri::http::HeaderValue::from_static("no-store"));
    }
    answer
}

fn what_lies_at(id: &str, range: Option<&str>) -> tauri::http::Response<Vec<u8>> {
    if let Some(mxc) = id.strip_prefix("picture/") {
        return picture(mxc);
    }
    if let Some(id) = id.strip_prefix("link/") {
        return shown(link_picture(id), None, "private, max-age=86400");
    }
    if let Some(tile) = id.strip_prefix("map/") {
        let reply = tauri::http::Response::builder().header("Access-Control-Allow-Origin", "tauri://localhost");
        return match inbox::map::Tile::parse(tile).and_then(inbox::map::tile) {
            Some(bytes) => reply
                .header("Content-Type", "application/octet-stream")
                .header("X-Content-Type-Options", "nosniff")
                // Gone when maps are turned off.
                .header("Cache-Control", "no-store")
                .body(bytes),
            None => reply.status(404).body(Vec::new()),
        }
        .unwrap_or_default();
    }
    // A file that waits in the field of a locked chat.
    if id.strip_prefix("attached/").and_then(attach::chat_of).is_some_and(|chat| locked::shut_among([chat.as_str()].into_iter()).map_or(true, |shut| !shut.is_empty())) {
        return shown(None, None, "no-store");
    }
    if let Some(sound) = id.strip_prefix("attached/").and_then(|id| attach::sound(id.trim_end_matches("/large"))) {
        return recording(&sound, range).unwrap_or_else(|| tauri::http::Response::builder().status(404).body(Vec::new()).unwrap_or_default());
    }
    if let Some(id) = id.strip_prefix("attached/") {
        return shown(attach::picture(id).map(|(bytes, mime)| (Arc::new(bytes), mime)), range, "no-store");
    }
    if let Some(id) = id.strip_prefix("still/") {
        let still = locked::index_of(id).and_then(|s| s.still(id)).ok().flatten();
        return shown(still.map(|jpeg| (Arc::new(jpeg), "image/jpeg")), None, "private, max-age=86400");
    }
    let found = media_of(id).ok().and_then(|m| {
        // "audio/ogg; codecs=opus"
        let base = m.mime.split(';').next().unwrap_or("").trim();
        let mime = INLINE.into_iter().find(|t| *t == base)?;
        let bytes = if mime.starts_with("image/") { Arc::new(download(&m).ok()?) } else { played(&m)? };
        Some((bytes, mime))
    });
    shown(found, range, "private, max-age=86400")
}

/// What every answer with a picture, sound or video begins with.
fn playable(mime: &str, keep: &str) -> tauri::http::response::Builder {
    tauri::http::Response::builder()
        .header("Content-Type", mime)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", keep)
        // The window reads a sound itself to draw its wave.
        .header("Access-Control-Allow-Origin", "tauri://localhost")
        .header("Accept-Ranges", "bytes")
}

/// The answer with a picture, sound or video, or with the part that was asked for.
fn shown(found: Option<(Arc<Vec<u8>>, &'static str)>, range: Option<&str>, keep: &str) -> tauri::http::Response<Vec<u8>> {
    let Some((bytes, mime)) = found else { return tauri::http::Response::builder().status(404).body(Vec::new()).unwrap_or_default() };
    let reply = playable(mime, keep);
    match range.map(|r| part(r, bytes.len())) {
        None => reply.body(Arc::unwrap_or_clone(bytes)),
        Some(Some((from, to))) => reply
            .status(206)
            .header("Content-Range", format!("bytes {from}-{to}/{}", bytes.len()))
            .body(bytes[from..=to].to_vec()),
        Some(None) => reply.status(416).header("Content-Range", format!("bytes */{}", bytes.len())).body(Vec::new()),
    }
    .unwrap_or_default()
}

/// A recording that waits to be sent, as the player asks for it. An hour of it is
/// large, so only that part is read.
fn recording(sound: &Path, range: Option<&str>) -> Option<tauri::http::Response<Vec<u8>>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(sound).ok()?;
    let size = file.metadata().ok()?.len() as usize;
    let asked = range.and_then(|r| part(r, size));
    let (from, to) = asked.unwrap_or((0, size.checked_sub(1)?));
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(from as u64)).ok()?;
    file.take((to - from + 1) as u64).read_to_end(&mut bytes).ok()?;
    let reply = playable("audio/wav", "no-store");
    let reply = if asked.is_some() { reply.status(206).header("Content-Range", format!("bytes {from}-{to}/{size}")) } else { reply };
    reply.body(bytes).ok()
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

/// Keeps the first picture of a video, which the window has drawn.
#[tauri::command(async)]
fn keep_still(message_id: String, picture: Vec<u8>, ms: Option<i64>) -> Res {
    if !picture.starts_with(&[0xff, 0xd8]) || picture.len() > 2 << 20 {
        return Err("not a small JPEG".into());
    }
    Store::open(&config::index_path()).and_then(|s| s.keep_still(&message_id, &picture, ms)).map_err(err)?;
    Ok(Value::Null)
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
    std::thread::spawn(move || loop {
        let _ = inbox::watch::each_change(&config::index_path(), || app.emit("index-changed", ()).is_ok());
        std::thread::sleep(Duration::from_secs(5)); // there is none yet
    });
}

/// Tests: as with every key, which nobody presses here. It ends what one ⌘Z takes back.
fn an_event_goes_by() {
    #[cfg(target_os = "macos")]
    if let Some(main) = objc2::MainThreadMarker::new() {
        use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
        let zero = objc2_foundation::NSPoint::ZERO;
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined, zero, NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0,
        );
        event.into_iter().for_each(|e| NSApplication::sharedApplication(main).postEvent_atStart(&e, false));
    }
}

/// Tests: LOCAL_INBOX_SELFTEST=FILE writes what the real window shows, how long
/// after the start it first showed it, and how long a message takes from ↩ to the
/// chat, to FILE and quits. Nothing is sent: outbox::tested.
fn self_check(app: tauri::AppHandle) {
    let Some(file) = std::env::var_os("LOCAL_INBOX_SELFTEST") else { return };
    // Opens the first chat (or LOCAL_INBOX_OPEN; `settings` opens those) and its first picture, so
    // messages, pictures, sounds and a video are checked too. They play muted. Only counts come back,
    // never what a chat says. In a block, because it runs many times over.
    let open = json!(std::env::var("LOCAL_INBOX_OPEN").ok());
    let opened = "{ if (OPEN === 'settings') { if (!settingsPage.isOpen()) settingsPage.open(); } \
              else if (!document.querySelector('.msg')) { const c = OPEN; c ? openChat(c) : document.querySelector('.row .main')?.click(); } }"
        .replace("OPEN", &open.to_string());
    // First ↩ in that chat, some times over: how long until the message is drawn
    // (tests/press.js, as in the merge gate). Everything else waits for that.
    let first = format!(
        "{opened} JSON.stringify({{ messages: document.querySelectorAll('.msg').length, list: document.getElementById('chats').innerText.length, \
         networks: (state.status?.networks || []).map((n) => n.network), press: window.pressed_ ?? null, \
         so_far: window.pressing && {{ drawn: pressing.so_far, visible: document.visibilityState }} }})"
    );
    let press = concat!(
        include_str!("../../tests/press.js"),
        "pressing.run().catch((e) => ({ ok: false, error: String(e) })).then((r) => { window.pressed_ = r; }); 0"
    );
    // And whether the window stays where it is when it is told to go to another page (one it
    // makes itself, so without the network), and the app opens no file for it: if it went, `linked` would be gone.
    let js = "{ const linked = window.linked ||= { asked: 0 }; \
              if (!linked.asked++) { location.href = URL.createObjectURL(new Blob(['gone'], { type: 'text/html' })); invoke('open_link', { address: 'file:///etc/hosts' }).then(() => { linked.refused = false; }, () => { linked.refused = true; }); } \
              if (!window.voice?.plays) for (const a of document.querySelectorAll('.msg audio')) if (a.paused && !a.currentTime) { a.muted = true; a.play().catch(() => {}); } \
              const said = !document.querySelector('.written.over') && document.querySelector('.said .textsign'); \
              if (said) { said.scrollIntoView({ block: 'center' }); said.click(); } \
              const film0 = () => { const f = document.querySelector('.film'); if (!f || window.filmTried) return window.filmTried; \
                const v = window.filmTried = el('video', { src: mediaUrl(toRead.get(f)) }); v.muted = true; \
                v.addEventListener('loadedmetadata', () => { v.currentTime = v.duration * 0.6; }); v.addEventListener('seeked', () => { v.wound = true; v.play(); }, { once: true }); return v; }; \
              const unread = [...document.querySelectorAll('.film:not(.blank)')].find((f) => !f.querySelector('canvas, .still')); \
              if (unread) unread.scrollIntoView({ block: 'center' }); \
              const click = window.filmClick ||= {}, one = document.querySelector(':is(.enlarge, .tile):has(.film)'); \
              if (one && !unread && window.filmTried?.currentTime > 0 && !click.done && !viewer.box?.open) { click.done = true; window.filmTried.pause(); one.click(); const v = viewer.box?.querySelector('.on video'); \
                const from = performance.now(), look = () => { const ms = Math.round(performance.now() - from); \
                  if (v.currentTime > 0 || ms > 4000) { click.plays = v.currentTime > 0 && ms; viewer.close(); } else setTimeout(look, 20); }; \
                if (v) { v.muted = true; look(); } } \
              if (!viewer.box?.open && (!one || click.plays != null)) document.querySelector('.enlarge:has(.pic)')?.click(); \
              const large = viewer.box?.querySelector('.on img'); \
              JSON.stringify({ messages: document.querySelectorAll('.msg').length, \
              large: large && { picture: [large.offsetWidth, large.offsetHeight], room: [large.parentElement.clientWidth, large.parentElement.clientHeight], which: viewer.box.innerText.match(/\\d+ of \\d+/)?.[0] }, \
              texts: document.querySelectorAll('.textsign').length, \
              pictures: [...document.querySelectorAll('img.pic')].map((i) => i.naturalWidth), \
              albums: [...document.querySelectorAll('.album')].map((a) => a.querySelectorAll('.tile').length + (a.querySelector('.rest')?.textContent || '')), \
              films: [...document.querySelectorAll('.film')].map((f) => { const p = f.querySelector('canvas, .still'); return p ? contrast(p) : 0; }), film_click: click.plays, \
              film: ((v) => v && ({ seconds: Math.round(v.duration), at: Math.round(v.currentTime), wound: v.wound, ready: v.readyState, net: v.networkState, error: v.error?.code }))(film0()), \
              sounds: [...document.querySelectorAll('audio')].map((a) => ({ seconds: Math.round(a.duration), played: a.currentTime > 0, error: a.error?.code })), \
              waves: [...document.querySelectorAll('.sound audio')].map((a) => wave(a.getAttribute('src')).bars?.length), \
              originals: document.querySelectorAll('.said .textsign').length, cards: document.querySelectorAll('.written.over').length, \
              links: { ...linked, shown: document.querySelectorAll('a[data-opens]').length }, \
              files: document.querySelectorAll('.file').length, missing: document.querySelectorAll('.absent').length, contacts: document.querySelectorAll('.thing:has(.way)').length, \
              stickers: [...document.querySelectorAll('.sticks')].map((e) => e.naturalWidth || e.videoWidth), moving: [...document.querySelectorAll('.msg video')].map((v) => !v.paused && v.currentTime > 0), spaces: (state.status?.workspaces || []).map((s) => s.chats), chips: document.querySelectorAll('.chip').length, \
              networks: (state.status?.networks || []).map((n) => n.network + ' ' + n.chats), ended: document.querySelectorAll('#ended .notice').length, \
              faces: ((all) => ({ rows: all.filter((i) => i.closest('.row')).length, shown: all.filter((i) => i.naturalWidth).length, chat: all.filter((i) => i.closest('#chat') && i.naturalWidth).length }))([...document.querySelectorAll('.avatar img')]), \
              groups: [...document.querySelectorAll('.group')].map((g) => g.innerText.replace(/\\s+/g, ' ')), column: [document.querySelector('.side').offsetWidth, document.getElementById('sidebar').getBoundingClientRect().top], buttons: document.querySelectorAll('#chat header button').length, menu: menuBar.ready ? Object.keys(inMenu).length : 0, \
              rows: document.querySelectorAll('.row').length, errors: document.querySelectorAll('.error:not(:empty)').length, list: document.getElementById('chats').innerText.length, \
              foot: document.getElementById('loading').innerText, styled: getComputedStyle(document.querySelector('.app')).display, \
              settings: Object.fromEntries([...document.querySelectorAll('.srow')].map((r) => [r.dataset.id, r.querySelector('.switch')?.ariaChecked ?? r.querySelector('.btn')?.innerText])), \
              command: document.querySelector('.say')?.innerText, changed: document.querySelectorAll('.changed').length, told: document.querySelectorAll('.told').length, \
              start: document.getElementById('start')?.innerText, update: document.getElementById('update')?.innerText, \
              voice: window.voice, size: [innerWidth, innerHeight], visible: document.visibilityState, \
              maps: [...document.querySelectorAll('.map')].map((m) => m.classList.contains('there')) }) }";
    let js = format!("{opened} {js}");
    // On a copy of the index it may also change something: it snoozes a chat,
    // settles another and takes that back; then it corrects the first chat in
    // the review and confirms the rest.
    let js = if inbox::config::moved("LOCAL_INBOX_DATA").is_some() {
        format!(
            "{{ const b = (s, t) => [...document.querySelectorAll(s)].find((x) => x.textContent.startsWith(t)); \
             const ids = [...document.querySelectorAll('.row[data-state=active]')].map((r) => r.dataset.id); \
             if (!window.tried) {{ if (ids.length > 1) {{ window.tried = 1; \
               put([ids[0]], {{ do: 'snooze', until: FOREVER }}).then(() => put([ids[1]], {{ do: 'settle' }})).then(() => undo.run()).then(() => {{ window.tried = 2; }}); }} }} \
             else if (window.tried === 1) ; \
             else if (!document.querySelector('.checkhead')) b('#review button', 'Check sorting')?.click(); \
             else if (!document.querySelector('.decided')) (document.querySelector('.menu [aria-checked=false]') || document.querySelector('.row.check .where'))?.click(); \
             else document.querySelector('.checkhead .btn')?.click(); }} {js}"
        )
    } else {
        js
    };
    // With a sound file for a microphone, and on a copy: dictates two seconds of it, counts
    // the words that come into the field, and takes them back, which leaves what was written
    // before; the rest waits, for it clicks on other things. If voice messages are on and the
    // chat takes them, it records two seconds, plays them muted and throws them away.
    let dictates = std::env::var_os("LOCAL_INBOX_MICROPHONE").is_some() && inbox::config::moved("LOCAL_INBOX_DATA").is_some();
    let js = if dictates {
        format!(
            "{{ const v = window.voice ||= {{}}, card = document.querySelector('#files .voice'), wait = (ms) => new Promise((r) => setTimeout(r, ms)); \
             if (here() && !v.dictates) {{ v.dictates = 'listens'; $('reply').focus(); document.execCommand('insertText', false, 'Before'); record(true).then(() => wait(2000)).then(() => {{ v.heard = live?.levels.length; record(); v.from = Date.now(); v.dictates = 'writes'; }}); }} \
             if (v.dictates === 'writes' && !beingWritten(here())) {{ v.dictates = 'done'; v.took = Date.now() - v.from; v.said = troubles.get(here()); v.words = $('reply').value.split(/\\s+/).filter(Boolean).length - 1; \
               wait(300).then(() => {{ document.execCommand('undo'); v.undone = $('reply').value === 'Before'; $('reply').value = ''; $('reply').dispatchEvent(new Event('input')); for (const it of dictatedIn(here())) throwAway(here(), it); }}); }} \
             if ('undone' in v && takesVoice() && !v.began) {{ v.began = true; record(false).then(() => wait(2000)).then(() => {{ v.bars = live?.levels.length; v.said = troubles.get(here()); record(); }}); }} \
             const a = card?.querySelector('audio'); \
             if (a && !v.kept && cardsOf(here())[0].ready) {{ v.kept = v.plays = true; v.waves = card.querySelector('.wave path').getAttribute('d').length; a.muted = true; \
               a.play().then(() => wait(700)).then(() => {{ v.seconds = a.duration; v.played = a.currentTime; card.querySelector('.away').click(); }}, (e) => {{ v.error = String(e); }}).then(() => {{ v.plays = false; }}); }} }} \
             if (here() && !('undone' in window.voice)) JSON.stringify({{ voice: window.voice }}); else {{ {js} }}"
        )
    } else {
        js
    };
    // LOCAL_INBOX_PRESS=SELECTOR presses that button once, as soon as it is there.
    let js = match std::env::var("LOCAL_INBOX_PRESS") {
        Ok(button) => format!(
            "{{ const b = document.querySelector({}); if (b && !window.pressed) {{ window.pressed = true; b.click(); }} }} {js}",
            json!(button)
        ),
        Err(_) => js,
    };
    let seconds = std::env::var("LOCAL_INBOX_SELFTEST_FOR").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut end = start + Duration::from_secs(seconds);
        let mut shown = json!({});
        let mut last = Value::Null;
        let mut pressed = json!({ "ok": false, "error": "no chat with messages was open" });
        // Settings have no field to write in, and some chats have no messages.
        let mut pressing = (open != "settings").then_some(None::<std::time::Instant>);
        while std::time::Instant::now() < end {
            if dictates {
                let _ = app.run_on_main_thread(an_event_goes_by);
            }
            let script = if pressing.is_some() { &first } else { &js };
            let (tx, rx) = std::sync::mpsc::channel();
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval_with_callback(script.as_str(), move |r| {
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
                ("list", page["list"].as_u64() > Some(0)),
                ("networks", page["networks"].as_array().is_some_and(|n| !n.is_empty())),
            ] {
                if there && shown[what].is_null() {
                    shown[what] = json!(ms);
                }
            }
            match pressing {
                Some(None) if page["messages"].as_u64() > Some(0) => {
                    std::thread::sleep(Duration::from_secs(1)); // the start itself is over
                    app.get_webview_window("main").into_iter().for_each(|w| drop(w.eval(press)));
                    pressing = Some(Some(std::time::Instant::now()));
                }
                Some(None) if start.elapsed() > Duration::from_secs(5) => pressing = None,
                Some(Some(since)) if !page["press"].is_null() => {
                    pressed = page["press"].clone();
                    end += since.elapsed(); // the rest has as long as ever
                    pressing = None;
                }
                Some(Some(_)) => pressed = json!({ "ok": false, "error": "it didn’t end", "so_far": page["so_far"] }),
                _ => {}
            }
            last = page;
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::write(&file, json!({ "ms_until_shown": shown, "press": pressed, "page": last }).to_string());
        app.exit(0);
    });
}

fn main() {
    // The window starts itself again, in a sandbox, to draw a picture that is to
    // be sent, or to read a voice message that is passed on.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let answer = match args.first().map(String::as_str) {
        Some("picture-ready") => Some(inbox::picture::answer(&args[1..])),
        Some("sound-plain") => Some(inbox::sound::answer()),
        _ => None,
    };
    if let Some(answer) = answer {
        std::process::exit(match answer {
            Ok(()) => 0,
            Err(e) => { eprintln!("corvy: {e:#}"); 1 }
        });
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri::plugin::Builder::<tauri::Wry, ()>::new("stays").on_navigation(|_, url| stays(url)).build())
        .invoke_handler(locked::guarded(tauri::generate_handler![
            list_chats,
            read_chat,
            search,
            set_workspace,
            add_space,
            rename_space,
            delete_space,
            chat,
            put,
            put_back,
            heard,
            set_fix,
            settings::settings,
            settings::set_setting,
            settings::answer_change,
            settings::settings_seen,
            settings::terminal_command,
            settings::show_sokki,
            confirm_workspaces,
            status,
            accounts,
            load_map,
            open_place,
            open_licence,
            open_link,
            mark_read,
            react,
            reactions,
            vote,
            group,
            read_by,
            take_out,
            set_agent_access,
            locked::open_locked,
            locked::close_locked,
            locked::lock_chat,
            connect,
            setup_state,
            set_up,
            services_trouble,
            note_down,
            open_login_items,
            move_app,
            uninstall,
            show_app_and_quit,
            updates::updates,
            updates::newest_version,
            updates::update,
            save_attachment,
            keep_still,
            attach::attach,
            attach::make_ready,
            attach::detach,
            attach::forget_drop,
            attach::pass_on,
            attach::refusals,
            attach::copy_picture,
            drafts::keep_draft,
            drafts::drafts,
            drafts::drafts_trouble,
            outbox::post,
            outbox::again,
            outbox::take_back,
            outbox::outbox,
            programs::programs,
            programs::decide,
            programs::stop_program,
            programs::sent_by_others,
            typing::in_sight,
            voice::record,
            voice::never_mind,
            voice::recorded,
            voice::write_down,
            voice::recordings_left,
            voice::discard,
            voice::show_lost,
            voice::microphone_settings
        ]))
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
            attach::sweep();
            locked::listen(app.handle());
            outbox::start(app.handle());
            programs::watch(app.handle());
            typing::watch(app.handle());
            viewing::watch(app.handle());
            // After Corvy was moved, or deleted and installed again, its services
            // have to be started from where it is now.
            // The services built from source move to the app the same way.
            app.manage(Trouble::default());
            let window = app.handle().clone();
            std::thread::spawn(move || {
                // Nobody has to do anything while they move, so the window doesn't say it.
                if let Err(e) = setup::resume(&|| {}) {
                    eprintln!("the services could not be started: {e:#}");
                    if let Ok(mut t) = window.state::<Trouble>().0.lock() {
                        *t = Some(format!("{e:#}"));
                    }
                    let _ = window.emit("services-trouble", ());
                }
            });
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
        // macOS may end a page, and Tauri loads it again: what it showed is gone.
        .on_page_load(|w, page| if page.event() == tauri::webview::PageLoadEvent::Started { out_of_sight(w.app_handle()) })
        // As in other Mac apps, closing the window leaves the app running, and a
        // click in the Dock brings the window back.
        .on_window_event(|w, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                out_of_sight(w.app_handle());
                put_away(w);
            }
            tauri::WindowEvent::DragDrop(event) => attach::dragged(w, event),
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("the inbox window failed to start")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let offline = viewing::quit();
                recorder::leave();
                outbox::finish();
                setup::stop_between();
                attach::leave();
                inbox::map::stop();
                let _ = offline.join();
            }
            if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = event
                && let Some(w) = app.get_webview_window("main")
            {
                let _ = w.show();
                let _ = w.set_focus();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording has an answer of its own, but the window hears no difference: it
    /// may read it for its wave, too.
    #[test]
    fn a_recording_is_played_like_any_other_sound() {
        let dir = tempfile::tempdir().unwrap();
        let (file, bytes) = (dir.path().join("sound.wav"), b"0123456789".to_vec());
        std::fs::write(&file, &bytes).unwrap();
        for range in [None, Some("bytes=0-1"), Some("bytes=4-")] {
            let sound = shown(Some((Arc::new(bytes.clone()), "audio/wav")), range, "no-store");
            let [sound, mine] = [sound, recording(&file, range).unwrap()].map(|r| (r.status(), r.headers().clone(), r.into_body()));
            assert_eq!(sound, mine);
            assert_eq!(mine.1["Access-Control-Allow-Origin"], "tauri://localhost");
        }
    }

    /// Whatever the window hands over: only the browser and the mail app get something, and
    /// never a file, an option of `open` or another app's address.
    #[test]
    fn only_web_and_mail_addresses_are_opened() {
        for ok in ["https://example.org/", "http://example.org:8080/a?b=c#d", "https://xn--mller-kva.example/", "http://192.0.2.1/", "https://example.org/@ada", "https://example.org/?x=ada@example.org",
            "mailto:ada.lovelace+boat@example.org", "mailto:_o'brien@xn--mller-kva.example"]
        {
            assert_eq!(link(ok).as_deref(), Some(ok));
        }
        let long = format!("https://example.org/{}", "a".repeat(40_000));
        for no in ["", "example.org", "-a", "--args", "-a Calculator", "/Applications/Calculator.app", "//example.org", "file:///etc/passwd", "file://example.org/a", "javascript:alert(1)", "data:text/html,x",
            "ftp://example.org/", "smb://example.org/a", "ssh://example.org", "x-apple.systempreferences:com.apple.preference", "maps://?q=a.b", "tauri://localhost/", "view-source:https://example.org/",
            "https://", "https:///", "https://localhost/", "http://2130706433.", "https://ada@example.org/", "https://ada:pw@example.org/", "https://:pw@example.org/", "https:example.org",
            "https://example.org/a b", " https://example.org/", "https://example.org/\n-a", "https://example.org/\u{202e}gpj", "https://m\u{fc}ller.example/",
            "mailto:", "mailto:ada", "mailto:@example.org", "mailto:ada@", "mailto:ada@localhost", "mailto:ada@example.org?attach=/etc/passwd", "mailto:ada@example.org?subject=a", "mailto:ada@example.org,bob@example.org",
            "mailto:ada%0Abcc:bob@example.org", "mailto:-ada@example.org", "mailto:ada@-example.org", "MAILTO:ada@example.org", &long]
        {
            assert_eq!(link(no), None, "{no}");
        }
    }

    #[test]
    fn the_window_goes_nowhere_else() {
        let goes = |url: &str| stays(&tauri::Url::parse(url).unwrap());
        assert!(goes("tauri://localhost") && goes("tauri://localhost/index.html") && goes("about:blank"));
        for no in ["https://example.org/", "http://localhost/", "file:///etc/passwd", "media://localhost/x", "data:text/html,x", "about:srcdoc", "blob:tauri://localhost/x", "javascript:alert(1)"] {
            assert!(!goes(no), "{no}");
        }
    }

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

    /// A search without a filter finds what was said in chats the user has left.
    #[test]
    fn messages_are_found_where_the_filter_looks() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        let ix = inbox::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let room = |net: &str| json!({
            "state": {"events": [{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":net}}},
                {"type":"m.room.member","state_key":format!("@{net}_ada:x"),"content":{"membership":"join","displayname":"Ada Example"}}]},
            "timeline": {"events": [{"type":"m.room.message","event_id":format!("${net}"),"sender":format!("@{net}_ada:x"),
                "origin_server_ts":1_700_000_000_000i64,"content":{"msgtype":"m.text","body":"hello"}}]}
        });
        ix.apply_sync(&json!({"next_batch":"s","rooms":{"join":{"!here:x": room("signal"), "!slack:x": room("slack"), "!left:x": room("whatsapp")}}})).unwrap();
        st.db.execute("UPDATE rooms SET membership = 'leave' WHERE room_id = '!left:x'", []).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let found = |view: &str, network: Option<&str>, space: Option<&str>| -> Vec<String> {
            let hits = find(&r, "hello", view, network.map(Into::into), space.map(Into::into)).unwrap();
            let mut chats: Vec<String> = hits.as_array().unwrap().iter().map(|h| h["chat_id"].as_str().unwrap().into()).collect();
            chats.sort();
            chats
        };
        assert_eq!(found("all", None, None), ["!here:x", "!left:x", "!slack:x"]);
        assert_eq!(found("all", None, Some("work")), ["!slack:x"]);
        assert_eq!(found("all", Some("signal"), None), ["!here:x"]);
        assert_eq!(found("reply", None, None), ["!here:x", "!slack:x"]);
        assert!(found("reply", Some("signal"), Some("work")).is_empty());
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

    #[test]
    fn what_was_played_last_stays_and_what_failed_does_not() {
        let file = |len: usize| Played::from(OnceLock::from(Some(Arc::new(vec![0; len]))));
        let left = |sizes: &[usize]| {
            let mut kept: Vec<_> = sizes.iter().map(|n| (n.to_string(), file(*n))).collect();
            keep(&mut kept, 10);
            kept.into_iter().map(|(name, _)| name).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(left(&[5, 4, 1]), "5 4 1");
        assert_eq!(left(&[5, 4, 2]), "4 2", "the oldest goes first");
        assert_eq!(left(&[3, 99]), "99", "one always stays, or each part would fetch it again");
        let mut kept = vec![("failed".to_string(), Played::from(OnceLock::from(None))), ("coming".to_string(), Played::default())];
        keep(&mut kept, 10);
        assert_eq!(kept.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["coming"], "it is tried again");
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
