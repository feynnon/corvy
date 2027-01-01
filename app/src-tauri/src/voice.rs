//! What the user says (recorder.rs listens): voice messages, and what they dictate.
//! From its first moment a voice message is a file in the reply field like any other
//! (attach.rs): it can be sent before it is ready, even before it has ended, and then
//! goes as soon as it is. What is different: nobody has it anywhere else, so it
//! outlasts a restart.
//!
//! What is dictated is never sent. It becomes words in the reply field, and is gone
//! once they are there; until then it is kept like a voice message.
//!
//! Each lies in a folder of its own, `recordings/ID` in the data folder, only for
//! the user to read, until it is sent or thrown away: `sound.wav`, `ready` (what
//! will be sent) and `about.json`. While that says `"seconds":null` it is being
//! recorded, or Corvy went down in the middle of it. If it is called `over.json`
//! nobody wants the recording any more, and the next start clears it away, as it does
//! with one without a sound. Nothing else is a reason to throw one away: if something
//! goes wrong with it, it waits and says so; and if nobody can say which chat it was
//! for, the window offers to show it in the Finder.

use anyhow::{anyhow, ensure, Context, Result};
use inbox::config::{self, Settings};
use inbox::files::Ready;
use inbox::says::because;
use inbox::sound;
use inbox::store::Store;
use inbox::voice::{Way, SHORTEST};
use inbox::NoDictation;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::btree_map::{BTreeMap, Entry};
use std::collections::BTreeSet;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{Emitter, Manager};

use crate::{attach, err, outbox, recorder, Res};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct About {
    chat_id: String,
    seconds: Option<f64>,
    /// It is dictated: only its words are wanted.
    #[serde(default)]
    to_text: bool,
    /// It was sent, nobody knows whether it arrived, and it was taken back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    maybe: bool,
}

#[derive(Debug, Clone)]
struct Recording {
    id: String,
    about: About,
}

/// Which chat it is for, and what that is called once nobody wants the recording.
const ABOUT: &str = "about.json";
const OVER: &str = "over.json";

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
    fn begin(chat_id: &str, to_text: bool) -> Result<Recording> {
        let id = format!("v{:x}", jiff::Timestamp::now().as_microsecond());
        let recording = Recording { id, about: About { chat_id: chat_id.into(), seconds: None, to_text, maybe: false } };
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
        let (new, path) = (self.folder().join("about.tmp"), self.folder().join(ABOUT));
        let _ = std::fs::remove_file(&new);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
        file.write_all(&serde_json::to_vec(&self.about)?)?;
        inbox::drafts::before_its_name(&file)?;
        Ok(std::fs::rename(new, path)?)
    }

    fn load(id: String) -> Result<Recording> {
        let about = std::fs::read(all().join(&id).join(ABOUT))?;
        Ok(Recording { about: serde_json::from_slice(&about)?, id })
    }

    /// Nothing listens any more, and its sound is whole. Whoever needs it first
    /// sees to that: the window, or the message it goes with. If that fails it is
    /// as it was, and the next one tries again.
    fn finish(&mut self) -> Result<()> {
        recorder::stop_only(&self.id);
        let _turn = my_turn();
        self.about = Recording::load(self.id.clone())?.about;
        if self.about.seconds.is_none() {
            self.about.seconds = Some(length(&self.sound())?);
            // On a full disk, say. Then it is measured again the next time.
            if let Err(e) = self.save() {
                eprintln!("the length of a recording can't be written down: {e:#}");
            }
        }
        Ok(())
    }

    /// Else it was a slip of the finger. One that can't be read now isn't one.
    fn meant(&self) -> bool {
        self.about.seconds.is_none_or(|seconds| seconds >= SHORTEST)
    }

    /// How it looks in the reply field. The window plays what was recorded, not
    /// what it became.
    fn card(&self) -> Value {
        let mut card = json!({ "id": self.id, "name": "Voice message", "looks": "voice", "type": "audio/wav", "words": 0 });
        if let Some(seconds) = self.about.seconds {
            card["duration"] = json!((seconds * 1000.0).round());
        }
        card
    }

    /// If it can't be sent it waits all the same, with the reason (`trouble`): it
    /// can still be heard, thrown away, and tried again.
    fn made(&self, ready: Result<Ready, String>) -> Value {
        let mut card = self.card();
        match ready {
            Ok(ready) => card["size"] = json!(ready.size),
            Err(why) => card["trouble"] = json!(why),
        }
        card
    }
}

