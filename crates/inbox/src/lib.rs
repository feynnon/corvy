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
    describe(&w)
}

/// What a bridge says about its logins. It keeps listing one that has ended
/// (the phone removed the device, the session ran out), so that doesn't count
/// as connected: no new messages arrive.
fn describe(whoami: &Value) -> Value {
    let logins: Vec<Value> = whoami["logins"]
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
    let ended = |l: &Value| matches!(l["state"].as_str(), Some("BAD_CREDENTIALS" | "LOGGED_OUT"));
    if logins.is_empty() {
        json!({ "connected": false, "note": "bridge running, no account logged in" })
    } else if logins.iter().all(ended) {
        json!({ "connected": false, "login_ended": true, "logins": logins,
                "note": "the login has ended and no new messages arrive; the user has to connect it again" })
    } else {
        json!({ "connected": true, "logins": logins })
    }
}

/// Networks whose login has ended since the last call. `state` holds the ones
/// already reported, so each is reported once; connecting again resets it.
pub fn newly_ended(accounts: &Value, store: &Store) -> anyhow::Result<Vec<String>> {
    let mut found = vec![];
    for (network, a) in accounts.as_object().into_iter().flatten() {
        let key = format!("login_ended:{network}");
        let reported = store.get_state(&key)?.as_deref() == Some("1");
        if a["login_ended"] == true && !reported {
            store.set_state(&key, "1")?;
            found.push(network.clone());
        } else if a["connected"] == true && reported {
            store.set_state(&key, "")?;
        }
    }
    Ok(found)
}

/// Checks the logins every five minutes and shows a macOS notification when
/// one has ended: the bridges only stop delivering, without a word.
pub fn watch_logins() {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(300));
        let Ok(owner) = Owner::load() else { continue };
        let ended = Store::open(&config::index_path()).and_then(|s| newly_ended(&accounts(&owner), &s));
        match ended {
            Ok(networks) => networks.iter().for_each(|n| notify_ended(n)),
            Err(e) => eprintln!("checking the logins failed: {e:#}"),
        }
    }
}

fn notify_ended(network: &str) {
    let name = match network {
        "whatsapp" => "WhatsApp",
        "linkedin" => "LinkedIn",
        "facebook" => "Messenger",
        "instagram" => "Instagram",
        "signal" => "Signal",
        "telegram" => "Telegram",
        other => other,
    };
    eprintln!("the {network} login has ended");
    // The text goes in as arguments, never as part of the script.
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run a", "-e", "display notification (item 2 of a) with title (item 1 of a)", "-e", "end run"])
        .arg(format!("{name} is logged out"))
        .arg("New messages no longer arrive. Open local-inbox and connect it again.")
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ended_login_is_not_connected_and_reported_once() {
        let whoami = |state: &str| json!({ "logins": [{ "name": "x", "state": { "state_event": state } }] });
        assert_eq!(describe(&whoami("CONNECTED"))["connected"], true);
        assert_eq!(describe(&whoami("TRANSIENT_DISCONNECT"))["connected"], true);
        assert_eq!(describe(&json!({ "logins": [] }))["login_ended"], Value::Null);
        for s in ["BAD_CREDENTIALS", "LOGGED_OUT"] {
            assert_eq!(describe(&whoami(s))["connected"], false);
        }

        let dir = std::env::temp_dir().join(format!("local-inbox-ended-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("index.sqlite")).unwrap();
        let ended = json!({ "whatsapp": describe(&whoami("BAD_CREDENTIALS")), "signal": { "connected": null } });
        let fine = json!({ "whatsapp": describe(&whoami("CONNECTED")) });
        assert_eq!(newly_ended(&fine, &store).unwrap(), Vec::<String>::new());
        assert_eq!(newly_ended(&ended, &store).unwrap(), ["whatsapp"]);
        assert_eq!(newly_ended(&ended, &store).unwrap(), Vec::<String>::new());
        newly_ended(&fine, &store).unwrap();
        assert_eq!(newly_ended(&ended, &store).unwrap(), ["whatsapp"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
