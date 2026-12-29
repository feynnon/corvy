//! The commands that change something in Corvy: what the user can set, and
//! where a chat stands. They do what the window does, through the same
//! functions, and nothing of it reaches a network. Each says the way back.
//!
//! An agent may call them when the user asks for it. What the user decided is
//! never overwritten without a word: the window shows it, or the agent has to
//! say that the user asked.

use anyhow::{bail, Context, Result};
use jiff::civil::{Date, Time, Weekday};
use jiff::{Span, ZonedDateTime};
use serde_json::{json, Value};

use crate::cli::{me, print, Command, Given, Opt, HIDDEN, NETWORK};
use crate::config::{self, AgentAccess, Owner};
use crate::kinds::in_a_line;
use crate::network_name;
use crate::query::{parse_time, time, ChatFilter, Reader};
use crate::settings::{self, By, What};
use crate::store::{Label, Put, Store, PRIVATE};

const JSON: Opt = ("json", "", "For programs");
const A_CHAT: &str = "\
CHAT: its id from `chats`, or its name if only one chat has it (in quotes, if
it has several words).";

pub const COMMANDS: &[Command] = &[
    Command {
        name: "settings",
        words: "[NAME] [on|off]",
        does: "Everything that can be set, one of them, or change it",
        options: &[JSON],
        answer: "\
What a command changes applies at once, also in an open window, which says so.
Settings that protect the user are marked. Agents: turn one of those on only if
the user asks for exactly that. The window tells the user, with a way back.
What belongs to one chat has commands of its own: mute, pin, snooze, settle,
workspace, agents.",
    },
    Command {
        name: "mute",
        words: "CHAT [off]",
        does: "New messages arrive, but the chat stays out of the way",
        options: &[NETWORK, HIDDEN],
        answer: "",
    },
    Command {
        name: "pin",
        words: "CHAT [off]",
        does: "Keep a chat on top of the list",
        options: &[NETWORK, HIDDEN],
        answer: "",
    },
    Command {
        name: "snooze",
        words: "CHAT UNTIL|off",
        does: "Away until then, or until the next message",
        options: &[NETWORK, HIDDEN],
        answer: "\
UNTIL: 45m, 2h or 3d from now; 18:00 (the next one); tomorrow or monday (at 9),
\"tomorrow 14:00\"; 2026-12-14 or 2026-12-14T10:00; forever (until the user wakes
it, or a message comes).",
    },
    Command {
        name: "settle",
        words: "CHAT [off]",
        does: "Done for now; the next message brings the chat back",
        options: &[NETWORK, HIDDEN],
        answer: "",
    },
    Command {
        name: "workspace",
        words: "CHAT SPACE",
        does: "Put a chat into Work, Private or a space of the user's own",
        options: &[
            ("user-asked", "", "The user said so. It then counts as their own choice, also instead of one they made before"),
            ("reason", "TEXT", "What in the chat shows it, in a few words; the user sees it when they check"),
            NETWORK,
            HIDDEN,
        ],
        answer: "\
SPACE: work, private, or another name from `spaces`.
Without --user-asked it counts as sorted by an agent: the user can check it in
the window, and a chat they have decided themselves stays where it is.",
    },
    Command {
        name: "spaces",
        words: "[add NAME]",
        does: "The spaces that chats are in; make, rename or delete one",
        options: &[("user-asked", "", "The user said so: needed to rename or delete one, and for one they deleted to come back"), JSON, HIDDEN],
        answer: "\
spaces                   which there are, with their chats and unread messages
spaces add NAME          a new one; one that was deleted comes back with its chats
spaces rename NAME NEW   its chats stay in it
spaces delete NAME       its chats are in Private then; Private itself stays
A name of several words is put in quotes. For programs, Work and Private are
still called work and private after they were renamed.",
    },
    Command {
        name: "agents",
        words: "CHAT on|off",
        does: "Whether agents may read a chat",
        options: &[HIDDEN],
        answer: "\
For a whole network: settings agents.NETWORK on|off. Agents: turn it on only if
the user asks for exactly that. The window tells them. A chat that is kept from
agents is found by its id or its whole name, if no other hidden one has it.",
    },
];

