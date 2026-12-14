#!/bin/bash
# cold.sh <n>: one cold sample. Fresh DB db-fix<n>, new empty cache aot-fix<n>, start, two sign-ups, /inviter, stop.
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
AOT=$R/aot-fix$n
[ -e "$AOT" ] && { echo "$AOT exists"; exit 3; }
mkdir -m 700 "$AOT"
echo "cache dir before start: $(ls -A "$AOT" | wc -l) entries, mode $(stat -c %a "$AOT")"
export DB=$R/db-fix$n HOST=psibase.localhost LISTEN=http://127.0.0.1:8190 DEV_PROVIDER=true GIFT=500 FUEL=50 MAX_PER_DAY=200 MAX_TOTAL=10000 INVITER_BALANCE=60000000000
export ARTIFACTS=$AOT PSIBASE_NATIVE_AOT_CACHE=$AOT
./run-demo-fix.sh start > "$F/start-fix$n.out" 2>&1; rc=$?
echo "start rc=$rc"; cat "$F/start-fix$n.out"
[ $rc = 0 ] || exit 1
pid=$(cat "$DB-node.pid")
echo "node environment has: $(tr '\0' '\n' < /proc/$pid/environ | grep '^PSIBASE_NATIVE_AOT_CACHE=')"
echo "node arguments: $(ps -o args= -p $pid)"
echo "cache dir after start: $(find "$AOT" -type f | wc -l) files; <db>/native-aot-rs exists: $([ -e "$DB/native-aot-rs" ] && echo yes || echo no)"
for k in a b; do for w in owner active; do "$CLI" key generate -o "$F/fix$n$k-$w.key" > /dev/null; done; done
for k in a b; do
  acct=fix${n}${k}$(tr -dc a-z < /dev/urandom | head -c 4)
  echo; echo "=== sign-up $k ($acct) at $(date -u +%T)"
  "$PY" signup-dev-fix.py 8190 psibase.localhost "$acct" "$F/fix$n$k-owner.key" "$F/fix$n$k-active.key" "$F/fix$n$k.json" 2>&1 | tee "$F/signup-fix$n$k.out"
done
echo; echo "=== GET x-signup /inviter (unix socket)"
curl -sS --unix-socket "$DB/socket" "http://x-signup.psibase.localhost/inviter" -w '\nHTTP %{http_code}\n' | sed -E 's/"key":"[^"]*"/"key":"<public key>"/'
echo "cache dir before stop: $(find "$AOT" -type f | wc -l) files, $(du -sh "$AOT" | cut -f1)"
echo; echo "=== stop"
./run-demo-fix.sh stop
ps -p $pid > /dev/null && echo "STILL RUNNING $pid" || echo "pid $pid gone"
