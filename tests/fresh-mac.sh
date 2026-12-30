#!/usr/bin/env bash
# What someone new does, on a Mac that never had Corvy (GitHub's runners):
# install it with Homebrew, open it, set it up in the window, get to the login
# window, get an update, take it off again. Checks that nothing is left.
#
#   tests/fresh-mac.sh FOLDER       the files scripts/release.sh made
#
# Leaves pictures of the screen and what the window showed in seen/.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
files="$(cd "$1" && pwd)"
data="$HOME/Library/Application Support/local-inbox"
if [[ -z "${CI:-}" || -e "$data" ]]; then
  echo "This deletes a Corvy that is installed. Only for a fresh Mac; elsewhere: tests/setup.sh" >&2
  exit 1
fi
mkdir -p seen; seen="$(cd seen && pwd)"
app=/Applications/Corvy.app
uid=$(id -u)
services() { launchctl list | awk 'index($3, "org.local-inbox.") == 1 { print substr($3, 17) }' | grep -v '^inbox' | sort | xargs; }
ok() { echo "ok   $1"; }
fail() {
  echo "FAIL $1" >&2
  screencapture -x "$seen/fail.png" || true
  launchctl list | grep local-inbox >&2 || true
  tail -n 20 "$HOME"/Library/Logs/local-inbox/*.log >&2 || true
  exit 1
}
is() { if [[ "$2" == "$3" ]]; then ok "$1"; else fail "$1: want '$2', got '$3'"; fi; }
within() {
  local end=$((SECONDS + $1)) what="$2"; shift 2
  until "$@" >/dev/null 2>&1; do (( SECONDS < end )) || fail "$what"; sleep 1; done
  ok "$what"
}
left() {
  find "$HOME/Library" "$HOME/.config" "$(brew --prefix)/bin" /Applications -maxdepth 3 2>/dev/null \
    | grep -iE 'corvy|local-inbox|inbox-login|mautrix|tuwunel' | grep -v '/Library/Caches/Homebrew' || true
}

is "nothing of Corvy is here" "" "$(left)"

# The cask as it will be in the tap, but with the file from here.
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1
version="$(basename "$(find "$files" -name corvy.rb -exec dirname {} \;)")"
brew tap-new --no-git corvy/try >/dev/null
cask="$(brew --repository corvy/try)/Casks/corvy.rb"
mkdir -p "$(dirname "$cask")"
sed "s|^  url .*|  url \"file://$files/$version/Corvy-#{arch}.dmg\"|" "$files/$version/corvy.rb" > "$cask"
brew trust corvy/try 2>/dev/null || true
brew style "$cask" || fail "brew style"
brew install --cask corvy/try/corvy
is "brew installed version $version" "$version" "$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")"
# Without Apple's stamp, macOS would not open it here either.
codesign -dv "$app" 2>&1 | grep -q 'Signature=adhoc' && xattr -dr com.apple.quarantine "$app"

# The window: one press on Connect, as someone new would.
open -n --env LOCAL_INBOX_SELFTEST="$seen/window.json" --env LOCAL_INBOX_SELFTEST_FOR=90 --env "LOCAL_INBOX_PRESS=#start .btn.fill" "$app"
within 30 "the app opens" pgrep -x corvy
sleep 2; screencapture -x "$seen/1-connect.png" || true
within 80 "Connect sets everything up and opens the login window" pgrep -x inbox-login-window
sleep 4; screencapture -x "$seen/2-login.png" || true
is "the services run" "index mautrix-whatsapp tuwunel" "$(services)"
is "corvy, the command, knows the networks" "facebook instagram signal slack whatsapp" "$(corvy status | jq -r '.accounts | keys | join(" ")')"
# Nobody's Sokki is here, so Corvy does it itself: loads its speech model and
# hears in the sandbox, whatever macOS this is.
say -v Samantha -o "$seen/said.wav" --data-format=LEI16@22050 "Please bring two rolls and a loaf of bread on Thursday."
said="$(corvy voice "$seen/said.wav" 2>"$seen/voice.log")" || { cat "$seen/voice.log" >&2; fail "nothing can be written down"; }
[[ "$said" == *[Bb]read*Thursday* ]] && ok "what is said is written down" || fail "it heard: $said"
is "… a sound without words is empty and no failure" "" "$(corvy voice "$here/crates/inbox/tests/tone.ogg")"
if [[ "$(uname -m)" == arm64 ]]; then
  [[ -d "$(getconf DARWIN_USER_CACHE_DIR)org.local-inbox.speech/com.apple.metal" ]] && ok "macOS keeps what it made ready for the graphics chip" || fail "every voice message takes seconds longer: nothing is kept for the graphics chip"
fi
within 90 "the window has seen enough" test -s "$seen/window.json"
[[ "$(jq -r .page.start "$seen/window.json")" == *"Linked devices"* ]] && ok "it says where to find the code scanner" || fail "the window says: $(jq -r .page.start "$seen/window.json")"
pkill -x inbox-login-window || true

before="$(launchctl print "gui/$uid/org.local-inbox.index" | awk '$1 == "pid" { print $3; exit }')"
brew reinstall --cask corvy/try/corvy
codesign -dv "$app" 2>&1 | grep -q 'Signature=adhoc' && xattr -dr com.apple.quarantine "$app"
renewed() { local now; now="$(launchctl print "gui/$uid/org.local-inbox.index" | awk '$1 == "pid" { print $3; exit }')"; [[ -n "$now" && "$now" != "$before" ]]; }
within 90 "after an upgrade the services start again" renewed
is "… all of them" "index mautrix-whatsapp tuwunel" "$(services)"

# A second installation beside it, with everything that can happen to an app.
"$here/tests/setup.sh" "$app" --everything

brew uninstall --cask --zap corvy/try/corvy
is "uninstalled: nothing runs" "" "$(services)"
within 10 "… no program either" bash -c '! pgrep -f "Corvy.app/Contents"'
is "… and no file is left" "" "$(left)"
echo "all right"
