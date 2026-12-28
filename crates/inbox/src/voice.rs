//! Voice messages the user records: where a recording waits until it is sent,
//! and how it goes to a network so that it arrives as a voice message, with a
//! play button, its length and its waveform, and with the words that were said.
//! What each bridge needs: docs/research/2026-12-28-sending-voice-messages.md.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::matrix::Client;
use crate::sound::{self, Format};

/// The longest recording: an hour, less a little.
pub const LONGEST: u32 = 3590;
/// Shorter than this is a slip of the finger.
pub const SHORTEST: f64 = 0.7;

/// How a network takes voice messages.
struct Way {
    format: Format,
    /// So many bytes of text go into the same message, below the player. More,
    /// or 0: the text follows as an answer to the voice message.
    text: usize,
    /// The longest one it takes, in seconds.
    longest: u32,
    /// What the loudest bar of a waveform is.
    loudest: u32,
}


fn way(network: &str) -> Way {
    let usual = Way { format: Format::M4a, text: 0, longest: LONGEST, loudest: 100 };
    match network {
        // Without ffmpeg the bridge marks only AAC as a voice message. A text
        // over 2 KiB would become a second attachment.
        "signal" => Way { format: Format::Aac, text: 2048, ..usual },
        "slack" => Way { text: 2048, longest: 300, ..usual },
        "telegram" => Way { format: Format::Opus, text: 1024, ..usual },
        "facebook" | "instagram" => Way { loudest: 255, ..usual },
        "linkedin" => usual,
        _ => Way { format: Format::Opus, ..usual },
    }
}

fn content(way: &Way, url: &str, size: usize, rec: &Recording, text: Option<&str>, reply_to: Option<&str>) -> Value {
    let name = format!("Voice message.{}", way.format.ending());
    let ms = (rec.seconds.unwrap_or_default() * 1000.0).round() as u64;
    let wave: Vec<u32> = rec.wave.iter().map(|w| w * way.loudest / 100).collect();
    let mut c = json!({
        "msgtype": "m.audio",
        // `body` is a caption when `filename` says something else.
        "body": text.filter(|t| goes_with(way, t)).unwrap_or(&name),
        "filename": name,
        "url": url,
        "info": { "mimetype": way.format.mime(), "size": size, "duration": ms },
        "org.matrix.msc1767.audio": { "duration": ms, "waveform": wave },
        "org.matrix.msc3245.voice": {},
    });
    if let Some(t) = text {
        c[SAID] = t.into();
    }
    if let Some(id) = reply_to {
        c["m.relates_to"] = json!({ "m.in_reply_to": { "event_id": id } });
    }
    c
}

/// Where a message has the words that were said, for the indexer. Bridges ignore it.
pub const SAID: &str = "org.local-inbox.said";

fn goes_with(way: &Way, text: &str) -> bool {
    text.len() <= way.text
}

/// What became of a voice message.
#[derive(Debug, Serialize)]
pub struct Sent {
    /// The voice message.
    pub id: String,
    /// Why its text didn't go, if it should have gone and didn't.
    pub text_error: Option<String>,
}

/// Sends a recording, and `text` with it: in the same message where the
/// network shows both, else right after it, as an answer to it.
pub fn send(client: &Client, network: &str, rec: &Recording, text: Option<&str>, reply_to: Option<&str>) -> Result<Sent> {
    let way = way(network);
    let seconds = rec.seconds.context("this recording isn't finished")?;
    if seconds > way.longest as f64 {
        bail!("Voice messages here can be {} minutes long at most.", way.longest / 60);
    }
    let bytes = sound::encode(&rec.file(), way.format, &rec.file().with_extension("tmp"))?;
    let url = client.upload(&format!("Voice message.{}", way.format.ending()), way.format.mime(), &bytes)?;
    let message = content(&way, &url, bytes.len(), rec, text, reply_to);
    let sent = client.send(&rec.chat_id, message, &format!("voice-{}", rec.id))?;
    let id = sent["event_id"].as_str().context("the voice message got no id")?.to_string();
    let text_error = text
        .filter(|t| !goes_with(&way, t))
        .and_then(|t| send_text(client, rec, &id, t).err())
        .map(|e| format!("{e:#}"));
    Ok(Sent { id, text_error })
}

