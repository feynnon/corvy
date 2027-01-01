//! What another program can do at the door besides sending: change the settings, put a
//! chat somewhere else in the list, say what was read, fetch a picture or a file, ask which
//! accounts are connected. None of that lies on the shelf. It needs the index, the server or
//! a bridge, and they may take their time: so it is done beside the conversation, one after
//! the other, and what the user writes meanwhile waits for none of it.

use super::{ended, later, no, not_given, tells, tells_no, No, NO_MESSAGE};
use crate::config::{index_path, AgentAccess, Owner};
use crate::files::by_the_mac;
use crate::matrix::{passes, reason, Client};
use crate::outbox::now;
use crate::picture::made_ready;
use crate::programs::{checksum, May, Program};
use crate::query::{Reader, A_CHAT_SQL};
use crate::settings::{self, By, What};
use crate::shelf::Shelf;
use crate::store::{Put, Seen, Store, NEWS_SQL};
use anyhow::Context;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub(super) const CAN: [&str; 6] = ["settings", "set", "put", "read", "get", "accounts"];

/// What came out of it: something that went wrong for now, a no, or what the answer says.
type Answer = anyhow::Result<Result<Value, No>>;

pub(super) struct Beside {
    jobs: Sender<Value>,
    works: JoinHandle<()>,
}

impl Beside {
    /// `key`: its checksum.
    pub(super) fn new(key: &str) -> Beside {
        let (jobs, lines) = channel::<Value>();
        let (shelf, key) = (Shelf::new(Shelf::path()), key.to_string());
        let works = std::thread::spawn(move || {
            // Whether the next one may be done: also if nobody listens any more.
            let answers = |line: &Value| {
                let done = catch_unwind(AssertUnwindSafe(|| as_program(&shelf, &key, |by| does(&shelf, by, line))));
                match done.unwrap_or_else(|_| no("other", "Corvy couldn’t do that.")) {
                    Ok(what) => tells(&json!({ "n": line["n"], "ok": what })),
                    // The conversation says it, and is over.
                    Err(No("key", _)) => return false,
                    Err(why) => tells_no(Some(&line["n"]))(why),
                }
                true
            };
            std::thread::scope(|all| for line in lines {
                if line["do"] == "accounts" {
                    // A bridge that hangs is waited for alone.
                    all.spawn(move || answers(&line));
                } else if !answers(&line) {
                    return;
                }
            });
        });
        Beside { jobs, works }
    }

    pub(super) fn takes(&self, line: Value) {
        let _ = self.jobs.send(line);
    }

    /// Nothing more comes. What was asked for already is still done.
    pub(super) fn ends(self) {
        drop(self.jobs);
        let _ = self.works.join();
    }
}

/// Whether the key still counts is looked at right before. The shelf isn't held meanwhile:
/// the window needs it for what the user writes.
fn as_program(shelf: &Shelf, key: &str, does: impl FnOnce(&str) -> Answer) -> Result<Value, No> {
    let name = |all: &mut Vec<Program>| all.iter().find(|p| p.key == key && p.may == May::Yes).map(|p| p.name.clone());
    match shelf.programs(name) {
        Err(e) => later(&e),
        Ok(None) => ended(),
        Ok(Some(name)) => does(&name).unwrap_or_else(|e| later(&e)),
    }
}

fn does(shelf: &Shelf, by: &str, line: &Value) -> Answer {
    match line["do"].as_str() {
        Some("settings") => settings().map(Ok),
        Some("set") => set(by, line),
        Some("put") => put(shelf, line),
        Some("read") => read(shelf, line),
        Some("get") => get(line),
        _ => accounts().map(Ok),
    }
}

fn done() -> Answer {
    Ok(Ok(json!({})))
}

fn all(store: &Store) -> anyhow::Result<Reader<'_>> {
    Ok(Reader { store, owner: Owner::load()?.user_id, blocked: Default::default(), pictures: false })
}

/// What can be set and how it is: the window's list, without what its buttons need.
fn settings() -> anyhow::Result<Value> {
    let store = Store::open_read(&index_path())?;
    let (list, trouble) = settings::list(&all(&store)?)?;
    let shown = list.into_iter().map(|mut s| {
        let locked = What::from_key(s["name"].as_str().unwrap_or_default()).is_ok_and(|what| what.is_locked());
        let mut one = json!({ "locked": locked });
        for word in ["name", "part", "title", "about", "network", "on", "protects_you", "waits"] {
            if !s[word].is_null() {
                one[word] = s[word].take();
            }
        }
        one
    });
    Ok(json!({ "settings": shown.collect::<Vec<_>>(), "trouble": trouble }))
}

