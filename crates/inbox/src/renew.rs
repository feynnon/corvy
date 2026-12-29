//! What an index from before knew less about, read once more.
//!
//! The messages come from the server on this Mac, never from a network. In
//! pieces, newest first: it can stop at any point and goes on there, and doing
//! a piece twice changes nothing.

use crate::bridged;
use crate::matrix::{Client, Refused};
use crate::store::Event;
use crate::sync::{message_from, Indexer};
use anyhow::Result;
use serde_json::Value;

/// Raise it when `OLD` has something new: then all of it is read again.
const PASS: &str = "renewed:1";
const DONE: &str = "done";
/// How many messages are changed at once; meanwhile nobody else can write.
const PIECE: i64 = 200;

/// The messages that may be more than they look like: a bridge's line about
/// something it couldn't bring over, a call, a poll, a place without words. And
/// files, whose size nobody kept.
const OLD: &str = "redacted = 0 AND ((media_url IS NOT NULL AND info IS NULL) OR kind = 'notice'
    OR (kind = 'text' AND (body LIKE '%(This message is a poll. Please open % to vote.)' OR body LIKE 'Incoming %call. Use the WhatsApp app to answer.'))
    OR (kind = 'location' AND COALESCE(body, '') = ''))";

/// A message as the server tells it, if there is more to it.
fn understood(room: &str, ev: &Value) -> Option<Event> {
    let mut e = message_from(room, ev)?;
    let content = &ev["content"];
    let now = if e.replaces.is_some() && content["m.new_content"].is_object() { &content["m.new_content"] } else { content };
    if e.redacted {
        return None;
    }
    if !bridged::read_into(&mut e, now) {
        e.info = bridged::info(now);
        return Some(e).filter(|e| e.media_url.is_some() && e.info.is_some());
    }
    Some(e)
}

