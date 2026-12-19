#!/bin/bash
# Ex/tests/run.sh [test name filter]   builds the package Ex and runs its chain tests in psitest.
# Tools and packages: wt-ex/build/env.sh (a snapshot; no cmake build). psitest keeps its chains in
# memory: no database is left on disk. The whole output goes to build/runs/ex-tests.log; this prints
# the errors of the Ex crates and the tests' own lines.
# The package carries the app's site (the page, the client plugin, the terminal view): ../site.sh builds what
# changed of it first, and a failure there stops the run.
bash /Users/dlarimer/agents/app/wt-ex/packages/user/Ex/site.sh || exit 2
source /Users/dlarimer/agents/app/wt-ex/build/env.sh
LOG=/Users/dlarimer/agents/app/wt-ex/build/runs/ex-tests.log
cd $EX_TREE/packages/user || exit 2
NO_COLOR=1 CARGO_TERM_COLOR=never $EX_CARGO_PSIBASE test --manifest-path Ex/service/Cargo.toml --target-dir $EX_TARGET --psitest=$EX_PSITEST "$@" > $LOG 2>&1
RC=$?
sed $'s/\x1b\\[[0-9;]*m//g' $LOG | /usr/bin/awk '
  /^(error|warning)/ { keep = 0; head = $0; next }
  /^ *--> Ex\// { keep = 1; print head }
  keep { print }
  /^test |^running |^test result|panicked|^vector|^vectors of|^FAULT|^MEASURE|Failed running|^thread|^  left|^ right|assertion/ { if (!keep) print }
' | cut -c1-600 | tail -${EX_TAIL:-80}
echo "exit $RC"
exit $RC
