//! The local index: one SQLite file (WAL). The indexer writes the messages.
//! The app and the MCP server read; they write only into `workspaces`, and the
//! app into `spaces`, `places`, a transcript's fixes and the user's reactions
//! (react.rs).

use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;

use crate::bridged;
use crate::config::{network, AgentAccess, BRIDGES};
use crate::kinds::in_a_line;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS state (key TEXT PRIMARY KEY, value TEXT);

CREATE TABLE IF NOT EXISTS rooms (
  room_id TEXT PRIMARY KEY,
  name TEXT,
  topic TEXT,
  avatar TEXT,
  -- From the m.bridge state event: linkedin, whatsapp, …; NULL for rooms no
  -- bridge owns (the server's admin room, a bridge bot's management chat).
  network TEXT,
  bridge_bot TEXT,
  -- Which chat of the network it is, as the bridge calls it, and for a chat with one
  -- person which account of yours is in it. The same chat may get another room (locks.rs).
  channel TEXT,
  login TEXT,
  is_space INTEGER NOT NULL DEFAULT 0,
  is_dm INTEGER NOT NULL DEFAULT 0,
  membership TEXT NOT NULL DEFAULT 'join',
  last_ts INTEGER,
  unread INTEGER NOT NULL DEFAULT 0,
  -- Muted on the network, on the phone for example.
  muted INTEGER NOT NULL DEFAULT 0,
  -- Where paging back through history continues; NULL once at the start.
  history_token TEXT,
  history_complete INTEGER NOT NULL DEFAULT 0,
  -- How many reactions one person can give a message here: 0 none, 1 (a new
  -- one replaces it), or more; NULL while the bridge hasn't said.
  reactions_each INTEGER,
  -- The only emojis the chat takes (JSON); NULL: any.
  reactions_only TEXT,
  -- Which files the chat takes, in the bridge's words (JSON, files.rs); NULL
  -- while it hasn't said.
  files_taken TEXT,
  -- When the bridge made the chat here (ms). What is older came with the history.
  created INTEGER,
  -- Who runs a group: their Matrix ids (JSON); NULL while nobody has said.
  admins TEXT
);

