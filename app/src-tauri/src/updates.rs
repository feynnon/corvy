//! New versions. Once a day, unless that is turned off, the window asks GitHub
//! which version is the newest; nothing about the user or this Mac goes along.
//! What it then loads is only put in place if it is signed with our key and is
//! the version that was announced: the signature says nothing about that, and an
//! old version with a known hole is signed as well. While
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
    let failed = |e: String| format!("The new version could not be installed: {e}");
    let archive = update.download(progress, || {}).await.map_err(|e| failed(e.to_string()))?;
    let inside = version_in(&archive).map_err(|e| failed(format!("{e:#}")))?;
    if inside != update.version {
        return Err(failed(format!("it is {inside}, not {}", update.version)));
    }
    update.install(archive).map_err(|e| failed(e.to_string()))?;
    // The same way as when it is quit, so nothing is cut off (RunEvent::Exit).
    app.request_restart();
    Ok(())
}

/// The version of the app in a .tar.gz.
fn version_in(archive: &[u8]) -> anyhow::Result<String> {
    use anyhow::Context;
    use std::io::Write;
    let mut files = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for file in files.entries()? {
        let mut file = file?;
        let path = file.path()?.into_owned();
        // Corvy.app/Contents/Info.plist, not that of something inside it.
        if !path.ends_with("Contents/Info.plist") || path.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count() != 3 {
            continue;
        }
        let mut plutil = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-", "-"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        let mut text = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut text)?;
        plutil.stdin.take().context("no way in")?.write_all(&text)?;
        let said = plutil.wait_with_output()?;
        anyhow::ensure!(said.status.success(), "it has no version");
        return Ok(String::from_utf8(said.stdout)?.trim().to_string());
    }
    anyhow::bail!("there is no app in it")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, version) in files {
            let text = format!("<plist version=\"1.0\"><dict><key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>");
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            tar.append_data(&mut header, path, text.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn the_version_is_the_one_inside_the_archive() {
        let app = archive(&[("Corvy.app/Contents/Frameworks/X.framework/Contents/Info.plist", "9.9.9"), ("Corvy.app/Contents/Info.plist", "0.2.1")]);
        assert_eq!(version_in(&app).unwrap(), "0.2.1");
        assert!(version_in(&archive(&[("Corvy.app/Contents/Resources/Info.plist", "0.2.1")])).is_err());
        assert!(version_in(b"no archive").is_err());
    }
}
