# Every order of the takeover

Date: 2026-12-31, continued on 2027-01-02. Task: when the app takes over an installation from source, or goes
back (`setup.rs`, `setup/takeover.rs`), it promises that no login and no message is lost, whatever comes in
between. `tests/takeover-trouble.sh` goes through 36 cases that somebody thought of, with real programs, in
hours. Go through all orders of a few starts, over the code itself and not a model of it, with a crash or a
power cut after each step, and repair what turns up. The other half of the task was
[sending](2026-12-31-every-order.md).

**Result:** thirty-six mistakes, two of which could have cost all chats. Nine of them were found by somebody who
read the code after the first nineteen were repaired. They showed what the made-up Mac and its rules lacked;
with that put right it found the gravest four itself, and four more. A second reading found one more hole in one
of the repairs. The last three turned up when two pieces of work met: this one, and that a bridge sends what it
has before Corvy ends it (`setup/last_words.rs`). Each is repaired, with the shortest order that shows it as a
test. But for no. 8 and 9 they take a disk that is full, a power cut, a broken version of the app or several of
these, so on a Mac where all is well the takeover did already what it should.

The merge gate goes through eleven plans, 3,315 starts, cut off at 766 places, and 100 cases at random.
That takes 16 to 21 seconds while the Mac is busy with other builds (a load of 28 to 36 on ten cores).

## What must hold

Looked at in every step:

1. The data of a service is only copied, moved or deleted while launchd doesn't have it.
2. A bridge never runs with an older state of its login than it last had. A server never runs with fewer messages than have
   come, nor without knowing its bridges. That counts for what launchd starts by itself and what the indexer starts, too.
3. Another app's server never gets the data while nobody has a second copy of it. The last copy with the newest
   messages is never deleted, written over or given to a server that spoils it, nor the last one that a server
   opens.
4. Nothing moves unless all services ran before. Nobody is interrupted who connects an account, unless Corvy is deleted or
   somebody types `inbox setup` for the programs from source.
5. Corvy ends no bridge that still has something to send, unless it has had its 30 seconds. While Corvy waits
   for that, and until the bridge has ended, it gets nothing new.

And before the next start, and after the window was opened:

6. What `stage.json` says is so: "moved" and "back" only if all services run from there, `answered` only if the server of this
   very app has. Once it says "moved", the copy from before the app has everything, or there is none; and after two weeks no
   chat is left in `before-app`.
7. All services run from one side. Or the window names the one that doesn't, and then there is no side from which all would
   run. *But:* once an old program has failed, it stays with the app, and after `--undo` with the programs from before. And if
   the server from before runs, it doesn't leave that for one that hasn't run yet, before there is another version of the app.
   Nor does it stay with a server that ends again and again and has never run, if the one from before would. "Nothing is lost"
   is said only if it is so.
8. After `--undo` nothing goes to the app by itself. Once Corvy is deleted, nothing runs.
9. Each bridge runs with the line that has it report what went out (`setup/status.rs`), or Corvy knows that it
   doesn't. Once everything is as before the app, so are the configs.
10. When the window is opened again and again, it comes to rest after eight times at most.

## How

- `setup/this_mac.rs` is all that setting up wants from the Mac: files that change, programs, answers, time. In the app that
  is the standard library. In tests `every_move/mac.rs` takes its place. Its files are real ones, in a folder of its own,
  because the code asks for them in many places; launchd, the services, their answers and the clock are made up. The store of
  the server is two files there, so that half a copy is one that lacks something. Two minutes
  of waiting take no time, and nothing depends on how busy the Mac is.
- After each step it keeps what there is. One start gives all the places where it could be cut off: around 90, each with
  the power staying on or going. A state that was there before isn't followed again; how late it is, how many messages there
  are and which number a process has make no difference.
