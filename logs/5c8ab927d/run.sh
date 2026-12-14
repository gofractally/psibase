#!/bin/bash
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"; flock -n 9 || exit 2
. "$W/env.sh"; R=$L/5c8ab927d
st() { echo "$@" >> "$R/status.txt"; }
st "commit $(git -C $SRC rev-parse HEAD)"
T=$(date +%s); nice ninja -C "$B" -j8 > "$R/build.log" 2>&1; st "ninja exit $?, $(( $(date +%s) - T ))s"
T=$(date +%s); ( cd "$B" && nice ctest -j1 --timeout 1800 -V -R "^rs-test-Tokens$" ) > "$R/ctest-tokens.log" 2>&1; st "ctest rs-test-Tokens exit $?, $(( $(date +%s) - T ))s"
T=$(date +%s); ( cd "$B" && nice ctest -j3 --timeout 1800 --output-on-failure -R "^(rs-test-Exchange|rs-test-VirtualServer)$" ) > "$R/ctest-others.log" 2>&1; st "ctest Exchange+VirtualServer exit $?, $(( $(date +%s) - T ))s"
T=$(date +%s); ( cd "$SRC/packages/user" && nice cargo test --locked --manifest-path Tokens/core/Cargo.toml --target-dir "$W/tmp/tokens-core-target" ) > "$R/tokens-core.log" 2>&1; st "cargo test tokens-core exit $?, $(( $(date +%s) - T ))s"
T=$(date +%s.%N); nice ninja -C "$B" -j8 > "$R/nochange.log" 2>&1; st "nochange ninja exit $?, $(echo "$(date +%s.%N) - $T" | bc)s"
st END
