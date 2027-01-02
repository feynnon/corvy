//! The few Matrix client-server calls the indexer needs, as the owner.

use crate::viewing::Heard;
use anyhow::{anyhow, Result};
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

pub struct Client {
    hs: String,
    token: String,
    agent: ureq::Agent,
}

/// Percent-encodes a path segment (room ids hold `!` and `:`).
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The server is on this Mac: if it takes nothing for so long, it hangs.
const TAKES: Duration = Duration::from_secs(30);

impl Client {
    pub fn new(homeserver: &str, token: &str) -> Client {
        Client::patient(homeserver, token, TAKES)
    }

    /// `takes`: how long the server may take nothing of what is sent.
    fn patient(homeserver: &str, token: &str, takes: Duration) -> Client {
        Client {
            hs: homeserver.trim_end_matches('/').to_string(),
            token: token.to_string(),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout_read(Duration::from_secs(90))
                .timeout_write(takes)
                .build(),
        }
    }

    fn call(&self, req: ureq::Request, body: Option<Value>) -> Result<Value> {
        let req = req.set("Authorization", &format!("Bearer {}", self.token));
        let res = match body {
            Some(b) => req.send_json(b),
            None => req.call(),
        };
        match res {
            Ok(r) => Ok(r.into_json().map_err(|e| NoAnswer(e.to_string()))?),
            Err(ureq::Error::Status(code, r)) => {
                let text = r.into_string().unwrap_or_default();
                Err(Refused(code, text.chars().take(300).collect()).into())
            }
            Err(e) => Err(unreachable(e)),
        }
    }

    pub fn sync(&self, since: Option<&str>, timeout_ms: u64, filter: &str) -> Result<Value> {
        let mut req = self
            .agent
            .get(&format!("{}/_matrix/client/v3/sync", self.hs))
            .query("timeout", &timeout_ms.to_string())
            .query("filter", filter);
        if let Some(s) = since {
            req = req.query("since", s);
        }
        self.call(req, None)
    }

    /// One page of a room's history, newest first, starting at `from`.
    pub fn messages(&self, room: &str, from: &str, limit: u32) -> Result<Value> {
        self.page(room, "b", from, limit)
    }

    /// Whether anything has happened in a room since a sync that ended at `since`.
    pub fn has_more(&self, room: &str, since: &str) -> Result<bool> {
        Ok(self.page(room, "f", since, 1)?["chunk"].as_array().is_some_and(|more| !more.is_empty()))
    }

    fn page(&self, room: &str, way: &str, from: &str, limit: u32) -> Result<Value> {
        let req = self
            .agent
            .get(&format!("{}/_matrix/client/v3/rooms/{}/messages", self.hs, encode(room)))
            .query("dir", way)
            .query("from", from)
            .query("limit", &limit.to_string());
        self.call(req, None)
    }

    /// One message as the server has it.
    pub fn event(&self, room: &str, id: &str) -> Result<Value> {
        let req = self.agent.get(&format!("{}/_matrix/client/v3/rooms/{}/event/{}", self.hs, encode(room), encode(id)));
        self.call(req, None)
    }

    /// Who is in a room: `{"joined": {user: {display_name, avatar_url}}}`.
    pub fn joined_members(&self, room: &str) -> Result<Value> {
        let req = self
            .agent
            .get(&format!("{}/_matrix/client/v3/rooms/{}/joined_members", self.hs, encode(room)));
        self.call(req, None)
    }

    /// The room's whole current state, a list of events.
    pub fn state(&self, room: &str) -> Result<Value> {
        let req = self.agent.get(&format!("{}/_matrix/client/v3/rooms/{}/state", self.hs, encode(room)));
        self.call(req, None)
    }

    /// The owner's rules for notifications; muted chats are in there.
    pub fn push_rules(&self) -> Result<Value> {
        self.call(self.agent.get(&format!("{}/_matrix/client/v3/pushrules/", self.hs)), None)
    }

    /// Accepts an invite. The bridges invite the owner to each new chat.
    pub fn join(&self, room: &str) -> Result<Value> {
        let req = self
            .agent
            .post(&format!("{}/_matrix/client/v3/join/{}", self.hs, encode(room)));
        self.call(req, Some(serde_json::json!({})))
    }
}

/// Nobody was there to be asked, so nothing was done. Worded as the window shows
/// it: a moment later it may work.
#[derive(Debug)]
pub struct Away(pub String);