/// In seconds, once the file is whole.
fn length(sound: &Path) -> Result<f64> {
    Ok(if sound::mend(sound)? { sound::measure(sound)?.0 } else { 0.0 })
}

/// What is thrown away must not be written down again by who still measures it.
fn my_turn() -> MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    ONE_AT_A_TIME.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Makes the voice message out of the recording in this folder.
pub fn ready(chat: &str, folder: &Path) -> Result<Ready> {
    let id = folder.file_name().and_then(|name| name.to_str()).context("a folder without a name")?;
    let mut recording = Recording::load(id.into())?;
    ensure!(!recording.about.to_text, "What you dictate isn’t sent.");
    recording.finish().map_err(|e| anyhow!("The recording can’t be read: {e:#}."))?;
    ensure!(recording.meant(), "It was too short to keep.");
    let store = Store::open_read(&config::index_path())?;
    way(&store, chat)?.ready(&recording.sound(), folder).map_err(|e| anyhow!("The voice message can’t be made ready: {e:#}."))
}

/// Whether the recording in this folder isn't sent yet, nor thrown away.
pub fn waits(folder: &Path) -> bool {
    folder.exists() && !folder.join(OVER).exists()
}

/// It is sent, or nobody wants it: it doesn't come back, also if Corvy ends
/// before its folder is gone.
pub fn done(folder: &Path) {
    let over = folder.join(OVER);
    let _ = std::fs::rename(folder.join(ABOUT), &over).or_else(|_| std::fs::File::create_new(over).map(drop));
}

/// Those whose message may have gone. On a full disk that can't be written down, and
/// is known only as long as Corvy runs. Nor can the queue be written then: after a
/// restart it is still in there, as one that may have gone.
static MAYBE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn maybe() -> MutexGuard<'static, BTreeSet<String>> {
    MAYBE.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Its message has gone, or it may have and was taken back: then the next one with
/// this recording may be the second try, also after a restart.
pub fn note(id: &str, went: bool) {
    if went {
        return done(&all().join(id));
    }
    maybe().insert(id.into());
    let _turn = my_turn();
    let noted = Recording::load(id.into()).and_then(|mut one| { one.about.maybe = true; one.save() });
    if let Err(e) = noted {
        eprintln!("what became of a recording can't be written down: {e:#}");
    }
}

pub fn may_have_gone(id: &str) -> bool {
    maybe().contains(id) || Recording::load(id.into()).is_ok_and(|one| one.about.maybe)
}

/// Its sound goes first: if Corvy ends in the middle, the rest is nothing.
pub fn clear(folder: &Path) {
    let _ = std::fs::remove_file(folder.join("sound.wav"));
    let _ = std::fs::remove_dir_all(folder);
}

/// At the start: what was recorded and didn't go before Corvy last ended. It is
/// in its chat's reply field, or on its way (outbox.rs). `went`: whether the message of
/// this recording has gone since, sent by another of Corvy's programs.
pub fn restore(went: impl Fn(&str) -> bool) {
    let number = |folder: &PathBuf| folder.file_name().and_then(|name| name.to_str()).is_some_and(&went);
    folders().filter(|folder| waits(folder)).filter(number).for_each(|folder| done(&folder));
    let nothing = |folder: &PathBuf| match waits(folder) {
        true => is_lost(folder) && length(&folder.join("sound.wav")).is_ok_and(|seconds| seconds < SHORTEST),
        false => true,
    };
    folders().filter(nothing).for_each(|folder| clear(&folder));
    left();
}

