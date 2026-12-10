#!/bin/bash
# WHAT A TEST NETWORK CALLS ITSELF, SAYS OF ITSELF AND SHOWS: its name, its
# description and its logo, on one of the chains of two-chains.sh
# (gofractally/psibase#2448).
#
#   brand.sh <build-dir> <work-dir> <a|b> <name> [description] [logo-file]
#
# Each is an act of the chain's own account `branding`, which answers to
# the producer's key; the producer's account pays. The name is an account
# name (at most 10 characters: a to z, 0 to 9); the description one line
# of at most 80 characters; the logo a PNG, JPEG or WebP file of at most
# 32 KiB. Each change emits the name event again, so that another chain
# can be shown a proof of all three.
set -euo pipefail
BUILD=$(cd "${1:?usage: brand.sh <build-dir> <work-dir> <a|b> <name> [description] [logo-file]}" && pwd -P)
WORK=${2:?usage: brand.sh <build-dir> <work-dir> <a|b> <name> [description] [logo-file]}
CHAIN=${3:?a or b}
NAME=${4:?the name of the network}
DESCRIPTION=${5:-}
LOGO=${6:-}
case $CHAIN in
    a) HOST=${HOST_A:-rlya.lvh.me} ;;
    b) HOST=${HOST_B:-rlyb.lvh.me} ;;
    *) echo "there is no chain $CHAIN: a or b" >&2; exit 2 ;;
esac
DIR=$WORK/$CHAIN
push() { # json
    (cd "$BUILD" && echo "$1" | "$BUILD/rust/release/psibase" push -a "http://$HOST/" --proxy "unix:$DIR/socket" --sign "$DIR/block.key" - 2>&1 | tail -2 | cut -c1-300)
}
FIRST='{"sender":"prod","service":"relay","method":"chainId","data":{}}'
act() { # method data-json
    push "[$FIRST,{\"sender\":\"branding\",\"service\":\"branding\",\"method\":\"$1\",\"data\":$2}]"
}
# One member of the data of an action, as JSON text: {"<member>": "<text>"}.
member() {
    python3 - "$1" "$2" <<'PY'
import json, sys
print(json.dumps({sys.argv[1]: sys.argv[2]}))
PY
}
act setNetworkName "$(member name "$NAME")"
if [ -n "$DESCRIPTION" ]; then
    act setDescription "$(member description "$DESCRIPTION")"
fi
if [ -n "$LOGO" ]; then
    case $LOGO in
        *.png) KIND=image/png ;;
        *.jpg|*.jpeg) KIND=image/jpeg ;;
        *.webp) KIND=image/webp ;;
        *) echo "a logo is a .png, .jpg or .webp file" >&2; exit 2 ;;
    esac
    act setLogo "{\"contentType\":\"$KIND\",\"content\":\"$(xxd -p "$LOGO" | tr -d '\n')\"}"
fi
curl -sS --unix-socket "$DIR/socket" "http://branding.$HOST/graphql" -H 'Content-Type: application/graphql' -d 'query { networkName networkDescription networkLogo }'
echo
