#!/bin/bash
# TWO LOCAL CHAINS FOR THE BRIDGE (gofractally/psibase#2449): the pair
# that live/demo.sh runs between, and that DEMO.md describes.
#
#   two-chains.sh <build-dir> <work-dir>
#
# As packages/user/Relay/live/two-chains.sh boots its pair, with the
# bridge on each chain: chain A at https://brga.lvh.me:8831 and chain B
# at https://brgb.lvh.me:8833 (HOST_A, PORT_A, HOST_B, PORT_B name
# others), each one psinode-rs with one producer `prod` that SIGNS (a new
# secp256k1 block key, given to the node and named at boot), booted as
# DevDefault with Merkle, Relay and Bridge from the build's own packages,
# (PACKAGES names others), named NAME_A / NAME_B (default alpha-net and
# beta-net; empty: unnamed) with one line of what each says of itself
# (DESC_A / DESC_B), which the other chain then proves with the name,
# moved to BFT with its one producer (a chain is proven only under BFT),
# its range length set to RANGE blocks (default 8) so that a transfer's
# checkpoint comes within seconds.
#
# Then EACH CHAIN IS REGISTERED ON THE OTHER, by the carrier program's
# --register, as the account `carrier`: the proof that the other chain's
# producers descend from its chain id. That is a decision to trust that
# chain's producers, made here for a demonstration. Endorsing the channel,
# which the bridge needs, is the producers' act: live/demo.sh does it
# (ENDORSE=1).
#
# REFUSES a chain directory that exists and is not empty, and a port in
# use. Both nodes keep running. Their PIDs are printed and are in
# <work-dir>/a/psinode.pid and <work-dir>/b/psinode.pid. Stop one with
# kill <pid>.
#
# TLS: the developer CA of PSIBASE_CA (default ~/.psibase-dev-ca-lvh),
# which signs names under lvh.me.
set -euo pipefail
BUILD=${1:?usage: two-chains.sh <build-dir> <work-dir>}
WORK=${2:?usage: two-chains.sh <build-dir> <work-dir>}
RANGE=${RANGE:-8}
# The packages a chain is booted with (the bridge needs Merkle, Relay and Bridge beside the defaults).
PACKAGES=${PACKAGES:-DevDefault Merkle Relay Bridge}
CA=${PSIBASE_CA:-$HOME/.psibase-dev-ca-lvh}
BUILD=$(cd "$BUILD" && pwd -P)
REPO=$(cd "$(dirname "$0")/../../../.." && pwd -P)
NODE=${PSINODE_BIN:-$BUILD/rust/rust-node-target/release/psinode-rs}
PSIBASE=$BUILD/rust/release/psibase
[ -x "$NODE" ] && [ -x "$PSIBASE" ] || { echo "no node at $NODE or no psibase at $PSIBASE" >&2; exit 1; }
# Which of the two to boot: both, or the one named (CHAINS=a or CHAINS=b).
CHAINS=${CHAINS:-a b}
for name in $CHAINS; do
    if [ -e "$WORK/$name" ] && [ -n "$(ls -A "$WORK/$name" 2>/dev/null)" ]; then
        echo "chain directory $WORK/$name exists and is not empty: choose a new work directory" >&2; exit 3
    fi
done
mkdir -p "$WORK"
export PSINODE_RS_PREFIX=${PSINODE_RS_PREFIX:-$BUILD}
HOST_A=${HOST_A:-brga.lvh.me}; PORT_A=${PORT_A:-8831}
HOST_B=${HOST_B:-brgb.lvh.me}; PORT_B=${PORT_B:-8833}
FUEL=${FUEL:-$(cd "$(dirname "$0")/../../Relay/live" && pwd)/fuel.sh}
CARRY=${CARRY:-$BUILD/carrier-target/aarch64-apple-darwin/release/carry}
[ -x "$CARRY" ] || { echo "no carrier program at $CARRY (build packages/user/Relay/carrier, or set CARRY)" >&2; exit 1; }
[ -f "$FUEL" ] || { echo "no fuel script at $FUEL" >&2; exit 1; }

