//! What a message was when its bridge could only say something about it.
//!
//! What a bridge can't bring over it stands in for with a line of its own, in
//! English and for people who run bridges: "Old photo. Media will be requested
//! from your phone automatically soon." Here that is a photo again, someone's
//! and with their words, whose file isn't on this Mac. All of it is data from
//! others: it is taken apart, never followed, and what makes no sense stays as
//! it came. `docs/research/2026-12-29-kinds.md` has where each line is from.

use crate::kinds;
use crate::store::Event;
use serde_json::Value;

/// The file is no longer on the phone either.
pub const GONE: &str = "gone";
/// Not on this Mac; the network's app on the phone can show it.
pub const PHONE: &str = "phone";

const FORWARDED: &str = "↷ Forwarded message";

/// What stood behind a bridge's line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meant {
    /// As in `events.kind`; none: what it was before, this only says how the
    /// second try for its file went. "other" is a thing without words, and
    /// `body` is its name.
    pub kind: Option<&'static str>,
    pub body: String,
    pub file_name: Option<String>,
    pub mimetype: Option<String>,
    /// Why it isn't here, as in `events.missing`: `GONE`, `PHONE`, or that it
    /// is a copy of something else (`copy_of`). None: it is all here.
    pub missing: Option<&'static str>,
    /// As in `events.info`.
    pub info: Option<String>,
}

/// What a message says about its file, for `events.info`: only what is used,
/// and only numbers that can be true.
pub fn info(content: &Value) -> Option<String> {
    let said = &content["info"];
    let mut out = serde_json::Map::new();
    for (key, most) in [("size", 1 << 40), ("duration", 7 * 86_400_000), ("w", 100_000), ("h", 100_000)] {
        // A bridge may write 12.0.
        let number = said[key].as_u64().or_else(|| said[key].as_f64().filter(|n| *n > 0.0).map(|n| n as u64));
        if let Some(n) = number.filter(|n| (1..=most).contains(n)) {
            out.insert(key.into(), n.into());
        }
    }
    if said["fi.mau.gif"] == true {
        out.insert("gif".into(), true.into());
    }
    if content["org.matrix.msc3245.voice"].is_object() {
        out.insert("voice".into(), true.into());
    }
    if content["com.beeper.view_limited"].is_object() {
        out.insert("once".into(), true.into());
    }
    (!out.is_empty()).then(|| Value::Object(out).to_string())
}

/// Makes a message out of a bridge's line about it. `content` is what the
/// message says now; false if it says it itself.
pub fn read_into(e: &mut Event, content: &Value) -> bool {
    let Some(m) = meant(content) else { return false };
    // An edit that only says how a second try went. The kind is not looked at.
    e.kind = m.kind.unwrap_or("notice").into();
    e.body = Some(m.body).filter(|b| !b.is_empty());
    (e.file_name, e.mimetype, e.media_url) = (m.file_name, m.mimetype, None);
    (e.missing, e.info) = (m.missing.map(String::from), m.info);
    true
}

/// Reads the content of a message. None: it is what it says it is.
pub fn meant(content: &Value) -> Option<Meant> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let body = text(&content["body"]);
    let inner = &content["org.matrix.msc4553.forwarded"]["content"];
    let msgtype = content["msgtype"].as_str().unwrap_or("");
    if msgtype == "m.notice" {
        // What WhatsApp's bridge keeps of a file it didn't get says all of it.
        let kept = &content["fi.mau.whatsapp.failed_media"];
        if let Some(ty) = kept["type_description"].as_str() {
            let (kind, _) = file_kind(ty);
            let was = &kept["content"];
            let (name, before) = (text(&was["filename"]), text(&was["body"]));
            let (header, line) = split_header(&body);
            let (_, below) = split_words(line);
            // Someone who changes what they wrote with it: then only that stands here.
            let mended = ![format!("Old {ty}."), format!("Failed to bridge {ty},")].iter().any(|own| line.starts_with(own));
            let words = if mended { line } else if below.is_empty() { &before } else { &below };
            return Some(Meant {
                kind: Some(kind),
                body: format!("{header}{}", if *words == name { "" } else { words }).trim_end().into(),
                file_name: Some(name).filter(|n| !n.is_empty()),
                mimetype: was["info"]["mimetype"].as_str().map(String::from),
                missing: Some(PHONE),
                info: info(was),
            });
        }
        if let Some(raw) = content["fi.mau.whatsapp.unsupported_message_data"].as_str() {
            let nothing = |m: &Meant| m.kind == Some("text") && m.body.is_empty();
            let found = unbase64(raw).and_then(|raw| whatsapp(&raw, 0)).filter(|m| !nothing(m));
            let (header, line) = split_header(&body);
            return Some(found.unwrap_or_else(|| other("Message", PHONE)).with(header, &split_words(line).1));
        }
        return from_line(&body);
    }
    if content["com.beeper.action_message"]["type"] == "call" {
        let said = body.trim_end_matches(" Use the WhatsApp app to answer.").trim_end_matches('.');
        return (said != body).then(|| Meant { missing: None, ..other(said, PHONE) });
    }
    // Anyone can write that sentence, but only a bridge puts the poll beside it.
    let poll = [content, inner].iter().any(|c| c["org.matrix.msc3381.poll.start"].is_object());
    if let Some((poll, app)) = body.strip_suffix(" to vote.)").filter(|_| poll).and_then(|b| b.rsplit_once("(This message is a poll. Please open ")) {
        let (header, poll) = split_header(poll);
        let lines: Vec<&str> = poll.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let body = format!("{header}Poll: {}\n\nYou can vote in {app}.", lines.join("\n"));
        return Some(Meant { kind: Some("text"), body, ..Default::default() });
    }
    // A sticker or a place that was passed on has its words one level down.
    if body.is_empty() && inner["body"].as_str().is_some_and(|b| !b.is_empty()) && msgtype == "m.location" {
        return Some(Meant { kind: Some("location"), body: format!("{FORWARDED}\n{}", text(&inner["body"])), ..Default::default() });
    }
    None
}

