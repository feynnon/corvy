# Every order of the takeover

Date: 2026-12-31. Task: when the app takes over an installation from source, or goes back (`setup.rs`,
`setup/takeover.rs`), it promises that no login and no message is lost, whatever comes in between. `tests/takeover-trouble.sh`
goes through 36 cases that somebody thought of, with real programs, in hours. Go through all orders of a few starts, over the
code itself and not a model of it, with a crash or a power cut after each step, and repair what turns up. The other half of
the task was [sending](2026-12-31-every-order.md).

**Result:** nineteen mistakes, two of which could have cost all chats. Each is repaired, with the shortest order that shows it
as a test. But for no. 8 and 9 they take a disk that is full, a power cut, a broken version of the app or several of these, so on a
Mac where all is well the takeover did already what it should. The merge gate goes through nine plans in nine seconds: 2,107
starts, cut off at 532 places, and 100 cases at random.

## What must hold

Looked at in every step:

1. The data of a service is only copied, moved or deleted while launchd doesn't have it.
2. A bridge never runs with an older state of its login than it last had. A server never runs with fewer messages than have
   come, nor without knowing its bridges.
3. The last copy with the newest messages is never deleted, written over or given to a server that spoils it, nor the last
   one that a server opens.
4. Nothing moves unless all services ran before. Nobody is interrupted who connects an account, unless Corvy is deleted or
   somebody types `inbox setup` for the programs from source.

And before the next start, and after the window was opened:

5. What `stage.json` says is so: "moved" and "back" only if all services run from there, `answered` only if the server of this
   very app has.
6. All services run from one side. Or the window names the one that doesn't, and then there is no side from which all would
   run. *But:* once an old program has failed, it stays with the app, and after `--undo` with the programs from before. And if
   the server from before runs, it doesn't leave that for one that hasn't run yet, before there is another version of the app.
7. After `--undo` nothing goes to the app by itself. Once Corvy is deleted, nothing runs.
8. When the window is opened again and again, it comes to rest after eight times at most.

## How

- `setup/this_mac.rs` is all that setting up wants from the Mac: files that change, programs, answers, time. In the app that
  is the standard library. In tests `every_move/mac.rs` takes its place. Its files are real ones, in a folder of its own,
  because the code asks for them in many places; launchd, the services, their answers and the clock are made up. Two minutes
  of waiting take no time, and nothing depends on how busy the Mac is.
- After each step it keeps what there is. One start gives all the places where it could be cut off: around 90, each with
  the power staying on or going. A state that was there before isn't followed again; how late it is, how many messages there
  are and which number a process has make no difference.
- `every_move.rs` has what may be done: open the window, `inbox setup`, `--undo`, another version of the app, connecting one
  more network, more than two weeks, deleting Corvy, the app into the Trash. And what may get in the way, after any step: a
  full disk, for good or for one file; a file that can't be moved; macOS doesn't start services, or none of the app's; no
  program can be started, for good or once; a service ends; somebody connects an account; a second Corvy does something at
  the same time.
- The programs of each version are fine, or end always, or once, or never answer, or late; a server writes its data in a new
  way that older ones don't open, or makes it useless.
- Cases at random have up to six starts of these, from fixed numbers. One that goes wrong is made as short as it gets, and
  printed with every step.

To look for more:

```sh
PLANS="open undo cuts=1; open B cuts=0 A.server=breaks full" cargo test -p inbox moves_around -- --nocapture
PLANS="random 5000 2000" cargo test -p inbox moves_around -- --nocapture     # from this number on, so many
```

`cuts` and `trouble` say how often a start may be cut off, or something gets in its way; `after=60` leaves the first 60 steps
alone, `most` stops after so many states, and what stands before `then` is done first, with nothing in its way.

## What was found

