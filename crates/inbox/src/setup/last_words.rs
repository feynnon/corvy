//! What a bridge has taken from the server and not sent yet is gone when it ends, and
//! nobody hears of it (docs/research/2027-01-01-sent-delivered-read.md). So before Corvy
//! ends a bridge, it gets a moment to send what it has, and nothing new comes in
//! (handed.rs).

use super::*;
use crate::sender::For;
use mac::{at_the_bridge, forget, nobody_will_say, on_its_way};

/// So long at most: something may hang for good.
const PATIENCE: Duration = Duration::from_secs(30);

/// As long as this is there nothing is handed over to those of these services that are
/// bridges. What one gets once it has ended waits for it at the server.
#[must_use]
pub(super) fn let_finish(services: &[String]) -> Vec<impl Sized + use<>> {
    let bridges: Vec<&str> = BRIDGES.into_iter().filter(|b| services.contains(&bridge_service(b))).collect();
    let runs = |b: &str| takeover::may_run(&bridge_service(b));
    hold_up(&bridges, &runs, &config::data_dir(), &config::index_path(), PATIENCE)
}

/// One that doesn't run isn't waited for. But it may come back while another one is, so it
/// gets nothing new either.
fn hold_up(bridges: &[&str], runs: &dyn Fn(&str) -> bool, data: &Path, index: &Path, patience: Duration) -> Vec<impl Sized + use<>> {
    let (start, mut held, mut free) = (Instant::now(), Vec::new(), bridges.to_vec());
    loop {
        free.retain(|b| match at_the_bridge(data, b, For::One) {
            Ok(None) => true,
            Ok(Some(lock)) => {
                held.push(lock);
                false
            }
            Err(_) => false, // as if nobody was there
        });
        let (mut waits, mut left) = (false, vec![]);
        for b in bridges {
            let has = on_its_way(data, index, b).unwrap_or_else(|e| {
                eprintln!("nobody knows what {b}'s bridge still has: {e:#}");
                vec![]
            });
            if (free.contains(b) || !has.is_empty()) && runs(b) {
                waits = true;
                left.extend(has);
            }
        }
        if !waits || start.elapsed() >= patience {
            match nobody_will_say(index, &left) {
                Ok(()) => bridges.iter().filter(|b| !free.contains(b)).for_each(|b| forget(data, b)),
                Err(e) => eprintln!("what is lost is said next time: {e:#}"),
            }
            return held;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handed::{self, since};
    use crate::matrix::{NoAnswer, Refused};
    use crate::outbox::now;
    use crate::store::Store;
    use serde_json::{json, Value};
    use std::time::Instant;
    use std::{fs, thread};

    /// What the index hears from the server.
    fn hears(index: &Path, events: Value) {
        let state = json!([{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":"signal"},"bridgebot":"@bot:x"}}]);
        let sync = json!({"next_batch":"s","rooms":{"join":{"!c:x":{"state":{"events":state},"timeline":{"events":events}}}}});
        let store = Store::open(index).unwrap();
        crate::sync::Indexer { store: &store, owner: "@owner:x".into() }.apply_sync(&sync).unwrap();
    }

    fn sent(event: &str) -> Value {
        json!({"type":"com.beeper.message_send_status","event_id":format!("{event} status"),"sender":"@bot:x","origin_server_ts":now() - 1000,
            "content":{"m.relates_to":{"rel_type":"m.reference","event_id":event},"status":"SUCCESS"}})
    }

    /// An index that knows that Signal's bridge tells.
    fn corvy() -> (tempfile::TempDir, PathBuf) {
        let data = tempfile::tempdir().unwrap();
        for b in ["signal", "whatsapp", "telegram"] {
            fs::create_dir_all(data.path().join("bridges").join(b)).unwrap();
        }
        let index = data.path().join("index.sqlite");
        hears(&index, json!([sent("$before")]));
        (data, index)
    }

    fn to(data: &Path, network: &str, number: &str, does: impl FnOnce() -> Result<String>) -> Result<String> {
        handed::to(data, &[network], number, does)
    }

    fn gives(data: &Path, network: &str, number: &str) -> Result<String> {
        to(data, network, number, || Ok(format!("${number}")))
    }

    fn holds(bridge: &str, data: &Path, index: &Path, patience: u64) -> Duration {
        let start = Instant::now();
        drop(hold_up(&[bridge], &|_| true, data, index, Duration::from_millis(patience)));
        start.elapsed()
    }

    const AT_ONCE: Duration = Duration::from_secs(1);

    #[test]
    fn a_bridge_sends_what_it_has_before_it_is_ended_and_gets_nothing_new() {
        let (data, index) = corvy();
        let data = data.path();
        // This one is being handed over just now.
        thread::scope(|t| {
            let (goes, went) = std::sync::mpsc::channel::<()>();
            t.spawn(move || to(data, "signal", "1", || { went.recv().unwrap(); Ok("$1".into()) }).unwrap());
            let noted = || !since(data, "signal", 0).is_empty();
            assert!((0..500).any(|_| noted() || { thread::sleep(Duration::from_millis(10)); false }), "before it goes");
            let ends = t.spawn(|| hold_up(&["signal", "telegram"], &|b| b == "signal", data, &index, Duration::from_secs(60)));
            thread::sleep(Duration::from_millis(300));
            goes.send(()).unwrap();
            thread::sleep(Duration::from_millis(300));
            // The index hears of the message much later than it went, or not at all: it was
            // waiting for the server, which has started anew.
            assert!(!ends.is_finished(), "it is still on its way");
            assert!(gives(data, "signal", "2").unwrap_err().is::<crate::matrix::Away>(), "nothing new");
            assert!(gives(data, "telegram", "4").is_err(), "nor to one that may come back meanwhile");
            gives(data, "whatsapp", "3").unwrap();
            hears(&index, json!([sent("$1")]));
            let held = ends.join().unwrap();
            assert!(since(data, "signal", 0).is_empty() && !since(data, "whatsapp", 0).is_empty(), "the list doesn't grow for ever");
            assert!(gives(data, "signal", "2").is_err(), "until it has ended");
            drop(held);
            gives(data, "signal", "2").unwrap();
        });
    }

    #[test]
    fn what_hangs_is_not_waited_for_for_ever() {
        let (data, index) = corvy();
        let start = Instant::now();
        gives(data.path(), "signal", "1").unwrap();
        drop(hold_up(&["signal"], &|_| false, data.path(), &index, Duration::from_secs(9)));
        assert!(start.elapsed() < AT_ONCE, "it doesn't run");
        gives(data.path(), "signal", "1").unwrap();
        // Nobody can write into the index, so that it is lost stays to be said.
        let may = |mode: u32| fs::set_permissions(&index, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        may(0o400);
        assert!(holds("signal", data.path(), &index, 300) >= Duration::from_millis(300));
        may(0o600);
        assert!(holds("signal", data.path(), &index, 700) >= Duration::from_millis(700));
        let lost: i64 = Store::open(&index).unwrap().db.query_row("SELECT got FROM arrivals WHERE event_id = '$1'", [], |r| r.get(0)).unwrap();
        assert_eq!(lost, 0);
        assert!(holds("signal", data.path(), &index, 9000) < AT_ONCE, "nor a second time");
        // The Mac's clock was wrong when that was written.
        fs::write(data.path().join("bridges/signal/sending.lock"), format!("[{},\"2\",null]\n", now() + 9_000_000)).unwrap();
        may(0o400);
        assert!(holds("signal", data.path(), &index, 300) >= Duration::from_millis(300));
        assert!(holds("signal", data.path(), &index, 9000) < AT_ONCE, "nor for ever, and there is nothing to say");
    }

    /// Only what may have arrived is waited for.
    #[test]
    fn without_an_answer_it_may_have_arrived() {
        let (data, index) = corvy();
        let data = data.path();
        let waits = || holds("signal", data, &index, 300) >= Duration::from_millis(300);
        let no = || to(data, "signal", "1", || Err(Refused(403, "{}".into()).into())).unwrap_err();
        no();
        assert!(!waits());
        to(data, "signal", "1", || Err(NoAnswer("broken off".into()).into())).unwrap_err();
        no();
        assert!(waits(), "the first time");
        gives(data, "signal", "1").unwrap();
        hears(&index, json!([sent("$1")]));
        assert!(!waits(), "asked again, it was the same");
        let goes = at_the_bridge(data, "signal", For::All).unwrap();
        assert!(goes.is_some() && waits(), "on a full disk nobody can note it");
        drop(goes);
        // Its program was killed meanwhile.
        let dies = || to(data, "signal", "2", || panic!("it dies"));
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(dies)).unwrap_err();
        assert!(waits());
    }

    /// Before there is an index, or a bridge: nothing is in the way.
    #[test]
    fn where_nothing_is_nothing_waits() {
        let data = tempfile::tempdir().unwrap();
        assert!(holds("signal", data.path(), &data.path().join("index.sqlite"), 9000) < AT_ONCE);
        assert_eq!(gives(data.path(), "signal", "1").unwrap(), "$1");
        assert_eq!(fs::read_dir(data.path()).unwrap().count(), 0);
        assert!(hold_up(&[], &|_| true, data.path(), data.path(), PATIENCE).is_empty());
    }
}
