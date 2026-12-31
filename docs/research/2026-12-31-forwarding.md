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

The line "↷ Forwarded message" above words that came in is the bridge's, not the sender's. It stays behind when they
go on (`passedOn` in `things.js`).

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
  Where a chat takes no voice messages, or it is too long for one, it goes as a file.
- **What was said** in a voice message was written down by a computer on this Mac. It is no caption and doesn't go.
- **Stickers** arrive as pictures: Corvy sends messages, not stickers. The moving kind from WhatsApp (`application/was`)
  can't be drawn by anything else and can't go.
- **To be seen once:** WhatsApp's bridge gives only a line. Signal's gives the file for five minutes and says so in
  `com.beeper.view_limited` (5). Corvy keeps that with the message and doesn't pass it on. Save still works while
  the file is there: it puts it on the user's own Mac, forwarding would give it to someone else.
- **A place** goes as its name, its address and a link to a map. A live location doesn't: it is about where someone is.

## What a stranger's file could do

A file that was picked is the user's own; one that goes on is someone else's, and macOS's programs open it. Until now
`avconvert` and `afinfo` ran with all the rights of the app. Now `sandbox-exec` leaves them no network, no other
programs and, of what is the user's, only this file and the folder for the result. `qlmanage` can't be put into a
second sandbox; it has one of its own. A made-up film (12 s, 4K, HEVC) took 4.1 s that way and 4.05 s without, and
came out in the same size.

## Too large, or not taken

Each chat says what it takes (`files_taken`, from the bridge). The app compares that with the message before the user
chooses: "Takes up to 100 MB", "Takes no files". Signal takes 100 MB, the server on this Mac 200. Pictures and videos
count only after they were made ready, because then they are smaller; if one is still too large, the field says so.

## Dragging

WebKit in the app drags a picture out of a chat by itself, into the Finder or another app too. Corvy leaves that as it
is and remembers whose picture it is. If it is let go over a chat in the list, the chat opens with it in its field.
Files from elsewhere still can't go there: a file must not go to a chat you don't see, and here you see it.
In the app the page hears `dragend` before Corvy hears where the picture was let go, so it is remembered a moment
longer. Tried in the built app with a real mouse: from a WhatsApp chat onto one on Signal, twice.

## Found on the way

A dialog that opens over another one doesn't get the keyboard in WebKit: `focus()` right after `showModal()` does
nothing for a field that was there before, because the page still thinks it is out of reach. The keyboard was then on the
first chat, and ↩ after three letters took that one instead of the one that was typed. Asking the field for its place
first (`getBoundingClientRect`) makes WebKit look again. A check for it is in `app/tests/forward.mjs`.

## Sources

1. mautrix-whatsapp 5175488, `pkg/msgconv/from-whatsapp.go:345`; mautrix-go v0.34.0, `event/forwarded.go`
2. mautrix-whatsapp 5175488, `pkg/msgconv/from-matrix.go:96` and `:171`
3. mautrix-telegram 64b10ca, `pkg/connector/tomatrix.go:296` and `:728`
4. mautrix-linkedin c79135a, `pkg/connector/tomatrix.go:90`
5. mautrix-signal 1082e16, `pkg/msgconv/from-signal.go:100`
