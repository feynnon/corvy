#!/usr/bin/env bash
# Opens the built app for eight seconds and prints what its real window shows
# and after how many milliseconds. The headless test (ui-smoke.mjs) can't see
# a window that stays empty.
#
#   app/tests/window.sh [--slow-bridges | --review COPY] [X,Y]
#
# --slow-bridges pauses the bridges meanwhile: chats must show all the same.
# --review uses a folder with a copy of index.sqlite. There it snoozes a chat,
# settles another and takes that back, corrects one sorted chat and confirms the
# rest, all through the real window.
# X,Y places the window, for example on a hidden display.
# MICROPHONE=FILE is a sound file with speech: the window records two seconds of
# it, has them written down, and discards them. Use it with --review.
# OPEN=CHAT_ID opens that chat instead of the first; its sounds play muted.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
app="${APP:-$here/target/release/bundle/macos/Corvy.app}"
out="$(mktemp -d)/self.json"
slow=false; [[ "${1:-}" == "--slow-bridges" ]] && { slow=true; shift; }
copy=""; [[ "${1:-}" == "--review" ]] && { copy="$2"; shift 2; }
if $slow; then
  trap 'pkill -CONT -f "local-inbox/bin/mautrix-" || true' EXIT
  pkill -STOP -f "local-inbox/bin/mautrix-"
fi
open -g -n -W ${1:+--env "LOCAL_INBOX_WINDOW_AT=$1"} ${copy:+--env "LOCAL_INBOX_DATA=$copy"} ${MICROPHONE:+--env "LOCAL_INBOX_MICROPHONE=$MICROPHONE"} ${OPEN:+--env "LOCAL_INBOX_OPEN=$OPEN"} --env "LOCAL_INBOX_SELFTEST=$out" "$app"
jq . "$out"
jq -e '.ms_until_shown | .views < 2000 and .list < 3000' "$out" >/dev/null || { echo "FAIL: the window stayed empty too long" >&2; exit 1; }
[[ -z "${MICROPHONE:-}" ]] || jq -e '.page.voice | .seconds > 1.5 and .levels > 3 and .words > 0 and .played' "$out" >/dev/null || { echo "FAIL: recording" >&2; exit 1; }
if [[ -n "$copy" ]]; then
  sqlite3 "$copy/index.sqlite" "SELECT 'put away: ' || group_concat(place) FROM places;
    SELECT count(*) || ' corrected by hand' FROM workspaces WHERE by = 'you';
    SELECT sum(reviewed) || ' reviewed, ' || sum(workspace = 'work' AND NOT reviewed) || ' left' FROM workspaces"
fi
echo ok
