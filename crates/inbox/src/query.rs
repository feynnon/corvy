//! Reading the index: chats, messages, search. Used by the MCP server, the
//! CLI and the app. Returns JSON shaped for agents.

use anyhow::{bail, Result};
use chrono::{Local, TimeZone};
use rusqlite::{params, params_from_iter, types::Value as Sql, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::store::{Store, Workspace};

pub fn time(ts: i64) -> String {
    Local
        .timestamp_millis_opt(ts)
        .single()
        .map(|t| t.format("%Y-%m-%dT%H:%M:%S%:z").to_string())
        .unwrap_or_default()
}

/// Parses `2026-12-14`, `2026-12-14T10:00` or a full RFC 3339 time (local
/// time when no offset is given) into epoch milliseconds.
pub fn parse_time(s: &str) -> Result<i64> {
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Ok(t.timestamp_millis());
    }
    for f in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(s, f) {
            if let Some(t) = Local.from_local_datetime(&t).earliest() {
                return Ok(t.timestamp_millis());
            }
        }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        if let Some(t) = Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).earliest() {
            return Ok(t.timestamp_millis());
        }
    }
    bail!("not a time: {s:?} (use 2026-12-14 or 2026-12-14T10:00)")
}

pub struct Reader<'a> {
    pub store: &'a Store,
    pub owner: String,
    /// What agents may not see (empty for the app and the CLI).
    pub blocked: crate::config::AgentAccess,
}

/// A chat's title: its name, else the other people in it.
const TITLE_SQL: &str = "COALESCE(r.name, (
    SELECT group_concat(COALESCE(m.display_name, m.user_id), ', ') FROM members m
    WHERE m.room_id = r.room_id AND m.membership = 'join' AND m.user_id != ?1
      AND m.user_id != COALESCE(r.bridge_bot, '')), r.room_id)";

/// The text a message shows: the newest edit's, if any.
const BODY_SQL: &str = "COALESCE((SELECT NULLIF(x.body, '') FROM events x WHERE x.replaces = e.event_id
    ORDER BY x.ts DESC LIMIT 1), e.body)";

/// A chat's workspace: what someone said, else what its network usually is.
/// Needs `workspaces w` joined to `rooms r`.
const WORKSPACE_SQL: &str = "COALESCE(w.workspace, CASE r.network WHEN 'slack' THEN 'work' ELSE 'private' END)";

/// Chats an agent sorted and the user hasn't looked at: everything put into
/// Work, and whatever it wasn't sure about.
const TO_REVIEW_SQL: &str = "(w.by = 'agent' AND w.reviewed = 0 AND (w.workspace = 'work' OR w.sure = 0))";

#[derive(Default)]
pub struct ChatFilter {
    pub network: Option<String>,
    /// Any of these networks (the app's "official mail" view).
    pub networks: Vec<String>,
    /// Only chats whose last message isn't the owner's.
    pub needs_reply: bool,
    pub query: Option<String>,
    pub unread_only: bool,
    pub workspace: Option<Workspace>,
    /// Only chats whose workspace the user should check.
    pub to_review: bool,
    /// Only chats nobody has sorted, on networks that hold both kinds, and
    /// those sorted when they had hardly any messages.
    pub unsorted: bool,
    pub limit: i64,
    pub offset: i64,
}

/// Where `search` looks.
#[derive(Default)]
pub struct SearchFilter<'a> {
    pub network: Option<&'a str>,
    pub workspace: Option<Workspace>,
    pub chat: Option<&'a str>,
    /// Epoch milliseconds.
    pub after: Option<i64>,
    pub before: Option<i64>,
    pub limit: i64,
}

