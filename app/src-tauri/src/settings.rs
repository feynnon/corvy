//! The settings in the window. The list of them, and what a command changed,
//! come from `inbox::settings`; the command line has the same.

use inbox::config;
use inbox::settings::{self, By, What};
use inbox::store::Store;
use inbox::terminal;
use serde_json::{json, Value};
use std::process::Command;

use crate::{err, with_reader, Res};

fn changing(f: impl FnOnce(&Store) -> anyhow::Result<()>) -> Res {
    let store = Store::open(&config::index_path()).map_err(err)?;
    f(&store).map_err(|e| format!("{e:#}"))?;
    Ok(Value::Null)
}

/// Every setting and how it is now.
#[tauri::command(async)]
pub fn settings() -> Res {
    with_reader(settings::list).map(|s| json!(s))
}

#[tauri::command(async)]
pub fn set_setting(name: String, on: bool) -> Res {
    changing(|store| settings::set(store, &What::from_key(&name)?, on, By::Window).map(|_| ()))
}

/// The user's answer to what a command changed: take it back, or leave it.
#[tauri::command(async)]
pub fn answer_change(key: String, undo: bool) -> Res {
    changing(|store| {
        let what = What::from_key(&key)?;
        if undo { settings::undo(store, &what) } else { settings::seen(store, &what) }
    })
}

/// The user has looked at the settings and closed them.
#[tauri::command(async)]
pub fn settings_seen() -> Res {
    changing(settings::page_seen)
}

/// Whether `corvy` works in a Terminal. `set_up`: does the next thing that is
/// missing for it first. Asks the user's shell, which can take seconds.
#[tauri::command(async)]
pub fn terminal_command(set_up: bool) -> Res {
    let is = if set_up { terminal::set_up() } else { terminal::state() };
    serde_json::to_value(is.map_err(|e| format!("{e:#}"))?).map_err(err)
}

/// Sokki's page, or Sokki itself. No other address can be opened from here.
#[tauri::command(async)]
pub fn show_sokki(page: bool) -> Res {
    let mut open = Command::new("/usr/bin/open");
    let done = if page { open.arg("https://sokki.org") } else { open.args(["-b", "org.sokki.app"]) }.status().map_err(err)?;
    if done.success() { Ok(Value::Null) } else { Err("Sokki could not be opened".into()) }
}
