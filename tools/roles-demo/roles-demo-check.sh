#!/bin/bash
# The roles demo, RUN AND CHECKED: boots a throwaway chain of its own, runs
# roles-demo.sh on it, and then ASKS THE CHAIN whether the demo left what it
# says it leaves. Nothing is taken from what the demo prints.
#
#   roles-demo-check.sh <build-dir> <scratch-dir> <port>
#
#   <build-dir>    a finished build, as tools/page-load/boot-chain.sh takes it:
#                  rust/release/psibase, rust/rust-node-target/release/psinode-rs,
#                  share/psibase/packages
#   <scratch-dir>  a directory that does not exist yet (or is empty). This
#                  script makes it, keeps everything of the run in it (the
#                  chain, the certificate, the logs, the demo's work folder)
#                  and REMOVES IT at the end. A path that exists and is not
#                  empty is refused before anything is written.
#   <port>         the node's https port (127.0.0.1). Nothing else is listened
#                  on but the node's unix socket, which the demo and the
#                  checks talk to.
#
# Environment:
#   ROLES_DEMO_PACKAGES  roles-demo.sh's third argument. Off unless set: the
#                        demo then installs nothing and uses the chain's own
#                        Roles and MultiAuth, as it was booted. Set: the
#                        folder that holds Roles.psi, MultiAuth.psi,
#                        roles-index.json and auth-multi-index.json, which the
#                        demo installs over the chain's own.
#   ROLES_DEMO_TIMEOUT   the whole run's time limit in seconds (default 900;
#                        a run takes about three minutes on a quiet machine,
#                        one of them the demo's own wait). Past it the run
#                        fails and cleans up.
#   ROLES_DEMO_KEEP      1: after a FAILED run the scratch directory is kept
#                        (the node is stopped all the same) and its path is
#                        said. Off unless set; a passed run always removes it.
#   PSIBASE_HOST         the network's name. Default roles-demo-<port>.localhost,
#                        so two runs on two ports never share one.
#   ROLES_DEMO_SCRIPT    the demo to run, in place of the roles-demo.sh beside
#                        this script (actions.json must be beside it). Off
#                        unless set. It is how this check is itself tested: a
#                        copy of the demo with a fault planted in it must turn
#                        the assertion that names the fault red.
#   (boot-chain.sh's own: PSINODE_BIN, PSINODE_ARGS, BOOT_PACKAGES. BOOT_KEY is
#   unset here: the demo's people are on auth-any, the chain is a test node.)
#
# TLS: a certificate of its own for the host, made in the scratch directory
# and handed to boot-chain.sh. The developer CA (~/.psibase-dev-ca) is never
# read: PSIBASE_CA points into the scratch directory for everything started
# here.
#
# WHAT IS ASSERTED, one line each (`ok   ...` or `FAIL ...: read ...; expected
# ...`), then `roles-demo-check: <n> passed, <m> failed` as the last line.
# Exit 0 only if every line is ok.
#
#   - roles-demo.sh ran to its end
#   and, from auth-multi's and nft's answers to alice, signed in over the
#   socket (`psibase login`, then the query as GraphQL text with her token):
#   - acme's record: alice, bob, carol may approve; dave only views, labelled
#     "auditor"; 2 approvals needed; no key member is left (four lines;
#     members are compared as sets: the chain lists them by account number)
#   - the proposal that was to run out: acme's history says expired; it is no
#     longer open (two lines)
#   - the proposal that was sent: acme's history says executed, approved by
#     alice and bob. The history names nobody for a send (`by` is null) and the
#     service takes `sendPreApproved` from the account alone, so "sent by acme"
#     is that outcome; that its action ran AS acme is read from nft: exactly
#     one NFT there is minted by acme, and acme owns it (two lines)
#   - the open proposal: open, by alice, her approval only, no change of control
#   - the change of control: open, by carol, a change of control
#   - exactly these four: two open, two closed
#   - the clean-up: the node is stopped, the scratch directory removed
#
# Which proposal is which is told by the reason text the chain holds for it
# (the four reasons roles-demo.sh gives); the ids are the chain's.
#
# THE END OF EVERY RUN (pass, fail, time limit, INT/TERM/HUP): the node is
# stopped by its pid (a plain stop; if it is still there after 30 s, -9), and
# then the scratch directory is removed: only the directory this script made,
# by its resolved absolute path, and only if the marker file written at the
# start is in it. boot-chain.sh and the demo each run in a process group of
# their own; what is left of one after an interruption (or in the node's
# group once the node is stopped) is stopped by the group's number. No
# process is looked for by name.
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
USAGE="usage: roles-demo-check.sh <build-dir> <scratch-dir> <port>"
refuse() { echo "roles-demo-check.sh: $1" >&2; exit 2; }