certificate() { # host
    local host=$1 cert=$CA/$1.pem key=$CA/$1.key cnf
    [ -f "$cert" ] && [ -f "$key" ] && return
    [ -f "$CA/ca.key" ] && [ -f "$CA/ca.pem" ] || { echo "no certificate for $host and no developer CA in $CA" >&2; exit 1; }
    cnf=$(mktemp)
    printf '[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = %s\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:%s, DNS:*.%s\nauthorityKeyIdentifier = keyid\n' "$host" "$host" "$host" > "$cnf"
    openssl ecparam -name prime256v1 -genkey -noout -out "$key" 2>/dev/null
    openssl req -new -key "$key" -config "$cnf" 2>/dev/null |
        openssl x509 -req -CA "$CA/ca.pem" -CAkey "$CA/ca.key" -CAcreateserial -days 825 -extfile "$cnf" -extensions v3_leaf -out "$cert" 2>/dev/null
    rm -f "$cnf"
    [ -s "$cert" ] || { echo "could not make a certificate for $host" >&2; exit 1; }
}

boot() { # name host port
    local name=$1 host=$2 port=$3 dir=$WORK/$1
    local listening
    listening=$( (lsof -nP -iTCP:"$port" -sTCP:LISTEN 2>/dev/null || true) | awk 'NR > 1 { print $1 " (pid " $2 ")"; exit }')
    [ -z "$listening" ] || { echo "port $port is in use by $listening" >&2; exit 3; }
    certificate "$host"
    mkdir -p "$dir"
    # A test node (--insecure-test-mode: its vault is unlocked with no passkey
    # and its socket is its admin; rust/node/psinode/VAULT.md, section 9).
    # The producer's block key: made here, given to the node, and named at boot.
    # WHAT IS THE PRODUCERS' NEEDS NO SIGNATURE HERE, and the chain is a chain
    # for demonstrations: it is booted without an account key (`psibase boot`
    # without -k), so the producer's account `prod` is on auth-any, and the
    # producers' authority (`root`, the services' own accounts) is proven by the
    # producers' accounts (gofractally/psibase#2536). The block key signs blocks
    # and nothing else. A chain that is to be closed is booted with -k, and what
    # is the producers' is then signed with that key.
    "$PSIBASE" key generate 2>/dev/null | head -1 > "$dir/block.key"
    chmod 600 "$dir/block.key"
    : "${PSIBASE_ADMIN_ENROLL_PASSWORD:=$(python3 -c "import secrets;print('-'.join(secrets.token_hex(3) for _ in range(4)))")}"
    export PSIBASE_ADMIN_ENROLL_PASSWORD
    nohup "$NODE" "$dir" --producer prod --key "$(cat "$dir/block.key")" --host "$host" \
        --listen "https://127.0.0.1:$port" --listen "$dir/socket" \
        --tls-cert "$CA/$host.pem" --tls-key "$CA/$host.key" --insecure-test-mode ${PSINODE_ARGS:-} > "$dir/node.log" 2>&1 &
    local pid=$!
    echo $pid > "$dir/psinode.pid"
    for _ in $(seq 1 120); do [ -S "$dir/socket" ] && break; sleep 0.5; done
    kill -0 $pid 2>/dev/null && [ -S "$dir/socket" ] || { echo "the node of chain $name did not start; see $dir/node.log" >&2; exit 1; }

    P() { (cd "$BUILD" && "$PSIBASE" "$@" --proxy "unix:$dir/socket"); }
    local api="-a http://$host/" src="--package-source share/psibase/packages"
    P boot $api -p prod --block-key "$dir/block.key" $src $PACKAGES > "$dir/boot.log" 2>&1 ||
        { echo "boot of chain $name failed; see $dir/boot.log" >&2; kill $pid; exit 1; }
    sleep 5
    # The key as the node answers it: the word of its type (the name of the
    # type's checker account) and its bytes. No claim yet.
    curl -sS --unix-socket "$dir/socket" "http://x-admin.$host/native/admin/keys" > "$dir/keys.json"
    # THE PRODUCER'S CLAIM names the code that checks the key by the hash of
    # that code, all 32 bytes: the hash the node's list gives for the type's
    # checker account now (GET /common/checkers, 40 bytes an entry), read by
    # the reader of the node's tests in Python. No list, or no entry for the
    # account: no claim, and the script ends.
    curl -sS --unix-socket "$dir/socket" "http://$host/common/checkers" > "$dir/checkers.bin"
    local claim
    claim=$(PYTHONPATH="$REPO/programs/psinode/tests:$REPO/external/psio/python/src" python3 -c "
import json, psibase
key = json.load(open('$dir/keys.json'))[0]
held = psibase.unpack_checkers(open('$dir/checkers.bin', 'rb').read())
code_hash = held.get(psibase.AccountNumber.parse(key['service']))
if code_hash is None:
    raise SystemExit('the node lists no code for ' + key['service'])
print(json.dumps({'verifier': code_hash.hex(), 'rawData': key['rawData']}))") ||
        { echo "chain $name: no claim could be formed for the producer's key; see $dir/checkers.bin" >&2; kill $pid; exit 1; }
    # ONE CHANGE OF CONSENSUS AT A TIME: wait until none is pending before
    # asking for the next (asked of the chain, not slept).
    settled() { # what: waits until merkle+1 says no change is pending (and, with "bft", that the consensus is BFT)
        local want=${1:-} reply
        for _ in $(seq 1 120); do
            reply=$(curl -sS --unix-socket "$dir/socket" "http://merkle.$host/graphql" -H 'Content-Type: application/graphql' -d 'query { identity { changePending bft } }' 2>/dev/null || true)
            if echo "$reply" | grep -q '"changePending":false'; then
                [ "$want" != bft ] && return 0
                echo "$reply" | grep -q '"bft":true' && return 0
            fi
            sleep 1
        done
        echo "chain $name: a change of consensus did not end; see $dir/node.log" >&2; return 1
    }
    settled
    # A PRODUCER'S KEY IS PROVEN BEFORE IT IS SET (gofractally/psibase#2484):
    # the Producers service takes a producer with a key into a set only if
    # that account registered that key as a candidate, with the proof that
    # it holds it. The node that holds the key makes the proof for the
    # account (POST /native/admin/keys/prove), and the account sends it
    # (producers.regCandidate). Called for each producer with a key that a
    # change of producers names.
    candidate() { # account claim
        local who=$1 what=$2 proof
        proof=$(curl -sS --unix-socket "$dir/socket" "http://x-admin.$host/native/admin/keys/prove" \
            -H 'Content-Type: application/json' -d "{\"account\":\"$who\",\"claim\":$what}" 2> "$dir/prove-$who.log" |
            tee -a "$dir/prove-$who.log" | python3 -c "import json,sys;print(json.load(sys.stdin)['proof'])" 2>/dev/null) ||
            { echo "the node of chain $name did not prove the key of $who; see $dir/prove-$who.log" >&2; return 1; }
        echo "[{\"sender\":\"$who\",\"service\":\"producers\",\"method\":\"regCandidate\",\"data\":{\"endpoint\":\"\",\"claim\":$what,\"proof\":\"$proof\"}}]" |
            P push $api - > "$dir/candidate-$who.log" 2>&1 ||
            { echo "registering the key of $who on chain $name failed; see $dir/candidate-$who.log" >&2; return 1; }
    }
    # The range length, then BFT with the one producer. Each is an act of an
    # account of the chain's own, which answers to the producer's key.
    # (Billing is on: a transaction is paid for by the sender of its first
    # action. The chain's own accounts hold no fuel, so each of these
    # begins with an action of the producer's account that changes nothing.)
    local first='{"sender":"prod","service":"relay","method":"chainId","data":{}}'
    echo "[$first,{\"sender\":\"merkle\",\"service\":\"merkle\",\"method\":\"setRange\",\"data\":{\"length\":$RANGE}}]" |
        P push $api - > "$dir/range.log" 2>&1 || { echo "setting the range length on chain $name failed; see $dir/range.log" >&2; }
    candidate prod "$claim" || true
    # BFT is the producers' own decision (producers.propose): the one
    # producer proposes the set of itself under BFT, and its proposal is
    # all the yes it needs. It keeps the key in force.
    echo "[{\"sender\":\"prod\",\"service\":\"producers\",\"method\":\"propose\",\"data\":{\"change\":{\"Set\":{\"bft\":true,\"producers\":[\"prod\"]}}}}]" |
        P push $api - > "$dir/bft.log" 2>&1 || { echo "moving chain $name to BFT failed; see $dir/bft.log" >&2; }
    settled bft
    # An account that carries and sends: it accepts any sender, and signs nothing.
    P create $api -i carrier > "$dir/carrier.log" 2>&1 || { echo "creating the account carrier on chain $name failed; see $dir/carrier.log" >&2; }
    # Billing is on. The network's token (made by the boot), and fuel for
    # the carrier from the treasury the boot gave the producer. Another
    # account is given fuel the same way: live/fuel.sh.
    echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | P push $api --trace json - 2>/dev/null | python3 -c '
import json, sys
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == "get_token" and x.get("retval") is not None:
            print(x["retval"]); sys.exit(0)
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(sys.stdin))' > "$dir/psi-token" || true
    "$FUEL" "$BUILD" "$dir" "$host" carrier || echo "fuel for carrier on chain $name failed" >&2
    # WHAT THE NETWORK CALLS ITSELF (NAME_A, NAME_B), set before the other
    # chain registers this one, so that the registration proves the name too.
    local called; called=$([ "$name" = a ] && echo "${NAME_A-alpha-net}" || echo "${NAME_B-beta-net}")
    # AND WHAT IT SAYS OF ITSELF (DESC_A, DESC_B: one line, at most 80 characters): the `description` of the network's
    # profile, the one document branding keeps (Branding/PROFILE.md; branding.setProfileJson), with its name. Set first,
    # in the same transaction, so that the name event the other chain proves names that document. It names no picture
    # (the pages make the neutral mark from the name) unless ICON_A / ICON_B names an image file (PNG, JPEG or WebP,
    # at most 32 KiB): that image is stored as the network's logo (branding.setLogo) in the same transaction, and
    # the profile names it (`icon`: its content id), so the other network can show it once it keeps the profile.
    local says; says=$([ "$name" = a ] && echo "${DESC_A-A test network. Anyone can make an account here.}" || echo "${DESC_B-A second test network, to send tokens to and from.}")
    local icon; icon=$([ "$name" = a ] && echo "${ICON_A-}" || echo "${ICON_B-}")
    [ -z "$icon" ] || [ -f "$icon" ] || { echo "no image at $icon (ICON_A / ICON_B) for chain $name" >&2; exit 1; }
    if [ -n "$called" ]; then
        # (The id of a file of one chunk is `01 55 12 20` + SHA-256 of its bytes, written in base32 after a "b".)
        python3 -c 'import base64,hashlib,json,sys; first=json.loads(sys.argv[1]); b=lambda m,d:{"sender":"branding","service":"branding","method":m,"data":d}; image=open(sys.argv[4],"rb").read() if sys.argv[4] else b""; says={"name":sys.argv[2],"description":sys.argv[3]}; image and says.update(icon="b"+base64.b32encode(bytes([1,0x55,0x12,0x20])+hashlib.sha256(image).digest()).decode().lower().rstrip("=")); print(json.dumps([first]+([b("setLogo",{"content":image.hex()})] if image else [])+([b("setProfileJson",{"text":json.dumps(says)})] if sys.argv[3] or image else [])+[b("setNetworkName",{"name":sys.argv[2]})]))' "$first" "$called" "$says" "$icon" |
            P push $api - > "$dir/name.log" 2>&1 || echo "naming chain ${name} as ${called} failed; see $dir/name.log" >&2
    fi
    echo "chain $name: https://$host:$port  directory $dir  pid $pid"
}

