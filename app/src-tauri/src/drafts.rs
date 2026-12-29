//! What was written and not sent yet, by chat, so that an update, a crash or a
//! logout doesn't take it. It lies in `drafts.json` in the data folder, only the
//! user can read it, and only the window knows of it: `inbox`, with its MCP
//! server and its command line, never reads it. Which message a text answers is
//! kept as its id; the files that wait with it aren't kept (attach.rs).
//!
//! With the text lies what is known of an attempt to send it (`Unsure`). It is
//! written down before the text goes out: if Corvy ends in that moment, the text
//! stands in the field again, and ↩ sends the same message, not a second one. It
//! holds for this text only and goes as soon as another one stands there, or
//! none: otherwise the server would take the same words, days later, for the
//! message it already has, and nobody would get them.

use crate::attach;
use inbox::files::Unsure;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Default, Serialize, Deserialize)]
struct Draft {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unsure: Option<Unsure>,
}

type Drafts = BTreeMap<String, Draft>;

#[cfg(not(test))]
fn path() -> PathBuf {
    inbox::config::data_dir().join("drafts.json")
}

/// Never the user's own: a folder for each test.
#[cfg(test)]
pub fn path() -> PathBuf {
    thread_local!(static FOLDER: tempfile::TempDir = tempfile::tempdir().unwrap());
    FOLDER.with(|folder| folder.path().join("drafts.json"))
}

/// One that can't be read is as good as none, and takes no other along.
fn read(at: &Path) -> Drafts {
    let all: BTreeMap<String, Value> = std::fs::read(at).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    all.into_iter().filter_map(|(chat, draft)| Some((chat, serde_json::from_value(draft).ok()?))).collect()
}

/// The old file stays until the new one is whole. One that Corvy didn't get to
/// finish holds what was written too, so it goes with the next.
fn write(at: &Path, all: &Drafts) -> std::io::Result<()> {
    let new = at.with_extension("json.tmp");
    let _ = std::fs::remove_file(&new);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?.write_all(&serde_json::to_vec(all)?)?;
    std::fs::rename(new, at)
}

fn change(at: &Path, chat: &str, how: impl FnOnce(&mut Draft)) -> std::io::Result<()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|broken| broken.into_inner());
    let mut all = read(at);
    let mut draft = all.remove(chat).unwrap_or_default();
    how(&mut draft);
    if !draft.text.is_empty() {
        all.insert(chat.into(), draft);
    } else if !at.exists() {
        return Ok(());
    }
    write(at, &all)
}

/// Sending goes on without it.
fn change_or_say(chat: &str, how: impl FnOnce(&mut Draft)) {
    if let Err(e) = change(&path(), chat, how) {
        eprintln!("drafts.json can't be written: {e}");
    }
}

impl Draft {
    /// This stands in the field now. A text without words is none, and then
    /// there is nothing that answers either.
    fn put(&mut self, text: String, reply_to: Option<String>) {
        let empty = text.trim().is_empty();
        (self.text, self.reply_to) = if empty { Default::default() } else { (text, reply_to) };
        self.doubt(self.unsure.clone());
    }

    /// Only about the text that stands there.
    fn doubt(&mut self, unsure: Option<Unsure>) {
        self.unsure = unsure.filter(|u| !self.text.is_empty() && u.text() == self.text.trim());
    }
}

pub fn keep(chat: &str, text: String, reply_to: Option<String>) -> std::io::Result<()> {
    change(&path(), chat, |draft| draft.put(text, reply_to))
}

/// Everything that waits: chat → `text`, and `reply_to`, the message it answers
/// as the chat shows it now. Without it if that one was deleted. `goes`: it is
/// on its way, because only the window was loaded anew (macOS may end a page,
/// Tauri loads it again). With `chat_id` only that one, once it isn't any more.
#[tauri::command(async)]
pub fn drafts(chat_id: Option<String>) -> Value {
    waiting(chat_id, |chat, id| {
        let near = crate::with_reader(|r| r.read_chat(chat, 20, None, None, Some(id))).ok()?;
        near["messages"].as_array()?.iter().find(|m| m["id"] == id && m["deleted"] != true).cloned()
    })
}