- `every_move.rs` has what may be done: open the window, `inbox setup`, `--undo`, another version of the app, in its place or
  in the other Applications folder, the scripts once more, connecting one more network, more than two weeks, deleting Corvy,
  the app into the Trash, the indexer's look at its start (`look`). And what may get in the way, after any step: a full disk, for good or for one file, or one that is only nearly full; a file that
  can't be moved; macOS doesn't start services, or none of the app's; no program can be started, for good or once;
  `launchctl` answers something else once; a service ends; somebody connects an account; a second Corvy does something at the
  same time.
- Between two starts the indexer does what it does in the app, with its own code: it sees another version and has that
  started, sees that the app is gone, or looks whether everything runs and the copy may go, and writes the line for
  the bridges that don't have it yet.
- Somebody always writes in the very moment in which Corvy wants to end a bridge. That takes the bridge two seconds
  to send, or twenty (`slow`), or it never does (`stuck`).
- The programs of each version are fine, or end always, or once, or after they have answered (`brief`), or never answer, or
  late; a server writes its data in a new way that older ones don't open, or makes it useless.
- Cases at random have up to six starts of these, from fixed numbers. One that goes wrong is made as short as it gets, and
  printed with every step.

To look for more:

```sh
PLANS="open undo cuts=1; open B cuts=0 A.server=breaks full" cargo test -p inbox moves_around -- --nocapture
PLANS="random 5000 2000" cargo test -p inbox moves_around -- --nocapture     # from this number on, so many
```

`cuts` and `trouble` say how often a start may be cut off, or something gets in its way; `after=60` leaves the first 60 steps
alone, `most` stops after so many states, and what stands before `then` is done first, with nothing in its way. `beside` puts
version B into the other Applications folder, `scripts` runs them once more.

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
| 20 | **The copy from before the app was without the chats.** The power went while it was made, between the list of the bridges and the store. The next start took it for whole. Who went back by hand later would have found nothing | a power cut within the same second |
| 21 | **The next app's server got the data without a second copy.** The indexer sees an update before the window does. It ended everything, and launchd started the new server at once | an update before the move is done, and a server that spoils the store |
| 22 | The next version lay in the other Applications folder, or had another name. It didn't count as another one, so its server got the data without a second copy | the same, in another folder |
| 23 | Everything had stayed with the app although not all of it ran, and after two weeks the copy from before went. When the rest ran after all, a new one "from before" was made, without the chats | a broken version, and two weeks |
| 24 | **One answer was enough to delete the last copy a server opens**, after two weeks or when the next app came. A server that answers, ends three seconds later and begins again gives one each time | a server that keeps ending |
| 25 | There was no room for the second copy. The server had been stopped for it and stood still, and a newer version was to put that right | a full disk, before the move is done |
| 26 | The app went to the Trash while it took over. It said so after 39 of 82 steps, and after the others which file couldn't be found | |
| 27 | Slack was connected with the app, and then the scripts put the others back to their programs. The next app couldn't take them over, so all was to go on as before. Slack was stopped, and nobody said so | the scripts once more, and a broken version |
| 28 | `launchctl` couldn't say whether a service runs, for instance because there is no session. That counted as "is gone", as in no. 1 | |
| 29 | An update had spoiled the store when the move was long done. It said "Nothing is lost" | an update that spoils the store |
| 30 | After two weeks the copy from before had gone. Somebody wanted to go back then, and only the server did, so everything went to the app again. A new copy "from before" was made on the way, of the server's data only | launchd stops taking orders in the middle of `--undo` |
| 31 | A move that was cut off began anew. Of the first copy the store couldn't be deleted, but the list of its bridges could, and the rest counted as whole | a power cut, and a file that can't be moved |
| 32 | As in no. 21, but launchd's file of the server had gone already: the window had taken it away and then found no room for the copy, or was quit, or two updates came and nobody opened the window. The indexer saw nothing to keep, and the next app's server got the data without a second copy | an update before the move is done, with a full disk or a second update |
| 33 | Everything ran from the app, and the scripts took it back. The next move was cut off while it wrote down the way back, and `stage.json` was still that of the first. `--undo` then went back to half of it: the index stopped for good, and nobody said so | the scripts once more, a cut, and `--undo` right after it |
| 34 | Corvy waits until a bridge has had nothing to send for a second. Between two looks it slept longer than that, and this counted as the second, although the last look had said the opposite. The bridge was ended with what it still had | a Mac that sleeps or is very busy |
| 35 | `launchctl` couldn't say whether a bridge runs. That counted as no, and the bridge was ended without waiting for what it had | too many programs at once, as in no. 1 |
| 36 | Signal's bridge had just ended when Corvy began to wait for WhatsApp's. launchd started it again meanwhile, it got new messages, and was ended without a word | a bridge that ends by itself in the same seconds |

