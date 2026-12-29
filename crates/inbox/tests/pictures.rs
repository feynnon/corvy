//! Reading pictures with the real program, in its sandbox.
#![cfg(target_os = "macos")]

use inbox::ocr;
use std::path::Path;
use std::process::{Command, Stdio};

const INBOX: &str = env!("CARGO_BIN_EXE_inbox");
const SCREENSHOT: &[u8] = include_bytes!("screenshot.png");

#[test]
fn a_screenshot_is_read_and_a_broken_picture_is_an_error() {
    let inbox = Path::new(INBOX);
    ocr::check(inbox).unwrap();
    assert_eq!(
        ocr::text_in(inbox, SCREENSHOT).unwrap(),
        "Dein Paket kommt am Freitag\n\nWir haben deine Bestellung heute verschickt. Sie kommt am Freitag zwischen 8 und 12 Uhr. Für die Übergabe brauchst du nur deinen Namen.\n\nJacke, Größe M\n59,90 €"
    );
    assert!(ocr::text_in(inbox, b"not a picture").is_err());
    assert!(ocr::text_in(inbox, b"\xff\xd8\xff only the start").is_err());
}

/// The window draws pictures itself. Inside an app, macOS asks which one it is.
#[test]
fn it_works_inside_an_app_too() {
    let dir = tempfile::tempdir().unwrap();
    let contents = dir.path().join("Made Up.app/Contents");
    std::fs::create_dir_all(contents.join("MacOS")).unwrap();
    let info = r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>org.example.made-up</string></dict></plist>"#;
    std::fs::write(contents.join("Info.plist"), info).unwrap();
    let program = contents.join("MacOS/inbox");
    std::fs::copy(INBOX, &program).unwrap();
    assert!(ocr::text_in(&program, SCREENSHOT).unwrap().contains("Freitag"));
}

/// The same screenshot in the formats people send, and in others.
#[test]
fn only_the_formats_people_send_are_opened() {
    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("a.png");
    std::fs::write(&png, SCREENSHOT).unwrap();
    for (format, sent) in
        [("jpeg", true), ("heic", true), ("gif", true), ("tiff", false), ("jp2", false), ("bmp", false), ("psd", false)]
    {
        let other = dir.path().join(format);
        let made = Command::new("/usr/bin/sips").args(["-s", "format", format]).arg(&png).arg("--out").arg(&other).output();
        assert!(made.unwrap().status.success(), "{format}");
        match ocr::text_in(Path::new(INBOX), &std::fs::read(&other).unwrap()) {
            Ok(text) => assert!(sent && text.contains("Paket kommt am Freitag"), "{format}: {text}"),
            Err(e) => assert!(!sent && e.to_string().starts_with("not a JPEG"), "{format}: {e}"),
        }
    }
}

/// Runs `program` under the rules pictures are read under; says whether macOS
/// refused what it wanted.
fn refused(program: &str, args: &[&str]) -> bool {
    let out = ocr::in_sandbox(Path::new(program)).unwrap().args(args).stdin(Stdio::null()).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    // "sandbox-exec: …" would mean that it never started.
    !out.status.success() && out.stdout.is_empty() && said.contains("Operation not permitted") && !said.contains("sandbox-exec")
}

#[test]
fn the_process_reaches_no_files_no_network_and_no_other_programs() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "made up").unwrap();
    let new = dir.path().join("new");
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port().to_string();
    let tries: [(&str, &[&str]); 5] = [
        ("/bin/cat", &[file.to_str().unwrap()]),
        ("/bin/ls", &[dir.path().to_str().unwrap()]),
        ("/usr/bin/touch", &[new.to_str().unwrap()]),
        ("/usr/bin/nc", &["-v", "-z", "127.0.0.1", &port]),
        ("/usr/bin/env", &["/bin/echo", "started"]),
    ];
    for (program, args) in tries {
        let free = Command::new(program).args(args).stdin(Stdio::null()).output().unwrap();
        assert!(free.status.success(), "{program} on its own: {free:?}");
        let _ = std::fs::remove_file(&new);
        assert!(refused(program, args), "{program}");
    }
    assert!(!new.exists());
    // The places it is about, where Corvy is installed.
    for place in [inbox::config::secrets_dir(), inbox::config::data_dir()] {
        assert!(!place.exists() || refused("/bin/ls", &[place.to_str().unwrap()]), "{place:?}");
    }
    assert!(refused("/usr/bin/nc", &["-v", "-z", "127.0.0.1", "29300"]));
}

/// `inbox` itself, with an owner's login made for it.
#[test]
fn the_program_gets_at_nothing_in_there_and_reads_no_picture_outside() {
    let dir = tempfile::tempdir().unwrap();
    let login = r#"{"homeserver":"http://127.0.0.1:1","user_id":"@owner:x","access_token":"made-up"}"#;
    std::fs::write(dir.path().join("owner.json"), login).unwrap();
    let ask = |mut c: Command| {
        let c = c.arg("chats").env("LOCAL_INBOX_DATA", dir.path()).env("LOCAL_INBOX_SECRETS", dir.path());
        c.output().unwrap()
    };
    inbox::store::Store::open(&dir.path().join("index.sqlite")).unwrap();
    assert!(ask(Command::new(INBOX)).status.success());
    let held = ask(ocr::in_sandbox(Path::new(INBOX)).unwrap());
    assert!(String::from_utf8_lossy(&held.stderr).contains("Operation not permitted"), "{held:?}");

    let picture = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/screenshot.png")).unwrap();
    let outside = Command::new(INBOX).arg("picture-text").stdin(picture).output().unwrap();
    assert!(!outside.status.success() && outside.stdout.is_empty(), "{outside:?}");
    // Without the sandbox there is an error, never a picture that was read.
    assert!(ocr::text_in(Path::new("/nowhere/inbox"), SCREENSHOT).is_err());
}
