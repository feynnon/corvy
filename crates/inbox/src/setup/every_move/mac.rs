//! A made-up Mac for one thread of a test. Its files are real ones, in a folder of
//! its own; launchd, the services, the answers and the time are made up. It looks at
//! every step what the takeover must never do, and keeps what is there after each:
//! that is what a crash or a power cut would leave.
//!
//! A test without such a Mac can change files where it likes, and its time is the real
//! one, but it has nobody to ask for launchd or an answer.

use super::{Trouble, go};
use crate::config::{self, BRIDGES};
use crate::handed::{self, Handed};
use crate::sender::For as How;
use crate::setup::{INDEX, SERVER, bridge_service, first_argument, this_mac};
use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

thread_local! {
    static MAC: RefCell<Option<Mac>> = const { RefCell::new(None) };
    /// The locks, by the number of their file: how many share one, or -1 if somebody has
    /// it alone. A real one would be held for a moment longer by any program that another
    /// test starts just then.
    static LOCKS: RefCell<HashMap<u64, i32>> = RefCell::default();
}

/// Does something with this thread's made-up Mac, if it has one.
pub fn here<T>(f: impl FnOnce(&mut Mac) -> T) -> Option<T> {
    MAC.with_borrow_mut(|m| m.as_mut().map(f))
}

pub fn set(mac: Option<Mac>) -> Option<Mac> {
    MAC.replace(mac)
}

fn none_here() -> bool {
    MAC.with_borrow(Option::is_none)
}

fn nobody(asked: &str) -> ! {
    panic!("a test asked this Mac for {asked}: it needs a made-up one")
}

// --- what is there ------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Node {
    Folder,
    /// `kept`: it would still be there after a power cut.
    File { text: Arc<str>, kept: bool },
    Link(Arc<Path>),
}

pub type Tree = BTreeMap<Arc<Path>, Node>;

/// What launchd runs, by service.
#[derive(Clone, Debug)]
pub struct Job {
    pub plist: Arc<str>,
    /// Whose program: `old`, or a version of the app.
    pub side: Arc<str>,
    pub is: Is,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Is {
    Running { pid: u32, answers: bool, answers_at: Option<Duration>, ends_at: Option<Duration> },
    /// It has ended, launchd starts it again then. `by_itself`: nobody has asked for that.
    Ended { again: Duration, by_itself: bool },
    /// It has been asked to end for good, and is gone then.
    Stopping { gone: Duration },
}

/// What only the networks, and those who wrote, know.
#[derive(Clone, Default, Debug, PartialEq, Eq, Hash)]
pub struct Truth {
    /// So many messages has a server got that answered.
    pub messages: u32,
    /// The login of each network, as its bridge last had it.
    pub logins: BTreeMap<String, u32>,
    /// Whose server runs: it has answered, and went on.
    pub answered: BTreeSet<Arc<str>>,
    /// Those that end only once, or have much to do once, and have.
    pub once: BTreeSet<(String, Arc<str>)>,
    /// Somebody has begun to take Corvy off this Mac.
    pub deleted: bool,
    /// The server went with a deleted app while there was a second copy of its data. So
    /// nobody can ask it any more whether it has run since.
    pub unasked: bool,
    /// Another app has taken the place of the one that runs here, and nobody has seen that.
    pub unseen: bool,
    /// Something got in the way of a start once, or it was cut off.
    pub trouble: bool,
    pub cut: bool,
    /// Somebody has gone back to the programs from before, and it worked.
    pub wants_back: bool,
    /// What `stage.json` was when the scripts ran. They don't know of it: until an app writes
    /// it anew, it says nothing.
    pub before_scripts: Option<Arc<str>>,
    /// The programs from source were set up once more. They write their new lines into the
    /// configs themselves.
    pub own_lines: bool,
    /// The scripts got only some of them, and said so. The next copy from before has only those.
    pub scripts_failed: bool,
    /// The scripts have put the others back to their programs, and Slack ran on from the app.
    pub slack_beside: bool,
}

/// All that there is while no Corvy works at it.
#[derive(Clone, Debug)]
pub struct State {
    pub tree: Tree,
    pub jobs: BTreeMap<String, Job>,
    pub truth: Truth,
    pub time: Duration,
    pub days: i64,
    /// The app that somebody opens: in which of the PLACES.
    pub app_in: usize,
}

/// For everybody on this Mac, and only for this user.
pub const PLACES: [&str; 2] = ["Applications/Corvy.app", "home/Applications/Corvy.app"];

/// How a program behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    pub does: Does,
    /// Up to which format of the data it opens it.
    pub opens: u32,
    /// The format it turns it into.
    pub leaves: u32,
    /// What it says that it is.
    pub version: u32,
    /// So many seconds a bridge takes to send a message. None: it never does.
    pub sends: Option<u64>,
}

impl Mood {
    pub fn usual(side: &str) -> Mood {
        Mood { does: Does::Answer { after: 1 }, opens: BROKEN - 1, leaves: 0, version: u32::from(side != "old"), sends: Some(2) }
    }
}

/// Somebody has written to a network in the very moment when its bridge is to be ended.
struct Letter {
    /// When the server has it, and the bridge. None: it hangs there.
    given: Option<Duration>,
    /// When the bridge has sent it.
    sent: Option<Duration>,
    /// It was waited for for so long that nobody will say what became of it.
    given_up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// After so many seconds, until it has answered once.
    Answer { after: u64 },
    EndOnce,
    End,
    /// It answers, and ends three seconds later. So it does each time.
    Brief,
    Hang,
}

/// Data that no program opens any more.
pub const BROKEN: u32 = 99;

pub struct Mac {
    pub root: PathBuf,
    pub now: State,
    pub moods: Rc<BTreeMap<(String, String), Mood>>,
    /// What the folder of this Mac really has.
    on_disk: Tree,
    /// A Corvy works at it: what changes, changes on the disk too.
    live: bool,
    pids: u32,
    /// How long the last sleep took: longer and longer while nothing happens.
    lull: Duration,
    login: Option<(Duration, fs::File)>,
    /// What has just been written, by network.
    letters: BTreeMap<String, Letter>,
    /// The networks that get nothing new, because Corvy is ending their bridge.
    held: BTreeSet<String>,
    /// Services that were asked to end, and as which process.
    asked: BTreeMap<String, u32>,
    /// Each config as the versions before the app have left it.
    pub confs: Rc<BTreeMap<PathBuf, Arc<str>>>,
    pub run: Run,
}

/// One start of Corvy, until it ends.
#[derive(Default)]
pub struct Run {
    pub steps: Vec<String>,
    /// What there was after each step.
    pub after: Vec<State>,
    trouble: Option<(usize, Trouble)>,
    /// It has come.
    came: bool,
    /// The app was there when it began.
    pub from_app: bool,
    /// It isn't the window but the indexer, from the app in this place.
    pub indexer_in: Option<usize>,
    /// Somebody typed `inbox setup` for the programs from source. That waits for nobody.
    pub from_terminal: bool,
    /// One inside another: a second Corvy at the same time.
    depth: usize,
    seen: HashSet<(usize, usize)>,
    /// It waits for a lock that the start it is inside of has. That one stands still
    /// meanwhile, so only its own clock goes on.
    waits: bool,
    waited: Duration,
    full: For,
    nearly_full: bool,
    unmoved: For,
    deaf: For,
    /// Asked for a service, `launchctl` says something else.
    odd: For,
    /// macOS doesn't start a service, or none of the app's.
    forbidden: bool,
    refused: bool,
    /// The first thing that must not happen.
    pub wrong: Option<String>,
}