impl std::fmt::Display for Away {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}. Try again in a moment", self.0)
    }
}

impl std::error::Error for Away {}

/// Like `Away`, for something that nothing else should wait for.
#[derive(Debug)]
pub struct NotNow(pub String);

impl std::fmt::Display for NotNow {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for NotNow {}

/// The user is logged out of the network, so nothing goes there.
#[derive(Debug)]
pub struct LoggedOut(pub String);

impl std::fmt::Display for LoggedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for LoggedOut {}

/// The server is there, but doesn't do what was asked.
#[derive(Debug)]
pub struct Refused(pub u16, pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Matrix server answered {}: {}", self.0, self.1)
    }
}

impl std::error::Error for Refused {}

/// The code with which the server refused to give what was asked for; None if
/// it can't be reached or broke off.
pub(crate) fn refusal(e: &anyhow::Error) -> Option<u16> {
    match e.downcast_ref::<NoFile>() {
        Some(NoFile::Refused(code)) => Some(*code),
        Some(NoFile::TooLarge(_)) => Some(413),
        None => e.downcast_ref::<Refused>().map(|r| r.0),
    }
}

/// The server had been asked when the connection broke off: maybe it did what
/// it was asked to, maybe not. The same transaction again settles it.
#[derive(Debug)]
pub struct NoAnswer(pub String);

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the Matrix server gave no answer: {}", self.0)
    }
}

impl std::error::Error for NoAnswer {}

fn unreachable(e: ureq::Error) -> anyhow::Error {
    use ureq::ErrorKind::{ConnectionFailed, Dns, InvalidUrl, ProxyConnect, UnknownScheme};
    match e.kind() {
        // While it starts again, after an update for example.
        ConnectionFailed => Away("Corvy’s server isn’t running right now".into()).into(),
        Dns | InvalidUrl | ProxyConnect | UnknownScheme => anyhow!("Matrix server not reachable: {e}"),
        _ => NoAnswer(e.kind().to_string()).into(),
    }
}

/// Whether the same may work a moment later, because nobody was there or had the
/// time to answer. Everything else is a no, and stays one.
pub fn passes(e: &anyhow::Error) -> bool {
    e.is::<Away>() || e.is::<NoAnswer>() || e.downcast_ref::<Refused>().is_some_and(|r| matches!(r.0, 429 | 502 | 503 | 504))
}

/// Whether that was the server's last word. A token may be another one later, and a trouble
/// of its own may be over.
pub(crate) fn is_final(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Refused>().is_some_and(|r| r.0 < 500 && r.0 != 401) && !passes(e)
}

/// Whether the server may have done it all the same: it gave no answer, or one
/// about a trouble of its own, which may have come after it was done.
pub fn maybe_done(e: &anyhow::Error) -> bool {
    e.is::<NoAnswer>() || e.downcast_ref::<Refused>().is_some_and(|r| r.0 >= 500)
}

/// How many tenths of a second to wait before each time it is asked again: together about as
/// long as the server needs to start anew, after an update for example.
const AGAIN: [u32; 4] = [3, 10, 20, 40];
const TENTH: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 100 });

/// Has the server do something under one transaction. If it gave no answer, the same again
/// settles whether it was done. What is still open after that is `NoAnswer`; any other error
/// means that it wasn't done.
pub(crate) fn settled<T>(ask: impl Fn() -> Result<T>) -> Result<T> {
    let (start, mut open) = (std::time::Instant::now(), false);
    let mut pauses = AGAIN.into_iter();
    loop {
        let e = match ask() {
            Err(e) if maybe_done(&e) || (open && passes(&e)) => e,
            done => return done,
        };
        open = true;
        // One that hangs has had its time already.
        match pauses.next().filter(|_| start.elapsed() < TAKES) {
            Some(pause) => std::thread::sleep(pause * TENTH),
            None => return Err(if e.is::<NoAnswer>() { e } else { NoAnswer(format!("{e:#}")).into() }),
        }
    }
}

