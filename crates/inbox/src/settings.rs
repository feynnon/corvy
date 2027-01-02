//! What the user can set, in one list. The settings in the window, `corvy
//! settings` and its help are all made from it, so none of them can lack one.
//! What is set lies in `settings.json`, and for what agents may read in
//! `agent-access.json`. Each is on or off.
//!
//! What a command changed, or another program at the door (door.rs), is noted in the
//! index until the user has seen it in the window. Whatever a command turns on that lets others see more is always
//! noted, whoever turned it off before. So is the end of a space.
//!
//! What stands with one chat (muted, pinned, its workspace) is not in here:
//! change.rs has commands for it.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::config::{self, AgentAccess, Settings};
use crate::map;
use crate::network_name;
use crate::query::{time, Reader};
use crate::sokki;
use crate::speech::megabytes;
use crate::store::{Store, PRIVATE};
use crate::{Pause, Speech};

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
    /// What it costs, in a few words beside its title.
    tag: &'static str,
    now: &'static str,
    /// If it was turned off again before they saw it.
    then: &'static str,
    means: &'static str,
}

const LEAVES: &str = "Leaves this Mac";
const MESSAGES: &str = "Voice messages and pictures";
const CHATS: &str = "Chats";
const ACCOUNTS: &str = "Accounts";
const APP: &str = "This app";

/// What applies to all of Corvy. `agents.NETWORK` comes on top, for each network.
pub const SWITCHES: [Switch; 8] = [
    Switch {
        name: "voice-text",
        part: MESSAGES,
        title: "Write down voice messages",
        about: "The words show below the sound, and search finds them. This happens on this Mac. It downloads 550 MB from GitHub once, unless you have Sokki.",
        field: |s| &mut s.voice_text,
        guard: None,
    },
    Switch {
        name: "voice-check",
        part: MESSAGES,
        title: "Check voice messages with Claude",
        about: "Corrects misheard words. The text of voice messages, the names in the chat and the words in Sokki’s dictionary go to Anthropic, and names are looked up on the web. Chats kept from agents are left out.",
        field: |s| &mut s.ask_claude,
        guard: Some(Guard {
            tag: LEAVES,
            now: "Voice messages are now checked with Claude",
            then: "Voice messages were checked with Claude",
            means: "Their text leaves this Mac.",
        }),
    },
    Switch {
        name: "voice-record",
        part: MESSAGES,
        title: "Record voice messages",
        about: "Adds the button Voice (⇧⌘D) in chats that take voice messages.",
        field: |s| &mut s.record_voice,
        guard: None,
    },
    Switch {
        name: "picture-text",
        part: MESSAGES,
        title: "Read the text in pictures",
        about: "Search then finds it. This happens on this Mac.",
        field: |s| &mut s.picture_text,
        guard: None,
    },
    Switch {
        name: "sort-chats",
        part: CHATS,
        title: "Sort new chats into Work and Private",
        about: "Once an hour, on this Mac. What you sorted yourself stays where it is.",
        field: |s| &mut s.sort_chats,
        guard: None,
    },
    Switch {
        name: "maps",
        part: CHATS,
        title: "Show places on a map",
        about: "Loads the map from OpenFreeMap, a free service, when you look at a place. It learns your internet address and the area, 4 to 20 km across, but not the place, the chat or who sent it. Who sent the place can find out that you looked, and near which large city. Turning this off deletes the maps on this Mac.",
        field: |s| &mut s.maps,
        guard: Some(Guard {
            tag: LEAVES,
            now: "Places are now shown on a map",
            then: "Places were shown on a map",
            means: "OpenFreeMap learns their area and your internet address.",
        }),
    },
    Switch {
        name: "whatsapp-online",
        part: CHATS,
        title: "Show who is online and typing on WhatsApp",
        about: "While you look at a WhatsApp chat in Corvy, others see you online and your phone gets no WhatsApp notifications.",
        field: |s| &mut s.whatsapp_online,
        guard: Some(Guard {
            tag: "Others see you online",
            now: "Corvy now shows who is online on WhatsApp",
            then: "Corvy showed who was online on WhatsApp",
            means: "While you look at a WhatsApp chat in Corvy, others see you online and your phone gets no WhatsApp notifications.",
        }),
    },
    Switch {
        name: "updates",
        part: APP,
        title: "Look for a new version every day",
        about: "Asks GitHub. Nothing about you is sent.",
        field: |s| &mut s.look_for_updates,
        guard: None,
    },
];

