//! Where a message says someone or something is: its coordinates and, for the
//! window and for agents, a place with a name.

use crate::bridged;
use serde_json::{json, Value};

/// "geo:48.137,11.575;u=35" as the index keeps it: "48.137,11.575".
pub fn from_uri(uri: &str) -> Option<String> {
    let numbers = uri.get(..4).filter(|s| s.eq_ignore_ascii_case("geo:")).map(|_| &uri[4..])?;
    let numbers = numbers.split([';', '?']).next()?;
    let (lat, long) = at(numbers)?;
    Some(format!("{lat},{long}"))
}

/// Latitude and longitude, if that is somewhere on earth. A height may follow.
fn at(numbers: &str) -> Option<(f64, f64)> {
    let mut parts = numbers.split(',').map(|n| n.trim().parse::<f64>().ok());
    let (lat, long) = (parts.next()??, parts.next()??);
    (lat.abs() <= 90.0 && long.abs() <= 180.0).then_some((lat, long))
}

/// Someone's own place has no name; Telegram writes "Live Location" there.
fn read(body: &str) -> bridged::Place {
    let mut p = bridged::place(body);
    if p.live {
        p.name = None;
    }
    p
}

/// What a message of the kind "location" says. `geo`: as the index has it; an
/// older index has it only in the text.
pub fn described(body: &str, geo: Option<&str>) -> Value {
    let p = read(body);
    let mut out = json!({});
    if let Some((lat, long)) = geo.and_then(at).or(p.at) {
        out["at"] = json!([lat, long]);
    }
    for (key, text) in [("name", p.name), ("address", p.address), ("words", p.words)] {
        if let Some(text) = text {
            out[key] = json!(text);
        }
    }
    if p.live {
        out["live"] = json!(true);
    }
    out
}

/// In one line: its name, else what it is.
pub fn called(body: &str) -> String {
    let p = read(body);
    p.name.unwrap_or_else(|| if p.live { "Live location" } else { "Location" }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinates_are_somewhere_on_earth_or_nothing() {
        assert_eq!(from_uri("geo:48.137000,11.575000").as_deref(), Some("48.137,11.575"));
        assert_eq!(from_uri("GEO:-33.9,18.4,120;u=35").as_deref(), Some("-33.9,18.4"));
        for nowhere in ["", "geo", "geo:", "geo:1", "geo:91,0", "geo:0,181", "geo:NaN,1", "geo:inf,1", "geo:x,y", "gèo:1,2", "https://example.org/?q=1,2"] {
            assert_eq!(from_uri(nowhere), None, "{nowhere}");
        }
    }

    #[test]
    fn a_place_has_what_was_sent_and_no_more() {
        let cafe = "Location: Lake Café\n1 Shore Road\nhttps://example.org/lake-cafe";
        assert_eq!(described(cafe, Some("48.1,11.5")), json!({ "at": [48.1, 11.5], "name": "Lake Café", "address": "1 Shore Road" }));
        assert_eq!(described(cafe, None), json!({ "name": "Lake Café", "address": "1 Shore Road" }));
        let live = "Live location: 48.1370° N 11.5750° E\nhttps://maps.google.com/?q=48.137000,11.575000\nOn my way\n\nLive updates are only visible in the WhatsApp app.";
        assert_eq!(described(live, None), json!({ "at": [48.137, 11.575], "words": "On my way", "live": true }));
        assert_eq!(described("", Some("nonsense")), json!({}));
        assert_eq!([called(cafe), called(live), called("")], ["Lake Café", "Live location", "Location"]);
    }
}
