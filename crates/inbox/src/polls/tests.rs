use super::*;
use crate::handed::{at_the_bridge, since};
use crate::matrix::Away;
use crate::query::Reader;
use crate::sender::For;
use crate::sync::message_from;
use std::io::{Read, Write};

const ROOM: &str = "!r:x";

/// What a bridge sends for "When?", with these ids.
fn start(most: u64, ids: [&str; 3]) -> Value {
    let answers: Vec<Value> = ids.iter().zip(["Friday", "Saturday", "Sunday\nevening"]).map(|(id, text)| json!({ "id": id, TEXT: text })).collect();
    json!({ "msgtype": "m.text", "body": "When?\n\n1. Friday\n\n2. Saturday\n\n\n(This message is a poll. Please open WhatsApp to vote.)",
        START: { "kind": "org.matrix.msc3381.poll.disclosed", "max_selections": most, "question": { TEXT: "When?" }, "answers": answers } })
}

struct Chat(Store, tempfile::TempDir);

impl Chat {
    fn with(content: Value) -> Chat {
        let dir = tempfile::tempdir().unwrap();
        let st = Store::open(&dir.path().join("i.sqlite")).unwrap();
        st.ensure_room(ROOM, "join").unwrap();
        st.set_room_field(ROOM, "network", Some("whatsapp")).unwrap();
        st.set_room_field(ROOM, "bridge_bot", Some("@bot:x")).unwrap();
        for (id, name) in [("@mia:x", "Mia Berg"), ("@ben:x", "Ben Berg")] {
            st.db.execute("INSERT INTO members (room_id, user_id, display_name, membership) VALUES (?1, ?2, ?3, 'join')", [ROOM, id, name]).unwrap();
        }
        let ev = json!({ "type": "m.room.message", "event_id": "$poll", "sender": "@mia:x", "origin_server_ts": 1000, "content": content });
        st.insert_event(&message_from(ROOM, &ev).unwrap()).unwrap();
        Chat(st, dir)
    }

    fn vote(&self, id: &str, who: &str, ts: i64, answers: &[&str]) {
        let all: Vec<String> = answers.iter().map(|a| a.to_string()).collect();
        let ev = json!({ "type": VOTE, "event_id": id, "sender": who, "origin_server_ts": ts, "content": content("$poll", &all) });
        self.0.insert_vote(&vote_from(ROOM, &ev).unwrap()).unwrap();
    }

    fn end(&self, id: &str, who: &str) {
        let ev = json!({ "type": END, "event_id": id, "sender": who, "origin_server_ts": 9000, "content": { "m.relates_to": { "rel_type": "m.reference", "event_id": "$poll" }, END: {} } });
        self.0.insert_vote(&vote_from(ROOM, &ev).unwrap()).unwrap();
    }

    fn notice(&self, id: &str, about: &str) {
        let n = Event { event_id: id.into(), room_id: ROOM.into(), sender: "@bot:x".into(), ts: 9500, kind: "notice".into(), reply_to: Some(about.into()),
            body: Some("⚠️ Your message was not bridged: not connected".into()), ..Default::default() };
        self.0.insert_event(&n).unwrap();
        self.0.vote_failed(&n).unwrap();
    }

    fn reader(&self, window: bool) -> Reader<'_> {
        Reader { store: &self.0, owner: "@owner:x".into(), blocked: Default::default(), pictures: window }
    }

    /// Who chose each answer.
    fn now(&self) -> Vec<String> {
        let p = self.reader(false).poll_in(ROOM, "$poll").unwrap();
        p["answers"].as_array().unwrap().iter().map(|a| a["by"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).collect()
    }
}

