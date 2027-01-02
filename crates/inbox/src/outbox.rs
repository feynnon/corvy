//! What you have sent, until the server has it. The window shows a message in
//! the moment ↩ is pressed and hands it over here (`post`). Here it waits for its
//! turn, is tried again while nobody answers, and is said to be not sent if that
//! doesn't help. The window waits for none of it.
//!
//! Nothing gets lost: from the moment it is handed over until the server has it,
//! it lies beside the drafts (shelf.rs). Nothing goes twice: a message has one
//! number for good, which is its Matrix transaction, and it is written down as it
//! goes out, before it does. After a broken connection, a crash or a restart the
//! very same goes again, and a server that has it already says so
//! (docs/research/2026-12-30-instant-send.md).
//!
//! In each chat one goes after the other, in the order they were written. If the
//! server is away, the later ones wait with the first. If it says no to one, only
//! that one stays, and the others go on.
//!
//! Several of Corvy's programs have such a queue over the same messages. All can hand
//! over, take back and try again; only one of them sends (sender.rs).

use crate::matrix::{maybe_done, passes, reason, Away, LoggedOut, NotNow, Refused};
use crate::moment::Moment;
use crate::says;
use crate::shelf::{Known, Lies, Shelf};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[cfg(not(test))]
use std::{sync::{Condvar, Mutex, MutexGuard}, thread::{sleep, spawn}};
// The same, but every_order.rs can say who goes next.
#[cfg(test)]
use crate::turns::{sleep, spawn, Condvar, Mutex, MutexGuard};

/// One message on its way: a text, or a file with or without one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Out {
    /// Its number, for the window, for the server and in the index.
    pub id: String,
    /// When ↩ was pressed, in milliseconds.
    pub at: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<File>,
    /// The files that belong to it are still being fetched. It isn't a message
    /// yet, but holds the place for them (`post` with `instead`).
    #[serde(skip_serializing_if = "is_not")]
    pub waits: bool,
    /// As it goes out, once that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Value>,
    /// The server may have it: it was asked, and gave no answer yet.
    #[serde(skip_serializing_if = "is_not")]
    pub unsure: bool,
    /// It is out in this moment, and the answer isn't there yet.
    #[serde(skip_serializing_if = "is_not")]
    pub goes: bool,
    /// Why it wasn't sent, as a sentence, and as a program understands it. It stays
    /// until the user decides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Code>,
    /// Its file is gone, so there is nothing to try again.
    #[serde(skip_serializing_if = "is_not")]
    pub lost: bool,
    /// Its files are gone, but there were words with them: only those could go.
    #[serde(skip_serializing_if = "is_not")]
    pub cut: bool,
    /// What the server calls it, once it has it, and since when.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<(String, Moment)>,
    /// Since when it is being tried.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<Moment>,
    /// Since when somebody has it who can send it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub here: Option<Moment>,
    /// The program that handed it in, if it wasn't Corvy's window (door.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Of one that was handed in: when that was, in milliseconds. `at` is what the
    /// program says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub came: Option<i64>,
    /// Of one that was handed in: a checksum of what is in it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sum: String,
    /// Of one that was handed in: why it is still waiting, if somebody isn't there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// The key of the program it is from has ended. Only the user can send it now.
    #[serde(skip_serializing_if = "is_not")]
    pub asks: bool,
    /// It is no message but a reaction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reacts: Option<Reacts>,
    /// With which login on Corvy's server it was tried: another one it doesn't know by
    /// this number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
    /// What the server calls the message that its network refused and that is sent anew with
    /// this one. That one leaves the chat once the server has this one (`Shelf::leaving`), and
    /// as long as this one is here it isn't drawn: you see one of the two, and no crash makes
    /// both of them go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
}

/// An emoji for a message, or that it is taken back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reacts {
    pub to: String,
    pub emoji: String,
    pub on: bool,
}

/// Why something wasn't sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// Nobody was there, and so it was for all after it.
    Away,
    LoggedOut,
    /// The Mac slept, or Corvy was closed, and so it was for all that waited.
    Late,
    Login,
    Refused,
    Other,
}

impl Code {
    fn of(e: &anyhow::Error) -> Code {
        match () {
            _ if passes(e) || e.is::<NotNow>() => Code::Away,
            _ if e.is::<LoggedOut>() => Code::LoggedOut,
            _ if e.is::<Refused>() => Code::Refused,
            _ => Code::Other,
        }
    }
}

impl Out {
    /// A recording has one number for good, and its message has the same (voice.rs in the app).
    pub fn recording(&self) -> Option<&str> {
        self.file.as_ref().map(|f| f.id.as_str()).filter(|id| *id == self.id)
    }

    /// Whether it could still go if Corvy started anew: copies of files end with it.
    fn outlasts(&self) -> bool {
        !self.waits && (self.content.is_some() || self.file.is_none() || self.recording().is_some())
    }

    /// For how long of the time since ↩ the Mac slept, or Corvy didn't run.
    fn missed(&self) -> Duration {
        let ago = Duration::from_millis(now().saturating_sub(self.came.unwrap_or(self.at)).max(0) as u64);
        ago.saturating_sub(self.here.map_or(Duration::ZERO, |here| here.elapsed()))
    }

    /// `what`: "The Mac slept" or "Corvy was closed". An earlier try may have
    /// arrived; then only the answer is missing.
    fn too_late(&mut self, what: &str) {
        let before = if self.unsure { "the answer came" } else { "it went out" };
        self.fails(format!("{what} before {before}."), Code::Late);
    }

    fn fails(&mut self, why: String, code: Code) {
        (self.failed, self.code, self.held) = (Some(why), Some(code), None);
    }

    /// It failed only because nobody was there.
    fn met_nobody(&self) -> bool {
        self.failed.is_some() && matches!(self.code, Some(Code::Away | Code::Late))
    }

    /// The user wants it tried once more. It counts as written now.
    fn begins_anew(&mut self) {
        if self.code == Some(Code::Login) {
            self.login = None; // they know that it may arrive twice
        }
        (self.failed, self.code, self.cut, self.asks) = (None, None, false, false);
        (self.at, self.came) = (now(), None);
        (self.since, self.here) = (Some(Moment::now()), Some(Moment::now()));
    }

    /// What the program that handed it in hears of it, beside its number.
    pub fn is(&self) -> Value {
        let mut is = match (&self.event, &self.failed) {
            (Some((event, _)), _) => return sent(event),
            (_, Some(_)) if self.asks => json!({ "state": "asks" }),
            (_, Some(why)) => json!({ "state": "failed", "code": self.code.unwrap_or(Code::Other), "why": why, "again": !self.lost }),
            _ => return match &self.held {
                Some(why) => json!({ "state": "waits", "code": Code::Away, "why": why }),
                None => json!({ "state": "waits" }),
            },
        };
        if self.unsure {
            is["unsure"] = true.into();
        }
        is
    }
}

/// The server has it. A reaction may need no new event, and then there is no name for it.
pub fn sent(event: &str) -> Value {
    if event.is_empty() { json!({ "state": "sent" }) } else { json!({ "state": "sent", "event_id": event }) }
}

/// It was taken back. `unsure`: it may have arrived all the same.
pub fn gone(unsure: bool) -> Value {
    if unsure { json!({ "state": "gone", "unsure": true }) } else { json!({ "state": "gone" }) }
}

/// What becomes of those whose program may not write any more, unless they are out in
/// this moment: a message asks the user, a reaction goes.
pub fn asks_now(outs: &mut Vec<Out>) {
    outs.retain_mut(|o| {
        if o.asks && !o.goes {
            let by = o.by.as_deref().unwrap_or_default();
            (o.failed, o.code, o.held) = (Some(format!("“{by}” may no longer send messages as you.")), None, None);
        }
        !o.asks || o.goes || o.reacts.is_none()
    });
}

/// Its file is gone, or only its words are left. If it was to replace another one, that one still
/// has both, and can be tried again itself.
fn gives_way(outs: &mut Vec<Out>) {
    outs.retain(|o| o.replaces.is_none() || !(o.lost || o.cut));
}

/// This one is wanted once more; if nobody was there for it, all of `those` that stand
/// there for the same reason go too, in their order. They come after all others: after
/// what has gone since.
pub fn tries_again(outs: &mut Vec<Out>, id: &str, those: impl Fn(&Out) -> bool) -> bool {
    let Some(one) = outs.iter().find(|o| o.id == id && o.failed.is_some() && !o.lost && those(o)) else { return false };
    let away = one.met_nobody();
    let (mut again, rest): (Vec<Out>, Vec<Out>) = std::mem::take(outs).into_iter().partition(|o| o.id == id || (away && o.met_nobody() && those(o)));
    again.iter_mut().for_each(Out::begins_anew);
    *outs = rest;
    outs.append(&mut again);
    true
}

fn is_not(b: &bool) -> bool {
    !b
}

/// A file as the window shows it. `id` is the one it has while Corvy runs
/// (attach.rs).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub looks: String,
    #[serde(flatten)]
    pub about: serde_json::Map<String, Value>,
}

/// What a message is once it can go.
pub enum Packed {
    Whole(Value),
    /// The text can't go along with this file: it goes before it.
    Apart,
}

/// How a message gets to the server, and what is said about it to the window.
pub trait Way: Send + Sync {
    /// Makes the message, which may take long: a video is written anew first.
    fn pack(&self, chat: &str, out: &Out) -> anyhow::Result<Packed>;
    /// Whether this program can do that, or only another one.
    fn can(&self, _: &Out) -> bool {
        true
    }
    /// Whether the user sees what this program knows, also if it couldn't be written
    /// down. If not, only what lies there counts, and nothing goes out that can't be
    /// written down as such: somebody could take it back meanwhile.
    fn shows(&self) -> bool {
        true
    }
    /// Returns what the server calls it. If an earlier try may have arrived (`out.unsure`),
    /// only with the same login (`out.login`).
    fn send(&self, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String>;
    /// With which login it sends, if that is known.
    fn login(&self) -> Option<String> {
        None
    }
    /// Whether no window is open. If one is, it knows better what became of files. Asked
    /// while nobody else can change what lies there.
    fn closed(&self) -> bool {
        true
    }
    /// After a restart: whether this file is still there for its message.
    fn still(&self, chat: &str, file: &str, message: &str) -> bool;
    /// This file has gone, or was taken back.
    fn done(&self, file: &str, went: bool);
    /// Writes down beside a recording that its message has gone, or that it may have.
    /// It comes before the queue forgets the message: a recording outlasts Corvy, and
    /// would be in the reply field at the next start as if it had never been sent.
    fn note(&self, recording: &str, went: bool);
    fn tell(&self, what: &Value);
}

/// How long it tries.
pub struct Pace {
    /// Before the second try; then twice as long each time, up to `most`.
    pub pause: Duration,
    pub most: Duration,
    /// For so long after the last ↩ in a chat, while nobody answers.
    pub patience: Duration,
    /// If the Mac slept or Corvy was closed for longer since ↩, it doesn't go by
    /// itself any more: by then you may have said it elsewhere. A message that
    /// only waits behind a long video goes, however long that takes.
    pub young: Duration,
}

pub const PACE: Pace = Pace {
    pause: Duration::from_millis(250),
    most: Duration::from_secs(4),
    patience: Duration::from_secs(60),
    young: Duration::from_secs(600),
};
/// What went stays known for so long: the index has it after a moment.
pub const RECENT: Duration = Duration::from_secs(60);
const BEHIND: &str = "Open Corvy on your Mac: the voice message before this one has to go first.";
/// So many numbers are known in each chat, so that none is taken twice.
const KNOWN: usize = 200;

#[derive(Clone, Default)]
struct Chat {
    outs: Vec<Out>,
    /// Went a moment ago.
    went: Vec<Out>,
    known: VecDeque<String>,
    /// Of those here: this program has looked whether they can still go as they are, or
    /// was handed them itself. `since` tells whether another one has touched them.
    mine: BTreeMap<String, Option<Moment>>,
    /// What lies there could be read since this program began to send.
    read: bool,
    /// What is here couldn't be written down the last time.
    unsaved: bool,
    /// Went or were taken back, and may still be on the disk.
    gone: BTreeMap<String, Out>,
    /// These waited on the disk the last time, and in the how manieth file (shelf.rs).
    there: BTreeSet<String>,
    file: u32,
    /// Somebody is at it.
    works: bool,
    /// Tries in a row that met nobody.
    tries: u32,
    /// Counts what the user does here; it ends a pause.
    stirred: u32,
    /// What the window heard last.
    told: Value,
}

impl Chat {
    fn find(&mut self, id: &str) -> Option<&mut Out> {
        self.outs.iter_mut().find(|o| o.id == id)
    }

