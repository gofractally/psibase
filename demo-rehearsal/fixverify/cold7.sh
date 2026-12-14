#!/bin/bash
# cold7.sh: one cold sample on head 5d785c2b97. Fresh DB db-c7 (ProdDefault, keyed, separate block key, gate on, https),
# new empty cache aot-c7, start, ONE sign-up by the CLI helper with accept+take, balance, /inviter, stop.
set -uo pipefail
umask 077
R=$HOME/claude-linux-drift/demo-rehearsal
F=$R/fixverify
PY=$HOME/psibase-migration-20261121/deps/test-python/bin/python
CLI=$HOME/claude-linux-drift/build/rust/release/psibase
export PSINODE_TESTS=$HOME/claude-linux-drift/psibase/programs/psinode/tests
export PYTHONPATH=$HOME/claude-linux-drift/psibase/external/psio/python/src
cd "$R"
AOT=$R/aot-c7
[ -e "$AOT" ] && { echo "$AOT exists"; exit 3; }
mkdir -m 700 "$AOT"
export DB=$R/db-c7 HOST=psibase.localhost LISTEN=https://127.0.0.1:8892 PACKAGES=ProdDefault DEV_PROVIDER=true GIFT=500 FUEL=50 MAX_PER_DAY=200 MAX_TOTAL=10000 INVITER_BALANCE=60000000000
export TLS_CERT=$R/tls-walk2/server-chain.pem TLS_KEY=$R/tls-walk2/server.key TLS_CA=$R/tls-walk2/ca.pem
export ARTIFACTS=$AOT PSIBASE_NATIVE_AOT_CACHE=$AOT
t0=$(date +%s)
./run-demo-fix.sh start > "$F/start-c7.out" 2>&1; rc=$?
echo "start rc=$rc in $(( $(date +%s) - t0 )) s"; grep -E "booted in|identity gate|sign-up is open|PUT " "$F/start-c7.out" | cut -c1-160
[ $rc = 0 ] || { grep -v -i "private" "$F/start-c7.out" | tail -15; ./run-demo-fix.sh stop; exit 1; }
pid=$(cat "$DB-node.pid")
P() { "$CLI" "$@" -a "http://$HOST/" --proxy "unix:$DB/socket"; }
PROD_KEY=$DB-keys/prod.key
ASK() { echo "[{\"sender\":\"$1\",\"service\":\"$2\",\"method\":\"$3\",\"data\":$4}]" | P push --sign "$PROD_KEY" --trace json - | python3 retval.py "$3"; }
ASKAS() { echo "[{\"sender\":\"$1\",\"service\":\"$3\",\"method\":\"$4\",\"data\":$5}]" | P push --sign "$2" --trace json - | python3 retval.py "$4"; }
TOKEN=$(ASK prod genesis get_token "{}"); echo "billing token id: $TOKEN"
for w in owner active; do "$CLI" key generate -o "$F/c7a-$w.key" > /dev/null; done
acct=c7a$(tr -dc a-z < /dev/urandom | head -c 6)
echo; echo "=== sign-up ($acct) at $(date -u +%T), cache files before: $(find "$AOT" -type f | wc -l)"
"$PY" signup-dev-fix.py 8892 psibase.localhost "$acct" "$F/c7a-owner.key" "$F/c7a-active.key" "$F/c7a.json" 2>&1 | tee "$F/signup-c7a.out" | grep -v -i "private" | tail -14 | cut -c1-220
echo "sign-up rc=${PIPESTATUS[0]}"
echo -n "balance of $acct: "; ASKAS $acct "$F/c7a-active.key" tokens getBalance "{\"token_id\":$TOKEN,\"account\":\"$acct\"}"
echo; echo "=== GET x-signup /inviter (unix socket)"
curl -sS --unix-socket "$DB/socket" "http://x-signup.psibase.localhost/inviter" -w "\nHTTP %{http_code}\n" | sed -E "s/\"key\":\"[^\"]*\"/\"key\":\"<public key>\"/"
echo "db $(du -sh "$DB" | cut -f1); cache $(du -sh "$AOT" | cut -f1); node log warn/error lines: $(grep -c -i -E "warn|error" "$DB-logs/node.log")"
grep -i -E "warn|error" "$DB-logs/node.log" | cut -c1-240 | head -8
echo; echo "=== stop"
./run-demo-fix.sh stop
sleep 1; ps -p $pid > /dev/null && echo "STILL RUNNING $pid" || echo "pid $pid gone"
