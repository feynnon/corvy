#!/usr/bin/env bash
# Build Tuwunel (the Matrix server) from an upstream release tag, unchanged.
# Tuwunel publishes no macOS binaries, so we compile it here.
#
# LICENSES=FOLDER also writes down the licences of what is inside.
#
# Usage: scripts/build-tuwunel.sh [tag]     (default: the tag pinned in versions.env)
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"
source "$here/versions.env"
tag="${1:-$TUWUNEL_VERSION}"
src="${LOCAL_INBOX_SRC:-$HOME/.cache/local-inbox/src}/tuwunel"
target="${LOCAL_INBOX_TARGET:-$HOME/.cache/local-inbox/target-tuwunel}"
bin_dir="${LOCAL_INBOX_BIN:-$HOME/Library/Application Support/local-inbox/bin}"

export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

if [[ -d "$src/.git" ]]; then
  git -C "$src" fetch -q --depth 1 origin "refs/tags/$tag:refs/tags/$tag"
  git -C "$src" -c advice.detachedHead=false checkout -q "$tag"
else
  mkdir -p "$(dirname "$src")"
  git clone -q --depth 1 --branch "$tag" https://github.com/matrix-construct/tuwunel.git "$src"
fi
[[ "$tag" != "$TUWUNEL_VERSION" ]] || at_commit "$src" "$TUWUNEL_COMMIT"

# Features: upstream defaults minus everything Linux-only (io_uring, systemd,
# cpu_affinity), everything that talks to third parties (sentry telemetry,
# S3/GCS storage, LDAP, LiveKit, email, OIDC/MAS, URL previews), and JWT login.
features=(
  brotli_compression gzip_compression zstd_compression lz4_compression
  console element_hacks jemalloc markdown media_thumbnail release_max_log_level
)
cd "$src"
CARGO_TARGET_DIR="$target" cargo build --release --locked \
  --no-default-features --features "$(IFS=,; echo "${features[*]}")"

if [[ -n "${LICENSES:-}" ]]; then
  python3 "$here/scripts/licenses.py" cargo "$src/Cargo.toml" tuwunel \
    --no-default-features --features "$(IFS=,; echo "${features[*]}")" > "$LICENSES/tuwunel.json"
fi
mkdir -p "$bin_dir"
install -m 755 "$target/release/tuwunel" "$bin_dir/tuwunel"
echo "tuwunel $tag -> $bin_dir/tuwunel"

# The build folder is ~3 GB; sccache keeps the compiled dependencies, so the
# next build is quick without it. LOCAL_INBOX_KEEP_TARGET=1 keeps it.
[[ "${LOCAL_INBOX_KEEP_TARGET:-0}" == 1 ]] || rm -rf "$target"
