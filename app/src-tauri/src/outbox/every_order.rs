//! The queue in every order. A plan says what is written and what may go wrong, and
//! how often. Then every order of the steps is gone through, over the code itself: a
//! thread goes on to its next lock, the server takes a message or breaks off, ↩ is
//! pressed, something is taken back or tried again, the index is looked at, time
//! passes, Corvy ends and starts again. What must hold is checked after every single
//! step. Orders that lead to the same state are followed once. Where all are too
//! many, some thousand are drawn at random, the same ones each time.
//!
//! If something breaks, the list of steps is made as short as it gets and printed;
//! `follow` goes through such a list (docs/research/2026-12-31-every-order.md).

use super::*;
use crate::turns::{self, At, Go, World};
use inbox::matrix::{Away, NoAnswer, Refused};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Mutex as Held;

/// What the user writes before pressing ↩.
#[derive(Clone, Copy, Debug)]
struct Written {
    chat: &'static str,
    words: &'static str,
    /// `.mp3` takes no words along, `voice…` is a recording, `broken…` can't be sent.
    files: &'static [&'static str],
    /// The files come only after ↩.
    later: bool,
}

const fn words(chat: &'static str, words: &'static str) -> Written {
    Written { chat, words, files: &[], later: false }
}

const fn files(chat: &'static str, words: &'static str, files: &'static [&'static str]) -> Written {
    Written { chat, words, files, later: false }
}

const fn later(chat: &'static str, words: &'static str, files: &'static [&'static str]) -> Written {
    Written { chat, words, files, later: true }
}

const VOICE: &str = "voice";

/// How often what may happen.
#[derive(Clone, Copy, Default, Debug, Hash)]
struct May {
    /// The server, or making a file ready, goes wrong.
    trouble: u8,
    crash: u8,
    back: u8,
    /// What was taken back into the field goes from there.
    anew: u8,
    again: u8,
    /// Nobody answers for longer than Corvy tries.
    patience: u8,
    sleep: u8,
    /// Tauri calls `post` a second time.
    twice: u8,
    /// The disk is full, and then it isn't any more.
    full: u8,
    /// What is written down can't be read for a while.
    shut: u8,
    quit: u8,
}

#[derive(Clone, Default, Debug)]
struct Plan {
    written: Vec<Written>,
    /// What comes from somewhere else than the window, at the same time as it.
    others: Vec<Written>,
    may: May,
    /// What is written is a draft first.
    typed: bool,
    /// Stops in the middle of writing a file, too.
    fine: bool,
}

/// How a step goes that can go several ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum How {
    Well,
    /// Nobody there: when a file is made ready, or when the message comes.
    Gone,
    /// Breaks off before it has taken it.
    Deaf,
    /// Says no.
    Refuses,
    /// A trouble of its own, before it has taken it.
    Breaks,
    /// Takes it, and the answer gets lost.
    Silent,
    /// Takes it, and then has a trouble of its own.
    Stumbles,
    /// Corvy's own mistake while it makes a file ready.
    Mistake,
}
use How::*;