# ---------------------------------------------------------------- before anything is written
[ $# -eq 3 ] || refuse "$USAGE"
BUILD=$(cd "$1" 2>/dev/null && pwd -P) || refuse "no build directory at $1"
PORT=$3
case "$PORT" in ''|*[!0-9]*) refuse "the port is a number: $PORT ($USAGE)" ;; esac
[ "$PORT" -ge 1 ] && [ "$PORT" -le 65535 ] || refuse "no such port: $PORT"
CLI=$BUILD/rust/release/psibase
[ -x "$CLI" ] || refuse "no psibase command at $CLI"
[ -n "${PSINODE_BIN:-}" ] || [ -x "$BUILD/rust/rust-node-target/release/psinode-rs" ] || refuse "no node at $BUILD/rust/rust-node-target/release/psinode-rs"
[ -d "$BUILD/share/psibase/packages" ] || refuse "no packages at $BUILD/share/psibase/packages"
# (Empty unless ROLES_DEMO_PACKAGES is set: then the demo installs nothing, and no file is looked for.)
PKGS=${ROLES_DEMO_PACKAGES:-}
if [ -n "$PKGS" ]; then
    for f in Roles.psi MultiAuth.psi roles-index.json auth-multi-index.json; do
        [ -f "$PKGS/$f" ] || refuse "no $f in $PKGS (ROLES_DEMO_PACKAGES names where the demo's packages are)"
    done
fi
DEMO=${ROLES_DEMO_SCRIPT:-$HERE/roles-demo.sh}
[ -f "$DEMO" ] || refuse "no demo script at $DEMO"
BOOT=$HERE/../page-load/boot-chain.sh
[ -f "$BOOT" ] || refuse "no boot-chain.sh at $BOOT"
for c in python3 curl openssl; do
    command -v "$c" > /dev/null || refuse "$c is needed and is not on the PATH"
done
LIMIT=${ROLES_DEMO_TIMEOUT:-900}
case "$LIMIT" in ''|*[!0-9]*) refuse "ROLES_DEMO_TIMEOUT is a number of seconds: $LIMIT" ;; esac
[ "$LIMIT" -ge 1 ] || refuse "ROLES_DEMO_TIMEOUT is at least 1"
HOST=${PSIBASE_HOST:-roles-demo-$PORT.localhost}

# The scratch directory, as an absolute path with nothing left to resolve.
ARG=$2
while [ "${ARG%/}" != "$ARG" ] && [ "$ARG" != / ]; do ARG=${ARG%/}; done
[ -n "$ARG" ] || refuse "$USAGE"
[ ! -L "$ARG" ] || refuse "the scratch directory $ARG is a symbolic link: name a directory of its own"
NAME=$(basename "$ARG")
case "$NAME" in .|..|/) refuse "the scratch directory needs a name of its own: $2" ;; esac
PARENT=$(cd "$(dirname "$ARG")" 2>/dev/null && pwd -P) || refuse "the directory that would hold the scratch directory does not exist: $(dirname "$ARG")"
SCRATCH=${PARENT%/}/$NAME
if [ -e "$SCRATCH" ]; then
    [ -d "$SCRATCH" ] && [ -z "$(ls -A "$SCRATCH" 2>/dev/null)" ] || refuse "the scratch directory $SCRATCH exists and is not empty: name a new one, or remove it yourself"
