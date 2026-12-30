//! New versions. Once a day, unless that is turned off, the window asks GitHub
//! which version is the newest; nothing about the user or this Mac goes along.
//! What it then loads is only put in place if it is signed with our key and is
//! the version that was announced, for this processor: the signature says nothing
//! about that, and an old version with a known hole is signed as well. While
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
    let (version, processor) = inside(&archive).map_err(|e| failed(format!("{e:#}")))?;
    if version != update.version {
        return Err(failed(format!("it is {version}, not {}", update.version)));
    }
    if processor != std::env::consts::ARCH {
        return Err(failed("it is for Macs with another processor".into()));
    }
    update.install(archive).map_err(|e| failed(e.to_string()))?;
    // The same way as when it is quit, so nothing is cut off (RunEvent::Exit).
    app.request_restart();
    Ok(())
}

/// The version of the app in a .tar.gz, and the processor it is for.
fn inside(archive: &[u8]) -> anyhow::Result<(String, &'static str)> {
    use anyhow::Context;
    use std::io::Read;
    let mut files = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    let (mut version, mut processor) = (None, None);
    for file in files.entries()? {
        let mut file = file?;
        let path = file.path()?.into_owned();
        let names: Vec<_> = path.iter().filter(|n| *n != ".").filter_map(|n| n.to_str()).collect();
        // Those of Corvy.app, not of something inside it.
        match names[..] {
            [_, "Contents", "Info.plist"] => {
                let mut text = Vec::new();
                file.read_to_end(&mut text)?;
                version = Some(version_of(&text)?);
            }
            [_, "Contents", "MacOS", _] if file.header().entry_type().is_file() => {
                let mut start = [0; 8];
                file.read_exact(&mut start)?;
                processor = Some(processor_of(start).context("its program is none for a Mac")?);
            }
            _ => {}
        }
        if let (Some(version), Some(processor)) = (&version, processor) {
            return Ok((version.clone(), processor));
        }
    }
    anyhow::bail!("there is no app in it")
}

fn version_of(plist: &[u8]) -> anyhow::Result<String> {
    use std::process::{Command, Stdio};
    let mut plutil = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(mut to) = plutil.stdin.take() {
        std::io::Write::write_all(&mut to, plist)?;
    }
    let said = plutil.wait_with_output()?;
    anyhow::ensure!(said.status.success(), "it has no version");
    Ok(String::from_utf8(said.stdout)?.trim().to_string())
}

/// What a program is for, as `std::env::consts::ARCH` calls it, from its first
/// bytes (`mach-o/loader.h`): the numbers have their smallest digits first.
fn processor_of(start: [u8; 8]) -> Option<&'static str> {
    match start {
        [0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1] => Some("aarch64"),
        [0xcf, 0xfa, 0xed, 0xfe, 0x07, 0, 0, 1] => Some("x86_64"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPLE: &[u8] = b"\xcf\xfa\xed\xfe\x0c\0\0\x01 and so on";
    const INTEL: &[u8] = b"\xcf\xfa\xed\xfe\x07\0\0\x01 and so on";

    fn plist(version: &str) -> Vec<u8> {
        format!("<plist version=\"1.0\"><dict><key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>").into()
    }

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, holds) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(holds.len() as u64);
            tar.append_data(&mut header, path, *holds).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn the_version_and_the_processor_are_those_inside_the_archive() {
        let (other, this) = (plist("9.9.9"), plist("0.2.1"));
        let app = archive(&[
            ("Corvy.app/Contents/Frameworks/X.framework/Contents/Info.plist", &other),
            ("Corvy.app/Contents/Helpers/tuwunel", INTEL),
            ("Corvy.app/Contents/MacOS/corvy", APPLE),
            ("Corvy.app/Contents/Info.plist", &this),
        ]);
        assert_eq!(inside(&app).unwrap(), ("0.2.1".into(), "aarch64"));
        let intel = archive(&[("Corvy.app/Contents/Info.plist", &this), ("Corvy.app/Contents/MacOS/corvy", INTEL)]);
        assert_eq!(inside(&intel).unwrap(), ("0.2.1".into(), "x86_64"));
        assert!(inside(&archive(&[("Corvy.app/Contents/Info.plist", &this)])).is_err());
        assert!(inside(&archive(&[("Corvy.app/Contents/Info.plist", &this), ("Corvy.app/Contents/MacOS/corvy", b"#!/bin/sh")])).is_err());
        assert!(inside(&archive(&[("Corvy.app/Contents/Resources/Info.plist", &this), ("Corvy.app/Contents/MacOS/corvy", APPLE)])).is_err());
        assert!(inside(b"no archive").is_err());
    }

    #[test]
    fn this_program_is_for_this_processor() {
        let mut start = [0; 8];
        std::io::Read::read_exact(&mut std::fs::File::open(std::env::current_exe().unwrap()).unwrap(), &mut start).unwrap();
        assert_eq!(processor_of(start), Some(std::env::consts::ARCH));
    }
}
