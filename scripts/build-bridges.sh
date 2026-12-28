#!/usr/bin/env bash
# Build the pinned mautrix bridges from their upstream release tags, unchanged.
#
# Why from source: upstream does publish macOS arm64 binaries, but they link
# libolm dynamically, and Homebrew no longer ships libolm (deprecated upstream).
# Building with the `goolm` tag uses mautrix-go's pure-Go Olm instead, so the
# binary needs nothing but macOS itself. The code is the release tag as-is.
#
# Signal also needs libsignal, a Rust library: cmake, protoc and rustup.
#
# Usage: scripts/build-bridges.sh [whatsapp signal facebook instagram slack linkedin telegram]
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
source "$here/versions.env"
src_root="${LOCAL_INBOX_SRC:-$HOME/.cache/local-inbox/src}"
bin_dir="$BIN"
mkdir -p "$bin_dir" "$src_root"
bridges=("$@")
[[ ${#bridges[@]} -eq 0 ]] && bridges=(whatsapp signal)

command -v go >/dev/null || { echo "needs Go: brew install go" >&2; exit 1; }

# A build must not slow down the person's Mac.
renice 15 $$ >/dev/null 2>&1 || true

for b in "${bridges[@]}"; do
  repo="$(repo_for "$b")"
  tag="$(version_for "$b")"
  src="$src_root/$repo"
  if [[ -d "$src/.git" ]]; then
    git -C "$src" fetch -q --depth 1 origin "refs/tags/$tag:refs/tags/$tag"
    git -C "$src" -c advice.detachedHead=false checkout -q "$tag"
  else
    git -c advice.detachedHead=false clone -q --depth 1 --branch "$tag" "https://github.com/mautrix/$repo.git" "$src"
  fi
  at_commit "$src" "$(commit_for "$b")"
  name="mautrix-$b"
  # What upstream calls the program (its folder under cmd/).
  cmd="$name"; [[ "$b" == facebook ]] && cmd=mautrix-meta
  if [[ "$b" == signal ]]; then
    git -C "$src" submodule update -q --init --depth 1
    lib="$src/pkg/libsignalgo/libsignal"
    (cd "$lib" && RUSTFLAGS="-Ctarget-feature=-crt-static" cargo build --locked -p libsignal-ffi --profile=release)
    cp -f "$lib/target/release/libsignal_ffi.a" "$src/"
  fi
  (cd "$src" && LIBRARY_PATH="$src:${LIBRARY_PATH:-}" BINARY_NAME="$cmd" go tool maubuild -tags goolm)
  install -m 755 "$src/$cmd" "$bin_dir/$name"
  [[ "$b" == signal ]] && rm -rf "$src/pkg/libsignalgo/libsignal/target"
  echo "$name $tag -> $bin_dir/$name"
done
