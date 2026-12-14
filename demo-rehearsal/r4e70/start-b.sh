#!/bin/bash
# start-b.sh <name> <mode>: rehearsal B on head 4e703c1350: a node for --host psiber.net on a UNIX socket only, no chain, no key.
#   mode = testmode  : with --insecure-test-mode (expected: refused in words)
#   mode = nopw      : production start, no enrolment password in the environment
#   mode = enrol     : production start, PSIBASE_ADMIN_ENROLL_PASSWORD from a mode-600 file (never printed)
# The config file is written first with listen = the socket ONLY (the template says https://0.0.0.0:8443).
set -uo pipefail
umask 077
N=$HOME/claude-linux-drift/demo-rehearsal/r4e70
TREE=$HOME/claude-linux-drift/build
NODE=$TREE/rust/rust-node-target/release/psinode-rs
name=$1; mode=$2
DB=$N/$name
[ -e "$DB" ] && { echo "$DB exists"; exit 3; }
mkdir -m 700 "$DB" "$DB-logs" "$DB-keys"
TEMPLATE="$TREE/share/psibase/config.in" OUT="$DB/config" SOCK="$DB/socket" python3 -c "
import os,re
t=open(os.environ[\"TEMPLATE\"]).read()
t,n=re.subn(r\"(?m)^listen\s*=.*\$\", \"listen   = \"+os.environ[\"SOCK\"], t); assert n==1
t,n=re.subn(r\"(?m)^host\s*=.*\$\", \"host     = psiber.net\", t); assert n==1
assert \"8443\" not in t and \"8080\" not in t
open(os.environ[\"OUT\"],\"w\").write(t)"
chmod 600 "$DB/config"
export PSINODE_RS_PREFIX="$TREE"
EXTRA=()
case "$mode" in
  testmode) EXTRA+=(--insecure-test-mode);;
  nopw) ;;
  enrol) python3 -c "import secrets;print(secrets.token_urlsafe(24))" > "$DB-keys/admin-enroll.pw"; chmod 600 "$DB-keys/admin-enroll.pw"
         export PSIBASE_ADMIN_ENROLL_PASSWORD="$(cat "$DB-keys/admin-enroll.pw")";;
  *) echo "mode?"; exit 2;;
esac
echo "command: $NODE $DB --producer prod --host psiber.net --listen $DB/socket --http-timeout 75 --database-max-size 20GiB --usage-metering on ${EXTRA[*]}" > "$DB-logs/command.txt"
nohup nice "$NODE" "$DB" --producer prod --host psiber.net --listen "$DB/socket" \
    --http-timeout 75 --database-max-size 20GiB --usage-metering on "${EXTRA[@]}" > "$DB-logs/node.log" 2>&1 &
pid=$!; echo $pid > "$DB-node.pid"
unset PSIBASE_ADMIN_ENROLL_PASSWORD
for _ in $(seq 1 40); do [ -S "$DB/socket" ] && break; kill -0 $pid 2>/dev/null || break; sleep 0.5; done
if kill -0 $pid 2>/dev/null; then echo "RUNNING pid $pid; socket: $([ -S "$DB/socket" ] && echo yes || echo no)"; else wait $pid; echo "EXITED rc=$?"; fi
cat "$DB-logs/command.txt"
