#!/bin/bash
# run-demo-invites.sh: a demo chain on the Rust node (psinode-rs) with sign-up BY INVITES
# (gofractally/psibase#2532): fresh database -> keyed producer config -> start psinode-rs ->
# keyed boot of DevDefault -> storage settings for a 2 TB database -> sign-up opened by the
# tree's own tools/signup/open-signup.sh.
#
# Successor of run-demo-direct.sh (the sponsor flow, which head no longer has). Rehearsed on
# psiber.net on 2026-12-13 against the build of c009a12dfc.
#
# usage:  run-demo-invites.sh start    all of the above; leaves the node running
#         run-demo-invites.sh check    read-only checks against the running node
#         run-demo-invites.sh stop     stop the node this script started (by pid file)
#
# Parameters (environment):
#   DB               database directory. MUST NOT EXIST (default <here>/db-invites)
#   HOST             the network's name (default psibase.localhost)
#   LISTEN           the one TCP listener (default http://127.0.0.1:8190; 8080, 8081, 443, 80 are refused)
#   GIFT             what a new account is given to spend, in WHOLE PSI as a decimal (default 100)
#   FUEL             what a new account is given as fuel, whole PSI; unset = one standard buffer
#   MAX_PER_DAY      most invites in 24 hours (default 100)
#   MAX_TOTAL        most invites ever; unset = no such limit
#   DEV_PROVIDER     true = the provider that checks nothing. NEVER on a public node (default false)
#   PROVIDERS        the providers as a JSON list (default []). Not for secrets: see PROVIDERS_FILE
#   PROVIDERS_FILE   a file (mode 600) holding that JSON list, with client secrets; wins over PROVIDERS.
#                    It is sent to the node on curl's standard input, never in an argument.
#   INVITER          the inviting account (default signupsvc)
#   INVITER_FUEL     its fuel, in units of 0.0001 PSI (default 10000000 = 1,000 PSI)
#   INVITER_BALANCE  what it is sent to give, in units of 0.0001 PSI (default 1000000000 = 100,000 PSI)
#   REDUCE_DISK_BUDGET  yes|no (default yes). IRREVERSIBLE on the chain it runs on; no = disk 41.7 PSI/MB
#   TREE, SRC, KEYDIR, LOGS, PIDF, DB_MAX, HTTP_TIMEOUT: see below
#
# No secret is in this file and none is printed. The producer key and the admin enrolment
# password are made into files of mode 600 in KEYDIR if they are not there.
set -euo pipefail
umask 077

