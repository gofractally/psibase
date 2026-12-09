#!/bin/bash
# WHAT A CHANNEL IS CALLED, on the two chains of two-chains.sh
# (gofractally/psibase#2448).
#
#   names.sh <build-dir> <work-dir> <clpsi>
#
# Run it on a pair that has not been registered yet. It:
#
# 1. names each network (`branding.setNetworkName`, an act of the chain's
#    own account `branding`): NAME_A on chain A, NAME_B on chain B. Setting
#    the name emits it as a merkle event;
# 2. waits until each name's checkpoint is irreversible, and runs run.sh:
#    the carrier's --register registers each chain on the other AND proves
#    its name in the same transaction, and a message goes each way;
# 3. shows what relay+1 says of the channels on both chains;
# 4. asks chain A to say its name again (`publishName`): refused, it said
#    it less than seven days ago under these producers;
# 5. renames chain A to RENAME_A (a change emits at once), and has the
#    relay app's plugin prove the new name on chain B from the terminal
#    client, as relay's own seat: `described`, `set_name`, `described`.
set -euo pipefail
BUILD=$(cd "${1:?usage: names.sh <build-dir> <work-dir> <clpsi>}" && pwd -P)
W=${2:?usage: names.sh <build-dir> <work-dir> <clpsi>}
CL=${3:?usage: names.sh <build-dir> <work-dir> <clpsi>}
HERE=$(cd "$(dirname "$0")" && pwd -P)
NAME_A=${NAME_A:-alphanet}; NAME_B=${NAME_B:-betanetwk}; RENAME_A=${RENAME_A:-gammanet1}
HOST_A=${HOST_A:-rlya.lvh.me}; HOST_B=${HOST_B:-rlyb.lvh.me}
A=$HOST_A:${PORT_A:-8827}; B=$HOST_B:${PORT_B:-8829}
CADIR=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}
PSIBASE=$BUILD/rust/release/psibase
KEY=6e616d65 # the key `name`, in hex

q() { curl -sS --cacert "$CADIR/ca.pem" "https://$2.$1/graphql" -H 'Content-Type: application/graphql' -d "query { $3 }"; }
field() { python3 -c "import json,sys;print(json.load(sys.stdin)['data']['$1'])"; }
push() { # chain-dir host json [--sign key]: what the chain answers, shortened
    (cd "$BUILD" && echo "$3" | "$PSIBASE" push -a "http://$2/" --proxy "unix:$W/$1/socket" "${@:4}" - 2>&1 | tail -3 | cut -c1-400) || true
}
call_it() { # chain-dir host name: the chain's own act; the producer's account pays
    push "$1" "$2" "[{\"sender\":\"prod\",\"service\":\"relay\",\"method\":\"chainId\",\"data\":{}},{\"sender\":\"branding\",\"service\":\"branding\",\"method\":\"setNetworkName\",\"data\":{\"name\":\"$3\"}}]" --sign "$W/$1/block.key"
}
emitted() { q "$1" merkle "events(emitter: \"branding\", key: \"$KEY\") { block }" | python3 -c "import json,sys;print(len(json.load(sys.stdin)['data']['events']))"; }
provable() { # root count: waits until `count` name events are emitted and the last one's checkpoint is irreversible
    for _ in $(seq 1 90); do
        if q "$1" merkle "identity { irreversible range } events(emitter: \"branding\", key: \"$KEY\") { block }" | python3 -c "
import json,sys
d=json.load(sys.stdin)['data']
blocks=[e['block'] for e in d['events']]
r=d['identity']['range']
sys.exit(0 if len(blocks) >= $2 and d['identity']['irreversible'] >= (max(blocks)//r + 1)*r + 1 else 1)" 2>/dev/null; then return 0; fi
        sleep 2
    done
    echo "the name of $1 did not become provable" >&2; return 1
}
CHAINS='chains { channel chain name nameTime nameSerial sameName changes endorsed }'

IDA=$(q $A relay chainId | field chainId); IDB=$(q $B relay chainId | field chainId)
echo "== each network is named: its name is emitted as a merkle event"
echo "A: $(call_it a $HOST_A "$NAME_A")"
echo "B: $(call_it b $HOST_B "$NAME_B")"
provable $A 1; provable $B 1
echo "A calls itself $(q $A branding networkName | field networkName); B calls itself $(q $B branding networkName | field networkName)"

echo "== run.sh: each chain registered and NAMED in one transaction, and a message each way"
"$HERE/run.sh" "$BUILD" "$W"

echo "== the channels, as relay+1 says"
echo "on B: $(q $B relay "$CHAINS")"
echo "on A: $(q $A relay "$CHAINS")"

echo "== chain A is asked to say its name again: refused"
push a $HOST_A '[{"sender":"carrier","service":"branding","method":"publishName","data":{}}]'

echo "== chain A is renamed $RENAME_A: the change emits at once"
call_it a $HOST_A "$RENAME_A"
provable $A 2
echo "A's name events: $(emitted $A)"

echo "== the relay app's plugin on chain B, from the terminal client (relay's own seat)"
export CLPSI_HOME=${CLPSI_HOME:-$W/clpsi-home} CLPSI_PASSPHRASE=${CLPSI_PASSPHRASE:-relay-test}
C() { "$CL" -a "https://$B" --cacert "$CADIR/ca.pem" "$@"; }
run() { echo "\$ clpsi $*"; C "$@" 2>&1 | tail -6 || true; }
(cd "$BUILD" && "$PSIBASE" key generate 2>/dev/null | head -1 > "$W/alice.key" && chmod 600 "$W/alice.key" &&
    "$PSIBASE" key show "$W/alice.key" > "$W/alice.pub.pem" &&
    "$PSIBASE" create -a "http://$HOST_B/" --proxy "unix:$W/b/socket" --sign "$W/b/block.key" -k "$W/alice.pub.pem" alice > /dev/null)
"$HERE/fuel.sh" "$BUILD" "$W/b" "$HOST_B" alice
C key import "$W/alice.key" --name alice > /dev/null
run login alice
run call relay set_provider "{\"chain\":\"$IDA\",\"root\":\"$A\"}"
run outside allow relay "relay.$A"
run outside allow relay "merkle.$A"
# relay itself listens on no channel and chain B has endorsed none, so the
# channel is named.
ON_B=$(q $B relay 'chains { channel chain }' | python3 -c "import json,sys;print([c['channel'] for c in json.load(sys.stdin)['data']['chains'] if c['chain']=='$IDA'][0])")
run call relay described "{\"from_chain\":\"$IDA\"}"
run call relay described "{\"from_chain\":\"$IDA\",\"channel\":\"$ON_B\"}"
run call relay set_name "{\"from_chain\":\"$IDA\",\"channel\":\"$ON_B\"}" --yes
sleep 3
run call relay described "{\"from_chain\":\"$IDA\",\"channel\":\"$ON_B\"}"
run call relay set_name "{\"from_chain\":\"$IDA\",\"channel\":\"$ON_B\"}" --yes
echo "on B: $(q $B relay "$CHAINS")"