impl<'a> Reader<'a> {
    fn names(&self, room: &str) -> Result<HashMap<String, String>> {
        let mut st = self
            .store
            .db
            .prepare_cached("SELECT user_id, display_name FROM members WHERE room_id = ?1")?;
        let rows = st.query_map([room], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let mut out = HashMap::new();
        for row in rows {
            let (id, name) = row?;
            out.insert(id.clone(), name.unwrap_or(id));
        }
        Ok(out)
    }

    fn who(&self, names: &HashMap<String, String>, user: &str) -> String {
        if user == self.owner {
            return "me".into();
        }
        names.get(user).cloned().unwrap_or_else(|| user.to_string())
    }

    pub fn list_chats(&self, f: &ChatFilter) -> Result<Value> {
        let mut sql = format!(
            "SELECT r.room_id, {TITLE_SQL}, r.network, r.is_dm, r.unread, r.last_ts,
               (SELECT count(*) FROM members m WHERE m.room_id = r.room_id AND m.membership = 'join'),
               {WORKSPACE_SQL}, CASE WHEN {TO_REVIEW_SQL} THEN COALESCE(w.reason, '') END
             FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id
             WHERE r.membership = 'join' AND r.is_space = 0 AND r.network IS NOT NULL"
        );
        let mut args: Vec<Sql> = vec![Sql::Text(self.owner.clone())];
        if let Some(n) = &f.network {
            sql.push_str(" AND r.network = ?");
            args.push(Sql::Text(n.to_lowercase()));
        }
        if f.unread_only {
            sql.push_str(" AND r.unread > 0");
        }
        if !f.networks.is_empty() {
            sql.push_str(&format!(" AND r.network IN ({})", vec!["?"; f.networks.len()].join(",")));
            args.extend(f.networks.iter().map(|n| Sql::Text(n.to_lowercase())));
        }
        if let Some(w) = f.workspace {
            sql.push_str(&format!(" AND {WORKSPACE_SQL} = ?"));
            args.push(Sql::Text(w.as_str().into()));
        }
        if f.to_review {
            sql.push_str(&format!(" AND {TO_REVIEW_SQL}"));
        }
        if f.unsorted {
            sql.push_str(
                " AND r.network != 'slack' AND (w.room_id IS NULL
                    OR (w.by = 'agent' AND w.reviewed = 0 AND w.workspace = 'private' AND w.seen < 5
                        AND (SELECT count(*) FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL
                             AND e.kind != 'notice') >= 10))",
            );
        }
        if f.needs_reply {
            sql.push_str(
                " AND (SELECT e.sender FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL
                   ORDER BY e.ts DESC LIMIT 1) != ?1",
            );
        }
        for n in &self.blocked.networks {
            sql.push_str(" AND r.network != ?");
            args.push(Sql::Text(n.clone()));
        }
        for c in &self.blocked.chats {
            sql.push_str(" AND r.room_id != ?");
            args.push(Sql::Text(c.clone()));
        }
        if let Some(q) = &f.query {
            sql.push_str(&format!(" AND {TITLE_SQL} LIKE ?"));
            args.push(Sql::Text(format!("%{q}%")));
        }
        sql.push_str(" ORDER BY r.last_ts IS NULL, r.last_ts DESC LIMIT ? OFFSET ?");
        args.push(Sql::Integer(f.limit.clamp(1, 5000)));
        args.push(Sql::Integer(f.offset.max(0)));
        // ?1 is the owner; the rest are positional after it.
        let sql = number_params(&sql);
        let mut st = self.store.db.prepare(&sql)?;
        let rows: Vec<(String, String, String, i64, i64, Option<i64>, i64, String, Option<String>)> = st
            .query_map(params_from_iter(args.iter()), |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        let mut chats = Vec::new();
        for (id, title, network, is_dm, unread, last_ts, members, workspace, review) in rows {
            let last = self.last_message(&id)?;
            let mut chat = json!({
                "chat_id": id,
                "title": title,
                "network": network,
                "workspace": workspace,
                "kind": if is_dm == 1 { "direct" } else { "group" },
                "members": members,
                "unread": unread,
                "last_activity": last_ts.map(time),
                "last_message": last,
            });
            if let Some(reason) = review {
                chat["sorted_by_agent"] = json!({ "reason": reason, "reviewed": false });
            }
            chats.push(chat);
        }
        Ok(json!(chats))
    }

