#!/bin/bash
# The timed page loads of the wallet comparison: the old wallet (the Homepage
# app's /tokens page), the tokens2 wallet and its History page, and the home
# page, as the account seed-wallet.mjs made, on a running chain.
#
#   run-wallet-comparison.sh <commit> [seed.json] [target]
#
# Four runs of page-load.mjs, 5 cold and 5 warm loads per page each:
#   d150            +150 ms per request  (the profile of the committed baseline in results/)
#   d40             +40 ms per request
#   d0              no delay added (also records what tokens.<root>/ serves)
#   d40-prepared-empty   +40 ms, cold contexts start with an EMPTY prepared-plugin cache
# Each run waits until the 1-minute load average is under 3 and records it.
# Nothing else heavy should run on the machine meanwhile.
set -euo pipefail
cd "$(dirname "$0")"
COMMIT=${1:?usage: run-wallet-comparison.sh <commit> [seed.json] [target]}
SEED=${2:-/tmp/page-load-seed-8563/seed.json}
TARGET=${3:-https://psibase.localhost:8563}
USER_NAME=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['user'])" "$SEED")
KEY=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['keyFile'])" "$SEED")
PAGES=home,wallet,wallet-activity,tokens2,tokens2-history
run() { # tag, pages, extra options...
    local tag=$1 pages=$2; shift 2
    echo "== $tag: $(uptime)" >&2
    node page-load.mjs --target "$TARGET" --commit "$COMMIT" --account "$USER_NAME" --key-file "$KEY" \
        --pages "$pages" --repeats 5 --tag "wallets-$tag" "$@" > /dev/null
}
run d150 $PAGES --delay 150
run d40 $PAGES --delay 40
run d0 $PAGES,tokens-root --delay 0
run d40-prepared-empty $PAGES --delay 40 --prepared empty
echo "== done: $(uptime)" >&2
