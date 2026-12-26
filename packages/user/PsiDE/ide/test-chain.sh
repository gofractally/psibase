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
printf '%s\n' '{"api":"http://pside.localhost","proxy":"unix:offline.sock","ca":null,"chain":"00000002cbee70b53881422fb24d18db724b2fa69c5b8c3531f4874ffda13b42","user":null,"token":null,"key":null}' > "$CLPSI_HOME/session.json"
if [ "$#" -eq 0 ]; then set -- tickets; fi
clpsi --proxy "unix:$CLPSI_HOME/offline.sock" --dev "pside=$base" pside test "$@"