    fn last_message(&self, room: &str) -> Result<Value> {
        let row: Option<(String, i64, Option<String>, String, Option<String>)> = self
            .store
            .db
            .query_row(
                &format!(
                    "SELECT e.sender, e.ts, {BODY_SQL}, e.kind, e.file_name FROM events e
                     WHERE e.room_id = ?1 AND e.replaces IS NULL ORDER BY e.ts DESC LIMIT 1"
                ),
                [room],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((sender, ts, body, kind, file)) = row else {
            return Ok(Value::Null);
        };
        let names = self.names(room)?;
        let body = body.filter(|b| !b.is_empty());
        let text = match (kind.as_str(), body) {
            ("audio", Some(b)) => format!("🎤 {b}"),
            ("audio", None) => "🎤 Voice message".into(),
            (_, b) => b.or(file.map(|f| format!("[{kind}: {f}]"))).unwrap_or_default(),
        };
        Ok(json!({
            "from": self.who(&names, &sender),
            "at": time(ts),
            "text": preview(&text, 160),
        }))
    }

    pub fn chat_info(&self, room: &str) -> Result<Value> {
        let row: Option<(String, Option<String>, i64, i64, i64, Option<String>, String)> = self
            .store
            .db
            .query_row(
                &number_params(&format!(
                    "SELECT {TITLE_SQL}, r.network, r.is_dm, r.unread, r.history_complete, r.topic, {WORKSPACE_SQL}
                     FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id WHERE r.room_id = ?"
                )),
                params![self.owner, room],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .optional()?;
        let Some((title, network, is_dm, unread, complete, topic, workspace)) = row else {
            bail!("no chat {room:?}; list_chats gives the ids");
        };
        if self.blocked.hides(room, network.as_deref()) {
            bail!("the user hasn't shared this chat with agents");
        }
        let names = self.names(room)?;
        let mut members: Vec<String> = names
            .iter()
            .filter(|(id, _)| **id != self.owner)
            .map(|(_, n)| n.clone())
            .collect();
        members.sort();
        members.truncate(50);
        Ok(json!({
            "chat_id": room,
            "title": title,
            "network": network,
            "workspace": workspace,
            "kind": if is_dm == 1 { "direct" } else { "group" },
            "topic": topic,
            "unread": unread,
            "history_complete": complete == 1,
            "members": members,
        }))
    }

    /// Messages of a chat, oldest first. `before`/`after` are epoch ms;
    /// `around` is a message id.
    pub fn read_chat(
        &self,
        room: &str,
        limit: i64,
        before: Option<i64>,
        after: Option<i64>,
        around: Option<&str>,
    ) -> Result<Value> {
        let info = self.chat_info(room)?;
        let limit = limit.clamp(1, 500);
        let mut ids: Vec<String>;
        if let Some(target) = around {
            let ts: i64 = self
                .store
                .db
                .query_row(
                    "SELECT ts FROM events WHERE event_id = ?1 AND room_id = ?2",
                    params![target, room],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| anyhow::anyhow!("no message {target:?} in this chat"))?;
            let half = (limit / 2).max(1);
            ids = self.ids(room, "e.ts < ?2", ts, half, "DESC")?;
            ids.reverse();
            ids.extend(self.ids(room, "e.ts >= ?2", ts, limit - half, "ASC")?);
        } else if let Some(a) = after {
            ids = self.ids(room, "e.ts > ?2", a, limit, "ASC")?;
        } else {
            ids = self.ids(room, "e.ts < ?2", before.unwrap_or(i64::MAX), limit, "DESC")?;
            ids.reverse();
        }
        let names = self.names(room)?;
        let mut messages = Vec::new();
        for id in &ids {
            messages.push(self.message(&names, id)?);
        }
        let oldest: Option<i64> = match ids.first() {
            Some(id) => Some(self.store.db.query_row("SELECT ts FROM events WHERE event_id = ?1", [id], |r| r.get(0))?),
            None => None,
        };
        let more_before = match oldest {
            Some(ts) => self.store.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM events WHERE room_id = ?1 AND ts < ?2 AND replaces IS NULL)",
                params![room, ts],
                |r| r.get::<_, bool>(0),
            )?,
            None => false,
        };
        Ok(json!({
            "chat": info,
            "messages": messages,
            "more_before": more_before,
            "hint": if more_before { "older messages: read_chat with before = the first message's time" } else { "" },
        }))
    }

