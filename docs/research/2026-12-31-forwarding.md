# Forwarding: what goes from one network to another, and what it says about itself

Date: 2026-12-31. Task: pictures, albums, videos, files, voice messages and words from one chat into another, also from
WhatsApp to Signal. Two questions first. Do the networks let a bridge set their own mark, "Forwarded"? And what does a
message bring along that nobody wants to pass on? Read: the bridges in the versions of `versions.env` and mautrix-go
v0.34.0, which all but LinkedIn's (v0.33.0) are built on. Tried with made-up files, nothing was sent.

**Result:** only WhatsApp's bridge can set the mark. Corvy doesn't use it and writes none itself: the other side gets the
file, and what was written with it only if the user ticks that. No name of a person or a chat goes along.

## The mark "Forwarded"

| Network | From another app into Corvy | From Corvy to the network |
|---|---|---|
| WhatsApp | yes, as `org.matrix.msc4553.forwarded` and "↷ Forwarded message" above the words (1) | yes: with that field in the message the bridge sets `IsForwarded` (2) |
| Telegram | yes, "Forwarded message from …" above the words (3) | no |
| LinkedIn | yes, as the words that were forwarded (4) | no |
| Signal, Slack, Messenger, Instagram | nothing in the bridge | no |

Why not for WhatsApp alone: the same step would say something about the user in one network and nothing in the others,
and they couldn't see it before they send. The owner's wish is that nothing tells where it is from. If that changes, it
is one field in `outbox.rs`, for chats on WhatsApp.

**What stands above words that came in** is the bridge's, not the sender's, and stays behind when they go on:

| Bridge | writes | taken out by |
|---|---|---|
| WhatsApp | "↷ Forwarded message" (1) | `passedOn` in `things.js`, also in the chat |
| Telegram | "Forwarded message from <name>", an empty line, and "> " before every line that was forwarded; above a picture too, also one without words (3) | `unnamed` in `forward.js` |
| Telegram | "In reply to <name>" or "In reply to a story by <name>" above an answer to something in another chat (3) | the same |
| LinkedIn | after one's own words ">", first and last name, ":", then what was forwarded, then a line of LinkedIn's (4) | the same, with that last line |

They are taken out only in chats of that network: elsewhere someone wrote it. Above a place from Telegram the same line
stood where its name is expected, and a live one didn't look live; `bridged::place` reads below it now.

**Still open:** in Telegram channels that sign their posts, and in chats with guests, the bridge writes the author's name
before the words ("Nadia Vogt: Meet at 6", `tomatrix.go:190`, `:279`). Only a field of the message says so
(`com.beeper.per_message_profile`), which the index doesn't keep. Such words go on as they stand; you see them first.

## What a message brings along

- **The file goes through the same steps as one that was picked** ([files](2026-12-29-files.md)): a picture is drawn
  anew, a video written anew, so a place in it is gone, also if the first sender let it in. Other files go byte for byte.
- **Its name.** WhatsApp and Signal name pictures and videos after the day and themselves ("IMG-20261230-WA0007.jpg",
  "signal-2026-12-30-101500.jpg"), and Slack shows such names. They go as "Picture.jpg" and "Video.mp4". Files and
  songs keep their names, because people know them by those.
- **Voice messages** come as Opus in Ogg from WhatsApp and as AAC from Signal; each network takes only its own as a voice
  message ([formats](2026-12-28-sending-voice-messages.md)). So the sound is decoded and written anew in the format of the
  chat it goes to. Decoding what a stranger sent happens in the sandbox that reads pictures. That one didn't let macOS
  look for its decoders ("exit status: 1"): for sounds alone it may now ask `com.apple.audio.AudioComponentRegistrar`.
  Where a chat takes no voice messages, or it is too long for one, it goes as a file. So does a damaged one: with one
  broken page in the middle, macOS reads 3 of 10 seconds and says nothing. If more than two seconds are missing from
  what the message says, the file goes as it is.
- **What was said** in a voice message was written down by a computer on this Mac. It is no caption and doesn't go.
- **Stickers** arrive as pictures: Corvy sends messages, not stickers. The moving kind from WhatsApp (`application/was`)
  can't be drawn by anything else and can't go.
