#!/bin/bash
# THE TERMINAL CLIENT ON THE TWO CHAINS OF two-chains.sh, after run.sh
# (gofractally/psibase#2448): the relay app's plugin through a real host.
#
#   clpsi-run.sh <build-dir> <work-dir> <clpsi> [<dir of relay's client/client-plugin.wasm> <dir of rly-echo's>]
#
# On chain B it makes an account `alice` with a key and fuel, signs the
# terminal client in as her, and then:
#
# AS RELAY'S OWN SEAT (`clpsi call relay …`): enters the provider of chain
# A, shows the refusal while its two hosts are not on her list, allows
# them, and asks `carried` and `void` of message 1 (which run.sh left
# unreceived): answered from chain A through the host's `outside` call.
#
# AS ANOTHER APP'S SEAT (`clpsi call rly-echo receive …`): rly-echo's
# plugin opens a transaction, relay's plugin proves the message into it
# (`prove_into`: the evidence attached in relay's name), and rly-echo's
# own `receive` is submitted with the body from chain A's `relayBody`.
#
# The two directories load the plugins from a build instead of the
# chains' sites (`clpsi --dev`): rly-echo's is not packaged.
set -euo pipefail
BUILD=$(cd "${1:?usage: clpsi-run.sh <build-dir> <work-dir> <clpsi> [relay-plugin-dir echo-plugin-dir]}" && pwd -P)
W=${2:?} ; CL=${3:?}
HOST_A=${HOST_A:-rlya.lvh.me}; HOST_B=${HOST_B:-rlyb.lvh.me}
A=$HOST_A:${PORT_A:-8827}; B=$HOST_B:${PORT_B:-8829}
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}/ca.pem
export CLPSI_HOME=${CLPSI_HOME:-$W/clpsi-home} CLPSI_PASSPHRASE=${CLPSI_PASSPHRASE:-relay-test}
DEV=()
[ -n "${4:-}" ] && DEV+=(--dev "relay=$4")
[ -n "${5:-}" ] && DEV+=(--dev "rly-echo=$5")
C() { "$CL" -a "https://$B" --cacert "$CA" "${DEV[@]}" "$@"; }
run() { echo "\$ clpsi $*"; C "$@" 2>&1 | tail -5 || true; }
q() { curl -sS --cacert "$CA" "https://$2.$1/graphql" -H 'Content-Type: application/graphql' -d "query { $3 }"; }
field() { python3 -c "import json,sys;print(json.load(sys.stdin)['data']['$1'])"; }
IDA=$(q $A relay chainId | field chainId); IDB=$(q $B relay chainId | field chainId)

(cd "$BUILD" && ./rust/release/psibase key generate 2>/dev/null | head -1 > "$W/alice.key" && chmod 600 "$W/alice.key" &&
    ./rust/release/psibase key show "$W/alice.key" > "$W/alice.pub.pem" &&
    ./rust/release/psibase create -a "http://$HOST_B/" --proxy "unix:$W/b/socket" --sign "$W/b/block.key" -k "$W/alice.pub.pem" alice > /dev/null)
"$(dirname "$0")/fuel.sh" "$BUILD" "$W/b" "$HOST_B" alice
C key import "$W/alice.key" --name alice > /dev/null
run login alice

echo "== relay's own seat"
run call relay set_provider "{\"chain\":\"$IDA\",\"root\":\"$A\"}"
run call relay carried "{\"from_chain\":\"$IDA\",\"to_chain\":\"$IDB\",\"seq\":1}"
run outside allow relay "relay.$A"
run outside allow relay "merkle.$A"
run call relay carried "{\"from_chain\":\"$IDA\",\"to_chain\":\"$IDB\",\"seq\":1}"
run call relay void "{\"from_chain\":\"$IDA\",\"seq\":1}" --yes

echo "== rly-echo's seat: its own receive, with relay's proof attached"
BODY=$(q $A rly-echo "relayBody(toChain: \"$IDB\", seq: \"1\")" | field relayBody)
run call rly-echo set_provider "{\"chain\":\"$IDA\",\"root\":\"$A\"}"
run outside allow rly-echo "relay.$A" --via relay
run outside allow rly-echo "merkle.$A" --via relay
run call rly-echo receive "{\"from_chain\":\"$IDA\",\"seq\":1,\"body\":\"$BODY\"}" --yes
CH=$(q $B relay "listening(service: \"rly-echo\", chain: \"$IDA\")" | field listening)
echo "message 1 on B: $(q $B relay "processed(channel: \"$CH\", seq: \"1\") { processed voided }")"
