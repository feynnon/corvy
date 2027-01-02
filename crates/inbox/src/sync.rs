//! The indexer: reads the owner's rooms from the Matrix server into the store.

use anyhow::Result;
use serde_json::Value;
use std::collections::HashSet;

use crate::{bridged, files, links, marks, polls};
use crate::matrix::{Client, Refused};
use crate::place;
use crate::store::{Event, Reaction, Store};

/// What `/sync` sends: full room state, up to 100 timeline events per room.
pub const FILTER: &str = r#"{"room":{"timeline":{"limit":100},"state":{"lazy_load_members":false}},"presence":{"not_types":["*"]}}"#;

const HISTORY_PAGE: u32 = 200;

pub struct Indexer<'a> {
    pub store: &'a Store,
    pub owner: String,
}

fn s(v: &Value) -> Option<&str> {
    v.as_str()
}

/// Strips the quoted reply fallback some clients put before the text.
fn strip_reply_fallback(body: &str) -> String {
    if !body.starts_with("> ") {
        return body.to_string();
    }
    match body.split_once("\n\n") {
        Some((quote, rest)) if quote.lines().all(|l| l.starts_with('>')) => rest.to_string(),
        _ => body.to_string(),
    }
}

/// Turns a timeline event into a stored message, if it is one.
pub fn message_from(room: &str, ev: &Value) -> Option<Event> {
    let ty = s(&ev["type"])?;
    if ty != "m.room.message" && ty != "m.sticker" && ty != "m.room.encrypted" {
        return None;
    }
    let content = &ev["content"];
    let mut e = Event {
        event_id: s(&ev["event_id"])?.to_string(),
        room_id: room.to_string(),
        sender: s(&ev["sender"])?.to_string(),
        ts: ev["origin_server_ts"].as_i64().unwrap_or(0),
        // The server tells it only who sent the message.
        txn: s(&ev["unsigned"]["transaction_id"]).map(String::from),
        ..Default::default()
    };
    if ev["unsigned"]["redacted_because"].is_object() || content.as_object().is_some_and(|c| c.is_empty()) {
        e.kind = "other".into();
        e.redacted = true;
        return Some(e);
    }
    if ty == "m.room.encrypted" {
        e.kind = "encrypted".into();
        return Some(e);
    }
    let rel = &content["m.relates_to"];
    if s(&rel["rel_type"]) == Some("m.replace") {
        e.replaces = s(&rel["event_id"]).map(String::from);
        set_content(&mut e, ty, says_now(content));
        return Some(e);
    }
    e.reply_to = s(&rel["m.in_reply_to"]["event_id"]).map(String::from);
    if s(&rel["rel_type"]) == Some("m.thread") {
        e.thread_root = s(&rel["event_id"]).map(String::from);
    }
    set_content(&mut e, ty, content);
    if e.reply_to.is_some() {
        e.body = e.body.map(|b| strip_reply_fallback(&b));
    }
    Some(e)
}

/// What an edit makes of a message; the content itself, if it is none.
pub(crate) fn says_now(content: &Value) -> &Value {
    Some(&content["m.new_content"]).filter(|new| new.is_object()).unwrap_or(content)
}

/// What a message says: its kind, its text and its attachment. A bridge's line
/// about something it couldn't bring over is that thing.
fn set_content(e: &mut Event, ty: &str, content: &Value) {
    // Where a place is. One that was passed on has it one level down.
    let inner = &content["org.matrix.msc4553.forwarded"]["content"];
    let geo = [content, inner].iter().find_map(|c| s(&c["geo_uri"]).and_then(place::from_uri));
    if polls::read_into(e, content) {
        return;
    }
    if bridged::read_into(e, content) {
        e.geo = geo.filter(|_| e.kind == "location");
        return;
    }
    e.kind = kind_of(ty, s(&content["msgtype"]));
    let body = s(&content["body"]).unwrap_or("");
    e.body = Some(body.to_string());
    e.geo = geo.filter(|_| e.kind == "location");
    if e.kind == "text" {
        e.link = links::from_message(content);
    }
    if !matches!(e.kind.as_str(), "image" | "file" | "video" | "audio" | "sticker") {
        return;
    }
    e.media_url = s(&content["url"])
        .or(s(&content["file"]["url"]))
        .map(String::from);
    e.mimetype = s(&content["info"]["mimetype"]).map(String::from);
    e.info = bridged::info(content);
    // Since Matrix 1.10 `body` is the caption when `filename` is set.
    let name = s(&content["filename"]).unwrap_or(body);
    e.file_name = Some(name.to_string());
    if name == body {
        e.body = None;
    }
}

fn kind_of(ty: &str, msgtype: Option<&str>) -> String {
    if ty == "m.sticker" {
        return "sticker".into();
    }
    match msgtype.unwrap_or("") {
        "m.text" => "text",
        "m.notice" => "notice",
        "m.emote" => "emote",
        "m.image" => "image",
        "m.file" => "file",
        "m.video" => "video",
        "m.audio" => "audio",
        "m.location" => "location",
        _ => "other",
    }
    .into()
}

/// WhatsApp channels, status updates and Meta's bot: chats with nobody in
/// particular. The inbox is for messages from people and groups.
fn is_feed(channel: &str) -> bool {
    ["@newsletter", "@broadcast", "@bot"].iter().any(|end| channel.ends_with(end))
}

/// The rooms with a rule of their own that doesn't notify: that is how a
/// bridge says a chat is muted on the network.
fn muted_in(push_rules: &Value) -> Vec<&str> {
    let rules = push_rules["global"]["room"].as_array().into_iter().flatten();
    rules
        .filter(|r| r["enabled"] != false)
        .filter(|r| !r["actions"].as_array().is_some_and(|a| a.iter().any(|x| x == "notify")))
        .filter_map(|r| s(&r["rule_id"]))
        .collect()
}

/// What a chat takes as reactions, from `com.beeper.room_features`: how many
/// from one person, and the only ones allowed, if it isn't all.
fn reactions_in(features: &Value) -> (i64, Option<Vec<String>>) {
    // From -2 (refused) to 2; from 1 on they arrive.
    if features["reaction"].as_i64().unwrap_or(0) < 1 {
        return (0, None);
    }
    let only = features["allowed_reactions"].as_array();
    let only = only.map(|all| all.iter().filter_map(|r| s(r)).map(String::from).collect());
    // A network without a number has no limit.
    (features["reaction_count"].as_i64().filter(|n| *n > 0).unwrap_or(99), only)
}

/// Who runs a group, from who may do what in its room: the bridges give an admin 50 or more
/// and everyone else 0. Their own bot has more than anyone; whoever reads this leaves it out.
fn admins_in(levels: &Value) -> String {
    let users = levels["users"].as_object().into_iter().flatten();
    serde_json::json!(users.filter(|(_, level)| level.as_i64().is_some_and(|l| l >= 50)).map(|(user, _)| user).collect::<Vec<_>>()).to_string()
}