    fn ids(&self, room: &str, cond: &str, ts: i64, limit: i64, order: &str) -> Result<Vec<String>> {
        let mut st = self.store.db.prepare_cached(&format!(
            "SELECT e.event_id FROM events e WHERE e.room_id = ?1 AND e.replaces IS NULL AND {cond}
             ORDER BY e.ts {order} LIMIT ?3"
        ))?;
        let rows = st.query_map(params![room, ts, limit], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn message(&self, names: &HashMap<String, String>, id: &str) -> Result<Value> {
        let (sender, ts, kind, body, file, mime, reply_to, redacted, edited, heard, tidied, fixes): (
            String,
            i64,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            bool,
            bool,
            Option<bool>,
            Option<bool>,
            Option<String>,
        ) = self.store.db.query_row(
            &format!(
                "SELECT e.sender, e.ts, e.kind, {BODY_SQL}, e.file_name, e.mimetype, e.reply_to, e.redacted,
                   EXISTS(SELECT 1 FROM events x WHERE x.replaces = e.event_id AND x.media_url IS NULL),
                   (SELECT t.done FROM transcripts t WHERE t.event_id = e.event_id),
                   (SELECT t.tidied > 0 FROM transcripts t WHERE t.event_id = e.event_id AND t.raw != e.body),
                   (SELECT t.fixes FROM transcripts t WHERE t.event_id = e.event_id)
                 FROM events e WHERE e.event_id = ?1"
            ),
            [id],
            |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                    r.get(9)?, r.get(10)?, r.get(11)?,
                ))
            },
        )?;
        let mut m = json!({
            "id": id,
            "from": self.who(names, &sender),
            "at": time(ts),
        });
        if redacted {
            m["deleted"] = json!(true);
            return Ok(m);
        }
        if kind != "text" {
            m["kind"] = json!(kind);
        }
        if let Some(b) = body.filter(|b| !b.is_empty()) {
            m["text"] = json!(b);
        }
        if kind == "audio" {
            // "done": `text` is what was said, written down by a computer.
            m["transcript"] = json!(match heard {
                Some(true) => "done",
                Some(false) => "failed",
                None if crate::sokki::transcriber().is_some() => "pending",
                None => "none",
            });
            if tidied == Some(true) {
                m["tidied"] = json!(true);
            }
            // Words put right in `text`; "maybe": not sure, as heard there.
            let fixes: Vec<Value> = fixes.and_then(|f| serde_json::from_str(&f).ok()).unwrap_or_default();
            if !fixes.is_empty() {
                m["fixes"] = json!(fixes);
            }
        }
        if let Some(f) = file {
            m["attachment"] = json!({ "name": f, "type": mime });
        }
        if edited {
            m["edited"] = json!(true);
        }
        if let Some(r) = reply_to {
            let quoted: Option<(String, Option<String>)> = self
                .store
                .db
                .query_row(
                    &format!("SELECT e.sender, {BODY_SQL} FROM events e WHERE e.event_id = ?1"),
                    [&r],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            m["reply_to"] = match quoted {
                Some((s, b)) => json!({ "id": r, "from": self.who(names, &s), "text": preview(&b.unwrap_or_default(), 120) }),
                None => json!({ "id": r }),
            };
        }
        let mut st = self
            .store
            .db
            .prepare_cached("SELECT key, sender FROM reactions WHERE target = ?1 ORDER BY ts")?;
        let reactions: Vec<Value> = st
            .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .filter_map(|r| r.ok())
            .map(|(k, s)| json!({ "emoji": k, "from": self.who(names, &s) }))
            .collect();
        if !reactions.is_empty() {
            m["reactions"] = json!(reactions);
        }
        Ok(m)
    }

