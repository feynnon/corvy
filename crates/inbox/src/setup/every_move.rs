//! The takeover in every order: the real code of `setup.rs` and `takeover.rs` on a
//! made-up Mac (every_move/mac.rs). After each step of each start it may be cut off,
//! by a crash or a power cut, and goes on with every next start there is: the window,
//! `inbox setup`, `--undo`, another version of the app. What must hold is in `wrong`
//! of the made-up Mac, looked at in every step, and in `stands` and `rest` here.
//!
//! docs/research/2026-12-31-every-move.md says how, and what this doesn't see.

pub mod mac;

use super::*;
use mac::{BROKEN, Does, Is, Mac, Mood, Node, State, here, numbers_in};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// What somebody does with Corvy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Opens the window.
    Open,
    /// `inbox setup`, and with `--undo`.
    Setup,
    Undo,
    /// Another version of the app takes its place.
    New(&'static str),
    /// It comes into the other Applications folder, beside the one that is there, and is
    /// the one that is opened from then on.
    Beside(&'static str),
    /// `scripts/install.sh`, once more: it builds `inbox` and has Signal and WhatsApp run
    /// from source again. It is never cut off: who ends it sees that in the terminal.
    Scripts,
    /// Starts to connect one more network.
    Connect,
    /// More than two weeks go by.
    Days,
    /// The indexer starts and looks around, and is cut off in it.
    Look,
    /// Takes Corvy off the Mac, from its settings, or only the app to the Trash.
    Delete,
    Gone,
}

/// What may happen meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// From now on the disk is full, or only for what is written next.
    Full,
    FullOnce,
    /// From now on there is less room than it wants, but what it writes still fits.
    NearlyFull,
    /// The next file or folder that is to be moved stays where it is.
    Unmoved,
    /// From now on macOS doesn't let it start a service, or only none from the app:
    /// there is a switch for that in System Settings.
    Forbidden,
    Refused,
    /// From now on no program can be started, not even `launchctl`, or only not the
    /// next one: too many run.
    Deaf,
    DeafOnce,
    /// The next time `launchctl` is asked for a service, it says that there is no session.
    OddOnce,
    /// This service ends once.
    Ends(&'static str),
    /// Somebody connects an account, for ten minutes.
    Login,
    /// A second Corvy does something at the same time.
    Meanwhile(Act),
}

const SIGNAL: &str = "mautrix-signal";
const WHATSAPP: &str = "mautrix-whatsapp";
const SLACK: &str = "mautrix-slack";

/// One start of Corvy: the real code, as the window or the command calls it.
pub fn go(act: Act) -> Result<(), String> {
    let done = match act {
        Act::Open => resume(&|| {}),
        Act::Setup => {
            here(|m| {
                m.now.truth.wants_back = false;
                m.run.from_terminal = !m.run.from_app;
                m.now.truth.own_lines |= m.run.from_terminal;
            });
            run(&[], &|_| {})
        }
        Act::Undo => {
            let done = undo();
            here(|m| m.now.truth.wants_back = done.is_ok());
            done
        }
        Act::Scripts => {
            here(|m| {
                let link = m.data("bin/inbox");
                m.place(&link, None);
                m.have(link, "old");
                (m.run.from_app, m.run.from_terminal) = (false, true);
                let over = record(m).is_some_and(|r| r["stage"] == "moved" || r["stage"] == "back");
                m.now.truth.slack_beside = over && from(m, SLACK) == Some("app");
                m.now.truth.own_lines = true;
                m.now.truth.before_scripts = m.text(&m.data("before-app/stage.json"));
            });
            let done = run(&["signal", "whatsapp"], &|_| {});
            here(|m| m.now.truth.scripts_failed |= done.is_err());
            done
        }
        Act::Connect => connecting().and_then(|_until_the_end| start_bridge("slack")),
        Act::Look => {
            if let Some((place, _)) = indexer() {
                here(|m| m.run.indexer_in = Some(place));
                looks();
            }
            Ok(())
        }
        Act::Delete => {
            here(|m| m.now.truth.deleted = true);
            uninstall().map(drop)
        }
        Act::New(version) | Act::Beside(version) => {
            here(|m| {
                if matches!(act, Act::Beside(_)) {
                    m.now.app_in = 1 - m.now.app_in;
                }
                let app = m.app_in(m.now.app_in).join("Contents");
                let programs = [SERVER, "inbox", SIGNAL, WHATSAPP, SLACK].map(|p| format!("Helpers/{p}"));
                for p in programs.iter().map(String::as_str).chain(["MacOS/Corvy"]) {
                    m.have(app.join(p), version);
                }
                // Nothing runs from a place where there was none.
                m.now.truth.unseen |= matches!(act, Act::New(_));
            });
            Ok(())
        }
        Act::Gone => {
            here(|m| {
                m.below(&m.app_in(m.now.app_in)).into_iter().rev().for_each(|p| m.place(&p, None));
                let other = 1 - m.now.app_in;
                if m.version_in(other).is_some() {
                    m.now.app_in = other;
                }
            });
            Ok(())
        }
        Act::Days => {
            here(|m| m.now.days += 15);
            Ok(())
        }
    };
    done.map_err(|e| {
        let text = format!("{e:#}");
        here(|m| text.replace(&*m.root.to_string_lossy(), "")).unwrap()
    })
}

// --- what is there at first ---------------------------------------------------------

/// An installation as the scripts make it, with Signal and WhatsApp, and the app
/// beside it, which nobody has opened yet.
fn from_scripts(root: &Path) -> State {
    let mut m = Mac::new(root.into(), BTreeMap::new());
    for p in [SERVER, "inbox", SIGNAL, WHATSAPP] {
        m.have(m.data("bin").join(p), "old");
    }
    m.have(m.data("tuwunel/tuwunel.toml"), "[global]\nserver_name = \"inbox.localhost\"\n");
    m.have_store("format 0, messages 1");
    m.have(m.data("index.sqlite"), "");
    let secrets = m.root.join("secrets/local-inbox");
    m.have(secrets.join("owner.json"), r#"{"homeserver":"http://127.0.0.1:29300","user_id":"@owner:inbox.localhost","access_token":"x"}"#);
    m.have(secrets.join("registration-token"), "x");
    m.have(m.root.join("logs/local-inbox/tuwunel.out.log"), "");
    m.have(m.root.join("home/.keep"), "");
    m.have(m.root.join("agents/.keep"), "");
    m.now.truth.messages = 1;
    mac::set(Some(m));
    let (done, ran) = mac::start(None, || super::run(&["signal", "whatsapp"], &|_| {}));
    done.unwrap();
    assert_eq!(ran.wrong, None);
    // As the versions before the app wrote them.
    here(|m| {
        for b in ["signal", "whatsapp"] {
            let conf = m.data(&format!("bridges/{b}/config.yaml"));
            let before = m.text(&conf).unwrap().replace(" auto_request_media: false\n", " auto_request_media: true\n");
            m.have(conf.clone(), &before.replace(" message_status_events: true\n", " message_status_events: false\n"));
            m.place(&conf.with_file_name("status-events.json"), None);
        }
        let all = ["tuwunel/tuwunel.toml", "bridges/signal/config.yaml", "bridges/whatsapp/config.yaml"].map(|c| m.data(c));
        m.confs = Rc::new(all.into_iter().map(|c| (c.clone(), m.text(&c).unwrap())).collect());
    });
    go(Act::New("A")).unwrap();
    settle(false).unwrap();
    here(|m| m.now.clone()).unwrap()
}

/// The indexer that runs from an app: in which place, and its version.
fn indexer() -> Option<(usize, Arc<str>)> {
    here(|m| {
        let job = m.now.jobs.get(INDEX).filter(|j| matches!(j.is, Is::Running { .. }))?;
        Some((m.place_of(&job.plist)?, job.side.clone()))
    })
    .unwrap()
}

/// What the indexer does when it starts, besides its work.
fn looks() {
    takeover::clear_old_copy();
    update::look();
    status::tell_once(&mut BRIDGES.to_vec(), &takeover::this_app());
}

/// Time goes by until the next start, and what runs from the app does what it does
/// in it: the indexer sees another version, or that the app is gone, and looks
/// whether everything runs.
fn settle(at_once: bool) -> Result<(), String> {
    here(|m| m.pass(Duration::from_secs(if at_once { 1 } else { 60 })));
    if at_once {
        return Ok(());
    }
    for _ in 0..3 {
        let Some((place, version)) = indexer() else { return Ok(()) };
        let app = here(|m| m.version_in(place)).unwrap();
        // The one of the next version looks as soon as it runs.
        let is_last = app.as_ref().is_none_or(|a| *a == version);
        let itself = || here(|m| m.run.indexer_in = Some(place));
        let ran = if app.is_none() {
            let there = here(|m| m.app_in(place)).unwrap();
            let gone = || {
                itself();
                alone_now().is_some_and(|_alone| remove(|p| p.starts_with(&there)).is_ok())
            };
            here(|m| m.now.truth.unasked |= m.now.tree.contains_key(m.data("before-app/again/tuwunel").as_path()));
            mac::start(None, gone).1
        } else if app != Some(version) {
            let ran = mac::start(None, || {
                itself();
                let _nobody = takeover::nobody_connects();
                start_the_next_app();
            });
            // And itself the last.
            here(|m| (m.ends(INDEX, false), m.now.truth.unseen = false));
            ran.1
        } else {
            let starts = || {
                itself();
                looks();
            };
            mac::start(None, starts).1
        };
        if let Some(wrong) = ran.wrong {
            return Err(format!("the indexer: {wrong}"));
        }
        here(|m| m.pass(Duration::from_secs(60)));
        if is_last {
            break;
        }
    }
    here(|m| m.message());
    Ok(())
}

// --- what must hold between two starts ----------------------------------------------

fn is_deleted(m: &Mac) -> bool {
    !m.now.tree.contains_key(m.data("").as_path())
}

fn record(m: &Mac) -> Option<serde_json::Value> {
    serde_json::from_str(&m.text(&m.data("before-app/stage.json"))?).ok()
}

/// What is to run here: nothing any more once Corvy was taken off this Mac. What came
/// with the app has no program from before, so it rests while those run.
fn wanted(m: &Mac) -> Vec<&'static str> {
    if is_deleted(m) {
        return Vec::new();
    }
    let slack = m.now.tree.contains_key(m.data("bridges/slack/bridge.db").as_path()) && (from(m, SERVER) != Some("old") || slack_stays(m));
    let all = [SERVER, SIGNAL, WHATSAPP].into_iter().chain(slack.then_some(SLACK)).chain([INDEX]);
    // One that the scripts couldn't bring back after the app was gone: they have said so.
    all.filter(|s| !m.now.truth.scripts_failed || from(m, s).is_some()).collect()
}

/// Slack runs from the app beside those from source, and stays. Who goes back for good
/// wants nothing from the app.
fn slack_stays(m: &Mac) -> bool {
    m.now.truth.slack_beside && record(m).is_none_or(|r| r["asked"] != true)
}

/// From where launchd runs a service the next time: `old`, or the app.
fn from(m: &Mac, service: &str) -> Option<&'static str> {
    let plist = m.text(&m.root.join(format!("agents/{}.{service}.plist", mac::LABELS)))?;
    first_argument(&plist)?;
    Some(if m.place_of(&plist).is_some() { "app" } else { "old" })
}

