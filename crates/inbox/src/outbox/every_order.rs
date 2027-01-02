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
//!
//! With the word `service` there are two programs that can send, and each may end by
//! itself (sender.rs). What others hand in then comes from a third, through the door.

use super::*;
use crate::door::{self, No};
use crate::handed;
use crate::programs::{May as Right, Program};
use crate::sender;
use crate::turns::{self, At, Go, World};
use crate::matrix::{Away, NoAnswer, Refused};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::Path;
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
    /// It is sent anew for one that the network refused (`Out::replaces`).
    anew: bool,
}

const fn words(chat: &'static str, words: &'static str) -> Written {
    Written { chat, words, files: &[], later: false, anew: false }
}

const fn files(chat: &'static str, words: &'static str, files: &'static [&'static str]) -> Written {
    Written { chat, words, files, later: false, anew: false }
}

const fn later(chat: &'static str, words: &'static str, files: &'static [&'static str]) -> Written {
    Written { later: true, ..self::files(chat, words, files) }
}

/// What the one is called that the network refused, and that this was sent anew for.
fn refused(words: &str) -> String {
    format!("$refused {words}")
}

const VOICE: &str = "voice";
/// Handed in, this is no text but a reaction.
const THUMB: &str = "👍";
/// The program that hands things in, and its key.
const PHONE: &str = "Phone";
const KEY: &str = "key";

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
    /// The window is closed for good, and opened again.
    close: u8,
    /// The program that sends while no window is open ends, and is started again.
    dies: u8,
    /// What came through the door comes once more, with the same number.
    doubt: u8,
    /// It is taken back through the door, or tried again.
    undo: u8,
    retry: u8,
    /// The same through another door, before this one has handed it in or in the same moment.
    early: u8,
    /// The program that keeps the index finds there what has arrived.
    finds: u8,
    /// The key of the program that hands things in ends.
    ends: u8,
    /// Corvy gets a new login on its server, which then doesn't know any number.
    login: u8,
    /// What is written down breaks.
    spoils: u8,
    /// Corvy ends Ada's bridge, which is lost with what it has (handed.rs).
    swaps: u8,
}

#[derive(Clone, Default, Debug)]
struct Plan {
    written: Vec<Written>,
    /// What comes from somewhere else than the window, at the same time as it.
    others: Vec<Written>,
    may: May,
    /// What is written is a draft first.
    typed: bool,
    /// Stops in the middle of writing something down, too.
    fine: bool,
    /// The window isn't the only one that sends.
    service: bool,
    /// The window is closed at first.
    away: bool,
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
    /// Whoever else hands over messages.
    Other,
    /// The same with the same number, because it got no answer.
    Doubt,
    /// Whoever takes it back through the door, or tries it again.
    Undo,
    Retry,
    /// Whoever ends the other program's key.
    Ending,
    /// Where the window waits until it may send, and then hears of the others.
    Role,
    /// The same for the program that sends while no window is open, and its senders.
    Service,
    Serves(&'static str),
    /// Where that program finds in the index what has arrived.
    Finds,
    /// Whoever ends Ada's bridge.
    Setup,
    Index,
    Start,
    End,
}
use Who::*;

/// Corvy's window, the program that always runs, and the door.
const WINDOW: usize = 0;
const SERVICE: usize = 1;
const DOOR: usize = 2;
const SETUP: usize = 3;
/// Where these have their locks.
const FOLDER: &str = "/in-memory";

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
    /// The program that keeps the index looks for what may have arrived.
    LookUp,
    Patience,
    Sleep,
    Quit,
    Close,
    Reopen,
    Dies,
    Doubts,
    Undoes,
    Forestalls,
    Retries,
    Ends,
    Relogs,
    /// Corvy ends in this moment and starts again, at once or much later.
    Crash,
    CrashAndLater,
    Full,
    NotFull,
    Shut,
    Open,
    /// What is written down is broken from now on.
    Spoils,
    Swaps,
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
    /// The door said that it couldn't be written down. It may come again.
    TurnedAway,
    /// The user went on without it, or was told that it is lost.
    GivenUp,
}

#[derive(Clone, Debug)]
struct Thing {
    chat: &'static str,
    by: Who,
    /// What the other program handed in was tried again in the window: from then on two wrote it.
    ours: bool,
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
    /// Which programs ask the server for something right now.
    out: Vec<usize>,
    /// The numbers of what the other program has handed in.
    phones: BTreeSet<String>,
    /// What was taken back before it came, and its program has heard that there is none.
    never: BTreeSet<&'static str>,
    /// Its key has ended. These were out in that moment, and may still get an answer.
    ended: Option<BTreeSet<String>>,
    /// The user has sent these themselves since.
    released: BTreeSet<String>,
    /// How often Corvy got a new login, and which numbers the server doesn't know any more.
    logins: usize,
    forgotten: BTreeSet<String>,
    /// A bridge may be ended.
    bridges: bool,
    /// What was sent anew → the one it is for, and whether it has a file: that is gone with the
    /// window, and then the old one is there again.
    anew: BTreeMap<&'static str, (String, bool)>,
    /// The first that isn't as it must be.
    wrong: Option<String>,
}

impl Street {
    fn has(&self, name: &str) -> bool {
        self.got.iter().any(|(.., names)| names.iter().any(|n| n == name))
    }

