//! Who the user knows, and everything about one person or one chat but the
//! messages. Worked out when asked for; nothing of it is stored.
//!
//! The people come from the chats in the index and from the address books that
//! WhatsApp and Signal gave their bridges. The same phone number makes two
//! accounts one person; the same name never does. The bridges' databases are
//! only read, because their contact list (`/v3/contacts`) has no number for
//! people who aren't saved and doesn't say who is. No network is asked.

use anyhow::{bail, Result};
use rusqlite::{params, OpenFlags, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use crate::config::AgentAccess;
use crate::query::{time, Reader, Sort, A_CHAT_SQL, WORKSPACE_SQL};
use crate::store::Workspace;

/// An account: its network, and its id there as in `@network_id:server`.
type Account = (String, String);

/// What the bridges know about people, by account.
#[derive(Default)]
pub struct AddressBooks {
    entries: HashMap<Account, Entry>,
    /// The user's own accounts.
    me: HashSet<Account>,
    /// Address books that couldn't be read, with the reason.
    missing: BTreeMap<String, String>,
}

#[derive(Default)]
struct Entry {
    phone: Option<String>,
    /// The name the user saved.
    saved: Option<String>,
    /// The name they gave themselves.
    own: Option<String>,
}

impl AddressBooks {
    /// Reads them from the folder with one folder per bridge.
    pub fn read(bridges: &Path) -> AddressBooks {
        let mut books = AddressBooks::default();
        for dir in std::fs::read_dir(bridges).into_iter().flatten().flatten() {
            let (network, db) = (dir.file_name().to_string_lossy().into_owned(), dir.path().join("bridge.db"));
            if !db.exists() {
                continue;
            }
            if let Err(e) = books.read_one(&network, &db) {
                books.missing.insert(network, e.to_string());
            }
        }
        books
    }

    fn read_one(&mut self, network: &str, path: &Path) -> rusqlite::Result<()> {
        let db = rusqlite::Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        let each = |sql: &str, take: &mut dyn FnMut(&rusqlite::Row) -> rusqlite::Result<()>| -> rusqlite::Result<()> {
            let mut st = db.prepare(sql)?;
            let mut rows = st.query([])?;
            while let Some(row) = rows.next()? {
                take(row)?;
            }
            Ok(())
        };
        each("SELECT id FROM user_login", &mut |r| {
            // Slack writes it in capitals here.
            self.me.insert((network.into(), r.get::<_, String>(0)?.to_lowercase()));
            Ok(())
        })?;
        match network {
            // WhatsApp knows people by a number of its own (LID), by their
            // phone number, or by both.
            "whatsapp" => {
                each("SELECT lid, pn FROM whatsmeow_lid_map", &mut |r| {
                    let id = format!("lid-{}", r.get::<_, String>(0)?);
                    self.entry(network, &id).phone = phone(&r.get::<_, String>(1)?);
                    Ok(())
                })?;
                each(
                    "SELECT their_jid, COALESCE(NULLIF(full_name, ''), NULLIF(first_name, '')),
                       COALESCE(NULLIF(business_name, ''), NULLIF(push_name, '')) FROM whatsmeow_contacts",
                    &mut |r| {
                        let jid: String = r.get(0)?;
                        let (id, number) = match jid.split_once('@') {
                            Some((lid, "lid")) => (format!("lid-{lid}"), None),
                            Some((number, "s.whatsapp.net")) => (number.to_string(), phone(number)),
                            _ => return Ok(()),
                        };
                        let e = self.entry(network, &id);
                        e.phone = e.phone.take().or(number);
                        (e.saved, e.own) = (r.get(1)?, r.get(2)?);
                        Ok(())
                    },
                )
            }
            "signal" => each(
                "SELECT COALESCE(aci_uuid, 'pni:' || pni_uuid), e164_number,
                   COALESCE(NULLIF(nickname, ''), NULLIF(contact_name, '')), NULLIF(profile_name, '') FROM signalmeow_recipients",
                &mut |r| {
                    let Some(id) = r.get::<_, Option<String>>(0)? else { return Ok(()) };
                    *self.entry(network, &id) = Entry { phone: phone(&r.get::<_, String>(1)?), saved: r.get(2)?, own: r.get(3)? };
                    Ok(())
                },
            ),
            _ => Ok(()),
        }
    }

    fn entry(&mut self, network: &str, id: &str) -> &mut Entry {
        self.entries.entry((network.into(), id.into())).or_default()
    }

    fn phone_of(&self, account: &Account) -> Option<String> {
        let known = self.entries.get(account).and_then(|e| e.phone.clone());
        // On WhatsApp an id without "lid-" is the phone number.
        known.or_else(|| if account.0 == "whatsapp" { phone(&account.1) } else { None })
    }
}

/// A full phone number as `+` and digits; None if it isn't one.
fn phone(s: &str) -> Option<String> {
    let digits = s.strip_prefix('+').unwrap_or(s);
    let fits = (7..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    fits.then(|| format!("+{digits}"))
}

/// How many messages, the first and the last (epoch milliseconds).
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    count: i64,
    first: Option<i64>,
    last: Option<i64>,
}

impl Tally {
    fn add(&mut self, t: Tally) {
        self.count += t.count;
        self.first = self.first.into_iter().chain(t.first).min();
        self.last = self.last.max(t.last);
    }
}

struct Chat {
    id: String,
    network: String,
    direct: bool,
    workspace: String,
    hidden: bool,
    history_complete: bool,
    mine: Tally,
}

/// Someone's place in one chat.
#[derive(Clone)]
struct Place {
    chat: usize,
    /// Still in it.
    here: bool,
    theirs: Tally,
}

struct Identity {
    account: Account,
    phone: Option<String>,
    saved: Option<String>,
    own: Option<String>,
    places: Vec<Place>,
}

struct Contact {
    /// The phone number, else `network:id`.
    id: String,
    accounts: Vec<Identity>,
}

#[derive(Default)]
pub struct ContactFilter {
    pub network: Option<String>,
    /// In at least one chat of this workspace.
    pub workspace: Option<Workspace>,
    /// Part of a name or a number.
    pub query: Option<String>,
    pub saved: bool,
    /// Has a chat with the user alone, or has none.
    pub direct_chat: Option<bool>,
    /// Last message with them then or later, or before. Epoch milliseconds.
    /// People without any message match neither. Of those with a direct chat
    /// (`direct_chat`), what they wrote in groups doesn't count, nor for `sort`.
    pub active_since: Option<i64>,
    pub quiet_since: Option<i64>,
    pub sort: Sort,
    pub limit: i64,
    pub offset: i64,
}

/// Everyone, as an agent may see them.
pub struct Contacts<'a> {
    reader: &'a Reader<'a>,
    chats: Vec<Chat>,
    all: Vec<Contact>,
    /// Which contact an account belongs to, by position in `all`.
    by_account: HashMap<Account, usize>,
    /// People who are missing, because the user keeps from agents all there is
    /// to know them by.
    left_out: usize,
    missing_books: BTreeMap<String, String>,
}

