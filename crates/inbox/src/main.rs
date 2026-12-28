use anyhow::{bail, Result};
use std::time::Duration;

use inbox::config::{self, Owner};
use inbox::matrix::Client;
use inbox::query::{parse_time, ChatFilter, Reader, SearchFilter};
use inbox::store::{Label, Store, Workspace};
use inbox::sync::Indexer;

const HELP: &str = "\
Corvy: your chats, on this Mac

  inbox index                  Keep the index in sync (launchd runs this)
  inbox index --once           One sync pass, then exit
  inbox mcp                    MCP server on stdio (agents start this)
  inbox login BRIDGE [--flow F] Connect an account (whatsapp, signal, …)
  inbox status                 Accounts, chats, messages, last sync
  inbox chats [NETWORK]        Recent chats (--work or --private: only those)
  inbox read CHAT_ID [N]       The last N messages of a chat
  inbox search WORDS…          Full-text search
  inbox note [--html FILE]     Write stdin into your own Note to Self on Signal
  inbox notes                  What you wrote there lately
  inbox save MESSAGE_ID FILE   Save a message's attachment
  inbox workspace CHAT_ID work|private   Put a chat into a workspace
  inbox voice                  Write down waiting voice messages now
  inbox pictures               Read the text in waiting pictures now
  inbox sort [N]               Sort chats nobody has sorted, with a local model
";

fn main() {
    if let Err(e) = run() {
        eprintln!("inbox: {e:#}");
        std::process::exit(1);
    }
}

fn print(v: &serde_json::Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or("help".into());
    match cmd.as_str() {
        "mcp" => inbox::mcp::serve(),
        "login" => {
            let Some(bridge) = args.get(1) else { bail!("inbox login BRIDGE") };
            let flow = args.iter().position(|a| a == "--flow").and_then(|i| args.get(i + 1));
            inbox::login::run(bridge, flow.map(String::as_str))
        }
        "index" => index(args.iter().any(|a| a == "--once")),
        "status" | "chats" | "read" | "search" => {
            let owner = Owner::load()?;
            inbox::ensure_fresh(&owner);
            let store = Store::open_read(&config::index_path())?;
            let r = Reader { store: &store, owner: owner.user_id.clone(), blocked: Default::default(), pictures: false };
            let (flags, args): (Vec<_>, Vec<_>) = args.into_iter().partition(|a| a == "--work" || a == "--private");
            let workspace = match flags.first() {
                Some(f) => Some(f.trim_start_matches('-').parse::<Workspace>()?),
                None => None,
            };
            match cmd.as_str() {
                "status" => {
                    let mut s = r.stats(workspace)?;
                    s["accounts"] = inbox::accounts(&owner);
                    print(&s);
                }
                "chats" => print(&r.list_chats(&ChatFilter {
                    network: args.get(1).cloned(),
                    workspace,
                    limit: 30,
                    ..Default::default()
                })?),
                "read" => {
                    let Some(chat) = args.get(1) else { bail!("inbox read CHAT_ID [N]") };
                    let n = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(30);
                    print(&r.read_chat(chat, n, None, None, None)?);
                }
                _ => {
                    let q = args[1..].join(" ");
                    let mut after = None;
                    if let Ok(a) = std::env::var("INBOX_AFTER") {
                        after = Some(parse_time(&a)?);
                    }
                    print(&r.search(&q, &SearchFilter { workspace, after, limit: 20, ..Default::default() })?);
                }
            }
            Ok(())
        }
        "workspace" => {
            let (Some(chat), Some(w)) = (args.get(1), args.get(2)) else { bail!("inbox workspace CHAT_ID work|private") };
            let store = Store::open(&config::index_path())?;
            Reader { store: &store, owner: Owner::load()?.user_id, blocked: Default::default(), pictures: false }.chat_info(chat)?;
            store.set_workspace(chat, &Label { workspace: w.parse()?, by_you: true, reason: None, sure: true, seen: None })?;
            Ok(())
        }
        "note" => {
            let html = match args.iter().position(|a| a == "--html") {
                Some(i) => {
                    let Some(file) = args.get(i + 1) else { bail!("inbox note --html FILE") };
                    Some(std::fs::read_to_string(file)?)
                }
                None => None,
            };
            let text = std::io::read_to_string(std::io::stdin())?;
            println!("{}", inbox::note::write(&Owner::load()?, &text, html.as_deref())?);
            Ok(())
        }
        "notes" => {
            let owner = Owner::load()?;
            let store = Store::open_read(&config::index_path())?;
            print(&inbox::note::read(&store, &owner, 50)?.into());
            Ok(())
        }
        "save" => {
            let (Some(id), Some(file)) = (args.get(1), args.get(2)) else { bail!("inbox save MESSAGE_ID FILE") };
            let store = Store::open_read(&config::index_path())?;
            let Some(mxc) = store.media_url(id)? else { bail!("no attachment in {id:?}") };
            let owner = Owner::load()?;
            let bytes = Client::new(&owner.homeserver, &owner.access_token).download(&mxc)?;
            // Other people's file: only the user can read it, and nothing is replaced.
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(file)?;
            std::io::Write::write_all(&mut f, &bytes)?;
            Ok(())
        }
        "voice" => {
            println!("{} steps done", inbox::write_down_waiting()?);
            Ok(())
        }
        "pictures" => {
            println!("{} pictures read", inbox::read_waiting_pictures()?);
            Ok(())
        }
        // Started by `pictures` and `index`, in a sandbox (ocr.rs).
        "picture-text" => inbox::ocr::read_stdin(),
        "sort" => {
            let limit = args.get(1).map(|n| n.parse()).transpose()?.unwrap_or(usize::MAX);
            let (work, private) = inbox::sorter::sort(&Owner::load()?.user_id, limit, |i, n| eprintln!("{i} of {n}"))?;
            println!("{work} work, {private} private");
            Ok(())
        }
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            Ok(())
        }
        "--version" => {
            println!("inbox {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => bail!("unknown command {other:?}\n\n{HELP}"),
    }
}

fn index(once: bool) -> Result<()> {
    let store = Store::open(&config::index_path())?;
    if !once {
        std::thread::spawn(inbox::watch_logins);
        std::thread::spawn(inbox::write_down_voice_messages);
        std::thread::spawn(inbox::read_pictures);
        std::thread::spawn(inbox::sort_new_chats);
    }
    let mut backoff = 1;
    let mut more = true;
    loop {
        // The owner login appears once install.sh has run.
        let owner = match Owner::load() {
            Ok(o) => o,
            Err(e) if !once => {
                eprintln!("{e:#}; waiting");
                std::thread::sleep(Duration::from_secs(30));
                continue;
            }
            Err(e) => return Err(e),
        };
        let client = Client::new(&owner.homeserver, &owner.access_token);
        let ix = Indexer { store: &store, owner: owner.user_id.clone() };
        if once {
            // Sync, then page back until every chat's history is in.
            ix.round(&client, 0)?;
            while ix.backfill(&client, 50)? {}
            return Ok(());
        }
        // Long-poll only once all history is in.
        match ix.round(&client, if more { 0 } else { 30_000 }) {
            Ok(m) => {
                backoff = 1;
                more = m;
            }
            Err(e) => {
                eprintln!("sync failed: {e:#}; retrying in {backoff}s");
                std::thread::sleep(Duration::from_secs(backoff));
                backoff = (backoff * 2).min(60);
            }
        }
    }
}
