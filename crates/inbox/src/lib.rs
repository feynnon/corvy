//! Corvy: index bridged chats from a local Matrix server and read them.
#![allow(clippy::type_complexity)]

pub mod bridged;
pub mod change;
pub mod cli;
pub mod config;
pub mod contacts;
pub mod door;
pub mod drafts;
pub mod files;
/// Reads any sound from memory. It is the code of `corvy-speech`, which has to do
/// without files for the same reason.
#[path = "../../speech/src"]
mod heard {
    pub mod ogg;
    pub mod sound;
}
pub mod kinds;
pub mod login;
pub mod map;
pub mod matrix;
mod moving;
mod network;
pub mod passing;
pub mod mcp;
pub mod moment;
pub mod note;
pub mod ocr;
pub mod outbox;
pub mod picture;
pub mod place;
pub mod programs;
pub mod query;
pub mod react;
mod renew;
pub mod settings;
pub mod setup;
pub mod sender;
pub mod shelf;
pub mod sokki;
pub mod sorter;
pub mod sound;
pub mod speech;
pub mod store;
pub mod sync;
pub mod terminal;
#[cfg(test)]
mod turns;
pub mod video;
pub mod voice;
/// Built on kqueue, and only the window needs it.
#[cfg(target_os = "macos")]
pub mod watch;

use serde_json::{json, Value};

use config::{AgentAccess, Owner, Settings};
use matrix::Client;
use store::Store;
use sync::Indexer;

/// Seconds after which the index counts as stale (the indexer long-polls for
/// 30 s, so a running one is never older than about that).
const STALE_AFTER: i64 = 120;

/// Runs one sync pass if no indexer has synced recently. Errors are ignored:
/// the caller then answers from what the index has.
pub fn ensure_fresh(owner: &Owner) {
    let path = config::index_path();
    let Ok(store) = Store::open(&path) else { return };
    let synced: i64 = store
        .get_state("synced_at")
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if jiff::Timestamp::now().as_second() - synced < STALE_AFTER {
        return;
    }
    let client = Client::new(&owner.homeserver, &owner.access_token);
    let ix = Indexer { store: &store, owner: owner.user_id.clone() };
    let _ = ix.round(&client, 0);
}

/// The accounts each bridge has, from its provisioning API. All bridges are
/// asked at once, so a slow one costs its own timeout only. One that comes
/// with the app but has never been needed isn't running.
pub fn accounts(owner: &Owner) -> Value {
    let ready = setup::ready_bridges();
    let answers = std::thread::scope(|s| {
        let asked: Vec<_> = ready
            .into_iter()
            .map(|(b, runs)| {
                let ask = move || match (runs, config::bridge_port(b), config::provisioning_secret(b)) {
                    (true, Some(port), Some(secret)) => account(port, &secret, &owner.user_id),
                    _ => json!({ "connected": false, "note": "never connected" }),
                };
                (b, s.spawn(ask))
            })
            .collect();
        asked
            .into_iter()
            .map(|(b, t)| (b.to_string(), t.join().unwrap_or(Value::Null)))
            .collect::<serde_json::Map<_, _>>()
    });
    Value::Object(answers)
}

fn account(port: u16, secret: &str, owner: &str) -> Value {
    let w = match matrix::bridge_whoami(port, secret, owner) {
        Ok(w) => w,
        // Not the same as logged out: it may be starting, or the Mac busy.
        Err(e) => return json!({ "connected": null, "note": e.to_string() }),
    };
    describe(&w)
}

/// What a bridge says about its logins. It keeps listing one that has ended
/// (the phone removed the device, the session ran out), so that doesn't count
/// as connected: no new messages arrive.
fn describe(whoami: &Value) -> Value {
    let logins: Vec<Value> = whoami["logins"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            json!({
                "name": l["name"],
                "state": l["state"]["state_event"],
                "error": l["state"]["error"],
            })
        })
        .collect();
    let ended = |l: &Value| matches!(l["state"].as_str(), Some("BAD_CREDENTIALS" | "LOGGED_OUT"));
    if logins.is_empty() {
        json!({ "connected": false, "note": "bridge running, no account logged in" })
    } else if logins.iter().all(ended) {
        json!({ "connected": false, "login_ended": true, "logins": logins,
                "note": "the login has ended and no new messages arrive; the user has to connect it again" })
    } else {
        json!({ "connected": true, "logins": logins })
    }
}

