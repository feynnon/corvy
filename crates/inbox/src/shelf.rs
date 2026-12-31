//! What was written and the network doesn't have yet, by chat, so that an update, a
//! crash or a logout doesn't take it: what stands in the reply field, and the
//! messages on their way (outbox.rs). It lies in `outbox.sqlite` in the data folder,
//! and only the user can read it. Several of Corvy's programs may be at it at the same
//! time, so each change is one step that begins with what lies there now.
//!
//! What is over, sent or taken back, leaves its number there for good, and nothing
//! else: so no number ever goes twice.

use crate::outbox::Out;
use rusqlite::{params, Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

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
}

pub struct Shelf {
    at: PathBuf,
    /// How long it waits for another program that is at it.
    patience: Duration,
    /// With which file it is.
    db: Mutex<Option<(Connection, u64)>>,
    /// The window couldn't get what stood in the fields when it started; and the chats
    /// that have such a text, once that can be read. The window doesn't know of it,
    /// so nothing it says takes its place: it is there at the next start.
    unseen: Mutex<Option<Option<BTreeSet<String>>>>,
    /// What the user has to hear, until the window has said so.
    says: Mutex<VecDeque<String>>,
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
    over INTEGER                     -- since when, in ms
  ) WITHOUT ROWID;
  CREATE INDEX IF NOT EXISTS outs_waiting ON outs (chat, place) WHERE place IS NOT NULL;
  CREATE INDEX IF NOT EXISTS outs_went ON outs (over) WHERE one IS NOT NULL AND over IS NOT NULL;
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
        Shelf { at, patience, db: Mutex::new(None), unseen: Mutex::new(None), says: Mutex::default() }
    }

    pub fn path() -> PathBuf {
        crate::config::data_dir().join("outbox.sqlite")
    }

    fn open(&self) -> anyhow::Result<(Connection, u64)> {
        // SQLite would let others read it.
        std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&self.at)?;
        let mut db = Connection::open(&self.at)?;
        db.busy_timeout(self.patience)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        // So that the power may go at any time: the file itself changes only once the
        // disk has all of what stands beside it.
        db.pragma_update(None, "checkpoint_fullfsync", true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if version(&tx)? == 0 {
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", VERSION)?;
        }
        tx.commit()?;
        Ok((db, self.which()?))
    }

    fn which(&self) -> std::io::Result<u64> {
        Ok(std::fs::metadata(&self.at)?.ino())
    }

    /// `f` gets what lies there now, and nobody else changes it meanwhile.
    fn within<T>(&self, f: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
        self.in_one_step(TransactionBehavior::Immediate, f)
    }

    fn in_one_step<T>(&self, how: TransactionBehavior, f: impl FnOnce(&Connection) -> anyhow::Result<T>) -> anyhow::Result<T> {
        let mut slot = held(&self.db);
        // Another program may have put it aside, or all of Corvy was deleted.
        slot.take_if(|(_, which)| self.which().ok() != Some(*which));
        if slot.is_none() {
            *slot = Some(self.open().or_else(|e| if is_broken(&e) { self.puts_aside()?; self.open() } else { Err(e) })?);
        }
        let done = (|| {
            let tx = slot.as_mut().expect("it is open").0.transaction_with_behavior(how)?;
            anyhow::ensure!(version(&tx)? <= VERSION, "a newer Corvy has written it");
            let done = f(&tx)?;
            tx.commit()?;
            Ok(done)
        })();
        if let Err(e) = &done {
            *slot = None; // the next one looks again what there is
            if is_broken(e) {
                self.puts_aside()?;
            }
        }
        done
    }

    /// Nothing in it can be read, ever: it is kept as it was, beside a new one.
    fn puts_aside(&self) -> anyhow::Result<()> {
        let name = |n: usize| self.at.with_file_name(if n == 1 { "outbox-broken.sqlite".into() } else { format!("outbox-broken-{n}.sqlite") });
        let to = (1..).map(name).find(|to| !to.exists()).expect("there is always a next number");
        std::fs::rename(&self.at, &to)?;
        for more in ["-wal", "-shm"] {
            let with = |at: &Path| { let mut name = at.as_os_str().to_owned(); name.push(more); PathBuf::from(name) };
            let _ = std::fs::rename(with(&self.at), with(&to));
        }
        self.say(told(&to));
        Ok(())
    }

    /// Changes what lies there of a chat, in one step or not at all. `asked`: numbers
    /// of which it should say what they are already (`known`). If it fails before
    /// anything could be read, `how` isn't called.
    pub fn change<T>(&self, chat: &str, asked: &[&str], how: impl FnOnce(&mut Lies) -> T) -> anyhow::Result<T> {
        #[cfg(test)]
        if made_up::is_there() {
            return made_up::change(&self.at, chat, asked, how);
        }
        self.within(|db| {
            let before = read(db, chat, asked)?;
            let mut lies = before.clone();
            let done = how(&mut lies);
            write(db, chat, &before, &lies)?;
            Ok(done)
        })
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
        self.in_one_step(TransactionBehavior::Deferred, |_| Ok(()))?; // it is there from now on
        #[cfg(target_os = "macos")]
        return crate::watch::each_change_and(&self.at, |_| tell());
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
        let Some(chats) = unseen.as_mut() else { return true };
        if chats.is_none() {
            *chats = self.all().ok().map(|all| all.into_iter().filter(|(_, lies)| !lies.field.text.is_empty()).map(|(chat, _)| chat).collect());
        }
        chats.as_ref().is_some_and(|chats| !chats.contains(chat))
    }

    /// What stood in the fields: chat → `text`, and `reply_to`, the message it
    /// answers as `message` finds it. Without it if that one was deleted.
    pub fn fields(&self, message: impl Fn(&str, &str) -> Option<Value>) -> anyhow::Result<Value> {
        let all = self.all();
        *held(&self.unseen) = if all.is_ok() { None } else { Some(None) };
        let one = |(chat, Field { text, reply_to }): (String, Field)| {
            let answers = reply_to.and_then(|id| message(&chat, &id));
            (chat, json!({ "text": text, "reply_to": answers }))
        };
        let fields = all?.into_iter().map(|(chat, lies)| (chat, lies.field)).filter(|(_, field)| !field.text.is_empty());
        Ok(fields.map(one).collect::<serde_json::Map<_, _>>().into())
    }

    /// The window will say it to the user.
    pub fn say(&self, what: String) {
        held(&self.says).push_back(what);
    }

    /// What the user has to hear, each thing once.
    pub fn trouble(&self) -> Option<String> {
        held(&self.says).pop_front()
    }
}

