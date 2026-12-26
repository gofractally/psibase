#!/bin/bash
# A demo state for the pages of shared accounts (gofractally/psibase#2536),
# on a chain made by tools/page-load/boot-chain.sh.
#
#   roles-demo.sh <build-dir> <chain-dir> [packages-dir]
#
#   <build-dir>     the build whose psibase command and packages booted the chain;
#                   its clpsi is run too, and must be of a tree that has
#                   `clpsi checkers` (it prints what a key's claim names its
#                   checker by)
#   <chain-dir>     the chain's directory (its socket is asked)
#   [packages-dir]  NOT GIVEN: nothing is installed and no file is looked for.
#                   The chain's own Roles and MultiAuth are used, as it was
#                   booted (both are in the default package sets, so a chain
#                   booted from a build of the tree that has them needs no
#                   more).
#                   GIVEN: the folder that holds Roles.psi, MultiAuth.psi,
#                   roles-index.json and auth-multi-index.json. The two
#                   packages are installed from it over the chain's own: for
#                   a chain booted without them, or to try packages built
#                   since the boot.
#
# Building the two packages for the second way without a full build of the
# tree (from packages/system, with a finished build's cargo-psibase; the
# folder to give is then <target-dir>/wasm32-wasip1/release/packages, which
# the packages' tests fill too):
#
#   cargo-psibase package --manifest-path MultiAuth/Cargo.toml \
#       --target-dir ../../build/packages/system/target
#   cargo-psibase package --manifest-path Roles/Cargo.toml \
#       --target-dir ../../build/packages/system/target
#
# The network's name is PSIBASE_HOST, as for boot-chain.sh (default
# psibase.localhost).
#
# What it leaves:
#
#   alice, bob, carol, dave   accounts on auth-any (nothing signs for them)
#   acme                      under auth-multi: 2 of alice, bob, carol approve;
#                             dave views. PUT THERE THE WAY AN ACCOUNT GETS
#                             ITS PEOPLE (a record does not add an account as
#                             a member: "<name> is not a member: invite them"):
#                             its first record holds one scratch key, made
#                             here and gone with this script's work folder;
#                             signed with it, acme invites the four; each
#                             accepts; then its record is the four of them
#                             and the key is out of it
#   proposal "expired"        by alice, 60 seconds to live, never approved by a second
#   proposal "executed"       by alice, approved by bob, SENT by an unsigned
#                             transaction whose one action is acme -> sendPreApproved
#   proposal "open"           by alice: waits for bob (or carol)
#   proposal "control"        by carol: makes dave a proposer; changes who
#                             controls the account; waits for alice or bob
#
# Each proposal's action is `acme -> nft::mint`, whose packed arguments
# are in actions.json beside this script (the packages' tests check that
# they are what the services pack).
#
# It takes a little over a minute: the first proposal has to run out.
# Nothing is signed for the people (they are on auth-any), so it is for
# a chain booted WITHOUT BOOT_KEY. It stops at the first step that fails
# and says which.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd -P)
USAGE="usage: roles-demo.sh <build-dir> <chain-dir> [packages-dir]"
BUILD=$(cd "${1:?$USAGE}" && pwd -P)
DIR=$(cd "${2:?$USAGE}" && pwd -P)
# (Empty where no third argument is given: then nothing is installed, and no file is looked for.)
PKGS=${3:-}
HOST=${PSIBASE_HOST:-psibase.localhost}
CLI=$BUILD/rust/release/psibase
CLPSI=$BUILD/rust/release/clpsi
[ -S "$DIR/socket" ] || { echo "no node socket at $DIR/socket" >&2; exit 1; }
[ -x "$CLPSI" ] || { echo "no clpsi at $CLPSI: build it (the acme step asks it which code checks a key)" >&2; exit 1; }
if [ -n "$PKGS" ]; then
    for p in Roles MultiAuth; do
        [ -f "$PKGS/$p.psi" ] || { echo "no $p.psi in $PKGS: build it (see the head of this script)" >&2; exit 1; }
    done
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/roles-demo.XXXXXX")
trap 'rm -rf -- "$WORK"' EXIT
P() { local sub=$1; shift; "$CLI" "$sub" "$@" -a "http://$HOST/" --proxy "unix:$DIR/socket"; }
step() { echo "== $*"; }
# Pushes the actions on stdin as one transaction, unsigned. Prints the
# return value of the first action whose method is $1 (or nothing).
push() {
    local method=${1:-}
    if ! P push --trace json - > "$WORK/push.json" 2> "$WORK/push.err"; then
        cat "$WORK/push.err" "$WORK/push.json" >&2
        return 1
    fi
    [ -z "$method" ] || python3 - "$method" "$WORK/push.json" <<'PY'
import json, sys
method, path = sys.argv[1], sys.argv[2]
def walk(x):
    if isinstance(x, dict):
        a = x.get("action")
        if isinstance(a, dict) and a.get("method") == method and x.get("retval") is not None:
            print(x["retval"]); raise SystemExit
        for v in x.values(): walk(v)
    elif isinstance(x, list):
        for v in x: walk(v)
walk(json.load(open(path)))
PY
}
hex() { python3 -c "import json,sys;print(json.load(open('$HERE/actions.json'))[sys.argv[1]])" "$1"; }

