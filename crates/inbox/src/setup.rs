//! `inbox setup`: makes this Mac ready. Writes the configs (an existing one
//! stays as it is), makes the secrets, has launchd run the server, the
//! bridges and the indexer, and creates the owner account. The app's first
//! screen and `scripts/install.sh` both run this. Doing it again is safe.
//!
//! The programs come from the app (`Contents/Helpers`) or, built from source,
//! from `bin` in the data folder.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use crate::config::{self, Owner, BRIDGES};
use mac::{Command, Instant, Mode, Mutex, fs, thread, trash};
pub(crate) use takeover::free_space;
#[cfg(not(test))]
use this_mac as mac;
#[cfg(test)]
use every_move::mac;

#[cfg(test)]
pub(crate) mod every_move;
mod last_words;
mod status;
mod takeover;
mod this_mac;
mod update;
pub use takeover::{connecting, copy_from_before, undo, Connecting};

const SERVER: &str = "tuwunel";
const INDEX: &str = "index";
/// The app, for the list of background services in System Settings.
const APP_ID: &str = "org.local-inbox.inbox";

/// What the first screen shows while it works, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Settings,
    Server,
    Account,
    Index,
}

/// macOS did not start a service. Nearly always the user, or whoever manages
/// the Mac, has switched the app off under Login Items.
#[derive(Debug)]
pub struct NotAllowed;

impl std::fmt::Display for NotAllowed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(
            "macOS doesn't let Corvy work in the background. Turn Corvy on in \
             System Settings → General → Login Items & Extensions, then try again.",
        )
    }
}
impl std::error::Error for NotAllowed {}

// --- what is there -----------------------------------------------------------

/// Where an installation stands, for the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    /// Nothing set up yet.
    New,
    /// Opened from the disk image, from Downloads or from anywhere else that
    /// is no Applications folder: the services need a place that stays.
    MoveApp,
    /// A window without the programs, built from source.
    NoPrograms,
}

pub fn state() -> State {
    if Owner::load().is_ok() {
        return State::Ready;
    }
    match config::app_bundle() {
        Some(app) if !installed(&app) => State::MoveApp,
        Some(_) => State::New,
        None if program(SERVER).exists() => State::New,
        None => State::NoPrograms,
    }
}

/// Puts the app into the Applications folder and opens it there, for someone
/// who opened it right from the disk image. An older one goes to the Trash.
pub fn move_app() -> Result<()> {
    if state() != State::MoveApp {
        bail!("this app is where it should be");
    }
    let app = config::app_bundle().context("this isn't the finished app")?;
    let there = move_into(&app, Path::new("/Applications"))?;
    must_run("/usr/bin/open", &["-n".as_ref(), there.as_os_str()])
}

/// The old one goes only when the new one is all there: the disk may be full,
/// or this app may be the old one itself, run by macOS from a hidden place.
fn move_into(app: &Path, folder: &Path) -> Result<PathBuf> {
    let there = folder.join(app.file_name().context("no name")?);
    if there.exists() && !is_corvy(&there) {
        bail!("{} is another app. Give it another name or put it somewhere else, then try again.", there.display());
    }
    let half = |f: &fs::DirEntry| f.file_name().to_str()?.strip_prefix(".Corvy-")?.strip_suffix(".app")?.parse::<u32>().ok();
    for f in fs::read_dir(folder)?.flatten().filter(|f| half(f).is_some_and(|by| !is_running(by))) {
        // Whoever was copying it was cut off.
        let _ = fs::remove_dir_all(f.path());
    }
    let new = folder.join(format!(".Corvy-{}.app", std::process::id()));
    let copied = must_run("/usr/bin/ditto", &[app.as_os_str(), new.as_os_str()]).and_then(|()| {
        // macOS has checked this app and the user has agreed to open it. With the
        // mark of a download, the copy would run from a hidden place again.
        let _ = must_run("/usr/bin/xattr", &["-dr".as_ref(), "com.apple.quarantine".as_ref(), new.as_os_str()]);
        if there.exists() {
            trash(&there)?;
        }
        Ok(fs::rename(&new, &there)?)
    });
    if let Err(e) = copied {
        let _ = fs::remove_dir_all(&new);
        return Err(e.context("Could not copy the app to your Applications folder"));
    }
    Ok(there)
}

/// Some version of this app, and not another one that has the same name.
fn is_corvy(app: &Path) -> bool {
    let said = Command::new("/usr/bin/plutil").args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"]).arg(app.join("Contents/Info.plist")).output();
    said.is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == APP_ID)
}

fn is_running(process: u32) -> bool {
    must_run("/bin/ps", &["-p".as_ref(), process.to_string().as_ref()]).is_ok()
}

fn must_run(program: &str, args: &[&std::ffi::OsStr]) -> Result<()> {
    let o = Command::new(program).args(args).stdin(Stdio::null()).output()?;
    if !o.status.success() {
        bail!("{}", last_line(&o));
    }
    Ok(())
}

/// Only such an app starts services: they have to find it again tomorrow, and a
/// build that somebody tries out must not take over the ones that are at work.
fn installed(app: &Path) -> bool {
    stays(app, &config::home(), config::MOVABLE.iter().all(|v| config::moved(v).is_some()))
}

/// In /Applications, or in the user's own Applications folder. A test, whose
/// whole installation is `moved`, has one of its own: without the variables that
/// say so, an app left over there must not touch the real services.
fn stays(app: &Path, home: &Path, moved: bool) -> bool {
    let Some(folder) = app.parent() else { return false };
    let is = |f: &Path| f == folder || f.canonicalize().is_ok_and(|f| f == folder);
    is(Path::new("/Applications")) || is(&home.join("Applications")) || moved && folder.ends_with("Applications")
}

fn program(name: &str) -> PathBuf {
    config::programs_dir().join(name)
}

fn bridge_service(bridge: &str) -> String {
    format!("mautrix-{bridge}")
}

