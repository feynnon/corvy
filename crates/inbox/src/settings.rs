//! What the user can set, in one list. The settings in the window, `corvy
//! settings` and its help are all made from it, so none of them can lack one.
//! What is set lies in `settings.json`, and for what agents may read in
//! `agent-access.json`. Each is on or off.
//!
//! What a command changed is noted in the index until the user has seen it in
//! the window. The note is also what makes an open window look again.
//!
//! What stands with one chat (muted, pinned, its workspace) is not in here:
//! change.rs has commands for it.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

use crate::config::{self, AgentAccess, Settings};
use crate::network_name;
use crate::query::{time, Reader};
use crate::sokki;
use crate::store::Store;

pub struct Switch {
    /// What it is called on the command line.
    pub name: &'static str,
    /// The heading it is under in the window.
    part: &'static str,
    title: &'static str,
    about: &'static str,
    field: fn(&mut Settings) -> &mut bool,
    /// Off protects the user.
    guard: Option<Guard>,
}

/// What the window says after a command turned something on that protects the
/// user while it is off.
struct Guard {
    now: &'static str,
    /// If it was turned off again before they saw it.
    then: &'static str,
    means: &'static str,
}

const MESSAGES: &str = "Voice messages and pictures";
const CHATS: &str = "Chats";
const ACCOUNTS: &str = "Accounts";

/// What applies to all of Corvy. `agents.NETWORK` comes on top, for each network.
pub const SWITCHES: [Switch; 4] = [
    Switch {
        name: "voice-text",
        part: MESSAGES,
        title: "Write down voice messages",
        about: "On this Mac, by Sokki. The words stand below the sound, and search finds them.",
        field: |s| &mut s.voice_text,
        guard: None,
    },
    Switch {
        name: "voice-check",
        part: MESSAGES,
        title: "Check voice messages with Claude",
        about: "Finds misheard words and looks names up on the web. The text of voice messages, the names in the chat and the words in Sokki’s dictionary then go to Anthropic.",
        field: |s| &mut s.ask_claude,
        guard: Some(Guard {
            now: "Voice messages are now checked with Claude",
            then: "Voice messages were checked with Claude",
            means: "Their text leaves this Mac.",
        }),
    },
    Switch {
        name: "picture-text",
        part: MESSAGES,
        title: "Read the text in pictures",
        about: "On this Mac. Search then finds it.",
        field: |s| &mut s.picture_text,
        guard: None,
    },
    Switch {
        name: "sort-chats",
        part: CHATS,
        title: "Sort new chats into Work and Private",
        about: "On this Mac, once an hour. What you sorted yourself stays where it is.",
        field: |s| &mut s.sort_chats,
        guard: None,
    },
];

/// Before the name of a network: whether agents may read it.
const AGENTS: &str = "agents.";
/// Before the id of a chat, in notes only.
const CHAT: &str = "chat:";

/// Something that is on or off.
#[derive(Clone)]
pub enum What {
    Switch(&'static Switch),
    /// Whether agents may read a network …
    Network(String),
    /// … or one chat.
    Chat(String),
}

/// Who changes it.
#[derive(Clone, Copy, PartialEq)]
pub enum By {
    /// The user, in the window.
    Window,
    /// Anyone with a shell: the user or one of their agents.
    Command,
}

/// What a command changed, for the user to see. Times in ms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Note {
    at: i64,
    /// How the user had it.
    was: bool,
    /// It let someone see more until then, and is now as it was.
    until: Option<i64>,
}

impl Switch {
    pub fn title(&self) -> &'static str {
        self.title
    }
}

impl What {
    fn key(&self) -> String {
        match self {
            What::Switch(s) => s.name.into(),
            What::Network(n) => format!("{AGENTS}{n}"),
            What::Chat(id) => format!("{CHAT}{id}"),
        }
    }

