# Writing to yourself on Signal

**Date:** 2026-12-28. **Question:** may a program send the user a few messages a
day through their own Note to Self, over the Signal bridge (a linked device)? How
risky is that for the account, compared with WhatsApp, and does the phone ring?

**Result**

- **Signal's terms** don't mention other clients or linked devices. They forbid
  "bulk messaging, auto-messaging, and auto-dialing", and Signal may end an
  account "anytime for any reason". A few notes to oneself are not bulk, but
  strictly read they are automatic messages.
- **In practice:** searching the web and the issues of signal-cli and
  mautrix-signal turned up no account that was closed for running as a linked
  device. What people do hit are rate limits, when sending a lot or linking again
  and again. That is what a search found, not a promise.
- **WhatsApp** has the same words on automatic messages, and also forbids apps
  that work like its own. So Signal is the safer of the two, not a safe one.
- **The block on AI agents** Signal announced in November 2026 is about
  assistants of the operating system reading the screen on phones, not about
  linked devices.
- **The phone doesn't ring.** A linked device's note to self reaches the phone as
  a copy of something the user sent. signal-cli has an extra switch
  (`--notify-self`) that sends it as a message from outside; the bridge has none.
  A script that must be noticed needs a second way to ring.
- **Tested:** `inbox note` opened the chat, and the bridge recorded the message as
  sent to Signal. Formatting (bold, italic) and long texts go through by the
  bridge's code; named links don't exist in Signal, so write addresses out.

**Sources**

- Signal, terms: https://signal.org/legal/
- WhatsApp, terms: https://www.whatsapp.com/legal/terms-of-service
- signal-cli, note to self (0.13.0): https://github.com/AsamK/signal-cli/blob/master/CHANGELOG.md
- Rate limits: https://github.com/mautrix/signal/issues/421, https://github.com/AsamK/signal-cli/issues/161
- AI agents: https://www.theregister.com/security/2026/11/20/signal-slams-door-on-prying-ai-agents-to-protect-privacy/5311466
