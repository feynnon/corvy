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
    /// The model up to this byte; what is behind it has to wait.
    gives: usize,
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
        let server = Arc::new(Mutex::new(Server { model, cut: None, gives: usize::MAX, code: None, asked: vec![] }));
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", l.local_addr().unwrap());
        let login = json!({"homeserver": address, "user_id": "@owner:x", "access_token": "made-up"});
        std::fs::write(dir.path().join("owner.json"), login.to_string()).unwrap();
        let has = server.clone();
        std::thread::spawn(move || {
            for conn in l.incoming() {
                let has = has.clone();
                std::thread::spawn(move || answer(conn.unwrap(), &has));
            }
        });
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
        c.env("LOCAL_INBOX_SPEECH_MODEL", format!("{}/speech/model.gguf {SIZE} {}", self.address, self.sha256)).env("LOCAL_INBOX_METERED", "0");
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

    fn gives(&self, up_to: usize) {
        self.server.lock().unwrap().gives = up_to;
    }

    /// Whoever loads looks once a second whether to go on, and only when something
    /// arrives. So nothing does for longer than that, and then a little more: enough to
    /// look, and never all there is, however fast or slow this Mac is.
    fn gives_later(&self, up_to: usize) {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        self.gives(up_to);
    }

    fn settings(&self) -> String {
        self.run(&["settings", "voice-text"]).unwrap()
    }

    /// A Sokki that can write everything down, or nothing.
    fn sokki(&self, works: bool) {
        self.sokki_is(if works { "echo bis Donnerstag" } else { "echo no ffmpeg >&2; exit 1" });
    }

    fn sokki_is(&self, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let bin = self.at("Sokki.app/Contents/Resources/resources/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("sokki"), format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(bin.join("sokki"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The service that runs all the time, until this is dropped.
    fn service(&self) -> Stopped {
        self.service_over("0")
    }

    fn service_over(&self, metered: &str) -> Stopped {
        let log = std::fs::File::create(self.at("log")).unwrap();
        Stopped(self.command(&["index"]).env("LOCAL_INBOX_METERED", metered).stderr(log).spawn().unwrap())
    }
}

struct Stopped(std::process::Child);
impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn within(seconds: u64, what: impl Fn() -> bool) -> bool {
    let began = std::time::Instant::now();
    while !what() {
        if began.elapsed().as_secs() >= seconds {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    true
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
    let (model, cut, code) = {
        let mut has = has.lock().unwrap();
        has.asked.push(asked.clone());
        (has.model.clone(), has.cut, has.code)
    };
    if let Some(code) = code {
        return give(&format!("{code} X"), b"", 0);
    }
    let from: usize = asked.lines().find_map(|l| l.strip_prefix("Range: bytes=")?.strip_suffix('-')?.parse().ok()).unwrap_or(0);
    let rest = &model[from..];
    let head = if from == 0 { "200 OK".into() } else { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", model.len() - 1, model.len()) };
    give(&head, b"", rest.len());
    let (mut at, end) = (from, from + cut.unwrap_or(rest.len()).min(rest.len()));
    while at < end {
        let up_to = has.lock().unwrap().gives.min(end);
        if at >= up_to {
            std::thread::sleep(std::time::Duration::from_millis(20));
        } else if conn.write_all(&model[at..up_to]).is_err() {
            return; // nobody is there any more
        }
        at = at.max(up_to);
    }
}

#[test]
fn the_model_is_loaded_once_and_nothing_about_the_user_goes_along() {
    let mac = Mac::new();
    // Sokki was here once, and its last meeting never ended: nobody waits for that.
    let meetings = mac.at("Library/Application Support/org.sokki.app/meetings");
    std::fs::create_dir_all(&meetings).unwrap();
    std::fs::write(meetings.join("index.json"), r#"[{"status":{"kind":"processing"}}]"#).unwrap();
    assert!(mac.settings().contains("Downloading what it needs: 0 of 0 MB"), "{}", mac.settings());
    for _ in 0..2 {
        // The stand-in for the program can't write anything down.
        assert!(mac.run(&["voice"]).unwrap_err().contains("no voice message can be written down now"));
        assert_eq!(mac.here(), (Some(SIZE as u64), None));
    }
    let host = mac.address.trim_start_matches("http://");
    assert_eq!(mac.asked(), [format!("GET /speech/model.gguf HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Corvy\r\nAccept: */*\r\n\r\n")]);
    assert!(mac.settings().contains("Nothing can be written down right now"), "{}", mac.settings());
}

#[test]
fn it_goes_on_where_it_stopped() {
    let mac = Mac::new();
    mac.server.lock().unwrap().cut = Some(100_000);
    for part in [100_000, 200_000] {
        let why = mac.run(&["voice"]).unwrap_err();
        assert!(why.contains("the speech model could not be loaded"), "{why}");
        assert_eq!(mac.here(), (None, Some(part)));
        assert!(mac.settings().contains("The download didn’t work"), "{}", mac.settings());
    }
    mac.run(&["voice"]).unwrap_err();
    assert_eq!(mac.here(), (Some(SIZE as u64), None));
    assert!(mac.asked()[2].contains("Range: bytes=200000-\r\n"));
    assert!(!mac.settings().contains("The download didn’t work"), "{}", mac.settings());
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
    assert!(mac.settings().contains("The download didn’t work. Check your internet connection"), "{}", mac.settings());
    assert!(!voice(away.clone()) && says(away).contains("The download didn’t work"));
    let asked = mac.asked().len();
    assert!(!voice(huge.clone()) && says(huge).contains("Your disk is too full"));
    assert_eq!(mac.asked().len(), asked, "without room for it, nobody is asked");
    let waits = Store::open(&mac.at("index.sqlite")).unwrap().next_voice_message(jiff::Timestamp::now().as_second()).unwrap();
    assert_eq!(waits.unwrap().0, "$a");
}

#[test]
fn nothing_is_loaded_while_sokki_writes_or_it_is_off() {
    let mac = Mac::new();
    mac.sokki(true);
    assert_eq!(mac.run(&["voice"]).unwrap(), "1 steps done");
    assert!(mac.asked().is_empty());

    // Turned off: the service that runs all the time leaves it alone too.
    let mac = Mac::new();
    mac.run(&["settings", "voice-text", "off"]).unwrap();
    let _index = mac.service();
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert!(mac.asked().is_empty());
    // By hand it says why, and nobody loads half a gigabyte for one file either.
    let file = mac.at("memo.ogg");
    std::fs::write(&file, inbox::sokki::TONE).unwrap();
    for ask in [&["voice"][..], &["voice", "--load"], &["voice", file.to_str().unwrap()]] {
        let why = mac.run(ask).unwrap_err();
        assert!(why.contains("is turned off") && why.contains("settings voice-text on"), "{why}");
    }
    assert!(mac.asked().is_empty() && mac.here() == (None, None));
    mac.run(&["settings", "voice-text", "on"]).unwrap();
    assert!(within(60, || mac.here() == (Some(SIZE as u64), None)), "and by itself, once it is on");
}

/// Loading takes minutes. Sokki may come meanwhile, or the user turns it off.
#[test]
fn it_stops_loading_what_nobody_needs_any_more() {
    let mac = Mac::new();
    mac.gives(100_000);
    let index = mac.service();
    let some = |mac: &Mac| matches!(mac.here(), (None, Some(1..)));
    assert!(within(60, || some(&mac)));
    // Another one doesn't write into the same file, and that is no failure.
    let why = mac.run(&["voice"]).unwrap_err();
    assert!(why.contains("being loaded already, 0 of 0 MB are here"), "{why}");
    assert!(mac.settings().contains("Downloading what it needs"), "{}", mac.settings());

    mac.run(&["settings", "voice-text", "off"]).unwrap();
    mac.gives_later(200_000);
    assert!(within(60, || mac.here() == (None, None)), "half of it is good for nothing: {:?}", mac.here());
    drop(index);

    let mac = Mac::new();
    mac.gives(100_000);
    let _index = mac.service();
    assert!(within(60, || some(&mac)));
    mac.sokki(true);
    mac.gives_later(200_000);
    let written = || mac.run(&["search", "Donnerstag"]).unwrap_or_default().contains("Donnerstag");
    assert!(within(60, written), "Sokki writes it down");
    assert!(some(&mac), "{:?}", mac.here());
}

/// Half a gigabyte over a phone costs money, or all the user has for a month.
#[test]
fn over_a_phone_it_is_loaded_only_if_the_user_says_so() {
    let mac = Mac::new();
    let run = |args: &[&str]| {
        let out = mac.command(args).env("LOCAL_INBOX_METERED", "1").output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let why = run(&["voice"]);
    assert!(why.contains("the network is a phone’s or saves data") && why.contains("voice --load"), "{why}");
    assert!(run(&["settings", "voice-text"]).contains("Waits for a connection without a data limit"));
    assert!(mac.asked().is_empty());
    // Also when it looks at the network again.
    mac.gives(100_000);
    std::thread::scope(|s| {
        s.spawn(|| {
            within(60, || mac.here().1 > Some(0));
            mac.gives_later(200_000);
            mac.gives_later(usize::MAX);
        });
        assert!(run(&["voice", "--load"]).contains("is there"));
    });
    assert_eq!(mac.here(), (Some(SIZE as u64), None));
    assert!(!run(&["settings", "voice-text"]).contains("Wi-Fi"));
    // Over another network it goes by itself, and nothing is left of that.
    let mac = Mac::new();
    let index = mac.service_over("1");
    assert!(within(60, || mac.settings().contains("Waits for a connection without a data limit")));
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(mac.asked().is_empty() && mac.here() == (None, None));
    drop(index);
    let _index = mac.service();
    assert!(within(60, || mac.here().0.is_some()));
}

/// Loading takes minutes, and the Mac may move to another network meanwhile, or the user
/// turns Low Data Mode on: then it waits there, too, and goes on where it stopped.
#[test]
fn it_also_stops_when_the_network_becomes_a_phones() {
    let mac = Mac::new();
    let network = mac.at("network");
    let becomes = |metered: &str| std::fs::write(&network, metered).unwrap();
    let half = |mac: &Mac| within(60, || matches!(mac.here(), (None, Some(1..))));
    becomes("0");
    mac.gives(100_000);
    let by_hand = mac.command(&["voice"]).env("LOCAL_INBOX_METERED", &network).stderr(std::process::Stdio::piped()).spawn().unwrap();
    assert!(half(&mac));
    becomes("1");
    mac.gives_later(200_000);
    let why = String::from_utf8(by_hand.wait_with_output().unwrap().stderr).unwrap();
    assert!(why.contains("the network is a phone’s or saves data") && !why.contains("turned off"), "{why}");
    assert!(half(&mac) && mac.settings().contains("Waits for a connection without a data limit"), "{:?} {}", mac.here(), mac.settings());

    becomes("0");
    let _index = mac.service_over(network.to_str().unwrap());
    assert!(within(60, || mac.asked().len() == 2 && !mac.settings().contains("Waits for a connection")));
    becomes("1");
    mac.gives_later(290_000);
    assert!(within(60, || mac.settings().contains("Waits for a connection without a data limit")), "{}", mac.settings());
    assert!(half(&mac));
    mac.gives(usize::MAX);
    becomes("0");
    assert!(within(60, || mac.here() == (Some(SIZE as u64), None)), "{:?}", mac.here());
    assert!(!mac.settings().contains("Waits for a connection") && mac.asked()[2].contains("Range: bytes="));
}

/// A disk can break a file and keep its size. Then nothing could be written down for ever.
#[test]
fn a_broken_model_is_loaded_again() {
    let mac = Mac::new();
    mac.run(&["voice", "--load"]).unwrap();
    let model = mac.at("speech").join(format!("{}.gguf", &mac.sha256[..16]));
    let mut broken = std::fs::read(&model).unwrap();
    broken[7] ^= 1;
    std::fs::write(&model, broken).unwrap();
    let why = mac.run(&["voice"]).unwrap_err();
    assert!(why.contains("was broken") && !model.exists(), "{why}");
    mac.run(&["voice", "--load"]).unwrap();
    assert_eq!(std::fs::read(&model).unwrap(), mac.server.lock().unwrap().model);
    assert!(!mac.settings().contains("Nothing can be written down"), "the new one isn't blamed: {}", mac.settings());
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

/// The model can't be loaded, and there is a Sokki that failed: it is asked again, and is
/// what the user hears of, as they can do something about it.
#[test]
fn a_sokki_that_failed_is_not_forgotten_over_that() {
    let mac = Mac::new();
    mac.server.lock().unwrap().code = Some(404);
    mac.sokki(false);
    mac.run(&["voice"]).unwrap_err();
    let why = mac.run(&["voice"]).unwrap_err();
    assert!(why.contains("404") && why.contains("no ffmpeg"), "both reasons: {why}");
    let all: serde_json::Value = serde_json::from_str(&mac.run(&["settings", "voice-text", "--json"]).unwrap()).unwrap();
    assert!(all.to_string().contains("Sokki can’t write anything down right now") && all.to_string().contains("open-sokki"), "{all}");
    mac.sokki(true);
    assert_eq!(mac.run(&["voice"]).unwrap(), "1 steps done");
}

#[test]
fn any_sound_file_can_be_written_down() {
    let mac = Mac::new();
    let file = mac.at("memo.ogg");
    std::fs::write(&file, inbox::sokki::TONE).unwrap();
    let ask = ["voice", file.to_str().unwrap()];
    mac.sokki(true);
    assert_eq!(mac.run(&ask).unwrap(), "bis Donnerstag");
    // Nobody's fault but the file's: no words in it, nothing Sokki can read, no sound.
    mac.sokki_is("exit 0");
    assert_eq!(mac.run(&ask).unwrap(), "");
    std::fs::write(&file, [inbox::sokki::TONE, b"broken"].concat()).unwrap();
    mac.sokki_is("grep -q broken \"$2\" && { echo could not read audio >&2; exit 1; }; exit 0");
    assert!(mac.run(&ask).unwrap_err().contains("could not read audio"));
    let letter = mac.at("letter.txt");
    std::fs::write(&letter, "Dear Ada").unwrap();
    for sokki in ["exit 0", "exit 1"] {
        mac.sokki_is(sokki);
        assert!(mac.run(&["voice", letter.to_str().unwrap()]).unwrap_err().contains("no sound Corvy knows"));
    }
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
    // As it is in a release: signed so that macOS ignores what comes from outside. What it
    // made ready for the graphics chip must be there the second time all the same.
    let release = inbox::config::data_dir().join("corvy-speech");
    std::fs::copy(std::env::var("CORVY_SPEECH").unwrap(), &release).unwrap();
    assert!(Command::new("codesign").args(["--force", "--options", "runtime", "--sign", "-"]).arg(&release).status().unwrap().success());
    // SAFETY: as above.
    unsafe { std::env::set_var("LOCAL_INBOX_SPEECH", &release) };
    transcribe(inbox::sokki::TONE).unwrap();
    let began = std::time::Instant::now();
    transcribe(inbox::sokki::TONE).unwrap();
    assert!(began.elapsed().as_secs() < 3, "every message takes {:?}", began.elapsed());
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
