#!/bin/bash
# Ex/tests/upgrade.sh   the upgrade test alone (tests/src/upgrade.rs): a chain of STAGE 1's package, with
# markets, resting orders and pool members, is given this tree's package. It FAILS when the test did not run.
#
# STAGE 1's PACKAGE is not of this tree: a folder with `Ex.psi` and its `index.json`. The folder:
# $EX_STAGE1_PACKAGES, or this tree's build/stage1-fixture (not tracked).
#
# WHICH STAGE 1 (the coordinator's rule, 19 Dec): THE STAGE 1 THIS TREE HOLDS, that is the newest commit of
# stage 1's branch (claude/exchange) merged into this tree, built AT THIS TREE's psio PIN
# (cmake/PsibaseDependencies.cmake) WITH THIS TREE's TOOLS (build/env.sh). It is built again at every merge
# that brings a new stage 1 commit. A package of another pin does not play: its service does not number
# method names as this tree's tests do, and the test's first action is refused `unknown service action`
# (seen at the merge of 29c75c5890 with a package of the pin before).
# Today: ae4dfb06ca at the pin 5961571cc5; at the merge that brings stage 1's 5c7c2ddbbf it becomes that one.
#
# HOW IT IS BUILT (nothing fetched; one package build): a detached checkout of that commit under this tree's
# build/ (`git worktree add --detach <path> <commit>`), external/psio there at the pin from a local clone, an
# env file of its own that names this tree's tools and a target directory inside the checkout. Then, in its
# packages/user: the client plugin (wasm32-wasip1, `-p ex-client-plugin`) and the terminal view
# (wasm32-unknown-unknown, `-p ex-cli-view`) built with `cargo build -r --offline` and copied to
# Ex/client-plugin/dist/client/client-plugin.wasm and .../dist/cli/cli.wasm; a built page under Ex/ui/dist
# (a tree without the page's packages takes a copy of stage 1's built page: no part of the upgrade reads
# it); `cargo-psibase package --manifest-path Ex/Cargo.toml --target-dir <target> --psitest=<the tester>`. The package is
# <target>/wasm32-wasip1/release/packages/Ex.psi. (Stage 1's own site.sh is not run there while it names
# another tree's env file.) The file goes into a folder whose name says the commit and the pin
# (build/stage1-handoff/<commit>-psio-<pin>/) as Ex.psi, with its index.json as below, and the checkout is
# removed with `git worktree remove`.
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
