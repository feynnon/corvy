//! What you have sent, until the server has it. The window shows a message in
//! the moment ↩ is pressed and hands it over here (`post`). Here it waits for its
//! turn, is tried again while nobody answers, and is said to be not sent if that
//! doesn't help. The window waits for none of it.
//!
//! Nothing gets lost: from the moment it is handed over until the server has it,
//! it lies beside the drafts (drafts.rs). Nothing goes twice: a message has one
//! number for good, which is its Matrix transaction, and it is written down as it
//! goes out, before it does. After a broken connection, a crash or a restart the
//! very same goes again, and a server that has it already says so
//! (docs/research/2026-12-30-instant-send.md).
//!
//! In each chat one goes after the other, in the order they were written. If the
//! server is away, the later ones wait with the first. If it says no to one, only
//! that one stays, and the others go on.

use inbox::config::{self, Owner};
use inbox::files::Packing;
use inbox::matrix::{maybe_done, passes, reason, text_message, Client};
use inbox::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::Emitter;

use crate::{attach, drafts, voice, Res};

#[cfg(not(test))]
use std::{sync::{Condvar, Mutex, MutexGuard}, thread::{sleep, spawn}, time::Instant};
// The same, but every_order.rs can say who goes next.
#[cfg(test)]
use crate::turns::{sleep, spawn, Condvar, Instant, Mutex, MutexGuard};

/// One message on its way: a text, or a file with or without one.
#[derive(Clone, Default, Serialize, Deserialize)]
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
    /// Why it wasn't sent, as a sentence. It stays until the user decides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    /// It failed only because nobody was there, and so did all after it.
    #[serde(skip_serializing_if = "is_not")]
    pub away: bool,
    /// Its file is gone, so there is nothing to try again.
    #[serde(skip_serializing_if = "is_not")]
    pub lost: bool,
    /// Its files are gone, but there were words with them: only those could go.
    #[serde(skip_serializing_if = "is_not")]
    pub cut: bool,
    /// What the server calls it, once it has it.
    #[serde(skip)]
    pub event: Option<(String, Instant)>,
    /// Since when it is being tried.
    #[serde(skip)]
    pub since: Option<Instant>,
    /// Since when this Corvy has it. That clock stands still while the Mac sleeps.
    #[serde(skip)]
    pub here: Option<Instant>,
}

impl Out {
    /// A recording has one number for good, and its message has the same (voice.rs).
    fn recording(&self) -> Option<&str> {
        self.file.as_ref().map(|f| f.id.as_str()).filter(|id| *id == self.id)
    }

    /// Whether it could still go if Corvy started anew: copies of files end with it.
    fn outlasts(&self) -> bool {
        !self.waits && (self.content.is_some() || self.file.is_none() || self.recording().is_some())
    }

    /// For how long of the time since ↩ the Mac slept, or Corvy didn't run.
    fn missed(&self) -> Duration {
        let ago = Duration::from_millis((now() - self.at).max(0) as u64);
        ago.saturating_sub(self.here.map_or(Duration::ZERO, |here| here.elapsed()))
    }

    /// `what`: "The Mac slept" or "Corvy was closed". An earlier try may have
    /// arrived; then only the answer is missing.
    fn too_late(&mut self, what: &str) {
        let before = if self.unsure { "the answer came" } else { "it went out" };
        (self.failed, self.away) = (Some(format!("{what} before {before}.")), true);
    }
}

fn is_not(b: &bool) -> bool {
    !b
}

/// A file as the window shows it. `id` is the one it has while Corvy runs
/// (attach.rs).
#[derive(Clone, Default, Serialize, Deserialize)]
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
    /// Returns what the server calls it.
    fn send(&self, chat: &str, content: &Value, id: &str) -> anyhow::Result<String>;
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

const PACE: Pace = Pace {
    pause: Duration::from_millis(250),
    most: Duration::from_secs(4),
    patience: Duration::from_secs(60),
    young: Duration::from_secs(600),
};
/// What went stays known for so long: the index has it after a moment.
const RECENT: Duration = Duration::from_secs(60);
/// So many numbers are known in each chat, so that none is taken twice.
const KNOWN: usize = 200;

#[derive(Default)]
struct Chat {
    outs: Vec<Out>,
    /// Went a moment ago.
    went: Vec<Out>,
    known: VecDeque<String>,
    /// Went or were taken back, and may still be on the disk.
    gone: BTreeSet<String>,
    /// What lies on the disk of it is older than this: it couldn't be written down.
    behind: bool,
    /// Somebody is at it.
    works: bool,
    /// This one is out, and the answer isn't there yet.
    goes: Option<String>,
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

    fn went(&mut self, id: &str, event: String) -> Option<Out> {
        let mut out = self.outs.remove(self.place(id)?);
        (out.content, out.failed, out.unsure) = (None, None, false);
        out.event = Some((event, Instant::now()));
        self.went.push(out.clone());
        Some(out)
    }

    /// Whether it is worth trying again by itself.
    fn hopes(&self, pace: &Pace) -> bool {
        let new = |o: &Out| o.failed.is_none() && o.since.is_none_or(|s| s.elapsed() < pace.patience) && o.missed() < pace.young;
        self.outs.iter().any(new)
    }

