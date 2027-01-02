#!/usr/bin/env bash
# Pack the source code that belongs to a release. The bridges and libsignal
# are under the AGPL: whoever hands out the programs has to offer their
# complete source in the same place (section 6d). So it holds the pinned
# version of each part, for those under the AGPL with every library they are
# built from, and Corvy itself with the scripts that build it all.
#
#   scripts/source-archive.sh OUT.tar.xz
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
out="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
source "$here/scripts/lib.sh"
source "$here/versions.env"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
name="$(basename "$out" .tar.xz)"
top="$work/$name"; mkdir "$top"

get() {  # REPO TAG COMMIT FOLDER
  git -c advice.detachedHead=false clone -q --depth 1 --branch "$2" "https://github.com/$1.git" "$top/$4"
  at_commit "$top/$4" "$3"
}
mkdir "$top/corvy" && git -C "$here" archive HEAD | tar -x -C "$top/corvy"
get matrix-construct/tuwunel "$TUWUNEL_VERSION" "$TUWUNEL_COMMIT" tuwunel
for b in whatsapp signal slack meta; do
  get "mautrix/$b" "$(version_for $b)" "$(commit_for $b)" "mautrix-$b"
  git -C "$top/mautrix-$b" submodule update -q --init --depth 1
  (cd "$top/mautrix-$b" && go mod vendor)
done
lib="$top/mautrix-signal/pkg/libsignalgo/libsignal"
mkdir -p "$lib/.cargo"
(cd "$lib" && cargo vendor --locked --versioned-dirs vendor 2>/dev/null > "$work/vendored.toml")
cat "$work/vendored.toml" >> "$lib/.cargo/config.toml"
cat > "$top/README.txt" <<TXT
The source code of the programs in Corvy.app.

corvy              the window, inbox, the program that starts the WhatsApp bridge
                   (bridges/whatsapp), and the scripts that build everything
tuwunel            the Matrix server, $TUWUNEL_VERSION
mautrix-whatsapp   $MAUTRIX_WHATSAPP_VERSION, with its libraries in vendor
mautrix-signal     $MAUTRIX_SIGNAL_VERSION, the same; libsignal is in pkg/libsignalgo/libsignal
mautrix-slack      $MAUTRIX_SLACK_VERSION, the same
mautrix-meta       $MAUTRIX_META_VERSION, the same (Messenger and Instagram)

corvy/scripts/build-app.sh builds the app. It gets the parts from the
addresses in corvy/scripts; the copies here are the same.
TXT
COPYFILE_DISABLE=1 tar -C "$work" --exclude .git -cf - "$name" | xz -T0 -6 > "$out"
ls -lh "$out"
