#!/bin/bash
# THE TWO-NETWORK DEMO (gofractally/psibase#2449): boots two networks from
# this tree's build and leaves them running:
#
#     open     https://open.localhost:8841
#     closed   https://closed.localhost:8843
#
# each with the home page and its dock, the wallet, the bridge, the
# symbol app, the exchange and the Terminal app (all of them are in the
# default packages; Merkle, Relay and Bridge are named beside them),
# named "open-net" and "closed-net" (a network's name is an account's
# name: eight characters or more; the bridge calls their tokens by the
# first word, "open" and "closed") so that each proves the other's name,
# each registered on the other and endorsed by the other's producers
# (the bridge uses no other channel), and with sign-up open so that a
# person makes an account in the browser and is given the network's
# token to send. DEMO-OPEN-CLOSED.md is the guide for a person.
#
# THE SCRIPT MAKES NO TOKEN OF ITS OWN: each network has its PSI, which
# has its symbol from the start, and that is the name a transfer of it
# carries (bridge.open.PSI on closed, bridge.closed.PSI on open).
#
#     open-closed.sh <build-dir> [work-dir]
#     open-closed.sh <build-dir> --resume <work-dir>
#
#   work-dir   where the two networks' files go. Default: the first of
#              <build-dir>/demo/open-closed, open-closed-2, open-closed-3,
#              … that does not exist. NEVER A DIRECTORY THAT EXISTS.
#   --resume   boot nothing: start the two nodes on the files of a pair
#              this script booted before (its work-dir), as they are.
#   PORT_OPEN, PORT_CLOSED   the two ports (default 8841, 8843)
#   PSIBASE_CA   the developer certificate authority that signs
#                *.localhost names and that the browser trusts
#                (default ~/.psibase-dev-ca)
#   CARRIER=1    also run the carrier program between the two, both ways,
#                in the background. NOT NEEDED for a transfer whose
#                sender finishes it (the page does, and `clpsi send`
#                does): it only delivers what nobody finished.
#   PACKAGES     the packages to boot with (default: DevDefault Merkle
#                Relay Bridge)
#
# A PAIR ALREADY RUNNING on the two ports, if this script booted it, is
# STOPPED BY ITS PROCESS IDS and ITS DIRECTORY IS LEFT AS IT IS: the
# accounts and transfers people made on it stay on disk. The new pair
# goes into a new directory, and the command that brings the old pair
# back is printed. A port held by anything else stops the script.
#
# BOTH NODES KEEP RUNNING. Their addresses and PIDs are printed at the
# end and are in <work-dir>/RUNNING. Stop one with `kill <pid>`.
#
# USE CHROME. Firefox works with caveats (the guide lists them). Safari
# does not treat names under .localhost as this needs.
set -euo pipefail
BUILD=${1:?usage: open-closed.sh <build-dir> [work-dir] | <build-dir> --resume <work-dir>}
BUILD=$(cd "$BUILD" && pwd -P)
RESUME=""
if [ "${2:-}" = "--resume" ]; then
    RESUME=${3:?--resume needs the directory of the pair to start again}
    RESUME=$(cd "$RESUME" && pwd -P)
fi
HERE=$(cd "$(dirname "$0")" && pwd)
export PSIBASE_CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca}
CA=$PSIBASE_CA/ca.pem
PORT_OPEN=${PORT_OPEN:-8841}; PORT_CLOSED=${PORT_CLOSED:-8843}
OPEN=open.localhost; CLOSED=closed.localhost
PSIBASE=$BUILD/rust/release/psibase
NODE=${PSINODE_BIN:-$BUILD/rust/rust-node-target/release/psinode-rs}
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
[ -f "$CA" ] || { echo "no developer certificate authority at $PSIBASE_CA" >&2; exit 1; }

# WHERE THE NEW PAIR GOES: never a directory that exists.
if [ -n "$RESUME" ]; then
    WORK=$RESUME
elif [ -n "${2:-}" ]; then
    WORK=$2
    [ ! -e "$WORK" ] || { echo "$WORK exists: a pair is never booted into a directory that exists. Name a new one, or leave it out." >&2; exit 3; }
else
    WORK=$BUILD/demo/open-closed
    n=1
    while [ -e "$WORK" ]; do n=$((n + 1)); WORK=$BUILD/demo/open-closed-$n; done
fi

# A PAIR OF THIS SCRIPT'S ALREADY RUNNING ON THE PORTS is stopped by its
# process ids; its directory is not touched. Anything else on a port
# stops the script: it is not ours to stop.
listener() { (lsof -nP -iTCP:"$1" -sTCP:LISTEN -t 2>/dev/null || true) | head -1; }
OLD=""
OLD_PIDS=""
for port in "$PORT_OPEN" "$PORT_CLOSED"; do
    pid=$(listener "$port")
    [ -n "$pid" ] || continue
    command=$(ps -p "$pid" -o command= 2>/dev/null || true)
    # (A node of ours is started as: <node> <work-dir>/<a|b> --producer …)
    dir=$(printf '%s\n' "$command" | awk '{ print $2 }')
    pair=$(dirname "$dir")
    if [ -z "$dir" ] || [ ! -f "$pair/RUNNING" ] || [ "$(cat "$dir/psinode.pid" 2>/dev/null)" != "$pid" ]; then
        echo "port $port is held by pid $pid, which is not a node of a pair this script booted: $command" >&2
        echo "Nothing was stopped by this check for it. Stop it yourself, or choose other ports (PORT_OPEN, PORT_CLOSED)." >&2
        exit 3
    fi
    [ "$pair" != "$WORK" ] || { echo "the pair in $WORK is running already (pid $pid on port $port)" >&2; exit 3; }
    [ -z "$OLD" ] || [ "$OLD" = "$pair" ] || { echo "the two ports are held by nodes of two different pairs ($OLD and $pair): stop them yourself" >&2; exit 3; }
    OLD=$pair
    OLD_PIDS="$OLD_PIDS $pid"
