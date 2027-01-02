//! The folder with the locked chats (inbox::locks): who may open it, and when it shuts again.
//!
//! macOS asks, with Touch ID, an Apple Watch or the Mac's password, and Corvy only hears
//! yes or no. The folder is open for the window alone, and not for long: it shuts when the
//! user leaves it, when the window goes away and when the screen is locked.
//!
//! While it is shut, the window gets nothing of a locked chat and does nothing in one: all it
//! asks for goes through `guarded`.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use inbox::config;
use inbox::says::because;
use inbox::store::Store;
use serde_json::{json, Value};
use tauri::ipc::{Invoke, InvokeBody};
use tauri::Emitter;

/// Which time it is that the folder is open; 0 while it is shut.
static OPEN: AtomicU64 = AtomicU64::new(0);
/// How often the window has gone or the screen was locked.
static GONE: AtomicU64 = AtomicU64::new(0);

/// Looked at anew each time: until macOS has said that the screen was locked, nothing is
/// given out either.
fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst) > 0 && !crate::recorder::screen_locked()
}

/// The index as the window may read it now.
pub fn index() -> anyhow::Result<Store> {
    let store = Store::open_read(&config::index_path())?;
    Ok(if is_open() { store.show_locked() } else { store })
}

const SHUT: &str = "this chat is locked";

/// What the window may ask about a locked chat while the folder is shut, and why.
const ANYWAY: [(&str, &str); 6] = [
    ("lock_chat", "puts it in, and asks the user before it takes it out"),
    ("chat", "says that it is shut, and nothing else"),
    ("in_sight", "which one you see: says nothing, and viewing.rs looks whether it is shut"),
    ("post", "what you wrote is sent, also if the folder shuts in that moment"),
    ("keep_draft", "what you were writing isn't lost, also then"),
    ("put_back", "takes back what you did while it was open, and says nothing"),
];
/// How the window calls chats and messages when it asks for something.
const CHATS: [&str; 3] = ["chatId", "chatIds", "chat"];
const MESSAGES: [&str; 2] = ["messageId", "messageIds"];

/// The commands of the window, and before each of them the question whether it is about a chat
/// that is shut. So no command has to think of it.
pub fn guarded(run: impl Fn(Invoke) -> bool + Send + Sync + 'static) -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    move |invoke| {
        let no = match invoke.message.payload() {
            InvokeBody::Json(asked) => lets(invoke.message.command(), asked),
            InvokeBody::Raw(_) => Ok(()), // none of them takes this
        };
        match no {
            Ok(()) => run(invoke),
            Err(no) => {
                invoke.resolver.reject(no);
                true
            }
        }
    }
}

fn lets(command: &str, asked: &Value) -> Result<(), String> {
    if !matters(command, asked) || is_open() {
        return Ok(());
    }
    let index = config::index_path();
    if !index.exists() {
        return Ok(()); // Corvy isn't set up yet
    }
    // The window waits for this, so not for long.
    let store = Store::open_read(&index).map_err(crate::err)?;
    store.db.busy_timeout(Duration::from_millis(500)).map_err(crate::err)?;
    if is_shut(&store, asked).map_err(crate::err)? { Err(SHUT.into()) } else { Ok(()) }
}

/// Whether it is about a chat, and one that has to be open for it.
fn matters(command: &str, asked: &Value) -> bool {
    let about = CHATS.iter().chain(&MESSAGES).any(|name| !asked[name].is_null());
    about && !ANYWAY.iter().any(|(name, _)| *name == command)
}

/// Whether one of the chats and messages that are named is in the folder.
fn is_shut(store: &Store, asked: &Value) -> anyhow::Result<bool> {
    let named = |names: &'static [&str]| {
        let all = names.iter().flat_map(|name| asked[name].as_array().map_or_else(|| vec![&asked[name]], |many| many.iter().collect()));
        all.filter_map(Value::as_str)
    };
    for chat in named(&CHATS) {
        if store.shuts(chat)? {
            return Ok(true);
        }
    }
    for message in named(&MESSAGES) {
        if store.shuts_message(message)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Which of these chats the window may not see now. If that can't be read it is an error:
/// then nothing is missing without a word.
pub fn shut_among<'a>(chats: impl Iterator<Item = &'a str>) -> anyhow::Result<BTreeSet<String>> {
    if !config::index_path().exists() {
        return Ok(BTreeSet::new());
    }
    let store = index()?;
    chats.filter_map(|chat| store.shuts(chat).map(|shut| shut.then(|| chat.to_string())).transpose()).collect()
}

