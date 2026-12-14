#!/bin/bash
# Throwaway single-producer chain with a node of this build, then removed.
#   live-boot.sh <node-binary> <port>
# Refuses port 8080 and any port that is listening. Stops only its own node, by PID.
set -u
. $HOME/claude-linux-drift/env.sh
NODE=${1:?node binary}; PORT=${2:?port}
[ "$PORT" != 8080 ] || { echo "not 8080"; exit 3; }
ss -ltnH | awk '{print $4}' | grep -qE ":$PORT\$" && { echo "port $PORT is in use"; exit 3; }
DIR=$W/tmp/live-$(basename $NODE)-$$
HOSTN=psibase.localhost
mkdir -p $DIR
export PSINODE_RS_PREFIX=$B
export PSIBASE_ADMIN_ENROLL_PASSWORD=$(python3 -c "import secrets;print(secrets.token_hex(12))")
nohup "$NODE" "$DIR/db" --producer prod --host $HOSTN --listen "http://127.0.0.1:$PORT" --listen "$DIR/socket" > $DIR/node.log 2>&1 &
PID=$!
echo "node pid $PID  dir $DIR"
cleanup() { kill $PID 2>/dev/null; for _ in $(seq 1 40); do kill -0 $PID 2>/dev/null || break; sleep 0.5; done; kill -0 $PID 2>/dev/null && echo "NODE DID NOT STOP ON SIGTERM (pid $PID)" || echo "node stopped"; cp $DIR/node.log $L/live-$(basename $NODE).node.log 2>/dev/null; cp $DIR/boot.log $L/live-$(basename $NODE).boot.log 2>/dev/null; rm -rf $DIR; }
trap cleanup EXIT
for _ in $(seq 1 60); do [ -S $DIR/socket ] && break; sleep 0.5; done
kill -0 $PID 2>/dev/null && [ -S $DIR/socket ] || { echo "NODE DID NOT START"; tail -20 $DIR/node.log; exit 1; }
P() { $B/rust/release/psibase "$@" --proxy unix:$DIR/socket; }
t=$(date +%s)
P boot -a http://$HOSTN/ -p prod --package-source $B/share/psibase/packages TestDefault > $DIR/boot.log 2>&1 || { echo "BOOT FAILED"; tail -20 $DIR/boot.log; tail -20 $DIR/node.log; exit 1; }
echo "boot ok in $(( $(date +%s) - t ))s"
gethead() { curl -sS -m 10 -H "Host: transact.$HOSTN:$PORT" http://127.0.0.1:$PORT/common/tapos/head; }
h1=$(gethead); echo "head over TCP: $h1"
sleep 5
h2=$(gethead); echo "head 5s later: $h2"
n1=$(echo "$h1" | sed -E 's/.*"refBlockIndex":([0-9]+).*/\1/'); n2=$(echo "$h2" | sed -E 's/.*"refBlockIndex":([0-9]+).*/\1/')
echo "status: $(curl -sS -m 10 --unix-socket $DIR/socket -H "Host: x-admin.$HOSTN" http://x/native/admin/status | cut -c1-200)"
echo "graphql: $(curl -sS -m 10 -H "Host: tokens.$HOSTN" -H 'Content-Type: application/graphql' -d '{token(tokenId:1){id precision}}' http://127.0.0.1:$PORT/graphql | cut -c1-200)"
echo "root: $(curl -sS -m 10 -i -H "Host: $HOSTN" http://127.0.0.1:$PORT/ | tr -d "\r" | grep -iE "^(HTTP|location)" | tr "\n" " ")"; echo "root with port: $(curl -sS -m 10 -i -H "Host: $HOSTN:$PORT" http://127.0.0.1:$PORT/common/tapos/head | tr -d "\r" | head -12 | tr "\n" " " | cut -c1-300)"
[ "$n2" -gt "$n1" ] 2>/dev/null && echo "RESULT: producing blocks ($n1 -> $n2)" || { echo "RESULT: NOT PRODUCING ($n1 -> $n2)"; exit 1; }
