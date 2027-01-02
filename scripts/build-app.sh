#!/usr/bin/env bash
# Build Corvy.app with everything in it: the window, `inbox`, the Matrix
# server, the bridges and all their licences. Someone who gets it needs no
# compiler, no Homebrew and no terminal. For the kind of processor of this
# Mac; it is not signed yet (scripts/release.sh does that).
#
#   scripts/build-app.sh [PART…]     parts: tuwunel, bridges, app
#
# Without a PART it builds all of them, in that order. What is there already
# (build/<arch>/bin) is not built again, except a bridge that doesn't fit
# versions.env or bridges/; after a change of Tuwunel in versions.env, delete
# that. The result: build/<arch>/Corvy.app
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
arch="$(uname -m)"
out="$here/build/$arch"
export LOCAL_INBOX_BIN="$out/bin" LICENSES="$out/licenses"
# What the app needs; scripts/check-app.sh and the cask read it from here.
export MACOSX_DEPLOYMENT_TARGET; MACOSX_DEPLOYMENT_TARGET="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["bundle"]["macOS"]["minimumSystemVersion"])' "$here/app/src-tauri/tauri.conf.json")"
# Compilers write the names of source files into programs. Whoever builds
# this has their name in their home folder's.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build"
export CFLAGS="-ffile-prefix-map=$HOME=/build" CXXFLAGS="-ffile-prefix-map=$HOME=/build"
source "$here/scripts/lib.sh"
source "$here/versions.env"
# LinkedIn and Telegram stay out: docs/plan.md says why.
bridges=(whatsapp signal slack facebook instagram)
mkdir -p "$LOCAL_INBOX_BIN" "$LICENSES"
parts=("$@"); [[ ${#parts[@]} -eq 0 ]] && parts=(tuwunel bridges app)

put_together() {
  local app="$out/Corvy.app" version commit npx
  "$here/scripts/build-inbox.sh"
  npx=(bunx); command -v bunx >/dev/null || npx=(npx --yes)
  (cd "$here/app/src-tauri" && "${npx[@]}" @tauri-apps/cli@2.13.1 build --bundles app --no-sign -- --locked)
  rm -rf "$app"
  # Moved, not copied: other checkouts may build into the same folder, and
  # whoever finds an app there can't tell whose it is.
  mv "${CARGO_TARGET_DIR:-$here/target}/release/bundle/macos/Corvy.app" "$app"
  mkdir -p "$app/Contents/Helpers" "$app/Contents/Resources/Licenses"
  for p in tuwunel inbox corvy-speech inbox-login-window "${bridges[@]/#/mautrix-}"; do
    install -m 755 "$LOCAL_INBOX_BIN/$p" "$app/Contents/Helpers/$p"
  done
  python3 "$here/scripts/licenses.py" cargo "$here/crates/inbox/Cargo.toml" inbox > "$LICENSES/inbox.json"
  python3 "$here/scripts/licenses.py" cargo "$here/crates/speech/Cargo.toml" corvy-speech > "$LICENSES/speech.json"
  python3 "$here/scripts/licenses.py" cargo "$here/app/src-tauri/Cargo.toml" corvy-app > "$LICENSES/app.json"
  python3 "$here/scripts/licenses.py" text "$LICENSES"/*.json > "$app/Contents/Resources/Licenses/Libraries.txt"
  cp "$here/LICENSE" "$app/Contents/Resources/Licenses/AGPL-3.0.txt"
  version="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")"
  commit="$(git -C "$here" rev-parse HEAD)"
  # scripts/release.sh looks at it before it signs.
  /usr/libexec/PlistBuddy -c "Add :CorvyCommit string $commit" "$app/Contents/Info.plist"
  sed -e "s|@VERSION@|$version|g" -e "s|@COMMIT@|$commit|g" -e "s|@TUWUNEL@|$TUWUNEL_VERSION|g" \
      -e "s|@WHATSAPP@|$MAUTRIX_WHATSAPP_VERSION|g" -e "s|@SIGNAL@|$MAUTRIX_SIGNAL_VERSION|g" \
      -e "s|@SLACK@|$MAUTRIX_SLACK_VERSION|g" -e "s|@META@|$MAUTRIX_META_VERSION|g" \
      "$here/config/licenses.txt.in" > "$app/Contents/Resources/Licenses/README.txt"
  du -sh "$app"
}

for part in "${parts[@]}"; do
  case "$part" in
    tuwunel) [[ -x "$LOCAL_INBOX_BIN/tuwunel" ]] || "$here/scripts/build-tuwunel.sh" ;;
    bridges) for b in "${bridges[@]}"; do is_from_here "$LOCAL_INBOX_BIN/mautrix-$b" "$b" || "$here/scripts/build-bridges.sh" "$b"; done ;;
    app) put_together ;;
    *) echo "no part $part" >&2; exit 1 ;;
  esac
done
