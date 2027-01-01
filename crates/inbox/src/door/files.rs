//! Files that another program hands in. The door makes one ready as the window does with
//! its own, and gives it to Corvy's server right away. So what lies on the shelf then is a
//! message like any other: whoever sends needs no file for it, and the program that handed
//! it in can delete its own. Or it names a message, and that one's file goes on into another
//! chat, as the window passes it on (passing.rs). It may take a while, for a video above
//! all: what comes for the same chat meanwhile waits behind it (`Talk`), and nothing else does.
//!
//! A file holds its place if something is in the way only for now: the server, the disk, the
//! index (`why_not`). What stands behind it would overtake it otherwise.

use super::{later, no, not_given, Event, No, NO_MESSAGE};
use crate::config::{index_path, Owner};
use crate::files::{copies, glance, Packing, Preparing, Ready, Stops, Taken, Unread};
use crate::matrix::{passes, reason, refusal, Client};
use crate::outbox::{File, Out};
use crate::passing::Passing;
use crate::programs::checksum;
use crate::query::A_CHAT_SQL;
use crate::store::Store;
use crate::voice::Way;
use anyhow::Context;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::DirBuilderExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// If the server doesn't say how much it takes: as much as Corvy sets up.
const SERVER: u64 = 200 << 20;

/// One that was asked for: the line, and what the message is without its file.
pub(super) struct Job {
    /// Of `Busy`.
    pub n: u64,
    pub line: Value,
    pub chat: String,
    pub out: Out,
    /// Its number is known already: then it is only said what is in it.
    pub known: bool,
    /// Set when it is of no use any more.
    pub stop: Arc<AtomicBool>,
}

/// So many chats get theirs ready at the same time: a long video in one doesn't hold up a
/// photo in another, and ten of them don't take the whole Mac.
const AT_ONCE: usize = 3;

/// Makes them ready. Of one chat there is never more than one here (`Talk::busy`), but for
/// those that were stopped. What became of each comes back as an event.
pub(super) struct Workers {
    jobs: Sender<Job>,
    /// Hears when the last of them has ended.
    over: Receiver<()>,
}

impl Workers {
    pub(super) fn new(tell: &Sender<Event>) -> Workers {
        let (jobs, asked) = channel::<Job>();
        let (works, over) = channel::<()>();
        let asked = Arc::new(Mutex::new(asked));
        for _ in 0..AT_ONCE {
            let (tell, asked, works) = (tell.clone(), asked.clone(), works.clone());
            std::thread::spawn(move || {
                let _works = works;
                loop {
                    let next = asked.lock().unwrap_or_else(|broken| broken.into_inner()).recv();
                    let Ok(job) = next else { return };
                    // Without an answer its chat would wait for good.
                    let done = catch_unwind(AssertUnwindSafe(|| ready(&job).unwrap_or_else(|e| why_not(&e))));
                    let done = done.unwrap_or_else(|_| no("other", "Corvy couldn’t make this file ready."));
                    if tell.send(Event::Ready(job.n, job.chat, done.map(Box::new))).is_err() {
                        return;
                    }
                }
            });
        }
        Workers { jobs, over }
    }

    pub(super) fn makes(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// The door closes: no copy of a file stays. Those that are at one have been stopped, and
    /// need a moment to hear it.
    pub(super) fn ends(self) {
        drop(self.jobs);
        let _ = self.over.recv_timeout(Duration::from_secs(1));
        std::mem::forget(FOLDERS.lock()); // none is made after this
        let _ = std::fs::remove_dir_all(copies());
    }
}

/// What the chat or the file is to blame for stays so. The rest passes, or is a mistake.
fn why_not<T>(e: &anyhow::Error) -> Result<T, No> {
    let full = |e: &std::io::Error| matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::ReadOnlyFilesystem);
    // What macOS says has a number, what a broken file says has none.
    let by_the_mac = e.chain().any(|e| e.is::<rusqlite::Error>() || e.downcast_ref::<std::io::Error>().is_some_and(|e| e.raw_os_error().is_some()));
    match e.downcast_ref::<Unread>() {
        Some(unread) if !full(&unread.1) => no("no_file", reason(e)),
        Some(_) => later(e),
        None if passes(e) || by_the_mac => later(e),
        None if refusal(e).is_some() => no("other", reason(e)),
        None => no("not_here", reason(e)),
    }
}

