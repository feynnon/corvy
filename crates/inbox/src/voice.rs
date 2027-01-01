//! Voice messages the user records: what a recording has to be so that it
//! arrives as one, with a play button, its length and its waveform. The bridges
//! say which format they take. Sending is as with any other file (files.rs), and
//! what is said in it is only written down here, like in those that come in.
//! What each network does with it: docs/research/2026-12-28-sending-voice-messages.md.

use anyhow::{anyhow, ensure, Result};
use std::path::Path;

use crate::files::{by_the_mac, megabytes, Ready, Taken};
use crate::sound::{self, Format};
use crate::store::Store;

/// The longest recording: an hour, less a little. Signal takes no longer ones.
const LONGEST: u32 = 3590;
/// The largest sound that is read, in bytes: it is in the memory as a whole then.
const MOST: u64 = 200_000_000;
/// Shorter than this, in seconds, is a slip of the finger.
pub const SHORTEST: f64 = 0.7;

/// What can be made here, the best first.
pub(crate) const FORMATS: [Format; 3] = [Format::Opus, Format::Aac, Format::M4a];

/// How a chat takes voice messages.
#[derive(Debug, PartialEq)]
pub struct Way {
    format: Format,
    /// In bytes.
    most: u64,
    /// In seconds.
    pub longest: u32,
    /// What the loudest bar of a waveform is.
    loudest: u32,
}

impl Way {
    /// None if this chat takes none, or nobody has said yet.
    pub fn of(store: &Store, room: &str) -> Result<Option<Way>> {
        let Some((format, most, longest)) = Taken::of(store, room)?.and_then(|t| t.voice(&FORMATS)) else {
            return Ok(None);
        };
        // A second less than allowed: the end of a recording isn't exact.
        let longest = longest.map_or(LONGEST, |s| (s.saturating_sub(1) as u32).clamp(1, LONGEST));
        let network: Option<String> = store.db.query_row("SELECT network FROM rooms WHERE room_id = ?1", [room], |r| r.get(0))?;
        let loudest = if matches!(network.as_deref(), Some("facebook" | "instagram")) { 255 } else { 100 };
        Ok(Some(Way { format, most, longest, loudest }))
    }

    /// Turns a recording into the voice message, in `folder`.
    pub fn ready(&self, recording: &Path, folder: &Path) -> Result<Ready> {
        let (seconds, wave) = sound::measure(recording)?;
        let path = folder.join("ready");
        sound::encode(recording, self.format, &path)?;
        let wave = wave.iter().map(|bar| bar * self.loudest / 100).collect();
        let name = format!("Voice message.{}", self.format.ending());
        let ready = Ready::voice(&name, self.format.mime(), path, (seconds * 1000.0).round() as u64, wave);
        ensure!(ready.size <= self.most, "it is too large for this chat");
        Ok(ready)
    }

    /// Says no to a sound that is so large that the Mac would have no memory for other things
    /// while it is read.
    pub fn takes(&self, sound: &Path) -> Result<()> {
        let size = std::fs::metadata(sound)?.len();
        ensure!(size <= MOST, "it is too large to become a voice message: {}, and {} is the most", megabytes(size), megabytes(MOST));
        Ok(())
    }

