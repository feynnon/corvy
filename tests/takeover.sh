#!/usr/bin/env bash
# Whoever installed Corvy with the scripts, before there was an app with
# everything in it, opens that app: does it take over what is there, with its
# logins, chats and choices, without a second server or indexer beside it? And
# can they go back? What can go wrong on the way is in takeover-trouble.sh.
# Takes about ten minutes.
#
#   WINDOW_AT=X,Y tests/takeover.sh Corvy.app      (from scripts/build-app.sh)
set -euo pipefail
source "$(dirname "$0")/old-installation.sh"

# --- the app is opened ---
kept="$data/before-app/data"
mkdir -p "$home/Applications" "$home/elsewhere"
ditto "$app" "$home/elsewhere/Corvy.app"
before="$(pids)"
(mine="$home/elsewhere/Corvy.app"; open_app 10)
is "a build tried out elsewhere leaves it alone" "7 $before" "$(from "$data/bin/") $(pids)"

# --- somebody is connecting an account ---
ditto "$app" "$mine"
mkdir "$home/window"; cp "$app/Contents/Helpers/inbox-login-window" "$home/window/"
mkfifo "$home/window/codes"  # held open, so that it goes on waiting for a code
INBOX_LOGIN_HIDDEN=1 "$home/window/inbox-login-window" qr Test <>"$home/window/codes" &
window=$!
open_app 160 &
opened=$!
sleep 20
is "an account is being connected in a window from before: it waits" 7 "$(from "$data/bin/")"
kill $window; wait $window 2>/dev/null || true
away "$top/moved" &
watch=$!
wait $opened; touch "$top/moved"; wait $watch
is "the app in Applications takes it over: the same seven services" "$all" "$(services)"
is "… all run from the app" "7 0" "$(from "$mine/") $(from "$data/bin/" || true)"
is "… each one once" 7 "$(count)"
is "… no first screen that asks for a login" "" "$(jq -r '.page.start // ""' "$top/window.json")"
is "… secrets, the bridges' registrations and settings are as they were" "$sums" "$(sums)"
is "… the server's config has lost nothing and lets larger files through" "$config 200 MiB" "$(head -n "$(wc -l <<<"$config")" "$conf") $(largest_file)"
is "… WhatsApp's bridge asks the phone for no old files, each says what became of a message, the rest of their configs is the same" \
  "1 < auto_request_media: true 5 < message_status_events: false 1 > auto_request_media: false 5 > message_status_events: true" \
  "$(diff <(cat <<<"$bridges") <(bridges) | grep '^[<>]' | xargs -L 1 | LC_ALL=C sort | uniq -c | xargs)"
is "… the command corvy finds the chat, with the app's program" "The «marrows» are ready $mine/Contents/Helpers/inbox" "$(found) $(realpath "$corvy")"
is "… what the bridges know is still there" "${networks[*]}" "$(logins)"
is "… settled, muted and Work are still there" "$choices" "$(choices)"
is "… the server knows the same login" "$device" "$(matrix GET account/whoami | jq -r .device_id)"
is "… and the chat" "The marrows are ready" "$(matrix GET "rooms/$room/messages?dir=b&limit=1" | jq -r '.chunk[0].content.body')"
is "… the index has what is new in it, and the reaction from before" "1 1 🐝" "$(sql -separator ' ' "$data/index.sqlite" "SELECT
  (SELECT count(*) FROM pragma_table_info('rooms') WHERE name = 'reactions_only'), (SELECT count(*) FROM sqlite_master WHERE name = 'reactions_over'), ($given)")"
