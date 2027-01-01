//! Which other programs of this user may write in their name (door.rs). Each has a key
//! that it made itself. Corvy keeps a checksum of it beside what is written (shelf.rs),
//! so that a key ends in one step with what still waits. Only the window says yes.

use crate::query::{preview, Reader};
use crate::shelf::{HandedIn, Shelf};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// The checksum of its key.
    pub key: String,
    /// As it calls itself.
    pub name: String,
    pub may: May,
    /// Since when the window asks, in milliseconds. 0: it hasn't yet.
    pub asked: i64,
    /// When it first came, or the user last decided.
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum May {
    Asks,
    Yes,
    No,
    /// It did once. It stays known, so that nobody is asked about it anew.
    Ended,
}

/// For so long the window asks. Then the question stands in the settings.
pub const ASKS: Duration = Duration::from_secs(600);
/// So many questions are open at most.
const MOST: usize = 20;
/// And then a program can bring it to the window again after this.
const AGAIN: Duration = Duration::from_secs(24 * 3600);

impl Program {
    /// Until when the window asks, if it does now.
    pub fn until(&self, now: i64) -> Option<i64> {
        let until = self.asked + ASKS.as_millis() as i64;
        (self.may == May::Asks && self.asked > 0 && now < until).then_some(until)
    }
}

/// What comes of asking.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// It may, and that is its name.
    Yes(String),
    No,
    Ended,
    /// The question stands in the window until then.
    Window(i64),
    /// It stood there not long ago, and does now in the settings.
    Settings,
    /// Another program's question is there.
    Other,
}

/// To the door a name in upper and in lower case is the same.
pub fn who(name: &str) -> String {
    name.to_lowercase()
}

pub fn checksum(of: &str) -> String {
    Sha256::digest(of).iter().map(|b| format!("{b:02x}")).collect()
}

/// A name stands in a question in the window: one line, something to read in it, and
/// nothing that can't be seen, turns the letters around, is written over others or ends
/// the quotes it stands in. Nor may a program say that it is Corvy. Letters that only
/// look like others it may have: this is no lock (docs/door.md).
pub fn is_name(name: &str) -> bool {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0e}' | '\u{feff}' | '\u{ffa0}'
        | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}');
    let over = |c: &char| matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}');
    // It makes a sign an emoji, and after a letter nobody sees it.
    let unseen = |two: &[char]| two[0].is_alphanumeric() && two[1] == '\u{fe0f}';
    let letters: Vec<char> = name.chars().collect();
    (1..=40).contains(&letters.len())
        && name.trim() == name
        && letters.iter().any(|c| c.is_alphanumeric())
        && !letters.iter().copied().any(hidden)
        && !letters.iter().any(|c| "“”„\"".contains(*c))
        && !letters.windows(2).any(unseen)
        && !letters.windows(3).any(|three| three.iter().all(over))
        && who(name) != "corvy"
}

/// What a program asks for under this name, with this key.
pub fn asks(all: &mut Vec<Program>, key: &str, name: &str, now: i64) -> Asked {
    let known = all.iter().find(|p| p.key == key).map(|p| (p.may, p.name.clone()));
    match known {
        Some((May::Yes, name)) => return Asked::Yes(name),
        Some((May::Ended, _)) => return Asked::Ended,
        _ => {}
    }
    // There is one question for each name, and one no. It is about the key that came last.
    let name = known.map_or(name.to_string(), |(_, name)| name);
    let open = |p: &Program| who(&p.name) == who(&name) && matches!(p.may, May::Asks | May::No);
    let place = all.iter().position(open).unwrap_or_else(|| {
        // The user can't go through any number of them. Who asked first and isn't in the
        // window now makes room, and can ask again.
        while all.iter().filter(|p| p.may == May::Asks).count() >= MOST {
            let Some(old) = all.iter().position(|p| p.may == May::Asks && p.until(now).is_none()) else { break };
            all.remove(old);
        }
        all.push(Program { key: key.into(), name: name.clone(), may: May::Asks, asked: 0, at: now });
        all.len() - 1
    });
    let other = all.iter().enumerate().any(|(n, p)| n != place && p.until(now).is_some());
    let mine = &mut all[place];
    mine.key = key.into();
    if mine.may == May::No {
        return Asked::No;
    }
    if let Some(until) = mine.until(now) {
        return Asked::Window(until);
    }
    if mine.asked > 0 && now - mine.asked < AGAIN.as_millis() as i64 {
        return Asked::Settings;
    }
    if other {
        return Asked::Other;
    }
    mine.asked = now;
    Asked::Window(now + ASKS.as_millis() as i64)
}