/// Networks whose login has ended since the last call. `state` holds the ones
/// already reported, so each is reported once; connecting again resets it.
pub fn newly_ended(accounts: &Value, store: &Store) -> anyhow::Result<Vec<String>> {
    let mut found = vec![];
    for (network, a) in accounts.as_object().into_iter().flatten() {
        let key = format!("login_ended:{network}");
        let reported = store.get_state(&key)?.as_deref() == Some("1");
        if a["login_ended"] == true && !reported {
            store.set_state(&key, "1")?;
            found.push(network.clone());
        } else if a["connected"] == true && reported {
            store.set_state(&key, "")?;
        }
    }
    Ok(found)
}

/// Checks the logins every five minutes and shows a macOS notification when
/// one has ended: the bridges only stop delivering, without a word.
pub fn watch_logins() {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(300));
        let Ok(owner) = Owner::load() else { continue };
        let ended = Store::open(&config::index_path()).and_then(|s| newly_ended(&accounts(&owner), &s));
        match ended {
            Ok(networks) => networks.iter().for_each(|n| notify_ended(n)),
            Err(e) => eprintln!("checking the logins failed: {e:#}"),
        }
    }
}

/// Whether the user can send on this network now; the error says why not.
/// A message that can't be sent gets a notice from the bridge. A reaction
/// doesn't when nobody is logged in: the bridge drops it without a word.
pub fn can_send(network: &str, owner: &Owner) -> anyhow::Result<()> {
    let (Some(port), Some(secret)) = (config::bridge_port(network), config::provisioning_secret(network)) else { return Ok(()) };
    let why = match matrix::bridge_whoami(port, &secret, &owner.user_id) {
        Ok(whoami) => cannot_send(&whoami),
        Err(_) => Some(("isn’t running right now", true)),
    };
    let Some((why, passes)) = why else { return Ok(()) };
    let why = format!("{} {why}", network_name(network));
    Err(if passes { matrix::Away(why).into() } else { matrix::LoggedOut(why).into() })
}

/// Why nothing goes out, and whether that passes by itself. A short break in the
/// connection is no reason: what is sent then goes out later.
fn cannot_send(whoami: &Value) -> Option<(&'static str, bool)> {
    let logins = whoami["logins"].as_array().map(Vec::as_slice).unwrap_or_default();
    let is = |l: &Value, states: &[&str]| l["state"]["state_event"].as_str().is_some_and(|s| states.contains(&s));
    if logins.iter().any(|l| !is(l, &["BAD_CREDENTIALS", "LOGGED_OUT", "CONNECTING"])) {
        None
    } else if logins.iter().any(|l| is(l, &["CONNECTING"])) {
        Some(("is still connecting", true))
    } else {
        Some(("is logged out. Connect it again first", false))
    }
}

/// What people call a network.
pub(crate) fn network_name(network: &str) -> &str {
    match network {
        "whatsapp" => "WhatsApp",
        "linkedin" => "LinkedIn",
        "facebook" => "Messenger",
        "instagram" => "Instagram",
        "signal" => "Signal",
        "telegram" => "Telegram",
        "slack" => "Slack",
        other => other,
    }
}

fn notify_ended(network: &str) {
    let name = network_name(network);
    eprintln!("the {network} login has ended");
    // The text goes in as arguments, never as part of the script.
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run a", "-e", "display notification (item 2 of a) with title (item 1 of a)", "-e", "end run"])
        .arg(format!("{name} is logged out"))
        .arg("New messages no longer arrive. Open Corvy and connect it again.")
        .output();
}

/// Does the next piece of work unless the user turned that kind off, or nobody
/// can tell because the file is broken. What is turned off stays undone, and
/// `inbox voice` or `inbox pictures` still do it.
fn unless_off(on: fn(&Settings) -> bool, next: impl FnOnce() -> anyhow::Result<bool>) -> anyhow::Result<bool> {
    if on(&Settings::load_strictly()?) { next() } else { Ok(false) }
}

