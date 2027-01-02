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

If one of these ports is taken when Corvy is set up, it takes the next free block
(29320 to 29327, …) and writes the first one to `port` in the data folder.

## Installed as an app

```
Corvy.app/Contents
  MacOS/corvy              the window
  Helpers/                 tuwunel, mautrix-*, inbox, corvy-speech, inbox-login-window
  Resources/Licenses/      AGPL, all libraries, where the source code is
```

- **Setting up** (`crates/inbox/src/setup.rs`, in the window or `inbox setup`)
  writes secrets and configs, registers the owner and writes one LaunchAgent per
  service into `~/Library/LaunchAgents`. Running it again changes nothing that
  is there. All bridges are configured at once, because the server reads their
  registrations when it starts; each one starts when its network is connected.
- **LaunchAgents instead of `SMAppService`:** its plists lie in the signed app and
  can't hold a user's paths, and the installation from source uses the same labels.
  `AssociatedBundleIdentifiers` makes macOS show them under Corvy's name.
- **The indexer watches the app it comes from.** Replaced (by the app itself, by
  Homebrew, by hand): all services start again with the new programs. Gone for two
  minutes: they stop and take themselves out of launchd, data untouched. A
  missing external disk only makes it wait, and an app that is there without its
  programs counts as damaged: what runs goes on, and the window says what is wrong.
  So nothing keeps running after the
  app is deleted, and Homebrew needs no `uninstall launchctl:`, which would also
  run at every upgrade.
- **The bridges' new line after an update** (`message_status_events`, `setup/status.rs`).
  Nobody sets anything up then, so the indexer does it: once every service runs, one bridge
  after the other, with `setup.lock` and `login.lock` held, so that neither `inbox setup`, a
  second indexer nor a login gets in between. The config is replaced in one step, and the
  bridge is asked to end; launchd starts it again, and what happens meanwhile waits on the
  server and at the network. `status-events.json` beside the config says how far it is:
  *asked*, by which process it began without the line, so that whatever cuts this off, the
  next indexer knows whether the bridge has started since; *runs*, and from then on the line
  is the user's; or *refused*, by which app: a bridge that doesn't keep running with the line
  gets the old one back, and only another version of the app tries again. On a full disk or
  while a bridge doesn't run nothing is touched, and it looks again an hour later.
- **Before Corvy ends a bridge itself**, for an update, a new line or a move, it lets it
  send what it has (`setup/last_words.rs`): what a bridge has taken and not sent yet is
  gone when it ends, and nobody hears of it. Whoever gives a bridge something, a message,
  a reaction, a vote or a note, writes its number and then the server's name for it into the
  bridge's `sending.lock` (`handed.rs`). Whoever ends the bridge takes that lock for
  itself alone and waits until the bridge has told of all that is in there, 30 seconds at
  most. The index may hear of a message only after that, if the server has just started
  again; the list doesn't depend on it. What hangs for longer gets no state in the window.
  If nobody knows which bridge a chat belongs to, it counts for all of them. A network that
  has no bridge at all, should there be one (mail, say), must be left out of that: no bridge
  ever tells of its messages, so each end of one would count them as lost.
  From a bridge that doesn't tell, it waits five seconds after the last message. A bridge
  that doesn't run isn't waited for, but gets nothing new either, since it may come back
  meanwhile. Until the bridge has ended, messages for its network stay in the queue and
  all others go; a reaction, a vote or a note fails and says why. Not covered: a crash, a power
  cut, somebody who ends a bridge by hand, and an app that was put in the Trash, whose
  services end at once.
- **Who sets up, goes back or uninstalls** while a bridge gets its line waits for it, five
  minutes at most. From source there is no such indexer: there `inbox setup` looks itself
  whether the bridges run.
- **After an update** the indexer, started from the new version, looks once whether
  every service runs with it and notes in `app.json` which don't; the window says so,
  and looks again each time it is opened (`setup/update.rs`). There is no way back to
  the version before: the databases may be the new one's.
- **When the window opens** and the services are gone, or belong to an app that is
  no longer there or in no Applications folder, it puts them back (`setup::resume`).
- **Only from `/Applications` or the user's own `~/Applications`** does an
  app start services: they need a place that stays. From the disk image, from
  Downloads or where macOS runs a hidden copy, it offers to move there. A build that
  somebody tries out elsewhere never touches the services that are at work.