/// Nobody can say any more which chat it was for.
fn is_lost(folder: &Path) -> bool {
    waits(folder) && folder.file_name().and_then(|name| name.to_str()).is_none_or(|id| Recording::load(id.into()).is_err())
}

/// The sounds of those, to be shown in the Finder.
fn lost() -> Vec<PathBuf> {
    folders().filter(|folder| is_lost(folder)).map(|folder| folder.join("sound.wav")).filter(|sound| sound.exists()).collect()
}

fn folders() -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(all()).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.is_dir())
}

/// The recordings that wait, whole, and known to attach.rs.
fn left() -> Vec<Recording> {
    let mut all = recordings();
    for one in &mut all {
        if let Err(e) = one.finish() {
            eprintln!("a recording can't be read now: {e:#}");
        }
    }
    let (meant, slips): (Vec<_>, Vec<_>) = all.into_iter().partition(Recording::meant);
    meant.iter().chain(&slips).for_each(|r| attach::recorded(&r.id, &r.about.chat_id, r.folder()));
    slips.iter().for_each(|r| attach::remove(&r.id, Duration::ZERO));
    meant
}

fn way(store: &Store, chat: &str) -> Result<Way> {
    Way::of(store, chat)?.context("This chat takes no voice messages.")
}

/// Every recording there is, the oldest first.
fn recordings() -> Vec<Recording> {
    let mut found: Vec<Recording> = folders().filter_map(|f| Recording::load(f.file_name()?.to_str()?.into()).ok()).collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// What the window says in its own words.
const NO_MICROPHONE: &str = "no-microphone";
const NO_MODEL: &str = "no-model";

/// The longest that can be dictated, in seconds. It is written down as a whole.
const DICTATED: u32 = 600;

fn why_not(why: NoDictation) -> String {
    match why {
        NoDictation::Off => NO_MODEL.into(),
        NoDictation::Because(why) => why,
    }
}

/// How long a recording for this chat may be, or why there can't be one now.
fn longest(store: &Store, chat: &str, to_text: bool) -> Result<u32, String> {
    if to_text {
        return inbox::can_dictate(store).map(|()| DICTATED).map_err(why_not);
    }
    if !Settings::load().record_voice {
        return Err(because("recording-failed", "it is turned off in the settings"));
    }
    way(store, chat).map(|way| way.longest).map_err(err)
}

/// How often the window went away.
static AWAY: AtomicU64 = AtomicU64::new(0);
/// Each press of the button by its name, and whether it still counts.
static PRESSES: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());

fn presses() -> MutexGuard<'static, BTreeMap<String, bool>> {
    PRESSES.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// The window goes away, or its page: nothing listens where nobody sees it, also
/// if it is only about to. What was recorded waits in its chat.
pub fn out_of_sight() {
    AWAY.fetch_add(1, Ordering::Relaxed);
}

/// The user thought better of it before Corvy listened. This may even be heard
/// before the press itself is.
#[tauri::command(async)]
pub fn never_mind(press: String) {
    presses().insert(press, false);
}

/// Whether the user still wants what they pressed the button for. Each press
/// counts once: if the page is loaded anew while it waits for the answer, Tauri
/// calls the command again, and nobody would see that recording.
fn wanted(press: String) -> impl Fn() -> bool + Clone {
    let away = AWAY.load(Ordering::Relaxed);
    let new = match presses().entry(press.clone()) {
        Entry::Vacant(first) => *first.insert(true),
        Entry::Occupied(_) => false,
    };
    move || new && AWAY.load(Ordering::Relaxed) == away && presses().get(&press) == Some(&true)
}

