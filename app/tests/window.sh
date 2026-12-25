#!/usr/bin/env bash
# Opens the built app for eight seconds and prints what its real window shows
# and after how many milliseconds. The headless test (ui-smoke.mjs) can't see
# a window that stays empty.
#
#   app/tests/window.sh [--slow-bridges] [X,Y]
#
# --slow-bridges pauses the bridges meanwhile: chats must show all the same.
# X,Y places the window, for example on a hidden display.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
app="${APP:-$here/target/release/bundle/macos/local-inbox.app}"
out="$(mktemp -d)/self.json"
slow=false; [[ "${1:-}" == "--slow-bridges" ]] && { slow=true; shift; }
if $slow; then
  trap 'pkill -CONT -f "local-inbox/bin/mautrix-" || true' EXIT
  pkill -STOP -f "local-inbox/bin/mautrix-"
fi
open -g -n -W ${1:+--env "LOCAL_INBOX_WINDOW_AT=$1"} --env "LOCAL_INBOX_SELFTEST=$out" "$app"
jq . "$out"
jq -e '.ms_until_shown | .views < 2000 and .list < 3000' "$out" >/dev/null || { echo "FAIL: the window stayed empty too long" >&2; exit 1; }
echo ok