CREATE TABLE IF NOT EXISTS members (
  room_id TEXT NOT NULL,
  user_id TEXT NOT NULL,
  display_name TEXT,
  membership TEXT,
  -- Their picture (mxc://…); NULL if there is none or they don't show it.
  avatar TEXT,
  -- When they came in (ms), or a later time at which they were there already.
  since INTEGER,
  PRIMARY KEY (room_id, user_id)
);

-- Up to which message someone else has read a chat (marks.rs); a second row if one is
-- at a message that isn't here.
CREATE TABLE IF NOT EXISTS marks (
  room_id TEXT NOT NULL,
  user_id TEXT NOT NULL,
  event_id TEXT NOT NULL,
  PRIMARY KEY (room_id, user_id, event_id)
) WITHOUT ROWID;

-- How far a message of yours got, as its bridge says (`Got` in marks.rs).
CREATE TABLE IF NOT EXISTS arrivals (
  event_id TEXT PRIMARY KEY,
  got INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS events (
  event_id TEXT PRIMARY KEY,
  room_id TEXT NOT NULL,
  sender TEXT NOT NULL,
  ts INTEGER NOT NULL,
  -- text, notice, emote, image, file, video, audio, location, sticker, other
  kind TEXT NOT NULL,
  body TEXT,
  media_url TEXT,
  file_name TEXT,
  mimetype TEXT,
  reply_to TEXT,
  thread_root TEXT,
  -- Set on an edit: the event it replaces. Edits are not listed as messages
  -- of their own; their text replaces the original's.
  replaces TEXT,
  redacted INTEGER NOT NULL DEFAULT 0,
  -- Why what was sent isn't here (bridged.rs): 'gone' from the phone too,
  -- 'phone' has it maybe, 'copy 19' and the like: a second version of another
  -- message, which it then replaces. NULL: all of it is here.
  missing TEXT,
  -- About a file (JSON): size in bytes, duration in ms, w and h; gif: a video
  -- that plays like one, voice: someone speaking, once: to be looked at only
  -- once. As the message says it.
  info TEXT,
  -- Of a location: "latitude,longitude" (place.rs).
  geo TEXT,
  -- What came along with a link in its text (JSON, links.rs).
  link TEXT,
  -- The poll in it (JSON, polls.rs), whose votes are in `votes`.
  poll TEXT,
  -- What the window called it when it sent it (outbox.rs in the app), so that
  -- it knows its own message again. NULL: it came from elsewhere.
  txn TEXT
);
CREATE INDEX IF NOT EXISTS events_room_ts ON events (room_id, ts);
-- Who wrote how much where, for contacts.rs: five times as fast with it.
CREATE INDEX IF NOT EXISTS events_who ON events (room_id, sender, ts) WHERE replaces IS NULL AND kind != 'notice';
CREATE INDEX IF NOT EXISTS events_replaces ON events (replaces) WHERE replaces IS NOT NULL;

CREATE TABLE IF NOT EXISTS reactions (
  event_id TEXT PRIMARY KEY,
  room_id TEXT NOT NULL,
  target TEXT NOT NULL,
  sender TEXT NOT NULL,
  key TEXT NOT NULL,
  ts INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS reactions_target ON reactions (target);

-- Your reactions that no longer count, for a day: a bridge may still say that
-- one wasn't taken back, and the indexer may be ahead of the app.
CREATE TABLE IF NOT EXISTS reactions_over (
  event_id TEXT PRIMARY KEY,
  room_id TEXT NOT NULL,
  target TEXT NOT NULL,
  sender TEXT NOT NULL,
  key TEXT NOT NULL,
  ts INTEGER NOT NULL,
  -- The event that took it back; NULL if it never arrived.
  redaction TEXT,
  at INTEGER NOT NULL
);
-- What a bridge says about a message or a reaction.
CREATE INDEX IF NOT EXISTS events_notice_about ON events (reply_to) WHERE kind = 'notice' AND reply_to IS NOT NULL;

CREATE INDEX IF NOT EXISTS events_audio ON events (ts) WHERE kind = 'audio';

-- What was said in a voice message. The text itself goes into events.body,
-- so chats, search and agents have it like any other message.
CREATE TABLE IF NOT EXISTS transcripts (
  event_id TEXT PRIMARY KEY,
  done INTEGER NOT NULL DEFAULT 0,
  -- Only those the message itself is to blame for.
  tries INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  -- The last try. For one to tidy, not before then.
  at INTEGER NOT NULL,
  -- The words as they were heard. events.body has them too until they are
  -- tidied: then it has the readable version.
  raw TEXT,
  -- 0: as heard, 1: tidied on this Mac, 2: also checked by Claude.
  tidied INTEGER NOT NULL DEFAULT 0,
  tidy_tries INTEGER NOT NULL DEFAULT 0,
  -- The tidied text as it stands in events.body, and the words put right in
  -- it (JSON, see Fix).
  shown TEXT,
  fixes TEXT
);

CREATE INDEX IF NOT EXISTS events_picture ON events (ts) WHERE kind IN ('image', 'file');

-- The text in a picture, read on this Mac; '' if there is none. Kept apart
-- from the message, whose text is only what the sender wrote.
CREATE TABLE IF NOT EXISTS picture_texts (
  id INTEGER PRIMARY KEY,
  event_id TEXT NOT NULL UNIQUE,
  text TEXT NOT NULL DEFAULT '',
  done INTEGER NOT NULL DEFAULT 0,
  tries INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  at INTEGER NOT NULL
);

-- The first picture of a video, small and as a JPEG. The window makes it once, or it
-- would read the whole file each time. It belongs to the file it was made from.
CREATE TABLE IF NOT EXISTS stills (
  event_id TEXT PRIMARY KEY,
  media_url TEXT NOT NULL,
  picture BLOB NOT NULL,
  -- How long the video is: not every message says so.
  ms INTEGER
);

-- Which space a chat is in, as far as someone has said so. The networks can't
-- give this back: don't delete it.
CREATE TABLE IF NOT EXISTS workspaces (
  room_id TEXT PRIMARY KEY,
  -- For a chat in a space the user made: where it was before. A Corvy from
  -- before such spaces shows that.
  workspace TEXT NOT NULL CHECK (workspace IN ('work', 'private')),
  -- The space the user made that the chat is in. It counts while `space_at` is
  -- `at`: such an older Corvy sets only `at`, and then its choice is the newer.
  space TEXT,
  space_at INTEGER,
  -- 'you' or 'agent'; an agent never overrides you.
  by TEXT NOT NULL CHECK (by IN ('you', 'agent')),
  reason TEXT,
  sure INTEGER NOT NULL DEFAULT 1,
  -- How many messages the agent went by; NULL if it didn't say. A chat sorted
  -- on hardly any is looked at again once there are more.
  seen INTEGER,
  -- You have seen an agent's choice and left it.
  reviewed INTEGER NOT NULL DEFAULT 0,
  at INTEGER NOT NULL
);

-- Chats in the folder that opens with Touch ID (locks.rs).
CREATE TABLE IF NOT EXISTS locks (
  room_id TEXT PRIMARY KEY,
  -- What you said in the window: 1 locked, 0 taken out of what is locked on the network.
  -- NULL: nothing, then it is as there.
  here INTEGER,
  -- What the network said last; NULL: nothing yet.
  there INTEGER,
  locked INTEGER NOT NULL GENERATED ALWAYS AS (COALESCE(here, there, 0)) VIRTUAL
);

-- Where you put a chat in the list. It stays on this Mac: the networks don't
-- hear of it, and they can't give it back either.
CREATE TABLE IF NOT EXISTS places (
  room_id TEXT PRIMARY KEY,
  -- NULL: as on the network.
  muted INTEGER,
  pinned INTEGER NOT NULL DEFAULT 0,
  place TEXT NOT NULL DEFAULT 'active' CHECK (place IN ('active', 'snoozed', 'settled')),
  -- When a snoozed chat comes back (ms).
  until INTEGER,
  at INTEGER NOT NULL,
  -- The chat's newest message then. A later one from someone else brings a
  -- snoozed or settled chat back.
  seen INTEGER NOT NULL,
  -- Of several with the same time the row of the last of them: WhatsApp counts in
  -- seconds. NULL: all of them.
  seen_row INTEGER
);

CREATE VIRTUAL TABLE IF NOT EXISTS events_fts USING fts5(
  body, content='events', content_rowid='rowid',
  tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS events_ai AFTER INSERT ON events BEGIN
  INSERT INTO events_fts(rowid, body) VALUES (new.rowid, new.body);
END;
CREATE TRIGGER IF NOT EXISTS events_ad AFTER DELETE ON events BEGIN
  INSERT INTO events_fts(events_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
END;
CREATE TRIGGER IF NOT EXISTS events_au AFTER UPDATE OF body ON events BEGIN
  INSERT INTO events_fts(events_fts, rowid, body) VALUES ('delete', old.rowid, old.body);
  INSERT INTO events_fts(rowid, body) VALUES (new.rowid, new.body);
END;

CREATE VIRTUAL TABLE IF NOT EXISTS picture_texts_fts USING fts5(
  text, content='picture_texts', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER IF NOT EXISTS picture_texts_ai AFTER INSERT ON picture_texts BEGIN
  INSERT INTO picture_texts_fts(rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER IF NOT EXISTS picture_texts_ad AFTER DELETE ON picture_texts BEGIN
  INSERT INTO picture_texts_fts(picture_texts_fts, rowid, text) VALUES ('delete', old.id, old.text);
END;
CREATE TRIGGER IF NOT EXISTS picture_texts_au AFTER UPDATE OF text ON picture_texts BEGIN
  INSERT INTO picture_texts_fts(picture_texts_fts, rowid, text) VALUES ('delete', old.id, old.text);
  INSERT INTO picture_texts_fts(rowid, text) VALUES (new.id, new.text);
END;
"#;

pub struct Store {
    pub db: Connection,
    /// Only after `show_locked` (locks.rs).
    pub(crate) shows_locked: bool,
}

/// A message as the indexer stores it.
#[derive(Debug, Default, Clone)]
pub struct Event {
    pub event_id: String,
    pub room_id: String,
    pub sender: String,
    pub ts: i64,
    pub kind: String,
    pub body: Option<String>,
    pub media_url: Option<String>,
    pub file_name: Option<String>,
    pub mimetype: Option<String>,
    pub reply_to: Option<String>,
    pub thread_root: Option<String>,
    pub replaces: Option<String>,
    pub redacted: bool,
    pub missing: Option<String>,
    pub info: Option<String>,
    pub geo: Option<String>,
    pub link: Option<String>,
    pub poll: Option<String>,
    pub txn: Option<String>,
}

/// Someone's reaction to a message, `target`.
#[derive(Debug, Default, Clone)]
pub struct Reaction {
    pub event_id: String,
    pub room_id: String,
    pub target: String,
    pub sender: String,
    pub key: String,
    pub ts: i64,
}

/// Which reactions a chat takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Allowed {
    /// How many one person can give a message; 0: none, or not known.
    pub each: i64,
    /// Only these emojis.
    pub only: Option<Vec<String>>,
}

/// Whether something new is in a chat since it was put away: a message from
/// someone else, not a notice. Needs `rooms r` and `places p`, the owner as ?1.
pub(crate) const NEWS_SQL: &str = "EXISTS (SELECT 1 FROM events n WHERE n.room_id = r.room_id
    AND n.ts >= p.seen AND (n.ts > p.seen OR n.rowid > p.seen_row) AND n.sender != ?1 AND n.sender != COALESCE(r.bridge_bot, '') AND n.kind != 'notice'
    AND n.replaces IS NULL AND n.redacted = 0)";

/// How a bridge starts a notice about something that wasn't sent.
pub const FAILED: &str = "⚠️";

/// A transcript to tidy.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub event_id: String,
    pub room_id: String,
    pub raw: String,
    pub tidied: i64,
    /// Claude may see it, too.
    pub by_claude: bool,
}

/// A word in a transcript that was put right, or could be.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Fix {
    pub heard: String,
    pub meant: String,
    /// Looked up on the web.
    #[serde(default)]
    pub searched: bool,
    #[serde(default)]
    pub state: FixState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FixState {
    /// In the text.
    #[default]
    Done,
    /// The model wasn't sure: the text has the word as heard.
    Maybe,
    /// Taken back by the user.
    Undone,
}

/// Where `word` stands in `text` as a whole word (byte positions).
fn find_word<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices(word).map(|(i, _)| i).filter(move |&i| {
        !word.is_empty()
            && !text[..i].chars().next_back().is_some_and(char::is_alphanumeric)
            && !text[i + word.len()..].chars().next().is_some_and(char::is_alphanumeric)
    })
}

/// What `rooms.admins` says.
pub(crate) fn admins_from(kept: Option<String>) -> HashSet<String> {
    kept.and_then(|k| serde_json::from_str(&k).ok()).unwrap_or_default()
}

/// The spaces, and columns that came after the first release of a table.
fn add_missing(db: &Connection) -> Result<()> {
    let has_in = |db: &Connection, table: &str, column: &str| -> rusqlite::Result<bool> {
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            [table, column],
            |r| r.get(0),
        )
    };
    let has = |db: &Connection, column: &str| has_in(db, "transcripts", column);
    if has(db, "raw")?
        && has(db, "shown")?
        && has_in(db, "members", "avatar")?
        && has_in(db, "members", "since")?
        && has_in(db, "rooms", "muted")?
        && has_in(db, "rooms", "channel")?
        && has_in(db, "rooms", "reactions_only")?
        && has_in(db, "rooms", "files_taken")?
        && has_in(db, "rooms", "created")?
        && has_in(db, "rooms", "admins")?
        && has_in(db, "workspaces", "space_at")?
        && has_in(db, "spaces", "id")?
        && has_in(db, "events", "missing")?
        && has_in(db, "events", "info")?
        && has_in(db, "events", "geo")?
        && has_in(db, "events", "txn")?
        && has_in(db, "events", "link")?
        && has_in(db, "events", "poll")?
        && has_in(db, "places", "seen_row")?
    {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
    // Another process may have added them while this one waited.
    if !has(&tx, "raw")? {
        tx.execute_batch(
            "ALTER TABLE transcripts ADD COLUMN raw TEXT;
             ALTER TABLE transcripts ADD COLUMN tidied INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE transcripts ADD COLUMN tidy_tries INTEGER NOT NULL DEFAULT 0;
             UPDATE transcripts SET raw = (SELECT body FROM events e WHERE e.event_id = transcripts.event_id) WHERE done = 1;",
        )?;
    }
    if !has(&tx, "shown")? {
        tx.execute_batch(
            "ALTER TABLE transcripts ADD COLUMN shown TEXT;
             ALTER TABLE transcripts ADD COLUMN fixes TEXT;
             UPDATE transcripts SET shown = (SELECT body FROM events e WHERE e.event_id = transcripts.event_id) WHERE tidied = 1;",
        )?;
    }
    if !has_in(&tx, "members", "avatar")? {
        tx.execute_batch("ALTER TABLE members ADD COLUMN avatar TEXT;")?;
    }
    if !has_in(&tx, "members", "since")? {
        tx.execute_batch("ALTER TABLE members ADD COLUMN since INTEGER;")?;
    }
    if !has_in(&tx, "rooms", "muted")? {
        tx.execute_batch("ALTER TABLE rooms ADD COLUMN muted INTEGER NOT NULL DEFAULT 0;")?;
    }
    if !has_in(&tx, "rooms", "channel")? {
        tx.execute_batch("ALTER TABLE rooms ADD COLUMN channel TEXT; ALTER TABLE rooms ADD COLUMN login TEXT;")?;
    }
    if !has_in(&tx, "rooms", "reactions_only")? {
        tx.execute_batch("ALTER TABLE rooms ADD COLUMN reactions_each INTEGER; ALTER TABLE rooms ADD COLUMN reactions_only TEXT;")?;
    }
    if !has_in(&tx, "rooms", "files_taken")? {
        tx.execute_batch("ALTER TABLE rooms ADD COLUMN files_taken TEXT;")?;
    }
    if !has_in(&tx, "rooms", "created")? {
        tx.execute_batch("ALTER TABLE rooms ADD COLUMN created INTEGER;")?;
    }
    if !has_in(&tx, "rooms", "admins")? {
        tx.execute_batch("ALTER TABLE rooms ADD COLUMN admins TEXT;")?;
    }
    if !has_in(&tx, "workspaces", "space_at")? {
        tx.execute_batch("ALTER TABLE workspaces ADD COLUMN space TEXT; ALTER TABLE workspaces ADD COLUMN space_at INTEGER;")?;
    }
    if !has_in(&tx, "events", "missing")? {
        tx.execute_batch("ALTER TABLE events ADD COLUMN missing TEXT;")?;
    }
    if !has_in(&tx, "events", "info")? {
        tx.execute_batch("ALTER TABLE events ADD COLUMN info TEXT;")?;
    }
    if !has_in(&tx, "events", "geo")? {
        tx.execute_batch("ALTER TABLE events ADD COLUMN geo TEXT;")?;
    }
    if !has_in(&tx, "events", "txn")? {
        tx.execute_batch("ALTER TABLE events ADD COLUMN txn TEXT;")?;
    }
    if !has_in(&tx, "events", "link")? {
        tx.execute_batch("ALTER TABLE events ADD COLUMN link TEXT;")?;
    }
    if !has_in(&tx, "events", "poll")? {
        tx.execute_batch("ALTER TABLE events ADD COLUMN poll TEXT;")?;
    }
    if !has_in(&tx, "places", "seen_row")? {
        tx.execute_batch("ALTER TABLE places ADD COLUMN seen_row INTEGER;")?;
    }
    // Not in SCHEMA, because the first two belong into it once.
    if !has_in(&tx, "spaces", "id")? {
        tx.execute_batch(
            "CREATE TABLE spaces (
               -- What the user made: its name in lower case. work and private
               -- keep theirs under any name.
               id TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               place INTEGER NOT NULL,
               -- Deleted: its chats count as private, but still say where
               -- they were, so it can come back with them.
               gone INTEGER NOT NULL DEFAULT 0
             );
             INSERT INTO spaces (id, name, place) VALUES ('work', 'Work', 1), ('private', 'Private', 2);",
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// What the chats of an index from before Corvy knew that some bridges call their network
/// something else (`config::network`) say, by which bot, and what it has to be.
fn called_otherwise(db: &Connection) -> Result<Vec<(String, Option<String>, String)>> {
    let mut st = db.prepare("SELECT DISTINCT network, bridge_bot FROM rooms WHERE network NOT IN (SELECT value FROM json_each(?1))")?;
    let all = st.query_map([json!(BRIDGES).to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, Option<String>)>, _>>()?;
    let named = all.into_iter().map(|(called, bot)| (network(&called, bot.as_deref()).to_string(), called, bot));
    Ok(named.filter(|(name, called, _)| name != called).map(|(name, called, bot)| (called, bot, name)).collect())
}

/// Puts that right, and what was noted under such a name.
fn rename_networks(db: &Connection) -> Result<()> {
    if called_otherwise(db)?.is_empty() {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
    for (called, bot, name) in called_otherwise(&tx)? {
        tx.execute("UPDATE rooms SET network = ?3 WHERE network = ?1 AND bridge_bot IS ?2", params![called, bot, name])?;
        for note in ["status_since:", "changed:agents."] {
            tx.execute("UPDATE OR REPLACE state SET key = ?1 || ?3 WHERE key = ?1 || ?2", [note, &called, &name])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// The same for somebody who only reads, if nobody could write yet: `rooms` is a view then
/// in which that is right. Else an agent sees what is kept from it, under the other name.
fn read_networks(db: &Connection) -> Result<()> {
    // The queue is opened like this, too (watch.rs), and has no chats.
    let has_chats: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('rooms'))", [], |r| r.get(0))?;
    let all = if has_chats { called_otherwise(db)? } else { vec![] };
    if all.is_empty() {
        return Ok(());
    }
    db.execute_batch("CREATE TEMP TABLE names (called, bot, name)")?;
    for one in all {
        db.execute("INSERT INTO names VALUES (?1, ?2, ?3)", one)?;
    }
    let mut st = db.prepare("SELECT name FROM pragma_table_info('rooms', 'main')")?;
    let columns = st.query_map([], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    let right = "COALESCE((SELECT n.name FROM names n WHERE n.called = r.network AND n.bot IS r.bridge_bot), r.network) AS network";
    let columns = columns.iter().map(|c| if c == "network" { right.into() } else { format!("r.{c}") }).collect::<Vec<_>>().join(", ");
    db.execute_batch(&format!("CREATE TEMP VIEW rooms AS SELECT {columns} FROM main.rooms r"))?;
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(SCHEMA)?;
        db.execute_batch(crate::polls::SCHEMA)?;
        add_missing(&db)?;
        rename_networks(&db)?;
        // Not in SCHEMA: an older index gets the column only now.
        db.execute_batch("CREATE INDEX IF NOT EXISTS events_place ON events (event_id) WHERE geo IS NOT NULL;")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Store { db, shows_locked: false })
    }

    /// Opens the index for reading only.
    pub fn open_read(path: &Path) -> Result<Store> {
        let db = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        read_networks(&db)?;
        Ok(Store { db, shows_locked: false })
    }

    /// Where this index lies, and everything else with it.
    pub(crate) fn folder(&self) -> Option<&Path> {
        Path::new(self.db.path()?).parent()
    }

    /// Every chat of a network, also those the user has left.
    pub fn rooms_on(&self, network: &str) -> Result<Vec<String>> {
        let mut st = self.db.prepare("SELECT room_id FROM rooms WHERE network = ?1")?;
        let rooms = st.query_map([network], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(rooms)
    }

    pub fn get_state(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.prepare_cached("SELECT value FROM state WHERE key = ?1")?.query_row([key], |r| r.get(0)).optional()?)
    }

    pub fn set_state(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn ensure_room(&self, room: &str, membership: &str) -> Result<bool> {
        let new = self.db.execute(
            "INSERT OR IGNORE INTO rooms (room_id, membership) VALUES (?1, ?2)",
            params![room, membership],
        )? > 0;
        if !new {
            self.db.execute(
                "UPDATE rooms SET membership = ?2 WHERE room_id = ?1",
                params![room, membership],
            )?;
        }
        Ok(new)
    }

    pub fn set_room_field(&self, room: &str, field: &str, value: Option<&str>) -> Result<()> {
        // `field` is never user input: one of a fixed set of column names.
        debug_assert!(matches!(
            field,
            "name" | "topic" | "avatar" | "network" | "bridge_bot" | "history_token" | "admins"
        ));
        self.db.execute(
            &format!("UPDATE rooms SET {field} = ?2 WHERE room_id = ?1"),
            params![room, value],
        )?;
        Ok(())
    }

    pub fn set_room_flag(&self, room: &str, field: &str, value: i64) -> Result<()> {
        debug_assert!(matches!(
            field,
            "is_space" | "is_dm" | "unread" | "history_complete" | "created"
        ));
        self.db.execute(
            &format!("UPDATE rooms SET {field} = ?2 WHERE room_id = ?1"),
            params![room, value],
        )?;
        Ok(())
    }

    pub fn set_member(
        &self,
        room: &str,
        user: &str,
        name: Option<&str>,
        membership: Option<&str>,
        avatar: Option<&str>,
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO members (room_id, user_id, display_name, membership, avatar) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(room_id, user_id) DO UPDATE SET
               display_name = COALESCE(excluded.display_name, members.display_name),
               membership = excluded.membership,
               avatar = CASE excluded.membership WHEN 'join' THEN excluded.avatar
                 ELSE COALESCE(excluded.avatar, members.avatar) END,
               since = CASE excluded.membership WHEN 'join' THEN members.since END",
            params![room, user, name, membership, avatar],
        )?;
        Ok(())
    }

    /// When someone who is in a room said so. They say it again with each new name or
    /// picture; the first time counts, until they leave. `gap`: not all they said came, so
    /// they may have left in between, and the last time counts.
    pub fn set_since(&self, room: &str, user: &str, ts: i64, gap: bool) -> Result<()> {
        self.db.execute(
            "UPDATE members SET since = ?3 WHERE room_id = ?1 AND user_id = ?2 AND (since IS NULL OR ?4) AND membership = 'join'",
            params![room, user, ts, gap],
        )?;
        Ok(())
    }

    /// Stores a message. Returns false if it was already there.
    pub fn insert_event(&self, e: &Event) -> Result<bool> {
        let n = self.db.execute(
            "INSERT OR IGNORE INTO events (event_id, room_id, sender, ts, kind, body, media_url,
               file_name, mimetype, reply_to, thread_root, replaces, redacted, missing, info, geo, txn, link, poll)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                e.event_id,
                e.room_id,
                e.sender,
                e.ts,
                e.kind,
                e.body,
                e.media_url,
                e.file_name,
                e.mimetype,
                e.reply_to,
                e.thread_root,
                e.replaces,
                e.redacted as i64,
                e.missing,
                e.info,
                e.geo,
                e.txn,
                e.link,
                e.poll
            ],
        )?;
        if n == 0 {
            return Ok(false);
        }
        let first = e.replaces.as_deref().unwrap_or(&e.event_id);
        // What was deleted stays so, whichever of the two history brings first.
        self.db.execute(
            "UPDATE events SET redacted = 1, body = NULL, media_url = NULL, file_name = NULL, info = NULL, geo = NULL, link = NULL, poll = NULL
             WHERE replaces = ?1 AND redacted = 0 AND EXISTS (SELECT 1 FROM events f WHERE f.event_id = ?1 AND f.redacted = 1)",
            [first],
        )?;
        if e.redacted {
            self.db.execute("DELETE FROM votes WHERE poll = ?1", [&e.event_id])?;
        }
        self.settle_edits(first)?;
        let hidden = self.pair_copy(first)?;
        if e.replaces.is_none() && !hidden {
            self.db.execute(
                "UPDATE rooms SET last_ts = MAX(COALESCE(last_ts, 0), ?2) WHERE room_id = ?1",
                params![e.room_id, e.ts],
            )?;
        }
        Ok(true)
    }

    /// Makes a message what its edits say it is. Works in either order, because
    /// history arrives newest first.
    pub(crate) fn settle_edits(&self, event_id: &str) -> Result<()> {
        // A bridge may first send "loading…" and add the picture or voice
        // message with an edit, or first the small picture and then the good
        // one. That one may come without the words of the first; what stood
        // there while the message was waited for were no words.
        self.db.execute(
            "UPDATE events SET (kind, body, media_url, file_name, mimetype, info, missing) =
               (SELECT x.kind, CASE WHEN events.media_url IS NULL AND (events.missing IS NULL OR events.kind = 'other') THEN x.body
                    ELSE COALESCE(NULLIF(x.body, ''), events.body) END,
                  x.media_url, x.file_name, x.mimetype, x.info, NULL
                FROM events x WHERE x.replaces = ?1 AND x.media_url IS NOT NULL ORDER BY x.ts DESC LIMIT 1)
             WHERE event_id = ?1 AND redacted = 0 AND (media_url IS NULL OR missing IS NOT NULL OR kind IN ('image', 'video'))
               AND EXISTS (SELECT 1 FROM events x WHERE x.replaces = ?1 AND x.media_url IS NOT NULL
                 AND (events.media_url IS NULL OR x.kind = events.kind))",
            [event_id],
        )?;
        // "Waiting for this message", and then it came.
        self.db.execute(
            "UPDATE events SET (kind, body, file_name, mimetype, info, missing) =
               (SELECT x.kind, x.body, x.file_name, x.mimetype, x.info, x.missing FROM events x
                WHERE x.replaces = ?1 AND x.kind != 'notice' ORDER BY x.ts DESC LIMIT 1)
             WHERE event_id = ?1 AND redacted = 0 AND kind = 'other' AND missing IS NOT NULL
               AND EXISTS (SELECT 1 FROM events x WHERE x.replaces = ?1 AND x.kind != 'notice')",
            [event_id],
        )?;
        // It may be a poll, which an older Corvy took for a text, in the edit or here.
        self.db.execute(
            "UPDATE events SET (kind, body, poll, missing) =
               (SELECT x.kind, x.body, x.poll, NULL FROM events x WHERE x.replaces = ?1 AND x.poll IS NOT NULL ORDER BY x.ts DESC LIMIT 1)
             WHERE event_id = ?1 AND redacted = 0 AND poll IS NULL AND media_url IS NULL
               AND EXISTS (SELECT 1 FROM events x WHERE x.replaces = ?1 AND x.poll IS NOT NULL)",
            [event_id],
        )?;
        // How the second try for a file went.
        self.db.execute(
            "UPDATE events SET missing = (SELECT x.missing FROM events x
                WHERE x.replaces = ?1 AND x.missing IN ('gone', 'phone') ORDER BY x.ts DESC LIMIT 1)
             WHERE event_id = ?1 AND redacted = 0 AND media_url IS NULL AND missing IN ('gone', 'phone')
               AND EXISTS (SELECT 1 FROM events x WHERE x.replaces = ?1 AND x.missing IN ('gone', 'phone'))",
            [event_id],
        )?;
        Ok(())
    }

    /// Puts a second version of a film or picture under the first one, so that
    /// it doesn't show; each first one takes one of each sort. Without a first
    /// one it stays a message, and says that something isn't here. Goes by what
    /// the message is once its edits are in: one that was waited for can turn
    /// out to be a copy. True: it is such a second one, and is out of sight now.
    pub(crate) fn pair_copy(&self, event_id: &str) -> Result<bool> {
        // WhatsApp uploads the versions one after the other. Of a video that
        // comes later than this only the copy may have come: that has to be seen.
        const APART: i64 = 10 * 60_000;
        let e = self.db.query_row(
            "SELECT room_id, sender, ts, kind, missing FROM events WHERE event_id = ?1",
            [event_id],
            |r| Ok(Event { room_id: r.get(0)?, sender: r.get(1)?, ts: r.get(2)?, kind: r.get(3)?, missing: r.get(4)?, ..Default::default() }),
        );
        // Its edit can come before it does.
        let Some(e) = e.optional()? else { return Ok(false) };
        let copy_of = e.missing.as_deref().and_then(bridged::copy_of);
        let pairs: Vec<(String, String)> = if let Some(first) = copy_of {
            let found = self.db.query_row(
                "SELECT f.event_id FROM events f WHERE f.room_id = ?1 AND f.ts BETWEEN ?2 - ?3 AND ?2 AND f.sender = ?4 AND f.kind = ?5
                   AND f.replaces IS NULL AND (f.missing IS NULL OR f.missing IN ('gone', 'phone')) AND f.event_id != ?6
                   AND NOT EXISTS (SELECT 1 FROM events x WHERE x.replaces = f.event_id AND x.missing = ?7 AND x.event_id != ?6)
                 ORDER BY f.ts DESC LIMIT 1",
                params![e.room_id, e.ts, APART, e.sender, first, event_id, e.missing],
                |r| r.get(0),
            );
            found.optional()?.map(|first| (event_id.to_string(), first)).into_iter().collect()
        } else if matches!(e.kind.as_str(), "image" | "video") {
            // The first one came later, from history: it takes what waits, one of
            // each sort. It is asked again with each of its edits.
            let mut st = self.db.prepare_cached(
                "SELECT c.event_id, c.missing FROM events c WHERE c.room_id = ?1 AND c.ts BETWEEN ?2 AND ?2 + ?3 AND c.sender = ?4
                   AND c.replaces IS NULL AND c.missing NOT IN ('gone', 'phone')
                   AND NOT EXISTS (SELECT 1 FROM events x WHERE x.replaces = ?5 AND x.missing = c.missing) ORDER BY c.ts",
            )?;
            let waiting = st.query_map(params![e.room_id, e.ts, APART, e.sender, event_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let mut taken = std::collections::HashSet::new();
            let waiting = waiting.collect::<Result<Vec<(String, String)>, _>>()?.into_iter();
            waiting
                .filter(|(_, sort)| bridged::copy_of(sort) == Some(e.kind.as_str()) && taken.insert(sort.clone()))
                .map(|(copy, _)| (copy, event_id.to_string()))
                .collect()
        } else {
            return Ok(false);
        };
        for (copy, first) in &pairs {
            self.db.execute("UPDATE events SET replaces = ?2, body = NULL WHERE event_id = ?1", [copy, first])?;
        }
        Ok(copy_of.is_some() && !pairs.is_empty())
    }

    /// Runs `change`, which makes messages out of what were notices, and lets no
    /// settled or snoozed chat come back for it: what counts now was there
    /// before, and wasn't news. `change` says which messages it changed.
    pub(crate) fn unnoticed(&self, owner: &str, change: impl FnOnce() -> Result<Vec<String>>) -> Result<()> {
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        let asleep: Vec<String> = {
            let mut st = tx.prepare(&format!(
                "SELECT r.room_id FROM places p JOIN rooms r ON r.room_id = p.room_id WHERE p.place != 'active' AND NOT {NEWS_SQL}"
            ))?;
            let rows = st.query_map([owner], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        let changed = change()?;
        // Only as far as what changed: a message that history still brings has
        // to wake its chat.
        tx.execute(
            "UPDATE places SET seen = c.ts, seen_row = c.row FROM (
               SELECT f.room_id, f.ts, f.rowid AS row, row_number() OVER (PARTITION BY f.room_id ORDER BY f.ts DESC, f.rowid DESC) AS nth
               FROM json_each(?1) j JOIN events e ON e.event_id = j.value
               JOIN events f ON f.event_id = COALESCE(e.replaces, e.event_id)) c
             WHERE nth = 1 AND places.room_id = c.room_id AND places.room_id IN (SELECT value FROM json_each(?2))
               AND (c.ts > seen OR (c.ts = seen AND c.row > seen_row))",
            [serde_json::to_string(&changed)?, serde_json::to_string(&asleep)?],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Exchanges what the index has of a message for what it is, unless its
    /// file has come or it was deleted. When it was sent and by whom stays, and
    /// so does all the user did with it. False: it stayed as it was.
    pub(crate) fn renew(&self, e: &Event) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE events SET kind = ?2, body = ?3, file_name = ?4, mimetype = ?5, missing = ?6, info = ?7, geo = ?8, poll = ?9
             WHERE event_id = ?1 AND media_url IS NULL AND redacted = 0",
            params![e.event_id, e.kind, e.body, e.file_name, e.mimetype, e.missing, e.info, e.geo, e.poll],
        )?;
        if n > 0 {
            let first = e.replaces.as_deref().unwrap_or(&e.event_id);
            self.settle_edits(first)?;
            self.pair_copy(first)?;
        }
        Ok(n > 0)
    }

    /// Where something was that is deleted by now, and what its link led to. An
    /// older Corvy doesn't know that it has to forget that too.
    pub(crate) fn forget_deleted(&self) -> Result<()> {
        self.db.execute("UPDATE events SET geo = NULL, link = NULL, poll = NULL WHERE (geo IS NOT NULL OR link IS NOT NULL OR poll IS NOT NULL) AND redacted = 1", [])?;
        Ok(())
    }

    /// What a message says about its file, for one whose file is here.
    pub(crate) fn set_info(&self, event_id: &str, info: &str) -> Result<()> {
        self.db.execute("UPDATE events SET info = ?2 WHERE event_id = ?1 AND media_url IS NOT NULL AND info IS NULL", [event_id, info])?;
        Ok(())
    }

    /// Contact cards nobody has read, newest first: their message, their file and
    /// what someone wrote with it. Three tries, not right after each other.
    pub(crate) fn unread_cards(&self, now: i64) -> Result<Vec<(String, String, String)>> {
        let mut st = self.db.prepare_cached(
                "SELECT e.event_id, e.media_url, COALESCE(e.body, '') FROM events e
                 WHERE e.kind = 'file' AND e.media_url IS NOT NULL AND e.redacted = 0 AND e.replaces IS NULL
                   AND json_extract(COALESCE(e.info, '{}'), '$.words') IS NULL
                   AND (e.mimetype LIKE 'text/%vcard%' OR e.mimetype LIKE 'text/vcf%' OR e.mimetype LIKE 'text/directory%')
                   AND NOT EXISTS (SELECT 1 FROM state s WHERE s.key = 'card:' || e.event_id
                     AND (CAST(s.value AS INTEGER) >= 3 OR CAST(substr(s.value, 3) AS INTEGER) > ?1 - 900 * CAST(s.value AS INTEGER)))
                 ORDER BY e.ts DESC LIMIT 50",
        )?;
        let rows = st.query_map([now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Who is on a contact card becomes the text of its message, above what
    /// someone wrote with it: so many lines at its end, which `info` keeps. None
    /// if there is no such file.
    pub(crate) fn set_card(&self, event_id: &str, card: Option<(&str, usize)>, now: i64) -> Result<()> {
        let key = format!("card:{event_id}");
        if let Some((text, words)) = card {
            self.db.execute(
                "UPDATE events SET body = ?2, info = json_set(COALESCE(info, '{}'), '$.words', ?3) WHERE event_id = ?1 AND redacted = 0",
                params![event_id, text, words as i64],
            )?;
            self.db.execute("DELETE FROM state WHERE key = ?1", [key])?;
            return Ok(());
        }
        // How often and when: "2 1790000000".
        let tries: i64 = self.get_state(&key)?.and_then(|s| s.split(' ').next()?.parse().ok()).unwrap_or(0);
        self.set_state(&key, &format!("{} {now}", tries + 1))
    }

    /// The next transcript that isn't as good as it can be. `claude`: who may
    /// be checked by Claude too, None for nobody. A chat that is locked or kept
    /// from agents is kept from this one as well, and so is one whose network isn't
    /// known yet if any network is (NULL NOT IN is only true for an empty
    /// list). Newest first, three tries.
    pub fn next_untidied(&self, claude: Option<&AgentAccess>, now: i64) -> Result<Option<Heard>> {
        let kept = claude.cloned().unwrap_or_default();
        let list = |l: &[String]| serde_json::to_string(l);
        Ok(self
            .db
            .query_row(
                "SELECT t.event_id, e.room_id, t.raw, t.tidied, t.want FROM (
                   SELECT t.*, CASE WHEN ?2 AND e.room_id NOT IN (SELECT value FROM json_each(?3))
                       AND e.room_id NOT IN (SELECT l.room_id FROM locks l WHERE l.locked)
                       AND r.network NOT IN (SELECT value FROM json_each(?4)) THEN 2 ELSE 1 END AS want
                   FROM transcripts t JOIN events e ON e.event_id = t.event_id LEFT JOIN rooms r ON r.room_id = e.room_id) t
                 JOIN events e ON e.event_id = t.event_id
                 WHERE t.done = 1 AND t.raw IS NOT NULL AND t.tidied < t.want AND e.redacted = 0
                   AND t.tidy_tries < 3 AND t.at <= ?1 - 900 * t.tidy_tries
                 ORDER BY e.ts DESC LIMIT 1",
                params![now, claude.is_some(), list(&kept.chats)?, list(&kept.networks)?],
                |r| {
                    let by_claude = r.get::<_, i64>(4)? == 2;
                    Ok(Heard { event_id: r.get(0)?, room_id: r.get(1)?, raw: r.get(2)?, tidied: r.get(3)?, by_claude })
                },
            )
            .optional()?)
    }

    /// Those that were given up get one more try: Claude answers again, or was
    /// turned on.
    pub fn check_again(&self) -> Result<()> {
        self.db.execute("UPDATE transcripts SET tidy_tries = 2 WHERE done = 1 AND tidied < 2 AND tidy_tries > 2", [])?;
        Ok(())
    }

    /// Shows the readable version of a transcript, `how` well it was tidied.
    pub fn set_tidied(&self, event_id: &str, text: &str, fixes: &[Fix], how: i64, now: i64) -> Result<()> {
        // Only what can be seen: the last step may have left a word out.
        let fixes: Vec<&Fix> = fixes
            .iter()
            .filter(|f| find_word(text, if f.state == FixState::Done { &f.meant } else { &f.heard }).next().is_some())
            .collect();
        let tx = self.db.unchecked_transaction()?;
        self.show(event_id, text)?;
        tx.execute(
            "UPDATE transcripts SET tidied = ?2, tidy_tries = 0, at = ?3, fixes = ?4 WHERE event_id = ?1",
            params![event_id, how, now, serde_json::to_string(&fixes)?],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// This try gave nothing: what is shown stays, and it is tried again later.
    pub fn tidying_failed(&self, event_id: &str, now: i64) -> Result<()> {
        self.db
            .execute("UPDATE transcripts SET tidy_tries = tidy_tries + 1, at = ?2 WHERE event_id = ?1", params![event_id, now])?;
        Ok(())
    }

    /// Nothing here can tidy it now. That is no try.
    pub fn tidy_later(&self, event_id: &str, not_before: i64) -> Result<()> {
        self.db.execute("UPDATE transcripts SET at = ?2 WHERE event_id = ?1", params![event_id, not_before])?;
        Ok(())
    }

    /// Replaces the transcript in a message. The body may start with a
    /// caption; that stays.
    fn show(&self, event_id: &str, text: &str) -> Result<()> {
        self.db.execute(
            "UPDATE events SET body = replace(body, (SELECT coalesce(shown, raw) FROM transcripts WHERE event_id = ?1), ?2)
             WHERE event_id = ?1 AND redacted = 0",
            params![event_id, text],
        )?;
        self.db.execute("UPDATE transcripts SET shown = ?2 WHERE event_id = ?1", params![event_id, text])?;
        Ok(())
    }

    /// The words put right in a transcript.
    pub fn fixes(&self, event_id: &str) -> Result<Vec<Fix>> {
        let json: Option<String> = self
            .db
            .query_row("SELECT fixes FROM transcripts WHERE event_id = ?1", [event_id], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(json.map(|j| serde_json::from_str(&j)).transpose()?.unwrap_or_default())
    }

    /// The user takes a fix back, or takes one the model wasn't sure of.
    pub fn set_fix(&self, event_id: &str, index: usize, on: bool) -> Result<()> {
        // It reads before it writes: begun without the right to write, SQLite would
        // refuse it at once, instead of waiting, while something else is written.
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        let mut fixes = self.fixes(event_id)?;
        let Some(f) = fixes.get_mut(index) else { anyhow::bail!("no such fix") };
        if on == (f.state == FixState::Done) {
            return Ok(());
        }
        let (from, to) = if on { (&f.heard, &f.meant) } else { (&f.meant, &f.heard) };
        let shown: String =
            tx.query_row("SELECT coalesce(shown, raw) FROM transcripts WHERE event_id = ?1", [event_id], |r| r.get(0))?;
        let mut text = String::new();
        let mut at = 0;
        for i in find_word(&shown, from) {
            text.push_str(&shown[at..i]);
            text.push_str(to);
            at = i + from.len();
        }
        text.push_str(&shown[at..]);
        f.state = if on { FixState::Done } else { FixState::Undone };
        self.show(event_id, &text)?;
        tx.execute("UPDATE transcripts SET fixes = ?2 WHERE event_id = ?1", params![event_id, serde_json::to_string(&fixes)?])?;
        tx.commit()?;
        Ok(())
    }

    /// The people who wrote in a chat, latest first, as they are called there.
    /// Not phone numbers.
    pub fn people(&self, room_id: &str, owner: &str) -> Result<Vec<String>> {
        let mut st = self.db.prepare_cached(
            "SELECT m.display_name FROM members m JOIN events e ON e.room_id = m.room_id AND e.sender = m.user_id
             WHERE m.room_id = ?1 AND m.user_id != ?2 AND m.display_name IS NOT NULL AND m.user_id NOT LIKE '%bot:%'
             GROUP BY m.user_id ORDER BY max(e.ts) DESC LIMIT 30",
        )?;
        let names = st.query_map([room_id, owner], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        Ok(names
            .iter()
            // "Lea Krause (WA)"
            .map(|n| n.split(" (").next().unwrap_or("").replace(',', " ").trim().to_string())
            .filter(|n| !n.is_empty() && !n.chars().any(|c| c.is_ascii_digit()))
            .collect())
    }

    /// The words of a voice message as they were heard, if what is shown is
    /// a tidied version.
    pub fn heard(&self, event_id: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row("SELECT raw FROM transcripts WHERE event_id = ?1 AND tidied > 0", [event_id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// The next voice message without a transcript: its id and media address.
    /// Newest first; one that failed is tried again later, five times in all.
    /// Those tried before come last, so that none is in the way of others.
    pub fn next_voice_message(&self, now: i64) -> Result<Option<(String, String)>> {
        Ok(self
            .db
            .query_row(
                "SELECT e.event_id, e.media_url FROM events e
                 JOIN rooms r ON r.room_id = e.room_id AND r.network IS NOT NULL
                 LEFT JOIN transcripts t ON t.event_id = e.event_id
                 WHERE e.kind = 'audio' AND e.media_url IS NOT NULL AND e.redacted = 0 AND e.replaces IS NULL
                   AND (t.event_id IS NULL OR (t.done = 0 AND t.tries < 5 AND (t.tries = 0 OR t.at < ?1 - 900 * t.tries)))
                 ORDER BY COALESCE(t.at, 0), e.ts DESC LIMIT 1",
                [now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Whether any account brought chats yet.
    pub fn has_chats(&self) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS (SELECT 1 FROM rooms WHERE network IS NOT NULL)", [], |r| r.get(0))?)
    }

    /// Keeps what was said, or why it couldn't be written down.
    pub fn set_transcript(&self, event_id: &str, text: Result<&str, &str>, now: i64) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO transcripts (event_id, done, tries, error, at, raw) VALUES (?1, ?2, 1, ?3, ?4, ?5)
             ON CONFLICT(event_id) DO UPDATE SET done = excluded.done, tries = tries + 1,
               error = excluded.error, at = excluded.at, raw = excluded.raw",
            params![event_id, text.is_ok() as i64, text.err(), now, text.ok()],
        )?;
        if let Ok(text) = text {
            // Deleted while it was being transcribed: then nothing is kept.
            tx.execute(
                "UPDATE events SET body = CASE WHEN COALESCE(body, '') = '' THEN ?2 ELSE body || char(10) || ?2 END
                 WHERE event_id = ?1 AND redacted = 0",
                params![event_id, text],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// It couldn't be written down, and nothing could be. That is no try.
    pub fn voice_message_waits(&self, event_id: &str, why: &str, now: i64) -> Result<()> {
        self.db.execute(
            "INSERT INTO transcripts (event_id, error, at) VALUES (?1, ?2, ?3)
             ON CONFLICT(event_id) DO UPDATE SET error = excluded.error, at = excluded.at",
            params![event_id, why, now],
        )?;
        Ok(())
    }

    /// At first, tries also counted when Sokki or this Mac was to blame, and
    /// nobody can tell any more which ones. So all that failed starts anew, once.
    pub fn forget_old_tries(&self) -> Result<()> {
        const DONE: &str = "old_tries_forgotten";
        if self.get_state(DONE)?.is_some() {
            return Ok(());
        }
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch(
            "DELETE FROM transcripts WHERE done = 0;
             DELETE FROM picture_texts WHERE done = 0;
             UPDATE transcripts SET tidy_tries = 0 WHERE tidied = 0;",
        )?;
        self.set_state(DONE, "1")?;
        tx.commit()?;
        Ok(())
    }

    /// The next picture whose text hasn't been read: its id and media address.
    /// Newest first; one that failed is tried again later, three times in all.
    pub fn next_picture(&self, now: i64) -> Result<Option<(String, String)>> {
        Ok(self
            .db
            .query_row(
                "SELECT e.event_id, e.media_url FROM events e
                 JOIN rooms r ON r.room_id = e.room_id AND r.network IS NOT NULL
                 LEFT JOIN picture_texts p ON p.event_id = e.event_id
                 WHERE e.kind IN ('image', 'file') AND e.media_url IS NOT NULL AND e.redacted = 0 AND e.replaces IS NULL
                   AND e.mimetype IN ('image/jpeg', 'image/png', 'image/gif', 'image/webp', 'image/heic')
                   AND (p.event_id IS NULL OR (p.done = 0 AND p.tries < 3 AND p.at < ?1 - 900 * p.tries))
                 ORDER BY e.ts DESC LIMIT 1",
                [now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Keeps the text in a picture, or why it couldn't be read.
    pub fn set_picture_text(&self, event_id: &str, text: Result<&str, &str>, now: i64) -> Result<()> {
        // Deleted while it was being read: then nothing is kept.
        self.db.execute(
            "INSERT INTO picture_texts (event_id, text, done, tries, error, at)
             SELECT ?1, ?2, ?3, 1, ?4, ?5 FROM events WHERE event_id = ?1 AND redacted = 0
             ON CONFLICT(event_id) DO UPDATE SET text = excluded.text, done = excluded.done, tries = tries + 1,
               error = excluded.error, at = excluded.at",
            params![event_id, text.unwrap_or(""), text.is_ok() as i64, text.err(), now],
        )?;
        Ok(())
    }

    /// Keeps the first picture of a video, unless it was deleted meanwhile.
    pub fn keep_still(&self, event_id: &str, picture: &[u8], ms: Option<i64>) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO stills (event_id, media_url, picture, ms)
             SELECT event_id, media_url, ?2, ?3 FROM events WHERE event_id = ?1 AND media_url IS NOT NULL AND redacted = 0",
            params![event_id, picture, ms],
        )?;
        Ok(())
    }

    /// The first picture of a video, if it is kept and still of the file the message has.
    pub fn still(&self, event_id: &str) -> Result<Option<Vec<u8>>> {
        let sql = "SELECT s.picture FROM stills s JOIN events e USING (event_id, media_url) WHERE event_id = ?1";
        Ok(self.db.query_row(sql, [event_id], |r| r.get(0)).optional()?)
    }

    /// Which network a chat is on.
    pub fn network(&self, room: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT network FROM rooms WHERE room_id = ?1", [room], |r| r.get(0)).optional()?.flatten())
    }

    /// Why the network didn't take something the user sent, or took back, in the bridge's
    /// words, and whether that isn't sure.
    pub fn refusal(&self, event_id: &str) -> Result<Option<(String, bool)>> {
        let from_bridge = "n.kind = 'notice' AND n.sender = (SELECT bridge_bot FROM rooms r WHERE r.room_id = n.room_id)";
        let about = format!("SELECT n.body FROM events n WHERE n.reply_to = ?1 AND {from_bridge}
            AND (n.body LIKE ?2 || ' Your message was not%' OR n.body LIKE ?2 || ' Your message may not%')");
        let mut said: Option<String> = self.db.query_row(&about, [event_id, FAILED], |r| r.get(0)).optional()?;
        if said.is_none() {
            // Of a reaction the notice is about the message by now (`reaction_failed`).
            let over = "SELECT target, key FROM reactions_over o WHERE (event_id = ?1 AND redaction IS NULL)
                OR (redaction = ?1 AND EXISTS (SELECT 1 FROM reactions r WHERE r.event_id = o.event_id))";
            let over: Option<(String, String)> = self.db.query_row(over, [event_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let Some((target, key)) = over else { return Ok(None) };
            let about = format!("SELECT n.body FROM events n WHERE n.reply_to = ?1 AND {from_bridge} AND n.body LIKE ?2 || ' Your ' || ?3 || ' %' ORDER BY n.ts DESC LIMIT 1");
            said = Some(self.db.query_row(&about, [target.as_str(), FAILED, &key], |r| r.get(0)).optional()?.unwrap_or_default());
        }
        Ok(said.map(|said| {
            let why = said.split_once(": ").map(|(_, why)| why.trim().to_string()).unwrap_or_default();
            (why, said.contains(" may not have ") || said.contains(crate::marks::NOT_SURE))
        }))
    }

    /// What the message is called that this program sent with that number (outbox.rs).
    pub fn sent_as(&self, room: &str, number: &str) -> Result<Option<String>> {
        let sql = "SELECT event_id FROM events WHERE room_id = ?1 AND txn = ?2";
        Ok(self.db.query_row(sql, [room, number], |r| r.get(0)).optional()?)
    }

    pub fn has_event(&self, event_id: &str) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT 1 FROM events WHERE event_id = ?1", [event_id], |_| Ok(()))
            .optional()?
            .is_some()
            || self
                .db
                .query_row("SELECT 1 FROM reactions WHERE event_id = ?1", [event_id], |_| Ok(()))
                .optional()?
                .is_some())
    }

    /// Which reactions a chat takes: how many from one person, and which.
    pub fn set_reactions_allowed(&self, room: &str, each: i64, only: Option<&[String]>) -> Result<()> {
        let only = only.map(serde_json::to_string).transpose()?;
        self.db
            .execute("UPDATE rooms SET reactions_each = ?2, reactions_only = ?3 WHERE room_id = ?1", params![room, each, only])?;
        Ok(())
    }

    pub fn reactions_allowed(&self, room: &str) -> Result<Allowed> {
        let row: Option<(Option<i64>, Option<String>)> = self
            .db
            .query_row("SELECT reactions_each, reactions_only FROM rooms WHERE room_id = ?1", [room], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (each, only) = row.unwrap_or_default();
        Ok(Allowed { each: each.unwrap_or(0), only: only.map(|o| serde_json::from_str(&o)).transpose()? })
    }

    /// Which files a chat takes (files.rs reads it); None: the bridge hasn't said.
    pub fn set_files_taken(&self, room: &str, taken: Option<&str>) -> Result<()> {
        self.db.execute("UPDATE rooms SET files_taken = ?2 WHERE room_id = ?1", params![room, taken])?;
        Ok(())
    }

    pub fn files_taken(&self, room: &str) -> Result<Option<String>> {
        let row = self.db.query_row("SELECT files_taken FROM rooms WHERE room_id = ?1", [room], |r| r.get(0)).optional()?;
        Ok(row.flatten())
    }

    /// Who runs a group, as Matrix ids.
    pub fn admins(&self, room: &str) -> Result<HashSet<String>> {
        let row = self.db.query_row("SELECT admins FROM rooms WHERE room_id = ?1", [room], |r| r.get(0)).optional()?;
        Ok(admins_from(row.flatten()))
    }

    /// Stores a reaction. One that is already over stays that way: the app and
    /// the indexer both write yours, in any order.
    pub fn insert_reaction(&self, r: &Reaction) -> Result<bool> {
        let new = self.db.execute(
            "INSERT OR IGNORE INTO reactions (event_id, room_id, target, sender, key, ts)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE NOT EXISTS (SELECT 1 FROM reactions_over WHERE event_id = ?1)",
            params![r.event_id, r.room_id, r.target, r.sender, r.key, r.ts],
        )? > 0;
        // History arrives newest first: the bridge may have said before that
        // this one didn't arrive.
        if new && let Some(notice) = self.notice_about(&r.event_id)? {
            self.reaction_failed(&notice)?;
        }
        Ok(new)
    }

    pub(crate) fn notice_about(&self, event_id: &str) -> Result<Option<Event>> {
        Ok(self
            .db
            .query_row(
                "SELECT event_id, room_id, sender, reply_to, body FROM events WHERE kind = 'notice' AND reply_to = ?1 LIMIT 1",
                [event_id],
                |r| {
                    Ok(Event {
                        event_id: r.get(0)?,
                        room_id: r.get(1)?,
                        sender: r.get(2)?,
                        reply_to: r.get(3)?,
                        body: r.get(4)?,
                        ..Default::default()
                    })
                },
            )
            .optional()?)
    }

    /// Someone else took a reaction back, or the bridge put a new one in its place.
    pub fn remove_reaction(&self, event_id: &str) -> Result<()> {
        self.db.execute("DELETE FROM reactions WHERE event_id = ?1", [event_id])?;
        Ok(())
    }

    /// The user took a reaction back with the event `redaction`.
    pub fn take_back(&self, event_id: &str, redaction: &str) -> Result<()> {
        self.end_reaction(event_id, Some(redaction))
    }

    fn end_reaction(&self, event_id: &str, redaction: Option<&str>) -> Result<()> {
        let now = jiff::Timestamp::now().as_second();
        self.db.execute("DELETE FROM reactions_over WHERE at < ?1", [now - 86_400])?;
        // Known already, and put back since: it wasn't taken back after all.
        let seen: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM reactions_over WHERE event_id = ?1 AND redaction IS ?2)",
            params![event_id, redaction],
            |r| r.get(0),
        )?;
        if seen {
            return Ok(());
        }
        self.db.execute(
            "INSERT OR REPLACE INTO reactions_over (event_id, room_id, target, sender, key, ts, redaction, at)
             SELECT event_id, room_id, target, sender, key, ts, ?2, ?3 FROM reactions WHERE event_id = ?1",
            params![event_id, redaction, now],
        )?;
        self.db.execute("DELETE FROM reactions WHERE event_id = ?1", [event_id])?;
        Ok(())
    }

    /// A bridge's notice about one of the user's reactions: it didn't arrive,
    /// or it wasn't taken back. What the network has counts, so that is what is
    /// shown again, and the notice says so in plain words and names the message.
    /// False if the notice is about something else.
    pub fn reaction_failed(&self, notice: &Event) -> Result<bool> {
        let Some(about) = &notice.reply_to else { return Ok(false) };
        let from_bridge: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM rooms WHERE room_id = ?1 AND bridge_bot = ?2)",
            [&notice.room_id, &notice.sender],
            |r| r.get(0),
        )?;
        if !from_bridge {
            return Ok(false);
        }
        let find = |sql: &str| -> Result<Option<(String, String)>> {
            Ok(self.db.query_row(sql, [about], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
        };
        let given = find("SELECT target, key FROM reactions WHERE event_id = ?1")?;
        // "⚠️ Your reaction was not bridged: …", or "may not have been" when nothing came back in time.
        let maybe = notice.body.as_deref().is_some_and(|b| b.contains(" may not have been "));
        let what = match (given.is_some(), maybe) {
            (true, false) => "didn’t arrive",
            (true, true) => "may not have arrived",
            (false, false) => "wasn’t taken back",
            (false, true) => "may not have been taken back",
        };
        let taken = "SELECT target, key FROM reactions_over WHERE redaction = ?1";
        let Some((target, key)) = given.clone().map_or_else(|| find(taken), |g| Ok(Some(g)))? else { return Ok(false) };
        if given.is_some() {
            self.end_reaction(about, None)?;
        } else {
            self.db.execute(
                "INSERT OR IGNORE INTO reactions (event_id, room_id, target, sender, key, ts)
                 SELECT event_id, room_id, target, sender, key, ts FROM reactions_over WHERE redaction = ?1",
                [about],
            )?;
        }
        let why = notice.body.as_deref().and_then(|b| b.split_once(": ")).map(|(_, why)| format!(": {why}"));
        self.db.execute(
            "UPDATE events SET reply_to = ?2, body = ?3 WHERE event_id = ?1",
            params![notice.event_id, target, format!("{FAILED} Your {key} {what}{}", why.unwrap_or_default())],
        )?;
        Ok(true)
    }

    /// A redaction removes the text, not the fact that a message was there.
    pub fn redact(&self, event_id: &str) -> Result<()> {
        self.db.execute(
            "UPDATE events SET redacted = 1, body = NULL, media_url = NULL, file_name = NULL, info = NULL, geo = NULL, link = NULL, poll = NULL
             WHERE event_id = ?1 OR replaces = ?1",
            [event_id],
        )?;
        self.db.execute("DELETE FROM transcripts WHERE event_id = ?1", [event_id])?;
        self.db.execute("DELETE FROM picture_texts WHERE event_id = ?1", [event_id])?;
        self.db.execute("DELETE FROM stills WHERE event_id = ?1", [event_id])?;
        self.db.execute("DELETE FROM votes WHERE poll = ?1", [event_id])?;
        Ok(())
    }

    /// Where a message's attachment is (mxc://…), if it has one.
    pub fn media_url(&self, event_id: &str) -> Result<Option<String>> {
        let url = self
            .db
            .query_row("SELECT media_url FROM events WHERE event_id = ?1", [event_id], |r| r.get(0))
            .optional()?;
        Ok(url.flatten())
    }

    /// The spaces in their order.
    pub fn spaces(&self) -> Result<Vec<Space>> {
        self.spaces_where("NOT gone")
    }

    pub fn deleted_spaces(&self) -> Result<Vec<Space>> {
        self.spaces_where("gone")
    }

    fn spaces_where(&self, which: &str) -> Result<Vec<Space>> {
        let mut st = self.db.prepare(&format!("SELECT id, name FROM spaces WHERE {which} ORDER BY place, rowid"))?;
        let all = st.query_map([], |r| Ok(Space { id: r.get(0)?, name: r.get(1)? }))?.collect::<Result<_, _>>()?;
        Ok(all)
    }

    /// A name that can be given to a space, `but` for the one that is renamed.
    fn free_name(&self, name: &str, but: Option<&str>) -> Result<String> {
        let name = in_a_line(name).split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > LONGEST_NAME {
            bail!("a space needs a name of at most {LONGEST_NAME} characters");
        }
        let id = name.to_lowercase();
        for s in self.spaces()?.iter().filter(|s| Some(s.id.as_str()) != but) {
            if s.name.to_lowercase() == id {
                bail!("there is a space “{}” already", s.name);
            }
            // Work and Private under another name.
            if s.id == id {
                bail!("“{}” is still called {id} by agents; take another name", s.name);
            }
        }
        Ok(name)
    }

    /// Makes a space. One of that name that was deleted comes back, with the
    /// chats that weren't put elsewhere since: that takes `again`, because the
    /// user deleted it.
    pub fn add_space(&self, name: &str, again: bool) -> Result<Space> {
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        let name = self.free_name(name, None)?;
        let id = name.to_lowercase();
        // Work can be deleted under the name of another that is, too: then the
        // one that always had this name.
        let called = |s: &Space| s.id == id || s.name.to_lowercase() == id;
        let before = self.deleted_spaces()?.into_iter().filter(called).min_by_key(|s| s.id != id);
        if let Some(s) = before.as_ref().filter(|_| !again) {
            bail!("the user deleted “{}”; it comes back, with its chats, only if they ask for it (--user-asked)", s.name);
        }
        let id = before.map_or(id, |s| s.id);
        tx.execute(
            "INSERT INTO spaces (id, name, place) VALUES (?1, ?2, (SELECT COALESCE(max(place), 0) + 1 FROM spaces))
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, place = excluded.place, gone = 0",
            [&id, &name],
        )?;
        self.no_longer_deleted(&id)?;
        tx.commit()?;
        Ok(Space { id, name })
    }

    /// What the window says about the end of a space is no news any more.
    fn no_longer_deleted(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM state WHERE key = ?1", [crate::settings::noted_space(id)])?;
        Ok(())
    }

    /// Its chats stay in it.
    pub fn rename_space(&self, id: &str, name: &str) -> Result<Space> {
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        if !self.spaces()?.iter().any(|s| s.id == id) {
            bail!("there is no space {id:?}");
        }
        let name = self.free_name(name, Some(id))?;
        let new = if is_built_in(id) { id.to_string() } else { name.to_lowercase() };
        if new != id {
            if is_built_in(&new) {
                bail!("“{name}” was deleted; make it again instead");
            }
            // One of that name that was deleted would be forgotten, and with it
            // which chats were in it.
            if tx.query_row("SELECT EXISTS (SELECT 1 FROM workspaces WHERE space = ?1 AND space_at = at)", [&new], |r| r.get(0))? {
                bail!("“{name}” was deleted, and could not come back with its chats any more; make it again, or take another name");
            }
            tx.execute("DELETE FROM spaces WHERE id = ?1 AND gone", [&new])?;
            self.no_longer_deleted(&new)?;
            tx.execute("UPDATE workspaces SET space = ?2 WHERE space = ?1 AND space_at = at", [id, &new])?;
        }
        tx.execute("UPDATE spaces SET id = ?2, name = ?3 WHERE id = ?1", [id, &new, &name])?;
        tx.commit()?;
        Ok(Space { id: new, name })
    }

    /// Its chats count as private from now on. `restore_space` takes it back.
    pub fn delete_space(&self, id: &str) -> Result<()> {
        if id == PRIVATE {
            bail!("this space stays: chats that nobody has sorted are in it");
        }
        self.set_gone(id, true)
    }

    pub fn restore_space(&self, id: &str) -> Result<()> {
        if let Some(s) = self.deleted_spaces()?.iter().find(|s| s.id == id) {
            self.free_name(&s.name, None)?;
        }
        self.set_gone(id, false)
    }

    fn set_gone(&self, id: &str, gone: bool) -> Result<()> {
        if self.db.execute("UPDATE spaces SET gone = ?2 WHERE id = ?1 AND gone != ?2", params![id, gone])? == 0 {
            bail!("there is no space {id:?}");
        }
        Ok(())
    }

    /// Puts a chat into a space. Returns false, and changes nothing, if
    /// `by` is an agent and the user has already decided this one.
    pub fn set_workspace(&self, room: &str, l: &Label) -> Result<bool> {
        // At once: a space that is renamed in between has another id, and the
        // chat would be in none.
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        if !self.spaces()?.iter().any(|s| s.id == l.workspace) {
            bail!("there is no space {:?}", l.workspace);
        }
        let made = !is_built_in(&l.workspace);
        let done = tx.execute(
            "INSERT INTO workspaces (room_id, workspace, space, space_at, by, reason, sure, seen, reviewed, at)
             VALUES (?1, CASE WHEN ?9 THEN COALESCE((SELECT workspace FROM workspaces WHERE room_id = ?1),
                 (SELECT 'work' FROM rooms WHERE room_id = ?1 AND network = 'slack'), 'private') ELSE ?2 END,
               CASE WHEN ?9 THEN ?2 END, CASE WHEN ?9 THEN ?8 END, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(room_id) DO UPDATE SET workspace = excluded.workspace, space = excluded.space, space_at = excluded.space_at,
               by = excluded.by, reason = excluded.reason, sure = excluded.sure, seen = excluded.seen, reviewed = excluded.reviewed, at = excluded.at
             WHERE excluded.by = 'you' OR (workspaces.by = 'agent' AND workspaces.reviewed = 0)",
            params![
                room,
                l.workspace,
                if l.by_you { "you" } else { "agent" },
                l.reason,
                l.sure as i64,
                l.seen,
                l.by_you as i64,
                jiff::Timestamp::now().as_second(),
                made
            ],
        )?;
        tx.commit()?;
        Ok(done > 0)
    }

    /// Which chats are muted on their network: these and no others.
    pub fn set_muted_rooms(&self, rooms: &[&str]) -> Result<()> {
        self.db.execute("UPDATE rooms SET muted = 0 WHERE muted = 1", [])?;
        for room in rooms {
            self.db.execute("UPDATE rooms SET muted = 1 WHERE room_id = ?1", [room])?;
        }
        Ok(())
    }

    /// Whether the user pinned it, also if it is muted or away now.
    pub fn pinned(&self, room: &str) -> Result<bool> {
        Ok(self.place(room)?.is_some_and(|p| p.pinned))
    }

    fn place(&self, room: &str) -> Result<Option<Place>> {
        Ok(self
            .db
            .query_row("SELECT muted, pinned, place, until, at, seen, seen_row FROM places WHERE room_id = ?1", [room], |r| {
                Ok(Place { muted: r.get(0)?, pinned: r.get(1)?, place: r.get(2)?, until: r.get(3)?, at: r.get(4)?, seen: r.get(5)?, seen_row: r.get(6)? })
            })
            .optional()?)
    }

    fn set_place(&self, room: &str, p: Option<&Place>) -> Result<()> {
        let Some(p) = p else {
            self.db.execute("DELETE FROM places WHERE room_id = ?1", [room])?;
            return Ok(());
        };
        self.db.execute(
            "INSERT OR REPLACE INTO places (room_id, muted, pinned, place, until, at, seen, seen_row)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![room, p.muted, p.pinned, p.place, p.until, p.at, p.seen, p.seen_row],
        )?;
        Ok(())
    }

    /// Puts chats somewhere in the list. Returns where they were, for
    /// `put_back`. `now` in ms.
    pub fn put(&self, rooms: &[String], how: Put, now: i64) -> Result<Vec<Before>> {
        self.put_seen(rooms, how, None, now)
    }

    /// `seen`: the last message that the user had before them. What is newer brings the chat
    /// back at once. None: all that is here.
    pub fn put_seen(&self, rooms: &[String], how: Put, seen: Option<Seen>, now: i64) -> Result<Vec<Before>> {
        // As in `set_fix`.
        let tx = rusqlite::Transaction::new_unchecked(&self.db, rusqlite::TransactionBehavior::Immediate)?;
        let mut before = Vec::new();
        for room in rooms {
            let last = tx.query_row(
                "SELECT COALESCE(last_ts, 0), (SELECT MAX(e.rowid) FROM events e WHERE e.room_id = r.room_id AND e.ts = r.last_ts) FROM rooms r WHERE room_id = ?1",
                [room],
                |r| Ok(Seen { ts: r.get(0)?, row: r.get(1)? }),
            )?;
            let was = self.place(room)?;
            let mut p = was.clone().unwrap_or_else(|| Place { place: "active".into(), ..Default::default() });
            match how {
                Put::Mute => p.muted = Some(true),
                Put::Unmute => p.muted = Some(false),
                Put::Pin => p.pinned = true,
                Put::Unpin => p.pinned = false,
                _ => {}
            }
            let place = match how {
                Put::Settle => Some(("settled", None)),
                Put::Snooze { until } => Some(("snoozed", Some(until))),
                Put::Front | Put::Pin => Some(("active", None)),
                _ => None,
            };
            if let Some((place, until)) = place {
                p.place = place.into();
                p.until = until;
                let Seen { ts, row } = seen.unwrap_or(last);
                (p.seen, p.seen_row) = (ts, row);
            }
            p.at = now;
            self.set_place(room, Some(&p))?;
            before.push(Before { chat_id: room.clone(), was });
        }
        tx.commit()?;
        Ok(before)
    }

    pub fn put_back(&self, before: &[Before]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        for b in before {
            self.set_place(&b.chat_id, b.was.as_ref())?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The user has looked at these chats and agrees.
    pub fn confirm_workspaces(&self, rooms: &[String]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        for room in rooms {
            tx.execute("UPDATE workspaces SET reviewed = 1 WHERE room_id = ?1", [room])?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// What the user does with a chat in the list.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase", tag = "do")]
pub enum Put {
    /// Done for now; the next message brings it back.
    Settle,
    /// Away until a time (ms), or until the next message.
    Snooze { until: i64 },
    /// Back among the active chats.
    Front,
    /// New messages come in, but the chat stays out of the way.
    Mute,
    Unmute,
    Pin,
    Unpin,
}

/// Up to which message: when it came, and its row in `events`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub ts: i64,
    pub row: Option<i64>,
}

/// A row of `places`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Place {
    muted: Option<bool>,
    pinned: bool,
    place: String,
    until: Option<i64>,
    at: i64,
    seen: i64,
    #[serde(default)]
    seen_row: Option<i64>,
}

/// Where a chat was before it was put somewhere else.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Before {
    chat_id: String,
    was: Option<Place>,
}

/// The two spaces there are from the start. Chats are sorted into them, and
/// what nobody has sorted is private.
pub const WORK: &str = "work";
pub const PRIVATE: &str = "private";
const LONGEST_NAME: usize = 30;

fn is_built_in(id: &str) -> bool {
    id == WORK || id == PRIVATE
}

/// Work, Private, or a space the user made.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Space {
    /// What its chats have as their `workspace`.
    pub id: String,
    pub name: String,
}

/// Who put a chat into which space, and why.
#[derive(Debug, Clone)]
pub struct Label {
    /// The space's id.
    pub workspace: String,
    pub by_you: bool,
    pub reason: Option<String>,
    pub sure: bool,
    /// How many messages the choice rests on, if known.
    pub seen: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        st.ensure_room("!r:x", "join").unwrap();
        st.set_room_field("!r:x", "network", Some("whatsapp")).unwrap();
        (dir, st)
    }

    fn event(id: &str, kind: &str, body: &str, media: Option<&str>, replaces: Option<&str>) -> Event {
        Event {
            event_id: id.into(),
            room_id: "!r:x".into(),
            sender: "@a:x".into(),
            ts: 1,
            kind: kind.into(),
            body: Some(body.into()),
            media_url: media.map(String::from),
            replaces: replaces.map(String::from),
            ..Default::default()
        }
    }

    fn found(st: &Store, word: &str) -> i64 {
        st.db
            .query_row("SELECT count(*) FROM events_fts WHERE events_fts MATCH ?1", [word], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn a_voice_message_is_transcribed_once_and_can_be_searched() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "", Some("mxc://x/1"), None)).unwrap();
        assert_eq!(st.next_voice_message(1000).unwrap().unwrap().0, "$v");
        st.set_transcript("$v", Err("busy"), 1000).unwrap();
        assert!(st.next_voice_message(1100).unwrap().is_none(), "not again at once");
        assert!(st.next_voice_message(2000).unwrap().is_some(), "but later");
        st.set_transcript("$v", Ok("bis Donnerstag"), 2000).unwrap();
        assert!(st.next_voice_message(90_000).unwrap().is_none());
        assert_eq!(found(&st, "donnerstag"), 1);
        st.redact("$v").unwrap();
        assert_eq!(found(&st, "donnerstag"), 0, "a deleted message takes its text along");
        assert!(st.next_voice_message(90_000).unwrap().is_none());
    }

    #[test]
    fn a_picture_is_read_once_and_its_text_goes_with_it() {
        let (_d, st) = store();
        let picture = |id: &str, kind: &str, mime: &str| {
            let e = Event { mimetype: Some(mime.into()), ..event(id, kind, "", Some("mxc://x/1"), None) };
            st.insert_event(&e).unwrap();
        };
        let found = |word: &str| -> i64 {
            st.db.query_row("SELECT count(*) FROM picture_texts_fts WHERE picture_texts_fts MATCH ?1", [word], |r| r.get(0)).unwrap()
        };
        picture("$pdf", "file", "application/pdf");
        picture("$sticker", "sticker", "image/webp");
        assert!(st.next_picture(1000).unwrap().is_none(), "neither is a picture to read");
        picture("$p", "image", "image/jpeg");
        assert_eq!(st.next_picture(1000).unwrap().unwrap().0, "$p");
        st.set_picture_text("$p", Err("broken"), 1000).unwrap();
        assert!(st.next_picture(1100).unwrap().is_none(), "not again at once");
        st.set_picture_text("$p", Ok("Dein Paket kommt"), 2000).unwrap();
        assert!(st.next_picture(90_000).unwrap().is_none());
        assert_eq!(found("paket"), 1);
        st.redact("$p").unwrap();
        assert_eq!(found("paket"), 0, "a deleted message takes its text along");
        st.set_picture_text("$p", Ok("Dein Paket kommt"), 3000).unwrap();
        assert_eq!(found("paket"), 0, "also if it was deleted while being read");
    }

    fn fix(heard: &str, meant: &str, state: FixState) -> Fix {
        Fix { heard: heard.into(), meant: meant.into(), searched: false, state }
    }

    #[test]
    fn a_transcript_is_tidied_and_the_words_as_heard_stay() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "a caption", Some("mxc://x/1"), None)).unwrap();
        assert!(st.next_untidied(None, 1000).unwrap().is_none());
        st.set_transcript("$v", Ok("ähm also bis Donnerstag"), 1000).unwrap();
        assert_eq!(st.next_untidied(None, 1000).unwrap().unwrap().raw, "ähm also bis Donnerstag");
        st.tidying_failed("$v", 1000).unwrap();
        assert!(st.next_untidied(None, 1100).unwrap().is_none(), "not again at once");
        assert!(st.heard("$v").unwrap().is_none());
        assert!(st.next_untidied(None, 2000).unwrap().is_some());
        st.set_tidied("$v", "Bis Donnerstag.", &[], 1, 2000).unwrap();
        assert!(st.next_untidied(None, 90_000).unwrap().is_none());
        let body = || -> String { st.db.query_row("SELECT body FROM events WHERE event_id = '$v'", [], |r| r.get(0)).unwrap() };
        assert_eq!(body(), "a caption\nBis Donnerstag.");
        assert_eq!(st.heard("$v").unwrap().as_deref(), Some("ähm also bis Donnerstag"));
        assert_eq!((found(&st, "ähm"), found(&st, "donnerstag")), (0, 1));
        // The user turns on the check by Claude: once more, from the words as heard.
        assert_eq!(st.next_untidied(Some(&AgentAccess::default()), 2001).unwrap().unwrap().tidied, 1);
        st.set_tidied("$v", "Bis Dienstag.", &[], 2, 2001).unwrap();
        assert_eq!(body(), "a caption\nBis Dienstag.");
        assert!(st.next_untidied(Some(&AgentAccess::default()), 90_000).unwrap().is_none());
        st.redact("$v").unwrap();
        assert!(st.heard("$v").unwrap().is_none(), "a deleted message takes both along");
    }

    #[test]
    fn what_is_kept_from_agents_is_not_checked_by_claude() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "", Some("mxc://x/1"), None)).unwrap();
        let room = event("$v", "audio", "", None, None).room_id;
        st.ensure_room(&room, "join").unwrap();
        st.set_transcript("$v", Ok("ähm also bis Donnerstag"), 1000).unwrap();
        let access = |networks: &[&str], chats: &[&str]| AgentAccess {
            networks: networks.iter().map(|n| n.to_string()).collect(),
            chats: chats.iter().map(|c| c.to_string()).collect(),
        };
        let by_claude = |a: &AgentAccess| st.next_untidied(Some(a), 1000).unwrap().map(|t| t.by_claude);
        // Its network isn't known yet: it could be one that is hidden.
        assert_eq!(by_claude(&access(&["whatsapp"], &[])), Some(false));
        assert_eq!(by_claude(&access(&[], &["!other:x"])), Some(true), "no network is hidden");
        st.set_room_field(&room, "network", Some("signal")).unwrap();
        assert_eq!(by_claude(&access(&["whatsapp"], &["!other:x"])), Some(true));
        assert_eq!(st.next_untidied(None, 1000).unwrap().map(|t| t.by_claude), Some(false), "off");
        // It is still made readable here, and then it is as good as it can be.
        for kept in [access(&["signal"], &[]), access(&[], &[&room])] {
            assert_eq!(by_claude(&kept), Some(false));
        }
        st.set_tidied("$v", "Bis Donnerstag.", &[], 1, 1000).unwrap();
        for kept in [access(&["signal"], &[]), access(&[], &[&room])] {
            assert_eq!(by_claude(&kept), None);
        }
        assert_eq!(by_claude(&access(&[], &[])), Some(true), "the user lets agents read it again");
    }

    #[test]
    fn what_was_given_up_is_checked_once_claude_answers_again() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "", Some("mxc://x/1"), None)).unwrap();
        st.set_transcript("$v", Ok("bis Donnerstag"), 0).unwrap();
        let due = |now| st.next_untidied(Some(&AgentAccess::default()), now).unwrap().is_some();
        for _ in 0..3 {
            st.tidying_failed("$v", 1000).unwrap();
        }
        assert!(!due(900_000), "given up");
        st.check_again().unwrap();
        assert!(!due(1100) && due(3000), "again, but not at once");
        st.tidying_failed("$v", 3000).unwrap();
        assert!(!due(900_000));
    }

    #[test]
    fn words_put_right_can_be_taken_back_and_unsure_ones_taken() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "", Some("mxc://x/1"), None)).unwrap();
        st.set_transcript("$v", Ok("bei de kadron in waldsäckingen"), 1).unwrap();
        let fixes = [
            fix("de kadron", "Decathlon", FixState::Done),
            fix("Waldsäckingen", "Bad Säckingen", FixState::Maybe),
            fix("weg", "Gone", FixState::Done),
        ];
        st.set_tidied("$v", "Bei Decathlon in Waldsäckingen, Decathlons Laden.", &fixes, 2, 2).unwrap();
        assert_eq!(st.fixes("$v").unwrap().len(), 2, "one that isn't in the text is dropped");
        st.set_fix("$v", 0, false).unwrap();
        st.set_fix("$v", 0, false).unwrap();
        st.set_fix("$v", 1, true).unwrap();
        let body: String = st.db.query_row("SELECT body FROM events", [], |r| r.get(0)).unwrap();
        assert_eq!(body, "Bei de kadron in Bad Säckingen, Decathlons Laden.");
        assert_eq!(st.fixes("$v").unwrap()[0].state, FixState::Undone);
        assert_eq!(found(&st, "säckingen"), 1);
        assert!(st.set_fix("$v", 7, true).is_err());
    }

    #[test]
    fn an_index_from_before_tidying_gets_the_words_as_heard() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        {
            let st = Store::open(&path).unwrap();
            st.insert_event(&event("$v", "audio", "bis Donnerstag", Some("mxc://x/1"), None)).unwrap();
            st.db
                .execute_batch(
                    "DROP TABLE transcripts;
                     CREATE TABLE transcripts (event_id TEXT PRIMARY KEY, done INTEGER NOT NULL DEFAULT 0,
                       tries INTEGER NOT NULL DEFAULT 0, error TEXT, at INTEGER NOT NULL);
                     INSERT INTO transcripts VALUES ('$v', 1, 1, NULL, 1);",
                )
                .unwrap();
        }
        for _ in 0..2 {
            let st = Store::open(&path).unwrap();
            assert_eq!(st.next_untidied(None, 1).unwrap().unwrap().raw, "bis Donnerstag");
        }
    }

    #[test]
    fn an_index_from_before_member_pictures_gets_the_column() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        Store::open(&path).unwrap().db.execute_batch("ALTER TABLE members DROP COLUMN avatar;").unwrap();
        for _ in 0..2 {
            let st = Store::open(&path).unwrap();
            st.set_member("!r:x", "@a:x", Some("Ada"), Some("join"), Some("mxc://x/1")).unwrap();
        }
    }

    #[test]
    fn an_index_from_before_the_names_of_the_bridges_gets_them() {
        let (_d, st) = store();
        let path = st.db.path().unwrap().to_string();
        let chats = |st: &Store| -> Vec<String> {
            let mut all = st.db.prepare("SELECT room_id || ' ' || COALESCE(network, '-') FROM rooms ORDER BY 1").unwrap();
            all.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
        };
        let old = [
            ("!a:x", Some("slackgo"), Some("@slackbot:x")), ("!b:x", Some("slackgo"), None), ("!c:x", Some("new-name"), Some("@instagrambot:x")),
            ("!d:x", Some("new-name"), Some("@other:x")), ("!e:x", None, Some("@slackbot:x")), ("!f:x", Some("signal"), Some("@signalbot:x")),
        ];
        for (room, network, bot) in old {
            st.ensure_room(room, "join").unwrap();
            st.set_room_field(room, "network", network).unwrap();
            st.set_room_field(room, "bridge_bot", bot).unwrap();
        }
        for (note, says) in [("status_since:slackgo", "7"), ("status_since:signal", "8"), ("changed:agents.slackgo", "9")] {
            st.set_state(note, says).unwrap();
        }
        // Somebody writes, for longer than anybody waits: who reads gets them all the same.
        let right = ["!a:x slack", "!b:x slack", "!c:x instagram", "!d:x new-name", "!e:x -", "!f:x signal", "!r:x whatsapp"];
        st.db.execute_batch("BEGIN IMMEDIATE").unwrap();
        let reads = Store::open_read(Path::new(&path)).unwrap();
        assert_eq!((chats(&reads), chats(&st)[0].as_str()), (right.map(String::from).to_vec(), "!a:x slackgo"));
        let blocked = AgentAccess { networks: vec!["slack".into()], chats: vec![] };
        let agent = crate::query::Reader { store: &reads, owner: "@owner:x".into(), blocked, pictures: false };
        let seen = agent.list_chats(&crate::query::ChatFilter { limit: 9, ..Default::default() }).unwrap();
        let mut seen: Vec<_> = seen.as_array().unwrap().iter().map(|c| c["chat_id"].as_str().unwrap()).collect();
        seen.sort();
        assert_eq!(seen, ["!c:x", "!d:x", "!f:x", "!r:x"]);
        assert!(agent.read_chat("!a:x", 9, None, None, None).is_err() && agent.read_chat("!c:x", 9, None, None, None).is_ok());
        st.db.execute_batch("COMMIT").unwrap();
        drop(st);
        for _ in 0..2 {
            let st = Store::open(Path::new(&path)).unwrap();
            assert_eq!(chats(&st), right);
            assert_eq!(chats(&reads), right);
            let notes = ["status_since:slack", "status_since:signal", "changed:agents.slack", "status_since:slackgo"].map(|n| st.get_state(n).unwrap());
            assert_eq!(notes, [Some("7".into()), Some("8".into()), Some("9".into()), None]);
        }
    }

    /// Older versions of the app and the indexer go on with this index: they
    /// name the columns they write, and what is new may be missing.
    #[test]
    fn an_index_from_before_reactions_and_files_gets_the_columns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let old = "ALTER TABLE rooms DROP COLUMN reactions_each; ALTER TABLE rooms DROP COLUMN reactions_only;
                   ALTER TABLE rooms DROP COLUMN files_taken;
                   DROP TABLE reactions_over; DROP INDEX events_notice_about;";
        Store::open(&path).unwrap().db.execute_batch(old).unwrap();
        for _ in 0..2 {
            let st = Store::open(&path).unwrap();
            st.ensure_room("!r:x", "join").unwrap();
            st.set_reactions_allowed("!r:x", 1, Some(&["👍".into()])).unwrap();
            assert_eq!(st.reactions_allowed("!r:x").unwrap(), Allowed { each: 1, only: Some(vec!["👍".into()]) });
            st.set_files_taken("!r:x", Some("{}")).unwrap();
            assert_eq!(st.files_taken("!r:x").unwrap().as_deref(), Some("{}"));
        }
        // Index from the version before, with one of two columns or the other.
        for column in ["missing", "info"] {
            Store::open(&path).unwrap().db.execute_batch(&format!("ALTER TABLE events DROP COLUMN {column}")).unwrap();
            assert!(Store::open(&path).unwrap().insert_event(&event(column, "text", "Hello", None, None)).unwrap());
        }
        Store::open(&path).unwrap().db.execute_batch("ALTER TABLE rooms DROP COLUMN created").unwrap();
        Store::open(&path).unwrap().set_room_flag("!r:x", "created", 1).unwrap();
        Store::open(&path).unwrap().db.execute_batch("ALTER TABLE rooms DROP COLUMN admins").unwrap();
        Store::open(&path).unwrap().set_room_field("!r:x", "admins", Some(r#"["@a:x"]"#)).unwrap();
        assert!(Store::open(&path).unwrap().admins("!r:x").unwrap().contains("@a:x"));
        // Index from the version before, with reactions already.
        Store::open(&path).unwrap().db.execute_batch("ALTER TABLE rooms DROP COLUMN files_taken").unwrap();
        assert_eq!(Store::open(&path).unwrap().files_taken("!r:x").unwrap(), None);
    }

    #[test]
    fn a_voice_message_that_keeps_failing_is_left_alone() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "", Some("mxc://x/1"), None)).unwrap();
        for i in 1..=5 {
            assert!(st.next_voice_message(i * 10_000).unwrap().is_some());
            st.set_transcript("$v", Err("no speech"), i * 10_000).unwrap();
        }
        assert!(st.next_voice_message(i64::MAX).unwrap().is_none());
    }

    #[test]
    fn what_was_given_up_before_starts_anew_once() {
        let (_d, st) = store();
        for (id, kind) in [("$v", "audio"), ("$done", "audio"), ("$p", "image")] {
            let e = Event { mimetype: Some("image/png".into()), ..event(id, kind, "", Some("mxc://x/1"), None) };
            st.insert_event(&e).unwrap();
        }
        st.set_transcript("$done", Ok("bis Donnerstag"), 0).unwrap();
        let give_up = || {
            for _ in 0..5 {
                st.set_transcript("$v", Err("needs ffmpeg"), 0).unwrap();
                st.set_picture_text("$p", Err("broken"), 0).unwrap();
                st.tidying_failed("$done", 0).unwrap();
            }
        };
        let due = || {
            let found = [st.next_voice_message(9_000_000).unwrap().map(|m| m.0), st.next_picture(9_000_000).unwrap().map(|p| p.0)];
            (found.map(|id| id.unwrap_or_default()), st.next_untidied(None, 9_000_000).unwrap().is_some())
        };
        let nothing = (["".to_string(), "".to_string()], false);
        give_up();
        assert_eq!(due(), nothing);
        st.forget_old_tries().unwrap();
        assert_eq!(due(), (["$v".to_string(), "$p".to_string()], true), "what is written down stays");
        give_up();
        st.forget_old_tries().unwrap();
        assert_eq!(due(), nothing, "from now on only what counts was counted");
    }

    #[test]
    fn a_transcript_nothing_here_can_tidy_waits_without_a_try() {
        let (_d, st) = store();
        st.insert_event(&event("$v", "audio", "", Some("mxc://x/1"), None)).unwrap();
        st.set_transcript("$v", Ok("bis Donnerstag"), 1000).unwrap();
        let due = |now| st.next_untidied(None, now).unwrap().is_some();
        assert!(due(1000));
        for later in [2000, 3000, 4000, 5000] {
            st.tidy_later("$v", later).unwrap();
            assert!(!due(later - 1) && due(later));
        }
    }

    #[test]
    fn media_that_arrives_with_an_edit_replaces_the_placeholder() {
        let edit = event("$e", "audio", "", Some("mxc://x/1"), Some("$v"));
        let first = event("$v", "notice", "Loading voice message", None, None);
        for order in [[&first, &edit], [&edit, &first]] {
            let (_d, st) = store();
            for e in order {
                st.insert_event(e).unwrap();
            }
            assert_eq!(st.next_voice_message(1).unwrap().unwrap(), ("$v".to_string(), "mxc://x/1".to_string()));
            assert_eq!(found(&st, "loading"), 0);
        }
    }

    fn row(st: &Store, id: &str) -> (String, String, Option<String>, Option<String>) {
        let sql = "SELECT kind, COALESCE(body, ''), media_url, missing FROM events WHERE event_id = ?1";
        st.db.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap()
    }

    /// Puts them in as they are and the other way round, and looks at `$v`.
    fn both_ways(events: [&Event; 3]) -> (String, String, Option<String>, Option<String>) {
        let [a, b, c] = events;
        let found: Vec<_> = [[a, b, c], [c, b, a]]
            .iter()
            .map(|order| {
                let (_d, st) = store();
                for e in order {
                    st.insert_event(e).unwrap();
                }
                row(&st, "$v")
            })
            .collect();
        assert_eq!(found[0], found[1], "history arrives newest first");
        found[0].clone()
    }

    #[test]
    fn a_missing_file_says_how_the_second_try_went_until_it_comes() {
        let missing = |why: &str, e: Event| Event { missing: Some(why.into()), ..e };
        let photo = missing("phone", event("$v", "image", "At the lake", None, None));
        let gone = Event { ts: 2, ..missing("gone", event("$e", "notice", "", None, Some("$v"))) };
        let other = event("$o", "text", "Hello", None, None);
        assert_eq!(both_ways([&photo, &gone, &other]), ("image".into(), "At the lake".into(), None, Some("gone".into())));
        // It came after all, without its words.
        let file = Event { ts: 3, body: None, ..event("$f", "image", "", Some("mxc://x/1"), Some("$v")) };
        assert_eq!(both_ways([&photo, &gone, &file]), ("image".into(), "At the lake".into(), Some("mxc://x/1".into()), None));
    }

    #[test]
    fn a_message_that_was_waited_for_becomes_what_it_is() {
        let waiting = Event { missing: Some("phone".into()), ..event("$v", "other", "Message that hasn't arrived yet", None, None) };
        let words = Event { ts: 2, ..event("$e", "text", "Here it is", None, Some("$v")) };
        let other = event("$o", "text", "Hello", None, None);
        assert_eq!(both_ways([&waiting, &words, &other]), ("text".into(), "Here it is".into(), None, None));
        let photo = Event { ts: 2, missing: Some("phone".into()), ..event("$e", "image", "", None, Some("$v")) };
        assert_eq!(both_ways([&waiting, &photo, &other]), ("image".into(), "".into(), None, Some("phone".into())));
        let here = Event { ts: 2, ..event("$e", "image", "", Some("mxc://x/1"), Some("$v")) };
        assert_eq!(both_ways([&waiting, &here, &other]), ("image".into(), "".into(), Some("mxc://x/1".into()), None));
        // A call that was here all along isn't exchanged by a notice about it.
        let ended = Event { ts: 2, ..event("$e", "notice", "Call ended", None, Some("$v")) };
        assert_eq!(both_ways([&waiting, &ended, &other]).0, "other");
    }

    #[test]
    fn the_good_picture_takes_the_place_of_the_small_one() {
        let small = event("$v", "image", "At the lake", Some("mxc://x/small"), None);
        let good = Event { ts: 2, body: None, ..event("$e", "image", "", Some("mxc://x/good"), Some("$v")) };
        let other = event("$o", "text", "Hello", None, None);
        assert_eq!(both_ways([&small, &good, &other]), ("image".into(), "At the lake".into(), Some("mxc://x/good".into()), None));
        // Something else in its place doesn't.
        let sound = Event { ts: 2, ..event("$e", "audio", "", Some("mxc://x/sound"), Some("$v")) };
        assert_eq!(both_ways([&small, &sound, &other]).2.as_deref(), Some("mxc://x/small"));
    }

    #[test]
    fn a_second_version_of_a_video_shows_only_without_the_first() {
        let at = |id: &str, ts: i64, missing: Option<&str>| Event {
            ts, missing: missing.map(String::from), body: None,
            ..event(id, "video", "", missing.is_none().then_some("mxc://x/1"), None)
        };
        let shown = |events: &[Event]| -> Vec<String> {
            let ways: Vec<Vec<String>> = [false, true]
                .iter()
                .map(|back| {
                    let (_d, st) = store();
                    let mut events = events.to_vec();
                    if *back {
                        events.reverse();
                    }
                    for e in &events {
                        st.insert_event(e).unwrap();
                    }
                    let mut q = st.db.prepare("SELECT event_id FROM events WHERE replaces IS NULL ORDER BY event_id").unwrap();
                    q.query_map([], |r| r.get(0)).unwrap().map(|id| id.unwrap()).collect()
                })
                .collect();
            assert_eq!(ways[0], ways[1], "history arrives newest first");
            ways[0].clone()
        };
        let (first, copy) = (at("$1", 1_000, None), at("$c1", 11_000, Some("copy 19")));
        assert_eq!(shown(&[first.clone(), copy.clone()]), ["$1"]);
        // In one more format.
        assert_eq!(shown(&[first.clone(), copy.clone(), at("$c2", 12_000, Some("copy 21"))]), ["$1"]);
        // The first one's line came: one line is enough.
        assert_eq!(shown(&[at("$1", 1_000, Some("phone")), copy.clone()]), ["$1"]);
        // Nothing of the sort before it: a video is missing.
        assert_eq!(shown(std::slice::from_ref(&copy)), ["$c1"]);
        assert_eq!(shown(&[Event { kind: "image".into(), ..first.clone() }, copy.clone()]), ["$1", "$c1"]);
        assert_eq!(shown(&[Event { sender: "@b:x".into(), ..first.clone() }, copy.clone()]), ["$1", "$c1"]);
        // A quarter of an hour later it is another one's, which didn't come.
        assert_eq!(shown(&[at("$1", 1_000, None), at("$c1", 901_000, Some("copy 19"))]), ["$1", "$c1"]);
        // What was waited for turns out to be the copy.
        let wait = Event { kind: "other".into(), body: Some("Message that hasn’t arrived yet".into()), ..at("$w", 11_000, Some("phone")) };
        let came = Event { replaces: Some("$w".into()), ..at("$came", 15_000, Some("copy 19")) };
        assert_eq!(shown(&[first.clone(), wait.clone(), came.clone()]), ["$1"]);
        assert_eq!(shown(&[wait, first.clone(), came]), ["$1"]);
        // Two copies, and the first one of the second never came. It isn't lost
        // when the words of the other one change.
        let words = Event { replaces: Some("$1".into()), body: Some("At the lake".into()), ..at("$e", 14_000, None) };
        assert_eq!(shown(&[first.clone(), copy.clone(), at("$c2", 12_000, Some("copy 19")), words]).len(), 2);
        // Two videos and three copies: one of the first ones never came.
        let many = [first, at("$2", 2_000, None), copy, at("$c2", 12_000, Some("copy 19")), at("$c3", 13_000, Some("copy 19"))];
        assert_eq!(shown(&many).len(), 3);
        // Deleted together.
        let (_d, st) = store();
        for e in &many[..3] {
            st.insert_event(e).unwrap();
        }
        st.redact("$2").unwrap();
        let left: i64 = st.db.query_row("SELECT count(*) FROM events WHERE replaces IS NULL AND redacted = 0", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn a_second_version_out_of_sight_changes_nothing_that_is_seen() {
        let (_d, st) = store();
        st.ensure_room("!r:x", "join").unwrap();
        let film = Event { ts: 1_000, ..event("$v", "video", "At the lake", Some("mxc://x/1"), None) };
        let copy = |id: &str, ts| Event { ts, missing: Some("copy 19".into()), ..event(id, "video", "Its own words", None, None) };
        st.insert_event(&film).unwrap();
        st.insert_event(&copy("$c", 9_000)).unwrap();
        let last: i64 = st.db.query_row("SELECT last_ts FROM rooms", [], |r| r.get(0)).unwrap();
        assert_eq!((last, found(&st, "lake"), found(&st, "own")), (1_000, 1, 0));
        // The same piece of old messages, read by two processes.
        let (_d, st) = store();
        let line = |e: Event| Event { kind: "notice".into(), missing: None, ..e };
        for e in [film.clone(), line(copy("$c", 9_000)), Event { ts: 60_000, event_id: "$2".into(), ..film }, line(copy("$c2", 69_000))] {
            st.insert_event(&e).unwrap();
        }
        for e in [copy("$c2", 69_000), copy("$c2", 69_000), copy("$c", 9_000)] {
            st.renew(&e).unwrap();
        }
        let of = |id: &str| -> Option<String> { st.db.query_row("SELECT replaces FROM events WHERE event_id = ?1", [id], |r| r.get(0)).unwrap() };
        assert_eq!((of("$c").as_deref(), of("$c2").as_deref()), (Some("$v"), Some("$2")));
    }

    #[test]
    fn a_still_goes_with_its_message_and_its_file() {
        let (_d, st) = store();
        let film = event("$v", "video", "At the lake", Some("mxc://x/1"), None);
        st.insert_event(&film).unwrap();
        st.keep_still("$v", b"one", Some(21_000)).unwrap();
        st.keep_still("$v", b"another", None).unwrap();
        assert_eq!(st.still("$v").unwrap().as_deref(), Some(&b"another"[..]));
        // An edit brings another file.
        st.insert_event(&Event { ts: 2, ..event("$e", "video", "At the lake", Some("mxc://x/2"), Some("$v")) }).unwrap();
        assert_eq!((row(&st, "$v").2.as_deref(), st.still("$v").unwrap()), (Some("mxc://x/2"), None));
        st.keep_still("$v", b"the new one", None).unwrap();
        assert!(st.still("$v").unwrap().is_some());
        st.redact("$v").unwrap();
        // The window has read it, but it was deleted meanwhile.
        st.keep_still("$v", b"late", None).unwrap();
        st.keep_still("$nobody", b"late", None).unwrap();
        let left: i64 = st.db.query_row("SELECT count(*) FROM stills", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn what_was_deleted_isnt_found_through_an_edit() {
        let first = event("$v", "image", "At the lake", Some("mxc://x/1"), None);
        let edit = Event { ts: 2, ..event("$e", "image", "At the lake", Some("mxc://x/2"), Some("$v")) };
        // The edit comes after it was deleted; or history has it deleted already.
        for deleted in [false, true] {
            let (_d, st) = store();
            if deleted {
                st.insert_event(&edit).unwrap();
                st.insert_event(&Event { redacted: true, body: None, media_url: None, ..first.clone() }).unwrap();
            } else {
                st.insert_event(&first).unwrap();
                st.redact("$v").unwrap();
                st.insert_event(&edit).unwrap();
            }
            assert_eq!((found(&st, "lake"), row(&st, "$e").2, row(&st, "$v").2), (0, None, None));
        }
    }

    #[test]
    fn what_came_or_was_deleted_meanwhile_isnt_renewed() {
        let (_d, st) = store();
        let file = event("$v", "image", "At the lake", Some("mxc://x/1"), None);
        let deleted = event("$d", "notice", "", None, None);
        for e in [&file, &deleted] {
            st.insert_event(e).unwrap();
        }
        st.redact("$d").unwrap();
        for id in ["$v", "$d", "$nobody"] {
            st.renew(&Event { missing: Some("phone".into()), ..event(id, "video", "Old", None, None) }).unwrap();
        }
        assert_eq!(row(&st, "$v"), ("image".into(), "At the lake".into(), Some("mxc://x/1".into()), None));
        assert_eq!(row(&st, "$d"), ("notice".into(), "".into(), None, None));
    }

    /// An older Corvy goes on with this index: it names the columns it writes.
    #[test]
    fn an_index_from_before_what_is_missing_gets_the_column() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        Store::open(&path).unwrap().db.execute_batch("DROP INDEX events_place; ALTER TABLE events DROP COLUMN missing; ALTER TABLE events DROP COLUMN info; ALTER TABLE events DROP COLUMN geo;").unwrap();
        for id in ["$a", "$b"] {
            let st = Store::open(&path).unwrap();
            st.db
                .execute("INSERT INTO events (event_id, room_id, sender, ts, kind, redacted) VALUES (?1, '!r:x', '@a:x', 1, 'text', 0)", [id])
                .unwrap();
            assert_eq!(row(&st, id).3, None);
        }
    }

    #[test]
    fn what_was_put_away_by_an_older_corvy_stays_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let writes = |st: &Store, id: &str, ts| st.insert_event(&Event { event_id: id.into(), room_id: "!r:x".into(), sender: "@a:x".into(), kind: "text".into(), ts, ..Default::default() }).unwrap();
        let st = Store::open(&path).unwrap();
        st.ensure_room("!r:x", "join").unwrap();
        writes(&st, "$1", 5000);
        writes(&st, "$2", 5000);
        st.db.execute_batch("ALTER TABLE places DROP COLUMN seen_row; INSERT INTO places (room_id, muted, pinned, place, until, at, seen) VALUES ('!r:x', 0, 0, 'settled', NULL, 6000, 5000);").unwrap();
        let st = Store::open(&path).unwrap();
        let news = || st.db.query_row(&format!("SELECT {NEWS_SQL} FROM rooms r JOIN places p ON p.room_id = r.room_id"), ["@owner:x"], |r| r.get::<_, bool>(0)).unwrap();
        assert!(!news(), "it only said up to when");
        writes(&st, "$3", 6000);
        assert!(news());
    }

    #[test]
    fn an_agent_does_not_override_the_user() {
        let (_d, st) = store();
        let label = |workspace: &str, by_you| Label { workspace: workspace.into(), by_you, reason: None, sure: true, seen: None };
        assert!(st.set_workspace("!r:x", &label(WORK, false)).unwrap());
        assert!(st.set_workspace("!r:x", &label(PRIVATE, false)).unwrap(), "agents may correct agents");
        assert!(st.set_workspace("!r:x", &label(WORK, true)).unwrap());
        assert!(!st.set_workspace("!r:x", &label(PRIVATE, false)).unwrap());

        assert!(st.set_workspace("!s:x", &label(WORK, false)).unwrap());
        st.confirm_workspaces(&["!s:x".into()]).unwrap();
        assert!(!st.set_workspace("!s:x", &label(PRIVATE, false)).unwrap(), "nor what the user confirmed");
        assert!(st.set_workspace("!s:x", &label("arbeit", true)).is_err());
    }

    /// The space each chat is in, as the window shows it.
    fn sorted(st: &Store) -> Vec<(String, String)> {
        let sql = format!("SELECT r.room_id, {} FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id ORDER BY 1", crate::query::WORKSPACE_SQL);
        st.db.prepare(&sql).unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap()
    }

    fn in_spaces(want: &[(&str, &str)]) -> Vec<(String, String)> {
        want.iter().map(|(r, s)| (r.to_string(), s.to_string())).collect()
    }

    fn by_the_user(space: &str) -> Label {
        Label { workspace: space.into(), by_you: true, reason: None, sure: true, seen: None }
    }

    #[test]
    fn spaces_are_made_renamed_and_deleted_and_their_chats_come_along() {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        for (room, network) in [("!a:x", "signal"), ("!b:x", "slack"), ("!c:x", "signal")] {
            st.ensure_room(room, "join").unwrap();
            st.set_room_field(room, "network", Some(network)).unwrap();
        }
        let names = || st.spaces().unwrap().into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(), ["Work", "Private"]);
        let club = st.add_space("  Climbing \n club ", true).unwrap();
        assert_eq!((club.id.as_str(), club.name.as_str()), ("climbing club", "Climbing club"));
        for no in ["", " \n", "climbing CLUB", "work", "Private", &"x".repeat(31)] {
            assert!(st.add_space(no, true).is_err(), "{no:?}");
        }
        st.set_workspace("!a:x", &by_the_user("climbing club")).unwrap();
        st.set_workspace("!b:x", &by_the_user("climbing club")).unwrap();
        st.set_workspace("!c:x", &by_the_user(WORK)).unwrap();

        let id = st.rename_space("climbing club", "ÜBUNG").unwrap().id;
        assert_eq!(id, "übung");
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "übung"), ("!b:x", "übung"), ("!c:x", "work")]));
        assert!(st.add_space("Übung", true).is_err(), "the same name with a big ü");
        assert_eq!(st.rename_space("übung", "Übung").unwrap().name, "Übung");

        // Deleted by mistake: Undo, or making it again, brings its chats back.
        st.delete_space("übung").unwrap();
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "private"), ("!b:x", "private"), ("!c:x", "work")]));
        assert!(st.set_workspace("!c:x", &by_the_user("übung")).is_err() && st.delete_space("übung").is_err());
        st.restore_space("übung").unwrap();
        assert_eq!(names(), ["Work", "Private", "Übung"]);
        st.delete_space("übung").unwrap();
        st.set_workspace("!b:x", &by_the_user(WORK)).unwrap();
        st.add_space("Übung", true).unwrap();
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "übung"), ("!b:x", "work"), ("!c:x", "work")]));

        // Whoever isn't the user can't bring it back, and another can't take
        // its name: its chats would never find back to it.
        st.delete_space("übung").unwrap();
        st.add_space("Family", false).unwrap();
        st.set_workspace("!c:x", &by_the_user("family")).unwrap();
        let private = in_spaces(&[("!a:x", "private"), ("!b:x", "work"), ("!c:x", "family")]);
        assert!(st.add_space("ÜBUNG", false).unwrap_err().to_string().contains("--user-asked"));
        assert!(st.rename_space("family", "Übung").unwrap_err().to_string().contains("make it again"));
        assert_eq!(sorted(&st), private);
        // Unless there are none.
        st.set_workspace("!a:x", &by_the_user(PRIVATE)).unwrap();
        st.rename_space("family", "Übung").unwrap();
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "private"), ("!b:x", "work"), ("!c:x", "übung")]));

        // It can't come back while another has its name.
        st.delete_space("übung").unwrap();
        st.rename_space(PRIVATE, "Übung").unwrap();
        assert!(st.restore_space("übung").unwrap_err().to_string().contains("already"));
        assert_eq!((names(), sorted(&st)[2].1.as_str()), (vec!["Work".to_string(), "Übung".into()], PRIVATE));
        st.rename_space(PRIVATE, "Private").unwrap();
        st.restore_space("übung").unwrap();
        assert_eq!(sorted(&st)[2].1, "übung");

        // Work and Private keep what agents call them.
        assert_eq!(st.rename_space(PRIVATE, "Home").unwrap().id, PRIVATE);
        assert_eq!(st.rename_space(WORK, "Office").unwrap().id, WORK);
        assert!(st.add_space("Work", true).is_err() && st.rename_space("übung", "private").is_err());
        assert!(st.delete_space(PRIVATE).is_err());
        st.delete_space(WORK).unwrap();
        assert!(st.rename_space("übung", "Work").is_err());
        assert_eq!(st.add_space("office", true).unwrap().id, WORK);
        assert_eq!(names(), ["Home", "Übung", "office"]);
        assert_eq!(sorted(&st)[1].1, WORK);

        // Two deleted ones of one name: first the one that always had it, also
        // if it was made after the other.
        st.delete_space("übung").unwrap();
        st.add_space("Übung", true).unwrap();
        assert_eq!(names(), ["Home", "office", "Übung"]);
        st.delete_space("übung").unwrap();
        st.rename_space(WORK, "Übung").unwrap();
        st.delete_space(WORK).unwrap();
        assert_eq!(st.add_space("übung", true).unwrap().id, "übung");
        assert_eq!(st.add_space("Work", true).unwrap().id, WORK);
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "private"), ("!b:x", "work"), ("!c:x", "übung")]));
    }

    /// The window renames a space at the moment an agent puts a chat into it.
    #[test]
    fn a_chat_is_never_put_into_a_space_that_was_renamed_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let st = Store::open(&path).unwrap();
        st.ensure_room("!a:x", "join").unwrap();
        st.set_room_field("!a:x", "network", Some("signal")).unwrap();
        st.add_space("Climbing", false).unwrap();
        // As in `rename_space`, up to the moment before it is written.
        let renaming = rusqlite::Transaction::new_unchecked(&st.db, rusqlite::TransactionBehavior::Immediate).unwrap();
        renaming.execute("UPDATE spaces SET id = 'boulders', name = 'Boulders' WHERE id = 'climbing'", []).unwrap();
        let other = std::thread::spawn(move || Store::open_read(&path).and_then(|_| {
            let other = Store { db: Connection::open(&path)?, shows_locked: false };
            other.db.busy_timeout(std::time::Duration::from_secs(10))?;
            other.set_workspace("!a:x", &by_the_user("climbing"))
        }));
        std::thread::sleep(std::time::Duration::from_millis(300));
        renaming.commit().unwrap();
        assert!(other.join().unwrap().unwrap_err().to_string().contains("no space"));
        assert_eq!(st.db.query_row("SELECT count(*) FROM workspaces", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    /// While old messages are loaded, something is written all the time.
    #[test]
    fn what_the_user_does_waits_until_the_index_is_free() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        let st = Store::open(&path).unwrap();
        st.ensure_room("!a:x", "join").unwrap();
        st.set_transcript("$v", Ok("bis Freitag"), 1).unwrap();
        st.set_tidied("$v", "bis Montag", &[fix("Freitag", "Montag", FixState::Done)], 1, 1).unwrap();
        let before = st.put(&["!a:x".into()], Put::Pin, 1).unwrap();
        type Does = Box<dyn FnOnce(&Store) -> Result<()> + Send>;
        let all: [(&str, Does); 3] = [
            ("takes a word back", Box::new(|st| st.set_fix("$v", 0, false))),
            ("settles a chat", Box::new(|st| st.put(&["!a:x".into()], Put::Settle, 2).map(|_| ()))),
            ("takes that back", Box::new(move |st| st.put_back(&before))),
        ];
        for (what, does) in all {
            let mine = Store::open(&path).unwrap();
            let writing = rusqlite::Transaction::new_unchecked(&st.db, rusqlite::TransactionBehavior::Immediate).unwrap();
            writing.execute("INSERT OR REPLACE INTO state (key, value) VALUES ('test', ?1)", [what]).unwrap();
            let user = std::thread::spawn(move || does(&mine));
            std::thread::sleep(std::time::Duration::from_millis(300));
            writing.commit().unwrap();
            let done = user.join().unwrap();
            assert!(done.is_ok(), "{what}: {done:?}");
        }
        assert_eq!(st.fixes("$v").unwrap()[0].state, FixState::Undone);
    }

    /// Someone may go back to the Corvy they had: it doesn't know the user's
    /// own spaces, but it opens the index, and what it sorts counts.
    #[test]
    fn a_corvy_from_before_the_spaces_can_use_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.sqlite");
        // The table as it was, with what the user had sorted.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE workspaces (
                   room_id TEXT PRIMARY KEY, workspace TEXT NOT NULL CHECK (workspace IN ('work', 'private')),
                   by TEXT NOT NULL CHECK (by IN ('you', 'agent')), reason TEXT, sure INTEGER NOT NULL DEFAULT 1,
                   seen INTEGER, reviewed INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL);
                 INSERT INTO workspaces VALUES ('!a:x', 'work', 'you', NULL, 1, NULL, 1, 7), ('!b:x', 'private', 'agent', 'family', 1, 9, 0, 7);",
            )
            .unwrap();
        let st = Store::open(&path).unwrap();
        for room in ["!a:x", "!b:x", "!c:x"] {
            st.ensure_room(room, "join").unwrap();
        }
        st.set_room_field("!c:x", "network", Some("slack")).unwrap();
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "work"), ("!b:x", "private"), ("!c:x", "work")]));
        st.add_space("Club", true).unwrap();
        for room in ["!a:x", "!b:x", "!c:x"] {
            st.set_workspace(room, &by_the_user("club")).unwrap();
        }
        // What it reads: where they were.
        let old = Connection::open(&path).unwrap();
        let reads = |room: &str| old.query_row("SELECT workspace FROM workspaces WHERE room_id = ?1", [room], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!((reads("!a:x"), reads("!b:x"), reads("!c:x")), ("work".into(), "private".into(), "work".into()));
        // What it writes, a moment later.
        old.execute(
            "INSERT INTO workspaces (room_id, workspace, by, reason, sure, seen, reviewed, at) VALUES ('!a:x', 'private', 'you', NULL, 1, NULL, 1, ?1)
             ON CONFLICT(room_id) DO UPDATE SET workspace = excluded.workspace, by = excluded.by, reason = excluded.reason, sure = excluded.sure,
               seen = excluded.seen, reviewed = excluded.reviewed, at = excluded.at",
            [jiff::Timestamp::now().as_second() + 5],
        )
        .unwrap();
        drop(st);
        let st = Store::open(&path).unwrap();
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "private"), ("!b:x", "club"), ("!c:x", "club")]));
        // And a renamed space doesn't take along what isn't in it any more.
        st.rename_space("club", "Team").unwrap();
        assert_eq!(sorted(&st), in_spaces(&[("!a:x", "private"), ("!b:x", "team"), ("!c:x", "team")]));
    }
}
