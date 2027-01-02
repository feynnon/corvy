//! What was written and the network doesn't have yet, by chat, so that an update, a
//! crash or a logout doesn't take it: what stands in the reply field, and the
//! messages on their way (outbox.rs). It lies in `outbox.sqlite` in the data folder,
//! and only the user can read it. Several of Corvy's programs may be at it at the same
//! time, so each change is one step that begins with what lies there now.
//!
//! What is over, sent or taken back, leaves its number there for good: so no number ever
//! goes twice. Of the message itself nothing stays.
//!
//! What another program has handed in (door.rs) also leaves there what that program
//! hears of it. Each change of that has a number of its own, so that it can say which one
//! it has seen. And which programs may do that lies here too (programs.rs): so a key ends
//! in one step with what still waits.
//!
//! A file that is broken for good stays where it is and as it was, and the next number
//! takes its place: `outbox-2.sqlite`. It isn't renamed, as others may have it open in
//! this moment, with what SQLite keeps beside it: under a name that changes hands, a
//! program that opens the new one would take the old one's log for its own.

use crate::outbox::{asks_now, gone, sent, Out};
use crate::programs::{ended, who, May, Program};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(test)]
use crate::turns::shelf as made_up;

/// What stands in a chat's reply field, and the id of the message it answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub text: String,
    pub reply_to: Option<String>,
}

/// What lies there of one chat.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lies {
    pub field: Field,
    /// In the order in which they go.
    pub outs: Vec<Out>,
    /// Went a moment ago, and may not be in the index yet.
    pub went: Vec<Out>,
    /// Of the numbers that were asked for: what they are already, in whatever chat.
    #[serde(skip)]
    pub known: BTreeMap<String, Known>,
    /// The same, of those that another program handed in: what it hears of them.
    #[serde(skip)]
    pub heard: BTreeMap<String, Heard>,
    /// For a change: these lay there, as far as this program knew, though they may be gone with
    /// a file that broke. So what isn't there after it was taken back.
    #[serde(skip)]
    pub had: Vec<Out>,
}

/// What the program that handed something in hears of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    /// The program (`who`).
    pub by: String,
    pub chat: String,
    /// Of what is in it.
    pub sum: String,
    /// How often this has changed, and as what.
    pub v: i64,
    pub is: Value,
    /// Up to which `v` the program has seen it.
    pub seen: i64,
    /// What the server calls it, if it is there although the network has refused it, and
    /// the user doesn't want it any more.
    pub leaves: Option<String>,
}

/// The network has refused this one, and it has to leave its chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaves {
    pub chat: String,
    /// Until `has_left` is told this number.
    pub id: String,
    /// What the server calls the one that leaves.
    pub event: String,
    /// It was sent anew, and `id` is the one that went in its place. Else it is that one
    /// itself, and its program has taken it back.
    pub anew: bool,
}

/// One of those that other programs have handed in, for the user's list of them.
#[derive(Clone, Debug, PartialEq)]
pub struct HandedIn {
    pub id: String,
    pub chat: String,
    /// The program (`who`).
    pub by: String,
    pub over: bool,
    /// Since when it is over, or when it was written, if it isn't yet.
    pub at: i64,
    /// What its program hears of it.
    pub is: Value,
    /// What the server calls it.
    pub event: Option<String>,
    /// All of it, until a moment after it is over.
    pub out: Option<Out>,
}

impl Heard {
    /// A program has taken this number back before anything lay here under it. So nothing ever
    /// will. `chat`: where it would have gone, or nothing if nobody knows that here. Then the
    /// program has heard that there is no such message, and nothing else is said of it.
    pub(crate) fn never(by: String, chat: &str) -> Heard {
        Heard { by, chat: chat.into(), sum: String::new(), v: 0, is: gone(false), seen: chat.is_empty().into(), leaves: None }
    }

    /// Nobody knows what would have been in it.
    pub(crate) fn never_came(&self) -> bool {
        self.sum.is_empty()
    }

    /// What was sent once doesn't become so again: the network may have refused it since.
    pub(crate) fn is_new(&self, is: &Value) -> bool {
        self.is != *is && !(is["state"] == "sent" && self.is["event_id"].is_string())
    }
}

/// What has this number already.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Known {
    Waits,
    /// The server has it, and calls it that.
    Went(String),
    Back,
}

impl Lies {
    /// This stands in the field now. A text without words is none, and then
    /// there is nothing that answers either.
    pub fn put(&mut self, text: String, reply_to: Option<String>) {
        self.field = if text.trim().is_empty() { Field::default() } else { Field { text, reply_to } };
    }

    /// What was taken back with this change.
    pub(crate) fn back<'a>(&'a self, before: &'a Lies) -> impl Iterator<Item = &'a Out> {
        let gone = |o: &&Out| self.outs.iter().chain(&self.went).all(|there| there.id != o.id);
        let over = |o: &&Out| matches!(self.known.get(&o.id), Some(Known::Went(_) | Known::Back));
        let elsewhere = move |o: &&Out| !over(o) && before.outs.iter().all(|there| there.id != o.id);
        before.outs.iter().chain(self.had.iter().filter(elsewhere)).filter(gone)
    }

    /// What the server has since this change.
    pub(crate) fn newly<'a>(&'a self, before: &'a Lies) -> impl Iterator<Item = &'a Out> {
        self.went.iter().filter(|out| before.went.iter().all(|went| went.id != out.id))
    }

    /// What the programs that handed these in hear of them after this change.
    pub(crate) fn said(&self, before: &Lies) -> Vec<(String, Value)> {
        let there = self.outs.iter().chain(self.newly(before));
        let unsure = |out: &Out| out.unsure || self.had.iter().any(|o| o.id == out.id && o.unsure);
        let back = self.back(before).map(|o| (o, gone(unsure(o))));
        there.map(|o| (o, o.is())).chain(back).filter(|(o, _)| o.by.is_some()).map(|(o, is)| (o.id.clone(), is)).collect()
    }

    /// The key of these has ended.
    pub(crate) fn ends(&mut self, by: &str) {
        self.outs.iter_mut().filter(|o| o.by.as_deref().is_some_and(|name| who(name) == by)).for_each(|o| o.asks = true);
        asks_now(&mut self.outs);
    }
}

/// Where something may stand in the field that the window doesn't know of.
enum Unseen {
    /// The window couldn't get what stood in the fields, and in which ones something did
    /// nobody could say yet.
    Any,
    /// In these chats: for that reason, or because they are locked.
    In(BTreeSet<String>),
}

impl Unseen {
    fn has(&self, chat: &str) -> bool {
        match self {
            Unseen::Any => true,
            Unseen::In(chats) => chats.contains(chat),
        }
    }
}

pub struct Shelf {
    /// The first one. If it breaks, the next takes its place (`numbered`).
    at: PathBuf,
    /// How long it waits for another program that is at it.
    patience: Duration,
    db: Mutex<Option<Open>>,
    /// Which one was open last.
    n: AtomicU32,
    /// Where something stands in the field that the window doesn't know of. So nothing it says
    /// takes its place: it is there when it asks again, at the latest at the next start.
    unseen: Mutex<Unseen>,
    /// What the user has to hear, until the window has said so. What another program has
    /// found lies in the table of the same name.
    says: Mutex<VecDeque<String>>,
}

struct Open {
    db: Connection,
    /// Which one it is, and which file.
    n: u32,
    file: u64,
}