/// What there is to know about a command besides its table.
pub fn more(c: &Command) -> String {
    let mut out = String::new();
    if c.name == "settings" {
        out.push_str("\nNAME:\n");
        for s in &settings::SWITCHES {
            out.push_str(&format!("  {:<16} {}\n", s.name, s.title()));
        }
        out.push_str("  agents.NETWORK   Agents may read whatsapp, signal, slack, …\n");
    }
    if c.words.contains("CHAT") {
        out.push_str(&format!("\n{A_CHAT}\n"));
    }
    if !c.answer.is_empty() {
        out.push_str(&format!("\n{}\n", c.answer));
    }
    out
}

/// Runs one of them and prints what it did.
pub fn run(g: &Given) -> Result<()> {
    let owner = Owner::load()?;
    let store = Store::open(&config::index_path())?;
    let said = match g.command.name {
        "settings" => {
            let r = Reader { store: &store, owner: owner.user_id, blocked: Default::default(), pictures: false };
            set(g, &r)?
        }
        "workspace" => workspace(g, &store, &owner)?,
        "spaces" => spaces(g, &store, &owner)?,
        "agents" => agents(g, &store, &owner)?,
        _ => place(g, &store, &owner)?,
    };
    print(&format!("{said}\n"))
}

// --- settings ---------------------------------------------------------------

fn set(g: &Given, r: &Reader) -> Result<String> {
    let json = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let words: Vec<&str> = g.words.iter().map(String::as_str).collect();
    let (name, value) = match words[..] {
        [] => {
            let (all, trouble) = settings::list(r)?;
            return Ok(if g.has("json") { json(&json!({ "settings": all, "trouble": trouble })) } else { table(&all, &trouble) });
        }
        [name] => (name, None),
        [name, value] => (name, Some(value)),
        _ => return Err(g.usage()),
    };
    let what = settings::named(name, r)?;
    let to = match value {
        None => None,
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(other) => bail!("{name} is on or off, not {other:?}"),
    };
    let did = to.map(|to| settings::set(r.store, &what, to, By::Command)).transpose()?;
    let is = if what.get(r.store)? { "on" } else { "off" };
    // A network without chats or an account isn't in the list.
    let now = settings::list(r)?.0.into_iter().find(|s| s["name"] == name);
    let now = now.unwrap_or_else(|| json!({ "name": name, "on": is == "on", "protects_you": true }));
    if g.has("json") {
        return Ok(json(&now));
    }
    let waits = now["waits"].as_str().map(|w| format!("\n{w}")).unwrap_or_default();
    Ok(match did {
        None => {
            let text = |key: &str| now[key].as_str().filter(|t| !t.is_empty()).map(|t| format!("\n{t}")).unwrap_or_default();
            let guarded = if now["protects_you"] == true { "\nOff protects the user. Agents: turn it on only if the user asks for exactly that." } else { "" };
            format!("{name} is {is}.{}{}{waits}{guarded}", text("title"), text("about"))
        }
        Some(false) => format!("{name} is {is} already; nothing changed.{waits}"),
        Some(true) => {
            let told = if now["protects_you"] == true && to == Some(true) { " The window tells the user." } else { "" };
            format!("{name} is {is} now.{told}\nBack: {} settings {name} {}{waits}", me(), if is == "on" { "off" } else { "on" })
        }
    })
}

