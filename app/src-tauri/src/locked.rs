//! The folder with the locked chats (inbox::locks): who may open it, and when it shuts again.
//!
//! macOS asks, with Touch ID, an Apple Watch or the Mac's password, and Corvy only hears
//! yes or no. The folder is open for the window alone, and not for long: it shuts when the
//! user leaves it, when the window goes away and when the screen is locked.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use inbox::config;
use inbox::says::because;
use inbox::store::Store;
use serde_json::{json, Value};
use tauri::Emitter;

/// Which time it is that the folder is open; 0 while it is shut.
static OPEN: AtomicU64 = AtomicU64::new(0);
/// How often the window has gone or the screen was locked.
static GONE: AtomicU64 = AtomicU64::new(0);

/// The index as the window may read it now.
pub fn index() -> anyhow::Result<Store> {
    let store = Store::open_read(&config::index_path())?;
    Ok(if OPEN.load(Ordering::SeqCst) > 0 { store.show_locked() } else { store })
}

/// The same for what is in one message, if it may be seen now.
pub fn index_of(message: &str) -> anyhow::Result<Store> {
    let store = index()?;
    anyhow::ensure!(!store.shuts_message(message)?, "this chat is locked");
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
        os::can_ask().map_err(|(code, why)| said(code, why))?;
    } else if OPEN.load(Ordering::SeqCst) == 0 && !asked("unlock this chat").await? {
        return Ok(json!(false));
    }
    let store = Store::open(&config::index_path()).map_err(crate::err)?;
    store.lock(&chat_id, on).map_err(crate::err)?;
    if on {
        inbox::locks::end_old_sessions(&store);
    }
    Ok(json!(true))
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
        Err((code, why)) => Err(said(code, why)),
    }
}

fn said(code: isize, why: String) -> String {
    if code == os::NO_PASSWORD { because("no-mac-password", why) } else { why }
}

#[cfg(target_os = "macos")]
mod os {
    use super::No;
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAError, LAPolicy};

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

    #[test]
    fn only_a_yes_opens_it() {
        assert_eq!(yes(Ok(())), Ok(true));
        for called_off in [-1, -2, -3, -4] {
            assert_eq!(yes(Err((called_off, "Canceled by user.".into()))), Ok(false), "{called_off}");
        }
        assert_eq!(yes(Err((-5, "Passcode not set.".into()))), Err(r#"{"because":"Passcode not set.","no":"no-mac-password"}"#.into()));
        assert_eq!(yes(Err((-1004, "Not interactive".into()))), Err("Not interactive".into()));
    }

    /// Really asks macOS, which may show nothing here, and so has to say no.
    #[test]
    #[cfg(target_os = "macos")]
    fn where_nobody_can_be_asked_it_stays_shut() {
        assert!(os::ask("open your locked chats").is_err());
    }
}
