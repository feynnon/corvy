# Shared helpers for the scripts. Source it, don't run it.
# shellcheck shell=bash

DATA="${LOCAL_INBOX_DATA:-$HOME/Library/Application Support/local-inbox}"
BIN="${LOCAL_INBOX_BIN:-$DATA/bin}"
SECRETS="${LOCAL_INBOX_SECRETS:-$HOME/.config/local-inbox}"
LOGS="${LOCAL_INBOX_LOGS:-$HOME/Library/Logs/local-inbox}"
# `inbox setup` notes the port if the usual one was taken.
HS="http://127.0.0.1:$(cat "$DATA/port" 2>/dev/null || echo 29300)"
LABEL_PREFIX="${LOCAL_INBOX_LABELS:-org.local-inbox}"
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

# A bridge with a folder in bridges/ is started by ours. Which state of that folder this is:
# scripts/build-bridges.sh writes it into the program.
made_of() { (export LC_ALL=C; cd "$here/bridges/$1" && cat ./* | shasum -a 256 | cut -c1-40); }

# is_from_here PROGRAM BRIDGE: whether it is there, at the commit in versions.env and with
# what is in bridges/ now. An older one works, but says nothing about what is missing.
is_from_here() {
  local has; has="$(commit_for "$2")"
  [[ -x "$1" && -n "$has" ]] && /usr/bin/grep -qF "$has" "$1" || return 1
  [[ -d "$here/bridges/$2" ]] || return 0
  has="$(made_of "$2")"
  [[ -n "$has" ]] && /usr/bin/grep -qF "$has" "$1"
}

plist_path() { echo "${LOCAL_INBOX_AGENTS:-$HOME/Library/LaunchAgents}/$LABEL_PREFIX.$1.plist"; }

restart_agent() { launchctl kickstart -k "gui/$(id -u)/$LABEL_PREFIX.$1"; }

wait_for_server() {
  for _ in $(seq 1 60); do
    curl -fsS "$HS/_matrix/client/versions" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "Tuwunel did not come up; see $LOGS/tuwunel.out.log" >&2
  return 1
}
