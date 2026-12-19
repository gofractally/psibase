#!/bin/bash
# Ex/tests/upgrade.sh   the upgrade test alone (tests/src/upgrade.rs): a chain of STAGE 1's package, with
# markets, resting orders and pool members, is given this tree's package. It FAILS when the test did not run.
#
# STAGE 1's PACKAGE is not of this tree: a folder with `Ex.psi` and its `index.json` as cargo-psibase built
# them at the commit before stage 2 (03d5b4f492: `tests/run.sh` there, then the two files from
# build/packages/user/target/wasm32-wasip1/release/packages/). The folder: $EX_STAGE1_PACKAGES, or this
# tree's build/stage1-fixture (not tracked).
# A package FILE handed over without its index: copy it into a folder of its own as Ex.psi and write the
# index.json beside it, a list of one entry: the fields of the file's own meta.json, then "file": "Ex.psi",
# "sha256" (of the file, in hex) and "ipfs" (what `psibase files id Ex.psi` prints first).
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd) || exit 2
TREE=$(cd "$HERE/../../../.." && pwd) || exit 2
: "${EX_STAGE1_PACKAGES:=$TREE/build/stage1-fixture}"
export EX_STAGE1_PACKAGES
if [ ! -f "$EX_STAGE1_PACKAGES/Ex.psi" ] || [ ! -f "$EX_STAGE1_PACKAGES/index.json" ]; then
  echo "upgrade: NOT RUN, no Ex.psi with its index.json in $EX_STAGE1_PACKAGES"
  exit 2
fi
OUT=$(bash "$HERE/run.sh" upgrade:: 2>&1)
RC=$?
echo "$OUT"
[ $RC -eq 0 ] || exit $RC
if ! echo "$OUT" | grep -q "^upgrade: RUN"; then
  echo "upgrade: the test passed WITHOUT RUNNING"
  exit 1
fi
