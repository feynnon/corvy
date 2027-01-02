# Every order of sending

Date: 2026-12-31. Task: the queue for what you send (`outbox.rs`, `drafts.rs`) promises that nothing is lost and nothing
goes twice. Its tests go through the orders somebody thought of. Go through all of them for a few messages, over the code
itself and not a model of it, and repair what turns up.

**Result:** in no order did the queue lose a message, and after a crash, a restart or a lost answer none went out under a
second number. Eleven mistakes were found where two things meet in the same moment. Mostly Corvy then said something wrong
about a message ("Not sent", "back in the field"), and whoever believes that sends it again. All are repaired, each with a
test of its own. Seven turned up in the orders or in what they need to know; three (8 to 10) a second pair of eyes found
in the first repairs, one of them in the window, where these tests don't look; the last (11) came from longer runs with
other numbers. The merge gate now goes through 105,000 orders of 25 small plans (78,000 different states) and 1,500 long
ones at random, in 8 to 10 seconds beside the other tests. Of 27 mistakes built in on purpose it finds 25; the last two
change nothing that matters. These numbers are from when one program sent; [now two can](#two-programs-that-send), and [others hand in](#the-door).

## What must hold

Checked after every single step:

1. The server has each message at most once. *But:* what was taken back while its answer was missing, and was sent anew, may
   be there twice. Corvy says so when it is taken back. A recording has one number for good, so even then it is there once.
2. What was handed over is at the server, waits, stands there as not sent, or was taken back. *But:* if nothing can be written
   down, it is gone when Corvy ends. Corvy says so before.
3. What was taken back doesn't go out. If it may have gone already, or may go at the next start, Corvy says so. What is out
   in this moment can't be taken back.
4. In one chat the server gets them in the order they were written. What is tried again counts as written now. Two who write
   at the same time have no order between them.
5. When all trouble is over, nothing waits for ever, nobody goes round in circles, and the window shows what is in the queue
   and in the index.
6. "Not sent" is true, and what is called that doesn't go by itself.
7. While nobody answers, it is tried for a minute with pauses, then given up. If the user writes, tries again or takes back
   something in that chat, a pause ends at once.
8. What the Mac slept through, or Corvy was closed for, doesn't go by itself any more: ten minutes, all in all.

## How

- `turns.rs` has threads, locks, clocks and files that go only as far as a test lets them. In tests `outbox.rs` and
  `drafts.rs` get these in place of those of std; the app is built as before. Threads are coroutines on one real thread
  ([corosensei](https://docs.rs/corosensei)), so nothing depends on chance or on how busy the Mac is. With real threads that
  hand over to each other a run took 1.3 to 5 ms, now 0.16.
- `outbox/every_order.rs` has the steps: a thread goes on to its next lock; the server takes a message, says no, breaks off
  before or after it has taken it, or isn't there; making a file ready fails; ↩, also a second time by mistake; files come
  after ↩; taking back, sending that anew, Try again; the index is read; a minute without an answer; the Mac sleeps; the
  disk is full, and isn't any more; the file can't be read, and can again; Corvy quits; Corvy crashes and starts at once or
  much later.
- A plan like `hi ho trouble back` says what is written and what may happen how often. Then every order is gone through, each
  from the beginning. A state that was there before isn't followed again. Where all are too many, they are drawn at random
  from fixed numbers, so that each run is the same.
- What breaks is made as short as it gets, and printed as a story and as a list of steps for a test.

To look for more:

```sh
PLANS="hi ho crash, voice back anew" cargo test -p inbox looks_around -- --nocapture   # every order; MOST=100000 stops there
RUNS=20000 FIRST=250 cargo test -p inbox looks_around -- --nocapture                    # at random, with other numbers
```

All of it moved from the app to the crate `inbox` later that day, with these tests as they were. Then `outbox.sqlite` took
the place of `drafts.json` (`shelf.rs`). The made-up disk is one step since, there as a whole or not at all, which SQLite
sees to; `drafts.rs` only takes the old file over. That is 54,000 states instead of 67,000: the start after a crash doesn't
wait for a lock of its own any more, and all else is as before. A second one who hands over messages is there already (`Other`, the words
`too` and `also` in a plan), and calls `post` at the same time as the window.

## What was found

| | What happened | Shortest |
|---|---|---|
| 1 | A file with words it can't take along, a song for instance, was taken back in the moment its words were parted from it: they went all the same, and once more with the next ↩ | 7 steps |
| 2 | A recording was taken back while the answer was missing, sent anew and refused: "Not sent", and the server had it | 17 |
| 3 | Corvy crashed between "it is sent" and letting go of the recording: it was in the field again as if it had never gone | 7 |
| 4 | ↩ in the moment Corvy gave up on the one before: the new one was given up too, without a try | 10 |
| 5 | The disk was full while something was taken back: it stayed written down, would have gone at the next start, and nobody said so | 6 |
| 6 | Corvy made a mistake with one message while another still waited for its files: "Not sent" of that one too, and then its files came and it went | 7 |
| 7 | Try again could overtake a ↩ that was pressed before it. This was in the window, and was found by asking what the steps there may be | – |
| 8 | The window looked at the words only after it had asked for them back. If they were parted from their file meanwhile (1), they were gone, or with several files went all the same | – |
| 9 | The file couldn't be read while something was taken back: it may still be in there, and nobody said so (5 only thought of a full disk) | 6 |
| 10 | The same as 2 with a full disk: that the recording may have gone couldn't be written down, and was forgotten | 19 |
| 11 | With a full disk something was sent or taken back. When there was room again, only the chat was written down where something happened next: after quitting and starting, the other one called it not sent, or sent what was taken back | 11 |

8 was found by reading, and has its tests in `outbox.mjs`. 2, 3 and 10 are only about recordings that are sent as voice
messages, which is off at first. Sent again they would have had the same number, so the server would have taken them once.

## Two programs that send

Later that day a second program learned to send: `inbox index`, while no window is open (`sender.rs`,
[who sends](../architecture.md)). With the word `service` in a plan both are there, each with its own memory, and a third
one through which others hand over, take back and try again. What they share is only `outbox.sqlite` and two locks. New
steps: the window is closed and opened again, either of them is killed anywhere, the same number comes twice through the
door, and `inbox index` finds in the index what has arrived. New words: `service`, `away` (no window at first), `close`,
`dies`, `doubt`, `undo`, `retry`, `finds`.

What must hold is the same, and also:

9. Never do two programs send at the same time.
10. Once nobody has anything to do, each knows what lies there, and nothing waits because each takes the other for the one
    who sends.
11. What only the window knows, as it couldn't be written down, nobody else sends or changes.

Found on the way, all before anything of it was in use:

- The second program judged files of an open window, and called them lost. Now it asks whether a window is open, in one
  step with what lies there. For the same reason a window takes its lock in such a step: a program that only looked
  whether it is free would otherwise keep it from the window in just that moment.
- What another program handed over was known, and nobody began to send it, until something else happened in that chat.
- Another program had taken a message back, or tried it again, while this one couldn't write down its own version: the old
  one went. Now only the window may know something that isn't written down, and never of a message that came from elsewhere.
- With a full disk a window that opened wasn't heard. Both now look every few seconds, whether they heard something or not.
- Try again through the door took a message that had just lost its file, and it was gone without a word. It only takes what
  the window has shown as not sent.
- A file whose message another program found to have arrived stayed in memory until Corvy ended.

In all orders: a message and a crash, or a window that closes, 15,000 to 21,000 states each. With `finds` too, these have
97,000 and 224,000, which held once and are too many for each check. The check now goes through 150,000 states in 237,000 runs, and
3,000 long ways at random, in 30 seconds. Before a change to `sender.rs` goes on, let these run at random, 20,000 times each:

```sh
RUNS=20000 PLANS="service hi voice too song yo close close dies trouble trouble trouble back anew again patience finds finds finds, service away hi too voice crash close dies trouble trouble doubt back anew again undo retry full finds finds, service hi yo too voice full full close crash back undo trouble finds quit" cargo test -p inbox looks_around -- --nocapture
```

The locks of macOS, a real file and real programs that are killed are in `crates/inbox/tests/sending.rs`, once with a
made-up server and once with Tuwunel.

## The door

Then other programs of the user could hand in messages ([the door](../door.md)). In a plan with `service` the third
program is now such a door: it has a key, and hears what became of each message by its number and `v`. New words: `thumb`
(a reaction), `ends` (the key ends) and `login` (Corvy is set up anew, so the server takes a number for a new one). What
must hold as well:

12. What a program has handed in and got an answer for is never lost, also if every program is killed in that moment.
13. Without a valid key nothing changes. Once it has ended, nothing of that program goes out that wasn't out already.
14. What a program hears is neither better nor worse than it is: "sent" only if the server has it, and "not sent" of one
    that may be there only with "it may have arrived".
15. The door never sends, changes or takes back what the user wrote, or another program.
16. After a new login nothing that may have arrived goes by itself.
17. What may be tried again can be, what stands there can be taken back. Only what is out in this moment can't.

What turned up in the code, before it was in use:

- Between "it is written down that this goes out" and sending it, the program that sends could stop to write down
  something of another chat. In that gap somebody took the message back by what was written, and it went. Now nothing comes
  between the two; what is behind in other chats is written down before or after.
- That repair left a chat unsaved for good if the message then didn't go. It catches up in that case, too.
- A message another program had tried again was only seen by the sender that was pausing if nothing else changed in the
  same step. Else the user waited for the whole pause. What others did now counts as if the user had done it here.
- *Try again* through the door also sent what the user had written in that chat and Corvy had given up. Whether that
  still goes only the user can say, so a program now tries again only its own.
- Two programs that make `outbox.sqlite` in the same moment: SQLite says "busy" to one of them without waiting. It
  waits now.

The check now goes through 236,000 states in 383,000 runs, in a minute. Ten long plans held at random, 20,000 times each,
among them:

```sh
RUNS=20000 PLANS="service hi too thumb yo close dies ends full shut trouble trouble undo retry doubt again again, service thumb hi login login too yo again again undo retry crash patience, service hi too thumb yo sleep trouble retry undo again full crash patience" cargo test -p inbox looks_around -- --nocapture
```

The lines themselves, the question, a door that is killed, a full disk and a refusal that comes minutes later are in
`crates/inbox/tests/door.rs`, with the real programs and a made-up server.

## What a second look found

On the evening of 2026-12-31 another agent went over all of it, with real files, programs that were killed and the window,
before anything was in use. Some of what it found no order of steps could have shown, as this check took it for right or
doesn't have it:

- **A broken file.** Several programs that noticed it at the same time put it aside one after the other, and with it the new
  one that took its place. With 4 programs in 250 runs a message that was said to be written down was gone in 14, and a good
  file put aside in 37. Since then nothing is renamed ([how](../architecture.md)): none in 250. If the program that
  always runs had found it first, the window never said so.
- **A voice message that wasn't ready** was given up as soon as the window closed, also for an update of a few seconds. This
  check had an exception for just that. It is gone: whatever is given up in its first ten minutes counts as a mistake.
- **Taking back what a network had refused** happens at once in the window, and the server hears it later. If it said
  "too many requests" then, it was never asked again.
- **A time that can't be**, in one message through the door, kept the window from drawing that chat and from sending there.
- **Clicks.** The question of another program moved under the second click of a double one, and buttons in the settings
  under the first. What was moved a moment ago can't be clicked now.
- **If the program that sends hangs**, the window waited and said nothing.

Each has a test that failed before.

Left for later:

- If a program hangs in the middle of a step, it holds the whole file, and each request waits for it, a window that opens
  about 20 seconds. Nothing is lost by it.
- That a voice message may have arrived is forgotten if it was taken back on a full disk and Corvy is then closed, or if the
  file breaks in the moment it goes and Corvy ends before the next one knows of it. Sent again it has the same number.
- A file that the server has and no message uses stays in its folder, and nobody sees it there: one that was taken back in the
  moment it was there, or whose door was killed then. One of 100 MB lets the folder grow from 1 to 101 MB, and starting the
  server again changes nothing.

## When the file breaks

Date: 2027-01-01. A third look at the same code asked what becomes of everything else when `outbox.sqlite` breaks while a
window is open: only the chat in which something happened next was written into the file that takes its place. So that is a
step now, too. New word: `spoils`. Everything in the file is gone at once, also in the middle of somebody's step, and the
first who reads hears that it is broken. What must hold as well:

18. What the user wrote and the window knows is in the next file as soon as the window hears of it, in all chats.
19. What is known to have gone, or was taken back, goes into the next file with its number: nothing goes twice.
20. What another program may have been sending in that moment, or its own program may have tried again, is never called not
    sent without "it may have arrived". What others had handed in goes only if the user says so, or if they hand it in again.

What turned up in the repair, before it was in use: the program that always runs also said of what waited there that it was
taken back. What had been tried again while the window opened was called not sent, and it was. Most alarms were mistakes of
this check: above all it let a step that had begun in the broken file write into the next one, which SQLite can't do.

Seven plans with it go through all orders with each check, 18 did once (72,000 states), and 15 long ones held 20,000 times each.

### What no order could show

Date: 2027-01-01. The made-up world has no SQLite, and there was a mistake in how the two meet. A test with the real programs
waited in vain, 1 time in 160: the program that always runs had the queue open, and saw nothing of what others handed in. It
would have sent nothing until its next start, and said nothing.

Corvy opened `outbox.sqlite` by hand before SQLite did, so that only the user can read it, and closed it again. When a program
closes a file, macOS lets go of everything the program has locked in it, SQLite's locks too
([how to corrupt](https://sqlite.org/howtocorrupt.html), 2.2). If another thread of it had just closed the queue as the last one
and was cleaning up, a program that started in that moment got a log that was deleted right after.

Three threads that open and close it, and a door that hands in a message meanwhile: 65 of 1600 times nobody could read the
message, and 0 of 1600 since a file that is there isn't opened by hand any more. A test asks macOS who has the file locked.

### And at the door

On 2027-01-01 another one read what came since and tried it with the real programs: files, settings, pictures. No message
went twice or was lost, and no program could do more than [the door](../door.md) says. But it didn't do all that it says:

- What stands behind a file got its age only once that was ready. A Mac that slept for hours in the middle of a video would
  have sent all of it, instead of asking.
- A full disk, or a server with a trouble of its own, was called the chat's fault. So nobody tried the file again, and the
  next text overtook it.
- A program that was killed had asked for three things, and one of them was done.
- A long video in one chat held up the photos in all others.
- A chat couldn't be settled with the message that had just been sent: the index didn't know it yet.

Each has a test that failed before. The one for the sleeping Mac checks how the age is counted, not a Mac that sleeps.

A second look on the same day, with 441 messages and 162 programs that were killed in the middle of something, found no
message twice and none lost. It found these, each with a test that failed before:

- A program took a message back, heard that there is none, and its older door handed it in right after. What is taken back
  is remembered now, also before it is there. `early` in the plans: that it is taken back before it comes.
- Taking back a file that was on its way waited for all of the upload, up to 18 s, and 17 of 940 went all the same. It
  doesn't wait any more, and the upload stops.
- A disk that was full while a video was made smaller, and a sandbox that didn't start, were called the file's fault: the
  text after it went without it.
- Of two messages of the same second, which is as fine as WhatsApp tells it, the second counted as seen with the first.
- A chat was marked as read up to what the index knew, and the server counts all it has.
- A program that was killed left its copies of files in the folder for temporary ones.
- A double click on *Undo* or *Keep it* answered the next question as well, or opened the chat that then stood there.

Reading 80 messages takes 0.06 ms in an index of 300,000, 60,000 of them lines of a bridge, and a search that finds
everything 160 ms (0.04 and 80 before): what a bridge says about a deleted message is left out while reading.

### When Corvy ends a bridge

Date: 2027-01-02. What a bridge has taken and not sent is lost when it ends
([why](2027-01-01-sent-delivered-read.md#what-is-on-its-way-when-a-bridge-ends)), so the queue and whoever ends one have to agree
(`handed.rs`). New word: `swaps`, a program that ends the bridge of one chat while everything else goes on. What must hold
as well:

21. While somebody has a bridge for itself alone, nothing new goes to it.
22. Whoever has it knows of everything it was given, also if the answer was lost or the program that gave it was killed.

Eight plans with it go through all orders with each check (23,500 states), two long ones held 5,000 times each. That the other
chats go on meanwhile has a test with the real programs (`tests/sending.rs`): before, the window waited with everything
because the program that always runs stood at that bridge.

19 mistakes were built in, one at a time. 17 were found at once, two are by now: the bridge ended while somebody was still
handing something over and couldn't note it, and the list was never emptied.

## Does it find mistakes?

Built in one at a time, tests run, taken out again:

| Built in | Found | Shortest |
|---|---|---|
| a new number after a restart | yes | 10 steps |
| sends first and writes it down after that | yes | 7 |
| doesn't write down that it is out | yes | 6 |
| taking back doesn't look at `unsure` | yes | 9 |
| taking back doesn't look whether it is out | yes ¹ | 6 |
| a sender doesn't look whether it is still wanted | yes | 8 |
| goes by the number, not by which ↩ it was | yes ¹ | 9 |
| Try again leaves it at its old place | yes | 13 |
| the same `post` counts twice | yes, at random | 16 |
| what waits for its files holds up nobody | yes | 7 |
| a no stops all that wait | yes | 10 |
| taking back doesn't start those behind it | yes | 6 |
| a sender ends without saying so | yes | 7 |
| the user doesn't end a pause | yes ¹ | 9 |
| taking back doesn't end a pause | yes ¹ | 12 |
| nobody asks how long the Mac slept | yes | 14 |
| the Mac sleeps while a file is made ready, and it goes all the same | yes ¹ | 5 |
| nobody asks how long Corvy was closed | no ³ | – |
| the index takes what is out just now | no ² | – |
| files that a restart took are left out silently | yes | 2 |
| what couldn't be written before is forgotten | yes ¹ | 13 |
| the draft stays beside what was sent | yes | 4 |
| writes into the file itself, not beside it | yes | – |
| a lost answer counts as a no | yes | 8 |
| tries again without a pause | yes ¹ | 10 |
| gives up at the first silence | yes | 8 |
| never gives up | yes ¹ | 8 |

¹ Not at first. The tests looked at too little, and look at that too now.
² That line of the code only saves work: without it the message is taken off the queue a moment earlier, and all is well.
³ The next line that asks, before it goes, catches it: it isn't sent, only the reason says that the Mac slept.

Each of the eleven repairs was taken out again as well: its own test fails.

### Once more, with two programs and the door

Date: 2027-01-01. The same for everything that came since: 72 mistakes were built in, one at a time (40 into `outbox.rs`,
8 into `sender.rs`, 13 into `door.rs`, 8 into `shelf.rs`, 3 into `programs.rs`), and each time all tests of these files ran, with
those that use real programs (`tests/door.rs`, `tests/sending.rs`). 56 were found at once; with two of them a test never
ends, which counts. 16 weren't:

| Built in | Now |
|---|---|
| `outbox.rs`: a recording that went goes again if Corvy ended before it was let go | found |
| something is taken back that can't be written down, while another program sends | found |
| what another program hands in doesn't end a pause | found |
| what another program has changed isn't looked at again | found |
| nobody tries again to write something down in a chat where nothing else happens | found |
| what the program without a window couldn't write down counts all the same | found |
| the program that keeps the index goes by what it knew of the queue before | found |
| `sender.rs`: the window has no lock when it starts | found |
| the window takes it outside the step in which the others ask for it | found |
| `door.rs`: each state is said again | found |
| `shelf.rs`: what the network refused is called sent again | found |
| what goes into a file that broke in this moment counts | found |
| `door.rs`: how old a message is counts from what the program says | that line made no difference, and is gone |
| `sender.rs`: the program that always runs doesn't ask whether a window is open | two locks say so, one is enough |
| `outbox.rs`: the index takes what is out just now | it only saves work, see ² above |
| `door.rs`: Try again sends what asks | that is refused before |

Ten more went into the repairs of that day (`spoils`, and who waits behind a voice message). Two weren't found at first: a
chat in which everything had gone already didn't get into the next file, and who waited behind a voice message that is ready
by now still heard that it isn't. Both have a test.

Three tests failed now and then without any mistake, when several ran at once (3 of 15 runs): they looked while something was
out for a moment. They don't any more (360 runs), and the mistakes that only they had found were built in once more. One had
been found by luck: the window's copy of a file stays when others find that it went. It has a test now.

## What is sent anew

Date: 2027-01-02. What its network refused can be sent once more, as a new message, and then the old one has to leave
([why](2027-01-01-sent-delivered-read.md)). The window did both one after the other, and a second reader found that a file
was gone for good if Corvy ended between the two. So the queue knows now which one a message is for, and that is in the
plans: `resent` (words) and `reshown` (a file that comes later). What must hold as well:

23. The old one leaves only if the server has the new one, and then it does, whoever ends meanwhile.
24. A new one that has lost its file doesn't stay beside the old one: that one is there again, with its file.

Built in to see whether it is found: the old one never leaves; it leaves once the new one is written down; the new one stays
without its file. All three were.

## What it doesn't see

- **The real disk.** A file is written whole, by half, or not at all. That what was written is there after a power cut, and
  in which order, is up to macOS and `F_BARRIERFSYNC`. A file that another program changes isn't there either.
- **The real server.** The made-up one takes each number once, as Tuwunel does by its code
  ([instant send](2026-12-30-instant-send.md)) and in a test with it (`crates/inbox/tests/sending.rs`). What the bridges
  and the networks make of a message comes after that.
- **The Mac's sleep.** It is two clocks, one that stands still and one that goes on. What macOS does to a connection or a
  thread meanwhile isn't there.
- **The window.** Its commands come one after the other, as `outbox.js` hands them over; what it does between a question and
  the answer (8) and what it draws is for `ui-smoke.mjs`. Making files ready (`attach.rs`) and recordings (`voice.rs`) are
  made up. What was taken back is a draft 0.2 seconds later (`reply.js`); a crash in between isn't here.
- **Between two locks** a thread goes on in one piece. That is right as long as threads share something only under a lock;
  the one flag without a lock (`warned`) is only used within one.
- More messages than the plans have: one or two in every order, up to seven at random.

## Why no library

Looked at in their code on 2026-12-31: none has a clock that a test sets, or a crash that leaves the files.

- [shuttle](https://github.com/awslabs/shuttle) 0.9.12: real code and random orders, but its `wait_timeout` never times out
  ("we don't currently implement timeouts", `tests/basic/condvar.rs`). The queue waits with one.
- [loom](https://docs.rs/loom) 0.7.3: every order of real code, made for few steps with atomics; "TODO: implement timing out"
  in `src/sync/condvar.rs`.
- [stateright](https://docs.rs/stateright) 0.31: every order of a model. The task was the code itself.
- [proptest-state-machine](https://proptest-rs.github.io/proptest/proptest/state-machine.html) 0.9: random steps one after
  the other, and nothing in between.

The idea of a made-up world with its own time and its own trouble comes from
[deterministic simulation testing](https://s2.dev/blog/dst).
