# Shared helpers for the scripts. Source it, don't run it.
# shellcheck shell=bash

DATA="${LOCAL_INBOX_DATA:-$HOME/Library/Application Support/local-inbox}"
BIN="${LOCAL_INBOX_BIN:-$DATA/bin}"
SECRETS="${LOCAL_INBOX_SECRETS:-$HOME/.config/local-inbox}"
LOGS="${LOCAL_INBOX_LOGS:-$HOME/Library/Logs/local-inbox}"
HS="http://127.0.0.1:29300"
LABEL_PREFIX="org.local-inbox"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

port_for() {
  case "$1" in
    linkedin) echo 29301 ;; whatsapp) echo 29302 ;; signal) echo 29303 ;;
    telegram) echo 29304 ;; facebook) echo 29305 ;; instagram) echo 29306 ;;
    slack) echo 29307 ;;
    *) echo "no port for $1" >&2; return 1 ;;
  esac
}

# Bridges are named after their network. Two of them share a repository.
repo_for() { case "$1" in facebook|instagram) echo meta ;; *) echo "$1" ;; esac; }
version_for() { local v="MAUTRIX_$(repo_for "$1" | tr a-z A-Z)_VERSION"; echo "${!v}"; }
commit_for() { local v="MAUTRIX_$(repo_for "$1" | tr a-z A-Z)_COMMIT"; echo "${!v}"; }

# at_commit FOLDER COMMIT: stops unless the source there is the pinned one.
at_commit() {
  local is; is="$(git -C "$1" rev-parse HEAD)"
  [[ -n "$2" && "$is" == "$2" ]] && return
  echo "$1 is at $is, but versions.env has ${2:-no commit}. If the tag was moved, find out why before building it." >&2
  return 1
}

# Messages to copy into a chat when the bridge first creates it. Standard
# Matrix servers can't insert older history later, so this is the only chance.
backfill_for() {
  case "$1" in
    whatsapp) echo 5000 ;; *) echo 500 ;;
  esac
}

# secret NAME [BYTES]: print the secret, creating it (mode 600) if missing.
secret() {
  local f="$SECRETS/$1"
  if [[ ! -s "$f" ]]; then
    local v; v="$(openssl rand -hex "${2:-40}")"
    (umask 077 && printf '%s' "${v:0:${2:-40}}" > "$f")
  fi
  cat "$f"
}

# fill TEMPLATE: print it with @VARS@ replaced from the environment and the
# secrets store.
fill() {
  local DOUBLEPUPPET_TOKEN DOUBLEPUPPET_HS_TOKEN DOUBLEPUPPET_LOCALPART
  DOUBLEPUPPET_TOKEN="$(secret doublepuppet-as-token)"
  DOUBLEPUPPET_HS_TOKEN="$(secret doublepuppet-hs-token)"
  DOUBLEPUPPET_LOCALPART="$(secret doublepuppet-localpart 12)"
  sed -e "s|@DATA@|$DATA|g" -e "s|@SECRETS@|$SECRETS|g" -e "s|@LOGS@|$LOGS|g" \
      -e "s|@PORT@|${PORT:-}|g" -e "s|@NAME@|${NAME:-}|g" -e "s|@BACKFILL@|${BACKFILL:-}|g" \
      -e "s|@PROVISIONING_SECRET@|${PROVISIONING_SECRET:-}|g" \
      -e "s|@TELEGRAM_API_ID@|${TELEGRAM_API_ID:-}|g" -e "s|@TELEGRAM_API_HASH@|${TELEGRAM_API_HASH:-}|g" \
      -e "s|@DOUBLEPUPPET_TOKEN@|$DOUBLEPUPPET_TOKEN|g" \
      -e "s|@DOUBLEPUPPET_HS_TOKEN@|$DOUBLEPUPPET_HS_TOKEN|g" \
      -e "s|@DOUBLEPUPPET_LOCALPART@|$DOUBLEPUPPET_LOCALPART|g" "$1"
}

plist_path() { echo "$HOME/Library/LaunchAgents/$LABEL_PREFIX.$1.plist"; }

# agent NAME PROGRAM ARGS…: write a launchd agent that keeps PROGRAM running
# (from the current directory) and (re)load it. Not in launchd's Background
# class: on a busy Mac that let the bridges wait 10 s for the processor.
agent() {
  local name="$1"; shift
  local label="$LABEL_PREFIX.$name" plist args=""
  plist="$(plist_path "$name")"
  for a in "$@"; do args+="    <string>$(printf '%s' "$a" | sed 's/&/\&amp;/g; s/</\&lt;/g')</string>"$'\n'; done
  mkdir -p "$(dirname "$plist")" "$LOGS"
  cat > "$plist.tmp" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key>
  <array>
$args  </array>
  <key>WorkingDirectory</key><string>$PWD</string>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>10</integer>
  <key>ProcessType</key><string>Standard</string>
  <key>StandardOutPath</key><string>$LOGS/$name.out.log</string>
  <key>StandardErrorPath</key><string>$LOGS/$name.out.log</string>
</dict>
</plist>
EOF
  if [[ -f "$plist" ]] && cmp -s "$plist" "$plist.tmp" && launchctl print "gui/$(id -u)/$label" >/dev/null 2>&1; then
    rm "$plist.tmp"
    return
  fi
  mv "$plist.tmp" "$plist"
  launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
  # bootout returns before the old process is gone; loading too early fails
  # with "Input/output error".
  local try
  for try in $(seq 1 60); do
    launchctl print "gui/$(id -u)/$label" >/dev/null 2>&1 || break
    sleep 0.5
  done
  for try in 1 2 3 4 5; do
    launchctl bootstrap "gui/$(id -u)" "$plist" 2>/dev/null && break
    [[ $try == 5 ]] && { echo "could not start $label" >&2; return 1; }
    sleep 1
  done
  echo "started $label"
}

restart_agent() { launchctl kickstart -k "gui/$(id -u)/$LABEL_PREFIX.$1"; }

wait_for_server() {
  for _ in $(seq 1 60); do
    curl -fsS "$HS/_matrix/client/versions" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "Tuwunel did not come up; see $LOGS/tuwunel.out.log" >&2
  return 1
}

# Create @owner:inbox.localhost with the registration token and keep its
# credentials in $SECRETS/owner.json.
register_owner() {
  local token password session reply
  token="$(secret registration-token)"
  password="$(secret owner-password)"
  session="$(curl -sS -X POST "$HS/_matrix/client/v3/register" -H 'Content-Type: application/json' \
    -d '{"username":"owner","password":"x"}' | jq -r '.session // empty')"
  reply="$(jq -n --arg p "$password" --arg t "$token" --arg s "$session" \
    '{username:"owner", password:$p, initial_device_display_name:"Corvy",
      auth:{type:"m.login.registration_token", token:$t, session:$s}}' |
    curl -sS -X POST "$HS/_matrix/client/v3/register" -H 'Content-Type: application/json' -d @-)"
  if ! jq -e '.access_token' >/dev/null <<<"$reply"; then
    echo "could not create the owner account: $(jq -c '{errcode,error}' <<<"$reply")" >&2
    return 1
  fi
  (umask 077 && jq --arg hs "$HS" '{homeserver:$hs, user_id, access_token, device_id}' <<<"$reply" > "$SECRETS/owner.json")
  echo "created $(jq -r .user_id <<<"$reply")"
}