fn runs(m: &Mac, service: &str) -> bool {
    matches!(m.now.jobs.get(service), Some(j) if matches!(j.is, Is::Running { answers, ends_at: None, .. } if answers || service == INDEX))
}

/// Whether what `stage.json` says is so.
fn stands(m: &Mac) -> Result<(), String> {
    let Some(r) = record(m) else { return Ok(()) };
    if m.now.truth.before_scripts.is_some() && m.now.truth.before_scripts == m.text(&m.data("before-app/stage.json")) {
        return Ok(());
    }
    let beside = slack_stays(m);
    let all = |side| wanted(m).iter().filter(|s| !beside || side == "app" || **s != SLACK).all(|s| from(m, s).is_none_or(|f| f == side));
    let version = r["version"].as_str().unwrap_or_default();
    match r["stage"].as_str().unwrap_or_default() {
        "moved" if !all("app") => return Err("stage.json says that all is with the app, and it isn't".into()),
        "moved" => copy_is_whole(m)?,
        // Unless it was taken away and has come again.
        "back" if !all("old") && !m.now.truth.deleted => return Err("stage.json says that all is as before, and it isn't".into()),
        _ => {}
    }
    // That of a version which isn't there any more means nothing to the next one.
    let answered = m.app().is_some_and(|a| takes_for(&a) != version || m.now.truth.answered.contains(&a));
    if r["answered"] == true && !answered && m.app().is_some() {
        return Err(format!("stage.json says that the server of {version} has answered, and it never has"));
    }
    Ok(())
}

/// Whether this stage began more than two weeks ago.
fn is_old(m: &Mac, r: &serde_json::Value) -> bool {
    mac::now_of(m) - r["at"].as_i64().unwrap_or(0) > 14 * 24 * 3600
}

/// Once all has moved, there is a copy of everything from before, for two weeks: whoever
/// wants to go back by hand finds all of it, or the folder isn't there.
fn copy_is_whole(m: &Mac) -> Result<(), String> {
    let copy = m.data("before-app/data");
    if !m.now.tree.contains_key(&*copy) && m.now.days > 14 || m.now.truth.deleted || m.now.truth.scripts_failed {
        return Ok(());
    }
    let parts = ["appservices/signal.yaml", "appservices/whatsapp.yaml", "bridges/signal/bridge.db", "bridges/whatsapp/bridge.db", "index.sqlite"];
    let missing = parts.into_iter().find(|p| m.text(&copy.join(p)).is_none());
    let store = copy.join("tuwunel/db/store");
    match missing.or(m.whole(&store).is_none().then_some("tuwunel")) {
        Some(part) => Err(format!("the copy from before the app lacks {part}")),
        None => Ok(()),
    }
}

/// What `this_app` says about a version.
fn takes_for(app: &str) -> String {
    let of = app.bytes().fold(0u64, |n, b| n * 7 + u64::from(b));
    format!("{} {}", env!("CARGO_PKG_VERSION"), 1_000_000 + of)
}

/// Whether all the programs of one side would run with the data as it is now.
fn could_run(m: &Mac, side: &str) -> bool {
    could_all_run(m, &wanted(m), side)
}

fn could_all_run(m: &Mac, services: &[&str], side: &str) -> bool {
    services.iter().all(|s| {
        let mood = m.mood(s, side);
        let program = if side == "old" { m.data("bin").join(s) } else { m.app_in(m.now.app_in).join("Contents/Helpers").join(s) };
        let is_there = *s == INDEX || m.text(&program).is_some();
        let format = mac::store(s).and_then(|f| m.text(&m.data("").join(f))).map_or(0, |t| numbers_in(&t).0);
        is_there && format <= mood.opens && !matches!(mood.does, Does::End | Does::Brief | Does::Hang | Does::Answer { after: 101.. })
    })
}

/// Once all is as before, so are the configs. And once all has moved and the indexer has
/// looked, each bridge runs with its new line, or is known not to.
fn configs_are_right(m: &Mac, r: &serde_json::Value, at_rest: bool) -> Result<(), String> {
    let t = &m.now.truth;
    let other = || m.confs.iter().find(|(conf, before)| m.text(conf).as_ref() != Some(before));
    if r["stage"] == "back" && !t.trouble && !t.own_lines && let Some((conf, _)) = other() {
        return Err(format!("all is as before, and {} isn't", conf.display()));
    }
    let text = |b: &str, file: &str| m.text(&m.data(&format!("bridges/{b}/{file}")));
    // "Runs" with the line, or "refused".
    let knows = |b: &str| text(b, "status-events.json").is_some_and(|t| !t.contains("asked") && (!t.contains("runs") || text(b, "config.yaml").is_some_and(|c| status::with_status(&c) == *c)));
    if at_rest && r["stage"] == "moved" && let Some(b) = BRIDGES.iter().find(|b| runs(m, &bridge_service(b)) && !knows(b)) {
        return Err(format!("nobody knows whether {b} says what became of a message"));
    }
    Ok(())
}

/// After the window was opened: everything runs, and from one side; or it says that not
/// everything does. `at_rest`: if it says so each time, it names what doesn't run, and
/// there is no side from which everything would.
fn is_fine(m: &Mac, said: &Result<(), String>, at_rest: bool) -> Result<(), String> {
    let wanted = wanted(m);
    if wanted.is_empty() && !m.now.jobs.is_empty() {
        return Err("Corvy is deleted, and goes on working".into());
    }
    if m.now.truth.deleted {
        // Cut off in the middle of that: what is left is nobody's wish.
        return Ok(());
    }
    if let Err(text) = said && text.to_lowercase().contains("nothing is lost") && m.newest()[0] < m.now.truth.messages {
        return Err(format!("{text:?} isn't true: there are {} messages, and {} have come", m.newest()[0], m.now.truth.messages));
    }
    let down: Vec<&str> = wanted.iter().filter(|s| !runs(m, s)).copied().collect();
    let more = [SLACK].into_iter().filter(|s| !wanted.contains(s) && from(m, s).is_some());
    let mut sides: Vec<_> = wanted.iter().copied().chain(more).map(|s| from(m, s)).collect();
    if slack_stays(m) && from(m, SERVER) == Some("old") && from(m, SLACK) == Some("app") {
        // As it was.
        sides.retain(|s| *s == Some("old"));
    }
    if m.now.truth.wants_back && sides.contains(&Some("app")) {
        return Err("somebody has gone back for good, and it runs from the app".into());
    }
    let r = record(m).unwrap_or_default();
    let is_over = (r["stage"] == "moved" || r["stage"] == "back") && is_old(m, &r);
    let chats = |p: &Arc<Path>| ["store", "store-2", "bridge.db", "index.sqlite"].iter().any(|f| p.ends_with(f));
    if at_rest && is_over && runs(m, SERVER) && let Some(p) = m.below(&m.data("before-app")).into_iter().find(chats) {
        return Err(format!("{} is still there after two weeks", p.display()));
    }
    if down.is_empty() && sides.windows(2).all(|two| two[0] == two[1]) {
        return configs_are_right(m, &r, at_rest);
    }
    let what = format!("{r} (runs from {sides:?}, {down:?} down)");
    let (as_before, moved) = (sides.iter().all(|s| *s == Some("old")), r["stage"] == "moved");
    // One of them doesn't start again after all is as before, or is only slow when the
    // Mac starts later on: that has nothing to do with the move any more.
    let broken = |s: &&str| m.moods.contains_key(&(s.to_string(), "old".into()));
    let slow = |s: &&str| m.app().is_some_and(|a| matches!(m.mood(s, &a).does, Does::Answer { after: 60.. }));
    if as_before && r["stage"] == "back" && down.iter().all(broken) || moved && down.iter().all(slow) {
        return Ok(());
    }
    let Err(text) = said else { return Err(format!("not everything runs, and nobody says so: {what}")) };
    if !at_rest {
        return Ok(());
    }
    // Without the server nothing arrives, whatever else runs.
    let named = |s: &&str| text.contains(takeover::called(s)) || *s == SERVER && text.contains("the local server");
    if !named(&SERVER) && let Some(s) = down.iter().find(|s| !named(s)) {
        return Err(format!("{s} doesn't run, and the window doesn't name it: {text:?}; {what}"));
    }
    // Nobody knows after a cut whether a copy lacks something. But without any trouble,
    // the start that made it can put it in place. Once all has moved it is over.
    let (t, old) = (&m.now.truth, m.mood(SERVER, "old"));
    let is_whole = |p: &Path| p.ends_with("db/store") && m.whole(p).is_some_and(|(format, has)| format <= old.opens && has == t.messages);
    // An app whose server only doesn't answer may be at work on a large store.
    let hangs = r["only_on"] == true && m.app().is_some_and(|a| matches!(m.mood(SERVER, &a).does, Does::Hang | Does::Answer { after: 600.. }));
    if !moved && !t.trouble && !t.cut && !hangs && down.contains(&SERVER) && matches!(old.does, Does::Answer { .. }) && m.now.tree.keys().any(|p| is_whole(p)) {
        return Err(format!("the server from before would run with a copy, and doesn't get it: {what}"));
    }
    // Without a server nothing arrives. So it doesn't stay with one that ends again and again
    // and has never run, if the one from before would.
    let ends = m.app().is_some_and(|a| matches!(m.mood(SERVER, &a).does, Does::End | Does::Brief) && r["version"] == takes_for(&a).as_str());
    if !moved && r["answered"] == false && down.contains(&SERVER) && ends && could_all_run(m, &[SERVER], "old") {
        return Err(format!("the server from before would run, and doesn't: {what}"));
    }
    // Before it changes anything, it wants to see everything run. Once those from before
    // didn't, for whatever reason, it stays with the app; or with them, if somebody asked
    // for them. And once all ran from the app, a new version is no reason to go back.
    let waits = as_before && text.contains("not everything is running there");
    let stays = (r["only_on"] == true || r["asked"] == true) && (m.now.truth.trouble || m.moods.keys().any(|(_, side)| side == "old"));
    // Nor does it leave a server that runs for one that nobody has seen run, until another
    // version of the app comes.
    let unseen = r["stage"] == "going_back" && r["answered"] == false && !down.contains(&SERVER) && from(m, SERVER) == Some("old");
    for (side, name) in [("old", "the programs from before"), (&*m.app().unwrap_or_default(), "the app")] {
        let unseen = unseen && side != "old" && r["version"] == takes_for(side).as_str();
        if !waits && !stays && !moved && !unseen && could_run(m, side) {
            return Err(format!("all would run from {name}, and doesn't: {what}; said {said:?}"));
        }
    }
    Ok(())
}