/// Raised only when an older Corvy would lose or misread something: it leaves
/// what lies there alone then.
const VERSION: i64 = 1;

const SCHEMA: &str = "
  CREATE TABLE IF NOT EXISTS fields (chat TEXT PRIMARY KEY, text TEXT NOT NULL, reply_to TEXT) WITHOUT ROWID;
  CREATE TABLE IF NOT EXISTS outs (
    id TEXT PRIMARY KEY,
    chat TEXT NOT NULL,
    place INTEGER,                   -- in its chat; none once it is over
    one TEXT,                        -- the message, until a moment after it is over
    event TEXT,                      -- what the server calls it
    over INTEGER,                    -- since when, in ms
    -- Of those that another program handed in: which one, a checksum of what is in it,
    -- what it hears of it (JSON), how often that has changed, and which one it has seen.
    by TEXT,
    sum TEXT,
    said TEXT,
    v INTEGER NOT NULL DEFAULT 0,
    seen INTEGER NOT NULL DEFAULT 0,
    leaves TEXT                      -- what the network has refused, and has to leave the chat: this one,
                                     -- or the one that was sent anew with this one
  ) WITHOUT ROWID;
  CREATE INDEX IF NOT EXISTS outs_waiting ON outs (chat, place) WHERE place IS NOT NULL;
  CREATE INDEX IF NOT EXISTS outs_went ON outs (over) WHERE one IS NOT NULL AND over IS NOT NULL;
  CREATE INDEX IF NOT EXISTS outs_unseen ON outs (by) WHERE v > seen;
  CREATE INDEX IF NOT EXISTS outs_handed_in ON outs (over) WHERE by IS NOT NULL;
  CREATE INDEX IF NOT EXISTS outs_leave ON outs (chat) WHERE leaves IS NOT NULL;
  CREATE TABLE IF NOT EXISTS programs (key TEXT PRIMARY KEY, one TEXT NOT NULL) WITHOUT ROWID;
  -- What the window has to say to the user.
  CREATE TABLE IF NOT EXISTS says (n INTEGER PRIMARY KEY, what TEXT NOT NULL);
  -- Changed by whoever wants the others to look.
  CREATE TABLE IF NOT EXISTS stirred (one INTEGER PRIMARY KEY CHECK (one = 1), times INTEGER NOT NULL);
";

/// What went stays whole for so long: the index has it after a moment.
const RECENT: Duration = crate::outbox::RECENT;

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|broken| broken.into_inner())
}

impl Shelf {
    pub fn new(at: PathBuf) -> Shelf {
        Shelf::with_patience(at, Duration::from_secs(5))
    }

    pub fn with_patience(at: PathBuf, patience: Duration) -> Shelf {
        Shelf { at, patience, db: Mutex::new(None), n: AtomicU32::new(0), unseen: Mutex::new(Unseen::In(BTreeSet::new())), says: Mutex::default() }
    }

    pub fn path() -> PathBuf {
        crate::config::data_dir().join("outbox.sqlite")
    }