const HOWS: [How; 8] = [Well, Gone, Deaf, Refuses, Breaks, Silent, Stumbles, Mistake];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Who {
    /// Who sends what waits in this chat.
    To(&'static str),
    /// The window's commands that wait for each other (`inTurn` in outbox.js).
    Window,
    /// Whoever else hands over messages. Nobody does today; the queue can take it.
    Other,
    Index,
    Start,
    End,
}
use Who::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Step {
    Goes(Who, How),
    /// Its pause is over.
    TimeUp(Who),
    /// What is written next stands in the field, and is a draft.
    Type,
    /// ↩
    Press,
    /// Somebody else hands over what they have next.
    Else,
    /// The same call to `post` once more.
    Twice,
    /// The files are here that this one waits for.
    Come(&'static str),
    TakeBack(&'static str),
    Anew,
    Again(&'static str),
    /// The window reads this chat from the index.
    Look(&'static str),
    Patience,
    Sleep,
    Quit,
    /// Corvy ends in this moment and starts again, at once or much later.
    Crash,
    CrashAndLater,
    Full,
    NotFull,
    Shut,
    Open,
}
use Step::*;

/// Names as steps have them, so that a printed list of steps can be pasted into a test.
fn name(of: &str) -> &'static str {
    thread_local!(static NAMES: RefCell<BTreeSet<&'static str>> = RefCell::default());
    NAMES.with_borrow_mut(|names| names.get(of).copied().unwrap_or_else(|| {
        let new: &'static str = Box::leak(of.to_string().into_boxed_str());
        names.insert(new);
        new
    }))
}

// --- the world around the queue ----------------------------------------------------

/// How it stands with a text or a file, for the user.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
enum Stands {
    Typed,
    /// ↩ was pressed, and it isn't handed over yet.
    Pressed,
    Handed,
    /// It is being taken back.
    Leaves,
    Back,
    /// The user went on without it, or was told that it is lost.
    GivenUp,
}

#[derive(Clone, Debug)]
struct Thing {
    chat: &'static str,
    by: Who,
    /// In which order they were written.
    place: usize,
    stands: Stands,
    /// It was taken back, and the user knows that it may have arrived all the same.
    maybe: bool,
    /// What went anew from the field answers something, unlike before.
    answers: bool,
    /// It stood in the field and was a draft when ↩ was pressed.
    draft: bool,
    /// `Run::slept`, when it was written.
    slept: Duration,
}

#[derive(Clone, Hash)]
struct Copied {
    name: &'static str,
    /// The message it goes with.
    with: Option<String>,
    /// What stands beside a recording (`note`).
    maybe: bool,
    went: bool,
}

#[derive(Default)]
struct Street {
    /// What the server has: chat, number, and the names of what is in it.
    got: Vec<(&'static str, String, Vec<String>)>,
    /// What attach.rs has, by number.
    files: BTreeMap<String, Copied>,
    numbers: usize,
    /// chat → what the window heard last, and the number of that.
    window: BTreeMap<String, (u64, Vec<Value>)>,
    full: bool,
    /// Recordings that may have gone, as long as Corvy runs (voice.rs).
    maybe: BTreeSet<String>,
    /// That what is sent can't be written down, or that it is taken back.
    warned: [bool; 2],
    /// Corvy ended although it had warned: what it says then may be old.
    excused: bool,
    things: BTreeMap<&'static str, Thing>,
    /// What was taken back into the field: the chat, the words, a recording.
    field: Vec<(&'static str, &'static str, Option<&'static str>)>,
    /// The first that isn't as it must be.
    wrong: Option<String>,
}

impl Street {
    fn has(&self, name: &str) -> bool {
        self.got.iter().any(|(.., names)| names.iter().any(|n| n == name))
    }

    fn those<'a>(&'a mut self, names: &'a [&'static str]) -> impl Iterator<Item = &'a mut Thing> {
        self.things.iter_mut().filter(|(name, _)| names.contains(name)).map(|(_, thing)| thing)
    }
}

#[derive(Clone, Default)]
struct Everyone(Arc<Held<Street>>);

impl Everyone {
    fn street(&self) -> std::sync::MutexGuard<'_, Street> {
        self.0.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    fn wrong(&self, what: impl Into<String>) {
        self.street().wrong.get_or_insert(what.into());
    }

    fn claim(&self, file: &str, message: &str) -> Result<(), String> {
        match self.street().files.get_mut(file) {
            None => Err("The file isn’t there any more.".into()),
            Some(file) if file.with.as_ref().is_some_and(|with| with != message) => Err("That file is being sent already.".into()),
            Some(file) => { file.with = Some(message.into()); Ok(()) }
        }
    }

    /// As outbox.js does it.
    fn heard(&self, now: &Value) {
        let (chat, n) = (now["chat_id"].as_str().unwrap(), now["n"].as_u64().unwrap());
        let mut street = self.street();
        let last = street.window.entry(chat.into()).or_default();
        if n > last.0 {
            *last = (n, now["out"].as_array().unwrap().clone());
        }
    }
}

fn holds(names: &[&str], out: &Out) -> Value {
    json!({ "body": names.iter().filter(|n| !n.is_empty()).collect::<Vec<_>>(), "answers": out.reply_to })
}

impl Way for Everyone {
    fn pack(&self, _: &str, out: &Out) -> anyhow::Result<Packed> {
        let Some(file) = &out.file else { return Ok(Packed::Whole(holds(&[&out.text], out))) };
        let there = self.street().files.get(&file.id).map(|file| file.name);
        let Some(name) = there else { anyhow::bail!("The file isn’t there any more") };
        match HOWS[turns::stop(format!("makes ready {}", out.id))] {
            Gone => return Err(Away("Corvy’s server isn’t running right now".into()).into()),
            Mistake => std::panic::resume_unwind(Box::new("a mistake")),
            _ => {}
        }
        Ok(match name {
            _ if name.starts_with("broken") => anyhow::bail!("“{name}” is broken"),
            _ if name.ends_with(".mp3") && !out.text.is_empty() => Packed::Apart,
            _ => Packed::Whole(holds(&[&out.text, name], out)),
        })
    }

    /// As Tuwunel does it: each number once, whatever comes with it.
    fn send(&self, chat: &str, content: &Value, id: &str) -> anyhow::Result<String> {
        match HOWS[turns::stop(format!("sends {id}"))] {
            Gone => return Err(Away("Corvy’s server isn’t running right now".into()).into()),
            Deaf => return Err(NoAnswer("broken off".into()).into()),
            Refuses => return Err(Refused(403, "{}".into()).into()),
            Breaks => return Err(Refused(500, "{}".into()).into()),
            _ => {}
        }
        let mut street = self.street();
        if !street.got.iter().any(|(_, known, _)| known == id) {
            let names: Vec<String> = serde_json::from_value(content["body"].clone()).unwrap();
            for n in &names {
                match street.things.get(n.as_str()) {
                    Some(t) if t.maybe => {}
                    Some(t) if t.stands == Stands::Back => { street.wrong.get_or_insert(format!("{n} was taken back and goes out")); }
                    _ if street.has(n) => { street.wrong.get_or_insert(format!("{n} goes twice")); }
                    // Its number is the same as before, so only this tells them apart.
                    Some(t) if n.starts_with(VOICE) && t.answers == content["answers"].is_null() => { street.wrong.get_or_insert(format!("{n} goes as it was before it was taken back")); }
                    _ => {}
                }
            }
            street.got.push((name(chat), id.into(), names));
        }
        drop(street);
        match HOWS[turns::stop(format!("answers {id}"))] {
            Silent => return Err(NoAnswer("broken off".into()).into()),
            Stumbles => return Err(Refused(500, "{}".into()).into()),
            _ => {}
        }
        Ok(format!("${id}"))
    }

    fn still(&self, _: &str, file: &str, message: &str) -> bool {
        self.claim(file, message).is_ok()
    }

    fn done(&self, file: &str, went: bool) {
        // Of all files only a recording outlasts Corvy, if it ends right now.
        if file.starts_with(VOICE) {
            turns::stop(format!("lets go of {file}"));
        }
        let files = &mut self.street().files;
        match files.get_mut(file) {
            Some(file) if file.name.starts_with(VOICE) && !went => file.with = None,
            _ => { files.remove(file); }
        }
    }

    fn note(&self, recording: &str, went: bool) {
        {
            let street = &mut *self.street();
            if !went {
                street.maybe.insert(recording.into());
            }
            // The one is a new name for a file, the other is written: that takes room.
            if let Some(file) = street.files.get_mut(recording) {
                if went { file.went = true } else { file.maybe |= !street.full }
            }
        }
        turns::stop(format!("has noted {recording}"));
    }

    fn tell(&self, what: &Value) {
        if what["trouble"].is_string() {
            self.street().warned[usize::from(what["back"] == true)] = true;
        } else {
            self.heard(what);
        }
    }
}

/// What is in a message: its words, its file, and one it only tells of.
fn names(out: &Value) -> Vec<&'static str> {
    let why = out["failed"].as_str().unwrap_or_default();
    let told = why.split_once('“').and_then(|(_, rest)| rest.split_once('”')).map(|(name, _)| name);
    let all = [out["text"].as_str(), out["file"]["name"].as_str(), told].into_iter().flatten();
    all.filter(|n| !n.is_empty()).map(name).collect()
}

// --- one run -------------------------------------------------------------------------

struct Run<'a> {
    plan: &'a Plan,
    /// What may still happen.
    may: May,
    world: Rc<World>,
    everyone: Everyone,
    outbox: Arc<Held<Option<Arc<Outbox>>>>,
    who: BTreeMap<Who, usize>,
    /// What each thread has seen and could still go by.
    seen: BTreeMap<Who, u64>,
    /// What each sender took last.
    mine: BTreeMap<Who, Out>,
    /// `did`, when it began to wait.
    waits: BTreeMap<Who, u32>,
    /// What just met nobody, and has to wait a moment.
    met_nobody: BTreeMap<Who, String>,
    /// What is on the disk, as far as the plan has trouble with it.
    written: Vec<u8>,
    /// The line in outbox.rs from which a sender begins anew.
    next: u32,
    works: BTreeSet<&'static str>,
    pressed: usize,
    others: usize,
    typed: bool,
    /// Those that wait for files.
    places: BTreeMap<&'static str, (Written, i64)>,
    /// What the window called last, if that was `post`.
    last: Option<(&'static str, Vec<Out>, Option<&'static str>)>,
    count: usize,
    full: bool,
    shut: bool,
    /// How long the Mac slept or Corvy was closed, all in all.
    slept: Duration,
    /// How often the user did something in a chat.
    did: BTreeMap<&'static str, u32>,
    /// The user has pressed it, and has seen what they saw then.
    waits_to_take_back: bool,
    /// `standing`, when it could last be seen.
    stood: BTreeMap<&'static str, bool>,
    steps: Vec<Step>,
}

/// The messages of a chat, and which ↩ or Try again put each of them there.
type Waiting = Vec<(String, Option<Instant>)>;

impl<'a> Run<'a> {
    fn new(plan: &'a Plan) -> Run<'a> {
        let mut run = Run {
            plan,
            may: plan.may,
            world: World::new(plan.fine),
            everyone: Default::default(),
            outbox: Default::default(),
            who: Default::default(),
            seen: Default::default(),
            mine: Default::default(),
            waits: Default::default(),
            met_nobody: Default::default(),
            written: vec![],
            next: 0,
            works: Default::default(),
            pressed: 0,
            others: 0,
            typed: false,
            places: Default::default(),
            last: None,
            count: 0,
            full: false,
            shut: false,
            slept: Duration::ZERO,
            did: Default::default(),
            waits_to_take_back: false,
            stood: Default::default(),
            steps: vec![],
        };
        run.start();
        while run.who.contains_key(&Start) {
            run.goes(Start, Go::On(0));
        }
        run
    }

    fn outbox(&self) -> Option<Arc<Outbox>> {
        self.outbox.lock().unwrap().clone()
    }

    /// Looks into the queue. None until it is open, and while a thread stands in the
    /// middle of changing it.
    fn look<T>(&self, f: impl FnOnce(&BTreeMap<String, Chat>) -> T) -> Option<T> {
        let outbox = self.outbox()?;
        self.world.is_free().then(|| self.world.within(|| f(&outbox.lock())))
    }

    /// As the app does it when it starts.
    fn start(&mut self) {
        let (everyone, slot) = (self.everyone.clone(), self.outbox.clone());
        self.sets_out(Start, move || {
            let outbox = Outbox::open(drafts::path(), Box::new(everyone.clone()), PACE);
            *slot.lock().unwrap() = Some(outbox.clone());
            outbox.all().iter().for_each(|now| everyone.heard(now));
            outbox.start();
        });
    }

    fn sets_out(&mut self, who: Who, f: impl FnOnce() + Send + 'static) {
        self.who.insert(who, self.world.spawn(f));
        self.seen.insert(who, 0);
        self.goes(who, Go::On(0));
    }

    /// One thread goes on until it stops again. What it did before a lock without
    /// changing anything is no step of its own: it takes that lock, too.
    fn goes(&mut self, who: Who, go: Go) {
        let n = self.who[&who];
        let changes = matches!(self.world.at(n), At::Lock { .. } | At::Waits { .. });
        self.goes_once(who, go);
        if !changes && !(self.waits_to_take_back && who == Window) && self.who.contains_key(&who) && matches!(self.world.at(n), At::Lock { .. }) && self.world.can(n) {
            self.goes_once(who, Go::On(0));
        }
    }

    fn goes_once(&mut self, who: Who, go: Go) {
        let n = self.who[&who];
        let (from, many) = (self.world.at(n), self.world.many());
        let before = if matches!(who, To(_)) { None } else { self.look(|chats| self.mark_of(chats)) };
        let stood = matches!(who, Window | Other).then(|| self.waiting()).flatten();
        self.world.step(n, go);
        if let (Some(stood), Some(stands)) = (stood, self.waiting()) {
            // What is out in this moment can't be taken back, and that is what it says then.
            for (chat, id) in stood.iter().flat_map(|(chat, outs)| outs.iter().map(move |(id, _)| (chat, id))) {
                let out = self.who.get(&To(name(chat))).is_some_and(|n| matches!(self.world.at(*n), At::Does(what) if what == format!("sends {id}") || what == format!("answers {id}")));
                if out && stands[chat].iter().all(|(there, _)| there != id) {
                    self.everyone.wrong(format!("{id} is taken back while it goes out"));
                }
            }
            for chat in stands.iter().filter(|(chat, outs)| stood.get(*chat) != Some(outs)).map(|(chat, _)| chat) {
                *self.did.entry(name(chat)).or_default() += 1;
            }
        }
        if let To(chat) = who {
            // Once a sender has begun anew, it knows only the message it took, and how
            // its steps went since.
            if matches!(from, At::Lock { line, .. } if line == self.next) {
                // How old it was in that moment counts, too.
                let mine = self.look(|chats| chats.get(chat).and_then(next).map(|o| (mark_of_out(o), o.clone()))).flatten();
                self.seen.insert(who, mine.as_ref().map_or(0, |(mark, _)| *mark));
                mine.map(|(_, mine)| self.mine.insert(who, mine));
            } else {
                self.has_seen(who, (label(&from), format!("{go:?}")));
            }
            self.pauses(who, chat, &from, go);
        } else {
            self.met_nobody.clear();
            self.has_seen(who, (label(&from), before));
        }
        let works = self.look(|chats| chats.iter().filter(|(_, c)| c.works).map(|(chat, _)| name(chat)).collect::<BTreeSet<_>>());
        for n in many..self.world.many() {
            // A new sender, for the chat that has one since this step.
            match works.iter().flatten().find(|chat| !self.works.contains(*chat) && !self.who.contains_key(&To(chat))) {
                Some(chat) => {
                    self.seen.insert(To(chat), 0);
                    self.who.insert(To(chat), n);
                    self.world.step(n, Go::On(0));
                    let At::Lock { line, .. } = self.world.at(n) else { unreachable!() };
                    self.next = line;
                }
                None => self.everyone.wrong("two send in the same chat"),
            }
        }
        self.works = works.unwrap_or_else(|| std::mem::take(&mut self.works));
        if self.world.at(n) == At::Gone {
            self.who.remove(&who);
            self.seen.remove(&who);
            self.mine.remove(&who);
            self.waits.remove(&who);
        }
        if let Some(why) = self.world.panicked() {
            self.everyone.wrong(format!("a thread panicked: {why}"));
        }
    }

    fn did(&self, chat: &str) -> u32 {
        self.did.get(chat).copied().unwrap_or_default()
    }

    fn waiting(&self) -> Option<BTreeMap<String, Waiting>> {
        self.look(|chats| chats.iter().map(|(chat, c)| (chat.clone(), c.outs.iter().map(|o| (o.id.clone(), o.since)).collect())).collect())
    }

    /// Who meets nobody waits a moment, as long as there is hope, and goes on at once
    /// when the user does something.
    fn pauses(&mut self, who: Who, chat: &str, from: &At, go: Go) {
        let how = if let Go::On(how) = go { HOWS[how] } else { Well };
        let wrong = match (from, self.world.at(self.who[&who])) {
            (At::Waits { .. }, At::Waits { .. }) => {
                (Some(self.did(chat)) != self.waits.get(&who).copied()).then_some("goes on waiting, although the user did something")
            }
            (_, At::Waits { .. }) => {
                self.met_nobody.remove(&who);
                let new = |o: &Out| o.failed.is_none() && o.since.is_some_and(|s| s.elapsed() < PACE.patience);
                let hope = self.look(|chats| chats[chat].outs.iter().any(new)).unwrap();
                self.waits.insert(who, self.did(chat));
                (!hope).then_some("doesn't give up, although it has been long enough")
            }
            (At::Does(what), _) if matches!(how, Gone | Deaf | Silent) => {
                // If it was taken back meanwhile and sent anew, the new ↩ gets its try at once.
                let mine = &self.mine[&who];
                if self.look(|chats| chats[chat].outs.iter().any(|o| o.id == mine.id && o.since == mine.since)) != Some(false) {
                    self.met_nobody.insert(who, what.split(' ').next_back().unwrap_or_default().into());
                }
                None
            }
            (_, At::Does(what)) => self.met_nobody.remove(&who).filter(|id| what.split(' ').next_back() == Some(id)).map(|_| "tries again without a pause"),
            _ => None,
        };
        if let Some(why) = wrong {
            self.everyone.wrong(format!("who sends in {chat} {why}"));
        }
        // It goes out in this moment. By now the user may have said it elsewhere.
        if let (At::Lock { .. }, At::Does(what)) = (from, self.world.at(self.who[&who])) && let Some(id) = what.strip_prefix("sends ") {
            let mine = self.look(|chats| chats[chat].outs.iter().find(|o| o.id == id).map(|o| names(&json!(o)))).flatten().unwrap_or_default();
            let late = self.everyone.street().those(&mine).any(|t| self.slept - t.slept >= PACE.young);
            if late {
                self.everyone.wrong(format!("{id} goes by itself, long after ↩"));
            }
        }
    }

    fn has_seen(&mut self, who: Who, what: impl Hash) {
        let seen = mark((self.seen.get(&who), what));
        self.seen.insert(who, seen);
    }

    // --- what may happen next ---

    /// If nothing else happens, these do.
    fn on_their_way(&self) -> Vec<Step> {
        let go = self.who.iter().filter(|(_, n)| self.world.can(**n)).map(|(who, _)| Goes(*who, Well));
        let up = self.who.iter().filter(|(_, n)| self.world.may_be_up(**n)).map(|(who, _)| TimeUp(*who));
        go.chain(up).collect()
    }

    fn may(&self) -> Vec<Step> {
        let mut steps = self.on_their_way();
        let may = &self.may;
        for (who, &n) in self.who.iter().filter(|_| may.trouble > 0) {
            let At::Does(what) = self.world.at(n) else { continue };
            let ways: &[How] = match what.split(' ').next() {
                Some("makes") => &[Gone, Mistake],
                Some("sends") => &[Gone, Deaf, Refuses, Breaks],
                Some("answers") => &[Silent, Stumbles],
                _ => &[],
            };
            steps.extend(ways.iter().map(|how| Goes(*who, *how)));
        }
        if may.crash > 0 {
            steps.extend([Crash, CrashAndLater]);
        }
        if self.outbox().is_none() {
            return steps;
        }
        let street = self.everyone.street();
        let shown = || street.window.values().flat_map(|(_, outs)| outs).map(|o| (name(o["id"].as_str().unwrap()), o));
        if !self.who.contains_key(&Window) {
            if let Some(next) = self.plan.written.get(self.pressed) {
                let types = self.plan.typed && !self.typed && !next.words.is_empty();
                if !types {
                    steps.push(Press);
                } else if street.field.is_empty() {
                    steps.push(Type);
                }
            }
            if may.twice > 0 && self.last.is_some() {
                steps.push(Twice);
            }
            steps.extend(self.places.keys().filter(|id| shown().any(|(there, _)| there == **id)).map(|id| Come(id)));
            if may.back > 0 {
                steps.extend(shown().filter(|(_, o)| o["event_id"].is_null()).map(|(id, _)| TakeBack(id)));
            }
            // There is only one field.
            if may.anew > 0 && !street.field.is_empty() && !self.typed {
                steps.push(Anew);
            }
            if may.again > 0 {
                steps.extend(shown().filter(|(_, o)| o["failed"].is_string() && o["lost"] != true).map(|(id, _)| Again(id)));
            }
        }
        if !self.who.contains_key(&Other) && self.others < self.plan.others.len() {
            steps.push(Else);
        }
        if may.quit > 0 {
            steps.push(Quit);
        }
        if self.full {
            steps.push(NotFull);
        } else if may.full > 0 {
            steps.push(Full);
        }
        if self.shut {
            steps.push(Open);
        } else if may.shut > 0 {
            steps.push(Shut);
        }
        drop(street);
        if (may.patience > 0 || may.sleep > 0) && self.look(|chats| chats.values().flat_map(|c| &c.outs).any(|o| o.failed.is_none())).unwrap_or(false) {
            steps.extend([(may.patience, Patience), (may.sleep, Sleep)].into_iter().filter(|(may, _)| *may > 0).map(|(_, step)| step));
        }
        if !self.who.contains_key(&Index) {
            steps.extend(self.unseen().into_iter().map(Look));
        }
        steps
    }

    /// Chats of which the server has something that still stands in the queue.
    fn unseen(&self) -> BTreeSet<&'static str> {
        let street = self.everyone.street();
        let waits = |chats: &BTreeMap<String, Chat>, chat: &str, id: &str| chats.get(chat).is_some_and(|c| c.place(id).is_some());
        self.look(|chats| street.got.iter().filter(|(chat, id, _)| waits(chats, chat, id)).map(|(chat, ..)| *chat).collect()).unwrap_or_default()
    }

    // --- a step ---

    fn take(&mut self, step: Step) {
        let (got, before) = (self.everyone.street().got.len(), self.standing().unwrap_or_else(|| self.stood.clone()));
        let again = self.tries_again(step);
        self.does(step);
        self.stood = self.standing().unwrap_or_else(|| before.clone());
        if again {
            self.tried_again(&before);
        } else if self.everyone.street().excused {
            // The disk was full when it was given up, and Corvy ended all the same.
        } else if let Some(n) = before.iter().find(|(n, failed)| **failed && self.stood.get(*n) == Some(&false)).map(|(n, _)| n) {
            self.everyone.wrong(format!("{n} was said to be not sent, and goes all the same"));
        }
        self.came_in_order(got, &before);
        if !(matches!(step, Crash | CrashAndLater) && self.everyone.street().excused) {
            self.was_tried_long_enough(&before);
        }
        self.check();
    }

    /// Without looking whether everything is as it must be: it was, the last time.
    fn takes_as_before(&mut self, step: Step) {
        if self.plan.may.again == 0 && !self.plan.fine {
            return self.does(step);
        }
        let (before, again) = (std::mem::take(&mut self.stood), self.tries_again(step));
        self.does(step);
        self.stood = self.standing().unwrap_or_else(|| before.clone());
        if again {
            self.tried_again(&before);
        }
    }

    /// The window is at it, and what it does last is that.
    fn tries_again(&self, step: Step) -> bool {
        let did = || self.steps.iter().rev().find(|s| matches!(s, Press | Twice | Come(_) | TakeBack(_) | Anew | Type | Again(_)));
        matches!(step, Again(_)) || (matches!(step, Goes(Window, _)) && matches!(did(), Some(Again(_))))
    }

    fn does(&mut self, step: Step) {
        self.goes_through(step);
        if self.plan.may.full + self.plan.may.shut == 0 || !self.world.is_free() {
            return;
        }
        let written = self.world.file(&self.world.within(drafts::path));
        if written != self.written {
            // It could be written down after all: what was said about that is over.
            self.written = written;
            let waits = !self.world.within(|| drafts::queued(&drafts::path())).unwrap().is_empty();
            let warned = &mut self.everyone.street().warned;
            *warned = [warned[0] && !waits, false];
        }
    }

    fn goes_through(&mut self, step: Step) {
        self.steps.push(step);
        match step {
            Goes(who, how) => {
                if how != Well {
                    self.may.trouble -= 1;
                }
                self.goes(who, Go::On(how as usize));
            }
            TimeUp(who) => self.goes(who, Go::TimeUp),
            Type => {
                let Written { chat, words, .. } = self.plan.written[self.pressed];
                (self.typed, self.last) = (true, None);
                let everyone = self.everyone.clone();
                self.sets_out(Window, move || {
                    drafts::keep_draft(chat.into(), words.into(), None).unwrap();
                    everyone.street().things.insert(words, Thing { chat, by: Window, place: 0, stands: Stands::Typed, maybe: false, answers: false, draft: true, slept: Duration::ZERO });
                });
            }
            Press => {
                let Written { chat, words, files, later } = self.plan.written[self.pressed];
                (self.pressed, self.typed) = (self.pressed + 1, false);
                let id = self.number();
                if later {
                    self.places.insert(id, (self.plan.written[self.pressed - 1], self.world.wall()));
                    self.writes(Window, chat, &[words]);
                    let place = Out { id: id.into(), at: self.world.wall(), text: words.into(), waits: true, ..Default::default() };
                    self.posts(chat, vec![place], None);
                } else {
                    self.writes(Window, chat, &[&[words], files].concat());
                    let parts = self.parts(id, words, files);
                    self.posts(chat, parts, None);
                }
            }
            Else => {
                let Written { chat, words, files, .. } = self.plan.others[self.others];
                self.others += 1;
                let id = self.number();
                self.writes(Other, chat, &[&[words], files].concat());
                let parts = self.parts(id, words, files);
                self.calls_post(Other, chat, parts, None);
            }
            Come(id) => {
                let (Written { chat, words, files, .. }, at) = self.places.remove(id).unwrap();
                let mut parts = self.parts(id, words, files);
                parts.iter_mut().for_each(|p| p.at = at);
                // They come in the place of the one that waited, and are as old.
                let (place, slept) = { let one = &self.everyone.street().things[words]; (one.place, one.slept) };
                self.writes(Window, chat, files);
                self.everyone.street().those(files).for_each(|t| (t.place, t.slept) = (place, slept));
                self.posts(chat, parts, Some(id));
            }
            Twice => {
                self.may.twice -= 1;
                let (chat, parts, instead) = self.last.take().unwrap();
                self.calls_post(Window, chat, parts, instead);
            }
            TakeBack(id) => self.takes_back(id),
            Anew => {
                self.may.anew -= 1;
                let (chat, words, voice) = self.everyone.street().field.remove(0);
                let voice = voice.as_slice();
                self.writes(Window, chat, &[&[words], voice].concat());
                let id = self.number();
                let mut parts = self.parts(id, words, voice);
                parts.iter_mut().take(1).for_each(|p| p.reply_to = Some("$before".into()));
                self.everyone.street().those(voice).for_each(|t| t.answers = true);
                self.posts(chat, parts, None);
            }
            Again(id) => {
                self.may.again -= 1;
                self.last = None;
                let (chat, seen) = self.shown(id);
                if seen["cut"] == true {
                    let words = seen["text"].as_str().unwrap_or_default();
                    let lost: Vec<_> = names(&seen).into_iter().filter(|n| *n != words).collect();
                    self.everyone.street().those(&lost).for_each(|t| t.stands = Stands::GivenUp);
                }
                let outbox = self.outbox().unwrap();
                self.sets_out(Window, move || outbox.again(chat, id));
            }
            Look(chat) => {
                let there = self.there(chat);
                let outbox = self.outbox().unwrap();
                self.sets_out(Index, move || outbox.arrived(chat, &there));
            }
            Quit => {
                self.may.quit -= 1;
                let outbox = self.outbox().unwrap();
                self.sets_out(End, move || outbox.finish(Duration::from_millis(15)));
            }
            Patience => {
                self.may.patience -= 1;
                self.world.passes(Duration::from_secs(70), false);
            }
            Sleep => {
                self.may.sleep -= 1;
                self.slept += Duration::from_secs(660);
                self.world.passes(Duration::from_secs(660), true);
            }
            Full | NotFull => {
                self.full = step == Full;
                self.may.full -= u8::from(self.full);
                self.world.full(self.full);
                self.everyone.street().full = self.full;
            }
            Shut | Open => {
                self.shut = step == Shut;
                self.may.shut -= u8::from(self.shut);
                self.world.shut(self.shut);
            }
            Crash | CrashAndLater => self.crashes(step == CrashAndLater),
        }
    }

    fn number(&mut self) -> &'static str {
        self.count += 1;
        name(&self.count.to_string())
    }

    /// The window makes one message of each file, and the words go with the first.
    fn parts(&mut self, id: &str, words: &str, files: &[&'static str]) -> Vec<Out> {
        let at = self.world.wall();
        let street = &mut *self.everyone.street();
        let mut parts = vec![];
        for (i, file) in files.iter().enumerate() {
            let voice = file.starts_with(VOICE);
            street.numbers += 1;
            // A recording has one number for good, and its message has the same.
            let number = if voice { file.to_string() } else { format!("f{}", street.numbers) };
            street.files.entry(number.clone()).or_insert(Copied { name: file, with: None, maybe: false, went: false });
            let id = if voice { number.clone() } else { format!("{id}-{i}") };
            let file = File { id: number, name: file.to_string(), looks: if voice { "voice" } else { "file" }.into(), ..Default::default() };
            parts.push(Out { id, at, text: if i == 0 && !voice { words.into() } else { String::new() }, file: Some(file), ..Default::default() });
        }
        if !words.is_empty() && parts.first().is_none_or(|p| p.text.is_empty()) {
            parts.insert(0, Out { id: format!("{id}-0"), at, text: words.into(), ..Default::default() });
        }
        parts
    }

    /// These come after everything that was written before.
    fn writes(&self, by: Who, chat: &'static str, names: &[&'static str]) {
        let things = &mut self.everyone.street().things;
        for name in names.iter().filter(|n| !n.is_empty()) {
            let place = things.values().map(|t| t.place + 1).max().unwrap_or(1);
            let (maybe, draft) = things.get(name).map_or((false, false), |t| (t.maybe, t.stands == Stands::Typed));
            things.insert(name, Thing { chat, by, place, stands: Stands::Pressed, maybe, answers: false, draft, slept: self.slept });
        }
    }

    fn posts(&mut self, chat: &'static str, parts: Vec<Out>, instead: Option<&'static str>) {
        self.last = Some((chat, parts.clone(), instead));
        self.calls_post(Window, chat, parts, instead);
    }

    /// As the command `post` does it.
    fn calls_post(&mut self, who: Who, chat: &'static str, parts: Vec<Out>, instead: Option<&'static str>) {
        let (outbox, everyone) = (self.outbox().unwrap(), self.everyone.clone());
        self.sets_out(who, move || {
            let mine: Vec<&'static str> = parts.iter().flat_map(|p| names(&json!(p))).collect();
            let claimed = parts.into_iter().map(|p| {
                let failed = p.file.as_ref().and_then(|f| everyone.claim(&f.id, &p.id).err());
                let unsure = p.recording().is_some_and(|id| { let street = everyone.street(); street.maybe.contains(id) || street.files.get(id).is_some_and(|f| f.maybe) });
                Out { lost: failed.is_some(), failed, unsure, ..p }
            });
            outbox.post(chat, claimed.collect(), instead);
            everyone.street().those(&mine).filter(|t| t.stands == Stands::Pressed).for_each(|t| t.stands = Stands::Handed);
        });
    }

    fn shown(&self, id: &str) -> (&'static str, Value) {
        let street = self.everyone.street();
        street.window.iter().find_map(|(chat, (_, outs))| Some((name(chat), outs.iter().find(|o| o["id"] == id)?.clone()))).unwrap()
    }

    /// All of it is meant that the user saw in that moment.
    fn takes_back(&mut self, id: &'static str) {
        self.may.back -= 1;
        self.last = None;
        let (chat, seen) = self.shown(id);
        let mine = names(&seen);
        self.everyone.street().those(&mine).filter(|t| matches!(t.stands, Stands::Pressed | Stands::Handed)).for_each(|t| t.stands = Stands::Leaves);
        let (outbox, everyone) = (self.outbox().unwrap(), self.everyone.clone());
        self.waits_to_take_back = true;
        self.sets_out(Window, move || {
            let said = outbox.take_back(chat, id, seen["text"].as_str().unwrap_or_default());
            let street = &mut *everyone.street();
            for thing in street.those(&mine).filter(|t| t.stands == Stands::Leaves) {
                thing.stands = if said.is_ok() { Stands::Back } else { Stands::Handed };
                thing.maybe |= said == Ok(true);
            }
            if said.is_ok() {
                let voice = seen["file"]["name"].as_str().filter(|n| n.starts_with(VOICE)).map(name);
                street.field.push((chat, name(seen["text"].as_str().unwrap_or_default()), voice));
            }
        });
        self.waits_to_take_back = false;
    }

    /// What the window finds of this chat in the index.
    fn there(&self, chat: &str) -> Value {
        let street = self.everyone.street();
        street.got.iter().filter(|(c, ..)| *c == chat).map(|(_, id, _)| json!({ "id": format!("${id}"), "txn": id })).collect::<Vec<_>>().into()
    }

    fn crashes(&mut self, later: bool) {
        self.may.crash = self.may.crash.saturating_sub(1);
        self.world.crash();
        *self.outbox.lock().unwrap() = None;
        (self.who, self.seen, self.mine, self.works, self.places) = Default::default();
        (self.waits, self.met_nobody) = Default::default();
        (self.last, self.typed) = (None, false);
        (self.shut, self.waits_to_take_back) = (false, false);
        self.world.shut(false); // or nobody knows what there was
        if later {
            self.slept += Duration::from_secs(660);
            self.world.passes(Duration::from_secs(660), true);
        }
        {
            // Copies of files are gone with it. A recording waits until it was sent.
            let mut street = self.everyone.street();
            (street.window, street.field, street.numbers, street.maybe) = Default::default();
            street.files.retain(|_, file| { file.with = None; file.name.starts_with(VOICE) && !file.went });
        }
        self.typed = self.world.within(|| self.what_is_left());
        self.start();
    }

    /// What the crash made of each thing, by what is written down. Says whether what
    /// was written next still stands in the field.
    fn what_is_left(&self) -> bool {
        let next = self.plan.written.get(self.pressed).map_or("", |w| w.words);
        let queued: Vec<Out> = drafts::queued(&drafts::path()).unwrap().into_iter().flat_map(|(_, outs)| outs).collect();
        let left: Vec<&str> = queued.iter().flat_map(|o| names(&json!(o))).collect();
        let field: Vec<(String, String)> = drafts::drafts().unwrap().as_object().unwrap().iter().map(|(chat, d)| (chat.clone(), d["text"].as_str().unwrap().into())).collect();
        let street = &mut *self.everyone.street();
        street.excused |= street.warned[0];
        let warned = std::mem::take(&mut street.warned);
        let got: BTreeSet<&str> = street.got.iter().flat_map(|(.., names)| names).map(String::as_str).collect();
        // The words were parted from their file and it has gone without them, but that
        // couldn't be written down: they end with the file's message, as Corvy had said.
        let without = |o: &Out| street.got.iter().any(|(_, id, names)| *id == o.id && !names.contains(&o.text));
        let parted: BTreeSet<&str> = queued.iter().filter(|o| warned[0] && !o.text.is_empty() && without(o)).map(|o| name(&o.text)).collect();
        let after = street.things.values().map(|t| t.place + 1).max().unwrap_or(1);
        for (name, thing) in &mut street.things {
            thing.maybe |= warned[0];
            // It stands where it stood when that could last be written down.
            if let Some(i) = left.iter().position(|n| n == name).filter(|_| warned[0]) {
                thing.place = after + i;
            }
            let (sent, typed) = (left.contains(name) || got.contains(*name), field.iter().any(|(_, text)| text == name));
            if thing.draft && matches!(thing.stands, Stands::Typed | Stands::Pressed) && sent == typed {
                street.wrong.get_or_insert(format!("after a crash {name} is in {} the field and the queue", if sent { "both" } else { "neither" }));
            }
            if name.starts_with(VOICE) && !left.contains(name) && street.files.contains_key(*name) {
                if got.contains(*name) && !thing.maybe && thing.stands != Stands::Leaves {
                    street.wrong.get_or_insert(format!("{name} was sent, and after a crash it is in the field again"));
                }
                thing.maybe |= thing.stands == Stands::Leaves;
                thing.stands = Stands::Back;
                street.field.push((thing.chat, "", Some(name)));
                continue;
            }
            thing.stands = match thing.stands {
                Stands::Typed if typed => Stands::Typed,
                Stands::Pressed | Stands::Typed if sent => Stands::Handed,
                Stands::Pressed | Stands::Typed => Stands::GivenUp,
                Stands::Handed | Stands::Leaves | Stands::Back if parted.contains(name) => Stands::GivenUp,
                // The user was told nothing, so they can't be sure.
                Stands::Leaves => { thing.maybe |= !sent; if sent { Stands::Handed } else { Stands::Back } }
                Stands::Handed if !sent && warned[0] => Stands::GivenUp,
                Stands::Back if left.contains(name) => Stands::Handed,
                stands => stands,
            };
            if typed && !matches!(thing.stands, Stands::Handed | Stands::Typed) {
                street.field.push((thing.chat, name, None));
            }
        }
        street.things.get(next).is_some_and(|t| t.stands == Stands::Typed)
    }

    // --- what must hold ---

    /// Name → whether it stands there as not sent.
    fn standing(&self) -> Option<BTreeMap<&'static str, bool>> {
        let of = |o: &Out| { let failed = o.failed.is_some(); [name(&o.text), o.file.as_ref().map_or("", |f| name(&f.name))].map(|n| (n, failed)) };
        self.look(|chats| chats.values().flat_map(|c| &c.outs).flat_map(of).filter(|(n, _)| !n.is_empty()).collect())
    }

    /// What is tried again counts as written now.
    fn tried_again(&self, before: &BTreeMap<&'static str, bool>) {
        if !before.values().any(|failed| *failed) {
            return;
        }
        let now = &self.stood;
        let things = &mut self.everyone.street().things;
        let mut again: Vec<&str> = before.iter().filter(|(n, failed)| **failed && now.get(*n) == Some(&false)).map(|(n, _)| *n).collect();
        again.sort_by_key(|n| things.get(n).map(|t| t.place));
        for n in again {
            let last = things.values().map(|t| t.place + 1).max().unwrap_or(0);
            let thing = things.get_mut(n).unwrap();
            (thing.place, thing.slept) = (last, self.slept);
        }
    }

    /// What just arrived has overtaken nothing that could go too. Two who write at the
    /// same time have no order between them.
    fn came_in_order(&self, got: usize, before: &BTreeMap<&'static str, bool>) {
        let street = &mut *self.everyone.street();
        for (chat, _, came) in &street.got[got..] {
            for n in came {
                let Some((place, by)) = street.things.get(n.as_str()).map(|t| (t.place, t.by)) else { continue };
                let had = |name: &str| street.got.iter().any(|(.., names)| names.iter().any(|n| n == name));
                let left = street.things.iter().find(|(m, t)| t.chat == *chat && t.by == by && t.place < place && t.stands == Stands::Handed && before.get(*m) == Some(&false) && !had(m));
                if let Some((m, _)) = left {
                    street.wrong.get_or_insert(format!("{n} goes before {m}"));
                }
            }
        }
    }

    /// Nothing is given up because nobody is there while it is still new.
    fn was_tried_long_enough(&self, before: &BTreeMap<&'static str, bool>) {
        let too_soon = |o: &&Out| o.failed.is_some() && o.away && o.missed() < PACE.young && o.since.is_some_and(|s| s.elapsed() < PACE.patience);
        let found = self.look(|chats| {
            let new = |o: &&Out| names(&json!(o)).iter().any(|n| before.get(n) == Some(&false));
            chats.values().flat_map(|c| &c.outs).filter(too_soon).find(new).map(|o| o.id.clone())
        });
        if let Some(id) = found.flatten() {
            self.everyone.wrong(format!("{id} is given up, and was never tried for long"));
        }
    }

    fn check(&self) {
        let Some((there, lies)) = self.look(|chats| {
            let outs = || chats.values().flat_map(|c| &c.outs);
            let there: BTreeSet<&'static str> = outs().flat_map(|o| names(&json!(o))).collect();
            (there, outs().filter(|o| o.failed.is_some() && !o.unsure).map(|o| o.id.clone()).collect::<Vec<_>>())
        }) else { return };
        // What is written down, and what of it would go by itself after a crash: not a
        // file that wasn't ready yet, as its copy is gone by then, nor a recording that
        // was let go.
        let written = self.world.within(|| drafts::queued(&drafts::path())).unwrap();
        let street = &mut *self.everyone.street();
        let all = |goes: bool| -> BTreeSet<&'static str> {
            let may = |o: &Out| o.failed.is_none() && !o.waits && (o.content.is_some() || o.file.as_ref().is_none_or(|f| f.name.starts_with(VOICE) && street.files.contains_key(&f.name)));
            let outs = written.iter().flat_map(|(_, outs)| outs).filter(|o| !goes || may(o));
            outs.flat_map(|o| names(&json!(o))).collect()
        };
        let (written, goes) = (all(false), all(true));
        let mut wrong = vec![];
        for (n, thing) in &street.things {
            let (got, waits) = (street.has(n), there.contains(n));
            match thing.stands {
                Stands::Handed if !got && !waits => wrong.push(format!("{n} is lost")),
                Stands::Handed if !got && !written.contains(n) && !street.warned[0] => wrong.push(format!("{n} isn't written down, and nobody said so")),
                Stands::Back if waits => wrong.push(format!("{n} was taken back and still waits")),
                Stands::Back if goes.contains(n) && !street.warned[1] => wrong.push(format!("{n} was taken back and is still written down, and nobody said so")),
                Stands::Back if got && !thing.maybe => wrong.push(format!("{n} was taken back, and nobody said that it may have arrived")),
                _ => {}
            }
        }
        wrong.extend(lies.iter().filter(|_| !street.excused).filter(|id| street.got.iter().any(|(_, known, _)| known == *id)).map(|id| format!("{id} is said to be not sent, and it was")));
        if let Some(first) = wrong.into_iter().next() {
            street.wrong.get_or_insert(first);
        }
    }

    /// Nobody is on their way: nothing may wait for something that never comes, and
    /// the window shows what is.
    fn check_at_rest(&self) {
        let Some(chats) = self.look(|chats| {
            let one = |(chat, c): (&String, &Chat)| {
                let stuck = c.outs.iter().find(|o| o.failed.is_none()).filter(|o| !o.waits).map(|o| o.id.clone());
                (chat.clone(), stuck, c.works || c.goes.is_some(), c.outs.iter().map(|o| o.id.clone()).collect::<Vec<_>>(), c.shown())
            };
            chats.iter().map(one).collect::<Vec<_>>()
        }) else { return self.everyone.wrong("nobody goes on, and somebody holds the queue") };
        for (chat, stuck, busy, waits, shown) in chats {
            if let Some(id) = stuck {
                self.everyone.wrong(format!("{id} waits for ever"));
            }
            if busy {
                self.everyone.wrong(format!("nobody sends in {chat}, but it looks so"));
            }
            let not_yet = |all: &[Value]| all.iter().filter(|o| o["event_id"].is_null()).cloned().collect::<Vec<_>>();
            let street = self.everyone.street();
            let window = street.window.get(&chat).map(|(_, outs)| outs.clone()).unwrap_or_default();
            drop(street);
            if not_yet(&window) != not_yet(&shown) {
                self.everyone.wrong(format!("the window doesn't show what is in {chat}"));
            }
            if self.steps.last() == Some(&Goes(Index, Well)) && self.steps.iter().rev().take_while(|s| **s != Look(name(&chat))).all(|s| *s == Goes(Index, Well)) && self.steps.contains(&Look(name(&chat))) {
                let street = self.everyone.street();
                let there = waits.iter().find(|id| street.got.iter().any(|(_, known, _)| known == *id)).cloned();
                drop(street);
                if let Some(id) = there {
                    self.everyone.wrong(format!("{id} is in the index, and still stands there"));
                }
            }
        }
    }

    /// All trouble is over: what isn't lost can be sent with a word, and then the
    /// server has everything that the user still wants.
    fn check_the_end(&mut self) {
        self.may = May { again: 20, ..Default::default() };
        if self.full {
            self.take(NotFull);
        }
        if self.shut {
            self.take(Open);
        }
        for _ in 0..400 {
            if self.wrong().is_some() {
                return;
            }
            let way = self.on_their_way();
            let step = way.first().copied().or_else(|| self.may().into_iter().find(|s| matches!(s, Again(_) | Look(_) | Come(_))));
            let Some(step) = step else {
                self.check_at_rest();
                let there = self.standing().unwrap_or_default();
                let street = &mut *self.everyone.street();
                let lost = street.things.iter().find(|(n, t)| t.stands == Stands::Handed && !street.has(n) && !there.contains_key(*n));
                if let Some((n, _)) = lost {
                    let what = format!("{n} never arrived");
                    street.wrong.get_or_insert(what);
                }
                return;
            };
            self.take(step);
        }
        self.everyone.wrong("it never comes to rest");
    }

    /// For the story of a run that broke something.
    fn stands(&self) -> String {
        let one = |o: &Out| format!("{}{}{}", o.id, if o.unsure { "?" } else { "" }, match (o.waits, o.failed.is_some()) { (true, false) => "…", (true, true) => "…!", (false, true) => "!", _ => "" });
        let queue = self.look(|chats| chats.values().flat_map(|c| &c.outs).map(one).collect::<Vec<_>>().join(" ")).unwrap_or("(held)".into());
        let got: Vec<String> = self.everyone.street().got.iter().map(|(_, id, _)| id.clone()).collect();
        let who: Vec<String> = self.who.iter().map(|(who, n)| format!("{who:?} at {}", label(&self.world.at(*n)))).collect();
        format!("queue [{queue}], server [{}], {}", got.join(" "), who.join(", "))
    }

    fn wrong(&self) -> Option<String> {
        self.everyone.street().wrong.clone()
    }

    // --- which states are the same ---

    /// Two runs with the same mark can go on in the same ways. Of time only that
    /// counts which the code asks for.
    fn mark(&self) -> u64 {
        let stirred = |who: &Who| matches!(who, To(chat) if self.waits.get(who).is_some_and(|did| *did != self.did(chat)));
        let who: Vec<_> = self.who.iter().map(|(who, n)| (who, label(&self.world.at(*n)), self.seen[who], stirred(who))).collect();
        let mine: Vec<_> = self.mine.iter().map(|(who, mine)| {
            let To(chat) = who else { unreachable!() };
            let same = self.look(|chats| chats.get(*chat).is_some_and(|c| c.outs.iter().any(|o| o.id == mine.id && o.since == mine.since)));
            (who, self.world.within(|| mark_of_out(mine)), same)
        }).collect();
        let chats = self.look(|chats| self.mark_of(chats));
        let path = self.world.within(drafts::path);
        let disk = [self.world.file(&path), self.world.file(&path.with_extension("json.tmp"))].map(|bytes| self.mark_of_file(&bytes));
        let street = self.everyone.street();
        let got: BTreeSet<_> = street.got.iter().map(|(_, id, names)| (id, names)).collect();
        let window: Vec<_> = street.window.iter().map(|(chat, (_, outs))| (chat, outs.iter().map(mark_of_shown).collect::<Vec<_>>())).collect();
        let mut things: Vec<_> = street.things.iter().map(|(n, t)| (t.place, *n, t.stands, t.maybe, (t.answers, t.draft, self.slept - t.slept >= PACE.young))).collect();
        things.sort_by_key(|(place, ..)| *place);
        let things: Vec<_> = things.into_iter().map(|(_, n, stands, maybe, answers)| (n, stands, maybe, answers)).collect();
        let last = self.last.as_ref().filter(|_| self.may.twice > 0).map(|(_, parts, instead)| (parts.iter().map(|p| p.id.clone()).collect::<Vec<_>>(), instead));
        mark((
            (who, mine, chats, disk),
            (got, window, things, &street.field, &street.files, &street.maybe, street.warned, street.excused),
            (self.may, self.pressed, self.others, self.typed, self.places.keys().collect::<Vec<_>>(), last, self.full, self.shut),
        ))
    }

    fn mark_of_what_a_crash_leaves(&self) -> u64 {
        let path = self.world.within(drafts::path);
        let disk = [self.world.file(&path), self.world.file(&path.with_extension("json.tmp"))].map(|bytes| self.mark_of_file(&bytes));
        let street = self.everyone.street();
        let got: BTreeSet<_> = street.got.iter().map(|(_, id, names)| (id, names)).collect();
        let recordings: Vec<_> = street.files.values().filter(|f| f.name.starts_with(VOICE)).map(|f| (f.name, f.maybe, f.went)).collect();
        let mut things: Vec<_> = street.things.iter().map(|(n, t)| (t.place, *n, t.stands, t.maybe, (t.answers, t.draft, self.slept - t.slept >= PACE.young))).collect();
        things.sort_by_key(|(place, ..)| *place);
        let things: Vec<_> = things.into_iter().map(|(_, n, stands, maybe, answers)| (n, stands, maybe, answers)).collect();
        mark((disk, got, recordings, things, street.warned, street.excused, self.may, self.pressed, self.others, self.full, self.shut))
    }

    fn mark_of(&self, chats: &BTreeMap<String, Chat>) -> u64 {
        let one = |(chat, c): (&String, &Chat)| {
            let outs: Vec<u64> = c.outs.iter().map(mark_of_out).collect();
            let went: Vec<_> = c.went.iter().map(|o| (o.id.clone(), o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT))).collect();
            let told: Vec<u64> = c.told.as_array().into_iter().flatten().map(mark_of_shown).collect();
            mark((chat, outs, went, told, &c.known, &c.gone, c.works, &c.goes, c.tries == 0))
        };
        mark(chats.iter().map(one).collect::<Vec<_>>())
    }

    /// Of the time in it only whether it is long ago.
    fn mark_of_file(&self, bytes: &[u8]) -> u64 {
        const AT: &[u8] = b"\"at\":";
        let (mut h, mut rest) = (DefaultHasher::new(), bytes);
        while let Some(i) = rest.windows(AT.len()).position(|w| w == AT) {
            let (before, after) = rest.split_at(i + AT.len());
            let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
            let at: i64 = std::str::from_utf8(&after[..digits]).unwrap().parse().unwrap_or(0);
            (before, self.world.wall() - at >= PACE.young.as_millis() as i64).hash(&mut h);
            rest = &after[digits..];
        }
        rest.hash(&mut h);
        h.finish()
    }
}

