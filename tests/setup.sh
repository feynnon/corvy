#!/usr/bin/env bash
# Installs Corvy from a built app into folders of its own, with launchd labels
# and ports of its own, next to whatever is installed on this Mac: sets it up,
# starts a bridge, replaces the app, deletes it, puts it back, and moves an
# installation built from source over to the app. Takes about four minutes.
#
#   tests/setup.sh Corvy.app [--everything]
#
# --everything also uninstalls for good; that moves the test's data to the
# Trash. No account is connected; the login windows open off the screen.
set -euo pipefail
app="$(cd "$1" && pwd)"
everything=false; [[ "${2:-}" == "--everything" ]] && everything=true
# A space, like in "Application Support".
# In two steps: `cd ""` succeeds, and this folder is deleted at the end.
top="$(mktemp -d)"; top="$(cd "${top:?}" && pwd -P)"
home="$top/fresh Mac"
mkdir -p "$home"
# Named as they always are: only a folder of this name is ever deleted.
data="$home/data/local-inbox" secrets="$home/secrets/local-inbox" logs="$home/logs/local-inbox"
export LOCAL_INBOX_DATA="$data" LOCAL_INBOX_SECRETS="$secrets" LOCAL_INBOX_LOGS="$logs"
export LOCAL_INBOX_AGENTS="$home/agents" LOCAL_INBOX_LABELS="org.local-inbox-test-$$"
export INBOX_LOGIN_HIDDEN=1
mine="$home/Applications/Corvy.app"; inbox="$mine/Contents/Helpers/inbox"
uid=$(id -u)