fi
CHAIN=$SCRATCH/chain
# (A unix socket's path holds 103 bytes on a Mac, 107 on Linux.)
[ ${#CHAIN} -le 90 ] || refuse "the scratch directory's path is too long for the node's socket ($CHAIN/socket): name a shorter one"

# ---------------------------------------------------------------- the run's state
PASSED=0
FAILED=0
MADE=        # set once the scratch directory is this run's
RUNNING=     # the child that is being waited for (its pid is its process group)
BOOT_GROUP=  # boot-chain.sh's process group: the node it starts stays in it
MARK=.roles-demo-check
MARK_TEXT="roles-demo-check.sh pid $$ at $(date +%s)"
STOP_WAIT=30 # seconds a plain stop is given before -9

ok() { PASSED=$((PASSED + 1)); printf 'ok   %s\n' "$*"; }
fail() { FAILED=$((FAILED + 1)); printf 'FAIL %s\n' "$*"; }
say() { printf '== %s\n' "$*"; }
show() { sed 's/^/     | /' "$@"; }

# Waits until nothing answers to $1 (a pid, or -<process group>), at most $2
# seconds. Fails if it is still there.
wait_gone() {
    local end=$((SECONDS + $2))
    while kill -0 -- "$1" 2> /dev/null; do
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 0.1
    done
}

# The pid boot-chain.sh wrote for the node it started, if it wrote one.
node_pid() {
    local pid
    pid=$(cat "$CHAIN/psinode.pid" 2> /dev/null) || return 0
    case "$pid" in ''|*[!0-9]*) return 0 ;; esac
    echo "$pid"
}

# Removes the scratch directory: this run's own, and nothing else.
remove_scratch() {
    case "$SCRATCH" in /*) ;; *) echo "not an absolute path"; return 1 ;; esac
    [ "$SCRATCH" != / ] || { echo "the path is /"; return 1; }
    [ -d "$SCRATCH" ] && [ ! -L "$SCRATCH" ] || { echo "not a directory"; return 1; }
    [ -f "$SCRATCH/$MARK" ] && [ "$(cat "$SCRATCH/$MARK" 2> /dev/null)" = "$MARK_TEXT" ] \
        || { echo "this run's marker file ($MARK) is not in it"; return 1; }
    rm -rf -- "$SCRATCH"
    [ ! -e "$SCRATCH" ] || { echo "rm left something"; return 1; }
}

# The end of every run. Stops what was started, removes what was made, and
# says so as the last assertion.
cleanup() {
    local pid problems="" did="no node was running" group groups=""
    # What was still being waited for (boot-chain.sh, the demo or the sign-in),
    # with what it started: a group that was alive a moment ago, so the number
    # is this run's.
    if [ -n "$RUNNING" ]; then
        kill -TERM -- "-$RUNNING" 2> /dev/null
        groups=$RUNNING
    fi
    # The node, by its pid: the one boot-chain.sh wrote, if it still is the
    # process that runs with this run's chain directory.
    pid=$(node_pid)
    if [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null; then
        if ps -ww -o command= -p "$pid" 2> /dev/null | grep -F -q -- "$CHAIN"; then
            # (While the node lives, its group's number is nobody else's: what
            # is left in that group after it is this run's too.)
            [ -z "$BOOT_GROUP" ] || [ "$BOOT_GROUP" = "$RUNNING" ] \
                || [ "$(ps -o pgid= -p "$pid" 2> /dev/null | tr -d ' ')" != "$BOOT_GROUP" ] || groups="$groups $BOOT_GROUP"
            kill "$pid" 2> /dev/null
            did="node $pid stopped"
            if ! wait_gone "$pid" "$STOP_WAIT"; then
                kill -9 "$pid" 2> /dev/null
                did="node $pid stopped with -9 (it was still there $STOP_WAIT s after the plain stop)"
                wait_gone "$pid" 10 || problems="node $pid is still running"
            fi
        else
            problems="pid $pid of $CHAIN/psinode.pid is not this run's node any more: it is not touched"
        fi
    elif [ -n "$pid" ]; then
        did="node $pid was gone already"
    fi
    # What is left of those groups.
    for group in $groups; do
        kill -0 -- "-$group" 2> /dev/null || continue
        kill -TERM -- "-$group" 2> /dev/null
        if ! wait_gone "-$group" 10; then
            kill -KILL -- "-$group" 2> /dev/null
            wait_gone "-$group" 10 || problems="${problems:+$problems; }processes of group $group are still running"
        fi
    done
    if [ -n "$problems" ]; then
        fail "clean-up: $problems; the scratch directory is left: $SCRATCH"
    elif [ "$FAILED" -gt 0 ] && [ "${ROLES_DEMO_KEEP:-}" = 1 ]; then
        ok "clean-up: $did; the scratch directory is KEPT (ROLES_DEMO_KEEP=1), remove it yourself: $SCRATCH"
    elif why=$(remove_scratch); then
        ok "clean-up: $did; $SCRATCH removed"
    else
        fail "clean-up: $did; $SCRATCH is NOT removed: $why"
    fi
}

finish() {
    local code=$?
    trap '' INT TERM HUP PIPE
    trap - EXIT
    [ -n "$MADE" ] || exit "$code"
    cleanup
    echo "roles-demo-check: $PASSED passed, $FAILED failed"
    [ "$FAILED" -eq 0 ] || [ "$code" -ne 0 ] || code=1
    exit "$code"
}
interrupted() { fail "interrupted (SIG$1): the run is given up"; exit "$2"; }
trap finish EXIT
trap 'interrupted INT 130' INT
trap 'interrupted TERM 143' TERM
trap 'interrupted HUP 129' HUP
trap 'interrupted PIPE 141' PIPE

# Runs "$@" in a process group of its own, output in the file $2, and waits
# for it: on its being gone, not on a clock, and at most until the run's time
# limit, which ends the run. $1 names it (boot, demo, sign-in). Answers its exit status.
run() {
    local what=$1 log=$2 rc
    shift 2
    python3 -c 'import os, sys; os.setsid(); os.execvp(sys.argv[1], sys.argv[1:])' "$@" > "$log" 2>&1 < /dev/null &
    RUNNING=$!
    [ "$what" != boot ] || BOOT_GROUP=$RUNNING
    while kill -0 "$RUNNING" 2> /dev/null; do
        if [ "$SECONDS" -ge "$LIMIT" ]; then
            fail "time limit: the run's $LIMIT s were over during the $what (ROLES_DEMO_TIMEOUT)"
            [ ! -s "$log" ] || tail -n 6 "$log" | show
            exit 1
        fi
        sleep 0.2
    done
    { wait "$RUNNING"; rc=$?; } 2> /dev/null
    RUNNING=
    return "$rc"
}

# ---------------------------------------------------------------- the scratch directory
[ -d "$SCRATCH" ] || mkdir "$SCRATCH" || refuse "cannot make $SCRATCH"
printf '%s\n' "$MARK_TEXT" > "$SCRATCH/$MARK" || refuse "cannot write in $SCRATCH"
MADE=1
TLS=$SCRATCH/tls
LOGS=$SCRATCH/logs
ANS=$SCRATCH/answers
mkdir "$TLS" "$LOGS" "$ANS" "$SCRATCH/tmp" || { fail "cannot write in $SCRATCH"; exit 1; }
# Everything started here keeps its temporary files in the scratch directory
# (the demo's work folder, with its scratch key), is a test node's client
# with nothing to sign, and knows no certificate authority but the scratch one.
export TMPDIR=$SCRATCH/tmp
export PSIBASE_HOST=$HOST PSIBASE_CA=$TLS PSIBASE_TLS_CERT=$TLS/$HOST.pem PSIBASE_TLS_KEY=$TLS/$HOST.key
unset BOOT_KEY PSIBASE_TOKEN
say "roles-demo-check.sh pid $$: https://$HOST:$PORT, scratch $SCRATCH, time limit $LIMIT s"
[ -z "${ROLES_DEMO_SCRIPT:-}" ] || say "the demo that is run is NOT the one beside this script: $DEMO (ROLES_DEMO_SCRIPT)"

# A certificate for the host and its subdomains, signed by itself.
printf '[req]\ndistinguished_name = dn\nprompt = no\nx509_extensions = v3_leaf\n[dn]\nCN = %s\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:%s, DNS:*.%s\n' \
    "$HOST" "$HOST" "$HOST" > "$TLS/leaf.cnf"
if ! { openssl ecparam -name prime256v1 -genkey -noout -out "$PSIBASE_TLS_KEY" \
        && openssl req -new -x509 -key "$PSIBASE_TLS_KEY" -config "$TLS/leaf.cnf" -days 2 -out "$PSIBASE_TLS_CERT" \
        && cp "$PSIBASE_TLS_CERT" "$TLS/ca.pem"; } > "$LOGS/tls.out" 2>&1 \
    || [ ! -s "$PSIBASE_TLS_CERT" ] || [ ! -s "$PSIBASE_TLS_KEY" ]; then
    fail "a certificate for $HOST: openssl made none"
    show "$LOGS/tls.out"
    exit 1
fi

# ---------------------------------------------------------------- the chain
T=$SECONDS
run boot "$LOGS/boot.out" bash "$BOOT" "$BUILD" "$PORT" "$CHAIN"
RC=$?
NODE=$(node_pid)
if [ "$RC" -ne 0 ] || [ -z "$NODE" ] || ! kill -0 "$NODE" 2> /dev/null || [ ! -S "$CHAIN/socket" ]; then
    if [ -z "$NODE" ]; then NODE="no node started"; elif kill -0 "$NODE" 2> /dev/null; then NODE="node $NODE running"; else NODE="node $NODE not running"; fi
    fail "the chain booted (boot-chain.sh): read exit $RC, $NODE; expected exit 0 and a running node with its socket"
    tail -n 12 "$LOGS/boot.out" | show
    [ ! -s "$CHAIN/node.log" ] || tail -n 6 "$CHAIN/node.log" | show
    exit 1
fi
say "boot: $((SECONDS - T)) s (node $NODE)"

# ---------------------------------------------------------------- the demo
T=$SECONDS
run demo "$LOGS/demo.out" bash "$DEMO" "$BUILD" "$CHAIN" ${PKGS:+"$PKGS"}
RC=$?
grep '^== ' "$LOGS/demo.out" | show
if [ "$RC" -ne 0 ]; then
    # What it said when it stopped: the chain's refusal, if its last push
    # left one (the last "error" of the trace it prints), else its last line.
    SAID=$(grep -v '^== ' "$LOGS/demo.out" | sed -n 's/^ *"error": "\(.*\)",\{0,1\}$/\1/p' | tail -n 1)
    [ -n "$SAID" ] || SAID=$(grep -v '^== ' "$LOGS/demo.out" | grep -v '^ *$' | tail -n 1)
    fail "roles-demo.sh ran to its end: read exit $RC in its step \"$(grep '^== ' "$LOGS/demo.out" | tail -n 1 | cut -c4-90)\", where it said \"$(printf '%s' "$SAID" | cut -c1-300)\"; expected exit 0"
    grep -v '^== ' "$LOGS/demo.out" | tail -n 12 | show
    exit 1
fi
ok "roles-demo.sh ran to its end (exit 0)"
say "demo: $((SECONDS - T)) s"

# ---------------------------------------------------------------- the chain is asked
T=$SECONDS
# auth-multi answers a member of the account, signed in. alice signs in over
# the socket (she is on auth-any: nothing signs) and asks with her token.
run sign-in "$ANS/login.out" "$CLI" login alice -a "http://$HOST/" --proxy "unix:$CHAIN/socket"
RC=$?
TOKEN=$(sed -n 's/^[Bb]earer  *//p' "$ANS/login.out" | head -n 1)
if [ "$RC" -ne 0 ] || [ -z "$TOKEN" ]; then
    fail "alice signs in over the socket (psibase login): read exit $RC and no token; expected a bearer token"
    tail -n 6 "$ANS/login.out" | show
    exit 1
fi
printf 'Authorization: Bearer %s\n' "$TOKEN" > "$ANS/auth"
# One question, as GraphQL text, to a service: the answer in $ANS/<name>.json,
# and what curl said of it in $ANS/<name>.http.
ask() {
    local left=$((LIMIT - SECONDS))
    if [ "$left" -le 0 ]; then
        fail "time limit: the chain was still being asked when the run's $LIMIT s were over (ROLES_DEMO_TIMEOUT)"
        exit 1
    fi
    [ "$left" -le 30 ] || left=30
    curl -sS --max-time "$left" --unix-socket "$CHAIN/socket" -H @"$ANS/auth" -H "Content-Type: application/graphql" \
        --data-binary "$3" -o "$ANS/$2.json" -w '%{http_code}' "http://$1.$HOST/graphql" > "$ANS/$2.http" 2>&1 || true
}
ask auth-multi record '{ record(account: "acme") { account membersHidden approvalsNeeded members { account checker key level label } } }'
ask auth-multi open '{ proposalsOf(account: "acme") { id proposer reason expired control approved { member } } }'
ask auth-multi history '{ history(account: "acme") { id outcome by proposer reason control approved { member } } }'
# What the mint left. nft lists an account's NFTs for that account alone, and
# acme cannot sign in (its auth service takes nothing but its own send); one
# NFT is looked up by its id by anybody. So every id below the first free one
# is looked up, in one question.
ask nft nft-first '{ firstAvailableId(begin: 1) }'
python3 - "$ANS/nft-first.json" > "$ANS/nft-list.query" <<'PY'
import json, sys
try:
    first = json.load(open(sys.argv[1]))["data"]["firstAvailableId"]
except Exception:
    raise SystemExit
if isinstance(first, int) and 1 < first <= 201:
    print("{ " + " ".join("n%d: nftDetails(nftId: %d) { id owner { account } issuer { account } }" % (i, i) for i in range(1, first)) + " }")
PY
[ ! -s "$ANS/nft-list.query" ] || ask nft nft-list "$(cat "$ANS/nft-list.query")"

python3 - "$ANS" > "$LOGS/checks.out" 2> "$LOGS/checks.err" <<'PY'
import json, os, sys

folder = sys.argv[1]
ACCOUNT = "acme"
# The reasons roles-demo.sh gives its four proposals: how the chain's rows are told apart.
EXPIRED = "Mint a badge for the spring fair"
EXECUTED = "Mint the membership badge"
OPEN = "Mint a badge for the new office"
CONTROL = "Let dave propose"


def ok(what):
    print("ok   " + what)


def bad(what, read, expected):
    print(f"FAIL {what}: read {read}; expected {expected}")


def names(accounts):
    return ", ".join(sorted(accounts)) or "nobody"


def answer(name, field=None):
    """The answer to one question (its `data`, or one field of it), or None and why there is none."""
    path = os.path.join(folder, name + ".json")
    try:
        said = open(os.path.join(folder, name + ".http")).read().strip()
    except OSError:
        return None, "it was not asked"
    try:
        text = open(path).read()
    except OSError:
        return None, f"no answer (curl: {said})"
    try:
        body = json.loads(text)
    except ValueError:
        return None, f"not JSON (http {said}): {text[:200]!r}"
    if isinstance(body, dict) and body.get("errors"):
        return None, "the query's error: " + str(body["errors"][0].get("message"))
    data = body.get("data") if isinstance(body, dict) else None
    if field is not None and isinstance(data, dict):
        data = data.get(field)
    if data is None:
        return None, f"no data (http {said}): {text[:200]!r}"
    return data, None


def approved(row):
    return {a["member"] for a in row["approved"]}


def with_reason(rows, reason):
    return [row for row in rows if row["reason"] == reason]


record, no_record = answer("record", "record")
open_rows, no_open = answer("open", "proposalsOf")
closed_rows, no_closed = answer("history", "history")

# ------------------------------------------------------------ acme's record
members = record["members"] if record else []
readable = record is not None and not record["membersHidden"] and members
unreadable = None if readable else (no_record or "the members are hidden from alice, or there are none")

what = f"{ACCOUNT}'s record: alice, bob and carol may approve"
if unreadable:
    bad(what, unreadable, "alice, bob, carol")
else:
    approvers = {m["account"] for m in members if m["account"] and m["level"] == "approve"}
    if approvers == {"alice", "bob", "carol"}:
        ok(what)
    else:
        bad(what, "the accounts that may approve are " + names(approvers), "alice, bob, carol")

what = f"{ACCOUNT}'s record: dave only views, labelled \"auditor\""
if unreadable:
    bad(what, unreadable, 'dave (view, "auditor")')
else:
    below = {(m["account"], m["level"], m["label"]) for m in members if m["account"] and m["level"] != "approve"}
    if below == {("dave", "view", "auditor")}:
        ok(what)
    else:
        told = ", ".join(f'{a} ({level}, "{label}")' for a, level, label in sorted(below)) or "nobody"
        bad(what, "the accounts below approve are " + told, 'dave (view, "auditor")')

what = f"{ACCOUNT}'s record: 2 approvals needed"
if record is None:
    bad(what, no_record, "2")
elif record["approvalsNeeded"] == 2:
    ok(what)
else:
    bad(what, record["approvalsNeeded"], "2")

what = f"{ACCOUNT}'s record: no key member is left"
if unreadable:
    bad(what, unreadable, "no member that is a key")
else:
    # (A key's checker is the hash of the code that checks it: 32 bytes, a list of 32 numbers in the answer, null
    # for an account. It is shown in hex: a hash is no account's name.)
    keys = [m for m in members if m["account"] is None or m["key"] is not None or m["checker"] is not None]
    if not keys:
        ok(what)
    else:
        def code(checker):
            """A checker's 32 bytes as a person reads them: 64 hex digits in fours."""
            if not isinstance(checker, list):
                return "no checker"
            digits = "".join(f"{byte:02x}" for byte in checker)
            return "code " + " ".join(digits[at:at + 4] for at in range(0, len(digits), 4))
        told = ", ".join(f'key {str(m["key"])[:16]}... checked by {code(m["checker"])} ({m["level"]})' for m in keys)
        bad(what, f"{len(keys)} member that is a key: {told}", "no member that is a key")

# ------------------------------------------------------------ the four proposals
asked = open_rows is not None and closed_rows is not None
not_asked = None if asked else "; ".join(w for w in (no_open, no_closed) if w)


def where(reason):
    """How the chain holds the proposal with this reason, in words."""
    told = [f'open as {p["id"]} (expired: {str(p["expired"]).lower()})' for p in with_reason(open_rows, reason)]
    told += [f'in the history as {p["id"]} ({p["outcome"]})' for p in with_reason(closed_rows, reason)]
    return ", ".join(told) or "the chain holds no proposal with this reason"


def closed(row):
    by = row["by"] or "nobody"
    return f'{row["outcome"]}, ended by {by}, proposed by {row["proposer"]}, approved by {names(approved(row))}'


def opened(row):
    return (f'open (expired: {str(row["expired"]).lower()}), proposed by {row["proposer"]}, '
            f'approved by {names(approved(row))}, change of control: {str(row["control"]).lower()}')


# The first: it ran out, and was swept.
what = f'the proposal "{EXPIRED}": {ACCOUNT}\'s history says expired'
expected = "in the history: expired, ended by nobody, proposed by alice"
if not asked:
    bad(what, not_asked, expected)
else:
    rows = with_reason(closed_rows, EXPIRED)
    if len(rows) == 1 and (rows[0]["outcome"], rows[0]["by"], rows[0]["proposer"]) == ("expired", None, "alice"):
        ok(f'proposal {rows[0]["id"]} "{EXPIRED}": {ACCOUNT}\'s history says expired')
    else:
        bad(what, "; ".join(f'{r["id"]}: {closed(r)}' for r in rows) or where(EXPIRED), expected)

what = f'the proposal "{EXPIRED}": no longer open (swept)'
if not asked:
    bad(what, not_asked, "in the history only")
else:
    still, known = with_reason(open_rows, EXPIRED), with_reason(closed_rows, EXPIRED)
    if known and not still:
        ok(f'proposal {known[0]["id"]} "{EXPIRED}": no longer open (swept)')
    else:
        bad(what, where(EXPIRED), "in the history only")

# The second: approved by two and sent.
what = f'the proposal "{EXECUTED}": {ACCOUNT}\'s history says executed (sent), approved by alice and bob'
expected = "in the history: executed, ended by nobody, proposed by alice, approved by alice, bob"
if not asked:
    bad(what, not_asked, expected)
else:
    rows = with_reason(closed_rows, EXECUTED)
    if len(rows) == 1 and (rows[0]["outcome"], rows[0]["by"], rows[0]["proposer"], approved(rows[0])) == ("executed", None, "alice", {"alice", "bob"}):
        ok(f'proposal {rows[0]["id"]} "{EXECUTED}": {ACCOUNT}\'s history says executed (sent), approved by alice and bob')
    else:
        bad(what, "; ".join(f'{r["id"]}: {closed(r)}' for r in rows) or where(EXECUTED), expected)

what = f"the sent proposal's action ran as {ACCOUNT}: nft holds one NFT minted by {ACCOUNT}, and {ACCOUNT} owns it"
expected = f"1 NFT minted by {ACCOUNT}, owned by {ACCOUNT}"
first, no_first = answer("nft-first", "firstAvailableId")
if first is None:
    bad(what, no_first, expected)
elif first > 201:
    bad(what, f"{first - 1} NFT ids to look up, more than this check looks up (200)", expected)
else:
    found, no_list = answer("nft-list") if first > 1 else ({}, None)
    if found is None:
        bad(what, no_list, expected)
    else:
        minted = [n for n in found.values() if n and n["issuer"]["account"] == ACCOUNT]
        if len(minted) == 1 and minted[0]["owner"]["account"] == ACCOUNT:
            ok(f"the sent proposal's action ran as {ACCOUNT}: nft holds one NFT minted by {ACCOUNT} (id {minted[0]['id']}), and {ACCOUNT} owns it")
        else:
            told = ", ".join(f'{n["id"]} (owner {n["owner"]["account"]})' for n in minted)
            bad(what, f"{len(minted)} NFTs minted by {ACCOUNT} among the ids 1 to {first - 1}" + (f": {told}" if told else ""), expected)

# The third: open, alice's, with her approval only.
what = f'the proposal "{OPEN}": open, proposed by alice, approved by her only, no change of control'
expected = "open (expired: false), proposed by alice, approved by alice, change of control: false"
if not asked:
    bad(what, not_asked, expected)
else:
    rows = with_reason(open_rows, OPEN)
    if (len(rows) == 1 and not with_reason(closed_rows, OPEN)
            and (rows[0]["proposer"], approved(rows[0]), rows[0]["control"], rows[0]["expired"]) == ("alice", {"alice"}, False, False)):
        ok(f'proposal {rows[0]["id"]} "{OPEN}": open, proposed by alice, approved by her only, no change of control')
    else:
        told = [f'{r["id"]}: {opened(r)}' for r in rows]
        if not rows or with_reason(closed_rows, OPEN):
            told.append(where(OPEN))
        bad(what, "; ".join(told), expected)

# The fourth: open, carol's, a change of control.
what = f'the proposal "{CONTROL}": open, proposed by carol, a change of control'
expected = "open (expired: false), proposed by carol, change of control: true"
if not asked:
    bad(what, not_asked, expected)
else:
    rows = with_reason(open_rows, CONTROL)
    if (len(rows) == 1 and not with_reason(closed_rows, CONTROL)
            and (rows[0]["proposer"], rows[0]["control"], rows[0]["expired"]) == ("carol", True, False)):
        ok(f'proposal {rows[0]["id"]} "{CONTROL}": open, proposed by carol, a change of control')
    else:
        told = [f'{r["id"]}: {opened(r)}' for r in rows]
        if not rows or with_reason(closed_rows, CONTROL):
            told.append(where(CONTROL))
        bad(what, "; ".join(told), expected)

# These four and no others.
what = f"{ACCOUNT} has exactly these four proposals: two open, two closed"
expected = f'open: "{OPEN}", "{CONTROL}"; closed: "{EXPIRED}", "{EXECUTED}"'
if not asked:
    bad(what, not_asked, expected)
else:
    held = sorted([("open", p["reason"]) for p in open_rows] + [("closed", p["reason"]) for p in closed_rows])
    if held == sorted([("open", OPEN), ("open", CONTROL), ("closed", EXPIRED), ("closed", EXECUTED)]):
        ok(what)
    else:
        told_open = ", ".join(f'{p["id"]} "{p["reason"]}"' for p in open_rows) or "none"
        told_closed = ", ".join(f'{p["id"]} "{p["reason"]}" ({p["outcome"]})' for p in closed_rows) or "none"
        bad(what, f"{len(open_rows)} open: {told_open}; {len(closed_rows)} in the history: {told_closed}", expected)
PY
RC=$?
while IFS= read -r LINE; do
    case "$LINE" in
        "ok   "*) PASSED=$((PASSED + 1)) ;;
        "FAIL "*) FAILED=$((FAILED + 1)) ;;
    esac
    printf '%s\n' "$LINE"
done < "$LOGS/checks.out"
if [ "$RC" -ne 0 ]; then
    fail "the answers were compared: the comparison itself stopped (exit $RC)"
    tail -n 8 "$LOGS/checks.err" | show
fi
say "checks: $((SECONDS - T)) s"
exit 0
