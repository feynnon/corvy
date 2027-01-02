#!/usr/bin/env bash
# Install or repair Corvy from source on this Mac: build what is missing, and a
# bridge that doesn't fit versions.env or bridges/ any more, then let
# `inbox setup` write the configs (never overwriting existing ones), make the
# secrets, load the launchd agents and create the owner account. The app does
# the same with programs that are already built (scripts/build-app.sh).
#
# Usage: scripts/install.sh [bridge …]     (default: whatsapp signal)
# Re-running is safe.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
source "$here/versions.env"

bridges=("$@")
[[ ${#bridges[@]} -eq 0 ]] && bridges=(whatsapp signal)
for b in "${bridges[@]}"; do port_for "$b" >/dev/null; done

mkdir -p "$BIN"
built_anew=()
[[ -x "$BIN/tuwunel" ]] || "$here/scripts/build-tuwunel.sh"
for b in "${bridges[@]}"; do
  is_from_here "$BIN/mautrix-$b" "$b" && continue
  if [[ -x "$BIN/mautrix-$b" ]]; then built_anew+=("$b"); fi
  "$here/scripts/build-bridges.sh" "$b"
done
"$here/scripts/build-inbox.sh"
"$BIN/inbox" setup "${bridges[@]}"
# What runs keeps the program it was started with.
restart_agent index
for b in ${built_anew[@]+"${built_anew[@]}"}; do restart_agent "mautrix-$b"; done
