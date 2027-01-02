//! Which of Corvy's programs sends (outbox.rs). Only one does at a time: two would ask
//! the server for the same message at once, and overtake each other. While the window is
//! open it is the window, as only that has the files. Else it is the program that always
//! runs, `inbox index`. What any other program hands in lies in `outbox.sqlite`, and
//! these two hear of it.
//!
//! Two files say who it is, by a lock (flock) which macOS lets go of when its program
//! ends, however that happens:
//!
//! - `window.lock`: a window is open, or just starts.
//! - `sending.lock`: whoever has it sends.
//!
//! So a window that starts takes the first and knocks. The other one hears it, waits for
//! the answer to what is out, and lets go of the second. To find out whether a window is
//! open one has to take its lock for a moment. That is done only in one step with what
//! lies in `outbox.sqlite`, so that a window that starts in this very moment gets it.

use crate::config::{index_path, Owner};
use crate::handed::hands_over;
use crate::matrix::{text_message, Away, Client, LoggedOut, NotNow};
use crate::outbox::{Out, Outbox, Packed, Way, PACE};
use crate::programs::checksum;
use crate::react::{how, Reacting};
use crate::shelf::Shelf;
use crate::store::Store;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[cfg(not(test))]
use std::thread::{sleep, spawn};
#[cfg(test)]
use crate::turns::{sleep, spawn};
#[cfg(not(test))]
use real::lock;
#[cfg(test)]
use crate::turns::lock;

/// How a lock is taken: by several who only want to know that nobody has it for
/// themselves, or by one alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum For {
    All,
    One,
}

/// An update or a restart is over in less, and then the window goes on by itself.
const RESTART: Duration = Duration::from_secs(3);
/// If what others have written down can't be read.
const SOON: Duration = Duration::from_secs(1);
/// If something goes wrong with the locks.
const LATER: Duration = Duration::from_secs(10);

struct Locks {
    window: PathBuf,
    sending: PathBuf,
}

impl Locks {
    fn of(folder: &Path) -> Locks {
        Locks { window: folder.join("window.lock"), sending: folder.join("sending.lock") }
    }
}

/// Whether no window is open. Only while nobody else can change what lies there.
pub fn is_closed(folder: &Path) -> bool {
    lock(&Locks::of(folder).window, For::All, false).is_ok_and(|closed| closed.is_some())
}

/// For the window. It sends as soon as nobody else does, and until it ends. A second
/// window with the same data waits until the first has ended.
pub fn window(outbox: &Arc<Outbox>, folder: &Path) {
    let locks = Locks::of(folder);
    // Before anything is written in it: from now on nobody else begins to send, or says
    // what became of its files.
    let mine = || lock(&locks.window, For::One, false).ok().flatten();
    let open = outbox.shelf.alone(mine).unwrap_or_else(|_| mine());
    outbox.says_if_another_hangs();
    let outbox = outbox.clone();
    spawn(move || {
        let both = || -> anyhow::Result<_> {
            let open = match open {
                Some(open) => Some(open),
                None => lock(&locks.window, For::One, true)?,
            };
            if let Err(e) = outbox.shelf.stir() {
                eprintln!("whoever sends now hears of the window later: {e:#}");
            }
            Ok((open, lock(&locks.sending, For::One, true)?))
        };
        let _both = both().inspect_err(|e| eprintln!("nobody can say who sends, so the window does: {e:#}"));
        outbox.begins();
        loop {
            let hears = outbox.shelf.each_change(|| {
                while !outbox.look() {
                    sleep(SOON);
                }
                outbox.says_trouble();
                true
            });
            eprintln!("what others hand in is seen later: {:#}", hears.err().unwrap_or_else(|| anyhow::anyhow!("it ended")));
            sleep(LATER);
        }
    });
}

/// For the program that always runs: it sends while no window is open.
pub fn service(outbox: &Arc<Outbox>, folder: &Path) -> ! {
    let locks = Locks::of(folder);
    loop {
        if let Err(e) = while_no_window_is_open(outbox, folder, &locks.sending) {
            eprintln!("nothing is sent while the window is closed: {e:#}");
            sleep(LATER);
        }
    }
}

fn while_no_window_is_open(outbox: &Arc<Outbox>, folder: &Path, sending: &Path) -> anyhow::Result<()> {
    drop(lock(sending, For::One, true)?); // whoever sent until now has ended
    sleep(RESTART);
    let Some(sending) = lock(sending, For::One, false)? else { return Ok(()) };
    let closed = || outbox.shelf.alone(|| is_closed(folder));
    if !closed()? {
        return Ok(()); // it waits for `sending.lock`
    }
    outbox.begins();
    let hears = outbox.shelf.each_change(|| loop {
        if !closed().unwrap_or(false) {
            return false;
        }
        if outbox.look() {
            return true;
        }
        sleep(SOON);
    });
    outbox.ends();
    drop(sending);
    hears
}

/// The queue of the program that always runs.
pub fn outbox_of_the_service(folder: &Path) -> Arc<Outbox> {
    Outbox::open(Shelf::new(folder.join("outbox.sqlite")), Box::new(Words(folder.into())), PACE)
}

/// What goes to the server of a text or a reaction.
pub fn pack(chat: &str, out: &Out) -> anyhow::Result<Packed> {
    Ok(Packed::Whole(match &out.reacts {
        Some(what) => how(&Store::open_read(&index_path())?, &Owner::load()?.user_id, chat, what)?,
        None => text_message(&out.text, None, out.reply_to.as_deref()),
    }))
}

