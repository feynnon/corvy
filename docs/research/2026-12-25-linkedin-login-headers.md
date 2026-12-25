# What LinkedIn's pages send after login

Date: 2026-12-25. Chrome, signed in, new tab. Header names only; no values
were read or kept.

## Task

The LinkedIn bridge (mautrix-linkedin v0.2611.0) finishes a login only when it
gets, besides the cookies, the request headers `X-LI-Track` and
`X-LI-Page-Instance`, collected on `/feed/`. Which pages send them?

## Result

| Page | Requests with both headers | Side effect |
|---|---|---|
| `/feed/` | none from the page itself; 26 from a hidden same-origin frame, `/preload/` | none |
| `/mynetwork/`, `/jobs/` | none from the page itself | none |
| `/groups/` | yes, from the page itself | none seen |
| `/messaging/` | yes, from the page itself | opens the newest conversation |

- The login window must hook requests in frames too (it does:
  `forMainFrameOnly: false`).
- If the headers haven't arrived 12 s after the feed, the window loads
  `/groups/`. Not `/messaging/`, which opens a conversation.
- The bridge forgets a login that takes longer than 30 minutes and answers 404
  to the cookies. `inbox login` then starts a new one and hands them over.

## Sources

- `pkg/connector/login.go` in github.com/mautrix/linkedin at v0.2611.0
- `bridgev2/matrix/provisioninglogin.go` in mautrix-go v0.33.0
- The browser's resource timing on the pages above
