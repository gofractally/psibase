#!/usr/bin/env bash

# Writes a package index (index.json) to stdout: for each package its
# meta.json, its file, and two things computed from the file:
#   "ipfs":   the file's IPFS handle as text (`psibase files id`). This is
#             what NAMES the file: the record of an installed package holds
#             it, and a package is "changed" when it differs.
#   "sha256": the file's SHA-256, a cheap check of a download and nothing
#             else. No record holds it.
CMAKE_COMMAND="$1"
PSIBASE="$2"
DIR="$3"
shift 3

MYDIR=`mktemp -d`
pushd "$MYDIR" >/dev/null

first=1
echo -n '['
for package in "$@"; do
    if (( $first )); then
        first=0
    else
        echo -n ','
    fi
    file=${package}.psi
    "${CMAKE_COMMAND}" -E tar xf "${DIR}/${file}" --format=zip meta.json
    HASH=`"${CMAKE_COMMAND}" -E sha256sum "${DIR}/${file}" | head -c 64`
    HANDLE=`"${PSIBASE}" files id "${DIR}/${file}" | head -c 59`
    if [ ${#HANDLE} -ne 59 ]; then
        echo "make_package_index.sh: no IPFS handle for ${DIR}/${file}" >&2
        exit 1
    fi
    sed -E '$s/\}[[:space:]]*$/,/' meta.json
    echo -n "\"file\":\"${file}\",\"sha256\":\"${HASH}\",\"ipfs\":\"${HANDLE}\"}"
done
echo -n ']'

popd >/dev/null
rm -r "$MYDIR"
