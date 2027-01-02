//! Corvy was installed with the scripts, and now there is the app: its
//! services move to the programs in the app, so that they are updated with it.
//! Chats, logins, settings and configs stay what and where they are.
//!
//! What this changes is kept in `before-app` in the data folder:
//! - the launchd files of the services and the `inbox` built from source (the
//!   other programs stay in `bin`),
//! - which lines of their configs the app has changed, and nothing else of them: there
//!   are keys in a bridge's,
//! - `data`, a copy of the chats, logins and the index, each made between the
//!   old program's end and the new one's start. On APFS it takes no space at
//!   first. It is deleted after COPY_KEPT.
//! - `stage.json`: how far it has come. It is written before anything changes,
//!   and says that all is done only when every service was seen running. So one
//!   that is cut off, going there or back, goes on at the next start.
//!
//! If a service doesn't run afterwards, everything is put back at once.
//! `inbox setup --undo` puts it back later. And if what was there before doesn't
//! run any more either, it is the app after all: nothing stays in between.
//!
//! A network's data is never put back from the copy: once its bridge has run
//! again, an old state costs the login. The server's is, if nothing can have come
//! since. An old program that doesn't open its data any more is no way back.

use super::*;
use serde::{Deserialize, Serialize};
use mac::now;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::PoisonError;

/// How long the copy from before stays.
const COPY_KEPT: Duration = Duration::from_secs(14 * 24 * 3600);
/// Free space the disk needs, for what the databases write in the next days
/// while the copy is there.
const ROOM: u64 = 1 << 30;

/// Somebody is connecting an account. That takes the bridge that is running
/// now; it must not be stopped under them.
#[derive(Debug)]
pub struct Connecting;

impl std::fmt::Display for Connecting {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("An account is being connected right now. Try again when that is done.")
    }
}
impl std::error::Error for Connecting {}

/// A service doesn't run, before anything was changed. Perhaps it is only
/// starting; if not, nobody could tell afterwards whether the move broke it.
#[derive(Debug)]
pub struct NotRunning(String);

impl std::fmt::Display for NotRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for NotRunning {}

fn login_lock() -> Result<fs::File> {
    Ok(fs::File::create(config::data_dir().join("login.lock"))?)
}

/// For a login, as long as it takes. Waits while the services are moving.
pub fn connecting() -> Result<fs::File> {
    let lock = login_lock()?;
    lock.lock_shared()?;
    Ok(lock)
}

/// As long as this is held no login starts. An error if there is one.
pub(super) fn nobody_connects() -> Result<fs::File> {
    let lock = login_lock()?;
    if lock.try_lock().is_err() || an_older_login_runs()? {
        return Err(Connecting.into());
    }
    Ok(lock)
}

/// The versions before the app know nothing of the lock.
fn an_older_login_runs() -> Result<bool> {
    let ps = |args: &[&str]| -> Result<String> {
        Ok(String::from_utf8_lossy(&Command::new("/bin/ps").args(args).stdin(Stdio::null()).output()?.stdout).into_owned())
    };
    for line in ps(&["-axww", "-o", "pid=,comm="])?.lines() {
        let Some((pid, program)) = line.trim().split_once(' ') else { continue };
        let name = program.rsplit('/').next().unwrap_or_default();
        if name == "inbox-login-window" || name == "inbox" && ps(&["-ww", "-o", "args=", "-p", pid])?.contains("inbox login ") {
            return Ok(true);
        }
    }
    Ok(false)
}

// --- how far it is -----------------------------------------------------------

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    /// Not the first time that it begins, and the way back isn't written down yet. Nothing
    /// has changed so far.
    Beginning,
    /// On the way to the app, or not yet seen running from it.
    #[default]
    Moving,
    /// Everything ran from the app.
    Moved,
    /// On the way back to the programs from before.
    GoingBack,
    /// Everything runs as before the app.
    Back,
}

/// One that another version of the app has written may lack something.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    stage: Stage,
    /// When this stage began, in seconds since 1970.
    at: i64,
    /// The app that the services move to, or that failed at it, see `this_app`.
    version: String,
    /// Going back because somebody wanted it, not because the app failed.
    asked: bool,
    /// What networks got that had nothing before. It goes if this fails.
    made: Vec<PathBuf>,
    /// What ran from an app already, and has nothing else to go back to. If this fails it
    /// runs on from there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    with_app: Vec<String>,
    /// The server of this app (`version`) runs: it has answered, and went on.
    answered: bool,
    /// What was there before doesn't run any more. So it stays on the way to the
    /// app, if need be until there is one that works.
    only_on: bool,
    /// The copy from before has gone, after two weeks with the app. What is there now isn't
    /// from before, so no other takes its place.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    copy_gone: bool,
}

impl Record {
    fn load() -> Option<Record> {
        let mut r: Record = serde_json::from_str(&fs::read_to_string(kept().join("stage.json")).ok()?).ok()?;
        let had_one = r.stage == Stage::Moved || r.only_on && is_past(r.at, COPY_KEPT);
        r.copy_gone |= had_one && !copy().exists();
        Some(r)
    }

    /// From here on it is about the app that is there now. Of another one's server
    /// nobody knows yet whether it answers.
    fn is_about_this_app(&mut self) {
        let app = this_app();
        self.answered &= self.version == app;
        self.version = app;
    }

    /// Another app has taken its place meanwhile. Nobody knows which of the two started
    /// what has moved, so that is met anew, whichever is there at the next start.
    fn forget_if_replaced(&mut self) {
        if self.version != this_app() {
            (self.version, self.answered) = (String::new(), false);
        }
    }

    fn enter(&mut self, stage: Stage) -> Result<()> {
        (self.stage, self.at) = (stage, now());
        self.save()
    }

    /// The same where nothing is lost if it can't be written, on a full disk: then
    /// the next start goes through it once more.
    fn note(&mut self, stage: Stage) {
        if let Err(e) = self.enter(stage) {
            eprintln!("{e:#}");
        }
    }

    fn save(&self) -> Result<()> {
        write_file(&kept().join("stage.json"), &serde_json::to_string_pretty(self)?, 0o600)
    }
}

/// Its version and when it was built: one that was put right may try again.
pub(super) fn this_app() -> String {
    let built = program("inbox").metadata().map_or(0, |m| m.mtime());
    format!("{} {built}", env!("CARGO_PKG_VERSION"))
}

fn is_at(stage: Stage) -> bool {
    Record::load().is_some_and(|r| r.stage == stage)
}

/// Cut off on the way to the app.
pub(super) fn is_moving() -> bool {
    is_at(Stage::Moving)
}

/// Cut off on the way back.
pub(super) fn is_going_back() -> bool {
    is_at(Stage::GoingBack)
}

