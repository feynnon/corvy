#!/usr/bin/env bash
# Does an update from within the app work? Builds the window twice, as 0.0.1 and
# 0.0.2, with a key made for this test and a server on this Mac; opens the old
# one, presses Update, and looks at which one is there afterwards. Then the same
# with an old version that is announced as a new one, and with a file that
# somebody has tampered with: both have to be refused. Takes a few minutes; run
# it before a release if app/src-tauri/src/updates.rs or Tauri has changed: an
# app with a broken updater can't be repaired from afar.
#
#   WINDOW_AT=X,Y tests/update.sh
set -euo pipefail
# Outside every display is no place for its windows: macOS brings such a window
# back in front of whoever works here.
[[ -n "${WINDOW_AT:=${CI:+40,40}}" ]] || { echo "Say where its windows may be, on a display nobody looks at: WINDOW_AT=X,Y (or 40,40, if they may be in your way)" >&2; exit 1; }
here="$(cd "$(dirname "$0")/.." && pwd)"
# In two steps: `cd ""` succeeds, and this folder is deleted at the end.
work="$(mktemp -d)"; work="$(cd "${work:?}" && pwd -P)"
port=$((30000 + $$ % 10000))
id=org.local-inbox.update-test-$$  # its own, so the window's memory is too
forget() { rm -rf "$HOME/Library/WebKit/$id" "$HOME/Library/Caches/$id" "$HOME/Library/HTTPStorages/$id" "$HOME/Library/Saved Application State/$id.savedState" "$HOME/Library/Preferences/$id.plist"; }
trap 'kill $(jobs -p) 2>/dev/null || true; pkill -f "$work/" || true; forget; rm -rf "$work"' EXIT
npx=(bunx); command -v bunx >/dev/null || npx=(npx --yes)
tauri() { "${npx[@]}" @tauri-apps/cli@2.13.1 "$@"; }
fail() { echo "FAIL $1" >&2; exit 1; }
version() { /usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$1/Contents/Info.plist"; }
# Built in a folder of its own: in the usual one, which several checkouts may
# share, somebody could take this for the real app and install it. What is
# compiled there already comes along, as a clone that takes no space.
usual="${CARGO_TARGET_DIR:-$here/target}"
export CARGO_TARGET_DIR="$work/target"
mkdir "$work/target"
[[ ! -d "$usual/release" ]] || cp -Rcp "$usual/release" "$work/target/release"
built="$work/target/release/bundle/macos/Corvy.app"

tauri signer generate --ci -p "" -w "$work/key" >/dev/null
for v in 0.0.1 0.0.2; do
  jq -n --arg v $v --arg id $id --arg k "$(cat "$work/key.pub")" --arg u "http://127.0.0.1:$port/latest.json" \
    '{version: $v, identifier: $id, plugins: {updater: {pubkey: $k, endpoints: [$u], dangerousInsecureTransportProtocol: true}}}' > "$work/$v.json"
  (cd "$here/app/src-tauri" && tauri build --bundles app --no-sign --config "$work/$v.json" >"$work/build.log" 2>&1) || { tail -20 "$work/build.log"; exit 1; }
  mkdir "$work/$v" && ditto "$built" "$work/$v/Corvy.app"
  codesign --force --sign - "$work/$v/Corvy.app" 2>/dev/null
done

mkdir "$work/web" "$work/logs"
publish() {  # VERSION AS: puts it on the server, called AS there
  COPYFILE_DISABLE=1 tar -czf "$work/web/new.tar.gz" -C "$work/$1" Corvy.app
  TAURI_SIGNING_PRIVATE_KEY="$(cat "$work/key")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" tauri signer sign "$work/web/new.tar.gz" >/dev/null
  jq -n --arg v "$2" --arg s "$(cat "$work/web/new.tar.gz.sig")" --arg u "http://127.0.0.1:$port/new.tar.gz" \
    '{version: $v, platforms: {"darwin-aarch64": {signature: $s, url: $u}, "darwin-x86_64": {signature: $s, url: $u}}}' > "$work/web/latest.json"
}
publish 0.0.2 0.0.2
python3 -m http.server $port --bind 127.0.0.1 -d "$work/web" >"$work/web.log" 2>&1 &
# The app asks once when it opens. Until python has found out what this Mac is
# called, which takes long on some, nobody answers.
curl -fsS --retry 60 --retry-delay 1 --retry-connrefused -o /dev/null "http://127.0.0.1:$port/latest.json" 2>/dev/null || fail "the server for the test doesn't start"

# Its own data, and labels of its own should it ever start a service.
try() {  # What the window says at the end
  forget; rm -rf "$work/app" "$work/seen.json"; ditto "$work/0.0.1" "$work/app"
  open -n -g -W --env "LOCAL_INBOX_DATA=$work/data" --env "LOCAL_INBOX_SECRETS=$work/secrets" --env "LOCAL_INBOX_LOGS=$work/logs" \
    --env "LOCAL_INBOX_AGENTS=$work/agents" --env "LOCAL_INBOX_LABELS=org.local-inbox-update-test" --env "LOCAL_INBOX_WINDOW_AT=$WINDOW_AT" \
    --env "LOCAL_INBOX_SELFTEST=$work/seen.json" --env LOCAL_INBOX_SELFTEST_FOR=20 --env "LOCAL_INBOX_PRESS=#update button:last-child" "$work/app/Corvy.app"
}
try
for _ in $(seq 30); do [[ "$(version "$work/app/Corvy.app")" == 0.0.2 ]] && break; sleep 1; done
[[ "$(version "$work/app/Corvy.app")" == 0.0.2 ]] || { cat "$work/web.log" "$work/seen.json" >&2; fail "it is still 0.0.1"; }
echo "ok   the app updated itself from 0.0.1 to 0.0.2"
codesign --verify --deep --strict "$work/app/Corvy.app" && echo "ok   … and its signature holds"
pgrep -f "$work/app/Corvy.app/Contents/MacOS/corvy" >/dev/null && echo "ok   … and it opened again"
pkill -f "$work/app/" || true

publish 0.0.1 0.0.3
try
[[ "$(jq -r .page.update "$work/seen.json")" == *"The update didn’t work."* ]] && grep -q "it is 0.0.1, not 0.0.3" "$work/logs/window.log" || fail "it says: $(jq -r .page.update "$work/seen.json")"
echo "ok   an old version that is announced as a new one is refused, though it is signed"

publish 0.0.2 0.0.2
echo tampered >> "$work/web/new.tar.gz"
try
[[ "$(version "$work/app/Corvy.app")" == 0.0.1 ]] || fail "it installed a file that was tampered with"
[[ "$(jq -r .page.update "$work/seen.json")" == *"The update didn’t work."* ]] || fail "it says: $(jq -r .page.update "$work/seen.json")"
echo "ok   a file that was tampered with is refused"
