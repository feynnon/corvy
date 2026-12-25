# Running Tuwunel and the mautrix bridges natively on macOS

Date: 2026-12-14. Machine: Apple Silicon Mac, macOS 26, 32 GB RAM.

## Task

Run a Matrix server and the mautrix bridges natively on macOS (no Docker),
from upstream releases, unchanged. Check per part whether upstream ships macOS
arm64 binaries; otherwise build from source.

## Result

| Part | Upstream macOS binary? | What we do | Build time | Binary |
|---|---|---|---|---|
| Tuwunel v2.1.0 | No (Linux only: deb, rpm, OCI, static zst) | `cargo build --release` from the tag, `--no-default-features` plus a feature list | 18 min (cold, sccache empty), target dir 2.9 GB | 96 MB |
| mautrix-linkedin v0.2611.0 | Yes (`mautrix-linkedin-darwin-arm64`), but links `@rpath/libolm.3.dylib` | `go tool maubuild -tags goolm` from the tag | 80 s cold | 21 MB |
| mautrix-whatsapp v0.2611.0 | same as above | same | < 30 s with warm Go cache | 31 MB |

- **libolm:** the upstream macOS binaries need libolm, which Homebrew removed
  (libolm is deprecated upstream). The `goolm` build tag swaps in mautrix-go's
  pure-Go Olm; the binary then links only macOS system libraries
  (`otool -L`: libresolv, CoreFoundation, Security, libc++, libSystem).
  Encryption is off in our setup anyway, but the bridges still link the
  crypto code.
- **Tuwunel features:** dropped `io_uring`, `systemd`, `cpu_affinity` (Linux),
  `sentry_telemetry`, `s3_storage`, `gcs_storage`, `ldap`, `livekit`, `email`,
  `oidc`, `mas`, `url_preview`, `jwt_login`, `direct_tls`, `jemalloc_conf`.
  Kept: compression codecs, `console`, `element_hacks`, `jemalloc`,
  `markdown`, `media_thumbnail`, `release_max_log_level`. No sentry crate is
  compiled at all with this set. The build pins Rust 1.95.0 via
  `rust-toolchain.toml` (rustup installs it on first build).
- **Config:** Tuwunel's appservice_dir loads the bridges' registrations at
  startup; `registration.token_file` gates registration; the first registered
  user (`@owner`) is made admin. Federation off, `trusted_servers = []`.
- **Memory at idle** (RSS, no accounts connected): tuwunel 26 MB,
  mautrix-whatsapp 25 MB, mautrix-linkedin 12 MB, inbox index 8 MB.
- **launchd class (2026-12-26):** with `ProcessType` Background, the bridges took
  0.02 to 10.8 s to answer `whoami` on a Mac at load 96, though they logged 0 ms
  of work: they were waiting for the processor. The agents now run as Standard.
- **Backfill:** standard Matrix servers can't insert older history later
  (the bridges' backfill queue needs Beeper's server). Only
  `backfill.max_initial_messages` at chat creation brings history in, so we
  set it to 500 (LinkedIn) and 5000 (WhatsApp).

## Sources

- https://github.com/matrix-construct/tuwunel/releases/tag/v2.1.0 (assets)
- `tuwunel-example.toml` and `src/main/Cargo.toml` at tag v2.1.0
- https://github.com/mautrix/linkedin/releases/tag/v0.2611.0 (assets, sha256sums.txt)
- mautrix-go v0.33.0 `bridgev2/matrix/provisioning.go`, `bridgev2/login.go`
- `brew info libolm`: "No available formula" (2026-12-14)