fn is_past(since: i64, age: Duration) -> bool {
    now() - since > age.as_secs() as i64
}

/// Whether there is something to move to this app, now or still.
pub(super) fn is_due() -> bool {
    is_moving() || !from_source().is_empty()
}

/// Whether the app should not try by itself: somebody went back, or this one
/// has failed at it.
pub(super) fn is_declined() -> bool {
    Record::load().is_some_and(|r| r.stage == Stage::Back && (r.asked || r.version == this_app()))
}

// --- what is kept ------------------------------------------------------------

fn kept() -> PathBuf {
    config::data_dir().join("before-app")
}

fn kept_plist(service: &str) -> PathBuf {
    kept().join(format!("{}.plist", config::label(service)))
}

/// What the app has changed in a service's config.
fn kept_lines(service: &str) -> PathBuf {
    kept().join(format!("{service}.lines"))
}

/// The whole of it, as the first versions of the app kept it.
fn kept_config(service: &str) -> PathBuf {
    kept().join(format!("{service}.config"))
}

fn copy() -> PathBuf {
    kept().join("data")
}

/// A second copy of the server's data, from right before another server than the
/// one from before the app came to it. It goes when a server answers. Until then it
/// may be the only one with the newest messages that any server opens.
fn copy_again() -> PathBuf {
    kept().join("again")
}

fn is_copied_again() -> bool {
    is_in(&copy_again(), SERVER)
}

/// The copy of the server's data that this run has made, as long as no server has
/// answered since. Then nothing has come that it lacks, and it may take the place
/// of the data. Not written down: while nobody looks, a server may answer.
static WAY_BACK: Mutex<Option<PathBuf>> = Mutex::new(None);

