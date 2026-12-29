//! Reacting to a message with an emoji, as the owner. Only the app does this:
//! a reaction is a message in the user's name, so there is no command and no
//! MCP tool for it.
//!
//! The server has the reaction first, then the index: the window shows it at
//! once instead of after the next sync. If the bridge can't pass it on, its
//! notice takes it out of the index again (`Store::reaction_failed`).

use anyhow::{bail, Result};
use rusqlite::OptionalExtension;

use crate::matrix::Client;
use crate::store::{Reaction, Store, FAILED};

/// Emojis are written with and without this sign that asks for the coloured
/// version; the networks don't agree. For comparing it doesn't count.
const COLOURED: char = '\u{fe0f}';

pub fn same(a: &str, b: &str) -> bool {
    a.chars().filter(|c| *c != COLOURED).eq(b.chars().filter(|c| *c != COLOURED))
}

/// A flag of a region or a family with skin tones is about this long.
const LONGEST: usize = 24;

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
        let odd = |c: char| c.is_ascii_alphabetic() || c.is_whitespace() || c.is_control();
        if emoji.is_empty() || emoji.chars().count() > LONGEST || emoji.chars().any(odd) {
            bail!("that is not an emoji");
        }
        let allowed = self.store.reactions_allowed(room)?;
        if allowed.each < 1 {
            bail!("this chat takes no reactions");
        }
        if allowed.only.is_some_and(|only| !only.iter().any(|o| same(o, emoji))) {
            bail!("this chat doesn’t take {emoji}");
        }
        self.there(room, message)?;
        let mine = self.mine(room, message)?;
        if mine.last().is_some_and(|(_, key)| same(key, emoji)) || (allowed.each > 1 && mine.iter().any(|(_, k)| same(k, emoji))) {
            return Ok(());
        }
        if allowed.each > 1 && mine.len() as i64 >= allowed.each {
            bail!("this chat takes {} reactions from you on one message", allowed.each);
        }
        self.ready(room)?;
        let id = self.client.react(room, message, emoji, &txn())?;
        self.store.insert_reaction(&Reaction {
            event_id: id,
            room_id: room.into(),
            target: message.into(),
            sender: self.owner.into(),
            key: emoji.into(),
            ts: jiff::Timestamp::now().as_millisecond(),
        })?;
        Ok(())
    }

    /// Takes it back. Where one person has one reaction, all of the user's go:
    /// while one is being changed there are two, and the bridge knows only one
    /// of them. It says nothing about the other.
    pub fn take_back(&self, room: &str, message: &str, emoji: &str) -> Result<()> {
        let one = self.store.reactions_allowed(room)?.each <= 1;
        let mut mine = self.mine(room, message)?;
        mine.retain(|(_, key)| one || same(key, emoji));
        if !mine.is_empty() {
            self.ready(room)?;
        }
        for (id, _) in mine {
            let redaction = self.client.redact(room, &id, &txn())?;
            self.store.take_back(&id, &redaction)?;
        }
        Ok(())
    }

    fn ready(&self, room: &str) -> Result<()> {
        let network: Option<String> =
            self.store.db.query_row("SELECT network FROM rooms WHERE room_id = ?1", [room], |r| r.get(0)).optional()?.flatten();
        network.map_or(Ok(()), |n| (self.ready)(&n))
    }

    /// Whether the network has this message, so that there is something to
    /// react to. About a reaction to one it doesn't have, a bridge stays silent.
    fn there(&self, room: &str, message: &str) -> Result<()> {
        let row: Option<(bool, bool)> = self
            .store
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
            None => bail!("no such message in this chat"),
            Some((true, _)) => bail!("the message was deleted"),
            Some((_, true)) => bail!("this message may not have arrived, so there is nothing to react to"),
            _ => Ok(()),
        }
    }

    /// The user's reactions to a message, oldest first.
    fn mine(&self, room: &str, message: &str) -> Result<Vec<(String, String)>> {
        let mut st = self
            .store
            .db
            .prepare_cached("SELECT event_id, key FROM reactions WHERE target = ?1 AND room_id = ?2 AND sender = ?3 ORDER BY rowid")?;
        let rows = st.query_map([message, room, self.owner], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

fn txn() -> String {
    format!("app{}", jiff::Timestamp::now().as_nanosecond())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Reader;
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

        // Where one person can give several, each comes and goes alone.
        store.set_reactions_allowed("!r:x", 2, Some(&["👍".into(), "❤".into(), "🎉".into()])).unwrap();
        assert!(r.react("!r:x", "$m", "😂").is_err(), "not one of the chat's");
        r.react("!r:x", "$m", "👍").unwrap();
        r.react("!r:x", "$m", "❤️").unwrap();
        assert!(r.react("!r:x", "$m", "🎉").is_err(), "one too many");
        r.take_back("!r:x", "$m", "👍").unwrap();
        assert_eq!(shown(), ["❤️"]);
        assert_eq!(calls().len(), 3);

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
