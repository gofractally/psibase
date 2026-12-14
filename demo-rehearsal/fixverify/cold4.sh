#!/bin/bash
# cold4.sh <n>: one cold sample on head 40e26af71a. Fresh DB db-h<n>, new empty cache aot-h<n>, start (gate on), two sign-ups, /inviter, stop.
set -uo pipefail
umask 077
n=$1
R=$HOME/claude-linux-drift/demo-rehearsal
F=$R/fixverify
PY=$HOME/psibase-migration-20261121/deps/test-python/bin/python
CLI=$HOME/claude-linux-drift/build/rust/release/psibase
export PSINODE_TESTS=$HOME/claude-linux-drift/psibase/programs/psinode/tests
export PYTHONPATH=$HOME/claude-linux-drift/psibase/external/psio/python/src
cd "$R"
AOT=$R/aot-h$n
[ -e "$AOT" ] && { echo "$AOT exists"; exit 3; }
mkdir -m 700 "$AOT"
export DB=$R/db-h$n HOST=psibase.localhost LISTEN=http://127.0.0.1:8190 DEV_PROVIDER=true GIFT=500 FUEL=50 MAX_PER_DAY=200 MAX_TOTAL=10000 INVITER_BALANCE=60000000000
export ARTIFACTS=$AOT PSIBASE_NATIVE_AOT_CACHE=$AOT
t0=$(date +%s)
./run-demo-fix.sh start > "$F/start-h$n.out" 2>&1; rc=$?
echo "start rc=$rc in $(( $(date +%s) - t0 )) s"; grep -E "booted in|identity gate|sign-up is open|PUT " "$F/start-h$n.out"
[ $rc = 0 ] || { tail -15 "$F/start-h$n.out"; ./run-demo-fix.sh stop; exit 1; }
pid=$(cat "$DB-node.pid")
echo "cache dir after start: $(find "$AOT" -type f | wc -l) files"
for k in a b; do for w in owner active; do "$CLI" key generate -o "$F/h$n$k-$w.key" > /dev/null; done; done
for k in a b; do
  acct=h${n}${k}$(tr -dc a-z < /dev/urandom | head -c 5)
  echo; echo "=== sign-up $k ($acct) at $(date -u +%T)"
  s0=$(date +%s.%N)
  "$PY" signup-dev-fix.py 8190 psibase.localhost "$acct" "$F/h$n$k-owner.key" "$F/h$n$k-active.key" "$F/h$n$k.json" 2>&1 | tee "$F/signup-h$n$k.out" | tail -25
  echo "sign-up $k rc=${PIPESTATUS[0]} wall $(python3 -c "import sys,time;print(round(time.time()-float(sys.argv[1]),2))" $s0) s"
done
echo; echo "=== GET x-signup /inviter (unix socket)"
curl -sS --unix-socket "$DB/socket" "http://x-signup.psibase.localhost/inviter" -w '\nHTTP %{http_code}\n' | sed -E 's/"key":"[^"]*"/"key":"<public key>"/'
echo "cache dir before stop: $(find "$AOT" -type f | wc -l) files, $(du -sh "$AOT" | cut -f1); db $(du -sh "$DB" | cut -f1)"
echo "node log warn/error lines: $(grep -c -i -E "warn|error" "$DB-logs/node.log")"
echo; echo "=== stop"
./run-demo-fix.sh stop
ps -p $pid > /dev/null && echo "STILL RUNNING $pid" || echo "pid $pid gone"