/// Whether the window hears nothing of this chat now. In doubt it doesn't.
pub fn is_hidden(chat: &str) -> bool {
    index().and_then(|store| store.shuts(chat)).unwrap_or(true)
}

/// Whether the message is in a locked chat, open or not: then what is in it is kept nowhere.
pub fn is_secret(message: &str) -> bool {
    index().and_then(|store| store.in_locked(message)).unwrap_or(true)
}

/// The same for what is in one message, if it may be seen now.
pub fn index_of(message: &str) -> anyhow::Result<Store> {
    let store = index()?;
    anyhow::ensure!(!store.shuts_message(message)?, SHUT);
    Ok(store)
}

/// Opens the folder, if the user proves who they are. False: they thought better of it.
#[tauri::command]
pub async fn open_locked(app: tauri::AppHandle) -> Result<bool, String> {
    let before = GONE.load(Ordering::SeqCst);
    if !asked("open your locked chats").await? || crate::recorder::screen_locked() {
        return Ok(false);
    }
    static TIMES: AtomicU64 = AtomicU64::new(0);
    let this = TIMES.fetch_add(1, Ordering::SeqCst) + 1;
    OPEN.store(this, Ordering::SeqCst);
    // The window was closed while macOS asked: then nobody is there to see it.
    if GONE.load(Ordering::SeqCst) != before {
        close_locked();
        return Ok(false);
    }
    std::thread::spawn(move || {
        while OPEN.load(Ordering::SeqCst) == this {
            if crate::recorder::screen_locked() {
                shut(&app);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    Ok(true)
}

/// The window has left it.
#[tauri::command(async)]
pub fn close_locked() {
    OPEN.store(0, Ordering::SeqCst);
}

/// Shuts it, and has the window forget what it shows of it.
pub fn shut(app: &tauri::AppHandle) {
    GONE.fetch_add(1, Ordering::SeqCst);
    if OPEN.swap(0, Ordering::SeqCst) > 0 {
        let _ = app.emit("locked-shut", ());
    }
}

/// Puts a chat into the folder, or takes it out again: that only from the open folder, or
/// if the user proves who they are. Says whether it was done.
#[tauri::command]
pub async fn lock_chat(chat_id: String, on: bool) -> Result<Value, String> {
    if on {
        // Else nobody would get it out again.
        os::can_ask().map_err(|no| said("no-password-to-lock", no))?;
    } else if !is_open() && !asked("unlock this chat").await? {
        return Ok(json!(false));
    }
    let store = Store::open(&config::index_path()).map_err(crate::err)?;
    store.lock(&chat_id, on).map_err(crate::err)?;
    if on {
        inbox::locks::end_old_sessions(&store);
    }
    Ok(json!(true))
}

/// Shuts it in the moment in which the screen is locked. Once, when the app starts.
pub fn listen(app: &tauri::AppHandle) {
    static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();
    if APP.set(app.clone()).is_ok() {
        os::when_the_screen_is_locked(|| APP.get().into_iter().for_each(shut));
    }
}

/// Has macOS ask. `what` goes on with "Corvy is trying to …".
async fn asked(what: &'static str) -> Result<bool, String> {
    // Waits for the person, so not on a thread the other commands need.
    let answer = tauri::async_runtime::spawn_blocking(move || os::ask(what)).await.map_err(crate::err)?;
    yes(answer)
}

type No = (isize, String);

fn yes(answer: Result<(), No>) -> Result<bool, String> {
    match answer {
        Ok(()) => Ok(true),
        // Called off, or wrong too often, and the dialog has said so.
        Err((os::FAILED | os::CALLED_OFF | os::OTHER_WAY | os::SYSTEM_CALLED_OFF, _)) => Ok(false),
        Err(no) => Err(said("no-password-to-open", no)),
    }
}

/// `word`: if the Mac has no password to ask for.
fn said(word: &str, (code, why): No) -> String {
    if code == os::NO_PASSWORD { because(word, why) } else { why }
}

#[cfg(target_os = "macos")]
mod os {
    use super::No;
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{ns_string, NSError, NSString};
    use objc2_local_authentication::{LAContext, LAError, LAPolicy};
    use std::ffi::c_void;
    use std::sync::OnceLock;

    pub const FAILED: isize = LAError::AuthenticationFailed.0;
    pub const CALLED_OFF: isize = LAError::UserCancel.0;
    pub const OTHER_WAY: isize = LAError::UserFallback.0;
    pub const SYSTEM_CALLED_OFF: isize = LAError::SystemCancel.0;
    pub const NO_PASSWORD: isize = LAError::PasscodeNotSet.0;
    /// Touch ID, an Apple Watch or the password, whatever this Mac has.
    const POLICY: LAPolicy = LAPolicy::DeviceOwnerAuthentication;

    fn no(e: &NSError) -> No {
        (e.code(), e.localizedDescription().to_string())
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFNotificationCenterGetDistributedCenter() -> *const c_void;
        fn CFNotificationCenterAddObserver(center: *const c_void, observer: *const c_void, heard: Heard, name: &NSString, object: *const c_void, when: isize);
    }
    type Heard = extern "C" fn(*const c_void, *const c_void, *const c_void, *const c_void, *const c_void);

    /// Also while Corvy is behind other windows: an app is told such things only once it is in
    /// front again, unless it asks for more.
    const AT_ONCE: isize = 4; // CFNotificationSuspensionBehaviorDeliverImmediately

    static THEN: OnceLock<fn()> = OnceLock::new();

    pub fn when_the_screen_is_locked(then: fn()) {
        extern "C" fn heard(_: *const c_void, _: *const c_void, _: *const c_void, _: *const c_void, _: *const c_void) {
            THEN.get().into_iter().for_each(|then| then());
        }
        let _ = THEN.set(then);
        // SAFETY: a centre that is always there, an NSString is a CFString, and what is called
        // is there for as long as the app.
        unsafe { CFNotificationCenterAddObserver(CFNotificationCenterGetDistributedCenter(), std::ptr::null(), heard, ns_string!("com.apple.screenIsLocked"), std::ptr::null(), AT_ONCE) };
    }

    /// Whether there is anything to ask for.
    pub fn can_ask() -> Result<(), No> {
        // SAFETY: a plain object, used on this thread only.
        unsafe { LAContext::new().canEvaluatePolicy_error(POLICY) }.map_err(|e| no(&e))
    }

    pub fn ask(what: &str) -> Result<(), No> {
        let (tx, rx) = std::sync::mpsc::channel();
        let heard = RcBlock::new(move |done: Bool, e: *mut NSError| {
            // SAFETY: null, or an error that is there for the call.
            let why = unsafe { e.as_ref() }.map(no);
            let _ = tx.send(if done.as_bool() { Ok(()) } else { Err(why.unwrap_or((FAILED, String::new()))) });
        });
        // SAFETY: a new context for each question, so that a yes is never an old one. It stays
        // until the answer is here.
        unsafe {
            let context = LAContext::new();
            // A test puts nothing in front of the user. macOS says no then.
            context.setInteractionNotAllowed(std::env::var_os("LOCAL_INBOX_SELFTEST").is_some() || cfg!(test));
            context.evaluatePolicy_localizedReason_reply(POLICY, &NSString::from_str(what), &heard);
            let answer = rx.recv();
            drop(context);
            answer.unwrap_or(Err((FAILED, String::new())))
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    use super::No;
    pub const FAILED: isize = -1;
    pub const CALLED_OFF: isize = -2;
    pub const OTHER_WAY: isize = -3;
    pub const SYSTEM_CALLED_OFF: isize = -4;
    pub const NO_PASSWORD: isize = -5;
    pub fn when_the_screen_is_locked(_: fn()) {}
    pub fn can_ask() -> Result<(), No> {
        ask("")
    }
    pub fn ask(_: &str) -> Result<(), No> {
        Err((-6, "locked chats need macOS".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCKED: &str = "!locked:x";
    const OTHER: &str = "!other:x";

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        for room in [LOCKED, OTHER] {
            store.ensure_room(room, "join").unwrap();
            store.db.execute("INSERT INTO events (event_id, room_id, sender, ts, kind) VALUES ('$in' || ?1, ?1, '@ada:x', 1, 'text')", [room]).unwrap();
        }
        store.lock(LOCKED, true).unwrap();
        (dir, store)
    }

    /// The commands of the window, with what each of them takes, as they stand in the code.
    fn commands() -> Vec<(String, Vec<String>)> {
        const FILES: [(&str, &str); 10] = [
            ("", include_str!("main.rs")), ("attach", include_str!("attach.rs")), ("drafts", include_str!("drafts.rs")), ("locked", include_str!("locked.rs")),
            ("outbox", include_str!("outbox.rs")), ("programs", include_str!("programs.rs")), ("settings", include_str!("settings.rs")), ("typing", include_str!("typing.rs")),
            ("updates", include_str!("updates.rs")), ("voice", include_str!("voice.rs")),
        ];
        let list = FILES[0].1.split_once("locked::guarded(tauri::generate_handler![").expect("they are behind the guard").1.split_once(']').unwrap().0;
        let all = list.split(',').map(str::trim).filter(|name| !name.is_empty());
        all.map(|path| {
            let (file, name) = path.rsplit_once("::").unwrap_or(("", path));
            let code = FILES.iter().find(|(at, _)| *at == file).unwrap_or_else(|| panic!("where is {path}?")).1;
            let takes = code.split_once(&format!("fn {name}(")).unwrap_or_else(|| panic!("where is {path}?")).1.split_once(") ").map_or("", |(takes, _)| takes);
            // "chat_id: String, ids: Vec<String>": a name stands before each colon that is no "::".
            let takes = takes.replace("::", ".");
            let names = takes.split(':').rev().skip(1).map(|before| before.rsplit([',', ' ', '(']).find(|word| !word.is_empty()).unwrap_or_default().to_string());
            (name.to_string(), names.collect())
        }).collect()
    }

    /// As the window writes it.
    fn in_js(name: &str) -> String {
        let mut words = name.split('_');
        let first = words.next().unwrap_or_default().to_string();
        words.fold(first, |all, word| all + &word[..1].to_uppercase() + &word[1..])
    }

    #[test]
    fn no_command_does_anything_with_a_chat_that_is_shut() {
        // What they take besides, which is no chat and no message. A new name has to go in here,
        // or into CHATS or MESSAGES.
        const ELSE: [&str; 45] = ["app", "window", "view", "network", "query", "workspace", "name", "id", "on", "how", "before", "index", "lat", "long", "address", "allowed",
            "emoji", "after", "said", "event_id", "picture", "ms", "what", "bridge", "from", "parts", "instead", "stays", "cut", "text", "reply_to", "key", "yes", "at", "note", "undo", "notes",
            "set_up", "page", "press", "to_text", "back", "file", "again", "answers"];
        let (_dir, store) = store();
        let (all, mut about_chats) = (commands(), 0);
        for (command, takes) in &all {
            for name in takes.iter().map(|name| in_js(name)) {
                let messages = MESSAGES.contains(&name.as_str());
                if !messages && !CHATS.contains(&name.as_str()) {
                    assert!(ELSE.iter().any(|other| in_js(other) == name), "{command}: is {name} a chat or a message?");
                    continue;
                }
                about_chats += 1;
                let asked = |room: &str| {
                    let id = if messages { format!("$in{room}") } else { room.to_string() };
                    json!({ "on": true, &name: if name.ends_with('s') { json!(["!none:x", id]) } else { json!(id) } })
                };
                assert!(!is_shut(&store, &asked(OTHER)).unwrap() && is_shut(&store, &asked(LOCKED)).unwrap(), "{command}");
                assert_eq!(matters(command, &asked(LOCKED)), !ANYWAY.iter().any(|(name, _)| name == command), "{command}");
            }
        }
        assert!(about_chats > 25, "{about_chats}");
        for (command, _) in ANYWAY {
            assert!(all.iter().any(|(name, _)| name == command), "{command} is no more");
        }
    }

    #[test]
    fn what_is_open_may_be_asked_for() {
        let (dir, _) = store();
        let open = Store::open_read(&dir.path().join("index.sqlite")).unwrap().show_locked();
        assert!(!is_shut(&open, &json!({ "chatId": LOCKED })).unwrap() && !is_shut(&open, &json!({ "messageIds": [format!("$in{LOCKED}")] })).unwrap());
        assert!(!matters("status", &json!({})) && !matters("status", &Value::Null) && !matters("list_chats", &json!({ "view": "all", "network": null })));
    }

    #[test]
    fn only_a_yes_opens_it() {
        assert_eq!(yes(Ok(())), Ok(true));
        for called_off in [-1, -2, -3, -4] {
            assert_eq!(yes(Err((called_off, "Canceled by user.".into()))), Ok(false), "{called_off}");
        }
        assert_eq!(yes(Err((-5, "Passcode not set.".into()))), Err(r#"{"because":"Passcode not set.","no":"no-password-to-open"}"#.into()));
        assert_eq!(yes(Err((-1004, "Not interactive".into()))), Err("Not interactive".into()));
    }

    /// Really asks macOS, which may show nothing here, and so has to say no.
    #[test]
    #[cfg(target_os = "macos")]
    fn where_nobody_can_be_asked_it_stays_shut() {
        assert!(os::ask("open your locked chats").is_err());
    }
}