- **An installation from source** (`scripts/install.sh`) has its programs in `bin/`
  of the data folder instead of the app and is otherwise the same. The finished app
  takes it over when it is opened from an Applications folder (`setup/takeover.rs`):
  same labels, chats and logins, only the programs are the app's.
  - It begins only if every service runs, nobody is connecting an account, the app's
    programs open and none is older than what runs, and the disk has 1 GB free.
  - Each config changes by a line, the rest stays (`renewal` in `setup.rs`, and
    `setup/status.rs`): the server takes files up to 200 MB, the bridges say what became of
    a message, and WhatsApp's no longer asks the phone for each old file while it copies
    chats.
  - `before-app` in the data folder keeps the way back: the launchd files, the
    `inbox`, the lines of those configs that it changes (`.lines`; never a whole one,
    there are keys in a bridge's), and a copy of the databases, each made while its service
    is stopped (a clone on APFS, so without space or waiting). What is copied gets its
    name when it is complete, and what is deleted loses it first (`before-app/.gone`), so
    a copy that is there has everything. The copy is readable for the user only and is
    deleted after 14 days, if a server answers then and goes on for ten seconds. The
    window says nothing about it, nor about the move itself: nobody has to do anything.
  - `before-app/stage.json` is written before the first change and says "moved" only
    when every service that was there was seen running for five seconds, within
    a minute: macOS now and then ends a new program at its first start. One that keeps
    running without an answer is only slow and gets three minutes. What was cut off, on
    the way there or back, goes on at the next start of the app; if that is another
    version by then, what has moved already starts again with it. Quitting waits until
    no service is stopped, and `setup.lock` keeps a second setup and the uninstaller out.
    The app doesn't hold it while it waits for a login to end, so it looks again
    afterwards whether there still is something to move.
  - If one doesn't run, everything goes back at once, through all services whatever
    fails. The window only says so if the disk is too full for it or a network doesn't
    run afterwards; else nothing has changed for the user, and the reason is in
    `window.log`. Only another build of the app tries again by itself. What was connected
    with the app has no program from before: it runs on from the app if it did when the
    move began, and rests otherwise.
  - A network's data never gets the copy. If its bridge hasn't run since, the data is
    unchanged; if it has, an old state costs the login, and nobody can say for sure that
    a bridge which ended after a second was never connected. The server's data gets it if
    no server has answered a single time since the copy was made, neither the app's nor
    the old one, and the old one ends again and again: then nothing can have come since.
    Only the run that made the copy can know that, it doesn't write it down, and it
    decides before the networks move. After a cut the copy stays where it is, and a server
    that doesn't open its data stands still and the window says so: better than messages
    that are gone.
  - If the app is another one before all has moved, by an update or in the other
    Applications folder, its server gets a copy of its own right before it touches the
    data (`before-app/again`), which goes as soon as a server answers and goes on. Before
    that copy is there launchd has no file to start that server from, so a restart of the
    Mac doesn't either. The indexer, which sees an update first and else starts everything
    with the new version, doesn't touch the server then: the one from before the update
    runs on until Corvy is opened. If the Mac restarts before that, no server runs, and
    nothing new arrives until Corvy is opened. Without 1 GB free for the copy the
    server isn't stopped, and the window says how much room it takes. Until a server
    answers that copy may be the only place with the last messages that one opens, so
    nothing overwrites it and the window names it. The one from before the app stays. A
    copy that a cut has left behind is made anew only if a server answers and goes on at
    the next start. Of what a copy replaces, the last stays in `before-app/replaced` for
    the same 14 days; if the power goes between the two steps, it comes back first.
  - A server gets two minutes for its first answer, and ten if it doesn't end again
    and again: a new version may write a large store anew. Ending once says nothing.
  - If an old program doesn't run any more, perhaps because it doesn't open the newer
    data, it is the app after all, for all of them (`only_on`). One that is broken there
    waits for a new version, and the window says which; the others run. Not if it is the
    app's server that ends again and again: then what is there goes on with the old
    programs, and the next start tries the rest again. Another version of the app tries it
    with its own server then, and goes back again if that doesn't answer either.
  - `inbox setup --undo` goes back later, for good. The copy isn't used for that, it
    would lose what came since: if an old program doesn't open the data any more,
    everything goes forward to the app in the same way. Who wants the copy finds it for
    those 14 days in `~/Library/Application Support/local-inbox/before-app/data`.
  - If only the login to the server is lost (`owner.json`), the window shows the first
    screen, but it logs in again and takes over as usual. Without the password in
    `owner-password` nobody gets at the chats: it says so and makes no new one.
  - `tests/takeover.sh` and `tests/takeover-trouble.sh` go through all of that with the
    real programs. `setup/every_move.rs` goes through every order of a few starts, cut
    off after each step, on a made-up Mac ([how](research/2026-12-31-every-move.md)).
- **Deleting everything** (`setup::uninstall`) looks at all three folders before it
  touches anything. Each has to be called `local-inbox`, hold what Corvy puts there,
  and be no link; an empty or strange path or variable stops it. Then the accounts
  are logged out, the services stopped, the folders moved to the Trash.
- **Updates** (`app/src-tauri/src/updates.rs`): Tauri's updater, one question a day
  to `latest.json` of the newest release on GitHub, signature checked against the
  key in `tauri.conf.json`, and the version and processor against what was announced and
  what this Mac runs. Without a key there, the app has no updates.
- **A release** is built by GitHub for both processors, without keys
  (`.github/workflows/build.yml`), then signed, notarised and packed on the
  maintainer's Mac (`scripts/release.sh`). Why: [research](research/2026-12-28-install.md).

For tests, `LOCAL_INBOX_DATA`, `_SECRETS`, `_LOGS`, `_AGENTS` and `_LABELS` put a second
installation next to the real one (`tests/setup.sh`): all five or none.

## Files

| Path | What |
|---|---|
| `~/Library/Application Support/local-inbox/bin/` | the programs built from source; with the app only a link to its `inbox` |
| `~/Library/Application Support/local-inbox/tuwunel/` | server config and database |
| `~/Library/Application Support/local-inbox/bridges/<name>/` | bridge config, registration, bridge database |
| `~/Library/Application Support/local-inbox/appservices/` | registrations Tuwunel loads (`appservice_dir`) |
| `~/Library/Application Support/local-inbox/index.sqlite` | the search index (WAL), and what only you can say: your spaces (`spaces`), which chat is in which (`workspaces`), which are settled, snoozed, muted or pinned (`places`) and which are locked (`locks`). A new sync can't bring those four tables back |
| `~/Library/Application Support/local-inbox/settings.json`, `agent-access.json` | what the user has set, and what agents may not read |
| `~/Library/Application Support/local-inbox/outbox.sqlite` (600) | what was written and not sent yet, by chat, and the numbers of all messages that went. Until the end of 2026 this was `drafts.json`, which stays there empty |
| `~/Library/Application Support/local-inbox/window.lock`, `sending.lock` | empty; who has them locked is the window, and the program that sends |
| `~/Library/Application Support/local-inbox/speech/` (700) | the speech model, 550 MB, named after its checksum; `.part` while it is loaded, gone when `voice-text` is turned off. Not there if Sokki writes voice messages down |
| `~/Library/Application Support/local-inbox/maps/` (700) | only with `maps` on: the squares of the map that were loaded, 300 MB at most; deleted when it is turned off |
| `~/.config/local-inbox/` (700) | owner password and access token, registration token, double-puppet token; `work.md`: what counts as work for you |
| `~/Library/Logs/local-inbox/` | logs; in `window.log` is what was behind something the window said (`says.rs`) |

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
  from it. In the index a network is called like its bridge's folder, and everything else
  goes by that name: what agents may see, the folder itself, the logos. Three bridges call
  themselves something else there (`slackgo`, `facebookgo`, `instagramgo`), so
  `config::network` translates, by the bridge's bot if need be (`@slackbot`). An index
  from before is put right when it is opened; who only reads before that gets a view with
  the right names (`read_networks`).

## The index

`inbox index` long-polls `/sync` as the owner and writes rooms, members and
messages into SQLite, then pages back through each room's history with
`/messages` until it reaches the start. Agents and the app read the index. Agents
write only which space a chat is in; the app also writes where you put a chat, the
corrections you take back in a voice message and your own reactions, and the
commands below what the app would. If the
indexer is not running, `inbox mcp` runs one sync pass itself before answering.

**Who is typing** (`typing.rs`, in the app `src-tauri/src/typing.rs`) isn't in the index
and agents don't hear of it: it is over in seconds. While the window can be seen, the app
long-polls `/sync` itself with a filter that lets only `m.typing` through, and tells the
window who it is. This asks no network for anything. The networks send it by
themselves, WhatsApp only while the user counts as online there. The bridges take it back
after 15 seconds at the latest, but the server passes that on only with the next thing
that happens, so the window forgets it by itself after 18.

**Who is online on WhatsApp**, when they last were, and who is typing there, WhatsApp tells
only to somebody who is online too. That costs something: others see the user online, and
their phone gets no notifications meanwhile. So there is a switch for it
(`whatsapp-online`), on from the start; if the settings can't be read, it counts as off.
`viewing.rs` has the bridge told (`viewing_chat`) only while a WhatsApp chat is open in a
window with the keyboard, and somebody is there: no key and no mouse for a minute, a locked
or dark screen and sleep end it, and so does the folder of the locked chats when it shuts,
if the chat is one of them. It is said again every 40 seconds; if Corvy is gone all at once, the bridge ends it a minute after the last time it
answered. If the bridge takes longer than 3 seconds to close the chat, it may break off and
not tell WhatsApp, and it ignores being told the same again. So then the chat is opened and
closed anew until there is an answer, also while Corvy quits. For a chat that is open for
less than a second it isn't told, because the bridge asks WhatsApp for the picture and the
members of each one.

The bridge drops what WhatsApp says about who is online, and about chats the user locks on
their phone. So `bridges/whatsapp` starts it: a `main.go` of ours that runs the unchanged
bridge as a library and adds a listener of its own to its connection. It is built inside
the bridge's source. Config, login and database are the bridge's own, so the ordinary one of
the same version can take over at any time, and back (`tests/bridge-back.py`); an older one
can't, as always, once a newer one has changed the database. The build stops if the bridge's
own `main.go` isn't the one ours was written after. Which state of the folder a bridge was
made of stands in it: `build-app.sh` builds it anew if that is another one, and
`check-app.sh` doesn't let the app pass.

- **Online** (`person.go`): `GET /_matrix/provision/corvy/person/{room}?after=N` waits up
  to 25 seconds for something newer than N; -1 is for a chat that was just opened.
  WhatsApp is asked only about the person in an open chat, never about a group, and at
  most once a second, however fast somebody goes through their chats. What it says is kept
  only in memory, until the connection is gone or nobody has asked for a while, and neither
  that nor the question is in the bridge's log. `person.rs` asks as long as the bridge has
  the chat open, and tells the window nothing of a locked chat whose folder is shut. When
  the bridge ends, it waits for what is still being answered, and macOS gives it 5 seconds
  for all of it, so a question ends then at once. After a new connection the bridge says
  that the user is offline; `connection` changes then, and the app opens the chat anew
  before it asks again. From the ordinary bridge comes a 404, and the window shows nothing.
- **Locked chats** (`locks.go`): a state event `org.local_inbox.locked` from the bridge's
  bot in the chat's room, `{"locked": true}` or `false`, with each change. What was
  locked before is read once per login, from the collection in which WhatsApp keeps it,
  with the login's keys, but without touching how far the bridge has read it. If the
  connection breaks meanwhile, the next one tries again, three times at most; if WhatsApp
  refuses, that's it. It is read once more when the bridge itself had to read that
  collection anew, and when the ordinary bridge ran in between. `corvy-locks.json` beside
  the bridge's database has what is known and which room was told; whoever deletes it only
  makes it read once more. A room that doesn't exist yet is looked for every 5 minutes.
  WhatsApp names somebody by their number or by a hidden id, and a lock that came under the
  one may be opened under the other: it is one chat, and what was said last counts.
- **A new room for a locked chat** (`bot.go`), say after it was deleted, has that event from
  the start, or it would be open until it is told. For this our program stands in for the
  bridge's bot and adds the event where it makes a room; all else the bot does itself. If
  looking it up fails or takes longer than a second, the room is made without it and told
  1, 2 and 4 seconds after the message. A test reads the source of the bridge and its library
  for places that want to know what the bot is, and fails if a new version has another one.
- **What stays open:** after a new login the rooms are there about a minute before it is known
  which chats are locked. And whatsmeow doesn't pass on a change that takes an entry away
  instead of setting it to open; such a chat stays locked until all of it is read anew.
  If all is read anew and a locked chat isn't there any more, while another lock is under a
  name of which the bridge doesn't know yet whose it is, it may be the same one. So it stays
  locked until that turns out, at the latest with a message in the other chat; then it opens
  if it was somebody else. Until then it may be locked too long; locking and opening it on
  the phone ends that.

**Contacts** (`contacts.rs`) are worked out when asked for, from the members and
messages in the index and from the address books in the WhatsApp and Signal bridges'
databases, which are only opened for reading. Nothing of it is stored, and no network
is asked ([why not over their API](research/2026-12-29-contacts.md)). One phone number
is one person. `cli.rs` has the commands that read, `inbox mcp` the same answers as
tools. Both leave out what the user keeps from agents (`agent-access.json`): a hidden
chat, everyone known only from hidden ones, and people in the address book whose own
chat is hidden, also if the user has left it. In doubt a chat counts as one with a
single person, and an entry with the same name as theirs. What can't be seen: the
network doesn't say whose number it is, and the user saved them under another name;
then the address book still has them, without a word about the chat. Both say how much
is missing, always the whole number, and answer about a hidden chat as about one that
doesn't exist, so that nobody can find out who it is by asking. `--include-hidden` is
for the user, and scripts that must know about every account need it
(`remove-bridge.sh`).

**Locked chats** (`locks.rs`, table `locks`) are hidden by default, not by asking: the
condition for "a chat" that every query has (`A_CHAT_SQL`) leaves them out, and a
connection to the index gives out what is in one only after `show_locked`. Only the window
calls that, while the folder is open (`app/src-tauri/src/locked.rs`): macOS asks for Touch
ID or the password (LocalAuthentication, `deviceOwnerAuthentication`), and it shuts when
the user leaves it, when the window or its page goes and when the screen is locked, which
macOS says at once and which is looked at again whenever something is read. Nobody
else can open it or take a chat out, also not with `--include-hidden`. They count as left
out for agents, so that one can say that something is missing. The Mac without a password
locks nothing: nobody would get it out again.

While the folder is shut the window can't do anything in a locked chat either. Each of its
commands goes through `guarded`, which looks whether a chat or a message is named that is
shut; six may go on, and `ANYWAY` has the reason for each. A test reads the list of commands
and what they take from the code, so a new one can't forget it. Drafts, and what is on its
way, come to the window only when the folder opens. Until then `Shelf` remembers which drafts
the window didn't get, and nothing the window writes down for such a chat takes their place
(`fields` and `keep` in `shelf.rs`). What was dictated in one before a restart is written down
only then, too, behind its draft. And of a message that is still going there the window hears
what becomes of it, without its words.

An agent's session from before this version (`inbox mcp`, or another program's `inbox door`)
would go on reading locked chats, so the first lock ends those, once (`end_old_sessions`). It
finds them by the program behind a process, not by the words of its command line, and ends
each by its number (`processes.rs`). If one can't be ended, the next lock tries again.