/// Writes down voice messages as they arrive, and the ones already there.
pub fn write_down_voice_messages() {
    let wait = |s| std::thread::sleep(std::time::Duration::from_secs(s));
    loop {
        let began = std::time::Instant::now();
        // New ones first: their words matter more than their paragraphs.
        if Settings::load_strictly().is_ok_and(|s| !s.voice_text) {
            speech::forget_part(); // half of it is good for nothing
        }
        match unless_off(|s| s.voice_text, || get_ready(false).and_then(|()| Ok(transcribe_next(false)? || tidy_next()?))) {
            // A rest as long as the work was: there may be hundreds waiting.
            Ok(true) => std::thread::sleep(began.elapsed().min(std::time::Duration::from_secs(30))),
            Ok(false) => wait(5),
            Err(e) => {
                eprintln!("voice messages: {e:#}");
                wait(60);
            }
        }
    }
}

/// Does what is waiting now, then returns how many steps that took.
pub fn write_down_waiting() -> anyhow::Result<usize> {
    let mut n = 0;
    get_ready(true)?;
    while transcribe_next(true)? || tidy_next()? {
        n += 1;
    }
    Ok(n)
}

/// Whether the last check of a voice message by Claude gave nothing: the
/// settings say so, or the user would think it is checked.
const CLAUDE_FAILED: &str = "claude_failed";
pub(crate) fn claude_failed(store: &Store) -> bool {
    store.get_state(CLAUDE_FAILED).ok().flatten().is_some_and(|f| f == "1")
}

/// Makes one transcript readable. False if there is none to do now.
fn tidy_next() -> anyhow::Result<bool> {
    const ON_THIS_MAC: i64 = 1;
    const BY_CLAUDE: i64 = 2;
    let store = Store::open(&config::index_path())?;
    let now = || jiff::Timestamp::now().as_second();
    // Nobody knows what is kept from agents if the list is broken: then
    // nothing goes to Claude.
    let access = AgentAccess::load().ok().filter(|_| Settings::load().ask_claude);
    let t = loop {
        let Some(t) = store.next_untidied(access.as_ref(), now())? else { return Ok(false) };
        if t.by_claude || sokki::can_tidy_here() {
            break t;
        }
        // Sokki's language model may come later.
        store.tidy_later(&t.event_id, now() + 3600)?;
    };
    let (ask_claude, want) = (t.by_claude, if t.by_claude { BY_CLAUDE } else { ON_THIS_MAC });
    let Some(program) = sokki::tidier() else { return Ok(false) };
    if sokki::in_meeting() || !sokki::memory_free() {
        return Ok(false);
    }
    let people = store.people(&t.room_id, &Owner::load()?.user_id)?;
    let mut how = want;
    let mut done = sokki::tidy(&program, &t.raw, &people, ask_claude);
    if ask_claude && done.is_err() != claude_failed(&store) {
        store.set_state(CLAUDE_FAILED, if done.is_err() { "1" } else { "" })?;
        if done.is_ok() {
            store.check_again()?;
        }
    }
    if let (Err(e), true) = (&done, ask_claude && t.tidied == 0) {
        // Claude's limit, or no network: readable now, checked later.
        eprintln!("a transcript could not be checked by Claude: {e:#}");
        how = ON_THIS_MAC;
        done = sokki::tidy(&program, &t.raw, &people, false);
    }
    let as_wanted = done.is_ok() && how == want;
    match done {
        Ok((text, fixes)) => store.set_tidied(&t.event_id, &text, &fixes, how, now())?,
        Err(e) => eprintln!("a transcript could not be tidied: {e:#}"),
    }
    if !as_wanted {
        store.tidying_failed(&t.event_id, now())?;
    }
    Ok(true)
}

/// Who writes down what is said: Sokki if it is there, as its user chose how well and
/// how fast that goes, or Corvy itself.
enum Writer {
    Sokki(std::path::PathBuf),
    Corvy,
}

/// Those who are there, the first choice first.
fn writers() -> Vec<Writer> {
    let sokki = sokki::transcriber().map(Writer::Sokki);
    let corvy = (!sokki::chosen() && speech::ready()).then_some(Writer::Corvy);
    sokki.into_iter().chain(corvy).collect()
}

/// So long one that could write down nothing at all is left alone.
const REST: i64 = 900;

