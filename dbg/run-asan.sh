#!/bin/bash
# usage: run-asan.sh <builddir> <logname> <catch args...>   (cwd = existing build tree, read-only use of its wasm files)
W=$HOME/claude-linux-drift
B=$1; LOG=$W/dbg/logs/$2; shift 2
cd $W/build
export TMPDIR=$W/dbg/tmp
export ASAN_OPTIONS=detect_leaks=0:abort_on_error=0:halt_on_error=1:handle_segv=1:allow_user_segv_handler=1:symbolize=1
export UBSAN_OPTIONS=print_stacktrace=1:halt_on_error=0
export ASAN_SYMBOLIZER_PATH=/usr/bin/llvm-symbolizer-20
nice $W/dbg/$B/native/libraries/net/test/test_consensus "$@" > $LOG 2>&1
echo "exit $?" >> $LOG