if [ -n "$PKGS" ]; then
    step "installing Roles and MultiAuth"
    SRC=$WORK/packages
    mkdir "$SRC"
    cp "$PKGS/Roles.psi" "$PKGS/MultiAuth.psi" "$SRC/"
    python3 - "$PKGS" "$SRC" <<'PY'
import json, sys
src, dst = sys.argv[1], sys.argv[2]
index = [p for name in ("roles-index.json", "auth-multi-index.json")
         for p in json.load(open(f"{src}/{name}")) if p["name"] in ("Roles", "MultiAuth")]
seen, out = set(), []
for p in index:
    if p["name"] not in seen:
        seen.add(p["name"]); out.append(p)
json.dump(out, open(f"{dst}/index.json", "w"))
PY
    P install --package-source "$BUILD/share/psibase/packages" --package-source "$SRC" -y Roles MultiAuth > "$WORK/install.log" 2>&1 \
        || { echo "install failed:" >&2; tail -20 "$WORK/install.log" >&2; exit 1; }
else
    step "Roles and MultiAuth: the chain's own, as it was booted (no packages folder was given: nothing is installed)"
fi

step "accounts"
for a in alice bob carol dave acme; do
    P create -i "$a" > "$WORK/create.log" 2>&1 || { echo "creating $a failed (it may exist already):" >&2; tail -3 "$WORK/create.log" >&2; }
done

# Billing is on from the boot: each account pays for its own
# transactions, acme for its sends. Fuel for each, from the treasury.
TOKEN=$(echo '[{"sender":"prod","service":"genesis","method":"get_token","data":{}}]' | push get_token || true)
if [ -n "$TOKEN" ] && [ "$TOKEN" != None ]; then
    step "fuel (token $TOKEN)"
    for a in alice bob carol dave acme; do
        printf '[{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":%s,"from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},"to":{"trustee":"vserver","beneficiary":"%s","kind":31,"tag":"0"},"amount":{"value":%s},"memo":"fuel for the roles demo","data":"","flags":0,"terms":0}}]' \
            "$TOKEN" "$a" "${DEMO_FUEL:-10000000}" | push
    done
else
    echo "   (no network token: billing is not on, nothing to buy)"
fi

step "acme: under auth-multi with one scratch key; it invites alice, bob, carol (approve) and dave (view); each accepts; then 2 of alice, bob, carol approve, dave views, and the key is out"
# The scratch key: the one thing signed here. As the account's only member it stands for the account while the
# account has no people (auth-multi's tests put an account under the service the same way: `role_over`). It is
# a secp256k1 key, named to the chain as the command line's signature names it: its public key as DER, checked
# by verify-k1.
"$CLI" key generate --pem -o "$WORK/first.pem" > /dev/null
FIRST=$(openssl pkey -in "$WORK/first.pem" -pubout -outform DER | python3 -c 'import sys; print(sys.stdin.buffer.read().hex())')
[ -n "$FIRST" ] || { echo "no scratch key was made" >&2; exit 1; }
# WHAT A KEY'S CLAIM NAMES ITS CHECKER BY (gofractally/psibase#3275): the id of the code that checks the key,
# never a checker account's name ("verify-k1" there is refused). For a NEW key it is the id the checker account of
# the key's type holds NOW, read from the node's list of key checkers at that moment.
# TODAY the claim's member is still `service`, typed as an account number: it takes the account text of the id's
# 8 bytes. THE TERMINAL PRINTS THAT TEXT, one line, taken here whole: no byte is read or packed in this script and
# nothing of the line is parsed. It reads the list as nobody (no vault, no sign-in). Where the list does not come,
# holds no entry for the account, or the account holds no code, it ends with one line of its own on the error
# stream: that line is this script's failure, as it is.
# AT THE RENAME the member becomes `verifier` with the id as 16 hex digits, which
# `clpsi -a <node> checkers <account>` prints alone: then this function loses its flag and the member's name
# changes in the one JSON line below.
checker_text() { "$CLPSI" -a "http://$HOST/" --proxy "unix:$DIR/socket" checkers "$1" --as-account-text; }
as_acme() { # the actions on stdin, as one transaction signed with the scratch key
    if ! P push --sign "$WORK/first.pem" - > "$WORK/push.json" 2> "$WORK/push.err"; then
        cat "$WORK/push.err" "$WORK/push.json" >&2
        return 1
    fi
}
m() { printf '{"account":"%s","key":null,"level":%s,"label":"%s"}' "$1" "$2" "$3"; }
i() { printf '{"person":"%s","level":%s,"label":"%s"}' "$1" "$2" "$3"; }
# (While acme is on auth-any nothing signs for it: its first record, and the service.)
# (The scratch key is NEW here: its checker is read just before this push. No later record of this script holds
# the key: it is out again below, so no key that stays is ever sent.)
CHECKER=$(checker_text verify-k1) || exit 1
[ -n "$CHECKER" ] || { echo "the terminal printed nothing for the id of the code verify-k1 holds" >&2; exit 1; }
cat <<JSON | push
[{"sender":"acme","service":"auth-multi","method":"setRecord","data":{"account":"acme",
  "members":[{"account":null,"key":{"service":"$CHECKER","rawData":"$FIRST"},"level":3,"label":""}],
  "needed":1,"control":1,"public":false,"lifetime":604800}},
 {"sender":"acme","service":"accounts","method":"setAuthServ","data":{"authService":"auth-multi"}}]