// --- one way ------------------------------------------------------------------------

/// How a start ends: by itself, or cut off after a step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Done,
    Crash(usize),
    Power(usize),
}

/// One start, and how long it is until the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    act: Act,
    trouble: Option<(usize, Trouble)>,
    end: End,
    at_once: bool,
}

impl Way {
    fn calm(act: Act) -> Way {
        Way { act, trouble: None, end: End::Done, at_once: false }
    }
}

/// Goes one way on. Gives back what the start said, if it came to an end.
fn go_on(state: &State, way: Way, told: &mut Vec<String>) -> Result<(State, Option<Result<(), String>>), String> {
    here(|m| m.put(state.clone()));
    let (said, ran) = mac::start(way.trouble, || go(way.act));
    let after = match way.end {
        End::Done => None,
        End::Crash(n) | End::Power(n) => Some(n.min(ran.steps.len())),
    };
    let steps = &ran.steps[..after.unwrap_or(ran.steps.len())];
    told.push(format!("{:?}{}", way.act, way.trouble.map_or(String::new(), |(n, t)| format!(", {t:?} after step {n}"))));
    told.extend(steps.iter().enumerate().map(|(n, s)| format!("   {} {s}", n + 1)));
    match after {
        None => told.push(format!("   said {said:?}")),
        Some(n) => {
            told.push(format!("   cut off: {:?}", way.end));
            here(|m| m.put(if n == 0 { state.clone() } else { ran.after[n - 1].clone() }));
        }
    }
    if let Some(wrong) = ran.wrong {
        return Err(wrong);
    }
    rest_of(way.end, way.at_once)?;
    Ok((here(|m| m.now.clone()).unwrap(), after.is_none().then_some(said)))
}

/// From the end of a start, or a cut, to the next start.
fn rest_of(end: End, at_once: bool) -> Result<(), String> {
    here(|m| m.now.truth.cut |= end != End::Done);
    if matches!(end, End::Power(_)) {
        here(|m| m.power_cut());
    }
    let settled = settle(at_once);
    here(|m| m.run.wrong.take()).flatten().map_or(settled, Err)?;
    here(|m| stands(m)).unwrap()
}

/// Opens the window until nothing changes any more, and looks whether that is fine.
fn rest(state: &State, told: &mut Vec<String>) -> Result<(), String> {
    here(|m| m.put(state.clone()));
    // The indexer has seen what is new, before it says that all is well.
    settle(false)?;
    let mut state = here(|m| m.now.clone()).unwrap();
    for _ in 0..8 {
        let (next, said) = go_on(&state, Way::calm(Act::Open), told)?;
        // One that is only slow still comes. Nobody asks the indexer.
        let comes = next.jobs.iter().any(|(s, j)| s != INDEX && matches!(j.is, Is::Running { answers_at: Some(_), ends_at: None, .. }));
        let at_rest = key(&next) == key(&state) && !comes;
        here(|m| is_fine(m, &said.unwrap(), at_rest)).unwrap()?;
        if at_rest {
            return Ok(());
        }
        here(|m| m.pass(Duration::from_secs(if comes { 700 } else { 0 })));
        state = here(|m| m.now.clone()).unwrap();
    }
    Err("it never comes to rest: each start of the window does something else".into())
}

/// What is there, without what makes no difference: how late it is, how many messages
/// there are, and which number a process has.
fn key(s: &State) -> u64 {
    let mut newest: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    let mut add = |of: &'static str, n: u32| newest.entry(of).or_default().push(n);
    let kind = |p: &Path| match () {
        _ if p.ends_with("db/store") || p.ends_with("db/store-2") => Some(SERVER),
        _ if p.ends_with("signal/bridge.db") => Some(SIGNAL),
        _ if p.ends_with("whatsapp/bridge.db") => Some(WHATSAPP),
        _ if p.ends_with("slack/bridge.db") => Some(SLACK),
        _ => None,
    };
    for (p, node) in &s.tree {
        if let (Some(kind), Node::File { text, .. }) = (kind(p), node) {
            add(kind, numbers_in(text).1);
        }
    }
    add(SERVER, s.truth.messages);
    for (service, n) in &s.truth.logins {
        add([SIGNAL, WHATSAPP, SLACK].into_iter().find(|x| x == service).unwrap(), *n);
    }
    let rank = |of: &str, n: u32| {
        let mut less: Vec<u32> = newest[of].iter().copied().filter(|x| *x < n).collect();
        less.sort_unstable();
        less.dedup();
        less.len()
    };
    let mut h = DefaultHasher::new();
    let mut aside: Vec<&str> = Vec::new();
    for (p, node) in &s.tree {
        let path = p.to_str().unwrap();
        // Which of those set aside is the newer one counts, not when it was.
        match path.split_once("/replaced/") {
            Some((before, rest)) => {
                let (at, rest) = rest.split_once('/').unwrap_or((rest, ""));
                if !aside.contains(&at) {
                    aside.push(at);
                }
                (before, aside.len(), rest).hash(&mut h);
            }
            None => path.hash(&mut h),
        }
        match node {
            Node::Folder => 0.hash(&mut h),
            Node::Link(to) => to.hash(&mut h),
            Node::File { text, kept } => {
                kept.hash(&mut h);
                if let Some(kind) = kind(p) {
                    let (format, n) = numbers_in(text);
                    (format, rank(kind, n)).hash(&mut h);
                } else if p.ends_with("stage.json") && let Ok(mut r) = serde_json::from_str::<serde_json::Value>(text) {
                    let age = 1_800_000_000 + s.days * 24 * 3600 - r["at"].as_i64().unwrap_or(0);
                    r["at"] = (age > 14 * 24 * 3600).into();
                    r.to_string().hash(&mut h);
                } else if p.ends_with("status-events.json") && let Some(asked) = text.split_once("asked") {
                    // Whether the bridge has started since.
                    let runs = s.jobs.iter().find(|(name, _)| name.strip_prefix("mautrix-").is_some_and(|b| p.parent().unwrap().ends_with(b)));
                    let pid = runs.and_then(|(_, j)| if let Is::Running { pid, .. } = j.is { Some(pid.to_string()) } else { None });
                    ("asked", pid.is_some_and(|pid| asked.1.contains(&format!("\"{pid}\"")))).hash(&mut h);
                } else {
                    text.hash(&mut h);
                }
            }
        }
    }
    for (service, job) in &s.jobs {
        let is = match job.is {
            // One that ends again and again is between two starts, or right after one.
            Is::Running { ends_at: Some(_), .. } | Is::Ended { .. } => 0,
            Is::Running { answers, .. } => 1 + u8::from(answers),
            Is::Stopping { .. } => 3,
        };
        (service, &job.plist, &job.side, is).hash(&mut h);
    }
    let t = &s.truth;
    (s.app_in, rank(SERVER, t.messages), &t.answered, &t.once).hash(&mut h);
    (t.deleted, t.trouble, t.cut, t.unasked, t.unseen, t.wants_back).hash(&mut h);
    (&t.before_scripts, t.own_lines, t.scripts_failed, t.slack_beside).hash(&mut h);
    for (service, n) in &s.truth.logins {
        (service, rank(service, *n)).hash(&mut h);
    }
    h.finish()
}

// --- every way ----------------------------------------------------------------------

/// How the programs behave, what may be done and what may happen, in words:
/// `A.server=end open undo cuts=2 full`, or `open B then open cuts=1`.
struct Plan {
    moods: BTreeMap<(String, String), Mood>,
    /// What is done first, without anything in its way.
    first: Vec<Act>,
    acts: Vec<Act>,
    troubles: Vec<Trouble>,
    /// So often may a start be cut off, or get into trouble.
    cuts: u32,
    trouble: u32,
    /// The first steps of a start aren't cut off.
    after: usize,
    /// The next start comes a second later, not after a while.
    at_once: bool,
    most: usize,
}

fn plan(words: &str) -> Plan {
    let mut p = Plan { moods: BTreeMap::new(), first: Vec::new(), acts: Vec::new(), troubles: Vec::new(), cuts: 1, trouble: 1, after: 0, at_once: false, most: usize::MAX };
    for word in words.split_whitespace() {
        match word {
            "open" => p.acts.push(Act::Open),
            "setup" => p.acts.push(Act::Setup),
            "undo" => p.acts.push(Act::Undo),
            "B" => p.acts.push(Act::New("B")),
            "C" => p.acts.push(Act::New("C")),
            "beside" => p.acts.push(Act::Beside("B")),
            "connect" => p.acts.push(Act::Connect),
            "scripts" => p.acts.push(Act::Scripts),
            "days" => p.acts.push(Act::Days),
            "look" => p.acts.push(Act::Look),
            "delete" => p.acts.push(Act::Delete),
            "gone" => p.acts.push(Act::Gone),
            "full" => p.troubles.push(Trouble::Full),
            "full-once" => p.troubles.push(Trouble::FullOnce),
            "nearly-full" => p.troubles.push(Trouble::NearlyFull),
            "unmoved" => p.troubles.push(Trouble::Unmoved),
            "forbidden" => p.troubles.push(Trouble::Forbidden),
            "refused" => p.troubles.push(Trouble::Refused),
            "deaf" => p.troubles.push(Trouble::Deaf),
            "deaf-once" => p.troubles.push(Trouble::DeafOnce),
            "odd-once" => p.troubles.push(Trouble::OddOnce),
            "ends" => p.troubles.extend([SERVER, SIGNAL, INDEX].map(Trouble::Ends)),
            "login" => p.troubles.push(Trouble::Login),
            "+open" => p.troubles.push(Trouble::Meanwhile(Act::Open)),
            "+undo" => p.troubles.push(Trouble::Meanwhile(Act::Undo)),
            "+delete" => p.troubles.push(Trouble::Meanwhile(Act::Delete)),
            "+connect" => p.troubles.push(Trouble::Meanwhile(Act::Connect)),
            "+B" => p.troubles.push(Trouble::Meanwhile(Act::New("B"))),
            "at-once" => p.at_once = true,
            "then" => p.first = std::mem::take(&mut p.acts),
            _ => {
                let (what, how) = word.split_once('=').unwrap_or_else(|| panic!("what is {word:?}?"));
                match what {
                    "cuts" => p.cuts = how.parse().unwrap(),
                    "trouble" => p.trouble = how.parse().unwrap(),
                    "after" => p.after = how.parse().unwrap(),
                    "most" => p.most = how.parse().unwrap(),
                    _ => {
                        let (side, service) = what.split_once('.').unwrap_or_else(|| panic!("what is {word:?}?"));
                        let service = match service {
                            "server" => SERVER,
                            "signal" => SIGNAL,
                            "whatsapp" => WHATSAPP,
                            "index" => INDEX,
                            _ => panic!("what is {word:?}?"),
                        };
                        let mood = p.moods.entry((service.into(), side.into())).or_insert(Mood::usual(side));
                        match how {
                            "end" => mood.does = Does::End,
                            "once" => mood.does = Does::EndOnce,
                            "brief" => mood.does = Does::Brief,
                            "hang" => mood.does = Does::Hang,
                            "late" => mood.does = Does::Answer { after: 100 },
                            "later" => mood.does = Does::Answer { after: 700 },
                            "older" => mood.version = 0,
                            // It takes long to send a message, or never does.
                            "slow" => mood.sends = Some(20),
                            "stuck" => mood.sends = None,
                            // It writes a format that only the newer ones open …
                            "renews" => mood.leaves = 1,
                            // … like this one.
                            "opens-0" => mood.opens = 0,
                            // It ends, and has made the data useless for all.
                            "breaks" => mood.leaves = BROKEN,
                            _ => panic!("what is {word:?}?"),
                        }
                    }
                }
            }
        }
    }
    for mood in p.moods.values_mut().filter(|m| m.leaves == BROKEN && m.does != Does::Hang) {
        mood.does = Does::End;
    }
    p
}

