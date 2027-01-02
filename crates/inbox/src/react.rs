//! Reacting to a message with an emoji, as the owner. Only the app does this, and
//! another program of the user through the door: a reaction is a message in the user's
//! name, so there is no command and no MCP tool for it.
//!
//! The server has the reaction first, then the index: the window shows it at
//! once instead of after the next sync. If the bridge can't pass it on, its
//! notice takes it out of the index again (`Store::reaction_failed`).

use anyhow::{anyhow, bail, Context, Result};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};

use crate::handed::hands_over;
use crate::matrix::{maybe_done, settled, Client};
use crate::outbox::Reacts;
use crate::store::{Reaction, Store, FAILED};

/// Emojis are written with and without this sign that asks for the coloured
/// version; the networks don't agree. For comparing it doesn't count.
const COLOURED: char = '\u{fe0f}';

pub fn same(a: &str, b: &str) -> bool {
    a.chars().filter(|c| *c != COLOURED).eq(b.chars().filter(|c| *c != COLOURED))
}

/// A flag of a region or a family with skin tones is about this long.
const LONGEST: usize = 24;

/// Why a message can't be given an emoji.
#[derive(Debug, PartialEq)]
pub enum No {
    Emoji,
    /// The chat doesn't take it.
    Here(String),
    /// There is no message to react to.
    Message(&'static str),
}

impl std::fmt::Display for No {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            No::Emoji => write!(f, "that is not an emoji"),
            No::Here(why) => write!(f, "{why}"),
            No::Message(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for No {}

pub struct Reacting<'a> {
    pub store: &'a Store,
    pub client: &'a Client,
    pub owner: &'a str,
    /// Whether the user can send on this network now (`can_send`). About a
    /// reaction without a login the bridge says nothing.
    pub ready: &'a dyn Fn(&str) -> Result<()>,
}

impl Reacting<'_> {
    /// Gives a message this emoji. Where the network has room for one per
    /// person, the bridge takes the old one away once the new one has arrived.
    pub fn react(&self, room: &str, message: &str, emoji: &str) -> Result<()> {
        takes(self.store, room, emoji)?;
        self.there(room, message)?;
        self.does(room, &Reacts { to: message.into(), emoji: emoji.into(), on: true })
    }

    /// Takes it back.
    pub fn take_back(&self, room: &str, message: &str, emoji: &str) -> Result<()> {
        self.does(room, &Reacts { to: message.into(), emoji: emoji.into(), on: false })
    }

    fn does(&self, room: &str, what: &Reacts) -> Result<()> {
        let how = how(self.store, self.owner, room, what)?;
        if how["is"].is_null() {
            self.ready(room)?;
        }
        let number = txn();
        settled(|| self.goes(room, what, &how, &number)).map(drop).map_err(|e| nobody_knows(e, &what.emoji, what.on))
    }

    /// Does what `how` says, with this number: the same again changes nothing. Returns
    /// what the server calls it, or nothing if there was nothing to do. If only the index
    /// can't have it now, it comes there from the server.
    pub fn goes(&self, room: &str, what: &Reacts, how: &Value, number: &str) -> Result<String> {
        if let Some(there) = how["is"].as_str() {
            return Ok(there.into());
        }
        if how["gives"] == true {
            let id = hands_over(self.store, room, number, || self.client.react(room, &what.to, &what.emoji, number))?;
            let reaction = Reaction {
                event_id: id.clone(),
                room_id: room.into(),
                target: what.to.clone(),
                sender: self.owner.into(),
                key: what.emoji.clone(),
                ts: jiff::Timestamp::now().as_millisecond(),
            };
            noted(self.store.insert_reaction(&reaction));
            return Ok(id);
        }
        let mut last = String::new();
        for (n, id) in how["takes"].as_array().context("nobody said how")?.iter().filter_map(Value::as_str).enumerate() {
            let number = if n == 0 { number.to_string() } else { format!("{number}-{n}") };
            last = hands_over(self.store, room, &number, || self.client.redact(room, id, &number))?;
            noted(self.store.take_back(id, &last));
        }
        Ok(last)
    }

    pub fn ready(&self, room: &str) -> Result<()> {
        self.store.network(room)?.map_or(Ok(()), |n| (self.ready)(&n))
    }

