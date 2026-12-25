#!/bin/sh
# Use clpsi's existing app loader with an isolated, unsigned test profile.
# The transport is a nonexistent socket in a new private directory. We never
# read a developer's keys, current network or active clpsi session.
set -eu
base=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
command -v clpsi >/dev/null || { echo "Install a matching clpsi to use the terminal runner. The browser version runs standalone." >&2; exit 1; }
umask 077
CLPSI_HOME=$(mktemp -d "${TMPDIR:-/tmp}/pside.XXXXXXXX")
export CLPSI_HOME
trap 'rm -rf -- "$CLPSI_HOME"' EXIT
unset PSIBASE_TOKEN PSIBASE_CA CLPSI_PASSPHRASE
# The transport is intentionally disconnected. Only local Wasm can be loaded.
printf '%s\n' '{"api":"http://pside.localhost","proxy":"unix:offline.sock","ca":null,"chain":"000000027ef905cd6f42a86d923fb96f89944beca3e6f9d4f1b8019dcded7ecc","user":null,"token":null,"key":null}' > "$CLPSI_HOME/session.json"
if [ "$#" -eq 0 ]; then set -- tickets; fi
clpsi --proxy "unix:$CLPSI_HOME/offline.sock" --dev "pside=$base" pside test "$@"
