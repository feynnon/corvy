//! Polls: what was asked, who chose what, and voting as the owner. Only the app votes: a
//! vote is a message in the user's name, so there is no command and no MCP tool for it.
//!
//! The bridges of WhatsApp and Signal send a poll as a text with the poll beside it
//! (MSC3381), and each vote as an event of its own with all that this person chooses now.
//! So the newest one of each person counts, and one without a choice takes the vote back.

use anyhow::{bail, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::bridged::split_header;
use crate::handed::hands_over;
use crate::kinds::in_a_line;
use crate::matrix::{settled, Client};
use crate::react::nobody_knows;
use crate::store::{Event, Store, FAILED};

const START: &str = "org.matrix.msc3381.poll.start";
pub(crate) const VOTE: &str = "org.matrix.msc3381.poll.response";
pub(crate) const END: &str = "org.matrix.msc3381.poll.end";
const TEXT: &str = "org.matrix.msc1767.text";

/// More answers than any network allows.
const MOST: usize = 50;

/// The polls of the networks the user can vote in from here.
const TAKE_VOTES: [&str; 2] = ["whatsapp", "signal"];

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS votes (
  event_id TEXT PRIMARY KEY,
  room_id TEXT NOT NULL,
  poll TEXT NOT NULL,
  sender TEXT NOT NULL,
  -- The ids of all they choose now (JSON); NULL: this ended the poll.
  answers TEXT,
  ts INTEGER NOT NULL,
  -- Taken back, or it never arrived: then the one before counts again.
  over INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS votes_poll ON votes (poll);";

/// A poll as the index keeps it (`events.poll`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Poll {
    pub question: String,
    /// How many answers one person may choose.
    pub most: usize,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// What a vote calls it.
    pub id: String,
    pub text: String,
}

/// The poll in a message, if a bridge put one there.
pub fn from_message(content: &Value) -> Option<Poll> {
    let inner = &content["org.matrix.msc4553.forwarded"]["content"];
    let poll = [content, inner].into_iter().map(|c| &c[START]).find(|p| p.is_object())?;
    let text = |v: &Value| in_a_line(v[TEXT].as_str().unwrap_or("")).trim().to_string();
    let answers = poll["answers"].as_array()?.iter().take(MOST);
    let answers: Vec<Answer> = answers.filter_map(|a| Some(Answer { id: a["id"].as_str()?.into(), text: text(a) })).collect();
    if answers.is_empty() {
        return None;
    }
    let most = poll["max_selections"].as_u64().unwrap_or(1).clamp(1, answers.len() as u64) as usize;
    Some(Poll { question: text(&poll["question"]), most, answers })
}

impl Poll {
    /// As text, for search, for the list of chats and for agents.
    pub fn as_text(&self, header: &str) -> String {
        let answers: String = self.answers.iter().enumerate().map(|(i, a)| format!("\n{}. {}", i + 1, a.text)).collect();
        format!("{header}Poll: {}{answers}", self.question)
    }
}

/// Makes one of a message with a poll in it. `content` is what it says, and that it is a
/// poll and can only be answered elsewhere. False if there is none.
pub(crate) fn read_into(e: &mut Event, content: &Value) -> bool {
    let Some(poll) = from_message(content) else { return false };
    e.kind = "text".into();
    e.body = Some(poll.as_text(split_header(content["body"].as_str().unwrap_or("")).0));
    e.poll = serde_json::to_string(&poll).ok();
    true
}

/// A vote, or the end of a poll.
#[derive(Debug, Clone, PartialEq)]
pub struct Vote {
    pub event_id: String,
    pub room_id: String,
    pub poll: String,
    pub sender: String,
    /// None: it ends the poll.
    pub answers: Option<Vec<String>>,
    pub ts: i64,
}

/// What an event says about a poll. None: nothing, or it was taken back.
pub(crate) fn vote_from(room: &str, ev: &Value) -> Option<Vote> {
    let content = &ev["content"];
    let answers = match ev["type"].as_str()? {
        VOTE => {
            let all = content[VOTE]["answers"].as_array()?.iter().take(MOST);
            Some(all.filter_map(|a| a.as_str()).filter(|a| !a.is_empty()).map(String::from).collect())
        }
        END => None,
        _ => return None,
    };
    Some(Vote {
        event_id: ev["event_id"].as_str()?.into(),
        room_id: room.into(),
        poll: content["m.relates_to"]["event_id"].as_str()?.into(),
        sender: ev["sender"].as_str()?.into(),
        answers,
        ts: ev["origin_server_ts"].as_i64().unwrap_or(0),
    })
}

/// How a poll stands now: what each person chooses, oldest vote first, and whether it ended.
pub(crate) struct Stands {
    pub votes: Vec<(String, Vec<String>, i64)>,
    pub ended: bool,
}

impl Store {
    /// Keeps a vote. The app and the indexer both write yours, in any order.
    pub fn insert_vote(&self, v: &Vote) -> Result<()> {
        let answers = v.answers.as_ref().map(serde_json::to_string).transpose()?;
        let new = self.db.execute(
            "INSERT OR IGNORE INTO votes (event_id, room_id, poll, sender, answers, ts) SELECT ?1, ?2, ?3, ?4, ?5, ?6
             WHERE NOT EXISTS (SELECT 1 FROM events WHERE event_id = ?3 AND redacted = 1)",
            params![v.event_id, v.room_id, v.poll, v.sender, answers, v.ts],
        )? > 0;
        // History arrives newest first: the bridge may have said before that it didn't arrive.
        if new && let Some(notice) = self.notice_about(&v.event_id)? {
            self.vote_failed(&notice)?;
        }
        Ok(())
    }

    /// It counts no longer.
    pub(crate) fn end_vote(&self, event_id: &str) -> Result<()> {
        self.db.execute("UPDATE votes SET over = 1 WHERE event_id = ?1", [event_id])?;
        Ok(())
    }

    /// A bridge's notice that a vote of the user's didn't arrive: then the one before counts
    /// again, and the notice says so as one about a reaction does (words.js), and names the
    /// poll. False if it is about something else.
    pub(crate) fn vote_failed(&self, notice: &Event) -> Result<bool> {
        let Some(about) = &notice.reply_to else { return Ok(false) };
        let poll: Option<String> = self
            .db
            .query_row(
                "SELECT v.poll FROM votes v JOIN rooms r ON r.room_id = v.room_id WHERE v.event_id = ?1 AND r.room_id = ?2 AND r.bridge_bot = ?3",
                [about, &notice.room_id, &notice.sender],
                |r| r.get(0),
            )
            .optional()?;
        let Some(poll) = poll else { return Ok(false) };
        self.end_vote(about)?;
        let body = notice.body.as_deref().unwrap_or("");
        let what = if body.contains(" may not have been ") { "may not have arrived" } else { "didn’t arrive" };
        let why = body.split_once(": ").map(|(_, why)| format!(": {why}")).unwrap_or_default();
        self.db.execute(
            "UPDATE events SET reply_to = ?2, body = ?3 WHERE event_id = ?1",
            params![notice.event_id, poll, format!("{FAILED} Your vote {what}{why}")],
        )?;
        Ok(true)
    }

    /// A poll that is there, whoever asked it.
    pub(crate) fn poll(&self, room: &str, message: &str) -> Result<Option<Poll>> {
        let sql = "SELECT poll FROM events WHERE event_id = ?1 AND room_id = ?2 AND redacted = 0 AND replaces IS NULL";
        let poll: Option<String> = self.db.query_row(sql, [message, room], |r| r.get(0)).optional()?.flatten();
        Ok(poll.and_then(|p| serde_json::from_str(&p).ok()))
    }

    /// Only whoever asked can end it. The newest vote of each person counts, by when they
    /// gave it: history brings them in any order.
    pub(crate) fn stands(&self, poll: &str) -> Result<Stands> {
        let mut st = self.db.prepare_cached(
            "SELECT v.sender, v.answers, v.ts, v.sender = e.sender FROM votes v JOIN events e ON e.event_id = v.poll AND e.room_id = v.room_id
             WHERE v.poll = ?1 AND v.over = 0 ORDER BY v.ts, v.rowid",
        )?;
        let rows = st.query_map([poll], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?, r.get::<_, bool>(3)?)))?;
        let mut is = Stands { votes: vec![], ended: false };
        for row in rows {
            let (sender, answers, ts, asked) = row?;
            let Some(answers) = answers else { is.ended |= asked; continue };
            is.votes.retain(|(who, ..)| *who != sender);
            is.votes.push((sender, serde_json::from_str(&answers).unwrap_or_default(), ts));
        }
        Ok(is)
    }
}

