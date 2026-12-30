//! The voice messages the user records (recorder.rs listens). From its first moment
//! a recording is a file in the reply field like any other (attach.rs): it can be
//! sent before it is ready, even before it has ended, and then goes as soon as it
//! is. What is different: nobody has it anywhere else, so it outlasts a restart.
//!
//! Each lies in a folder of its own, `recordings/ID` in the data folder, only for
//! the user to read, until it is sent or thrown away: `sound.wav`, `ready` (what
//! will be sent) and `about.json`. While that says `"seconds":null` it is being
//! recorded, or Corvy went down in the middle of it. Without that file nobody
//! wants it any more, and the next start clears it away.

use anyhow::{anyhow, ensure, Context, Result};
use inbox::config;
use inbox::files::Ready;
use inbox::sound;
use inbox::store::Store;
use inbox::voice::{Way, SHORTEST};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::Manager;

use crate::{attach, err, outbox, recorder, Res};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct About {
    chat_id: String,
    seconds: Option<f64>,
}

#[derive(Debug, Clone)]
struct Recording {
    id: String,
    about: About,
}

#[cfg(not(test))]
fn all() -> PathBuf {
    config::data_dir().join("recordings")
}

/// Never the user's own: a folder for each test.
#[cfg(test)]
fn all() -> PathBuf {
    thread_local!(static FOLDER: tempfile::TempDir = tempfile::tempdir().unwrap());
    FOLDER.with(|folder| folder.path().join("recordings"))
}

impl Recording {
    fn begin(chat_id: &str) -> Result<Recording> {
        let id = format!("v{:x}", jiff::Timestamp::now().as_microsecond());
        let recording = Recording { id, about: About { chat_id: chat_id.into(), seconds: None } };
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(recording.folder())?;
        recording.save()?;
        Ok(recording)
    }

    fn folder(&self) -> PathBuf {
        all().join(&self.id)
    }

    fn sound(&self) -> PathBuf {
        self.folder().join("sound.wav")
    }

    fn save(&self) -> Result<()> {
        let (new, path) = (self.folder().join("about.tmp"), self.folder().join("about.json"));
        let _ = std::fs::remove_file(&new);
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?.write_all(&serde_json::to_vec(&self.about)?)?;
        Ok(std::fs::rename(new, path)?)
    }

    fn load(id: String) -> Result<Recording> {
        let about = std::fs::read(all().join(&id).join("about.json"))?;
        Ok(Recording { about: serde_json::from_slice(&about)?, id })
    }

    /// Nothing listens any more, and its sound is whole. Whoever needs it first
    /// sees to that: the window, or the message it goes with.
    fn finish(self) -> Result<Recording> {
        static TURN: Mutex<()> = Mutex::new(());
        let _turn = TURN.lock().unwrap_or_else(|broken| broken.into_inner());
        let mut now = Recording::load(self.id)?;
        if now.about.seconds.is_none() {
            recorder::stop_only(&now.id);
            now.about.seconds = Some(match sound::mend(&now.sound()) {
                Ok(()) => sound::measure(&now.sound())?.0,
                Err(_) => 0.0, // not even its head was written
            });
            now.save()?;
        }
        Ok(now)
    }

    /// Else it was a slip of the finger.
    fn meant(&self) -> bool {
        self.about.seconds >= Some(SHORTEST)
    }

    /// How it looks in the reply field. If it can't be sent it waits all the same,
    /// with the reason (`trouble`): it can still be heard, and thrown away. The
    /// window plays what was recorded, not what it became.
    fn card(&self, ready: Result<Ready, String>) -> Value {
        let mut card = json!({ "id": self.id, "name": "Voice message", "looks": "voice", "type": "audio/wav", "words": 0,
            "duration": self.about.seconds.map(|s| (s * 1000.0).round()) });
        match ready {
            Ok(ready) => card["size"] = json!(ready.size),
            Err(why) => card["trouble"] = json!(why),
        }
        card
    }
}