    /// The other way round, for what the window sends back.
    pub fn from_key(key: &str) -> Result<What> {
        if let Some(id) = key.strip_prefix(CHAT) {
            return Ok(What::Chat(id.into()));
        }
        if let Some(n) = key.strip_prefix(AGENTS) {
            return Ok(What::Network(n.into()));
        }
        SWITCHES.iter().find(|s| s.name == key).map(What::Switch).with_context(|| format!("no setting is called {key:?}"))
    }

    /// Whether on lets someone see more than off.
    fn guarded(&self) -> bool {
        !matches!(self, What::Switch(Switch { guard: None, .. }))
    }

    fn get(&self, settings: &mut Settings, access: &AgentAccess) -> bool {
        match self {
            What::Switch(s) => *(s.field)(settings),
            What::Network(n) => !access.networks.contains(n),
            What::Chat(id) => !access.chats.contains(id),
        }
    }

    fn write(&self, on: bool, mut settings: Settings, mut access: AgentAccess) -> Result<()> {
        let (list, key) = match self {
            What::Switch(s) => {
                *(s.field)(&mut settings) = on;
                return settings.save();
            }
            What::Network(n) => (&mut access.networks, n),
            What::Chat(id) => (&mut access.chats, id),
        };
        list.retain(|x| x != key);
        if !on {
            list.push(key.clone());
        }
        access.save()
    }

    fn note(&self, store: &Store) -> Result<Option<Note>> {
        Ok(store.get_state(&noted(&self.key()))?.and_then(|n| serde_json::from_str(&n).ok()))
    }
}

/// Where the index keeps a note.
fn noted(key: &str) -> String {
    format!("changed:{key}")
}

