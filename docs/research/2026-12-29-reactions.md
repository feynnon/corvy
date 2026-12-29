# Reactions: how the apps do it, and what the bridges allow

Date: 2026-12-29. Task: let the user react to messages with emojis, the way each network's own app does it. How do
WhatsApp and Signal show it on a computer, which emojis come first, how many can one person give, and what happens
when a reaction is changed or taken back, here or on the phone? Read: help pages, press, the apps' open source, and the
bridges in exactly the versions of `versions.env` (bridges v0.2612.0, mautrix-go v0.34.0). Nothing was sent.

**Result:** WhatsApp and Signal have the same rules (one reaction per person, any emoji, no time limit found) and
differ in the six emojis they offer first. So the window looks the same everywhere, and only the row and the limits
follow the network: the row from a small table (`OFTEN` in `app/ui/react.js`), everything else from the bridge.

| | First emojis, in this order | One person can give | Which | Changing, taking back |
|---|---|---|---|---|
| WhatsApp | 👍 ❤️ 😂 😮 😢 🙏 | one | any; none on status updates | a new one replaces it; taken back by sending an empty one |
| Signal | ❤️ 👍 👎 😂 😮 😢 | one | any | a new one replaces it; taken back with a mark "remove" |
| Messenger, Instagram | not confirmed | one | any | a new one replaces it |
| LinkedIn | not confirmed | several | any; LinkedIn may refuse one | each by itself |
| Telegram | the first of the chat's own list | one, three with Premium | the chat's list | the oldest goes |
| Slack | not looked at | several, no number given | any, also the workspace's own | each by itself |

A network without a row in the table gets the first six of the chat's own list, else WhatsApp's. A new network needs
one line there, and only if its app offers others first.

**How it works in WhatsApp on a computer**

- Point at the message: a smiley appears beside it. A click opens six emojis and a plus for all others. The menu of a
  message has "React" too. (1, 2, 3)
- The reaction stands below the message. A click on it shows who gave what. (1, 2)
- Another emoji replaces yours. The same one again, or a click on yours in the list, takes it back. (2)
- Only the person who wrote the message is notified. (1)
- Not confirmed by a source: a row of emojis in the right-click menu on a Mac, and how the number is written.

**How its messages look** (pictures in 2 and 9, phone; read for the bubbles, which Corvy has on every network)

- Each message is in a bubble, theirs at the left, yours at the right, the time in the lower right corner.
- With one person there is no name and no face. In a group the name stands at the top of the bubble.
- A pill with the reactions lies across the lower edge, at the left of theirs and at the right of yours; from two on
  with the number. A picture leaves a narrow edge of the bubble all around.

Signal's row is the same on the desktop, Android and iOS (5, 6, 7). A user can change it there; the bridge doesn't pass
that on, so Corvy shows the usual one. Signal has no age limit in `canReact`, and refuses to react to a message that was
deleted or reached nobody (8); Corvy refuses the same.

**What the bridges say and do**

- Each chat has the state event `com.beeper.room_features`: `reaction` (from -2, refused, to 2; from 1 on they arrive),
  `reaction_count` (how many from one person; left out: no number), `allowed_reactions` (left out: any). It names no
  time limit for reactions. On a running installation every WhatsApp and Signal chat had it, with 2 and 1.
- WhatsApp's bridge takes the variation selector U+FE0F off an emoji, Signal's puts it on. Reactions that come in have
  it. So two emojis are compared without it.
- Changed here: one new `m.reaction` is enough. When the network has it, the bridge's bot redacts the old one. If
  it fails, the old one stays and is right. For a moment there are two: the newer one shows.
- Changed or taken back on the phone: the bridge redacts the old one as the user, then sends the new one.
- The same emoji once more is ignored, and the bridge keeps the first event. So taking back redacts all of the user's
  reactions on that message where one person has one; about an event the bridge doesn't know it stays silent.
- What fails is said by the bridge's bot in a notice that answers the reaction or the redaction ("⚠️ Your reaction was
  not bridged: …", or "may not have been bridged" when no answer came in time). WhatsApp's and Signal's bridges do that
  for every error in sending. After a failed removal the network still has the reaction; redacting again tries again.
- Three failures come without a notice: nobody is logged in (`portal.go`: only messages get one), the bridge doesn't
  know the message, or it is still sending it. So Corvy asks the bridge for the login first (`whoami`) and refuses
  without one, or while it is still connecting. A short break (`TRANSIENT_DISCONNECT`) is no reason to refuse. A message
  that never arrived takes no reaction either. The third, a reaction to your own message in the second it is being sent,
  is not caught.

**Emojis:** from Unicode Emoji 16.0 (in macOS since 15.4) and CLDR 48 for names and words in English and German, both
under the Unicode License v3. `scripts/emoji.py` makes `app/ui/emoji.js` from them; the app loads nothing.

Sources: (1) https://faq.whatsapp.com/424198503229937/?cms_platform=web, read as a search engine's summary: the page
didn't load for a script. (2) https://smartphones.gadgethacks.com/how-to/use-any-emoji-as-message-reaction-whatsapp-for-ios-android-desktop-and-web-0385080
(2022). (3) https://www.androidpolice.com/how-to-use-whatsapp-message-reactions/ (2023). (4)
https://blog.whatsapp.com/reactions-2gb-file-sharing-512-groups. (5) Signal-Desktop v8.39.3,
`ts/reactions/preferredReactionEmoji.std.ts`. (6) Signal-Android, main on 2026-12-29, `EmojiValues.kt`. (7) Signal-iOS,
main on 2026-12-29, `ReactionManager.swift`. (8) Signal-Desktop v8.39.3, `ts/state/selectors/message.preload.ts`.
(9) https://wabetainfo.com/whatsapp-is-rolling-out-message-reactions-to-everyone/ (2022).
Bridges: `pkg/connector/capabilities.go` and `handlematrix.go` of each; mautrix-go `bridgev2/portal.go`,
`bridgev2/messagestatus.go`, `event/capabilities.go`. Messenger, Instagram and LinkedIn: their help pages describe the
steps, not the row (https://www.messenger.com/help/1602676269761759, https://www.linkedin.com/help/linkedin/answer/a552661).