    /// This very one. A recording that was taken back and sent again has the same
    /// number (voice.rs), but may be another message by then.
    fn same(&mut self, out: &Out) -> Option<&mut Out> {
        self.outs.iter_mut().find(|o| o.id == out.id && o.since == out.since)
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.outs.iter().position(|o| o.id == id)
    }

    /// Whether this one is out, and the answer isn't there yet.
    fn goes(&self, id: &str) -> bool {
        self.outs.iter().any(|o| o.id == id && o.goes)
    }

    fn went(&mut self, id: &str, event: String) -> Option<Out> {
        let mut out = self.outs.remove(self.place(id)?);
        (out.content, out.failed, out.code, out.held) = (None, None, None, None);
        (out.unsure, out.goes, out.asks) = (false, false, false);
        out.event = Some((event, Moment::now()));
        self.went.push(out.clone());
        Some(out)
    }

    /// Whether it is worth trying again by itself.
    fn hopes(&self, pace: &Pace) -> bool {
        let new = |o: &Out| o.failed.is_none() && o.since.is_none_or(|s| s.elapsed() < pace.patience) && o.missed() < pace.young;
        self.outs.iter().any(new)
    }

    /// What lies there counts: others may have changed it. Only what couldn't be
    /// written down is known better here, if this program `shows` it. None if it can't be
    /// read now. `left`, if this program sends: what becomes of one that it hasn't seen
    /// yet, and whether that is all there is to say about it.
    fn takes(&mut self, lies: Option<&Lies>, shows: bool, left: Option<impl Fn(Out) -> (Out, bool)>) {
        if let Some(lies) = lies {
            self.unsaved &= shows;
            // What lay there and is over by now another program has sent or taken back.
            let over = |o: &Out| self.there.contains(&o.id) && matches!(lies.known.get(&o.id), Some(Known::Went(_) | Known::Back));
            let mut outs = std::mem::take(&mut self.outs);
            outs.retain(|o| !over(o));
            for o in &mut outs {
                // Whoever sends knows it better, except what others did before that.
                let there = lies.outs.iter().find(|there| there.id == o.id);
                o.asks |= there.is_some_and(|there| there.asks);
                match there {
                    Some(there) if left.is_none() => *o = there.clone(),
                    Some(there) if !self.read => o.unsure |= there.unsure,
                    _ => {}
                }
            }
            self.outs = outs;
            let here: BTreeSet<&str> = self.outs.iter().chain(&self.went).map(|o| o.id.as_str()).collect();
            let new = |o: &&Out| !self.unsaved || (!self.gone.contains_key(&o.id) && !here.contains(o.id.as_str()));
            let outs: Vec<Out> = lies.outs.iter().filter(new).cloned().collect();
            let went: Vec<Out> = lies.went.iter().filter(|o| !here.contains(o.id.as_str())).cloned().collect();
            if !self.unsaved {
                (self.outs, self.went) = (outs, lies.went.clone());
            } else if left.is_some() && !self.read {
                // From before: each stands where it lies there, behind the one before it.
                for new in outs {
                    let before = lies.outs.iter().take_while(|o| o.id != new.id).filter_map(|o| self.place(&o.id)).last();
                    self.outs.insert(before.map_or(0, |place| place + 1), new);
                }
            } else {
                self.outs.extend(outs);
            }
            if self.unsaved {
                self.went.extend(went);
            }
            self.there = lies.outs.iter().map(|o| o.id.clone()).collect();
            self.read |= left.is_some();
        }
        let Some(left) = left else { return };
        for o in &mut self.outs {
            if self.mine.get(&o.id) != Some(&o.since) {
                let (as_it_is, seen_to) = left(std::mem::take(o));
                // If nobody can look, another program may have sent it meanwhile.
                *o = Out { unsure: as_it_is.unsure || lies.is_none(), ..as_it_is };
                if seen_to {
                    self.mine.insert(o.id.clone(), o.since);
                } else {
                    self.mine.remove(&o.id);
                }
            }
        }
    }

    fn shown(&self) -> Vec<Value> {
        let recent = self.went.iter().filter(|o| o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT));
        recent
            .chain(&self.outs)
            .filter(|o| o.reacts.is_none())
            .map(|o| {
                json!({ "id": o.id, "at": o.at, "text": o.text, "reply_to": o.reply_to, "file": o.file, "waits": o.waits,
                    "failed": o.failed, "unsure": o.failed.is_some() && o.unsure, "lost": o.lost, "cut": o.cut, "asks": o.asks, "by": o.by, "replaces": o.replaces, "event_id": o.event.as_ref().map(|(id, _)| id) })
            })
            .collect()
    }
}

#[cfg(not(test))]
pub(crate) fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
#[cfg(test)]
pub(crate) use crate::turns::wall as now;

/// What stood in the reply field when something is handed over.
#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    /// It is among the messages now, so it is no draft any more. One step: a crash
    /// between the two would leave it in both places or in none.
    Emptied,
    Stays,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Any,
    /// While another program sends, it is done only if it can be written down.
    ForAll,
    /// The last before something goes out: nothing else is done in between.
    Last,
}

pub struct Outbox {
    pub shelf: Shelf,
    way: Box<dyn Way>,
    pace: Pace,
    chats: Mutex<BTreeMap<String, Chat>>,
    /// This program is the one that sends. Changes only while `chats` is held.
    sends: AtomicBool,
    /// The window knows that nothing can be written down.
    warned: AtomicBool,
    stir: Condvar,
}

impl Outbox {
    /// With what is on its way. Nothing is sent before `begins`.
    pub fn open(shelf: Shelf, way: Box<dyn Way>, pace: Pace) -> Arc<Outbox> {
        let left = shelf.all().unwrap_or_else(|e| {
            eprintln!("outbox.sqlite can't be read: {e:#}");
            vec![] // it stays as it is, for the next one who looks
        });
        let mut chats = BTreeMap::new();
        for (chat, lies) in left.into_iter().filter(|(_, lies)| !lies.outs.is_empty()) {
            let there = lies.outs.iter().map(|o| o.id.clone()).collect();
            let mut c = Chat { outs: lies.outs, there, file: shelf.file(), ..Default::default() };
            c.told = json!(c.shown());
            chats.insert(chat, c);
        }
        let (sends, warned) = (AtomicBool::new(false), AtomicBool::new(false));
        Arc::new(Outbox { shelf, way, pace, chats: Mutex::new(chats), sends, warned, stir: Condvar::new() })
    }

    /// From now on this program sends, and no other does. It goes on with what is on
    /// its way.
    pub fn begins(self: &Arc<Self>) {
        let mut chats: BTreeSet<String> = self.shelf.all().unwrap_or_default().into_iter().filter(|(_, lies)| !lies.outs.is_empty()).map(|(chat, _)| chat).collect();
        {
            let mut here = self.lock();
            self.sends.store(true, Ordering::Relaxed);
            for c in here.values_mut() {
                // Another program was at them until now, but for the files that are coming.
                let waits: BTreeSet<&str> = c.outs.iter().filter(|o| o.waits).map(|o| o.id.as_str()).collect();
                c.mine.retain(|id, _| waits.contains(id.as_str()));
                c.read = false;
            }
            chats.extend(here.keys().cloned());
        }
        chats.iter().for_each(|chat| self.change(chat, Field::Stays, |_| ()));
    }

    /// From now on another program sends. Comes back once nothing is out any more.
    pub fn ends(&self) {
        let mut chats = self.lock();
        self.sends.store(false, Ordering::Relaxed);
        chats.values_mut().for_each(|c| c.stirred += 1);
        self.stir.notify_all();
        while chats.values().any(|c| c.works) {
            let busy = |chats: &mut BTreeMap<String, Chat>| chats.values().any(|c| c.works);
            chats = self.stir.wait_timeout_while(chats, self.pace.patience, busy).unwrap_or_else(|broken| broken.into_inner()).0;
        }
    }

    /// The window says what another program has found: that something couldn't be read.
    pub fn says_trouble(&self) {
        if self.shelf.has_trouble() {
            self.way.tell(&json!({ "trouble": true }));
        }
    }

    /// Whoever sends until a window does lets go once the answer to what is out is there. If
    /// it hangs, the user hears why nothing goes. In every_order.rs nobody does.
    pub fn says_if_another_hangs(self: &Arc<Self>) {
        #[cfg(test)]
        if crate::turns::shelf::is_there() {
            return;
        }
        let (me, start, long) = (self.clone(), Moment::now(), self.pace.patience);
        let waits = move |o: &Out| o.failed.is_none() && !o.waits && o.since.is_none_or(|since| since.elapsed() >= long);
        std::thread::spawn(move || while !me.sends.load(Ordering::Relaxed) {
            if start.elapsed() >= long && me.lock().values().flat_map(|c| &c.outs).any(waits) {
                return me.way.tell(&json!({ "trouble": "stuck" }));
            }
            std::thread::sleep(long / 20);
        });
    }

