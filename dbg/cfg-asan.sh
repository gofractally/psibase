#!/bin/bash
W=$HOME/claude-linux-drift
. $W/env.sh
export TMPDIR=$W/dbg/tmp
SRC=$W/dbg/src
B=$W/dbg/build-asan
SAN="-fsanitize=address,undefined -fno-omit-frame-pointer"
cmake -S $SRC -B $B -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo -DBUILD_DEBUG_WASM=OFF \
    -DCMAKE_C_FLAGS="$SAN" -DCMAKE_CXX_FLAGS="$SAN" \
    -DCMAKE_C_FLAGS_RELWITHDEBINFO="-O1 -g -DNDEBUG" -DCMAKE_CXX_FLAGS_RELWITHDEBINFO="-O1 -g -DNDEBUG" \
    -DCMAKE_EXE_LINKER_FLAGS="$SAN" \
    -DWASI_SDK_PREFIX=$WASI \
    -DCMAKE_C_COMPILER=/usr/bin/clang-20 -DCMAKE_CXX_COMPILER=/usr/bin/clang++-20 \
    -DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache \
    -DPython_EXECUTABLE=$M/test-python/bin/python -DPython3_EXECUTABLE=$M/test-python/bin/python \
    -DLIBSOFTHSM2=$M/softhsm2/root/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so \
    -DOPENSSL_ROOT_DIR=$HOME/local-deps/usr \
    -DOPENSSL_CRYPTO_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libcrypto.so \
    -DOPENSSL_SSL_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libssl.so \
    -DPSIBASE_NODE=$NODE_BIN/node