/// Reads a line by which a bridge says that something didn't come over.
fn from_line(line: &str) -> Option<Meant> {
    let (header, rest) = split_header(line);
    let (said, words) = split_words(rest);
    let file = |ty: &str| {
        let (kind, name) = file_kind(ty);
        Meant { kind: Some(kind), file_name: name.map(String::from), missing: Some(PHONE), ..Default::default() }
    };
    let named = |name: &str| {
        let kind = match kinds::named_like(name) {
            Some("picture") => "image",
            Some(film) => film,
            None if sounds(name) => "audio",
            None => "file",
        };
        Meant { kind: Some(kind), file_name: (!name.is_empty()).then(|| kinds::file_name(name)), missing: Some(PHONE), ..Default::default() }
    };
    let found = if let Some(why) = said.strip_prefix("Failed to bridge media after re-requesting it from your phone: ") {
        let gone = why.contains("no longer available on phone");
        Meant { missing: Some(if gone { GONE } else { PHONE }), ..Default::default() }
    } else if let Some(ty) = between(said, "Failed to bridge ", ", please view it on the WhatsApp app") {
        file(ty)
    } else if let Some(ty) = said.strip_prefix("Old ").and_then(|s| s.split_once(". ")).map(|(ty, _)| ty).filter(|ty| is_file(ty)) {
        file(ty)
    } else if let Some(name) = said.strip_prefix("Attachment no longer available") {
        named(name.trim())
    } else if let Some(name) = said.strip_prefix("Failed to handle attachment ") {
        named(name.split_once(": ").map_or("", |(name, _)| name).trim())
    } else if said.starts_with("Failed to handle sticker: ") {
        file("sticker")
    } else if said.starts_with("Failed to convert voice message") {
        file("voice message")
    } else if let Some(name) = said.strip_prefix("Too large file") {
        // " film.mp4 (2100.00 MiB)" on Telegram, " (2100 MB)" on Slack.
        named(name.rsplit_once(" (").map_or(name, |(name, _)| name).trim())
    } else if let Some(caption) = said.strip_prefix("Started sharing live location") {
        other(&["Live location", caption.trim_start_matches(": ")].join("\n"), PHONE)
    } else if let Some(what) = between(said, "Unrecognized ", " attachment message. Use the Instagram app to view.").or(between(said, "Unrecognized ", " attachment type")) {
        other(&capital(what), PHONE)
    } else if said.starts_with("This ") && said.contains(" once. Use the ") && said.ends_with(" app to view.") {
        other("View-once message", PHONE)
    } else if let Some(what) = said.strip_suffix(" are not yet supported. Open Telegram to view.") {
        other(&capital(what), PHONE)
    } else {
        let (_, kind, name, why) = LINES.iter().find(|(start, ..)| said.starts_with(start))?;
        match *kind {
            "other" => other(name, why),
            kind => Meant { kind: Some(kind), missing: Some(why), ..Default::default() },
        }
    };
    Some(found.with(header, &words))
}

/// What the bridges themselves write below their lines.
const SECOND: [&str; 5] = [
    "Use the WhatsApp app to see the location.",
    "Please open in the Messenger app",
    "Please open in the Instagram app",
    "You can see the location in the Messenger app",
    "You can see the location in the Instagram app",
];

/// A bridge's line and what someone wrote: it stands below, after an empty
/// line, and may have empty lines itself.
fn split_words(text: &str) -> (&str, String) {
    let (said, below) = text.split_once("\n\n").unwrap_or((text, ""));
    (said, below.split("\n\n").filter(|p| !SECOND.contains(p)).collect::<Vec<_>>().join("\n\n"))
}

impl Meant {
    /// With the line that says it was passed on, and what someone wrote.
    fn with(mut self, header: &str, words: &str) -> Meant {
        let gap = if self.body.is_empty() || words.is_empty() { "" } else { "\n" };
        self.body = format!("{header}{}{gap}{words}", self.body).trim_end().into();
        self
    }
}

/// How the lines begin that are always the same, the longer of two first.
const LINES: [(&str, &str, &str, &str); 42] = [
    // WhatsApp
    ("Unknown message type, please view it on the WhatsApp app", "other", "Message", PHONE),
    ("You received a view once ", "other", "View-once message", PHONE),
    ("You sent a view once message", "other", "View-once message", PHONE),
    ("You received a one-time passcode.", "other", "One-time code", PHONE),
    ("Failed to decrypt comment", "other", "Comment", PHONE),
    ("Failed to parse event message", "other", "Event", PHONE),
    ("Failed to reupload vcard", "other", "Contact", PHONE),
    ("Unsupported business message", "other", "Message from a business", PHONE),
    ("Decrypting message from WhatsApp failed", "other", "Message that hasn't arrived yet", PHONE),
    ("This message is in a restricted chat", "other", "Message in a restricted chat", PHONE),
    ("This Meta AI message can only be viewed", "other", "Message from Meta AI", PHONE),
    // Signal
    ("Sent a view-once message.", "other", "View-once message", PHONE),
    ("View-once media is no longer available.", "other", "View-once message", GONE),
    ("Invalid view-once media message.", "other", "View-once message", PHONE),
    ("Downloading attachments from backup is not yet supported", "file", "", PHONE),
    ("Failed to encode vCard", "other", "Contact", PHONE),
    ("Failed to upload vCard", "other", "Contact", PHONE),
    ("Payments are not yet supported", "other", "Payment", PHONE),
    ("Gift badges are not yet supported", "other", "Gift badge", PHONE),
    ("The bridge does not support this message type yet.", "other", "Message", PHONE),
    // Telegram
    ("This message is not supported on your version of Mautrix-Telegram.", "other", "Message", PHONE),
    ("Unsupported photo message. Check Telegram app.", "image", "", PHONE),
    ("Unsupported document message. Check Telegram app.", "file", "", PHONE),
    ("Unsupported location message. Check Telegram app.", "other", "Location", PHONE),
    ("Unsupported media message. Check Telegram app.", "other", "Message", PHONE),
    ("Failed to transfer media. Check Telegram app.", "file", "", PHONE),
    // Messenger and Instagram
    ("Unsupported message (contact)", "other", "Contact", PHONE),
    ("Unsupported message (contacts array)", "other", "Contacts", PHONE),
    ("Unsupported message", "other", "Message", PHONE),
    ("Unsupported encrypted Instagram message", "other", "Message", PHONE),
    ("Live location sharing started", "other", "Live location", PHONE),
    ("Decrypting message failed, waiting for sender to re-send...", "other", "Message that hasn't arrived yet", PHONE),
    ("Failed to transfer attachment", "file", "", PHONE),
    ("Too large attachment", "file", "", PHONE),
    ("Failed to transfer media", "file", "", PHONE),
    ("Failed to decode media message", "other", "Message", PHONE),
    // Slack
    ("Failed to bridge image", "image", "", PHONE),
    ("Failed to fetch Slack Connect file", "file", "", PHONE),
    ("Unsupported external file", "file", "", PHONE),
    ("Failed to download file from Slack", "file", "", PHONE),
    ("Failed to transfer file", "file", "", PHONE),
    ("Failed to convert Slack message blocks", "other", "Message", PHONE),
];

