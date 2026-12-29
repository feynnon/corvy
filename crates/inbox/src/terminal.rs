//! The command `corvy` in a Terminal: a link in `~/.local/bin` to `inbox` in the
//! data folder. No password is needed for that, unlike for `/usr/local/bin`. If
//! new Terminal windows don't look there yet, one line in the shell's own
//! file adds it. Nothing happens unless the user presses the button.

use anyhow::{bail, Context, Result};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::config;

const NAME: &str = "corvy";
const LINE: &str = "export PATH=\"$HOME/.local/bin:$PATH\" # added by Corvy";

#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase", tag = "is")]
pub enum Is {
    /// Typing `corvy` starts this program.
    Ready,
    /// There is no such command.
    Missing,
    /// It is there, but new Terminal windows don't look in its folder.
    /// `can_add`: whether we know which file would change that.
    Unfound { can_add: bool },
    /// Another program of this name comes first.
    Taken { by: PathBuf },
}

fn folder(home: &Path) -> PathBuf {
    home.join(".local/bin")
}

/// Whether `path` leads to a Corvy.
fn ours(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else { return false };
    real.file_name().is_some_and(|n| n == "inbox") && real.parent().is_some_and(|d| d.ends_with("local-inbox/bin"))
}

fn runs(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// How things stand, for a Terminal that looks in the folders of `path`.
fn look(home: &Path, path: &str, shell: &Path) -> Is {
    if let Some(found) = path.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join(NAME)).find(|p| runs(p)) {
        return if ours(&found) { Is::Ready } else { Is::Taken { by: found } };
    }
    if ours(&folder(home).join(NAME)) { Is::Unfound { can_add: profile(home, shell).is_some() } } else { Is::Missing }
}

/// The user's shell, as macOS starts it in a new Terminal window.
fn shell() -> PathBuf {
    std::env::var_os("SHELL").map(PathBuf::from).filter(|s| s.is_file()).unwrap_or_else(|| "/bin/zsh".into())
}

/// Where a new Terminal window looks for commands. Its files may do anything
/// at all, so this takes ten seconds at most.
fn path_in_terminal(shell: &Path) -> Result<String> {
    const EDGE: &str = "corvy-path";
    let out = tempfile("path")?;
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", &format!("echo {EDGE}; /usr/bin/printenv PATH; echo {EDGE}")])
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out)?)
        .stderr(Stdio::null())
        // In a group of its own, so whatever it starts ends with it.
        .process_group(0)
        .spawn()
        .with_context(|| format!("{} doesn't start", shell.display()))?;
    let began = Instant::now();
    let over = loop {
        if child.try_wait()?.is_some() {
            break true;
        }
        if began.elapsed() > Duration::from_secs(10) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if !over {
        let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", child.id())]).output();
        let _ = child.wait();
    }
    let said = String::from_utf8_lossy(&std::fs::read(&out)?).into_owned();
    let _ = std::fs::remove_file(&out);
    let path = said.split(EDGE).nth(1).map(str::trim).filter(|p| !p.is_empty());
    path.map(String::from).context("the shell didn't say where it looks for commands")
}

/// A file for a moment, in the user's own folder.
fn tempfile(what: &str) -> Result<PathBuf> {
    let dir = config::data_dir();
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(format!("{what}-{}.tmp", std::process::id())))
}

/// The file that says where new Terminal windows look, if we know the shell.
/// bash reads only the first of its three, so a new one must not hide another.
fn profile(home: &Path, shell: &Path) -> Option<PathBuf> {
    match shell.file_name()?.to_str()? {
        "zsh" => Some(home.join(".zprofile")),
        "bash" => {
            let all = [".bash_profile", ".bash_login", ".profile"].map(|f| home.join(f));
            Some(all.iter().find(|f| f.exists()).unwrap_or(&all[0]).clone())
        }
        _ => None,
    }
}

pub fn state() -> Result<Is> {
    let shell = shell();
    Ok(look(&config::home(), &path_in_terminal(&shell)?, &shell))
}

/// Does the next thing that is missing: the link, or the line that has it
/// found. Then says how things stand.
pub fn set_up() -> Result<Is> {
    let (home, shell) = (config::home(), shell());
    match state()? {
        Is::Missing => link(&home, &config::programs_dir().join("inbox"))?,
        Is::Unfound { can_add: true } => add_line(&profile(&home, &shell).context("unknown shell")?)?,
        is => return Ok(is),
    }
    state()
}