`locks` keeps two things apart: what you said here (`here`) and what the network said last
(`there`). `locked` is worked out from them, and the one thing to ask for:
`SELECT room_id FROM locks WHERE locked`. What you locked here only you open again, whatever
happens on the phone. If two accounts of yours have a chat with the same person, locking one
locks both; unlocking one leaves the other locked, as you haven't seen that one.

What is locked is the chat, not its room here. A chat that was deleted on the phone gets
another room with the next message, and so does every chat when an account is connected
anew. Each room says which chat of its network it is (`m.bridge`, kept in `rooms.channel` and
`rooms.login`), and if you have locked that one in another room, the new one is locked in the
same step in which it comes in, before a message of it can be seen (`is_chat`). On WhatsApp
a person has two ids, their number and one that hides it, and on Signal one that stands for
their number until they answer. Which belong together only the bridge knows, so its database
is asked; if it can't be read, the new room is locked rather than not. So that a new version
of a bridge doesn't make that the rule, `scripts/check-bridge.sh` puts the same questions to
its tables before it is built. The bridge may learn only after a room was made who it is with.
So with each news from the server it is asked again about the chats you have locked
(`still_one_chat`); what came into the other room before that could be seen. What is left
open: a room you had left before this version, if the server doesn't say any more which chat
it was.

