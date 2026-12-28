# Design sources

The rules are in [`docs/design.md`](../docs/design.md); people and messages in
here are made up.

- `contrast.py` checks the colours of [`app/ui/tokens.css`](../app/ui/tokens.css).
- `icon/`: `moon.svg` is the icon; `install.sh moon` puts it into the app. The first
  one, `night.svg`, got lost in small sizes, so there were two rounds on light
  grounds:
  - first `light-a.svg` … `light-d.svg` (`light.py`, seen together in `light.png`);
  - then `moon`, `letter`, `bubble`, `winter`, each with a `-small.svg` of its own
    (`draw.py`, seen together in `round2.png`). `icns.sh` packs one for macOS,
    `boards.py` makes the boards for the canvas.
- `logos/`: the networks' logos; `marks.py` makes the app's round marks from them.
- `network-mark/`: four ways to show which network a chat is on, instead of the
  coloured dot. `all.png` shows them side by side; A is in the app.
- `app/`: `shoot.mjs` takes pictures of the real app with the made-up chats of
  `people.mjs`, with another stylesheet on top if you like. `looks.mjs` drew the
  whole window in four layouts, with parts after T3 Code (`looks.css`); see them in
  `looks-day.webp` and `looks-night.webp`. A was chosen and is in the app.
  `looks-boards.py` makes the boards for the canvas.
- `voice/`: four ways to record a voice message and to dictate, each in five states
  (`voice.html`, seen in `voice-day.webp` and `voice-night.webp`; `boards.mjs` makes
  them). A is in the app.
- `guide/`: the guide as a page with examples; `build.py` makes it.
