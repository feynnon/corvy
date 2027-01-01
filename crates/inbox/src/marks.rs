//! How far what you wrote got: sent, delivered, read. Two things say so: a read mark,
//! one per person and chat, which means everything up to there, and what a bridge says
//! about a single message. Neither is a message: no chat moves, counts as unread or
//! comes back for it. What nobody said stays unsaid, see `Marks::got`.
//! What each network tells: docs/research/2027-01-01-sent-delivered-read.md.

use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::matrix::Client;
use crate::store::Store;
use crate::sync::Indexer;

/// What a bridge says about one message; it needs `message_status_events`.
pub(crate) const STATUS: &str = "com.beeper.message_send_status";

/// How far one message got by itself. What is higher stays: a bridge may give a message
/// up and the network takes it after all.
#[derive(Clone, Copy, PartialEq)]
enum Got {
    /// It came from the network, so it was sent with another device. Whether it was
    /// delivered is known only since the bridge tells.
    Elsewhere = 1,
    Failed = 2,
    Sent = 3,
    Delivered = 4,
}

/// The read marks of a room's `m.receipt`: who, and up to which message. Those within a
/// thread say nothing about the chat.
fn read_marks(ev: &Value) -> Vec<(&str, &str)> {
    let mut marks = Vec::new();
    for (message, kinds) in ev["content"].as_object().into_iter().flatten().filter(|_| ev["type"] == "m.receipt") {
        for (user, mark) in kinds["m.read"].as_object().into_iter().flatten() {
            if mark["thread_id"].as_str().is_none_or(|t| t == "main") {
                marks.push((user.as_str(), message.as_str()));
            }
        }
    }
    marks
}

/// Since when a network's bridge tells about messages (ms).
fn since_key(network: &str) -> String {
    format!("status_since:{network}")
}

/// Whether more than "sent" can come of a message. Where not, "sent" would stand at each
/// one and look as if nobody had got it.
fn tells_more(network: &str, direct: bool) -> bool {
    match network {
        "slack" => false,
        "telegram" => direct,
        _ => true,
    }
}

impl Store {
    fn set_got(&self, message: &str, got: Got) -> Result<()> {
        self.db.prepare_cached(
            "INSERT INTO arrivals (event_id, got) VALUES (?1, ?2)
             ON CONFLICT(event_id) DO UPDATE SET got = excluded.got WHERE excluded.got > got",
        )?
        .execute(params![message, got as i64])?;
        Ok(())
    }
}