    /// Another program may have changed what is written down. If it says no, something couldn't be read or
    /// written, and it should look again soon.
    pub fn look(self: &Arc<Self>) -> bool {
        let Ok(there) = self.shelf.all() else { return false };
        let (there, file): (BTreeMap<String, Lies>, u32) = (there.into_iter().collect(), self.shelf.file());
        let changed: Vec<String> = {
            let chats = self.lock();
            let nothing = Lies::default();
            let sends = self.sends.load(Ordering::Relaxed);
            let same = |chat: &str, c: &Chat| {
                let lies = there.get(chat).unwrap_or(&nothing);
                let seen_to = || c.outs.iter().all(|o| c.mine.contains_key(&o.id));
                let elsewhere = c.file != file && !(c.outs.is_empty() && c.went.is_empty());
                !c.unsaved && !elsewhere && (!sends || seen_to()) && c.outs == lies.outs && lies.went.iter().all(|went| c.went.iter().any(|o| o.id == went.id))
            };
            let new = there.iter().filter(|(chat, lies)| !chats.contains_key(*chat) && !lies.outs.is_empty()).map(|(chat, _)| chat);
            chats.iter().filter(|(chat, c)| !same(chat, c)).map(|(chat, _)| chat).chain(new).cloned().collect()
        };
        changed.iter().for_each(|chat| self.change(chat, Field::Stays, |_| ()));
        changed.is_empty() || !self.lock().values().any(|c| c.unsaved)
    }

    #[cfg_attr(test, track_caller)]
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Chat>> {
        self.chats.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    /// Changes a chat's messages, writes them down and tells the window. If they
    /// can't be written down, they go all the same, and the window says once what
    /// that means for those that wait. Then it sees to it that somebody sends what can
    /// go: what others have handed in is known from now on, too. And it lets go of the
    /// files of what others found to have gone.
    fn change<T>(self: &Arc<Self>, chat: &str, field: Field, how: impl FnOnce(&mut Chat) -> T) -> T {
        self.change_knowing(chat, &[], field, |c, _| how(c)).0
    }

    /// `how` also hears what these numbers are already, in whatever chat. Says beside
    /// what that says whether all of it is written down.
    fn change_knowing<T>(self: &Arc<Self>, chat: &str, ids: &[&str], field: Field, how: impl FnOnce(&mut Chat, &BTreeMap<String, Known>) -> T) -> (T, bool) {
        self.change_or_not(chat, ids, field, Kind::Any, how).expect("it is done in any case")
    }

    /// Something that is on its way changes. While another program sends, that is so only
    /// if it is written down. Else nothing happens.
    fn change_for_all<T>(self: &Arc<Self>, chat: &str, how: impl FnOnce(&mut Chat) -> T) -> Option<T> {
        self.change_or_not(chat, &[], Field::Stays, Kind::ForAll, |c, _| how(c)).map(|(done, _)| done)
    }

    fn change_or_not<T>(self: &Arc<Self>, chat: &str, ids: &[&str], field: Field, kind: Kind, how: impl FnOnce(&mut Chat, &BTreeMap<String, Known>) -> T) -> Option<(T, bool)> {
        let knows = field == Field::Emptied && self.shelf.knows(chat);
        let mut chats = self.lock();
        let c = chats.entry(chat.into()).or_default();
        let stirred = c.stirred;
        let files: Vec<(String, String)> = c.outs.iter().filter_map(|o| Some((o.id.clone(), o.file.as_ref()?.id.clone()))).collect();
        // What others have made of these isn't known, if that couldn't be written down.
        let here: Vec<String> = c.outs.iter().map(|o| &o.id).chain(c.gone.keys()).cloned().collect();
        let ids: Vec<&str> = ids.iter().copied().chain(here.iter().map(String::as_str)).collect();
        let shows = self.way.shows();
        let mut how = Some(how);
        let sends = self.sends.load(Ordering::Relaxed);
        let before = (kind == Kind::ForAll && !sends).then(|| c.clone());
        let left = || sends.then_some(|o| after_a_restart(o, &self.pace, chat, &*self.way));
        let mut does = |c: &mut Chat, known: &BTreeMap<String, Known>| {
            asks_now(&mut c.outs); // the key may have ended before that could be written down here
            let before = c.outs.clone();
            gives_way(&mut c.outs);
            let done = how.take().expect("it is done once")(c, known);
            asks_now(&mut c.outs);
            gives_way(&mut c.outs);
            if sends {
                self.says_what_holds_them_up(&mut c.outs);
            }
            let off: Vec<Out> = before.into_iter().filter(|o| c.place(&o.id).is_none()).collect();
            c.gone.extend(off.iter().map(|o| (o.id.clone(), o.clone())));
            (done, off)
        };
        let (mut done, mut over) = (None, vec![]);
        let written = self.shelf.change(chat, &ids, |lies| {
            // Where that lay broke, and another file has its place: that gets what is known
            // here.
            let before = std::mem::replace(&mut c.file, self.shelf.file());
            let moved = shows && before != 0 && before != c.file;
            c.unsaved |= moved;
            if moved {
                // Nor does the new one know whose key has ended since.
                c.outs.iter_mut().filter(|o| o.by.is_some() && lies.outs.iter().all(|there| there.id != o.id)).for_each(|o| o.asks = true);
            }
            if moved && !(sends && c.read) {
                // Another program may have been at them, and only the old one knew. Or whoever
                // handed one in has tried it again.
                let waited: BTreeSet<String> = c.outs.iter().filter(|o| !o.waits && (o.failed.is_none() || o.by.is_some())).map(|o| o.id.clone()).collect();
                c.outs.iter_mut().chain(&mut lies.outs).filter(|o| waited.contains(&o.id)).for_each(|o| o.unsure = true);
            }
            if c.unsaved && shows {
                lies.had = c.gone.values().chain(&c.outs).cloned().collect();
            }
            let lay = c.outs.clone();
            c.takes(Some(lies), shows, left());
            // What another program did counts like something the user did here.
            if c.outs != lay {
                (c.stirred, c.tries) = (c.stirred + 1, 0);
            }
            over = files.iter().filter(|(id, _)| c.place(id).is_none() && matches!(lies.known.get(id), Some(Known::Went(_)))).map(|(_, file)| file).collect();
            done = Some(does(c, &lies.known));
            (lies.outs, lies.went) = (c.outs.clone(), c.went.clone());
            if knows {
                lies.put(String::new(), None);
            }
        });
        if let (Some(before), Err(e)) = (before, &written) {
            eprintln!("outbox.sqlite can't be read or written: {e:#}");
            *c = before;
            return None;
        }
        // Else nobody could look what lies there.
        let (done, off) = done.unwrap_or_else(|| { c.takes(None, shows, left()); does(c, &BTreeMap::new()) });
        match written {
            Ok(()) => {
                c.gone.clear();
                c.there = c.outs.iter().map(|o| o.id.clone()).collect();
                c.unsaved = false;
            }
            Err(e) => {
                if !std::mem::replace(&mut c.unsaved, true) {
                    eprintln!("outbox.sqlite can't be read or written: {e:#}");
                }
                if !c.outs.is_empty() && !self.warned.swap(true, Ordering::Relaxed) {
                    self.way.tell(&json!({ "trouble": says::because("cant-save", format!("{e:#}")) }));
                }
                // As it lies there, it would go by itself at the next start. If nobody can
                // look now, it may.
                let back: Vec<&String> = off.iter().filter(|o| o.outlasts() && c.went.iter().all(|went| went.id != o.id)).map(|o| &o.id).collect();
                let goes = |o: &Out| back.contains(&&o.id) && o.failed.is_none() && o.outlasts();
                if !back.is_empty() && self.shelf.all().map_or(true, |left| left.iter().any(|(on, lies)| on == chat && lies.outs.iter().any(goes))) {
                    self.way.tell(&json!({ "back": true, "trouble": says::because("cant-take-back", format!("{e:#}")) }));
                }
            }
        }
        let waits: BTreeMap<&str, Option<Moment>> = c.outs.iter().map(|o| (o.id.as_str(), o.since)).collect();
        c.mine.retain(|id, since| waits.get(id.as_str()).map(|now| *since = *now).is_some());
        c.went.retain(|o| o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT));
        let shown = json!(c.shown());
        if shown != c.told {
            self.way.tell(&said(chat, &shown));
            c.told = shown;
        }
        if c.stirred != stirred {
            self.stir.notify_all();
        }
        let (saved, idle) = (!c.unsaved, !c.works && self.first(c).is_some());
        c.works |= idle;
        let behind = chats.values().any(|c| c.unsaved);
        if !behind {
            self.warned.store(false, Ordering::Relaxed);
        }
        drop(chats);
        if idle {
            self.go(chat);
        }
        over.into_iter().for_each(|file| self.way.done(file, true));
        if saved && behind && kind != Kind::Last {
            self.catch_up();
        }
        Some((done, saved))
    }

    /// Writes down what couldn't be when it happened, one chat after the other as long as
    /// that works: it may be long until something happens there again, and at the next
    /// start what is old would go, or stand there as not sent.
    fn catch_up(self: &Arc<Self>) {
        let behind = self.lock().iter().find(|(_, c)| c.unsaved).map(|(chat, _)| chat.clone());
        if let Some(chat) = behind {
            self.change(&chat, Field::Stays, |_| ());
        }
    }

