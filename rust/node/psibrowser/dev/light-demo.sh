#!/bin/bash
# A scratch network for light mode, and light mode against it.
#
#   light-demo.sh start <platform> <work> [--window]    boots the chain, starts light mode
#   light-demo.sh stop  <work>                          stops both and deletes <work>
#
# <platform>: a build tree that holds psinode, rust/release/psibase and share/psibase/packages (read and
#   run only). Its Merkle package must have the `blockSigned` query (this branch's): light mode needs it
#   on a crash-tolerant chain. PACKAGES=<dir> names another package set.
# <work>: a directory this script makes and `stop` deletes. Nothing else is written anywhere.
#
# The chain: ONE producer WITH A BLOCK KEY, crash-tolerant (as a dev chain boots), DevDefault + Merkle +
# Forum. That is all light mode needs: a block is final by that producer's signature, and the window's
# title says so. CONSENSUS=bft makes the one producer a BFT set (final by the producers' commits).
#
# NODE_ARGS: more options for the node (e.g. --p2p, to let other nodes join).
# Ports (loopback): NODE_PORT (8391) the node, LIGHT_PORT (8392) light mode. The network is
# psilight.localhost. Without --window light mode runs headless: ask it with
#   curl -H 'Host: forum.psilight.localhost:8392' -H 'Accept-Encoding: br' -i http://127.0.0.1:8392/
#   dev/light-walk.py 8392 8391 psilight.localhost forum
set -euo pipefail
HOST=psilight.localhost
NODE_PORT=${NODE_PORT:-8391}
LIGHT_PORT=${LIGHT_PORT:-8392}
here=$(cd "$(dirname "$0")/.." && pwd)
BROWSER=${PSIBROWSER:-$here/target/release/psibrowser}

case "${1:-}" in
stop)
    work=${2:?light-demo.sh stop <work>}
    [ -f "$work/light-demo" ] || { echo "$work was not made by this script" >&2; exit 3; }
    for pid in "$work/light.pid" "$work/node/psinode.pid"; do [ -f "$pid" ] && kill "$(cat "$pid")" 2>/dev/null || true; done
    rm -rf "$work"; echo stopped; exit 0 ;;
start) ;;
*) sed -n 2,22p "$0"; exit 2 ;;
esac
platform=$(cd "${2:?light-demo.sh start <platform> <work>}" && pwd)
work=${3:?light-demo.sh start <platform> <work>}
window=${4:-}
[ ! -e "$work" ] || { echo "$work exists" >&2; exit 3; }
[ -x "$BROWSER" ] || { echo "no psibrowser at $BROWSER (cargo build --release, or PSIBROWSER=<path>)" >&2; exit 3; }
for port in "$NODE_PORT" "$LIGHT_PORT"; do
    if lsof -nP -iTCP:"$port" -sTCP:LISTEN >/dev/null 2>&1; then echo "port $port is in use" >&2; exit 3; fi
done
mkdir -p "$work"; work=$(cd "$work" && pwd); touch "$work/light-demo"
dir=$work/node; mkdir "$dir"
packages=${PACKAGES:-$platform/share/psibase/packages}
psibase() { (cd "$platform" && rust/release/psibase "$@" --proxy "unix:$dir/socket"); }
api="-a http://$HOST/"
ask() { curl -sS --unix-socket "$dir/socket" "http://$1.$HOST$2" "${@:3}"; }

(cd "$platform" && rust/release/psibase key generate 2>/dev/null | head -1 > "$dir/block.key"); chmod 600 "$dir/block.key"
# (A node that listens on TCP wants a way to enrol an administrator; nobody enrols one here.)
export PSIBASE_ADMIN_ENROLL_PASSWORD=$(python3 -c "import secrets;print('-'.join(secrets.token_hex(3) for _ in range(4)))")
export PSINODE_RS_PREFIX=$platform
(cd "$platform"; nohup ./psinode "$dir" --producer prod --key "$(cat "$dir/block.key")" --host "$HOST" ${NODE_ARGS:-} --listen "$NODE_PORT" --listen "$dir/socket" > "$work/node.log" 2>&1 < /dev/null & echo $! > "$dir/psinode.pid")
for _ in $(seq 1 120); do [ -S "$dir/socket" ] && break; sleep 0.5; done
psibase boot $api -p prod --block-key "$dir/block.key" --package-source "$packages" DevDefault Merkle > "$work/boot.log" 2>&1 || { tail -5 "$work/boot.log"; exit 1; }
settled() { for _ in $(seq 1 120); do
    reply=$(ask merkle /graphql -H 'Content-Type: application/graphql' -d 'query { identity { chain changePending bft } }' 2>/dev/null || true)
    case "$reply" in *'"changePending":false'*) [ "${1:-}" != bft ] && return 0; case "$reply" in *'"bft":true'*) return 0 ;; esac ;; esac
    sleep 1; done; echo "the chain did not settle: $reply" >&2; return 1; }
settled
if [ "${CONSENSUS:-cft}" = bft ]; then
    claim=$(ask x-admin /native/admin/keys | python3 -c "import json,sys;k=json.load(sys.stdin)[0];print(json.dumps({'service':k['service'],'rawData':k['rawData']}))")
    proof=$(ask x-admin /native/admin/keys/prove -H 'Content-Type: application/json' -d "{\"account\":\"prod\",\"claim\":$claim}" | python3 -c "import json,sys;print(json.load(sys.stdin)['proof'])")
    echo "[{\"sender\":\"prod\",\"service\":\"producers\",\"method\":\"regCandidate\",\"data\":{\"endpoint\":\"\",\"claim\":$claim,\"proof\":\"$proof\"}},{\"sender\":\"producers\",\"service\":\"producers\",\"method\":\"setConsensus\",\"data\":{\"consensus\":{\"BftConsensus\":{\"producers\":[{\"name\":\"prod\",\"auth\":$claim}]}}}}]" | psibase push $api --sign "$dir/block.key" - > "$work/bft.log" 2>&1
    settled bft
fi
psibase install $api --sign "$dir/block.key" --package-source "$packages" -y Forum > "$work/install-forum.log" 2>&1 || { tail -3 "$work/install-forum.log"; exit 1; }
# The chain id is read from the node this script just booted: here that IS a source to trust.
chain=$(ask merkle /graphql -H 'Content-Type: application/graphql' -d 'query { identity { chain } }' | python3 -c "import json,sys;print(json.load(sys.stdin)['data']['identity']['chain'])")
echo "network http://$HOST:$NODE_PORT  chain $chain"
if [ "$window" = --window ]; then
    echo "light mode, in a window (closing it ends it; then: $0 stop $work)"
    exec "$BROWSER" --mode light --chain "$chain" --peer "http://$HOST:$NODE_PORT" --host "$HOST" --data "$work/light" --port "$LIGHT_PORT"
fi
nohup "$BROWSER" --mode light --headless --chain "$chain" --peer "http://$HOST:$NODE_PORT" --host "$HOST" --data "$work/light" --port "$LIGHT_PORT" > "$work/light.log" 2>&1 < /dev/null &
echo $! > "$work/light.pid"
echo "light mode http://$HOST:$LIGHT_PORT (log: $work/light.log); stop with: $0 stop $work"