/// Why something didn't go out, as a sentence for the window.
pub fn reason(e: &anyhow::Error) -> String {
    let why = if let Some(Away(why)) = e.downcast_ref() {
        why.clone()
    } else if e.is::<NoAnswer>() {
        "Corvy’s server gave no answer".into()
    } else if let Some(Refused(code, said)) = e.downcast_ref() {
        let said: Value = serde_json::from_str(said).unwrap_or_default();
        let did = if *code >= 500 { "had a problem" } else { "refused it" };
        format!("Corvy’s server {did} ({})", said["error"].as_str().map_or(code.to_string(), str::to_string))
    } else {
        format!("{e:#}")
    };
    let why = why.trim_end_matches('.');
    if why.starts_with("macOS") {
        return format!("{why}."); // its name is small at the beginning of a sentence too
    }
    let mut letters = why.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{}.", letters.as_str())
}

impl Client {
    /// Sends a text as the owner, as HTML too (bold, lists).
    pub fn send_html(&self, room: &str, text: &str, html: Option<&str>, txn: &str) -> Result<Value> {
        self.send(room, text_message(text, html, None), txn)
    }

    fn send(&self, room: &str, content: Value, txn: &str) -> Result<Value> {
        self.put(room, "send/m.room.message", content, txn)
    }

    /// Sends a message with this content as the owner (the app only, outbox.rs;
    /// the MCP server never sends). The bridge forwards it to the network. With a
    /// transaction the server already knows it sends nothing and answers with
    /// what it said then; it knows it for good, also after a restart or a crash
    /// of its own (docs/research/2026-12-30-instant-send.md). Returns the
    /// message's id.
    pub fn send_message(&self, room: &str, content: &Value, txn: &str) -> Result<String> {
        event_id(self.send(room, content.clone(), txn)?)
    }

    /// Puts a file onto the local server and returns its address (`mxc://…`).
    pub fn upload(&self, file: impl Read, size: u64, mime: &str) -> Result<String> {
        let answer = self
            .agent
            .post(&format!("{}/_matrix/media/v3/upload", self.hs))
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Content-Type", mime)
            .set("Content-Length", &size.to_string())
            .send(file.take(size));
        let answer: Value = match answer {
            Ok(r) => r.into_json().map_err(|e| NoAnswer(e.to_string()))?,
            Err(ureq::Error::Status(413, _)) => return Err(anyhow!("it is too large for the Matrix server")),
            Err(ureq::Error::Status(code, r)) => {
                return Err(Refused(code, r.into_string().unwrap_or_default().chars().take(300).collect()).into());
            }
            Err(e) => return Err(unreachable(e)),
        };
        answer["content_uri"].as_str().map(String::from).ok_or_else(|| anyhow!("the server gave no address for the file"))
    }

    /// The largest file the local server takes; None if it names no limit.
    pub fn upload_limit(&self) -> Result<Option<u64>> {
        let config = self.call(self.agent.get(&format!("{}/_matrix/client/v1/media/config", self.hs)), None)?;
        Ok(config["m.upload.size"].as_u64())
    }

    /// Reacts to a message as the owner (react.rs). Returns the reaction's id.
    pub fn react(&self, room: &str, message: &str, emoji: &str, txn: &str) -> Result<String> {
        let relates = serde_json::json!({ "rel_type": "m.annotation", "event_id": message, "key": emoji });
        event_id(self.put(room, "send/m.reaction", serde_json::json!({ "m.relates_to": relates }), txn)?)
    }

    /// Votes as the owner (polls.rs). Returns the vote's id.
    pub fn vote(&self, room: &str, poll: &str, answers: &[String], txn: &str) -> Result<String> {
        event_id(self.put(room, &format!("send/{}", crate::polls::VOTE), crate::polls::content(poll, answers), txn)?)
    }

    /// The events that refer to a message, as votes do to their poll: newest first, and
    /// where the next ones are.
    pub(crate) fn referring(&self, room: &str, message: &str, from: Option<&str>) -> Result<(Vec<Value>, Option<String>)> {
        let path = format!("{}/_matrix/client/v1/rooms/{}/relations/{}/m.reference", self.hs, encode(room), encode(message));
        let mut req = self.agent.get(&path).query("limit", "100");
        if let Some(from) = from {
            req = req.query("from", from);
        }
        let mut page = self.call(req, None)?;
        let next = page["next_batch"].as_str().map(String::from);
        Ok((page["chunk"].as_array_mut().map(std::mem::take).unwrap_or_default(), next))
    }

    /// Takes one of the owner's events back. Returns the id of the event that did.
    pub fn redact(&self, room: &str, event: &str, txn: &str) -> Result<String> {
        event_id(self.put(room, &format!("redact/{}", encode(event)), serde_json::json!({}), txn)?)
    }

