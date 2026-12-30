//! Writes down what is said with Corvy's own program for that, `corvy-speech`
//! (`crates/speech`), and loads the speech model it needs, once.
//!
//! Sounds come from strangers. So the program runs in a sandbox: it gets the sound
//! through a pipe and can read the model, but no other file, and it reaches no
//! network. When the text is there, it is gone, with the memory it took.

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{config, setup, sokki};

/// The model: what it is, how large, and what exactly has to arrive.
/// `LOCAL_INBOX_SPEECH_MODEL="ADDRESS BYTES SHA256"` is another one.
struct Model {
    from: String,
    bytes: u64,
    sha256: String,
}

/// Parakeet Ultra: docs/research/2026-12-30-speech.md says why this one.
const MODEL: (&str, u64, &str) = (
    "https://github.com/feynnon/corvy/releases/download/speech-1/parakeet-ultra-Q5_K_M.gguf",
    549_800_864,
    "f6e3d8172547a3bb468e92ff395696e6d2e0371a9e52690a27741b4e8561c997",
);

impl Model {
    fn wanted() -> Model {
        let other = std::env::var("LOCAL_INBOX_SPEECH_MODEL").ok().and_then(|v| {
            let mut words = v.split_whitespace().map(str::to_string);
            Some(Model { from: words.next()?, bytes: words.next()?.parse().ok()?, sha256: words.next()? })
        });
        other.unwrap_or_else(|| Model { from: MODEL.0.into(), bytes: MODEL.1, sha256: MODEL.2.into() })
    }

    /// Where it is once all of it is there. Its name says which one, so another
    /// version of Corvy never takes the wrong one.
    fn place(&self) -> PathBuf {
        folder().join(format!("{}.gguf", self.sha256.get(..16).unwrap_or("model")))
    }

    fn part(&self) -> PathBuf {
        self.place().with_extension("part")
    }

    fn there(&self) -> bool {
        size(&self.place()) == Some(self.bytes)
    }
}

fn folder() -> PathBuf {
    config::data_dir().join("speech")
}

fn size(file: &Path) -> Option<u64> {
    std::fs::metadata(file).ok().filter(|m| m.is_file()).map(|m| m.len())
}

/// Corvy's program for this, if it came with this one.
pub fn program() -> Option<PathBuf> {
    let program = config::moved("LOCAL_INBOX_SPEECH").unwrap_or_else(|| config::programs_dir().join("corvy-speech"));
    program.is_file().then_some(program)
}

/// Whether Corvy can write anything down itself now.
pub fn ready() -> bool {
    program().is_some() && Model::wanted().there()
}

/// How much of the model is here, and how large it is. None if there is nothing to load.
pub fn loading() -> Option<(u64, u64)> {
    let model = Model::wanted();
    (program().is_some() && !model.there()).then(|| (size(&model.part()).unwrap_or(0), model.bytes))
}

/// As people are told: 549.8 MB are 550.
pub fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}

/// Whether the disk has room for the rest of it.
pub fn fits() -> bool {
    let missing = loading().map_or(0, |(have, all)| all.saturating_sub(have));
    setup::free_space(&config::data_dir()).is_none_or(|free| free >= missing + ROOM)
}

/// Which program and which model this is.
pub fn version() -> String {
    let program = program().and_then(|p| sokki::version(&p)).unwrap_or_default();
    format!("{program}/{}", Model::wanted().sha256)
}

// --- writing down ----------------------------------------------------------------