fn other(name: &str, why: &'static str) -> Meant {
    Meant { kind: Some("other"), body: name.trim().into(), missing: Some(why), ..Default::default() }
}

const FILES: [(&str, &str, Option<&str>); 8] = [
    ("photo", "image", None),
    ("video attachment", "video", None),
    ("video message", "video", None),
    ("voice message", "audio", Some("Voice message.ogg")),
    ("audio attachment", "audio", None),
    ("sticker sound", "audio", None),
    ("file attachment", "file", None),
    ("sticker", "sticker", None),
];

fn is_file(ty: &str) -> bool {
    FILES.iter().any(|(name, ..)| *name == ty)
}

/// WhatsApp's bridge's words for a file, as a kind of ours and a name.
fn file_kind(ty: &str) -> (&'static str, Option<&'static str>) {
    FILES.iter().find(|(name, ..)| *name == ty).map_or(("file", None), |(_, kind, name)| (kind, *name))
}

fn sounds(name: &str) -> bool {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    ["m4a", "aac", "mp3", "ogg", "opus", "oga", "wav", "flac", "amr"].contains(&ending.as_str())
}

/// The line that says a message was passed on, with its end, and the rest.
pub(crate) fn split_header(body: &str) -> (&str, &str) {
    let line = body.lines().next().unwrap_or("");
    if line != FORWARDED && !line.starts_with("↷ Forwarded from ") {
        return ("", body);
    }
    body.split_at(body.len().min(line.len() + 1))
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    text.strip_prefix(start)?.strip_suffix(end)
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

// ---- WhatsApp's own message, when the bridge passes it on unread ----

/// One field of a protobuf message: its number and what it holds.
enum Holds<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

fn number(raw: &mut &[u8]) -> Option<u64> {
    let mut out = 0u64;
    for step in 0..10 {
        let (byte, rest) = raw.split_first()?;
        *raw = rest;
        out |= u64::from(byte & 0x7f).checked_shl(step * 7)?;
        if byte & 0x80 == 0 {
            return Some(out);
        }
    }
    None
}

/// The fields of a protobuf message. None: it isn't one, or it is cut off.
fn fields(mut raw: &[u8]) -> Option<Vec<(u64, Holds<'_>)>> {
    let mut out = vec![];
    while !raw.is_empty() {
        let tag = number(&mut raw)?;
        let long = match tag & 7 {
            0 => {
                out.push((tag >> 3, Holds::Number(number(&mut raw)?)));
                continue;
            }
            1 => 8,
            2 => usize::try_from(number(&mut raw)?).ok()?,
            5 => 4,
            _ => return None,
        };
        if long > raw.len() {
            return None;
        }
        let (value, rest) = raw.split_at(long);
        out.push((tag >> 3, Holds::Bytes(value)));
        raw = rest;
    }
    Some(out)
}

fn bytes(raw: &[u8], field: u64) -> Option<&[u8]> {
    fields(raw)?.into_iter().find_map(|(n, held)| match held {
        Holds::Bytes(b) if n == field => Some(b),
        _ => None,
    })
}

fn words(raw: &[u8], field: u64) -> String {
    bytes(raw, field).map(|b| String::from_utf8_lossy(b).trim().to_string()).unwrap_or_default()
}

/// What only wraps another message (`FutureProofMessage` in WhatsApp's own
/// description), and a comment, whose field 1 is one too.
const WRAPS: [u64; 27] = [
    31, 37, 40, 53, 55, 58, 59, 62, 67, 74, 77, 90, 91, 93, 95, 96, 100, 101, 103, 104, 106, 116, 118, 126, 131, 132, 134,
];

/// Messages without words of their own that anyone could use here.
const THINGS: [(u64, &str); 27] = [
    (10, "Call"),
    (13, "Contacts"),
    (30, "Product"),
    (38, "Order"),
    (41, "Invoice"),
    (54, "Request for your phone number"),
    (61, "Planned call"),
    (65, "Planned call"),
    (69, "Call"),
    (70, "Older messages for someone new"),
    (72, "Call"),
    (78, "Invitation to a channel"),
    (85, "Picture for an event"),
    (86, "Sticker pack"),
    (88, "Result of a poll"),
    (98, "Status"),
    (105, "Answer to a status"),
    (107, "Answer"),
    (109, "Status"),
    (110, "Answer to a status"),
    (113, "Invitation to a channel"),
    (115, "Result of a poll"),
    (124, "Reminder of a payment"),
    (125, "Shared bill"),
    (128, "Shared bill"),
    (129, "Music"),
    (136, "Request for where you are"),
];

/// Second versions of a film or picture that WhatsApp sends along: other
/// formats, better ones, the seconds around a Live Photo. How they are tied to
/// the first one, their kind, the kind of the first one, `events.missing`.
/// The bridge exchanges 5 and 10 for the first one itself.
const COPIES: [(u64, &str, &str, &str); 10] = [
    (5, "video", "video", "copy 5"),
    (19, "video", "video", "copy 19"),
    (21, "video", "video", "copy 21"),
    (22, "video", "video", "copy 22"),
    (23, "video", "video", "copy 23"),
    (25, "video", "video", "copy 25"),
    (10, "image", "image", "copy 10"),
    (24, "image", "image", "copy 24"),
    (26, "image", "image", "copy 26"),
    (12, "video", "image", "copy 12"),
];

/// The kind of the message that this one, by its `events.missing`, is a copy
/// of. Whoever has that one, by the same sender, needn't see this one.
pub fn copy_of(missing: &str) -> Option<&'static str> {
    COPIES.iter().find(|(.., mark)| *mark == missing).map(|(_, _, first, _)| *first)
}

