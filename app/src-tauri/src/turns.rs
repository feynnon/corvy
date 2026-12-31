//! For tests that try every order (outbox/every_order.rs): threads, locks, clocks
//! and files that go only as far as the test lets them. A thread stops before it
//! takes a lock, while it waits, and where the test's own code says so (`stop`).
//! Then the test says who goes on, how the clocks stand, or that all of it ends
//! like after a crash. So a run is a list of steps, and the same list gives the
//! same run. Everywhere else, in every other test too, these are the ones of std.

use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe, Location};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{LockResult, OnceLock, PoisonError};
use std::time::Duration;

/// Where a thread stands.
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Begins,
    Runs,
    /// Before a lock. `line`: of the code that wants it.
    Lock { lock: usize, line: u32 },
    Waits { on: usize, lock: usize, until: Duration, woken: bool },
    Sleeps { until: Duration },
    /// Where the test's own code stopped it.
    Does(String),
    Gone,
}

/// What a thread hears when it may go on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go {
    /// With what the test chose, for a `stop` that can go several ways.
    On(usize),
    /// What it waited for didn't come.
    TimeUp,
    Die,
}

/// How a thread ends when Corvy is gone.
struct Died;

/// It has a stack of its own, but takes turns with the test on one thread of macOS:
/// to go from one to the other takes no time, and nothing runs beside them.
type Thread = Coroutine<Go, (), (), DefaultStack>;

struct Turns {
    at: At,
    /// None while it runs, and when it is gone.
    thread: Option<Thread>,
    yields: *const Yielder<Go, ()>,
}

#[derive(Default)]
struct Inner {
    threads: Vec<Turns>,
    held: BTreeSet<usize>,
    /// The clock that stands still while the Mac sleeps, and the one on the wall.
    awake: Duration,
    wall: Duration,
    files: BTreeMap<PathBuf, Vec<u8>>,
    /// Nothing can be written.
    full: bool,
    /// No thread can read a file. The test itself can.
    shut: bool,
    /// Stops at every step of writing a file as well.
    fine: bool,
    panicked: Option<String>,
}

pub struct World(RefCell<Inner>);

#[derive(Clone)]
struct Me {
    world: Rc<World>,
    /// Which thread this is. None: the test itself, which never stops.
    n: Option<usize>,
}

thread_local! {
    static ME: RefCell<Option<Me>> = const { RefCell::new(None) };
    /// Stacks that were used and can be again.
    static STACKS: RefCell<Vec<DefaultStack>> = const { RefCell::new(Vec::new()) };
}

fn me() -> Option<Me> {
    ME.with(|me| me.borrow().clone())
}

fn as_one<T>(one: Me, f: impl FnOnce() -> T) -> T {
    let before = ME.with(|me| me.replace(Some(one)));
    let done = f();
    ME.with(|me| *me.borrow_mut() = before);
    done
}

/// The wall clock begins here: 1 January 2026.
const BEGIN: Duration = Duration::from_secs(1_767_225_600);

impl World {
    pub fn new(fine: bool) -> Rc<World> {
        Rc::new(World(RefCell::new(Inner { wall: BEGIN, fine, ..Default::default() })))
    }