/// How a state came to be.
struct How {
    before: Option<Rc<How>>,
    way: Way,
}

fn ways(how: &Option<Rc<How>>) -> Vec<Way> {
    let (mut all, mut at) = (Vec::new(), how.as_ref());
    while let Some(h) = at {
        all.push(h.way);
        at = h.before.as_ref();
    }
    all.reverse();
    all
}

#[derive(Default)]
struct Seen {
    starts: usize,
    cuts: usize,
    states: usize,
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static NTH: AtomicUsize = AtomicUsize::new(0);
        let n = NTH.fetch_add(1, Relaxed);
        let top = std::env::temp_dir().canonicalize().unwrap().join(format!("corvy-every-move-{}-{n}", std::process::id()));
        std::fs::create_dir(&top).unwrap();
        Folder(top)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        mac::set(None);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// All ways a plan has, the short ones first. An error says how to get there.
fn every_way(plan: &Plan) -> Result<Seen, String> {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    here(|m| m.moods = Rc::new(plan.moods.clone()));
    let mut seen = Seen::default();
    // With how many cuts and troubles left it was seen, and whether it comes to rest.
    let mut known: HashMap<u64, Vec<(u32, u32)>> = HashMap::new();
    let mut rests: HashMap<u64, ()> = HashMap::new();
    let (mut state, mut how) = (first.clone(), None::<Rc<How>>);
    for way in plan.first.iter().map(|act| Way::calm(*act)) {
        state = go_on(&state, way, &mut Vec::new())?.0;
        how = Some(Rc::new(How { before: how, way }));
    }
    known.insert(key(&state), vec![(plan.cuts, plan.trouble)]);
    let mut next = VecDeque::from([(state, how, plan.cuts, plan.trouble)]);
    let fails = |how: &Option<Rc<How>>, last: Option<Way>, resting: bool, wrong: String| {
        let mut all = ways(how);
        all.extend(last);
        Err(tell(&first, &all, resting, &wrong))
    };
    while let Some((state, how, cuts, trouble)) = next.pop_front() {
        if seen.states >= plan.most {
            break;
        }
        seen.states += 1;
        let mut found = Vec::new();
        for &act in &plan.acts {
            let mut calm = 0;
            let kinds = if trouble > 0 { plan.troubles.as_slice() } else { &[] };
            // Without trouble first: that says how many steps there are.
            for kind in std::iter::once(None).chain(kinds.iter().copied().map(Some)) {
                for at in 0..=if kind.is_some() { calm } else { 0 } {
                    let with = kind.map(|k| (at, k));
                    here(|m| m.put(state.clone()));
                    let (_, ran) = mac::start(with, || go(act));
                    seen.starts += 1;
                    if kind.is_none() {
                        calm = ran.steps.len();
                    }
                    let cuts = if act == Act::Scripts { 0 } else { cuts };
                    let end = here(|m| m.now.clone()).unwrap();
                    let trouble = trouble - u32::from(kind.is_some());
                    let way = Way { act, trouble: with, end: End::Done, at_once: false };
                    if let Some(wrong) = ran.wrong {
                        return fails(&how, Some(way), false, wrong);
                    }
                    found.push((end, way, cuts, trouble));
                    if cuts > 0 {
                        for (n, after) in ran.after.into_iter().enumerate().skip(at.max(plan.after)) {
                            for end in [End::Crash(n + 1), End::Power(n + 1)] {
                                seen.cuts += 1;
                                found.push((after.clone(), Way { end, ..way }, cuts - 1, trouble));
                            }
                        }
                    }
                }
            }
        }
        for (end, way, cuts, trouble) in found {
            for at_once in [false, true].into_iter().take(1 + usize::from(plan.at_once)) {
                let way = Way { at_once, ..way };
                here(|m| m.put(end.clone()));
                if let Err(wrong) = rest_of(way.end, at_once) {
                    return fails(&how, Some(way), false, wrong);
                }
                let state = here(|m| m.now.clone()).unwrap();
                let left = known.entry(key(&state)).or_default();
                if left.iter().any(|(c, t)| *c >= cuts && *t >= trouble) {
                    continue;
                }
                left.push((cuts, trouble));
                let how = Some(Rc::new(How { before: how.clone(), way }));
                if here(|m| m.app()).unwrap().is_some() {
                    // Until one that is known to come to rest.
                    if at_once && let Err(wrong) = settle(false) {
                        return fails(&how, None, true, wrong);
                    }
                    let (mut at, mut on_the_way) = (here(|m| m.now.clone()).unwrap(), Vec::new());
                    while rests.insert(key(&at), ()).is_none() {
                        on_the_way.push(key(&at));
                        let (then, said) = match go_on(&at, Way::calm(Act::Open), &mut Vec::new()) {
                            Ok(went) => went,
                            Err(wrong) => return fails(&how, None, true, wrong),
                        };
                        seen.starts += 1;
                        let at_rest = key(&then) == key(&at);
                        if let Err(wrong) = here(|m| is_fine(m, &said.unwrap(), at_rest)).unwrap() {
                            return fails(&how, None, true, wrong);
                        }
                        if !at_rest && (on_the_way.contains(&key(&then)) || on_the_way.len() > 5) {
                            return fails(&how, None, true, "it never comes to rest".into());
                        }
                        at = then;
                    }
                }
                next.push_back((state, how, cuts, trouble));
            }
        }
    }
    Ok(seen)
}

/// The way once more, with everything that happens on it.
fn tell(first: &State, all: &[Way], resting: bool, wrong: &str) -> String {
    let mut told = Vec::new();
    let mut state = first.clone();
    let mut again = Ok(());
    for way in all {
        match go_on(&state, *way, &mut told) {
            Ok((then, _)) => state = then,
            Err(w) => {
                again = Err(w);
                break;
            }
        }
    }
    if again.is_ok() && resting {
        told.push("and then only the window:".into());
        again = rest(&state, &mut told);
    }
    format!("{all:?}\n{}\n=> {wrong}\n(once more: {again:?})", told.join("\n"))
}

// --- many ways, at random -----------------------------------------------------------

/// Numbers that look random and are the same each time (splitmix64).
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Case {
    moods: Vec<String>,
    ways: Vec<Way>,
}

fn case(dice: &mut Dice) -> Case {
    let mut moods = Vec::new();
    if dice.below(3) == 0 {
        // Neither side runs as a whole then, so the move stays open, and more can go wrong.
        moods.push("A.signal=breaks".to_string());
    }
    for _ in 0..dice.below(4) {
        let side = dice.one(&["A", "A", "B", "C", "old"]);
        let service = dice.one(&["server", "server", "signal", "whatsapp", "index"]);
        let does = dice.one(&["end", "once", "brief", "hang", "late", "later", "older", "renews", "breaks", "opens-0", "slow", "stuck"]);
        // The new ones open what the ones before have left, and only a new one can
        // leave something else.
        if (does == "opens-0" && side != "old") || (does == "renews" || does == "breaks") && (side == "old" || service == "index") {
            continue;
        }
        moods.push(format!("{side}.{service}={does}"));
    }
    let acts = [Act::Open, Act::Open, Act::Open, Act::Setup, Act::Undo, Act::Undo, Act::New("B"), Act::New("C"), Act::Beside("B"), Act::Connect, Act::Scripts, Act::Days, Act::Look, Act::Delete, Act::Gone];
    let mut ways = Vec::new();
    for _ in 0..1 + dice.below(6) {
        let act = dice.one(&acts);
        let at = dice.below(85);
        let trouble = match dice.below(12) {
            0 => Some(dice.one(&[Trouble::Full, Trouble::FullOnce, Trouble::NearlyFull, Trouble::Unmoved])),
            1 => Some(dice.one(&[Trouble::Forbidden, Trouble::Refused])),
            2 => Some(dice.one(&[Trouble::Deaf, Trouble::DeafOnce, Trouble::OddOnce])),
            3 => Some(Trouble::Ends(dice.one(&[SERVER, SIGNAL, WHATSAPP, INDEX]))),
            4 => Some(Trouble::Login),
            5 => Some(Trouble::Meanwhile(dice.one(&acts))),
            _ => None,
        };
        let n = 1 + dice.below(85);
        let end = dice.one(&[End::Done, End::Done, End::Crash(n), End::Power(n)]);
        let end = if act == Act::Scripts { End::Done } else { end };
        ways.push(Way { act, trouble: trouble.map(|t| (at, t)), end, at_once: dice.below(3) == 0 });
    }
    Case { moods, ways }
}

/// Goes this way from an installation of before, and then only opens the window.
fn follow(first: &State, case: &Case, told: &mut Vec<String>) -> Result<(), String> {
    here(|m| m.moods = Rc::new(plan(&case.moods.join(" ")).moods));
    let mut state = first.clone();
    for way in &case.ways {
        state = go_on(&state, *way, told)?.0;
        if here(|m| is_deleted(m)).unwrap() {
            break;
        }
    }
    if here(|m| m.app()).unwrap().is_none() {
        return Ok(());
    }
    told.push("and then only the window:".into());
    rest(&state, told)
}

/// The shortest one like it that goes wrong as well.
fn shorten(first: &State, mut case: Case) -> Case {
    loop {
        let mut less = Vec::new();
        for i in 0..case.ways.len() {
            let mut one = case.clone();
            one.ways.remove(i);
            less.push(one);
        }
        for i in 0..case.moods.len() {
            let mut one = case.clone();
            one.moods.remove(i);
            less.push(one);
        }
        for i in 0..case.ways.len() {
            let way = case.ways[i];
            let mut with = |new: Way| {
                if new != way {
                    let mut one = case.clone();
                    one.ways[i] = new;
                    less.push(one);
                }
            };
            with(Way { trouble: None, ..way });
            with(Way { end: End::Done, ..way });
            with(Way { at_once: false, ..way });
            if let End::Power(n) = way.end {
                with(Way { end: End::Crash(n), ..way });
            }
            for by in [40, 10, 3, 1] {
                if let Some((n, t)) = way.trouble && n >= by {
                    with(Way { trouble: Some((n - by, t)), ..way });
                }
                match way.end {
                    End::Crash(n) if n > by => with(Way { end: End::Crash(n - by), ..way }),
                    End::Power(n) if n > by => with(Way { end: End::Power(n - by), ..way }),
                    _ => {}
                }
            }
        }
        match less.into_iter().find(|one| follow(first, one, &mut Vec::new()).is_err()) {
            Some(shorter) => case = shorter,
            None => return case,
        }
    }
}

/// So many cases from this number on. An error is the shortest way to it.
fn at_random(from: u64, cases: u64) -> Result<(), String> {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    for seed in from..from + cases {
        let one = case(&mut Dice(seed.wrapping_mul(0x1234_5678_9abc_def1)));
        if follow(&first, &one, &mut Vec::new()).is_err() {
            let short = shorten(&first, one);
            let mut told = Vec::new();
            let wrong = follow(&first, &short, &mut told).expect_err("it went wrong before");
            return Err(format!("case {seed}: {}\n{:?}\n{}\n=> {wrong}", short.moods.join(" "), short.ways, told.join("\n")));
        }
    }
    Ok(())
}

/// `PLANS="open undo cuts=1 full; random 1 500" cargo test -p inbox moves_around -- --nocapture`
/// goes through other plans, and through cases at random: from which number, how many.
#[test]
fn moves_around() {
    let Ok(plans) = std::env::var("PLANS") else { return };
    let plans: Vec<&str> = plans.split([';', '\n']).map(str::trim).filter(|p| !p.is_empty()).collect();
    assert_eq!(all_ways(&plans), 0);
}

/// Goes through plans, some at a time. How many went wrong.
fn all_ways(plans: &[&str]) -> usize {
    let (next, failed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let at_a_time = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, plans.len().max(1));
    std::thread::scope(|t| {
        for _ in 0..at_a_time {
            t.spawn(|| {
                while let Some(words) = plans.get(next.fetch_add(1, Relaxed)) {
                    let start = std::time::Instant::now();
                    let went = match words.strip_prefix("random ").and_then(|w| w.split_once(' ')) {
                        Some((from, cases)) => at_random(from.parse().unwrap(), cases.parse().unwrap()).map(|()| String::new()),
                        None => every_way(&plan(words)).map(|s| format!(": {} starts, cut off at {} places, {} states", s.starts, s.cuts, s.states)),
                    };
                    match went {
                        Ok(seen) => println!("fine: {words}{seen}, {:.1?}", start.elapsed()),
                        Err(e) => {
                            println!("WRONG after {:.1?}: {words}: {e}\n", start.elapsed());
                            failed.fetch_add(1, Relaxed);
                        }
                    }
                }
            });
        }
    });
    failed.into_inner()
}

/// For the merge gate: ten seconds. The app is fine or not, and so are the programs from
/// before; and each start may be cut off after each step, or something gets in its way.
#[test]
fn every_order_of_the_move() {
    let plans = [
        "open undo cuts=1",
        // Signal doesn't go back any more, and another version of the app comes.
        "open B cuts=1 after=144 A.signal=breaks B.server=breaks",
        "open cuts=0 refused +delete",
        "random 1 100",
        "open undo cuts=0 A.server=end old.signal=end deaf-once",
        // The app's server makes the data useless, and more than two weeks go by.
        "open days cuts=1 after=60 A.server=breaks",
        "open cuts=0 login",
        "open B then open cuts=0 A.server=breaks B.server=breaks unmoved",
        // The server from before doesn't open what the new one has left.
        "open cuts=0 A.signal=end A.server=renews old.server=opens-0",
        // One bridge never sends what it has, another one takes long.
        "open connect undo setup B cuts=0 A.signal=stuck A.whatsapp=slow",
        // What the indexer does for each bridge is cut off, and somebody goes back.
        "open then look undo cuts=1",
        // Two updates while the move is open, and nobody opens the window.
        "open B C cuts=0 A.signal=breaks B.server=breaks C.server=breaks",
    ];
    assert_eq!(all_ways(&plans), 0);
}

/// Corvy slept longer than a moment between two looks at what a bridge still has to send,
/// and took that for a moment in which there was nothing.
#[test]
fn a_bridge_is_looked_at_once_more_before_it_ends() {
    goes_well("A.whatsapp=stuck", &[(Act::Open, &[]), (Act::New("B"), &[])]);
}

/// `launchctl` couldn't be started for a moment, and that counted as "doesn't run": the
/// bridge was ended without a word.
#[test]
fn a_bridge_nobody_can_ask_about_sends_what_it_has_too() {
    goes_well("", &[(Act::Open, &[("write agents/mautrix-whatsapp.plist.new", Comes(Trouble::DeafOnce))])]);
}

/// Signal's bridge had just ended, and came back while WhatsApp's was waited for. It got
/// new messages, and was ended without a word.
#[test]
fn a_bridge_that_comes_back_meanwhile_gets_nothing_new() {
    goes_well("A.whatsapp=stuck", &[(Act::Open, &[]), (Act::Delete, &[("", Comes(Trouble::Ends(SIGNAL)))])]);
}

/// Somebody had stopped Signal's bridge by hand, or it had just ended by itself. An update
/// waited until it ends, 20 seconds long, and no other bridge got anything meanwhile.
#[test]
fn a_bridge_that_does_not_run_holds_up_no_update() {
    for by_hand in [true, false] {
        let folder = Folder::new();
        from_scripts(&folder.0);
        mac::start(None, || go(Act::Open)).0.unwrap();
        settle(false).unwrap();
        let before = here(|m| {
            if by_hand {
                m.now.jobs.remove(SIGNAL);
            } else {
                m.ends(SIGNAL, true);
            }
            m.now.time
        });
        let ran = mac::start(None, start_the_next_app).1;
        let took = here(|m| m.now.time).unwrap() - before.unwrap();
        assert!(ran.steps.contains(&"end mautrix-whatsapp".into()) && ran.wrong.is_none(), "{:?}: {:?}", ran.steps, ran.wrong);
        assert!(took < Duration::from_secs(6), "stopped by hand: {by_hand}, {took:?}");
    }
}

/// The first versions of the app kept the configs as a whole, with the keys in them, and
/// their bridges didn't say what became of a message. Of those configs only the lines
/// stay, each bridge gets the new one, and there is a way back, whatever cuts that off.
#[test]
fn what_an_older_version_left_is_put_right() {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    let moved = go_on(&first, Way::calm(Act::Open), &mut Vec::new()).unwrap().0;
    let whole = |m: &Mac| m.below(&m.data("before-app")).into_iter().filter(|p| p.extension().is_some_and(|e| e == "config")).count();
    let older = here(|m| {
        m.put(moved);
        for (conf, before) in m.confs.clone().iter() {
            let of = conf.parent().unwrap().file_name().unwrap().to_str().unwrap();
            let service = if of == SERVER { SERVER.into() } else { bridge_service(of) };
            m.place(&m.data(&format!("before-app/{service}.lines")), None);
            m.have(m.data(&format!("before-app/{service}.config")), before);
            let now = m.text(conf).unwrap();
            m.have(conf.clone(), &now.replace(" message_status_events: true\n", " message_status_events: false\n"));
            m.place(&conf.with_file_name("status-events.json"), None);
        }
        assert_eq!(whole(m), 3);
        m.now.clone()
    })
    .unwrap();
    here(|m| m.put(older.clone()));
    let steps = mac::start(None, || go(Act::Look)).1.steps.len();
    for end in [End::Crash as fn(usize) -> End, End::Power] {
        for n in 0..=steps {
            let mut told = Vec::new();
            let goes = || {
                let mut state = go_on(&older, Way { end: end(n), ..Way::calm(Act::Look) }, &mut told)?.0;
                state = go_on(&state, Way::calm(Act::Look), &mut told)?.0;
                here(|m| {
                    assert_eq!(whole(m), 0);
                    configs_are_right(m, &record(m).unwrap(), true)
                })
                .unwrap()?;
                rest(&go_on(&state, Way::calm(Act::Undo), &mut told)?.0, &mut told)
            };
            let went: Result<(), String> = { goes }();
            went.unwrap_or_else(|wrong| panic!("{}\n=> {wrong}", told.join("\n")));
        }
    }
}

/// The made-up Mac itself: a whole takeover and the way back, with real files that are
/// what it thinks they are.
#[test]
fn the_made_up_mac_takes_over_and_goes_back() {
    let folder = Folder::new();
    let mut state = from_scripts(&folder.0);
    for (act, side) in [(Act::Open, "app"), (Act::Undo, "old"), (Act::Open, "old"), (Act::Setup, "app"), (Act::New("B"), "app"), (Act::Open, "app")] {
        let mut told = Vec::new();
        let (then, said) = go_on(&state, Way::calm(act), &mut told).unwrap();
        println!("{}", told.join("\n"));
        assert_eq!(said, Some(Ok(())));
        here(|m| {
            m.compare_with_disk();
            for s in wanted(m) {
                assert!(from(m, s) == Some(side) && runs(m, s), "{s} after {act:?}");
            }
        });
        state = then;
    }
    assert!(state.jobs.values().all(|j| &*j.side == "B"));
}

// --- the shortest ways to what went wrong once ----------------------------------------

enum Then {
    Comes(Trouble),
    ThePowerGoes,
    ItEnds,
    /// The next start comes a second after this one, before the indexer has looked.
    AtOnce,
}
use Then::{AtOnce, Comes, ItEnds, ThePowerGoes};

/// Goes this way: what is done, and what happens after which step. Then only the window
/// is opened. Nothing may go wrong on it.
fn goes_well(moods: &str, ways: &[(Act, &[(&str, Then)])]) {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    here(|m| m.moods = Rc::new(plan(moods).moods));
    let (mut state, mut told) = (first.clone(), Vec::new());
    for (act, then) in ways {
        let mut way = Way::calm(*act);
        for (after, what) in *then {
            here(|m| m.put(state.clone()));
            let (_, ran) = mac::start(way.trouble, || go(*act));
            let step = ran.steps.iter().position(|s| s == after).map(|n| n + 1);
            // Nothing: before the first.
            let n = step.or(after.is_empty().then_some(0)).unwrap_or_else(|| panic!("{act:?} has no step {after:?}: {:#?}", ran.steps));
            match what {
                Comes(trouble) => way.trouble = Some((n, *trouble)),
                ThePowerGoes => way.end = End::Power(n),
                ItEnds => way.end = End::Crash(n),
                AtOnce => way.at_once = true,
            }
        }
        match go_on(&state, way, &mut told) {
            Ok((then, _)) => state = then,
            Err(wrong) => panic!("{}\n=> {wrong}", told.join("\n")),
        }
    }
    if here(|m| m.app()).unwrap().is_some() && let Err(wrong) = rest(&state, &mut told) {
        panic!("{}\n=> {wrong}", told.join("\n"));
    }
}

/// `launchctl` couldn't be started for a moment, and that counted as "is gone": the
/// data was copied, or thrown away, while the server still wrote to it.
#[test]
fn a_service_nobody_can_ask_about_still_runs() {
    goes_well("", &[(Act::Open, &[("stop tuwunel", Comes(Trouble::DeafOnce))])]);
    // Or it said something else.
    goes_well("", &[(Act::Open, &[("stop tuwunel", Comes(Trouble::OddOnce))])]);
    goes_well("", &[(Act::Delete, &[("stop index", Comes(Trouble::Deaf))])]);
}

/// The disk was full when all had gone back, so nobody wrote that down. The next try
/// deleted what the way back needs, and the one after it stopped everything.
#[test]
fn a_way_back_that_is_not_written_down_is_not_gone_twice() {
    goes_well("", &[
        (Act::Open, &[]),
        (Act::Undo, &[("write before-app/stage.json.new", Comes(Trouble::Full))]),
        (Act::Setup, &[("start index", Comes(Trouble::Full))]),
    ]);
}

/// The app was replaced while it took over, and that failed: what the server of the
/// one before had answered counted for the new one.
#[test]
fn what_one_app_has_answered_does_not_count_for_the_next() {
    goes_well("A.whatsapp=end B.whatsapp=end", &[(Act::Open, &[("start index", Comes(Trouble::Meanwhile(Act::New("B"))))])]);
}

/// Once more, and the one from before came back. The answer of the server in between
/// counted for it.
#[test]
fn what_another_app_has_answered_does_not_count_either() {
    goes_well("B.server=later", &[
        (Act::New("B"), &[]),
        (Act::Open, &[("make before-app/stage.json.new", Comes(Trouble::Meanwhile(Act::New("C"))))]),
        (Act::New("B"), &[]),
    ]);
    goes_well("B.server=later", &[
        (Act::Open, &[("start tuwunel", ThePowerGoes)]),
        (Act::New("B"), &[]),
        (Act::Open, &[
            ("stop tuwunel", Comes(Trouble::Meanwhile(Act::New("C")))),
            ("move before-app/stage.json.new → before-app/stage.json", ThePowerGoes),
        ]),
        (Act::New("B"), &[]),
    ]);
}

/// The app went to the Trash while it took over: everything went on as before, but it
/// was written down that all had moved.
#[test]
fn nothing_has_moved_to_an_app_that_is_gone() {
    goes_well("", &[(Act::Open, &[("make login.lock", Comes(Trouble::Meanwhile(Act::Gone)))])]);
}

/// A network that came with the app rests while the programs from before run. It
/// stayed that way when the app took over again, also if the disk was full when all had
/// gone back and nobody wrote that down.
#[test]
fn a_network_that_rested_comes_back_with_the_app() {
    goes_well("", &[(Act::Open, &[]), (Act::Connect, &[]), (Act::Undo, &[]), (Act::Setup, &[])]);
    goes_well("", &[
        (Act::Open, &[]),
        (Act::Connect, &[]),
        (Act::Undo, &[("move before-app/stage.json.new → before-app/stage.json", ThePowerGoes)]),
        (Act::Setup, &[("write agents/index.plist.new", Comes(Trouble::FullOnce))]),
    ]);
}

/// The power went while the app took over once more, right after it had made its second
/// copy. The server from before ran again, and messages came. The next app gave its server
/// the data all the same, and kept the copy that lacked them.
#[test]
fn a_second_copy_is_made_anew_when_messages_have_come() {
    goes_well("A.signal=breaks B.server=breaks", &[
        (Act::Open, &[("move before-app/again/.half → before-app/again/tuwunel", ThePowerGoes)]),
        (Act::New("B"), &[]),
    ]);
}

/// It had stayed with an app whose Signal doesn't run. That went to the Trash, its services
/// with it, and the next version came. Its server got the data without a second copy.
#[test]
fn a_second_copy_is_made_also_when_the_app_was_gone() {
    goes_well("A.signal=breaks B.server=breaks", &[(Act::Open, &[]), (Act::Gone, &[]), (Act::New("B"), &[])]);
}

/// The second copy couldn't be made, or the power went meanwhile. The server started again
/// "as before", but by then it was that of the next version, and got the data all the same.
#[test]
fn no_other_server_gets_the_data_without_a_second_copy() {
    for (step, what) in [
        ("make before-app/again", Comes(Trouble::DeafOnce)),
        ("make before-app/again", Comes(Trouble::Full)),
        ("stop tuwunel", Comes(Trouble::Deaf)),
        ("copy tuwunel → before-app/again/.half", ThePowerGoes),
    ] {
        goes_well("B.server=breaks", &[(Act::Open, &[("start tuwunel", ThePowerGoes)]), (Act::New("B"), &[]), (Act::Open, &[(step, what)])]);
    }
}

/// The power went while the server from before got the copy. It ran with that, or with
/// what it had before, but nobody had told it about the bridges.
#[test]
fn no_server_runs_without_its_bridges() {
    for mood in ["A.server=breaks", "A.server=later old.server=end"] {
        for part in ["appservices", "tuwunel"] {
            let (goes, comes) = (format!("move {part} → before-app/replaced/1800000000/{part}"), format!("move before-app/data/{part} → {part}"));
            goes_well(mood, &[(Act::Open, &[(&goes, ThePowerGoes)])]);
            goes_well(mood, &[(Act::Open, &[(&comes, ThePowerGoes)])]);
        }
    }
}

/// The power went while the server from before got the copy: its store was set aside. The
/// app went to the Trash, and `inbox setup` of the scripts began with an empty one.
#[test]
fn nothing_starts_empty_when_the_app_is_gone() {
    goes_well("A.server=breaks", &[
        (Act::Open, &[("move tuwunel → before-app/replaced/1800000000/tuwunel", ThePowerGoes)]),
        (Act::Gone, &[]),
        (Act::Setup, &[]),
    ]);
}

/// "Going back" couldn't be written down, and the power went before the server from
/// before had got the copy. The next start took it for one of a server that had run
/// since, and wrote over it with what the app had left: all chats were gone.
#[test]
fn the_only_copy_stays_until_a_server_has_answered() {
    goes_well("A.server=breaks", &[(Act::Open, &[
        ("move agents/tuwunel.plist.new → agents/tuwunel.plist", Comes(Trouble::Unmoved)),
        ("make before-app/replaced", ThePowerGoes),
    ])]);
}

/// Slack was connected with the app, and then the scripts put the others back to their
/// programs. The next app couldn't take them over, and everything was to go on as before. But
/// Slack was stopped as well, and nobody said so.
#[test]
fn what_ran_from_an_app_before_goes_on() {
    let before = [(Act::Open, &[][..]), (Act::Connect, &[]), (Act::Scripts, &[])];
    goes_well("B.whatsapp=end", &[&before[..], &[(Act::New("B"), &[])]].concat());
    // Whoever goes back for good wants nothing from the app.
    goes_well("", &[&before[..], &[(Act::Open, &[("start mautrix-whatsapp", ThePowerGoes)]), (Act::Undo, &[])]].concat());
}

/// Everything ran from the app, then the scripts took it, and the next move was cut off while
/// it wrote down the way back. What it said was still that of the first move. So
/// `inbox setup --undo` went back to half of it: the index stopped for good, without a word.
#[test]
fn there_is_no_way_back_until_it_is_written_down() {
    goes_well("", &[
        (Act::Open, &[]),
        (Act::Scripts, &[]),
        (Act::Open, &[("move before-app/org.example.move.tuwunel.plist.new → before-app/org.example.move.tuwunel.plist", ItEnds)]),
        (Act::Undo, &[]),
    ]);
}

/// The app went to the Trash, and everything stopped after two minutes. When it was
/// there again, `inbox setup` started the server and the indexer, but no network that
/// had been running, and nobody said so.
#[test]
fn the_networks_come_back_when_the_app_was_gone() {
    goes_well("", &[(Act::Open, &[]), (Act::Gone, &[]), (Act::New("B"), &[]), (Act::Setup, &[])]);
}

/// And the disk was full for a moment when that started them. WhatsApp was missing then, and
/// the next start took it for one that was never there.
#[test]
fn a_network_that_could_not_start_is_not_forgotten() {
    goes_well("", &[(Act::Open, &[]), (Act::Gone, &[]), (Act::New("B"), &[]), (Act::Open, &[("start tuwunel", Comes(Trouble::FullOnce))])]);
}

/// The move wasn't done: Signal runs neither with the app nor as before. The next version
/// came, and nobody opened the window. The indexer saw it and ended everything, launchd
/// started the new server, and that made the data useless. There was no copy of the messages
/// since the move, and after two weeks none at all.
#[test]
fn the_indexer_gives_no_other_server_the_data() {
    let moods = "A.signal=breaks B.server=breaks";
    goes_well(moods, &[(Act::Open, &[]), (Act::New("B"), &[])]);
    goes_well(moods, &[(Act::Open, &[]), (Act::Days, &[]), (Act::New("B"), &[])]);
    // Or the Mac started again before somebody opened it.
    goes_well(moods, &[(Act::Open, &[]), (Act::New("B"), &[]), (Act::Open, &[("", ThePowerGoes)])]);
}

const ALL_BREAK: &str = "A.signal=breaks B.server=breaks C.server=breaks";

/// The window had begun with the next version and taken its server out of launchd's folder,
/// but found no room for the second copy. The indexer of the version before looked only after
/// that. It saw nothing to keep and ended the server, and launchd started the new one, which
/// has the same path.
#[test]
fn nor_after_the_window_found_no_room() {
    for what in [Trouble::Full, Trouble::FullOnce] {
        goes_well(ALL_BREAK, &[(Act::Open, &[]), (Act::New("B"), &[("", AtOnce)]), (Act::Open, &[("", Comes(what))])]);
    }
}

/// The same when Corvy was quit right after that file had gone.
#[test]
fn nor_after_the_window_was_cut_off() {
    for what in [ItEnds, ThePowerGoes] {
        goes_well(ALL_BREAK, &[(Act::Open, &[]), (Act::New("B"), &[("", AtOnce)]), (Act::Open, &[("delete agents/tuwunel.plist", what)])]);
    }
}

/// Or when two updates came, and nobody opened the window.
#[test]
fn nor_after_two_updates() {
    goes_well(ALL_BREAK, &[(Act::Open, &[]), (Act::New("B"), &[]), (Act::New("C"), &[])]);
}

/// Somebody took the server out of launchd by hand, or only its file, before the move was
/// done. An update then does neither more nor less than without that.
#[test]
fn a_server_taken_away_by_hand_comes_back_with_the_window() {
    for (job_too, moods) in [(false, "A.signal=breaks"), (true, "A.signal=breaks"), (false, "A.signal=breaks B.server=breaks"), (true, "A.signal=breaks B.server=breaks")] {
        let folder = Folder::new();
        let first = from_scripts(&folder.0);
        here(|m| m.moods = Rc::new(plan(moods).moods));
        let state = go_on(&first, Way::calm(Act::Open), &mut Vec::new()).unwrap().0;
        here(|m| {
            m.put(state);
            let file = m.root.join(format!("agents/{}.{SERVER}.plist", mac::LABELS));
            m.place(&file, None);
            if job_too {
                m.now.jobs.remove(SERVER);
            }
        });
        let state = here(|m| m.now.clone()).unwrap();
        let mut told = Vec::new();
        let state = go_on(&state, Way::calm(Act::New("B")), &mut told).unwrap().0;
        assert_eq!(here(|m| runs(m, SERVER)).unwrap(), !job_too, "{told:#?}");
        rest(&state, &mut told).unwrap_or_else(|wrong| panic!("{}\n=> {wrong}", told.join("\n")));
    }
}

/// The move wasn't done, and the next version lay in the other Applications folder. Its
/// server got the data without a second copy.
#[test]
fn an_app_beside_the_one_before_is_another_one() {
    for moods in ["A.signal=breaks B.server=breaks", "A.signal=breaks"] {
        goes_well(moods, &[(Act::Open, &[]), (Act::Beside("B"), &[])]);
        goes_well(moods, &[(Act::Open, &[("start mautrix-whatsapp", ThePowerGoes)]), (Act::Beside("B"), &[])]);
    }
}

/// Another version of the app took the place of the one that was taking over. What had
/// moved before ran on from the old one, and nobody looked whether it does from the new.
#[test]
fn what_moved_before_an_update_moves_once_more() {
    goes_well("B.whatsapp=hang", &[
        (Act::Open, &[("start mautrix-whatsapp", Comes(Trouble::Meanwhile(Act::New("B"))))]),
        (Act::Open, &[("", ThePowerGoes)]),
    ]);
    // Also if the one that was taking over came back after it, and WhatsApp ran on from the
    // one in between.
    goes_well("B.whatsapp=hang", &[
        (Act::Open, &[("start mautrix-whatsapp", ThePowerGoes)]),
        (Act::New("B"), &[]),
        (Act::Open, &[
            ("stop mautrix-whatsapp", Comes(Trouble::Meanwhile(Act::New("C")))),
            ("move before-app/stage.json.new → before-app/stage.json", ItEnds),
        ]),
        (Act::New("B"), &[]),
        (Act::Open, &[]),
        (Act::Open, &[("", ThePowerGoes)]),
    ]);
}

/// And it is said, whatever failed first because of that.
#[test]
fn an_app_that_is_gone_is_the_reason() {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    here(|m| m.put(first.clone()));
    let steps = mac::start(None, || go(Act::Open)).1.steps.len();
    let gone = "The app could not take over what runs on this Mac: Corvy isn't in the Applications folder any more. Everything goes on as before.";
    for n in 0..=steps {
        here(|m| m.put(first.clone()));
        let (said, ran) = mac::start(Some((n, Trouble::Meanwhile(Act::Gone))), || go(Act::Open));
        assert_eq!(ran.wrong, None);
        // Before it began, and while it writes down that all has moved, nothing fails.
        let none = n == 0 || n + 3 > steps;
        assert_eq!(said, if none { Ok(()) } else { Err(gone.into()) }, "after step {n} of {steps}");
    }
}

/// The app went to the Trash right before `bin/inbox` became a link to the one in it. It
/// became one to itself, and agents and scripts that call `inbox` found nothing there.
#[test]
fn the_link_never_leads_to_itself() {
    goes_well("", &[(Act::Open, &[("start index", Comes(Trouble::Meanwhile(Act::Gone)))])]);
}

/// The app went to the Trash, and another version came. The window started everything
/// with it, and didn't look whether Signal runs: it said so only the next time.
#[test]
fn a_new_version_is_looked_at_also_when_the_app_was_gone() {
    goes_well("B.signal=breaks", &[(Act::Open, &[]), (Act::Gone, &[]), (Act::New("B"), &[])]);
}

/// Somebody took Corvy off this Mac in the very moment in which a network was started for
/// a login. Its bridge ran on, without its data, and was still there after each login.
#[test]
fn no_network_starts_while_corvy_is_deleted() {
    goes_well("", &[(Act::Open, &[]), (Act::Delete, &[("delete agents/mautrix-whatsapp.plist", Comes(Trouble::Meanwhile(Act::Connect)))])]);
    goes_well("", &[(Act::Open, &[]), (Act::Connect, &[("make agents/mautrix-slack.plist.new", Comes(Trouble::Meanwhile(Act::Delete)))])]);
}

/// The copies wait for a server that has just started. One that ends again and again, or
/// hangs, kept the next version waiting for minutes before it began.
#[test]
fn a_server_that_does_not_come_is_not_waited_for_long() {
    for (mood, seconds) in [("B.server=end C.server=end", 30), ("B.server=hang C.server=hang", 130)] {
        let folder = Folder::new();
        let mut state = from_scripts(&folder.0);
        here(|m| m.moods = Rc::new(plan(mood).moods));
        // Each time cut off right after the server of this version has started.
        for (act, at) in [(Act::Open, "start tuwunel"), (Act::New("B"), ""), (Act::Open, "start tuwunel"), (Act::New("C"), "")] {
            here(|m| m.put(state.clone()));
            let n = mac::start(None, || go(act)).1.steps.iter().position(|s| s == at);
            let end = n.map_or(End::Done, |n| End::Crash(n + 1));
            state = go_on(&state, Way { end, ..Way::calm(act) }, &mut Vec::new()).unwrap().0;
        }
        let ran = mac::start(None, || go(Act::Open)).1;
        let stops = ran.steps.iter().position(|s| s == "stop tuwunel").unwrap();
        let took = ran.after[stops].time - state.time;
        assert!(took < Duration::from_secs(seconds), "{mood}: {took:?}");
    }
}

/// The move was done, and an update came whose server made the data useless. There is no way
/// back from that, and it was said that nothing is lost.
#[test]
fn nothing_is_lost_is_said_only_if_it_is_so() {
    goes_well("B.server=breaks", &[(Act::Open, &[]), (Act::New("B"), &[])]);
}

/// An update whose server made the data useless, two weeks after the move: the copy from
/// before went all the same, and it was the last that a server opens.
#[test]
fn the_copy_stays_after_two_weeks_if_no_server_answers() {
    goes_well("B.server=breaks", &[(Act::Open, &[]), (Act::New("B"), &[]), (Act::Days, &[])]);
}

/// The same with a server that answers, ends three seconds later, and begins again: one
/// answer in those was enough for the last copy that another one opens.
#[test]
fn a_server_that_answers_and_ends_does_not_run() {
    let moods = "old.server=opens-0 B.server=renews B.server=brief";
    goes_well(moods, &[(Act::Open, &[]), (Act::New("B"), &[]), (Act::Days, &[])]);
    // Before the move was done, it cost the second copy.
    for (new, open) in [(&[] as &[_], &[] as &[_]), (&[("", AtOnce)], &[]), (&[], &[("start tuwunel", ItEnds)])] {
        goes_well(&format!("{moods} A.signal=end old.signal=end"), &[(Act::Open, &[]), (Act::New("B"), new), (Act::Open, open)]);
    }
    // Nor does it count as one that has answered: then the app would be the better one.
    goes_well("A.server=brief old.signal=end", &[(Act::Open, &[])]);
    goes_well("A.signal=end B.server=brief old.signal=end", &[(Act::Open, &[]), (Act::New("B"), &[])]);
    goes_well("old.server=brief", &[(Act::Open, &[])]);
}

/// Somebody goes back, the programs from before don't run, and by then the app is another
/// one: what the server of the one before had answered doesn't count for that either.
#[test]
fn an_answer_does_not_count_on_the_way_back() {
    goes_well("old.signal=end B.server=end", &[(Act::Open, &[]), (Act::New("B"), &[]), (Act::Undo, &[("copy half of appservices", ThePowerGoes)])]);
}

/// Somebody quit Corvy while it made the copy from before: that had the list of the bridges,
/// and not the store. It counted as whole, and stayed so. The store went into the second
/// copy, which goes when the server answers, and no chat was left in the first.
#[test]
fn the_copy_from_before_has_everything() {
    for step in ["move before-app/data/.half → before-app/data/appservices", "copy half of tuwunel"] {
        goes_well("", &[(Act::Open, &[(step, ItEnds)])]);
        goes_well("B.server=breaks", &[(Act::Open, &[(step, ItEnds)]), (Act::Open, &[]), (Act::New("B"), &[])]);
    }
    // Or while the server from before got it.
    goes_well("A.server=breaks", &[(Act::Open, &[("move before-app/data/appservices → appservices", ThePowerGoes)]), (Act::New("B"), &[])]);
    // Nor does it go after two weeks if not all has moved yet.
    goes_well("", &[(Act::Open, &[("start mautrix-whatsapp", ThePowerGoes)]), (Act::Days, &[])]);
}

/// Everything had stayed with the app although not all of it ran, for two weeks. So the copy
/// from before went. When the rest ran after all, there was one again, of the networks and
/// from now, and it was said to have everything from before.
#[test]
fn no_new_copy_from_before_is_made_after_two_weeks() {
    goes_well("", &[
        (Act::Open, &[("start tuwunel", Comes(Trouble::Forbidden))]),
        (Act::Open, &[("", ThePowerGoes)]),
        (Act::Days, &[]),
    ]);
    // Nor when somebody wanted to go back then, and only the server did.
    goes_well("", &[
        (Act::Open, &[]),
        (Act::Days, &[]),
        (Act::Undo, &[("move agents/tuwunel.plist.new → agents/tuwunel.plist", Comes(Trouble::Deaf))]),
    ]);
}

/// The power went while an old copy was deleted. What is left of it is none.
#[test]
fn half_a_copy_is_none() {
    // The store couldn't go, and the list of the bridges went alone.
    goes_well("", &[
        (Act::Open, &[("move before-app/data/.half → before-app/data/tuwunel", ThePowerGoes)]),
        (Act::Open, &[("", Comes(Trouble::Unmoved))]),
    ]);
    for step in ["move before-app/data/tuwunel → before-app/.gone", "delete before-app/.gone/db/store-2"] {
        goes_well("", &[
            (Act::Open, &[("move before-app/data/.half → before-app/data/tuwunel", ThePowerGoes)]),
            (Act::Open, &[(step, ThePowerGoes)]),
        ]);
    }
}

/// The power went while the copy was deleted after two weeks. The rest goes the next time:
/// it holds chats.
#[test]
fn the_rest_of_a_copy_goes_as_well() {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    let mut state = go_on(&first, Way::calm(Act::Open), &mut Vec::new()).unwrap().0;
    state.days += 15;
    here(|m| m.put(state));
    let ran = mac::start(None, takeover::clear_old_copy).1;
    assert!(ran.steps.len() > 10, "{:?}", ran.steps);
    for after in ran.after {
        rest(&after, &mut Vec::new()).unwrap();
    }
}

/// There was no room for the second copy. The server had stopped for it and stood still, also
/// after a restart, and a newer version was to put that right.
#[test]
fn without_room_the_server_runs_on() {
    for moods in ["A.signal=breaks", ""] {
        let folder = Folder::new();
        let first = from_scripts(&folder.0);
        here(|m| m.moods = Rc::new(plan(moods).moods));
        here(|m| m.put(first.clone()));
        let steps = mac::start(None, || go(Act::Open)).1.steps;
        // All is with the app and not all of it runs, or the move was cut off.
        let end = if moods.is_empty() { End::Crash(steps.iter().position(|s| s == "start tuwunel").unwrap() + 1) } else { End::Done };
        let state = go_on(&first, Way { end, ..Way::calm(Act::Open) }, &mut Vec::new()).unwrap().0;
        for at_once in [true, false] {
            let next = go_on(&state, Way { at_once, ..Way::calm(Act::New("B")) }, &mut Vec::new()).unwrap().0;
            here(|m| m.put(next.clone()));
            let (said, ran) = mac::start(Some((0, Trouble::Full)), || go(Act::Open));
            assert_eq!(ran.wrong, None);
            assert!(said.unwrap_err().starts_with("the disk is nearly full (0 MB are free, it takes 1024). Nothing is lost. Make room, then open Corvy again"));
            assert!(!ran.steps.iter().any(|s| s.starts_with("stop ")), "{:#?}", ran.steps);
            assert!(here(|m| runs(m, SERVER) && from(m, SERVER).is_none()).unwrap());
            rest(&here(|m| m.now.clone()).unwrap(), &mut Vec::new()).unwrap();

            // Nor if it had begun with this very app, and was cut off before the copy.
            here(|m| m.put(next.clone()));
            let n = mac::start(None, || go(Act::Open)).1.steps.iter().position(|s| s == "stop tuwunel").unwrap();
            let begun = go_on(&next, Way { end: End::Crash(n), ..Way::calm(Act::Open) }, &mut Vec::new()).unwrap().0;
            here(|m| m.put(begun.clone()));
            let ran = mac::start(Some((0, Trouble::NearlyFull)), || go(Act::Open)).1;
            assert_eq!(ran.wrong, None);
            // If the programs from before still run, it goes back to them instead.
            assert!(moods.is_empty() || !ran.steps.iter().any(|s| s.starts_with("stop ")), "{:#?}", ran.steps);

            // Or it is full only when the copy is made.
            here(|m| m.put(next.clone()));
            let n = mac::start(None, || go(Act::Open)).1.steps.iter().position(|s| s == "stop tuwunel").unwrap() + 1;
            let (then, said) = go_on(&next, Way { trouble: Some((n, Trouble::Full)), ..Way::calm(Act::Open) }, &mut Vec::new()).unwrap();
            let said = said.unwrap().unwrap_err();
            assert!(said.contains("the disk is nearly full (0 MB are free, it takes 1024)"), "{said}");
            rest(&then, &mut Vec::new()).unwrap();
        }
    }
}

/// The server from before is to get the copy, and that fails halfway: everything is where
/// it was, right away and not only at the next start, and so is what was set aside the
/// last time. Whoever starts the scripts from before now finds no empty place.
#[test]
fn an_exchange_that_fails_changes_nothing() {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    here(|m| m.moods = Rc::new(plan("A.server=breaks B.server=breaks").moods));
    let mut told = Vec::new();
    let back = go_on(&first, Way::calm(Act::Open), &mut told).unwrap().0;
    let next = go_on(&back, Way::calm(Act::New("B")), &mut told).unwrap().0;
    let there = |p: &str| here(|m| m.text(&m.data(p))).unwrap();
    let aside = there("before-app/replaced/1800000000/tuwunel/db/store");
    assert!(aside.is_some());
    here(|m| m.put(next.clone()));
    let n = mac::start(None, || go(Act::Open)).1.steps.iter().position(|s| s.starts_with("move tuwunel → before-app/replaced/")).unwrap();
    here(|m| m.put(next));
    let ran = mac::start(Some((n + 1, Trouble::Unmoved)), || go(Act::Open)).1;
    assert_eq!(ran.wrong, None);
    for p in ["tuwunel/db/store", "tuwunel/tuwunel.toml", "appservices/signal.yaml"] {
        assert!(there(p).is_some(), "{p} is gone: {:#?}", ran.steps);
    }
    assert_eq!(there("before-app/replaced/1800000000/tuwunel/db/store"), aside);
}

/// The server from before takes longer than anybody waits. That is no reason to take its
/// data away from it: it may be at work on it, and would begin again with the copy.
#[test]
fn a_server_that_is_only_slow_keeps_its_data() {
    for mood in ["old.server=later", "old.server=hang"] {
        let folder = Folder::new();
        let first = from_scripts(&folder.0);
        here(|m| m.moods = Rc::new(plan(&format!("A.server=end {mood}")).moods));
        here(|m| m.put(first));
        let ran = mac::start(None, || go(Act::Open)).1;
        assert_eq!(ran.wrong, None);
        assert!(ran.steps.iter().any(|s| s == "copy tuwunel → before-app/data/.half"));
        assert!(!ran.steps.iter().any(|s| s.starts_with("move tuwunel →")), "{mood}: {:#?}", ran.steps);
    }
}

/// An earlier app has taken over, and that is done. A later one leaves it alone: only its
/// own programs start, in the same places. After two weeks the copy goes, whether the
/// window is opened or not, but not in the moment in which no server is up yet.
#[test]
fn a_later_app_leaves_a_finished_move_alone() {
    let folder = Folder::new();
    let first = from_scripts(&folder.0);
    let moved = go_on(&first, Way::calm(Act::Open), &mut Vec::new()).unwrap().0;
    let kept = || {
        here(|m| {
            let folders = [m.data("before-app"), m.root.join("agents"), m.data("bin")];
            let paths = folders.iter().flat_map(|f| m.below(f));
            paths.map(|p| format!("{} {:?}", p.display(), m.now.tree[&*p])).collect::<Vec<_>>()
        })
        .unwrap()
    };
    here(|m| m.put(moved.clone()));
    let before = kept();
    // As the first app that could take over has written it, and so it stands on people's Macs.
    let written = |m: &Mac| m.text(&m.data("before-app/stage.json")).unwrap();
    let at = here(|m| record(m).unwrap()["at"].as_i64().unwrap()).unwrap();
    assert_eq!(
        &*here(|m| written(m)).unwrap(),
        format!(
            "{{\n  \"stage\": \"moved\",\n  \"at\": {at},\n  \"version\": \"{}\",\n  \"asked\": false,\n  \"made\": [],\n  \"answered\": true,\n  \"only_on\": false\n}}",
            takes_for("A")
        )
    );

    let later = go_on(&moved, Way::calm(Act::New("B")), &mut Vec::new()).unwrap().0;
    assert!(later.jobs.values().all(|j| &*j.side == "B"));
    for days in [0, 13] {
        let state = State { days: later.days + days, ..later.clone() };
        here(|m| m.put(state.clone()));
        let (said, ran) = mac::start(None, || go(Act::Open));
        assert_eq!((said, ran.steps, ran.wrong), (Ok(()), vec![], None));
        assert_eq!(kept(), before);
    }

    let mut old = State { days: later.days + 15, ..later };
    // The Mac has just started.
    here(|m| {
        m.put(old.clone());
        m.power_cut();
        m.pass(Duration::ZERO);
        assert!(!m.does_answer(SERVER));
        old = m.now.clone();
    });
    let ran = mac::start(None, takeover::clear_old_copy).1;
    assert_eq!((ran.steps, ran.wrong), (vec![], None));
    assert_eq!(kept(), before);
    for window in [true, false] {
        here(|m| {
            m.put(old.clone());
            m.pass(Duration::from_secs(60));
        });
        let ran = mac::start(None, || if window { go(Act::Open).unwrap() } else { takeover::clear_old_copy() }).1;
        println!("{:?}", ran.steps);
        assert_eq!(ran.wrong, None);
        let (first, rest) = ran.steps.split_first().unwrap();
        assert_eq!(first, "move before-app/data → before-app/.gone");
        assert!(!rest.is_empty() && rest.iter().all(|s| s.starts_with("delete before-app/.gone")), "{rest:?}");
        let left: Vec<_> = before.iter().filter(|f| !f.contains("/before-app/data")).cloned().collect();
        assert_eq!(kept(), left);
        here(|m| is_fine(m, &Ok(()), true)).unwrap().unwrap();
    }
}
