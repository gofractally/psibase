#!/bin/bash
# A fresh local chain with the tokens wallet on it, to try by hand.
#
#   demo-chain.sh <port> <chain-dir>        (both are required: no default)
#
# Boots a development chain (tools/page-load/boot-chain.sh), installs the
# node's history indexer (first, so that what the packages after it emit is
# indexed), the event socket, the wallet and the home page, and points
# sign-up at the local stand-in for GitHub if it is running. The boot itself
# makes the network's token, PSI, switches billing on, funds whoever signs
# up (100.0000 PSI and fuel) and points the network's bare name at the home
# page. `give.sh <account>` sends an account more PSI from the treasury.
#
# It WIPES <chain-dir>, and nothing else: that is why it has no default (it
# once had one, and the default became somebody's chain). It REFUSES, and
# removes nothing, where a psinode is running with that directory or that
# host, or anything listens on <port>: it stops no process. Stop your old
# node yourself (`kill $(cat <chain-dir>/psinode.pid)`) before running it
# again for the same directory.
#   BUILD  the build directory (default ~/psibase-tokens-build)
#   PSINODE_BIN  the node to start (default the build's psinode-rs, as a
#                test node: see boot-chain.sh)
#   PSIBASE_HOST  the network's host name (default psibase.localhost); give each
#                 test network its own, e.g. mynet.localhost, so a browser's
#                 passkeys and cookies for one are not offered to another
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
BUILD=${BUILD:-$HOME/psibase-tokens-build}
HOST=${PSIBASE_HOST:-psibase.localhost}
export PSIBASE_HOST=$HOST
PORT=${1:?usage: demo-chain.sh <port> <chain-dir>  (the directory is wiped: name both)}
CHAIN=${2:?usage: demo-chain.sh <port> <chain-dir>  (the directory is wiped: name both)}
case "$PORT" in ''|*[!0-9]*) echo "demo-chain.sh: the port must be a number" >&2; exit 2;; esac
export PATH=$BUILD:$BUILD/rust/release:$PATH