fn whatsapp(raw: &[u8], deep: u8) -> Option<Meant> {
    if deep > 4 {
        return None;
    }
    // Keys, and what is about the message instead of in it.
    let (n, held) = fields(raw)?.into_iter().find(|(n, _)| ![2, 15, 35].contains(n))?;
    let Holds::Bytes(held) = held else { return None };
    let file = |kind, body: String| Meant { kind: Some(kind), body, missing: Some(PHONE), ..Default::default() };
    Some(match n {
        1 => Meant { kind: Some("text"), body: String::from_utf8_lossy(held).trim().into(), ..Default::default() },
        6 => Meant { kind: Some("text"), body: words(held, 1), ..Default::default() },
        3 | 135 => file("image", words(held, 3)),
        9 | 66 | 140 => file("video", words(held, 7)),
        8 => file("audio", String::new()),
        26 => file("sticker", String::new()),
        7 => {
            let name = Some(words(held, 8)).filter(|n| !n.is_empty()).unwrap_or(words(held, 3));
            Meant { file_name: (!name.is_empty()).then(|| kinds::file_name(&name)), ..file("file", words(held, 20)) }
        }
        4 => other(&["Contact", &words(held, 1)].join("\n"), PHONE),
        5 => other(&["Location", &words(held, 3)].join("\n"), PHONE),
        18 => other("Live location", PHONE),
        75 => other(&["Event", &words(held, 3)].join("\n"), PHONE),
        49 | 60 | 64 | 111 | 119 => {
            let answers = fields(held)?.into_iter().filter_map(|(n, held)| match held {
                Holds::Bytes(b) if n == 3 => Some(words(b, 1)),
                _ => None,
            });
            let answers: String = answers.enumerate().map(|(i, a)| format!("\n{}. {a}", i + 1)).collect();
            Meant { kind: Some("text"), body: format!("Poll: {}{answers}\n\nYou can vote in WhatsApp.", words(held, 2)), ..Default::default() }
        }
        91 => {
            let child = bytes(held, 1)?;
            let mut found = whatsapp(child, deep + 1).unwrap_or_else(|| other("Message", PHONE));
            let tie = [child, raw].into_iter().find_map(|m| bytes(bytes(m, 35)?, 10));
            let kind = tie.and_then(fields).and_then(|tie| {
                tie.into_iter().find_map(|(n, held)| match held {
                    Holds::Number(kind) if n == 1 => Some(kind),
                    _ => None,
                })
            });
            if let Some((.., mark)) = COPIES.iter().find(|(tie, own, ..)| Some(*tie) == kind && Some(*own) == found.kind) {
                found.missing = Some(mark);
            }
            found
        }
        n if WRAPS.contains(&n) => whatsapp(bytes(held, 1)?, deep + 1)?,
        n => other(THINGS.iter().find(|(thing, _)| *thing == n)?.1, PHONE),
    })
}

fn unbase64(text: &str) -> Option<Vec<u8>> {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for sign in text.trim_end_matches('=').bytes() {
        held = held << 6 | SIGNS.iter().position(|s| *s == sign)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

// ---- Places ----

/// Where a message says someone or something is.
#[derive(Debug, Default, PartialEq)]
pub struct Place {
    pub name: Option<String>,
    pub address: Option<String>,
    /// What was written with it.
    pub words: Option<String>,
    /// Latitude and longitude, as they were sent.
    pub at: Option<(f64, f64)>,
    /// Someone's own place that went on moving; here is where it began.
    pub live: bool,
}

/// Telegram's bridge quotes what was forwarded, also a place, and writes above it who it was
/// from. Above an answer to another chat it writes whom that is for. Neither is its name.
fn as_it_was(body: &str) -> String {
    let below = |body: &str| body.split_once('\n').map(|(_, rest)| rest.trim_start_matches('\n').to_string()).unwrap_or_default();
    let body = if body.starts_with("In reply to ") { below(body) } else { body.to_string() };
    if !body.starts_with("Forwarded message from ") {
        return body;
    }
    below(&body).lines().map(|l| l.strip_prefix('>').map_or(l, |l| l.strip_prefix(' ').unwrap_or(l))).collect::<Vec<_>>().join("\n")
}

/// Reads a message of the kind "location", as the bridges write them:
/// "Location: name", the address, a link to a map.
pub fn place(body: &str) -> Place {
    let body = as_it_was(split_header(body).1);
    let body = body.trim_end().trim_end_matches("Live updates are only visible in the WhatsApp app.");
    let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("");
    let live = first.starts_with("Live location") || first.starts_with("Live Location");
    let (what, name) = first.split_once(": ").unwrap_or(("", first));
    // Telegram names a place where the others say "Location".
    let venue = !live && !what.is_empty() && what != "Location";
    let mut out = Place { live, ..Default::default() };
    let mut seen_link = false;
    let (mut above, mut below) = (vec![], vec![]);
    for line in lines {
        if line.starts_with("https://") && !seen_link {
            seen_link = true;
            out.at = coordinates(line);
        } else if seen_link {
            below.push(line);
        } else {
            above.push(line);
        }
    }
    let real = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty() && !only_coordinates(s));
    if venue {
        out.name = real(what);
        out.address = real(name.rsplit_once(" (").map_or(name, |(address, _)| address));
    } else {
        out.name = real(name);
        out.address = real(&above.join(", "));
    }
    out.words = real(&below.join("\n"));
    out
}

/// "48.137000, 11.575000", also with ° and the four winds.
fn only_coordinates(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_digit() || " .,-+°′″'\"NSEWO".contains(c))
}

fn coordinates(link: &str) -> Option<(f64, f64)> {
    let start = ["?q=", "&q=", "?ll=", "&ll=", "/@"].iter().find_map(|sign| link.find(sign).map(|at| at + sign.len()))?;
    let mut numbers = link[start..].split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'));
    let (lat, long): (f64, f64) = (numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?);
    (lat.abs() <= 90.0 && long.abs() <= 180.0).then_some((lat, long))
}

// ---- Contacts ----

/// Whether a file is someone's card for the address book.
pub fn is_card(mimetype: &str) -> bool {
    let mime = mimetype.split(';').next().unwrap_or("").trim().to_lowercase();
    ["text/vcard", "text/x-vcard", "text/vcf", "text/directory"].contains(&mime.as_str())
}

/// Someone whose card was sent.
#[derive(Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    pub numbers: Vec<String>,
    pub mails: Vec<String>,
}