    fn inner(&self) -> RefMut<'_, Inner> {
        self.0.borrow_mut()
    }

    /// The test itself lives in this world meanwhile: its clocks and its files.
    pub fn within<T>(self: &Rc<Self>, f: impl FnOnce() -> T) -> T {
        as_one(Me { world: self.clone(), n: None }, f)
    }

    /// A thread that stands before its first step.
    pub fn spawn(self: &Rc<Self>, f: impl FnOnce() + 'static) -> usize {
        let stack = STACKS.with(|all| all.borrow_mut().pop()).unwrap_or_else(|| DefaultStack::new(1 << 20).unwrap());
        let n = self.inner().threads.len();
        // Not the world itself, or neither would ever be let go.
        let world = Rc::downgrade(self);
        let thread = Coroutine::with_stack(stack, move |yields: &Yielder<Go, ()>, _| {
            let world = world.upgrade().expect("it is the world that runs this");
            world.inner().threads[n].yields = yields;
            let Err(why) = catch_unwind(AssertUnwindSafe(f)) else { return };
            if !why.is::<Died>() {
                let said = why.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| why.downcast_ref::<String>().cloned());
                world.inner().panicked = Some(said.unwrap_or_default());
            }
        });
        self.inner().threads.push(Turns { at: At::Begins, thread: Some(thread), yields: std::ptr::null() });
        n
    }

    /// Lets one thread go on until it stops again, and nobody else.
    pub fn step(self: &Rc<Self>, n: usize, go: Go) {
        let mut thread = {
            let mut inner = self.inner();
            if let (At::Waits { until, .. } | At::Sleeps { until }, Go::TimeUp) = (&inner.threads[n].at, go) {
                let left = until.saturating_sub(inner.awake);
                (inner.awake, inner.wall) = (inner.awake + left, inner.wall + left);
            }
            inner.threads[n].at = At::Runs;
            inner.threads[n].thread.take().expect("it stands somewhere")
        };
        let ended = as_one(Me { world: self.clone(), n: Some(n) }, || matches!(thread.resume(go), CoroutineResult::Return(())));
        if ended {
            self.inner().threads[n].at = At::Gone;
            STACKS.with(|all| all.borrow_mut().push(thread.into_stack()));
        } else {
            self.inner().threads[n].thread = Some(thread);
        }
    }

    pub fn many(&self) -> usize {
        self.inner().threads.len()
    }

    pub fn at(&self, n: usize) -> At {
        self.inner().threads[n].at.clone()
    }

    /// Whether this one could go on now, if it were its turn.
    pub fn can(&self, n: usize) -> bool {
        let inner = self.inner();
        match &inner.threads[n].at {
            At::Lock { lock, .. } => !inner.held.contains(lock),
            At::Waits { lock, woken, .. } => *woken && !inner.held.contains(lock),
            At::Begins | At::Does(_) => true,
            At::Sleeps { .. } | At::Runs | At::Gone => false,
        }
    }

    /// Whether the time could be up for this one now.
    pub fn may_be_up(&self, n: usize) -> bool {
        let inner = self.inner();
        match &inner.threads[n].at {
            At::Waits { lock, woken, .. } => !woken && !inner.held.contains(lock),
            At::Sleeps { .. } => true,
            _ => false,
        }
    }

    /// Nobody holds a lock.
    pub fn is_free(&self) -> bool {
        self.inner().held.is_empty()
    }

    pub fn panicked(&self) -> Option<String> {
        self.inner().panicked.clone()
    }

    /// Corvy is gone: no thread of it does anything any more. What it wrote stays.
    pub fn crash(self: &Rc<Self>) {
        for n in 0..self.many() {
            match self.at(n) {
                At::Gone => {}
                At::Begins => {
                    let unused = self.inner().threads[n].thread.take();
                    drop(unused);
                }
                _ => while self.at(n) != At::Gone { self.step(n, Go::Die) },
            }
        }
        let mut inner = self.inner();
        inner.threads.clear();
        inner.held.clear();
    }

    /// `slept`: the Mac did, or Corvy was closed.
    pub fn passes(&self, time: Duration, slept: bool) {
        let mut inner = self.inner();
        inner.wall += time;
        if !slept {
            inner.awake += time;
        }
    }

    pub fn wall(&self) -> i64 {
        self.inner().wall.as_millis() as i64
    }

    pub fn file(&self, at: &Path) -> Vec<u8> {
        self.inner().files.get(at).cloned().unwrap_or_default()
    }

    pub fn full(&self, full: bool) {
        self.inner().full = full;
    }

    pub fn shut(&self, shut: bool) {
        self.inner().shut = shut;
    }

    /// This thread stands at `at` until the test lets it go on.
    fn stop(&self, n: usize, at: At) -> Go {
        let yields = {
            let mut inner = self.inner();
            inner.threads[n].at = at;
            inner.threads[n].yields
        };
        // SAFETY: only the thread itself comes here, and its yielder lives as long as
        // its stack.
        let go = unsafe { &*yields }.suspend(());
        if go == Go::Die {
            resume_unwind(Box::new(Died));
        }
        go
    }
}

/// The test's own code stands here, and hears what the test chose.
pub fn stop(what: impl Into<String>) -> usize {
    match me() {
        Some(Me { world, n: Some(n) }) => match world.stop(n, At::Does(what.into())) {
            Go::On(choice) => choice,
            _ => 0,
        },
        _ => 0,
    }
}

