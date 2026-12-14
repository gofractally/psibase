#!/bin/bash
# start-k9.sh: walk node on head 4d11363854 (Home log-out check). Fresh DB db-k9 (ProdDefault, keyed, separate block key, gate on, https 8997 + socket).
set -uo pipefail
umask 077
R=$HOME/claude-linux-drift/demo-rehearsal
F=$R/fixverify
cd "$R"
AOT=$R/aot-k9
[ -e "$AOT" ] && { echo "$AOT exists"; exit 3; }
[ -e "$R/db-k9" ] && { echo "db-k9 exists"; exit 3; }
mkdir -m 700 "$AOT"
export DB=$R/db-k9 HOST=psibase.localhost LISTEN=https://127.0.0.1:8997 PACKAGES=ProdDefault DEV_PROVIDER=true GIFT=500 FUEL=50 MAX_PER_DAY=200 MAX_TOTAL=10000 INVITER_BALANCE=60000000000
export TLS_CERT=$R/tls-walk2/server-chain.pem TLS_KEY=$R/tls-walk2/server.key TLS_CA=$R/tls-walk2/ca.pem
export ARTIFACTS=$AOT PSIBASE_NATIVE_AOT_CACHE=$AOT
t0=$(date +%s)
./run-demo-fix.sh start > "$F/start-k9.out" 2>&1; rc=$?
echo "start rc=$rc in $(( $(date +%s) - t0 )) s"
grep -E "^pid |booted in|identity gate|sign-up is open|PUT " "$F/start-k9.out" | cut -c1-200
[ $rc = 0 ] || { grep -v -i -E "private|PVT|password" "$F/start-k9.out" | tail -15; }
ls "$DB-keys" | tr "\n" " "
