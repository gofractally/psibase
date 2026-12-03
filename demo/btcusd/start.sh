#!/bin/bash
# Starts the demo: the node on the chain in ~/exchange-demo/chain (port 8767), then the market maker and the taker.
# Safe to run again: whatever is running already is left alone. After a reboot this is the one command.
#   start.sh          node + maker + taker
#   start.sh node     the node only
. "$(dirname "$0")/env.sh"
if running $CHAIN/psinode.pid; then echo "node: already running (pid $(cat $CHAIN/psinode.pid))"
else
    [ -d $CHAIN/db ] || [ -d $CHAIN ] || { echo "no chain in $CHAIN: see HANDOFF.md (scripts/boot.sh makes one)" >&2; exit 1; }
    busy=$(lsof -ti tcp:$PORT -sTCP:LISTEN 2>/dev/null)
    [ -z "$busy" ] || { echo "port $PORT is in use by pid $busy, which is not this demo's node: not started" >&2; exit 1; }
    [ -S $SOCK ] && rm -f $SOCK
    python3 $D/scripts/detach.py $CHAIN/psinode.pid $D/logs/psinode.log $RT ./psinode $CHAIN --producer prod --host $HOST \
        --listen https://127.0.0.1:$PORT --listen $SOCK \
        --tls-cert $HOME/.psibase-dev-ca/psibase.localhost.pem --tls-key $HOME/.psibase-dev-ca/psibase.localhost.key
    for _ in $(seq 1 120); do [ -S $SOCK ] && break; sleep 0.5; done
    sleep 2
    running $CHAIN/psinode.pid && echo "node: started (pid $(cat $CHAIN/psinode.pid)), https://$HOST:$PORT, log $D/logs/psinode.log" \
        || { echo "node: did NOT start; see $D/logs/psinode.log" >&2; exit 1; }
fi
[ "${1:-}" = node ] && exit 0
$D/maker-start.sh
