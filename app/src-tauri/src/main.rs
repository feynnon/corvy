//! The inbox window. It reads the same index as the MCP server and, unlike
//! the MCP server, may send: replies and read markers go to the local Matrix
//! server as the owner, and the bridges pass them on.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::time::Duration;
use tauri::{Emitter, Manager};

use inbox::config::{self, AgentAccess, Owner};
use inbox::matrix::Client;
use inbox::query::{ChatFilter, Reader};
use inbox::store::Store;

type Res = Result<Value, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn with_reader<T>(f: impl FnOnce(&Reader) -> anyhow::Result<T>) -> Result<T, String> {
    let owner = Owner::load().map_err(err)?;
    let store = Store::open_read(&config::index_path()).map_err(err)?;
    let r = Reader { store: &store, owner: owner.user_id, blocked: Default::default() };
    f(&r).map_err(err)
}

#[tauri::command]
fn list_chats(view: String, network: Option<String>, query: Option<String>) -> Res {
    let mut f = ChatFilter { limit: 200, network, query, ..Default::default() };
    match view.as_str() {
        "reply" => f.needs_reply = true,
        "unread" => f.unread_only = true,
        "official" => f.networks = ["elster", "ba", "tk", "gmail"].map(String::from).to_vec(),
        _ => {}
    }
    with_reader(|r| r.list_chats(&f))
}

#[tauri::command]
fn read_chat(chat_id: String, before: Option<i64>) -> Res {
    with_reader(|r| r.read_chat(&chat_id, 80, before, None, None))
}

#[tauri::command]
fn search(query: String) -> Res {
    with_reader(|r| r.search(&query, None, None, None, None, 50))
}

#[tauri::command]
fn status() -> Res {
    let owner = Owner::load().map_err(err)?;
    let mut s = with_reader(|r| r.stats())?;
    s["accounts"] = inbox::accounts(&owner);
    s["agent_access"] = serde_json::to_value(AgentAccess::load()).map_err(err)?;
    Ok(s)
}

#[tauri::command]
fn send(chat_id: String, text: String) -> Res {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty message".into());
    }
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let txn = format!("app{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default());
    client.send_text(&chat_id, text, &txn).map_err(err)
}

#[tauri::command]
fn mark_read(chat_id: String, event_id: String) -> Res {
    let owner = Owner::load().map_err(err)?;
    let client = Client::new(&owner.homeserver, &owner.access_token);
    client.mark_read(&chat_id, &event_id).map_err(err)
}

/// Shares (or stops sharing) a chat or a whole network with agents.
#[tauri::command]
fn set_agent_access(chat_id: Option<String>, network: Option<String>, allowed: bool) -> Res {
    let mut a = AgentAccess::load();
    let (list, key) = match (chat_id, network) {
        (Some(c), _) => (&mut a.chats, c),
        (None, Some(n)) => (&mut a.networks, n),
        _ => return Err("chat_id or network".into()),
    };
    list.retain(|x| *x != key);
    if !allowed {
        list.push(key);
    }
    a.save().map_err(err)?;
    serde_json::to_value(&a).map_err(err)
}

/// Opens the login window for a network (the `inbox login` helper).
#[tauri::command]
fn connect(bridge: String) -> Res {
    if !config::BRIDGES.iter().any(|(b, _)| *b == bridge) {
        return Err(format!("unknown network {bridge}"));
    }
    let bin = config::data_dir().join("bin/inbox");
    std::process::Command::new(bin)
        .args(["login", &bridge])
        .spawn()
        .map_err(err)?;
    Ok(json!({ "started": true }))
}

/// Tells the window when the indexer has written something new.
fn watch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last = -1i64;
        loop {
            if let Ok(store) = Store::open_read(&config::index_path()) {
                loop {
                    let v: i64 = match store.db.query_row("PRAGMA data_version", [], |r| r.get(0)) {
                        Ok(v) => v,
                        Err(_) => break,
                    };
                    if v != last {
                        if last >= 0 {
                            let _ = app.emit("index-changed", ());
                        }
                        last = v;
                    }
                    std::thread::sleep(Duration::from_millis(1000));
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_chats,
            read_chat,
            search,
            status,
            send,
            mark_read,
            set_agent_access,
            connect
        ])
        .setup(|app| {
            watch(app.handle().clone());
            if let Some(w) = app.get_webview_window("main") {
                // Tests (backstage) put the window on a hidden display before
                // it is ever shown: LOCAL_INBOX_WINDOW_AT=x,y.
                let at = std::env::var("LOCAL_INBOX_WINDOW_AT").ok().and_then(|v| {
                    let (x, y) = v.split_once(',')?;
                    Some((x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?))
                });
                if let Some((x, y)) = at {
                    let _ = w.set_position(tauri::LogicalPosition::new(x, y));
                    let _ = w.show();
                } else {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the inbox window failed to start");
}
