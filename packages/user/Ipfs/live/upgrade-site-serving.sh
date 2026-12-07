#!/bin/bash
# Brings a RUNNING chain that has the Ipfs package of before site serving to
# the packages that serve an account's website from its `site` folder
# (SITES.md): Ipfs, CommonApi and HttpServer are installed again from
# <build-dir>, in that order (the file store's query service first, so that
# the http service finds `serveSite` when it starts asking for it). The
# node is not stopped; nothing but these three packages is touched.
#
#   upgrade-site-serving.sh <build-dir> <chain-dir>      (PSIBASE_HOST)
#
# Over the node's own socket (<chain-dir>/socket), as the chain's boot
# installed them. Stops at the first package that does not install.
set -euo pipefail
BUILD=${1:?usage: upgrade-site-serving.sh <build-dir> <chain-dir>}; DIR=${2:?chain dir}
HOST=${PSIBASE_HOST:?PSIBASE_HOST}
PKG=$BUILD/share/psibase/packages
[ -S "$DIR/socket" ] || { echo "no socket at $DIR/socket: is the node running?" >&2; exit 3; }
for name in Ipfs CommonApi HttpServer; do
    [ -f "$PKG/$name.psi" ] || { echo "no $PKG/$name.psi" >&2; exit 3; }
done
for name in Ipfs CommonApi HttpServer; do
    echo "installing $name again ($(shasum -a 256 "$PKG/$name.psi" | cut -c1-12))"
    "$BUILD/rust/release/psibase" install -a "http://$HOST/" --proxy "unix:$DIR/socket" --package-source "$PKG" --reinstall -y "$PKG/$name.psi" \
        || { echo "installing $name failed: nothing after it was installed" >&2; exit 1; }
done
echo "done: Ipfs, CommonApi, HttpServer"
