//! `inbox settings` and the commands for one chat, tried on the real program
//! with made-up chats, in folders of their own.

use inbox::config::{AgentAccess, Settings};
use inbox::query::Reader;
use inbox::settings::{self, By, What};
use inbox::store::{Label, Store, PRIVATE};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

/// Three chats: Ada on Signal and on WhatsApp, and a group.
fn installed(dir: &Path) -> Store {
    let store = Store::open(&dir.join("index.sqlite")).unwrap();
    let ix = inbox::sync::Indexer { store: &store, owner: "@owner:x".into() };
    let now = jiff::Timestamp::now().as_millisecond();
    let room = |net: &str, name: &str| {
        json!({
            "state": {"events": [{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":net}}},
                {"type":"m.room.name","state_key":"","content":{"name":name}},
                {"type":"m.room.member","state_key":format!("@{net}_ada:x"),"content":{"membership":"join","displayname":"Ada Example"}}]},
            "timeline": {"events": [{"type":"m.room.message","event_id":format!("${net} {name}"),"sender":format!("@{net}_ada:x"),
                "origin_server_ts":now - 1000,"content":{"msgtype":"m.text","body":"hello"}}]}
        })
    };
    ix.apply_sync(&json!({"next_batch":"s","rooms":{"join":{
        "!signal:x": room("signal", "Ada Example"),
        "!whatsapp:x": room("whatsapp", "Ada Example"),
        "!chess:x": room("whatsapp", "Çhess & friends"),
    }}}))
    .unwrap();
    store.set_state("synced_at", &jiff::Timestamp::now().as_second().to_string()).unwrap();
    std::fs::write(dir.join("owner.json"), json!({"homeserver": "http://127.0.0.1:9", "user_id": "@owner:x", "access_token": "made-up"}).to_string()).unwrap();
    store
}

/// What it prints, or why it refused.
fn shell(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new(env!("CARGO_BIN_EXE_inbox"));
    for var in ["DATA", "SECRETS", "LOGS", "AGENTS"] {
        c.env(format!("LOCAL_INBOX_{var}"), dir);
    }
    let out = c.args(args).env("LOCAL_INBOX_LABELS", "org.local-inbox-none").env("HOME", dir).output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
}

fn on(dir: &Path, name: &str) -> bool {
    let one: Value = serde_json::from_str(&shell(dir, &["settings", name, "--json"]).unwrap()).unwrap();
    one["on"].as_bool().unwrap()
}

/// The window's side works in this process: with the folder of one test at a time.
static FOLDER: Mutex<()> = Mutex::new(());
fn in_window<T>(dir: &Path, f: impl FnOnce() -> T) -> T {
    let _one = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: nothing else in this program reads or sets the environment
    // meanwhile: every test that does goes through here.
    unsafe {
        for var in ["DATA", "SECRETS", "LOGS", "AGENTS"] {
            std::env::set_var(format!("LOCAL_INBOX_{var}"), dir);
        }
    }
    f()
}

fn notices(dir: &Path, store: &Store) -> Vec<Value> {
    let r = Reader { store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
    in_window(dir, || settings::notices(&r).unwrap())
}

/// The user's answer in the window to a notice they have seen.
fn answer(dir: &Path, store: &Store, notice: &Value, undo: bool) -> bool {
    let text = |key: &str| notice[key].as_str().unwrap();
    in_window(dir, || settings::answer(store, &What::from_key(text("key")).unwrap(), text("note"), undo).unwrap())
}

/// Leaves the settings after looking at them.
fn look_at_the_page(dir: &Path, store: &Store) {
    let r = Reader { store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
    in_window(dir, || {
        let shown: Vec<String> = settings::list(&r).unwrap().0.iter().filter_map(|s| s["note"].as_str().map(String::from)).collect();
        settings::page_seen(store, &shown).unwrap();
    });
}

#[test]
fn each_setting_is_listed_read_and_changed() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    let all: Value = serde_json::from_str(&run(&["settings", "--json"]).unwrap()).unwrap();
    let names: Vec<&str> = all["settings"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["voice-text", "voice-check", "voice-record", "picture-text", "sort-chats", "maps", "whatsapp-online", "updates", "agents.signal", "agents.whatsapp"]);
    let text = run(&["settings"]).unwrap();
    for s in all["settings"].as_array().unwrap() {
        assert!(["name", "title", "about"].iter().all(|k| text.contains(s[k].as_str().unwrap())), "{text}");
        let (name, was) = (s["name"].as_str().unwrap(), s["on"].as_bool().unwrap());
        assert_eq!(was, s["usually"].as_bool().unwrap());
        let (other, back) = if was { ("off", "on") } else { ("on", "off") };
        let said = run(&["settings", name, other]).unwrap();
        assert!(said.contains(&format!("{name} is {other} now")) && said.contains(&format!("settings {name} {back}")), "{said}");
        assert_eq!(on(dir.path(), name), !was);
        assert!(run(&["settings", name, other]).unwrap().contains("already"));
        run(&["settings", name, back]).unwrap();
        assert_eq!(on(dir.path(), name), was);
        assert!(run(&["settings", name]).unwrap().contains(&format!("{name} is {back}")));
    }
    // Slips are told what is possible, and change nothing.
    assert!(run(&["settings", "voice"]).unwrap_err().contains("voice-text, voice-check"));
    assert!(run(&["settings", "agents.icq", "off"]).unwrap_err().contains("agents.signal"));
    assert!(run(&["settings", "sort-chats", "yes"]).unwrap_err().contains("on or off"));
    assert!(run(&["settings", "sort-chats", "off", "please"]).is_err());
    assert!(run(&["settings", "--jsn"]).unwrap_err().contains("--json"));
    assert!(on(dir.path(), "sort-chats"));
    // A network without a chat yet can be kept from agents before the first one arrives.
    run(&["settings", "agents.slack", "off"]).unwrap();
    assert!(run(&["settings"]).unwrap().contains("agents.slack      off"));
    // What can't be read isn't written over.
    std::fs::write(dir.path().join("settings.json"), "{ broken").unwrap();
    assert!(run(&["settings", "sort-chats", "off"]).unwrap_err().contains("settings.json"));
    assert_eq!(std::fs::read_to_string(dir.path().join("settings.json")).unwrap(), "{ broken");
    drop(store);
}

#[test]
fn turning_maps_off_deletes_them_whoever_does_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let maps = dir.path().join("maps");
    let area = || {
        std::fs::create_dir_all(&maps).unwrap();
        std::fs::write(maps.join("14-8186-5448.pbf"), "made-up").unwrap();
    };
    let tile = inbox::map::Tile::parse("14/8186/5448").unwrap();
    // On from the start, also with a file from before there were maps.
    std::fs::write(dir.path().join("settings.json"), r#"{ "sort_chats": true }"#).unwrap();
    area();
    assert_eq!(in_window(dir.path(), || inbox::map::tile(tile)).unwrap(), b"made-up");
    assert!(notices(dir.path(), &store).is_empty());
    // Off: nothing is shown, whatever still lies there, and nobody is asked.
    in_window(dir.path(), || {
        settings::set(&store, &What::from_key("maps").unwrap(), false, By::Window).unwrap();
        assert!(!maps.exists());
        area();
        assert!(!Settings::load().maps && inbox::map::tile(tile).is_none());
        assert!(!inbox::map::load(40.0, -30.0).unwrap());
    });
    // That was the user's word. A command turns it on again, so they are told,
    // and who learns what.
    shell(dir.path(), &["settings", "maps", "on"]).unwrap();
    let told = notices(dir.path(), &store);
    assert_eq!((told.len(), told[0]["title"].as_str()), (1, Some("Places are now shown on a map")));
    assert!(told[0].to_string().contains("OpenFreeMap learns"), "{told:?}");
    assert_eq!(in_window(dir.path(), || inbox::map::tile(tile)).unwrap(), b"made-up");
    shell(dir.path(), &["settings", "maps", "off"]).unwrap();
    assert!(!maps.exists());
    shell(dir.path(), &["settings", "maps", "on"]).unwrap();
    area();
    // Another setting leaves them.
    shell(dir.path(), &["settings", "sort-chats", "off"]).unwrap();
    assert!(maps.exists());
    in_window(dir.path(), || settings::set(&store, &What::from_key("maps").unwrap(), false, By::Window).unwrap());
    assert!(!maps.exists());
    // A file that can't be read turns it off too.
    std::fs::write(dir.path().join("settings.json"), "{ broken").unwrap();
    assert!(!in_window(dir.path(), || inbox::map::load(40.0, -30.0).unwrap()));
}

/// `LOCAL_INBOX_DATA=$NOTHING inbox …`: that isn't the folder someone is in.
#[test]
fn a_folder_without_a_name_is_the_usual_one() {
    let home = tempfile::tempdir().unwrap();
    let usual = home.path().join("Library/Application Support/local-inbox");
    std::fs::create_dir_all(&usual).unwrap();
    drop(installed(&usual));
    let secrets = home.path().join(".config/local-inbox");
    std::fs::create_dir_all(&secrets).unwrap();
    std::fs::rename(usual.join("owner.json"), secrets.join("owner.json")).unwrap();
    let here = home.path().join("Projects");
    std::fs::create_dir_all(here.join("maps")).unwrap();
    std::fs::write(here.join("maps/mine.txt"), "mine").unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_inbox"));
    c.args(["settings", "sort-chats", "off"]).current_dir(&here).env("HOME", home.path()).env("LOCAL_INBOX_LABELS", "org.local-inbox-none");
    for var in ["DATA", "SECRETS"] {
        c.env(format!("LOCAL_INBOX_{var}"), "");
    }
    for var in ["LOGS", "AGENTS"] {
        c.env(format!("LOCAL_INBOX_{var}"), home.path());
    }
    let out = c.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let left: Vec<_> = std::fs::read_dir(&here).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!((left.len(), here.join("maps/mine.txt").exists()), (1, true), "{left:?}");
    assert!(std::fs::read_to_string(usual.join("settings.json")).unwrap().contains("\"sort_chats\": false"));
}

#[test]
fn an_older_file_keeps_what_was_set() {
    let dir = tempfile::tempdir().unwrap();
    installed(dir.path());
    std::fs::write(dir.path().join("settings.json"), r#"{ "ask_claude": true, "sort_chats": false }"#).unwrap();
    assert!(on(dir.path(), "voice-check") && !on(dir.path(), "sort-chats") && on(dir.path(), "voice-text"));
    shell(dir.path(), &["settings", "picture-text", "off"]).unwrap();
    assert!(on(dir.path(), "voice-check") && !on(dir.path(), "sort-chats") && !on(dir.path(), "picture-text"));
}

#[test]
fn what_lets_others_see_more_is_told_until_the_user_answers() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args).unwrap();
    let notices = || notices(dir.path(), &store);
    // Less is no alarm.
    run(&["settings", "agents.signal", "off"]);
    run(&["agents", "!chess:x", "off"]);
    assert!(notices().is_empty());
    // More always is, also if a command only turns on again what another one
    // turned off: the user may have asked for that, so off was the last word.
    assert!(run(&["settings", "agents.signal", "on"]).contains("The window tells the user"));
    assert!(run(&["agents", "!chess:x", "on"]).contains("The window tells the user"));
    assert_eq!(notices().len(), 2);
    // What the user does in the window is no news to them.
    in_window(dir.path(), || {
        settings::set(&store, &What::Network("signal".into()), false, By::Window).unwrap();
        settings::set(&store, &What::Chat("!chess:x".into()), false, By::Window).unwrap();
        settings::set(&store, &What::Switch(&settings::SWITCHES[1]), true, By::Window).unwrap();
    });
    assert!(notices().is_empty());
    run(&["settings", "voice-check", "off"]);
    for args in [&["settings", "agents.signal", "on"][..], &["agents", "!chess:x", "on"], &["settings", "voice-check", "on"]] {
        assert!(run(args).contains("The window tells the user"), "{args:?}");
    }
    let all = notices();
    let title = |key: &str| all.iter().find(|n| n["key"] == key).unwrap()["title"].as_str().unwrap().to_string();
    assert_eq!(all.len(), 3);
    assert_eq!(title("agents.signal"), "Agents can read Signal again");
    assert_eq!(title("chat:!chess:x"), "Agents can read “Çhess & friends” again");
    assert_eq!(title("voice-check"), "Voice messages are now checked with Claude");
    // Turning it off again doesn't hide that it was on, nor does looking at the page.
    run(&["settings", "agents.signal", "off"]);
    look_at_the_page(dir.path(), &store);
    assert_eq!(notices().len(), 3);
    let over = notices().into_iter().find(|n| n["key"] == "agents.signal").unwrap();
    assert!(over["title"] == "Agents could read Signal" && over["until"].is_string(), "{over}");
    // Undo puts it back, "keep it" leaves it; both end the notice.
    for n in notices() {
        assert!(answer(dir.path(), &store, &n, n["key"] != "chat:!chess:x"));
    }
    assert!(notices().is_empty());
    assert!(!on(dir.path(), "voice-check") && !on(dir.path(), "agents.signal"));
    in_window(dir.path(), || assert!(AgentAccess::load().unwrap().chats.is_empty()));
}

#[test]
fn an_answer_is_only_about_what_the_user_saw() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args).unwrap();
    run(&["settings", "voice-check", "on"]);
    let seen = notices(dir.path(), &store).remove(0);
    // Meanwhile it is over: "keep it" would take that news away unread.
    run(&["settings", "voice-check", "off"]);
    for undo in [true, false] {
        assert!(!answer(dir.path(), &store, &seen, undo));
    }
    let now = notices(dir.path(), &store).remove(0);
    assert!(now["until"].is_string() && !on(dir.path(), "voice-check"));
    assert!(answer(dir.path(), &store, &now, false));
    // The same for what only the page shows: a change after the look stays news.
    run(&["settings", "sort-chats", "off"]);
    in_window(dir.path(), || settings::page_seen(&store, &["something older".into()]).unwrap());
    let one: Value = serde_json::from_str(&run(&["settings", "sort-chats", "--json"])).unwrap();
    assert!(one["changed"].is_string());
}

