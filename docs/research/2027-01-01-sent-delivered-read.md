# Sent, delivered, read: what each network tells

Date: 2027-01-01. Question: can the window show how far a message got, as WhatsApp does with its ticks? Does that
information reach this Mac, what does each network leave out, and does anything else change when Corvy reads it?

**Result:** yes. "Read" has always arrived and was thrown away; "sent" and "delivered" arrive once the bridges are told
to say so (`message_status_events: true`). Both are in the index now (`marks.rs`). Nothing else changes for it: no chat
moves, counts as unread or comes back, and the window isn't woken more often by read marks than before.

## What each network tells

| | Sent | Delivered | Read, chat of two | Read, group | Failed |
|---|---|---|---|---|---|
| WhatsApp | yes | chat of two | yes | yes, by whom | yes |
| Signal | yes | chat of two | yes | yes, by whom | yes |
| Facebook | yes | only encrypted chats of two | yes | yes, by whom | yes |
| Instagram | yes | no | yes | yes, by whom | yes |
| LinkedIn | yes | no | yes | yes, by whom | yes |
| Telegram | yes | no | yes | no | yes |
| Slack | yes | no | no | no | yes |

- **A group never says "delivered".** The bridge library drops it for everything but chats of two
  (`handleRemoteDeliveryReceipt`).
- **Who has switched read receipts off** never shows as having read, in WhatsApp and Signal alike. There is no way to
  tell that from somebody who hasn't looked yet.
- **When something was read isn't known.** The time in a read mark is when our own server got it: a receipt that was
  five seconds old came out with the time of its arrival.
- **Nothing comes for the time before.** Old messages that are copied when an account is connected bring no status.
- "Played", for voice messages, is dropped by WhatsApp's and Signal's bridge.
- **Where a network knows only "sent"** (Slack, groups in Telegram) the index doesn't say it: one tick at every message,
  for ever, would look as if nobody had got it. That a message wasn't sent, it says.

## How it was tried

1. **A server and a bridge of their own, with made-up people:** Tuwunel v2.1.1 and a network that doesn't exist, built
   on the same bridge library as the real ones (mautrix-go v0.34.0), with our own config. It was told what "happens".

   | What happened | What arrived |
   |---|---|
   | sent from Corvy | `SUCCESS`, at once |
   | delivered | `SUCCESS` with `delivered_to_users` |
   | read | a read mark of that person at that message |
   | written on the phone | no "sent", because the message comes from the network; delivered and read as above |
   | refused by the network | `FAIL_RETRIABLE` with the reason |
   | in a group | "sent"; deliveries are dropped; one read mark per person |
   | `notification_count` after any of it | 0 |

2. **An installation from before:** the index was made by the version before, then the new one opened it. The marks from
   before were there after its first round. Then the bridge stopped, got the new line in its config and started again,
   and a message sent in between went out and came back as "sent".
3. **Hundreds at once:** 300 and 4000 messages were written while the bridge was away; then it came back and told all
   of it within seconds. Unread counts on the server and in the index, the order of the chats and their times were the
   same before and after. Then Corvy 0.1.0 went on with the same index and came back to the new one: a message it had
   seen alone has no state instead of a wrong one, and what was read meanwhile is known.
4. **A real account, read only, numbers only:** of the WhatsApp chats of two written in lately more than half had a
   read mark, and groups of WhatsApp and Signal had some too. Asking the server for the marks of 40 chats at once takes
   half a second.

## What we make of it

- A read mark says "everything up to here", so the newest per person and chat is enough. Time and row of the message it
  is at decide, as they do for the order in the chat. It only goes forward: a receipt for an older message may come late.
- **But not that everything up to there arrived.** Nobody reads what never got to them. So a later mark makes a message
  "read" only if somebody said that one went out: the bridge, the network it came from, or a mark that was once at this
  very message (a bridge sets one only at a message that it has a number of the network for). Of a message from before
  the bridges told, only such a mark says anything, also in WhatsApp and Signal. Their bridges do write a line for every
  error of the network, but not when they are stopped while they send: the library then drops the result
  (`handleSingleEvent`, "if portal.backgroundCtx.Err() != nil"), and what waits behind it lies only in memory. Tried with
  the made-up network: one message hung, a second waited behind it, the bridge was stopped and started again. Neither
  went out, there was no line and no status, and a third one was read.
- **"May not have been bridged"** is the line for a message of which the network said nothing in time. It may have arrived
  or not, and that is what the window says, unless a mark is at it.
- **In a group only those count who were in it when the message was written.** For an index from before that is known
  only from the time of their last change of name or picture on; until then the count may be too low, never too high.
  Who leaves and comes back while this Mac is off: the server then hands over only how it ended, in a sync that says
  `limited`, and the time of that event is when they came back.