WhatsApp tells every linked device which chats are locked, but the bridge drops it
([what WhatsApp gives](research/2027-01-01-whatsapp-data-and-presence.md)). So our start of
the bridge listens for it and says it in the room (`locks.go` and `bot.go`, above), and the
index takes it from there: a state event `org.local_inbox.locked` with `{"locked": true}`.
It has to come from the WhatsApp bridge's own bot, in a room of WhatsApp (`locks::heard`);
anything else, and whatever isn't clear, opens no chat. It counts when it changes there, so
a chat you have unlocked here stays so, and it is about the account that says it: another
one of yours may have a chat with the same person. A new room brings its lock with it, among
the state it is made with: until it is said, the chat is open here.

Pictures stay on the Matrix server. The index holds their addresses (`mxc://…`):
a chat's in `rooms.avatar`, a person's in `members.avatar`. The app asks the
server for a 96-pixel version (`media://localhost/picture/<address>`) and keeps
those in memory. Agents don't get the addresses.

A message's own picture, sound or video is `media://localhost/<message id>`. A player
asks for it in parts, but the server only gives whole files, so the last ones it asked
for stay in memory, up to 64 MB. For the first picture of a video the whole file has to
be read, as the bridges send none. So the window does it once, when the video can be
seen, and gives the app a small JPEG for the table `stills` (`keep_still`). From then on
it is `media://localhost/still/<message id>`. It goes with the message, and counts only
for the file it was made from. WebKit draws it, not the app: it reads files from
strangers in a sandbox, and has a picture of exactly what the window can play
([how, and what went wrong before](research/2026-12-30-video-stills.md)).

What a bridge can't bring over comes as a line in English ("Old photo. Media will be
requested…"). `bridged.rs` makes the thing out of it that it was, with the words people
wrote: its kind, and in `events.missing` why its file isn't here, `phone` (the network's
app may have it) or `gone`. If the file comes later, with an edit, the message has it.
WhatsApp sends some videos twice, in two formats, and the bridge can't read the second:
`copy 19` and the like, which stands under the first one (`replaces`) and shows only
where that one never came. `events.info` is what the message says about its file: size,
length, width and height, whether it is a GIF. What an older Corvy put into the index is read
once more from the Matrix server, 1,000 messages or 3 seconds a round, newest first
(`renew.rs`); no network is asked, and no chat wakes or moves for it. Who is on a contact
card becomes the text of its message, above what someone wrote with it. Every kind, and what happens to it:
[research](research/2026-12-29-kinds.md).

Several pictures shared together are several messages, in the index and for agents. No
bridge says which belong together, so only the window puts them into one album, by who
sent them and when (`app/ui/album.js`, [research](research/2026-12-29-albums.md)). For
that it gets the time to the millisecond, and of a deleted picture that it was one.

A reaction is an `m.reaction` event, and taking it back is a redaction of it
(`react.rs`). A reaction is a message in your name, so there is no MCP tool and no command
for either: only the app can do that, and a program that you have let in ([the door](door.md)). Which ones a chat takes is said by its
bridge in the room's state (`com.beeper.room_features`) and kept in
`rooms.reactions_each`, how many one person can give (0 none, 99 no limit), and
`rooms.reactions_only`, the list if there is one. Without that state there is no
button. The window has the first six emojis per network (`OFTEN` in
`app/ui/react.js`), because no bridge says those.

The app writes your reaction into the index as soon as the server has it, so it
shows at once; the same event coming back through `/sync` changes nothing. Where
one person has one reaction, the newest one of each person counts, whatever is still
stored: the bridges redact the old one only when the new one has arrived. Without a
login the bridges drop a reaction without a word, so the app asks for it first
(`can_send`). If a network refuses one, the bridge's bot answers the event with a
notice. The indexer then takes the reaction out again, or puts back the one that
couldn't be taken back; `reactions_over` keeps those for a day for that. Notices
from anyone else do nothing.
Details and sources: [research](research/2026-12-29-reactions.md).

How far a message of yours got comes in two ways (`marks.rs`). A read mark (`m.receipt`)
says up to which message someone has read a chat; the newest of each person is in `marks`,
beside one at a message that isn't here yet. It counts for an earlier message only if that
one arrived: the bridge said so, somebody's mark was at that very message, or it came from
the network. Where nobody said so, nothing is claimed: a wrong "read" is worse than none.
What a bridge says about one message (`com.beeper.message_send_status`: sent, delivered,
failed, or failed without saying how sure it is) is in `arrivals`. Neither is a message: nothing in `events`, no chat's time, no
count of unread ones and no place in the list changes for it. From both the window gets
`got` with each message of yours, and in a group how many have read it, counting only who
was in it by then (`members.since`); who it was it asks for when you click (`read_by`).
`ticks` says whether a chat's network tells more than "sent", so that the window keeps room
for the ticks; they change where they stand, and neither a bubble nor a row is drawn anew
(`app/ui/ticks.js`). Where nobody said anything there is no `got`: a
message from before, or a network that knows only "sent". Agents don't get it, and of a
locked chat the window does only while the folder is open; before a bridge is ended it may
still send what is on its way there. The marks of every chat are asked for, 40 chats a
round, when an older version has gone on with the index and passed them over: `marks_heard`
is the `next_batch` up to which this one has heard it all. What each network tells:
[research](research/2027-01-01-sent-delivered-read.md).

What its **network refused** is `failed` if it is sure that the network hasn't got it:
the bridge says so, with a reason it finds before it gives anything to the network
(`marks::NEVER_WENT`). Else it is `unsure`: no answer came, or the no may have been only
for the last of several tries. `app/ui/refused.js` says so below the message, and leaves
out the bridge's own line about it, but only while both are loaded; agents go on reading
that line. Once the message arrives after all, the index has the line no more
(`still_says`). *Delete* takes it out of the chat (`marks::take_out`). *Try again* hands
the same words and files to the queue as a new message with a new number that knows
which one it is for (`Out::replaces`). In the step in which it has gone, `outbox.sqlite`
notes that the old one has to leave, and `door::clears` takes it out, however long that
takes and whoever ends meanwhile, each for itself. Until then the window doesn't draw the
old one, nor if the server won't ever take it out: that stays noted and is tried again at
the next start. Else its button would send it twice. So one
of the two is always there: a new one that has lost its file ends, and the old one,
which has it, is drawn again. No bridge has a number of the network for such a message,
so taking it out deletes nothing anywhere else, and since nobody ever had it, no
"Message deleted" stays. Both are refused for what is `unsure`.

