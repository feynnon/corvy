#!/usr/bin/env bash
# Run before every push: fails if tracked files hold anything personal or
# secret. Add private words (names, numbers) one per line to
# ~/.config/local-inbox/private-words; that file never enters the repo.
# With a BASE (origin/main), it also reads what each commit since then added,
# and its message: something taken out again later would still be public.
#
#   scripts/privacy-check.sh [BASE]
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
bad=0
added=""
if [[ -n "${1:-}" ]]; then
  added=$(mktemp); trap 'rm -f "$added"' EXIT
  git log -p --no-color --no-ext-diff --format='+++ %h%n+%B' "$1..HEAD" -- . ':!scripts/privacy-check.sh' | grep '^+' > "$added" || true
fi
files=$(git ls-files; git diff --cached --name-only)
check() {  # PATTERN WHY
  local hits
  hits=$(echo "$files" | sort -u | xargs grep -nIE -- "$1" 2>/dev/null | grep -v '^scripts/privacy-check.sh:' || true)
  if [[ -n "$added" ]]; then hits+=$(grep -IE -- "$1" "$added" | sed 's/^/a commit adds: /' || true); fi
  if [[ -n "$hits" ]]; then echo "✗ $2:"; echo "$hits" | head -20; bad=1; fi
}
check '(syt_|gho_|ghp_|xox[bp]-|sk-[a-zA-Z0-9]{20})' 'token-like strings'
check 'li_at=|JSESSIONID=ajax' 'LinkedIn session cookies'
check '\+49 ?1[5-7][0-9]|\b01[5-7][0-9] ?[0-9]{6,}' 'German mobile numbers'
check '/Users/[a-z]+/' 'home directory paths'
if [[ -f "$HOME/.config/local-inbox/private-words" ]]; then
  while IFS= read -r w; do
    [[ -z "$w" || "$w" == \#* ]] && continue
    check "$(printf '%s' "$w" | sed 's/[][\.*^$/]/\\&/g')" "private word"
  done < "$HOME/.config/local-inbox/private-words"
fi
for f in $(echo "$files" | sort -u); do
  case "$f" in *.sqlite|*.db|*.db-wal|owner.json|*.env.local) echo "✗ data file tracked: $f"; bad=1 ;; esac
done
[[ $bad -eq 0 ]] && echo "privacy check: clean"
exit $bad