/// For how long something doesn't work.
#[derive(Default, Clone, Copy, PartialEq)]
enum For {
    #[default]
    Never,
    Once,
    Ever,
}

impl For {
    fn now(&mut self) -> bool {
        let now = *self != For::Never;
        if *self == For::Once {
            *self = For::Never;
        }
        now
    }
}

pub const LABELS: &str = "org.example.move";
const DAY: i64 = 24 * 3600;

pub fn var(name: &str) -> Option<Option<OsString>> {
    here(|m| {
        let at = |place: &str| Some(m.root.join(place).into_os_string());
        match name {
            "HOME" => at("home"),
            "LOCAL_INBOX_DATA" => at("data/local-inbox"),
            "LOCAL_INBOX_SECRETS" => at("secrets/local-inbox"),
            "LOCAL_INBOX_LOGS" => at("logs/local-inbox"),
            "LOCAL_INBOX_AGENTS" => at("agents"),
            "LOCAL_INBOX_LABELS" => Some(LABELS.into()),
            _ => None,
        }
    })
}

/// What runs here: the window, if there was an app when it began, else a program built
/// from source, which lies in none.
pub fn this_program() -> Option<PathBuf> {
    here(|m| {
        let window = m.app_in(m.run.indexer_in.unwrap_or(m.now.app_in)).join("Contents/MacOS/Corvy");
        if m.run.from_app && m.now.tree.contains_key(window.as_path()) { window } else { m.root.clone() }
    })
}

// --- a start of Corvy ---------------------------------------------------------------

impl Mac {
    pub fn new(root: PathBuf, moods: BTreeMap<(String, String), Mood>) -> Mac {
        let now = State { tree: Tree::new(), jobs: BTreeMap::new(), truth: Truth::default(), time: Duration::ZERO, days: 0, app_in: 0 };
        let mut mac = Mac { root, now, moods: Rc::new(moods), on_disk: Tree::new(), live: false, pids: 0, lull: Duration::ZERO, login: None, letters: BTreeMap::new(), held: BTreeSet::new(), asked: BTreeMap::new(), confs: Rc::default(), run: Run::default() };
        // The folder itself is there.
        mac.now.tree.insert(mac.root.as_path().into(), Node::Folder);
        mac.on_disk = mac.now.tree.clone();
        mac
    }

    /// Puts everything as it is in `state`; the disk follows when somebody looks.
    pub fn put(&mut self, state: State) {
        self.now = state;
        self.login = None;
    }

    pub fn data(&self, path: &str) -> PathBuf {
        self.root.join("data/local-inbox").join(path)
    }

    pub fn text(&self, path: &Path) -> Option<Arc<str>> {
        match self.now.tree.get(path)? {
            Node::File { text, .. } => Some(text.clone()),
            Node::Link(to) if **to != *path => self.text(to),
            Node::Link(_) => None,
            Node::Folder => None,
        }
    }

    /// A file that is there, with the folders above it.
    pub fn have(&mut self, path: PathBuf, text: &str) {
        let above: Vec<&Path> = path.ancestors().skip(1).take_while(|p| !self.now.tree.contains_key(*p)).collect();
        for p in above.into_iter().rev() {
            self.place(p, Some(Node::Folder));
        }
        self.place(&path, Some(Node::File { text: text.into(), kept: true }));
    }

    pub fn place(&mut self, path: &Path, node: Option<Node>) {
        assert!(path.starts_with(&self.root));
        if self.live {
            on_the_disk(path, self.now.tree.get(path), node.as_ref());
        }
        match node {
            Some(node) => self.now.tree.insert(path.into(), node),
            None => self.now.tree.remove(path),
        };
    }

    /// Everything in a folder, and the folder first.
    pub fn below(&self, path: &Path) -> Vec<Arc<Path>> {
        self.now.tree.range::<Path, _>((Bound::Included(path), Bound::Unbounded)).map(|(p, _)| p.clone()).take_while(|p| p.starts_with(path)).collect()
    }

    /// The disk gets what is there.
    fn begin(&mut self, trouble: Option<(usize, Trouble)>) {
        let (old, new) = (std::mem::take(&mut self.on_disk), &self.now.tree);
        let files = |a: Option<&Node>, b: Option<&Node>| matches!((a, b), (Some(Node::File { .. }), Some(Node::File { .. })));
        for (path, node) in old.iter().rev() {
            let is = new.get(path);
            if is != Some(node) && !files(Some(node), is) {
                on_the_disk(path, Some(node), None);
            }
        }
        for (path, node) in new {
            let was = old.get(path);
            if was != Some(node) {
                on_the_disk(path, was.filter(|w| files(Some(w), Some(node))), Some(node));
            }
        }
        self.live = true;
        self.lull = Duration::ZERO;
        self.run = Run { trouble, from_app: self.app().is_some(), ..Run::default() };
    }

    fn end(&mut self) -> Run {
        self.live = false;
        self.login = None;
        self.on_disk = self.now.tree.clone();
        std::mem::take(&mut self.run)
    }

    pub fn wrong(&mut self, what: String) {
        let what = what.replace(&*self.root.to_string_lossy(), "");
        self.run.wrong.get_or_insert(what);
    }

    /// Whether the folder has what it should: for the test of this Mac.
    pub fn compare_with_disk(&self) {
        fn look(at: &Path, all: &mut BTreeSet<PathBuf>) {
            all.insert(at.into());
            if at.is_dir() && !at.is_symlink() {
                std::fs::read_dir(at).unwrap().for_each(|f| look(&f.unwrap().path(), all));
            }
        }
        let mut all = BTreeSet::new();
        look(&self.root, &mut all);
        assert!(all.iter().map(PathBuf::as_path).eq(self.on_disk.keys().map(|p| &**p)), "{all:#?}");
        for (path, node) in &self.on_disk {
            match node {
                Node::Folder => assert!(path.is_dir() && !path.is_symlink()),
                Node::File { text, .. } => assert_eq!(std::fs::read_to_string(path).unwrap(), **text, "{path:?}"),
                Node::Link(to) => assert_eq!(std::fs::read_link(path).unwrap(), **to),
            }
        }
    }
}

/// So that each version of the app has been built at another time.
fn built(text: &str) -> std::time::SystemTime {
    let of = text.bytes().fold(0u64, |n, b| n * 7 + u64::from(b));
    std::time::UNIX_EPOCH + Duration::from_secs(1_000_000 + of)
}

