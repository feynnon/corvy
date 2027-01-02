//! After the app was replaced by another version: do the services run with it?
//! The indexer starts them again (`watch_app`), and then looks; the window, which
//! opens at the same time, waits for what it finds and says if one is missing.
//! There is no way back to the version before, the data may be the new one's.

use super::*;
use serde::{Deserialize, Serialize};
use takeover::{PATIENCE, did_not_start, not_steady, this_app};

/// The app that the services were last seen to run from, in `app.json`.
#[derive(Serialize, Deserialize)]
struct Seen {
    app: String,
    /// Those that didn't start.
    late: Vec<String>,
}

fn file() -> PathBuf {
    config::data_dir().join("app.json")
}

impl Seen {
    fn load() -> Option<Seen> {
        serde_json::from_str(&fs::read_to_string(file()).ok()?).ok().filter(|s: &Seen| s.app == this_app())
    }

    fn save(&self) -> Result<()> {
        write_file(&file(), &serde_json::to_string_pretty(self)?, 0o600)
    }
}

/// For the indexer when it starts: the first time with this app, it looks.
pub(super) fn look() {
    if Seen::load().is_some() {
        return;
    }
    // The next version may take its place while it looks.
    let app = this_app();
    let late = not_steady(&services(), PATIENCE);
    if let Err(e) = (Seen { app, late }).save() {
        eprintln!("{e:#}");
    }
}

/// For the window. Waits until the indexer has looked. If it never does, it is
/// itself what doesn't run.
pub(super) fn went_well() -> Result<()> {
    if Seen::load().is_some() {
        return those_that_did_not_start();
    }
    let _ = wait(300, || Seen::load().is_some());
    say(&Seen::load().map_or_else(|| not_steady(&services(), PATIENCE), |seen| seen.late))
}

/// Looks again at those that didn't start the last time.
pub(super) fn those_that_did_not_start() -> Result<()> {
    let Some(mut seen) = Seen::load().filter(|s| !s.late.is_empty()) else { return Ok(()) };
    // One that was removed since is none that doesn't run.
    let there = services();
    seen.late.retain(|s| there.contains(s));
    seen.late = not_steady(&seen.late, PATIENCE);
    seen.save()?;
    say(&seen.late)
}

fn say(late: &[String]) -> Result<()> {
    if late.is_empty() {
        return Ok(());
    }
    let what = did_not_start(late);
    if late.iter().any(|s| s == SERVER) {
        // Perhaps it can't open the chats any more, and there is no copy of them.
        bail!("{what} after Corvy was updated. Nothing new arrives. A newer version may put that right.");
    }
    bail!("{what} after Corvy was updated. Nothing is lost, but nothing new arrives there. A newer version may put that right.")
}
