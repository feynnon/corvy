//! New versions. Once a day, unless that is turned off, the window asks GitHub
//! which version is the newest; nothing about the user or this Mac goes along.
//! What it then loads is only put in place if it is signed with our key. While
//! `plugins.updater.pubkey` in tauri.conf.json is empty, there is none of this.

use inbox::config::Settings;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

fn has_key(app: &AppHandle) -> bool {
    let conf = app.config().plugins.0.get("updater");
    conf.and_then(|c| c["pubkey"].as_str()).is_some_and(|key| !key.is_empty())
}

#[tauri::command]
pub fn updates(app: AppHandle) -> Value {
    json!({ "can": has_key(&app), "automatic": Settings::load().look_for_updates })
}

async fn newer(app: &AppHandle) -> Result<Option<Update>, String> {
    if !has_key(app) {
        return Err("this app was built without updates".into());
    }
    let found = app.updater().map_err(|e| e.to_string())?.check().await;
    found.map_err(|e| format!("Could not look for a new version: {e}"))
}

/// The version that is out, if it is newer than this one.
#[tauri::command]
pub async fn newest_version(app: AppHandle) -> Result<Value, String> {
    let found = newer(&app).await?;
    Ok(json!({ "version": found.map(|u| u.version), "this": app.package_info().version.to_string() }))
}

/// Loads it, puts it in the place of this app and opens it. The services
/// notice that their programs were replaced and start again by themselves.
#[tauri::command]
pub async fn update(app: AppHandle) -> Result<(), String> {
    let Some(update) = newer(&app).await? else { return Ok(()) };
    let mut have = 0;
    let progress = |more: usize, all: Option<u64>| {
        have += more;
        if let Some(all) = all.filter(|a| *a > 0) {
            let _ = app.emit("update-progress", (have as u64 * 100 / all).min(100));
        }
    };
    let done = update.download_and_install(progress, || {}).await;
    done.map_err(|e| format!("The new version could not be installed: {e}"))?;
    // The same way as when it is quit, so nothing is cut off (RunEvent::Exit).
    app.request_restart();
    Ok(())
}
