//! `inbox settings` and the commands for one chat, tried on the real program
//! with made-up chats, in folders of their own.

use inbox::config::AgentAccess;
use inbox::query::Reader;
use inbox::settings::{self, By, What};
use inbox::store::{Label, Store, Workspace};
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

#[test]
fn each_setting_is_listed_read_and_changed() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    let all: Value = serde_json::from_str(&run(&["settings", "--json"]).unwrap()).unwrap();
    let names: Vec<&str> = all["settings"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["voice-text", "voice-check", "picture-text", "sort-chats", "agents.signal", "agents.whatsapp"]);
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
    // As it was is none either, …
    run(&["settings", "agents.signal", "on"]);
    assert!(notices().is_empty());
    // … but more than the user had is.
    in_window(dir.path(), || {
        settings::set(&store, &What::Network("signal".into()), false, By::Window).unwrap();
        settings::set(&store, &What::Chat("!chess:x".into()), false, By::Window).unwrap();
        settings::undo(&store, &What::Chat("!chess:x".into())).unwrap();
        settings::set(&store, &What::Chat("!chess:x".into()), false, By::Window).unwrap();
    });
    assert!(run(&["settings", "agents.signal", "on"]).contains("The window tells the user"));
    assert!(run(&["agents", "!chess:x", "on"]).contains("The window tells the user"));
    run(&["settings", "voice-check", "on"]);
    let all = notices();
    let title = |key: &str| all.iter().find(|n| n["key"] == key).unwrap()["title"].as_str().unwrap().to_string();
    assert_eq!(all.len(), 3);
    assert_eq!(title("agents.signal"), "Agents can read Signal again");
    assert_eq!(title("chat:!chess:x"), "Agents can read “Çhess & friends” again");
    assert_eq!(title("voice-check"), "Voice messages are now checked with Claude");
    // Turning it off again doesn't hide that it was on, nor does looking at the page.
    run(&["settings", "agents.signal", "off"]);
    in_window(dir.path(), || settings::page_seen(&store).unwrap());
    let over = notices().into_iter().find(|n| n["key"] == "agents.signal").unwrap();
    assert!(over["title"] == "Agents could read Signal" && over["until"].is_string(), "{over}");
    // Undo puts it back, "keep it" leaves it; both end the notice.
    in_window(dir.path(), || {
        settings::undo(&store, &What::from_key("voice-check").unwrap()).unwrap();
        settings::undo(&store, &What::from_key("agents.signal").unwrap()).unwrap();
        settings::seen(&store, &What::from_key("chat:!chess:x").unwrap()).unwrap();
    });
    assert!(notices().is_empty());
    assert!(!on(dir.path(), "voice-check") && !on(dir.path(), "agents.signal"));
    in_window(dir.path(), || assert!(AgentAccess::load().unwrap().chats.is_empty()));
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
    in_window(dir.path(), || settings::page_seen(&store).unwrap());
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
    assert!(run(&["settle", chess]).unwrap_err().contains("is muted"), "in the window it can only be unmuted then");
    for wrong in [&["mute"][..], &["mute", chess, "maybe"], &["snooze", chess], &["snooze", chess, "soon"], &["pin", "Nobody"], &["agents", chess], &["agents", chess, "yes"]] {
        assert!(run(wrong).is_err(), "{wrong:?}");
    }
    // Two chats have this name: nothing changes until it is clear which is meant.
    let two = run(&["pin", "Ada Example"]).unwrap_err();
    assert!(two.contains("!signal:x") && two.contains("!whatsapp:x"), "{two}");
    run(&["pin", "Ada Example", "--network", "signal"]).unwrap();
    assert_eq!((state("!signal:x").as_str(), state("!whatsapp:x").as_str()), ("pinned", "active"));
}

#[test]
fn the_users_own_sorting_is_not_overwritten_without_a_word() {
    let dir = tempfile::tempdir().unwrap();
    let store = installed(dir.path());
    let run = |args: &[&str]| shell(dir.path(), args);
    let r = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: false };
    let to_review = || r.stats(None).unwrap()["workspaces"]["to_review"].as_i64().unwrap();
    run(&["workspace", "!chess:x", "work", "--reason", "they plan a release"]).unwrap();
    assert_eq!(to_review(), 1, "an agent sorted it, so the user can check it");
    store.set_workspace("!chess:x", &Label { workspace: Workspace::Private, by_you: true, reason: None, sure: true, seen: None }).unwrap();
    assert!(run(&["workspace", "!chess:x", "work"]).unwrap_err().contains("--user-asked"));
    assert_eq!(r.chat_info("!chess:x").unwrap()["workspace"], "private");
    run(&["workspace", "!chess:x", "work", "--user-asked"]).unwrap();
    assert_eq!((r.chat_info("!chess:x").unwrap()["workspace"].clone(), to_review()), (json!("work"), 0));
    assert!(run(&["workspace", "!chess:x", "home"]).is_err());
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
