#!/usr/bin/env bash
# What can go wrong when the app takes over an installation from the scripts:
# programs that don't run, a full disk, a power cut on the way there or back,
# data that the old programs don't open any more, somebody who quits, updates or
# removes Corvy meanwhile, and another copy of the app that is only tried out.
# After each, every service has to run, from one place, with nothing lost.
# takeover.sh has the way without trouble.
#
#   WINDOW_AT=X,Y tests/takeover-trouble.sh Corvy.app [NAME…]
#
# NAME: only these of the cases below; each starts with a fresh copy of the old
# installation. KEEP_GOING=1 goes through all, whatever fails. Takes three and a half hours.
set -euo pipefail
source "$(dirname "$0")/old-installation.sh"
shift
programs="$mine/Contents/Helpers" kept="$data/before-app"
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
  chflags -R nouchg "$home"; chmod -R u+w "$home"
  rm -rf "${home:?}"
  cp -Rcp "$top/before" "$home"
  cp -Rcp "$app" "$mine"
  start_all
  within 60 "(as before the app)" all_up
}
# In the place of one of the app's programs, which is real-PROGRAM then: one that
# calls itself VERSION and does what comes in on stdin.
instead_of() {  # PROGRAM VERSION
  cp -c "$programs/$1" "$programs/real-$1"
  { printf '#!/bin/sh\n[ "$1" = --version ] && { echo "%s v%s"; exit; }\n' "$1" "$2"; cat; } > "$top/program"
  chmod +x "$top/program"; mv "$top/program" "$programs/$1"
}
repaired() { mv "$programs/real-$1" "$programs/$1"; }  # PROGRAM
# In the place of the old Signal, which is mautrix-real then.
instead_of_the_old_signal() {
  mv "$data/bin/mautrix-signal" "$data/bin/mautrix-real"
  { printf '#!/bin/sh\n'; cat; } > "$data/bin/mautrix-signal"
  chmod +x "$data/bin/mautrix-signal"
}
# Brings the database to a version that only a newer program knows.
raise="/usr/bin/sqlite3 -cmd '.timeout 9000' '$database' 'UPDATE version SET version = version + 1000, compat = version + 1000'"
# A newer Signal that works, with a database that only it opens.
knows() { sql "$database" "SELECT version || ', compat = ' || compat FROM version"; }
newer_signal() {  # [WHAT IT KNOWS, if the database has changed already]
  local known="${1:-$(knows)}"
  instead_of mautrix-signal 99.1 <<END
/usr/bin/sqlite3 -cmd '.timeout 9000' '$database' "UPDATE version SET version = $known"
"$programs/real-mautrix-signal" "\$@" &
trap 'kill \$!; wait' TERM
sleep 3
$raise
wait
END
}
# A newer server that never answers and leaves data that no other opens; and one
# that works and leaves it when it ends.
current="$data/tuwunel/db/CURRENT"
server_that_fails() { instead_of tuwunel 99.1 <<<"echo changed > '$current'; exit 1"; }
newer_server() {  # [WHAT IT DOES FIRST]
  instead_of tuwunel 99.1 <<END
${1:-}
[ ! -e '$data/tuwunel/current' ] || mv '$data/tuwunel/current' '$current'
"$programs/real-tuwunel" "\$@" &
trap 'kill \$!; wait; mv "$current" "$data/tuwunel/current"; echo changed > "$current"; exit' TERM
wait
END
}
# A new version, whose server can read what the last one has left.
server_that_reads_it() {
  repaired tuwunel; newer_server
  cp "$kept/data/tuwunel/db/CURRENT" "$data/tuwunel/current"
  touch "$programs/inbox"
}
# As after a restart of the Mac, whatever the cut has left.
server_starts() { launchctl bootstrap "gui/$uid" "$agents/$labels.tuwunel.plist" 2>/dev/null || true; }
runs_from() { grep -q "<string>$2" "$agents/$labels.$1.plist"; }  # SERVICE FOLDER
moves_to() {  # SERVICE FOLDER [SECONDS]: waits for the moment when it does
  local end=$((SECONDS + ${3:-200}))
  until runs_from "$1" "$2"; do (( SECONDS < end )) || fail "$1 never moved"; sleep 0.05; done
}
cut_off_when() {  # SERVICE: setup, until it has moved
  local setup
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  moves_to "$1" "$mine/"
  cut_off "$programs/inbox setup"; wait $setup || true
}
stage() { jq -r .stage "$kept/stage.json"; }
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
stays() { is "$1" "going_back $all 7" "$(stage) $(services) $(from "$data/bin/")"; }  # WHAT: with the old ones, although not all run
all_from_the_app() { is "it is the app after all, for all of them" "$all 7" "$(services) $(from "$mine/")"; }
put_right() {  # WHAT [SECONDS]
  open_app "${2:-60}"
  is "$1" "moved $all 7" "$(stage) $(services) $(from "$mine/")"
  within 30 "… and they run" all_up
}
# What came since the app: it must not go when something else fails.
since() { sql "$database" "INSERT OR REPLACE INTO kv_store (bridge_id, key, value) VALUES ('test', 'since the app', 'there')"; }
still_there() { is "… and what came since is still there" there "$(sql "$database" "SELECT value FROM kv_store WHERE key = 'since the app'")"; }
one_more() { within 60 "the server answers" matrix GET account/whoami; say "Bees 2" >/dev/null; within 60 "a message arrives" read_as "$words" "Bees 1 / Bees 2"; }
still_the_last() { is "… and the server still has that message" "Bees 2" "$(matrix GET "rooms/$other/messages?dir=b&limit=1" | jq -r '.chunk[0].content.body')"; }
nothing_lost() {
  is "… with the logins, the choices and the account" "$choices ${networks[*]} $device" "$(choices) $(logins) $(matrix GET account/whoami | jq -r .device_id)"
}