/// Every setting with its value and what it does, to read.
fn table(all: &[Value], trouble: &[String]) -> String {
    let text = |s: &Value, key: &str| s[key].as_str().unwrap_or("").to_string();
    let mut out = String::new();
    for s in all {
        let (on, mark) = (if s["on"] == true { "on" } else { "off" }, if s["protects_you"] == true { "*" } else { "" });
        out.push_str(&format!("{:<17} {on:<4}{}{mark}\n", text(s, "name"), text(s, "title")));
        // The same for every network: said once, below.
        let about = if s["network"].is_string() { String::new() } else { text(s, "about") };
        for line in [about, text(s, "waits")].iter().filter(|l| !l.is_empty()) {
            out.push_str(&format!("{:22}{line}\n", ""));
        }
    }
    if let Some(s) = all.iter().find(|s| s["network"].is_string()) {
        out.push_str(&format!("{:22}{}\n", "", text(s, "about")));
    }
    for t in trouble {
        out.push_str(&format!("\nSome are missing here: {t}\n"));
    }
    out.push_str(&format!(
        "\n* Off protects the user. Agents: turn it on only if the user asks for exactly that.\nChange one: {} settings NAME on|off",
        me()
    ));
    out
}

// --- spaces -----------------------------------------------------------------

fn spaces(g: &Given, store: &Store, owner: &Owner) -> Result<String> {
    let r = reader(g, store, owner)?;
    let words: Vec<&str> = g.words.iter().map(String::as_str).collect();
    let the_users = || match g.has("user-asked") {
        true => Ok(()),
        false => bail!("the spaces are the user's; they are renamed or deleted only if the user asks for it (--user-asked)"),
    };
    let back = |what: &str| format!("\nBack: {} spaces {what}", me());
    let said = match words[..] {
        [] => {
            let all = r.spaces()?;
            if g.has("json") {
                return Ok(serde_json::to_string_pretty(&json!({ "spaces": all }))?);
            }
            let lines = all.as_array().into_iter().flatten().map(|s| {
                let unread = s["unread"].as_i64().filter(|n| *n > 0).map(|n| format!(", {n} unread")).unwrap_or_default();
                let chats = if s["chats"] == 1 { "1 chat".into() } else { format!("{} chats", s["chats"]) };
                format!("{:<30} {chats}{unread}", s["name"].as_str().unwrap_or(""))
            });
            return Ok(lines.collect::<Vec<_>>().join("\n"));
        }
        ["add", name] => {
            let s = store.add_space(name, g.has("user-asked"))?;
            format!("“{}” is a space now.", s.name) + &back(&format!("delete {} --user-asked", quoted(&s.name)))
        }
        ["rename", name, new] => {
            the_users()?;
            let was = r.space(name)?;
            let s = store.rename_space(&was.id, new)?;
            format!("“{}” is called “{}” now.", was.name, s.name) + &back(&format!("rename {} {} --user-asked", quoted(&s.name), quoted(&was.name)))
        }
        ["delete", name] => {
            the_users()?;
            let s = r.space(name)?;
            settings::set(store, &What::Space(s.id.clone()), false, By::Command)?;
            format!("“{}” is deleted; its chats are in Private now. The window tells the user.", s.name) + &back(&format!("add {} --user-asked", quoted(&s.name)))
        }
        _ => return Err(g.usage()),
    };
    if g.has("json") { Ok(serde_json::to_string_pretty(&json!({ "spaces": r.spaces()? }))?) } else { Ok(said) }
}

/// As one word for a shell.
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

// --- one chat ---------------------------------------------------------------

struct Found {
    id: String,
    /// Someone else may have chosen it, so it is made fit for one line.
    title: String,
    network: String,
    state: String,
    workspace: String,
    /// Others that could have been meant, too.
    also: Vec<String>,
}

impl Found {
    /// Its id or its whole name.
    fn is(&self, who: &str) -> bool {
        self.id == who || self.title.to_lowercase() == who.to_lowercase()
    }

    /// Its name and where it is: people have the same name on several networks.
    fn quoted(&self) -> String {
        format!("“{}” on {}", self.title, network_name(&self.network))
    }

    /// What is said about it, and about those that the same words fit.
    fn is_now(&self, what: &str) -> String {
        let more = if self.also.len() > 5 { ", …" } else { "" };
        let also = self.also.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        let also = if also.is_empty() { also } else { format!("\nNot changed, though the name fits: {also}{more}") };
        format!("{} {what}{also}", self.quoted())
    }

