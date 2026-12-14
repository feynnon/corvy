# Plan

Started 2026-12-14. Updated as parts land.

## Goal

One local inbox for every message, with a window for people and an MCP server
for agents. Everything runs on one Mac; nothing goes through a third-party
cloud (that is why Beeper is out: its login and sync go through Beeper's
servers).

## Phases

### 1. Core: server, first two bridges, MCP
- [x] Tuwunel built from the `v2.1.0` tag (no macOS binaries upstream), with the
      Linux-only and third-party features left out.
- [x] mautrix-linkedin and mautrix-whatsapp built from their `v0.2611.0` tags
      with pure-Go Olm (`goolm`), because the upstream macOS binaries need
      libolm, which Homebrew dropped.
- [x] launchd agents, localhost only, one owner account, double puppeting.
- [x] `inbox index`: syncs the owner's rooms into a local SQLite index (FTS5).
- [x] `inbox mcp`: read-only MCP server (list chats, read a chat, search).
- [x] `inbox login`: native login window (LinkedIn web login, WhatsApp QR) over the bridges' provisioning API.
- [x] Smoke test: message → Tuwunel → index → MCP `search`.
- [ ] End to end: an agent reads a real LinkedIn message (needs the LinkedIn login).

### 2. The app
- [ ] Four design directions, one picked.
- [ ] Tauri app on the same index: chat list, chat view, search, account
      logins (LinkedIn via an in-app login window, WhatsApp via QR).
- [ ] Sending replies (the app only; MCP stays read-only).

### 3. Official mail
- [ ] BA (Bundesagentur für Arbeit): Postfach via login with a stored TOTP secret.
- [ ] ELSTER: ElsterDatenabholung via ERiC (macOS build of ERiC).
- [ ] TK: check whether "Meine TK" offers TOTP first.
- [ ] Gmail (one private account), read via the Gmail API with a local OAuth client.
- [ ] Signal, Telegram, Messenger/Instagram bridges.

Each connector is a small Go bridge on mautrix-go `bridgev2`, so it shows up as
chats in the same inbox and the same MCP.

## Open questions
- Name: see the proposals in the project thread.
- Whether to send push notifications, and through what (local only).
