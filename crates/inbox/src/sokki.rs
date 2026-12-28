//! Speech recognition and a language model that run on this Mac, borrowed from
//! Sokki (https://sokki.org) if it is installed. Without it, voice messages
//! stay sound files and nothing sorts new chats.
//!
//! LOCAL_INBOX_TRANSCRIBER: another program, called as `PROGRAM transcribe
//! FILE`, that prints the text. If its `help` names `cleanup`, transcripts
//! also go through `PROGRAM cleanup --local` (stdin to stdout).
//! LOCAL_INBOX_LLAMA_SERVER and LOCAL_INBOX_MODEL: another llama-server and
//! GGUF model.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const APP: &str = "/Applications/Sokki.app/Contents/Resources/resources";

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
        &[Path::new(APP).join("bin/sokki"), home().join(".local/bin/sokki")],
    )
}

/// Whether Sokki is recording or processing a meeting. Heavy work waits then:
/// both need the same chip.
pub fn in_meeting() -> bool {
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

/// Longest one run may take. Long voice messages take seconds.
const TIMEOUT: Duration = Duration::from_secs(1800);

/// What is said in a sound file.
pub fn transcribe(program: &Path, file: &Path) -> Result<String> {
    let text = run(Command::new(program).arg("transcribe").arg(file), "")?;
    if text.is_empty() {
        bail!("no speech found");
    }
    Ok(text)
}

/// Whether `program` can tidy a transcript. Sokki can since `sokki cleanup`.
/// Asked once per version of the program: the worker looks every 5 seconds.
pub fn can_tidy(program: &Path) -> bool {
    static KNOWN: Mutex<Option<(PathBuf, SystemTime, bool)>> = Mutex::new(None);
    let Ok(at) = std::fs::metadata(program).and_then(|m| m.modified()) else { return false };
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, t, can)) = &*known {
        if p == program && *t == at {
            return *can;
        }
    }
    let can = run(Command::new(program).arg("help"), "").is_ok_and(|help| help.contains(" cleanup "));
    *known = Some((program.to_path_buf(), at, can));
    can
}

/// Fewer words than this read well as they are; no need to load a model.
const SHORT: usize = 25;

/// A transcript made readable: fillers and false starts out, paragraphs and
/// lists in. `--local`: these are other people's words, so only the model on
/// this Mac may see them, whatever Sokki uses for dictations.
pub fn tidy(program: &Path, raw: &str) -> Result<String> {
    let words = |s: &str| s.split_whitespace().count();
    if words(raw) < SHORT {
        return Ok(raw.to_string());
    }
    let text = run(Command::new(program).args(["cleanup", "--local"]), raw)?;
    // It takes words out, but not half of them: then something was lost.
    if words(&text) * 2 < words(raw) {
        bail!("the tidied text is much shorter than what was said");
    }
    Ok(text)
}

/// Runs a program with `input` on stdin and returns what it prints.
fn run(command: &mut Command, input: &str) -> Result<String> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // All three at once, so a full pipe can't stop it.
    let mut stdin = child.stdin.take().context("no stdin")?;
    let input = input.to_string();
    std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut out = child.stdout.take().context("no stdout")?;
    let mut err = child.stderr.take().context("no stderr")?;
    let out = std::thread::spawn(move || {
        let mut s = String::new();
        out.read_to_string(&mut s).map(|_| s)
    });
    let err = std::thread::spawn(move || {
        let mut s = String::new();
        err.read_to_string(&mut s).map(|_| s)
    });
    let began = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if began.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            bail!("took too long");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = out.join().map_err(|_| anyhow!("reading the answer failed"))??;
    if !status.success() {
        let why = err.join().ok().and_then(|r| r.ok()).unwrap_or_default();
        bail!("{}", why.lines().last().unwrap_or("it failed without saying why"));
    }
    Ok(text.trim().to_string())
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
        let server = find("LOCAL_INBOX_LLAMA_SERVER", &[Path::new(APP).join("llm/llama-server")])?;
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
    fn a_transcriber_answers_fails_or_hears_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ok = script(dir.path(), "echo \"  heard $1 ${2##*/} \"");
        assert_eq!(transcribe(&ok, Path::new("/x/a.ogg")).unwrap(), "heard transcribe a.ogg");
        let quiet = script(dir.path(), "exit 0");
        assert_eq!(transcribe(&quiet, Path::new("a")).unwrap_err().to_string(), "no speech found");
        let broken = script(dir.path(), "echo one >&2; echo 'no model' >&2; exit 3");
        assert_eq!(transcribe(&broken, Path::new("a")).unwrap_err().to_string(), "no model");
    }

    #[test]
    fn long_transcripts_are_tidied_but_never_shortened_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let long = "ähm wort ".repeat(40);
        let old = script(dir.path(), "echo '  sokki transcribe FILE'");
        assert!(!can_tidy(&old));
        let good = script(dir.path(), "[ $1 = help ] && echo ' sokki cleanup [--local]' && exit; [ \"$2\" = --local ] && sed 's/ähm //g'");
        assert!(can_tidy(&good));
        assert_eq!(tidy(&good, &long).unwrap(), "wort ".repeat(40).trim());
        let lossy = script(dir.path(), "cat >/dev/null; echo 'only this'");
        assert!(tidy(&lossy, &long).is_err());
        assert_eq!(tidy(&lossy, "bis gleich").unwrap(), "bis gleich", "short ones stay as they are");
    }
}