| | What happened | It takes |
|---|---|---|
| 1 | `launchctl` couldn't be started for a moment. That counted as "the service is gone", and the server's data was copied while it still wrote to it; when Corvy was deleted, it was moved away | too many programs at once |
| 2 | **All chats were gone.** The app's server had spoiled the store, and "going back" couldn't be written down. The start was cut off before the server from before had got the copy. The next one took that copy for one of a server that had been running since, and wrote over it with the spoiled store | a server that spoils the store, a write that fails, and a cut |
| 3 | The power went right after the second copy was made. The server from before ran again and took messages. The next app gave its server the data and kept the old copy: if that one spoils the store as well, those messages are gone | two broken versions, and a power cut within the same second |
| 4 | The power went while the server from before got the copy: the store was in place, its list of bridges not yet. It ran without them, and nothing came in until it was started once more | a server that spoils the store, and a power cut between two renames |
| 5 | The disk was full when everything had gone back, so `stage.json` still said "going back". The next try deleted what the way back needs, failed as well, and the start after that stopped everything | a full disk, twice |
| 6 | Another version of the app took the place of the one that was taking over, and that failed: what the server of the first had answered counted for the second | an update within the same minute |
| 7 | The app went to the Trash while it took over. The programs from before went on, as they should, but `stage.json` said that all had moved | |
| 8 | Slack, connected after the takeover, rests after `--undo`, because there is no program from before for it. When the app took over again, it stayed at rest, and nobody said so | nothing else; or a full disk, at the end of `--undo` |
| 9 | The app went to the Trash, so everything stopped. When it was there again and `inbox setup` ran before the window was opened, no network started, and nobody said so | nothing else |
| 10 | Another version took the place of the app that was taking over. What had moved before ran on from the old one, and all was noted as well. That WhatsApp didn't run with the new version showed after the next restart of the Mac, and nobody said so | an update within the same minute, to a broken version |
| 11 | The app went to the Trash right before `bin/inbox` became a link to the one in it: the link led to itself, and who called `inbox` there found nothing | |
| 12 | The app went to the Trash and another version came. The window started everything with that one and didn't look: that Signal doesn't run with it was said only the next time | a broken version |
| 13 | **The last copy that a server opens was deleted.** After 14 days the one from before the app goes, once all has moved. An update had brought a server meanwhile that spoils the store, and nobody asked whether it still answers | an update that spoils the store, and two weeks without another |
| 14 | Somebody deleted Corvy in the very moment in which a network was started for a login. Its bridge ran on without its data, and launchd started it again after each restart of the Mac | two things within the same second |
| 15 | Another version took the place of the app that was taking over, and then the first one came back. What the server of the one in between had answered counted for it, and its own got the data without a second copy | two updates, one of them backwards, before the move is done |
| 16 | Signal ran neither with the app nor, after that, with the program from before, so everything stayed with the app. That was deleted and the next version installed: its server got the data without a second copy. If it spoils the store, the messages since the move are gone | two broken versions, and the first one deleted instead of updated |
| 17 | The app was replaced before the move was done. The next one's server needs a second copy first; when that couldn't be made, or the Mac started again meanwhile, the server started "as before", but by then that was the next one's. If it spoils the store, the messages since the first copy are gone | an update that spoils the store, before the move is done, and a full disk or a power cut |
| 18 | **Everything began empty.** The power went while the store was set aside for the copy. The app went to the Trash, and `inbox setup` of the scripts made a new server instead of putting the store back. The chats were still there, in `before-app` | a server that spoils the store, a power cut between two renames, and deleting the app |
| 19 | The app went to the Trash and came back. When the window started everything again, WhatsApp couldn't be started. It said so once; the next start took WhatsApp for a network that was never there, and nobody said that nothing arrives | a disk that is full for a moment |

No bridge ever ran with an older login. 2 was found by plans that were only there to show that a mistake built in on purpose
does no harm: trouble and a cut in one and the same start. 9 to 19 turned up only in longer runs, of 700,000 cases at random
and plans with 760,000 starts: a cut, a broken update and another app, all before the move was done. The last 50,000 cases and
22,552 starts of them, over what is here now, found nothing more, and neither did the 36 cases with real programs on GitHub's
Macs, on both kinds of processor.

Found and left as it was: who types `inbox setup` for the programs from source while an account is being connected in another
terminal may interrupt that, if the services ran from an app that is gone. The login has to be done again; nothing is lost.

**Where the move is done already**, by an app without these repairs (the code of 4fd8a80, tried on 2027-01-01): it leaves the same
files as this one does, `stage.json` included. A later app then only starts its own programs in the same places. Opening the
window does not a single step, and after two weeks the copy goes: at the next start of the window, or within an hour without
it, but not before a server answers. That is a test here (`a_later_app_leaves_a_finished_move_alone`), and it was done once with
both apps as GitHub had built them, on both kinds of processor: each service started again once, the copy, launchd's files,
configs, logins and choices were untouched, and the way back still worked after the copy had gone.

## Does it find mistakes?