# ---------------------------------------------------------------- parameters
HERE=$(cd "$(dirname "$0")" && pwd)
TREE=${TREE:-$HOME/claude-linux-drift/build}        # the built tree
SRC=${SRC:-$HOME/claude-linux-drift/psibase}        # the source tree (tools/signup/open-signup.sh)
DB=${DB:-$HERE/db-invites}
HOST=${HOST:-psibase.localhost}
LISTEN=${LISTEN:-http://127.0.0.1:8190}
DB_MAX=${DB_MAX:-20GiB}
KEYDIR=${KEYDIR:-$DB-keys}                          # beside the database, mode 700
PROD_KEY=${PROD_KEY:-$KEYDIR/prod.key}              # the ACCOUNT prod's key: prod's transactions
BLOCK_KEY=${BLOCK_KEY:-$KEYDIR/block.key}           # the producer's BLOCK-SIGNING key (the node holds it; it signs for the producers: root, the services' accounts). Another key than PROD_KEY, as tools/page-load/boot-chain.sh has it since 5d785c2b97.
ENROLL_PW=${ENROLL_PW:-$KEYDIR/admin-enroll.pw}     # one-time admin enrolment password
LOGS=${LOGS:-$DB-logs}
PIDF=${PIDF:-$DB-node.pid}
HTTP_TIMEOUT=${HTTP_TIMEOUT:-75}                    # seconds; x-signup holds an invite request 18 s
GIFT=${GIFT:-100}
FUEL=${FUEL:-}
MAX_PER_DAY=${MAX_PER_DAY:-100}
MAX_TOTAL=${MAX_TOTAL:-}
DEV_PROVIDER=${DEV_PROVIDER:-false}
PROVIDERS=${PROVIDERS:-[]}
PROVIDERS_FILE=${PROVIDERS_FILE:-}
INVITER=${INVITER:-signupsvc}
INVITER_FUEL=${INVITER_FUEL:-10000000}
INVITER_BALANCE=${INVITER_BALANCE:-1000000000}
REDUCE_DISK_BUDGET=${REDUCE_DISK_BUDGET:-yes}
GATE=${GATE:-1}                                    # 1 = the identity gate on (as tools/page-load/boot-chain.sh sets it), 0 = left off
PACKAGES=${PACKAGES:-DevDefault}                    # the set the chain is booted with: DevDefault (development, has AuthAny apps) or ProdDefault / PrivDefault. The boot is keyed in every case (prod on PROD_KEY).
# --- additions of run-demo-fix.sh (a copy of run-demo-invites.sh; nothing else differs) ---
#   ARTIFACTS   the node's compiled-module cache directory (psinode-rs --artifacts; its default is <DB>/native-aot-rs)
#   PSIBASE_NATIVE_AOT_CACHE  passed through to the node process if set (psinode-rs itself does not read it)
#   TLS_CERT, TLS_KEY, TLS_CA  for LISTEN=https://...: --tls-cert/--tls-key for the node; TLS_CA for this script's own curl
ARTIFACTS=${ARTIFACTS:-}
TLS_CERT=${TLS_CERT:-}; TLS_KEY=${TLS_KEY:-}; TLS_CA=${TLS_CA:-}
NODE_EXTRA=()
[ -n "$ARTIFACTS" ] && NODE_EXTRA+=(--artifacts "$ARTIFACTS")
[ -n "$TLS_CERT" ] && NODE_EXTRA+=(--tls-cert "$TLS_CERT" --tls-key "$TLS_KEY")
[ -n "${PSIBASE_NATIVE_AOT_CACHE:-}" ] && export PSIBASE_NATIVE_AOT_CACHE

NODE=$TREE/rust/rust-node-target/release/psinode-rs
CLI=$TREE/rust/release/psibase
PKGS=$TREE/share/psibase/packages
OPEN=$SRC/tools/signup/open-signup.sh
PORT=${LISTEN##*:}; PORT=${PORT%/}
SCHEME=${LISTEN%%://*}
# a visitor's request through the port: path first, then curl arguments
VIS() { local p=$1; shift
    if [ "$SCHEME" = https ]; then curl -sS --cacert "$TLS_CA" --resolve "x-signup.$HOST:$PORT:127.0.0.1" "https://x-signup.$HOST:$PORT$p" -H "X-Forwarded-For: 203.0.113.9" "$@"
    else curl -sS "http://127.0.0.1:$PORT$p" "${VISITOR[@]}" "$@"; fi; }

case "$PORT" in 8080|8081|443|80) echo "LISTEN $LISTEN: port $PORT is not for this script" >&2; exit 3;; esac
case "$PORT" in ''|*[!0-9]*) echo "LISTEN $LISTEN: no port" >&2; exit 3;; esac
case "$DEV_PROVIDER" in true|false) ;; *) echo "DEV_PROVIDER is true or false" >&2; exit 3;; esac

P() { "$CLI" "$@" -a "http://$HOST/" --proxy "unix:$DB/socket"; }
A() { curl -sS --unix-socket "$DB/socket" "$@"; }
GQ() { A -X POST "http://$1.$HOST/graphql" -H 'Content-Type: application/graphql' -d "$2"; echo; }
# What the public proxy would send. Without X-Forwarded-Proto a name that is not .localhost is answered 308 to https.
VISITOR=(-H "Host: x-signup.$HOST" -H "X-Forwarded-Proto: https" -H "X-Forwarded-For: 203.0.113.9")
# The vserver setters are sent as vserver, staged by prod: they execute at once. (Without --proposer the
# push fails: "vserver has insufficient resource balance".)
V() { echo "[{\"sender\":\"vserver\",\"service\":\"vserver\",\"method\":\"$1\",\"data\":$2}]" | P push --sign "$PROD_KEY" --proposer prod -; }
# The return value of an action that only answers, from `push --trace json` (the NESTED trace's retval).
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
ASK() { # sender service method data-json : the answer of a read-only action, signed by prod's key
    echo "[{\"sender\":\"$1\",\"service\":\"$2\",\"method\":\"$3\",\"data\":$4}]" | P push --sign "$PROD_KEY" --trace json - | RET "$3"; }
