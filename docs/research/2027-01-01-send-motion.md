# How the chat makes room for a new message

Date: 2027-01-01. Task: after ↩ the message stands in the chat at once since [the work on
that](2026-12-30-instant-send.md), but the chat jumps to it. How does T3 Code move there, which of it fits Corvy, and
does anything still hold a message or the way to it up? Read: T3 Code at de868cf9 (2026-12-20) and the part of Chromium
that draws it. Measured in headless WebKit on an M1 Pro with macOS 26.7, other builds running; 80 messages loaded, all
made up.

**Result:** T3 Code doesn't move a message at all. It scrolls, and the message comes up with the rest from behind the
field, so the first picture doesn't show it yet. Corvy takes over the curve and that everything moves as one piece, and
turns the order around: the message is there as a whole in the first picture, lying over the field it was written in,
and the chat is at its end already. Only then does everything glide into its place, in 120 to 200 ms. Nothing waits for
that: whoever writes on, sends again or scrolls doesn't notice it.

## What T3 Code does

- ↩ puts the message into the list and tells the list to stay at its end, also if you were further up
  (`useComposerSend.ts`, `useTimelineFollow.ts`). The server comes after.
- The message itself has no motion: no fade, no growing. The list scrolls, with the browser's own `scrollTo({ behavior:
  'smooth' })`, one or more pictures later (`MessagesTimeline.tsx`; `@legendapp/list` 3.9.0).
- How long that takes and how it feels is Chromium's choice: `cubic-bezier(.4, 0, 0, 1)`, and a sixtieth of a second
  times the root of the way in pixels, 1.5 seconds at most (`scroll_offset_animation_curve.cc`, `features.cc`). One line
  takes 115 ms, 330 px take 300 ms, 5,000 px take 1.2 seconds.
- Only the first message of a thread goes to the top, so that the answer has room below it (`chatList.ts`). Since
  2026-12-27 a test watches that a later one doesn't.
- The wheel, a key or a finger ends it at once (`timelineViewport.ts`). With reduced motion it jumps.
- While an answer is being written the list follows it softly; otherwise what comes is there at once.

## What Corvy takes, and what not

| | T3 Code | Corvy |
|---|---|---|
| the first picture after ↩ | the old end of the chat, the message still behind the field | the whole message, over the field; everything else where you saw it |
| what moves | the list, as one piece | the same, as one piece |
| curve | `cubic-bezier(.4, 0, 0, 1)` | the same, `--glide-ease` |
| one line | 115 ms | 120 ms, `--glide` |
| further | 1.5 seconds at most | 200 ms at most, `--glide-most` |
| from far up | it scrolls all the way | the last piece of it, as high as the chat; what you sent goes only the way of one line, and the rest passes below it |
| the next ↩ meanwhile | the list aims at the new end | each row sets out from where it is in that moment |
| whoever scrolls | has it in hand | has it in hand |
| reduced motion | none | none |

- **The end short, not long.** 200 ms is what a row takes to leave the list (180), and above that you wait for it with
  your eyes. T3 Code can take longer, because an answer takes seconds there anyway.
- **Nothing in it is T3 Code's code**, only its values and the idea. That needs no note about its licence.
- **Not the first message at the top.** In a chat between people no long answer follows that would need the room.

## What others write

It glides too, if the chat is at its end, by the same rule: what you saw doesn't jump away from under your eyes. It
comes from below the field and never lies over it, because you may be writing there. So its first line can be read about
30 ms later than without. The limit in `instant.mjs` therefore counts up to the picture in which the first line can be
read, not to the one that has the message somewhere: 100 ms for half of them, 150 ms for nine in ten, as before.

More than three at once, something older than 30 seconds, or a window that nobody sees: then it is history, or what a
Mac slept through, and all of it stands there at once. Whoever reads further up isn't moved at all, as before.

## How it is built

`app/ui/glide.js`: before the chat is drawn anew it notes where the rows in sight are; afterwards, with everything in
its final place and the chat at its end, it sets out from there. Only `transform` changes, so nothing is laid out again
on the way.

- **All of it moves as one layer**, `.rows`, which is one all the time (`will-change`). A first version moved each row
  by itself: WebKit then makes a layer of each and paints it again, pictures too, and in the built app that took 10 ms
  of the first picture. Only a row that sets out from elsewhere than most still moves by itself.
- **What the chat cuts off of your message** lies over the field as a copy until it has arrived. Nobody can click on it,
  and a screen reader doesn't see it.
- **The real one takes the place of what you sent** in the middle of it: the same glide goes on, by the same clock.
  After it nothing moves.
- **A layer on its way is at every moment somewhere else**, also while a script asks where: between two questions up to
  12 px. So it stands still while the places are read, and then goes on from the same moment.
- **In WebKit a row that is below its place makes the chat longer**, by as much as it is away, and it stays longer after
  the motion has ended: 1,386 px became 1,430, and the end of the chat was 44 px off. Inside a box with `overflow-y:
  clip` the height stays right. That is what `.cut` is for.
- **The rows aren't in order of where you see them** while your message is ahead of the rest. Looking for the last one
  in sight by halves has to go by their places; before, one in fifteen messages from further up set out with the rest
  and wasn't in sight.
- **WebKit takes a glide for something that got taller** (scroll anchoring): whenever anything in the chat was laid out
  again meanwhile, it scrolled 2 to 5 px away from the end to hold its place, and that ended the glide with a jump. Found
  with a poll: 43 of 320 votes given in the first 200 ms came to nothing, on main none. So `overflow-anchor` is off as
  long as something glides; without it 3 of 160, where what was pressed had moved on by itself before the button was let go.
- **What stands below the pointer changes when the glide ends**, not when the message is drawn. So `polls.js` looks
  again then (`land`), or a click on an answer would count for nothing long afterwards.
- **With more than 1,000 rows loaded there is no motion.** With 3,000 it still takes 20 ms to start, and the message
  would wait for that.

## With 3,000 messages loaded

The gate failed there again and again that day, also on main: 102 to 125 ms for half of the presses, with 100 allowed.
`sample` showed where the time went: not into words, but into layers. Every message had six for its two buttons that
nobody sees until the pointer is there, 20,000 in all, and WebKit goes through them for every layout, every tile it
paints and every scroll. And 18 of 24 times all 3,000 rows were put in order anew within the same picture, because the
answer of the app to ↩ came so quickly.

- Only rows in sight, and a window more above and below, have those buttons (`drawNear` in `app.js`). The others are
  plain boxes: no layer for the message itself, nor for the face beside it. `app/tests/near.mjs` runs along with
  `ui-smoke.mjs` and compares every message drawn there, near and far: nothing in it may be elsewhere.
- When something you sent is another now, only what comes after the last loaded message is drawn (`calm` in `app.js`).
- Tried and left: `content-visibility` cuts off what stands beside a bubble, and needs the height of what it skips;
  letting go of the old messages in the same press takes 250 ms.

**Too slow, or is the Mac too busy to say?** While `instant.mjs` measures, a page of its own does the same piece of
work over and over (`yardstick.mjs`): 11 ms on this Mac at rest. Over the limit while that takes less than 1.3 times as
long is too slow, and so is a press where even the quickest quarter was over it by more than the Mac accounts for.
Anything else over the limit is no result: it waits 20 s and measures again, for 6 minutes at most. If there is still
none, it ends with code 3, which the merge gate takes for not ready, never for green. No limit went up for that. The
50 ms put in on purpose came out as too slow at a load of 23 and at one of 77 to 105.

## Measured

Half of the presses, in brackets nine in ten, in ms, from the key to the picture that shows the whole message. Before is
main at 62eca56. Headless, both in turns, at a load of 15 to 35, on 2027-01-02:

| | Before | Now |
|---|---|---|
| ↩, one at a time | 13 to 15 (14 to 18) | 14 to 17 (15 to 21) |
| ↩ while the one before still glides | 13 to 15 (13 to 16) | 16 to 19 (22 to 23) |
| first scrolled up, then ↩ | 17 and 18 (20 and 23) | 21 and 24 (27 and 30) |
| ↩ with 3,000 messages loaded | 84 to 100 (90 to 112) | 32 to 39 (33 to 42) |
| scrolled up in those, then ↩ | 107 and 115 (113 and 120) | 49 and 50 (52 and 69) |
| someone else's, up to where its first line can be read | 30 (35 and 36) | 50 and 53 (52 and 56) |
| between two pictures while it glides | 17 (18) | 17 (19) |

In a real window, with the WebKit of macOS that the app uses too, on a display nobody looks at, at a load of 30 to 36;
before is main at 6730810. Two rounds of 16 presses each, 8 with 3,000 messages, all in the next picture:

| | Before | Now |
|---|---|---|
| ↩, one at a time | 11 and 13 (12 and 26) | 13 and 15 (18 and 28) |
| ↩ 20 to 80 ms after the one before | 13 and 16 (23 and 37) | 25 and 25 (36 and 38) |
| first scrolled up, then ↩ | 12 and 13 (14 and 18) | 13 and 14 (17 and 26) |
| ↩ with 3,000 messages loaded | 80 and 84 (91 and 96) | 30 and 32 (36 and 48) |

So a glide costs something only if the next ↩ comes while it still runs, and nobody writes that fast: then the press waits
some 10 ms longer for its picture (14 instead of 3), not for the script. At rest WebKit draws right after a key; the guess
is that while something moves it keeps to the beat of the display. The built app says the same, 16 presses within a
second: 10 and 15 (26) before, 24 and 28 (33 and 35) now.

Nothing on main still held a message up: it was in the next picture every time, also after scrolling up, as an answer,
with several lines and with a picture.

`app/tests/glide.mjs`, part of `instant.mjs`, holds all this: for every drawing it compares where each row is right
before and right after. `press.js` takes a message for shown only if all of it can be read, whatever moves.

## Sources

All read on 2027-01-01.

- T3 Code, github.com/pingdotgg/t3code, commit de868cf9d2c41f42cb7d38888d855cc98b88dd33: `apps/web/src/components/chat/`
  (`useComposerSend.ts`, `useTimelineFollow.ts`, `MessagesTimeline.tsx`, `timelineViewport.ts`),
  `packages/shared/src/chatList.ts`; the later fix: commit f16624362, pull request 67245
- `@legendapp/list` 3.9.0 from npm, with T3 Code's patch of it
- Chromium 152.0.7977.169 (Electron 44.12.2): `cc/animation/scroll_offset_animation_curve.cc`, `cc/base/features.cc`
  (`kProgrammaticScrollAnimationOverride`)
