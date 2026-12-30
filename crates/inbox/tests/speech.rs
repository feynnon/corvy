//! Corvy writes voice messages down itself: that it loads its speech model once, only
//! when nobody else can, and takes nothing but the right file. With the real program,
//! and with a small made-up model from a server on this Mac.

use inbox::store::Store;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

/// How the server gives the model, and everything it was asked, headers and all.
struct Server {
    model: Vec<u8>,
    /// So many bytes, then the line is cut.
    cut: Option<usize>,
    code: Option<u16>,
    asked: Vec<String>,
}

struct Mac {
    dir: tempfile::TempDir,
    server: Arc<Mutex<Server>>,
    address: String,
    sha256: String,
}

const SIZE: usize = 300_000;

impl Mac {
    fn new() -> Mac {
        let dir = tempfile::tempdir().unwrap();
        let model: Vec<u8> = (0..SIZE).map(|i| (i * 7 % 251) as u8).collect();
        let sha256 = Sha256::digest(&model).iter().map(|b| format!("{b:02x}")).collect();
        let server = Arc::new(Mutex::new(Server { model, cut: None, code: None, asked: vec![] }));
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", l.local_addr().unwrap());
        let login = json!({"homeserver": address, "user_id": "@owner:x", "access_token": "made-up"});
        std::fs::write(dir.path().join("owner.json"), login.to_string()).unwrap();
        let has = server.clone();
        std::thread::spawn(move || l.incoming().for_each(|conn| answer(conn.unwrap(), &has)));
        let mac = Mac { dir, server, address, sha256 };
        mac.receive();
        mac
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// A chat with a voice message in it.
    fn receive(&self) {
        let store = Store::open(&self.at("index.sqlite")).unwrap();
        let ix = inbox::sync::Indexer { store: &store, owner: "@owner:x".into() };
        ix.apply_sync(&json!({"next_batch":"t","rooms":{"join":{"!signal:x":{
            "state":{"events":[{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":"signal"}}}]},
            "timeline":{"events":[{"type":"m.room.message","event_id":"$a","sender":"@signal_ada:x","origin_server_ts":1_798_000_000_000_i64,
                "content":{"msgtype":"m.audio","body":"file","url":"mxc://x/tone","info":{"mimetype":"audio/ogg"}}}]}}}}}))
        .unwrap();
        store.set_state("synced_at", &jiff::Timestamp::now().as_second().to_string()).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_inbox"));
        for var in ["DATA", "SECRETS", "LOGS", "AGENTS"] {
            c.env(format!("LOCAL_INBOX_{var}"), self.dir.path());
        }
        c.env("LOCAL_INBOX_LABELS", "org.local-inbox-none").env("HOME", self.dir.path());
        c.env_remove("LOCAL_INBOX_TRANSCRIBER").env("LOCAL_INBOX_SOKKI", self.at("Sokki.app"));
        // Any program does: what it says about this model is the same.
        c.env("LOCAL_INBOX_SPEECH", env!("CARGO_BIN_EXE_inbox"));
        c.env("LOCAL_INBOX_SPEECH_MODEL", format!("{}/speech/model.gguf {SIZE} {}", self.address, self.sha256));
        c.args(args);
        c
    }

    /// What `inbox` prints, or why it stopped.
    fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = self.command(args).output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
        if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
    }

    /// The size of the model once it is there, and of what is there of it.
    fn here(&self) -> (Option<u64>, Option<u64>) {
        let size = |ending: &str| std::fs::metadata(self.at("speech").join(format!("{}.{ending}", &self.sha256[..16]))).ok().map(|m| m.len());
        (size("gguf"), size("part"))
    }

    fn asked(&self) -> Vec<String> {
        self.server.lock().unwrap().asked.clone()
    }

    fn settings(&self) -> String {
        self.run(&["settings", "voice-text"]).unwrap()
    }

    /// A Sokki that can write everything down, or nothing.
    fn sokki(&self, works: bool) {
        use std::os::unix::fs::PermissionsExt;
        let bin = self.at("Sokki.app/Contents/Resources/resources/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("sokki"), if works { "#!/bin/sh\necho bis Donnerstag\n" } else { "#!/bin/sh\necho no ffmpeg >&2\nexit 1\n" }).unwrap();
        std::fs::set_permissions(bin.join("sokki"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn answer(conn: std::net::TcpStream, has: &Mutex<Server>) {
    let mut conn = BufReader::new(conn);
    let mut asked = String::new();
    while !asked.ends_with("\r\n\r\n") {
        if conn.read_line(&mut asked).unwrap() == 0 {
            return;
        }
    }
    let conn = conn.get_mut();
    let mut give = |head: &str, body: &[u8], size: usize| {
        write!(conn, "HTTP/1.1 {head}\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n").unwrap();
        let _ = conn.write_all(body);
    };
    if !asked.starts_with("GET /speech/") {
        let sound = if asked.contains("/media/") { inbox::sokki::TONE } else { b"{}" };
        return give("200 OK", sound, sound.len());
    }
    let mut has = has.lock().unwrap();
    has.asked.push(asked.clone());
    if let Some(code) = has.code {
        return give(&format!("{code} X"), b"", 0);
    }
    let from: usize = asked.lines().find_map(|l| l.strip_prefix("Range: bytes=")?.strip_suffix('-')?.parse().ok()).unwrap_or(0);
    let rest = &has.model[from..];
    let head = if from == 0 { "200 OK".into() } else { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", has.model.len() - 1, has.model.len()) };
    give(&head, &rest[..has.cut.unwrap_or(rest.len()).min(rest.len())], rest.len());
}

#[test]
fn the_model_is_loaded_once_and_nothing_about_the_user_goes_along() {
    let mac = Mac::new();
    assert!(mac.settings().contains("Loads what it takes to understand speech, once: 0 of 0 MB"), "{}", mac.settings());
    for _ in 0..2 {
        // The stand-in for the program can't write anything down.
        assert!(mac.run(&["voice"]).unwrap_err().contains("no voice message can be written down now"));
        assert_eq!(mac.here(), (Some(SIZE as u64), None));
    }
    let host = mac.address.trim_start_matches("http://");
    assert_eq!(mac.asked(), [format!("GET /speech/model.gguf HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Corvy\r\nAccept: */*\r\n\r\n")]);
    assert!(mac.settings().contains("Waits: nothing can be written down right now"), "{}", mac.settings());
}

#[test]
fn it_goes_on_where_it_stopped() {
    let mac = Mac::new();
    mac.server.lock().unwrap().cut = Some(100_000);
    for part in [100_000, 200_000] {
        let why = mac.run(&["voice"]).unwrap_err();
        assert!(why.contains("the speech model could not be loaded"), "{why}");
        assert_eq!(mac.here(), (None, Some(part)));
        assert!(mac.settings().contains("couldn’t be loaded from GitHub"), "{}", mac.settings());
    }
    mac.run(&["voice"]).unwrap_err();
    assert_eq!(mac.here(), (Some(SIZE as u64), None));
    assert!(mac.asked()[2].contains("Range: bytes=200000-\r\n"));
    assert!(!mac.settings().contains("GitHub. Corvy tries again"), "{}", mac.settings());
}

#[test]
fn nothing_but_the_right_file_is_taken() {
    let mac = Mac::new();
    let right = mac.server.lock().unwrap().model.clone();
    let mut other = right.clone();
    other[SIZE / 2] ^= 1;
    for wrong in [other, [&right[..], b"more"].concat()] {
        mac.server.lock().unwrap().model = wrong;
        let why = mac.run(&["voice"]).unwrap_err();
        assert!(why.contains("something else arrived"), "{why}");
        assert_eq!(mac.here(), (None, Some(0)), "it starts again");
    }
    mac.server.lock().unwrap().code = Some(404);
    assert!(mac.run(&["voice"]).unwrap_err().contains("404"));
    assert_eq!(mac.here(), (None, Some(0)));
}

/// No network, no such file on the server, no room: the message waits, the settings
/// say why, and nothing counts as a try.
#[test]
fn what_cannot_be_loaded_now_waits() {
    let mac = Mac::new();
    let voice = |model: String| mac.command(&["voice"]).env("LOCAL_INBOX_SPEECH_MODEL", model).output().unwrap().status.success();
    let says = |model: String| {
        String::from_utf8(mac.command(&["settings", "voice-text"]).env("LOCAL_INBOX_SPEECH_MODEL", model).output().unwrap().stdout).unwrap()
    };
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let away = format!("http://{nobody}/model.gguf {SIZE} {}", mac.sha256);
    let huge = format!("{}/speech/model.gguf {} {}", mac.address, 1u64 << 60, mac.sha256);
    mac.server.lock().unwrap().code = Some(404);
    assert!(mac.run(&["voice"]).unwrap_err().contains("404"));
    assert!(mac.settings().contains("couldn’t be loaded from GitHub. Corvy tries again every 15 minutes"), "{}", mac.settings());
    assert!(!voice(away.clone()) && says(away).contains("couldn’t be loaded from GitHub"));
    let asked = mac.asked().len();
    assert!(!voice(huge.clone()) && says(huge).contains("the disk is too full"));
    assert_eq!(mac.asked().len(), asked, "without room for it, nobody is asked");
    let waits = Store::open(&mac.at("index.sqlite")).unwrap().next_voice_message(jiff::Timestamp::now().as_second()).unwrap();
    assert_eq!(waits.unwrap().0, "$a");
}

#[test]
fn nothing_is_loaded_while_sokki_writes_or_it_is_off() {
    struct Stopped(std::process::Child);
    impl Drop for Stopped {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mac = Mac::new();
    mac.sokki(true);
    assert_eq!(mac.run(&["voice"]).unwrap(), "1 steps done");
    assert!(mac.asked().is_empty());

    // Turned off: the service that runs all the time leaves it alone too.
    let mac = Mac::new();
    mac.run(&["settings", "voice-text", "off"]).unwrap();
    let log = std::fs::File::create(mac.at("log")).unwrap();
    let _index = Stopped(mac.command(&["index"]).stderr(log).spawn().unwrap());
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert!(mac.asked().is_empty());
    mac.run(&["settings", "voice-text", "on"]).unwrap();
    let began = std::time::Instant::now();
    while mac.here().0.is_none() && began.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(mac.here(), (Some(SIZE as u64), None), "and by itself, once it is on");
}

/// Sokki is there and can't: then Corvy gets ready to do it.
#[test]
fn corvy_steps_in_for_a_sokki_that_cannot() {
    let mac = Mac::new();
    mac.sokki(false);
    mac.run(&["voice"]).unwrap_err();
    assert!(mac.asked().is_empty(), "Sokki has its chance first");
    mac.run(&["voice"]).unwrap_err();
    assert_eq!(mac.here(), (Some(SIZE as u64), None));
}

#[test]
fn any_sound_file_can_be_written_down() {
    let mac = Mac::new();
    let file = mac.at("memo.ogg");
    std::fs::write(&file, inbox::sokki::TONE).unwrap();
    let ask = ["voice", file.to_str().unwrap()];
    mac.sokki(true);
    assert_eq!(mac.run(&ask).unwrap(), "bis Donnerstag");
    assert!(mac.asked().is_empty());
    // Sokki can't: the model is loaded for it, at once.
    mac.sokki(false);
    let why = mac.run(&ask).unwrap_err();
    assert!(why.contains("once: 0 MB"), "{why}");
    assert_eq!(mac.here(), (Some(SIZE as u64), None));
    assert!(mac.run(&["voice", "/nowhere.ogg"]).unwrap_err().contains("/nowhere.ogg"));
}

/// With the real program and the real model, if this names them:
/// `CORVY_SPEECH=target/release/corvy-speech CORVY_SPEECH_MODEL=….gguf`, and a sound
/// with words in it, `CORVY_SPEECH_SOUND`.
#[test]
fn a_voice_message_becomes_text() {
    let named = |name: &str| std::env::var(name).ok().map(|p| PathBuf::from(p).canonicalize().unwrap());
    let (Some(program), Some(model), Some(sound)) = (named("CORVY_SPEECH"), named("CORVY_SPEECH_MODEL"), named("CORVY_SPEECH_SOUND")) else {
        eprintln!("skipped: no speech model is named");
        return;
    };
    // SAFETY: nothing else in this test reads or changes the environment.
    unsafe {
        std::env::set_var("LOCAL_INBOX_SPEECH", program);
        std::env::set_var("LOCAL_INBOX_DATA", tempfile::tempdir().unwrap().keep());
        std::env::set_var("LOCAL_INBOX_SPEECH_MODEL", format!("none {} {}", std::fs::metadata(&model).unwrap().len(), "0".repeat(64)));
    }
    let folder = inbox::config::data_dir().join("speech");
    std::fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&model, folder.join("0000000000000000.gguf")).unwrap();
    let transcribe = |sound: &[u8]| inbox::speech::transcribe(sound, inbox::sokki::TIMEOUT, true);
    assert_eq!(transcribe(inbox::sokki::TONE).unwrap(), "", "a sound without words is no failure");
    let began = std::time::Instant::now();
    let text = transcribe(&std::fs::read(sound).unwrap()).unwrap();
    eprintln!("{:.2} s: {text}", began.elapsed().as_secs_f32());
    assert!(text.split_whitespace().count() > 5);
    // What the user records: the recording, and what each network gets out of it.
    use inbox::sound::{encode, samples, wav, Format};
    let (own, ready) = (folder.join("sound.wav"), folder.join("ready"));
    std::fs::write(&own, wav(&samples(&std::fs::canonicalize(std::env::var("CORVY_SPEECH_SOUND").unwrap()).unwrap()).unwrap())).unwrap();
    let words = |t: &str| t.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).collect::<std::collections::BTreeSet<_>>();
    let heard = |file: &std::path::Path| transcribe(&std::fs::read(file).unwrap()).unwrap();
    let same = |now: String, what: &str| {
        let missing = words(&text).difference(&words(&now)).count();
        assert!(missing * 10 <= words(&text).len(), "{what}: {now}");
    };
    same(heard(&own), "the recording");
    for format in [Format::Opus, Format::Aac, Format::M4a] {
        encode(&own, format, &ready).unwrap();
        same(heard(&ready), format.mime());
    }
    std::fs::remove_dir_all(inbox::config::data_dir()).unwrap();
}
