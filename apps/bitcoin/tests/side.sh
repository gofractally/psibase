#!/bin/bash
# One step of the walk's Bitcoin side or of the bridge's open actions,
# asked for by browser.mjs between looks at the page (lib.sh says what is
# a test here). Each prints one line of JSON.
#
#   side.sh height                  the simulated chain's height
#   side.sh mine [RAWTX]            one block, holding RAWTX if given, brought to the relay: {"id","height"}
#   side.sh quiet [RAWTX]           the same block, brought to the relay by NOBODY: {"id","height"}
#   side.sh deposit RAWTX BLOCK VOUT   the publisher proves RAWTX's output VOUT is in BLOCK
#   side.sh batch                   anyone makes the batch due and asks two providers to sign: {"batch"}
#   side.sh gather                  the providers' daemons sign; their signatures are gathered: {"raw","inputs"}
#   side.sh complete RAWTX BLOCK    the publisher proves the batch's transaction is in BLOCK
set -uo pipefail
. "$(dirname "$0")/lib.sh"
case "${1:-}" in
height) echo "{\"height\":$(height)}" ;;
mine)
    if [ -n "${2:-}" ]; then
        $BTC proof "$($BTC txid "$2")" > "$W/proof.json" || exit 1
        block=$(mined "$(field root < "$W/proof.json")") || exit 1
    else
        block=$(mined) || exit 1
    fi
    echo "{\"id\":\"$(echo "$block" | field id)\",\"height\":$(height)}"
    ;;
quiet)
    if [ -n "${2:-}" ]; then
        $BTC proof "$($BTC txid "$2")" > "$W/proof.json" || exit 1
        block=$(mined_quietly "$(field root < "$W/proof.json")") || exit 1
    else
        block=$(mined_quietly) || exit 1
    fi
    echo "{\"id\":\"$(echo "$block" | field id)\",\"height\":$(height)}"
    ;;
deposit)
    $BTC proof "$($BTC txid "$2")" > "$W/proof.json" || exit 1
    push "[{\"sender\":\"publisher\",\"service\":\"btc\",\"method\":\"deposit\",\"data\":{\"raw\":\"$2\",\"block\":\"$3\",\"siblings\":$(siblings "$W/proof.json"),\"position\":1,\"vout\":$4}}]" >&2 || exit 1
    echo '{"ok":true}'
    ;;
batch)
    BATCH=$(answer publisher btc makeBatch '{}') || exit 1
    echo "$BATCH" > "$W/batch"
    for s in 0 1; do
        push "[{\"sender\":\"publisher\",\"service\":\"btc\",\"method\":\"requestSigs\",\"data\":{\"batch\":$BATCH,\"rev\":0,\"signer\":$s,\"max_requests\":16}}]" >&2 || exit 1
    done
    echo "{\"batch\":$BATCH}"
    ;;
gather)
    BATCH=$(cat "$W/batch")
    gathered() { local s; for s in 0 1; do push "[{\"sender\":\"publisher\",\"service\":\"btc\",\"method\":\"gather\",\"data\":{\"batch\":$BATCH,\"rev\":0,\"signer\":$s}}]" >&2 || return 1; done; }
    until_true 20 gathered >&2 || exit 1
    # The signed transaction, and what it spends as the bridge's plan says it (each coin's value).
    answer publisher btc findRevision "{\"batch\":$BATCH,\"rev\":0}" | python3 -c 'import json,sys
r = json.load(sys.stdin)
assert r["raw"], "the revision has no signed transaction"
print(json.dumps({"raw": r["raw"], "inputs": [{"txid": i["txid"], "vout": i["vout"], "value": i["value"]} for i in json.loads(r["plan"])["inputs"]]}))' || exit 1
    ;;
complete)
    $BTC proof "$($BTC txid "$2")" > "$W/proof.json" || exit 1
    push "[{\"sender\":\"publisher\",\"service\":\"btc\",\"method\":\"complete\",\"data\":{\"raw\":\"$2\",\"block\":\"$3\",\"siblings\":$(siblings "$W/proof.json"),\"position\":1}}]" >&2 || exit 1
    echo '{"ok":true}'
    ;;
*) echo "side.sh: unknown step '${1:-}'" >&2; exit 2 ;;
esac