    fn shown(&self) -> Vec<Value> {
        let recent = self.went.iter().filter(|o| o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT));
        recent
            .chain(&self.outs)
            .map(|o| {
                json!({ "id": o.id, "at": o.at, "text": o.text, "reply_to": o.reply_to, "file": o.file, "waits": o.waits,
                    "failed": o.failed, "unsure": o.failed.is_some() && o.unsure, "lost": o.lost, "cut": o.cut, "event_id": o.event.as_ref().map(|(id, _)| id) })
            })
            .collect()
    }
}

#[cfg(not(test))]
fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
#[cfg(test)]
use crate::turns::wall as now;

pub struct Outbox {
    at: PathBuf,
    way: Box<dyn Way>,
    pace: Pace,
    chats: Mutex<BTreeMap<String, Chat>>,
    /// The window knows that nothing can be written down.
    warned: AtomicBool,
    stir: Condvar,
}

impl Outbox {
    /// With what was still on its way when Corvy last ended. `start` sends it.
    pub fn open(at: PathBuf, way: Box<dyn Way>, pace: Pace) -> Arc<Outbox> {
        let mut chats = BTreeMap::new();
        let left = drafts::queued(&at).unwrap_or_else(|e| {
            eprintln!("drafts.json can't be read: {e}");
            vec![] // it stays as it is (drafts::queue), for the next start
        });
        for (chat, outs) in left {
            let outs: Vec<Out> = outs.into_iter().map(|o| after_a_restart(o, &pace, |file, id| way.still(&chat, file, id))).collect();
            let known = outs.iter().map(|o| o.id.clone()).collect();
            chats.insert(chat, Chat { outs, known, ..Default::default() });
        }
        Arc::new(Outbox { at, way, pace, chats: Mutex::new(chats), warned: AtomicBool::new(false), stir: Condvar::new() })
    }

    pub fn start(self: &Arc<Self>) {
        let chats: Vec<String> = self.lock().keys().cloned().collect();
        chats.iter().for_each(|chat| self.go(chat));
    }

    #[cfg_attr(test, track_caller)]
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Chat>> {
        self.chats.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    /// Changes a chat's messages, writes them down and tells the window. If they
    /// can't be written down, they go all the same, and the window says once what
    /// that means for those that wait. `posted`: what stood in the
    /// field is among them now, so it is no draft any more; one step, or a crash
    /// between the two would leave it in both places or in none.
    fn change<T>(&self, chat: &str, posted: bool, how: impl FnOnce(&mut Chat) -> T) -> T {
        let mut chats = self.lock();
        let c = chats.entry(chat.into()).or_default();
        let before: Vec<(String, bool)> = c.outs.iter().map(|o| (o.id.clone(), o.outlasts())).collect();
        let done = how(c);
        let off: Vec<(String, bool)> = before.into_iter().filter(|(id, _)| c.place(id).is_none()).collect();
        c.gone.extend(off.iter().map(|(id, _)| id.clone()));
        match drafts::queue(&self.at, chat, &c.outs, &c.gone, posted) {
            Ok(()) => {
                c.gone.clear();
                c.behind = false;
            }
            Err(e) => {
                c.behind = true;
                eprintln!("drafts.json can't be read or written: {e}");
                if !c.outs.is_empty() && !self.warned.swap(true, Ordering::Relaxed) {
                    self.way.tell(&json!({ "trouble": "Corvy can’t write down what you send. Don’t quit until it is sent, or it is lost." }));
                }
                // As it lies there, it would go by itself at the next start. If nobody can
                // look now, it may.
                let back: Vec<&String> = off.iter().filter(|(id, outlasts)| *outlasts && c.went.iter().all(|went| went.id != *id)).map(|(id, _)| id).collect();
                let goes = |o: &Out| back.contains(&&o.id) && o.failed.is_none() && o.outlasts();
                if !back.is_empty() && drafts::queued(&self.at).map_or(true, |left| left.iter().any(|(on, outs)| on == chat && outs.iter().any(goes))) {
                    self.way.tell(&json!({ "back": true, "trouble": "Corvy can’t write down that you took this back. If you quit now, it may be sent at the next start." }));
                }
            }
        }
        c.went.retain(|o| o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT));
        let shown = json!(c.shown());
        if shown != c.told {
            self.way.tell(&said(chat, &shown));
            c.told = shown;
        }
        if !c.behind {
            self.catch_up(&mut chats);
        }
        done
    }

    /// Writes down what couldn't be when it happened, in all chats: it may be long
    /// until something happens there again, and at the next start what is old would go,
    /// or stand there as not sent.
    fn catch_up(&self, chats: &mut BTreeMap<String, Chat>) {
        for (chat, c) in chats.iter_mut().filter(|(_, c)| c.behind) {
            if drafts::queue(&self.at, chat, &c.outs, &c.gone, false).is_err() {
                return;
            }
            c.gone.clear();
            c.behind = false;
        }
        if chats.values().any(|c| !c.outs.is_empty()) {
            self.warned.store(false, Ordering::Relaxed);
        }
    }

