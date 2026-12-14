#!/bin/bash
# usage: build.sh <builddir-name> <target...>
W=$HOME/claude-linux-drift
. $W/env.sh
export TMPDIR=$W/dbg/tmp
B=$W/dbg/$1; shift
T0=$(date +%s)
nice ninja -C $B -j8 "$@" > $W/dbg/logs/build-$(basename $B).log 2>&1
echo "exit $? after $(( $(date +%s) - T0 ))s" >> $W/dbg/logs/build-$(basename $B).log
