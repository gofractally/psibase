#!/bin/bash
# build-cache-pin step 6: second build dir with shared wasm deps dir and wasm-opt cache; targets psitest and wasm.
set -u
W=$HOME/claude-linux-drift
exec 9> "$W/.check-head.lock"
flock -n 9 || { echo locked >&2; exit 2; }
sed "s|^B=\$W/build\$|B=\$W/build-cache2|" "$W/env.sh" > "$W/tmp/env-cache2.sh"
. "$W/tmp/env-cache2.sh"
[ "$B" = "$W/build-cache2" ] || { echo "B not set" >&2; exit 3; }
R=$L/build-cache; rm -f "$R/step6.done"
mkdir -p "$W/caches/wasm-deps" "$W/caches/wasm-opt"
export PSIBASE_WASM_OPT_CACHE=$W/caches/wasm-opt
cd "$SRC" || exit 1
T=$(date +%s)
( set -x; cmake -S $SRC -B $B -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_DEBUG_WASM=OFF \
    -DCMAKE_C_COMPILER=/usr/bin/clang-20 -DCMAKE_CXX_COMPILER=/usr/bin/clang++-20 \
    -DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache \
    -DPython_EXECUTABLE=$M/test-python/bin/python -DPython3_EXECUTABLE=$M/test-python/bin/python \
    -DLIBSOFTHSM2=$M/softhsm2/root/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so \
    -DOPENSSL_ROOT_DIR=$HOME/local-deps/usr \
    -DOPENSSL_CRYPTO_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libcrypto.so \
    -DOPENSSL_SSL_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libssl.so \
    -DPSIBASE_NODE=$NODE_BIN/node \
    -DPSIBASE_WASM_DEPS_DIR=$W/caches/wasm-deps ) > "$R/step6-configure.log" 2>&1; cfg=$?
echo "configure exit $cfg, $(( $(date +%s) - T ))s" > "$R/step6.status"
if [ $cfg = 0 ]; then
  T=$(date +%s)
  nice ninja -C "$B" -j$JOBS -k 0 psitest wasm > "$R/step6-build.log" 2>&1; nb=$?
  echo "ninja psitest wasm exit $nb, $(( $(date +%s) - T ))s" >> "$R/step6.status"
fi
echo done > "$R/step6.done"