    /// Takes messages over, all from one ↩. With `instead` they come in the place
    /// of the one that waited for its files. The same again changes nothing: if
    /// the window is loaded anew while it waits for the answer, Tauri takes that
    /// for a failure and calls the command again (its ipc-protocol.js). If it says no,
    /// they aren't written down, and only this program knows of them.
    pub fn post(self: &Arc<Self>, chat: &str, parts: Vec<Out>, instead: Option<&str>, field: Field) -> bool {
        let ids: Vec<String> = parts.iter().map(|p| p.id.clone()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let post = |c: &mut Chat, known: &BTreeMap<String, Known>| {
            // Only a recording that was taken back may come again, also if that couldn't
            // be written down.
            let back = |p: &Out, known: &Known| p.recording().is_some() && (*known == Known::Back || c.gone.contains_key(&p.id));
            let there = |p: &Out| known.get(&p.id).is_some_and(|known| !back(p, known));
            if parts.iter().any(|p| c.known.contains(&p.id) || c.place(&p.id).is_some() || there(p)) {
                return;
            }
            let now = Some(Moment::now());
            let (at, here) = match instead.map(|id| c.place(id)) {
                None => (c.outs.len(), now),
                Some(Some(place)) => (place, c.outs.remove(place).here),
                Some(None) => return, // taken back meanwhile
            };
            c.known.extend(parts.iter().map(|p| p.id.clone()));
            c.known.drain(..c.known.len().saturating_sub(KNOWN));
            c.mine.extend(parts.iter().map(|p| (p.id.clone(), now)));
            c.stirred += 1;
            c.outs.splice(at..at, parts.into_iter().map(|p| Out { since: now, here, ..p }));
        };
        self.change_knowing(chat, &ids, field, post).1
    }

    /// The user wants this one tried again (`tries_again`). Only what the window has said
    /// already counts: that one wasn't sent, and that it has lost its file. `cut`: whether
    /// the user saw that only its words go. If that has changed since, they see it now.
    pub fn again(self: &Arc<Self>, chat: &str, id: &str, cut: bool) {
        self.change_for_all(chat, |c| {
            let told = std::mem::take(&mut c.told);
            let said = |o: &Out| told.as_array().into_iter().flatten().any(|t| t["id"] == o.id.as_str() && t["failed"].is_string() && t["cut"] == o.cut);
            if !tries_again(&mut c.outs, id, |o| said(o) && (o.id != id || o.cut == cut)) {
                return c.told = told;
            }
            (c.stirred, c.tries) = (c.stirred + 1, 0);
        });
    }

    /// The user doesn't want it any more. One that is out can't be taken back, nor
    /// one that has gone while they still saw it waiting.
    /// Says whether an earlier try may have arrived all the same. `words`: those the
    /// user saw with it. If they were parted from their file in this very moment
    /// (`apart`), they are meant too, and it is taken back as a whole or not at all.
    pub fn take_back(self: &Arc<Self>, chat: &str, id: &str, words: &str) -> Result<bool, String> {
        let taken = self.change_for_all(chat, |c| {
            let on_its_way = Err("It is on its way already.".to_string());
            if c.goes(id) {
                return on_its_way;
            }
            let mut place = c.place(id).ok_or("It has been sent already.")?;
            let mut unsure = c.outs[place].unsure;
            if !words.is_empty() && c.outs[place].text.is_empty() {
                let text = text_of(id);
                let Some(before) = c.place(&text).filter(|_| !c.goes(&text)) else { return on_its_way };
                unsure |= c.outs.remove(before).unsure;
                place = c.place(id).expect("it stood behind its words");
            }
            c.stirred += 1;
            let gone = c.outs.remove(place);
            // It can be sent again, as the same message.
            if let Some(recording) = gone.recording() {
                c.known.retain(|known| known != id);
                if unsure {
                    self.way.note(recording, false);
                }
            }
            Ok((gone, unsure))
        });
        let (gone, unsure) = taken.unwrap_or_else(|| Err("Corvy can’t write anything down right now. Try again in a moment.".into()))?;
        if let Some(file) = gone.file {
            self.way.done(&file.id, false);
        }
        Ok(unsure)
    }

    /// These messages are in the index. If one is among those nobody knew the
    /// fate of, it did arrive.
    pub fn arrived(self: &Arc<Self>, chat: &str, messages: &Value) {
        let there = |c: &Chat, m: &Value| {
            let id = m["txn"].as_str()?;
            c.outs.iter().any(|o| o.id == id && !o.goes).then(|| (id.to_string(), m["id"].as_str().unwrap_or_default().to_string()))
        };
        let found: Vec<(String, String)> = {
            let chats = self.lock();
            let Some(c) = chats.get(chat).filter(|c| !c.outs.is_empty()) else { return };
            messages.as_array().into_iter().flatten().filter_map(|m| there(c, m)).collect()
        };
        found.into_iter().for_each(|(id, event)| self.has(chat, &id, event, false));
    }

    /// For the program that keeps the index. `event`: what the message with this number
    /// is called there, in that chat, if it is in the index.
    pub fn finds(self: &Arc<Self>, event: impl Fn(&str, &str) -> Option<String>) {
        self.look(); // if it can't, it finds them the next time
        let unsure = |(chat, c): (&String, &Chat)| c.outs.iter().filter(|o| o.unsure && !o.goes).map(|o| (chat.clone(), o.id.clone())).collect::<Vec<_>>();
        let unsure: Vec<(String, String)> = self.lock().iter().flat_map(unsure).collect();
        for (chat, id) in unsure {
            if let Some(event) = event(&chat, &id) {
                self.has(&chat, &id, event, false);
            }
        }
    }

    /// The server has it. `mine`: this program has the answer. Else who waits for that
    /// says so.
    fn has(self: &Arc<Self>, chat: &str, id: &str, event: String, mine: bool) {
        let went = self.change(chat, Field::Stays, |c| {
            if !mine && c.goes(id) {
                return None;
            }
            c.tries = 0;
            let went = c.went(id, event);
            went.iter().filter_map(Out::recording).for_each(|recording| self.way.note(recording, true));
            went
        });
        if let Some(file) = went.and_then(|o| o.file) {
            self.way.done(&file.id, true);
        }
    }

    /// What the window shows, by chat.
    pub fn all(&self) -> Vec<Value> {
        self.lock().iter().map(|(chat, c)| (chat, c.shown())).filter(|(_, shown)| !shown.is_empty()).map(|(chat, shown)| said(chat, &json!(shown))).collect()
    }

    pub fn of(&self, chat: &str) -> Value {
        said(chat, &json!(self.lock().get(chat).map(Chat::shown).unwrap_or_default()))
    }

    /// Before Corvy ends: what is out may still get its answer. The rest is
    /// written down, or is now if it couldn't be.
    pub fn finish(self: &Arc<Self>, patience: Duration) {
        let start = Moment::now();
        let busy = || self.lock().values().any(|c| c.works && c.tries == 0);
        while busy() && start.elapsed() < patience {
            sleep(Duration::from_millis(10));
        }
        self.catch_up();
    }

    /// Somebody sends what waits in this chat (`works`), as long as something can go.
    fn go(self: &Arc<Self>, chat: &str) {
        let (me, chat) = (self.clone(), chat.to_string());
        spawn(move || {
            let work = || while let Some(out) = me.next(&chat) { me.one(&chat, out) };
            while catch_unwind(AssertUnwindSafe(work)).is_err() {
                me.change(&chat, Field::Stays, |c| {
                    c.outs.iter_mut().for_each(|o| o.goes = false);
                    c.outs.iter_mut().filter(|o| o.failed.is_none() && !o.waits).for_each(|o| o.fails("Corvy made a mistake.".into(), Code::Other));
                });
            }
        });
    }

    fn next(&self, chat: &str) -> Option<Out> {
        let mut chats = self.lock();
        let c = chats.get_mut(chat)?;
        let next = self.first(c).cloned();
        c.works = next.is_some();
        if next.is_none() {
            self.stir.notify_all(); // `ends` may wait for it
        }
        next
    }

    /// The first that can go, if this program is the one that sends. One that waits for
    /// its files holds up those after it, and so does one that only another program can
    /// make ready.
    fn first<'a>(&self, c: &'a Chat) -> Option<&'a Out> {
        let first = c.outs.iter().find(|o| o.failed.is_none()).filter(|o| !o.waits && (o.content.is_some() || self.way.can(o)));
        first.filter(|_| self.sends.load(Ordering::Relaxed))
    }

    /// Whoever handed one in hears if it stands behind one that only the window can make ready,
    /// and none is open.
    fn says_what_holds_them_up(&self, outs: &mut [Out]) {
        let mut behind = false;
        for o in outs.iter_mut().filter(|o| o.failed.is_none()) {
            if behind && o.by.is_some() {
                o.held = Some(BEHIND.into());
            } else {
                o.held.take_if(|why| why == BEHIND);
            }
            behind |= !o.waits && o.content.is_none() && !self.way.can(o);
        }
    }

    /// One try with one message.
    fn one(self: &Arc<Self>, chat: &str, out: Out) {
        if out.missed() >= self.pace.young {
            let late = |o: &&mut Out| o.failed.is_none() && !o.waits && o.missed() >= self.pace.young;
            return self.change(chat, Field::Stays, |c| {
                c.outs.iter_mut().filter(late).for_each(|o| o.too_late("The Mac slept"));
            });
        }
        let login = self.way.login();
        if out.unsure && out.login.is_some() && login.is_some() && out.login != login {
            return self.change(chat, Field::Stays, |c| {
                c.same(&out).into_iter().for_each(|o| o.fails("Corvy was set up anew before the answer came.".into(), Code::Login));
            });
        }
        let packed = match &out.content {
            Some(content) => Ok(Packed::Whole(content.clone())),
            None => self.way.pack(chat, &out),
        };
        let content = match packed {
            Ok(Packed::Whole(content)) => content,
            Ok(Packed::Apart) => return self.apart(chat, &out.id),
            Err(e) => return self.failed(chat, &out, &e),
        };
        // The last moment to take it back. What is written down now goes again if
        // Corvy ends before the answer is there.
        let goes = self.change_or_not(chat, &[], Field::Stays, Kind::Last, |c, _| {
            // Another program does from now on, or another one is before it by now.
            if self.first(c).is_none_or(|first| first.id != out.id) {
                return false;
            }
            let Some(o) = c.same(&out) else { return false };
            o.content = Some(content.clone());
            if o.missed() >= self.pace.young {
                return false; // the Mac slept while it was made ready: the next round says so
            }
            (o.unsure, o.goes, o.login) = (true, true, login.clone());
            true
        });
        let (goes, saved) = goes.expect("it is done in any case");
        if !goes {
            if saved {
                self.catch_up();
            }
            return;
        }
        // What others handed in they can take back, by what is written down.
        let answer = if saved || (self.way.shows() && out.by.is_none()) {
            self.way.send(chat, &out, &content)
        } else {
            Err(Away("Corvy can’t write anything down right now".into()).into())
        };
        match answer {
            Ok(event) => self.has(chat, &out.id, event, true),
            Err(e) => {
                // An earlier try may have arrived, whatever this one met.
                let unsure = out.unsure || maybe_done(&e);
                self.change(chat, Field::Stays, |c| {
                    let Some(o) = c.find(&out.id) else { return };
                    (o.unsure, o.goes) = (unsure, false);
                    o.held = (o.by.is_some() && passes(&e)).then(|| reason(&e));
                });
                self.failed(chat, &out, &e);
            }
        }
    }

    /// The text goes before its file, and answers what the two answered.
    fn apart(self: &Arc<Self>, chat: &str, id: &str) {
        self.change(chat, Field::Stays, |c| {
            let Some(place) = c.place(id) else { return };
            let file = &mut c.outs[place];
            let text = Out {
                id: text_of(id),
                text: std::mem::take(&mut file.text),
                reply_to: file.reply_to.take(),
                at: file.at,
                since: file.since,
                here: file.here,
                ..Default::default()
            };
            c.known.push_back(text.id.clone());
            c.mine.insert(text.id.clone(), text.since);
            c.outs.insert(place, text);
        });
    }

    /// Waits a moment if it may work then. Else it stands there as not sent: that
    /// one alone after a no, all that wait if nobody is there.
    fn failed(self: &Arc<Self>, chat: &str, out: &Out, e: &anyhow::Error) {
        let away = passes(e);
        {
            let mut chats = self.lock();
            let Some(c) = chats.get_mut(chat) else { return };
            if c.same(out).is_none() {
                return; // taken back meanwhile
            }
            if away && !self.sends.load(Ordering::Relaxed) {
                return; // whoever sends from now on tries again
            }
            if away && c.hopes(&self.pace) {
                let pause = self.pace.pause.saturating_mul(1 << c.tries.min(16)).min(self.pace.most);
                c.tries += 1;
                let before = c.stirred;
                let still = |chats: &mut BTreeMap<String, Chat>| chats.get(chat).is_some_and(|c| c.stirred == before);
                drop(self.stir.wait_timeout_while(chats, pause, still));
                return;
            }
        }
        self.change(chat, Field::Stays, |c| {
            if away && (c.hopes(&self.pace) || !self.sends.load(Ordering::Relaxed)) {
                return; // another ↩ came in this very moment, or another program sends now
            }
            c.tries = 0;
            for o in c.outs.iter_mut().filter(|o| o.failed.is_none() && ((o.id == out.id && o.since == out.since) || (away && !o.waits))) {
                o.fails(reason(e), Code::of(e));
            }
        });
    }
}