/// What to note after a command changed something from `was` to `on`.
fn note_after(before: Option<Note>, was: bool, on: bool, guarded: bool, now: i64) -> Option<Note> {
    let (at, was) = before.map_or((now, was), |n| (n.at, n.was));
    if on != was {
        Some(Note { at, was, until: None })
    } else if guarded && !on {
        Some(Note { at, was, until: Some(now) })
    } else {
        None
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Turns something on or off. False if it already was.
pub fn set(store: &Store, what: &What, on: bool, by: By) -> Result<bool> {
    // The window and a command may change something at the same moment.
    let lock = std::fs::File::create(config::data_dir().join("settings.lock"))?;
    lock.lock()?;
    let (mut settings, access) = (Settings::load_strictly()?, AgentAccess::load()?);
    let was = what.get(&mut settings, &access);
    if was == on {
        return Ok(false);
    }
    let note = match by {
        By::Window => None,
        By::Command => note_after(what.note(store)?, was, on, what.guarded(), now()),
    };
    // The note first and for good last: nothing changes that nobody is told of.
    let tx = store.db.unchecked_transaction()?;
    match note {
        Some(n) => store.set_state(&noted(&what.key()), &serde_json::to_string(&n)?)?,
        None => forget(store, &what.key())?,
    }
    what.write(on, settings.clone(), access.clone())?;
    if let Err(e) = tx.commit() {
        what.write(was, settings, access)?;
        return Err(e.into());
    }
    Ok(true)
}

fn forget(store: &Store, key: &str) -> Result<()> {
    store.db.execute("DELETE FROM state WHERE key = ?1", [noted(key)])?;
    Ok(())
}

/// The user takes back what a command changed.
pub fn undo(store: &Store, what: &What) -> Result<()> {
    if let Some(n) = what.note(store)? {
        set(store, what, n.was, By::Window)?;
    }
    forget(store, &what.key())
}

/// The user has seen what a command changed, and leaves it.
pub fn seen(store: &Store, what: &What) -> Result<()> {
    forget(store, &what.key())
}

fn notes(store: &Store) -> Result<Vec<(String, Note)>> {
    let mut st = store.db.prepare("SELECT substr(key, 9), value FROM state WHERE key LIKE 'changed:%' ORDER BY key")?;
    let all = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(all.into_iter().filter_map(|(k, n)| Some((k, serde_json::from_str(&n).ok()?))).collect())
}

/// The user has looked at the settings: what they saw there is no news any
/// more. What let someone see more stays until they say so.
pub fn page_seen(store: &Store) -> Result<()> {
    for (key, n) in notes(store)? {
        if What::from_key(&key).map_or(true, |w| !w.guarded() || n.was) {
            forget(store, &key)?;
        }
    }
    Ok(())
}

/// What a command let others see, until the user has answered to it.
pub fn notices(r: &Reader) -> Result<Vec<Value>> {
    let mut out = vec![];
    for (key, n) in notes(r.store)? {
        let Ok(what) = What::from_key(&key) else { continue };
        if !what.guarded() || n.was {
            continue;
        }
        let over = n.until.is_some();
        let reads = |whom: &str| format!("Agents {} read {whom}{}", if over { "could" } else { "can" }, if over { "" } else { " again" });
        let (title, means) = match &what {
            What::Switch(Switch { guard: Some(g), .. }) => (if over { g.then } else { g.now }.to_string(), g.means),
            What::Switch(_) => continue,
            What::Network(n) => (reads(network_name(n)), ""),
            What::Chat(id) => {
                // It may be gone meanwhile.
                let title = r.chat_info(id).ok().and_then(|c| c["title"].as_str().map(|t| format!("“{t}”")));
                (reads(title.as_deref().unwrap_or("a chat")), "")
            }
        };
        out.push(json!({ "key": key, "title": title, "means": means, "at": time(n.at), "until": n.until.map(time) }));
    }
    Ok(out)
}

/// Why something that is on doesn't happen, and what helps: `get-sokki` or
/// `open-sokki`.
fn waits(name: &str, store: &Store) -> Option<(&'static str, &'static str)> {
    let there = sokki::app_there();
    let get = if there { "open-sokki" } else { "get-sokki" };
    let old = "Starts as soon as Sokki is up to date. The one on this Mac is too old.";
    match name {
        "voice-text" if sokki::transcriber().is_none() => {
            Some((if there { old } else { "Needs Sokki, a free app that writes down what is said on this Mac." }, get))
        }
        "voice-check" if sokki::transcriber().is_none() => Some(("Needs Sokki, which writes the voice messages down first.", "")),
        "voice-check" if !Settings::load().voice_text => Some(("Voice messages aren’t written down now, so there is nothing to check.", "")),
        "voice-check" if sokki::tidier().is_none() => Some((old, "open-sokki")),
        "voice-check" if Settings::load().ask_claude && crate::claude_failed(store) => Some((
            "Waits: Claude didn’t answer the last time. It isn’t installed on this Mac, nobody is signed in to it, or its limit is reached. Until then the text stays as Sokki wrote it.",
            "",
        )),
        "sort-chats" if sokki::Model::installed().is_none() => Some((
            if there { "Needs the language model that Sokki loads for meetings." } else { "Needs Sokki, a free app, and its language model on this Mac." },
            get,
        )),
        _ => None,
    }
}

/// The networks there is a setting for: with chats, with an account, or kept
/// from agents already.
fn networks(r: &Reader, access: &AgentAccess) -> Result<Vec<String>> {
    let all = Reader { store: r.store, owner: r.owner.clone(), blocked: Default::default(), pictures: false };
    let mut found: BTreeSet<String> = all.networks()?.into_iter().collect();
    found.extend(access.networks.iter().cloned());
    found.extend(config::BRIDGES.iter().map(|(b, _)| b.to_string()).filter(|b| config::provisioning_secret(b).is_some()));
    Ok(found.into_iter().collect())
}

/// Every setting and how it is now.
pub fn list(r: &Reader) -> Result<Vec<Value>> {
    let (mut settings, access) = (Settings::load_strictly()?, AgentAccess::load()?);
    let mut usual = Settings::default();
    let changed = |what: &What| Ok::<_, anyhow::Error>(what.note(r.store)?.filter(|n| n.until.is_none()).map(|n| time(n.at)));
    let mut out = vec![];
    for s in &SWITCHES {
        let waits = waits(s.name, r.store);
        out.push(json!({
            "name": s.name,
            "on": *(s.field)(&mut settings),
            "usually": *(s.field)(&mut usual),
            "title": s.title,
            "about": s.about,
            "part": s.part,
            "protects_you": s.guard.is_some(),
            "waits": waits.map(|(why, _)| why),
            "helps": waits.map(|(_, helps)| helps).filter(|h| !h.is_empty()),
            "changed": changed(&What::Switch(s))?,
        }));
    }
    for n in networks(r, &access)? {
        let what = What::Network(n.clone());
        out.push(json!({
            "name": what.key(),
            "on": what.get(&mut settings, &access),
            "usually": true,
            "title": format!("Agents may read {}", network_name(&n)),
            "about": "Off: they see nothing of it, neither chats nor people. A chat you kept from them yourself stays hidden either way.",
            "part": ACCOUNTS,
            "network": n,
            "protects_you": true,
            "waits": null,
            "helps": null,
            "changed": changed(&what)?,
        }));
    }
    Ok(out)
}

/// The setting someone typed the name of.
pub fn named(typed: &str, r: &Reader) -> Result<What> {
    let there = networks(r, &AgentAccess::load()?)?;
    if let Some(n) = typed.strip_prefix(AGENTS)
        && (config::BRIDGES.iter().any(|(b, _)| *b == n) || there.iter().any(|t| t == n))
    {
        return Ok(What::Network(n.into()));
    }
    if let Some(s) = SWITCHES.iter().find(|s| s.name == typed) {
        return Ok(What::Switch(s));
    }
    let all = SWITCHES.iter().map(|s| s.name.to_string()).chain(there.iter().map(|n| format!("{AGENTS}{n}")));
    bail!("no setting is called {typed:?}; there are {}", all.collect::<Vec<_>>().join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_in_the_file_is_in_the_list_once() {
        let as_json = |s: &Settings| serde_json::to_value(s).unwrap().as_object().unwrap().clone();
        let usual = as_json(&Settings::default());
        let mut found = vec![];
        for s in &SWITCHES {
            let mut other = Settings::default();
            let field = (s.field)(&mut other);
            *field = !*field;
            let now = as_json(&other);
            let changed: Vec<_> = now.iter().filter(|(k, v)| usual[*k] != **v).map(|(k, _)| k.clone()).collect();
            assert_eq!(changed.len(), 1, "{}", s.name);
            found.extend(changed);
        }
        found.sort();
        let mut all: Vec<_> = usual.keys().cloned().collect();
        all.sort();
        assert_eq!(found, all, "each field of Settings has one switch");
    }

    #[test]
    fn what_protects_the_user_is_off_until_they_say_so() {
        let mut usual = Settings::default();
        for s in SWITCHES.iter().filter(|s| s.guard.is_some()) {
            assert!(!*(s.field)(&mut usual), "{}", s.name);
        }
        assert!(SWITCHES.iter().any(|s| s.name == "voice-check" && s.guard.is_some()));
    }

    #[test]
    fn the_readme_says_that_agents_can_set_things_and_names_each() {
        let readme = include_str!("../../../README.md");
        assert!(readme.contains("corvy settings"));
        for s in &SWITCHES {
            assert!(readme.contains(&format!("`{}`", s.name)), "{} is missing", s.name);
        }
    }

    #[test]
    fn a_note_keeps_how_the_user_had_it() {
        let note = |at, was, until| Some(Note { at, was, until });
        // An agent lets others see more: the user hears of it, …
        let open = note_after(None, false, true, true, 1);
        assert_eq!(open, note(1, false, None));
        // … also when it is over before they looked, and from when to when.
        let over = note_after(open, true, false, true, 5);
        assert_eq!(over, note(1, false, Some(5)));
        assert_eq!(note_after(over, false, true, true, 7), note(1, false, None));
        // The other way round, and for everything else, back is back.
        let tight = note_after(None, true, false, true, 1);
        assert_eq!(tight, note(1, true, None));
        assert_eq!(note_after(tight, false, true, true, 5), None);
        assert_eq!(note_after(note(1, false, None), true, false, false, 5), None);
    }
}