A **place** in a message is its coordinates in `events.geo`, checked once
(`place.rs`), and the name and address the bridge wrote into its text. Agents get it
as `place` wherever they may read the chat. WhatsApp's bridge says only where a live
location began, never where it went, so the window says "was here at", never "is"
([what the networks pass on](research/live-location-2026-12.md)).

What came along with a **link**, a title, a few words and a picture of the page, is in the
message itself (`com.beeper.linkpreviews`); the app that sent it looked it up. `links.rs`
keeps the first one that says anything in `events.link`, and gives it out only with a text
that has its address. The window asks for its picture as `media://localhost/link/<message id>`;
the first bytes say what it is, and only pictures go through.

A **poll** is a message with its question and answers (`org.matrix.msc3381.poll.start`, kept
in `events.poll`); each vote is an event of its own that says all that person chose, and the
newest one of each counts (`votes`, `polls.rs`). An empty one takes the vote back. Votes wake
no chat and count as no message. An end counts only from whoever asked. When you vote, the
window shows it at once and sends it in the order you clicked (`vote`); the index has it as
soon as the server does. If the network refuses it, the bridge's bot says so, as with a
reaction, and the one before counts again. Polls from before Corvy knew about them are read
again together with their votes (`renew.rs`).

A click in the moment in which a message moves another answer below the pointer votes for
none (`meant.among`, as `aimed` in the list): a vote is seen by everyone in the chat. If the
server gave no answer to a vote or a reaction, it is asked the same again under the same
transaction (`matrix::settled`), which settles whether it was done. If nobody can say after a
few seconds, the window says just that, never that it wasn't sent.

For a poll that is older than its room (`rooms.created`) the votes from before are unknown,
and it says so (`votes_missing`): Signal's bridge has none, and WhatsApp's brings them with the
history only with `extev_polls: true`, which makes polls another kind of event. That is off
here, and wouldn't help chats that are copied already.

