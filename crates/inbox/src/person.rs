//! Whether the person in the open WhatsApp chat is online, or when they last were. WhatsApp
//! says it only to somebody who is online too (viewing.rs), and only if that person shows
//! it. The program that starts the bridge listens for it (bridges/whatsapp/person.go).
//!
//! It goes straight to the window: it is never in the index, and agents don't hear of it.

use crate::config;
use crate::matrix;
use crate::viewing::NETWORK;
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Default, PartialEq, Deserialize)]
pub struct Said {
    /// Goes up with everything new.
    pub n: i64,
    /// Another one means: the bridge has a new connection, and there the user is offline.
    pub connection: i64,
    pub online: bool,
    /// In milliseconds, 0 if they don't show it.
    pub last_seen: i64,
}

/// What is newer than `after`; it waits for that for a while. None if this bridge can't say
/// it, or not about this chat.
pub fn ask(owner: &str, chat: &str, after: i64) -> Result<Option<Said>> {
    let port = config::bridge_port(NETWORK).context("no port")?;
    let secret = config::provisioning_secret(NETWORK).context("WhatsApp isn’t set up")?;
    let said = matrix::bridge_person(port, &secret, owner, chat, after)?;
    Ok(said.map(serde_json::from_value).transpose()?)
}
