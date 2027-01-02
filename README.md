<img src="app/icon.svg" width="128" alt="">

# Corvy

*Dark wings, your words.* All your messages in one place, **on your own Mac**,
readable by you and by your AI agents. Nothing passes through anyone else's cloud.

## Install

*The first release is on its way: until it is out, the downloads below lead nowhere, and you
[build Corvy yourself](#building-it-yourself).*

1. `brew install --cask feynnon/tap/corvy`, or download it for [Apple silicon](https://github.com/feynnon/corvy/releases/latest/download/Corvy-Apple-silicon.dmg) or [Intel](https://github.com/feynnon/corvy/releases/latest/download/Corvy-Intel.dmg) and drag it to Applications.
2. Open Corvy and press **Connect** next to WhatsApp or Signal.
3. Scan the code with your phone (Settings → Linked devices). The first chats arrive within minutes.

For macOS 15 or later. Everything it needs is in the app; [more on installing](#installing-updating-uninstalling).

**Better with [Sokki](https://sokki.org), but it works without.** Two things need that
app, by the makers of this one, beside Corvy: tidying up the text of voice messages, and
sorting new chats into Work and Private. They take Sokki's language model, so a Mac with
Apple silicon and 12 GB of memory. Without it that text stays as it was heard, and you sort
chats yourself. Everything else is the same.

## What it does

- **Chats:** WhatsApp, Signal, Slack, Messenger, Instagram. LinkedIn and Telegram work
  too, but are not installed by default ([why](docs/research/2026-12-28-telegram.md)).
- **Official mail** (planned): ELSTER, Bundesagentur für Arbeit and Gmail, each
  shown as a chat.
- **Voice messages** play in the chat, and what is said in them is written down below,
  on this Mac.
- **Send pictures, videos and files:** drag them in, paste them, or pick them. The
  place a photo was taken doesn't go with it.
- **Forward anything, across networks** (⌘L): a picture from WhatsApp goes to a chat on
  Signal, and back.
- **Sent, delivered, read:** ticks beside what you wrote, as far as the network says so.
  In a group a click shows who has read it.
- **Dictate instead of typing** (⌘D): your words are written down on this Mac, and you
  read them before you send them. Corvy can also record [voice
  messages](#recording-voice-messages), if you turn that on.
- **Text in pictures**, typed out by your Mac: a click on the picture's sign shows
  it, and you and your agents find it.
- **Spaces for your chats.** Work and Private are there from the start, and you add
  your own: a club, a client, the family. With Sokki, what is work is sorted for you,
  on this Mac; you correct what is wrong with one click.
- **A list that empties.** Settle what is done, snooze what can wait, mute what
  shouldn't bother you, pin what matters.
- **For you:** a native Mac app (Rust/Tauri).
- **For agents:** an [MCP](https://modelcontextprotocol.io) server. Agents read
  and sort; they can't write to anyone but you.

It is a thin layer on top of well-maintained open-source parts, run unchanged:

| Part | What | Upstream |
|---|---|---|
| Matrix server | stores every chat locally | [Tuwunel](https://github.com/matrix-construct/tuwunel) (Rust) |
| Bridges | connect each network to Matrix | [mautrix](https://github.com/mautrix) whatsapp, signal, slack, meta (Go) |
| **Ours:** `inbox` | indexer + MCP server | `crates/` (Rust) |
| **Ours:** a start for the WhatsApp bridge | runs the bridge, listens beside it who is online, and marks the chats you locked on your phone | `bridges/` (Go) |
| **Ours:** app | the inbox window | `app/` (Rust/Tauri) |
| **Ours:** connectors | ELSTER, BA, Gmail as bridges (planned) | `connectors/` (Go, mautrix-go `bridgev2`) |

## The app

`app/` is a small Tauri window over the same index: chats from every network
in one list, a "needs reply" view, search, replies, and for each chat whether
agents may read it.

The pictures of chats and people are the ones their app shows you. They come
from the local server; initials stand in for chats that have none and for people
who don't show theirs.

## Keys

Buttons and menus show their keys; those for the open chat are in its menu (**…** at
the top right) and in the menu bar. Hold ⌘ for a moment to see the rest, such as the
numbers of the first nine chats.

| | Key |
|---|---|
| Search | ⌘K |
| Open one of the first nine chats | ⌘1 to ⌘9 |
| Next chat, previous chat | ⌃⇥, ⌃⇧⇥ |
| Write | ⌘R |
| Send, new line | ↩, ⇧↩ |
| Attach files | ⌘O, or ⌘V for what you copied |
| Forward the message under the pointer | ⌘L |
| Dictate, and stop; discard it | ⌘D, esc |
| Record a voice message, if you turned that on, and stop; discard it | ⇧⌘D, esc |
| Answer an earlier message, a later one, none | ⌘↑, ⌘↓, esc |
| React to the last message, or to the one you went up to; take it back in the list of who reacted | ⇧⌘E, ⌫ |
| All chats, Needs reply, Unread, Official mail | ⇧⌘A, ⇧⌘R, ⇧⌘U, ⇧⌘O |
| Filter: these four, a space and a network, also together | ⇧⌘F |
| All spaces, or one: the first, the second, up to the eighth | ⌥⌘1, ⌥⌘2 to ⌥⌘9 |
| What the open group is about, and who is in it | ⌘I |
| Move the open chat to another space | ⌥⌘M, then its number, or N for a new one |
| Show or hide the sidebar | ⌘B |
| Settings | ⌘, |

Closing the window (⌘W) leaves Corvy running; a click in the Dock brings it back.

## Answering one message

Point at a message and press the arrow beside it, right-click it, or go up to it
with ⌘↑. What you send then shows as a quote on the other side, on WhatsApp and
Signal as anywhere else. A click on a quote shows the message it is about.

## Sending

A message is in the chat the moment you press ↩, and you can write the next one; Corvy
sends them one after the other. If one can't be sent, it stays in the chat and says why,
with Try again and Delete. None goes twice, and none is lost if Corvy or the Mac stops in
between. If nobody could tell whether one arrived, it says so. What couldn't go out for
ten minutes because the Mac slept or Corvy was closed waits for your Try again.

## Forwarding

Point at a message and press the arrow beside it, right-click it, or press ⌘L; the large
picture has a button for it, too. Pick a chat, on any network: the last ones come first,
and typing searches.

- **One chat** (↩) opens with it in the field. You see where it goes, can write something
  with it, and Send sends it. Or drag a picture onto a chat in the list.
- **Several chats** (⇧↩, or the circle at the right) get it with one button that says how
  many they are.

Pictures, albums, videos, files, voice messages, contacts, places and words can go on. A
sticker arrives as a picture. Corvy doesn't say who it is from or where it was, and leaves
out the line that names who it was from before, if it had been forwarded to you already.
What was written with a picture goes only if you tick that. A chat that doesn't take it
says so before you choose. What isn't on this Mac, a live location and what Signal shows
only once stay where they are. (WhatsApp never hands over what is to be seen once; from
Telegram it arrives like any other picture, and Corvy can't tell.)

**Copy picture** (⇧⌘C) is for other apps. It is in the menu of the message, with everything
else you can do with it: behind the **…** beside it, or with a right click.

## Sending files

Drag files into the open chat, paste them with ⌘V (a screenshot, or what you copied in
the Finder), or press the paperclip (⌘O). They wait above your words until you press
Send, each can be taken out again, and they stay with their chat when you go to
another. The words go with the first file, as in WhatsApp, and all of it can answer a
message. What you add after pressing Send is for the next message. Words you haven't sent
are still there after a restart, files are not.

- **Pictures and videos** go without the place and the camera. Photos from an iPhone
  (HEIC, MOV) become JPEG and MP4, which everyone can open, and a video too large for
  the chat is made smaller. One that Corvy can't read (AVI, a TIFF with several pages) is
  not sent, because nobody would notice the place in it.
- **All other files** go exactly as they are, with all that is in them. That includes
  sounds, a camera's raw photos, Photoshop files, and WebM and MKV videos. To send a photo
  as the original, compress it first.
- What a chat doesn't take is said before you send. You can write on while files are made
  ready and sent; Cancel stops that and puts the words back into the field, or Corvy says
  that it was too late.
- 200 MB is the most for one file, less where the network takes less (Signal 100 MB).

## Dictating

Press **Dictate** (⌘D) and speak; ⌘D or ↩ ends it. A moment later your words are in the
field, where the cursor is. **Nothing is sent before you have seen it:** ↩ only sends once
the words are there. Esc discards what you said, with a few seconds to take that back. If
you go to another chat meanwhile, the words wait where you began.

What you say is written down [as in voice messages](#voice-messages): on this Mac, by
Sokki if it is there, else by Corvy itself, in 25 languages. While the speech model for that
is still being loaded, Dictate says so and doesn't listen. Ten minutes is the longest at once.
The sound is deleted as soon as its words are in the field. If it couldn't be written down,
it stays, and you can try again.

The first time, macOS asks whether Corvy may use the microphone. Corvy listens only while
the button says Stop; macOS shows its orange dot meanwhile. If you close the window, lock
the screen, the Mac goes to sleep or the microphone is unplugged, the recording ends there,
and what you said until then is kept. While Corvy listens, the screen doesn't go dark by
itself, for the first ten minutes. What you said stays on this Mac, readable only by you,
and is still there after a restart or a crash.

Any other program that types or pastes what you say works in the field too, as in every app.

## Recording voice messages

Off, because text is kinder to whoever gets it: they can read it anywhere and find it again.
If you want to, turn on **Record voice messages** in the [settings](#settings). Then there
is **Voice** (⇧⌘D) beside Dictate, in chats that take voice messages. The key again ends the
recording, and it waits above your words: play it, send it with ↩, or throw it away with the
cross. ↩ while you record ends it and sends it at once. It arrives as a voice message, not
as a file, and what you wrote beside it goes as a message of its own before it.

A recording stays until you send it or throw it away. After a restart Corvy says in which
chat one waits, also if you turned this off meanwhile. If it can't be sent, it stays in the
chat as not sent, and you can still hear it.

The longest is what the network allows: five minutes on Slack, one minute on LinkedIn, an
hour elsewhere. What was said is written down for you [as with those you
get](#voice-messages); the others get only the recording.

## Reacting with an emoji

Point at a message and press the smiley beside it, right-click it, or press ⇧⌘E.
The six emojis are the ones the chat's own app offers first, in its order; the plus
has all of them, found by an English or a German word. On WhatsApp and Signal each
person has one reaction per message: another emoji replaces yours, the same one
again takes it back. A click on the reactions below a message shows who gave which.
Where a network or a chat takes no reactions, there is no button. One that doesn't
arrive goes away again, and the message says so.

## Settle, snooze, mute, pin

Right-click a chat, or press **…** at the top right of the open one: the menu has
everything you can do with it and says how it is now. Settle and Snooze are also on
each row when you point at it, and the open chat has keys.

| | What happens | Key |
|---|---|---|
| **Settle** | Done for now. The next message brings the chat back. After a week in which nothing happened, a chat you have read settles by itself. | ⌘E |
| **Snooze** | Away for an hour, until tomorrow, until any time you pick, or until you wake it. The next message wakes it early. | ⌘S |
| **Mute** | New messages arrive, but the chat stays in its group and doesn't count as unread. | ⇧⌘M |
| **Pin** | On top of the list. | ⇧⌘P |

Snoozed, muted and settled chats have groups of their own below the list. Beside the
open chat's name a sign says when it is one of them, pinned, work, or kept from
agents; without a sign, all is as usual. ⌘Z or **Undo** takes the last step back for
five seconds. To settle several at once,
press the button on one chat and drag over the others.

Chats that are muted on the network are muted here too, until you say otherwise.
Nothing you do here reaches the network: nobody's phone changes, not even yours.

## Locked chats

**Lock chat** in a chat's menu puts it away as WhatsApp does, on every network. It leaves
the list, the search and every count, and one line at the top of the list, **Locked
chats**, stands for all of them. That line opens with Touch ID or your Mac's password.
It shuts when you leave it, when you close the window and when the screen is locked.
**Unlock chat** in there brings a chat back. If you have two accounts in a network, locking
somebody locks them in both, and unlocking only in the one you are looking at.

Agents, the command line and other programs can't list, read or find a locked chat, and
Claude never checks its voice messages. They are told how much is left out, not what, and
`inbox notes` says so if you lock your Note to Self. Only the window can unlock a chat. It is a lock on Corvy,
not on the files: whoever can read your files can still read them, see
[below](#agents-with-a-shell).

A chat you have locked in WhatsApp is locked here too, and opens here when you unlock it
there. One that you have locked here stays locked, whatever you do there.

The idea and most of the rules come from the threads in
[T3 Code](https://github.com/pingdotgg/t3code) (MIT).

## Voice messages

Corvy writes down what is said in every voice message, so it shows in the chat, in
search and for agents. This happens on this Mac, and no sound leaves it. It understands
[25 European languages](https://huggingface.co/moondream/parakeet-ultra) and notices by
itself which one is spoken.

- **What it takes is loaded once:** a speech model of 550 MB, from Corvy's page on GitHub,
  as soon as your first chats are there. GitHub sees that request like any other visit;
  nothing about you or your chats goes along. Corvy takes the file only if it is exactly
  the right one, and goes on where it stopped if the connection breaks. Over a phone's
  hotspot, or a network for which you turned on Low Data Mode, it waits for another one;
  `corvy voice --load` loads it all the same. To load nothing,
  turn **Write down voice messages** off in the [settings](#settings); without the model
  and without Sokki you can't dictate either. What is there already stays, for dictating:
  to have the 550 MB back, turn that off and then put
  `~/Library/Application Support/local-inbox/speech` into the Trash.
- **If you have [Sokki](https://sokki.org)**, Corvy uses the speech recognition you chose
  there and loads nothing of its own, unless Sokki can't do it.
- **A sound from a stranger can't do harm:** it is read by a small program that may open
  the speech model, but none of your files, and that has no network. It steps back behind
  everything you do, and when the text is there, it is gone, with the memory it took.
- **Another program** works too: set `LOCAL_INBOX_TRANSCRIBER` to one that prints the text
  when called as `PROGRAM transcribe FILE`, and nothing if there are no words. Then only
  that one is asked.

While nothing can be written down, because the model is still on its way or the disk is
full, messages wait, and the settings say so. Only one that can't be read although others
can is given up, after five tries.

A Sokki that has `sokki cleanup` also makes the text readable: fillers out,
paragraphs and lists in. Words that were put right are underlined. The sign beside
the player shows all the words as they were heard, on a card over the chat, and
below them what was put right, to take it back; a click on an underlined word shows
it right there. Messages written down before are tidied once your Sokki can do it.

This happens on this Mac too, whatever Sokki uses for your dictations. The model
that tidies misses most misheard names, though. **Check voice messages with Claude** (in
the [settings](#settings), off unless you turn it on) hands the text of voice
messages, the names of the people in the chat and the words in Sokki's dictionary to
your Claude Code, which finds misheard words and looks names of companies, products
and places up on the web. Nothing else of them leaves this Mac, and voice messages from chats
you keep from agents don't either. What Claude isn't sure of stays as heard, with a
wavy line, until you decide.

`corvy voice` does everything that is waiting at once, and `corvy voice FILE` writes down
what is said in a sound file, up to two hours of it.

## Pictures

Pictures and videos that were shared together are one album, as in WhatsApp: up to
four side by side, and how many more there are. No network says which belong
together, so Corvy goes by who sent them and when.

Click a picture to see it as large as the window. Two fingers, the arrow keys or
the buttons go to the next one: in an album through the album, else through all
pictures of the chat. Another click shows it in its own size, right where you
clicked; pinching zooms; Esc closes. A video plays there.

A sign in the corner of a picture says that something is written in it, such as in a
screenshot or a letter. A click on it shows the text on a card, the next click takes
it away; a right click on the picture copies it. In the large picture it is ⌘T.
`inbox index` reads it with the text recognition that is part of macOS, so
nothing leaves this Mac and nothing has to be installed. Search finds it, and then
it is open, with the word marked. Agents always get it, as `picture_text`, wherever
they may read the chat. `inbox pictures` reads everything that is waiting at once.

Stickers and GIFs move by themselves, unless macOS is set to reduce motion. A contact
shows its name and numbers; any other file has its name, kind and size, and a click
saves it to Downloads.

Some things never reach this Mac: photos your phone no longer had when you linked
it, what can be seen only once, a location request. Corvy says what it was and
whether your phone still has it. Agents get the same as `missing`.

## Links

A web address in a message opens in your browser, an e-mail address in your mail app; a
right click copies it. That also works in the words below a picture, in the text that is
written in one, and in a voice message that was written down.

What you see is where it goes: an address with letters that only look like others, or with
signs that hide a part of it, stays text. Corvy asks nothing of an address before you click
it, so nobody learns that you have read their message.

WhatsApp and Signal send the title of the page, a few words and a picture of it with the
message. Then a card above the text shows them, and a click on it opens the link. They are
what the sender says they are; the server at the bottom of the card is the real one. Agents
get the title and the words as `link`.

## Polls

A poll shows its question, a bar for each answer and how many chose it. In WhatsApp and
Signal you vote with a click and take your vote back with another. **View votes** shows
who chose what. A vote is a message in your name, so only you can give one; agents read
the poll and its votes as `poll`. Asking one yourself needs your phone, and so does seeing
who had voted before your chats were copied here.

## Who is online and typing

Below the name in an open chat you see who is typing and, on WhatsApp, who is online or
when they last were. WhatsApp tells that only to somebody who is online too. So while you
look at a WhatsApp chat in Corvy:

- others there see you online, as with WhatsApp open on your phone,
- your phone gets no WhatsApp notifications.

It ends when you go to another app, when you touch neither key nor mouse for a minute, and
when the screen goes dark. If you don't want it at all, turn off **Show who is online and
typing on WhatsApp** in the [settings](#settings). Who is typing on the other networks you
still see: that costs nothing.

## Groups

A click on the people beside a group's name, or **Group info** in its menu (⌘I), shows what
somebody wrote about the group and who is in it: you first, then the admins, then the others.
Agents get the same from `chat_info`. Changing any of it needs your phone.

## Places

A place someone sends shows on a map in the message, with its name and address. A click
opens the map large, with everyone in the chat who began to share where they are within
eight hours. From there **Open in Maps** shows it in the Maps app; Apple then learns
exactly where it is. Of a live location WhatsApp passes on only where it began, so Corvy
shows that and says when it was; to follow someone, take your phone.

The map comes from
[OpenFreeMap](https://openfreemap.org), a free service with the data of
[OpenStreetMap](https://www.openstreetmap.org/copyright), when the message comes into
sight. For a city that is 10 to 15 MB, once; 300 MB at most stay on this Mac. This is
what others learn from it:

- **The service learns** your internet address and the area: always a whole block, 12
  kilometres across in the middle of Europe, 20 at the equator and 4 far in the north.
  Not the place, the chat or who sent it. It is asked directly, past a proxy if your Mac
  has one.
- **Whoever sent the place** can find out that someone looked at it, and near which large
  city: they can ask the same service whether that area was asked for shortly before. In
  a city others ask for it all the time, out in the country hardly anyone does.

If you don't want that, turn off **Show places on a map** in the [settings](#settings):
then nobody is asked, the maps on this Mac are deleted, and a place is its name and address.

## Spaces

You see all chats until you turn on the filter (⇧⌘F), for a space, a network, what
is unread, or several of these at once. What is on stands below the search, each with
a cross, and holds while you search.

A chat is in one space. **Work** and **Private** are there from the start. Make your
own with **New space…** in the filter, or while you move a chat (⌥⌘M). A right click on
a space in the filter renames or deletes it; its chats go to Private then. **Undo**
brings it back with them, and so does a new space of the same name later. Private can
be renamed, but not deleted.

At first Slack is work and everything else private, unless someone says otherwise:

- **You**, in the chat's menu (right click, or **…**) or with ⌥⌘M. Nobody overrides that.
- **A language model on this Mac.** New chats are sorted into Work and Private, never
  into a space you made, about once an hour
  (`inbox sort` does it at once). It uses the model Sokki brings, or your own
  (`LOCAL_INBOX_LLAMA_SERVER`, `LOCAL_INBOX_MODEL`). Say what counts as work for
  you in `~/.config/local-inbox/work.md`.
- **Your agents**, with `set_workspace`. If you told them to, it counts as your own
  choice (`corvy workspace CHAT work --user-asked`).

What a model or an agent put into Work, or wasn't sure about, waits under
**Check sorting** in the app, with the reason.

## Settings

⌘, or the bar at the lower left opens them, all on one page. Everything there can
also be set on the command line, **so your agents can do it for you**: ask yours to
turn something on or off, or type it yourself.

```sh
corvy settings                      # all of them, how each is set and what it does
corvy settings picture-text off     # change one; an open window shows it at once
corvy settings --json               # for programs
```

| | What | Usually |
|---|---|---|
| `voice-text` | Write down voice messages; loads 550 MB from GitHub once, unless Sokki does it | on |
| `voice-check` | Check voice messages with Claude; their text then leaves this Mac | off |
| `voice-record` | Record voice messages, not only dictate | off |
| `picture-text` | Read the text in pictures | on |
| `sort-chats` | Sort new chats into Work and Private | on |
| `maps` | Show places on a map; OpenFreeMap then learns their area | on |
| `whatsapp-online` | Show who is online, when they last were and who is typing on WhatsApp; while you look at a chat there, others see you online and your phone gets no WhatsApp notifications | on |
| `updates` | Look for a new version every day | on |
| `agents.NETWORK` | Agents may read this network, for example `agents.signal` | on |

`voice-check`, `maps`, `whatsapp-online` and `agents.NETWORK` protect you while they are
off. An agent is told to turn them on only if you ask for exactly that, but a shell is no
lock. So if a command turns one on, the window says so below the list until you press
**Keep it** or **Undo**. It does that every time, also if you had it on before.

What belongs to one chat has commands too: `mute`, `pin`, `snooze`, `settle`,
`workspace` and `agents` (whether agents may read it). So have the spaces. They do
what the buttons do, and each answers with the way back:

```sh
corvy snooze "Ada Lovelace" "tomorrow 14:00"
corvy settle "Ada Lovelace" off
corvy agents "Ada Lovelace" off
corvy spaces add Climbing                 # corvy spaces: which there are
corvy workspace "Ada Lovelace" Climbing
corvy chats --space Climbing              # also for contacts, search and status
```

An agent is told to rename or delete a space, or to bring back one you deleted, only if
you ask for it. If a command deletes one, the window says so below the list, with
**Undo**.

**Other programs** on this Mac can send messages through Corvy if you allow it, for example
one that you built for your phone. It asks once, below the list. In the settings you see
what each one sent, and one click stops it. It can also fetch pictures and files, put chats
away, mark them as read and change settings. The window says which program changed one, with **Undo**. What your agents
may read, it can only narrow. You can allow a program only in the window: no command does it,
but a shell is no lock here either ([why, and how to build such a program](docs/door.md)).

If the command `corvy` isn't there, press **Set up** at the top of the settings. That puts a
link into `~/.local/bin` and needs no password.

## Logging in

`inbox login` talks to the bridge's own login API on 127.0.0.1 and opens one
small native window: the network's real login page in a private web view
(nothing stored on disk; the session cookies go straight to the local bridge),
or a QR code for WhatsApp. No copying cookies out of browser devtools. In the app,
**Connect** beside a network in the settings (⌘,) does the same.

## Agents (MCP)

| Tool | What |
|---|---|
| `list_chats` | chats across networks, newest first, with the last message |
| `chat_info` | one chat: members, who wrote how much, first and last message, how it is sorted |
| `list_contacts` | people across networks: numbers, chats with them, last message; also people you only have saved |
| `contact_info` | one person: accounts, chats and groups with them, who wrote how much |
| `read_chat` | messages of a chat; `before`/`after` a time or `around` a message |
| `search` | full-text search; words match their beginnings (`steuer` → `Steuerbescheid`) |
| `status` | connected accounts, counts, last sync |
| `set_workspace` | put a chat into another space; the only tool that changes anything |

After **Keep from agents** in a chat's menu, agents can't list, read or find that
chat. **Let agents read it** in the same place takes it back. [Locked chats](#locked-chats)
are kept from them in any case.

`list_chats`, `list_contacts` and `search` take `workspace` to see only one space.
`status` lists them: agents see what your spaces are called, except for one in which you
keep every chat from them.
Each chat has a `state` (pinned, active, snoozed, muted, settled); `in_front`
leaves out what you put away.

### Agents with a shell

The same on the command line, in JSON, with more to filter and sort by:

```sh
"$inbox" contacts --direct --quiet-since 2026-06-01   # who haven't I written with since June?
"$inbox" contact "Ada Lovelace"                       # every chat and group with her
"$inbox" chats --work --unread
"$inbox" chat '!abc:inbox.localhost'                  # members, counts, how it is sorted
"$inbox" contacts --help                              # options, and what the answer means
```

Contacts are everyone you have a chat with, share a group with or have saved in WhatsApp's or
Signal's address book. Someone with the same number on both is one contact; the same name alone
never is. All of it is on this Mac already, so no network is asked
([more](docs/research/2026-12-29-contacts.md)).

What you keep from agents is left out here as well, and each list says how much. `inbox notes`
fails if you keep Signal or your Note to Self from agents. You see everything with
`--include-hidden`, but for locked chats: those open only in the window. An agent could add
that too, or open the index by itself, and the help asks it not to: a shell is no lock.

### Agents that write to you

`inbox note` puts text into your own **Note to Self** on Signal, so a briefing or
an answer reaches your phone end-to-end encrypted. `inbox notes` lists what you
wrote there, voice messages included, and `inbox save` stores an attachment: a
script can take requests that way. It is the one chat programs can write to, and
what they write starts with 🤖.

```sh
echo "The report is ready." | "$inbox" note
```

Signal doesn't ring for notes to yourself: they come from your own account
([more](docs/research/2026-12-28-note-to-self.md)).

## Principles

- **Local only.** Every process binds to `127.0.0.1`. Federation is off. No
  telemetry, no looking up of links, no crash reporting. Corvy itself asks the internet for
  three things: once a day whether there is a new version, the
  [map around a place](#places) in a chat you look at, and once the
  [speech model](#voice-messages), unless Sokki does it. You can turn off all three. Reach it
  from elsewhere only through your own Tailscale, if you want to.
- **Upstream unchanged.** Tuwunel and the bridges are pinned to release tags in
  [`versions.env`](versions.env) and built from those tags as they are.
  `scripts/update.sh` moves the pins. Fixes go upstream as pull requests; this
  repo carries no patches. The WhatsApp bridge is started by a program of ours
  ([`bridges/whatsapp`](bridges/whatsapp/main.go)) that uses it as a library,
  listens to two things it lets go by, and marks the chats you locked on your
  phone. Login and database stay the bridge's own.
- **Native, no Docker.** Everything runs as plain macOS processes under
  `launchd`.
- **Agents can't write to other people.** They read, they may put chats into
  spaces, and a program may leave you a note in your own Signal chat.

## Status

Early. See [docs/plan.md](docs/plan.md) for what works and what is next, and
[docs/architecture.md](docs/architecture.md) for how it fits together.

## Installing, updating, uninstalling

**What runs.** The first **Connect** creates a server, a bridge for the network
and an indexer as background services of your own user account, and starts them
at every login. macOS says so once ("Background Items Added"); if you turn them
off under System Settings → General → Login Items & Extensions, no messages
arrive. Nothing needs your password.

**Where it is.** Data in `~/Library/Application Support/local-inbox/`, secrets in
`~/.config/local-inbox/` (mode 600), logs in `~/Library/Logs/local-inbox/`. The
folders, the services and the MCP server are called `local-inbox`, as the project
was before it became Corvy.

**Agents.** The command `corvy` comes with Homebrew; without it, the
[settings](#settings) set it up. This gives Claude Code the chats:

```sh
claude mcp add -s user local-inbox -- corvy mcp
# without the command
claude mcp add -s user local-inbox -- /Applications/Corvy.app/Contents/Helpers/inbox mcp
```

**Updates.** Corvy asks GitHub once a day which version is the newest and offers
it to you. GitHub sees that request like any other visit; nothing about you or
your chats is in it. You can turn it off in the [settings](#settings). An update is
only installed if it carries Corvy's signature. `brew upgrade --greedy corvy` works
too.

**Uninstalling.** If you delete the app or run `brew uninstall corvy`, the
services stop after about two minutes. Your chats stay, in case you come back. To delete
them as well:

- **Corvy → Delete Everything from This Mac…**, then delete the app. This also
  logs the accounts out.
- Or `brew uninstall --zap corvy`. Then remove the linked device on your phone
  yourself.

## Building it yourself

```sh
brew install go cmake protobuf bun     # and Rust from https://rustup.rs
scripts/install.sh         # builds the server, WhatsApp and Signal, sets them up and starts them
inbox=~/Library/Application\ Support/local-inbox/bin/inbox
"$inbox" login whatsapp    # a QR code opens; scan it in WhatsApp → Linked devices
"$inbox" status

# More networks: slack, facebook, instagram, linkedin (login window), telegram (QR code,
# needs your own API key, see scripts/install.sh).
scripts/install.sh instagram && "$inbox" login instagram
scripts/remove-bridge.sh instagram      # and off again

scripts/build-app.sh       # the whole app, as in a release: build/<arch>/Corvy.app
tests/setup.sh build/arm64/Corvy.app    # installs it next to yours, tries everything, removes it
WINDOW_AT=40,40 tests/takeover.sh build/arm64/Corvy.app   # moving from the scripts to the app, and back; 10 minutes, with windows
WINDOW_AT=40,40 tests/takeover-trouble.sh build/arm64/Corvy.app   # the same with a full disk, power cuts, broken programs; an hour
```

Releases are built by [GitHub](.github/workflows/build.yml) from this repository,
then signed and notarised (`scripts/release.sh`). Each comes with the complete
source code of every part.

## A word on terms of service

WhatsApp, Slack and LinkedIn do not allow third-party clients like these. Using a bridge can get an
account restricted. Signal's terms don't mention them, but forbid bulk and automatic
messages. That is true for every multi-network inbox; decide for
yourself.

## License

[AGPL-3.0](LICENSE): the same license as the mautrix bridges this runs alongside,
so improvements to a hosted copy stay open too.
