#!/usr/bin/env bash
# Build the pinned mautrix bridges from their upstream release tags, unchanged.
#
# A bridge with a folder in bridges/ is started by the program there instead of its own
# main.go: it runs the same bridge and does a little beside it. The folder is put into the
# bridge's source, so the libraries are the ones the bridge names. PLAIN=1 builds the
# ordinary bridge; at the same version either can take over from the other at any time.
#
# Why from source: upstream does publish macOS arm64 binaries, but they link
# libolm dynamically, and Homebrew no longer ships libolm (deprecated upstream).
# Building with the `goolm` tag uses mautrix-go's pure-Go Olm instead, so the
# binary needs nothing but macOS itself. The code is the release tag as-is.
#
# Signal also needs libsignal, a Rust library: cmake, protoc and rustup.
#
# LICENSES=FOLDER also writes down the licences of what is inside.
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
  "$here/scripts/check-bridge.sh" "$b" "$src"
  name="mautrix-$b"
  # What upstream calls the program (its folder under cmd/).
  cmd="$name"; [[ "$b" == facebook ]] && cmd=mautrix-meta
  if [[ "$b" == signal ]]; then
    git -C "$src" submodule update -q --init --depth 1
    lib="$src/pkg/libsignalgo/libsignal"
    (cd "$lib" && CARGO_TARGET_DIR="$lib/target" RUSTFLAGS="-Ctarget-feature=-crt-static ${RUSTFLAGS:-}" cargo build --locked -p libsignal-ffi --profile=release)
    cp -f "$lib/target/release/libsignal_ffi.a" "$src/"
  fi
  own="$here/bridges/$b"
  if [[ -d "$own" && -z "${PLAIN:-}" ]]; then
    # It says about itself what upstream's own says: the database belongs to that name.
    its="$src/cmd/$cmd/main.go" ours="$src/cmd/corvy-$b"
    version="$(sed -nE 's/^[[:space:]]*Version:[[:space:]]*"([0-9.]+)",.*/\1/p' "$its")"
    rm -rf "${ours:?}" && cp -R "$own" "$ours"
    sed -e "s/^\([[:space:]]*Version: *\)\"\",.*/\1\"$version\",/" -e "s/^\([[:space:]]*madeOf = \)\"unknown\"/\1\"$(made_of "$b")\"/" "$own/main.go" > "$ours/main.go"
    about() { grep -E '^[[:space:]]*(Name|URL|Description|Version|SemCalVer|DBOwner):' "$1" | tr -d ' \t'; }
    [[ "$(about "$ours/main.go")" == "$(about "$its")" ]] \
      || { echo "bridges/$b/main.go has to say the same about itself as cmd/$cmd/main.go of $tag." >&2; exit 1; }
    # What else its own does, ours would leave out without a word.
    was="$(sed '/Version: /d' "$its" | LC_ALL=C shasum -a 256 | cut -c1-40)"
    grep -qF "$was" "$own/main.go" \
      || { echo "cmd/$cmd/main.go of $tag is not the one bridges/$b/main.go was written after. If ours does all it does, put $was there." >&2; exit 1; }
    cmd="corvy-$b"
    (cd "$src" && go vet -tags goolm "./cmd/$cmd" && go test -tags goolm "./cmd/$cmd")
  fi
  (cd "$src" && LIBRARY_PATH="$src:${LIBRARY_PATH:-}" BINARY_NAME="$cmd" go tool maubuild -tags goolm -trimpath)
  install -m 755 "$src/$cmd" "$bin_dir/$name"
  if [[ -n "${LICENSES:-}" ]]; then
    python3 "$here/scripts/licenses.py" go "$src" "./cmd/$cmd" goolm > "$LICENSES/$name.json"
    [[ "$b" == signal ]] && python3 "$here/scripts/licenses.py" cargo "$lib/Cargo.toml" libsignal-ffi > "$LICENSES/libsignal.json"
  fi
  [[ "$b" == signal ]] && rm -rf "$src/pkg/libsignalgo/libsignal/target"
  echo "$name $tag -> $bin_dir/$name"
done
