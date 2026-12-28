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
                   (agents, no sending)        (you, Tauri)
```

## Processes (launchd, all bound to 127.0.0.1)

| Label | Binary | Port |
|---|---|---|
| `org.local-inbox.tuwunel` | `tuwunel` | 29300 |
| `org.local-inbox.mautrix-whatsapp` | `mautrix-whatsapp` | 29302 |
| `org.local-inbox.mautrix-signal` | `mautrix-signal` | 29303 |
| `org.local-inbox.mautrix-facebook` | `mautrix-facebook` | 29305 |
| `org.local-inbox.mautrix-instagram` | `mautrix-instagram` | 29306 |
| `org.local-inbox.mautrix-slack` | `mautrix-slack` | 29307 |
| `org.local-inbox.index` | `inbox index` | none |

`inbox mcp` is started by the agent's client over stdio and needs no port.

## Files

| Path | What |
|---|---|
| `~/Library/Application Support/local-inbox/bin/` | built binaries |
| `~/Library/Application Support/local-inbox/tuwunel/` | server config and database |
| `~/Library/Application Support/local-inbox/bridges/<name>/` | bridge config, registration, bridge database |
| `~/Library/Application Support/local-inbox/appservices/` | registrations Tuwunel loads (`appservice_dir`) |
| `~/Library/Application Support/local-inbox/index.sqlite` | the search index (WAL), and what only you can say: which chats are work (`workspaces`) and which are settled, snoozed, muted or pinned (`places`). A new sync can't bring those two tables back |
| `~/Library/Application Support/local-inbox/recordings/` (700) | voice messages not sent yet: `ID.wav`, and `ID.json` with their chat and text. Deleted when sent or discarded, else at the first start after a week |
| `~/.config/local-inbox/` (700) | owner password and access token, registration token, double-puppet token; `work.md`: what counts as work for you |
| `~/Library/Logs/local-inbox/` | logs |

## Matrix setup

- Server name `inbox.localhost` (the `.localhost` TLD never resolves outside the
  machine). Federation off. Registration needs a token and is only used once,
  for the owner account `@owner:inbox.localhost`.
- Rooms are unencrypted: the bridges store the networks' messages in plaintext
  in their own databases anyway, and plaintext keeps the indexer simple. On a
  Mac that is off, only FileVault protects them, if it is turned on.
- Double puppeting through an extra appservice registration, so messages you
  send from your phone appear as yours, not as a bridge ghost.
- Bridge rooms carry the `m.bridge` state event; the indexer reads the network
  from it.

## The index

`inbox index` long-polls `/sync` as the owner and writes rooms, members and
messages into SQLite, then pages back through each room's history with
`/messages` until it reaches the start. Agents and the app read the index. Agents
write only a chat's workspace; the app also writes where you put a chat and the
corrections you take back in a voice message. If the indexer is not running,
`inbox mcp` runs one sync pass itself before answering.

Pictures stay on the Matrix server. The index holds their addresses (`mxc://…`):
a chat's in `rooms.avatar`, a person's in `members.avatar`. The app asks the
server for a 96-pixel version (`media://localhost/picture/<address>`) and keeps
those in memory. Agents don't get the addresses.

Where a chat stands (`state`) is worked out when it is asked for, never stored:
`places` has what you did and the time of the newest message then. A later
message from someone else means news, and a snoozed or settled chat with news is
active again. Notices, edits, reactions and your own messages are no news. A
chat you have read settles by itself after seven days without a message. The
bridges pass a chat muted on the phone on as a Matrix push rule; the indexer
keeps that in `rooms.muted`, and `places.muted` overrides it.

`inbox note` asks the Signal bridge for the chat with the user's own id
(`create_dm`), remembers it in `state.note_room` and sends there as the owner. It
fails if Signal isn't connected, so a script can take another way.

The indexer has four more threads:

- **Logins** (every 5 minutes): a notification when one has ended.
- **Voice messages**: fetches the sound from the local server into a file only
  the user can read, has it transcribed, deletes the file and stores the text
  as the message's text (`events.body`), so search finds it. Failed ones are
  tried five times. Then `sokki cleanup --json --local` makes the text readable,
  if this Sokki has it, with the names of the people in the chat as a hint; the
  words as heard stay in `transcripts.raw`, the words put right in
  `transcripts.fixes`. A result with fewer than half the words is not taken.
  With `ask_claude` in `settings.json` (the switch in the app), it is `--web`
  instead: the user's Claude Code checks the text. Where that fails, the message
  is tidied here and checked later. Deleting a message deletes all of it.
- **Pictures** (JPEG, PNG, GIF, WebP, HEIC, told by their content): has Vision
  (`VNRecognizeTextRequest`, German and English) find the lines of text, joins
  the ones that were only wrapped and keeps the result in `picture_texts`, apart
  from the caption. It has its own full-text index, `picture_texts_fts`; `search`
  asks both. Lines Vision is less than 45 % sure of are dropped. Each picture is
  read in a process of its own (`inbox picture-text`) that `sandbox-exec` keeps
  from files, the network and other programs; that takes about a second on an
  M-series Mac. The indexer first reads a made-up picture that way. If that
  fails, it says so in its log and leaves pictures alone. Failed ones are tried
  three times. Deleting a message deletes the text.
- **Sorting** (hourly, only if there are new chats, no meeting is being recorded
  and a third of the memory is free): starts llama-server on a random local port
  for some seconds and asks it, for each unsorted chat, work or private. It sees
  the title, the people and the last 25 messages. A chat with fewer than five
  messages is asked about again once it has ten.

A label is `you` or `agent`. An agent's label never replaces yours, nor one you
confirmed in the review.

## Recording and dictating

The app records, not the web view: `recorder.rs` runs one `AVAudioRecorder` on a
thread of its own (48 kHz, one channel, WAV) and sends the window the time and the
level 20 times a second (event `recording`). Closing the window, quitting and going
to another chat end a recording; none is lost. `sokki transcribe` writes it down,
then `sokki cleanup --local` tidies it, never with Claude.

`voice::send` encodes the recording for the network, puts it on the Matrix server
(`Client::upload`, which takes any file) and sends an `m.audio` message with the
voice marker, the length and the waveform. The transaction ids come from the
recording's id, so trying again sends nothing twice. What was said is also in the
message as `org.local-inbox.said`. The indexer takes the text from there, only in
your own messages, instead of having it written down again. Bridges ignore the key.
[What each bridge needs](research/2026-12-28-sending-voice-messages.md).

`LOCAL_INBOX_MICROPHONE=FILE` lets a sound file speak instead, for tests;
`denied` is a microphone Corvy may not use.

## Updates

`scripts/update.sh` checks the latest upstream releases, bumps `versions.env`,
rebuilds and restarts. The bridges migrate their own databases.