/// The people in a vCard, with what one needs to reach them. Their pictures,
/// notes and all else stay in the file.
pub fn cards(file: &str) -> Vec<Card> {
    // A line that begins with a space goes on with the one before.
    let file = file.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut out: Vec<Card> = vec![];
    let (mut card, mut fallback) = (Card::default(), String::new());
    for line in file.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let mut key = key.split(';');
        // "item1.TEL": a group in front of it.
        let field = key.next().unwrap_or("").rsplit('.').next().unwrap_or("").to_uppercase();
        if !["BEGIN", "FN", "N", "ORG", "TEL", "EMAIL", "END"].contains(&field.as_str()) {
            continue;
        }
        let quoted = key.any(|k| k.to_uppercase().contains("QUOTED-PRINTABLE"));
        // No name and no number is longer.
        let value = value.char_indices().nth(2000).map_or(value, |(end, _)| &value[..end]);
        let value = if quoted { unquoted(value) } else { value.to_string() };
        let clean = |v: &str| plain(v);
        match field.as_str() {
            "BEGIN" => (card, fallback) = Default::default(),
            "FN" => card.name = clean(&value),
            "N" => {
                // Family name; given name; …
                let parts: Vec<String> = split_unescaped(&value).iter().map(|p| clean(p)).collect();
                let of = |i: usize| parts.get(i).map(String::as_str).unwrap_or("");
                fallback = [of(1), of(0)].join(" ").trim().to_string();
            }
            "ORG" if fallback.is_empty() => fallback = clean(&value.replace(';', " ")),
            "TEL" => push(&mut card.numbers, clean(value.trim_start_matches("tel:"))),
            "EMAIL" => push(&mut card.mails, clean(&value)),
            "END" => {
                if card.name.is_empty() {
                    card.name = std::mem::take(&mut fallback);
                }
                if card != Card::default() {
                    out.push(std::mem::take(&mut card));
                }
            }
            _ => {}
        }
    }
    out
}

/// People from a card as the text of the message: found by search and read by
/// agents. A line for the name, one for each number and address, and an empty
/// one before the next. Someone's whole address book is no message: after the
/// first people it only says how many more there are.
pub fn cards_as_text(cards: &[Card]) -> String {
    const PEOPLE: usize = 20;
    const LETTERS: usize = 4000;
    let one = |c: &Card| {
        let all = [std::slice::from_ref(&c.name), &c.numbers, &c.mails].concat();
        all.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
    };
    let (mut out, mut letters) = (vec![], 0);
    for card in cards.iter().take(PEOPLE).map(one) {
        letters += card.chars().count();
        if letters > LETTERS && !out.is_empty() {
            break;
        }
        // One person alone can have too much as well.
        out.push(card.chars().take(LETTERS).collect());
    }
    let more = cards.len() - out.len();
    if more > 0 {
        out.push(format!("and {more} more"));
    }
    out.join("\n\n")
}

fn push(list: &mut Vec<String>, value: String) {
    if !value.is_empty() && !list.contains(&value) && list.len() < 20 {
        list.push(value);
    }
}

fn split_unescaped(value: &str) -> Vec<String> {
    value.replace("\\;", "\u{1}").split(';').map(|p| p.replace('\u{1}', ";")).collect()
}