/// Starts a recording for this chat and returns its number. The first time, macOS
/// asks the user whether Corvy may listen, and this waits for the answer. `to_text`:
/// only its words are wanted.
#[tauri::command]
pub async fn record(app: tauri::AppHandle, chat_id: String, press: String, to_text: bool) -> Result<String, String> {
    let wanted = wanted(press);
    tauri::async_runtime::spawn_blocking(move || {
        let store = Store::open_read(&config::index_path()).map_err(err)?;
        let longest = longest(&store, &chat_id, to_text)?;
        let source = recorder::Source::now()?;
        if !source.allowed() {
            return Err(NO_MICROPHONE.into());
        }
        // Closed while macOS asked: nothing listens behind the user's back.
        if !wanted() || !app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) {
            return Err(recorder::NOT_WANTED.into());
        }
        let recording = Recording::begin(&chat_id, to_text).map_err(|e| because("recording-failed", format!("{e:#}")))?;
        let tell = move |what| { let _ = app.emit("recording", what); };
        if let Err(e) = recorder::start(source, &recording.id, &recording.sound(), longest, wanted, tell) {
            clear(&recording.folder());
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

/// Ends it, makes the voice message and returns its card. Null if it was too
/// short to be meant.
#[tauri::command]
pub async fn recorded(app: tauri::AppHandle, id: String) -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        recorder::stop_only(&id); // whatever else is wrong with it
        let mut found = recordings().into_iter().find(|r| r.id == id).context("recording-gone").map_err(err)?;
        let _ = found.finish(); // if it can't be read, it can't be made ready either, and that is said
        if !found.meant() {
            attach::remove(&id, Duration::ZERO);
            return Ok(Value::Null);
        }
        Ok(found.made(attach::ready(&app, &found.about.chat_id, &id)))
    })
    .await
    .map_err(err)?
}

/// Ends what is being dictated and returns its words, or null if it was too short to
/// be meant. The sound stays until the window has the words where they belong, and
/// says so (`detach`).
#[tauri::command]
pub async fn write_down(id: String) -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        recorder::stop_only(&id); // at once, whoever is before it
        in_turn(&id, || words(&id, inbox::write_down_dictated))
    })
    .await
    .map_err(err)?
}

fn words(id: &str, listen: impl FnOnce(&Path) -> Result<String, NoDictation>) -> Res {
    let mut found = recordings().into_iter().find(|r| r.id == id).context("recording-gone").map_err(err)?;
    let whole = found.finish();
    if !found.meant() {
        attach::remove(id, Duration::ZERO);
        return Ok(Value::Null);
    }
    whole.map_err(|e| because("not-written-down", format!("{e:#}")))?;
    listen(&found.sound()).map(Value::from).map_err(why_not)
}

/// What was said first is written down first: so its words are in the field first. A
/// number tells when it began.
fn in_turn<T>(id: &str, work: impl FnOnce() -> T) -> T {
    static WAITING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    static NEXT: Condvar = Condvar::new();
    let all = || WAITING.lock().unwrap_or_else(|broken| broken.into_inner());
    struct Turn<'a>(&'a str);
    impl Drop for Turn<'_> {
        fn drop(&mut self) {
            WAITING.lock().unwrap_or_else(|broken| broken.into_inner()).remove(self.0);
            NEXT.notify_all();
        }
    }
    all().insert(id.into());
    let _turn = Turn(id);
    drop(NEXT.wait_while(all(), |all| all.first().is_some_and(|first| first != id)));
    work()
}

/// What waits in the reply fields since before the window was there: before Corvy
/// last ended, or before the page was loaded anew. Then nothing shows that it
/// still listens, so it stops. They aren't made ready yet: that may take long.
/// `lost`: how many there are of which nobody knows the chat.
#[tauri::command]
pub async fn recordings_left() -> Res {
    tauri::async_runtime::spawn_blocking(move || {
        if outbox::tested() && config::moved("LOCAL_INBOX_DATA").is_none() {
            return Ok(json!({ "waiting": [], "lost": 0 })); // they belong to the Corvy that runs
        }
        recorder::stop();
        let waiting: Vec<Value> = left().into_iter().filter(|r| !attach::goes(&r.id)).map(|r| json!({ "chat_id": r.about.chat_id, "to_text": r.about.to_text, "card": r.card() })).collect();
        Ok(json!({ "waiting": waiting, "lost": lost().len() }))
    })
    .await
    .map_err(err)?
}