- **To be seen once:** WhatsApp's bridge gives only a line. Signal's gives the file for five minutes and says so in
  `com.beeper.view_limited` (5). Corvy keeps that with the message and doesn't pass it on. Save still works while
  the file is there: it puts it on the user's own Mac, forwarding would give it to someone else. Telegram's bridge, as
  Corvy sets it up, says nothing: such a picture arrives like any other and is deleted 15 seconds after it was read
  (`view_limited_media` is off, 6). Until then it can go on, so the README promises this only for Signal.
- **A place** goes as its name, its address and a link to a map. A live location doesn't: it is about where someone is.

## What a stranger's file could do

A file that was picked is the user's own; one that goes on is someone else's, and macOS's programs open it. Until now
`avconvert` and `afinfo` ran with all the rights of the app. Now `sandbox-exec` leaves them no network, no other
programs and, of what is the user's, only this file and the folder for the result. `qlmanage` can't be put into a
second sandbox; it has one of its own. A made-up film (12 s, 4K, HEVC) took 4.1 s that way and 4.05 s without, and
came out in the same size.

A review found what goes past files and sockets: from inside, `defaults` still read 44 KB of the Finder's settings, and a
script what was on a clipboard (one with a made-up name). `cfprefsd`, the clipboards and `nsurlsessiond` are closed since
then, and both get nothing. H.264, HEVC, HDR (HLG and PQ) and turned films from `.mov` and `.mp4` come out as before.
Other services of macOS stay open, because which ones a converter needs differs from Mac to Mac.

## Too large, or not taken

Each chat says what it takes (`files_taken`, from the bridge). The app compares that with the message before the user
chooses: "Takes up to 100 MB", "Takes no files". Signal takes 100 MB, the server on this Mac 200. Pictures and videos
count only after they were made ready, because then they are smaller; if one is still too large, the field says so.

## Dragging

WebKit in the app drags a picture out of a chat by itself, into the Finder or another app too. Corvy leaves that as it
is and remembers whose picture it is. If it is let go over a chat in the list, the chat opens with it in its field.
Files from elsewhere still can't go there: a file must not go to a chat you don't see, and here you see it.
In the app the page hears `dragend` before Corvy hears where the picture was let go, so it is remembered a moment
longer; if Corvy then hears that nothing is over the window any more, it was called off and is forgotten at once. Tried in the built app with a real mouse: from a WhatsApp chat onto one on Signal, twice.

## Until Corvy has the file

With ⌘↩ the messages stand in their chats at once, but Corvy still has to fetch the file. Meanwhile its outbox holds a
place for them, as for files that Photos still loads: if the window is loaded anew or Corvy ends, the chat says that
nothing was sent, instead of nothing at all. What you see of such a message is replaced when the file is there. A menu
that is open then still means what it was about, so "Don't send" looks for what stands there now (`standsNow` in
`outbox.js`).

## Found on the way

A dialog that opens over another one doesn't get the keyboard in WebKit: `focus()` right after `showModal()` does
nothing for a field that was there before, because the page still thinks it is out of reach. The keyboard was then on the
first chat, and ↩ after three letters took that one instead of the one that was typed. Asking the field for its place
first (`getBoundingClientRect`) makes WebKit look again. A check for it is in `app/tests/forward.mjs`.

**A button on every message costs time at every ↩.** With a third button on each of 3,000 loaded messages, half of the
↩ showed within 125 ms instead of 93 (means of the medians of five runs of 20 each, by turns with main on the same Mac;
`instant.mjs` failed). So there is only one Forward button, and it goes to the message that has the pointer: 88 ms
against 87 in six runs by turns.

## Sources

1. mautrix-whatsapp 5175488, `pkg/msgconv/from-whatsapp.go:345`; mautrix-go v0.34.0, `event/forwarded.go`
2. mautrix-whatsapp 5175488, `pkg/msgconv/from-matrix.go:96` and `:171`
3. mautrix-telegram 64b10ca, `pkg/connector/tomatrix.go:296`, `:556` and `:728`
4. mautrix-linkedin c79135a, `pkg/connector/tomatrix.go:90`
5. mautrix-signal 1082e16, `pkg/msgconv/from-signal.go:100`
6. mautrix-telegram 64b10ca, `pkg/connector/tomatrix.go:879`