fn plist_path(service: &str) -> PathBuf {
    config::agents_dir().join(format!("{}.plist", config::label(service)))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The program an installed service runs.
fn installed_program(service: &str) -> Option<PathBuf> {
    first_argument(&fs::read_to_string(plist_path(service)).ok()?)
}

fn first_argument(plist: &str) -> Option<PathBuf> {
    let (_, args) = plist.split_once("<key>ProgramArguments</key>")?;
    let (first, _) = args.split_once("<string>")?.1.split_once("</string>")?;
    Some(first.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").into())
}

/// The bridges to show, and whether each one runs: those installed, and those
/// that come with the app this installation runs from.
pub fn ready_bridges() -> Vec<(&'static str, bool)> {
    let app = installed_program(SERVER).and_then(|p| config::bundle_of(&p));
    BRIDGES
        .iter()
        .filter_map(|b| {
            let service = bridge_service(b);
            if plist_path(&service).exists() {
                return Some((*b, true));
            }
            let comes_with_app = app.as_ref()?.join("Contents/Helpers").join(&service).exists();
            comes_with_app.then_some((*b, false))
        })
        .collect()
}

/// Stops anything that starts, stops or deletes something when it isn't clear
/// which installation is meant. Tests move one with the variables in MOVABLE:
/// with only some of them, or an empty one, it could be the real one after all.
fn whole() -> Result<()> {
    clear(&config::home(), &config::MOVABLE.map(config::var))
}

fn clear(home: &Path, moved: &[Option<std::ffi::OsString>; config::MOVABLE.len()]) -> Result<()> {
    if !full(home) {
        bail!("HOME is {home:?}; Corvy needs your home folder");
    }
    match moved.iter().flatten().count() {
        0 => return Ok(()),
        n if n != moved.len() => bail!("set all of {} or none", config::MOVABLE.join(", ")),
        _ => {}
    }
    for (name, value) in config::MOVABLE.iter().zip(moved.iter().flatten()) {
        let fine = if *name == "LOCAL_INBOX_LABELS" {
            value.to_str().is_some_and(|v| {
                v.contains('.') && !v.starts_with("com.apple") && v.split('.').all(|part| !part.is_empty())
                    && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
            })
        } else {
            full(Path::new(value))
        };
        if !fine {
            bail!("{name} can't be {value:?}");
        }
    }
    Ok(())
}

/// A path from the root to somewhere, without detours.
fn full(path: &Path) -> bool {
    use std::path::Component::{Normal, RootDir};
    let mut parts = path.components();
    parts.next() == Some(RootDir) && path.components().count() > 1 && parts.all(|c| matches!(c, Normal(_)))
}

// --- setting up ----------------------------------------------------------------

/// Sets everything up and starts it, with the bridges in `start`. The others
/// that come with the app start when they are first needed. If services built
/// from source run here, the app takes them over.
pub fn run(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    can_run()?;
    let _alone = loop {
        private_folders()?;
        // None if whoever it waited for has deleted them.
        if let Some(lock) = alone()? {
            break lock;
        }
    };
    run_alone(start, say)
}

/// Whether this is a whole Corvy in a place where it can stay.
fn can_run() -> Result<()> {
    whole()?;
    not_from_elsewhere()?;
    for p in [SERVER, "inbox"] {
        if !program(p).exists() {
            if programs_are_gone() {
                bail!(INCOMPLETE);
            }
            bail!("{p} is missing in {}", config::programs_dir().display());
        }
    }
    for p in [config::data_dir(), config::secrets_dir(), config::logs_dir()] {
        // They go into config files as they are.
        if p.to_string_lossy().contains(['"', '\'', '\\', '#', ':', '%', '?', '&', '\n']) {
            bail!("Corvy can't keep its data in a folder with this name: {}", p.display());
        }
    }
    Ok(())
}

/// With setup.lock held.
fn run_alone(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    if config::app_bundle().is_some() && (takeover::is_going_back() || takeover::is_due()) {
        // Its login may be lost, and without one no bridge answers.
        if Owner::load().is_err() && server_answers() {
            register_owner()?;
        }
        if takeover::is_going_back() {
            takeover::finish_going_back()?;
        }
        if takeover::is_due() {
            return takeover::take_over(start, say);
        }
    }
    // Also if the app is gone that was at it when it was cut off.
    takeover::put_data_back()?;
    let mut start = start.to_vec();
    if config::app_bundle().is_some() {
        // They ran here until the app was gone, or its services were taken away.
        start.extend(used_bridges());
    }
    set_up(&start, say)?;
    update::those_that_did_not_start()
}

const SERVER_CONFIG: &str = include_str!("../../../config/tuwunel.toml.in");

/// What an installation from before has different in its configs: the file, and
/// what puts that right. The rest of the file stays, some may be the user's.
fn renewal(service: &str) -> Option<(PathBuf, fn(&str) -> String)> {
    let data = config::data_dir();
    if service == SERVER {
        return Some((data.join("tuwunel/tuwunel.toml"), with_limit));
    }
    let bridge = BRIDGES.into_iter().find(|b| bridge_service(b) == service)?;
    let renewed: fn(&str) -> String = if bridge == "whatsapp" { without_requests } else { |conf| conf.into() };
    Some((data.join("bridges").join(bridge).join("config.yaml"), renewed))
}

/// True if the service has to start again to see it.
fn renew_config(service: &str) -> Result<bool> {
    let Some((file, renewed)) = renewal(service).filter(|(f, _)| f.exists()) else { return Ok(false) };
    let text = fs::read_to_string(&file)?;
    let new = renewed(&text);
    if new != text {
        rewrite(&file, &new)?;
    }
    Ok(new != text)
}

/// For WhatsApp's bridge: while it copies old chats, not to ask the phone for
/// each file that WhatsApp no longer has. Why: config/network-whatsapp.yaml.
fn without_requests(conf: &str) -> String {
    conf.replace(" auto_request_media: true\n", " auto_request_media: false\n")
}

/// Without a word in the config on how large a file may be, the server stops at
/// 24 MiB.
fn with_limit(conf: &str) -> String {
    const KEY: &str = "max_request_size";
    if conf.lines().any(|l| !l.trim_start().starts_with('#') && l.contains(KEY)) {
        return conf.into();
    }
    let line = SERVER_CONFIG.lines().find(|l| l.starts_with(KEY)).unwrap_or_default();
    let mut lines: Vec<&str> = conf.lines().collect();
    match lines.iter().position(|l| l.trim() == "[global.http]") {
        Some(n) => lines.insert(n + 1, line),
        None => lines.extend(["", "[global.http]", line]),
    }
    lines.join("\n") + "\n"
}

fn not_from_elsewhere() -> Result<()> {
    match config::app_bundle() {
        Some(app) if !installed(&app) => {
            bail!("Move Corvy to your Applications folder first; it is open from {}.", app.display())
        }
        _ => Ok(()),
    }
}

/// One at a time. After an update the indexer has each bridge start once more, which
/// takes 15 seconds, or four minutes if it runs then but doesn't answer (status.rs):
/// whoever wants something meanwhile waits for it. None if nothing is there, or not any
/// more.
fn alone() -> Result<Option<fs::File>> {
    alone_within(&config::data_dir(), 300)
}

/// For what has time and comes back.
fn alone_now() -> Option<fs::File> {
    alone_within(&config::data_dir(), 0).ok().flatten()
}

fn alone_within(data: &Path, seconds: u64) -> Result<Option<fs::File>> {
    let at = data.join("setup.lock");
    while data.exists() {
        let lock = match fs::File::create(&at) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            file => file?,
        };
        let is_mine = || lock.try_lock().is_ok();
        if !is_mine() && (seconds == 0 || wait(seconds, is_mine).is_err()) {
            bail!("Corvy is being set up already");
        }
        // Who had it may have moved it to the Trash, with everything else. Then it keeps
        // nobody out any more.
        if at.metadata().is_ok_and(|there| lock.metadata().is_ok_and(|mine| mine.ino() == there.ino())) {
            takeover::no_way_back();
            return Ok(Some(lock));
        }
    }
    Ok(None)
}

/// Does something with an installation, unless somebody has deleted it in the
/// meantime: that must not bring it back, empty.
fn if_there(work: impl Fn() -> Result<()>) -> Result<()> {
    let Some(_alone) = alone()? else { return Ok(()) };
    if state() != State::Ready {
        return Ok(());
    }
    private_folders()?;
    work()
}

const INCOMPLETE: &str = "This copy of Corvy isn't complete: its server and its bridges are missing. \
    What runs goes on until the next restart of the Mac. Install the whole app again.";

/// The services run from an app that has no programs any more: a window that was
/// built alone took its place.
fn programs_are_gone() -> bool {
    let gone = |p: PathBuf| !p.exists() && p.parent().is_some_and(|d| d.ends_with("Contents/Helpers"));
    services().iter().any(|s| installed_program(s).is_some_and(gone))
}

fn set_up(start: &[&str], say: &dyn Fn(Step)) -> Result<()> {
    say(Step::Settings);
    let data = config::data_dir();
    for d in ["bin", "tuwunel/db", "appservices"] {
        fs::create_dir_all(data.join(d))?;
    }

    let conf = data.join("tuwunel/tuwunel.toml");
    if !conf.exists() {
        pick_ports()?;
        write_file(&conf, &fill(SERVER_CONFIG, &[])?, 0o644)?;
    }
    let mut news = renew_config(SERVER)?;
    secret("registration-token", 40)?;
    let puppets = data.join("appservices/doublepuppet.yaml");
    if !puppets.exists() {
        write_file(&puppets, &fill(include_str!("../../../config/doublepuppet.yaml.in"), &[])?, 0o600)?;
    }
    // The server reads the bridges' registrations when it starts, so all the
    // app has are made now, not only the ones to start.
    let with_app = config::app_bundle().is_some();
    for b in BRIDGES {
        if start.contains(&b) || with_app && program(&bridge_service(b)).exists() {
            news |= configure(b).with_context(|| format!("could not prepare {b}"))?;
        }
    }

    say(Step::Server);
    let started = service(SERVER, &["-c", &conf.to_string_lossy()], &data)?;
    if news && !started {
        restart(SERVER)?;
    }
    wait_for_server()?;

    say(Step::Account);
    if Owner::load().is_err() {
        register_owner()?;
    }

    // One that can't be started doesn't keep the others from it.
    let mut all = Ok(());
    for b in BRIDGES {
        let runs = plist_path(&bridge_service(b)).exists();
        // One that runs already moves to these programs, if it is among them.
        if start.contains(&b) || runs && program(&bridge_service(b)).exists() {
            all = all.and(run_bridge(b));
        }
    }
    say(Step::Index);
    all = all.and(service(INDEX, &["index"], &data).map(drop));
    if !with_app {
        status::look_at_all();
    }
    all?;
    // Without the link the next start begins anew, so only if all went well. If the app has
    // gone to the Trash meanwhile, it would lead to itself.
    if config::app_bundle().is_some() {
        link_program()?;
    }
    Ok(())
}

/// For the app at every start. Finishes what was cut off (takeover.rs). Puts
/// services back that are gone or belong to an app that is no longer there,
/// because Corvy was moved, or deleted and installed again. And takes over an
/// installation that was built from source. `moving` is called when services
/// begin to move for that.
pub fn resume(moving: &dyn Fn()) -> Result<()> {
    if state() != State::Ready {
        return Ok(());
    }
    let Some(app) = config::app_bundle() else {
        if programs_are_gone() {
            bail!(INCOMPLETE);
        }
        return Ok(());
    };
    let works = |s: &str| installed_program(s).is_some_and(|p| p.exists());
    if !installed(&app) {
        if works(SERVER) {
            return Ok(());
        }
        bail!("Nothing new arrives here: Corvy works in the background only from your Applications folder. Move it there and open it again.");
    }
    takeover::clear_old_copy();
    if takeover::is_going_back() || takeover::is_due() {
        // Nor is anything repaired by moving it to the app after all.
        if takeover::is_declined() {
            return Ok(());
        }
        can_run()?;
        return patiently(|| {
            if_there(|| {
                // While it waited, all this may have been done, or undone.
                if takeover::is_going_back() {
                    moving();
                    return takeover::finish_going_back();
                }
                if !takeover::is_due() || takeover::is_declined() {
                    return Ok(());
                }
                takeover::take_over(&[], &|_| moving())
            })
        });
    }
    // Also back from an app that somebody only tried out.
    let elsewhere = |s: &str| {
        let app = installed_program(s).and_then(|p| config::bundle_of(&p));
        app.is_some_and(|a| !installed(&a))
    };
    // The link is made last: without it, setting up was cut off.
    let whole = works(SERVER) && works(INDEX) && config::data_dir().join("bin/inbox").exists();
    if whole && services().iter().all(|s| works(s) && !elsewhere(s)) {
        return update::went_well();
    }
    can_run()?;
    if_there(|| run_alone(&[], &|_| {}))?;
    // It may be another version than the one that ran here.
    update::went_well()
}

/// Those of the app's bridges that have run here: they have a database.
fn used_bridges() -> Vec<&'static str> {
    let ran = |b: &&str| config::data_dir().join("bridges").join(b).join("bridge.db").exists();
    BRIDGES.into_iter().filter(|b| ran(b) && program(&bridge_service(b)).exists()).collect()
}

