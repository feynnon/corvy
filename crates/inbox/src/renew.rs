//! What an index from before knew less about, read once more.
//!
//! The messages come from the server on this Mac, never from a network. In
//! pieces, newest first: it can stop at any point and goes on there, and doing
//! a piece twice changes nothing.

use crate::bridged;
use crate::links::MAYBE_SQL;
use crate::matrix::{refusal, Client};
use crate::polls::{vote_from, Vote};
use crate::store::Event;
use crate::sync::{message_from, says_now, Indexer};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

/// Raise it when `OLD` has something new: then all of it is read again.
const PASS: &str = "renewed:4";
/// How many messages are changed at once; meanwhile nobody else can write.
const PIECE: i64 = 200;
/// How long it goes on at most; meanwhile nothing new comes in.
const AT_ONCE: Duration = Duration::from_secs(3);

/// The messages that may be more than they look like: a bridge's line about
/// something it couldn't bring over, a call, a poll. And files, whose size,
/// places, whose coordinates, and links, whose title nobody kept.
const OLD: &str = "redacted = 0 AND ((media_url IS NOT NULL AND info IS NULL) OR kind = 'notice'
    OR (kind = 'text' AND poll IS NULL AND (body LIKE '%(This message is a poll. Please open % to vote.)' OR body LIKE '%Poll: %You can vote in %.'))
    OR (kind = 'text' AND (body LIKE 'Incoming %call. Use the WhatsApp app to answer.'))
    OR (kind = 'location' AND geo IS NULL)";

/// How far it is, in rows of the index, which are numbered as they come.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Pass {
    /// Everything up to here was read before.
    done: i64,
    /// What is being read now goes up to here,
    top: i64,
    /// and everything from here on has been read.
    at: Option<i64>,
}

/// A message as the server tells it, if there is more to it.
fn understood(room: &str, ev: &Value) -> Option<Event> {
    let e = message_from(room, ev).filter(|e| !e.redacted)?;
    (e.info.is_some() || e.geo.is_some() || e.link.is_some() || e.poll.is_some() || bridged::meant(says_now(&ev["content"])).is_some()).then_some(e)
}

/// The votes on a poll, which an older Corvy has passed over.
fn votes_on(client: &Client, room: &str, poll: &str) -> Result<Vec<Vote>> {
    const PAGES: usize = 50; // of 100; then something is wrong
    let (mut all, mut from) = (vec![], None);
    for _ in 0..PAGES {
        let (page, next) = client.referring(room, poll, from.as_deref())?;
        all.extend(page.iter().filter_map(|ev| vote_from(room, ev)));
        from = next;
        if from.is_none() {
            break;
        }
    }
    // The server gives the newest first. Of two in the same millisecond the later one counts.
    all.reverse();
    Ok(all)
}