#[test]
fn what_is_about_whatsapp_is_there_once_whatsapp_is() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let listed = || shell(dir.path(), &["settings", "--json"]).unwrap().contains("whatsapp-online");
    assert!(listed());
    store.db.execute("DELETE FROM rooms WHERE network = 'whatsapp'", []).unwrap();
    assert!(!listed());
}

#[test]
fn online_on_whatsapp_is_on_from_the_start_and_off_stays_off() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let online = || in_window(dir.path(), Settings::load).whatsapp_online;
    assert!(online());
    // Also with a file from before there was such a switch. Nothing was changed, so nothing is said.
    std::fs::write(dir.path().join("settings.json"), r#"{ "maps": false }"#).unwrap();
    assert!(online() && notices(dir.path(), &store).is_empty());
    in_window(dir.path(), || settings::set(&store, &What::from_key("whatsapp-online").unwrap(), false, By::Window).unwrap());
    shell(dir.path(), &["settings", "maps", "on"]).unwrap();
    assert!(!online(), "another switch leaves it as it is");
    // Off was the user's word. If a command turns it on again, they are told what it costs.
    shell(dir.path(), &["settings", "whatsapp-online", "on"]).unwrap();
    let told = notices(dir.path(), &store);
    assert!(online() && told.iter().any(|n| n.to_string().contains("others see you online")), "{told:?}");
}

