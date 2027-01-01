//! Passing on: a file in one chat, on its way into another, whatever the network.
//! Here is which file a message has, why it can't go, and which chats don't take
//! it. The app fetches it (attach.rs there), and from then on it is a file like
//! any that was picked (files.rs).
//!
//! Who sent it, in which chat it was and that it was passed on goes along with
//! nothing: docs/research/2026-12-31-forwarding.md.

use anyhow::{bail, Result};
use rusqlite::OptionalExtension;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

use crate::files::{by_the_mac, Ready, Taken};
use crate::kinds;
use crate::store::Store;
use crate::voice;

/// The file of a message, as it goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Passing {
    /// Where it is (mxc://…).
    pub url: String,
    /// What it is called where it arrives.
    pub name: String,
    pub mime: String,
    /// In bytes, as the message says; 0: it doesn't.
    pub size: u64,
    /// Someone speaks: where a chat takes voice messages, it arrives as one.
    pub voice: bool,
    /// How long that is, in seconds, as the message says; 0: it doesn't.
    pub seconds: u64,
}

impl Passing {
    /// If it can't go, the error is a sentence that says why.
    pub fn of(store: &Store, message: &str) -> Result<Passing> {
        type Row = (Option<String>, String, String, String, Option<String>, bool);
        let row: Option<Row> = store
            .db
            .query_row(
                "SELECT media_url, kind, coalesce(mimetype, ''), coalesce(file_name, ''), info, redacted FROM events WHERE event_id = ?1",
                [message],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((url, kind, mime, name, info, redacted)) = row else { bail!("That message isn’t here any more.") };
        if redacted {
            bail!("That message was deleted.");
        }
        let Some(url) = url else { bail!("That isn’t on this Mac, so it can’t be forwarded.") };
        let info: Value = info.and_then(|i| serde_json::from_str(&i).ok()).unwrap_or_default();
        if info["once"] == true {
            bail!("That was meant to be seen once, so it can’t be forwarded.");
        }
        // Only WhatsApp can draw these.
        if mime == "application/was" {
            bail!("This sticker only works in WhatsApp, so it can’t be forwarded.");
        }
        let voice = info["voice"] == true;
        let number = |key: &str| info[key].as_u64().unwrap_or(0);
        let mime = mime.split(';').next().unwrap_or_default().trim().to_lowercase();
        Ok(Passing { url, name: called(&name, &kind, &mime, voice), mime, size: number("size"), voice, seconds: number("duration") / 1000 })
    }

    /// Why this chat doesn't take it, in a few words, as far as one can say so
    /// before it is made ready.
    pub fn refused(&self, taken: &Taken, server: u64) -> Option<String> {
        let speaks = self.voice && taken.voice(&voice::FORMATS).is_some_and(|(_, _, longest)| longest.is_none_or(|most| self.seconds < most));
        if speaks { None } else { taken.refuses(&self.mime, self.size, server) }
    }

    /// If someone speaks in it: as one that was recorded here. If that can't be, because it
    /// is too long for this chat or damaged, or none is taken there, the file goes as it is.
    /// `from`: where it lies.
    pub fn spoken(&self, store: &Store, chat: &str, program: &Path, from: &Path, folder: &Path) -> Result<Option<Ready>> {
        let way = if self.voice { voice::Way::of(store, chat)? } else { None };
        match way.map(|way| way.pass_on(program, from, folder, self.seconds)) {
            Some(Err(e)) if by_the_mac(&e) => Err(e.context("Corvy couldn’t make this voice message ready just now. Try it again.")),
            made => Ok(made.and_then(Result::ok)),
        }
    }
}

/// Pictures, videos and voice messages get a name that says only what they are: their
/// own, if they have one, says when they were sent and on which network
/// ("IMG-20261230-WA0007.jpg"). Files and songs are known by theirs.
fn called(name: &str, kind: &str, mime: &str, voice: bool) -> String {
    let ending = match mime {
        "image/jpeg" => ".jpg",
        "image/png" => ".png",
        "image/webp" => ".webp",
        "image/gif" => ".gif",
        "video/mp4" => ".mp4",
        "video/quicktime" => ".mov",
        "audio/ogg" => ".ogg",
        "audio/aac" => ".aac",
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => ".m4a",
        "audio/mpeg" => ".mp3",
        "application/pdf" => ".pdf",
        _ => "",
    };
    let name = if name.is_empty() { String::new() } else { kinds::file_name(name) };
    if name.is_empty() || voice || matches!(kind, "image" | "video" | "sticker") {
        let what = match kind {
            _ if voice => "Voice message",
            "image" => "Picture",
            "video" => "Video",
            "sticker" => "Sticker",
            "audio" => "Sound",
            _ => "File",
        };
        // How it is made ready goes by its end.
        let own = name.rsplit_once('.').map(|(_, end)| format!(".{end}")).filter(|_| ending.is_empty()).unwrap_or_default();
        return format!("{what}{ending}{own}");
    }
    if name.contains('.') { name } else { format!("{name}{ending}") }
}

/// The chats that don't take all of these messages' files, and why, in a few words.
/// `server`: the largest file the local server takes.
pub fn refusals(store: &Store, messages: &[String], server: u64) -> Result<BTreeMap<String, String>> {
    let all = messages.iter().map(|id| Passing::of(store, id)).collect::<Result<Vec<_>>>()?;
    // Most chats of a network say the same.
    let mut known: BTreeMap<Option<String>, Option<String>> = BTreeMap::new();
    let mut st = store.db.prepare("SELECT room_id, files_taken FROM rooms WHERE network IS NOT NULL")?;
    let rooms = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, Option<String>)>, _>>()?;
    let mut out = BTreeMap::new();
    for (room, says) in rooms {
        let why = known.entry(says).or_insert_with_key(|says| {
            let Some(taken) = says.as_deref().and_then(Taken::said) else { return Some("Takes no files".into()) };
            all.iter().find_map(|p| p.refused(&taken, server))
        });
        if let Some(why) = why {
            out.insert(room, why.clone());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::taken_in;
    use serde_json::json;

    const SERVER: u64 = 200 << 20;

    /// A chat on WhatsApp, one on Signal, one that takes nothing, with what the
    /// bridges of versions.env say about files, in short.
    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
        let whatsapp = json!({ "file": {
            "m.image": { "mime_types": { "image/jpeg": 2, "image/png": 1 }, "caption": 2, "max_size": 2_000_000_000 },
            "m.video": { "mime_types": { "video/mp4": 2, "image/gif": -2 }, "caption": 2, "max_size": 2_000_000_000 },
            "m.audio": { "mime_types": { "audio/ogg": 2, "audio/mpeg": 2 }, "max_size": 2_000_000_000 },
            "m.file": { "mime_types": { "*/*": 2 }, "caption": 2, "max_size": 2_000_000_000 },
            "org.matrix.msc3245.voice": { "mime_types": { "audio/ogg; codecs=opus": 2 } } } });
        let signal = json!({ "file": {
            "m.image": { "mime_types": { "image/jpeg": 2 }, "caption": 2, "max_size": 100_000_000 },
            "m.file": { "mime_types": { "*/*": 2 }, "caption": 2, "max_size": 100_000_000 },
            "org.matrix.msc3245.voice": { "mime_types": { "audio/aac": 2 }, "max_duration": 3600 } } });
        for (room, network, says) in [("!family:x", "whatsapp", Some(whatsapp)), ("!mira:x", "signal", Some(signal)), ("!office:x", "elster", None)] {
            store.ensure_room(room, "join").unwrap();
            store.db.execute("UPDATE rooms SET network = ?2 WHERE room_id = ?1", [room, network]).unwrap();
            store.set_files_taken(room, says.and_then(|s| taken_in(&s)).as_deref()).unwrap();
        }
        (dir, store)
    }

    fn message(store: &Store, id: &str, kind: &str, url: Option<&str>, name: &str, mime: &str, info: Value) {
        store.db.execute(
            "INSERT INTO events (event_id, room_id, sender, ts, kind, body, media_url, file_name, mimetype, info, missing)
             VALUES (?1, '!family:x', '@mia:x', 1, ?2, 'Look, the boat', ?3, ?4, ?5, ?6, iif(?3 IS NULL, 'phone', NULL))",
            rusqlite::params![id, kind, url, name, mime, info.to_string()],
        ).unwrap();
    }

    #[test]
    fn it_goes_by_what_it_is_and_not_by_whose_it_was() {
        let (_d, st) = store();
        let get = |kind: &str, name: &str, mime: &str, info: Value| {
            st.db.execute("DELETE FROM events", []).unwrap();
            message(&st, "$1", kind, Some("mxc://x/1"), name, mime, info);
            let p = Passing::of(&st, "$1").unwrap();
            (p.name, p.size, p.voice)
        };
        assert_eq!(get("image", "boat.jpg", "image/jpeg", json!({ "size": 70 })), ("Picture.jpg".into(), 70, false));
        assert_eq!(get("image", "", "image/jpeg", json!({})), ("Picture.jpg".into(), 0, false));
        assert_eq!(get("image", "signal-2026-12-30-101500.HEIC", "image/heic", json!({})), ("Picture.HEIC".into(), 0, false));
        assert_eq!(get("video", "VID-20261230-WA0007.mp4", "video/mp4", json!({})), ("Video.mp4".into(), 0, false));
        assert_eq!(get("audio", "Our song", "audio/mpeg", json!({})), ("Our song.mp3".into(), 0, false));
        assert_eq!(get("sticker", "", "image/webp", json!({})), ("Sticker.webp".into(), 0, false));
        assert_eq!(get("file", "../../Plan 1.2.pdf", "application/pdf", json!({})), ("Plan 1.2.pdf".into(), 0, false));
        let voice = json!({ "size": 9, "duration": 4000, "voice": true });
        assert_eq!(get("audio", "PTT-20261230-WA0007.ogg", "audio/ogg; codecs=opus", voice), ("Voice message.ogg".into(), 9, true));
    }

    #[test]
    fn what_cannot_be_forwarded_says_why() {
        let (_d, st) = store();
        message(&st, "$phone", "image", None, "", "", json!({}));
        message(&st, "$once", "image", Some("mxc://x/2"), "a.jpg", "image/jpeg", json!({ "once": true }));
        message(&st, "$moves", "sticker", Some("mxc://x/3"), "a.was", "application/was", json!({}));
        message(&st, "$gone", "image", Some("mxc://x/4"), "a.jpg", "image/jpeg", json!({}));
        st.db.execute("UPDATE events SET redacted = 1 WHERE event_id = '$gone'", []).unwrap();
        for (id, why) in [("$phone", "on this Mac"), ("$once", "seen once"), ("$moves", "only works in WhatsApp"), ("$gone", "was deleted"), ("$never", "isn’t here any more")] {
            let said = Passing::of(&st, id).unwrap_err().to_string();
            assert!(said.contains(why) && said.ends_with('.'), "{id}: {said}");
            assert!(refusals(&st, &[id.into()], SERVER).is_err());
        }
    }

    #[test]
    fn a_chat_that_doesnt_take_it_says_so_before_it_is_sent() {
        let (_d, st) = store();
        let why = |kind: &str, mime: &str, info: Value| {
            st.db.execute("DELETE FROM events", []).unwrap();
            message(&st, "$1", kind, Some("mxc://x/1"), "a.x", mime, info);
            let all = refusals(&st, &["$1".into()], SERVER).unwrap();
            assert_eq!(all["!office:x"], "Takes no files");
            (all.get("!family:x").cloned(), all.get("!mira:x").cloned())
        };
        let up_to = |mb: &str| Some(format!("Takes up to {mb}"));
        assert_eq!(why("file", "application/pdf", json!({ "size": 5_000_000 })), (None, None));
        assert_eq!(why("file", "application/zip", json!({ "size": 150_000_000 })), (None, up_to("100 MB")));
        // The local server's limit counts too.
        assert_eq!(why("file", "application/zip", json!({ "size": 900_000_000 })), (up_to("209 MB"), up_to("100 MB")));
        // Pictures and videos are made smaller.
        assert_eq!(why("video", "video/mp4", json!({ "size": 900_000_000 })), (None, None));
        assert_eq!(why("image", "image/heic", json!({ "size": 150_000_000 })), (None, None));
        // A voice message is made anew; one that is too long goes as a file.
        assert_eq!(why("audio", "audio/ogg", json!({ "size": 150_000_000, "duration": 60_000, "voice": true })), (None, None));
        assert_eq!(why("audio", "audio/ogg", json!({ "size": 150_000_000, "duration": 4_000_000, "voice": true })), (None, up_to("100 MB")));
        // Of several, all have to fit.
        message(&st, "$2", "file", Some("mxc://x/2"), "b.zip", "application/zip", json!({ "size": 150_000_000 }));
        let all = refusals(&st, &["$1".into(), "$2".into()], SERVER).unwrap();
        assert_eq!((all.contains_key("!family:x"), all.contains_key("!mira:x")), (false, true));
    }
}
