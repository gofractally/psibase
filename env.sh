# Environment for the Linux drift check. Sourced by check-head.sh and by hand.
# Everything this check writes stays under $W. Tools outside $W are only read.
W=$HOME/claude-linux-drift
SRC=$W/psibase
B=$W/build
L=$W/logs
M=$HOME/psibase-migration-20261121/deps          # user-space deps already on the machine
BINARYEN=$HOME/claude-psitri-x86/tools/binaryen-version_133/bin
NODE_BIN=$HOME/.nvm/versions/node/v22.22.2/bin
WASI=$B/wasi-sdk-prefix/src/wasi-sdk             # wasi-sdk 29, downloaded by the build itself
mkdir -p $W/tmp $L
export TMPDIR=$W/tmp
export RUSTUP_TOOLCHAIN=1.100.0
export CARGO_BUILD_JOBS=4 CMAKE_BUILD_PARALLEL_LEVEL=8 BINARYEN_CORES=4
export LLVM_CONFIG_PATH=/usr/bin/llvm-config-20 LIBCLANG_PATH=$M/libclang
export CC_wasm32_wasip1=$WASI/bin/clang AR_wasm32_wasip1=$WASI/bin/llvm-ar
export PSIBASE_DATADIR=$B/share/psibase CARGO_PSIBASE_PSITEST=$B/psitest
export CCACHE_DIR=$W/ccache npm_config_cache=$W/caches/npm
export PATH=$B:$B/rust/release:$BINARYEN:$M/doc-tools/bin:$M/test-python/bin:$M/softhsm2/root/usr/bin:$HOME/.cargo/bin:$NODE_BIN:/usr/local/bin:/usr/bin:/bin
JOBS=8
configure() {
  cmake -S $SRC -B $B -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_DEBUG_WASM=OFF \
    -DCMAKE_C_COMPILER=/usr/bin/clang-20 -DCMAKE_CXX_COMPILER=/usr/bin/clang++-20 \
    -DCMAKE_C_COMPILER_LAUNCHER=ccache -DCMAKE_CXX_COMPILER_LAUNCHER=ccache \
    -DPython_EXECUTABLE=$M/test-python/bin/python -DPython3_EXECUTABLE=$M/test-python/bin/python \
    -DLIBSOFTHSM2=$M/softhsm2/root/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so \
    -DOPENSSL_ROOT_DIR=$HOME/local-deps/usr \
    -DOPENSSL_CRYPTO_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libcrypto.so \
    -DOPENSSL_SSL_LIBRARY=$HOME/local-deps/usr/lib/x86_64-linux-gnu/libssl.so \
    -DPSIBASE_NODE=$NODE_BIN/node
}
