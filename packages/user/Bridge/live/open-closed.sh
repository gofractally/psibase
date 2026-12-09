#!/bin/bash
# THE TWO-NETWORK DEMO (gofractally/psibase#2449): boots two networks from
# this tree's build and leaves them running:
#
#     open     https://open.localhost:8841
#     closed   https://closed.localhost:8843
#
# each with the wallet, the bridge, the symbol app and the exchange (the
# default packages, with Merkle, Relay and Bridge), named "open-network"
# and "closed-network" (a network's name is an account's name: eight
# characters or more; the bridge calls their tokens by the first word,
# "open" and "closed") so that each proves the other's name, each registered on the
# other and endorsed by the other's producers (the bridge on head uses
# no other channel), and with sign-up open so that a person makes an
# account in the browser and is given the network's token to send.
# DEMO-OPEN-CLOSED.md is the guide for a person.
#
#     open-closed.sh <build-dir> [work-dir]
#
#   work-dir   where the two networks' files go (default
#              <build-dir>/demo/open-closed). It must be new or empty.
#   PORT_OPEN, PORT_CLOSED   the two ports (default 8841, 8843)
#   PSIBASE_CA   the developer certificate authority that signs
#                *.localhost names and that the browser trusts
#                (default ~/.psibase-dev-ca)
#   CARRIER=1    also run the carrier program between the two, both ways,
#                in the background. NOT NEEDED for a transfer whose
#                sender finishes it (the page does, and live/send.sh
#                does): it only delivers what nobody finished.
#   PACKAGES     the packages to boot with (default: DevDefault Merkle
#                Relay Bridge)
#
# BOTH NODES KEEP RUNNING. Their addresses and PIDs are printed at the
# end and are in <work-dir>/RUNNING. Stop one with `kill <pid>`.
#
# SAFARI does not treat names under .localhost as this needs: use Chrome
# or Firefox.
set -euo pipefail
BUILD=${1:?usage: open-closed.sh <build-dir> [work-dir]}
BUILD=$(cd "$BUILD" && pwd -P)
WORK=${2:-$BUILD/demo/open-closed}
HERE=$(cd "$(dirname "$0")" && pwd)
export PSIBASE_CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca}
CA=$PSIBASE_CA/ca.pem
PORT_OPEN=${PORT_OPEN:-8841}; PORT_CLOSED=${PORT_CLOSED:-8843}
OPEN=open.localhost; CLOSED=closed.localhost
PSIBASE=$BUILD/rust/release/psibase
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
[ -f "$CA" ] || { echo "no developer certificate authority at $PSIBASE_CA" >&2; exit 1; }

mkdir -p "$(dirname "$WORK")"
echo "== booting the two networks (a few minutes)"
HOST_A=$OPEN PORT_A=$PORT_OPEN NAME_A=open-network HOST_B=$CLOSED PORT_B=$PORT_CLOSED NAME_B=closed-network CARRY=$CARRY \
    "$HERE/two-chains.sh" "$BUILD" "$WORK" > "$WORK.boot.log" 2>&1 || { tail -5 "$WORK.boot.log" >&2; echo "the boot failed; see $WORK.boot.log" >&2; exit 1; }
mv "$WORK.boot.log" "$WORK/boot.log"
grep '^chain ' "$WORK/boot.log"

echo "== each network's producers endorse the other's channel"
A=https://$OPEN:$PORT_OPEN B=https://$CLOSED:$PORT_CLOSED DIR_A=$WORK/a DIR_B=$WORK/b BUILD=$BUILD CARRY=$CARRY CA=$CA \
    ENDORSE=1 ONLY_ENDORSE=1 WAIT=${WAIT:-200} "$HERE/demo.sh" > "$WORK/endorse.log" 2>&1 || { tail -5 "$WORK/endorse.log" >&2; echo "the endorsement failed; see $WORK/endorse.log" >&2; exit 1; }