Who **runs a group** is in the power levels of its room: the bridges give an admin 50 or more
(WhatsApp's creator 75), anyone else 0, and their own bot 9001. `rooms.admins` keeps the ids,
read once for the rooms that are there (`fill_features`) and then from what changes.
`Reader::group` gives the window the description and the people (`app/ui/group.js`).

The **map** behind it asks someone outside, unless the user turns the setting `maps` off
(`map.rs`). The window says which place it shows; Rust
works out the block of 12 × 12 squares of a fixed grid it is in and loads all of it,
in a fixed order, from `tiles.openfreemap.org`. So the service learns an area 4 to 20
kilometres across, depending on how far north it is, and the Mac's internet address.
Whoever sent the place can learn a little too: the squares come through Cloudflare,
which says in its answer whether it had one already, and in which city.

macOS's `curl` does it, without settings from outside, over https only, without
following a redirect, with a limit for each square, for all of them and for the time.
Only what arrived whole is kept. While it loads, `map.rs` looks twenty times a second
whether maps are still on and Corvy isn't quitting, and ends `curl` otherwise; only a
Corvy that is killed leaves it to finish. Addresses are put together from checked
numbers and the name of the newest map; nothing from a message goes into one. A map
loads when its card comes into sight, one after the other and on a thread of its own.
`map.js` reads the squares (vector tiles) and draws them on a canvas;
they are data from others, so what is damaged or much too full is left out, and names
are drawn, never put into the page. Only maps in sight are drawn. `app/tests/town.mjs` makes squares of a made-up
town, so tests ask nobody. **Open in Maps** hands the coordinates to Apple's app.

Files are sent by the app alone as well (`files.rs`; `attach.rs` in the app). The window
never gets a path or the right to read a file. It says which way one came: `drop`,
`paste` or `pick`. Rust then takes what macOS says was dropped, copied or picked, and
gives back a number, a name and a size (`attach`). The fourth way is a message whose file
goes on into another chat: the window says which message (`pass_on`), Rust looks up
whether it can go and what the chat takes (`passing.rs`) and gets the file from the server
on this Mac. A picture, a video and a voice message get a name that says only what they are,
since their own can say when they were sent and on which network. From there on it is a file
like any other. A program that you have let in can pass one on the same way
([the door](door.md)). What others sent is only opened in a sandbox, a voice message too
(`corvy sound-plain`), and so are the programs of macOS that do it: `avconvert` and `afinfo`
have no network, no clipboard and no settings of other programs, and read, of what is the
user's, this one file (`files::confined`); `qlmanage` has a sandbox of its own. `make_ready` copies the file into a
folder only the user can read (`corvy-files` in the temporary folder, emptied when Corvy
quits or starts) and turns it into something the chat takes, so what doesn't work shows
before anything is sent. The small pictures come from `media://localhost/attached/<number>`.
`send_files` takes numbers, and only of files that were put into that chat.

What a chat takes is in the same state event as the reactions, field `file`, and kept in
`rooms.files_taken`; without it there is no paperclip. The local server has a limit of
its own (`max_request_size` in `tuwunel.toml`), asked for before each file.

- A **picture** is drawn anew by a process of its own (`corvy picture-ready`) in the
  sandbox that text recognition uses, and only the pixels are written: that is how the
  place goes, and how a broken picture can do no harm.
- One that **moves** (GIF, WebP) keeps its pictures as they are, and only them
  (`moving.rs`): notes, comments and unknown parts are left out.
- A **video** is written anew by `avconvert`, only packed anew if it is H.264 already.
  Then a track of notes can stay, such as where a drone was at each moment; so what comes
  out is looked at (`video.rs`), and with anything beside pictures and sound it is not
  taken. `qlmanage` draws its small picture, which the bridges can't do without ffmpeg.
- **Everything else** goes byte for byte. What can't be read, but is a picture or a video
  by its first bytes or its name, is refused and not sent as a file, because then the
  place would go with it. So is a TIFF with several pages.

What belongs to a message is settled when Send is pressed: the cards there, and those
that are still on their way. Each file is a message of its own, and the text goes with
the first one if the chat takes that, else before it. As with reactions, a bridge says
when something failed, never when it arrived. Details and sources:
[research](research/2026-12-29-files.md).

**What you send** stands in the chat in the moment you press ↩ (`outbox.js`), before
anyone else knows of it. Only then does Rust get it (`post`), which answers once it is
written down, and nothing in the window waits for that. When the index has the message,
the real one takes the place of the one that was drawn: `events.txn` keeps the number
the window gave it, so it is known by that, never by its words.

`outbox.rs` has a queue for each chat. One message goes after the other, in the order
they were written, and one chat never waits for another.

- **Nothing twice.** The number of a message is its Matrix transaction for good. What
  goes out is written down right before (`unsure`), and after a broken connection, a crash
  or a restart exactly the same goes again: the server knows the number and only says
  that it has it.
- **Nothing lost.** From ↩ until the server has it, a message lies in `outbox.sqlite`
  beside the drafts. If that file can't be written, the window sends all the same, and
  says that what waits is lost if you quit. The same goes for what you take back
  then: it says that it may be sent at the next start. A recording outlasts Corvy, so what
  became of its message is written down beside it first (`note`).
- **In every order.** A test goes through all orders of a few messages and what may happen
  to them, a crash at each step included ([how](research/2026-12-31-every-order.md)).
- **Nobody answers**: it is tried again for a minute, with longer and longer pauses.
  Then it says "Not sent", with Try again and Delete, and so do those behind it, because
  they were waiting for it. One Try again sends all of them. Any new ↩ in that chat wakes
  the queue as well.
- **The server says no** to one: only that one stays, the others go on.
- **What may have arrived is never called not sent.** That is so if no answer came, and
  also after an answer that tells of trouble inside the server (500 and up): Tuwunel may
  have stored the message before that. It says "This may not have been sent", in the list
  "Maybe not sent", and so it does when you take it back or delete it.
- **Late.** If the Mac slept or Corvy was closed for ten minutes or more since ↩, also
  while a video was made ready, a message doesn't go by itself any more: by then you may
  have said it elsewhere. One that
  only waits behind a long video, or for its files, goes however long that takes.
- **Files** go while you write on. Their copies end with Corvy, so after a restart a
  message whose file wasn't at the server yet says so. If there were words with it, the
  button says "Send only the words". For files that aren't here at all yet, because Photos
  still loads them or they come out of another chat, it holds a place (`waits`).

**Who sends** (`sender.rs`). Several of Corvy's programs can hand over messages, take them
back or try them again, by what lies in `outbox.sqlite`. Only one sends: while a window is
open it is the window, as only that has the files, else `inbox index`. Two locks (`flock`)
say who it is, and macOS lets go of them when a program ends, however that happens:

- `window.lock`: a window has it as long as it runs. It takes it in one step with
  `outbox.sqlite`, and only in such a step does anybody else look whether it is free.
- `sending.lock`: whoever sends has it. A window that opens knocks (a change in
  `outbox.sqlite`), the other program waits for the answer to what is out, and lets go.
  Once the window has ended, that one sends again three seconds later, so that an update
  or a restart changes nothing.

Only the window can say something that isn't written down. So the other program sends
nothing it can't write down first, and neither does the window if another program handed
it in: that one could take it back meanwhile. What became of a file only the window says.

- **A voice message that wasn't ready yet** when the window closed waits for the next one, as
  only the window can make it. Opened within ten minutes, also after an update, it goes by
  itself. What was written after it in that chat waits behind it, and goes once those ten
  minutes are over.
- **If whoever sends hangs**, a window that opens waits for it, and after a minute says why
  nothing goes (`says_if_another_hangs`). It never sends beside the other one: the order would
  be gone, and maybe twice the same.

`inbox index` also knows what has arrived: if an answer got lost and the same message
comes in with its number, "This may not have been sent" goes away by itself (`finds`),
also in a chat you don't open. The window learns it from `outbox.sqlite`.

**Other programs of the user** send through `inbox door` ([its lines](door.md)). They start it
and talk to it over stdin and stdout, so there is no port, and they never have Corvy's login.
What they hand in lies in `outbox.sqlite` with the rest and goes the same way: the same queue,
the same number for good, the same order.

- **Each has a key it made itself**, and the user says yes in the window. Corvy keeps a
  checksum of it in `outbox.sqlite` (`programs.rs`), beside what waits. So a key ends in one
  step with its messages: what isn't out in that moment goes nowhere by itself. The window
  hears of a question through the file, like of a message, and is the only one that answers:
  there is no command for it, on the command line either.
- **What doesn't lie on the shelf** (settings, where a chat stands, what was read, accounts) is done in a
  thread of its own, `door/beside.rs`: a busy index or a server that is slow holds up nothing the
  user writes. `read` is only passed on for the newest message, because Tuwunel sets the count of
  unread ones to 0 whichever message it is told about (`read_markers.rs` in its source).
- **A file is made ready at the door** (`door/files.rs`), by the same hands as one from the window,
  and given to Corvy's server before the message lies on the shelf. So whoever sends needs no
  file for it, and it survives every end: of the window, of the door, and of the program that
  handed it in. Only what comes for the same chat waits meanwhile.
- **The door remembers nothing.** Each request is one step with `outbox.sqlite`, which checks
  the key, the number and what becomes of it. It may end at any time, like whoever started it.
- **What a program hears of a message** lies beside it as well and has a number that goes up
  with each change, whoever changed it: the window, the program that sends, or a bridge that
  says minutes later that the network refused it (`hears_refusals`).
- **A message that may have gone with another login** isn't tried again by itself. The server
  knows a number only for the login that gave it, so after setting Corvy up anew the same
  message could arrive twice. It says so, and *Try again* sends it.

**What the user says** is recorded by the app (`recorder.rs` and `voice.rs`, in the window
`voice.js`). **Dictated** (`dictate.js`), it becomes words in the reply field and is never
sent as a sound (`to_text` in `about.json`; `voice::ready` refuses it). **As a voice message**
it is a file like the others; that is only offered if `voice-record` is on. Both are kept in
the same way:

- **It is recorded here.** `record` asks macOS for the microphone at the first press, never
  before, and starts. A recording has a folder of its own, `recordings/ID` in the data
  folder, only for the user to read: `sound.wav`, `ready` (what will be sent) and
  `about.json` with the chat and the length. It is gone once it is sent or thrown away, or
  once its words are written down in the draft.
  Throwing it away counts at once, before anything is measured or encoded (`discard`:
  `about.json` is called `over.json` then), and can be taken back for six seconds, unless
  Corvy ends meanwhile. Quitting waits two seconds at most for the microphone to stop.
- **Nothing listens once its line is gone from the window, or the screen is locked.** While
  the window is minimised, covered or in another Space the recording goes on, and macOS
  shows its orange dot. For its first ten minutes the screen doesn't go dark by itself
  (`Awake`, `pmset -g assertions` shows it): while you speak you touch nothing, and the lock
  would cut you off. Each press has a name and counts once.
  The listening thread asks every 50 ms whether that press is still wanted (`wanted`):
  not if you called it off, closed the window, or the page was loaded anew. No lock is
  involved, so nothing on the main thread waits for the microphone. The window ends a
  recording whose line is no longer on the screen, whatever took it away (`inSight`), and
  ⌘D ends it whatever lies on top. It also ends when the Mac has slept (`Instant` stands
  still then, so two clocks are compared), when the screen is locked or another user has it
  (`CGSessionCopyCurrentDictionary`, asked once a second), when the time of the microphone
  stands still for three seconds or doesn't begin within ten, and after the longest a chat
  takes; then the window says why.
- **Nothing that was said is lost without a word.** `"seconds":null` in an `about.json`
  means that it is being recorded right now, or that Corvy went down in the middle; then
  its head is mended at the next start (`sound::mend`) and it waits in its chat with all
  that was said, and a notice names the chat. An app can be swapped while no `about.json`
  says so. Only a file without any sound, or with less than 0.7 seconds of it, is a slip
  and goes. If it can't be read, or the disk is full, it waits with the reason, and the
  next try may work. If its `about.json` is broken or gone, nobody knows the chat; it isn't
  put into another one, but a notice offers to show it in the Finder (`show_lost`).
- **Dictated words** come from `write_down_dictated` in the crate `inbox`: Sokki gets the
  file itself, else `corvy-speech` does it, this time without stepping back behind other
  programs, because the user sits there. A Sokki in a meeting isn't asked, it would answer
  after it. Before anyone listens, `can_dictate` says whether somebody could write it down
  now, and if not why. Whoever fails is tried with a second of tone afterwards, without
  anybody waiting for it: a Sokki that can do nothing at all is noted in `state`, and Corvy
  loads its own model. Several are done in the order they were said. The window puts the
  words where the cursor is, once the user has stopped typing for 0.7 seconds and never
  within a word, writes the draft down and only then has the sound deleted
  (`detach`): if Corvy ends in between, the words come once more, never not at all. ↩ sends
  nothing while words are on their way.
- **The bridge says what a voice message is.** The same state event as for files has an
  entry `org.matrix.msc3245.voice` with formats, size and length. Corvy takes the first of
  Opus in Ogg, AAC and AAC in MPEG-4 that the network keeps as it is (`Way` in
  `crates/inbox/src/voice.rs`), and macOS encodes it (`sound.rs`); no ffmpeg. Without the
  entry there is no button.
- **It is a file from its first moment**, under one number for good. So it can be sent
  before it is ready, also in the middle of recording: whoever needs it whole first, the
  window or its message, ends it (`Recording::finish`). The number is also that of the
  message and its transaction. Whatever happens on the way, it arrives once, and as there
  is no other copy, a message that is taken back leaves it in the field.
- **It goes without a caption.** Words beside it are a message of their own, before it.
  What was said in it is written down like in any other voice message, for the user alone.

Only the window's program may use the microphone (`app/src-tauri/Corvy.entitlements`, given
to it by `scripts/release.sh`); `scripts/check-app.sh` refuses an app where the server, a
bridge or `inbox` may. `LOCAL_INBOX_MICROPHONE` names a sound file that is heard instead,
or `denied`. No test listens: under `LOCAL_INBOX_SELFTEST` the real one is refused, also
because anyone with a shell can start a test, and it presses buttons. Details and sources:
[research](research/2026-12-28-sending-voice-messages.md).

