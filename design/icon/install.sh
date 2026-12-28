#!/usr/bin/env bash
# Makes NAME (its two drawings, see draw.py) the app's icon:
#
#   design/icon/install.sh moon
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
app="$here/../../app"
cp "$here/$1.svg" "$app/icon.svg"
png() { rsvg-convert -w "$2" -h "$2" "$here/$1.svg" -o "$app/src-tauri/icons/$3.png"; }
png "$1-small" 32 32x32
png "$1" 128 128x128
png "$1" 256 128x128@2x
png "$1" 512 icon
"$here/icns.sh" "$1" "$app/src-tauri/icons/icon.icns"