    pub fn search(&self, query: &str, f: &SearchFilter) -> Result<Value> {
        let fts = fts_query(query);
        if fts.is_empty() {
            bail!("empty search");
        }
        let mut sql = format!(
            "SELECT COALESCE(e.replaces, e.event_id), e.room_id, e.sender, e.ts,
               snippet(events_fts, 0, '«', '»', '…', 24), {WORKSPACE_SQL}
             FROM events_fts JOIN events e ON e.rowid = events_fts.rowid
             JOIN rooms r ON r.room_id = e.room_id
             LEFT JOIN workspaces w ON w.room_id = r.room_id
             WHERE events_fts MATCH ? AND e.redacted = 0 AND r.network IS NOT NULL",
        );
        let mut args: Vec<Sql> = vec![Sql::Text(fts)];
        if let Some(n) = f.network {
            sql.push_str(" AND r.network = ?");
            args.push(Sql::Text(n.to_lowercase()));
        }
        if let Some(w) = f.workspace {
            sql.push_str(&format!(" AND {WORKSPACE_SQL} = ?"));
            args.push(Sql::Text(w.as_str().into()));
        }
        if let Some(r) = f.chat {
            sql.push_str(" AND e.room_id = ?");
            args.push(Sql::Text(r.into()));
        }
        for n in &self.blocked.networks {
            sql.push_str(" AND r.network != ?");
            args.push(Sql::Text(n.clone()));
        }
        for c in &self.blocked.chats {
            sql.push_str(" AND e.room_id != ?");
            args.push(Sql::Text(c.clone()));
        }
        if let Some(a) = f.after {
            sql.push_str(" AND e.ts >= ?");
            args.push(Sql::Integer(a));
        }
        if let Some(b) = f.before {
            sql.push_str(" AND e.ts < ?");
            args.push(Sql::Integer(b));
        }
        sql.push_str(" ORDER BY e.ts DESC LIMIT ?");
        args.push(Sql::Integer(f.limit.clamp(1, 100)));
        let mut st = self.store.db.prepare(&sql)?;
        let rows: Vec<(String, String, String, i64, String, String)> = st
            .query_map(params_from_iter(args.iter()), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut hits = Vec::new();
        let mut titles: HashMap<String, (String, Option<String>)> = HashMap::new();
        for (id, room, sender, ts, snippet, workspace) in rows {
            if !titles.contains_key(&room) {
                let info = self.chat_info(&room)?;
                titles.insert(
                    room.clone(),
                    (info["title"].as_str().unwrap_or("").to_string(), info["network"].as_str().map(String::from)),
                );
            }
            let names = self.names(&room)?;
            let (title, net) = &titles[&room];
            hits.push(json!({
                "message_id": id,
                "chat_id": room,
                "chat": title,
                "network": net,
                "workspace": workspace,
                "from": self.who(&names, &sender),
                "at": time(ts),
                "text": snippet,
            }));
        }
        Ok(json!(hits))
    }

    /// Counts per network, all together or for one workspace.
    pub fn stats(&self, workspace: Option<Workspace>) -> Result<Value> {
        let mut st = self.store.db.prepare(&format!(
            "SELECT r.network, count(*),
               sum((SELECT count(*) FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL)),
               sum(r.history_complete = 0), sum(r.unread)
             FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id
             WHERE r.membership = 'join' AND r.is_space = 0 AND r.network IS NOT NULL
               AND (?1 IS NULL OR {WORKSPACE_SQL} = ?1)
             GROUP BY r.network ORDER BY r.network"
        ))?;
        let rows: Vec<Value> = st
            .query_map([workspace.map(Workspace::as_str)], |r| {
                Ok(json!({
                    "network": r.get::<_, String>(0)?,
                    "chats": r.get::<_, i64>(1)?,
                    "messages": r.get::<_, i64>(2)?,
                    "chats_still_loading_history": r.get::<_, i64>(3)?,
                    "unread": r.get::<_, i64>(4)?,
                }))
            })?
            .collect::<Result<_, _>>()?;
        let (work, private, to_review): (i64, i64, i64) = self.store.db.query_row(
            &format!(
                "SELECT COALESCE(sum({WORKSPACE_SQL} = 'work'), 0), COALESCE(sum({WORKSPACE_SQL} = 'private'), 0),
                   COALESCE(sum(COALESCE({TO_REVIEW_SQL}, 0)), 0)
                 FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id
                 WHERE r.membership = 'join' AND r.is_space = 0 AND r.network IS NOT NULL"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let synced: Option<i64> = self
            .store
            .get_state("synced_at")?
            .and_then(|s| s.parse().ok());
        Ok(json!({
            "networks": rows,
            "workspaces": { "work": work, "private": private, "to_review": to_review },
            "last_sync": synced.map(|s| time(s * 1000)),
        }))
    }
}

/// Rewrites bare `?` placeholders to numbered ones after `?1`, so one
/// parameter (the owner) can be used several times.
fn number_params(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 16);
    let mut n = 1;
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '?' {
            if chars.peek().is_some_and(|d| d.is_ascii_digit()) {
                out.push('?');
                continue;
            }
            n += 1;
            out.push_str(&format!("?{n}"));
        } else {
            out.push(c);
        }
    }
    out
}

/// Each word as a quoted prefix term: safe for any input, and finds parts of
/// longer words (German compounds start with the word you type).
pub fn fts_query(q: &str) -> String {
    q.split_whitespace()
        .map(|w| w.replace('"', ""))
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn preview(s: &str, n: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= n {
        flat
    } else {
        format!("{}…", flat.chars().take(n).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> (tempfile::TempDir, Store) {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        let ix = crate::sync::Indexer { store: &st, owner: "@owner:x".into() };
        let room = |net: &str, sender: &str, body: &str, ts: i64| json!({
            "state": {"events": [{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":net}}}]},
            "timeline": {"events": [{"type":"m.room.message","event_id":format!("${net}"),"sender":sender,
                "origin_server_ts":ts,"content":{"msgtype":"m.text","body":body}}]}
        });
        ix.apply_sync(&json!({"next_batch":"s","rooms":{"join":{
            "!li:x": room("linkedin", "@linkedin_a:x", "Termin am Donnerstag?", 2),
            "!wa:x": room("whatsapp", "@owner:x", "Donnerstag passt", 1),
        }}})).unwrap();
        (dir, st)
    }

    #[test]
    fn agents_do_not_see_what_the_user_keeps_back() {
        let (_d, st) = filled();
        let mut r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default() };
        let all = r.list_chats(&ChatFilter { limit: 10, ..Default::default() }).unwrap();
        assert_eq!(all.as_array().unwrap().len(), 2);
        let reply = r.list_chats(&ChatFilter { limit: 10, needs_reply: true, ..Default::default() }).unwrap();
        assert_eq!(reply[0]["chat_id"], "!li:x");
        assert_eq!(reply.as_array().unwrap().len(), 1);
        r.blocked.networks = vec!["linkedin".into()];
        r.blocked.chats = vec!["!wa:x".into()];
        assert_eq!(r.list_chats(&ChatFilter { limit: 10, ..Default::default() }).unwrap(), serde_json::json!([]));
        assert_eq!(r.search("donnerstag", &SearchFilter { limit: 10, ..Default::default() }).unwrap(), serde_json::json!([]));
        assert!(r.read_chat("!li:x", 10, None, None, None).is_err());
        r.blocked = Default::default();
        assert_eq!(r.search("donnerstag", &SearchFilter { limit: 10, ..Default::default() }).unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn chats_are_private_unless_slack_or_someone_says_so() {
        use crate::store::Label;
        let (_d, st) = filled();
        st.ensure_room("!sl:x", "join").unwrap();
        st.set_room_field("!sl:x", "network", Some("slack")).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default() };
        let ids = |f: ChatFilter| -> Vec<String> {
            let chats = r.list_chats(&ChatFilter { limit: 10, ..f }).unwrap();
            chats.as_array().unwrap().iter().map(|c| c["chat_id"].as_str().unwrap().to_string()).collect()
        };
        let work = || ids(ChatFilter { workspace: Some(Workspace::Work), ..Default::default() });
        let review = || ids(ChatFilter { to_review: true, ..Default::default() });
        assert_eq!(work(), ["!sl:x"]);
        assert_eq!(ids(ChatFilter { unsorted: true, ..Default::default() }), ["!li:x", "!wa:x"]);

        let label = |workspace, by_you, sure| Label { workspace, by_you, reason: Some("because".into()), sure, seen: Some(2) };
        st.set_workspace("!wa:x", &label(Workspace::Work, false, true)).unwrap();
        st.set_workspace("!li:x", &label(Workspace::Private, false, true)).unwrap();
        assert_eq!(work(), ["!wa:x", "!sl:x"]);
        assert_eq!(review(), ["!wa:x"], "private and sure needs no look");
        let hits = r.search("donnerstag", &SearchFilter { workspace: Some(Workspace::Work), limit: 10, ..Default::default() }).unwrap();
        assert_eq!(hits.as_array().unwrap().len(), 1);
        assert_eq!(hits[0]["workspace"], "work");
        let s = r.stats(Some(Workspace::Work)).unwrap();
        assert_eq!(s["networks"].as_array().unwrap().len(), 2);
        assert_eq!(s["workspaces"], json!({ "work": 2, "private": 1, "to_review": 1 }));

        let unsorted = || ids(ChatFilter { unsorted: true, ..Default::default() });
        assert!(unsorted().is_empty());
        for i in 0..10 {
            let e = crate::store::Event { event_id: format!("$m{i}"), room_id: "!li:x".into(), sender: "@a:x".into(), kind: "text".into(), ..Default::default() };
            st.insert_event(&e).unwrap();
        }
        assert_eq!(unsorted(), ["!li:x"], "sorted on two messages, now there are more");

        st.set_workspace("!wa:x", &label(Workspace::Private, true, true)).unwrap();
        assert_eq!(work(), ["!sl:x"]);
        assert!(review().is_empty());
        assert_eq!(r.chat_info("!wa:x").unwrap()["workspace"], "private");
    }

    #[test]
    fn a_voice_message_reads_as_what_was_said() {
        let (_d, st) = filled();
        st.insert_event(&crate::store::Event {
            event_id: "$v".into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 9, kind: "audio".into(),
            body: Some(String::new()), media_url: Some("mxc://x/1".into()), file_name: Some("Voice message.ogg".into()),
            ..Default::default()
        }).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default() };
        let last = || {
            let c = r.read_chat("!wa:x", 1, None, None, None).unwrap();
            c["messages"][0].clone()
        };
        assert_ne!(last()["transcript"], "done");
        assert_eq!(last()["text"], Value::Null);
        st.set_transcript("$v", Ok("bis Donnerstag"), 1).unwrap();
        assert_eq!((&last()["transcript"], &last()["text"]), (&json!("done"), &json!("bis Donnerstag")));
        let chats = r.list_chats(&ChatFilter { limit: 1, ..Default::default() }).unwrap();
        assert_eq!(chats[0]["last_message"]["text"], "🎤 bis Donnerstag");
    }

    #[test]
    fn placeholders_after_the_owner() {
        assert_eq!(number_params("a = ?1 AND b = ? AND c = ?"), "a = ?1 AND b = ?2 AND c = ?3");
    }

    #[test]
    fn search_terms_are_quoted() {
        assert_eq!(fts_query(r#"Steuer "bescheid" OR"#), r#""Steuer"* "bescheid"* "OR"*"#);
    }
}