impl Writer {
    /// Where it is noted when it could write down nothing at all, not even a sound
    /// made to try it, and which version that was. Empty once it can.
    fn failed_at(&self) -> &'static str {
        match self {
            Writer::Sokki(_) => "sokki_failed",
            Writer::Corvy => "speech_failed",
        }
    }

    fn version(&self) -> String {
        match self {
            Writer::Sokki(program) => sokki::version(program).unwrap_or_default(),
            Writer::Corvy => speech::version(),
        }
    }

    fn note_failed(&self, store: &Store) -> anyhow::Result<()> {
        store.set_state(self.failed_at(), &format!("{} {}", jiff::Timestamp::now().as_second(), self.version()))
    }

    fn note_works(&self, store: &Store) -> anyhow::Result<()> {
        if self.failed(store) { store.set_state(self.failed_at(), "") } else { Ok(()) }
    }

    fn failed(&self, store: &Store) -> bool {
        store.get_state(self.failed_at()).ok().flatten().is_some_and(|f| !f.is_empty())
    }

    /// Whether to leave it alone for now. Another version is tried at once.
    fn rests(&self, store: &Store, now: i64) -> anyhow::Result<bool> {
        let noted = store.get_state(self.failed_at())?.unwrap_or_default();
        Ok(noted.split_once(' ').is_some_and(|(at, which)| {
            which == self.version() && at.parse().is_ok_and(|at: i64| (0..REST).contains(&(now - at)))
        }))
    }

    /// What is said in a sound; nothing if there are no words in it.
    fn write_down(&self, sound: &[u8]) -> anyhow::Result<String> {
        match self {
            Writer::Sokki(program) => as_file(sound, |file| sokki::transcribe(program, file, sokki::TIMEOUT)),
            Writer::Corvy => speech::transcribe(sound, sokki::TIMEOUT, false),
        }
    }

    /// Whether it can write down anything at all now. The error says what is missing.
    fn works(&self) -> anyhow::Result<()> {
        // Sokki makes a much larger file of each message first.
        let free = setup::free_space(&config::data_dir());
        anyhow::ensure!(free.is_none_or(|f| f >= 1 << 30), "the disk is full");
        match self {
            Writer::Sokki(program) => as_file(sokki::TONE, |tone| sokki::check(program, tone)),
            Writer::Corvy => speech::transcribe(sokki::TONE, sokki::PATIENCE, false).map(drop).inspect_err(|_| {
                if speech::forget_if_broken() {
                    eprintln!("the speech model on this Mac was broken, so it is loaded again");
                }
            }),
        }
    }
}

/// What is said in a sound the user has, by the first one who can write it down.
/// Loads the speech model if that is what is missing, and not the sound's fault.
pub fn write_down(sound: &[u8]) -> anyhow::Result<String> {
    anyhow::ensure!(kinds::is_sound(sound), "that is no sound Corvy knows: Ogg, MP3, AAC, MP4, WAV or WebM");
    let (mut why, mut able) = (anyhow::anyhow!("nobody on this Mac can write down what is said"), false);
    for writer in writers() {
        match writer.write_down(sound) {
            Ok(text) => return Ok(text),
            Err(e) => (why, able) = (e, able || writer.works().is_ok()),
        }
    }
    if able || sokki::chosen() || speech::loading().is_none() {
        return Err(why);
    }
    let store = Store::open(&config::index_path())?;
    load_now(&store, false)?;
    speech::transcribe(sound, sokki::TIMEOUT, true)
}

/// Loads the speech model because the user says so, over whatever network this is, and
/// also if Sokki is there.
pub fn load_speech_model_now() -> anyhow::Result<()> {
    anyhow::ensure!(speech::program().is_some(), "the program that writes speech down is missing");
    load_now(&Store::open(&config::index_path())?, true)
}

/// Whether half a gigabyte may be loaded that the user didn't ask for in so many words.
fn may_load(store: &Store) -> anyhow::Result<()> {
    if !network::metered() {
        return Ok(());
    }
    note(store, METERED)?;
    anyhow::bail!("{OVER_A_PHONE}")
}

const OVER_A_PHONE: &str = "this takes a speech model, 550 MB, and the network is a phone’s or saves data. `corvy voice --load` loads it all the same";

