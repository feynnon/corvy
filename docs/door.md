# The door: how other programs on this Mac send

*Built on 2026-12-31 (`crates/inbox/src/door.rs`). `crates/inbox/tests/door.rs` checks these
lines with the real programs.*

A program of the same user starts `inbox door` and talks to it in lines of JSON over
stdin and stdout. It gets no port, no login and no token. What it hands in goes into
the same queue as what is written in the window: one number per message, nothing twice,
nothing lost, one after the other in each chat. The window shows it at once, and what
stands half-written in its field stays there.

If the door ends (an update, a crash), start it again, say hello, and hand in once more,
in the order they were written, all that got no answer. The same number again changes
nothing. **What got no answer is uncertain, never "not sent"**, however the door ended:
whoever gives it a new number may send it twice.

**Not there, or too old?** A door always says a line on stdout first. If none comes, look
at how it ended. A Corvy that has no door yet exits with 1, and what it says on stderr
begins with `inbox: unknown command "door"`: it needs an update. Anything else, such as
no program at that place, isn't there right now: during an update it is gone for a
moment. Try again, with pauses.

## Lines

Every request has `do` and a number `n` of the caller's choice, and gets exactly one
answer with the same `n`: `is` (a message and what became of it), `ok` (anything else)
or `no`. What happens later comes by itself, as `is` without `n`.

```
→ {"hello":1,"key":"…"}
← {"hello":1,"as":"Name","agent":false,"can":["send","react","file","again","take_back","seen","revoke","settings","set","put","read","get","accounts"],"most":{"text":30000}}

→ {"n":1,"do":"send","id":"…","chat_id":"!…","text":"…","at":1798700000000,"reply_to":"$…"}
→ {"n":2,"do":"react","id":"…","chat_id":"!…","event_id":"$…","emoji":"👍","on":true}
→ {"n":3,"do":"again","id":"…"}
→ {"n":4,"do":"take_back","id":"…"}
→ {"n":5,"do":"seen","of":{"<id>":3}}
→ {"n":6,"do":"revoke"}
→ {"n":7,"do":"settings"}
→ {"n":8,"do":"set","name":"maps","on":false}
→ {"n":9,"do":"put","chat_id":"!…","how":"settle","event_id":"$…"}
→ {"n":10,"do":"read","chat_id":"!…","event_id":"$…"}
→ {"n":11,"do":"get","event_id":"$…","longest":1600,"into":"/a/folder/of/the/caller"}
→ {"n":12,"do":"file","id":"…","chat_id":"!…","path":"/a/file/of/the/caller.jpg","text":"…","reply_to":"$…","voice":false}
→ {"n":13,"do":"file","id":"…","chat_id":"!…","of":"$…","text":"…","reply_to":"$…"}      the file of a message goes on into this chat
→ {"n":14,"do":"accounts"}

← {"n":1,"is":{"id":"…","v":1,"state":"waits"}}
←       {"is":{"id":"…","v":2,"state":"waits","code":"away","why":"Corvy’s server isn’t running right now."}}
←       {"is":{"id":"…","v":3,"state":"sent","event_id":"$…"}}
←       {"is":{"id":"…","v":4,"state":"failed","code":"refused","why":"…","event_id":"$…","again":false}}
← {"n":5,"ok":{}}
← {"n":7,"ok":{"settings":[…],"trouble":[]}}
← {"n":11,"ok":{"path":"…","mime":"image/jpeg","bytes":123456}}
← {"n":12,"is":{"id":"…","v":1,"state":"waits"}}
← {"n":14,"ok":{"accounts":[{"network":"signal","state":"connected"}]}}
← {"n":1,"no":"no_chat","why":"There is no such chat."}
```

- **`id`** is given by the caller: 16 to 64 of `A–Z a–z 0–9 - _`, at least 64 random
  bits. It is the message's number for good, on the server and as `events.txn` in the
  index. A reaction has one too, and so has taking it back (`on: false`).
- **`at`**: when the user pressed send, in milliseconds. For display only. Whether a
  message has become too old is counted from the moment the door has it. A time that can't
  be, in the future or before 2020, counts as now. The time it takes to make a file ready
  makes neither it nor what stands behind it older, only the time in which the Mac slept.
- **`most.text`**: the longest text in bytes of UTF-8. That fits through the
  server; a network may take less, then it is `refused`. Read it, don't build it in.
- **Unknown fields** and unknown lines without `n` are skipped by both sides. An
  unknown `do` is answered with `no: unknown`. An unknown `code` counts as `other`:
  show `why`, which is always a whole sentence. It is text, never HTML.
- **New things** don't raise the number in `hello`: `can` says what this Corvy does.

## What became of it