Built in one at a time, the plans of the merge gate run, taken out again:

| Built in | Found |
|---|---|
| doesn't wait until a service has stopped | 8 plans and at random |
| changes launchd's file before the service has stopped | 4 plans and at random |
| copies right into its place, not beside it | 1 plan |
| writes into the file itself, not beside it | 4 plans and at random |
| doesn't ask the disk to keep what was written | 2 plans and at random |
| a bridge gets the copy as well | 5 plans and at random |
| the copy goes when going back has failed | 3 plans |
| a copy that is there is always written over | 3 plans |
| the second copy is written over | 1 plan |
| another app's server gets the data without a second copy | 1 plan |
| the copies go without asking whether the server answers | 1 plan |
| going back deletes the second copy, whether the server runs or not | 1 plan |
| after 14 days the copies go, whether the server runs or not | 1 plan |
| the copy is used although a server has answered since | 1 plan |
| data that was set aside isn't put back after a cut | 1 plan |
| what is set aside gets a number that is there already | 1 plan |
| begins before it has written that down | 7 plans and at random |
| writes down "moved" before it is | at random |
| doesn't look whether what has moved runs | at random |
| a bridge that runs counts, whether it answers or not | at random |
| begins although not everything runs | at random |
| doesn't go on after a cut on the way there | 1 plan |
| doesn't go on after a cut on the way back | 1 plan and at random |
| `--undo` begins before it has written that down | 1 plan |
| `--undo` doesn't note that somebody asked for it | 1 plan and at random |
| going back leaves running what wasn't there before | 1 plan |
| goes on with another app, and the answer of the one before counts | 1 plan |
| goes to the app and back until one of them runs | it never ends |
| doesn't look whether another Corvy is at it | by the test's own trouble with it ⁴ |
| doesn't look whether somebody connects an account | 1 plan and at random |
| deleting Corvy doesn't wait until the services have stopped | 1 plan and at random |
| a server that is only slow gets the copy as well | by a test of its own ¹ |
| deletes what was set aside last time before the exchange, not after it | by a test of its own ² |
| an exchange that fails halfway isn't taken back | by a test of its own ³ |

¹ No rule forbids it: no server has answered since that copy was made, so it lacks nothing. But one that is at work on its
data would begin again.
² Nor this: what it deletes is older than what is there.
³ Nor this: the next start puts back what was set aside. But the scripts from before, started meanwhile, would find no store.
⁴ A folder was gone, or not empty, that nobody else should have touched.

Each of the nineteen repairs was taken out again as well: its own test fails.

## What it doesn't see

- **What a power cut really leaves.** Here the steps up to the cut are there, and a file whose content nobody has asked the
  disk to keep is empty, also if it was renamed since. `write_file` asks for that before it renames (`sync_all`, which is
  `F_FULLFSYNC` on a Mac), so `stage.json`, the launchd files and the configs are there whole, or as before: taking that line
  out is found. That the steps before the cut are there without gaps is an assumption about APFS. So is that a clone
  (`cp -c`) that was finished has its content.
- **A copy** can be cut off halfway, with some of its files there and others not. A single file is there whole or not at all.
- **The databases.** They are one line that says how many messages they have and who opens them. What Tuwunel and the bridges
  do with theirs is for `tests/takeover-trouble.sh`.
- **launchd.** It starts a service again after ten seconds and takes a while to stop one, as on macOS 26. That it was set to
  not start something in System Settings is there only for one start of Corvy.
- **Two at the same time** take turns only at the steps: a second Corvy does all of its work after one step of the first. If
  it would have to wait for the first, it gives up instead.
- **What is lost once Corvy is being deleted**, also if that was cut off. And whoever sets it up anew in the very moment in
  which it goes to the Trash may find the new logs and secrets there as well.
- An app that lacks a network which was installed from source, launchd files as the very first versions wrote them, and what
  is in the index.

## Sources

- Rust's [`File::sync_all`](https://doc.rust-lang.org/std/fs/struct.File.html#method.sync_all), which calls `fcntl` with
  `F_FULLFSYNC` on macOS (`library/std/src/sys/fs/unix.rs` of 1.91.1), and `man 2 fcntl`: "asks the drive to flush all buffered data to
  the permanent storage device".
- The idea comes from [deterministic simulation testing](https://s2.dev/blog/dst), as for sending; why no library is in
  [that note](2026-12-31-every-order.md#why-no-library).
