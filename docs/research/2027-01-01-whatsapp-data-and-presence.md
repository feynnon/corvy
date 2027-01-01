# What WhatsApp gives a linked device, and whether Corvy could show who is online

Date: 2027-01-01. Questions: how does a message get to Corvy, what can be had from WhatsApp and Signal at all, and can
Corvy show "online", "last seen" and "typing"? Read: the bridges and whatsmeow in exactly the versions of `versions.env`
(mautrix-whatsapp and mautrix-signal v0.2612.0, whatsmeow `64f1e9c15737`, mautrix-go v0.34.0), Corvy's own code, the
help pages of WhatsApp and Signal, issues and release notes. Nothing was sent to WhatsApp or asked of it.

**Result**

- **Nothing is read from a screen.** Corvy is a linked device, like WhatsApp Web, with keys of its own on the Mac.
- **Online, last seen and typing are only told to a device that says it is online itself.** The bridge says "offline"
  each time it connects, so today not even "typing" arrives, though the bridge would pass it on.
- **"Typing" should work with the bridge unchanged**, through an endpoint that came on 2026-12-11. Whether WhatsApp wants
  more for it than being online has to be tried with a real account.
- **"Online" and "last seen" need a change in the bridge** and in its library.
- **The price of all three:** the user appears online, and their phone gets no notifications as long.

## How a message gets here

