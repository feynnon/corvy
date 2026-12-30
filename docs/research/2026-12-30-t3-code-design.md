# What makes T3 Code easy to use, and what Corvy takes from it

Date: 2026-12-30. Task: the owner likes how T3 Code feels under the hand and wants Corvy to feel the same ("steal
liberally from it, since it's open source"). What exactly does T3 Code do, with values, what does Corvy do, and what is
worth taking? Read: [pingdotgg/t3code](https://github.com/pingdotgg/t3code) (MIT) at commit `2962e958` of 2026-12-30.
Paths are below `apps/web/src/` there unless they begin with another folder. Corvy at `3b8f71b`, measured in headless
WebKit in every view that `app/tests/ui-smoke.mjs` photographs. No code was copied, only rules and values.

**Result:** T3 Code has no design guide. Its rules are in its parts (`components/ui`) and in checks that fail a build
(`oxlint-plugin-t3code/rules`). What it does better than Corvy did is nearly all in the half second around a click: the
ground changes at once, a button gives way, a menu is there with the press, a hint is quick and shows the key, and a row that
news has moved doesn't take a click that was meant for another. Eleven things are taken, seven are not. The rules are in
[design.md](../design.md).

## Before the click

| | T3 Code | Corvy before | Now |
|---|---|---|---|
| pointer | the hand, set in each part, not where it is used (`ui/button.tsx:12`, `menu.tsx:156`, `switch.tsx:14`, `sidebar.tsx:910`) | the same, one rule for the window | kept |
| ground under the pointer | changes in the same picture: buttons only animate shadow and size (`ui/button.tsx:12`), rows and lines of a menu nothing. Only words that are a link fade, 150 ms | faded in over 120 ms on 9 kinds of button | **taken**: at once |
| how strong it is | light on `accent`, 1.10 to 1 to its ground by day and by night | 1.10 by day, 1.13 by night | kept |
| what is open | its button looks as under the pointer until it closes (`data-pressed`, `data-popup-open`) | the same (`aria-expanded`) | kept |
| can't be used | no hand, no ground, 64 % opacity; `not-allowed` only where a hint says why | the arrow, 40 % | kept |
| size of what is clicked | 32, small 28, smallest 24 in a row of buttons; 20 and 16 exist inside other things; 44 on a touch screen through an invisible edge (`ui/button.tsx:22–34`) | 28; 12 kinds were smaller than 24: crosses of 18 and 20, words of 16 to 18 | **taken**: 24 at least, by an invisible edge, so nothing looks larger |
| between two rows | 1 (`Sidebar.tsx:4127`) | 2, and 8 at the edge of the window, where a click did nothing: 4 % of the list's height | **taken** further: nothing between them is dead, and the edge of the window belongs to the row |
| what shows only then | the buttons of a row take the place of its time, also with the keyboard in the row (`sidebar/SidebarThreadRow.tsx:2094–2165`), fade 150 ms | the same, at once | kept |

## The click

| | T3 Code | Corvy before | Now |
|---|---|---|---|
| pressed | a button shrinks to 97 % over 150 ms, not if it opens a menu (`ui/button.tsx:12`); a row gets the ground of the open one (`ui/sidebar.tsx:910`) | nothing | **taken**: 97 % in the same picture, back over 120 ms |
| at its very edge | the button shrinks away from under the pointer, and a click on the outer half pixel can get lost | | the area stays as large as it was |
| menus | open with the press, not when it is let go (Base UI 1.9.0, `menu/trigger/MenuTrigger.js:166`). Press, drag and let go chooses; letting go within 200 ms doesn't (`:201`) | with the click, so later by as long as a finger is down, 80 to 120 ms | **taken**. macOS does the same |
| a line of a menu | one is on at a time, for the pointer and the keys together (`data-highlighted`, `ui/menu.tsx:156`) | the one under the pointer and the one with the keyboard, so sometimes two | **taken** |
| its look | 28 high, corners 4 in 8, no animation when it opens | 32, corners 8 in 12, no animation | kept: the owner's corners |
| copied | the sign becomes a tick for a second, the hint says "Copied" (`ui/anchoredCopyToast.ts:6`) | the tick | **taken**: also the word |

## Hints

T3 Code forbids the system's own `title` (`rules/no-native-title-tooltip.ts`), and its reason holds here: the system decides
when it comes, how it looks and how long it stays, the keyboard never gets it, and a key can only stand in brackets.

| | T3 Code | Corvy before | Now |
|---|---|---|---|
| when | after 600 ms; at once if another went less than 400 ms ago (`ui/shared-tooltip.tsx:36–39`) | `title`, 137 texts in the views; the time is the system's | **taken** |
| where | above the button, 4 away, never closer than 5 to the window's edge; at the right in the list | below the pointer | **taken** |
| look | 12, 8 and 4 inside, corners 6, at most 320 wide, a hairline and a small shadow (`ui/tooltip.tsx:227–233`) | the system's yellow or grey box | **taken**, in Corvy's colours |
| its key | in words, "Toggle main sidebar (⌘B)" (`AppSidebarLayout.tsx:419`) | the same | better: the cap the buttons have |
| goes | with a press, a key, scrolling | the system decides | **taken** |
| keyboard | shows it as well | never | **taken** |
| says | what the sign does; not what already stands there | buttons of a row, names of chats and files repeated their own words ("Bring back" on Bring back) | **taken** |

## The keyboard

| | T3 Code | Corvy before | Now |
|---|---|---|---|
| ring | 2, inside the edge, with 1 of the ground beside it; white on the blue button (`ui/button.tsx:12, 59`). A check forbids rings outside, because whatever scrolls cuts them off (`rules/no-outset-state-indicators.ts`) | 2, mostly 2 outside; cut off in 5 places, and the same blue as Send at 1.1 to 1 | **taken** |
| numbers while ⌘ is held | after 200 ms (`Sidebar.logic.ts:81`), over the time, so nothing moves. On the iPad they "stay put until you let go, even if new activity reorders the list" (`docs/user/keybindings.md:21`) | after 350 ms, over the time; news gave them to other chats while you aimed | **taken**: they stay |
| search | the first result is always highlighted, so you see what ↩ opens (`ui/command.tsx:197`) | ↩ opened the first, and nothing said so. Pressed within 200 ms of the last letter it opened the first chat of the *old* list | **taken**, and ↩ waits for its results |

## What moves by itself

- **A row that news has moved.** T3 Code drops a press on a row that something other than the user moved less than 500 ms
  ago, unless the user pressed something in the 500 ms before (`components/Sidebar.shiftGuard.ts:3–7`). In Corvy such a click
  costs more: it opens a chat you didn't mean and tells its sender that you have read it. **Taken**, with a difference: a
  click that does nothing feels broken, so for 300 ms it goes to the chat that stood there. That is about as long as people
  need to react to something they see. If the pointer has moved more than 6 since, the press is for what is there now: a
  hand on its way corrects itself sooner than that. A button of the row does nothing then.
- **Back to the end.** While you read further up, a small button above the field leads back and says what waits there
  (`chat/TimelineOverlays.tsx:27–54`, 24 high, in the middle, a press leaves the keyboard in the field). Corvy had none, and
  nothing said that something new had come below. **Taken.**
- **Undo.** Both give five seconds (`hooks/showThreadUndoNotice.ts:178`), beside the list and never over it. Its other
  notices wait while the pointer is on them (Base UI). **Taken** for Undo: who is on the way to the button has it.
- **Motion.** 150 and 200 ms, `ease-out`, on what the user did; rows travel 40 at most (`Sidebar.motion.ts`). No animation
  runs on while nothing happens (their `AGENTS.md`). Corvy: 120 and 180 ms for the same. Kept.

## Words, waiting, nothing there, errors

| | T3 Code | Corvy | |
|---|---|---|---|
| buttons | a verb first, only the first word with a capital, "…" for what asks for more; no dash (`rules/no-em-dash-copy.ts`) | the same | kept |
| a setting's explanation | 200 characters at most, two lines (`rules/max-settings-description-length.ts:3`) | one has 339, the others up to 198 | kept: the long one says what leaves the Mac |
| waiting | grey bars at 15 %, one slow pulse in steps, 2.4 s (`index.css:266, 344`) | the thing itself at once, and words after 0.4 s if it takes long | kept: Corvy reads from its own disk |
| nothing there | a title, a sentence, one button (`ui/empty.tsx`) | a sentence, one button | kept |
| errors | "Could not …"; from 180 characters on four lines with Show more and a button to copy (`ui/toast.logic.ts:17`) | what is and what to do, in one or two lines | kept |

## Not taken, and why

- **Fades** of signs, links and row buttons (150 ms). What you do shows in the same picture here.
- **Loading a chat when the pointer rests on its row** (150 ms, `sidebar/useThreadIntentPrefetch.ts:7`). It saves the way
  over the network. Here the chat is on this Mac and the index answers in about 20 ms.
- **Buttons that do nothing for 700 ms after they appear** (`auth/ConnectAgentSurface.tsx:50`), against a double click that
  confirms by accident. Corvy has no question to confirm; it has Undo.
- **Smaller menus and list rows** (28 and 36): the owner chose Corvy's list with large pictures from four.
- **Colours, type, signs, corners**: Corvy's own.
- **64 % opacity for what can't be used**: Corvy says in words why, at full contrast.
- **Asking "Are you sure?"**, which T3 Code does in 36 places: Corvy does it and offers Undo.

## How it stays so

T3 Code's best idea isn't a value. Whatever it wants everywhere it checks everywhere, for parts that don't exist yet. So
`app/tests/feel.mjs` looks at each view that `ui-smoke.mjs` photographs and fails if something that can be clicked is smaller
than 24, is only a sign and doesn't say what it does, has no ring, one that is cut off or one below 3 to 1, doesn't answer a
press, or fades. The rest (hints, menus, Undo, the search, a row that news moves) it tries out. The hand and the ground under
the pointer have `pointer.mjs`.

One thing WebKit does differently from Chromium: if what lies under the pointer changes while the button is down, the press
ends. An invisible edge that keeps the click area as large as it was has to lie behind the button's words, not on them.