fn way_back() -> Option<PathBuf> {
    WAY_BACK.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn set_way_back(copy: Option<PathBuf>) {
    *WAY_BACK.lock().unwrap_or_else(PoisonError::into_inner) = copy;
}

/// A server has answered, or nobody has been looking for a while.
pub(super) fn no_way_back() {
    set_way_back(None);
}

/// Where the data goes that the copy took the place of.
fn replaced() -> PathBuf {
    kept().join("replaced")
}

/// What a service writes to, in the data folder. What is always there comes last: a copy
/// that has it has all. And without its store no server starts, so none ever runs with a
/// store and without knowing its bridges.
fn data_of(service: &str) -> Vec<PathBuf> {
    match service.strip_prefix("mautrix-") {
        Some(bridge) => vec![Path::new("bridges").join(bridge)],
        None if service == SERVER => vec!["appservices".into(), "tuwunel".into()],
        None => ["index.sqlite-wal", "settings.json", "agent-access.json", "index.sqlite"].map(PathBuf::from).to_vec(),
    }
}

/// Whether a copy has all that this service writes to. One that was cut off doesn't count.
fn is_in(copy: &Path, service: &str) -> bool {
    data_of(service).last().is_some_and(|p| copy.join(p).exists())
}

/// Whether there is room for `keep_copy`. Before the service stops: without the copy it
/// doesn't start again.
pub(super) fn room_for_copy(service: &str) -> Result<()> {
    let to = copy_for(service).filter(|to| !is_in(to, service));
    Ok(to.map_or(Ok(()), |_| room())?)
}

/// Copies what a service writes to, if this is the takeover and its program
/// from before has just stopped.
pub(super) fn keep_copy(service: &str) -> Result<()> {
    copy_for(service).map_or(Ok(()), |to| copy_data(service, &to))
}

/// Where that goes. The server's data is copied also if it was another app's that ran, or
/// if that isn't known: it may have gone with one that was deleted.
fn copy_for(service: &str) -> Option<PathBuf> {
    let is_new = || runs_from_source(service) || service == SERVER && installed_program(service) != Some(program_of(service));
    let r = Record::load().filter(|r| r.stage == Stage::Moving && is_new())?;
    // One that is there already is from an attempt that was cut off here, and the
    // program has been running again since then. But once the app has had the data,
    // it is the one from before all this, and stays. The server's does anyway:
    // `look_whether_copies_are_old` has taken it away if it may go.
    let stays = (r.only_on || service == SERVER) && is_in(&copy(), service);
    match service {
        SERVER if stays || r.copy_gone => Some(copy_again()),
        _ if stays || r.copy_gone => None,
        _ => Some(copy()),
    }
}

fn copy_data(service: &str, copy: &Path) -> Result<()> {
    if service == SERVER {
        no_way_back();
        if copy == copy_again() && is_copied_again() {
            // Left there by a run that was cut off. Since then that server has had the
            // data, and nobody knows what it did to it.
            return Ok(());
        }
    }
    // The window may be open and write to the index as well.
    let index = config::index_path();
    let _nobody_writes = if service == INDEX && index.exists() {
        let db = rusqlite::Connection::open(index)?;
        db.busy_timeout(Duration::from_secs(20))?;
        db.execute_batch("BEGIN IMMEDIATE")?;
        Some(db)
    } else {
        None
    };
    // What is there is from another time.
    for part in data_of(service).iter().rev() {
        delete(&copy.join(part))?;
    }
    for part in data_of(service) {
        let (from, to) = (config::data_dir().join(&part), copy.join(&part));
        if !from.exists() {
            continue;
        }
        let folder = to.parent().context("no folder")?;
        private(copy)?;
        fs::create_dir_all(folder)?;
        // Whole or not at all.
        let half = folder.join(".half");
        let _ = remove_all(&half);
        // -H: also if somebody has put the folder elsewhere, with a link to it here.
        let done = Command::new("/bin/cp").arg("-RHcp").args([&from, &half]).stdin(Stdio::null()).output()?;
        if !done.status.success() {
            let _ = remove_all(&half);
            bail!("{} can't be copied: {}", from.display(), last_line(&done));
        }
        fs::rename(half, to)?;
    }
    if service == SERVER {
        set_way_back(Some(copy.into()));
    }
    Ok(())
}

fn remove_all(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

fn private(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("{} can't be written", dir.display()))?;
    Ok(fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?)
}

/// What was replaced, the newest last.
fn set_aside() -> Vec<(i64, PathBuf)> {
    let mut all: Vec<(i64, PathBuf)> = fs::read_dir(replaced())
        .map(|all| all.filter_map(|d| Some((d.as_ref().ok()?.file_name().to_str()?.parse().ok()?, d.ok()?.path()))).collect())
        .unwrap_or_default();
    all.sort();
    all
}

/// Puts a copy of the stopped server's data in place, or changes nothing. What
/// it replaces is set aside, instead of what was there from the last time.
fn use_copy(copy: &Path) -> Result<()> {
    let last_time = set_aside();
    // The newest has the highest number, also if the clock was set back.
    let this_time = replaced().join(last_time.last().map_or(0, |(at, _)| at + 1).max(now()).to_string());
    let mut done = Vec::new();
    let mut put = |from: PathBuf, to: PathBuf| -> Result<()> {
        fs::rename(&from, &to).with_context(|| format!("{} can't be moved", from.display()))?;
        done.push((from, to));
        Ok(())
    };
    let parts: Vec<PathBuf> = data_of(SERVER).into_iter().filter(|p| copy.join(p).exists()).collect();
    let mut all = || {
        // The store goes first, and comes last.
        for part in parts.iter().rev() {
            let (data, aside) = (config::data_dir().join(part), this_time.join(part));
            if data.exists() {
                private(&replaced())?;
                fs::create_dir_all(aside.parent().context("no folder")?)?;
                put(data, aside)?;
            }
        }
        for part in &parts {
            put(copy.join(part), config::data_dir().join(part))?;
        }
        Ok(())
    };
    let went = all();
    if went.is_err() {
        for (from, to) in done.into_iter().rev() {
            let _ = fs::rename(to, from);
        }
    } else if this_time.exists() {
        last_time.iter().for_each(|(_, dir)| clear(dir));
        // Only if nothing is in it any more.
        let _ = fs::remove_dir(copy);
    }
    went
}

/// `use_copy` was cut off: the server's data is set aside, and nothing is in its
/// place. It comes back. Without this, everything would start empty.
pub(super) fn put_data_back() -> Result<()> {
    let is_there = |p: &PathBuf| p.symlink_metadata().is_ok();
    // A copy that has given a part already gives the rest. It isn't one any more.
    let gives = |copy: &PathBuf| is_in(copy, SERVER) && !data_of(SERVER).iter().all(|p| copy.join(p).exists());
    let given = [copy_again(), copy()].into_iter().find(gives);
    for part in data_of(SERVER) {
        let data = config::data_dir().join(&part);
        let aside = set_aside().into_iter().rev().map(|(_, dir)| dir);
        let mut from = given.clone().into_iter().chain(aside).chain([copy_again(), copy()]).map(|dir| dir.join(&part));
        if !is_there(&data) && let Some(from) = from.find(is_there) {
            eprintln!("the server was cut off from its data; it comes back from {}", from.display());
            fs::rename(from, data)?;
        }
    }
    Ok(())
}

/// The copy of everything as it was before the app, and until when it stays.
pub fn copy_from_before() -> Option<(PathBuf, i64)> {
    let r = Record::load().filter(|r| r.stage == Stage::Moved && copy().exists())?;
    Some((copy(), r.at + COPY_KEPT.as_secs() as i64))
}

/// It holds chats, so it doesn't stay for good.
pub(super) fn clear_old_copy() {
    if every_service().iter().any(|s| kept_config(s).exists())
        && let Some(_alone) = alone_now()
    {
        every_service().iter().for_each(|s| keep_only_lines(s));
    }
    // Not as long as the server doesn't run: perhaps no other data can be opened.
    let runs = |r: &Record| r.only_on && r.answered || matches!(r.stage, Stage::Moved | Stage::Back);
    let old = || Record::load().is_some_and(|r| runs(&r) && is_past(r.at, COPY_KEPT));
    let all = [copy(), copy_again(), replaced(), half_gone()];
    if !old() || !all.iter().any(|dir| dir.exists()) {
        return;
    }
    // It may have run then, and not any more since an update. One that answers and ends again
    // doesn't run. The next time is in an hour, so nobody waits long for it.
    if !server_answers() || !not_steady(&[SERVER.into()], Duration::from_secs(10)).is_empty() {
        return;
    }
    let Some(_alone) = alone_now() else { return };
    if old() && server_answers() {
        all.iter().for_each(|dir| clear(dir));
    }
}

/// What is being deleted. One that is cut off there goes with the next.
fn half_gone() -> PathBuf {
    kept().join(".gone")
}

/// Deletes something in `before-app`, if it is there. First it gets another name: what is
/// half gone must not count as a copy.
fn delete(what: &Path) -> Result<()> {
    let is_there = |p: &Path| p.symlink_metadata().is_ok();
    let gone = half_gone();
    let done = || -> std::io::Result<()> {
        if is_there(&gone) {
            remove_all(&gone)?;
        }
        if what != gone && is_there(what) {
            fs::rename(what, &gone)?;
            remove_all(&gone)?;
        }
        Ok(())
    };
    done().with_context(|| format!("{} can't be deleted", what.display()))
}

/// The same where it may also go later.
fn clear(what: &Path) {
    if let Err(e) = delete(what) {
        eprintln!("{e:#}");
    }
}

/// Another app has taken the place of the one that runs here. In the middle of a move its
/// server gets the data only once there is a copy from right then, which the window makes
/// (`keep_copy`). Until that launchd must not start it, not even with the Mac, so it
/// doesn't get to know of it. What runs goes on. True if that must not be ended: also if
/// the file has gone already, since launchd still starts what it was told to.
pub(super) fn keep_server_from_launchd() -> bool {
    let program = installed_program(SERVER);
    let waits = (is_moving() || is_going_back()) && program.as_ref().is_none_or(|p| *p == program_of(SERVER));
    if waits && program.is_some() && let Err(e) = fs::remove_file(plist_path(SERVER)) {
        eprintln!("{e}");
    }
    waits
}

// --- what runs ---------------------------------------------------------------

fn program_of(service: &str) -> PathBuf {
    program(if service == INDEX { "inbox" } else { service })
}

fn is_from_source(program: &Path) -> bool {
    program.exists() && config::bundle_of(program).is_none()
}

fn runs_from_source(service: &str) -> bool {
    installed_program(service).is_some_and(|p| is_from_source(&p))
}

/// The services that run from outside an app, although this app has their
/// programs.
pub(super) fn from_source() -> Vec<String> {
    services().into_iter().filter(|s| runs_from_source(s) && program_of(s).exists()).collect()
}

/// What a program says about itself, as numbers: "mautrix-signal v26.12 (…)"
/// is [26, 12]. An error if macOS doesn't let it run.
fn version_of(program: &Path) -> Result<Vec<u64>> {
    let said = Command::new(program).arg("--version").stdin(Stdio::null()).output()?;
    if !said.status.success() {
        bail!("{}: {}", program.display(), last_line(&said));
    }
    Ok(numbers(&String::from_utf8_lossy(&said.stdout)))
}

fn numbers(version: &str) -> Vec<u64> {
    let word = version.split_whitespace().nth(1).unwrap_or_default().trim_start_matches('v');
    let word = word.split(['+', '-']).next().unwrap_or_default();
    word.split('.').map_while(|n| n.parse().ok()).collect()
}

/// The disk is too full for the copies.
#[derive(Debug)]
struct NoRoom {
    free: u64,
}

impl std::fmt::Display for NoRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the disk is nearly full ({} MB are free, it takes {})", self.free >> 20, ROOM >> 20)
    }
}
impl std::error::Error for NoRoom {}

