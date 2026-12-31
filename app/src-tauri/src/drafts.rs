//! What was written and isn't sent yet, by chat, so that an update, a crash or a
//! logout doesn't take it: what stands in the reply field, and the messages on
//! their way (outbox.rs). It lies in `drafts.json` in the data folder, only the
//! user can read it, and only the window knows of it: `inbox`, with its MCP
//! server and its command line, never reads it. Which message a text answers is
//! kept as its id; the files that wait in the field aren't kept (attach.rs).

use crate::outbox::{self, File, Out};
use crate::Res;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(not(test))]
use std::sync::{Mutex, MutexGuard};
#[cfg(not(test))]
mod disk {
    pub use super::whole;
    pub use std::{fs::{copy, exists, read, remove_file, rename}, thread::sleep};
}
// The same, but outbox/every_order.rs can say who goes next, and end Corvy
// in the middle of it.
#[cfg(test)]
use crate::turns::{disk, Mutex, MutexGuard};

#[derive(Default, Serialize, Deserialize)]
struct Draft {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", skip_deserializing)]
    out: Vec<Out>,
    /// Until 0.3 a text that may have arrived stayed in the field.
    #[serde(default, skip_serializing)]
    unsure: Option<Value>,
}

type Drafts = BTreeMap<String, Draft>;

#[cfg(not(test))]
pub fn path() -> PathBuf {
    inbox::config::data_dir().join("drafts.json")
}

/// Never the user's own: a folder for each test.
#[cfg(test)]
pub fn path() -> PathBuf {
    thread_local!(static FOLDER: tempfile::TempDir = tempfile::tempdir().unwrap());
    crate::turns::folder().unwrap_or_else(|| FOLDER.with(|folder| folder.path().into())).join("drafts.json")
}

fn my_turn() -> MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let one = &ONE_AT_A_TIME;
    #[cfg(test)]
    let one = crate::turns::own(one);
    one.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Files that were put aside, until the window has said so.
static ASIDE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Where the window couldn't get what stood in the fields when it started, and
/// the chats that have such a text, once that can be read. The window doesn't know
/// of it, so nothing it says takes its place: it is there at the next start.
static UNSEEN: Mutex<BTreeMap<PathBuf, Option<BTreeSet<String>>>> = Mutex::new(BTreeMap::new());

fn unseen() -> MutexGuard<'static, BTreeMap<PathBuf, Option<BTreeSet<String>>>> {
    UNSEEN.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Only where there is no file nothing was written. One that can't be read now is
/// an error, never a reason to begin anew: the next write would take all of it
/// along. What is broken for good, all of it or a part, is put aside as it was.
fn read(at: &Path) -> std::io::Result<Drafts> {
    let mut bytes = disk::read(at);
    for _ in 0..3 {
        if bytes.as_ref().is_ok() || bytes.as_ref().is_err_and(|e| e.kind() == ErrorKind::NotFound) {
            break;
        }
        disk::sleep(Duration::from_millis(20));
        bytes = disk::read(at);
    }
    let bytes = match bytes {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Drafts::new()),
        bytes => bytes?,
    };
    let (mut good, mut broken) = (Drafts::new(), false);
    match serde_json::from_slice::<BTreeMap<String, Value>>(&bytes) {
        Ok(all) => for (chat, mut draft) in all {
            let outs = draft.get_mut("out").map(Value::take).unwrap_or(json!([]));
            let outs: Vec<Option<Out>> = outs.as_array().into_iter().flatten().map(|out| serde_json::from_value(out.clone()).ok()).collect();
            broken |= outs.iter().any(Option::is_none);
            match serde_json::from_value::<Draft>(draft) {
                Ok(draft) => { good.insert(chat, Draft { out: outs.into_iter().flatten().collect(), ..draft }.up_to_date()); }
                Err(_) => broken = true,
            }
        },
        Err(_) => broken = true,
    }
    if broken {
        let name = |n: usize| at.with_file_name(if n == 1 { "drafts-broken.json".into() } else { format!("drafts-broken-{n}.json") });
        let aside = (1..).map(name).find(|to| !there(to)).expect("there is always a next number");
        // First what is good in it, whole and on the disk: if that can't be, all
        // stays as it is.
        let new = written(at, &good)?;
        disk::copy(at, &aside)?;
        disk::rename(new, at)?;
        ASIDE.lock().unwrap_or_else(|broken| broken.into_inner()).push(aside);
    }
    Ok(good)
}

/// Says once that something couldn't be read, and where it is now.
fn trouble(at: &Path) -> Option<String> {
    let mut aside = ASIDE.lock().unwrap_or_else(|broken| broken.into_inner());
    let place = aside.iter().rposition(|x| x.parent() == at.parent())?;
    let name = aside.remove(place).file_name()?.to_string_lossy().into_owned();
    Some(format!("Corvy couldn’t read all of what you had written and not sent. As it was, it is in the file “{name}” in Corvy’s data folder."))
}

