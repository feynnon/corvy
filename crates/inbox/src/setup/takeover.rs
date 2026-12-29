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
//! `inbox setup --undo` puts it back later.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    /// On the way to the app, or not yet seen running from it.
    Moving,
    /// Everything ran from the app.
    Moved,
    /// On the way back to the programs from before.
    GoingBack,
    /// Everything runs as before the app.
    Back,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    stage: Stage,
    /// When this stage began, in seconds since 1970.
    at: i64,
    /// When the services began to move, and the copy was made.
    begun: i64,
    /// The app's version.
    version: String,
    /// Going back because somebody wanted it, not because the app failed.
    asked: bool,
    /// What networks got that had nothing before. It goes if this fails.
    made: Vec<PathBuf>,
    /// The services whose program in the app is newer than theirs. It may have
    /// changed their data so that the old one doesn't open it any more.
    newer: Vec<String>,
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
        write_file(&kept().join("stage.json"), &serde_json::to_string_pretty(self)?, 0o600)
    }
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

/// Whether the app should not try by itself: somebody went back, or this
/// version has failed at it.
pub(super) fn is_declined() -> bool {
    Record::load().is_some_and(|r| r.stage == Stage::Back && (r.asked || r.version == env!("CARGO_PKG_VERSION")))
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
    if !is_moving() || !runs_from_source(service) {
        return Ok(());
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
    for part in data_of(service) {
        let (from, to) = (config::data_dir().join(&part), copy().join(&part));
        if !from.exists() || to.exists() {
            continue;
        }
        let folder = to.parent().context("no folder")?;
        private(&copy())?;
        fs::create_dir_all(folder)?;
        // Whole or not at all.
        let half = folder.join(".half");
        let _ = fs::remove_dir_all(&half);
        let _ = fs::remove_file(&half);
        let done = Command::new("/bin/cp").arg("-Rcp").args([&from, &half]).stdin(Stdio::null()).output()?;
        if !done.status.success() {
            let _ = fs::remove_dir_all(&half);
            bail!("{} can't be copied: {}", from.display(), last_line(&done));
        }
        fs::rename(half, to)?;
    }
    Ok(())
}

fn private(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    Ok(fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?)
}

/// Puts the copy of a stopped service's data in place.
fn use_copy(service: &str) -> Result<()> {
    for part in data_of(service) {
        let (data, copied, aside) = (config::data_dir().join(&part), copy().join(&part), replaced().join(&part));
        if !copied.exists() {
            continue;
        }
        if data.exists() {
            private(&replaced())?;
            fs::create_dir_all(aside.parent().context("no folder")?)?;
            fs::rename(&data, aside)?;
        }
        fs::rename(copied, data)?;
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
    let old = || Record::load().is_some_and(|r| matches!(r.stage, Stage::Moved | Stage::Back) && is_past(r.at, COPY_KEPT));
    if !old() || !copy().exists() && !replaced().exists() {
        return;
    }
    let Ok(_alone) = alone() else { return };
    if old() {
        clear_copy();
    }
}

fn clear_copy() {
    for dir in [copy(), replaced()] {
        if let Err(e) = fs::remove_dir_all(&dir)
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

fn free_space(dir: &Path) -> Option<u64> {
    let said = Command::new("/bin/df").arg("-k").arg(dir).stdin(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&said.stdout).into_owned();
    Some(text.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()? * 1024)
}

/// The process of a service that is up: it has one, and answers itself. That
/// something answers at its port isn't enough. A bridge whose port is taken
/// goes on running without one, and the answer is from someone else.
fn up(service: &str) -> Option<String> {
    let said = launchctl(&["print", &address(service).ok()?]).ok()?;
    let pid = String::from_utf8_lossy(&said.stdout).lines().find_map(|l| l.trim().strip_prefix("pid = ").map(str::to_string))?;
    let answers = match service.strip_prefix("mautrix-") {
        Some(b) => {
            let (port, secret, owner) = (config::bridge_port(b)?, config::provisioning_secret(b)?, Owner::load().ok()?);
            crate::matrix::bridge_whoami(port, &secret, &owner.user_id).is_ok()
        }
        None => service != SERVER || server_answers(),
    };
    answers.then_some(pid)
}

/// Waits until all of them have been up for a while, each as the same process:
/// launchd starts one that fails at its start again and again. Gives back
/// those that aren't. All are asked at once: one that hangs takes 8 seconds.
fn not_steady(services: &[String], patience: Duration) -> Vec<String> {
    let (start, mut since) = (Instant::now(), HashMap::<&String, (String, Instant)>::new());
    loop {
        let pids: Vec<Option<String>> = std::thread::scope(|t| {
            let asked: Vec<_> = services.iter().map(|s| t.spawn(move || up(s))).collect();
            asked.into_iter().map(|a| a.join().unwrap_or(None)).collect()
        });
        let mut late = Vec::new();
        for (s, pid) in services.iter().zip(pids) {
            let from = match (pid, since.get(s)) {
                (Some(pid), Some((known, from))) if *known == pid => *from,
                (Some(pid), _) => {
                    since.insert(s, (pid, Instant::now()));
                    Instant::now()
                }
                (None, _) => {
                    since.remove(s);
                    Instant::now()
                }
            };
            if from.elapsed() < Duration::from_secs(5) {
                late.push(s.clone());
            }
        }
        if late.is_empty() || start.elapsed() > patience {
            return late;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Every service with a launchd file that doesn't run.
fn not_running() -> Vec<String> {
    not_steady(&services(), Duration::from_secs(60))
}

// --- there -------------------------------------------------------------------

/// Moves the services to this app, or goes on with it, with setup.lock held.
pub(super) fn take_over(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    let _nobody = nobody_connects()?;
    let mut start = start.to_vec();
    let mut record = match Record::load().filter(|r| r.stage == Stage::Moving) {
        Some(r) => {
            // One that came with the app may have been stopped on the way back.
            start.extend(used_bridges());
            r
        }
        None => begin()?,
    };
    let why = match set_up(&start, say) {
        Ok(()) => match not_running().as_slice() {
            [] => return arrived(&mut record),
            late => did_not_start(late),
        },
        Err(e) => format!("{e:#}"),
    };
    eprintln!("taking over failed, putting everything back: {why}");
    (record.asked, record.version) = (false, env!("CARGO_PKG_VERSION").into());
    // On a full disk this can't be written; going back can still work.
    if let Err(e) = record.enter(Stage::GoingBack) {
        eprintln!("{e:#}");
    }
    match go_back(record) {
        Ok(()) => Err(failed(&why)),
        Err(e) => bail!("The app could not take over what runs on this Mac ({why}), nor put it back: {e:#}{}", where_the_copy_is()),
    }
}

/// Looks whether it can work, and keeps what is there. Nothing runs
/// differently yet.
fn begin() -> Result<Record> {
    let mut newer = Vec::new();
    for s in from_source() {
        // A program that macOS doesn't let run is found out now.
        let new = version_of(&program_of(&s)).map_err(|e| {
            eprintln!("{e:#}");
            failed(&format!("{} can't be opened here", called(&s)))
        })?;
        let old = installed_program(&s).and_then(|p| version_of(&p).ok()).unwrap_or_default();
        if new < old {
            return Err(failed(&format!("what runs for {} is newer than what the app has", called(&s))));
        }
        if new > old {
            newer.push(s);
        }
    }
    if let Some(free) = free_space(&config::data_dir()).filter(|f| *f < ROOM) {
        return Err(failed(&format!("the disk is nearly full ({} MB are free, it takes {})", free >> 20, ROOM >> 20)));
    }
    let down = not_running();
    if !down.is_empty() {
        did_not_start(&down);
        let names: Vec<&str> = down.iter().map(|s| called(s)).collect();
        let why = format!("not everything is running there ({})", names.join(", "));
        return Err(NotRunning(format!("{:#}", failed(&why))).into());
    }

    private(&kept())?;
    clear_copy();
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
    let mut record = Record { stage: Stage::Moving, at: 0, begun: now(), version: env!("CARGO_PKG_VERSION").into(), asked: false, made, newer };
    record.enter(Stage::Moving)?;
    Ok(record)
}

/// What `configure` makes for a network.
fn parts(bridge: &str) -> [PathBuf; 3] {
    [registered(bridge), config::data_dir().join("bridges").join(bridge), config::secrets_dir().join(format!("provisioning-{bridge}"))]
}

fn arrived(record: &mut Record) -> Result<()> {
    (record.made, record.newer, record.asked) = (Vec::new(), Vec::new(), false);
    record.enter(Stage::Moved)
}

fn failed(why: &str) -> anyhow::Error {
    anyhow!("The app could not take over what runs on this Mac: {why}. Everything goes on as before.")
}

/// What to say in the window; the reasons go to the log.
fn did_not_start(late: &[String]) -> String {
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

/// Goes back to the programs from before. If they don't run and somebody asked
/// for it, forward again: with the app everything ran.
fn go_back(mut record: Record) -> Result<()> {
    let trouble = match back(&record) {
        Ok(()) => {
            record.made.clear();
            record.enter(Stage::Back)?;
            let _ = fs::remove_dir_all(copy());
            return Ok(());
        }
        Err(e) if !record.asked => return Err(e),
        Err(e) => e,
    };
    eprintln!("going back failed, to the app again: {trouble:#}");
    (record.asked, record.newer) = (false, Vec::new());
    record.enter(Stage::Moving)?;
    // Also those that weren't there before the app, and have just been stopped.
    let forward = set_up(&used_bridges(), &|_| {}).and_then(|()| match not_running().as_slice() {
        [] => arrived(&mut record),
        late => bail!("{}", did_not_start(late)),
    });
    match forward {
        Ok(()) => bail!("Going back did not work: {trouble:#}. So everything runs from the app again, and nothing is lost."),
        Err(e) => bail!("Going back did not work: {trouble:#}. With the app: {e:#}{}", where_the_copy_is()),
    }
}

fn back(record: &Record) -> Result<()> {
    // A network that was used in the meantime keeps what it has.
    let unused = BRIDGES.into_iter().filter(|b| !config::data_dir().join("bridges").join(b).join("bridge.db").exists());
    for p in unused.flat_map(parts).filter(|p| record.made.contains(p)) {
        let _ = if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
    }
    let old: Vec<String> = every_service().into_iter().filter(|s| kept_plist(s).exists()).collect();
    // Whoever asked gets the app back instead, with the messages since then.
    let soon = !record.asked && !is_past(record.begun, COPY_USED);
    // Set aside, and then it was cut off.
    let half = |s: &str| data_of(s).iter().any(|p| copy().join(p).exists() && !config::data_dir().join(p).exists());
    // The old `inbox` reads the index of a newer one, which the window has open.
    let from_copy = |s: &&String| *s != INDEX && (soon && record.newer.contains(s) || half(s));
    let mut trouble = put_back();
    let mut late = not_steady(&old, Duration::from_secs(60));
    if !late.is_empty() {
        for s in late.iter().filter(from_copy) {
            eprintln!("{s} doesn't open its data any more; it gets the copy from before the app");
            if let Err(e) = unload(s).and_then(|()| use_copy(s)) {
                eprintln!("{e:#}");
            }
        }
        // Again for all: one may only have been slow to stop.
        trouble = put_back();
        late = not_steady(&old, Duration::from_secs(60));
    }
    if !late.is_empty() {
        trouble.insert(0, did_not_start(&late));
    }
    if trouble.is_empty() { Ok(()) } else { bail!("{}", trouble.join("; ")) }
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
        must(put_back_config(&s));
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
        return go_back(record);
    }
    go_back(record).map_err(|e| anyhow!("The app could not take over what runs on this Mac, nor put it back: {e:#}{}", where_the_copy_is()))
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
    go_back(record)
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
    fn there_is_room_on_a_disk() {
        assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
        assert_eq!(free_space(Path::new("/no such folder")), None);
    }
}