/// Makes the voice message out of the recording in this folder.
pub fn ready(chat: &str, folder: &Path) -> Result<Ready> {
    let id = folder.file_name().and_then(|name| name.to_str()).context("a folder without a name")?;
    let recording = Recording::load(id.into())?.finish()?;
    ensure!(recording.meant(), "It was too short to keep.");
    let store = Store::open_read(&config::index_path())?;
    way(&store, chat)?.ready(&recording.sound(), folder).map_err(|e| anyhow!("The voice message can’t be made ready: {e:#}."))
}

/// Whether the recording in this folder isn't sent yet.
pub fn waits(folder: &Path) -> bool {
    folder.join("about.json").exists()
}

/// It is sent, or nobody wants it: it doesn't come back, also if Corvy ends
/// before its folder is gone.
pub fn done(folder: &Path) {
    let _ = std::fs::remove_file(folder.join("about.json"));
}

/// At the start: what was recorded and didn't go before Corvy last ended. It is
/// in its chat's reply field, or on its way (outbox.rs).
pub fn restore() {
    for folder in std::fs::read_dir(all()).into_iter().flatten().flatten().filter(|f| !waits(&f.path())) {
        let _ = std::fs::remove_dir_all(folder.path());
    }
    left();
}

/// The recordings that wait, whole, and known to attach.rs.
fn left() -> Vec<Recording> {
    let all = recordings().into_iter().filter_map(|r| r.finish().ok());
    let (meant, slips): (Vec<_>, Vec<_>) = all.partition(Recording::meant);
    meant.iter().chain(&slips).for_each(|r| attach::recorded(&r.id, &r.about.chat_id, r.folder()));
    slips.iter().for_each(|r| attach::remove(&r.id, Duration::ZERO));
    meant
}

fn way(store: &Store, chat: &str) -> Result<Way> {
    Way::of(store, chat)?.context("This chat takes no voice messages.")
}

/// Every recording there is, the oldest first.
fn recordings() -> Vec<Recording> {
    let folders = std::fs::read_dir(all()).into_iter().flatten().flatten();
    let mut found: Vec<Recording> = folders.filter_map(|f| Recording::load(f.file_name().into_string().ok()?).ok()).collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// What the window says in its own words.
const NO_PERMISSION: &str = "no-permission";

/// Starts a recording for this chat and returns its number. The first time, macOS
/// asks the user whether Corvy may listen, and this waits for the answer.
#[tauri::command]
pub async fn record(app: tauri::AppHandle, chat_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = Store::open_read(&config::index_path()).map_err(err)?;
        let way = way(&store, &chat_id).map_err(err)?;
        if !recorder::allowed() {
            return Err(NO_PERMISSION.into());
        }
        // Closed while macOS asked: nothing listens behind the user's back.
        if !app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) {
            return Err("The window was closed, so nothing was recorded.".into());
        }
        let recording = Recording::begin(&chat_id).map_err(|e| format!("The recording can’t be kept: {e:#}."))?;
        if let Err(e) = recorder::start(app, &recording.id, &recording.sound(), way.longest) {
            let _ = std::fs::remove_dir_all(recording.folder());
            return Err(e);
        }
        // macOS made the file; its folder already kept others out.
        let _ = std::fs::set_permissions(recording.sound(), std::fs::Permissions::from_mode(0o600));
        attach::recorded(&recording.id, &chat_id, recording.folder());
        Ok(recording.id)
    })
    .await
    .map_err(err)?
}

/// Ends it and returns its card. Null if it was too short to be meant.
#[tauri::command]
pub async fn recorded(app: tauri::AppHandle, id: String) -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        let found = recordings().into_iter().find(|r| r.id == id).context("The recording is gone.").map_err(err)?;
        let done = found.finish().map_err(|e| format!("The recording can’t be read: {e:#}."))?;
        if !done.meant() {
            attach::remove(&id, Duration::ZERO);
            return Ok(Value::Null);
        }
        Ok(done.card(attach::ready(&app, &done.about.chat_id, &id)))
    })
    .await
    .map_err(err)?
}