impl Indexer<'_> {
    /// Reads up to `pieces` pieces of the old messages again. True: there are more.
    pub fn renew_old(&self, client: &Client, pieces: u32) -> Result<bool> {
        for _ in 0..pieces {
            let at = self.store.get_state(PASS)?;
            if at.as_deref() == Some(DONE) {
                return Ok(false);
            }
            let from: i64 = at.and_then(|at| at.parse().ok()).unwrap_or(i64::MAX);
            let old: Vec<(i64, String, String)> = {
                let mut st = self.store.db.prepare_cached(&format!(
                    "SELECT rowid, room_id, event_id FROM events WHERE rowid < ?1 AND {OLD} ORDER BY rowid DESC LIMIT {PIECE}"
                ))?;
                let rows = st.query_map([from], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            // All of them are asked for before anything is held up.
            let mut found = vec![];
            for (_, room, id) in &old {
                match client.event(room, id) {
                    Ok(ev) => found.extend(understood(room, &ev)),
                    // Not there any more: then it stays as it is.
                    Err(e) if e.is::<Refused>() => {}
                    Err(e) => return Err(e),
                }
            }
            let last = old.last().map(|(rowid, ..)| rowid.to_string());
            self.store.unnoticed(&self.owner, || {
                for e in &found {
                    match (&e.media_url, &e.info) {
                        (Some(_), Some(info)) => self.store.set_info(&e.event_id, info)?,
                        _ => self.store.renew(e)?,
                    }
                }
                if last.is_none() {
                    self.better_pictures()?;
                }
                self.store.set_state(PASS, last.as_deref().unwrap_or(DONE))
            })?;
        }
        Ok(true)
    }

    /// Pictures and videos that came a second time, in HD.
    fn better_pictures(&self) -> Result<()> {
        let mut st = self.store.db.prepare("SELECT DISTINCT replaces FROM events WHERE replaces IS NOT NULL AND media_url IS NOT NULL")?;
        let twice = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        twice.iter().try_for_each(|id| self.store.settle_edits(id))
    }

    /// Writes who is on a contact card into its message: a name and numbers,
    /// so that search and agents find them.
    pub fn read_cards(&self, client: &Client) -> Result<()> {
        const LARGEST: usize = 5 << 20;
        for _ in 0..50 {
            let Some((id, file, above)) = self.store.next_card()? else { return Ok(()) };
            let text = client.download(&file).ok().filter(|f| f.len() <= LARGEST).map(|f| {
                let people = bridged::cards_as_text(&bridged::cards(&String::from_utf8_lossy(&f)));
                if above.is_empty() { people } else { format!("{above}\n{people}") }
            });
            self.store.set_card(&id, text.as_deref())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{ChatFilter, Reader};
    use crate::store::{Put, Reaction, Store};
    use serde_json::json;
    use std::collections::HashMap;
    use std::io::{BufRead, Write};
    use std::sync::{Arc, Mutex};

    const OLD_PHOTO: &str = "Old photo. Media will be requested from your phone automatically soon.";
    const POLL: &str = "When?\n\n1. Friday\n\n2. Saturday\n\n\n(This message is a poll. Please open WhatsApp to vote.)";

    /// A server that knows these messages and files, and what it was asked for.
    fn server(has: Vec<(String, Vec<u8>)>) -> (Client, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", l.local_addr().unwrap()), "token");
        let asked = Arc::new(Mutex::new(vec![]));
        let (has, seen) = (HashMap::<String, Vec<u8>>::from_iter(has), asked.clone());
        std::thread::spawn(move || {
            for conn in l.incoming() {
                let mut conn = std::io::BufReader::new(conn.unwrap());
                let (mut line, mut path) = (String::new(), None);
                while line != "\r\n" {
                    line.clear();
                    conn.read_line(&mut line).unwrap();
                    path.get_or_insert(line.clone());
                }
                let id = path.unwrap().split_whitespace().nth(1).unwrap().rsplit('/').next().unwrap().replace("%24", "$");
                let (code, body) = has.get(&id).map_or(("404 Not Found", b"{}".to_vec()), |b| ("200 OK", b.clone()));
                seen.lock().unwrap().push(id);
                let conn = conn.get_mut();
                write!(conn, "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                conn.write_all(&body).unwrap();
            }
        });
        (client, asked)
    }

    struct Old {
        _dir: tempfile::TempDir,
        st: Store,
        has: Vec<(String, Vec<u8>)>,
        chats: Vec<String>,
    }

    /// An index in which an older Corvy put the bridge's lines as they came.
    fn old() -> Old {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        Old { _dir: dir, st, has: vec![], chats: vec![] }
    }

    impl Old {
        fn chat(&mut self, room: &str) {
            self.st.ensure_room(room, "join").unwrap();
            self.st.set_room_field(room, "network", Some("whatsapp")).unwrap();
            self.st.set_room_field(room, "bridge_bot", Some("@bot:x")).unwrap();
            self.chats.push(room.into());
        }

        fn add(&mut self, room: &str, id: &str, ts: i64, content: Value) {
            let edits = content["edits"].as_str().map(String::from);
            let content = match &edits {
                Some(of) => json!({ "body": "* ", "m.new_content": content, "m.relates_to": { "rel_type": "m.replace", "event_id": of } }),
                None => content,
            };
            let ev = json!({ "type": "m.room.message", "event_id": id, "sender": "@mia:x", "origin_server_ts": ts, "content": content });
            let now = if edits.is_some() { &content["m.new_content"] } else { &content };
            let kind = now["msgtype"].as_str().unwrap().trim_start_matches("m.");
            let file = now["url"].as_str();
            self.st.insert_event(&Event {
                event_id: id.into(), room_id: room.into(), sender: "@mia:x".into(), ts, kind: kind.into(), replaces: edits,
                body: now["body"].as_str().filter(|_| file.is_none()).map(String::from),
                media_url: file.map(String::from), mimetype: now["info"]["mimetype"].as_str().map(String::from), ..Default::default()
            }).unwrap();
            self.has.push((id.into(), ev.to_string().into_bytes()));
        }

        fn line(&mut self, room: &str, id: &str, ts: i64, body: &str) {
            self.add(room, id, ts, json!({ "msgtype": "m.notice", "body": body }));
        }

        fn all(&self) -> Vec<Value> {
            let sql = "SELECT event_id, kind, body, file_name, missing, replaces, media_url, ts, redacted FROM events ORDER BY event_id";
            let mut st = self.st.db.prepare(sql).unwrap();
            let rows = st.query_map([], |r| {
                let text = |i| r.get::<_, Option<String>>(i);
                Ok(json!([text(0)?, text(1)?, text(2)?, text(3)?, text(4)?, text(5)?, text(6)?, r.get::<_, i64>(7)?, r.get::<_, i64>(8)?]))
            });
            rows.unwrap().map(|r| r.unwrap()).collect()
        }

        /// Kind, text and why it isn't here.
        fn is(&self, id: &str) -> (String, String, String) {
            let sql = "SELECT kind, COALESCE(body, ''), COALESCE(missing, '') FROM events WHERE event_id = ?1";
            self.st.db.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
        }

        fn list(&self) -> Vec<Value> {
            let r = Reader { store: &self.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
            let all = r.list_chats(&ChatFilter { limit: 100, ..Default::default() }).unwrap();
            let what = ["chat_id", "state", "snoozed_until", "unread", "last_activity", "workspace"];
            all.as_array().unwrap().iter().map(|c| what.iter().map(|k| (k.to_string(), c[*k].clone())).collect()).collect()
        }

        fn renew(&self, client: &Client, pieces: u32) -> Result<bool> {
            Indexer { store: &self.st, owner: "@owner:x".into() }.renew_old(client, pieces)
        }
    }

    fn is(kind: &str, body: &str, missing: &str) -> (String, String, String) {
        (kind.into(), body.into(), missing.into())
    }

    #[test]
    fn old_lines_become_what_they_were() {
        let mut o = old();
        o.chat("!a:x");
        o.line("!a:x", "$photo", 1, &format!("{OLD_PHOTO}\n\nAt the lake"));
        o.line("!a:x", "$gone", 2, OLD_PHOTO);
        o.add("!a:x", "$gone2", 3, json!({ "edits": "$gone", "msgtype": "m.notice", "body": "Failed to bridge media after re-requesting it from your phone: media no longer available on phone" }));
        o.add("!a:x", "$poll", 4, json!({ "msgtype": "m.text", "body": POLL }));
        o.line("!a:x", "$pinned", 5, "Mia Berg pinned a message");
        o.add("!a:x", "$film", 7, json!({ "msgtype": "m.video", "body": "film.mp4", "url": "mxc://x/1", "info": { "mimetype": "video/mp4", "size": 1000, "w": 720, "h": 1280 } }));
        o.add("!a:x", "$words", 6, json!({ "msgtype": "m.text", "body": "Old photo. I like it." }));
        let (client, asked) = server(o.has.clone());
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(o.is("$photo"), is("image", "At the lake", "phone"));
        assert_eq!(o.is("$gone"), is("image", "", "gone"));
        assert_eq!(o.is("$poll"), is("text", "Poll: When?\n1. Friday\n2. Saturday\n\nYou can vote in WhatsApp.", ""));
        assert_eq!(o.is("$pinned"), is("notice", "Mia Berg pinned a message", ""));
        assert_eq!(o.is("$words"), is("text", "Old photo. I like it.", ""));
        let info: String = o.st.db.query_row("SELECT info FROM events WHERE event_id = '$film'", [], |r| r.get(0)).unwrap();
        assert_eq!((o.is("$film").0.as_str(), info.as_str()), ("video", r#"{"h":1280,"size":1000,"w":720}"#));
        let asked = asked.lock().unwrap();
        assert!(!asked.contains(&"$words".to_string()), "what someone wrote isn't asked for");
        let found = |word: &str| -> i64 { o.st.db.query_row("SELECT count(*) FROM events_fts WHERE events_fts MATCH ?1", [word], |r| r.get(0)).unwrap() };
        assert_eq!((found("lake"), found("requested")), (1, 0), "search has the words and no longer the bridge's");
    }

    #[test]
    fn no_chat_moves_wakes_or_counts_as_unread() {
        let mut o = old();
        let day = 86_400_000;
        let now = jiff::Timestamp::now().as_millisecond();
        for (i, room) in ["!pinned:x", "!settled:x", "!snoozed:x", "!muted:x", "!front:x", "!quiet:x", "!awake:x"].iter().enumerate() {
            o.chat(room);
            let ago = if *room == "!quiet:x" { 30 * day } else { day };
            o.add(room, &format!("$t{i}"), now - ago - 1000 * i as i64, json!({ "msgtype": "m.text", "body": "Hello" }));
        }
        let put = |st: &Store, room: &str, how| st.put(&[room.into()], how, now - day).unwrap();
        put(&o.st, "!pinned:x", Put::Pin);
        put(&o.st, "!settled:x", Put::Settle);
        put(&o.st, "!awake:x", Put::Settle);
        put(&o.st, "!snoozed:x", Put::Snooze { until: now + day });
        put(&o.st, "!muted:x", Put::Mute);
        o.st.set_room_flag("!front:x", "unread", 2).unwrap();
        o.st.insert_reaction(&Reaction { event_id: "$r".into(), room_id: "!settled:x".into(), target: "$l1".into(), sender: "@owner:x".into(), key: "👍".into(), ts: now }).unwrap();
        // Lines that came after the chats were put away. An older Corvy took
        // them for notices, and nothing woke.
        for (i, room) in o.chats.clone().iter().enumerate() {
            let ago = if room == "!quiet:x" { 29 * day } else { day / 2 };
            o.line(room, &format!("$l{i}"), now - ago - 1000 * i as i64, OLD_PHOTO);
        }
        // This one is awake, because someone wrote.
        o.add("!awake:x", "$new", now - day / 3, json!({ "msgtype": "m.text", "body": "Are you there?" }));
        let before = o.list();
        let state = |o: &Old, room: &str| o.list().iter().find(|c| c["chat_id"] == room).unwrap()["state"].clone();
        assert_eq!((state(&o, "!settled:x"), state(&o, "!snoozed:x"), state(&o, "!awake:x")), (json!("settled"), json!("snoozed"), json!("active")));

        let (client, _) = server(o.has.clone());
        assert!(!o.renew(&client, 9).unwrap());
        for i in 0..7 {
            assert_eq!(o.is(&format!("$l{i}")).0, "image");
        }
        assert_eq!(o.list(), before);
        let reactions: i64 = o.st.db.query_row("SELECT count(*) FROM reactions WHERE target = '$l1'", [], |r| r.get(0)).unwrap();
        assert_eq!(reactions, 1);
        // What comes from now on wakes them as always, also when only its line comes.
        for (room, id) in [("!settled:x", "$n1"), ("!snoozed:x", "$n2")] {
            let photo = Event { event_id: id.into(), room_id: room.into(), sender: "@mia:x".into(), ts: now, kind: "image".into(), missing: Some("phone".into()), ..Default::default() };
            o.st.insert_event(&photo).unwrap();
            assert_eq!(state(&o, room), "active");
        }
    }

    #[test]
    fn what_has_no_file_is_not_read_written_down_or_tidied() {
        let mut o = old();
        o.chat("!a:x");
        o.line("!a:x", "$voice", 1, "Old voice message. Media will be requested from your phone automatically soon.");
        o.line("!a:x", "$photo", 2, OLD_PHOTO);
        let film = json!({ "msgtype": "m.notice", "body": "Old file attachment. Soon.", "fi.mau.whatsapp.failed_media": { "type_description": "file attachment",
            "content": { "filename": "a.jpg", "body": "", "info": { "mimetype": "image/jpeg" } } } });
        o.add("!a:x", "$scan", 3, film);
        let (client, _) = server(o.has.clone());
        o.renew(&client, 9).unwrap();
        assert_eq!((o.is("$voice").0, o.is("$photo").0, o.is("$scan").0), ("audio".into(), "image".into(), "file".into()));
        assert!(o.st.next_voice_message(i64::MAX).unwrap().is_none());
        assert!(o.st.next_picture(i64::MAX).unwrap().is_none());
        assert!(o.st.next_untidied(Some(&Default::default()), i64::MAX).unwrap().is_none());
        assert!(o.st.next_card().unwrap().is_none());
    }

    #[test]
    fn it_stops_goes_on_and_changes_nothing_twice() {
        let mut o = old();
        o.chat("!a:x");
        for i in 0..(2 * PIECE + 50) {
            o.line("!a:x", &format!("$p{i:04}"), i, OLD_PHOTO);
        }
        // Deleted since, and one the server doesn't have.
        o.st.redact("$p0003").unwrap();
        o.has.retain(|(id, _)| id != "$p0005");
        let left = |o: &Old| o.all().iter().filter(|e| e[1] == "notice").count() as i64;
        let (client, asked) = server(o.has.clone());
        let nowhere = Client::new("http://127.0.0.1:1", "token");
        assert!(o.renew(&nowhere, 9).is_err(), "without the server nothing is lost");
        assert_eq!(left(&o), 2 * PIECE + 50);
        assert!(o.renew(&client, 1).unwrap(), "there is more");
        assert_eq!(left(&o), PIECE + 50);
        assert_eq!(o.is("$p0449").0, "image", "the newest first");
        // Broken off in between, and another process went on.
        assert!(o.renew(&nowhere, 1).is_err());
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(left(&o), 2, "the deleted one and the one nobody has");
        let mut each = asked.lock().unwrap().clone();
        let all = each.len();
        each.sort();
        each.dedup();
        assert_eq!((each.len(), all as i64), (all, 2 * PIECE + 49), "each is asked for once");
        // From the start once more, as after an update.
        let before = o.all();
        o.st.set_state(PASS, "").unwrap();
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(o.all(), before);
    }

    #[test]
    fn a_contact_card_can_be_read_and_found() {
        let mut o = old();
        o.chat("!a:x");
        let card = |body: Option<&str>, file: &str, id: &str| Event {
            event_id: id.into(), room_id: "!a:x".into(), sender: "@mia:x".into(), ts: 1, kind: "file".into(), body: body.map(String::from),
            media_url: Some(format!("mxc://x/{file}")), mimetype: Some("text/vcard".into()), file_name: Some("Jo.vcf".into()), ..Default::default()
        };
        for (body, file, id) in [(None, "jo", "$jo"), (Some("↷ Forwarded message"), "jo", "$on"), (None, "empty", "$empty"), (None, "lost", "$lost")] {
            o.st.insert_event(&card(body, file, id)).unwrap();
        }
        let jo = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Jo Winter\r\nTEL;waid=12025550102:+1 202-555-0102\r\nEND:VCARD";
        let (client, asked) = server(vec![("jo".into(), jo.into()), ("empty".into(), b"nothing".to_vec())]);
        let ix = Indexer { store: &o.st, owner: "@owner:x".into() };
        for _ in 0..5 {
            ix.read_cards(&client).unwrap();
        }
        assert_eq!(o.is("$jo").1, "Jo Winter\n+1 202-555-0102");
        assert_eq!(o.is("$on").1, "↷ Forwarded message\nJo Winter\n+1 202-555-0102");
        assert_eq!((o.is("$empty").1, o.is("$lost").1), (String::new(), String::new()));
        assert_eq!(asked.lock().unwrap().iter().filter(|f| *f == "lost").count(), 3, "then it is left alone");
        assert_eq!(asked.lock().unwrap().len(), 6);
    }
}