/// `@whatsapp_4915550100:server` on WhatsApp is `4915550100`.
fn account(network: &str, user: &str) -> Account {
    let local = user.strip_prefix('@').unwrap_or(user);
    let local = local.split_once(':').map_or(local, |(l, _)| l);
    let id = local.strip_prefix(network).and_then(|l| l.strip_prefix('_')).unwrap_or(local);
    (network.into(), id.into())
}

/// Whether this is what someone is called, not their number or a stand-in.
fn is_name(s: &str) -> bool {
    s != "Unknown user" && s.chars().any(char::is_alphabetic)
}

impl<'a> Contacts<'a> {
    pub fn load(reader: &'a Reader<'a>, mut books: AddressBooks) -> Result<Contacts<'a>> {
        let db = &reader.store.db;
        let mut chats: Vec<Chat> = Vec::new();
        let mut st = db.prepare(&format!(
            "SELECT r.room_id, r.network, r.is_dm, {WORKSPACE_SQL}, r.history_complete
             FROM rooms r LEFT JOIN workspaces w ON w.room_id = r.room_id WHERE {A_CHAT_SQL}"
        ))?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        for row in rows {
            let (id, network, direct, workspace, history_complete) = row?;
            let hidden = reader.blocked.hides(&id, Some(&network));
            chats.push(Chat { id, network, direct, workspace, hidden, history_complete, mine: Tally::default() });
        }
        let at: HashMap<String, usize> = chats.iter().enumerate().map(|(i, c)| (c.id.clone(), i)).collect();

