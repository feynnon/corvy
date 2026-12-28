# Design guide

Read this before you change how Corvy looks, moves or speaks. The same guide
with live examples, in German: [`design/guide/corvy-design-guide.html`](../design/guide/corvy-design-guide.html).

Colours, icon and network marks were chosen by the owner on 2026-12-28 and are in
the app. The layout of the window is still open: four versions are drawn
([by day](../design/app/looks-day.webp), [by night](../design/app/looks-night.webp)).

## Character

A raven brings the messages home and then gets out of the way.

1. **The messages talk, the app is quiet.** Only people's names, faces and words
   are loud. Neither the name "Corvy" nor the icon appears inside the window
   (the owner's decision, 2026-12-28).
2. **Gold means: new for you.** It is the raven's eye. No button, tag or
   decoration is gold.
3. **Everything can be taken back.** Do it at once and offer Undo for five
   seconds instead of asking "Are you sure?".

## Colour

[`app/ui/tokens.css`](../app/ui/tokens.css) is the only source: names, day and
night values, and what each is for. Use the variables, never a hex value in a
rule.

- Text has 4.5 to 1 on every ground it appears on, edges of fields and marks with
  a meaning 3 to 1. `python3 design/contrast.py` checks all pairs and fails
  otherwise; add a pair when a colour gets a new ground.
- Quieter text takes `--soft` or `--muted`, not `opacity`: the times in your own
  messages had 3.1 to 1 that way.
- One meaning each: `--new` new, `--accent` can be clicked or has the keyboard,
  `--alert` went wrong, `--hit` found.

✓ a gold pill with the number of unread chats, a blue Send
✗ a gold Send, a red pill for unread

## Type

The system font, 400 and 600, in four sizes: 15 for the open chat's name, 13 for
names and messages, 12 for times and headings, 11 inside messages and tags.
Sentence case everywhere. Times and counts use `tabular-nums`. Outside the app
(this guide, a website) headings are Geologica with its sharp axis at 100.

✓ "Networks" in 12, `--muted`
✗ "NETWORKS", spaced out, in 9

## Space and corners

Space comes in 4, 8, 12, 16 and 24; buttons that belong together stand 2 apart. A row in the list is 64 high: 12 above and
below a picture of 40, 16 at the sides. Corners: 4 tags, 6 a button inside a
group, 8 buttons, fields and pictures, 12 what floats, 16 messages, round for
faces and counts. Fields and Send are 40 high. Something inside something else has the outer corner minus the
space between them.

✓ outside 12, space 4, inside 8
✗ outside 12, inside 18

## Elements

[T3 Code](https://github.com/pingdotgg/t3code) (MIT) is the model for the parts of
the window, not WhatsApp (the owner's decision, 2026-12-28). If a part isn't in this
table, look it up there (`apps/web/src/components`) and take its shape and measures.
Colours, gold, signs, icon and logos stay Corvy's.

The parts come into the app together with the layout. Until then
[`design/app/looks.css`](../design/app/looks.css) has them, and the app keeps the
shapes described above.

| Part | Shape |
|---|---|
| row of the list | a card with corners of 8, 8 from the edge and 2 from the next row, no line between rows |
| heading of a group | 30 high, 12 in 500, `--muted`, no sign; its count and an arrow at the right |
| new in a row | the golden eye and "2 new" under the time |
| header | logo and network, a slash, the chat's name, the people; the buttons at the right |
| messages | your own in a bubble, the others' without one, name and time above; the column is centred and at most 736 wide |
| voice message | a card with play, the wave and the length, what was said below it. The wave is read from the sound; one that can't be read has a line, never a made-up wave (`app/ui/sound.js`) |
| answer field | one card with corners of 16: the words above, the buttons below, Send at the lower right |
| recording | in the answer field above the words: a dot in `--alert` with the word Recording, the time, the level; then the player with "With text" ([four versions](../design/voice/voice-day.webp), A is built) |
| menu | corners of 12, 4 inside; 32 for each line, with sign, name and key |
| button | 28 high, corners of 8, 12 in 500, its key at the right |

### Keys

- Every button and every line of a menu that has a key shows it, written the way
  macOS does: ⌃ ⌥ ⇧ ⌘ in this order, then the key, no plus. Return is ↩.
- The cap is 18 high and at least 18 wide, corners of 4, 11 in 500, `--soft` on 8 %
  of `--text`; on the blue button white on 20 % black. In `--muted` it had 3.8 to 1
  on a pressed button.
- [`app/ui/keys.js`](../app/ui/keys.js) is the only table of keys: buttons, menus and
  the menu bar take them from there.
- Where there is no room, as in All, Work, Private, the key shows while ⌘ is held.

✓ Settle ⌘E
✗ Settle (Cmd+E); a key that only the `title` knows

## Icon

- The raven of [`design/icon/night.svg`](../design/icon/night.svg) stays as it
  is: thirteen facets, looking right, blue where the light falls, never turned,
  mirrored, recoloured, cropped, or with words next to it in the tile.
- The ground is light, and nothing dark is behind the raven. On the dark ground it
  had 1.1 to 1 and vanished in small sizes; on the moon it has 11.8 to 1.
- 8 % of the tile stays free on every side.
- Up to 32 points it has a drawing of its own (`NAME-small.svg`): seven areas, a
  larger eye, 5 % free, nothing else in the picture.
- The ground is the moon: `design/icon/moon.svg` and `moon-small.svg`, drawn by
  `design/icon/draw.py`. `design/icon/install.sh moon` puts them into the app. Do not use
  `tauri icon` for the `.icns`: macOS 26 puts its small sizes on a grey plate
  ([why](research/2026-12-28-macos-small-icons.md)).

## Networks

The network's own logo, unchanged and in its own colour, 18 across, at the lower
right of the picture, 2 of ground around it (`app/ui/networks/`, made by
`design/logos/marks.py`). A network without a logo there shows its first letter. The name
is written out in the header of the open chat and in the mark's `title`. The
logos say which network a chat is on and nothing else.

✓ the WhatsApp logo on the picture
✗ a green dot; a logo in Corvy's blue

## States

No state is told by colour alone, and none is faded out.

| State | How it shows |
|---|---|
| unread | name and text in 600 and `--text`, and the golden eye at the end of the row |
| new in the open chat | a line in `--new-line` with "New" in gold above the first message you haven't seen; it stays while the chat is open |
| open | `--active` across the row, no stripe at its side |
| under the pointer | `--hover`, and the buttons at the right |
| snoozed | in the group Snoozed, with the time it returns instead of its own |
| muted | in the group Muted; never 600, never gold; the group counts in `--muted` |
| settled | in the group Settled, otherwise a row like any other |

✓ "Muted 1, 1 unread" in grey
✗ a gold pill on a muted chat

## Signs and buttons

- Signs are the `DRAWINGS` in `app/ui/app.js`: lines on a grid of 16, 1.3 wide,
  round ends, not filled; only play is, as everywhere. No emoji as a sign.
- A button with only a sign is 30 high and has an `aria-label` and a `title`.
- At most one button in the window is filled blue. Others have an `--edge`.
- The keyboard's place shows as a 2-point `--accent` ring, 2 points away.

✓ four signs of one width and size
✗ 📌 next to a line drawing

## Motion

Something moves only as the answer to a click, to show where a thing went: a
button in `--quick`, a row that leaves in `--leave`. Opening a chat has no effect.
With reduced motion both are 0 (`tokens.css` does that).

✓ a settled row slides out, the rows below close up
✗ messages that fade in, a badge that pulses

## Words

The app speaks English: short sentences, no exclamation marks, no "please" or
"sorry". It says what is, and after an error what to do. A button is named for what
it does, and the message after it uses the same word. Words from the inside
(bridge, Matrix, sync token) stay inside.

| ✓ | ✗ |
|---|---|
| Nothing found. | Oops! No results 😕 |
| Settle, then "Settled" | Settle, then "Chat archived successfully!" |
| No chats yet. Connect an account on the left. | Welcome to Corvy! Let's get you started |
| Snoozed until tomorrow 09:00 | Snoozed until 2026-12-29T09:00+01:00 |

## Trying something out

`node design/app/shoot.mjs OUT.png [LOOK.css]` takes a picture of the real app with
made-up chats, with another stylesheet on top if you like. `python3 design/guide/build.py` builds the page
with the examples. Names, pictures and messages in here are made up; keep it so,
the repository is public.
