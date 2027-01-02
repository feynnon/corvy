#!/usr/bin/env bash
# Turn the apps that GitHub built (.github/workflows/build.yml) into a
# release: sign, have Apple notarise, pack, check like a stranger's Mac would.
#
#   scripts/release.sh [--run ID | --app Corvy.app]... [--notes FILE] [--publish]
#
#   --run ID     the build to take; default: the last good one of this commit
#   --app APP    take an app built here instead (once per kind of processor)
#   --notes FILE what is new, for the release and the updater
#   --publish    put it on GitHub and into the Homebrew tap. Without it,
#                nothing leaves this Mac but the app on its way to Apple.
#
# Keys stay outside the repository and are never printed. What isn't set is
# left out, so everything can be tried without them:
#
#   CORVY_SIGN_IDENTITY   the "Developer ID Application" certificate in the
#                         keychain (name or hash); without it an ad-hoc
#                         signature, which only opens on this Mac
#   CORVY_NOTARY_ENV      a file that sets NOTARY_KEY (path of the .p8),
#                         NOTARY_KEY_ID and, for a team key, NOTARY_ISSUER; or
#   CORVY_NOTARY_PROFILE  a keychain profile made by notarytool
#   CORVY_UPDATER_KEY     private key for updates from within the app; default
#                         ~/.config/corvy/updater.key, with --app none
#   CORVY_TAP             a clone of the Homebrew tap, for --publish
#
# Into build/release/VERSION. No version in the names, so that a link to the
# latest one (…/releases/latest/download/Corvy-Intel.dmg) always works:
#   Corvy-Apple-silicon.dmg, Corvy-Intel.dmg   for people and for Homebrew
#   Corvy-….app.tar.gz, latest.json            for the updater
#   Corvy-source.tar.xz                        the source code (AGPL)
#   corvy.rb                                   the Homebrew cask
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
repo="feynnon/corvy"
apps=(); run=""; notes=""; publish=false
while (( $# )); do
  case "$1" in
    --run) run="$2"; shift 2 ;;
    --app) apps+=("$2"); shift 2 ;;
    --notes) notes="$2"; shift 2 ;;
    --publish) publish=true; shift ;;
    *) sed -n '2,/^set -e/p' "$0" | sed '$d; s/^# \{0,1\}//' >&2; exit 1 ;;
  esac
done
die() { echo "$1" >&2; exit 1; }
[[ -z "$notes" || -s "$notes" ]] || die "no notes in $notes"

