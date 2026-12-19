# What the walk does on the chain and to "Bitcoin" from the command line:
# sourced by walk.sh (the set-up) and by side.sh (one step at a time, asked
# for by browser.mjs while the page is watched). The environment is
# check-app's (tools/check-app's header).
#
# THE BITCOIN SIDE IS A TEST. There is no Bitcoin node: the network is
# regtest, its blocks are mined by tests/bitcoin.py at this run's clock,
# and a "broadcast" is this script putting a transaction in a block it
# mines. The relay really checks every header, the bridge every proof, and
# the three providers are their real daemons with secrets of their own.
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${HTTP_PORT:?}" "${APP_DIR:?}" "${LOGS:?}" "${REPO:?}"
PSIBASE=$BUILD/rust/release/psibase
RELAY_DIR=$REPO/apps/btc-relay
SIGNING_DIR=$REPO/apps/signing
DAEMON=$SIGNING_DIR/offchain/daemon/target/release/signing-daemon
W=$(dirname "$LOGS")/walk-bitcoin
# (A chain that stays up names a player of its own, WALK_BTC: one that takes
# bitcoin.py's commands and mines at the clock's time.)
BTC=${WALK_BTC:-"python3 $APP_DIR/tests/bitcoin.py"}
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
push() { echo "$1" | P push --trace error -; }
fuel() { bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" "$1"; }
answer() { # <sender> <service> <method> <data json>: the action's answer
    echo "[{\"sender\":\"$1\",\"service\":\"$2\",\"method\":\"$3\",\"data\":$4}]" | P push --trace json - 2>> "$LOGS/walk-steps.log" | python3 -c '
import json, sys
method = sys.argv[1]
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == method and x.get("retval") is not None:
            print(json.dumps(x["retval"])); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin)); sys.exit(1)' "$3"
}
field() { python3 -c 'import json,sys; v=json.load(sys.stdin)
for k in sys.argv[1].split("."): v = v[int(k)] if isinstance(v, list) else v[k]
print(v)' "$1"; }
siblings() { python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))["siblings"]))' "$1"; }
# One more block on the chain (with `root`, if given), brought to the relay. Prints {"raw","id"}.
mined() { # [root]
    local block
    block=$($BTC mine "$W/bitcoin.json" "$@") || return 1
    push "[{\"sender\":\"publisher\",\"service\":\"btcrelay\",\"method\":\"headers\",\"data\":{\"headers\":[\"$(echo "$block" | field raw)\"]}}]" >&2 || return 1
    echo "$block"
}
# One more block on the chain (with `root`, if given) that NOBODY brings to the relay: the relay
# learns of it only from whoever proves something in it. Prints {"raw","id"}.
mined_quietly() { $BTC mine "$W/bitcoin.json" "$@"; }
height() { python3 -c 'import json,sys; print(len(json.load(open(sys.argv[1]))) - 1)' "$W/bitcoin.json"; }
daemons() { local i; for i in 0 1 2; do "$DAEMON" once "$W/daemon-$i.json" || true; done; }
until_true() { # <tries> <test command...>: one pass of each daemon, then the test
    local tries=$1; shift
    for _ in $(seq 1 "$tries"); do
        daemons
        if "$@"; then return 0; fi
        sleep 2
    done
    return 1
}