fn ready(Job { line, chat, out, known, stop, .. }: &Job) -> anyhow::Result<Result<Out, No>> {
    let (chat, known, mut out) = (chat.as_str(), *known, out.clone());
    anyhow::ensure!(!stop.load(Ordering::Relaxed), "it was taken back");
    let (path, voice) = (Path::new(line["path"].as_str().unwrap_or_default()), line["voice"] == true);
    let what = if let Some(message) = line["of"].as_str() {
        json!(["of", chat, message, out.text, out.reply_to])
    } else {
        let (name, _) = match glance(path) {
            Ok(there) => there,
            // It may delete its file once this has a number. What is in it then nobody can compare.
            Err(_) if known => return Ok(Ok(out)),
            Err(e) => return Ok(no("no_file", reason(&e))),
        };
        let sum = match sum_of(path, stop) {
            Ok(sum) => sum,
            Err(_) if known => return Ok(Ok(out)),
            Err(e) => return Ok(no("no_file", format!("“{name}” can’t be read: {e}."))),
        };
        json!(["file", chat, sum, name, out.text, out.reply_to, voice])
    };
    out.sum = checksum(&what.to_string());
    if known {
        return Ok(Ok(out));
    }
    let needs = || -> anyhow::Result<_> { Ok((Folder::new()?, Owner::load()?, Store::open_read(&index_path())?, std::env::current_exe()?)) };
    let (folder, owner, store, program) = match needs() {
        Ok(all) => all,
        Err(e) => return Ok(later(&e)),
    };
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let server = || Ok::<_, anyhow::Error>(client.upload_limit()?.unwrap_or(SERVER));
    let prepared = |from: &Path| {
        let taken = Taken::of(&store, chat)?.context("This chat takes no files.")?;
        Preparing { taken: &taken, server: server()?, program: &program, folder: &folder.0, percent: &|_| {}, stop }.ready(from)
    };
    let file = if let Some(message) = line["of"].as_str() {
        let from = folder.0.join("passed");
        let passed = match fetched(&store, &client, chat, message, server()?)? {
            Ok((passed, bytes)) => {
                std::fs::create_dir(&from)?;
                std::fs::write(from.join(&passed.name), bytes)?;
                passed
            }
            Err(why) => return Ok(Err(why)),
        };
        let from = from.join(&passed.name);
        match passed.spoken(&store, chat, &program, &from, &folder.0)? {
            Some(ready) => ready,
            None => prepared(&from)?,
        }
    } else if voice {
        // From a program like from a stranger: it is read where it can do no harm.
        Way::of(&store, chat)?.context("This chat takes no voice messages.")?.pass_on(&program, path, &folder.0, 0)?
    } else {
        prepared(path)?
    };
    // Whether the network is there counts when it goes, as with a text.
    let packing = Packing { store: &store, client: &client, ready: &|_| Ok(()), stop };
    if !packing.together(chat, &file, &out.text)? {
        return Ok(no("apart", "This text can’t go along with this file. Send it before the file, on its own."));
    }
    out.content = Some(packing.file(chat, &file, &out.text, out.reply_to.as_deref())?);
    out.file = Some(shown(&file));
    Ok(Ok(out))
}

/// The file of a message that is to go on into this chat, or why it can't.
fn fetched(store: &Store, client: &Client, chat: &str, message: &str, server: u64) -> anyhow::Result<Result<(Passing, Vec<u8>), No>> {
    let has = "SELECT media_url IS NOT NULL OR missing IS NOT NULL OR kind IN ('image', 'sticker', 'video', 'audio', 'file') FROM events e JOIN rooms r USING (room_id)
        WHERE event_id = ?1 AND redacted = 0 AND ";
    match store.db.query_row(&format!("{has}{A_CHAT_SQL}"), [message], |r| r.get(0)).optional()? {
        None => return Ok(no("no_message", NO_MESSAGE)),
        Some(false) => return Ok(no("no_file", "There is no file in this message.")),
        Some(true) => {}
    }
    let passed = match Passing::of(store, message) {
        Err(e) if !e.is::<rusqlite::Error>() => return Ok(no("not_here", e.to_string())),
        passed => passed?,
    };
    let Some(taken) = Taken::of(store, chat)? else { return Ok(no("not_here", "This chat takes no files.")) };
    if let Some(why) = passed.refused(&taken, server) {
        return Ok(no("not_here", format!("This chat {}{}.", why[..1].to_lowercase(), &why[1..])));
    }
    Ok(match client.download(&passed.url) {
        Ok(bytes) => Ok((passed, bytes)),
        Err(e) => not_given(&e, "not_here"),
    })
}

/// A video may be large, so it isn't read as a whole.
fn sum_of(file: &Path, stop: &AtomicBool) -> std::io::Result<String> {
    let (mut file, mut sum, mut part) = (Stops(std::fs::File::open(file)?, stop), Sha256::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut part)? {
            0 => return Ok(sum.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => sum.update(&part[..n]),
        }
    }
}

/// As the window shows it until the index has it. It has no number there: the file is gone.
fn shown(file: &Ready) -> File {
    let about = json!({ "type": file.mime, "w": file.sides.map(|s| s.0), "h": file.sides.map(|s| s.1), "duration": file.ms });
    File { id: String::new(), name: file.name.clone(), size: file.size, looks: file.looks().into(), about: about.as_object().cloned().unwrap_or_default() }
}

/// Only for the user, and gone with the file in it. What a door leaves that was killed is
/// cleared away by the next program of Corvy's that starts (`sweep`).
struct Folder(PathBuf);

/// The folder they are all in goes with the last one, and not while another is being made.
static FOLDERS: Mutex<()> = Mutex::new(());

impl Folder {
    fn new() -> std::io::Result<Folder> {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let at = copies().join(LAST.fetch_add(1, Ordering::Relaxed).to_string());
        let _alone = FOLDERS.lock().unwrap_or_else(|broken| broken.into_inner());
        let _ = std::fs::remove_dir_all(&at); // from another one that had this number
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&at)?;
        Ok(Folder(at))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        let _alone = FOLDERS.lock().unwrap_or_else(|broken| broken.into_inner());
        let _ = self.0.parent().map(std::fs::remove_dir); // only if nothing is in it
    }
}
