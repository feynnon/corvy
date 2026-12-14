#!/usr/bin/env bash
# Build the pinned mautrix bridges from their upstream release tags, unchanged.
#
# Why from source: upstream does publish macOS arm64 binaries, but they link
# libolm dynamically, and Homebrew no longer ships libolm (deprecated upstream).
# Building with the `goolm` tag uses mautrix-go's pure-Go Olm instead, so the
# binary needs nothing but macOS itself. The code is the release tag as-is.
#
# Usage: scripts/build-bridges.sh [linkedin whatsapp signal telegram meta]
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/versions.env"
src_root="${LOCAL_INBOX_SRC:-$HOME/.cache/local-inbox/src}"
bin_dir="${LOCAL_INBOX_BIN:-$HOME/Library/Application Support/local-inbox/bin}"
mkdir -p "$bin_dir" "$src_root"
bridges=("$@")
[[ ${#bridges[@]} -eq 0 ]] && bridges=(linkedin whatsapp)

command -v go >/dev/null || { echo "needs Go: brew install go" >&2; exit 1; }

for b in "${bridges[@]}"; do
  var="MAUTRIX_$(echo "$b" | tr a-z A-Z)_VERSION"
  tag="${!var}"
  src="$src_root/$b"
  if [[ -d "$src/.git" ]]; then
    git -C "$src" fetch -q --depth 1 origin "refs/tags/$tag:refs/tags/$tag"
    git -C "$src" -c advice.detachedHead=false checkout -q "$tag"
  else
    git -c advice.detachedHead=false clone -q --depth 1 --branch "$tag" "https://github.com/mautrix/$b.git" "$src"
  fi
  name="mautrix-$b"
  (cd "$src" && BINARY_NAME="$name" go tool maubuild -tags goolm)
  install -m 755 "$src/$name" "$bin_dir/$name"
  echo "$name $tag -> $bin_dir/$name"
done