    fn put(&self, room: &str, what: &str, content: Value, txn: &str) -> Result<Value> {
        let req = self
            .agent
            .put(&format!("{}/_matrix/client/v3/rooms/{}/{what}/{}", self.hs, encode(room), encode(txn)));
        self.call(req, Some(content))
    }

    /// Marks a room read up to `event`; the bridges pass this on to the network.
    pub fn mark_read(&self, room: &str, event: &str) -> Result<Value> {
        let req = self.agent.post(&format!(
            "{}/_matrix/client/v3/rooms/{}/read_markers",
            self.hs,
            encode(room)
        ));
        self.call(req, Some(serde_json::json!({ "m.fully_read": event, "m.read": event })))
    }
}

fn event_id(answer: Value) -> Result<String> {
    answer["event_id"].as_str().map(String::from).ok_or_else(|| anyhow!("the server gave no event id"))
}

/// `reply_to` is the message it answers; the network shows it as a quote.
pub fn text_message(text: &str, html: Option<&str>, reply_to: Option<&str>) -> Value {
    let mut content = serde_json::json!({ "msgtype": "m.text", "body": text });
    if let Some(h) = html {
        content["format"] = "org.matrix.custom.html".into();
        content["formatted_body"] = h.into();
    }
    if let Some(id) = reply_to {
        content["m.relates_to"] = answer_to(id);
    }
    content
}

pub(crate) fn answer_to(message: &str) -> Value {
    serde_json::json!({ "m.in_reply_to": { "event_id": message } })
}

/// Attachments larger than this are not loaded.
const MAX_MEDIA: u64 = 200 << 20;

/// The server is there, but the file isn't, or is too much.
#[derive(Debug)]
enum NoFile {
    Refused(u16),
    TooLarge(u64),
}

impl std::fmt::Display for NoFile {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            NoFile::Refused(code) => write!(f, "the file isn't on this Mac ({code})"),
            NoFile::TooLarge(most) => write!(f, "the file is larger than {} MB", most >> 20),
        }
    }
}

impl std::error::Error for NoFile {}

impl Client {
    /// Fetches an attachment (`mxc://server/id`) from the local server.
    pub fn download(&self, mxc: &str) -> Result<Vec<u8>> {
        self.download_up_to(mxc, MAX_MEDIA)
    }

    /// As `download`, but no more than `most` bytes.
    pub fn download_up_to(&self, mxc: &str, most: u64) -> Result<Vec<u8>> {
        Ok(self.media("download", mxc, &[], most)?.0)
    }

    /// A small square version of a picture, `size` pixels wide, and its type.
    pub fn thumbnail(&self, mxc: &str, size: u32) -> Result<(Vec<u8>, String)> {
        let size = size.to_string();
        self.media("thumbnail", mxc, &[("width", &size), ("height", &size), ("method", "crop")], MAX_MEDIA)
    }

    fn media(&self, what: &str, mxc: &str, query: &[(&str, &str)], most: u64) -> Result<(Vec<u8>, String)> {
        let (server, id) = mxc
            .strip_prefix("mxc://")
            .and_then(|r| r.split_once('/'))
            .ok_or_else(|| anyhow!("not a media address"))?;
        let r = self
            .agent
            .get(&format!(
                "{}/_matrix/client/v1/media/{what}/{}/{}",
                self.hs,
                encode(server),
                encode(id)
            ))
            .query_pairs(query.iter().copied())
            .set("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => NoFile::Refused(code).into(),
                e => anyhow!("Matrix server not reachable: {e}"),
            })?;
        let mime = r.content_type().to_string();
        let mut out = Vec::new();
        let told: u64 = r.header("Content-Length").and_then(|n| n.parse().ok()).unwrap_or(0);
        if told <= most {
            r.into_reader().take(most + 1).read_to_end(&mut out)?;
        }
        if told.max(out.len() as u64) > most {
            return Err(NoFile::TooLarge(most).into());
        }
        Ok((out, mime))
    }
}

/// Asks a bridge's provisioning API which remote accounts the owner has.
pub fn bridge_whoami(port: u16, secret: &str, owner: &str) -> Result<Value> {
    bridge(port, secret, owner, "GET", "whoami")
}

