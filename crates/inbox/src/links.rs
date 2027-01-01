//! What came along with a link: the page's title, a few words about it and a small picture.
//!
//! The app of whoever sent it looked the page up and put this into the message, as WhatsApp
//! and Signal do; the bridges pass it on. Nothing is asked of the network for it, and nobody
//! has checked it: a title is what the sender says it is. So it is only given out with the
//! address it belongs to, and only if that stands in the text.

use crate::kinds::in_a_line;
use crate::store::Store;
use anyhow::Result;
use rusqlite::OptionalExtension;
use serde_json::{json, Map, Value};

/// The one that counts now: an edit may bring another. Needs `events e`.
pub(crate) const LINK_SQL: &str = "COALESCE((SELECT x.link FROM events x WHERE x.replaces = e.event_id AND x.body != ''
    ORDER BY x.ts DESC LIMIT 1), e.link)";

/// Texts that may have a link, and so something that came along with it. Needs `events`.
pub(crate) const MAYBE_SQL: &str = "(kind = 'text' AND link IS NULL AND body GLOB '*[a-zA-Z0-9].[a-zA-Z]*')";

/// Text for one line of a card: no longer than `most`, without what nobody sees.
fn line(text: &Value, most: usize) -> Option<String> {
    let text = in_a_line(text.as_str()?).split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = text.chars().take(most).collect();
    Some(if cut.len() < text.len() { format!("{}…", cut.trim_end()) } else { cut }).filter(|t| !t.is_empty())
}

/// The first one in a message that says anything, as the index keeps it: `at`, the address as
/// it stands in the text, `title`, `about`, `picture` (mxc://…), and how wide and high that is.
pub fn from_message(content: &Value) -> Option<String> {
    content["com.beeper.linkpreviews"].as_array()?.iter().find_map(|p| {
        let text = |key: &str| p[key].as_str().map(str::trim).filter(|t| !t.is_empty());
        let at = text("matched_url").or(text("og:url")).filter(|at| at.len() <= 4096)?;
        let mut all = Map::new();
        // Some say the address once more where the title belongs.
        for (key, from, most) in [("title", "og:title", 200), ("about", "og:description", 300)] {
            all.extend(line(&p[from], most).filter(|t| t != at).map(|t| (key.to_string(), json!(t))));
        }
        if let Some(picture) = text("og:image").filter(|p| p.starts_with("mxc://")) {
            all.insert("picture".into(), json!(picture));
            let side = |key: &str| p[key].as_i64().or_else(|| p[key].as_str()?.parse().ok()).filter(|n| *n > 0);
            if let (Some(w), Some(h)) = (side("og:image:width"), side("og:image:height")) {
                all.extend([("w".into(), json!(w)), ("h".into(), json!(h))]);
            }
        }
        if all.is_empty() {
            return None;
        }
        all.insert("at".into(), json!(at));
        Some(Value::Object(all).to_string())
    })
}

/// Whether an address stands in a text, and not only as a piece of a longer one: that
/// one may lead somewhere else ("https://example.org" in "https://example.org.example.com").
fn stands_in(at: &str, text: &str) -> bool {
    let goes_on = |c: char| c.is_alphanumeric() || "-_.~/?#&=%@:+".contains(c);
    text.match_indices(at).any(|(i, _)| {
        let (before, after) = (&text[..i], &text[i + at.len()..]);
        let before = before.strip_suffix("www.").unwrap_or(before);
        let before = before.strip_suffix("https://").or(before.strip_suffix("http://")).unwrap_or(before);
        // What follows is a longer address if more than the end of a sentence comes with it.
        let after = after.split(|c: char| !goes_on(c)).next().unwrap_or_default();
        !before.ends_with(|c| goes_on(c) && c != ':') && !after.contains(char::is_alphanumeric)
    })
}

/// It, with the text it came with: nothing if its address doesn't stand there. For the window
/// also whether there is a picture (`Store::link_picture`) and its size.
pub(crate) fn given_out(kept: &str, text: &str, window: bool) -> Option<Value> {
    let mut all: Map<String, Value> = serde_json::from_str(kept).ok()?;
    if !stands_in(all.get("at")?.as_str()?, text) {
        return None;
    }
    if let Some(picture) = all.get_mut("picture") {
        *picture = json!(true);
    }
    all.retain(|k, _| window || matches!(k.as_str(), "at" | "title" | "about"));
    (all.len() > 1).then_some(Value::Object(all))
}

