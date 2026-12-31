# The door: how other programs on this Mac send

*Agreed first, built next. Until the code is there this page is the plan, then it is
the description, and `crates/inbox/tests/door.rs` checks its lines.*

A program of the same user starts `inbox door` and talks to it in lines of JSON over
stdin and stdout. It gets no port, no login and no token. What it hands in goes into
the same queue as what is written in the window: one number per message, nothing twice,
nothing lost, one after the other in each chat. The window shows it at once, and what
stands half-written in its field stays there.

If the door ends (an update, a crash), start it again, say hello, and hand in once more
whatever you don't know to be sent. The same number again changes nothing.

## Lines

Every request has `do` and a number `n` of the caller's choice, and gets exactly one
answer with the same `n`: `is` (a message and what became of it), `ok` (anything else)
or `no`. What happens later comes by itself, as `is` without `n`.

```
→ {"hello":1,"key":"…"}
← {"hello":1,"as":"Name","agent":false,"can":["send","react","again","take_back","seen","revoke"],"most":{"text":30000}}

→ {"n":1,"do":"send","id":"…","chat_id":"!…","text":"…","at":1798700000000,"reply_to":"$…"}
→ {"n":2,"do":"react","id":"…","chat_id":"!…","event_id":"$…","emoji":"👍","on":true}
→ {"n":3,"do":"again","id":"…"}
→ {"n":4,"do":"take_back","id":"…"}
→ {"n":5,"do":"seen","of":{"<id>":3}}
→ {"n":6,"do":"revoke"}

← {"n":1,"is":{"id":"…","v":1,"state":"waits"}}
←       {"is":{"id":"…","v":2,"state":"waits","code":"away","why":"WhatsApp isn’t running right now."}}
←       {"is":{"id":"…","v":3,"state":"sent","event_id":"$…"}}
←       {"is":{"id":"…","v":4,"state":"failed","code":"refused","why":"…","event_id":"$…","again":false}}
← {"n":5,"ok":{}}
← {"n":1,"no":"no_chat","why":"There is no such chat."}
```

- **`id`** is given by the caller: 16 to 64 of `A–Z a–z 0–9 - _`, at least 64 random
  bits. It is the message's number for good, on the server and as `events.txn` in the
  index. A reaction has one too, and so has taking it back (`on: false`).
- **`at`**: when the user pressed send, in milliseconds. For display only. Whether a
  message has become too old is counted from the moment the door has it.
- **`most.text`**: the longest text in bytes of UTF-8. That fits through the
  server; a network may take less, then it is `refused`. Read it, don't build it in.
- **Unknown fields** and unknown lines without `n` are skipped by both sides. An
  unknown `do` is answered with `no: unknown`. An unknown `code` counts as `other`:
  show `why`, which is always a whole sentence. It is text, never HTML.
- **New things** don't raise the number in `hello`: `can` says what this Corvy does.

## What became of it

| `state` | |
|---|---|
| `asks` | It lies in the chat and waits for the user. Only for agents. |
| `waits` | It is on the disk and goes by itself. With `code: away`, the server or the network isn't there right now. |
| `sent` | The server has it. That isn't the last word: the network can still refuse it. |
| `failed` | It stands there until somebody decides. |
| `gone` | Taken back, here or in the window, or the user said no. |

`failed` has one of these codes:

| `code` | |
|---|---|
| `away` | Nobody was there for a minute. |
| `logged_out` | The network has to be connected again on the Mac. |
| `late` | The Mac slept, or Corvy didn't run, for more than ten minutes. |
| `login` | It may have arrived, and Corvy has another login by now, so the server wouldn't know it again. |
| `refused` | The network didn't take it, possibly minutes after `sent`. |
| `other` | |

- **`unsure: true`**: it may have arrived all the same. Also with `gone`.
- **`again`** says whether *try again* works for this one. If not, a new try is a new
  message with a new number.
- **`v`** goes up with each change. `seen` names the one that was seen, so nothing that
  changed meanwhile gets lost.
