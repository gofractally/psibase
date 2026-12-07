#!/bin/bash
# Brings a RUNNING chain to the packages that show a file at its own address
# on the Files app (gofractally/psibase#2442): Ipfs (how a file is sent on
# the Files app's origin; the Files page for an address that names nothing)
# and CommonApi (the entering page says so when what it led to was a
# download). They are installed again from <build-dir>; the node is not
# stopped; nothing but these two packages is touched. Either may be
# installed without the other.
#
#   upgrade-file-links.sh <build-dir> <chain-dir>      (PSIBASE_HOST)
#
# Over the node's own socket (<chain-dir>/socket), as the chain's boot
# installed them. Stops at the first package that does not install.
set -euo pipefail
BUILD=${1:?usage: upgrade-file-links.sh <build-dir> <chain-dir>}; DIR=${2:?chain dir}
HOST=${PSIBASE_HOST:?PSIBASE_HOST}
PKG=$BUILD/share/psibase/packages
[ -S "$DIR/socket" ] || { echo "no socket at $DIR/socket: is the node running?" >&2; exit 3; }
for name in Ipfs CommonApi; do
    [ -f "$PKG/$name.psi" ] || { echo "no $PKG/$name.psi" >&2; exit 3; }
done
for name in Ipfs CommonApi; do
    echo "installing $name again ($(shasum -a 256 "$PKG/$name.psi" | cut -c1-12))"
    "$BUILD/rust/release/psibase" install -a "http://$HOST/" --proxy "unix:$DIR/socket" --package-source "$PKG" --reinstall -y "$PKG/$name.psi" \
        || { echo "installing $name failed: nothing after it was installed" >&2; exit 1; }
done
echo "done: Ipfs, CommonApi"