    /// In the how manieth file lies what this program has read last, or reads now. If one
    /// has broken, that is another one than before.
    pub(crate) fn file(&self) -> u32 {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::file();
        }
        self.n.load(Ordering::Relaxed)
    }

    fn numbered(&self, n: u32) -> PathBuf {
        let name = self.at.file_stem().unwrap_or_default().to_string_lossy();
        if n == 1 { self.at.clone() } else { self.at.with_file_name(format!("{name}-{n}.sqlite")) }
    }

    /// Which one counts: the last of those that follow each other. In a copy that somebody has
    /// put there may still be keys that have ended since. If nobody can say which one is the
    /// last, none counts: in one that broke may lie what has gone since.
    fn last(&self) -> std::io::Result<u32> {
        let mut n = 1;
        while std::fs::exists(self.numbered(n + 1))? {
            n += 1;
        }
        Ok(n)
    }

    /// Nothing in this one can be read, ever. Whoever says so first or last: there is one
    /// that comes next.
    fn breaks(&self, n: u32) -> std::io::Result<()> {
        makes(&self.numbered(n + 1))
    }

    /// Where two make it at the same time, SQLite says no to one of them without waiting.
    fn open(&self) -> anyhow::Result<Open> {
        let start = Instant::now();
        let mut broken = false;
        loop {
            let n = self.last()?;
            match self.opens(n) {
                Err(e) if code(&e) == Some(ErrorCode::DatabaseBusy) && start.elapsed() < self.patience => std::thread::sleep(Duration::from_millis(10)),
                Err(e) if is_broken(&e) && !std::mem::replace(&mut broken, true) => self.breaks(n)?,
                done => return done,
            }
        }
    }

    fn opens(&self, n: u32) -> anyhow::Result<Open> {
        let at = self.numbered(n);
        makes(&at)?;
        let mut db = Connection::open(&at)?;
        db.busy_timeout(self.patience)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        // So that the power may go at any time: the file itself changes only once the
        // disk has all of what stands beside it.
        db.pragma_update(None, "checkpoint_fullfsync", true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if version(&tx)? == 0 {
            tx.execute_batch(SCHEMA)?;
            if n > 1 {
                tx.execute("INSERT INTO says (what) VALUES (?1)", [told(&self.numbered(n - 1))])?;
            }
            tx.pragma_update(None, "user_version", VERSION)?;
        }
        tx.commit()?;
        Ok(Open { db, n, file: std::fs::metadata(&at)?.ino() })
    }

    /// Whether this is still the one that counts. All of Corvy may have been deleted, too.
    fn counts(&self, open: &Open) -> bool {
        let there = std::fs::metadata(self.numbered(open.n)).is_ok_and(|now| now.ino() == open.file);
        there && matches!(std::fs::exists(self.numbered(open.n + 1)), Ok(false))
    }

    /// `f` gets what lies there now, and nobody else changes it meanwhile.
    fn within<T>(&self, f: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
        self.in_one_step(TransactionBehavior::Immediate, f)
    }

    fn in_one_step<T>(&self, how: TransactionBehavior, f: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
        let mut slot = held(&self.db);
        slot.take_if(|open| !self.counts(open));
        if slot.is_none() {
            *slot = Some(self.open()?);
        }
        let open = slot.as_mut().expect("it is open");
        self.n.store(open.n, Ordering::Relaxed);
        let done = (|| {
            let tx = open.db.transaction_with_behavior(how)?;
            anyhow::ensure!(version(&tx)? <= VERSION, "a newer Corvy has written it");
            let done = f(&tx)?;
            tx.commit()?;
            Ok(done)
        })();
        // Somebody may have found in this very moment that it is broken: then what was
        // written into it doesn't count.
        let done = done.and_then(|done| if self.counts(open) { Ok(done) } else { Err(anyhow::anyhow!("another one has taken its place")) });
        if let Err(e) = &done {
            let n = open.n;
            *slot = None; // the next one looks again what there is
            if is_broken(e) {
                self.breaks(n)?;
            }
        }
        done
    }

    /// Changes what lies there of a chat, in one step or not at all. `asked`: numbers
    /// of which it should say what they are already (`known`). If it fails before
    /// anything could be read, `how` isn't called.
    pub fn change<T>(&self, chat: &str, asked: &[&str], how: impl FnOnce(&mut Lies) -> T) -> anyhow::Result<T> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::change(&self.at, chat, asked, how);
        }
        self.within(|db| changes(db, chat, asked, how))
    }

    /// The same for the program with this key, and what it hears then of this number.
    /// None if it may not write in the user's name.
    pub fn change_for<T>(&self, key: &str, chat: &str, id: &str, how: impl FnOnce(&mut Lies, &Program) -> T) -> anyhow::Result<Option<(T, Option<Heard>)>> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::change_for(&self.at, key, chat, id, how);
        }
        self.within(|db| {
            let Some(program) = may(db, key)? else { return Ok(None) };
            let done = changes(db, chat, &[id], |lies| how(lies, &program))?;
            Ok(Some((done, heard(db, id)?)))
        })
    }

    /// What the program with this key hasn't seen yet, by number. None if it may not
    /// write in the user's name.
    pub fn news(&self, key: &str) -> anyhow::Result<Option<Vec<(String, Heard)>>> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::news(&self.at, key);
        }
        self.in_one_step(TransactionBehavior::Deferred, |db| {
            let Some(program) = may(db, key)? else { return Ok(None) };
            let mut ids = db.prepare_cached("SELECT id FROM outs WHERE by = ?1 AND v > seen ORDER BY over IS NULL, over, place")?;
            let ids: Vec<String> = ids.query_map([who(&program.name)], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let one = |id: String| Ok(heard(db, &id)?.map(|heard| (id, heard)));
            Ok(Some(ids.into_iter().filter_map(|id| one(id).transpose()).collect::<anyhow::Result<_>>()?))
        })
    }

    /// The program with this key has seen these. None if it may not write in the user's name.
    pub fn seen(&self, key: &str, of: &BTreeMap<String, i64>) -> anyhow::Result<Option<()>> {
        self.within(|db| {
            let Some(program) = may(db, key)? else { return Ok(None) };
            for (id, v) in of {
                db.prepare_cached("UPDATE outs SET seen = min(v, ?3) WHERE id = ?1 AND by = ?2 AND seen < ?3")?.execute(params![id, who(&program.name), v])?;
            }
            Ok(Some(()))
        })
    }

    /// Who may write in the user's name, and who asks to. If the key of one ends, what
    /// still waits of it goes nowhere from now on.
    pub fn programs<T>(&self, how: impl FnOnce(&mut Vec<Program>) -> T) -> anyhow::Result<T> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::programs(&self.at, how);
        }
        self.within(|db| {
            let before = programs(db)?;
            let mut all = before.clone();
            let done = how(&mut all);
            for gone in before.iter().filter(|p| all.iter().all(|now| now.key != p.key)) {
                db.execute("DELETE FROM programs WHERE key = ?1", [&gone.key])?;
            }
            for new in all.iter().filter(|p| !before.contains(p)) {
                db.execute("INSERT OR REPLACE INTO programs VALUES (?1, ?2)", params![new.key, serde_json::to_string(new)?])?;
            }
            for by in ended(&before, &all) {
                let mut chats = db.prepare("SELECT DISTINCT chat FROM outs WHERE place IS NOT NULL AND by = ?1")?;
                let chats: Vec<String> = chats.query_map([&by], |r| r.get(0))?.collect::<Result<_, _>>()?;
                chats.iter().try_for_each(|chat| changes(db, chat, &[], |lies| lies.ends(&by)))?;
            }
            Ok(done)
        })
    }

    /// Who may write in the user's name, asked to, or did once. The oldest first.
    pub fn who_writes(&self) -> anyhow::Result<Vec<Program>> {
        self.in_one_step(TransactionBehavior::Deferred, programs)
    }

    /// What other programs have handed in, the newest first: what isn't over yet, then up
    /// to `most` of what is. With `before`, when one of these was over and its number, only
    /// those that were over before it.
    pub fn handed_in(&self, before: Option<(i64, &str)>, most: usize) -> anyhow::Result<Vec<HandedIn>> {
        self.in_one_step(TransactionBehavior::Deferred, |db| {
            let several = |rest: &str, with: &[&dyn rusqlite::ToSql]| -> anyhow::Result<Vec<HandedIn>> {
                let mut all = db.prepare_cached(&format!("SELECT id, chat, by, over, said, event, one FROM outs WHERE by IS NOT NULL AND chat <> '' AND {rest}"))?;
                let one = |r: &rusqlite::Row| {
                    let out: Option<Out> = r.get::<_, Option<String>>(6)?.and_then(|one| serde_json::from_str(&one).ok());
                    let over: Option<i64> = r.get(3)?;
                    let at = over.or(out.as_ref().map(|o| o.at)).unwrap_or_default();
                    let is = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default();
                    Ok(HandedIn { id: r.get(0)?, chat: r.get(1)?, by: r.get(2)?, over: over.is_some(), at, is, event: r.get(5)?, out })
                };
                Ok(all.query_map(with, one)?.collect::<Result<_, _>>()?)
            };
            let mut all = if before.is_some() { vec![] } else { several("place IS NOT NULL", &[])? };
            all.sort_by_key(|one| std::cmp::Reverse(one.at));
            let (at, id) = before.unwrap_or((i64::MAX, ""));
            all.extend(several("(over, id) < (?1, ?2) ORDER BY over DESC, id DESC LIMIT ?3", params![at, id, most as i64])?);
            Ok(all)
        })
    }

    /// What was sent in the last week for other programs, and nothing was heard of since:
    /// its number, and what the server calls it.
    pub fn sent_for_others(&self) -> anyhow::Result<Vec<(String, String)>> {
        self.in_one_step(TransactionBehavior::Deferred, |db| {
            let mut all = db.prepare_cached("SELECT id, event, said FROM outs WHERE by IS NOT NULL AND over > ?1 AND event > ''")?;
            let all = all.query_map([now() - 7 * 86_400_000], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?.collect::<Result<Vec<(String, String, String)>, _>>()?;
            Ok(all.into_iter().filter(|(_, event, said)| serde_json::from_str::<Value>(said).is_ok_and(|said| said == sent(event))).map(|(id, event, _)| (id, event)).collect())
        })
    }

    /// The network has refused this one after all, and that is what its program hears.
    pub fn refused(&self, id: &str, is: &Value) -> anyhow::Result<()> {
        self.within(|db| {
            let still = heard(db, id)?.is_some_and(|heard| heard.is["state"] == "sent");
            if still { says(db, id, is) } else { Ok(()) }
        })
    }

    /// What has to leave its chat.
    pub fn leaving(&self) -> anyhow::Result<Vec<Leaves>> {
        self.in_one_step(TransactionBehavior::Deferred, |db| {
            let mut all = db.prepare_cached("SELECT chat, id, leaves, by IS NULL FROM outs WHERE leaves IS NOT NULL")?;
            let one = |r: &rusqlite::Row| Ok(Leaves { chat: r.get(0)?, id: r.get(1)?, event: r.get(2)?, anew: r.get(3)? });
            Ok(all.query_map([], one)?.collect::<Result<_, _>>()?)
        })
    }

    pub fn has_left(&self, id: &str) -> anyhow::Result<()> {
        self.within(|db| Ok(db.execute("UPDATE outs SET leaves = NULL WHERE id = ?1", [id]).map(drop)?))
    }

    /// Whether a message in this chat is called that, also if it isn't in the index yet.
    pub fn has_event(&self, chat: &str, event: &str) -> anyhow::Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM outs WHERE chat = ?1 AND event = ?2 AND by IS NOT NULL AND over > 0)";
        self.in_one_step(TransactionBehavior::Deferred, |db| Ok(db.query_row(sql, [chat, event], |r| r.get(0))?))
    }

    /// What the program that handed this in hears of it.
    pub fn heard(&self, id: &str) -> anyhow::Result<Option<Heard>> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::heard(&self.at, id);
        }
        self.in_one_step(TransactionBehavior::Deferred, |db| heard(db, id))
    }

    /// All chats that have something there.
    pub fn all(&self) -> anyhow::Result<Vec<(String, Lies)>> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::all(&self.at);
        }
        self.in_one_step(TransactionBehavior::Deferred, |db| {
            let mut chats = db.prepare("SELECT chat FROM fields UNION SELECT chat FROM outs WHERE place IS NOT NULL ORDER BY 1")?;
            let chats: Vec<String> = chats.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            chats.into_iter().map(|chat| { let lies = read(db, &chat, &[])?; Ok((chat, lies)) }).collect()
        })
    }

    /// What this number is already.
    pub fn knows_of(&self, id: &str) -> anyhow::Result<Option<Known>> {
        self.change("", &[id], |lies| lies.known.remove(id))
    }

    /// Nobody changes anything here while `f` is at it.
    pub fn alone<T>(&self, f: impl FnOnce() -> T) -> anyhow::Result<T> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::alone(&self.at, f);
        }
        self.within(|_| Ok(f()))
    }

    /// Whoever hears of changes looks again, though nothing has changed.
    pub fn stir(&self) -> anyhow::Result<()> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::stir(&self.at);
        }
        self.within(|db| Ok(db.execute("INSERT INTO stirred VALUES (1, 1) ON CONFLICT DO UPDATE SET times = times + 1", []).map(drop)?))
    }

    /// Calls `tell` now, each time another program has changed what lies here, and now
    /// and then, until that says it is enough. After changes of its own it may come too.
    pub fn each_change(&self, mut tell: impl FnMut() -> bool) -> anyhow::Result<()> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::each_change(tell);
        }
        #[cfg(target_os = "macos")]
        loop {
            self.in_one_step(TransactionBehavior::Deferred, |_| Ok(()))?; // it is there from now on
            let (n, mut enough) = (self.last()?, false);
            crate::watch::each_change_and(&self.numbered(n), |_| {
                enough = !tell();
                !enough && self.last().is_ok_and(|last| last == n)
            })?;
            if enough {
                return Ok(());
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            while tell() {
                std::thread::sleep(Duration::from_secs(1));
            }
            Ok(())
        }
    }

    // --- the reply fields ---

    /// What stands in the reply field now, for a restart.
    pub fn keep(&self, chat: &str, text: String, reply_to: Option<String>) -> anyhow::Result<()> {
        let knows = self.knows(chat);
        self.change(chat, &[], |lies| if knows { lies.put(text, reply_to) })
    }

    /// Whether the window knows what stands in this chat's field.
    pub fn knows(&self, chat: &str) -> bool {
        let mut unseen = held(&self.unseen);
        if let (Unseen::Any, Ok(all)) = (&*unseen, self.all()) {
            *unseen = Unseen::In(all.into_iter().filter(|(_, lies)| !lies.field.text.is_empty()).map(|(chat, _)| chat).collect());
        }
        !unseen.has(chat)
    }

    /// What stood in the fields: chat → `text`, and `reply_to`, the message it
    /// answers as `message` finds it. Without it if that one was deleted. `withheld`
    /// says which of these chats the window gets no text of now: there it has nothing
    /// to write over. If it asks `again` it still knows what it got before, and a text
    /// that it gets only now is `late`: by then it may have another one for that field,
    /// and both count.
    pub fn fields(&self, again: bool, withheld: impl FnOnce(&[&str]) -> anyhow::Result<BTreeSet<String>>, message: impl Fn(&str, &str) -> Option<Value>) -> anyhow::Result<Value> {
        let all = self.all().and_then(|mut all| {
            all.retain(|(_, lies)| !lies.field.text.is_empty());
            let shut = withheld(&all.iter().map(|(chat, _)| chat.as_str()).collect::<Vec<_>>())?;
            Ok((all, shut))
        });
        let mut unseen = held(&self.unseen);
        let (mut all, mut shut) = match all {
            Ok(read) => read,
            Err(e) => {
                if !again {
                    *unseen = Unseen::Any;
                }
                return Err(e);
            }
        };
        all.retain(|(chat, _)| !shut.contains(chat));
        shut.retain(|chat| !again || unseen.has(chat));
        let before = std::mem::replace(&mut *unseen, Unseen::In(shut));
        drop(unseen);
        let one = |(chat, Lies { field: Field { text, reply_to }, .. }): (String, Lies)| {
            let answers = reply_to.and_then(|id| message(&chat, &id));
            let late = before.has(&chat);
            (chat, json!({ "text": text, "reply_to": answers, "late": late }))
        };
        Ok(all.into_iter().map(one).collect::<serde_json::Map<_, _>>().into())
    }

    /// The window will say it to the user.
    pub fn say(&self, what: String) {
        held(&self.says).push_back(what);
    }

    /// Whether there is something the user has to hear.
    pub fn has_trouble(&self) -> bool {
        #[cfg(test)]
        if made_up::is_there() {
            return false;
        }
        let first = |db: &Connection| Ok(db.query_row("SELECT EXISTS (SELECT 1 FROM says)", [], |r| r.get(0))?);
        !held(&self.says).is_empty() || self.in_one_step(TransactionBehavior::Deferred, first).unwrap_or(false)
    }

    /// What the user has to hear, each thing once. For the window: whoever asks says it.
    pub fn trouble(&self) -> Option<String> {
        if !self.has_trouble() {
            return None;
        }
        let first = |db: &Connection| Ok(db.query_row("DELETE FROM says WHERE n = (SELECT min(n) FROM says) RETURNING what", [], |r| r.get(0)).optional()?);
        held(&self.says).pop_front().or_else(|| self.within(first).ok().flatten())
    }
}

