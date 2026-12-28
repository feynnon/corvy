#!/usr/bin/env bash
# Move the pins in versions.env to the newest upstream releases, rebuild what
# changed and restart it. Upstream code is never patched.
#
# Usage: scripts/update.sh [--check]     (--check: only show what is newer)
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
source "$here/versions.env"
check_only=false; [[ "${1:-}" == "--check" ]] && check_only=true

latest() { gh release view -R "$1" --json tagName -q .tagName 2>/dev/null \
  || curl -fsSL "https://api.github.com/repos/$1/releases/latest" | jq -r .tag_name; }

changed=()
bump() {  # VAR REPO WHAT
  local cur="${!1}" new; new="$(latest "$2")"
  if [[ -n "$new" && "$new" != "$cur" ]]; then
    echo "$3: $cur -> $new"
    changed+=("$3")
    $check_only || sed -i '' "s/^$1=.*/$1=$new/" "$here/versions.env"
  else
    echo "$3: $cur (newest)"
  fi
}
bump TUWUNEL_VERSION matrix-construct/tuwunel tuwunel
for r in linkedin whatsapp signal telegram meta slack; do
  bump "MAUTRIX_$(echo $r | tr a-z A-Z)_VERSION" "mautrix/$r" "$r"
done
$check_only && exit 0
[[ ${#changed[@]} -eq 0 ]] && exit 0

for c in "${changed[@]}"; do
  if [[ "$c" == tuwunel ]]; then
    ~/.local/bin/build-slot run --name "local-inbox: update tuwunel" -- "$here/scripts/build-tuwunel.sh" 2>/dev/null \
      || "$here/scripts/build-tuwunel.sh"
    restart_agent tuwunel
  else
    for b in linkedin whatsapp signal telegram facebook instagram slack; do
      [[ "$(repo_for "$b")" == "$c" && -x "$BIN/mautrix-$b" ]] || continue
      "$here/scripts/build-bridges.sh" "$b"
      [[ -f "$(plist_path "mautrix-$b")" ]] && restart_agent "mautrix-$b"
    done
  fi
done
echo "Updated: ${changed[*]}. Commit versions.env."
