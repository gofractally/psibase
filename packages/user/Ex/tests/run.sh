#!/bin/bash
# Ex/tests/run.sh [test name filter]   builds the package Ex and runs its chain tests in psitest.
# Tools and packages: build/env.sh of the tree this script is in (a snapshot; no cmake build). psitest
# keeps its chains in memory: no database is left on disk. The whole output goes to that tree's
# build/runs/ex-tests.log; this prints the errors of the Ex crates and the tests' own lines.
# The package carries the app's site (the page, the client plugin, the terminal view): ../site.sh builds what
# changed of it first, and a failure there stops the run.
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd) || exit 2
TREE=$(cd "$HERE/../../../.." && pwd) || exit 2
bash "$HERE/../site.sh" || exit 2
source "$TREE/build/env.sh" || exit 2
mkdir -p "$TREE/build/runs" || exit 2
# The upgrade test (tests/src/upgrade.rs) plays on a chain of STAGE 1's package: the folder
# $EX_STAGE1_PACKAGES, or this tree's build/stage1-fixture when it is there (see tests/upgrade.sh).
# Without one the test says "upgrade: NOT RUN" and passes; tests/upgrade.sh is the run that fails then.
if [ -z "$EX_STAGE1_PACKAGES" ] && [ -f "$TREE/build/stage1-fixture/Ex.psi" ]; then
  export EX_STAGE1_PACKAGES="$TREE/build/stage1-fixture"
fi
LOG=$TREE/build/runs/ex-tests.log
cd $EX_TREE/packages/user || exit 2
NO_COLOR=1 CARGO_TERM_COLOR=never $EX_CARGO_PSIBASE test --manifest-path Ex/service/Cargo.toml --target-dir $EX_TARGET --psitest=$EX_PSITEST "$@" > $LOG 2>&1
RC=$?
sed $'s/\x1b\\[[0-9;]*m//g' $LOG | /usr/bin/awk '
  /^(error|warning)/ { keep = 0; head = $0; next }
  /^ *--> Ex\// { keep = 1; print head }
  keep { print }
  /^test |^running |^test result|panicked|^vector|^vectors of|^FAULT|^MEASURE|^upgrade:|Failed running|^thread|^  left|^ right|assertion/ { if (!keep) print }
' | cut -c1-600 | tail -${EX_TAIL:-80}
echo "exit $RC"
exit $RC