| `state` | |
|---|---|
| `asks` | It lies in the chat and waits for the user: it is from an agent, or from a program whose key has ended. |
| `waits` | It is on the disk and goes by itself. With `code: away` somebody isn't there right now, and `why` says who: Corvy's server, the network's bridge while Corvy is being set up anew, the disk if it is full, or the window if a voice message stands before it that only the window can make ready. |
| `sent` | The server has it. That isn't the last word: the network can still refuse it. |
| `failed` | It stands there until somebody decides. |
| `gone` | Taken back, here or in the window, or the user said no. |

`failed` has one of these codes:

| `code` | |
|---|---|
| `away` | Nobody was there for a minute. A reaction doesn't wait at all if its network isn't there: nothing should wait behind it. |
| `logged_out` | The network has to be connected again on the Mac. |
| `late` | The Mac slept, or Corvy didn't run, for more than ten minutes. |
| `login` | It may have arrived, and Corvy has another login by now, so the server wouldn't know it again. |
| `refused` | The network didn't take it, possibly minutes after `sent`. |
| `other` | |

- **`unsure: true`**: it may have arrived all the same. Also with `gone`, and with `refused` unless the
  reason is one that the network's bridge finds before it gives the message away.
- **`again`** says whether *try again* works for this one. If not, a new try is a new
  message with a new number. If nobody was there (`away`, `late`), trying one again sends all
  of this program in that chat that stand there for this reason, in their order. What the user
  wrote stays: only they can say that it still goes.
- **`v`** goes up with each change. `seen` names the one that was seen, so nothing that
  changed meanwhile gets lost.
- **After `hello`** comes the state of every message of this caller that isn't `seen`
  in its newest `v`, however long ago that was.
- **Seen isn't forgotten.** The text goes, but the number, the chat, a checksum of the
  content and the `event_id` stay for good. The same number again is answered with its
  state, never sent again.

- **`take_back` waits for nothing.** A file that is on its way goes no further: its own line is
  answered with `gone`, and so is one that stands behind it, when its turn comes.
- **What was taken back never goes.** That holds for a number that isn't here yet, too: the answer
  is `no_message`, but another door of the same program may be about to hand it in, and then it is
  `gone`. So take back only what nobody is meant to get, and give a new try a new number.
- **Taking back what the network has refused** takes it out of the chat as well: the server
  has it, and it would go on standing there as if it had been sent. `gone` comes once that is
  done, or written down so that it is done as soon as the server is there. The bridge's line that
  said why it wasn't sent is left out of the chat from then on.

**`settings`, `set`, `put`, `read`, `get` and `accounts` are done beside the rest**: they need the
index, the server or a bridge, which may take a while, and nothing that is sent waits for that. So
their answers can come later than those to what was asked after them. Among each other they keep
their order, only `accounts` waits by itself.

**What was asked for before the caller goes is still done**, all of it and also if nobody hears the
answers any more. Then the door ends.

## Files

**`file`** sends one, with a text or without. Corvy makes it ready as if it had been dropped into
the window: a photo is drawn anew, so it doesn't say where it was taken, and a video is made
smaller if the chat needs that. **`voice: true`** makes a voice message of any sound macOS can read,
in the format the network takes as one.

- `path` is absolute. The name of the file there is the one it is sent with.
- **The answer comes once Corvy's server has the file**: for a long video that may take minutes.
  From then on the caller's file isn't needed any more, and the message is like any other. What
  is handed in for the same chat meanwhile waits behind it, and so does `again` for one of those.
  `take_back` doesn't. Other chats don't either: three of them get a file ready at the same time, and texts need
  none of that.
- **The same again** after an answer that never came is right here, too. What is in the file counts, and its name,
  not where it lies. Of one that has a number already the file may be gone.
- `no: apart`: this network takes no words with such a file, or not so many. Send them before it,
  as a message of their own. A voice message never has any.
- `no: not_here`: this chat doesn't take it, `why` says what is in the way. What is too large is
  `not_here` before anything of it is read; a sound for a voice message may have 200 MB. `no: no_file`:
  there is no file at that place, or it can't be read.
- `no: later`: Corvy's server isn't there, the disk is full or has no room to make a video smaller,
  Corvy is being updated, or its login or index can't be read right now. As with a text, what is written
  after it stands behind it, and `why` says so if it is the disk.
- `no: other`: the server has a trouble of its own with it, or Corvy has. The same again is no use,
  and what comes after it goes.

**`of`** instead of `path` passes on what a message has: a picture, a video, a voice message or a
file, from any chat into any other. The caller needn't have it. There is either a `path` or an
`of`, else it is `bad`.

- It goes as when the window passes it on: made ready like any other, and it says nothing about who
  sent it or in which chat. Pictures and videos lose their name, files keep it. A voice message goes as
  one, or as a sound where the chat takes none, so `voice` says nothing here.