fn room() -> std::result::Result<(), NoRoom> {
    match free_space(&config::data_dir()) {
        Some(free) if free < ROOM => Err(NoRoom { free }),
        _ => Ok(()),
    }
}

/// Whether only room helps. `cp` and the bridges say it in the words of macOS, too.
fn is_full(why: &anyhow::Error) -> bool {
    why.is::<NoRoom>() || format!("{why:#}").to_lowercase().contains("no space left on device")
}

/// What went wrong. If the app has gone to the Trash meanwhile or the disk is full, it is
/// that, whatever failed first.
fn reason(why: &anyhow::Error) -> String {
    if config::app_bundle().is_none() {
        return GONE.into();
    }
    if why.is::<NoRoom>() || !is_full(why) {
        return format!("{why:#}");
    }
    NoRoom { free: free_space(&config::data_dir()).unwrap_or(0) }.to_string()
}

pub(crate) fn free_space(dir: &Path) -> Option<u64> {
    let said = Command::new("/bin/df").arg("-k").arg(dir).stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&said.stdout).into_owned();
    Some(text.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()? * 1024)
}

/// The process that launchd has for a service.
pub(super) fn process(service: &str) -> Option<String> {
    process_in(&launchctl(&["print", &address(service).ok()?]).ok()?)
}

fn process_in(said: &Output) -> Option<String> {
    String::from_utf8_lossy(&said.stdout).lines().find_map(|l| l.trim().strip_prefix("pid = ").map(str::to_string))
}

/// Also if nobody can say.
pub(super) fn may_run(service: &str) -> bool {
    let said = address(service).and_then(|a| launchctl(&["print", &a]));
    said.map_or(true, |said| !matches!(said.status.code(), Some(0 | 113)) || process_in(&said).is_some())
}

/// Whether a service answers itself. That something answers at its port isn't
/// enough. A bridge whose port is taken goes on running without one, and the
/// answer is from someone else.
fn answers(service: &str) -> bool {
    match service.strip_prefix("mautrix-") {
        Some(b) => match (config::bridge_port(b), config::provisioning_secret(b), Owner::load()) {
            (Some(port), Some(secret), Ok(owner)) => mac::bridge_whoami(port, &secret, &owner.user_id).is_ok(),
            _ => false,
        },
        None => service != SERVER || server_answers(),
    }
}

/// Waits until all of them have answered for a while, each as the same process:
/// launchd starts one that fails at its start again and again. Gives back
/// those that haven't. One that keeps running without an answer may only be
/// slow, on a Mac with much to do: it gets three times as long. All are asked at
/// once: one that hangs takes 8 seconds.
pub(super) fn not_steady(services: &[String], patience: Duration) -> Vec<String> {
    struct Seen {
        process: String,
        since: Instant,
        answers: Option<Instant>,
    }
    let (start, mut seen) = (Instant::now(), HashMap::<&String, Seen>::new());
    loop {
        let now: Vec<(Option<String>, bool)> = thread::scope(|t| {
            let asked: Vec<_> = services.iter().map(|s| t.spawn(move || process(s).map_or((None, false), |p| (Some(p), answers(s))))).collect();
            asked.into_iter().map(|a| a.join().unwrap_or_default()).collect()
        });
        let (mut late, mut only_slow) = (Vec::new(), true);
        for (s, (process, answers)) in services.iter().zip(now) {
            let Some(process) = process else {
                seen.remove(s);
                late.push(s.clone());
                only_slow = false;
                continue;
            };
            if seen.get(s).is_none_or(|one| one.process != process) {
                seen.insert(s, Seen { process, since: Instant::now(), answers: None });
            }
            let Some(one) = seen.get_mut(s) else { continue };
            one.answers = answers.then(|| one.answers.unwrap_or_else(Instant::now));
            if one.answers.is_none_or(|from| from.elapsed() < Duration::from_secs(5)) {
                late.push(s.clone());
                only_slow &= one.since.elapsed() > Duration::from_secs(20);
            }
        }
        if late.is_empty() || start.elapsed() > if only_slow { 3 * patience } else { patience } {
            return late;
        }
        thread::sleep(Duration::from_millis(500));
    }
}

pub(super) const PATIENCE: Duration = Duration::from_secs(60);

/// Not all of them run.
#[derive(Debug)]
struct Late {
    said: String,
    /// The server is one of them, and it keeps ending, although it has answered.
    server: bool,
    server_ends: bool,
}

impl std::fmt::Display for Late {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.said)
    }
}
impl std::error::Error for Late {}

/// An error if one of them doesn't stay.
fn all_stay(services: &[String]) -> std::result::Result<(), Late> {
    let was = process(SERVER);
    let late = not_steady(services, PATIENCE);
    if late.is_empty() {
        return Ok(());
    }
    // One that is the same as before only doesn't answer now.
    let server = late.iter().any(|s| s == SERVER);
    Err(Late { said: did_not_start(&late), server, server_ends: server && (was.is_none() || process(SERVER) != was) })
}

// --- there -------------------------------------------------------------------

/// Moves the services to this app, or goes on with it, with setup.lock held.
pub(super) fn take_over(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    let _nobody = nobody_connects()?;
    let mut start = start.to_vec();
    if is_at(Stage::Back) || is_at(Stage::Beginning) || is_going_back() {
        // What came with the app rested while the programs from before ran again. On a
        // full disk nobody may have written down that they do.
        start.extend(used_bridges());
    }
    let (mut record, fits) = match Record::load().filter(|r| r.stage == Stage::Moving) {
        Some(mut r) => {
            let fits = put_data_back().and_then(|()| {
                look_whether_copies_are_old(&r);
                meet_this_app(&mut r)
            });
            // One that came with the app may have been stopped on the way back.
            start.extend(used_bridges());
            (r, fits)
        }
        None => (begin()?, Ok(())),
    };
    if let Err(why) = &fits
        && why.is::<NoRoom>()
    {
        // Nothing has stopped for it. The next start goes on.
        return Err(waits_for_a_new_version(why));
    }
    let Err(why) = fits.and_then(|()| go_on(&mut record, &start, say)) else { return Ok(()) };
    let silent = is_silent(&why);
    // An app whose server has run before is still the better one, and so is one whose
    // server is only slow.
    if record.only_on && (record.answered || !keeps_ending(&why)) {
        return Err(waits_for_a_new_version(&why));
    }
    eprintln!("taking over failed, putting everything back: {why:#}");
    (record.asked, record.only_on) = (false, false);
    record.is_about_this_app();
    record.answered &= !silent;
    record.note(Stage::GoingBack);
    match go_back(record, silent) {
        Ok(Now::AsBefore) => Err(failed(&reason(&why))),
        Ok(Now::FromTheApp { but, .. }) => but.map_or(Ok(()), Err),
        Err(e) => bail!("The app could not take over what runs on this Mac ({why:#}), nor put it back: {e:#}{}", where_the_copy_is()),
    }
}