/// The number of the words that go before their file.
fn text_of(id: &str) -> String {
    format!("{id}-text")
}

/// The window may hear two of these in the wrong order, so they are counted.
fn said(chat: &str, out: &Value) -> Value {
    static N: AtomicU64 = AtomicU64::new(1);
    json!({ "chat_id": chat, "n": N.fetch_add(1, Ordering::Relaxed), "out": out })
}

/// What becomes of a message that was on its way when Corvy ended. Its file is
/// gone, unless the server has it already or `still` knows better; a text never
/// is. Nothing goes without a word: if there is nothing left to send, it says so.
/// Not yet, if a window is open that this program can't speak for.
fn after_a_restart(mut o: Out, pace: &Pace, chat: &str, way: &dyn Way) -> (Out, bool) {
    let not_yet = (o.waits || o.file.is_some()) && !way.closed();
    if not_yet && o.content.is_none() {
        return (o, false);
    }
    // Only the window can make a recording ready: it goes as soon as one opens, if that is
    // soon enough. Until then it is looked at again and again.
    let not_here = !not_yet && o.failed.is_none() && !o.waits && o.content.is_none() && !way.can(&o) && o.file.as_ref().is_some_and(|file| way.still(chat, &file.id, &o.id));
    if not_here {
        (o.goes, o.here) = (false, None);
        if o.missed() < pace.young {
            return (o, false);
        }
    }
    (o.goes, o.since, o.here) = (false, Some(Moment::now()), Some(Moment::now()));
    if not_yet {
        return (o, true);
    }
    let gone = match &mut o.file {
        _ if o.waits => Some("Corvy was closed before its files were here.".to_string()),
        Some(file) if way.still(chat, &file.id, &o.id) => None,
        Some(file) => {
            file.id.clear(); // the next file gets that number
            o.content.is_none().then(|| format!("“{}” was still being prepared when Corvy was closed.", file.name))
        }
        None => None,
    };
    if gone.is_some() {
        (o.failed, o.code, o.waits) = (gone, Some(Code::Other), false);
        (o.lost, o.cut) = (o.text.is_empty(), !o.text.is_empty());
        o.file.take_if(|_| o.cut);
    } else if o.failed.is_none() && (not_here || o.missed() >= pace.young) {
        o.too_late("Corvy was closed");
    }
    (o, true)
}

