//! `inbox door`: how another program of this user sends (docs/door.md). It starts this one
//! and talks to it in lines of JSON over stdin and stdout; there is no port and no login.
//! What it hands in lies on the shelf with all the rest that waits (shelf.rs), and goes
//! from there like what is written in the window. This program sends nothing itself.
//!
//! It knows nothing by heart but what was said in this conversation. Each request is one
//! step with what lies there: whether the key still counts, whether the number is known,
//! and what becomes of it. So it may end at any time.

use crate::config::{index_path, Owner};
use crate::files::no_room;
use crate::marks::{take_out, MaybeGone};
use crate::matrix::{is_final, reason, refusal, Client};
use crate::moment::Moment;
use crate::outbox::{gone, now, tries_again, Out, Reacts};
use crate::programs::{asks, checksum, ends, is_name, who, Asked, May};
use crate::query::A_CHAT_SQL;
use crate::react::{self, there};
use crate::shelf::{Heard, Leaves, Lies, Shelf};
use crate::store::Store;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufRead, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

mod beside;
mod files;
use beside::Beside;
use files::{Job, Workers};

/// The longest text, in bytes: the server takes messages of 64 KB, and in JSON a text
/// may get longer.
const MOST: usize = 30_000;
/// No line is longer.
const LINE: u64 = 1 << 20;

const CAN: [&str; 7] = ["send", "react", "file", "again", "take_back", "seen", "revoke"];

/// Why nothing was taken over: the word for it, and a sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct No(pub &'static str, pub String);

fn no<T>(what: &'static str, why: impl Into<String>) -> Result<T, No> {
    Err(No(what, why.into()))
}

fn ended<T>() -> Result<T, No> {
    no("key", "This program may no longer send messages as you. Let it ask again, then allow it on your Mac.")
}

fn later<T>(e: &anyhow::Error) -> Result<T, No> {
    if cfg!(not(test)) {
        eprintln!("inbox door: {e:#}");
    }
    no("later", if no_room(e) { "Your Mac’s disk is full." } else { "Corvy can’t read or write anything right now." })
}

const NO_MESSAGE: &str = "There is no such message.";

/// Why the server didn't give a file. Nobody there or no time: that passes. `gone`: what
/// it is called that there is none.
fn not_given<T>(e: &anyhow::Error, gone: &'static str) -> Result<T, No> {
    match refusal(e) {
        None | Some(429 | 502..=504) => later(e),
        Some(500..) => no("other", reason(e)),
        Some(_) => no(gone, reason(e)),
    }
}

/// When this line came, as if of the time since only that counted in which the Mac slept:
/// what stands behind a long video isn't too old because that took so long.
fn came(line: &Value) -> Option<i64> {
    let (at, since): (i64, Moment) = serde_json::from_value(line["came"].clone()).ok()?;
    Some(at.saturating_add(since.elapsed().as_millis() as i64))
}

// --- each of these is one step -------------------------------------------------------

/// Puts this behind all that waits in the chat. The same again changes nothing, and one that
/// was taken back before it came is gone.
pub fn hands_in(shelf: &Shelf, key: &str, chat: &str, out: Out) -> Result<Heard, No> {
    let (id, sum) = (out.id.clone(), out.sum.clone());
    // From when it came it gets older, however long it takes to write it down.
    let came = out.came.or_else(|| Some(now()));
    let done = shelf.change_for(key, chat, &id, |lies, program| {
        if !lies.known.contains_key(&id) {
            lies.outs.push(Out { by: Some(program.name.clone()), came, ..out });
        }
        who(&program.name)
    });
    match done {
        Err(e) => later(&e),
        Ok(None) => ended(),
        Ok(Some((by, Some(heard)))) if heard.by == by && (heard.sum == sum || heard.never_came()) => Ok(heard),
        Ok(Some(_)) => is_taken(),
    }
}

/// When it was written, as the program says. What can't be is now.
fn written(at: Option<i64>) -> i64 {
    /// 2020, in milliseconds. Whoever says it in seconds means something before that.
    const FIRST: i64 = 1_577_836_800_000;
    let now = now();
    at.filter(|at| (FIRST..now).contains(at)).unwrap_or(now)
}

