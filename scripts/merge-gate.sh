#!/usr/bin/env bash
# What a branch passes before it goes onto main. Run it in the branch's
# checkout, after bringing main in. Each failure names its cause.
#
#   scripts/merge-gate.sh [BASE]        # BASE defaults to origin/main
set -uo pipefail
cd "$(git rev-parse --show-toplevel)"
base="${1:-origin/main}"
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:/opt/homebrew/bin:$HOME/.bun/bin:$PATH"
failed=() unchecked=0
run() {  # NAME COMMAND...
  local name="$1" out; shift
  printf '%-34s' "$name"
  if out=$("$@" 2>&1); then echo ok; else [[ $? == 3 ]] && echo "NO RESULT" || echo FAIL; echo "$out" | grep -v '^ok ' | tail -25 | sed 's/^/  /'; failed+=("$name"); fi
}
main_is_in() { git merge-base --is-ancestor "$base" HEAD || { echo "bring $base in first: git rebase $base"; return 1; }; }
clean() { [[ -z "$(git status --porcelain)" ]] || { git status --short; return 1; }; }
authors() {
  local wrong; wrong=$(git log "$base..HEAD" --format='%h %ae' | grep -v '@users.noreply.github.com$')
  [[ -z "$wrong" ]] || { echo "commits with a private address:"; echo "$wrong"; return 1; }
}
ui() { (cd app && SCHEME="$1" node tests/ui-smoke.mjs); }

run "everything is committed" clean
# The build folder may be shared with other checkouts, and cargo goes by the
# files' times: with older ones here it would test what another branch built.
git ls-files -z '*.rs' '*Cargo.toml' | xargs -0 touch
run "main is in the branch" main_is_in
run "nothing private, in any commit" scripts/privacy-check.sh "$base"
run "commit authors" authors
run "lints" cargo clippy --workspace --all-targets -- -D warnings
run "tests" cargo test --workspace
# Without network nobody can look. That stops no merge, but it is said.
printf '%-34s' "no known holes"
if out=$(scripts/holes.sh 2>&1); then echo ok; elif [[ $? == 3 ]]; then echo "NOT CHECKED"; echo "$out" | sed 's/^/  /'; unchecked=1
else echo FAIL; echo "$out" | tail -40 | sed 's/^/  /'; failed+=("no known holes"); fi
run "colours have enough contrast" python3 design/contrast.py
run "what the window says" node app/tests/words.mjs
if [[ -d app/node_modules ]]; then
  run "window, by day" ui light
  run "window, by night" ui dark
  run "what you do shows at once" node app/tests/instant.mjs
else
  run "window" bash -c 'echo "no app/node_modules: cd app && bun install"; exit 1'
fi
if (( ${#failed[@]} )); then echo "not ready: ${failed[*]}" >&2; exit 1; fi
if (( unchecked )); then echo "ready to merge, but nobody looked for known holes: run scripts/holes.sh later"; exit 0; fi
echo "ready to merge"