pub fn spawn(f: impl FnOnce() + Send + 'static) {
    match me() {
        Some(me) => { me.world.spawn(f); }
        None => { std::thread::spawn(f); }
    }
}

pub fn sleep(time: Duration) {
    match me() {
        Some(Me { world, n: Some(n) }) => {
            let until = world.inner().awake + time;
            world.stop(n, At::Sleeps { until });
        }
        _ => std::thread::sleep(time),
    }
}

/// The clock on the wall, in milliseconds.
pub fn wall() -> i64 {
    me().map_or_else(|| jiff::Timestamp::now().as_millisecond(), |me| me.world.wall())
}

/// Where drafts.json is in this world. Tests that run beside each other have different
/// ones, as some of what drafts.rs knows is one for all of Corvy.
pub fn folder() -> Option<PathBuf> {
    thread_local!(static FOLDER: PathBuf = PathBuf::from(format!("/in-memory/{:?}", std::thread::current().id())));
    me().map(|_| FOLDER.with(PathBuf::clone))
}

pub fn own(shared: &'static Mutex<()>) -> &'static Mutex<()> {
    thread_local!(static OWN: &'static Mutex<()> = Box::leak(Box::default()));
    if me().is_some() { OWN.with(|own| *own) } else { shared }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instant(std::time::Instant);

impl Instant {
    fn in_world(awake: Duration) -> Instant {
        static BEGIN: OnceLock<std::time::Instant> = OnceLock::new();
        Instant(*BEGIN.get_or_init(std::time::Instant::now) + awake)
    }

    /// No two are the same.
    pub fn now() -> Instant {
        let Some(me) = me() else { return Instant(std::time::Instant::now()) };
        let mut inner = me.world.inner();
        inner.awake += Duration::from_nanos(1);
        Instant::in_world(inner.awake)
    }

    pub fn elapsed(&self) -> Duration {
        let now = me().map_or_else(std::time::Instant::now, |me| Instant::in_world(me.world.inner().awake).0);
        now.saturating_duration_since(self.0)
    }
}

// --- locks ------------------------------------------------------------------------

#[derive(Default)]
pub struct Mutex<T>(std::sync::Mutex<T>);

pub struct MutexGuard<'a, T> {
    lock: &'a Mutex<T>,
    /// None only while it is let go.
    guard: Option<std::sync::MutexGuard<'a, T>>,
}

impl<T> Mutex<T> {
    pub const fn new(value: T) -> Mutex<T> {
        Mutex(std::sync::Mutex::new(value))
    }

    fn number(&self) -> usize {
        std::ptr::from_ref(self).cast::<()>() as usize
    }

    #[track_caller]
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        if let Some(Me { world, n }) = me() {
            let lock = self.number();
            if let Some(n) = n {
                // Within another lock nothing is gained by stopping before a free
                // one, unless somebody may stop while holding it.
                let inner = world.inner();
                let stops = inner.fine || inner.held.is_empty() || inner.held.contains(&lock);
                drop(inner);
                if stops {
                    world.stop(n, At::Lock { lock, line: Location::caller().line() });
                }
            }
            assert!(world.inner().held.insert(lock), "this lock is taken");
        }
        self.taken()
    }

    fn taken(&self) -> LockResult<MutexGuard<'_, T>> {
        match self.0.lock() {
            Ok(guard) => Ok(MutexGuard { lock: self, guard: Some(guard) }),
            Err(broken) => Err(PoisonError::new(MutexGuard { lock: self, guard: Some(broken.into_inner()) })),
        }
    }
}

impl<T> Deref for MutexGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.guard.as_ref().expect("it is held")
    }
}

impl<T> DerefMut for MutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.guard.as_mut().expect("it is held")
    }
}

impl<T> Drop for MutexGuard<'_, T> {
    fn drop(&mut self) {
        drop(self.guard.take());
        if let Some(me) = me() {
            me.world.inner().held.remove(&self.lock.number());
        }
    }
}

#[derive(Default)]
pub struct Condvar(std::sync::Condvar);

impl Condvar {
    pub const fn new() -> Condvar {
        Condvar(std::sync::Condvar::new())
    }