fn on_the_disk(path: &Path, was: Option<&Node>, is: Option<&Node>) {
    if !matches!((was, is), (Some(Node::File { .. }), Some(Node::File { .. }))) {
        match was {
            Some(Node::Folder) => std::fs::remove_dir(path).unwrap(),
            Some(_) => std::fs::remove_file(path).unwrap(),
            None => {}
        }
    }
    match is {
        Some(Node::Folder) => std::fs::create_dir(path).unwrap(),
        Some(Node::File { text, .. }) => {
            std::fs::write(path, text.as_bytes()).unwrap();
            if path.parent().is_some_and(|p| p.ends_with("Helpers")) {
                std::fs::File::options().write(true).open(path).unwrap().set_modified(built(text)).unwrap();
            }
        }
        Some(Node::Link(to)) => std::os::unix::fs::symlink(to, path).unwrap(),
        None => {}
    }
}

/// Does what a start of Corvy does, and tells what happened.
pub fn start<T>(trouble: Option<(usize, Trouble)>, does: impl FnOnce() -> T) -> (T, Run) {
    here(|m| m.begin(trouble)).expect("no made-up Mac");
    troubles(0);
    let result = does();
    (result, here(Mac::end).expect("no made-up Mac"))
}

/// Something has changed that would be there after a cut.
fn step(what: String) {
    let n = here(|m| {
        if !m.live {
            return 0;
        }
        let what = what.replace(&*m.root.to_string_lossy(), "").replace("/data/local-inbox/", "").replace("/agents/org.example.move.", "agents/");
        m.lull = Duration::ZERO;
        m.pass(Duration::from_millis(5));
        m.run.steps.push(what);
        m.run.after.push(m.now.clone());
        assert!(m.run.steps.len() < 2000, "one start goes round in circles: {:#?}", &m.run.steps[1900..]);
        m.run.steps.len()
    });
    if let Some(n) = n.filter(|n| *n > 0) {
        troubles(n);
    }
}

/// What happens to a start after so many steps.
fn troubles(n: usize) {
    let Some((_, trouble)) = here(|m| m.run.trouble.take_if(|(at, _)| *at == n)).flatten() else { return };
    here(|m| (m.now.truth.trouble, m.run.came) = (true, true));
    let note = |text: String| {
        here(|m| {
            m.run.steps.push(text);
            m.run.after.push(m.now.clone());
        });
    };
    if let Trouble::Meanwhile(act) = trouble {
        note(format!("{act:?} at the same time …"));
        let before = here(|m| {
            m.run.depth += 1;
            let from_app = m.app().is_some();
            std::mem::replace(&mut m.run.from_app, from_app)
        });
        let said = go(act);
        here(|m| {
            let depth = m.run.depth;
            m.run.seen.retain(|(_, d)| *d < depth);
            m.run.depth -= 1;
            (m.run.waits, m.run.waited) = (false, Duration::ZERO);
            m.run.from_app = before.unwrap();
        });
        return note(format!("… {act:?} says {said:?}"));
    }
    here(|m| match trouble {
        Trouble::Full => m.run.full = For::Ever,
        Trouble::FullOnce => m.run.full = For::Once,
        Trouble::NearlyFull => m.run.nearly_full = true,
        Trouble::Unmoved => m.run.unmoved = For::Once,
        Trouble::Forbidden => m.run.forbidden = true,
        Trouble::Refused => m.run.refused = true,
        Trouble::Deaf => m.run.deaf = For::Ever,
        Trouble::DeafOnce => m.run.deaf = For::Once,
        Trouble::OddOnce => m.run.odd = For::Once,
        Trouble::Ends(service) => m.ends(service, true),
        Trouble::Login if !m.now.tree.contains_key(m.data("").as_path()) => {}
        Trouble::Login => {
            let lock = m.data("login.lock");
            if !m.now.tree.contains_key(lock.as_path()) {
                m.have(lock.clone(), "");
            }
            let lock = fs::File::open(lock).unwrap();
            if lock.takes(1) {
                m.login = Some((m.now.time + Duration::from_secs(600), lock));
            }
        }
        Trouble::Meanwhile(_) => unreachable!(),
    });
}

// --- files --------------------------------------------------------------------------

/// Where a service keeps what must never get lost.
pub fn store(service: &str) -> Option<PathBuf> {
    match service.strip_prefix("mautrix-") {
        Some(b) => Some(Path::new("bridges").join(b).join("bridge.db")),
        None => (service == SERVER).then(|| "tuwunel/db/store".into()),
    }
}

/// The server's store is two files, and only both together are one.
pub fn second(store: &Path) -> PathBuf {
    store.with_file_name("store-2")
}

/// The format of the data, and how new it is.
pub fn numbers_in(text: &str) -> (u32, u32) {
    let mut all = text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok());
    (all.next().unwrap_or(BROKEN), all.next().unwrap_or(0))
}

impl Mac {
    pub fn mood(&self, service: &str, side: &str) -> Mood {
        self.moods.get(&(service.to_string(), side.to_string())).copied().unwrap_or_else(|| Mood::usual(side))
    }

    pub fn app_in(&self, place: usize) -> PathBuf {
        self.root.join(PLACES[place])
    }

    /// The version of the app that somebody opens.
    pub fn app(&self) -> Option<Arc<str>> {
        self.version_in(self.now.app_in)
    }

    pub fn version_in(&self, place: usize) -> Option<Arc<str>> {
        self.text(&self.app_in(place).join("Contents/Helpers/inbox"))
    }

    /// The place of the app that a launchd file names, if it names one.
    pub fn place_of(&self, plist: &str) -> Option<usize> {
        let program = first_argument(plist)?;
        (0..PLACES.len()).find(|i| program.starts_with(self.app_in(*i)))
    }

    /// What a store of the server has, if both its files are there and belong together.
    pub fn whole(&self, store: &Path) -> Option<(u32, u32)> {
        let text = self.text(store)?;
        (self.text(&second(store)).as_ref() == Some(&text)).then(|| numbers_in(&text))
    }

    pub fn have_store(&mut self, text: &str) {
        let store = self.data("tuwunel/db/store");
        self.have(second(&store), text);
        self.have(store, text);
    }

    /// The newest messages that some copy has: one that isn't broken, and one that a
    /// server opens that is on this Mac and runs.
    pub fn newest(&self) -> [u32; 2] {
        let sides = [Some("old".into()), self.app()].into_iter().flatten();
        let moods: Vec<Mood> = sides.map(|s| self.mood(SERVER, &s)).filter(|m| !matches!(m.does, Does::End | Does::Brief | Does::Hang)).collect();
        let mut newest = [0, 0];
        // What is being deleted is no copy any more.
        let stores = self.now.tree.keys().filter(|p| p.ends_with("db/store") && !p.components().any(|c| c.as_os_str() == ".gone"));
        for (format, messages) in stores.filter_map(|p| self.whole(p)) {
            if format < BROKEN {
                newest[0] = newest[0].max(messages);
            }
            if moods.iter().any(|m| format <= m.opens) {
                newest[1] = newest[1].max(messages);
            }
        }
        newest
    }

