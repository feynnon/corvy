//! local-inbox: index bridged chats from a local Matrix server and read them.
#![allow(clippy::type_complexity)]

pub mod config;
pub mod login;
pub mod matrix;
pub mod mcp;
pub mod query;
pub mod store;
pub mod sync;

use serde_json::{json, Value};

use config::Owner;
use matrix::Client;
use store::Store;
use sync::Indexer;

/// Seconds after which the index counts as stale (the indexer long-polls for
/// 30 s, so a running one is never older than about that).
const STALE_AFTER: i64 = 120;

/// Runs one sync pass if no indexer has synced recently. Errors are ignored:
/// the caller then answers from what the index has.
pub fn ensure_fresh(owner: &Owner) {
    let path = config::index_path();
    let Ok(store) = Store::open(&path) else { return };
    let synced: i64 = store
        .get_state("synced_at")
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if chrono::Utc::now().timestamp() - synced < STALE_AFTER {
        return;
    }
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let ix = Indexer { store: &store, owner: owner.user_id.clone() };
    let _ = ix.round(&client, 0);
}

/// The accounts each installed bridge has, from its provisioning API. All
/// bridges are asked at once, so a slow one costs its own timeout only.
pub fn accounts(owner: &Owner) -> Value {
    let installed: Vec<(&str, u16, String)> = config::BRIDGES
        .iter()
        .filter_map(|(b, port)| Some((*b, *port, config::provisioning_secret(b)?)))
        .collect();
    let answers = std::thread::scope(|s| {
        let asked: Vec<_> = installed
            .iter()
            .map(|(b, port, secret)| (*b, s.spawn(move || account(*port, secret, &owner.user_id))))
            .collect();
        asked
            .into_iter()
            .map(|(b, t)| (b.to_string(), t.join().unwrap_or(Value::Null)))
            .collect::<serde_json::Map<_, _>>()
    });
    Value::Object(answers)
}

fn account(port: u16, secret: &str, owner: &str) -> Value {
    let w = match matrix::bridge_whoami(port, secret, owner) {
        Ok(w) => w,
        // Not the same as logged out: it may be starting, or the Mac busy.
        Err(e) => return json!({ "connected": null, "note": e.to_string() }),
    };
    let logins: Vec<Value> = w["logins"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            json!({
                "name": l["name"],
                "state": l["state"]["state_event"],
                "error": l["state"]["error"],
            })
        })
        .collect();
    if logins.is_empty() {
        json!({ "connected": false, "note": "bridge running, no account logged in" })
    } else {
        json!({ "connected": true, "logins": logins })
    }
}