**What was written** outlasts a restart (`shelf.rs`): the text in the field and the
id of the message it answers, written down at most 200 ms after the last letter. Files
that wait in the field aren't kept. It lies in `outbox.sqlite`, with the messages on their
way, and what lies there counts: each change begins with it, in one step, so several of
Corvy's programs can be at it. In memory is only what couldn't be written down.

- **What is over** leaves its number and what the server calls it, for good; its text goes
  a minute later. So no number is ever taken for a new message.
- **If it can't be read** when the window starts, the window doesn't know the texts in it.
  They stay for the next start, whatever is written or sent in those chats meanwhile.
- **If it is broken for good** it stays where it is and as it is, and `outbox-2.sqlite` takes
  its place, then `-3`: the last one in a row counts. Whichever program finds it so makes the next, two
  of them make the same one, and what was written in the moment before counts only if it still
  is the last. In the new one lies what the window has to say about it, also hours later (`says`).
  What the window still knows it writes down there anew, in all chats: what waits, the numbers
  of what has just gone or was taken back, and the drafts. Who may write in the user's name
  stood in the old one, so each program asks anew, and what it had handed in before the user
  sends or deletes.
  The old one isn't renamed: others have it open, and SQLite's log beside it has a name, not a
  number. While the name changed hands, a program that opened the new file took the old one's
  log, and one was ended by macOS because its memory was cut off.
- **Its version** (`user_version`) goes up when an older Corvy would lose or misread
  something. An older one then leaves it alone and says so.
- **`drafts.json`**, where all this lay before, is taken over at the first start
  (`drafts.rs`). The file stays, but empty: a Corvy from before that is put back finds
  nothing in it that it would send again.

**The window can be loaded anew** while Corvy runs: macOS ends the process of a page that
crashed or took too much memory, and Tauri loads it again. The menu macOS shows on an
empty spot of a page would do the same, with the line Reload, so it comes only where you
write and on selected words or a player (`reply.js`). What was being sent goes on
in Rust, and `outbox` tells the new page what is on its way. Tauri also repeats a command
whose answer was cut off that way: a number that is known isn't taken twice. Only files
that were still being fetched are lost with the page; their words are in the field again.

Known, and left as it is:

- Two copies of the app on the same data: the first one sends, also what is written in the
  second. Files put into the second don't go, and it says so.
