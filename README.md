# local-inbox

*Working name.* All your messages in one place, **on your own Mac**, readable by
you and by your AI agents. Nothing passes through anyone else's cloud.

- **Chats:** WhatsApp, Signal, Messenger, Instagram. LinkedIn and Telegram work
  too, but are not installed by default ([why](docs/research/2026-12-28-telegram.md)).
- **Official mail** (planned): ELSTER, Bundesagentur für Arbeit and Gmail, each
  shown as a chat.
- **For you:** a native Mac app (Rust/Tauri).
- **For agents:** a read-only [MCP](https://modelcontextprotocol.io) server.

It is a thin layer on top of well-maintained open-source parts, run unchanged:

| Part | What | Upstream |
|---|---|---|
| Matrix server | stores every chat locally | [Tuwunel](https://github.com/matrix-construct/tuwunel) (Rust) |
| Bridges | connect each network to Matrix | [mautrix](https://github.com/mautrix) whatsapp, signal, meta (Go) |
| **Ours:** `inbox` | indexer + MCP server | `crates/` (Rust) |
| **Ours:** app | the inbox window | `app/` (Rust/Tauri) |
| **Ours:** connectors | ELSTER, BA, Gmail as bridges (planned) | `connectors/` (Go, mautrix-go `bridgev2`) |

## The app

`app/` is a small Tauri window over the same index: chats from every network
in one list, a "needs reply" view, search, replies, and a switch per chat or
network that decides whether agents may read it.

```sh
cd app/src-tauri && bunx @tauri-apps/cli@2 build --bundles app
```

## Logging in

`inbox login` talks to the bridge's own login API on 127.0.0.1 and opens one
small native window: the network's real login page in a private web view
(nothing stored on disk; the session cookies go straight to the local bridge),
or a QR code for WhatsApp. No copying cookies out of browser devtools.

## Agents (MCP, read-only)

| Tool | What |
|---|---|
| `list_chats` | chats across networks, newest first, with the last message |
| `read_chat` | messages of a chat; `before`/`after` a time or `around` a message |
| `search` | full-text search; words match their beginnings (`steuer` → `Steuerbescheid`) |
| `status` | connected accounts, counts, last sync |

## Principles

- **Local only.** Every process binds to `127.0.0.1`. Federation is off. No
  telemetry, no URL previews, no crash reporting. Reach it from elsewhere only
  through your own Tailscale, if you want to.
- **Upstream unchanged.** Tuwunel and the bridges are pinned to release tags in
  [`versions.env`](versions.env) and built from those tags as they are.
  `scripts/update.sh` moves the pins. Fixes go upstream as pull requests; this
  repo carries no patches.
- **Native, no Docker.** Everything runs as plain macOS processes under
  `launchd`.
- **Read-only for agents** to start with.

## Status

Early. See [docs/plan.md](docs/plan.md) for what works and what is next, and
[docs/architecture.md](docs/architecture.md) for how it fits together.

## Quick start (macOS, Apple Silicon)

```sh
brew install go            # bridges and connectors
# Rust via rustup (https://rustup.rs)
brew install cmake protobuf             # for Signal
scripts/install.sh         # build Tuwunel + WhatsApp and Signal, write configs, start launchd agents
inbox=~/Library/Application\ Support/local-inbox/bin/inbox
"$inbox" login whatsapp    # a QR code opens; scan it in WhatsApp → Linked devices
"$inbox" login signal      # the same in Signal → Linked devices
"$inbox" status

# More networks: facebook, instagram, linkedin (login window), telegram (QR code,
# needs your own API key, see scripts/install.sh).
scripts/install.sh instagram && "$inbox" login instagram
scripts/remove-bridge.sh instagram      # and off again

claude mcp add -s user local-inbox -- "$HOME/Library/Application Support/local-inbox/bin/inbox" mcp
```

Data lives in `~/Library/Application Support/local-inbox/`, secrets in
`~/.config/local-inbox/` (mode 600), logs in `~/Library/Logs/local-inbox/`.

## A word on terms of service

WhatsApp and LinkedIn do not allow third-party clients. Using a bridge can get an
account restricted. That is true for every multi-network inbox; decide for
yourself.

## License

[AGPL-3.0](LICENSE): the same license as the mautrix bridges this runs alongside,
so improvements to a hosted copy stay open too.
