//! What the tests with real programs share: Corvy's server as far as sending needs it,
//! made up, and a folder with programs that use it.
#![allow(dead_code, reason = "each test uses a part of it")]

use inbox::shelf::Shelf;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const ADA: &str = "!ada:x";
pub const BEN: &str = "!ben:x";
/// What the bridge says, it says as this one.
pub const BOT: &str = "@bot:x";
/// What was in Ada's chat before.
pub const HELLO: &str = "$hello";

#[derive(Default)]
pub struct Seen {
    /// All that happened, with its chat, as the index hears of it.
    pub events: Vec<(String, Value)>,
    /// The numbers it knows, with the login that gave them: another login has its own.
    known: Vec<(String, String, String)>,
    /// The number of each question, again if it was asked again.
    pub asked: Vec<String>,
    /// How many wait for an answer, and the most there ever were.
    pub now: usize,
    pub most: usize,
    /// It takes what comes and gives no answer.
    hangs: bool,
    /// It takes no message, for this reason.
    pub refuses: Option<&'static str>,
    /// It has no time right now, and says so.
    pub busy: bool,
    /// What a bridge says about its login. None: it isn't there.
    pub login: Option<&'static str>,
    /// Chats that were read, and up to which message.
    pub read: Vec<(String, String)>,
    /// What lies there, by its address without `mxc://`.
    pub files: Vec<(String, Vec<u8>)>,
    /// It gives and takes no file, and answers with this.
    pub no_files: Option<&'static str>,
    /// As long as this is there, it takes its time with this file.
    pub slow: Option<Vec<u8>>,
    /// It takes files in sips: for 100 KB it needs 20 ms.
    pub sips: bool,
    /// How many files began to come, how many came as a whole, and how many of their bytes did
    /// if the rest never came.
    pub begun: usize,
    pub whole: usize,
    pub broken_off: Vec<usize>,
    /// Nobody hears what happened since.
    pub quiet: bool,
}

impl Seen {
    /// Messages: number, what is in it, and whether the window made it ready.
    pub fn got(&self) -> Vec<(&str, &str, bool)> {
        let messages = self.events.iter().map(|(_, event)| event).filter(|event| event["type"] == "m.room.message" && event["sender"] == "@owner:x");
        messages.map(|event| (event["unsigned"]["transaction_id"].as_str().unwrap(), event["content"]["body"].as_str().unwrap(), event["content"]["window"] == true)).collect()
    }

    fn takes(&mut self, by: &str, chat: &str, kind: &str, number: &str, content: Value) -> String {
        if let Some((.., event)) = self.known.iter().find(|(whose, known, _)| whose == by && known == number) {
            return event.clone();
        }
        let before = self.known.iter().filter(|(_, known, _)| known == number).count();
        let id = if before == 0 { format!("${number}") } else { format!("${number}-{before}") };
        self.known.push((by.into(), number.into(), id.clone()));
        let mut event = json!({ "type": kind, "event_id": id, "sender": "@owner:x", "origin_server_ts": jiff::Timestamp::now().as_millisecond(),
            "content": content, "unsigned": { "transaction_id": number } });
        if let Some(gone) = event["content"]["redacts"].as_str().map(String::from) {
            event["redacts"] = gone.into();
        }
        self.events.push((chat.into(), event));
        id
    }
}

#[derive(Clone)]
pub struct Server {
    pub at: String,
    seen: Arc<(Mutex<Seen>, Condvar)>,
}

impl Server {
    pub fn new() -> Server {
        let listens = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server { at: format!("http://{}", listens.local_addr().unwrap()), seen: Default::default() };
        server.seen().events.push((ADA.into(), json!({ "type": "m.room.message", "event_id": HELLO, "sender": "@ada:x", "origin_server_ts": 1_798_000_000_000_i64,
            "content": { "msgtype": "m.text", "body": "Hello" } })));
        server.listens(listens);
        server
    }

