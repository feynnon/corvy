//! The line with which a bridge says how far each message got (marks.rs), for an
//! installation from before it. Nobody sets anything up after an update, so the indexer
//! puts it into the configs of the bridges that run, and has each start once more.
//!
//! The config has keys in it: it changes by this line and nothing else, in one step, and
//! nothing of it is ever said. A bridge writes its config itself when it starts, so only
//! that of one that has been running for a while is touched, nobody else may set up or
//! connect an account meanwhile, and how far it is stands beside the config. Whatever cuts
//! it off, the next start goes on from there; one that doesn't run with the line gets the
//! old one back. Once a bridge has run with it, the line is the user's.

use super::*;
use serde::{Deserialize, Serialize};
use takeover::{PATIENCE, free_space, nobody_connects, not_steady, process, this_app};

const OFF: &str = " message_status_events: false\n";
const ON: &str = " message_status_events: true\n";
/// Free space a bridge should find when it starts again.
const ROOM: u64 = 200 << 20;

/// A config with the line.
pub(super) fn with_status(conf: &str) -> String {
    conf.replace(OFF, ON)
}

/// How far a bridge is, in `status-events.json` beside its config. Without one it has
/// yet to be looked at.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    /// Its config may have the line; the process that began without it.
    Asked(String),
    /// It ran with it. What the config says from now on is meant so.
    Runs,
    /// It didn't run with it, under this app. Another one may try again.
    Refused(String),
}

fn note(dir: &Path) -> PathBuf {
    dir.join("status-events.json")
}

impl Stage {
    fn of(dir: &Path) -> Option<Stage> {
        serde_json::from_str(&fs::read_to_string(note(dir)).ok()?).ok()
    }

    fn save(&self, dir: &Path) -> Result<()> {
        write_file(&note(dir), &serde_json::to_string(self)?, 0o600)
    }

    /// Nothing is left to do for this app.
    fn is_settled(&self, app: &str) -> bool {
        match self {
            Stage::Asked(_) => false,
            Stage::Runs => true,
            Stage::Refused(by) => by == app,
        }
    }
}

/// A bridge, in the tests a made-up one.
trait Bridge {
    /// The process it runs as.
    fn process(&self) -> Option<String>;
    /// Asks this process to end, and waits until it has. launchd starts the next one.
    fn end(&self, process: &str) -> bool;
    /// Whether it keeps running and answers.
    fn is_steady(&self, patience: Duration) -> bool;
}

struct Service(String);

impl Bridge for Service {
    fn process(&self) -> Option<String> {
        process(&self.0)
    }

    fn end(&self, before: &str) -> bool {
        let _held = last_words::let_finish(std::slice::from_ref(&self.0));
        ask_to_end(&self.0);
        wait(60, || self.process().is_none_or(|p| p != before)).is_ok()
    }

    fn is_steady(&self, patience: Duration) -> bool {
        not_steady(std::slice::from_ref(&self.0), patience).is_empty()
    }
}

fn change(conf: &Path, by: fn(&str) -> String) -> Result<bool> {
    let text = fs::read_to_string(conf).with_context(|| format!("{} can't be read", conf.display()))?;
    let new = by(&text);
    if new != text {
        rewrite(conf, &new)?;
    }
    Ok(new != text)
}

/// Puts the line into a config, unless it is settled. True if it wasn't there.
fn put(dir: &Path, app: &str, process: &str) -> Result<bool> {
    let conf = dir.join("config.yaml");
    if Stage::of(dir).is_some_and(|s| s.is_settled(app)) || !fs::read_to_string(&conf).is_ok_and(|t| with_status(&t) != t) {
        return Ok(false);
    }
    // First: nobody could tell afterwards that it still runs without it.
    Stage::Asked(process.into()).save(dir)?;
    change(&conf, with_status)
}

