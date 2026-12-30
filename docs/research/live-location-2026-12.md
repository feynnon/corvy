# Live locations: what the networks pass on, and what a map would need

Date: 2026-12-29. Task: can Corvy show a live location from WhatsApp, can it share one itself, and can several people
be on one map? Read: the bridges in exactly the versions of `versions.env` (WhatsApp v0.2612.0 at 5175488d, Telegram
v0.2612.0 at 64b10ca5), the help pages of the networks, the rules of the map servers. Tried: both bridges' converters
and the index, with made-up events. Nothing was sent, and no real location was used.

**Result**

| | Answer | |
|---|---|---|
| Show WhatsApp's live location | in part | Where it started arrives. How long, the moves and the end don't; only WhatsApp could change that. |
| Share one's own | in part | Not as a WhatsApp live location. A fixed place works. A link to a map works, but needs something that sends. |
| Several people on one map | yes | Pins and data are nothing. Each person needs something that sends, and has to agree to who sees it. |

## Showing one

- **WhatsApp.** "Viewing a live location" is on WhatsApp's list of what linked devices can't do (1, 2), and a bridge is
  a linked device. The bridge turns a fixed location and the start of a live one into `m.location` with `geo_uri`, text
  with a Google Maps link and, if the message has one, a small picture (`info.thumbnail_url`). A start without
  coordinates becomes an `m.notice` (`pkg/msgconv/wa-location.go`, since 3). The moves travel separately and, by
  what others found, aren't sent to web clients at all (4, 5, 6).
- **Telegram.** Sends each move as an edit of the message (7). The bridge gets it and drops it: `convertLocation`
  comes without a hash of the place (`pkg/connector/tomatrix.go:130`), so an edit that only moves the point looks
  unchanged. Tried with two places: same content hash. A place in the hash would mend it; that belongs upstream.
- **Signal** has no live location (8). **Messenger and Instagram**: fixed places arrive, live ones at most as a start
  or a notice; sending isn't built. **Slack, LinkedIn**: nothing.
- **Corvy today.** The kind is `location` and the list says "Live location". The chat shows the bridge's text:
  coordinates and a long link that can't be clicked. The index drops `geo_uri` and the picture. Agents read the
  coordinates in the text, and search finds them.

## Sharing one's own

An `m.location` sent to WhatsApp arrives as a fixed place, never as a live one (tried in the converter).

Ways for a link that opens a map:

| Way | Who can read the place | The Mac has to be on |
|---|---|---|
| A small relay for encrypted data, the key behind the `#` of the link | who has the link; the relay sees addresses and times | no |
| From the Mac through Tailscale Funnel (9), in beta | who has the link; TLS ends on the Mac | yes |
| From the Mac through the router | who has the link, and they see the connection's IP address | yes |
| Hauk (10), ready-made: own PHP server, Android app, groups | its server; with a password only who knows it | no |

- What is behind the `#` isn't sent to a server. But whoever serves the page's code could change it to read the key, so
  the page has to come from one's own server.
- The map loads in the browser of whoever looks, so the map server learns the area. It shouldn't be the relay's host.
- A share needs an end and a stop that deletes the last place. What was seen can't be taken back, and a link that is
  passed on passes on the place.

Where the place comes from: a Mac finds itself by Wi-Fi, good enough for "I'm here" (11). A web page gets places only
while it is visible (12), so a phone in a pocket sends nothing. OwnTracks (13) sends in the background from Android and
iOS to any address, encrypted if wanted.

## The map

| | | |
|---|---|---|
| **OpenFreeMap** (14) | recommended | OpenStreetMap data, no key, no account. Its terms allow downloading an area (at most 3,000 tiles and 50 MB at a time, 4 requests at once, larger ones each started by the user). Says its logs keep neither IP addresses nor URLs; delivered through Cloudflare. |
| tile.openstreetmap.org (15) | no | Loading ahead is forbidden, so each look tells the exact section. |
| Protomaps (16) | in reserve | A file on the Mac, nothing asked at all. The world is about 120 GB; an extract of Berlin 84 MB. |
| Apple Maps | no | Apple learns the section. Opening the Maps app on a click is fine. |

