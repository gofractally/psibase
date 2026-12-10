#!/bin/bash
# REAL CLAIMS AS verify-rly RECEIVES THEM, from the two chains of
# two-chains.sh (gofractally/psibase#2448), for measuring what a claim
# costs to check.
#
#   claims.sh <build-dir> <work-dir> <out-dir>
#
# Each file left in <out-dir> is the argument bytes of one run of
# `verify-rly.verifySys`: the pssz of (transactionHash, claim, proof), as
# the node packs them for the claim's verify service. The carrier leaves
# them (--save-claims) from the transactions it posts, and every one of
# those transactions is accepted by the receiving chain before the next
# step: a file here is a claim a chain took.
#
# The steps, A to B:
#   1-register     chain A is registered on B: its descent, and the name
#                  it calls itself (a checkpoint and the name event)
#   2-block        a message proven by its own block
#   3-checkpoint   a message proven by its checkpoint
#   4-change       a message proven by its own block after chain A changed
#                  its consensus, for a channel that has not followed the
#                  change: the proof carries the change
#   5-block-after, 6-checkpoint-after
#                  the same as 2 and 3 once the channel has followed the
#                  change
#
# PRODUCERS: the producers chain A changes to in step 4, as the JSON list
# `setConsensus` takes ([{"name":..,"auth":{..}},..]); every one of them
# must be running and joined. Without it: the one producer again.
# CHANGE_ARGS: carrier arguments for step 4; --wait-checkpoint has that
# message proven by its checkpoint, so the checkpoint proof carries the
# change.
set -euo pipefail
BUILD=$(cd "${1:?usage: claims.sh <build-dir> <work-dir> <out-dir>}" && pwd -P)
WORK=${2:?usage: claims.sh <build-dir> <work-dir> <out-dir>}
OUT=${3:?usage: claims.sh <build-dir> <work-dir> <out-dir>}
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
PSIBASE=$BUILD/rust/release/psibase
HOST_A=${HOST_A:-rlya.lvh.me}; HOST_B=${HOST_B:-rlyb.lvh.me}
A=https://$HOST_A:${PORT_A:-8827}/
B=https://$HOST_B:${PORT_B:-8829}/
export RELAY_CARRIER_CA=$CA/ca.pem
mkdir -p "$OUT"

query() { # root service query
    local host=${1#https://}; host=${host%/}
    curl -sS --cacert "$CA/ca.pem" "https://$2.$host/graphql" -H 'Content-Type: application/graphql' -d "query { $3 }"
}
field() { python3 -c "import json,sys;d=json.load(sys.stdin);print(d['data']['$1'] if 'data' in d and d['data'] else d)"; }
push() { # chain-dir host json [sign]
    (cd "$BUILD" && echo "$3" | "$PSIBASE" push -a "http://$2/" --proxy "unix:$WORK/$1/socket" ${4:+--sign "$4"} -)
}
hex() { printf '%s' "$1" | xxd -p | tr -d '\n'; }
send() { # text: rly-echo on A sends to rly-echo on B
    push a "$HOST_A" "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"send\",\"data\":{\"toChain\":\"$ID_B\",\"toService\":\"rly-echo\",\"body\":\"$(hex "$1")\",\"days\":1}}]" > /dev/null
}
processed() { # seq
    query $B relay "processed(channel: \"$ON_B\", seq: \"$1\") { processed voided }" | python3 -c "import json,sys;print(json.load(sys.stdin)['data']['processed']['processed'])"
}
carried() { # step seq carrier-args...: carries until B has processed the message
    local step=$1 seq=$2; shift 2
    for _ in $(seq 1 60); do
        "$CARRY" $A $B --as carrier --once --from-seq "$seq" --save-claims "$OUT/$step" "$@" || true
        [ "$(processed "$seq")" = "True" ] && return 0
        sleep 2
    done
    echo "message $seq was not received on B" >&2; return 1
}

ID_A=$(query $A relay chainId | field chainId)
ID_B=$(query $B relay chainId | field chainId)

echo "== 1: A is registered on B"
"$CARRY" $A $B --as carrier --register --once --save-claims "$OUT/1-register" || true
ON_B=$(query $B relay "chains { channel chain }" | python3 -c "
import json,sys
rows=[c for c in json.load(sys.stdin)['data']['chains'] if c['chain']=='$ID_A']
print(rows[0]['channel'] if rows else '')")
[ -n "$ON_B" ] || { echo "chain A was not registered on B" >&2; exit 1; }
push b "$HOST_B" "[{\"sender\":\"carrier\",\"service\":\"rly-echo\",\"method\":\"listen\",\"data\":{\"fromChain\":\"$ID_A\",\"channel\":\"$ON_B\"}}]" > /dev/null

echo "== 2: a message by its own block"
SEQ=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
send "by its block"
carried 2-block "$SEQ"

echo "== 3: a message by its checkpoint"
SEQ=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
send "by its checkpoint"
carried 3-checkpoint "$SEQ" --wait-checkpoint

echo "== 4: a message after a change of consensus on A that the channel has not followed"
CLAIM=$(python3 -c "import json;k=json.load(open('$WORK/a/keys.json'))[0];print(json.dumps({'service':k['service'],'rawData':k['rawData']}))")
FIRST='{"sender":"prod","service":"relay","method":"chainId","data":{}}'
BEFORE=$(query $A merkle "descent { claim }" | python3 -c "import json,sys;print(json.load(sys.stdin)['data']['descent']['claim'])")
PRODUCERS=${PRODUCERS:-"{\"name\":\"prod\",\"auth\":$CLAIM}"}
push a "$HOST_A" "[$FIRST,{\"sender\":\"producers\",\"service\":\"producers\",\"method\":\"setConsensus\",\"data\":{\"consensus\":{\"BftConsensus\":{\"producers\":[$PRODUCERS]}}}}]" "$WORK/a/block.key" > /dev/null
for _ in $(seq 1 60); do
    sleep 2
    query $A merkle "identity { changePending }" | grep -q '"changePending":false' || continue
    [ "$(query $A merkle "descent { claim }" | python3 -c "import json,sys;print(json.load(sys.stdin)['data']['descent']['claim'])")" != "$BEFORE" ] && break
done
SEQ=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
send "after a change"
carried 4-change "$SEQ" ${CHANGE_ARGS:-}

echo "== 5: a message by its own block, the channel having followed the change"
SEQ=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
send "by its block, after"
carried 5-block-after "$SEQ"

echo "== 6: a message by its checkpoint, the channel having followed the change"
SEQ=$(query $A relay "sent(toChain: \"$ID_B\")" | field sent)
send "by its checkpoint, after"
carried 6-checkpoint-after "$SEQ" --wait-checkpoint

echo "== what is in $OUT"
(cd "$OUT" && for file in */*.verify-args; do printf '%8d  %s\n' "$(wc -c < "$file")" "$file"; done)
