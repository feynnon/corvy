# For takeover.sh and takeover-trouble.sh, which source this: an installation as
# the scripts made it before there was an app with everything in it.
#
# Builds it with the scripts and the inbox of that time (be8e0b0, fetched if it
# is missing here), in folders and with launchd labels and ports of its own. No
# account is connected: made-up entries stand in for logins and chats.
#
# $1 is the app from scripts/build-app.sh; its server and bridges are the old
# installation's too.

# Its windows are open for minutes. Outside every display is no place for them:
# macOS brings such a window back in front of whoever works here.
[[ -n "${WINDOW_AT:=${CI:+40,40}}" ]] || { echo "Say where its windows may be, on a display nobody looks at: WINDOW_AT=X,Y (or 40,40, if they may be in your way)" >&2; exit 1; }
then=be8e0b05e58ac96aa31eed5bf2b6a9052ccbe9dd
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$(cd "$1" && pwd)"
# In two steps: `cd ""` succeeds, and this folder is deleted at the end.
top="$(mktemp -d)"; top="$(cd "${top:?}" && pwd -P)"
home="$top/old Mac"; old="$top/corvy"
data="$home/data/local-inbox" secrets="$home/secrets/local-inbox" logs="$home/logs/local-inbox" agents="$home/agents"
labels="org.local-inbox-takeover-$$"
mine="$home/Applications/Corvy.app"
base=29500  # the server's port; the old scripts know only 29300
networks=(whatsapp signal slack facebook instagram)
all="index mautrix-facebook mautrix-instagram mautrix-signal mautrix-slack mautrix-whatsapp tuwunel"
moved=("LOCAL_INBOX_DATA=$data" "LOCAL_INBOX_SECRETS=$secrets" "LOCAL_INBOX_LOGS=$logs" "LOCAL_INBOX_AGENTS=$agents" "LOCAL_INBOX_LABELS=$labels" INBOX_LOGIN_HIDDEN=1)
uid=$(id -u)

services() { launchctl list | awk -v p="$labels." 'index($3, p) == 1 { print substr($3, length(p) + 1) }' | sort | xargs; }
# Which process each service has; and every process of this kind here, whoever
# started it, without what the indexer runs for a moment.
pids() { for s in $(services); do echo "$s=$(launchctl print "gui/$uid/$labels.$s" | awk '$1 == "pid" { print $3; exit }')"; done | xargs; }
count() { pgrep -f "$home/.*/(tuwunel -c|mautrix-[a-z]+ -c|inbox index)" | wc -l | xargs; }
clean_up() {
  pkill -f "$home/.*/Contents/MacOS/" || true
  for s in $(services); do launchctl bootout "gui/$uid/$labels.$s" || true; done
  pkill -f "$home/" || true
  chflags -R nouchg "$top" 2>/dev/null || true
  rm -rf "${top:?}"
}
trap clean_up EXIT
ok() { echo "ok   $1"; }
fail() { echo "FAIL $1" >&2; echo "  services: $(services)" >&2; tail -n 5 "$logs"/*.out.log "$top/app.log" >&2 || true; exit 1; }
is() { if [[ "$2" == "$3" ]]; then ok "$1"; else fail "$1: want '$2', got '$3'"; fi; }
within() {  # SECONDS WHAT COMMAND…
  local end=$((SECONDS + $1)) what="$2"; shift 2
  until "$@" >/dev/null 2>&1; do (( SECONDS < end )) || fail "$what"; sleep 1; done
  ok "$what"
}
conf="$data/tuwunel/tuwunel.toml" whatsapp="$data/bridges/whatsapp/config.yaml"  # the app changes a line in each
sums() { (cd "$home" && find data/local-inbox/appservices data/local-inbox/bridges/{signal,slack,facebook,instagram}/config.yaml data/local-inbox/bridges/*/registration.yaml \
  data/local-inbox/{settings,agent-access}.json secrets -type f -exec shasum {} + | sort -k2); }