/// The words of a voice message that was sent without them.
pub fn send_text(client: &Client, rec: &Recording, voice: &str, text: &str) -> Result<()> {
    client.send_text(&rec.chat_id, text, Some(voice), &format!("voice-{}-text", rec.id))?;
    Ok(())
}

// --- recordings on this Mac -------------------------------------------------

/// A recording that waits to be sent or written down: `ID.wav`, and this
/// beside it as `ID.json`. It outlives the app, because nobody likes to say
/// everything again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recording {
    pub id: String,
    pub chat_id: String,
    /// Only its words were wanted, for the field.
    pub dictated: bool,
    /// When it was begun, in seconds.
    pub at: i64,
    /// None while it is being recorded.
    pub seconds: Option<f64>,
    pub wave: Vec<u32>,
    /// What was said, as far as it is written down.
    pub text: Option<String>,
    /// Not needed after this run: it was discarded, which can be taken back for
    /// a moment, or it was sent and only its text is still to come.
    #[serde(default)]
    pub over: bool,
}

/// Unsent recordings are kept this long.
const KEEP: i64 = 7 * 24 * 3600;

pub fn folder() -> PathBuf {
    crate::config::data_dir().join("recordings")
}

impl Recording {
    /// A new one. Its folder is for the user alone.
    pub fn begin(chat_id: &str, dictated: bool) -> Result<Recording> {
        use std::os::unix::fs::DirBuilderExt;
        let dir = folder();
        if !dir.is_dir() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        }
        let now = jiff::Timestamp::now();
        let id = format!("{:x}", now.as_microsecond());
        let rec = Recording { id, chat_id: chat_id.into(), dictated, at: now.as_second(), ..Default::default() };
        rec.save()?;
        Ok(rec)
    }

    pub fn load(id: &str) -> Result<Recording> {
        // It comes from the window: a name, never a path.
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("no such recording");
        }
        let text = std::fs::read(folder().join(id).with_extension("json")).context("that recording is gone")?;
        Ok(serde_json::from_slice(&text)?)
    }

    pub fn file(&self) -> PathBuf {
        folder().join(&self.id).with_extension("wav")
    }

    pub fn save(&self) -> Result<()> {
        let path = self.file().with_extension("json");
        let tmp = path.with_extension("json-new");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        Ok(std::fs::rename(tmp, path)?)
    }

    /// Measures it once it has ended.
    pub fn finish(mut self) -> Result<Recording> {
        let (seconds, wave) = sound::measure(&self.file())?;
        (self.seconds, self.wave) = (Some(seconds), wave);
        self.save()?;
        Ok(self)
    }

    pub fn delete(&self) {
        for ending in ["wav", "json", "tmp"] {
            let _ = std::fs::remove_file(self.file().with_extension(ending));
        }
    }
}

