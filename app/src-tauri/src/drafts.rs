//! What was written and isn't sent yet, for the window: `inbox::drafts` keeps it.

use crate::{outbox, Res};
use inbox::drafts;
use serde_json::{json, Value};

/// What stands in the reply field now, for a restart. Answers with what the
/// window has to say about what was there, if anything.
#[tauri::command(async)]
pub fn keep_draft(chat_id: String, text: String, reply_to: Option<String>) -> Res {
    let trouble = if outbox::tested() { drafts::trouble() } else { drafts::keep(&chat_id, text, reply_to).map_err(crate::err)? };
    Ok(json!(trouble))
}

/// What stood in the fields, when the window starts.
#[tauri::command(async)]
pub fn drafts() -> Res {
    drafts::waiting(message).map_err(crate::err)
}

/// What the window has to say when it starts, if some of it couldn't be read.
#[tauri::command(async)]
pub fn drafts_trouble() -> Value {
    json!(drafts::trouble())
}

/// A message of a chat, unless it was deleted.
pub fn message(chat: &str, id: &str) -> Option<Value> {
    let near = crate::with_reader(|r| r.read_chat(chat, 20, None, None, Some(id))).ok()?;
    near["messages"].as_array()?.iter().find(|m| m["id"] == id && m["deleted"] != true).cloned()
}
