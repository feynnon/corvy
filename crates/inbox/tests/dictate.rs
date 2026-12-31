//! What the user dictates: who writes it down, and what is said before anyone listens
//! if nobody can. One test, as the environment is one for all of a program.

use inbox::store::Store;
use inbox::{can_dictate, config, write_down_dictated, NoDictation};
use sha2::{Digest, Sha256};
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
    let model = vec![0; 7_000_000];
    let sha256: String = Sha256::digest(&model).iter().map(|b| format!("{b:02x}")).collect();
    let speech = |ending: &str| at("data/speech").join(format!("{}.{ending}", &sha256[..16]));
    // SAFETY: nothing else in this program reads or changes the environment.
    unsafe {
        std::env::remove_var("LOCAL_INBOX_TRANSCRIBER");
        for (name, value) in [("HOME", mac.path().into()), ("LOCAL_INBOX_DATA", at("data")), ("LOCAL_INBOX_SOKKI", at("Sokki.app")), ("LOCAL_INBOX_SPEECH", env!("CARGO_BIN_EXE_inbox").into())] {
            std::env::set_var(name, value);
        }
        std::env::set_var("LOCAL_INBOX_SPEECH_MODEL", format!("http://127.0.0.1:9/model 7000000 {sha256}"));
    }
    std::fs::create_dir_all(config::data_dir().join("speech")).unwrap();
    let store = Store::open(&config::index_path()).unwrap();
    let says = |it: Result<(), NoDictation>, what: &str| match it {
        Err(NoDictation::Because(why)) => assert!(why.contains(what), "{why}"),
        other => panic!("{other:?} instead of {what}"),
    };
    let because = |what: &str| says(can_dictate(&store), what);

    // Nobody is there yet: Corvy loads what it takes, can't, or isn't to.
    std::fs::write(speech("part"), &model[..3_000_000]).unwrap();
    because("still loading what it takes to understand speech: 3 of 7 MB are here");
    store.set_state("speech_model_failed", "1 404").unwrap();
    because("couldn’t be loaded from GitHub");
    store.set_state("speech_model_failed", "metered").unwrap();
    because("550 MB, too much for a phone’s hotspot or Low Data Mode. Corvy loads it by itself on the next Wi-Fi.");
    std::fs::write(config::data_dir().join("settings.json"), r#"{"voice_text":false}"#).unwrap();
    assert_eq!(can_dictate(&store), Err(NoDictation::Off));
    let sound = at("sound.wav");
    std::fs::write(&sound, "bis Donnerstag").unwrap();
    assert_eq!(write_down_dictated(&sound), Err(NoDictation::Off), "also if that was said a moment ago");

    // Sokki is: it gets the recording itself. What it doesn't hear is no mistake.
    let sokki = at("Sokki.app/Contents/Resources/resources/bin/sokki");
    script(&sokki, "#!/bin/sh\ncat \"$2\"\n");
    assert_eq!(can_dictate(&store), Ok(()));
    assert_eq!(write_down_dictated(&sound).unwrap(), "bis Donnerstag");
    std::fs::write(&sound, "").unwrap();
    assert_eq!(write_down_dictated(&sound).unwrap(), "");
    let heard = || write_down_dictated(&sound).map(drop);
    let within = |seconds, what: &dyn Fn() -> bool| (0..seconds * 20).any(|_| what() || { std::thread::sleep(std::time::Duration::from_millis(50)); false });
    let failed = || store.get_state("sokki_failed").unwrap().is_some_and(|f| !f.is_empty());
    // It can't do this one, but others: `tried` says that it was asked for one.
    let tone = at("tone.ogg");
    std::fs::write(&tone, inbox::sokki::TONE).unwrap();
    let tried = at("tried");
    let sokki_is = |with_a_tone: &str| script(&sokki, &format!("#!/bin/sh\ncmp -s \"$2\" '{}' && {{ touch '{}'; {with_a_tone}; }}\necho no ffmpeg >&2\nexit 1\n", tone.display(), tried.display()));
    sokki_is("exit 0");
    says(heard(), "Sokki couldn’t write it down. Open Sokki");
    assert!(within(60, &|| tried.exists()));
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!failed(), "it isn't to blame for that");
    // It can do nothing at all: that is noted, so that Corvy gets ready to do it. However
    // long it takes to find out, who dictated hears at once that it went wrong.
    let go = at("go");
    sokki_is(&format!("while [ ! -e '{}' ]; do sleep 0.05; done; exit 1", go.display()));
    says(heard(), "Sokki couldn’t write it down. Open Sokki");
    says(heard(), "Sokki couldn’t write it down. Open Sokki");
    assert!(!failed());
    std::fs::write(&go, "").unwrap();
    // Said again, in case the look into the one before wasn't over; so below.
    assert!(within(60, &|| failed() || heard().is_ok()));
    script(&sokki, "#!/bin/sh\necho well again\n");
    assert!(within(60, &|| write_down_dictated(&sound).unwrap() == "well again" && !failed()), "it isn't held against it any more");

    // It would only answer after its meeting, so it isn't asked.
    script(&sokki, "#!/bin/sh\necho asked\n");
    let meetings = at("Library/Application Support/org.sokki.app/meetings");
    std::fs::create_dir_all(&meetings).unwrap();
    std::fs::write(meetings.join("index.json"), r#"[{"status":{"kind":"recording"}}]"#).unwrap();
    because("Sokki is busy with a meeting");
    says(heard(), "Sokki is busy with a meeting");
    // Corvy can meanwhile, if it has what it takes. (This stand-in only says that it was asked.)
    std::fs::write(speech("gguf"), &model).unwrap();
    assert_eq!(can_dictate(&store), Ok(()));
    if cfg!(target_os = "macos") {
        says(heard(), "It couldn’t be written down.");
        assert!(speech("gguf").exists());
        // Its file broke on the disk: it is loaded again.
        std::fs::write(speech("gguf"), [&model[1..], b"x"].concat()).unwrap();
        says(heard(), "It couldn’t be written down.");
        assert!(within(60, &|| !speech("gguf").exists() || heard().is_ok()));
    }
    // The meeting of a Sokki that was taken off this Mac never ends.
    let away = at("Trash.app");
    std::fs::rename(at("Sokki.app"), &away).unwrap();
    assert_eq!(can_dictate(&store), Err(NoDictation::Off));
    std::fs::rename(&away, at("Sokki.app")).unwrap();
    because("Sokki is busy with a meeting");
    std::fs::write(meetings.join("index.json"), "[]").unwrap();
    assert_eq!(write_down_dictated(&sound).unwrap(), "asked", "Sokki comes first again");
}