    fn there(&self, room: &str, message: &str) -> Result<()> {
        there(self.store, room, message)
    }
}

/// Whether this is an emoji, and the chat takes it.
pub fn takes(store: &Store, room: &str, emoji: &str) -> Result<()> {
    let odd = |c: char| c.is_ascii_alphabetic() || c.is_whitespace() || c.is_control();
    if emoji.is_empty() || emoji.chars().count() > LONGEST || emoji.chars().any(odd) {
        bail!(No::Emoji);
    }
    let allowed = store.reactions_allowed(room)?;
    if allowed.each < 1 {
        bail!(No::Here("this chat takes no reactions".into()));
    }
    if allowed.only.is_some_and(|only| !only.iter().any(|o| same(o, emoji))) {
        bail!(No::Here(format!("this chat doesn’t take {emoji}")));
    }
    Ok(())
}

/// Whether the network has this message, so that there is something to
/// react to. About a reaction to one it doesn't have, a bridge stays silent.
pub fn there(store: &Store, room: &str, message: &str) -> Result<()> {
    let row: Option<(bool, bool)> = store
        .db
        .query_row(
            "SELECT redacted, EXISTS(SELECT 1 FROM events n WHERE n.kind = 'notice' AND n.reply_to = e.event_id
               AND (n.body LIKE ?3 || ' Your message was not%' OR n.body LIKE ?3 || ' Your message may not%'))
             FROM events e WHERE event_id = ?1 AND room_id = ?2 AND replaces IS NULL",
            [message, room, FAILED],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match row {
        None => bail!(No::Message("no such message in this chat")),
        Some((true, _)) => bail!(No::Message("the message was deleted")),
        Some((_, true)) => bail!(No::Message("this message may not have arrived, so there is nothing to react to")),
        _ => Ok(()),
    }
}

/// What has to go to the server for that. `gives`: the emoji. `takes`: these reactions
/// back. `is`: nothing, it is there already, and this is what it is called.
///
/// Where one person has one reaction, all of the user's are taken back: while one is
/// being changed there are two, and the bridge knows only one of them. It says nothing
/// about the other.
pub fn how(store: &Store, owner: &str, room: &str, what: &Reacts) -> Result<Value> {
    let each = store.reactions_allowed(room)?.each;
    let mut mine = mine(store, owner, room, &what.to)?;
    if !what.on {
        mine.retain(|(_, key)| each <= 1 || same(key, &what.emoji));
        return Ok(if mine.is_empty() { json!({ "is": "" }) } else { json!({ "takes": mine.into_iter().map(|(id, _)| id).collect::<Vec<_>>() }) });
    }
    let newest = mine.iter().rposition(|(_, key)| same(key, &what.emoji)).filter(|n| each > 1 || n + 1 == mine.len());
    if let Some(n) = newest {
        return Ok(json!({ "is": mine[n].0 }));
    }
    if each > 1 && mine.len() as i64 >= each {
        bail!(No::Here(format!("this chat takes {each} reactions from you on one message")));
    }
    Ok(json!({ "gives": true }))
}

/// The user's reactions to a message, oldest first.
fn mine(store: &Store, owner: &str, room: &str, message: &str) -> Result<Vec<(String, String)>> {
    let mut st = store
        .db
        .prepare_cached("SELECT event_id, key FROM reactions WHERE target = ?1 AND room_id = ?2 AND sender = ?3 ORDER BY rowid")?;
    let rows = st.query_map([message, room, owner], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// If nobody knows whether the server has it, in the words in which a bridge's notice says the
/// same (words.js). `on`: it was given, not taken back.
pub(crate) fn nobody_knows(e: anyhow::Error, what: &str, on: bool) -> anyhow::Error {
    let done = if on { "arrived" } else { "been taken back" };
    if maybe_done(&e) { anyhow!("{FAILED} Your {what} may not have {done}: {e:#}") } else { e }
}

fn noted<T>(done: Result<T>) {
    if let Err(e) = done {
        eprintln!("the index hears of a reaction later: {e:#}");
    }
}

fn txn() -> String {
    format!("app{}", jiff::Timestamp::now().as_nanosecond())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handed::{at_the_bridge, since};
    use crate::matrix::Away;
    use crate::query::Reader;
    use crate::sender::For;
    use crate::store::Event;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Asked = Arc<Mutex<Vec<String>>>;

    /// A server that answers everything with a new event id and keeps what was asked.
    fn server() -> (String, Asked) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let asked = Asked::default();
        let log = asked.clone();
        std::thread::spawn(move || {
            for (n, conn) in l.incoming().enumerate() {
                let mut conn = BufReader::new(conn.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    conn.read_line(&mut head).unwrap();
                }
                let long = head.to_lowercase().split("content-length: ").nth(1).map_or(0, |l| l.split("\r\n").next().unwrap().parse().unwrap());
                let mut body = vec![0; long];
                conn.read_exact(&mut body).unwrap();
                let path = head.split(' ').nth(1).unwrap().split("/rooms/").nth(1).unwrap();
                let what = path.rsplit_once('/').unwrap().0; // without the transaction
                log.lock().unwrap().push(format!("{what} {}", String::from_utf8(body).unwrap()));
                let answer = format!("{{\"event_id\":\"$e{n}\"}}");
                write!(conn.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
        (at, asked)
    }

    fn message(id: &str, kind: &str, body: &str, about: Option<&str>) -> Event {
        Event {
            event_id: id.into(), room_id: "!r:x".into(), sender: "@a:x".into(), ts: 1, kind: kind.into(),
            body: Some(body.into()), reply_to: about.map(Into::into), ..Default::default()
        }
    }

    #[test]
    fn reacting_changing_and_taking_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
        store.ensure_room("!r:x", "join").unwrap();
        store.insert_event(&message("$m", "text", "Dinner?", None)).unwrap();
        let (at, asked) = server();
        let client = Client::new(&at, "token");
        store.db.execute("UPDATE rooms SET network = 'signal'", []).unwrap();
        let logged_out = std::cell::Cell::new(false);
        let ready = |network: &str| if logged_out.get() { bail!("{network} is logged out") } else { Ok(()) };
        let r = Reacting { store: &store, client: &client, owner: "@owner:x", ready: &ready };
        let calls = || std::mem::take(&mut *asked.lock().unwrap());
        let shown = || {
            let reader = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
            let chat = reader.read_chat("!r:x", 9, None, None, None).unwrap();
            chat["messages"][0]["reactions"].as_array().into_iter().flatten().map(|x| x["emoji"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };

        std::fs::create_dir_all(dir.path().join("bridges/signal")).unwrap();
        assert!(r.react("!r:x", "$m", "👍").is_err(), "nothing known about this chat");
        store.set_reactions_allowed("!r:x", 1, None).unwrap();
        for no in ["", "ok", "👍 👍", "👍\n", &"👍".repeat(30)] {
            assert!(r.react("!r:x", "$m", no).is_err(), "{no:?}");
        }
        assert!(r.react("!r:x", "$other", "👍").is_err());
        assert!(calls().is_empty());

        r.react("!r:x", "$m", "👍").unwrap();
        assert_eq!(calls(), [r#"%21r%3Ax/send/m.reaction {"m.relates_to":{"event_id":"$m","key":"👍","rel_type":"m.annotation"}}"#]);
        assert_eq!(shown(), ["👍"], "at once, before any sync");
        r.react("!r:x", "$m", "👍").unwrap();
        assert!(calls().is_empty(), "it is there already");
        r.react("!r:x", "$m", "❤️").unwrap();
        assert_eq!(shown(), ["❤️"]);
        assert_eq!(calls().len(), 1);
        // Without a login neither goes out, and what is shown stays true.
        logged_out.set(true);
        assert_eq!(r.react("!r:x", "$m", "😂").unwrap_err().to_string(), "signal is logged out");
        assert!(r.take_back("!r:x", "$m", "❤️").is_err());
        assert_eq!((shown(), calls().len()), (vec!["❤️".to_string()], 0));
        logged_out.set(false);
        // The bridge hasn't said yet which of the two it has: both go. The
        // phone writes the heart without the sign for colour.
        r.take_back("!r:x", "$m", "❤").unwrap();
        assert_eq!(calls(), ["%21r%3Ax/redact/%24e0 {}", "%21r%3Ax/redact/%24e1 {}"]);
        assert!(shown().is_empty());
        // If the bridge ends now, it gets time for all of these. Meanwhile it gets no other.
        let has: Vec<String> = since(dir.path(), "signal", 0).into_iter().filter_map(|h| h.event).collect();
        assert_eq!(has, ["$e0", "$e1", "$e2", "$e3"]);
        let ends = at_the_bridge(dir.path(), "signal", For::One).unwrap();
        assert!(ends.is_some() && r.react("!r:x", "$m", "👍").unwrap_err().is::<Away>());
        assert!(calls().is_empty() && shown().is_empty());
        drop(ends);

        // Where one person can give several, each comes and goes alone.
        store.set_reactions_allowed("!r:x", 2, Some(&["👍".into(), "❤".into(), "🎉".into()])).unwrap();
        assert!(r.react("!r:x", "$m", "😂").is_err(), "not one of the chat's");
        r.react("!r:x", "$m", "👍").unwrap();
        r.react("!r:x", "$m", "❤️").unwrap();
        assert!(r.react("!r:x", "$m", "🎉").is_err(), "one too many");
        r.take_back("!r:x", "$m", "👍").unwrap();
        assert_eq!(shown(), ["❤️"]);
        assert_eq!(calls().len(), 3);

        // Nobody is there, so nothing was sent.
        let gone = Client::new("http://127.0.0.1:1", "token");
        let e = Reacting { client: &gone, ..r }.take_back("!r:x", "$m", "❤️").unwrap_err();
        assert!(e.to_string().ends_with("isn’t running right now. Try again in a moment"), "{e}");
        let r = Reacting { store: &store, client: &client, owner: "@owner:x", ready: &ready };

        // Nothing to react to.
        store.insert_event(&message("$lost", "text", "Hello?", None)).unwrap();
        store.insert_event(&message("$n", "notice", "⚠️ Your message was not bridged: timed out", Some("$lost"))).unwrap();
        store.insert_event(&message("$late", "text", "Hello?", None)).unwrap();
        store.insert_event(&message("$n2", "notice", "⚠️ Your message may not have been bridged: remote echo timed out", Some("$late"))).unwrap();
        store.insert_event(&message("$gone", "text", "Hello?", None)).unwrap();
        store.redact("$gone").unwrap();
        for lost in ["$lost", "$late"] {
            assert!(r.react("!r:x", lost, "👍").unwrap_err().to_string().contains("may not have arrived"));
        }
        assert!(r.react("!r:x", "$gone", "👍").unwrap_err().to_string().contains("deleted"));
        assert!(calls().is_empty());
    }
}