now="$("$app/Contents/Helpers/mautrix-signal" --version | awk '{ print substr($2, 2) }')"  # the version of all bridges
mkdir -p "$home/Applications" "$home/elsewhere"
stop_all
cp -Rcp "$home" "$top/before"

# --- the cases ---

# macOS doesn't let one of the programs run.
not_opened() {
  local before; before="$(pids)"
  printf '#!/bin/sh\nexit 1\n' > "$programs/mautrix-signal"
  open_app 45
  is "nothing is stopped" "$before" "$(pids)"
  is "… and the window says nothing, but notes why" " yes" "$(said) $(noted "Signal can't be opened here. Everything goes on as before.")"
}

# Signal's port is taken as soon as the old one lets go of it.
port_taken() {
  local before
  instead_of mautrix-signal "$now" <<END
/usr/bin/nc -lk 127.0.0.1 $((base + 3)) >/dev/null &
sleep 1
"$programs/real-mautrix-signal" "\$@"
END
  open_app 330
  as_before "it goes back"
  is "… and the window says nothing, but notes why" " yes" "$(said) $(noted "Signal did not start. Everything goes on as before.")"
  nothing_lost
  before="$(pids)"
  open_app 15
  is "… it doesn't try that again at every start" "$before" "$(pids)"
  repaired mautrix-signal; touch "$programs/inbox"
  open_app 60
  is "… but one that was put right does" "$all 7" "$(services) $(from "$mine/")"
}

# macOS ends a new program at its first start, which it sometimes does with one
# that took the place of another; launchd starts it again after ten seconds.
killed_once() {
  instead_of mautrix-signal "$now" <<END
[ -e "$home/started" ] || { touch "$home/started"; kill -9 \$\$; }
exec "$programs/real-mautrix-signal" "\$@"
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
  chflags uchg "$agents/$labels.mautrix-whatsapp.plist"
  open_app 30
  is "one that can't be taken back doesn't keep the others" "6 1" "$(from "$mine/") $(from "$other_app/")"
  is "… and the window says so, and notes why" "yes yes" "$([[ "$(said)" == *"New messages may not be arriving"* ]] && echo yes || said) $(noted "mautrix-whatsapp.plist can't be written")"
  chflags nouchg "$agents/$labels.mautrix-whatsapp.plist"
  open_app 60
  is "the installed app takes them back" "$all 7" "$(services) $(from "$mine/")"
  within 30 "… and they run" all_up
  nothing_lost
}

# The app is quit when all have moved, but one is broken.
quit_before_the_check() {
  local opened
  instead_of mautrix-signal "$now" <<<'exit 1'
  open_app 200 & opened=$!
  within 120 "all have moved, to a Signal that doesn't run" runs_from index "$mine/"
  cut_off "$mine/Contents/MacOS/"; wait $opened || true
  sleep 5
  open_app 240
  as_before "the next start notices and goes back"
  nothing_lost
}

