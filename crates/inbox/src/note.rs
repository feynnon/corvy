//! Signal's "Note to Self": the one chat programs on this Mac may write to.
//! What they write starts with 🤖, because in that chat everything comes from
//! the user's own account; what doesn't is from the user.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

use crate::config::{self, AgentAccess, Owner};
use crate::handed::hands_over;
use crate::matrix::{self, Client};
use crate::query::Reader;
use crate::store::Store;

const BRIDGE: &str = "signal";
pub const MARK: &str = "🤖";

/// The chat, opened if it isn't there yet.
fn open(owner: &Owner) -> Result<String> {
    let port = config::bridge_port(BRIDGE).unwrap_or_default();
    let secret = config::provisioning_secret(BRIDGE).context("Signal isn't set up here")?;
    let who = matrix::bridge_whoami(port, &secret, &owner.user_id)?;
    let me = connected(&who).context("Signal isn't connected")?;
    let chat = matrix::bridge_open_dm(port, &secret, &owner.user_id, me)?;
    chat["dm_room_mxid"].as_str().map(String::from).ok_or_else(|| anyhow!("Signal gave no chat"))
}

/// The user's own id on the first login that can send now.
fn connected(whoami: &Value) -> Option<&str> {
    whoami["logins"]
        .as_array()?
        .iter()
        .find(|l| l["state"]["state_event"] == "CONNECTED")?["id"]
        .as_str()
}

fn marked(text: &str) -> String {
    if text.starts_with(MARK) { text.to_string() } else { format!("{MARK} {text}") }
}

/// Writes to the user. `html` is the same text with bold and the like.
/// Fails if Signal isn't connected, so the caller can take another way.
pub fn write(owner: &Owner, text: &str, html: Option<&str>) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        bail!("empty note");
    }
    let room = open(owner)?;
    let store = Store::open(&config::index_path())?;
    store.set_state("note_room", &room)?;
    gives(&store, &Client::new(&owner.homeserver, &owner.access_token), &room, text, html)
}

fn gives(store: &Store, client: &Client, room: &str, text: &str, html: Option<&str>) -> Result<String> {
    let txn = format!("note{}", jiff::Timestamp::now().as_nanosecond());
    hands_over(store, room, &txn, || {
        let sent = client.send_html(room, &marked(text), html.map(marked).as_deref(), &txn)?;
        sent["event_id"].as_str().map(String::from).ok_or_else(|| anyhow!("the note got no id"))
    })
}

/// What the user wrote there lately, oldest first. Fails if they keep it from
/// agents, unless `include_hidden`. What a note quotes from another chat that
/// is kept from agents is left out in any case.
pub fn read(store: &Store, owner: &Owner, limit: i64, access: &AgentAccess, include_hidden: bool) -> Result<Vec<Value>> {
    let room = store.get_state("note_room")?;
    let locked = room.as_deref().is_some_and(|room| store.is_locked(room).unwrap_or(true));
    if locked {
        bail!("the user keeps their notes from agents");
    }
    if !include_hidden && access.hides(room.as_deref().unwrap_or(""), Some(BRIDGE)) {
        bail!("the user keeps their notes from agents (--include-hidden, only if they ask for it)");
    }
    let Some(room) = room else { return Ok(vec![]) };
    let mut blocked = access.clone();
    if blocked.networks.iter().any(|n| n == BRIDGE) {
        blocked.networks.retain(|n| n != BRIDGE);
        blocked.chats.extend(store.rooms_on(BRIDGE)?);
    }
    blocked.chats.retain(|c| *c != room);
    let r = Reader { store, owner: owner.user_id.clone(), blocked, pictures: false };
    let mut chat = r.read_chat(&room, limit, None, None, None)?;
    let all = chat["messages"].as_array_mut().map(std::mem::take).unwrap_or_default();
    Ok(all.into_iter().filter(from_user).collect())
}

fn from_user(m: &Value) -> bool {
    m["from"] == "me" && m["deleted"] != true && !m["text"].as_str().is_some_and(|t| t.starts_with(MARK))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_program_can_tell_its_notes_from_the_users() {
        assert_eq!(marked("Good morning"), "🤖 Good morning");
        assert_eq!(marked("🤖 Good morning"), "🤖 Good morning");
        assert!(from_user(&json!({ "from": "me", "text": "Call the dentist" })));
        assert!(from_user(&json!({ "from": "me", "kind": "image" })));
        assert!(!from_user(&json!({ "from": "me", "text": marked("Done") })));
        assert!(!from_user(&json!({ "from": "Signal bridge bot", "text": "Your message was not bridged" })));
        assert!(!from_user(&json!({ "from": "me", "deleted": true })));
    }

    #[test]
    fn only_a_connected_login_writes() {
        let login = |state: &str| json!({ "logins": [{ "id": "u1", "state": { "state_event": state } }] });
        assert_eq!(connected(&login("CONNECTED")), Some("u1"));
        assert_eq!(connected(&login("BAD_CREDENTIALS")), None);
        assert_eq!(connected(&json!({ "logins": [] })), None);
    }

    /// It fails then, so the caller can take another way, instead of being lost.
    #[test]
    fn no_note_goes_to_a_bridge_that_is_being_ended() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("bridges/signal")).unwrap();
        let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
        store.ensure_room("!me:x", "join").unwrap();
        store.db.execute("UPDATE rooms SET network = 'signal'", []).unwrap();
        let _ends = crate::handed::at_the_bridge(dir.path(), BRIDGE, crate::sender::For::One).unwrap();
        let why = gives(&store, &Client::new("http://127.0.0.1:1", "token"), "!me:x", "Done", None).unwrap_err();
        assert!(why.to_string().contains("is being set up anew"), "{why}");
    }

    #[test]
    fn without_a_note_chat_there_are_no_notes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
        let owner = Owner { homeserver: String::new(), user_id: "@owner:x".into(), access_token: String::new() };
        let read = |access: &AgentAccess| read(&store, &owner, 50, access, false);
        assert!(read(&AgentAccess::default()).unwrap().is_empty());
        let hidden = AgentAccess { networks: vec![BRIDGE.into()], chats: vec![] };
        assert!(read(&hidden).is_err(), "not the same as having no notes");
        let event = |id: &str, body: &str, ts| crate::store::Event {
            event_id: id.into(), room_id: "!note:x".into(), sender: "@owner:x".into(), ts, kind: "text".into(),
            body: Some(body.into()), ..Default::default()
        };
        store.ensure_room("!note:x", "join").unwrap();
        store.insert_event(&event("$1", "Call the dentist", 1)).unwrap();
        store.insert_event(&event("$2", "🤖 Noted.", 2)).unwrap();
        store.set_state("note_room", "!note:x").unwrap();
        let notes = read(&AgentAccess::default()).unwrap();
        assert_eq!(notes.iter().map(|n| n["id"].as_str().unwrap()).collect::<Vec<_>>(), ["$1"]);
    }
}
