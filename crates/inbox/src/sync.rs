//! The indexer: reads the owner's rooms from the Matrix server into the store.

use anyhow::Result;
use serde_json::Value;
use std::collections::HashSet;

use crate::matrix::Client;
use crate::store::{Event, Store};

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
        let new = &content["m.new_content"];
        set_content(&mut e, ty, if new.is_object() { new } else { content });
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

/// What a message says: its kind, its text and its attachment.
fn set_content(e: &mut Event, ty: &str, content: &Value) {
    e.kind = kind_of(ty, s(&content["msgtype"]));
    let body = s(&content["body"]).unwrap_or("");
    e.body = Some(body.to_string());
    if !matches!(e.kind.as_str(), "image" | "file" | "video" | "audio" | "sticker") {
        return;
    }
    e.media_url = s(&content["url"])
        .or(s(&content["file"]["url"]))
        .map(String::from);
    e.mimetype = s(&content["info"]["mimetype"]).map(String::from);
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

impl<'a> Indexer<'a> {
    /// Applies a state event (from `state` or the timeline).
    fn apply_state(&self, room: &str, ev: &Value) -> Result<()> {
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
            }
            "m.room.member" => {
                let picture = s(&c["avatar_url"]).filter(|u| !u.is_empty());
                self.store
                    .set_member(room, key, s(&c["displayname"]), s(&c["membership"]), picture)?;
            }
            "m.bridge" | "uk.half-shot.bridge" => {
                if let Some(id) = s(&c["protocol"]["id"]) {
                    // Without a network a room shows up nowhere.
                    let person_or_group = !is_feed(s(&c["channel"]["id"]).unwrap_or(""));
                    self.store.set_room_field(room, "network", person_or_group.then_some(id))?;
                }
                self.store.set_room_field(room, "bridge_bot", s(&c["bridgebot"]))?;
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
                ) {
                    if ev["unsigned"]["redacted_because"].is_object() {
                        return Ok(true);
                    }
                    let ts = ev["origin_server_ts"].as_i64().unwrap_or(0);
                    return self.store.insert_reaction(id, room, target, sender, key, ts);
                }
                Ok(true)
            }
            Some("m.room.redaction") => {
                if let Some(target) = s(&ev["redacts"]).or(s(&ev["content"]["redacts"])) {
                    self.store.redact(target)?;
                }
                Ok(true)
            }
            _ => match message_from(room, ev) {
                Some(e) => {
                    let new = self.store.insert_event(&e)?;
                    // Only the user's own app may say what was said.
                    let said = s(&ev["content"][crate::voice::SAID]).filter(|_| new && e.sender == self.owner && e.kind == "audio");
                    if let Some(text) = said {
                        self.store.set_said(&e.event_id, text, jiff::Timestamp::now().as_second())?;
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
            // Newer servers send `state_after` instead of `state`.
            for key in ["state", "state_after"] {
                for ev in r[key]["events"].as_array().into_iter().flatten() {
                    self.apply_state(room, ev)?;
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
            let limited = r["timeline"]["limited"].as_bool().unwrap_or(false);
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
        if let Some(next) = s(&resp["next_batch"]) {
            self.store.set_state("next_batch", next)?;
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
            for ev in chunk.iter().filter(|ev| ev.get("state_key").is_none()) {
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
        let rooms: Vec<String> = {
            let mut st = self
                .store
                .db
                .prepare("SELECT room_id FROM rooms WHERE membership = 'join' AND is_space = 0 AND network IS NOT NULL")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for room in rooms {
            self.apply_joined_members(&room, &client.joined_members(&room)?)?;
        }
        self.store.set_state("member_pictures", "1")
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
    /// invites, page back a little history.
    pub fn round(&self, client: &Client, timeout_ms: u64) -> Result<bool> {
        let since = self.store.get_state("next_batch")?;
        let wait = if since.is_some() { timeout_ms } else { 0 };
        let resp = client.sync(since.as_deref(), wait, FILTER)?;
        let invites = self.apply_sync(&resp)?;
        for room in invites {
            if let Err(e) = client.join(&room) {
                eprintln!("could not join {room}: {e}");
            }
        }
        self.fill_pictures(client)?;
        self.fill_mutes(client)?;
        let more = self.backfill(client, 10)?;
        self.store
            .set_state("synced_at", &jiff::Timestamp::now().as_second().to_string())?;
        Ok(more)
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
    fn a_voice_message_from_here_brings_its_words() {
        let (_d, st) = store();
        let ix = Indexer { store: &st, owner: "@owner:x".into() };
        st.ensure_room("!r:x", "join").unwrap();
        st.set_room_field("!r:x", "network", Some("whatsapp")).unwrap();
        let voice = |id: &str, sender: &str| json!({"type":"m.room.message","event_id":id,"sender":sender,"origin_server_ts":1,
            "content":{"msgtype":"m.audio","body":"Voice message.ogg","filename":"Voice message.ogg","url":"mxc://x/y","org.local-inbox.said":"On my way"}});
        let body = |id: &str| st.db.query_row("SELECT body FROM events WHERE event_id = ?1", [id], |r| r.get::<_, Option<String>>(0)).unwrap();
        ix.apply_timeline("!r:x", &voice("$mine", "@owner:x")).unwrap();
        assert_eq!(body("$mine").as_deref(), Some("On my way"));
        assert!(st.next_voice_message(90_000).unwrap().is_none());
        ix.apply_timeline("!r:x", &voice("$theirs", "@a:x")).unwrap();
        assert_eq!(body("$theirs"), None, "others can't say what is heard in theirs");
        assert_eq!(st.next_voice_message(90_000).unwrap().unwrap().0, "$theirs");
    }

    #[test]
    fn reply_fallbacks_are_stripped() {
        assert_eq!(strip_reply_fallback("> <@a:x> hi\n> there\n\nanswer"), "answer");
        assert_eq!(strip_reply_fallback("> not a fallback"), "> not a fallback");
    }
}