pub fn waiting(only: Option<String>, message: impl Fn(&str, &str) -> Option<Value>) -> Value {
    only.iter().for_each(|chat| attach::went(chat));
    // Asked first: what is over by the time the file is read isn't in it.
    let on_the_way = attach::on_the_way();
    let all = read(&path()).into_iter().filter(|(chat, d)| !d.text.is_empty() && only.as_ref().is_none_or(|one| one == chat));
    all.map(|(chat, d)| {
        let answers = d.reply_to.and_then(|id| message(&chat, &id));
        let goes = on_the_way.contains(&chat);
        (chat, json!({ "text": d.text, "reply_to": answers, "goes": goes }))
    })
    .collect::<serde_json::Map<_, _>>()
    .into()
}

/// The texts that may have arrived before Corvy ended.
pub fn unsure() -> BTreeMap<String, Unsure> {
    read(&path()).into_iter().filter_map(|(chat, d)| Some((chat, d.unsure?))).collect()
}

/// This is about to be sent. Its last letters may not have been kept yet.
pub fn goes(chat: &str, what: &Unsure) {
    change_or_say(chat, |draft| {
        if draft.text.trim() != what.text() {
            draft.text = what.text().into();
        }
        draft.reply_to = what.reply_to().map(str::to_string);
        draft.doubt(Some(what.clone()));
    });
}

/// It was sent, and nothing is left; or not, and maybe nobody knows.
pub fn tried(chat: &str, sent: bool, unsure: Option<Unsure>) {
    change_or_say(chat, |draft| if sent { *draft = Draft::default() } else { draft.doubt(unsure) });
}

/// The field was emptied: what is written next is a new message.
pub fn forget(chat: &str) {
    change_or_say(chat, |draft| draft.unsure = None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn texts(at: &Path) -> Vec<(String, String, Option<String>)> {
        read(at).into_iter().map(|(chat, d)| (chat, d.text, d.reply_to)).collect()
    }

    #[test]
    fn what_was_written_stays_until_it_is_sent_or_emptied() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("drafts.json");
        let write = |chat: &str, text: &str, to: Option<&str>| change(&at, chat, |d| d.put(text.into(), to.map(str::to_string))).unwrap();
        // Where nothing is written there is no file either.
        write("!ada:x", " \n", Some("$q"));
        assert!(!at.exists());
        write("!ada:x", "Hi Ada,\nsee you ", Some("$q"));
        std::fs::write(at.with_extension("json.tmp"), "half a").unwrap();
        write("!ben:x", "Hi Ben", None);
        let ada = ("!ada:x".to_string(), "Hi Ada,\nsee you ".to_string(), Some("$q".to_string()));
        assert_eq!(texts(&at), [ada.clone(), ("!ben:x".into(), "Hi Ben".into(), None)]);
        assert_eq!(std::fs::metadata(&at).unwrap().permissions().mode() & 0o777, 0o600, "only the user can read it");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing else is left there");
        write("!ben:x", "", None);
        assert_eq!(texts(&at), [ada]);
        change(&at, "!ada:x", |d| *d = Draft::default()).unwrap();
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "{}");
        // One that is broken is begun anew, and a single text in it alone.
        for broken in ["{\"!ada:x\": {\"te", "{\"!ada:x\": {\"text\": 1}, \"!lea:x\": null, \"!ben:x\": {\"text\": \"Hi\"}}"] {
            std::fs::write(&at, broken).unwrap();
            if !broken.contains("Hi") {
                write("!ben:x", "Hi", None);
            }
            assert_eq!(texts(&at), [("!ben:x".into(), "Hi".into(), None)]);
        }
    }

    #[test]
    fn a_text_sent_before_it_was_kept_is_there_with_what_it_answers() {
        let what: Unsure = serde_json::from_value(json!({
            "content": { "body": "Ok", "m.relates_to": { "m.in_reply_to": { "event_id": "$q" } } },
            "txn": "app1", "when": std::time::SystemTime::now() }))
        .unwrap();
        goes("!ada:x", &what);
        assert_eq!(texts(&path()), [("!ada:x".into(), "Ok".into(), Some("$q".into()))]);
        assert_eq!(unsure().len(), 1);
        tried("!ada:x", true, None);
        assert!(texts(&path()).is_empty() && unsure().is_empty());
    }
}