/// Waits until nobody is connecting an account, and a while for services that
/// are only just starting.
fn patiently(work: impl Fn() -> Result<()>) -> Result<()> {
    let (mut tries, mut waited) = (0, 0);
    loop {
        match work() {
            // After half an hour the window says so: perhaps it was forgotten.
            Err(e) if e.is::<Connecting>() && waited < 360 => {
                waited += 1;
                thread::sleep(Duration::from_secs(5));
            }
            Err(e) if e.is::<takeover::NotRunning>() && tries < 5 => {
                tries += 1;
                thread::sleep(Duration::from_secs(60));
            }
            done => return done,
        }
    }
}

/// Starts a bridge that comes with the app but has not been needed so far.
pub fn start_bridge(bridge: &str) -> Result<()> {
    whole()?;
    if plist_path(&bridge_service(bridge)).exists() {
        return Ok(());
    }
    let news = in_turn(|| {
        // From the same place as the server, not from another copy of the app.
        if !ready_bridges().contains(&(bridge, false)) || installed_program(SERVER).and_then(|p| p.parent().map(PathBuf::from)) != Some(config::programs_dir()) {
            bail!("{bridge} is not installed");
        }
        let news = configure(bridge)?;
        if news {
            restart(SERVER)?;
        }
        Ok(news)
    })?;
    if news {
        wait_for_server()?;
    }
    in_turn(|| run_bridge(bridge))?;
    let port = config::bridge_port(bridge).context("no port")?;
    let secret = config::provisioning_secret(bridge).context("no secret")?;
    let owner = Owner::load()?.user_id;
    wait(60, || mac::bridge_whoami(port, &secret, &owner).is_ok())
        .with_context(|| format!("{bridge} did not start; see {}", log_path(&bridge_service(bridge)).display()))
}

/// Waits for whoever sets Corvy up or takes it off this Mac at this moment: that stops what
/// it finds, and nothing may start behind its back.
fn in_turn<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    let lock = fs::File::create(config::data_dir().join("setup.lock")).and_then(|lock| lock.lock().map(|()| lock));
    if state() != State::Ready {
        bail!("Corvy was deleted from this Mac. Open the app to set it up again.");
    }
    let _lock = lock?;
    work()
}

fn run_bridge(bridge: &str) -> Result<()> {
    let dir = config::data_dir().join("bridges").join(bridge);
    let file = |f: &str| dir.join(f).to_string_lossy().into_owned();
    let name = bridge_service(bridge);
    let news = renew_config(&name)? | status::ask(bridge)?;
    let started = service(&name, &["-c", &file("config.yaml"), "-r", &file("registration.yaml")], &dir)?;
    if news && !started {
        restart(&name)?;
    }
    Ok(())
}

