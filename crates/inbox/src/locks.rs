//! Chats the user has locked, as WhatsApp has it: they are away from the list, the search
//! and every count, in a folder of their own that opens with Touch ID or the Mac's
//! password. Agents, the command line and other programs never see them, whatever they ask
//! for: nothing but the window can open the folder, and only it takes a chat out again.
//!
//! So whoever reads the index doesn't have to think of it. `A_CHAT_SQL` leaves them out, and
//! a `Store` shows one only after `show_locked`, which the window calls once it has asked.
//!
//! The lock is Corvy's own, for a chat on any network. If WhatsApp says that a chat is
//! locked there, it is locked here too: see `LOCKED_THERE`.

use anyhow::{bail, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::config;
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

/// What a room says about the lock on WhatsApp: `{"locked": true}`, from the bridge. Nothing
/// sets it yet; the bridge as it is leaves it out.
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

    pub fn lock(&self, room: &str, on: bool) -> Result<()> {
        self.db.execute(
            "INSERT INTO locks (room_id, locked) VALUES (?1, ?2) ON CONFLICT(room_id) DO UPDATE SET locked = excluded.locked",
            params![room, on],
        )?;
        Ok(())
    }

    /// What the network says. It counts when it changes there: a chat that the user has taken
    /// out here isn't locked again each time the bridge repeats what was. And one that the
    /// user has locked here doesn't open because it never was locked there.
    pub(crate) fn locked_there(&self, room: &str, on: bool) -> Result<()> {
        self.db.execute(
            "INSERT INTO locks (room_id, locked, there) VALUES (?1, ?2, ?2)
             ON CONFLICT(room_id) DO UPDATE SET locked = excluded.there OR (locked AND there IS NULL), there = excluded.there
             WHERE there IS NOT excluded.there",
            params![room, on],
        )?;
        Ok(())
    }
}

/// Once, with the first lock: an agent's session (`inbox mcp`) from before this version goes
/// on as it began, and knows nothing of locked chats. So it ends here, and the agent has no
/// chats until its program starts a new one, some only when they are opened again. Whatever
/// goes wrong with it is only said: the chat is locked.
pub fn end_old_sessions(store: &Store) {
    const DONE: &str = "locks_known";
    let end = || -> Result<()> {
        if cfg!(test) || store.get_state(DONE)?.is_some() {
            return Ok(());
        }
        let link = config::data_dir().join("bin/inbox");
        let real = link.canonicalize()?;
        // When it came to this Mac, whenever it was built.
        let installed = std::fs::metadata(&real)?.ctime();
        let age = jiff::Timestamp::now().as_second() - installed;
        let all = Command::new("/bin/ps").args(["-axo", "pid=,etime=,args="]).stdin(Stdio::null()).output()?;
        for process in older(&String::from_utf8_lossy(&all.stdout), &[&link, &real], age) {
            Command::new("/bin/kill").arg(process).stdin(Stdio::null()).status()?;
        }
        store.set_state(DONE, "1")
    };
    if let Err(e) = end() {
        eprintln!("agents' sessions from before may still see locked chats: {e:#}");
    }
}

/// The numbers of the processes in `ps` that serve agents with one of these programs, and
/// have for longer than `age` seconds.
fn older<'a>(ps: &'a str, programs: &[&Path], age: i64) -> Vec<&'a str> {
    let seconds = |etime: &str| -> Option<i64> {
        let (days, rest) = etime.split_once('-').unwrap_or(("0", etime));
        let parts: Vec<i64> = rest.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        Some(parts.iter().fold(0, |sum, part| sum * 60 + part) + days.parse::<i64>().ok()? * 86_400)
    };
    ps.lines()
        .filter_map(|line| {
            let (process, rest) = line.trim_start().split_once(' ')?;
            let (etime, args) = rest.trim_start().split_once(' ')?;
            let program = args.trim().strip_suffix(" mcp")?;
            (programs.iter().any(|p| Path::new(program) == *p) && seconds(etime)? > age).then_some(process)
        })
        .collect()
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
    fn only_sessions_from_before_end() {
        let [link, real] = ["/x/Library/Application Support/local-inbox/bin/inbox", "/Applications/Corvy.app/Contents/Helpers/inbox"];
        let ps = format!("  100       05:00 {link} mcp\n  101    02:00:00 {link} mcp\n  102 01-00:00:01 {real} mcp\n  103 03-00:00:00 {real} index\n  104 03-00:00:00 /opt/inbox mcp\n  105 03-00:00:00 grep {link} mcp\n");
        assert_eq!(older(&ps, &[Path::new(link), Path::new(real)], 3600), ["101", "102"]);
        assert_eq!(older(&ps, &[Path::new(link), Path::new(real)], 9 * 86_400), [""; 0]);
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
            assert!(r.chat_info("!wa:x").is_err());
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
