#!/bin/bash
# Linux (x86-64) drift check of psibase bytemaster/head on psiber.net.
#
#   ~/claude-linux-drift/check-head.sh            fetch head, build, test, summarise
#   ~/claude-linux-drift/check-head.sh --no-fetch  the commit already checked out
#   SKIP_RUST_NODE=1 ...                           leave out group (c), which takes hours
#
# Run it detached:  nohup ~/claude-linux-drift/check-head.sh > /dev/null 2>&1 &
# Result:           ~/claude-linux-drift/summary-latest.txt  (logs/<run>/ has the full logs)
#
# Rules it keeps (shared machine with a live psinode on 127.0.0.1:8080):
#  - writes only under ~/claude-linux-drift; no sudo; nothing is pushed
#  - nice, ninja -j8, CARGO_BUILD_JOBS=4, ctest -j3 for in-process tests and
#    -j1 for the tests that start nodes
#  - starts nothing on a fixed TCP port: the node tests use UNIX sockets in
#    temporary directories and ports the kernel assigns (bind to port 0)
#  - signals no process; processes of this build tree that outlive the run
#    are listed in the summary, not killed
#  - one instance at a time (flock)
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo "check-head.sh is already running (lock $W/.check-head.lock)" >&2; exit 2; }
. "$W/env.sh"
BRANCH=bytemaster/head
FETCH=1; [ "${1:-}" = "--no-fetch" ] && FETCH=0
RUN=$(date -u +%Y%m%d-%H%M%S)
R=$L/$RUN; mkdir -p "$R"
S=$R/summary.txt
T0=$(date +%s)
say() { echo "$@" | tee -a "$S"; }
elapsed() { local s=$(( $(date +%s) - $1 )); printf '%dh%02dm' $((s/3600)) $((s%3600/60)); }

# The live node must be there before and after, untouched.
live_before=$(ps -eo pid,args | grep "[p]sinode" | grep -F -- '--listen http://127.0.0.1:8080' | awk '{print $1}' | head -1)

cd "$SRC" || exit 1
if [ $FETCH = 1 ]; then
    git fetch origin "$BRANCH" > "$R/fetch.log" 2>&1 || { say "FETCH FAILED (see $R/fetch.log)"; exit 1; }
    # Local Linux fixes, if any, are the commits of claude/linux-drift that
    # are not on head; they are carried over the new head by cherry-pick.
    fixes=""
    if git rev-parse -q --verify claude/linux-drift > /dev/null; then
        fixes=$(git rev-list --reverse --no-merges origin/$BRANCH..claude/linux-drift 2>/dev/null)
    fi
    if [ -n "$fixes" ]; then
        git checkout -q -f -B claude/linux-drift-next origin/$BRANCH >> "$R/fetch.log" 2>&1
        for c in $fixes; do
            if ! git cherry-pick "$c" >> "$R/fetch.log" 2>&1; then
                git cherry-pick --abort >> "$R/fetch.log" 2>&1
                say "local fix $(git log -1 --format='%h %s' "$c") does not apply to the new head (already fixed there, or conflicts): dropped for this run"
            fi
        done
        git branch -q -f claude/linux-drift claude/linux-drift-next && git checkout -q claude/linux-drift && git branch -q -D claude/linux-drift-next
    else
        git checkout -q -f --detach origin/$BRANCH >> "$R/fetch.log" 2>&1
    fi
    git submodule update --init --recursive >> "$R/fetch.log" 2>&1 || say "SUBMODULE UPDATE FAILED (see $R/fetch.log)"
fi
HEADC=$(git rev-parse origin/$BRANCH 2>/dev/null)
BUILT=$(git rev-parse HEAD)
say "psibase Linux drift check   run $RUN   host $(hostname) $(uname -m) $(. /etc/os-release; echo $PRETTY_NAME)"
say "origin/$BRANCH: $HEADC"
say "commit built:           $BUILT  $(git log -1 --format='%cs %s' | cut -c1-90)"
if [ "$HEADC" != "$BUILT" ]; then
    say "local fixes on top of head (branch claude/linux-drift):"
    git log --format='  %h %s' "$HEADC..$BUILT" | tee -a "$S"
fi
say "toolchain: $(clang++-20 --version | head -1), $(rustc --version), $(cmake --version | head -1), ninja $(ninja --version), node $(node --version), $(wasm-opt --version)"
say ""

# ---- build -----------------------------------------------------------------
TB=$(date +%s)
( configure ) > "$R/configure.log" 2>&1; cfg=$?
if [ $cfg != 0 ]; then
    say "CONFIGURE FAILED (see $R/configure.log)"; tail -20 "$R/configure.log" >> "$S"
    cp "$S" "$W/summary-latest.txt"; exit 1
