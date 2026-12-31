//! Which other programs of this user may write in their name (door.rs). Each has a key
//! that it made itself. Corvy keeps a checksum of it beside what is written (shelf.rs),
//! so that a key ends in one step with what still waits. Only the window says yes.

use crate::shelf::Shelf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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

/// A name stands in a question in the window: one line, and nothing in it that can't be
/// seen or turns the letters around.
pub fn is_name(name: &str) -> bool {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
    (1..=40).contains(&name.chars().count()) && name.trim() == name && !name.chars().any(hidden)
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
    pub fn decides(&self, key: &str, yes: bool) -> anyhow::Result<bool> {
        self.programs(|all| decides(all, key, yes, crate::outbox::now()))
    }

    pub fn ends(&self, key: &str) -> anyhow::Result<bool> {
        self.programs(|all| ends(all, key, crate::outbox::now()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;

    #[test]
    fn a_name_can_be_read_as_it_is() {
        for good in ["A", "Ada’s phone", "Handy 📱", &"x".repeat(40)] {
            assert!(is_name(good), "{good:?}");
        }
        for bad in ["", " ", " A", "A ", "A\nB", "A\u{202e}B", "A\u{200b}", &"x".repeat(41)] {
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
