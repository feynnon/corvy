//! Who is typing right now. It is over in seconds and worth nothing after that, so it
//! goes straight to the window: it is never in the index, and agents don't hear of it.
//!
//! The window asks the server on this Mac itself, beside the index, only for this. What
//! the networks send comes through their bridges; nothing here asks a network.

use crate::matrix::Client;
use crate::store::Store;
use anyhow::Result;
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::Value;
use std::time::{Duration, Instant};

/// Nothing but `m.typing`. Without `limit: 0` every message would come along.
const ONLY_TYPING: &str = r#"{"presence":{"not_types":["*"]},"account_data":{"not_types":["*"]},"room":{"account_data":{"not_types":["*"]},"state":{"not_types":["*"]},"timeline":{"limit":0,"not_types":["*"]},"ephemeral":{"types":["m.typing"]}}}"#;

/// The server answers when something happens, or after this.
const WAITS: u64 = 30_000;
/// It answers for each new message too, with nothing about typing. While history loads
/// that never stops, so after such an answer it isn't asked again at once.
const REST: Duration = Duration::from_millis(500);
/// An answer after less than this came because of something.
const AT_ONCE: Duration = Duration::from_secs(5);

/// One of those who are typing, as the window shows them.
#[derive(Debug, PartialEq, Serialize)]
pub struct Person {
    /// As above their messages; None if the index doesn't know it yet.
    pub name: Option<String>,
    pub picture: Option<String>,
}

/// Without the user: the bridges also say when they type on their phone.
pub fn people(store: &Store, owner: &str, room: &str, who: &[&str]) -> Result<Vec<Person>> {
    let mut st = store.db.prepare_cached("SELECT display_name, avatar FROM members WHERE room_id = ?1 AND user_id = ?2")?;
    let others = who.iter().filter(|id| **id != owner);
    others
        .map(|id| {
            let known = st.query_row([room, id], |r| Ok(Person { name: r.get(0)?, picture: r.get(1)? })).optional()?;
            Ok(known.unwrap_or(Person { name: None, picture: None }))
        })
        .collect()
}

/// Each room in the answer with everybody who is typing there now, maybe nobody.
fn told(answer: &Value) -> Vec<(&str, Vec<&str>)> {
    let rooms = answer["rooms"]["join"].as_object().into_iter().flatten();
    rooms
        .filter_map(|(room, r)| {
            let last = r["ephemeral"]["events"].as_array()?.iter().rfind(|e| e["type"] == "m.typing")?;
            let who = last["content"]["user_ids"].as_array()?;
            Some((room.as_str(), who.iter().filter_map(Value::as_str).collect()))
        })
        .collect()
}

/// Asks once, and tells `tell` of each room where it changed. Gives back from where to
/// ask the next time.
pub fn round(client: &Client, since: &str, mut tell: impl FnMut(&str, &[&str])) -> Result<String> {
    let asked = Instant::now();
    let answer = client.sync(Some(since), WAITS, ONLY_TYPING)?;
    let rooms = told(&answer);
    for (room, who) in &rooms {
        tell(room, who);
    }
    if rooms.is_empty() && asked.elapsed() < AT_ONCE {
        std::thread::sleep(REST);
    }
    Ok(answer["next_batch"].as_str().unwrap_or(since).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_filter_is_json() {
        let filter: Value = serde_json::from_str(ONLY_TYPING).unwrap();
        assert_eq!(filter["room"]["ephemeral"]["types"], json!(["m.typing"]));
    }

    #[test]
    fn it_says_who_types_where_and_where_nobody_does_any_more() {
        let typing = |who: Value| json!({ "type": "m.typing", "content": { "user_ids": who } });
        let answer = json!({ "next_batch": "7", "rooms": { "join": {
            "!a:x": { "ephemeral": { "events": [typing(json!(["@mia:x"])), typing(json!(["@mia:x", "@ben:x"]))] } },
            "!b:x": { "ephemeral": { "events": [typing(json!([]))] } },
            "!c:x": { "timeline": { "events": [] } },
            "!d:x": { "ephemeral": { "events": [{ "type": "m.receipt", "content": {} }] } },
            "!e:x": { "ephemeral": { "events": [typing(json!("nobody"))] } },
        } } });
        assert_eq!(told(&answer), [("!a:x", vec!["@mia:x", "@ben:x"]), ("!b:x", vec![])]);
        assert!(told(&json!({ "next_batch": "8" })).is_empty());
        assert!(told(&json!([])).is_empty());
    }

    #[test]
    fn they_have_the_names_of_the_chat_and_the_user_isnt_one_of_them() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        for (room, name) in [("!a:x", "Mia Sommer"), ("!b:x", "Somebody else")] {
            st.db.execute("INSERT INTO members (room_id, user_id, display_name, avatar) VALUES (?1, '@mia:x', ?2, 'mxc://x/mia')", [room, name]).unwrap();
        }
        let person = |name: Option<&str>, picture: Option<&str>| Person { name: name.map(String::from), picture: picture.map(String::from) };
        let all = people(&st, "@owner:x", "!a:x", &["@owner:x", "@mia:x", "@new:x"]).unwrap();
        assert_eq!(all, [person(Some("Mia Sommer"), Some("mxc://x/mia")), person(None, None)]);
        assert_eq!(people(&st, "@owner:x", "!a:x", &["@owner:x"]).unwrap(), []);
    }
}