impl Drop for Run<'_> {
    fn drop(&mut self) {
        self.world.crash();
    }
}

fn mark(what: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

fn mark_of_out(o: &Out) -> u64 {
    let file = o.file.as_ref().map(|f| (&f.id, &f.name));
    let old = (o.since.map(|s| s.elapsed() >= PACE.patience), o.missed() >= PACE.young);
    mark(((&o.id, &o.text, &o.reply_to, file, o.waits, o.content.is_some()), (o.unsure, &o.failed, o.away, o.lost, o.cut), old))
}

fn mark_of_shown(o: &Value) -> u64 {
    let of = |what: &str| o[what].to_string();
    mark((of("id"), of("text"), o["file"]["name"].to_string(), of("failed"), [of("waits"), of("unsure"), of("lost"), of("cut")], of("event_id")))
}

fn label(at: &At) -> String {
    match at {
        At::Lock { line, .. } => format!("a lock in line {line}"),
        At::Waits { woken, .. } => format!("waits {woken}"),
        At::Sleeps { .. } => "sleeps".into(),
        At::Does(what) => what.clone(),
        At::Begins | At::Runs | At::Gone => format!("{at:?}"),
    }
}

// --- all of them -------------------------------------------------------------------

#[derive(Debug, Default)]
struct Tried {
    states: usize,
    runs: usize,
}

type Broken = (Vec<Step>, String);

/// Every order of a plan.
fn all_orders(plan: &Plan, most: usize) -> Result<Tried, Broken> {
    let mut tried = Tried::default();
    let mut known: HashSet<u64> = HashSet::new();
    let mut left_behind: HashSet<u64> = HashSet::new();
    // What may happen in each state on the way, and which of it does.
    let mut path: Vec<(Vec<Step>, usize, u64)> = vec![];
    loop {
        tried.runs += 1;
        let mut run = Run::new(plan);
        for (i, (may, which, mark)) in path.iter().enumerate() {
            if i + 1 == path.len() {
                assert_eq!(run.mark(), *mark, "the same steps don't give the same run: {:?}", run.steps);
                run.take(may[*which]);
            } else {
                run.takes_as_before(may[*which]);
            }
        }
        loop {
            let rests = run.on_their_way().is_empty();
            if rests {
                run.check_at_rest();
            }
            if let Some(why) = run.wrong() {
                return Err((run.steps.clone(), why));
            }
            let mark = run.mark();
            if !known.insert(mark) {
                // Back where it was on this very way, and nobody else did anything.
                if let Some(from) = path.iter().position(|(.., m)| *m == mark)
                    && path[from..].iter().all(|(may, which, _)| matches!(may[*which], Goes(To(_), _) | TimeUp(To(_)))) {
                    return Err((run.steps.clone(), "it goes round in circles".into()));
                }
                break;
            }
            let mut may = run.may();
            // From the same things left behind it always goes on the same way.
            if may.contains(&Crash) && !left_behind.insert(run.mark_of_what_a_crash_leaves()) {
                may.retain(|step| !matches!(step, Crash | CrashAndLater));
            }
            if rests && !may.iter().any(|s| matches!(s, Goes(..) | Look(_) | Come(_))) {
                // Whatever may still happen: it could end here, too.
                let mut end = Run::new(plan);
                run.steps.iter().for_each(|s| end.take(*s));
                end.check_the_end();
                if let Some(why) = end.wrong() {
                    return Err((end.steps.clone(), why));
                }
            }
            if may.is_empty() {
                break;
            }
            run.take(may[0]);
            path.push((may, 0, mark));
        }
        tried.states = known.len();
        while let Some((may, which, _)) = path.last_mut() {
            *which += 1;
            if *which < may.len() {
                break;
            }
            path.pop();
        }
        if path.is_empty() || tried.states >= most {
            return Ok(tried);
        }
    }
}

/// These steps, as far as they are possible, and then whatever comes by itself.
fn follow(plan: &Plan, steps: &[Step]) -> Result<Vec<Step>, Broken> {
    let mut run = Run::new(plan);
    for step in steps {
        if run.may().contains(step) {
            run.take(*step);
            if run.on_their_way().is_empty() {
                run.check_at_rest();
            }
        }
        if let Some(why) = run.wrong() {
            return Err((run.steps.clone(), why));
        }
    }
    run.check_the_end();
    match run.wrong() {
        Some(why) => Err((run.steps.clone(), why)),
        None => Ok(run.steps.clone()),
    }
}

/// Leaves out what isn't needed to break it.
fn shortest(plan: &Plan, broken: Broken) -> Broken {
    let mut best = broken;
    let mut size = best.0.len() / 2;
    while size > 0 {
        let (mut i, mut shorter) = (0, false);
        while i < best.0.len() {
            let mut fewer = best.0.clone();
            fewer.drain(i..(i + size).min(best.0.len()));
            match follow(plan, &fewer) {
                Err(new) if new.0.len() < best.0.len() => (best, shorter) = (new, true),
                _ => i += size,
            }
        }
        if !shorter {
            size /= 2;
        }
    }
    best
}

fn broke(what: &str, plan: &Plan, broken: Broken) -> ! {
    let (steps, why) = shortest(plan, broken);
    let mut run = Run::new(plan);
    run.may.again = u8::MAX; // `check_the_end` tries again as often as it takes
    let story: String = steps.iter().map(|step| { run.does(*step); format!("  {step:?}: {}\n", run.stands()) }).collect();
    panic!("{what}: {why}\n{story}{steps:?}")
}

/// Many long ways through a plan that has too many of them.
fn at_random(what: &str, plan: &Plan, first: u64, runs: u64) {
    for seed in first..first + runs {
        // xorshift, begun anew for each run, so that any one of them can be repeated.
        let mut dice = (seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut roll = |sides: usize| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            (dice >> 16) as usize % sides
        };
        let mut run = Run::new(plan);
        for _ in 0..400 {
            let (way, may) = (run.on_their_way(), run.may());
            if way.is_empty() {
                run.check_at_rest();
            }
            if may.is_empty() || run.wrong().is_some() {
                break;
            }
            let from = if !way.is_empty() && roll(10) < 7 { way } else { may };
            run.take(from[roll(from.len())]);
        }
        run.check_the_end();
        if let Some(why) = run.wrong() {
            broke(&format!("{what}, run {seed}"), plan, (run.steps.clone(), why));
        }
    }
}

fn from_shell(name: &str) -> Option<usize> {
    std::env::var(name).ok()?.parse().ok()
}

/// A plan in words: what is written, and each time once more what may happen.
fn plan(asked: &str) -> Plan {
    let many = |what: &str| asked.split(' ').filter(|w| *w == what).count() as u8;
    let written = asked.split(' ').filter_map(|w| match w {
        "hi" => Some(words("ada", "Hi")),
        "ho" => Some(words("ada", "Ho")),
        "hey" => Some(words("ada", "Hey")),
        "yo" => Some(words("ben", "Yo")),
        "picture" => Some(files("ada", "Look", &["a.jpg"])),
        "song" => Some(files("ada", "Listen", &["b.mp3"])),
        "voice" => Some(files("ada", "", &["voice1"])),
        "broken" => Some(files("ada", "Oh", &["broken.jpg"])),
        "later" => Some(later("ada", "Wait", &["c.mp3", "d.jpg"])),
        _ => None,
    });
    let others = asked.split(' ').filter_map(|w| match w {
        "too" => Some(words("ada", "Too")),
        "also" => Some(files("ada", "Also", &["e.mp3"])),
        _ => None,
    });
    let may = May {
        trouble: many("trouble"), crash: many("crash"), back: many("back"), anew: many("anew"), again: many("again"),
        patience: many("patience"), sleep: many("sleep"), twice: many("twice"), full: many("full"), shut: many("shut"), quit: many("quit"),
    };
    Plan { written: written.collect(), others: others.collect(), may, typed: many("typed") > 0, fine: many("fine") > 0 }
}

fn holds_in_every_order(plans: &[&str]) {
    for asked in plans {
        let (plan, start) = (plan(asked), std::time::Instant::now());
        match all_orders(&plan, from_shell("MOST").unwrap_or(usize::MAX)) {
            Ok(tried) => eprintln!("{asked}: {} states, {} runs, {:?}", tried.states, tried.runs, start.elapsed()),
            Err(broken) => broke(asked, &plan, broken),
        }
    }
}

// --- what is gone through at each check ------------------------------------------------

const ONE: [&str; 14] = [
    "hi trouble crash", "hi full crash", "hi shut back crash", "hi trouble sleep again", "picture sleep crash", "hi quit trouble", "hi fine full crash", "typed hi back anew crash",
    "song trouble back", "song crash back", "picture crash again back", "voice crash again", "voice trouble back anew", "broken hi again back",
];
const SEVERAL: [&str; 8] = [
    "hi ho trouble back", "hi ho trouble patience", "hi ho trouble again", "hi ho sleep patience", "hi ho twice",
    "picture hi trouble", "voice hi trouble", "later hi back",
];
const SEPARATE: [&str; 3] = ["hi yo trouble", "hi yo full back", "hi too trouble"];
/// Too many orders to go through all of them.
const MIXED: [&str; 6] = [
    "hi picture song voice yo later ho trouble trouble trouble trouble trouble crash crash back back back anew anew again again again patience sleep twice",
    "hi voice ho broken song trouble trouble trouble back back anew anew again again patience crash",
    "typed hi ho hey yo trouble trouble trouble crash crash back back anew anew again again",
    "hi voice song later full shut crash back back anew trouble trouble again sleep",
    "hi song voice ho fine crash back trouble trouble again full",
    "hi too later also voice trouble trouble trouble back anew again crash patience",
];

#[test]
fn one_message_arrives_once_or_says_why_not_in_every_order() {
    holds_in_every_order(&ONE);
}

#[test]
fn several_arrive_in_theirs_in_every_order() {
    holds_in_every_order(&SEVERAL);
}

#[test]
fn two_chats_and_two_who_write_are_not_in_each_others_way_in_every_order() {
    holds_in_every_order(&SEPARATE);
}

#[test]
fn and_so_they_do_in_long_ways_at_random() {
    MIXED.iter().for_each(|asked| at_random(asked, &plan(asked), 0, 250));
}

/// To look for more, in every order or at random:
/// PLANS="hi ho crash, voice back anew" cargo test -p corvy-app looks_around -- --nocapture
/// RUNS=20000 FIRST=250 cargo test -p corvy-app looks_around -- --nocapture
#[test]
fn looks_around() {
    let (plans, runs) = (std::env::var("PLANS").ok(), from_shell("RUNS"));
    let plans: Vec<&str> = plans.as_ref().map_or(MIXED.to_vec(), |plans| plans.split(", ").collect());
    match runs {
        Some(runs) => plans.iter().for_each(|asked| at_random(asked, &plan(asked), from_shell("FIRST").unwrap_or(0) as u64, runs as u64)),
        None if std::env::var("PLANS").is_ok() => holds_in_every_order(&plans),
        None => {}
    }
}

// --- what was found ---------------------------------------------------------------------

/// An order that broke it once. If the code has changed and it can't go exactly that
/// way any more, all orders of its plan stand in for it, or the first of them.
fn stays_right(asked: &str, steps: &[Step]) {
    let plan = plan(asked);
    match follow(&plan, steps) {
        Err(broken) => broke(asked, &plan, broken),
        Ok(taken) if taken.starts_with(steps) => {}
        Ok(_) => if let Err(broken) = all_orders(&plan, 30_000) { broke(asked, &plan, broken) },
    }
}

const ADA: Who = To("ada");

/// Taken back in the very moment in which its words are parted from it: they went all
/// the same, and once more with the next ↩.
#[test]
fn words_parted_from_their_file_are_taken_back_with_it() {
    stays_right("song back", &[Press, Goes(Window, Well), TakeBack("1-0"), Goes(ADA, Well), Goes(ADA, Well), Goes(Window, Well), Goes(Window, Well)]);
}

/// It said "Not sent", and the server had it from the first time.
#[test]
fn a_recording_taken_back_without_an_answer_stays_unsure_when_it_goes_again() {
    stays_right("voice trouble trouble back anew", &[
        Press, Goes(Window, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Silent), Goes(ADA, Well), TimeUp(ADA), TakeBack("voice1"),
        Goes(Window, Well), Goes(Window, Well), Goes(Window, Well), Anew, Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Refuses), Goes(ADA, Well), Goes(ADA, Well),
    ]);
}