    /// Before it is written down that all moves to the app, everything has to run: else
    /// nobody could tell afterwards whether that broke it. Unless it ends in this moment.
    fn may_begin(&mut self, new: &Path, stage: &Path) {
        let moving = |m: &Mac, p: &Path| m.text(p).is_some_and(|t| t.contains("\"moving\"") || t.contains("\"going_back\""));
        if !self.run.came && stage.ends_with("stage.json") && moving(self, new) && !moving(self, stage) {
            // The indexer has nobody who asks it.
            let down = |(s, j): (&String, &Job)| (!matches!(j.is, Is::Running { answers, ends_at: None, .. } if answers || s == INDEX)).then(|| s.clone());
            // Going back, too, begins from here; that is always allowed.
            if self.text(new).is_some_and(|t| t.contains("\"moving\"")) && let Some(service) = self.now.jobs.iter().find_map(down) {
                self.wrong(format!("the move begins although {service} doesn't run"));
            }
        }
    }

    /// Before the data of a service is copied, moved or deleted: nobody may have it open.
    fn nobody_has(&mut self, path: &Path, what: &str) {
        let open = |(service, job): (&String, &Job)| {
            let store = self.data("").join(store(service)?);
            (!matches!(job.is, Is::Ended { .. }) && store.starts_with(path) && self.now.tree.contains_key(store.as_path())).then(|| service.clone())
        };
        if let Some(service) = self.now.jobs.iter().find_map(open) {
            self.wrong(format!("the data of {service} is {what} while it runs"));
        }
    }
}

/// One change to the files. `does` says whether there was one.
fn change(what: &str, paths: &[&Path], takes_space: bool, does: impl FnOnce(&mut Mac) -> io::Result<bool>) -> io::Result<()> {
    let names = || paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(" → ");
    let changed = here(|m| {
        for p in paths {
            assert!(p.starts_with(&m.root), "{p:?} isn't on the made-up Mac");
        }
        if takes_space && m.run.full.now() {
            return Err(io::Error::from_raw_os_error(libc::ENOSPC));
        }
        let before = m.newest();
        let changed = does(m)?;
        let after = m.newest();
        if m.now.truth.deleted {
            // Somebody wanted that to go.
        } else if after[0] < before[0] {
            m.wrong(format!("{what} {}: the only copy with the newest messages is gone", names()));
        } else if after[1] < before[1] {
            m.wrong(format!("{what} {}: the only copy with the newest messages that a server opens is gone", names()));
        }
        Ok(changed)
    })
    .unwrap_or_else(|| nobody("its files"))?;
    if changed {
        step(format!("{what} {}", names()));
    }
    Ok(())
}

pub mod fs {
    use super::*;
    pub use std::fs::{DirEntry, Permissions, metadata, read_dir, read_link, set_permissions};