- **Only the file goes on.** What was written with it goes if the caller puts it into `text`. A
  message that is only words goes with `send`.
- `no: not_here`: it can't go, and `why` says so: it was meant to be seen once, this chat takes nothing
  like it or nothing that large, or it isn't on this Mac (then it is only in the network's own app, and
  doesn't come by itself). `no: no_message`: it isn't there any more, or the caller may not see it.
  `no: no_file`: there is no file in it. `no: other` as with `path`.
- As with `path` the answer comes once the server has the new file, and what is handed in for that chat
  meanwhile waits behind it. `later`: the server isn't there, or doesn't have the file yet.
- **The same again** is right also when the message has gone meanwhile. What counts is which message it is of.
- An album is one `file` for each of its pictures.

**`get`** fetches what a message has and puts it into a folder of the caller, only for the user to
read. The door gives it a name; the same again gives the same path.

- **`longest`**, 1 to 4096: a picture of it no side of which has more pixels, as JPEG or PNG. Of a
  video it is its first picture, if Corvy has it. A picture is drawn anew for that in a process
  that can reach nothing, so this one is safe to show. Without `longest` it is the file **as a
  stranger sent it**: something to show or to keep, never to run.
- `mime` is what the message says of its file, except with `longest`.
- `no: no_file`: there is none, or no picture of it, or it isn't on this Mac. `later`: the server has
  no time right now, or isn't there. `other`: it has a trouble of its own.
- What was meant to be seen once is given out as well, as the window shows it: it isn't on this Mac
  any more when that is over. Passing it on is `not_here`.

## Where a chat stands, and what was read

`put` does with a chat what the user does in the list. `how` is one of these:

| `how` | |
|---|---|
| `pin`, `unpin` | On top of the list, or not any more. |
| `mute`, `unmute` | New messages come, but the chat stays out of the way. |
| `settle` | Done for now. The next message from someone else brings it back. |
| `snooze` | Away until `until`, in milliseconds, or until the next message. |
| `front` | Back among the active ones. |

- **`event_id`** is the newest message the caller showed, the last one in Corvy's order: of two
  with the same time the one that came later. If something newer has come from
  someone else by the time the door has it, the chat comes back at once and doesn't disappear
  with a message the user never saw. Without it, all that is here counts as seen. The `event_id`
  of a message that was `sent` just now is right, too: the index hears of it in a moment, and the
  answer waits for that. `later`: it hasn't for 5 seconds.
- `read` says that the user has read up to this message. **The other side can see that**, so it is
  only for what was on the user's screen. The server then counts everything in the chat as read,
  also what came later. So if something newer from someone else is here, the answer is
  `no: too_late`: show that first, and say `read` with it. What the server has and the index
  hasn't heard of yet counts as well: the answer waits for that, up to 5 seconds.
- `later` to `read`: the server isn't there, or the index is that far behind. The same again, or none if the user has read more
  by then.

## Settings

`settings` says everything that can be set in Corvy, in the order of the window:

```
{"name":"maps","on":true,"part":"Chats","title":"Show places on a map","about":"…","protects_you":true,"locked":false}
{"name":"agents.signal","on":true,"part":"Accounts","title":"Agents may read Signal","about":"…","network":"signal","protects_you":true,"locked":true}
```

- **`locked: true`**: only Corvy's window turns it on. Off goes here, too. That is what agents
  may read or write: through the door it gets less, never more, with a key either.
- **`protects_you: true`**: off protects the user. If a program turns it on, the window says so
  until the user has answered.
- **`waits`**, if it is there: why something that is on doesn't happen right now, in whole
  sentences.
- **`trouble`**: why some are missing, a sentence for each file that can't be read.
- `set` to what it is already changes nothing and is `ok`. What it changes counts at once, also
  in an open window. There it says "“Name” changed this", with *Undo*.
- Nothing is said by itself when a setting changes: ask when they are shown.

## Accounts

`accounts` says for each network whether new messages come. It says nothing about whose
account it is. A bridge that doesn't answer is waited for up to 8 seconds.

| `state` | |
|---|---|
| `connected` | |
| `logged_out` | It was, and the network has ended that. No new messages come until the user connects it again, in Corvy's window. |
| `none` | No account of this network is connected. |
| `silent` | Its bridge doesn't answer. It may be starting: ask again later. |

## No

Nothing was taken over. The same line again gets the same answer, except after `later`
and while the user hasn't decided about the key. A `no` to `hello` ends the door.

