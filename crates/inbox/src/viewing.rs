//! Tells the WhatsApp bridge which chat is open in the window, unless the user has turned
//! that off (`whatsapp-online`). WhatsApp then takes them for online: it says who is typing, others
//! see that they are there, and their phone gets no notifications.
//!
//! So it ends as soon as nobody sits in front of it, rather too early than too late. And
//! if this program is gone all at once, the bridge ends it by itself: it forgets what it
//! hasn't been told again for a minute.

use crate::config;
use crate::matrix;
use std::time::{Duration, Instant};

/// The one network that wants to know.
pub const NETWORK: &str = "whatsapp";
/// Without a key or the mouse for so long, nobody is there.
const ALONE: Duration = Duration::from_secs(60);
/// The bridge is told again after this, and forgets it after `FORGETS`.
const AGAIN: Duration = Duration::from_secs(40);
const FORGETS: Duration = Duration::from_secs(60);

/// How it is at this moment.
pub struct Now<'a> {
    /// The user hasn't turned it off, and the chat isn't a locked one whose folder is shut.
    pub wanted: bool,
    /// The WhatsApp chat that is open in the window, while that has the keyboard.
    pub chat: Option<&'a str>,
    /// How long ago a key or the mouse was touched.
    pub untouched: Duration,
    /// Locked, asleep or about to be, or its screen is off.
    pub dark: bool,
}

impl<'a> Now<'a> {
    /// The chat somebody is looking at, as far as WhatsApp may know.
    pub fn looks_at(&self) -> Option<&'a str> {
        self.chat.filter(|_| self.wanted && !self.dark && self.untouched < ALONE)
    }
}

/// What became of what the bridge was told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard {
    Yes,
    /// It isn't there, or has no connection to WhatsApp: then the user isn't online either.
    No,
    /// It took too long. The bridge may break off then, without having told WhatsApp, and
    /// says nothing when it is told the same again: for it, that is done.
    Maybe,
}

struct Open {
    chat: String,
    told: Instant,
    sure: bool,
}

/// What the bridge was told last. `tell(chat, true)` opens one, `false` closes it.
pub struct Viewing<T> {
    tell: T,
    open: Option<Open>,
}

impl<T: FnMut(&str, bool) -> Heard> Viewing<T> {
    pub fn new(tell: T) -> Viewing<T> {
        Viewing { tell, open: None }
    }

    /// True as long as the bridge may have one open.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn looks_at(&mut self, chat: Option<&str>, now: Instant) {
        match (chat, self.open.take()) {
            (Some(chat), Some(o)) if o.chat == chat && o.sure && now.duration_since(o.told) < AGAIN => self.open = Some(o),
            // Another one takes the place of the one before. It counts as open also if there
            // was no answer: the bridge may have heard it.
            (Some(chat), before) => {
                let (same, other) = before.map_or((None, None), |o| if o.chat == chat { (Some(o), None) } else { (None, Some(o)) });
                let heard = match same {
                    Some(o) if !o.sure => self.anew(chat),
                    _ => (self.tell)(chat, true),
                };
                // If it isn't taken, for example in a chat of an ended login, the one before
                // is still open there.
                let left = other.filter(|_| heard == Heard::No).and_then(|o| self.close(o, now));
                self.open = left.or(Some(Open { chat: chat.into(), told: now, sure: heard != Heard::Maybe }));
            }
            (None, Some(o)) => self.open = self.close(o, now),
            (None, None) => {}
        }
    }

    /// What is left of it, and has to be tried again.
    fn close(&mut self, o: Open, now: Instant) -> Option<Open> {
        let heard = match o.sure || self.anew(&o.chat) != Heard::Maybe {
            true => (self.tell)(&o.chat, false),
            false => Heard::Maybe,
        };
        let over = match heard {
            Heard::Yes => true,
            Heard::No => now.duration_since(o.told) >= FORGETS,
            Heard::Maybe => false,
        };
        (!over).then_some(Open { sure: heard != Heard::Maybe, ..o })
    }

    /// The bridge has a new connection and has said there that the user is offline. It
    /// says they are online only when a chat is opened, so that is done anew.
    pub fn again(&mut self, now: Instant) {
        if let Some(o) = self.open.take() {
            let heard = self.anew(&o.chat);
            self.open = Some(Open { told: now, sure: heard != Heard::Maybe, ..o });
        }
    }

    /// Nobody will look again: Corvy quits, or the Mac goes to sleep.
    pub fn end(&mut self, now: Instant) {
        self.looks_at(None, now);
        if self.open.as_ref().is_some_and(|o| !o.sure) {
            self.looks_at(None, now);
        }
    }

    /// Closes it and opens it again. So the bridge has something new to say, whatever it
    /// has said before.
    fn anew(&mut self, chat: &str) -> Heard {
        match (self.tell)(chat, false) {
            Heard::Yes => (self.tell)(chat, true),
            heard => heard,
        }
    }
}

