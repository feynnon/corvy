//! Handing something over to a network's bridge. What a bridge has taken and not sent yet
//! is gone when it ends, and nobody hears of it. So whoever gives it something writes down
//! beside it what that is, and whoever ends one looks there, gives it time, and lets
//! nobody give it anything meanwhile (setup/last_words.rs). Both are one file, the
//! bridge's `sending.lock`: who has it, and what lies in it.

use crate::config::BRIDGES;
use crate::matrix::{maybe_done, Away};
use crate::outbox::now;
use crate::sender::For;
use crate::store::Store;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(not(test))]
use crate::sender::real::{add, empty, lock, read};
#[cfg(test)]
use crate::turns::{add, empty, lock, read};

/// What a bridge was given last.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Handed {
    /// A message's or a reaction's, with which it can be asked for again (outbox.rs).
    pub number: String,
    pub at: i64,
    /// What the server calls it. None if it gave no answer: then it may have it or not.
    pub event: Option<String>,
}

fn file(data: &Path, network: &str) -> PathBuf {
    data.join("bridges").join(network).join("sending.lock")
}

/// Held by all who hand something over to a network's bridge, or by one alone who ends it.
/// None if it isn't free.
pub(crate) fn at_the_bridge(data: &Path, network: &str, how: For) -> io::Result<Option<impl Sized + use<>>> {
    lock(&file(data, network), how, false)
}

/// The same for a test, which waits until it is free.
#[cfg(test)]
pub(crate) fn waits_for(data: &Path, network: &str) -> Option<impl Sized + use<>> {
    lock(&file(data, network), For::One, true).ok().flatten()
}

/// `does` gives the server something for this chat, under this number, and returns what the
/// server calls it. While the chat's bridge is being ended nobody is there for it. If
/// nobody knows which bridge that is, it may be any of them.
pub fn hands_over(store: &Store, chat: &str, number: &str, does: impl FnOnce() -> Result<String>) -> Result<String> {
    let Some(data) = store.folder() else { return does() };
    let network = store.network(chat).unwrap_or_default();
    match network.as_deref().filter(|n| BRIDGES.contains(n)) {
        Some(network) => to(data, &[network], number, does),
        None => to(data, &BRIDGES, number, does),
    }
}

pub(crate) fn to(data: &Path, networks: &[&str], number: &str, does: impl FnOnce() -> Result<String>) -> Result<String> {
    let mut goes = vec![];
    for network in networks {
        match at_the_bridge(data, network, For::All) {
            Ok(None) => bail!(Away("Corvy is being set up anew".into())),
            lock => goes.push(lock), // if there is no such file, there is no bridge to end
        }
    }
    let notes = |what: Value| {
        for network in networks {
            // On a full disk the message goes all the same. What was written before this
            // may have stopped in the middle of a line then.
            let _ = add(&file(data, network), &format!("\n{}\n", json!([now(), number, what])));
        }
    };
    // Before it goes: this program may end before it hears the answer.
    notes(Value::Null);
    let done = does();
    match &done {
        Ok(event) => notes(json!(event)),
        Err(e) if maybe_done(e) => {}
        Err(_) => notes(json!(false)),
    }
    done
}

/// It has sent all of this, and ends.
pub(crate) fn forget(data: &Path, network: &str) {
    let _ = empty(&file(data, network));
}

/// What the network's bridge was given since then.
pub(crate) fn since(data: &Path, network: &str, then: i64) -> Vec<Handed> {
    let mut all: Vec<Handed> = vec![];
    for line in read(&file(data, network)).unwrap_or_default().split(|b| *b == b'\n') {
        let Ok((at, number, what)) = serde_json::from_slice::<(i64, String, Value)>(line) else { continue };
        if at < then {
            continue;
        }
        match what {
            Value::String(event) => {
                all.retain(|h| h.number != number);
                all.push(Handed { number, at, event: Some(event) });
            }
            // That try came to nothing. An earlier one may have arrived.
            Value::Bool(_) => drop(all.iter().rposition(|h| h.number == number).map(|n| all.remove(n))),
            _ => all.push(Handed { number, at, event: None }),
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Two bridges, and a chat on this network.
    fn corvy(network: Option<&str>) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        for b in ["signal", "slack"] {
            fs::create_dir_all(dir.path().join("bridges").join(b)).unwrap();
        }
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        store.ensure_room("!c:x", "join").unwrap();
        store.set_room_field("!c:x", "network", network).unwrap();
        (dir, store)
    }

    fn lies_at(data: &Path, network: &str) -> Vec<(String, Option<String>)> {
        since(data, network, 0).into_iter().map(|h| (h.number, h.event)).collect()
    }

    #[test]
    fn what_goes_to_nobody_knows_whom_counts_for_every_bridge() {
        for (network, beside_signal) in [(Some("slack"), 0), (Some("new-name"), 1), (None, 1)] {
            let (dir, store) = corvy(network);
            let gives = || hands_over(&store, "!c:x", "1", || Ok("$1".into()));
            for b in ["slack", "signal"] {
                let ends = at_the_bridge(dir.path(), b, For::One).unwrap().unwrap();
                let went = gives().is_ok();
                assert_eq!(went, b == "signal" && beside_signal == 0, "{network:?} while {b} is being ended");
                assert!(went || lies_at(dir.path(), b).is_empty());
                drop(ends);
            }
            gives().unwrap();
            assert_eq!(lies_at(dir.path(), "slack"), [("1".into(), Some("$1".into()))]);
            assert_eq!(lies_at(dir.path(), "signal").len(), beside_signal, "{network:?}");
        }
    }

    /// The disk was full, or something else wrote into it.
    #[test]
    fn a_broken_line_costs_only_itself() {
        let (dir, store) = corvy(Some("signal"));
        // Only one line says that these may have arrived.
        let gives = |number: &str| hands_over(&store, "!c:x", number, || Err(crate::matrix::NoAnswer("broken off".into()).into())).unwrap_err();
        gives("1");
        for broken in [&b"[17"[..], b"\xff\xfe", b"\n[1,2,3]\n{}\n\n\0"] {
            let at = file(dir.path(), "signal");
            fs::write(&at, [fs::read(&at).unwrap(), broken.into()].concat()).unwrap();
            gives(&format!("after {broken:?}"));
        }
        let all = lies_at(dir.path(), "signal");
        assert_eq!(all.len(), 4, "{all:?}");
    }
}
