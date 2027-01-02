//! Reading the index: chats, messages, search. Used by the MCP server, the
//! CLI and the app. Returns JSON shaped for agents.

use anyhow::{bail, Context, Result};
use jiff::civil::{Date, DateTime};
use jiff::{tz::TimeZone, Timestamp};
use rusqlite::{params, params_from_iter, types::Value as Sql, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::bridged::{self, split_header};
use crate::contacts::SOMEBODY_SQL;
use crate::files::Taken;
use crate::kinds::file_name;
use crate::links::{self, LINK_SQL};
use crate::locks::locked_rooms;
use crate::marks::{self, Marks};
use crate::place;
use crate::polls::{takes_votes, Poll};
use crate::marks::LINE;
use crate::store::{Space, Store, FAILED, NEWS_SQL, PRIVATE, WORK};
use crate::voice::Way;

/// A moment (epoch milliseconds) as local time with its offset. A chat snoozed
/// "until I wake it" waits until a day jiff can't show: that is its last one.
pub fn time(ts: i64) -> String {
    time_in(TimeZone::system(), ts)
}

fn time_in(zone: TimeZone, ts: i64) -> String {
    Timestamp::from_millisecond(ts.min(Timestamp::MAX.as_millisecond()))
        .map(|t| t.to_zoned_datetime(zone).strftime("%Y-%m-%dT%H:%M:%S%:z").to_string())
        .unwrap_or_default()
}

/// Parses `2026-12-14`, `2026-12-14T10:00` or a full RFC 3339 time (local
/// time when no offset is given) into epoch milliseconds. When the clock is
/// put back, an hour comes twice: the first one counts.
pub fn parse_time(s: &str) -> Result<i64> {
    parse_time_in(TimeZone::system(), s)
}

fn parse_time_in(zone: TimeZone, s: &str) -> Result<i64> {
    if let Ok(t) = s.parse::<Timestamp>() {
        return Ok(t.as_millisecond());
    }
    let local = ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|f| DateTime::strptime(f, s).ok())
        .or_else(|| Date::strptime("%Y-%m-%d", s).ok().map(DateTime::from));
    match local.and_then(|t| t.to_zoned_datetime(zone).ok()) {
        Some(t) => Ok(t.timestamp().as_millisecond()),
        None => bail!("not a time: {s:?} (use 2026-12-14 or 2026-12-14T10:00)"),
    }
}

pub struct Reader<'a> {
    pub store: &'a Store,
    pub owner: String,
    /// What agents may not see (empty for the app).
    pub blocked: crate::config::AgentAccess,
    /// For the app: adds the address of each chat's and sender's picture, and
    /// which reactions a chat takes.
    pub pictures: bool,
}

/// Someone in a chat, as the chat shows them.
struct Member {
    name: String,
    picture: Option<String>,
}
type Members = HashMap<String, Member>;

/// What someone calls themselves. "me" is the user, for agents and the window, so nobody
/// else is called just that.
fn called(name: String) -> String {
    if name.trim() == "me" { "“me”".into() } else { name }
}

/// What a message shows in one line, as messengers do it: its words, else
/// what it is ("Photo"). Not that it was passed on.
fn one_line(kind: &str, body: Option<String>, file: Option<String>, max: usize) -> String {
    let body = body.map(|b| split_header(&b).1.to_string()).filter(|b| !b.trim().is_empty());
    let file = file.filter(|f| !f.is_empty()).map(|f| file_name(&f));
    let what = match kind {
        // Its text is an address and a map link.
        "location" => return preview(&place::called(body.as_deref().unwrap_or("")), max),
        "image" => "Photo",
        "video" => "Video",
        "sticker" => "Sticker",
        "audio" if file.as_ref().is_none_or(|f| f.to_lowercase().starts_with("voice message")) => "Voice message",
        "audio" | "file" => file.as_deref().unwrap_or("File"),
        "encrypted" => "Encrypted message",
        "other" => "Message",
        _ => "",
    };
    preview(body.as_deref().unwrap_or(what), max)
}

/// A chat's title: its name, else the other people in it.
const TITLE_SQL: &str = "COALESCE(r.name, (
    SELECT group_concat(COALESCE(m.display_name, m.user_id), ', ') FROM members m
    WHERE m.room_id = r.room_id AND m.membership = 'join' AND m.user_id != ?1
      AND m.user_id != COALESCE(r.bridge_bot, '')), r.room_id)";

/// The text a message shows: the newest edit's that has one. A copy of a video
/// or a file that came later has no words, and takes none away.
const BODY_SQL: &str = "COALESCE((SELECT x.body FROM events x WHERE x.replaces = e.event_id AND x.body != ''
    ORDER BY x.ts DESC LIMIT 1), e.body)";

/// Whether there is still something to it: a bridge's line that a message of the user's
/// wasn't sent goes with that message when it is deleted, and when it arrived after all. One
/// about the deletion itself answers that, not the message, and stays. So does one about your
/// reaction to a message that arrived, or your vote in it. And a message that the
/// network refused was never there for anybody else: deleted, it leaves nothing behind. Needs
/// `events e`, and `owner` is the parameter with the owner.
fn still_says(owner: &str) -> String {
    let (nobody_had_it, arrived) = (crate::marks::nobody_had_it(), crate::marks::arrived("f.event_id"));
    format!(
        "NOT (e.redacted = 1 AND {nobody_had_it}) AND (e.kind != 'notice' OR NOT EXISTS (SELECT 1 FROM events n JOIN rooms b ON b.room_id = n.room_id AND b.bridge_bot = n.sender
           JOIN events f ON f.event_id = n.reply_to
           WHERE n.event_id = COALESCE(e.replaces, e.event_id) AND n.body LIKE '{FAILED}%' AND (f.redacted = 1 OR (n.body LIKE '{LINE}' AND {arrived})) AND f.sender = {owner}))"
    )
}

/// Whether someone changed what a message says. Also under a message, and no
/// change: its file that came later, how a second try for it went, a copy of a
/// video in another format, the words of a message that was waited for.
const EDITED_SQL: &str = "EXISTS(SELECT 1 FROM events x WHERE x.replaces = e.event_id AND x.media_url IS NULL
    AND x.kind != 'notice' AND x.body != '' AND x.body IS NOT e.body)";

/// The space a chat is in, by its id: what someone said, else what its network
/// usually is; private if that space was deleted. Needs `workspaces w` joined
/// to `rooms r`.
pub(crate) const WORKSPACE_SQL: &str = "COALESCE((SELECT s.id FROM spaces s WHERE NOT s.gone
    AND s.id = COALESCE(CASE WHEN w.space_at = w.at THEN w.space END, w.workspace, CASE r.network WHEN 'slack' THEN 'work' END)), 'private')";

/// How many messages with words the chat `r` has. Whoever sorts it keeps this
/// number (`workspaces.seen`), so that it comes up again only when there are more.
const WITH_WORDS_SQL: &str = "(SELECT count(*) FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL
    AND e.kind != 'notice' AND e.missing IS NULL AND e.body != '')";

/// Chats an agent sorted and the user hasn't looked at: everything it didn't
/// leave private, and whatever it wasn't sure about.
fn to_review_sql() -> String {
    format!("(w.by = 'agent' AND w.reviewed = 0 AND (w.sure = 0 OR {WORKSPACE_SQL} != 'private'))")
}

macro_rules! any_chat {
    () => {
        "r.membership = 'join' AND r.is_space = 0 AND r.network IS NOT NULL"
    };
}
pub(crate) use any_chat;
/// The chats there are: a person's or a group's, not left. Also those that are locked.
pub(crate) const ANY_CHAT_SQL: &str = any_chat!();
/// The chats that can show up anywhere. Locked ones have a place of their own (locks.rs).
pub(crate) const A_CHAT_SQL: &str = concat!(any_chat!(), " AND r.room_id NOT IN ", locked_rooms!());

/// When someone last wrote in a chat.
const LAST_MESSAGE_SQL: &str = "(SELECT e.ts FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL
    AND e.kind != 'notice' ORDER BY e.ts DESC LIMIT 1)";

/// Where a chat stands in the list: pinned, active, snoozed, muted or settled.
/// The rules follow T3 Code's threads (MIT): any new message from someone else
/// brings a snoozed or settled chat back, and a chat settles by itself after a
/// week in which nothing happened. A muted one stays muted whatever comes.
/// Needs `places p` joined to `rooms r`, and the owner as ?1.
fn state_sql(now: i64) -> String {
    let week_ago = now - 7 * 86_400_000;
    format!(
        "CASE WHEN COALESCE(p.muted, r.muted) THEN 'muted'
           WHEN p.place = 'snoozed' AND p.until > {now} AND NOT {NEWS_SQL} THEN 'snoozed'
           WHEN p.place = 'settled' AND NOT {NEWS_SQL} THEN 'settled'
           WHEN p.pinned THEN 'pinned'
           WHEN r.unread = 0 AND max(COALESCE({}, 0), COALESCE(p.at, 0)) < {week_ago} THEN 'settled'
           ELSE 'active' END",
        activity_sql(now)
    )
}

/// When something last happened in a chat: a message, or its snooze ended.
fn activity_sql(now: i64) -> String {
    format!("CASE WHEN p.place = 'snoozed' AND p.until <= {now} THEN max(COALESCE(r.last_ts, 0), p.until) ELSE r.last_ts END")
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// The order of a list of chats or contacts.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Sort {
    /// What happened last comes first.
    #[default]
    Recent,
    /// Longest without a message first; what never had one last.
    Quiet,
    Name,
    /// Most messages first.
    Messages,
    /// Most unread messages first; chats only.
    Unread,
}

impl std::str::FromStr for Sort {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Sort> {
        Ok(match s {
            "recent" => Sort::Recent,
            "quiet" => Sort::Quiet,
            "name" => Sort::Name,
            "messages" => Sort::Messages,
            "unread" => Sort::Unread,
            other => bail!("sort by recent, quiet, name, messages or unread, not {other:?}"),
        })
    }
}

#[derive(Default)]
pub struct ChatFilter {
    pub network: Option<String>,
    /// Any of these networks (the app's "official mail" view).
    pub networks: Vec<String>,
    /// Only chats whose last message isn't the owner's.
    pub needs_reply: bool,
    pub query: Option<String>,
    pub unread_only: bool,
    /// Only chats in the space with this id.
    pub workspace: Option<String>,
    /// Only chats whose space the user should check.
    pub to_review: bool,
    /// Only chats nobody has sorted, on networks that hold both kinds, and
    /// those sorted when they had hardly any messages.
    pub unsorted: bool,
    /// Only pinned and active chats.
    pub in_front: bool,
    /// The locked chats, and only they. An error while they are shut.
    pub locked: bool,
    /// Only chats with one person (true) or only groups (false).
    pub direct: Option<bool>,
    /// Only chats whose last message is from then or later, or from before.
    /// Epoch milliseconds; notices such as "Ada joined" are no messages.
    pub active_since: Option<i64>,
    pub quiet_since: Option<i64>,
    pub sort: Sort,
    pub limit: i64,
    pub offset: i64,
}

/// Where `search` looks.
#[derive(Default)]
pub struct SearchFilter<'a> {
    pub network: Option<&'a str>,
    /// The id of a space.
    pub workspace: Option<&'a str>,
    pub chat: Option<&'a str>,
    /// Only in the chats that match this too.
    pub within: Option<&'a ChatFilter>,
    /// Epoch milliseconds.
    pub after: Option<i64>,
    pub before: Option<i64>,
    pub limit: i64,
}

