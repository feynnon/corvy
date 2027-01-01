//! A voice message on its way into another chat, with the real program: read in
//! the sandbox, written anew in the format of the network it goes to.
#![cfg(target_os = "macos")]

use inbox::store::Store;
use inbox::{sound, voice::Way};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const INBOX: &str = env!("CARGO_BIN_EXE_inbox");
/// A second, as WhatsApp sends it.
const TONE: &[u8] = include_bytes!("tone.ogg");

fn way(network: &str, voice: &str) -> Way {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
    store.ensure_room("!r:x", "join").unwrap();
    store.db.execute("UPDATE rooms SET network = ?1", [network]).unwrap();
    store.set_files_taken("!r:x", Some(&format!(r#"{{"m.file":{{"mime_types":{{"*/*":2}}}},"org.matrix.msc3245.voice":{voice}}}"#))).unwrap();
    Way::of(&store, "!r:x").unwrap().unwrap()
}

#[test]
fn a_voice_message_goes_on_as_one_whatever_the_network() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("Voice message.ogg");
    std::fs::write(&original, TONE).unwrap();
    let ways = [
        ("signal", r#"{"mime_types":{"audio/aac":2},"max_duration":3600}"#, "Voice message.aac", "audio/aac"),
        ("whatsapp", r#"{"mime_types":{"audio/ogg; codecs=opus":2}}"#, "Voice message.ogg", "audio/ogg; codecs=opus"),
        ("slack", r#"{"mime_types":{"audio/mp4":2},"max_duration":300}"#, "Voice message.m4a", "audio/mp4"),
    ];
    for (network, takes, name, mime) in ways {
        let folder = dir.path().join(network);
        std::fs::create_dir(&folder).unwrap();
        let ready = way(network, takes).pass_on(Path::new(INBOX), &original, &folder, 1).unwrap();
        assert_eq!((ready.looks(), ready.name.as_str(), ready.mime.as_str()), ("voice", name, mime));
        assert!((950..1100).contains(&ready.ms.unwrap()), "{network}: {:?} ms", ready.ms);
        assert!(ready.wave.unwrap().iter().any(|loud| *loud > 5), "{network}: silence");
        assert!(std::fs::read(&ready.path).unwrap().len() > 1000);
        assert!(!folder.join("sound.wav").exists());
    }
    assert_eq!(std::fs::read(&original).unwrap(), TONE);
}

#[test]
fn what_is_too_long_or_no_sound_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let put = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let slack = way("slack", r#"{"mime_types":{"audio/mp4":2},"max_duration":3}"#);
    let long = put("long.wav", &sound::wav(&vec![0.2; 5 * sound::RATE as usize]));
    let why = |file: &Path| slack.pass_on(Path::new(INBOX), file, dir.path(), 0).unwrap_err().to_string();
    assert_eq!(why(&long), "it is too long for this chat");
    for (name, bytes) in [("a.ogg", &b"OggS and nothing"[..]), ("b.ogg", &[0; 4096]), ("c.ogg", b"<script>")] {
        assert_eq!(why(&put(name, bytes)), "it can’t be read as a sound");
    }
    assert!(!dir.path().join("sound.wav").exists());
}

/// Then the file goes as it is, and not a voice message that breaks off.
#[test]
fn of_a_damaged_one_nobody_gets_half() {
    let dir = tempfile::tempdir().unwrap();
    let whatsapp = way("whatsapp", r#"{"mime_types":{"audio/ogg; codecs=opus":2}}"#);
    let recording = dir.path().join("long.wav");
    let tone: Vec<f32> = (0..10 * sound::RATE).map(|i| (i as f32 / 16.0).sin() / 3.0).collect();
    std::fs::write(&recording, sound::wav(&tone)).unwrap();
    let mut ogg = std::fs::read(whatsapp.ready(&recording, dir.path()).unwrap().path).unwrap();
    let pass_on = |ogg: &[u8], lasts| {
        let file = dir.path().join("Voice message.ogg");
        std::fs::write(&file, ogg).unwrap();
        whatsapp.pass_on(Path::new(INBOX), &file, dir.path(), lasts).map(|ready| ready.ms.unwrap()).map_err(|e| e.to_string())
    };
    // The networks don't say it to the millisecond.
    for lasts in [0, 9, 10, 11, 12] {
        assert!((9_900..10_100).contains(&pass_on(&ogg, lasts).unwrap()), "{lasts}");
    }
    let pages: Vec<usize> = (0..ogg.len() - 4).filter(|i| &ogg[*i..i + 4] == b"OggS").collect();
    let page = pages[pages.len() / 2];
    ogg[page..page + 4].fill(b'x');
    let read = pass_on(&ogg, 0).unwrap();
    assert!((1000..8000).contains(&read), "{read} ms");
    assert_eq!(pass_on(&ogg, 10).unwrap_err(), format!("only {} of 10 seconds can be read", read / 1000));
}

/// What strangers sent is never opened by a program that can reach anything.
#[test]
fn a_sound_is_only_read_in_the_sandbox() {
    let mut open = Command::new(INBOX).arg("sound-plain").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = open.stdin.take().unwrap().write_all(TONE);
    let out = open.wait_with_output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("only read in the sandbox"));
}
