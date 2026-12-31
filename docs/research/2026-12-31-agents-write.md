# When an agent writes for you: what the networks allow, and what the parts we build on do

Date: 2026-12-31. Task: agents can read the chats, and now they shall be able to write in them, through the same queue
as the window. What do WhatsApp and Signal say about it, how do accounts get blocked, what happens in the bridges and in
the server when something is sent, and what can Corvy promise? Read: the terms on the day above, Tuwunel and the bridges
in the versions of `versions.env`. Nothing was sent. Not legal advice.

**Result:** a message the user has read and sent is like one typed by hand. A message nobody has read is
"auto-messaging", which both networks forbid. The safe way is that an agent lays a message down and the user sends it.
Four things follow from the source:

- **Where something is unread, nothing goes out without the user.** Each message sent marks all before it as read, at
  the other side too.
- **An unsure message goes again only with the login it first went out with.** The server knows its numbers per device.
- **Who wrote a message can be kept in the message itself.** The bridges don't pass it on.
- **A click protects from mistakes, not from a program that is out to get around Corvy.** It runs as the same user.

## What the networks say

| | Words | |
|---|---|---|
| WhatsApp, terms for the EEA, in force since 17 August 2026 | not "directly, indirectly, through automated or other means" to use the service in ways that aren't allowed; "disabling or suspending your account" | (1) |
| WhatsApp, messaging guidelines, 23 September 2026 | against "unofficial clients, bulk messaging, auto-messaging, auto-dialing, or automation to harm WhatsApp or our users", and "repeated unwanted contact" | (2) |
| WhatsApp, help | not intended "for bulk or automated messaging, both of which have always been a violation of our Terms of Service" | (3) |
| WhatsApp, help | an account may be banned "if you link to an unofficial WhatsApp app or website" | (4) |
| Signal, terms | no "illegal or impermissible communications such as bulk messaging, auto-messaging, and auto-dialing" | (5) |

The fourth line is about every bridge, with or without agents. Signal's terms don't mention other programs.

**Does the other side have to know?** The EU's rules on AI bind who makes the system, not a private person who uses it.
The Commission's guidelines leave out what was "properly reviewed and sent by humans as the main interlocutors" (6,
point 30). An agent that writes by itself has to say that it is one, and for whom (point 31).

## How accounts get blocked

- **Signal** looks at behaviour, not at words, which it can't see: "When accounts are repeatedly reported as spam or
  network traffic appears to be automated", the account has to prove that a person is there (7). Its server lets through
  60 messages at once and then one a second (8); whether that is per recipient we didn't find out.
- **WhatsApp** names reports by users and automatic checks (2). It gives no numbers.
- **From projects that use the same way in** come only single reports, none of them confirmed by who maintains the
  library: first messages to people who don't have you in their contacts, the same words to many, being blocked or
  reported. Error 463 stops new chats and leaves those that exist alone (9, 10). Limits like "8 to 15 a minute" go
  around without a source.

So Corvy's own limits are our choice, not theirs: only chats that exist, few drafts at a time, no button that sends all.

## A message sent marks everything before it as read

The bridges for WhatsApp, Signal and Meta declare `ImplicitReadReceipts: true` (`pkg/connector/capabilities.go` in
each): before a message goes out, the bridge marks what came before it as read (`bridgev2/portal.go` in mautrix-go).
Tuwunel sets the chat's unread count back when its owner writes (`rooms/timeline/append.rs`). For someone who types that
is right: they have seen the chat. A message of an agent would tell the others that the user has read what they never
saw, and would take the mark away from the user, too.

## The same number, only with the same login

What was found about numbers (transaction ids) [on 30 December](2026-12-30-instant-send.md) holds, with one limit:

- The key is user, **device**, number, room and kind of event (`check_existing_txnid` in `src/api/client/send.rs`). A
  new login gets a new device. From then on the server doesn't know the old numbers, and the same message would go
  twice.
- How long are they kept? The column has a `ttl` of 21 days, but it is compacted the universal way (`RANDOM_SMALL` in
  `descriptor.rs`), and there RocksDB only writes old files anew; it deletes them just with FIFO (11). So numbers stay
  for good. Removing a device leaves them, too (`remove_device_locked`).

