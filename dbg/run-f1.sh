#!/bin/bash
# localise failure 1 with the release binary of the existing build (read-only use)
cd $HOME/claude-linux-drift/build
export TMPDIR=$HOME/claude-linux-drift/dbg/tmp
L=$HOME/claude-linux-drift/dbg/logs
T=./native/libraries/net/test/test_consensus
( nice $T "[combined]" -d yes -r xml > $L/f1-all-xml.log 2>&1; echo "exit $?" >> $L/f1-all-xml.log ) &
for n in "joint consensus" "joint consensus crash" "fork at commit consensus change" "confirms are dropped after the retention, except those a change rests on" "a pending change replaced by a change of the verify services"; do
  f=$L/f1-alone-$(echo "$n" | tr -c "a-zA-Z0-9\n" _ | cut -c1-40).log
  nice $T "$n" -d yes > $f 2>&1; echo "exit $?" >> $f
done
wait
echo done > $L/f1-done