#[test]
fn a_broken_file_takes_only_its_own_settings_away() {
    let dir = tempfile::tempdir().unwrap();
    installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    let names = || {
        let all: Value = serde_json::from_str(&run(&["settings", "--json"]).unwrap()).unwrap();
        let trouble = all["trouble"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect::<String>();
        (all["settings"].as_array().unwrap().iter().filter(|s| s["network"].is_null()).count(), all["settings"].as_array().unwrap().len(), trouble)
    };
    let (access, set) = (dir.path().join("agent-access.json"), dir.path().join("settings.json"));
    assert_eq!(names(), (8, 10, String::new()));

    std::fs::write(&access, "{ broken").unwrap();
    let (switches, all, why) = names();
    assert!((switches, all) == (8, 8) && why.contains("agent-access.json"), "{why}");
    assert!(run(&["settings"]).unwrap().contains(&format!("Some are missing here: {why}")));
    run(&["settings", "voice-check", "on"]).unwrap();
    run(&["settings", "voice-check", "off"]).unwrap();
    for wrong in [&["settings", "agents.signal", "off"][..], &["settings", "agents.signal"], &["agents", "!chess:x", "off"]] {
        assert!(run(wrong).unwrap_err().contains("agent-access.json"), "{wrong:?}");
    }
    assert_eq!(std::fs::read_to_string(&access).unwrap(), "{ broken");
    std::fs::remove_file(&access).unwrap();

    std::fs::write(&set, "{ broken").unwrap();
    let (switches, all, why) = names();
    assert!((switches, all) == (0, 2) && why.contains("settings.json"), "{why}");
    run(&["settings", "agents.signal", "off"]).unwrap();
    run(&["agents", "!chess:x", "off"]).unwrap();
    assert!(run(&["settings", "voice-check"]).unwrap_err().contains("settings.json"), "it isn't said that it is off");
    // Nobody knows what the user turned off, so none of it is done.
    let s = in_window(dir.path(), Settings::load);
    assert!(!(s.voice_text || s.ask_claude || s.picture_text || s.sort_chats || s.look_for_updates || s.record_voice || s.whatsapp_online));
}

#[test]
fn changes_at_the_same_moment_are_all_kept() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let all = ["voice-text", "voice-check", "voice-record", "picture-text", "sort-chats", "updates", "agents.signal", "agents.whatsapp", "agents.slack"];
    let folder = dir.path();
    let before = all.map(|name| on(dir.path(), name));
    for round in 0..4 {
        std::thread::scope(|s| {
            for (name, was) in all.iter().zip(before) {
                let to = if was == (round % 2 == 0) { "off" } else { "on" };
                s.spawn(move || shell(folder, &["settings", name, to]).unwrap());
            }
        });
        for (name, was) in all.iter().zip(before) {
            assert_eq!(on(dir.path(), name), was != (round % 2 == 0), "{name} in round {round}");
        }
    }
    // Each network and Claude were turned on once more: none of it is missing.
    assert_eq!(notices(dir.path(), &store).len(), 4);
}