/// Says it to the bridge on this Mac.
pub fn tell_bridge(owner: &str, chat: &str, open: bool) -> Heard {
    match (config::bridge_port(NETWORK), config::provisioning_secret(NETWORK)) {
        (Some(port), Some(secret)) => matrix::bridge_viewing(port, &secret, owner, chat, open),
        _ => Heard::No,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn it_is_only_told_while_somebody_sits_there() {
        let now = |wanted, chat, secs, dark| Now { wanted, chat, untouched: secs * S, dark }.looks_at().is_some();
        assert!(now(true, Some("!a:x"), 0, false) && now(true, Some("!a:x"), 59, false));
        assert!(!now(false, Some("!a:x"), 0, false), "the switch is off");
        assert!(!now(true, None, 0, false), "no chat of WhatsApp, or the window isn't in front");
        assert!(!now(true, Some("!a:x"), 60, false), "nobody has touched anything for a minute");
        assert!(!now(true, Some("!a:x"), 0, true), "it is locked or asleep");
    }

    /// What the bridge hears while `looks` happen, as (second, chat). `slow`: in these
    /// seconds it takes too long with the first thing it is told; `no`: there it isn't.
    fn heard(looks: &[(u32, Option<&str>)], slow: &[u32], no: &[u32]) -> Vec<String> {
        let (said, second, from) = (RefCell::new(vec![]), RefCell::new(0), Instant::now());
        let mut v = Viewing::new(|chat: &str, open| {
            let at = *second.borrow();
            let first = !said.borrow().iter().any(|s: &String| s.starts_with(&format!("{at} ")));
            said.borrow_mut().push(format!("{at} {}{chat}", if open { '+' } else { '-' }));
            match () {
                _ if no.contains(&at) => Heard::No,
                _ if first && slow.contains(&at) => Heard::Maybe,
                _ => Heard::Yes,
            }
        });
        for (at, chat) in looks {
            second.replace(*at);
            v.looks_at(*chat, from + *at * S);
        }
        drop(v);
        said.into_inner()
    }

    #[test]
    fn it_is_told_again_in_time_and_closed_at_once() {
        let every_five: Vec<_> = (0..=20).map(|n| (n * 5, Some("a"))).chain([(102, None), (107, None)]).collect();
        assert_eq!(heard(&every_five, &[], &[]), ["0 +a", "40 +a", "80 +a", "102 -a"]);
        // Another chat replaces the one before, and the one that is closed is the last one.
        assert_eq!(heard(&[(0, Some("a")), (3, Some("b")), (9, None)], &[], &[]), ["0 +a", "3 +b", "9 -b"]);
        assert!(heard(&[(0, None), (5, None)], &[], &[]).is_empty());
    }

    #[test]
    fn after_a_new_connection_it_is_opened_anew() {
        let (said, from) = (RefCell::new(String::new()), Instant::now());
        let mut v = Viewing::new(|_: &str, open| {
            said.borrow_mut().push(if open { '+' } else { '-' });
            Heard::Yes
        });
        v.again(from);
        v.looks_at(Some("a"), from);
        v.again(from + 30 * S);
        v.looks_at(Some("a"), from + 45 * S); // told 15 seconds ago
        v.looks_at(None, from + 50 * S);
        v.again(from + 55 * S);
        v.looks_at(None, from + 60 * S);
        drop(v);
        assert_eq!(said.into_inner(), "+-+-");
    }

    #[test]
    fn what_wasnt_answered_is_closed_anew_until_it_is() {
        let look = [(0, Some("a")), (5, None), (10, None), (15, None), (20, None)];
        // Told only to close again, the bridge would find nothing to close.
        assert_eq!(heard(&look, &[5], &[]), ["0 +a", "5 -a", "10 -a", "10 +a", "10 -a"]);
        assert_eq!(heard(&look, &[5, 10], &[]), ["0 +a", "5 -a", "10 -a", "15 -a", "15 +a", "15 -a"]);
        assert_eq!(heard(&look, &[0], &[]), ["0 +a", "5 -a", "5 +a", "5 -a"], "WhatsApp may know it is open, and the bridge not");
        let long: Vec<_> = (0..100).map(|n| (n * 5, (n == 0).then_some("a"))).collect();
        assert_eq!(heard(&long, &(1..99).map(|n| n * 5).collect::<Vec<_>>(), &[]).len(), 1 + 98 + 3, "however long it takes");
    }

    #[test]
    fn what_wasnt_answered_is_opened_anew() {
        let look = [(0, Some("a")), (5, Some("a")), (10, Some("a")), (15, Some("b")), (20, None)];
        assert_eq!(heard(&look, &[0], &[]), ["0 +a", "5 -a", "5 +a", "15 +b", "20 -b"]);
        assert_eq!(heard(&look, &[15], &[]), ["0 +a", "15 +b", "20 -b", "20 +b", "20 -b"]);
    }

    #[test]
    fn without_a_bridge_it_ends_when_that_would_have_forgotten_it() {
        assert_eq!(heard(&[(0, Some("a")), (30, None), (60, None), (65, None)], &[], &[30, 60]), ["0 +a", "30 -a", "60 -a"]);
        assert_eq!(heard(&[(0, Some("a")), (5, None), (10, None), (60, None), (65, None)], &[5], &[10, 60]), ["0 +a", "5 -a", "10 -a", "10 -a", "60 -a"]);
    }

    /// Chat `no` is one the bridge has no login for.
    #[test]
    fn a_chat_that_isnt_taken_leaves_none_open() {
        let (said, from) = (RefCell::new(String::new()), Instant::now());
        let mut v = Viewing::new(|chat: &str, open| {
            said.borrow_mut().push_str(&format!("{}{chat} ", if open { '+' } else { '-' }));
            if chat == "no" { Heard::No } else { Heard::Yes }
        });
        for (n, chat) in [Some("a"), Some("no"), Some("no"), Some("b"), None].into_iter().enumerate() {
            v.looks_at(chat, from + n as u32 * 5 * S);
        }
        assert!(!v.is_open());
        drop(v);
        assert_eq!(said.into_inner(), "+a +no -a +b -b ");
    }

    #[test]
    fn who_quits_tries_it_once_more_at_once() {
        for (answers, said) in [(vec![Heard::Yes], "+-"), (vec![Heard::Maybe], "+--+-"), (vec![Heard::Maybe; 9], "+--"), (vec![Heard::No], "+-")] {
            let (heard, mut answers) = (RefCell::new(String::new()), answers.into_iter());
            let mut v = Viewing::new(|_: &str, open| {
                heard.borrow_mut().push(if open { '+' } else { '-' });
                if heard.borrow().len() == 1 { Heard::Yes } else { answers.next().unwrap_or(Heard::Yes) }
            });
            v.looks_at(Some("a"), Instant::now());
            v.end(Instant::now());
            drop(v);
            assert_eq!(heard.into_inner(), said);
        }
    }
}