impl<'a> Reader<'a> {
    fn members(&self, room: &str) -> Result<Members> {
        let mut st = self
            .store
            .db
            .prepare_cached("SELECT user_id, display_name, avatar FROM members WHERE room_id = ?1")?;
        let rows = st.query_map([room], |r| {
            let id: String = r.get(0)?;
            let name: Option<String> = r.get(1)?;
            Ok((id.clone(), Member { name: name.map_or(id, called), picture: r.get(2)? }))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn who(&self, members: &Members, user: &str) -> String {
        if user == self.owner {
            return "me".into();
        }
        members.get(user).map_or_else(|| user.to_string(), |m| m.name.clone())
    }

    /// The same for one person, without all the others.
    fn name(&self, room: &str, user: String) -> Result<String> {
        if user == self.owner {
            return Ok("me".into());
        }
        let sql = "SELECT display_name FROM members WHERE room_id = ?1 AND user_id = ?2";
        let name: Option<Option<String>> = self.store.db.prepare_cached(sql)?.query_row([room, &user], |r| r.get(0)).optional()?;
        Ok(name.flatten().unwrap_or(user))
    }

    /// How many messages with words a chat has.
    pub(crate) fn with_words(&self, room: &str) -> Result<i64> {
        let sql = format!("SELECT {WITH_WORDS_SQL} FROM rooms r WHERE r.room_id = ?1");
        Ok(self.store.db.query_row(&sql, [room], |r| r.get(0))?)
    }

    /// The chats that match, as SQL after `FROM`, and its arguments: ?1 is the
    /// owner, the rest are positional after it.
    fn matching(&self, f: &ChatFilter, now: i64) -> Result<(String, Vec<Sql>)> {
        let which = self.store.which(f.locked)?;
        let mut sql = format!(
            "rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id LEFT JOIN places p ON p.room_id = r.room_id
             WHERE {which}"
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
        if let Some(w) = &f.workspace {
            sql.push_str(&format!(" AND {WORKSPACE_SQL} = ?"));
            args.push(Sql::Text(w.clone()));
        }
        if f.in_front {
            sql.push_str(&format!(" AND {} IN ('pinned', 'active')", state_sql(now)));
        }
        if f.to_review {
            sql.push_str(&format!(" AND {}", to_review_sql()));
        }
        if f.unsorted {
            sql.push_str(&format!(
                " AND r.network != 'slack' AND (w.room_id IS NULL
                    OR (w.by = 'agent' AND w.reviewed = 0 AND w.workspace = 'private' AND w.space_at IS NOT w.at AND w.seen < 5
                        AND {WITH_WORDS_SQL} >= 10))",
            ));
        }
        if f.needs_reply {
            sql.push_str(
                // What could be seen once and has expired asks for nothing any more.
                " AND (SELECT e.sender FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL
                   AND e.kind != 'notice' AND NOT (e.kind = 'other' AND e.missing IS 'gone') ORDER BY e.ts DESC LIMIT 1) != ?1",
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
            sql.push_str(" AND r.room_id IN (SELECT value FROM json_each(?))");
            args.push(Sql::Text(json!(self.titled(q, which)?).to_string()));
        }
        if let Some(d) = f.direct {
            sql.push_str(if d { " AND r.is_dm = 1" } else { " AND r.is_dm = 0" });
        }
        if let Some(t) = f.active_since {
            sql.push_str(&format!(" AND {LAST_MESSAGE_SQL} >= ?"));
            args.push(Sql::Integer(t));
        }
        if let Some(t) = f.quiet_since {
            sql.push_str(&format!(" AND {LAST_MESSAGE_SQL} < ?"));
            args.push(Sql::Integer(t));
        }
        Ok((sql, args))
    }

    /// The chats with this in their title. Not with LIKE, which takes % for
    /// anything and doesn't know that Ö is a big ö.
    fn titled(&self, part: &str, which: &str) -> Result<Vec<String>> {
        let part = part.to_lowercase();
        let mut st = self.store.db.prepare_cached(&format!("SELECT r.room_id, {TITLE_SQL} FROM rooms r WHERE {which}"))?;
        let all = st.query_map([&self.owner], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, String)>, _>>()?;
        Ok(all.into_iter().filter(|(_, title)| title.to_lowercase().contains(&part)).map(|(id, _)| id).collect())
    }

    /// What to say about something that isn't there. The same for what is
    /// hidden: a difference would tell which it is.
    fn none(&self, what: &str, id: &str) -> String {
        let kept = !self.blocked.networks.is_empty() || !self.blocked.chats.is_empty() || (!self.pictures && self.store.has_locked());
        format!("no {what} {id:?}{}", if kept { " that agents may see" } else { "" })
    }

    /// The same for a chat, by its id or its name.
    pub fn no_chat(&self, who: &str) -> String {
        format!("{}; a list of chats gives the ids", self.none("chat", who))
    }

    /// How many chats match, on all pages together.
    pub fn count_chats(&self, f: &ChatFilter) -> Result<i64> {
        let (matching, args) = self.matching(f, now())?;
        // The owner is only named where a filter needs it: SQLite wants every
        // argument used.
        let sql = number_params(&format!("SELECT count(*) FROM {matching} AND ?1 IS NOT NULL"));
        Ok(self.store.db.query_row(&sql, params_from_iter(args.iter()), |r| r.get(0))?)
    }

    /// The networks there are chats on.
    pub fn networks(&self) -> Result<Vec<String>> {
        let mut st = self.store.db.prepare(&format!("SELECT r.room_id, r.network FROM rooms r WHERE {A_CHAT_SQL}"))?;
        let all = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, String)>, _>>()?;
        // Locked ones aren't among them.
        let shown = all.into_iter().filter(|(id, network)| !self.blocked.hides(id, Some(network)));
        Ok(shown.map(|(_, network)| network).collect::<BTreeSet<_>>().into_iter().collect())
    }

    /// Where a message's attachment is (mxc://…).
    pub fn attachment(&self, message: &str) -> Result<String> {
        let of: Option<(String, Option<String>)> = self
            .store
            .db
            .query_row("SELECT e.room_id, r.network FROM events e LEFT JOIN rooms r ON r.room_id = e.room_id WHERE e.event_id = ?1", [message], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let hidden = of.map(|(room, network)| self.hides(&room, network.as_deref())).transpose()?;
        let url = if hidden == Some(true) { None } else { self.store.media_url(message)? };
        url.ok_or_else(|| anyhow::anyhow!(self.none("attachment in", message)))
    }

    /// How many chats the user keeps from agents, those they have locked among them,
    /// whatever was asked for: a number that changed with the question would say what is
    /// in them.
    pub fn hidden_chats(&self) -> Result<i64> {
        let all: i64 = self.store.db.query_row(&format!("SELECT count(*) FROM rooms r WHERE {ANY_CHAT_SQL}"), [], |r| r.get(0))?;
        Ok(all - self.count_chats(&Default::default())?)
    }

    pub fn list_chats(&self, f: &ChatFilter) -> Result<Value> {
        let now = now();
        let (matching, mut args) = self.matching(f, now)?;
        let mut sql = format!(
            "SELECT r.room_id, {TITLE_SQL}, r.network, r.is_dm, r.unread, r.last_ts,
               (SELECT count(*) FROM members m WHERE m.room_id = r.room_id AND m.membership = 'join'
                 AND m.user_id != COALESCE(r.bridge_bot, '')),
               {WORKSPACE_SQL}, CASE WHEN {} THEN COALESCE(w.reason, '') END, r.avatar, {}, p.until, p.place IS 'settled'
             FROM {matching}",
            to_review_sql(),
            state_sql(now)
        );
        let activity = activity_sql(now);
        let recent = format!("{activity} IS NULL, {activity} DESC");
        let order = match f.sort {
            Sort::Recent => recent,
            Sort::Quiet => format!("{LAST_MESSAGE_SQL} IS NULL, {LAST_MESSAGE_SQL}"),
            Sort::Name => format!("{TITLE_SQL} COLLATE NOCASE"),
            Sort::Messages => format!(
                "(SELECT count(*) FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL AND e.kind != 'notice') DESC, {recent}"
            ),
            Sort::Unread => format!("r.unread DESC, {recent}"),
        };
        sql.push_str(&format!(" ORDER BY {order} LIMIT ? OFFSET ?"));
        args.push(Sql::Integer(f.limit.clamp(1, 5000)));
        args.push(Sql::Integer(f.offset.max(0)));
        let sql = number_params(&sql);
        let mut st = self.store.db.prepare(&sql)?;
        let mut chats: Vec<Value> = st
            .query_map(params_from_iter(args.iter()), |r| {
                let last_ts: Option<i64> = r.get(5)?;
                let mut chat = json!({
                    "chat_id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "network": r.get::<_, String>(2)?,
                    "workspace": r.get::<_, String>(7)?,
                    "kind": if r.get(3)? { "direct" } else { "group" },
                    "members": r.get::<_, i64>(6)?,
                    "unread": r.get::<_, i64>(4)?,
                    "last_activity": last_ts.map(time),
                });
                add_state(&mut chat, r.get(10)?, r.get(11)?, last_ts, now);
                if self.pictures {
                    // For the window, which shows what you send before it is here.
                    chat["ts"] = json!(last_ts);
                    if chat["state"] == "settled" && !r.get::<_, bool>(12)? {
                        chat["settled_itself"] = json!(true);
                    }
                }
                if let Some(reason) = r.get::<_, Option<String>>(8)? {
                    chat["sorted_by_agent"] = json!({ "reason": reason, "reviewed": false });
                }
                if let (true, Some(p)) = (self.pictures, r.get::<_, Option<String>>(9)?) {
                    chat["picture"] = json!(p);
                }
                if f.locked {
                    chat["locked"] = json!(true);
                }
                Ok(chat)
            })?
            .collect::<Result<_, _>>()?;
        let mut ticks = HashMap::new(); // (network, direct) → whether its chats say how far a message got
        for chat in &mut chats {
            chat["last_message"] = self.last_message(chat["chat_id"].as_str().unwrap_or(""))?;
            if self.pictures {
                let of = (chat["network"].as_str().unwrap_or("").to_string(), chat["kind"] == "direct");
                let on = match ticks.get(&of) {
                    Some(on) => *on,
                    None => marks::shown(self.store, &of.0, of.1)?,
                };
                ticks.insert(of, on);
                chat["ticks"] = json!(on);
            }
        }
        Ok(json!(chats))
    }

    fn last_message(&self, room: &str) -> Result<Value> {
        let sql = format!(
            "SELECT e.sender, e.ts, {BODY_SQL}, e.kind, e.file_name, e.redacted, e.event_id FROM events e
             WHERE e.room_id = ?1 AND e.replaces IS NULL AND {} ORDER BY e.ts DESC LIMIT 1",
            still_says("?2")
        );
        type Row = (String, i64, Option<String>, String, Option<String>, bool, String);
        let row: Option<Row> = self
            .store
            .db
            .prepare_cached(&sql)?
            .query_row([room, &self.owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .optional()?;
        let Some((sender, ts, body, kind, file, redacted, id)) = row else {
            return Ok(Value::Null);
        };
        let mut last = json!({
            "from": self.name(room, sender.clone())?,
            "at": time(ts),
        });
        if redacted {
            last["deleted"] = json!(true);
            return Ok(last);
        }
        if kind != "text" {
            last["kind"] = json!(kind);
        }
        last["text"] = json!(one_line(&kind, body, file, 160));
        if self.pictures && sender == self.owner {
            Marks::of(self.store, &self.owner, room)?.add_to(&mut last, &id)?;
        }
        Ok(last)
    }

    /// Who has read a message of the user's, by name.
    pub fn read_by(&self, room: &str, message: &str) -> Result<Vec<Value>> {
        if self.hides(room, None)? || self.store.shuts_message(message)? {
            bail!(self.no_chat(room));
        }
        Marks::of(self.store, &self.owner, room)?.read_by(message)
    }

    pub fn chat_info(&self, room: &str) -> Result<Value> {
        let now = now();
        let row: Option<(Value, Option<String>)> = self
            .store
            .db
            .query_row(
                &format!(
                    "SELECT {TITLE_SQL}, r.network, r.is_dm, r.unread, r.history_complete, r.topic, {WORKSPACE_SQL},
                       r.avatar, {}, p.until, r.last_ts
                     FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id LEFT JOIN places p ON p.room_id = r.room_id
                     WHERE r.room_id = ?2",
                    state_sql(now)
                ),
                params![self.owner, room],
                |r| {
                    let network: Option<String> = r.get(1)?;
                    let mut info = json!({
                        "chat_id": room,
                        "title": r.get::<_, String>(0)?,
                        "network": network,
                        "workspace": r.get::<_, String>(6)?,
                        "kind": if r.get(2)? { "direct" } else { "group" },
                        "topic": r.get::<_, Option<String>>(5)?,
                        "unread": r.get::<_, i64>(3)?,
                        "history_complete": r.get::<_, bool>(4)?,
                    });
                    add_state(&mut info, r.get(8)?, r.get(9)?, r.get(10)?, now);
                    if let (true, Some(p)) = (self.pictures, r.get::<_, Option<String>>(7)?) {
                        info["picture"] = json!(p);
                    }
                    Ok((info, network))
                },
            )
            .optional()?;
        let Some((mut info, network)) = row else { bail!(self.no_chat(room)) };
        if self.hides(room, network.as_deref())? {
            bail!(self.no_chat(room));
        }
        let mut members: Vec<String> = self.others(room)?.into_iter().map(|(_, m)| m.name).collect();
        info["member_count"] = json!(members.len() + 1); // with the user
        members.sort();
        members.truncate(50);
        info["members"] = json!(members);
        // Only the open folder gets here with one.
        if self.store.is_locked(room)? {
            info["locked"] = json!(true);
        }
        // For the app: agents can't react and send no files.
        let allowed = self.store.reactions_allowed(room)?;
        if self.pictures && allowed.each > 0 {
            info["reactions"] = json!({ "each": allowed.each, "only": allowed.only });
        }
        if self.pictures {
            info["files"] = json!(Taken::of(self.store, room)?.is_some());
            info["voice"] = json!(Way::of(self.store, room)?.is_some());
            info["ticks"] = json!(marks::shown(self.store, network.as_deref().unwrap_or(""), info["kind"] == "direct")?);
            info["votes"] = json!(network.is_some_and(|n| takes_votes(&n)));
        }
        Ok(info)
    }

    /// Who is in a chat now, without the user and what belongs to the bridge. A chat with one
    /// person has them, also once they are gone.
    fn others(&self, room: &str) -> Result<Vec<(String, Member)>> {
        let mut st = self.store.db.prepare_cached(&format!(
            "SELECT m.user_id, COALESCE(m.display_name, m.user_id), m.avatar FROM members m JOIN rooms r ON r.room_id = m.room_id
             WHERE m.room_id = ?2 AND (r.is_dm = 1 OR m.membership = 'join') AND {SOMEBODY_SQL}"
        ))?;
        let rows = st.query_map([&self.owner, room], |r| Ok((r.get(0)?, Member { name: called(r.get(1)?), picture: r.get(2)? })))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// What WhatsApp and Signal show about a group: what it is about, and who is in it. For
    /// the window; the user comes first, then whoever runs it, then the others by name.
    pub fn group(&self, room: &str) -> Result<Value> {
        let info = self.chat_info(room)?; // also refuses what is hidden
        let (admins, mine) = (self.store.admins(room)?, self.members(room)?.remove(&self.owner));
        let mut others = self.others(room)?;
        others.sort_by_cached_key(|(id, m)| {
            (!admins.contains(id), !m.name.starts_with(char::is_alphabetic), m.name.to_lowercase())
        });
        let me = (self.owner.clone(), Member { name: "me".into(), picture: mine.and_then(|m| m.picture) });
        let people = [me].into_iter().chain(others).map(|(id, m)| json!({ "name": m.name, "picture": m.picture, "admin": admins.contains(&id) }));
        Ok(json!({ "topic": info["topic"], "member_count": info["member_count"], "people": people.collect::<Vec<_>>() }))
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
            let before = before.unwrap_or(i64::MAX);
            ids = self.ids(room, "e.ts < ?2", before, limit, "DESC")?;
            // The window asks for older ones with the time of the first message,
            // which says seconds. Several pictures sent together have the same
            // second, or the same millisecond: that second comes as a whole.
            if let (true, Some(id)) = (self.pictures && ids.len() as i64 == limit, ids.last()) {
                let ts: i64 = self.store.db.query_row("SELECT ts FROM events WHERE event_id = ?1", [id], |r| r.get(0))?;
                let whole = ts - ts.rem_euclid(1000);
                ids = self.ids(room, &format!("e.ts < ?2 AND e.ts >= {whole}"), before, i64::MAX, "DESC")?;
            }
            ids.reverse();
        }
        let members = self.members(room)?;
        // For the window: how far your messages got is its alone so far.
        let marks = if self.pictures { Some(Marks::of(self.store, &self.owner, room)?) } else { None };
        let mut messages = Vec::new();
        for id in &ids {
            let mut m = self.message(&members, id)?;
            if let Some(marks) = marks.as_ref().filter(|_| m["from"] == "me") {
                marks.add_to(&mut m, id)?;
            }
            messages.push(m);
        }
        let oldest: Option<i64> = match ids.first() {
            Some(id) => Some(self.store.db.query_row("SELECT ts FROM events WHERE event_id = ?1", [id], |r| r.get(0))?),
            None => None,
        };
        let more_before = match oldest {
            Some(ts) => self.store.db.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM events e WHERE e.room_id = ?1 AND e.ts < ?2 AND e.replaces IS NULL AND {})", still_says("?3")),
                params![room, ts, self.owner],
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

    /// Of the same millisecond, the one that came first is first: a bridge makes
    /// one message with several pictures into several.
    fn ids(&self, room: &str, cond: &str, ts: i64, limit: i64, order: &str) -> Result<Vec<String>> {
        let mut st = self.store.db.prepare_cached(&format!(
            "SELECT e.event_id FROM events e WHERE e.room_id = ?1 AND e.replaces IS NULL AND {cond} AND {}
             ORDER BY e.ts {order}, e.rowid {order} LIMIT ?3",
            still_says("?4")
        ))?;
        let rows = st.query_map(params![room, ts, limit, self.owner], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Where a location message points: where it was moved to last and when, if
    /// the network says so. One that came late, in place of "hasn't arrived
    /// yet", began with the first that has coordinates; that is no move.
    pub fn place(&self, id: &str) -> Result<Value> {
        let (body, geo): (Option<String>, Option<String>) = self.store.db.query_row(
            &format!("SELECT {BODY_SQL}, e.geo FROM events e WHERE e.event_id = ?1 AND e.kind = 'location' AND e.redacted = 0"),
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut st = self.store.db.prepare_cached("SELECT geo, ts FROM events WHERE replaces = ?1 AND geo IS NOT NULL ORDER BY ts DESC LIMIT 2")?;
        let later = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, i64)>, _>>()?;
        let at = later.first().map(|(geo, _)| geo).or(geo.as_ref());
        let mut p = place::described(body.as_deref().unwrap_or(""), at.map(String::as_str));
        if let Some((_, ts)) = later.first().filter(|_| geo.is_some() || later.len() > 1) {
            p["moved"] = json!(time(*ts));
        }
        Ok(p)
    }

    fn message(&self, members: &Members, id: &str) -> Result<Value> {
        let (sender, ts, kind, body, file, mime, reply_to, redacted, edited, heard, tidied, (fixes, missing, info, here, txn, link, poll)): (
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
            (Option<String>, Option<String>, Option<String>, bool, Option<String>, Option<String>, Option<String>),
        ) = self.store.db.prepare_cached(
            &format!(
                "SELECT e.sender, e.ts, e.kind, {BODY_SQL}, e.file_name, e.mimetype, e.reply_to, e.redacted,
                   {EDITED_SQL},
                   (SELECT t.done FROM transcripts t WHERE t.event_id = e.event_id AND (t.done OR t.tries > 0)),
                   (SELECT t.tidied > 0 FROM transcripts t WHERE t.event_id = e.event_id AND t.raw != e.body),
                   (SELECT t.fixes FROM transcripts t WHERE t.event_id = e.event_id),
                   e.missing, e.info, e.media_url IS NOT NULL, e.txn, {LINK_SQL}, e.poll
                 FROM events e WHERE e.event_id = ?1"
            ),
        )?
        .query_row([id], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                r.get(9)?, r.get(10)?, (r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?, r.get(17)?),
            ))
        })?;
        let mut m = json!({
            "id": id,
            "from": self.who(members, &sender),
            "at": time(ts),
        });
        if let (true, Some(p)) = (self.pictures, members.get(&sender).and_then(|s| s.picture.as_ref())) {
            m["picture"] = json!(p);
        }
        if self.pictures {
            m["ts"] = json!(ts);
            if let Some(txn) = txn {
                m["txn"] = json!(txn);
            }
        }
        if redacted {
            m["deleted"] = json!(true);
            // The window says that one is missing from an album.
            if self.pictures && matches!(kind.as_str(), "image" | "video") {
                m["kind"] = json!(kind);
            }
            return Ok(m);
        }
        if kind != "text" {
            m["kind"] = json!(kind);
        }
        if kind == "location" {
            m["place"] = self.place(id)?;
        }
        let body = body.filter(|b| !b.is_empty());
        let has_file = matches!(kind.as_str(), "image" | "video" | "audio" | "sticker" | "file");
        // A bubble with nothing in it says nothing: whatever comes without its
        // file or words can only be seen elsewhere, too.
        let lost = !here && (has_file || (kind == "other" && body.is_none()));
        // An older Corvy brings in a file and doesn't know that it was missing.
        let why = missing.as_deref().filter(|_| !here).or(lost.then_some(bridged::PHONE));
        if let Some(b) = body.or_else(|| (kind == "other").then(|| "Message".into())) {
            if let Some(l) = link.and_then(|l| links::given_out(&l, &b, self.pictures)) {
                m["link"] = l;
            }
            m["text"] = json!(b);
        }
        if let Some(p) = poll.and_then(|p| serde_json::from_str(&p).ok()) {
            m["poll"] = self.poll(members, id, &p)?;
        }
        let name = file.map(|f| if f.is_empty() { f } else { file_name(&f) });
        // How large and long it is, for the window also how wide.
        let mut about: serde_json::Map<String, Value> = info.and_then(|i| serde_json::from_str(&i).ok()).unwrap_or_default();
        about.retain(|k, _| self.pictures || matches!(k.as_str(), "size" | "duration"));
        if let Some(why) = why {
            // Of a second version nobody has the first of, only the phone knows more.
            about.insert("why".into(), json!(if why == bridged::GONE { why } else { bridged::PHONE }));
            about.extend(name.filter(|n| !n.is_empty()).map(|n| ("name".into(), json!(n))));
            m["missing"] = about.into();
        } else if let Some(name) = name {
            about.extend([("name".into(), json!(name)), ("type".into(), json!(mime))]);
            // The window has the first picture of this video already (`Store::still`).
            let sql = "SELECT s.ms FROM stills s JOIN events e USING (event_id, media_url) WHERE event_id = ?1";
            if self.pictures
                && let Some(ms) = self.store.db.query_row(sql, [id], |r| r.get::<_, Option<i64>>(0)).optional()?
            {
                about.insert("still".into(), json!(true));
                if let (Some(ms), false) = (ms, about.contains_key("duration")) {
                    about.insert("duration".into(), json!(ms));
                }
            }
            m["attachment"] = about.into();
            // What is written in a picture, read by a computer.
            let text: Option<String> = self
                .store
                .db
                .query_row("SELECT text FROM picture_texts WHERE event_id = ?1 AND text != ''", [id], |r| r.get(0))
                .optional()?;
            if let Some(t) = text {
                m["picture_text"] = json!(t);
            }
        }
        if kind == "audio" && here {
            // "done": `text` is what was said, written down by a computer.
            m["transcript"] = json!(match heard {
                Some(true) => "done",
                Some(false) => "failed",
                None if !crate::config::Settings::load().voice_text => "none",
                None => match crate::speech(self.store) {
                    crate::Speech::Works | crate::Speech::Loading(_, _, None) => "pending",
                    _ => "none",
                },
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
        if edited {
            m["edited"] = json!(true);
        }
        if let Some(r) = reply_to {
            let quoted: Option<(String, Option<String>, String, Option<String>, bool, String, Option<String>)> = self
                .store
                .db
                .query_row(
                    &format!(
                        "SELECT e.sender, {BODY_SQL}, e.kind, e.file_name, e.redacted, e.room_id,
                           (SELECT r.network FROM rooms r WHERE r.room_id = e.room_id)
                         FROM events e WHERE e.event_id = ?1"
                    ),
                    [&r],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
                )
                .optional()?;
            // Networks let people quote one chat in another, also one that is
            // locked or kept from agents.
            let hidden = quoted.as_ref().map(|q| self.hides(&q.5, q.6.as_deref())).transpose()?;
            let quoted = quoted
                .filter(|_| hidden == Some(false))
                .map(|(sender, body, kind, file, redacted, ..)| (sender, body, kind, file, redacted));
            m["reply_to"] = match quoted {
                Some((s, _, _, _, true)) => json!({ "id": r, "from": self.who(members, &s), "deleted": true }),
                Some((s, b, kind, file, false)) => {
                    let mut q = json!({ "id": r, "from": self.who(members, &s), "text": one_line(&kind, b, file, 120) });
                    if kind != "text" {
                        q["kind"] = json!(kind);
                    }
                    q
                }
                None => json!({ "id": r }),
            };
        }
        let reactions = self.reactions(members, id)?;
        if !reactions.is_empty() {
            m["reactions"] = json!(reactions);
        }
        Ok(m)
    }

    /// Who reacted to a message with what. While someone's reaction is being
    /// changed there are two: where a network has one per person, the newer
    /// counts. By arrival, because the phone's clock may be ahead.
    fn reactions(&self, members: &Members, message: &str) -> Result<Vec<Value>> {
        let mut st = self.store.db.prepare_cached(
            "SELECT x.key, x.sender FROM reactions x JOIN rooms r ON r.room_id = x.room_id
             WHERE x.target = ?1 AND NOT (COALESCE(r.reactions_each, 0) = 1 AND EXISTS
               (SELECT 1 FROM reactions y WHERE y.target = x.target AND y.sender = x.sender AND y.rowid > x.rowid))
             ORDER BY x.ts",
        )?;
        let rows = st.query_map([message], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut all = Vec::new();
        for row in rows {
            let (key, sender) = row?;
            all.push(json!({ "emoji": key, "from": self.who(members, &sender) }));
        }
        Ok(all)
    }

    /// A poll as it stands now: who chose what. For the window also what a vote calls an
    /// answer, how many one may choose, and everyone's picture and when they voted.
    fn poll(&self, members: &Members, message: &str, poll: &Poll) -> Result<Value> {
        let is = self.store.stands(message)?;
        let answers = poll.answers.iter().map(|a| {
            let by: Vec<Value> = is.votes.iter().filter(|(_, chose, _)| chose.contains(&a.id)).map(|(who, _, ts)| {
                let name = self.who(members, who);
                if !self.pictures {
                    return json!(name);
                }
                json!({ "from": name, "picture": members.get(who).and_then(|m| m.picture.as_ref()), "ts": ts })
            }).collect();
            let mut answer = json!({ "text": a.text, "votes": by.len(), "by": by });
            if self.pictures {
                answer["id"] = json!(a.id);
            }
            answer
        });
        let mut now = json!({ "question": poll.question, "answers": answers.collect::<Vec<_>>(), "voters": is.votes.iter().filter(|(_, answers, _)| !answers.is_empty()).count() });
        if is.ended {
            now["ended"] = json!(true);
        }
        // The bridges bring old polls, but not who had voted in them.
        let old = "SELECT COALESCE(e.ts < r.created, 0) FROM events e JOIN rooms r ON r.room_id = e.room_id WHERE e.event_id = ?1";
        if self.store.db.query_row(old, [message], |r| r.get(0)).optional()?.unwrap_or(false) {
            now["votes_missing"] = json!("phone");
        }
        if self.pictures {
            now["most"] = json!(poll.most);
        }
        Ok(now)
    }

    /// The same by the ids of its chat and message, for the window after a vote.
    /// Nothing if there is none, or its chat was locked meanwhile.
    pub fn poll_in(&self, room: &str, message: &str) -> Result<Value> {
        match self.store.poll(room, message)?.filter(|_| !self.hides(room, None).unwrap_or(true)) {
            Some(poll) => self.poll(&self.members(room)?, message, &poll),
            None => Ok(Value::Null),
        }
    }

    /// Nothing if the chat isn't to be seen here, or not any more.
    pub fn reactions_to(&self, room: &str, message: &str) -> Result<Value> {
        if self.hides(room, None)? {
            return Ok(Value::Null);
        }
        Ok(json!(self.reactions(&self.members(room)?, message)?))
    }

    /// The reactions to a chat's messages since `after` (epoch ms), by message, its polls,
    /// how far yours got, and what the bridge said since `said` about things that weren't sent.
    /// For a window that is scrolled up: it stays where it is.
    pub fn reactions_since(&self, room: &str, after: i64, said: i64) -> Result<Value> {
        if self.hides(room, None)? {
            bail!(self.no_chat(room));
        }
        let members = self.members(room)?;
        let list = |sql: &str, ts: i64| -> Result<Vec<(String, String)>> {
            let mut st = self.store.db.prepare_cached(&format!("{sql} AND {} ORDER BY e.ts", still_says("?3")))?;
            let rows = st.query_map(params![room, ts, self.owner], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        let mut by_message = serde_json::Map::new();
        for (id, _) in list(
            "SELECT e.event_id, '' FROM events e WHERE e.room_id = ?1 AND e.ts >= ?2 AND e.redacted = 0
               AND EXISTS (SELECT 1 FROM reactions x WHERE x.target = e.event_id)",
            after,
        )? {
            let reactions = self.reactions(&members, &id)?;
            by_message.insert(id, json!(reactions));
        }
        let mut polls = serde_json::Map::new();
        for (id, poll) in list("SELECT e.event_id, e.poll FROM events e WHERE e.room_id = ?1 AND e.ts >= ?2 AND e.redacted = 0 AND e.poll IS NOT NULL", after)? {
            if let Ok(poll) = serde_json::from_str(&poll) {
                polls.insert(id.clone(), self.poll(&members, &id, &poll)?);
            }
        }
        let (marks, mut got) = (Marks::of(self.store, &self.owner, room)?, serde_json::Map::new());
        for (id, _) in list("SELECT e.event_id, '' FROM events e WHERE e.room_id = ?1 AND e.ts >= ?2 AND e.redacted = 0 AND e.sender = ?3 AND e.replaces IS NULL", after)? {
            let mut m = json!({});
            marks.add_to(&mut m, &id)?;
            if m["got"].is_string() {
                got.insert(id, m);
            }
        }
        let failed = list(
            "SELECT e.event_id, e.body FROM events e JOIN rooms r ON r.room_id = e.room_id
             WHERE e.room_id = ?1 AND e.ts > ?2 AND e.kind = 'notice' AND e.reply_to IS NOT NULL AND e.sender = r.bridge_bot",
            said,
        )?;
        let failed: Vec<Value> = failed
            .into_iter()
            .filter(|(_, body)| body.starts_with(FAILED))
            .map(|(id, body)| json!({ "id": id, "text": body }))
            .collect();
        Ok(json!({ "reactions": by_message, "polls": polls, "got": got, "failed": failed }))
    }

    /// One line of a message, as the list of chats has it. None if it isn't there, or
    /// was deleted.
    pub(crate) fn line(&self, message: &str) -> Result<Option<String>> {
        let sql = format!("SELECT e.kind, {BODY_SQL}, e.file_name FROM events e WHERE e.event_id = ?1 AND e.redacted = 0");
        let line = |r: &rusqlite::Row| Ok(one_line(&r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, 160));
        Ok(self.store.db.query_row(&sql, [message], line).optional()?)
    }

    pub fn search(&self, query: &str, f: &SearchFilter) -> Result<Value> {
        let fts = fts_query(query);
        if fts.is_empty() {
            bail!("empty search");
        }
        let mut rest = String::from(
            "JOIN rooms r ON r.room_id = e.room_id
             LEFT JOIN workspaces w ON w.room_id = r.room_id
             WHERE {table} MATCH ? AND e.redacted = 0 AND r.network IS NOT NULL AND ",
        ) + &still_says("?");
        let mut args: Vec<Sql> = vec![Sql::Text(fts), Sql::Text(self.owner.clone())];
        if let Some(n) = f.network {
            rest.push_str(" AND r.network = ?");
            args.push(Sql::Text(n.to_lowercase()));
        }
        if let Some(w) = f.workspace {
            rest.push_str(&format!(" AND {WORKSPACE_SQL} = ?"));
            args.push(Sql::Text(w.into()));
        }
        if let Some(within) = f.within {
            let (matching, with) = self.matching(within, now())?;
            let mut st = self.store.db.prepare(&number_params(&format!("SELECT r.room_id FROM {matching} AND ?1 IS NOT NULL")))?;
            let chats: Vec<String> = st.query_map(params_from_iter(with.iter()), |r| r.get(0))?.collect::<Result<_, _>>()?;
            rest.push_str(" AND e.room_id IN (SELECT value FROM json_each(?))");
            args.push(Sql::Text(json!(chats).to_string()));
        }
        if let Some(r) = f.chat {
            rest.push_str(" AND e.room_id = ?");
            args.push(Sql::Text(r.into()));
        }
        // `within` has said already which ones; else they aren't looked into.
        if !f.within.is_some_and(|w| w.locked) {
            rest.push_str(concat!(" AND e.room_id NOT IN ", locked_rooms!()));
        }
        for n in &self.blocked.networks {
            rest.push_str(" AND r.network != ?");
            args.push(Sql::Text(n.clone()));
        }
        for c in &self.blocked.chats {
            rest.push_str(" AND e.room_id != ?");
            args.push(Sql::Text(c.clone()));
        }
        if let Some(a) = f.after {
            rest.push_str(" AND e.ts >= ?");
            args.push(Sql::Integer(a));
        }
        if let Some(b) = f.before {
            rest.push_str(" AND e.ts < ?");
            args.push(Sql::Integer(b));
        }
        rest.push_str(" ORDER BY e.ts DESC LIMIT ?");
        let limit = f.limit.clamp(1, 100);
        args.push(Sql::Integer(limit));
        // What people wrote or said, then what is written in pictures.
        type Row = (String, String, String, i64, String, String, bool);
        let mut rows: Vec<Row> = Vec::new();
        let mut seen = HashSet::new();
        for (table, from) in [
            ("events_fts", "events_fts JOIN events e ON e.rowid = events_fts.rowid"),
            (
                "picture_texts_fts",
                "picture_texts_fts JOIN picture_texts p ON p.id = picture_texts_fts.rowid JOIN events e ON e.event_id = p.event_id",
            ),
        ] {
            let in_picture = table == "picture_texts_fts";
            let mut st = self.store.db.prepare(&format!(
                "SELECT COALESCE(e.replaces, e.event_id), e.room_id, e.sender, e.ts,
                   snippet({table}, 0, '«', '»', '…', 24), {WORKSPACE_SQL} FROM {from} {}",
                rest.replace("{table}", table)
            ))?;
            let found = st.query_map(params_from_iter(args.iter()), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, in_picture))
            })?;
            for row in found {
                // A message is one hit, also if it was edited and says it twice.
                let row: Row = row?;
                if seen.insert(row.0.clone()) {
                    rows.push(row);
                }
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.3));
        rows.truncate(limit as usize);
        let mut hits = Vec::new();
        let mut chats: HashMap<String, Value> = HashMap::new();
        for (id, room, sender, ts, snippet, workspace, in_picture) in rows {
            if !chats.contains_key(&room) {
                chats.insert(room.clone(), self.chat_info(&room)?);
            }
            let chat = &chats[&room];
            let mut hit = json!({
                "message_id": id,
                "chat_id": room,
                "chat": chat["title"],
                "network": chat["network"],
                "workspace": workspace,
                "from": self.who(&self.members(&room)?, &sender),
                "at": time(ts),
                "text": snippet,
            });
            if in_picture {
                hit["in_picture"] = json!(true);
            }
            if chat["picture"].is_string() {
                hit["picture"] = chat["picture"].clone();
            }
            hits.push(hit);
        }
        Ok(json!(hits))
    }

    /// The spaces in their order, with how many chats are in each, and how many
    /// unread messages, as in `stats`. Leaves out a space the user made if all
    /// its chats are locked or kept from agents: its name would say something about
    /// them, also after the user has left them. In the window it stays.
    fn counted_spaces(&self) -> Result<Vec<(Space, i64, i64)>> {
        let mut st = self.store.db.prepare(&format!(
            "SELECT {WORKSPACE_SQL}, r.network, r.room_id,
               CASE WHEN {A_CHAT_SQL} THEN CASE WHEN r.unread > 0 AND {} IN ('pinned', 'active') THEN r.unread ELSE 0 END END,
               r.room_id IN {}
             FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id LEFT JOIN places p ON p.room_id = r.room_id",
            state_sql(now()),
            locked_rooms!()
        ))?;
        // Each room with its unread messages, None if it isn't in the list.
        let rooms: Vec<(String, Option<String>, String, Option<i64>, bool)> =
            st.query_map([&self.owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
        let hides = |room: &str, network: &Option<String>, locked: bool| self.blocked.hides(room, network.as_deref()) || (locked && !self.pictures);
        let counted = self.store.spaces()?.into_iter().filter_map(|s| {
            let (hidden, seen): (Vec<_>, Vec<_>) =
                rooms.iter().filter(|r| r.0 == s.id).partition(|(_, network, room, _, locked)| hides(room, network, *locked));
            let chats: Vec<i64> = seen.iter().filter_map(|r| r.3).collect();
            let shown = s.id == WORK || s.id == PRIVATE || hidden.is_empty() || !chats.is_empty();
            shown.then(|| (s, chats.len() as i64, chats.iter().sum()))
        });
        Ok(counted.collect())
    }

    /// The space that is called this, or has this id.
    pub fn space(&self, called: &str) -> Result<Space> {
        let id = called.trim().to_lowercase();
        let all: Vec<Space> = self.counted_spaces()?.into_iter().map(|(s, ..)| s).collect();
        let found = all.iter().find(|s| s.name.to_lowercase() == id).or_else(|| all.iter().find(|s| s.id == id));
        found.cloned().with_context(|| {
            format!("there is no space {called:?}; there are {}", all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "))
        })
    }

    pub fn spaces(&self) -> Result<Value> {
        let all = self.counted_spaces()?;
        Ok(all.iter().map(|(s, chats, unread)| json!({ "id": s.id, "name": s.name, "chats": chats, "unread": unread })).collect())
    }

    /// Counts per network, all together or for one space, and per space.
    /// `unread` leaves out muted, snoozed and settled chats.
    pub fn stats(&self, workspace: Option<&str>) -> Result<Value> {
        let shown = format!(
            "{A_CHAT_SQL} AND r.network NOT IN (SELECT value FROM json_each(?3)) AND r.room_id NOT IN (SELECT value FROM json_each(?4))"
        );
        let (networks, chats) = (json!(self.blocked.networks).to_string(), json!(self.blocked.chats).to_string());
        let mut st = self.store.db.prepare(&format!(
            "SELECT r.network, count(*),
               sum((SELECT count(*) FROM events e WHERE e.room_id = r.room_id AND e.replaces IS NULL)),
               sum(r.history_complete = 0), sum(CASE WHEN {} IN ('pinned', 'active') THEN r.unread ELSE 0 END)
             FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id LEFT JOIN places p ON p.room_id = r.room_id
             WHERE {shown} AND (?2 IS NULL OR {WORKSPACE_SQL} = ?2)
             GROUP BY r.network ORDER BY r.network",
            state_sql(now())
        ))?;
        let rows: Vec<Value> = st
            .query_map(params![self.owner, workspace, networks, chats], |r| {
                Ok(json!({
                    "network": r.get::<_, String>(0)?,
                    "chats": r.get::<_, i64>(1)?,
                    "messages": r.get::<_, i64>(2)?,
                    "chats_still_loading_history": r.get::<_, i64>(3)?,
                    "unread": r.get::<_, i64>(4)?,
                }))
            })?
            .collect::<Result<_, _>>()?;
        let to_review: i64 = self.store.db.query_row(
            &format!(
                "SELECT count(*) FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id WHERE {shown} AND {}",
                to_review_sql()
            ),
            params![self.owner, None::<&str>, networks, chats],
            |r| r.get(0),
        )?;
        let synced: Option<i64> = self
            .store
            .get_state("synced_at")?
            .and_then(|s| s.parse().ok());
        Ok(json!({
            "networks": rows,
            "workspaces": self.spaces()?,
            "to_review": to_review,
            "last_sync": synced.map(|s| time(s * 1000)),
        }))
    }
}

/// Writes where a chat stands into its JSON.
fn add_state(chat: &mut Value, state: String, until: Option<i64>, last_ts: Option<i64>, now: i64) {
    if state == "snoozed" {
        chat["snoozed_until"] = json!(until.map(time));
    }
    // Shown for a day, unless someone wrote since.
    if let ("active" | "pinned", Some(u)) = (state.as_str(), until)
        && u <= now
        && u > now - 86_400_000
        && u > last_ts.unwrap_or(0)
    {
        chat["woke_at"] = json!(time(u));
    }
    chat["state"] = json!(state);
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
pub(crate) mod tests {
    use super::*;

    pub(crate) fn filled() -> (tempfile::TempDir, Store) {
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
    fn times_are_local_in_summer_and_winter() {
        let berlin = || TimeZone::get("Europe/Berlin").unwrap();
        let at = |s: &str| parse_time_in(berlin(), s).map(|ts| time_in(berlin(), ts)).unwrap_or_default();
        assert_eq!(at("2026-12-14"), "2026-12-14T00:00:00+01:00");
        assert_eq!(at("2026-07-14T10:00"), "2026-07-14T10:00:00+02:00");
        assert_eq!(at("2026-07-14 10:00"), at("2026-07-14T10:00:00"));
        assert_eq!(at("2026-07-14T10:00:00Z"), "2026-07-14T12:00:00+02:00");
        assert_eq!(at("2026-07-14T10:00:00-05:00"), "2026-07-14T17:00:00+02:00");
        // Clocks back: 2:30 comes twice, the first counts. Clocks forward: 2:30
        // doesn't exist, the hour after it does.
        assert_eq!(at("2026-10-25T02:30"), "2026-10-25T02:30:00+02:00");
        assert_eq!(at("2026-03-29T02:30"), "2026-03-29T03:30:00+02:00");
        for no in ["", "yesterday", "2026-02-30", "20261214", "2026-12-14T10"] {
            assert!(parse_time(no).is_err(), "{no}");
        }
        // "Until I wake it" (places.js) is stored as the end of the year 9999.
        assert!(time(253_402_214_400_000).starts_with("9999-12-3"));
        assert_eq!(time(i64::MIN), "");
    }

    #[test]
    fn agents_do_not_see_what_the_user_keeps_back() {
        let (_d, st) = filled();
        let mut r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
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
        // Answered privately on WhatsApp, a message of one chat is quoted in another.
        r.blocked = crate::config::AgentAccess { networks: vec![], chats: vec!["!wa:x".into()] };
        st.insert_event(&crate::store::Event {
            event_id: "$quotes".into(), room_id: "!li:x".into(), sender: "@linkedin_a:x".into(), ts: 3, kind: "text".into(),
            body: Some("About that".into()), reply_to: Some("$whatsapp".into()), ..Default::default()
        }).unwrap();
        let said = r.read_chat("!li:x", 10, None, None, None).unwrap().to_string();
        assert!(said.contains("About that") && !said.contains("passt"), "{said}");
        let counted = r.stats(None).unwrap();
        assert_eq!(counted["networks"].as_array().unwrap().len(), 1, "{counted}");
        assert_eq!(counted["workspaces"][1]["chats"], 1, "{counted}");
        // A space's name says something about the chats in it.
        st.add_space("Secret club", true).unwrap();
        let names = |r: &Reader| r.spaces().unwrap().as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names(&r), ["Work", "Private", "Secret club"]);
        let label = crate::store::Label { workspace: "secret club".into(), by_you: true, reason: None, sure: true, seen: None };
        st.set_workspace("!wa:x", &label).unwrap();
        assert_eq!(names(&r), ["Work", "Private"]);
        let no = r.space("Secret club").unwrap_err().to_string();
        assert_eq!(no, "there is no space \"Secret club\"; there are Work, Private");
        st.set_workspace("!li:x", &label).unwrap();
        assert_eq!(names(&r), ["Work", "Private", "Secret club"]);
        // Nor does it show once the user has left the hidden chat, or while it
        // isn't known which network one is on.
        st.set_workspace("!li:x", &crate::store::Label { workspace: PRIVATE.into(), ..label.clone() }).unwrap();
        for (leave, network) in [("leave", Some("whatsapp")), ("join", None)] {
            st.db.execute("UPDATE rooms SET membership = ?1, network = ?2 WHERE room_id = '!wa:x'", rusqlite::params![leave, network]).unwrap();
            assert_eq!(names(&r), ["Work", "Private"], "{leave} {network:?}");
        }
        st.db.execute("UPDATE rooms SET network = 'whatsapp' WHERE room_id = '!wa:x'", []).unwrap();
        r.blocked = Default::default();
        assert!(r.read_chat("!li:x", 10, None, None, None).unwrap().to_string().contains("passt"));
        assert_eq!(r.search("donnerstag", &SearchFilter { limit: 10, ..Default::default() }).unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_group_says_what_it_is_about_and_who_runs_it() {
        let (_d, st) = filled();
        st.ensure_room("!club:x", "join").unwrap();
        for (field, value) in [("network", "whatsapp"), ("name", "Chess club"), ("bridge_bot", "@bot:x"), ("topic", "Every Tuesday\nhttps://example.com"), ("admins", r#"["@bot:x","@ben:x","@owner:x","@gone:x"]"#)] {
            st.set_room_field("!club:x", field, Some(value)).unwrap();
        }
        let many: Vec<String> = (0..60).map(|i| format!("Member {i:02}")).collect();
        for (i, name) in many.iter().enumerate() {
            st.set_member("!club:x", &format!("@m{i}:x"), Some(name), Some("join"), None).unwrap();
        }
        for (user, name, is) in [("@owner:x", "Me", "join"), ("@bot:x", "Bridge", "join"), ("@zoe:x", "+1 202 555 0103", "join"), ("@ben:x", "Ben", "join"), ("@ada:x", "ada", "join"), ("@me:x", "me", "join"), ("@gone:x", "Gone", "leave"), ("@asked:x", "Asked", "invite")] {
            st.set_member("!club:x", user, Some(name), Some(is), (user == "@ben:x").then_some("mxc://x/ben")).unwrap();
        }
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let is = r.group("!club:x").unwrap();
        assert_eq!((&is["topic"], &is["member_count"]), (&json!("Every Tuesday\nhttps://example.com"), &json!(65)), "without the bridge, and without those who left");
        let people = is["people"].as_array().unwrap();
        assert_eq!(people.len(), 65);
        assert_eq!(people[0], json!({ "name": "me", "picture": null, "admin": true }));
        assert_eq!(people[1], json!({ "name": "Ben", "picture": "mxc://x/ben", "admin": true }));
        assert_eq!((&people[2]["name"], &people[63]["name"]), (&json!("ada"), &json!("+1 202 555 0103")), "numbers after names");
        assert_eq!(people.iter().filter(|p| p["name"] == "me").count(), 1, "nobody else is called that");
        let info = r.chat_info("!club:x").unwrap();
        assert_eq!((&info["member_count"], info["members"].as_array().unwrap().len()), (&json!(65), 50));
        // A chat that is kept from someone has no people either.
        let r = Reader { blocked: crate::config::AgentAccess { chats: vec!["!club:x".into()], networks: vec![] }, ..r };
        assert!(r.group("!club:x").is_err());
    }

    #[test]
    fn chats_are_private_unless_slack_or_someone_says_so() {
        use crate::store::Label;
        let (_d, st) = filled();
        st.ensure_room("!sl:x", "join").unwrap();
        st.set_room_field("!sl:x", "network", Some("slack")).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let ids = |f: ChatFilter| -> Vec<String> {
            let chats = r.list_chats(&ChatFilter { limit: 10, ..f }).unwrap();
            chats.as_array().unwrap().iter().map(|c| c["chat_id"].as_str().unwrap().to_string()).collect()
        };
        let work = || ids(ChatFilter { workspace: Some(WORK.into()), ..Default::default() });
        let review = || ids(ChatFilter { to_review: true, ..Default::default() });
        assert_eq!(work(), ["!sl:x"]);
        assert_eq!(ids(ChatFilter { unsorted: true, ..Default::default() }), ["!li:x", "!wa:x"]);

        let label = |workspace: &str, by_you, sure| Label { workspace: workspace.into(), by_you, reason: Some("because".into()), sure, seen: Some(2) };
        st.set_workspace("!wa:x", &label(WORK, false, true)).unwrap();
        st.set_workspace("!li:x", &label(PRIVATE, false, true)).unwrap();
        assert_eq!(work(), ["!wa:x", "!sl:x"]);
        assert_eq!(review(), ["!wa:x"], "private and sure needs no look");
        let hits = r.search("donnerstag", &SearchFilter { workspace: Some(WORK), limit: 10, ..Default::default() }).unwrap();
        assert_eq!(hits.as_array().unwrap().len(), 1);
        assert_eq!(hits[0]["workspace"], "work");
        let s = r.stats(Some(WORK)).unwrap();
        assert_eq!(s["networks"].as_array().unwrap().len(), 2);
        assert_eq!(s["workspaces"], json!([{ "id": "work", "name": "Work", "chats": 2, "unread": 0 }, { "id": "private", "name": "Private", "chats": 1, "unread": 0 }]));
        assert_eq!(s["to_review"], 1);

        let unsorted = || ids(ChatFilter { unsorted: true, ..Default::default() });
        assert!(unsorted().is_empty());
        for i in 0..10 {
            let e = crate::store::Event { event_id: format!("$m{i}"), room_id: "!li:x".into(), sender: "@a:x".into(), kind: "text".into(), body: Some("Hi".into()), ..Default::default() };
            st.insert_event(&e).unwrap();
        }
        assert_eq!(unsorted(), ["!li:x"], "sorted on two messages, now there are more");

        st.set_workspace("!wa:x", &label(PRIVATE, true, true)).unwrap();
        assert_eq!(work(), ["!sl:x"]);
        assert!(review().is_empty());
        assert_eq!(r.chat_info("!wa:x").unwrap()["workspace"], "private");
    }

    #[test]
    fn a_message_that_says_a_word_before_and_after_it_was_edited_is_one_hit() {
        let (_d, st) = filled();
        for (id, body, of) in [("$one", "See you at the harbour", None), ("$two", "See you at the harbour at six", Some("$one"))] {
            let e = crate::store::Event {
                event_id: id.into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 5, kind: "text".into(), body: Some(body.into()),
                replaces: of.map(String::from), ..Default::default()
            };
            st.insert_event(&e).unwrap();
        }
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let hits = r.search("harbour", &SearchFilter { limit: 10, ..Default::default() }).unwrap();
        assert_eq!((hits.as_array().unwrap().len(), hits[0]["message_id"].as_str()), (1, Some("$one")));
    }

    #[test]
    fn a_space_of_the_users_own_holds_chats_like_work_and_private() {
        use crate::store::Label;
        let (_d, st) = filled();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let of = |id: &str| -> Vec<String> {
            let f = ChatFilter { workspace: Some(id.into()), limit: 10, ..Default::default() };
            r.list_chats(&f).unwrap().as_array().unwrap().iter().map(|c| c["chat_id"].as_str().unwrap().to_string()).collect()
        };
        let label = |id: &str, by_you| Label { workspace: id.into(), by_you, reason: Some("because".into()), sure: true, seen: Some(2) };
        st.add_space("Böse Überraschung", true).unwrap();
        let id = r.space(" BÖSE überraschung ").unwrap().id;
        st.set_workspace("!li:x", &label(&id, false)).unwrap();
        assert_eq!((of(&id), of(PRIVATE)), (vec!["!li:x".to_string()], vec!["!wa:x".to_string()]));
        assert_eq!(r.stats(None).unwrap()["to_review"], 1, "the user looks at what an agent put there");
        assert_eq!(r.count_chats(&ChatFilter { unsorted: true, ..Default::default() }).unwrap(), 1);
        let found = |f: &ChatFilter| r.search("donnerstag", &SearchFilter { within: Some(f), limit: 10, ..Default::default() }).unwrap();
        let in_it = ChatFilter { workspace: Some(id.clone()), ..Default::default() };
        assert_eq!(found(&in_it)[0]["workspace"], json!(id));
        assert_eq!(found(&in_it).as_array().unwrap().len(), 1);
        assert_eq!(found(&ChatFilter { needs_reply: true, ..Default::default() }).as_array().unwrap().len(), 1, "and views hold for messages too");
        assert_eq!(found(&ChatFilter { needs_reply: true, network: Some("whatsapp".into()), ..Default::default() }), json!([]));

        st.delete_space(&id).unwrap();
        assert_eq!((of(&id).len(), of(PRIVATE).len()), (0, 2));
        assert!(r.space("Böse Überraschung").is_err());
        assert_eq!(r.stats(None).unwrap()["to_review"], 0);

        // Whoever has no Work has no Slack in it either.
        st.set_room_field("!wa:x", "network", Some("slack")).unwrap();
        assert_eq!(of(WORK), ["!wa:x"]);
        st.delete_space(WORK).unwrap();
        assert_eq!((of(WORK).len(), of(PRIVATE).len()), (0, 2));
    }

    #[test]
    fn chats_can_be_put_away_and_come_back_with_news() {
        use crate::store::Put;
        let (_d, st) = filled();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let now = now();
        let room = || vec!["!wa:x".to_string()];
        let state = || {
            let info = r.chat_info("!wa:x").unwrap();
            let chats = r.list_chats(&ChatFilter { limit: 10, ..Default::default() }).unwrap();
            let listed = chats.as_array().unwrap().iter().find(|c| c["chat_id"] == "!wa:x").unwrap().clone();
            assert_eq!(info["state"], listed["state"]);
            assert!(listed.get("ts").is_none() && listed.get("settled_itself").is_none(), "only the window hears that");
            listed["state"].as_str().unwrap().to_string()
        };
        // Whether something you write would bring it back.
        let window = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let itself = || {
            let chats = window.list_chats(&ChatFilter { limit: 10, ..Default::default() }).unwrap();
            let c = chats.as_array().unwrap().iter().find(|c| c["chat_id"] == "!wa:x").unwrap().clone();
            assert!(c["ts"].is_i64());
            c["settled_itself"] == true
        };
        let mut n = 0;
        let mut write = |sender: &str, kind: &str, ts: i64| {
            n += 1;
            let e = crate::store::Event { event_id: format!("$new{n}"), room_id: "!wa:x".into(), sender: sender.into(), kind: kind.into(), ts, ..Default::default() };
            st.insert_event(&e).unwrap();
        };
        assert_eq!(state(), "settled", "nothing happened for a week");
        assert!(itself());
        st.put(&room(), Put::Front, now).unwrap();
        assert_eq!(state(), "active", "brought back, although it is old");
        write("@a:x", "text", now - 5000);
        assert_eq!(state(), "active");

        let before = st.put(&room(), Put::Settle, now).unwrap();
        assert_eq!(state(), "settled");
        assert!(!itself());
        st.put_back(&before).unwrap();
        assert_eq!(state(), "active", "undone");
        st.put(&room(), Put::Settle, now).unwrap();
        write("@owner:x", "text", now - 4000);
        write("@a:x", "notice", now - 4000);
        write("@a:x", "text", now - 9000);
        assert_eq!(state(), "settled", "your own words, notices and old messages that turn up now are no news");
        write("@a:x", "text", now - 3000);
        assert_eq!(state(), "active");

        // WhatsApp counts in seconds: another one of the same time.
        let before = st.put(&room(), Put::Settle, now).unwrap();
        assert_eq!(state(), "settled");
        let asleep = st.put(&room(), Put::Settle, now).unwrap();
        write("@a:x", "text", now - 3000);
        assert_eq!(state(), "active");
        st.put(&room(), Put::Settle, now).unwrap();
        assert_eq!(state(), "settled", "now it was seen");
        st.put_back(&asleep).unwrap();
        assert_eq!(state(), "active", "as it was before that one came");
        st.put_back(&before).unwrap();

        st.put(&room(), Put::Snooze { until: now + 60_000 }, now).unwrap();
        assert_eq!(state(), "snoozed");
        assert!(r.chat_info("!wa:x").unwrap()["snoozed_until"].is_string());
        let front = r.list_chats(&ChatFilter { in_front: true, limit: 10, ..Default::default() }).unwrap();
        assert!(front.as_array().unwrap().iter().all(|c| c["chat_id"] != "!wa:x"));
        write("@a:x", "text", now - 2000);
        assert_eq!(state(), "active", "news wakes it early");
        st.put(&room(), Put::Snooze { until: now - 1000 }, now).unwrap();
        assert_eq!(state(), "active", "its time has come");
        assert!(r.chat_info("!wa:x").unwrap()["woke_at"].is_string());

        st.set_room_flag("!wa:x", "unread", 3).unwrap();
        let unread = || r.stats(None).unwrap()["networks"].as_array().unwrap().iter().map(|n| n["unread"].as_i64().unwrap()).sum::<i64>();
        st.put(&room(), Put::Pin, now).unwrap();
        assert_eq!((state().as_str(), unread()), ("pinned", 3));
        st.put(&room(), Put::Mute, now).unwrap();
        write("@a:x", "text", now - 1000);
        assert_eq!((state().as_str(), unread()), ("muted", 0), "news leaves a muted chat where it is");
        st.put(&room(), Put::Unmute, now).unwrap();
        assert_eq!(state(), "pinned");

        st.set_muted_rooms(&["!li:x", "!wa:x"]).unwrap();
        assert_eq!(state(), "pinned", "what you said here counts more than the network");
        assert_eq!(r.chat_info("!li:x").unwrap()["state"], "muted");
        st.set_muted_rooms(&[]).unwrap();
        assert_eq!(r.chat_info("!li:x").unwrap()["state"], "settled");
    }

    #[test]
    fn chats_are_found_by_any_name_and_a_notice_is_no_reply() {
        let (_d, st) = filled();
        st.set_room_field("!li:x", "name", Some("Özlem 100%")).unwrap();
        st.set_room_field("!wa:x", "name", Some("Chess_club")).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let found = |q: &str| {
            let f = ChatFilter { query: Some(q.into()), limit: 10, ..Default::default() };
            let all = r.list_chats(&f).unwrap();
            assert_eq!(all.as_array().unwrap().len() as i64, r.count_chats(&f).unwrap());
            all.as_array().unwrap().iter().map(|c| c["chat_id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!((found("özlem"), found("CHESS_"), found("%"), found("_")), (vec!["!li:x".into()], vec!["!wa:x".into()], vec!["!li:x".into()], vec!["!wa:x".into()]));
        assert_eq!(found("s?c"), [] as [String; 0]);

        let waiting = || r.count_chats(&ChatFilter { needs_reply: true, ..Default::default() }).unwrap();
        assert_eq!(waiting(), 1);
        st.insert_event(&crate::store::Event {
            event_id: "$n".into(), room_id: "!wa:x".into(), sender: "@whatsappbot:x".into(), ts: 9, kind: "notice".into(),
            body: Some("Ada joined".into()), ..Default::default()
        }).unwrap();
        assert_eq!(waiting(), 1, "the last message there is still the user's");
        let add = |id: &str, ts, kind: &str, missing: &str| {
            st.insert_event(&crate::store::Event {
                event_id: id.into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts, kind: kind.into(), missing: Some(missing.into()), ..Default::default()
            }).unwrap();
        };
        add("$once", 10, "other", "gone");
        assert_eq!(waiting(), 1, "it could be seen once, and that is over");
        add("$photo", 11, "image", "gone");
        assert_eq!(waiting(), 2, "a photo that didn't come was sent all the same");
    }

    #[test]
    fn a_voice_message_reads_as_what_was_said() {
        let (_d, st) = filled();
        st.insert_event(&crate::store::Event {
            event_id: "$v".into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 9, kind: "audio".into(),
            body: Some(String::new()), media_url: Some("mxc://x/1".into()), file_name: Some("Voice message.ogg".into()),
            ..Default::default()
        }).unwrap();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let last = || {
            let c = r.read_chat("!wa:x", 1, None, None, None).unwrap();
            c["messages"][0].clone()
        };
        assert_ne!(last()["transcript"], "done");
        assert_eq!(last()["text"], Value::Null);
        st.set_transcript("$v", Ok("bis Donnerstag"), 1).unwrap();
        assert_eq!((&last()["transcript"], &last()["text"]), (&json!("done"), &json!("bis Donnerstag")));
        let chats = r.list_chats(&ChatFilter { limit: 1, ..Default::default() }).unwrap();
        assert_eq!((&chats[0]["last_message"]["text"], &chats[0]["last_message"]["kind"]), (&json!("bis Donnerstag"), &json!("audio")));
    }

    #[test]
    fn what_isnt_here_says_so_and_offers_nothing() {
        let (_d, st) = filled();
        let ts = std::cell::Cell::new(10);
        let add = |id: &str, e: crate::store::Event| {
            ts.set(ts.get() + 1);
            st.insert_event(&crate::store::Event { event_id: id.into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: ts.get(), ..e }).unwrap();
        };
        let some = |s: &str| Some(s.to_string());
        let kind = |kind: &str| crate::store::Event { kind: kind.into(), ..Default::default() };
        let mut r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let read = |r: &Reader, id: &str| {
            let all = r.read_chat("!wa:x", 50, None, None, None).unwrap();
            all["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).cloned().unwrap_or(Value::Null)
        };
        let last = |r: &Reader| r.last_message("!wa:x").unwrap();
        add("$voice", crate::store::Event { missing: some("phone"), info: some(r#"{"duration":85000}"#), file_name: some(""), ..kind("audio") });
        let m = read(&r, "$voice");
        assert_eq!((&m["missing"], &m["attachment"], &m["transcript"]), (&json!({"why": "phone", "duration": 85000}), &Value::Null, &Value::Null));
        assert_eq!(last(&r)["text"], "Voice message");
        add("$file", crate::store::Event { missing: some("gone"), file_name: some("Plan.pdf"), body: some("↷ Forwarded message\nFor Friday"), ..kind("file") });
        assert_eq!(read(&r, "$file")["missing"], json!({"why": "gone", "name": "Plan.pdf"}));
        assert_eq!(last(&r)["text"], "For Friday", "the list has the words, not that they were passed on");
        add("$on", crate::store::Event { body: some("↷ Forwarded messages are nice"), ..kind("text") });
        assert_eq!(last(&r)["text"], "↷ Forwarded messages are nice");
        // Not even a line about it: still no empty bubble, and no button.
        add("$nothing", kind("other"));
        add("$photo", crate::store::Event { file_name: some("a.jpg"), ..kind("image") });
        assert_eq!((&read(&r, "$nothing")["text"], &read(&r, "$nothing")["missing"]["why"]), (&json!("Message"), &json!("phone")));
        assert_eq!((&read(&r, "$photo")["missing"]["name"], &read(&r, "$photo")["attachment"]), (&json!("a.jpg"), &Value::Null));

        // What is here has its size; how wide it is only the window needs.
        let film = crate::store::Event {
            media_url: some("mxc://x/1"), body: some("Our dive"), file_name: some("v.mp4"), mimetype: some("video/mp4"),
            info: some(r#"{"duration":4000,"gif":true,"h":720,"size":9000,"w":1280}"#), ..kind("video")
        };
        add("$film", film);
        assert_eq!(read(&r, "$film")["attachment"], json!({"name": "v.mp4", "type": "video/mp4", "size": 9000, "duration": 4000, "w": 1280, "h": 720, "gif": true}));
        // The same once more in another format: it is out of sight, and nobody
        // changed anything.
        add("$again", crate::store::Event { missing: some("copy 19"), ..kind("video") });
        assert_eq!((&read(&r, "$again"), &read(&r, "$film")["edited"]), (&Value::Null, &Value::Null));
        // Of this one only the copy came.
        ts.set(ts.get() + 3_600_000);
        add("$alone", crate::store::Event { missing: some("copy 19"), ..kind("video") });
        assert_eq!(read(&r, "$alone")["missing"], json!({"why": "phone"}));
        r.pictures = false;
        assert_eq!(read(&r, "$film")["attachment"], json!({"name": "v.mp4", "type": "video/mp4", "size": 9000, "duration": 4000}));

        // The words were put right. What comes after that without words, the same
        // film once more or a second try, doesn't bring back the old ones.
        add("$lake", crate::store::Event { media_url: some("mxc://x/2"), body: some("At the lkae"), ..kind("video") });
        add("$right", crate::store::Event { body: some("At the lake"), replaces: some("$lake"), ..kind("video") });
        for (id, missing) in [("$lake19", Some("copy 19")), ("$lakeagain", None)] {
            let media_url = missing.is_none().then(|| "mxc://x/3".to_string());
            add(id, crate::store::Event { missing: missing.map(Into::into), media_url, replaces: some("$lake").filter(|_| missing.is_none()), ..kind("video") });
            assert_eq!((&read(&r, "$lake")["text"], &read(&r, "$lake")["edited"], &read(&r, id)), (&json!("At the lake"), &json!(true), &Value::Null), "{id}");
            assert_eq!(last(&r)["text"], "At the lake");
        }

        // How a second try went is no change, and words that were waited for aren't either.
        add("$old", crate::store::Event { missing: some("phone"), body: some("At the lake"), ..kind("image") });
        add("$tried", crate::store::Event { missing: some("gone"), replaces: some("$old"), ..kind("notice") });
        assert_eq!((&read(&r, "$old")["missing"]["why"], &read(&r, "$old")["edited"]), (&json!("gone"), &Value::Null));
        add("$wait", crate::store::Event { missing: some("phone"), body: some("Message that hasn’t arrived yet"), ..kind("other") });
        add("$came", crate::store::Event { body: some("Here I am"), replaces: some("$wait"), ..kind("text") });
        assert_eq!((&read(&r, "$wait")["text"], &read(&r, "$wait")["edited"], &read(&r, "$wait")["missing"]), (&json!("Here I am"), &Value::Null, &Value::Null));
        add("$said", crate::store::Event { body: some("at 5"), ..kind("text") });
        add("$changed", crate::store::Event { body: some("at 6"), replaces: some("$said"), ..kind("text") });
        assert_eq!((&read(&r, "$said")["text"], &read(&r, "$said")["edited"]), (&json!("at 6"), &json!(true)));
    }

    #[test]
    fn the_window_hears_that_a_still_is_kept() {
        let (_d, st) = filled();
        for (id, info) in [("$film", None), ("$told", Some(r#"{"duration":4000}"#))] {
            st.insert_event(&crate::store::Event {
                event_id: id.into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 9, kind: "video".into(),
                media_url: Some("mxc://x/1".into()), file_name: Some("a.mp4".into()), mimetype: Some("video/mp4".into()),
                info: info.map(Into::into), ..Default::default()
            }).unwrap();
        }
        let about = |id: &str, pictures| {
            let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures };
            let chat = r.read_chat("!wa:x", 5, None, None, None).unwrap();
            let a = chat["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()["attachment"].clone();
            (a["still"].clone(), a["duration"].clone())
        };
        assert_eq!(about("$film", true), (Value::Null, Value::Null));
        for id in ["$film", "$told"] {
            st.keep_still(id, b"jpeg", Some(4200)).unwrap();
        }
        assert_eq!(about("$film", true), (json!(true), json!(4200)), "how long it is was only seen by reading it");
        assert_eq!(about("$told", true), (json!(true), json!(4000)));
        assert_eq!(about("$film", false), (Value::Null, Value::Null), "agents don't need it");
    }

    #[test]
    fn what_is_written_in_a_picture_can_be_read_and_found() {
        let (_d, st) = filled();
        st.insert_event(&crate::store::Event {
            event_id: "$p".into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 9, kind: "image".into(),
            body: Some("from the shop".into()), media_url: Some("mxc://x/1".into()), file_name: Some("a.jpg".into()),
            mimetype: Some("image/jpeg".into()), ..Default::default()
        }).unwrap();
        st.set_picture_text("$p", Ok("Your parcel arrives\non Donnerstag"), 1).unwrap();
        let mut r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let chat = r.read_chat("!wa:x", 1, None, None, None).unwrap();
        assert_eq!(chat["messages"][0]["text"], "from the shop");
        assert_eq!(chat["messages"][0]["picture_text"], "Your parcel arrives\non Donnerstag");
        let search = |r: &Reader, q: &str| r.search(q, &SearchFilter { limit: 10, ..Default::default() }).unwrap();
        let hits = search(&r, "parcel");
        assert_eq!((&hits[0]["message_id"], &hits[0]["in_picture"]), (&json!("$p"), &json!(true)));
        let both = search(&r, "donnerstag");
        assert_eq!((both.as_array().unwrap().len(), &both[0]["message_id"]), (3, &json!("$p")), "newest first, wherever it was found");
        assert_eq!(both[1]["in_picture"], Value::Null);
        r.blocked.chats.push("!wa:x".into());
        assert_eq!(search(&r, "parcel"), json!([]), "a chat kept from agents keeps its pictures too");
    }

    #[test]
    fn the_list_says_what_a_message_is_when_it_has_no_words() {
        let line = |kind: &str, body: Option<&str>, file: Option<&str>| one_line(kind, body.map(Into::into), file.map(Into::into), 160);
        assert_eq!(line("image", None, Some("image.jpg")), "Photo");
        assert_eq!(line("image", Some("the new kitchen"), Some("image.jpg")), "the new kitchen");
        assert_eq!(line("audio", None, Some("Voice message.ogg")), "Voice message");
        assert_eq!(line("audio", None, Some("Song.mp3")), "Song.mp3");
        assert_eq!(line("file", None, Some("Offer.pdf")), "Offer.pdf");
        assert_eq!(line("file", None, Some("")), "File");
        assert_eq!(line("location", Some("Location: 1 Example Road\nhttps://maps.example/?q=1,2"), None), "1 Example Road");
        assert_eq!(line("location", Some("Location: 1.0, 2.0"), None), "Location");
        assert_eq!(line("location", Some("Live location: 1,2"), None), "Live location");

        let (_d, st) = filled();
        let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let first = || r.list_chats(&ChatFilter { limit: 1, ..Default::default() }).unwrap()[0]["last_message"].clone();
        st.insert_event(&crate::store::Event {
            event_id: "$p".into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 9, kind: "image".into(),
            media_url: Some("mxc://x/1".into()), file_name: Some("image.jpg".into()), ..Default::default()
        }).unwrap();
        st.insert_event(&crate::store::Event {
            event_id: "$re".into(), room_id: "!wa:x".into(), sender: "@owner:x".into(), ts: 8, kind: "text".into(),
            body: Some("nice".into()), reply_to: Some("$p".into()), ..Default::default()
        }).unwrap();
        assert_eq!((&first()["kind"], &first()["text"]), (&json!("image"), &json!("Photo")));
        let quoted = || r.read_chat("!wa:x", 2, None, None, None).unwrap()["messages"][0]["reply_to"].clone();
        assert_eq!((&quoted()["kind"], &quoted()["text"]), (&json!("image"), &json!("Photo")));
        st.redact("$p").unwrap();
        assert_eq!((&first()["deleted"], &first()["text"]), (&json!(true), &Value::Null));
        assert_eq!(quoted()["deleted"], true);
    }

    #[test]
    fn only_the_app_gets_pictures() {
        let (_d, st) = filled();
        st.set_room_field("!wa:x", "avatar", Some("mxc://x/chat")).unwrap();
        st.set_member("!wa:x", "@a:x", Some("Ada"), Some("join"), Some("mxc://x/ada")).unwrap();
        st.insert_event(&crate::store::Event {
            event_id: "$a".into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts: 9000, kind: "text".into(),
            body: Some("Donnerstag?".into()), ..Default::default()
        }).unwrap();
        for pictures in [true, false] {
            let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures };
            let chats = r.list_chats(&ChatFilter { limit: 1, ..Default::default() }).unwrap();
            let chat = r.read_chat("!wa:x", 1, None, None, None).unwrap();
            let hit = r.search("donnerstag", &SearchFilter { limit: 1, ..Default::default() }).unwrap();
            for (at, want) in [(&chats[0], "mxc://x/chat"), (&chat["chat"], "mxc://x/chat"), (&chat["messages"][0], "mxc://x/ada"), (&hit[0], "mxc://x/chat")] {
                assert_eq!(at["picture"], if pictures { json!(want) } else { Value::Null });
            }
        }
    }

    /// Several pictures in one message come as several with the same time.
    #[test]
    fn pictures_sent_together_come_together_and_in_order() {
        let (_d, st) = filled();
        let picture = |id: &str, ts: i64| {
            st.insert_event(&crate::store::Event {
                event_id: id.into(), room_id: "!wa:x".into(), sender: "@a:x".into(), ts, kind: "image".into(),
                media_url: Some("mxc://x/1".into()), file_name: Some("a.jpg".into()), mimetype: Some("image/jpeg".into()),
                ..Default::default()
            }).unwrap();
        };
        // Not in the order of their names.
        for (id, ts) in [("$older", 49_000), ("$z", 50_123), ("$b", 50_123), ("$y", 50_123), ("$a", 50_900), ("$last", 61_000)] {
            picture(id, ts);
        }
        st.redact("$b").unwrap();
        let read = |pictures: bool, limit: i64, before: Option<i64>| {
            let r = Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures };
            r.read_chat("!wa:x", limit, before, None, None).unwrap()
        };
        let ids = |c: &Value| c["messages"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // The window asks for older ones by the second it was told.
        let first = read(true, 3, None);
        assert_eq!(ids(&first), ["$z", "$b", "$y", "$a", "$last"], "none of that second is left behind");
        let at = parse_time(first["messages"][0]["at"].as_str().unwrap()).unwrap();
        assert_eq!(at, 50_000);
        assert_eq!(ids(&read(true, 1, Some(at))), ["$older"]);
        assert_eq!((&first["messages"][1]["deleted"], &first["messages"][1]["kind"]), (&json!(true), &json!("image")));
        assert_eq!(first["messages"][0]["ts"], 50_123);
        // Agents get as many as they ask for, and nothing about the window's needs.
        let theirs = read(false, 3, None);
        assert_eq!(ids(&theirs), ["$y", "$a", "$last"]);
        assert_eq!(theirs["messages"][0]["ts"], Value::Null);
        let gone = read(false, 4, None)["messages"][0].clone();
        assert_eq!((&gone["deleted"], &gone["kind"]), (&json!(true), &Value::Null));
    }

    #[test]
    fn a_reaction_that_is_being_changed_shows_once() {
        let (_d, st) = filled();
        let give = |id: &str, sender: &str, key: &str, ts: i64| {
            let r = crate::store::Reaction { event_id: id.into(), room_id: "!li:x".into(), target: "$linkedin".into(), sender: sender.into(), key: key.into(), ts };
            st.insert_reaction(&r).unwrap();
        };
        let r = |pictures| Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures };
        let shown = || {
            let c = r(false).read_chat("!li:x", 1, None, None, None).unwrap();
            let all = c["messages"][0]["reactions"].as_array().cloned().unwrap_or_default();
            all.iter().map(|x| format!("{} {}", x["from"].as_str().unwrap(), x["emoji"].as_str().unwrap())).collect::<Vec<_>>()
        };
        st.set_reactions_allowed("!li:x", 1, None).unwrap();
        // The phone's clock is ahead of this Mac's.
        give("$1", "@owner:x", "👍", 9000);
        give("$2", "@a:x", "🎉", 10);
        give("$3", "@owner:x", "❤️", 5000);
        assert_eq!(shown(), ["@a:x 🎉", "me ❤️"]);
        st.set_reactions_allowed("!li:x", 20, None).unwrap();
        assert_eq!(shown(), ["@a:x 🎉", "me ❤️", "me 👍"], "where one person can give several");

        assert_eq!(r(false).chat_info("!li:x").unwrap()["reactions"], Value::Null, "agents aren't told how");
        assert_eq!(r(true).chat_info("!li:x").unwrap()["reactions"], json!({ "each": 20, "only": null }));
        assert_eq!(r(true).chat_info("!wa:x").unwrap()["reactions"], Value::Null, "nothing known: no button");
        st.set_files_taken("!li:x", Some(r#"{"m.file":{"mime_types":{"*/*":2}}}"#)).unwrap();
        assert_eq!(r(false).chat_info("!li:x").unwrap()["files"], Value::Null, "nor how to send files");
        assert_eq!((&r(true).chat_info("!li:x").unwrap()["files"], &r(true).chat_info("!wa:x").unwrap()["files"]), (&json!(true), &json!(false)));
        assert_eq!(r(true).chat_info("!li:x").unwrap()["voice"], json!(false), "files, but no voice messages");
        st.set_files_taken("!li:x", Some(r#"{"m.file":{"mime_types":{"*/*":2}},"org.matrix.msc3245.voice":{"mime_types":{"audio/mp4":2}}}"#)).unwrap();
        assert_eq!((&r(true).chat_info("!li:x").unwrap()["voice"], &r(false).chat_info("!li:x").unwrap()["voice"]), (&json!(true), &Value::Null));
        let since = |ts| r(true).reactions_since("!li:x", ts, 0).unwrap()["reactions"].clone();
        assert_eq!(since(0)["$linkedin"].as_array().unwrap().len(), 3);
        assert_eq!(since(3), json!({}));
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