/// Loads it while somebody waits for it. `whatever_network`: they know what it takes.
fn load_now(store: &Store, whatever_network: bool) -> anyhow::Result<()> {
    let off = "“Write down voice messages” is turned off, so what it takes to understand speech isn’t loaded. `corvy settings voice-text on` turns it on";
    anyhow::ensure!(Settings::load().voice_text, "{off}");
    let Some((have, all)) = speech::loading() else { return Ok(()) };
    if !whatever_network {
        may_load(store)?;
    }
    eprintln!("Loading what it takes to understand speech, once: {} MB…", speech::megabytes(all));
    match load_speech_model(store, whatever_network, || Settings::load().voice_text)? {
        speech::Loaded::Yes => Ok(()),
        speech::Loaded::Stopped if Settings::load().voice_text => anyhow::bail!("{OVER_A_PHONE}"),
        speech::Loaded::Stopped => anyhow::bail!("{off}"),
        speech::Loaded::Elsewhere => anyhow::bail!("it is being loaded already, {} of {} MB are here. Try again once it is there", have / 1_000_000, speech::megabytes(all)),
    }
}

/// Those who could write down at once what the user dictates. Sokki would wait for the
/// end of its meeting.
fn at_once() -> Vec<Writer> {
    let busy = !sokki::chosen() && sokki::in_meeting();
    writers().into_iter().filter(|w| !busy || matches!(w, Writer::Corvy)).collect()
}

/// Why nothing can be dictated now.
#[derive(Debug, PartialEq)]
pub enum NoDictation {
    /// The speech model isn't here, and isn't loaded either: `voice-text` is off.
    Off,
    /// As a sentence for the user.
    Because(String),
}

/// Whether what the user dictates now can be written down. Asked before anyone listens:
/// nobody should speak for nothing.
pub fn can_dictate(store: &Store) -> Result<(), NoDictation> {
    if !at_once().is_empty() {
        return Ok(());
    }
    let because = |why: String| Err(NoDictation::Because(why));
    if !writers().is_empty() {
        return because("Sokki is busy with a meeting and can’t write down anything else until that is done. Dictate again then.".into());
    }
    match speech::loading().filter(|_| !sokki::chosen()) {
        None => because("Nobody on this Mac can write down what is said.".into()),
        Some(_) if !Settings::load().voice_text => Err(NoDictation::Off),
        Some(_) if !speech::fits() => because("Dictating needs a speech model, and the disk is too full for it. Corvy tries again every 15 minutes.".into()),
        Some(_) if paused(store) == Some(Pause::Metered) => because("You can’t dictate yet: it takes a speech model of 550 MB, too much for a phone’s hotspot or Low Data Mode. Corvy loads it by itself on the next Wi-Fi.".into()),
        Some(_) if paused(store).is_some() => because("Dictating needs a speech model, and it couldn’t be loaded from GitHub. Corvy tries again every 15 minutes and goes on where it stopped.".into()),
        Some((have, all)) => because(format!("Corvy is still loading what it takes to understand speech: {} of {} MB are here. Dictate once it is.", have / 1_000_000, speech::megabytes(all))),
    }
}

/// What the user dictated into this file, by the first one who can write it down at
/// once; nothing if there are no words in it. They wait for it, so nobody is waited for.
pub fn write_down_dictated(sound: &std::path::Path) -> Result<String, NoDictation> {
    // A second of a recording has 96,000 bytes. An old Intel Mac needs half as long as it lasts.
    let longest = std::time::Duration::from_secs(60 + std::fs::metadata(sound).map_or(0, |m| m.len()) / 96_000 * 2);
    let writers = at_once();
    if writers.is_empty() {
        can_dictate(&Store::open_read(&config::index_path()).map_err(|e| NoDictation::Because(format!("{e:#}")))?)?;
    }
    let (mut why, mut failed) = ("Nobody on this Mac can write it down right now.", Vec::new());
    for writer in writers {
        let (words, who) = match &writer {
            Writer::Sokki(program) => (sokki::transcribe(program, sound, longest), "Sokki couldn’t write it down. Open Sokki to see whether it needs an update or is still loading something."),
            Writer::Corvy => (std::fs::read(sound).map_err(Into::into).and_then(|sound| speech::transcribe(&sound, longest, true)), "It couldn’t be written down."),
        };
        match words {
            Ok(words) => {
                look_into(failed, Some(writer));
                return Ok(words);
            }
            Err(e) => {
                eprintln!("what was dictated could not be written down: {e:#}");
                why = who;
                failed.push(writer);
            }
        }
    }
    look_into(failed, None);
    Err(NoDictation::Because(why.into()))
}

