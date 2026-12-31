//! Speech recognition and a language model that run on this Mac, borrowed from
//! Sokki (https://sokki.org) if it is installed. Without it, Corvy writes voice
//! messages down itself (`speech.rs`), but nothing tidies them or sorts new chats.
//!
//! LOCAL_INBOX_TRANSCRIBER: another program, called as `PROGRAM transcribe
//! FILE`, that prints the text, and nothing for a sound without words. It fails
//! (exit code) only if it can't do its work. If its `help` names `cleanup`,
//! transcripts also go through `PROGRAM cleanup --json --local` (stdin to stdout).
//! LOCAL_INBOX_LLAMA_SERVER and LOCAL_INBOX_MODEL: another llama-server and
//! GGUF model.

use crate::store::{Fix, FixState};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Where Sokki is. `LOCAL_INBOX_SOKKI`: somewhere else, for tests.
fn app() -> PathBuf {
    crate::config::moved("LOCAL_INBOX_SOKKI").unwrap_or_else(|| "/Applications/Sokki.app".into())
}

/// The programs that come with it.
fn parts() -> PathBuf {
    app().join("Contents/Resources/resources")
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn sokki_data() -> PathBuf {
    home().join("Library/Application Support/org.sokki.app")
}

/// The path in `var`, else the first of `usual` that exists.
fn find(var: &str, usual: &[PathBuf]) -> Option<PathBuf> {
    match std::env::var_os(var) {
        Some(p) => Some(PathBuf::from(p)).filter(|p| p.is_file()),
        None => usual.iter().find(|p| p.is_file()).cloned(),
    }
}

pub fn transcriber() -> Option<PathBuf> {
    find(
        "LOCAL_INBOX_TRANSCRIBER",
        &[parts().join("bin/sokki"), home().join(".local/bin/sokki")],
    )
}

/// Whether the user named a program to write speech down with. Then no other does.
pub fn chosen() -> bool {
    std::env::var_os("LOCAL_INBOX_TRANSCRIBER").is_some()
}

/// Whether Sokki is on this Mac at all, however old.
pub fn app_there() -> bool {
    transcriber().is_some() || app().exists()
}

/// Whether Sokki is recording or processing a meeting. Heavy work waits then:
/// both need the same chip. Of a Sokki that is gone, a meeting may stay there forever.
pub fn in_meeting() -> bool {
    if !app_there() {
        return false;
    }
    let list: Value = std::fs::read_to_string(sokki_data().join("meetings/index.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let list = list.as_array().or(list["meetings"].as_array());
    list.into_iter().flatten().any(|m| {
        matches!(
            m["status"]["kind"].as_str().or(m["status"].as_str()),
            Some("recording" | "processing")
        )
    })
}

/// Whether there is room for a language model: a third of the memory free.
pub fn memory_free() -> bool {
    let level = Command::new("/usr/sbin/sysctl").args(["-n", "kern.memorystatus_level"]).output();
    let level = level.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().ok());
    level.is_none_or(|l| l >= 30)
}

/// Whether this Mac can have Sokki's language model, which sorts chats and tidies
/// transcripts. Sokki has none for Intel, and offers it from 12 GB of memory on.
pub fn model_fits() -> bool {
    static FITS: LazyLock<bool> = LazyLock::new(|| {
        let asked = Command::new("/usr/sbin/sysctl").args(["-n", "hw.optional.arm64", "hw.memsize"]).output();
        asked.is_ok_and(|o| fits(&String::from_utf8_lossy(&o.stdout)))
    });
    *FITS
}

/// `sysctl`: a line for each of the two. An Intel Mac doesn't know the first.
fn fits(sysctl: &str) -> bool {
    let said: Vec<u64> = sysctl.lines().filter_map(|l| l.trim().parse().ok()).collect();
    matches!(said[..], [1, memory] if memory >= 12 << 30)
}

/// What the last section of the settings offers: nothing to whoever has Sokki.
pub fn offer() -> Option<Offer> {
    (!app_there()).then(|| Offer { model: model_fits() })
}

#[derive(serde::Serialize)]
pub struct Offer {
    /// Its language model too.
    model: bool,
}

/// Longest one run may take. Long voice messages take seconds.
pub const TIMEOUT: Duration = Duration::from_secs(1800);

/// What is said in a sound file; nothing if there are no words in it. It may take so
/// long at most.
pub fn transcribe(program: &Path, file: &Path, longest: Duration) -> Result<String> {
    run_for(longest, Command::new(program).arg("transcribe").arg(file), b"")
}

/// The same for `TONE`. Loading a model for the first time takes a while.
pub const PATIENCE: Duration = Duration::from_secs(300);

/// A second of a plain tone, Ogg/Opus as in a voice message.
pub const TONE: &[u8] = include_bytes!("../tests/tone.ogg");

/// Whether `program` can write down anything at all now. `tone`: a file with
/// `TONE`. It has no words, so none need to come back. If not even that ends
/// well, something is missing on this Mac, such as the speech model, and no
/// message is to blame.
pub fn check(program: &Path, tone: &Path) -> Result<()> {
    run_for(PATIENCE, Command::new(program).arg("transcribe").arg(tone), b"").map(drop)
}

/// Which version of `program` this is, told by when it was made.
pub fn version(program: &Path) -> Option<String> {
    let made = std::fs::metadata(program).and_then(|m| m.modified()).ok()?;
    Some(jiff::Timestamp::try_from(made).ok()?.to_string())
}

/// The program that tidies transcripts: the first `sokki` that has `cleanup`.
/// The last place is for one put there by hand while the installed Sokki
/// doesn't have it yet; an update of Sokki then takes over by itself.
pub fn tidier() -> Option<PathBuf> {
    transcriber()
        .into_iter()
        .chain([home().join(".local/bin/sokki"), crate::config::data_dir().join("bin/sokki")])
        .find(|p| can_tidy(p))
}

/// Whether what tidies on this Mac is all there. Sokki loads its language model
/// only for those who want one; another program is taken at its word.
pub fn can_tidy_here() -> bool {
    chosen() || Model::installed().is_some()
}

/// Whether `program` can tidy a transcript.
fn can_tidy(program: &Path) -> bool {
    help(program).contains(" cleanup ")
}

/// What `program help` prints. Asked once per version of the program, as the
/// worker looks every 5 seconds, and again if it didn't answer: during an update
/// the program is there before it works.
fn help(program: &Path) -> String {
    static KNOWN: Mutex<BTreeMap<PathBuf, (String, String)>> = Mutex::new(BTreeMap::new());
    let Some(at) = version(program) else { return String::new() };
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    match known.get(program) {
        Some((t, help)) if *t == at => help.clone(),
        _ => {
            let Ok(help) = run(Command::new(program).arg("help"), "") else { return String::new() };
            known.insert(program.to_path_buf(), (at, help.clone()));
            help
        }
    }
}

/// Fewer words than this read well as they are; no need to load a model.
const SHORT: usize = 25;

/// A transcript made readable: fillers and false starts out, paragraphs and
/// lists in. `people`: who is in the chat, for names that were misheard.
/// `ask_claude`: the user's Claude Code also finds misheard words and looks
/// names up on the web. Without it, only the model on this Mac sees the text,
/// whatever Sokki uses for dictations: these are other people's words.
pub fn tidy(program: &Path, raw: &str, people: &[String], ask_claude: bool) -> Result<(String, Vec<Fix>)> {
    let words = |s: &str| s.split_whitespace().count();
    if words(raw) < SHORT && !ask_claude {
        return Ok((raw.to_string(), Vec::new()));
    }
    let mut command = Command::new(program);
    command.args(["cleanup", "--json", if ask_claude { "--web" } else { "--local" }]);
    if !people.is_empty() {
        command.args(["--names", &people.join(", ")]);
    }
    let answer: Value = serde_json::from_str(&run(&mut command, raw)?).context("the answer is no JSON")?;
    // Tidied, but not checked to the end: the caller tries again later.
    if let Some(e) = answer["web_error"].as_str() {
        bail!("the check for misheard words stopped: {e}");
    }
    let text = answer["text"].as_str().context("the answer has no text")?.trim().to_string();
    // It takes words out, but not half of them: then something was lost.
    if words(&text) * 2 < words(raw) {
        bail!("the tidied text is much shorter than what was said");
    }
    let list = |key: &str, state: FixState| -> Vec<Fix> {
        let items = answer[key].as_array().cloned().unwrap_or_default();
        items.into_iter().filter_map(|f| serde_json::from_value(f).ok()).map(|f| Fix { state, ..f }).collect()
    };
    let mut fixes = list("fixes", FixState::Done);
    fixes.extend(list("maybe", FixState::Maybe));
    Ok((text, fixes))
}

/// Runs a program with `input` on stdin and returns what it prints.
fn run(command: &mut Command, input: &str) -> Result<String> {
    run_for(TIMEOUT, command, input.as_bytes())
}

/// More text than this comes out of nothing it is asked for.
const MOST: u64 = 1 << 20;

pub(crate) fn run_for(longest: Duration, command: &mut Command, input: &[u8]) -> Result<String> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // All three at once, so a full pipe can't stop it.
    let mut stdin = child.stdin.take().context("no stdin")?;
    let input = input.to_vec();
    std::thread::spawn(move || stdin.write_all(&input));
    let out = child.stdout.take().context("no stdout")?;
    let mut err = child.stderr.take().context("no stderr")?;
    let out = std::thread::spawn(move || {
        let mut all = Vec::new();
        out.take(MOST + 1).read_to_end(&mut all).map(|_| all)
    });
    let err = std::thread::spawn(move || {
        // The end of it is what counts, however much came before.
        let (mut end, mut room) = (Vec::new(), [0; 1 << 12]);
        while let Ok(n @ 1..) = err.read(&mut room) {
            end.extend(&room[..n]);
            end.drain(..end.len().saturating_sub(room.len()));
        }
        String::from_utf8_lossy(&end).into_owned()
    });
    let began = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if began.elapsed() > longest {
            let _ = child.kill();
            let _ = child.wait();
            bail!("took too long");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = out.join().map_err(|_| anyhow!("reading the answer failed"))??;
    ensure!(text.len() as u64 <= MOST, "it answered with more text than there can be");
    if !status.success() {
        let why = err.join().unwrap_or_default();
        bail!("{}", why.lines().last().unwrap_or("it failed without saying why"));
    }
    Ok(String::from_utf8(text).context("the answer is no text")?.trim().to_string())
}

/// A language model on this Mac. Dropping it stops the server and frees its
/// memory (about 5 GB).
pub struct Model {
    server: Child,
    url: String,
    key: String,
    agent: ureq::Agent,
}

impl Model {
    /// The llama-server and model to use, if both are there.
    pub fn installed() -> Option<(PathBuf, PathBuf)> {
        let server = find("LOCAL_INBOX_LLAMA_SERVER", &[parts().join("llm/llama-server")])?;
        let model = find(
            "LOCAL_INBOX_MODEL",
            &[sokki_data().join("meeting-models/llm/gemma-4-E4B-it-Q4_K_M.gguf")],
        )?;
        Some((server, model))
    }

    pub fn start() -> Result<Model> {
        let (server, model) = Model::installed().context("no local language model found (Sokki brings one)")?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let mut key = [0u8; 16];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut key)?;
        let key: String = key.iter().map(|b| format!("{b:02x}")).collect();
        let child = Command::new(server)
            .arg("--model")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--ctx-size", "8192", "--parallel", "1", "--jinja"])
            // Without the budget, Gemma 4 thinks anyway and never answers.
            .args(["--reasoning", "off", "--reasoning-budget", "0"])
            .args(["--cache-ram", "0", "--no-ui"])
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("starting the language model")?;
        let mut m = Model {
            server: child,
            url: format!("http://127.0.0.1:{port}"),
            key,
            agent: ureq::AgentBuilder::new().timeout(Duration::from_secs(120)).build(),
        };
        let began = Instant::now();
        while m.agent.get(&format!("{}/health", m.url)).call().is_err() {
            if let Some(s) = m.server.try_wait()? {
                bail!("the language model stopped while starting ({s})");
            }
            if began.elapsed() > Duration::from_secs(120) {
                bail!("the language model did not start");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(m)
    }

    /// Asks once and returns the answer, which has the shape of `schema`.
    pub fn ask(&self, system: &str, user: &str, schema: &Value) -> Result<Value> {
        let answer: Value = self
            .agent
            .post(&format!("{}/v1/chat/completions", self.url))
            .set("Authorization", &format!("Bearer {}", self.key))
            .send_json(json!({
                "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user }],
                "temperature": 0,
                "max_tokens": 200,
                "response_format": { "type": "json_schema", "json_schema": { "name": "answer", "strict": true, "schema": schema } },
            }))
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => anyhow!("the language model answered {code}"),
                e => anyhow!("the language model did not answer: {e}"),
            })?
            .into_json()?;
        let text = answer["choices"][0]["message"]["content"].as_str().unwrap_or("");
        serde_json::from_str(text).context("the language model's answer is not JSON")
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("transcriber");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn the_language_model_is_offered_only_where_it_runs() {
        let with = |memory: u64| format!("1\n{memory}\n");
        assert!(fits(&with(16 << 30)) && fits(&with(12 << 30)));
        assert!(!fits(&with(8 << 30)));
        assert!(!fits(&format!("{}\n", 64u64 << 30)), "Intel: sysctl knows only the memory");
        assert!(!fits(""));
    }

    #[test]
    fn a_transcriber_answers_fails_or_hears_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ok = script(dir.path(), "echo \"  heard $1 ${2##*/} \"");
        assert_eq!(transcribe(&ok, Path::new("/x/a.ogg"), TIMEOUT).unwrap(), "heard transcribe a.ogg");
        let quiet = script(dir.path(), "exit 0");
        assert_eq!(transcribe(&quiet, Path::new("a"), TIMEOUT).unwrap(), "", "no words are no failure");
        let broken = script(dir.path(), "echo one >&2; echo 'no model' >&2; exit 3");
        assert_eq!(transcribe(&broken, Path::new("a"), TIMEOUT).unwrap_err().to_string(), "no model");
        assert_eq!(check(&broken, Path::new("tone")).unwrap_err().to_string(), "no model");
        check(&script(dir.path(), "exit 0"), Path::new("tone")).expect("a tone has no words");
        // Whatever a sound made it do: no index takes a hundred megabytes.
        let endless = script(dir.path(), "yes; exit 0");
        assert!(transcribe(&endless, Path::new("a"), TIMEOUT).unwrap_err().to_string().contains("more text than there can be"));
        let loud = script(dir.path(), "yes noise | head -c 3000000 >&2; echo 'the end' >&2; exit 1");
        assert_eq!(transcribe(&loud, Path::new("a"), TIMEOUT).unwrap_err().to_string(), "the end");
    }

    #[test]
    fn a_program_that_is_being_updated_is_asked_again() {
        let dir = tempfile::tempdir().unwrap();
        let program = script(dir.path(), r#"[ -e "${0%/*}/ready" ] || exit 1; echo ' sokki cleanup [--local]'"#);
        assert!(!can_tidy(&program));
        std::fs::write(dir.path().join("ready"), "").unwrap();
        assert!(can_tidy(&program), "the same file works now");
        std::fs::remove_file(dir.path().join("ready")).unwrap();
        assert!(can_tidy(&program), "an answer is kept");
    }

    #[test]
    fn long_transcripts_are_tidied_but_never_shortened_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let long = "ähm wort ".repeat(40);
        let old = script(dir.path(), "echo '  sokki transcribe FILE'");
        assert!(!can_tidy(&old));
        let good = script(
            dir.path(),
            r#"[ $1 = help ] && echo ' sokki cleanup [--local]' && exit
               [ "$*" = "cleanup --json --local --names Lea, Jonas" ] || exit 1
               printf '{"text": "%s", "fixes": [{"heard": "Lehr", "meant": "wort"}], "maybe": [{"heard": "wort", "meant": "Ort", "searched": true}]}' "$(sed 's/ähm //g')""#,
        );
        assert!(can_tidy(&good));
        let people = ["Lea".to_string(), "Jonas".to_string()];
        let (text, fixes) = tidy(&good, &long, &people, false).unwrap();
        assert_eq!(text, "wort ".repeat(40).trim());
        assert_eq!((fixes[0].state, fixes[1].state), (FixState::Done, FixState::Maybe));
        assert!(tidy(&good, &long, &people, true).is_err(), "Claude is asked only with --web");
        let unchecked = script(dir.path(), r#"printf '{"text": "%s", "web_error": "limit"}' "$(cat)""#);
        assert!(tidy(&unchecked, &long, &[], true).unwrap_err().to_string().contains("limit"));
        let lossy = script(dir.path(), "cat >/dev/null; echo '{\"text\": \"only this\"}'");
        assert!(tidy(&lossy, &long, &[], false).is_err());
        assert_eq!(tidy(&lossy, "bis gleich", &[], false).unwrap().0, "bis gleich", "short ones stay as they are");
    }
}