- **After `hello`** comes the state of every message of this caller that isn't `seen`
  in its newest `v`, however long ago that was.
- **Seen isn't forgotten.** The text goes, but the number, the chat, a checksum of the
  content and the `event_id` stay for good. The same number again is answered with its
  state, never sent again.

## No

Nothing was taken over, and the same line again gets the same answer, except after
`later`.

| `no` | |
|---|---|
| `key` | This key isn't valid, or not any more. The door ends. |
| `denied`, `nobody`, `asked` | To a request for a key: the user said no, or nothing for ten minutes, or another program's question is still open. The door ends. |
| `later` | The door can't write anything down right now: disk full, another version of Corvy starting. Same number again, later. |
| `taken` | This number is another message already: other chat, text or answer. |
| `no_chat`, `no_message` | It isn't there, or this caller may not see it. |
| `not_here` | This chat takes no messages, no reactions or not this one, or agents may not write in it. |
| `too_long` | |
| `too_late` | *Again* or *take back* for something that is on its way or done. |
| `locked` | This can only be changed in Corvy's window. |
| `unknown`, `bad` | No such `do`; a line that can't be read. |
| `other` | |

## Who is at the door

- **Without a key: an agent.** The rules for agents hold: only chats they may see,
  and what they write waits for the user.
- **With a key: the user**, writing with another program. What it hands in goes out
  without a question.
- **With a wrong or ended key: nobody** (`no: key`). It doesn't become an agent, or the
  user's own messages would go under other rules without a word.

A program asks for its key once, on the same line:

```
→ {"hello":1,"ask":"Name"}
← {"ask":"waits"}                                   the window shows the question
← {"hello":1,"key":"…","as":"Name","agent":false,…}  or  {"no":"denied","why":"…"}
```

- Only a click in the window gives a key, and it is said this one time. The program
  keeps it in a file of its own (0600). Corvy keeps only its checksum; no command shows
  it, and it is never in an argument, an environment variable or a log.
- One question at a time, and the same one isn't asked twice: after a no, the next
  request under that name stands only in the settings, where the user can still say yes.
- Each program has a key of its own. The list of what others have sent says which one
  it was. A new yes for the same name ends the old key and goes on with its messages.
- It ends in the window or with `revoke`, at once: open doors close, and what still
  waits from it goes nowhere until the user decides in the window.

**What this doesn't stop.** An agent with a shell is the same user to macOS. It can read
the key where the other program keeps it, the server's token in `~/.config`, or write
into the queue. The key separates who may do what and prevents mistakes; it is no lock.
So the window says "may write in your name", not "only this program can". Why Corvy
doesn't look at the calling program's signature instead, and what a lock would need:
[research](research/2026-12-31-agents-write.md).

## Next, in the same form

They come later and are only laid out here, so that nothing above has to change.

```
→ {"n":7,"do":"settings"}                          ← {"n":7,"ok":{"settings":[…],"trouble":[…]}}
→ {"n":8,"do":"set","name":"maps","on":false}      ← {"n":8,"ok":{}}
→ {"n":9,"do":"put","chat_id":"!…","to":"muted"}   pinned, active, snoozed (with "until"), settled
→ {"n":10,"do":"read","chat_id":"!…","event_id":"$…"}
→ {"n":11,"do":"get","event_id":"$…","size":"small","into":"/folder/of/the/caller"}
                                                   ← {"n":11,"ok":{"path":"…","mime":"…","bytes":1234}}
→ {"n":12,"do":"file","id":"…","chat_id":"!…","path":"…","text":"…","voice":false}   ← is, as for send
```

- `settings` is the list the window gets (`settings.rs`), with `locked: true` where the
  door can't loosen. What agents may read or write can be seen through the door and made
  narrower, never wider, with a key either.
- What was changed through the door is noted like a command's change: the window says so,
  with *Undo*.
- `read` only for what was on the caller's screen: the other side sees it.
