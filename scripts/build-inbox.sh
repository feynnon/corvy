#!/usr/bin/env bash
# Build our own parts: the `inbox` binary (indexer, MCP server, CLI) and the
# login window helper.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
mkdir -p "$BIN"
(cd "$here" && cargo build --release --locked -p inbox)
rm -f "$BIN/inbox"  # may be a link into the app
install -m 755 "${CARGO_TARGET_DIR:-$here/target}/release/inbox" "$BIN/inbox"
# Without a -target, it would only run on this version of macOS or later.
swiftc -O ${MACOSX_DEPLOYMENT_TARGET:+-target "$(uname -m)-apple-macos$MACOSX_DEPLOYMENT_TARGET"} -o "$BIN/inbox-login-window" "$here/tools/login-window/main.swift"
echo "inbox -> $BIN/inbox"