/// What the program may do: load itself and what belongs to macOS, read the model,
/// decode sounds and compute on the graphics chip. CACHE is a folder of its own,
/// where macOS keeps what it made ready for that chip; without it, every message
/// would take ten seconds longer.
const SANDBOX: &str = r#"(version 1)
(deny default (with no-report))
(import "system.sb")
(allow process-exec (literal (param "ME")))
(allow file-read* (literal (param "ME")) (literal (param "DIR")) (literal (param "MODEL"))
  (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share") (subpath "/Library/Apple"))
(allow file-read* file-write* (subpath (param "CACHE")))
(allow iokit-open-user-client
  (iokit-connection "IOAccelerator")
  (iokit-user-client-class "IOSurfaceRootUserClient" "AGXDeviceUserClient" "AppleParavirtDeviceUserClient"))
(allow mach-lookup (global-name "com.apple.audio.AudioComponentRegistrar") (global-name "com.apple.MTLCompilerService"))
"#;

/// The name of that folder.
const CACHE: &str = "org.local-inbox.speech";

/// What is said in a sound; nothing if there are no words in it. It may take so long
/// at most; nearly always it is less than a second. `awaited`: the user sits there and
/// waits for it, so it doesn't step back behind everything else.
pub fn transcribe(sound: &[u8], longest: Duration, awaited: bool) -> Result<String> {
    let program = program().context("the program that writes speech down is missing")?;
    let model = Model::wanted();
    ensure!(model.there(), "the speech model isn’t here yet");
    sokki::run_for(longest, in_sandbox(&program, &model.place(), awaited)?.args(["transcribe", "-", "--model"]).arg(model.place().canonicalize()?), sound)
}

fn in_sandbox(program: &Path, model: &Path, awaited: bool) -> Result<Command> {
    let (program, model) = (program.canonicalize()?, model.canonicalize()?);
    let cache = cache_dir()?.join(CACHE);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&cache)?;
    // Whatever the user does on this Mac goes first.
    let mut command = Command::new("/usr/bin/nice");
    command.args(["-n", if awaited { "0" } else { "10" }, "/usr/bin/sandbox-exec", "-p", SANDBOX]);
    for (name, path) in [("ME", &*program), ("DIR", program.parent().context("a program without a folder")?), ("MODEL", &*model), ("CACHE", &*cache)] {
        let mut value = std::ffi::OsString::from(name);
        value.push("=");
        value.push(path);
        command.arg("-D").arg(value);
    }
    // macOS adds this to the folder it caches in, for each program.
    command.arg(&program).env_clear().env("DIRHELPER_USER_DIR_SUFFIX", CACHE).current_dir("/");
    Ok(command)
}

/// Deletes what macOS made ready, for when Corvy is taken off this Mac. The model
/// goes with the data folder.
pub fn forget_cache() {
    if let Ok(dir) = cache_dir() {
        let _ = std::fs::remove_dir_all(dir.join(CACHE));
    }
}

/// Where macOS lets each user's programs cache.
#[cfg(target_os = "macos")]
fn cache_dir() -> Result<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut name = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: `name` has room for as many bytes as it says.
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_CACHE_DIR, name.as_mut_ptr().cast(), name.len()) };
    ensure!((2..=name.len()).contains(&n), "macOS names no folder for caches");
    name.truncate(n - 1);
    Ok(PathBuf::from(std::ffi::OsString::from_vec(name)).canonicalize()?)
}

#[cfg(not(target_os = "macos"))]
fn cache_dir() -> Result<PathBuf> {
    Ok(std::env::temp_dir().canonicalize()?)
}

// --- the model -------------------------------------------------------------------

/// Stays free on the disk.
const ROOM: u64 = 2 << 30;

/// Loads the model, or goes on where it stopped. Nothing about the user goes along:
/// it is one file at one address, asked for with macOS's own curl, as the parts of
/// Corvy only speak to this Mac. What arrives is only taken if it is exactly the
/// file meant. False if `wanted` said no in the middle.
pub fn load(wanted: impl Fn() -> bool) -> Result<bool> {
    let model = Model::wanted();
    if model.there() {
        return Ok(true);
    }
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder())?;
    let mut part = OpenOptions::new().read(true).append(true).create(true).mode(0o600).open(model.part())?;
    // `inbox voice` by hand and the service would write into the same file.
    if part.try_lock().is_err() {
        bail!("it is being loaded already");
    }
    let have = part.metadata()?.len();
    ensure!(fits(), "the disk is nearly full");
    let mut sum = Sha256::new();
    let mut room = vec![0u8; 1 << 16];
    loop {
        match part.read(&mut room)? {
            0 => break,
            n => sum.update(&room[..n]),
        }
    }
    if have < model.bytes && !fetch(&model, have, &mut part, &mut sum, &wanted)? {
        return Ok(false);
    }
    let is: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if is != model.sha256 {
        part.set_len(0)?;
        bail!("something else arrived than the speech model");
    }
    part.sync_all()?;
    std::fs::rename(model.part(), model.place())?;
    // The one an older version of Corvy used.
    for old in std::fs::read_dir(folder())?.flatten().map(|f| f.path()).filter(|f| *f != model.place()) {
        let _ = std::fs::remove_file(old);
    }
    Ok(true)
}

