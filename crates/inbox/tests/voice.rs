//! Writing down voice messages with the real program, a stand-in for Sokki and
//! one for the server: whose fault it is when it doesn't work.

use inbox::store::Store;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// What the server has: the files by the end of their address, and the code it
/// answers everything with while it isn't well.
#[derive(Default)]
struct Server {
    files: HashMap<String, Vec<u8>>,
    trouble: Option<u16>,
}

struct Mac {
    dir: tempfile::TempDir,
    server: Arc<Mutex<Server>>,
}

/// The stand-in works while there is a file `model` beside it. It can't read a
/// sound with `broken` in it, and hears no words in Corvy's own.
const SOKKI: &str = r#"#!/bin/sh
here="${0%/*}"
[ "$1" = transcribe ] || exit 1
echo "$2" >> "$here/runs"
[ -e "$here/model" ] || { echo "the speech model isn't here yet" >&2; exit 1; }
grep -q broken "$2" && { echo "could not read audio" >&2; exit 1; }
grep -q words "$2" && echo "bis Donnerstag"
exit 0
"#;

impl Mac {
    fn new() -> Mac {
        let dir = tempfile::tempdir().unwrap();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let login = json!({"homeserver": format!("http://{}", l.local_addr().unwrap()), "user_id": "@owner:x", "access_token": "made-up"});
        std::fs::write(dir.path().join("owner.json"), login.to_string()).unwrap();
        let server = Arc::new(Mutex::new(Server::default()));
        let has = server.clone();
        std::thread::spawn(move || {
            for conn in l.incoming() {
                let mut conn = BufReader::new(conn.unwrap());
                let (mut line, mut path) = (String::new(), None);
                while line != "\r\n" {
                    line.clear();
                    conn.read_line(&mut line).unwrap();
                    path.get_or_insert(line.clone());
                }
                let path = path.unwrap().split(' ').nth(1).unwrap().to_string();
                let has = has.lock().unwrap();
                let (code, body) = match (has.trouble, has.files.get(path.rsplit('/').next().unwrap())) {
                    (Some(code), _) => (code, b"{}".to_vec()),
                    (None, Some(file)) => (200, file.clone()),
                    (None, None) => (if path.contains("/media/") { 404 } else { 200 }, b"{}".to_vec()),
                };
                let conn = conn.get_mut();
                write!(conn, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                conn.write_all(&body).unwrap();
            }
        });
        let mac = Mac { dir, server };
        mac.sokki(SOKKI);
        mac
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn store(&self) -> Store {
        Store::open(&self.at("index.sqlite")).unwrap()
    }

    fn sokki(&self, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(self.at("sokki"), script).unwrap();
        std::fs::set_permissions(self.at("sokki"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Messages with a file, the oldest first. None: the server doesn't have it.
    fn receive(&self, kind: &str, mime: &str, messages: &[(&str, Option<&[u8]>)]) {
        let events: Vec<Value> = messages
            .iter()
            .enumerate()
            .map(|(i, (id, _))| {
                json!({"type":"m.room.message","event_id":format!("${id}"),"sender":"@signal_ada:x","origin_server_ts":1_798_000_000_000_i64 + i as i64,
                    "content":{"msgtype":kind,"body":"file","url":format!("mxc://x/{id}"),"info":{"mimetype":mime}}})
            })
            .collect();
        let store = self.store();
        let ix = inbox::sync::Indexer { store: &store, owner: "@owner:x".into() };
        ix.apply_sync(&json!({"next_batch":"t","rooms":{"join":{"!signal:x":{
            "state":{"events":[{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":"signal"}}}]},
            "timeline":{"events":events}}}}}))
        .unwrap();
        store.set_state("synced_at", &jiff::Timestamp::now().as_second().to_string()).unwrap();
        let files = messages.iter().filter_map(|(id, file)| Some((id.to_string(), file.as_ref()?.to_vec())));
        self.server.lock().unwrap().files.extend(files);
    }

    fn trouble(&self, code: Option<u16>) {
        self.server.lock().unwrap().trouble = code;
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_inbox"));
        for var in ["DATA", "SECRETS", "LOGS", "AGENTS"] {
            c.env(format!("LOCAL_INBOX_{var}"), self.dir.path());
        }
        c.env("LOCAL_INBOX_LABELS", "org.local-inbox-none").env("HOME", self.dir.path()).env("TMPDIR", self.dir.path());
        c.args(args).env("LOCAL_INBOX_TRANSCRIBER", self.at("sokki"));
        c
    }

    /// What `inbox` prints, or why it stopped.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = self.command(args).output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
        if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
    }

    fn ask(&self, sql: &str) -> Vec<(String, i64, i64)> {
        let db = rusqlite::Connection::open(self.at("index.sqlite")).unwrap();
        let mut st = db.prepare(sql).unwrap();
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        rows.map(Result::unwrap).collect()
    }

    /// Each message that was tried: whether it is written down, and the tries
    /// that count.
    fn tried(&self) -> Vec<(String, i64, i64)> {
        self.ask("SELECT event_id, done, tries FROM transcripts ORDER BY event_id")
    }

    fn runs(&self) -> usize {
        std::fs::read_to_string(self.at("runs")).unwrap_or_default().lines().count()
    }

    /// What the window and agents hear about a message.
    fn told(&self, id: &str) -> String {
        let chat: Value = serde_json::from_str(&self.run(&["read", "!signal:x"]).unwrap()).unwrap();
        let message = chat["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
        message["transcript"].as_str().unwrap().to_string()
    }
}

fn row(id: &str, done: i64, tries: i64) -> (String, i64, i64) {
    (id.to_string(), done, tries)
}

/// `inbox voice FILE` by hand, while the service writes a message down.
#[test]
fn two_at_once_each_get_their_own_words() {
    let mac = Mac::new();
    mac.sokki("#!/bin/sh\nsleep 1\ncat \"$2\"\n");
    let all: Vec<_> = ["OggS bis Donnerstag", "OggS bis Freitag"].iter().enumerate().map(|(i, words)| {
        let file = mac.at(&format!("{i}.ogg"));
        std::fs::write(&file, words).unwrap();
        (words, mac.command(&["voice", file.to_str().unwrap()]).stdout(std::process::Stdio::piped()).spawn().unwrap())
    }).collect();
    for (words, one) in all {
        assert_eq!(String::from_utf8(one.wait_with_output().unwrap().stdout).unwrap().trim(), *words);
    }
}

const WORDS: &[u8] = b"OggS words";
const BROKEN: &[u8] = b"OggS broken";

#[test]
fn no_message_is_given_up_because_sokki_cannot_work() {
    let mac = Mac::new();
    mac.receive("m.audio", "audio/ogg", &[("a", Some(WORDS)), ("b", Some(BROKEN)), ("c", Some(WORDS)), ("d", None)]);
    for _ in 0..9 {
        let why = mac.run(&["voice"]).unwrap_err();
        assert!(why.contains("no voice message can be written down now: the speech model isn't here yet"), "{why}");
    }
    assert_eq!(mac.tried(), ["$a", "$b", "$c", "$d"].map(|id| row(id, 0, 0)), "each had a turn, and none of them counts");
    assert!(std::fs::read_dir(mac.dir.path()).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with("corvy-voice")), "no sound stays");
    let said = mac.run(&["settings", "voice-text"]).unwrap();
    assert!(said.contains("Sokki can’t write anything down right now"), "{said}");

    std::fs::write(mac.at("model"), "").unwrap();
    assert_eq!(mac.run(&["voice"]).unwrap(), "4 steps done");
    assert_eq!(mac.tried(), [row("$a", 1, 1), row("$b", 0, 1), row("$c", 1, 1), row("$d", 0, 1)], "now it is the message");
    assert!(!mac.run(&["settings", "voice-text"]).unwrap().contains("right now"));
}

/// The service that runs all the time tries once, then leaves Sokki alone.
#[test]
fn the_service_waits_for_sokki_and_goes_on_with_another_version() {
    struct Stopped(std::process::Child);
    impl Drop for Stopped {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mac = Mac::new();
    mac.receive("m.audio", "audio/ogg", &[("a", Some(WORDS)), ("b", Some(WORDS))]);
    let log = std::fs::File::create(mac.at("log")).unwrap();
    let _index = Stopped(mac.command(&["index"]).stderr(log).spawn().unwrap());
    let within = |seconds: u64, done: &dyn Fn() -> bool| {
        let began = std::time::Instant::now();
        while !done() && began.elapsed().as_secs() < seconds {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        done()
    };
    assert!(within(30, &|| mac.tried().len() == 1));
    // It looks for new work every 5 seconds.
    assert!(!within(8, &|| mac.runs() > 2), "one message and the made-up sound, then a pause");
    assert_eq!(mac.tried(), [row("$b", 0, 0)]);

    std::fs::write(mac.at("model"), "").unwrap();
    mac.sokki(&format!("{SOKKI}# a newer one\n"));
    assert!(within(30, &|| mac.tried() == [row("$a", 1, 1), row("$b", 1, 1)]), "{:?}", mac.tried());
}

#[test]
fn a_server_that_is_not_well_costs_no_tries() {
    let mac = Mac::new();
    std::fs::write(mac.at("model"), "").unwrap();
    mac.receive("m.audio", "audio/ogg", &[("a", Some(WORDS)), ("text", Some(b"hello"))]);
    mac.receive("m.image", "image/png", &[("p", None)]);
    let pictures = || mac.ask("SELECT event_id, done, tries FROM picture_texts");
    for code in [401, 500, 503] {
        mac.trouble(Some(code));
        assert!(mac.run(&["voice"]).is_err(), "{code}");
        if cfg!(target_os = "macos") {
            assert!(mac.run(&["pictures"]).is_err(), "{code}");
        }
        assert!(mac.tried().is_empty() && pictures().is_empty() && mac.runs() == 0, "{code}");
    }
    mac.trouble(None);
    assert_eq!(mac.run(&["voice"]).unwrap(), "2 steps done");
    assert_eq!(mac.tried(), [row("$a", 1, 1), row("$text", 0, 1)], "what isn't a sound is never one");
    if cfg!(target_os = "macos") {
        assert_eq!(mac.run(&["pictures"]).unwrap(), "1 pictures read");
        assert_eq!(pictures(), [row("$p", 0, 1)], "the server is well and doesn't have it");
    }
}

#[test]
fn the_window_does_not_promise_words_while_nothing_can_be_written_down() {
    let mac = Mac::new();
    mac.receive("m.audio", "audio/ogg", &[("a", Some(WORDS)), ("b", Some(BROKEN))]);
    let told = || (mac.told("$a"), mac.told("$b"));
    let both = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(told(), both("pending", "pending"));
    mac.run(&["voice"]).unwrap_err();
    assert_eq!(told(), both("none", "none"));
    std::fs::write(mac.at("model"), "").unwrap();
    mac.run(&["voice"]).unwrap();
    assert_eq!(told(), both("done", "failed"));
}

#[test]
fn the_made_up_sound_is_a_voice_message_without_words() {
    let tone = inbox::sokki::TONE;
    assert!(inbox::kinds::is_sound(tone) && tone.windows(8).any(|w| w == b"OpusHead"));
    assert!(tone.len() < 4096);
}
