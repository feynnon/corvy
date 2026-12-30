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
use inbox::matrix::{passes, reason, text_message, Client, NoAnswer};
use inbox::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::Emitter;

use crate::{attach, drafts, Res};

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
    /// What the server calls it, once it has it.
    #[serde(skip)]
    pub event: Option<(String, Instant)>,
    /// Since when it is being tried.
    #[serde(skip)]
    pub since: Option<Instant>,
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
    /// This file has gone, or was taken back.
    fn done(&self, file: &str, went: bool);
    fn tell(&self, what: &Value);
}

/// How long it tries.
pub struct Pace {
    /// Before the second try; then twice as long each time, up to `most`.
    pub pause: Duration,
    pub most: Duration,
    /// For so long after the last ↩ in a chat, while nobody answers.
    pub patience: Duration,
    /// Nothing older goes by itself, after a restart or after the Mac slept: by
    /// then you may have said it elsewhere.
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
        let new = |o: &Out| o.failed.is_none() && o.since.is_none_or(|s| s.elapsed() < pace.patience) && now() - o.at < pace.young.as_millis() as i64;
        self.outs.iter().any(new)
    }

    fn shown(&self) -> Vec<Value> {
        let recent = self.went.iter().filter(|o| o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT));
        recent
            .chain(&self.outs)
            .map(|o| {
                json!({ "id": o.id, "at": o.at, "text": o.text, "reply_to": o.reply_to, "file": o.file, "waits": o.waits,
                    "failed": o.failed, "unsure": o.failed.is_some() && o.unsure, "lost": o.lost, "event_id": o.event.as_ref().map(|(id, _)| id) })
            })
            .collect()
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

pub struct Outbox {
    at: PathBuf,
    way: Box<dyn Way>,
    pace: Pace,
    chats: Mutex<BTreeMap<String, Chat>>,
    stir: Condvar,
}

impl Outbox {
    /// With what was still on its way when Corvy last ended. `start` sends it.
    pub fn open(at: PathBuf, way: Box<dyn Way>, pace: Pace) -> Arc<Outbox> {
        let mut chats = BTreeMap::new();
        for (chat, outs) in drafts::queued(&at) {
            let outs: Vec<Out> = outs.into_iter().filter_map(|o| after_a_restart(o, &pace)).collect();
            let known = outs.iter().map(|o| o.id.clone()).collect();
            chats.insert(chat, Chat { outs, known, ..Default::default() });
        }
        Arc::new(Outbox { at, way, pace, chats: Mutex::new(chats), stir: Condvar::new() })
    }