/// The copies of the server's data are from a run that was cut off. If the server has
/// answered since, something may have come that they lack, and new ones are made when
/// it stops. If not, one of them may be all there is. It may only just have started,
/// with the Mac for instance; but a newer version doesn't wait long for one that keeps
/// ending, or hangs.
fn look_whether_copies_are_old(r: &Record) {
    let answers = || {
        wait_for_server_with(|lives| if lives { 120 } else { 0 }).is_ok() && not_steady(&[SERVER.into()], Duration::from_secs(10)).is_empty()
    };
    // Once the app has had the data, the first one is for the user.
    let first = !r.only_on && runs_from_source(SERVER) && is_in(&copy(), SERVER);
    if (first || is_copied_again()) && loaded(SERVER).unwrap_or(true) && answers() {
        clear(&copy_again());
        if first {
            // If the store can't go, the rest stays with it.
            let gone = data_of(SERVER).iter().rev().try_for_each(|p| delete(&copy().join(p)));
            if let Err(e) = gone {
                eprintln!("{e:#}");
            }
        }
    }
}

/// Goes on with an app that may be another one than the one that began.
fn meet_this_app(record: &mut Record) -> Result<()> {
    if !record.only_on {
        compare_kept()?;
    }
    let app = this_app();
    if record.version == app {
        return Ok(());
    }
    // Its server isn't the one that has been running here, and the data has changed since the
    // copy. If it can't go on with that, one from right now is the way back, until it answers.
    keep_server_from_launchd();
    room_for_copy(SERVER)?;
    // The others that have moved still are what was in the app then.
    for s in every_service().iter().filter(|s| installed_program(s) == Some(program_of(s))) {
        load(s, &fs::read_to_string(plist_path(s))?)?;
    }
    record.answered = false;
    record.version = app;
    record.forget_if_replaced();
    record.save()
}

/// Has everything run from this app, and looks whether it does.
fn go_on(record: &mut Record, start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    let mut all = services();
    let answered = Cell::new(false);
    let moved = set_up(start, &|step| {
        // It comes right after the server.
        answered.set(answered.get() || step == Step::Account);
        say(step);
    });
    // Those that were there have to run, also if one has gone in the meantime.
    let new: Vec<String> = services().into_iter().filter(|s| !all.contains(s)).collect();
    all.extend(new);
    let stay = match &moved {
        Ok(()) => all_stay(&all),
        Err(_) if answered.get() => all_stay(&[SERVER.into()]),
        Err(_) => Ok(()),
    };
    if answered.get() && !stay.as_ref().is_err_and(|late| late.server) {
        clear(&copy_again());
        record.answered = true;
        record.forget_if_replaced();
        if let Err(e) = record.save() {
            eprintln!("{e:#}");
        }
    }
    moved?;
    stay?;
    if config::app_bundle().is_none() {
        // What runs is from before.
        bail!(GONE);
    }
    if record.version != this_app() {
        // Another one has taken its place meanwhile, and what had moved before runs on
        // from the old one. The next start has that move once more, and looks.
        return Ok(());
    }
    (record.made, record.with_app) = (Vec::new(), Vec::new());
    (record.asked, record.only_on) = (false, false);
    record.note(Stage::Moved);
    Ok(())
}

fn compare_kept() -> Result<()> {
    let program = |s: &str| first_argument(&fs::read_to_string(kept_plist(s)).ok()?);
    compare(every_service().into_iter().filter(|s| program_of(s).exists()).filter_map(|s| Some((program(&s)?, s))))
}

/// Looks at the programs from before, each with its service: an error if the
/// app has an older one, or one that macOS doesn't let run.
fn compare(before: impl Iterator<Item = (PathBuf, String)>) -> Result<()> {
    for (old, s) in before {
        // Twice: macOS sometimes ends a program that has just taken the place of
        // another one.
        let new = version_of(&program_of(&s)).or_else(|_| version_of(&program_of(&s))).map_err(|e| {
            eprintln!("{e:#}");
            anyhow!("{} can't be opened here", called(&s))
        })?;
        if new < version_of(&old).unwrap_or_default() {
            bail!("what runs for {} is newer than what the app has", called(&s));
        }
    }
    Ok(())
}

/// Looks whether it can work, and keeps what is there. Nothing runs
/// differently yet.
fn begin() -> Result<Record> {
    compare(from_source().into_iter().filter_map(|s| Some((installed_program(&s)?, s)))).map_err(|e| failed(&reason(&e)))?;
    room().map_err(|e| failed(&e.to_string()))?;
    let down = not_steady(&services(), PATIENCE);
    if !down.is_empty() {
        did_not_start(&down);
        let names: Vec<&str> = down.iter().map(|s| called(s)).collect();
        let why = format!("not everything is running there ({})", names.join(", "));
        return Err(NotRunning(format!("{:#}", failed(&why))).into());
    }

    private(&kept())?;
    // What is kept changes now. Until that is done there is no way back: whoever took the
    // half of it would stop the rest. One that is cut off here begins anew.
    if let Some(mut last) = Record::load() {
        last.enter(Stage::Beginning).map_err(|e| failed(&reason(&e)))?;
    }
    for old in [copy(), copy_again()] {
        delete(&old).map_err(|e| failed(&format!("{e:#}")))?;
    }
    let link = config::data_dir().join("bin/inbox");
    if services().iter().all(|s| installed_program(s).is_none_or(|p| config::bundle_of(&p).is_none())) {
        // Nothing runs from the app: what is kept from an earlier time is over.
        for s in every_service() {
            for file in [kept_plist(&s), kept_lines(&s), kept_config(&s)] {
                let _ = fs::remove_file(file);
            }
        }
        if link.symlink_metadata().is_ok_and(|m| !m.is_symlink()) {
            let _ = fs::remove_file(kept().join("inbox"));
        }
    }
    // Never one that names a program in an app: that is no way back.
    for s in services().iter().filter(|s| runs_from_source(s)) {
        write_file(&kept_plist(s), &fs::read_to_string(plist_path(s))?, 0o644)?;
        if let Some((conf, renewed)) = renewal(s).filter(|(f, _)| f.exists()) {
            keep_lines(s, &fs::read_to_string(conf)?, renewed)?;
        }
    }
    let made = BRIDGES.into_iter().flat_map(parts).filter(|p| !p.exists()).collect();
    let with_app = services().into_iter().filter(|s| !runs_from_source(s) && !kept_plist(s).exists()).collect();
    let mut record = Record { version: this_app(), made, with_app, ..Record::default() };
    record.enter(Stage::Moving)?;
    Ok(record)
}

