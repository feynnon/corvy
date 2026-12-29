#!/usr/bin/env bash
# Build our own parts: the `inbox` binary (indexer, MCP server, CLI) and the
# login window helper.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
mkdir -p "$BIN"
# As in merge-gate.sh: from a build folder that other checkouts use too, cargo
# would take their program for this one. The window is built after this.
(cd "$here" && { git ls-files -z '*.rs' '*Cargo.toml' 2>/dev/null || true; } | xargs -0 touch)
(cd "$here" && cargo build --release --locked -p inbox)
built="${CARGO_TARGET_DIR:-$here/target}/release/inbox"
if [[ -L "$BIN/inbox" && -x "$BIN/inbox" ]]; then
  echo "Corvy runs from the app here, and so does \`inbox\`: $(readlink "$BIN/inbox") stays. This one is in $built." >&2
else
  rm -f "$BIN/inbox"
  install -m 755 "$built" "$BIN/inbox"
fi
# Without a -target, it would only run on this version of macOS or later.
swiftc -O ${MACOSX_DEPLOYMENT_TARGET:+-target "$(uname -m)-apple-macos$MACOSX_DEPLOYMENT_TARGET"} -o "$BIN/inbox-login-window" "$here/tools/login-window/main.swift"
echo "inbox -> $(readlink "$BIN/inbox" || echo "$BIN/inbox")"
