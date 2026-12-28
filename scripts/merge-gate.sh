#!/usr/bin/env bash
# What a branch passes before it goes onto main. Run it in the branch's
# checkout, after bringing main in. Each failure names its cause.
#
#   scripts/merge-gate.sh [BASE]        # BASE defaults to origin/main
set -uo pipefail
cd "$(git rev-parse --show-toplevel)"
base="${1:-origin/main}"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:/opt/homebrew/bin:$HOME/.bun/bin:$PATH"
failed=()
run() {  # NAME COMMAND...
  local name="$1" out; shift
  printf '%-34s' "$name"
  if out=$("$@" 2>&1); then echo ok; else echo FAIL; echo "$out" | grep -v '^ok ' | tail -25 | sed 's/^/  /'; failed+=("$name"); fi
}
main_is_in() { git merge-base --is-ancestor "$base" HEAD || { echo "bring $base in first: git rebase $base"; return 1; }; }
clean() { [[ -z "$(git status --porcelain)" ]] || { git status --short; return 1; }; }
authors() {
  local wrong; wrong=$(git log "$base..HEAD" --format='%h %ae' | grep -v '@users.noreply.github.com$')
  [[ -z "$wrong" ]] || { echo "commits with a private address:"; echo "$wrong"; return 1; }
}
ui() { (cd app && SCHEME="$1" node tests/ui-smoke.mjs); }

run "everything is committed" clean
run "main is in the branch" main_is_in
run "nothing private, in any commit" scripts/privacy-check.sh "$base"
run "commit authors" authors
run "lints" cargo clippy --workspace --all-targets -- -D warnings
run "tests" cargo test --workspace
run "colours have enough contrast" python3 design/contrast.py
if [[ -d app/node_modules ]]; then
  run "window, by day" ui light
  run "window, by night" ui dark
else
  run "window" bash -c 'echo "no app/node_modules: cd app && bun install"; exit 1'
fi
if (( ${#failed[@]} )); then echo "not ready: ${failed[*]}" >&2; exit 1; fi
echo "ready to merge"