impl Indexer<'_> {
    /// What came into a room besides events: the newest mark of each person.
    pub(crate) fn apply_marks(&self, room: &str, r: &Value) -> Result<()> {
        for ev in r["ephemeral"]["events"].as_array().into_iter().flatten() {
            for (user, message) in read_marks(ev).into_iter().filter(|(user, _)| *user != self.owner) {
                self.store.db.prepare_cached(
                    "INSERT INTO marks (room_id, user_id, event_id) VALUES (?1, ?2, ?3)
                     ON CONFLICT(room_id, user_id) DO UPDATE SET event_id = excluded.event_id",
                )?
                .execute([room, user, message])?;
            }
        }
        Ok(())
    }

    /// What a bridge says about a message of yours, which may come after this one:
    /// history comes backwards.
    pub(crate) fn apply_status(&self, room: &str, ev: &Value) -> Result<()> {
        let c = &ev["content"];
        let Some(message) = c["m.relates_to"]["event_id"].as_str() else { return Ok(()) };
        let got = match c["status"].as_str() {
            Some("SUCCESS") if c["delivered_to_users"].as_array().is_some_and(|all| !all.is_empty()) => Got::Delivered,
            Some("SUCCESS") => Got::Sent,
            Some("FAIL_RETRIABLE" | "FAIL_PERMANENT") => Got::Failed,
            _ => return Ok(()),
        };
        self.store.set_got(message, got)?;
        if let (Some(network), Some(ts)) = (self.store.network(room)?, ev["origin_server_ts"].as_i64()) {
            let key = since_key(&network);
            let known = self.store.get_state(&key)?.and_then(|t| t.parse::<i64>().ok());
            if known.is_none_or(|t| ts < t) {
                self.store.set_state(&key, &ts.to_string())?;
            }
        }
        Ok(())
    }

    /// A message of yours that the network brought.
    pub(crate) fn note_elsewhere(&self, ev: &Value) -> Result<()> {
        match ev["event_id"].as_str() {
            Some(id) if ev["sender"] == *self.owner && ev["content"]["fi.mau.double_puppet_source"].is_string() => {
                self.store.set_got(id, Got::Elsewhere)
            }
            _ => Ok(()),
        }
    }

    /// The marks of all chats, once: an index from before it kept them only hears of new
    /// ones. `rooms` at a time, half a second for 40. True if there are more.
    pub fn fill_marks(&self, client: &Client, rooms: usize) -> Result<bool> {
        const KEY: &str = "marks";
        let done = self.store.get_state(KEY)?.unwrap_or_default();
        if done == "all" {
            return Ok(false);
        }
        let some: Vec<String> = {
            let mut st = self.store.db.prepare(&format!(
                "SELECT r.room_id FROM rooms r WHERE {} AND r.room_id > ?1 ORDER BY r.room_id LIMIT ?2",
                crate::query::A_CHAT_SQL
            ))?;
            let rows = st.query_map(params![done, rooms as i64], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        let Some(last) = some.last() else {
            self.store.set_state(KEY, "all")?;
            return Ok(false);
        };
        let nothing = json!({ "not_types": ["*"] });
        let filter = json!({
            "room": { "rooms": some, "timeline": { "limit": 1 }, "state": { "types": ["m.room.member"] } },
            "presence": nothing, "account_data": nothing,
        });
        let now = client.sync(None, 0, &filter.to_string())?;
        let tx = self.store.db.unchecked_transaction()?;
        for (room, r) in now["rooms"]["join"].as_object().into_iter().flatten().filter(|(room, _)| some.contains(room)) {
            for ev in ["state", "state_after"].iter().filter_map(|key| r[key]["events"].as_array()).flatten() {
                if ev["type"] == "m.room.member" {
                    self.apply_state(room, ev)?;
                }
            }
            self.apply_marks(room, r)?;
        }
        self.store.set_state(KEY, last)?;
        tx.commit()?;
        Ok(true)
    }

    /// A new index got them all with its first sync.
    pub(crate) fn has_all_marks(&self) -> Result<()> {
        self.store.set_state("marks", "all")
    }
}

/// Someone's read mark in a chat.
struct Mark {
    name: String,
    picture: Option<String>,
    /// Where it is: the time, and the row among those of the same time.
    at: (i64, i64),
    /// When they came into the chat.
    since: Option<i64>,
}

/// What is known in a chat about how far your messages got.
pub(crate) struct Marks {
    direct: bool,
    tells_more: bool,
    /// Since when the bridge tells about each message.
    told_since: Option<i64>,
    marks: Vec<Mark>,
}

impl Marks {
    pub(crate) fn of(store: &Store, owner: &str, room: &str) -> Result<Marks> {
        let (direct, network): (bool, Option<String>) = store
            .db
            .prepare_cached("SELECT is_dm, network FROM rooms WHERE room_id = ?1")?
            .query_row([room], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let network = network.unwrap_or_default();
        let mut st = store.db.prepare_cached(
            "SELECT COALESCE(u.display_name, m.user_id), u.avatar, e.ts, e.rowid, u.since
             FROM marks m JOIN events e ON e.event_id = m.event_id JOIN rooms r ON r.room_id = m.room_id
             LEFT JOIN members u ON u.room_id = m.room_id AND u.user_id = m.user_id
             WHERE m.room_id = ?1 AND m.user_id NOT IN (?2, COALESCE(r.bridge_bot, '')) ORDER BY 1 COLLATE NOCASE",
        )?;
        let marks = st.query_map([room, owner], |r| {
            Ok(Mark { name: r.get(0)?, picture: r.get(1)?, at: (r.get(2)?, r.get(3)?), since: r.get(4)? })
        })?;
        Ok(Marks {
            direct,
            tells_more: tells_more(&network, direct),
            told_since: store.get_state(&since_key(&network))?.and_then(|t| t.parse().ok()),
            marks: marks.collect::<Result<_, _>>()?,
        })
    }

    /// Who has read what was written there. In a group only those who were in it by then:
    /// a mark says nothing about what somebody never got to see.
    fn readers(&self, at: (i64, i64)) -> impl Iterator<Item = &Mark> {
        self.marks.iter().filter(move |m| m.at >= at && (self.direct || m.since.is_some_and(|since| since <= at.0)))
    }

    /// Adds to a message of yours how far it got, as far as somebody said so: `got` is
    /// waiting, sent, delivered, read or failed, and `readers` says in a group how many
    /// have read it. Without `got` it isn't known: the message is from before the bridge
    /// told, or the network doesn't.
    pub(crate) fn add_to(&self, m: &mut Value, store: &Store, owner: &str, id: &str) -> Result<()> {
        let row: Option<(i64, i64, Option<i64>, bool)> = store
            .db
            .prepare_cached(
                "SELECT e.ts, e.rowid, a.got, e.txn IS NOT NULL FROM events e LEFT JOIN arrivals a ON a.event_id = e.event_id
                 WHERE e.event_id = ?1 AND e.sender = ?2 AND e.redacted = 0",
            )?
            .query_row([id, owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        let Some((ts, row, got, from_here)) = row else { return Ok(()) };
        let is = |one: Got| got == Some(one as i64);
        let told = self.told_since.is_some_and(|since| since <= ts);
        let readers = self.readers((ts, row)).count();
        let word = if is(Got::Failed) {
            "failed"
        } else if readers > 0 {
            "read"
        } else if !self.tells_more {
            return Ok(());
        } else if is(Got::Delivered) {
            "delivered"
        } else if is(Got::Sent) || told && is(Got::Elsewhere) {
            "sent"
        } else if told && from_here {
            "waiting"
        } else {
            return Ok(());
        };
        m["got"] = json!(word);
        if word == "read" && !self.direct {
            m["readers"] = json!(readers);
        }
        Ok(())
    }

    /// Who has read a message: name and picture.
    pub(crate) fn read_by(&self, at: (i64, i64)) -> Vec<Value> {
        let one = |m: &Mark| {
            let mut who = json!({ "name": m.name });
            if let Some(p) = &m.picture {
                who["picture"] = json!(p);
            }
            who
        };
        self.readers(at).map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{ChatFilter, Reader};

    const ME: &str = "@owner:x";
    const BOT: &str = "@whatsappbot:x";

    /// A chat as the syncs bring it.
    struct Chat {
        store: Store,
        _dir: tempfile::TempDir,
    }

    impl Chat {
        fn new(network: &str, people: &[&str], direct: bool) -> Chat {
            let dir = tempfile::tempdir().unwrap();
            let chat = Chat { store: Store::open(&dir.path().join("i.sqlite")).unwrap(), _dir: dir };
            let mut state = vec![json!({"type":"m.bridge","state_key":"b","content":{"protocol":{"id":network},"bridgebot":BOT}})];
            state.extend([ME, BOT].iter().chain(people).map(|who| joined(who, 1000)));
            let account = if direct { json!({"events":[{"type":"m.direct","content":{(people[0]):["!c:x"]}}]}) } else { json!({}) };
            chat.sync(json!({"account_data": account, "rooms":{"join":{"!c:x":{"state":{"events":state}}}}}));
            chat
        }

        fn sync(&self, mut resp: Value) {
            resp["next_batch"] = json!("s");
            Indexer { store: &self.store, owner: ME.into() }.apply_sync(&resp).unwrap();
        }

        fn come(&self, events: Value) {
            self.sync(json!({"rooms":{"join":{"!c:x":{"timeline":{"events":events}}}}}));
        }

        fn mark(&self, content: Value) {
            self.sync(json!({"rooms":{"join":{"!c:x":{"ephemeral":{"events":[{"type":"m.receipt","content":content}]}}}}}));
        }

        fn reads(&self, who: &str, message: &str) {
            self.mark(json!({(message):{"m.read":{(who):{"ts":1}}}}));
        }

        fn reader(&self, window: bool) -> Reader<'_> {
            Reader { store: &self.store, owner: ME.into(), blocked: Default::default(), pictures: window }
        }

        /// How far each message got, in order; "-" if it isn't known.
        fn got(&self) -> String {
            let chat = self.reader(true).read_chat("!c:x", 50, None, None, None).unwrap();
            let one = |m: &Value| match (&m["got"], &m["readers"]) {
                (Value::String(got), Value::Null) => got.clone(),
                (Value::String(got), n) => format!("{got} {n}"),
                _ => "-".into(),
            };
            chat["messages"].as_array().unwrap().iter().map(one).collect::<Vec<_>>().join(", ")
        }

        /// What decides where a chat stands and whether it is new.
        fn place(&self) -> Value {
            let chats = self.reader(true).list_chats(&ChatFilter { limit: 9, ..Default::default() }).unwrap();
            json!([chats[0]["unread"], chats[0]["ts"], chats[0]["state"], chats[0]["last_message"]["text"]])
        }
    }

    fn joined(who: &str, ts: i64) -> Value {
        json!({"type":"m.room.member","state_key":who,"origin_server_ts":ts,"content":{"membership":"join","displayname":who[1..4].to_uppercase()}})
    }

    fn says(id: &str, who: &str, ts: i64) -> Value {
        let mut ev = json!({"type":"m.room.message","event_id":id,"sender":who,"origin_server_ts":ts,"content":{"msgtype":"m.text","body":id}});
        if who == ME {
            ev["unsigned"] = json!({"transaction_id": format!("number of {id}")});
        }
        ev
    }

    fn from_the_phone(id: &str, ts: i64) -> Value {
        let mut ev = says(id, ME, ts);
        ev["unsigned"] = json!({});
        ev["content"]["fi.mau.double_puppet_source"] = json!("mautrix-whatsapp");
        ev
    }

    fn status(message: &str, ts: i64, status: &str, delivered: &[&str]) -> Value {
        json!({"type":STATUS,"event_id":format!("{message} {ts}"),"sender":BOT,"origin_server_ts":ts,"content":{
            "m.relates_to":{"rel_type":"m.reference","event_id":message},"network":"whatsapp","status":status,
            "delivered_to_users":if delivered.is_empty() { Value::Null } else { json!(delivered) }}})
    }

    #[test]
    fn a_message_is_sent_then_delivered_then_read() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([says("$1", ME, 2000)]));
        assert_eq!(c.got(), "-", "no bridge has ever said anything");
        c.come(json!([status("$1", 2500, "SUCCESS", &[])]));
        assert_eq!(c.got(), "sent");
        c.come(json!([says("$2", ME, 3000), says("$a", "@ada:x", 3100)]));
        assert_eq!(c.got(), "sent, waiting, -", "the next one is on its way; what others write has none");
        c.come(json!([status("$1", 3500, "SUCCESS", &["@ada:x"]), status("$2", 3600, "SUCCESS", &[])]));
        assert_eq!(c.got(), "delivered, sent, -");
        c.reads("@ada:x", "$1");
        assert_eq!(c.got(), "read, sent, -");
        c.reads("@ada:x", "$2");
        assert_eq!(c.got(), "read, read, -", "a mark counts for all before it");
        let list = c.reader(true).list_chats(&ChatFilter { limit: 9, ..Default::default() }).unwrap();
        assert!(list[0]["last_message"].get("got").is_none(), "the last one is hers");
    }

    #[test]
    fn nothing_moves_when_a_mark_or_a_status_comes() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([says("$a", "@ada:x", 1500), says("$1", ME, 2000)]));
        c.store.put(&["!c:x".into()], crate::store::Put::Settle, 2100).unwrap();
        let before = c.place();
        assert_eq!(before[2], "settled");
        c.come(json!([status("$1", 9000, "SUCCESS", &[]), status("$1", 9100, "SUCCESS", &["@ada:x"])]));
        c.reads("@ada:x", "$1");
        assert_eq!(c.place(), before);
        assert_eq!(c.got(), "-, read");
        let count: i64 = c.store.db.query_row("SELECT count(*) FROM events", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 2, "a status is no message");
    }

    #[test]
    fn what_nobody_said_is_not_claimed() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        // From before the bridge told, one of them written on the phone.
        c.come(json!([says("$1", ME, 2000), from_the_phone("$2", 2100), says("$3", ME, 2200)]));
        assert_eq!(c.got(), "-, -, -");
        c.come(json!([says("$4", ME, 3000), status("$4", 3100, "SUCCESS", &[]), from_the_phone("$5", 3200)]));
        assert_eq!(c.got(), "-, -, -, sent, sent", "what comes from the network was sent");
        c.reads("@ada:x", "$2");
        assert_eq!(c.got(), "read, read, -, sent, sent");
        c.come(json!([status("$5", 3300, "SUCCESS", &["@ada:x"]), status("$5", 3400, "PENDING", &[])]));
        assert_eq!(c.got(), "read, read, -, sent, delivered");
    }

    #[test]
    fn marks_of_yours_of_the_bridge_and_in_threads_say_nothing() {
        let c = Chat::new("signal", &["@ada:x"], true);
        c.come(json!([says("$1", ME, 2000)]));
        c.mark(json!({"$1":{"m.read":{(ME):{"ts":1}, (BOT):{"ts":1}, "@ada:x":{"ts":1,"thread_id":"$1"}}}}));
        assert_eq!(c.got(), "-");
        c.mark(json!({"$1":{"m.read.private":{"@ada:x":{"ts":1}}}}));
        assert_eq!(c.got(), "-");
        c.mark(json!({"$1":{"m.read":{"@ada:x":{"ts":1,"thread_id":"main"}}}}));
        assert_eq!(c.got(), "read");
    }

    #[test]
    fn a_group_says_how_many_have_read_it_and_who() {
        let c = Chat::new("whatsapp", &["@ada:x", "@ben:x", "@mia:x"], false);
        c.come(json!([says("$1", ME, 2000), says("$2", ME, 3000), status("$2", 3100, "SUCCESS", &[])]));
        c.reads("@ada:x", "$1");
        c.reads("@ben:x", "$2");
        assert_eq!(c.got(), "read 2, read 1");
        let who = |message: &str| {
            let all = c.reader(true).read_by("!c:x", message).unwrap();
            all.iter().map(|w| w["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!((who("$1"), who("$2")), (vec!["ADA".into(), "BEN".into()], vec!["BEN".to_string()]));
        // Who comes later hasn't read what was there before. A new name is no coming.
        c.come(json!([joined("@zoe:x", 5000), joined("@mia:x", 5000), says("$3", ME, 6000)]));
        c.reads("@zoe:x", "$3");
        c.reads("@mia:x", "$3");
        assert_eq!(c.got(), "read 3, read 2, read 2");
        // Who left and came back wasn't there in between.
        let left = json!({"type":"m.room.member","state_key":"@ben:x","origin_server_ts":6500,"content":{"membership":"leave"}});
        c.come(json!([left, says("$4", ME, 7000), joined("@ben:x", 8000), says("$5", ME, 9000)]));
        c.reads("@ben:x", "$5");
        assert_eq!(c.got().split(", ").skip(3).collect::<Vec<_>>(), ["waiting", "read 1"]);
    }

    #[test]
    fn a_failed_message_is_not_read_by_a_later_mark_and_may_arrive_after_all() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([says("$1", ME, 2000), status("$1", 2100, "FAIL_RETRIABLE", &[]), says("$2", ME, 3000), status("$2", 3100, "SUCCESS", &[])]));
        c.reads("@ada:x", "$2");
        assert_eq!(c.got(), "failed, read");
        c.come(json!([status("$1", 4000, "SUCCESS", &[])]));
        assert_eq!(c.got(), "read, read");
        c.come(json!([status("$1", 4100, "FAIL_PERMANENT", &[])]));
        assert_eq!(c.got(), "read, read", "what got there stays there");
    }

    /// Where a network never says more than "sent", it isn't shown: it would look as if
    /// nobody had got it. That something wasn't sent is.
    #[test]
    fn a_network_that_only_knows_sent_says_only_what_failed() {
        for (network, direct, want) in [("slack", true, "-, failed, -"), ("telegram", false, "-, failed, -"), ("telegram", true, "sent, failed, waiting")] {
            let c = Chat::new(network, &["@ada:x"], direct);
            c.come(json!([says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), says("$2", ME, 3000), status("$2", 3100, "FAIL_PERMANENT", &[]), says("$3", ME, 4000)]));
            assert_eq!(c.got(), want, "{network}");
        }
    }

    /// History comes backwards, and a mark or a status before its message.
    #[test]
    fn the_order_in_which_it_comes_does_not_matter() {
        let all = [says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), status("$1", 2200, "SUCCESS", &["@ada:x"]), says("$2", ME, 3000), status("$2", 3100, "SUCCESS", &[])];
        for backwards in [false, true] {
            let c = Chat::new("whatsapp", &["@ada:x"], true);
            let mut events = all.to_vec();
            if backwards {
                events.reverse();
            }
            for ev in events {
                c.come(json!([ev]));
            }
            assert_eq!(c.got(), "delivered, sent", "backwards: {backwards}");
        }
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.reads("@ada:x", "$1");
        c.come(json!([says("$1", ME, 2000)]));
        assert_eq!(c.got(), "read");
    }

    #[test]
    fn a_deleted_message_says_nothing_and_agents_hear_nothing_yet() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), says("$2", ME, 3000), status("$2", 3100, "SUCCESS", &[])]));
        let said = |window: bool| {
            let r = c.reader(window);
            let list = r.list_chats(&ChatFilter { limit: 9, ..Default::default() }).unwrap();
            format!("{list} {}", r.read_chat("!c:x", 9, None, None, None).unwrap()).matches("\"got\"").count()
        };
        assert_eq!((said(true), said(false)), (3, 0));
        c.come(json!([{"type":"m.room.redaction","event_id":"$r","sender":ME,"origin_server_ts":4000,"redacts":"$2"}]));
        assert_eq!(c.got(), "sent, -");
    }

    #[test]
    fn an_index_from_before_gets_the_column_and_asks_for_the_marks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let st = Store::open(&path).unwrap();
        st.ensure_room("!c:x", "join").unwrap();
        st.set_member("!c:x", "@ada:x", Some("Ada"), Some("join"), None).unwrap();
        st.db.execute_batch("ALTER TABLE members DROP COLUMN since; DROP TABLE marks; DROP TABLE arrivals;").unwrap();
        drop(st);
        let st = Store::open(&path).unwrap();
        let since = || st.db.query_row("SELECT since FROM members", [], |r| r.get::<_, Option<i64>>(0)).unwrap();
        assert_eq!(since(), None, "then nobody in a group counts as a reader");
        for (ts, want) in [(5000, 5000), (6000, 5000)] {
            st.set_member("!c:x", "@ada:x", Some("Ada"), Some("join"), None).unwrap();
            st.set_since("!c:x", "@ada:x", ts).unwrap();
            assert_eq!(since(), Some(want));
        }
    }
}
