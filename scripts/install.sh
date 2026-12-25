#!/usr/bin/env bash
# Install or repair local-inbox on this Mac: build what is missing, write the
# configs (never overwriting existing ones), create the secrets, load the
# launchd agents and create the owner account.
#
# Usage: scripts/install.sh [bridge …]     (default: linkedin whatsapp)
# Re-running is safe.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
source "$here/scripts/lib.sh"

bridges=("$@")
[[ ${#bridges[@]} -eq 0 ]] && bridges=(linkedin whatsapp)

for b in "${bridges[@]}"; do
  port_for "$b" >/dev/null
  if [[ "$b" == telegram && ! ( -s "$SECRETS/telegram-api-id" && -s "$SECRETS/telegram-api-hash" ) ]]; then
    echo "Telegram needs your own API key: create one at https://my.telegram.org/apps, then put" >&2
    echo "it in $SECRETS/telegram-api-id and $SECRETS/telegram-api-hash (mode 600)." >&2
    exit 1
  fi
done

mkdir -p "$BIN" "$DATA/tuwunel/db" "$DATA/appservices" "$LOGS"
mkdir -p -m 700 "$SECRETS"
chmod 700 "$SECRETS"

# --- binaries -------------------------------------------------------------
[[ -x "$BIN/tuwunel" ]] || "$here/scripts/build-tuwunel.sh"
for b in "${bridges[@]}"; do
  [[ -x "$BIN/mautrix-$b" ]] || "$here/scripts/build-bridges.sh" "$b"
done
"$here/scripts/build-inbox.sh"

# --- secrets --------------------------------------------------------------
secret registration-token >/dev/null
secret owner-password >/dev/null
secret doublepuppet-as-token >/dev/null
secret doublepuppet-hs-token >/dev/null
secret doublepuppet-localpart 12 >/dev/null

# --- Tuwunel --------------------------------------------------------------
conf="$DATA/tuwunel/tuwunel.toml"
if [[ ! -f "$conf" ]]; then
  fill "$here/config/tuwunel.toml.in" > "$conf"
fi
dp="$DATA/appservices/doublepuppet.yaml"
if [[ ! -f "$dp" ]]; then
  fill "$here/config/doublepuppet.yaml.in" > "$dp"
  chmod 600 "$dp"
fi
agent tuwunel "$BIN/tuwunel" -c "$conf"
wait_for_server

# --- owner account --------------------------------------------------------
if [[ ! -f "$SECRETS/owner.json" ]]; then
  register_owner
fi

# --- bridges --------------------------------------------------------------
for b in "${bridges[@]}"; do
  dir="$DATA/bridges/$b"
  mkdir -p "$dir"
  if [[ ! -f "$dir/config.yaml" ]]; then
    secret "provisioning-$b" >/dev/null
    {
      if [[ "$b" == telegram ]]; then
        TELEGRAM_API_ID="$(cat "$SECRETS/telegram-api-id")" TELEGRAM_API_HASH="$(cat "$SECRETS/telegram-api-hash")" \
          fill "$here/config/network-telegram.yaml"
      else
        cat "$here/config/network-$b.yaml"
      fi
      BACKFILL="$(backfill_for "$b")" PORT="$(port_for "$b")" NAME="$b" \
        PROVISIONING_SECRET="$(secret "provisioning-$b")" fill "$here/config/bridge-common.yaml.in"
    } > "$dir/config.yaml"
    chmod 600 "$dir/config.yaml"
    "$BIN/mautrix-$b" -g -c "$dir/config.yaml" -r "$dir/registration.yaml" >/dev/null
  fi
  install -m 600 "$dir/registration.yaml" "$DATA/appservices/$b.yaml"
done
# Tuwunel reads appservice_dir at startup.
restart_agent tuwunel
wait_for_server
for b in "${bridges[@]}"; do
  (cd "$DATA/bridges/$b" && agent "mautrix-$b" "$BIN/mautrix-$b" -c "$DATA/bridges/$b/config.yaml" -r "$DATA/bridges/$b/registration.yaml")
done

# --- indexer --------------------------------------------------------------
agent index "$BIN/inbox" index

echo
echo "local-inbox is running. Connect an account: \"$BIN/inbox\" login ${bridges[0]}"