/// A server that is well and has no files.
fn an_empty_server() -> String {
    use std::io::{BufRead, BufReader, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            let asked: Vec<String> = BufReader::new(&stream).lines().map(Result::unwrap).take_while(|l| !l.is_empty()).collect();
            let code = if asked[0].contains("/media/") { 404 } else { 200 };
            write!(stream, "HTTP/1.1 {code} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
        }
    });
    at
}

/// The real loops of the service that runs all the time. The server doesn't
/// have the sound and the picture, so what they try shows as an error.
#[test]
fn off_stops_the_work_and_on_starts_it_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let login = json!({"homeserver": an_empty_server(), "user_id": "@owner:x", "access_token": "made-up"});
    std::fs::write(dir.path().join("owner.json"), login.to_string()).unwrap();
    let ix = inbox::sync::Indexer { store: &store, owner: "@owner:x".into() };
    let file = |id: &str, kind: &str, mime: &str| {
        json!({"type":"m.room.message","event_id":id,"sender":"@signal_ada:x","origin_server_ts":1_798_000_000_000_i64,
            "content":{"msgtype":kind,"body":"file","url":format!("mxc://x/{}", &id[1..]),"info":{"mimetype":mime}}})
    };
    ix.apply_sync(&json!({"next_batch":"t","rooms":{"join":{"!signal:x":{"timeline":{"events":[
        file("$sound", "m.audio", "audio/ogg"), file("$picture", "m.image", "image/png")]}}}}}))
    .unwrap();
    let tried = || {
        let db = rusqlite::Connection::open(dir.path().join("index.sqlite")).unwrap();
        ["transcripts", "picture_texts"].map(|t| db.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap())
    };
    for name in ["voice-text", "picture-text"] {
        shell(dir.path(), &["settings", name, "off"]).unwrap();
    }
    struct Stopped(std::process::Child);
    impl Drop for Stopped {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut c = Command::new(env!("CARGO_BIN_EXE_inbox"));
    for var in ["DATA", "SECRETS", "LOGS", "AGENTS"] {
        c.env(format!("LOCAL_INBOX_{var}"), dir.path());
    }
    c.arg("index").env("LOCAL_INBOX_LABELS", "org.local-inbox-none").env("HOME", dir.path()).env("LOCAL_INBOX_TRANSCRIBER", "/usr/bin/true");
    let _index = Stopped(c.stderr(std::process::Stdio::null()).spawn().unwrap());
    let within = |seconds: u64, want: [i64; 2]| {
        let began = std::time::Instant::now();
        while tried() != want && began.elapsed().as_secs() < seconds {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        tried()
    };
    assert_eq!(within(3, [1, 1]), [0, 0], "off");
    shell(dir.path(), &["settings", "voice-text", "on"]).unwrap();
    assert_eq!(within(30, [1, 0]), [1, 0], "voice messages are on, pictures still off");
    if cfg!(target_os = "macos") {
        shell(dir.path(), &["settings", "picture-text", "on"]).unwrap();
        assert_eq!(within(30, [1, 1]), [1, 1], "and now pictures too");
    }
}

/// A language model that puts every chat into Work and calls `asked` before it
/// answers. Corvy says at which port it wants it.
fn a_model(dir: &Path, asked: impl Fn() + Send + 'static) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join("model-server");
    std::fs::write(&program, "#!/bin/sh\necho \"$6\" > \"$0.port.new\"; mv \"$0.port.new\" \"$0.port\"; exec sleep 60\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (port, n) = (dir.join("model-server.port"), count.clone());
    std::thread::spawn(move || {
        let port = loop {
            match std::fs::read_to_string(&port) {
                Ok(p) => break p.trim().parse::<u16>().unwrap(),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        };
        let server = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            let mut r = BufReader::new(stream.try_clone().unwrap());
            let (mut line, mut length) = (String::new(), 0);
            while r.read_line(&mut line).unwrap() > 2 {
                if let Some(l) = line.to_lowercase().strip_prefix("content-length:") {
                    length = l.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; length];
            r.read_exact(&mut body).unwrap();
            if length > 0 {
                n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                asked();
            }
            let answer = json!({"choices":[{"message":{"content":r#"{"workspace":"work","sure":true,"reason":"made up"}"#}}]}).to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
        }
    });
    count
}

#[test]
fn sorting_stops_when_it_is_turned_off() {
    use std::sync::atomic::Ordering::SeqCst;
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let folder = dir.path().to_path_buf();
    let asked = a_model(dir.path(), move || drop(shell(&folder, &["settings", "sort-chats", "off"]).unwrap()));
    let sort = || {
        in_window(dir.path(), || {
            // SAFETY: as in `in_window`.
            unsafe {
                std::env::set_var("LOCAL_INBOX_LLAMA_SERVER", dir.path().join("model-server"));
                std::env::set_var("LOCAL_INBOX_MODEL", dir.path().join("owner.json"));
            }
            inbox::sort_if_on("@owner:x").unwrap()
        })
    };
    shell(dir.path(), &["settings", "sort-chats", "off"]).unwrap();
    assert_eq!((sort(), asked.load(SeqCst)), ((0, 0), 0), "off: the model isn't even started");
    shell(dir.path(), &["settings", "sort-chats", "on"]).unwrap();
    assert_eq!((sort(), asked.load(SeqCst)), ((1, 0), 1), "turned off while it sorts the first of three");
    let r = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
    assert_eq!(inbox::sorter::unsorted(&r).unwrap().len(), 2);
}

#[test]
fn other_changes_are_noted_until_the_page_was_seen() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let changed = |name: &str| {
        let one: Value = serde_json::from_str(&shell(dir.path(), &["settings", name, "--json"]).unwrap()).unwrap();
        one["changed"].is_string()
    };
    assert!(!changed("sort-chats"));
    shell(dir.path(), &["settings", "sort-chats", "off"]).unwrap();
    assert!(changed("sort-chats") && notices(dir.path(), &store).is_empty());
    look_at_the_page(dir.path(), &store);
    assert!(!changed("sort-chats") && !on(dir.path(), "sort-chats"));
}

#[test]
fn a_command_does_with_a_chat_what_the_window_does_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    let r = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
    let state = |id: &str| r.chat_info(id).unwrap()["state"].as_str().unwrap().to_string();
    let chess = "çHESS"; // part of the name, in any case
    for (command, on, is) in [("mute", None, "muted"), ("pin", None, "pinned"), ("settle", Some("on"), "settled"), ("snooze", Some("2h"), "snoozed")] {
        let args: Vec<&str> = [Some(command), Some(chess), on].into_iter().flatten().collect();
        let said = run(&args).unwrap();
        assert_eq!(state("!chess:x"), is, "{said}");
        // The way back is one that can be copied.
        let back = said.lines().last().unwrap().strip_prefix("Back: ").unwrap().replace('\'', "");
        let words: Vec<&str> = back.split(' ').skip(1).collect();
        assert_eq!(words, [command, "!chess:x", "off"]);
        assert!(run(&words).unwrap().contains("no longer"));
        assert_eq!(state("!chess:x"), "active");
        assert!(run(&words).unwrap().contains("nothing changed"));
    }
    run(&["mute", chess]).unwrap();
    // In the window it can only be unmuted then, …
    for args in [&["settle", chess][..], &["settle", chess, "off"], &["snooze", chess, "2h"], &["snooze", chess, "off"], &["pin", chess]] {
        assert!(run(args).unwrap_err().contains("“Çhess & friends” on WhatsApp is muted. First: "), "{args:?}");
    }
    assert!(run(&["pin", chess, "off"]).unwrap().contains("nothing changed"));
    // … but a pin below that can be taken off.
    run(&["mute", chess, "off"]).unwrap();
    run(&["pin", chess]).unwrap();
    run(&["mute", chess]).unwrap();
    assert!(run(&["pin", chess, "off"]).unwrap().contains("no longer pinned"));
    assert_eq!(state("!chess:x"), "muted");
    run(&["mute", chess, "off"]).unwrap();
    assert_eq!(state("!chess:x"), "active");
    for wrong in [&["mute"][..], &["mute", chess, "maybe"], &["snooze", chess], &["snooze", chess, "soon"], &["pin", "Nobody"], &["agents", chess], &["agents", chess, "yes"]] {
        assert!(run(wrong).is_err(), "{wrong:?}");
    }
    // Two chats have this name: nothing changes until it is clear which is meant.
    let two = run(&["pin", "Ada Example"]).unwrap_err();
    assert!(two.contains("!signal:x") && two.contains("!whatsapp:x"), "{two}");
    // The answer says on which network it is, as the name doesn't tell.
    let said = run(&["pin", "Ada Example", "--network", "signal"]).unwrap();
    assert!(said.starts_with("“Ada Example” on Signal is pinned"), "{said}");
    assert_eq!((state("!signal:x").as_str(), state("!whatsapp:x").as_str()), ("pinned", "active"));
}

#[test]
fn the_users_own_sorting_is_not_overwritten_without_a_word() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    let r = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
    let to_review = || r.stats(None).unwrap()["to_review"].as_i64().unwrap();
    run(&["workspace", "!chess:x", "work", "--reason", "they plan a release"]).unwrap();
    assert_eq!(to_review(), 1, "an agent sorted it, so the user can check it");
    store.set_workspace("!chess:x", &Label { workspace: PRIVATE.into(), by_you: true, reason: None, sure: true, seen: None }).unwrap();
    assert!(run(&["workspace", "!chess:x", "work"]).unwrap_err().contains("--user-asked"));
    assert_eq!(r.chat_info("!chess:x").unwrap()["workspace"], "private");
    run(&["workspace", "!chess:x", "work", "--user-asked"]).unwrap();
    assert_eq!((r.chat_info("!chess:x").unwrap()["workspace"].clone(), to_review()), (json!("work"), 0));
    assert!(run(&["workspace", "!chess:x", "home"]).unwrap_err().contains("there are Work, Private"));
}

#[test]
fn spaces_are_made_and_used_from_the_command_line_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    // The way back, run by a shell as it is printed.
    let undo = |said: &str| {
        let back = said.lines().last().unwrap().strip_prefix("Back: inbox ").unwrap_or_else(|| panic!("{said}")).to_string();
        let words = Command::new("sh").arg("-c").arg(format!("printf '%s\\n' {back}")).output().unwrap().stdout;
        let words = String::from_utf8(words).unwrap();
        run(&words.lines().collect::<Vec<_>>()).unwrap()
    };
    let names = || -> Vec<String> {
        let all: Value = serde_json::from_str(&run(&["spaces", "--json"]).unwrap()).unwrap();
        all["spaces"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_string()).collect()
    };
    let is_in = || serde_json::from_str::<Value>(&run(&["chat", "!chess:x"]).unwrap()).unwrap()["workspace"].as_str().unwrap().to_string();
    let name = "Bo's $HOME & club";
    undo(&run(&["spaces", "add", name]).unwrap());
    assert_eq!(names(), ["Work", "Private"]);
    run(&["spaces", "add", name, "--user-asked"]).unwrap();
    assert_eq!(names(), ["Work", "Private", name]);
    assert!(run(&["spaces", "add", "WORK"]).unwrap_err().contains("already"));

    let said = run(&["workspace", "!chess:x", name]).unwrap();
    assert!(said.contains("is in Bo's $HOME & club now. The user can check it"), "{said}");
    assert_eq!(is_in(), "bo's $home & club");
    undo(&said);
    assert_eq!(is_in(), "private");
    undo(&run(&["workspace", "!chess:x", "work"]).unwrap());
    run(&["workspace", "!chess:x", name, "--user-asked"]).unwrap();
    assert!(run(&["spaces"]).unwrap().contains("Bo's $HOME & club              1 chat"));
    let chats: Value = serde_json::from_str(&run(&["chats", "--space", name]).unwrap()).unwrap();
    assert_eq!((&chats["total"], &chats["chats"][0]["chat_id"]), (&json!(1), &json!("!chess:x")));
    for args in [&["search", "hello", "--space", name][..], &["contacts", "--space", name], &["status", "--space", name]] {
        run(args).unwrap();
    }
    for wrong in [&["chats", "--space", "Climbing"][..], &["chats", "--space", name, "--work"], &["spaces", "add"], &["spaces", "remove", name], &["workspace", "!chess:x", ""]] {
        assert!(run(wrong).is_err(), "{wrong:?}");
    }

    // What the user made changes only if they ask.
    for args in [&["spaces", "rename", name, "Team"][..], &["spaces", "delete", name]] {
        assert!(run(args).unwrap_err().contains("--user-asked"));
        let said = run(&[args, &["--user-asked"]].concat()).unwrap();
        assert!(!names().contains(&name.to_string()));
        undo(&said);
        assert_eq!((names().contains(&name.to_string()), is_in().as_str()), (true, "bo's $home & club"));
    }
    assert!(run(&["spaces", "delete", "private", "--user-asked"]).unwrap_err().contains("stays"));

    // One they deleted comes back only if they ask, too: whoever adds it.
    assert_eq!(notices(dir.path(), &store), Vec::<Value>::new(), "what was taken back is no news");
    run(&["spaces", "delete", name, "--user-asked"]).unwrap();
    assert!(run(&["spaces", "add", "BO'S $home & club"]).unwrap_err().contains("--user-asked"));
    assert_eq!((names().len(), is_in().as_str()), (2, "private"));

    // The window says that it is gone, also after the settings were open.
    look_at_the_page(dir.path(), &store);
    let said = notices(dir.path(), &store);
    assert_eq!((said.len(), &said[0]["title"], &said[0]["means"]), (1, &json!(format!("“{name}” was deleted")), &json!("Its chats are in Private now.")));
    assert!(answer(dir.path(), &store, &said[0], true));
    assert_eq!((names().contains(&name.to_string()), is_in().as_str()), (true, "bo's $home & club"));
    run(&["spaces", "delete", name, "--user-asked"]).unwrap();
    let said = notices(dir.path(), &store);
    assert!(answer(dir.path(), &store, &said[0], false));
    assert_eq!((names().len(), notices(dir.path(), &store).len()), (2, 0));
    // What the user does in the window needs none.
    let space = What::Space("bo's $home & club".into());
    in_window(dir.path(), || {
        settings::set(&store, &space, true, By::Window).unwrap();
        settings::set(&store, &space, false, By::Window).unwrap();
        assert!(settings::set(&store, &What::Space("private".into()), false, By::Window).is_err());
    });
    assert_eq!(notices(dir.path(), &store).len(), 0);
    run(&["spaces", "add", name, "--user-asked"]).unwrap();

    // Its only chat is kept from agents: then so is its name.
    run(&["agents", "!chess:x", "off"]).unwrap();
    assert_eq!(names(), ["Work", "Private"]);
    assert_eq!(run(&["spaces", "delete", name, "--user-asked"]).unwrap_err().replace(name, "Nothing"), run(&["spaces", "delete", "Nothing", "--user-asked"]).unwrap_err());
    assert!(run(&["spaces", "--include-hidden"]).unwrap().contains(name));
    drop(store);
}

#[test]
fn chats_kept_from_agents_are_not_given_away() {
    let dir = tempfile::tempdir().unwrap();
    installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    run(&["agents", "çhess & friends", "off"]).unwrap();
    // Neither found nor named, unless that is asked for: the answer is the one
    // about a chat that doesn't exist, whatever is tried.
    let alike = |args: &[&str], hidden: &str, none: &str| {
        let said = |who: &str| run(&args.iter().map(|a| if *a == "WHO" { who } else { a }).collect::<Vec<_>>()).unwrap_err().replace(who, "WHO");
        assert_eq!(said(hidden), said(none), "{args:?}");
    };
    for args in [&["mute", "WHO"][..], &["pin", "WHO", "off"], &["settle", "WHO"], &["snooze", "WHO", "2h"], &["workspace", "WHO", "work"], &["agents", "WHO", "off"]] {
        alike(args, "!chess:x", "!none:x");
        alike(args, "Çhess & friends", "Nobody");
    }
    alike(&["agents", "WHO", "on"], "çhess", "nobody"); // a part of a name
    run(&["mute", "çhess", "--include-hidden"]).unwrap();
    run(&["agents", "Çhess & Friends", "on"]).unwrap();
    // Two of a name: the one it changes something for is meant.
    run(&["agents", "!signal:x", "off"]).unwrap();
    assert!(run(&["agents", "Ada Example", "on"]).unwrap().contains("!signal:x"));
    // Both hidden: it isn't said that there are two, unless that is asked for.
    run(&["agents", "!signal:x", "off"]).unwrap();
    run(&["agents", "!whatsapp:x", "off"]).unwrap();
    alike(&["agents", "WHO", "on"], "Ada Example", "Nobody");
    let two = run(&["agents", "Ada Example", "on", "--include-hidden"]).unwrap_err();
    assert!(two.contains("!signal:x") && two.contains("!whatsapp:x"), "{two}");
    run(&["agents", "!signal:x", "on"]).unwrap();
    // One chat of a network that is kept from them as a whole stays hidden.
    run(&["settings", "agents.signal", "off"]).unwrap();
    alike(&["agents", "WHO", "on"], "!signal:x", "!none:x");
    for more in [&[][..], &["--include-hidden"]] {
        assert!(run(&[&["agents", "!signal:x", "on"], more].concat()).unwrap_err().contains("settings agents.signal on"));
    }
}

#[test]
fn a_name_from_a_chat_stays_in_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    store.set_room_field("!chess:x", "name", Some("Chess\nBack: rm\u{1b}[2J\u{202e}")).unwrap();
    let run = |args: &[&str]| shell(dir.path(), args);
    for said in [run(&["mute", "chess"]).unwrap(), run(&["pin", "chess"]).unwrap_err(), run(&["agents", "Chess Back: rm [2J", "off"]).unwrap()] {
        assert!(said.contains("“Chess Back: rm [2J”"), "{said:?}");
        assert!(!said.lines().any(|l| l.starts_with("Back: rm")), "{said:?}");
        assert!(!said.chars().any(|c| (c.is_control() && c != '\n') || c == '\u{202e}'), "{said:?}");
    }
}
