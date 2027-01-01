//! What the window is told about something that didn't work: a word for it, never a
//! sentence. The sentence is in app/ui/words.js, where all of them stand side by side and
//! are kept short; app/tests/words.mjs finds a word that has none. What the command line
//! or another program says too stays a sentence, and that table knows it.

use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

/// The word, with what belongs into the sentence and `because`: what was behind it. That
/// goes into the hint and the log.
pub fn no(word: &str, with: Value) -> String {
    let mut out = json!({ "no": word });
    if let (Value::Object(out), Value::Object(with)) = (&mut out, with) {
        out.extend(with);
    }
    out.to_string()
}

/// The same with only what was behind it.
pub fn because(word: &str, why: impl std::fmt::Display) -> String {
    no(word, json!({ "because": why.to_string() }))
}

/// As much of it is kept, and once more as much from before.
const ROOM: u64 = 256 * 1024;
const LINE: usize = 500;

/// What was behind something the window has said, for whoever looks for the reason later.
pub fn note_down(log: &Path, what: &str) -> std::io::Result<()> {
    if std::fs::metadata(log).is_ok_and(|m| m.len() > ROOM) {
        std::fs::rename(log, log.with_extension("1.log"))?;
    }
    let what: String = what.chars().map(|c| if c.is_control() { ' ' } else { c }).take(LINE).collect();
    use std::os::unix::fs::OpenOptionsExt;
    let mut log = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(log)?;
    writeln!(log, "{} {what}", jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_and_what_was_behind_it() {
        assert_eq!(serde_json::from_str::<Value>(&because("look-failed", "no “network”")).unwrap(), json!({ "no": "look-failed", "because": "no “network”" }));
        assert_eq!(no("too-many-files", json!({ "most": 30 })), r#"{"most":30,"no":"too-many-files"}"#);
    }

    #[test]
    fn the_log_has_one_line_for_each_and_stays_small() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("window.log");
        note_down(&log, "one\ntwo").unwrap();
        note_down(&log, &"ä".repeat(2 * LINE)).unwrap();
        let lines = std::fs::read_to_string(&log).unwrap();
        assert!(lines.lines().count() == 2 && lines.contains(" one two\n") && lines.chars().filter(|c| *c == 'ä').count() == LINE, "{lines}");
        std::fs::write(&log, vec![b'x'; ROOM as usize + 1]).unwrap();
        note_down(&log, "three").unwrap();
        assert!(std::fs::read_to_string(&log).unwrap().ends_with(" three\n") && std::fs::metadata(&log).unwrap().len() < 100);
        assert!(log.with_extension("1.log").exists());
    }
}