| `no` | |
|---|---|
| `key` | This key isn't valid, or not any more. It comes without `n`, as the answer to `hello` or in the middle of a conversation, and the door ends. |
| `denied` | The user said no to this program. |
| `asked` | The user hasn't answered yet: this program's question, or another one's, is still open. |
| `nobody` | The user said nothing for ten minutes. That isn't a no: the question stays open. |
| `later` | The door can't write anything down right now: disk full, which `why` says, or another version of Corvy starting. The same again, later. |
| `taken` | This number is another message already: other chat, text or answer, or from another program. |
| `no_chat`, `no_message` | It isn't there, or this caller may not see it. |
| `not_here` | This chat takes no messages, no reactions or not this one, or agents may not write in it. |
| `too_long` | |
| `too_late` | *Again* or *take back* for something that is on its way or done; `read` for a message that isn't the newest any more. |
| `locked` | This can only be changed in Corvy's window. |
| `no_setting` | There is none of this name. |
| `no_file` | There is no file in that message, or at that place. |
| `apart` | This text can't go along with this file. |
| `unknown`, `bad` | No such `do`; a line that can't be read. |
| `other` | |

- **Only `no: key` says something about the key.** After `later`, `other`, `bad` or
  `unknown` it is as good as before. `later` to `revoke`: it hasn't ended yet, try again.
- **After `later` the order holds.** Until that number is there, every new number in the
  same chat gets `later` too, also if it could be written down by then, and stands behind it. Taking it back
  ends that (`no_message`: it was never here). If that gets `later` itself, say it again. The door knows this for one conversation;
  in the next one the order in which things are handed in counts.

## Who is at the door

- **Without a key: an agent.** The rules for agents hold: only chats they may see,
  and what they write waits for the user. Until the user can say which agents may write
  where, `can` is empty and every `send` gets `not_here`.
- **With a key: the user**, writing with another program. What it hands in goes out
  without a question.
- **With a wrong or ended key: nobody** (`no: key`). It doesn't become an agent, or the
  user's own messages would go under other rules without a word.

A program makes its key itself: 32 random bytes, as 64 hexadecimal digits. It keeps them
in a file of its own (0600) and then asks once, on the same line, whether they are good:

```
→ {"hello":1,"ask":"Name","key":"…"}
← {"ask":"waits","in":"window"}                   the window shows the question; or "settings"
← {"hello":1,"as":"Name","agent":false,…}         or {"no":"denied","why":"…"}
→ {"hello":1,"key":"…"}                           from then on
```

- **The yes is for exactly this key**, and only a click in the window gives it. If the
  program ends before it hears the answer, or the yes comes days later, the next `hello`
  finds it. Until then that `hello` gets `asked`, or `denied` after a no, and not `key`:
  the program keeps its key, as the user can still say yes in the settings.
- Corvy keeps only a checksum, and never says a key. It is never in an argument, an
  environment variable or a log. One that isn't 64 hexadecimal digits is `bad`; whether
  it is random, the door can't see.
- **The name** has 1 to 40 characters in one line, and upper and lower case are the same.
  There has to be a letter or a digit in it, nothing that can't be seen, no double quotes, no
  more than two accents on a letter, and `Corvy` alone it can't be. Else it is `bad`.
- **One question** stands in the window at a time, and there is one for each name: it is about
  the key that asked last. If another key asks under a name that may write already, the
  question says that it takes its place: after a yes the old key has ended, and to the door the
  two are the same program. Of more than 20 that only asked the oldest is forgotten, and can
  ask again.
- **After a no** every `ask` under that name gets `denied` at once, and nobody is asked.
- **After `nobody`** the question stands in the settings. The next `ask` may bring it to
  the window again, by itself at most once a day; else `in` says `settings`, so that the
  program can say where to click.
- It ends in the window or with `revoke`, at once: open doors close. An ended key stays
  ended: asking with it is `no: key`, and a program doesn't ask anew by itself then.
- **What still waits when a key ends** goes nowhere: a message becomes `asks`, a reaction
  is `gone`. A new yes under the same name shows the new key what became of the earlier
  messages, and lets it take them back. It doesn't send them, and neither does `again`
  (`locked`): they may be from a phone that was lost. Only the user can, in the window.
- **If Corvy's file breaks** in which all this lies, the next one knows no keys and no numbers
  (only what an open window still knew). Every key is `no: key` then, as if it had ended: the
  program can't tell the two apart, and needn't. After the new yes it hands in once more, with
  the same numbers and in their order, everything it has heard no end of, neither `sent` nor
  `gone`. What was on `waits` either gets its state as the answer, `asks` if the window still
  knew it, or goes now. Nothing arrives twice by that: the server knows the numbers as well.
- The list of what others have sent says which program it was.

**What this doesn't stop.** An agent with a shell is the same user to macOS. It can read
the key where the other program keeps it, the server's token in `~/.config`, or write
into the queue. The key separates who may do what and prevents mistakes; it is no lock.
So the window asks about a program of this name, and doesn't say that only this one can. Why Corvy
doesn't look at the calling program's signature instead, and what a lock would need:
[research](research/2026-12-31-agents-write.md).