/// The chat with someone on that network, made if there is none.
pub fn bridge_open_dm(port: u16, secret: &str, owner: &str, them: &str) -> Result<Value> {
    bridge(port, secret, owner, "POST", &format!("create_dm/{}", encode(them)))
}

/// Ends all logins of a bridge: the phone no longer lists this Mac.
pub fn bridge_logout(port: u16, secret: &str, owner: &str) -> Result<Value> {
    bridge(port, secret, owner, "POST", "logout/all")
}

/// Tells a bridge that a chat is open here, or no longer is (viewing.rs). It forgets that
/// by itself after a minute.
pub fn bridge_viewing(port: u16, secret: &str, owner: &str, chat: &str, open: bool) -> Heard {
    let method = if open { "POST" } else { "DELETE" };
    // Corvy may be about to quit, or the Mac to sleep.
    match bridge_asked(3, port, secret, owner, method, &format!("v3/viewing_chat/{}?device_id=corvy", encode(chat))) {
        Ok(_) => Heard::Yes,
        // It refused, or nobody is there. Past that it may have got halfway.
        Err(ureq::Error::Status(..500, _)) => Heard::No,
        Err(e) if e.kind() == ureq::ErrorKind::ConnectionFailed => Heard::No,
        Err(_) => Heard::Maybe,
    }
}

/// What bridges/whatsapp knows of the person in the open chat that is newer than `after`;
/// it waits up to 25 seconds for that. None if the bridge doesn't know the question, as
/// the ordinary one, or not this chat.
pub fn bridge_person(port: u16, secret: &str, owner: &str, chat: &str, after: i64) -> Result<Option<Value>> {
    match bridge_asked(35, port, secret, owner, "GET", &format!("corvy/person/{}?after={after}", encode(chat))) {
        Ok(r) => Ok(Some(r.into_json()?)),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(unanswered(e)),
    }
}

fn bridge(port: u16, secret: &str, owner: &str, method: &str, path: &str) -> Result<Value> {
    let r = bridge_asked(8, port, secret, owner, method, &format!("v3/{path}")).map_err(unanswered)?;
    Ok(r.into_json()?)
}

fn unanswered(e: ureq::Error) -> anyhow::Error {
    match e {
        ureq::Error::Status(code, _) => anyhow!("bridge answered {code}"),
        _ => anyhow!("bridge not answering"),
    }
}