- **Delivered counts more than sent, and sent more than failed:** a bridge gives a message up after a while and the
  network may take it after all; then `SUCCESS` comes late.
- **A failed message isn't read** because a later one was.
- **Without a word from the bridge nothing is claimed.** When a network's bridge spoke for the first time is kept
  (`status_since:…`); messages from before have no state unless somebody has read them.

- **Nor for ever.** A message the bridge hasn't spoken of is "waiting" for a day. After that nobody knows: somebody may
  have told the bridge to say nothing.

## What it weighs

Measured with 4000 messages in a chat of two, each sent and delivered, so two events each; the same again without them.

| | without | with | for one message |
|---|---|---|---|
| index | 2.40 MB | 2.63 MB | 60 bytes |
| server, its tables | 9.1 MB | 13.0 MB | 1 KB |
| server, the whole folder before it has tidied up | 22.4 MB | 38.7 MB | 4 KB |

Somebody who writes 6000 messages a year gets 0.4 MB more in the index and 6 MB more on the server, 25 MB at the very
most. Read marks replace each other: one row for each person in a chat.

**And how long it takes** (2027-01-02, release build, median of three runs, the Mac busy with other things, so only the
comparison counts). "First" is what showed the ticks first: the list took half as long again. Now the list looks up one
name for a chat instead of everybody's, every question to the index is prepared once, and only messages of one's own
are looked up.

| | before the ticks | first | now |
|---|---|---|---|
| list of 800 chats, the last message one's own in all | 35 ms | 56 ms | 25 ms |
| the same, one's own in 35 of 100 | 34 ms | 44 ms | 18 ms |
| chat of two, the last 80 messages | 2.8 ms | 2.9 ms | 0.8 ms |
| chat of two, all 3000 | 102 ms | 109 ms | 25 ms |
| group of 200 people, all 3000 | 102 ms | 107 ms | 27 ms |

## Who is asked

Nobody but our own server. `message_status_events` is used in one place of the bridge library, where it decides whether
the bridge writes such an event into the chat (`bridgev2/matrix/connector.go`, `SendMessageStatus`); what it gets from
the network and what it asks there is the same without it. The marks from before come with `GET /sync` from the server
on this Mac.

## A failure that nobody heard of

Some errors a bridge hands on as they are. It then writes nothing into the chat, and the message looks as if it had been
sent. With the status it is known. Tried with the made-up network: an error with a notice gives a notice and
`FAIL_RETRIABLE`, a plain one only `FAIL_RETRIABLE`. Which ones, see the next section.

## What the network refused: may it go again, and what does deleting take away?

2027-01-02. Question: the window shows the reason below the message itself instead of the bridge's line. Can it offer Try
again and Delete there, on every network, without anything arriving twice or vanishing for others? Read in the sources
of all seven bridges and the library (versions below), then tried with the made-up network.

**How sure a bridge says it is** stands only in its line: "was not bridged" or "may not have been bridged". The status event
has no field for it. And "was not" isn't always right.

| | what it means | Try again | Delete |
|---|---|---|---|
| "was not", found before anything goes out | not connected, logged out, only admins may write, a file that couldn't be made ready, something the network has no word for, too long, too large; and Slack's own no | sends it once | takes it away here; nobody else ever had it |
| "was not", any other | the network said no, maybe only to the last of several tries | might send it twice | only here, while others may have it |
| "may not have been" | no answer, "failed to reach …", trouble on the other side (500 and up), anything unexpected | might send it twice | only here, while others may have it |

- **"Was not" is set by hand, and four bridges try again by themselves before they write it.** LinkedIn's sends a message
  again after a broken connection and after 502, 503 and 504; Signal's up to three times after a lost connection and after
  500 and 503; WhatsApp's once, when the connection is back; the client that Messenger's and Instagram's use, after an error
  of the request. If the last try then gets a 429, 403 or 404, the line says "was not", though an earlier one may have
  arrived. Found by a second reader; the first version of this note said that "was not" holds everywhere but in Slack.
- **Slack's "unexpected error from Slack"** isn't sure for another reason: that is what its bridge calls every answer it has
  no words for. Among them are `internal_error` and `fatal_error`, and of both Slack writes: "It's possible some aspect of
  the operation succeeded before the error was raised." It tries again only after a 429, where nothing was done, so its
  other ones are sure.
- **So Corvy has a list of the reasons that are sure** (`marks::NEVER_WENT`): what a bridge finds before it gives anything to
  its network, and Slack's own no. Any other, also one that a new version of a bridge comes up with, is "may not have
  been". There is a button only where it is sure, so nothing arrives twice. What that costs: no button where the network
  did say no at the first try, as with WhatsApp's "no permission" or when Signal was asked too often.