/// It lay in the field again as if it had never gone.
#[test]
fn a_recording_that_was_sent_is_let_go_even_if_corvy_ends_in_that_moment() {
    stays_right("voice crash", &[Press, Goes(Window, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Well), Crash]);
}

/// It was given up together with the one before, and had never been tried.
#[test]
fn what_is_pressed_as_corvy_gives_up_gets_its_own_try() {
    stays_right("hi ho trouble patience", &[
        Press, Goes(Window, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Silent), Patience, Goes(ADA, Well), Press, Goes(ADA, Well),
    ]);
}

/// The disk was full: it stayed written down, would have gone at the next start, and
/// nobody said so.
#[test]
fn it_says_so_if_it_can_not_write_down_that_something_is_taken_back() {
    stays_right("hi full back", &[Press, Goes(Window, Well), TakeBack("1-0"), Full, Goes(Window, Well), Goes(Window, Well)]);
}

/// Nor was that said if the file couldn't be read, as if nothing were in it.
#[test]
fn it_says_so_too_if_it_can_not_look_what_is_written_down() {
    stays_right("hi shut back", &[Press, Goes(Window, Well), TakeBack("1-0"), Shut, Goes(Window, Well), Goes(Window, Well)]);
}

/// While the disk was full something was taken back. When there was room again only the
/// chat was written down where something happened next, and it would still have gone.
#[test]
fn what_could_not_be_written_down_is_as_soon_as_it_can_in_all_chats() {
    stays_right("hi yo full back", &[
        Press, Goes(Window, Well), Goes(ADA, Well), Press, Goes(Window, Well), TakeBack("2-0"), Full, Goes(Window, Well), Goes(Window, Well), NotFull, Goes(ADA, Well),
    ]);
}

/// On a full disk nothing can be noted beside a recording either.
#[test]
fn a_recording_stays_unsure_even_if_that_can_not_be_written_down() {
    stays_right("voice trouble trouble back anew full", &[
        Press, Goes(Window, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Silent), Goes(ADA, Well), TimeUp(ADA), TakeBack("voice1"), Full,
        Goes(Window, Well), Goes(Window, Well), Goes(Window, Well), Anew, Goes(ADA, Well), Goes(ADA, Well), Goes(ADA, Refuses), Goes(ADA, Well), Goes(ADA, Well),
    ]);
}

/// A mistake with another one said "Not sent" of it, and then its files came and it went.
#[test]
fn what_waits_for_its_files_is_not_said_to_be_not_sent() {
    stays_right("picture later trouble", &[Press, Goes(Window, Well), Goes(ADA, Well), Press, Goes(Window, Well), Goes(ADA, Mistake), Come("2")]);
}