/// Gives the server what `pack` made, or what became of a file.
pub fn send(chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
    let owner = Owner::load()?;
    if out.unsure && out.login.as_ref().is_some_and(|with| *with != name(&owner)) {
        anyhow::bail!(Away("Corvy is being set up anew".into())); // in this very moment
    }
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let can = |network: &str| crate::can_send(network, &owner);
    let Some(what) = &out.reacts else {
        // The window lets the bridge say so, in the chat. Another program may not see that,
        // and after this it can still go with the same number.
        if out.by.is_some()
            && !out.unsure
            && let Some(network) = Store::open_read(&index_path())?.network(chat)?
        {
            can(&network).or_else(|e| if e.is::<LoggedOut>() { Err(e) } else { Ok(()) })?;
        }
        let gives = || client.send_message(chat, content, &out.id);
        return match Store::open_read(&index_path()) {
            Ok(store) => hands_over(&store, chat, &out.id, gives),
            Err(_) => gives(),
        };
    };
    let store = Store::open(&index_path())?;
    let reacting = Reacting { store: &store, client: &client, owner: &owner.user_id, ready: &can };
    if content["is"].is_null() && !out.unsure {
        // Nothing should wait for a reaction.
        reacting.ready(chat).map_err(|e| match e.downcast::<Away>() {
            Ok(Away(why)) => NotNow(why).into(),
            Err(e) => e,
        })?;
    }
    reacting.goes(chat, what, content, &out.id)
}

/// Which login sends, without saying it.
pub fn login() -> Option<String> {
    Some(name(&Owner::load().ok()?))
}

fn name(owner: &Owner) -> String {
    checksum(&owner.access_token)[..16].into()
}

/// The way of what has no file. Files are where the window is, until the server has them.
struct Words(PathBuf);

impl Way for Words {
    fn pack(&self, chat: &str, out: &Out) -> anyhow::Result<Packed> {
        anyhow::ensure!(self.can(out), "Its file is where Corvy’s window is.");
        pack(chat, out)
    }

    fn can(&self, out: &Out) -> bool {
        out.file.is_none()
    }

    fn closed(&self) -> bool {
        is_closed(&self.0)
    }

    fn shows(&self) -> bool {
        false
    }

    fn send(&self, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
        send(chat, out, content)
    }

    fn login(&self) -> Option<String> {
        login()
    }

    /// Copies of files end with the window. A recording doesn't, and waits for the next.
    fn still(&self, _: &str, file: &str, message: &str) -> bool {
        file == message
    }

    // What became of a recording the window finds out when it starts.
    fn done(&self, _: &str, _: bool) {}
    fn note(&self, _: &str, _: bool) {}
    fn tell(&self, _: &Value) {}
}

pub mod real {
    use super::For;
    use std::fs::{File, OpenOptions, TryLockError};
    use std::io::{ErrorKind, Result, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;

    /// A file's lock, held as long as this is there.
    pub struct Held(File);

    /// To close the file isn't enough: a program that we are just starting has it open too,
    /// until it runs, and for so long the lock would go on.
    impl Drop for Held {
        fn drop(&mut self) {
            let _ = self.0.unlock();
        }
    }

    fn open(at: &Path) -> Result<File> {
        OpenOptions::new().read(true).append(true).create(true).mode(0o600).open(at)
    }

    /// Writes this behind what is in the file, in one step.
    pub fn add(at: &Path, what: &str) -> Result<()> {
        open(at)?.write_all(what.as_bytes())
    }

    pub fn empty(at: &Path) -> Result<()> {
        open(at)?.set_len(0)
    }

    pub fn read(at: &Path) -> Result<Vec<u8>> {
        std::fs::read(at)
    }

    /// Without `waits` it is none if somebody else has it.
    pub fn lock(at: &Path, how: For, waits: bool) -> Result<Option<Held>> {
        let file = open(at)?;
        loop {
            let done = match (how, waits) {
                (For::One, true) => file.lock(),
                (For::All, true) => file.lock_shared(),
                (_, false) => match if how == For::One { file.try_lock() } else { file.try_lock_shared() } {
                    Err(TryLockError::WouldBlock) => return Ok(None),
                    Err(TryLockError::Error(e)) => Err(e),
                    Ok(()) => Ok(()),
                },
            };
            match done {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                done => return done.map(|()| Some(Held(file))),
            }
        }
    }

    /// `sleep` has the file open all the time, as any program has for a moment when it starts.
    #[test]
    fn a_lock_ends_although_a_program_has_just_been_started() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("sending.lock");
        let free = || lock(&at, For::One, false).unwrap();
        for how in [For::One, For::All] {
            let held = lock(&at, how, false).unwrap().unwrap();
            let mut starts = std::process::Command::new("/bin/sleep").arg("60").stdin(held.0.try_clone().unwrap()).spawn().unwrap();
            let was = free().is_some();
            drop(held);
            let is = free().is_some();
            starts.kill().unwrap();
            starts.wait().unwrap();
            assert_eq!((was, is), (false, true), "{how:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    /// To see whether a window is open, the other program takes the window's lock for a
    /// moment. A window that opens right then has it all the same.
    #[test]
    fn a_window_that_opens_is_seen_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, locks, outbox) = (dir.path().to_path_buf(), Locks::of(dir.path()), outbox_of_the_service(dir.path()));
        let (looks, is_looking) = channel();
        let other = std::thread::spawn(move || {
            let shelf = Shelf::new(folder.join("outbox.sqlite"));
            shelf.alone(|| {
                let taken = lock(&locks.window, For::All, false).unwrap();
                looks.send(taken.is_some()).unwrap();
                std::thread::sleep(Duration::from_millis(300));
            })
        });
        assert!(is_looking.recv().unwrap());
        window(&outbox, dir.path());
        assert!(!is_closed(dir.path()));
        other.join().unwrap().unwrap();
    }
}
