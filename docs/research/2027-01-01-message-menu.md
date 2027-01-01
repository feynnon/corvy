# What can be done with a message: Signal's "…", and what of it Corvy could do

Date: 2027-01-01. Question of the owner: Signal has a "…" at a message with several choices in it; is that worth having
in Corvy, too? Read: Signal for Android (c05596c, 2026-12-18) and for the desktop (2ad75a9, 2026-12-17), and the bridges
in the versions of `versions.env`. Nothing was sent.

**Result:** on a computer yes. Signal's "…" beside a message opens the menu of a right click, and Corvy had that menu
without showing it: Copy and Save couldn't be found without knowing. Now the same button stands beside a message. On a
phone no: a long press opens the menu there, in Signal as in Corvy. Worth adding to the menu, in this order: **Edit** and
**Delete for everyone**, Select, Info.

## Where Signal has a "…"

| | What it is |
|---|---|
| Desktop, beside a message | opens the whole menu. In a narrow window it is the only button left of four (1) |
| Android, long press | the last sign in the bar of emojis: more emojis, which is the plus in Corvy. What can be done stands in a list below the message (2) |
| Android, several selected | what has no room in the bar at the bottom (2) |

## What is in it

| Signal (1, 2) | Corvy | |
|---|---|---|
| React, Reply, Forward, Copy, Save | has it | |
| Edit | missing | every bridge passes it on |
| Delete | missing | every bridge passes it on for everyone; none deletes only for you |
| Select several | missing | for forwarding, copying and deleting; nothing a bridge has to do |
| Info: delivered to, read by | missing | the bridges hand over who read it, Corvy's index doesn't keep it |
| Pin | no | no bridge passes it on from here; that somebody else pinned something arrives as a line |
| Reply privately, Star | later | possible without a bridge, and rarely needed |
| Payment, sticker pack, end a poll, resend | no | Signal's own, or Corvy has it (Try again) |

How long a message can still be changed or deleted, as the bridges say it (3). After that the line has to be gone, or the
window promises what the network refuses:

| Network | Edit | Delete for everyone |
|---|---|---|
| Signal | 24 hours, 10 times | 24 hours |
| WhatsApp | 15 minutes | 2 days |
| Messenger, Instagram | 15 minutes, 5 times | no limit named |
| Telegram | 48 hours with one person and in small groups | no limit named |
| LinkedIn | 60 minutes, only some kinds | 60 minutes |
| Slack | what the workspace allows | no limit named |

Corvy's index already shows when somebody else changed or deleted something. Both would go through the queue for what
you send (`outbox.rs`), so that they show at once and say so if they fail.

## Sources

1. Signal-Desktop, `ts/components/conversation/TimelineMessage.dom.tsx`
2. Signal-Android, `app/src/main/java/org/thoughtcrime/securesms/conversation/ReactionMenu.kt` and
   `conversation/v2/ConversationFragment.kt`; looked at in version 8.40.2
3. mautrix, `pkg/connector/capabilities.go` of each bridge (`EditMaxAge`, `EditMaxCount`, `DeleteMaxAge`, `DeleteForMe`)