#[allow(clippy::result_large_err)] // ureq's own
fn bridge_asked(seconds: u64, port: u16, secret: &str, owner: &str, method: &str, path: &str) -> Result<ureq::Response, ureq::Error> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(seconds))
        .build();
    agent
        .request(method, &format!("http://127.0.0.1:{port}/_matrix/provision/{path}"))
        .query("user_id", owner)
        .set("Authorization", &format!("Bearer {secret}"))
        .call()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_names_the_message_it_is_about() {
        let plain = text_message("Hi", None, None);
        assert_eq!(plain, serde_json::json!({ "msgtype": "m.text", "body": "Hi" }));
        let answer = text_message("Yes", None, Some("$q:x"));
        assert_eq!(answer["m.relates_to"]["m.in_reply_to"]["event_id"], "$q:x");
        // Read back, it is the message and what it answers, nothing else.
        assert_eq!(answer["body"], "Yes");
    }

    /// Sending goes by this: what it tries again, and what it says to the user.
    #[test]
    fn a_no_is_told_from_no_answer_and_from_nobody_there() {
        use std::io::{BufRead, BufReader, Write};
        // Answers once with this; with nothing, it takes the message and breaks off.
        let asked = |answer: &'static str| {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let client = Client::new(&format!("http://{}", server.local_addr().unwrap()), "token");
            let one = std::thread::spawn(move || {
                let mut conn = BufReader::new(server.accept().unwrap().0);
                let (mut head, mut body) = (String::new(), vec![0; r#"{"body":"Hi"}"#.len()]);
                while !head.ends_with("\r\n\r\n") {
                    conn.read_line(&mut head).unwrap();
                }
                conn.read_exact(&mut body).unwrap();
                write!(conn.get_mut(), "{answer}").unwrap();
                head.lines().next().unwrap().to_string()
            });
            let sent = client.send_message("!r:x", &serde_json::json!({ "body": "Hi" }), "1767-0.5-0");
            assert_eq!(one.join().unwrap(), "PUT /_matrix/client/v3/rooms/%21r%3Ax/send/m.room.message/1767-0.5-0 HTTP/1.1");
            sent
        };
        let no = |sent: Result<String>| { let e = sent.unwrap_err(); (passes(&e), maybe_done(&e), reason(&e)) };
        assert_eq!(asked("HTTP/1.1 200 OK\r\nContent-Length: 17\r\n\r\n{\"event_id\":\"$e\"}").unwrap(), "$e");
        let none = (true, true, "Corvy’s server gave no answer.".to_string());
        assert_eq!(no(asked("")), none);
        assert_eq!(no(asked("HTTP/1.1 200 OK\r\nContent-Length: 17\r\n\r\n{\"eve")), none, "half an answer is none");
        assert_eq!(no(asked("HTTP/1.1 403 Forbidden\r\nContent-Length: 27\r\n\r\n{\"error\":\"You left the chat\"}")), (false, false, "Corvy’s server refused it (403).".into()));
        assert_eq!(no(asked("HTTP/1.1 403 Forbidden\r\nContent-Length: 29\r\n\r\n{\"error\":\"You left the chat\"}")), (false, false, "Corvy’s server refused it (You left the chat).".into()));
        assert_eq!(no(asked("HTTP/1.1 429 Slow down\r\nContent-Length: 2\r\n\r\n{}")), (true, false, "Corvy’s server refused it (429).".into()));
        // It may have stored the message before something went wrong.
        assert_eq!(no(asked("HTTP/1.1 500 Oh\r\nContent-Length: 33\r\n\r\n{\"error\":\"Internal server error\"}")), (false, true, "Corvy’s server had a problem (Internal server error).".into()));
        assert_eq!(no(asked("HTTP/1.1 503 Going\r\nContent-Length: 2\r\n\r\n{}")), (true, true, "Corvy’s server had a problem (503).".into()));
        let gone = Client::new("http://127.0.0.1:1", "token");
        assert_eq!(no(gone.send_message("!r:x", &serde_json::json!({}), "1")), (true, false, "Corvy’s server isn’t running right now.".into()));
    }

    /// Of what was asked, nobody may say that it wasn't done while that isn't sure.
    #[test]
    fn what_got_no_answer_is_asked_again_until_it_is_settled() {
        let asks = |answers: Vec<anyhow::Error>| {
            let left = std::cell::RefCell::new(answers.into_iter());
            let asked = std::cell::Cell::new(0);
            let end = settled(|| {
                asked.set(asked.get() + 1);
                left.borrow_mut().next().map_or(Ok(()), Err)
            });
            (asked.get(), end.map_err(|e| (maybe_done(&e), format!("{e:#}"))))
        };
        let broke_off = || NoAnswer("reset".into()).into();
        let away = || Away("It starts".into()).into();
        let no = |code| Refused(code, "no".into()).into();
        assert_eq!(asks(vec![]), (1, Ok(())));
        assert_eq!(asks(vec![broke_off(), away()]), (3, Ok(())), "it starts anew");
        assert_eq!(asks(vec![no(500)]), (2, Ok(())));
        // It hadn't been done: then there is a no, or nobody was there from the start.
        assert_eq!(asks(vec![broke_off(), no(403)]), (2, Err((false, "Matrix server answered 403: no".into()))));
        assert_eq!(asks(vec![away()]), (1, Err((false, "It starts. Try again in a moment".into()))));
        // Nobody knows: also if the last thing heard is that nobody is there.
        let (asked, end) = asks(std::iter::once(broke_off()).chain(std::iter::repeat_with(away).take(9)).collect());
        assert!(asked == AGAIN.len() + 1 && end.as_ref().is_err_and(|(maybe, why)| *maybe && why.contains("It starts")), "{asked} {end:?}");
    }

    #[test]
    fn a_server_that_takes_nothing_does_not_hold_up_a_file_for_good() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::patient(&format!("http://{}", server.local_addr().unwrap()), "token", Duration::from_millis(200));
        let sent = std::thread::spawn(move || client.upload(std::io::repeat(1), 64 << 20, "video/mp4"));
        let _hangs = server.accept().unwrap();
        let start = std::time::Instant::now();
        while !sent.is_finished() {
            assert!(start.elapsed() < Duration::from_secs(20), "it still waits");
            std::thread::sleep(Duration::from_millis(10));
        }
        let e = sent.join().unwrap().unwrap_err();
        assert!(passes(&e), "it is worth another try: {e:#}");
    }
}
