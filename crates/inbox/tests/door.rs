//! `docs/door.md`, line by line, with the real programs: `inbox door`, and `inbox index`,
//! which sends while no window is open. The server is made up, and so is the bridge.
//! Every order of the steps is gone through elsewhere (outbox/every_order.rs).

mod corvy;

use corvy::{until, Corvy, Program, SmallDisk, ADA, BEN, HELLO};
use inbox::outbox::{Out, Outbox, Packed, Way, PACE};
use inbox::programs::checksum;
use inbox::shelf::Shelf;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// What a program has made for itself.
const KEY: &str = "5a11ad0000000000000000000000000000000000000000000000000000000001";
const OTHER: &str = "5a11ad0000000000000000000000000000000000000000000000000000000002";

struct Door {
    program: Program,
    lines: Receiver<Value>,
    /// What came by itself while it waited for an answer.
    news: Vec<Value>,
    /// The newest state that came of each.
    newest: BTreeMap<String, i64>,
    /// All of it, for when a test fails.
    all: Vec<String>,
    n: u64,
}

impl Door {
    fn of(corvy: &Corvy) -> Door {
        Door::from(corvy.program("door"))
    }

    fn from(mut program: std::process::Command) -> Door {
        let mut program = program.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (tell, lines) = channel();
        let out = BufReader::new(program.stdout.take().unwrap());
        std::thread::spawn(move || out.lines().map_while(Result::ok).all(|line| tell.send(serde_json::from_str(&line).expect("each line is JSON")).is_ok()));
        Door { program: Program(program), lines, news: vec![], newest: BTreeMap::new(), all: vec![], n: 0 }
    }

    /// With a key that may write. Says what it hears first, too.
    #[track_caller]
    fn with(corvy: &Corvy, key: &str) -> Door {
        Door::of(corvy).enters(key)
    }

    #[track_caller]
    fn enters(self, key: &str) -> Door {
        let mut door = self;
        door.says(json!({ "hello": 1, "key": key }));
        let hello = door.hears();
        assert_eq!(hello["agent"], false, "{hello}");
        door
    }

    fn says(&mut self, line: Value) {
        self.writes(&line.to_string());
    }

