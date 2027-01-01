# From ↩ to the picture on the screen, and how it stays short

Date: 2026-12-30. Task: after ↩ it sometimes took a while until a message stood in the chat. Where does the time go, how
short can it be, and how does it never get longer again? And if the window no longer waits for the server, does a message
still go exactly once? Measured on an M1 Pro with macOS 26.7 in the built app, with a server and an index of their own:
300 made-up chats, 3,000 messages in the open one. Read: Tuwunel in the version of `versions.env`.

**Result:** all of the time was waiting. The window sent the message, waited for the server, and then for its own look at
the index once a second. Now it draws the message first and does everything else behind it. The merge gate fails if that
ever takes longer than two pictures on the screen (33 ms).

**From the key to the picture** (median, in brackets the longest)

| | Before | Now |
|---|---|---|
| ↩ in a chat with 80 messages loaded | 1,125 ms (1,304) | 18 ms (23) |
| ↩ with 3,000 messages loaded | 1,726 ms (2,410) | 37 ms (76) |
| ↩ while the index changes ten times a second | 2,131 ms (3,711) | 18 ms (20) |
| what someone else wrote, from their server to the window | 575 and 1,193 ms (2,809) | 67 and 68 ms (94) |

12 presses each, 8 in the long chat, twice 15 messages from others. In the self-test of the built app, with a copy of
real chats and without sending anything: three times 16 of 16 in the next picture, half within 9 to 26 ms, while other
builds kept all ten cores busy.

## Where the time went

| Step | Time |
|---|---|
| the field is empty | 20 ms |
| from the server to the index | 44 ms (124 at most) |
| the window looks at the index | once a second, and after each look it waited 2 seconds if there was more: up to 2,000 ms |
| it reads and draws the chat and the list again | 300 ms and 65 ms |

- The window drew every message and every row anew each time. Now what hasn't changed stays as it is (`Drawn` in
  `app.js`): 8 ms and 10 ms.
- Formatting a time cost a millisecond for each message, because WebKit works out the way of the country each time. It is
  kept for a minute.
- With 3,000 messages loaded a new one costs 40 to 70 ms, nearly all of it WebKit's layout. Back at the end of the chat the
  window lets go of what was loaded far above, after three seconds without a touch.

## What others write

macOS says when a file is written to (`kqueue`, `NOTE_WRITE`), so the window hears of the index's log of changes in that
moment (`watch.rs`). Whether something was really stored is asked with `PRAGMA data_version` (1); another program sees it
up to a few milliseconds after the log was written, so it asks again after 1, 3, 10, 30 and 100 ms. Every five seconds it
looks by itself, in case macOS says nothing.

While history loads, the index changes all the time. After each time the window rests nine times as long as it took, 100
ms at least, and longer if it goes on, until it draws about twice a second. While nobody can see the window, it rests ten
seconds.

**Processor time** of the app and its web page, in percent of one core

| | Before | Now |
|---|---|---|
| nothing happens | 1.1 to 1.3 | 1.1 |
| ten messages a second in other chats | 9 | 16 to 19 |

The second row is what loading history looks like, for some minutes after a login. It costs more than before, because the
window draws about twice a second there instead of less than once. Without the longer rests it was 30 percent.

## The limits, and why these

A picture is drawn every 16.7 ms. A key comes somewhere between two of them, so what it does shows after one, or after two
if the first is just missed. People begin to notice a delay at 0.1 seconds (2).

| `app/tests/instant.mjs` | Half of the presses | Nine in ten |
|---|---|---|
| ↩ and reactions, also while the server is silent for ten seconds and while the index changes | 33 ms | 100 ms |
| the card of a voice message and a word taken back on it, while the index says nothing | 33 ms | 100 ms |
| ↩ with 3,000 messages loaded (100 and 150 ms until 2027-01-02) | 80 ms | 120 ms |
| what someone else wrote | 100 ms | 150 ms |
| the same while the index changes thirty times a second | 600 ms | 900 ms |

- Every single press has to show in the very next picture. That doesn't depend on how fast the Mac is, and it catches
  whatever waits for an answer.