services() { launchctl list | awk -v p="$LOCAL_INBOX_LABELS." 'index($3, p) == 1 { print substr($3, length(p) + 1) }' | sort | xargs; }
pid() { launchctl print "gui/$uid/$LOCAL_INBOX_LABELS.$1" 2>/dev/null | awk '$1 == "pid" { print $3; exit }'; }
pids() { for s in $(services); do echo "$s=$(pid "$s")"; done | xargs; }
clean_up() {
  for s in $(services); do launchctl bootout "gui/$uid/$LOCAL_INBOX_LABELS.$s" || true; done
  pkill -f "$home/" || true
  rm -rf "${top:?}"
}
trap clean_up EXIT
ok() { echo "ok   $1"; }
fail() { echo "FAIL $1" >&2; echo "  services: $(pids)" >&2; tail -n 5 "$logs"/*.out.log >&2 || true; exit 1; }
# is WHAT WANT GOT
is() { if [[ "$2" == "$3" ]]; then ok "$1"; else fail "$1: want '$2', got '$3'"; fi; }
within() {  # SECONDS WHAT COMMAND…
  local end=$((SECONDS + $1)) what="$2"; shift 2
  until "$@" >/dev/null 2>&1; do (( SECONDS < end )) || fail "$what"; sleep 1; done
  ok "$what"
}
server() { curl -fsS "http://127.0.0.1:$(cat "$data/port" 2>/dev/null || echo 29300)/_matrix/client/versions"; }
put_app() { rm -rf "$mine"; mkdir -p "$(dirname "$mine")"; ditto "$app" "$mine"; }

ditto "$app" "$home/Corvy.app"
! "$home/Corvy.app/Contents/Helpers/inbox" setup 2>"$home/elsewhere.log" || fail "an app set itself up in a folder where it can't stay"
is "from anywhere but an Applications folder it doesn't set itself up" "yes" "$(grep -q "Move Corvy to your Applications folder" "$home/elsewhere.log" && [[ ! -e "$data" ]] && echo yes)"
rm -rf "$home/Corvy.app"
put_app
"$inbox" setup 2>/dev/null
is "the server and the indexer run, nothing else" "index tuwunel" "$(services)"
within 5 "the server answers" server
is "nobody else can read the secrets" "" "$(find "$secrets" -type f ! -perm 600; find "$secrets" -type d ! -perm 700)"
is "every network of the app is offered" "facebook instagram signal slack whatsapp" "$("$inbox" status | jq -r '.accounts | keys | join(" ")')"
is "… nor look into the folders" "700 700 700" "$(stat -f %Lp "$data" "$secrets" "$logs" | xargs)"
is "pictures are read, locked in, on macOS $(sw_vers -productVersion)" "0 pictures read" "$("$inbox" pictures 2>&1)"
is "files up to 200 MB go through, and the phone isn't asked for old ones" "200 MiB false" "$(sed -n 's/^max_request_size = "\(.*\)"/\1/p' "$data/tuwunel/tuwunel.toml") $(sed -n 's/^ *auto_request_media: //p' "$data/bridges/whatsapp/config.yaml")"
before="$(pids)"
"$inbox" setup 2>/dev/null
is "setting up again changes nothing" "$before" "$(pids)"

for b in whatsapp signal; do
  "$inbox" login "$b" >"$home/$b.log" 2>&1 &
  login=$!
  within 45 "$b: the login window opens" pgrep -f "$mine/Contents/Helpers/inbox-login-window qr"
  sleep 1
  kill $login; wait $login 2>/dev/null || true
  within 10 "$b: it closes with the login" bash -c "! pgrep -f '$mine/Contents/Helpers/inbox-login-window'"
done
is "their bridges run" "index mautrix-signal mautrix-whatsapp tuwunel" "$(services)"

before=" $(pids) "
# As an older version wrote it.
tells() { sed -n 's/^ *message_status_events: //p' "$data"/bridges/{whatsapp,signal}/config.yaml | xargs; }
configs="$(shasum "$data"/bridges/{whatsapp,signal}/config.yaml)"
is "the bridges say what became of a message" "true true" "$(tells)"
sed -i '' 's/message_status_events: true/message_status_events: false/' "$data"/bridges/{whatsapp,signal}/config.yaml
put_app
touch "$mine/Contents/Helpers/inbox"  # built later, or it is the one it knows
all_new() { local now; now="$(pids)"; [[ $(wc -w <<<"$now") -eq 4 ]] || return 1; for p in $now; do [[ "$p" == *=[0-9]* && "$before" != *" $p "* ]] || return 1; done; }
within 60 "a new version of the app: all services start again" all_new
updated=" $(pids) "
within 20 "the server answers" server
told() { [[ "$(shasum "$data"/bridges/{whatsapp,signal}/config.yaml)" == "$configs" ]]; }
within 90 "… and the bridges' configs get what is new" told
again() { local b p; for b in whatsapp signal; do p="$(pid "mautrix-$b")"; [[ -n "$p" && "$updated" != *" mautrix-$b=$p "* ]] || return 1; done; }
within 30 "… with which they start once more" again
once="$(pids)"; sleep 25
is "… only once" "$once true true" "$(pids) $(tells)"

owner="$(jq -r .device_id "$secrets/owner.json")"
: > "$secrets/owner.json"
"$inbox" setup 2>/dev/null
is "the login to the server was lost: it logs in again" "@owner:inbox.localhost yes" "$(jq -r .user_id "$secrets/owner.json") $([[ "$(jq -r .device_id "$secrets/owner.json")" != "$owner" ]] && echo yes)"

owner="$(shasum "$secrets/owner.json")" before="$(pids)"
rm -rf "$mine"
# As if it was being set up in another place just when the two minutes are over.
python3 -c 'import fcntl, sys, time; f = open(sys.argv[1], "w"); fcntl.flock(f, fcntl.LOCK_EX); time.sleep(140)' "$data/setup.lock" &
sleep 135
is "the app is deleted, but somebody is setting up: the services stay" "$before" "$(pids)"
none() { [[ -z "$(services)" ]]; }
within 60 "then they stop" none
is "… and are no longer known to launchd" "" "$(ls "$home/agents")"
is "… and the chats stay" "yes" "$([[ -s "$data/index.sqlite" && -d "$data/tuwunel/db" ]] && echo yes)"
put_app
"$inbox" setup 2>/dev/null
is "the app is back: the same account" "$owner" "$(shasum "$secrets/owner.json")"
"$inbox" uninstall --services
within 20 "uninstall --services stops them" none

# Built from source: the programs lie in the data folder.
rm -rf "$data" "$secrets"
mkdir -p "$data/bin"
cp "$app"/Contents/Helpers/* "$data/bin/"
"$data/bin/inbox" setup whatsapp 2>/dev/null
is "from source: only the bridge that was asked for" "index mautrix-whatsapp tuwunel" "$(services)"
uses() { grep -hc "<string>$1" "$home"/agents/*.plist | paste -sd+ - | bc; }
is "from source: run from the data folder" 3 "$(uses "$data/bin/")"
conf="$(cat "$data/bridges/whatsapp/config.yaml" "$secrets/owner.json" | shasum)"
"$inbox" setup 2>/dev/null
is "moved to the app: the same services" "index mautrix-whatsapp tuwunel" "$(services)"
is "… run from the app" 3 "$(uses "$mine/")"
is "… with the same settings and account" "$conf" "$(cat "$data/bridges/whatsapp/config.yaml" "$secrets/owner.json" | shasum)"
is "… and agents find inbox where it was" "$inbox" "$(readlink "$data/bin/inbox")"
within 20 "the server answers" server

# Deleting stops before it has touched anything if a folder isn't Corvy's.
mkdir -p "$home/someone/tuwunel"; echo precious > "$home/someone/letter.txt"
ln -s "$home/someone" "$home/local-inbox"
before="$(pids)"
for strange in "" "." "$home/someone" "$home/local-inbox" "$home/data/../data/local-inbox"; do
  for v in LOCAL_INBOX_DATA LOCAL_INBOX_SECRETS LOCAL_INBOX_LOGS; do
    ! env "$v=$strange" "$inbox" uninstall --everything 2>/dev/null || fail "it deleted with $v='$strange'"
  done
done
! env LOCAL_INBOX_LABELS= "$inbox" uninstall --everything 2>/dev/null || fail "it deleted without knowing its services"
! env HOME= "$inbox" uninstall --everything 2>/dev/null || fail "it deleted without a home folder"
is "a folder that isn't Corvy's: nothing is deleted" "precious yes" "$(cat "$home/someone/letter.txt") $([[ -d "$data/tuwunel/db" && -s "$secrets/owner.json" && -d "$logs" ]] && echo yes)"
is "… and nothing is stopped" "$before" "$(pids)"
rm "$home/local-inbox"

if $everything; then
  "$data/bin/inbox" uninstall --everything
  is "uninstall --everything: nothing runs" "" "$(services)"
  is "… and nothing is left" "" "$(ls "$home/data" "$home/secrets" "$home/logs" | grep local-inbox$)"
  is "… but what isn't Corvy's stays" "precious yes" "$(cat "$home/someone/letter.txt") $([[ -d "$mine" ]] && echo yes)"
  is "… not even a service" "" "$(ls "$home/agents")"
fi
echo "all right"