free_port() { ! ss -ltn | awk '{print $4}' | grep -q ":$1\$"; }
say() { echo; echo "== $*"; }

# The x-signup configuration, on stdout. $1 = with|without the providers (which may hold client secrets:
# never print what `with` gives).
signup_members() {
    WITH="$1" python3 -c '
import json,os
e=os.environ
m={"gift":e["GIFT"],"max_per_day":int(e["MAX_PER_DAY"]),"dev_provider":e["DEV_PROVIDER"]=="true"}
if e.get("FUEL"): m["fuel"]=e["FUEL"]
if e.get("MAX_TOTAL"): m["max_total"]=int(e["MAX_TOTAL"])
p=[]
if e["WITH"]=="with":
    p=json.load(open(e["PROVIDERS_FILE"])) if e.get("PROVIDERS_FILE") else json.loads(e["PROVIDERS"])
    assert isinstance(p,list), "the providers are a JSON list"
m["providers"]=p
if e["WITH"]=="with":
    m["open"]=True; m["inviter"]=e["INVITER"]
    print(json.dumps(m))
else:
    print(json.dumps(m)[1:-1])      # the members alone, as open-signup.sh takes them in SIGNUP_CONFIG
'
}
export GIFT FUEL MAX_PER_DAY MAX_TOTAL DEV_PROVIDER PROVIDERS PROVIDERS_FILE INVITER

write_config() {    # <db>/config before the first start: the installation's template plus the key line, mode 600
    mkdir "$DB"; chmod 700 "$DB"
    ( umask 077; : > "$DB/config" ); chmod 600 "$DB/config"
    TEMPLATE="$TREE/share/psibase/config.in" KEYFILE="$BLOCK_KEY" OUT="$DB/config" LISTEN="$LISTEN" python3 -c '
import os,re
t=open(os.environ["TEMPLATE"]).read()
k=open(os.environ["KEYFILE"]).read().strip()
t,n=re.subn(r"(?m)^# key\s*=.*$", lambda m: "key      = "+k, t, count=1)
assert n==1, "the template has no commented key line"
# the template says `listen = 8080`: never leave that in a file a node may be started from
t,n=re.subn(r"(?m)^listen\s*=.*$", "listen   = "+os.environ["LISTEN"], t)
assert n==1, "the template has no listen line"
assert not re.search(r"(?m)^listen\s*=.*\b(8080|8081|443|80)\b\s*$", t)
open(os.environ["OUT"],"w").write(t)'
}

check() {
    say "head block (twice, 3 s apart)"
    A "http://transact.$HOST/common/tapos/head"; echo; sleep 3; A "http://transact.$HOST/common/tapos/head"; echo
    say "x-admin/config (producer, hosts, listen)"
    A "http://x-admin.$HOST/config" | python3 -c 'import json,sys;j=json.load(sys.stdin);print({k:j.get(k) for k in ("producer","hosts","listen")})'
    say "/status as a visitor (through the port)"
    VIS /status; echo
    say "stored configuration (no provider's secret is shown) and the inviting account"
    A "http://x-signup.$HOST/config" | python3 -c '
import json,sys
j=json.load(sys.stdin)
for p in j.get("providers",[]):
    for k in list(p):
        if "secret" in k: p[k]="<hidden>"
print(json.dumps(j))'
    A "http://x-signup.$HOST/inviter" | python3 -c 'import json,sys;j=json.load(sys.stdin);j["key"]="<public key, %d chars>"%len(j["key"]);print(json.dumps(j))'
    say "admin routes as a visitor through the port: each must be 401"
    for path in /config /inviter; do
        echo -n "GET $path: "; VIS "$path" -o /dev/null -w "%{http_code}\n"
    done
    echo -n "POST /inviter/accept: "; VIS /inviter/accept -o /dev/null -w "%{http_code}\n" -X POST -H "Content-Type: application/json" -d '{}'
    say "prices and the treasury (units of 0.0001 PSI)"
    TOKEN=$(ASK prod genesis get_token '{}')
    echo "billing token id: $TOKEN"
    echo -n "25 MB of network: "; ASK prod vserver get_net_cost '{"bytes":25000000}'
    echo -n "25 MB of disk:    "; ASK prod vserver get_disk_cost '{"bytes":25000000}'
    echo -n "standard buffer:  "; ASK prod vserver std_buffer_cost '{}'
    echo -n "invite's own cost (getGiftCost): "; ASK prod invite getGiftCost '{}'
    echo -n "prod's balance:   "; ASK prod tokens getBalance "{\"token_id\":$TOKEN,\"account\":\"prod\"}"
    echo -n "genesis still holds (get_remaining): "; ASK prod genesis get_remaining '{}'
    GQ vserver '{ getServerSpecs{netBps storageBytes} getNetworkVariables{objStorageBytes subjStorageBytes} networkPricing{billableUnit pricePerUnit} diskState{spotPrice surgeFee capacity targetRate} }'
}

