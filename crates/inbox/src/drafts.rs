//! `drafts.json`: where Corvy kept until the end of 2026 what was written and not
//! sent. It is taken over once (`moves`) and lies on a shelf since (shelf.rs).

use crate::outbox::{Code, File, Out};
use crate::shelf::{told, Shelf};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
#[cfg(target_os = "macos")]
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

pub fn path() -> PathBuf {
    crate::config::data_dir().join("drafts.json")
}

/// Puts what lies in the old file onto the shelf. The file stays, without what was taken
/// over: an older Corvy finds nothing in it that it would send a second time. If it
/// can't be written now, the same happens again at the next start, and numbers that are
/// known by then stay out.
pub fn moves(at: &Path, to: &Shelf) -> anyhow::Result<()> {
    let (mut left, aside) = read(at)?;
    if let Some(aside) = aside {
        to.say(told(&aside));
    }
    let chats: Vec<String> = left.keys().cloned().collect();
    for chat in &chats {
        let Some(draft) = left.get_mut(chat) else { continue };
        let ids: Vec<&str> = draft.out.iter().map(|o| o.id.as_str()).collect();
        let all = to.change(chat, &ids, |lies| {
            let new = |o: &&Out| !lies.known.contains_key(&o.id);
            let new: Vec<Out> = draft.out.iter().filter(new).cloned().collect();
            lies.outs.splice(0..0, new);
            // What stands in the field by now came later: then the old text waits.
            let free = lies.field.text.is_empty() || lies.field.text == draft.text;
            if free && !draft.text.is_empty() {
                lies.put(draft.text.clone(), draft.reply_to.clone());
            }
            free || draft.text.is_empty()
        })?;
        if all { left.remove(chat); } else { draft.out.clear(); }
    }
    if !chats.is_empty() {
        write(at, &left)?;
    }
    Ok(())
}

/// Only where there is no file nothing was written. One that can't be read now is
/// an error, never a reason to begin anew: the next write would take all of it
/// along. What is broken for good, all of it or a part, is put aside as it was, and
/// it says where.
fn read(at: &Path) -> std::io::Result<(Drafts, Option<PathBuf>)> {
    let mut bytes = std::fs::read(at);
    for _ in 0..3 {
        if bytes.as_ref().is_ok() || bytes.as_ref().is_err_and(|e| e.kind() == ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
        bytes = std::fs::read(at);
    }
    let bytes = match bytes {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((Drafts::new(), None)),
        bytes => bytes?,
    };
    let (mut good, mut broken) = (Drafts::new(), false);
    match serde_json::from_slice::<BTreeMap<String, Value>>(&bytes) {
        Ok(all) => for (chat, mut draft) in all {
            let outs = draft.get_mut("out").map(Value::take).unwrap_or(json!([]));
            let one = |out: &Value| {
                let code = (out["away"] == true).then_some(Code::Away);
                serde_json::from_value(out.clone()).ok().map(|out| Out { code, ..out })
            };
            let outs: Vec<Option<Out>> = outs.as_array().into_iter().flatten().map(one).collect();
            broken |= outs.iter().any(Option::is_none);
            match serde_json::from_value::<Draft>(draft) {
                Ok(draft) => { good.insert(chat, Draft { out: outs.into_iter().flatten().collect(), ..draft }.up_to_date()); }
                Err(_) => broken = true,
            }
        },
        Err(_) => broken = true,
    }
    let mut kept = None;
    if broken {
        let name = |n: usize| at.with_file_name(if n == 1 { "drafts-broken.json".into() } else { format!("drafts-broken-{n}.json") });
        let aside = (1..).map(name).find(|to| !there(to)).expect("there is always a next number");
        // First what is good in it, whole and on the disk: if that can't be, all
        // stays as it is.
        let new = written(at, &good)?;
        std::fs::copy(at, &aside)?;
        std::fs::rename(new, at)?;
        kept = Some(aside);
    }
    Ok((good, kept))
}

/// The old file stays until the new one is whole.
fn write(at: &Path, all: &Drafts) -> std::io::Result<()> {
    std::fs::rename(written(at, all)?, at)
}

fn there(at: &Path) -> bool {
    std::fs::exists(at).unwrap_or(false)
}

/// The new file, beside the old one. One that Corvy didn't get to finish holds
/// what was written too, so it goes with the next.
fn written(at: &Path, all: &Drafts) -> std::io::Result<PathBuf> {
    let new = at.with_extension("json.tmp");
    let _ = std::fs::remove_file(&new);
    whole(&new, &serde_json::to_vec(all)?)?;
    Ok(new)
}

fn whole(new: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(new)?;
    file.write_all(bytes)?;
    before_its_name(&file)
}

/// What is in it is on the disk before the name it gets next, also if the power
/// goes. This takes 0.7 ms, sync_all 5: that waits for the disk to have it all.
pub fn before_its_name(file: &std::fs::File) -> std::io::Result<()> {
    // SAFETY: the descriptor is open, and this takes nothing else.
    #[cfg(target_os = "macos")]
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_BARRIERFSYNC) } != -1 {
        return Ok(());
    }
    file.sync_all()
}

