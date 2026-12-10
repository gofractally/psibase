#!/bin/bash
# WHAT A TEST NETWORK CALLS ITSELF, SAYS OF ITSELF AND SHOWS: its name, its
# description and its logo, on one of the chains of two-chains.sh
# (gofractally/psibase#2448).
#
#   brand.sh <build-dir> <work-dir> <a|b> <name> [description] [logo-file]
#
# Each is an act of the chain's own account `branding`, which answers to
# the producer's key; the producer's account pays (the storage too). The
# name is an account name (at most 10 characters: a to z, 0 to 9). The
# description and the logo (a PNG, JPEG or WebP file of at most 32 KiB) go
# into the network's PROFILE DOCUMENT (Branding's PROFILE.md), which is
# stored in the chain's content store; the chain keeps the document's
# content id and emits it with the name, so that another chain can be
# shown a proof of which document it is.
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
# The profile document, as JSON text: the name as displayed, the
# description, and the icon by its content id. `setLogo` stores the image
# and proves nothing by itself: the document names it.
ICON=
if [ -n "$LOGO" ]; then
    act setLogo "{\"content\":\"$(xxd -p "$LOGO" | tr -d '\n')\"}"
    # The content id of one raw chunk, in text: `b`, then the base32 (lower
    # case, no padding) of 01 55 12 20 and the SHA-256 of the file.
    ICON=$(python3 - "$LOGO" <<'PY'
import base64, hashlib, sys
image = open(sys.argv[1], "rb").read()
print("b" + base64.b32encode(bytes([1, 0x55, 0x12, 0x20]) + hashlib.sha256(image).digest()).decode().lower().rstrip("="))
PY
)
fi
if [ -n "$DESCRIPTION" ] || [ -n "$ICON" ]; then
    DOCUMENT=$(python3 - "$NAME" "$DESCRIPTION" "$ICON" <<'PY'
import json, sys
name, description, icon = sys.argv[1:4]
document = {"name": name}
if description:
    document["description"] = description
if icon:
    document["icon"] = icon
print(json.dumps(document))
PY
)
    act setProfileJson "$(member text "$DOCUMENT")"
fi
curl -sS --unix-socket "$DIR/socket" "http://branding.$HOST/graphql" -H 'Content-Type: application/graphql' -d 'query { networkName networkProfile }'
echo
