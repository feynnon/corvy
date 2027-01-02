#!/usr/bin/env bash
# Says whether Corvy can still ask a bridge which two ids are one person. It needs that to
# lock a chat under both (crates/inbox/src/locks.rs), and the only one who knows is the
# bridge's own database. If a new version called its table otherwise, every new chat would be
# locked without a word. So this puts the questions of locks.rs to the table as the bridge's
# sources make it. build-bridges.sh runs it before it builds one.
#
#   scripts/check-bridge.sh whatsapp|signal FOLDER-WITH-ITS-SOURCES
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
bridge="${1:?usage: scripts/check-bridge.sh whatsapp|signal FOLDER}" src="${2:?which folder?}"
case "$bridge" in
  whatsapp)
    table=whatsmeow_lid_map
    (cd "$src" && go mod download go.mau.fi/whatsmeow)
    schema="$(cd "$src" && go list -m -f '{{.Dir}}' go.mau.fi/whatsmeow)/store/sqlstore/upgrades/00-latest-schema.sql" ;;
  signal) table=signalmeow_recipients schema="$src/pkg/signalmeow/store/upgrades/00-latest.sql" ;;
  *) exit 0 ;; # the others have one id for each
esac
made="$(sed -n "/^CREATE TABLE $table (/,/^);/p" "$schema" || true)"
# One for each direction.
asks="$(grep -oE "\"SELECT [a-z_]+ FROM $table [^\"]+\"" "$here/crates/inbox/src/locks.rs" | tr -d '"' | sed 's/$/;/' || true)"
if [[ -z "$made" || "$(wc -l <<<"$asks")" -ne 2 ]] || ! sqlite3 -bail :memory: "$made $asks"; then
  echo "mautrix-$bridge keeps somewhere else which ids are one person; it was in $table. Look where, and tell locks.rs (other_name)." >&2
  exit 1
fi