/// Notes who of them can write down nothing at all, for then Corvy gets ready to do it
/// itself, and whether the one who did it is well again. That may take minutes, so
/// nobody waits for it: neither who dictated nor what they dictate next.
fn look_into(failed: Vec<Writer>, able: Option<Writer>) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    std::thread::spawn(move || -> anyhow::Result<()> {
        let Ok(_one) = ONE.try_lock() else { return Ok(()) };
        let store = Store::open(&config::index_path())?;
        for writer in failed.iter().filter(|w| w.works().is_err()) {
            writer.note_failed(&store)?;
        }
        able.map_or(Ok(()), |writer| writer.note_works(&store))
    });
}

/// Whether what is said can be written down on this Mac.
pub(crate) enum Speech {
    Works,
    /// The speech model is still on its way: how much is here, and how large it is.
    Loading(u64, u64, Option<Pause>),
    /// Somebody is there, but could write down nothing the last time.
    Stuck,
    Nobody,
}

pub(crate) fn speech(store: &Store) -> Speech {
    let writers = writers();
    if writers.iter().any(|w| !w.failed(store)) {
        return Speech::Works;
    }
    match speech::loading().filter(|_| !sokki::chosen()) {
        Some((have, all)) => Speech::Loading(have, all, paused(store)),
        None if writers.is_empty() => Speech::Nobody,
        None => Speech::Stuck,
    }
}

/// Why the speech model isn't being loaded right now, though it is missing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Pause {
    Failed,
    /// It would come over a phone's network, or one that saves data.
    Metered,
}

/// When the speech model couldn't be loaded, and why, or `METERED`. Empty once it could.
const LOADING_FAILED: &str = "speech_model_failed";
const METERED: &str = "metered";

fn noted(store: &Store) -> String {
    store.get_state(LOADING_FAILED).ok().flatten().unwrap_or_default()
}

/// Only what is new is written: whoever watches the index looks at each change.
fn note(store: &Store, what: &str) -> anyhow::Result<()> {
    if noted(store) != what { store.set_state(LOADING_FAILED, what) } else { Ok(()) }
}

fn paused(store: &Store) -> Option<Pause> {
    match noted(store).as_str() {
        "" => None,
        METERED => Some(Pause::Metered),
        _ => Some(Pause::Failed),
    }
}

/// Loads the speech model if nobody else writes voice messages down: as soon as there
/// are chats, so it is there when the first voice message comes. `asked`: at once, also
/// if it failed a moment ago. What goes wrong only matters if nobody else is there.
fn get_ready(asked: bool) -> anyhow::Result<()> {
    let store = Store::open(&config::index_path())?;
    let missing = |store: &Store| matches!(speech(store), Speech::Loading(..));
    if !missing(&store) || !store.has_chats()? {
        return Ok(());
    }
    let done = if asked {
        load_now(&store, false)
    } else {
        let now = jiff::Timestamp::now().as_second();
        let lately = noted(&store).split_once(' ').and_then(|(at, _)| at.parse().ok()).is_some_and(|at: i64| (0..REST).contains(&(now - at)));
        if lately || may_load(&store).is_err() {
            return Ok(());
        }
        // Until Sokki can do it, or it is turned off.
        load_speech_model(&store, false, || Settings::load().voice_text && missing(&store)).map(drop)
    };
    match done {
        Err(e) if !writers().is_empty() => {
            eprintln!("{e:#}");
            Ok(())
        }
        done => done,
    }
}

/// Loads it, and notes how that went. It takes minutes: meanwhile the Mac may come to
/// another network, or nobody wants it any more.
fn load_speech_model(store: &Store, whatever_network: bool, wanted: impl Fn() -> bool) -> anyhow::Result<speech::Loaded> {
    if paused(store) == Some(Pause::Metered) {
        note(store, "")?;
    }
    let done = speech::load(|| wanted() && (whatever_network || !network::metered()));
    match &done {
        Ok(speech::Loaded::Yes) => {
            note(store, "")?;
            // The one before may have been broken.
            store.set_state(Writer::Corvy.failed_at(), "")?;
        }
        Ok(speech::Loaded::Stopped) => note(store, if wanted() { METERED } else { "" })?,
        Ok(speech::Loaded::Elsewhere) => {}
        Err(e) => note(store, &format!("{} {e:#}", jiff::Timestamp::now().as_second()))?,
    }
    done.map_err(|e| e.context("the speech model could not be loaded"))
}