/// That something couldn't be read, and where it is now.
pub fn told(aside: &Path) -> String {
    let name = aside.file_name().unwrap_or_default().to_string_lossy();
    format!("Corvy couldn’t read all of what you had written and not sent. As it was, it is in the file “{name}” in Corvy’s data folder.")
}

fn version(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA user_version", [], |r| r.get(0))
}

fn is_broken(e: &anyhow::Error) -> bool {
    e.downcast_ref::<rusqlite::Error>().and_then(|e| e.sqlite_error_code()).is_some_and(|code| matches!(code, ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt))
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
    let mut known = BTreeMap::new();
    for id in asked {
        let mut st = db.prepare_cached("SELECT place IS NOT NULL, event FROM outs WHERE id = ?1")?;
        let what = |r: &rusqlite::Row| Ok(match (r.get(0)?, r.get(1)?) { (true, _) => Known::Waits, (_, Some(event)) => Known::Went(event), _ => Known::Back });
        if let Some(what) = st.query_row([id], what).optional()? {
            known.insert(id.to_string(), what);
        }
    }
    Ok(Lies { field, outs, went, known })
}

fn write(db: &Connection, chat: &str, before: &Lies, now_lies: &Lies) -> anyhow::Result<()> {
    if before.field != now_lies.field {
        let Field { text, reply_to } = &now_lies.field;
        match text.is_empty() {
            true => db.execute("DELETE FROM fields WHERE chat = ?1", [chat])?,
            false => db.execute("INSERT INTO fields VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET text = ?2, reply_to = ?3", params![chat, text, reply_to])?,
        };
    }
    let is_over = "INSERT INTO outs (id, chat, one, event, over) VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT DO UPDATE SET place = NULL, one = ?3, event = ?4, over = ?5";
    for out in now_lies.went.iter().filter(|out| before.went.iter().all(|went| went.id != out.id)) {
        let event = out.event.as_ref().map(|(event, _)| event);
        db.prepare_cached(is_over)?.execute(params![out.id, chat, serde_json::to_string(out)?, event, now()])?;
    }
    for out in before.outs.iter().filter(|out| now_lies.outs.iter().chain(&now_lies.went).all(|o| o.id != out.id)) {
        db.prepare_cached(is_over)?.execute(params![out.id, chat, None::<String>, None::<String>, now()])?;
    }
    for (place, out) in now_lies.outs.iter().enumerate() {
        if before.outs.get(place) != Some(out) {
            db.prepare_cached("INSERT INTO outs (id, chat, place, one) VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT DO UPDATE SET chat = ?2, place = ?3, one = ?4, event = NULL, over = NULL")?
                .execute(params![out.id, chat, place as i64, serde_json::to_string(out)?])?;
        }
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

    fn shelf() -> (tempfile::TempDir, Shelf) {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::with_patience(dir.path().join("outbox.sqlite"), Duration::from_millis(20));
        (dir, shelf)
    }

    fn out(id: &str) -> Out {
        Out { id: id.into(), text: format!("Hi {id}"), ..Default::default() }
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
        assert_eq!(other.fields(|chat, id| Some(json!([chat, id]))).unwrap()[BEN], json!({ "text": "Hi Ben", "reply_to": [BEN, "$q"] }));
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
        assert!(shelf.fields(|_, _| None).is_err() && keep(ADA, "Hi").is_err());
        drop(shut);
        // It can be read again, but the window has another text in that field.
        keep(ADA, "Hi").unwrap();
        keep(ADA, "").unwrap();
        keep(BEN, "New").unwrap();
        keep(BEN, "Newer").unwrap();
        assert_eq!(there(&shelf), ["!ada:x From yesterday | ", "!ben:x Newer | "]);
        assert!(!shelf.knows(ADA) && shelf.knows(BEN));
        // At the next start the window has it, and it is a draft like any other.
        assert_eq!(shelf.fields(|_, _| None).unwrap()[ADA]["text"], "From yesterday");
        keep(ADA, "").unwrap();
        assert_eq!(there(&shelf), ["!ben:x Newer | "]);
    }

    #[test]
    fn what_is_broken_is_put_aside_and_what_is_newer_is_left_alone() {
        let (dir, shelf) = shelf();
        let at = dir.path().join("outbox.sqlite");
        std::fs::write(&at, "This is no database, and it is longer than the header of one would be: a hundred bytes or more.").unwrap();
        shelf.keep(ADA, "Hi".into(), None).unwrap();
        assert!(shelf.trouble().unwrap().contains("“outbox-broken.sqlite”") && shelf.trouble().is_none());
        assert!(std::fs::read_to_string(dir.path().join("outbox-broken.sqlite")).unwrap().starts_with("This is no"));
        assert_eq!(there(&shelf), ["!ada:x Hi | "]);
        // It was fine when it was opened, and somebody else put it aside meanwhile.
        std::fs::rename(&at, dir.path().join("elsewhere")).unwrap();
        shelf.keep(BEN, "Hey".into(), None).unwrap();
        assert_eq!(there(&Shelf::new(at.clone())), ["!ben:x Hey | "]);
        shelf.keep(BEN, "".into(), None).unwrap();
        shelf.keep(ADA, "Hi".into(), None).unwrap();
        // A newer Corvy was here, and this one is an older one that came back.
        Connection::open(&at).unwrap().pragma_update(None, "user_version", VERSION + 1).unwrap();
        assert!(shelf.keep(ADA, "Ho".into(), None).unwrap_err().to_string().contains("newer Corvy"));
        assert!(Shelf::new(at.clone()).all().is_err());
        Connection::open(&at).unwrap().pragma_update(None, "user_version", VERSION).unwrap();
        assert_eq!(there(&shelf), ["!ada:x Hi | "]);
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

    /// Several programs hand over messages at the same time: each is there, once.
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