/// Whether new messages come, for each network. Whose account it is stays here.
fn accounts() -> anyhow::Result<Value> {
    let all = crate::accounts(&Owner::load()?);
    let list = all.as_object().into_iter().flatten().map(|(network, a)| {
        let state = match a["connected"].as_bool() {
            Some(true) => "connected",
            Some(false) if a["login_ended"] == true => "logged_out",
            Some(false) => "none",
            None => "silent",
        };
        json!({ "network": network, "state": state })
    });
    Ok(json!({ "accounts": list.collect::<Vec<_>>() }))
}

/// Turns one on or off. The window says that this program did.
fn set(by: &str, line: &Value) -> Answer {
    let (Some(name), Some(on)) = (line["name"].as_str(), line["on"].as_bool()) else {
        return Ok(no("bad", "It doesn’t say which setting, or whether on or off."));
    };
    let store = changes()?;
    let Ok(what) = settings::named(name, &all(&store)?) else {
        // Unless the file that says so can't be read.
        AgentAccess::load()?;
        return Ok(no("no_setting", "There is no such setting."));
    };
    if on && what.is_locked() {
        return if what.get(&store)? { done() } else { Ok(no("locked", "Only Corvy’s window on your Mac can turn this on.")) };
    }
    settings::set(&store, &what, on, By::Program(by))?;
    done()
}

/// The index, to change something in it. It has to be there: this makes none.
fn changes() -> anyhow::Result<Store> {
    Store::open_read(&index_path())?;
    Store::open(&index_path())
}

/// For so long it waits for the index to hear of what the server has.
const SOON: Duration = Duration::from_secs(5);

/// Where the message `event` stands in this chat.
fn came(shelf: &Shelf, store: &Store, chat: &str, event: Option<&str>) -> anyhow::Result<Result<Option<Seen>, No>> {
    let is_chat = format!("SELECT EXISTS (SELECT 1 FROM rooms r WHERE r.room_id = ?1 AND {A_CHAT_SQL})");
    if !store.db.query_row(&is_chat, [chat], |r| r.get(0))? {
        return Ok(no("no_chat", "There is no such chat."));
    }
    let Some(event) = event else { return Ok(Ok(None)) };
    let asked = Instant::now();
    loop {
        let seen = "SELECT ts, rowid FROM events WHERE event_id = ?1 AND room_id = ?2";
        let seen = store.db.query_row(seen, [event, chat], |r| Ok(Seen { ts: r.get(0)?, row: r.get(1)? })).optional()?;
        return Ok(match seen {
            Some(_) => Ok(seen),
            None if !shelf.has_event(chat, event)? => no("no_message", NO_MESSAGE),
            None if asked.elapsed() > SOON => later(&anyhow::anyhow!("what was sent isn't in the index yet")),
            None => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        });
    }
}

/// Pins, mutes, settles or snoozes a chat, or takes that back.
fn put(shelf: &Shelf, line: &Value) -> Answer {
    let how = match (line["how"].as_str(), line["until"].as_i64()) {
        (Some("settle"), _) => Put::Settle,
        (Some("snooze"), Some(until)) => Put::Snooze { until },
        (Some("front"), _) => Put::Front,
        (Some("mute"), _) => Put::Mute,
        (Some("unmute"), _) => Put::Unmute,
        (Some("pin"), _) => Put::Pin,
        (Some("unpin"), _) => Put::Unpin,
        _ => return Ok(no("bad", "It doesn’t say what to do with the chat, or until when.")),
    };
    let Some(chat) = line["chat_id"].as_str() else { return Ok(no("bad", "It doesn’t say which chat.")) };
    let store = changes()?;
    match came(shelf, &store, chat, line["event_id"].as_str())? {
        Err(why) => Ok(Err(why)),
        Ok(seen) => {
            store.put_seen(&[chat.into()], how, seen, now())?;
            done()
        }
    }
}