#[test]
fn a_poll_is_read_with_its_answers() {
    let c = Chat::with(start(3, ["a", "b", "c"]));
    let read = |window| c.reader(window).read_chat(ROOM, 50, None, None, None).unwrap()["messages"][0].clone();
    let agent = read(false);
    assert_eq!(agent["text"], "Poll: When?\n1. Friday\n2. Saturday\n3. Sunday evening");
    assert_eq!(agent["poll"], json!({ "question": "When?", "voters": 0, "answers": [
        { "text": "Friday", "votes": 0, "by": [] }, { "text": "Saturday", "votes": 0, "by": [] }, { "text": "Sunday evening", "votes": 0, "by": [] }] }));
    assert_eq!((read(true)["poll"]["most"].clone(), read(true)["poll"]["answers"][2]["id"].clone()), (json!(3), json!("c")));
    // Asked before the chat was made here: whoever had voted is unknown.
    c.0.set_room_flag(ROOM, "created", 1000).unwrap();
    assert!(read(false)["poll"].get("votes_missing").is_none());
    c.0.set_room_flag(ROOM, "created", 1001).unwrap();
    assert_eq!(read(false)["poll"]["votes_missing"], "phone");
    // One that was passed on says so, and someone who only writes like a poll wrote just that.
    let mut on = start(1, ["0", "1", "2"]);
    on["body"] = json!("↷ Forwarded message\nWhen?");
    assert!(from_message(&on).unwrap().as_text("↷ Forwarded message\n").starts_with("↷ Forwarded message\nPoll: When?"));
    let mut typed = start(1, ["0", "1", "2"]);
    typed.as_object_mut().unwrap().remove(START);
    assert_eq!(from_message(&typed), None);
    assert_eq!(from_message(&json!({ START: { "answers": [] } })), None);
    assert_eq!(from_message(&start(0, ["a", "b", "c"])).unwrap().most, 1, "no limit that lets nobody vote");
}

#[test]
fn the_newest_vote_of_each_person_counts() {
    let c = Chat::with(start(3, ["a", "b", "c"]));
    c.vote("$3", "@ben:x", 3000, &["b", "c"]);
    c.vote("$2", "@ben:x", 2000, &["a"]); // history comes backwards
    c.vote("$4", "@owner:x", 4000, &["b", "nobody knows"]);
    assert_eq!(c.now(), ["", "Ben Berg, me", "Ben Berg"]);
    c.vote("$5", "@ben:x", 5000, &[]);
    assert_eq!(c.now(), ["", "me", ""], "an empty one takes it back");
    assert_eq!(c.reader(false).poll_in(ROOM, "$poll").unwrap()["voters"], 1);
    c.0.end_vote("$5").unwrap();
    assert_eq!(c.now(), ["", "Ben Berg, me", "Ben Berg"]);
    c.0.redact("$poll").unwrap();
    let left: i64 = c.0.db.query_row("SELECT (SELECT count(*) FROM votes) + (SELECT count(*) FROM events WHERE poll IS NOT NULL)", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0, "a deleted poll leaves nothing behind");
}

#[test]
fn only_who_asked_can_end_it() {
    let c = Chat::with(start(1, ["0", "1", "2"]));
    let ended = || c.reader(false).poll_in(ROOM, "$poll").unwrap()["ended"] == true;
    c.end("$e1", "@ben:x");
    assert!(!ended());
    c.end("$e2", "@mia:x");
    assert!(ended());
}