/// The recordings that wait, oldest first. Clears away what is over, what is
/// too old and what can't be played. `now_recording` is left alone.
pub fn waiting(now_recording: Option<&str>, now: i64) -> Vec<Recording> {
    let ids = std::fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|f| {
        let path: &Path = &f.path();
        (path.extension()? == "json").then(|| path.file_stem()?.to_str().map(String::from))?
    });
    let mut all: Vec<Recording> = ids
        .filter(|id| Some(id.as_str()) != now_recording)
        .filter_map(|id| Recording::load(&id).ok())
        .filter_map(|r| {
            let left = if r.over || r.at < now - KEEP {
                None
            } else if r.seconds.is_none() {
                // The app stopped in the middle of it.
                r.clone().finish().ok().filter(|r| r.seconds >= Some(SHORTEST))
            } else {
                r.file().is_file().then(|| r.clone())
            };
            if left.is_none() {
                r.delete();
            }
            left
        })
        .collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder for one test. One at a time: it is an environment variable.
    #[cfg(target_os = "macos")]
    fn data_folder() -> (std::sync::MutexGuard<'static, ()>, tempfile::TempDir) {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let alone = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: only the tests here read it, one at a time.
        unsafe { std::env::set_var("LOCAL_INBOX_DATA", dir.path()) };
        (alone, dir)
    }

    fn recording(text: Option<&str>) -> Recording {
        Recording {
            id: "a1".into(),
            chat_id: "!c:x".into(),
            seconds: Some(12.3456),
            wave: vec![0, 50, 100],
            text: text.map(String::from),
            ..Default::default()
        }
    }

    #[test]
    fn whatsapp_gets_opus_and_its_text_apart() {
        let way = way("whatsapp");
        let c = content(&way, "mxc://x/1", 9000, &recording(None), Some("On my way"), Some("$q"));
        assert_eq!(
            c,
            json!({
                "msgtype": "m.audio", "body": "Voice message.ogg", "filename": "Voice message.ogg", "url": "mxc://x/1",
                "info": { "mimetype": "audio/ogg; codecs=opus", "size": 9000, "duration": 12346 },
                "org.matrix.msc1767.audio": { "duration": 12346, "waveform": [0, 50, 100] },
                "org.matrix.msc3245.voice": {},
                "org.local-inbox.said": "On my way",
                "m.relates_to": { "m.in_reply_to": { "event_id": "$q" } },
            })
        );
        assert!(!goes_with(&way, "On my way"));
    }

    #[test]
    fn signal_gets_aac_with_the_text_in_the_same_message() {
        let way = way("signal");
        let c = content(&way, "mxc://x/1", 9000, &recording(None), Some("On my way"), None);
        assert_eq!((&c["info"]["mimetype"], &c["body"]), (&json!("audio/aac"), &json!("On my way")));
        assert_eq!(c["filename"], "Voice message.aac");
        assert!(c.get("m.relates_to").is_none());
        // Too long for one message: then it follows.
        let long = "word ".repeat(500);
        let c = content(&way, "mxc://x/1", 9000, &recording(None), Some(&long), None);
        assert_eq!(c["body"], c["filename"]);
        // Without its text, nothing in it says there is one.
        let c = content(&way, "mxc://x/1", 9000, &recording(Some("On my way")), None, None);
        assert!(!c.to_string().contains("On my way"));
    }

    #[test]
    fn meta_counts_loudness_to_255() {
        let c = content(&way("instagram"), "mxc://x/1", 1, &recording(None), None, None);
        assert_eq!(c["org.matrix.msc1767.audio"]["waveform"], json!([0, 127, 255]));
        assert_eq!(c["info"]["mimetype"], "audio/mp4");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn recordings_wait_until_they_are_over_or_a_week_old() {
        let _alone = data_folder();
        let make = |chat: &str| {
            let r = Recording::begin(chat, false).unwrap();
            std::fs::write(r.file(), sound::wav(&vec![0.1; sound::RATE as usize])).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
            r
        };
        let now = jiff::Timestamp::now().as_second();
        let (done, stopped, live) = (make("!a:x").finish().unwrap(), make("!b:x"), make("!c:x"));
        let mut over = make("!d:x").finish().unwrap();
        over.over = true;
        over.save().unwrap();
        let empty = Recording::begin("!e:x", false).unwrap();
        let left = waiting(Some(&live.id), now);
        assert_eq!(left.iter().map(|r| r.chat_id.as_str()).collect::<Vec<_>>(), ["!a:x", "!b:x"]);
        assert_eq!((left[0].clone(), left[1].seconds), (done.clone(), Some(1.0)), "one that was cut off is finished");
        assert!(live.file().exists() && !over.file().exists());
        assert!(Recording::load(&empty.id).is_err());
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(folder()).unwrap().permissions().mode() & 0o777, 0o700);
        assert!(waiting(None, now + KEEP + 60).is_empty());
        assert!(!stopped.file().exists() && std::fs::read_dir(folder()).unwrap().next().is_none());
        assert!(Recording::load("../../etc/passwd").is_err());
    }

    /// A stand-in for the local server: takes `n` requests, returns what they asked.
    #[cfg(target_os = "macos")]
    fn server(n: usize, answer: fn(&str) -> (u16, &'static str)) -> (String, std::thread::JoinHandle<Vec<(String, Vec<u8>)>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", at.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            (0..n)
                .map(|_| {
                    let mut c = BufReader::new(at.accept().unwrap().0);
                    let (mut first, mut size) = (String::new(), 0);
                    c.read_line(&mut first).unwrap();
                    loop {
                        let mut line = String::new();
                        c.read_line(&mut line).unwrap();
                        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                            size = n.trim().parse().unwrap();
                        }
                        if line == "\r\n" {
                            break;
                        }
                    }
                    let mut body = vec![0; size];
                    c.read_exact(&mut body).unwrap();
                    let (status, text) = answer(&first);
                    write!(c.get_mut(), "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len()).unwrap();
                    (first.split(' ').nth(1).unwrap().to_string(), body)
                })
                .collect()
        });
        (url, asked)
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_recording_is_uploaded_and_sent_then_its_text() {
        let _alone = data_folder();
        let r = Recording::begin("!c:x", false).unwrap();
        std::fs::write(r.file(), sound::wav(&vec![0.1; sound::RATE as usize])).unwrap();
        let r = r.finish().unwrap();
        let fine = |line: &str| if line.contains("/upload") { (200, r#"{"content_uri": "mxc://x/1"}"#) } else { (200, r#"{"event_id": "$v"}"#) };

        let (url, asked) = server(3, fine);
        let sent = send(&Client::new(&url, "t"), "whatsapp", &r, Some("On my way"), Some("$q")).unwrap();
        assert_eq!((sent.id.as_str(), sent.text_error), ("$v", None));
        let asked = asked.join().unwrap();
        assert!(asked[0].1.starts_with(b"OggS"));
        let voice: Value = serde_json::from_slice(&asked[1].1).unwrap();
        let text: Value = serde_json::from_slice(&asked[2].1).unwrap();
        assert_eq!((&voice["url"], &voice["info"]["size"]), (&json!("mxc://x/1"), &json!(asked[0].1.len())));
        assert_eq!((&text["body"], &text["m.relates_to"]["m.in_reply_to"]["event_id"]), (&json!("On my way"), &json!("$v")));
        assert!(asked[1].0.ends_with(&format!("/voice-{}", r.id)), "trying again never sends it twice");

        // On Signal it is one message.
        let (url, asked) = server(2, fine);
        send(&Client::new(&url, "t"), "signal", &r, Some("On my way"), None).unwrap();
        assert_eq!(asked.join().unwrap().len(), 2);

        // The voice went, the text didn't: both are said.
        let (url, asked) = server(3, |line| match line {
            l if l.contains("/upload") => (200, r#"{"content_uri": "mxc://x/1"}"#),
            l if l.contains("-text") => (500, "no"),
            _ => (200, r#"{"event_id": "$v"}"#),
        });
        let sent = send(&Client::new(&url, "t"), "whatsapp", &r, Some("On my way"), None).unwrap();
        assert!(sent.id == "$v" && sent.text_error.unwrap().contains("500"));
        asked.join().unwrap();

        let long = Recording { seconds: Some(301.0), ..r.clone() };
        let e = send(&Client::new("http://127.0.0.1:1", "t"), "slack", &long, None, None).unwrap_err();
        assert!(e.to_string().contains("5 minutes"));
        assert!(send(&Client::new("http://127.0.0.1:1", "t"), "signal", &r, None, None).is_err());
        assert!(r.file().exists(), "what wasn't sent is still there");
    }
}