pub struct Voting<'a> {
    pub store: &'a Store,
    pub client: &'a Client,
    pub owner: &'a str,
    /// Whether the user can send on this network now (`can_send`).
    pub ready: &'a dyn Fn(&str) -> Result<()>,
}

impl Voting<'_> {
    /// What is wrong is a word of app/ui/words.js, if it can happen to the user.
    /// The user chooses these answers, and none of the others; none at all takes the vote
    /// back. The server has it first, then the index, so the window shows it at once.
    pub fn vote(&self, room: &str, message: &str, answers: &[String]) -> Result<()> {
        let Some(poll) = self.store.poll(room, message)? else { bail!("message-gone") };
        let network = self.store.network(room)?.unwrap_or_default();
        if !takes_votes(&network) {
            bail!("no votes on {network}");
        }
        if self.store.stands(message)?.ended {
            bail!("poll-over");
        }
        // In the order of the poll, each once.
        let chosen: Vec<String> = poll.answers.iter().map(|a| &a.id).filter(|id| answers.contains(id)).cloned().collect();
        if chosen.len() > poll.most || answers.iter().any(|a| !chosen.contains(a)) {
            bail!("answers that aren’t in this poll");
        }
        (self.ready)(&network)?;
        let number = format!("app{}", jiff::Timestamp::now().as_nanosecond());
        let event_id = settled(|| hands_over(self.store, room, &number, || self.client.vote(room, message, &chosen, &number))).map_err(|e| nobody_knows(e, "vote", !chosen.is_empty()))?;
        let vote = Vote {
            event_id,
            room_id: room.into(),
            poll: message.into(),
            sender: self.owner.into(),
            answers: Some(chosen),
            ts: jiff::Timestamp::now().as_millisecond(),
        };
        // If only the index can't have it now, it comes there from the server.
        if let Err(e) = self.store.insert_vote(&vote) {
            eprintln!("the index hears of a vote later: {e:#}");
        }
        Ok(())
    }
}

pub(crate) fn takes_votes(network: &str) -> bool {
    TAKE_VOTES.contains(&network)
}

/// What a vote is on the server.
pub(crate) fn content(poll: &str, answers: &[String]) -> Value {
    json!({ "m.relates_to": { "rel_type": "m.reference", "event_id": poll }, VOTE: { "answers": answers } })
}

#[cfg(test)]
mod tests;