No bridge ever ran with an older login. 2 was found by plans that were only there to show that a mistake built in on purpose
does no harm: trouble and a cut in one and the same start. 9 to 19 turned up only in longer runs, of 700,000 cases at random
and plans with 760,000 starts: a cut, a broken update and another app, all before the move was done.

20 to 22 and 24 to 29 came from reading. None of them had turned up because no rule asked whether the copy from before is
complete, nobody looked at what launchd and the indexer start by themselves, and no program answered and ended. With that in
place, 20, 21, 22 and 24 were found without a hint; 21 by a plan that the merge gate had all along. 23, 30, 31 and 33 were new,
all found at random, the first three by the rule about the copy. 32 came from reading the repair of 21, and more than
10,000 cases at random didn't find it: a plan for two updates is in the merge gate now. After all
of these repairs 37,000 cases at random found nothing more.

34 to 36 are about sending, not about the move. The wait before a bridge ends came from elsewhere and had its own
tests. They asked what happens when a bridge is slow; the made-up Mac had the next message come in the worst moment.
With the repairs 10,500 more cases at random found nothing, with bridges that are slow or never send among them. A
bridge that hangs makes Corvy wait its 30 seconds each time, and none of its other limits runs out over that.

Found and left as it was: who types `inbox setup` for the programs from source while an account is being connected in another
terminal may interrupt that, if the services ran from an app that is gone. So may who opens Corvy from the other Applications
folder meanwhile, once all has moved. The login has to be done again; nothing is lost.

And this: Signal runs neither with the app nor as before, and the new server ends a single time, between 49 and 64 seconds after
its start. Then everything goes back, until there is another version. Nothing is lost.

**Where the move is done already**, by an app without these repairs (the code of 4fd8a80, tried on 2027-01-01): it leaves the same
files as this one does, `stage.json` included. A later app then only starts its own programs in the same places. Opening the
window does not a single step, and after two weeks the copy goes: at the next start of the window, or within an hour without
it, but not before a server answers. That is a test here (`a_later_app_leaves_a_finished_move_alone`), and it was done once with
both apps as GitHub had built them, on both kinds of processor: each service started again once, the copy, launchd's files,
configs, logins and choices were untouched, and the way back still worked after the copy had gone.

## Does it find mistakes?

Built in one at a time, the plans of the merge gate and the fixed tests run, taken out again. What no plan finds, a test for
that very thing does:

