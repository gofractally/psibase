#!/bin/bash
# claim6.sh: one fresh node on the existing build (40e26af71a), gate on, two CLI sign-ups with accept+take, balances, /inviter, stop.
set -uo pipefail
umask 077
R=$HOME/claude-linux-drift/demo-rehearsal
F=$R/fixverify
PY=$HOME/psibase-migration-20261121/deps/test-python/bin/python
CLI=$HOME/claude-linux-drift/build/rust/release/psibase
export PSINODE_TESTS=$HOME/claude-linux-drift/psibase/programs/psinode/tests
export PYTHONPATH=$HOME/claude-linux-drift/psibase/external/psio/python/src
cd "$R"
AOT=$R/aot-c6
[ -e "$AOT" ] && { echo "$AOT exists"; exit 3; }
mkdir -m 700 "$AOT"
export DB=$R/db-c6 HOST=psibase.localhost LISTEN=http://127.0.0.1:8190 DEV_PROVIDER=true GIFT=500 FUEL=50 MAX_PER_DAY=200 MAX_TOTAL=10000 INVITER_BALANCE=60000000000
export ARTIFACTS=$AOT PSIBASE_NATIVE_AOT_CACHE=$AOT
t0=$(date +%s)
./run-demo-fix.sh start > "$F/start-c6.out" 2>&1; rc=$?
echo "start rc=$rc in $(( $(date +%s) - t0 )) s"; grep -E "booted in|identity gate|sign-up is open|PUT " "$F/start-c6.out"
[ $rc = 0 ] || { tail -15 "$F/start-c6.out"; ./run-demo-fix.sh stop; exit 1; }
pid=$(cat "$DB-node.pid")
P() { "$CLI" "$@" -a "http://$HOST/" --proxy "unix:$DB/socket"; }
PROD_KEY=$DB-keys/prod.key; [ -f "$PROD_KEY" ] || PROD_KEY=$(ls $DB-keys/*prod* | head -1)
ASK() { echo "[{\"sender\":\"$1\",\"service\":\"$2\",\"method\":\"$3\",\"data\":$4}]" | P push --sign "$PROD_KEY" --trace json - | python3 retval.py "$3"; }
ASKAS() { echo "[{\"sender\":\"$1\",\"service\":\"$3\",\"method\":\"$4\",\"data\":$5}]" | P push --sign "$2" --trace json - | python3 retval.py "$4"; }
TOKEN=$(ASK prod genesis get_token "{}"); echo "billing token id: $TOKEN"
for k in a b; do for w in owner active; do "$CLI" key generate -o "$F/c6$k-$w.key" > /dev/null; done; done
for k in a b; do
  acct=c6${k}$(tr -dc a-z < /dev/urandom | head -c 6)
  echo; echo "=== sign-up $k ($acct) at $(date -u +%T)"
  "$PY" signup-dev-fix.py 8190 psibase.localhost "$acct" "$F/c6$k-owner.key" "$F/c6$k-active.key" "$F/c6$k.json" 2>&1 | tee "$F/signup-c6$k.out" | grep -v -i "private" | tail -16
  echo "sign-up $k rc=${PIPESTATUS[0]}"
  echo -n "balance of $acct: "; ASKAS $acct "$F/c6$k-active.key" tokens getBalance "{\"token_id\":$TOKEN,\"account\":\"$acct\"}"
done
echo; echo "=== GET x-signup /inviter (unix socket)"
curl -sS --unix-socket "$DB/socket" "http://x-signup.psibase.localhost/inviter" -w "\nHTTP %{http_code}\n" | sed -E "s/\"key\":\"[^\"]*\"/\"key\":\"<public key>\"/"
echo "db $(du -sh "$DB" | cut -f1); node log warn/error lines: $(grep -c -i -E "warn|error" "$DB-logs/node.log")"
echo; echo "=== stop"
./run-demo-fix.sh stop
sleep 1; ps -p $pid > /dev/null && echo "STILL RUNNING $pid" || echo "pid $pid gone"
