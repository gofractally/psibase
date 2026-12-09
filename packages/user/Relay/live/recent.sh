#!/bin/bash
# HOW LONG FROM A SEND TO THE MESSAGE ACCEPTED ON THE OTHER CHAIN
# (gofractally/psibase#2448, RECENT-PROOF.md), on the two chains of
# two-chains.sh AFTER run.sh (each chain registered on the other, rly-echo
# listening).
#
#   recent.sh <build-dir> <work-dir> [count]
#
# For each of `count` messages (default 5) from chain A to chain B: sends
# it, then runs the carrier again and again (`--once`) until rly-echo on B
# has received it, and prints the wall-clock time from just before the
# send was pushed, and from when the push returned, to the receive; and
# which proof carried it. Then the same with `--wait-checkpoint`: the
# carrier proves by the checkpoint only.
#
# MERKLE_AT (optional): the address the carrier asks for chain A's proofs,
# when it is to be a node other than the one that sends (a node that does
# not produce). Default: chain A's own.
set -euo pipefail
BUILD=$(cd "${1:?usage: recent.sh <build-dir> <work-dir> [count]}" && pwd -P)
WORK=${2:?usage: recent.sh <build-dir> <work-dir> [count]}
COUNT=${3:-5}
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
PSIBASE=$BUILD/rust/release/psibase
HOST_A=${HOST_A:-rlya.lvh.me}; HOST_B=${HOST_B:-rlyb.lvh.me}
A=https://$HOST_A:${PORT_A:-8827}/
B=https://$HOST_B:${PORT_B:-8829}/
FROM=${MERKLE_AT:-$A}
export RELAY_CARRIER_CA=$CA/ca.pem
now() { python3 -c 'import time;print(int(time.time()*1000))'; }
query() { local host=${1#https://}; host=${host%/}; curl -sS --cacert "$CA/ca.pem" "https://$2.$host/graphql" -H 'Content-Type: application/graphql' -d "query { $3 }"; }
field() { python3 -c "import json,sys;print(json.load(sys.stdin)['data']['$1'])"; }
hex() { printf '%s' "$1" | xxd -p | tr -d '\n'; }
ID_B=$(query $B relay chainId | field chainId)

measure() { # label, extra carrier arguments...
    local label=$1; shift
    for n in $(seq 1 "$COUNT"); do
        local seq before sent after out how
        seq=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
        before=$(now)
        (cd "$BUILD" && echo "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"send\",\"data\":{\"toChain\":\"$ID_B\",\"toService\":\"rly-echo\",\"body\":\"$(hex "timed $label $seq")\",\"days\":1}}]" | "$PSIBASE" push -a "http://$HOST_A/" --proxy "unix:$WORK/a/socket" - > /dev/null)
        sent=$(now)
        while :; do
            out=$("$CARRY" "$FROM" $B --as carrier --once --from-seq "$seq" "$@" 2>&1 || true)
            if echo "$out" | grep -q "message $seq received by"; then break; fi
            [ $(( $(now) - before )) -lt 120000 ] || { echo "$label: message $seq was not received in 120 s; the carrier last said: $(echo "$out" | tail -1)"; exit 1; }
            sleep 0.2
        done
        after=$(now)
        how=checkpoint; echo "$out" | grep -q "proven by its own block" && how=block
        echo "$label: message $seq received $(( after - before )) ms after the send was pushed, $(( after - sent )) ms after the push returned; proven by its $how"
    done
}
measure "by block" "${@:4}"
measure "by checkpoint" --wait-checkpoint
