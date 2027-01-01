//! How far what you wrote got: sent, delivered, read. Two things say so: a read mark,
//! one per person and chat, which means everything up to there, and what a bridge says
//! about a single message. Neither is a message: no chat moves, counts as unread or
//! comes back for it. What nobody said stays unsaid, see `Marks::add_to`.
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

/// Nothing that should have been said was missed from here on (ms), see `after_a_gap`.
const COMPLETE_SINCE: &str = "status_complete_since";
/// Up to where this has heard what the server had: the `next_batch` of then.
pub(crate) const HEARD: &str = "marks_heard";
/// How far `fill_marks` is: the last room, or "all".
const FILLED: &str = "marks";

/// For so long a message of which the bridge has said nothing is on its way. After that
/// nobody knows: perhaps somebody has told the bridge to say nothing any more.
const ON_ITS_WAY: i64 = 24 * 3600 * 1000;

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

    /// Before each round. A version that knows nothing of all this may have gone on with the
    /// index meanwhile, and passed it over. Then the marks are asked for again, and a
    /// message from before `now` counts as sent or on its way only if the bridge said so.
    pub(crate) fn after_a_gap(&self, now: i64) -> Result<()> {
        let here = self.get_state("next_batch")?;
        if here.is_none() || here == self.get_state(HEARD)? {
            return Ok(());
        }
        let tx = self.db.unchecked_transaction()?;
        self.set_state(FILLED, "")?;
        self.set_state(COMPLETE_SINCE, &now.to_string())?;
        // Somebody may have left and come back.
        self.db.execute("UPDATE members SET since = NULL WHERE since IS NOT NULL", [])?;
        self.set_state(HEARD, &here.unwrap_or_default())?;
        tx.commit()?;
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
        let done = self.store.get_state(FILLED)?.unwrap_or_default();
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
            self.store.set_state(FILLED, "all")?;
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
        self.store.set_state(FILLED, last)?;
        tx.commit()?;
        Ok(true)
    }

    /// A new index got them all with its first sync.
    pub(crate) fn has_all_marks(&self) -> Result<()> {
        self.store.set_state(FILLED, "all")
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
    /// Since when the bridge tells about each message, as far as this has heard it all.
    told_since: Option<i64>,
    now: i64,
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
        let time = |key: &str| Ok::<_, anyhow::Error>(store.get_state(key)?.and_then(|t| t.parse::<i64>().ok()));
        let complete = time(COMPLETE_SINCE)?.unwrap_or_default();
        Ok(Marks {
            direct,
            tells_more: tells_more(&network, direct),
            told_since: time(&since_key(&network))?.map(|t| t.max(complete)),
            now: jiff::Timestamp::now().as_millisecond(),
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
        } else if told && from_here && self.now - ts < ON_ITS_WAY {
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

    /// The times in these tests count from an hour ago.
    fn at(ts: i64) -> i64 {
        static START: std::sync::LazyLock<i64> = std::sync::LazyLock::new(|| jiff::Timestamp::now().as_millisecond() - 3600 * 1000);
        *START + ts
    }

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
        json!({"type":"m.room.member","state_key":who,"origin_server_ts":at(ts),"content":{"membership":"join","displayname":who[1..4].to_uppercase()}})
    }

    fn says(id: &str, who: &str, ts: i64) -> Value {
        let mut ev = json!({"type":"m.room.message","event_id":id,"sender":who,"origin_server_ts":at(ts),"content":{"msgtype":"m.text","body":id}});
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
        json!({"type":STATUS,"event_id":format!("{message} {ts}"),"sender":BOT,"origin_server_ts":at(ts),"content":{
            "m.relates_to":{"rel_type":"m.reference","event_id":message},"network":"whatsapp","status":status,
            "delivered_to_users":if delivered.is_empty() { Value::Null } else { json!(delivered) }}})
    }

    /// A server that has these answers, one after the other, and what it was asked.
    fn server_with(answers: Vec<Value>) -> (Client, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", server.local_addr().unwrap()), "token");
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let notes = asked.clone();
        std::thread::spawn(move || {
            for (answer, conn) in answers.iter().zip(server.incoming()) {
                let mut conn = BufReader::new(conn.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    conn.read_line(&mut head).unwrap();
                }
                notes.lock().unwrap().push(head.lines().next().unwrap().to_string());
                let body = answer.to_string();
                write!(conn.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        (client, asked)
    }

    /// Without what an address makes of other characters.
    fn plain(text: &str) -> String {
        let (mut bytes, mut rest) = (Vec::new(), text.as_bytes());
        while let Some((&b, more)) = rest.split_first() {
            let hex = (b == b'%').then(|| u8::from_str_radix(std::str::from_utf8(&more[..2]).unwrap(), 16).unwrap());
            bytes.push(hex.unwrap_or(if b == b'+' { b' ' } else { b }));
            rest = if hex.is_some() { &more[2..] } else { more };
        }
        String::from_utf8(bytes).unwrap()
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
        c.store.put(&["!c:x".into()], crate::store::Put::Settle, at(2100)).unwrap();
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
        let left = json!({"type":"m.room.member","state_key":"@ben:x","origin_server_ts":at(6500),"content":{"membership":"leave"}});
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
        c.come(json!([{"type":"m.room.redaction","event_id":"$r","sender":ME,"origin_server_ts":at(4000),"redacts":"$2"}]));
        assert_eq!(c.got(), "sent, -");
    }

    /// A version from before all this goes on with the index for a while, and this one
    /// comes back: nothing is claimed of what it didn't hear.
    #[test]
    fn what_an_older_version_passed_over_is_asked_for_or_not_claimed() {
        let c = Chat::new("whatsapp", &["@ada:x", "@ben:x"], false);
        let get = |key: &str| c.store.get_state(key).unwrap();
        c.come(json!([says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), says("$2", ME, 3000)]));
        c.reads("@ada:x", "$1");
        c.store.set_state(FILLED, "all").unwrap();
        c.store.after_a_gap(at(3500)).unwrap();
        assert_eq!((c.got().as_str(), get(FILLED).as_deref()), ("read 1, waiting", Some("all")), "there was none");

        // It stores messages, and passes over what else came, as Ben who left and came back.
        let heard = get(HEARD).unwrap();
        c.come(json!([says("$3", ME, 4000), from_the_phone("$4", 4100)]));
        c.store.db.execute("DELETE FROM arrivals WHERE event_id = '$4'", []).unwrap();
        c.store.set_state("next_batch", "from the older one").unwrap();
        c.store.set_state(HEARD, &heard).unwrap();
        assert_eq!(c.got(), "read 1, waiting, waiting, -");

        c.store.after_a_gap(at(5000)).unwrap();
        assert_eq!(c.got(), "sent, -, -, -", "nobody knows what became of them");
        assert_eq!(get(FILLED).as_deref(), Some(""), "the marks come again");
        let since: i64 = c.store.db.query_row("SELECT count(since) FROM members", [], |r| r.get(0)).unwrap();
        assert_eq!(since, 0);
        // Once, and what comes from now on is known again; of before, what somebody says.
        c.store.set_state(FILLED, "all").unwrap();
        c.store.after_a_gap(at(6000)).unwrap();
        c.come(json!([status("$3", 6100, "SUCCESS", &["@ada:x"]), says("$5", ME, 6200), status("$1", 1900, "SUCCESS", &[])]));
        c.store.after_a_gap(at(7000)).unwrap();
        assert_eq!((c.got().as_str(), get(FILLED).as_deref()), ("sent, -, delivered, -, waiting", Some("all")));
    }

    #[test]
    fn a_message_nobody_speaks_of_is_not_on_its_way_for_ever() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        let long_ago = -ON_ITS_WAY;
        c.come(json!([status("$0", long_ago, "SUCCESS", &[]), says("$1", ME, long_ago + 1000), says("$2", ME, 2000)]));
        assert_eq!(c.got(), "-, waiting");
    }

    /// Hundreds at once, as after a night without the bridge: in one sync, with a gap in
    /// it, and backwards from the history.
    #[test]
    fn hundreds_at_once_move_nothing_either() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        let mut all: Vec<Value> = (0..300).map(|n| says(&format!("${n}"), ME, 2000 + n)).collect();
        all.push(says("$a", "@ada:x", 2500));
        c.sync(json!({"rooms":{"join":{"!c:x":{"timeline":{"events":all},"unread_notifications":{"notification_count":1}}}}}));
        let whole = || {
            let st = &c.store.db;
            let all = |sql: &str| {
                let mut st = st.prepare(sql).unwrap();
                let n = st.column_count();
                let rows = st.query_map([], |r| (0..n).map(|i| r.get::<_, rusqlite::types::Value>(i)).collect::<Result<Vec<_>, _>>()).unwrap();
                rows.map(|r| format!("{:?}", r.unwrap())).collect::<Vec<_>>()
            };
            [all("SELECT * FROM rooms"), all("SELECT * FROM places"), all("SELECT * FROM events ORDER BY event_id"), vec![c.place().to_string()]]
        };
        for put in [crate::store::Put::Front, crate::store::Put::Settle] {
            c.store.put(&["!c:x".into()], put, at(2600)).unwrap();
            let before = whole();
            let told: Vec<Value> = (0..300).flat_map(|n| [status(&format!("${n}"), 9000 + n, "SUCCESS", &[]), status(&format!("${n}"), 9500 + n, "SUCCESS", &["@ada:x"])]).collect();
            c.come(json!(told));
            c.reads("@ada:x", "$299");
            assert_eq!(whole(), before);
            // With more than a sync holds; what is older comes from the history.
            c.sync(json!({"rooms":{"join":{"!c:x":{"timeline":{"events":told[500..],"limited":true,"prev_batch":"p"}}}}}));
            assert_eq!(c.store.get_state("gap:!c:x").unwrap().as_deref(), Some("p"));
            let history = server_with(vec![json!({"chunk": told[..500].iter().rev().collect::<Vec<_>>()})]);
            Indexer { store: &c.store, owner: ME.into() }.backfill(&history.0, 50).unwrap();
            assert_eq!(whole(), before);
        }
        let got: (i64, i64) = c.store.db.query_row("SELECT count(*), min(got) FROM arrivals", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(got, (300, Got::Delivered as i64), "one row for each message, however often it is told");
    }

    /// The marks from before come from the user's own server, in parts, and by nothing but
    /// reading. No network is asked for anything.
    #[test]
    fn marks_are_only_read_and_only_from_the_server() {
        let c = Chat::new("signal", &["@ada:x"], true);
        for n in 0..4 {
            c.store.db.execute("INSERT INTO rooms (room_id, membership, network) SELECT ?1, membership, network FROM rooms WHERE room_id = '!c:x'", [format!("!d{n}:x")]).unwrap();
        }
        let chats = c.store.db.query_row(&format!("SELECT count(*) FROM rooms r WHERE {}", crate::query::A_CHAT_SQL), [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(chats, 5);
        c.come(json!([says("$1", ME, 2000)]));
        let answer = json!({"next_batch":"another","rooms":{"join":{
            "!c:x":{"timeline":{"events":[says("$2", "@ada:x", 3000)]},"unread_notifications":{"notification_count":7},
                "ephemeral":{"events":[{"type":"m.receipt","content":{"$1":{"m.read":{"@ada:x":{"ts":1}}}}}]}},
            "!nobody-asked:x":{"ephemeral":{"events":[{"type":"m.receipt","content":{"$1":{"m.read":{"@ada:x":{"ts":1}}}}}]}}}}});
        let before = c.place();
        let (client, asked) = server_with(vec![answer.clone(), answer.clone(), answer]);
        let ix = Indexer { store: &c.store, owner: ME.into() };
        assert!(ix.fill_marks(&client, 2).unwrap());
        // Cut off: the next one goes on with the next two.
        let gone = Client::new("http://127.0.0.1:1", "token");
        assert!(ix.fill_marks(&gone, 2).is_err());
        assert!(ix.fill_marks(&client, 2).unwrap() && ix.fill_marks(&client, 2).unwrap());
        assert!(!ix.fill_marks(&client, 2).unwrap() && !ix.fill_marks(&client, 2).unwrap());

        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 3, "nothing more once all are in");
        let mut rooms = Vec::new();
        for line in asked.iter() {
            assert!(line.starts_with("GET /_matrix/client/v3/sync?") && !line.contains("since="), "{line}");
            let filter = line.split_once("filter=").unwrap().1.split([' ', '&']).next().unwrap();
            let filter: Value = serde_json::from_str(&plain(filter)).unwrap();
            rooms.extend(filter["room"]["rooms"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_string()));
        }
        assert_eq!(rooms, ["!c:x", "!d0:x", "!d1:x", "!d2:x", "!d3:x"], "each once");
        assert_eq!(c.got(), "read", "and of the rest of the answer nothing counts");
        assert_eq!((c.place(), c.store.get_state("next_batch").unwrap().as_deref()), (before, Some("s")));
        let marks: i64 = c.store.db.query_row("SELECT count(*) FROM marks", [], |r| r.get(0)).unwrap();
        assert_eq!(marks, 1);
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