/// Waits for the index to have all that the server has of this chat. False: it takes longer.
fn is_all_here(client: &Client, store: &Store, chat: &str) -> anyhow::Result<bool> {
    let asked = Instant::now();
    while let Some(since) = store.get_state("next_batch")? {
        if !client.has_more(chat, &since)? {
            return Ok(true);
        }
        while store.get_state("next_batch")?.as_ref() == Some(&since) {
            if asked.elapsed() > SOON {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Ok(false)
}

/// The user has read this chat up to there. The server then counts nothing in it as
/// unread, also what has come since. So it is only told about the newest, and what is newer
/// the index has to know first.
fn read(shelf: &Shelf, line: &Value) -> Answer {
    let (Some(chat), Some(event)) = (line["chat_id"].as_str(), line["event_id"].as_str()) else {
        return Ok(no("bad", "It doesn’t say up to which message."));
    };
    let (owner, store) = (Owner::load()?, Store::open_read(&index_path())?);
    let seen = match came(shelf, &store, chat, Some(event))? {
        Err(why) => return Ok(Err(why)),
        Ok(seen) => seen.context("it isn't there")?,
    };
    let client = Client::new(&owner.homeserver, &owner.access_token);
    if !is_all_here(&client, &store, chat)? {
        return Ok(later(&anyhow::anyhow!("what came last isn't in the index yet")));
    }
    let news = format!("SELECT {NEWS_SQL} FROM rooms r, (SELECT ?3 AS seen, ?4 AS seen_row) p WHERE r.room_id = ?2");
    if store.db.query_row(&news, (&owner.user_id, chat, seen.ts, seen.row), |r| r.get(0))? {
        return Ok(no("too_late", "There is a newer message in this chat, so it stays as it was."));
    }
    match client.mark_read(chat, event) {
        Ok(_) => done(),
        Err(e) => Ok(no(if passes(&e) { "later" } else { "other" }, reason(&e))),
    }
}

/// Puts the file of a message into the caller's folder: as it was sent, or a picture of it
/// no side of which is longer than `longest`. That one is drawn anew where nothing can
/// happen (picture.rs), and is always a JPEG or a PNG.
fn get(line: &Value) -> Answer {
    let (Some(event), Some(into)) = (line["event_id"].as_str(), line["into"].as_str().map(Path::new)) else {
        return Ok(no("bad", "It doesn’t say which file, or where to."));
    };
    let longest = match line.get("longest").filter(|longest| !longest.is_null()).map(|longest| longest.as_u64()) {
        None => None,
        Some(Some(longest @ 1..=LONGEST)) => Some(longest as u32),
        Some(_) => return Ok(no("bad", "A picture can’t be made that large.")),
    };
    if !into.is_absolute() || !into.is_dir() {
        return Ok(no("bad", "There is no such folder."));
    }
    let (owner, store) = (Owner::load()?, Store::open_read(&index_path())?);
    let about = "SELECT media_url, coalesce(mimetype, 'application/octet-stream'), kind FROM events e JOIN rooms r USING (room_id)
        WHERE event_id = ?1 AND redacted = 0 AND ";
    let has = store.db.query_row(&format!("{about}{A_CHAT_SQL}"), [event], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)));
    let Some((url, mime, kind)) = has.optional()? else { return Ok(no("no_message", NO_MESSAGE)) };
    let Some(url) = url else { return Ok(no("no_file", "There is no file in this message.")) };
    let whole = || Client::new(&owner.homeserver, &owner.access_token).download(&url);
    let drawn = |bytes: Vec<u8>, longest| {
        made_ready(&std::env::current_exe()?, &bytes, true, longest).map(|made| (made.bytes, made.about.mime)).map_err(|e| if by_the_mac(&e) { e } else { e.context(NoPicture) })
    };
    let found = match (longest, kind.as_str()) {
        (None, _) => whole().map(|bytes| (bytes, mime)),
        (Some(longest), "image" | "sticker") => whole().and_then(|bytes| drawn(bytes, longest)),
        (Some(longest), "video") => store.still(event)?.ok_or_else(|| NoPicture.into()).and_then(|still| drawn(still, longest)),
        _ => Err(NoPicture.into()),
    };
    let (bytes, mime) = match found {
        Ok(found) => found,
        Err(e) if e.is::<NoPicture>() => return Ok(no("no_file", "There is no picture of this.")),
        Err(e) => return Ok(not_given(&e, "no_file")),
    };
    let name = checksum(&json!([event, longest]).to_string());
    let path = writes(into, &name[..32], &bytes)?;
    Ok(Ok(json!({ "path": path, "mime": mime, "bytes": bytes.len() })))
}

/// As large as WhatsApp sends one in its best quality.
const LONGEST: u64 = 4096;

#[derive(Debug)]
struct NoPicture;

impl std::fmt::Display for NoPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "there is no picture of this")
    }
}

impl std::error::Error for NoPicture {}

/// All of it or nothing, only for the user to read. The name says nothing about the
/// message, and nothing from a stranger is in it.
fn writes(into: &Path, name: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
    let (path, part) = (into.join(name), into.join(format!(".{name}.{}", std::process::id())));
    let done = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part).and_then(|mut file| file.write_all(bytes)).and_then(|()| std::fs::rename(&part, &path));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }
    Ok(path)
}