/// One line of someone else's text without its escapes and unseen signs.
fn plain(value: &str) -> String {
    let value = value.replace("\\n", " ").replace("\\N", " ").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\");
    let clean = kinds::in_a_line(&value);
    clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

/// "=C3=BC" is an ü: how cards before version 3 write what isn't ASCII.
fn unquoted(value: &str) -> String {
    let (raw, mut out, mut at) = (value.as_bytes(), vec![], 0);
    while at < raw.len() {
        let code = (raw[at] == b'=').then(|| value.get(at + 1..at + 3)).flatten().and_then(|c| u8::from_str_radix(c, 16).ok());
        out.push(code.unwrap_or(raw[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn notice(body: &str) -> Meant {
        meant(&json!({ "msgtype": "m.notice", "body": body })).unwrap_or_else(|| panic!("not understood: {body}"))
    }

    fn is(kind: &'static str, body: &str, missing: Option<&'static str>) -> Meant {
        Meant { kind: Some(kind), body: body.into(), missing, ..Default::default() }
    }

    // ---- made-up messages in WhatsApp's own form ----

    fn part(field: u64, value: &[u8]) -> Vec<u8> {
        let mut out = vec![];
        for mut n in [field << 3 | 2, value.len() as u64] {
            while n > 0x7f {
                out.push(n as u8 | 0x80);
                n >>= 7;
            }
            out.push(n as u8);
        }
        out.extend(value);
        out
    }

    fn base64(raw: &[u8]) -> String {
        const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        raw.chunks(3)
            .map(|c| {
                let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
                (0..4).map(|i| if i > c.len() { '=' } else { SIGNS[(n >> (18 - 6 * i) & 63) as usize] as char }).collect::<String>()
            })
            .collect()
    }

    fn unread(raw: &[u8]) -> Meant {
        meant(&json!({
            "msgtype": "m.notice",
            "body": "Unknown message type, please view it on the WhatsApp app",
            "fi.mau.whatsapp.unsupported_message_data": base64(raw),
        }))
        .unwrap()
    }

    #[test]
    fn an_old_file_is_what_it_was_with_its_words() {
        let old = "Media will be requested from your phone automatically soon.";
        for (ty, kind) in [("photo", "image"), ("video attachment", "video"), ("video message", "video"), ("audio attachment", "audio"), ("file attachment", "file"), ("sticker", "sticker")] {
            assert_eq!(notice(&format!("Old {ty}. {old}")), is(kind, "", Some(PHONE)));
            assert_eq!(notice(&format!("Failed to bridge {ty}, please view it on the WhatsApp app\n\nAt the lake")), is(kind, "At the lake", Some(PHONE)));
        }
        assert_eq!(notice(&format!("Old voice message. {old}")).file_name.as_deref(), Some("Voice message.ogg"));
        // The words may have empty lines, and another setting has other words after "Old photo".
        assert_eq!(notice("Old photo. React with ♻ to get it.\n\nOne\n\nTwo").body, "One\n\nTwo");
        assert_eq!(notice(&format!("↷ Forwarded message\nOld photo. {old}\n\nLook")).body, "↷ Forwarded message\nLook");
        assert_eq!(notice(&format!("↷ Forwarded message\nOld photo. {old}")).body, "↷ Forwarded message");
    }

    #[test]
    fn what_the_bridge_kept_of_a_file_says_more_than_its_line() {
        let kept = |name: &str, body: &str| {
            json!({
                "msgtype": "m.notice", "body": "Old file attachment. Media will be requested from your phone automatically soon.",
                "fi.mau.whatsapp.failed_media": {
                    "type_description": "file attachment",
                    "content": { "msgtype": "m.file", "filename": name, "body": body, "info": { "mimetype": "application/pdf", "size": 1000 } },
                },
            })
        };
        let found = meant(&kept("Plan.pdf", "For Friday")).unwrap();
        assert_eq!((found.kind, found.body.as_str(), found.missing), (Some("file"), "For Friday", Some(PHONE)));
        assert_eq!((found.file_name.as_deref(), found.mimetype.as_deref()), (Some("Plan.pdf"), Some("application/pdf")));
        assert_eq!(found.info.as_deref(), Some(r#"{"size":1000}"#));
        assert_eq!(meant(&kept("Plan.pdf", "Plan.pdf")).unwrap().body, "");
    }

    #[test]
    fn what_a_message_says_about_its_file_is_kept_if_it_can_be_true() {
        let said = |c: Value| info(&c).map(|i| serde_json::from_str::<Value>(&i).unwrap());
        let film = json!({ "info": { "size": 1000, "duration": 2500.0, "w": 720, "h": 1280, "mimetype": "video/mp4", "fi.mau.gif": true, "thumbnail_url": "mxc://x/1" } });
        assert_eq!(said(film), Some(json!({ "size": 1000, "duration": 2500, "w": 720, "h": 1280, "gif": true })));
        assert_eq!(said(json!({ "info": { "size": 9 }, "org.matrix.msc3245.voice": {} })), Some(json!({ "size": 9, "voice": true })));
        // Signal: to be looked at only once.
        assert_eq!(said(json!({ "info": { "size": 9 }, "com.beeper.view_limited": { "type": "count", "count": 1 } })), Some(json!({ "size": 9, "once": true })));
        assert_eq!(said(json!({ "info": { "size": -1, "w": 0, "h": "720", "duration": 1e300 } })), None);
        assert_eq!(said(json!({ "body": "Hello" })), None);
    }

    #[test]
    fn a_second_try_says_whether_the_phone_still_has_it() {
        let after = |why: &str| notice(&format!("Failed to bridge media after re-requesting it from your phone: {why}"));
        assert_eq!(after("media no longer available on phone").missing, Some(GONE));
        assert_eq!(after("phone sent error response: GENERAL_ERROR").missing, Some(PHONE));
        // What it is, the message itself still says.
        assert_eq!(after("phone sent error response: GENERAL_ERROR\n\nAt the lake"), Meant { kind: None, body: "At the lake".into(), missing: Some(PHONE), ..Default::default() });
    }

    #[test]
    fn a_file_signal_no_longer_has_is_told_by_its_name() {
        for (name, kind) in [("lake.jpg", "image"), ("lake.MP4", "video"), ("talk.m4a", "audio"), ("plan.pdf", "file"), ("signal-2026-01-01", "file")] {
            let found = notice(&format!("Attachment no longer available {name}"));
            assert_eq!((found.kind, found.file_name.as_deref(), found.missing), (Some(kind), Some(name), Some(PHONE)));
        }
        assert_eq!(notice("Attachment no longer available "), is("file", "", Some(PHONE)));
        assert_eq!(notice("Failed to handle attachment lake.mov: made-up: reason").kind, Some("video"));
        assert_eq!(notice("Failed to handle attachment : made-up reason"), is("file", "", Some(PHONE)));
        assert_eq!(notice("Failed to handle sticker: made-up reason"), is("sticker", "", Some(PHONE)));
    }

    #[test]
    fn what_no_bridge_shows_has_a_name() {
        for (line, name, why) in [
            ("You received a view once message. For added privacy, you can only open it on the WhatsApp app.", "View-once message", PHONE),
            ("You received a view once photo. For added privacy, you can only open it on the Telegram app.", "View-once message", PHONE),
            ("View-once media is no longer available.", "View-once message", GONE),
            ("You received a one-time passcode. For added security, you can only see it on your primary device for WhatsApp. [Learn more](https://example.org)", "One-time code", PHONE),
            ("Started sharing live location: On my way\n\nUse the WhatsApp app to see the location.", "Live location\nOn my way", PHONE),
            ("Unsupported message (contact)\n\nPlease open in the Messenger app", "Contact", PHONE),
            ("Unsupported message (*waE2E.Something)\n\nPlease open in the Messenger app", "Message", PHONE),
            ("Unrecognized reel attachment message. Use the Instagram app to view.", "Reel", PHONE),
            ("Giveaways are not yet supported. Open Telegram to view.", "Giveaways", PHONE),
            ("Unknown message type, please view it on the WhatsApp app", "Message", PHONE),
            ("This photo can only be viewed once. Use the Instagram app to view.", "View-once message", PHONE),
            ("Failed to decode media message", "Message", PHONE),
        ] {
            assert_eq!(notice(line), is("other", name, Some(why)), "{line}");
        }
        assert_eq!(notice("Unsupported photo message. Check Telegram app."), is("image", "", Some(PHONE)));
        let large = notice("Too large file film (1).mp4 (2100.00 MiB)");
        assert_eq!((large.kind, large.file_name.as_deref()), (Some("video"), Some("film (1).mp4")));
        for (line, kind) in [("Failed to bridge image", "image"), ("Too large file (2100 MB)", "file"), ("Failed to download file from Slack", "file"), ("Too large attachment", "file"), ("Failed to transfer media", "file")] {
            assert_eq!(notice(line), is(kind, "", Some(PHONE)), "{line}");
        }
        assert_eq!(notice("Failed to convert voice message: unsupported mime type").kind, Some("audio"));
    }

    #[test]
    fn other_notices_and_peoples_own_words_stay_as_they_are() {
        for line in ["Mia Berg pinned a message", "Old friends. New songs.", "Call ended", "Your safety number with Mia Berg has changed.", "Sent an album with 3 images:", ""] {
            assert_eq!(meant(&json!({ "msgtype": "m.notice", "body": line })), None, "{line}");
        }
        for line in ["Old photo. Media will be requested from your phone automatically soon.", "Unknown message type, please view it on the WhatsApp app", "Incoming call. Use the WhatsApp app to answer."] {
            assert_eq!(meant(&json!({ "msgtype": "m.text", "body": line })), None, "someone wrote it: {line}");
        }
    }

    #[test]
    fn a_call_and_a_poll_read_like_one() {
        let call = |body: &str| meant(&json!({ "msgtype": "m.text", "body": body, "com.beeper.action_message": { "type": "call", "call_type": "video" } }));
        assert_eq!(call("Incoming video call. Use the WhatsApp app to answer."), Some(is("other", "Incoming video call", None)));
        assert_eq!(call("Incoming call"), None);
        let poll = "When?\n\n1. Friday\n\n2. Saturday\n\n\n(This message is a poll. Please open WhatsApp to vote.)";
        let read = |body: &str| meant(&json!({ "msgtype": "m.text", "body": body, "org.matrix.msc3381.poll.start": { "answers": [] } })).unwrap();
        assert_eq!(read(poll), is("text", "Poll: When?\n1. Friday\n2. Saturday\n\nYou can vote in WhatsApp.", None));
        assert!(read(&poll.replace("WhatsApp", "Signal")).body.ends_with("You can vote in Signal."));
        assert!(read(&format!("{FORWARDED}\n{poll}")).body.starts_with("↷ Forwarded message\nPoll: When?\n1. Friday"));
        // Someone who only writes like a poll wrote just that.
        assert_eq!(meant(&json!({ "msgtype": "m.text", "body": poll })), None);
    }

    #[test]
    fn what_someone_wrote_below_a_line_is_never_lost() {
        let words = "We met at the lake.\n\nBring the red tent";
        for (line, kind, above) in [
            // WhatsApp
            ("Old photo. Media will be requested from your phone automatically soon.", "image", ""),
            ("Failed to bridge video attachment, please view it on the WhatsApp app", "video", ""),
            ("Unknown message type, please view it on the WhatsApp app", "other", "Message\n"),
            ("Started sharing live location: On my way", "other", "Live location\nOn my way\n"),
            // Signal
            ("Attachment no longer available lake.jpg", "image", ""),
            ("Attachment no longer available ", "file", ""),
            ("Failed to handle attachment lake.mov: made-up reason", "video", ""),
            ("Failed to handle sticker: made-up reason", "sticker", ""),
            ("Downloading attachments from backup is not yet supported", "file", ""),
            ("Payments are not yet supported", "other", "Payment\n"),
            ("Failed to upload vCard", "other", "Contact\n"),
            // Telegram
            ("Unsupported photo message. Check Telegram app.", "image", ""),
            ("Unsupported document message. Check Telegram app.", "file", ""),
            ("Failed to transfer media. Check Telegram app.", "file", ""),
            ("Too large file film.mp4 (2100.00 MiB)", "video", ""),
            ("Giveaways are not yet supported. Open Telegram to view.", "other", "Giveaways\n"),
            // Slack, Messenger, Instagram
            ("Too large file (2100 MB)", "file", ""),
            ("Failed to transfer attachment", "file", ""),
            ("Unrecognized reel attachment type", "other", "Reel\n"),
            ("Unsupported message (contact)\n\nPlease open in the Messenger app", "other", "Contact\n"),
        ] {
            let found = notice(&format!("{line}\n\n{words}"));
            assert_eq!((found.kind, found.body), (Some(kind), format!("{above}{words}")), "{line}");
            let on = notice(&format!("{FORWARDED}\n{line}\n\n{words}"));
            assert_eq!(on.body, format!("{FORWARDED}\n{above}{words}"), "{line}");
        }
        let live = "Started sharing live location: One\n\nTwo\n\nUse the WhatsApp app to see the location.";
        assert_eq!(notice(live).body, "Live location\nOne\nTwo");
        // Only the bridges' own second sentences go.
        assert_eq!(notice("Attachment no longer available lake.jpg\n\nPlease open in the evening").body, "Please open in the evening");
        assert_eq!(notice(&format!("Failed to bridge media after re-requesting it from your phone: GENERAL_ERROR\n\n{words}")).body, words);
    }

    #[test]
    fn words_that_were_mended_later_are_the_ones_that_count() {
        let kept = |line: &str, name: &str| {
            meant(&json!({ "msgtype": "m.notice", "body": line, "fi.mau.whatsapp.failed_media": {
                "type_description": "photo", "content": { "filename": name, "body": "At the lkae", "info": {} } } })).unwrap().body
        };
        assert_eq!(kept("Old photo. Soon.\n\nAt the lkae", "image.jpg"), "At the lkae");
        assert_eq!(kept("At the lake", "image.jpg"), "At the lake");
        assert_eq!(kept("Old friends\n\nand new ones", "image.jpg"), "Old friends\n\nand new ones");
        assert_eq!(kept("↷ Forwarded message\nAt the lake", "image.jpg"), "↷ Forwarded message\nAt the lake");
        assert_eq!(kept("Old photo. Soon.", "At the lkae"), "", "that is only its name");
    }

    #[test]
    fn a_place_that_was_passed_on_isnt_empty() {
        let found = meant(&json!({
            "msgtype": "m.location", "body": "", "geo_uri": "geo:48.1,11.5",
            "org.matrix.msc4553.forwarded": { "content": { "msgtype": "m.location", "body": "Location: Lake\n\nhttps://maps.google.com/?q=48.1,11.5" } },
        }));
        assert_eq!(place(&found.unwrap().body), Place { name: Some("Lake".into()), at: Some((48.1, 11.5)), ..Default::default() });
    }

    #[test]
    fn a_comment_can_be_read() {
        let to = part(2, &part(3, b"3EB0AA"));
        assert_eq!(unread(&part(77, &[part(1, &part(1, "Schön!".as_bytes())), to.clone()].concat())), is("text", "Schön!", None));
        // With a preview of a link, and after a field about the message.
        let long = part(6, &part(1, b"See https://example.org"));
        assert_eq!(unread(&[part(35, &part(3, b"key")), part(77, &[part(1, &long), to.clone()].concat())].concat()), is("text", "See https://example.org", None));
        assert_eq!(unread(&part(77, &[part(1, &part(3, &part(3, b"At the lake"))), to.clone()].concat())), is("image", "At the lake", Some(PHONE)));
        // One without words isn't an empty message.
        for empty in [part(1, b""), part(6, &part(2, b"")), part(77, &[part(1, &part(1, b" ")), to].concat())] {
            assert_eq!(unread(&empty), is("other", "Message", Some(PHONE)));
        }
    }

    #[test]
    fn a_film_in_another_format_is_a_copy() {
        let film = part(9, &part(7, b""));
        let tied = |kind: u8| part(35, &part(10, &[&[1 << 3, kind][..], &part(2, &part(3, b"3EB0AA"))].concat()));
        let child = |kind: u8, what: &[u8]| part(91, &part(1, &[what.to_vec(), tied(kind)].concat()));
        let copied = |raw: &[u8]| unread(raw).missing.and_then(copy_of);
        // HEVC beside H.264.
        assert_eq!(unread(&child(19, &film)), is("video", "", Some("copy 19")));
        assert_eq!(copied(&child(19, &film)), Some("video"));
        // The tie stands outside.
        assert_eq!(copied(&[part(91, &part(1, &film)), tied(19)].concat()), Some("video"));
        // The seconds around a Live Photo belong to the picture.
        assert_eq!(copied(&child(12, &film)), Some("image"));
        // One of an album, and a tie nobody knows yet: a video that isn't here.
        for tie in [1, 99] {
            assert_eq!(unread(&child(tie, &film)), is("video", "", Some(PHONE)));
        }
        assert_eq!(copy_of(GONE), None);
        assert_eq!(unread(&child(19, &part(1, b"Hello"))), is("text", "Hello", None));
    }

    #[test]
    fn whatsapps_other_kinds_have_a_name() {
        assert_eq!(unread(&part(30, &part(5, b"x"))), is("other", "Product", Some(PHONE)));
        assert_eq!(unread(&part(4, &part(1, b"Mia Berg"))), is("other", "Contact\nMia Berg", Some(PHONE)));
        assert_eq!(unread(&part(53, &part(1, &part(7, &[part(8, b"Plan.pdf"), part(20, b"For Friday")].concat())))), Meant { file_name: Some("Plan.pdf".into()), ..is("file", "For Friday", Some(PHONE)) });
        let poll = [part(2, b"When?"), part(3, &part(1, b"Friday")), part(3, &part(1, b"Saturday"))].concat();
        assert_eq!(unread(&part(93, &part(1, &part(49, &poll)))).body, "Poll: When?\n1. Friday\n2. Saturday\n\nYou can vote in WhatsApp.");
        // Newer than this program, empty, or no message at all.
        for raw in [part(900, b"x"), part(35, &part(3, b"key")), vec![], vec![0xff; 40], part(1, b"Hello")[..4].to_vec()] {
            assert_eq!(unread(&raw), is("other", "Message", Some(PHONE)));
        }
        // Wrapped again and again: it ends.
        let deep = (0..200).fold(part(1, b"Hello"), |inner, _| part(40, &part(1, &inner)));
        assert_eq!(unread(&deep), is("other", "Message", Some(PHONE)));
    }

    #[test]
    fn places_have_a_name_an_address_and_a_map() {
        let named = place("Location: Lake Café\n1 Shore Road\n2 Island\nhttps://maps.google.com/?q=48.137000,11.575000");
        assert_eq!(named, Place { name: Some("Lake Café".into()), address: Some("1 Shore Road, 2 Island".into()), at: Some((48.137, 11.575)), ..Default::default() });
        let bare = place("Location: 48.137000° N, 11.575000° E\n\nhttps://maps.google.com/?q=48.137000,-11.575000");
        assert_eq!(bare, Place { at: Some((48.137, -11.575)), ..Default::default() });
        let live = place("Live location: 48.1° N, 11.5° E\nhttps://maps.google.com/?q=48.1,11.5\nOn my way\n\nLive updates are only visible in the WhatsApp app.");
        assert_eq!(live, Place { words: Some("On my way".into()), at: Some((48.1, 11.5)), live: true, ..Default::default() });
        let telegram = place("Lake Café: 1 Shore Road (48.137000, 11.575000)\nhttps://maps.google.com/?q=48.137000,11.575000");
        assert_eq!((telegram.name.as_deref(), telegram.address.as_deref()), (Some("Lake Café"), Some("1 Shore Road")));
        // A link that is no map has no place in it, and nowhere on earth is at 200.
        for above in ["Forwarded message from Nadia Vogt\n\n", "In reply to Omar Lindt\n\nForwarded message from Nadia Vogt\n\n"] {
            let quoted = |body: &str| place(&format!("{above}> {}", body.replace('\n', "\n> ")));
            assert_eq!(quoted("Lake Café: 1 Shore Road (48.137000, 11.575000)\nhttps://maps.google.com/?q=48.137000,11.575000"), telegram);
            assert!(quoted("Live Location (see your Telegram client for live updates): 48.137000, 11.575000\nhttps://maps.google.com/?q=48.137000,11.575000").live);
        }
        assert_eq!(place("Location: Lake\nhttps://example.org/lake").at, None);
        assert_eq!(place("Location: Lake\nhttps://maps.google.com/?q=200,11").at, None);
        assert_eq!(place(""), Place::default());
    }

    #[test]
    fn a_contact_has_a_name_and_numbers() {
        let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Berg;Mia;;;\r\nFN:Mia Berg\r\nitem1.TEL;waid=12025550100:+1 202-555-0100\r\nitem1.X-ABLabel:Mobile\r\nTEL;type=WORK:+1 202-555-0101\r\nEMAIL:mia@example.org\r\nPHOTO;BASE64:AAAA\r\n BBBB\r\nEND:VCARD";
        let found = cards(card);
        assert_eq!(found, [Card { name: "Mia Berg".into(), numbers: vec!["+1 202-555-0100".into(), "+1 202-555-0101".into()], mails: vec!["mia@example.org".into()] }]);
        assert_eq!(cards_as_text(&found), "Mia Berg\n+1 202-555-0100\n+1 202-555-0101\nmia@example.org");
        // Two in one file, one without a full name, one from an old phone.
        let two = "BEGIN:VCARD\nN:Berg;Mia\nTEL:1\nEND:VCARD\nBEGIN:VCARD\nFN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:J=C3=BCrgen\nTEL:tel:+49-1\nEND:VCARD";
        assert_eq!(cards_as_text(&cards(two)), "Mia Berg\n1\n\nJürgen\n+49-1");
        assert!(cards("no card").is_empty() && cards("BEGIN:VCARD\nEND:VCARD").is_empty());
        // Nothing that turns the text around or breaks its line.
        assert_eq!(cards("BEGIN:VCARD\nFN:Mia\u{202e}\\nBerg\\, Dr.\nEND:VCARD")[0].name, "Mia Berg, Dr.");
        // A whole address book, and one person with far too much.
        let many = "BEGIN:VCARD\nFN:Mia Berg\nTEL:+1 202-555-0100\nEND:VCARD\n".repeat(90);
        let text = cards_as_text(&cards(&many));
        assert_eq!((text.matches("Mia Berg").count(), text.lines().last()), (20, Some("and 70 more")));
        let long: String = (0..30).map(|i| format!("TEL:{i}{}\n", "9".repeat(3000))).collect();
        let much = format!("BEGIN:VCARD\nFN:Mia\n{long}END:VCARD\n");
        let text = cards_as_text(&cards(&much.repeat(3)));
        assert!(text.starts_with("Mia\n09") && text.ends_with("and 2 more") && text.chars().count() < 4100);
        assert!(is_card("text/vcard") && is_card("text/vcf; charset=utf-8") && !is_card("text/plain"));
    }

    mod anything {
        use super::super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn is_read_without_a_crash(raw in proptest::collection::vec(any::<u8>(), 0..300), text in ".{0,200}") {
                let _ = whatsapp(&raw, 0);
                let _ = (unbase64(&text), place(&text), cards(&text), from_line(&text), unquoted(&text));
            }
        }
    }
}