fn is_taken<T>() -> Result<T, No> {
    no("taken", "This number is another message already.")
}

/// Changes one that this program has handed in. `new`: what to do with a number that nobody
/// has handed in yet; it gets the name of the program.
fn changes(shelf: &Shelf, key: &str, id: &str, new: impl Fn(&mut Lies, String) -> Result<(), No>, how: impl Fn(&mut Lies) -> Result<(), No>) -> Result<Heard, No> {
    loop {
        let chat = match shelf.heard(id) {
            Err(e) => return later(&e),
            Ok(heard) => heard.map(|heard| heard.chat).unwrap_or_default(),
        };
        let done = shelf.change_for(key, &chat, id, |lies, program| {
            let by = who(&program.name);
            match lies.heard.get(id) {
                // Another door has handed it in this very moment, for a chat that wasn't looked at.
                Some(heard) if heard.chat != chat => None,
                Some(heard) if heard.by == by && !chat.is_empty() => Some(how(lies)),
                None if !lies.known.contains_key(id) => Some(new(lies, by)),
                _ => Some(none()),
            }
        });
        return match done {
            Err(e) => later(&e),
            Ok(None) => ended(),
            Ok(Some((None, _))) => continue,
            Ok(Some((Some(done), heard))) => done.and(heard.ok_or_else(|| No("no_message", NO_MESSAGE.into()))),
        };
    }
}

fn none<T>() -> Result<T, No> {
    no("no_message", NO_MESSAGE)
}

