#!/usr/bin/env bash
# Whoever installed Corvy with the scripts, before there was an app with
# everything in it, opens that app: does it take over what is there, with its
# logins, chats and choices, without a second server or indexer beside it?
#
# Builds such an installation with the scripts and the inbox of that time
# (be8e0b0, fetched if it is missing here), in folders and with launchd labels
# and ports of its own. No account is connected: made-up entries stand in for
# logins and chats. Then it goes wrong in every way we could think of: a program
# that macOS doesn't open, a port that somebody else has, an account that is just
# being connected, a power cut in the middle; and somebody goes back. Takes
# about a quarter of an hour.
#
#   WINDOW_AT=X,Y tests/takeover.sh Corvy.app
#
# The app is from scripts/build-app.sh; its server and bridges are the old
# installation's too.
set -euo pipefail
# Its windows are open for minutes. Outside every display is no place for them:
# macOS brings such a window back in front of whoever works here.
[[ -n "${WINDOW_AT:=${CI:+40,40}}" ]] || { echo "Say where its windows may be, on a display nobody looks at: WINDOW_AT=X,Y (or 40,40, if they may be in your way)" >&2; exit 1; }
then=be8e0b05e58ac96aa31eed5bf2b6a9052ccbe9dd
here="$(cd "$(dirname "$0")/.." && pwd)"
app="$(cd "$1" && pwd)"
top="$(cd "$(mktemp -d)" && pwd -P)"
home="$top/old Mac"; old="$top/corvy"
data="$home/data/local-inbox" secrets="$home/secrets/local-inbox" logs="$home/logs/local-inbox" agents="$home/agents"
labels="org.local-inbox-takeover-$$"
mine="$home/Applications/Corvy.app"
base=29500  # the server's port; the old scripts know only 29300
networks=(whatsapp signal slack facebook instagram)
uid=$(id -u)

services() { launchctl list | awk -v p="$labels." 'index($3, p) == 1 { print substr($3, length(p) + 1) }' | sort | xargs; }
# Which process each service has; and every process of this kind here, whoever
# started it, without what the indexer runs for a moment.
pids() { for s in $(services); do echo "$s=$(launchctl print "gui/$uid/$labels.$s" | awk '$1 == "pid" { print $3; exit }')"; done | xargs; }
count() { pgrep -f "$home/.*/(tuwunel -c|mautrix-[a-z]+ -c|inbox index)" | wc -l | xargs; }
clean_up() {
  pkill -f "$mine/Contents/MacOS/" || true
  for s in $(services); do launchctl bootout "gui/$uid/$labels.$s" || true; done
  pkill -f "$home/" || true
  rm -rf "$top"
}
trap clean_up EXIT
ok() { echo "ok   $1"; }
fail() { echo "FAIL $1" >&2; echo "  services: $(services)" >&2; tail -n 5 "$logs"/*.out.log >&2 || true; exit 1; }
is() { if [[ "$2" == "$3" ]]; then ok "$1"; else fail "$1: want '$2', got '$3'"; fi; }
within() {  # SECONDS WHAT COMMAND…
  local end=$((SECONDS + $1)) what="$2"; shift 2
  until "$@" >/dev/null 2>&1; do (( SECONDS < end )) || fail "$what"; sleep 1; done
  ok "$what"
}
sums() { (cd "$home" && find data/local-inbox/tuwunel/tuwunel.toml data/local-inbox/appservices data/local-inbox/bridges/*/{config,registration}.yaml \
  data/local-inbox/{settings,agent-access}.json secrets -type f -exec shasum {} + | sort -k2); }