/// Messages to copy into a chat when the bridge first creates it. Standard
/// Matrix servers can't insert older history later, so this is the only chance.
fn backfill(bridge: &str) -> &'static str {
    if bridge == "whatsapp" { "5000" } else { "500" }
}

/// Writes a bridge's config and registers it with the server. True if the
/// server has to be told.
fn configure(bridge: &str) -> Result<bool> {
    let dir = config::data_dir().join("bridges").join(bridge);
    let (conf, registration) = (dir.join("config.yaml"), dir.join("registration.yaml"));
    fs::create_dir_all(&dir)?;
    let new = !conf.exists();
    if new {
        let network = match bridge {
            "linkedin" => include_str!("../../../config/network-linkedin.yaml"),
            "whatsapp" => include_str!("../../../config/network-whatsapp.yaml"),
            "signal" => include_str!("../../../config/network-signal.yaml"),
            "telegram" => include_str!("../../../config/network-telegram.yaml"),
            "facebook" => include_str!("../../../config/network-facebook.yaml"),
            "instagram" => include_str!("../../../config/network-instagram.yaml"),
            "slack" => include_str!("../../../config/network-slack.yaml"),
            _ => bail!("unknown bridge {bridge:?}"),
        };
        let mut vars = vec![
            ("PORT", config::bridge_port(bridge).context("no port")?.to_string()),
            ("NAME", bridge.to_string()),
            ("BACKFILL", backfill(bridge).to_string()),
            ("PROVISIONING_SECRET", secret(&format!("provisioning-{bridge}"), 40)?),
        ];
        if bridge == "telegram" {
            for (var, file) in [("TELEGRAM_API_ID", "telegram-api-id"), ("TELEGRAM_API_HASH", "telegram-api-hash")] {
                let key = fs::read_to_string(config::secrets_dir().join(file)).unwrap_or_default();
                if key.trim().is_empty() {
                    bail!(
                        "Telegram needs your own API key: create one at https://my.telegram.org/apps, then put it \
                         in telegram-api-id and telegram-api-hash (mode 600) in {}.",
                        config::secrets_dir().display()
                    );
                }
                vars.push((var, key.trim().to_string()));
            }
        }
        let text = format!("{network}{}", include_str!("../../../config/bridge-common.yaml.in"));
        write_file(&conf, &fill(&text, &vars)?, 0o600)?;
    }
    if new || !registration.exists() {
        let made = Command::new(program(&bridge_service(bridge)))
            .args(["-g", "-c"])
            .arg(&conf)
            .arg("-r")
            .arg(&registration)
            .current_dir(&dir)
            .stdin(Stdio::null())
            .output()?;
        if !made.status.success() || !registration.exists() {
            if new {
                // Next time it starts over.
                let _ = fs::remove_file(&conf);
            }
            bail!("no registration: {}", last_line(&made));
        }
    }
    let text = fs::read_to_string(&registration)?;
    if fs::read_to_string(registered(bridge)).is_ok_and(|t| t == text) {
        return Ok(false);
    }
    write_file(&registered(bridge), &text, 0o600)?;
    Ok(true)
}

/// Where the server reads who the bridge is.
fn registered(bridge: &str) -> PathBuf {
    config::data_dir().join("appservices").join(format!("{bridge}.yaml"))
}

const PASSWORD: &str = "owner-password";

/// Creates @owner:inbox.localhost with the registration token, or logs in to
/// it, and keeps the login in owner.json.
fn register_owner() -> Result<()> {
    let hs = server_url();
    let post = |to: &str, body: Value| mac::post(&format!("{hs}/_matrix/client/v3/{to}"), body);
    let (_, first) = post("register", json!({ "username": "owner", "password": "x" }))?;
    let is_there = first["errcode"] == "M_USER_IN_USE";
    // A new password would be of no use to an account that is there.
    let password = if is_there { kept_secret(PASSWORD)? } else { Some(secret(PASSWORD, 40)?) };
    let (ok, reply) = match password {
        // Its login in owner.json was lost.
        Some(password) if is_there => post("login", json!({
            "type": "m.login.password",
            "identifier": { "type": "m.id.user", "user": "owner" },
            "password": password,
            "initial_device_display_name": "Corvy",
        }))?,
        Some(password) => post("register", json!({
            "username": "owner",
            "password": password,
            "initial_device_display_name": "Corvy",
            "auth": {
                "type": "m.login.registration_token",
                "token": secret("registration-token", 40)?,
                "session": first["session"],
            },
        }))?,
        None => (false, json!({ "errcode": "M_FORBIDDEN" })),
    };
    if is_there && reply["errcode"] == "M_FORBIDDEN" {
        let file = config::secrets_dir().join(PASSWORD);
        bail!("Corvy can't get at your chats on this Mac, because their password is missing or wrong. Nothing is lost: put {} back from a backup, then try again.", file.display());
    }
    if !ok || !reply["access_token"].is_string() {
        bail!("could not create the local account: {} {}", reply["errcode"], reply["error"]);
    }
    let owner = json!({
        "homeserver": hs,
        "user_id": reply["user_id"],
        "access_token": reply["access_token"],
        "device_id": reply["device_id"],
    });
    write_file(&config::secrets_dir().join("owner.json"), &serde_json::to_string_pretty(&owner)?, 0o600)
}

/// `inbox` under an address that stays the same, for agents and scripts.
fn link_program() -> Result<()> {
    let link = config::data_dir().join("bin/inbox");
    let target = program("inbox");
    if fs::read_link(&link).is_ok_and(|t| t == target) {
        return Ok(());
    }
    if link.symlink_metadata().is_ok_and(|m| !m.is_symlink()) {
        // The one built from source, for `undo`.
        let kept = config::data_dir().join("before-app");
        fs::create_dir_all(&kept)?;
        fs::rename(&link, kept.join("inbox")).with_context(|| format!("{} can't be moved to {}", link.display(), kept.display()))?;
    }
    let _ = fs::remove_file(&link);
    fs::symlink(target, &link).with_context(|| format!("{} can't be written", link.display()))
}

fn server_url() -> String {
    format!("http://127.0.0.1:{}", config::server_port())
}

fn server_answers() -> bool {
    let answers = mac::answers(&format!("{}/_matrix/client/versions", server_url()));
    if answers {
        takeover::no_way_back();
    }
    answers
}

/// The server hasn't answered, not even once in all that time.
#[derive(Debug)]
struct NoAnswer {
    /// It runs and doesn't keep ending: it may only be slow.
    lives: bool,
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the local server did not start; see {}", log_path(SERVER).display())
    }
}

/// How a service's process does while it is waited for.
struct Watched {
    process: Option<String>,
    since: Instant,
    ends: u32,
}

impl Watched {
    fn sees(&mut self, process: Option<String>, now: Instant) {
        if self.process != process {
            self.ends += u32::from(self.process.is_some());
            (self.process, self.since) = (process, now);
        }
    }

    /// One that can't start ends every ten seconds, as fast as launchd starts it.
    /// Once says nothing: somebody may have ended it, or the Mac had too much to do.
    /// Nor does it if one comes late.
    fn lives(&self, now: Instant) -> bool {
        let secs = (now - self.since).as_secs();
        match self.process {
            Some(_) => self.ends < 2 || secs > 60,
            None => self.ends < 2 && secs < 30,
        }
    }
}