impl Draft {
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
            code: Some(Code::Away),
            ..Default::default()
        });
        self.text.clear();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn texts(at: &Path) -> Vec<(String, String, Option<String>)> {
        read(at).unwrap().0.into_iter().map(|(chat, d)| (chat, d.text, d.reply_to)).collect()
    }

    fn folder() -> (tempfile::TempDir, PathBuf, Shelf) {
        let dir = tempfile::tempdir().unwrap();
        let (at, shelf) = (dir.path().join("drafts.json"), Shelf::new(dir.path().join("outbox.sqlite")));
        (dir, at, shelf)
    }

    /// What can't be read is neither thrown away nor written over.
    #[test]
    fn a_file_that_cannot_be_read_takes_nothing_along() {
        let (dir, at, shelf) = folder();
        let hi = ("!ben:x".to_string(), "Hi".to_string(), None);
        // Broken for good: put aside as it was, and said once. What is whole in it stays.
        for (n, broken, stays) in [
            (1, "{\"!ada:x\": {\"te", false),
            (2, "{\"!ada:x\": {\"text\": 1}, \"!lea:x\": null, \"!ben:x\": {\"text\": \"Hi\"}}", true),
            (3, "{\"!ben:x\": {\"text\": \"Hi\", \"out\": [{\"id\": 1}, {\"id\": \"2\", \"text\": \"And\"}, null]}}", true),
            (4, "", false),
        ] {
            std::fs::write(&at, broken).unwrap();
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o600)).unwrap();
            let aside = dir.path().join(if n == 1 { "drafts-broken.json".to_string() } else { format!("drafts-broken-{n}.json") });
            let (good, kept) = read(&at).unwrap();
            assert_eq!((good.len(), kept), (usize::from(stays), Some(aside.clone())));
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), broken);
            assert_eq!(std::fs::metadata(&aside).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!((texts(&at), read(&at).unwrap().1), (Vec::from_iter(stays.then(|| hi.clone())), None));
        }
        // It may be readable again in a moment: until then nothing is taken over.
        std::fs::write(&at, "{\"!ben:x\": {\"text\": \"Hi\"}}").unwrap();
        let may = |mode| std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode)).unwrap();
        may(0o000);
        assert!(moves(&at, &shelf).is_err() && shelf.all().unwrap().is_empty());
        may(0o600);
        assert_eq!(texts(&at), [hi]);
        // While the good rest can't be written, the broken one stays where it is.
        std::fs::write(&at, "{\"!ada:x\": {\"te").unwrap();
        std::fs::create_dir(at.with_extension("json.tmp")).unwrap();
        assert!(read(&at).is_err() && read(&at).is_err());
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "{\"!ada:x\": {\"te");
        assert!(!dir.path().join("drafts-broken-5.json").exists());
    }

    #[test]
    fn what_an_older_corvy_left_is_taken_over_once() {
        let (dir, at, shelf) = folder();
        moves(&at, &shelf).unwrap();
        assert!(!at.exists(), "nothing is made where nothing was");
        let old = r#"{"!ada:x": {"text": "See you", "reply_to": "$q", "out": [{"id": "1", "at": 5, "text": "Hi"}, {"id": "2", "at": 6, "text": "Ho", "failed": "No."}]}, "!ben:x": {"text": "Later"}}"#;
        std::fs::write(&at, old).unwrap();
        shelf.change("!ada:x", &[], |lies| lies.outs.push(Out { id: "3".into(), text: "Hey".into(), ..Default::default() })).unwrap();
        moves(&at, &shelf).unwrap();
        assert_eq!(shelf.trouble(), None);
        let there = || shelf.all().unwrap().into_iter().map(|(chat, lies)| (chat, lies.field.text, lies.outs.iter().map(|o| o.id.clone()).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>();
        let all = [("!ada:x", "See you", "1 2 3"), ("!ben:x", "Later", "")].map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()));
        assert_eq!(there(), all);
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "{}", "an older Corvy finds nothing to send");
        // Corvy ended before the old file was emptied: "1" has gone since, "2" was
        // taken back, and something else stands in the field.
        shelf.change("!ada:x", &[], |lies| { lies.outs.drain(..2); lies.put("New".into(), None) }).unwrap();
        std::fs::write(&at, old).unwrap();
        moves(&at, &shelf).unwrap();
        assert_eq!(there()[0], ("!ada:x".into(), "New".into(), "3".into()));
        assert_eq!(texts(&at), [("!ada:x".into(), "See you".into(), Some("$q".into()))], "it waits until the field is free");
        // What was broken is said.
        std::fs::write(&at, "{").unwrap();
        moves(&at, &shelf).unwrap();
        assert!(shelf.trouble().unwrap().contains("“drafts-broken.json”"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "tmp")).count(), 0);
    }

    /// Written by 0.3: a text in the field that may have arrived.
    #[test]
    fn what_an_older_corvy_left_unsure_goes_as_the_same_message_if_it_goes() {
        let (_dir, at, _) = folder();
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        let left = |text: &str, days: u64, content: Value| {
            let when = json!({ "secs_since_epoch": now - days * 86_400, "nanos_since_epoch": 0 });
            let all = json!({ "!ada:x": { "text": text, "reply_to": "$q", "unsure": { "content": content, "txn": "app1", "when": when } } });
            std::fs::write(&at, all.to_string()).unwrap();
            let mut draft = read(&at).unwrap().0.remove("!ada:x").unwrap();
            (draft.text, draft.out.pop())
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
