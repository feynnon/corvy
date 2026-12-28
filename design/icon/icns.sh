#!/usr/bin/env bash
# Packs an icon for macOS from its two drawings.
#
#   design/icon/icns.sh NAME OUT.icns     (NAME.svg and NAME-small.svg)
#
# Which picture macOS 26 takes, measured on 2026-12-28:
#   up to 32 pt on Retina  the 64 px one     -> the small drawing goes there
#   everything else        128 px and more   -> the full drawing
# The 16 and 32 px pictures are left out on purpose: when they exist, macOS puts
# the icon on a grey plate, half its size, wherever it draws 32 pixels or fewer.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
full="$here/$1.svg"; small="$here/$1-small.svg"
set="$(mktemp -d)/icon.iconset"; mkdir "$set"
png() { rsvg-convert -w "$2" -h "$2" "$1" -o "$set/icon_$3.png"; }
png "$small" 64 32x32@2x
png "$full" 128 128x128;  png "$full" 256 128x128@2x
png "$full" 256 256x256;  png "$full" 512 256x256@2x
png "$full" 512 512x512;  png "$full" 1024 512x512@2x
iconutil -c icns "$set" -o "$2"
