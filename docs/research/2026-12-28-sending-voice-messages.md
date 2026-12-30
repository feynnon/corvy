# Sending voice messages (2026-12-28)

**In Corvy since 2026-12-30,** in a smaller form: the recording goes without its text, and
what a network takes is no longer a table in Corvy but asked from its bridge
([how](../architecture.md)). What this note says about text in the same message was tried
in a first version (commit 10f0f5b) and is not used.

**Question:** What must Corvy hand to each bridge so that a recording arrives as
a voice message, with a play button, its length and its waveform, and where does
the text of it show? Without ffmpeg: the bridges run with
`PATH=/usr/bin:/bin:/usr/sbin:/sbin`, and nobody should have to install it.

**Result:** An `m.audio` message with `org.matrix.msc3245.voice`, the length in
milliseconds and 64 bars in `org.matrix.msc1767.audio`, in the format the network
itself uses. macOS encodes all three formats; only the Ogg pages are put together
in Corvy (`sound.rs`). The bridges name the format and the longest themselves, in the
state event `com.beeper.room_features` under `file` → `org.matrix.msc3245.voice`; `Way`
in `crates/inbox/src/voice.rs` reads it. One thing they don't say: Messenger and
Instagram count the bars to 255.

| Network | Format | Text in the same message | Longest |
|---|---|---|---|
| WhatsApp | Opus in Ogg, `audio/ogg; codecs=opus` | no, the bridge drops it | |
| Signal | AAC with ADTS, `audio/aac` | yes, up to 2 KiB | 1 hour |
| Slack | AAC in MPEG-4, `audio/mp4` | yes | 5 minutes |
| Messenger, Instagram | the same; bars count to 255 | no | |
| LinkedIn | the same | no | |
| Telegram | as WhatsApp | yes | |

Where the text can't be in the same message, the first version sent it as an answer to it.

- **WhatsApp:** the marker makes it a voice message (PTT). Length and bars are
  taken over as they are; bars must not be over 255.
  (mautrix-whatsapp v0.2612.0, `pkg/msgconv/from-matrix.go:329-335, 827-831,
  904-920`, `pkg/connector/capabilities.go:130`)
- **Signal:** the bridge sets the voice flag only for `audio/aac`; any other
  format it would have to convert with ffmpeg. If `filename` and `body` differ,
  `body` is sent as the text of the message, though the bridge's capabilities say
  captions are dropped. A text over 2 KiB becomes a second attachment, and Signal
  for iOS then no longer shows a voice message. (mautrix-signal v0.2612.0,
  `pkg/msgconv/from-matrix.go:204-236`)
- **Signal's own apps show both in one bubble,** the text below the player:
  Android 8.40.2 (`ConversationItem.java`, `setBodyText`), Desktop 8.39.3
  (`Message.dom.tsx`, `renderAttachment` and `renderText`), iOS 8.41
  (`CVComponentState.swift`, `audioAttachment` and `bodyText`).
- **The others:** read in the source of mautrix-slack, -meta, -telegram and
  -linkedin of the same release; not tried.
- **Bars:** nine voice messages received on WhatsApp had 64 values from 0 to 100,
  with a mean of 43 to 65. Corvy's scale (0 is 60 dB below full) gives made-up
  speech 36 to 74.

## Tried

- 19 s of made-up speech (`say`), checked with ffprobe and ffmpeg 8: Ogg/Opus
  85 KB, ADTS 124 KB, MPEG-4 175 KB, all with the right length and without a
  warning. MPEG-4 holds about 50 KB that macOS reserves and leaves empty.
- `sokki transcribe` takes 1.3 s for 6 s of speech and 1.2 s for 19 s, `sokki
  cleanup --local` 6.6 s for 54 words. So the words show as heard first and are
  tidied when that is done. Sending waits two seconds for them at most.
- 19 s of made-up speech with 357 bytes of text, sent to the owner's own Signal
  chat: the bridge took it without an error as one message with an attachment and
  gave it a Signal id.
- **Open:** nothing was sent on WhatsApp. That it arrives there as a voice message
  is read from the source, not seen.
