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
if ! $check_only && grep -qs "\.app/Contents/Helpers/" "$(plist_path tuwunel)"; then
  echo "Corvy runs from the app here and is updated with it. What this would build, nobody would run." >&2
  exit 1
fi

latest() { gh release view -R "$1" --json tagName -q .tagName 2>/dev/null \
  || curl -fsSL "https://api.github.com/repos/$1/releases/latest" | jq -r .tag_name; }

# The commit a tag stands for; an annotated tag has it under "^{}".
commit_of() { git ls-remote "https://github.com/$1.git" "refs/tags/$2" "refs/tags/$2^{}" | tail -1 | cut -f1; }

changed=()
bump() {  # VAR REPO WHAT
  local cur="${!1}" new; new="$(latest "$2")"
  if [[ -n "$new" && "$new" != "$cur" ]]; then
    echo "$3: $cur -> $new"
    changed+=("$3")
    $check_only && return
    local commit; commit="$(commit_of "$2" "$new")"
    [[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "no commit found for $2 $new" >&2; exit 1; }
    sed -i '' -e "s/^$1=.*/$1=$new/" -e "s/^${1%_VERSION}_COMMIT=.*/${1%_VERSION}_COMMIT=$commit/" "$here/versions.env"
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
    ~/.local/bin/build-slot run --name "Corvy: update tuwunel" -- "$here/scripts/build-tuwunel.sh" 2>/dev/null \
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
