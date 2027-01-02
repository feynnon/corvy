//! Tells the window whether the person in the open WhatsApp chat is online, as long as the
//! bridge has that chat open (viewing.rs).

use inbox::config::Owner;
use inbox::person::{self, Said};
use serde_json::json;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

use crate::locked;
use crate::viewing::{self, held};

/// The chat that is asked about, and how many there were before.
static OPEN: Mutex<(u64, Option<String>)> = Mutex::new((0, None));

/// `chat`: the one that is open for the bridge. What was known of the one before is over.
pub fn in_chat(app: &AppHandle, chat: Option<&str>) {
    let mut open = held(&OPEN);
    if open.1.as_deref() == chat {
        return;
    }
    *open = (open.0 + 1, chat.map(Into::into));
    tell(app, None, &Said::default());
    if let Some(chat) = chat {
        let (app, chat, turn) = (app.clone(), chat.to_string(), open.0);
        std::thread::spawn(move || listen(&app, &chat, turn));
    }
}

fn tell(app: &AppHandle, chat: Option<&str>, said: &Said) {
    let _ = app.emit("person", json!({ "chat_id": chat, "online": said.online, "last_seen": said.last_seen }));
}

fn listen(app: &AppHandle, chat: &str, turn: u64) {
    let Ok(owner) = Owner::load() else { return };
    let mut asks = Asks { after: -1, connection: None };
    loop {
        let said = person::ask(&owner.user_id, chat, asks.after);
        {
            // Held while it is told, so nothing comes after the end.
            let open = held(&OPEN);
            if open.0 != turn {
                return;
            }
            match &said {
                // Nothing of a locked chat while its folder is shut. viewing.rs ends this soon.
                Ok(Some(_)) if locked::is_hidden(chat) => tell(app, None, &Said::default()),
                Ok(Some(said)) if said.n != asks.after => tell(app, Some(chat), said),
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => tell(app, None, &Said::default()),
            }
        }
        let wait = match said {
            Ok(Some(said)) => {
                if asks.heard(&said) {
                    viewing::again();
                }
                continue;
            }
            // The ordinary bridge. Ours says so too, in the moment it starts.
            Ok(None) => 30,
            // The bridge is starting, or WhatsApp can't be reached.
            Err(_) => 5,
        };
        asks.missed();
        std::thread::sleep(Duration::from_secs(wait));
    }
}

/// What the next question says.
struct Asks {
    /// -1: the chat was just opened, so WhatsApp has to be asked.
    after: i64,
    connection: Option<i64>,
}

impl Asks {
    /// True if the chat has to be opened anew. WhatsApp said nothing before that, so it is
    /// asked once more then.
    fn heard(&mut self, said: &Said) -> bool {
        let anew = self.connection.is_some_and(|c| c != said.connection);
        *self = Asks { after: if anew { -1 } else { said.n }, connection: Some(said.connection) };
        anew
    }

    /// No answer. What it says after that is all new, and the chat isn't open there any more.
    fn missed(&mut self) {
        *self = Asks { after: -1, connection: Some(-1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(n: i64, connection: i64) -> Said {
        Said { n, connection, ..Said::default() }
    }

    #[test]
    fn whatsapp_is_asked_after_the_chat_is_open() {
        let mut asks = Asks { after: -1, connection: None };
        assert!(!asks.heard(&said(4, 1)) && asks.after == 4, "just opened");
        assert!(!asks.heard(&said(5, 1)) && asks.after == 5, "something new");
        assert!(asks.heard(&said(6, 2)) && asks.after == -1, "a new connection");
        assert!(!asks.heard(&said(7, 2)) && asks.after == 7, "and only once");
        asks.missed();
        assert_eq!(asks.after, -1);
        assert!(asks.heard(&said(1, 0)) && asks.after == -1, "the bridge was away: what it said before the chat was open doesn't count");
        assert!(!asks.heard(&said(2, 0)) && asks.after == 2, "and only once");
    }
}