/// Makes an empty one if there is none. SQLite would let others read it. One that is there
/// isn't even opened: when a program closes a file, macOS lets go of all that the program
/// has locked in it, also what SQLite has (sqlite.org/howtocorrupt.html, 2.2).
fn makes(at: &Path) -> std::io::Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = held(&ONE); // nobody here has it open before this has closed it
    match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(at) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    }
}

/// That something couldn't be read, and where it is now.
pub fn told(aside: &Path) -> String {
    let name = aside.file_name().unwrap_or_default().to_string_lossy();
    crate::says::because("drafts-lost", format!("as it was, it is in {name}"))
}

fn version(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA user_version", [], |r| r.get(0))
}

fn code(e: &anyhow::Error) -> Option<ErrorCode> {
    e.downcast_ref::<rusqlite::Error>()?.sqlite_error_code()
}

fn is_broken(e: &anyhow::Error) -> bool {
    matches!(code(e), Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt))
}

fn programs(db: &Connection) -> anyhow::Result<Vec<Program>> {
    let mut all = db.prepare_cached("SELECT one FROM programs")?;
    let all = all.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    let mut all: Vec<Program> = all.iter().map(|one| Ok(serde_json::from_str(one)?)).collect::<anyhow::Result<_>>()?;
    all.sort_by_key(|p| p.at);
    Ok(all)
}