/// What `configure` makes for a network.
fn parts(bridge: &str) -> [PathBuf; 3] {
    [registered(bridge), config::data_dir().join("bridges").join(bridge), config::secrets_dir().join(format!("provisioning-{bridge}"))]
}

const GONE: &str = "Corvy isn't in the Applications folder any more";

fn failed(why: &str) -> anyhow::Error {
    anyhow!("The app could not take over what runs on this Mac: {why}. Everything goes on as before.")
}

/// What to say in the window; the reasons go to the log.
pub(super) fn did_not_start(late: &[String]) -> String {
    for s in late {
        let log = fs::read_to_string(log_path(s)).unwrap_or_default();
        eprintln!("{s} did not start: {}", log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no reason given"));
    }
    let names: Vec<&str> = late.iter().map(|s| called(s)).collect();
    format!("{} did not start", names.join(" and "))
}

pub(super) fn called(service: &str) -> &str {
    match service.strip_prefix("mautrix-") {
        Some(bridge) => crate::network_name(bridge),
        None if service == SERVER => "the store for your chats",
        None => "the search",
    }
}

/// Everything is with the app, but not everything runs.
fn waits_for_a_new_version(why: &anyhow::Error) -> anyhow::Error {
    let (what, copy) = (reason(why), where_the_copy_is());
    if is_full(why) {
        return anyhow!("{what}. Nothing is lost. Make room, then open Corvy again{copy}");
    }
    anyhow!("{what}. Nothing is lost, and a newer version of Corvy may put it right{copy}")
}

fn where_the_copy_is() -> String {
    let mut there = String::new();
    if copy().exists() {
        there += &format!(". A copy of everything from before is in {}", copy().display());
    }
    if is_copied_again() {
        there += &format!(". A later one of your chats is in {}", copy_again().display());
    }
    there
}

// --- and back ----------------------------------------------------------------

/// Where a way back ends.
enum Now {
    AsBefore,
    /// What kept the programs from before from running, and what doesn't run from
    /// the app either.
    FromTheApp { why: String, but: Option<anyhow::Error> },
}

/// Goes back to the programs from before. If they don't run, or somebody asked
/// for it and it isn't all as before, forward again: with the app they did, or
/// at least the data is right for it. But not from a server that runs to one that
/// doesn't. `silent`: the app's has just been asked and didn't answer.
fn go_back(mut record: Record, silent: bool) -> Result<Now> {
    let (late, trouble) = back(&record);
    if trouble.is_empty() {
        (record.made, record.only_on) = (Vec::new(), false);
        record.note(Stage::Back);
        clear(&copy());
        return Ok(Now::AsBefore);
    }
    let why = trouble.iter().map(|e| format!("{e:#}")).collect::<Vec<_>>().join("; ");
    let (runs, another_app) = (!late.iter().any(|s| s == SERVER), record.version != this_app());
    let app_is_worse = silent || runs && !record.answered && !another_app;
    if app_is_worse || late.is_empty() && !record.asked {
        // As much runs as can. The next start tries it again.
        bail!(why);
    }
    eprintln!("going back failed, to the app again: {why}");
    let asked = record.asked;
    (record.asked, record.only_on) = (false, true);
    record.is_about_this_app();
    record.note(Stage::Moving);
    // Also those that weren't there before the app, and have just been stopped.
    let went = put_data_back().and_then(|()| go_on(&mut record, &used_bridges(), &|_| {}));
    if let Err(e) = &went
        && (keeps_ending(e) || runs && is_silent(e))
    {
        eprintln!("nor does the app's server run, back again: {e:#}");
        (record.asked, record.only_on, record.answered) = (asked, false, false);
        record.note(Stage::GoingBack);
        return go_back(record, true);
    }
    Ok(Now::FromTheApp { why, but: went.err().map(|e| waits_for_a_new_version(&e)) })
}

/// Gives back which services don't run then, and everything that went wrong.
fn back(record: &Record) -> (Vec<String>, Vec<anyhow::Error>) {
    // A network that was used in the meantime keeps what it has.
    let unused = BRIDGES.into_iter().filter(|b| !config::data_dir().join("bridges").join(b).join("bridge.db").exists());
    for p in unused.flat_map(parts).filter(|p| record.made.contains(p)) {
        let _ = remove_all(&p);
    }
    let old: Vec<String> = every_service().into_iter().filter(|s| kept_plist(s).exists()).collect();
    if let Err(e) = put_data_back() {
        eprintln!("{e:#}");
    }
    // Once more, right before it stops: see WAY_BACK.
    server_answers();
    let mut trouble = put_back(record, false);
    let mut late = not_steady(&old, PATIENCE);
    if !late.is_empty() || !trouble.is_empty() {
        // Again for all: one may only have been slow to stop or to start.
        trouble = put_back(record, true);
        late = not_steady(&old, PATIENCE);
    }
    if !late.is_empty() {
        trouble.insert(0, anyhow!(did_not_start(&late)));
    }
    if !late.iter().any(|s| s == SERVER) {
        clear(&copy_again());
    }
    (late, trouble)
}

/// Has launchd run everything as `before-app` says. What wasn't there then
/// stops, unless it ran from an app; its data stays. Goes through all of them, whatever fails, and gives
/// back what did. `again`: there was time enough for a server that has started.
fn put_back(record: &Record, again: bool) -> Vec<anyhow::Error> {
    let mut trouble = Vec::new();
    let mut must = |r: Result<()>| trouble.extend(r.err());
    let (old, link) = (kept().join("inbox"), config::data_dir().join("bin/inbox"));
    // A file there, not a link, was built since: that is the one to use.
    if old.exists() && !link.symlink_metadata().is_ok_and(|m| !m.is_symlink()) {
        must(fs::rename(old, link).map_err(Into::into));
    }
    for s in every_service() {
        put_back_config(&s);
        let started = put_back_one(&s, record.with_app.contains(&s));
        let waits = s == SERVER && (!again || matches!(started, Ok(true)));
        must(started.map(drop));
        if waits {
            // Before anything else moves, and nobody asks the server meanwhile.
            must(wait_for_server().or_else(try_the_copy));
        }
    }
    trouble
}

/// The old server doesn't run with what the app's has left. It gets the copy, if
/// nothing can have come since.
fn try_the_copy(why: anyhow::Error) -> Result<()> {
    let Some(copy) = way_back().filter(|_| keeps_ending(&why) && loaded(SERVER).unwrap_or(false)) else { return Err(why) };
    eprintln!("the server doesn't open its data any more; it gets the copy");
    no_way_back();
    swap(SERVER, &fs::read_to_string(kept_plist(SERVER))?, || {
        use_copy(&copy)?;
        // The copy was made when the app had renewed it already.
        put_back_config(SERVER);
        Ok(())
    })?;
    wait_for_server()
}

/// Whether it is a server that ends again and again, as one does that can't open
/// its data. One that runs and doesn't answer may only be slow.
fn keeps_ending(why: &anyhow::Error) -> bool {
    why.downcast_ref::<NoAnswer>().is_some_and(|n| !n.lives) || why.downcast_ref::<Late>().is_some_and(|l| l.server_ends)
}

/// Whether it is a server that gives no answer.
fn is_silent(why: &anyhow::Error) -> bool {
    why.is::<NoAnswer>() || keeps_ending(why)
}

/// Lines of a config from before, and those that the app has put in their place.
type Changed = Vec<(Vec<String>, Vec<String>)>;

fn changed(before: &str, after: &str) -> Changed {
    let (before, after): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let own = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect();
    if before.len() == after.len() {
        return before.iter().zip(&after).filter(|(b, a)| b != a).map(|(b, a)| (own(&[b]), own(&[a]))).collect();
    }
    let same = before.iter().zip(&after).take_while(|(b, a)| b == a).count();
    let (b, a) = (&before[same..], &after[same..]);
    let end = b.iter().rev().zip(a.iter().rev()).take_while(|(b, a)| b == a).count();
    vec![(own(&b[..b.len() - end]), own(&a[..a.len() - end]))]
}

/// A config with its lines from before. What somebody else has written there since stays,
/// and so does the name of a section that was made for the line, if there is more in it now.
fn with_lines_of_before(now: &str, changed: &Changed) -> String {
    let (mut lines, mut text): (Vec<&str>, _) = (now.lines().collect(), now.to_string());
    for (before, after) in changed.iter().filter(|(_, after)| !after.is_empty()) {
        if let Some(at) = lines.windows(after.len()).position(|w| w == after) {
            let end = at + after.len();
            let more = lines[end..].iter().find(|l| !l.trim().is_empty()).is_some_and(|l| !l.starts_with('['));
            let keep = after.iter().position(|l| more && l.starts_with('[')).map_or(0, |n| n + 1);
            lines.splice(at + keep..end, before.iter().map(String::as_str));
            text = lines.join("\n") + "\n";
        }
    }
    text
}

fn what_the_app_changes(before: &str, renewed: fn(&str) -> String) -> Changed {
    changed(before, &status::with_status(&renewed(before)))
}

fn keep_lines(service: &str, before: &str, renewed: fn(&str) -> String) -> Result<()> {
    write_file(&kept_lines(service), &serde_json::to_string_pretty(&what_the_app_changes(before, renewed))?, 0o600)
}

/// Of a config that an older version has kept as a whole.
fn keep_only_lines(service: &str) {
    let (Some((_, renewed)), Ok(before)) = (renewal(service), fs::read_to_string(kept_config(service))) else { return };
    match keep_lines(service, &before, renewed) {
        Ok(()) => delete_file(&kept_config(service)),
        Err(e) => eprintln!("{e:#}"),
    }
}

fn delete_file(file: &Path) {
    if let Err(e) = fs::remove_file(file) {
        eprintln!("{} can't be deleted: {e}", file.display());
    }
}

/// If that fails, it runs with the app's as well.
fn put_back_config(service: &str) {
    keep_only_lines(service);
    let Some((conf, _)) = renewal(service) else { return };
    let (Ok(now), Ok(kept)) = (fs::read_to_string(&conf), fs::read_to_string(kept_lines(service))) else { return };
    let Ok(changed) = serde_json::from_str(&kept) else { return };
    if let Err(e) = put_back_lines(&conf, &now, &changed) {
        eprintln!("{} can't be put back: {e:#}", conf.display());
    }
}

fn put_back_lines(conf: &Path, now: &str, changed: &Changed) -> Result<()> {
    let before = with_lines_of_before(now, changed);
    if before == now {
        return Ok(());
    }
    if status::with_status(now) == now && status::with_status(&before) != before {
        // First: if this is cut off in between, the app puts the line there again. With the
        // note still there it would take it for the user's that it is gone.
        status::forget(conf.parent().context("no folder")?)?;
    }
    rewrite(conf, &before)
}

/// True if it was started (again).
fn put_back_one(service: &str, with_app: bool) -> Result<bool> {
    let now = fs::read_to_string(plist_path(service)).ok();
    match fs::read_to_string(kept_plist(service)).ok() {
        Some(text) if now.as_ref() == Some(&text) && loaded(service)? => Ok(false),
        Some(text) => load(service, &text).map(|()| true),
        None if with_app => match now {
            Some(text) if !loaded(service)? => load(service, &text).map(|()| true),
            _ => Ok(false),
        },
        None if now.is_some() => {
            let _held = last_words::let_finish(&[service.to_string()]);
            unload(service)?;
            fs::remove_file(plist_path(service))?;
            Ok(false)
        }
        None => Ok(false),
    }
}

/// The server first, the indexer last.
fn every_service() -> Vec<String> {
    let bridges = BRIDGES.iter().map(|b| bridge_service(b));
    std::iter::once(SERVER.into()).chain(bridges).chain([INDEX.into()]).collect()
}

/// Goes on with a way back that was cut off, with setup.lock held.
pub(super) fn finish_going_back() -> Result<()> {
    let _nobody = nobody_connects()?;
    let record = Record::load().context("no way back was begun")?;
    if record.asked {
        return undone(go_back(record, false));
    }
    match go_back(record, false) {
        Ok(Now::AsBefore) => Ok(()),
        Ok(Now::FromTheApp { but, .. }) => but.map_or(Ok(()), Err),
        Err(e) => bail!("The app could not take over what runs on this Mac, nor put it back: {e:#}{}", where_the_copy_is()),
    }
}

fn undone(went: Result<Now>) -> Result<()> {
    match went {
        Ok(Now::AsBefore) => Ok(()),
        Ok(Now::FromTheApp { why, but: None }) => bail!("Going back did not work: {why}. So everything runs from the app again, and nothing is lost."),
        Ok(Now::FromTheApp { why, but: Some(e) }) => bail!("Going back did not work: {why}. With the app: {e:#}"),
        Err(e) => bail!("Going back did not work: {e:#}{}", where_the_copy_is()),
    }
}

/// Goes back to the installation from before the app, whose programs are still
/// there. The app doesn't take it over by itself again; `inbox setup` does.
pub fn undo() -> Result<()> {
    whole()?;
    not_from_elsewhere()?;
    let nothing = || anyhow!("There is no installation from before the app to go back to; nothing was changed.");
    let _alone = alone()?.ok_or_else(nothing)?;
    let _nobody = nobody_connects()?;
    let mut record = Record::load().filter(|r| !matches!(r.stage, Stage::Back | Stage::Beginning)).ok_or_else(nothing)?;
    let old: Vec<String> = every_service().into_iter().filter(|s| kept_plist(s).exists()).collect();
    if config::app_bundle().is_none() || old.first().is_none_or(|s| s != SERVER) {
        return Err(nothing());
    }
    for s in &old {
        let program = first_argument(&fs::read_to_string(kept_plist(s))?).context("a launchd file without a program")?;
        // In the place of the old `inbox` is a link to the one in the app.
        let waits = *s == INDEX && kept().join("inbox").exists();
        if !waits && !program.canonicalize().is_ok_and(|p| is_from_source(&p)) {
            bail!("{} is gone; nothing was changed. scripts/install.sh builds it again.", program.display());
        }
    }
    (record.asked, record.with_app) = (true, Vec::new());
    record.enter(Stage::GoingBack)?;
    undone(go_back(record, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "made-up-key-5f2c";

    /// What is kept of a config is only what has changed, and with that it is as it was.
    #[test]
    fn of_a_config_only_the_changed_lines_are_kept() {
        let common = include_str!("../../../../config/bridge-common.yaml.in").replace("@PROVISIONING_SECRET@", KEY).replace("message_status_events: true", "message_status_events: false");
        let whatsapp = include_str!("../../../../config/network-whatsapp.yaml").replace("auto_request_media: false", "auto_request_media: true") + &common;
        let signal = include_str!("../../../../config/network-signal.yaml").to_string() + &common;
        let server = SERVER_CONFIG.lines().filter(|l| !l.contains("max_request_size")).collect::<Vec<_>>().join("\n") + "\n";
        let older = server.replace("[global.http]\n", "");
        let same: fn(&str) -> String = |conf| conf.into();
        for (before, renewed, lines) in [(&whatsapp, without_requests as fn(&str) -> String, 2), (&signal, same, 1), (&server, with_limit, 1), (&older, with_limit, 1)] {
            let after = status::with_status(&renewed(before));
            assert_ne!(*before, after);
            let changed = what_the_app_changes(before, renewed);
            assert_eq!(changed.len(), lines);
            let kept = serde_json::to_string(&changed).unwrap();
            assert!(kept.len() < 250 && !kept.contains(KEY), "{kept}");
            assert_eq!(with_lines_of_before(&after, &changed), *before);
            assert_eq!(with_lines_of_before(before, &changed), *before, "it was never changed, or is back already");
            // Somebody has written something into it since.
            let theirs = |conf: &str| format!("# mine\n{conf}# and mine\n");
            if *before != older {
                assert_eq!(with_lines_of_before(&theirs(&after), &changed), theirs(before));
            }
        }
        // Also in the section that is there only for the app's line.
        let changed = what_the_app_changes(&older, with_limit);
        let now = with_limit(&older) + "mine = 1\n";
        assert_eq!(with_lines_of_before(&now, &changed), older.clone() + "\n[global.http]\nmine = 1\n");
        assert_eq!(with_lines_of_before(&(with_limit(&older) + "\n[mine]\nx = 1\n"), &changed), older + "\n[mine]\nx = 1\n");
    }

    /// The note that a bridge ran with its new line goes before the line does, so that it
    /// gets the line again whatever cuts this off.
    #[test]
    fn a_config_goes_back_without_a_note_that_says_otherwise() {
        let dir = tempfile::tempdir().unwrap();
        let (conf, note) = (dir.path().join("config.yaml"), dir.path().join("status-events.json"));
        let (before, after) = ("    message_status_events: false\nkey: x\n", "    message_status_events: true\nkey: x\n");
        let changed = changed(before, after);
        write_file(&conf, after, 0o600).unwrap();
        // It can't go: then nothing does.
        fs::create_dir_all(note.join("something")).unwrap();
        assert!(put_back_lines(&conf, after, &changed).is_err());
        assert_eq!(fs::read_to_string(&conf).unwrap(), after);
        fs::remove_dir_all(&note).unwrap();

        write_file(&note, "\"runs\"", 0o600).unwrap();
        put_back_lines(&conf, after, &changed).unwrap();
        assert_eq!((fs::read_to_string(&conf).unwrap().as_str(), note.exists()), (before, false));
        assert_eq!(conf.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        // The user had turned it off in the meantime: that is still known.
        write_file(&note, "\"runs\"", 0o600).unwrap();
        let another = ("x: 1\n", "x: 2\n");
        let both = super::changed(&(before.to_string() + another.0), &(after.to_string() + another.1));
        put_back_lines(&conf, &(before.to_string() + another.1), &both).unwrap();
        assert_eq!((fs::read_to_string(&conf).unwrap(), note.exists()), (before.to_string() + another.0, true));
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(numbers("tuwunel 2.1.1"), [2, 1, 1]);
        assert_eq!(numbers("tuwunel 2.1.1 (1234abc)"), [2, 1, 1]);
        assert_eq!(numbers("mautrix-signal v26.12 (built at Fri, 25 Dec 2026 with go1.27.5)"), [26, 12]);
        assert_eq!(numbers("mautrix-signal v26.12.1+dev.1234abc (built at …)"), [26, 12, 1]);
        assert!(numbers("inbox 0.10.0") > numbers("inbox 0.9.3"));
        assert!(numbers("mautrix-x v26.12.1") > numbers("mautrix-x v26.12"));
        assert!(numbers("").is_empty() && numbers("no version here").is_empty());
    }

    #[test]
    fn what_an_older_version_wrote_down_is_still_read() {
        let r: Record = serde_json::from_str(r#"{ "stage": "back", "at": 7, "asked": true, "something new": 1 }"#).unwrap();
        assert_eq!((r.stage, r.at, r.asked, r.only_on), (Stage::Back, 7, true, false));
    }

    #[test]
    fn there_is_room_on_a_disk() {
        assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
        assert_eq!(free_space(Path::new("/no such folder")), None);
    }
}