    fn writes(&mut self, line: &str) {
        writeln!(self.program.0.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    #[track_caller]
    fn hears(&mut self) -> Value {
        let Ok(heard) = self.lines.recv_timeout(Duration::from_secs(30)) else { panic!("it says nothing more after\n{}", self.all.join("\n")) };
        self.all.push(heard.to_string());
        if let (true, Some(id), Some(v)) = (heard["n"].is_null(), heard["is"]["id"].as_str(), heard["is"]["v"].as_i64()) {
            let before = self.newest.insert(id.into(), v);
            assert!(before.is_none_or(|before| before < v), "each state comes once by itself: {heard}");
        }
        heard
    }

    /// Nothing more comes: it has ended by itself.
    #[track_caller]
    fn is_over(&mut self) {
        assert_eq!(self.lines.recv_timeout(Duration::from_secs(30)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
        assert!(self.program.0.wait().unwrap().success());
    }

    #[track_caller]
    fn asks(&mut self, mut line: Value) -> Value {
        self.n += 1;
        line["n"] = self.n.into();
        self.says(line);
        loop {
            let mut heard = self.hears();
            if heard["n"] == self.n {
                heard.as_object_mut().unwrap().remove("n");
                return heard;
            }
            assert!(heard["n"].is_null(), "one answer each: {heard}");
            self.news.push(heard);
        }
    }

    #[track_caller]
    fn is(&mut self, line: Value) -> Value {
        let heard = self.asks(line);
        assert!(heard["is"].is_object(), "{heard}");
        heard["is"].clone()
    }

    #[track_caller]
    fn no(&mut self, line: Value) -> String {
        let heard = self.asks(line);
        assert!(heard["why"].as_str().is_some_and(|why| why.ends_with('.') && !why.contains('\n')), "a whole sentence: {heard}");
        heard["no"].as_str().unwrap_or_else(|| panic!("{heard}")).into()
    }

    /// What comes by itself about this one, until it is that.
    #[track_caller]
    fn until(&mut self, id: &str, state: &str) -> Value {
        loop {
            let news = if self.news.is_empty() { self.hears() } else { self.news.remove(0) };
            assert!(news["n"].is_null() && news["is"].is_object(), "{news}");
            if news["is"]["id"] == id && news["is"]["state"] == state {
                return news["is"].clone();
            }
        }
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

fn number(n: &str) -> String {
    format!("made-up-number-{n}")
}

fn text(n: &str, chat: &str) -> Value {
    json!({ "do": "send", "id": number(n), "chat_id": chat, "text": format!("Hi {n}"), "at": 1_798_700_000_000_i64 })
}

fn react(n: &str, chat: &str, to: &str, emoji: &str, on: bool) -> Value {
    json!({ "do": "react", "id": number(n), "chat_id": chat, "event_id": to, "emoji": emoji, "on": on })
}

fn of(what: &str, n: &str) -> Value {
    json!({ "do": what, "id": number(n) })
}

/// The user says yes or no in the window.
fn decides(corvy: &Corvy, key: &str, yes: bool) {
    assert!(corvy.shelf.decides(&checksum(key), yes).unwrap());
}

/// This program may write, without a word.
fn lets_in(corvy: &Corvy, key: &str, name: &str) {
    corvy.shelf.programs(|all| inbox::programs::asks(all, &checksum(key), name, now())).unwrap();
    decides(corvy, key, true);
}

/// The index knows the chats, and nobody sends yet.
fn with_chats() -> Corvy {
    let corvy = Corvy::new();
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    corvy
}

/// One program may write there.
fn with_phone() -> (Corvy, Door) {
    let corvy = with_chats();
    lets_in(&corvy, KEY, "Phone");
    let door = Door::with(&corvy, KEY);
    (corvy, door)
}

fn waiting(corvy: &Corvy, chat: &str) -> Vec<Out> {
    corvy.shelf.all().unwrap().into_iter().find(|(of, _)| of == chat).map(|(_, lies)| lies.outs).unwrap_or_default()
}

/// Corvy's window, as far as it is needed here. It never sends.
struct Window;

impl Way for Window {
    fn pack(&self, _: &str, _: &Out) -> anyhow::Result<Packed> { unreachable!() }
    fn send(&self, _: &str, _: &Out, _: &Value) -> anyhow::Result<String> { unreachable!() }
    fn still(&self, _: &str, _: &str, _: &str) -> bool { false }
    fn done(&self, _: &str, _: bool) {}
    fn note(&self, _: &str, _: bool) {}
    fn tell(&self, _: &Value) {}
}

fn window(corvy: &Corvy) -> Arc<Outbox> {
    Outbox::open(Shelf::new(corvy.folder().join("outbox.sqlite")), Box::new(Window), PACE)
}

// --- who is at the door ---

#[test]
fn a_program_asks_once_and_the_yes_is_for_its_key() {
    let corvy = Corvy::new();
    let mut door = Door::of(&corvy);
    door.says(json!({ "hello": 1, "ask": "Phone", "key": KEY, "something": "new" }));
    assert_eq!(door.hears(), json!({ "ask": "waits", "in": "window" }));
    // Whoever hands in something now hears that nobody has said yes.
    assert_eq!(door.no(text("1", ADA)), "asked");
    let another = |line: Value| { let mut other = Door::of(&corvy); other.says(line); let no = other.hears()["no"].clone(); other.is_over(); no };
    assert_eq!(another(json!({ "hello": 1, "key": KEY })), "asked");
    assert_eq!(another(json!({ "hello": 1, "ask": "Watch", "key": OTHER })), "asked", "one question at a time");
    decides(&corvy, KEY, true);
    let hello = door.hears();
    assert_eq!(hello, json!({ "hello": 1, "as": "Phone", "agent": false, "can": ["send", "react", "file", "again", "take_back", "seen", "revoke", "settings", "set", "put", "read", "get", "accounts"], "most": { "text": 30000 } }));
    // From then on without asking, and asking does no harm.
    Door::with(&corvy, KEY);
    let mut door = Door::of(&corvy);
    door.says(json!({ "hello": 1, "ask": "Another name", "key": KEY }));
    assert_eq!(door.hears()["as"], "Phone");
    let kept = std::fs::read(corvy.folder().join("outbox.sqlite")).unwrap();
    let wal = std::fs::read(corvy.folder().join("outbox.sqlite-wal")).unwrap_or_default();
    let has = |bytes: &[u8]| bytes.windows(KEY.len()).any(|part| part == KEY.as_bytes());
    assert!(!has(&kept) && !has(&wal), "Corvy keeps a checksum only");
}

#[test]
fn a_no_holds_for_the_name_and_silence_is_none() {
    let corvy = Corvy::new();
    let asks = |name: &str, key: &str| { let mut door = Door::of(&corvy); door.says(json!({ "hello": 1, "ask": name, "key": key })); door };
    let mut door = asks("Phone", KEY);
    door.hears();
    decides(&corvy, KEY, false);
    assert_eq!(door.hears()["no"], "denied");
    door.is_over();
    for (name, key) in [("Phone", KEY), ("PHONE", OTHER)] {
        let mut door = asks(name, key);
        assert_eq!(door.hears()["no"], "denied", "nobody is asked again");
        door.is_over();
    }
    // In the settings the user can still say yes, to the key that came last.
    assert!(!corvy.shelf.decides(&checksum(KEY), true).unwrap());
    decides(&corvy, OTHER, true);
    Door::with(&corvy, OTHER);

    // Ten minutes go by, all but a moment.
    let earlier = |by: i64| corvy.shelf.programs(|all| all.iter_mut().filter(|p| p.name == "Watch").for_each(|p| p.asked -= by)).unwrap();
    asks("Watch", KEY).hears();
    earlier(599_000);
    let mut door = asks("Watch", KEY);
    assert_eq!(door.hears()["in"], "window");
    assert_eq!(door.hears()["no"], "nobody");
    door.is_over();
    assert_eq!(asks("Watch", KEY).hears()["in"], "settings");
    earlier(24 * 3_600_000);
    assert_eq!(asks("Watch", KEY).hears()["in"], "window", "a day later it may ask once more");
}

#[test]
fn a_wrong_key_is_nobody_and_no_key_an_agent() {
    let corvy = with_chats();
    let first = |line: &str| { let mut door = Door::of(&corvy); door.writes(line); (door.hears(), door) };
    let (no, mut door) = first(&json!({ "hello": 1, "key": KEY }).to_string());
    assert_eq!((no["no"].as_str(), &no["n"]), (Some("key"), &Value::Null));
    door.is_over();
    for bad in [json!({ "hello": 1, "key": "abc" }), json!({ "hello": 1, "key": KEY.to_uppercase() }), json!({ "hello": 1, "key": 5 }),
        json!({ "hello": 1, "key": KEY, "ask": "two\nlines" }), json!({ "hello": 1, "key": KEY, "ask": "" }), json!({ "n": 1, "do": "send" }), json!([1])] {
        let (no, mut door) = first(&bad.to_string());
        assert_eq!(no["no"], "bad", "{bad}");
        door.is_over();
    }
    assert_eq!(first("not JSON").0["no"], "bad");
    let (hello, mut door) = first(r#"{"hello":1}"#);
    assert_eq!((&hello["agent"], &hello["can"]), (&true.into(), &json!([])));
    // Until the user has said what agents may.
    assert_eq!(door.no(text("1", ADA)), "not_here");
    assert_eq!(door.no(react("2", ADA, HELLO, "👍", true)), "not_here");
    assert_eq!(door.no(json!({ "do": "revoke" })), "unknown");
    assert!(waiting(&corvy, ADA).is_empty());
}

#[test]
fn when_a_key_ends_open_doors_close_and_nothing_goes_any_more() {
    let (corvy, mut door) = with_phone();
    let mut second = Door::with(&corvy, KEY);
    for line in [text("1", ADA), react("2", ADA, HELLO, "👍", true), text("3", BEN)] {
        assert_eq!(door.is(line)["state"], "waits");
    }
    // It isn't ended while that can't be written down.
    let db = rusqlite::Connection::open(corvy.folder().join("outbox.sqlite")).unwrap();
    db.pragma_update(None, "user_version", 99).unwrap();
    assert_eq!(door.no(json!({ "do": "revoke" })), "later");
    db.pragma_update(None, "user_version", 1).unwrap();
    assert_eq!(door.asks(json!({ "do": "revoke" })), json!({ "ok": {} }));
    door.is_over();
    loop {
        let heard = second.hears();
        if heard["is"].is_null() {
            assert_eq!((heard["no"].as_str(), &heard["n"]), (Some("key"), &Value::Null));
            break;
        }
    }
    second.is_over();
    let mut door = Door::of(&corvy);
    door.says(json!({ "hello": 1, "ask": "Phone", "key": KEY }));
    assert_eq!(door.hears()["no"], "key", "an ended key stays ended");

    // Somebody sends, and it isn't that.
    let _service = corvy.service();
    lets_in(&corvy, OTHER, "phone");
    let mut door = Door::with(&corvy, OTHER);
    assert_eq!(door.until(&number("2"), "gone")["unsure"], Value::Null);
    door.until(&number("1"), "asks");
    door.until(&number("3"), "asks");
    door.is(text("4", ADA));
    door.until(&number("4"), "sent");
    assert_eq!(corvy.server.got(), ["Hi 4"]);
    // The new key can take them back, and not send them.
    assert_eq!(door.no(of("again", "1")), "locked");
    assert_eq!(door.is(text("1", ADA))["state"], "asks", "the same number changes nothing");
    assert_eq!(door.is(of("take_back", "1"))["state"], "gone");
    // Only the user can, in the window.
    window(&corvy).again(BEN, &number("3"), false);
    door.until(&number("3"), "sent");
    assert_eq!(corvy.server.got(), ["Hi 4", "Hi 3"]);
}

/// The next file knows no keys and no numbers. So the program asks anew, and hands in again
/// what it has heard no end of. Also what has gone: the server knows that number.
#[test]
fn if_the_file_breaks_the_program_hands_in_again_and_nothing_arrives_twice() {
    let (corvy, mut door) = with_phone();
    let service = corvy.service();
    door.is(text("1", ADA));
    door.until(&number("1"), "sent");
    drop(service);
    for n in ["2", "3"] {
        assert_eq!(door.is(text(n, ADA))["state"], "waits");
    }
    for name in ["outbox.sqlite", "outbox.sqlite-wal"] {
        let file = corvy.folder().join(name);
        let size = std::fs::metadata(&file).map_or(0, |is| is.len());
        std::fs::write(file, "broken! ".repeat(size as usize / 8)).unwrap();
    }
    // What the door has read already it may still know. Who starts now finds out in any case.
    let _service = corvy.service();
    while door.hears()["no"] != "key" {}
    door.is_over();
    let mut door = Door::of(&corvy);
    door.says(json!({ "hello": 1, "key": KEY }));
    assert_eq!(door.hears()["no"], "key");
    lets_in(&corvy, OTHER, "Phone");
    let mut door = Door::with(&corvy, OTHER);
    for n in ["1", "2", "3"] {
        door.is(text(n, ADA));
    }
    for n in ["1", "2", "3"] {
        door.until(&number(n), "sent");
    }
    assert_eq!(corvy.server.got(), ["Hi 1", "Hi 2", "Hi 3"]);
}

// --- handing in ---

#[test]
fn what_is_handed_in_goes_once_and_in_its_order() {
    let (corvy, mut door) = with_phone();
    corvy.shelf.keep(ADA, "half a sentence".into(), None).unwrap();
    let mut first = text("1", ADA);
    (first["text"], first["reply_to"], first["new"]) = ("  Hi 1\n".into(), HELLO.into(), json!({ "in": "a later version" }));
    assert_eq!(door.is(first.clone()), json!({ "id": number("1"), "v": 1, "state": "waits" }));
    let ids: Vec<String> = (2..8).map(|n| n.to_string()).collect();
    for n in &ids {
        assert_eq!(door.is(text(n, if n == "5" { BEN } else { ADA }))["state"], "waits");
    }
    // Killed at any time: the same again changes nothing.
    drop(door);
    let _service = corvy.service();
    let mut door = Door::with(&corvy, KEY);
    door.is(first.clone());
    for n in &ids {
        door.is(text(n, if n == "5" { BEN } else { ADA }));
    }
    until("all have gone", || corvy.server.got().len() == 7);
    let sent = loop {
        let is = door.is(first.clone());
        if is["state"] == "sent" { break is }
    };
    assert_eq!(sent["event_id"], format!("${}", number("1")));
    assert_eq!(door.is(first.clone()), sent, "it stays known for good");
    let in_ada: Vec<String> = corvy.server.got().into_iter().filter(|text| text != "Hi 5").collect();
    assert_eq!(in_ada, ["Hi 1", "Hi 2", "Hi 3", "Hi 4", "Hi 6", "Hi 7"]);
    let (_, event) = corvy.server.seen().events.iter().find(|(_, event)| event["content"]["body"] == "Hi 1").cloned().unwrap();
    assert_eq!(event["content"]["m.relates_to"]["m.in_reply_to"]["event_id"], HELLO);
    assert_eq!(corvy.shelf.all().unwrap().into_iter().find(|(chat, _)| chat == ADA).unwrap().1.field.text, "half a sentence", "what the user is writing stays");
    // This number is that message.
    let changed = |name: &str, to: Value| { let mut line = first.clone(); line[name] = to; line };
    for other in [changed("text", "Something else".into()), changed("chat_id", BEN.into()), changed("reply_to", Value::Null)] {
        assert_eq!(door.no(other), "taken");
    }
    assert_eq!(door.is(changed("at", 5.into())), sent, "when it was written isn't part of it");
    lets_in(&corvy, OTHER, "Watch");
    let mut watch = Door::with(&corvy, OTHER);
    assert_eq!(watch.no(first), "taken");
    assert_eq!((watch.no(of("again", "1")), watch.no(of("take_back", "1"))), ("no_message".into(), "no_message".into()));
    assert_eq!((door.no(of("again", "1")), door.no(of("take_back", "1"))), ("too_late".into(), "too_late".into()));
}

#[test]
fn a_locked_chat_is_not_there_for_another_program() {
    let (corvy, mut door) = with_phone();
    let index = inbox::store::Store::open(&corvy.folder().join("index.sqlite")).unwrap();
    index.lock(ADA, true).unwrap();
    for line in [text("1", ADA), react("1", ADA, HELLO, "👍", true), json!({ "do": "put", "chat_id": ADA, "how": "pin" }), json!({ "do": "read", "chat_id": ADA, "event_id": HELLO })] {
        assert_eq!(door.no(line.clone()), "no_chat", "{line}");
    }
    door.is(text("2", BEN));
    index.lock(ADA, false).unwrap();
    door.is(text("3", ADA));
}

#[test]
fn what_cant_be_taken_over_says_why() {
    let (corvy, mut door) = with_phone();
    let with = |name: &str, to: Value| { let mut line = text("1", ADA); line[name] = to; line };
    let long = |bytes: usize| "ä".repeat(bytes / 2);
    for (line, no) in [
        (with("chat_id", "!nobody:x".into()), "no_chat"),
        (with("reply_to", "$nothing".into()), "no_message"),
        (with("text", long(30_002).into()), "too_long"),
        (with("text", " \n".into()), "bad"),
        (with("text", Value::Null), "bad"),
        (with("chat_id", Value::Null), "bad"),
        (with("id", "short".into()), "bad"),
        (with("id", "a number with spaces".into()), "bad"),
        (with("do", "fly".into()), "unknown"),
        (react("1", ADA, "$nothing", "👍", true), "no_message"),
        (react("1", ADA, HELLO, "Hi", true), "bad"),
        (react("1", BEN, HELLO, "👍", true), "no_message"),
        (of("again", "1"), "no_message"),
        (of("take_back", "9"), "no_message"),
        (json!({ "do": "again" }), "bad"),
        (json!({ "do": "seen" }), "bad"),
    ] {
        assert_eq!(door.no(line.clone()), no, "{}", line.to_string().chars().take(200).collect::<String>());
    }
    // Ben's network has no reactions.
    corvy.server.seen().events.push((BEN.into(), json!({ "type": "m.room.message", "event_id": "$ben", "sender": "@ben:x", "origin_server_ts": 1_798_000_000_000_i64, "content": { "msgtype": "m.text", "body": "Hello" } })));
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    assert_eq!(door.no(react("1", BEN, "$ben", "👍", true)), "not_here");
    // What can't be read has no number, and what has none gets no answer.
    door.writes("{\"n\":1,");
    door.writes(&format!("{{\"n\":1,\"do\":\"send\",\"text\":\"{}\"}}", "x".repeat(1 << 20)));
    door.says(json!({ "something": "new" }));
    door.writes("");
    for _ in 0..2 {
        let no = door.hears();
        assert_eq!((no["no"].as_str(), &no["n"]), (Some("bad"), &Value::Null));
    }
    // None of it has used up the number. The longest goes.
    assert_eq!(door.is(with("text", long(30_000).into()))["state"], "waits");
    assert_eq!(waiting(&corvy, ADA).len(), 1);
}

/// Whatever a program says about the time: the window has to draw it.
#[test]
fn a_time_that_cant_be_is_now() {
    let (corvy, mut door) = with_phone();
    let before = now();
    for (n, at) in [json!(i64::MIN), json!(-1), json!(0), json!(before / 1000), json!(i64::MAX), json!(before + 3_600_000), json!("yesterday"), json!(1.5)].into_iter().enumerate() {
        let mut line = text(&format!("{n}"), ADA);
        line["at"] = at;
        door.is(line);
    }
    let mut line = text("earlier", ADA);
    line["at"] = (before - 60_000).into();
    door.is(line);
    let mut ats: Vec<i64> = waiting(&corvy, ADA).iter().map(|o| o.at).collect();
    assert_eq!(ats.pop(), Some(before - 60_000));
    assert!(ats.len() == 8 && ats.iter().all(|at| (before..=now()).contains(at)), "{ats:?}");
}

#[test]
fn a_reaction_comes_and_goes() {
    let (corvy, mut door) = with_phone();
    let _service = corvy.service();
    door.is(react("1", ADA, HELLO, "👍", true));
    let sent = door.until(&number("1"), "sent");
    assert_eq!(sent["event_id"], format!("${}", number("1")));
    door.is(react("2", ADA, HELLO, "👍", false));
    door.until(&number("2"), "sent");
    // To what has just been sent, and isn't in the index yet, too.
    door.is(text("3", ADA));
    let to = door.until(&number("3"), "sent")["event_id"].as_str().unwrap().to_string();
    door.is(react("4", ADA, &to, "🎉", true));
    door.until(&number("4"), "sent");
    let events: Vec<(String, String)> = corvy.server.seen().events[1..].iter().map(|(_, event)| {
        let what = [&event["redacts"], &event["content"]["m.relates_to"]["key"], &event["content"]["body"]].into_iter().find_map(Value::as_str).unwrap();
        (event["type"].as_str().unwrap().into(), what.into())
    }).collect();
    let is = |kind: &str, what: &str| (kind.to_string(), what.to_string());
    assert_eq!(events, [is("m.reaction", "👍"), is("m.room.redaction", &format!("${}", number("1"))), is("m.room.message", "Hi 3"), is("m.reaction", "🎉")]);
    assert_eq!(door.no(react("4", ADA, &to, "👍", true)), "taken");
    // Taking back what isn't there is done already.
    door.is(react("5", ADA, HELLO, "👍", false));
    assert_eq!(door.until(&number("5"), "sent")["event_id"], Value::Null);
}

#[test]
fn after_later_the_order_in_a_chat_holds() {
    let (corvy, mut door) = with_phone();
    let db = rusqlite::Connection::open(corvy.folder().join("outbox.sqlite")).unwrap();
    let newer = |newer: bool| db.pragma_update(None, "user_version", if newer { 99 } else { 1 }).unwrap();
    newer(true);
    assert_eq!((door.no(text("1", ADA)), door.no(text("2", ADA)), door.no(of("take_back", "9"))), ("later".into(), "later".into(), "later".into()));
    newer(false);
    assert_eq!(door.no(text("3", ADA)), "later", "one before it isn't there yet");
    assert_eq!(door.is(text("4", BEN))["state"], "waits", "that is about one chat");
    assert_eq!(door.no(text("2", ADA)), "later");
    door.is(text("1", ADA));
    assert_eq!(door.no(text("3", ADA)), "later", "2 comes next");
    // Whoever takes that back lets the others go on.
    assert_eq!(door.no(of("take_back", "2")), "no_message");
    door.is(text("3", ADA));
    assert_eq!(waiting(&corvy, ADA).iter().map(|out| out.text.as_str()).collect::<Vec<_>>(), ["Hi 1", "Hi 3"]);
    // The door knows it for one conversation.
    newer(true);
    assert_eq!(door.no(text("5", ADA)), "later");
    newer(false);
    assert_eq!(Door::with(&corvy, KEY).is(text("6", ADA))["state"], "waits");
}

// --- what becomes of it ---

#[test]
fn what_waits_says_why_and_can_be_taken_back() {
    let (corvy, mut door) = with_phone();
    // Nobody is at the server's place.
    let owner = |at: &str, token: &str| std::fs::write(corvy.folder().join("owner.json"), json!({ "homeserver": at, "user_id": "@owner:x", "access_token": token }).to_string()).unwrap();
    owner("http://127.0.0.1:1", "made-up");
    let service = corvy.service();
    door.is(text("1", ADA));
    let why = loop {
        let is = door.until(&number("1"), "waits");
        if is["code"] == "away" { break is["why"].as_str().unwrap().to_string() }
    };
    assert!(why.ends_with('.'), "{why}");
    // As long as nobody is there who can send it, it gets older.
    drop(service);
    door.is(text("0", BEN));
    let out = corvy.shelf.all().unwrap().into_iter().find(|(chat, _)| chat == BEN).unwrap().1.outs.remove(0);
    assert!(out.came.is_some_and(|came| (now() - came) < 60_000) && out.here.is_none());
    door.is(of("take_back", "0"));
    // When that was isn't for its program to say.
    let mut line = text("00", BEN);
    line["came"] = json!([now() - 9_000_000, { "boot": 0, "up": 0 }]);
    door.is(line);
    assert!(waiting(&corvy, BEN)[0].came.is_some_and(|came| (now() - came).abs() < 60_000));
    door.is(of("take_back", "00"));
    let service = corvy.service();
    // Not in the very moment in which it is tried.
    let gone = loop {
        let heard = door.asks(of("take_back", "1"));
        if heard["no"] != "too_late" { break heard }
    };
    assert_eq!(gone["is"]["state"], "gone");
    assert_eq!(door.is(text("1", ADA))["state"], "gone", "it doesn't come back");
    // The window takes one back.
    door.is(text("2", ADA));
    let window = window(&corvy);
    until("it is taken back", || window.take_back(ADA, &number("2"), "Hi 2").is_ok());
    assert_eq!(door.until(&number("2"), "gone")["unsure"], Value::Null);
    drop(service);

    // It is out, and the answer doesn't come.
    owner(&corvy.server.at, "made-up");
    corvy.server.hangs(true);
    door.is(text("3", ADA));
    let service = corvy.service();
    until("it is asked", || !corvy.server.seen().asked.is_empty());
    assert_eq!(door.no(of("take_back", "3")), "too_late");
    // Corvy ends meanwhile, and is set up anew: nobody can know whether it arrived.
    drop(service);
    corvy.server.hangs(false);
    owner(&corvy.server.at, "another");
    let _service = corvy.service();
    let is = door.until(&number("3"), "failed");
    // The index finds it by its number, if the server still says that.
    assert!(matches!(is["code"].as_str(), Some("login")) && is["unsure"] == true && is["again"] == true, "{is}");
}

#[test]
fn what_failed_stands_there_until_somebody_decides() {
    let (corvy, mut door) = with_phone();
    corvy.server.seen().refuses = Some("No messages here");
    let _service = corvy.service();
    door.is(text("1", ADA));
    let is = door.until(&number("1"), "failed");
    assert_eq!((is["code"].as_str(), &is["again"], &is["unsure"]), (Some("refused"), &true.into(), &Value::Null), "{is}");
    corvy.server.seen().refuses = None;
    assert_eq!(door.is(of("again", "1"))["state"], "waits");
    door.until(&number("1"), "sent");
    drop(_service);

    // The Mac slept, or Corvy was closed. What the user wrote stays where it is.
    door.is(text("2", ADA));
    door.is(text("3", ADA));
    let old = now() - 700_000;
    corvy.shelf.change(ADA, &[], |lies| {
        lies.outs.iter_mut().for_each(|out| out.came = Some(old));
        lies.outs.insert(0, Out { id: "the-users-own".into(), text: "Hi from me".into(), at: old, ..Default::default() });
    }).unwrap();
    let _service = corvy.service();
    for n in ["2", "3"] {
        assert_eq!(door.until(&number(n), "failed")["code"], "late");
    }
    door.is(of("again", "3"));
    door.until(&number("2"), "sent");
    door.until(&number("3"), "sent");
    assert_eq!(corvy.server.got(), ["Hi 1", "Hi 2", "Hi 3"]);
    assert_eq!(waiting(&corvy, ADA).iter().map(|out| out.id.as_str()).collect::<Vec<_>>(), ["the-users-own"]);
}

#[test]
fn a_network_without_login_says_so() {
    let (corvy, mut door) = with_phone();
    // The bridges have the ports after the server's; WhatsApp is the second.
    let bridge = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(corvy.folder().join("port"), (bridge.local_addr().unwrap().port() - 2).to_string()).unwrap();
    std::fs::write(corvy.folder().join("provisioning-whatsapp"), "made-up").unwrap();
    corvy.server.listens(bridge);
    corvy.server.seen().login = Some("BAD_CREDENTIALS");
    let _service = corvy.service();
    door.is(text("1", ADA));
    let is = door.until(&number("1"), "failed");
    assert_eq!((is["code"].as_str(), is["why"].as_str()), (Some("logged_out"), Some("WhatsApp is logged out. Connect it again first.")), "{is}");
    door.is(react("2", ADA, HELLO, "👍", true));
    assert_eq!(door.until(&number("2"), "failed")["code"], "logged_out");
    // The bridge isn't there at all: a message waits for it at the server, a reaction would be lost.
    corvy.server.seen().login = None;
    door.is(of("again", "2"));
    assert_eq!(door.until(&number("2"), "failed")["code"], "away");
    corvy.server.seen().login = Some("CONNECTED");
    door.is(of("again", "1"));
    door.is(of("again", "2"));
    door.until(&number("1"), "sent");
    door.until(&number("2"), "sent");
    assert_eq!(corvy.server.seen().events.len(), 3);
}

#[test]
fn a_program_hears_which_accounts_are_connected_and_waits_for_no_bridge() {
    let (corvy, mut door) = with_phone();
    assert_eq!(door.asks(json!({ "do": "accounts" })), json!({ "ok": { "accounts": [] } }), "none is installed");
    for network in ["whatsapp", "signal"] {
        std::fs::write(corvy.folder().join(format!("org.local-inbox-none.mautrix-{network}.plist")), "").unwrap();
    }
    // Signal has never been connected. WhatsApp's bridge is the second after the server.
    let bridge = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::fs::write(corvy.folder().join("port"), (bridge.local_addr().unwrap().port() - 2).to_string()).unwrap();
    std::fs::write(corvy.folder().join("provisioning-whatsapp"), "made-up").unwrap();
    let hangs = bridge.try_clone().unwrap();
    let (n, m) = (71, 72);
    door.says(json!({ "n": n, "do": "accounts" }));
    door.says(json!({ "n": m, "do": "settings" }));
    let first = door.hears();
    assert!(first["n"] == m && first["ok"]["settings"].is_array(), "a bridge that hangs holds up nothing else: {first}");
    drop(hangs.accept().unwrap());
    let states = |heard: &Value| heard["ok"]["accounts"].as_array().unwrap().iter().map(|a| format!("{} {}", a["network"].as_str().unwrap(), a["state"].as_str().unwrap())).collect::<Vec<_>>();
    let silent = door.hears();
    assert_eq!((&silent["n"], states(&silent)), (&n.into(), vec!["signal none".to_string(), "whatsapp silent".into()]));
    corvy.server.listens(bridge);
    for (login, state) in [("CONNECTED", "connected"), ("BAD_CREDENTIALS", "logged_out")] {
        corvy.server.seen().login = Some(login);
        let heard = door.asks(json!({ "do": "accounts" }));
        assert_eq!(states(&heard), ["signal none".to_string(), format!("whatsapp {state}")]);
        assert!(!heard.to_string().contains("+00 made up"), "whose it is, nobody hears: {heard}");
    }
}

#[test]
fn what_the_network_refuses_after_all_is_heard_and_leaves_the_chat() {
    let (corvy, mut door) = with_phone();
    let _service = corvy.service();
    for n in ["1", "2", "3"] {
        door.is(text(n, ADA));
        door.until(&number(n), "sent");
    }
    door.is(react("4", ADA, HELLO, "👍", true));
    door.until(&number("4"), "sent");
    let called = |n: &str| format!("${}", number(n));
    let reads = || String::from_utf8(corvy.program("read").arg(ADA).output().unwrap().stdout).unwrap();
    corvy.server.notices(ADA, &called("1"), "⚠️ Your message was not bridged: it is too long");
    let is = door.until(&number("1"), "failed");
    assert_eq!(is, json!({ "id": number("1"), "v": is["v"], "state": "failed", "code": "refused", "why": "WhatsApp didn’t take it: it is too long.", "event_id": called("1"), "again": false }));
    assert_eq!(door.is(text("1", ADA)), is, "and it isn't sent again");
    assert_eq!(door.no(of("again", "1")), "too_late");
    corvy.server.notices(ADA, &called("2"), "⚠️ Your message may not have been bridged: nobody answered");
    assert_eq!(door.until(&number("2"), "failed")["unsure"], true);
    corvy.server.notices(ADA, &called("4"), "⚠️ Your reaction was not bridged: no");
    assert_eq!(door.until(&number("4"), "failed")["code"], "refused");
    // The server has it, so taking it back takes it out of the chat.
    let left = |n: &str| corvy.server.seen().events.iter().filter(|(chat, event)| chat == ADA && event["redacts"] == called(n)).count();
    assert_eq!(left("1"), 0);
    // The server has no time at first.
    corvy.server.seen().busy = true;
    assert_eq!(door.is(of("take_back", "1"))["state"], "gone");
    let back = format!("{}-back", number("1"));
    assert_eq!(reads().matches("it is too long").count(), 1, "the chat says why, as long as it stands there");
    until("it is asked", || corvy.server.seen().asked.contains(&back));
    assert_eq!(left("1"), 0);
    corvy.server.seen().busy = false;
    until("it leaves the chat", || left("1") == 1);
    until("so does what the bridge said about it", || !reads().contains("it is too long"));
    assert!(reads().contains("nobody answered"), "about the other one it still does");
    assert_eq!(door.is(of("take_back", "2")), json!({ "id": number("2"), "v": 4, "state": "gone", "unsure": true }));
    until("it leaves the chat", || left("2") == 1);
    assert_eq!(door.no(of("take_back", "3")), "too_late");
    assert_eq!((left("1"), left("3")), (1, 0));
}

#[test]
fn what_wasnt_seen_is_said_after_every_hello() {
    let (corvy, mut door) = with_phone();
    let service = corvy.service();
    for n in ["1", "2"] {
        door.is(text(n, ADA));
        door.until(&number(n), "sent");
    }
    drop((door, service));
    let mut door = Door::with(&corvy, KEY);
    let (first, second) = (door.hears()["is"].clone(), door.hears()["is"].clone());
    assert_eq!([&first["id"], &second["id"]], [&json!(number("1")), &json!(number("2"))], "in their order");
    // An older state was seen: the newest wasn't.
    let v = first["v"].as_i64().unwrap();
    let seen = |n: &str, v: i64| json!({ "do": "seen", "of": { number(n): v } });
    assert_eq!(door.asks(seen("1", v - 1)), json!({ "ok": {} }));
    door.asks(seen("2", 1000));
    door.asks(json!({ "do": "seen", "of": { "somebody-else-has-it": 5 } }));
    let mut door = Door::with(&corvy, KEY);
    assert_eq!(door.hears()["is"], first);
    door.asks(seen("1", v));
    let mut door = Door::with(&corvy, KEY);
    door.is(text("3", ADA));
    assert!(door.news.is_empty(), "nothing is new: {:?}", door.news);
    // What changes later is new again, also if more was seen than there was.
    let _service = corvy.service();
    door.until(&number("3"), "sent");
    corvy.server.notices(ADA, &format!("${}", number("2")), "⚠️ Your message was not bridged: no");
    assert_eq!(door.until(&number("2"), "failed")["code"], "refused");
}

/// What the window and `corvy settings` say about one.
fn setting(corvy: &Corvy, name: &str) -> Value {
    let said = corvy.program("settings").args([name, "--json"]).output().unwrap();
    serde_json::from_slice(&said.stdout).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn settings_are_changed_under_the_name_of_the_program() {
    let (corvy, mut door) = with_phone();
    let set = |name: &str, on: bool| json!({ "do": "set", "name": name, "on": on });
    let shown = |door: &mut Door, name: &str| {
        let heard = door.asks(json!({ "do": "settings" }));
        assert_eq!(heard["ok"]["trouble"], json!([]));
        heard["ok"]["settings"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap_or_else(|| panic!("{name} is missing in {heard}")).clone()
    };
    let maps = shown(&mut door, "maps");
    assert_eq!((&maps["on"], &maps["locked"], &maps["protects_you"]), (&true.into(), &false.into(), &true.into()));
    assert!(["title", "about", "part"].iter().all(|word| maps[word].as_str().is_some_and(|text| !text.is_empty())), "{maps}");
    assert!(maps.get("note").is_none(), "what the window answers with is its own: {maps}");

    assert_eq!(door.asks(set("maps", false)), json!({ "ok": {} }));
    assert_eq!(door.asks(set("maps", false)), json!({ "ok": {} }), "the same again");
    assert_eq!(shown(&mut door, "maps")["on"], false);
    let maps = setting(&corvy, "maps");
    assert_eq!((&maps["on"], &maps["by"]), (&false.into(), &"Phone".into()), "the window says who it was: {maps}");
    // What lets others see more goes, and the user is told until they have answered.
    assert_eq!(door.asks(set("voice-check", true)), json!({ "ok": {} }));
    assert_eq!(setting(&corvy, "voice-check")["by"], "Phone");

    // What agents see gets less here, never more.
    let agents = shown(&mut door, "agents.signal");
    assert_eq!((&agents["on"], &agents["locked"], &agents["network"]), (&true.into(), &true.into(), &"signal".into()));
    assert_eq!(door.asks(set("agents.signal", true)), json!({ "ok": {} }), "it is on already");
    assert_eq!(door.asks(set("agents.signal", false)), json!({ "ok": {} }));
    assert_eq!(door.no(set("agents.signal", true)), "locked");
    assert_eq!(setting(&corvy, "agents.signal")["on"], false);
    assert_eq!(door.no(set("agents.chess", false)), "no_setting");
    assert_eq!(door.no(set("agents", true)), "no_setting");
    assert_eq!(door.no(json!({ "do": "set", "name": "maps" })), "bad");
    assert_eq!(door.no(json!({ "do": "set", "name": "maps", "on": "yes" })), "bad");

    // One file is broken: what is in the other can still be seen and set.
    std::fs::write(corvy.folder().join("agent-access.json"), "{").unwrap();
    assert_eq!(door.no(set("agents.signal", false)), "later");
    assert_eq!(door.asks(set("picture-text", false)), json!({ "ok": {} }));
    let heard = door.asks(json!({ "do": "settings" }));
    assert_eq!(heard["ok"]["trouble"].as_array().map(Vec::len), Some(1), "{heard}");
    assert!(heard["ok"]["settings"].as_array().unwrap().iter().any(|s| s["name"] == "picture-text" && s["on"] == false));
    // Nothing of that is for agents, or for a key that has ended.
    let mut agent = Door::of(&corvy);
    agent.says(json!({ "hello": 1 }));
    agent.hears();
    assert_eq!(agent.no(json!({ "do": "settings" })), "unknown");
    assert_eq!(agent.no(set("maps", true)), "unknown");
    corvy.shelf.programs(|all| inbox::programs::ends(all, &checksum(KEY), now())).unwrap();
    door.says(json!({ "n": 99, "do": "set", "name": "maps", "on": true }));
    assert_eq!(door.hears()["no"], "key");
    door.is_over();
    assert_eq!(setting(&corvy, "maps")["on"], false);
}

#[test]
fn a_chat_is_put_away_up_to_what_was_seen() {
    let (corvy, mut door) = with_phone();
    let put = |how: &str| json!({ "do": "put", "chat_id": ADA, "how": how });
    let stands = || {
        let said = corvy.program("chat").arg(ADA).output().unwrap();
        serde_json::from_slice::<Value>(&said.stdout).unwrap()["state"].clone()
    };
    for (how, state) in [("pin", "pinned"), ("mute", "muted"), ("unmute", "pinned"), ("settle", "settled"), ("front", "pinned"), ("unpin", "active")] {
        assert_eq!(door.asks(put(how)), json!({ "ok": {} }));
        assert_eq!(stands(), state, "{how}");
    }
    let snooze = |until: i64| json!({ "do": "put", "chat_id": ADA, "how": "snooze", "until": until });
    assert_eq!(door.asks(snooze(now() + 3_600_000)), json!({ "ok": {} }));
    assert_eq!(stands(), "snoozed");
    assert_eq!(door.asks(snooze(now() - 1)), json!({ "ok": {} }), "its time has come already");
    assert_eq!(stands(), "active");

    // On the way here something came that the user hasn't seen there.
    corvy.server.seen().events.push((ADA.into(), json!({ "type": "m.room.message", "event_id": "$newer", "sender": "@ada:x", "origin_server_ts": now(),
        "content": { "msgtype": "m.text", "body": "One more thing" } })));
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    let up_to = |mut line: Value, event: &str| { line["event_id"] = event.into(); line };
    assert_eq!(door.asks(up_to(put("settle"), HELLO)), json!({ "ok": {} }));
    assert_eq!(stands(), "active", "it comes back at once");
    assert_eq!(door.asks(up_to(put("settle"), "$newer")), json!({ "ok": {} }));
    assert_eq!(stands(), "settled");

    // The same for what was read: the server would count the newer one as read as well.
    let read = |event: &str| json!({ "do": "read", "chat_id": ADA, "event_id": event });
    assert_eq!(door.no(read(HELLO)), "too_late");
    assert!(corvy.server.seen().read.is_empty());
    assert_eq!(door.asks(read("$newer")), json!({ "ok": {} }));
    assert_eq!(corvy.server.seen().read, [(ADA.into(), "$newer".into())]);

    // WhatsApp counts in seconds: two of them have the same time.
    for (event, text) in [("$first", "Are you there?"), ("$second", "Hello?")] {
        corvy.server.seen().events.push((ADA.into(), json!({ "type": "m.room.message", "event_id": event, "sender": "@ada:x", "origin_server_ts": (now() / 1000 + 5) * 1000,
            "content": { "msgtype": "m.text", "body": text } })));
    }
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    assert_eq!(door.asks(up_to(put("settle"), "$first")), json!({ "ok": {} }));
    assert_eq!(stands(), "active", "the second one wasn't seen");
    assert_eq!(door.no(read("$first")), "too_late");
    assert_eq!(door.asks(up_to(put("settle"), "$second")), json!({ "ok": {} }));
    assert_eq!(stands(), "settled");
    assert_eq!(door.asks(read("$second")), json!({ "ok": {} }));

    for (line, why) in [
        (put("away"), "bad"), (put("snooze"), "bad"), (json!({ "do": "put", "how": "pin" }), "bad"), (json!({ "do": "put", "chat_id": "!none:x", "how": "pin" }), "no_chat"),
        (up_to(put("settle"), "$none"), "no_message"), (json!({ "do": "read", "chat_id": ADA }), "bad"), (read("$none"), "no_message"),
        (json!({ "do": "read", "chat_id": BEN, "event_id": HELLO }), "no_message"),
    ] {
        assert_eq!(door.no(line.clone()), why, "{line}");
    }
    // What was asked for is still done if the caller goes, and what it hands in doesn't wait for it.
    door.says(json!({ "n": 50, "do": "put", "chat_id": ADA, "how": "pin" }));
    drop(door.program.0.stdin.take());
    assert_eq!(door.hears(), json!({ "n": 50, "ok": {} }));
    door.is_over();
}

#[test]
fn what_the_index_has_not_heard_of_yet_is_not_read() {
    let (corvy, mut door) = with_phone();
    let _service = corvy.service();
    let writes = |event: &str| corvy.server.seen().events.push((ADA.into(), json!({ "type": "m.room.message", "event_id": event, "sender": "@ada:x", "origin_server_ts": now(),
        "content": { "msgtype": "m.text", "body": "One more thing" } })));
    let read = |event: &str| json!({ "do": "read", "chat_id": ADA, "event_id": event });
    assert_eq!(door.asks(read(HELLO)), json!({ "ok": {} }));
    corvy.server.seen().quiet = true;
    writes("$late");
    assert_eq!(door.no(read(HELLO)), "later");
    door.says(json!({ "n": 70, "do": "read", "chat_id": ADA, "event_id": HELLO }));
    std::thread::sleep(Duration::from_millis(500));
    corvy.server.seen().quiet = false;
    assert_eq!(door.hears()["no"], "too_late", "it waits for the index");
    assert_eq!(door.asks(read("$late")), json!({ "ok": {} }));
    assert_eq!(corvy.server.seen().read, [(ADA.to_string(), HELLO.to_string()), (ADA.into(), "$late".into())]);
}

#[test]
fn without_the_server_nothing_is_read_and_it_says_later() {
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let (corvy, mut door) = with_phone();
    let owner = json!({ "homeserver": format!("http://{nobody}"), "user_id": "@owner:x", "access_token": "made-up" });
    std::fs::write(corvy.folder().join("owner.json"), owner.to_string()).unwrap();
    assert_eq!(door.no(json!({ "do": "read", "chat_id": ADA, "event_id": HELLO })), "later");
}

#[test]
fn pictures_and_files_are_handed_out_into_a_folder_of_the_program() {
    let (corvy, mut door) = with_phone();
    let png = include_bytes!("../../../app/src-tauri/icons/128x128.png");
    let sent = |event: &str, kind: &str, mime: &str, file: Option<&str>| (ADA.to_string(), json!({ "type": "m.room.message", "event_id": event, "sender": "@ada:x",
        "origin_server_ts": now(), "content": { "msgtype": kind, "body": "../../a name.png", "url": file.map(|file| format!("mxc://x/{file}")), "info": { "mimetype": mime } } }));
    {
        let mut seen = corvy.server.seen();
        seen.files = vec![("x/picture".into(), png.to_vec()), ("x/paper".into(), b"%PDF-1.7 made up".to_vec()), ("x/broken".into(), b"not a picture".to_vec())];
        seen.events.extend([sent("$picture", "m.image", "image/png", Some("picture")), sent("$paper", "m.file", "application/pdf", Some("paper")),
            sent("$broken", "m.image", "image/png", Some("broken")), sent("$gone", "m.image", "image/png", Some("gone")), sent("$film", "m.video", "video/mp4", Some("film"))]);
    }
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    inbox::store::Store::open(&corvy.folder().join("index.sqlite")).unwrap().keep_still("$film", png, None).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let get = |event: &str, longest: Value| json!({ "do": "get", "event_id": event, "longest": longest, "into": folder.path() });
    let took = |heard: &Value| std::fs::read(heard["ok"]["path"].as_str().unwrap_or_else(|| panic!("{heard}"))).unwrap();

    let whole = door.asks(get("$picture", Value::Null));
    assert_eq!((&whole["ok"]["mime"], &whole["ok"]["bytes"]), (&"image/png".into(), &png.len().into()));
    assert_eq!(took(&whole), png);
    let small = door.asks(get("$picture", 32.into()));
    let bytes = took(&small);
    assert_eq!(&bytes[1..4], b"PNG", "it has see-through parts");
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 32, "its width");
    assert_ne!(small["ok"]["path"], whole["ok"]["path"]);
    assert_eq!(door.asks(get("$picture", 32.into())), small, "the same again");
    assert_eq!(took(&door.asks(get("$paper", Value::Null))), b"%PDF-1.7 made up");
    let still = took(&door.asks(get("$film", 32.into())));
    assert_eq!(u32::from_be_bytes(still[16..20].try_into().unwrap()), 32, "of a video its first picture, no larger than that");

    // What is in the folder is all there and only for the user, and no stranger named it.
    let all: Vec<_> = std::fs::read_dir(folder.path()).unwrap().flatten().collect();
    assert_eq!(all.len(), 4);
    for file in all {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(file.file_name().to_str().unwrap().bytes().all(|b| b.is_ascii_hexdigit()));
    }
    for (line, why) in [
        (get("$paper", 32.into()), "no_file"), (get("$broken", 32.into()), "no_file"), (get("$gone", Value::Null), "no_file"), (get(HELLO, Value::Null), "no_file"),
        (get("$none", Value::Null), "no_message"), (get("$picture", 0.into()), "bad"), (get("$picture", 5000.into()), "bad"), (get("$picture", "big".into()), "bad"),
        (json!({ "do": "get", "event_id": "$picture" }), "bad"), (json!({ "do": "get", "event_id": "$picture", "into": "here" }), "bad"),
        (json!({ "do": "get", "event_id": "$picture", "into": "/there/is/none" }), "bad"),
    ] {
        assert_eq!(door.no(line.clone()), why, "{line}");
    }
    // The server has no time right now, or a trouble of its own: that says nothing about the file.
    for (answer, why) in [("429 Too Many Requests", "later"), ("503 Service Unavailable", "later"), ("504 Gateway Timeout", "later"), ("500 Internal Server Error", "other")] {
        corvy.server.seen().no_files = Some(answer);
        assert_eq!(door.no(get("$picture", Value::Null)), why, "{answer}");
    }
}

fn file(n: &str, chat: &str, path: &std::path::Path, text: &str) -> Value {
    json!({ "do": "file", "id": number(n), "chat_id": chat, "path": path, "text": text })
}

#[test]
fn a_file_goes_in_its_turn_and_isnt_needed_any_more_then() {
    let (corvy, mut door) = with_phone();
    let folder = tempfile::tempdir().unwrap();
    let (paper, photo) = (folder.path().join("A plan.pdf"), folder.path().join("photo.png"));
    std::fs::write(&paper, b"%PDF-1.7 made up").unwrap();
    std::fs::write(&photo, include_bytes!("../../../app/src-tauri/icons/128x128.png")).unwrap();

    // What comes for the same chat waits behind it, and nothing else does. Taking back never waits.
    corvy.server.hangs(true);
    door.says(with_n(file("1", ADA, &paper, "The plan"), 11));
    door.says(with_n(text("2", ADA), 12));
    door.says(with_n(text("3", ADA), 13));
    door.says(with_n(of("take_back", "3"), 14));
    door.says(with_n(text("4", BEN), 15));
    assert_eq!([door.hears()["n"].clone(), door.hears()["n"].clone()], [json!(14), json!(15)], "another chat");
    corvy.server.hangs(false);
    let states: Vec<_> = (0..3).map(|_| door.hears()).map(|heard| (heard["n"].as_u64().unwrap(), heard["is"]["state"].as_str().unwrap().to_string())).collect();
    let waits = |n: u64| (n, "waits".to_string());
    assert_eq!(states, [waits(11), waits(12), (13, "gone".into())]);
    let lie = waiting(&corvy, ADA);
    assert_eq!(lie.iter().map(|out| out.id.clone()).collect::<Vec<_>>(), [number("1"), number("2")]);
    let shown = lie[0].file.as_ref().unwrap();
    assert_eq!((shown.id.as_str(), shown.name.as_str(), shown.looks.as_str(), &shown.about["type"]), ("", "A plan.pdf", "file", &"application/pdf".into()));

    // The program can delete its file now, and the same again changes nothing.
    assert_eq!(door.is(file("1", ADA, &paper, "The plan"))["state"], "waits");
    assert_eq!(door.no(file("1", ADA, &paper, "Another plan")), "taken");
    std::fs::remove_file(&paper).unwrap();
    assert_eq!(door.is(file("1", ADA, &paper, "The plan"))["state"], "waits");
    assert_eq!(door.no(file("5", ADA, &paper, "")), "no_file");
    let before = corvy.server.seen().files.len();

    let _service = corvy.service();
    door.until(&number("2"), "sent");
    until("both are there", || corvy.server.got().len() >= 2);
    let sent: Vec<Value> = corvy.server.seen().events.iter().filter(|(chat, event)| chat == ADA && event["sender"] == "@owner:x").map(|(_, event)| event["content"].clone()).collect();
    assert_eq!((&sent[0]["msgtype"], &sent[0]["body"], &sent[0]["filename"]), (&"m.file".into(), &"The plan".into(), &"A plan.pdf".into()));
    assert_eq!(sent[1]["body"], "Hi 2");
    assert_eq!(corvy.server.seen().files.len(), before, "and it isn't given to the server twice");

    // A photo is drawn anew, like one from the window: it says nothing about where it was taken.
    assert_eq!(door.is(file("6", ADA, &photo, ""))["id"], number("6"));
    door.until(&number("6"), "sent");
    let seen = corvy.server.seen();
    let (at, bytes) = seen.files.last().unwrap();
    let content = &seen.events.iter().rfind(|(chat, _)| chat == ADA).unwrap().1["content"];
    assert_eq!((&content["msgtype"], &content["url"], &content["info"]["w"]), (&"m.image".into(), &format!("mxc://{at}").into(), &128.into()));
    assert_ne!(*bytes, std::fs::read(&photo).unwrap());
    drop(seen);
    assert!(!std::env::temp_dir().join("corvy-files").join(door.program.0.id().to_string()).exists(), "nothing of it stays");
}

fn with_n(mut line: Value, n: u64) -> Value {
    line["n"] = n.into();
    line
}

#[test]
fn what_cant_go_as_a_file_says_why() {
    let (corvy, mut door) = with_phone();
    let folder = tempfile::tempdir().unwrap();
    let paper = folder.path().join("plan.pdf");
    std::fs::write(&paper, b"%PDF-1.7 made up").unwrap();
    let voice = |n: &str, chat: &str, path: &std::path::Path, text: &str| { let mut line = file(n, chat, path, text); line["voice"] = true.into(); line };
    let sound = folder.path().join("sound.wav");
    let samples: Vec<f32> = (0..inbox::sound::RATE * 2).map(|i| (i as f32 / 20.0).sin() / 2.0).collect();
    std::fs::write(&sound, inbox::sound::wav(&samples)).unwrap();
    for (line, why) in [
        (file("1", ADA, std::path::Path::new("plan.pdf"), ""), "bad"), (json!({ "do": "file", "id": number("1"), "chat_id": ADA }), "bad"),
        (file("1", "!none:x", &paper, ""), "no_chat"), (file("1", ADA, folder.path(), ""), "no_file"),
        (file("1", ADA, &paper, &"x".repeat(30_001)), "too_long"), (file("1", BEN, &paper, "No words go with it here"), "apart"),
        (voice("1", ADA, &paper, ""), "not_here"), (voice("1", ADA, &sound, "Nor with this"), "apart"),
    ] {
        assert_eq!(door.no(line.clone()), why, "{line}");
    }
    let why = |door: &mut Door, line: Value| {
        let heard = door.asks(line);
        assert_eq!(heard["no"], "not_here", "{heard}");
        heard["why"].as_str().unwrap().to_string()
    };
    assert_eq!(why(&mut door, voice("1", ADA, &paper, "")), "It can’t be read as a sound.");
    // What can't go anyway isn't read as a whole first: that took minutes, or all of the memory.
    let large = folder.path().join("large.zip");
    std::fs::File::create(&large).unwrap().set_len(20 << 30).unwrap(); // it takes no room on the disk
    let asked = std::time::Instant::now();
    assert_eq!(why(&mut door, file("1", ADA, &large, "")), "“large.zip” is too large: 21.5 GB, and this chat takes 209 MB.");
    assert_eq!(why(&mut door, voice("1", ADA, &large, "")), "It is too large for a voice message: 21.5 GB, and 200 MB is the most.");
    assert!(asked.elapsed() < Duration::from_secs(5), "{:?}", asked.elapsed());
    assert!(waiting(&corvy, ADA).is_empty() && corvy.server.seen().files.is_empty());
    // Nothing of that holds up what comes next.
    assert_eq!(door.is(voice("1", ADA, &sound, ""))["state"], "waits");
    let said = &waiting(&corvy, ADA)[0];
    assert_eq!((said.file.as_ref().unwrap().looks.as_str(), &said.content.as_ref().unwrap()["info"]["mimetype"]), ("voice", &"audio/aac".into()));
    // What it asked for is still done if the caller goes.
    door.says(with_n(file("2", ADA, &paper, ""), 60));
    drop(door.program.0.stdin.take());
    assert_eq!(door.hears()["n"], 60);
    door.is_over();
    assert_eq!(waiting(&corvy, ADA).len(), 2);
}

/// What is in the way for now holds its place, and what stays in the way doesn't.
#[test]
fn a_file_says_what_is_in_its_way() {
    use std::os::unix::fs::PermissionsExt;
    let (corvy, mut door) = with_phone();
    let paper = corvy.folder().join("plan.pdf");
    std::fs::write(&paper, b"%PDF-1.7 made up").unwrap();
    // It, and a text after it.
    let both = |door: &mut Door, n: u32| {
        let (first, next) = (format!("{n}-a"), format!("{n}-b"));
        let said = [file(&first, ADA, &paper, ""), text(&next, ADA)].map(|line| door.asks(line));
        for one in [&first, &next] {
            door.asks(of("take_back", one));
        }
        said.map(|heard| heard["no"].as_str().or(heard["is"]["state"].as_str()).unwrap().to_string())
    };
    for (n, answer, said) in [(1, "503 Service Unavailable", ["later", "later"]), (2, "500 Internal Server Error", ["other", "waits"])] {
        corvy.server.seen().no_files = Some(answer);
        assert_eq!(both(&mut door, n), said, "{answer}");
    }
    corvy.server.seen().no_files = None;
    // Corvy's login can't be read right now.
    let (owner, away) = (corvy.folder().join("owner.json"), corvy.folder().join("owner.away"));
    std::fs::rename(&owner, &away).unwrap();
    assert_eq!(both(&mut door, 3), ["later", "later"]);
    std::fs::rename(&away, &owner).unwrap();
    // The caller's file can't be.
    let may = |mode: u32| std::fs::set_permissions(&paper, std::fs::Permissions::from_mode(mode)).unwrap();
    may(0);
    let said = door.asks(file("3", ADA, &paper, ""));
    assert_eq!((said["no"].as_str(), said["why"].as_str()), (Some("no_file"), Some("macOS doesn’t let Corvy read “plan.pdf”.")), "{said}");
    may(0o600);
    // There is no room for a copy of it.
    let mut program = corvy.program("door");
    let full = corvy.folder().join("full");
    std::fs::create_dir(&full).unwrap();
    std::fs::set_permissions(&full, std::fs::Permissions::from_mode(0o500)).unwrap();
    program.env("TMPDIR", &full);
    let mut elsewhere = Door::from(program).enters(KEY);
    assert_eq!(both(&mut elsewhere, 4), ["later", "later"]);
    std::fs::set_permissions(&full, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(door.is(file("5", ADA, &paper, ""))["state"], "waits");
}

const FILM: &[u8] = include_bytes!("film-hevc.mov");

/// A video has its copy, and there is no room for what is made of it. Else the words would go
/// without the video.
#[test]
fn a_video_waits_for_room_on_the_disk() {
    let (corvy, _) = with_phone();
    let (disk, film) = (SmallDisk::new(30), corvy.folder().join("film.mov"));
    std::fs::write(&film, FILM).unwrap();
    let mut program = corvy.program("door");
    program.env("TMPDIR", disk.at());
    let mut door = Door::from(program).enters(KEY);
    let full = json!({ "no": "later", "why": "Your Mac’s disk is full." });
    let says = |said: Value| json!({ "no": said["no"], "why": said["why"] });
    disk.has_room_for(FILM.len() as u64 + 8_000);
    assert_eq!((says(door.asks(file("1", ADA, &film, ""))), door.no(text("2", ADA))), (full.clone(), "later".into()));
    // Nor is there any for the copy.
    let paper = corvy.folder().join("plan.pdf");
    std::fs::write(&paper, vec![b'x'; 300_000]).unwrap();
    assert_eq!(says(door.asks(file("4", BEN, &paper, ""))), full);
    // One that nobody can read stays so, with room.
    disk.has_room_for(25_000_000);
    assert_eq!(door.is(file("1", ADA, &film, ""))["state"], "waits");
    assert_eq!(door.is(text("2", ADA))["state"], "waits");
    let broken = corvy.folder().join("broken.mov");
    std::fs::write(&broken, &FILM[..FILM.len() / 3]).unwrap();
    assert_eq!(door.no(file("3", ADA, &broken, "")), "not_here");
}

/// While Corvy is updated its programs are gone for a moment, and nothing that a stranger may
/// have made can be opened. That is no fault of the picture.
#[test]
fn without_the_sandbox_a_picture_waits() {
    use std::os::unix::fs::PermissionsExt;
    let (corvy, _) = with_phone();
    let (program, away) = (corvy.folder().join("inbox"), corvy.folder().join("inbox.away"));
    std::fs::copy(env!("CARGO_BIN_EXE_inbox"), &program).unwrap();
    let mut its_own = corvy.within(std::process::Command::new(&program));
    its_own.arg("door");
    let mut door = Door::from(its_own).enters(KEY);
    let (photo, moves, sound) = (corvy.folder().join("photo.png"), corvy.folder().join("moves.gif"), corvy.folder().join("sound.wav"));
    std::fs::write(&photo, include_bytes!("../../../app/src-tauri/icons/128x128.png")).unwrap();
    std::fs::write(&moves, b"GIF89a\x02\0\x01\0\x80\0\0\0\0\0\xff\0\0!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x02\0\x01\0\0\x02\x02D\n\0;").unwrap();
    std::fs::write(&sound, inbox::sound::wav(&vec![0.1; inbox::sound::RATE as usize * 2])).unwrap();
    let mut said = file("3", ADA, &sound, "");
    said["voice"] = true.into();
    let passed = json!({ "do": "file", "id": number("4"), "chat_id": ADA, "of": "$said" });
    let lines = [file("1", ADA, &photo, ""), file("2", ADA, &moves, ""), said, passed];
    let picture = json!({ "do": "get", "event_id": "$picture", "into": corvy.folder(), "longest": 64 });
    for (event, mut content, bytes) in [
        ("$picture", json!({ "msgtype": "m.image", "body": "photo.png", "info": { "mimetype": "image/png" } }), &photo),
        ("$said", json!({ "msgtype": "m.audio", "body": "said.wav", "org.matrix.msc3245.voice": {}, "info": { "mimetype": "audio/wav", "duration": 2000 } }), &sound),
    ] {
        content["url"] = format!("mxc://x/{}", &event[1..]).into();
        corvy.server.seen().files.push((format!("x/{}", &event[1..]), std::fs::read(bytes).unwrap()));
        corvy.server.seen().events.push((ADA.into(), json!({ "type": "m.room.message", "event_id": event, "sender": "@ada:x", "origin_server_ts": now(), "content": content })));
    }
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    for cant_start in [true, false] {
        if cant_start {
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o400)).unwrap();
        } else {
            std::fs::rename(&program, &away).unwrap();
        }
        assert_eq!(lines.clone().map(|line| door.no(line)), ["later"; 4], "{cant_start}");
        assert_eq!(door.no(picture.clone()), "later");
    }
    std::fs::rename(&away, &program).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(lines.map(|line| door.is(line)["state"].clone()), ["waits"; 4]);
    assert_eq!(waiting(&corvy, ADA).pop().unwrap().file.unwrap().looks, "voice");
    assert_eq!(door.asks(picture)["ok"]["mime"], "image/png");
}

/// Corvy makes copies of files, and deletes them also if a door ends in the middle of one.
#[test]
fn no_copy_of_a_file_stays() {
    let (corvy, _) = with_phone();
    let temp = tempfile::tempdir().unwrap();
    let copies = temp.path().join("corvy-files");
    let in_there = || std::fs::read_dir(&copies).into_iter().flatten().map(|one| one.unwrap().file_name().into_string().unwrap()).collect::<std::collections::BTreeSet<_>>();
    // A window that is open, and what Corvy knows nothing of.
    let ours = std::process::id().to_string();
    std::fs::create_dir_all(copies.join(&ours)).unwrap();
    std::fs::create_dir_all(copies.join("notes")).unwrap();
    let stays: std::collections::BTreeSet<_> = [ours, "notes".to_string()].into();
    let long = corvy.folder().join("long.pdf");
    let bytes = [b"%PDF-1.7 a long one".as_slice(), &vec![b'x'; 40_000_000]].concat();
    std::fs::write(&long, &bytes).unwrap();
    let opens = || { let mut program = corvy.program("door"); program.env("TMPDIR", temp.path()); Door::from(program) };
    let is_at_it = |door: &mut Door| {
        let (begun, whole, sips) = { let seen = corvy.server.seen(); (seen.begun, seen.whole, seen.sips) };
        door.says(with_n(file("1", ADA, &long, ""), 11));
        until("it goes to the server", || if sips { corvy.server.seen().begun > begun } else { corvy.server.seen().whole > whole });
        assert!(in_there().contains(&door.program.0.id().to_string()));
    };
    // The key ends, in the window or here: while the server takes the file, or has it and says nothing.
    for (revokes, sips) in [(false, true), (true, false)] {
        corvy.server.seen().sips = sips;
        corvy.server.is_slow((!sips).then_some(&bytes));
        let mut door = opens().enters(KEY);
        is_at_it(&mut door);
        let asked = std::time::Instant::now();
        if revokes { door.says(json!({ "n": 12, "do": "revoke" })) } else { assert!(corvy.shelf.ends(&checksum(KEY)).unwrap()) }
        assert!(if revokes { door.hears()["ok"] == json!({}) } else { door.hears()["no"] == "key" });
        door.is_over();
        assert!(asked.elapsed() < Duration::from_secs(3), "{:?}", asked.elapsed());
        assert_eq!(in_there(), stays, "{revokes}");
        corvy.shelf.programs(|all| all.clear()).unwrap();
        lets_in(&corvy, KEY, "Phone");
    }
    corvy.server.is_slow(None);
    // And while macOS makes a video smaller for it: that program ends, too.
    let film = corvy.folder().join("film.mov");
    std::fs::write(&film, FILM).unwrap();
    let at_work = || std::process::Command::new("/usr/bin/pgrep").arg("-f").arg(temp.path().file_name().unwrap()).output().unwrap().status.success();
    let mut door = opens().enters(KEY);
    door.says(with_n(file("2", ADA, &film, ""), 11));
    until("it is made smaller", at_work);
    door.says(json!({ "n": 12, "do": "revoke" }));
    assert_eq!(door.hears()["ok"], json!({}));
    door.is_over();
    assert!(!at_work());
    assert_eq!(in_there(), stays);
    corvy.shelf.programs(|all| all.clear()).unwrap();
    lets_in(&corvy, KEY, "Phone");

    corvy.server.seen().sips = true;
    // It is killed: whoever starts next clears it away, a door or the program that always runs.
    for service in [false, true] {
        let mut door = opens().enters(KEY);
        is_at_it(&mut door);
        drop(door);
        assert_eq!(in_there().len(), 3);
        let _next = if service { Program(corvy.program("index").env("TMPDIR", temp.path()).spawn().unwrap()) } else { opens().enters(KEY).program };
        until("it is cleared away", || in_there().len() == 2);
        assert_eq!(in_there(), stays);
    }
}

#[test]
fn a_slow_file_holds_up_its_own_chat_only() {
    let (corvy, mut door) = with_phone();
    let [slow, paper] = ["slow.pdf", "plan.pdf"].map(|name| corvy.folder().join(name));
    std::fs::write(&slow, b"%PDF-1.7 a long one").unwrap();
    std::fs::write(&paper, b"%PDF-1.7 made up").unwrap();
    corvy.server.is_slow(Some(b"%PDF-1.7 a long one"));
    door.says(with_n(file("1", ADA, &slow, ""), 11));
    door.says(with_n(text("2", ADA), 12));
    door.says(with_n(file("3", BEN, &paper, ""), 13));
    door.says(with_n(text("4", BEN), 14));
    assert_eq!([door.hears()["n"].clone(), door.hears()["n"].clone()], [json!(13), json!(14)]);
    corvy.server.is_slow(None);
    assert_eq!([door.hears()["n"].clone(), door.hears()["n"].clone()], [json!(11), json!(12)]);
}

/// Long before the server has all of it, and whoever sends runs. None of them may go out.
#[test]
fn a_file_is_taken_back_at_once_while_it_is_on_its_way() {
    let (corvy, mut door) = with_phone();
    let _service = corvy.service();
    door.is(text("first", ADA));
    door.until(&number("first"), "sent");
    let wrong = corvy.folder().join("wrong.pdf");
    std::fs::write(&wrong, [b"%PDF-1.7 the wrong one".as_slice(), &vec![b'x'; 40_000_000]].concat()).unwrap();
    corvy.server.seen().sips = true; // 8 seconds for it
    for n in 0..5 {
        let [it, before, after] = ["it", "before", "after"].map(|what| format!("{what}{n}"));
        door.says(with_n(file(&it, ADA, &wrong, ""), 1001));
        door.says(with_n(text(&before, ADA), 1002));
        door.says(with_n(text(&after, ADA), 1003));
        // While it is read, or while the server gets it.
        if n % 2 == 0 {
            std::thread::sleep(Duration::from_millis(10 * n));
        } else {
            until("it goes to the server", || corvy.server.seen().begun > n as usize / 2);
        }
        let asked = std::time::Instant::now();
        // What stands behind it can be taken back, too, and the file is none the faster for it.
        for (back, n) in [(&before, 1004), (&it, 1005)] {
            door.says(with_n(of("take_back", back), n));
        }
        let mut heard = BTreeMap::new();
        while heard.len() < 5 {
            let one = door.hears();
            if let Some(n) = one["n"].as_u64() {
                heard.insert(n, one["is"]["state"].as_str().unwrap_or_else(|| panic!("{one}")).to_string());
            }
        }
        assert!(asked.elapsed() < Duration::from_secs(2), "it waits for the file: {:?}", asked.elapsed());
        assert_eq!(heard.into_values().collect::<Vec<_>>(), ["gone", "gone", "waits", "gone", "gone"]);
        assert_eq!(door.is(file(&it, ADA, &wrong, ""))["state"], "gone", "and it stays so");
        door.until(&number(&after), "sent");
    }
    until("the server hears that nothing more of it comes", || { let seen = corvy.server.seen(); seen.broken_off.len() == seen.begun });
    let seen = corvy.server.seen();
    assert!(seen.begun >= 2 && seen.broken_off.iter().all(|came| *came < 10_000_000), "{:?}", seen.broken_off);
    assert!(seen.files.is_empty() && seen.got().iter().all(|(_, text, _)| *text == "Hi first" || text.starts_with("Hi after")), "{:?}", seen.got());
}

/// The caller's line broke while a file was on its way, and the door goes on with it. In the
/// next one the user takes back what got no answer.
#[test]
fn what_is_taken_back_before_it_is_handed_in_never_goes() {
    let (corvy, mut door) = with_phone();
    let _service = corvy.service();
    let slow = corvy.folder().join("slow.pdf");
    std::fs::write(&slow, b"%PDF-1.7 a long one").unwrap();
    corvy.server.is_slow(Some(b"%PDF-1.7 a long one"));
    door.says(with_n(file("1", ADA, &slow, ""), 11));
    door.says(with_n(text("2", ADA), 12));
    door.says(with_n(text("3", ADA), 13));
    drop(door.program.0.stdin.take());
    let mut next = Door::with(&corvy, KEY);
    // First the one behind: it would go as soon as the file is out of its way.
    assert_eq!((next.no(of("take_back", "2")), next.no(of("take_back", "1"))), ("no_message".into(), "no_message".into()));
    assert_eq!((next.no(of("take_back", "1")), next.no(of("again", "1"))), ("no_message".into(), "no_message".into()), "the same line, the same answer");
    // The server has no answer for the file yet, and what came behind it goes.
    next.until(&number("3"), "sent");
    corvy.server.is_slow(None);
    let heard: Vec<_> = std::iter::from_fn(|| door.lines.recv_timeout(Duration::from_secs(30)).ok()).filter(|heard| !heard["n"].is_null()).collect();
    assert_eq!(heard.iter().map(|heard| (heard["n"].as_u64().unwrap(), heard["is"]["state"].as_str().unwrap())).collect::<Vec<_>>(), [(11, "gone"), (12, "gone"), (13, "waits")]);
    // Nor does it if it is handed in later, and then its file may be gone.
    std::fs::remove_file(&slow).unwrap();
    assert_eq!((next.is(file("1", ADA, &slow, ""))["state"].clone(), next.is(text("2", ADA))["state"].clone()), ("gone".into(), "gone".into()));
    next.is(text("4", ADA));
    next.until(&number("4"), "sent");
    assert_eq!(corvy.server.got(), ["Hi 3", "Hi 4"]);
    // It says nothing about it by itself, and the user's list doesn't have what never was there.
    drop(next);
    let mut later = Door::with(&corvy, KEY);
    later.is(text("5", BEN));
    assert!(later.all.iter().all(|heard| !heard.contains(&number("1")) && !heard.contains(&number("2"))), "{:?}", later.all);
    let list = corvy.shelf.handed_in(None, 50).unwrap();
    assert_eq!(list.iter().map(|one| one.id.clone()).collect::<std::collections::BTreeSet<_>>(), ["3", "4", "5"].map(number).into());
    // Of another program it says nothing.
    lets_in(&corvy, OTHER, "Watch");
    assert_eq!(Door::with(&corvy, OTHER).no(of("take_back", "1")), "no_message");
}

/// It was killed: nobody hears any answer, and all it had asked for is done.
#[test]
fn what_was_asked_for_is_done_also_if_nobody_listens_any_more() {
    let (corvy, door) = with_phone();
    drop(door);
    let paper = corvy.folder().join("plan.pdf");
    std::fs::write(&paper, b"%PDF-1.7 made up").unwrap();
    let mut program = Program(corvy.program("door").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap());
    let (mut to, mut from) = (program.0.stdin.take().unwrap(), BufReader::new(program.0.stdout.take().unwrap()));
    writeln!(to, "{}", json!({ "hello": 1, "key": KEY })).unwrap();
    let mut hello = String::new();
    from.read_line(&mut hello).unwrap();
    assert!(hello.contains("\"hello\":1"), "{hello}");
    drop(from);
    let set = |name: &str| json!({ "do": "set", "name": name, "on": false });
    for (n, line) in [set("maps"), set("picture-text"), json!({ "do": "put", "chat_id": ADA, "how": "pin" }), file("1", ADA, &paper, ""), text("2", ADA), text("3", BEN)].into_iter().enumerate() {
        writeln!(to, "{}", with_n(line, n as u64)).unwrap();
    }
    drop(to);
    assert!(program.0.wait().unwrap().success());
    assert_eq!((setting(&corvy, "maps")["on"].clone(), setting(&corvy, "picture-text")["on"].clone()), (false.into(), false.into()));
    let chat = corvy.program("chat").arg(ADA).output().unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&chat.stdout).unwrap()["state"], "pinned");
    assert_eq!((waiting(&corvy, ADA).len(), waiting(&corvy, BEN).len()), (2, 1));
}

/// The index hears of a message a moment after its program does.
#[test]
fn what_was_sent_just_now_counts_as_the_newest_message() {
    let (corvy, mut door) = with_phone();
    let _service = corvy.service();
    door.is(text("1", ADA));
    door.until(&number("1"), "sent");
    until("the index has it", || String::from_utf8_lossy(&corvy.program("read").arg(ADA).output().unwrap().stdout).contains("Hi 1"));
    corvy.server.seen().quiet = true;
    door.is(text("2", ADA));
    let event = door.until(&number("2"), "sent")["event_id"].clone();
    let put = json!({ "do": "put", "chat_id": ADA, "how": "settle", "event_id": event });
    assert_eq!(door.no(put.clone()), "later", "not that there is no such message");
    door.says(with_n(put, 70));
    door.says(with_n(json!({ "do": "read", "chat_id": ADA, "event_id": event }), 71));
    std::thread::sleep(Duration::from_millis(300));
    corvy.server.seen().quiet = false;
    for n in [70, 71] {
        assert_eq!(door.hears(), json!({ "n": n, "ok": {} }));
    }
}

/// The caller names a message: its file never leaves the Mac for that.
#[test]
fn the_file_of_a_message_goes_on_into_another_chat() {
    let (corvy, mut door) = with_phone();
    let samples: Vec<f32> = (0..inbox::sound::RATE * 2).map(|i| (i as f32 / 20.0).sin() / 2.0).collect();
    let has = |event: &str, kind: &str, name: &str, mime: &str, more: Value| {
        let mut content = json!({ "msgtype": kind, "body": name, "url": format!("mxc://x/{}", &event[1..]), "info": { "mimetype": mime } });
        content.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        (ADA.to_string(), json!({ "type": "m.room.message", "event_id": event, "sender": "@ada:x", "origin_server_ts": now(), "content": content }))
    };
    {
        let mut seen = corvy.server.seen();
        seen.files = vec![("x/photo".into(), include_bytes!("../../../app/src-tauri/icons/128x128.png").to_vec()), ("x/plan".into(), b"%PDF-1.7 made up".to_vec()), ("x/said".into(), inbox::sound::wav(&samples))];
        seen.events.extend([
            has("$photo", "m.image", "IMG-20261230-WA0007.png", "image/png", json!({})), has("$plan", "m.file", "A plan.pdf", "application/pdf", json!({})),
            has("$said", "m.audio", "said.wav", "audio/wav", json!({ "org.matrix.msc3245.voice": {}, "info": { "mimetype": "audio/wav", "duration": 2000 } })),
            has("$once", "m.image", "x.png", "image/png", json!({ "com.beeper.view_limited": { "type": "count", "count": 1 } })),
            has("$large", "m.file", "x.zip", "application/zip", json!({ "info": { "mimetype": "application/zip", "size": 9_000_000_000_u64 } })),
            has("$song", "m.audio", "x.mp3", "audio/mpeg", json!({ "info": { "mimetype": "audio/mpeg", "size": 9_000_000_000_u64 } })),
            has("$lost", "m.image", "x.png", "image/png", json!({})), has("$never", "m.image", "x.png", "image/png", json!({ "url": null })),
            has("$deleted", "m.file", "x.pdf", "application/pdf", json!({})),
            (ADA.into(), json!({ "type": "m.room.redaction", "event_id": "$gone", "sender": "@ada:x", "origin_server_ts": now(), "redacts": "$deleted", "content": { "redacts": "$deleted" } })),
        ]);
    }
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    let on = |n: &str, chat: &str, message: &str, text: &str| json!({ "do": "file", "id": number(n), "chat_id": chat, "of": message, "text": text });
    let path = |mut line: Value| { line["path"] = "/a/b".into(); line };
    for (line, why) in [
        (path(on("9", BEN, "$plan", "")), "bad"), (on("9", BEN, HELLO, ""), "no_file"), (on("9", BEN, "$none", ""), "no_message"), (on("9", BEN, "$deleted", ""), "no_message"),
        (on("9", "!none:x", "$plan", ""), "no_chat"), (on("9", BEN, "$once", ""), "not_here"), (on("9", BEN, "$large", ""), "not_here"), (on("9", BEN, "$song", ""), "not_here"),
        (on("9", BEN, "$lost", ""), "not_here"), (on("9", BEN, "$never", ""), "not_here"), (on("9", BEN, "$plan", "No words go with it here"), "apart"),
    ] {
        assert_eq!(door.no(line.clone()), why, "{line}");
    }
    let why = |door: &mut Door, message: &str| door.asks(on("9", BEN, message, ""))["why"].as_str().unwrap().to_string();
    assert_eq!(why(&mut door, "$once"), "That was meant to be seen once, so it can’t be forwarded.");
    assert_eq!(why(&mut door, "$large"), "This chat takes up to 209 MB.");
    assert!(waiting(&corvy, BEN).is_empty());

    // Each is made ready as the window does it, and says nothing about where it was.
    for (n, message, name, looks) in [("1", "$photo", "Picture.", "picture"), ("2", "$plan", "A plan.pdf", "file"), ("3", "$said", "Voice message.", "voice")] {
        assert_eq!(door.is(on(n, BEN, message, ""))["state"], "waits");
        let lie = waiting(&corvy, BEN).pop().unwrap();
        let file = lie.file.unwrap();
        assert!(file.name.starts_with(name) && file.looks == looks, "{} {}", file.name, file.looks);
        let content = lie.content.unwrap();
        let seen = corvy.server.seen();
        let (at, bytes) = seen.files.last().unwrap();
        assert_eq!((&content["url"], *bytes == b"%PDF-1.7 made up"), (&format!("mxc://{at}").into(), message == "$plan"));
        assert!(!content.to_string().contains("WA0007") && !content.to_string().contains(message), "{content}");
    }
    // Its number is known: also if the message has gone meanwhile.
    let files = corvy.server.seen().files.len();
    corvy.server.seen().events.push((ADA.into(), json!({ "type": "m.room.redaction", "event_id": "$gone2", "sender": "@ada:x", "origin_server_ts": now(), "redacts": "$plan", "content": { "redacts": "$plan" } })));
    assert!(corvy.program("index").arg("--once").status().unwrap().success());
    assert_eq!(door.is(on("2", BEN, "$plan", ""))["state"], "waits");
    assert_eq!((door.no(on("2", BEN, "$photo", "")), door.no(on("2", ADA, "$plan", ""))), ("taken".into(), "taken".into()));
    assert_eq!(corvy.server.seen().files.len(), files);

    // The server is away: it holds its place, as a file of the caller's own does.
    let there = std::fs::read(corvy.folder().join("owner.json")).unwrap();
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    std::fs::write(corvy.folder().join("owner.json"), json!({ "homeserver": format!("http://{nobody}"), "user_id": "@owner:x", "access_token": "made-up" }).to_string()).unwrap();
    assert_eq!((door.no(on("4", BEN, "$photo", "")), door.no(text("5", BEN))), ("later".into(), "later".into()));
    std::fs::write(corvy.folder().join("owner.json"), there).unwrap();
    assert_eq!(door.is(on("4", BEN, "$photo", ""))["state"], "waits");
    assert_eq!(door.is(text("5", BEN))["state"], "waits");
    let _service = corvy.service();
    door.until(&number("5"), "sent");
    until("all are there", || corvy.server.seen().events.iter().filter(|(chat, event)| chat == BEN && event["sender"] == "@owner:x").count() == 5);
}

#[test]
fn a_file_for_a_server_that_isnt_there_holds_its_place() {
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let (corvy, mut door) = with_phone();
    let there = std::fs::read(corvy.folder().join("owner.json")).unwrap();
    let owner = json!({ "homeserver": format!("http://{nobody}"), "user_id": "@owner:x", "access_token": "made-up" });
    std::fs::write(corvy.folder().join("owner.json"), owner.to_string()).unwrap();
    let paper = corvy.folder().join("plan.pdf");
    std::fs::write(&paper, b"%PDF-1.7 made up").unwrap();
    assert_eq!(door.no(file("1", ADA, &paper, "")), "later");
    assert_eq!(door.no(text("2", ADA)), "later", "it was written after the file");
    std::fs::write(corvy.folder().join("owner.json"), there).unwrap();
    assert_eq!(door.is(file("1", ADA, &paper, ""))["state"], "waits");
    assert_eq!(door.is(text("2", ADA))["state"], "waits");
    assert_eq!(waiting(&corvy, ADA).len(), 2);
}
