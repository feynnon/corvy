//! How far what you wrote got: sent, delivered, read. Two things say so: a read mark,
//! one per person and chat, which means everything up to there, and what a bridge says
//! about a single message. Neither is a message: no chat moves, counts as unread or
//! comes back for it. What nobody said stays unsaid, see `Marks::add_to`.
//! What each network tells: docs/research/2027-01-01-sent-delivered-read.md.

use anyhow::{bail, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::handed::{hands_over, Handed};
use crate::matrix::Client;
use crate::store::Store;
use crate::sync::Indexer;

/// What a bridge says about one message; it needs `message_status_events`.
pub(crate) const STATUS: &str = "com.beeper.message_send_status";

/// How far one message got by itself. What is higher stays: a bridge may give a message
/// up and the network takes it after all.
#[derive(Clone, Copy, PartialEq)]
enum Got {
    /// Its bridge gave up, and says nothing about how sure it is: it says the same where no
    /// answer came back.
    Unsure = -1,
    /// Its bridge was ended while it had it. Nobody will say what became of it.
    Lost = 0,
    /// It came from the network, so it was sent with another device. Whether it was
    /// delivered is known only since the bridge tells.
    Elsewhere = 1,
    /// Its bridge gave up for good. Whether the network has it says its line.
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

/// Whether your messages in such a chat say how far they got, so that the window keeps room
/// for it from the start. Not before the network's bridge has told about a first one.
pub(crate) fn shown(store: &Store, network: &str, direct: bool) -> Result<bool> {
    Ok(tells_more(network, direct) && store.get_state(&since_key(network))?.is_some())
}

/// That a bridge writes "was not" isn't enough: Signal's, WhatsApp's, LinkedIn's and Messenger's
/// send a message again by themselves when the connection breaks off, and then write so of a
/// no that only the last try got. An earlier one may have arrived. So only these count, in
/// small letters: what a bridge finds before it gives anything to its network, and Slack's
/// own no, as that bridge doesn't try twice. words.js has the same list.
const NEVER_WENT: [&str; 21] = [
    // Nobody was there, or the login has ended.
    "not connected to ", "re not logged in", "relogin", "log in again", "logged out of signal", "log in to facebook again",
    // It couldn't be made ready, or the network has no such thing.
    "too large", "too long", "supported", "not support", "failed to convert ", "failed to prepare ", "failed to download media", "failed to reupload media",
    // Not in this chat.
    "only admins can ", "only community admins can ", "permission to do that in this signal group",
    "access to this slack channel", "this slack channel is archived", "permission to do that on slack", "rate limited by slack",
];

/// Whether a bridge's line says for sure that its network hasn't got the message.
pub(crate) fn is_sure(line: &str) -> bool {
    let line = line.to_lowercase();
    !line.contains(" may not have ") && NEVER_WENT.iter().any(|why| line.contains(why))
}

/// What the bridge wrote below a message of yours that it couldn't send: "⚠️ Your message
/// was not bridged: …", or "may not have been" if nothing came back in time. 1 if it is sure
/// each time that the network hasn't got it (`is_sure`), else 0. Needs `events e`.
fn given_up() -> String {
    let never_went = NEVER_WENT.map(|why| format!("n.body LIKE '%{why}%'")).join(" OR ");
    format!("(SELECT min(n.body LIKE '⚠️ Your message was not %' AND ({never_went})) FROM events n JOIN rooms b ON b.room_id = n.room_id AND b.bridge_bot = n.sender
        WHERE n.reply_to = e.event_id AND n.kind = 'notice' AND n.body LIKE '{LINE}')")
}

/// A bridge's line about a message of yours, and not about a reaction to it or a vote in it.
pub(crate) const LINE: &str = "⚠️ Your message % bridged%";

/// Telegram's bridge writes no line, and gives up for good only before it has sent anything.
/// All others write one in the next moment, and only that says how sure it is.
const SILENT: &str = "telegram";

/// What is said of a message that the network has.
const ARRIVED: [Got; 3] = [Got::Elsewhere, Got::Sent, Got::Delivered];

fn is(event: &str, got: &[Got]) -> String {
    let got = got.iter().map(|got| (*got as i64).to_string()).collect::<Vec<_>>().join(", ");
    format!("EXISTS (SELECT 1 FROM arrivals a WHERE a.event_id = {event} AND a.got IN ({got}))")
}

/// Whether the network has the message with this id, as far as its bridge said.
pub(crate) fn arrived(event: &str) -> String {
    is(event, &ARRIVED)
}

/// Whether nobody but you has ever had this message: the network refused it. The same as
/// "failed" in `Marks::add_to`. Needs `events e`.
pub(crate) fn nobody_had_it() -> String {
    let silent = format!("(SELECT s.network IS '{SILENT}' FROM rooms s WHERE s.room_id = e.room_id)");
    format!("(NOT {} AND COALESCE({}, {} AND {silent}))", arrived("e.event_id"), given_up(), is("e.event_id", &[Got::Failed]))
}

/// It may have arrived. The window has words for this.
#[derive(Debug)]
pub struct MaybeGone;

impl std::fmt::Display for MaybeGone {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("maybe-gone")
    }
}

impl std::error::Error for MaybeGone {}

/// Takes a message out of its chat that the network refused. Nobody else has it, and its
/// bridge doesn't know it, so nothing is deleted anywhere but here. One that may have arrived
/// stays (`MaybeGone`): its bridge would delete it for everybody. One that is out already is
/// fine: then only the answer was lost the last time.
pub fn take_out(store: &Store, client: &Client, owner: &str, room: &str, message: &str) -> Result<()> {
    let out = "SELECT 1 FROM events WHERE event_id = ?1 AND room_id = ?2 AND sender = ?3 AND redacted = 1";
    if store.db.prepare_cached(out)?.exists([message, room, owner])? {
        return Ok(());
    }
    let mut m = json!({});
    Marks::of(store, owner, room)?.add_to(&mut m, message)?;
    if m["got"] != "failed" {
        bail!(MaybeGone);
    }
    let number = format!("{message}-out");
    hands_over(store, room, &number, || client.redact(room, message, &number))?;
    Ok(())
}

/// What a bridge hasn't spoken of for so many milliseconds hangs, and isn't waited for.
pub(crate) const LONG: i64 = 600_000;

impl Store {
    fn set_got(&self, message: &str, got: Got) -> Result<()> {
        self.db.prepare_cached(
            "INSERT INTO arrivals (event_id, got) VALUES (?1, ?2)
             ON CONFLICT(event_id) DO UPDATE SET got = excluded.got WHERE excluded.got > got",
        )?
        .execute(params![message, got as i64])?;
        Ok(())
    }

    /// Up to where someone has read a chat. It only goes forward: a mark for an older
    /// message may come late. One at a message that isn't here yet stays beside the newest
    /// that is.
    fn set_mark(&self, room: &str, user: &str, message: &str, owner: &str) -> Result<()> {
        self.db.prepare_cached("INSERT OR IGNORE INTO marks (room_id, user_id, event_id) VALUES (?1, ?2, ?3)")?.execute([room, user, message])?;
        self.got_its_own_mark(room, message, owner)?;
        self.db.prepare_cached(
            "DELETE FROM marks WHERE room_id = ?1 AND user_id = ?2
               AND event_id != COALESCE((SELECT m.event_id FROM marks m JOIN events e ON e.event_id = m.event_id
                 WHERE m.room_id = ?1 AND m.user_id = ?2 ORDER BY e.ts DESC, e.rowid DESC LIMIT 1), '')
               AND (event_id != ?3 OR EXISTS (SELECT 1 FROM events WHERE event_id = ?3))",
        )?
        .execute([room, user, message])?;
        Ok(())
    }

    /// Somebody's mark is at this very message of yours: a bridge sets one only at what the
    /// network has. That stays known when the mark goes on.
    fn got_its_own_mark(&self, room: &str, message: &str, owner: &str) -> Result<()> {
        let marked = "SELECT 1 FROM events e JOIN rooms r ON r.room_id = e.room_id JOIN marks m ON m.room_id = e.room_id AND m.event_id = e.event_id
            WHERE e.event_id = ?2 AND e.room_id = ?1 AND e.sender = ?3 AND m.user_id IS NOT r.bridge_bot";
        if self.db.prepare_cached(marked)?.exists([room, message, owner])? {
            self.set_got(message, Got::Sent)?;
        }
        Ok(())
    }

    /// Whether a network's bridge may have this and not have sent it yet. A bridge that
    /// tells speaks of everything it was given, also of a reaction. Until the index has
    /// heard of that, it counts as not sent.
    pub(crate) fn is_on_its_way(&self, network: &str, what: &Handed) -> Result<bool> {
        let most = match &what.event {
            _ if self.get_state(&since_key(network))?.is_none() => 5_000,
            // Whoever gave it asks the server again in a moment, if they still can.
            None => 30_000,
            Some(event) if self.db.prepare_cached("SELECT 1 FROM arrivals WHERE event_id = ?1")?.exists([event])? => return Ok(false),
            Some(_) => LONG,
        };
        Ok(crate::outbox::now() - what.at < most)
    }

    /// The bridge that has these ends now.
    pub(crate) fn nobody_will_say(&self, left: &[Handed]) -> Result<()> {
        left.iter().filter_map(|h| h.event.as_ref()).try_for_each(|event| self.set_got(event, Got::Lost))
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
                self.store.set_mark(room, user, message, &self.owner)?;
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
            Some("FAIL_RETRIABLE") => Got::Unsure,
            Some("FAIL_PERMANENT") => Got::Failed, // all bridges are sure of it then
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

    /// A message of yours is in: perhaps the network brought it, or a mark was there first.
    pub(crate) fn note_yours(&self, room: &str, ev: &Value) -> Result<()> {
        let Some(id) = ev["event_id"].as_str().filter(|_| ev["sender"] == *self.owner) else { return Ok(()) };
        if ev["content"]["fi.mau.double_puppet_source"].is_string() {
            self.store.set_got(id, Got::Elsewhere)?;
        }
        self.store.got_its_own_mark(room, id, &self.owner)?;
        Ok(())
    }

    /// The marks of all chats, once: an index from before it kept them only hears of new
    /// ones. Of locked ones too, for when their folder is open. `rooms` at a time, half a
    /// second for 40. True if there are more.
    pub fn fill_marks(&self, client: &Client, rooms: usize) -> Result<bool> {
        let done = self.store.get_state(FILLED)?.unwrap_or_default();
        if done == "all" {
            return Ok(false);
        }
        let some: Vec<String> = {
            let mut st = self.store.db.prepare(&format!(
                "SELECT r.room_id FROM rooms r WHERE {} AND r.room_id > ?1 ORDER BY r.room_id LIMIT ?2",
                crate::query::ANY_CHAT_SQL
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
            // The state is the one before the last event, which may be a new name.
            for ev in ["state", "state_after", "timeline"].iter().filter_map(|key| r[key]["events"].as_array()).flatten() {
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
    user: String,
    /// Where it is: the time, and the row among those of the same time.
    at: (i64, i64),
    /// When they came into the chat.
    since: Option<i64>,
}

/// A message of yours, and what was said about it alone.
struct Yours {
    at: (i64, i64),
    got: Option<i64>,
    from_here: bool,
    /// The bridge wrote below it that it wasn't sent: whether that is sure.
    given_up: Option<bool>,
}

impl Yours {
    fn is(&self, got: Got) -> bool {
        self.got == Some(got as i64)
    }
}

/// What is known in a chat about how far your messages got.
pub(crate) struct Marks<'a> {
    store: &'a Store,
    owner: &'a str,
    room: &'a str,
    direct: bool,
    network: String,
    /// Since when the bridge tells about each message.
    told_since: Option<i64>,
    /// Since when this has heard it all.
    heard_since: i64,
    now: i64,
    marks: Vec<Mark>,
}

impl<'a> Marks<'a> {
    pub(crate) fn of(store: &'a Store, owner: &'a str, room: &'a str) -> Result<Marks<'a>> {
        let (direct, network, bot): (bool, String, String) = store
            .db
            .prepare_cached("SELECT is_dm, COALESCE(network, ''), COALESCE(bridge_bot, '') FROM rooms WHERE room_id = ?1")?
            .query_row([room], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut st = store.db.prepare_cached(
            "SELECT m.user_id, e.ts, e.rowid, u.since FROM marks m JOIN events e ON e.event_id = m.event_id
             LEFT JOIN members u ON u.room_id = m.room_id AND u.user_id = m.user_id
             WHERE m.room_id = ?1 AND m.user_id NOT IN (?2, ?3) ORDER BY m.user_id",
        )?;
        let all = st.query_map([room, owner, &bot], |r| Ok(Mark { user: r.get(0)?, at: (r.get(1)?, r.get(2)?), since: r.get(3)? }))?;
        let mut marks: Vec<Mark> = Vec::new();
        for m in all {
            let m = m?;
            match marks.last_mut().filter(|last| last.user == m.user) {
                Some(last) => last.at = last.at.max(m.at),
                None => marks.push(m),
            }
        }
        let time = |key: &str| Ok::<_, anyhow::Error>(store.get_state(key)?.and_then(|t| t.parse::<i64>().ok()));
        Ok(Marks {
            direct,
            told_since: time(&since_key(&network))?,
            heard_since: time(COMPLETE_SINCE)?.unwrap_or_default(),
            now: jiff::Timestamp::now().as_millisecond(),
            store, owner, room, network, marks,
        })
    }

    fn yours(&self, id: &str) -> Result<Option<Yours>> {
        let sql = format!(
            "SELECT e.ts, e.rowid, a.got, e.txn IS NOT NULL, {}
             FROM events e LEFT JOIN arrivals a ON a.event_id = e.event_id
             WHERE e.event_id = ?1 AND e.sender = ?2 AND e.redacted = 0",
            given_up()
        );
        let one = self.store.db.prepare_cached(&sql)?.query_row([id, self.owner], |r| {
            Ok(Yours { at: (r.get(0)?, r.get(1)?), got: r.get(2)?, from_here: r.get(3)?, given_up: r.get(4)? })
        });
        Ok(one.optional()?)
    }

    /// Whether the bridge told about each message when this one was written.
    fn was_told(&self, m: &Yours) -> bool {
        self.told_since.is_some_and(|since| since <= m.at.0)
    }

    /// Whether the network has it. Only if somebody said so: what a bridge has taken and not
    /// sent yet is gone when it ends, without a word. A mark doesn't say it either, except
    /// for the one message it is at.
    fn arrived(&self, m: &Yours) -> bool {
        ARRIVED.iter().any(|got| m.is(*got))
    }

    /// Who has read a message. In a group only those who were in it by then: a mark says
    /// nothing about what somebody never got to see.
    fn readers(&self, m: &Yours) -> impl Iterator<Item = &Mark> {
        let (at, arrived) = (m.at, self.arrived(m));
        self.marks.iter().filter(move |m| arrived && m.at >= at && (self.direct || m.since.is_some_and(|since| since <= at.0)))
    }

    /// Adds to a message of yours how far it got, as far as somebody said so: `got` is
    /// waiting, sent, delivered, read, failed or unsure, and `readers` says in a group how
    /// many have read it. What failed never got to the network, what is unsure may have.
    /// Without `got` it isn't known: the message is from before the bridge told, or the
    /// network doesn't.
    pub(crate) fn add_to(&self, message: &mut Value, id: &str) -> Result<()> {
        let Some(m) = self.yours(id)? else { return Ok(()) };
        let heard = self.was_told(&m) && self.heard_since <= m.at.0;
        let readers = self.readers(&m).count();
        let (arrived, sure) = (self.arrived(&m), m.given_up.unwrap_or(m.is(Got::Failed) && self.network == SILENT));
        let word = if !arrived && sure {
            "failed"
        } else if !arrived && (m.given_up.is_some() || m.is(Got::Unsure) || m.is(Got::Failed)) {
            "unsure"
        } else if readers > 0 {
            "read"
        } else if !tells_more(&self.network, self.direct) {
            return Ok(());
        } else if m.is(Got::Delivered) {
            "delivered"
        } else if m.is(Got::Sent) || heard && m.is(Got::Elsewhere) {
            "sent"
        } else if heard && m.from_here && m.got.is_none() && self.now - m.at.0 < ON_ITS_WAY {
            "waiting"
        } else {
            return Ok(());
        };
        message["got"] = json!(word);
        if word == "read" && !self.direct {
            message["readers"] = json!(readers);
        }
        Ok(())
    }

    /// Who has read a message: name and picture.
    pub(crate) fn read_by(&self, id: &str) -> Result<Vec<Value>> {
        let Some(m) = self.yours(id)? else { return Ok(Vec::new()) };
        let mut who = self.store.db.prepare_cached("SELECT display_name, avatar FROM members WHERE room_id = ?1 AND user_id = ?2")?;
        let mut all = Vec::new();
        for reader in self.readers(&m) {
            let (name, picture): (Option<String>, Option<String>) =
                who.query_row([self.room, &reader.user], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default();
            all.push((name.unwrap_or_else(|| reader.user.clone()), picture));
        }
        all.sort_by_cached_key(|(name, _)| name.to_lowercase());
        let one = |(name, picture)| {
            let mut who = json!({ "name": name });
            if let Some(p) = picture {
                who["picture"] = json!(p);
            }
            who
        };
        Ok(all.into_iter().map(one).collect())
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

        /// How far each message got, in order; "-" if it isn't known. A chat that is scrolled
        /// up hears the same.
        fn got(&self) -> String {
            let chat = self.reader(true).read_chat("!c:x", 50, None, None, None).unwrap();
            let above = self.reader(true).reactions_since("!c:x", 0, 0).unwrap();
            for m in chat["messages"].as_array().unwrap() {
                let it = &above["got"][m["id"].as_str().unwrap()];
                assert_eq!((&it["got"], &it["readers"]), (&m["got"], &m["readers"]));
            }
            let one = |m: &Value| match (&m["got"], &m["readers"]) {
                (Value::String(got), Value::Null) => got.clone(),
                (Value::String(got), n) => format!("{got} {n}"),
                _ => "-".into(),
            };
            chat["messages"].as_array().unwrap().iter().map(one).collect::<Vec<_>>().join(", ")
        }

        /// The same for some of them.
        fn shown(&self, ids: &[&str]) -> String {
            let chat = self.reader(true).read_chat("!c:x", 50, None, None, None).unwrap();
            let got = self.got();
            let all: std::collections::HashMap<&str, &str> = chat["messages"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).zip(got.split(", ")).collect();
            ids.iter().map(|id| all[id]).collect::<Vec<_>>().join(", ")
        }

        /// Whether the window keeps room for it; the list and the chat say the same.
        fn keeps_room(&self) -> bool {
            let r = self.reader(true);
            let on = r.chat_info("!c:x").unwrap()["ticks"].as_bool().unwrap();
            assert_eq!(r.list_chats(&ChatFilter { limit: 9, ..Default::default() }).unwrap()[0]["ticks"], on);
            assert!(self.reader(false).chat_info("!c:x").unwrap()["ticks"].is_null(), "agents have nothing of it");
            on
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

    /// What its bridge writes below a message that it couldn't send.
    fn line(about: &str, ts: i64, says: &str) -> Value {
        json!({"type":"m.room.message","event_id":format!("line about {about} {ts}"),"sender":BOT,"origin_server_ts":at(ts),
            "content":{"msgtype":"m.notice","body":format!("⚠️ Your {says}"),"m.relates_to":{"m.in_reply_to":{"event_id":about}}}})
    }

    fn out_of_the_chat(message: &str) -> Value {
        json!({"type":"m.room.redaction","event_id":format!("{message} out"),"sender":ME,"origin_server_ts":at(7000),"redacts":message,"content":{"redacts":message}})
    }

    /// A server that has these answers, one after the other, and what it was asked.
    fn server_with(answers: Vec<Value>) -> (Client, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        server_that_says(answers.into_iter().map(|answer| (200, answer)).collect())
    }
    fn server_that_says(answers: Vec<(u16, Value)>) -> (Client, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", server.local_addr().unwrap()), "token");
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let notes = asked.clone();
        std::thread::spawn(move || {
            for ((code, answer), conn) in answers.iter().zip(server.incoming()) {
                let mut conn = BufReader::new(conn.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    conn.read_line(&mut head).unwrap();
                }
                // All of it: if something is left unread, macOS breaks off the connection, maybe
                // before the answer was read.
                let long = head.to_lowercase().split_once("content-length:").map_or(0, |(_, rest)| rest.lines().next().unwrap().trim().parse().unwrap());
                conn.read_exact(&mut vec![0; long]).unwrap();
                notes.lock().unwrap().push(head.lines().next().unwrap().to_string());
                let body = answer.to_string();
                write!(conn.get_mut(), "HTTP/1.1 {code} Says\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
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
        assert_eq!(c.got(), "-, read, -, sent, sent");
        c.come(json!([status("$5", 3300, "SUCCESS", &["@ada:x"]), status("$5", 3400, "PENDING", &[])]));
        assert_eq!(c.got(), "-, read, -, sent, delivered");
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
        assert_eq!(c.got(), "unsure, read");
        c.come(json!([status("$1", 3900, "FAIL_PERMANENT", &[])]));
        assert_eq!(c.got(), "unsure, read", "its line says how sure it is");
        c.come(json!([line("$1", 3950, "message was not bridged: not connected to WhatsApp")]));
        assert_eq!(c.shown(&["$1", "$2"]), "failed, read");
        c.come(json!([status("$1", 4000, "SUCCESS", &[])]));
        assert_eq!(c.shown(&["$1", "$2"]), "read, read");
        c.come(json!([status("$1", 4100, "FAIL_PERMANENT", &[])]));
        assert_eq!(c.shown(&["$1", "$2"]), "read, read", "what got there stays there");
    }

    /// The bridge's own line about a message that it couldn't send. Before it told about
    /// each message, and while an older version went on with the index, only this is known.
    #[test]
    fn a_message_the_bridge_has_given_up_in_the_chat_is_not_read_by_a_later_mark() {
        let line = |about: &str, ts: i64, says: &str| line(about, ts, &format!("{says} bridged: not connected to WhatsApp"));
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([says("$1", ME, 2000), says("$2", ME, 2100), line("$2", 2200, "message was not"), says("$3", ME, 2300), line("$3", 2400, "message may not have been"), says("$4", ME, 3000)]));
        assert_eq!(c.shown(&["$1", "$2", "$3", "$4"]), "-, failed, unsure, -");
        c.reads("@ada:x", "$4");
        assert_eq!(c.shown(&["$1", "$2", "$3", "$4"]), "-, failed, unsure, read");
        // The bridge says both, and its event alone doesn't say how sure it is.
        c.come(json!([says("$5", ME, 4000), status("$5", 4100, "FAIL_RETRIABLE", &[]), line("$5", 4200, "message may not have been"), says("$6", ME, 4300), status("$6", 4400, "SUCCESS", &[])]));
        c.reads("@ada:x", "$6");
        assert_eq!(c.shown(&["$5", "$6"]), "unsure, read");
        c.come(json!([says("$7", ME, 4500), status("$7", 4600, "FAIL_RETRIABLE", &[]), line("$7", 4700, "message was not")]));
        assert_eq!(c.shown(&["$7"]), "failed");
        c.come(json!([line("$7", 4800, "message may not have been")]));
        assert_eq!(c.shown(&["$7"]), "unsure", "one of its tries may have arrived");
        // It got there after all.
        c.come(json!([status("$3", 5000, "SUCCESS", &[]), status("$5", 5000, "SUCCESS", &[])]));
        assert_eq!(c.shown(&["$2", "$3", "$5"]), "failed, read, read");
        let lines = || {
            let chat = c.reader(true).read_chat("!c:x", 50, None, None, None).unwrap();
            chat["messages"].as_array().unwrap().iter().filter(|m| m["kind"] == "notice").map(|m| m["reply_to"]["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(lines(), ["$2", "$7", "$7"], "then the bridge's line isn't true any more");

        // Not what the bridge says about a reaction to it, nor what anybody else writes.
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        let mut hers = line("$1", 2200, "message was not");
        hers["sender"] = json!("@ada:x");
        c.come(json!([says("$1", ME, 2000), hers, says("$2", ME, 2050), line("$2", 2100, "👍 didn’t arrive, and was not")]));
        assert_eq!(c.shown(&["$1", "$2"]), "-, -");
    }

    /// A bridge writes "was not" of what it never gave to its network, and then it is so. It
    /// also writes it of a no that came after it had sent the message once more by itself.
    #[test]
    fn only_what_never_went_out_is_surely_not_sent() {
        let never = ["not connected to Instagram", "You're not logged in (receiver login is not logged in)", "you're not logged in",
            "Your phone was logged out from WhatsApp. Relogin to continue using the bridge.", "You have been logged out of Signal, please reconnect",
            "Your Slack session was signed out, please log in again", "log in to Facebook again to send media", "media too large", "voice message too long",
            "unsupported message type", "captions are not supported here", "this bridge does not support polls", "failed to convert message for Signal",
            "failed to prepare message for LinkedIn", "failed to download media", "failed to reupload media", "only admins can send messages in this group",
            "only community admins can send announcements", "you don't have permission to do that in this Signal group",
            "you don't have access to this Slack channel", "this Slack channel is archived", "you don't have permission to do that on Slack", "rate limited by Slack"];
        let maybe = ["rate limited by Signal, try again later", "recipient isn't registered on Signal", "not logged in to LinkedIn", "rate limited by LinkedIn",
            "you don't have permission to do that on LinkedIn", "LinkedIn blocked the request", "LinkedIn rejected the request", "WhatsApp returned an error",
            "WhatsApp rejected the message", "you don't have permission to do that on WhatsApp", "rate limited by WhatsApp", "logged out of Instagram",
            "rejected by Facebook, if this keeps happening, check the Facebook website or app for a notice on your account", "rate limited by Facebook",
            "unexpected error from Slack", "something that nobody has heard of"];
        let c = Chat::new("signal", &["@ada:x"], true);
        let all = || never.iter().map(|why| (why, "failed")).chain(maybe.iter().map(|why| (why, "unsure")));
        for (i, (why, want)) in all().enumerate() {
            let (id, ts) = (format!("${i}"), 2000 + 10 * i as i64);
            c.come(json!([says(&id, ME, ts), status(&id, ts + 1, "FAIL_PERMANENT", &[]), line(&id, ts + 2, &format!("message was not bridged: {why}"))]));
            assert_eq!(c.shown(&[id.as_str()]), want, "{why}");
            assert_eq!(c.store.refusal(&id).unwrap(), Some((why.to_string(), want == "unsure")));
        }
        // All but Telegram's write a line in the next moment, and until then nobody knows.
        for (network, want) in [("signal", "unsure"), ("telegram", "failed")] {
            let c = Chat::new(network, &["@ada:x"], true);
            c.come(json!([says("$1", ME, 2000), status("$1", 2001, "FAIL_PERMANENT", &[])]));
            assert_eq!(c.got(), want, "{network}");
        }
    }

    /// Your message arrived, your reaction to it or your vote in it didn't: that is still said,
    /// in the chat, above the field you write in and to agents.
    #[test]
    fn what_became_of_a_reaction_is_still_said_below_a_message_that_arrived() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        let thumb = json!({"type":"m.reaction","event_id":"$r","sender":ME,"origin_server_ts":at(3000),"content":{"m.relates_to":{"rel_type":"m.annotation","event_id":"$1","key":"👍"}}});
        c.come(json!([says("$1", ME, 2000), line("$1", 2050, "message may not have been bridged: no response from WhatsApp"), status("$1", 2100, "SUCCESS", &[]),
            thumb, line("$r", 3100, "reaction was not bridged: not connected to WhatsApp")]));
        for window in [true, false] {
            let chat = c.reader(window).read_chat("!c:x", 50, None, None, None).unwrap();
            let lines: Vec<_> = chat["messages"].as_array().unwrap().iter().filter(|m| m["kind"] == "notice").map(|m| m["text"].as_str().unwrap()).collect();
            assert_eq!(lines, ["⚠️ Your 👍 didn’t arrive: not connected to WhatsApp"], "{window}");
        }
        let over = c.reader(true).reactions_since("!c:x", 0, 0).unwrap();
        assert!(over["failed"].to_string().contains("👍"), "{over}");
    }

    /// What the network refused can be taken out of the chat, and nothing stays of it. What
    /// may have arrived can't: its bridge would delete it for everybody.
    #[test]
    fn only_what_nobody_had_is_taken_out() {
        let c = Chat::new("telegram", &["@ada:x"], true);
        let all = json!([says("$1", ME, 2000), status("$1", 2100, "FAIL_PERMANENT", &[]), says("$2", ME, 3000), status("$2", 3100, "FAIL_RETRIABLE", &[]),
            says("$3", ME, 4000), status("$3", 4100, "SUCCESS", &[]), says("$4", ME, 5000), says("$5", ME, 6000), status("$5", 6100, "FAIL_PERMANENT", &[]), status("$5", 6200, "SUCCESS", &[])]);
        c.come(all);
        assert_eq!(c.got(), "failed, unsure, sent, waiting, sent");
        let (client, asked) = server_with(vec![json!({"event_id":"$out"})]);
        for stays in ["$2", "$3", "$4", "$5", "$nowhere"] {
            assert_eq!(take_out(&c.store, &client, ME, "!c:x", stays).unwrap_err().to_string(), "maybe-gone", "{stays}");
        }
        take_out(&c.store, &client, ME, "!c:x", "$1").unwrap();
        let asked = asked.lock().unwrap().iter().map(|a| plain(a)).collect::<Vec<_>>();
        assert_eq!(asked, ["PUT /_matrix/client/v3/rooms/!c:x/redact/$1/$1-out HTTP/1.1"]);

        for of in ["$1", "$2", "$3", "$5"] {
            c.come(json!([out_of_the_chat(of)]));
        }
        // It is out, and only the answer was lost: then that is fine, and the server isn't asked.
        take_out(&c.store, &client, ME, "!c:x", "$1").unwrap();
        let left = c.reader(true).read_chat("!c:x", 50, None, None, None).unwrap();
        let left: Vec<_> = left["messages"].as_array().unwrap().iter().map(|m| (m["id"].as_str().unwrap(), m["deleted"] == true)).collect();
        assert_eq!(left, [("$2", true), ("$3", true), ("$4", false), ("$5", true)]);
    }

    /// It was sent anew, and that is there: now the old one goes, also if the server is there
    /// only later or Corvy ends meanwhile. Unless it arrived after all.
    #[test]
    fn what_was_sent_anew_is_taken_out_as_soon_as_the_server_is_there() {
        use crate::outbox::Out;
        let c = Chat::new("telegram", &["@ada:x"], true);
        c.come(json!([says("$1", ME, 2000), status("$1", 2100, "FAIL_PERMANENT", &[]), says("$2", ME, 3000), status("$2", 3100, "FAIL_PERMANENT", &[])]));
        let dir = tempfile::tempdir().unwrap();
        let shelf = crate::shelf::Shelf::new(dir.path().join("outbox.sqlite"));
        let went = |n: i32| Out { id: n.to_string(), replaces: Some(format!("${n}")), event: Some((format!("$new {n}"), crate::moment::Moment::now())), ..Default::default() };
        shelf.change("!c:x", &[], |lies| lies.went = vec![went(1), went(2)]).unwrap();
        let left = || shelf.leaving().unwrap().into_iter().map(|one| one.event).collect::<Vec<_>>();
        let goes = |client: &Client| crate::door::leave(&shelf, &c.store, client, ME, &mut Default::default());

        let nobody = Client::new("http://127.0.0.1:1", "token");
        assert!(goes(&nobody).is_err());
        assert_eq!(left(), ["$1", "$2"], "it isn't forgotten");
        c.come(json!([status("$2", 3200, "SUCCESS", &[])]));
        let (client, asked) = server_with(vec![json!({"event_id":"$out"})]);
        goes(&client).unwrap();
        assert_eq!((left(), asked.lock().unwrap().len()), (vec![], 1), "the second one stays, as others have it");
    }

    /// The server says no. A token may be another one later, and a trouble of its own may be
    /// over. And whatever it says, or if a chat isn't in the index, the others go.
    #[test]
    fn what_cant_be_taken_out_is_not_forgotten_and_holds_up_nothing() {
        use crate::outbox::Out;
        let c = Chat::new("telegram", &["@ada:x"], true);
        for i in 1..=4 {
            c.come(json!([says(&format!("${i}"), ME, 1000 * i), status(&format!("${i}"), 1000 * i + 100, "FAIL_PERMANENT", &[])]));
        }
        let dir = tempfile::tempdir().unwrap();
        let shelf = crate::shelf::Shelf::new(dir.path().join("outbox.sqlite"));
        let went = |n: i32| Out { id: n.to_string(), replaces: Some(format!("${n}")), event: Some((format!("$new {n}"), crate::moment::Moment::now())), ..Default::default() };
        shelf.change("!b:x", &[], |lies| lies.went = vec![went(0)]).unwrap(); // the index doesn't know this chat
        shelf.change("!c:x", &[], |lies| lies.went = (1..=4).map(went).collect()).unwrap();
        let left = || shelf.leaving().unwrap().into_iter().map(|one| one.event).collect::<Vec<_>>();
        let (no, out) = (|code| (code, json!({"errcode":"M_UNKNOWN","error":"no"})), || (200, json!({"event_id":"$out"})));
        let (client, asked) = server_that_says(vec![no(401), no(500), no(403), out(), out(), out(), out()]);
        let mut stay = Default::default();
        assert!(crate::door::leave(&shelf, &c.store, &client, ME, &mut stay).is_err());
        assert_eq!((left(), asked.lock().unwrap().len()), (vec!["$0".into(), "$1".into(), "$2".into(), "$3".to_string()], 4), "one of them could go");
        assert!(crate::door::leave(&shelf, &c.store, &client, ME, &mut stay).is_err());
        assert_eq!((left(), asked.lock().unwrap().len()), (vec!["$0".into(), "$3".to_string()], 6), "asked again two could, and a last word is one: but the window hears that it has to leave");
    }

    /// What a bridge has when Corvy ends it is lost. It gets time for it, and after that
    /// the message isn't on its way for ever.
    #[test]
    fn what_a_bridge_had_when_it_was_ended_is_not_on_its_way() {
        let gave = |event: Option<&str>, ago: i64| Handed { number: "1".into(), at: crate::outbox::now() - ago, event: event.map(String::from) };
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        let left = |what: Handed| c.store.is_on_its_way("whatsapp", &what).unwrap();
        // It doesn't tell yet: only what it got in this moment may be on its way.
        assert!(left(gave(Some("$1"), 1000)) && !left(gave(Some("$1"), 20_000)));
        c.come(json!([says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), says("$2", ME, 3000)]));
        assert!(!left(gave(Some("$1"), 1000)));
        assert!(left(gave(Some("$2"), 20_000)) && !left(gave(Some("$2"), 700_000)), "what hangs for long isn't waited for");
        assert!(left(gave(Some("$3"), 20_000)), "the index hears of it later");
        assert!(left(gave(None, 20_000)) && !left(gave(None, 40_000)), "nobody knows what became of it");
        c.store.nobody_will_say(&[gave(Some("$1"), 0), gave(Some("$2"), 0), gave(None, 0)]).unwrap();
        assert!(!left(gave(Some("$2"), 0)));
        c.come(json!([says("$4", ME, 4000)]));
        assert_eq!(c.shown(&["$1", "$2", "$4"]), "sent, -, waiting");
        c.reads("@ada:x", "$4");
        assert_eq!(c.shown(&["$1", "$2", "$4"]), "read, -, read");
        // It had it from the network after all.
        c.come(json!([status("$2", 5000, "SUCCESS", &[])]));
        assert_eq!(c.shown(&["$2"]), "read");
    }

    /// The bridge speaks of each message. Of one it didn't speak of, a later mark says
    /// nothing either: perhaps it hangs, or an older version heard that it failed.
    #[test]
    fn a_later_mark_says_nothing_of_a_message_the_bridge_is_silent_about() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([says("$0", ME, 1000), status("$0", 1100, "SUCCESS", &["@ada:x"]), says("$1", ME, 2000), from_the_phone("$2", 3000)]));
        c.reads("@ada:x", "$2");
        assert_eq!(c.got(), "read, waiting, read");
        c.come(json!([status("$1", 4000, "FAIL_RETRIABLE", &[])]));
        assert_eq!(c.got(), "read, unsure, read");

        // An older version went on meanwhile, and passed over what the bridge said of $3.
        c.come(json!([says("$3", ME, 5000)]));
        c.store.set_state("next_batch", "from the older one").unwrap();
        c.store.after_a_gap(at(6000)).unwrap();
        c.come(json!([says("$4", ME, 7000), status("$4", 7100, "SUCCESS", &["@ada:x"])]));
        c.reads("@ada:x", "$4");
        assert_eq!(c.got(), "read, unsure, read, -, read");
        // Who reads this very message has got it, and that stays known.
        c.reads("@ada:x", "$3");
        assert_eq!(c.got(), "read, unsure, read, read, read");
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        c.come(json!([status("$0", 1100, "SUCCESS", &[]), says("$1", ME, 2000)]));
        c.reads("@ada:x", "$1");
        c.reads("@ada:x", "$2");
        c.come(json!([says("$2", ME, 3000), says("$3", ME, 4000), status("$3", 4100, "SUCCESS", &[])]));
        c.reads("@ada:x", "$3");
        assert_eq!(c.got(), "read, read, read", "also if the mark was there before its message");
    }

    /// What was on its way when a bridge ended is gone, without a word from anybody, in
    /// every network. And of one that is in an index without the number it was sent with
    /// nobody knows where it came from.
    #[test]
    fn of_what_nobody_speaks_only_its_own_mark_counts() {
        for network in ["whatsapp", "signal", "telegram", "instagram"] {
            let c = Chat::new(network, &["@ada:x"], true);
            let mut old = says("$2", ME, 2100);
            old["unsigned"] = json!({});
            c.come(json!([says("$1", ME, 2000), old, from_the_phone("$3", 2200), says("$4", ME, 3000)]));
            c.reads("@ada:x", "$4");
            assert_eq!(c.got(), "-, -, read, read", "{network}");
        }
    }

    #[test]
    fn a_mark_only_goes_forward() {
        let c = Chat::new("signal", &["@ada:x"], true);
        let sent = |id: &str, ts: i64| [says(id, ME, ts), status(id, ts + 1, "SUCCESS", &[])];
        c.come(json!([sent("$1", 2000), sent("$2", 3000), sent("$3", 4000)].concat()));
        c.reads("@ada:x", "$2");
        assert_eq!(c.got(), "read, read, sent");
        for late in ["$1", "$not here", "$1", "$nor this", "$2"] {
            c.reads("@ada:x", late);
            assert_eq!(c.got(), "read, read, sent", "after one at {late}");
        }
        // One of them comes, whichever way the history goes.
        c.reads("@ada:x", "$4");
        c.come(json!([says("$4", ME, 5000), status("$4", 5001, "SUCCESS", &[])]));
        assert_eq!(c.got(), "read, read, read, read");
        c.reads("@ada:x", "$old");
        c.come(json!([says("$old", ME, 1000)]));
        assert_eq!(c.got(), "read, read, read, read, read");
        let marks: i64 = c.store.db.query_row("SELECT count(*) FROM marks", [], |r| r.get(0)).unwrap();
        assert!(marks <= 2, "{marks}");
        // A later one, of several messages with the same time.
        c.come(json!([sent("$5", 6000), sent("$6", 6000)].concat()));
        c.reads("@ada:x", "$5");
        assert_eq!(c.shown(&["$5", "$6"]), "read, sent");
        c.reads("@ada:x", "$6");
        c.reads("@ada:x", "$5");
        assert_eq!(c.shown(&["$5", "$6"]), "read, read");
    }

    /// More has come than a sync holds. Ben left and came back in what it leaves out: only
    /// that he came is in the state.
    #[test]
    fn who_left_and_came_back_within_a_gap_was_not_there_in_between() {
        let c = Chat::new("whatsapp", &["@ada:x", "@ben:x"], false);
        c.come(json!([from_the_phone("$1", 2000)]));
        c.sync(json!({"rooms":{"join":{"!c:x":{"state":{"events":[joined("@ben:x", 8000)]},
            "timeline":{"limited":true,"prev_batch":"p","events":[from_the_phone("$2", 3000), from_the_phone("$3", 9000)]}}}}}));
        c.reads("@ben:x", "$3");
        c.reads("@ada:x", "$3");
        assert_eq!(c.got(), "read 1, read 1, read 2");
        // Without a gap nobody can have left unseen: that is a new name.
        c.sync(json!({"rooms":{"join":{"!c:x":{"state":{"events":[joined("@ada:x", 9500)]},"timeline":{"limited":false,"events":[]}}}}}));
        assert_eq!(c.got(), "read 1, read 1, read 2");
        // And a room that is new here brings all who are in it.
        let since: i64 = c.store.db.query_row("SELECT since FROM members WHERE user_id = '@ada:x'", [], |r| r.get(0)).unwrap();
        assert_eq!(since, at(1000));
    }

    /// Where a network never says more than "sent", it isn't shown: it would look as if
    /// nobody had got it. That something wasn't sent is.
    #[test]
    fn a_network_that_only_knows_sent_says_only_what_failed() {
        for (network, direct, want) in [("slack", true, "-, unsure, -"), ("telegram", false, "-, failed, -"), ("telegram", true, "sent, failed, waiting")] {
            let c = Chat::new(network, &["@ada:x"], direct);
            assert!(!c.keeps_room(), "{network}: its bridge hasn't told about any yet");
            c.come(json!([says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), says("$2", ME, 3000), status("$2", 3100, "FAIL_PERMANENT", &[]), says("$3", ME, 4000)]));
            assert_eq!((c.got().as_str(), c.keeps_room()), (want, want.starts_with("sent")), "{network}");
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
        c.store.lock("!d1:x", true).unwrap(); // whoever opens its folder wants to see them, too
        let chats = c.store.db.query_row(&format!("SELECT count(*) FROM rooms r WHERE {}", crate::query::ANY_CHAT_SQL), [], |r| r.get::<_, i64>(0)).unwrap();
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

    /// How far a message got says that there is one, and who has read it. Of a locked chat
    /// that comes only with its folder; but its bridge is still let finish.
    #[test]
    fn of_a_locked_chat_nobody_hears_how_far_a_message_got() {
        let c = Chat::new("whatsapp", &["@ada:x"], true);
        let just_now = 3600 * 1000 - 500;
        c.come(json!([says("$1", ME, 2000), status("$1", 2100, "SUCCESS", &[]), says("$2", ME, just_now)]));
        c.reads("@ada:x", "$1");
        assert_eq!(c.reader(true).read_by("!c:x", "$1").unwrap().len(), 1);
        c.store.lock("!c:x", true).unwrap();

        for window in [true, false] {
            let r = c.reader(window);
            assert!(r.read_chat("!c:x", 50, None, None, None).is_err() && r.read_by("!c:x", "$1").is_err());
            let list = r.list_chats(&ChatFilter { limit: 9, ..Default::default() }).unwrap();
            assert_eq!(list, json!([]));
        }
        // Nor by way of another chat.
        c.sync(json!({"rooms":{"join":{"!d:x":{"state":{"events":[{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":"whatsapp"},"bridgebot":BOT}}, joined("@ada:x", 1)]}}}}}));
        assert!(c.reader(true).read_by("!d:x", "$1").is_err());

        let index = c._dir.path().join("i.sqlite");
        let outside = Store::open_read(&index).unwrap();
        let gave = Handed { number: "1".into(), at: crate::outbox::now(), event: Some("$2".into()) };
        assert!(outside.is_on_its_way("whatsapp", &gave).unwrap() && outside.network("!c:x").unwrap().is_some());
        let open = Chat { store: Store::open_read(&index).unwrap().show_locked(), _dir: tempfile::tempdir().unwrap() };
        assert_eq!(open.got(), "read, waiting", "it goes on while it is shut");
        assert_eq!(open.reader(true).read_by("!c:x", "$1").unwrap().len(), 1);
    }

    /// The state is the one before the last event, and that may be a new name.
    #[test]
    fn asking_for_the_marks_brings_no_old_name_back() {
        let c = Chat::new("signal", &["@ada:x"], true);
        let mut newer = joined("@ada:x", 4000);
        newer["content"] = json!({"membership":"join","displayname":"Ada Newname","avatar_url":"mxc://x/new"});
        c.come(json!([says("$1", ME, 2000), newer.clone()]));
        let (client, _) = server_with(vec![json!({"rooms":{"join":{"!c:x":{"state":{"events":[joined("@ada:x", 1000)]},"timeline":{"limited":true,"events":[newer]}}}}})]);
        let ix = Indexer { store: &c.store, owner: ME.into() };
        while ix.fill_marks(&client, 40).unwrap() {}
        let who: (String, String) = c.store.db.query_row("SELECT display_name, avatar FROM members WHERE user_id = '@ada:x'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(who, ("Ada Newname".into(), "mxc://x/new".into()));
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
            st.set_since("!c:x", "@ada:x", ts, false).unwrap();
            assert_eq!(since(), Some(want));
        }
    }
}