/// macOS checks a new program of this size before it runs the first time. And one that
/// doesn't end may have much to do: a new version may write all of a large store anew.
fn wait_for_server() -> Result<()> {
    wait_for_server_with(|lives| if lives { 600 } else { 120 })
}

/// `patience`: how many seconds for one that lives, and for one that keeps ending.
fn wait_for_server_with(patience: impl Fn(bool) -> u64) -> Result<()> {
    let start = Instant::now();
    let mut server = Watched { process: None, since: start, ends: 0 };
    while !server_answers() {
        server.sees(takeover::process(SERVER), Instant::now());
        let lives = server.lives(Instant::now());
        let patience = patience(lives);
        if start.elapsed() > Duration::from_secs(patience) {
            return Err(anyhow!("no answer after {patience} seconds").context(NoAnswer { lives }));
        }
        thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

fn wait(seconds: u64, done: impl Fn() -> bool) -> Result<()> {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > Duration::from_secs(seconds) {
            bail!("no answer after {seconds} seconds");
        }
        thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

/// The usual ports, or the next eight that are free.
fn pick_ports() -> Result<()> {
    let base = (0..20)
        .map(|n| config::USUAL_PORT + n * 20)
        .find(|base| !(*base..=base + BRIDGES.len() as u16).any(mac::is_taken))
        .context("other programs use all the ports Corvy could use")?;
    if base != config::USUAL_PORT {
        write_file(&config::data_dir().join("port"), &base.to_string(), 0o644)?;
    }
    Ok(())
}

// --- files ------------------------------------------------------------------------

/// Chats, secrets and logs (names and numbers stand in them) are for this
/// user only. The indexer sees to it at each start, for older installations.
pub fn private_folders() -> Result<()> {
    for dir in [config::data_dir(), config::secrets_dir(), config::logs_dir()] {
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Whole or not at all, also if the power goes, and never readable for others
/// in between.
fn write_file(path: &Path, text: &str, mode: u32) -> Result<()> {
    let tmp = write_beside(path, text, mode)?;
    // It may have keys in it: it doesn't stay.
    fs::rename(&tmp, path).inspect_err(|_| drop(fs::remove_file(&tmp))).with_context(|| format!("{} can't be written", path.display()))
}

/// The same for a file that is there: who may read it stays as it is.
fn rewrite(path: &Path, text: &str) -> Result<()> {
    write_file(path, text, path.metadata()?.permissions().mode() & 0o777)
}

/// Everything of `write_file` that can fail on a full disk.
fn write_beside(path: &Path, text: &str, mode: u32) -> Result<PathBuf> {
    let tmp = path.with_file_name(format!("{}.new", path.file_name().unwrap_or_default().to_string_lossy()));
    let _ = fs::remove_file(&tmp);
    let write = || -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("{} can't be written", path.display()));
    }
    Ok(tmp)
}

/// A secret, if it is there. One that can't be read is still needed.
fn kept_secret(name: &str) -> Result<Option<String>> {
    let path = config::secrets_dir().join(name);
    match fs::read_to_string(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("{} can't be read", path.display())),
        text => Ok(text.ok().filter(|s| !s.is_empty())),
    }
}

/// A secret of `len` random hex digits, made if it is missing.
fn secret(name: &str, len: usize) -> Result<String> {
    if let Some(s) = kept_secret(name)? {
        return Ok(s);
    }
    let mut bytes = vec![0u8; len.div_ceil(2)];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let mut s: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    s.truncate(len);
    write_file(&config::secrets_dir().join(name), &s, 0o600)?;
    Ok(s)
}

/// A template with its @VARS@ filled in.
fn fill(template: &str, vars: &[(&str, String)]) -> Result<String> {
    let mut text = template.to_string();
    let everywhere = [
        ("DATA", config::data_dir().to_string_lossy().into_owned()),
        ("SECRETS", config::secrets_dir().to_string_lossy().into_owned()),
        ("LOGS", config::logs_dir().to_string_lossy().into_owned()),
        ("SERVER_PORT", config::server_port().to_string()),
        ("DOUBLEPUPPET_TOKEN", secret("doublepuppet-as-token", 40)?),
        ("DOUBLEPUPPET_HS_TOKEN", secret("doublepuppet-hs-token", 40)?),
        ("DOUBLEPUPPET_LOCALPART", secret("doublepuppet-localpart", 12)?),
    ];
    for (name, value) in everywhere.iter().chain(vars) {
        text = text.replace(&format!("@{name}@"), value);
    }
    Ok(text)
}

// --- launchd --------------------------------------------------------------------------

fn log_path(service: &str) -> PathBuf {
    config::logs_dir().join(format!("{service}.out.log"))
}

/// The launchd job of a service. Not in launchd's Background class: on a busy
/// Mac that let the bridges wait 10 s for the processor.
fn job(service: &str, program: &Path, args: &[&str], dir: &Path) -> String {
    let path = |p: &Path| escape(&p.to_string_lossy());
    let words: String = std::iter::once(path(program))
        .chain(args.iter().map(|a| escape(a)))
        .map(|a| format!("    <string>{a}</string>\n"))
        .collect();
    let moved: String = config::MOVABLE
        .iter()
        .filter_map(|v| Some(format!("    <key>{v}</key><string>{}</string>\n", escape(&config::var(v)?.into_string().ok()?))))
        .collect();
    let mut more = String::new();
    if !moved.is_empty() {
        more += &format!("  <key>EnvironmentVariables</key>\n  <dict>\n{moved}  </dict>\n");
    }
    if config::bundle_of(program).is_some() {
        more += &format!("  <key>AssociatedBundleIdentifiers</key><string>{APP_ID}</string>\n");
    }
    let (label, log) = (config::label(service), path(&log_path(service)));
    let dir = path(dir);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{label}</string>
  <key>ProgramArguments</key>
  <array>
{words}  </array>
{more}  <key>WorkingDirectory</key><string>{dir}</string>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>10</integer>
  <key>ProcessType</key><string>Standard</string>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#
    )
}

fn launchctl(args: &[&str]) -> Result<Output> {
    Ok(Command::new("/bin/launchctl").args(args).stdin(Stdio::null()).output()?)
}

/// This user's session, as launchctl calls it.
fn session() -> Result<String> {
    Ok(format!("gui/{}", fs::metadata(config::home())?.uid()))
}

fn address(service: &str) -> Result<String> {
    Ok(format!("{}/{}", session()?, config::label(service)))
}

fn loaded(service: &str) -> Result<bool> {
    let said = launchctl(&["print", &address(service)?])?;
    match said.status.code() {
        Some(0) => Ok(true),
        // It doesn't have one of that name. Whatever else it says is about something else: that
        // there is no session, for instance.
        Some(113) => Ok(false),
        _ => bail!("launchctl doesn't say whether {service} runs: {}", last_line(&said)),
    }
}

/// Has launchd keep a program running. True if it was started (again), false
/// if it ran like this already.
fn service(name: &str, args: &[&str], dir: &Path) -> Result<bool> {
    let program = program(if name == INDEX { "inbox" } else { name });
    let text = job(name, &program, args, dir);
    if fs::read_to_string(plist_path(name)).is_ok_and(|t| t == text) && loaded(name)? {
        return Ok(false);
    }
    load(name, &text)?;
    Ok(true)
}

/// Held while a service is stopped that is to run again.
static BETWEEN: Mutex<()> = Mutex::new(());

/// For the window before it quits: waits until no service is stopped, and none
/// is from then on. The next start goes on from there.
pub fn stop_between() {
    std::mem::forget(BETWEEN.lock());
}

/// Has launchd run a service as this file says, instead of how it runs now.
fn load(name: &str, text: &str) -> Result<()> {
    takeover::room_for_copy(name)?;
    swap(name, text, || takeover::keep_copy(name))
}

/// The same, with something to do while it doesn't run.
fn swap(name: &str, text: &str, meanwhile: impl FnOnce() -> Result<()>) -> Result<()> {
    let file = plist_path(name);
    fs::create_dir_all(config::agents_dir())?;
    // Before anything stops: on a full disk the service goes on as it is. The
    // file changes only once it has stopped, so the two always belong together.
    let new = if fs::read_to_string(&file).is_ok_and(|t| t == text) { None } else { Some(write_beside(&file, text, 0o644)?) };
    let held = last_words::let_finish(&[name.into()]);
    let _between = BETWEEN.lock();
    let ended = unload(name);
    drop(held);
    let done = ended.and_then(|()| meanwhile()).and_then(|()| match &new {
        Some(new) => fs::rename(new, &file).with_context(|| format!("{} can't be written", file.display())),
        None => Ok(()),
    });
    if let (Err(_), Some(new)) = (&done, new) {
        let _ = fs::remove_file(new);
    }
    // Also if that failed: then it goes on as before.
    if done.is_ok() || file.exists() {
        done.and(bootstrap(name, &file))
    } else {
        done
    }
}

fn bootstrap(name: &str, file: &Path) -> Result<()> {
    let mut said = String::new();
    for _ in 0..5 {
        let r = launchctl(&["bootstrap", &session()?, &file.to_string_lossy()])?;
        if r.status.success() {
            return Ok(());
        }
        said = last_line(&r);
        thread::sleep(Duration::from_secs(1));
    }
    eprintln!("launchd did not take {}: {said}", config::label(name));
    Err(NotAllowed.into())
}

/// Stops a service and waits until it is gone: launchctl returns earlier, and
/// loading it again too soon fails with "Input/output error".
fn unload(name: &str) -> Result<()> {
    launchctl(&["bootout", &address(name)?])?;
    wait(60, || !loaded(name).unwrap_or(true)).with_context(|| format!("{name} doesn't stop"))
}

fn restart(name: &str) -> Result<()> {
    let _held = last_words::let_finish(&[name.into()]);
    let r = launchctl(&["kickstart", "-k", &address(name)?])?;
    if !r.status.success() {
        bail!("{name} did not start again: {}", last_line(&r));
    }
    Ok(())
}

fn last_line(o: &Output) -> String {
    let all = [o.stderr.as_slice(), o.stdout.as_slice()].concat();
    let text = String::from_utf8_lossy(&all).into_owned();
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no reason given").trim().chars().take(300).collect()
}

/// All services of this installation, the indexer last: when it calls
/// `remove_services`, stopping itself is the last thing it does.
fn services() -> Vec<String> {
    let all = BRIDGES.iter().map(|b| bridge_service(b)).chain([SERVER.into(), INDEX.into()]);
    all.filter(|s| plist_path(s).exists() || loaded(s).unwrap_or(false)).collect()
}

// --- the app is replaced, moved or deleted ---------------------------------------------

/// Stops the services and takes them out of launchd. Chats, index and logins
/// stay; `resume` brings the services back.
pub fn remove_services() -> Result<()> {
    whole()?;
    let _alone = alone()?;
    let _held = last_words::let_finish(&services());
    remove(|_| true)
}

/// Those whose program is one of `which`, with setup.lock held.
fn remove(which: impl Fn(&Path) -> bool) -> Result<()> {
    whole()?;
    let link = config::data_dir().join("bin/inbox");
    if fs::read_link(&link).is_ok_and(|to| which(&to)) {
        let _ = fs::remove_file(link);
    }
    for s in services() {
        if installed_program(&s).is_some_and(|p| !which(&p)) {
            continue;
        }
        let _ = fs::remove_file(plist_path(&s));
        launchctl(&["bootout", &address(&s)?])?;
    }
    Ok(())
}

/// Changes when the app is replaced by another version. None while its programs
/// aren't there.
fn stamp(app: &Path) -> Option<Vec<(String, u64, i64, u64)>> {
    let mut files: Vec<_> = fs::read_dir(app.join("Contents/Helpers"))
        .ok()?
        .filter_map(|f| {
            let f = f.ok()?;
            let m = f.metadata().ok()?;
            Some((f.file_name().to_string_lossy().into_owned(), m.ino(), m.mtime(), m.len()))
        })
        .collect();
    files.sort();
    (!files.is_empty()).then_some(files)
}

/// Not there any more. Only macOS saying so counts: it may also not let us look,
/// and an app without its programs is one all the same.
fn is_gone(app: &Path) -> bool {
    matches!(app.try_exists(), Ok(false))
}

/// The indexer looks after the app the services come from. After an update
/// (by the app itself, by Homebrew or by hand) it starts them again, so that
/// none keeps running an old version. When the app is gone for good, it stops
/// them; without this, a deleted Corvy would go on working in the background.
pub fn watch_app() {
    let Some(app) = config::app_bundle() else { return };
    std::thread::spawn(|| {
        update::look();
        status::tell_all();
    });
    watch(&app, Duration::from_secs(10), 12);
}

/// It closes its database, and launchd starts it again.
fn ask_to_end(service: &str) {
    if let Err(e) = address(service).and_then(|a| launchctl(&["kill", "SIGTERM", &a])) {
        eprintln!("{e:#}");
    }
}

fn watch(app: &Path, every: Duration, patience: u32) {
    let first = stamp(app);
    let (mut before, mut missing, mut waited) = (first.clone(), 0, 0);
    for round in 0u64.. {
        if round.is_multiple_of(360) {
            takeover::clear_old_copy();
        }
        thread::sleep(every);
        let now = stamp(app);
        // If it was on another disk, that may only be unplugged.
        let unplugged = app.components().nth(1).is_some_and(|c| c.as_os_str() == "Volumes");
        missing = if is_gone(app) && !unplugged { missing + 1 } else { 0 };
        if missing >= patience {
            // Perhaps the app is being set up in its new place at this moment.
            let Some(_alone) = alone_now() else { continue };
            eprintln!("{} is gone; stopping", app.display());
            if let Err(e) = remove(|program| program.starts_with(app)) {
                eprintln!("could not stop: {e:#}");
            }
            return;
        }
        // Complete once nothing has changed since the last look.
        if now.is_some() && now != first && now == before {
            // Not under somebody who is connecting an account. But a window that
            // was forgotten doesn't keep an old version running.
            waited += 1;
            let nobody = takeover::nobody_connects();
            if nobody.is_err() && waited < 360 {
                continue;
            }
            eprintln!("{} was updated; starting again", app.display());
            start_the_next_app();
            std::process::exit(0);
        }
        before = now;
    }
}

/// The bridges send what they have. Asked to end, each service closes its database; launchd
/// starts the new one. Until then no bridge gets anything new. The indexer itself ends after
/// that.
fn start_the_next_app() {
    let waits = takeover::keep_server_from_launchd();
    let others: Vec<String> = services().into_iter().filter(|s| s != INDEX && !(waits && s == SERVER)).collect();
    let _held = last_words::let_finish(&others);
    // What doesn't run has nothing to end.
    let before: Vec<_> = others.iter().filter(|s| takeover::may_run(s)).map(|s| (s, takeover::process(s))).collect();
    others.iter().for_each(|s| ask_to_end(s));
    let _ = wait(20, || before.iter().all(|(s, was)| takeover::process(s) != *was));
}

// --- taking everything away -------------------------------------------------------------

/// Takes Corvy off this Mac: logs the accounts out, so the phone no longer
/// lists this Mac, stops the services and moves the data to the Trash. Looks
/// first whether all three folders are Corvy's; if not, nothing happens. Gives
/// back the networks that could not be logged out.
pub fn uninstall() -> Result<Vec<&'static str>> {
    whole()?;
    let _alone = alone()?;
    // What setting up puts there first.
    let folders = [
        (config::data_dir(), "tuwunel"),
        (config::logs_dir(), "tuwunel.out.log"),
        (config::secrets_dir(), "registration-token"),
    ];
    for (dir, first) in &folders {
        ours(dir, first)?;
    }
    let _held = last_words::let_finish(&services());
    let mut still_in = Vec::new();
    if let Ok(owner) = Owner::load() {
        for (b, _) in ready_bridges().into_iter().filter(|(_, runs)| *runs) {
            if let (Some(port), Some(secret)) = (config::bridge_port(b), config::provisioning_secret(b))
                && let Err(e) = mac::bridge_logout(port, &secret, &owner.user_id)
            {
                eprintln!("{b} could not be logged out: {e:#}");
                still_in.push(crate::network_name(b));
            }
        }
    }
    let all = services();
    remove(|_| true)?;
    for s in all {
        wait(60, || !loaded(&s).unwrap_or(true))?;
    }
    for (dir, _) in &folders {
        if dir.exists() {
            trash(dir)?;
        }
    }
    mac::forget_cache();
    Ok(still_in)
}