    /// The command that takes something back. Single quotes: a shell would
    /// make something else of the ! in an id.
    fn back(&self, command: &str, value: &str) -> String {
        format!("\nBack: {} {command} '{}' {value}", me(), self.id)
    }
}

/// The reader for what is typed after a command: without what the user keeps
/// from agents, unless that is asked for.
fn reader<'a>(g: &Given, store: &'a Store, owner: &Owner) -> Result<Reader<'a>> {
    let access = AgentAccess::load()?;
    let blocked = if g.has("include-hidden") { AgentAccess::default() } else { access };
    Ok(Reader { store, owner: owner.user_id.clone(), blocked, pictures: false })
}

/// Every chat with these words in its name, or the one with this id.
fn chats(r: &Reader, network: Option<String>, who: &str) -> Result<Vec<Found>> {
    if who.trim().is_empty() {
        return Ok(vec![]);
    }
    // All of them, in pages: no page is longer than this.
    const PAGE: usize = 5000;
    let mut f = ChatFilter { network, limit: PAGE as i64, ..Default::default() };
    let mut all = vec![];
    while all.len() as i64 == f.offset {
        all.extend(r.list_chats(&f)?.as_array_mut().map(std::mem::take).unwrap_or_default());
        f.offset += f.limit;
    }
    let text = |c: &Value, key: &str| c[key].as_str().unwrap_or("").to_string();
    let found = |c: &Value| Found {
        id: text(c, "chat_id"),
        title: in_a_line(&text(c, "title")),
        network: text(c, "network"),
        state: text(c, "state"),
        workspace: text(c, "workspace"),
        also: vec![],
    };
    let part = who.to_lowercase();
    Ok(all.iter().map(found).filter(|f| f.id == who || f.title.to_lowercase().contains(&part)).collect())
}

/// The one chat that is meant: the id, else the only one of that name, else
/// the only one with the words in its name. None if there is none.
fn pick(mut all: Vec<Found>, who: &str) -> Result<Option<Found>> {
    let mut also = vec![];
    if all.iter().any(|f| f.is(who)) {
        also = all.iter().filter(|f| !f.is(who)).map(Found::quoted).collect();
        all.retain(|f| f.is(who));
    }
    if all.len() > 1 {
        let lines: String = all.iter().take(10).map(|f| format!("\n  '{}'  {} ({})", f.id, f.title, network_name(&f.network))).collect();
        bail!("{} chats are called something like {who:?}; use the id of the one that is meant:{lines}{}", all.len(), if all.len() > 10 { "\n  …" } else { "" });
    }
    Ok(all.pop().map(|f| Found { also, ..f }))
}

/// The chat a command is about. One that the user keeps from agents gets the
/// same answer as one that doesn't exist.
fn one(g: &Given, store: &Store, owner: &Owner, who: &str) -> Result<Found> {
    let r = reader(g, store, owner)?;
    let network = if g.command.name == "agents" { None } else { g.network(&r)? };
    pick(chats(&r, network, who)?, who)?.with_context(|| r.no_chat(who))
}

fn agents(g: &Given, store: &Store, owner: &Owner) -> Result<String> {
    let [who, value] = g.exactly()?;
    let c = match switch(value) {
        Some(true) => match kept(g, store, owner, who)? {
            Some(c) => c,
            None => return open_already(g, store, owner, who),
        },
        Some(false) => one(g, store, owner, who)?,
        None => return Err(g.usage()),
    };
    let on = value == "on";
    if !settings::set(store, &What::Chat(c.id.clone()), on, By::Command)? {
        return Ok(c.is_now("is kept from agents already; nothing changed."));
    }
    Ok(if on {
        c.is_now("is open to agents now. The window tells the user.") + &c.back("agents", "off")
    } else {
        c.is_now("is kept from agents now.") + &c.back("agents", "on")
    })
}

