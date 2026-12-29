//! Corvy was installed with the scripts, and now there is the app: its
//! services move to the programs in the app, so that they are updated with it.
//! Chats, logins, settings and configs stay what and where they are.
//!
//! What this changes is kept in `before-app` in the data folder:
//! - the launchd files of the services and the `inbox` built from source (the
//!   other programs stay in `bin`),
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

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How long the copy from before stays.
const COPY_KEPT: Duration = Duration::from_secs(14 * 24 * 3600);
/// Going back takes the data from the copy only this soon after it was made.
/// Later there would be messages in the data that the copy doesn't have.
const COPY_USED: Duration = Duration::from_secs(3600);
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
    /// The app's server is newer than the one before. It may have changed the
    /// data so that the old one doesn't open it any more.
    newer: bool,
    /// When the data of each service was copied, right before it moved.
    copied: HashMap<String, i64>,
    /// What was there before doesn't run any more. So it stays on the way to the
    /// app, if need be until there is one that works.
    only_on: bool,
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

impl Record {
    fn load() -> Option<Record> {
        serde_json::from_str(&fs::read_to_string(kept().join("stage.json")).ok()?).ok()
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

/// A config that `renew_config` may change.
fn kept_config(service: &str) -> PathBuf {
    kept().join(format!("{service}.config"))
}

fn copy() -> PathBuf {
    kept().join("data")
}

/// Where the data goes that the copy took the place of.
fn replaced() -> PathBuf {
    kept().join("replaced")
}

/// What a service writes to, in the data folder.
fn data_of(service: &str) -> Vec<PathBuf> {
    match service.strip_prefix("mautrix-") {
        Some(bridge) => vec![Path::new("bridges").join(bridge)],
        None if service == SERVER => vec!["tuwunel".into(), "appservices".into()],
        None => ["index.sqlite", "index.sqlite-wal", "settings.json", "agent-access.json"].map(PathBuf::from).to_vec(),
    }
}

/// Copies what a service writes to, if this is the takeover and its program
/// from before has just stopped.
pub(super) fn keep_copy(service: &str) -> Result<()> {
    let Some(mut record) = Record::load().filter(|r| r.stage == Stage::Moving && runs_from_source(service)) else { return Ok(()) };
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
    for part in data_of(service) {
        let (from, to) = (config::data_dir().join(&part), copy().join(&part));
        if !from.exists() {
            continue;
        }
        // One that is there already is from an attempt that was cut off here, and
        // the old program has been running again since then. But on the way that
        // only leads to the app, it is the one from before all this.
        if to.exists() {
            if record.only_on {
                continue;
            }
            remove_all(&to)?;
        }
        let folder = to.parent().context("no folder")?;
        private(&copy())?;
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
        record.copied.insert(service.into(), now());
    }
    record.save()
}

fn remove_all(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

fn private(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("{} can't be written", dir.display()))?;
    Ok(fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?)
}

/// Puts the copy of a stopped service's data in place, or changes nothing.
fn use_copy(service: &str) -> Result<()> {
    // Each time a folder of its own: what an earlier attempt left there may be
    // the only place where a message still is.
    let this_time = replaced().join(now().to_string());
    let mut done = Vec::new();
    let mut put = |from: PathBuf, to: PathBuf| -> Result<()> {
        fs::rename(&from, &to).with_context(|| format!("{} can't be moved", from.display()))?;
        done.push((from, to));
        Ok(())
    };
    let mut all = || {
        for part in data_of(service) {
            let (data, copied, aside) = (config::data_dir().join(&part), copy().join(&part), this_time.join(&part));
            if !copied.exists() {
                continue;
            }
            if data.exists() {
                private(&replaced())?;
                fs::create_dir_all(aside.parent().context("no folder")?)?;
                put(data.clone(), aside)?;
            }
            put(copied, data)?;
        }
        Ok(())
    };
    let went = all();
    if went.is_err() {
        for (from, to) in done.into_iter().rev() {
            let _ = fs::rename(to, from);
        }
    }
    went
}

/// `use_copy` was cut off: the data is set aside, and nothing is in its place.
/// The app opens what was set aside, and it has all that came since the copy; so
/// on the way there it comes back. Without this, everything would start empty.
fn put_data_back(record: &Record) -> Result<()> {
    let is_there = |p: &PathBuf| p.symlink_metadata().is_ok();
    let mut aside: Vec<(i64, PathBuf)> = fs::read_dir(replaced())
        .map(|all| all.filter_map(|d| Some((d.as_ref().ok()?.file_name().to_str()?.parse().ok()?, d.ok()?.path()))).collect())
        .unwrap_or_default();
    aside.sort();
    // The index never gets a copy.
    for s in every_service().iter().filter(|s| *s != INDEX) {
        // What was set aside before the copy was made is from an earlier time.
        let since = record.copied.get(s).copied().unwrap_or(i64::MAX);
        for part in data_of(s) {
            let data = config::data_dir().join(&part);
            let mut from = aside.iter().rev().filter(|(at, _)| *at >= since).map(|(_, dir)| dir.join(&part)).chain([copy().join(&part)]);
            if !is_there(&data) && let Some(from) = from.find(is_there) {
                eprintln!("{s} was cut off from its data; it comes back from {}", from.display());
                fs::rename(from, data)?;
            }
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
    let old = || Record::load().is_some_and(|r| (r.only_on || matches!(r.stage, Stage::Moved | Stage::Back)) && is_past(r.at, COPY_KEPT));
    if !old() || !copy().exists() && !replaced().exists() {
        return;
    }
    let Ok(_alone) = alone() else { return };
    if old() {
        delete(&[copy(), replaced()]);
    }
}

fn delete(dirs: &[PathBuf]) {
    for dir in dirs {
        if let Err(e) = fs::remove_dir_all(dir)
            && dir.exists()
        {
            eprintln!("{} can't be deleted: {e}", dir.display());
        }
    }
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

pub(crate) fn free_space(dir: &Path) -> Option<u64> {
    let said = Command::new("/bin/df").arg("-k").arg(dir).stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&said.stdout).into_owned();
    Some(text.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()? * 1024)
}

/// The process that launchd has for a service.
fn process(service: &str) -> Option<String> {
    let said = launchctl(&["print", &address(service).ok()?]).ok()?;
    String::from_utf8_lossy(&said.stdout).lines().find_map(|l| l.trim().strip_prefix("pid = ").map(str::to_string))
}

/// Whether a service answers itself. That something answers at its port isn't
/// enough. A bridge whose port is taken goes on running without one, and the
/// answer is from someone else.
fn answers(service: &str) -> bool {
    match service.strip_prefix("mautrix-") {
        Some(b) => match (config::bridge_port(b), config::provisioning_secret(b), Owner::load()) {
            (Some(port), Some(secret), Ok(owner)) => crate::matrix::bridge_whoami(port, &secret, &owner.user_id).is_ok(),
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
        let now: Vec<(Option<String>, bool)> = std::thread::scope(|t| {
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
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub(super) const PATIENCE: Duration = Duration::from_secs(60);

// --- whether the old programs can go on with the data --------------------------

/// The versions a bridge's database has, one for each part of the bridge: what
/// it is, and what a program has to know at least to open it (`compat`).
fn versions(data: &Path, bridge: &str) -> Result<HashMap<String, (i64, i64)>> {
    let db = rusqlite::Connection::open_with_flags(data.join("bridges").join(bridge).join("bridge.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(5))?;
    let mut tables = db.prepare(
        "SELECT name FROM sqlite_master AS t WHERE type = 'table' AND name LIKE '%version'
         AND (SELECT group_concat(name) FROM pragma_table_info(t.name)) = 'version,compat'",
    )?;
    let mut all = HashMap::new();
    for table in tables.query_map([], |r| r.get::<_, String>(0))? {
        let table = table?;
        let version = db.query_row(&format!("SELECT version, compat FROM \"{table}\""), [], |r| Ok((r.get(0)?, r.get::<_, Option<i64>>(1)?)));
        if let Ok((version, compat)) = version {
            all.insert(table, (version, compat.filter(|c| *c != 0).unwrap_or(version)));
        }
    }
    Ok(all)
}

/// Whether a bridge's database asks for more than the program from before
/// knows, so that it refuses to open it. What it knows is what it had brought
/// the database to.
fn needs_newer(now: &HashMap<String, (i64, i64)>, before: &HashMap<String, (i64, i64)>) -> bool {
    now.iter().any(|(part, (_, compat))| before.get(part).is_some_and(|(known, _)| compat > known))
}

/// Whether the program from before, which doesn't run, can't go on with the
/// data that a newer one has had. If it is only slow, or fails for another
/// reason, the copy wouldn't help, and what came since would be missing.
fn is_locked_out(service: &str, record: &Record) -> bool {
    match service.strip_prefix("mautrix-") {
        Some(b) => match (versions(&config::data_dir(), b), versions(&copy(), b)) {
            (Ok(now), Ok(before)) => needs_newer(&now, &before),
            _ => false,
        },
        // The server's data doesn't tell. But one that can't open it ends.
        None => service == SERVER && record.newer && ends_again_and_again(service),
    }
}

fn ends_again_and_again(service: &str) -> bool {
    let first = process(service);
    std::thread::sleep(Duration::from_secs(12));
    loaded(service).unwrap_or(false) && (first.is_none() || process(service) != first)
}

// --- there -------------------------------------------------------------------

/// Moves the services to this app, or goes on with it, with setup.lock held.
pub(super) fn take_over(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    let _nobody = nobody_connects()?;
    let mut start = start.to_vec();
    let (mut record, fits) = match Record::load().filter(|r| r.stage == Stage::Moving) {
        Some(mut r) => {
            let fits = put_data_back(&r).and_then(|()| meet_this_app(&mut r));
            // One that came with the app may have been stopped on the way back.
            start.extend(used_bridges());
            (r, fits)
        }
        None => (begin()?, Ok(())),
    };
    let Err(why) = fits.and_then(|()| go_on(&mut record, &start, say)) else { return Ok(()) };
    if record.only_on {
        bail!("{why:#}. What ran here before the app doesn't run any more either; a new version of Corvy may put that right{}", where_the_copy_is());
    }
    eprintln!("taking over failed, putting everything back: {why:#}");
    (record.asked, record.version) = (false, this_app());
    record.note(Stage::GoingBack);
    match go_back(record) {
        Ok(Now::AsBefore) => Err(failed(&format!("{why:#}"))),
        Ok(Now::FromTheApp(_)) => Ok(()),
        Err(e) => bail!("The app could not take over what runs on this Mac ({why:#}), nor put it back: {e:#}{}", where_the_copy_is()),
    }
}

/// Goes on with an app that may be another one than the one that began.
fn meet_this_app(record: &mut Record) -> Result<()> {
    let (before, app) = (record.newer, this_app());
    if !record.only_on {
        record.newer |= compare_kept()?;
    }
    if record.version == app && record.newer == before {
        return Ok(());
    }
    if record.version != app {
        // Those that have moved still are what was in the app then.
        for s in services().iter().filter(|s| installed_program(s) == Some(program_of(s))) {
            load(s, &fs::read_to_string(plist_path(s))?)?;
        }
        record.version = app;
    }
    record.save()
}

/// Has everything run from this app, and looks whether it does.
fn go_on(record: &mut Record, start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    let mut all = services();
    let moved = set_up(start, say);
    if let Some(written) = Record::load() {
        record.copied = written.copied;
    }
    moved?;
    // Those that were there have to run, also if one has gone in the meantime.
    let new: Vec<String> = services().into_iter().filter(|s| !all.contains(s)).collect();
    all.extend(new);
    let late = not_steady(&all, PATIENCE);
    if !late.is_empty() {
        bail!(did_not_start(&late));
    }
    (record.made, record.copied) = (Vec::new(), HashMap::new());
    (record.newer, record.asked, record.only_on) = (false, false, false);
    record.note(Stage::Moved);
    Ok(())
}

fn compare_kept() -> Result<bool> {
    let program = |s: &str| first_argument(&fs::read_to_string(kept_plist(s)).ok()?);
    compare(every_service().into_iter().filter(|s| program_of(s).exists()).filter_map(|s| Some((program(&s)?, s))))
}

/// Looks at the programs from before, each with its service: an error if the
/// app has an older one, or one that macOS doesn't let run. True if the app's
/// server is newer.
fn compare(before: impl Iterator<Item = (PathBuf, String)>) -> Result<bool> {
    let mut newer = false;
    for (old, s) in before {
        // Twice: macOS sometimes ends a program that has just taken the place of
        // another one.
        let new = version_of(&program_of(&s)).or_else(|_| version_of(&program_of(&s))).map_err(|e| {
            eprintln!("{e:#}");
            anyhow!("{} can't be opened here", called(&s))
        })?;
        let old = version_of(&old).unwrap_or_default();
        if new < old {
            bail!("what runs for {} is newer than what the app has", called(&s));
        }
        newer |= s == SERVER && new > old;
    }
    Ok(newer)
}

/// Looks whether it can work, and keeps what is there. Nothing runs
/// differently yet.
fn begin() -> Result<Record> {
    let newer = compare(from_source().into_iter().filter_map(|s| Some((installed_program(&s)?, s)))).map_err(|e| failed(&format!("{e:#}")))?;
    if let Some(free) = free_space(&config::data_dir()).filter(|f| *f < ROOM) {
        return Err(failed(&format!("the disk is nearly full ({} MB are free, it takes {})", free >> 20, ROOM >> 20)));
    }
    let down = not_steady(&services(), PATIENCE);
    if !down.is_empty() {
        did_not_start(&down);
        let names: Vec<&str> = down.iter().map(|s| called(s)).collect();
        let why = format!("not everything is running there ({})", names.join(", "));
        return Err(NotRunning(format!("{:#}", failed(&why))).into());
    }

    private(&kept())?;
    delete(&[copy()]);
    let link = config::data_dir().join("bin/inbox");
    if services().iter().all(|s| installed_program(s).is_none_or(|p| config::bundle_of(&p).is_none())) {
        // Nothing runs from the app: what is kept from an earlier time is over.
        for s in every_service() {
            let _ = fs::remove_file(kept_plist(&s));
        }
        if link.symlink_metadata().is_ok_and(|m| !m.is_symlink()) {
            let _ = fs::remove_file(kept().join("inbox"));
        }
    }
    // Never one that names a program in an app: that is no way back.
    for s in services().iter().filter(|s| runs_from_source(s)) {
        write_file(&kept_plist(s), &fs::read_to_string(plist_path(s))?, 0o644)?;
        if let Some((conf, _)) = renewal(s) {
            write_file(&kept_config(s), &fs::read_to_string(conf)?, 0o600)?;
        }
    }
    let made = BRIDGES.into_iter().flat_map(parts).filter(|p| !p.exists()).collect();
    let mut record = Record { version: this_app(), made, newer, ..Record::default() };
    record.enter(Stage::Moving)?;
    Ok(record)
}

/// What `configure` makes for a network.
fn parts(bridge: &str) -> [PathBuf; 3] {
    [registered(bridge), config::data_dir().join("bridges").join(bridge), config::secrets_dir().join(format!("provisioning-{bridge}"))]
}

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

fn called(service: &str) -> &str {
    match service.strip_prefix("mautrix-") {
        Some(bridge) => crate::network_name(bridge),
        None if service == SERVER => "the store for your chats",
        None => "the search",
    }
}

fn where_the_copy_is() -> String {
    if !copy().exists() {
        return String::new();
    }
    format!(". A copy of everything from before is in {}", copy().display())
}

// --- and back ----------------------------------------------------------------

/// Where a way back ends.
enum Now {
    AsBefore,
    /// What kept the programs from before from running.
    FromTheApp(String),
}

/// Goes back to the programs from before. If they don't run, or somebody asked
/// for it and it isn't all as before, forward again: with the app they did, or
/// at least the data is right for it.
fn go_back(mut record: Record) -> Result<Now> {
    let (late, trouble) = back(&record);
    if trouble.is_empty() {
        (record.made, record.copied, record.only_on) = (Vec::new(), HashMap::new(), false);
        record.note(Stage::Back);
        let _ = fs::remove_dir_all(copy());
        return Ok(Now::AsBefore);
    }
    let trouble = trouble.join("; ");
    if late.is_empty() && !record.asked {
        // Everything runs, though not all from the right place. The next start
        // tries that again.
        bail!(trouble);
    }
    eprintln!("going back failed, to the app again: {trouble}");
    (record.asked, record.only_on) = (false, true);
    record.note(Stage::Moving);
    // Also those that weren't there before the app, and have just been stopped.
    match put_data_back(&record).and_then(|()| go_on(&mut record, &used_bridges(), &|_| {})) {
        Ok(()) => Ok(Now::FromTheApp(trouble)),
        Err(e) => bail!("{trouble}. With the app: {e:#}"),
    }
}

/// Gives back which services don't run then, and everything that went wrong.
fn back(record: &Record) -> (Vec<String>, Vec<String>) {
    // A network that was used in the meantime keeps what it has.
    let unused = BRIDGES.into_iter().filter(|b| !config::data_dir().join("bridges").join(b).join("bridge.db").exists());
    for p in unused.flat_map(parts).filter(|p| record.made.contains(p)) {
        let _ = remove_all(&p);
    }
    let old: Vec<String> = every_service().into_iter().filter(|s| kept_plist(s).exists()).collect();
    let mut trouble = put_back();
    let mut late = not_steady(&old, PATIENCE);
    for s in late.iter().filter(|s| gets_copy(s, record)) {
        eprintln!("{s} doesn't open its data any more; it gets the copy from before the app");
        if let Err(e) = fs::read_to_string(kept_plist(s)).map_err(Into::into).and_then(|text| swap(s, &text, || use_copy(s))) {
            eprintln!("{e:#}");
        }
    }
    if !late.is_empty() || !trouble.is_empty() {
        // Again for all: one may only have been slow to stop or to start.
        trouble = put_back();
        late = not_steady(&old, PATIENCE);
    }
    if !late.is_empty() {
        trouble.insert(0, did_not_start(&late));
    }
    (late, trouble)
}

/// Whether a service that doesn't run any more gets its data from the copy.
fn gets_copy(service: &str, record: &Record) -> bool {
    // The old `inbox` reads the index of a newer one, which the window has open.
    if service == INDEX {
        return false;
    }
    // Set aside, and then it was cut off.
    let half = data_of(service).iter().any(|p| copy().join(p).exists() && !config::data_dir().join(p).exists());
    // Whoever asked gets the app back instead, with the messages since then.
    let soon = !record.asked && record.copied.get(service).is_some_and(|at| !is_past(*at, COPY_USED));
    half || soon && is_locked_out(service, record)
}

/// Has launchd run everything as `before-app` says. What wasn't there then
/// stops; its data stays. Goes through all of them, whatever fails, and gives
/// back what did.
fn put_back() -> Vec<String> {
    let mut trouble = Vec::new();
    let mut must = |r: Result<()>| {
        if let Err(e) = r {
            trouble.push(format!("{e:#}"));
        }
    };
    let (old, link) = (kept().join("inbox"), config::data_dir().join("bin/inbox"));
    // A file there, not a link, was built since: that is the one to use.
    if old.exists() && !link.symlink_metadata().is_ok_and(|m| !m.is_symlink()) {
        must(fs::rename(old, link).map_err(Into::into));
    }
    for s in every_service() {
        // It runs with the app's as well.
        if let Err(e) = put_back_config(&s) {
            eprintln!("{e:#}");
        }
        must(put_back_one(&s));
        if s == SERVER {
            must(wait_for_server());
        }
    }
    trouble
}

/// Unless somebody has changed it since.
fn put_back_config(service: &str) -> Result<()> {
    let (Some((conf, renewed)), Ok(before)) = (renewal(service), fs::read_to_string(kept_config(service))) else { return Ok(()) };
    match fs::read_to_string(&conf) {
        Ok(now) if now != before && now == renewed(&before) => rewrite(&conf, &before),
        _ => Ok(()),
    }
}

fn put_back_one(service: &str) -> Result<()> {
    let now = fs::read_to_string(plist_path(service)).ok();
    match fs::read_to_string(kept_plist(service)).ok() {
        Some(text) if now.as_ref() == Some(&text) && loaded(service)? => Ok(()),
        Some(text) => load(service, &text),
        None if now.is_some() => {
            unload(service)?;
            Ok(fs::remove_file(plist_path(service))?)
        }
        None => Ok(()),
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
        return undone(go_back(record));
    }
    match go_back(record) {
        Ok(_) => Ok(()),
        Err(e) => bail!("The app could not take over what runs on this Mac, nor put it back: {e:#}{}", where_the_copy_is()),
    }
}

fn undone(went: Result<Now>) -> Result<()> {
    match went {
        Ok(Now::AsBefore) => Ok(()),
        Ok(Now::FromTheApp(why)) => bail!("Going back did not work: {why}. So everything runs from the app again, and nothing is lost."),
        Err(e) => bail!("Going back did not work: {e:#}{}", where_the_copy_is()),
    }
}

/// Goes back to the installation from before the app, whose programs are still
/// there. The app doesn't take it over by itself again; `inbox setup` does.
pub fn undo() -> Result<()> {
    whole()?;
    not_from_elsewhere()?;
    let _alone = alone()?;
    let _nobody = nobody_connects()?;
    let nothing = || anyhow!("There is no installation from before the app to go back to; nothing was changed.");
    let mut record = Record::load().filter(|r| r.stage != Stage::Back).ok_or_else(nothing)?;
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
    record.asked = true;
    record.enter(Stage::GoingBack)?;
    undone(go_back(record))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_database_says_which_programs_it_is_for() {
        let dir = std::env::temp_dir().join(format!("corvy-versions-{}", std::process::id()));
        let (now, before) = (dir.join("now"), dir.join("before"));
        let made = |data: &Path, sql: &str| {
            fs::create_dir_all(data.join("bridges/signal")).unwrap();
            let db = rusqlite::Connection::open(data.join("bridges/signal/bridge.db")).unwrap();
            db.execute_batch(&format!("PRAGMA journal_mode = WAL; {sql}")).unwrap();
        };
        // The third is no version of the database.
        let all = "CREATE TABLE version (version INTEGER, compat INTEGER); INSERT INTO version VALUES (27, 9);
            CREATE TABLE store_version (version INTEGER, compat INTEGER); INSERT INTO store_version VALUES (12, NULL);
            CREATE TABLE app_state_version (jid TEXT, version INTEGER, hash BLOB); INSERT INTO app_state_version VALUES ('x', 5, '');";
        made(&now, all);
        made(&before, all);
        let locked_out = || needs_newer(&versions(&now, "signal").unwrap(), &versions(&before, "signal").unwrap());
        assert_eq!(versions(&now, "signal").unwrap(), HashMap::from([("version".into(), (27, 9)), ("store_version".into(), (12, 12))]));
        assert!(!locked_out(), "nothing has changed");
        made(&now, "UPDATE version SET version = 30, compat = 27; UPDATE app_state_version SET version = 99");
        assert!(!locked_out(), "newer, but the old program may still open it");
        made(&now, "CREATE TABLE new_version (version INTEGER, compat INTEGER); INSERT INTO new_version VALUES (4, 4)");
        assert!(!locked_out(), "a part that the old program doesn't know, it doesn't ask for");
        made(&now, "UPDATE store_version SET version = 13");
        assert!(locked_out(), "one part of several is enough");
        assert!(versions(&dir, "signal").is_err());
        fs::remove_dir_all(dir).unwrap();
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