| Built in | Found |
|---|---|
| doesn't wait until a service has stopped | 8 plans and at random |
| changes launchd's file before the service has stopped | 6 plans and at random |
| copies right into its place, not beside it | 2 plans |
| writes into the file itself, not beside it | 6 plans and at random |
| doesn't ask the disk to keep what was written | 2 plans and at random |
| a bridge gets the copy as well | 5 plans and at random |
| the copy goes when going back has failed | 2 plans |
| a copy that is there is always written over | 2 plans and at random |
| a copy counts as whole if any part of it is there | 2 plans and at random |
| the second copy is written over | by a test of its own |
| another app's server gets the data without a second copy | 1 plan |
| the indexer ends the server in the middle of a move as well, and launchd starts the next one | 2 plans |
| it leaves the server alone only as long as launchd's file is there | 1 plan |
| the copies go without asking whether the server answers | by a test of its own |
| going back deletes the second copy, whether the server runs or not | 1 plan |
| after 14 days the copies go, whether the server runs or not | by three fixed tests |
| after 14 days they go although not all has moved | by a test of its own |
| the copy is used although a server has answered since | 1 plan |
| data that was set aside isn't put back after a cut | 1 plan |
| what is set aside gets a number that is there already | 1 plan |
| begins before it has written that down | 7 plans and at random |
| writes down "moved" before it is | at random |
| doesn't look whether what has moved runs | at random |
| a bridge that runs counts, whether it answers or not | at random |
| begins although not everything runs | at random |
| doesn't go on after a cut on the way there | 2 plans |
| doesn't go on after a cut on the way back | 2 plans and at random |
| `--undo` begins before it has written that down | 1 plan and at random |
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
| a service is exchanged, and its bridge may just be getting a message | by the first plan |
| the same when Slack rests after going back | 1 plan |
| the same when a service is started again | at random |
| the same when an update ends the old programs | 1 plan |
| an update waits, but lets go before the bridges have ended | 1 plan |
| an update doesn't wait until they have ended | 1 plan |
| the same when Corvy is deleted | 1 plan |
| the same when a bridge of an older version gets the new line | by a test of its own, new for this |
| ends a bridge without asking what it still has | at random |
| ends a bridge while a program is handing it a message | by a test of its own |
| the configs don't go back with the rest | by the first plan |
| what was there before in the configs isn't kept | by the first plan |
| whole configs of older versions, with the keys in them, stay | by a test of its own |
| the note that a bridge has the new line stays when its config goes back | 1 plan, since its rule asks for the line itself |
| a bridge doesn't get its new line while setting up | not found ⁵ |

¹ No rule forbids it: no server has answered since that copy was made, so it lacks nothing. But one that is at work on its
data would begin again.
² Nor this: what it deletes is older than what is there.
³ Nor this: the next start puts back what was set aside. But the scripts from before, started meanwhile, would find no store.
⁴ A folder was gone, or not empty, that nobody else should have touched.
⁵ The indexer does it a moment later. The bridge only starts once more than it would have to.

The last fifteen came with the bridges' last words. For them the plans were gone through one after the other, up to the
first that finds it. The others were tried before that, with the plans of then.

Each of the thirty-six repairs was taken out again as well: its own test fails.

## What it doesn't see

- **What a power cut really leaves.** Here the steps up to the cut are there, and a file whose content nobody has asked the
  disk to keep is empty, also if it was renamed since. `write_file` asks for that before it renames (`sync_all`, which is
  `F_FULLFSYNC` on a Mac), so `stage.json`, the launchd files and the configs are there whole, or as before: taking that line
  out is found. That the steps before the cut are there without gaps is an assumption about APFS. So is that a clone
  (`cp -c`) that was finished has its content.
- **A copy** can be cut off halfway, with some of its files there and others not. A single file is there whole or not at all.
- **Whose server it is.** What answers at the port counts as the server. If another user of the same Mac has a Corvy running
  there, and this one's doesn't run, nobody notices.
- **From an update in the middle of a move until Corvy is opened**, the server from before runs on. If it ends by itself in that
  time, launchd starts the next one without a second copy. And if the indexer isn't from the app yet, nobody keeps launchd
  from that after a restart of the Mac either.
- **The databases.** They are one or two lines that say how many messages they have and who opens them. What Tuwunel and the bridges
  do with theirs is for `tests/takeover-trouble.sh`.
- **What a bridge still has** the index knows here at once. In truth it hears that from the server, and when that was
  away it may take up to a minute until it does.
- **The scripts** are never cut off: who ends them sees that in the terminal.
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
