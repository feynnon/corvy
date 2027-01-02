//! What the window sends goes through the queue in the crate (`inbox::outbox`).
//! Here are its commands, and the way of a message to the server.

use inbox::config::{self, Owner};
use inbox::files::Packing;
use inbox::matrix::Client;
use inbox::outbox::{Field, Out, Outbox, Packed, Way, PACE, RECENT};
use inbox::says::because;
use inbox::sender;
use inbox::shelf::{Known, Shelf};
use inbox::store::Store;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::Emitter;

use crate::{attach, drafts, err, locked, voice, Res};

static OUTBOX: OnceLock<Arc<Outbox>> = OnceLock::new();

struct ToServer(tauri::AppHandle);

impl Way for ToServer {
    fn pack(&self, chat: &str, out: &Out) -> anyhow::Result<Packed> {
        let Some(file) = &out.file else { return sender::pack(chat, out) };
        let ready = attach::ready(&self.0, chat, &file.id).map_err(anyhow::Error::msg)?;
        let owner = Owner::load()?;
        let store = Store::open_read(&config::index_path())?;
        let client = Client::new(&owner.homeserver, &owner.access_token);
        let packing = Packing { store: &store, client: &client, ready: &|network| inbox::can_send(network, &owner), stop: &AtomicBool::new(false) };
        if !packing.together(chat, &ready, &out.text)? {
            return Ok(Packed::Apart);
        }
        Ok(Packed::Whole(packing.file(chat, &ready, &out.text, out.reply_to.as_deref())?))
    }

    fn send(&self, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
        sender::send(chat, out, content)
    }

    fn login(&self) -> Option<String> {
        sender::login()
    }

    fn still(&self, chat: &str, file: &str, message: &str) -> bool {
        attach::claim(chat, file, message).is_ok()
    }

    fn done(&self, file: &str, went: bool) {
        // The window shows its picture until the message is there from the index.
        if went { attach::remove(file, RECENT) } else { attach::give_back(file) }
    }

    fn note(&self, recording: &str, went: bool) {
        voice::note(recording, went);
    }

    fn tell(&self, what: &Value) {
        let _ = self.0.emit("outbox", seen(what.clone()));
    }
}

/// How things stand in a chat, as the window may hear it now.
fn seen(what: Value) -> Value {
    let shut = |chat| locked::shut_among([chat].into_iter()).map_or(true, |shut| !shut.is_empty());
    if what["chat_id"].as_str().is_some_and(shut) { without_words(what) } else { what }
}

/// What is on its way into a locked chat while the folder is shut: only what becomes of it. What
/// was written there the window has itself, or gets with everything else when the folder opens.
fn without_words(mut what: Value) -> Value {
    for out in what["out"].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        out.retain(|name, _| name != "text" && name != "file");
    }
    what
}

/// A test of the built app may press ↩ in a real chat, to see how long it takes
/// until the message is drawn. Nothing of it goes out or is written down.
pub fn tested() -> bool {
    std::env::var_os("LOCAL_INBOX_SELFTEST").is_some()
}

/// Goes on with what was on its way when Corvy last ended, or what other programs have
/// handed in since. In a test there is no outbox: a second Corvy may be running, and
/// what waits is for that one to send.
pub fn start(app: &tauri::AppHandle) {
    if tested() {
        return;
    }
    let open = || {
        let shelf = Shelf::new(Shelf::path());
        if let Err(e) = inbox::drafts::moves(&inbox::drafts::path(), &shelf) {
            eprintln!("drafts.json can't be taken over: {e:#}");
            shelf.say(because("drafts-old", format!("drafts.json: {e:#}")));
        }
        let outbox = Outbox::open(shelf, Box::new(ToServer(app.clone())), PACE);
        // A recording may have gone while no window was there. If it goes in this very
        // moment, the outbox has it still, and lets go of it later.
        voice::restore(|id| matches!(outbox.shelf.knows_of(id), Ok(Some(Known::Went(_)))));
        sender::window(&outbox, &config::data_dir());
        outbox
    };
    OUTBOX.get_or_init(open);
}

/// Where what was written lies. None in a test.
pub fn shelf() -> Option<&'static Shelf> {
    OUTBOX.get().map(|outbox| &outbox.shelf)
}

pub fn finish() {
    OUTBOX.get().into_iter().for_each(|outbox| outbox.finish(Duration::from_secs(3)));
}

pub fn arrived(chat: &str, messages: &Value) {
    OUTBOX.get().into_iter().for_each(|outbox| outbox.arrived(chat, messages));
}

fn outbox_or() -> Result<&'static Arc<Outbox>, String> {
    OUTBOX.get().ok_or_else(|| "starting".into())
}