/// The chat that is kept from agents on its own and meant to be opened to them.
/// Without --include-hidden only one that is named in full, and nothing is said
/// about several: whoever tries out names would hear of chats, and the user not.
fn kept(g: &Given, store: &Store, owner: &Owner, who: &str) -> Result<Option<Found>> {
    let access = AgentAccess::load()?;
    let r = Reader { store, owner: owner.user_id.clone(), blocked: Default::default(), pictures: false };
    let mut all = chats(&r, None, who)?;
    all.retain(|f| access.hides(&f.id, Some(&f.network)));
    if g.has("include-hidden") {
        let c = pick(all, who)?;
        if let Some(c) = c.as_ref().filter(|c| access.networks.contains(&c.network)) {
            bail!("all of {} is kept from agents. For that: {} settings agents.{} on", network_name(&c.network), me(), c.network);
        }
        return Ok(c);
    }
    all.retain(|f| f.is(who) && !access.networks.contains(&f.network));
    Ok(if all.len() == 1 { all.pop() } else { None })
}

/// `agents CHAT on` where there is nothing to open, or it isn't clear what.
fn open_already(g: &Given, store: &Store, owner: &Owner, who: &str) -> Result<String> {
    let r = Reader { store, owner: owner.user_id.clone(), blocked: AgentAccess::load()?, pictures: false };
    if let Some(c) = pick(chats(&r, None, who)?, who)? {
        return Ok(c.is_now("is open to agents already; nothing changed."));
    }
    if g.has("include-hidden") {
        bail!("no chat {who:?} is kept from agents");
    }
    let whole = r.blocked.networks.iter().map(|n| format!(". All of {} is kept from them: {} settings agents.{n} on", network_name(n), me()));
    bail!("no single chat with the whole name {who:?} is kept from agents on its own; --include-hidden finds others{}", whole.collect::<String>())
}

