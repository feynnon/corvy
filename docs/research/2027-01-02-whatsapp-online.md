# Online on WhatsApp only as long as wanted, and a listener beside the bridge

Date: 2027-01-02. Task: show who is typing, who is online and when they last were on WhatsApp, without changing the
bridge, and be sure that the user counts as online there no longer than they want. It builds on
[what WhatsApp gives a linked device](2027-01-01-whatsapp-data-and-presence.md). Read: mautrix-whatsapp v0.2612.0,
mautrix-go v0.34.0, whatsmeow `64f1e9c15737`. Tried on a made-up network: an own server, the real bridge library, invented
people, and being online kept exactly as the bridge does.

**Result**

- **`viewing_chat` of the unchanged bridge is enough for "typing".** It makes the user online and forgets it after a minute.
- **An answer of 200 doesn't mean the user is offline again.** See below; Corvy now repeats it in a way that works.
- **"Online" and "last seen" need no change in the bridge either.** A `main.go` of ours runs it as a library and adds a
  second listener to its connection. It hears what the bridge lets go by, also which chats are locked on the phone.
- **Going back is free at the same version:** both bridges in turn on one database with a made-up login keep the same
  login, and no table changes (`tests/bridge-back.py`). An older bridge ends at once, with code 15, if a newer one has
  changed the database; that is so without ours too.
- **A new room can say from the start that its chat is locked,** without a change in the bridge: every room is made by its
  bot, which is an exported field. Ours stands in for it. Two places want to know more of the bot than the interface has:
  one asks for another interface, which ours has too, and the command `set-pl` for the very type, so it gets the
  bridge's own. Both are looked for in the source with every build.

## When closing a chat doesn't reach WhatsApp

The bridge takes the chat off its list, then tells WhatsApp, and if that fails it only writes a warning
(`HandleMatrixViewingChat`, `setViewingChatDevice`). It can fail in two ways:

| Why | What follows |
|---|---|
| The connection to WhatsApp is dead | Nothing: the user is offline there, and the bridge says so itself when it connects again |
| Whoever asked has gone before it was said: Corvy waits 3 seconds, `SendFrame` gives up with the request | The user stays online without an end. A second `DELETE` finds nothing to close and is answered with 200 |

So after an answer that didn't come, Corvy closes, opens and closes the chat anew, until there is one. Opening it has the
same gap the other way round: WhatsApp may know the user is online, and the bridge not remember having said it.

How long the user stays online after the chat is closed, on the made-up network:

| | before | now |
|---|---|---|
| the bridge is quick | 0.2 s | 0.2 s |
| it takes 5 s and then says nothing | over 75 s, without an end | 8.0 s |
| it takes 5 s and says it late | 5.2 s | 5.2 s |
| it was slow when the chat was opened | not tried | 0.2 s |
| the next chat is one it refuses | not tried | 0.2 s |
| Corvy quits meanwhile | not tried | offline when it has quit, 5.0 s |
| Corvy is killed | 44 and 59 s | 59.1 s |

## What else turned up

- **After each new connection the bridge says the user is offline**, and opening the same chat again changes nothing for it.
  So typing stays silent until the chat is closed and opened. Our start of the bridge tells the app when to do that.
- **whatsmeow says nothing about single changes when it reads a whole collection anew**, for example after an error. So
  which chats are locked is read once more then. It also doesn't pass on changes that take an entry away.
- **The bridge's log has every question to its provisioning API**, with the room. Ours about a person goes past that log,
  behind the same secret.
- **A question that waits holds up the end of the bridge.** `http.Server.Shutdown` waits up to 5 seconds for what is being
  answered, before the bridge takes leave of WhatsApp, and after 5 seconds launchd kills it (`exit timeout = 5` in
  `launchctl print`). With a chat open there is always a question of ours waiting, for up to 25 seconds. It now ends with
  the bridge: 0.1 seconds instead of 5.0.
- **The lock on the phone and the one in Corvy, together:** the real bridge with a made-up phone, a real server and the real
  index. Deleted and written to again, five times: each new room was locked before a word of it could be seen, in 2200
  looks. Without the event in the new room, 1475 of 3323 looks saw it. What is locked here stays locked when it is opened
  on the phone, in a new room too.
- **Two commands of the window can overtake each other** if they are `async` in Tauri. Where the last one counts, they
  mustn't be.

## On from the start

Decided by the owner on 2027-01-02, knowing what it costs: others see the user online while they look at a WhatsApp chat,
and their phone gets no notifications meanwhile. Off, hardly anyone would find it. The README and the setting say what it
costs, and the setting turns it off. If a command turns it on again after that, the window says so.

## With a real account

One run over the ordinary bridge, counts only: 3 minutes without, 8 minutes with one chat open, 2 minutes after it.

| | |
|---|---|
| chat opened, and said again every 40 seconds | 12 times, each answered with 200 |
| chat closed | 200 at the first try |
| the bridge couldn't tell WhatsApp | never |
| the connection to WhatsApp | stayed up |
| chats with something unread, before and after | the same |
| somebody began to type: without, with, after | 0, 0, 0 |

**Going online and offline again works with a real account. Whether typing arrives is still open:** nobody sent a message
in these 13 minutes either, so the zeros say nothing. The next try has to begin while somebody is writing.
