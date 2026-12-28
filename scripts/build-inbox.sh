#!/usr/bin/env bash
# Build our own parts: the `inbox` binary (indexer, MCP server, CLI) and the
# login window helper.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
mkdir -p "$BIN"
(cd "$here" && cargo build --release --locked -p inbox)
install -m 755 "$here/target/release/inbox" "$BIN/inbox"
swiftc -O -o "$BIN/inbox-login-window" "$here/tools/login-window/main.swift"
echo "inbox -> $BIN/inbox"