fn is_number(id: &str) -> bool {
    (16..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

/// What the user wrote stays: only they say that it goes, however late it is.
pub fn again(shelf: &Shelf, key: &str, id: &str) -> Result<Heard, No> {
    changes(shelf, key, id, |_, _| none(), |lies| {
        if lies.heard[id].is["state"] == "asks" {
            return no("locked", "This can only be sent in Corvy’s window.");
        }
        let by = lies.heard[id].by.clone();
        let mine = |o: &Out| !o.asks && o.by.as_deref().is_some_and(|name| who(name) == by);
        if tries_again(&mut lies.outs, id, mine) { Ok(()) } else { no("too_late", "This one can’t be tried again.") }
    })
}

/// One that the network has refused is on the server, and leaves the chat, too (`clears`).
/// What isn't here yet never comes any more: another door of this program may be about to hand
/// it in. `chat`: where it is on its way to through this one. Else there is no such message.
pub fn takes_back(shelf: &Shelf, key: &str, id: &str, chat: Option<&str>) -> Result<Heard, No> {
    let never = |lies: &mut Lies, by: String| {
        lies.heard.insert(id.into(), Heard::never(by, chat.unwrap_or_default()));
        if chat.is_some() { Ok(()) } else { none() }
    };
    changes(shelf, key, id, never, |lies| {
        if let Some(place) = lies.outs.iter().position(|o| o.id == id) {
            if lies.outs[place].goes {
                return no("too_late", "It is on its way already.");
            }
            lies.outs.remove(place);
            return Ok(());
        }
        let heard = lies.heard.get_mut(id).expect("it is there");
        match heard.is["state"].as_str() {
            Some("gone") => {}
            Some("failed") => {
                heard.leaves = heard.is["event_id"].as_str().map(String::from);
                heard.is = gone(heard.is["unsure"] == true);
            }
            _ => return no("too_late", "It has been sent already."),
        }
        Ok(())
    })
}

// --- one conversation ----------------------------------------------------------------

enum Event {
    /// None: one that can't be read.
    Line(Option<Value>),
    /// Something lies there that didn't before, maybe.
    Changed,
    /// The file with this number of `Busy` is ready, for this chat; or why it can't go.
    Ready(u64, String, Result<Box<Out>, No>),
    Over,
}

fn say(line: &Value) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn says_no(n: Option<&Value>, No(what, why): No) -> std::io::Result<()> {
    let mut line = json!({ "no": what, "why": why });
    n.into_iter().for_each(|n| line["n"] = n.clone());
    say(&line)
}

fn tells_no(n: Option<&Value>) -> impl Fn(No) + '_ {
    move |why| drop(says_no(n, why))
}

fn shown(id: &str, heard: &Heard) -> Value {
    let mut is = heard.is.clone();
    (is["id"], is["v"]) = (id.into(), heard.v.into());
    is
}

/// Says something to a program that may have gone. What it asked for is done all the same.
fn tells(line: &Value) {
    let _ = say(line);
}

/// Comes back when the conversation is over.
pub fn serve() -> anyhow::Result<()> {
    let (tell, events) = channel();
    let lines = tell.clone();
    std::thread::spawn(move || {
        reads(&lines);
        let _ = lines.send(Event::Over);
    });
    let hello = loop {
        match events.recv()? {
            Event::Line(line) => break line,
            Event::Changed | Event::Ready(..) => {}
            Event::Over => return Ok(()),
        }
    };
    let Some(hello) = hello.filter(|line| line["hello"].is_u64()) else {
        return Ok(says_no(None, No("bad", "Say hello first.".into()))?);
    };
    let Some(key) = hello.get("key").filter(|key| !key.is_null()) else { return Ok(agent(&events)?) };
    let digits = |key: &&str| key.len() == 64 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let Some(key) = key.as_str().filter(digits).map(checksum) else {
        return Ok(says_no(None, No("bad", "A key is 64 hexadecimal digits.".into()))?);
    };
    let files = Workers::new(&tell);
    std::thread::spawn(crate::files::sweep);
    std::thread::spawn(move || {
        let shelf = Shelf::new(Shelf::path());
        loop {
            if let Err(e) = shelf.each_change(|| tell.send(Event::Changed).is_ok()) {
                eprintln!("inbox door: {e:#}");
            }
            std::thread::sleep(Duration::from_secs(1));
            if tell.send(Event::Changed).is_err() {
                return;
            }
        }
    });
    let shelf = Shelf::new(Shelf::path());
    let name = match asked(&shelf, &events, &key, &hello["ask"]) {
        Ok(Some(name)) => name,
        Ok(None) => return Ok(()),
        Err(why) => return Ok(says_no(None, why)?),
    };
    let can: Vec<&str> = CAN.into_iter().chain(beside::CAN).collect();
    say(&json!({ "hello": 1, "as": name, "agent": false, "can": can, "most": { "text": MOST } }))?;
    let mut talk = Talk { shelf, beside: Beside::new(&key), key, me: who(&name), files, told: BTreeMap::new(), held: BTreeMap::new(), busy: BTreeMap::new(), n: 0 };
    let is_done = talk.goes_on(&events);
    talk.ends(is_done);
    Ok(())
}

fn reads(tell: &Sender<Event>) {
    let mut input = std::io::stdin().lock();
    loop {
        let mut line = vec![];
        match input.by_ref().take(LINE).read_until(b'\n', &mut line) {
            Err(_) | Ok(0) => return,
            Ok(_) => {}
        }
        let whole = line.ends_with(b"\n") || (line.len() as u64) < LINE;
        if !whole && input.skip_until(b'\n').is_err() {
            return;
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let mut line: Option<Value> = whole.then(|| serde_json::from_slice(&line).ok()).flatten().filter(Value::is_object);
        // It may wait behind a file, and gets older meanwhile.
        line.iter_mut().for_each(|line| line["came"] = json!([now(), Moment::now()]));
        if tell.send(Event::Line(line)).is_err() {
            return;
        }
    }
}

/// Nobody has said yet what agents may write.
fn agent(events: &Receiver<Event>) -> std::io::Result<()> {
    say(&json!({ "hello": 1, "as": "Agent", "agent": true, "can": [], "most": { "text": MOST } }))?;
    while let Ok(Event::Line(line)) = events.recv() {
        match line.as_ref().map(|line| (line.get("n"), line["do"].as_str())) {
            None => says_no(None, No("bad", "This line can’t be read.".into()))?,
            Some((None, _)) => {}
            Some((n, Some("send" | "react" | "file"))) => says_no(n, No("not_here", "Agents may not write in this chat.".into()))?,
            Some((n, _)) => says_no(n, No("unknown", "This Corvy can’t do that for agents.".into()))?,
        }
    }
    Ok(())
}

/// The name under which this key may write. If it asks for that, it waits for the user.
/// None: the program has gone meanwhile.
fn asked(shelf: &Shelf, events: &Receiver<Event>, key: &str, name: &Value) -> Result<Option<String>, No> {
    let denied = || no("denied", "You didn’t allow this program to send messages as you.");
    let right = || shelf.programs(|all| all.iter().find(|p| p.key == key).map(|p| (p.may, p.name.clone()))).or_else(|e| later(&e));
    if name.is_null() {
        return match right()? {
            Some((May::Yes, name)) => Ok(Some(name)),
            Some((May::Asks, _)) => no("asked", "You haven’t answered yet whether this program may send messages as you. The question is in Corvy."),
            Some((May::No, _)) => denied(),
            Some((May::Ended, _)) | None => ended(),
        };
    }
    let Some(name) = name.as_str().filter(|name| is_name(name)) else { return no("bad", "This is no name for a program: one line of at most 40 characters.") };
    let ten = crate::programs::ASKS.as_millis() as i64;
    let (place, until) = match shelf.programs(|all| asks(all, key, name, now())).or_else(|e| later(&e))? {
        Asked::Yes(name) => return Ok(Some(name)),
        Asked::No => return denied(),
        Asked::Ended => return ended(),
        Asked::Other => return no("asked", "Another program is asking right now."),
        Asked::Window(until) => ("window", until),
        Asked::Settings => ("settings", now() + ten),
    };
    let gone = |said: std::io::Result<()>| said.is_err();
    if gone(say(&json!({ "ask": "waits", "in": place }))) {
        return Ok(None);
    }
    loop {
        let left = Duration::from_millis((until - now()).max(0) as u64);
        match events.recv_timeout(left) {
            Err(RecvTimeoutError::Timeout) => return no("nobody", "You haven’t answered. The question is in Corvy’s settings."),
            Err(RecvTimeoutError::Disconnected) | Ok(Event::Over) => return Ok(None),
            Ok(Event::Line(line)) => {
                let n = line.as_ref().and_then(|line| line.get("n"));
                if n.is_some() && gone(says_no(n, No("asked", "You haven’t answered yet whether this program may send messages as you. The question is in Corvy.".into()))) {
                    return Ok(None);
                }
            }
            Ok(Event::Changed | Event::Ready(..)) => match right() {
                Ok(Some((May::Yes, name))) => return Ok(Some(name)),
                Ok(Some((May::No, _))) => return denied(),
                Ok(Some((May::Ended, _)) | None) => return ended(),
                Ok(Some((May::Asks, _))) | Err(_) => {}
            },
        }
    }
}

struct Talk {
    shelf: Shelf,
    /// Its checksum.
    key: String,
    /// Whose it is (`who`).
    me: String,
    beside: Beside,
    files: Workers,
    /// The newest state of each that was said here.
    told: BTreeMap<String, i64>,
    /// By chat, in their order: these couldn't be written down. Nothing overtakes them.
    held: BTreeMap<String, Vec<String>>,
    /// By chat: a file that is being made ready, and what came behind it.
    busy: BTreeMap<String, Busy>,
    /// Of the last of these.
    n: u64,
}

struct Busy {
    /// The how manieth it is. What is heard of one that was stopped is of no use any more.
    n: u64,
    line: Value,
    id: String,
    /// It was handed in before, and it is only looked whether this is the same.
    known: bool,
    stop: Arc<AtomicBool>,
    behind: VecDeque<Value>,
}

impl Talk {
    /// Whether all that was asked for is done when it is over. Else the key has ended.
    fn goes_on(&mut self, events: &Receiver<Event>) -> bool {
        let mut over = false;
        loop {
            // What became of the others, too, which may have changed with this one.
            match self.shelf.news(&self.key) {
                Ok(Some(news)) => for (id, heard) in news {
                    if self.told.get(&id).is_none_or(|told| *told < heard.v) {
                        self.told.insert(id.clone(), heard.v);
                        tells(&json!({ "is": shown(&id, &heard) }));
                    }
                },
                Ok(None) => {
                    ended().unwrap_or_else(tells_no(None));
                    return false;
                }
                Err(e) => eprintln!("inbox door: {e:#}"), // it looks again now and then
            }
            // The caller has gone. What it asked for is still done.
            if over && self.busy.is_empty() {
                return true;
            }
            let goes_on = match events.recv() {
                Ok(Event::Line(Some(line))) => self.hears(line),
                Ok(Event::Line(None)) => {
                    tells_no(None)(No("bad", "This line can’t be read.".into()));
                    true
                }
                Ok(Event::Ready(n, chat, done)) => self.is_ready(n, &chat, done),
                Ok(Event::Changed) => self.lets_go(),
                Ok(Event::Over) => {
                    over = true;
                    true
                }
                Err(_) => false,
            };
            if !goes_on {
                return false;
            }
        }
    }

    /// Nothing of a file stays that isn't ready yet.
    fn ends(self, is_done: bool) {
        self.busy.values().for_each(|file| file.stop.store(true, Ordering::Relaxed));
        self.files.ends();
        if is_done {
            self.beside.ends();
        }
    }

    /// One line, or that it waits. False: the conversation is over.
    fn hears(&mut self, line: Value) -> bool {
        let Some(n) = line.get("n").cloned() else { return true };
        let what = line["do"].as_str().unwrap_or_default();
        if beside::CAN.contains(&what) {
            self.beside.takes(line);
            return true;
        }
        if what == "take_back" {
            let done = self.takes_back(&line);
            return self.answers(&n, done) && self.lets_go();
        }
        let is_behind = |chat: &str, file: &Busy| match what {
            "send" | "react" | "file" => line["chat_id"] == chat,
            "again" => file.has(&line["id"]),
            _ => false,
        };
        if let Some((_, file)) = self.busy.iter_mut().find(|(chat, file)| is_behind(chat, file)) {
            file.behind.push_back(line);
            return true;
        }
        let done = self.does(&line);
        self.answers(&n, done)
    }

    fn answers(&mut self, n: &Value, done: Result<Done, No>) -> bool {
        let (is_key, is_over) = (matches!(done, Err(No("key", _))), matches!(done, Ok(Done::Over)));
        match done {
            Ok(Done::Is(id, heard)) => {
                self.told.insert(id.clone(), heard.v);
                tells(&json!({ "n": n, "is": shown(&id, &heard) }));
            }
            Ok(Done::Ok | Done::Over) => tells(&json!({ "n": n, "ok": {} })),
            Ok(Done::Later) => {}
            Err(why) => tells_no((!is_key).then_some(n))(why),
        }
        !is_key && !is_over
    }

    /// A file is ready, or can't go.
    fn is_ready(&mut self, n: u64, chat: &str, done: Result<Box<Out>, No>) -> bool {
        let Some(file) = self.busy.get(chat).filter(|file| file.n == n) else { return true };
        let done = done.and_then(|out| match out.sum.is_empty() {
            false => self.takes(&file.line, chat, *out),
            // Its number is known, and its file is gone.
            true => changes(&self.shelf, &self.key, &file.id, |_, _| none(), |_| Ok(())).or_else(|why| if why.0 == "no_message" { is_taken() } else { Err(why) }),
        });
        self.is_over(chat, done)
    }

    /// Then it is the turn of what came behind it.
    fn is_over(&mut self, chat: &str, done: Result<Heard, No>) -> bool {
        let Some(file) = self.busy.remove(chat) else { return true };
        file.stop.store(true, Ordering::Relaxed);
        let done = self.settles(chat, &file.id, done);
        self.answers(&file.line["n"], done) && file.behind.into_iter().all(|line| self.hears(line))
    }

    /// It waits for nothing: what is on its way goes no further (`lets_go`), and what stands
    /// behind a file is gone when its turn comes.
    fn takes_back(&mut self, line: &Value) -> Result<Done, No> {
        let Some(id) = line["id"].as_str() else { return no("bad", "It doesn’t say which one.") };
        if !is_number(id) {
            return none(); // and never will be
        }
        // What waited for it can go on.
        self.held.values_mut().for_each(|held| held.retain(|held| held != id));
        let chat = self.busy.iter().find(|(_, file)| file.has(&line["id"])).map(|(chat, _)| chat.as_str());
        takes_back(&self.shelf, &self.key, id, chat).map(|heard| Done::Is(id.into(), heard))
    }

    /// Of a file that is on its way and was taken back meanwhile, here or through another door,
    /// the server gets no more.
    fn lets_go(&mut self) -> bool {
        let back = |file: &Busy| self.shelf.heard(&file.id).ok().flatten().filter(|heard| heard.by == self.me && heard.is["state"] == "gone");
        let one = self.busy.iter().filter(|(_, file)| !file.known).find_map(|(chat, file)| Some((chat.clone(), back(file)?)));
        one.is_none_or(|(chat, heard)| self.is_over(&chat, Ok(heard)) && self.lets_go())
    }

    fn does(&mut self, line: &Value) -> Result<Done, No> {
        let what = line["do"].as_str().unwrap_or_default();
        match what {
            "send" | "react" | "file" => self.hands_in(line, what),
            "again" => {
                let Some(id) = line["id"].as_str() else { return no("bad", "It doesn’t say which one.") };
                // One that was locked since isn't there for it any more.
                let locked = |chat: &str| Store::open_read(&index_path())?.is_locked(chat);
                if let Ok(Some(heard)) = self.shelf.heard(id) && locked(&heard.chat).unwrap_or(false) {
                    return no("no_chat", "There is no such chat.");
                }
                again(&self.shelf, &self.key, id).map(|heard| Done::Is(id.into(), heard))
            }
            "seen" => {
                let Some(of) = line["of"].as_object() else { return no("bad", "It doesn’t say what was seen.") };
                let of = of.iter().filter_map(|(id, v)| Some((id.clone(), v.as_i64()?))).collect();
                match self.shelf.seen(&self.key, &of) {
                    Ok(Some(())) => Ok(Done::Ok),
                    Ok(None) => ended(),
                    Err(e) => later(&e),
                }
            }
            "revoke" => match self.shelf.programs(|all| ends(all, &self.key, now())) {
                Ok(_) => Ok(Done::Over),
                Err(e) => later(&e),
            },
            _ => no("unknown", "This Corvy can’t do that."),
        }
    }

    fn hands_in(&mut self, line: &Value, what: &str) -> Result<Done, No> {
        let word = |name: &str| line[name].as_str().map(String::from);
        let Some(id) = word("id").filter(|id| is_number(id)) else { return no("bad", "This is no number: 16 to 64 letters, digits, - or _.") };
        let Some(chat) = word("chat_id") else { return no("bad", "It doesn’t say for which chat.") };
        let mut out = Out { id: id.clone(), at: written(line["at"].as_i64()), ..Default::default() };
        if what == "react" {
            let (Some(to), Some(emoji), Some(on)) = (word("event_id"), word("emoji"), line["on"].as_bool()) else {
                return no("bad", "It doesn’t say which emoji for which message.");
            };
            out.sum = checksum(&json!(["react", chat, to, emoji, on]).to_string());
            out.reacts = Some(Reacts { to, emoji, on });
        } else {
            let text = word("text").unwrap_or_default();
            if what == "send" {
                if text.trim().is_empty() {
                    return no("bad", "There is no text in it.");
                }
                out.sum = checksum(&json!(["send", chat, text, line["reply_to"].as_str()]).to_string());
            } else if word("path").is_some() == word("of").is_some() || word("path").is_some_and(|path| !path.starts_with('/')) {
                return no("bad", "It says either where the file is, or which message has it.");
            }
            (out.text, out.reply_to) = (text.trim().into(), word("reply_to"));
        }
        let done = match if what == "file" { self.file(line, &chat, &out) } else { Ok(false) } {
            Ok(true) => return Ok(Done::Later),
            Ok(false) => self.takes(line, &chat, out),
            Err(why) => Err(why),
        };
        self.settles(&chat, &id, done)
    }

    /// It is made ready now. False if that is of no use: it was taken back before it came.
    fn file(&mut self, line: &Value, chat: &str, out: &Out) -> Result<bool, No> {
        let known = !self.is_new(chat, out)?;
        if known && self.shelf.heard(&out.id).or_else(|e| later(&e))?.is_some_and(|heard| heard.never_came()) {
            return Ok(false);
        }
        self.n += 1;
        let stop = Arc::new(AtomicBool::new(false));
        self.files.makes(Job { n: self.n, line: line.clone(), chat: chat.into(), out: out.clone(), known, stop: stop.clone() });
        self.busy.insert(chat.into(), Busy { n: self.n, line: line.clone(), id: out.id.clone(), known, stop, behind: VecDeque::new() });
        Ok(true)
    }

    /// Remembers what couldn't be written down, or that it has been by now.
    fn settles(&mut self, chat: &str, id: &str, done: Result<Heard, No>) -> Result<Done, No> {
        let held = self.held.entry(chat.into()).or_default();
        if !matches!(done, Err(No("later", _))) {
            held.retain(|held| held != id);
        } else if held.iter().all(|held| held != id) {
            held.push(id.into());
        }
        done.map(|heard| Done::Is(id.into(), heard))
    }

    /// Whether nobody knows this number yet, and it could go.
    fn is_new(&self, chat: &str, out: &Out) -> Result<bool, No> {
        if self.shelf.heard(&out.id).or_else(|e| later(&e))?.is_some() {
            return Ok(false);
        }
        if out.text.len() > MOST {
            return no("too_long", "This text is too long.");
        }
        self.is_good(chat, out)?;
        if self.held.get(chat).and_then(|held| held.first()).is_some_and(|first| *first != out.id) {
            return no("later", "One before it couldn’t be written down yet.");
        }
        Ok(true)
    }

    /// A number that is known already only hears how it stands with it.
    fn takes(&self, line: &Value, chat: &str, out: Out) -> Result<Heard, No> {
        self.is_new(chat, &out)?;
        hands_in(&self.shelf, &self.key, chat, Out { came: came(line), ..out })
    }

    /// Whether the chat is there, what it answers, and takes that.
    fn is_good(&self, chat: &str, out: &Out) -> Result<(), No> {
        let look = || -> anyhow::Result<Result<(), No>> {
            let store = Store::open_read(&index_path())?;
            let is_there = |what: &str, with: &[&str]| store.db.query_row(what, rusqlite::params_from_iter(with), |r| r.get::<_, bool>(0));
            if !is_there(&format!("SELECT EXISTS (SELECT 1 FROM rooms r WHERE r.room_id = ?1 AND {A_CHAT_SQL})"), &[chat])? {
                return Ok(no("no_chat", "There is no such chat."));
            }
            let (Some(message), on) = (match &out.reacts {
                Some(what) => (Some(&what.to), what.on),
                None => (out.reply_to.as_ref(), false),
            }) else { return Ok(Ok(())) };
            // One that went a moment ago isn't in the index yet.
            let has = is_there("SELECT EXISTS (SELECT 1 FROM events WHERE event_id = ?1 AND room_id = ?2 AND replaces IS NULL)", &[message, chat])?;
            if !has && !self.shelf.has_event(chat, message)? {
                return Ok(no("no_message", NO_MESSAGE));
            }
            if let Some(what) = out.reacts.as_ref().filter(|_| on)
                && let Err(e) = react::takes(&store, chat, &what.emoji).and_then(|()| if has { there(&store, chat, message) } else { Ok(()) })
            {
                return match e.downcast_ref::<react::No>() {
                    Some(react::No::Emoji) => Ok(no("bad", reason(&e))),
                    Some(react::No::Here(_)) => Ok(no("not_here", reason(&e))),
                    Some(react::No::Message(_)) => Ok(no("no_message", reason(&e))),
                    None => Err(e),
                };
            }
            Ok(Ok(()))
        };
        look().unwrap_or_else(|e| later(&e))
    }
}

impl Busy {
    /// Whether this is its number, or that of something behind it.
    fn has(&self, id: &Value) -> bool {
        self.id == *id || self.behind.iter().any(|line| line["id"] == *id)
    }
}

enum Done {
    Is(String, Heard),
    Ok,
    /// The answer comes once the file is ready.
    Later,
    /// And the conversation is over.
    Over,
}

// --- what becomes of it later ----------------------------------------------------------

/// The program that keeps the index has heard from the bridges: what the network has
/// refused after all, its program hears, too.
pub fn hears_refusals(shelf: &Shelf, store: &Store) -> anyhow::Result<()> {
    for (id, event) in shelf.sent_for_others()? {
        let Some((why, maybe)) = store.refusal(&event)? else { continue };
        let network = shelf.heard(&id)?.map(|heard| store.network(&heard.chat)).transpose()?.flatten();
        let network = network.as_deref().map_or("The network", crate::network_name).to_string();
        let what = if maybe { "didn’t say whether it arrived" } else { "didn’t take it" };
        let why = if why.is_empty() { format!("{network} {what}.") } else { format!("{network} {what}: {}.", why.trim_end_matches('.')) };
        let mut is = json!({ "state": "failed", "code": "refused", "why": why, "event_id": event, "again": false });
        if maybe {
            is["unsure"] = true.into();
        }
        shelf.refused(&id, &is)?;
    }
    Ok(())
}

/// Takes out of the chats what the network has refused and the user doesn't want any
/// more, or has sent anew (`Out::replaces`), as soon as the server is there. Never comes back.
pub fn clears() {
    let (shelf, mut stay, mut said) = (Shelf::new(Shelf::path()), BTreeSet::new(), String::new());
    loop {
        let all = shelf.each_change(|| {
            let wrong = clears_now(&shelf, &mut stay).err().map(|e| format!("{e:#}")).unwrap_or_default();
            if !wrong.is_empty() && wrong != said {
                eprintln!("what was refused stays in its chat for now: {wrong}");
            }
            said = wrong;
            true
        });
        eprintln!("what was refused leaves its chat later: {all:?}");
        std::thread::sleep(Duration::from_secs(10));
    }
}

fn clears_now(shelf: &Shelf, stay: &mut BTreeSet<String>) -> anyhow::Result<()> {
    if shelf.leaving()?.iter().all(|one| stay.contains(&one.id)) {
        return Ok(());
    }
    let (owner, store) = (Owner::load()?, Store::open_read(&index_path())?);
    let client = Client::new(&owner.homeserver, &owner.access_token);
    leave(shelf, &store, &client, &owner.user_id, stay)
}

/// Each for itself: one that can't leave yet holds up none of the others. `stay`: the server's
/// last word was no, so it isn't asked again before the next start. Forgotten they are not:
/// the window draws nothing that has to leave, and nobody can send it once more.
pub(crate) fn leave(shelf: &Shelf, store: &Store, client: &Client, owner: &str, stay: &mut BTreeSet<String>) -> anyhow::Result<()> {
    let mut all = Ok(());
    for one in shelf.leaving()?.into_iter().filter(|one| !stay.contains(&one.id)).collect::<Vec<_>>() {
        match leaves(shelf, store, client, owner, &one) {
            Err(e) if is_final(&e) => {
                eprintln!("the server doesn't take back what was refused: {e:#}");
                stay.insert(one.id);
            }
            done => all = all.and(done),
        }
    }
    all
}

/// Until it is out of its chat, or others have it after all, it isn't forgotten.
fn leaves(shelf: &Shelf, store: &Store, client: &Client, owner: &str, one: &Leaves) -> anyhow::Result<()> {
    let Leaves { chat, id, event, anew } = one;
    let done = if *anew {
        take_out(store, client, owner, chat, event)
    } else {
        client.redact(chat, event, &format!("{id}-back")).map(drop)
    };
    match done {
        Err(e) if e.is::<MaybeGone>() => eprintln!("what was refused arrived after all, and stays"),
        done => done?,
    }
    shelf.has_left(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What waited behind a long video while the Mac slept is as old as that. If it was
    /// awake all the time, it isn't.
    #[test]
    fn a_line_gets_older_while_the_mac_sleeps() {
        const HOURS: i64 = 3 * 3_600_000;
        let slept = json!({ "came": [now() - HOURS, Moment::now()] });
        assert!((now() - HOURS - came(&slept).unwrap()).abs() < 1000);
        let awake = json!({ "came": [5, Moment::now()] });
        std::thread::sleep(Duration::from_millis(60));
        assert!((65..1000).contains(&came(&awake).unwrap()));
        assert_eq!((came(&json!({})), came(&json!({ "came": "yesterday" }))), (None, None));
    }
}
