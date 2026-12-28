# Why small app icons get a grey plate on macOS 26

2026-12-28, macOS 26.7.3 (25G342). Task: find out why Corvy's icon is hard to
see in small sizes, and pack it so that it isn't.

**Method.** Test bundles with `.icns` files that hold a different colour in each
size; `NSWorkspace.icon(forFile:)` drawn into bitmaps of 16 to 256 pixels, once
at 1x and once at 2x (Retina); then looked at which colour came out, and where a
plate appeared.

**Result.**

- An `.icns` with 16 or 32 pixel pictures, as `tauri icon` and most tools make it,
  is shrunk onto a grey rounded plate wherever 32 pixels or fewer are drawn at 1x
  (a display that isn't Retina, some apps that ask for small pictures). The shape
  of the small picture makes no difference: tested with 0, 32, 64 and 100 of
  1024 free around it, and as a full square.
- Without these pictures (64, 128 and larger only) there is no plate, and the icon
  fills its place.
- On Retina there was no plate in either case.
- Which picture is used: at 2x up to 32 points the 64 pixel one, at 48 and 64
  points the 128 one, at 128 points the 256 one. At 1x up to 32 pixels the 128
  one, from 40 to 64 the 64 one.

**So** `design/icon/icns.sh` leaves 16 and 32 out and puts the drawing for small
sizes into the 64 pixel place. The other way, an Icon Composer file in
`Assets.car`, needs Xcode, which this Mac doesn't have.

The visible reason on a Retina display was a different one: the raven's
dark blue on dark violet had a contrast of 1.1 to 1. On the light grounds it has
between 9 and 16 to 1.
