#!/bin/bash
set -e
W=$HOME/claude-linux-drift
cd $W/dbg/src/external
for d in Catch2 eos-vm rapidjson; do rmdir $d 2>/dev/null || true; mkdir -p $d; (cd $W/psibase/external/$d && tar cf - --exclude=.git .) | (cd $d && tar xf -); done
for d in psio psitri ucc psizam; do [ -e $d ] || cp -a $W/psibase/external/$d $d; done
ls -la