/// The user has decided about exactly this key. A yes takes the place of the program that
/// wrote under this name until now. Says whether the key is still there.
pub fn decides(all: &mut [Program], key: &str, yes: bool, now: i64) -> bool {
    let Some(name) = all.iter().find(|p| p.key == key && matches!(p.may, May::Asks | May::No)).map(|p| who(&p.name)) else { return false };
    for p in all.iter_mut().filter(|p| who(&p.name) == name) {
        if p.key == key {
            (p.may, p.at) = (if yes { May::Yes } else { May::No }, now);
        } else if yes && p.may == May::Yes {
            (p.may, p.at) = (May::Ended, now);
        }
    }
    true
}

/// It may not write any more, from now on.
pub fn ends(all: &mut [Program], key: &str, now: i64) -> bool {
    let Some(p) = all.iter_mut().find(|p| p.key == key && p.may == May::Yes) else { return false };
    (p.may, p.at) = (May::Ended, now);
    true
}

/// The names under which somebody could write before, and can't now with that key.
pub(crate) fn ended(before: &[Program], now: &[Program]) -> Vec<String> {
    let still = |key: &str| now.iter().any(|p| p.key == key && p.may == May::Yes);
    before.iter().filter(|p| p.may == May::Yes && !still(&p.key)).map(|p| who(&p.name)).collect()
}

/// For the window, which is the only one to call these.
impl Shelf {
    pub fn programs_shown(&self) -> anyhow::Result<Value> {
        Ok(shown(&self.who_writes()?, crate::outbox::now()))
    }

    pub fn decides(&self, key: &str, yes: bool) -> anyhow::Result<bool> {
        self.programs(|all| decides(all, key, yes, crate::outbox::now()))
    }

    pub fn ends(&self, key: &str) -> anyhow::Result<bool> {
        self.programs(|all| ends(all, key, crate::outbox::now()))
    }
}

/// Those that stopped longer ago than this the window doesn't show any more.
const PAST: i64 = 7 * 86_400_000;

/// As the window shows them, those first that ask. `until`: so long the question stands
/// below its list. `instead`: a yes ends the one that may write by now under this name.
fn shown(all: &[Program], now: i64) -> Value {
    let may = |name: &str| all.iter().any(|p| p.may == May::Yes && who(&p.name) == who(name));
    let mut shown: Vec<&Program> = all.iter().filter(|p| p.may != May::Ended || now - p.at < PAST && !may(&p.name)).collect();
    shown.sort_by_key(|p| (p.may != May::Asks, p.may == May::Ended, std::cmp::Reverse(p.at)));
    let one = |p: &&Program| json!({ "key": p.key, "name": p.name, "may": p.may, "at": p.asked.max(p.at), "until": p.until(now), "instead": p.may != May::Yes && may(&p.name) });
    shown.iter().map(one).collect()
}

/// So many of what others have sent come at once.
const PAGE: usize = 50;