/// Takes over what was in the reply field, as the messages it becomes. `stays`: it comes
/// from elsewhere, or was written before what stands in the field by now. Answers
/// at once: what happens to them then comes as the event `outbox`. What was to replace another
/// one (`Out::replaces`) and has no file any more isn't taken: `left` says why, by number.
#[tauri::command(async)]
pub fn post(chat_id: String, parts: Vec<Out>, instead: Option<String>, stays: bool) -> Res {
    if tested() {
        return Ok(Value::Null);
    }
    let outbox = outbox_or()?;
    let whole = |p: &Out| !p.id.is_empty() && (p.waits || p.file.is_some() || !p.text.trim().is_empty());
    let parts: Vec<Out> = parts.into_iter().filter(whole).map(|p| {
        // A file goes only to the chat it was put into, and once.
        let failed = p.file.as_ref().and_then(|f| attach::claim(&chat_id, &f.id, &p.id).err());
        let unsure = failed.is_none() && p.recording().is_some_and(voice::may_have_gone);
        let text = p.text.trim().to_string();
        // Only what the window can know.
        Out { id: p.id, at: p.at, text, reply_to: p.reply_to, file: p.file, waits: p.waits, replaces: p.replaces, lost: failed.is_some(), failed, unsure, ..Default::default() }
    }).collect();
    let left: serde_json::Map<_, _> = parts.iter().filter(|p| p.replaces.is_some() && p.lost).map(|p| (p.id.clone(), json!(p.failed))).collect();
    let field = if stays { Field::Stays } else { Field::Emptied };
    outbox.post(&chat_id, parts, instead.as_deref(), field);
    let mut now = seen(outbox.of(&chat_id));
    now["left"] = left.into();
    Ok(now)
}

/// `cut`: whether the button said that only the words go.
#[tauri::command(async)]
pub fn again(chat_id: String, id: String, cut: bool) -> Res {
    let outbox = outbox_or()?;
    outbox.again(&chat_id, &id, cut);
    Ok(outbox.of(&chat_id))
}

#[tauri::command(async)]
pub fn take_back(chat_id: String, id: String, text: String) -> Res {
    Ok(json!({ "unsure": outbox_or()?.take_back(&chat_id, &id, text.trim())? }))
}

/// Everything that isn't sent yet, when the window starts: also when only the
/// window was loaded anew (macOS may end a page, Tauri loads it again). With the
/// messages they answer, as the chat shows them now, and with what has to leave the chat since
/// it was sent anew (`leaves`). What is in locked chats only while the folder is open, as with
/// the drafts.
#[tauri::command(async)]
pub fn outbox() -> Res {
    let Some(outbox) = OUTBOX.get() else { return Ok(json!([])) };
    let mut all = outbox.all();
    for one in outbox.shelf.leaving().unwrap_or_default() {
        let i = all.iter().position(|now| now["chat_id"] == one.chat.as_str()).unwrap_or_else(|| { all.push(outbox.of(&one.chat)); all.len() - 1 });
        match all[i]["leaves"].as_array_mut() {
            Some(leaves) => leaves.push(one.event.into()),
            None => all[i]["leaves"] = json!([one.event]),
        }
    }
    let shut = locked::shut_among(all.iter().filter_map(|one| one["chat_id"].as_str())).map_err(err)?;
    all.retain(|one| !one["chat_id"].as_str().is_some_and(|chat| shut.contains(chat)));
    for one in &mut all {
        let chat = one["chat_id"].as_str().unwrap_or_default().to_string();
        for out in one["out"].as_array_mut().into_iter().flatten() {
            if let Some(answers) = out["reply_to"].as_str().and_then(|id| drafts::message(&chat, id)) {
                out["answers"] = answers;
            }
        }
    }
    Ok(all.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_a_locked_chat_the_window_hears_only_what_becomes_of_a_message() {
        let what = json!({ "chat_id": "!ada:x", "n": 7, "out": [
            { "id": "1", "at": 5, "text": "Hi Ada", "file": null, "failed": "no-network", "event_id": null },
            { "id": "2", "at": 6, "text": "", "file": { "id": "f", "name": "Ada.pdf" }, "failed": null, "event_id": "$2" },
        ] });
        assert_eq!(without_words(what), json!({ "chat_id": "!ada:x", "n": 7, "out": [
            { "id": "1", "at": 5, "failed": "no-network", "event_id": null },
            { "id": "2", "at": 6, "failed": null, "event_id": "$2" },
        ] }));
        let trouble = json!({ "trouble": "stuck" });
        assert_eq!(seen(trouble.clone()), trouble, "what is about no chat is said in any case");
    }
}