/// The old file stays until the new one is whole.
fn write(at: &Path, all: &Drafts) -> std::io::Result<()> {
    disk::rename(written(at, all)?, at)
}

fn there(at: &Path) -> bool {
    disk::exists(at).unwrap_or(false)
}

/// The new file, beside the old one. One that Corvy didn't get to finish holds
/// what was written too, so it goes with the next.
fn written(at: &Path, all: &Drafts) -> std::io::Result<PathBuf> {
    let new = at.with_extension("json.tmp");
    let _ = disk::remove_file(&new);
    disk::whole(&new, &serde_json::to_vec(all)?)?;
    Ok(new)
}

pub fn whole(new: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(new)?;
    file.write_all(bytes)?;
    before_its_name(&file)
}

/// What is in it is on the disk before the name it gets next, also if the power
/// goes. This takes 0.7 ms, sync_all 5: that waits for the disk to have it all.
pub fn before_its_name(file: &std::fs::File) -> std::io::Result<()> {
    // SAFETY: the descriptor is open, and this takes nothing else.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_BARRIERFSYNC) } == -1 {
        file.sync_all()?;
    }
    Ok(())
}

/// `how` gets the chat's draft, and whether the window knows the text in it.
fn change(at: &Path, chat: &str, how: impl FnOnce(&mut Draft, bool)) -> std::io::Result<()> {
    let _turn = my_turn();
    let mut all = read(at)?;
    let texts = || all.iter().filter(|(_, d)| !d.text.is_empty()).map(|(chat, _)| chat.clone()).collect();
    let known = unseen().get_mut(at).is_none_or(|chats| !chats.get_or_insert_with(texts).contains(chat));
    let mut draft = all.remove(chat).unwrap_or_default();
    how(&mut draft, known);
    if !draft.text.is_empty() || !draft.out.is_empty() {
        all.insert(chat.into(), draft);
    } else if !there(at) {
        return Ok(());
    }
    write(at, &all)
}

impl Draft {
    /// This stands in the field now. A text without words is none, and then
    /// there is nothing that answers either.
    fn put(&mut self, text: String, reply_to: Option<String>) {
        let empty = text.trim().is_empty();
        (self.text, self.reply_to) = if empty { Default::default() } else { (text, reply_to) };
    }

    /// What an older Corvy left unsure is a message that may not have been sent.
    /// The user says whether it goes again, as the same one. The text beside it
    /// is that message, and after a week it is just a text.
    fn up_to_date(mut self) -> Draft {
        const WEEK: u64 = 7 * 24 * 3600;
        let Some(unsure) = self.unsure.take() else { return self };
        let (content, secs) = (&unsure["content"], unsure["when"]["secs_since_epoch"].as_u64().unwrap_or(0));
        let (Some(id), Some(text)) = (unsure["txn"].as_str(), content["body"].as_str()) else { return self };
        let old = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs().saturating_sub(secs) >= WEEK;
        if old || text != self.text.trim() {
            return self;
        }
        let looks = match content["msgtype"].as_str() {
            Some("m.image") => "picture",
            Some("m.video") => "video",
            _ => "file",
        };
        let file = content["filename"].as_str().map(|name| File {
            name: name.into(),
            size: content["info"]["size"].as_u64().unwrap_or(0),
            looks: looks.into(),
            ..Default::default()
        });
        self.out.push(Out {
            id: id.into(),
            at: secs as i64 * 1000,
            text: text.into(),
            reply_to: self.reply_to.take(),
            file,
            content: Some(content.clone()),
            unsure: true,
            failed: Some("Corvy’s server gave no answer.".into()),
            away: true,
            ..Default::default()
        });
        self.text.clear();
        self
    }
}

/// What stands in the reply field now, for a restart. Answers with what the
/// window has to say about what was there, if anything.
#[tauri::command(async)]
pub fn keep_draft(chat_id: String, text: String, reply_to: Option<String>) -> Res {
    if !outbox::tested() {
        change(&path(), &chat_id, |draft, known| if known { draft.put(text, reply_to) }).map_err(crate::err)?;
    }
    Ok(json!(trouble(&path())))
}

/// The messages on their way from this chat, without those that are `gone`. One
/// that is neither couldn't be read when Corvy started: it stays. `posted`: the
/// field is empty, as what stood there is one of them now.
pub fn queue(at: &Path, chat: &str, out: &[Out], gone: &BTreeSet<String>, posted: bool) -> std::io::Result<()> {
    change(at, chat, |draft, known| {
        draft.out.retain(|o| !gone.contains(&o.id) && out.iter().all(|new| new.id != o.id));
        draft.out.extend(out.iter().cloned());
        if posted && known {
            draft.put(String::new(), None);
        }
    })
}