- **`FAIL_PERMANENT` by itself isn't sure either,** for the same reason, and the line comes a moment later. Only **Telegram's
  bridge never writes one** about a message it couldn't send (`humaniseSendError`). There it is sure, because all that set it
  come before anything is sent. `FAIL_RETRIABLE` isn't, also there: "failed to reach Telegram" is one where no answer came.
  The first version of the ticks said "Not sent." there, which may have been wrong; now it says "This may not have been
  sent."
- **Deleting one** is a redaction. The bridge looks for the message in its own table, where it is only once it was sent,
  finds none (`handleMatrixRedaction`, `ErrTargetMessageNotFound`) and says nothing in the chat. If the message arrived
  after all, the bridge has a number for it and would delete it for everybody: so Corvy asks its index right before, and
  refuses if the message is known by then.
- **Trying again with the same number** does nothing: the server knows it and gives the bridge nothing new. So it is a new
  message, and the old one leaves once the server has the new one. Until then only one of the two is drawn. If nothing comes
  of the new one (called off, or Corvy ends before its file is ready), the old one stands there again, with its file.
- It would be refused again if it is too long, too large, or only some may write there, so there is only Delete.
- **The status event comes a few milliseconds before the line.** Drawn at once, the text would change under one's eyes, from
  "may not have been sent" to "Not sent" with its reason. So in an open chat it waits up to a second for the line.

Tried with the server, the index and the bridge library of above and the made-up network (its bridge refused with
"was not" and a reason of the list, and for good without a line):

| | what happened |
|---|---|
| the same message, same number | the server gave the same id back, the bridge was asked nothing |
| the same message, new number | the network got it once |
| the refused one redacted | the network was asked to delete nothing, the bridge wrote no second line |
| for comparison, one that arrived redacted | the network deleted it for everybody |

## What is on its way when a bridge ends

2027-01-02. Question: what becomes of a message that a bridge is just sending when Corvy itself ends it, for an update or
to give it a new line? Tried with launchd, a whole installation and the made-up network, which took 6 or 20 seconds for
one message; a second one waited behind it. "Before" is the same without `setup/last_words.rs`.

| | before | now |
|---|---|---|
| `inbox setup` gives the bridge its line | both gone, without a word | both went out, 3 s later than before |
| a new version of the app starts everything again | both gone, without a word | both went out, 14 s later |
| one that hangs for good | both gone, without a word | both gone after 30 s; the window claims nothing of them |

The server isn't the reason: it gives a bridge that is away what came meanwhile once it is back. What is lost is what it
had given to the bridge already. So the queue waits as well, until the bridge has ended. Not covered: a crash, a power
cut, somebody who ends a bridge by hand, and an app in the Trash.

**An index that hears late.** Same day, found by a second reader. If the server starts again too, as when the app was moved,
the index asks for it after 1, 2, 4 … 60 seconds. A message that goes out before that is unknown to it, and asked what is on
its way, it said: nothing. Tried with a message through the door the moment the server was back, a start of three seconds and
a network that takes three seconds for it, the app moved each time:

| | gone without a word | the setup took |
|---|---|---|
| what is on its way comes from the index | 3 of 6 | 8 s, or 37 s: it waited for the one that was gone |
| it is written down beside the bridge (`handed.rs`) | 0 of 6 | 10 s |

With it came reactions, votes and notes, which the bridges lose in the same way.

**A lock that outlives its file.** Same day. Once a bridge had ended, the next message was sometimes still told "Corvy is being
set up anew", and a test of this failed in 2 of 14 runs. macOS lets go of a file's lock only when nobody has the file
open, and a program that is just being started has all files of the one that starts it, until it runs. Measured with a
program that gives a lock back and asks for it again while it starts others: still taken 16 of 26,411 times, for up to
0.2 ms. Given back by name (`unlock`) before the file is closed: 0 of 26,757. The test with four threads that start
programs beside it: 9 of 40 runs failed before, 0 of 40 after (`sender::real::Held`).

**Three bridges under another name.** Same day, found by the second reader, too: what a bridge calls its network in its chats
(`BeeperBridgeType`) isn't always the name of its folder. Slack's says `slackgo`, those of Messenger and Instagram `facebookgo`
and `instagramgo`; the other four say what we say. The index took that over, so nothing was written down for these three, and
agents saw Slack's chats though Slack was kept from them. Tried with the made-up network under the name `slackgo` and eight
seconds for a message, the app moved each time. Whether one is lost depends on how fast the services start:

| | gone without a word | an agent, Slack kept from it, sees |
|---|---|---|
| the name as the bridge says it | 2 of 6 | the chat |
| the name of its folder (`config::network`) | 0 of 6 | nothing |

