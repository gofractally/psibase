#!/bin/bash
# A fresh local chain with the tokens2 wallet on it, to try by hand.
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
# It WIPES <chain-dir> and KILLS whatever listens on <port>, and nothing
# else. That is why neither has a default: it once had one, and the
# default became somebody's chain.
#   BUILD  the build directory (default ~/psibase-tokens2-build)
#   PSIBASE_HOST  the network's host name (default psibase.localhost); give each
#                 test network its own, e.g. mynet.localhost, so a browser's
#                 passkeys and cookies for one are not offered to another
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
BUILD=${BUILD:-$HOME/psibase-tokens2-build}
HOST=${PSIBASE_HOST:-psibase.localhost}
export PSIBASE_HOST=$HOST
PORT=${1:?usage: demo-chain.sh <port> <chain-dir>  (the port is killed and the directory wiped: name both)}
CHAIN=${2:?usage: demo-chain.sh <port> <chain-dir>  (the port is killed and the directory wiped: name both)}
case "$PORT" in ''|*[!0-9]*) echo "demo-chain.sh: the port must be a number" >&2; exit 2;; esac
export PATH=$BUILD:$BUILD/rust/release:$PATH

[ -f "$CHAIN/psinode.pid" ] && kill "$(cat "$CHAIN/psinode.pid")" 2>/dev/null
lsof -ti "tcp:$PORT" | xargs kill 2>/dev/null
sleep 2
rm -rf "$CHAIN"
bash "$HERE/../page-load/boot-chain.sh" "$BUILD" "$PORT" "$CHAIN" 2>&1 | tail -6
cd "$BUILD"
P() { ./rust/release/psibase "$@" -a "http://$HOST/" --proxy "unix:$CHAIN/socket"; }
P install --package-source share/psibase/packages --local -y XIndex XEvents 2>&1 | tail -1
P install --package-source share/psibase/packages -y Tokens2 Www BtcWallet 2>&1 | tail -1

# Sign-up: through the local stand-in for GitHub (demo/local-node/oauth-stub.py,
# which checks nothing but gives each login one account) if it is listening,
# as on the other local chains; otherwise the development provider stays.
STUB=${STUB:-http://127.0.0.1:9911}
if curl -s -m 2 -o /dev/null "$STUB/authorize"; then
    # (An admin's request: over the node's socket, as in boot-chain.sh.)
    curl -sS --unix-socket "$CHAIN/socket" \
        -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" -o /dev/null \
        -w "sign-up through the stand-in at $STUB: %{http_code}\n" -d @- <<JSON
{"open":true,"sponsor":"signupsvc","dev_provider":false,"providers":[{"name":"github","label":"GitHub (local stand-in)",
 "client_id":"local-stub","client_secret":"local-stub-secret",
 "authorize_url":"$STUB/authorize","token_url":"$STUB/token","user_url":"$STUB/user",
 "scope":"read:user","id_field":"id","handle_field":"login","token_auth":"post"}]}
JSON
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
# exists, billing in it is on, and somebody who signs up starts with 100.00
# of it and fuel. The first producer, `prod`, holds the treasury, which is
# what give.sh pays from. Nothing here makes a token.
TOKEN=$(echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | P push --trace json - | returned prod get_token)
[ -n "$TOKEN" ] && [ "$TOKEN" != "None" ] || { echo "the boot made no network token: is the Genesis package in this build?" >&2; exit 1; }
# `prod` may have accounts that the command line makes funded as a page
# sign-up is (fund.sh, store.sh): 100.0000 PSI, accepted, and fuel.
echo '[{"sender":"prod","service":"genesis","method":"set_sponsor","data":{"account":"prod","enabled":true}}]' | P push - > /dev/null \
    || echo "prod could not be named a sponsor: accounts made by the command line will have no fuel" >&2
echo "$TOKEN" > "$CHAIN/psi-token"
echo "token #$TOKEN is PSI; prod holds the treasury"
echo "open:  https://$HOST:$PORT"
echo "admin: https://x-admin.$HOST:$PORT   one-time password: $(cat "$CHAIN/admin-enroll-password.txt" 2>/dev/null)"
echo "then:  CHAIN=$CHAIN $HERE/give.sh <your account>     (sends it another 100.0000 PSI)"
echo "and:   CHAIN=$CHAIN $HERE/store.sh     (a small store that is paid through the wallet)"
