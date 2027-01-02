# Design guide

Read this before you change how Corvy looks, moves or speaks. The same guide
with live examples, in German: [`design/guide/corvy-design-guide.html`](../design/guide/corvy-design-guide.html).

Colours, icon, network marks and the layout of the window were chosen by the owner
on 2026-12-28 and are in the app.

## Character

A raven brings the messages home and then gets out of the way.

1. **The messages talk, the app is quiet.** Only people's names, faces and words
   are loud. Neither the name "Corvy" nor the icon appears inside the window
   (the owner's decision, 2026-12-28).
2. **Gold means: new for you.** It is the raven's eye. No button, tag or
   decoration is gold.
3. **Everything can be taken back.** Do it at once and offer Undo for five
   seconds, and as long as the pointer is on it, instead of asking "Are you sure?".
4. **What you do you see in the same frame; waiting happens behind it.** Nothing you
   press waits for the server, the index or the disk. What takes time goes on without
   you, and speaks up only if it takes long or fails (the owner's decision, 2026-12-30:
   "that must never get longer"). `app/tests/instant.mjs` measures it before every merge.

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
  `--alert` went wrong, `--hit` found, `--now` is going on right now: somebody is
  typing. It is a green, as in WhatsApp, and only words have it.
  `--read` somebody has read what you wrote; on your own bubble it is `--me-read`, and only
  ticks have it.

✓ the golden eye and "2 new" in a row, a blue Send
✗ a gold Send, a red pill for unread

## Type

The system font in four sizes: 15 for the open chat's name, 13 for names and
messages, 12 for times, headings and buttons, 11 inside messages and tags. 400 for
text, 500 for names in the list, headings and buttons, 600 for what is unread, who
wrote a message and the open chat's name.
Sentence case everywhere. Times and counts use `tabular-nums`. Outside the app
(this guide, a website) headings are Geologica with its sharp axis at 100.

✓ "Networks" in 12, `--muted`
✗ "NETWORKS", spaced out, in 9

## Space and corners

Space comes in 4, 8, 12, 16 and 24; buttons that belong together stand 2 or 4 apart.
Corners: 4 tags, 6 a button inside a group, 8 rows, buttons and fields, 12 what
floats, 16 messages with their pictures and the field you write in,
round for faces and counts. Something inside something else has the outer corner
minus the space between them.

✓ outside 12, space 4, inside 8
✗ outside 12, inside 18

## Layout

Two columns: the chats, 320 wide on `--side`, and the open chat on `--pane`. The
owner chose it from four ([by day](../design/app/looks-day.webp),
[by night](../design/app/looks-night.webp)): one column less leaves the messages
room in a small window, and the pictures stay large enough to know people by.

- The window has no title bar. A strip of 44 above the chats and the open chat's
  header of 52 move it (`data-tauri-drag-region`); the system's three buttons stand
  in the strip. Whatever covers the window leaves them 80 at the upper left.
- Above the list: search and the filter, nothing else; at the start it shows all
  chats. The filter has the spaces, the networks and the views in one menu that stays
  open, because they go together: unread in Work on Signal. What is on stands below the
  search as chips, and the search says where it looks ("Search in Work"). If it finds
  nothing there, one button searches all chats (the owner's pick from four, 2026-12-29).
- In the list: pinned chats, then the active ones. Snoozed, Muted and Settled are
  groups at the end, folded; their headings stay in sight at the bottom.
- Below it: what the window has to say (a login that has ended, a notice, Undo),
  then one bar for the settings. While all is well nothing else stands there: no time
  of the last look for news, no word that all is on this Mac (the owner's decision,
  2026-12-29). Only while older messages are loading, it says so there.
- The settings are one page in the place of the open chat, 640 wide at most; the
  chats stay beside it (the owner's pick from four, 2026-12-29). They have no window
  and no sections to click through: what there is fits on one page. A click on a chat
  or esc leads back.
- Without the column (⌘B) what has to be said stands at the top of the chat.
- Messages and the field you write in share their edges: 736 at most with 20 on
  each side, in the middle.
- What belongs to the chat is at the top, what belongs to the message is where you
  write (the owner's decision, 2026-12-29). So the field has nothing about the chat,
  and the header has one button, "…", with the menu of a right click.
- Nothing is cut off at 760 × 480, the smallest window: in the header first the number
  of people and the time a chat is snoozed to go, then the network's name; a long name
  of a chat ends in "…". The network's logo and the signs beside the name never go.

## Elements

[T3 Code](https://github.com/pingdotgg/t3code) (MIT) is the model for the parts of
the window, not WhatsApp (the owner's decision, 2026-12-28). If a part isn't in this
table, look it up there (`apps/web/src/components`) and take its shape and measures;
[what makes it easy to use](research/2026-12-30-t3-code-design.md) is looked up already.
The messages are the exception: they follow WhatsApp, on every network (the owner's
decision, 2026-12-29). Colours, gold, signs, icon and logos stay Corvy's.

| Part | Shape |
|---|---|
| row of the list | a card with corners of 8, 8 above and below a face of 36, 8 from the edge and 2 from the next row, no line between rows |
| locked chats | one line above all others, 36 high, as in WhatsApp (the owner's wish, 2027-01-01): a lock below the faces, "Locked chats" below the names, and the golden eye with "2 new" at the right. Without a locked chat, in a search and under a filter it isn't there. Behind it a list like the other one; the line then is "‹ Locked chats" with its key, esc, and stays in sight. Whatever leaves it clears the open chat in the same picture (`app/ui/locks.js`) |
| heading of a group | 30 high, 12 in 500, `--muted`, no sign; its count, or how many are unread, and an arrow at the right |
| new in a row | the golden eye and "2 new" in `--new-ink`, under the time |
| buttons of a row | their words, without keys: ⌘E is for the open chat, and its menu shows it. A click beside them opens the chat |
| header | logo and network, a slash, the chat's name, what is not as usual about it, the people of a group, which open its info; at the right "…". No other button and no keys |
| what is not as usual | beside the name in the header, in `--muted`, without a frame: the tag of its space, a pin, a crossed bell, a clock with the time, a tick, a lock, a crossed robot (kept from agents; a locked chat is so anyway), the first five as in the list. Each has its name in a hint and for VoiceOver. An active chat in Private that agents may read has none |
| who is typing | below the chat's name, in 11 and `--now`: "typing…", in a group "Ben is typing…", "Ben and Paula are typing…", "3 people are typing…". In the list the same words stand where the last message was. In the chat a bubble as high as a message of one line, with three dots of 6 in `--muted`, in a group with the face beside it. As in WhatsApp, and the same on every network. The name stays in its place, no row moves, and the message comes where the dots were, in the same frame (`app/ui/typing.js`) |
| who is online | the same line below the name, in `--muted`: "online", "last seen today at 14:02", "last seen yesterday at 14:02", "last seen Monday at 14:02", "last seen 24 Dec at 14:02". Only for one person on WhatsApp, and only if the user wants it. Who is typing is online, so then it says only that. What isn't known isn't shown, and never that it isn't (`app/ui/online.js`) |
| messages | each in a bubble with corners of 16, at most three quarters wide, the time in the lower right corner: theirs at the left on `--bubble` with a `--line`, yours at the right on `--me`. The first of a few has a corner of 4 towards the one who wrote it; the next one of the same person follows 3 below, however much later, until somebody else writes or a day begins: then 12 |
| link in a text | the address as it stands there, in `--accent`, in your own bubble in its ink, with a thin line below it at 45 % of that; the same below a picture, on the card and in the large picture. It breaks wherever the line ends and makes no bubble wider. Only what is certain is one: an address with letters that look like others stays text. A right click copies it, in the menu of the message |
| card above a text with a link | what came with the message, as in WhatsApp (`app/ui/preview.js`): a picture, the title at 600, a few words, each at most two lines, and the server in `--quiet`. 4 from the edges of the bubble with corners of 12, on 6 % of `--text`, in your own bubble on 16 % black. The bubble is 360 wide, whatever its text. A picture made for it is 184 high across the card, any other 84 wide at the left; its room is there before it is. The server is the one the link goes to, never what the sender says; a long one is cut at its start, because its end says whose it is. No card if the address isn't a link in the text |
| poll | as in WhatsApp (`app/ui/polls.js`): the question at 600, "Select one" or "Select one or more" in `--quiet`, then a line for each answer with a ring of 18 to tick, its text, up to three faces of 18, how many, and below it a bar of 6, as long as the part of all who voted. 340 wide. At the bottom, across the whole bubble, "View votes", which says who chose what and when. Once it has ended it says "Final results", the rings are gone and your answer is at 600. Nothing moves when votes come in. If it is older than the copy of its chat, "There may be more votes on your phone." stands below "Select one", and without votes there is no last line |
| group info | a card of 312 below the people in the header, as in WhatsApp (`app/ui/group.js`): the picture at 72, the name, "Group · 12 people", then what somebody wrote about the group, four lines of it until "Read more", then a line of 40 for each person: you, the admins with a tag, the others by name. It is there at once; the people follow into room kept for them |
| who wrote it | where several people write: a face of 30 beside the first bubble, the name at the top in it. With one person neither, the header says it; what the network itself says has its name |
| picture in a message | it goes to the edges of its bubble, which is as wide as it is (the owner's pick from four, 2027-01-01; [how others do it](research/2027-01-01-pictures.md)). As large as it is, up to 480 × 500; at least 200 × 96, so that there is room for what lies on it. One smaller than that isn't blown up, it stands in the middle on `--chip`; of one that is much too high or wide its top or its middle shows. In a low window it is no higher than that less 200, to be seen as a whole. It has its room before it is there, and a hair along its edge, 9 % black by day and 10 % white at night, or a white one would have none |
| the time of a picture | with words in their last line, as in any message. Without words it lies on the picture: white on `--shade`, 20 high, 6 from the lower right corner, so it can be read on every picture (`design/contrast.py` checks that). The length of a video looks the same at the left. Reactions push both 4 up |
| what is written in a picture | it waits (the owner's decision, 2026-12-30): a sign of 28 on `--shade`, 6 from the upper right corner of the picture, away from the time, says that there is some. A click shows it at once and turns the sign to white. It stands on a card over the chat (the owner's pick from four, 2026-12-30), so nothing moves and nobody takes it for something that was written: on `--float` like a menu, at most 340 wide, with "Text in the picture" and the sign to copy it above a line; a tick for a moment says it was copied. The card is 4 from the sign, whatever it lies on (the owner's wish, 2026-12-30: the way there is short): at its right, top to top, else below, else at its left; never on the sign or on the field you write in. It goes with its picture and stays when messages come. A click anywhere else or Esc takes it away, and a click on the sign leaves the keyboard in the field, to type what the card says. Twelve lines and a half, then it scrolls. Found by the search it is open, with the word on `--hit` (`app/ui/written.js`) |
| pictures shared together | 420 wide, up to four, 2 apart: two side by side, 210 high or 273 if both are upright; of three the first is the large one, three fifths, above the others or at their left if it is upright; four are a square. From five on the fourth is under `--shade` with "+3". The text and the time stand as with one picture, a deleted one as a line below. Each picture has its own sign for what is written in it, and the card says which one it is, "Text in photo 2"; not the one with "+3". A right click is about the picture under it; a frame of 3 in `--accent` lies on the one that is answered or was found. As in WhatsApp (`app/ui/album.js`) |
| video | its first picture, or one a moment later if it begins with a single colour, with a triangle on a disc of 40 in `--shade`, how long it is in the lower left corner with the sign for a video; on its own as large as a picture. A click plays it large, wherever it is, and its first picture is large at once; the pointer is the hand only over the triangle and else stays as it is. Until it is read for the first time, `--chip` in the size it says it has, or 240 × 180. If no picture comes, it is black. What can't be played stays a file |
| GIF | plays by itself in a loop, without a sound and without the triangle; where macOS reduces motion it is a video like any other. The pointer over one that moves is the magnifier, as over a picture |
| sticker | 190 × 190 at most, on the chat itself without a bubble. A click does nothing |
| file, contact | a sign of 16 on a square of 32 in `--chip`, beside it the name and below, in `--quiet`, kind and size. A click saves it. Of a contact the numbers and addresses, one in each line, and Save contact (`app/ui/things.js`) |
| what isn't on this Mac | the same in a dashed edge without a ground: what it was, how long, and where to look, "in WhatsApp on your phone" or no longer anywhere. Photos and videos without a word, one after the other, take one line: "12 photos, 2 videos" |
| passed on | one line above it: a small arrow and "Forwarded" in `--quiet` |
| picture as large as the window | on `--pane` of the night at any time of day. At the top who sent it, when, and "2 of 7", at the right the arrows, Reply, Forward, Save and a cross with their keys; below the picture what was said about it. Two fingers push it aside, the keys and buttons change it at once. What is written in it shows below it with ⌘T, for each one until ⌘T again. From an album it goes through the album, from a picture on its own through all of the chat (`app/ui/viewer.js`) |
| place | what it is called in 500, below it the address, or who was there and when. Without maps with its sign, like a file; a click offers the Maps app and the setting. With maps on, a map above it, 364 × 188 and 4 from the edges like a picture; until it has come, its ground and the pin with "Loading the map…". Whose map it is stands in its lower right corner at 9 (the only text below 11: it is owed, not read). A live location says "was here at", never "is": the networks pass on only where it began |
| map | drawn in Corvy's own colours (`--map-…`), quieter than the bubbles by day and by night. On it the face of who was there over a point, with a ring in `--edge`; a sign on `--me` for a place, with a ring in `--text`. A click shows it as large as the window, with everyone in the chat who began to share within eight hours: their names on it and in a card at the lower left, a click goes there. − and + have their key as their sign; arrow keys, dragging and pinching move it (the owner's pick from four, 2026-12-29) |
| signs beside a message | under the pointer or with the keyboard: a smiley to react, an arrow to answer, an arrow the other way to forward, "…" with the menu of a right click; 28 each, at the right of theirs and at the left of yours, the smiley always nearest. No smiley where the chat takes no reactions, no second arrow on what can’t go on. Beside an album they are about all of it, a right click is about the picture below it. A bubble leaves room for all four, also in the smallest window |
| reactions | a pill of 22 across the lower edge of the bubble, at the left of theirs and at the right of yours, with 2 of `--pane` around it: up to five emojis, and the count from two on. With yours among them it is filled with `--active`. A click shows who gave which |
| emojis to pick | a bar on `--float` with six and a plus, at `--size-emoji` (20) in buttons of 36 × 50, each with its key below; yours is filled. The plus opens all of them with a search. Emojis are what people wrote, never a sign of the window |
| voice message | in the bubble play, the wave and the length, and what was said below it: that is the message, so it is there without a click. Once it was tidied or put right, the sign for text of 28 stands 8 beside the player. It shows the words as heard on the same card as for pictures (the owner's pick from four, 2026-12-30), and below a line what was put right, each with Undo, Use or Redo. The card is 4 from the sign: at its right, else above it, else at its left. A click on an underlined word opens it below that word, with its line on `--chip`. The card is there with the click, and so is what Undo, Use and Redo do. Only the words as heard have to be read first: they come into the room that is kept for them, and after 0.4 seconds it says "Getting the words…". Saving is under the right click. The wave is read from the sound; one that can't be read has a line, never a made-up wave (`app/ui/sound.js`) |
| answer field | one card with corners of 16: the words above; below, a paperclip at the left, Dictate and Send at the right. No paperclip where the chat takes no files. Voice messages can't be recorded unless you turn that on (the owner's decision, 2026-12-30: text spares whoever gets it); then Voice stands at the left of Dictate, where the chat takes them |
| files that wait for Send | in the answer field above the words, below a quote. Pictures and videos first, as tiles of 64 with corners of 8, 8 apart; a video has a triangle. The others in lines of 32 with a sign, the name and the size. Each has a cross to take it away. While one is made ready, it says how far it is. While they are still on their way to Corvy, a line says "Getting the files…", with a cross to stop that. A click on a picture shows it large |
| recording, for a voice message or to dictate | the button says Stop with a dot in `--alert`, and the other one is gone meanwhile. Where files wait, a line of 38 with the same dot, "Recording" or "Dictating", the time, how loud the last six seconds were, and a cross with its key, esc. It is there with the press, though it takes a moment until Corvy listens; if macOS asks for the microphone: "Waiting for the microphone…". Pressing again, esc and ↩ call that off. Nothing else changes, and you can go on writing. If it ends by itself, the line for trouble above the field says why |
| what was dictated | the line stays and says "Writing down what you said…", with the cross and esc, until the words are in the field at the cursor; if you type meanwhile, once you pause. ↩ before that sends nothing, and the line says so: "Not sent yet: your words are still being written down…". If it couldn't be written down, it says "What you said, 0:07" with Try again and a cross, and the reason stands above the field. Discarding it can be taken back |
| recording that waits for Send | the player a voice message has in the chat, in a line of 38 with a cross. With ↩ the same player goes into the chat. Discarding it can be taken back like settling a chat. If one waits since before Corvy was started, a notice names the chat, or, if nobody knows it any more, offers to show the recording in the Finder. Its wave is read from the file then; one longer than five minutes has a line |
| files dragged over the chat | the whole chat has a dashed edge in `--accent`, and in the middle "Drop files to attach". Where it takes none, the same in `--edge` says so. The list takes none: a file must not go to a chat you don't see. A picture out of a chat it does take: the row has a ring of 2 in `--accent`, and the chat opens with it in its field |
| choosing where something goes | in the middle on `--float`, 480 × 560 at most, over a ground that is 30 % darker. At the top up to three small pictures of 44 like a hand of cards, what it is and how large; what was written with it has a box to tick, which is off. Below it the search, and a line of 44 for each chat: face, name, network. The last ones come first, the open one at the end. ↩ and a click open the chat with it in the field, so nothing is sent before you have seen where it goes. The circle at the right, or ⇧↩, chooses several; only then there is a filled button, "Send to 3 chats", with their names beside it, and then a line below the list, "On its way to 3 chats". That can't be taken back, so the button says how many. A chat that doesn't take it is in `--muted` and says why in the place of its network (`app/ui/forward.js`) |
| what is on its way | the bubble as it will stay, at once. Nothing says that it is on its way, because nearly always it has arrived before you could read that. After two seconds a clock of 12 stands where its tick will be, until the network has it; in a chat without ticks in the place of the time, in the same room. So nothing moves. Files that aren't ready say so after 0.4 seconds below the bubble, at the right in `--muted`: "Preparing… 40 %", with Cancel, which puts the words back into the field |
| how far it got | ticks as in WhatsApp (the owner's pick from four, 2027-01-02), beside the time of each message of yours, 16 wide: one is sent, two are delivered, two in `--me-read` and a little thicker are read. The quiet ones are in `--me-quiet`, on a picture white. There is room for them from the start, so nothing moves when they come. In a group a number before them says how many have read it, and a click who: a card of 228 with their faces of 24, below the message or above it, never on it. In the list the tick stands in the place of "You:", read in `--read`. What nobody said isn't shown: a message from before has no tick and no room for one, nor has a network that only ever says "sent", like Slack; there the list says "You:" (`app/ui/ticks.js`) |
| what wasn't sent | it stays in the chat. Beside its time there is a ring with "!" in the place of the tick, on every network. Below its bubble, at the right in `--alert`, "Not sent." and why, and in `--text`, underlined, Try again and Delete. The same if it left this Mac and the network refused it, maybe minutes later; what the bridge writes about that as a line of its own isn't shown while its message is there to say it. No Try again where it would be refused again (too large, too long, no right to write there). If it may have arrived it says "This may not have been sent.", never the other, and after the network was asked there is no button then, only "Look on your phone.": trying again might send it twice, and deleting it would take it away only here. Tried again after the network refused it, the message goes to the end in the same moment, and if you call that off it is back in its old place, not in the field. In the open chat the line comes up to a second after the ring, with its reason, so that no word changes under your eyes. Of pictures shared together one that wasn't sent stands on its own. The row in the list begins with "Not sent: " or "Maybe not sent: ". If another chat is open by then, a notice names the chat and the reason |
| files that couldn't be taken | above the answer field in `--alert`, with the reason and a cross; the others stay in the field |
| hint | what a sign does and its key, 4 from it: on `--float`, corners of 6, 4 and 8 inside, 12, at most 320 wide |
| way to the end | further up in a chat than 300, "To the end" in the middle, 8 above the answer field, round, on `--float`; with the golden eye and "2 new" if messages have come there. A click leaves the keyboard in the field |
| menu | on `--float`, corners of 12, 4 inside; 32 for each line, with sign, name and key. Where lines are chosen, the one that is on has a tick in the place of the sign. A hint that says what a click does ("Connect") has `--accent` |
| filter | a menu: All chats; the spaces, with "2 new" and their key, and New space…; the networks as one row of logos, 34 high, the chosen one on `--active`; Needs reply, Unread, Official mail. A click on what is on turns it off. A right click on a space renames or deletes it |
| what is on in the filter | a chip for each, 24 high, corners of 6, on `--active`: the network's logo, the name, a cross that takes only this one away |
| tag of a space | beside the name in the list and in the header, for every space but Private; not in the list while it shows only that space. At most 84 wide in the list and 160 in the header, then it ends in "…" |
| menu of a chat | the same behind "…" and under a right click on the header or a row. Each line says what it does and, in `--muted` at the right, how it is now: "Unpin · Pinned", "Move to… · In Private", "Keep from agents · They may read". A second click on "…" closes it. "Move to…" opens a second menu in the same place, with every space and its number, and New space… |
| settings | the bar below the list: 32 high, with a cogwheel, word and key, `--active` while they are open. On the page a heading of 13 in 600 over each card; in the card a row for each setting, its name in 500, below it in `--muted` what it does and what leaves this Mac |
| more with Sokki | the last section of the settings, only for those who don't have Sokki, and the only place that offers it: its icon of 32, whose app it is, that nobody needs it, a line with a sign for each thing it adds on this very Mac, what it loads, and Get Sokki, which opens its page. Nothing about it comes by itself (the owner's pick from four, 2026-12-31; [why there](research/2026-12-30-sister-app.md)) |
| switch | 28 × 16, white on `--edge` when off and on `--me` when on, with a thin edge in `--accent`. It works at once, there is no Save. A setting that is on but can't work has a button in its place that helps ("Open Sokki"). One that takes Sokki, where there is none, has the tag "With Sokki" and nothing to click |
| changed by a command | in the settings, "You or an agent changed this at 14:02." and Undo below that row; "“Phone” changed this" if another program did it. If it lets others see more, also a card with a line in `--accent` below the list, with Undo and Keep it, until the user has answered. The same for a space it deleted, with Undo and OK |
| another program asks | the same card below the list: "Let “Phone” send messages as you?", all that it could do then, Allow and Don't allow. No key and no fill, and what you write goes on. It comes by itself, so a click in its first 0.7 seconds doesn't count, nor one in the 0.7 seconds after something else has moved it, nor the second one of a double click. When a question comes into the open settings, the same holds for the whole page. After ten minutes it stands only in the settings |
| other programs | a card in the settings, once one has asked: on top, once, what one that is allowed can do, and that agents can't decide this; then each with since when, and Allow, Don't allow or Stop. Stop works at once and has no Undo, as the program has to ask anew. "What they sent" shows below it, on Show, two lines for each message: chat, program and time, then its words and, if it wasn't simply sent, what became of it, in `--alert` if it didn't go |
| button | 28 high, corners of 8, 12 in 500, a `--line` around it, its key at the right |

### Keys

- Every button and every line of a menu that has a key shows it, written the way
  macOS does: ⌃ ⌥ ⇧ ⌘ in this order, then the key, no plus. Return is ↩.
- A key is shown where its button is, and nowhere else. What is only in a chat's menu
  has its key there and in the menu bar; the header doesn't list them (the owner's
  decision, 2026-12-29).
- The cap is 18 high and at least 18 wide, corners of 4, 11 in 500, `--soft` on 8 %
  of `--text`; on the blue button white on 20 % black. In `--muted` it had 3.8 to 1
  on a pressed button.
- [`app/ui/keys.js`](../app/ui/keys.js) is the only table of keys: buttons, menus and
  the menu bar take them from there.
- Where there is no room, as on a sign alone, the key is in its hint, and shows while ⌘
  is held.
- While ⌘ is held, ⌘1 to ⌘9 stay with their chats, whatever comes in: you read a number
  and press it a moment later.
- A key on a button does what that button does, here and now.

✓ Settle ⌘E
✗ Settle (Cmd+E); a key that only the hint knows where there is room for it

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

The network's own logo, unchanged and in its own colour, 16 across, at the lower
right of the picture, 2 of ground around it (`app/ui/networks/`, made by
`design/logos/marks.py`). A network without a logo there shows its first letter. The
logos say which network a chat is on and nothing else.

Two places say it, the list and the header of the open chat, where the logo is 20
and the name is written out beside it. The field you write in has neither: with both
there as well it was too much (the owner's decision, 2026-12-29). A screen reader
hears "Reply on Signal" there. The networks' colours stay in their logos: Signal's
blue as a frame or a ground can't be told from Corvy's own, and Slack has four.

✓ the WhatsApp logo on the picture
✗ a green dot; a logo in Corvy's blue; a logo in the field you write in

## States

No state is told by colour alone, and none is faded out.

| State | How it shows |
|---|---|
| unread | name in 600, text in 500 and `--text`, and the golden eye with "2 new" at the end of the row. An eye means nothing else |
| new in the open chat | a line in `--new-line` with "New" in gold above the first message you haven't seen; it stays while the chat is open |
| open | `--active` across the row, no stripe at its side |
| under the pointer | `--hover`, the hand, and the buttons at the right |
| pressed | `--active` for what is as wide as its column, 97 % of its size for a button |
| what ↩ opens | `--hover` on the first chat found, as long as the keyboard is in the search |
| pinned | on top, with a pin after the name |
| logged out | a line above the settings with the network and Connect, without a click |
| nothing arrives any more | a line above the settings in `--alert`: since when, and what to do |
| snoozed | in the group Snoozed, with the time it returns instead of its own |
| muted | in the group Muted; never 600, never gold; the heading says "1 unread" in `--muted` |
| settled | in the group Settled, otherwise a row like any other |
| locked | nowhere but behind "Locked chats"; there a lock beside the name of the open chat |
| kept from agents | a crossed robot beside the name of the open chat, also when its whole network is; the list doesn't show it |

✓ "Muted, 1 unread" in grey
✗ a gold pill on a muted chat

## Signs and buttons

- Signs are the `DRAWINGS` in `app/ui/app.js`: lines on a grid of 16, 1.3 wide,
  round ends, not filled; only play is, as everywhere. No emoji as a sign.
- A button with only a sign is 28 high and has an `aria-label`, which is its hint too.
- At most one button in the window is filled blue. Others have a `--line`.
- Nothing is smaller than 24 × 24 to hit, whatever it looks like: a cross of 18 has an
  edge of 3 around it that nobody sees. Between two rows no point is dead.
- The keyboard's place shows as a ring of 2, inside the edge, where nothing that scrolls
  can cut it off. It is `--accent`; what has a colour of its own names another with
  `--ring`, with 3 to 1 on it. On a blue button it lies 2 further in: white at the edge
  would by day only look like a smaller button. A picture has a frame of 3 on it, a line
  of a menu its ground. One rule at the top of `app/ui/style.css` draws it for everything.

✓ four signs of one width and size
✗ 📌 next to a line drawing

### Under the pointer

Whatever can be clicked says so before the click, in two ways at once: the pointer is
the hand, and the thing itself stands out (the owner's decision, 2026-12-30; T3 Code
does it, WhatsApp doesn't). It is there in the same frame, without a fade, and nothing
moves or grows.

| Part | Under the pointer |
|---|---|
| row, heading of a group, Settings, button with a `--line`, Voice | its ground is `--hover`, its words `--text` |
| button with only a sign, words at the end of a row | `--chip`, the sign `--text` |
| blue button, a switch that is on | `--me-over` |
| switch that is off | 14 % of `--text` on `--edge` |
| line of a menu, an emoji to pick | 9 % of `--text` |
| reaction | 10 % of `--text` on its own ground |
| quote, a word that was put right, Undo in a notice | 8, 14 and 16 % of the ink it stands in |
| link in a text | 12 % of its own ink, and the line below it in full |
| card above a text with a link | 6 % of its own ink |
| answer of a poll, View votes | 7 and 8 % of its own ink |
| words that are a button | underlined; if they already are, `--accent` or without their grey |
| wave of a voice message | what wasn't heard yet is 45 % nearer to the ink |
| map | 8 % of `--text` over it |
| video, sign for the text in a picture | the ground of the triangle or the sign is black at 75 % instead of 55 |

- Three have a pointer of their own: a picture the magnifier, a video the arrow with the
  hand over its triangle alone, and a button that can't be used the arrow. That one
  doesn't stand out either. Where you write or select text it stays the text pointer.
- One rule at the top of `app/ui/style.css` sets the hand. A button's own rule says
  nothing about the pointer, but it has a `:hover`. `app/tests/pointer.mjs` looks at
  every view for something that lacks either.

✓ a hand, and the row gets a ground
✗ an arrow over a button; a hand over something that stays as it is

### Pressed

- The answer comes with the press, not when you let go: a button gives way to 97 %
  (`--press`) in the same frame and comes back in `--quick`. A row, a heading and Settings
  get `--active` instead, and pictures stay as they are: what is large would jump.
- It doesn't shrink away from under the pointer: a click on its very edge counts.
- The words of the window can't be selected by a hand that slips. What people wrote,
  what is in a field and what went wrong can.

✓ a button that gives way under the finger
✗ a button that looks the same until its work is done

### Hints

- What is only a sign says what it does and its key, once the pointer has rested on it for
  600 ms; the next one, within 400 ms, at once. Also when the keyboard gets there. It goes
  with a press, a key or the wheel, and a click never lands on it.
- It repeats nothing that can be read already: no hint for a button with words, unless it
  adds something or its words are cut off.
- `aria-label` is enough, or a `title` where there is more to say; `app/ui/hints.js` shows
  both in the app's own look. The system's hint, late and in its own, never comes.

✓ "Filter ⇧⌘F" above the sign
✗ "Settle" over a button that says Settle

### Menus

- A menu opens with the press. Press, move to a line and let go chooses it, as in macOS;
  a click opens it and a second one closes it.
- One line is on, never two: the pointer and the arrow keys move the same one.

### What news moves

- Something can come in between your look and your click. A press within 300 ms of rows
  moving under a pointer that rests is for the chat that stood there. Whoever has moved
  the pointer since, or waited, gets the one that is there now.
- What you are about to use stays: Undo while the pointer is on it, the numbers while ⌘ is
  held, the place you read at while messages come below.

`app/tests/feel.mjs` looks at every view for something that is too small, only a sign
without a hint, without a ring, without an answer to a press, or that fades, and tries out
the rest.

## Motion

Something moves only as the answer to a click, to show where a thing went: a
button that comes back from a press in `--quick`, a row that leaves in `--leave`.
Opening a chat has no effect, and grounds and colours change at once.
With reduced motion all of them are 0 and nothing gives way (`tokens.css` does that).

One thing else moves: the end of a chat, when something comes there, so that what you were
reading doesn't jump away. Everything is in its place at once, and the chat glides there
from where you saw it, 120 to 200 ms (`--glide`; `app/ui/glide.js`,
[why](research/2027-01-01-send-motion.md)). What you sent is there as a whole in the first
picture, over the field you wrote it in; what others write comes from below the field and
never covers it. The dots of who is typing come the same way, and stay below what you send. Nothing waits for that, whoever scrolls ends it, and many at once, or old
ones, stand there without it.

One thing moves by itself, because it stands for something that is going on: the three
dots while somebody is typing. They stand still with reduced motion.

✓ a settled row slides out, the rows below close up
✓ ↩, and the message goes up from the field while the chat makes room for it
✗ a message you have to wait for because it is still moving
✗ messages that fade in, a badge that pulses, a ground that comes slowly

## Words

The app speaks English: short sentences, no exclamation marks, no "please" or
"sorry". It says what is, and after an error what to do. A button is named for what
it does, and the message after it uses the same word. Words from the inside
(bridge, Matrix, sync token) stay inside.

**What shows by itself needs a reason, and then few words** (the owner's decision,
2027-01-01: "as short and as clear as possible, else they mean nothing at all"). That
goes for bars, notices, cards, dialogs, errors, hints and what a list says when it is empty:

1. Try to leave it out. It may stay if you have to do or decide something, or if something
   you did failed. What Corvy has just done for itself, or will do, is no message. If it did
   what you asked, you see that it did.
2. One short sentence: what it means for you. What you can do is in it or on the button.
   "Try again" only where that helps and harms nobody.
3. Never leave out what would do harm unsaid: not sent, maybe not sent, logged out,
   messages missing, the disk full, another program that wants to send messages as you. For
   the last one, all that it could do stands there.
4. The reason a computer gives ("os error 61") goes into the hint and into
   `~/Library/Logs/local-inbox/window.log`, for whoever looks for it.
5. Show a picture of it to somebody who knows nothing about it and ask: "What does this tell
   you, and what would you do?" If the answer is off, write it anew or delete it.

Every sentence of the window stands in [`app/ui/words.js`](../app/ui/words.js), with when it
shows and what you can do then. Rust gives the window a word (`says.rs`), not a sentence.
`app/tests/words.mjs` fails if one stands anywhere else, if it is longer than 90 characters
(a question 270), or if nobody uses it.

| ✓ | ✗ |
|---|---|
| Nothing found. | Oops! No results 😕 |
| Settle, then "Settled" | Settle, then "Chat archived successfully!" |
| No chats yet. [Connect an account] | Welcome to Corvy! Let's get you started |
| nothing: it works | The app has taken over. A copy of your chats stays until 15 January. |
| Not sent. [Try again] [Delete] | Not sent. Corvy's server refused it (os error 61). |
| Snoozed until tomorrow 09:00 | Snoozed until 2026-12-29T09:00+01:00 |

## Trying something out

`node design/app/shoot.mjs OUT.png [LOOK.css]` takes a picture of the real app with
made-up chats, with another stylesheet on top if you like. `python3 design/guide/build.py` builds the page
with the examples. Names, pictures and messages in here are made up; keep it so,
the repository is public.
