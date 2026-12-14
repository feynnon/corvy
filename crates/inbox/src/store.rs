//! The local index: one SQLite file (WAL). Only the indexer writes to it;
//! the MCP server and the app read.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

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
  is_space INTEGER NOT NULL DEFAULT 0,
  is_dm INTEGER NOT NULL DEFAULT 0,
  membership TEXT NOT NULL DEFAULT 'join',
  last_ts INTEGER,
  unread INTEGER NOT NULL DEFAULT 0,
  -- Where paging back through history continues; NULL once at the start.
  history_token TEXT,
  history_complete INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS members (
  room_id TEXT NOT NULL,
  user_id TEXT NOT NULL,
  display_name TEXT,
  membership TEXT,
  PRIMARY KEY (room_id, user_id)
);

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
  redacted INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS events_room_ts ON events (room_id, ts);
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
"#;

pub struct Store {
    pub db: Connection,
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
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Store { db })
    }

    /// Opens the index for reading only.
    pub fn open_read(path: &Path) -> Result<Store> {
        let db = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        Ok(Store { db })
    }

    pub fn get_state(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row("SELECT value FROM state WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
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
            "name" | "topic" | "avatar" | "network" | "bridge_bot" | "history_token"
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
            "is_space" | "is_dm" | "unread" | "history_complete"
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
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO members (room_id, user_id, display_name, membership) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(room_id, user_id) DO UPDATE SET
               display_name = COALESCE(excluded.display_name, members.display_name),
               membership = excluded.membership",
            params![room, user, name, membership],
        )?;
        Ok(())
    }

    /// Stores a message. Returns false if it was already there.
    pub fn insert_event(&self, e: &Event) -> Result<bool> {
        let n = self.db.execute(
            "INSERT OR IGNORE INTO events (event_id, room_id, sender, ts, kind, body, media_url,
               file_name, mimetype, reply_to, thread_root, replaces, redacted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                e.redacted as i64
            ],
        )?;
        if n > 0 && e.replaces.is_none() {
            self.db.execute(
                "UPDATE rooms SET last_ts = MAX(COALESCE(last_ts, 0), ?2) WHERE room_id = ?1",
                params![e.room_id, e.ts],
            )?;
        }
        Ok(n > 0)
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

    pub fn insert_reaction(
        &self,
        event_id: &str,
        room: &str,
        target: &str,
        sender: &str,
        key: &str,
        ts: i64,
    ) -> Result<bool> {
        Ok(self.db.execute(
            "INSERT OR IGNORE INTO reactions (event_id, room_id, target, sender, key, ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![event_id, room, target, sender, key, ts],
        )? > 0)
    }

    /// A redaction removes the text, not the fact that a message was there.
    pub fn redact(&self, event_id: &str) -> Result<()> {
        self.db.execute(
            "UPDATE events SET redacted = 1, body = NULL, media_url = NULL, file_name = NULL
             WHERE event_id = ?1 OR replaces = ?1",
            [event_id],
        )?;
        self.db.execute("DELETE FROM reactions WHERE event_id = ?1", [event_id])?;
        Ok(())
    }
}