fi
nice ninja -C "$B" -j$JOBS -k 0 > "$R/build.log" 2>&1; nb=$?
nfail=$(grep -c '^FAILED: ' "$R/build.log")
if [ $nb = 0 ]; then
    say "BUILD: clean ($(elapsed $TB))"
else
    say "BUILD: FAILED, $nfail failed step(s) ($(elapsed $TB)); log $R/build.log"
    grep '^FAILED: ' "$R/build.log" | cut -c1-200 | sed 's/^/  /' | tee -a "$S"
    grep -E '(error:|error\[E[0-9]+\]|undefined reference|ld(\.lld)?: error)' "$R/build.log" | sort | uniq -c | sort -rn | head -40 | cut -c1-240 | sed 's/^/  /' | tee -a "$S"
fi
say ""
if [ $nb != 0 ] && [ "${TEST_ANYWAY:-0}" != 1 ]; then
    say "TESTS: not run, the build failed (TEST_ANYWAY=1 runs them on what was built)"
    cp "$S" "$W/summary-latest.txt"; exit 1
fi

# ---- tests -----------------------------------------------------------------
KNOWN=$W/known-failures.txt
known() { grep -v '^ *#' "$KNOWN" 2>/dev/null | awk '{print $1}' | grep -qxF "$1"; }
# Tests the tree itself labels unstable (they may fail; rust/CMakeLists.txt says why)
UNSTABLE=$(cd "$B" && ctest -N -L unstable | sed -nE 's/^ *Test +#[0-9]+: ([^ ]+).*/\1/p')
unstable() { echo "$UNSTABLE" | grep -qxF "$1"; }
bad=0
group() { # name, parallelism, ctest selection...
    local name=$1 j=$2; shift 2
    local log=$R/ctest-$name.log t=$(date +%s)
    ( cd "$B" && nice ctest -j"$j" --timeout 1800 --output-on-failure "$@" ) > "$log" 2>&1
    local line; line=$(grep -E 'tests passed, [0-9]+ tests failed out of [0-9]+' "$log" | tail -1)
    if [ -z "$line" ]; then
        say "TESTS $name: no result line (ctest did not finish? see $log)"; bad=1; return
    fi
    local total failed; total=$(echo "$line" | sed -E 's/.*out of ([0-9]+).*/\1/'); failed=$(echo "$line" | sed -E 's/.*, ([0-9]+) tests failed.*/\1/')
    say "TESTS $name: $((total - failed)) passed, $failed failed, of $total ($(elapsed $t)); log $log"
    # "	 12 - name (Failed)" lines after "The following tests FAILED:"
    sed -n '/The following tests FAILED:/,$p' "$log" | sed -nE 's/^[[:space:]]*[0-9]+ - ([^ ]+) \(([^)]*)\).*/\1 \2/p' | while read -r tname why; do
        if known "$tname"; then echo "  known     $tname ($why)"; elif unstable "$tname"; then echo "  unstable  $tname ($why; labelled unstable in the tree)"; else echo "  NEW       $tname ($why)"; fi
    done | tee -a "$S" > "$R/failed-$name.txt"
    grep -q '^  NEW' "$R/failed-$name.txt" && bad=1
}
group a-in-process 3 -E 'psinode_test|rust-node'
group b-psinode    1 -R 'psinode_test'
if [ "${SKIP_RUST_NODE:-0}" = 1 ]; then say "TESTS c-rust-node: skipped (SKIP_RUST_NODE=1)"; else group c-rust-node 1 -R 'rust-node'; fi
say ""
say "known failures are listed in $KNOWN; NEW means not listed there"

# ---- afterwards --------------------------------------------------------------
psall=$(ps -eo pid,args)
left=$(echo "$psall" | grep -E -- "$B/|$W/tmp/" | grep -v "check-head" | cut -c1-160)
[ -n "$left" ] && { say ""; say "processes of this build tree still running (not killed; stop them by PID):"; echo "$left" | sed 's/^/  /' | tee -a "$S"; }
live_after=$(ps -eo pid,args | grep "[p]sinode" | grep -F -- '--listen http://127.0.0.1:8080' | awk '{print $1}' | head -1)
if [ "$live_before" = "$live_after" ]; then say "live node on 127.0.0.1:8080: pid ${live_after:-none}, same before and after"; else say "WARNING: live node pid changed during the run: before '${live_before}', after '${live_after}'"; fi
say "total time $(elapsed $T0)"
if [ $bad = 0 ] && [ $nb = 0 ]; then say "RESULT: OK (no failure outside known-failures.txt)"; else say "RESULT: DRIFT (see NEW lines above)"; fi
cp "$S" "$W/summary-latest.txt"
exit $bad