bees="$(say "Bees 2")"
heart="$(react "$bees" "❤️")"
within 60 "… new messages and reactions arrive" read_as "$given" "🐝 ❤️"
matrix PUT "rooms/$other/redact/$heart/1" '{}' >/dev/null
within 60 "… and one can be taken back" read_as "$given" "🐝"
is "… agents find inbox where it was" "$mine/Contents/Helpers/inbox" "$(readlink "$data/bin/inbox")"
is "… there is a copy of everything from before, for nobody else" "700 700 ${networks[*]} $room" "$(stat -f %Lp "$data/before-app" "$kept" | xargs) $(for n in "${networks[@]}"; do sql "$kept/bridges/$n/bridge.db" "SELECT value FROM kv_store WHERE key = 'made-up login'"; done | xargs) $(sql "$kept/index.sqlite" "SELECT room_id FROM places")"
nothing_with_keys() { [[ -z "$(ls "$data"/before-app/*.config 2>/dev/null)" ]] && ! grep -qf <(cat "$secrets"/provisioning-*) "$data"/before-app/*.lines; }
is "… of their configs only the lines that have changed, no key" "true yes" "$(jq -r '.[0][1][0]' "$data/before-app/mautrix-signal.lines" | sed 's/.*: //') $(nothing_with_keys && echo yes)"
is "… but not of the maps" "agent-access.json appservices bridges index.sqlite settings.json tuwunel" "$(ls "$kept" | grep -v 'sqlite-' | xargs)"
is "… and the window says nothing about all that" "" "$(said)"
before="$(pids)"
noted() { [[ "$(jq -c . "$data"/bridges/*/status-events.json | sort -u)" == '"runs"' ]]; }
within 180 "… that the bridges run with their new line is known" noted
is "… without another start for it" "$before" "$(pids)"
rm "$data/bin/inbox"
open_app 10
is "opened again, nothing changes" "$before" "$(pids)"
is "… but a link that was lost is made again" "$mine/Contents/Helpers/inbox" "$(readlink "$data/bin/inbox")"

# --- somebody goes back ---
inbox login signal >"$top/login.log" 2>&1 &
login=$!
within 45 "an account is being connected" pgrep -f "$mine/Contents/Helpers/inbox-login-window qr"
! inbox setup --undo 2>"$top/undo.log" || fail "it stopped the services under a login"
is "… nothing is moved meanwhile" "7 yes" "$(from "$mine/") $(grep -q "being connected right now" "$top/undo.log" && echo yes)"
pkill -f "$mine/Contents/Helpers/inbox login"; wait $login 2>/dev/null || true
within 10 "… the login has ended" bash -c "! pgrep -f '$mine/Contents/Helpers/inbox-login-window'"
inbox setup --undo >/dev/null
as_before "inbox setup --undo"
is "… nothing is noted of the bridges' new line" "" "$(ls "$data"/bridges/*/status-events.json 2>/dev/null || true)"
is "… the copy is gone, nobody needs it any more" "" "$(ls -d "$kept" 2>/dev/null || true)"
is "… the command corvy works as well" "The «marrows» are ready $data/bin/inbox" "$(found) $(realpath "$corvy")"
is "… and nothing is lost" "$choices ${networks[*]} $device" "$(choices) $(logins) $(matrix GET account/whoami | jq -r .device_id)"
say "Bees 3" >/dev/null
within 60 "… the old inbox goes on with the index that the new one had" read_as "$words" "Bees 1 / Bees 2 / Bees 3"
before="$(pids)"
open_app 15
is "… the app leaves it like that" "$before" "$(pids)"
is "… it says that there is nothing to go back to" yes "$({ inbox setup --undo 2>&1 || true; } | grep -q "no installation from before" && echo yes)"
inbox setup 2>/dev/null
is "asked to, it takes over again" "$all 7" "$(services) $(from "$mine/")"
within 180 "… and it knows again that the bridges run with their new line" noted
# Two weeks later. The first versions of the app kept the configs as a whole.
for n in "${networks[@]}"; do
  sed 's/message_status_events: true/message_status_events: false/; s/auto_request_media: false/auto_request_media: true/' "$data/bridges/$n/config.yaml" > "$data/before-app/mautrix-$n.config"
  rm "$data/before-app/mautrix-$n.lines"
done
jq '.at -= 15 * 86400' "$data/before-app/stage.json" > "$top/stage" && cp "$top/stage" "$data/before-app/stage.json"
[[ -d "$kept" ]] || fail "there is no copy"
open_app 10
is "after two weeks the copy is deleted, and any key with it" " yes" "$(ls -d "$kept" 2>/dev/null || true) $(nothing_with_keys && echo yes)"
within 30 "… and everything runs" all_up
inbox setup --undo >/dev/null
as_before "there is a way back all the same"
echo "all right"