    /// Takes messages over, all from one ↩. With `instead` they come in the place
    /// of the one that waited for its files. The same again changes nothing: if
    /// the window is loaded anew while it waits for the answer, Tauri takes that
    /// for a failure and calls the command again (its ipc-protocol.js).
    pub fn post(self: &Arc<Self>, chat: &str, parts: Vec<Out>, instead: Option<&str>) {
        self.change(chat, instead.is_none(), |c| {
            if parts.iter().any(|p| c.known.contains(&p.id)) {
                return;
            }
            let now = Some(Instant::now());
            let (at, here) = match instead.map(|id| c.place(id)) {
                None => (c.outs.len(), now),
                Some(Some(place)) => (place, c.outs.remove(place).here),
                Some(None) => return, // taken back meanwhile
            };
            c.known.extend(parts.iter().map(|p| p.id.clone()));
            c.known.drain(..c.known.len().saturating_sub(KNOWN));
            c.stirred += 1;
            c.outs.splice(at..at, parts.into_iter().map(|p| Out { since: now, here, ..p }));
        });
        self.go(chat);
    }

    /// The user wants this one tried again; if nobody was there for it, all that
    /// stand there for the same reason go too, in their order. It counts as
    /// written now: it comes after what has gone since.
    pub fn again(self: &Arc<Self>, chat: &str, id: &str) {
        self.change(chat, false, |c| {
            let Some(one) = c.find(id).filter(|o| o.failed.is_some() && !o.lost) else { return };
            let away = one.away;
            let (mut again, rest): (Vec<Out>, Vec<Out>) =
                std::mem::take(&mut c.outs).into_iter().partition(|o| o.id == id || (away && o.away && o.failed.is_some()));
            for o in &mut again {
                (o.failed, o.away, o.cut, o.at) = (None, false, false, now());
                (o.since, o.here) = (Some(Instant::now()), Some(Instant::now()));
            }
            c.outs = rest;
            c.outs.append(&mut again);
            (c.stirred, c.tries) = (c.stirred + 1, 0);
        });
        self.go(chat);
    }