start() {
    [ -x "$NODE" ] && [ -x "$CLI" ] && [ -d "$PKGS" ] || { echo "no node / CLI / packages under $TREE" >&2; exit 1; }
    [ -f "$OPEN" ] || { echo "no $OPEN" >&2; exit 1; }
    if [ -e "$DB" ]; then echo "$DB exists: this script only makes a NEW database. Choose another DB." >&2; exit 3; fi
    free_port "$PORT" || { echo "port $PORT is in use" >&2; exit 3; }
    if [ -n "$PROVIDERS_FILE" ]; then [ -s "$PROVIDERS_FILE" ] || { echo "no $PROVIDERS_FILE" >&2; exit 1; }; fi
    signup_members with > /dev/null                 # the settings parse, before anything is started
    mkdir -p "$KEYDIR" "$LOGS"; chmod 700 "$KEYDIR" "$LOGS"
    [ -s "$ENROLL_PW" ] || python3 -c "import secrets;print(secrets.token_urlsafe(24))" > "$ENROLL_PW"
    [ -s "$PROD_KEY" ] || "$CLI" key generate -o "$PROD_KEY" > /dev/null
    [ -s "$BLOCK_KEY" ] || "$CLI" key generate -o "$BLOCK_KEY" > /dev/null
    chmod 600 "$ENROLL_PW" "$PROD_KEY" "$BLOCK_KEY"

    say "1. node ($NODE)"
    # The key is in <db>/config (mode 600), written before the first start: no private key in the arguments.
    write_config
    export PSIBASE_ADMIN_ENROLL_PASSWORD="$(cat "$ENROLL_PW")"
    export PSINODE_RS_PREFIX="$TREE"
    nohup nice "$NODE" "$DB" --producer prod --host "$HOST" \
        --listen "$LISTEN" --listen "$DB/socket" \
        --http-timeout "$HTTP_TIMEOUT" --database-max-size "$DB_MAX" --insecure-test-mode "${NODE_EXTRA[@]}" > "$LOGS/node.log" 2>&1 &
    echo $! > "$PIDF"
    unset PSIBASE_ADMIN_ENROLL_PASSWORD
    for _ in $(seq 1 60); do [ -S "$DB/socket" ] && break; sleep 0.5; done
    kill -0 "$(cat "$PIDF")" && [ -S "$DB/socket" ] || { echo "the node did not start; see $LOGS/node.log" >&2; exit 1; }
    echo "pid $(cat "$PIDF"), listening on $LISTEN and $DB/socket"

    say "2. boot (keyed, $PACKAGES)"
    SECONDS=0
    nice "$CLI" boot -a "http://$HOST/" --proxy "unix:$DB/socket" -p prod -k "$PROD_KEY" --block-key "$BLOCK_KEY" \
        --package-source "$PKGS" "$PACKAGES" > "$LOGS/boot.log" 2>&1 || { echo "boot failed; see $LOGS/boot.log" >&2; exit 1; }
    echo "booted in $SECONDS s"
    sleep 5

    say "3. resources: 2 TB = 1.5 TB chain state + 0.5 TB node-local; prices"
    V set_specs '{"specs":{"net_bps":1000000000,"storage_bytes":2000000000000}}'
    V set_network_variables '{"variables":{"block_replay_factor":5,"per_block_sys_cpu_ns":20000000,"obj_storage_bytes":1500000000000,"subj_storage_bytes":500000000000}}'
    V net_min_unit '{"bits":20000}'
    if [ "$REDUCE_DISK_BUDGET" = yes ]; then
        V reduce_disk_budget '{"delta_supply":{"value":9900000000000}}'      # IRREVERSIBLE: budget 1e9 -> 1e7 PSI
    fi
    V set_disk_params '{"params":{"give_back_fee_ppm":100000,"surge_target_rate":4194304,"surge_blocks_avg":60,"surge_idle_ppm":500000,"surge_congested_ppm":1000000,"surge_doubling_sec":14400,"surge_halving_sec":3600,"acct_window_blocks":3600,"acct_allowance":1073741824,"acct_factor_ppm":500000,"index_window_blocks":86400}}'

    say "4. sign-up: the inviting account $INVITER (gift $GIFT PSI, fuel ${FUEL:-one standard buffer}, $MAX_PER_DAY a day, total ${MAX_TOTAL:-unlimited})"
    # The tree's script: PUT /config, the account with the node's key, its fuel, its acceptance of PSI, its PSI.
    # Two changes to how it is run, none to what it does:
    #  - its work directory (a public key and logs) is made under $LOGS, not /tmp;
    #  - it is given the settings WITHOUT the providers, so that no client secret is in its environment or
    #    in curl's arguments; the whole configuration follows below, on standard input.
    INVITER="$INVITER" SIGNUP_CONFIG="$(signup_members without)" INVITER_FUEL="$INVITER_FUEL" INVITER_BALANCE="$INVITER_BALANCE" \
        TMPDIR="$LOGS" bash "$OPEN" "$DB/socket" "$HOST" "$CLI" -a "http://$HOST/" --proxy "unix:$DB/socket" --sign "$PROD_KEY" --sign "$BLOCK_KEY" \
        > "$LOGS/open-signup.log" 2>&1 || { echo "opening sign-up failed; see $LOGS/open-signup.log"; sed -E 's/("client_secret":")[^"]*/\1<hidden>/g' "$LOGS/open-signup.log" | tail -5; exit 1; } >&2
    # (its one line: sign-up is open: {...})
    tail -1 "$LOGS/open-signup.log"
    signup_members with | A -X PUT "http://x-signup.$HOST/config" -H "Content-Type: application/json" --data-binary @- \
        -o "$LOGS/config-put.out" -w "PUT x-signup/config (with the providers): %{http_code}\n"
    if [ "$GATE" = 1 ]; then
        A -X PUT "http://x-http.$HOST/identity_gate" -H "Content-Type: application/json" -d '{"required":true}' -o /dev/null -w "PUT x-http/identity_gate: %{http_code}\n"
    fi
    echo -n "identity gate now: "; A "http://x-http.$HOST/identity_gate"; echo

    check
    echo; echo "node pid $(cat "$PIDF"); stop it with: DB=$DB $0 stop"
}

stop() {
    [ -s "$PIDF" ] || { echo "no pid file $PIDF"; return 0; }
    pid=$(cat "$PIDF")
    if kill -0 "$pid" 2>/dev/null; then
        # only a process that is what the pid file says it is
        case "$(ps -o args= -p "$pid")" in
            *"$NODE $DB "*) kill "$pid"; for _ in $(seq 1 60); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
                kill -0 "$pid" 2>/dev/null && echo "node pid $pid is still running" || echo "stopped node pid $pid";;
            *) echo "pid $pid is not this script's node: left alone";;
        esac
    else echo "node pid $pid is not running"; fi
}

case "${1:-}" in start) start;; check) check;; stop) stop;; *) sed -n 2,32p "$0"; exit 2;; esac
