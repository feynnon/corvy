#!/usr/bin/env bash
# Install or repair Corvy from source on this Mac: build what is missing, then
# let `inbox setup` write the configs (never overwriting existing ones), make
# the secrets, load the launchd agents and create the owner account. The app
# does the same with programs that are already built (scripts/build-app.sh).
#
# Usage: scripts/install.sh [bridge …]     (default: whatsapp signal)
# Re-running is safe.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"

bridges=("$@")
[[ ${#bridges[@]} -eq 0 ]] && bridges=(whatsapp signal)
for b in "${bridges[@]}"; do port_for "$b" >/dev/null; done

mkdir -p "$BIN"
[[ -x "$BIN/tuwunel" ]] || "$here/scripts/build-tuwunel.sh"
for b in "${bridges[@]}"; do
  [[ -x "$BIN/mautrix-$b" ]] || "$here/scripts/build-bridges.sh" "$b"
done
"$here/scripts/build-inbox.sh"
"$BIN/inbox" setup "${bridges[@]}"
# A running indexer keeps the program it was started with.
restart_agent index