    pub fn listens(&self, listens: TcpListener) {
        let all = self.clone();
        std::thread::spawn(move || for stream in listens.incoming() {
            let server = all.clone();
            std::thread::spawn(move || server.answers(stream.unwrap()));
        });
    }

    pub fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.0.lock().unwrap()
    }

    pub fn hangs(&self, hangs: bool) {
        self.seen().hangs = hangs;
        self.seen.1.notify_all();
    }

    /// It takes its time with this file, or not any more.
    pub fn is_slow(&self, with: Option<&[u8]>) {
        self.seen().slow = with.map(<[u8]>::to_vec);
        self.seen.1.notify_all();
    }

    pub fn got(&self) -> Vec<String> {
        self.seen().got().into_iter().map(|(_, text, _)| text.into()).collect()
    }

    /// It has this one, and nobody heard of it.
    pub fn has(&self, number: &str, text: &str) {
        self.seen().takes("made-up", ADA, "m.room.message", number, json!({ "msgtype": "m.text", "body": text }));
    }

    /// The bridge writes this about a message.
    pub fn notices(&self, chat: &str, about: &str, text: &str) {
        let n = self.seen().events.len();
        self.seen().events.push((chat.into(), json!({ "type": "m.room.message", "event_id": format!("$notice{n}"), "sender": BOT, "origin_server_ts": 1_798_000_000_000_i64 + n as i64,
            "content": { "msgtype": "m.notice", "body": text, "m.relates_to": { "m.in_reply_to": { "event_id": about } } } })));
    }

    fn answers(&self, mut stream: TcpStream) {
        let mut reads = BufReader::new(stream.try_clone().unwrap());
        let (mut first, mut length, mut by) = (String::new(), 0, String::new());
        if reads.read_line(&mut first).unwrap_or(0) == 0 {
            return;
        }
        for line in reads.by_ref().lines().map_while(Result::ok).take_while(|line| !line.is_empty()) {
            match line.split_once(": ") {
                Some((name, value)) if name.eq_ignore_ascii_case("content-length") => length = value.trim().parse().unwrap(),
                Some((name, value)) if name.eq_ignore_ascii_case("authorization") => by = value.trim_start_matches("Bearer ").into(),
                _ => {}
            }
        }
        let asked = first.split(' ').nth(1).unwrap().to_string();
        let mut body = vec![0; length];
        let (mut came, is_file) = (0, asked.ends_with("/upload"));
        self.seen().begun += is_file as usize;
        while came < length {
            let sip = (is_file && self.seen().sips).then(|| std::thread::sleep(Duration::from_millis(20)));
            let to = sip.map_or(length, |()| length.min(came + 100_000));
            if reads.read_exact(&mut body[came..to]).is_err() {
                return self.seen().broken_off.push(came);
            }
            came = to;
        }
        let content = || serde_json::from_slice::<Value>(&body).unwrap_or_default();
        let parts: Vec<String> = asked.split('/').map(|part| part.replace("%21", "!").replace("%3A", ":").replace("%24", "$")).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        if let Some((_, file)) = asked.split_once("/media/download/") {
            let (no, file) = { let seen = self.seen(); (seen.no_files, seen.files.iter().find(|(at, _)| at == file).map(|(_, bytes)| bytes.clone())) };
            let (status, bytes) = no.map(|no| (no, vec![])).or(file.map(|bytes| ("200 OK", bytes))).unwrap_or(("404 Not Found", vec![]));
            let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).and_then(|()| stream.write_all(&bytes));
            return;
        }
        let (status, answer) = match parts.as_slice() {
            [.., "rooms", chat, "send", kind, number] => self.takes(&by, chat, kind, number, content()),
            [.., "rooms", chat, "redact", event, number] => self.takes(&by, chat, "m.room.redaction", number, json!({ "redacts": event })),
            [.., "media", "v3", "upload"] => {
                let mut seen = self.seen();
                seen.whole += 1;
                seen = self.seen.1.wait_while(seen, |seen| seen.hangs || seen.slow.as_ref() == Some(&body)).unwrap();
                match seen.no_files {
                    Some(no) => (no, json!({ "error": "made up" })),
                    None => {
                        let at = format!("x/up{}", seen.files.len());
                        seen.files.push((at.clone(), body.clone()));
                        ("200 OK", json!({ "content_uri": format!("mxc://{at}") }))
                    }
                }
            }
            [.., "rooms", chat, more] if more.starts_with("messages?dir=f") => {
                let from: usize = more.split_once("from=").unwrap().1.split('&').next().unwrap().parse().unwrap();
                let more: Vec<Value> = self.seen().events[from..].iter().filter(|(of, _)| of == chat).map(|(_, event)| event.clone()).collect();
                ("200 OK", json!({ "chunk": more }))
            }
            [.., "rooms", chat, "read_markers"] => {
                self.seen().read.push((chat.to_string(), content()["m.read"].as_str().unwrap().into()));
                ("200 OK", json!({}))
            }
            _ if asked.contains("/sync?") => ("200 OK", self.has_new(&by, &asked)),
            _ if asked.contains("/whoami") => match self.seen().login {
                Some(state) => ("200 OK", json!({ "logins": [{ "name": "+00 made up", "state": { "state_event": state } }] })),
                None => ("503 Service Unavailable", json!({})),
            },
            _ => ("200 OK", json!({})),
        };
        let answer = answer.to_string();
        // Who asked may be gone.
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
    }

    fn takes(&self, by: &str, chat: &str, kind: &str, number: &str, content: Value) -> (&'static str, Value) {
        let mut seen = self.seen();
        seen.asked.push(number.into());
        if seen.busy {
            return ("429 Too Many Requests", json!({ "errcode": "M_LIMIT_EXCEEDED", "error": "too many" }));
        }
        if let Some(why) = seen.refuses {
            return ("403 Forbidden", json!({ "errcode": "M_FORBIDDEN", "error": why }));
        }
        seen.now += 1;
        seen.most = seen.most.max(seen.now);
        let event = seen.takes(by, chat, kind, number, content);
        let mut seen = self.seen.1.wait_while(seen, |seen| seen.hangs).unwrap();
        seen.now -= 1;
        ("200 OK", json!({ "event_id": event }))
    }

    /// What this login hears of what was sent, by its own number. Another login's numbers it
    /// doesn't hear.
    fn has_new(&self, by: &str, asked: &str) -> Value {
        let since = asked.split_once("since=").map(|(_, since)| since.split('&').next().unwrap().parse::<usize>().unwrap());
        std::thread::sleep(Duration::from_millis(if since.is_none() { 0 } else { 200 }));
        let seen = self.seen();
        let up_to = since.filter(|_| seen.quiet).unwrap_or(seen.events.len());
        let events = &seen.events[..up_to];
        let mut chats = json!({});
        for (chat, bridge, each) in [(ADA, "whatsapp", 1), (BEN, "signal", 0)] {
            let is_its = |event: &Value| seen.known.iter().any(|(whose, _, id)| whose == by && event["event_id"] == **id);
            let without = |event: &Value| { let mut event = event.clone(); event.as_object_mut().unwrap().remove("unsigned"); event };
            let new = events.iter().skip(since.unwrap_or(0)).filter(|(of, _)| of == chat).map(|(_, event)| if is_its(event) { event.clone() } else { without(event) });
            let new: Vec<Value> = new.collect();
            chats[chat] = json!({ "timeline": { "events": new } });
            if since.is_none() {
                chats[chat]["state"] = json!({ "events": [
                    { "type": "m.bridge", "state_key": "x", "content": { "protocol": { "id": bridge }, "bridgebot": BOT } },
                    { "type": "com.beeper.room_features", "state_key": "", "content": { "reaction": if each > 0 { 2 } else { 0 }, "reaction_count": each, "file": {
                        "m.image": { "mime_types": { "image/jpeg": 2, "image/png": 2 }, "caption": 2 },
                        "m.file": { "mime_types": { "*/*": 2 }, "caption": if each > 0 { 2 } else { -1 } },
                        "org.matrix.msc3245.voice": { "mime_types": { "audio/aac": 2 } },
                    } } },
                ] });
            }
        }
        json!({ "next_batch": events.len().to_string(), "rooms": { "join": chats } })
    }
}

