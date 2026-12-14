# Official-mail connectors: ELSTER, TK, BA, Gmail

Date: 2026-12-14. Read-only research: no logins, no account changes. Web facts as of this date.
Context: local-inbox will get Go connectors (mautrix-go bridgev2) that pull German official mail onto the Mac.

## 1. ELSTER via ERiC, native on macOS arm64

**Task.** Does ERiC ship for macOS (architectures, version, where to get it)? What is in `~/.local/share/eric`? Does the
Datenabholung (PostfachStatus / PostfachAnfrage / PostfachBestaetigung) work with a software certificate (.pfx)? How
would Go call ERiC? Which steps must a human do?

**Result.**

- **A macOS build exists.** The ERiC 44.3.6.0 developer handbook lists the platform directory `Darwin-universal`
  ("macOS 64-Bit", Intel 64 + ARM64). The binaries are Universal Binaries, one package for both architectures;
  `lipo` can strip it to arm64 only (handbook ch. 2.4.3, tables 3-1/3-2). The libraries are `libericapi.dylib`,
  `libotto.dylib` and so on, plus `lib<plugin>.dylib` plugins. A C++ demo comes as an Xcode project.
  - Supported macOS (44.3.6.0, table 2-8): 14 Sonoma, 15 Sequoia, 26 Tahoe. Each release supports at most three
    macOS versions.
  - Paths handed to ERiC on macOS must be UTF-8 in NFD ("decomposed") form (handbook 5.3.3.3).
  - Loading: ERiC recommends `dlopen("…/libericapi.dylib", RTLD_GLOBAL)`, then `EricInitialisiere` or
    `EricMtInstanzErzeugen(pluginPath, logPath)`, and `EricBeende` or `EricMtInstanzFreigeben` at the end
    (handbook 4.2.3). Without `RTLD_GLOBAL` it can crash. A stale `DYLD_LIBRARY_PATH` can load a wrong ERiC (10.4.2).
