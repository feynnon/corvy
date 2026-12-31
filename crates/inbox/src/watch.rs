//! Hears of what another program has written into the index or into the queue, in the
//! moment it is there, without asking for it again and again: macOS says when SQLite's
//! log of changes, the file beside the database, is written to. Now and then it looks by
//! itself too, so nothing is missed for long if macOS says nothing.

use crate::store::Store;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// It looks by itself this often while macOS tells it, and while it can't.
const NOW_AND_THEN: Duration = Duration::from_secs(5);
const ELSE: Duration = Duration::from_secs(1);
/// Other programs see a change only a moment after it stands in the log.
const SOON: [u64; 5] = [1, 3, 10, 30, 100];
/// Several changes in a row are one.
const TOGETHER: Duration = Duration::from_millis(30);

#[derive(Debug, PartialEq)]
enum Heard {
    Written,
    Gone,
    Nothing,
}

/// The log, and what tells of it.
struct Log {
    queue: OwnedFd,
    _file: File,
}

impl Log {
    fn open(at: &Path) -> io::Result<Log> {
        let file = File::open(at)?;
        // SAFETY: a new descriptor that nobody else has, or an error.
        let queue = unsafe {
            let fd = libc::kqueue();
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            OwnedFd::from_raw_fd(fd)
        };
        let ask = libc::kevent {
            ident: file.as_raw_fd() as usize,
            filter: libc::EVFILT_VNODE,
            flags: libc::EV_ADD | libc::EV_CLEAR,
            fflags: libc::NOTE_WRITE | libc::NOTE_EXTEND | libc::NOTE_DELETE | libc::NOTE_RENAME,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        // SAFETY: one event is read from `ask`, none is written.
        match unsafe { libc::kevent(queue.as_raw_fd(), &ask, 1, std::ptr::null_mut(), 0, std::ptr::null()) } {
            0 => Ok(Log { queue, _file: file }),
            _ => Err(io::Error::last_os_error()),
        }
    }

    fn wait(&self, at_most: Duration) -> Heard {
        let mut event = libc::kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: std::ptr::null_mut() };
        let until = libc::timespec { tv_sec: at_most.as_secs() as _, tv_nsec: at_most.subsec_nanos() as _ };
        // SAFETY: at most one event is written, into `event`.
        let n = unsafe { libc::kevent(self.queue.as_raw_fd(), std::ptr::null(), 0, &mut event, 1, &until) };
        match n {
            1 if event.fflags & (libc::NOTE_DELETE | libc::NOTE_RENAME) != 0 => Heard::Gone,
            1 => Heard::Written,
            0 => Heard::Nothing,
            _ => {
                std::thread::sleep(at_most.min(ELSE)); // never in circles
                Heard::Gone
            }
        }
    }
}

fn log_of(index: &Path) -> PathBuf {
    let mut name = index.as_os_str().to_owned();
    name.push("-wal");
    name.into()
}

/// Calls `tell` once the index can be read, and after each change of it, until
/// that says it is enough. Ends with an error if the index can't be read.
pub fn each_change(index: &Path, mut tell: impl FnMut() -> bool) -> anyhow::Result<()> {
    each_change_and(index, |changed| !changed || tell())
}

/// The same, but `tell` is asked now and then if nothing changes, too, and hears which
/// of both it is.
pub fn each_change_and(index: &Path, mut tell: impl FnMut(bool) -> bool) -> anyhow::Result<()> {
    let store = Store::open_read(index)?;
    let version = || store.db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
    let mut last = version()?;
    let mut log = Log::open(&log_of(index)).ok();
    let mut more = tell(true);
    while more {
        let heard = match &log {
            Some(log) => log.wait(NOW_AND_THEN),
            None => {
                std::thread::sleep(ELSE);
                Heard::Gone
            }
        };
        if heard == Heard::Gone {
            log = Log::open(&log_of(index)).ok();
        }
        let mut now = version()?;
        for ms in SOON {
            if now != last || heard != Heard::Written {
                break;
            }
            std::thread::sleep(Duration::from_millis(ms));
            now = version()?;
        }
        if now != last {
            last = now;
            more = tell(true);
            std::thread::sleep(TOGETHER);
        } else if heard == Heard::Nothing {
            more = tell(false);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Instant;

    fn index() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("index.sqlite");
        write(&at, 0);
        (dir, at)
    }
    fn open(at: &Path) -> rusqlite::Connection {
        let db = rusqlite::Connection::open(at).unwrap();
        db.pragma_update(None, "journal_mode", "WAL").unwrap();
        db.busy_timeout(Duration::from_secs(5)).unwrap();
        db.execute_batch("CREATE TABLE IF NOT EXISTS t (x)").unwrap();
        db
    }
    fn write(at: &Path, x: i64) {
        open(at).execute("INSERT INTO t VALUES (?1)", [x]).unwrap();
    }
    fn heard(at: &Path) -> Receiver<Instant> {
        let (tx, rx) = channel();
        let at = at.to_path_buf();
        std::thread::spawn(move || each_change(&at, || tx.send(Instant::now()).is_ok()));
        std::thread::sleep(Duration::from_millis(300));
        rx
    }

    #[test]
    fn a_change_is_heard_at_once_and_quiet_is_quiet() {
        let (_dir, at) = index();
        let db = open(&at); // as the indexer: it stays open
        let rx = heard(&at);
        while rx.try_recv().is_ok() {}
        let mut took = vec![];
        for x in 0..20 {
            db.execute("INSERT INTO t VALUES (?1)", [x]).unwrap();
            let written = Instant::now();
            took.push(rx.recv_timeout(Duration::from_secs(20)).expect("it was heard").saturating_duration_since(written));
            std::thread::sleep(Duration::from_millis(60));
        }
        took.sort();
        // Far below a second even on a Mac that is busy with other tests.
        assert!(took[10] < Duration::from_millis(200), "{took:?}");
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err(), "nothing changed, and it was told so");
    }

    #[test]
    fn a_long_change_is_heard_when_others_can_see_it() {
        let (_dir, at) = index();
        let mut db = open(&at);
        db.pragma_update(None, "cache_size", 10).unwrap(); // so that it writes before it is done
        let rx = heard(&at);
        while rx.try_recv().is_ok() {}
        let tx = db.transaction().unwrap();
        for x in 0..20_000 {
            tx.execute("INSERT INTO t VALUES (?1)", [x]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(400));
        assert!(rx.try_recv().is_err(), "others can't see it yet");
        tx.commit().unwrap();
        let written = Instant::now();
        assert!(rx.recv_timeout(Duration::from_secs(20)).expect("it was heard").saturating_duration_since(written) < Duration::from_secs(1));
    }

    #[test]
    fn a_log_that_is_gone_is_opened_anew() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("log");
        std::fs::write(&at, "one").unwrap();
        let log = Log::open(&at).unwrap();
        assert_eq!(log.wait(Duration::from_millis(50)), Heard::Nothing);
        std::fs::write(&at, "two").unwrap();
        assert_eq!(log.wait(Duration::from_secs(5)), Heard::Written);
        std::fs::remove_file(&at).unwrap();
        assert_eq!(log.wait(Duration::from_secs(5)), Heard::Gone);
        assert!(Log::open(&at).is_err());
    }
}
