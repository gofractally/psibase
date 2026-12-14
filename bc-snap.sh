#!/bin/bash
# sha256 snapshot of packages and wasm under the build dir. Usage: bc-snap.sh <name>
. $HOME/claude-linux-drift/env.sh
R=$L/build-cache
cd "$B" || exit 1
find share/psibase/packages -name '*.psi' -type f | sort | xargs -d '\n' sha256sum > "$R/$1-psi.txt"
find share/psibase/packages -name '*.psi' -type f -printf '%s %p\n' | sort -k2 > "$R/$1-psi-sizes.txt"
find . -name '*.wasm' -type f | sort | xargs -d '\n' sha256sum > "$R/$1-wasm.txt"
find . -name '*.wasm' -type f -printf '%s %p\n' | sort -k2 > "$R/$1-wasm-sizes.txt"
