#!/bin/bash
cd $HOME/claude-linux-drift/dbg
for t in combined bft cft record; do ./run-asan.sh build-asan all-asan-$t.log "[$t]" -d yes; done
echo done > logs/all-asan-done
