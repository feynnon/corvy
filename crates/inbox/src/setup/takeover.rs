//! Corvy was installed with the scripts, and now there is the app: its
//! services move to the programs in the app, so that they are updated with it.
//! Chats, logins, settings and configs stay what and where they are.
//!
//! What this changes is kept in `before-app` in the data folder: the launchd
//! files of the services and the `inbox` built from source (the other programs
//! stay in `bin`). If something that ran before doesn't run afterwards,
//! everything is put back at once. `inbox setup --undo` puts it back later.

use super::*;
use std::collections::HashMap;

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

fn kept() -> PathBuf {
    config::data_dir().join("before-app")
}

/// The version of the app that failed at it, or ALWAYS after `undo`.
fn declined() -> PathBuf {
    kept().join("declined")
}
const ALWAYS: &str = "always";

/// Whether the app should not try by itself.
pub(super) fn is_declined() -> bool {
    fs::read_to_string(declined()).is_ok_and(|v| v == ALWAYS || v == env!("CARGO_PKG_VERSION"))
}

fn kept_plist(service: &str) -> PathBuf {
    kept().join(format!("{}.plist", config::label(service)))
}

fn program_of(service: &str) -> PathBuf {
    program(if service == INDEX { "inbox" } else { service })
}

/// The services that run from outside an app, although this app has their
/// programs. After a takeover that was cut off, these are the rest.
pub(super) fn from_source() -> Vec<String> {
    let outside = |s: &String| installed_program(s).is_some_and(|p| p.exists() && config::bundle_of(&p).is_none());
    services().into_iter().filter(|s| outside(s) && program_of(s).exists()).collect()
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

/// Moves the services to this app, with setup.lock held.
pub(super) fn take_over(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    let _nobody = nobody_connects()?;
    let moving = from_source();
    // A program that macOS doesn't let run is found out before anything stops.
    for s in &moving {
        let tried = Command::new(program_of(s)).arg("--version").stdin(Stdio::null()).output();
        if !tried.as_ref().is_ok_and(|t| t.status.success()) {
            return Err(failed(&format!("{} can't be opened here", called(s))));
        }
    }
    let all = services();
    let down = not_steady(&all, Duration::from_secs(20));
    let ran: Vec<String> = all.into_iter().filter(|s| !down.contains(s)).collect();
    // What a network has that the old installation didn't: it goes if this fails.
    let parts = |b| [registered(b), config::data_dir().join("bridges").join(b), config::secrets_dir().join(format!("provisioning-{b}"))];
    let new: Vec<PathBuf> = BRIDGES.into_iter().flat_map(parts).filter(|p| !p.exists()).collect();

    if moving.iter().any(|s| s == SERVER) {
        // From the beginning, not the rest of one that was cut off.
        let _ = fs::remove_dir_all(kept());
    }
    fs::create_dir_all(kept())?;
    let _ = fs::remove_file(declined());
    for s in services().iter().filter(|s| moving.contains(s) || !kept_plist(s).exists()) {
        fs::copy(plist_path(s), kept_plist(s))?;
    }

    let why = match set_up(start, say) {
        Ok(()) => match not_steady(&ran, Duration::from_secs(60)).as_slice() {
            [] => return Ok(()),
            late => did_not_start(late),
        },
        Err(e) => format!("{e:#}"),
    };
    eprintln!("taking over failed, putting everything back: {why}");
    for p in new {
        let _ = if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
    }
    let back = put_back().and_then(|()| match not_steady(&ran, Duration::from_secs(60)).as_slice() {
        [] => Ok(()),
        late => bail!("{}", did_not_start(late)),
    });
    write_file(&declined(), env!("CARGO_PKG_VERSION"), 0o644)?;
    match back {
        Ok(()) => Err(failed(&why)),
        Err(e) => bail!("The app could not take over what runs on this Mac ({why}), nor put it back: {e:#}"),
    }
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

/// Has launchd run everything as `before-app` says. What wasn't there then
/// stops; its data stays.
fn put_back() -> Result<()> {
    let (old, link) = (kept().join("inbox"), config::data_dir().join("bin/inbox"));
    if old.exists() {
        let _ = fs::remove_file(&link);
        fs::rename(old, link)?;
    }
    for s in every_service() {
        let now = fs::read_to_string(plist_path(&s)).ok();
        match fs::read_to_string(kept_plist(&s)).ok() {
            Some(text) if now.as_ref() == Some(&text) && loaded(&s)? => {}
            Some(text) => load(&s, &text)?,
            None if now.is_some() => {
                unload(&s)?;
                fs::remove_file(plist_path(&s))?;
            }
            None => {}
        }
        if s == SERVER {
            wait_for_server()?;
        }
    }
    Ok(())
}

/// The server first, the indexer last.
fn every_service() -> Vec<String> {
    let bridges = BRIDGES.iter().map(|b| bridge_service(b));
    std::iter::once(SERVER.into()).chain(bridges).chain([INDEX.into()]).collect()
}

/// Goes back to the installation from before the app, whose programs are still
/// there. The app doesn't take it over by itself again; `inbox setup` does.
pub fn undo() -> Result<()> {
    whole()?;
    let _alone = alone()?;
    let _nobody = nobody_connects()?;
    let old: Vec<String> = every_service().into_iter().filter(|s| kept_plist(s).exists()).collect();
    if old.first().is_none_or(|s| s != SERVER) || !kept().join("inbox").exists() {
        bail!("There is no installation from before the app to go back to; nothing was changed.");
    }
    for s in old.iter().filter(|s| *s != INDEX) {
        let program = first_argument(&fs::read_to_string(kept_plist(s))?).context("a launchd file without a program")?;
        if !program.exists() {
            bail!("{} is gone; nothing was changed. scripts/install.sh builds it again.", program.display());
        }
    }
    put_back()?;
    write_file(&declined(), ALWAYS, 0o644)?;
    match not_steady(&old, Duration::from_secs(60)).as_slice() {
        [] => Ok(()),
        late => bail!("{}", did_not_start(late)),
    }
}
