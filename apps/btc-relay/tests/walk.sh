#!/bin/bash
# The Bitcoin relay's first-time walk, from the command line, on a chain
# with the app deployed (tools/check-app runs it as its fourth check; the
# environment is check-app's, see its header). The app has no page: its
# first-time users are whoever sets the relay up and whoever brings headers.
#
# THE BITCOIN SIDE IS A TEST: there is no Bitcoin node here. The network is
# regtest, and its blocks are MINED BY THIS SCRIPT (tests/regtest.py: real
# double-SHA256 proof of work at regtest's target, with this run's clock).
# The deployed relay really checks each header.
#
# Every step prints "ok" or "FAIL"; the first failure ends the run.
set -uo pipefail
: "${BUILD:?}" "${CHAIN:?}" "${PSIBASE_HOST:?}" "${APP_DIR:?}" "${LOGS:?}" "${REPO:?}"
PSIBASE=$BUILD/rust/release/psibase
P() { "$PSIBASE" "$@" -a "http://$PSIBASE_HOST/" --proxy "unix:$CHAIN/socket"; }
W=$(dirname "$LOGS")/walk-btc-relay
mkdir -p "$W"
step() { # <what> <command...>
    local what=$1; shift
    if "$@" >> "$LOGS/walk-steps.log" 2>&1; then echo "ok   $what"; else echo "FAIL $what (see $LOGS/walk-steps.log)"; exit 1; fi
}
push() { echo "$1" | P push --trace error -; }
answer() { # <sender> <method> <data json>: the action's answer
    echo "[{\"sender\":\"$1\",\"service\":\"btcrelay\",\"method\":\"$2\",\"data\":$3}]" | P push --trace json - 2>> "$LOGS/walk-steps.log" | python3 -c '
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
walk(json.load(sys.stdin)); sys.exit(1)' "$2"
}
field() { python3 -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"; }
headers() { python3 -c 'import json,sys; print(json.dumps({"headers":[h["raw"] for h in json.load(open(sys.argv[1]))]}))' "$1"; }
id_of() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[int(sys.argv[2])]["id"])' "$1" "$2"; }
add() { push "[{\"sender\":\"alice\",\"service\":\"btcrelay\",\"method\":\"headers\",\"data\":$(headers "$1")}]"; }
MINE="python3 $APP_DIR/tests/regtest.py"

register_schema() {
    python3 -c 'import json,sys; print(json.dumps([{"sender":"btcrelay","service":"packages","method":"setSchema","data":{"schema":json.load(open(sys.argv[1]))}}]))' \
        "$APP_DIR/btc-relay.app/server/btcrelay.schema.json" | P push --trace error -
}
step "btcrelay registers its schema (packages.setSchema), so that the command line can send its actions" register_schema
accounts() { P create -i alice && bash "$REPO/tools/apps-demo/fuel.sh" "$BUILD" "$CHAIN" alice; }
step "somebody who will bring headers (alice) exists and has fuel" accounts

# SETTING THE RELAY UP: blocks 0 to 11 of a regtest chain, the last of
# them the trusted block; three confirmations.
mine_all() {
    $MINE chain 12 > "$W/context.json" &&
        $MINE extend "$W/context.json" 3 0 > "$W/more.json" &&
        $MINE extend "$W/context.json" 4 1 > "$W/fork.json" &&
        $MINE nowork "$W/more.json" > "$W/nowork.json" &&
        $MINE stray > "$W/stray.json"
}
step "a regtest chain is mined: twelve blocks, three more, a fork of four, a header without work and one that links to nothing" mine_all
not_owner() { ! push "[{\"sender\":\"alice\",\"service\":\"btcrelay\",\"method\":\"init\",\"data\":{\"network\":\"regtest\",\"checkpoint_height\":11,\"context\":$(headers "$W/context.json" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["headers"]))'),\"required\":3}}]"; }
step "somebody else cannot set the relay's trusted block" not_owner
init() { push "[{\"sender\":\"btcrelay\",\"service\":\"btcrelay\",\"method\":\"init\",\"data\":{\"network\":\"regtest\",\"checkpoint_height\":11,\"context\":$(headers "$W/context.json" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["headers"]))'),\"required\":3}}]"; }
step "btcrelay sets its trusted block (height 11 of regtest) and asks for three confirmations" init
at_11() { [ "$(answer alice getState '{}' | field height)" = 11 ]; }
step "the relay's state: regtest, at height 11 (getState)" at_11

# BRINGING HEADERS.
stray() { ! add "$W/stray.json"; }
step "a header that links to no block the relay has is refused" stray
nowork() { ! add "$W/nowork.json"; }
step "a header that links but does not carry its proof of work is refused" nowork
one() { python3 -c 'import json,sys; json.dump(json.load(open(sys.argv[1]))[:int(sys.argv[2])], open(sys.argv[3], "w"))' "$W/more.json" 2 "$W/two.json" && add "$W/two.json"; }
step "alice brings blocks 12 and 13" one
BLOCK12=$(id_of "$W/more.json" 0)
shallow() { ! push "[{\"sender\":\"alice\",\"service\":\"btcrelay\",\"method\":\"check\",\"data\":{\"block\":\"$BLOCK12\"}}]"; }
step "block 12 has two confirmations of the three it needs: not confirmed (check fails)" shallow
step "alice brings block 14" add "$W/more.json"
deep() { [ "$(answer alice check "{\"block\":\"$BLOCK12\"}" | field height)" = 12 ]; }
step "block 12 is confirmed now (check answers its header)" deep

# A FORK WITH MORE WORK: four blocks on the trusted block against three.
step "alice brings a fork of four blocks from the trusted block" add "$W/fork.json"
taken_over() { answer alice getState '{}' > "$W/state.json" && [ "$(field height < "$W/state.json")" = 15 ] && [ "$(field tip < "$W/state.json")" = "$(id_of "$W/fork.json" 3)" ] && [ "$(field paused < "$W/state.json")" = False ]; }
step "the fork has more work: it is the relay's chain now, at height 15, and the relay is not paused" taken_over
old_gone() { ! push "[{\"sender\":\"alice\",\"service\":\"btcrelay\",\"method\":\"check\",\"data\":{\"block\":\"$BLOCK12\"}}]" && [ "$(answer alice check "{\"block\":\"$(id_of "$W/fork.json" 0)\"}" | field height)" = 12 ]; }
step "the old block 12 is no longer confirmed; the fork's block 12 is" old_gone