for name in $CHAINS; do
    case $name in
        a) boot a "$HOST_A" "$PORT_A" ;;
        b) boot b "$HOST_B" "$PORT_B" ;;
        *) echo "there is no chain $name: a or b" >&2; exit 2 ;;
    esac
done
echo "one-time admin password (both nodes): $PSIBASE_ADMIN_ENROLL_PASSWORD"

# ---- each chain registered on the other ----
# (REGISTER=0: not registered: two networks that do not know each other,
# for connecting them from the bridge's page, "Add a network".)
if [ "$CHAINS" = "a b" ] && [ "${REGISTER:-1}" != 0 ]; then
    export RELAY_CARRIER_CA=$CA/ca.pem
    A=https://$HOST_A:$PORT_A/; B=https://$HOST_B:$PORT_B/
    holds() { # root: how many channels that chain's relay holds
        local host=${1#https://}; host=${host%/}
        curl -sS --cacert "$CA/ca.pem" "https://relay.$host/graphql" -H 'Content-Type: application/graphql' -d 'query { chains { channel } }' | python3 -c "import json,sys;print(len(json.load(sys.stdin)['data']['chains']))" 2>/dev/null || echo 0
    }
    # A NAMED CHAIN IS REGISTERED ONLY ONCE ITS NAME CAN BE PROVEN (its
    # name's checkpoint is irreversible): the registration then proves the
    # name in the same transaction, and the channel is not left unnamed.
    name_provable() { # host:port
        local at=$1
        for _ in $(seq 1 90); do
            if curl -sS --cacert "$CA/ca.pem" "https://merkle.$at/graphql" -H 'Content-Type: application/graphql' \
                -d 'query { identity { irreversible range } events(emitter: "branding", key: "6e616d65") { block } }' | python3 -c "
import json,sys
d=json.load(sys.stdin)['data']
blocks=[e['block'] for e in d['events']]
r=d['identity']['range']
sys.exit(0 if blocks and d['identity']['irreversible'] >= (max(blocks)//r + 1)*r + 1 else 1)" 2>/dev/null; then return 0; fi
            sleep 2
        done
        echo "the name of $at did not become provable: it is registered unnamed" >&2
    }
    [ -z "${NAME_A-alpha-net}" ] || name_provable "$HOST_A:$PORT_A"
    [ -z "${NAME_B-beta-net}" ] || name_provable "$HOST_B:$PORT_B"
    # (A chain is proven from a checkpoint: the carrier is asked until the
    # other chain holds the channel.)
    for _ in $(seq 1 40); do
        [ "$(holds "$B")" -gt 0 ] || "$CARRY" "$A" "$B" --as carrier --register --once > "$WORK/register-a-on-b.log" 2>&1 || true
        [ "$(holds "$A")" -gt 0 ] || "$CARRY" "$B" "$A" --as carrier --register --once > "$WORK/register-b-on-a.log" 2>&1 || true
        [ "$(holds "$A")" -gt 0 ] && [ "$(holds "$B")" -gt 0 ] && break
        sleep 3
    done
    [ "$(holds "$A")" -gt 0 ] && [ "$(holds "$B")" -gt 0 ] || { echo "the chains could not be registered on each other; see $WORK/register-*.log" >&2; exit 1; }
    echo "each chain is registered on the other"
fi