/// What waits in the reply fields since before the window was there: before Corvy
/// last ended, or before the page was loaded anew. Then nothing shows that it
/// still listens, so it stops.
#[tauri::command]
pub async fn recordings_left(app: tauri::AppHandle) -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        if outbox::tested() && config::moved("LOCAL_INBOX_DATA").is_none() {
            return Ok(json!([])); // they belong to the Corvy that runs
        }
        recorder::stop();
        let left = left().into_iter().filter(|r| !attach::goes(&r.id));
        Ok(left.map(|r| json!({ "chat_id": r.about.chat_id, "card": r.card(attach::ready(&app, &r.about.chat_id, &r.id)) })).collect())
    })
    .await
    .map_err(err)?
}

/// The user doesn't want it. For a moment that can be taken back (`back`), but if
/// Corvy ends meanwhile it is gone.
#[tauri::command(async)]
pub fn discard(id: String, back: bool) {
    let Some(folder) = attach::sound(&id).and_then(|sound| Some(sound.parent()?.to_path_buf())) else { return };
    let (kept, off) = (folder.join("about.json"), folder.join("discarded.json"));
    let _ = if back { std::fs::rename(off, kept) } else { std::fs::rename(kept, off) };
}

/// Where the user can allow the microphone.
#[tauri::command(async)]
pub fn microphone_settings() -> Res {
    crate::open(&["x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"], "System Settings could not be opened")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(path: PathBuf) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_recording_is_there_until_it_is_sent_or_thrown_away() {
        let record = |seconds: f64| {
            let r = Recording::begin("!a:x").unwrap();
            std::fs::write(r.sound(), sound::wav(&vec![0.1; (seconds * sound::RATE as f64) as usize])).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
            r
        };
        let (one, slip, cut) = (record(1.0), record(0.3), record(2.0));
        assert_eq!((mode(all()), mode(one.folder()), mode(one.folder().join("about.json"))), (0o700, 0o700, 0o600));
        assert!(std::fs::read_to_string(one.folder().join("about.json")).unwrap().contains(r#""seconds":null"#), "swapping the app waits for that");

        assert_eq!(one.clone().finish().unwrap().about.seconds, Some(1.0));
        assert!(ready("!a:x", &slip.folder()).unwrap_err().to_string().contains("too short"));
        // Corvy went down while this one was recorded: its head says nothing.
        let mut bytes = std::fs::read(cut.sound()).unwrap();
        bytes[40..44].fill(0);
        std::fs::write(cut.sound(), bytes).unwrap();
        restore();
        assert!(!slip.folder().exists(), "a slip of the finger is nothing");
        let left = left();
        assert_eq!(left.iter().map(|r| r.about.seconds).collect::<Vec<_>>(), [Some(1.0), Some(2.0)]);

        let card = left[1].card(Err("This chat takes no voice messages.".into()));
        assert_eq!((&card["looks"], &card["duration"], &card["trouble"]), (&json!("voice"), &json!(2000.0), &json!("This chat takes no voice messages.")));

        assert!(attach::sound(&cut.id).is_some_and(|f| f == cut.sound()), "it can be heard");
        assert!(attach::outlasts(&cut.id));
        discard(cut.id.clone(), false);
        assert!(!attach::outlasts(&cut.id) && cut.sound().exists(), "thrown away: gone with Corvy, but not before that");
        discard(cut.id.clone(), true);
        assert!(attach::outlasts(&cut.id));
        attach::detach(cut.id.clone());
        assert!(!cut.folder().exists() && attach::sound(&cut.id).is_none());
        // The other one goes. Its sound is still shown for a moment, but it won't
        // come back into the field.
        attach::claim("!a:x", &one.id, &one.id).unwrap();
        assert!(attach::goes(&one.id));
        attach::detach(one.id.clone());
        assert!(one.folder().exists(), "it isn't in the field any more");
        attach::give_back(&one.id);
        assert!(!attach::goes(&one.id) && attach::outlasts(&one.id), "a message that is taken back leaves it");
        attach::claim("!a:x", &one.id, &one.id).unwrap();
        attach::remove(&one.id, std::time::Duration::from_secs(60));
        assert!(attach::sound(&one.id).is_some() && !attach::outlasts(&one.id) && recordings().is_empty());
        restore();
        assert!(!one.folder().exists());
    }
}
