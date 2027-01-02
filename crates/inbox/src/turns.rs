//! For tests that try every order (outbox/every_order.rs): threads, locks, clocks
//! and a disk that go only as far as the test lets them. A thread stops before it
//! takes a lock, while it waits, and where the test's own code says so (`stop`).
//! Then the test says who goes on, how the clocks stand, or that all of it ends
//! like after a crash. So a run is a list of steps, and the same list gives the
//! same run. Everywhere else, in every other test too, these are the ones of std.
//!
//! Threads belong to programs. Each program can end by itself, and then it lets go of
//! the files it had locked. What programs share is only the disk and these locks. If a
//! thread has just used one of them and uses one again, others may come in between.

use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::ops::{Deref, DerefMut};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe, Location};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{LockResult, PoisonError};
use std::time::Duration;

use crate::sender::{real, For};

/// Where a thread stands.
#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Begins,
    Runs,
    /// Before a lock. `line`: of the code that wants it.
    Lock { lock: usize, line: u32 },
    Waits { on: usize, lock: usize, until: Duration, woken: bool },
    Sleeps { until: Duration },
    /// Waits until it can have this file.
    File { at: PathBuf, how: For },
    /// Waits until another program writes something down. `seen`: how often they had,
    /// and how often something else had happened that it would find if it looked.
    Hears { seen: u64, else_: u64 },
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
    program: usize,
    /// It has used something that other programs use since it last stopped.
    shares: bool,
    /// It has looked at all that is written down since then, and may go by that.
    read: bool,
    /// None while it runs, and when it is gone.
    thread: Option<Thread>,
    yields: *const Yielder<Go, ()>,
}

#[derive(Default)]
struct Inner {
    threads: Vec<Turns>,
    /// Lock → which program has it.
    held: BTreeMap<usize, usize>,
    /// Files that are locked: which, by which program, how, and a number.
    locked: Vec<(PathBuf, usize, For, usize)>,
    locks: usize,
    /// How often each program has written something down, and locked a file.
    wrote: BTreeMap<usize, [u64; 2]>,
    /// How often something couldn't be read or written.
    failed: u64,
    /// The clock that stands still while the Mac sleeps, and the one on the wall.
    awake: Duration,
    wall: Duration,
    files: BTreeMap<PathBuf, Vec<u8>>,
    /// What lies beside the bridges (handed.rs).
    notes: BTreeMap<PathBuf, String>,
    /// Nothing can be written down.
    full: bool,
    /// No thread can read what is written down. The test itself can.
    shut: bool,
    /// How many files have broken, and whether nobody has found that out yet.
    broken: u32,
    unknown: bool,
    /// Who was at one when it broke, by the number of their lock, and which one that was.
    late: Option<(usize, u32)>,
    /// Stops in the middle of writing something down as well.
    fine: bool,
    panicked: Option<String>,
}

pub struct World(RefCell<Inner>);

