#!/usr/bin/env bash
# What can go wrong when the app takes over an installation from the scripts:
# programs that don't run, a full disk, a power cut on the way there or back,
# data that the old programs don't open any more, and another copy of the app
# that somebody only tries out. After each, every service has to run, from one
# place, with nothing lost. takeover.sh has the way without trouble.
#
#   WINDOW_AT=X,Y tests/takeover-trouble.sh Corvy.app [NAME…]
#
# NAME: only these of the cases below; each starts with a fresh copy of the old
# installation. KEEP_GOING=1 goes through all, whatever fails. Takes about half
# an hour.
set -euo pipefail
source "$(dirname "$0")/old-installation.sh"
shift
signal="$mine/Contents/Helpers/mautrix-signal" real="$mine/Contents/Helpers/real-signal"
database="$data/bridges/signal/bridge.db"

stop_all() {
  pkill -9 -f "$home/.*/Contents/MacOS/" || true
  pkill -9 -f "$home/.*/Helpers/inbox setup" || true
  local s end=$((SECONDS + 60))
  for s in $(services); do launchctl bootout "gui/$uid/$labels.$s" 2>/dev/null || true; done
  until [[ -z "$(services)" && "$(count)" == 0 ]]; do (( SECONDS < end )) || fail "the services don't stop"; sleep 0.5; done
}
start_all() { local p; for p in "$agents"/*.plist; do launchctl bootstrap "gui/$uid" "$p"; done; }
# As it was before the app, with the app beside it.
fresh() {
  stop_all
  chmod u+w "$agents" 2>/dev/null || true
  rm -rf "${home:?}"
  cp -Rcp "$top/before" "$home"
  cp -Rcp "$app" "$mine"
  start_all
  within 60 "(as before the app)" all_up
}
# In the place of the app's Signal: a program that calls itself VERSION and does
# what comes in on stdin.
instead_of_signal() {  # VERSION
  cp -c "$signal" "$real"
  { printf '#!/bin/sh\n[ "$1" = --version ] && { echo "mautrix-signal v%s"; exit; }\n' "$1"; cat; } > "$top/program"
  chmod +x "$top/program"; mv "$top/program" "$signal"
}
# Brings the database to a version that only a newer program knows.
raise="/usr/bin/sqlite3 -cmd '.timeout 9000' '$database' 'UPDATE version SET version = version + 1000, compat = version + 1000'"
server_from() {  # FOLDER: waits for the moment when the server, the first of all, moves there
  local end=$((SECONDS + 120))
  until grep -q "<string>$1" "$agents/$labels.tuwunel.plist"; do (( SECONDS < end )) || fail "it never began"; sleep 0.05; done
}
cut_off() {  # PROGRAM: as when the power goes
  pkill -9 -f "$1" || fail "it was over before the cut"
  within 5 "… and it is cut off" bash -c "! pgrep -f '$1'"
}
refused() {  # WORDS COMMAND…: it fails and says so
  local words="$1"; shift
  if "$@" >"$top/said" 2>&1; then fail "it should have failed with: $words"; fi
  grep -qF "$words" "$top/said" || fail "it says: $(cat "$top/said")"
  ok "it says: $words"
}
nothing_lost() {
  is "… with the logins, the choices and the account" "$choices ${networks[*]} $device" "$(choices) $(logins) $(matrix GET account/whoami | jq -r .device_id)"
}

now="$("$app/Contents/Helpers/mautrix-signal" --version | awk '{ print substr($2, 2) }')"
mkdir -p "$home/Applications" "$home/elsewhere"
stop_all
cp -Rcp "$home" "$top/before"

# --- the cases ---

# macOS doesn't let one of the programs run.
not_opened() {
  local before; before="$(pids)"
  printf '#!/bin/sh\nexit 1\n' > "$signal"
  open_app 45
  is "nothing is stopped" "$before" "$(pids)"
  is "… and the window says so" yes "$([[ "$(said)" == *"Signal can't be opened here. Everything goes on as before."* ]] && echo yes || said)"
}

# Signal's port is taken as soon as the old one lets go of it.
port_taken() {
  local before
  instead_of_signal "$now" <<END
/usr/bin/nc -lk 127.0.0.1 $((base + 3)) >/dev/null &
sleep 1
"$real" "\$@"
END
  open_app 260
  as_before "it goes back"
  is "… and the window says so" yes "$([[ "$(said)" == *"Signal did not start. Everything goes on as before."* ]] && echo yes || said)"
  nothing_lost
  before="$(pids)"
  open_app 15
  is "… it doesn't try that again at every start" "$before" "$(pids)"
}

# macOS ends a new program at its first start, which it sometimes does with one
# that took the place of another; launchd starts it again after ten seconds.
killed_once() {
  instead_of_signal "$now" <<END
[ -e "$home/started" ] || { touch "$home/started"; kill -9 \$\$; }
exec "$real" "\$@"
END
  inbox setup 2>/dev/null
  is "the first start was cut off, and all run from the app" "yes $all 7" "$([[ -e "$home/started" ]] && echo yes) $(services) $(from "$mine/")"
  within 5 "… and they run" all_up
  nothing_lost
}

# Somebody opens a build from another folder while the installed app is away.
another_copy() {
  local before other_app="$home/elsewhere/Corvy.app"
  inbox setup 2>/dev/null
  is "all run from the app" 7 "$(from "$mine/")"
  before="$(pids)"
  cp -Rcp "$app" "$other_app"
  mv "$mine" "$home/away"
  (mine="$other_app"; open_app 25)
  is "a build tried out elsewhere leaves them alone" "7 $before" "$(from "$mine/") $(pids)"
  mv "$home/away" "$mine"
  refused "Move Corvy to your Applications folder" env "${moved[@]}" "$other_app/Contents/Helpers/inbox" setup
  is "… also when it is told to" "7 $before" "$(from "$mine/") $(pids)"

  # As if one had taken them, which the first version of this did.
  stop_all
  MINE="$mine" OTHER="$other_app" perl -pi -e 's/\Q$ENV{MINE}\E/$ENV{OTHER}/g' "$agents"/*.plist
  start_all
  within 60 "all run from the build elsewhere" all_up
  open_app 60
  is "the installed app takes them back" "$all 7" "$(services) $(from "$mine/")"
  within 30 "… and they run" all_up
  nothing_lost
}

# The app is quit when all have moved, but one is broken.
quit_before_the_check() {
  local opened
  instead_of_signal "$now" <<<'exit 1'
  open_app 200 & opened=$!
  within 120 "all have moved, to a Signal that doesn't run" grep -q "<string>$mine/" "$agents/$labels.index.plist"
  cut_off "$mine/Contents/MacOS/"; wait $opened || true
  sleep 5
  open_app 240
  as_before "the next start notices and goes back"
  nothing_lost
}

# The old Signal takes its time to start, and the new one is broken.
slow_before() {
  launchctl bootout "gui/$uid/$labels.mautrix-signal"; sleep 2
  mv "$data/bin/mautrix-signal" "$data/bin/mautrix-slow"
  printf '#!/bin/sh\n[ "$1" = --version ] || sleep 35\nexec "%s" "$@"\n' "$data/bin/mautrix-slow" > "$data/bin/mautrix-signal"
  chmod +x "$data/bin/mautrix-signal"
  launchctl bootstrap "gui/$uid" "$agents/$labels.mautrix-signal.plist"
  instead_of_signal "$now" <<<'exit 1'
  refused "Signal did not start. Everything goes on as before." inbox setup
  as_before "it goes back"
  nothing_lost
}

# The old Signal didn't run at all: nobody could tell what the move broke.
dead_before() {
  local before
  launchctl bootout "gui/$uid/$labels.mautrix-signal"; sleep 2
  before="$(pids)"
  refused "not everything is running there (Signal). Everything goes on as before." inbox setup
  is "… and nothing was touched" "$before 7" "$(pids) $(from "$data/bin/")"
}

# As on a full disk: the new files for launchd can't be written.
no_room() {
  local before; before="$(pids)"
  chmod a-w "$agents"
  refused "can't be written: Permission denied (os error 13). Everything goes on as before." inbox setup
  chmod u+w "$agents"
  is "nothing was stopped" "$before" "$(pids)"
  as_before "it stays"
}

power_cut() {
  local setup half
  env "${moved[@]}" "$mine/Contents/Helpers/inbox" setup 2>/dev/null & setup=$!
  server_from "$mine/"
  cut_off "$mine/Contents/Helpers/inbox setup"; wait $setup || true
  half="$(from "$mine/")"
  (( half < 7 )) || fail "the cut came too late"
  sleep 15
  is "nobody goes on with it by themselves" "$half of 7" "$(from "$mine/") of 7"
  open_app 120
  is "the next start finishes it" "$all 7" "$(services) $(from "$mine/")"
  within 30 "… and they run" all_up
  nothing_lost
  say "Bees 2" >/dev/null
  within 60 "… nothing is lost in the index" read_as "$words" "Bees 1 / Bees 2"
  is "… and it is whole" "ok 🐝" "$(sql "$data/index.sqlite" "PRAGMA integrity_check") $(sql "$data/index.sqlite" "$given")"
  inbox setup --undo >/dev/null
  as_before "there is still a way back"
}

power_cut_on_the_way_back() {
  local undo
  inbox setup 2>/dev/null
  is "all run from the app" 7 "$(from "$mine/")"
  env "${moved[@]}" "$mine/Contents/Helpers/inbox" setup --undo >/dev/null 2>&1 & undo=$!
  server_from "$data/bin/"
  cut_off "$mine/Contents/Helpers/inbox setup"; wait $undo || true
  (( $(from "$mine/") > 0 )) || fail "the cut came too late"
  open_app 120
  as_before "the next start finishes going back"
  nothing_lost
  inbox setup 2>/dev/null
  is "asked to, the app takes over again" "$all 7" "$(services) $(from "$mine/")"
  inbox setup --undo >/dev/null
  as_before "… and there is still a way back"
}

# The new Signal changes its database, and then doesn't run.
migrated_and_failed() {
  instead_of_signal 99.1 <<<"$raise; exit 1"
  refused "Signal did not start. Everything goes on as before." inbox setup
  as_before "it goes back, with the copy of Signal's data"
  nothing_lost
  is "… and what the copy took the place of is still there" yes "$([[ -s "$data/before-app/replaced/bridges/signal/bridge.db" ]] && echo yes)"
}

# Somebody goes back, but only the new Signal knows the database.
migrated_and_undone() {
  local known before
  known="$(sql "$database" "SELECT version || ', compat = ' || compat FROM version")"
  instead_of_signal 99.1 <<END
/usr/bin/sqlite3 -cmd '.timeout 9000' '$database' "UPDATE version SET version = $known"
"$real" "\$@" &
sleep 3
$raise
wait
END
  # And Facebook only came with the app.
  launchctl bootout "gui/$uid/$labels.mautrix-facebook"; rm "$agents/$labels.mautrix-facebook.plist"; sleep 2
  inbox setup facebook 2>/dev/null
  is "all run from the app" 7 "$(from "$mine/")"
  say "Bees 2" >/dev/null
  within 60 "a message arrives" read_as "$words" "Bees 1 / Bees 2"
  refused "Going back did not work: Signal did not start. So everything runs from the app again, and nothing is lost." inbox setup --undo
  is "everything runs from the app" "$all 7" "$(services) $(from "$mine/")"
  is "… each one once" 7 "$(count)"
  within 30 "… and they run" all_up
  nothing_lost
  is "… with the message" "Bees 1 / Bees 2" "$(sql "$data/index.sqlite" "$words")"
  before="$(pids)"
  open_app 15
  is "… and it stays like that" "$before" "$(pids)"
}

# What was built from source is newer than what the app has.
newer_than_the_app() {
  local before; before="$(pids)"
  mv "$data/bin/mautrix-signal" "$data/bin/mautrix-newer"
  printf '#!/bin/sh\n[ "$1" = --version ] && { echo "mautrix-signal v99.1"; exit; }\nexec "%s" "$@"\n' "$data/bin/mautrix-newer" > "$data/bin/mautrix-signal"
  chmod +x "$data/bin/mautrix-signal"
  refused "what runs for Signal is newer than what the app has. Everything goes on as before." inbox setup
  is "… and nothing was touched" "$before 7" "$(pids) $(from "$data/bin/")"
}

cases=("$@")
(( $# )) || cases=(not_opened port_taken killed_once another_copy quit_before_the_check slow_before dead_before no_room
  power_cut power_cut_on_the_way_back migrated_and_failed migrated_and_undone newer_than_the_app)
bad=()
for c in "${cases[@]}"; do
  echo "--- ${c//_/ }"
  # Not in an `if`: there, a command that fails wouldn't end the case.
  set +e; (set -e; trap - EXIT; fresh; "$c"); r=$?; set -e
  (( r == 0 )) || { bad+=("$c"); [[ -n "${KEEP_GOING:-}" ]] || break; }
done
(( ${#bad[@]} == 0 )) || { echo "went wrong: ${bad[*]}" >&2; exit 1; }
echo "all right"
