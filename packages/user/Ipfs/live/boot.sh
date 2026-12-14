#!/bin/bash
# One Rust node (psinode-rs) as the only producer of a throwaway chain with
# the `ipfs` package on it, for live.py (gofractally/psibase#2431).
#
#   boot.sh <build-dir> <psinode-rs> <port> <chain-dir>
#
# Environment: PSIBASE_HOST (a name under .lvh.me of this chain's own),
# PSIBASE_CA (the developer CA that signs it).
#
# It boots TestDefault, the set the service's own tests run on (accounts,
# http, sites, events, tokens, the billing service not switched on), and
# installs Ipfs. tools/page-load/boot-chain.sh is not used: it boots
# DevDefault, which needs every app of the tree built.
#
# Refuses a chain directory that exists and a port that is bound. Prints the
# node's PID; the node keeps running. Stop it with: kill $(cat <chain-dir>/psinode.pid)
set -euo pipefail
BUILD=${1:?build dir}; NODE=${2:?psinode-rs}; PORT=${3:?port}; DIR=${4:?chain dir}
HOST=${PSIBASE_HOST:?PSIBASE_HOST}; CA=${PSIBASE_CA:?PSIBASE_CA}
[ ! -e "$DIR" ] || { echo "chain directory $DIR exists" >&2; exit 3; }
LISTENING=$( (lsof -nP -iTCP:"$PORT" -sTCP:LISTEN 2>/dev/null || true) | awk 'NR > 1 { print $1; exit }')
[ -z "$LISTENING" ] || { echo "port $PORT is in use" >&2; exit 3; }
CERT=$CA/$HOST.pem; KEY=$CA/$HOST.key
if [ ! -f "$CERT" ] || [ ! -f "$KEY" ]; then
    CNF=$(mktemp)
    printf '[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = %s\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:%s, DNS:*.%s\nauthorityKeyIdentifier = keyid\n' "$HOST" "$HOST" "$HOST" > "$CNF"
    openssl ecparam -name prime256v1 -genkey -noout -out "$KEY" 2>/dev/null
    openssl req -new -key "$KEY" -config "$CNF" 2>/dev/null |
        openssl x509 -req -CA "$CA/ca.pem" -CAkey "$CA/ca.key" -CAcreateserial -days 825 -extfile "$CNF" -extensions v3_leaf -out "$CERT" 2>/dev/null
    rm -f "$CNF"
fi
mkdir -p "$DIR"
export PSINODE_RS_PREFIX=$BUILD
export PSIBASE_ADMIN_ENROLL_PASSWORD=${PSIBASE_ADMIN_ENROLL_PASSWORD:-$(python3 -c "import secrets;print(secrets.token_hex(12))")}
# A test node (--insecure-test-mode: its vault is unlocked with no passkey and
# its socket is its admin; rust/node/psinode/VAULT.md, section 9). The node
# takes the option only on this machine and under .localhost or lvh.me.
nohup "$NODE" "$DIR" --producer prod --host "$HOST" --listen "https://127.0.0.1:$PORT" --listen "$DIR/socket" \
    --tls-cert "$CERT" --tls-key "$KEY" --insecure-test-mode ${PSINODE_ARGS:-} > "$DIR/node.log" 2>&1 &
PID=$!
echo $PID > "$DIR/psinode.pid"
for _ in $(seq 1 60); do [ -S "$DIR/socket" ] && break; sleep 0.5; done
kill -0 $PID 2>/dev/null && [ -S "$DIR/socket" ] || { echo "the node did not start; see $DIR/node.log" >&2; exit 1; }
P() { "$BUILD/rust/release/psibase" "$@" --proxy "unix:$DIR/socket"; }
P boot -a "http://$HOST/" -p prod --package-source "$BUILD/share/psibase/packages" TestDefault > "$DIR/boot.log" 2>&1 || { echo "boot failed; see $DIR/boot.log" >&2; exit 1; }
sleep 3
# (By its file: the build's index does not list Ipfs, which is in no package set yet.)
P install -a "http://$HOST/" --package-source "$BUILD/share/psibase/packages" -y "$BUILD/share/psibase/packages/Ipfs.psi" > "$DIR/install.log" 2>&1 || { echo "installing Ipfs failed; see $DIR/install.log" >&2; exit 1; }
echo "pid: $PID"
echo "url: https://$HOST:$PORT"
