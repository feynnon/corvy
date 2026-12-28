# Design sources

The rules are in [`docs/design.md`](../docs/design.md); people and messages in
here are made up.

- `tokens.css`: colours, sizes and times, day and night. `contrast.py` checks them.
- `icon/`: `night.svg` is the icon so far (the app uses
  [`app/icon.svg`](../app/icon.svg)). It gets lost in small sizes, so there were
  two rounds on light grounds:
  - first `light-a.svg` … `light-d.svg` (`light.py`, seen together in `light.png`);
  - then `moon`, `letter`, `bubble`, `winter`, each with a `-small.svg` of its own
    (`draw.py`, seen together in `round2.png`). `icns.sh` packs one for macOS,
    `boards.py` makes the boards for the canvas.
- `logos/`: the networks' logos and the round marks made from them (`marks.py`).
- `network-mark/`: four ways to show which network a chat is on, instead of the
  coloured dot. `all.png` shows them side by side.
- `app/`: `shoot.mjs` takes pictures of the real app with the made-up chats of
  `people.mjs`, with another stylesheet on top if you like; `guide.css` is the look
  of the guide.
- `guide/`: the guide as a page with examples; `build.py` makes it.
