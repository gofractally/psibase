#!/bin/bash
# start-a.sh: rehearsal A on head 4e703c1350. Fresh DB r4e70/db-a (ProdDefault, keyed, separate block key, gate on, https 18997 + socket, --insecure-test-mode).
set -uo pipefail
umask 077
R=$HOME/claude-linux-drift/demo-rehearsal
N=$R/r4e70
cd "$N"
AOT=$N/aot-a
[ -e "$AOT" ] && { echo "$AOT exists"; exit 3; }
[ -e "$N/db-a" ] && { echo "db-a exists"; exit 3; }
mkdir -m 700 "$AOT"
export DB=$N/db-a HOST=psibase.localhost LISTEN=https://127.0.0.1:18997 PACKAGES=ProdDefault DEV_PROVIDER=true GIFT=500 FUEL=50 MAX_PER_DAY=200 MAX_TOTAL=10000 INVITER_BALANCE=60000000000
export TLS_CERT=$R/tls-walk2/server-chain.pem TLS_KEY=$R/tls-walk2/server.key TLS_CA=$R/tls-walk2/ca.pem
export ARTIFACTS=$AOT PSIBASE_NATIVE_AOT_CACHE=$AOT
t0=$(date +%s)
./run-demo-vault.sh start > "$N/start-a.out" 2>&1; rc=$?
echo "start rc=$rc in $(( $(date +%s) - t0 )) s"
grep -E "^pid |booted in|identity gate|sign-up is open|PUT " "$N/start-a.out" | cut -c1-200
[ $rc = 0 ] || { grep -v -i -E "private|PVT|password" "$N/start-a.out" | tail -15; }
ls "$DB-keys" | tr "\n" " "