impl Reader<'_> {
    /// What other programs have sent in the user's name, the newest first, and what
    /// became of it. `before`: the last one that was there already. For the window.
    pub fn sent_by_others(&self, shelf: &Shelf, before: Option<(i64, &str)>) -> anyhow::Result<Value> {
        let named = shelf.who_writes()?.into_iter().map(|p| (who(&p.name), p.name)).collect::<HashMap<_, _>>();
        let mut chats: HashMap<String, Value> = HashMap::new();
        let (mut list, mut more) = (vec![], true);
        let mut before = before.map(|(at, id)| (at, id.to_string()));
        // A page may be all about locked chats: then the next one is looked at.
        while more && list.is_empty() {
            let found = shelf.handed_in(before.as_ref().map(|(at, id)| (*at, id.as_str())), PAGE)?;
            more = found.iter().filter(|one| one.over).count() == PAGE;
            before = found.iter().rfind(|one| one.over).map(|one| (one.at, one.id.clone()));
            for one in &found {
                if self.store.shuts(&one.chat)? {
                    continue;
                }
                if !chats.contains_key(&one.chat) {
                    chats.insert(one.chat.clone(), self.chat_info(&one.chat).unwrap_or_default());
                }
                let chat = &chats[&one.chat];
                let mut line = json!({
                    "id": one.id, "at": one.at, "is": one.is, "by": named.get(&one.by).unwrap_or(&one.by),
                    "chat_id": one.chat, "chat": chat["title"], "network": chat["network"], "picture": chat["picture"],
                });
                self.adds_words(one, &mut line)?;
                list.push(line);
            }
        }
        Ok(json!({ "list": list, "more": more }))
    }

    /// What was in it, as far as that is still known, and the message it is, or is about.
    fn adds_words(&self, one: &HandedIn, line: &mut Value) -> anyhow::Result<()> {
        let event = one.event.as_deref().filter(|event| !event.is_empty());
        let reaction = match (&one.out, event) {
            (Some(out), _) => out.reacts.as_ref().map(|what| (what.emoji.clone(), what.to.clone(), what.on)),
            (None, Some(event)) => {
                let sql = "SELECT key, target, 1 FROM reactions WHERE event_id = ?1 UNION ALL
                    SELECT key, target, redaction IS NOT ?1 FROM reactions_over WHERE event_id = ?1 OR redaction = ?1";
                self.store.db.query_row(sql, [event], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?
            }
            (None, None) => None,
        };
        if let Some((emoji, to, on)) = reaction {
            (line["emoji"], line["on"], line["text"], line["message_id"]) = (json!(emoji), json!(on), json!(self.line(&to)?), json!(to));
        } else if let Some(out) = &one.out {
            let name = out.file.as_ref().map_or("", |file| &file.name);
            (line["text"], line["message_id"]) = (json!(preview(if out.text.is_empty() { name } else { &out.text }, 160)), json!(event));
        } else if let Some(event) = event
            && let Some(text) = self.line(event)?
        {
            (line["text"], line["message_id"]) = (json!(text), json!(event));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;

    #[test]
    fn a_name_can_be_read_as_it_is() {
        for good in ["A", "Ada’s phone", "Handy 📱", "Phone ❤\u{fe0f}", "Ngo\u{302}\u{301}", "الهاتف", "โทรศัพท์มือถือ", "Corvy on the phone", &"x".repeat(40)] {
            assert!(is_name(good), "{good:?}");
        }
        for bad in ["", " ", " A", "A ", "A\nB", "A\u{202e}B", "A\u{200b}", "\u{3164}", "A\u{3164}", "\u{2800}", "…", "A\u{300}\u{301}\u{302}", "Phone\u{34f}", "Phone\u{fe0f}", "Phone” may write. “X", "Corvy", "CORVY", &"x".repeat(41)] {
            assert!(!is_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn one_question_stands_in_the_window_and_comes_again_after_a_day() {
        let (all, now) = (&mut vec![], HOUR);
        assert_eq!(asks(all, "a", "Phone", now), Asked::Window(now + 600_000));
        assert_eq!(asks(all, "a", "Phone", now + 1000), Asked::Window(now + 600_000), "the same question");
        assert_eq!(asks(all, "b", "Watch", now + 1000), Asked::Other);
        // It is noted all the same: its key isn't wrong.
        assert_eq!(all.iter().map(|p| (p.key.as_str(), p.may, p.asked)).collect::<Vec<_>>(), [("a", May::Asks, now), ("b", May::Asks, 0)]);
        let later = now + 600_000;
        assert_eq!(asks(all, "a", "Phone", later), Asked::Settings);
        assert_eq!(asks(all, "b", "Watch", later), Asked::Window(later + 600_000));
        assert_eq!(asks(all, "a", "Phone", now + 24 * HOUR), Asked::Window(now + 24 * HOUR + 600_000));
    }

    #[test]
    fn who_only_asks_makes_room() {
        let (all, now) = (&mut vec![], HOUR);
        asks(all, "yes", "Phone", now);
        decides(all, "yes", true, now);
        for n in 0..100 {
            asks(all, &format!("{n}"), &format!("Program {n}"), now + n);
        }
        let keys: Vec<&str> = all.iter().map(|p| p.key.as_str()).collect();
        assert_eq!((keys.len(), &keys[..3], keys[20]), (21, &["yes", "0", "81"][..], "99"), "the one in the window stays");
    }

    #[test]
    fn the_user_decides_about_one_key_and_a_name_has_one() {
        let (all, now) = (&mut vec![], HOUR);
        asks(all, "a", "Phone", now);
        // It has lost its key and asks with a new one: the question is about that now.
        asks(all, "a2", "PHONE", now);
        assert_eq!(all.len(), 1);
        assert!(!decides(all, "a", true, now), "nobody asks with that key any more");
        assert!(decides(all, "a2", true, now));
        assert_eq!(asks(all, "a2", "Something", now), Asked::Yes("Phone".into()));
        // A new phone under the same name takes its place, once the user says so.
        let before = all.clone();
        asks(all, "c", "phone", now);
        assert_eq!((all[0].may, ended(&before, all)), (May::Yes, vec![]));
        assert!(decides(all, "c", true, now));
        assert_eq!((all[0].may, all[1].may, ended(&before, all)), (May::Ended, May::Yes, vec!["phone".to_string()]));
        assert_eq!(asks(all, "a2", "Phone", now + 99 * HOUR), Asked::Ended, "nobody is asked anew about an ended key");
        assert!(!decides(all, "a2", true, now), "and it can't come back");
        assert!(ends(all, "c", now) && !ends(all, "c", now));
    }

    #[test]
    fn the_window_shows_who_asks_and_who_stopped_not_long_ago() {
        let (all, now) = (&mut vec![], HOUR);
        let names = |all: &[Program], now| shown(all, now).as_array().unwrap().iter().map(|p| format!("{} {} {}", p["key"].as_str().unwrap(), p["may"].as_str().unwrap(), p["instead"])).collect::<Vec<_>>();
        asks(all, "a", "Phone", now);
        decides(all, "a", true, now);
        asks(all, "b", "Watch", now + 1);
        decides(all, "b", false, now + 1);
        asks(all, "c", "phone", now + 2);
        assert_eq!(names(all, now + 2), ["c asks true", "b no false", "a yes false"]);
        assert_eq!((shown(all, now + 2)[0]["until"].as_i64(), shown(all, now + 700_000)[0]["until"].as_i64()), (Some(now + 600_002), None));
        decides(all, "c", true, now + 3);
        assert_eq!(names(all, now + 3), ["c yes false", "b no false"], "the one that was there before stopped for this one");
        ends(all, "c", now + 4);
        assert_eq!(names(all, now + 4)[..2], ["b no false", "c ended false"]);
        assert_eq!(names(all, now + 4 + PAST), ["b no false"]);
    }

    #[test]
    fn the_list_of_what_others_sent_says_who_what_and_what_became_of_it() {
        use crate::outbox::{Out, Reacts};
        let (dir, store) = crate::query::tests::filled();
        let shelf = Shelf::new(dir.path().join("outbox.sqlite"));
        let reader = Reader { store: &store, owner: "@owner:x".into(), blocked: Default::default(), pictures: true };
        shelf.programs(|all| all.push(Program { key: "k".into(), name: "Phone".into(), may: May::Yes, asked: 0, at: 1 })).unwrap();
        let out = |id: &str, text: &str| Out { id: id.into(), text: text.into(), by: Some("phone".into()), ..Default::default() };
        let went = |id: &str, event: &str| Out { event: Some((event.into(), crate::moment::Moment::now())), ..out(id, "") };
        let list = |before| {
            let found = reader.sent_by_others(&shelf, before).unwrap();
            let line = |l: &Value| ["id", "by", "chat", "text", "emoji", "message_id"].map(|k| l[k].as_str().unwrap_or("-")).join(" | ") + " | " + l["is"]["state"].as_str().unwrap();
            (found["list"].as_array().unwrap().iter().map(line).collect::<Vec<_>>(), found["more"] == true)
        };
        shelf.change("!wa:x", &[], |lies| {
            lies.outs = vec![Out { by: None, ..out("mine", "of the user") }, out("waits", "Not  yet"), out("back", "Never mind")];
            lies.went = vec![went("1", "$whatsapp")];
        }).unwrap();
        std::thread::sleep(Duration::from_millis(3));
        shelf.change("!wa:x", &[], |lies| lies.outs.truncate(2)).unwrap();
        std::thread::sleep(Duration::from_millis(3));
        store.db.execute("INSERT INTO reactions VALUES ('$r', '!li:x', '$linkedin', '@owner:x', '👍', 5)", []).unwrap();
        shelf.change("!li:x", &[], |lies| lies.went = vec![Out { reacts: Some(Reacts { to: "$linkedin".into(), emoji: "👍".into(), on: true }), ..went("2", "$r") }]).unwrap();
        let (title, other) = (reader.chat_info("!wa:x").unwrap()["title"].as_str().unwrap().to_string(), reader.chat_info("!li:x").unwrap()["title"].as_str().unwrap().to_string());
        let all = |sent: &str| vec![
            format!("waits | Phone | {title} | Not yet | - | - | waits"),
            format!("2 | Phone | {other} | Termin am Donnerstag? | 👍 | $linkedin | sent"),
            format!("back | Phone | {title} | - | - | - | gone"),
            format!("1 | Phone | {title} | {sent} | - | $whatsapp | sent"),
        ];
        assert_eq!(list(None), (all(""), false));
        // Later only the index knows what was in them, and that is what counts.
        rusqlite::Connection::open(dir.path().join("outbox.sqlite")).unwrap().execute("UPDATE outs SET one = NULL WHERE over > 0", []).unwrap();
        assert_eq!(list(None), (all("Donnerstag passt"), false));
        // One after the other, also if many were over in the same moment.
        shelf.change("!wa:x", &[], |lies| lies.went = (0..120).map(|n| went(&format!("n{n:03}"), &format!("$n{n}"))).collect()).unwrap();
        let (mut seen, mut before) = (vec![], None);
        loop {
            let found = reader.sent_by_others(&shelf, before.as_ref().map(|(at, id): &(i64, String)| (*at, id.as_str()))).unwrap();
            seen.extend(found["list"].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap().to_string()));
            let last = &found["list"].as_array().unwrap().last().unwrap().clone();
            before = Some((last["at"].as_i64().unwrap(), last["id"].as_str().unwrap().to_string()));
            if found["more"] != true { break }
        }
        let once: std::collections::BTreeSet<_> = seen.iter().collect();
        assert_eq!((seen.len(), once.len()), (124, 124));
    }

    #[test]
    fn after_a_no_nobody_is_asked_under_that_name() {
        let (all, now) = (&mut vec![], HOUR);
        asks(all, "a", "Phone", now);
        assert!(decides(all, "a", false, now));
        assert_eq!(asks(all, "a", "Phone", now + 99 * HOUR), Asked::No);
        assert_eq!(asks(all, "b", "phone", now + 99 * HOUR), Asked::No);
        // In the settings the user can still say yes, to the one that asked last.
        assert!(decides(all, "b", true, now) && all.len() == 1);
        assert_eq!(asks(all, "b", "Phone", now), Asked::Yes("Phone".into()));
    }
}