        let mine: BTreeSet<String> = books.me.iter().filter_map(|a| books.phone_of(a)).collect();
        let is_me = |a: &Account| books.me.contains(a) || books.phone_of(a).is_some_and(|p| mine.contains(&p));
        // Who wrote how much where; notices such as "Ada joined" are no messages.
        let mut wrote: HashMap<(usize, Account), Tally> = HashMap::new();
        let mut st = db.prepare(
            "SELECT room_id, sender, count(*), min(ts), max(ts) FROM events
             WHERE replaces IS NULL AND kind != 'notice' GROUP BY room_id, sender",
        )?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, Tally { count: r.get(2)?, first: r.get(3)?, last: r.get(4)? }))
        })?;
        for row in rows {
            let (room, sender, tally) = row?;
            let Some(&i) = at.get(&room) else { continue };
            let who = account(&chats[i].network, &sender);
            if sender == reader.owner || is_me(&who) {
                chats[i].mine.add(tally);
            } else {
                wrote.entry((i, who)).or_default().add(tally);
            }
        }

        let mut people: BTreeMap<Account, Identity> = BTreeMap::new();
        // A bridge's bot and Meta's AI are nobody.
        let mut st = db.prepare(
            "SELECT m.room_id, m.user_id, m.display_name, m.membership FROM members m JOIN rooms r ON r.room_id = m.room_id
             WHERE m.user_id != ?1 AND m.user_id != COALESCE(r.bridge_bot, '') AND m.user_id NOT LIKE '@whatsapp\\_bot-%' ESCAPE '\\'
             ORDER BY r.last_ts",
        )?;
        let rows = st.query_map([&reader.owner], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?))
        })?;
        for row in rows {
            let (room, user, shown, membership) = row?;
            let Some(&i) = at.get(&room) else { continue };
            let who = account(&chats[i].network, &user);
            if is_me(&who) {
                continue;
            }
            let theirs = wrote.get(&(i, who.clone())).copied().unwrap_or_default();
            let here = chats[i].direct || membership.as_deref() == Some("join");
            // Gone, or invited, and never said a word.
            if !here && theirs.count == 0 {
                continue;
            }
            let p = people.entry(who.clone()).or_insert_with(|| {
                Identity { phone: books.phone_of(&who), account: who, saved: None, own: None, places: vec![] }
            });
            // The newest chat's name last.
            if !chats[i].hidden {
                p.own = shown.or(p.own.take());
            }
            p.places.push(Place { chat: i, here, theirs });
        }
        for (who, e) in std::mem::take(&mut books.entries) {
            if books.me.contains(&who) || e.phone.as_ref().is_some_and(|p| mine.contains(p)) {
                continue;
            }
            let known = people.contains_key(&who);
            // Someone from a group you left, say: only if they are saved, or
            // the number belongs to somebody who is.
            if !known && e.saved.is_none() && e.phone.is_none() {
                continue;
            }
            let p = people.entry(who.clone()).or_insert(Identity { account: who, phone: e.phone, saved: None, own: None, places: vec![] });
            p.own = e.own.or(p.own.take());
            p.saved = e.saved;
        }

        let mut by_id: BTreeMap<String, Vec<Identity>> = BTreeMap::new();
        for p in people.into_values() {
            let id = p.phone.clone().unwrap_or_else(|| format!("{}:{}", p.account.0, p.account.1));
            by_id.entry(id).or_default().push(p);
        }
        let mut all = Vec::new();
        let mut left_out = 0;
        for (id, accounts) in by_id {
            if !accounts.iter().any(|a| a.saved.is_some() || !a.places.is_empty()) {
                continue;
            }
            match visible(accounts, &chats, reader) {
                Some(accounts) => all.push(Contact { id, accounts }),
                None => left_out += 1,
            }
        }
        let by_account = all.iter().enumerate().flat_map(|(i, c)| c.accounts.iter().map(move |a| (a.account.clone(), i))).collect();
        books.missing.retain(|network, _| !reader.blocked.networks.contains(network));
        Ok(Contacts { reader, chats, all, by_account, left_out, missing_books: books.missing })
    }

    /// The people that match, one page of them.
    pub fn list(&self, f: &ContactFilter) -> Result<Value> {
        let mut found: Vec<(&Contact, Tally)> =
            self.all.iter().map(|c| (c, self.with(c, f.direct_chat == Some(true)))).filter(|(c, t)| self.matches(c, t, f)).collect();
        match f.sort {
            // `all` is in the order of the ids: the names decide first.
            Sort::Unread => bail!("contacts sort by recent, quiet, name or messages"),
            _ => found.sort_by_cached_key(|(c, _)| c.name().to_lowercase()),
        }
        match f.sort {
            Sort::Recent => found.sort_by_key(|(_, t)| std::cmp::Reverse(t.last)),
            Sort::Quiet => found.sort_by_key(|(_, t)| t.last.unwrap_or(i64::MAX)),
            Sort::Messages => found.sort_by_key(|(_, t)| std::cmp::Reverse(t.count)),
            Sort::Name | Sort::Unread => {}
        }
        let total = found.len() as i64;
        let (limit, offset) = (f.limit.max(1), f.offset.max(0));
        let page: Vec<Value> = found.iter().skip(offset as usize).take(limit as usize).map(|(c, _)| self.summary(c)).collect();
        let mut out = page_of("contacts", page, total, offset);
        self.say_what_is_missing(&mut out);
        Ok(out)
    }

    /// Everything about one person: the id from a list, a phone number, or a
    /// name only one of them has.
    pub fn one(&self, who: &str) -> Result<Value> {
        let c = self.find(who)?;
        let mut out = self.summary(c);
        let saved: Vec<&String> = c.accounts.iter().filter_map(|a| a.saved.as_ref()).collect();
        let mut accounts: BTreeMap<&str, Value> = BTreeMap::new();
        for a in &c.accounts {
            // WhatsApp may know someone by two ids.
            let j = accounts.entry(&a.account.0).or_insert_with(|| json!({ "network": a.account.0, "ids": [] }));
            j["ids"].as_array_mut().into_iter().for_each(|ids| ids.push(json!(a.account.1)));
            if let Some(n) = &a.saved {
                j["name_saved"] = json!(n);
            }
            if let Some(n) = a.own.as_ref().filter(|n| is_name(n) && !saved.contains(n)) {
                j["name_they_chose"] = json!(n);
            }
        }
        out["accounts"] = accounts.into_values().collect();
        let mut places: Vec<(&Place, Tally)> = c.places().map(|p| (p, self.tally(p))).collect();
        places.sort_by_key(|(_, t)| std::cmp::Reverse(t.last));
        let mut chats = Vec::new();
        for (p, t) in places {
            let chat = &self.chats[p.chat];
            let info = self.reader.chat_info(&chat.id)?;
            let mut j = json!({
                "chat_id": chat.id,
                "title": info["title"],
                "network": chat.network,
                "kind": info["kind"],
                "workspace": chat.workspace,
                "state": info["state"],
                "history_complete": chat.history_complete,
                "messages_from_them": p.theirs.count,
                "first_message": self.end(&[p], t.first, |t| t.first),
                "last_message": self.end(&[p], t.last, |t| t.last),
            });
            if chat.direct {
                j["messages_from_me"] = json!(chat.mine.count);
            }
            if !p.here {
                j["left"] = json!(true);
            }
            chats.push(j);
        }
        out["chats"] = json!(chats);
        self.say_what_is_missing(&mut out);
        Ok(out)
    }

    /// Everything about one chat but its messages. `limit`: how many members.
    pub fn chat(&self, room: &str, limit: i64, access: &AgentAccess) -> Result<Value> {
        // Also refuses what is hidden and what doesn't exist.
        let mut out = self.reader.chat_info(room)?;
        let Some((at, chat)) = self.chats.iter().enumerate().find(|(_, c)| c.id == room) else {
            bail!("{room:?} is no chat with people, or the user has left it");
        };
        // Someone with two accounts in it is one member.
        let mut members: Vec<(&Contact, bool, Tally)> = Vec::new();
        for c in &self.all {
            let mut theirs = Tally::default();
            let mut here = None;
            for p in c.places().filter(|p| p.chat == at) {
                theirs.add(p.theirs);
                here = Some(here.unwrap_or(false) || p.here);
            }
            members.extend(here.map(|here| (c, here, theirs)));
        }
        members.sort_by_cached_key(|(c, _, t)| (std::cmp::Reverse(t.count), c.name().to_lowercase()));
        let mut sum = chat.mine;
        members.iter().for_each(|(_, _, t)| sum.add(*t));
        let end = |which: fn(&Tally) -> Option<i64>| -> Value {
            let Some(ts) = which(&sum) else { return Value::Null };
            let who = members.iter().find(|(_, _, t)| which(t) == Some(ts)).map_or("me".into(), |(c, ..)| c.name());
            json!({ "at": time(ts), "from": who })
        };
        out["first_message"] = end(|t| t.first);
        out["last_message"] = end(|t| t.last);
        out["messages"] = json!({ "total": sum.count, "from_me": chat.mine.count });
        // With the user.
        out["member_count"] = json!(members.iter().filter(|(_, here, _)| *here).count() + 1);
        let limit = limit.max(1) as usize;
        if members.len() > limit {
            out["members_not_listed"] = json!(members.len() - limit);
        }
        let listed = members.iter().take(limit).map(|(c, here, t)| {
            let mut m = json!({ "contact_id": c.id, "name": c.name(), "messages": t.count, "last_message_at": t.last.map(time) });
            if !here {
                m["left"] = json!(true);
            }
            m
        });
        out["members"] = listed.collect();
        out["agents_may_read"] = json!(!access.hides(room, Some(&chat.network)));
        self.add_choices(&mut out, chat)?;
        Ok(out)
    }

    /// Who sorted a chat and why, where it is in the list and what reactions
    /// it takes.
    fn add_choices(&self, out: &mut Value, chat: &Chat) -> Result<()> {
        let db = &self.reader.store.db;
        let sorted: Option<(String, Option<String>, bool, bool)> = db
            .query_row("SELECT by, reason, sure, reviewed FROM workspaces WHERE room_id = ?1", [&chat.id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        out["workspace_chosen"] = match sorted {
            Some((by, ..)) if by == "you" => json!({ "by": "user" }),
            Some((_, reason, sure, checked)) => json!({ "by": "agent", "reason": reason, "sure": sure, "user_agreed": checked }),
            None if chat.network == "slack" => json!({ "by": "nobody", "reason": "Slack counts as work until someone sorts it" }),
            None => json!({ "by": "nobody", "reason": "a chat counts as private until someone sorts it" }),
        };
        let (pinned, muted, muted_there, known): (bool, bool, bool, bool) = db.query_row(
            "SELECT COALESCE(p.pinned, 0), COALESCE(p.muted, r.muted), r.muted, r.reactions_each IS NOT NULL
             FROM rooms r LEFT JOIN places p ON p.room_id = r.room_id WHERE r.room_id = ?1",
            params![chat.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        out["pinned"] = json!(pinned);
        out["muted"] = json!(muted);
        out["muted_on_network"] = json!(muted_there);
        let takes = self.reader.store.reactions_allowed(&chat.id)?;
        out["reactions"] = match (known, takes.each) {
            (false, _) => Value::Null,
            (true, 0) => json!({ "allowed": false }),
            // 99 stands for no limit.
            (true, n) => json!({ "allowed": true, "per_person": if n == 99 { Value::Null } else { json!(n) }, "only": takes.only }),
        };
        Ok(())
    }

    fn find(&self, who: &str) -> Result<&Contact> {
        let who = who.trim();
        if let Some(c) = self.all.iter().find(|c| c.id == who) {
            return Ok(c);
        }
        if let Some((network, id)) = who.split_once(':')
            && let Some(&i) = self.by_account.get(&(network.to_string(), id.to_string()))
        {
            return Ok(&self.all[i]);
        }
        if who.is_empty() {
            bail!("which contact? A contact_id, a phone number or a name");
        }
        let digits: String = who.chars().filter(char::is_ascii_digit).collect();
        let number = format!("+{}", digits.trim_start_matches("00"));
        if !who.chars().any(char::is_alphabetic) && let Some(c) = self.all.iter().find(|c| c.id == number) {
            return Ok(c);
        }
        let exact: Vec<&Contact> = self.all.iter().filter(|c| c.names().iter().any(|n| n.to_lowercase() == who.to_lowercase())).collect();
        let found = if exact.is_empty() { self.all.iter().filter(|c| c.answers_to(who)).collect() } else { exact };
        match found[..] {
            [c] => Ok(c),
            [] => bail!("no contact {who:?}; try contacts with a part of the name{}", self.hint()),
            _ => {
                let some: Vec<String> = found.iter().take(10).map(|c| format!("{} ({})", c.id, c.name())).collect();
                bail!("{} contacts match {who:?}, take the contact_id of one: {}", found.len(), some.join(", "))
            }
        }
    }

    fn hint(&self) -> String {
        if self.left_out == 0 { String::new() } else { format!(". The user keeps {} contacts from agents", self.left_out) }
    }

    fn tally(&self, p: &Place) -> Tally {
        let mut t = p.theirs;
        if self.chats[p.chat].direct {
            t.add(self.chats[p.chat].mine);
        }
        t
    }

    /// All messages with someone: both sides of chats with them alone, and
    /// what they wrote in groups, unless only the first are asked for.
    fn with(&self, c: &Contact, alone: bool) -> Tally {
        let mut all = Tally::default();
        c.places().filter(|p| !alone || self.chats[p.chat].direct).for_each(|p| all.add(self.tally(p)));
        all
    }

    fn direct_chats<'c>(&'c self, c: &'c Contact) -> impl Iterator<Item = &'c Chat> {
        c.places().map(|p| &self.chats[p.chat]).filter(|r| r.direct)
    }

    fn matches(&self, c: &Contact, t: &Tally, f: &ContactFilter) -> bool {
        f.network.as_ref().is_none_or(|n| c.accounts.iter().any(|a| a.account.0 == n.to_lowercase()))
            && f.workspace.is_none_or(|w| c.places().any(|p| self.chats[p.chat].workspace == w.as_str()))
            && (!f.saved || c.accounts.iter().any(|a| a.saved.is_some()))
            && f.direct_chat.is_none_or(|want| self.direct_chats(c).next().is_some() == want)
            && f.active_since.is_none_or(|s| t.last.is_some_and(|l| l >= s))
            && f.quiet_since.is_none_or(|s| t.last.is_some_and(|l| l < s))
            && f.query.as_ref().is_none_or(|q| c.answers_to(q))
    }

    fn summary(&self, c: &Contact) -> Value {
        let (all, alone) = (self.with(c, false), self.with(c, true));
        let places: Vec<&Place> = c.places().collect();
        let name = c.name();
        let mut from_them = [0, 0];
        for p in c.places() {
            from_them[self.chats[p.chat].direct as usize] += p.theirs.count;
        }
        let networks: BTreeSet<&str> = c.accounts.iter().map(|a| a.account.0.as_str()).collect();
        let workspaces: BTreeSet<&str> = c.places().map(|p| self.chats[p.chat].workspace.as_str()).collect();
        let mut out = json!({
            "contact_id": c.id,
            "name": name,
            "phone": c.accounts.iter().find_map(|a| a.phone.as_ref()),
            "networks": networks,
            "saved": c.accounts.iter().any(|a| a.saved.is_some()),
            "direct_chats": self.direct_chats(c).map(|r| json!({ "chat_id": r.id, "network": r.network })).collect::<Vec<_>>(),
            "groups_in_common": c.places().filter(|p| p.here && !self.chats[p.chat].direct).count(),
            "workspaces": workspaces,
            "messages": {
                "direct_from_them": from_them[1],
                "direct_from_me": self.direct_chats(c).map(|r| r.mine.count).sum::<i64>(),
                "in_groups_from_them": from_them[0],
            },
            "first_message": self.end(&places, all.first, |t| t.first),
            "last_message": self.end(&places, all.last, |t| t.last),
            "last_direct_message": self.end(&places.iter().copied().filter(|p| self.chats[p.chat].direct).collect::<Vec<_>>(), alone.last, |t| t.last),
        });
        let others: Vec<String> = c.names().into_iter().filter(|n| *n != name).collect();
        if !others.is_empty() {
            out["also_called"] = json!(others);
        }
        out
    }

    /// The first or last message with someone: when, whose and where.
    fn end(&self, places: &[&Place], ts: Option<i64>, which: impl Fn(&Tally) -> Option<i64>) -> Value {
        let Some(ts) = ts else { return Value::Null };
        for p in places {
            let chat = &self.chats[p.chat];
            let theirs = which(&p.theirs) == Some(ts);
            if theirs || (chat.direct && which(&chat.mine) == Some(ts)) {
                return json!({ "at": time(ts), "from": if theirs { "them" } else { "me" }, "chat_id": chat.id });
            }
        }
        Value::Null
    }

    fn say_what_is_missing(&self, out: &mut Value) {
        add_left_out(out, "contacts", self.left_out as i64);
        if !self.missing_books.is_empty() {
            let why = self.missing_books.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
            out["address_books_missing"] = json!(format!("only people from chats are known there, and not all numbers ({why})"));
        }
    }
}

/// Leaves only what agents may know a person by; None if nothing is left.
fn visible(accounts: Vec<Identity>, chats: &[Chat], reader: &Reader) -> Option<Vec<Identity>> {
    let direct_hidden = accounts.iter().flat_map(|a| &a.places).any(|p| chats[p.chat].hidden && chats[p.chat].direct);
    let mut left: Vec<Identity> = Vec::new();
    for mut a in accounts {
        let had_places = !a.places.is_empty();
        a.places.retain(|p| !chats[p.chat].hidden);
        let only_there = had_places && a.places.is_empty();
        if !reader.blocked.networks.contains(&a.account.0) && (a.saved.is_some() || !only_there) {
            left.push(a);
        }
    }
    let in_a_chat = left.iter().any(|a| !a.places.is_empty());
    // In the address book, but the chat with them is hidden: so are they.
    let saved = !direct_hidden && left.iter().any(|a| a.saved.is_some());
    (in_a_chat || saved).then_some(left)
}

impl Contact {
    fn places(&self) -> impl Iterator<Item = &Place> {
        self.accounts.iter().flat_map(|a| &a.places)
    }

    /// Every name they have, the one to use first: as the user saved it, then
    /// as they call themselves.
    fn names(&self) -> Vec<String> {
        let saved = self.accounts.iter().filter_map(|a| a.saved.as_ref());
        let own = self.accounts.iter().filter_map(|a| a.own.as_ref());
        let mut names: Vec<String> = Vec::new();
        for n in saved.chain(own).filter(|n| is_name(n)) {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
        names
    }

    fn name(&self) -> String {
        // Without a name, what the chats show: often a number with dots in it.
        let shown = || self.accounts.iter().find_map(|a| a.phone.clone().or(a.own.clone()));
        self.names().into_iter().next().or_else(shown).unwrap_or_else(|| self.id.clone())
    }

    /// Whether every word is part of a name of theirs, or it is a part of
    /// their number, however that is written.
    fn answers_to(&self, query: &str) -> bool {
        let digits: String = query.chars().filter(char::is_ascii_digit).collect();
        let a_number = digits.len() >= 4 && !query.chars().any(char::is_alphabetic);
        if a_number {
            // 00 is how + is dialled, and 0 how it is without the country.
            let digits = digits.trim_start_matches('0');
            return self.accounts.iter().filter_map(|a| a.phone.as_ref()).any(|p| p.contains(digits));
        }
        let names: Vec<String> = self.names().iter().map(|n| n.to_lowercase()).collect();
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        !words.is_empty() && names.iter().any(|n| words.iter().all(|w| n.contains(w.as_str())))
    }
}

/// One page of a list, how long the whole list is and where the next begins.
pub fn page_of(what: &str, page: Vec<Value>, total: i64, offset: i64) -> Value {
    let next = offset.saturating_add(page.len() as i64);
    let mut out = json!({ "total": total, "next_offset": (next < total && !page.is_empty()).then_some(next) });
    out[what] = json!(page);
    out
}

/// Says how much is missing because the user keeps it from agents. Always all
/// of it, whatever was asked for: a number that changed with the question
/// would answer questions about it.
pub fn add_left_out(out: &mut Value, what: &str, n: i64) {
    if n > 0 {
        out["left_out"] = json!({ what: n, "why": "the user keeps them from agents" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Event, Label, Put, Store};
    use rusqlite::Connection;

    const DAY: i64 = 86_400_000;

    /// Made-up people. Ada has WhatsApp and Signal with one number, and is
    /// saved. Another Ada has another number. Grace is only in the address
    /// book. Linus was in the group and wrote, then left. `lid-9` never said
    /// who they are.
    struct Made {
        dir: tempfile::TempDir,
        store: Store,
    }

    fn message(store: &Store, room: &str, sender: &str, kind: &str, ts: i64) {
        let n: i64 = store.db.query_row("SELECT count(*) FROM events", [], |r| r.get(0)).unwrap();
        let e = Event { event_id: format!("${n}"), room_id: room.into(), sender: sender.into(), kind: kind.into(), ts,
            body: Some("words".into()), ..Default::default() };
        store.insert_event(&e).unwrap();
    }

    fn made() -> Made {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("index.sqlite")).unwrap();
        for (room, network, dm) in [("!wa:x", "whatsapp", 1), ("!si:x", "signal", 1), ("!group:x", "whatsapp", 0), ("!ada2:x", "whatsapp", 1)] {
            store.ensure_room(room, "join").unwrap();
            store.set_room_field(room, "network", Some(network)).unwrap();
            store.set_room_field(room, "bridge_bot", Some(&format!("@{network}bot:x"))).unwrap();
            store.set_room_flag(room, "is_dm", dm).unwrap();
        }
        store.set_room_field("!group:x", "name", Some("Chess club")).unwrap();
        for (room, user, name, membership) in [
            ("!wa:x", "@whatsapp_lid-1:x", "Ada Lovelace", "join"),
            ("!wa:x", "@whatsappbot:x", "WhatsApp bridge bot", "join"),
            ("!si:x", "@signal_a-1:x", "Ada Lovelace", "join"),
            ("!ada2:x", "@whatsapp_12025550102:x", "Ada Lovelace", "join"),
            ("!group:x", "@whatsapp_lid-1:x", "Ada Lovelace", "join"),
            ("!group:x", "@whatsapp_lid-7:x", "Linus", "leave"),
            ("!group:x", "@whatsapp_lid-8:x", "Someone who never wrote", "leave"),
            ("!group:x", "@whatsapp_lid-9:x", "+1202∙∙∙∙09", "join"),
            // The user's own number, under WhatsApp's name for it.
            ("!group:x", "@whatsapp_lid-5:x", "Me", "join"),
            ("!group:x", "@whatsapp_bot-1:x", "Meta AI", "join"),
        ] {
            store.set_member(room, user, Some(name), Some(membership), None).unwrap();
        }
        for room in ["!wa:x", "!si:x", "!group:x", "!ada2:x"] {
            store.set_member(room, "@owner:x", Some("Me"), Some("join"), None).unwrap();
        }
        message(&store, "!wa:x", "@whatsapp_lid-1:x", "text", DAY);
        message(&store, "!wa:x", "@owner:x", "text", 2 * DAY);
        message(&store, "!wa:x", "@whatsappbot:x", "notice", 9 * DAY);
        message(&store, "!si:x", "@signal_a-1:x", "image", 5 * DAY);
        message(&store, "!group:x", "@whatsapp_lid-1:x", "text", 3 * DAY);
        message(&store, "!group:x", "@whatsapp_lid-7:x", "text", 4 * DAY);
        message(&store, "!group:x", "@whatsapp_lid-5:x", "text", 6 * DAY);
        message(&store, "!ada2:x", "@owner:x", "text", 2 * DAY);

        let bridge = |name: &str, sql: &str| {
            let folder = dir.path().join("bridges").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Connection::open(folder.join("bridge.db")).unwrap().execute_batch(sql).unwrap();
        };
        bridge("whatsapp", "
            CREATE TABLE user_login (id TEXT); INSERT INTO user_login VALUES ('12025550100');
            CREATE TABLE whatsmeow_lid_map (lid TEXT, pn TEXT);
            INSERT INTO whatsmeow_lid_map VALUES ('1', '12025550101'), ('5', '12025550100'), ('7', '12025550107');
            CREATE TABLE whatsmeow_contacts (their_jid TEXT, first_name TEXT, full_name TEXT, push_name TEXT, business_name TEXT);
            INSERT INTO whatsmeow_contacts VALUES
              ('12025550101@s.whatsapp.net', 'Ada', 'Ada Lovelace', 'countess', NULL),
              ('12025550103@s.whatsapp.net', '', 'Grace Hopper', '', NULL),
              ('12025550199@s.whatsapp.net', '', '', 'from a group long ago', NULL),
              ('77@lid', '', '', 'and one more', NULL);");
        bridge("signal", "
            CREATE TABLE user_login (id TEXT); INSERT INTO user_login VALUES ('a-0');
            CREATE TABLE signalmeow_recipients (aci_uuid TEXT, pni_uuid TEXT, e164_number TEXT, nickname TEXT, contact_name TEXT, profile_name TEXT);
            INSERT INTO signalmeow_recipients VALUES
              ('a-0', NULL, '+12025550100', '', '', 'Me'),
              ('a-1', NULL, '+12025550101', '', 'Ada L.', 'ada'),
              (NULL, 'p-3', '+12025550103', '', '', '');");
        bridge("slack", "CREATE TABLE user_login (id TEXT);");
        Made { dir, store }
    }

    impl Made {
        fn books(&self) -> AddressBooks {
            AddressBooks::read(&self.dir.path().join("bridges"))
        }
        fn ask<T>(&self, blocked: AgentAccess, f: impl Fn(&Contacts) -> T) -> T {
            let r = Reader { store: &self.store, owner: "@owner:x".into(), blocked, pictures: false };
            f(&Contacts::load(&r, self.books()).unwrap())
        }
        fn list(&self, blocked: &AgentAccess, f: ContactFilter) -> Value {
            self.ask(blocked.clone(), |c| c.list(&ContactFilter { limit: 50, ..clone(&f) }).unwrap())
        }
    }

    fn clone(f: &ContactFilter) -> ContactFilter {
        ContactFilter { network: f.network.clone(), query: f.query.clone(), ..*f }
    }

    fn open() -> AgentAccess {
        AgentAccess::default()
    }

    fn ids(list: &Value) -> Vec<&str> {
        list["contacts"].as_array().unwrap().iter().map(|c| c["contact_id"].as_str().unwrap()).collect()
    }

    #[test]
    fn the_same_number_is_one_person_and_the_same_name_is_not() {
        let m = made();
        let all = m.list(&open(), Default::default());
        // Latest first, then by name. Not the user, a bot, or people from
        // groups long ago.
        assert_eq!(ids(&all), ["+12025550101", "+12025550107", "+12025550102", "whatsapp:lid-9", "+12025550103"]);
        assert_eq!((&all["total"], &all["next_offset"], &all["left_out"]), (&json!(5), &Value::Null, &Value::Null));
        let ada = &all["contacts"][0];
        assert_eq!((&ada["name"], &ada["phone"], &ada["saved"]), (&json!("Ada L."), &json!("+12025550101"), &json!(true)));
        assert_eq!(ada["also_called"], json!(["Ada Lovelace", "ada", "countess"]));
        assert_eq!((&ada["networks"], &ada["groups_in_common"]), (&json!(["signal", "whatsapp"]), &json!(1)));
        assert_eq!(ada["direct_chats"], json!([{ "chat_id": "!si:x", "network": "signal" }, { "chat_id": "!wa:x", "network": "whatsapp" }]));
        assert_eq!(ada["messages"], json!({ "direct_from_them": 2, "direct_from_me": 1, "in_groups_from_them": 1 }), "notices don't count");
        assert_eq!(ada["first_message"], json!({ "at": time(DAY), "from": "them", "chat_id": "!wa:x" }));
        assert_eq!(ada["last_message"], json!({ "at": time(5 * DAY), "from": "them", "chat_id": "!si:x" }));
        assert_eq!(all["contacts"][1]["last_direct_message"], Value::Null, "Linus only wrote in the group");
        let other = &all["contacts"][2];
        assert_eq!((&other["name"], &other["saved"], &other["last_message"]["from"]), (&json!("Ada Lovelace"), &json!(false), &json!("me")));
        assert_eq!((&all["contacts"][3]["name"], &all["contacts"][3]["phone"]), (&json!("+1202∙∙∙∙09"), &Value::Null));
        let grace = &all["contacts"][4];
        assert_eq!((&grace["name"], &grace["networks"], &grace["last_message"]), (&json!("Grace Hopper"), &json!(["signal", "whatsapp"]), &Value::Null));
        assert_eq!((&grace["direct_chats"], &grace["workspaces"]), (&json!([]), &json!([])));
    }

    #[test]
    fn contacts_are_found_filtered_and_paged() {
        let m = made();
        let of = |f: ContactFilter| ids(&m.list(&open(), f)).iter().map(|id| id[id.len() - 1..].to_string()).collect::<String>();
        let query = |q: &str| of(ContactFilter { query: Some(q.into()), ..Default::default() });
        assert_eq!((query("LOVE ada"), query("countess"), query("+1 (202) 555-0103"), query("nobody")), ("12".into(), "1".into(), "3".into(), "".into()));
        assert_eq!(of(ContactFilter { saved: true, ..Default::default() }), "13");
        assert_eq!(of(ContactFilter { direct_chat: Some(true), ..Default::default() }), "12");
        assert_eq!(of(ContactFilter { direct_chat: Some(false), ..Default::default() }), "793");
        assert_eq!(of(ContactFilter { quiet_since: Some(5 * DAY), ..Default::default() }), "72", "nobody who never wrote");
        assert_eq!(of(ContactFilter { active_since: Some(5 * DAY), ..Default::default() }), "1");
        // In touch means more than a message to a group you are both in.
        message(&m.store, "!group:x", "@whatsapp_lid-1:x", "text", 8 * DAY);
        let direct = |quiet_since, active_since| of(ContactFilter { direct_chat: Some(true), quiet_since, active_since, ..Default::default() });
        assert_eq!((direct(Some(6 * DAY), None), direct(None, Some(6 * DAY))), ("12".into(), "".into()));
        assert_eq!(of(ContactFilter { active_since: Some(6 * DAY), ..Default::default() }), "1");
        assert_eq!(of(ContactFilter { network: Some("signal".into()), ..Default::default() }), "13");
        assert_eq!(of(ContactFilter { sort: Sort::Quiet, ..Default::default() }), "27193");
        assert_eq!(of(ContactFilter { sort: Sort::Name, ..Default::default() }), "91237");
        let label = |workspace| Label { workspace, by_you: true, reason: None, sure: true, seen: None };
        m.store.set_workspace("!ada2:x", &label(Workspace::Work)).unwrap();
        assert_eq!(of(ContactFilter { workspace: Some(Workspace::Work), ..Default::default() }), "2");
        let page = m.ask(open(), |c| c.list(&ContactFilter { limit: 2, offset: 2, ..Default::default() }).unwrap());
        assert_eq!((ids(&page), &page["total"], &page["next_offset"]), (vec!["+12025550102", "whatsapp:lid-9"], &json!(5), &json!(4)));
    }

    #[test]
    fn one_contact_by_id_number_or_a_name_only_they_have() {
        let m = made();
        let one = |who: &str| m.ask(open(), |c| c.one(who));
        for who in ["+12025550101", "001 202 555 0101", "whatsapp:lid-1", "signal:a-1", "Countess"] {
            assert_eq!(one(who).unwrap()["contact_id"], "+12025550101", "{who}");
        }
        let two = one("lovelace").unwrap_err().to_string();
        assert!(two.contains("2 contacts") && two.contains("+12025550101") && two.contains("+12025550102"), "{two}");
        assert!(one("").is_err() && one("nobody").is_err());
        let ada = one("countess").unwrap();
        assert_eq!(ada["accounts"], json!([
            { "network": "signal", "ids": ["a-1"], "name_saved": "Ada L.", "name_they_chose": "ada" },
            { "network": "whatsapp", "ids": ["12025550101", "lid-1"], "name_saved": "Ada Lovelace", "name_they_chose": "countess" },
        ]));
        let chats: Vec<_> = ada["chats"].as_array().unwrap().iter().map(|c| (c["title"].as_str().unwrap(), &c["messages_from_them"], &c["messages_from_me"])).collect();
        assert_eq!(chats, [("Ada Lovelace", &json!(1), &json!(0)), ("Chess club", &json!(1), &Value::Null), ("Ada Lovelace", &json!(1), &json!(1))]);
        assert_eq!(one("Linus").unwrap()["chats"][0]["left"], true);
    }

    #[test]
    fn a_chat_says_who_wrote_how_much_and_how_it_is_sorted() {
        let m = made();
        let chat = |access: AgentAccess| m.ask(open(), |c| c.chat("!group:x", 100, &access).unwrap());
        let c = chat(open());
        let members: Vec<_> = c["members"].as_array().unwrap().iter().map(|m| (m["name"].as_str().unwrap(), m["messages"].as_i64().unwrap(), m["left"] == true)).collect();
        assert_eq!(members, [("Ada L.", 1, false), ("Linus", 1, true), ("+1202∙∙∙∙09", 0, false)]);
        assert_eq!((&c["member_count"], &c["messages"]), (&json!(3), &json!({ "total": 3, "from_me": 1 })));
        assert_eq!(c["first_message"], json!({ "at": time(3 * DAY), "from": "Ada L." }));
        assert_eq!(c["last_message"], json!({ "at": time(6 * DAY), "from": "me" }), "written on the phone");
        assert_eq!((&c["agents_may_read"], &c["history_complete"], &c["reactions"]), (&json!(true), &json!(false), &Value::Null));
        assert_eq!(c["workspace_chosen"]["by"], "nobody");

        let label = Label { workspace: Workspace::Work, by_you: false, reason: Some("about the club".into()), sure: false, seen: None };
        m.store.set_workspace("!group:x", &label).unwrap();
        m.store.put(&["!group:x".into()], Put::Pin, 1).unwrap();
        m.store.set_muted_rooms(&["!group:x"]).unwrap();
        m.store.set_reactions_allowed("!group:x", 1, Some(&["👍".into()])).unwrap();
        let c = chat(AgentAccess { networks: vec![], chats: vec!["!group:x".into()] });
        assert_eq!((&c["agents_may_read"], &c["workspace"]), (&json!(false), &json!("work")));
        assert_eq!(c["workspace_chosen"], json!({ "by": "agent", "reason": "about the club", "sure": false, "user_agreed": false }));
        assert_eq!((&c["state"], &c["pinned"], &c["muted"], &c["muted_on_network"]), (&json!("muted"), &json!(true), &json!(true), &json!(true)));
        assert_eq!(c["reactions"], json!({ "allowed": true, "per_person": 1, "only": ["👍"] }));
        m.store.set_reactions_allowed("!group:x", 99, None).unwrap();
        assert_eq!(chat(open())["reactions"], json!({ "allowed": true, "per_person": null, "only": null }));
        let short = m.ask(open(), |c| c.chat("!group:x", 1, &open()).unwrap());
        assert_eq!((short["members"].as_array().unwrap().len(), &short["members_not_listed"], &short["member_count"]), (1, &json!(2), &json!(3)));
    }

    #[test]
    fn whoever_is_known_only_from_hidden_chats_is_hidden_too() {
        let m = made();
        let hide = |networks: &[&str], chats: &[&str]| AgentAccess {
            networks: networks.iter().map(|s| s.to_string()).collect(),
            chats: chats.iter().map(|s| s.to_string()).collect(),
        };
        let no_group = m.list(&hide(&[], &["!group:x"]), Default::default());
        assert_eq!(ids(&no_group), ["+12025550101", "+12025550102", "+12025550103"]);
        assert_eq!(no_group["left_out"]["contacts"], 2);
        assert_eq!((&no_group["contacts"][0]["groups_in_common"], &no_group["contacts"][0]["messages"]["in_groups_from_them"]), (&json!(0), &json!(0)));

        // Without Signal, Ada is someone on WhatsApp and nothing more.
        let no_signal = m.list(&hide(&["signal"], &[]), Default::default());
        let ada = no_signal["contacts"].as_array().unwrap().iter().find(|c| c["contact_id"] == "+12025550101").unwrap();
        assert_eq!((&ada["name"], &ada["networks"], &ada["also_called"]), (&json!("Ada Lovelace"), &json!(["whatsapp"]), &json!(["countess"])));
        assert!(!no_signal.to_string().contains("signal"), "{no_signal}");

        // In the address book, but each chat with her is hidden: she is as well.
        let no_ada = hide(&[], &["!wa:x", "!si:x", "!group:x"]);
        assert!(!ids(&m.list(&no_ada, Default::default())).contains(&"+12025550101"));
        let said = m.ask(no_ada.clone(), |c| c.one("+12025550101")).unwrap_err().to_string();
        assert!(said.contains("keeps 3 contacts from agents"), "{said}");
        assert!(m.ask(no_ada, |c| c.chat("!wa:x", 9, &open())).is_err());
        // The number is the same whatever was asked: it says nothing about Ada.
        let asked = m.list(&hide(&[], &["!group:x"]), ContactFilter { query: Some("Linus".into()), ..Default::default() });
        assert_eq!((&asked["total"], &asked["left_out"]["contacts"]), (&json!(0), &json!(2)));
    }

    #[test]
    fn without_an_address_book_the_chats_are_left_and_it_is_said() {
        let m = made();
        let db = Connection::open(m.dir.path().join("bridges/whatsapp/bridge.db")).unwrap();
        db.execute_batch("ALTER TABLE whatsmeow_contacts RENAME COLUMN full_name TO called").unwrap();
        let all = m.list(&open(), Default::default());
        let why = all["address_books_missing"].as_str().unwrap();
        assert!(why.contains("whatsapp: ") && why.contains("full_name") && !why.contains("signal"), "{why}");
        assert!(ids(&all).contains(&"+12025550102"));
        let hidden = AgentAccess { networks: vec!["whatsapp".into()], chats: vec![] };
        assert_eq!(m.list(&hidden, Default::default())["address_books_missing"], Value::Null);
        std::fs::remove_dir_all(m.dir.path().join("bridges")).unwrap();
        assert_eq!(m.list(&open(), Default::default())["address_books_missing"], Value::Null, "no bridge, nothing missing");
    }

    #[test]
    fn numbers_are_numbers_and_ids_are_not() {
        assert_eq!(phone("12025550101").as_deref(), Some("+12025550101"));
        assert_eq!(phone("+12025550101").as_deref(), Some("+12025550101"));
        for no in ["", "0", "+", "a-1", "1202555010112025550101", "+1 202"] {
            assert_eq!(phone(no), None, "{no}");
        }
        assert_eq!(account("whatsapp", "@whatsapp_lid-1:x"), ("whatsapp".into(), "lid-1".into()));
        assert_eq!(account("slack", "@slack_t1-u1:x").1, "t1-u1");
        assert_eq!(account("signal", "@ada:x").1, "ada");
    }
}
