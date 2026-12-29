//! The shell scripts that ask Corvy something, with a made-up installation.
//! `launchctl` and `curl` are stand-ins: nothing on this Mac is touched.

use std::path::{Path, PathBuf};
use std::process::Command;

fn put(file: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Runs remove-bridge.sh for Telegram. `inbox` is what the program does.
/// Returns whether it worked, what it said, and the home folder.
fn remove_telegram(inbox: &str) -> (bool, String, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    put(&data.join("bin/inbox"), &format!("#!/bin/bash\n{inbox}\n"));
    put(&data.join("bridges/telegram/bridge.db"), "the login");
    // lib.sh puts this folder before the system's own.
    for stand_in in ["launchctl", "curl"] {
        put(&home.path().join(".cargo/bin").join(stand_in), "#!/bin/bash\necho \"$0 $*\" >> \"$HOME/asked\"\n");
    }
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/remove-bridge.sh");
    let out = Command::new("bash").arg(script).arg("telegram")
        .env("HOME", home.path())
        .env("PATH", format!("{}:{}", home.path().join(".cargo/bin").display(), std::env::var("PATH").unwrap()))
        .env("LOCAL_INBOX_DATA", &data).env("LOCAL_INBOX_BIN", data.join("bin"))
        .env("LOCAL_INBOX_SECRETS", home.path().join("secrets")).env("LOCAL_INBOX_LOGS", home.path().join("logs"))
        .output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into(), home)
}

fn login_is_there(home: &tempfile::TempDir) -> bool {
    home.path().join("data/bridges/telegram/bridge.db").exists()
}

#[test]
fn a_connected_bridge_is_not_removed_because_its_network_is_kept_from_agents() {
    // As `status` answers: without the option, a hidden network isn't in it.
    let status = r#"case " $* " in *" --include-hidden "*) echo '{"accounts":{"telegram":{"connected":true}}}' ;; *) echo '{"accounts":{}}' ;; esac"#;
    let (removed, said, home) = remove_telegram(status);
    assert!(!removed && login_is_there(&home), "{said}");
    assert!(said.contains("log out first"), "{said}");
    assert!(!home.path().join("asked").exists(), "nothing was stopped");
}

#[test]
fn a_bridge_stays_if_nobody_can_say_whether_it_is_connected() {
    // The last one: it is there, but doesn't answer, as after a restart.
    let silent = r#"echo '{"accounts":{"telegram":{"connected":null,"note":"connection refused"}}}'"#;
    for inbox in ["echo 'agent-access.json is broken' >&2; exit 1", "echo 'no JSON'", "echo '{}'", "true", silent] {
        let (removed, said, home) = remove_telegram(inbox);
        assert!(!removed && login_is_there(&home), "{said}");
        assert!(said.contains("nothing removed"), "{said}");
        assert!(!home.path().join("asked").exists(), "nothing was stopped");
    }
}

#[test]
fn a_bridge_without_an_account_goes_to_the_trash() {
    // Without its secret the bridge isn't in the answer at all.
    for accounts in [r#"{"telegram":{"connected":false}}"#, r#"{"signal":{"connected":true}}"#] {
        let (removed, said, home) = remove_telegram(&format!(r#"echo '{{"accounts":{accounts}}}'"#));
        assert!(removed && !login_is_there(&home), "{said}");
        assert!(std::fs::read_to_string(home.path().join("asked")).unwrap().contains("launchctl bootout"));
    }
}