    /// The same as from the disk, only sooner.
    pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
        let path = path.as_ref();
        match here(|m| m.text(path)) {
            Some(text) => text.map(|t| t.to_string()).ok_or_else(|| io::ErrorKind::NotFound.into()),
            None => std::fs::read_to_string(path),
        }
    }

    fn there(m: &Mac, path: &Path) -> io::Result<()> {
        if m.now.tree.contains_key(path) { Ok(()) } else { Err(io::ErrorKind::NotFound.into()) }
    }

    fn put(m: &mut Mac, path: &Path, node: Node) -> io::Result<bool> {
        there(m, path.parent().unwrap())?;
        if m.now.tree.contains_key(path) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        m.place(path, Some(node));
        Ok(true)
    }

    pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if none_here() {
            return std::fs::create_dir_all(path);
        }
        let missing: Vec<&Path> = path.ancestors().take_while(|p| !p.exists()).collect();
        for p in missing.into_iter().rev() {
            change("make", &[p], true, |m| put(m, p, Node::Folder))?;
        }
        if path.is_dir() { Ok(()) } else { Err(io::ErrorKind::AlreadyExists.into()) }
    }

    pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if none_here() {
            return std::fs::remove_file(path);
        }
        change("delete", &[path], false, |m| {
            there(m, path)?;
            if m.now.tree.get(path) == Some(&Node::Folder) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            m.nobody_has(path, "deleted");
            m.place(path, None);
            Ok(true)
        })
    }

    pub fn remove_dir(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if none_here() {
            return std::fs::remove_dir(path);
        }
        change("delete", &[path], false, |m| {
            there(m, path)?;
            if m.below(path).len() > 1 {
                return Err(io::ErrorKind::DirectoryNotEmpty.into());
            }
            m.place(path, None);
            Ok(true)
        })
    }

    /// One after the other: it may be cut off in between.
    pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if none_here() {
            return std::fs::remove_dir_all(path);
        }
        let all = here(|m| there(m, path).map(|()| m.below(path))).unwrap()?;
        for p in all.into_iter().rev() {
            change("delete", &[&p], false, |m| {
                m.nobody_has(&p, "deleted");
                m.place(&p, None);
                Ok(true)
            })?;
        }
        Ok(())
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
        let (from, to) = (from.as_ref(), to.as_ref());
        if none_here() {
            return std::fs::rename(from, to);
        }
        change("move", &[from, to], false, |m| {
            there(m, from)?;
            there(m, to.parent().unwrap())?;
            if m.run.unmoved.now() {
                return Err(io::Error::from_raw_os_error(libc::EIO));
            }
            if from == to {
                return Ok(true);
            }
            m.nobody_has(from, "moved away");
            m.nobody_has(to, "replaced");
            m.may_begin(from, to);
            std::fs::rename(from, to)?;
            m.now.tree.remove(to);
            for p in m.below(from) {
                let node = m.now.tree.remove(&p).unwrap();
                let new = if *p == *from { to.into() } else { to.join(p.strip_prefix(from).unwrap()) };
                m.now.tree.insert(new.into(), node);
            }
            if from == m.data("") {
                // It's in the Trash, and what comes afterwards is another Corvy.
                m.now.truth = Truth { deleted: true, ..Truth::default() };
            }
            Ok(true)
        })
    }

    pub fn symlink(to: impl AsRef<Path>, path: impl AsRef<Path>) -> io::Result<()> {
        let (to, path) = (to.as_ref(), path.as_ref());
        if none_here() {
            return std::os::unix::fs::symlink(to, path);
        }
        change("link", &[path], true, |m| {
            if to == path {
                m.wrong(format!("{} leads to itself", path.display()));
            }
            put(m, path, Node::Link(to.into()))
        })
    }

    #[derive(Debug)]
    pub struct File(std::fs::File, PathBuf, Cell<i32>);

    impl File {
        pub fn open(path: impl AsRef<Path>) -> io::Result<File> {
            Ok(File(std::fs::File::open(&path)?, path.as_ref().into(), Cell::new(0)))
        }

        /// For a lock: they stay empty.
        pub fn create(path: impl AsRef<Path>) -> io::Result<File> {
            let path = path.as_ref();
            if !none_here() && !path.exists() {
                change("make", &[path], true, |m| put(m, path, Node::File { text: "".into(), kept: true }))?;
            }
            Ok(File(std::fs::File::create(path)?, path.into(), Cell::new(0)))
        }

        pub fn metadata(&self) -> io::Result<std::fs::Metadata> {
            self.0.metadata()
        }

        pub fn try_lock(&self) -> Result<(), std::fs::TryLockError> {
            if none_here() {
                return self.0.try_lock();
            }
            let has = self.takes(-1);
            here(|m| m.run.waits = !has && m.run.depth > 0 && self.1.ends_with("setup.lock"));
            has.then_some(()).ok_or(std::fs::TryLockError::WouldBlock)
        }

        /// Whoever would wait here comes later.
        pub fn lock(&self) -> io::Result<()> {
            self.takes(-1).then_some(()).ok_or_else(|| io::ErrorKind::WouldBlock.into())
        }

        pub fn lock_shared(&self) -> io::Result<()> {
            self.takes(1).then_some(()).ok_or_else(|| io::ErrorKind::WouldBlock.into())
        }

        /// Shares the lock with others, or has it alone: -1.
        pub fn takes(&self, how: i32) -> bool {
            LOCKS.with_borrow_mut(|locks| {
                let held = locks.entry(self.0.metadata().unwrap().ino()).or_default();
                let free = *held == 0 || *held > 0 && how > 0;
                if free {
                    *held += how;
                    self.2.set(how);
                }
                free
            })
        }

        /// From now on, a power cut doesn't take it away.
        pub fn sync_all(&self) -> io::Result<()> {
            if none_here() {
                return self.0.sync_all();
            }
            change("write", &[&self.1], false, |m| {
                if let Some(Node::File { kept, .. }) = m.now.tree.get_mut(self.1.as_path()) {
                    *kept = true;
                }
                Ok(true)
            })
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            if self.2.get() != 0 && let Ok(file) = self.0.metadata() {
                let _ = LOCKS.try_with(|locks| *locks.borrow_mut().entry(file.ino()).or_default() -= self.2.get());
            }
        }
    }

    impl io::Read for File {
        /// What is random is always the same here.
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            assert_eq!(self.1, Path::new("/dev/urandom"));
            to.fill(7);
            Ok(to.len())
        }
    }

    impl io::Write for File {
        fn write(&mut self, text: &[u8]) -> io::Result<usize> {
            if none_here() {
                return self.0.write(text);
            }
            let new: Arc<str> = std::str::from_utf8(text).unwrap().into();
            here(|m| {
                if m.run.full.now() {
                    return Err(io::Error::from_raw_os_error(libc::ENOSPC));
                }
                (&self.0).write_all(text)?;
                m.now.tree.insert(self.1.as_path().into(), Node::File { text: new, kept: false });
                Ok(text.len())
            })
            .unwrap()
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Only for what `write_beside` does with it: a new file.
    pub struct OpenOptions(u32);

    impl OpenOptions {
        pub fn new() -> OpenOptions {
            OpenOptions(0o666)
        }

        pub fn write(&mut self, _: bool) -> &mut OpenOptions {
            self
        }

        pub fn create_new(&mut self, _: bool) -> &mut OpenOptions {
            self
        }

        pub fn open(&self, path: impl AsRef<Path>) -> io::Result<File> {
            let path = path.as_ref();
            if none_here() {
                let file = std::os::unix::fs::OpenOptionsExt::mode(std::fs::File::options().write(true).create_new(true), self.0).open(path)?;
                return Ok(File(file, path.into(), Cell::new(0)));
            }
            let mut file = None;
            change("make", &[path], true, |m| {
                there(m, path.parent().unwrap())?;
                file = Some(std::fs::File::create_new(path)?);
                m.now.tree.insert(path.into(), Node::File { text: "".into(), kept: false });
                Ok(true)
            })?;
            Ok(File(file.unwrap(), path.into(), Cell::new(0)))
        }
    }

    impl Mode for OpenOptions {
        fn mode(&mut self, mode: u32) -> &mut OpenOptions {
            self.0 = mode;
            self
        }
    }
}

pub trait Mode {
    fn mode(&mut self, mode: u32) -> &mut Self;
}

pub fn trash(path: &Path) -> Result<()> {
    if none_here() {
        return this_mac::trash(path);
    }
    let to = here(|m| {
        let bin = m.root.join("trash");
        let n = m.now.tree.keys().filter(|p| p.parent() == Some(&*bin)).count();
        if n == 0 && !m.now.tree.contains_key(bin.as_path()) {
            m.place(&bin, Some(Node::Folder));
        }
        bin.join(n.to_string())
    });
    Ok(fs::rename(path, to.unwrap())?)
}

/// It lies outside the made-up Mac, so it stays.
pub fn forget_cache() {}

// --- the services -------------------------------------------------------------------

impl Mac {
    /// Lets time pass, with all that happens in it.
    pub fn pass(&mut self, time: Duration) {
        let until = self.now.time + time;
        while let Some((at, service)) = self.next().filter(|(at, _)| *at <= until) {
            self.now.time = self.now.time.max(at);
            self.lull = Duration::ZERO;
            match self.now.jobs[&service].is {
                Is::Running { ends_at: Some(at), pid, .. } if at <= self.now.time => {
                    let asked = self.asked.remove(&service) == Some(pid);
                    self.ends(&service, !asked);
                }
                Is::Running { .. } => self.answers(&service),
                Is::Ended { by_itself, .. } => self.starts(&service, by_itself),
                Is::Stopping { .. } => drop(self.now.jobs.remove(&service)),
            }
        }
        self.now.time = until;
        self.login.take_if(|(end, _)| *end < until);
    }

    fn next(&self) -> Option<(Duration, String)> {
        let when = |j: &Job| match j.is {
            Is::Running { answers_at, ends_at, .. } => answers_at.into_iter().chain(ends_at).min(),
            Is::Ended { again, .. } => Some(again),
            Is::Stopping { gone } => Some(gone),
        };
        self.now.jobs.iter().filter_map(|(s, j)| Some((when(j)?, s.clone()))).min()
    }

    /// Its process ends; launchd starts it again, ten seconds after the last time.
    pub fn ends(&mut self, service: &str, by_itself: bool) {
        let now = self.now.time;
        if let Some(job) = self.now.jobs.get_mut(service).filter(|j| matches!(j.is, Is::Running { .. })) {
            job.is = Is::Ended { again: now + Duration::from_secs(9), by_itself };
        }
    }

    /// The server of another app may make the data useless. Somebody has to see to it that
    /// there is a copy, whoever starts it. Nobody can if launchd does, before anybody has seen
    /// that there is another app, or because the one that ran has ended. And once all has
    /// moved, a new version is an update like any other: there is no way back from it.
    fn starts(&mut self, service: &str, by_itself: bool) {
        let (before, was) = (self.newest()[0], self.now.jobs[service].side.clone());
        self.runs_now(service, by_itself);
        let moved = super::record(self).is_some_and(|r| r["stage"] == "moved");
        let (t, is) = (&self.now.truth, &self.now.jobs[service].side);
        let nobody_could = t.deleted || t.unasked || by_itself && (t.unseen || !was.is_empty() && was != *is);
        if service == SERVER && self.newest()[0] < before && !nobody_could && !moved {
            self.wrong(format!("the server ({is}) has made the only copy with the newest messages useless"));
        }
        if service == SERVER {
            self.now.truth.unseen = false;
        }
    }

    fn runs_now(&mut self, service: &str, by_itself: bool) {
        let (now, plist) = (self.now.time, self.now.jobs[service].plist.clone());
        let side = first_argument(&plist).and_then(|p| self.text(&p)).unwrap_or_default();
        let mood = self.mood(service, &side);
        let conf = plist.split_once("<string>-c</string>").and_then(|(_, t)| t.split_once("<string>")?.1.split_once("</string>"));
        let has_conf = conf.is_none_or(|(c, _)| self.text(Path::new(c)).is_some_and(|t| !t.is_empty()));
        let is = if side.is_empty() || !has_conf || !self.opens(service, &side, mood) {
            Is::Ended { again: now + Duration::from_secs(10), by_itself }
        } else {
            self.pids += 1;
            let after = |secs| Some(now + Duration::from_secs(secs));
            let this = (service.to_string(), side.clone());
            let (answers_at, ends_at) = match mood.does {
                Does::Answer { after: secs } => (after(if self.now.truth.once.contains(&this) { 1 } else { secs }), None),
                Does::EndOnce if self.now.truth.once.insert(this) => (None, after(1)),
                Does::EndOnce => (after(1), None),
                Does::End => (None, after(1)),
                Does::Brief => (after(1), after(4)),
                Does::Hang => (None, None),
            };
            Is::Running { pid: self.pids, answers: false, answers_at, ends_at }
        };
        let job = self.now.jobs.get_mut(service).unwrap();
        (job.side, job.is) = (side, is);
    }

    /// A program opens its data, and connects. Whether it can.
    fn opens(&mut self, service: &str, side: &str, mood: Mood) -> bool {
        let Some(store) = store(service) else { return true };
        let store = self.data("").join(store);
        let is_server = service == SERVER;
        let known = if is_server { self.now.truth.messages } else { self.now.truth.logins.get(service).copied().unwrap_or(0) };
        let (format, has) = self.text(&store).map_or((mood.leaves, 0), |t| numbers_in(&t));
        if format > mood.opens {
            return false;
        }
        if is_server && (self.text(&store).is_some() || self.text(&second(&store)).is_some()) && self.whole(&store).is_none() {
            self.wrong(format!("the server ({side}) runs with half a store"));
        } else if has < known {
            self.wrong(match is_server {
                true => format!("the server ({side}) runs with {has} messages, and {known} have come"),
                false => format!("{service} ({side}) runs with an older state than it had: its login is lost"),
            });
        }
        if is_server && let Some(b) = ["signal", "whatsapp"].iter().find(|b| self.text(&self.data("appservices").join(format!("{b}.yaml"))).is_none()) {
            self.wrong(format!("the server ({side}) runs, and doesn't know the bridge for {b}"));
        }
        // Nobody can say of one that ended after a second that it never connected.
        let has = if is_server { has } else { known + 1 };
        if !is_server {
            self.now.truth.logins.insert(service.into(), has);
        }
        let format = format.max(mood.leaves);
        match is_server {
            true => self.have_store(&format!("format {format}, messages {has}")),
            false => self.have(store, &format!("format {format}, login {has}")),
        }
        true
    }

    /// From now on it answers, and what was written in the meantime comes.
    fn answers(&mut self, service: &str) {
        let Some(job) = self.now.jobs.get_mut(service) else { return };
        let side = job.side.clone();
        if let Is::Running { answers, answers_at, .. } = &mut job.is {
            (*answers, *answers_at) = (true, None);
        }
        if matches!(self.mood(service, &side).does, Does::Answer { after: 2.. }) {
            self.now.truth.once.insert((service.to_string(), side.clone()));
        }
        if service == SERVER {
            if self.mood(SERVER, &side).does != Does::Brief {
                self.now.truth.answered.insert(side);
            }
            self.message();
        }
    }

    /// Someone writes, if a server is there to take it.
    pub fn message(&mut self) {
        if !self.does_answer(SERVER) {
            return;
        }
        let store = self.data("tuwunel/db/store");
        let (format, _) = self.text(&store).map_or((0, 0), |t| numbers_in(&t));
        self.now.truth.messages += 1;
        self.have_store(&format!("format {format}, messages {}", self.now.truth.messages));
    }

    pub fn does_answer(&self, service: &str) -> bool {
        matches!(self.now.jobs.get(service), Some(Job { is: Is::Running { answers: true, .. }, .. }))
    }

    /// The Mac goes off and on again. What was not yet on the disk is gone.
    pub fn power_cut(&mut self) {
        self.now.jobs.clear();
        for node in self.now.tree.values_mut() {
            if let Node::File { text, kept: kept @ false } = node {
                (*text, *kept) = ("".into(), true);
            }
        }
        for p in self.below(&self.root.join("agents")) {
            if p.extension().is_some_and(|e| e == "plist") {
                self.takes(&p, true);
            }
        }
    }

    /// launchd takes a file, if it is one.
    fn takes(&mut self, file: &Path, by_itself: bool) -> bool {
        let Some(plist) = self.text(file).filter(|t| t.contains("</plist>")) else { return false };
        let name = file.file_name().and_then(|n| n.to_str()?.strip_prefix(LABELS)?.strip_prefix('.')?.strip_suffix(".plist"));
        let Some(service) = name.filter(|s| !self.now.jobs.contains_key(*s)) else { return false };
        self.now.jobs.insert(service.into(), Job { plist, side: "".into(), is: Is::Ended { again: self.now.time, by_itself } });
        self.pass(Duration::ZERO);
        true
    }

    fn launchctl(&mut self, args: &[String]) -> (Output, Option<String>) {
        let whose = args.last().and_then(|a| a.split_once(&format!("{LABELS}."))).expect("whose?").1;
        let service = whose.trim_end_matches(".plist").to_string();
        let is_there = self.now.jobs.contains_key(&service);
        let done = |what: &str| is_there.then(|| format!("{what} {service}"));
        match args[0].as_str() {
            "print" => {
                let pid = match self.now.jobs.get(&service).map(|j| &j.is) {
                    Some(Is::Running { pid, .. }) => format!("\tpid = {pid}\n"),
                    _ => String::new(),
                };
                let code = if self.run.odd.now() { 112 } else if is_there { 0 } else { 113 };
                (said_with(code, &pid), None)
            }
            "bootout" => {
                self.must_be_done(&service);
                let now = self.now.time;
                // Who opens an app in the other folder ends what belongs to this one.
                let elsewhere = self.now.jobs.get(&service).and_then(|j| self.place_of(&j.plist)).is_some_and(|p| p != self.now.app_in);
                if is_there && self.login.is_some() && !self.now.truth.deleted && !self.run.from_terminal && !elsewhere {
                    self.wrong(format!("{service} is stopped while somebody connects an account"));
                }
                if let Some(job) = self.now.jobs.get_mut(&service) {
                    let takes = if matches!(job.is, Is::Ended { .. }) { 10 } else { 700 };
                    if !matches!(job.is, Is::Stopping { .. }) {
                        job.is = Is::Stopping { gone: now + Duration::from_millis(takes) };
                    }
                }
                (said(is_there, "Boot-out failed: 3: No such process"), done("stop"))
            }
            "bootstrap" => {
                let file = Path::new(&args[2]);
                let of_app = self.text(file).is_some_and(|t| self.place_of(&t).is_some());
                let fine = !self.run.forbidden && !(self.run.refused && of_app) && self.takes(file, false);
                (said(fine, "Bootstrap failed: 5: Input/output error"), fine.then(|| format!("start {service}")))
            }
            "kickstart" => {
                self.must_be_done(&service);
                if is_there {
                    self.ends(&service, false);
                    self.starts(&service, false);
                }
                (said(is_there, "Could not find service"), done("start again"))
            }
            "kill" => {
                self.must_be_done(&service);
                // It closes its database first.
                let soon = self.now.time + Duration::from_millis(700);
                if let Some(Job { is: Is::Running { pid, answers_at, ends_at, .. }, .. }) = self.now.jobs.get_mut(&service) {
                    (*answers_at, *ends_at) = (None, Some(soon));
                    self.asked.insert(service.clone(), *pid);
                }
                (said(is_there, "Could not find service"), done("end"))
            }
            other => panic!("launchctl {other}"),
        }
    }

    /// Copies one half of a folder, and says whether there was one, or the other.
    fn copies(&mut self, from: &Path, to: &Path, first: bool) -> Output {
        self.nobody_has(from, "copied");
        let all = self.below(from);
        // Of the store one file, without the other.
        let half = if all.len() > 1 { all.len().div_ceil(2) } else { 0 };
        if all.is_empty() || first && half == 0 {
            return said(false, "No such file or directory");
        }
        if !first && self.run.full.now() {
            return said(false, "No space left on device");
        }
        for p in if first { &all[..half] } else { &all[half..] } {
            let node = self.now.tree[p].clone();
            let new = if **p == *from { to.into() } else { to.join(p.strip_prefix(from).unwrap()) };
            self.place(&new, Some(node));
        }
        said(true, "")
    }
}

fn said(fine: bool, text: &str) -> Output {
    said_with(if fine { 0 } else { 5 }, text)
}

fn said_with(code: i32, text: &str) -> Output {
    use std::os::unix::process::ExitStatusExt;
    let status = std::process::ExitStatus::from_raw(code << 8);
    Output { status, stdout: text.into(), stderr: Vec::new() }
}

pub struct Command {
    program: PathBuf,
    args: Vec<String>,
}

impl Command {
    pub fn new(program: impl AsRef<OsStr>) -> Command {
        Command { program: program.as_ref().into(), args: Vec::new() }
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Command {
        self.args.push(arg.as_ref().to_str().unwrap().into());
        self
    }

    pub fn args(&mut self, args: impl IntoIterator<Item: AsRef<OsStr>>) -> &mut Command {
        for a in args {
            self.arg(a);
        }
        self
    }

    pub fn stdin(&mut self, _: Stdio) -> &mut Command {
        self
    }

    pub fn current_dir(&mut self, _: &Path) -> &mut Command {
        self
    }

    pub fn output(&mut self) -> io::Result<Output> {
        let name = self.program.file_name().and_then(OsStr::to_str).unwrap().to_string();
        if none_here() {
            // These change nothing but the files they are given.
            assert!(["ditto", "xattr", "plutil", "ps", "df"].contains(&name.as_str()), "{name} {:?} on this Mac", self.args);
            return std::process::Command::new(&self.program).args(&self.args).stdin(Stdio::null()).output();
        }
        if let ("cp", [_, from, to]) = (name.as_str(), &self.args[..]) && here(|m| m.copies(from.as_ref(), to.as_ref(), true)).unwrap().status.success() {
            step(format!("copy half of {from}"));
        }
        let (said, what) = here(|m| m.runs(&self.program, &name, &self.args)).unwrap()?;
        if let Some(what) = what {
            step(what);
        }
        Ok(said)
    }
}

impl Mac {
    /// What a program says, and what it has changed.
    fn runs(&mut self, program: &Path, name: &str, args: &[String]) -> io::Result<(Output, Option<String>)> {
        if self.run.deaf.now() {
            return Err(io::Error::from_raw_os_error(libc::EAGAIN));
        }
        self.pass(Duration::from_millis(5));
        Ok(match name {
            "launchctl" => self.launchctl(args),
            "ps" => (said(true, ""), None),
            "df" => {
                let free = if self.run.full == For::Ever || self.run.nearly_full { 1000 } else { 50_000_000 };
                (said(true, &format!("Filesystem 1024-blocks Used Available\n/dev/disk1 90000000 1 {free} 1%")), None)
            }
            "cp" => (self.copies(Path::new(&args[1]), Path::new(&args[2]), false), Some(format!("copy {} → {}", args[1], args[2]))),
            _ => {
                let side = self.text(program).ok_or(io::ErrorKind::NotFound)?;
                match args[0].as_str() {
                    "--version" => (said(true, &format!("{name} {}", self.mood(if name == "inbox" { INDEX } else { name }, &side).version)), None),
                    "-g" if self.run.full.now() => (said(false, "no space left on device"), None),
                    "-g" => {
                        self.have(PathBuf::from(&args[4]), &format!("registration of {name}\n"));
                        (said(true, ""), Some(format!("{name} makes its registration")))
                    }
                    other => panic!("{name} {other}"),
                }
            }
        })
    }
}

// --- answers and time ---------------------------------------------------------------

fn asked(service: &str) -> bool {
    here(|m| {
        m.pass(Duration::from_millis(5));
        m.does_answer(service)
    })
    .unwrap_or_else(|| nobody(service))
}

pub fn is_taken(_: u16) -> bool {
    false
}

pub fn answers(_: &str) -> bool {
    asked(SERVER)
}

pub fn bridge_whoami(port: u16, _: &str, _: &str) -> Result<Value> {
    let bridge = BRIDGES.iter().find(|b| config::bridge_port(b) == Some(port)).expect("whose port?");
    if !asked(&bridge_service(bridge)) {
        bail!("the bridge doesn't answer");
    }
    Ok(json!({}))
}

pub fn bridge_logout(port: u16, secret: &str, owner: &str) -> Result<Value> {
    bridge_whoami(port, secret, owner)
}

pub fn post(url: &str, _: Value) -> Result<(bool, Value)> {
    Err(anyhow!("nobody is at {url}"))
}

pub fn now() -> i64 {
    here(|m| now_of(m)).unwrap_or_else(|| nobody("the date"))
}

pub fn now_of(m: &Mac) -> i64 {
    1_800_000_000 + m.now.days * DAY
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Instant(Duration);

impl Instant {
    pub fn now() -> Instant {
        static FIRST: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
        Instant(here(|m| m.now.time + m.run.waited).unwrap_or_else(|| FIRST.elapsed()))
    }

    pub fn elapsed(&self) -> Duration {
        Instant::now() - *self
    }
}

impl std::ops::Sub for Instant {
    type Output = Duration;
    fn sub(self, other: Instant) -> Duration {
        self.0.saturating_sub(other.0)
    }
}

impl std::ops::Add<Duration> for Instant {
    type Output = Instant;
    fn add(self, more: Duration) -> Instant {
        Instant(self.0 + more)
    }
}

/// As long as it is there, a bridge gets nothing new.
struct Held(String);

impl Drop for Held {
    fn drop(&mut self) {
        here(|m| {
            m.held.remove(&self.0);
            m.letters.remove(&self.0);
            let service = bridge_service(&self.0);
            let ends = match m.now.jobs.get(&service).map(|j| &j.is) {
                Some(Is::Running { pid, .. }) => m.asked.get(&service) == Some(pid),
                Some(Is::Stopping { .. }) => true,
                _ => false,
            };
            if ends && m.does_answer(SERVER) {
                m.wrong(format!("{service} gets something new while it ends"));
            }
        });
    }
}

/// For whoever ends a bridge. Somebody is always just handing something over.
pub fn at_the_bridge(data: &Path, network: &str, how: How) -> io::Result<Option<Box<dyn Any + Send>>> {
    if none_here() {
        return Ok(handed::at_the_bridge(data, network, how)?.map(|lock| Box::new(lock) as Box<dyn Any + Send>));
    }
    here(|m| {
        if !m.now.tree.contains_key(data.join("bridges").join(network).as_path()) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let now = m.now.time;
        if !m.letters.contains_key(network)
            && let Some(Is::Running { answers, .. }) = m.now.jobs.get(SERVER).map(|j| &j.is)
            && let Some(Job { side, is: Is::Running { .. }, .. }) = m.now.jobs.get(&bridge_service(network))
        {
            let given = answers.then_some(now + Duration::from_secs(1));
            let sends = m.mood(&bridge_service(network), side).sends;
            let sent = given.and_then(|at| Some(at + Duration::from_secs(sends?)));
            m.letters.insert(network.into(), Letter { given, sent, given_up: false });
        }
        let goes = m.letters.get(network).is_some_and(|l| l.given.is_none_or(|at| at > now));
        Ok((!goes && m.held.insert(network.into())).then(|| Box::new(Held(network.into())) as Box<dyn Any + Send>))
    })
    .unwrap()
}

/// What it was given stands beside it. Whether that has gone only the index knows, if it
/// hears of it.
pub fn on_its_way(data: &Path, index: &Path, network: &str) -> Result<Vec<Handed>> {
    if none_here() {
        return this_mac::on_its_way(data, index, network);
    }
    Ok(here(|m| {
        let now = m.now.time;
        let given = m.letters.get(network).and_then(|l| l.given).filter(|at| *at <= now);
        // One that hasn't said anything yet gets five seconds.
        let waits = given.is_some_and(|at| if m.speaks(network) { !m.hears() || m.letters[network].sent.is_none_or(|sent| sent > now) } else { now < at + Duration::from_secs(5) });
        waits.then(|| Handed { number: network.into(), at: 0, event: None }).into_iter().collect()
    })
    .unwrap())
}

pub fn nobody_will_say(index: &Path, left: &[Handed]) -> Result<()> {
    if none_here() {
        return this_mac::nobody_will_say(index, left);
    }
    here(|m| {
        for Handed { number: network, .. } in left {
            let letter = m.letters.get_mut(network).unwrap();
            letter.given_up = true;
            if letter.given.is_none_or(|at| m.now.time < at + Duration::from_secs(25)) {
                m.wrong(format!("a message to {network} is given up too early"));
            }
        }
    });
    Ok(())
}

pub fn forget(data: &Path, network: &str) {
    if none_here() {
        this_mac::forget(data, network);
    }
}

impl Mac {
    /// Whether the indexer gets to know what comes.
    fn hears(&self) -> bool {
        self.does_answer(SERVER) && matches!(self.now.jobs.get(INDEX), Some(Job { is: Is::Running { .. }, .. }))
    }

    /// Whether a network's bridge says what became of a message.
    fn speaks(&self, network: &str) -> bool {
        self.text(&self.data(&format!("bridges/{network}/status-events.json"))).is_some_and(|t| *t == *"\"runs\"")
    }

    /// Corvy ends a service. A bridge has to have sent what it has, if it ever does, and
    /// nobody may be handing something over to it.
    fn must_be_done(&mut self, service: &str) {
        let Some(network) = service.strip_prefix("mautrix-") else { return };
        let app_is_gone = self.run.indexer_in.is_some_and(|place| self.version_in(place).is_none());
        if app_is_gone || !matches!(self.now.jobs.get(service), Some(Job { is: Is::Running { .. }, .. })) {
            return;
        }
        let letter = self.letters.get(network);
        if !self.held.contains(network) && letter.is_none_or(|l| l.given.is_some()) {
            self.wrong(format!("{service} is ended, and may just be getting a message"));
        } else if letter.is_some_and(|l| !l.given_up && l.given.is_some() && l.sent.is_none_or(|at| at > self.now.time)) && self.speaks(network) {
            self.wrong(format!("{service} is ended, and still has a message to send"));
        }
    }
}

/// One after the other: here nobody has to wait for an answer.
pub mod thread {
    use super::*;

    pub struct Scope;
    pub struct Done<T>(T);

    pub fn scope<T>(f: impl FnOnce(&Scope) -> T) -> T {
        f(&Scope)
    }

    impl Scope {
        pub fn spawn<T>(&self, f: impl FnOnce() -> T) -> Done<T> {
            Done(f())
        }
    }

    impl<T> Done<T> {
        pub fn join(self) -> std::thread::Result<T> {
            Ok(self.0)
        }
    }

    /// A sleep may always take longer. While nothing happens it does, up to five
    /// seconds, so that ten minutes of waiting are soon over.
    pub fn sleep(time: Duration) {
        here(|m| {
            if m.run.waits {
                m.run.waited += time.max(Duration::from_secs(5));
                return;
            }
            m.lull = (m.lull * 3).clamp(time, time.max(Duration::from_secs(5)));
            let letters = m.letters.values().flat_map(|l| [l.given, l.sent]).flatten().filter(|at| *at > m.now.time);
            let next = m.next().map(|(at, _)| at).into_iter().chain(letters).min().map_or(m.lull, |at| at.saturating_sub(m.now.time));
            m.pass(m.lull.min(next).max(time));
        })
        .unwrap_or_else(|| std::thread::sleep(time))
    }
}

/// Each start of Corvy has its own of what is `static`.
pub struct Mutex<T: 'static>(T);

thread_local! {
    static OWN: RefCell<HashMap<(usize, usize), &'static dyn Any>> = RefCell::default();
}

impl<T: Clone> Mutex<T> {
    pub const fn new(first: T) -> Mutex<T> {
        Mutex(first)
    }

    pub fn lock(&self) -> std::sync::LockResult<std::sync::MutexGuard<'static, T>> {
        let (this, new) = here(|m| {
            let this = (std::ptr::from_ref(self) as usize, m.run.depth);
            (this, m.run.seen.insert(this))
        })
        .unwrap_or(((std::ptr::from_ref(self) as usize, usize::MAX), false));
        let own = OWN.with_borrow_mut(|own| *own.entry(this).or_insert_with(|| Box::leak(Box::new(std::sync::Mutex::new(self.0.clone())))));
        own.downcast_ref::<std::sync::Mutex<T>>().unwrap().lock().map(|mut own| {
            if new {
                own.clone_from(&self.0);
            }
            own
        })
    }
}
