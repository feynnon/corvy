#!/usr/bin/env bash
# Take a network off this Mac: stop its bridge, make the server forget it and
# move the bridge's files to the Trash. Chats already copied stay in the
# index. Log out first if an account is connected, or remove the device in
# the network's own app. scripts/install.sh NETWORK brings it back.
#
# Usage: scripts/remove-bridge.sh NETWORK
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
b="${1:?usage: scripts/remove-bridge.sh NETWORK}"
port_for "$b" >/dev/null

if [[ -x "$BIN/inbox" ]]; then
  # A network that is kept from agents has an account all the same.
  # Not in the answer: there is no bridge. null: there is, but it doesn't answer.
  connected="$("$BIN/inbox" status --include-hidden |
    jq -r --arg b "$b" '.accounts | objects | if has($b) then .[$b].connected else false end')" || connected=unknown
  case "$connected" in
    false) ;;
    true)
      echo "$b still has an account connected; log out first" >&2
      exit 1 ;;
    *)
      echo "can't tell whether $b has an account connected; nothing removed. Try again once its bridge runs" >&2
      exit 1 ;;
  esac
fi
launchctl bootout "gui/$(id -u)/$LABEL_PREFIX.mautrix-$b" 2>/dev/null || true
trash="$HOME/.Trash/Corvy $b $(date +%Y-%m-%d\ %H.%M.%S)"
mkdir -p -m 700 "$trash"
for f in "$(plist_path "mautrix-$b")" "$DATA/bridges/$b" "$DATA/appservices/$b.yaml" "$BIN/mautrix-$b" "$SECRETS/provisioning-$b"; do
  [[ -e "$f" ]] && mv "$f" "$trash/"
done
# Tuwunel reads appservice_dir at startup.
restart_agent tuwunel
wait_for_server
echo "$b removed; its files are in the Trash"