/// Gives a sound to `work` as a file only the user can read, and deletes it. Each has a
/// name of its own: `inbox voice` by hand must not get what the service works on.
fn as_file<T>(sound: &[u8], work: impl FnOnce(&std::path::Path) -> anyhow::Result<T>) -> anyhow::Result<T> {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // If Corvy ends in the middle, macOS clears it away there.
    let file = std::env::temp_dir().join(format!("corvy-voice-{}-{n}", std::process::id()));
    let done = write_private(&file, sound).map_err(Into::into).and_then(|()| work(&file));
    let _ = std::fs::remove_file(&file);
    done
}

/// The file behind a message. The outer error: the server isn't well, so
/// everything waits. The inner one: it is, and only can't give this file.
fn fetch(client: &Client, url: &str) -> anyhow::Result<anyhow::Result<Vec<u8>>> {
    match client.download(url) {
        Err(e) if client.push_rules().is_err() => Err(e),
        file => Ok(file),
    }
}

/// Transcribes one voice message. False if there is none to do now. `asked`:
/// the user wants it done at once, or to hear why it can't be.
fn transcribe_next(asked: bool) -> anyhow::Result<bool> {
    let store = Store::open(&config::index_path())?;
    store.forget_old_tries()?;
    let now = || jiff::Timestamp::now().as_second();
    let Some((id, url)) = store.next_voice_message(now())? else { return Ok(false) };
    let writers = writers();
    let mut awake = Vec::new();
    for w in &writers {
        if !w.rests(&store, now())? {
            awake.push(w);
        }
    }
    let Some(&writer) = awake.first().or(writers.first().as_ref().filter(|_| asked)) else { return Ok(false) };
    // Sokki would wait for the end of its meeting; so no message counts as
    // failed because of a long one. And both need the same chip.
    if sokki::in_meeting() {
        return Ok(false);
    }
    let owner = Owner::load()?;
    let text = match fetch(&Client::new(&owner.homeserver, &owner.access_token), &url)? {
        Ok(sound) if kinds::is_sound(&sound) => writer.write_down(&sound).and_then(|text| {
            anyhow::ensure!(!text.is_empty(), "no speech found");
            Ok(text)
        }),
        Ok(_) => Err(anyhow::anyhow!("not a sound file")),
        Err(e) => Err(e),
    };
    let text = text.map_err(|e| format!("{e:#}"));
    if let Err(why) = &text {
        eprintln!("a voice message could not be transcribed: {why}");
        if let Err(missing) = writer.works() {
            store.voice_message_waits(&id, why, now())?;
            writer.note_failed(&store)?;
            // The next one may do it.
            if awake.len() > 1 {
                eprintln!("Sokki can write nothing down now: {missing:#}");
                return Ok(true);
            }
            let missing = missing.context("no voice message can be written down now");
            if asked {
                return Err(missing);
            }
            eprintln!("{missing:#}");
            return Ok(false);
        }
    }
    store.set_transcript(&id, text.as_deref().map_err(String::as_str), now())?;
    writer.note_works(&store)?;
    Ok(true)
}

/// Whether pictures can be read here. If not they wait: none is ever opened
/// without the sandbox.
fn can_read_pictures() -> anyhow::Result<()> {
    if cfg!(target_os = "macos") { ocr::check(&std::env::current_exe()?) } else { Ok(()) }
}

/// Reads the text in pictures as they arrive, and in the ones already there.
pub fn read_pictures() {
    let wait = |s| std::thread::sleep(std::time::Duration::from_secs(s));
    loop {
        while let Err(e) = can_read_pictures() {
            eprintln!("pictures are not read: {e:#}");
            wait(3600);
        }
        let e = loop {
            match unless_off(|s| s.picture_text, read_next_picture) {
                // Half a second of work each: leaves room for everything else.
                Ok(true) => std::thread::sleep(std::time::Duration::from_millis(300)),
                Ok(false) => wait(5),
                Err(e) => break e,
            }
        };
        eprintln!("pictures: {e:#}");
        wait(60);
    }
}

/// Reads the pictures that are waiting now, then returns how many.
pub fn read_waiting_pictures() -> anyhow::Result<usize> {
    can_read_pictures()?;
    let mut n = 0;
    while read_next_picture()? {
        n += 1;
    }
    Ok(n)
}