impl Store {
    /// Where the picture of a message's link is (mxc://…).
    pub fn link_picture(&self, message: &str) -> Result<Option<String>> {
        let sql = format!("SELECT json_extract({LINK_SQL}, '$.picture') FROM events e WHERE e.event_id = ?1 AND e.redacted = 0");
        Ok(self.db.query_row(&sql, [message], |r| r.get::<_, Option<String>>(0)).optional()?.flatten())
    }

    /// For a message that came when nobody kept it.
    pub(crate) fn set_link(&self, message: &str, link: &str) -> Result<()> {
        self.db.execute("UPDATE events SET link = ?2 WHERE event_id = ?1 AND redacted = 0", [message, link])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(previews: Value) -> Value {
        from_message(&json!({ "com.beeper.linkpreviews": previews })).map_or(Value::Null, |k| serde_json::from_str(&k).unwrap())
    }

    #[test]
    fn what_came_with_a_link_is_kept_in_short() {
        let boat = json!({ "matched_url": "example.org/boats", "og:title": "Boats\u{202e}\n for  sale", "og:description": "Used ones, and new",
            "og:image": "mxc://x/boat", "og:image:width": 1200, "og:image:height": "630" });
        assert_eq!(
            kept(json!([boat])),
            json!({ "at": "example.org/boats", "title": "Boats for sale", "about": "Used ones, and new", "picture": "mxc://x/boat", "w": 1200, "h": 630 })
        );
        // WhatsApp says nothing with an empty list, and a first one that says nothing isn't it.
        assert_eq!(kept(json!([])), Value::Null);
        assert_eq!(kept(json!([{ "matched_url": "https://example.org", "og:title": "https://example.org" }])), Value::Null);
        assert_eq!(kept(json!([{ "matched_url": "https://example.org" }, { "matched_url": "https://example.com", "og:title": "Two" }]))["title"], "Two");
        // A picture from somewhere else would have to be asked for.
        assert_eq!(kept(json!([{ "matched_url": "https://example.org", "og:title": "One", "og:image": "https://example.org/a.png" }])), json!({ "at": "https://example.org", "title": "One" }));
        let long = kept(json!([{ "matched_url": "https://example.org", "og:title": "ä".repeat(5000) }]));
        assert_eq!(long["title"].as_str().unwrap().chars().count(), 201);
    }

    #[test]
    fn it_is_given_out_only_with_its_address() {
        let kept = from_message(&json!({ "com.beeper.linkpreviews": [{ "matched_url": "https://example.org/a", "og:title": "A", "og:image": "mxc://x/1" }] })).unwrap();
        assert_eq!(given_out(&kept, "see https://example.org/a", false), Some(json!({ "at": "https://example.org/a", "title": "A" })));
        assert_eq!(given_out(&kept, "see https://example.org/a", true).unwrap()["picture"], true, "where it is stays here");
        assert_eq!(given_out(&kept, "see https://example.com/", true), None);
        let only = from_message(&json!({ "com.beeper.linkpreviews": [{ "matched_url": "https://example.org/a", "og:image": "mxc://x/1" }] })).unwrap();
        assert_eq!(given_out(&only, "https://example.org/a", false), None, "that tells an agent nothing");
    }

    #[test]
    fn a_piece_of_a_longer_address_isnt_it() {
        for (at, text) in [
            ("https://example.org", "https://example.org"),
            ("https://example.org", "(see https://example.org/)."),
            ("https://example.org/a", "Here:https://example.org/a, and then?"),
            ("example.org/a", "It is on https://www.example.org/a!"),
            ("example.org/ä", "„example.org/ä“"),
            // Once as a piece, once by itself.
            ("https://example.org", "https://example.org.example.com or https://example.org"),
        ] {
            assert!(stands_in(at, text), "{at} in {text}");
        }
        for (at, text) in [
            ("https://example.org", "https://example.org.example.com/"),
            ("https://example.org", "https://example.org-login.example.com"),
            ("https://example.org", "https://example.org@example.com"),
            ("https://example.org", "https://example.org:80@example.com"),
            ("https://example.org/a", "https://example.org/ab"),
            ("https://example.org/a", "https://example.org/a/../b"),
            ("https://example.org/a", "https://example.com/?to=https://example.org/a"),
            ("example.org/a", "https://my-example.org/a"),
            ("https://example.org", "https://example.com"),
        ] {
            assert!(!stands_in(at, text), "{at} in {text}");
        }
    }
}