done
if [ -n "$OLD" ]; then
    # (Its carrier programs too, where it ran them: RUNNING names their pids.)
    OLD_CARRIERS=$(sed -n 's/^carrier program (both ways): pids //p' "$OLD/RUNNING")
    for pid in $OLD_CARRIERS; do
        case "$(ps -p "$pid" -o command= 2>/dev/null || true)" in *"/carry "*) OLD_PIDS="$OLD_PIDS $pid" ;; esac
    done
    echo "== the pair in $OLD is running: stopping it by its process ids ($OLD_PIDS ); its files stay as they are"
    kill $OLD_PIDS
    for _ in $(seq 1 60); do
        alive=""
        for pid in $OLD_PIDS; do kill -0 "$pid" 2>/dev/null && alive=1; done
        [ -n "$alive" ] || break
        sleep 0.5
    done
    [ -z "$alive" ] || { echo "the old pair did not stop (pids$OLD_PIDS ): nothing was booted" >&2; exit 1; }
fi

start() { # dir host port: a node on files that are there
    local dir=$1 host=$2 port=$3
    [ -f "$dir/block.key" ] || { echo "$dir is not a network's directory (no block.key)" >&2; exit 1; }
    rm -f "$dir/socket"
    # (A node that listens on a network address starts only with a way to enrol its admin: a one-time password,
    # which nobody need use here. Printed with the addresses.)
    : "${PSIBASE_ADMIN_ENROLL_PASSWORD:=$(python3 -c "import secrets;print('-'.join(secrets.token_hex(3) for _ in range(4)))")}"
    export PSIBASE_ADMIN_ENROLL_PASSWORD
    PSINODE_RS_PREFIX=${PSINODE_RS_PREFIX:-$BUILD} nohup "$NODE" "$dir" --producer prod --key "$(cat "$dir/block.key")" --host "$host" \
        --listen "https://127.0.0.1:$port" --listen "$dir/socket" \
        --tls-cert "$PSIBASE_CA/$host.pem" --tls-key "$PSIBASE_CA/$host.key" >> "$dir/node.log" 2>&1 &
    echo $! > "$dir/psinode.pid"
    for _ in $(seq 1 120); do [ -S "$dir/socket" ] && break; sleep 0.5; done
    kill -0 "$(cat "$dir/psinode.pid")" 2>/dev/null && [ -S "$dir/socket" ] || { echo "the node in $dir did not start; see $dir/node.log" >&2; exit 1; }
}
running() {
    {
        echo "open     https://$OPEN:$PORT_OPEN      pid $(cat "$WORK/a/psinode.pid")   directory $WORK/a"
        echo "closed   https://$CLOSED:$PORT_CLOSED    pid $(cat "$WORK/b/psinode.pid")   directory $WORK/b"
        [ -z "${CARRIER_PIDS:-}" ] || echo "carrier program (both ways): pids $CARRIER_PIDS"
        echo "home     https://home.$OPEN:$PORT_OPEN/   https://home.$CLOSED:$PORT_CLOSED/"
        echo "bridge   https://bridge.$OPEN:$PORT_OPEN/   https://bridge.$CLOSED:$PORT_CLOSED/"
        echo "wallet   https://tokens.$OPEN:$PORT_OPEN/   https://tokens.$CLOSED:$PORT_CLOSED/"
    } | tee "$WORK/RUNNING"
}
back() { # how the pair that was stopped is brought back
    [ -n "$OLD" ] || return 0
    echo
    echo "THE PAIR THAT RAN BEFORE is stopped; its files are untouched in $OLD."
    echo "To bring it back (it stops this one and starts that one, on the node program of this build):"
    echo "    $HERE/open-closed.sh $BUILD --resume $OLD"
}

if [ -n "$RESUME" ]; then
    [ -f "$WORK/RUNNING" ] || { echo "$WORK is not the directory of a pair this script booted (no RUNNING file)" >&2; exit 1; }
    echo "== starting the two networks again on the files in $WORK (nothing is booted)"
    start "$WORK/a" "$OPEN" "$PORT_OPEN"
    start "$WORK/b" "$CLOSED" "$PORT_CLOSED"
    running
    echo "one-time admin password (both nodes): $PSIBASE_ADMIN_ENROLL_PASSWORD"
    back
    exit 0
fi

mkdir -p "$(dirname "$WORK")"
echo "== booting the two networks into $WORK (a few minutes)"
HOST_A=$OPEN PORT_A=$PORT_OPEN NAME_A=open-net DESC_A="An open network: anyone can make an account." \
    HOST_B=$CLOSED PORT_B=$PORT_CLOSED NAME_B=closed-net DESC_B="A members' network: accounts are by invitation." CARRY=$CARRY \
    "$HERE/two-chains.sh" "$BUILD" "$WORK" > "$WORK.boot.log" 2>&1 || { tail -5 "$WORK.boot.log" >&2; echo "the boot failed; see $WORK.boot.log" >&2; back >&2; exit 1; }
mv "$WORK.boot.log" "$WORK/boot.log"
grep '^chain ' "$WORK/boot.log" | sort -u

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

running
echo "Both keep running. The guide: $(dirname "$HERE")/DEMO-OPEN-CLOSED.md"
back