/// Reads one picture. False if there is none to do now.
fn read_next_picture() -> anyhow::Result<bool> {
    if !cfg!(target_os = "macos") {
        return Ok(false);
    }
    let store = Store::open(&config::index_path())?;
    store.forget_old_tries()?;
    let now = || jiff::Timestamp::now().as_second();
    let Some((id, url)) = store.next_picture(now())? else { return Ok(false) };
    let me = std::env::current_exe()?;
    let owner = Owner::load()?;
    let text = fetch(&Client::new(&owner.homeserver, &owner.access_token), &url)?.and_then(|picture| ocr::text_in(&me, &picture));
    if text.is_err() {
        // If none can be read now, this one isn't to blame.
        can_read_pictures()?;
    }
    match text {
        Ok(t) => store.set_picture_text(&id, Ok(&t), now())?,
        Err(e) => {
            eprintln!("a picture could not be read: {e:#}");
            store.set_picture_text(&id, Err(&format!("{e:#}")), now())?;
        }
    }
    Ok(true)
}

/// Writes a file only the user can read.
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(path);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(bytes)
}

/// Sorts chats that turned up since the last look into work and private. Once
/// an hour, because each time loads a language model for a few seconds.
pub fn sort_new_chats() {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
        if sokki::Model::installed().is_none() || sokki::in_meeting() || !sokki::memory_free() {
            continue;
        }
        let Ok(owner) = Owner::load() else { continue };
        match sort_if_on(&owner.user_id) {
            Ok((0, 0)) => {}
            Ok((work, private)) => eprintln!("sorted new chats: {work} work, {private} private"),
            Err(e) => eprintln!("sorting new chats failed: {e:#}"),
        }
    }
}

/// A part of them, as a new account brings hundreds. Stops when the user turns
/// it off. How many went to work and to private.
pub fn sort_if_on(owner: &str) -> anyhow::Result<(usize, usize)> {
    let on = || Settings::load().sort_chats;
    if on() { sorter::sort(owner, 100, |_, _| on()) } else { Ok((0, 0)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_login_nothing_can_be_sent() {
        let whoami = |states: &[&str]| json!({ "logins": states.iter().map(|s| json!({ "state": { "state_event": s } })).collect::<Vec<_>>() });
        for fine in [&["CONNECTED"][..], &["TRANSIENT_DISCONNECT"], &["LOGGED_OUT", "CONNECTED"], &["SOMETHING_NEW"]] {
            assert_eq!(cannot_send(&whoami(fine)), None, "{fine:?}");
        }
        for out in [&[][..], &["LOGGED_OUT"], &["BAD_CREDENTIALS"]] {
            assert!(cannot_send(&whoami(out)).is_some_and(|(why, passes)| why.contains("logged out") && !passes), "{out:?}");
        }
        assert_eq!(cannot_send(&whoami(&["CONNECTING"])), Some(("is still connecting", true)));
        assert!(cannot_send(&Value::Null).is_some());
    }

    #[test]
    fn an_ended_login_is_not_connected_and_reported_once() {
        let whoami = |state: &str| json!({ "logins": [{ "name": "x", "state": { "state_event": state } }] });
        assert_eq!(describe(&whoami("CONNECTED"))["connected"], true);
        assert_eq!(describe(&whoami("TRANSIENT_DISCONNECT"))["connected"], true);
        assert_eq!(describe(&json!({ "logins": [] }))["login_ended"], Value::Null);
        for s in ["BAD_CREDENTIALS", "LOGGED_OUT"] {
            assert_eq!(describe(&whoami(s))["connected"], false);
        }

        let dir = std::env::temp_dir().join(format!("local-inbox-ended-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("index.sqlite")).unwrap();
        let ended = json!({ "whatsapp": describe(&whoami("BAD_CREDENTIALS")), "signal": { "connected": null } });
        let fine = json!({ "whatsapp": describe(&whoami("CONNECTED")) });
        assert_eq!(newly_ended(&fine, &store).unwrap(), Vec::<String>::new());
        assert_eq!(newly_ended(&ended, &store).unwrap(), ["whatsapp"]);
        assert_eq!(newly_ended(&ended, &store).unwrap(), Vec::<String>::new());
        newly_ended(&fine, &store).unwrap();
        assert_eq!(newly_ended(&ended, &store).unwrap(), ["whatsapp"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
