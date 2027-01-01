#!/usr/bin/env bash
# Opens the built app for eight seconds and prints what its real window shows
# and after how many milliseconds. The headless test (ui-smoke.mjs) can't see
# a window that stays empty.
#
# It also presses ↩ in the open chat, 16 times, and fails if a message isn't in
# the next picture on the screen (tests/press.js has the limits). In such a test
# the app sends nothing and writes nothing down, whatever chat it is.
#
#   app/tests/window.sh [--slow-bridges | --review COPY] [X,Y]
#
# --slow-bridges pauses the bridges meanwhile: chats must show all the same.
# --review uses a folder with a copy of index.sqlite. There it snoozes a chat,
# settles another and takes that back, corrects one sorted chat and confirms the
# rest, all through the real window.
# X,Y places the window, for example on a hidden display.
# OPEN=CHAT_ID opens that chat instead of the first; its sounds play muted.
# MICROPHONE=FILE dictates two seconds of that sound file (never the real microphone) and
# takes the words back; only with --review. It needs Sokki, or the speech model in the
# copy's folder `speech`. With voice messages turned on in the copy's settings, and in a
# chat that takes them, it also records one, plays it muted and discards it.
# OPEN=settings opens the settings and prints how each is set.
# SOKKI=none is a Mac without Sokki: the settings then have a section that offers it.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# From tauri build, or else from scripts/build-app.sh.
app="$here/target/release/bundle/macos/Corvy.app"
[[ -d "$app" ]] || app="$here/build/$(uname -m)/Corvy.app"
app="${APP:-$app}"
out="$(mktemp -d)/self.json"
slow=false; [[ "${1:-}" == "--slow-bridges" ]] && { slow=true; shift; }
copy=""; [[ "${1:-}" == "--review" ]] && { copy="$2"; shift 2; }
if $slow; then
  # Built from source, or from the app.
  bridges='(local-inbox/bin|/Applications/Corvy.app/Contents/Helpers)/mautrix-'
  trap 'pkill -CONT -f "$bridges" || true' EXIT
  pkill -STOP -f "$bridges"
fi
open -g -n -W ${1:+--env "LOCAL_INBOX_WINDOW_AT=$1"} ${copy:+--env "LOCAL_INBOX_DATA=$copy"} ${OPEN:+--env "LOCAL_INBOX_OPEN=$OPEN"} ${MICROPHONE:+--env "LOCAL_INBOX_MICROPHONE=$MICROPHONE"} ${SOKKI:+--env LOCAL_INBOX_SOKKI=/nowhere --env LOCAL_INBOX_TRANSCRIBER=/nowhere} --env "LOCAL_INBOX_SELFTEST=$out" "$app"
jq . "$out"
jq -e '.ms_until_shown | .networks < 3000 and .list < 3000' "$out" >/dev/null || { echo "FAIL: the window stayed empty too long" >&2; exit 1; }
if [[ "${OPEN:-}" != settings ]]; then
  jq -e '.press.ok' "$out" >/dev/null || { echo "FAIL: what you send doesn't show at once: $(jq -c .press "$out")" >&2; exit 1; }
fi
# How much there is to see on the first picture of each video; 0 is an empty one.
jq -e '.page | ((.films // []) | all(. > 0)) and .film_click != false' "$out" >/dev/null || { echo "FAIL: a video shows no picture, or a click doesn't play it: $(jq -c '.page | [.films, .film_click]' "$out")" >&2; exit 1; }
jq -e '.page.links | .refused and .asked > 1' "$out" >/dev/null || { echo "FAIL: the window went to another page, or a link opened a file: $(jq -c .page.links "$out")" >&2; exit 1; }
if [[ -n "${MICROPHONE:-}" ]]; then
  jq -e '.page.voice | .words > 0 and .undone' "$out" >/dev/null || { echo "FAIL: dictating brings no words, or they can’t be taken back: $(jq -c .page.voice "$out")" >&2; exit 1; }
fi
if [[ -n "$copy" ]]; then
  sqlite3 "$copy/index.sqlite" "SELECT 'put away: ' || group_concat(place) FROM places;
    SELECT count(*) || ' corrected by hand' FROM workspaces WHERE by = 'you';
    SELECT sum(reviewed) || ' reviewed, ' || sum(workspace = 'work' AND NOT reviewed) || ' left' FROM workspaces"
fi
echo ok