impl<'a> Indexer<'a> {
    /// Applies a state event (from `state` or the timeline).
    pub(crate) fn apply_state(&self, room: &str, ev: &Value) -> Result<()> {
        let (Some(ty), Some(key)) = (s(&ev["type"]), s(&ev["state_key"])) else {
            return Ok(());
        };
        let c = &ev["content"];
        match ty {
            "m.room.name" => self.store.set_room_field(room, "name", s(&c["name"]).filter(|n| !n.is_empty()))?,
            "m.room.topic" => self.store.set_room_field(room, "topic", s(&c["topic"]))?,
            "m.room.avatar" => self.store.set_room_field(room, "avatar", s(&c["url"]).filter(|u| !u.is_empty()))?,
            "m.room.create" => {
                if s(&c["type"]) == Some("m.space") {
                    self.store.set_room_flag(room, "is_space", 1)?;
                }
                if let Some(ts) = ev["origin_server_ts"].as_i64() {
                    self.store.set_room_flag(room, "created", ts)?;
                }
            }
            "m.room.member" => {
                let picture = s(&c["avatar_url"]).filter(|u| !u.is_empty());
                self.store
                    .set_member(room, key, s(&c["displayname"]), s(&c["membership"]), picture)?;
                if let Some(ts) = ev["origin_server_ts"].as_i64() {
                    self.store.set_since(room, key, ts, false)?;
                }
            }
            "m.bridge" | "uk.half-shot.bridge" => {
                let bot = s(&c["bridgebot"]);
                if let Some(id) = s(&c["protocol"]["id"]) {
                    // Without a network a room shows up nowhere.
                    let person_or_group = !is_feed(s(&c["channel"]["id"]).unwrap_or(""));
                    self.store.set_room_field(room, "network", person_or_group.then(|| crate::config::network(id, bot)))?;
                }
                self.store.set_room_field(room, "bridge_bot", bot)?;
                if let Some(chat) = s(&c["channel"]["id"]).filter(|id| !id.is_empty()) {
                    self.store.is_chat(room, chat, s(&c["channel"]["fi.mau.receiver"]))?;
                }
            }
            "m.room.power_levels" => self.store.set_room_field(room, "admins", Some(&admins_in(c)))?,
            "com.beeper.room_features" => {
                let (each, only) = reactions_in(c);
                self.store.set_reactions_allowed(room, each, only.as_deref())?;
                self.store.set_files_taken(room, files::taken_in(c).as_deref())?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Applies a timeline event. Returns false if it was already stored.
    fn apply_timeline(&self, room: &str, ev: &Value) -> Result<bool> {
        if ev.get("state_key").is_some() {
            self.apply_state(room, ev)?;
        }
        match s(&ev["type"]) {
            Some("m.reaction") => {
                let rel = &ev["content"]["m.relates_to"];
                if let (Some(id), Some(target), Some(key), Some(sender)) = (
                    s(&ev["event_id"]),
                    s(&rel["event_id"]),
                    s(&rel["key"]),
                    s(&ev["sender"]),
                ) && !ev["unsigned"]["redacted_because"].is_object()
                {
                    // An emoji of the network's own is an address; it has a name too.
                    let key = s(&ev["content"]["com.beeper.reaction.shortcode"]).filter(|_| key.starts_with("mxc://")).unwrap_or(key);
                    self.store.insert_reaction(&Reaction {
                        event_id: id.into(),
                        room_id: room.into(),
                        target: target.into(),
                        sender: sender.into(),
                        key: key.into(),
                        ts: ev["origin_server_ts"].as_i64().unwrap_or(0),
                    })?;
                }
                // Never "stored already": the app stores yours itself, and the
                // messages before it may still be missing.
                Ok(true)
            }
            // Never "stored already", as with reactions.
            Some(polls::VOTE | polls::END) => {
                if let Some(vote) = polls::vote_from(room, ev) {
                    self.store.insert_vote(&vote)?;
                }
                Ok(true)
            }
            Some("m.room.redaction") => {
                if let Some(target) = s(&ev["redacts"]).or(s(&ev["content"]["redacts"])) {
                    match s(&ev["event_id"]) {
                        Some(id) if s(&ev["sender"]) == Some(self.owner.as_str()) => self.store.take_back(target, id)?,
                        _ => self.store.remove_reaction(target)?,
                    }
                    self.store.end_vote(target)?;
                    self.store.redact(target)?;
                }
                Ok(true)
            }
            Some(marks::STATUS) => {
                self.apply_status(room, ev)?;
                Ok(true)
            }
            _ => match message_from(room, ev) {
                Some(e) => {
                    let new = self.store.insert_event(&e)?;
                    self.note_yours(room, ev)?;
                    if new && e.kind == "notice" {
                        let _ = self.store.reaction_failed(&e)? || self.store.vote_failed(&e)?;
                    }
                    Ok(new)
                }
                None => Ok(true),
            },
        }
    }

    /// Applies one `/sync` response. Returns the rooms we were invited to.
    pub fn apply_sync(&self, resp: &Value) -> Result<Vec<String>> {
        let tx = self.store.db.unchecked_transaction()?;
        let mut dms: HashSet<String> = HashSet::new();
        let mut have_direct = false;
        let mut push_rules = None;
        for ev in resp["account_data"]["events"].as_array().into_iter().flatten() {
            if s(&ev["type"]) == Some("m.push_rules") {
                push_rules = Some(&ev["content"]);
            }
            if s(&ev["type"]) == Some("m.direct") {
                have_direct = true;
                for rooms in ev["content"].as_object().into_iter().flat_map(|o| o.values()) {
                    for r in rooms.as_array().into_iter().flatten() {
                        if let Some(r) = r.as_str() {
                            dms.insert(r.to_string());
                        }
                    }
                }
            }
        }
        if have_direct {
            self.store.db.execute("UPDATE rooms SET is_dm = 0", [])?;
        }

        for (room, r) in resp["rooms"]["join"].as_object().into_iter().flatten() {
            let new = self.store.ensure_room(room, "join")?;
            let limited = r["timeline"]["limited"].as_bool().unwrap_or(false);
            // Newer servers send `state_after` instead of `state`.
            for key in ["state", "state_after"] {
                for ev in r[key]["events"].as_array().into_iter().flatten() {
                    self.apply_state(room, ev)?;
                    if let (true, Some("m.room.member"), Some(who), Some(ts)) = (limited && !new, s(&ev["type"]), s(&ev["state_key"]), ev["origin_server_ts"].as_i64()) {
                        self.store.set_since(room, who, ts, true)?;
                    }
                }
            }
            let timeline = r["timeline"]["events"].as_array().cloned().unwrap_or_default();
            let mut known_before = false;
            for (i, ev) in timeline.iter().enumerate() {
                let fresh = self.apply_timeline(room, ev)?;
                if i == 0 && !fresh {
                    known_before = true;
                }
            }
            self.apply_marks(room, r)?;
            // After all of it: which network the room is on may stand behind it.
            let state = ["state", "state_after"].into_iter().flat_map(|key| r[key]["events"].as_array().into_iter().flatten());
            for ev in state.chain(&timeline).filter(|ev| s(&ev["type"]) == Some(crate::locks::LOCKED_THERE)) {
                crate::locks::heard(self.store, &self.owner, room, ev)?;
            }
            if let Some(prev) = s(&r["timeline"]["prev_batch"]) {
                if new {
                    // Page back from here through the whole history later.
                    self.store.set_room_field(room, "history_token", Some(prev))?;
                    if !limited {
                        self.store.set_room_flag(room, "history_complete", 1)?;
                        self.store.set_room_field(room, "history_token", None)?;
                    }
                } else if limited && !known_before {
                    self.store.set_state(&format!("gap:{room}"), prev)?;
                }
            }
            if let Some(n) = r["unread_notifications"]["notification_count"].as_i64() {
                self.store.set_room_flag(room, "unread", n)?;
            }
        }
        for room in dms {
            self.store.set_room_flag(&room, "is_dm", 1)?;
        }
        if let Some(rules) = push_rules {
            self.store.set_muted_rooms(&muted_in(rules))?;
        }

        let mut invites = Vec::new();
        for (room, r) in resp["rooms"]["invite"].as_object().into_iter().flatten() {
            // Only accept invites from our own server: the bridges and their ghosts.
            let from_here = r["invite_state"]["events"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|ev| {
                    s(&ev["type"]) == Some("m.room.member")
                        && s(&ev["state_key"]) == Some(self.owner.as_str())
                        && s(&ev["sender"]).is_some_and(|x| x.ends_with(&server_of(&self.owner)))
                });
            if from_here {
                invites.push(room.clone());
            }
        }
        for (room, _) in resp["rooms"]["leave"].as_object().into_iter().flatten() {
            self.store.ensure_room(room, "leave")?;
        }
        if resp["rooms"]["join"].as_object().is_some_and(|all| !all.is_empty()) {
            self.store.still_one_chat()?;
        }
        if let Some(next) = s(&resp["next_batch"]) {
            self.store.set_state("next_batch", next)?;
            self.store.set_state(marks::HEARD, next)?;
        }
        tx.commit()?;
        Ok(invites)
    }

    /// Pages back from `token` until the start of the room or an event we
    /// already have. Returns the token to continue from, if any.
    pub fn page_back(&self, client: &Client, room: &str, token: &str, pages: u32) -> Result<Option<String>> {
        let mut token = token.to_string();
        for _ in 0..pages {
            let page = client.messages(room, &token, HISTORY_PAGE)?;
            let chunk = page["chunk"].as_array().cloned().unwrap_or_default();
            let tx = self.store.db.unchecked_transaction()?;
            let mut hit_known = false;
            // Old state, such as a name someone had back then, must not replace
            // what the sync said is current.
            // The server gives the newest first. Messages of the same millisecond
            // stand in the order they came in, so the oldest goes in first.
            for ev in chunk.iter().rev().filter(|ev| ev.get("state_key").is_none()) {
                if !self.apply_timeline(room, ev)? {
                    hit_known = true;
                }
            }
            tx.commit()?;
            match s(&page["end"]) {
                Some(end) if !chunk.is_empty() && !hit_known => token = end.to_string(),
                _ => return Ok(None),
            }
        }
        Ok(Some(token))
    }

    /// Continues history paging for rooms that aren't complete yet, up to
    /// `budget` pages in all. Returns true if there is more to do.
    pub fn backfill(&self, client: &Client, budget: u32) -> Result<bool> {
        // Gaps first: they are recent.
        let gaps: Vec<(String, String)> = {
            let mut st = self
                .store
                .db
                .prepare("SELECT substr(key, 5), value FROM state WHERE key LIKE 'gap:%'")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut left = budget;
        for (room, token) in gaps {
            let _ = self.page_back(client, &room, &token, 20)?;
            self.store.db.execute("DELETE FROM state WHERE key = ?1", [format!("gap:{room}")])?;
            left = left.saturating_sub(1);
        }
        let todo: Vec<(String, String)> = {
            let mut st = self.store.db.prepare(
                "SELECT room_id, history_token FROM rooms
                 WHERE history_complete = 0 AND history_token IS NOT NULL AND membership = 'join'
                 ORDER BY last_ts DESC",
            )?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        for (room, token) in &todo {
            if left == 0 {
                return Ok(true);
            }
            let next = self.page_back(client, room, token, 1)?;
            left -= 1;
            match next {
                Some(t) => self.store.set_room_field(room, "history_token", Some(&t))?,
                None => {
                    self.store.set_room_field(room, "history_token", None)?;
                    self.store.set_room_flag(room, "history_complete", 1)?;
                }
            }
        }
        Ok(false)
    }

    /// Everyone's picture, once: an index from before it kept them only hears
    /// of changes. All rooms together take about a second.
    pub fn fill_pictures(&self, client: &Client) -> Result<()> {
        if self.store.get_state("member_pictures")?.is_some() {
            return Ok(());
        }
        self.each_chat("the pictures", self.chats()?, |room| self.apply_joined_members(room, &client.joined_members(room)?))?;
        self.store.set_state("member_pictures", "1")
    }

    /// Asks the server about each chat. One it gives no answer for is left out,
    /// so that it can't hold up the others and every sync; without the server
    /// all of it is done again in the next round.
    fn each_chat(&self, what: &str, rooms: Vec<String>, ask: impl Fn(&str) -> Result<()>) -> Result<()> {
        for room in rooms {
            match ask(&room) {
                Err(e) if e.is::<Refused>() => eprintln!("{what} of {room} are missing: {e}"),
                done => done?,
            }
        }
        Ok(())
    }

    fn chats(&self) -> Result<Vec<String>> {
        let mut st = self
            .store
            .db
            .prepare("SELECT room_id FROM rooms WHERE membership = 'join' AND is_space = 0 AND network IS NOT NULL")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The rooms of all chats, also of those you have left.
    fn all_chats(&self) -> Result<Vec<String>> {
        let mut st = self.store.db.prepare("SELECT room_id FROM rooms WHERE is_space = 0 AND network IS NOT NULL")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Which chat of its network each room is, when it was made here, who runs it, and which
    /// reactions, files and voice messages it takes, once (`voice_taken` and `created_known` were
    /// that without some of it): after that only changes are sent. All rooms together take about
    /// a second.
    fn fill_features(&self, client: &Client) -> Result<()> {
        if self.store.get_state("admins_known")?.is_some() {
            return Ok(());
        }
        self.each_chat("the reactions, files and admins", self.all_chats()?, |room| {
            for ev in client.state(room)?.as_array().into_iter().flatten() {
                if matches!(s(&ev["type"]), Some("m.bridge" | "com.beeper.room_features" | "m.room.create" | "m.room.power_levels")) {
                    self.apply_state(room, ev)?;
                }
            }
            Ok(())
        })?;
        self.store.set_state("admins_known", "1")
    }

    /// Which chats are muted, once: after that only changes are sent.
    fn fill_mutes(&self, client: &Client) -> Result<()> {
        if self.store.get_state("network_mutes")?.is_some() {
            return Ok(());
        }
        let rules = client.push_rules()?;
        let tx = self.store.db.unchecked_transaction()?;
        self.store.set_muted_rooms(&muted_in(&rules))?;
        self.store.set_state("network_mutes", "1")?;
        tx.commit()?;
        Ok(())
    }

    fn apply_joined_members(&self, room: &str, resp: &Value) -> Result<()> {
        let tx = self.store.db.unchecked_transaction()?;
        for (user, m) in resp["joined"].as_object().into_iter().flatten() {
            let picture = s(&m["avatar_url"]).filter(|u| !u.is_empty());
            self.store.set_member(room, user, s(&m["display_name"]), Some("join"), picture)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// One round: sync (waiting up to `timeout_ms` for news), accept
    /// invites, page back a little history, read a few old messages again.
    pub fn round(&self, client: &Client, timeout_ms: u64) -> Result<bool> {
        self.store.after_a_gap(jiff::Timestamp::now().as_millisecond())?;
        let since = self.store.get_state("next_batch")?;
        let wait = if since.is_some() { timeout_ms } else { 0 };
        let resp = client.sync(since.as_deref(), wait, FILTER)?;
        let invites = self.apply_sync(&resp)?;
        if since.is_none() {
            self.has_all_marks()?;
        }
        for room in invites {
            if let Err(e) = client.join(&room) {
                eprintln!("could not join {room}: {e}");
            }
        }
        self.fill_pictures(client)?;
        self.fill_mutes(client)?;
        self.fill_features(client)?;
        let more = self.backfill(client, 10)?;
        self.store
            .set_state("synced_at", &jiff::Timestamp::now().as_second().to_string())?;
        Ok(self.catch_up(client) || more)
    }

    /// What isn't news: it goes on in the next round, and whatever goes wrong
    /// with it, new messages come in.
    fn catch_up(&self, client: &Client) -> bool {
        let old = self.renew_old(client, 5);
        // After that: a card that was read isn't renewed any more.
        let cards = if matches!(old, Ok(false)) { self.read_cards(client).map(|()| false) } else { Ok(false) };
        let read = self.fill_marks(client, 40);
        [("contacts", cards), ("old messages", old), ("read marks", read)].into_iter().any(|(what, done)| {
            done.unwrap_or_else(|e| {
                eprintln!("the {what} wait: {e:#}");
                false
            })
        })
    }
}

pub fn server_of(user: &str) -> String {
    user.split_once(':').map(|(_, s)| format!(":{s}")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        (dir, st)
    }

    fn msg(id: &str, sender: &str, ts: i64, body: &str) -> Value {
        json!({"type":"m.room.message","event_id":id,"sender":sender,"origin_server_ts":ts,
               "content":{"msgtype":"m.text","body":body}})
    }

    #[test]
    fn a_sync_fills_rooms_members_messages_edits_reactions() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:inbox.localhost".into() };
        let resp = json!({
            "next_batch": "s1",
            "account_data": {"events": [{"type":"m.direct","content":{"@g:inbox.localhost":["!dm:inbox.localhost"]}}]},
            "rooms": {"join": {"!dm:inbox.localhost": {
                "state": {"events": [
                    {"type":"m.bridge","state_key":"x","content":{"protocol":{"id":"linkedin"},"bridgebot":"@linkedinbot:inbox.localhost"}},
                    {"type":"m.room.member","state_key":"@linkedin_a:inbox.localhost","content":{"membership":"join","displayname":"Ada Example (LinkedIn)"}}
                ]},
                "timeline": {"limited": true, "prev_batch": "p0", "events": [
                    msg("$1","@linkedin_a:inbox.localhost",1000,"Hallo, hast du Zeit?"),
                    {"type":"m.room.message","event_id":"$2","sender":"@linkedin_a:inbox.localhost","origin_server_ts":2000,
                     "content":{"msgtype":"m.text","body":"* Hallo, hast du morgen Zeit?","m.new_content":{"msgtype":"m.text","body":"Hallo, hast du morgen Zeit?"},
                                "m.relates_to":{"rel_type":"m.replace","event_id":"$1"}}},
                    {"type":"m.reaction","event_id":"$3","sender":"@owner:inbox.localhost","origin_server_ts":3000,
                     "content":{"m.relates_to":{"rel_type":"m.annotation","event_id":"$1","key":"👍"}}}
                ]},
                "unread_notifications": {"notification_count": 2}
            }},
            "invite": {"!new:inbox.localhost": {"invite_state": {"events": [
                {"type":"m.room.member","state_key":"@owner:inbox.localhost","sender":"@linkedinbot:inbox.localhost","content":{"membership":"invite"}}
            ]}}, "!spam:evil.example": {"invite_state": {"events": [
                {"type":"m.room.member","state_key":"@owner:inbox.localhost","sender":"@x:evil.example","content":{"membership":"invite"}}
            ]}}}}
        });
        let invites = ix.apply_sync(&resp).unwrap();
        assert_eq!(invites, vec!["!new:inbox.localhost".to_string()]);
        let (network, is_dm, unread, token): (String, i64, i64, String) = st.db.query_row(
            "SELECT network, is_dm, unread, history_token FROM rooms WHERE room_id='!dm:inbox.localhost'",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
        assert_eq!((network.as_str(), is_dm, unread, token.as_str()), ("linkedin", 1, 2, "p0"));
        let n: i64 = st.db.query_row("SELECT count(*) FROM events WHERE replaces IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let hits: i64 = st.db.query_row("SELECT count(*) FROM events_fts WHERE events_fts MATCH 'morgen'", [], |r| r.get(0)).unwrap();
        assert_eq!(hits, 1, "the edit's text is searchable");
        assert_eq!(st.get_state("next_batch").unwrap().as_deref(), Some("s1"));
    }

    /// Slack's bridge calls itself `slackgo` there. All that goes by the network's name
    /// goes wrong then: agents would see what is kept from them.
    #[test]
    fn a_chat_is_on_the_network_of_its_bridge() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        for (room, called, bot) in [("!a:x", "slackgo", "@slackbot:x"), ("!b:x", "new-name", "@facebookbot:x"), ("!c:x", "gmail", "@gmailbot:x")] {
            let bridge = json!({"type":"m.bridge","state_key":"b","content":{"protocol":{"id":called},"bridgebot":bot}});
            ix.apply_sync(&json!({"next_batch":"s","rooms":{"join":{room:{"state":{"events":[bridge]},"timeline":{"events":[msg(&format!("${room}"), "@a:x", 1000, "Hello")]}}}}})).unwrap();
        }
        let blocked = crate::config::AgentAccess { networks: vec!["facebook".into()], chats: vec![] };
        let agents = crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked, pictures: false };
        let seen = agents.list_chats(&crate::query::ChatFilter { limit: 9, ..Default::default() }).unwrap();
        let mut seen: Vec<_> = seen.as_array().unwrap().iter().map(|c| ["chat_id", "network", "workspace"].map(|k| c[k].as_str().unwrap())).collect();
        seen.sort();
        assert_eq!(seen, [["!a:x", "slack", "work"], ["!c:x", "gmail", "private"]]);
    }

    /// The window shows what you send before it is here, and has to know it then.
    #[test]
    fn a_message_keeps_the_number_it_was_sent_with() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        let mut mine = msg("$1", "@owner:x", 1000, "Hi");
        mine["unsigned"] = json!({ "age": 5, "transaction_id": "1767-0.5-0" });
        st.ensure_room("!r:x", "join").unwrap();
        for ev in [mine, msg("$2", "@a:x", 2000, "Hello")] {
            ix.apply_timeline("!r:x", &ev).unwrap();
        }
        let numbers = |window: bool| {
            let r = crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: window };
            let chat = r.read_chat("!r:x", 10, None, None, None).unwrap();
            chat["messages"].as_array().unwrap().iter().map(|m| m["txn"].as_str().map(String::from)).collect::<Vec<_>>()
        };
        assert_eq!(numbers(true), [Some("1767-0.5-0".into()), None]);
        assert_eq!(numbers(false), [None, None], "agents don't need it");
    }

    #[test]
    fn a_bridge_s_line_is_the_thing_it_is_about() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        st.ensure_room("!r:x", "join").unwrap();
        let send = |id: &str, ts: i64, content: Value| {
            ix.apply_timeline("!r:x", &json!({"type":"m.room.message","event_id":id,"sender":"@a:x","origin_server_ts":ts,"content":content})).unwrap()
        };
        let edit = |of: &str, new: Value| json!({"msgtype":"m.text","body":"* ","m.new_content":new,"m.relates_to":{"rel_type":"m.replace","event_id":of}});
        let is = |id: &str| -> Vec<Option<String>> {
            let sql = "SELECT kind, body, media_url, missing, info, replaces FROM events WHERE event_id = ?1";
            st.db.query_row(sql, [id], |r| (0..6).map(|i| r.get(i)).collect()).unwrap()
        };
        let some = |all: [&str; 6]| all.map(|s| Some(s.to_string()).filter(|s| !s.is_empty())).to_vec();
        let old = json!({"msgtype":"m.notice","body":"Old photo. Media will be requested from your phone automatically soon.\n\nAt the lake"});
        let photo = json!({"msgtype":"m.image","body":"","filename":"a.jpg","url":"mxc://x/a","info":{"mimetype":"image/jpeg","size":9,"w":4,"h":3}});
        send("$photo", 1000, old.clone());
        assert_eq!(is("$photo"), some(["image", "At the lake", "", "phone", "", ""]));
        // The phone sent it after all.
        send("$photo2", 2000, edit("$photo", photo.clone()));
        assert_eq!(is("$photo"), some(["image", "At the lake", "mxc://x/a", "", r#"{"h":3,"size":9,"w":4}"#, ""]));
        // A film, and the same in another format right after it: an empty
        // video message, tied to the first one as WhatsApp does it for HEVC.
        let film = json!({"msgtype":"m.video","body":"v.mp4","url":"mxc://x/v","info":{"mimetype":"video/mp4","duration":4000}});
        let again = json!({"msgtype":"m.notice","body":"Unknown message type, please view it on the WhatsApp app","fi.mau.whatsapp.unsupported_message_data": "2gUXChVKAjoAmgIOUgwIExIIGgYzRUIwQUE="});
        send("$film", 3000, film);
        send("$again", 4000, again);
        assert_eq!(is("$film")[..4], some(["video", "", "mxc://x/v", "", "", ""])[..4]);
        assert_eq!(is("$again")[5].as_deref(), Some("$film"), "it stands under the first one");
        // What people write stays what it is, and so does what was deleted.
        send("$said", 5000, json!({"msgtype":"m.text","body":"Old photo. I like it."}));
        assert_eq!(is("$said"), some(["text", "Old photo. I like it.", "", "", "", ""]));
        ix.apply_timeline("!r:x", &json!({"type":"m.room.message","event_id":"$gone","sender":"@a:x","origin_server_ts":6000,"content":old,
            "unsigned":{"redacted_because":{}}})).unwrap();
        assert_eq!(is("$gone"), some(["other", "", "", "", "", ""]));
    }

    /// A WhatsApp chat with one message, `$m`, and what happens to its reactions.
    struct Chat<'a>(Indexer<'a>);
    impl Chat<'_> {
        fn new(store: &Store) -> Chat<'_> {
            let ix = Indexer { store, owner: "@owner:x".into() };
            store.ensure_room("!r:x", "join").unwrap();
            for (ty, content) in [
                ("m.bridge", json!({"protocol":{"id":"whatsapp"},"bridgebot":"@bot:x"})),
                ("com.beeper.room_features", json!({"reaction":2,"reaction_count":1})),
            ] {
                ix.apply_state("!r:x", &json!({"type":ty,"state_key":"b","content":content})).unwrap();
            }
            ix.apply_timeline("!r:x", &msg("$m", "@a:x", 1, "Dinner on Friday?")).unwrap();
            Chat(ix)
        }
        fn react(&self, id: &str, sender: &str, key: &str) -> bool {
            self.0.apply_timeline("!r:x", &json!({"type":"m.reaction","event_id":id,"sender":sender,"origin_server_ts":2,
                "content":{"m.relates_to":{"rel_type":"m.annotation","event_id":"$m","key":key}}})).unwrap()
        }
        fn redact(&self, id: &str, sender: &str, target: &str) {
            self.0.apply_timeline("!r:x", &json!({"type":"m.room.redaction","event_id":id,"sender":sender,"redacts":target,"content":{"redacts":target}})).unwrap();
        }
        fn notice(&self, id: &str, sender: &str, about: &str, body: &str) {
            self.0.apply_timeline("!r:x", &json!({"type":"m.room.message","event_id":id,"sender":sender,"origin_server_ts":3,
                "content":{"msgtype":"m.notice","body":body,"m.relates_to":{"m.in_reply_to":{"event_id":about}}}})).unwrap();
        }
        /// "me 👍, @a:x 🎉", and what the chat says about ones that failed.
        fn shown(&self) -> (String, Vec<(String, String)>) {
            let r = crate::query::Reader { store: self.0.store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
            let all = r.read_chat("!r:x", 50, None, None, None).unwrap();
            let text = |v: &Value| v.as_str().unwrap_or("").to_string();
            let messages = all["messages"].as_array().unwrap();
            let m = messages.iter().find(|m| m["id"] == "$m").unwrap();
            let given = m["reactions"].as_array().into_iter().flatten().map(|r| format!("{} {}", text(&r["from"]), text(&r["emoji"])));
            let said = messages.iter().filter(|m| m["kind"] == "notice").map(|n| (text(&n["reply_to"]["id"]), text(&n["text"])));
            (given.collect::<Vec<_>>().join(", "), said.collect())
        }
    }

    #[test]
    fn a_reaction_changed_or_taken_back_leaves_nothing_behind() {
        let (_d, st) = store();
        let c = Chat::new(&st);
        assert!(c.react("$r1", "@owner:x", "👍"));
        assert!(c.react("$r1", "@owner:x", "👍"), "a known reaction says nothing about the messages before it");
        c.react("$a1", "@a:x", "🎉");
        assert_eq!(c.shown().0, "me 👍, @a:x 🎉");
        // Changed here: the new one first, then the bridge takes the old one away.
        c.react("$r2", "@owner:x", "❤️");
        assert_eq!(c.shown().0, "@a:x 🎉, me ❤️");
        c.redact("$x1", "@bot:x", "$r1");
        assert_eq!(c.shown().0, "@a:x 🎉, me ❤️");
        // Changed on the phone: the old one goes first.
        c.redact("$x2", "@owner:x", "$r2");
        c.react("$r3", "@owner:x", "😂");
        assert_eq!(c.shown().0, "@a:x 🎉, me 😂");
        // Taken back, by the other person and by the user.
        c.redact("$x3", "@a:x", "$a1");
        c.redact("$x4", "@owner:x", "$r3");
        assert_eq!(c.shown(), (String::new(), vec![]));
        // The app writes its own ones too, and may be later than the sync.
        c.react("$r3", "@owner:x", "😂");
        st.take_back("$r3", "$x4").unwrap();
        assert_eq!(c.shown().0, "");
        // In history a reaction that was taken back is empty.
        c.0.apply_timeline("!r:x", &json!({"type":"m.reaction","event_id":"$old","sender":"@a:x","content":{}})).unwrap();
        assert_eq!(c.shown().0, "");
    }

    #[test]
    fn a_reaction_that_did_not_arrive_goes_and_says_so() {
        let (_d, st) = store();
        let c = Chat::new(&st);
        c.react("$r1", "@owner:x", "👍");
        c.react("$r2", "@owner:x", "❤️");
        // Only the bridge may say this.
        c.notice("$n0", "@a:x", "$r2", "⚠️ Your reaction was not bridged: made up");
        assert_eq!(c.shown().0, "me ❤️");
        c.notice("$n1", "@bot:x", "$r2", "⚠️ Your reaction was not bridged: not connected to WhatsApp");
        let (given, said) = c.shown();
        assert_eq!(given, "me 👍", "the network still has the old one");
        assert_eq!(said[1], ("$m".to_string(), "⚠️ Your ❤️ didn’t arrive: not connected to WhatsApp".to_string()));
        // The app's own note of it comes late.
        c.react("$r2", "@owner:x", "❤️");
        assert_eq!(c.shown().0, "me 👍");

        // Not taken back: it is still there. The next try counts.
        c.redact("$x1", "@owner:x", "$r1");
        assert_eq!(c.shown().0, "");
        c.notice("$n2", "@bot:x", "$x1", "⚠️ Your redaction may not have been bridged: no response from WhatsApp");
        st.take_back("$r1", "$x1").unwrap();
        let (given, said) = c.shown();
        assert_eq!(given, "me 👍");
        assert_eq!(said[2], ("$m".to_string(), "⚠️ Your 👍 may not have been taken back: no response from WhatsApp".to_string()));
        c.redact("$x2", "@owner:x", "$r1");
        assert_eq!(c.shown().0, "");

        // About a message, a notice stays as it is.
        c.notice("$n3", "@bot:x", "$m", "⚠️ Your message was not bridged: timed out");
        assert_eq!(c.shown().1[3], ("$m".to_string(), "⚠️ Your message was not bridged: timed out".to_string()));
    }

    #[test]
    fn a_failed_reaction_read_from_history_backwards() {
        let (_d, st) = store();
        let c = Chat::new(&st);
        c.notice("$n1", "@bot:x", "$r1", "⚠️ Your reaction was not bridged: timed out");
        c.react("$r1", "@owner:x", "👍");
        assert_eq!(c.shown(), (String::new(), vec![("$m".into(), "⚠️ Your 👍 didn’t arrive: timed out".into())]));
    }

    /// A message the network refused, and then it is deleted: nothing is left to say.
    #[test]
    fn what_the_bridge_says_about_a_message_goes_with_it() {
        for backwards in [false, true] {
            let (_d, st) = store();
            let c = Chat::new(&st);
            let says = |sql: &str| -> String { st.db.query_row(sql, [], |r| r.get(0)).unwrap() };
            let mut steps: Vec<Box<dyn Fn() + '_>> = vec![
                Box::new(|| assert!(c.0.apply_timeline("!r:x", &msg("$mine", "@owner:x", 2, "Seven is fine")).unwrap())),
                Box::new(|| c.notice("$n1", "@bot:x", "$mine", "⚠️ Your message was not bridged: it is too long")),
                Box::new(|| c.notice("$n2", "@a:x", "$mine", "⚠️ Your message made me laugh")),
                Box::new(|| c.notice("$n3", "@bot:x", "$m", "⚠️ Your 👍 didn’t arrive: timed out")),
                Box::new(|| c.notice("$n5", "@bot:x", "$mine", "Seen by Ada")),
            ];
            if backwards {
                steps.reverse();
            }
            steps.iter().for_each(|step| step());
            let r = crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
            let found = |word: &str| r.search(word, &Default::default()).unwrap().as_array().unwrap().len();
            let failed = || r.reactions_since("!r:x", 0, 0).unwrap()["failed"].as_array().unwrap().iter().map(|f| f["id"].clone()).collect::<Vec<_>>();
            let about_mine = || c.shown().1.into_iter().filter(|(about, _)| about == "$mine").map(|(_, text)| text).collect::<Vec<_>>();
            assert_eq!(about_mine().iter().filter(|text| text.ends_with("it is too long")).count(), 1, "the reason stands there once");
            assert_eq!((found("bridged"), failed().len()), (1, 2));

            c.redact("$x1", "@owner:x", "$mine");
            let mut stay = about_mine();
            stay.sort();
            assert_eq!(stay, ["Seen by Ada", "⚠️ Your message made me laugh"], "what people say stays, and what a bridge says otherwise");
            assert_eq!((found("bridged"), failed()), (0, vec![json!("$n3")]));
            assert!(st.refusal("$mine").unwrap().is_some(), "its program hears of it all the same");
            // Another one's: theirs is gone, and that yours didn't arrive stays.
            c.redact("$x2", "@a:x", "$m");
            assert!(failed().contains(&json!("$n3")));
            // That it wasn't deleted for the others is no less true for it.
            c.notice("$n4", "@bot:x", "$x1", "⚠️ Your redaction was not bridged: it is too old");
            assert!(c.shown().1.contains(&("$x1".into(), "⚠️ Your redaction was not bridged: it is too old".into())));
            assert_eq!(says("SELECT body FROM events WHERE event_id = '$n1'"), "⚠️ Your message was not bridged: it is too long");
        }
    }

    /// The list of chats shows the last line, and “Older messages” is there only for some.
    /// Nobody else ever had a message that was refused, so it says no “Message deleted”.
    #[test]
    fn a_line_that_went_with_its_message_is_no_last_and_no_older_one() {
        let (_d, st) = store();
        let c = Chat::new(&st);
        c.0.apply_timeline("!r:x", &msg("$mine", "@owner:x", 2, "Seven is fine")).unwrap();
        c.notice("$n1", "@bot:x", "$mine", "⚠️ Your message was not bridged: it is too long");
        let r = crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let last = || r.list_chats(&Default::default()).unwrap()[0]["last_message"].clone();
        assert_eq!(last()["text"], "⚠️ Your message was not bridged: it is too long");
        let before = r.read_chat("!r:x", 1, None, None, None).unwrap();
        assert_eq!(before["more_before"], true);
        c.redact("$x1", "@owner:x", "$mine");
        assert_eq!((&last()["deleted"], last()["text"] == "Seven is fine"), (&Value::Null, false));
        // One that may have arrived was there for others too.
        c.0.apply_timeline("!r:x", &msg("$late", "@owner:x", 3, "Eight then")).unwrap();
        c.notice("$n2", "@bot:x", "$late", "⚠️ Your message may not have been bridged: no answer");
        c.redact("$x2", "@owner:x", "$late");
        assert_eq!((&last()["deleted"], &last()["text"]), (&json!(true), &Value::Null));
        // Only the line is older than what follows, and it isn't there any more.
        st.db.execute("DELETE FROM events WHERE event_id = '$m'", []).unwrap();
        st.db.execute("UPDATE events SET ts = 9 WHERE event_id = '$mine'", []).unwrap();
        assert_eq!(r.read_chat("!r:x", 1, None, None, None).unwrap()["more_before"], false);
    }

    /// What was missing in an index from before is asked for once, and one chat
    /// the server refuses to talk about doesn't stop that.
    #[test]
    fn a_chat_without_an_answer_holds_nothing_up() {
        use std::io::{BufRead, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", l.local_addr().unwrap()), "token");
        std::thread::spawn(move || {
            for conn in l.incoming() {
                let mut conn = std::io::BufReader::new(conn.unwrap());
                let (mut line, mut path) = (String::new(), None);
                while line != "\r\n" {
                    line.clear();
                    conn.read_line(&mut line).unwrap();
                    path.get_or_insert(line.clone());
                }
                let path = path.unwrap();
                let (code, body) = if path.contains("%21a%3Ax") {
                    ("403 Forbidden", r#"{"errcode":"M_FORBIDDEN"}"#)
                } else if path.contains("joined_members") {
                    ("200 OK", r#"{"joined":{"@b:x":{"display_name":"Ada","avatar_url":"mxc://x/1"}}}"#)
                } else {
                    ("200 OK", r#"[{"type":"com.beeper.room_features","state_key":"y","content":{"reaction":2,"reaction_count":1,"file":{"m.file":{"mime_types":{"*/*":2}}}}},
                        {"type":"m.room.create","state_key":"","origin_server_ts":500,"content":{}},
                        {"type":"m.room.power_levels","state_key":"","content":{"users":{"@bot:x":9001,"@b:x":75,"@c:x":50,"@d:x":0},"events_default":50}}]"#)
                };
                write!(conn.get_mut(), "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let (_d, st) = store();
        for room in ["!a:x", "!b:x"] {
            st.ensure_room(room, "join").unwrap();
        }
        st.db.execute("UPDATE rooms SET network = 'signal'", []).unwrap();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };

        let gone = Client::new("http://127.0.0.1:1", "token");
        assert!(ix.fill_features(&gone).is_err() && ix.fill_pictures(&gone).is_err());
        assert_eq!((st.get_state("admins_known").unwrap(), st.get_state("member_pictures").unwrap()), (None, None), "again in the next round");

        ix.fill_features(&client).unwrap();
        ix.fill_pictures(&client).unwrap();
        assert_eq!((st.reactions_allowed("!a:x").unwrap().each, st.reactions_allowed("!b:x").unwrap().each), (0, 1));
        assert_eq!((st.files_taken("!a:x").unwrap(), st.files_taken("!b:x").unwrap().is_some()), (None, true));
        let made: Option<i64> = st.db.query_row("SELECT created FROM rooms WHERE room_id = '!b:x'", [], |r| r.get(0)).unwrap();
        assert_eq!(made, Some(500));
        assert_eq!(st.admins("!b:x").unwrap(), ["@bot:x", "@b:x", "@c:x"].map(String::from).into(), "who runs it");
        let faces: i64 = st.db.query_row("SELECT count(*) FROM members WHERE room_id = '!b:x' AND avatar IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(faces, 1);
        assert!(st.get_state("admins_known").unwrap().is_some() && st.get_state("member_pictures").unwrap().is_some());
    }

    /// The server tells a chat's history backwards; pictures sent together,
    /// with one time, still stand in the order they were sent.
    #[test]
    fn pictures_sent_together_keep_their_order_from_history() {
        use std::io::{BufRead, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", l.local_addr().unwrap()), "token");
        std::thread::spawn(move || {
            let mut conn = std::io::BufReader::new(l.accept().unwrap().0);
            let mut line = String::new();
            while line != "\r\n" {
                line.clear();
                conn.read_line(&mut line).unwrap();
            }
            let picture = |id: &str| json!({"type":"m.room.message","event_id":id,"sender":"@a:x","origin_server_ts":5123,
                "content":{"msgtype":"m.image","body":"a.jpg","filename":"a.jpg","url":"mxc://x/1","info":{"mimetype":"image/jpeg"}}});
            let body = json!({"chunk": [picture("$b"), picture("$c"), picture("$a")]}).to_string();
            write!(conn.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        });
        let (_d, st) = store();
        st.ensure_room("!r:x", "join").unwrap();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        assert_eq!(ix.page_back(&client, "!r:x", "end", 1).unwrap(), None);
        let r = crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let all = r.read_chat("!r:x", 50, None, None, None).unwrap();
        let ids: Vec<&str> = all["messages"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["$a", "$c", "$b"]);
    }

    #[test]
    fn which_reactions_a_chat_takes() {
        let all = |f: Value| reactions_in(&f);
        assert_eq!(all(json!({"reaction":2,"reaction_count":1})), (1, None));
        assert_eq!(all(json!({"reaction":2})), (99, None));
        assert_eq!(all(json!({"reaction":1,"reaction_count":1,"allowed_reactions":["👍","❤"]})), (1, Some(vec!["👍".into(), "❤".into()])));
        for no in [json!({}), json!({"reaction":-2,"reaction_count":1}), json!({"reaction":"2"})] {
            assert_eq!(all(no), (0, None));
        }
        let (_d, st) = store();
        let c = Chat::new(&st);
        assert_eq!(st.reactions_allowed("!r:x").unwrap().each, 1);
        assert_eq!(st.reactions_allowed("!unknown:x").unwrap().each, 0);
        c.0.apply_state("!r:x", &json!({"type":"com.beeper.room_features","state_key":"b","content":{}})).unwrap();
        assert_eq!(st.reactions_allowed("!r:x").unwrap().each, 0, "it can be taken away again");
        assert_eq!(st.files_taken("!r:x").unwrap(), None);
        // An emoji of the network's own: its name, not its address.
        c.0.apply_timeline("!r:x", &json!({"type":"m.reaction","event_id":"$s","sender":"@a:x","content":{
            "com.beeper.reaction.shortcode":":party-parrot:","m.relates_to":{"rel_type":"m.annotation","event_id":"$m","key":"mxc://x/1"}}})).unwrap();
        assert_eq!(c.shown().0, "@a:x :party-parrot:");
    }

    #[test]
    fn pictures_of_people_come_and_go() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        let picture = || st.db.query_row("SELECT avatar FROM members WHERE user_id = '@a:x'", [], |r| r.get::<_, Option<String>>(0)).unwrap();
        let state = |membership: &str, url: Value| {
            json!({"type":"m.room.member","state_key":"@a:x","content":{"membership":membership,"displayname":"Ada","avatar_url":url}})
        };
        ix.apply_state("!r:x", &state("join", json!("mxc://x/1"))).unwrap();
        assert_eq!(picture().as_deref(), Some("mxc://x/1"));
        ix.apply_state("!r:x", &state("leave", Value::Null)).unwrap();
        assert_eq!(picture().as_deref(), Some("mxc://x/1"), "old messages keep the face");
        ix.apply_state("!r:x", &state("join", json!(""))).unwrap();
        assert_eq!(picture(), None, "a picture taken down is gone here too");
        ix.apply_joined_members("!r:x", &json!({"joined":{"@a:x":{"display_name":"Ada","avatar_url":"mxc://x/2"}}})).unwrap();
        assert_eq!(picture().as_deref(), Some("mxc://x/2"));
    }

    #[test]
    fn chats_muted_on_the_network_are_known() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        for room in ["!a:x", "!b:x", "!c:x"] {
            st.ensure_room(room, "join").unwrap();
        }
        let muted = || {
            let mut q = st.db.prepare("SELECT room_id FROM rooms WHERE muted ORDER BY room_id").unwrap();
            let rows = q.query_map([], |r| r.get::<_, String>(0)).unwrap();
            rows.collect::<Result<Vec<_>, _>>().unwrap()
        };
        let rule = |id: &str, actions: Value| json!({"rule_id": id, "enabled": true, "actions": actions});
        let sync = |rules: Value| {
            ix.apply_sync(&json!({"account_data":{"events":[{"type":"m.push_rules","content":{"global":{"room":rules}}}]}})).unwrap();
        };
        sync(json!([rule("!a:x", json!(["dont_notify"])), rule("!b:x", json!([])), rule("!c:x", json!(["notify"]))]));
        assert_eq!(muted(), ["!a:x", "!b:x"]);
        ix.apply_sync(&json!({})).unwrap();
        assert_eq!(muted().len(), 2, "a sync without rules changes nothing");
        sync(json!([rule("!b:x", json!([]))]));
        assert_eq!(muted(), ["!b:x"]);
    }

    #[test]
    fn whatsapp_channels_stay_out() {
        for id in ["120363000000000000@newsletter", "status@broadcast", "1000000000000@bot"] {
            assert!(is_feed(id), "{id}");
        }
        for id in ["120363000000000000@g.us", "100000000000@lid", "10000000000@s.whatsapp.net", ""] {
            assert!(!is_feed(id), "{id}");
        }
    }

    #[test]
    fn media_keeps_caption_and_file_name_apart() {
        let ev = json!({"type":"m.room.message","event_id":"$m","sender":"@a:x","origin_server_ts":1,
            "content":{"msgtype":"m.file","body":"Bescheid.pdf","filename":"Bescheid.pdf","url":"mxc://x/y","info":{"mimetype":"application/pdf"}}});
        let e = message_from("!r:x", &ev).unwrap();
        assert_eq!((e.kind.as_str(), e.body, e.file_name.as_deref()), ("file", None, Some("Bescheid.pdf")));
        let ev = json!({"type":"m.room.message","event_id":"$n","sender":"@a:x","origin_server_ts":1,
            "content":{"msgtype":"m.image","body":"look at this","filename":"a.jpg","url":"mxc://x/z"}});
        let e = message_from("!r:x", &ev).unwrap();
        assert_eq!(e.body.as_deref(), Some("look at this"));
    }

    #[test]
    fn a_place_is_where_it_was_last_and_gone_when_it_is_deleted() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        let sent = |id: &str, ts: i64, content: Value| ix.apply_timeline("!a:x", &json!({ "type": "m.room.message", "event_id": id, "sender": "@mia:x", "origin_server_ts": ts, "content": content })).unwrap();
        let r = crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let place = |n: usize| r.read_chat("!a:x", 9, None, None, None).unwrap()["messages"][n]["place"].clone();
        st.ensure_room("!a:x", "join").unwrap();
        // The link leads to the café's own page: only `geo_uri` says where it is.
        sent("$cafe", 1, json!({ "msgtype": "m.location", "body": "Location: Lake Café\n1 Shore Road\nhttps://example.org/cafe", "geo_uri": "geo:48.1,11.5" }));
        assert_eq!(place(0), json!({ "at": [48.1, 11.5], "name": "Lake Café", "address": "1 Shore Road" }));
        sent("$on", 2, json!({ "msgtype": "m.location", "body": "", "org.matrix.msc4553.forwarded": { "content": { "body": "Location: Pier", "geo_uri": "geo:48.2,11.6" } } }));
        assert_eq!(place(1)["at"], json!([48.2, 11.6]));
        // Someone who moves: the same message again and again.
        let live = |at: &str| json!({ "msgtype": "m.location", "body": "Live Location", "geo_uri": format!("geo:{at}") });
        sent("$live", 3, live("48.3,11.7"));
        for (id, ts, at) in [("$m2", 5, "48.5,11.9"), ("$m1", 4, "48.4,11.8")] {
            sent(id, ts, json!({ "msgtype": "m.location", "body": "* ", "m.new_content": live(at), "m.relates_to": { "rel_type": "m.replace", "event_id": "$live" } }));
        }
        assert_eq!((&place(2)["at"], &place(2)["live"], &place(2)["name"]), (&json!([48.5, 11.9]), &json!(true), &Value::Null));
        assert!(place(2)["moved"].is_string() && place(0)["moved"].is_null());
        st.redact("$live").unwrap();
        assert_eq!(place(2), Value::Null);
        let left: i64 = st.db.query_row("SELECT count(*) FROM events WHERE geo IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 2, "nor in any of its moves");
        sent("$m3", 6, json!({ "msgtype": "m.location", "body": "* ", "m.new_content": live("48.6,12.0"), "m.relates_to": { "rel_type": "m.replace", "event_id": "$live" } }));
        let left: i64 = st.db.query_row("SELECT count(*) FROM events WHERE geo IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 2, "nor in one that only comes then");
    }

    #[test]
    fn a_place_that_came_late_was_not_moved() {
        let first = json!({ "msgtype": "m.notice", "body": "Decrypting message from WhatsApp failed, waiting for sender to re-send... (See https://example.org)" });
        let then = |at: &str| json!({ "msgtype": "m.location", "body": "* ", "m.new_content": { "msgtype": "m.location", "body": "Live location: 1", "geo_uri": format!("geo:{at}") }, "m.relates_to": { "rel_type": "m.replace", "event_id": "$late" } });
        // History brings the newest first.
        for order in [[0, 1, 2], [2, 1, 0]] {
            let (_d, st) = store();
            let ix = Indexer { store: &st, owner: "@owner:x".into() };
            st.ensure_room("!a:x", "join").unwrap();
            let place = || crate::query::Reader { store: &st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false }.read_chat("!a:x", 9, None, None, None).unwrap()["messages"][0]["place"].clone();
            let all = [("$late", 1, first.clone()), ("$came", 2, then("48.1,11.5")), ("$on", 3, then("48.2,11.6"))];
            for (n, i) in order.into_iter().enumerate() {
                let (id, ts, content) = &all[i];
                ix.apply_timeline("!a:x", &json!({ "type": "m.room.message", "event_id": id, "sender": "@mia:x", "origin_server_ts": ts, "content": content })).unwrap();
                if order[0] == 0 && n == 1 {
                    assert_eq!(place(), json!({ "at": [48.1, 11.5], "live": true }));
                }
            }
            assert_eq!((&place()["at"], place()["moved"].is_string()), (&json!([48.2, 11.6]), true), "then someone went on");
        }
    }

    #[test]
    fn reply_fallbacks_are_stripped() {
        assert_eq!(strip_reply_fallback("> <@a:x> hi\n> there\n\nanswer"), "answer");
        assert_eq!(strip_reply_fallback("> not a fallback"), "> not a fallback");
    }
}