/// Before the name of a network: whether agents may read it.
const AGENTS: &str = "agents.";
/// Before the id of a chat, in notes only.
const CHAT: &str = "chat:";
/// Before the id of a space, in notes only.
const SPACE: &str = "space:";

/// Something that is on or off.
#[derive(Clone)]
pub enum What {
    Switch(&'static Switch),
    /// Whether agents may read a network …
    Network(String),
    /// … or one chat.
    Chat(String),
    /// Whether a space is there, or was deleted.
    Space(String),
}

/// Who changes it.
#[derive(Clone, Copy, PartialEq)]
pub enum By<'a> {
    /// The user, in the window.
    Window,
    /// Anyone with a shell: the user or one of their agents.
    Command,
    /// Another program of the user, of this name.
    Program(&'a str),
}

/// What a command or another program changed, for the user to see. Times in ms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Note {
    at: i64,
    /// How the user had it.
    was: bool,
    /// It let someone see more until then, and is now as it was.
    until: Option<i64>,
    /// The program that did it. None: a command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<String>,
}

impl Note {
    /// Goes to the window and comes back with the user's answer: that is about
    /// this note, not about one a command wrote meanwhile.
    fn token(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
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
            What::Space(id) => format!("{SPACE}{id}"),
        }
    }

    /// The other way round, for what the window sends back.
    pub fn from_key(key: &str) -> Result<What> {
        if let Some(id) = key.strip_prefix(CHAT) {
            return Ok(What::Chat(id.into()));
        }
        if let Some(id) = key.strip_prefix(SPACE) {
            return Ok(What::Space(id.into()));
        }
        if let Some(n) = key.strip_prefix(AGENTS) {
            return Ok(What::Network(n.into()));
        }
        SWITCHES.iter().find(|s| s.name == key).map(What::Switch).with_context(|| format!("no setting is called {key:?}"))
    }

    /// Whether only the window turns it on: what agents see. Anyone can turn it off.
    pub fn is_locked(&self) -> bool {
        matches!(self, What::Network(_) | What::Chat(_))
    }

    /// Whether on lets someone see more than off.
    fn guarded(&self) -> bool {
        !matches!(self, What::Switch(Switch { guard: None, .. }) | What::Space(_))
    }

    /// How it is now. Reads only the file it is in, so that a broken one
    /// doesn't stand in the way of what is in the other.
    pub fn get(&self, store: &Store) -> Result<bool> {
        Ok(match self {
            What::Switch(s) => *(s.field)(&mut Settings::load_strictly()?),
            What::Network(n) => !AgentAccess::load()?.networks.contains(n),
            What::Chat(id) => !AgentAccess::load()?.chats.contains(id),
            What::Space(id) => store.spaces()?.iter().any(|s| s.id == *id),
        })
    }

    fn write(&self, store: &Store, on: bool) -> Result<()> {
        let hide = |list: &mut Vec<String>, key: &String| {
            list.retain(|x| x != key);
            if !on {
                list.push(key.clone());
            }
        };
        if let What::Switch(s) = self {
            let mut settings = Settings::load_strictly()?;
            *(s.field)(&mut settings) = on;
            settings.save()?;
            // They tell which areas were looked at.
            return if settings.maps { Ok(()) } else { map::forget() };
        }
        if let What::Space(id) = self {
            return if on { store.restore_space(id) } else { store.delete_space(id) };
        }
        let mut access = AgentAccess::load()?;
        match self {
            What::Network(n) => hide(&mut access.networks, n),
            What::Chat(id) => hide(&mut access.chats, id),
            What::Switch(_) | What::Space(_) => {}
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

/// The same for a space that was deleted.
pub(crate) fn noted_space(id: &str) -> String {
    noted(&What::Space(id.into()).key())
}

/// What to note after a command, or the program `by`, changed something from `was` to `on`.
fn note_after(before: Option<Note>, was: bool, on: bool, guarded: bool, by: Option<String>, now: i64) -> Option<Note> {
    if guarded && on {
        // Always news, also if the user had it on before a command turned it
        // off: that was their last word.
        let at = before.filter(|n| !n.was).map_or(now, |n| n.at);
        return Some(Note { at, was: false, until: None, by });
    }
    let (at, was, turned_on) = before.map_or((now, was, None), |n| (n.at, n.was, n.by));
    if on != was {
        Some(Note { at, was, until: None, by })
    } else if guarded && !on {
        // Who let someone see more, not who ended that.
        Some(Note { at, was, until: Some(now), by: turned_on })
    } else {
        None
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// The window and commands may change something at the same moment: one after
/// the other. Until the result is dropped.
fn alone() -> Result<std::fs::File> {
    let lock = std::fs::File::create(config::data_dir().join("settings.lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// Turns something on or off. False if it already was.
pub fn set(store: &Store, what: &What, on: bool, by: By) -> Result<bool> {
    let _alone = alone()?;
    change(store, what, on, by)
}

/// The same for someone who holds the lock.
fn change(store: &Store, what: &What, on: bool, by: By) -> Result<bool> {
    let was = what.get(store)?;
    if was == on {
        return Ok(false);
    }
    let before = what.note(store)?;
    let note = match by {
        By::Window => None,
        By::Command => note_after(before.clone(), was, on, what.guarded(), None, now()),
        By::Program(name) => note_after(before.clone(), was, on, what.guarded(), Some(name.into()), now()),
    };
    // A new note first and an old one gone last: whatever happens in between,
    // nothing is changed that the user isn't told of.
    if note.is_some() {
        remember(store, what, note.as_ref())?;
    }
    let done = what.write(store, on);
    if let Err(e) = done {
        if note.is_some() {
            remember(store, what, before.as_ref())?;
        }
        return Err(e);
    }
    if note.is_none()
        && let Err(e) = remember(store, what, None)
    {
        what.write(store, was)?;
        return Err(e);
    }
    if matches!(what, What::Switch(Switch { name: "voice-check", .. })) && on {
        store.check_again()?;
    }
    // An open window looks again when the index changes, and it may have
    // looked between the note and the file.
    store.set_state("settings_at", &now().to_string())?;
    Ok(true)
}

fn remember(store: &Store, what: &What, note: Option<&Note>) -> Result<()> {
    match note {
        Some(n) => store.set_state(&noted(&what.key()), &n.token()),
        None => store.db.execute("DELETE FROM state WHERE key = ?1", [noted(&what.key())]).map(|_| ()).map_err(Into::into),
    }
}

/// The user's answer to a note: `undo` takes back what the command changed,
/// else it stays. False if a command has written another one since: that one
/// they haven't seen.
pub fn answer(store: &Store, what: &What, note: &str, undo: bool) -> Result<bool> {
    let _alone = alone()?;
    let Some(n) = what.note(store)?.filter(|n| n.token() == note) else { return Ok(false) };
    if undo {
        change(store, what, n.was, By::Window)?;
    }
    remember(store, what, None)?;
    Ok(true)
}

fn notes(store: &Store) -> Result<Vec<(String, Note)>> {
    let mut st = store.db.prepare("SELECT substr(key, 9), value FROM state WHERE key LIKE 'changed:%' ORDER BY key")?;
    let all = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(all.into_iter().filter_map(|(k, n)| Some((k, serde_json::from_str(&n).ok()?))).collect())
}

/// The user has looked at the settings. What they saw there (`shown`: the notes)
/// is no news any more, and neither is that a chat was hidden: no row says so.
/// What let someone see more stays until they answer.
pub fn page_seen(store: &Store, shown: &[String]) -> Result<()> {
    let _alone = alone()?;
    for (key, n) in notes(store)? {
        let Ok(what) = What::from_key(&key) else { continue };
        let seen = matches!(what, What::Chat(_)) || shown.contains(&n.token());
        if seen && (n.was || !what.guarded()) {
            remember(store, &what, None)?;
        }
    }
    Ok(())
}

/// What a command let others see, and the spaces it deleted, until the user has
/// answered to it.
pub fn notices(r: &Reader) -> Result<Vec<Value>> {
    let mut out = vec![];
    for (key, n) in notes(r.store)? {
        let Ok(what) = What::from_key(&key) else { continue };
        if let What::Space(id) = &what {
            if let Some(gone) = r.store.deleted_spaces()?.iter().find(|s| s.id == *id) {
                let private = r.store.spaces()?.into_iter().find(|s| s.id == PRIVATE).map(|s| s.name).unwrap_or_default();
                let (title, means) = (format!("“{}” was deleted", gone.name), format!("Its chats are in {private} now."));
                out.push(json!({ "key": key, "title": title, "means": means, "at": time(n.at), "until": null, "note": n.token() }));
            }
            continue;
        }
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
            What::Space(_) => continue,
        };
        out.push(json!({ "key": key, "title": title, "means": means, "at": time(n.at), "until": n.until.map(time), "by": n.by, "note": n.token() }));
    }
    Ok(out)
}

/// Why something that is on doesn't happen, and what helps: `get-sokki` or
/// `open-sokki`.
fn waits(name: &str, store: &Store) -> Option<(Cow<'static, str>, &'static str)> {
    let there = sokki::app_there();
    let get = if there { "open-sokki" } else { "get-sokki" };
    let old = "Sokki on this Mac is too old. Update it, then this starts.";
    let on = Settings::load();
    let says = |why: &'static str, helps| Some((Cow::from(why), helps));
    match name {
        "voice-text" if on.voice_text => match crate::speech(store) {
            Speech::Works => None,
            // First of all what the user can do something about.
            Speech::Loading(have, all, None) if sokki::transcriber().is_some() => Some((
                format!("Sokki can’t write anything down right now. Open it to see why. Corvy is downloading what it needs to do it without Sokki: {} of {} MB.", have / 1_000_000, megabytes(all)).into(),
                "open-sokki",
            )),
            Speech::Loading(..) | Speech::Stuck if sokki::transcriber().is_some() => says(
                "Sokki can’t write anything down right now. Open it to see why.",
                "open-sokki",
            ),
            Speech::Loading(have, all, None) => {
                Some((format!("Downloading what it needs: {} of {} MB.", have / 1_000_000, megabytes(all)).into(), ""))
            }
            Speech::Loading(_, _, Some(Pause::Metered)) => says(
                "Waits for a connection without a data limit to download 550 MB.",
                "",
            ),
            Speech::Loading(..) if !crate::speech::fits() => {
                says("Your disk is too full for what this needs. Make about 2 GB of room.", "")
            }
            Speech::Loading(..) => {
                says("The download didn’t work. Check your internet connection. Corvy keeps trying.", "")
            }
            Speech::Stuck => says("Nothing can be written down right now. Check whether your disk is full.", ""),
            Speech::Nobody => says(if there { old } else { "Needs Sokki, a free app that writes down what is said on this Mac." }, get),
        },
        "voice-check" if sokki::transcriber().is_none() => says("Needs Sokki, a free app that looks for such words with your Claude.", if there { get } else { "get-sokki" }),
        "voice-check" if !on.voice_text => says("Turn on “Write down voice messages” first.", ""),
        "voice-check" if sokki::tidier().is_none() => says(old, "open-sokki"),
        "voice-check" if on.ask_claude && crate::claude_failed(store) => says(
            "Claude didn’t answer last time. Check that it is installed on this Mac, that you are signed in, and that its limit isn’t reached.",
            "",
        ),
        "sort-chats" if sokki::Model::installed().is_none() && !sokki::model_fits() => {
            says("Not on this Mac: it needs Apple silicon and 12 GB of memory.", "")
        }
        "sort-chats" if sokki::Model::installed().is_none() => {
            says(if there { "Needs the language model Sokki uses for meetings. Load it there." } else { "Needs Sokki, a free app, and its language model on this Mac." }, get)
        }
        _ => None,
    }
}

/// The networks there is a setting for: with chats, with an account, or kept
/// from agents already.
fn networks(r: &Reader, access: &AgentAccess) -> Result<Vec<String>> {
    let all = Reader { store: r.store, owner: r.owner.clone(), blocked: Default::default(), pictures: false };
    let mut found: BTreeSet<String> = all.networks()?.into_iter().collect();
    found.extend(access.networks.iter().cloned());
    found.extend(config::BRIDGES.iter().map(|b| b.to_string()).filter(|b| config::provisioning_secret(b).is_some()));
    Ok(found.into_iter().collect())
}

/// Every setting and how it is now, and why some are missing: a file that
/// can't be read says nothing about what is in the other.
pub fn list(r: &Reader) -> Result<(Vec<Value>, Vec<String>)> {
    let (mut out, mut trouble) = (vec![], vec![]);
    let noted = |what: &What| Ok::<_, anyhow::Error>(what.note(r.store)?.filter(|n| n.until.is_none()));
    let mut usual = Settings::default();
    match Settings::load_strictly() {
        Err(e) => trouble.push(format!("{e:#}. Until then voice messages and pictures aren’t read, new chats aren’t sorted, and places have no map.")),
        Ok(mut settings) => {
            let whatsapp = networks(r, &AgentAccess::default())?.iter().any(|n| n == crate::viewing::NETWORK);
            for s in SWITCHES.iter().filter(|s| s.name != "whatsapp-online" || whatsapp) {
                let waits = waits(s.name, r.store);
                let note = noted(&What::Switch(s))?;
                out.push(json!({
                    "name": s.name,
                    "on": *(s.field)(&mut settings),
                    "usually": *(s.field)(&mut usual),
                    "title": s.title,
                    "about": s.about,
                    "part": s.part,
                    "protects_you": s.guard.is_some(),
                    "tag": s.guard.as_ref().map(|g| g.tag),
                    "waits": waits.as_ref().map(|(why, _)| why),
                    "helps": waits.as_ref().map(|(_, helps)| helps).filter(|h| !h.is_empty()),
                    "changed": note.as_ref().map(|n| time(n.at)),
                    "by": note.as_ref().and_then(|n| n.by.clone()),
                    "note": note.map(|n| n.token()),
                }));
            }
        }
    }
    match AgentAccess::load() {
        Err(e) => trouble.push(format!("{e:#}. Until then they see nothing.")),
        Ok(access) => {
            for n in networks(r, &access)? {
                let what = What::Network(n.clone());
                let note = noted(&what)?;
                out.push(json!({
                    "name": what.key(),
                    "on": !access.networks.contains(&n),
                    "usually": true,
                    "title": format!("Agents may read {}", network_name(&n)),
                    "about": "If this is off, they see none of its chats or people. Chats you kept from them one by one stay hidden either way.",
                    "part": ACCOUNTS,
                    "network": n,
                    "protects_you": true,
                    "waits": null,
                    "helps": null,
                    "changed": note.as_ref().map(|n| time(n.at)),
                    "by": note.as_ref().and_then(|n| n.by.clone()),
                    "note": note.map(|n| n.token()),
                }));
            }
        }
    }
    Ok((out, trouble))
}

/// The setting someone typed the name of.
pub fn named(typed: &str, r: &Reader) -> Result<What> {
    if let Some(s) = SWITCHES.iter().find(|s| s.name == typed) {
        return Ok(What::Switch(s));
    }
    let there = networks(r, &AgentAccess::load()?)?;
    if let Some(n) = typed.strip_prefix(AGENTS)
        && (config::BRIDGES.contains(&n) || there.iter().any(|t| t == n))
    {
        return Ok(What::Network(n.into()));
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
    fn of_what_protects_the_user_while_off_only_claude_is_off_from_the_start() {
        let mut usual = Settings::default();
        let guarded: Vec<_> = SWITCHES.iter().filter(|s| s.guard.is_some()).map(|s| (s.name, *(s.field)(&mut usual))).collect();
        assert_eq!(guarded, [("voice-check", false), ("maps", true), ("whatsapp-online", true)]);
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
        let note = |at, was, until| Some(Note { at, was, until, by: None });
        let note_after = |before, was, on, guarded, now| note_after(before, was, on, guarded, None, now);
        // An agent lets others see more: the user hears of it, …
        let open = note_after(None, false, true, true, 1);
        assert_eq!(open, note(1, false, None));
        // … also when it is over before they looked, and from when to when.
        let over = note_after(open, true, false, true, 5);
        assert_eq!(over, note(1, false, Some(5)));
        assert_eq!(note_after(over, false, true, true, 7), note(1, false, None));
        // One turned it off, and another one turns it on again: that isn't back
        // to how the user had it, off was their last word.
        let tight = note_after(None, true, false, true, 1);
        assert_eq!(tight, note(1, true, None));
        assert_eq!(note_after(tight, false, true, true, 5), note(5, false, None));
        // For everything else, back is back.
        assert_eq!(note_after(note(1, false, None), true, false, false, 5), None);
        assert_eq!(note_after(note(1, true, None), false, true, false, 5), None);
    }

    #[test]
    fn a_note_says_which_program_it_was() {
        let phone = || Some("Phone".to_string());
        let on = note_after(None, false, true, true, phone(), 1).unwrap();
        assert_eq!((on.by.as_deref(), on.until), (Some("Phone"), None));
        // A command ends it: it was still the phone that let someone see more.
        let over = note_after(Some(on), true, false, true, None, 5).unwrap();
        assert_eq!((over.by.as_deref(), over.until), (Some("Phone"), Some(5)));
        // Now a command does.
        assert_eq!(note_after(Some(over), false, true, true, None, 7).unwrap().by, None);
        // One from before there were programs is still understood, and goes back as it was.
        let old = r#"{"at":1,"was":false,"until":null}"#;
        assert_eq!(serde_json::from_str::<Note>(old).unwrap().token(), old);
    }
}