identity="${CORVY_SIGN_IDENTITY:--}"
notary=()
if [[ -n "${CORVY_NOTARY_ENV:-}" ]]; then
  # shellcheck disable=SC1090
  source "$CORVY_NOTARY_ENV"
  notary=(--key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID")
  [[ -z "${NOTARY_ISSUER:-}" ]] || notary+=(--issuer "$NOTARY_ISSUER")
elif [[ -n "${CORVY_NOTARY_PROFILE:-}" ]]; then
  notary=(--keychain-profile "$CORVY_NOTARY_PROFILE")
fi
# A try with --app never touches the real key.
key="${CORVY_UPDATER_KEY:-}"
[[ -n "$key" ]] || (( ${#apps[@]} )) || key="$HOME/.config/corvy/updater.key"
signed=true; [[ "$identity" == "-" ]] && signed=false
official=false; $signed && (( ${#notary[@]} )) && official=true
if (( ${#notary[@]} )); then
  $signed || die "Apple only notarises what is signed: set CORVY_SIGN_IDENTITY"
  xcrun notarytool history "${notary[@]}" >/dev/null 2>&1 || die "notarytool can't log in"
fi
if $publish; then
  $official || die "only a signed and notarised app is published"
  [[ -f "$key" ]] || die "no updater key: the app could never update itself"
  [[ -n "$notes" ]] || die "say what is new: --notes FILE"
  (( ${#apps[@]} == 0 )) || die "only what GitHub built is published"
fi
# An app that knows another key than the one we sign with could never update
# itself again. The number of the key stands in both.
key_number() { python3 -c 'import base64,sys; b=base64.b64decode; print(b(b(sys.argv[1]).decode().splitlines()[1])[2:10].hex())' "$1"; }
known="$(jq -r .plugins.updater.pubkey app/src-tauri/tauri.conf.json)"
if [[ -f "$key" && -z "$known" ]]; then
  ! $publish || die "put the public key into app/src-tauri/tauri.conf.json (plugins.updater.pubkey) first"
fi

npx=(bunx); command -v bunx >/dev/null || npx=(npx --yes)
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
if (( ${#apps[@]} )); then
  for a in "${apps[@]}"; do
    arch="$(lipo -archs "$a/Contents/MacOS/corvy")"
    mkdir -p "$work/$arch" && ditto "$a" "$work/$arch/Corvy.app"
  done
else
  commit="$(git rev-parse HEAD)"
  [[ -n "$run" ]] || run="$(gh run list -R "$repo" -w build.yml -c "$commit" -s success -L 1 --json databaseId -q '.[0].databaseId')"
  [[ -n "$run" ]] || die "GitHub hasn't built $commit: gh workflow run build.yml"
  read -r built result < <(gh run view "$run" -R "$repo" --json headSha,conclusion -q '"\(.headSha) \(.conclusion)"')
  [[ "$built" == "$commit" ]] || die "build $run is of ${built:0:7}, this checkout is ${commit:0:7}"
  [[ "$result" == success ]] || die "build $run: $result"
  gh run download "$run" -R "$repo" -D "$work" -n Corvy-arm64 -n Corvy-x86_64 -n Corvy-source
  for arch in arm64 x86_64; do
    mkdir "$work/$arch" && tar -xf "$work/Corvy-$arch/Corvy.app.tar" -C "$work/$arch"
  done
fi

archs=(); for arch in arm64 x86_64; do [[ ! -d "$work/$arch" ]] || archs+=("$arch"); done

# Is it the app this checkout describes? A test build looks the same from
# outside, and once signed nobody would notice.
conf=app/src-tauri/tauri.conf.json
version="$(jq -r .version "$conf")"
for arch in "${archs[@]}"; do
  same() {  # WHAT WANT KEY
    local got; got="$(/usr/libexec/PlistBuddy -c "Print $3" "$work/$arch/Corvy.app/Contents/Info.plist" 2>/dev/null)" || got="missing"
    [[ "$got" == "$2" ]] || die "the $1 of the app for $arch is $got, not $2; nothing was signed"
  }
  same identifier "$(jq -r .identifier "$conf")" CFBundleIdentifier
  same version "$version" CFBundleShortVersionString
  same commit "$(git rev-parse HEAD)" CorvyCommit
  [[ -z "$known" ]] || grep -qaF "$known" "$work/$arch/Corvy.app/Contents/MacOS/corvy" \
    || die "the app for $arch doesn't know our updater key; nothing was signed"
done
url="https://github.com/$repo/releases/download/v$version"
out="$here/build/release/$version"
mkdir -p "$out"
if $publish && gh release view "v$version" -R "$repo" >/dev/null 2>&1; then die "v$version is out already; raise the version"; fi

sign() {  # IDENTIFIER FILE [ARGS…]: never shows whose certificate it is
  local id="$1" f="$2" time=--timestamp; shift 2
  $signed || time=--timestamp=none
  codesign --force --options runtime "$time" --identifier "$id" --sign "$identity" "$@" "$f" 2>"$work/sign.log" \
    || { sed "s|$identity|(identity)|g" "$work/sign.log" >&2; exit 1; }
}
# One of these calls failed on an Intel Mac of GitHub, and the same commit went through the next
# time. It had been told to be quiet, so nobody knows which one and why: now it says so.
image() {  # ARGS… for hdiutil
  local try said
  for try in 1 2 3; do
    if said="$(hdiutil "$@" 2>&1)"; then return; fi
    echo "hdiutil $1, try $try: $said" >&2
    sleep "${PAUSE:-10}"
  done
  return 1
}
notarise() {  # FILE
  local said id
  said="$(xcrun notarytool submit "$1" "${notary[@]}" --wait --timeout 45m --output-format json)" || true
  if [[ "$(jq -r .status <<<"$said")" != Accepted ]]; then
    id="$(jq -r '.id // empty' <<<"$said")"
    [[ -z "$id" ]] || xcrun notarytool log "$id" "${notary[@]}" | jq -r '.issues[]? | "\(.path): \(.message)"' >&2
    die "Apple did not notarise $(basename "$1"): $(jq -r '.status // .message' <<<"$said")"
  fi
}

sum_arm64=""; sum_x86_64=""; feed='{}'
for arch in "${archs[@]}"; do
  app="$work/$arch/Corvy.app"; name="Corvy-${arch/x86_64/Intel}"; name="${name/arm64/Apple-silicon}"
  echo "— $name $version"
  # From the inside out: the app's own signature seals the others.
  for h in "$app"/Contents/Helpers/*; do sign "org.local-inbox.$(basename "$h")" "$h"; done
  # The window alone may ask for the microphone. (No comments in that file: macOS
  # can't read rights with comments in them.)
  sign org.local-inbox.inbox "$app" --entitlements app/src-tauri/Corvy.entitlements
  # What was built here is only for trying out.
  if (( ${#apps[@]} )); then BUILDER="$USER" scripts/check-app.sh "$app"; else scripts/check-app.sh "$app"; fi
  if $official; then
    ditto -c -k --keepParent "$app" "$work/$name.zip"
    notarise "$work/$name.zip"
    xcrun stapler staple -q "$app"
  fi

  mkdir "$work/$arch/dmg"
  ditto "$app" "$work/$arch/dmg/Corvy.app"
  ln -s /Applications "$work/$arch/dmg/Applications"
  image create -ov -volname Corvy -srcfolder "$work/$arch/dmg" -fs HFS+ -format ULMO "$out/$name.dmg"
  if $signed; then sign "org.local-inbox.dmg" "$out/$name.dmg"; fi
  if $official; then
    notarise "$out/$name.dmg"
    xcrun stapler staple -q "$out/$name.dmg"
  fi
  printf -v "sum_$arch" '%s' "$(shasum -a 256 "$out/$name.dmg" | cut -d' ' -f1)"

  if [[ -f "$key" ]]; then
    COPYFILE_DISABLE=1 tar -czf "$out/$name.app.tar.gz" -C "$work/$arch" Corvy.app
    TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" \
      "${npx[@]}" @tauri-apps/cli@2.13.1 signer sign "$out/$name.app.tar.gz" >/dev/null
    mv "$out/$name.app.tar.gz.sig" "$work/"
    [[ -z "$known" || "$(key_number "$known")" == "$(key_number "$(cat "$work/$name.app.tar.gz.sig")")" ]] \
      || die "the app knows another updater key than $key"
    feed="$(jq --arg p "darwin-${arch/arm64/aarch64}" --arg s "$(cat "$work/$name.app.tar.gz.sig")" --arg u "$url/$name.app.tar.gz" \
      '.[$p] = {signature: $s, url: $u}' <<<"$feed")"
  fi

  # As if someone had downloaded it with a browser.
  image attach -nobrowse -readonly -mountpoint "$work/$arch/volume" "$out/$name.dmg"
  ditto "$work/$arch/volume/Corvy.app" "$work/$arch/downloaded/Corvy.app"
  image detach "$work/$arch/volume"
  app="$work/$arch/downloaded/Corvy.app"
  xattr -w com.apple.quarantine "0081;$(printf %x "$(date +%s)");Safari;" "$app"
  if $official; then
    # Apple's ticket can take minutes to be found.
    for try in 1 2 3 4 5 6; do
      verdict="$(spctl --assess --type execute -vv "$app" 2>&1 || true)"
      [[ "$verdict" != *"source=Notarized Developer ID"* ]] || break
      (( try < 6 )) || die "Gatekeeper refuses the app for $arch"
      sleep 30
    done
    echo "Gatekeeper lets a downloaded copy in"
  else
    codesign --verify --deep --strict "$app"
    echo "not notarised: a downloaded copy won't open on another Mac"
  fi
done

if [[ -f "$work/Corvy-source/Corvy-source.tar.xz" ]]; then
  cp "$work/Corvy-source/Corvy-source.tar.xz" "$out/Corvy-source.tar.xz"
fi
if [[ "$feed" != '{}' ]]; then
  text=""; [[ -z "$notes" ]] || text="$(cat "$notes")"
  jq -n --arg v "$version" --arg n "$text" --arg d "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --argjson p "$feed" \
    '{version: $v, notes: $n, pub_date: $d, platforms: $p}' > "$out/latest.json"
fi
sed -e "s|@VERSION@|$version|g" -e "s|@SHA_ARM@|$sum_arm64|g" -e "s|@SHA_INTEL@|$sum_x86_64|g" \
  config/corvy.rb.in > "$out/corvy.rb"
echo "In $out:"
ls -lh "$out" | awk 'NR > 1 { print "  " $5, $9 }'

if $publish; then
  (( ${#archs[@]} == 2 )) || die "one kind of processor is missing"
  [[ -f "$out/Corvy-source.tar.xz" ]] || die "the source code is missing"
  gh release create "v$version" -R "$repo" --target "$commit" --title "Corvy $version" --notes-file "$notes" \
    "$out"/Corvy-*.dmg "$out"/Corvy-*.tar.gz "$out/Corvy-source.tar.xz" "$out/latest.json"
  if [[ -n "${CORVY_TAP:-}" ]]; then
    git -C "$CORVY_TAP" pull -q --ff-only
    mkdir -p "$CORVY_TAP/Casks" && cp "$out/corvy.rb" "$CORVY_TAP/Casks/corvy.rb"
    git -C "$CORVY_TAP" add Casks/corvy.rb
    git -C "$CORVY_TAP" commit -q -m "corvy $version"
    git -C "$CORVY_TAP" push -q
    echo "in the tap: brew install --cask feynnon/tap/corvy"
  fi
fi
