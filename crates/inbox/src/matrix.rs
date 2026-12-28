//! The few Matrix client-server calls the indexer needs, as the owner.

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

impl Client {
    pub fn new(homeserver: &str, token: &str) -> Client {
        Client {
            hs: homeserver.trim_end_matches('/').to_string(),
            token: token.to_string(),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout_read(Duration::from_secs(90))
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
        let req = self
            .agent
            .get(&format!("{}/_matrix/client/v3/rooms/{}/messages", self.hs, encode(room)))
            .query("dir", "b")
            .query("from", from)
            .query("limit", &limit.to_string());
        self.call(req, None)
    }

    /// The message with this file, if it is among the last ones of a room.
    pub fn message_with(&self, room: &str, mxc: &str) -> Result<Option<String>> {
        let req = self.agent.get(&format!("{}/_matrix/client/v3/rooms/{}/messages", self.hs, encode(room)));
        let last = self.call(req.query("dir", "b").query("limit", "100"), None)?;
        let found = last["chunk"].as_array().into_iter().flatten().find(|m| m["content"]["url"] == mxc);
        Ok(found.and_then(|m| Some(m["event_id"].as_str()?.to_string())))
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

/// The server is there, but doesn't do what was asked.
#[derive(Debug)]
pub struct Refused(u16, String);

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
pub struct NoAnswer(String);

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
        ConnectionFailed => anyhow!("Corvy’s server isn’t running right now. Try again in a moment"),
        Dns | InvalidUrl | ProxyConnect | UnknownScheme => anyhow!("Matrix server not reachable: {e}"),
        _ => NoAnswer(e.kind().to_string()).into(),
    }
}

impl Client {
    /// Sends a text as the owner, as HTML too (bold, lists).
    pub fn send_html(&self, room: &str, text: &str, html: Option<&str>, txn: &str) -> Result<Value> {
        self.send(room, text_message(text, html, None), txn)
    }

    fn send(&self, room: &str, content: Value, txn: &str) -> Result<Value> {
        self.put(room, "send/m.room.message", content, txn)
    }

    /// Sends a message with this content as the owner (files.rs; the app only,
    /// the MCP server never sends). The bridge forwards it to the network. With a
    /// transaction the server already knows it sends nothing and answers with
    /// what it said then. Returns the message's id.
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
            Ok(r) => r.into_json()?,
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
pub(crate) fn text_message(text: &str, html: Option<&str>, reply_to: Option<&str>) -> Value {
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
    pub(crate) fn download_up_to(&self, mxc: &str, most: u64) -> Result<Vec<u8>> {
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

fn bridge(port: u16, secret: &str, owner: &str, method: &str, path: &str) -> Result<Value> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .build();
    let r = agent
        .request(method, &format!("http://127.0.0.1:{port}/_matrix/provision/v3/{path}"))
        .query("user_id", owner)
        .set("Authorization", &format!("Bearer {secret}"))
        .call();
    match r {
        Ok(r) => Ok(r.into_json()?),
        Err(ureq::Error::Status(code, _)) => Err(anyhow!("bridge answered {code}")),
        Err(_) => Err(anyhow!("bridge not answering")),
    }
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
}