/// Those that were on their way when Corvy last ended.
pub fn queued(at: &Path) -> std::io::Result<Vec<(String, Vec<Out>)>> {
    let _turn = my_turn();
    Ok(read(at)?.into_iter().filter(|(_, d)| !d.out.is_empty()).map(|(chat, d)| (chat, d.out)).collect())
}

/// What stood in the fields: chat → `text`, and `reply_to`, the message it
/// answers as the chat shows it now. Without it if that one was deleted.
#[tauri::command(async)]
pub fn drafts() -> Res {
    waiting(message).map_err(crate::err)
}

fn waiting(message: impl Fn(&str, &str) -> Option<Value>) -> std::io::Result<Value> {
    let all = {
        let _turn = my_turn();
        let all = read(&path());
        if all.is_ok() { unseen().remove(&path()) } else { unseen().insert(path(), None) };
        all?
    };
    let one = |(chat, d): (String, Draft)| {
        let answers = d.reply_to.and_then(|id| message(&chat, &id));
        (chat, json!({ "text": d.text, "reply_to": answers }))
    };
    Ok(all.into_iter().filter(|(_, d)| !d.text.is_empty()).map(one).collect::<serde_json::Map<_, _>>().into())
}

/// What the window has to say when it starts, if some of it couldn't be read.
#[tauri::command(async)]
pub fn drafts_trouble() -> Value {
    json!(trouble(&path()))
}