#[cfg(test)]
mod every_order;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::{Away, NoAnswer, Refused};
    use std::sync::Mutex;

    /// What the server does with the next message.
    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        /// Says no, for good.
        Refuses,
        /// Takes it, and the connection breaks off.
        Silent,
        /// The connection breaks off before it has taken it.
        Deaf,
        /// Isn't there.
        Gone,
        /// Takes it, and then something goes wrong on its side.
        Stumbles,
    }
    use Mood::*;

    /// A server that keeps each message once, by its number, as Tuwunel does it.
    #[derive(Default)]
    struct Server {
        got: Mutex<Vec<(String, String)>>,
        moods: Mutex<VecDeque<Mood>>,
        away: AtomicBool,
        /// Gives no answer until this is let go.
        hangs: Mutex<()>,
        asked: AtomicU64,
        told: Mutex<Vec<Value>>,
        done: Mutex<Vec<(String, bool)>>,
        /// Nothing gets ready until this is let go; `packing`: something waits for it.
        packs: Mutex<()>,
        packing: AtomicBool,
        /// This program is the one that always runs: nobody sees what only it knows, and it
        /// can't make files ready.
        no_window: AtomicBool,
    }

    impl Way for Arc<Server> {
        fn pack(&self, _: &str, out: &Out) -> anyhow::Result<Packed> {
            self.packing.store(true, Ordering::Relaxed);
            drop(self.packs.lock().unwrap());
            let answers = if out.reply_to.is_some() { "↩ " } else { "" };
            Ok(match &out.file {
                Some(f) if f.name.starts_with("broken") => anyhow::bail!("“{}” is broken", f.name),
                Some(f) if f.looks == "sound" && !out.text.is_empty() => Packed::Apart,
                Some(f) => Packed::Whole(json!({ "body": format!("{answers}{} [{}]", out.text, f.name) })),
                None => Packed::Whole(json!({ "body": format!("{answers}{}", out.text) })),
            })
        }

        fn can(&self, out: &Out) -> bool {
            out.file.is_none() || !self.no_window.load(Ordering::Relaxed)
        }

        fn shows(&self) -> bool {
            !self.no_window.load(Ordering::Relaxed)
        }

        fn send(&self, _: &str, Out { id, .. }: &Out, content: &Value) -> anyhow::Result<String> {
            self.asked.fetch_add(1, Ordering::Relaxed);
            drop(self.hangs.lock().unwrap());
            let mood = if self.away.load(Ordering::Relaxed) { Some(Gone) } else { self.moods.lock().unwrap().pop_front() };
            match mood {
                Some(Refuses) => anyhow::bail!("the chat was closed"),
                Some(Gone) => return Err(Away("Corvy’s server isn’t running right now".into()).into()),
                Some(Deaf) => return Err(NoAnswer("broken off".into()).into()),
                Some(Silent | Stumbles) | None => {}
            }
            let mut got = self.got.lock().unwrap();
            if !got.iter().any(|(known, _)| known == id) {
                got.push((id.into(), content["body"].as_str().unwrap().into()));
            }
            match mood {
                Some(Silent) => return Err(NoAnswer("broken off".into()).into()),
                Some(Stumbles) => return Err(Refused(500, r#"{"error":"Internal server error"}"#.into()).into()),
                _ => {}
            }
            Ok(format!("${id}"))
        }

        fn still(&self, _: &str, file: &str, _: &str) -> bool {
            file.starts_with('v')
        }

        fn done(&self, file: &str, went: bool) {
            self.done.lock().unwrap().push((file.into(), went));
        }

        fn note(&self, _: &str, _: bool) {}

        fn tell(&self, what: &Value) {
            self.told.lock().unwrap().push(what.clone());
        }
    }

    impl Server {
        fn got(&self) -> Vec<String> {
            self.got.lock().unwrap().iter().map(|(_, text)| text.clone()).collect()
        }

        fn moods(&self, moods: &[Mood]) {
            self.moods.lock().unwrap().extend(moods);
        }
    }

    const CHAT: &str = "!ada:x";

    /// As on a full disk: what lies there can be read, and nothing written, until this is
    /// let go.
    struct Full(rusqlite::Connection);

    impl Full {
        fn new(c: &Corvy) -> Full {
            let db = rusqlite::Connection::open(c.dir.path().join("outbox.sqlite")).unwrap();
            db.execute_batch("CREATE TRIGGER full BEFORE INSERT ON outs BEGIN SELECT RAISE(ABORT, 'the disk is full'); END").unwrap();
            Full(db)
        }
    }

    impl Drop for Full {
        fn drop(&mut self) {
            self.0.execute_batch("DROP TRIGGER full").unwrap();
        }
    }

    struct Corvy {
        dir: tempfile::TempDir,
        server: Arc<Server>,
        outbox: Arc<Outbox>,
    }

    impl Corvy {
        fn new() -> Corvy {
            let dir = tempfile::tempdir().unwrap();
            let server = Arc::new(Server::default());
            let outbox = Corvy::opened(&dir, &server);
            outbox.begins();
            Corvy { dir, server, outbox }
        }

        fn opened(dir: &tempfile::TempDir, server: &Arc<Server>) -> Arc<Outbox> {
            let pace = Pace { pause: Duration::from_millis(1), most: Duration::from_millis(5), patience: Duration::from_secs(60), young: PACE.young };
            Outbox::open(Shelf::with_patience(dir.path().join("outbox.sqlite"), Duration::from_millis(20)), Box::new(server.clone()), pace)
        }

        fn pace(&mut self) -> &mut Pace {
            &mut Arc::get_mut(&mut self.outbox).expect("nobody is at it").pace
        }

        /// After a try that met nobody the next one is a long way off: until then it isn't out.
        fn pauses_long(&mut self) {
            let long = Duration::from_secs(60);
            (self.pace().pause, self.pace().most, self.pace().patience) = (long, long, 2 * long);
        }

        /// Nobody answers, and nobody waits any longer.
        fn patience(&mut self, patience: Duration) {
            self.pace().patience = patience;
        }

        /// As after a restart: only what was written down is known, and it was
        /// `ago` that ↩ was pressed.
        fn restart(&mut self, ago: Duration) {
            let shelf = &self.outbox.shelf;
            for (chat, _) in shelf.all().unwrap() {
                shelf.change(&chat, &[], |lies| lies.outs.iter_mut().for_each(|o| o.at -= ago.as_millis() as i64)).unwrap();
            }
            // The one before belongs to a Corvy that has ended: it hears nothing.
            let got = self.server.got.lock().unwrap().clone();
            self.server = Arc::new(Server { got: Mutex::new(got), ..Default::default() });
            self.outbox = Corvy::opened(&self.dir, &self.server);
        }

        fn shut(&self) -> crate::shelf::tests::Shut {
            crate::shelf::tests::Shut::new(&self.dir.path().join("outbox.sqlite"))
        }

        fn post(&self, id: &str, text: &str) {
            self.outbox.post(CHAT, vec![out(id, text)], None, Field::Emptied);
        }

        /// What stands there and isn't sent: "id: reason", with ? if it may be.
        fn stand(&self) -> Vec<String> {
            let all = self.outbox.of(CHAT);
            let one = |o: &Value| Some(format!("{}{}: {}", o["id"].as_str()?, if o["unsure"] == true { "?" } else { "" }, o["failed"].as_str()?));
            all["out"].as_array().unwrap().iter().filter_map(one).collect()
        }

        fn written(&self) -> Vec<Out> {
            self.outbox.shelf.all().unwrap().into_iter().flat_map(|(_, lies)| lies.outs).collect()
        }
    }

    fn out(id: &str, text: &str) -> Out {
        Out { id: id.into(), at: now(), text: text.into(), ..Default::default() }
    }

    fn file(id: &str, name: &str, looks: &str, text: &str) -> Out {
        Out { file: Some(File { id: format!("f-{id}"), name: name.into(), looks: looks.into(), ..Default::default() }), ..out(id, text) }
    }

    fn recording(id: &str) -> Out {
        Out { file: Some(File { id: id.into(), name: "Voice".into(), looks: "voice".into(), ..Default::default() }), ..out(id, "") }
    }

    fn until(what: &str, is: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !is() {
            assert!(start.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn all_done(c: &Corvy) {
        until("everything is settled", || !c.outbox.lock().values().any(|chat| chat.works));
    }

    #[test]
    fn many_in_a_row_arrive_once_each_and_in_their_order() {
        let c = Corvy::new();
        let texts: Vec<String> = (0..30).map(|n| n.to_string()).collect();
        // Every way a connection can break off, over and over, and the same ↩
        // comes twice (Tauri after the window was loaded anew).
        c.server.moods(&[Silent, Deaf, Gone].repeat(12));
        for n in &texts {
            c.post(n, n);
            c.post(n, n);
        }
        all_done(&c);
        c.post("3", "3");
        all_done(&c);
        assert_eq!(c.server.got(), texts);
        assert!(c.stand().is_empty() && c.written().is_empty());
    }

    #[test]
    fn nobody_waits_for_a_server_that_gives_no_answer() {
        let c = Corvy::new();
        let hangs = c.server.hangs.lock().unwrap();
        let start = std::time::Instant::now();
        c.post("1", "One");
        c.post("2", "Two");
        assert!(start.elapsed() < Duration::from_secs(1));
        until("it is asked", || c.server.asked.load(Ordering::Relaxed) == 1);
        // It is out, so it can't be taken back. The one after it can.
        assert_eq!(c.outbox.take_back(CHAT, "1", "").unwrap_err(), "It is on its way already.");
        assert!(!c.outbox.take_back(CHAT, "2", "").unwrap(), "it never went out");
        assert!(c.stand().is_empty(), "nothing is said to have failed");
        drop(hangs);
        all_done(&c);
        assert_eq!(c.server.got(), ["One"]);
        // The window hears what the server calls it.
        let told = c.server.told.lock().unwrap().last().unwrap().clone();
        assert_eq!((&told["out"][0]["id"], &told["out"][0]["event_id"]), (&json!("1"), &json!("$1")));
    }

    /// Another program sends, and hangs: the user hears why nothing goes, once.
    #[test]
    fn if_whoever_sends_hangs_it_says_so() {
        let mut c = Corvy::new();
        let told = |c: &Corvy| c.server.told.lock().unwrap().iter().filter(|t| t["trouble"] == "stuck").count();
        c.restart(Duration::ZERO); // nobody sends yet
        c.patience(Duration::from_millis(200));
        c.outbox.says_if_another_hangs();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(told(&c), 0, "nothing waits");
        c.post("1", "Hi");
        assert_eq!(told(&c), 0, "not at once");
        until("it is said", || told(&c) == 1);
        c.outbox.begins();
        all_done(&c);
        assert_eq!((c.server.got(), told(&c)), (vec!["Hi".to_string()], 1));
        // This one sends at once.
        c.restart(Duration::ZERO);
        c.patience(Duration::from_millis(50));
        c.server.hangs.lock().map(|hangs| {
            c.outbox.says_if_another_hangs();
            c.outbox.begins();
            c.post("2", "Ho");
            std::thread::sleep(Duration::from_millis(200));
            drop(hangs);
        }).unwrap();
        assert_eq!(told(&c), 0);
    }

    #[test]
    fn a_chat_does_not_wait_for_another() {
        let c = Corvy::new();
        c.outbox.post("!waits:x", vec![Out { waits: true, ..out("0", "") }], None, Field::Emptied);
        c.post("1", "One");
        all_done(&c);
        assert_eq!(c.server.got(), ["One"]);
    }

    #[test]
    fn while_the_server_is_away_all_wait_and_then_go_in_their_order() {
        let c = Corvy::new();
        c.server.away.store(true, Ordering::Relaxed);
        for n in ["1", "2", "3"] {
            c.post(n, n);
        }
        until("it is tried again and again", || c.server.asked.load(Ordering::Relaxed) > 5);
        assert!(c.server.got().is_empty() && c.stand().is_empty());
        c.server.away.store(false, Ordering::Relaxed);
        all_done(&c);
        assert_eq!(c.server.got(), ["1", "2", "3"]);
    }

    #[test]
    fn if_it_stays_away_all_stand_there_and_one_word_sends_them() {
        let mut c = Corvy::new();
        c.patience(Duration::from_millis(50));
        c.server.away.store(true, Ordering::Relaxed);
        for n in ["1", "2", "3"] {
            c.post(n, n);
        }
        all_done(&c);
        let away = |id: &str| format!("{id}: Corvy’s server isn’t running right now.");
        assert_eq!(c.stand(), ["1", "2", "3"].map(away));
        c.server.away.store(false, Ordering::Relaxed);
        // They were said to be not sent, so they don't go by themselves.
        c.post("4", "4");
        all_done(&c);
        assert_eq!((c.server.got(), c.stand().len()), (vec!["4".to_string()], 3));
        c.outbox.take_back(CHAT, "2", "").unwrap();
        c.outbox.again(CHAT, "3", false);
        all_done(&c);
        assert_eq!(c.server.got(), ["4", "1", "3"]);
        assert!(c.stand().is_empty() && c.written().is_empty());
    }

    /// It has one number for good, so it never arrives twice.
    #[test]
    fn a_recording_that_was_taken_back_can_go_again() {
        let c = Corvy::new();
        c.server.moods(&[Refuses]);
        c.outbox.post(CHAT, vec![recording("v1")], None, Field::Emptied);
        all_done(&c);
        c.outbox.take_back(CHAT, "v1", "").unwrap();
        for _ in 0..2 {
            c.outbox.post(CHAT, vec![recording("v1")], None, Field::Emptied);
            all_done(&c);
        }
        assert_eq!((c.server.got(), c.stand().len()), (vec![" [Voice]".to_string()], 0));
    }

    /// If Corvy ended before the recording was let go, it is handed over once more.
    #[test]
    fn a_recording_that_went_does_not_go_again_after_a_restart() {
        let mut c = Corvy::new();
        c.outbox.post(CHAT, vec![recording("v1")], None, Field::Emptied);
        all_done(&c);
        c.restart(Duration::ZERO);
        c.outbox.begins();
        c.outbox.post(CHAT, vec![recording("v1")], None, Field::Emptied);
        all_done(&c);
        assert_eq!((c.server.asked.load(Ordering::Relaxed), c.written().len()), (0, 0));
    }

    /// Nobody was there, and the next try is a long way off. Then another program does
    /// something here.
    #[test]
    fn what_another_program_hands_in_ends_the_pause() {
        let mut c = Corvy::new();
        c.pauses_long();
        c.server.moods(&[Gone]);
        c.post("1", "One");
        until("it waits", || c.outbox.lock()[CHAT].tries == 1);
        c.outbox.shelf.change(CHAT, &[], |lies| lies.outs.push(out("2", "Two"))).unwrap();
        c.outbox.look();
        until("both go now", || c.server.got() == ["One", "Two"]);
    }

    /// Somebody found the file broken. What waits is known here, in every chat, and so is
    /// what has gone: that goes into the next one. Who may write in the user's name stood only
    /// in the old one, so what another program has handed in is the user's to send.
    #[test]
    fn what_waits_goes_into_the_file_that_takes_the_place_of_a_broken_one() {
        for first in ["it looks", "it is taken back"] {
            let c = Corvy::new();
            c.post("0", "Zero");
            all_done(&c);
            c.outbox.post("!dora:x", vec![out("9", "Nine")], None, Field::Emptied);
            until("in this chat nothing waits", || c.server.got() == ["Zero", "Nine"]);
            c.server.away.store(true, Ordering::Relaxed);
            c.post("1", "One");
            c.outbox.post("!ben:x", vec![out("2", "Two")], None, Field::Emptied);
            c.outbox.shelf.change("!cora:x", &[], |lies| lies.outs.push(Out { by: Some("Phone".into()), ..out("3", "Three") })).unwrap();
            assert!(c.outbox.look());
            std::fs::File::create(c.dir.path().join("outbox-2.sqlite")).unwrap();
            if first == "it looks" {
                assert!(c.outbox.look());
                assert_eq!(c.written().iter().map(|o| (o.id.as_str(), o.asks)).collect::<Vec<_>>(), [("1", false), ("2", false), ("3", true)]);
            }
            until("it isn’t out in this very moment", || c.outbox.take_back(CHAT, "1", "One").is_ok());
            assert!(c.outbox.look());
            let known = ["0", "1", "2", "9"].map(|id| c.outbox.shelf.knows_of(id).unwrap());
            assert_eq!(known, [Some(Known::Went("$0".into())), Some(Known::Back), Some(Known::Waits), Some(Known::Went("$9".into()))], "{first}");
            c.server.away.store(false, Ordering::Relaxed);
            until("the user's goes", || c.server.got() == ["Zero", "Nine", "Two"]);
            assert!(c.written().iter().any(|o| o.id == "3" && o.asks), "{first}");
            let shown = c.outbox.all().into_iter().find(|one| one["chat_id"] == "!cora:x").unwrap();
            assert_eq!((&shown["out"][0]["asks"], &shown["out"][0]["by"]), (&json!(true), &json!("Phone")), "the window knows whose it was");
            c.outbox.again("!cora:x", "3", false);
            until("the other one, if the user wants it", || c.server.got() == ["Zero", "Nine", "Two", "Three"]);
        }
    }

    /// Whoever hears of changes asks again until it says yes: in this chat nothing else
    /// happens that would write it down.
    #[test]
    fn it_says_no_as_long_as_something_is_not_written_down() {
        let c = Corvy::new();
        let full = Full::new(&c);
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("1", "One") }], None, Field::Emptied);
        assert!(!c.outbox.look() && c.written().is_empty());
        drop(full);
        assert!(c.outbox.look() && c.written().len() == 1);
    }

    /// The program that always runs couldn't write down that the server said no. Then the
    /// user, in the window, wanted it once more: that counts.
    #[test]
    fn what_nobody_sees_does_not_count_against_what_is_written_down() {
        let c = Corvy::new();
        c.server.no_window.store(true, Ordering::Relaxed);
        c.server.moods(&[Refuses]);
        let answer = c.server.hangs.lock().unwrap();
        c.outbox.shelf.change(CHAT, &[], |lies| lies.outs.push(out("1", "One"))).unwrap();
        c.outbox.look();
        until("it is out", || c.server.asked.load(Ordering::Relaxed) == 1);
        let full = Full::new(&c);
        drop(answer);
        all_done(&c);
        assert_eq!((c.stand().len(), c.written()[0].failed.is_none()), (1, true));
        drop(full);
        c.outbox.shelf.change(CHAT, &[], |lies| (lies.outs[0].goes, lies.outs[0].since) = (false, Some(Moment::now()))).unwrap();
        c.outbox.look();
        until("it goes", || c.server.got() == ["One"]);
    }

    /// A window has just opened, and the other program still sends: that goes by what is
    /// written down. So nothing is taken back that isn't there too.
    #[test]
    fn while_another_program_sends_it_is_not_taken_back_on_a_full_disk() {
        let mut c = Corvy::new();
        c.pauses_long();
        c.server.away.store(true, Ordering::Relaxed);
        c.post("1", "One");
        until("the first try is over", || c.outbox.lock()[CHAT].tries > 0);
        let window = Corvy::opened(&c.dir, &c.server);
        let full = Full::new(&c);
        assert!(window.take_back(CHAT, "1", "One").is_err());
        assert_eq!(window.of(CHAT)["out"].as_array().unwrap().len(), 1);
        drop(full);
        assert!(window.take_back(CHAT, "1", "One").is_ok());
        c.outbox.look();
        c.server.away.store(false, Ordering::Relaxed);
        all_done(&c);
        assert!(c.server.got().is_empty());
    }

    /// Only a window can make a recording ready. The user wanted this one once more, and
    /// closed the window before it went.
    #[test]
    fn what_another_program_has_touched_is_looked_at_again() {
        let c = Corvy::new();
        c.server.no_window.store(true, Ordering::Relaxed);
        let long = 2 * PACE.young.as_millis() as i64;
        let late = || c.outbox.look() && c.stand() == ["v1: Corvy was closed before it went out."];
        c.outbox.shelf.change(CHAT, &[], |lies| lies.outs.push(Out { at: now() - long, ..recording("v1") })).unwrap();
        assert!(late());
        c.outbox.shelf.change(CHAT, &[], |lies| tries_again(&mut lies.outs, "v1", |_| true)).unwrap();
        assert!(c.outbox.look() && c.stand().is_empty(), "the next window sends it");
        c.outbox.shelf.change(CHAT, &[], |lies| tries_again(&mut lies.outs, "v1", |_| true) || { lies.outs[0].at -= long; true }).unwrap();
        assert!(late());
    }

    /// The program that keeps the index finds a message there that the window gave up: what
    /// it knew of the queue before doesn't matter.
    #[test]
    fn who_keeps_the_index_looks_first_at_what_waits() {
        let mut c = Corvy::new();
        let index = Corvy::opened(&c.dir, &c.server);
        c.patience(Duration::ZERO);
        c.server.moods(&[Silent]);
        c.post("1", "One");
        all_done(&c);
        assert_eq!(c.stand().len(), 1);
        index.finds(|chat, id| (chat == CHAT && id == "1").then(|| "$1".into()));
        assert!(c.written().is_empty());
        c.outbox.look();
        assert!(c.stand().is_empty());
    }

    /// Nobody knew whether a picture had arrived, and the program that keeps the index finds
    /// it there: the window lets go of its copy, as if it had seen so itself.
    #[test]
    fn the_copy_of_a_file_goes_when_others_find_that_it_went() {
        let mut c = Corvy::new();
        let index = Corvy::opened(&c.dir, &c.server);
        c.patience(Duration::ZERO);
        c.server.moods(&[Silent]);
        c.outbox.post(CHAT, vec![file("1", "a.jpg", "picture", "")], None, Field::Emptied);
        all_done(&c);
        assert_eq!(c.stand().len(), 1);
        index.finds(|chat, id| (chat == CHAT && id == "1").then(|| "$1".into()));
        c.server.done.lock().unwrap().clear(); // the other program's own copies, which it has none of
        c.outbox.look();
        assert!(c.stand().is_empty());
        assert_eq!(*c.server.done.lock().unwrap(), [("f-1".to_string(), true)]);
    }

    /// Taken back while it is made ready, and sent again without the quote: what
    /// comes of the first try is no longer meant, whether it worked or not.
    #[test]
    fn a_recording_goes_as_it_was_sent_last() {
        for broken in [false, true] {
            let c = Corvy::new();
            let first = |mut out: Out| {
                out.reply_to = Some("$q".into());
                out.file.iter_mut().filter(|_| broken).for_each(|f| f.name = "broken".into());
                out
            };
            let ready = c.server.packs.lock().unwrap();
            c.outbox.post(CHAT, vec![first(recording("v1"))], None, Field::Emptied);
            until("it is being made ready", || c.server.packing.load(Ordering::Relaxed));
            c.outbox.take_back(CHAT, "v1", "").unwrap();
            c.outbox.post(CHAT, vec![recording("v1")], None, Field::Emptied);
            drop(ready);
            all_done(&c);
            assert_eq!((c.server.got(), c.stand()), (vec![" [Voice]".to_string()], vec![]), "{broken}");
        }
    }

    #[test]
    fn a_no_is_about_one_message_and_the_others_go() {
        let c = Corvy::new();
        c.server.moods(&[Refuses]);
        let hangs = c.server.hangs.lock().unwrap();
        c.post("1", "One");
        c.outbox.post(CHAT, vec![file("2", "broken.jpg", "picture", "Look"), file("3", "b.jpg", "picture", "")], None, Field::Emptied);
        c.post("4", "Four");
        drop(hangs);
        all_done(&c);
        assert_eq!(c.server.got(), [" [b.jpg]", "Four"]);
        assert_eq!(c.stand(), ["1: The chat was closed.", "2: “broken.jpg” is broken."]);
        // Tried again, only that one goes.
        c.outbox.again(CHAT, "1", false);
        all_done(&c);
        assert_eq!(c.server.got(), [" [b.jpg]", "Four", "One"]);
        assert_eq!(c.stand().len(), 1);
        c.outbox.take_back(CHAT, "2", "").unwrap();
        assert_eq!(*c.server.done.lock().unwrap(), [("f-3".to_string(), true), ("f-2".into(), false)], "their copies aren't needed any more");
    }

    /// The second try meets a server that isn't there or says no. That says
    /// nothing about the first, which may have arrived.
    #[test]
    fn what_was_unsure_stays_it_whatever_the_next_try_meets() {
        for (first, next) in [(Silent, Refuses), (Deaf, Refuses)] {
            let c = Corvy::new();
            c.server.moods(&[first, next]);
            c.post("1", "One");
            all_done(&c);
            assert_eq!(c.stand(), ["1?: The chat was closed."]);
            c.outbox.again(CHAT, "1", false);
            all_done(&c);
            assert_eq!(c.server.got(), ["One"], "as the same message");
        }
        let mut c = Corvy::new();
        c.patience(Duration::ZERO);
        for (mood, says) in [(Silent, "1?: Corvy’s server gave no answer."), (Gone, "1?: Corvy’s server isn’t running right now.")] {
            c.server.moods(&[mood]);
            if mood == Silent { c.post("1", "One") } else { c.outbox.again(CHAT, "1", false) }
            all_done(&c);
            assert_eq!(c.stand(), [says]);
        }
        // The index has it: it did arrive.
        c.outbox.arrived(CHAT, &json!([{ "id": "$else", "txn": "9" }, { "id": "$1", "txn": "1" }, { "id": "$other" }]));
        assert!(c.stand().is_empty() && c.written().is_empty());
        assert_eq!(c.outbox.of(CHAT)["out"][0]["event_id"], "$1");
    }

    /// The answer was lost, and before the next try the user takes it back.
    #[test]
    fn what_is_taken_back_says_if_it_may_have_arrived() {
        for (mood, unsure) in [(Silent, true), (Deaf, true), (Gone, false)] {
            let mut c = Corvy::new();
            c.pauses_long();
            c.server.moods(&[mood]);
            c.post("1", "See you at 7");
            until("the first try is over", || c.outbox.lock()[CHAT].tries == 1);
            assert_eq!(c.outbox.take_back(CHAT, "1", "").unwrap(), unsure);
            all_done(&c);
            assert_eq!(c.server.got().len(), usize::from(mood == Silent), "it isn't tried again");
            assert!(c.stand().is_empty() && c.written().is_empty());
        }
    }

    /// Tuwunel may answer with an error after it has stored the message.
    #[test]
    fn a_trouble_of_the_server_says_nothing_about_the_message() {
        let c = Corvy::new();
        c.server.moods(&[Stumbles]);
        c.post("1", "One");
        c.post("2", "Two");
        all_done(&c);
        assert_eq!(c.stand(), ["1?: Corvy’s server had a problem (Internal server error)."]);
        c.outbox.again(CHAT, "1", false);
        all_done(&c);
        assert_eq!(c.server.got(), ["One", "Two"], "as the same message");
    }

    #[test]
    fn what_the_mac_slept_through_does_not_go_by_itself() {
        let c = Corvy::new();
        let hours = |h: i64| now() - h * 3_600_000;
        c.outbox.post(CHAT, vec![Out { at: hours(8), ..out("1", "On my way") }, Out { at: hours(8), ..out("2", "Bread?") }], None, Field::Emptied);
        c.post("3", "Good morning");
        all_done(&c);
        assert_eq!(c.server.got(), ["Good morning"]);
        assert_eq!(c.stand(), ["1", "2"].map(|id| format!("{id}: The Mac slept before it went out.")));
        // One word sends them, as after a server that was away.
        c.outbox.again(CHAT, "1", false);
        all_done(&c);
        assert_eq!(c.server.got(), ["Good morning", "On my way", "Bread?"]);
        // To wait behind another one, however long, isn't sleeping.
        let mut c = Corvy::new();
        c.pace().young = Duration::from_millis(100);
        let hangs = c.server.hangs.lock().unwrap();
        c.post("1", "A long video");
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("2", "") }], None, Field::Emptied);
        c.post("3", "And this");
        std::thread::sleep(Duration::from_millis(300));
        c.outbox.post(CHAT, vec![Out { at: now() - 300, ..file("2-0", "b.jpg", "picture", "") }], Some("2"), Field::Stays);
        drop(hangs);
        all_done(&c);
        assert_eq!(c.server.got(), ["A long video", " [b.jpg]", "And this"]);
    }

    /// The lid is closed while a video is made ready: that is a sleep like any other.
    #[test]
    fn what_was_made_ready_in_a_sleep_does_not_go_by_itself() {
        let c = Corvy::new();
        let ready = c.server.packs.lock().unwrap();
        c.outbox.post(CHAT, vec![file("1", "film.mp4", "video", "The film")], None, Field::Emptied);
        c.post("2", "Did you see it?");
        until("it is being made ready", || c.server.packing.load(Ordering::Relaxed));
        // Eight hours pass, but not on the clock that stands still in a sleep.
        c.outbox.shelf.change(CHAT, &[], |lies| lies.outs.iter_mut().for_each(|o| o.at -= 8 * 3_600_000)).unwrap();
        drop(ready);
        all_done(&c);
        assert_eq!(c.server.got(), [""; 0]);
        assert_eq!(c.stand(), ["1", "2"].map(|id| format!("{id}: The Mac slept before it went out.")));
        // It is ready by now, and doesn't have to be made so again.
        assert!(c.written()[0].content.is_some());
        c.outbox.again(CHAT, "1", false);
        all_done(&c);
        assert_eq!(c.server.got(), ["The film [film.mp4]", "Did you see it?"]);
    }

    /// Sent anew for one that the network refused: if Corvy ends before its file is ready, that
    /// one is there again, with its file. So nothing is lost, and nothing stands there twice.
    #[test]
    fn what_has_lost_its_file_gives_way_to_the_one_it_was_to_replace() {
        let mut c = Corvy::new();
        let anew = |o: Out| Out { replaces: Some(format!("$old {}", o.id)), ..o };
        c.restart(Duration::ZERO); // nobody sends yet
        c.outbox.post(CHAT, vec![anew(out("1", "Hi")), anew(file("2", "a.jpg", "picture", "Look"))], None, Field::Stays);
        c.outbox.post(CHAT, vec![anew(Out { waits: true, ..out("3", "And this") }), file("4", "b.jpg", "picture", "")], None, Field::Stays);
        assert_eq!(c.outbox.of(CHAT)["out"][1]["replaces"], "$old 2", "the window draws only one of the two");
        c.restart(Duration::ZERO);
        c.outbox.begins();
        all_done(&c);
        assert_eq!(c.server.got(), ["Hi"]);
        assert_eq!(c.stand(), ["4: “b.jpg” was still being prepared when Corvy was closed."], "what replaces nothing says that it is lost");
        assert_eq!(c.written().len(), 1);
        assert_eq!(c.outbox.shelf.leaving().unwrap().into_iter().map(|one| one.event).collect::<Vec<_>>(), ["$old 1"]);
        // Nor does it stand there if its file couldn't be had in the first place.
        c.outbox.post(CHAT, vec![Out { lost: true, failed: Some("It is gone.".into()), ..anew(file("5", "c.jpg", "picture", "")) }], None, Field::Stays);
        assert!(c.outbox.of(CHAT)["out"].as_array().unwrap().iter().all(|o| o["id"] != "5"));
    }

    /// The menu was still open when it went.
    #[test]
    fn what_has_gone_cannot_be_taken_back() {
        let c = Corvy::new();
        c.post("1", "One");
        all_done(&c);
        assert_eq!(c.outbox.take_back(CHAT, "1", "").unwrap_err(), "It has been sent already.");
    }

    /// Corvy ended while the message was out. The server got it, or it didn't.
    #[test]
    fn after_a_crash_or_a_restart_the_same_message_goes_again() {
        for arrived in [true, false] {
            let mut c = Corvy::new();
            c.server.moods(&[if arrived { Silent } else { Deaf }]);
            c.server.away.store(false, Ordering::Relaxed);
            let first = c.server.clone();
            c.patience(Duration::ZERO);
            c.post("1", "One");
            all_done(&c);
            // As it was written down right before it went.
            let mut left = c.written();
            (left[0].failed, left[0].code) = (None, None);
            assert!(left[0].unsure && left[0].content.is_some());
            c.outbox.shelf.change(CHAT, &[], |lies| lies.outs = left.clone()).unwrap();
            assert_eq!(first.got().len(), usize::from(arrived));

            c.restart(Duration::from_secs(5));
            assert!(c.stand().is_empty(), "it was just written, so it goes on");
            c.outbox.begins();
            all_done(&c);
            assert_eq!(c.server.got(), ["One"]);
            assert!(c.written().is_empty());

            // Much later it stands there, and says what is known.
            c.outbox.shelf.change(CHAT, &[], |lies| lies.outs = left.clone()).unwrap();
            c.restart(Duration::from_secs(3600));
            c.outbox.begins();
            all_done(&c);
            assert_eq!(c.stand(), ["1?: Corvy was closed before the answer came."]);
            c.outbox.again(CHAT, "1", false);
            all_done(&c);
            assert_eq!(c.server.got(), ["One"]);
        }
    }

    #[test]
    fn no_text_is_lost_with_its_file() {
        let mut c = Corvy::new();
        let hangs = c.server.hangs.lock().unwrap();
        c.post("0", "First");
        until("the first holds up the others", || c.server.asked.load(Ordering::Relaxed) == 1);
        c.outbox.post(CHAT, vec![file("1", "a.jpg", "picture", "Look"), file("2", "b.jpg", "picture", "")], None, Field::Emptied);
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("3", "And these") }], None, Field::Emptied);
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("4", "") }], None, Field::Emptied);
        // One the user recorded outlasts Corvy, so it just goes.
        c.outbox.post(CHAT, vec![recording("v5")], None, Field::Emptied);
        let written = c.outbox.shelf.all().unwrap().remove(0).1.outs;
        drop(hangs);
        until("it has gone", || c.server.got().len() == 3);
        all_done(&c);
        c.outbox.shelf.change(CHAT, &[], |lies| lies.outs = written).unwrap();
        c.server.got.lock().unwrap().clear();
        c.restart(Duration::ZERO);
        c.outbox.begins();
        all_done(&c);
        assert_eq!(c.stand(), [
            "1: “a.jpg” was still being prepared when Corvy was closed.",
            "2: “b.jpg” was still being prepared when Corvy was closed.",
            "3: Corvy was closed before its files were here.",
            "4: Corvy was closed before its files were here.",
        ]);
        let shown = c.outbox.of(CHAT);
        let which = |what: &str| shown["out"].as_array().unwrap().iter().filter(|o| o[what] == true).map(|o| o["id"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!((which("cut"), which("lost")), (vec!["1", "3"], vec!["2", "4"]), "only the words are left, or nothing");
        for (saw_it, got) in [(false, vec!["First", " [Voice]"]), (true, vec!["First", " [Voice]", "Look", "And these"])] {
            for id in ["1", "2", "3"] {
                c.outbox.again(CHAT, id, saw_it);
            }
            all_done(&c);
            assert_eq!(c.server.got(), got, "whoever wants the file too has to hear first that it is gone");
        }
        assert_eq!(*c.server.done.lock().unwrap(), [("v5".to_string(), true)]);
        assert_eq!(c.stand().len(), 2, "files without a text can only be deleted");
    }

    #[test]
    fn files_that_are_still_fetched_hold_their_place() {
        let c = Corvy::new();
        let quote = |o: Out| Out { reply_to: Some("$q".into()), ..o };
        c.outbox.post(CHAT, vec![quote(Out { waits: true, ..out("1", "Look") })], None, Field::Emptied);
        c.post("2", "Two");
        std::thread::sleep(Duration::from_millis(20));
        assert!(c.server.got().is_empty());
        // The text can't go with a sound, so it goes before it, with the quote.
        let came = || vec![quote(file("1-0", "a.mp3", "sound", "Look")), file("1-1", "b.jpg", "picture", "")];
        c.outbox.post(CHAT, came(), Some("1"), Field::Stays);
        c.outbox.post(CHAT, came(), Some("1"), Field::Stays);
        all_done(&c);
        assert_eq!(c.server.got(), ["↩ Look", " [a.mp3]", " [b.jpg]", "Two"]);
        // Taken back meanwhile, they aren't wanted any more, and hold up nobody.
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("3", "Three") }], None, Field::Emptied);
        c.post("4", "Four");
        c.outbox.take_back(CHAT, "3", "").unwrap();
        c.outbox.post(CHAT, vec![file("3-0", "c.jpg", "picture", "Three")], Some("3"), Field::Stays);
        all_done(&c);
        assert_eq!(c.server.got().last().unwrap(), "Four");
        assert_eq!(c.server.got().len(), 5);
    }

    #[test]
    fn if_nothing_can_be_written_down_it_goes_all_the_same() {
        let c = Corvy::new();
        c.outbox.shelf.all().unwrap();
        let shut = c.shut();
        c.post("1", "One");
        all_done(&c);
        // Those that wait now would be lost with Corvy: the window says it, once.
        let warned = || c.server.told.lock().unwrap().iter().filter(|t| t["trouble"].is_string()).count();
        assert_eq!(warned(), 1);
        c.post("2", "Two");
        all_done(&c);
        assert_eq!(warned(), 1);
        drop(shut);
        assert_eq!(c.server.got(), ["One", "Two"]);
        // What went or was deleted meanwhile is gone with the next that can be.
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("3", "Three") }], None, Field::Emptied);
        let shut = c.shut();
        c.outbox.take_back("!ben:x", "3", "").unwrap();
        assert_eq!(warned(), 1, "there is nothing to lose");
        c.outbox.post("!cleo:x", vec![Out { waits: true, ..out("5", "Five") }], None, Field::Emptied);
        assert_eq!(warned(), 2, "it had worked meanwhile");
        c.outbox.take_back("!cleo:x", "5", "").unwrap();
        drop(shut);
        assert_eq!(c.written().len(), 1);
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("4", "Four") }], None, Field::Emptied);
        assert_eq!(c.written().iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["4"]);
    }

    /// The file can't be read when Corvy starts: what is in it isn't lost for it.
    #[test]
    fn what_could_not_be_read_at_the_start_stays_for_the_next_one() {
        let mut c = Corvy::new();
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("1", "One") }], None, Field::Emptied);
        let shut = c.shut();
        c.outbox = Corvy::opened(&c.dir, &c.server);
        c.outbox.begins();
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("2", "Two") }], None, Field::Emptied);
        drop(shut);
        assert_eq!(c.written().iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["1"], "nothing was written over it");
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("3", "Three") }], None, Field::Emptied);
        assert_eq!(c.written().iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
    }

    /// Taken back while nobody can read the file: it may lie there, and go with the next
    /// start. What goes on without it, or never outlasts Corvy, is no reason to say so.
    #[test]
    fn it_says_so_if_nobody_can_look_whether_what_was_taken_back_is_gone() {
        let mut c = Corvy::new();
        c.pauses_long();
        c.server.moods(&[Gone; 100]);
        c.post("1", "One");
        until("the first try is over", || c.outbox.lock()[CHAT].tries > 0);
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("2", "Two") }], None, Field::Emptied);
        let shut = c.shut();
        let said = || c.server.told.lock().unwrap().iter().filter(|t| t["back"] == true).count();
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("3", "Two") }], Some("2"), Field::Stays);
        assert_eq!(said(), 0);
        c.outbox.take_back(CHAT, "1", "One").unwrap();
        let _nobody_goes_on = c.outbox.lock();
        drop(shut);
        assert_eq!((said(), c.written().len()), (1, 2), "both are still written down");
    }

    /// The disk was full when it was taken back, and isn't any more. Nothing happens in
    /// that chat again before Corvy is quit, so that is the last chance to write it down.
    #[test]
    fn what_could_not_be_written_down_is_when_corvy_is_quit() {
        let c = Corvy::new();
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("1", "One") }], None, Field::Emptied);
        let shut = c.shut();
        c.outbox.take_back(CHAT, "1", "One").unwrap();
        c.outbox.finish(Duration::ZERO);
        drop(shut);
        assert_eq!(c.written().len(), 1, "it still couldn't be");
        c.outbox.finish(Duration::ZERO);
        assert_eq!(c.written().len(), 0);
    }

    #[test]
    fn corvy_waits_a_moment_for_the_last_answer_and_no_longer() {
        let c = Corvy::new();
        let hangs = c.server.hangs.lock().unwrap();
        c.post("1", "One");
        let start = std::time::Instant::now();
        c.outbox.finish(Duration::from_millis(50));
        assert!((50..5000).contains(&start.elapsed().as_millis()));
        assert_eq!(c.written().len(), 1);
        drop(hangs);
        c.outbox.finish(Duration::from_secs(10));
        assert_eq!((c.server.got().len(), c.written().len()), (1, 0));
    }
}
