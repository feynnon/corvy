# Plan

Started 2026-12-14. Updated as parts land.

## Goal

One local inbox for every message, with a window for people and an MCP server
for agents. Everything runs on one Mac; nothing goes through a third-party
cloud (that is why Beeper is out: its login and sync go through Beeper's
servers).

Priority (2026-12-28): the messages lying on this Mac for agents to read is
what matters; the window stays thin.

Left out (2026-12-28): LinkedIn (sessions end without notice, account risk) and
TK (a new SMS code for every login). Telegram isn't connected either, see
`research/2026-12-28-telegram.md`. The LinkedIn and Telegram bridges can still
be installed by hand.

## Phases

### 1. Core: server, first two bridges, MCP
- [x] Tuwunel built from its release tag (no macOS binaries upstream), with the
      Linux-only and third-party features left out.
- [x] mautrix-linkedin and mautrix-whatsapp built from their release tags
      with pure-Go Olm (`goolm`), because the upstream macOS binaries need
      libolm, which Homebrew dropped.
- [x] launchd agents, localhost only, one owner account, double puppeting.
- [x] `inbox index`: syncs the owner's rooms into a local SQLite index (FTS5).
- [x] `inbox mcp`: MCP server (list chats, read a chat, search; since 2026-12-28 also
      `set_workspace`, still no sending).
- [x] `inbox login`: native login window (LinkedIn web login, WhatsApp QR) over the bridges' provisioning API.
- [x] Login window hardened (2026-12-25): paste works (Edit menu), popups open,
      a login the bridge has forgotten (30 minutes) is started again, a second
      page when the first one doesn't send every header. Test: `tests/login-window.py`.
- [x] Contacts and what is known about a chat, for agents, over MCP and on the
      command line (2026-12-29).
- [x] Smoke test: message → Tuwunel → index → MCP `search`.
- [x] End to end (2026-12-28): an agent reads real WhatsApp messages over MCP.
- [x] A macOS notification when a login has ended, and `status` no longer calls it
      connected (the bridges keep listing it, see
      `research/2026-12-28-session-lifetimes.md`).

### 2. The app
- [x] Four design directions drawn; A (three panes) recommended. The app stays with A.
- [x] Tauri app (`app/`) in direction A on the same index: views (all, needs
      reply, unread, official mail), networks, chat list, chat view, search
      with highlighted hits, live updates from the indexer, connect buttons.
- [x] Replies and read markers (the app only; agents can't send).
- [x] "Agents may read" per chat and per network (`agent-access.json`); the MCP
      server leaves those chats out of every answer.
- [x] Pictures inline (the app's own `media://` protocol); other files are saved
      to Downloads, marked as downloaded, and shown in the Finder.
- [x] The app says how a login ended.
- [x] Files sent from the app: dragged in, pasted or picked, without the place (2026-12-29).
- [x] The window draws at once and doesn't wait for the bridges (before, slow
      bridges left it empty). Test in the real window: `app/tests/window.sh`.
- [x] Settings on one page, and all of them on the command line, for agents too
      (2026-12-29, `research/2026-12-29-settings.md`).

### 2b. For everyone else's Mac (2026-12-28)
- [x] One app with everything in it, for Apple silicon and Intel; no compiler, no
      terminal. First screen: connect a network, the Mac is set up on the way.
- [x] Built by GitHub, tried there on fresh Macs with macOS 15 and 26: install, set
      up, login window, upgrade, uninstall without a trace.
- [x] Updates from within the app, once a day, can be turned off.
- [ ] First release: Developer ID, notarised, `brew install --cask feynnon/tap/corvy`.
- [ ] Homebrew's own collection: asks for 75 stars, 225 if the author submits it
      (`research/2026-12-28-install.md`).

### 3. More chats
- [x] WhatsApp connected; people show with the names from your own contacts.
      Channels, status updates and Meta's bot stay out.
- [x] Signal connected (2026-12-28).
- [ ] Messenger, Instagram, Slack: installed, each needs a login.
- [x] Voice messages are transcribed on this Mac (2026-12-28, with Sokki). Old ones
      whose sound the phone no longer has can't be: WhatsApp doesn't deliver them.
- [x] Transcripts are made readable (`sokki cleanup`, needs a Sokki that has it),
      and voice messages play in the chat (2026-12-28).
- [x] Words put right in a transcript are marked and can be taken back; Claude can
      check for misheard words, off by default (2026-12-28).
- [x] Pictures of chats and people, and previews that say "Photo" with a camera and
      who sent it (2026-12-28).
- [x] `inbox note` / `inbox notes`: programs write to the user in their own Signal
      chat, and read what the user answers there (2026-12-28).
- [x] Workspaces Work and Private (2026-12-28): Slack is work, the rest private;
      a local model sorts exceptions, the app has a review for them. Numbers:
      `research/2026-12-28-sorting-chats.md`.
- [x] Spaces of your own beside Work and Private, and one filter for spaces, networks
      and what is unread (2026-12-29).

### 4. Official mail
- [ ] BA (Bundesagentur für Arbeit): Postfach via login with a stored TOTP secret.
- [ ] ELSTER: ElsterDatenabholung via ERiC (macOS build of ERiC).
- [ ] Gmail (one private account), read via the Gmail API with a local OAuth client.
      Private by default; single senders or threads become work the same way chats do.

Each connector is a small Go bridge on mautrix-go `bridgev2`, so it shows up as
chats in the same inbox and the same MCP.

## Open questions
- Name: see the proposals in the project thread.
- Whether to send push notifications, and through what (local only).
