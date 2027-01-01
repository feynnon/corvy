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
its final place and the chat at its end, each row sets out from there. Only `transform` changes, so nothing is laid out
again on the way.

- **What the chat cuts off of your message** lies over the field as a copy until it has arrived. Nobody can click on it,
  and a screen reader doesn't see it.
- **The real one takes the place of what you sent** in the middle of it: the new row goes on where the old one was, by
  the same clock. After it nothing moves.
- **In WebKit a row that is below its place makes the chat longer**, by as much as it is away, and it stays longer after
  the motion has ended: 1,386 px became 1,430, and the end of the chat was 44 px off. Inside a box with `overflow-y:
  clip` the height stays right. That is what `.rows` is for.
- **The rows aren't in order of where you see them** while your message is ahead of the rest. Looking for the last one
  in sight by halves has to go by their places; before, one in fifteen messages from further up set out with the rest
  and wasn't in sight.
- **With more than 1,000 rows loaded there is no motion.** WebKit starts it by going through all of them: 15 ms with
  3,000, and the message would wait for that.

## Measured

Half of 24 presses, in brackets nine in ten, in ms, from the key to the picture that shows the whole message:

| | Before | Now |
|---|---|---|
| ↩ at the end of the chat | 14 to 16 (15 to 21) | 21 (24) |
| first scrolled up, then ↩ | 17 (23) | 24 (32) |
| someone else's, up to where its first line can be read | 32 (38) | 64 (73) |
| ↩ with 3,000 messages loaded | 106 and 115 (121) | 102 and 103 (118) |
| between two pictures while it glides | 17 (18) | 17 (18) |

Starting it costs 4 to 6 ms of the 16.7 that a picture has. Nothing on main still held a message up: it was in the next
picture every time, also after scrolling up, as an answer, with several lines and with a picture.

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