impl Indexer<'_> {
    /// Reads up to `pieces` pieces of the old messages again, and fewer if the
    /// server is slow. True: there are more. Once all are read it looks at what
    /// came since: an older Corvy may have run for a while. Not within a
    /// transaction, it has its own.
    pub fn renew_old(&self, client: &Client, pieces: u32) -> Result<bool> {
        self.renew_for(client, pieces, AT_ONCE)
    }

    fn renew_for(&self, client: &Client, pieces: u32, at_once: Duration) -> Result<bool> {
        let start = Instant::now();
        for _ in 0..pieces {
            let mut pass: Pass = self.store.get_state(PASS)?.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_default();
            if pass.at.is_none() {
                pass.top = self.store.db.query_row("SELECT COALESCE(MAX(rowid), 0) FROM events", [], |r| r.get(0))?;
                if pass.top <= pass.done {
                    return Ok(false);
                }
            }
            let from = pass.at.unwrap_or(pass.top + 1);
            let old: Vec<(i64, String, String)> = {
                let mut st = self.store.db.prepare_cached(&format!(
                    "SELECT rowid, room_id, event_id FROM events WHERE rowid < ?1 AND rowid > ?2 AND {OLD} OR {MAYBE_SQL}) ORDER BY rowid DESC LIMIT {PIECE}"
                ))?;
                let rows = st.query_map([from, pass.done], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            // All of them are asked for before anything is held up.
            let (mut found, mut votes, mut last) = (vec![], vec![], None);
            for (row, room, id) in &old {
                if last.is_some() && start.elapsed() >= at_once {
                    break;
                }
                last = Some(*row);
                let read = || {
                    let e = understood(room, &client.event(room, id)?);
                    // One that came late is the edit of a line that stood for it, and the votes are on that.
                    let poll = e.as_ref().filter(|e| e.poll.is_some()).map(|e| e.replaces.as_deref().unwrap_or(id));
                    Ok((poll.map(|poll| votes_on(client, room, poll)).transpose()?.unwrap_or_default(), e))
                };
                match read() {
                    Ok((given, e)) => {
                        votes.extend(given);
                        found.extend(e);
                    }
                    // Then it stays as it is.
                    Err(e) if only_this(client, &e) && (refusal(&e) < Some(500) || self.asked_enough(id)?) => {}
                    Err(e) => return Err(e),
                }
            }
            self.store.unnoticed(&self.owner, || {
                let mut changed = vec![];
                for e in &found {
                    match (&e.link, &e.media_url, &e.info) {
                        (Some(link), ..) => self.store.set_link(&e.event_id, link)?,
                        (_, Some(_), Some(info)) => self.store.set_info(&e.event_id, info)?,
                        _ if self.store.renew(e)? => changed.push(e.event_id.clone()),
                        _ => {}
                    }
                }
                votes.iter().try_for_each(|v| self.store.insert_vote(v))?;
                if last.is_none() {
                    self.better_pictures(pass.done)?;
                    self.store.forget_deleted()?;
                    pass.done = pass.top;
                }
                pass.at = last;
                self.store.set_state(PASS, &serde_json::to_string(&pass)?)?;
                Ok(changed)
            })?;
            if start.elapsed() >= at_once {
                break;
            }
        }
        Ok(true)
    }

    /// A message the server stumbles over every time would hold up all older
    /// ones. True: it had its tries.
    fn asked_enough(&self, id: &str) -> Result<bool> {
        let key = format!("asked:{id}");
        let tries: u32 = self.store.get_state(&key)?.and_then(|n| n.parse().ok()).unwrap_or(0) + 1;
        self.store.set_state(&key, &tries.to_string())?;
        Ok(tries >= 5)
    }

    /// Pictures and videos that came a second time, in HD, after this row.
    fn better_pictures(&self, after: i64) -> Result<()> {
        let mut st = self.store.db.prepare("SELECT DISTINCT replaces FROM events WHERE rowid > ?1 AND replaces IS NOT NULL AND media_url IS NOT NULL")?;
        let twice = st.query_map([after], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        twice.iter().try_for_each(|id| self.store.settle_edits(id))
    }

    /// Writes who is on a contact card into its message: a name and numbers,
    /// so that search and agents find them. What someone wrote with it stands
    /// below.
    pub fn read_cards(&self, client: &Client) -> Result<()> {
        self.read_cards_at(client, jiff::Timestamp::now().as_second())
    }

    fn read_cards_at(&self, client: &Client, now: i64) -> Result<()> {
        const LARGEST: u64 = 5 << 20;
        for (id, file, body) in self.store.unread_cards(now)? {
            let (header, words) = bridged::split_header(&body);
            let card = match client.download_up_to(&file, LARGEST) {
                Ok(f) => {
                    let people = bridged::cards_as_text(&bridged::cards(&String::from_utf8_lossy(&f)));
                    let said = [people.as_str(), words].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
                    let lines = if words.is_empty() { 0 } else { words.split('\n').count() };
                    Some((if header.is_empty() { said } else { format!("{}\n{said}", header.trim_end()) }, lines))
                }
                Err(e) if only_this(client, &e) => None,
                Err(e) => return Err(e),
            };
            self.store.set_card(&id, card.as_ref().map(|(text, lines)| (text.as_str(), *lines)), now)?;
        }
        Ok(())
    }
}

/// Whether the server is well and only can't give this one thing. While it
/// starts, is busy or doesn't know who asks, everything waits.
fn only_this(client: &Client, e: &anyhow::Error) -> bool {
    match refusal(e) {
        Some(400 | 403 | 404 | 413) => true,
        Some(500..) => client.push_rules().is_ok(),
        _ => false,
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

    /// The end of the address for the rules for notifications.
    const WELL: &str = "";
    const OLD_PHOTO: &str = "Old photo. Media will be requested from your phone automatically soon.";
    const POLL: &str = "When?\n\n1. Friday\n\n2. Saturday\n\n\n(This message is a poll. Please open WhatsApp to vote.)";

    fn poll() -> Value {
        json!({ "msgtype": "m.text", "body": POLL, "org.matrix.msc3381.poll.start": { "max_selections": 1, "question": { "org.matrix.msc1767.text": "When?" },
            "answers": [{ "id": "a", "org.matrix.msc1767.text": "Friday" }, { "id": "b", "org.matrix.msc1767.text": "Saturday" }] } })
    }

    /// A server that knows these messages and files, and what it was asked for.
    fn server(has: Vec<(String, Vec<u8>)>) -> (Client, Arc<Mutex<Vec<String>>>) {
        refusing(has, &[])
    }

    /// The same, which answers with these codes instead, also when it is only
    /// asked whether it is well (`WELL`).
    fn refusing(has: Vec<(String, Vec<u8>)>, codes: &[(&str, u16)]) -> (Client, Arc<Mutex<Vec<String>>>) {
        let codes: HashMap<String, u16> = codes.iter().map(|(id, code)| (id.to_string(), *code)).collect();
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
                let id = path.unwrap().split_whitespace().nth(1).unwrap().split('?').next().unwrap().rsplit('/').next().unwrap().replace("%24", "$");
                let (code, body) = match (codes.get(&id), has.get(&id)) {
                    (Some(code), _) => (*code, b"{}".to_vec()),
                    (None, Some(body)) => (200, body.clone()),
                    (None, None) if id == WELL => (200, b"{}".to_vec()),
                    (None, None) => (404, b"{}".to_vec()),
                };
                if id != WELL {
                    seen.lock().unwrap().push(id);
                }
                let conn = conn.get_mut();
                write!(conn, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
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
        o.add("!a:x", "$poll", 4, poll());
        o.has.push(("m.reference".into(), br#"{"chunk":[]}"#.to_vec())); // nobody has voted
        o.line("!a:x", "$pinned", 5, "Mia Berg pinned a message");
        o.add("!a:x", "$film", 7, json!({ "msgtype": "m.video", "body": "film.mp4", "url": "mxc://x/1", "info": { "mimetype": "video/mp4", "size": 1000, "w": 720, "h": 1280 } }));
        o.add("!a:x", "$words", 6, json!({ "msgtype": "m.text", "body": "Old photo. I like it." }));
        let (client, asked) = server(o.has.clone());
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(o.is("$photo"), is("image", "At the lake", "phone"));
        assert_eq!(o.is("$gone"), is("image", "", "gone"));
        assert_eq!(o.is("$poll"), is("text", "Poll: When?\n1. Friday\n2. Saturday", ""));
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
    fn old_polls_get_their_votes() {
        let mut o = old();
        o.chat("!a:x");
        o.add("!a:x", "$new", 1, poll());
        // As an older Corvy wrote it down.
        o.add("!a:x", "$old", 2, poll());
        o.st.db.execute("UPDATE events SET body = 'Poll: When?\n1. Friday\n2. Saturday\n\nYou can vote in WhatsApp.' WHERE event_id = '$old'", []).unwrap();
        let vote = |id: &str, ts: i64, answers: Value| json!({ "type": "org.matrix.msc3381.poll.response", "event_id": id, "sender": "@mia:x", "origin_server_ts": ts,
            "content": { "m.relates_to": { "rel_type": "m.reference", "event_id": "$old" }, "org.matrix.msc3381.poll.response": { "answers": answers } } });
        // Each address ends with its last part here: the votes on any poll.
        o.has.push(("m.reference".into(), json!({ "chunk": [vote("$v3", 9, json!(["b"])), vote("$v2", 9, json!(["a"])), vote("$v1", 8, json!(["a"])), { "type": "m.room.message", "event_id": "$x" }] }).to_string().into_bytes()));
        let (client, asked) = server(o.has.clone());
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(asked.lock().unwrap().iter().filter(|a| *a == "m.reference").count(), 2);
        assert_eq!(o.is("$old"), is("text", "Poll: When?\n1. Friday\n2. Saturday", ""));
        let r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let now = r.poll_in("!a:x", "$old").unwrap();
        assert_eq!((now["answers"][0]["votes"].as_i64(), now["answers"][1]["by"].clone()), (Some(0), json!(["@mia:x"])), "the newest one counts");
        // Once it is known it isn't asked for again.
        o.st.db.execute("DELETE FROM state WHERE key = ?1", [PASS]).unwrap();
        o.renew(&client, 9).unwrap();
        assert_eq!(asked.lock().unwrap().iter().filter(|a| *a == "m.reference").count(), 2);
    }

    #[test]
    fn an_old_poll_that_came_late_is_one_too() {
        // Live, and as history brings them.
        for ids in [["$line", "$came"], ["$came", "$line"]] {
            let mut o = old();
            o.chat("!a:x");
            for id in ids {
                let mut came = poll();
                came["edits"] = json!("$line");
                let waits = json!({ "msgtype": "m.notice", "body": "Waiting for this message. This may take a while." });
                o.add("!a:x", id, if id == "$line" { 1 } else { 2 }, if id == "$line" { waits } else { came });
            }
            let as_before = "UPDATE events SET kind = 'text', poll = NULL, missing = NULL, body = 'When?\n\n1. Friday\n\n(This message is a poll. Please open WhatsApp to vote.)'";
            o.st.db.execute(as_before, []).unwrap();
            let vote = json!({ "type": "org.matrix.msc3381.poll.response", "event_id": "$v", "sender": "@mia:x", "origin_server_ts": 9,
                "content": { "m.relates_to": { "rel_type": "m.reference", "event_id": "$line" }, "org.matrix.msc3381.poll.response": { "answers": ["a"] } } });
            o.has.push(("m.reference".into(), json!({ "chunk": [vote] }).to_string().into_bytes()));
            let (client, _) = server(o.has.clone());
            assert!(!o.renew(&client, 9).unwrap());
            assert_eq!(o.is("$line"), is("text", "Poll: When?\n1. Friday\n2. Saturday", ""), "{ids:?}");
            let r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
            assert_eq!(r.poll_in("!a:x", "$line").unwrap()["answers"][0]["by"], json!(["@mia:x"]));
        }
    }

    #[test]
    fn old_links_get_what_came_with_them() {
        let mut o = old();
        o.chat("!a:x");
        let said = |text: &str, at: &str, title: &str| json!({ "msgtype": "m.text", "body": text, "com.beeper.linkpreviews": [{ "matched_url": at, "og:title": title, "og:image": "mxc://x/1" }] });
        o.add("!a:x", "$boat", 1, said("Look: https://example.org/boat", "https://example.org/boat", "A boat"));
        o.add("!a:x", "$bare", 2, said("youtu.be/a1", "youtu.be/a1", "A film"));
        o.add("!a:x", "$none", 3, json!({ "msgtype": "m.text", "body": "https://example.org/none", "com.beeper.linkpreviews": [] }));
        o.add("!a:x", "$words", 4, json!({ "msgtype": "m.text", "body": "Nothing. Really, at 15.30" }));
        o.add("!a:x", "$edited", 5, json!({ "msgtype": "m.text", "body": "here" }));
        let mut now = said("here: example.org/new", "example.org/new", "New");
        now["edits"] = json!("$edited");
        o.add("!a:x", "$edit", 6, now);
        let (client, asked) = server(o.has.clone());
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(asked.lock().unwrap().len(), 4, "only what may have a link");
        let r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let read = r.read_chat("!a:x", 50, None, None, None).unwrap();
        let title = |id: &str| read["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()["link"]["title"].clone();
        assert_eq!(["$boat", "$bare", "$none", "$words", "$edited"].map(title), [json!("A boat"), json!("A film"), Value::Null, Value::Null, json!("New")]);
        assert_eq!(o.st.link_picture("$edited").unwrap().as_deref(), Some("mxc://x/1"));
        o.st.redact("$boat").unwrap();
        assert_eq!(o.st.link_picture("$boat").unwrap(), None);
        let left: i64 = o.st.db.query_row("SELECT count(*) FROM events WHERE link LIKE '%A boat%'", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0, "what is deleted takes it along");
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
        o.line("!awake:x", "$after", now - day / 4, OLD_PHOTO);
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
        assert!(o.st.unread_cards(i64::MAX).unwrap().is_empty());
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
        o.st.set_state(PASS, "{}").unwrap();
        assert!(!o.renew(&client, 9).unwrap());
        assert_eq!(o.all(), before);
    }

    #[test]
    fn a_slow_server_holds_nothing_up_for_long() {
        let mut o = old();
        o.chat("!a:x");
        for i in 0..5 {
            o.line("!a:x", &format!("$p{i}"), i, OLD_PHOTO);
        }
        let (client, asked) = server(o.has.clone());
        let ix = Indexer { store: &o.st, owner: "@owner:x".into() };
        // No time at all: still one after the other, and each only once.
        for i in 1..=5 {
            assert!(ix.renew_for(&client, 9, Duration::ZERO).unwrap());
            assert_eq!((asked.lock().unwrap().len(), o.is(&format!("$p{}", 5 - i)).0.as_str()), (i, "image"));
        }
        while ix.renew_for(&client, 9, Duration::ZERO).unwrap() {}
        assert_eq!(asked.lock().unwrap().len(), 5);
    }

    #[test]
    fn a_file_that_came_while_an_older_corvy_ran_is_here() {
        let mut o = old();
        o.chat("!a:x");
        for (id, kind) in [("$song", "audio"), ("$film", "video")] {
            o.st.insert_event(&Event {
                event_id: id.into(), room_id: "!a:x".into(), sender: "@mia:x".into(), ts: 1, kind: kind.into(), missing: Some("phone".into()), ..Default::default()
            }).unwrap();
            let file = json!({ "edits": id, "msgtype": format!("m.{kind}"), "body": "a.bin", "url": "mxc://x/1", "info": { "size": 9 } });
            o.add("!a:x", &format!("{id}2"), 2, file);
            // It has no idea of `missing` and `info`.
            o.st.db.execute("UPDATE events SET missing = 'phone', info = NULL WHERE event_id = ?1", [id]).unwrap();
        }
        let r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let all = r.read_chat("!a:x", 9, None, None, None).unwrap()["messages"].clone();
        assert_eq!((&all[0]["missing"], &all[1]["missing"], all.as_array().unwrap().len()), (&Value::Null, &Value::Null, 2), "at once");
        o.has.extend(["$song", "$film"].map(|id| (id.to_string(), b"{}".to_vec())));
        let (client, _) = server(o.has.clone());
        while o.renew(&client, 9).unwrap() {}
        assert_eq!((o.is("$song"), o.is("$film")), (is("audio", "", ""), is("video", "", "")));
        let known: i64 = o.st.db.query_row("SELECT count(*) FROM events WHERE replaces IS NULL AND info LIKE '%\"size\":9%'", [], |r| r.get(0)).unwrap();
        assert_eq!(known, 2);
    }

    #[test]
    fn news_come_in_while_old_messages_have_to_wait() {
        let mut o = old();
        o.chat("!a:x");
        o.line("!a:x", "$l", 1, OLD_PHOTO);
        for done in ["member_pictures", "network_mutes", "created_known"] {
            o.st.set_state(done, "1").unwrap();
        }
        let news = json!({ "next_batch": "s1", "rooms": { "join": { "!a:x": { "timeline": { "events": [
            { "type": "m.room.message", "event_id": "$new", "sender": "@mia:x", "origin_server_ts": 2, "content": { "msgtype": "m.text", "body": "Hello" } }
        ] } } } } });
        o.has.push(("sync".into(), news.to_string().into_bytes()));
        let round = |client: &Client| Indexer { store: &o.st, owner: "@owner:x".into() }.round(client, 0);
        // The server is busy: all it still answers is what is new.
        let (busy, _) = refusing(o.has.clone(), &[("$l", 503), (WELL, 503)]);
        assert!(!round(&busy).unwrap(), "and it isn't asked again at once");
        assert_eq!((o.is("$new"), o.is("$l").0.as_str()), (is("text", "Hello", ""), "notice"));
        let (well, _) = server(o.has.clone());
        while round(&well).unwrap() {}
        assert_eq!(o.is("$l"), is("image", "", "phone"));
    }

    #[test]
    fn an_old_place_gets_its_coordinates() {
        let mut o = old();
        o.chat("!a:x");
        o.add("!a:x", "$cafe", 1, json!({ "msgtype": "m.location", "body": "Location: Lake Café\nhttps://example.org/cafe", "geo_uri": "geo:48.1,11.5" }));
        let (client, _) = server(o.has.clone());
        assert!(!o.renew(&client, 9).unwrap());
        let r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
        let there = r.read_chat("!a:x", 9, None, None, None).unwrap()["messages"][0].clone();
        assert_eq!((&there["place"], &there["kind"]), (&json!({ "at": [48.1, 11.5], "name": "Lake Café" }), &json!("location")));
    }

    #[test]
    fn places_are_read_again_where_all_was_read_before_there_were_any() {
        let mut o = old();
        o.chat("!a:x");
        o.add("!a:x", "$pier", 1, json!({ "msgtype": "m.location", "body": "Location: Pier", "geo_uri": "geo:48.1,11.5" }));
        // As the Corvy left it that didn't know about coordinates.
        o.st.set_state("renewed:1", r#"{"done":1000,"top":1000,"at":null}"#).unwrap();
        let (client, _) = server(o.has.clone());
        while o.renew(&client, 9).unwrap() {}
        let geo = |id: &str| -> Option<String> { o.st.db.query_row("SELECT geo FROM events WHERE event_id = ?1", [id], |r| r.get(0)).unwrap() };
        assert_eq!(geo("$pier").as_deref(), Some("48.1,11.5"));
        // That one deletes it, and then this one runs again.
        o.st.db.execute("UPDATE events SET redacted = 1, body = NULL WHERE event_id = '$pier'", []).unwrap();
        o.st.insert_event(&Event { event_id: "$new".into(), room_id: "!a:x".into(), sender: "@mia:x".into(), ts: 2, kind: "text".into(), ..Default::default() }).unwrap();
        while o.renew(&client, 9).unwrap() {}
        assert_eq!(geo("$pier"), None, "nobody needs to know any more where it was");
    }

    #[test]
    fn a_contact_card_can_be_read_and_found() {
        let mut o = old();
        o.chat("!a:x");
        let card = |body: Option<&str>, file: &str, id: &str| Event {
            event_id: id.into(), room_id: "!a:x".into(), sender: "@mia:x".into(), ts: 1, kind: "file".into(), body: body.map(String::from),
            media_url: Some(format!("mxc://x/{file}")), mimetype: Some("text/vcard".into()), file_name: Some("Jo.vcf".into()), ..Default::default()
        };
        let both = "↷ Forwarded message\nThe plumber\n\nfrom Friday on";
        let all = [
            (None, "jo", "$jo"), (Some("↷ Forwarded message"), "jo", "$on"), (Some("The plumber"), "jo", "$words"), (Some(both), "jo", "$both"),
            (None, "empty", "$empty"), (Some("The plumber"), "empty", "$odd"), (None, "lost", "$lost"),
        ];
        for (body, file, id) in all {
            o.st.insert_event(&card(body, file, id)).unwrap();
        }
        let jo = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Jo Winter\r\nTEL;waid=12025550102:+1 202-555-0102\r\nEND:VCARD";
        let (client, asked) = server(vec![("jo".into(), jo.into()), ("empty".into(), b"nothing".to_vec())]);
        let ix = Indexer { store: &o.st, owner: "@owner:x".into() };
        for hour in 1..6 {
            ix.read_cards_at(&client, hour * 3600).unwrap();
            ix.read_cards_at(&client, hour * 3600 + 60).unwrap();
            let tries = asked.lock().unwrap().iter().filter(|f| *f == "lost").count();
            assert_eq!(tries as i64, hour.min(3), "not again after a minute");
        }
        assert_eq!(o.is("$jo").1, "Jo Winter\n+1 202-555-0102");
        assert_eq!(o.is("$on").1, "↷ Forwarded message\nJo Winter\n+1 202-555-0102");
        // What someone wrote with it is no name: it stands below, and the window
        // is told how many lines of it there are.
        assert_eq!(o.is("$words").1, "Jo Winter\n+1 202-555-0102\n\nThe plumber");
        assert_eq!(o.is("$both").1, "↷ Forwarded message\nJo Winter\n+1 202-555-0102\n\nThe plumber\n\nfrom Friday on");
        assert_eq!((o.is("$empty").1, o.is("$odd").1, o.is("$lost").1), (String::new(), "The plumber".into(), String::new()));
        let mut r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        let words = |r: &Reader| -> Vec<Value> {
            let all = r.read_chat("!a:x", 9, None, None, None).unwrap();
            ["$jo", "$on", "$words", "$both", "$empty", "$odd", "$lost"].map(|id| all["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()["attachment"]["words"].clone()).into()
        };
        assert_eq!(json!(words(&r)), json!([0, 0, 1, 3, 0, 1, null]));
        r.pictures = false;
        assert!(words(&r).iter().all(Value::is_null), "agents have the text");
        assert_eq!(asked.lock().unwrap().iter().filter(|f| *f == "lost").count(), 3, "then it is left alone");
        assert_eq!(asked.lock().unwrap().len(), 9);
    }

    #[test]
    fn a_card_from_before_is_read_and_keeps_its_size() {
        let mut o = old();
        o.chat("!a:x");
        for done in ["member_pictures", "network_mutes", "created_known"] {
            o.st.set_state(done, "1").unwrap();
        }
        o.add("!a:x", "$jo", 1, json!({ "msgtype": "m.file", "body": "Jo.vcf", "url": "mxc://x/jo", "info": { "mimetype": "text/vcard", "size": 90 } }));
        o.has.push(("jo".into(), b"BEGIN:VCARD\nFN:Jo Winter\nEND:VCARD".to_vec()));
        o.has.push(("sync".into(), br#"{"next_batch":"s1"}"#.to_vec()));
        o.line("!a:x", "$l", 2, OLD_PHOTO);
        let ix = Indexer { store: &o.st, owner: "@owner:x".into() };
        // The server stumbles over a newer message, and the old ones wait.
        let (client, _) = refusing(o.has.clone(), &[("$l", 500)]);
        ix.round(&client, 0).unwrap();
        assert_eq!(o.is("$jo").1, "", "not before its size is known");
        for _ in 0..9 {
            ix.round(&client, 0).unwrap();
        }
        let info: String = o.st.db.query_row("SELECT info FROM events WHERE event_id = '$jo'", [], |r| r.get(0)).unwrap();
        assert_eq!((o.is("$jo").1.as_str(), info.as_str()), ("Jo Winter", r#"{"size":90,"words":0}"#));
    }

    #[test]
    fn cards_wait_while_the_server_is_away_or_busy() {
        let mut o = old();
        o.chat("!a:x");
        for i in 0..6 {
            o.st.insert_event(&Event {
                event_id: format!("$c{i}"), room_id: "!a:x".into(), sender: "@mia:x".into(), ts: i, kind: "file".into(),
                media_url: Some(format!("mxc://x/c{i}")), mimetype: Some("text/vcard".into()), ..Default::default()
            }).unwrap();
        }
        let ix = Indexer { store: &o.st, owner: "@owner:x".into() };
        let has: Vec<_> = (0..6).map(|i| (format!("c{i}"), b"BEGIN:VCARD\nFN:Jo Winter\nEND:VCARD".to_vec())).collect();
        let all: Vec<_> = ["c0", "c1", "c2", "c3", "c4", "c5", WELL].map(|id| (id, 503)).into();
        for hour in 1..9 {
            assert!(ix.read_cards_at(&Client::new("http://127.0.0.1:1", "token"), hour * 3600).is_err());
            assert!(ix.read_cards_at(&refusing(has.clone(), &all).0, hour * 3600).is_err());
        }
        ix.read_cards_at(&server(has).0, 9 * 3600).unwrap();
        assert!((0..6).all(|i| o.is(&format!("$c{i}")).1 == "Jo Winter"));
    }

    #[test]
    fn what_stood_below_a_line_is_still_there_and_found() {
        let mut o = old();
        o.chat("!a:x");
        o.line("!a:x", "$signal", 1, "Attachment no longer available lake.jpg\n\nWe met at the lake.\n\nBring the red tent");
        o.line("!a:x", "$payment", 2, "Payments are not yet supported\n\nFor the red tent");
        let own = "Look at this:\n(This message is a poll. Please open WhatsApp to vote.)";
        o.add("!a:x", "$own", 3, json!({ "msgtype": "m.text", "body": own }));
        o.renew(&server(o.has.clone()).0, 9).unwrap();
        assert_eq!(o.is("$signal"), is("image", "We met at the lake.\n\nBring the red tent", "phone"));
        assert_eq!(o.is("$payment"), is("other", "Payment\nFor the red tent", "phone"));
        assert_eq!(o.is("$own"), is("text", own, ""));
        let found: i64 = o.st.db.query_row("SELECT count(*) FROM events_fts WHERE events_fts MATCH 'tent'", [], |r| r.get(0)).unwrap();
        assert_eq!(found, 2);
    }

    #[test]
    fn a_picture_in_hd_keeps_the_words_of_the_small_one() {
        // As WhatsApp's bridge writes one without words.
        let photo = |body: &str, url: &str| json!({ "msgtype": "m.image", "body": body, "filename": "image.jpg", "url": url, "info": { "mimetype": "image/jpeg" } });
        let small = json!({ "type": "m.room.message", "event_id": "$v", "sender": "@mia:x", "origin_server_ts": 1, "content": photo("At the lake", "mxc://x/small") });
        let good = json!({ "type": "m.room.message", "event_id": "$e", "sender": "@mia:x", "origin_server_ts": 2, "content": {
            "body": "* image.jpg", "m.new_content": photo("", "mxc://x/good"), "m.relates_to": { "rel_type": "m.replace", "event_id": "$v" } } });
        let has = |o: &Old| (o.is("$v").1, o.st.media_url("$v").unwrap().unwrap());
        for order in [[&small, &good], [&good, &small]] {
            let mut o = old();
            o.chat("!a:x");
            for ev in order {
                o.st.insert_event(&message_from("!a:x", ev).unwrap()).unwrap();
            }
            assert_eq!(has(&o), ("At the lake".into(), "mxc://x/good".into()));
            // As an older Corvy left it: the small one still stands there.
            o.st.db.execute("UPDATE events SET media_url = 'mxc://x/small' WHERE event_id = '$v'", []).unwrap();
            o.renew(&server(vec![]).0, 9).unwrap();
            assert_eq!(has(&o), ("At the lake".into(), "mxc://x/good".into()));
        }
    }

    #[test]
    fn a_server_that_is_busy_is_asked_again_later() {
        for (code, waits) in [(500, true), (502, true), (503, true), (429, true), (401, true), (403, false), (404, false)] {
            let mut o = old();
            o.chat("!a:x");
            o.line("!a:x", "$p", 1, OLD_PHOTO);
            for _ in 0..9 {
                assert_eq!(o.renew(&refusing(o.has.clone(), &[("$p", code), (WELL, code)]).0, 9).is_err(), waits, "{code}");
            }
            o.renew(&server(o.has.clone()).0, 9).unwrap();
            assert_eq!(o.is("$p").0, if waits { "image" } else { "notice" }, "{code}");
        }
    }

    #[test]
    fn one_message_the_server_stumbles_over_holds_up_the_others_only_for_a_while() {
        let mut o = old();
        o.chat("!a:x");
        for (i, id) in ["$old", "$bad", "$new"].iter().enumerate() {
            o.line("!a:x", id, i as i64, OLD_PHOTO);
        }
        let (client, _) = refusing(o.has.clone(), &[("$bad", 500)]);
        let tries = (0..20).take_while(|_| o.renew(&client, 9).is_err()).count();
        assert_eq!(tries, 4);
        assert_eq!((o.is("$old").0, o.is("$bad").0, o.is("$new").0), ("image".into(), "notice".into(), "image".into()));
    }

    #[test]
    fn what_an_older_corvy_put_in_meanwhile_is_read_too() {
        let mut o = old();
        o.chat("!a:x");
        o.line("!a:x", "$1", 1, OLD_PHOTO);
        o.renew(&server(o.has.clone()).0, 9).unwrap();
        o.line("!a:x", "$2", 2, OLD_PHOTO);
        o.line("!a:x", "$3", 3, "Mia Berg pinned a message");
        let (client, asked) = server(o.has.clone());
        for _ in 0..3 {
            assert!(!o.renew(&client, 9).unwrap());
        }
        assert_eq!((o.is("$2").0, o.is("$3").0), ("image".into(), "notice".into()));
        assert_eq!(*asked.lock().unwrap(), ["$3", "$2"], "only what is new, and once");
    }

    #[test]
    fn a_message_history_still_brings_wakes_its_chat() {
        let mut o = old();
        let then = jiff::Timestamp::now().as_millisecond() - 100_000;
        for room in ["!a:x", "!b:x"] {
            o.chat(room);
            o.add(room, &format!("$t{room}"), then, json!({ "msgtype": "m.text", "body": "Hello" }));
            o.st.put(&[room.into()], Put::Settle, then + 1000).unwrap();
        }
        // Its last line is only a notice, and nothing in it changes.
        o.line("!a:x", "$n", then + 9000, "Mia Berg pinned a message");
        o.line("!b:x", "$p", then + 9000, OLD_PHOTO);
        o.renew(&server(o.has.clone()).0, 9).unwrap();
        let state = |o: &Old, room: &str| o.list().iter().find(|c| c["chat_id"] == room).unwrap()["state"].clone();
        assert_eq!((state(&o, "!a:x"), state(&o, "!b:x")), (json!("settled"), json!("settled")));
        o.add("!a:x", "$late", then + 8000, json!({ "msgtype": "m.text", "body": "Are you there?" }));
        assert_eq!(state(&o, "!a:x"), "active");
    }

    #[test]
    fn an_old_line_of_the_same_second_wakes_no_chat_and_a_new_message_does() {
        let mut o = old();
        let then = jiff::Timestamp::now().as_millisecond() - 100_000;
        o.chat("!a:x");
        o.add("!a:x", "$t", then, json!({ "msgtype": "m.text", "body": "Hello" }));
        o.st.put(&["!a:x".into()], Put::Settle, then + 1000).unwrap();
        o.line("!a:x", "$p", then, OLD_PHOTO);
        o.renew(&server(o.has.clone()).0, 9).unwrap();
        let state = |o: &Old| o.list()[0]["state"].clone();
        assert_eq!((o.is("$p").0.as_str(), state(&o)), ("image", json!("settled")));
        o.add("!a:x", "$new", then, json!({ "msgtype": "m.text", "body": "Are you there?" }));
        assert_eq!(state(&o), "active");
    }

    #[test]
    fn pictures_that_never_came_dont_have_a_chat_sorted_again() {
        let mut o = old();
        o.chat("!a:x");
        for i in 0..3 {
            o.add("!a:x", &format!("$t{i}"), i, json!({ "msgtype": "m.text", "body": "Hi" }));
        }
        for i in 0..20 {
            o.line("!a:x", &format!("$p{i}"), 10 + i, if i % 2 == 0 { OLD_PHOTO } else { "You received a view once message. Open WhatsApp." });
        }
        for i in 0..20 {
            o.add("!a:x", &format!("$here{i}"), 40, json!({ "msgtype": "m.image", "body": "a.jpg", "url": "mxc://x/1", "info": { "size": 1 } }));
        }
        let label = crate::store::Label { workspace: "private".into(), by_you: false, reason: None, sure: true, seen: Some(3) };
        o.st.set_workspace("!a:x", &label).unwrap();
        let due = |o: &Old| {
            let r = Reader { store: &o.st, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
            r.count_chats(&ChatFilter { unsorted: true, ..Default::default() }).unwrap()
        };
        o.renew(&server(o.has.clone()).0, 9).unwrap();
        assert_eq!((o.is("$p0").0.as_str(), due(&o)), ("image", 0));
        for i in 0..7 {
            o.add("!a:x", &format!("$u{i}"), 50 + i, json!({ "msgtype": "m.text", "body": "Hi" }));
        }
        assert_eq!(due(&o), 1, "with more to go by it is");
    }
}