An index that had the chats under the old name was set right when the new version started. With a name nobody knows, the
bridge's bot told which one it is.

## In the window

2027-01-02. Four ways to show it were drawn side by side: ticks as in WhatsApp; a face beside the bubbles, up to where
that person has read; a word below the last message read and the last delivered; a ring that fills with everybody who has
read it. The owner took the first: everybody knows it, it needs no word, and nothing moves. Three things turned out
differently from the drawing:

- **The number in a group is always there,** also when everybody has read it. Left out then, it would say less the more
  people have read it.
- **A message the network doesn't take for two seconds gets a clock** where its tick will be, until it has it. Without it
  there would be nothing at all to see, and that is also what a message from before looks like.
- **A message the network refused has "Not sent." below it.** Somebody who saw only the picture nearly missed the ring
  with "!". It says why and what can be done about it, as with a message that never left the Mac.

A tick that comes or changes draws no bubble and no row anew, so what somebody has selected, a card that is open and a
glide go on (`app/tests/ticks.mjs`, `glide.mjs`).

Tried in the real window with the server, index and bridge library of above and the made-up network: sent from the window,
then delivered, read, refused with and without a reason, and sent while the bridge was away.

## Should agents see it?

Not switched on; a proposal. **Yes, for the user's own messages in chats of two:** `got` answers "has she read it?" and
"did it go out at all?", and "remind me if he hasn't read it by tonight" needs it. In groups only how many, without
names: who reads when is something about other people, and no task needs it. It follows the switch that keeps a chat
from agents. Whatever they get, they can't send anything.

## Sources

- mautrix-go v0.34.0: [`bridgev2/portal.go`](https://github.com/mautrix/go/blob/v0.34.0/bridgev2/portal.go)
  (`handleRemoteDeliveryReceipt`, `handleRemoteReadReceipt`, `handleMatrixRedaction`),
  [`bridgev2/messagestatus.go`](https://github.com/mautrix/go/blob/v0.34.0/bridgev2/messagestatus.go) (the line in the chat: `ToNoticeEvent`),
  [`bridgev2/errors.go`](https://github.com/mautrix/go/blob/v0.34.0/bridgev2/errors.go) (the library's own),
  [`event/beeper.go`](https://github.com/mautrix/go/blob/v0.34.0/event/beeper.go) (the event `com.beeper.message_send_status`),
  [`bridgev2/matrix/connector.go`](https://github.com/mautrix/go/blob/v0.34.0/bridgev2/matrix/connector.go) (`SendMessageStatus`)
- The bridges in the versions of `versions.env`, `pkg/connector`:
  [WhatsApp](https://github.com/mautrix/whatsapp/blob/v0.2612.0/pkg/connector/handlewhatsapp.go),
  [Signal](https://github.com/mautrix/signal/blob/v0.2612.0/pkg/connector/handlesignal.go),
  their errors ([WhatsApp](https://github.com/mautrix/whatsapp/blob/v0.2612.0/pkg/connector/errors.go),
  [Signal](https://github.com/mautrix/signal/blob/v0.2612.0/pkg/connector/handlematrix.go)),
  [Meta](https://github.com/mautrix/meta/blob/v0.2612.0/pkg/connector/handlemeta.go) and its
  [encrypted chats](https://github.com/mautrix/meta/blob/v0.2612.0/pkg/connector/handlewhatsapp.go),
  [LinkedIn](https://github.com/mautrix/linkedin/blob/v0.2611.0/pkg/connector/handlelinkedin.go),
  [Telegram](https://github.com/mautrix/telegram/blob/v0.2612.0/pkg/connector/handletelegram.go) (`updateReadReceipt`),
  [Slack](https://github.com/mautrix/slack/blob/v0.2612.0/pkg/connector/handleslack.go) (`wrapReadReceipt`: only one's own);
  what they can't send: `pkg/connector/errors.go` of WhatsApp, Signal, Meta and LinkedIn,
  [Telegram](https://github.com/mautrix/telegram/blob/v0.2612.0/pkg/connector/handlematrix.go) (`humaniseSendError`),
  [Slack](https://github.com/mautrix/slack/blob/v0.2612.0/pkg/connector/handlematrix.go) (`wrapSlackMatrixError`);
  what they call themselves: `GetName` in each one's `connector.go`, as [Slack's](https://github.com/mautrix/slack/blob/v0.2612.0/pkg/connector/connector.go)
- Slack: [the errors of `chat.postMessage`](https://docs.slack.dev/reference/methods/chat.postMessage), read on 2027-01-02
- Matrix: [receipts](https://spec.matrix.org/latest/client-server-api/#receipts)
