//! `inbox login BRIDGE`: connects an account through the bridge's own
//! provisioning API on 127.0.0.1, showing the one window the person needs
//! (the network's login page, or a QR code to scan).

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

use crate::config::{self, Owner};

struct Prov {
    base: String,
    secret: String,
    owner: String,
    agent: ureq::Agent,
}

impl Prov {
    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let req = self
            .agent
            .request(method, &format!("{}{path}", self.base))
            .query("user_id", &self.owner)
            .set("Authorization", &format!("Bearer {}", self.secret));
        let res = match body {
            Some(b) => req.send_json(b),
            None => req.call(),
        };
        match res {
            Ok(r) => Ok(r.into_json()?),
            Err(ureq::Error::Status(code, r)) => {
                let v: Value = r.into_json().unwrap_or_default();
                Err(anyhow!(
                    "bridge said {code}: {}",
                    v["error"].as_str().or(v["errcode"].as_str()).unwrap_or("?")
                ))
            }
            Err(e) => Err(anyhow!("bridge not reachable: {e}")),
        }
    }
}

fn helper() -> Result<std::path::PathBuf> {
    // The program may have been started through a link.
    let exe = std::env::current_exe()?.canonicalize()?;
    let dir = exe.parent().context("no directory")?;
    for p in [dir.join("inbox-login-window"), dir.join("../tools/inbox-login-window")] {
        if p.exists() {
            return Ok(p);
        }
    }
    bail!("inbox-login-window not found next to {}", exe.display())
}

struct QrWindow {
    child: Child,
    stdin: ChildStdin,
}

impl QrWindow {
    fn open(title: &str) -> Result<QrWindow> {
        let mut child = Command::new(helper()?)
            .args(["qr", title])
            .stdin(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().context("no stdin")?;
        Ok(QrWindow { child, stdin })
    }
    fn show(&mut self, code: &str) -> Result<()> {
        writeln!(self.stdin, "{code}")?;
        self.stdin.flush()?;
        Ok(())
    }
}

impl Drop for QrWindow {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn default_flow(bridge: &str) -> &'static str {
    match bridge {
        "linkedin" => "cookies",
        "facebook" => "facebook",
        "instagram" => "instagram",
        "whatsapp" | "signal" | "telegram" => "qr",
        "slack" => "token",
        _ => "",
    }
}

/// A page to try when the one after the login doesn't send every request
/// header the bridge needs. LinkedIn's feed sends them only from a hidden
/// frame; the groups page sends them itself and, unlike the messaging page,
/// opens no conversation (which would mark it as read).
fn fallback_url(bridge: &str) -> Option<&'static str> {
    (bridge == "linkedin").then_some("https://www.linkedin.com/groups/")
}

pub fn run(bridge: &str, flow: Option<&str>) -> Result<()> {
    let owner = Owner::load()?;
    let port = config::bridge_port(bridge).with_context(|| format!("unknown bridge {bridge:?}"))?;
    // Until the end, nobody restarts the bridge.
    let _connecting = crate::setup::connecting()?;
    crate::setup::start_bridge(bridge)?;
    let secret = config::provisioning_secret(bridge).with_context(|| format!("{bridge} is not installed"))?;
    let p = Prov {
        base: format!("http://127.0.0.1:{port}/_matrix/provision/v3"),
        secret,
        owner: owner.user_id.clone(),
        agent: ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(Duration::from_secs(600))
            .build(),
    };
    let flows = p.call("GET", "/login/flows", None)?;
    let ids: Vec<&str> = flows["flows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["id"].as_str())
        .collect();
    let flow = flow.unwrap_or_else(|| default_flow(bridge));
    if !ids.contains(&flow) {
        bail!("{bridge} offers the login flows {ids:?}; pick one with --flow");
    }
    let mut step = p.call("POST", &format!("/login/start/{flow}"), Some(json!({})))?;
    let mut login_id = step["login_id"].as_str().context("no login_id")?.to_string();
    let mut qr: Option<QrWindow> = None;
    loop {
        let step_id = step["step_id"].as_str().unwrap_or("").to_string();
        let path = |login: &str, kind: &str| format!("/login/step/{login}/{step_id}/{kind}");
        match step["type"].as_str().unwrap_or("") {
            "cookies" => {
                eprintln!("A login window is open: log in to {bridge} there.");
                let mut params = step["cookies"].clone();
                if let Some(u) = fallback_url(bridge) {
                    params["fallback_url"] = json!(u);
                }
                if bridge == "slack" {
                    // Google and Apple refuse to log in inside another app.
                    params["hint"] = json!("Sign in with your email address and the code Slack sends you.");
                }
                let mut child = Command::new(helper()?)
                    .arg("cookies")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()?;
                child
                    .stdin
                    .take()
                    .context("no stdin")?
                    .write_all(params.to_string().as_bytes())?;
                let mut line = String::new();
                BufReader::new(child.stdout.take().context("no stdout")?).read_line(&mut line)?;
                let status = child.wait()?;
                if !status.success() || line.trim().is_empty() {
                    let _ = p.call("POST", &format!("/login/cancel/{login_id}"), Some(json!({})));
                    bail!("login window closed before the login finished");
                }
                let fields: Value = serde_json::from_str(line.trim())?;
                step = match p.call("POST", &path(&login_id, "cookies"), Some(fields.clone())) {
                    // Bridges forget a login after 30 minutes. The person has
                    // just logged in, so start a new one and hand it over.
                    Err(e) if e.to_string().starts_with("bridge said 404") => {
                        eprintln!("the bridge had given up waiting; starting the login again");
                        let fresh = p.call("POST", &format!("/login/start/{flow}"), Some(json!({})))?;
                        login_id = fresh["login_id"].as_str().context("no login_id")?.to_string();
                        p.call("POST", &path(&login_id, "cookies"), Some(fields))?
                    }
                    other => other?,
                };
            }
            "display_and_wait" => {
                let d = &step["display_and_wait"];
                match d["type"].as_str() {
                    Some("qr") => {
                        let code = d["data"].as_str().unwrap_or("");
                        if qr.is_none() {
                            let title = step["instructions"].as_str().unwrap_or("Scan this code with your phone");
                            qr = Some(QrWindow::open(title)?);
                        }
                        qr.as_mut().unwrap().show(code)?;
                    }
                    Some("code") => eprintln!(
                        "{}\n\n    {}\n",
                        step["instructions"].as_str().unwrap_or(""),
                        d["data"].as_str().unwrap_or("")
                    ),
                    _ => eprintln!("{}", step["instructions"].as_str().unwrap_or("waiting…")),
                }
                step = p.call("POST", &path(&login_id, "display_and_wait"), Some(json!({})))?;
            }
            "user_input" => {
                let mut answers = serde_json::Map::new();
                eprintln!("{}", step["instructions"].as_str().unwrap_or(""));
                for f in step["user_input"]["fields"].as_array().into_iter().flatten() {
                    eprint!("{}: ", f["name"].as_str().unwrap_or("value"));
                    let mut v = String::new();
                    std::io::stdin().read_line(&mut v)?;
                    answers.insert(f["id"].as_str().unwrap_or("").to_string(), json!(v.trim()));
                }
                step = p.call("POST", &path(&login_id, "user_input"), Some(Value::Object(answers)))?;
            }
            "complete" => {
                drop(qr.take());
                let c = &step["complete"];
                println!(
                    "Connected {bridge}: {}",
                    step["instructions"].as_str().or(c["user_login_id"].as_str()).unwrap_or("done")
                );
                return Ok(());
            }
            other => bail!("this login step ({other:?}) isn't supported yet"),
        }
    }
}
