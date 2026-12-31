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
change nothing that matters.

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

## What it doesn't see

- **The real disk.** A file is written whole, by half, or not at all. That what was written is there after a power cut, and
  in which order, is up to macOS and `F_BARRIERFSYNC`. A file that another program changes isn't there either.
- **The real server.** The made-up one takes each number once, as Tuwunel does by its code
  ([instant send](2026-12-30-instant-send.md)). What the bridges and the networks make of a message comes after that.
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