    /// The user doesn't want it any more. One that is out can't be taken back, nor
    /// one that has gone while they still saw it waiting.
    /// Says whether an earlier try may have arrived all the same. `words`: those the
    /// user saw with it. If they were parted from their file in this very moment
    /// (`apart`), they are meant too, and it is taken back as a whole or not at all.
    pub fn take_back(self: &Arc<Self>, chat: &str, id: &str, words: &str) -> Result<bool, String> {
        let (gone, unsure) = self.change(chat, false, |c| {
            let on_its_way = Err("It is on its way already.".to_string());
            if c.goes.as_deref() == Some(id) {
                return on_its_way;
            }
            let mut place = c.place(id).ok_or("It has been sent already.")?;
            let mut unsure = c.outs[place].unsure;
            if !words.is_empty() && c.outs[place].text.is_empty() {
                let text = text_of(id);
                let Some(before) = c.place(&text).filter(|_| c.goes.as_ref() != Some(&text)) else { return on_its_way };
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
        })?;
        if let Some(file) = gone.file {
            self.way.done(&file.id, false);
        }
        self.go(chat); // it may have held up the others
        Ok(unsure)
    }

    /// These messages are in the index. If one is among those nobody knew the
    /// fate of, it did arrive.
    pub fn arrived(&self, chat: &str, messages: &Value) {
        let there = |c: &Chat, m: &Value| {
            let id = m["txn"].as_str()?;
            (c.goes.as_deref() != Some(id) && c.outs.iter().any(|o| o.id == id)).then(|| (id.to_string(), m["id"].as_str().unwrap_or_default().to_string()))
        };
        let found: Vec<(String, String)> = {
            let chats = self.lock();
            let Some(c) = chats.get(chat).filter(|c| !c.outs.is_empty()) else { return };
            messages.as_array().into_iter().flatten().filter_map(|m| there(c, m)).collect()
        };
        for (id, event) in found {
            self.has(chat, &id, event);
        }
    }

    /// The server has it.
    fn has(&self, chat: &str, id: &str, event: String) {
        let went = self.change(chat, false, |c| {
            c.goes.take_if(|goes| goes == id);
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
    pub fn finish(&self, patience: Duration) {
        let start = Instant::now();
        let busy = || self.lock().values().any(|c| c.works && c.tries == 0);
        while busy() && start.elapsed() < patience {
            sleep(Duration::from_millis(10));
        }
        self.catch_up(&mut self.lock());
    }

    /// Sees to it that somebody sends what waits in this chat.
    fn go(self: &Arc<Self>, chat: &str) {
        self.stir.notify_all();
        {
            let mut chats = self.lock();
            let Some(c) = chats.get_mut(chat) else { return };
            if c.works || next(c).is_none() {
                return;
            }
            c.works = true;
        }
        let (me, chat) = (self.clone(), chat.to_string());
        spawn(move || {
            let work = || while let Some(out) = me.next(&chat) { me.one(&chat, out) };
            if catch_unwind(AssertUnwindSafe(work)).is_err() {
                me.change(&chat, false, |c| {
                    (c.works, c.goes) = (false, None);
                    c.outs.iter_mut().filter(|o| o.failed.is_none() && !o.waits).for_each(|o| o.failed = Some("Corvy made a mistake.".into()));
                });
            }
        });
    }

    fn next(&self, chat: &str) -> Option<Out> {
        let mut chats = self.lock();
        let c = chats.get_mut(chat)?;
        let next = next(c).cloned();
        c.works = next.is_some();
        next
    }

    /// One try with one message.
    fn one(&self, chat: &str, out: Out) {
        if out.missed() >= self.pace.young {
            let late = |o: &&mut Out| o.failed.is_none() && !o.waits && o.missed() >= self.pace.young;
            return self.change(chat, false, |c| {
                c.outs.iter_mut().filter(late).for_each(|o| o.too_late("The Mac slept"));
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
        let goes = self.change(chat, false, |c| {
            let Some(o) = c.same(&out) else { return false };
            o.content = Some(content.clone());
            if o.missed() >= self.pace.young {
                return false; // the Mac slept while it was made ready: the next round says so
            }
            o.unsure = true;
            c.goes = Some(out.id.clone());
            true
        });
        if !goes {
            return;
        }
        match self.way.send(chat, &content, &out.id) {
            Ok(event) => self.has(chat, &out.id, event),
            Err(e) => {
                // An earlier try may have arrived, whatever this one met.
                let unsure = out.unsure || maybe_done(&e);
                self.change(chat, false, |c| {
                    c.goes = None;
                    c.find(&out.id).into_iter().for_each(|o| o.unsure = unsure);
                });
                self.failed(chat, &out, &e);
            }
        }
    }

    /// The text goes before its file, and answers what the two answered.
    fn apart(&self, chat: &str, id: &str) {
        self.change(chat, false, |c| {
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
            c.outs.insert(place, text);
        });
    }

    /// Waits a moment if it may work then. Else it stands there as not sent: that
    /// one alone after a no, all that wait if nobody is there.
    fn failed(&self, chat: &str, out: &Out, e: &anyhow::Error) {
        let away = passes(e);
        {
            let mut chats = self.lock();
            let Some(c) = chats.get_mut(chat) else { return };
            if c.same(out).is_none() {
                return; // taken back meanwhile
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
        self.change(chat, false, |c| {
            if away && c.hopes(&self.pace) {
                return; // another ↩ came in this very moment
            }
            c.tries = 0;
            for o in c.outs.iter_mut().filter(|o| o.failed.is_none() && ((o.id == out.id && o.since == out.since) || (away && !o.waits))) {
                (o.failed, o.away) = (Some(reason(e)), away);
            }
        });
    }
}

/// The number of the words that go before their file.
fn text_of(id: &str) -> String {
    format!("{id}-text")
}

/// The first that can go. One that waits for its files holds up those after it.
fn next(c: &Chat) -> Option<&Out> {
    c.outs.iter().find(|o| o.failed.is_none()).filter(|o| !o.waits)
}

/// The window may hear two of these in the wrong order, so they are counted.
fn said(chat: &str, out: &Value) -> Value {
    static N: AtomicU64 = AtomicU64::new(1);
    json!({ "chat_id": chat, "n": N.fetch_add(1, Ordering::Relaxed), "out": out })
}

/// What becomes of a message that was on its way when Corvy ended. Its file is
/// gone, unless the server has it already or `still` knows better; a text never
/// is. Nothing goes without a word: if there is nothing left to send, it says so.
fn after_a_restart(mut o: Out, pace: &Pace, still: impl Fn(&str, &str) -> bool) -> Out {
    (o.since, o.here) = (Some(Instant::now()), Some(Instant::now()));
    let gone = match &mut o.file {
        _ if o.waits => Some("Corvy was closed before its files were here.".to_string()),
        Some(file) if still(&file.id, &o.id) => None,
        Some(file) => {
            file.id.clear(); // the next file gets that number
            o.content.is_none().then(|| format!("“{}” was still being prepared when Corvy was closed.", file.name))
        }
        None => None,
    };
    if gone.is_some() {
        (o.failed, o.away, o.waits) = (gone, false, false);
        (o.lost, o.cut) = (o.text.is_empty(), !o.text.is_empty());
        o.file.take_if(|_| o.cut);
    } else if o.failed.is_none() && o.missed() >= pace.young {
        o.too_late("Corvy was closed");
    }
    o
}

// --- in the app -------------------------------------------------------------------

static OUTBOX: OnceLock<Arc<Outbox>> = OnceLock::new();

struct ToServer(tauri::AppHandle);

impl Way for ToServer {
    fn pack(&self, chat: &str, out: &Out) -> anyhow::Result<Packed> {
        let Some(file) = &out.file else { return Ok(Packed::Whole(text_message(&out.text, None, out.reply_to.as_deref()))) };
        let ready = attach::ready(&self.0, chat, &file.id).map_err(anyhow::Error::msg)?;
        let owner = Owner::load()?;
        let store = Store::open_read(&config::index_path())?;
        let client = Client::new(&owner.homeserver, &owner.access_token);
        let packing = Packing { store: &store, client: &client, ready: &|network| inbox::can_send(network, &owner) };
        if !packing.together(chat, &ready, &out.text)? {
            return Ok(Packed::Apart);
        }
        Ok(Packed::Whole(packing.file(chat, &ready, &out.text, out.reply_to.as_deref())?))
    }

    fn send(&self, chat: &str, content: &Value, id: &str) -> anyhow::Result<String> {
        let owner = Owner::load()?;
        Client::new(&owner.homeserver, &owner.access_token).send_message(chat, content, id)
    }

    fn still(&self, chat: &str, file: &str, message: &str) -> bool {
        attach::claim(chat, file, message).is_ok()
    }

    fn done(&self, file: &str, went: bool) {
        // The window shows its picture until the message is there from the index.
        if went { attach::remove(file, RECENT) } else { attach::give_back(file) }
    }

    fn note(&self, recording: &str, went: bool) {
        voice::note(recording, went);
    }

    fn tell(&self, what: &Value) {
        let _ = self.0.emit("outbox", what);
    }
}

/// A test of the built app may press ↩ in a real chat, to see how long it takes
/// until the message is drawn. Nothing of it goes out or is written down.
pub fn tested() -> bool {
    std::env::var_os("LOCAL_INBOX_SELFTEST").is_some()
}

/// Goes on with what was on its way when Corvy last ended. In a test there is no
/// outbox: a second Corvy may be running, and what waits is for that one to send.
pub fn start(app: &tauri::AppHandle) {
    if !tested() {
        voice::restore();
        OUTBOX.get_or_init(|| Outbox::open(drafts::path(), Box::new(ToServer(app.clone())), PACE)).start();
    }
}

pub fn finish() {
    OUTBOX.get().into_iter().for_each(|outbox| outbox.finish(Duration::from_secs(3)));
}

pub fn arrived(chat: &str, messages: &Value) {
    OUTBOX.get().into_iter().for_each(|outbox| outbox.arrived(chat, messages));
}

fn outbox_or() -> Result<&'static Arc<Outbox>, String> {
    OUTBOX.get().ok_or_else(|| "Corvy is still starting.".into())
}

/// Takes over what was in the reply field, as the messages it becomes. Answers
/// at once: what happens to them then comes as the event `outbox`.
#[tauri::command(async)]
pub fn post(chat_id: String, parts: Vec<Out>, instead: Option<String>) -> Res {
    if tested() {
        return Ok(Value::Null);
    }
    let outbox = outbox_or()?;
    let whole = |p: &Out| !p.id.is_empty() && (p.waits || p.file.is_some() || !p.text.trim().is_empty());
    let parts = parts.into_iter().filter(whole).map(|p| {
        // A file goes only to the chat it was put into, and once.
        let failed = p.file.as_ref().and_then(|f| attach::claim(&chat_id, &f.id, &p.id).err());
        let unsure = failed.is_none() && p.recording().is_some_and(voice::may_have_gone);
        let text = p.text.trim().to_string();
        // Only what the window can know.
        Out { id: p.id, at: p.at, text, reply_to: p.reply_to, file: p.file, waits: p.waits, lost: failed.is_some(), failed, unsure, ..Default::default() }
    });
    outbox.post(&chat_id, parts.collect(), instead.as_deref());
    Ok(outbox.of(&chat_id))
}

#[tauri::command(async)]
pub fn again(chat_id: String, id: String) -> Res {
    let outbox = outbox_or()?;
    outbox.again(&chat_id, &id);
    Ok(outbox.of(&chat_id))
}

#[tauri::command(async)]
pub fn take_back(chat_id: String, id: String, text: String) -> Res {
    Ok(json!({ "unsure": outbox_or()?.take_back(&chat_id, &id, text.trim())? }))
}

/// Everything that isn't sent yet, when the window starts: also when only the
/// window was loaded anew (macOS may end a page, Tauri loads it again). With the
/// messages they answer, as the chat shows them now.
#[tauri::command(async)]
pub fn outbox() -> Res {
    let Some(outbox) = OUTBOX.get() else { return Ok(json!([])) };
    let mut all = outbox.all();
    for one in &mut all {
        let chat = one["chat_id"].as_str().unwrap_or_default().to_string();
        for out in one["out"].as_array_mut().into_iter().flatten() {
            if let Some(answers) = out["reply_to"].as_str().and_then(|id| drafts::message(&chat, id)) {
                out["answers"] = answers;
            }
        }
    }
    Ok(all.into())
}

#[cfg(test)]
mod every_order;

#[cfg(test)]
mod tests {
    use super::*;
    use inbox::matrix::{Away, NoAnswer, Refused};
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

        fn send(&self, _: &str, content: &Value, id: &str) -> anyhow::Result<String> {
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
            Corvy { dir, server, outbox }
        }

        fn opened(dir: &tempfile::TempDir, server: &Arc<Server>) -> Arc<Outbox> {
            let pace = Pace { pause: Duration::from_millis(1), most: Duration::from_millis(5), patience: Duration::from_secs(60), young: PACE.young };
            Outbox::open(dir.path().join("drafts.json"), Box::new(server.clone()), pace)
        }

        fn pace(&mut self) -> &mut Pace {
            &mut Arc::get_mut(&mut self.outbox).expect("nobody is at it").pace
        }

        /// Nobody answers, and nobody waits any longer.
        fn patience(&mut self, patience: Duration) {
            self.pace().patience = patience;
        }

        /// As after a restart: only what was written down is known, and it was
        /// `ago` that ↩ was pressed.
        fn restart(&mut self, ago: Duration) {
            let at = self.dir.path().join("drafts.json");
            let mut all: Value = serde_json::from_slice(&std::fs::read(&at).unwrap()).unwrap();
            for out in all.as_object_mut().unwrap().values_mut().flat_map(|d| d["out"].as_array_mut().into_iter().flatten()) {
                out["at"] = json!(out["at"].as_i64().unwrap() - ago.as_millis() as i64);
            }
            std::fs::write(&at, all.to_string()).unwrap();
            // The one before belongs to a Corvy that has ended: it hears nothing.
            let got = self.server.got.lock().unwrap().clone();
            self.server = Arc::new(Server { got: Mutex::new(got), ..Default::default() });
            self.outbox = Corvy::opened(&self.dir, &self.server);
        }

        fn post(&self, id: &str, text: &str) {
            self.outbox.post(CHAT, vec![out(id, text)], None);
        }

        /// What stands there and isn't sent: "id: reason", with ? if it may be.
        fn stand(&self) -> Vec<String> {
            let all = self.outbox.of(CHAT);
            let one = |o: &Value| Some(format!("{}{}: {}", o["id"].as_str()?, if o["unsure"] == true { "?" } else { "" }, o["failed"].as_str()?));
            all["out"].as_array().unwrap().iter().filter_map(one).collect()
        }

        fn written(&self) -> Vec<Out> {
            drafts::queued(&self.dir.path().join("drafts.json")).unwrap().into_iter().flat_map(|(_, all)| all).collect()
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
        let start = Instant::now();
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
        let start = Instant::now();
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

    #[test]
    fn a_chat_does_not_wait_for_another() {
        let c = Corvy::new();
        c.outbox.post("!waits:x", vec![Out { waits: true, ..out("0", "") }], None);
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
        c.outbox.again(CHAT, "3");
        all_done(&c);
        assert_eq!(c.server.got(), ["4", "1", "3"]);
        assert!(c.stand().is_empty() && c.written().is_empty());
    }

    /// It has one number for good, so it never arrives twice.
    #[test]
    fn a_recording_that_was_taken_back_can_go_again() {
        let c = Corvy::new();
        c.server.moods(&[Refuses]);
        c.outbox.post(CHAT, vec![recording("v1")], None);
        all_done(&c);
        c.outbox.take_back(CHAT, "v1", "").unwrap();
        for _ in 0..2 {
            c.outbox.post(CHAT, vec![recording("v1")], None);
            all_done(&c);
        }
        assert_eq!((c.server.got(), c.stand().len()), (vec![" [Voice]".to_string()], 0));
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
            c.outbox.post(CHAT, vec![first(recording("v1"))], None);
            until("it is being made ready", || c.server.packing.load(Ordering::Relaxed));
            c.outbox.take_back(CHAT, "v1", "").unwrap();
            c.outbox.post(CHAT, vec![recording("v1")], None);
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
        c.outbox.post(CHAT, vec![file("2", "broken.jpg", "picture", "Look"), file("3", "b.jpg", "picture", "")], None);
        c.post("4", "Four");
        drop(hangs);
        all_done(&c);
        assert_eq!(c.server.got(), [" [b.jpg]", "Four"]);
        assert_eq!(c.stand(), ["1: The chat was closed.", "2: “broken.jpg” is broken."]);
        // Tried again, only that one goes.
        c.outbox.again(CHAT, "1");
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
            c.outbox.again(CHAT, "1");
            all_done(&c);
            assert_eq!(c.server.got(), ["One"], "as the same message");
        }
        let mut c = Corvy::new();
        c.patience(Duration::ZERO);
        for (mood, says) in [(Silent, "1?: Corvy’s server gave no answer."), (Gone, "1?: Corvy’s server isn’t running right now.")] {
            c.server.moods(&[mood]);
            if mood == Silent { c.post("1", "One") } else { c.outbox.again(CHAT, "1") }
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
            (c.pace().pause, c.pace().most) = (Duration::from_secs(60), Duration::from_secs(60));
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
        c.outbox.again(CHAT, "1");
        all_done(&c);
        assert_eq!(c.server.got(), ["One", "Two"], "as the same message");
    }

    #[test]
    fn what_the_mac_slept_through_does_not_go_by_itself() {
        let c = Corvy::new();
        let hours = |h: i64| now() - h * 3_600_000;
        c.outbox.post(CHAT, vec![Out { at: hours(8), ..out("1", "On my way") }, Out { at: hours(8), ..out("2", "Bread?") }], None);
        c.post("3", "Good morning");
        all_done(&c);
        assert_eq!(c.server.got(), ["Good morning"]);
        assert_eq!(c.stand(), ["1", "2"].map(|id| format!("{id}: The Mac slept before it went out.")));
        // One word sends them, as after a server that was away.
        c.outbox.again(CHAT, "1");
        all_done(&c);
        assert_eq!(c.server.got(), ["Good morning", "On my way", "Bread?"]);
        // To wait behind another one, however long, isn't sleeping.
        let mut c = Corvy::new();
        c.pace().young = Duration::from_millis(100);
        let hangs = c.server.hangs.lock().unwrap();
        c.post("1", "A long video");
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("2", "") }], None);
        c.post("3", "And this");
        std::thread::sleep(Duration::from_millis(300));
        c.outbox.post(CHAT, vec![Out { at: now() - 300, ..file("2-0", "b.jpg", "picture", "") }], Some("2"));
        drop(hangs);
        all_done(&c);
        assert_eq!(c.server.got(), ["A long video", " [b.jpg]", "And this"]);
    }

    /// The lid is closed while a video is made ready: that is a sleep like any other.
    #[test]
    fn what_was_made_ready_in_a_sleep_does_not_go_by_itself() {
        let c = Corvy::new();
        let ready = c.server.packs.lock().unwrap();
        c.outbox.post(CHAT, vec![file("1", "film.mp4", "video", "The film")], None);
        c.post("2", "Did you see it?");
        until("it is being made ready", || c.server.packing.load(Ordering::Relaxed));
        // Eight hours pass, but not on the clock that stands still in a sleep.
        c.outbox.lock().get_mut(CHAT).unwrap().outs.iter_mut().for_each(|o| o.at -= 8 * 3_600_000);
        drop(ready);
        all_done(&c);
        assert_eq!(c.server.got(), [""; 0]);
        assert_eq!(c.stand(), ["1", "2"].map(|id| format!("{id}: The Mac slept before it went out.")));
        // It is ready by now, and doesn't have to be made so again.
        assert!(c.written()[0].content.is_some());
        c.outbox.again(CHAT, "1");
        all_done(&c);
        assert_eq!(c.server.got(), ["The film [film.mp4]", "Did you see it?"]);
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
            let at = c.dir.path().join("drafts.json");
            let mut left = c.written();
            (left[0].failed, left[0].away) = (None, false);
            assert!(left[0].unsure && left[0].content.is_some());
            drafts::queue(&at, CHAT, &left, &BTreeSet::new(), false).unwrap();
            assert_eq!(first.got().len(), usize::from(arrived));

            c.restart(Duration::from_secs(5));
            assert!(c.stand().is_empty(), "it was just written, so it goes on");
            c.outbox.start();
            all_done(&c);
            assert_eq!(c.server.got(), ["One"]);
            assert!(c.written().is_empty());

            // Much later it stands there, and says what is known.
            drafts::queue(&at, CHAT, &left, &BTreeSet::new(), false).unwrap();
            c.restart(Duration::from_secs(3600));
            c.outbox.start();
            all_done(&c);
            assert_eq!(c.stand(), ["1?: Corvy was closed before the answer came."]);
            c.outbox.again(CHAT, "1");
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
        c.outbox.post(CHAT, vec![file("1", "a.jpg", "picture", "Look"), file("2", "b.jpg", "picture", "")], None);
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("3", "And these") }], None);
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("4", "") }], None);
        // One the user recorded outlasts Corvy, so it just goes.
        c.outbox.post(CHAT, vec![recording("v5")], None);
        let written = std::fs::read(c.dir.path().join("drafts.json")).unwrap();
        drop(hangs);
        until("it has gone", || c.server.got().len() == 3);
        all_done(&c);
        std::fs::write(c.dir.path().join("drafts.json"), written).unwrap();
        c.server.got.lock().unwrap().clear();
        c.restart(Duration::ZERO);
        assert_eq!(c.stand(), [
            "1: “a.jpg” was still being prepared when Corvy was closed.",
            "2: “b.jpg” was still being prepared when Corvy was closed.",
            "3: Corvy was closed before its files were here.",
            "4: Corvy was closed before its files were here.",
        ]);
        let shown = c.outbox.of(CHAT);
        let which = |what: &str| shown["out"].as_array().unwrap().iter().filter(|o| o[what] == true).map(|o| o["id"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!((which("cut"), which("lost")), (vec!["1", "3"], vec!["2", "4"]), "only the words are left, or nothing");
        c.outbox.start();
        for id in ["1", "2", "3"] {
            c.outbox.again(CHAT, id);
        }
        all_done(&c);
        assert_eq!(c.server.got(), ["First", " [Voice]", "Look", "And these"]);
        assert_eq!(*c.server.done.lock().unwrap(), [("v5".to_string(), true)]);
        assert_eq!(c.stand().len(), 2, "files without a text can only be deleted");
    }

    #[test]
    fn files_that_are_still_fetched_hold_their_place() {
        let c = Corvy::new();
        let quote = |o: Out| Out { reply_to: Some("$q".into()), ..o };
        c.outbox.post(CHAT, vec![quote(Out { waits: true, ..out("1", "Look") })], None);
        c.post("2", "Two");
        std::thread::sleep(Duration::from_millis(20));
        assert!(c.server.got().is_empty());
        // The text can't go with a sound, so it goes before it, with the quote.
        let came = || vec![quote(file("1-0", "a.mp3", "sound", "Look")), file("1-1", "b.jpg", "picture", "")];
        c.outbox.post(CHAT, came(), Some("1"));
        c.outbox.post(CHAT, came(), Some("1"));
        all_done(&c);
        assert_eq!(c.server.got(), ["↩ Look", " [a.mp3]", " [b.jpg]", "Two"]);
        // Taken back meanwhile, they aren't wanted any more, and hold up nobody.
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("3", "Three") }], None);
        c.post("4", "Four");
        c.outbox.take_back(CHAT, "3", "").unwrap();
        c.outbox.post(CHAT, vec![file("3-0", "c.jpg", "picture", "Three")], Some("3"));
        all_done(&c);
        assert_eq!(c.server.got().last().unwrap(), "Four");
        assert_eq!(c.server.got().len(), 5);
    }

    #[test]
    fn if_nothing_can_be_written_down_it_goes_all_the_same() {
        let c = Corvy::new();
        let may = |mode| std::fs::set_permissions(c.dir.path(), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        may(0o500);
        c.post("1", "One");
        all_done(&c);
        // Those that wait now would be lost with Corvy: the window says it, once.
        let warned = || c.server.told.lock().unwrap().iter().filter(|t| t["trouble"].is_string()).count();
        assert_eq!(warned(), 1);
        c.post("2", "Two");
        all_done(&c);
        assert_eq!(warned(), 1);
        may(0o700);
        assert_eq!(c.server.got(), ["One", "Two"]);
        // What went or was deleted meanwhile is gone with the next that can be.
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("3", "Three") }], None);
        may(0o500);
        c.outbox.take_back("!ben:x", "3", "").unwrap();
        assert_eq!(warned(), 1, "there is nothing to lose");
        c.outbox.post("!cleo:x", vec![Out { waits: true, ..out("5", "Five") }], None);
        assert_eq!(warned(), 2, "it had worked meanwhile");
        c.outbox.take_back("!cleo:x", "5", "").unwrap();
        may(0o700);
        assert_eq!(c.written().len(), 1);
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("4", "Four") }], None);
        assert_eq!(c.written().iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["4"]);
    }

    /// The file can't be read when Corvy starts: what is in it isn't lost for it.
    #[test]
    fn what_could_not_be_read_at_the_start_stays_for_the_next_one() {
        let mut c = Corvy::new();
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("1", "One") }], None);
        let at = c.dir.path().join("drafts.json");
        let may = |mode| std::fs::set_permissions(&at, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        may(0o000);
        c.outbox = Corvy::opened(&c.dir, &c.server);
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("2", "Two") }], None);
        may(0o600);
        assert_eq!(c.written().iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["1"], "nothing was written over it");
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("3", "Three") }], None);
        assert_eq!(c.written().iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
    }

    /// Taken back while nobody can read the file: it may lie there, and go with the next
    /// start. What goes on without it, or never outlasts Corvy, is no reason to say so.
    #[test]
    fn it_says_so_if_nobody_can_look_whether_what_was_taken_back_is_gone() {
        let c = Corvy::new();
        c.server.moods(&[Gone; 100]);
        c.post("1", "One");
        until("the first try is over", || c.outbox.lock()[CHAT].tries > 0);
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("2", "Two") }], None);
        let may = |mode| std::fs::set_permissions(c.dir.path().join("drafts.json"), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        may(0o000);
        let said = || c.server.told.lock().unwrap().iter().filter(|t| t["back"] == true).count();
        c.outbox.post("!ben:x", vec![Out { waits: true, ..out("3", "Two") }], Some("2"));
        assert_eq!(said(), 0);
        c.outbox.take_back(CHAT, "1", "One").unwrap();
        may(0o600);
        assert_eq!((said(), c.written().len()), (1, 2), "both are still written down");
    }

    /// The disk was full when it was taken back, and isn't any more. Nothing happens in
    /// that chat again before Corvy is quit, so that is the last chance to write it down.
    #[test]
    fn what_could_not_be_written_down_is_when_corvy_is_quit() {
        let c = Corvy::new();
        let may = |mode| std::fs::set_permissions(c.dir.path(), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        c.outbox.post(CHAT, vec![Out { waits: true, ..out("1", "One") }], None);
        may(0o500);
        c.outbox.take_back(CHAT, "1", "One").unwrap();
        c.outbox.finish(Duration::ZERO);
        assert_eq!(c.written().len(), 1, "it still can't be");
        may(0o700);
        c.outbox.finish(Duration::ZERO);
        assert_eq!(c.written().len(), 0);
    }

    #[test]
    fn corvy_waits_a_moment_for_the_last_answer_and_no_longer() {
        let c = Corvy::new();
        let hangs = c.server.hangs.lock().unwrap();
        c.post("1", "One");
        let start = Instant::now();
        c.outbox.finish(Duration::from_millis(50));
        assert!((50..5000).contains(&start.elapsed().as_millis()));
        assert_eq!(c.written().len(), 1);
        drop(hangs);
        c.outbox.finish(Duration::from_secs(10));
        assert_eq!((c.server.got().len(), c.written().len()), (1, 0));
    }
}