- The times are taken from the key itself. If they are too long, it measures once more, and only what is too slow twice
  counts: another build may keep the Mac busy. With all ten cores busy it still passed. Since 2027-01-02 it can also
  say that the Mac is [too busy to tell](2027-01-01-send-motion.md#with-3000-messages-loaded).
- The test slows the window down itself, with 50 ms of work and with waiting for one answer, and fails if it doesn't
  notice either.
- The same code (`press.js`) runs in the self-test of the built app (`app/tests/window.sh`), where nothing goes out.
  While the screen is locked macOS draws no window at all; then it measures until everything has its place, and that has
  to fit into one picture.

## Exactly once

The queue in Rust may try again as often as it likes if the server knows a message by its number. Matrix has that: the
number the client gives a request (3).

- Tuwunel keeps the answer to each number for the user and the device: "Responses remain stored across process restarts
  and have no service-level expiry" (4). Tried on a private server with v2.1.1: the same number gave the same message at
  once, with other words, after a restart, 3.6 hours later, and five times after `kill -9` right behind the answer.
- An answer of 500 and up doesn't say that nothing was stored. The number is stored with the message in one write, "so a
  retry finds the event whenever it exists, including when this returns an error from work done after storage" (5). So such
  an answer counts as "may have been sent", and trying again is safe.
- Sent for real to the owner's own Signal chat: two messages, and the answer to one of them thrown away, so that it went
  again. Two arrived.
- 600 random runs of the queue, with crashes at any point, and 90 with a real server that was stopped meanwhile: nothing
  went twice, and nothing was lost without a word.

**Older than ten minutes.** What the Mac slept through, or what lay there while Corvy was closed, doesn't go by itself:
"On my way" at eight in the morning is worse than a message that waits for Try again. The time the Mac was awake and Corvy
ran doesn't count, because then the message was only waiting for its turn behind a long video, and you see that. macOS
has a clock that stands still during sleep, so the two can be told apart.

**On the disk before it counts.** `drafts.json` is written before each try. For one write: without waiting for the disk
0.1 ms, `F_BARRIERFSYNC` 0.7 ms, `sync_all` (`F_FULLFSYNC`) 5.1 ms. The barrier is enough: it promises that the content is
on the disk before the new name is, so after a power cut there is the old file or the new one, never half of one (6). What
the full one adds is that the newest write itself survives a power cut. For the message it wouldn't be worth it: it is
at the server some milliseconds later.

## Left for later

- **Two copies of the app on the same data.** Both would send what is in `drafts.json`. The server still has each message
  once, but one copy may write over what the other wrote down. A lock file isn't enough by itself: when Corvy updates
  itself, the old one still runs while the new one starts, so the new one has to wait for the lock, for how long, and what
  the window shows meanwhile. That is about 30 lines and a decision of its own.
- **A file that is slow to copy**, from a network drive, holds up files in other chats: one thread makes them ready.
- **If the index is deleted together with its `-wal` and `-shm`** while the window is open, the window keeps the old file
  open and hears of nothing more until it is started again (`watch.rs`). Nothing in Corvy does that while the window goes on.
- `make_ready` keeps the list of files locked while it opens the index, up to ten seconds if that is busy.

## Sources

1. [SQLite, `PRAGMA data_version`](https://sqlite.org/pragma.html#pragma_data_version)
2. [Nielsen Norman Group, Response Times: The 3 Important Limits](https://www.nngroup.com/articles/response-times-3-important-limits/):
   "0.1 second is about the limit for having the user feel that the system is reacting instantaneously"
3. [Matrix, client-server API, transaction identifiers](https://spec.matrix.org/v1.16/client-server-api/#transaction-identifiers)
4. [Tuwunel, `src/service/transaction_ids/mod.rs`](https://github.com/matrix-construct/tuwunel/blob/v2.1.1/src/service/transaction_ids/mod.rs)
5. [Tuwunel, `src/service/rooms/timeline/build.rs`](https://github.com/matrix-construct/tuwunel/blob/v2.1.1/src/service/rooms/timeline/build.rs)
6. `man 2 fcntl` on macOS, `F_BARRIERFSYNC` and `F_FULLFSYNC`
