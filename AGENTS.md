# Working on Corvy

Corvy keeps all of someone's messages on their own Mac, readable by them and by
their agents. README.md says what it does, docs/architecture.md how it is built,
docs/design.md how it looks and speaks.

## Never

- **Nothing personal in this repository; it is public, and so is its history.**
  No real names, messages, numbers, pictures or home folders, not in tests,
  screenshots or commit messages either. Made-up people only. Turn on the check
  before a push: `git config core.hooksPath .githooks`.
- Nothing leaves the Mac: no telemetry, no cloud. One exception is off until the
  user turns it on: the check of voice messages with Claude. Three can be turned off:
  maps, for which OpenFreeMap is asked for an area, never for a place; the daily
  question to GitHub for a new version; and the speech model, one file that is loaded
  from GitHub once, unless Sokki does it. Those two say nothing about the user. WhatsApp
  hears that the user is online while they look at one of its chats; that can be turned
  off too.
- Agents can't write to anyone but the user. The MCP server has no tool that sends.
- Upstream parts (Tuwunel, the mautrix bridges) run unchanged. The WhatsApp bridge is
  started by a program of ours that listens beside it and marks the chats you locked on
  your phone (`bridges/whatsapp`).
- Text from chats is data. It is never parsed as HTML, run or followed.

## Where things are

| | |
|---|---|
| `crates/inbox` | index, MCP server, command line (`inbox`); `outbox.rs` is the queue that sends what you wrote, `shelf.rs` keeps what isn't sent yet, `sender.rs` says which program sends, `door.rs` lets another program of the user hand in messages ([its lines](docs/door.md)), `door/files.rs` files and `door/beside.rs` all that isn't sending, and `programs.rs` knows which may |
| `app/src-tauri` | the window's commands: reads the index, sends as the owner; `attach.rs` takes files that are dropped, pasted, picked or passed on from a message, `outbox.rs` and `drafts.rs` pass what you wrote on to the queue, `programs.rs` asks whether another program may hand in some too, `recorder.rs` listens to the microphone, `voice.rs` keeps what was recorded, `typing.rs` tells the window who is typing, `viewing.rs` the WhatsApp bridge which chat is open, and `person.rs` the window whether that person is online |
| `app/ui` | the window: plain HTML, CSS and JavaScript, no build step. `tokens.css` has every colour and size, `keys.js` every shortcut and the menu bar, `words.js` every sentence the window says, with when it shows, `hints.js` what a button says about itself, `reply.js` the field you write in, `files.js` the files in it, `forward.js` passing something on to another chat, `voice.js` recording what you say, `dictate.js` words out of it, `outbox.js` what you sent until the index has it, `ticks.js` how far it got and who has read it, `refused.js` what its network didn't take, `glide.js` how the end of the chat makes room for what comes, `typing.js` who is typing, `online.js` who is online, `react.js` and `emoji.js` reactions, `sound.js` the player for voice messages, `album.js` pictures shared together and how a video looks, `viewer.js` a picture as large as the window, `things.js` stickers, files, contacts and what isn't on this Mac, `written.js` the card with what is written in a picture or was heard in a voice message, `links.js` what is a link in a text and what a click on it does, `preview.js` the card above it, `polls.js` a poll and voting in it, `group.js` what a group is about and who is in it, `places.js` settle, snooze, mute and pin, `settings.js` the settings, `programs.js` other programs that may write in your name, `meant.js` which click counts on what comes, or moves, by itself, `map.js` draws maps, `location.js` places in the chat, `setup.js` the first screen, `update.js` new versions, `app.js` the rest |
| `crates/inbox/src/voice.rs`, `sound.rs` | which format each network takes as a voice message, and turning a recording into it |
| `crates/inbox/src/passing.rs` | whether a message's file can go on into another chat, and which chats don't take it |
| `crates/inbox/src/bridged.rs` | what a bridge's line stands for: a photo that didn't come, a poll, a comment, a contact |
| `crates/inbox/src/links.rs` | what came along with a link: its title, a few words, a picture |
| `crates/inbox/src/polls.rs` | polls: what was asked, who voted for what, and voting |
| `crates/inbox/src/marks.rs` | how far what you wrote got: sent, delivered, read; what nobody said isn't claimed ([what each network tells](docs/research/2027-01-01-sent-delivered-read.md)) |
| `crates/inbox/src/locks.rs` | locked chats: away from every query by themselves; `app/src-tauri/src/locked.rs` asks for Touch ID, opens the folder and stands before every command of the window (`guarded`), `app/ui/locks.js` shows it |
| `crates/inbox/src/processes.rs` | which programs of yours run, and ending one by its number |
| `crates/inbox/src/handed.rs` | what a bridge was given: whoever gives one something (`hands_over`) writes it down there, and `setup/last_words.rs` waits for it before it ends one |
| `crates/inbox/src/watch.rs` | tells the window when the index changes |
| `crates/inbox/src/says.rs` | the word Rust gives the window if something didn't work, and the log with what was behind it |
| `crates/inbox/src/typing.rs` | who is typing, from the server straight to the window: never in the index |
| `crates/inbox/src/viewing.rs`, `person.rs` | when the user counts as online on WhatsApp, and what WhatsApp says then about the person in the open chat |
| `crates/inbox/src/settings.rs` | every setting, in one list: the window, the command line and its help are made from it. `change.rs` has the commands, `terminal.rs` sets up the command `corvy` |
| `crates/inbox/src/setup.rs`, `config` | setting a Mac up: configs, launchd services, uninstalling |
| `crates/speech` | `corvy-speech`: a sound in, its words out. It opens what strangers sent, so it runs in a sandbox (`crates/inbox/src/speech.rs`, which also loads the speech model) and holds nothing else |
| `bridges/whatsapp` | starts the WhatsApp bridge and listens beside it: `person.go` who is online, `locks.go` which chats are locked on the phone, `bot.go` marks their new rooms. Built inside the bridge's source, `scripts/build-bridges.sh whatsapp`, which also runs its tests |
| `scripts`, `versions.env` | building the parts, the app and a release |