    pub fn start(self: &Arc<Self>) {
        let chats: Vec<String> = self.lock().keys().cloned().collect();
        chats.iter().for_each(|chat| self.go(chat));
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Chat>> {
        self.chats.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    /// Changes a chat's messages, writes them down and tells the window. If they
    /// can't be written down, they go all the same. `posted`: what stood in the
    /// field is among them now, so it is no draft any more; one step, or a crash
    /// between the two would leave it in both places or in none.
    fn change<T>(&self, chat: &str, posted: bool, how: impl FnOnce(&mut Chat) -> T) -> T {
        let mut chats = self.lock();
        let c = chats.entry(chat.into()).or_default();
        let done = how(c);
        if let Err(e) = drafts::queue(&self.at, chat, &c.outs, posted) {
            eprintln!("drafts.json can't be written: {e}");
        }
        c.went.retain(|o| o.event.as_ref().is_some_and(|(_, when)| when.elapsed() < RECENT));
        let shown = json!(c.shown());
        if shown != c.told {
            self.way.tell(&said(chat, &shown));
            c.told = shown;
        }
        done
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
            let at = match instead.map(|id| c.place(id)) {
                None => c.outs.len(),
                Some(Some(place)) => { c.outs.remove(place); place }
                Some(None) => return, // taken back meanwhile
            };
            c.known.extend(parts.iter().map(|p| p.id.clone()));
            c.known.drain(..c.known.len().saturating_sub(KNOWN));
            c.stirred += 1;
            let since = Some(Instant::now());
            c.outs.splice(at..at, parts.into_iter().map(|p| Out { since, ..p }));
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
                (o.failed, o.away, o.since, o.at) = (None, false, Some(Instant::now()), now());
            }
            c.outs = rest;
            c.outs.append(&mut again);
            (c.stirred, c.tries) = (c.stirred + 1, 0);
        });
        self.go(chat);
    }

    /// The user doesn't want it any more. One that is out can't be taken back.
    pub fn take_back(self: &Arc<Self>, chat: &str, id: &str) -> Result<(), String> {
        let gone = self.change(chat, false, |c| {
            if c.goes.as_deref() == Some(id) {
                return Err("It is on its way already.".to_string());
            }
            c.stirred += 1;
            Ok(c.place(id).map(|place| c.outs.remove(place)))
        })?;
        if let Some(file) = gone.and_then(|o| o.file) {
            self.way.done(&file.id, false);
        }
        self.go(chat); // it may have held up the others
        Ok(())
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
            c.went(id, event)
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
    /// written down.
    pub fn finish(&self, patience: Duration) {
        let start = Instant::now();
        let busy = || self.lock().values().any(|c| c.works && c.tries == 0);
        while busy() && start.elapsed() < patience {
            std::thread::sleep(Duration::from_millis(10));
        }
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
        std::thread::spawn(move || {
            let work = || while let Some(out) = me.next(&chat) { me.one(&chat, out) };
            if catch_unwind(AssertUnwindSafe(work)).is_err() {
                me.change(&chat, false, |c| {
                    (c.works, c.goes) = (false, None);
                    c.outs.iter_mut().filter(|o| o.failed.is_none()).for_each(|o| o.failed = Some("Corvy made a mistake.".into()));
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
        let packed = match &out.content {
            Some(content) => Ok(Packed::Whole(content.clone())),
            None => self.way.pack(chat, &out),
        };
        let content = match packed {
            Ok(Packed::Whole(content)) => content,
            Ok(Packed::Apart) => return self.apart(chat, &out.id),
            Err(e) => return self.failed(chat, &out.id, &e),
        };
        // The last moment to take it back. What is written down now goes again if
        // Corvy ends before the answer is there.
        let goes = self.change(chat, false, |c| {
            let Some(o) = c.find(&out.id) else { return false };
            (o.content, o.unsure) = (Some(content.clone()), true);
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
                let unsure = out.unsure || e.is::<NoAnswer>();
                self.change(chat, false, |c| {
                    c.goes = None;
                    c.find(&out.id).into_iter().for_each(|o| o.unsure = unsure);
                });
                self.failed(chat, &out.id, &e);
            }
        }
    }

    /// The text goes before its file, and answers what the two answered.
    fn apart(&self, chat: &str, id: &str) {
        self.change(chat, false, |c| {
            let Some(place) = c.place(id) else { return };
            let file = &mut c.outs[place];
            let text = Out {
                id: format!("{id}-text"),
                text: std::mem::take(&mut file.text),
                reply_to: file.reply_to.take(),
                at: file.at,
                since: file.since,
                ..Default::default()
            };
            c.known.push_back(text.id.clone());
            c.outs.insert(place, text);
        });
    }

    /// Waits a moment if it may work then. Else it stands there as not sent: that
    /// one alone after a no, all that wait if nobody is there.
    fn failed(&self, chat: &str, id: &str, e: &anyhow::Error) {
        let away = passes(e);
        {
            let mut chats = self.lock();
            let Some(c) = chats.get_mut(chat) else { return };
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
            c.tries = 0;
            for o in c.outs.iter_mut().filter(|o| o.failed.is_none() && (o.id == id || (away && !o.waits))) {
                (o.failed, o.away) = (Some(reason(e)), away);
            }
        });
    }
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
/// gone, unless the server has it already; a text never is.
fn after_a_restart(mut o: Out, pace: &Pace) -> Option<Out> {
    if o.waits {
        o.waits = false;
        o.failed = Some("Its files were still being fetched when Corvy was closed.".into());
        return (!o.text.is_empty()).then_some(o);
    }
    if let Some(file) = &mut o.file {
        // The next file gets that number.
        file.id.clear();
        if o.content.is_none() {
            let gone = format!("“{}” was still being prepared when Corvy was closed.", file.name);
            (o.failed, o.away, o.lost) = (Some(gone), false, o.text.is_empty());
            if !o.lost {
                o.file = None;
            }
            return Some(o);
        }
    }
    if o.failed.is_none() && now() - o.at >= pace.young.as_millis() as i64 {
        (o.failed, o.away) = (Some("Corvy was closed before it went out.".into()), true);
    }
    o.since = Some(Instant::now());
    Some(o)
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

    fn done(&self, file: &str, went: bool) {
        // The window shows its picture until the message is there from the index.
        attach::remove(file, if went { RECENT } else { Duration::ZERO });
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
        let text = p.text.trim().to_string();
        // Only what the window can know.
        Out { id: p.id, at: p.at, text, reply_to: p.reply_to, file: p.file, waits: p.waits, lost: failed.is_some(), failed, ..Default::default() }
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
pub fn take_back(chat_id: String, id: String) -> Res {
    let outbox = outbox_or()?;
    outbox.take_back(&chat_id, &id)?;
    Ok(outbox.of(&chat_id))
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
mod tests {
    use super::*;
    use inbox::matrix::Away;
    use std::sync::atomic::AtomicBool;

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
    }

    impl Way for Arc<Server> {
        fn pack(&self, _: &str, out: &Out) -> anyhow::Result<Packed> {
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
                Some(Silent) | None => {}
            }
            let mut got = self.got.lock().unwrap();
            if !got.iter().any(|(known, _)| known == id) {
                got.push((id.into(), content["body"].as_str().unwrap().into()));
            }
            if mood == Some(Silent) {
                return Err(NoAnswer("broken off".into()).into());
            }
            Ok(format!("${id}"))
        }

        fn done(&self, file: &str, went: bool) {
            self.done.lock().unwrap().push((file.into(), went));
        }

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

        /// Nobody answers, and nobody waits any longer.
        fn patience(&mut self, patience: Duration) {
            let outbox = Arc::get_mut(&mut self.outbox).expect("nobody is at it");
            outbox.pace.patience = patience;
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
            drafts::queued(&self.dir.path().join("drafts.json")).into_iter().flat_map(|(_, all)| all).collect()
        }
    }

    fn out(id: &str, text: &str) -> Out {
        Out { id: id.into(), at: now(), text: text.into(), ..Default::default() }
    }

    fn file(id: &str, name: &str, looks: &str, text: &str) -> Out {
        Out { file: Some(File { id: format!("f-{id}"), name: name.into(), looks: looks.into(), ..Default::default() }), ..out(id, text) }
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
        assert_eq!(c.outbox.take_back(CHAT, "1").unwrap_err(), "It is on its way already.");
        c.outbox.take_back(CHAT, "2").unwrap();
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
        c.outbox.take_back(CHAT, "2").unwrap();
        c.outbox.again(CHAT, "3");
        all_done(&c);
        assert_eq!(c.server.got(), ["4", "1", "3"]);
        assert!(c.stand().is_empty() && c.written().is_empty());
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
        c.outbox.take_back(CHAT, "2").unwrap();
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
            drafts::queue(&at, CHAT, &left, false).unwrap();
            assert_eq!(first.got().len(), usize::from(arrived));

            c.restart(Duration::from_secs(5));
            assert!(c.stand().is_empty(), "it was just written, so it goes on");
            c.outbox.start();
            all_done(&c);
            assert_eq!(c.server.got(), ["One"]);
            assert!(c.written().is_empty());

            // Much later it stands there, and says what is known.
            drafts::queue(&at, CHAT, &left, false).unwrap();
            c.restart(Duration::from_secs(3600));
            c.outbox.start();
            all_done(&c);
            assert_eq!(c.stand(), ["1?: Corvy was closed before it went out."]);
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
        let written = std::fs::read(c.dir.path().join("drafts.json")).unwrap();
        drop(hangs);
        until("it has gone", || c.server.got().len() == 3);
        std::fs::write(c.dir.path().join("drafts.json"), written).unwrap();
        c.server.got.lock().unwrap().clear();
        c.restart(Duration::ZERO);
        assert_eq!(c.stand(), [
            "1: “a.jpg” was still being prepared when Corvy was closed.",
            "2: “b.jpg” was still being prepared when Corvy was closed.",
            "3: Its files were still being fetched when Corvy was closed.",
        ]);
        c.outbox.start();
        for id in ["1", "2", "3"] {
            c.outbox.again(CHAT, id);
        }
        all_done(&c);
        assert_eq!(c.server.got(), ["First", "Look", "And these"]);
        assert_eq!(c.stand().len(), 1, "a file without a text can only be deleted");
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
        c.outbox.take_back(CHAT, "3").unwrap();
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
        may(0o700);
        assert_eq!(c.server.got(), ["One"]);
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