/// Has a bridge run with the line. True if that is settled, one way or the other; if not,
/// the next time goes on from what is there.
fn tell(bridge: &dyn Bridge, dir: &Path, app: &str) -> Result<bool> {
    let conf = dir.join("config.yaml");
    let has_it = || fs::read_to_string(&conf).map(|t| with_status(&t) == t).with_context(|| format!("{} can't be read", conf.display()));
    let without = match (Stage::of(dir), has_it()?) {
        (Some(stage), _) if stage.is_settled(app) => return Ok(true),
        // It was cut off here, or set up in the meantime.
        (Some(Stage::Asked(process)), true) => process,
        // From the start, or somebody has written it.
        (_, true) => return Stage::Runs.save(dir).map(|()| true),
        (_, false) => {
            // One that doesn't run now would look afterwards as if the line had broken it,
            // and one that is just starting would write the old line over it.
            if !bridge.is_steady(Duration::from_secs(10)) {
                return Ok(false);
            }
            let Some(process) = bridge.process() else { return Ok(false) };
            put(dir, app, &process)?;
            process
        }
    };
    if bridge.process().is_some_and(|p| p == without) && !bridge.end(&without) {
        return Ok(false);
    }
    if !bridge.is_steady(PATIENCE) {
        change(&conf, |c| c.replace(ON, OFF))?;
        if let Some(p) = bridge.process() {
            bridge.end(&p);
        }
        // Unless it was just starting and has written what it had read before.
        if !bridge.is_steady(PATIENCE) && has_it()? {
            return Ok(false);
        }
    }
    // Without it also if somebody else keeps writing the old one: not again and again.
    let stage = if has_it()? { Stage::Runs } else { Stage::Refused(app.into()) };
    stage.save(dir)?;
    if stage != Stage::Runs {
        eprintln!("{} goes on without message_status_events", dir.display());
    }
    Ok(true)
}

fn dir(bridge: &str) -> PathBuf {
    config::data_dir().join("bridges").join(bridge)
}

/// For setting up, which starts the bridge (again) itself, with setup.lock held. True if
/// it has to. Whether it runs is looked at afterwards, by the indexer or `look_at_all`.
pub(super) fn ask(bridge: &str) -> Result<bool> {
    put(&dir(bridge), &this_app(), &process(&bridge_service(bridge)).unwrap_or_default())
}

/// The config in this folder goes back to how it was before the line.
pub(super) fn forget(dir: &Path) -> Result<()> {
    match fs::remove_file(note(dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("{} can't be deleted", note(dir).display())),
        _ => Ok(()),
    }
}

/// For setting up without an app, with setup.lock held: no indexer looks afterwards.
pub(super) fn look_at_all() {
    for bridge in BRIDGES.into_iter().filter(|b| plist_path(&bridge_service(b)).exists() && program(&bridge_service(b)).exists()) {
        if let Err(e) = tell(&Service(bridge_service(bridge)), &dir(bridge), &this_app()) {
            eprintln!("{bridge} doesn't say yet how far messages got: {e:#}");
        }
    }
}

/// For the indexer: all bridges, one after the other, so that never more than one is
/// away. Comes back to those for which it isn't the time.
pub(super) fn tell_all() {
    let app = this_app();
    let mut left = BRIDGES.to_vec();
    loop {
        let busy = tell_once(&mut left, &app);
        if left.is_empty() {
            return;
        }
        thread::sleep(Duration::from_secs(if busy { 10 } else { 3600 }));
    }
}