JSON
cat <<JSON | as_acme
[{"sender":"acme","service":"auth-multi","method":"inviteMembers","data":{"account":"acme",
  "invites":[$(i alice 3 ""),$(i bob 3 ""),$(i carol 3 ""),$(i dave 1 "auditor")]}}]
JSON
for a in alice bob carol dave; do
    printf '[{"sender":"%s","service":"auth-multi","method":"acceptInvite","data":{"account":"acme"}}]' "$a" | push
done
cat <<JSON | as_acme
[{"sender":"acme","service":"auth-multi","method":"setRecord","data":{"account":"acme",
  "members":[$(m alice 3 ""),$(m bob 3 ""),$(m carol 3 ""),$(m dave 1 "auditor")],
  "needed":2,"control":2,"public":false,"lifetime":604800}}]
JSON

propose() { # who, reason, action key, lifetime (JSON: a number or null) -> id
    local method=${5:-mint} service=${6:-nft}
    printf '[{"sender":"%s","service":"auth-multi","method":"propose","data":{"account":"acme","actions":[{"sender":"acme","service":"%s","method":"%s","rawData":"%s"}],"reason":"%s","lifetime":%s}}]' \
        "$1" "$service" "$method" "$(hex "$3")" "$2" "$4" | push propose
}
approve() { printf '[{"sender":"%s","service":"auth-multi","method":"approve","data":{"id":%s}}]' "$1" "$2" | push; }

step "a proposal that will run out in 60 seconds"
EXPIRED=$(propose alice "Mint a badge for the spring fair" mint 60)
START=$(date +%s)

step "a proposal approved by two, then sent by an unsigned transaction of acme"
EXECUTED=$(propose alice "Mint the membership badge" mint null)
approve bob "$EXECUTED"
printf '[{"sender":"acme","service":"auth-multi","method":"sendPreApproved","data":{"id":%s}}]' "$EXECUTED" | push

step "an open proposal that waits for bob or carol"
OPEN=$(propose alice "Mint a badge for the new office" mint null)

step "an open change of control that waits for alice or bob"
CONTROL=$(propose carol "Let dave propose" make_dave_a_proposer null setRecord auth-multi)

WAIT=$((62 - ($(date +%s) - START)))
if [ "$WAIT" -gt 0 ]; then step "waiting $WAIT s for proposal $EXPIRED to run out"; sleep "$WAIT"; fi
echo '[{"sender":"dave","service":"auth-multi","method":"sweep","data":{"most":10}}]' | push

cat <<TXT

acme (auth-multi): alice, bob, carol approve (2 needed); dave views
  proposal $EXPIRED   expired   (history)
  proposal $EXECUTED   executed  (history; sent unsigned as acme)
  proposal $OPEN   open      waits for bob or carol
  proposal $CONTROL   open      changes control; waits for alice or bob
queries: https://auth-multi.$HOST/graphql (as text) or /pql ; the registry: https://roles.$HOST/graphql
TXT