- A file that is slow to copy, from a network drive, holds up files in other chats: they
  are made ready one after the other.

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
- **Voice messages**: fetches the sound from the local server, has it written down
  and stores the text as the message's text (`events.body`), so search finds it. Two
  can do that (`Writer` in `lib.rs`): **Sokki** if it is there, because its user chose
  how well and how fast that goes (it gets the sound as a file only the user can read,
  deleted afterwards); else, or when Sokki can't, **Corvy itself** (`speech.rs`, below).
  If one fails, that writer gets a second of a plain tone (`tests/tone.ogg`). If it
  can't do that either, or less than 1 GB is free, nothing counts as a try: the next
  writer has its turn; without one the settings say that nothing can be written down,
  and it is tried again every 15 minutes, with another message, and
  at once when the writer is another version. If it can, the message is to blame and
  is tried five times. Nothing counts while the server isn't well either, and nothing
  is written down while Sokki records a meeting. After
  each one the thread rests as long as that took. Then
  `sokki cleanup --json --local` makes the text readable, if this Sokki has it,
  with the names of the people in the chat as a hint; the words as heard stay in
  `transcripts.raw`, the words put right in `transcripts.fixes`. A result with fewer than half the words
  is not taken. Without Sokki's language model that waits; every hour it is
  looked for again. Sokki has none for Intel and offers it from 12 GB of memory on, so
  elsewhere the settings don't promise it (`model_fits` in `sokki.rs`). With `ask_claude`
  in `settings.json` (the setting `voice-check`), it is `--web` instead: the user's
  Claude Code checks the text.
  Chats and networks that are kept from agents are left out of that and tidied
  here, and so is everything while `agent-access.json` can't be read. Where the
  check fails, the message is tidied here and checked later, up to three times
  and once more when Claude answers again. Deleting a message deletes all of it.
  - **`corvy-speech`** (`crates/speech`) is a program of its own, because it opens what
    strangers sent. `sandbox-exec` lets it read the model and macOS's own parts, use the
    graphics chip and write into one cache folder: no other file, no network, no second
    program, no look at what else runs (a test tries each). In that folder macOS keeps what
    it made ready for the graphics chip, which takes eight seconds; it finds it by the
    `CFBundleIdentifier` that `build.rs` puts into the program, as nothing from outside
    counts for a signed one. Of a sound it takes two hours, and no less than 4000 samples a
    second, so that a small file can't become a huge one; of any answer, 1 MB. The sound comes through a pipe. It opens Ogg itself, as
    macOS 15 may not, has AudioToolbox decode it to 16 kHz, and runs Parakeet Ultra with
    [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), on the graphics
    chip or, on an Intel Mac, on the processor. It has at most four threads and a low
    priority, starts for each message and ends with it, so nothing stays in memory.
  - **The speech model** is loaded when there are chats, `voice-text` is on and nobody
    else can write: one file at one address on GitHub, by macOS's `curl` without any
    settings and with nothing that says who asks. It goes on where it stopped, leaves
    2 GB free on the disk, and is taken only if its SHA-256 is the one in `speech.rs`; that
    is looked at again if nothing can be written down with it. It stops when Sokki can do it
    or `voice-text` is turned off, and doesn't begin or go on over a phone's network or one
    that saves data (`network.rs`, by macOS's `nw_path`), unless by `inbox voice --load`.
    While it can't be loaded (no network, no such file, a full disk) messages wait, none
    counts as a try, the settings say why, and it is tried again every 15 minutes.
    Why this model, and what else was tried:
    [research](research/2026-12-30-speech.md).
- **Pictures** (JPEG, PNG, GIF, WebP, HEIC, told by their content): has Vision
  (`VNRecognizeTextRequest`, German and English) find the lines of text, joins
  the ones that were only wrapped and keeps the result in `picture_texts`, apart
  from the caption. It has its own full-text index, `picture_texts_fts`; `search`
  asks both. Lines Vision is less than 45 % sure of are dropped. Each picture is
  read in a process of its own (`inbox picture-text`) that `sandbox-exec` keeps
  from files, the network and other programs; that takes about a second on an
  M-series Mac. The indexer first reads a made-up picture that way. If that
  fails, it says so in its log and leaves pictures alone. Failed ones are tried
  three times; it only counts if the server is well and the made-up picture can
  still be read. Deleting a message deletes the text.
- **Sorting** (hourly, only if there are new chats, no meeting is being recorded
  and a third of the memory is free): starts llama-server on a random local port
  for some seconds and asks it, for each unsorted chat, work or private. It sees
  the title, the people and the last 25 messages. A chat with fewer than five
  messages is asked about again once it has ten.

A label is `you` or `agent`. An agent's label never replaces yours, nor one you
confirmed in the review. `inbox workspace` writes `agent`, and only with
`--user-asked` `you`.

## Spaces

A chat is in one space. `spaces` has their names and their order; `work` and `private`
keep these ids under any name, one the user made has its name in lower case. A chat
without a label is work on Slack, else private. The sorting knows only these two, and
does nothing while Work is deleted.

The index can still be used by a Corvy from before there were spaces, so going back to
one needs nothing done. `workspaces.workspace` still takes only `work` or `private`.
For a chat in another space it keeps the one of these two the chat was in before, and
`workspaces.space` has the other space. That one counts while `space_at` is the same as
`at`. An older Corvy writes `at` and doesn't know `space_at`: so what it sets later is
the newer choice, and wins. Both columns and the table are added when the index is
opened (`add_missing` in `store.rs`); nothing in it is rewritten. Times are in seconds:
what an older Corvy sets in the very second in which this one put the chat into a space
doesn't count. That takes both running at once.

A deleted space stays in the table (`gone`), and its chats keep pointing at it but count
as private. So Undo, or a new space with that name, brings them back. Another one can't be
given that name while there are such chats: they would be lost. On the command line
making it again needs `--user-asked`, because it was the user who deleted it.

A space in which every chat is kept from agents isn't listed for them, also if the user
has left those chats: its name would say something about them. It can still show when
someone makes or renames one: that a name is taken is said about hidden and deleted
spaces, too, because two of one name would be worse.

## Settings

`settings.rs` has the one list: name, words, where it is kept, and whether it
protects the user. The page in the window, `inbox settings` and its help are made
from it, and a test fails if a field of `settings.json` has no entry or the README
doesn't name one. Whether agents may read a network is in the same list as
`agents.NETWORK`, one for each network there is. The indexer reads the file before
each piece of work, so a change needs no restart and nothing more is begun after
"off".

The window and the commands change a setting through the same function. It holds a
lock while it reads and writes the file, and a file it can't read is an error, never
a reason to start from the defaults: that would let agents read again what the user
keeps from them, and start work they turned off. So while `settings.json` can't be
read, voice messages, pictures and sorting wait, and while `agent-access.json` can't,
agents get nothing. The settings name the file; what is in the other one still works.

What a command changes is also noted in the index (`changed:NAME` in `state`):
when, and how the user had it. The window draws when the index changes, so the note
is what makes it draw again. It is written before the file is, so nothing is ever
changed without one. If a command turns on what protects the user while it is off, there
is always a note, whatever stood there before: another command may have turned it off
because the user asked. Such a note stays until they press Undo or Keep it, also if a
command turned it off again meanwhile; the others go when the settings were open. The
window sends the note back with the answer, and an answer to a note that has changed
since does nothing: the user hasn't seen the new one. What another program changes at the
door is noted in the same way, with its name; what agents may read it can only turn off
(`is_locked`).

`change.rs` has the commands, also those for one chat (`mute`, `pin`, `snooze`,
`settle`, `workspace`, `agents`), and `spaces` to make, rename and delete them. They call
what the window calls, and no network hears of it. Renaming and deleting a space need
`--user-asked`, and a deleted one is noted like a setting (`changed:space:ID`) until the
user presses Undo or OK. About a hidden chat they answer as about one that doesn't exist.
Only `agents CHAT on` finds one, by its id or whole name, and then the window tells
the user; that several have the name isn't said without `--include-hidden`. There is no
MCP tool for any of this but `set_workspace`: an agent without a shell can't change what
it may read.

`terminal.rs` makes the command `corvy`: a link in `~/.local/bin` to `inbox` in the
data folder and, if a new Terminal window wouldn't look there, one line in `.zprofile` or
bash's own. It asks the user's shell where it looks and, for zsh, where it has its
files (`ZDOTDIR`): each time the settings are opened, the shell is started once like in a
new Terminal window, with whatever its files do, for ten seconds at most. Nothing is
written until the user presses the button. A file of another program is
never replaced.

## Updates

`scripts/update.sh` checks the latest upstream releases, bumps `versions.env`,
rebuilds and restarts. The bridges migrate their own databases.