/// The program with this key, if it may write in the user's name.
fn may(db: &Connection, key: &str) -> anyhow::Result<Option<Program>> {
    Ok(programs(db)?.into_iter().find(|p| p.key == key && p.may == May::Yes))
}

fn heard(db: &Connection, id: &str) -> anyhow::Result<Option<Heard>> {
    let mut one = db.prepare_cached("SELECT by, chat, sum, v, said, seen, leaves FROM outs WHERE id = ?1 AND by IS NOT NULL")?;
    let one = one.query_row([id], |r| {
        let is = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default();
        Ok(Heard { by: r.get(0)?, chat: r.get(1)?, sum: r.get(2)?, v: r.get(3)?, is, seen: r.get(5)?, leaves: r.get(6)? })
    });
    Ok(one.optional()?)
}

/// The program that handed this in hears that from now on, if it is anything new.
fn says(db: &Connection, id: &str, is: &Value) -> anyhow::Result<()> {
    if heard(db, id)?.is_none_or(|heard| heard.is_new(is)) {
        db.prepare_cached("UPDATE outs SET said = ?2, v = v + 1 WHERE id = ?1")?.execute(params![id, is.to_string()])?;
    }
    Ok(())
}

fn changes<T>(db: &Connection, chat: &str, asked: &[&str], how: impl FnOnce(&mut Lies) -> T) -> anyhow::Result<T> {
    let before = read(db, chat, asked)?;
    let mut lies = before.clone();
    let done = how(&mut lies);
    write(db, chat, &before, &lies)?;
    Ok(done)
}

