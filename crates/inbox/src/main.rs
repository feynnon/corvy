use anyhow::{bail, Result};
use std::time::Duration;

use inbox::config::{self, Owner};
use inbox::matrix::Client;
use inbox::query::{parse_time, ChatFilter, Reader};
use inbox::store::Store;
use inbox::sync::Indexer;

const HELP: &str = "\
local-inbox: your chats, on this Mac

  inbox index                  Keep the index in sync (launchd runs this)
  inbox index --once           One sync pass, then exit
  inbox mcp                    Read-only MCP server on stdio (agents start this)
  inbox login BRIDGE [--flow F] Connect an account (whatsapp, signal, …)
  inbox status                 Accounts, chats, messages, last sync
  inbox chats [NETWORK]        Recent chats
  inbox read CHAT_ID [N]       The last N messages of a chat
  inbox search WORDS…          Full-text search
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
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    match cmd {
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
            let r = Reader { store: &store, owner: owner.user_id.clone(), blocked: Default::default() };
            match cmd {
                "status" => {
                    let mut s = r.stats()?;
                    s["accounts"] = inbox::accounts(&owner);
                    print(&s);
                }
                "chats" => print(&r.list_chats(&ChatFilter {
                    network: args.get(1).cloned(),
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
                    print(&r.search(&q, None, None, after, None, 20)?);
                }
            }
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