/// Killed when it isn't needed any more, or in the middle of a test.
pub struct Program(pub Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Corvy {
    pub dir: tempfile::TempDir,
    /// Not there if it is the real one.
    pub server: Server,
    pub shelf: Shelf,
}

impl Corvy {
    pub fn new() -> Corvy {
        let server = Server::new();
        let owner = json!({ "homeserver": server.at, "user_id": "@owner:x", "access_token": "made-up" });
        Corvy::with(tempfile::tempdir().unwrap(), server, &owner)
    }

    pub fn with(dir: tempfile::TempDir, server: Server, owner: &Value) -> Corvy {
        std::fs::write(dir.path().join("owner.json"), owner.to_string()).unwrap();
        let shelf = Shelf::new(dir.path().join("outbox.sqlite"));
        Corvy { dir, server, shelf }
    }

    pub fn within(&self, mut program: Command) -> Command {
        for var in ["DATA", "SECRETS", "LOGS", "AGENTS"] {
            program.env(format!("LOCAL_INBOX_{var}"), self.dir.path());
        }
        program.env("LOCAL_INBOX_LABELS", "org.local-inbox-none").env("HOME", self.dir.path()).env("LOCAL_INBOX_TRANSCRIBER", "/usr/bin/true");
        // CORVY_SAYS=FILE: what the programs of a test say goes there.
        program.stderr(std::env::var_os("CORVY_SAYS").map_or(Stdio::null(), |at| std::fs::OpenOptions::new().append(true).create(true).open(at).unwrap().into()));
        program
    }

    pub fn program(&self, what: &str) -> Command {
        let mut program = self.within(Command::new(env!("CARGO_BIN_EXE_inbox")));
        program.arg(what);
        program
    }

    /// The program that always runs.
    pub fn service(&self) -> Program {
        Program(self.program("index").spawn().unwrap())
    }

    pub fn folder(&self) -> &Path {
        self.dir.path()
    }
}

/// A disk with so many MB, which nobody sees in the Finder.
pub struct SmallDisk(tempfile::TempDir);

impl SmallDisk {
    pub fn new(mb: u32) -> SmallDisk {
        let dir = tempfile::tempdir().unwrap();
        let (image, at) = (dir.path().join("image.dmg"), dir.path().join("disk"));
        std::fs::create_dir(&at).unwrap();
        let hdiutil = |args: &[&str], last: &Path| {
            let done = Command::new("/usr/bin/hdiutil").args(args).arg(last).output().unwrap();
            assert!(done.status.success(), "{done:?}");
        };
        hdiutil(&["create", "-size", &format!("{mb}m"), "-fs", "HFS+", "-volname", "made-up"], &image);
        hdiutil(&["attach", "-nobrowse", "-noautoopen", "-mountpoint", at.to_str().unwrap()], &image);
        SmallDisk(dir)
    }

    pub fn at(&self) -> std::path::PathBuf {
        self.0.path().join("disk")
    }

    /// Only so many bytes have room there from now on.
    pub fn has_room_for(&self, bytes: u64) {
        let fill = self.at().join("fill");
        let _ = std::fs::remove_file(&fill);
        let free = Command::new("/bin/df").arg("-k").arg(self.at()).output().unwrap();
        let free: u64 = String::from_utf8_lossy(&free.stdout).lines().nth(1).unwrap().split_whitespace().nth(3).unwrap().parse().unwrap();
        std::fs::write(fill, vec![1; (free * 1024).saturating_sub(bytes) as usize]).unwrap();
    }
}

impl Drop for SmallDisk {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(self.at()).output();
    }
}

#[track_caller]
pub fn until(what: &str, is: impl Fn() -> bool) {
    let start = Instant::now();
    while !is() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