/// A message of a chat, unless it was deleted.
pub fn message(chat: &str, id: &str) -> Option<Value> {
    let near = crate::with_reader(|r| r.read_chat(chat, 20, None, None, Some(id))).ok()?;
    near["messages"].as_array()?.iter().find(|m| m["id"] == id && m["deleted"] != true).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn texts(at: &Path) -> Vec<(String, String, Option<String>)> {
        read(at).unwrap().into_iter().map(|(chat, d)| (chat, d.text, d.reply_to)).collect()
    }

    #[test]
    fn what_was_written_stays_until_it_is_sent_or_emptied() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("drafts.json");
        let write = |chat: &str, text: &str, to: Option<&str>| change(&at, chat, |d, _| d.put(text.into(), to.map(str::to_string))).unwrap();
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
        write("!ada:x", "", None);
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "{}");
    }

    /// What can't be read is neither thrown away nor written over.
    #[test]
    fn a_file_that_cannot_be_read_takes_nothing_along() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("drafts.json");
        let hi = ("!ben:x".to_string(), "Hi".to_string(), None);
        // Broken for good: put aside as it was, and said once. What is whole in it stays.
        for (n, broken, stays) in [
            (1, "{\"!ada:x\": {\"te", false),
            (2, "{\"!ada:x\": {\"text\": 1}, \"!lea:x\": null, \"!ben:x\": {\"text\": \"Hi\"}}", true),
            (3, "{\"!ben:x\": {\"text\": \"Hi\", \"out\": [{\"id\": 1}, {\"id\": \"2\", \"text\": \"And\"}, null]}}", true),
            (4, "", false),
        ] {
            write(&at, &Drafts::new()).unwrap();
            std::fs::write(&at, broken).unwrap();
            assert_eq!(texts(&at), Vec::from_iter(stays.then(|| hi.clone())));
            let aside = dir.path().join(if n == 1 { "drafts-broken.json".to_string() } else { format!("drafts-broken-{n}.json") });
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), broken);
            assert_eq!(std::fs::metadata(&aside).unwrap().permissions().mode() & 0o777, 0o600);
            assert!(trouble(&at).unwrap().contains(aside.file_name().unwrap().to_str().unwrap()));
            assert_eq!(trouble(&at), None);
        }
        // It may be readable again in a moment: until then nothing is written.
        change(&at, "!ben:x", |d, _| d.put("Hi".into(), None)).unwrap();
        let may = |mode| std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode)).unwrap();
        may(0o000);
        assert!(change(&at, "!ada:x", |d, _| d.put("Hello".into(), None)).is_err() && queued(&at).is_err());
        may(0o600);
        assert_eq!(texts(&at), [hi]);
        assert_eq!(trouble(&at), None);
        // While the good rest can't be written, the broken one stays where it is.
        std::fs::write(&at, "{\"!ada:x\": {\"te").unwrap();
        std::fs::create_dir(at.with_extension("json.tmp")).unwrap();
        assert!(read(&at).is_err() && read(&at).is_err());
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "{\"!ada:x\": {\"te");
        assert_eq!((trouble(&at), dir.path().join("drafts-broken-5.json").exists()), (None, false));
    }

    /// The window said that the text isn't lost: it stays until the next start.
    #[test]
    fn a_text_the_window_never_saw_stays() {
        let (ada, ben, none) = ("!ada:x", "!ben:x", BTreeSet::new());
        let keep = |chat: &str, text: &str| { keep_draft(chat.into(), text.into(), None).unwrap(); };
        let may = |mode| std::fs::set_permissions(path(), std::fs::Permissions::from_mode(mode)).unwrap();
        let there = || texts(&path()).into_iter().map(|(chat, text, _)| format!("{chat} {text}")).collect::<Vec<_>>();
        keep(ada, "From yesterday");
        may(0o000);
        assert!(waiting(|_, _| None).is_err());
        assert!(keep_draft(ada.into(), "Hi".into(), None).is_err());
        may(0o600);
        // It can be read again, but the window has another text in that field.
        keep(ada, "Hi");
        queue(&path(), ada, &[Out { id: "1".into(), text: "Hi".into(), ..Default::default() }], &none, true).unwrap();
        keep(ada, "");
        keep(ben, "New");
        keep(ben, "Newer");
        assert_eq!(there(), ["!ada:x From yesterday", "!ben:x Newer"]);
        // At the next start the window has it, and it is a draft like any other.
        assert_eq!(waiting(|_, _| None).unwrap()[ada]["text"], "From yesterday");
        queue(&path(), ada, &[], &["1".to_string()].into(), true).unwrap();
        assert_eq!(there(), ["!ben:x Newer"]);
    }

    #[test]
    fn a_message_on_its_way_and_the_next_text_lie_side_by_side() {
        let chat = "!ada:x";
        let keep = |text: &str| { keep_draft(chat.into(), text.into(), Some("$q".into())).unwrap(); };
        let out = |id: &str| Out { id: id.into(), text: "Hi".into(), ..Default::default() };
        let none = BTreeSet::new();
        let there = || (texts(&path()), queued(&path()).unwrap().into_iter().flat_map(|(_, all)| all).map(|o| o.id).collect::<Vec<_>>());
        keep("Hi");
        assert_eq!(waiting(|chat, id| Some(json!([chat, id]))).unwrap(), json!({ chat: { "text": "Hi", "reply_to": [chat, "$q"] } }));
        // One step: it is never in both places, and never in none.
        queue(&path(), chat, &[out("1")], &none, true).unwrap();
        assert_eq!(there(), (vec![(chat.into(), String::new(), None)], vec!["1".to_string()]));
        assert_eq!(waiting(|_, _| None).unwrap(), json!({}));
        keep("And");
        queue(&path(), chat, &[out("1"), out("2")], &none, false).unwrap();
        assert_eq!(there(), (vec![(chat.into(), "And".into(), Some("$q".into()))], vec!["1".to_string(), "2".into()]));
        queue(&path(), chat, &[], &["1", "2"].map(String::from).into(), false).unwrap();
        keep("");
        assert_eq!(there(), (vec![], vec![]));
        // One that can't be read is left out, alone.
        std::fs::write(path(), r#"{"!ada:x":{"text":"And","out":[{"id":1},{"id":"2","text":"Hi"},null]}}"#).unwrap();
        assert_eq!(there(), (vec![(chat.into(), "And".into(), None)], vec!["2".to_string()]));
    }

    /// Written by 0.3: a text in the field that may have arrived.
    #[test]
    fn what_an_older_corvy_left_unsure_goes_as_the_same_message_if_it_goes() {
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        let left = |text: &str, days: u64, content: Value| {
            let when = json!({ "secs_since_epoch": now - days * 86_400, "nanos_since_epoch": 0 });
            let all = json!({ "!ada:x": { "text": text, "reply_to": "$q", "unsure": { "content": content, "txn": "app1", "when": when } } });
            std::fs::write(path(), all.to_string()).unwrap();
            (texts(&path())[0].1.clone(), queued(&path()).unwrap().pop().map(|(_, mut all)| all.remove(0)))
        };
        let ok = json!({ "msgtype": "m.text", "body": "Ok", "m.relates_to": { "m.in_reply_to": { "event_id": "$q" } } });
        let (field, out) = left("Ok ", 1, ok.clone());
        let out = out.unwrap();
        assert_eq!((field.as_str(), out.id.as_str(), out.text.as_str(), out.reply_to.as_deref()), ("", "app1", "Ok", Some("$q")));
        assert!(out.unsure && out.failed.is_some() && out.content == Some(ok.clone()) && out.file.is_none());
        let (_, out) = left("Look", 1, json!({ "msgtype": "m.image", "body": "Look", "filename": "a.jpg", "url": "mxc://x/1", "info": { "size": 5 } }));
        assert_eq!(out.unwrap().file.map(|f| (f.name, f.size, f.looks)), Some(("a.jpg".into(), 5, "picture".into())));
        // Later, or changed, it is a text like any other.
        assert!(left("Ok", 8, ok.clone()).1.is_none() && left("Okay", 1, ok).1.is_none());
    }
}
