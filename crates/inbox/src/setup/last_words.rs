//! What a bridge has taken from the server and not sent yet is gone when it ends, and
//! nobody hears of it (docs/research/2027-01-01-sent-delivered-read.md). So before Corvy
//! ends a bridge, it gets a moment to send what it has, and nothing new comes in.

use super::*;
use crate::sender::For;
use mac::{at_the_bridge, nobody_will_say, on_its_way};

/// So long at most: a message may hang for good.
const PATIENCE: Duration = Duration::from_secs(30);
/// The index hears of a message a moment after it was handed over.
const MOMENT: Duration = Duration::from_secs(1);

/// As long as this is there nothing is handed over to those of these services that are
/// bridges. What they haven't sent by now nobody knows anything about.
#[must_use]
pub(super) fn let_finish(services: &[String]) -> Vec<impl Sized + use<>> {
    let runs = |b: &str| takeover::may_run(&bridge_service(b));
    let mut bridges: Vec<&str> = BRIDGES.into_iter().filter(|b| services.contains(&bridge_service(b))).collect();
    if !bridges.iter().any(|b| runs(b)) {
        bridges.clear();
    }
    let Ok(owner) = Owner::load() else { return Vec::new() };
    hold_up(&bridges, &runs, &config::data_dir(), &config::index_path(), &owner.user_id, PATIENCE)
}

/// One that doesn't run may come back while another is waited for, so it gets nothing new
/// either. What is there for it already it sends when it starts.
fn hold_up(bridges: &[&str], runs: &dyn Fn(&str) -> bool, data: &Path, index: &Path, owner: &str, patience: Duration) -> Vec<impl Sized + use<>> {
    let (start, mut quiet) = (Instant::now(), Instant::now());
    let (mut held, mut free) = (Vec::new(), bridges.to_vec());
    while !bridges.is_empty() {
        free.retain(|b| match at_the_bridge(data, b, For::One) {
            Ok(None) => true,
            Ok(Some(lock)) => {
                held.push(lock);
                false
            }
            Err(_) => false, // as if nobody was there
        });
        // An index from before all this has no messages on their way.
        let of = |b: &&str| on_its_way(index, b, owner).unwrap_or_default();
        let left: Vec<String> = bridges.iter().map(|b| (b, of(b))).filter(|(b, left)| !left.is_empty() && runs(b)).flat_map(|(_, left)| left).collect();
        if !free.is_empty() || !left.is_empty() {
            quiet = Instant::now();
        } else if quiet.elapsed() >= MOMENT {
            // Seen now, not only long ago: a sleep may take longer than that.
            break;
        }
        if start.elapsed() >= patience {
            if !left.is_empty()
                && let Err(e) = nobody_will_say(index, &left)
            {
                eprintln!("{e:#}");
            }
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use serde_json::{json, Value};
    use std::{fs, thread};

    const ME: &str = "@owner:x";

    fn comes(index: &Path, events: Value) {
        let state = json!([{"type":"m.bridge","state_key":"b","content":{"protocol":{"id":"signal"},"bridgebot":"@bot:x"}}]);
        let sync = json!({"next_batch":"s","rooms":{"join":{"!c:x":{"state":{"events":state},"timeline":{"events":events}}}}});
        let store = Store::open(index).unwrap();
        crate::sync::Indexer { store: &store, owner: ME.into() }.apply_sync(&sync).unwrap();
    }

    fn now() -> i64 {
        jiff::Timestamp::now().as_millisecond()
    }

    fn message(id: &str) -> Value {
        json!({"type":"m.room.message","event_id":id,"sender":ME,"origin_server_ts":now(),"content":{"msgtype":"m.text","body":"Marrows"},"unsigned":{"transaction_id":id}})
    }

    fn sent(id: &str) -> Value {
        json!({"type":"com.beeper.message_send_status","event_id":format!("{id} status"),"sender":"@bot:x","origin_server_ts":now() - 1000,
            "content":{"m.relates_to":{"rel_type":"m.reference","event_id":id},"status":"SUCCESS"}})
    }

    fn corvy() -> (tempfile::TempDir, PathBuf) {
        let data = tempfile::tempdir().unwrap();
        for b in ["signal", "whatsapp"] {
            fs::create_dir_all(data.path().join("bridges").join(b)).unwrap();
        }
        let index = data.path().join("index.sqlite");
        (data, index)
    }

    #[test]
    fn a_bridge_sends_what_it_has_before_it_is_ended_and_gets_nothing_new() {
        let (data, index) = corvy();
        let free = |network: &str| at_the_bridge(data.path(), network, For::All).unwrap().is_some();
        comes(&index, json!([message("$1"), sent("$1")]));
        // This one is being handed over just now.
        let hands_over = at_the_bridge(data.path(), "signal", For::All).unwrap();
        thread::scope(|t| {
            let ends = t.spawn(|| hold_up(&["signal"], &|_| true, data.path(), &index, ME, Duration::from_secs(60)));
            thread::sleep(Duration::from_millis(1300));
            drop(hands_over);
            comes(&index, json!([message("$2")]));
            thread::sleep(Duration::from_millis(1300));
            assert!(!ends.is_finished(), "it is still on its way");
            assert!(!free("signal"), "nothing new");
            assert!(free("whatsapp"));
            comes(&index, json!([sent("$2")]));
            let held = ends.join().unwrap();
            assert!(!free("signal"), "until it has ended");
            drop(held);
            assert!(free("signal"));
        });
    }

    #[test]
    fn what_hangs_is_not_waited_for_for_ever() {
        let (data, index) = corvy();
        comes(&index, json!([message("$1"), sent("$1"), message("$2")]));
        let _held = hold_up(&["signal"], &|_| true, data.path(), &index, ME, Duration::from_millis(1500));
        let store = Store::open(&index).unwrap();
        assert!(store.on_its_way("signal", ME).unwrap().is_empty());
        let lost: i64 = store.db.query_row("SELECT got FROM arrivals WHERE event_id = '$2'", [], |r| r.get(0)).unwrap();
        assert_eq!(lost, 0);
    }

    /// Before there is an index, or a bridge: nothing is in the way.
    #[test]
    fn where_nothing_is_nothing_waits() {
        let data = tempfile::tempdir().unwrap();
        let start = Instant::now();
        drop(hold_up(&["signal"], &|_| true, data.path(), &data.path().join("index.sqlite"), ME, Duration::from_secs(60)));
        drop(hold_up(&[], &|_| true, data.path(), &data.path().join("index.sqlite"), ME, Duration::from_secs(60)));
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(fs::read_dir(data.path()).unwrap().count(), 0);
    }
}