#[test]
fn a_vote_that_did_not_arrive_is_taken_out_again() {
    let c = Chat::with(start(1, ["a", "b", "c"]));
    c.vote("$1", "@owner:x", 2000, &["a"]);
    c.vote("$2", "@owner:x", 3000, &["b"]);
    c.notice("$n", "$2");
    assert_eq!(c.now(), ["me", "", ""], "the one before counts again");
    c.vote("$2", "@owner:x", 3000, &["b"]);
    assert_eq!(c.now(), ["me", "", ""], "also when the server says it once more");
    let said: (String, String) = c.0.db.query_row("SELECT body, reply_to FROM events WHERE event_id = '$n'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(said, ("⚠️ Your vote didn’t arrive: not connected".into(), "$poll".into()));
    // In history the notice comes first.
    let c = Chat::with(start(1, ["a", "b", "c"]));
    c.notice("$n", "$2");
    c.vote("$2", "@owner:x", 3000, &["b"]);
    assert_eq!(c.now(), ["", "", ""]);
}

#[test]
fn one_that_was_waited_for_is_a_poll_too() {
    let waits = json!({ "msgtype": "m.notice", "body": "Waiting for this message. This may take a while." });
    let sent = |c: &Chat, id: &str, ts: i64, content: &Value| {
        let ev = json!({ "type": "m.room.message", "event_id": id, "sender": "@mia:x", "origin_server_ts": ts, "content": content });
        c.0.insert_event(&message_from(ROOM, &ev).unwrap()).unwrap()
    };
    let came = json!({ "msgtype": "m.text", "body": "* ", "m.new_content": start(1, ["a", "b", "c"]), "m.relates_to": { "rel_type": "m.replace", "event_id": "$poll" } });
    let c = Chat::with(waits.clone());
    assert_eq!(c.reader(false).poll_in(ROOM, "$poll").unwrap(), Value::Null);
    sent(&c, "$came", 2000, &came);
    // And as history brings it, newest first.
    let back = Chat::with(json!({ "msgtype": "m.text", "body": "Hi" }));
    back.0.db.execute("DELETE FROM events", []).unwrap();
    sent(&back, "$came", 2000, &came);
    sent(&back, "$poll", 1000, &waits);
    for c in [c, back] {
        c.vote("$1", "@ben:x", 3000, &["b"]);
        assert_eq!(c.now(), ["", "Ben Berg", ""]);
        let m = c.reader(false).read_chat(ROOM, 9, None, None, None).unwrap()["messages"].clone();
        assert_eq!((m.as_array().unwrap().len(), &m[0]["text"], &m[0]["poll"]["question"], &m[0]["missing"]), (1, &json!("Poll: When?\n1. Friday\n2. Saturday\n3. Sunday evening"), &json!("When?"), &Value::Null));
    }
}

#[test]
fn a_deleted_poll_keeps_no_votes_in_any_order() {
    let c = Chat::with(start(1, ["a", "b", "c"]));
    let votes = || c.0.db.query_row("SELECT count(*) FROM votes", [], |r| r.get::<_, i64>(0)).unwrap();
    c.0.redact("$poll").unwrap();
    c.vote("$1", "@ben:x", 2000, &["a"]);
    assert_eq!(votes(), 0);
    // History: the votes first, then that it is gone.
    c.0.db.execute("DELETE FROM events", []).unwrap();
    c.vote("$1", "@ben:x", 2000, &["a"]);
    assert_eq!(votes(), 1);
    let gone = json!({ "type": "m.room.message", "event_id": "$poll", "sender": "@mia:x", "origin_server_ts": 1000, "content": {}, "unsigned": { "redacted_because": {} } });
    c.0.insert_event(&message_from(ROOM, &gone).unwrap()).unwrap();
    assert_eq!(votes(), 0);
}

#[test]
fn nobody_else_is_me() {
    let c = Chat::with(start(3, ["a", "b", "c"]));
    c.0.db.execute("UPDATE members SET display_name = ' me' WHERE user_id = '@ben:x'", []).unwrap();
    c.vote("$1", "@ben:x", 2000, &["a"]);
    c.vote("$2", "@owner:x", 3000, &["a"]);
    assert_eq!(c.now()[0], "“me”, me");
}

/// A server that takes one request and says what it was asked.
fn server() -> (Client, std::thread::JoinHandle<String>) {
    breaks_off(0)
}

/// One that takes this many more before it and says nothing.
fn breaks_off(times: usize) -> (Client, std::thread::JoinHandle<String>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let client = Client::new(&format!("http://{}", l.local_addr().unwrap()), "token");
    let asked = std::thread::spawn(move || {
        let takes = || {
            let (mut conn, _) = l.accept().unwrap();
            let (mut all, mut part) = (String::new(), [0; 4096]);
            while !all.contains("}}") {
                let n = conn.read(&mut part).unwrap();
                all.push_str(&String::from_utf8_lossy(&part[..n]));
            }
            (conn, all)
        };
        let before: Vec<String> = (0..times).map(|_| takes().1).collect();
        let (mut conn, all) = takes();
        assert!(before.iter().all(|one| *one == all), "the same again, under the same number");
        let body = r#"{"event_id":"$mine"}"#;
        write!(conn, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        all
    });
    (client, asked)
}

#[test]
fn voting_sends_all_that_is_chosen_and_shows_it_at_once() {
    let c = Chat::with(start(2, ["a", "b", "c"]));
    let (client, asked) = server();
    let can = |_: &str| Ok(());
    let v = Voting { store: &c.0, client: &client, owner: "@owner:x", ready: &can };
    let pick = |all: &[&str]| all.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    assert!(v.vote(ROOM, "$poll", &pick(&["a", "b", "c"])).is_err(), "more than it takes");
    assert!(v.vote(ROOM, "$poll", &pick(&["z"])).is_err(), "not one of its answers");
    assert!(v.vote(ROOM, "$other", &pick(&["a"])).is_err());
    assert!(Voting { ready: &|_| bail!("log in first"), ..v }.vote(ROOM, "$poll", &pick(&["a"])).is_err());
    // While its bridge is being ended nobody gets a vote, and before that it gets time for it.
    std::fs::create_dir_all(c.1.path().join("bridges/whatsapp")).unwrap();
    let ends = at_the_bridge(c.1.path(), "whatsapp", For::One).unwrap();
    let why = Voting { store: &c.0, client: &client, owner: "@owner:x", ready: &can }.vote(ROOM, "$poll", &pick(&["a"])).unwrap_err();
    assert!(ends.is_some() && why.is::<Away>() && c.now() == ["", "", ""]);
    drop(ends);
    let v = Voting { store: &c.0, client: &client, owner: "@owner:x", ready: &can };
    v.vote(ROOM, "$poll", &pick(&["c", "a"])).unwrap();
    assert_eq!(c.now(), ["me", "", "me"]);
    assert_eq!(since(c.1.path(), "whatsapp", 0)[0].event.as_deref(), Some("$mine"));
    let asked = asked.join().unwrap();
    assert!(asked.starts_with("PUT /_matrix/client/v3/rooms/") && asked.contains("/send/org.matrix.msc3381.poll.response/app"));
    let sent: Value = serde_json::from_str(&asked[asked.find("\r\n\r\n").unwrap() + 4..]).unwrap();
    assert_eq!(sent, json!({ "m.relates_to": { "rel_type": "m.reference", "event_id": "$poll" }, VOTE: { "answers": ["a", "c"] } }));
    c.end("$e", "@mia:x");
    assert!(v.vote(ROOM, "$poll", &[]).unwrap_err().to_string().contains("poll-over"));
    c.0.set_room_field(ROOM, "network", Some("linkedin")).unwrap();
    assert!(v.vote(ROOM, "$poll", &[]).is_err());
}

#[test]
fn a_vote_whose_answer_got_lost_is_not_said_to_be_lost() {
    let c = Chat::with(start(2, ["a", "b", "c"]));
    let can = |_: &str| Ok(());
    let (client, asked) = breaks_off(2);
    Voting { store: &c.0, client: &client, owner: "@owner:x", ready: &can }.vote(ROOM, "$poll", &["a".into()]).unwrap();
    asked.join().unwrap();
    assert_eq!(c.now(), ["me", "", ""]);

    // It had the vote, and then it is gone for good.
    for (answers, says) in [(vec!["b".to_string()], "⚠️ Your vote may not have arrived: "), (vec![], "⚠️ Your vote may not have been taken back: ")] {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", l.local_addr().unwrap()), "token");
        let took = std::thread::spawn(move || l.accept().unwrap().0.read(&mut [0; 4096]).unwrap());
        let e = Voting { store: &c.0, client: &client, owner: "@owner:x", ready: &can }.vote(ROOM, "$poll", &answers).unwrap_err().to_string();
        assert!(took.join().unwrap() > 0 && e.starts_with(says), "{e}");
    }
    assert_eq!(c.now(), ["me", "", ""], "as far as anybody knows");
}
