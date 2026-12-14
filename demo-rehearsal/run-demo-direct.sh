#!/bin/bash
# run-demo-direct.sh: start psinode-rs, boot a keyed DevDefault chain, set the 2 TB resources and prices,
# make the sign-up sponsor and configure GitHub sign-up. NO forwarder: the node itself reaches
# https://github.com and https://api.github.com (outgoing TLS, head 7bc70b8d03), token_url/user_url unset.
# The producer key is NOT on the command line: it is a `key = ...` line of <db>/config (mode 600),
# written before the first start. Copy of run-demo.sh (the forwarder rehearsal), changed 2026-12-13.
#
# Every command here was run on psiber.net on 2026-12-13 against the build of f68302def9
# (psinode-rs 0.29.0). Lines marked RUNBOOK say where
# notes/demo-chain-github-signup-runbook.md was wrong or incomplete.
#
# usage:  run-demo-direct.sh start   start the node, boot, configure, check; leaves it running
#         run-demo-direct.sh check     the read-only checks against a running node
#         run-demo-direct.sh stop    stop the node started by this script (by pid file)
#
# No secret is in this file. Secrets are read from the files named below (mode 600).
set -euo pipefail
umask 077

# ---------------------------------------------------------------- parameters
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=${TREE:-$HOME/claude-linux-drift/build}        # the built tree (the runbook's <tree>)
DB=${DB:-$HERE/db-direct}                                  # database directory; must not exist or be empty
HOST=${HOST:-psiber.net}                            # the network's name
LISTEN=${LISTEN:-http://127.0.0.1:8651}             # the one TCP listener (the proxy's upstream); loopback only
DB_MAX=${DB_MAX:-20GiB}
KEYDIR=${KEYDIR:-$HERE/keys}
PROD_KEY=${PROD_KEY:-$KEYDIR/prod.key}              # WIF private key: block signing and prod's transactions; made if absent
ENROLL_PW=${ENROLL_PW:-$KEYDIR/admin-enroll.pw}     # one-time admin enrolment password (16+ chars); made if absent
CLIENT_ID_FILE=${CLIENT_ID_FILE:-$KEYDIR/github-client-id}
CLIENT_SECRET_FILE=${CLIENT_SECRET_FILE:-$KEYDIR/github-client-secret}
SPONSOR=${SPONSOR:-signupsvc}
LOGS=${LOGS:-$HERE/logs-direct}
PIDF=${PIDF:-$HERE/node-direct.pid}
HTTP_TIMEOUT=${HTTP_TIMEOUT:-75}                   # seconds; the default 4 s is shorter than x-signup's 15 s provider wait
REDUCE_DISK_BUDGET=${REDUCE_DISK_BUDGET:-yes}       # IRREVERSIBLE on the chain it is run on; "no" leaves disk at 41.7 PSI/MB

NODE=$TREE/rust/rust-node-target/release/psinode-rs
# RUNBOOK 1.1 writes "<tree>/psinode-rs"; in the build tree the node is at rust/rust-node-target/release/psinode-rs.
CLI=$TREE/rust/release/psibase
PKGS=$TREE/share/psibase/packages
PORT=${LISTEN##*:}; PORT=${PORT%/}

P() { "$CLI" "$@" -a "http://$HOST/" --proxy "unix:$DB/socket"; }
A() { curl -sS --unix-socket "$DB/socket" "$@"; }
GQ() { A -X POST "http://$1.$HOST/graphql" -H 'Content-Type: application/graphql' -d "$2"; echo; }
# What the public proxy would send. Without X-Forwarded-Proto the node answers 308 to https.
VISITOR=(-H "Host: x-signup.$HOST" -H "X-Forwarded-Proto: https" -H "X-Forwarded-For: 203.0.113.9")
# RUNBOOK 8.8: `P push --sign prod.key -` with "sender":"vserver" FAILS:
#   "transact => vserver::useNetSys / vserver has insufficient resource balance"
# (the vserver account has no fuel). The second form of 8.2, staged by prod, executes at once:
V() { echo "[{\"sender\":\"vserver\",\"service\":\"vserver\",\"method\":\"$1\",\"data\":$2}]" | P push --sign "$PROD_KEY" --proposer prod -; }
# The return value of a read-only action, from `push --trace json`.
RET() { python3 -c '
import json,sys
t=json.load(sys.stdin)
def walk(a):
    if a.get("action",{}).get("method")==sys.argv[1]: print(json.dumps(a.get("retval")))
    for i in a.get("innerTraces",[]):
        it=i.get("inner",{}).get("ActionTrace")
        if it: walk(it)
if t.get("error"): print("error:",t["error"])
for a in t["actionTraces"]: walk(a)' "$1"; }
free_port() { ! ss -ltn | awk '{print $4}' | grep -q ":$1\$"; }
say() { echo; echo "== $*"; }

signup_config() {   # the whole x-signup configuration, on stdout; holds the client secret: never print it
    # no token_url / user_url: the built-in https://github.com/login/oauth/access_token and https://api.github.com/user
    CID="$CLIENT_ID_FILE" CSEC="$CLIENT_SECRET_FILE" SP="$SPONSOR" python3 -c '
import json,os
r=lambda f: open(os.environ[f]).read().strip()
print(json.dumps({"open":True,"sponsor":os.environ["SP"],"dev_provider":False,"providers":[{
  "name":"github","client_id":r("CID"),"client_secret":r("CSEC")}]}))'
}

write_config() {    # <db>/config before the first start: the installation's template plus the key line, mode 600
    mkdir -p "$DB"; chmod 700 "$DB"
    ( umask 077; : > "$DB/config" ); chmod 600 "$DB/config"
    TEMPLATE="$TREE/share/psibase/config.in" KEYFILE="$PROD_KEY" OUT="$DB/config" python3 -c '
import os,re
t=open(os.environ["TEMPLATE"]).read()
k=open(os.environ["KEYFILE"]).read().strip()
t,n=re.subn(r"(?m)^# key\s*=.*$", lambda m: "key      = "+k, t, count=1)
assert n==1, "the template has no commented key line"
open(os.environ["OUT"],"w").write(t)'
}

check() {
    say "head block (twice, 3 s apart)"
    # RUNBOOK: the bare host answers 308 to www.<host> over the socket; ask a service's host.
    A "http://transact.$HOST/common/tapos/head"; echo; sleep 3; A "http://transact.$HOST/common/tapos/head"; echo
    say "checklist 1: x-admin/config"
    A "http://x-admin.$HOST/config" | python3 -c 'import json,sys;j=json.load(sys.stdin);print({k:j.get(k) for k in ("producer","hosts","listen")})'
    say "checklist 3: /status as a visitor"
    curl -sS "http://127.0.0.1:$PORT/status" "${VISITOR[@]}"; echo
    say "checklist 4: stored configuration (secret hidden by the node) and sponsor"
    A "http://x-signup.$HOST/config"; echo
    A "http://x-signup.$HOST/sponsor" | python3 -c 'import json,sys;j=json.load(sys.stdin);print({"account":j["account"],"ready":j["ready"]})'
    say "checklist 5 (as far as loopback goes): /config as a visitor must be 401"
    curl -sS -o /dev/null -w "%{http_code}\n" "http://127.0.0.1:$PORT/config" "${VISITOR[@]}"
    say "checklist 6: /begin as a visitor (makes one ticket); the authorize URL"
    curl -sS -X POST "http://127.0.0.1:$PORT/begin" "${VISITOR[@]}" -H "Origin: https://x-signup.$HOST" \
        -H "Content-Type: application/json" -d '{"provider":"github","app":"www","path":"/"}' \
        | python3 -c 'import json,sys,re;print(re.sub(r"(state|code_challenge)=[^&]*", r"\1=<hidden>", json.load(sys.stdin)["url"]))'
    say "prices"
    echo -n "25 MB of network, units of 0.0001 PSI: "; echo '[{"sender":"prod","service":"vserver","method":"get_net_cost","data":{"bytes":25000000}}]'  | P push --sign "$PROD_KEY" --trace json - | RET get_net_cost
    echo -n "25 MB of disk,    units of 0.0001 PSI: "; echo '[{"sender":"prod","service":"vserver","method":"get_disk_cost","data":{"bytes":25000000}}]' | P push --sign "$PROD_KEY" --trace json - | RET get_disk_cost
    GQ vserver '{ getServerSpecs{netBps storageBytes} getNetworkVariables{objStorageBytes subjStorageBytes} networkPricing{billableUnit pricePerUnit} diskState{spotPrice surgeFee capacity targetRate} newAccountFuel }'
    say "node log: outgoing TLS refusals (must be 0)"
    grep -c "TLS connections are not available" "$LOGS/node.log" || true
}

start() {
    [ -x "$NODE" ] && [ -x "$CLI" ] && [ -d "$PKGS" ] || { echo "no node / CLI / packages under $TREE" >&2; exit 1; }
    if [ -e "$DB" ] && [ -n "$(ls -A "$DB" 2>/dev/null)" ]; then echo "$DB exists and is not empty: choose a new DB" >&2; exit 3; fi
    free_port "$PORT" || { echo "port $PORT is in use" >&2; exit 3; }
    [ -s "$CLIENT_ID_FILE" ] && [ -s "$CLIENT_SECRET_FILE" ] || { echo "put the GitHub client id and secret in $CLIENT_ID_FILE and $CLIENT_SECRET_FILE (mode 600)" >&2; exit 1; }
    mkdir -p "$KEYDIR" "$LOGS"
    [ -s "$ENROLL_PW" ] || python3 -c "import secrets;print(secrets.token_urlsafe(24))" > "$ENROLL_PW"
    # 2.3: the key (WIF, written mode 600; `key generate -o` refuses an existing file)
    [ -s "$PROD_KEY" ] || "$CLI" key generate -o "$PROD_KEY" > /dev/null

    say "1. node"
    # PSINODE_RS_PREFIX is the build dir (boot-chain.sh:92); its share/psibase/config.in is the template
    # a database without a config file starts with. Here the file is written first, with the key in it,
    # so no private key is in the process's arguments.
    write_config
    export PSIBASE_ADMIN_ENROLL_PASSWORD="$(cat "$ENROLL_PW")"
    export PSINODE_RS_PREFIX="$TREE"
    nohup nice "$NODE" "$DB" --producer prod --host "$HOST" \
        --listen "$LISTEN" --listen "$DB/socket" \
        --http-timeout "$HTTP_TIMEOUT" --database-max-size "$DB_MAX" > "$LOGS/node.log" 2>&1 &
    echo $! > "$PIDF"
    unset PSIBASE_ADMIN_ENROLL_PASSWORD
    for _ in $(seq 1 60); do [ -S "$DB/socket" ] && break; sleep 0.5; done
    kill -0 "$(cat "$PIDF")" && [ -S "$DB/socket" ] || { echo "the node did not start; see $LOGS/node.log" >&2; exit 1; }

    say "2. boot (keyed, DevDefault); about 60 s"
    SECONDS=0
    nice "$CLI" boot -a "http://$HOST/" --proxy "unix:$DB/socket" -p prod -k "$PROD_KEY" --block-key "$PROD_KEY" \
        --package-source "$PKGS" DevDefault > "$LOGS/boot.log" 2>&1 || { echo "boot failed; see $LOGS/boot.log" >&2; exit 1; }
    echo "booted in $SECONDS s"
    sleep 5
    P install --package-source "$PKGS" --local -y XSignup      # answers "Nothing to install." (XSignup is in XDefault)

    say "3. resources: 2 TB = 1.5 TB chain state + 0.5 TB node-local; prices"
    V set_specs '{"specs":{"net_bps":1000000000,"storage_bytes":2000000000000}}'
    V set_network_variables '{"variables":{"block_replay_factor":5,"per_block_sys_cpu_ns":20000000,"obj_storage_bytes":1500000000000,"subj_storage_bytes":500000000000}}'
    V net_min_unit '{"bits":20000}'
    if [ "$REDUCE_DISK_BUDGET" = yes ]; then
        V reduce_disk_budget '{"delta_supply":{"value":9900000000000}}'      # IRREVERSIBLE: budget 1e9 -> 1e7 PSI
    fi
    V set_disk_params '{"params":{"give_back_fee_ppm":100000,"surge_target_rate":4194304,"surge_blocks_avg":60,"surge_idle_ppm":500000,"surge_congested_ppm":1000000,"surge_doubling_sec":14400,"surge_halving_sec":3600,"acct_window_blocks":3600,"acct_allowance":1073741824,"acct_factor_ppm":500000,"index_window_blocks":86400}}'

    say "4. sponsor"
    # RUNBOOK 3.3: before any configuration GET /sponsor names the account "signup" (the default), not
    # "signupsvc"; the KEY is the same one whatever the name, so taking it now and configuring later works.
    A "http://x-signup.$HOST/sponsor" | python3 -c "import json,sys;open('$KEYDIR/sponsor.pem','w').write(json.load(sys.stdin)['key'])"
    P create -k "$KEYDIR/sponsor.pem" "$SPONSOR" --sign "$PROD_KEY"       # sender root is accepted with prod's key
    echo "[{\"sender\":\"prod\",\"service\":\"genesis\",\"method\":\"set_sponsor\",\"data\":{\"account\":\"$SPONSOR\",\"enabled\":true}}]" \
        | P push --sign "$PROD_KEY" -

    say "5/6. sign-up configuration: GitHub, token_url and user_url unset (the node reaches GitHub itself)"
    signup_config | A -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" --data-binary @- \
        -o /dev/null -w "PUT x-signup/config: %{http_code}\n"            # 200

    check
    echo; echo "node pid $(cat "$PIDF"); stop it with: $0 stop"
}

stop() {
    [ -s "$PIDF" ] || { echo "no pid file"; return 0; }
    pid=$(cat "$PIDF")
    if kill -0 "$pid" 2>/dev/null; then
        # only a process that is what the pid file says it is
        case "$(ps -o args= -p "$pid")" in
            *"$NODE $DB "*) kill "$pid"; for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
                kill -0 "$pid" 2>/dev/null && echo "node pid $pid is still running" || echo "stopped node pid $pid";;
            *) echo "node pid $pid is not this script's process: left alone";;
        esac
    else echo "node pid $pid is not running"; fi
}

case "${1:-}" in start) start;; check) check;; stop) stop;; *) sed -n 2,17p "$0"; exit 2;; esac
