#!/bin/bash
# What psi's walk (packages/user/Psi/ui/e2e/live.mjs) needs of a chain that
# tools/page-load/boot-chain.sh made, and that the boot does not do: the Psi
# package INSTALLED and psi STARTED. Without it the page says "psi has not
# been started on this network" and the walk has nothing to walk.
#
#   1. fuel for the account `psi` (it pays for what it sends below);
#   2. the one file Genesis left in psi's `sites`, /token/terms.txt, removed:
#      `psibase install Psi` refuses while it is there (a site in Files is
#      not installed over rows of `sites`; packages/user/Psi/README.md,
#      "Installing where Genesis made psi");
#   3. the Psi package installed, from the packages the chain was booted from;
#   4. psi started (`start`), with FIXED VALUES OF A TEST CALENDAR: a closing
#      every 10 minutes and a day of 60 (the walk waits for closings; on the
#      real calendar a closing is a new or full moon), the first closing at
#      the next ten minutes of the clock, 10,000.0000 bonds for sale in each
#      pool, 700.0000 psi for a day's btc;
#   5. the reserves: 1,000,000.0000 psi from the producer's balance, counted
#      (`count`). Genesis issues the token's whole supply, so psi can issue
#      none: what it pays comes out of the reserves or fails;
#   6. budget line 0: the producers, 700.0000 psi a day.
#
#   psi-setup.sh <build-dir> <chain-dir>
#
# <build-dir>  where rust/release/psibase and share/psibase/packages are (the
#              ones the chain was booted from).
# <chain-dir>  the chain's directory: its node's own socket is
#              <chain-dir>/socket, and everything here goes over it (the
#              socket is a test node's administrator; nothing is signed, as
#              in the boot).
#
# Environment:
#   PSIBASE_HOST   the chain's host name [psibase.localhost]
#   PSI_PACKAGES   the package directory [<build-dir>/share/psibase/packages]
#   PSI_BTC        a token's number: psi is told it is btc (`setBtc`), so the
#                  day's pool sells. [not set: no btc, as on a chain with no
#                  bridge; the walk does not pay btc]
#
# FOR A TEST CHAIN ONLY. The values are a test's, and `start` is done once
# for the life of a chain: this is not how a network's psi is started.
#
# It can be run again: what is done is said and left as it is (installed:
# steps 1 to 3 are skipped; started: steps 4 to 6 are skipped, so the
# reserves are given once). It removes nothing but the file of step 2. Exit
# status 1 with the tool's own last words if a step fails.
set -euo pipefail
usage="usage: psi-setup.sh <build-dir> <chain-dir>"
[ $# -eq 2 ] || { echo "$usage" >&2; exit 2; }
BUILD=$(cd "$1" && pwd -P)
PSIBASE="$BUILD/rust/release/psibase"
[ -x "$PSIBASE" ] || { echo "no rust/release/psibase in $1" >&2; exit 2; }
SOCKET="$(cd "$2" && pwd -P)/socket"
[ -S "$SOCKET" ] || { echo "no node socket at $SOCKET: is the chain running?" >&2; exit 2; }
HOST=${PSIBASE_HOST:-psibase.localhost}
API=(-a "http://$HOST/" --proxy "unix:$SOCKET")
PACKAGES=${PSI_PACKAGES:-$BUILD/share/psibase/packages}
TOKEN=1          # the network token, which Genesis made with psi as its issuer
PERIOD=600       # seconds between closings
DAY=3600         # seconds of a day of the btc pool and of a budget rate
FOR_SALE=100000000       # 10,000.0000 bonds each pool sells
BTC_RATE=7000000         # 700.0000 psi a day's btc pool sells
RESERVES=10000000000     # 1,000,000.0000 psi
LINE_RATE=7000000        # 700.0000 psi a day to the producers
FUEL=10000000            # 1,000.0000 psi

push() {  # push <what it is, for the message>: one transaction, read from standard input
    local out
    if ! out=$("$PSIBASE" push "${API[@]}" - 2>&1); then
        echo "$1: not done: $(echo "$out" | tail -4 | tr '\n' ' ')" >&2
        exit 1
    fi
}
transfer() {  # transfer <to: an address as JSON> <amount> <memo>: from the producer's balance, as one action
    printf '{"sender":"prod","service":"tokens","method":"transfer","data":{"token_id":%s,"from":{"trustee":"prod","beneficiary":"prod","kind":0,"tag":"0"},"to":%s,"amount":{"value":"%s"},"memo":"%s","data":"","flags":0,"terms":0}}' \
        "$TOKEN" "$1" "$2" "$3"
}

# 1 to 3. Installed.
if ! listed=$("$PSIBASE" list --installed "${API[@]}" 2>&1); then
    echo "the chain's packages could not be listed: $(echo "$listed" | tail -4 | tr '\n' ' ')" >&2
    exit 1
fi
# (Here-strings, not pipes: with pipefail a reader that stops early would fail the writer.)
if grep -q '^Psi ' <<< "$listed"; then
    echo "Psi: installed already ($(grep -m1 '^Psi ' <<< "$listed"))"
else
    [ -f "$PACKAGES/Psi.psi" ] || { echo "no Psi.psi in $PACKAGES" >&2; exit 2; }
    echo "[$(transfer '{"trustee":"vserver","beneficiary":"psi","kind":31,"tag":"0"}' "$FUEL" "fuel for psi")]" | push "fuel for psi"
    echo "psi: given fuel"
    # (Absent on a chain Genesis did not boot, or where it was removed before: then there is nothing to remove.)
    if out=$(echo '[{"sender":"psi","service":"sites","method":"remove","data":{"path":"/token/terms.txt"}}]' | "$PSIBASE" push "${API[@]}" - 2>&1); then
        echo "psi: /token/terms.txt removed from its sites"
    else
        echo "psi: /token/terms.txt not removed ($(echo "$out" | tail -1 | cut -c1-160)): going on, the install says if it is in the way"
    fi
    if ! out=$("$PSIBASE" install "${API[@]}" --package-source "$PACKAGES" -y Psi 2>&1); then
        echo "Psi: not installed: $(echo "$out" | tail -4 | tr '\n' ' ')" >&2
        exit 1
    fi
    echo "Psi: installed"
fi

# 4. Started, once. (`start` says "psi has been started" where it was.)
NOW=$(date -u +%s)
ANCHOR=$(( (NOW / PERIOD + 1) * PERIOD ))
START="[{\"sender\":\"psi\",\"service\":\"psi\",\"method\":\"start\",\"data\":{\"token\":$TOKEN,\"anchor\":$ANCHOR,\"period\":$PERIOD,\"day\":$DAY,\"forSale\":$FOR_SALE,\"btcRate\":$BTC_RATE}}]"
if out=$(echo "$START" | "$PSIBASE" push "${API[@]}" - 2>&1); then
    echo "psi: started (a closing every $PERIOD s, the first at $(date -u -r "$ANCHOR" +%H:%M:%S 2>/dev/null || date -u -d "@$ANCHOR" +%H:%M:%S) UTC; a day of $DAY s)"
    # 5. The reserves, and 6. the producers' line.
    echo "[$(transfer '{"trustee":"psi","beneficiary":"psi","kind":0,"tag":"0"}' "$RESERVES" "reserves"),{\"sender\":\"prod\",\"service\":\"psi\",\"method\":\"count\",\"data\":{}}]" | push "the reserves"
    echo "psi: reserves given and counted"
    echo "[{\"sender\":\"psi\",\"service\":\"psi\",\"method\":\"setLine\",\"data\":{\"id\":0,\"to\":{\"trustee\":\"producers\",\"beneficiary\":\"producers\",\"kind\":0,\"tag\":\"0\"},\"rate\":$LINE_RATE}}]" | push "budget line 0"
    echo "psi: budget line 0 set (the producers)"
elif grep -q "psi has been started" <<< "$out"; then
    echo "psi: started already; its calendar, reserves and lines are left as they are"
else
    echo "psi: not started: $(echo "$out" | tail -4 | tr '\n' ' ')" >&2
    exit 1
fi

# btc, where a token is named. (`setBtc` says "btc has been set" where it was.)
if [ -n "${PSI_BTC:-}" ]; then
    if out=$(echo "[{\"sender\":\"psi\",\"service\":\"psi\",\"method\":\"setBtc\",\"data\":{\"token\":$PSI_BTC}}]" | "$PSIBASE" push "${API[@]}" - 2>&1); then
        echo "psi: token $PSI_BTC is btc"
    elif grep -q "btc has been set" <<< "$out"; then
        echo "psi: btc set already; left as it is"
    else
        echo "psi: btc not set: $(echo "$out" | tail -4 | tr '\n' ' ')" >&2
        exit 1
    fi
fi
