//! Setting up the command `corvy`, with the real zsh in a made-up home folder.
//! In a file of its own: it changes the environment of the whole program.
#![cfg(target_os = "macos")]

use inbox::terminal::{self, Is};
use std::os::unix::fs::PermissionsExt;

#[test]
fn zsh_finds_the_command_wherever_it_has_its_files() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("local-inbox/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("inbox"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(bin.join("inbox"), std::fs::Permissions::from_mode(0o755)).unwrap();
    // Where the shell reads its files if .zshenv says nothing, and if it does.
    for (name, zshenv, files) in [("usual", "", ""), ("moved", "export ZDOTDIR=\"$HOME/.config/zsh\"\n", ".config/zsh")] {
        let home = dir.path().join(name);
        std::fs::create_dir_all(home.join(files)).unwrap();
        std::fs::write(home.join(".zshenv"), zshenv).unwrap();
        // SAFETY: this is the only test in this program, and no other thread
        // runs yet.
        unsafe {
            std::env::remove_var("ZDOTDIR");
            std::env::set_var("HOME", &home);
            std::env::set_var("SHELL", "/bin/zsh");
            std::env::set_var("PATH", "/usr/bin:/bin");
            std::env::set_var("LOCAL_INBOX_DATA", dir.path().join("local-inbox"));
        }
        assert_eq!(terminal::state().unwrap(), Is::Missing);
        assert_eq!(terminal::set_up().unwrap(), Is::Unfound { can_add: true });
        assert_eq!(terminal::set_up().unwrap(), Is::Ready);
        let found: Vec<bool> = ["", ".config/zsh"].iter().map(|f| home.join(f).join(".zprofile").exists()).collect();
        assert_eq!(found, [files.is_empty(), !files.is_empty()], "only the file that zsh reads");
        // Opened twice at the same moment, each gets its own answer.
        std::thread::scope(|s| {
            let all: Vec<_> = (0..6).map(|_| s.spawn(|| terminal::state().unwrap())).collect();
            assert!(all.into_iter().all(|t| t.join().unwrap() == Is::Ready));
        });
    }
    let left = std::fs::read_dir(dir.path().join("local-inbox")).unwrap().count();
    assert_eq!(left, 1, "nothing is left behind but the programs");
}
