//! Looks whether somebody sits in front of an open WhatsApp chat, and has the bridge told
//! (`inbox::viewing`, which says what that is for and what it costs).

use inbox::config::{self, Owner, Settings};
use inbox::store::Store;
use inbox::viewing::{tell_bridge, Heard, Now, Viewing, NETWORK};
use crate::{locked, person};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Who goes through the list with the arrow keys looks at none of the chats, and the bridge
/// asks WhatsApp for the picture and the members of each one that is opened.
const PASSES: Duration = Duration::from_secs(1);
/// So often it looks whether anybody is still there, while such a chat is open.
const LOOKS: Duration = Duration::from_secs(5);

/// The chat that is open while the window has the keyboard, on whatever network.
static SHOWN: Mutex<Option<String>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();

type Tell = fn(&str, bool) -> Heard;
static VIEWING: Mutex<Option<Viewing<Tell>>> = Mutex::new(None);

pub fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tell(chat: &str, open: bool) -> Heard {
    Owner::load().map_or(Heard::No, |owner| tell_bridge(&owner.user_id, chat, open))
}

/// The window says which chat it shows, or that it doesn't have the keyboard any more.
pub fn shows(chat: Option<String>) {
    *held(&SHOWN) = chat;
    CHANGED.notify_all();
}

/// Not in a test: others would see it.
pub fn watch(app: &tauri::AppHandle) {
    if std::env::var_os("LOCAL_INBOX_SELFTEST").is_some() {
        return;
    }
    *held(&VIEWING) = Some(Viewing::new(tell));
    let (app, sleeping) = (app.clone(), app.clone());
    mac::before_sleep(move || end(&sleeping));
    std::thread::spawn(move || {
        let (mut before, mut there) = (None, None);
        loop {
            let chat = held(&SHOWN).clone();
            if chat.is_some() && chat != before {
                let (shown, _) = CHANGED.wait_timeout_while(held(&SHOWN), PASSES, |s| *s == chat).unwrap_or_else(PoisonError::into_inner);
                if *shown != chat {
                    continue;
                }
            }
            there = chat.clone().filter(|c| there.as_ref() == Some(c) || is_there(c));
            let more = look(&app, there.as_deref());
            before.clone_from(&chat);
            let shown = held(&SHOWN);
            if *shown == chat {
                match more {
                    true => drop(CHANGED.wait_timeout(shown, LOOKS)),
                    false => drop(CHANGED.wait(shown)),
                }
            }
        }
    });
}

/// True if it has to look again although the window says nothing. `chat`: one on WhatsApp.
fn look(app: &tauri::AppHandle, chat: Option<&str>) -> bool {
    // Held from the start: if the Mac goes to sleep now, that comes before or after all of it.
    let mut viewing = held(&VIEWING);
    let Some(viewing) = viewing.as_mut() else { return false };
    let wanted = chat.is_some_and(|chat| Settings::load().whatsapp_online && !locked::is_hidden(chat));
    let now = Now { wanted, chat, untouched: mac::untouched(), dark: mac::is_dark() };
    viewing.looks_at(now.looks_at(), Instant::now());
    person::in_chat(app, now.looks_at());
    chat.is_some() || viewing.is_open()
}

fn is_there(chat: &str) -> bool {
    let network = Store::open_read(&config::index_path())
        .and_then(|s| Ok(s.db.query_row("SELECT network FROM rooms WHERE room_id = ?1", [chat], |r| r.get::<_, Option<String>>(0))?));
    matches!(network, Ok(Some(n)) if n == NETWORK)
}

/// The bridge has a new connection. When this is over, the user is online there again, as
/// far as they were.
pub fn again() {
    if let Some(viewing) = held(&VIEWING).as_mut() {
        viewing.again(Instant::now());
    }
}

/// The Mac goes to sleep.
fn end(app: &tauri::AppHandle) {
    if let Some(viewing) = held(&VIEWING).as_mut() {
        viewing.end(Instant::now());
        person::in_chat(app, None);
    }
}

/// Corvy quits. Nobody can open one after that. It takes a moment only if the bridge hangs,
/// so the rest needn't wait for it.
pub fn quit() -> JoinHandle<()> {
    std::thread::spawn(|| {
        let viewing = held(&VIEWING).take();
        if let Some(mut viewing) = viewing {
            viewing.end(Instant::now());
        }
    })
}

#[cfg(not(target_os = "macos"))]
mod mac {
    use std::time::Duration;
    pub fn untouched() -> Duration {
        Duration::MAX
    }
    pub fn is_dark() -> bool {
        true
    }
    pub fn before_sleep(_end: impl Fn() + Send + 'static) {}
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification};
    use objc2_foundation::NSNotification;
    use std::ptr::NonNull;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(source: i32, event: u32) -> f64;
        fn CGMainDisplayID() -> u32;
        fn CGDisplayIsAsleep(display: u32) -> u32;
    }
    /// What keyboard, mouse and trackpad do, not what programs pretend; any event.
    const HARDWARE: i32 = 1;
    const ANY: u32 = u32::MAX;

    static SLEEPS: AtomicBool = AtomicBool::new(false);

    pub fn untouched() -> Duration {
        // SAFETY: takes two numbers and gives back one.
        let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(HARDWARE, ANY) };
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
    }

    /// In doubt it is.
    pub fn is_dark() -> bool {
        // SAFETY: takes the number of a display, which the other one gives.
        let off = unsafe { CGDisplayIsAsleep(CGMainDisplayID()) != 0 };
        off || SLEEPS.load(Ordering::Relaxed) || crate::recorder::nobody_at_the_screen()
    }

    /// macOS waits for this before it sleeps, also when the lid is closed.
    pub fn before_sleep(end: impl Fn() + Send + 'static) {
        let sleeps = block2::RcBlock::new(move |_: NonNull<NSNotification>| {
            SLEEPS.store(true, Ordering::Relaxed);
            end();
        });
        let wakes = block2::RcBlock::new(|_: NonNull<NSNotification>| SLEEPS.store(false, Ordering::Relaxed));
        let centre = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: the blocks take what is sent with these names. The centre keeps the
        // observers for as long as the app runs.
        unsafe {
            centre.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceWillSleepNotification), None, None, &sleeps);
            centre.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidWakeNotification), None, None, &wakes);
        }
    }

    #[cfg(test)]
    mod tests {
        /// That macOS answers at all: how it is right now, nobody knows here.
        #[test]
        fn the_mac_says_how_it_is() {
            assert!(super::untouched() < std::time::Duration::MAX);
            super::is_dark();
        }
    }
}