#[derive(Clone)]
struct Me {
    world: Rc<World>,
    program: usize,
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
        as_one(Me { world: self.clone(), program: 0, n: None }, f)
    }

    /// A thread that stands before its first step.
    pub fn spawn(self: &Rc<Self>, program: usize, f: impl FnOnce() + 'static) -> usize {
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
        self.inner().threads.push(Turns { at: At::Begins, program, shares: false, read: false, thread: Some(thread), yields: std::ptr::null() });
        n
    }

    /// Lets one thread go on until it stops again, and nobody else.
    pub fn step(self: &Rc<Self>, n: usize, go: Go) {
        let (mut thread, program) = {
            let mut inner = self.inner();
            if let (At::Waits { until, .. } | At::Sleeps { until }, Go::TimeUp) = (&inner.threads[n].at, go) {
                let left = until.saturating_sub(inner.awake);
                (inner.awake, inner.wall) = (inner.awake + left, inner.wall + left);
            }
            (inner.threads[n].at, inner.threads[n].read) = (At::Runs, false);
            (inner.threads[n].thread.take().expect("it stands somewhere"), inner.threads[n].program)
        };
        let ended = as_one(Me { world: self.clone(), program, n: Some(n) }, || matches!(thread.resume(go), CoroutineResult::Return(())));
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

    /// Whether it looked at all that is written down in its last step.
    pub fn has_read(&self, n: usize) -> bool {
        self.inner().threads[n].read
    }

    /// Whether this one could go on now, if it were its turn.
    pub fn can(&self, n: usize) -> bool {
        let inner = self.inner();
        match &inner.threads[n].at {
            At::Lock { lock, .. } => !inner.held.contains_key(lock),
            At::Waits { lock, woken, .. } => *woken && !inner.held.contains_key(lock),
            At::File { at, how } => inner.is_free(at, *how),
            At::Hears { seen, .. } => inner.others_did(inner.threads[n].program)[0] > *seen,
            At::Begins | At::Does(_) => true,
            At::Sleeps { .. } | At::Runs | At::Gone => false,
        }
    }

    /// Whether the time could be up for this one now.
    pub fn may_be_up(&self, n: usize) -> bool {
        let inner = self.inner();
        match &inner.threads[n].at {
            At::Waits { lock, woken, .. } => !woken && !inner.held.contains_key(lock),
            At::Sleeps { .. } => true,
            // Now and then it looks by itself.
            At::Hears { else_, .. } => inner.others_did(inner.threads[n].program)[1] + inner.failed > *else_,
            _ => false,
        }
    }

    /// Nobody holds a lock in this program.
    pub fn is_free(&self, program: usize) -> bool {
        self.inner().held.values().all(|by| *by != program)
    }

    /// Which files are locked, and by which program.
    pub fn locked(&self) -> Vec<(PathBuf, usize)> {
        self.inner().locked.iter().map(|(at, by, ..)| (at.clone(), *by)).collect()
    }

    pub fn panicked(&self) -> Option<String> {
        self.inner().panicked.clone()
    }

    /// This program is gone: no thread of it does anything any more. What it wrote stays.
    pub fn crash(self: &Rc<Self>, program: usize) {
        let mine = |n: &usize| self.inner().threads[*n].program == program;
        for n in (0..self.many()).filter(mine).collect::<Vec<_>>() {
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
        inner.held.retain(|_, by| *by != program);
        inner.locked.retain(|(_, by, ..)| *by != program);
        if inner.threads.iter().all(|thread| thread.at == At::Gone) {
            inner.threads.clear();
        }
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

    pub fn file(&self, at: &str) -> Vec<u8> {
        self.inner().files.get(Path::new(at)).cloned().unwrap_or_default()
    }

    pub fn full(&self, full: bool) {
        self.inner().full = full;
    }

    pub fn shut(&self, shut: bool) {
        self.inner().shut = shut;
    }

    /// What is written down is broken, and nothing of it can be read any more. The first
    /// who wants to finds that out, and another file takes its place.
    pub fn spoils(&self) {
        let mut inner = self.inner();
        if inner.is_late().is_none() {
            let n = inner.broken + 1;
            inner.late = inner.locked.iter().find(|(at, ..)| at == Path::new(SHELF)).map(|(.., lock)| (*lock, n));
        }
        (inner.broken, inner.unknown) = (inner.broken + 1, true);
        shelf::begins_anew(&mut inner.files);
    }

    /// How many files have broken; whether nobody knows that yet, and whether somebody is
    /// still at a broken one.
    pub fn broken(&self) -> (u32, bool, bool) {
        let inner = self.inner();
        (inner.broken, inner.unknown, inner.is_late().is_some())
    }

    /// This thread stands at `at` until the test lets it go on.
    fn stop(&self, n: usize, at: At) -> Go {
        let yields = {
            let mut inner = self.inner();
            (inner.threads[n].at, inner.threads[n].shares) = (at, false);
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

impl Inner {
    /// Which program is still at a file that broke meanwhile, and at which one.
    fn is_late(&self) -> Option<(usize, u32)> {
        let (lock, file) = self.late?;
        self.locked.iter().find(|(.., n)| *n == lock).map(|(_, program, ..)| (*program, file))
    }

    /// Whether somebody could have this file now.
    fn is_free(&self, at: &Path, how: For) -> bool {
        self.locked.iter().all(|(file, _, by, _)| file != at || (how == For::All && *by == For::All))
    }

    fn others_did(&self, program: usize) -> [u64; 2] {
        [0, 1].map(|what| self.wrote.iter().filter(|(by, _)| **by != program).map(|(_, times)| times[what]).sum())
    }
}

impl Me {
    /// It uses something now that other programs use, too.
    fn shares(&self, what: &str) {
        let Some(n) = self.n else { return };
        if self.world.inner().threads[n].shares {
            self.world.stop(n, At::Does(what.into()));
        }
        self.world.inner().threads[n].shares = true;
    }
}

/// The test's own code stands here, and hears what the test chose.
pub fn stop(what: impl Into<String>) -> usize {
    match me() {
        Some(Me { world, n: Some(n), .. }) => match world.stop(n, At::Does(what.into())) {
            Go::On(choice) => choice,
            _ => 0,
        },
        _ => 0,
    }
}

pub fn spawn(f: impl FnOnce() + Send + 'static) {
    match me() {
        Some(me) => { me.world.spawn(me.program, f); }
        None => { std::thread::spawn(f); }
    }
}

pub fn sleep(time: Duration) {
    match me() {
        Some(Me { world, n: Some(n), .. }) => {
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

/// Where outbox.sqlite is in this world.
pub const SHELF: &str = "/in-memory/outbox.sqlite";

/// The clock that stands still while the Mac sleeps. `new`: no two are the same.
pub fn awake(new: bool) -> Option<Duration> {
    let me = me()?;
    let mut inner = me.world.inner();
    if new {
        inner.awake += Duration::from_nanos(1);
    }
    Some(inner.awake)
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
        if let Some(Me { world, n, program }) = me() {
            let lock = self.number();
            if let Some(n) = n {
                // Within another lock nothing is gained by stopping before a free
                // one, unless somebody may stop while holding it.
                let inner = world.inner();
                let stops = inner.fine || inner.held.values().all(|by| *by != program) || inner.held.contains_key(&lock);
                drop(inner);
                if stops {
                    world.stop(n, At::Lock { lock, line: Location::caller().line() });
                }
            }
            assert!(world.inner().held.insert(lock, program).is_none(), "this lock is taken");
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
        let Some(Me { world, n: Some(n), program }) = me() else {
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
            assert!(world.inner().held.insert(mutex.number(), program).is_none(), "this lock is taken");
            guard = mutex.taken().unwrap_or_else(|broken| broken.into_inner());
            if up {
                return Ok((guard, true));
            }
        }
        Ok((guard, false))
    }
}

// --- locked files -------------------------------------------------------------------

/// Held as long as this is there, or until its program ends.
pub enum Lock {
    Real(#[expect(dead_code, reason = "it is let go with this")] real::Held),
    MadeUp(usize),
}

pub fn lock(at: &Path, how: For, waits: bool) -> io::Result<Option<Lock>> {
    let Some(me) = me() else { return Ok(real::lock(at, how, waits)?.map(Lock::Real)) };
    Ok(me.locks(at, how, waits, "turns to a lock"))
}

impl Me {
    /// The test itself needs none.
    fn locks(&self, at: &Path, how: For, waits: bool, what: &str) -> Option<Lock> {
        self.shares(what);
        let (world, n) = (&self.world, self.n?);
        if !world.inner().is_free(at, how) {
            if !waits {
                return None;
            }
            world.stop(n, At::File { at: at.into(), how });
            world.inner().threads[n].shares = true;
        }
        let mut inner = world.inner();
        inner.locks += 1;
        let number = inner.locks;
        inner.locked.push((at.into(), self.program, how, number));
        if at != Path::new(SHELF) {
            inner.wrote.entry(self.program).or_default()[1] += 1;
        }
        Some(Lock::MadeUp(number))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let (Lock::MadeUp(number), Some(me)) = (self, me()) {
            me.world.inner().locked.retain(|(.., n)| n != number);
        }
    }
}

/// Writes this behind what is in the file. That changes nothing for anybody who doesn't
/// have the file's lock alone, so nobody has to come in between.
pub fn add(at: &Path, what: &str) -> io::Result<()> {
    let Some(me) = me() else { return real::add(at, what) };
    me.world.inner().notes.entry(at.into()).or_default().push_str(what);
    Ok(())
}

pub fn empty(at: &Path) -> io::Result<()> {
    let Some(me) = me() else { return real::empty(at) };
    me.world.inner().notes.remove(at);
    Ok(())
}

pub fn read(at: &Path) -> io::Result<Vec<u8>> {
    let Some(me) = me() else { return real::read(at) };
    Ok(me.world.inner().notes.get(at).cloned().unwrap_or_default().into())
}

// --- what is written down -----------------------------------------------------------

/// shelf.rs in a test's world: in memory, and nobody may be able to read or to
/// write it. What SQLite sees to itself is taken for granted: a change is there as a
/// whole or not at all, only one program changes something at a time, and whoever only
/// reads finds it as it was before.
pub mod shelf {
    use super::*;
    use crate::programs::{ended, who, May, Program};
    use crate::shelf::{Heard, Known, Lies};
    use anyhow::{bail, Result};
    use serde::{Deserialize, Serialize};

    #[derive(Default, Serialize, Deserialize)]
    struct All {
        chats: BTreeMap<String, Lies>,
        over: BTreeMap<String, Known>,
        heard: BTreeMap<String, Heard>,
        programs: Vec<Program>,
        /// What was sent anew and has to leave its chat.
        leaves: BTreeSet<String>,
    }

    pub fn is_there() -> bool {
        me().is_some()
    }

    const TURNS: &str = "turns to what is written down";

    fn what_lies(me: &Me, at: &Path) -> Result<All> {
        if me.n.is_some() && me.world.inner().shut {
            me.world.inner().failed += 1;
            bail!("it can't be read");
        }
        if me.n.is_some() && std::mem::take(&mut me.world.inner().unknown) {
            me.world.inner().failed += 1;
            me.wrote(); // the others hear of the new one
            bail!("it is broken");
        }
        Ok(me.world.inner().files.get(at).map(|bytes| serde_json::from_slice(bytes)).transpose()?.unwrap_or_default())
    }

    /// The user lets the same programs in again.
    pub fn begins_anew(files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for lies in files.values_mut() {
            let All { programs, .. } = serde_json::from_slice(lies).unwrap();
            *lies = serde_json::to_vec(&All { programs, ..Default::default() }).unwrap();
        }
    }

    /// In the how manieth file all of this lies.
    pub fn file() -> u32 {
        let me = me().expect("it is a world");
        let inner = me.world.inner();
        inner.is_late().filter(|(program, _)| *program == me.program).map_or(inner.broken + 1, |(_, file)| file)
    }

    /// Whoever was at a file when it broke has changed nothing in the one that took its
    /// place, and hears so if that is there already.
    fn is_late(me: &Me) -> Result<bool> {
        let mut inner = me.world.inner();
        let late = inner.is_late().is_some();
        if late && !inner.unknown {
            inner.failed += 1;
            bail!("another one has taken its place");
        }
        Ok(late)
    }

    pub fn all(at: &Path) -> Result<Vec<(String, Lies)>> {
        let me = me().expect("it is a world");
        me.shares(TURNS);
        let all = what_lies(&me, at)?;
        if let Some(n) = me.n {
            me.world.inner().threads[n].read = true;
        }
        Ok(all.chats.into_iter().filter(|(_, lies)| !lies.outs.is_empty() || !lies.field.text.is_empty()).collect())
    }

    pub fn change<T>(at: &Path, chat: &str, asked: &[&str], how: impl FnOnce(&mut Lies) -> T) -> Result<T> {
        in_one_step(at, |all| {
            let (done, changed) = all.changes(chat, asked, how);
            (Ok(done), changed)
        })
    }

    /// `f` also says whether it has changed anything.
    fn in_one_step<T>(at: &Path, f: impl FnOnce(&mut All) -> (Result<T>, bool)) -> Result<T> {
        let me = me().expect("it is a world");
        let _alone = me.locks(at, For::One, true, TURNS);
        let mut all = what_lies(&me, at)?;
        let (done, changed) = f(&mut all);
        if me.world.inner().fine {
            stop("writes it down");
        }
        if !is_late(&me)? && changed {
            if me.world.inner().full {
                me.world.inner().failed += 1;
                bail!("the disk is full");
            }
            me.world.inner().files.insert(at.into(), serde_json::to_vec(&all)?);
            me.wrote();
        }
        done
    }

    pub fn change_for<T>(at: &Path, key: &str, chat: &str, id: &str, how: impl FnOnce(&mut Lies, &Program) -> T) -> Result<Option<(T, Option<Heard>)>> {
        in_one_step(at, |all| {
            let Some(program) = all.may(key) else { return (Ok(None), false) };
            let (done, changed) = all.changes(chat, &[id], |lies| how(lies, &program));
            (Ok(Some((done, all.heard.get(id).cloned()))), changed)
        })
    }

    pub fn programs<T>(at: &Path, how: impl FnOnce(&mut Vec<Program>) -> T) -> Result<T> {
        in_one_step(at, |all| {
            let before = all.programs.clone();
            let done = how(&mut all.programs);
            for by in ended(&before, &all.programs) {
                for chat in all.chats.keys().cloned().collect::<Vec<_>>() {
                    all.changes(&chat, &[], |lies| lies.ends(&by));
                }
            }
            let changed = all.programs != before;
            (Ok(done), changed)
        })
    }

    pub fn news(at: &Path, key: &str) -> Result<Option<Vec<(String, Heard)>>> {
        in_one_step(at, |all| {
            let new = |by: String| all.heard.iter().filter(|(_, heard)| heard.by == by && heard.v > heard.seen).map(|(id, heard)| (id.clone(), heard.clone())).collect();
            (Ok(all.may(key).map(|program| new(who(&program.name)))), false)
        })
    }

    pub fn heard(at: &Path, id: &str) -> Result<Option<Heard>> {
        in_one_step(at, |all| (Ok(all.heard.get(id).cloned()), false))
    }

    /// For the test itself: what the programs hear, whoever is at it.
    pub fn all_heard(at: &Path) -> BTreeMap<String, Heard> {
        what_lies(&me().expect("it is a world"), at).unwrap().heard
    }

    /// For the test itself: what has to leave its chat since something else was sent for it.
    pub fn leaves(at: &Path) -> BTreeSet<String> {
        what_lies(&me().expect("it is a world"), at).unwrap().leaves
    }

    impl All {
        fn may(&self, key: &str) -> Option<Program> {
            self.programs.iter().find(|p| p.key == key && p.may == May::Yes).cloned()
        }

        /// Says whether anything is different now, too.
        fn changes<T>(&mut self, chat: &str, asked: &[&str], how: impl FnOnce(&mut Lies) -> T) -> (T, bool) {
            let all = self;
            let mut before = all.chats.remove(chat).unwrap_or_default();
            before.went.retain(|out| out.event.as_ref().is_some_and(|(_, when)| when.elapsed() < crate::outbox::RECENT));
            let waits = |id: &str| all.chats.values().chain([&before]).flat_map(|lies| &lies.outs).any(|o| o.id == id).then_some(Known::Waits);
            let known = asked.iter().filter_map(|id| Some((id.to_string(), waits(id).or_else(|| all.over.get(*id).cloned())?))).collect();
            let heard: BTreeMap<_, _> = asked.iter().filter_map(|id| Some((id.to_string(), all.heard.get(*id)?.clone()))).collect();
            let mut lies = Lies { known, heard: heard.clone(), ..before.clone() };
            let done = how(&mut lies);
            let back: Vec<_> = lies.back(&before).cloned().collect();
            all.leaves.extend(lies.newly(&before).filter_map(|out| out.replaces.clone()));
            let said = lies.said(&before);
            (lies.known, lies.had) = Default::default();
            let theirs: Vec<_> = std::mem::take(&mut lies.heard).into_iter().filter(|(id, now)| heard.get(id) != Some(now)).collect();
            if lies == before && theirs.is_empty() && back.is_empty() {
                all.chats.insert(chat.into(), lies);
                return (done, false);
            }
            for (id, is) in said {
                let out = lies.outs.iter().chain(&lies.went).chain(&back).find(|o| o.id == id).expect("it is one of these");
                let by = who(out.by.as_deref().unwrap_or_default());
                let new = Heard { by, chat: chat.into(), sum: out.sum.clone(), v: 0, is: Default::default(), seen: 0, leaves: None };
                all.says(&id, new, is);
            }
            for (id, now) in theirs {
                if !all.heard.contains_key(&id) {
                    all.over.insert(id.clone(), Known::Back);
                }
                all.says(&id, Heard { is: Default::default(), ..now.clone() }, now.is.clone());
                all.heard.entry(id).and_modify(|heard| heard.leaves = now.leaves);
            }
            for out in back {
                all.over.insert(out.id, Known::Back);
            }
            for out in &lies.went {
                all.over.insert(out.id.clone(), Known::Went(out.event.as_ref().map(|(event, _)| event.clone()).unwrap_or_default()));
            }
            lies.outs.iter().for_each(|out| { all.over.remove(&out.id); });
            all.chats.insert(chat.into(), lies);
            (done, true)
        }

        fn says(&mut self, id: &str, new: Heard, is: serde_json::Value) {
            let heard = self.heard.entry(id.into()).or_insert(new);
            if heard.is_new(&is) {
                (heard.is, heard.v) = (is, heard.v + 1);
            }
        }
    }

    impl Me {
        fn wrote(&self) {
            self.world.inner().wrote.entry(self.program).or_default()[0] += 1;
        }
    }

    pub fn alone<T>(at: &Path, f: impl FnOnce() -> T) -> Result<T> {
        let me = me().expect("it is a world");
        let _alone = me.locks(at, For::One, true, TURNS);
        what_lies(&me, at)?;
        let done = f();
        is_late(&me)?;
        Ok(done)
    }

    pub fn stir(at: &Path) -> Result<()> {
        let me = me().expect("it is a world");
        let _alone = me.locks(at, For::One, true, TURNS);
        what_lies(&me, at)?;
        if me.world.inner().full {
            me.world.inner().failed += 1;
            bail!("the disk is full");
        }
        me.wrote();
        Ok(())
    }

    pub fn each_change(mut tell: impl FnMut() -> bool) -> Result<()> {
        let me = me().expect("it is a world");
        loop {
            let [seen, locked] = me.world.inner().others_did(me.program);
            let else_ = locked + me.world.inner().failed;
            if !tell() {
                return Ok(());
            }
            me.world.stop(me.n.expect("the test itself waits for nobody"), At::Hears { seen, else_ });
        }
    }
}
