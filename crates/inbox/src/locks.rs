//! Chats the user has locked, as WhatsApp has it: they are away from the list, the search
//! and every count, in a folder of their own that opens with Touch ID or the Mac's
//! password. Agents, the command line and other programs never see them, whatever they ask
//! for: nothing but the window can open the folder, and only it takes a chat out again.
//!
//! So whoever reads the index doesn't have to think of it. `A_CHAT_SQL` leaves them out, and
//! a `Store` shows one only after `show_locked`, which the window calls once it has asked.
//!
//! The lock is Corvy's own, for a chat on any network. If WhatsApp says that a chat is
//! locked there, it is locked here too: see `LOCKED_THERE`. What you locked here only you
//! open again, whatever is said there.
//!
//! You lock a chat, not its room here: it gets another one when it was deleted on the phone
//! and somebody writes again, or when the account is connected anew. See `is_chat`.

use anyhow::{bail, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde_json::{json, Value};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::config;
use crate::processes::{self, Process};
use crate::query::{any_chat, Reader, ANY_CHAT_SQL, A_CHAT_SQL};
use crate::store::Store;
use crate::sync::server_of;

/// The rooms that are locked, for after an `IN`. As a macro, because `A_CHAT_SQL` has it in it.
macro_rules! locked_rooms {
    () => {
        "(SELECT l.room_id FROM locks l WHERE l.locked)"
    };
}
pub(crate) use locked_rooms;

/// What a room says about the lock on WhatsApp: `{"locked": true}`, from the bridge's bot. The
/// program that starts the bridge has it say so (bridges/whatsapp/locks.go and bot.go).
pub(crate) const LOCKED_THERE: &str = "org.local_inbox.locked";

/// Takes it, if it is the bridge's word: anyone else who could write into the room would open
/// a chat with it. The bot's name is the bridge's own, and its registration keeps it from
/// everyone else on the server; what the room itself says about its bot proves nothing.
/// Whatever isn't clear opens nothing. A lock also counts while nobody knows yet which
/// network the room is on.
pub(crate) fn heard(store: &Store, owner: &str, room: &str, ev: &Value) -> Result<()> {
    let bridge = format!("@whatsappbot{}", server_of(owner));
    let Some(on) = ev["content"]["locked"].as_bool() else { return Ok(()) };
    let there = match store.network(room)? {
        Some(network) => network == "whatsapp",
        None => on,
    };
    if ev["sender"] != bridge || ev["state_key"] != "" || !there {
        eprintln!("what {room} says about being locked isn't from the bridge of WhatsApp");
        return Ok(());
    }
    store.locked_there(room, on)?;
    if on {
        end_old_sessions(store);
    }
    Ok(())
}

impl Store {
    /// From here on this connection also gives out what is in locked chats. For the window,
    /// while the user has the folder open.
    pub fn show_locked(mut self) -> Store {
        self.shows_locked = true;
        self
    }

    pub fn is_locked(&self, room: &str) -> Result<bool> {
        Ok(self.db.query_row(concat!("SELECT ?1 IN ", locked_rooms!()), [room], |r| r.get(0))?)
    }

    /// Whether there is any, for what is said about a chat that isn't found.
    pub(crate) fn has_locked(&self) -> bool {
        self.db.query_row(concat!("SELECT EXISTS ", locked_rooms!()), [], |r| r.get(0)).unwrap_or(false)
    }

    /// Which chats a list is about: those that are locked, or all others.
    pub(crate) fn which(&self, locked: bool) -> Result<&'static str> {
        if locked && !self.shows_locked {
            bail!("the locked chats are shut");
        }
        Ok(if locked { concat!(any_chat!(), " AND r.room_id IN ", locked_rooms!()) } else { A_CHAT_SQL })
    }

    /// Whether this connection may not give out what is in this room.
    pub fn shuts(&self, room: &str) -> Result<bool> {
        Ok(!self.shows_locked && self.is_locked(room)?)
    }

    /// The same by a message. One that isn't there has nothing to hide.
    pub fn shuts_message(&self, message: &str) -> Result<bool> {
        let sql = concat!("SELECT EXISTS (SELECT 1 FROM events e WHERE e.event_id = ?1 AND e.room_id IN ", locked_rooms!(), ")");
        Ok(!self.shows_locked && self.db.query_row(sql, [message], |r| r.get(0))?)
    }

    /// The same, whether or not this connection may: what is in it is kept nowhere.
    pub fn in_locked(&self, message: &str) -> Result<bool> {
        let sql = concat!("SELECT EXISTS (SELECT 1 FROM events e WHERE e.event_id = ?1 AND e.room_id IN ", locked_rooms!(), ")");
        Ok(self.db.query_row(sql, [message], |r| r.get(0))?)
    }

    /// You lock a chat or take it out, in every room it has or had: what stands in an old one
    /// can still be found. If you have one with the same person in another account, that is
    /// locked with it, but not taken out: you have seen only this one.
    pub fn lock(&self, room: &str, on: bool) -> Result<()> {
        let rooms = self.rooms_of(room)?.all.into_iter().filter(|r| on || r.1).map(|r| r.0).collect::<Vec<_>>();
        self.db.execute(
            "INSERT INTO locks (room_id, here) SELECT value, ?2 FROM json_each(?1) WHERE true
             ON CONFLICT(room_id) DO UPDATE SET here = excluded.here",
            params![json!(rooms).to_string(), on],
        )?;
        Ok(())
    }

    /// What the network says. It counts when it changes there: a chat that you have taken out
    /// here isn't locked again each time the bridge repeats what was. One that you have locked
    /// here stays so. Another account of yours may have a chat with the same person, and that
    /// one isn't meant.
    pub(crate) fn locked_there(&self, room: &str, on: bool) -> Result<()> {
        let rooms = self.rooms_of(room)?.all.into_iter().filter(|r| r.1).map(|r| r.0).collect::<Vec<_>>();
        self.db.execute(
            "INSERT INTO locks (room_id, there) SELECT value, ?2 FROM json_each(?1) WHERE true
             ON CONFLICT(room_id) DO UPDATE SET there = excluded.there, here = CASE here WHEN 1 THEN 1 END
             WHERE there IS NOT excluded.there",
            params![json!(rooms).to_string(), on],
        )?;
        Ok(())
    }

    /// Which chat of its network a room is, as the bridge says with the room itself. If you have
    /// locked that chat in another room, it is locked here too, and that in the same step in
    /// which the room comes in: nobody sees a message of it before.
    pub(crate) fn is_chat(&self, room: &str, channel: &str, login: Option<&str>) -> Result<()> {
        let sql = "UPDATE rooms SET channel = ?2, login = ?3 WHERE room_id = ?1 AND (channel IS NOT ?2 OR login IS NOT ?3)";
        // The bridge says it again with each new name or picture of the chat.
        if self.db.execute(sql, params![room, channel, login])? == 0 {
            return Ok(());
        }
        if let Some((others, e)) = self.goes_for_all(room)? {
            eprintln!("which chat is the same as {room} under another name can't be read: {e}");
            let sql = "INSERT INTO locks (room_id, here) SELECT ?1, 1 WHERE EXISTS (SELECT 1 FROM locks WHERE here = 1 AND room_id IN (SELECT value FROM json_each(?2)))
                       ON CONFLICT(room_id) DO UPDATE SET here = 1 WHERE here IS NULL";
            self.db.execute(sql, params![room, json!(others).to_string()])?;
        }
        Ok(())
    }

    /// Looks again which rooms are a chat that you have locked: the bridge may have learned only
    /// now that two names are one person. For each news from the server, and in the same step.
    pub(crate) fn still_one_chat(&self) -> Result<()> {
        let mut st = self.db.prepare_cached("SELECT l.room_id FROM locks l JOIN rooms r ON r.room_id = l.room_id WHERE l.here = 1 AND r.network IN ('whatsapp', 'signal')")?;
        for room in st.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()? {
            self.goes_for_all(&room)?;
        }
        Ok(())
    }

    /// What you chose for a chat goes for every room of it. In each account that is what you
    /// chose there; where you chose nothing, it is locked if it is in another one.
    fn goes_for_all(&self, room: &str) -> Result<Option<Maybe>> {
        let Rooms { all, maybe } = self.rooms_of(room)?;
        let rooms = all.into_iter().map(|r| r.0).collect::<Vec<_>>();
        self.db.execute(
            "WITH chat AS (SELECT r.room_id, r.login, l.here FROM rooms r LEFT JOIN locks l ON l.room_id = r.room_id
                           WHERE r.room_id IN (SELECT value FROM json_each(?1))),
                  chosen AS (SELECT c.room_id, COALESCE((SELECT max(here) FROM chat WHERE login IS c.login),
                                                        (SELECT 1 FROM chat WHERE here = 1)) AS here FROM chat c)
             INSERT INTO locks (room_id, here) SELECT room_id, here FROM chosen WHERE here IS NOT NULL
             ON CONFLICT(room_id) DO UPDATE SET here = excluded.here WHERE here IS NOT excluded.here",
            [json!(rooms).to_string()],
        )?;
        Ok(maybe)
    }

    /// The rooms a chat has or had, itself among them.
    fn rooms_of(&self, room: &str) -> Result<Rooms> {
        let mut rooms = Rooms { all: vec![(room.into(), true)], maybe: None };
        let sql = "SELECT network, channel FROM rooms WHERE room_id = ?1 AND network IS NOT NULL AND channel IS NOT NULL";
        let known = self.db.query_row(sql, [room], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()?;
        let Some((network, channel)) = known else { return Ok(rooms) };
        let mut names = vec![channel.clone()];
        if let Some(like) = other_names(&network, &channel) {
            // Only if there is a chat under such a name the bridge is worth asking.
            let mut st = self.db.prepare_cached("SELECT room_id FROM rooms WHERE network = ?1 AND channel GLOB ?2")?;
            let under = st.query_map([network.as_str(), like], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
            if !under.is_empty() {
                match self.other_name(&network, &channel) {
                    Ok(name) => names.extend(name),
                    Err(e) => rooms.maybe = Some((under, e)),
                }
            }
        }
        let mut st = self.db.prepare_cached(
            "SELECT r.room_id, r.login IS me.login FROM rooms r JOIN rooms me ON me.room_id = ?1
             WHERE r.network = me.network AND r.room_id != ?1 AND r.channel IN (SELECT value FROM json_each(?2))",
        )?;
        let others = st.query_map([room, &json!(names).to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rooms.all.extend(others.collect::<Result<Vec<_>, _>>()?);
        Ok(rooms)
    }

    /// What the bridge, whose database lies beside the index, calls the same person otherwise.
    fn other_name(&self, network: &str, channel: &str) -> rusqlite::Result<Option<String>> {
        let path = Path::new(self.db.path().unwrap_or_default()).with_file_name("bridges").join(network).join("bridge.db");
        if !path.exists() {
            return Ok(None); // the account was removed
        }
        let (sql, before, name, after) = match channel.split_once('@') {
            Some((lid, "lid")) => ("SELECT pn FROM whatsmeow_lid_map WHERE lid = ?1", "", lid, "@s.whatsapp.net"),
            Some((number, _)) => ("SELECT lid FROM whatsmeow_lid_map WHERE pn = ?1", "", number, "@lid"),
            None => match channel.strip_prefix("PNI:") {
                Some(pni) => ("SELECT aci_uuid FROM signalmeow_recipients WHERE pni_uuid = ?1 AND aci_uuid IS NOT NULL", "", pni, ""),
                None => ("SELECT pni_uuid FROM signalmeow_recipients WHERE aci_uuid = ?1 AND pni_uuid IS NOT NULL", "PNI:", channel, ""),
            },
        };
        let bridge = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        bridge.busy_timeout(std::time::Duration::from_secs(2))?;
        Ok(bridge.query_row(sql, [name], |r| r.get::<_, String>(0)).optional()?.map(|other| format!("{before}{other}{after}")))
    }
}

/// Where a chat is or was.
struct Rooms {
    /// And whether it is there with the same account of yours.
    all: Vec<(String, bool)>,
    maybe: Option<Maybe>,
}

/// The rooms that may be the same chat under another name, if the bridge couldn't be asked, and
/// why it couldn't.
type Maybe = (Vec<String>, rusqlite::Error);

/// On WhatsApp a person has two names, their number and an id that hides it, and on Signal one
/// that only stands for their number until they answer. What the names of the other kind look
/// like, for GLOB.
fn other_names(network: &str, channel: &str) -> Option<&'static str> {
    match network {
        "whatsapp" if channel.ends_with("@lid") => Some("*@s.whatsapp.net"),
        "whatsapp" if channel.ends_with("@s.whatsapp.net") => Some("*@lid"),
        "signal" if channel.starts_with("PNI:") => Some("????????-????-????-????-????????????"),
        "signal" if channel.len() == 36 => Some("PNI:*"),
        _ => None,
    }
}

/// Once, with the first lock: an agent's session (`inbox mcp`), or another program's (`inbox
/// door`), from before this version goes on as it began, and knows nothing of locked chats. So it
/// ends here. Who started it starts it again, some only when they are opened again. Whatever
/// goes wrong with it is only said, and the next lock tries again: the chat is locked.
pub fn end_old_sessions(store: &Store) {
    const DONE: &str = "locks_known";
    let end = || -> Result<()> {
        if cfg!(test) || store.get_state(DONE)?.is_some() {
            return Ok(());
        }
        let inbox = config::data_dir().join("bin/inbox").canonicalize()?;
        // When it came to this Mac, whenever it was built.
        let installed = std::fs::metadata(&inbox)?.ctime();
        for old in processes::mine()?.iter().filter(|p| serves(p, &inbox) && p.since <= installed) {
            old.end()?;
        }
        store.set_state(DONE, "1")
    };
    if let Err(e) = end() {
        eprintln!("agents' sessions from before may still see locked chats: {e:#}");
    }
}

/// Whether this is a session of the program `inbox`, by whatever name it was started: as
/// `corvy`, say. After an update the file of an old one is gone, and then only the way it was
/// called by tells.
pub fn serves(process: &Process, inbox: &Path) -> bool {
    let named = |name: &str| process.called.file_name().is_some_and(|called| called == name);
    let ours = process.program.as_deref() == Some(inbox)
        || match process.called.canonicalize() {
            Ok(leads_to) => leads_to == inbox,
            Err(_) => process.program.is_none() && (named("inbox") || named("corvy")),
        };
    ours && process.args.first().is_some_and(|what| what == "mcp" || what == "door")
}

impl Reader<'_> {
    /// Whether this chat isn't to be seen here: it is kept from agents, or locked.
    pub fn hides(&self, chat: &str, network: Option<&str>) -> Result<bool> {
        Ok(self.blocked.hides(chat, network) || self.store.shuts(chat)?)
    }

    /// For the line in the list: how many chats are locked, and how many new messages they
    /// have. What is muted there says nothing, as in the list.
    pub fn locked(&self) -> Result<Value> {
        let sql = format!(
            "SELECT count(*), COALESCE(sum(CASE WHEN COALESCE(p.muted, r.muted) THEN 0 ELSE r.unread END), 0)
             FROM rooms r LEFT JOIN places p ON p.room_id = r.room_id WHERE {ANY_CHAT_SQL} AND r.room_id IN {}",
            locked_rooms!()
        );
        Ok(self.store.db.query_row(&sql, [], |r| Ok(json!({ "chats": r.get::<_, i64>(0)?, "unread": r.get::<_, i64>(1)? })))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AgentAccess;
    use crate::query::{tests::filled, ChatFilter, SearchFilter};

    const SHUT: &str = "the locked chats are shut";

    fn all(locked: bool) -> ChatFilter {
        ChatFilter { limit: 50, locked, ..Default::default() }
    }

    fn ids(chats: &Value) -> Vec<&str> {
        chats.as_array().unwrap().iter().map(|c| c["chat_id"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_session_is_known_by_the_program_behind_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let [inbox, corvy, other, gone] = ["inbox", "corvy", "other", "gone/inbox"].map(|name| home.join(name));
        std::fs::write(&inbox, "").unwrap();
        std::fs::write(&other, "").unwrap();
        std::os::unix::fs::symlink(&inbox, &corvy).unwrap();
        let is = |program: Option<&Path>, called: &Path, args: &[&str]| {
            serves(&Process { number: 2, program: program.map(Into::into), called: called.into(), args: args.iter().map(|a| a.to_string()).collect(), since: 0 }, &inbox)
        };
        for what in ["mcp", "door"] {
            assert!(is(Some(&inbox), &inbox, &[what]) && is(Some(&inbox), &corvy, &[what]) && is(Some(&inbox), Path::new("./inbox"), &[what]));
            // After an update: the old file is gone, or lies in the Trash.
            assert!(is(None, &inbox, &[what]) && is(None, &corvy, &[what]) && is(Some(&other), &corvy, &[what]));
            assert!(is(None, &gone, &[what]) && is(None, Path::new("corvy"), &[what]));
            // Another program, whatever it calls itself or is given to read.
            assert!(!is(Some(&other), &other, &[what]) && !is(Some(&other), &gone, &[what]) && !is(None, &home.join("gone/other"), &[what]));
            assert!(!is(Some(&other), &other, &["corvy", what]));
        }
        for args in [&["index"][..], &["status", "mcp"], &[]] {
            assert!(!is(Some(&inbox), &corvy, args));
        }
    }

    #[test]
    fn a_locked_chat_is_only_in_the_open_folder() {
        let (dir, st) = filled();
        st.add_space("Secret plans", true).unwrap();
        let label = crate::store::Label { workspace: "secret plans".into(), by_you: true, reason: None, sure: true, seen: None };
        st.set_workspace("!wa:x", &label).unwrap();
        st.lock("!wa:x", true).unwrap();
        for (pictures, blocked) in [(true, AgentAccess::default()), (false, AgentAccess::default()), (false, AgentAccess { chats: vec!["!li:x".into()], ..Default::default() })] {
            let agents = !blocked.chats.is_empty();
            let r = Reader { store: &st, owner: "@owner:x".into(), blocked, pictures };
            let list = r.list_chats(&all(false)).unwrap();
            assert_eq!(ids(&list), if agents { vec![] } else { vec!["!li:x"] });
            assert_eq!(r.list_chats(&all(true)).unwrap_err().to_string(), SHUT);
            for chat in [None, Some("!wa:x")] {
                let found = r.search("Donnerstag", &SearchFilter { chat, limit: 9, ..Default::default() }).unwrap();
                assert!(!found.to_string().contains("!wa:x"), "{found}");
            }
            let shut = all(true);
            assert_eq!(r.search("Donnerstag", &SearchFilter { within: Some(&shut), limit: 9, ..Default::default() }).unwrap_err().to_string(), SHUT);
            // The same words as for a chat that isn't there.
            let read = r.read_chat("!wa:x", 9, None, None, None).unwrap_err().to_string();
            assert_eq!(read, r.read_chat("!none:x", 9, None, None, None).unwrap_err().to_string().replace("!none:x", "!wa:x"));
            assert!(r.chat_info("!wa:x").is_err() && r.reactions_since("!wa:x", 0, 0).is_err());
            let stats = r.stats(None).unwrap();
            assert!(!stats["networks"].to_string().contains("whatsapp"), "{stats}");
            // The user made this space: in the window it stays, for others its name says too much.
            assert_eq!(stats.to_string().contains("Secret plans"), pictures);
            assert_eq!(r.hidden_chats().unwrap(), 1 + agents as i64);
            assert_eq!(r.locked().unwrap(), json!({ "chats": 1, "unread": 0 }));
        }
        let open = Store::open_read(&dir.path().join("i.sqlite")).unwrap().show_locked();
        let r = Reader { store: &open, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        // Open, it is still not among the others.
        assert_eq!(ids(&r.list_chats(&all(false)).unwrap()), ["!li:x"]);
        assert_eq!(ids(&r.list_chats(&all(true)).unwrap()), ["!wa:x"]);
        assert!(r.read_chat("!wa:x", 9, None, None, None).is_ok());
        let (shut, open) = (all(false), all(true));
        for (within, found) in [(None, "!li:x"), (Some(&shut), "!li:x"), (Some(&open), "!wa:x")] {
            assert_eq!(ids(&r.search("Donnerstag", &SearchFilter { within, limit: 9, ..Default::default() }).unwrap()), [found]);
        }
        st.lock("!wa:x", false).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        assert_eq!(r.list_chats(&all(false)).unwrap().as_array().unwrap().len(), 2);
        assert_eq!(r.hidden_chats().unwrap(), 0);
    }

    #[test]
    fn what_it_has_in_it_is_hidden_too() {
        let (_dir, st) = filled();
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let quotes = json!({"type":"m.room.message","event_id":"$quotes","sender":"@owner:x","origin_server_ts":9,
            "content":{"msgtype":"m.text","body":"Look","m.relates_to":{"m.in_reply_to":{"event_id":"$whatsapp"}}}});
        let photo = json!({"type":"m.room.message","event_id":"$photo","sender":"@owner:x","origin_server_ts":8,
            "content":{"msgtype":"m.image","body":"lake.jpg","url":"mxc://x/lake"}});
        ix.apply_sync(&json!({"rooms":{"join":{"!li:x":{"timeline":{"events":[quotes]}},"!wa:x":{"timeline":{"events":[photo]}}}}})).unwrap();
        st.lock("!wa:x", true).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let chat = r.read_chat("!li:x", 9, None, None, None).unwrap().to_string();
        assert!(chat.contains("Look") && !chat.contains("passt"), "{chat}");
        assert!(r.attachment("$photo").is_err());
        assert!(st.shuts_message("$photo").unwrap() && !st.shuts_message("$quotes").unwrap() && !st.shuts_message("$none").unwrap());
        st.lock("!wa:x", false).unwrap();
        assert!(r.read_chat("!li:x", 9, None, None, None).unwrap().to_string().contains("passt"));
        assert!(r.attachment("$photo").is_ok());
    }

    #[test]
    fn the_network_says_when_it_changes_there() {
        let (_dir, st) = filled();
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let says = |on: bool| {
            let event = json!({"type": LOCKED_THERE, "state_key": "", "event_id": "$lock", "sender": BRIDGE, "content": {"locked": on}});
            ix.apply_sync(&json!({"rooms":{"join":{"!wa:x":{"timeline":{"events":[event]}}}}})).unwrap();
            st.is_locked("!wa:x").unwrap()
        };
        let here = |on: bool| st.lock("!wa:x", on).unwrap();
        assert!(!says(false));
        here(true);
        assert!(says(false), "it was never locked there, so that is no news");
        assert!(says(true));
        here(false);
        assert!(!says(true), "the user has taken it out here");
        assert!(!says(false));
        assert!(says(true));
        assert!(!says(false), "taken out there");

        // One that is locked here before the network has said a word.
        st.lock("!li:x", true).unwrap();
        st.locked_there("!li:x", false).unwrap();
        assert!(st.is_locked("!li:x").unwrap());

        // What you locked here stays so, whatever is said there: it was locked there too, and
        // is taken out there.
        here(true);
        assert!(says(true) && says(false));
        // The same if you had taken it out here in between.
        here(false);
        assert!(says(true));
        here(false);
        here(true);
        assert!(says(false));
        here(false);
        assert!(!st.is_locked("!wa:x").unwrap(), "only you open it");
    }

    /// A room with one message, as a bridge makes it.
    fn room(id: &str, network: &str, channel: &str, login: &str) -> Value {
        json!({ id: {"state": {"events": [{"type": "m.bridge", "state_key": "b", "content": {"protocol": {"id": network}, "channel": {"id": channel, "fi.mau.receiver": login}}}]},
            "timeline": {"events": [{"type": "m.room.message", "event_id": format!("$in{id}"), "sender": "@ada:x", "origin_server_ts": 5, "content": {"msgtype": "m.text", "body": "Donnerstag"}}]}}})
    }

    fn bridge(dir: &Path, network: &str, sql: &str) {
        let home = dir.join("bridges").join(network);
        std::fs::create_dir_all(&home).unwrap();
        rusqlite::Connection::open(home.join("bridge.db")).unwrap().execute_batch(sql).unwrap();
    }

    #[test]
    fn a_locked_chat_is_locked_in_its_next_room() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let comes = |id: &str, network: &str, channel: &str, login: &str| {
            ix.apply_sync(&json!({"rooms": {"join": room(id, network, channel, login)}})).unwrap();
            let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
            let found = r.search("Donnerstag", &SearchFilter { limit: 50, ..Default::default() }).unwrap().to_string().contains(&format!("\"{id}\""));
            assert_eq!(found, !st.is_locked(id).unwrap(), "{id}");
            !found
        };
        assert!(!comes("!1:x", "whatsapp", "49@lid", "me") && !comes("!2:x", "whatsapp", "50@lid", "me"));
        st.lock("!1:x", true).unwrap();
        // Deleted on the phone, and somebody writes again; then all is connected anew.
        ix.apply_sync(&json!({"rooms": {"leave": {"!1:x": {}}}})).unwrap();
        assert!(comes("!3:x", "whatsapp", "49@lid", "me") && comes("!4:x", "whatsapp", "49@lid", "me"));
        assert!(!comes("!5:x", "whatsapp", "50@lid", "me") && !comes("!6:x", "signal", "49@lid", "me"), "another chat, another network");
        // Also if the same person writes to a new number of yours.
        assert!(comes("!7:x", "whatsapp", "49@lid", "my new number"));
        // You take it out: every room of it, so that the next one is open too. Not the chat of
        // your other number, nor the next one there.
        st.lock("!4:x", false).unwrap();
        assert!(["!1:x", "!3:x", "!4:x"].iter().all(|id| !st.is_locked(id).unwrap()) && st.is_locked("!7:x").unwrap());
        assert!(!comes("!8:x", "whatsapp", "49@lid", "me") && comes("!9:x", "whatsapp", "49@lid", "my new number"));
        assert!(["!1:x", "!3:x", "!4:x", "!8:x"].iter().all(|id| !st.is_locked(id).unwrap()), "what you chose in this account stays");
        // And lock it again: what was said in its old rooms is found no more.
        st.lock("!9:x", false).unwrap();
        st.lock("!8:x", true).unwrap();
        assert!(["!1:x", "!3:x", "!4:x", "!7:x", "!9:x"].iter().all(|id| st.is_locked(id).unwrap()));
        // A chat's new name or picture comes with the same words, and changes nothing.
        assert!(!st.is_locked("!2:x").unwrap() && !comes("!2:x", "whatsapp", "50@lid", "me"));
    }

    /// An index from before this knew rooms only. It learns which chat each is later, in whatever
    /// order, and by then you may have locked one of them.
    #[test]
    fn a_chat_locked_before_its_rooms_were_known_to_be_one() {
        for (first, second) in [("!locked:x", "!other:x"), ("!other:x", "!locked:x")] {
            let dir = tempfile::tempdir().unwrap();
            let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
            st.db.execute_batch("INSERT INTO rooms (room_id, network) VALUES ('!locked:x', 'signal'), ('!other:x', 'signal'), ('!not:x', 'signal')").unwrap();
            st.lock("!locked:x", true).unwrap();
            for (room, channel) in [(first, "group"), (second, "group"), ("!not:x", "another group")] {
                st.is_chat(room, channel, None).unwrap();
            }
            assert_eq!(["!locked:x", "!other:x", "!not:x"].map(|id| st.is_locked(id).unwrap()), [true, true, false], "{first} learns it first");
        }
    }

    #[test]
    fn what_the_network_says_is_about_one_account() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        for (id, login) in [("!1:x", "me"), ("!2:x", "me"), ("!3:x", "my other number")] {
            st.ensure_room(id, "join").unwrap();
            st.set_room_field(id, "network", Some("whatsapp")).unwrap();
            st.is_chat(id, "49@lid", Some(login)).unwrap();
        }
        let locked = || ["!1:x", "!2:x", "!3:x"].map(|id| st.is_locked(id).unwrap());
        st.locked_there("!2:x", true).unwrap();
        st.locked_there("!3:x", false).unwrap();
        assert_eq!(locked(), [true, true, false], "the old room too, but not the chat of the other account");
        st.locked_there("!2:x", false).unwrap();
        assert_eq!(locked(), [false; 3]);
    }

    #[test]
    fn a_person_with_two_names_is_one_chat() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        let comes = |id: &str, network: &str, channel: &str| {
            st.ensure_room(id, "join").unwrap();
            st.set_room_field(id, "network", Some(network)).unwrap();
            st.is_chat(id, channel, Some("me")).unwrap();
            st.is_locked(id).unwrap()
        };
        bridge(dir.path(), "whatsapp", "CREATE TABLE whatsmeow_lid_map (lid TEXT, pn TEXT); INSERT INTO whatsmeow_lid_map VALUES ('1', '12025550101'), ('2', '12025550102')");
        bridge(dir.path(), "signal", "CREATE TABLE signalmeow_recipients (aci_uuid TEXT, pni_uuid TEXT);
            INSERT INTO signalmeow_recipients VALUES ('aaaaaaaa-0000-0000-0000-000000000001', 'bbbbbbbb-0000-0000-0000-000000000001'), (NULL, 'bbbbbbbb-0000-0000-0000-000000000002')");
        let [aci, pni, other] = ["aaaaaaaa-0000-0000-0000-000000000001", "PNI:bbbbbbbb-0000-0000-0000-000000000001", "PNI:bbbbbbbb-0000-0000-0000-000000000002"];
        for (network, first, second, not) in [("whatsapp", "12025550101@s.whatsapp.net", "1@lid", "2@lid"), ("signal", pni, aci, other)] {
            for (first, second) in [(first, second), (second, first)] {
                st.db.execute("DELETE FROM rooms", []).unwrap();
                st.db.execute("DELETE FROM locks", []).unwrap();
                comes("!1:x", network, first);
                st.lock("!1:x", true).unwrap();
                assert!(comes("!2:x", network, second) && !comes("!3:x", network, not), "{second}");
                st.lock("!2:x", false).unwrap();
                assert!(!st.is_locked("!1:x").unwrap(), "{first}");
            }
        }

        // The bridge learns only after the room was made who it is with.
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let news = || { ix.apply_sync(&json!({"rooms": {"join": {"!3:x": {"timeline": {"events": []}}}}})).unwrap(); };
        for locked in ["!number:x", "!id:x"] {
            st.db.execute_batch("DELETE FROM rooms; DELETE FROM locks").unwrap();
            comes("!number:x", "whatsapp", "12025550109@s.whatsapp.net");
            comes("!id:x", "whatsapp", "9@lid");
            comes("!3:x", "whatsapp", "2@lid");
            st.lock(locked, true).unwrap();
            news();
            let now = || ["!number:x", "!id:x", "!3:x"].map(|id| st.is_locked(id).unwrap());
            assert_eq!(now().iter().filter(|on| **on).count(), 1);
            bridge(dir.path(), "whatsapp", "INSERT INTO whatsmeow_lid_map VALUES ('9', '12025550109')");
            news();
            assert_eq!(now(), [true, true, false], "{locked}");
            // Taken out, it stays out.
            st.lock(locked, false).unwrap();
            news();
            assert_eq!(now(), [false; 3]);
            bridge(dir.path(), "whatsapp", "DELETE FROM whatsmeow_lid_map WHERE lid = '9'");
        }

        // Nobody can say who is who: then rather one locked too many. That one can be taken out.
        bridge(dir.path(), "whatsapp", "DROP TABLE whatsmeow_lid_map");
        assert!(!comes("!4:x", "whatsapp", "3@lid"), "there is no chat that it could be");
        comes("!5:x", "whatsapp", "12025550103@s.whatsapp.net");
        st.lock("!5:x", true).unwrap();
        assert!(comes("!6:x", "whatsapp", "4@lid") && !comes("!7:x", "whatsapp", "5@g.us"));
        st.lock("!6:x", false).unwrap();
        assert!(!st.is_locked("!6:x").unwrap() && st.is_locked("!5:x").unwrap());
        // The account was removed, and its database with it.
        std::fs::remove_dir_all(dir.path().join("bridges")).unwrap();
        assert!(!comes("!8:x", "whatsapp", "6@lid"));
    }

    const BRIDGE: &str = "@whatsappbot:x";

    #[test]
    fn only_the_bridge_says_what_is_locked_there() {
        let (_dir, st) = filled();
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let says = |room: &str, sender: &str, key: Value, locked: Value| {
            let event = json!({"type": LOCKED_THERE, "state_key": key, "event_id": "$lock", "sender": sender, "content": {"locked": locked}});
            // In the state and in the timeline alike.
            for part in ["state", "timeline"] {
                ix.apply_sync(&json!({"rooms":{"join":{room:{part:{"events":[event]}}}}})).unwrap();
            }
            st.is_locked(room).unwrap()
        };
        let whatsapp = |sender: &str, key: Value, locked: Value| says("!wa:x", sender, key, locked);
        for on in [true, false] {
            // What it was stays, whether it is open or locked.
            whatsapp(BRIDGE, json!(""), json!(!on));
            for sender in ["@owner:x", "@whatsapp_lid-1:x", "@signalbot:x", "@whatsappbot:evil.example", "@whatsappbot:x.evil.example", ""] {
                assert_eq!(whatsapp(sender, json!(""), json!(on)), !on, "{sender}");
            }
            for key in [json!("x"), json!(null), json!(0)] {
                assert_eq!(whatsapp(BRIDGE, key.clone(), json!(on)), !on, "{key}");
            }
            for locked in [json!("false"), json!("true"), json!(0), json!(1), json!(null), json!({}), json!([])] {
                assert_eq!(whatsapp(BRIDGE, json!(""), locked.clone()), !on, "{locked}");
            }
        }
        // Whoever names another bot in the room isn't believed either.
        let bot = json!({"type": "m.bridge", "state_key": "b", "sender": "@owner:x", "content": {"protocol": {"id": "whatsapp"}, "bridgebot": "@owner:x"}});
        ix.apply_sync(&json!({"rooms":{"join":{"!wa:x":{"state":{"events":[bot]}}}}})).unwrap();
        whatsapp(BRIDGE, json!(""), json!(true));
        assert!(whatsapp("@owner:x", json!(""), json!(false)));
        // Another network: neither way, and what the user has locked stays so.
        assert!(!says("!li:x", BRIDGE, json!(""), json!(true)));
        st.lock("!li:x", true).unwrap();
        assert!(says("!li:x", BRIDGE, json!(""), json!(true)));
        assert!(says("!li:x", BRIDGE, json!(""), json!(false)));
    }

    #[test]
    fn a_new_room_may_say_so_before_it_says_where_it_is() {
        let (_dir, st) = filled();
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let lock = |on: bool| json!({"type": LOCKED_THERE, "state_key": "", "sender": BRIDGE, "content": {"locked": on}});
        let on = |network: &str| json!({"type": "m.bridge", "state_key": "b", "sender": BRIDGE, "content": {"protocol": {"id": network}, "bridgebot": BRIDGE}});
        let came = |room: &str, state: Value, timeline: Value| {
            ix.apply_sync(&json!({"rooms":{"join":{room:{"state":{"events":state},"timeline":{"events":timeline}}}}})).unwrap();
            st.is_locked(room).unwrap()
        };
        assert!(came("!1:x", json!([lock(true), on("whatsapp")]), json!([])));
        assert!(came("!2:x", json!([lock(true)]), json!([on("whatsapp")])));
        assert!(!came("!2:x", json!([]), json!([lock(false)])), "and it opens there");
        assert!(!came("!3:x", json!([lock(true)]), json!([on("whatsapp"), lock(false)])), "the last one counts");
        assert!(!came("!4:x", json!([lock(true), on("signal")]), json!([])));
        // In a sync of its own: until the room says where it is, a lock counts and nothing opens it.
        assert!(came("!5:x", json!([lock(true)]), json!([])));
        assert!(came("!5:x", json!([lock(false)]), json!([])));
        assert!(came("!5:x", json!([on("whatsapp")]), json!([])));
        assert!(!came("!5:x", json!([lock(false)]), json!([])));
    }

    #[test]
    fn claude_never_checks_what_was_said_in_it() {
        let (_dir, st) = filled();
        st.db.execute_batch("INSERT INTO transcripts (event_id, done, raw, at) VALUES ('$whatsapp', 1, 'passt', 0)").unwrap();
        let by_claude = || st.next_untidied(Some(&AgentAccess::default()), 1000).unwrap().map(|t| t.by_claude);
        assert_eq!(by_claude(), Some(true));
        st.lock("!wa:x", true).unwrap();
        assert_eq!(by_claude(), Some(false), "only here, on this Mac");
    }
}