fn fetch(model: &Model, have: u64, part: &mut File, sum: &mut Sha256, wanted: &impl Fn() -> bool) -> Result<bool> {
    let proto = if model.from.starts_with("https:") { "=https" } else { "=http" };
    let mut curl = Command::new("/usr/bin/curl");
    // First of all: no settings from a file. And none from outside.
    let mut curl = curl
        .args(["-q", "--silent", "--show-error", "--fail", "--globoff", "--proto", proto, "--proto-redir", proto])
        // GitHub keeps its files somewhere else and says where.
        .args(["--location", "--max-redirs", "3", "--connect-timeout", "20"])
        // Under 1000 bytes a second for a minute: nobody is there any more.
        .args(["--speed-limit", "1000", "--speed-time", "60"])
        .args(["--user-agent", "Corvy", "--continue-at", &have.to_string(), "--url", &model.from])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut from = curl.stdout.take().context("curl says nothing")?.take(model.bytes - have + 1);
    let (mut room, mut asked, mut done) = (vec![0u8; 1 << 16], Instant::now(), Ok(true));
    loop {
        if asked.elapsed() > Duration::from_secs(1) {
            asked = Instant::now();
            if !wanted() {
                done = Ok(false);
                break;
            }
        }
        match from.read(&mut room) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = part.write_all(&room[..n]) {
                    done = Err(e.into());
                    break;
                }
                sum.update(&room[..n]);
            }
            Err(e) => {
                done = Err(e.into());
                break;
            }
        }
    }
    drop(from); // curl ends then, if it hasn't
    if !matches!(done, Ok(true)) {
        let _ = curl.kill();
    }
    let ended = curl.wait_with_output()?;
    let has = part.metadata()?.len();
    if !matches!(done, Ok(true)) || has >= model.bytes {
        return done;
    }
    // Asked for a part, it gave none: from the start the next time.
    const NO_PARTS: i32 = 33;
    if ended.status.code() == Some(NO_PARTS) {
        part.set_len(0)?;
    }
    let why = String::from_utf8_lossy(&ended.stderr);
    bail!("{}", why.lines().last().unwrap_or("the connection was cut").trim_start_matches("curl: "));
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn everywhere_it_is_said_how_large_the_model_is_it_is_that_large() {
        let size = format!("{} MB", megabytes(MODEL.1));
        let here = |file| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file)).unwrap();
        for file in ["crates/inbox/src/settings.rs", "app/ui/dictate.js", "README.md", "docs/architecture.md"] {
            assert!(here(file).contains(&size), "{file} doesn't say {size}");
        }
    }

    /// What a sound made to take over the program could do: nothing. Shown with
    /// programs of macOS, which can do it when they run outside.
    #[test]
    fn the_sandbox_gives_the_model_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let (model, letter) = (dir.path().join("model"), dir.path().join("letter"));
        std::fs::write(&model, "the model").unwrap();
        std::fs::write(&letter, "Dear Ada").unwrap();
        let does = |program: &str, args: &[&str]| {
            let run = |mut c: Command| c.args(args).stdin(Stdio::null()).output().unwrap().status.success();
            (run(Command::new(program)), run(in_sandbox(Path::new(program), &model, false).unwrap()))
        };
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port().to_string();
        let (model, letter) = (model.to_str().unwrap(), letter.to_str().unwrap());
        assert_eq!(does("/bin/cat", &[model]), (true, true));
        assert_eq!(does("/bin/cat", &[letter]), (true, false));
        assert_eq!(does("/bin/ls", &[dir.path().to_str().unwrap()]), (true, false));
        assert_eq!(does("/usr/bin/touch", &[letter]), (true, false));
        assert_eq!(does("/usr/bin/touch", &[model]), (true, false));
        assert_eq!(does("/usr/bin/env", &["/usr/bin/true"]), (true, false));
        assert_eq!(does("/usr/bin/nc", &["-z", "127.0.0.1", &port]), (true, false));
    }
}