# The old Signal takes its time to start, and the new one is broken.
slow_before() {
  launchctl bootout "gui/$uid/$labels.mautrix-signal"; sleep 2
  instead_of_the_old_signal <<<"[ \"\$1\" = --version ] || sleep 35; exec '$data/bin/mautrix-real' \"\$@\""
  launchctl bootstrap "gui/$uid" "$agents/$labels.mautrix-signal.plist"
  instead_of mautrix-signal "$now" <<<'exit 1'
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

# The same, but only from the moment when it has begun; and from when the copies have
# their folder, so that only the last step finds no room, which keeps the old `inbox`.
no_room_any_more() {
  local setup from
  for from in stage.json data/tuwunel/db/CURRENT; do
    env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
    until [[ -s "$kept/$from" ]]; do sleep 0.01; done
    chmod a-w "$kept"
    ! wait $setup || fail "it should have failed"
    is "it says so" yes "$(tail -1 "$top/said" | grep -q "before-app.* can't be written: Permission denied (os error 13). Everything goes on as before.\|inbox can't be moved to .*before-app: Permission denied (os error 13). Everything goes on as before." && echo yes || cat "$top/said")"
    as_before "it stays"
    chmod u+w "$kept"
  done
  open_app 60
  is "with room again it takes over" "$all 7" "$(services) $(from "$mine/")"
  within 30 "… and they run" all_up
  nothing_lost
}

power_cut() {
  local half
  cut_off_when tuwunel
  half="$(from "$mine/")"
  runs_from index "$data/bin/" || fail "the cut came too late"
  # As if it had come while the index was being copied. The old one runs on.
  mkdir -p "$kept/data"; rm -f "$kept/data/index.sqlite"*; echo "the index of that day" > "$kept/data/index.sqlite"
  sleep 15
  is "nobody goes on with it by themselves" "$half of 7" "$(from "$mine/") of 7"
  open_app 120
  is "the next start finishes it" "$all 7" "$(services) $(from "$mine/")"
  within 30 "… and they run" all_up
  nothing_lost
  is "… the copy is from when the old one stopped" "SQLite format 3 $room" "$(head -c 15 "$kept/data/index.sqlite") $(sql "$kept/data/index.sqlite" "SELECT room_id FROM places")"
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
  env "${moved[@]}" "$programs/inbox" setup --undo >/dev/null 2>&1 & undo=$!
  moves_to tuwunel "$data/bin/"
  cut_off "$programs/inbox setup"; wait $undo || true
  (( $(from "$mine/") > 0 )) || fail "the cut came too late"
  open_app 120
  as_before "the next start finishes going back"
  nothing_lost
  inbox setup 2>/dev/null
  is "asked to, the app takes over again" "$all 7" "$(services) $(from "$mine/")"
  inbox setup --undo >/dev/null
  as_before "… and there is still a way back"
}

# The new Signal changes its database, and then doesn't run. The old one doesn't
# open that any more. It gets no copy: nobody can say that the new one was never
# connected, and then the copy would cost the login.
migrated_and_failed() {
  local known; known="$(knows)"
  # Its folder is on another disk, with a link to it in the usual place.
  mv "$data/bridges/signal" "$home/elsewhere/signal"; ln -s "$home/elsewhere/signal" "$data/bridges/signal"
  instead_of mautrix-signal 99.1 <<<"$raise; exit 1"
  refused "Signal did not start. Nothing is lost, and a newer version of Corvy may put it right. A copy of everything from before is in $kept/data" inbox setup
  all_from_the_app
  is "… and nothing took the place of Signal's data" "" "$(ls "$kept" | grep replaced)"
  nothing_lost
  repaired mautrix-signal; newer_signal "$known"; touch "$programs/inbox"
  put_right "a new version puts it right"
  nothing_lost
}

# The new server changes its data and never answers. Nothing can have come since
# the copy, so the old one gets it.
server_migrated_and_failed() {
  server_that_fails
  refused "no answer after 120 seconds. Everything goes on as before." inbox setup
  as_before "it goes back, with the copy of the server's data"
  nothing_lost
  is "… and what the copy took the place of is still there" changed "$(cat "$kept"/replaced/*/tuwunel/db/CURRENT)"
}

# The same, but the power goes in between, and the server of the next version doesn't
# run either. Launchd has started the first one again since; for all we know it has
# answered. So the old one only gets a copy from right before the second, and the one
# from before the app stays the way out that somebody can take by hand.
server_nobody_watched() {
  server_that_fails
  cut_off_when tuwunel; server_starts
  within 30 "the new server has changed its data" grep -q changed "$current"
  repaired tuwunel; server_that_fails; touch "$programs/inbox"
  refused "nor put it back: the store for your chats did not start" inbox setup
  grep -q "A copy of everything from before is in $kept/data" "$top/said" || fail "it says: $(cat "$top/said")"
  is "… and where the copy is, which is from before the app" MANIFEST "$(cut -d- -f1 "$kept/data/tuwunel/db/CURRENT")"
  is "… and there is only one more" 1 "$(ls "$kept" "$kept/replaced" | grep -cx 'again\|[0-9][0-9]*')"
  stays "… and all are there"
  server_that_reads_it
  put_right "a new version that can read the data puts it right" 330
  nothing_lost
}

# On the way back from a server that never answered, the power goes when the old one
# runs again. What comes then isn't in the copy. And at the next start something has
# taken its port, which looks as if it didn't open its data.
old_server_ran_on() {
  local setup taken
  instead_of tuwunel 99.1 <<<'exit 1'
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  moves_to tuwunel "$mine/"; moves_to tuwunel "$data/bin/"
  cut_off "$programs/inbox setup"; wait $setup || true
  is "it was on the way back" going_back "$(stage)"
  server_starts
  one_more
  launchctl bootout "gui/$uid/$labels.tuwunel"; within 30 "its port is free" bash -c "! nc -z 127.0.0.1 $base"
  /usr/bin/nc -lk 127.0.0.1 $base >/dev/null & taken=$!
  server_starts
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  until grep -q "to the app again" "$top/said" || ! kill -0 $setup 2>/dev/null; do sleep 1; done
  repaired tuwunel; kill $taken
  wait $setup || fail "it says: $(cat "$top/said")"
  within 30 "all run" all_up
  is "… and nothing took the place of the server's data" "" "$(ls "$kept" | grep replaced)"
  nothing_lost
  still_the_last
}

# The new server never answers in time, and the power goes on the way back. Then it
# does come up. And the next start is cut off as well, when it has the old one's
# launchd file back.
server_came_late() {
  local setup
  newer_server "trap 'sleep 5; exit' TERM; end=\$((\$(date +%s) + 20))
until [ -e '$home/go' ]; do [ \$(date +%s) -lt \$end ] || exit 1; sleep 1; done"
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  moves_to tuwunel "$mine/"
  within 200 "it goes back" grep -q going_back "$kept/stage.json"
  cut_off "$programs/inbox setup"; wait $setup || true
  runs_from tuwunel "$mine/" || fail "the cut came too late"
  sleep 10; touch "$home/go"; server_starts
  one_more
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  moves_to tuwunel "$data/bin/"
  cut_off "$programs/inbox setup"; wait $setup || true
  is "… and was cut off twice" going_back "$(stage)"
  inbox setup 2>"$top/said" || fail "it says: $(cat "$top/said")"
  all_from_the_app
  within 30 "… and they run" all_up
  is "… and nothing took the place of the server's data" "" "$(ls "$kept" | grep replaced)"
  nothing_lost
  still_the_last
}

# The way there is cut off, and then there is another version. Its server answers, and a
# message comes, while WhatsApp takes its time. Then that server ends, leaves something
# that the old one doesn't open, and never answers again.
server_answered_once() {
  local setup
  cut_off_when tuwunel; server_starts
  instead_of mautrix-whatsapp "$now" <<END
until [ -e '$home/go' ]; do sleep 0.2; done
exec "$programs/real-mautrix-whatsapp" "\$@"
END
  newer_server "[ ! -e '$home/go' ] || exit 1"; touch "$programs/inbox"
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  within 60 "the server's data is copied once more" ls "$kept/again/tuwunel/db/CURRENT"
  within 30 "… and the new server is there" pgrep -f "$programs/real-tuwunel"
  one_more
  kill -0 $setup || fail "it was over before the server ended"
  touch "$home/go"
  launchctl kill TERM "gui/$uid/$labels.tuwunel"
  ! wait $setup || fail "it should have failed"
  grep -q "nor put it back: the store for your chats did not start" "$top/said" || fail "it says: $(cat "$top/said")"
  stays "it says that the server doesn't run"
  is "… nothing took the place of its data, and the copy is there" again "$(ls "$kept" | grep 'replaced\|again')"
  rm "$home/go"; repaired mautrix-whatsapp; touch "$programs/inbox"
  put_right "a new version puts it right" 330
  nothing_lost
  still_the_last
  is "… and then that copy goes" "" "$(ls "$kept" | grep again)"
}

# An update has a server that changes the data and never answers. The power goes while
# the app waits for it, and once more on the way back. Then the copy from right before
# the update is the only place with a message that a server opens. Nobody knows whether
# it lacks another one, so it isn't used; but it stays, and somebody can.
only_copy_stays() {
  local setup
  cut_off_when tuwunel; server_starts
  one_more
  server_that_fails; touch "$programs/inbox"
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  within 60 "the new server has changed its data" grep -q changed "$current"
  cut_off "$programs/inbox setup"; wait $setup || true
  server_starts
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  moves_to tuwunel "$data/bin/"
  cut_off "$programs/inbox setup"; wait $setup || true
  refused "A copy of everything from before is in $kept/data. A later one of your chats is in $kept/again" inbox setup
  stays "all are there"
  launchctl bootout "gui/$uid/$labels.tuwunel"; sleep 3
  mv "$data/tuwunel/db" "$home/"; cp -Rcp "$kept/again/tuwunel/db" "$data/tuwunel/"
  server_starts
  within 60 "the old server runs with it" matrix GET account/whoami
  still_the_last
  open_app 60
  as_before "the next start goes back"
  is "… and the copy goes" "" "$(ls "$kept" | grep again)"
  nothing_lost
}

# The way back from a server that never answers. The old one doesn't run either, but
# comes up for a moment while the networks move, and a message comes. A copy would be
# without it.
server_in_between() {
  local setup s
  # So that there is time for it: each takes four seconds to stop. After five,
  # launchd ends a program itself.
  for s in signal facebook instagram slack; do
    instead_of mautrix-$s "$now" <<END
"$programs/real-mautrix-$s" "\$@" &
trap 'sleep 4; kill \$!; wait; exit' TERM
wait
END
  done
  cut_off_when index; server_starts
  mv "$data/bin/tuwunel" "$data/bin/tuwunel-real"
  "$data/bin/tuwunel-real" --version >/dev/null  # macOS looks at it the first time
  cat > "$top/program" <<END
#!/bin/sh
[ "\$1" != --version ] || exec "$data/bin/tuwunel-real" "\$@"
[ ! -e "$home/over" ] || exit 1
i=0; until grep -q "<string>$data/bin/" "$agents/$labels.mautrix-whatsapp.plist"; do
  i=\$((i + 1)); [ \$i -lt 45 ] || exit 1; sleep 0.2
done
"$data/bin/tuwunel-real" "\$@" &
until [ -e "$home/over" ]; do sleep 0.2; done
kill \$!; wait; exit 1
END
  chmod +x "$top/program"; mv "$top/program" "$data/bin/tuwunel"
  instead_of tuwunel 99.1 <<<'exit 1'; touch "$programs/inbox"
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  moves_to mautrix-whatsapp "$data/bin/" 600
  until matrix GET account/whoami >/dev/null 2>&1; do runs_from mautrix-slack "$mine/" || fail "it came too late"; sleep 0.1; done
  say "Bees 2" >/dev/null
  runs_from mautrix-slack "$mine/" || fail "the message came too late"
  touch "$home/over"
  ! wait $setup || fail "it should have failed"
  grep -q "nor put it back: the store for your chats" "$top/said" || fail "it says: $(cat "$top/said")"
  mv "$data/bin/tuwunel-real" "$data/bin/tuwunel"
  open_app 60
  as_before "with a server that runs it is all as before"
  nothing_lost
  still_the_last
}

# The new server never answers, and the old Slack doesn't run any more. But the old
# server does. Nothing may take it away: not somebody who wants to go back, and not
# the next version, whose server doesn't run either.
old_server_is_better() {
  local setup server
  instead_of tuwunel 99.1 <<<'exit 1'
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  moves_to tuwunel "$mine/"
  mv "$data/bin/mautrix-slack" "$home/"
  printf '#!/bin/sh\nexit 1\n' > "$top/program"; chmod +x "$top/program"; mv "$top/program" "$data/bin/mautrix-slack"
  launchctl kill TERM "gui/$uid/$labels.mautrix-slack"
  ! wait $setup || fail "it should have failed"
  grep -q "nor put it back: Slack did not start" "$top/said" || fail "it says: $(cat "$top/said")"
  stays "all but Slack go on as before"
  one_more
  server="$(pids | grep -o 'tuwunel=.*')"
  refused "Going back did not work: Slack did not start" inbox setup --undo
  stays "… and still do"
  is "… the server without a break" "$server" "$(pids | grep -o 'tuwunel=.*')"
  still_the_last
  repaired tuwunel; server_that_fails; touch "$programs/inbox"
  refused "Going back did not work: Slack did not start" inbox setup
  is "the next version has tried it" yes "$(grep -q "nor does the app's server run, back again" "$top/said" && echo yes || cat "$top/said")"
  stays "… and they still do"
  still_the_last
  mv "$home/mautrix-slack" "$data/bin/"
  open_app 60
  as_before "with a Slack that runs it is all as before"
  nothing_lost
  still_the_last
}

# The new server works, and only it opens its data from then on. Slack doesn't run. In
# the next version it does, but the server is busy with its data for a while at first,
# and ends once in the middle of that.
server_that_answered() {
  local setup
  newer_server; instead_of mautrix-slack "$now" <<<'sleep 40; exit 1'
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  moves_to index "$mine/"
  one_more
  ! wait $setup || fail "it should have failed"
  is "it says so" yes "$(grep -q "Slack did not start. Nothing is lost" "$top/said" && echo yes || cat "$top/said")"
  all_from_the_app
  nothing_lost
  still_the_last
  repaired mautrix-slack; repaired tuwunel
  newer_server "[ -e '$home/until' ] || echo \$((\$(date +%s) + 150)) > '$home/until'
while [ \$(date +%s) -lt \$(cat '$home/until') ]; do
  sleep 1
  [ -e '$home/ended' ] || [ \$(date +%s) -lt \$((\$(cat '$home/until') - 70)) ] || { touch '$home/ended'; exit 1; }
done"
  touch "$programs/inbox"
  put_right "a new version puts it right, and gets the time that takes" 330
  is "… also if it ends once" yes "$([[ -e "$home/ended" ]] && echo yes)"
  still_the_last
}

# The way there is cut off, and the app is updated before it goes on: to one that
# changes Signal's database, and whose Slack is broken. The old Signal doesn't open
# that any more, so there is no way back; and what the new one wrote stays.
updated_meanwhile() {
  local setup
  cut_off_when tuwunel
  newer_signal; instead_of mautrix-slack "$now" <<<'exit 1'; touch "$programs/inbox"
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  moves_to index "$mine/"
  sleep 12  # Signal has changed its database
  since
  ! wait $setup || fail "it should have failed"
  is "it says so" yes "$(grep -q "Slack did not start. Nothing is lost" "$top/said" && echo yes || cat "$top/said")"
  all_from_the_app
  nothing_lost
  still_there
  refused "Slack did not start. Nothing is lost, and a newer version of Corvy may put it right" inbox setup
  is "… and stays that" 7 "$(from "$mine/")"
  repaired mautrix-slack
  put_right "a new version puts it right"
  nothing_lost
  still_there
}

# The same with the server, which has moved already, and has written to its data
# since the copy was made. This one gets a copy from right before the update.
newer_server_meanwhile() {
  cut_off_when tuwunel
  server_starts
  one_more
  server_that_fails; touch "$programs/inbox"
  refused "no answer after 120 seconds. Everything goes on as before." inbox setup
  as_before "it goes back, with the copy of the server's data"
  nothing_lost
  still_the_last
}

# On the way back the power goes when the server's data is set aside and the copy
# isn't in its place yet. The disk was full: stage.json still says that it moves. And
# the clock was wrong before: what is set aside seems to be older than the copy.
cut_off_from_the_data() {
  local aside
  cut_off_when index
  within 60 "the server answers" matrix GET account/whoami
  say "Bees 2" >/dev/null
  launchctl bootout "gui/$uid/$labels.tuwunel"; sleep 6
  aside="$kept/replaced/$(($(date +%s) - 86400))"; mkdir -p "$aside"
  mv "$data/tuwunel" "$aside/"
  cp "$kept/$labels.tuwunel.plist" "$agents/"
  put_right "the next start finishes it"
  nothing_lost
  still_the_last
}

# The server's data is set aside, and then the copy can't be moved to its place.
copy_that_stays() {
  local setup
  server_that_fails
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  moves_to tuwunel "$mine/"
  chflags uchg "$kept/data"  # what is in it can be read, but not taken out
  ! wait $setup || fail "it should have failed"
  grep -q "the server doesn't open its data any more" "$top/said" || fail "the copy was not to come: $(cat "$top/said")"
  grep -q "nor put it back: .*the store for your chats did not start" "$top/said" || fail "it says: $(cat "$top/said")"
  is "it doesn't go to an app without a server" "$all 7" "$(services) $(from "$data/bin/")"
  is "… and the data is where it was" changed "$(cat "$current")"
  chflags nouchg "$kept/data"
  server_that_reads_it
  put_right "a new version that can read the data puts it right" 330
  nothing_lost
}

# As updated_meanwhile, and the old Slack doesn't run any more either: something has
# taken its port.
no_way_back() {
  local setup taken
  newer_signal; instead_of mautrix-slack "$now" <<<'exit 1'
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  moves_to mautrix-slack "$mine/"
  within 20 "Slack's port is taken" bash -c "! nc -z 127.0.0.1 $((base + 7))"
  /usr/bin/nc -lk 127.0.0.1 $((base + 7)) >/dev/null & taken=$!
  moves_to index "$mine/"
  sleep 12  # Signal has changed its database
  since
  ! wait $setup || fail "it should have failed"
  kill $taken
  is "it says so" yes "$(grep -q "going back failed, to the app again: Signal and Slack did not start" "$top/said" && grep -q "Slack did not start. Nothing is lost" "$top/said" && echo yes || cat "$top/said")"
  all_from_the_app
  nothing_lost
  still_there
  repaired mautrix-slack
  put_right "a new version puts it right"
  nothing_lost
  still_there
}

# The new Signal is newer, but the old one still opens its database, only slower
# than the three minutes it gets. What came since must not go.
only_slow() {
  instead_of_the_old_signal <<<"[ \"\$1\" = --version ] || [ ! -e '$home/busy' ] || sleep 200; exec '$data/bin/mautrix-real' \"\$@\""
  instead_of mautrix-signal 99.1 <<END
/usr/bin/sqlite3 -cmd '.timeout 9000' '$database' "INSERT OR REPLACE INTO kv_store (bridge_id, key, value) VALUES ('test', 'since the app', 'there')"
touch "$home/busy"
exec "$programs/real-mautrix-signal" "\$@"
END
  instead_of mautrix-slack "$now" <<<'exit 1'
  refused "Slack did not start. Everything goes on as before." inbox setup
  as_before "it goes back"
  still_there
  nothing_lost
}

# One can't be put back: the others are all the same.
one_stays() {
  local setup file="$agents/$labels.mautrix-whatsapp.plist"
  instead_of mautrix-slack "$now" <<<'exit 1'
  env "${moved[@]}" "$programs/inbox" setup 2>"$top/said" & setup=$!
  within 120 "all have moved, to a Slack that doesn't run" runs_from index "$mine/"
  chflags uchg "$file"
  ! wait $setup || fail "it should have failed"
  is "all but WhatsApp are back" "$all 6 1" "$(services) $(from "$data/bin/") $(from "$mine/")"
  within 30 "… and they run, WhatsApp as well" all_up
  is "… and it says so" yes "$(grep -q "nor put it back: .*mautrix-whatsapp.plist can't be written" "$top/said" && echo yes || cat "$top/said")"
  chflags nouchg "$file"
  open_app 60
  as_before "the next start puts it back"
  nothing_lost
}

# The app is quit while Signal, which takes its time to stop, is stopped.
quit_in_between() {
  local stopping="$home/stopping" opened app_pid
  launchctl bootout "gui/$uid/$labels.mautrix-signal"; sleep 2
  instead_of_the_old_signal <<END
[ "\$1" != --version ] || exec "$data/bin/mautrix-real" "\$@"
"$data/bin/mautrix-real" "\$@" &
trap 'touch "$stopping"; sleep 15; kill \$!; wait; exit' TERM
wait
END
  launchctl bootstrap "gui/$uid" "$agents/$labels.mautrix-signal.plist"
  within 30 "Signal runs" nc -z 127.0.0.1 $((base + 3))
  open_app 120 & opened=$!
  within 60 "the app stops it" ls "$stopping"
  # As ⌘Q does. Not by the app's name or id: another Corvy may be open here.
  app_pid="$(pgrep -f "$mine/Contents/MacOS/")"
  osascript -l JavaScript -e "ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier($app_pid).terminate" >/dev/null
  wait $opened || true
  is "it was quit in the middle" "moving" "$(stage)"
  (( $(from "$data/bin/") > 0 )) || fail "too late"
  sleep 20  # by now it has stopped
  is "… none of them stays stopped" "$all" "$(services)"
  within 30 "… and they run" all_up
  instead_of mautrix-slack "$now" <<<"sleep 20; exec '$programs/real-mautrix-slack' \"\$@\""
  open_app 12
  is "the next start goes on with it, and the window says nothing" "moving " "$(stage) $(said)"
  open_app 90
  is "… until it is done" "moved $all 7" "$(stage) $(services) $(from "$mine/")"
  nothing_lost
}

# Everything has run from the app for a while, and then a new version of it has
# a Signal that doesn't run.
updated_to_a_broken_one() {
  inbox setup 2>/dev/null
  open_app 15
  is "all run from the app, and the window has nothing to say about that" "$all 7 " "$(services) $(from "$mine/") $(said)"
  instead_of mautrix-signal "$now" <<<'exit 1'; touch "$programs/inbox"
  open_app 190
  is "the window says what is missing since the update" yes "$([[ "$(said)" == *"No new messages are arriving from Signal."* ]] && echo yes || said)"
  refused "Signal did not start after Corvy was updated" inbox setup
  mv "$agents/$labels.mautrix-signal.plist" "$home/"; launchctl bootout "gui/$uid/$labels.mautrix-signal"; sleep 3
  open_app 15
  is "… but not once Signal is removed" "" "$(said)"
  mv "$home/$labels.mautrix-signal.plist" "$agents/"; launchctl bootstrap "gui/$uid" "$agents/$labels.mautrix-signal.plist"
  repaired mautrix-signal; touch "$programs/inbox"
  open_app 90
  within 5 "the next version puts it right" all_up
  is "… and the window no longer says so" "" "$(said)"
  nothing_lost
}

# Somebody wants to take Corvy away while it moves.
removed_meanwhile() {
  local setup
  env "${moved[@]}" "$programs/inbox" setup 2>/dev/null & setup=$!
  moves_to mautrix-whatsapp "$mine/"
  inbox uninstall --services || fail "it was sent away"
  # Nothing was taken away under it: it ended well, and only then it was this one's turn.
  wait $setup || fail "the setup failed"
  is "it waits until that is done" moved "$(stage)"
  within 20 "… and then they are gone" bash -c "! launchctl list | grep -q '$labels'"
  inbox setup "${networks[@]}" 2>/dev/null
  within 30 "set up again, all run" all_up
  nothing_lost
}

# Somebody deletes everything while the open app waits, because an account is being
# connected.
deleted_while_it_waits() {
  local opened login
  python3 -c 'import fcntl, sys, time; f = open(sys.argv[1], "a"); fcntl.flock(f, fcntl.LOCK_SH); time.sleep(90)' "$data/login.lock" & login=$!
  sleep 1
  open_app 45 & opened=$!
  within 60 "the app is open" pgrep -f "$mine/Contents/MacOS/"
  sleep 10
  is "it waits" 7 "$(from "$data/bin/")"
  # As --everything does, all of it with nobody else at it, but not into the Trash of
  # whoever runs this. `uninstall --services` before that would leave a gap: an app that
  # opens in it sets everything up again, as it should.
  mkdir "$home/trash"
  python3 - "$home/trash" "$agents" "$data" "$secrets" "$logs" <<'EOF'
import fcntl, glob, os, subprocess, sys, time
trash, agents, *folders = sys.argv[1:]
def launchctl(what, plist):
    service = "gui/%d/%s" % (os.getuid(), os.path.basename(plist)[:-len(".plist")])
    return subprocess.run(["launchctl", what, service], capture_output=True).returncode
lock = open(folders[0] + "/setup.lock", "a"); fcntl.flock(lock, fcntl.LOCK_EX)
plists = glob.glob(agents + "/*.plist")
for plist in plists: os.remove(plist); launchctl("bootout", plist)
for plist in plists:
    while launchctl("print", plist) == 0: time.sleep(0.2)
for folder in folders: os.rename(folder, trash + "/" + folder.split("/")[-2])
EOF
  wait $opened; kill $login
  is "Corvy doesn't come back, empty" "" "$(services)$(ls "$agents" "$home/data" "$home/secrets" "$home/logs" | grep local-inbox)"
}

# The app is replaced by one without the server and the bridges, as `tauri build`
# alone makes it.
without_programs() {
  local before
  inbox setup 2>/dev/null
  before="$(pids)"
  mv "$programs" "$home/programs"
  sleep 150  # longer than it takes to believe that an app is gone
  is "what runs goes on" "7 $before" "$(from "$mine/") $(pids)"
  open_app 15
  is "… and the window says what is wrong" yes "$([[ "$(said)" == *"Corvy is damaged. Install it again."* ]] && echo yes || said)"
  is "… and leaves them alone" "7 $before" "$(from "$mine/") $(pids)"
  mv "$home/programs" "$programs"
  mv "$mine" "$home/away"
  within 200 "an app that is gone does stop them" bash -c "! ls '$agents'/*.plist"
  mv "$home/away" "$mine"
}

# Somebody goes back, but only the new Signal knows the database.
migrated_and_undone() {
  local before
  newer_signal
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

# The login to the server is lost. The window shows its first screen then, as if
# there was nothing yet; but it is taken over like any other.
login_lost() {
  local before; before="$(pids)"
  rm "$secrets/owner.json"; mv "$secrets/owner-password" "$home/"
  refused "their password is missing or wrong. Nothing is lost: put $secrets/owner-password back" inbox setup
  is "… and no new one is made" "" "$(ls "$secrets" | grep owner)"
  echo wrong > "$secrets/owner-password"
  refused "their password is missing or wrong" inbox setup
  mv "$home/owner-password" "$secrets/"
  instead_of mautrix-signal 1.0 <<<'exit 1'
  refused "what runs for Signal is newer than what the app has. Everything goes on as before." inbox setup
  is "… and nothing was touched" "$before 7" "$(pids) $(from "$data/bin/")"
  repaired mautrix-signal; rm "$secrets/owner.json"
  inbox setup 2>/dev/null
  is "the app takes over" "moved $all 7" "$(stage) $(services) $(from "$mine/")"
  is "… with a copy" yes "$([[ -s "$kept/data/tuwunel/db/CURRENT" ]] && echo yes)"
  sums="$(sums)" device="$(matrix GET account/whoami | jq -r .device_id)"
  nothing_lost
  inbox setup --undo
  as_before "… and there is a way back"
}

cases=("$@")
(( $# )) || cases=(not_opened port_taken killed_once another_copy quit_before_the_check slow_before dead_before no_room no_room_any_more
  power_cut power_cut_on_the_way_back migrated_and_failed server_migrated_and_failed server_nobody_watched server_that_answered
  old_server_ran_on server_came_late server_answered_once old_server_is_better only_copy_stays server_in_between
  migrated_and_undone newer_than_the_app updated_meanwhile newer_server_meanwhile cut_off_from_the_data copy_that_stays no_way_back
  only_slow one_stays quit_in_between updated_to_a_broken_one removed_meanwhile deleted_while_it_waits without_programs login_lost)
bad=()
for c in "${cases[@]}"; do
  echo "--- ${c//_/ }"
  # Not in an `if`: there, a command that fails wouldn't end the case.
  set +e; (set -e; trap - EXIT; fresh; "$c"); r=$?; set -e
  (( r == 0 )) || { bad+=("$c"); [[ -n "${KEEP_GOING:-}" ]] || break; }
done
(( ${#bad[@]} == 0 )) || { echo "went wrong: ${bad[*]}" >&2; exit 1; }
echo "all right"
