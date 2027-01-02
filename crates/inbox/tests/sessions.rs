//! With the first lock the sessions from before an update end (`locks::end_old_sessions`).
//! Here with the real program, how they are found: after the update their file is gone. None
//! but those of this test are ended.
#![cfg(target_os = "macos")]

mod corvy;

use corvy::{Corvy, Program};
use inbox::locks::serves;
use inbox::processes::{mine, Process};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The program as it lies in the app.
fn installs(at: &Path) -> PathBuf {
    let inbox = at.join("Corvy.app/Contents/Helpers/inbox");
    let _ = std::fs::remove_dir_all(at.join("Corvy.app"));
    std::fs::create_dir_all(inbox.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_inbox"), &inbox).unwrap();
    inbox.canonicalize().unwrap()
}

#[test]
fn old_sessions_are_found_by_whatever_name_they_were_started() {
    let corvy = Corvy::new();
    let (here, elsewhere) = (installs(corvy.folder()), installs(&corvy.folder().join("elsewhere")));
    let link = corvy.folder().join("corvy");
    std::os::unix::fs::symlink(&here, &link).unwrap();
    let starts = |program: &Path, what: &str| Program(corvy.within(Command::new(program)).arg(what).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap());
    let mut ours = [starts(&link, "mcp"), starts(&link, "door"), starts(&here, "mcp")];
    let others = [starts(&elsewhere, "mcp"), starts(&elsewhere, "door")];
    let number = |p: &Program| p.0.id() as i32;
    let found = || -> Vec<Process> { mine().unwrap().into_iter().filter(|p| serves(p, &here) && ours.iter().chain(&others).any(|o| number(o) == p.number)).collect() };
    let mut wanted = ours.each_ref().map(number);
    wanted.sort();
    let old = corvy.folder().join("old");
    // Before an update, while it goes on, and after it.
    let steps: [&dyn Fn(); 3] = [
        &|| (),
        &|| {
            std::fs::rename(corvy.folder().join("Corvy.app"), &old).unwrap();
            installs(corvy.folder());
        },
        &|| std::fs::remove_dir_all(&old).unwrap(),
    ];
    for step in steps {
        step();
        let mut all = found();
        all.sort_by_key(|p| p.number);
        assert_eq!(all.iter().map(|p| p.number).collect::<Vec<_>>(), wanted);
    }
    assert!(found().iter().all(|p| p.program.is_none()), "nothing is behind them any more: {:?}", found());
    found().iter().for_each(|p| p.end().unwrap());
    for session in &mut ours {
        assert!(!session.0.wait().unwrap().success());
    }
    assert!(others.into_iter().all(|mut o| o.0.try_wait().unwrap().is_none()), "the others go on");
}
