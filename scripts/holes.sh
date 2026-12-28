#!/usr/bin/env bash
# Looks for known holes in the libraries Corvy is built from.
#
#   scripts/holes.sh          our own (Rust); part of the merge gate
#   scripts/holes.sh --all    also the bridges installed here, and newer releases
#                             of them and of the server. Says only what changed
#                             since the last time, for a check once a week.
#
# Ends with 0 if none is known (--all: if nothing is new), 1 if there is
# something to read, 3 if it could not look, for example without network. The
# lists come from rustsec.org and vuln.go.dev; nothing about us goes there.
set -uo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
GOVULNCHECK=golang.org/x/vuln/cmd/govulncheck@v1.11.0
last="${LOCAL_INBOX_HOLES:-$HOME/.cache/local-inbox/holes.txt}"
cd "$here"

found=0 blind=0
not_checked() { echo "NOT CHECKED: $1" >&2; blind=1; }

libraries() {
  local out
  if ! command -v cargo-deny >/dev/null; then
    not_checked "Corvy's libraries. cargo-deny is missing: cargo install --locked cargo-deny"
  elif ! out="$(cargo fetch --locked 2>&1)"; then
    not_checked "Corvy's libraries. They didn't load: $(tail -1 <<<"$out")"
  elif ! out="$(cargo deny fetch db 2>&1)"; then
    not_checked "Corvy's libraries. The list of known holes didn't load (no network?): $(tail -1 <<<"$out")"
  elif out="$(cargo deny --offline check advisories sources 2>&1)"; then
    echo "Corvy's libraries: no known hole"
  else
    echo "Corvy's libraries:"; echo "$out"; found=1
  fi
}

bridges() {
  local program name out
  for program in "$BIN"/mautrix-*; do
    [[ -x "$program" ]] || continue
    name="$(basename "$program")"
    out="$(go run "$GOVULNCHECK" -mode=binary "$program" 2>&1)"
    case "$out" in
      *"No vulnerabilities found"*) echo "$name: no known hole" ;;
      *"Vulnerability #"*)
        sed -nE "s/^Vulnerability #[0-9]+: (.*)/$name: \1/p; s/^ +Fixed in: (.*)/$name:   fixed in \1/p" <<<"$out" ;;
      *) not_checked "$name. $(tail -1 <<<"$out")" ;;
    esac
  done
}

releases() { scripts/update.sh --check || not_checked "newer releases"; }

if [[ "${1:-}" != --all ]]; then
  libraries
  (( found )) && exit 1
  (( blind )) && exit 3
  exit 0
fi

new="$(mktemp)"; trap 'rm -f "$new"' EXIT
{ libraries; bridges; releases; } > "$new"
if (( blind )); then echo "Could not look everywhere, so nothing is known about what is new." >&2; exit 3; fi
mkdir -p "$(dirname "$last")"; touch "$last"
if cmp -s "$last" "$new"; then echo "nothing new (all of it: $last)"; exit 0; fi
diff "$last" "$new" | sed -n 's/^> /new:  /p; s/^< /gone: /p'
cp "$new" "$last"
exit 1