fn switch(typed: &str) -> Option<bool> {
    match typed {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn workspace(g: &Given, store: &Store, owner: &Owner) -> Result<String> {
    let [who, to] = g.exactly()?;
    let r = reader(g, store, owner)?;
    let c = one(g, store, owner, who)?;
    let to = r.space(to)?;
    let asked = g.has("user-asked");
    let label = Label { workspace: to.id.clone(), by_you: asked, reason: g.get("reason").map(String::from), sure: true, seen: None };
    if !store.set_workspace(&c.id, &label)? {
        bail!("the user has decided where {} belongs; it changes only if they ask for it (--user-asked)", c.quoted());
    }
    let checks = if !asked && to.id != PRIVATE { " The user can check it in the window." } else { "" };
    let back = if c.workspace == to.id { String::new() } else { c.back("workspace", &format!("{}{}", quoted(&c.workspace), if asked { " --user-asked" } else { "" })) };
    Ok(c.is_now(&format!("is in {} now.{checks}", to.name)) + &back)
}

fn place(g: &Given, store: &Store, owner: &Owner) -> Result<String> {
    let name = g.command.name;
    let (who, value) = match g.words.as_slice() {
        [who] if name != "snooze" => (who, "on"),
        [who, value] => (who, value.as_str()),
        _ => return Err(g.usage()),
    };
    let now = ZonedDateTime::now();
    let until = if name == "snooze" && value != "off" { Some(wake(value, &now)?) } else { None };
    if until.is_none() && switch(value).is_none() {
        return Err(g.usage());
    }
    let c = one(g, store, owner, who)?;
    // What the chat is while this holds, and what the window calls it.
    let (state, how, undo, done) = match name {
        "mute" => ("muted", Put::Mute, Put::Unmute, "muted: new messages arrive, but it stays out of the way"),
        "pin" => ("pinned", Put::Pin, Put::Unpin, "pinned on top of the list"),
        "settle" => ("settled", Put::Settle, Put::Front, "settled; the next message brings it back"),
        _ => ("snoozed", Put::Snooze { until: until.unwrap_or_default() }, Put::Front, "snoozed"),
    };
    // The state says only one thing, and a pin can lie below another one.
    let is = if name == "pin" && value == "off" { store.pinned(&c.id)? } else { c.state == state };
    // As in the window: a muted chat stays in its group whatever else is done.
    if !is && c.state == "muted" && (name != "pin" || value == "on") {
        bail!("{} is muted. First: {} mute '{}' off", c.quoted(), me(), c.id);
    }
    if value == "off" {
        if !is {
            return Ok(c.is_now(&format!("isn’t {state}; nothing changed.")));
        }
        put(store, &c, undo, &now)?;
        return Ok(c.is_now(&format!("is no longer {state}.")));
    }
    if is && name != "snooze" {
        return Ok(c.is_now(&format!("is {state} already; nothing changed.")));
    }
    put(store, &c, how, &now)?;
    let when = until.map(|t| if t == FOREVER { " until the user wakes it, or a message comes".into() } else { format!(" until {}, or the next message", time(t)) });
    Ok(c.is_now(&format!("is {done}{}.", when.unwrap_or_default())) + &c.back(name, "off"))
}

fn put(store: &Store, c: &Found, how: Put, now: &ZonedDateTime) -> Result<()> {
    store.put(std::slice::from_ref(&c.id), how, now.timestamp().as_millisecond()).map(|_| ())
}

/// "Until I wake it" (places.js).
const FOREVER: i64 = 253_402_214_400_000;

/// When a snooze ends, in ms.
fn wake(typed: &str, now: &ZonedDateTime) -> Result<i64> {
    let typed = typed.trim().to_lowercase();
    if typed == "forever" {
        return Ok(FOREVER);
    }
    let morning = Time::constant(9, 0, 0, 0);
    let clock = |s: &str| Time::strptime("%H:%M", s).ok();
    let (day, hour) = typed.split_once(' ').map_or((typed.as_str(), None), |(d, h)| (d, Some(h)));
    let hour = hour.map(|h| clock(h).with_context(|| format!("{h:?} is no time of the day, such as 14:00"))).transpose()?;
    let days = match day {
        "today" if hour.is_some() => Some(0),
        "tomorrow" => Some(1),
        _ => weekday(day).map(|d| match i64::from(now.weekday().until(d)) {
            0 => 7,
            n => n,
        }),
    };
    let at = if let Some(days) = days {
        now.checked_add(Span::new().try_days(days)?)?.with().time(hour.unwrap_or(morning)).build()?
    } else if let Some(t) = clock(&typed) {
        let today = now.with().time(t).build()?;
        if today > *now { today } else { today.tomorrow()? }
    } else if let Some(n) = typed.get(..typed.len().saturating_sub(1)).and_then(|n| n.parse::<i64>().ok()).filter(|n| *n > 0) {
        let span = match &typed[typed.len() - 1..] {
            "m" => Span::new().try_minutes(n)?,
            "h" => Span::new().try_hours(n)?,
            "d" => Span::new().try_days(n)?,
            _ => bail!("{typed:?} is no time to wake a chat; {WAKES}"),
        };
        now.checked_add(span)?
    } else if let Ok(date) = typed.parse::<Date>() && typed.len() == 10 {
        now.with().date(date).time(morning).build()?
    } else {
        let t = parse_time(&typed.to_uppercase()).with_context(|| format!("{typed:?} is no time to wake a chat; {WAKES}"));
        let t = t.map_err(|e| anyhow::anyhow!("{e}"))?;
        jiff::Timestamp::from_millisecond(t)?.to_zoned_datetime(now.time_zone().clone())
    };
    if at <= *now {
        bail!("{typed:?} is over already");
    }
    Ok(at.timestamp().as_millisecond())
}

const WAKES: &str = "possible are 2h, 18:00, tomorrow, monday, 2026-12-14T10:00, forever";

fn weekday(name: &str) -> Option<Weekday> {
    use Weekday::*;
    Some(match name {
        "monday" => Monday,
        "tuesday" => Tuesday,
        "wednesday" => Wednesday,
        "thursday" => Thursday,
        "friday" => Friday,
        "saturday" => Saturday,
        "sunday" => Sunday,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snooze_ends_when_it_was_said() {
        // A Tuesday.
        let now: ZonedDateTime = "2026-12-29T16:41[Europe/Berlin]".parse().unwrap();
        for (typed, want) in [
            ("45m", "2026-12-29T17:26"),
            ("2h", "2026-12-29T18:41"),
            ("3d", "2027-01-01T16:41"),
            ("18:00", "2026-12-29T18:00"),
            ("08:30", "2026-12-30T08:30"),
            ("tomorrow", "2026-12-30T09:00"),
            ("Tomorrow 14:00", "2026-12-30T14:00"),
            ("today 20:15", "2026-12-29T20:15"),
            ("friday", "2027-01-01T09:00"),
            ("tuesday", "2027-01-05T09:00"),
            ("monday 07:30", "2027-01-04T07:30"),
            ("2027-02-01", "2027-02-01T09:00"),
            // The nights when the clocks change.
            ("2027-03-28", "2027-03-28T09:00"),
            ("2027-10-31", "2027-10-31T09:00"),
        ] {
            let at = jiff::Timestamp::from_millisecond(wake(typed, &now).unwrap()).unwrap().to_zoned_datetime(now.time_zone().clone());
            assert_eq!(at.strftime("%Y-%m-%dT%H:%M").to_string(), want, "{typed}");
        }
        assert_eq!(wake("forever", &now).unwrap(), FOREVER);
        assert_eq!(wake("2027-02-01T10:00", &now).unwrap(), parse_time("2027-02-01T10:00").unwrap());
        for wrong in ["", "soon", "2", "0h", "-2h", "2w", "25:00", "today", "tomorrow noon", "2026-12-01", "today 09:00", "ü"] {
            assert!(wake(wrong, &now).is_err(), "{wrong}");
        }
        assert!(format!("{:#}", wake("soon", &now).unwrap_err()).contains("tomorrow"), "says what is possible");
    }

    #[test]
    fn one_chat_is_meant_or_none() {
        let chat = |id: &str, title: &str| Found {
            id: id.into(), title: title.into(), network: "signal".into(), state: "active".into(), workspace: "private".into(), also: vec![],
        };
        let all = || vec![chat("!1:x", "Ada Example"), chat("!2:x", "Ada"), chat("!3:x", "Chess with Bo")];
        let id = |who: &str| pick(all(), who).map(|f| f.unwrap().id);
        assert_eq!(id("ada").unwrap(), "!2:x", "the whole name counts before a part of one");
        assert_eq!(id("!3:x").unwrap(), "!3:x");
        // Whoever meant the other one sees it in the answer.
        let adas = || all().into_iter().take(2).collect();
        let said = pick(adas(), "ada").unwrap().unwrap().is_now("is muted.");
        assert_eq!(said, "“Ada” on Signal is muted.\nNot changed, though the name fits: “Ada Example” on Signal");
        assert_eq!(pick(vec![chat("!1:x", "Ada Example")], "ada ex").unwrap().unwrap().is_now("is muted."), "“Ada Example” on Signal is muted.");
        assert_eq!(pick(vec![chat("!3:x", "Chess with Bo")], "chess").unwrap().unwrap().id, "!3:x");
        let many = pick(vec![chat("!1:x", "Ada Example"), chat("!4:x", "Ada Muster")], "ada").err().unwrap().to_string();
        assert!(many.contains("'!1:x'  Ada Example (Signal)") && many.contains("!4:x"), "{many}");
        assert!(pick(vec![], "Nobody").unwrap().is_none());
    }

    #[test]
    fn the_help_says_what_can_be_set_and_who_is_meant() {
        for c in COMMANDS {
            let help = crate::cli::help(c.name).unwrap();
            assert_eq!(help.contains("CHAT: its id"), !["settings", "spaces"].contains(&c.name), "{help}");
            assert!(!help.contains("The answer is JSON"));
        }
        let help = crate::cli::help("settings").unwrap();
        assert!(settings::SWITCHES.iter().all(|s| help.contains(s.name)), "{help}");
        assert!(help.contains("only if\nthe user asks for exactly that"));
    }
}