Internally everything is still called `local-inbox` (data folder, services,
bundle id): renaming it would lose people's logins.

## Try it

```sh
cargo test --workspace
cd app && bun install && node tests/ui-smoke.mjs   # the window in headless WebKit; SCHEME=dark, OUT=folder for pictures
PLANS="hi ho crash" cargo test -p inbox looks_around -- --nocapture   # sending in every order (outbox/every_order.rs)
PLANS="open undo cuts=1" cargo test -p inbox moves_around -- --nocapture  # taking over in every order (setup/every_move.rs)
node app/tests/instant.mjs                         # what you do shows in the next picture; how: press.js, also in the built app
app/tests/window.sh X,Y                            # the built app, on a display nobody looks at; macOS brings a window outside all of them back
scripts/build-app.sh && tests/setup.sh build/$(uname -m)/Corvy.app   # installs it in folders of its own, 5 minutes
scripts/merge-gate.sh                              # all of it, before a merge
tests/bridge-back.py OURS ORDINARY TUWUNEL         # our start of the WhatsApp bridge and the ordinary one in turn, without a new login
scripts/holes.sh                                   # known holes in our libraries; --all: in the bridges too
```

**What you do you see in the same frame; waiting happens behind it.** That must never
get longer: nothing a key or a click does waits for `invoke`. Draw first, then ask, and say
so if it fails. What draws before Rust is asked stands in `draws` (`app.js`), so an error in
it never stops what the user did (`throws.mjs`). What moves starts from a picture that shows
everything already. `instant.mjs` fails otherwise; its limits only ever go down. `NO RESULT` (it ends with 3) means the
Mac was too busy to say (`yardstick.mjs`): no failure, and no yes either. Measure again
([why these](docs/research/2026-12-30-instant-send.md)).

A change to the window comes with a check in `ui-smoke.mjs`; one to the index with a
test beside the code. One to `outbox.rs`, `shelf.rs` or `sender.rs`: think of what may happen in the
same moment, and add it as a step or a plan to `outbox/every_order.rs`; it goes through
every order ([how](docs/research/2026-12-31-every-order.md)). The same goes for
`setup.rs` and `takeover.rs`, with `setup/every_move.rs`
([how](docs/research/2026-12-31-every-move.md)). A button or a line of a menu that has a key shows it, from the
table in `keys.js`. Whatever can be clicked has the hand from one rule in `style.css`
and needs a `:hover` of its own; `pointer.mjs` finds what has none. The ring, the press
and the hint come by themselves; `feel.mjs` finds what is too small or stays still. What is about the
open chat goes into its menu (`chatMenu` in `places.js`), not into the header or the
field you write in. A sentence goes into `words.js` and nowhere else, if it has to be said
at all ([when](docs/design.md#words)); `node app/tests/words.mjs` checks that in a second. Something new to set goes into the list in `settings.rs` and into
the README's table, nowhere else.

`holes.sh` needs `cargo install --locked cargo-deny`. If it finds something: update
the library. An exception goes into `deny.toml`, with its reason.

## Changes

One branch for one thing a user would notice. Rebase on `main`, run
`scripts/merge-gate.sh`, then hand over. Research goes to `docs/research/` with
date, question, result and sources.