    fn number(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    pub fn notify_all(&self) {
        let Some(me) = me() else { return self.0.notify_all() };
        for thread in &mut me.world.inner().threads {
            if let At::Waits { on, woken, .. } = &mut thread.at && *on == self.number() {
                *woken = true;
            }
        }
    }

    /// Says beside the guard whether the time was up.
    pub fn wait_timeout_while<'a, T>(&self, mut guard: MutexGuard<'a, T>, time: Duration, mut still: impl FnMut(&mut T) -> bool) -> LockResult<(MutexGuard<'a, T>, bool)> {
        let Some(Me { world, n: Some(n) }) = me() else {
            let lock = guard.lock;
            let inner = guard.guard.take().expect("it is held");
            return match self.0.wait_timeout_while(inner, time, still) {
                Ok((inner, up)) => Ok((MutexGuard { lock, guard: Some(inner) }, up.timed_out())),
                Err(broken) => { let (inner, up) = broken.into_inner(); Err(PoisonError::new((MutexGuard { lock, guard: Some(inner) }, up.timed_out()))) }
            };
        };
        let until = world.inner().awake + time;
        while still(&mut guard) {
            let mutex = guard.lock;
            drop(guard);
            let up = world.stop(n, At::Waits { on: self.number(), lock: mutex.number(), until, woken: false }) == Go::TimeUp;
            assert!(world.inner().held.insert(mutex.number()), "this lock is taken");
            guard = mutex.taken().unwrap_or_else(|broken| broken.into_inner());
            if up {
                return Ok((guard, true));
            }
        }
        Ok((guard, false))
    }
}

// --- files ------------------------------------------------------------------------

/// What drafts.rs does with files. In a test's world they are in memory, and may be
/// left half written.
pub mod disk {
    use super::*;
    use std::io::{Error, ErrorKind, Result};

    fn world(what: &str) -> Option<Rc<World>> {
        let me = me()?;
        if me.world.inner().fine {
            stop(what);
        }
        Some(me.world)
    }

    fn missing() -> Error {
        Error::from(ErrorKind::NotFound)
    }

    pub fn read(at: &Path) -> Result<Vec<u8>> {
        let Some(me) = me() else { return std::fs::read(at) };
        if me.n.is_some() && me.world.inner().shut {
            return Err(ErrorKind::PermissionDenied.into());
        }
        me.world.inner().files.get(at).cloned().ok_or_else(missing)
    }

    /// Between two tries to read. In a test's world nothing happens meanwhile.
    pub fn sleep(time: Duration) {
        if me().is_none() {
            std::thread::sleep(time);
        }
    }

    pub fn exists(at: &Path) -> Result<bool> {
        let Some(me) = me() else { return std::fs::exists(at) };
        Ok(me.world.inner().files.contains_key(at))
    }

    pub fn whole(new: &Path, bytes: &[u8]) -> Result<()> {
        let Some(it) = world("begins a file") else { return crate::drafts::whole(new, bytes) };
        if it.inner().full {
            it.inner().files.insert(new.into(), vec![]);
            return Err(ErrorKind::StorageFull.into());
        }
        if it.inner().fine {
            it.inner().files.insert(new.into(), bytes[..bytes.len() / 2].into());
            stop("has written half a file");
        }
        it.inner().files.insert(new.into(), bytes.into());
        Ok(())
    }

    pub fn rename(from: PathBuf, to: &Path) -> Result<()> {
        let Some(it) = world("gives a file its name") else { return std::fs::rename(from, to) };
        let mut inner = it.inner();
        let bytes = inner.files.remove(&from).ok_or_else(missing)?;
        inner.files.insert(to.into(), bytes);
        Ok(())
    }

    pub fn copy(from: &Path, to: &Path) -> Result<u64> {
        let Some(it) = world("copies a file") else { return std::fs::copy(from, to) };
        let mut inner = it.inner();
        let bytes = inner.files.get(from).cloned().ok_or_else(missing)?;
        inner.files.insert(to.into(), bytes);
        Ok(0)
    }

    pub fn remove_file(at: &Path) -> Result<()> {
        let Some(me) = me() else { return std::fs::remove_file(at) };
        me.world.inner().files.remove(at).map(|_| ()).ok_or_else(missing)
    }
}
