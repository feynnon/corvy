//! Tells the window who is typing (`inbox::typing`), as long as somebody can see it.

use anyhow::Context;
use inbox::config::{self, Owner};
use inbox::matrix::Client;
use inbox::store::Store;
use inbox::typing;
use serde_json::{json, Value};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;
use tauri::Emitter;

use crate::{viewing, Res};

static SEEN: Mutex<bool> = Mutex::new(true);
static SEEN_AGAIN: Condvar = Condvar::new();

/// Whether any of the window can be seen, and the chat in it while it has the keyboard.
/// Not `async`: then one could overtake the one before it, and what came last has to count.
#[tauri::command]
pub fn in_sight(on: bool, chat: Option<String>) -> Res {
    viewing::shows(chat);
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = on;
    SEEN_AGAIN.notify_all();
    Ok(Value::Null)
}

/// Not in a test: that shows a copy of the index, and nobody types there.
pub fn watch(app: &tauri::AppHandle) {
    if std::env::var_os("LOCAL_INBOX_SELFTEST").is_some() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut before = String::new();
        loop {
            // Corvy isn't set up yet, or its server is just starting.
            if let Err(e) = listen(&app) {
                let now = format!("{e:#}");
                if now != before {
                    eprintln!("who is typing can't be seen: {now}");
                }
                before = now;
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

fn listen(app: &tauri::AppHandle) -> anyhow::Result<()> {
    let owner = Owner::load()?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let store = Store::open_read(&config::index_path())?;
    // From where the index is: from the start the server would go through all chats.
    let mut since = store.get_state("next_batch")?.context("nothing is indexed yet")?;
    loop {
        let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        drop(SEEN_AGAIN.wait_while(seen, |on| !*on));
        since = typing::round(&client, &since, |room, who| {
            // Of a locked chat the window hears nothing while its folder is shut.
            let shut = crate::locked::index().and_then(|now| now.shuts(room)).unwrap_or(true);
            if let (false, Ok(people)) = (shut, typing::people(&store, &owner.user_id, room, who)) {
                let _ = app.emit("typing", json!({ "chat_id": room, "people": people }));
            }
        })?;
    }
}
