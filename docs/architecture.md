# Architecture

```
 WhatsApp   Signal   …            ELSTER   BA   Gmail
    │          │                     │      │     │
 mautrix-   mautrix-              our bridgev2 connectors (Go, planned)
 whatsapp   signal                   │
    └──────────┴─── appservice API ──┘
                       │
                 Tuwunel (Matrix server, 127.0.0.1:29300)
                       │  client-server API, owner's token
                 inbox index  ──►  index.sqlite (FTS5)
                                      │
                         ┌────────────┴───────────┐
                     inbox mcp                  the app
                   (agents, read-only)        (you, Tauri)
```

## Processes (launchd, all bound to 127.0.0.1)

| Label | Binary | Port |
|---|---|---|
| `org.local-inbox.tuwunel` | `tuwunel` | 29300 |
| `org.local-inbox.mautrix-whatsapp` | `mautrix-whatsapp` | 29302 |
| `org.local-inbox.mautrix-signal` | `mautrix-signal` | 29303 |
| `org.local-inbox.mautrix-facebook` | `mautrix-facebook` | 29305 |
| `org.local-inbox.mautrix-instagram` | `mautrix-instagram` | 29306 |
| `org.local-inbox.index` | `inbox index` | none |

`inbox mcp` is started by the agent's client over stdio and needs no port.

## Files

| Path | What |
|---|---|
| `~/Library/Application Support/local-inbox/bin/` | built binaries |
| `~/Library/Application Support/local-inbox/tuwunel/` | server config and database |
| `~/Library/Application Support/local-inbox/bridges/<name>/` | bridge config, registration, bridge database |
| `~/Library/Application Support/local-inbox/appservices/` | registrations Tuwunel loads (`appservice_dir`) |
| `~/Library/Application Support/local-inbox/index.sqlite` | the search index (WAL) |
| `~/.config/local-inbox/` (700) | owner password and access token, registration token, double-puppet token |
| `~/Library/Logs/local-inbox/` | logs |

## Matrix setup

- Server name `inbox.localhost` (the `.localhost` TLD never resolves outside the
  machine). Federation off. Registration needs a token and is only used once,
  for the owner account `@owner:inbox.localhost`.
- Rooms are unencrypted: the bridges store the networks' messages in plaintext
  in their own databases anyway, and plaintext keeps the indexer simple. The
  disk is protected by FileVault.
- Double puppeting through an extra appservice registration, so messages you
  send from your phone appear as yours, not as a bridge ghost.
- Bridge rooms carry the `m.bridge` state event; the indexer reads the network
  from it.

## The index

`inbox index` long-polls `/sync` as the owner and writes rooms, members and
messages into SQLite, then pages back through each room's history with
`/messages` until it reaches the start. Agents and the app read the index; only
the indexer writes. If the indexer is not running, `inbox mcp` runs one sync
pass itself before answering.

## Updates

`scripts/update.sh` checks the latest upstream releases, bumps `versions.env`,
rebuilds and restarts. The bridges migrate their own databases.