sql() { sqlite3 -cmd ".timeout 10000" "$@"; }
choices() { sql "$data/index.sqlite" "SELECT * FROM places WHERE room_id = '$room'; SELECT * FROM workspaces WHERE room_id = '$room'"; }
logins() { for n in "${networks[@]}"; do sql "$data/bridges/$n/bridge.db" "SELECT value FROM kv_store WHERE key = 'made-up login'"; done | xargs; }
from() { grep -hA2 ProgramArguments "$agents"/*.plist | grep -c "<string>$1"; }
matrix() {  # METHOD PATH [BODY]
  curl -fsS -X "$1" "http://127.0.0.1:$base/_matrix/client/v3/$2" -H "Authorization: Bearer $(jq -r .access_token "$secrets/owner.json")" ${3:+-d "$3"}
}

# In a second chat, so that nothing brings back the first one, which is settled.
say() { matrix PUT "rooms/$other/send/m.room.message/$RANDOM$RANDOM" "{\"msgtype\": \"m.text\", \"body\": \"$1\"}" | jq -r .event_id; }
react() {  # EVENT EMOJI
  matrix PUT "rooms/$other/send/m.reaction/$RANDOM$RANDOM" "{\"m.relates_to\": {\"rel_type\": \"m.annotation\", \"event_id\": \"$1\", \"key\": \"$2\"}}" | jq -r .event_id
}
read_as() { [[ "$(sql "$data/index.sqlite" "$1")" == "$2" ]]; }  # SQL RESULT
words="SELECT group_concat(body, ' / ') FROM (SELECT body FROM events WHERE kind = 'text' AND body LIKE 'Bees%' ORDER BY ts)"
given="SELECT group_concat(key, ' ') FROM (SELECT key FROM reactions ORDER BY ts)"
# How long nobody answers at each port, until the file STOP is there.
away() {  # STOP
  python3 - "$base" "$1" <<'PY'
import os, socket, sys, time
base, stop = int(sys.argv[1]), sys.argv[2]
names = {0: "server", 2: "whatsapp", 3: "signal", 5: "facebook", 6: "instagram", 7: "slack"}
gone, longest = {}, dict.fromkeys(names, 0)
while not os.path.exists(stop):
    for port in names:
        with socket.socket() as s:
            s.settimeout(1)
            if s.connect_ex(("127.0.0.1", base + port)):
                longest[port] = max(longest[port], time.time() - gone.setdefault(port, time.time()))
            else:
                gone.pop(port, None)
    time.sleep(0.1)
print("     away for:", ", ".join(f"{n} {longest[p]:.1f} s" for p, n in names.items()))
PY
}

# --- the old installation ---
git -C "$here" cat-file -e "$then" 2>/dev/null || git -C "$here" fetch -q --depth 1 origin "$then"
mkdir -p "$old/target" "$data/bin"
git -C "$here" archive "$then" | tar -x -C "$old"
# What the scripts of then have fixed: ports, labels, the folder for launchd,
# and that the services find everything in the usual folders.
perl -pi -e 's/2930([0-7])/2950$1/g' "$old"/scripts/lib.sh "$old"/config/*.in "$old"/crates/inbox/src/config.rs
LABELS="$labels" AGENTS="$agents" perl -pi -e '
  s/^LABEL_PREFIX=.*/LABEL_PREFIX="$ENV{LABELS}"/;
  s/^plist_path\(\).*/plist_path() { echo "$ENV{AGENTS}\/\$LABEL_PREFIX.\$1.plist"; }/;
  s/^(  <key>Label.*)$/$1\n  <key>EnvironmentVariables<\/key><dict><key>LOCAL_INBOX_DATA<\/key><string>\$DATA<\/string><key>LOCAL_INBOX_SECRETS<\/key><string>\$SECRETS<\/string><\/dict>/;
' "$old/scripts/lib.sh"
[[ "$(grep -c "$labels\|$agents\|LOCAL_INBOX_DATA</key>" "$old/scripts/lib.sh")" == 3 ]] || fail "the old scripts would touch the real installation"
usual="${CARGO_TARGET_DIR:-$here/target}"
[[ ! -d "$usual/release" ]] || cp -Rcp "$usual/release" "$old/target/release"
for p in tuwunel "${networks[@]/#/mautrix-}"; do cp "$app/Contents/Helpers/$p" "$data/bin/$p"; done
(unset CARGO_TARGET_DIR; LOCAL_INBOX_DATA="$data" LOCAL_INBOX_SECRETS="$secrets" LOCAL_INBOX_LOGS="$logs" \
  "$old/scripts/install.sh" "${networks[@]}") >"$top/install.log" 2>&1 || { tail -20 "$top/install.log" >&2; fail "the old scripts"; }
all="index mautrix-facebook mautrix-instagram mautrix-signal mautrix-slack mautrix-whatsapp tuwunel"
is "installed as before: seven services" "$all" "$(services)"
is "… run from the data folder" 7 "$(from "$data/bin/")"

# --- somebody has used it ---
echo '{ "ask_claude": false }' > "$data/settings.json"
echo '{ "networks": ["slack"], "chats": [] }' > "$data/agent-access.json"
room="$(matrix POST createRoom '{"name": "Allotment"}' | jq -r .room_id)"
matrix PUT "rooms/$room/send/m.room.message/1" '{"msgtype": "m.text", "body": "The marrows are ready"}' >/dev/null
within 60 "a chat is in the index" bash -c "[[ \$(sqlite3 '$data/index.sqlite' \"SELECT count(*) FROM rooms WHERE room_id = '$room'\") == 1 ]]"
sql "$data/index.sqlite" "UPDATE rooms SET network = 'whatsapp' WHERE room_id = '$room';
  INSERT INTO places (room_id, muted, pinned, place, at, seen) VALUES ('$room', 1, 1, 'settled', 1, 1);
  INSERT OR REPLACE INTO workspaces (room_id, workspace, by, at) VALUES ('$room', 'work', 'you', 1)"
other="$(matrix POST createRoom '{"name": "Beekeepers"}' | jq -r .room_id)"
react "$(say "Bees 1")" "🐝" >/dev/null
within 60 "a reaction is in the index" read_as "$given" "🐝"
for n in "${networks[@]}"; do sql "$data/bridges/$n/bridge.db" "INSERT INTO kv_store (bridge_id, key, value) VALUES ('test', 'made-up login', '$n')"; done
sums="$(sums)" choices="$(choices)" device="$(matrix GET account/whoami | jq -r .device_id)"
is "there are choices and logins to lose" "2 ${networks[*]}" "$(wc -l <<<"$choices" | xargs) $(logins)"
echo $base > "$data/port"

# --- the app is opened ---
open_app() {
  local e=() v
  for v in "DATA=$data" "SECRETS=$secrets" "LOGS=$logs" "AGENTS=$agents" "LABELS=$labels"; do e+=(--env "LOCAL_INBOX_$v"); done
  rm -f "$top/window.json"
  open -n -g -W "${e[@]}" --env "LOCAL_INBOX_WINDOW_AT=$WINDOW_AT" --env "LOCAL_INBOX_SELFTEST=$top/window.json" --env "LOCAL_INBOX_SELFTEST_FOR=$1" "$mine"
}
mkdir -p "$home/Applications" "$home/elsewhere"
ditto "$app" "$home/elsewhere/Corvy.app"
before="$(pids)"
(mine="$home/elsewhere/Corvy.app"; open_app 10)
is "a build tried out elsewhere leaves it alone" "7 $before" "$(from "$data/bin/") $(pids)"

# --- it goes wrong ---
plists="$(cat "$agents"/*.plist)" program="$(shasum < "$data/bin/inbox")"
as_before() {  # WHAT
  is "$1: the same seven services, from the data folder" "$all 7" "$(services) $(from "$data/bin/")"
  is "… each one once" 7 "$(count)"
  is "… launchd's files, the program, secrets and configs are the old ones" "$plists $program $sums" "$(cat "$agents"/*.plist) $(shasum < "$data/bin/inbox") $(sums)"
  within 30 "… and they run" all_up
}
all_up() {
  local s
  for s in $all; do launchctl print "gui/$uid/$labels.$s" | grep -q "pid = " || return 1; done
  for s in 0 2 3 5 6 7; do nc -z 127.0.0.1 $((base + s)) || return 1; done
}
said() { jq -r '.page.update // ""' "$top/window.json"; }

ditto "$app" "$mine"
signal="$mine/Contents/Helpers/mautrix-signal"
printf '#!/bin/sh\nexit 1\n' > "$signal"
before="$(pids)"
open_app 45
is "a program macOS doesn't open: nothing is stopped" "$before" "$(pids)"
is "… and the window says so" yes "$([[ "$(said)" == *"Signal can't be opened here. Everything goes on as before."* ]] && echo yes || said)"

# Its port is taken as soon as the old one lets go of it.
cp "$app/Contents/Helpers/mautrix-signal" "$mine/Contents/Helpers/real-signal"
cat > "$signal" <<SH
#!/bin/sh
[ "\$1" = --version ] && exit 0
/usr/bin/nc -lk 127.0.0.1 $((base + 3)) >/dev/null &
sleep 1
"$mine/Contents/Helpers/real-signal" "\$@"
SH
open_app 260
as_before "a port is taken"
is "… and the window says so" yes "$([[ "$(said)" == *"Signal did not start. Everything goes on as before."* ]] && echo yes || said)"
before="$(pids)"
open_app 15
is "… it doesn't try that again at every start" "$before" "$(pids)"

# --- somebody is connecting an account ---
rm -rf "$mine"; ditto "$app" "$mine"
echo 0.0.9 > "$data/before-app/declined"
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
is "… secrets, configs and settings are as they were" "$sums" "$(sums)"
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
before="$(pids)"
open_app 10
is "opened again, nothing changes" "$before" "$(pids)"

# --- somebody goes back ---
inbox() { env LOCAL_INBOX_DATA="$data" LOCAL_INBOX_SECRETS="$secrets" LOCAL_INBOX_LOGS="$logs" LOCAL_INBOX_AGENTS="$agents" \
  LOCAL_INBOX_LABELS="$labels" INBOX_LOGIN_HIDDEN=1 "$mine/Contents/Helpers/inbox" "$@"; }
inbox login signal >"$top/login.log" 2>&1 &
login=$!
within 45 "an account is being connected" pgrep -f "$mine/Contents/Helpers/inbox-login-window qr"
! inbox setup --undo 2>"$top/undo.log" || fail "it stopped the services under a login"
is "… nothing is moved meanwhile" "7 yes" "$(from "$mine/") $(grep -q "being connected right now" "$top/undo.log" && echo yes)"
pkill -f "$mine/Contents/Helpers/inbox login"; wait $login 2>/dev/null || true
within 10 "… the login has ended" bash -c "! pgrep -f '$mine/Contents/Helpers/inbox-login-window'"
inbox setup --undo >/dev/null
as_before "inbox setup --undo"
is "… and nothing is lost" "$choices ${networks[*]} $device" "$(choices) $(logins) $(matrix GET account/whoami | jq -r .device_id)"
say "Bees 3" >/dev/null
within 60 "… the old inbox goes on with the index that the new one had" read_as "$words" "Bees 1 / Bees 2 / Bees 3"
before="$(pids)"
open_app 15
is "… the app leaves it like that" "$before" "$(pids)"

# --- a power cut in the middle ---
inbox setup 2>/dev/null &
setup=$!
within 60 "asked to, it takes over again" grep -q "<string>$mine/" "$agents/$labels.tuwunel.plist"
kill -9 $setup; wait $setup 2>/dev/null || true
half="$(from "$mine/")"
(( half < 7 )) && ok "… and is cut off after $half of 7" || fail "the cut came too late"
open_app 120
is "… the next start finishes it" "$all 7" "$(services) $(from "$mine/")"
within 30 "… and they run" all_up
say "Bees 4" >/dev/null
within 60 "… nothing is lost in the index" read_as "$words" "Bees 1 / Bees 2 / Bees 3 / Bees 4"
is "… and it is whole" "ok 🐝" "$(sql "$data/index.sqlite" "PRAGMA integrity_check") $(sql "$data/index.sqlite" "$given")"
inbox setup --undo >/dev/null
as_before "after that, too, there is a way back"
echo "all right"
