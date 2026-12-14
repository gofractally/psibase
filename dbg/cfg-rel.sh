#!/bin/bash
# same flags as env.sh configure(), own source and build tree, psitri taken from the patched copy
W=$HOME/claude-linux-drift
. $W/env.sh
export TMPDIR=$W/dbg/tmp
cmake -S $W/dbg/src -B $W/dbg/build-rel -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_DEBUG_WASM=OFF \
    -DWASI_SDK_PREFIX=$WASI -DFETCHCONTENT_SOURCE_DIR_PSITRI=$W/dbg/src/external/psitri \
    -DCMAKE_C_COMPILER=/usr/bin/clang-20 -DCMAKE_CXX_COMPILER=/usr/bin/clang++-20 \
    -DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache \
    -DPython_EXECUTABLE=$M/test-python/bin/python -DPython3_EXECUTABLE=$M/test-python/bin/python \
    -DLIBSOFTHSM2=$M/softhsm2/root/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so \
    -DOPENSSL_ROOT_DIR=$HOME/local-deps/usr \
    -DOPENSSL_CRYPTO_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libcrypto.so \
    -DOPENSSL_SSL_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libssl.so \
    -DPSIBASE_NODE=$NODE_BIN/node
