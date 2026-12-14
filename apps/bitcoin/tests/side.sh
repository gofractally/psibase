#!/bin/bash
# One step of the walk's Bitcoin side or of the bridge's open actions,
# asked for by browser.mjs between looks at the page (lib.sh says what is
# a test here). Each prints one line of JSON.
#
#   side.sh height                  the simulated chain's height
#   side.sh mine [RAWTX]            one block, holding RAWTX if given, brought to the relay: {"id","height"}
#   side.sh deposit RAWTX BLOCK VOUT   the publisher proves RAWTX's output VOUT is in BLOCK
#   side.sh batch                   anyone makes the batch due and asks two providers to sign: {"batch"}
#   side.sh gather                  the providers' daemons sign; their signatures are gathered: {"raw"}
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
deposit)
    $BTC proof "$($BTC txid "$2")" > "$W/proof.json" || exit 1
    push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"deposit\",\"data\":{\"raw\":\"$2\",\"block\":\"$3\",\"siblings\":$(siblings "$W/proof.json"),\"position\":1,\"vout\":$4}}]" >&2 || exit 1
    echo '{"ok":true}'
    ;;
batch)
    BATCH=$(answer publisher btcbridge makeBatch '{}') || exit 1
    echo "$BATCH" > "$W/batch"
    for s in 0 1; do
        push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"requestSigs\",\"data\":{\"batch\":$BATCH,\"rev\":0,\"signer\":$s,\"max_requests\":16}}]" >&2 || exit 1
    done
    echo "{\"batch\":$BATCH}"
    ;;
gather)
    BATCH=$(cat "$W/batch")
    gathered() { local s; for s in 0 1; do push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"gather\",\"data\":{\"batch\":$BATCH,\"rev\":0,\"signer\":$s}}]" >&2 || return 1; done; }
    until_true 20 gathered >&2 || exit 1
    RAW=$(answer publisher btcbridge findRevision "{\"batch\":$BATCH,\"rev\":0}" | field raw) || exit 1
    echo "{\"raw\":\"$RAW\"}"
    ;;
complete)
    $BTC proof "$($BTC txid "$2")" > "$W/proof.json" || exit 1
    push "[{\"sender\":\"publisher\",\"service\":\"btcbridge\",\"method\":\"complete\",\"data\":{\"raw\":\"$2\",\"block\":\"$3\",\"siblings\":$(siblings "$W/proof.json"),\"position\":1}}]" >&2 || exit 1
    echo '{"ok":true}'
    ;;
*) echo "side.sh: unknown step '${1:-}'" >&2; exit 2 ;;
esac
