# How long each login lasts

Date: 2026-12-28. Task: for every source, how local-inbox gets the messages, and how often a person has to log in or
confirm a second factor again. Web pages and the bridges' source; nothing here is measured yet, no account was connected.

| Source | How | Second factor | Has to be renewed |
|---|---|---|---|
| WhatsApp | linked device (QR) | none after the scan | when the phone was offline for more than 2 weeks |
| Signal | linked device (QR) | none after the scan | phone offline for 30 days, or the linked device inactive for 45 |
| Telegram | own client (code or QR), needs an API key | once | no expiry stated |
| LinkedIn | session cookies of a normal web login | once, at that login | no fixed term. One listing says a year for `li_at`; a community guide says "days or weeks". Ends early on a password change or a security check |
| Messenger, Instagram | session cookies | once, at that login | no term stated; Meta may ask for a captcha, phone number or new password |
| BA | headless login with password + TOTP secret from the Keychain | computed locally | only when password or factor change (not built) |
| ELSTER | ERiC with the certificate file (.pfx) and its PIN | none, the certificate replaces it | certificate valid 3 years (not built) |
| Gmail | OAuth client in Personal mode | once, at the consent | no 7-day limit in Personal mode (not built) |
| TK | SMS code for every browser session | every time | cannot run unattended; use TK's "new letter" emails through Gmail (not built) |

- History at the first login: WhatsApp asks the phone for a full sync (up to 1 year instead of 3 months, at most 5000
  messages per chat here). Signal can hand over its history when linking. The others load up to 500 messages per
  chat, LinkedIn for the 100 newest chats.
- LinkedIn sessions can end without any notice: messages just stop arriving. `inbox status` asks the bridge, but nothing
  tells the person yet. Worth building: a local notification when a login has ended.
- Risk: LinkedIn's terms forbid third-party software. WhatsApp says it bans suspicious accounts; the mautrix docs expect no
  ban from ordinary use of an established number.
- Not found: a BA rule about automated access in the terms of use. Read them in full before building the connector.

Sources: https://docs.mau.fi/bridges/go/whatsapp/authentication.html,
https://docs.mau.fi/bridges/go/signal/authentication.html, https://docs.mau.fi/bridges/go/linkedin/authentication.html,
https://docs.mau.fi/bridges/go/meta/authentication.html, https://docs.mau.fi/bridges/go/telegram/authentication.html,
https://support.signal.org/hc/en-us/articles/360007320551 (read through a search result, the page refuses automated reading),
https://etke.cc/help/bridges/mautrix-linkedin/,
https://phantombuster.com/blog/linkedin-automation/linkedin-session-cookie-disconnected/,
https://www.arbeitsagentur.de/nutzungsbedingungen, mautrix-whatsapp `example-config.yaml` (history sync), and
[official mail](2026-12-14-official-mail-connectors.md).