/// The user doesn't want it, also while it is still being recorded. For a moment
/// that can be taken back (`back`), but if Corvy ends meanwhile it is gone.
#[tauri::command(async)]
pub fn discard(id: String, back: bool) {
    let Some(folder) = attach::sound(&id).and_then(|sound| Some(sound.parent()?.to_path_buf())) else { return };
    let _turn = my_turn();
    if back {
        let _ = std::fs::rename(folder.join(OVER), folder.join(ABOUT));
        return;
    }
    done(&folder);
    // What you send next doesn't wait for the microphone. It may outlast the folder.
    std::thread::spawn(move || {
        recorder::stop_only(&id);
        if attach::sound(&id).is_none() {
            clear(&folder);
        }
    });
}

/// Shows the recordings nobody knows the chat of, so that the user can hear them,
/// put them into a chat, or throw them away.
#[tauri::command(async)]
pub fn show_lost() -> Res {
    let sounds = lost();
    let what: Vec<&str> = std::iter::once("-R").chain(sounds.iter().filter_map(|sound| sound.to_str())).collect();
    crate::open(&what, "The recordings could not be shown")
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

    fn record(seconds: f64) -> Recording {
        let r = Recording::begin("!a:x", false).unwrap();
        std::fs::write(r.sound(), sound::wav(&vec![0.1; (seconds * sound::RATE as f64) as usize])).unwrap();
        std::thread::sleep(Duration::from_millis(1));
        r
    }

    fn dictate(seconds: f64) -> Recording {
        let mut r = record(seconds);
        r.about.to_text = true;
        r.save().unwrap();
        attach::recorded(&r.id, "!a:x", r.folder());
        r
    }

    fn may(path: PathBuf, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// The disk is full, or it can't be read for a moment.
    #[test]
    fn whatever_goes_wrong_a_recording_waits_and_can_be_tried_again() {
        let (full, away, empty) = (record(2.0), record(2.0), record(2.0));
        may(full.folder(), 0o500); // nothing can be written there
        may(away.sound(), 0o000);
        std::fs::write(empty.sound(), []).unwrap();
        restore(|_| false);
        assert!(!empty.folder().exists(), "nothing was heard");
        assert!([&full, &away].iter().all(|r| attach::sound(&r.id).is_some() && attach::outlasts(&r.id)));
        let left = left();
        assert_eq!(left.iter().map(|r| r.about.seconds).collect::<Vec<_>>(), [Some(2.0), None]);
        assert_eq!((left[0].card()["duration"].clone(), left[1].card().get("duration")), (json!(2000.0), None), "the window goes by what it knows");
        let why = ready("!a:x", &away.folder()).unwrap_err().to_string();
        assert!(why.starts_with("The recording can’t be read: ") && why.ends_with('.'), "{why}");
        // Later it goes.
        may(full.folder(), 0o700);
        may(away.sound(), 0o600);
        restore(|_| false);
        assert!(recordings().iter().all(|r| r.about.seconds == Some(2.0)) && recordings().len() == 2);
        for r in [full, away] {
            attach::detach(r.id);
        }
    }

    /// Corvy may end before the queue can say it a second time.
    #[test]
    fn what_became_of_its_message_is_known_after_a_restart() {
        let (taken_back, sent) = (record(2.0), record(2.0));
        restore(|_| false);
        assert!(!may_have_gone(&taken_back.id));
        note(&taken_back.id, false);
        note(&sent.id, true);
        maybe().remove(&taken_back.id); // Corvy ended, and began anew
        restore(|_| false);
        assert_eq!(recordings().iter().map(|r| &r.id).collect::<Vec<_>>(), [&taken_back.id], "what was sent doesn't come back");
        assert!(may_have_gone(&taken_back.id));
        assert_eq!(recordings()[0].about.seconds, Some(2.0), "and the rest of what is known about it stays");
        // It can't be written down beside this one, but Corvy still knows it.
        let full = record(2.0);
        may(full.folder(), 0o500);
        note(&full.id, false);
        may(full.folder(), 0o700);
        assert!(may_have_gone(&full.id) && !Recording::load(full.id.clone()).unwrap().about.maybe);
        for r in [taken_back, sent, full] {
            attach::detach(r.id);
        }
    }

    /// The window was closed, and the program that always runs has sent it.
    #[test]
    fn what_another_program_has_sent_does_not_come_back() {
        let (sent, waits) = (record(2.0), record(2.0));
        restore(|id| id == sent.id);
        assert!(!sent.folder().exists() && !attach::outlasts(&sent.id));
        assert_eq!(recordings().iter().map(|r| &r.id).collect::<Vec<_>>(), [&waits.id]);
        attach::detach(waits.id);
    }

    /// What says which chat it was for is empty, cut off or gone.
    #[test]
    fn a_recording_nobody_knows_the_chat_of_is_kept_and_shown() {
        let broken = |seconds, about: Option<&str>| {
            let r = record(seconds);
            match about {
                Some(about) => std::fs::write(r.folder().join(ABOUT), about).unwrap(),
                None => std::fs::remove_file(r.folder().join(ABOUT)).unwrap(),
            }
            r
        };
        let all_of_it = [broken(60.0, Some("")), broken(60.0, Some(r#"{"chat_id":"!a:x","sec"#)), broken(60.0, None)];
        let (slip, none, sent) = (broken(0.3, None), broken(2.0, None), broken(2.0, None));
        std::fs::remove_file(none.sound()).unwrap();
        done(&sent.folder());
        // Corvy went down while it was recorded: the Finder's player needs its head.
        let mut bytes = std::fs::read(all_of_it[0].sound()).unwrap();
        bytes[40..44].fill(0);
        std::fs::write(all_of_it[0].sound(), bytes).unwrap();
        std::fs::write(all().join(".DS_Store"), []).unwrap(); // whoever looks there leaves one
        restore(|_| false);
        assert_eq!(lost().iter().collect::<std::collections::BTreeSet<_>>(), all_of_it.iter().map(Recording::sound).collect::<Vec<_>>().iter().collect());
        assert!(all_of_it.iter().all(|r| sound::measure(&r.sound()).unwrap().0 == 60.0));
        assert!([&slip, &none, &sent].iter().all(|r| !r.folder().exists()), "nothing to hear, or not wanted");
        assert!(recordings().is_empty());
        // Thrown away in the Finder, it isn't spoken of any more.
        std::fs::remove_file(all_of_it[0].sound()).unwrap();
        restore(|_| false);
        assert!(lost().len() == 2 && !all_of_it[0].folder().exists());
    }

    /// The sound stays until the window says that the words are in the field, also over a
    /// restart, and whatever goes wrong; and it can't be sent.
    #[test]
    fn what_is_dictated_becomes_words_and_waits_until_they_are_there() {
        let (one, slip) = (dictate(2.0), dictate(0.3));
        assert_eq!(words(&slip.id, |_| panic!("nobody has to listen to that")), Ok(Value::Null));
        assert!(!slip.folder().exists());
        assert_eq!(words(&one.id, |_| Err(NoDictation::Because("sokki-failed".into()))), Err("sokki-failed".into()));
        assert_eq!(words(&one.id, |sound| Ok(format!("{:.0} seconds", sound::measure(sound).unwrap().0))), Ok(json!("2 seconds")));
        assert!(ready("!a:x", &one.folder()).unwrap_err().to_string().contains("isn’t sent"));
        restore(|_| false);
        assert!(left().iter().any(|r| r.id == one.id && r.about.to_text), "until then it isn't gone");
        attach::detach(one.id.clone());
        assert!(!one.folder().exists());
        assert_eq!(words(&one.id, |_| Ok(String::new())), Err("recording-gone".into()));
        // One from before there was dictating.
        assert!(!serde_json::from_str::<About>(r#"{"chat_id":"!a:x","seconds":2.0}"#).unwrap().to_text);
    }

    #[test]
    fn what_was_said_first_is_written_down_first() {
        let done = Mutex::new(vec![]);
        std::thread::scope(|s| {
            let work = |id, ms| { let done = &done; move || in_turn(id, || { std::thread::sleep(Duration::from_millis(ms)); done.lock().unwrap().push(id) }) };
            for (id, ms) in [("v1", 300), ("v3", 0), ("v2", 50)] {
                s.spawn(work(id, ms));
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        assert_eq!(*done.lock().unwrap(), ["v1", "v2", "v3"]);
    }

    /// Esc, and Corvy ends in the same moment: it is gone, though nobody has
    /// measured it yet, let alone made a message of it.
    #[test]
    fn what_is_discarded_is_gone_at_once() {
        let one = record(2.0);
        attach::recorded(&one.id, "!a:x", one.folder());
        discard(one.id.clone(), false);
        assert!(recordings().is_empty() && !attach::outlasts(&one.id));
        // Who is still at it doesn't bring it back.
        assert!(one.clone().finish().is_err() && recordings().is_empty());
        discard(one.id.clone(), false);
        discard(one.id.clone(), true);
        assert_eq!(recordings().len(), 1, "said twice, it can still be taken back");
        discard(one.id.clone(), false);
        restore(|_| false);
        assert!(!one.folder().exists());
        attach::detach(one.id);
    }

    #[test]
    fn a_press_counts_once_until_it_is_called_off_or_the_window_goes_away() {
        let wanted = |press: &str| wanted(press.into());
        let (first, second) = (wanted("a"), wanted("b"));
        assert!(first() && second());
        never_mind("a".into());
        assert!(!first() && second(), "the next press is another one");
        out_of_sight();
        assert!(!second());
        // The page was loaded anew, and Tauri calls the command again.
        assert!(!wanted("b")() && !wanted("a")());
        assert!(wanted("c")());
        never_mind("d".into()); // heard first
        assert!(!wanted("d")());
    }

    #[test]
    fn a_recording_is_there_until_it_is_sent_or_thrown_away() {
        let (one, slip, cut) = (record(1.0), record(0.3), record(2.0));
        assert_eq!((mode(all()), mode(one.folder()), mode(one.folder().join("about.json"))), (0o700, 0o700, 0o600));
        assert!(std::fs::read_to_string(one.folder().join("about.json")).unwrap().contains(r#""seconds":null"#), "swapping the app waits for that");

        let mut whole = one.clone();
        whole.finish().unwrap();
        assert_eq!(whole.about.seconds, Some(1.0));
        assert!(ready("!a:x", &slip.folder()).unwrap_err().to_string().contains("too short"));
        // Corvy went down while this one was recorded: its head says nothing.
        let mut bytes = std::fs::read(cut.sound()).unwrap();
        bytes[40..44].fill(0);
        std::fs::write(cut.sound(), bytes).unwrap();
        restore(|_| false);
        assert!(!slip.folder().exists(), "a slip of the finger is nothing");
        let left = left();
        assert_eq!(left.iter().map(|r| r.about.seconds).collect::<Vec<_>>(), [Some(1.0), Some(2.0)]);

        let card = left[1].made(Err("This chat takes no voice messages.".into()));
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
        restore(|_| false);
        assert!(!one.folder().exists());
    }
}
