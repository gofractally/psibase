#!/bin/bash
# publish.sh <api url> <folder made by pack.mjs> [--sign <key file>]
#
# PUBLISHES THE DESKTOP APP'S DOWNLOADS TO THE NETWORK'S FILES (README, decision 41): the folder becomes
# `downloads` in the files of the account `home`, the dock's own, where the dock's pages read the list
# (`ipfs.<network>/@home/downloads/downloads.pjson`) and where each archive is downloaded from. It is the tree's own
# uploader, `psibase files upload`: a file is stored in chunks of 1 MiB, two a transaction, and only what the chain
# does not have is sent, so it can be run again and a second run sends nothing.
#
# WHY `home`: the pages that offer the downloads are Home's, so the list is at a fixed place in the offering app's
# own files and no second account has to exist or be named. The account pays for the storage: on a network that
# bills, give it fuel first. An app's account answers to the producers: on a chain whose producer has a block key
# give it with --sign; on an unkeyed scratch chain give none.
#
#   publish.sh http://psibase.localhost:8180/ ~/downloads --sign ~/keys/block.key
#
# PSIBASE: the psibase command-line tool (default: the one on PATH).
set -euo pipefail
API=${1:?usage: publish.sh <api url> <folder> [--sign <key file>]}
DIR=${2:?usage: publish.sh <api url> <folder> [--sign <key file>]}
shift 2
SIGN=()
if [ "${1:-}" = "--sign" ]; then SIGN=(--sign "${2:?--sign needs a key file}"); fi
PSIBASE=${PSIBASE:-psibase}
[ -f "$DIR/downloads.pjson" ] || { echo "$DIR has no downloads.pjson: make the folder with pack.mjs" >&2; exit 2; }
DIR=$(cd "$DIR" && pwd -P)
"$PSIBASE" files upload -a "$API" ${SIGN[@]+"${SIGN[@]}"} -S home --to /downloads "$DIR"
"$PSIBASE" files ls -a "$API" -S home /downloads