/// Only a folder that is called what Corvy calls its folders, holds what Corvy
/// puts there and isn't a link to another place is deleted.
fn ours(dir: &Path, first: &str) -> Result<()> {
    let Ok(found) = dir.symlink_metadata() else {
        // Not there: nothing to delete. But a strange path is still a mistake.
        return if full(dir) { Ok(()) } else { Err(anyhow!("{dir:?} is no folder of Corvy's; nothing was deleted")) };
    };
    let named = full(dir) && dir.file_name().is_some_and(|n| n == "local-inbox");
    let filled = || dir.join(first).exists() || fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none());
    if !named || !found.is_dir() || !filled() {
        bail!("{} doesn't look like a folder of Corvy's; nothing was deleted. Delete it by hand if it is one.", dir.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, thread};

    /// A server that keeps ending is told from one that takes long, whatever launchd,
    /// macOS or somebody else does to it once.
    #[test]
    fn only_a_server_that_ends_again_and_again_is_given_up() {
        let start = Instant::now();
        // When it was seen as which process, and whether it lives after two minutes.
        let after = |seen: &[(u64, u64)]| {
            let at = |s| start + Duration::from_secs(s);
            let mut server = Watched { process: None, since: start, ends: 0 };
            for (when, pid) in seen {
                server.sees((*pid > 0).then(|| pid.to_string()), at(*when));
            }
            server.lives(at(121))
        };
        assert!(after(&[(1, 7)]), "it only takes long");
        assert!(after(&[(1, 7), (80, 0), (90, 8)]), "it ended once");
        assert!(after(&[(1, 7), (100, 8)]), "… and was there again at once");
        assert!(after(&[(1, 7), (118, 0)]), "launchd is about to start it again");
        assert!(after(&[(90, 7)]), "it came late");
        assert!(after(&[(1, 7), (5, 0), (15, 8), (20, 0), (30, 9)]), "it runs at last");
        assert!(!after(&[]), "it never came");
        assert!(!after(&[(1, 7), (60, 0)]), "it didn't come back");
        let ends: Vec<_> = (0..11).flat_map(|n| [(n * 11 + 1, n + 7), (n * 11 + 2, 0)]).collect();
        assert!(!after(&ends), "it ends again and again");
        assert!(!after(&ends[..ends.len() - 1]), "… also at a moment when it runs");
    }

    #[test]
    fn what_cant_be_written_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("config.yaml");
        fs::create_dir_all(conf.join("something")).unwrap();
        assert!(write_file(&conf, "key", 0o600).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn who_sets_up_waits_for_whoever_is_at_it() {
        let data = tempfile::tempdir().unwrap();
        let held = alone_within(data.path(), 0).unwrap();
        assert!(held.is_some());
        assert!(alone_within(data.path(), 0).is_err());
        assert!(alone_within(data.path(), 1).is_err(), "not for ever");
        thread::scope(|t| {
            let waits = t.spawn(|| alone_within(data.path(), 60));
            thread::sleep(Duration::from_millis(600));
            assert!(!waits.is_finished());
            drop(held);
            assert!(waits.join().unwrap().unwrap().is_some());
        });
    }

    /// Who waits while Corvy is deleted must not take the lock that lies in the Trash for
    /// one that keeps others out.
    #[test]
    fn who_waits_for_an_uninstall_has_nothing_afterwards() {
        let top = tempfile::tempdir().unwrap();
        let (data, trash) = (top.path().join("data"), top.path().join("trash"));
        for set_up_again in [false, true] {
            fs::create_dir(&data).unwrap();
            let uninstalls = alone_within(&data, 0).unwrap();
            let (waited, third) = thread::scope(|t| {
                let waits = t.spawn(|| alone_within(&data, 60).unwrap());
                thread::sleep(Duration::from_millis(600));
                fs::rename(&data, trash.with_extension(set_up_again.to_string())).unwrap();
                if set_up_again {
                    fs::create_dir(&data).unwrap();
                }
                drop(uninstalls);
                let waited = waits.join().unwrap();
                (waited, alone_within(&data, 0))
            });
            assert_eq!(waited.is_some(), set_up_again);
            assert_eq!(third.is_err(), set_up_again, "one at a time");
            drop(waited);
            let _ = fs::remove_dir_all(&data);
        }
    }

    #[test]
    fn a_job_is_a_plist_that_names_its_program() {
        let program = Path::new("/Users/a & b/<x>/tuwunel");
        let text = job("tuwunel", program, &["-c", "a b"], Path::new("/tmp"));
        let mut lint = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "ProgramArguments", "json", "-o", "-", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        lint.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        let args: Vec<String> = serde_json::from_slice(&lint.wait_with_output().unwrap().stdout).unwrap();
        assert_eq!(args, [program.to_str().unwrap(), "-c", "a b"]);
        assert!(!text.contains(APP_ID), "only services from the app belong to it");
    }

    #[test]
    fn the_config_of_the_server_gets_the_limit_once_and_keeps_the_rest() {
        let limit = "max_request_size = \"200 MiB\"";
        let before = "[global]\nserver_name = \"inbox.localhost\"\n\n[global.http.listen]\nport = 29300\n";
        assert_eq!(with_limit(before), format!("{before}\n[global.http]\n{limit}\n"));
        assert_eq!(with_limit("[global.http]\nmine = 1\n"), format!("[global.http]\n{limit}\nmine = 1\n"));
        assert_eq!(with_limit("# max_request_size = 1\n"), format!("# max_request_size = 1\n\n[global.http]\n{limit}\n"));
        for has_one in [SERVER_CONFIG, &with_limit(before), "[global.http]\nmax_request_size = \"1 GiB\"\n"] {
            assert_eq!(with_limit(has_one), has_one);
        }
    }

    #[test]
    fn the_phone_is_not_asked_for_old_files() {
        let conf = |ask| format!("network:\n    history_sync:\n        media_requests:\n            # auto_request_media: why\n            auto_request_media: {ask}\n            request_method: immediate\n");
        assert_eq!(without_requests(&conf(true)), conf(false));
        assert_eq!(without_requests(&conf(false)), conf(false));
        assert!(include_str!("../../../config/network-whatsapp.yaml").contains(" auto_request_media: false\n"));
    }

    #[test]
    fn only_folders_of_corvy_are_ever_deleted() {
        let top = std::env::temp_dir().canonicalize().unwrap().join(format!("corvy-delete-{}", std::process::id()));
        let make = |name: &str, holds: &str| {
            let dir = top.join(name);
            fs::create_dir_all(dir.join(holds)).unwrap();
            dir
        };
        let real = make("a/local-inbox", "tuwunel");
        assert!(ours(&real, "tuwunel").is_ok());
        assert!(ours(&make("empty/local-inbox", ""), "tuwunel").is_ok());
        assert!(ours(&top.join("not there/local-inbox"), "tuwunel").is_ok());

        let home = make("home", "tuwunel");
        let repo = make("code/local-inbox", "src");
        let link = make("b", "").join("local-inbox");
        std::os::unix::fs::symlink(&home, &link).unwrap();
        let file = make("c", "").join("local-inbox");
        fs::write(&file, "x").unwrap();
        let detour = real.join("../../home/../a/local-inbox");
        let strange = ["", "/", ".", "..", "local-inbox", "~/local-inbox", "/Users", "/Applications", " ", "//"];
        let all = [&home, &repo, &link, &file, &detour, &top].map(PathBuf::from);
        for dir in all.into_iter().chain(strange.map(PathBuf::from)).chain(std::env::home_dir()) {
            assert!(ours(&dir, "tuwunel").is_err(), "{dir:?}");
        }
        fs::remove_dir_all(top).unwrap();
    }

    #[test]
    fn half_an_installation_or_a_strange_one_is_none() {
        let home = Path::new("/Users/someone");
        let set = |values: [&str; 5]| values.map(|v| (v != "-").then(|| v.into()));
        let moved = ["/t/data", "/t/secrets", "/t/logs", "/t/agents", "org.local-inbox-test"];
        assert!(clear(home, &set(["-"; 5])).is_ok());
        assert!(clear(home, &set(moved)).is_ok());
        for bad_home in ["", "/", "Users/someone", "/Users/../someone"] {
            assert!(clear(Path::new(bad_home), &set(["-"; 5])).is_err(), "{bad_home:?}");
        }
        for i in 0..5 {
            for bad in ["-", "", " ", "/", "data", "./data", "~", "/t/../data", "com.apple", "com.apple.x", ".", "a..b"] {
                let mut some = moved;
                some[i] = bad;
                assert!(clear(home, &set(some)).is_err(), "{some:?}");
            }
        }
    }

    #[test]
    fn only_the_two_folders_for_apps_count_as_installed() {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("corvy-installed-{}", std::process::id()));
        let linked = home.join("other disk/Applications");
        fs::create_dir_all(&linked).unwrap();
        let app = |folder: &Path| folder.join("Corvy.app");
        assert!(stays(&app(Path::new("/Applications")), &home, false));
        assert!(stays(&app(&home.join("Applications")), &home, false));
        for folder in ["Downloads", "", "Backup/Applications", "other disk/Applications", "Applications/Tools"] {
            assert!(!stays(&app(&home.join(folder)), &home, false), "{folder}");
        }
        for folder in ["/Volumes/Old Mac/Applications", "/Volumes/Corvy", "/private/var/folders/xy/T/AppTranslocation/ABC/d"] {
            assert!(!stays(&app(Path::new(folder)), &home, false), "{folder}");
        }
        // The user's own may be a link to another disk.
        std::os::unix::fs::symlink(&linked, home.join("Applications")).unwrap();
        assert!(stays(&app(&linked), &home, false));
        // A test that has moved everything has a folder of its own.
        assert!(stays(&app(&home.join("Backup/Applications")), &home, true) && !stays(&app(&home.join("Downloads")), &home, true));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn an_app_without_its_programs_is_not_gone() {
        let app = std::env::temp_dir().join(format!("corvy-gone-{}.app", std::process::id()));
        assert!(is_gone(&app));
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        assert!(!is_gone(&app) && stamp(&app).is_none());
        fs::remove_dir_all(app).unwrap();
    }

    #[test]
    fn a_replaced_program_changes_the_stamp_and_a_missing_app_has_none() {
        let app = std::env::temp_dir().join(format!("corvy-stamp-{}.app", std::process::id()));
        let helpers = app.join("Contents/Helpers");
        assert_eq!(stamp(&app), None);
        fs::create_dir_all(&helpers).unwrap();
        assert_eq!(stamp(&app), None, "an empty app is one that is still being copied");
        fs::write(helpers.join("tuwunel"), "1").unwrap();
        let first = stamp(&app);
        assert!(first.is_some() && first == stamp(&app));
        fs::write(helpers.join("new"), "2").unwrap();
        fs::rename(helpers.join("new"), helpers.join("tuwunel")).unwrap();
        assert_ne!(first, stamp(&app));
        fs::remove_dir_all(app).unwrap();
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_app_that_cannot_be_copied_leaves_the_old_one() {
        let top = std::env::temp_dir().join(format!("corvy-move-{}", std::process::id()));
        let (app, folder) = (top.join("image/Corvy.app"), top.join("Applications"));
        fs::create_dir_all(app.join("Contents")).unwrap();
        let is = |app: &Path, id: &str| {
            let text = format!("<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>");
            fs::write(app.join("Contents/Info.plist"), text).unwrap();
        };
        is(&app, APP_ID);
        fs::write(app.join("version"), "new").unwrap();
        // One was cut off at this before; another one is at it right now.
        let left = |by: u32| folder.join(format!(".Corvy-{by}.app"));
        let (cut_off, at_work) = (left(99_999_999), left(std::os::unix::process::parent_id()));
        for half in [&cut_off, &at_work] {
            fs::create_dir_all(half.join("Contents")).unwrap();
        }
        let there = move_into(&app, &folder).unwrap();
        assert_eq!(fs::read_to_string(there.join("version")).unwrap(), "new");
        assert!(!cut_off.exists() && at_work.exists());
        fs::remove_dir_all(at_work).unwrap();

        fs::write(there.join("version"), "old").unwrap();
        fs::write(app.join("secret"), "x").unwrap();
        fs::set_permissions(app.join("secret"), fs::Permissions::from_mode(0o0)).unwrap();
        assert!(move_into(&app, &folder).is_err());
        assert_eq!(fs::read_to_string(there.join("version")).unwrap(), "old");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "nothing half is left");

        fs::remove_file(app.join("secret")).unwrap();
        is(&there, "com.example.corvy");
        assert!(move_into(&app, &folder).unwrap_err().to_string().contains("is another app"));
        assert_eq!(fs::read_to_string(there.join("version")).unwrap(), "old", "another app with this name stays");
        fs::remove_dir_all(top).unwrap();
    }
}
