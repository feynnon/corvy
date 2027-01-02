//! What was written and isn't sent yet, for the window: `inbox::shelf` keeps it. In a
//! test of the built app nothing is written down (`outbox::tested`).

use crate::{err, locked, outbox, Res};
use inbox::shelf::Shelf;
use serde_json::{json, Value};

/// What stands in the reply field now, for a restart. Answers with what the
/// window has to say about what was there, if anything.
#[tauri::command(async)]
pub fn keep_draft(chat_id: String, text: String, reply_to: Option<String>) -> Res {
    let Some(shelf) = outbox::shelf() else { return Ok(Value::Null) };
    shelf.keep(&chat_id, text, reply_to).map_err(err)?;
    Ok(json!(shelf.trouble()))
}

/// What stood in the fields, when the window starts. In those of locked chats only while the
/// folder is open: then the window asks `again`.
#[tauri::command(async)]
pub fn drafts(again: bool) -> Res {
    let shut = |chats: &[&str]| locked::shut_among(chats.iter().copied());
    match outbox::shelf() {
        Some(shelf) => shelf.fields(again, shut, message),
        None if Shelf::path().exists() => Shelf::new(Shelf::path()).fields(again, shut, message),
        None => Ok(json!({})),
    }
    .map_err(err)
}

/// What the window has to say when it starts, if some of it couldn't be read.
#[tauri::command(async)]
pub fn drafts_trouble() -> Value {
    json!(outbox::shelf().and_then(Shelf::trouble))
}

/// A message of a chat, unless it was deleted.
pub fn message(chat: &str, id: &str) -> Option<Value> {
    let near = crate::with_reader(|r| r.read_chat(chat, 20, None, None, Some(id))).ok()?;
    near["messages"].as_array()?.iter().find(|m| m["id"] == id && m["deleted"] != true).cloned()
}
