//! Files that another program hands in. The door makes one ready as the window does with
//! its own, and gives it to Corvy's server right away. So what lies on the shelf then is a
//! message like any other: whoever sends needs no file for it, and the program that handed
//! it in can delete its own. Or it names a message, and that one's file goes on into another
//! chat, as the window passes it on (passing.rs). It may take a while, for a video above
//! all: what comes for the same chat meanwhile waits behind it (`Talk`), and nothing else does.

use super::{later, no, Event, No, NO_MESSAGE};
use crate::config::{index_path, Owner};
use crate::files::{glance, Packing, Preparing, Ready, Taken};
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
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Sender};

/// If the server doesn't say how much it takes: as much as Corvy sets up.
const SERVER: u64 = 200 << 20;

/// One that was asked for: the line, and what the message is without its file.
pub(super) struct Job {
    pub line: Value,
    pub chat: String,
    pub out: Out,
    /// Its number is known already: then it is only said what is in it.
    pub known: bool,
}

/// Makes them ready, one after the other. What became of each comes back as an event.
pub(super) fn worker(tell: Sender<Event>) -> Sender<Job> {
    let (jobs, asked) = channel::<Job>();
    std::thread::spawn(move || for job in asked {
        let Job { line, chat, out, known } = job;
        let done = ready(&chat, out, &line, known).unwrap_or_else(|e| if passes(&e) { later(&e) } else { no("not_here", reason(&e)) });
        if tell.send(Event::Ready(line, chat, done.map(Box::new))).is_err() {
            return;
        }
    });
    jobs
}

fn ready(chat: &str, mut out: Out, line: &Value, known: bool) -> anyhow::Result<Result<Out, No>> {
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
        json!(["file", chat, sum_of(path)?, name, out.text, out.reply_to, voice])
    };
    out.sum = checksum(&what.to_string());
    if known {
        return Ok(Ok(out));
    }
    let folder = Folder::new()?;
    let (owner, store) = (Owner::load()?, Store::open_read(&index_path())?);
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let program = std::env::current_exe()?;
    let server = || Ok::<_, anyhow::Error>(client.upload_limit()?.unwrap_or(SERVER));
    let prepared = |from: &Path| {
        let taken = Taken::of(&store, chat)?.context("This chat takes no files.")?;
        Preparing { taken: &taken, server: server()?, program: &program, folder: &folder.0, percent: &|_| {}, stop: &AtomicBool::new(false) }.ready(from)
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
    let packing = Packing { store: &store, client: &client, ready: &|_| Ok(()) };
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
        // The server may just be starting, or doesn't have it yet.
        Err(e) if refusal(&e).is_none_or(|code| matches!(code, 429 | 502..=504)) => later(&e),
        Err(e) => no("not_here", reason(&e)),
    })
}

/// A video may be large, so it isn't read as a whole.
fn sum_of(file: &Path) -> std::io::Result<String> {
    let (mut file, mut sum, mut part) = (std::fs::File::open(file)?, Sha256::new(), vec![0; 1 << 20]);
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

/// Only for the user, and gone with the file in it. What a door leaves that was killed, the
/// window clears away when it starts, like its own (attach.rs).
struct Folder(PathBuf);

impl Folder {
    fn new() -> std::io::Result<Folder> {
        let at = std::env::temp_dir().join("corvy-files").join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&at); // one at a time
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&at)?;
        Ok(Folder(at))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