sql() { sqlite3 -cmd ".timeout 10000" "$@"; }
# With the columns they had then.
choices() {
  sql "$data/index.sqlite" "SELECT room_id, muted, pinned, place, at, seen FROM places WHERE room_id = '$room'; SELECT room_id, workspace, by, at FROM workspaces WHERE room_id = '$room'"
  jq -r '.[].text' "$data/drafts.json"
  [[ ! -e "$data/outbox.sqlite" ]] || sql "$data/outbox.sqlite" "SELECT text FROM fields"  # where the window puts it
}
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
largest_file() { echo "$(( $(matrix GET ../v1/media/config | jq -r '."m.upload.size"') >> 20 )) MiB"; }
found() { env "${moved[@]}" "$corvy" search marrows 2>&1 | grep -o "The «marrows» are ready" | head -1; }  # with the command in the Terminal
read_as() { [[ "$(sql "$data/index.sqlite" "$1")" == "$2" ]]; }  # SQL RESULT
words="SELECT group_concat(body, ' / ') FROM (SELECT body FROM events WHERE kind = 'text' AND body LIKE 'Bees%' ORDER BY ts)"
given="SELECT group_concat(key, ' ') FROM (SELECT key FROM reactions ORDER BY ts)"
inbox() { env "${moved[@]}" "$mine/Contents/Helpers/inbox" "$@"; }
open_app() {  # SECONDS: opens it that long, and notes what the window shows
  local e=() v
  for v in "${moved[@]}"; do e+=(--env "$v"); done
  rm -f "$top/window.json"
  open -n -g -W --stderr "$top/app.log" "${e[@]}" --env "LOCAL_INBOX_WINDOW_AT=$WINDOW_AT" --env "LOCAL_INBOX_SELFTEST=$top/window.json" --env "LOCAL_INBOX_SELFTEST_FOR=$1" "$mine"
}
# What it says it keeps short. Why, and what changes nothing for the user, is in the log.
noted() { if grep -qF -- "$1" "$logs/window.log"; then echo yes; else cat "$logs/window.log"; fi; }
said() { jq -r '.page.update // "(no word)"' "$top/window.json" 2>/dev/null || echo "(it wrote nothing down)"; }
as_before() {  # WHAT
  is "$1: the same seven services, from the data folder" "$all 7" "$(services) $(from "$data/bin/")"
  is "… each one once" 7 "$(count)"
  is "… launchd's files, the program, secrets and configs are the old ones" "$plists $program $sums $config $asks" "$(cat "$agents"/*.plist) $(shasum < "$data/bin/inbox") $(sums) $(cat "$conf") $(cat "$whatsapp")"
  within 30 "… and they run" all_up
}
all_up() {
  local s
  for s in $all; do launchctl print "gui/$uid/$labels.$s" | grep -q "pid = " || return 1; done
  for s in 0 2 3 5 6 7; do nc -z 127.0.0.1 $((base + s)) || return 1; done
}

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
is "installed as before: seven services" "$all" "$(services)"
is "… run from the data folder" 7 "$(from "$data/bin/")"

# --- somebody has used it ---
echo '{ "ask_claude": false }' > "$data/settings.json"
echo '{ "networks": ["slack"], "chats": [] }' > "$data/agent-access.json"
# A later window, still on the services from the scripts, has left these there.
echo '{ "!allotment:inbox.localhost": { "text": "Half a sentence" } }' > "$data/drafts.json"; chmod 600 "$data/drafts.json"
mkdir -p "$data/maps"; echo "a town" > "$data/maps/1"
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
is "a file can't be as large as one for WhatsApp or Signal may be" "24 MiB" "$(largest_file)"
# The command \`corvy\`, as the settings make it.
corvy="$home/.local/bin/corvy"
mkdir -p "$home/.local/bin"; ln -s "$data/bin/inbox" "$corvy"
is "the command corvy finds the chat" "The «marrows» are ready" "$(found)"
sums="$(sums)" choices="$(choices)" device="$(matrix GET account/whoami | jq -r .device_id)"
is "there are choices and logins to lose" "3 ${networks[*]}" "$(wc -l <<<"$choices" | xargs) $(logins)"
echo $base > "$data/port"
config="$(cat "$conf")" asks="$(cat "$whatsapp")" plists="$(cat "$agents"/*.plist)" program="$(shasum < "$data/bin/inbox")"