- **Where to get it.** In the ELSTER *Entwicklerbereich*, with the developer login that the Bayerisches Landesamt für
  Steuern sends by e-mail after the manufacturer/developer registration
  (https://www.elster.de/elsterweb/infoseite/entwickler). Package name pattern: `ERiC-<version>-<platform>.jar`
  (Windows | Linux | macOS | AIX, per the `Liesmich.txt`). I found no portal called "ESTER"; ELSTER's own name is
  "Entwicklerbereich". Newer than the local copy: the Rust binding eric-rs already targets ERiC 45.2.6.0, and haben
  cites the 45.1 release notes. So download the current `Darwin-universal` jar, not 44.3.6.0.
- **Local folder `~/.local/share/eric`** (downloaded 2026-11-26):
  - `ERiC-44.3.6.0-Linux-x86_64.jar` (521 MB), `ERiC-44.3.6.0-Dokumentation.zip` (123 MB) and
    `ERiC-44.3.6.0-Schemadokumentation.zip` (35 MB).
  - `linux/ERiC-44.3.6.0/Linux-x86_64/`: the unpacked jar, 369 files. It holds `lib/` (`libericapi.so`, `libotto.so`,
    `libeSigner.so`, `libericxerces.so`, `plugins/libcheck*.so`), `include/` (`ericapi.h`, `ericmtapi.h`, `otto.h`, …),
    `erictoolkit/`, `bin/ericSystemCheck` and `Beispiel/` (C++, Java, Python demos). `file` says:
    `ELF 64-bit LSB shared object, x86-64`. **Nothing here runs natively on macOS.**
  - `doku/ERiC-44.3.6.0/Dokumentation/`: the developer handbook, the API reference, and
    `Datenarten/ElsterDatenabholung/…/ElsterDatenabholung-v32.pdf` with sample XML.
  - The headers are platform-neutral (`platform.h` already has `MAC_OS_X` and `__aarch64__` branches), so they can be
    reused for cgo. The libraries have to come from the macOS jar.
  - `ug-abschluss/tools/elster/eric.py` uses Python ctypes against the Linux `.so` in a `linux/amd64` Docker
    container. On macOS that means Rosetta emulation and Docker; the Darwin package removes both.
- **Datenabholung with a .pfx: yes.** The handbook (ch. 9.2) says the Datenabholung supports "Mein ELSTER-Portalzertifikate
  (POZ)", which includes the *Zertifikatsdatei* (.pfx, "SoftPSE"), and client-generated certificates (CEZ).
  - Postfach access to EPBescheid, EPMitteilung and DIVA notices uses `Vorgang send-Auth`, signed with the account's
    certificate plus its PIN. `send-NoSig` with a fingerprint is only for data bound to a self-generated certificate.
  - Attachments do not come in the ERiC reply. They are downloaded from the OTTER server with `libotto`
    (`OttoInstanzErzeugen`, `OttoZertifikatOeffnen`, `OttoEmpfangBeginnen`, …; header `otto.h`).
  - **`PostfachBestaetigung` must follow within 24 h of a successful download, or ELSTER may block the manufacturer**
    (spec v32, p. ~25: "Softwarehersteller, die dies nicht beachten, müssen mit einer Sperrung rechnen!"). The
    connector must confirm reliably, idempotently and only after the data is stored locally.
  - Test database: Testmerker `700000001` (handbook tables 9-4/9-5). haben reports that the server rejects the
    general Testmerker `700000004` for the Postfach.
  - Not yet proven end to end: no account that receives notices, and no PIN (same caveat as the ug-abschluss note).
- **Go integration.** There is no Go wrapper: GitHub search finds nothing for `EricBearbeiteVorgang` or `libericapi`
  in Go. Options:
  1. **cgo + dlopen (recommended):** a small C shim that `dlopen`s `libericapi.dylib` and `libotto.dylib` with
     `RTLD_GLOBAL` and resolves function pointers via `dlsym`. Compile against the vendor headers, link nothing at
     build time. The binary then builds without ERiC present, which matters for an OSS repo because ERiC may not be
     redistributed freely (see `lizenz.pdf`), and it follows ERiC's own macOS advice.
     - Calls: `EricMtInstanzErzeugen` → `EricMtGetHandleToCertificate(pfx)` → `EricMtBearbeiteVorgang(xml,
       "ElsterDatenabholung_32", ERIC_SENDE_AUTH, cryptParams{pin})` → parse the reply XML → Otto download →
       `PostfachBestaetigung`.
     - ERiC is not thread-safe in single-thread mode, so use the `EricMt*` API or one goroutine/OS thread
       (`runtime.LockOSThread`).
  2. Direct cgo linking with `-Wl,-rpath`: simpler, but the build then needs ERiC.
  3. `purego` (ebitengine) avoids cgo, but struct-heavy ERiC calls (`eric_verschluesselungs_parameter_t`,
     `eric_druck_parameter_t`) are awkward without it.
- **Reference implementations to read** (other languages, same flow):
  - Speicherstadt/haben (TypeScript, AGPL-3.0, active 2026-12): `packages/elster/src/postfach.ts` does
    PostfachAnfrage → Otto → PostfachBestaetigung, with the data types it fetches (ESB, EPMitteilung, DivaBescheid*).
  - capocasa/viking (Nim, MIT): `src/viking/abholung.nim`.
  - rechtlogisch/cotto (C++, MIT): Otto download demo.
  - quambene/eric-rs (Rust, Apache-2.0): bindgen bindings + SDK, linked via `ERIC_PATH`. Its docs say nothing about
    macOS or Datenabholung.
  - dischmidt/elsterctl (Python ctypes): has a macOS dylib install note.
  - mpm/liberic-ruby, Uli-Z/eric-py: other bindings.

**Human steps**

1. Log in to the ELSTER Entwicklerbereich with the developer access that comes with the existing Hersteller-ID.
   Download the current `ERiC-<version>-Darwin-universal.jar` (macOS). Download only, no account changes.
2. Have a Mein ELSTER account that receives the notices, with **login option "Zertifikatsdatei"**. If the account uses
   ElsterSecure or the eID, add a certificate file via *Mein Benutzerkonto → Login-Optionen / Zertifikat wechseln*;
   ELSTER posts the activation data. The .pfx is valid 3 years and is renewed from an e-mail link.
3. Agree to electronic delivery (elektronische Bekanntgabe) in Mein ELSTER (the default from 2027-01-01, see the
   ug-abschluss note).
4. Store the .pfx and its PIN in the macOS Keychain for the connector. Never in the repo or in env files.
5. If Gatekeeper blocks the unsigned dylibs, clear quarantine (`xattr -dr com.apple.quarantine <dir>`).

**Sources**

- ERiC 44.3.6.0 Entwicklerhandbuch: `~/.local/share/eric/doku/ERiC-44.3.6.0/Dokumentation/ERiC-Entwicklerhandbuch.pdf`
  (2.4.3, 2.4.4.4, 3.1.4, 3.1.6, 4.2.3, 5.3.3.3, 9.2, 10.4)
- ElsterDatenabholung spec v32 (23.04.2026): `…/Dokumentation/Datenarten/ElsterDatenabholung/Dokumentation/ElsterDatenabholung-v32.pdf`
- Prior note: `~/PycharmProjects/ug-abschluss/docs/research/2026-12-14-elster-datenabholung.md`
- https://www.elster.de/elsterweb/infoseite/entwickler
- https://github.com/Speicherstadt/haben, https://github.com/capocasa/viking, https://github.com/rechtlogisch/cotto,
  https://github.com/quambene/eric-rs, https://github.com/dischmidt/elsterctl, https://github.com/mpm/liberic-ruby
- Certificate change/renewal: https://www.elster.de/eportal/zertifikatswechsel/optionen,
  https://lfst.rlp.de/fileadmin/lfst.rlp.de/ELSTER/Klickanleitungen/Leitfaden_Registrierung_mit_Zertifikatsdatei_Stand_09.2025.pdf

## 2. Techniker Krankenkasse (Meine TK)

**Task.** Does Meine TK on the web offer TOTP 2FA? Is there an API or a mailbox export? What would a scraping connector
need?

**Result.**

- **No TOTP.** TK's help pages name exactly one second factor for the browser: **smsTAN**, required "für jede neue
  Browser-Sitzung". It protects the Postfach and other sensitive services. The TK-App uses the registered device as
  the second factor. No TK page mentions an authenticator app, TOTP or passkeys.
- **No API, no export.** There is no documented API for insured people, no bulk export of the Postfach, and no
  open-source client or scraper (GitHub and web search, 2026-12-14). Letters are downloaded one by one as PDF in the
  portal. Messages usually stay visible for about six months.
- **Notification e-mail exists.** TK e-mails the verified address when a new letter arrives in the Postfach ("Wir
  informieren Sie per Mail, dass ein neuer Brief … eingetroffen ist"). The letter counts as delivered on the 4th day
  after that e-mail (terms of use valid from 2024-12-01).
- **What a scraping connector would need:**
  - Login: insurance number or username, password, and an **smsTAN on every new session**. With iPhone SMS forwarding
    to the Mac ("Textnachrichtenweiterleitung"), a local connector could read the TAN from `~/Library/Messages/chat.db`.
    That needs Full Disk Access for the connector.
  - A headless browser (chromedp/Playwright) that logs in, opens the Postfach, lists the letters and downloads the PDFs.
  - Session cookies are short-lived, so each run costs one SMS. Run it only when triggered.
  - It is fragile (UI changes, bot detection), and TK's terms of use for Meine TK and the Postfach should be read first.
- **Leanest v1:** don't log in at all. Use the Gmail connector to turn TK's "neuer Brief im Postfach" e-mail into an
  inbox item with a link. Fetch the PDF only on demand, with a human-approved smsTAN run.

**Sources**

- smsTAN: https://www.tk.de/techniker/versicherung/krankenkasse-anliegen-online-erledigen/haeufige-fragen-zu-meine-tk/mehr-sicherheit-mit-sms-tan-2016760
- Password login: https://www.tk.de/techniker/versicherung/krankenkasse-anliegen-online-erledigen/haeufige-fragen-zu-meine-tk/login-meine-tk-mit-passwort_2098548
- TK-App security: https://www.tk.de/techniker/versicherung/krankenkasse-anliegen-online-erledigen/tk-app/tk-app-sicherheitskonzept-2023678
- Postfach notification: https://www.tk.de/techniker/versicherung/krankenkasse-anliegen-online-erledigen/haeufige-fragen-zu-meine-tk/besonderer-service-postfach/wie-erfahre-ich-dass-ich-einen-neuen-brief-im-postfach-habe-2011302
- Postfach terms: https://www.tk.de/techniker/unternehmensseiten/nutzungs-und-teilnahmebedingungen/nutzungsbedingungen-tk-postfach-dezember-2024-2180418

## 3. Bundesagentur für Arbeit (BA)

**Task.** How is the Postfach reached after login? Does the BA login support TOTP? Are there open-source clients or
unofficial APIs for the Postfach?

**Result.**

- **TOTP is supported officially.** The ways to log in to the BA online portal are:
  - username/e-mail + password + **TOTP** (any authenticator; BA names Google Authenticator and Ente Auth),
  - username/e-mail + password + BA-Secure App (since April 2026),
  - passkey,
  - BundID (ELSTER certificate or eID),
  - for companies: Mein Unternehmenskonto.

  Setup: scan the QR code or type in the key, then confirm with a code. **That key can be kept in the Mac Keychain,
  so a headless login without a phone is possible.**
- **Postfach.** After login at https://www.arbeitsagentur.de/eservices ("Meine eServices") there is the area
  "Meine Postfachnachrichten". It has two mailboxes: **Vermittlungspostfach** (job placement) and **Leistungspostfach**
  (benefits, uploads, notices). Notices stay listed even if the account is locked. The portal is a JavaScript app.
  Its internal JSON endpoints are not documented anywhere public; they would have to be found from the browser's
  network traffic after login.
- **No API or client for the Postfach.** bundesAPI (github.com/bundesAPI) only documents public BA data: jobsuche-api,
  bewerberboerse-api, berufenet. The Apify "Arbeitsagentur scrapers" only collect public job ads. I found nothing that
  logs into the eServices Postfach.
- **What a connector needs:** a headless login (chromedp) with username + password + TOTP from the Keychain. Then
  either drive the UI, or reuse the session cookies against the app's internal JSON calls (fewer moving parts once
  found). Read the BA terms of use (https://www.arbeitsagentur.de/nutzungsbedingungen) first. Of the three portals,
  BA is the best fit for unattended scraping because of TOTP.

**Sources**

- Login options: https://www.arbeitsagentur.de/anmeldung-varianten
- TOTP: https://www.arbeitsagentur.de/totp, https://www.arbeitsagentur.de/en/two-factor-authentication
- BA-Secure App (2026): https://www.arbeitsagentur.de/vor-ort/heidelberg/presse/2026-14-direkt-sicher-und-bequem-im-portal-anmelden-bundesagentur-fur-arbeit-ba-startet-die-neue-ba-secure-app
- Postfach: https://www.arbeitsagentur.de/vor-ort/datei/postfachnachrichten_ba150176.pdf,
  https://www.arbeitsagentur.de/vor-ort/luebeck/presse/2025-59-besser-als-e-mail-das-digitale-postfach
- bundesAPI: https://github.com/bundesAPI/jobsuche-api, https://github.com/orgs/bundesAPI/repositories

## 4. Gmail, private account, local only

**Task.** What is the leanest way for a local Go program to read Gmail: Gmail API with a Desktop OAuth client, IMAP
with XOAUTH2, or an app password? Which scopes? Does an unverified app in "Testing" work for one user? What are the
current Google rules?

**Result.**

- **Scopes.** All Gmail read scopes are **restricted**: `gmail.readonly` ("View your email messages and settings"),
  `gmail.metadata`, `gmail.modify` and `https://mail.google.com/`. IMAP/POP/SMTP via XOAUTH2 *requires*
  `https://mail.google.com/` (full read/send/delete). So IMAP+OAuth needs a broader scope than the API.
- **Testing mode works, but not for long.** Testing allows up to 100 test users. "Authorizations by a test user will
  expire seven days from the time of consent", including offline refresh tokens. A test user would have to re-consent
  weekly.
- **New: "Personal mode".** Google's *Manage App Audience* page (2026) describes a Personal user type. Authorization
  only works for the single Google account that created the project; any other account gets `client_user_mismatch`.
  Personal apps "do not require OAuth app verification", are "not subject to the OAuth user cap or 7-day test user
  token expiration", and show no unverified-app screen. The choice is one-time and cannot be switched to or from
  External/Internal. **This is the right choice for a single-user local inbox.**
  - Not verified: whether it covers restricted Gmail scopes without exceptions. The page notes no limit for consumer
    accounts, only that Workspace admins may still need to allow restricted services. Each open-source user creates
    their own project and client; the repo ships no shared client ID.
- **Fallback: External "In production", unverified.** Users see the unverified-app warning, and the lifetime cap is
  100 users. Google's verification-exceptions page says personal-use apps with fewer than 100 users need no
  verification.
- **App password + IMAP.** Still offered for personal accounts with 2-Step Verification. It is missing for
  security-key-only 2SV, Advanced Protection and work accounts. Google calls it "not recommended". Simplest code (no
  OAuth), but it gives full mailbox access, cannot be scoped, and the user creates it by hand.
- **Recommendation: Gmail API + Desktop OAuth client (loopback redirect, PKCE) in Personal mode, scope
  `gmail.readonly`.** Go: `golang.org/x/oauth2` + `google.golang.org/api/gmail/v1`. Keep the refresh token in the
  Keychain. Sync incrementally with `users.history.list` from the stored `historyId`, and poll every few minutes; push
  via Pub/Sub needs a cloud topic, which a local app doesn't need. This is read-only and needs no IMAP parsing.
  IMAP+XOAUTH2 (`emersion/go-imap/v2`) only pays off if the connector must also cover non-Gmail mailboxes.

**Human steps:** create a Google Cloud project → Google Auth Platform → audience **Personal** → create a "Desktop app"
OAuth client → enable the Gmail API → download the client JSON to `~/.config/local-inbox/` (mode 600) → run the
first consent in the browser once.

**Sources**

- Gmail scopes: https://developers.google.com/workspace/gmail/api/auth/scopes
- IMAP XOAUTH2 scope: https://developers.google.com/workspace/gmail/imap/xoauth2-protocol
- Audience, Testing, Personal mode: https://support.google.com/cloud/answer/15549945?hl=en
- Verification exceptions: https://support.google.com/cloud/answer/13464323?hl=en
- Unverified apps: https://support.google.com/cloud/answer/7454865
- App passwords: https://support.google.com/accounts/answer/185833?hl=en
- Desktop/loopback OAuth: https://developers.google.com/identity/protocols/oauth2/native-app