/// Those that are left are for later. True if somebody else was at it.
pub(super) fn tell_once(left: &mut Vec<&str>, app: &str) -> bool {
    let mut busy = false;
    left.retain(|bridge| {
        let (dir, service) = (dir(bridge), bridge_service(bridge));
        if Stage::of(&dir).is_some_and(|s| s.is_settled(app)) || !plist_path(&service).exists() {
            return false;
        }
        // Whoever waits to connect an account gets their turn.
        thread::sleep(Duration::from_secs(1));
        let (Some(_alone), Ok(_nobody)) = (alone_now(), nobody_connects()) else {
            busy = true;
            return true;
        };
        if takeover::is_moving() || takeover::is_going_back() || free_space(&dir).is_some_and(|free| free < ROOM) {
            return true;
        }
        !tell(&Service(service), &dir, app).unwrap_or_else(|e| {
            eprintln!("{bridge} doesn't say yet how far messages got: {e:#}");
            false
        })
    });
    busy
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};
    use std::process::Command;

    /// A bridge that reads its config at each start and writes it again, as the real ones
    /// do.
    struct MadeUp {
        folder: tempfile::TempDir,
        /// Whether the config had the line, for each start.
        starts: RefCell<Vec<bool>>,
        breaks_with_it: bool,
        hangs: Cell<bool>,
        /// The indexer ends at the nth question to it.
        cut: Cell<Option<usize>>,
    }

    impl MadeUp {
        fn new(conf: &str) -> MadeUp {
            let folder = tempfile::tempdir().unwrap();
            write_file(&folder.path().join("config.yaml"), conf, 0o600).unwrap();
            let made = MadeUp { folder, starts: RefCell::default(), breaks_with_it: false, hangs: Cell::new(false), cut: Cell::new(None) };
            made.start();
            made
        }

        fn start(&self) {
            self.starts.borrow_mut().push(self.conf().contains(ON));
            rewrite(&self.dir().join("config.yaml"), &self.conf()).unwrap();
        }

        fn dir(&self) -> &Path {
            self.folder.path()
        }

        fn conf(&self) -> String {
            fs::read_to_string(self.dir().join("config.yaml")).unwrap()
        }

        fn lives(&self) -> bool {
            !(self.breaks_with_it && self.starts.borrow().last() == Some(&true))
        }

        fn tell(&self, app: &str) -> Result<bool> {
            tell(self, self.dir(), app)
        }

        /// Ends the indexer here, if it is the time.
        fn step(&self) {
            let left = self.cut.get();
            self.cut.set(left.map(|n| n.wrapping_sub(1)));
            if left == Some(0) {
                panic_any("cut off");
            }
        }
    }

    impl Bridge for MadeUp {
        fn process(&self) -> Option<String> {
            self.step();
            self.lives().then(|| self.starts.borrow().len().to_string())
        }

        fn end(&self, before: &str) -> bool {
            self.step();
            assert_eq!(before, self.starts.borrow().len().to_string());
            if !self.hangs.get() {
                self.start();
            }
            self.step();
            !self.hangs.get()
        }

        fn is_steady(&self, _: Duration) -> bool {
            self.step();
            // launchd starts one that ended again and again.
            if !self.lives() {
                self.start();
            }
            self.lives()
        }
    }

    const KEY: &str = "made-up-key-5f2c";

    /// A config as an installation from before has it.
    fn from_before() -> String {
        let conf = concat!(include_str!("../../../../config/network-signal.yaml"), include_str!("../../../../config/bridge-common.yaml.in"));
        assert!(conf.contains(ON), "a new one has it from the start");
        conf.replace(ON, OFF).replace("@PROVISIONING_SECRET@", KEY)
    }

    /// Lines of the second that aren't in the first at the same place.
    fn changed(from: &str, to: &str) -> Vec<String> {
        assert_eq!(from.lines().count(), to.lines().count());
        from.lines().zip(to.lines()).filter(|(a, b)| a != b).map(|(_, b)| b.trim().into()).collect()
    }

    fn mode(file: &Path) -> u32 {
        file.metadata().unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_config_changes_by_this_line_and_stays_for_nobody_else() {
        let bridge = MadeUp::new(&from_before());
        assert!(bridge.conf().contains(KEY));
        assert!(bridge.tell("1").unwrap());
        assert_eq!(changed(&from_before(), &bridge.conf()), [ON.trim()]);
        assert_eq!(*bridge.starts.borrow(), [false, true], "it started once more, with it");

        let mut files: Vec<_> = fs::read_dir(bridge.dir()).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        assert_eq!(files, [bridge.dir().join("config.yaml"), note(bridge.dir())], "nothing is left over");
        assert!(files.iter().all(|f| mode(f) == 0o600));
        assert!(!fs::read_to_string(note(bridge.dir())).unwrap().contains(KEY));

        for app in ["1", "1", "2", "older", "2"] {
            assert!(bridge.tell(app).unwrap());
        }
        assert_eq!(bridge.starts.borrow().len(), 2, "never again, whatever app comes");
    }

    /// The config is another file with the same name or none: who reads it at any moment
    /// has all of the old one or all of the new.
    #[test]
    fn a_config_is_whole_at_every_moment() {
        let bridge = MadeUp::new(&from_before());
        let conf = bridge.dir().join("config.yaml");
        let done = std::sync::atomic::AtomicBool::new(false);
        let (off, on) = (from_before(), with_status(&from_before()));
        std::thread::scope(|t| {
            let reads = t.spawn(|| {
                let mut read = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let now = fs::read_to_string(&conf).unwrap();
                    assert!((now == off || now == on) && mode(&conf) == 0o600);
                    read += 1;
                }
                read
            });
            for _ in 0..50 {
                change(&conf, with_status).unwrap();
                change(&conf, |c| c.replace(ON, OFF)).unwrap();
            }
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            assert!(reads.join().unwrap() > 0);
        });
    }

    /// The indexer ends at any moment, and the next one goes on: with the line in the end,
    /// and one more start altogether.
    #[test]
    fn it_goes_on_from_wherever_it_was_cut_off() {
        let quiet = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |p| if p.payload().downcast_ref::<&str>() != Some(&"cut off") { quiet(p) }));
        let mut cuts = 0;
        for power_goes in [false, true] {
            for at in 0.. {
                let bridge = MadeUp::new(&from_before());
                bridge.cut.set(Some(at));
                if catch_unwind(AssertUnwindSafe(|| bridge.tell("1").unwrap())).is_ok() {
                    break;
                }
                cuts += 1;
                bridge.cut.set(None);
                let had = bridge.starts.borrow().len();
                if power_goes {
                    bridge.start();
                }
                let has_run_with_it = *bridge.starts.borrow().last().unwrap();
                assert!(bridge.tell("1").unwrap() && bridge.tell("1").unwrap());
                assert_eq!(Stage::of(bridge.dir()), Some(Stage::Runs));
                assert!(bridge.conf().contains(ON));
                let starts = bridge.starts.borrow();
                assert_eq!(starts.last(), Some(&true), "what runs has read it");
                assert_eq!(starts.len(), had + usize::from(power_goes) + usize::from(!has_run_with_it), "cut off at {at}");
            }
        }
        assert!(cuts >= 10, "{cuts}");

        // Between the two files.
        let bridge = MadeUp::new(&from_before());
        Stage::Asked("1".into()).save(bridge.dir()).unwrap();
        assert!(bridge.tell("1").unwrap());
        assert_eq!(*bridge.starts.borrow(), [false, true]);
    }

    #[test]
    fn a_bridge_that_does_not_run_with_it_goes_on_without() {
        let bridge = MadeUp { breaks_with_it: true, ..MadeUp::new(&from_before()) };
        assert!(bridge.tell("1").unwrap());
        assert!(bridge.lives());
        assert_eq!(bridge.conf(), from_before());
        assert_eq!(Stage::of(bridge.dir()), Some(Stage::Refused("1".into())));
        let starts = bridge.starts.borrow().len();
        assert!(bridge.tell("1").unwrap());
        assert_eq!(bridge.starts.borrow().len(), starts, "not again with this app");

        let bridge = MadeUp { breaks_with_it: false, ..bridge };
        assert!(bridge.tell("2").unwrap());
        assert_eq!((Stage::of(bridge.dir()), bridge.conf().contains(ON)), (Some(Stage::Runs), true), "the next one can");

        // Cut off in the middle of it, at any step.
        for at in 0.. {
            let bridge = MadeUp { breaks_with_it: true, ..MadeUp::new(&from_before()) };
            bridge.cut.set(Some(at));
            let whole = catch_unwind(AssertUnwindSafe(|| bridge.tell("1").unwrap())).is_ok();
            bridge.cut.set(None);
            assert!(bridge.tell("1").unwrap());
            assert!(bridge.lives() && bridge.conf() == from_before(), "cut off at {at}");
            if whole {
                break;
            }
        }
    }

    #[test]
    fn one_that_does_not_run_or_does_not_end_waits() {
        let bridge = MadeUp::new(&from_before());
        struct Down;
        impl Bridge for Down {
            fn process(&self) -> Option<String> {
                None
            }
            fn end(&self, _: &str) -> bool {
                unreachable!()
            }
            fn is_steady(&self, _: Duration) -> bool {
                false
            }
        }
        assert!(!tell(&Down, bridge.dir(), "1").unwrap());
        assert_eq!((bridge.conf(), Stage::of(bridge.dir())), (from_before(), None), "nothing has changed");

        let bridge = MadeUp::new(&from_before());
        bridge.hangs.set(true);
        assert!(!bridge.tell("1").unwrap());
        bridge.hangs.set(false);
        assert!(bridge.tell("1").unwrap());
        assert_eq!(*bridge.starts.borrow(), [false, true]);
    }

    #[test]
    fn what_somebody_wrote_by_hand_stays() {
        // Their own changes elsewhere, and keys in another order.
        let theirs = format!("# mine\n{}\n    extra: \"message_status_events: false\"\n", from_before());
        let bridge = MadeUp::new(&theirs);
        assert!(bridge.tell("1").unwrap());
        assert_eq!(changed(&theirs, &bridge.conf()), [ON.trim()]);
        // Off again: that is meant so, for this app and the next ones.
        fs::write(bridge.dir().join("config.yaml"), &theirs).unwrap();
        bridge.start();
        for app in ["1", "2"] {
            assert!(bridge.tell(app).unwrap());
        }
        assert_eq!((bridge.conf(), bridge.starts.borrow().len()), (theirs, 3));

        // Written in another way, or not there: nothing of it is touched, and nothing starts.
        for line in ["    message_status_events: no\n", "    message_status_events: false # mine\n", "    \"message_status_events\": false\n", "", ON] {
            let bridge = MadeUp::new(&from_before().replace(OFF.trim_start_matches(' '), line.trim_start()));
            let before = bridge.conf();
            assert!(bridge.tell("1").unwrap());
            assert_eq!((bridge.conf(), bridge.starts.borrow().len()), (before, 1), "{line:?}");
        }

        // Somebody's program writes the old line at each start: one try for each app.
        struct Rewritten(MadeUp);
        impl Bridge for Rewritten {
            fn process(&self) -> Option<String> {
                self.0.process()
            }
            fn end(&self, before: &str) -> bool {
                fs::write(self.0.dir().join("config.yaml"), from_before()).unwrap();
                self.0.end(before)
            }
            fn is_steady(&self, patience: Duration) -> bool {
                self.0.is_steady(patience)
            }
        }
        let bridge = Rewritten(MadeUp::new(&from_before()));
        for _ in 0..3 {
            assert!(tell(&bridge, bridge.0.dir(), "1").unwrap());
        }
        assert_eq!(bridge.0.starts.borrow().len(), 2);
    }

    /// Setting up at the same time starts the bridge itself; the indexer, which comes
    /// after it, only looks.
    #[test]
    fn what_setting_up_did_is_not_done_again() {
        let bridge = MadeUp::new(&from_before());
        assert!(put(bridge.dir(), "1", "1").unwrap());
        assert!(!put(bridge.dir(), "1", "1").unwrap());
        bridge.start();
        assert!(bridge.tell("1").unwrap());
        assert_eq!((Stage::of(bridge.dir()), bridge.starts.borrow().len()), (Some(Stage::Runs), 2));
        fs::write(bridge.dir().join("config.yaml"), from_before()).unwrap();
        assert!(!put(bridge.dir(), "2", "2").unwrap(), "nor by setting up, once it is the user's");

        // Cut off before it started the bridge again.
        let bridge = MadeUp::new(&from_before());
        put(bridge.dir(), "1", "1").unwrap();
        assert!(bridge.tell("1").unwrap());
        assert_eq!(*bridge.starts.borrow(), [false, true]);
    }

    /// On a disk that is really full: nothing changes, nothing starts again, and what is
    /// said about it has nothing of the config. With room it goes on.
    #[test]
    fn on_a_full_disk_everything_stays() {
        let top = tempfile::tempdir().unwrap();
        let (image, at) = (top.path().join("small.dmg"), top.path().join("small"));
        let hdiutil = |args: &[&str], last: &Path| {
            let done = Command::new("/usr/bin/hdiutil").args(args).arg(last).output().unwrap();
            assert!(done.status.success(), "{}", last_line(&done));
        };
        struct Gone<'a>(&'a Path);
        impl Drop for Gone<'_> {
            fn drop(&mut self) {
                let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(self.0).output();
            }
        }
        hdiutil(&["create", "-size", "4m", "-fs", "HFS+", "-volname", "made-up"], &image);
        hdiutil(&["attach", "-nobrowse", "-noautoopen", "-mountpoint", at.to_str().unwrap()], &image);
        let _gone = Gone(&at);

        let folder = tempfile::tempdir_in(&at).unwrap();
        let bridge = MadeUp { folder, ..MadeUp::new(&from_before()) };
        let conf = bridge.dir().join("config.yaml");
        write_file(&conf, &from_before(), 0o600).unwrap();
        let mut fill = fs::File::create(at.join("fill")).unwrap();
        for size in [1 << 16, 512, 1] {
            while fill.write_all(&vec![1; size]).and_then(|()| fill.sync_all()).is_ok() {}
        }
        // No room at all; then none for the note alone, and none for the config alone.
        for in_the_way in [None, Some("status-events.json.new"), Some("config.yaml.new")] {
            if let Some(name) = in_the_way {
                fill.set_len(0).unwrap();
                fs::create_dir_all(bridge.dir().join(name).join("something")).unwrap();
            }
            let said = format!("{:#}", bridge.tell("1").unwrap_err());
            assert!(!said.contains(KEY) && said.contains("can't be written"), "{said}");
            assert_eq!((bridge.conf(), mode(&conf)), (from_before(), 0o600));
            assert_eq!(bridge.starts.borrow().len(), 1);
            if let Some(name) = in_the_way {
                fs::remove_dir_all(bridge.dir().join(name)).unwrap();
            }
        }
        assert!(bridge.tell("1").unwrap());
        assert_eq!(*bridge.starts.borrow(), [false, true]);
    }
}