    /// What the index knows by its number: what was sent with this login, but no reaction.
    fn found(&self) -> impl Iterator<Item = (&'static str, &String)> {
        self.got.iter().filter(|(_, id, names)| !self.forgotten.contains(id) && names[0] != THUMB).map(|(chat, id, _)| (*chat, id))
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

    /// As Tuwunel does it: each number once, whatever comes with it.
    fn sends(&self, program: usize, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
        let id = out.id.as_str();
        let login = self.street().logins;
        if out.unsure && out.login.as_ref().is_some_and(|with| *with != login.to_string()) {
            return Err(Away("Corvy is being set up anew".into()).into());
        }
        {
            let mut street = self.street();
            if street.out.iter().any(|other| *other != program) {
                street.wrong.get_or_insert("two programs send at the same time".into());
            }
            street.out.push(program);
            if street.phones.contains(id) && !street.released.contains(id) && street.ended.as_mut().is_some_and(|out| !out.remove(id)) {
                street.wrong.get_or_insert(format!("{id} goes, although the key of its program has ended"));
            }
        }
        let bridges = self.street().bridges;
        let asks = || self.asks(chat, content, id, login);
        let done = if bridges { handed::to(Path::new(FOLDER), &[chat], id, asks) } else { asks() };
        let mut street = self.street();
        let mine = street.out.iter().position(|other| *other == program).unwrap();
        street.out.remove(mine);
        done
    }

    fn asks(&self, chat: &str, content: &Value, id: &str, login: usize) -> anyhow::Result<String> {
        match HOWS[turns::stop(format!("sends {id}"))] {
            Gone => return Err(Away("Corvy’s server isn’t running right now".into()).into()),
            Deaf => return Err(NoAnswer("broken off".into()).into()),
            Refuses => return Err(Refused(403, "{}".into()).into()),
            Breaks => return Err(Refused(500, "{}".into()).into()),
            _ => {}
        }
        let mut street = self.street();
        let new = !street.got.iter().any(|(_, known, _)| known == id);
        if login != street.logins && new {
            street.forgotten.insert(id.into()); // the next login won't know it
        }
        if new || (login == street.logins && street.forgotten.remove(id)) {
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

/// The program with this key hands these in, one after the other.
/// `anew`: a file broke, and what had been given up with it waits again.
fn door_takes(everyone: &Everyone, chat: &str, parts: Vec<Out>, anew: bool) {
    for part in parts {
        let mine = names(&json!(part));
        everyone.street().phones.insert(part.id.clone());
        // Who gets a no knows that it isn't sent. The user may have written the same again in
        // the window meanwhile: this says nothing about that.
        let said = door::hands_in(&shelf(), KEY, chat, part);
        let gone = said.as_ref().is_ok_and(|heard| heard.is["state"] == "gone");
        let stands = if gone { Stands::Back } else if said.is_ok() { Stands::Handed } else { Stands::TurnedAway };
        let waits = anew && stands == Stands::Handed;
        // The same may be handed in twice at a time, and only one of them gets a no.
        let again = |t: &&mut Thing| (waits && t.stands == Stands::GivenUp) || (stands != Stands::TurnedAway && t.stands == Stands::TurnedAway);
        if stands == Stands::Handed && mine.iter().any(|name| everyone.street().never.contains(name)) {
            everyone.wrong("it was taken back before it came, and goes all the same");
        }
        everyone.street().those(&mine).filter(|t| t.by == Other && (t.stands == Stands::Pressed || again(t))).for_each(|t| t.stands = stands);
    }
}

fn holds(names: &[&str], out: &Out) -> Value {
    json!({ "body": names.iter().filter(|n| !n.is_empty()).collect::<Vec<_>>(), "answers": out.reply_to })
}

impl Way for Everyone {
    fn pack(&self, _: &str, out: &Out) -> anyhow::Result<Packed> {
        let reacts = out.reacts.as_ref().map_or("", |what| &what.emoji);
        let Some(file) = &out.file else { return Ok(Packed::Whole(holds(&[&out.text, reacts], out))) };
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

    fn send(&self, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
        self.sends(WINDOW, chat, out, content)
    }

    fn login(&self) -> Option<String> {
        Some(self.street().logins.to_string())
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

/// The way of the program that sends while no window is open.
struct NoFiles(Everyone);

impl Way for NoFiles {
    fn pack(&self, chat: &str, out: &Out) -> anyhow::Result<Packed> {
        assert!(self.can(out));
        self.0.pack(chat, out)
    }
    fn can(&self, out: &Out) -> bool {
        out.file.is_none()
    }
    fn closed(&self) -> bool {
        sender::is_closed(Path::new(FOLDER))
    }
    fn shows(&self) -> bool {
        false
    }
    fn send(&self, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
        self.0.sends(SERVICE, chat, out, content)
    }
    fn login(&self) -> Option<String> {
        self.0.login()
    }
    fn still(&self, _: &str, file: &str, message: &str) -> bool {
        file == message
    }
    fn done(&self, _: &str, _: bool) {}
    fn note(&self, _: &str, _: bool) {}
    fn tell(&self, _: &Value) {}
}

/// What is in a message: its words, its file, and one it only tells of.
fn names(out: &Value) -> Vec<&'static str> {
    let why = out["failed"].as_str().unwrap_or_default();
    let told = why.split_once('“').and_then(|(_, rest)| rest.split_once('”')).map(|(name, _)| name);
    let told = told.filter(|told| *told != PHONE);
    let all = [out["text"].as_str(), out["file"]["name"].as_str(), out["reacts"]["emoji"].as_str(), told].into_iter().flatten();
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
    /// The queue of the program that sends while no window is open.
    service: Arc<Held<Option<Arc<Outbox>>>>,
    who: BTreeMap<Who, usize>,
    /// What each thread has seen and could still go by.
    seen: BTreeMap<Who, u64>,
    /// What lay there when `Role` or `Service` looked, until they have compared it.
    read: BTreeMap<Who, u64>,
    /// What each sender took last.
    mine: BTreeMap<Who, Out>,
    /// `did`, when it began to wait.
    waits: BTreeMap<Who, u32>,
    /// What just met nobody, and has to wait a moment.
    /// With what, and `Chat::stirred`: what others did meanwhile counts, too.
    met_nobody: BTreeMap<Who, (String, u32)>,
    /// What is on the disk, as far as the plan has trouble with it.
    written: Vec<u8>,
    /// Something could be written down since the last trouble with it.
    wrote: bool,
    /// The line in outbox.rs from which a sender begins anew.
    next: u32,
    works: [BTreeSet<&'static str>; 2],
    pressed: usize,
    others: usize,
    typed: bool,
    /// Those that wait for files.
    places: BTreeMap<&'static str, (Written, i64)>,
    /// What the window called last, if that was `post`.
    last: Option<(&'static str, Vec<Out>, Option<&'static str>)>,
    /// The same for the door.
    came: Option<(&'static str, Vec<Out>)>,
    /// What it hands in next, if that has a number already (`Forestalls`).
    next_out: Option<Vec<Out>>,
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
    /// The step that tried something again, if nobody could look since.
    tried: Option<Step>,
    steps: Vec<Step>,
}

/// The messages of a chat, and which ↩ or Try again put each of them there.
type Waiting = Vec<(String, Option<Moment>)>;

impl<'a> Run<'a> {
    fn new(plan: &'a Plan) -> Run<'a> {
        let mut run = Run {
            plan,
            may: plan.may,
            world: World::new(plan.fine),
            everyone: Default::default(),
            outbox: Default::default(),
            service: Default::default(),
            who: Default::default(),
            seen: Default::default(),
            read: Default::default(),
            mine: Default::default(),
            waits: Default::default(),
            met_nobody: Default::default(),
            written: vec![],
            wrote: false,
            next: 0,
            works: Default::default(),
            pressed: 0,
            others: 0,
            typed: false,
            places: Default::default(),
            last: None,
            came: None,
            next_out: None,
            count: 0,
            full: false,
            shut: false,
            slept: Duration::ZERO,
            did: Default::default(),
            waits_to_take_back: false,
            stood: Default::default(),
            tried: None,
            steps: vec![],
        };
        run.everyone.street().bridges = plan.may.swaps > 0;
        if plan.service {
            let phone = Program { key: KEY.into(), name: PHONE.into(), may: Right::Yes, asked: 0, at: 0 };
            run.world.within(|| shelf().programs(|all| all.push(phone))).unwrap();
        }
        run.start();
        if plan.service {
            run.serve();
        }
        // How it is while Corvy is used: the window sends, and the other one waits.
        while let Some(who) = [Start, Role, Service].into_iter().find(|who| run.who.get(who).is_some_and(|n| run.world.can(*n))) {
            run.goes(who, Go::On(0));
        }
        if plan.away {
            run.ends();
            while !run.look_into(SERVICE, |_| ()).is_some_and(|()| matches!(run.world.at(run.who[&Service]), At::Hears { .. })) {
                run.goes(Service, if run.world.may_be_up(run.who[&Service]) { Go::TimeUp } else { Go::On(0) });
            }
        }
        run
    }

    fn outbox(&self) -> Option<Arc<Outbox>> {
        self.outbox.lock().unwrap().clone()
    }

    /// Looks into the queue. None until it is open, and while a thread stands in the
    /// middle of changing it.
    fn look<T>(&self, f: impl FnOnce(&BTreeMap<String, Chat>) -> T) -> Option<T> {
        self.look_into(WINDOW, f)
    }

    fn look_into<T>(&self, program: usize, f: impl FnOnce(&BTreeMap<String, Chat>) -> T) -> Option<T> {
        let outbox = self.queue_of(program)?;
        self.world.is_free(program).then(|| self.world.within(|| f(&outbox.lock())))
    }

    fn queue_of(&self, program: usize) -> Option<Arc<Outbox>> {
        if program == WINDOW { self.outbox() } else { self.service.lock().unwrap().clone() }
    }

    /// What waits, by what counts: with several programs that is what lies there, as
    /// each hears of the others a moment later. But what the window couldn't write down
    /// only that knows, and the user.
    fn waits_now(&self) -> Option<Vec<(String, Out)>> {
        if self.plan.service {
            let mut all: BTreeMap<String, Vec<Out>> = self.lies().into_iter().map(|(chat, lies)| (chat, lies.outs)).collect();
            if let Some(outbox) = self.outbox().filter(|_| self.plan.may.full + self.plan.may.shut + self.plan.may.spoils > 0) {
                let sends = outbox.sends.load(Ordering::Relaxed);
                self.look(|chats| for (chat, c) in chats.iter().filter(|(_, c)| c.unsaved || self.lay_elsewhere(c)) {
                    let there = all.entry(chat.clone()).or_default();
                    let lay: BTreeSet<String> = there.iter().map(|o| o.id.clone()).collect();
                    there.retain(|o| !c.gone.contains_key(&o.id) && !(sends && c.place(&o.id).is_some()) && !c.went.iter().any(|went| went.id == o.id));
                    // What lay there and doesn't any more others have taken back or sent.
                    let more = |o: &&Out| if c.there.contains(&o.id) && !self.lay_elsewhere(c) { sends && lay.contains(&o.id) } else { sends || !lay.contains(&o.id) };
                    // The window hears in a moment what has become of these in the new file.
                    let over = |o: &&Out| self.lay_elsewhere(c) && matches!(shelf().knows_of(&o.id), Ok(Some(Known::Went(_) | Known::Back)));
                    let more: Vec<Out> = c.outs.iter().filter(more).filter(|o| !over(o)).cloned().collect();
                    there.splice(0..0, more);
                })?;
            }
            return Some(all.into_iter().flat_map(|(chat, outs)| outs.into_iter().map(move |o| (chat.clone(), o))).collect());
        }
        self.look(|chats| chats.iter().flat_map(|(chat, c)| c.outs.iter().map(|o| (chat.clone(), o.clone()))).collect())
    }

    /// As the app does it when it starts.
    fn start(&mut self) {
        let (everyone, slot, alone) = (self.everyone.clone(), self.outbox.clone(), !self.plan.service);
        self.sets_out(Start, move || {
            let outbox = Outbox::open(shelf(), Box::new(everyone.clone()), PACE);
            if !alone {
                sender::window(&outbox, Path::new(FOLDER)); // before the user can do anything
            }
            *slot.lock().unwrap() = Some(outbox.clone());
            outbox.all().iter().for_each(|now| everyone.heard(now));
            if alone {
                outbox.begins();
            }
        });
    }

    fn serve(&mut self) {
        let (everyone, slot) = (self.everyone.clone(), self.service.clone());
        self.sets_out(Service, move || {
            let outbox = Outbox::open(shelf(), Box::new(NoFiles(everyone)), PACE);
            *slot.lock().unwrap() = Some(outbox.clone());
            sender::service(&outbox, Path::new(FOLDER))
        });
    }

    fn sets_out(&mut self, who: Who, f: impl FnOnce() + Send + 'static) {
        let program = match who {
            Service | Finds => SERVICE,
            Other | Doubt | Undo | Retry | Ending if self.plan.service => DOOR,
            Setup => SETUP,
            _ => WINDOW,
        };
        self.who.insert(who, self.world.spawn(program, f));
        self.seen.insert(who, 0);
        self.goes(who, Go::On(0));
    }

    /// One thread goes on until it stops again. What it did before a lock without
    /// changing anything is no step of its own: it takes that lock, too.
    fn goes(&mut self, who: Who, go: Go) {
        let n = self.who[&who];
        let changes = matches!(self.world.at(n), At::Lock { .. } | At::Waits { .. }) || matches!(who, Role | Service);
        self.goes_once(who, go);
        if !changes && !(self.waits_to_take_back && who == Window) && self.who.contains_key(&who) && matches!(self.world.at(n), At::Lock { .. }) && self.world.can(n) {
            self.goes_once(who, Go::On(0));
        }
    }

    fn goes_once(&mut self, who: Who, go: Go) {
        let n = self.who[&who];
        let (from, many) = (self.world.at(n), self.world.many());
        if who == Retry && self.plan.may.login > 0 {
            // It heard that this one may arrive twice, or hears it in this moment.
            let id = &self.came.as_ref().unwrap().1[0];
            if self.lies().iter().flat_map(|(_, lies)| &lies.outs).any(|o| o.id == id.id && o.code == Some(Code::Login)) {
                self.everyone.street().those(&names(&json!(id))).for_each(|t| t.maybe = true);
            }
        }
        let before = match who {
            To(_) | Serves(_) => None,
            // Where they stand says it all, unless they go from chat to chat.
            Role | Service if self.chats() < 2 => None,
            Role | Service | Finds => Some(mark((self.look_into(usize::from(who != Role), |chats| self.mark_of(chats)), self.mark_of_what_lies_there()))),
            Other | Doubt | Undo | Retry | Ending if self.plan.service => Some(self.mark_of_what_lies_there()),
            _ => self.look(|chats| self.mark_of(chats)),
        };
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
        if let To(chat) | Serves(chat) = who {
            let program = usize::from(matches!(who, Serves(_)));
            // Once a sender has begun anew, it knows only the message it took, and how
            // its steps went since.
            if matches!(from, At::Lock { line, .. } if line == self.next) {
                // How old it was in that moment counts, too.
                let outbox = self.queue_of(program).unwrap();
                let mine = self.look_into(program, |chats| chats.get(chat).and_then(|c| outbox.first(c)).map(|o| (mark_of_out(o), o.clone()))).flatten();
                // And with which login it goes.
                let login = self.everyone.street().logins;
                self.seen.insert(who, mine.as_ref().map_or(0, |(of, _)| mark((of, login))));
                mine.map(|(_, mine)| self.mine.insert(who, mine));
            } else {
                self.has_seen(who, (label(&from), format!("{go:?}")));
            }
            if program == WINDOW {
                self.pauses(who, chat, &from, go);
            }
            self.goes_out(who, chat, &from);
        } else if begins_anew(who, &self.world.at(n)) {
            self.seen.insert(who, 0); // it goes by nothing it saw before
        } else {
            self.met_nobody.clear();
            self.has_seen(who, (label(&from), before));
        }
        self.read.remove(&who);
        if matches!(who, Role | Service) && self.world.has_read(n) {
            self.read.insert(who, self.mark_of_what_lies_there());
        }
        let works = [WINDOW, SERVICE].map(|program| self.look_into(program, |chats| chats.iter().filter(|(_, c)| c.works).map(|(chat, _)| name(chat)).collect::<BTreeSet<_>>()));
        for n in many..self.world.many() {
            if who == Start && self.plan.service {
                self.seen.insert(Role, 0);
                self.who.insert(Role, n);
                continue;
            }
            // A new sender, for the chat that has one since this step.
            let program = usize::from(matches!(who, Service | Serves(_) | Finds));
            let sender = |chat| if program == WINDOW { To(chat) } else { Serves(chat) };
            match works[program].iter().flatten().find(|chat| !self.works[program].contains(*chat) && !self.who.contains_key(&sender(chat))) {
                Some(chat) => {
                    self.seen.insert(sender(chat), 0);
                    self.who.insert(sender(chat), n);
                    self.world.step(n, Go::On(0));
                    let At::Lock { line, .. } = self.world.at(n) else { unreachable!() };
                    self.next = line;
                }
                None => self.everyone.wrong("two send in the same chat"),
            }
        }
        for (new, old) in works.into_iter().zip(&mut self.works) {
            if let Some(new) = new {
                *old = new;
            }
        }
        if who == Ending && self.world.at(n) == At::Gone && self.everyone.street().ended.is_some() {
            let out = self.lies().into_iter().flat_map(|(_, lies)| lies.outs).filter(|o| o.goes).map(|o| o.id).collect();
            let street = &mut *self.everyone.street();
            street.ended = Some(out);
            // A reaction goes with the key, and nobody has to hear of it.
            street.those(&[THUMB]).filter(|t| matches!(t.stands, Stands::Handed | Stands::Leaves)).for_each(|t| t.stands = Stands::GivenUp);
        }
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
        let stirred = self.look(|chats| chats[chat].stirred).unwrap_or_default();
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
                    self.met_nobody.insert(who, (what.split(' ').next_back().unwrap_or_default().into(), stirred));
                }
                None
            }
            (_, At::Does(what)) => self.met_nobody.remove(&who).filter(|(id, of)| what.split(' ').next_back() == Some(id) && *of == stirred).map(|_| "tries again without a pause"),
            _ => None,
        };
        if let Some(why) = wrong {
            self.everyone.wrong(format!("who sends in {chat} {why}"));
        }
    }

    /// It goes out in this moment. By now the user may have said it elsewhere.
    fn goes_out(&self, who: Who, chat: &str, from: &At) {
        if let (At::Lock { .. } | At::File { .. }, At::Does(what)) = (from, self.world.at(self.who[&who])) && let Some(id) = what.strip_prefix("sends ") {
            let program = usize::from(matches!(who, Serves(_)));
            let mine = self.look_into(program, |chats| chats[chat].outs.iter().find(|o| o.id == id).map(|o| names(&json!(o)))).flatten().unwrap_or_default();
            let late = self.everyone.street().those(&mine).any(|t| self.slept - t.slept >= PACE.young);
            if late {
                self.everyone.wrong(format!("{id} goes by itself, long after ↩"));
            }
        }
    }

    /// In how many chats something is written.
    fn chats(&self) -> usize {
        self.plan.written.iter().chain(&self.plan.others).map(|w| w.chat).collect::<BTreeSet<_>>().len()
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
        if may.crash > 0 && (!self.plan.service || self.outbox().is_some()) {
            steps.push(Crash);
            if !self.plan.service {
                steps.push(CrashAndLater);
            }
        }
        if may.dies > 0 {
            steps.push(Dies);
        }
        if may.login > 0 {
            steps.push(Relogs);
        }
        if may.swaps > 0 && !self.who.contains_key(&Setup) {
            steps.push(Swaps);
        }
        if self.plan.service {
            // One after the other, as in one conversation. Only the same number may come from two.
            if [Other, Doubt, Undo, Retry].iter().all(|who| !self.who.contains_key(who)) && self.others < self.plan.others.len() {
                steps.push(Else);
            }
            if may.doubt > 0 && self.came.is_some() && !self.who.contains_key(&Doubt) {
                steps.push(Doubts);
            }
            if let Some((chat, parts)) = self.came.as_ref().filter(|_| [Other, Undo, Retry, Window].iter().all(|who| !self.who.contains_key(who))) {
                let there = self.lies().into_iter().filter(|(on, _)| on == chat).flat_map(|(_, lies)| lies.outs).find(|o| o.id == parts[0].id);
                if may.undo > 0 && there.is_some() {
                    steps.push(Undoes);
                }
                if may.retry > 0 && there.is_some_and(|o| o.failed.is_some()) {
                    steps.push(Retries);
                }
            }
            if may.early > 0 && steps.contains(&Else) && self.next_out.is_none() {
                steps.push(Forestalls);
            }
            // Only that one may be handed in meanwhile.
            if self.next_out.is_some() && self.who.contains_key(&Undo) && ![Other, Doubt, Retry].iter().any(|who| self.who.contains_key(who)) {
                steps.push(Else);
            }
            if may.ends > 0 && !self.who.contains_key(&Ending) {
                steps.push(Ends);
            }
            if may.finds > 0 && !self.who.contains_key(&Finds) && self.queue_of(SERVICE).is_some() && self.may_have_arrived() {
                steps.push(LookUp);
            }
        }
        if self.outbox().is_none() {
            if self.closed() {
                steps.push(Reopen);
            }
            return steps;
        }
        if may.close > 0 && !self.who.contains_key(&Start) {
            steps.push(Close);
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
            if may.back > 0 && !self.who.contains_key(&Undo) {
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
        if !self.plan.service && !self.who.contains_key(&Other) && self.others < self.plan.others.len() {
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
        // What a program hears in this very moment may be wrong by then, and can't be right.
        let knows = || self.came.as_ref().is_some_and(|(_, parts)| !matches!(shelf().knows_of(&parts[0].id), Ok(None)));
        let hears = [Doubt, Undo, Retry].iter().any(|who| self.who.contains_key(who)) || (may.spoils > 0 && self.who.contains_key(&Other) && self.world.within(knows));
        if may.spoils > 0 && !hears && self.look(|_| ()).is_some() {
            steps.push(Spoils);
        }
        if (may.patience > 0 || may.sleep > 0) && self.look(|chats| chats.values().flat_map(|c| &c.outs).any(|o| o.failed.is_none())).unwrap_or(false) {
            steps.extend([(may.patience, Patience), (may.sleep, Sleep)].into_iter().filter(|(may, _)| *may > 0).map(|(_, step)| step));
        }
        if !self.who.contains_key(&Index) {
            steps.extend(self.unseen().into_iter().map(Look));
        }
        steps
    }

    /// The user has closed the window, or it crashed and nobody has opened it again.
    fn closed(&self) -> bool {
        self.plan.service && self.outbox().is_none() && !self.who.contains_key(&Start)
    }

    /// Chats of which the server has something that still stands in the queue.
    fn unseen(&self) -> BTreeSet<&'static str> {
        let street = self.everyone.street();
        let waits = |chats: &BTreeMap<String, Chat>, chat: &str, id: &str| chats.get(chat).is_some_and(|c| c.place(id).is_some());
        self.look(|chats| street.found().filter(|(chat, id)| waits(chats, chat, id)).map(|(chat, _)| chat).collect()).unwrap_or_default()
    }

    /// Whether the index has something of which only that is known.
    fn may_have_arrived(&self) -> bool {
        let street = self.everyone.street();
        let mut unsure = self.lies().into_iter().flat_map(|(_, lies)| lies.outs).filter(|o| o.unsure && !o.goes);
        unsure.any(|o| street.found().any(|(_, id)| *id == o.id))
    }

    // --- a step ---

    fn take(&mut self, step: Step) {
        let (got, before) = (self.everyone.street().got.len(), self.standing().unwrap_or_else(|| self.stood.clone()));
        // With several programs the window may not have heard of it yet.
        let said: Option<BTreeSet<_>> = self.plan.service.then(|| self.everyone.street().window.values().flat_map(|(_, outs)| outs).filter(|o| o["failed"].is_string()).flat_map(names).collect());
        let again = self.tries_again(step);
        self.does(step);
        let as_before = self.stands_now(&before, again.then_some(step));
        // A new file doesn't know it, so there it goes if its program hands it in once more.
        let handed_in_anew = |n: &str| self.world.broken().0 > 0 && self.everyone.street().things[n].by == Other;
        if !as_before {
            // It was tried again, so it goes.
        } else if self.everyone.street().excused {
            // The disk was full when it was given up, and Corvy ended all the same.
        } else if let Some(n) = before.iter().filter(|(n, _)| !handed_in_anew(n)).find(|(n, failed)| **failed && said.as_ref().is_none_or(|said| said.contains(*n)) && self.stood.get(*n) == Some(&false)).map(|(n, _)| n) {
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
        self.stands_now(&before, again.then_some(step));
    }

    /// Says whether nothing was tried again.
    fn stands_now(&mut self, before: &BTreeMap<&'static str, bool>, again: Option<Step>) -> bool {
        let (stands, again) = (self.standing(), again.or(self.tried.take()));
        if stands.is_none() {
            self.tried = again;
        }
        self.stood = stands.unwrap_or_else(|| before.clone());
        if let Some(step) = again {
            self.tried_again(before, step);
        }
        again.is_none()
    }

    /// The window is at it, and what it does last is that.
    fn tries_again(&self, step: Step) -> bool {
        let did = || self.steps.iter().rev().find(|s| matches!(s, Press | Twice | Come(_) | TakeBack(_) | Anew | Type | Again(_)));
        matches!(step, Again(_) | Retries | Goes(Retry, _)) || (matches!(step, Goes(Window, _)) && matches!(did(), Some(Again(_))))
    }

    fn does(&mut self, step: Step) {
        let late = self.world.broken().2;
        self.goes_through(step);
        if late && !self.world.broken().2 {
            self.broke();
        }
        if self.plan.may.full + self.plan.may.shut == 0 || !self.world.is_free(WINDOW) {
            return;
        }
        let written = self.world.file(turns::SHELF);
        if written != self.written {
            // It could be written down after all: what was said about that is over.
            (self.written, self.wrote) = (written, true);
            let waits = self.lies().iter().any(|(_, lies)| !lies.outs.is_empty());
            // Unless it was another program that wrote something, or it is about another chat.
            let not_yet = self.look(|chats| chats.values().any(|c| c.unsaved)) == Some(true);
            let warned = &mut self.everyone.street().warned;
            *warned = [warned[0] && (!waits || not_yet), warned[1] && not_yet];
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
                let (outbox, everyone) = (self.outbox().unwrap(), self.everyone.clone());
                self.sets_out(Window, move || {
                    outbox.shelf.keep(chat, words.into(), None).unwrap();
                    everyone.street().things.insert(words, Thing { chat, by: Window, ours: false, place: 0, stands: Stands::Typed, maybe: false, answers: false, draft: true, slept: Duration::ZERO });
                });
            }
            Press => {
                let Written { chat, words, files, later, anew } = self.plan.written[self.pressed];
                (self.pressed, self.typed) = (self.pressed + 1, false);
                let id = self.number();
                let replaces = anew.then(|| refused(words));
                if let Some(old) = &replaces {
                    let of = |n: &&'static str| (*n, (old.clone(), !files.is_empty()));
                    self.everyone.street().anew.extend([words].iter().chain(files).map(of));
                }
                if later {
                    self.places.insert(id, (self.plan.written[self.pressed - 1], self.world.wall()));
                    self.writes(Window, chat, &[words]);
                    let place = Out { id: id.into(), at: self.world.wall(), text: words.into(), waits: true, replaces, ..Default::default() };
                    self.posts(chat, vec![place], None);
                } else {
                    self.writes(Window, chat, &[&[words], files].concat());
                    let mut parts = self.parts(id, words, files);
                    parts.last_mut().unwrap().replaces = replaces;
                    self.posts(chat, parts, None);
                }
            }
            Else => {
                let Written { chat, words, files, .. } = self.plan.others[self.others];
                let parts = self.next_out.take().unwrap_or_else(|| self.comes_next());
                self.others += 1;
                self.writes(Other, chat, &[&[words], files].concat());
                self.came = Some((chat, parts.clone()));
                if self.plan.service {
                    let everyone = self.everyone.clone();
                    self.sets_out(Other, move || door_takes(&everyone, chat, parts, false));
                } else {
                    self.calls_post(Other, chat, parts, None);
                }
            }
            Doubts => {
                self.may.doubt -= 1;
                let (chat, parts) = self.came.clone().unwrap();
                let mine: Vec<&'static str> = parts.iter().flat_map(|p| names(&json!(p))).collect();
                // It heard that it couldn't be written down: now it is written anew.
                if self.everyone.street().those(&mine).any(|t| t.stands == Stands::TurnedAway) {
                    self.writes(Other, chat, &mine);
                }
                // What never came through the door is handed in in this moment.
                if self.lies().iter().all(|(_, lies)| lies.outs.iter().all(|o| o.id != parts[0].id)) {
                    self.everyone.street().those(&mine).for_each(|t| t.slept = self.slept);
                }
                let everyone = self.everyone.clone();
                let anew = self.world.broken().0 > 0;
                self.sets_out(Doubt, move || door_takes(&everyone, chat, parts, anew));
            }
            Undoes => {
                self.may.undo -= 1;
                let (_, parts) = self.came.clone().unwrap();
                let (id, mine, everyone) = (parts[0].id.clone(), names(&json!(parts[0])), self.everyone.clone());
                everyone.street().those(&mine).filter(|t| t.by == Other && t.stands == Stands::Handed).for_each(|t| t.stands = Stands::Leaves);
                self.sets_out(Undo, move || {
                    let said = door::takes_back(&shelf(), KEY, &id, None);
                    if matches!(said, Err(No("too_late", _))) && is_put_off(&id) {
                        everyone.wrong("it can't be taken back, and isn't out");
                    }
                    // The window may have closed meanwhile without having written down that it was
                    // taken back there: then it is now.
                    let still = |t: &&mut Thing| t.by == Other && (t.stands == Stands::Leaves || (said.is_ok() && t.stands == Stands::Handed));
                    for thing in everyone.street().those(&mine).filter(still) {
                        thing.stands = if said.is_ok() { Stands::Back } else { Stands::Handed };
                        thing.maybe |= said.as_ref().is_ok_and(|heard| heard.is["unsure"] == true);
                    }
                });
            }
            Forestalls => {
                self.may.early -= 1;
                let parts = self.comes_next();
                let (id, mine, everyone) = (parts[0].id.clone(), names(&json!(parts[0])), self.everyone.clone());
                self.next_out = Some(parts);
                self.sets_out(Undo, move || {
                    let said = door::takes_back(&shelf(), KEY, &id, None);
                    if matches!(said, Err(No("too_late", _))) && is_put_off(&id) {
                        everyone.wrong("it can't be taken back, and isn't out");
                    }
                    // Who hears that there is no such message knows that it never comes.
                    if matches!(said, Err(No("no_message", _))) {
                        everyone.street().never.extend(&mine);
                    }
                    for thing in everyone.street().those(&mine).filter(|_| said.is_ok()) {
                        thing.stands = Stands::Back;
                        thing.maybe |= said.as_ref().is_ok_and(|heard| heard.is["unsure"] == true);
                    }
                });
            }
            Retries => {
                self.may.retry -= 1;
                let (_, parts) = self.came.clone().unwrap();
                let (mine, now, everyone) = (names(&json!(parts[0])), self.slept, self.everyone.clone());
                self.sets_out(Retry, move || {
                    let ended = || everyone.street().ended.is_some();
                    let before = ended();
                    let said = door::again(&shelf(), KEY, &parts[0].id);
                    if said.is_ok() {
                        everyone.street().those(&mine).filter(|t| t.by == Other).for_each(|t| t.slept = t.slept.max(now));
                    }
                    match said {
                        Err(No("key", _)) if !ended() => everyone.wrong("its key has ended, says the door, and it hasn't"),
                        Ok(_) if before => everyone.wrong("it is tried again, although the key has ended"),
                        Err(No("too_late", _)) if is_put_off(&parts[0].id) => everyone.wrong("it can't be tried again, and stands there as not sent"),
                        _ => {}
                    }
                });
            }
            Ends => {
                self.may.ends -= 1;
                let everyone = self.everyone.clone();
                self.sets_out(Ending, move || if shelf().ends(KEY).is_ok_and(|ended| ended) {
                    everyone.street().ended = Some(Default::default());
                });
            }
            Relogs => {
                self.may.login -= 1;
                let street = &mut *self.everyone.street();
                street.logins += 1;
                let all: Vec<String> = street.got.iter().map(|(_, id, _)| id.clone()).collect();
                street.forgotten.extend(all);
            }
            // As setup/last_words.rs does it, which also waits until the bridge has sent it all.
            Swaps => {
                self.may.swaps -= 1;
                let everyone = self.everyone.clone();
                self.sets_out(Setup, move || {
                    let (folder, ada) = (Path::new(FOLDER), "ada");
                    let Some(_held) = handed::waits_for(folder, ada) else { return };
                    let given = || everyone.street().got.iter().filter(|(chat, ..)| *chat == ada).map(|(_, id, _)| id.clone()).collect::<BTreeSet<_>>();
                    let (has, noted) = (given(), handed::since(folder, ada, 0));
                    if let Some(id) = has.iter().find(|id| noted.iter().all(|h| h.number != **id)) {
                        everyone.wrong(format!("the bridge has {id}, and whoever ends it doesn't know"));
                    }
                    turns::stop("ends the bridge");
                    if let Some(id) = given().difference(&has).next() {
                        everyone.wrong(format!("{id} goes to a bridge that is being ended"));
                    }
                });
            }
            Come(id) => {
                let (Written { chat, words, files, anew, .. }, at) = self.places.remove(id).unwrap();
                let mut parts = self.parts(id, words, files);
                parts.last_mut().unwrap().replaces = anew.then(|| refused(words));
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
                self.everyone.street().released.insert(id.into());
                let login = seen["failed"].as_str().is_some_and(|why| why.starts_with("Corvy was set up anew"));
                self.everyone.street().those(&names(&seen)).for_each(|t| t.maybe |= login);
                // The user wants it now, and what stands there with it, whatever others have
                // written down about it by now.
                let failed: Vec<_> = self.everyone.street().window.get(chat).into_iter().flat_map(|(_, outs)| outs).filter(|o| o["failed"].is_string()).flat_map(names).collect();
                self.everyone.street().those(&failed).for_each(|t| t.slept = self.slept);
                if seen["cut"] == true {
                    let words = seen["text"].as_str().unwrap_or_default();
                    let lost: Vec<_> = names(&seen).into_iter().filter(|n| *n != words).collect();
                    self.everyone.street().those(&lost).for_each(|t| t.stands = Stands::GivenUp);
                }
                let outbox = self.outbox().unwrap();
                self.sets_out(Window, move || outbox.again(chat, id, seen["cut"] == true));
            }
            Look(chat) => {
                let there = self.there(chat);
                let outbox = self.outbox().unwrap();
                self.sets_out(Index, move || outbox.arrived(chat, &there));
            }
            LookUp => {
                self.may.finds -= 1;
                let (outbox, everyone) = (self.queue_of(SERVICE).unwrap(), self.everyone.clone());
                self.sets_out(Finds, move || {
                    outbox.finds(|chat, id| everyone.street().found().any(|(on, known)| on == chat && known == id).then(|| format!("${id}")));
                });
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
                (self.full, self.wrote) = (step == Full, false);
                self.may.full -= u8::from(self.full);
                self.world.full(self.full);
                self.everyone.street().full = self.full;
            }
            Shut | Open => {
                (self.shut, self.wrote) = (step == Shut, false);
                self.may.shut -= u8::from(self.shut);
                self.world.shut(self.shut);
            }
            Spoils => {
                self.may.spoils -= 1;
                self.may.undo = 0; // whether it went out before, only the broken one knew
                self.world.spoils();
                (self.written, self.wrote) = (self.world.file(turns::SHELF), false);
                self.broke();
            }
            Crash | CrashAndLater => self.crashes(step == CrashAndLater),
            // What it waits for while it quits is `quit`. Here it is gone at once.
            Close => {
                self.may.close -= 1;
                self.ends();
            }
            Reopen => {
                self.shut = false; // or nobody knows what there was
                self.world.shut(false);
                self.start();
            }
            Dies => {
                self.may.dies -= 1;
                self.world.crash(SERVICE);
                *self.service.lock().unwrap() = None;
                self.forget(|who| matches!(who, Service | Serves(_) | Finds));
                self.works[SERVICE].clear();
                self.everyone.street().out.retain(|program| *program != SERVICE);
                self.serve();
            }
        }
    }

    fn number(&mut self) -> &'static str {
        self.count += 1;
        name(&self.count.to_string())
    }

    /// What the other program hands in next.
    fn comes_next(&mut self) -> Vec<Out> {
        let (Written { words, files, .. }, id) = (self.plan.others[self.others], self.number());
        let mut parts = self.parts(id, words, files);
        if words == THUMB {
            (parts[0].text, parts[0].reacts) = (String::new(), Some(Reacts { to: "$before".into(), emoji: words.into(), on: true }));
        }
        parts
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
            things.insert(name, Thing { chat, by, ours: false, place, stands: Stands::Pressed, maybe, answers: false, draft, slept: self.slept });
        }
    }

    fn posts(&mut self, chat: &'static str, parts: Vec<Out>, instead: Option<&'static str>) {
        self.last = Some((chat, parts.clone(), instead));
        self.calls_post(Window, chat, parts, instead);
    }

    /// As the command `post` does it.
    fn calls_post(&mut self, who: Who, chat: &'static str, parts: Vec<Out>, instead: Option<&'static str>) {
        let (outbox, everyone) = (self.outbox().unwrap(), self.everyone.clone());
        let mine: Vec<&'static str> = parts.iter().flat_map(|p| names(&json!(p))).collect();
        self.sets_out(who, move || {
            let claimed = parts.into_iter().map(|p| {
                let failed = p.file.as_ref().and_then(|f| everyone.claim(&f.id, &p.id).err());
                let unsure = p.recording().is_some_and(|id| { let street = everyone.street(); street.maybe.contains(id) || street.files.get(id).is_some_and(|f| f.maybe) });
                Out { lost: failed.is_some(), failed, unsure, ..p }
            });
            outbox.post(chat, claimed.collect(), instead, if instead.is_none() && who == Window { Field::Emptied } else { Field::Stays });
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
            // What a program took back may be there again meanwhile (`Spoils`).
            for thing in street.those(&mine).filter(|t| t.stands == Stands::Leaves || (t.by == Other && said.is_ok() && t.stands == Stands::Handed)) {
                thing.stands = if said.is_ok() { Stands::Back } else { Stands::Handed };
                thing.maybe |= said == Ok(true);
            }
            // What was sent anew is there as the one it was for, and not in the field.
            if said.is_ok() && seen["replaces"].is_null() {
                // It isn't there any more if it had been noted that it went.
                let voice = seen["file"]["name"].as_str().filter(|n| n.starts_with(VOICE) && street.files.contains_key(*n)).map(name);
                street.field.push((chat, name(seen["text"].as_str().unwrap_or_default()), voice));
            }
        });
        self.waits_to_take_back = false;
    }

    /// What the window finds of this chat in the index.
    fn there(&self, chat: &str) -> Value {
        let street = self.everyone.street();
        street.found().filter(|(c, _)| *c == chat).map(|(_, id)| json!({ "id": format!("${id}"), "txn": id })).collect::<Vec<_>>().into()
    }

    fn crashes(&mut self, later: bool) {
        self.may.crash = self.may.crash.saturating_sub(1);
        self.ends();
        self.shut = false; // or nobody knows what there was
        self.world.shut(false);
        if later {
            self.slept += Duration::from_secs(660);
            self.world.passes(Duration::from_secs(660), true);
        }
        self.start();
    }

    /// These threads are gone, and what was known about them.
    fn forget(&mut self, which: impl Fn(&Who) -> bool) {
        self.who.retain(|who, _| !which(who));
        self.seen.retain(|who, _| !which(who));
        self.read.retain(|who, _| !which(who));
        self.mine.retain(|who, _| !which(who));
        self.waits.retain(|who, _| !which(who));
        self.met_nobody.retain(|who, _| !which(who));
    }

    /// The file broke, or the last who was still at the broken one is done.
    fn broke(&mut self) {
        let mut known: BTreeSet<&'static str> = self.look(|chats| chats.values().flat_map(|c| &c.outs).flat_map(|o| names(&json!(o))).collect()).unwrap_or_default();
        // What another program took back in this very moment the window didn't hear.
        self.everyone.street().things.iter_mut().filter(|(n, t)| t.stands == Stands::Back && known.contains(*n)).for_each(|(_, t)| t.stands = Stands::Handed);
        // A reaction whose key nobody knows any more goes nowhere, as if that had ended.
        known.remove(THUMB);
        known.extend(self.lies().iter().flat_map(|(_, lies)| &lies.outs).flat_map(|o| names(&json!(o))));
        self.is_lost(|n| known.contains(n));
        // A program hands in again what it heard no end of.
        let ended = |street: &Street, n: &str| { let t = &street.things[n]; t.by != Other || matches!(t.stands, Stands::GivenUp | Stands::Back) || street.has(n) };
        let heard_all = |parts: &[Out]| parts.iter().flat_map(|p| names(&json!(p))).any(|n| ended(&self.everyone.street(), n));
        self.came.take_if(|(_, parts)| heard_all(parts));
    }

    /// What only the broken file had is lost, and the user hears that something is.
    fn is_lost(&self, knows: impl Fn(&str) -> bool) {
        let street = &mut *self.everyone.street();
        let got: BTreeSet<&str> = street.got.iter().flat_map(|(.., names)| names).map(String::as_str).collect();
        let lost = |(n, t): &(&&str, &mut Thing)| matches!(t.stands, Stands::Handed | Stands::Leaves) && !knows(n) && !got.contains(**n);
        street.things.iter_mut().filter(lost).for_each(|(_, t)| t.stands = Stands::GivenUp);
    }

    /// Whether what the window knows doesn't lie there, as that broke, and the window hasn't
    /// written it down anew. None while nobody can look into it.
    fn is_behind(&self) -> Option<bool> {
        let behind = |c: &Chat| self.lay_elsewhere(c) || (c.unsaved && !c.gone.is_empty());
        if self.world.broken().0 == 0 { Some(false) } else { self.look(|chats| chats.values().any(behind)) }
    }

    fn lay_elsewhere(&self, c: &Chat) -> bool {
        let (broken, unknown, _) = self.world.broken();
        broken > 0 && (unknown || ![0, broken + 1].contains(&c.file)) && !(c.outs.is_empty() && c.went.is_empty() && c.gone.is_empty())
    }

    /// The window's program is gone, wherever it was.
    fn ends(&mut self) {
        let behind = self.is_behind() != Some(false);
        self.world.crash(WINDOW);
        if behind {
            let left: BTreeSet<&'static str> = self.lies().iter().flat_map(|(_, lies)| &lies.outs).flat_map(|o| names(&json!(o))).collect();
            self.is_lost(|n| left.contains(n));
            // Nor does the new file know what was taken back here: if the program that handed it
            // in does so again, it goes.
            let street = &mut *self.everyone.street();
            street.things.values_mut().filter(|t| t.by == Other && t.stands == Stands::Back).for_each(|t| t.stands = Stands::GivenUp);
            street.excused = true;
        }
        *self.outbox.lock().unwrap() = None;
        let others = self.plan.service;
        self.forget(|who| *who != Setup && (!others || !matches!(who, Service | Serves(_) | Finds | Other | Doubt | Undo | Retry | Ending)));
        self.works[WINDOW].clear();
        self.places.clear();
        (self.last, self.typed) = (None, false);
        self.waits_to_take_back = false;
        {
            // Copies of files are gone with it. A recording waits until it was sent.
            let mut street = self.everyone.street();
            (street.window, street.field, street.numbers, street.maybe) = Default::default();
            street.out.retain(|program| *program != WINDOW);
            street.files.retain(|_, file| { file.with = None; file.name.starts_with(VOICE) && !file.went });
        }
        self.typed = self.world.within(|| self.what_is_left());
    }

    /// What the crash made of each thing, by what is written down. Says whether what
    /// was written next still stands in the field.
    fn what_is_left(&self) -> bool {
        let next = self.plan.written.get(self.pressed).map_or("", |w| w.words);
        let broke = self.world.broken().0 > 0;
        let lies = shelf().all().unwrap();
        let queued: Vec<&Out> = lies.iter().flat_map(|(_, lies)| &lies.outs).collect();
        let left: Vec<&str> = queued.iter().flat_map(|o| names(&json!(o))).collect();
        // What another program has sent the window finds out when it starts (voice.rs).
        self.everyone.street().files.retain(|id, _| !matches!(shelf().knows_of(id), Ok(Some(Known::Went(_)))));
        let field: Vec<(String, String)> = lies.iter().filter(|(_, lies)| !lies.field.text.is_empty()).map(|(chat, lies)| (chat.clone(), lies.field.text.clone())).collect();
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
            // It stands where it stood when that could last be written down.
            if let Some(i) = left.iter().position(|n| n == name).filter(|_| warned[0]) {
                thing.place = after + i;
            }
            if self.plan.service && thing.by == Other && matches!(thing.stands, Stands::Pressed | Stands::Leaves) {
                thing.place += if warned[0] && !left.contains(name) { after + left.len() } else { 0 };
                continue; // the door is still at it
            }
            thing.maybe |= warned[0];
            let (sent, typed) = (left.contains(name) || got.contains(*name), field.iter().any(|(_, text)| text == name));
            if thing.draft && matches!(thing.stands, Stands::Typed | Stands::Pressed) && sent == typed {
                street.wrong.get_or_insert(format!("after a crash {name} is in {} the field and the queue", if sent { "both" } else { "neither" }));
            }
            // On a full disk the draft stays, and that was said.
            if thing.draft && typed && thing.stands == Stands::Handed && !warned[0] {
                street.wrong.get_or_insert(format!("{name} was handed over, and after a crash it is in the field again"));
            }
            if name.starts_with(VOICE) && !left.contains(name) && street.files.contains_key(*name) {
                // If the file broke, and Corvy ended before the next one knew of it, nobody does.
                thing.maybe |= street.excused || broke;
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
        let of = |o: &Out| { let failed = o.failed.is_some(); [name(&o.text), o.file.as_ref().map_or("", |f| name(&f.name)), o.reacts.as_ref().map_or("", |what| name(&what.emoji))].map(|n| (n, failed)) };
        Some(self.waits_now()?.iter().flat_map(|(_, o)| of(o)).filter(|(n, _)| !n.is_empty()).collect())
    }

    /// What is tried again counts as written now.
    fn tried_again(&self, before: &BTreeMap<&'static str, bool>, step: Step) {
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
            thing.ours = thing.by == Other && !matches!(step, Retries | Goes(Retry, _));
        }
    }

    /// What just arrived has overtaken nothing that could go too. Two who write at the
    /// same time have no order between them. Nor have those of another program once the file
    /// broke: the next one knows only what it hands in again.
    fn came_in_order(&self, got: usize, before: &BTreeMap<&'static str, bool>) {
        if self.everyone.street().got.len() == got {
            return;
        }
        let broke = self.world.broken().0 > 0;
        // Given up while nobody could look into the window.
        let failed: BTreeSet<&'static str> = self.lies().iter().flat_map(|(_, lies)| &lies.outs).filter(|o| o.failed.is_some()).flat_map(|o| names(&json!(o))).collect();
        let street = &mut *self.everyone.street();
        for (chat, _, came) in &street.got[got..] {
            for n in came {
                let Some((place, by)) = street.things.get(n.as_str()).map(|t| (t.place, (t.by, t.ours))).filter(|(_, (by, _))| !broke || *by != Other) else { continue };
                let had = |name: &str| street.got.iter().any(|(.., names)| names.iter().any(|n| n == name));
                let left = street.things.iter().find(|(m, t)| t.chat == *chat && (t.by, t.ours) == by && t.place < place && t.stands == Stands::Handed && before.get(*m) == Some(&false) && !failed.contains(*m) && !had(m));
                if let Some((m, _)) = left {
                    street.wrong.get_or_insert(format!("{n} goes before {m}"));
                }
            }
        }
    }

    /// Nothing is given up because nobody is there while it is still new.
    fn was_tried_long_enough(&self, before: &BTreeMap<&'static str, bool>) {
        // What a program has done since the window began to open isn't known there, if nothing
        // can be read any more since. The program hears that it failed.
        if self.plan.service && self.look(|chats| chats.values().any(|c| c.unsaved && !c.read)) == Some(true) {
            return;
        }
        let too_soon = |o: &&Out| o.failed.is_some() && matches!(o.code, Some(Code::Away | Code::Late)) && o.missed() < PACE.young && o.since.is_some_and(|s| s.elapsed() < PACE.patience);
        let found = self.waits_now().and_then(|outs| self.world.within(|| {
            let new = |o: &&Out| names(&json!(o)).iter().any(|n| before.get(n) == Some(&false));
            outs.iter().map(|(_, o)| o).filter(too_soon).find(new).map(|o| o.id.clone())
        }));
        if let Some(id) = found {
            self.everyone.wrong(format!("{id} is given up, and was never tried for long"));
        }
    }

    fn check(&self) {
        let (Some(outs), Some(behind)) = (self.waits_now(), self.is_behind()) else { return };
        let there: BTreeSet<&'static str> = outs.iter().flat_map(|(_, o)| names(&json!(o))).collect();
        let lies: Vec<String> = outs.iter().filter(|(_, o)| o.failed.is_some() && !o.unsure).map(|(_, o)| o.id.clone()).collect();
        // What is written down, and what of it would go by itself after a crash: not a
        // file that wasn't ready yet, as its copy is gone by then, nor a recording that
        // was let go.
        let written = self.lies();
        let street = &mut *self.everyone.street();
        let all = |goes: bool| -> BTreeSet<&'static str> {
            let may = |o: &Out| o.failed.is_none() && !o.waits && (o.content.is_some() || o.file.as_ref().is_none_or(|f| f.name.starts_with(VOICE) && street.files.contains_key(&f.name)));
            let outs = written.iter().flat_map(|(_, lies)| &lies.outs).filter(|o| !goes || may(o));
            outs.flat_map(|o| names(&json!(o))).collect()
        };
        let (written, goes) = (all(false), all(true));
        let mut wrong = vec![];
        // Of what is sent anew and the one it is for the user sees one, and nothing makes both go.
        let leaves = self.world.within(|| turns::shelf::leaves(Path::new(turns::SHELF)));
        for (n, (old, _)) in &street.anew {
            let (got, left) = (street.has(n), leaves.contains(old));
            if left && !got {
                wrong.push(format!("the old one leaves, and {n} isn't there"));
            }
            // As long as it is written down it goes once more at the next start, and is known there.
            if got && !left && !there.contains(n) && !written.contains(n) && street.things[n].stands == Stands::Handed && !street.warned[0] && !street.excused && !behind {
                wrong.push(format!("{n} was sent, and the old one is there again"));
            }
        }
        if let Some((_, o)) = outs.iter().find(|(_, o)| o.replaces.is_some() && (o.lost || o.cut)) {
            wrong.push(format!("{} has lost its file, and doesn't give way to the old one", o.id));
        }
        for (n, thing) in &street.things {
            let (got, waits) = (street.has(n), there.contains(n));
            match thing.stands {
                Stands::Handed if !got && !waits && !self.gives_way(street, n) => wrong.push(format!("{n} is lost")),
                Stands::Handed if !got && !written.contains(n) && !street.warned[0] && !behind && !self.gives_way(street, n) => wrong.push(format!("{n} isn't written down, and nobody said so")),
                Stands::Back if waits => wrong.push(format!("{n} was taken back and still waits")),
                Stands::Back if goes.contains(n) && !street.warned[1] && !behind => wrong.push(format!("{n} was taken back and is still written down, and nobody said so")),
                Stands::Back if got && !thing.maybe => wrong.push(format!("{n} was taken back, and nobody said that it may have arrived")),
                _ => {}
            }
        }
        // Until the window has looked into the next file, it shows what it knew.
        wrong.extend(lies.iter().filter(|_| !street.excused && !behind).filter(|id| street.got.iter().any(|(_, known, _)| known == *id)).map(|id| format!("{id} is said to be not sent, and it was")));
        // What the other program hears is never better or worse than it is.
        let heard = if self.plan.service { self.world.within(|| turns::shelf::all_heard(Path::new(turns::SHELF))) } else { Default::default() };
        let broken = self.world.broken().0 > 0;
        for (id, heard) in &heard {
            let (got, state) = (street.got.iter().any(|(_, known, _)| known == id), heard.is["state"].as_str().unwrap_or_default());
            match state {
                "sent" if !got => wrong.push(format!("its program hears that {id} was sent, and it wasn't")),
                "failed" | "asks" | "gone" if got && heard.is["unsure"] != true && !(broken && (street.excused || behind)) => wrong.push(format!("its program hears that {id} wasn't sent, and it was")),
                "sent" | "failed" | "asks" | "gone" | "waits" => {}
                _ => wrong.push(format!("its program hears nothing of {id}")),
            }
        }
        if let Some(first) = wrong.into_iter().next() {
            street.wrong.get_or_insert(first);
        }
    }

    /// The window has ended since this was sent anew, and its file with it: the old one is there.
    fn gives_way(&self, street: &Street, n: &str) -> bool {
        street.anew.get(n).is_some_and(|(_, file)| *file) && self.steps.iter().any(|step| matches!(step, Crash | CrashAndLater | Close))
    }

    /// Nobody is on their way: nothing may wait for something that never comes, and
    /// the window shows what is.
    fn check_at_rest(&self) {
        if self.wrote && !self.full && !self.shut && self.look(|chats| chats.values().any(|c| c.unsaved)) == Some(true) {
            self.everyone.wrong("what couldn't be written down isn't, now that it can be");
        }
        for program in [WINDOW, SERVICE] {
            // What each knows is what lies there, once nobody has anything to do.
            let there: Vec<(String, u64)> = self.lies().iter().filter(|(_, lies)| !lies.outs.is_empty()).map(|(chat, lies)| (chat.clone(), self.mark_of_outs(&lies.outs))).collect();
            let known = self.look_into(program, |chats| {
                let all = chats.iter().filter(|(_, c)| !c.outs.is_empty()).map(|(chat, c)| (chat.clone(), self.mark_of_outs(&c.outs)));
                (!chats.values().any(|c| c.unsaved)).then(|| all.collect::<Vec<_>>())
            });
            let hears = self.who.get(if program == WINDOW { &Role } else { &Service }).is_some_and(|n| matches!(self.world.at(*n), At::Hears { .. }));
            // That what lies there is broken shows once somebody wants to read it.
            if hears && !self.world.broken().1 && known.flatten().is_some_and(|known| known != there) {
                self.everyone.wrong(format!("{} doesn't know what others have written down", ["the window", "who sends without it"][program]));
            }
        }
        if self.plan.service {
            let sends = self.world.locked().iter().any(|(at, _)| at.ends_with("sending.lock"));
            // What waits for its files holds up those behind it.
            let mut firsts = BTreeMap::new();
            let waits: Vec<(String, Out)> = self.waits_now().unwrap().into_iter().filter(|(_, o)| o.failed.is_none()).collect();
            waits.iter().for_each(|(chat, o)| { firsts.entry(chat).or_insert(o); });
            // Only the window can make a recording ready: until one opens it may wait, while
            // it is still new.
            let left = |o: &Out| self.closed() && o.content.is_none() && self.world.within(|| o.missed()) < PACE.young && o.file.as_ref().is_some_and(|f| f.name.starts_with(VOICE));
            if let Some(o) = firsts.values().find(|o| !o.waits && !left(o)) {
                self.everyone.wrong(format!("{} waits for ever{}", o.id, if sends { "" } else { ", as nobody sends" }));
            }
            // Whoever handed one in that stands behind it knows why it waits, and only then.
            let behind = |chat: &String, o: &Out| left(firsts[chat]) && firsts[chat].id != o.id;
            if let Some((_, o)) = waits.iter().find(|(chat, o)| o.by.is_some() && (o.held.as_deref() == Some(BEHIND)) != behind(chat, o)) {
                self.everyone.wrong(format!("its program hears something else of {} than what holds it up", o.id));
            }
        }
        if self.closed() {
            return;
        }
        let Some(chats) = self.look(|chats| {
            let one = |(chat, c): (&String, &Chat)| {
                let stuck = c.outs.iter().find(|o| o.failed.is_none()).filter(|o| !o.waits).map(|o| o.id.clone());
                (chat.clone(), stuck, c.works || c.outs.iter().any(|o| o.goes), c.outs.iter().map(|o| o.id.clone()).collect::<Vec<_>>(), c.shown())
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
                let there = waits.iter().find(|id| street.found().any(|(_, known)| known == *id)).cloned();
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
        if self.closed() {
            self.take(Reopen);
        }
        for _ in 0..600 {
            if self.wrong().is_some() {
                return;
            }
            let way = self.on_their_way();
            let step = way.first().copied().or_else(|| self.may().into_iter().find(|s| matches!(s, Again(_) | Look(_) | Come(_))));
            let Some(step) = step else {
                self.check_at_rest();
                let there = self.standing().unwrap_or_default();
                let street = &mut *self.everyone.street();
                let lost = street.things.iter().find(|(n, t)| t.stands == Stands::Handed && !street.has(n) && !there.contains_key(*n) && !self.gives_way(street, n));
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
        // Whether it could go on is known from the rest, except if it hears of others.
        let hears = |n: usize| matches!(self.world.at(n), At::Hears { .. }).then(|| (self.world.can(n), self.world.may_be_up(n)));
        let who: Vec<_> = self.who.iter().map(|(who, n)| (who, label(&self.world.at(*n)), (self.seen[who], self.read.get(who)), stirred(who), hears(*n))).collect();
        let mine: Vec<_> = self.mine.iter().map(|(who, mine)| {
            let (To(chat) | Serves(chat)) = who else { unreachable!() };
            let same = self.look_into(usize::from(matches!(who, Serves(_))), |chats| chats.get(*chat).is_some_and(|c| c.outs.iter().any(|o| o.id == mine.id && o.since == mine.since)));
            (who, self.world.within(|| mark_of_out(mine)), same)
        }).collect();
        let chats = [WINDOW, SERVICE].map(|program| self.look_into(program, |chats| self.mark_of(chats)));
        let disk = self.mark_of_what_lies_there();
        let street = self.everyone.street();
        let got: BTreeSet<_> = street.got.iter().map(|(_, id, names)| (id, names)).collect();
        let window: Vec<_> = street.window.iter().map(|(chat, (_, outs))| (chat, outs.iter().map(mark_of_shown).collect::<Vec<_>>())).collect();
        let mut things: Vec<_> = street.things.iter().map(|(n, t)| (t.place, *n, t.stands, t.maybe, (t.answers, t.draft, t.ours, self.slept - t.slept >= PACE.young))).collect();
        things.sort_by_key(|(place, ..)| *place);
        let things: Vec<_> = things.into_iter().map(|(_, n, stands, maybe, answers)| (n, stands, maybe, answers)).collect();
        let last = self.last.as_ref().filter(|_| self.may.twice > 0).map(|(_, parts, instead)| (parts.iter().map(|p| p.id.clone()).collect::<Vec<_>>(), instead));
        mark((
            (who, mine, chats, disk),
            (got, window, things, &street.field, &street.files, &street.maybe, street.warned, street.excused),
            (self.may, self.pressed, self.others, self.typed, self.places.keys().collect::<Vec<_>>(), last, (self.full, self.shut, self.wrote)),
            (self.tried.is_some(), self.world.locked(), self.closed(), self.came.is_some(), self.next_out.is_some()),
            (&street.never, &street.ended, &street.released, street.logins, &street.forgotten),
            self.mark_of_what_the_bridge_has(),
        ))
    }

    fn mark_of_what_the_bridge_has(&self) -> u64 {
        let has = self.world.within(|| handed::since(Path::new(FOLDER), "ada", 0));
        mark(has.into_iter().map(|h| (h.number, h.event)).collect::<BTreeSet<_>>())
    }

    fn mark_of_outs(&self, outs: &[Out]) -> u64 {
        self.world.within(|| mark(outs.iter().map(mark_of_out).collect::<Vec<_>>()))
    }

    fn mark_of_what_a_crash_leaves(&self) -> u64 {
        let disk = self.mark_of_what_lies_there();
        let street = self.everyone.street();
        let got: BTreeSet<_> = street.got.iter().map(|(_, id, names)| (id, names)).collect();
        let recordings: Vec<_> = street.files.values().filter(|f| f.name.starts_with(VOICE)).map(|f| (f.name, f.maybe, f.went)).collect();
        let mut things: Vec<_> = street.things.iter().map(|(n, t)| (t.place, *n, t.stands, t.maybe, (t.answers, t.draft, t.ours, self.slept - t.slept >= PACE.young))).collect();
        things.sort_by_key(|(place, ..)| *place);
        let things: Vec<_> = things.into_iter().map(|(_, n, stands, maybe, answers)| (n, stands, maybe, answers)).collect();
        mark((disk, got, recordings, things, street.warned, street.excused, self.may, self.pressed, self.others, (self.full, self.shut, self.wrote, street.logins, &street.forgotten, &street.never)))
    }

    fn mark_of(&self, chats: &BTreeMap<String, Chat>) -> u64 {
        let one = |(chat, c): (&String, &Chat)| {
            let outs: Vec<u64> = c.outs.iter().map(mark_of_out).collect();
            let went: Vec<_> = c.went.iter().map(|o| (o.id.clone(), o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT))).collect();
            let told: Vec<u64> = c.told.as_array().into_iter().flatten().map(mark_of_shown).collect();
            mark((chat, outs, went, told, &c.known, c.gone.keys().collect::<Vec<_>>(), c.works, (c.unsaved, self.lay_elsewhere(c)), (c.mine.keys().collect::<Vec<_>>(), c.read, c.unsaved.then_some(&c.there)), c.tries == 0))
        };
        mark(chats.iter().map(one).collect::<Vec<_>>())
    }

    fn mark_of_what_lies_there(&self) -> u64 {
        let one = |(chat, lies): &(String, Lies)| {
            let Lies { field, outs, went, .. } = lies;
            mark((chat, &field.text, &field.reply_to, outs.iter().map(mark_of_out).collect::<Vec<_>>(), went.iter().map(|o| &o.id).collect::<Vec<_>>()))
        };
        let lies = self.lies();
        self.world.within(|| mark((self.world.broken(), turns::shelf::leaves(Path::new(turns::SHELF)), lies.iter().map(one).collect::<Vec<_>>())))
    }

    fn lies(&self) -> Vec<(String, Lies)> {
        self.world.within(|| shelf().all()).unwrap()
    }
}

impl Drop for Run<'_> {
    fn drop(&mut self) {
        [WINDOW, SERVICE, DOOR, SETUP].into_iter().for_each(|program| self.world.crash(program));
    }
}

/// What a program handed in stands there as not sent, in this moment, and could go.
fn is_put_off(id: &str) -> bool {
    turns::shelf::all_heard(Path::new(turns::SHELF)).get(id).is_some_and(|heard| heard.is["state"] == "failed" && heard.is["again"] == true)
}

fn begins_anew(who: Who, at: &At) -> bool {
    match at {
        At::File { at, .. } => at != Path::new(turns::SHELF),
        At::Hears { .. } | At::Sleeps { .. } => true,
        At::Waits { .. } => matches!(who, Role | Service),
        _ => false,
    }
}

fn shelf() -> Shelf {
    Shelf::new(turns::SHELF.into())
}

fn mark(what: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    h.finish()
}

fn mark_of_out(o: &Out) -> u64 {
    let file = o.file.as_ref().map(|f| (&f.id, &f.name));
    let old = (o.since.map(|s| s.elapsed() >= PACE.patience), o.missed() >= PACE.young);
    mark(((&o.id, &o.text, &o.reply_to, file, o.waits, o.content.is_some()), (o.unsure, o.goes, &o.failed, o.code, o.lost, o.cut), (o.asks, &o.held, &o.login), old))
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
        At::File { at, .. } => format!("waits for {}", at.file_name().unwrap().to_string_lossy()),
        At::Hears { .. } => "hears".into(),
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
                // Back where it was on this very way, and nobody else did anything. Only
                // what can't be written down is tried again and again, for a while, and what
                // is for a bridge that is being ended.
                let for_a_while = (plan.service && (run.full || run.shut)) || run.who.contains_key(&Setup);
                if let Some(from) = path.iter().position(|(.., m)| *m == mark).filter(|_| !for_a_while)
                    && path[from..].iter().all(|(may, which, _)| matches!(may[*which], Goes(To(_) | Serves(_), _) | TimeUp(To(_) | Serves(_)))) {
                    return Err((run.steps.clone(), "it goes round in circles".into()));
                }
                break;
            }
            let mut may = run.may();
            // From the same things left behind it always goes on the same way.
            if may.contains(&Crash) && !plan.service && !left_behind.insert(run.mark_of_what_a_crash_leaves()) {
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
        "resent" => Some(Written { anew: true, ..words("ada", "Resent") }),
        "reshown" => Some(Written { anew: true, ..later("ada", "Reshown", &["f.jpg"]) }),
        _ => None,
    });
    let others = asked.split(' ').filter_map(|w| match w {
        "too" => Some(words("ada", "Too")),
        "also" => Some(files("ada", "Also", &["e.mp3"])),
        "thumb" => Some(words("ada", THUMB)),
        _ => None,
    });
    let may = May {
        trouble: many("trouble"), crash: many("crash"), back: many("back"), anew: many("anew"), again: many("again"),
        patience: many("patience"), sleep: many("sleep"), twice: many("twice"), full: many("full"), shut: many("shut"), quit: many("quit"),
        close: many("close"), dies: many("dies"), doubt: many("doubt"), undo: many("undo"), early: many("early"), retry: many("retry"), finds: many("finds"),
        ends: many("ends"), login: many("login"), spoils: many("spoils"), swaps: many("swaps"),
    };
    let (written, others): (Vec<_>, Vec<_>) = (written.collect(), others.collect());
    assert!(many("service") == 0 || others.iter().all(|w| w.files.is_empty()), "the door has made a file ready before it hands it in");
    assert!(many("spoils") == 0 || many("early") == 0, "what never came only the broken one knew");
    assert!(many("close") == 0 || many("service") == 1, "nobody would go on");
    assert!(many("typed") == 0 || many("full") == 0, "it is the page that tries again to write a draft down (reply.js)");
    assert!(many("spoils") == 0 || many("typed") == 0, "it is the page that writes a draft down anew (reply.js)");
    assert!(many("spoils") == 0 || many("login") == 0, "with which login another program tried it only the broken one knew");
    Plan { written, others, may, typed: many("typed") > 0, fine: many("fine") > 0, service: many("service") > 0, away: many("away") > 0 }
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
/// Two programs that can send, and the door.
const TWO: [&str; 12] = [
    "service too doubt trouble", "service hi too undo retry", "service hi crash", "service too full undo", "service hi shut undo too", "service away too back",
    "service too trouble finds", "service picture trouble finds", "service voice trouble finds",
    "service too early trouble doubt", "service hi too early undo", "service too early full",
];
/// The key of the other program ends; and it reacts to something.
const KEYS: [&str; 7] = [
    "service too ends undo", "service too trouble retry ends", "service too shut ends trouble", "service too full ends undo", "service too ends doubt full",
    "service too thumb ends", "service thumb trouble retry undo",
];
/// Corvy gets a new login on its server.
const LOGINS: [&str; 4] = ["hi login trouble again", "hi ho login trouble again again", "voice login trouble back anew", "service too login trouble retry"];
const ONE_FOR_THE_OTHER: [&str; 3] = ["service hi close", "service away too", "service away later"];
/// What is written down breaks, and another file takes its place.
const BROKEN: [&str; 7] = [
    "hi spoils back", "hi spoils trouble crash", "hi spoils full back", "voice spoils back", "service too spoils ends", "service too spoils back doubt", "service hi too spoils",
];
/// Corvy ends a bridge: nothing goes to it meanwhile, and whoever ends it knows what it has.
const BRIDGES: [&str; 8] = [
    "hi ho trouble swaps", "hi yo swaps", "hi trouble crash swaps", "hi patience back swaps",
    "service hi swaps", "service thumb swaps", "service too trouble swaps", "service too dies swaps",
];
/// The user sends anew what the network refused: the old one leaves once the new one is there,
/// and until then only one of the two can go.
const ANEW: [&str; 9] = [
    "resent trouble crash", "resent trouble patience again", "resent back trouble", "resent full crash", "reshown trouble crash", "reshown back crash", "hi reshown back",
    "service resent trouble finds", "service resent close",
];
/// Too many orders to go through all of them.
const MIXED: [&str; 20] = [
    "hi picture song voice yo later ho trouble trouble trouble trouble trouble crash crash back back back anew anew again again again patience sleep twice",
    "hi voice ho broken song trouble trouble trouble back back anew anew again again patience crash",
    "typed hi ho hey yo trouble trouble trouble crash crash back back anew anew again again",
    "hi voice song later full shut crash back back anew trouble trouble again sleep",
    "hi song voice ho fine crash back trouble trouble again full",
    "hi too later also voice trouble trouble trouble back anew again crash patience",
    "service hi voice too song yo close close close dies dies trouble trouble trouble back back anew anew again again patience sleep doubt twice finds finds",
    "service away hi too later voice crash close dies dies trouble trouble doubt back anew again patience finds finds",
    "service hi ho too voice close close full shut crash dies trouble back anew again",
    "service typed hi ho too close close crash dies trouble trouble back again quit fine",
    "service hi too yo close close dies trouble trouble undo retry doubt back anew again patience",
    "service away too hi close full shut dies trouble undo back again doubt finds",
    "service hi too thumb yo close dies ends full shut trouble trouble undo retry doubt again again",
    "service away too hi voice thumb close dies ends login trouble trouble trouble retry again back finds finds",
    "service hi ho too spoils spoils back anew trouble trouble close dies doubt undo retry again",
    "service hi too yo spoils full back anew again close trouble trouble doubt",
    "hi ho yo voice trouble trouble swaps swaps crash back again patience",
    "service hi too yo thumb close close dies crash trouble trouble swaps swaps undo retry back again patience",
    "hi resent reshown voice ho trouble trouble trouble crash crash back back again again patience twice sleep",
    "service resent hi reshown too close close dies crash trouble trouble back again finds patience",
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
fn two_programs_and_the_door_send_what_one_would_in_every_order() {
    holds_in_every_order(&TWO);
}

#[test]
fn what_waits_when_a_key_ends_goes_nowhere_in_every_order() {
    holds_in_every_order(&KEYS);
}

#[test]
fn with_another_login_nothing_goes_twice_unless_the_user_wants_it_in_every_order() {
    holds_in_every_order(&LOGINS);
}

#[test]
fn one_program_goes_on_where_the_other_has_ended_in_every_order() {
    holds_in_every_order(&ONE_FOR_THE_OTHER);
}

#[test]
fn what_waits_goes_into_the_next_file_when_one_breaks_in_every_order() {
    holds_in_every_order(&BROKEN);
}

#[test]
fn a_bridge_that_is_being_ended_gets_nothing_and_what_it_has_is_known_in_every_order() {
    holds_in_every_order(&BRIDGES);
}

#[test]
fn what_is_sent_anew_or_the_old_one_is_there_in_every_order() {
    holds_in_every_order(&ANEW);
}

#[test]
fn and_so_they_do_in_long_ways_at_random() {
    MIXED.iter().for_each(|asked| at_random(asked, &plan(asked), 0, 250));
}

/// To look for more, in every order or at random:
/// PLANS="hi ho crash, voice back anew" cargo test -p inbox looks_around -- --nocapture
/// RUNS=20000 FIRST=250 cargo test -p inbox looks_around -- --nocapture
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

/// "Try again" was pressed while Corvy found out that the file was gone: the words went
/// alone, and nobody said so.
#[test]
fn only_the_words_go_if_the_user_saw_that_the_file_is_gone() {
    stays_right("song trouble crash again fine", &[
        Press, Goes(Window, Well), Goes(Window, Well), Goes(ADA, Well), Goes(ADA, Mistake), Goes(ADA, Well), Crash,
        Goes(Start, Well), Goes(Start, Well), Again("1-0"), Goes(Start, Well), Goes(Window, Well), Goes(Window, Well),
    ]);
}

/// While the window opened, its program tried one again that stood there as not sent, and it
/// went. Then the file broke: the window only knew what it had read before that.
#[test]
fn what_its_program_may_have_tried_again_is_not_said_to_be_not_sent_when_the_file_breaks() {
    let (service, sends, window) = (Goes(Service, Well), Goes(Serves("ada"), Well), Goes(Role, Well));
    stays_right("service too trouble close retry spoils", &[
        Close, service, TimeUp(Service), Else, service, service, service, service, service, service, sends, service, service, sends, Goes(Serves("ada"), Refuses), sends, service, sends,
        Retries, Reopen, Goes(Start, Well), Goes(Start, Well), window, Goes(Retry, Well), service, service, sends, sends, sends,
        Spoils, sends, service, service, sends, service, window, window, window, window,
    ]);
}