fn read(db: &Connection, chat: &str, asked: &[&str]) -> anyhow::Result<Lies> {
    let field = db.prepare_cached("SELECT text, reply_to FROM fields WHERE chat = ?1")?;
    let field = { field }.query_row([chat], |r| Ok(Field { text: r.get(0)?, reply_to: r.get(1)? })).optional()?.unwrap_or_default();
    let several = |sql: &str, since: i64| -> anyhow::Result<Vec<Out>> {
        let mut found = db.prepare_cached(sql)?;
        let found = found.query_map(params![chat, since], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        found.iter().map(|one| Ok(serde_json::from_str(one)?)).collect()
    };
    let outs = several("SELECT one FROM outs WHERE chat = ?1 AND place IS NOT NULL AND ?2 = 0 ORDER BY place", 0)?;
    let went = several("SELECT one FROM outs WHERE one IS NOT NULL AND event IS NOT NULL AND over > ?2 AND chat = ?1 ORDER BY over", now() - RECENT.as_millis() as i64)?;
    let (mut known, mut theirs) = (BTreeMap::new(), BTreeMap::new());
    for id in asked {
        theirs.extend(heard(db, id)?.map(|heard| (id.to_string(), heard)));
        let mut st = db.prepare_cached("SELECT place IS NOT NULL, event FROM outs WHERE id = ?1")?;
        let what = |r: &rusqlite::Row| Ok(match (r.get(0)?, r.get(1)?) { (true, _) => Known::Waits, (_, Some(event)) => Known::Went(event), _ => Known::Back });
        if let Some(what) = st.query_row([id], what).optional()? {
            known.insert(id.to_string(), what);
        }
    }
    Ok(Lies { field, outs, went, known, heard: theirs, had: Vec::new() })
}

fn write(db: &Connection, chat: &str, before: &Lies, now_lies: &Lies) -> anyhow::Result<()> {
    if before.field != now_lies.field {
        let Field { text, reply_to } = &now_lies.field;
        match text.is_empty() {
            true => db.execute("DELETE FROM fields WHERE chat = ?1", [chat])?,
            false => db.execute("INSERT INTO fields VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET text = ?2, reply_to = ?3", params![chat, text, reply_to])?,
        };
    }
    let handed_in = |out: &Out| out.by.as_ref().map(|by| (who(by), out.sum.clone())).unzip();
    let is_over = "INSERT INTO outs (id, chat, one, event, over, by, sum, said, leaves) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'null', ?8)
        ON CONFLICT DO UPDATE SET place = NULL, one = ?3, event = ?4, over = ?5, leaves = ?8";
    for out in now_lies.newly(before) {
        let event = out.event.as_ref().map(|(event, _)| event);
        let (by, sum) = handed_in(out);
        db.prepare_cached(is_over)?.execute(params![out.id, chat, serde_json::to_string(out)?, event, now(), by, sum, out.replaces])?;
    }
    for out in now_lies.back(before) {
        let (by, sum) = handed_in(out);
        db.prepare_cached(is_over)?.execute(params![out.id, chat, None::<String>, None::<String>, now(), by, sum, None::<String>])?;
    }
    for (place, out) in now_lies.outs.iter().enumerate() {
        if before.outs.get(place) != Some(out) {
            let (by, sum) = handed_in(out);
            db.prepare_cached("INSERT INTO outs (id, chat, place, one, by, sum, said) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'null')
                ON CONFLICT DO UPDATE SET chat = ?2, place = ?3, one = ?4, event = NULL, over = NULL")?
                .execute(params![out.id, chat, place as i64, serde_json::to_string(out)?, by, sum])?;
        }
    }
    for (id, is) in now_lies.said(before) {
        says(db, &id, &is)?;
    }
    for (id, one) in now_lies.heard.iter().filter(|(id, one)| before.heard.get(*id) != Some(one)) {
        if !before.heard.contains_key(id) {
            db.prepare_cached("INSERT INTO outs (id, chat, over, by, sum, said, seen) VALUES (?1, ?2, ?3, ?4, ?5, 'null', ?6)")?
                .execute(params![id, one.chat, now(), one.by, one.sum, one.seen])?;
        }
        says(db, id, &one.is)?;
        db.execute("UPDATE outs SET leaves = ?2 WHERE id = ?1", params![id, one.leaves])?;
    }
    if before != now_lies {
        db.prepare_cached("UPDATE outs SET one = NULL WHERE one IS NOT NULL AND over < ?1")?.execute([now() - RECENT.as_millis() as i64])?;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Until this is let go, nobody can read what lies there, or write: something else
    /// stands in its place.
    pub struct Shut(PathBuf);

    impl Shut {
        pub fn new(at: &Path) -> Shut {
            std::fs::rename(at, at.with_extension("away")).unwrap();
            while std::fs::create_dir(at).is_err() {
                let _ = std::fs::remove_file(at); // somebody was quicker, and made a new one
            }
            Shut(at.into())
        }
    }

    impl Drop for Shut {
        fn drop(&mut self) {
            std::fs::remove_dir(&self.0).unwrap();
            std::fs::rename(self.0.with_extension("away"), &self.0).unwrap();
        }
    }

    const ADA: &str = "!ada:x";
    const BEN: &str = "!ben:x";

    /// No text is withheld.
    fn none(_: &[&str]) -> anyhow::Result<BTreeSet<String>> {
        Ok(BTreeSet::new())
    }

    fn shelf() -> (tempfile::TempDir, Shelf) {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::with_patience(dir.path().join("outbox.sqlite"), Duration::from_millis(20));
        (dir, shelf)
    }

    fn out(id: &str) -> Out {
        Out { id: id.into(), text: format!("Hi {id}"), ..Default::default() }
    }

    fn breaks(at: &Path) {
        std::fs::write(at, "This is no database, and it is longer than the header of one would be: a hundred bytes or more.").unwrap();
    }

    /// Each chat as "its field | the numbers that wait".
    fn there(shelf: &Shelf) -> Vec<String> {
        let ids = |lies: &Lies| lies.outs.iter().map(|o| o.id.clone()).collect::<Vec<_>>().join(" ");
        shelf.all().unwrap().iter().map(|(chat, lies)| format!("{chat} {} | {}", lies.field.text, ids(lies))).collect()
    }

    #[test]
    fn what_was_written_stays_until_it_is_sent_or_emptied() {
        let (dir, shelf) = shelf();
        let keep = |chat: &str, text: &str| shelf.keep(chat, text.into(), Some("$q".into())).unwrap();
        keep(ADA, " \n");
        assert!(there(&shelf).is_empty(), "a text without words is none");
        keep(ADA, "Hi Ada,\nsee you ");
        keep(BEN, "Hi Ben");
        // Another program, or the next start.
        let other = Shelf::new(dir.path().join("outbox.sqlite"));
        assert_eq!(there(&other), ["!ada:x Hi Ada,\nsee you  | ", "!ben:x Hi Ben | "]);
        assert_eq!(other.fields(false, none, |chat, id| Some(json!([chat, id]))).unwrap()[BEN], json!({ "text": "Hi Ben", "reply_to": [BEN, "$q"], "late": false }));
        for file in std::fs::read_dir(&dir).unwrap().flatten() {
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600, "only the user can read {:?}", file.path());
        }
        keep(BEN, "");
        assert_eq!(there(&other), ["!ada:x Hi Ada,\nsee you  | "]);
    }

    #[test]
    fn messages_keep_their_order_and_a_number_that_is_over_stays_known() {
        let (_dir, shelf) = shelf();
        let put = |ids: &[&str]| shelf.change(ADA, &[], |lies| lies.outs = ids.iter().map(|id| out(id)).collect()).unwrap();
        put(&["1", "2", "3"]);
        put(&["2", "4", "1"]);
        assert_eq!(there(&shelf), ["!ada:x  | 2 4 1"]);
        // "4" goes.
        shelf.change(ADA, &[], |lies| {
            let mut went = lies.outs.remove(1);
            went.event = Some(("$4".into(), crate::moment::Moment::now()));
            lies.went.push(went);
        }).unwrap();
        let (known, went) = shelf.change(BEN, &["1", "3", "4", "5"], |lies| (lies.known.clone(), lies.went.len())).unwrap();
        assert_eq!((known, went), ([("1".to_string(), Known::Waits), ("3".into(), Known::Back), ("4".into(), Known::Went("$4".into()))].into(), 0));
        let went = shelf.change(ADA, &[], |lies| lies.went.clone()).unwrap();
        assert_eq!((went.len(), went[0].text.as_str()), (1, "Hi 4"));
        // A minute later only its number is left. Whoever has the number again, waits again.
        shelf.within(|db| Ok(db.execute("UPDATE outs SET over = over - 60001 WHERE over IS NOT NULL", [])?)).unwrap();
        put(&["2", "1", "3"]);
        assert_eq!((shelf.knows_of("3").unwrap(), shelf.knows_of("4").unwrap()), (Some(Known::Waits), Some(Known::Went("$4".into()))));
        assert!(shelf.change(ADA, &[], |lies| lies.went.is_empty()).unwrap());
        let whole: i64 = shelf.within(|db| Ok(db.query_row("SELECT count(one) FROM outs WHERE over IS NOT NULL", [], |r| r.get(0))?)).unwrap();
        assert_eq!(whole, 0, "no text is left of what is over");
    }

    /// The window said that the text isn't lost: it stays until the next start.
    #[test]
    fn a_text_the_window_never_saw_stays() {
        let (dir, shelf) = shelf();
        let keep = |chat: &str, text: &str| shelf.keep(chat, text.into(), None);
        keep(ADA, "From yesterday").unwrap();
        let shut = Shut::new(&dir.path().join("outbox.sqlite"));
        assert!(shelf.fields(false, none, |_, _| None).is_err() && keep(ADA, "Hi").is_err());
        drop(shut);
        // It can be read again, but the window has another text in that field.
        keep(ADA, "Hi").unwrap();
        keep(ADA, "").unwrap();
        keep(BEN, "New").unwrap();
        keep(BEN, "Newer").unwrap();
        assert_eq!(there(&shelf), ["!ada:x From yesterday | ", "!ben:x Newer | "]);
        assert!(!shelf.knows(ADA) && shelf.knows(BEN));
        // At the next start the window has it, and it is a draft like any other.
        assert_eq!(shelf.fields(false, none, |_, _| None).unwrap()[ADA]["text"], "From yesterday");
        keep(ADA, "").unwrap();
        assert_eq!(there(&shelf), ["!ben:x Newer | "]);
    }

    /// The same for a text that the window doesn't get for now: that of a locked chat.
    #[test]
    fn a_text_that_is_withheld_stays() {
        let (_dir, shelf) = shelf();
        let keep = |chat: &str, text: &str| shelf.keep(chat, text.into(), None).unwrap();
        keep(ADA, "From yesterday");
        keep(BEN, "Hi Ben");
        let ada = |_: &[&str]| Ok([ADA.to_string()].into());
        let fields = shelf.fields(false, ada, |_, _| None).unwrap();
        assert_eq!(fields, json!({ BEN: { "text": "Hi Ben", "reply_to": null, "late": false } }));
        // Whatever the window takes for the text of that chat: what it writes down for it, or sends.
        keep(ADA, "and what I said");
        keep(ADA, "");
        keep(BEN, "Hi Ben, hi");
        assert!(!shelf.knows(ADA) && shelf.knows(BEN) && shelf.knows("!new:x"));
        assert_eq!(there(&shelf), ["!ada:x From yesterday | ", "!ben:x Hi Ben, hi | "]);
        // It asks again, and still doesn't get it.
        let busy = |_: &[&str]| anyhow::bail!("the index is busy");
        assert!(shelf.fields(true, busy, |_, _| None).is_err() && !shelf.knows(ADA) && shelf.knows(BEN));
        assert!(shelf.fields(true, ada, |_, _| None).is_ok() && !shelf.knows(ADA));
        // The folder is open, and the window gets it, and hears that it is new there.
        assert_eq!(shelf.fields(true, none, |_, _| None).unwrap()[ADA], json!({ "text": "From yesterday", "reply_to": null, "late": true }));
        keep(ADA, "From yesterday and what I said");
        assert_eq!(there(&shelf), ["!ada:x From yesterday and what I said | ", "!ben:x Hi Ben, hi | "]);
        // The folder is shut again. It still knows that text, and what it says about it counts.
        assert!(shelf.fields(true, ada, |_, _| None).is_ok());
        keep(ADA, "From yesterday, what I said and more");
        assert_eq!(shelf.fields(true, none, |_, _| None).unwrap()[ADA], json!({ "text": "From yesterday, what I said and more", "reply_to": null, "late": false }));
        // A window that is loaded anew knows nothing. If nobody can say which chats are
        // locked, it knows none of them.
        assert!(shelf.fields(false, ada, |_, _| None).is_ok() && !shelf.knows(ADA));
        assert!(shelf.fields(false, busy, |_, _| None).is_err() && !shelf.knows(ADA) && !shelf.knows(BEN));
    }

    #[test]
    fn what_is_broken_is_put_aside_and_what_is_newer_is_left_alone() {
        let (dir, shelf) = shelf();
        let at = dir.path().join("outbox.sqlite");
        breaks(&at);
        // The program that always runs finds it first.
        let service = Shelf::new(at.clone());
        assert!(there(&service).is_empty());
        shelf.keep(ADA, "Hi".into(), None).unwrap();
        assert!(shelf.has_trouble() && shelf.trouble().unwrap().contains(" outbox.sqlite"), "the window says so all the same");
        assert!(!shelf.has_trouble() && shelf.trouble().is_none() && service.trouble().is_none(), "once");
        assert!(std::fs::read_to_string(&at).unwrap().starts_with("This is no"), "it stays as it was");
        assert_eq!((there(&shelf), there(&service)), (vec!["!ada:x Hi | ".to_string()], vec!["!ada:x Hi | ".to_string()]));
        // What is written down while somebody finds it broken says no, and is in neither.
        let good = Shelf::new(dir.path().join("good.sqlite"));
        let late = good.change(ADA, &[], |lies| {
            std::fs::File::create(dir.path().join("good-2.sqlite")).unwrap();
            lies.outs.push(out("1"));
        });
        assert!(late.is_err() && there(&good).is_empty());
        good.change(ADA, &[], |lies| lies.outs.push(out("1"))).unwrap();
        assert_eq!(there(&good), ["!ada:x  | 1"]);
        // A copy that somebody has made by hand is none of them, whatever its name.
        std::fs::copy(&at, dir.path().join("outbox-20261231.sqlite")).unwrap();
        assert_eq!(there(&Shelf::new(at.clone())), ["!ada:x Hi | "]);
        // The next one breaks too, while it is open.
        let next = dir.path().join("outbox-2.sqlite");
        for more in ["-wal", "-shm"] {
            std::fs::remove_file(dir.path().join(format!("outbox-2.sqlite{more}"))).unwrap();
        }
        breaks(&next);
        let anew = Shelf::new(at.clone());
        anew.keep(BEN, "Hey".into(), None).unwrap();
        assert_eq!(there(&service), ["!ben:x Hey | "], "whoever had it open sees the new one");
        assert!(shelf.trouble().unwrap().contains(" outbox-2.sqlite"));
        // All of Corvy was deleted meanwhile.
        for file in std::fs::read_dir(&dir).unwrap().flatten() {
            std::fs::remove_file(file.path()).unwrap();
        }
        shelf.keep(ADA, "Hi".into(), None).unwrap();
        assert_eq!((there(&Shelf::new(at.clone())), at.exists()), (vec!["!ada:x Hi | ".to_string()], true));
        // A newer Corvy was here, and this one is an older one that came back.
        Connection::open(&at).unwrap().pragma_update(None, "user_version", VERSION + 1).unwrap();
        assert!(shelf.keep(ADA, "Ho".into(), None).unwrap_err().to_string().contains("newer Corvy"));
        assert!(Shelf::new(at.clone()).all().is_err());
        Connection::open(&at).unwrap().pragma_update(None, "user_version", VERSION).unwrap();
        assert_eq!(there(&shelf), ["!ada:x Hi | "]);
    }

    /// Several programs find it broken in the same moment: one new one takes its place, and
    /// what is written into that is there.
    #[test]
    fn what_is_good_is_never_put_aside_with_it() {
        for _ in 0..30 {
            let dir = tempfile::tempdir().unwrap();
            let at = dir.path().join("outbox.sqlite");
            breaks(&at);
            let writes = |who: usize| {
                let shelf = Shelf::new(at.clone());
                (0..5).map(|n| format!("{who}-{n}")).filter(|id| shelf.change(ADA, &[], |lies| lies.outs.push(out(id))).is_ok()).collect::<Vec<_>>()
            };
            let written: Vec<String> = std::thread::scope(|all| {
                let all: Vec<_> = (0..5).map(|who| all.spawn(move || writes(who))).collect();
                all.into_iter().flat_map(|one| one.join().unwrap()).collect()
            });
            let there = Shelf::new(at.clone()).all().unwrap().remove(0).1.outs;
            let lost: Vec<&String> = written.iter().filter(|id| there.iter().all(|o| o.id != **id)).collect();
            assert!(lost.is_empty() && !written.is_empty(), "{lost:?} were written down");
            let mut files: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|file| file.file_name().into_string().unwrap()).filter(|name| name.ends_with(".sqlite")).collect();
            files.sort();
            assert_eq!(files, ["outbox-2.sqlite", "outbox.sqlite"]);
        }
    }

    /// Whoever hears of changes hears of those in the new one, too.
    #[test]
    fn others_hear_of_it_also_after_it_broke() {
        let (dir, shelf) = shelf();
        let (tx, heard) = std::sync::mpsc::channel();
        let other = Shelf::new(dir.path().join("outbox.sqlite"));
        std::thread::spawn(move || other.each_change(|| tx.send(other.all().map_or(9, |all| all.len())).is_ok()));
        assert_eq!(heard.recv_timeout(Duration::from_secs(20)).unwrap(), 0);
        std::fs::File::create(dir.path().join("outbox-2.sqlite")).unwrap(); // somebody found it broken
        shelf.keep(ADA, "Hi".into(), None).unwrap();
        while heard.recv_timeout(Duration::from_secs(20)).unwrap() != 1 {}
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}
        let start = Instant::now();
        shelf.keep(BEN, "Hey".into(), None).unwrap();
        while heard.recv_timeout(Duration::from_secs(20)).unwrap() != 2 {}
        assert!(start.elapsed() < Duration::from_secs(2), "at once: {:?}", start.elapsed());
    }

    /// What another program hands in is heard at once, and also a mere knock.
    #[test]
    fn others_hear_of_it() {
        let (dir, shelf) = shelf();
        let (tx, heard) = std::sync::mpsc::channel();
        let other = Shelf::new(dir.path().join("outbox.sqlite"));
        std::thread::spawn(move || other.each_change(|| tx.send(other.all().unwrap().len()).is_ok()));
        let next = || heard.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(next(), 0);
        shelf.keep(ADA, "Hi".into(), None).unwrap();
        while next() != 1 {}
        std::thread::sleep(Duration::from_millis(300));
        while heard.try_recv().is_ok() {}
        shelf.stir().unwrap();
        assert_eq!(next(), 1);
    }

    /// Whether another program could have the whole file for itself.
    fn is_free(at: &Path) -> bool {
        let at = std::ffi::CString::new(at.as_os_str().as_encoded_bytes()).unwrap();
        // SQLite's locks are there, and this is how it asks for them.
        let mut all = libc::flock { l_start: 0x4000_0000, l_len: 512, l_pid: 0, l_type: libc::F_WRLCK as _, l_whence: libc::SEEK_SET as _ };
        let mut said = 0;
        // SAFETY: the other program only opens the file, asks, and ends. Nothing of it allocates.
        unsafe {
            match libc::fork() {
                0 => {
                    let asked = libc::fcntl(libc::open(at.as_ptr(), libc::O_RDWR), libc::F_GETLK, &mut all);
                    libc::_exit(if asked != 0 { 2 } else { (all.l_type != libc::F_UNLCK) as i32 });
                }
                other => assert_eq!(libc::waitpid(other, &mut said, 0), other),
            }
        }
        assert!(libc::WIFEXITED(said) && libc::WEXITSTATUS(said) < 2, "it couldn't ask");
        libc::WEXITSTATUS(said) == 0
    }

    #[test]
    fn what_one_holds_it_keeps_when_the_same_program_opens_it_again() {
        let (dir, shelf) = shelf();
        let at = dir.path().join("outbox.sqlite");
        assert!(shelf.all().unwrap().is_empty() && !is_free(&at));
        let other = Shelf::new(at.clone());
        assert!(other.all().unwrap().is_empty() && !is_free(&at));
        drop(other);
        assert!(!is_free(&at));
        drop(shelf);
        assert!(is_free(&at));
        // And if somebody finds the one before broken, late.
        std::fs::File::create(dir.path().join("outbox-2.sqlite")).unwrap();
        let (shelf, next) = (Shelf::new(at), dir.path().join("outbox-2.sqlite"));
        assert!(shelf.all().unwrap().is_empty() && !is_free(&next));
        shelf.breaks(1).unwrap();
        assert!(!is_free(&next));
    }

    /// Several programs hand over messages at the same time: each is there, once.
    #[test]
    fn two_may_make_it_at_the_same_moment() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let shelf = |_| Shelf::new(dir.path().join("outbox.sqlite"));
            std::thread::scope(|all| (0..6).map(shelf).for_each(|shelf| { all.spawn(move || shelf.all().unwrap()); }));
        }
    }

    /// Each change of what a program hears has the next number, whoever changed it, and one
    /// that changes nothing has none.
    #[test]
    fn a_program_hears_each_change_until_it_has_seen_it() {
        let (_dir, shelf) = shelf();
        let phone = Program { key: "k".into(), name: "Phone".into(), may: May::Yes, asked: 0, at: 1 };
        shelf.programs(|all| all.push(phone)).unwrap();
        let hears = || shelf.news("k").unwrap().unwrap().into_iter().map(|(id, heard)| format!("{id} {} {}", heard.v, heard.is["state"].as_str().unwrap())).collect::<Vec<_>>();
        let of = |id: &str, v: i64| BTreeMap::from([(id.to_string(), v)]);
        shelf.change(ADA, &[], |lies| lies.outs = vec![out("the users"), Out { by: Some("Phone".into()), ..out("1") }, Out { by: Some("PHONE".into()), ..out("2") }, Out { by: Some("Watch".into()), ..out("3") }]).unwrap();
        assert_eq!(hears(), ["1 1 waits", "2 1 waits"]);
        shelf.change(ADA, &[], |lies| lies.outs[1].goes = true).unwrap();
        shelf.seen("k", &of("1", 1)).unwrap().unwrap();
        assert_eq!(hears(), ["2 1 waits"], "that it is out in this moment is no news");
        shelf.change(ADA, &[], |lies| (lies.outs[1].failed, lies.outs[1].goes) = (Some("No.".into()), false)).unwrap();
        shelf.change(ADA, &[], |lies| drop(lies.outs.remove(2))).unwrap();
        assert_eq!(hears(), ["2 2 gone", "1 2 failed"]);
        shelf.change(ADA, &[], |lies| {
            let sent = lies.outs.remove(1);
            lies.went.push(Out { event: Some(("$1".into(), crate::moment::Moment::now())), failed: None, ..sent });
        }).unwrap();
        shelf.seen("k", &of("2", 9)).unwrap().unwrap();
        shelf.seen("k", &of("3", 9)).unwrap().unwrap();
        assert_eq!(hears(), ["1 3 sent"]);
        assert_eq!(shelf.heard("3").unwrap().unwrap().seen, 0, "that is another program's");

        // The network refuses it after all: once, and not what was never sent.
        assert_eq!(shelf.sent_for_others().unwrap(), [("1".to_string(), "$1".to_string())]);
        let no = json!({ "state": "failed", "code": "refused", "event_id": "$1" });
        for id in ["1", "1", "2", "the users"] {
            shelf.refused(id, &no).unwrap();
        }
        assert_eq!((hears(), shelf.sent_for_others().unwrap()), (vec!["1 4 failed".to_string()], vec![]));
        // It was sent once, but that isn't what counts now, also if a program says so again.
        let sent = shelf.change(ADA, &["1"], |lies| lies.went.clone()).unwrap();
        shelf.within(|db| Ok(db.execute("UPDATE outs SET over = 0 WHERE id = '1'", [])?)).unwrap();
        shelf.change(ADA, &[], |lies| lies.went = sent).unwrap();
        assert_eq!(hears(), ["1 4 failed"]);
        assert_eq!(shelf.leaving().unwrap(), []);
        shelf.change_for("k", ADA, "1", |lies, _| lies.heard.get_mut("1").unwrap().leaves = Some("$1".into())).unwrap();
        assert_eq!(shelf.leaving().unwrap(), [Leaves { chat: ADA.into(), id: "1".into(), event: "$1".into(), anew: false }]);
        shelf.has_left("1").unwrap();
        assert_eq!(shelf.leaving().unwrap(), []);
        shelf.programs(|all| all[0].may = May::Ended).unwrap();
        assert!(shelf.news("k").unwrap().is_none() && shelf.seen("k", &of("1", 4)).unwrap().is_none());
    }

    /// What was sent anew takes the old one out of the chat, and that is written down in the
    /// same step: Corvy may end right after it. Not what was taken back.
    #[test]
    fn what_was_sent_anew_makes_the_old_one_leave() {
        let (dir, shelf) = shelf();
        let anew = |id: &str| Out { replaces: Some(format!("$old {id}")), ..out(id) };
        shelf.change(ADA, &[], |lies| lies.outs = vec![anew("1"), anew("2"), out("3")]).unwrap();
        assert_eq!(shelf.leaving().unwrap(), []);
        shelf.change(ADA, &[], |lies| lies.outs.retain(|o| o.id != "2")).unwrap();
        shelf.change(ADA, &[], |lies| for o in lies.outs.drain(..) {
            lies.went.push(Out { event: Some((format!("${}", o.id), crate::moment::Moment::now())), ..o });
        }).unwrap();
        let shelf = Shelf::new(dir.path().join("outbox.sqlite"));
        assert_eq!(shelf.leaving().unwrap(), [Leaves { chat: ADA.into(), id: "1".into(), event: "$old 1".into(), anew: true }]);
        shelf.has_left("1").unwrap();
        // It stands there for a while as what went a moment ago, and the old one doesn't come back.
        shelf.change(ADA, &[], |lies| lies.put("Hi".into(), None)).unwrap();
        assert_eq!(shelf.leaving().unwrap(), []);
    }

    #[test]
    fn many_at_once_lose_nothing() {
        let (dir, _) = shelf();
        std::thread::scope(|all| for who in 0..4 {
            let at = dir.path().join("outbox.sqlite");
            all.spawn(move || {
                let shelf = Shelf::new(at);
                (0..50).for_each(|n| shelf.change(ADA, &[], |lies| lies.outs.push(out(&format!("{who}-{n}")))).unwrap());
            });
        });
        let all = Shelf::new(dir.path().join("outbox.sqlite")).all().unwrap().remove(0).1.outs;
        assert_eq!(all.iter().map(|o| &o.id).collect::<BTreeSet<_>>().len(), 200);
        for who in 0..4 {
            let mine: Vec<usize> = all.iter().filter_map(|o| o.id.strip_prefix(&format!("{who}-"))?.parse().ok()).collect();
            assert!(mine.is_sorted() && mine.len() == 50);
        }
    }
}
