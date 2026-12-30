//! What the user dictates: who writes it down, and what is said before anyone listens
//! if nobody can. One test, as the environment is one for all of a program.

use inbox::store::Store;
use inbox::{can_dictate, config, write_down_dictated, NoDictation};
use std::path::Path;

fn script(at: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn whoever_can_do_it_at_once_writes_it_down_and_else_it_says_why_not() {
    let mac = tempfile::tempdir().unwrap();
    let at = |name: &str| mac.path().join(name);
    // SAFETY: nothing else in this program reads or changes the environment.
    unsafe {
        std::env::remove_var("LOCAL_INBOX_TRANSCRIBER");
        for (name, value) in [("HOME", mac.path().into()), ("LOCAL_INBOX_DATA", at("data")), ("LOCAL_INBOX_SOKKI", at("Sokki.app")), ("LOCAL_INBOX_SPEECH", env!("CARGO_BIN_EXE_inbox").into())] {
            std::env::set_var(name, value);
        }
        std::env::set_var("LOCAL_INBOX_SPEECH_MODEL", format!("http://127.0.0.1:9/model 7000000 {}", "0".repeat(64)));
    }
    std::fs::create_dir_all(config::data_dir().join("speech")).unwrap();
    let store = Store::open(&config::index_path()).unwrap();
    let because = |what: &str| match can_dictate(&store) {
        Err(NoDictation::Because(why)) => assert!(why.contains(what), "{why}"),
        other => panic!("{other:?} instead of {what}"),
    };

    // Nobody is there yet: Corvy loads what it takes, can't, or isn't to.
    std::fs::write(config::data_dir().join("speech/0000000000000000.part"), vec![0; 3_000_000]).unwrap();
    because("still loading what it takes to understand speech: 3 of 7 MB are here");
    store.set_state("speech_model_failed", "1 404").unwrap();
    because("couldn’t be loaded from GitHub");
    std::fs::write(config::data_dir().join("settings.json"), r#"{"voice_text":false}"#).unwrap();
    assert_eq!(can_dictate(&store), Err(NoDictation::Off));

    // Sokki is: it gets the recording itself. What it doesn't hear is no mistake.
    let sokki = at("Sokki.app/Contents/Resources/resources/bin/sokki");
    let sound = at("sound.wav");
    std::fs::write(&sound, "bis Donnerstag").unwrap();
    script(&sokki, "#!/bin/sh\ncat \"$2\"\n");
    assert_eq!(can_dictate(&store), Ok(()));
    assert_eq!(write_down_dictated(&sound).unwrap(), "bis Donnerstag");
    std::fs::write(&sound, "").unwrap();
    assert_eq!(write_down_dictated(&sound).unwrap(), "");
    script(&sokki, "#!/bin/sh\necho no ffmpeg >&2\nexit 1\n");
    let why = write_down_dictated(&sound).unwrap_err().to_string();
    assert!(why.starts_with("Sokki couldn’t write it down. Open Sokki"), "{why}");

    // It would only answer after its meeting, so it isn't asked.
    script(&sokki, "#!/bin/sh\necho asked\n");
    let meetings = at("Library/Application Support/org.sokki.app/meetings");
    std::fs::create_dir_all(&meetings).unwrap();
    std::fs::write(meetings.join("index.json"), r#"[{"status":{"kind":"recording"}}]"#).unwrap();
    because("Sokki is busy with a meeting");
    assert_eq!(write_down_dictated(&sound).unwrap_err().to_string(), "Nobody on this Mac can write it down right now.");
    // Corvy can meanwhile, if it has what it takes. (This stand-in only says that it was asked.)
    std::fs::write(config::data_dir().join("speech/0000000000000000.gguf"), vec![0; 7_000_000]).unwrap();
    assert_eq!(can_dictate(&store), Ok(()));
    if cfg!(target_os = "macos") {
        assert_eq!(write_down_dictated(&sound).unwrap_err().to_string(), "It couldn’t be written down.");
    }
    std::fs::write(meetings.join("index.json"), "[]").unwrap();
    assert_eq!(write_down_dictated(&sound).unwrap(), "asked", "Sokki comes first again");
}