Tried on the same day with Tuwunel 2.1.1 (`the_real_server_has_each_number_once` in `crates/inbox/tests/sending.rs`,
which wants to know where Tuwunel is): the same number again gets the same event, also after the server was killed; with
another login it is a new message.

## Who wrote it

What a message carries beside its text stays on the user's own server. The bridges for WhatsApp and Signal build theirs
from the fields they know (`from-matrix.go`), so an own field like `org.corvy.by` isn't passed on. It is still there
when the index is made anew. Read in the source; to be tried with "Note to Self".

## Taken by the server isn't delivered

A message counts as sent once the user's own server has it. The network can still refuse it, some moments later. Then
the bridge writes a notice into the chat, "⚠️ Your message was not bridged", or "may not have been", with the reason, as
an answer to that message (`ToNoticeEvent` in mautrix-go), and the window shows it. An agent has to hear of it, too:
what it asks about later can turn from sent into refused.

The bridge for WhatsApp has words of its own for four codes (`pkg/connector/errors.go`): 403, no permission; 463, no new
contacts for now; 421 and 479, rejected. All others become "WhatsApp returned an error".

One case is new: a **restricted chat**, "which WhatsApp only shows on your phone" (12). What comes in there reaches the
bridge as a notice without words, and the index knows it (`bridged.rs`). What WhatsApp answers when something is sent
there isn't in the source of the bridge, and we didn't try it. If it is an error, whichever, it ends in the notice
above; if WhatsApp says nothing, nobody here would know.

## How other programs do it

Read on their public pages, nothing was installed. Whoever writes **as the user** nearly always asks first; an agent
with a name of its own may often answer directly. Over WhatsApp and Signal Corvy uses the account of the user, so there
an agent always writes as them.

| How the text gets into the chat | Who does it | |
|---|---|---|
| **A draft in the conversation**, seen by its owner alone | Superhuman "Auto Draft", AgentMsgr "Only you see this draft", Copilot in Teams if not everybody may see the answer | (13, 14, 15) |
| **A card where the agent was asked**, with recipient, text and Send | Gemini for WhatsApp on Android, Leverage | (16, 17) |
| **One list** of what waits for a person | CircleChat "Needs you", Leverage | (18, 17) |
| **The agent writes as itself**, with its own name | nmbr, Ando; OpenClaw advises a phone number of its own | (19, 20, 21) |
| **At once, as the user** | Beeper, for an answer asked for with @ChatGPT | (22) |

Beeper is the closest to Corvy: chats of many networks, and an MCP server with `send_message`. Sending is allowed for a
whole connection ("Allow sensitive actions"); asking before each message is left to the program the agent runs in (23).

Worth taking over:

- No answer is a no: CircleChat stops after ten minutes, nmbr says the same (18, 19).
- A draft that the user edits is theirs from then on, and the agent leaves it alone (13).
- A notification has the button only if the whole request fits into it (24).
- Three steps for each chat: off, reads, reads and speaks. And a question first, if a text seems to come from another
  chat (19).

We found no program that sends after a countdown.

## What Corvy can't promise

An agent that may run commands on the Mac is the same user as the window. It can read the server's token in the config
folder, write to the queue's file, or press the button with the rights for accessibility.

**So a program of the user's gets a key, not a check of its signature.** We wanted to look at who started the door, as
macOS does it for the camera (`codesign -d -r- +PID`). Tried on 31 December 2026, it doesn't hold: a shell opened the
pipe, had the door started a second later, and the process that started it had become `/bin/sleep` by `exec`. The door
saw a parent with a valid signature of Apple's and read what the shell wrote. A socket doesn't help: the kernel looks up
the other side's audit token when it is asked for, not when it connected [25]. And a program that is what it says can
still be handed somebody else's settings. A key, given once by a click in the window, says who may do what, prevents
mistakes, and works for programs people build themselves. It promises no more than that.

### What a real lock would need

A project of its own, all of it together, since each part alone only moves the hole:

- **Nothing to pick up.** The server's token and the keys go from files into the keychain, the one with access groups.
  That needs entitlements that a provisioning profile allows, and a program packed like an app [26], so a Corvy built
  from source can't have it. The databases of the server and the bridges are the user's files as well, with the logins
  in them. As these parts run unchanged, they would have to run as another user of the Mac, and setting Corvy up would
  ask for an administrator's password.