    /// The same with a voice message from another chat. That one comes from
    /// someone else, so it is read where it can do no harm. `lasts`: how many seconds its
    /// message says; 0: it doesn't. If the file is damaged, only what is before that can be
    /// read, and nobody would notice that the rest is missing.
    pub fn pass_on(&self, program: &Path, original: &Path, folder: &Path, lasts: u64) -> Result<Ready> {
        self.takes(original)?;
        let recording = folder.join("sound.wav");
        let no_sound = |e| if by_the_mac(&e) { e } else { anyhow!("it can’t be read as a sound") };
        let made = sound::plain(program, &std::fs::read(original)?).map_err(no_sound).and_then(|wav| {
            // Two bytes a sample.
            let seconds = wav.len() as u64 / 2 / sound::RATE as u64;
            ensure!(seconds <= self.longest as u64, "it is too long for this chat");
            // The networks round, and some count what a phone cuts off at the end.
            ensure!(seconds + 2 >= lasts, "only {seconds} of {lasts} seconds can be read");
            std::fs::write(&recording, wav)?;
            self.ready(&recording, folder)
        });
        let _ = std::fs::remove_file(&recording);
        made
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::files::taken_in;
    use serde_json::json;

    fn way(network: &str, voice: serde_json::Value) -> Option<Way> {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("i.sqlite")).unwrap();
        store.ensure_room("!r:x", "join").unwrap();
        store.db.execute("UPDATE rooms SET network = ?1", [network]).unwrap();
        let features = json!({ "file": { "m.file": { "mime_types": { "*/*": 2 } }, "org.matrix.msc3245.voice": voice } });
        store.set_files_taken("!r:x", taken_in(&features).as_deref()).unwrap();
        Way::of(&store, "!r:x").unwrap()
    }

    /// What the bridges of versions.env say (capabilities.go), without ffmpeg.
    #[test]
    fn each_network_gets_the_format_it_takes_as_a_voice_message() {
        let whatsapp = json!({ "mime_types": { "audio/ogg; codecs=opus": 2, "audio/ogg": -1 }, "caption": -1, "max_size": 2_000_000_000 });
        assert_eq!(way("whatsapp", whatsapp), Some(Way { format: Format::Opus, most: 2_000_000_000, longest: LONGEST, loudest: 100 }));
        let signal = json!({ "mime_types": { "audio/aac": 2, "audio/ogg": -2 }, "max_duration": 3600 });
        assert_eq!(way("signal", signal), Some(Way { format: Format::Aac, most: u64::MAX, longest: LONGEST, loudest: 100 }));
        let slack = json!({ "mime_types": { "audio/ogg": -2, "audio/webm; codecs=opus": 2, "audio/mp4": 2 }, "max_duration": 300 });
        assert_eq!(way("slack", slack), Some(Way { format: Format::M4a, most: u64::MAX, longest: 299, loudest: 100 }));
        let meta = json!({ "mime_types": { "audio/mp4": 2, "audio/ogg": -2 } });
        assert_eq!(way("instagram", meta), Some(Way { format: Format::M4a, most: u64::MAX, longest: LONGEST, loudest: 255 }));
        let telegram = json!({ "mime_types": { "audio/ogg": 2, "audio/mpeg": 2, "audio/mp4": 2 } });
        assert_eq!(way("telegram", telegram).unwrap().format, Format::Opus);
        assert_eq!(way("linkedin", json!(null)), None, "nobody has said so");
        assert_eq!(way("signal", json!({ "mime_types": { "audio/aac": 1 } })), None, "it would arrive as a file");
    }

    #[test]
    fn a_recording_is_ready_with_its_length_and_how_loud_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let recording = dir.path().join("sound.wav");
        let sound: Vec<f32> = (0..sound::RATE * 2).map(|i| if i < sound::RATE { 0.0 } else { 0.5 }).collect();
        std::fs::write(&recording, sound::wav(&sound)).unwrap();
        let mut way = Way { format: Format::Opus, most: u64::MAX, longest: 60, loudest: 100 };
        let ready = way.ready(&recording, dir.path()).unwrap();
        assert_eq!((ready.looks(), ready.name.as_str(), ready.mime.as_str(), ready.ms), ("voice", "Voice message.ogg", "audio/ogg; codecs=opus", Some(2000)));
        let wave = ready.wave.unwrap();
        assert_eq!((wave.len(), wave[0]), (64, 0));
        way.loudest = 255;
        assert!((220..255).contains(&way.ready(&recording, dir.path()).unwrap().wave.unwrap()[40]));
        way.most = 100;
        assert!(way.ready(&recording, dir.path()).unwrap_err().to_string().contains("too large"));
    }
}