fn link(home: &Path, program: &Path) -> Result<()> {
    if !runs(program) {
        bail!("{} isn't there; scripts/install.sh puts it there", program.display());
    }
    let link = folder(home).join(NAME);
    std::fs::create_dir_all(folder(home))?;
    // An old link of ours may lead nowhere; anything else isn't ours to replace.
    match link.symlink_metadata() {
        Ok(m) if m.is_symlink() && (ours(&link) || !link.exists()) => std::fs::remove_file(&link)?,
        Ok(_) => bail!("there is something else at {}; it stays as it is", link.display()),
        Err(_) => {}
    }
    std::os::unix::fs::symlink(program, &link).with_context(|| format!("{} can't be written", link.display()))
}

fn add_line(file: &Path) -> Result<()> {
    let had = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("{} can't be read", file.display())),
    };
    if had.lines().any(|l| l == LINE) {
        bail!("the line is in {} already, but the shell doesn't go by it. Add ~/.local/bin to your PATH yourself", file.display());
    }
    // Appended, never written anew: the rest of the file is the user's.
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().append(true).create(true).open(file).with_context(|| format!("{} can't be written", file.display()))?;
    let gap = if had.is_empty() || had.ends_with('\n') { "" } else { "\n" };
    f.write_all(format!("{gap}{LINE}\n").as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that runs, in a data folder.
    fn installed(dir: &Path) -> PathBuf {
        let bin = dir.join("local-inbox/bin");
        std::fs::create_dir_all(&bin).unwrap();
        program(&bin.join("inbox"));
        bin.join("inbox")
    }

    fn program(at: &Path) {
        std::fs::write(at, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn the_command_is_set_up_in_two_steps() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let (zsh, usual) = (Path::new("/bin/zsh"), "/usr/bin:/bin");
        let found = format!("{}:{usual}", home.join(".local/bin").display());
        assert_eq!(look(&home, usual, zsh), Is::Missing);
        let mine = installed(dir.path());
        link(&home, &mine).unwrap();
        assert_eq!(look(&home, usual, zsh), Is::Unfound { can_add: true });
        assert_eq!(look(&home, usual, Path::new("/opt/homebrew/bin/fish")), Is::Unfound { can_add: false });
        assert_eq!(look(&home, &found, zsh), Is::Ready);

        // The user's own file: only a line more.
        let file = profile(&home, zsh).unwrap();
        std::fs::write(&file, "alias ll='ls -l'\nexport EDITOR=vi").unwrap();
        add_line(&file).unwrap();
        assert!(add_line(&file).is_err(), "never twice");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("alias ll='ls -l'\nexport EDITOR=vi\n{LINE}\n"));
    }

    #[test]
    fn what_is_not_ours_stays() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let bin = folder(&home);
        std::fs::create_dir_all(&bin).unwrap();
        let mine = installed(dir.path());
        program(&bin.join(NAME));
        assert!(link(&home, &mine).unwrap_err().to_string().contains("something else"));
        assert_eq!(look(&home, &bin.display().to_string(), Path::new("/bin/zsh")), Is::Taken { by: bin.join(NAME) });
        assert!(bin.join(NAME).exists());
        // An old link of ours that leads nowhere is replaced.
        std::fs::remove_file(bin.join(NAME)).unwrap();
        std::os::unix::fs::symlink(dir.path().join("old/local-inbox/bin/inbox"), bin.join(NAME)).unwrap();
        assert_eq!(look(&home, &bin.display().to_string(), Path::new("/bin/zsh")), Is::Missing);
        link(&home, &mine).unwrap();
        assert_eq!(look(&home, &bin.display().to_string(), Path::new("/bin/zsh")), Is::Ready);
        assert!(link(&home, &dir.path().join("nowhere")).is_err());
    }

    #[test]
    fn bash_goes_on_reading_the_file_it_reads() {
        let dir = tempfile::tempdir().unwrap();
        let bash = Path::new("/bin/bash");
        assert_eq!(profile(dir.path(), bash).unwrap(), dir.path().join(".bash_profile"));
        std::fs::write(dir.path().join(".profile"), "").unwrap();
        assert_eq!(profile(dir.path(), bash).unwrap(), dir.path().join(".profile"), "a new .bash_profile would hide it");
    }
}