echo "== sign-up is opened on both"
signup() { # dir host port
    local dir=$1 host=$2 port=$3
    curl -sS --unix-socket "$dir/socket" -X PUT "http://x-signup.$host/config" -H "Content-Type: application/json" \
        -d '{"open":true,"sponsor":"signupsvc","dev_provider":true,"providers":[]}' -o /dev/null
    curl -sS --unix-socket "$dir/socket" "http://x-signup.$host/sponsor" | python3 -c "import json,sys;open('$dir/sponsor.pem','w').write(json.load(sys.stdin)['key'])"
    (cd "$BUILD" && "$PSIBASE" create -a "http://$host/" --proxy "unix:$dir/socket" --sign "$dir/block.key" -k "$dir/sponsor.pem" signupsvc) > "$dir/sponsor.log" 2>&1 || echo "the sponsor account on $host failed; see $dir/sponsor.log" >&2
    echo '[{"sender":"prod","service":"genesis","method":"set_sponsor","data":{"account":"signupsvc","enabled":true}}]' |
        (cd "$BUILD" && "$PSIBASE" push -a "http://$host/" --proxy "unix:$dir/socket" --sign "$dir/block.key" -) >> "$dir/sponsor.log" 2>&1 || echo "naming the sponsor on $host failed; see $dir/sponsor.log" >&2
    curl -sS --cacert "$CA" "https://x-signup.$host:$port/status" | python3 -c "import json,sys; s=json.load(sys.stdin); print('  $host: sign-up', 'open' if s.get('open') else 'NOT open')"
}
signup "$WORK/a" "$OPEN" "$PORT_OPEN"
signup "$WORK/b" "$CLOSED" "$PORT_CLOSED"

echo "== what each network has confirmed of the other"
names() { # host port
    curl -sS --cacert "$CA" "https://relay.$1:$2/graphql" -H 'Content-Type: application/graphql' -d 'query { chains { name endorsed } }' |
        python3 -c "import json,sys; rows=json.load(sys.stdin)['data']['chains']; print('  $1 knows:', ', '.join((r['name'] or 'a network whose name is not confirmed yet') + (' (endorsed)' if r['endorsed'] else ' (NOT endorsed)') for r in rows) or 'nothing')"
}
names "$OPEN" "$PORT_OPEN"
names "$CLOSED" "$PORT_CLOSED"

CARRIER_PIDS=""
if [ "${CARRIER:-}" = 1 ]; then
    echo "== the carrier program, both ways, in the background"
    export RELAY_CARRIER_CA=$CA
    nohup "$CARRY" "https://$OPEN:$PORT_OPEN/" "https://$CLOSED:$PORT_CLOSED/" --as carrier > "$WORK/carry-open-to-closed.log" 2>&1 &
    CARRIER_PIDS="$!"
    nohup "$CARRY" "https://$CLOSED:$PORT_CLOSED/" "https://$OPEN:$PORT_OPEN/" --as carrier > "$WORK/carry-closed-to-open.log" 2>&1 &
    CARRIER_PIDS="$CARRIER_PIDS $!"
fi

{
    echo "open     https://$OPEN:$PORT_OPEN      pid $(cat "$WORK/a/psinode.pid")   directory $WORK/a"
    echo "closed   https://$CLOSED:$PORT_CLOSED    pid $(cat "$WORK/b/psinode.pid")   directory $WORK/b"
    [ -z "$CARRIER_PIDS" ] || echo "carrier program (both ways): pids $CARRIER_PIDS"
    echo "bridge   https://bridge.$OPEN:$PORT_OPEN/   https://bridge.$CLOSED:$PORT_CLOSED/"
    echo "wallet   https://tokens.$OPEN:$PORT_OPEN/   https://tokens.$CLOSED:$PORT_CLOSED/"
} | tee "$WORK/RUNNING"
echo "Both keep running. The guide: $(dirname "$HERE")/DEMO-OPEN-CLOSED.md"