1. The sender's phone encrypts it once for every device of the receiver
   ([Meta](https://engineering.fb.com/2021/07/14/security/whatsapp-multi-device/)).
2. WhatsApp's server passes it on. What can't be delivered stays there encrypted for up to 30 days. It sees who writes to
   whom and when, not what ([privacy policy](https://www.whatsapp.com/legal/privacy-policy-eea)).
3. The bridge on the Mac opens it with the keys in its own database, and from there on it is plain text:
   server, index, window, agents ([architecture](../architecture.md)).

The phone may be off. After 14 days without WhatsApp on it, all linked devices are logged out
([help](https://faq.whatsapp.com/378279804439436), [session lifetimes](2026-12-28-session-lifetimes.md)).

**Why no official way:**

| | Why it doesn't fit |
|---|---|
| [Business platform](https://developers.facebook.com/docs/whatsapp/embedded-signup/custom-flows/onboarding-business-app-users) | for businesses; keeping one's number needs the Business app and a provider; no groups |
| [Interoperability under the DMA](https://developers.facebook.com/m/messaging-interoperability/) | for other messengers, after a contract with Meta; a new identity, not the chats one has |
| [Third-party agents](https://faq.whatsapp.com/1217634902127718) | being rolled out; each has a chat of its own and doesn't see the others |

**Risk of a ban:** WhatsApp says an account "may be temporarily or permanently banned if you link to an unofficial
WhatsApp app" ([help](https://faq.whatsapp.com/378279804439436)). The bridge's authors say that it alone shouldn't cause
one, other suspicious behaviour makes it likelier ([docs](https://docs.mau.fi/bridges/go/whatsapp/authentication.html)).
In 2025 some people got warnings without writing in bulk ([whatsmeow #810](https://github.com/tulir/whatsmeow/issues/810)).
No reports for 2026 were found, and no numbers anywhere.

## What there is: WhatsApp

Files, stickers, locations and the other kinds of message are in [every kind of message](2026-12-29-kinds.md), ticks in
the note on sent, delivered and read. "–" means nothing to do.

| What | WhatsApp | Bridge | Corvy | To do |
|---|---|---|---|---|
| Messages, replies, reactions, edits, deletions, voice messages, new files | yes | yes | yes | – |
| Messages from before linking | about a year if asked, 3 months if not; not every chat is complete ([help](https://faq.whatsapp.com/653480766448040)) | yes | asks for the year, up to 5,000 a chat | – |
| Old files | no, see below | no | says what is missing | can't be done |
| Votes in a poll | yes, old ones too | new ones; old ones only while the history is copied, and only with `extev_polls: true` (`convertHistorySyncPollVotes`), which is off: none came | new ones, since this note; an old poll says that its votes are on the phone | – |
| Link previews | yes | yes (`com.beeper.linkpreviews`) | yes, since this note | – |
| View once | not to web-class devices since November 2026 ([Baileys #2930](https://github.com/WhiskeySockets/Baileys/issues/2930)) | a line | a line | can't be done |
| Disappearing messages | yes | deletes them in time | they go; the timer isn't shown | show the timer |
| Live location | only the start | only the start | only the start | can't be done |
| Pinned messages | yes | a notice | a notice | show them at the top |
| Starred messages | yes | no | no | change the bridge |
| Drafts | not among what is synced (`appstate/keys.go`) | no | its own only | can't be done |
| Muted chats | yes | yes | yes | – |
| Pinned chats, marked as unread | yes | yes | no, pins of its own | read them |
| Archived chats | yes | off (`archive_tag`) | no | a setting and some code |
| **Chats locked with a code** | yes, with a mark (`lock`) | the chat, **not the mark** | since this note it can lock chats itself; one locked on the phone is **like any other, for agents too** | pass the mark on from a start program of our own |
| Restricted chats | phone only ([help](https://faq.whatsapp.com/715385484388016)) | a notice | a notice | can't be done |
| Names, profile pictures | yes, if visible | yes | yes | – |
| About text, a business's address and hours | yes (`GetUserInfo`, `GetBusinessProfile`) | no | no | change the bridge |
| Group members | yes | yes | yes | – |
| Group description, admins | yes | yes | yes, since this note | – |
| Communities | yes | yes | their groups and comments | – |
| Channels | yes | yes | left out on purpose (`is_feed`) | – |
| Status | yes | off in our config | no | a setting and a view |
| Incoming call | yes | a notice | a notice | – |
| List of calls | there is a sync for it (`call_log`) | no; whatsmeow doesn't read it | no | change both |
| Answering, calling | whatsmeow can only reject | no | no | can't be done |
| Typing | only while online | yes | no | see below |
| Online, last seen | only while online, and if asked for that person | no | no | see below |

What locked chats do was read in the source, not tried.

**Old files:** since about 2026-09-29 the phone uploads them again under a key that reaches nobody; the official
WhatsApp Web fails on the same pictures
([whatsmeow discussion 1275](https://github.com/tulir/whatsmeow/discussions/1275)). So it isn't for the bridge to mend.

## What there is: Signal

Messages, reactions, edits, deletions, files, stickers and polls (without the votes) as above; files only from about the last 45 days
before linking; calls as notices; members of groups and who runs them.

- **Typing arrives without any side effect**, if both sides have it turned on
  ([help](https://support.signal.org/hc/articles/360020798451-Typing-Indicators)). The bridge passes it on
  (`handlesignal.go`), Corvy doesn't read it.
- Nothing like "online" or "last seen" was found in the bridge.

## Online, last seen, typing

**What it takes**

- whatsmeow on typing: "WhatsApp won't send you these updates unless you mark yourself as online"
  ([source](https://github.com/tulir/whatsmeow/blob/64f1e9c15737/types/events/events.go#L481)). The bridge sends
  `PresenceUnavailable` at every connect
  ([source](https://github.com/mautrix/whatsapp/blob/v0.2612.0/pkg/connector/handlewhatsapp.go#L173)).
- Online and last seen also need `SubscribePresence` for that person, anew after each connect. The bridge never calls it
  and drops `events.Presence`; its library has no event for it. The
  [roadmap](https://github.com/mautrix/whatsapp/blob/v0.2612.0/ROADMAP.md) lists it as open; its author wrote "very low
  priority" in 2023 ([#640](https://github.com/mautrix/whatsapp/issues/640)) and "no plans" in 2024
  ([#522](https://github.com/mautrix/whatsapp/issues/522)).
- **The way in without a change:** `POST /_matrix/provision/v3/viewing_chat/{room}`
  ([source](https://github.com/mautrix/go/blob/v0.34.0/bridgev2/matrix/provisioning.go#L179)). The WhatsApp bridge turns
  it into "online" while a chat is open. It ends after a minute unless repeated, or at once with `DELETE`. Opening a chat
  this way also makes the bridge ask for that chat's details again, at most every 5 minutes.
- **Not settled:** Baileys says typing too is only sent for chats one asked for
  ([docs](https://baileys.wiki/features/presence.md)). If so, the endpoint alone isn't enough.

**What it costs**

- Others see the user online, as with WhatsApp Web open.
- "WhatsApp treats it like an open desktop app and sends no push notifications to your phone"
  ([Baileys](https://baileys.wiki/features/presence.md)). Beeper had to mend this in December 2026
  ([4.3.386](https://www.beeper.com/changelog/desktop/4.3.386)).
- Who hides their own last seen or online doesn't see that of others
  ([help](https://faq.whatsapp.com/3307102709559968)).
- No source ties asking for many people to bans, but collecting in bulk is forbidden
  ([help](https://faq.whatsapp.com/1848531392146538)). Ask only for the chat that is open.

**What others do:** Beeper shows typing for WhatsApp, shows the user online when a chat is opened, and has an incognito mode against it
([4.3.446](https://www.beeper.com/changelog/desktop/4.3.446),
[4.69.0](https://www.beeper.com/changelog/android/4.69.0)). Nothing about online or last seen was found there.

**Ways, in the order recommended**

1. Signal's typing: small, no side effects.
2. WhatsApp's typing through `viewing_chat`: small, if being online is enough. Off at first, one setting that says what
   it costs, and only while the window is in front with a WhatsApp chat open.
3. Online and last seen: propose to mautrix that the same moment also asks for the person in the open chat and passes
   the answer on.
4. A patched bridge: only if they decline. It breaks the rule that upstream parts run unchanged, at every release.
5. A program of our own as another linked device: no. Same side effects, a second login and a second set of keys.

Without side effects there is only a substitute, "last active here", from the last message, reaction or read mark.

## What was tried

With a server of its own (Tuwunel v2.1.1), the real bridge library and a made-up network with made-up people:

| | |
|---|---|
| typing starts or stops → in the owner's `/sync` as `m.typing` | 0.01 s |
| `viewing_chat` answers and reaches the network's side | 1 to 6 ms |
| `DELETE` ends it | at once |
| nothing more is said | ends after 60 s |
| said again after 40 s | still on after 80 s |
| a bridge sets a person online or offline → in the owner's `/sync` as `m.presence` | yes |

Corvy's own sync leaves presence out (`FILTER` in `sync.rs`) and doesn't read `m.typing`. Everything else here was only
read. Open until somebody tries it with a real account: whether typing arrives that way, and how soon the phone gets
notifications again.