# NOTHING IN USE IS TOUCHED, as in boot-chain.sh. This script once killed
# whatever listened on its port and removed the directory it was given; a
# port and a directory named by mistake were then somebody's running
# chain. Before it removes or starts anything: a psinode running with this
# directory or this host, or a listener on the port, ends the run here.
# There is no flag to go on regardless: it stops no process (it cannot
# know that it started one), and it removes the directory only where no
# node runs in it. Stopping an old node is the caller's own act.
refuse() { echo "demo-chain.sh: $1" >&2; exit 3; }
[ ! -e "$CHAIN" ] || [ -d "$CHAIN" ] || refuse "$CHAIN is not a directory"
# (Compared with the directory as it is named and as it resolves: /tmp is /private/tmp on a Mac.)
REAL=$( (cd "$CHAIN" 2>/dev/null && pwd -P) || echo "$CHAIN")
RUNNING=$(ps -axo pid=,command= | awk -v dir="${CHAIN%/}" -v real="$REAL" -v host="$HOST" '
    { exe = $2; sub(/.*\//, "", exe); if (exe != "psinode" && exe != "psinode-rs") next
      for (i = 3; i <= NF; i++) {
          d = $i; sub(/\/+$/, "", d)
          if (d == dir || d == real) { print "pid " $1 " runs with the directory " $i; next }
          if (($i == "--host" && $(i + 1) == host) || $i == "--host=" host) { print "pid " $1 " runs with --host " host; next }
      } }')
[ -z "$RUNNING" ] || refuse "a node is running for this chain ($(echo "$RUNNING" | head -1)): stop it yourself, or choose another directory and host; nothing was removed"
# (lsof exits 1 when nothing listens, which is the usual case.)
LISTENING=$( (lsof -nP -iTCP:"$PORT" -sTCP:LISTEN 2>/dev/null || true) | awk 'NR > 1 { print $1 " (pid " $2 ")"; exit }')
[ -z "$LISTENING" ] || refuse "port $PORT is in use by $LISTENING: stop it yourself, or choose another port; nothing was removed"
# The directory of a chain that is not running: wiped, as this script says it does.
rm -rf "$CHAIN"
bash "$HERE/../page-load/boot-chain.sh" "$BUILD" "$PORT" "$CHAIN" 2>&1 | tail -7
cd "$BUILD"
P() { ./rust/release/psibase "$@" -a "http://$HOST/" --proxy "unix:$CHAIN/socket"; }
P install --package-source share/psibase/packages --local -y XIndex XEvents 2>&1 | tail -1
P install --package-source share/psibase/packages -y Tokens Www BtcWallet 2>&1 | tail -1

# Sign-up: through the local stand-in for GitHub (demo/local-node/oauth-stub.py,
# which checks nothing but gives each login one account) if it is listening,
# as on the other local chains; otherwise the development provider stays.
STUB=${STUB:-http://127.0.0.1:9911}
if curl -s -m 2 -o /dev/null "$STUB/authorize"; then
    # (An admin's request: over the node's socket, as in boot-chain.sh.)
    curl -sS --unix-socket "$CHAIN/socket" \
        -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" -o /dev/null \
        -w "sign-up through the stand-in at $STUB: %{http_code}\n" -d @- <<JSON
{"open":true,"inviter":"signupsvc","dev_provider":false,"providers":[{"name":"github","label":"GitHub (local stand-in)",
 "client_id":"local-stub",
 "authorize_url":"$STUB/authorize","token_url":"$STUB/token","user_url":"$STUB/user",
 "scope":"read:user","id_field":"id","handle_field":"login","token_auth":"post"}]}
JSON
    # The provider's client secret is in the node's vault, under the sign-up
    # service's name for the provider. (A test node's vault asks for no
    # passkey touch: the socket sets it.)
    curl -sS --unix-socket "$CHAIN/socket" \
        -X POST "http://x-admin.$HOST/vault/set-secret" -H "Content-Type: application/json" -o /dev/null \
        -w "the stand-in's client secret in the vault: %{http_code}\n" \
        -d '{"label":"x-signup.github","value":"local-stub-secret"}'
else
    echo "no stand-in at $STUB: the development provider (no identity check) stays"
fi

# What an action returned, from a pushed transaction's trace.
returned() { # <sender> <method> [field]
    python3 -c '
import json, sys
sender, method, field = sys.argv[1], sys.argv[2], (sys.argv[3] if len(sys.argv) > 3 else None)
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("sender") == sender and a.get("method") == method and x.get("retval") is not None:
            print(x["retval"][field] if field else x["retval"]); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))' "$@"
}
# The network's token, PSI, is made by the boot (the Genesis package): it
# exists, billing in it is on, and somebody who signs up is given fuel and
# is SENT 100.00 of it, which waits, held by the invite service, until they accept PSI
# in their wallet and take it (the sign-up accepts nothing for them). The first producer, `prod`, holds the treasury, which is
# what give.sh pays from. Nothing here makes a token.
TOKEN=$(echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | P push --trace json - | returned prod get_token)
[ -n "$TOKEN" ] && [ "$TOKEN" != "None" ] || { echo "the boot made no network token: is the Genesis package in this build?" >&2; exit 1; }
# (fund.sh and store.sh: an account the command line acts as accepts PSI
# itself and is paid, fuel too, from the treasury.)
echo "$TOKEN" > "$CHAIN/psi-token"
echo "token #$TOKEN is PSI; prod holds the treasury"
echo "open:  https://$HOST:$PORT"
echo "admin: https://x-admin.$HOST:$PORT   one-time password: $(cat "$CHAIN/admin-enroll-password.txt" 2>/dev/null)"
echo "first: sign up; your wallet shows 0.0000 PSI of your own and 100.0000 waiting from the invite: open PSI, accept its terms and claim it"
echo "then:  CHAIN=$CHAIN $HERE/give.sh <your account>     (sends it another 100.0000 PSI; it waits in your wallet unless you take PSI in automatically)"
echo "and:   CHAIN=$CHAIN $HERE/store.sh     (a small store that is paid through the wallet)"
