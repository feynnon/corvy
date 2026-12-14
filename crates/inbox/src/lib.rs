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

/// The accounts each running bridge has, from its provisioning API.
pub fn accounts(owner: &Owner) -> Value {
    let mut out = serde_json::Map::new();
    for (bridge, port) in config::BRIDGES {
        let Some(secret) = config::provisioning_secret(bridge) else { continue };
        let v = match matrix::bridge_whoami(port, &secret, &owner.user_id) {
            Ok(w) => {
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
            Err(e) => json!({ "connected": false, "note": e.to_string() }),
        };
        out.insert(bridge.to_string(), v);
    }
    Value::Object(out)
}