- **A click nobody can fake.** An agent with the rights for accessibility presses any button. Giving a key would take
  Touch ID or the password.
- **A line that knows its other end.** XPC can demand a signature of the other side (macOS 12) [27]; a pipe can't. Both
  programs with the hardened runtime, so that nobody loads code into them.
- **Another end that can't be steered.** The program that holds the key keeps its own settings and pairings in the
  keychain too, and takes no other folder for them.

What is left is the order of things: chat text is data; an incoming message never makes anything go out; the window
draws what will be sent from the exact words that will be sent; and if they change, the click before doesn't count.

## Sources

Read on 31 December 2026.

1. [WhatsApp, terms of service for the EEA](https://www.whatsapp.com/legal/terms-of-service-eea)
2. [WhatsApp, messaging guidelines](https://www.whatsapp.com/legal/messaging-guidelines?lang=en)
3. [WhatsApp help, unauthorized use of automated or bulk messaging](https://faq.whatsapp.com/5957850900902049)
4. [WhatsApp help, unofficial apps](https://faq.whatsapp.com/378279804439436)
5. [Signal, terms and privacy policy](https://signal.org/legal/)
6. [European Commission, guidelines on Article 50 of the AI Act,
   C/2026/6005](https://eur-lex.europa.eu/eli/C/2026/6005/oj)
7. [Signal, Keeping spam off Signal, 1 November 2021](https://signal.org/blog/keeping-spam-off-signal/)
8. [Signal-Server,
   `RateLimiters.java`](https://github.com/signalapp/Signal-Server/blob/main/service/src/main/java/org/whispersystems/textsecuregcm/limits/RateLimiters.java)
9. [Baileys, issue 2707](https://github.com/WhiskeySockets/Baileys/issues/2707)
10. [whatsapp-mcp, pull request 22](https://github.com/charlesbaynham/whatsapp-mcp/pull/22): one account
11. RocksDB, `include/rocksdb/advanced_options.h`, on `ttl`: "FIFO: Files with all keys older than TTL will be deleted"
12. The notice in the bridge for WhatsApp, `pkg/connector/events.go`: "This message is in a restricted chat, which
    WhatsApp only shows on your phone." It points to [WhatsApp's help](https://faq.whatsapp.com/715385484388016)
13. [Superhuman, Auto Drafts](https://help.superhuman.com/hc/en-us/articles/46005658551053)
14. [AgentMsgr, sharing an answer](https://agentmsgr.com/teams/guide/share-an-answer/)
15. [Microsoft, Copilot in Teams group chats](https://support.microsoft.com/en-us/teams/chat-channels/how-to-use-microsoft-365-copilot-in-teams-group-chats)
16. [iGeeksBlog, a test of Gemini with WhatsApp](https://www.igeeksblog.com/how-i-use-whatsapp-with-gemini-to-send-messages/)
17. [Leverage](https://leverage.computer/) and its [rules for tools](https://leverage.computer/governance/)
18. [CircleChat](https://github.com/tashfeenahmed/circlechat)
19. [nmbr, agents in chats with friends](https://nmbr.ai/blog/add-your-ai-agent-to-chats-with-friends/)
20. [Ando, how agents work](https://docs.ando.so/docs/how-agents-work)
21. [OpenClaw, WhatsApp](https://docs.openclaw.ai/channels/whatsapp)
22. [Beeper, AI in chats](https://help.beeper.com/en_US/beeper-plus/ai-in-beeper-chats)
23. [Beeper, MCP server](https://developers.beeper.com/desktop-api/mcp)
24. [AgentMsgr, approval cards](https://agentmsgr.com/blog/agentmsgr-approval-cards/)
25. [XNU, `uipc_usrreq.c`](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/kern/uipc_usrreq.c), on
    `LOCAL_PEERTOKEN`: it takes the peer's last process number and asks that process
26. [Apple, TN3137, On Mac keychain APIs and implementations](https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains)
27. [Apple, `xpc_connection_set_peer_code_signing_requirement`](https://developer.apple.com/documentation/xpc/xpc_connection_set_peer_code_signing_requirement(_:_:))
