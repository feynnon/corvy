//! Which other programs of this user may write in their name (`inbox::programs`). The
//! window asks, and only a click in it answers: nothing else calls these commands.

use inbox::programs::Program;
use inbox::shelf::not_written;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::Emitter;

use crate::{err, outbox, with_reader, Res};

const NONE: &str = "Corvy is still starting.";

/// Those that ask, may write, may not or did once. None in a test.
#[tauri::command(async)]
pub fn programs() -> Res {
    let Some(shelf) = outbox::shelf() else { return Ok(json!([])) };
    shelf.programs_shown().map_err(err)
}

/// The user's answer about exactly this key. False if the program asks with another one
/// by now: then the question is a new one.
#[tauri::command(async)]
pub fn decide(key: String, yes: bool) -> Res {
    Ok(json!(outbox::shelf().ok_or(NONE)?.decides(&key, yes).map_err(|e| not_written(&e))?))
}

/// It may not write any more, from this moment on.
#[tauri::command(async)]
pub fn stop_program(key: String) -> Res {
    Ok(json!(outbox::shelf().ok_or(NONE)?.ends(&key).map_err(|e| not_written(&e))?))
}

/// What other programs have sent, the newest first. `at` and `id`: of the last one that
/// is there already.
#[tauri::command(async)]
pub fn sent_by_others(at: Option<i64>, id: Option<String>) -> Res {
    let Some(shelf) = outbox::shelf() else { return Ok(json!({ "list": [], "more": false })) };
    with_reader(|r| r.sent_by_others(shelf, at.zip(id.as_deref())))
}

/// Tells the window each time something about the programs has changed.
pub fn watch(app: &tauri::AppHandle) {
    let (Some(shelf), app) = (outbox::shelf(), app.clone()) else { return };
    std::thread::spawn(move || {
        let mut before: Option<Vec<Program>> = None;
        loop {
            let hears = shelf.each_change(|| {
                if let Ok(now) = shelf.who_writes()
                    && before.as_ref() != Some(&now)
                {
                    let _ = app.emit("programs", Value::Null);
                    before = Some(now);
                }
                true
            });
            eprintln!("which programs ask is seen later: {hears:?}");
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}
