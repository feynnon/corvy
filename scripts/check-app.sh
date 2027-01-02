#!/usr/bin/env bash
# Says whether Corvy.app is fit to be handed out: every program in it is for
# the right processor and an old enough macOS, needs nothing that macOS
# doesn't have, is signed the way Apple's notary wants it, and none names the
# folders of the Mac it was built on. And the bridges are the ones of this
# checkout: an older one would only leave something out, and nobody would know.
#
#   scripts/check-app.sh Corvy.app
#
# BUILDER=NAME lets that one home folder pass, for an app that stays here.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
source "$here/versions.env"
app="${1:?usage: scripts/check-app.sh Corvy.app}"
bad=0
builder="${BUILDER:-runner}"  # what GitHub's builders are called; nobody's name
no() { echo "✗ $1"; bad=1; }
info() { /usr/libexec/PlistBuddy -c "Print $1" "$app/Contents/Info.plist"; }
oldest="$(info LSMinimumSystemVersion)"
main="$app/Contents/MacOS/$(info CFBundleExecutable)"
arch="$(lipo -archs "$main")"
programs=()
while IFS= read -r f; do file -b "$f" | grep -q Mach-O && programs+=("$f"); done < <(find "$app" -type f)

for f in "${programs[@]}"; do
  n="${f#"$app/Contents/"}"
  [[ "$(lipo -archs "$f")" == "$arch" ]] || no "$n is for $(lipo -archs "$f"), the app for $arch"
  min="$(otool -l "$f" | awk '/LC_BUILD_VERSION/ { b = 1 } b && $1 == "minos" { print $2; exit }')"
  [[ -n "$min" && "$(printf '%s\n%s\n' "$min" "$oldest" | sort -V | tail -1)" == "$oldest" ]] || no "$n needs macOS ${min:-?}, the app promises $oldest"
  others="$(otool -L "$f" | awk 'NR > 1 { print $1 }' | grep -vE '^(/usr/lib|/System/Library)/' || true)"
  [[ -z "$others" ]] || no "$n needs what macOS doesn't have: $others"
  homes="$(strings - "$f" | grep -oE '/Users/[^/ ]+/' | grep -v "^/Users/$builder/" | sort | uniq -c || true)"
  [[ -z "$homes" ]] || no "$n names a home folder: $homes"
  how="$(codesign -d --verbose=4 "$f" 2>&1)"
  grep -q 'flags=.*runtime' <<<"$how" || no "$n has no hardened runtime"
  rights="$(codesign -d --entitlements - --xml "$f" 2>/dev/null || true)"
  [[ "$rights" != *get-task-allow* ]] || no "$n lets a debugger in"
  # Voice messages: without this right macOS doesn't even ask. Only the window records.
  if [[ "$f" == "$main" ]]; then
    [[ "$rights" == *audio-input* ]] || no "$n can't record: it isn't signed with app/src-tauri/Corvy.entitlements"
  else
    [[ "$rights" != *audio-input* ]] || no "$n may use the microphone"
  fi
  if ! grep -q 'Signature=adhoc' <<<"$how"; then
    grep -q '^Authority=Developer ID Application' <<<"$how" || no "$n isn't signed with a Developer ID"
    grep -q '^Timestamp=' <<<"$how" || no "$n has no timestamp"
  fi
done
for p in tuwunel inbox corvy-speech inbox-login-window mautrix-whatsapp mautrix-signal mautrix-slack mautrix-facebook mautrix-instagram; do
  [[ -x "$app/Contents/Helpers/$p" ]] || { no "Helpers/$p is missing"; continue; }
  [[ "$p" != mautrix-* ]] || is_from_here "$app/Contents/Helpers/$p" "${p#mautrix-}" \
    || no "Helpers/$p isn't built from versions.env and bridges/ as they are here: scripts/build-bridges.sh ${p#mautrix-}"
done
# By this name macOS finds what it made ready for the graphics chip.
otool -P "$app/Contents/Helpers/corvy-speech" | grep -q '<string>org.local-inbox.speech</string>' || no "corvy-speech has no name in it: every voice message would take eight seconds longer"
for f in README AGPL-3.0 Libraries; do
  [[ -s "$app/Contents/Resources/Licenses/$f.txt" ]] || no "Licenses/$f.txt is missing"
done
info NSMicrophoneUsageDescription >/dev/null 2>&1 || no "the app doesn't say what it wants the microphone for; macOS would end it"
codesign --verify --deep --strict "$app" || no "the signature doesn't hold"
[[ $bad -eq 0 ]] && echo "app check: ${#programs[@]} programs for $arch, macOS $oldest or later"
exit $bad