- Load a whole area on a fixed grid, not the section around the pin: then the server learns the area, not the place.
  It still is something that leaves the Mac, so it needs a setting that is off until someone turns it on.
- MapLibre GL JS (BSD-3) draws both OpenFreeMap and Protomaps: about 1.6 MB with its worker and style. The window's
  content security policy allows no outside address; the tiles would come through the Rust side.
- Without any network: the picture in the message, and a click that opens the Maps app.

## Several people

One more person is one more pin and a few bytes every few seconds. The step is from one to two, because then both sides
send. With one link everyone sees everyone, and taking a person out means a new link for the rest. Several starts from a
WhatsApp group can be on one map today, without moving.

## Not confirmed

- A real live location wasn't recorded on the wire; what linked devices don't get is from 1, 2, 4, 5 and 6.

## What was built (2026-12-29)

- Places with a map in the message, and all starts of a chat on one large map, with OpenFreeMap as in the table
  ([architecture](../architecture.md)).
- Maps are on from the start (decided by the owner on 2026-12-30, knowing the last point of this list): off, hardly
  anyone would find them. The README and the setting say who learns what, and the setting turns them off. If a command
  turns them on again after that, the window says so.
- Not with the picture in the message: counted, hardly any location has one (100 × 100 where it does).
- Not with MapLibre: Corvy needs a tenth of it. Its own drawing (`app/ui/map.js`) is some 420 lines and takes 17 ms for
  a move in a full window. The fullest square of a city centre had 800 kB, 10,000 shapes and 70,000 corners.
- One area is 258 squares, 10 to 15 MB in a city, two seconds. `curl` has to ask for the squares packed, but for the
  list of versions unpacked: it gets that packed too if it asks.
- What a map gives away to whoever sent the place: OpenFreeMap answers through Cloudflare, and each answer says whether
  the square was in Cloudflare's store already (`cf-cache-status`, `age`) and in which city that store is (`cf-ray`).
  Someone can send a remote place, ask for its squares later, and see that someone looked, and near which city. The same
  was shown in 2025 with pictures in Signal and Discord (17). Loading the whole block doesn't help against it, only
  not loading by itself does.

## Sources

1. WhatsApp, linked devices: https://faq.whatsapp.com/378279804439436/
2. WhatsApp, live location: https://faq.whatsapp.com/1046791737425017/
3. The bridge's change of 2026-10-27: https://github.com/mautrix/whatsapp/pull/1002
4. Open wish in the bridge: https://github.com/mautrix/whatsapp/issues/488
5. whatsmeow: https://github.com/tulir/whatsmeow/issues/24
6. Baileys: https://github.com/WhiskeySockets/Baileys/issues/1026, https://github.com/WhiskeySockets/Baileys/issues/1583
7. Telegram: https://core.telegram.org/api/live-location
8. Signal, wish closed: https://github.com/signalapp/Signal-Android/issues/14886
9. Tailscale Funnel: https://tailscale.com/kb/1223/funnel
10. Hauk: https://github.com/bilde2910/Hauk
11. Apple, location on a Mac: https://support.apple.com/guide/mac-help/mh35873/mac
12. W3C Geolocation: https://www.w3.org/TR/geolocation/
13. OwnTracks: https://owntracks.org/booklet/
14. OpenFreeMap: https://openfreemap.org/, terms https://openfreemap.org/tos/, privacy https://openfreemap.org/privacy/
15. OpenStreetMap's tile rules: https://operations.osmfoundation.org/policies/tiles/
16. Protomaps: https://docs.protomaps.com/
17. Finding a person's region through Cloudflare's store: https://gist.github.com/hackermondev/45a3cdfa52246f1d1201c1e8cdef6117
