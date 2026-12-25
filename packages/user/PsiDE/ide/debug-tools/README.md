# Building the debug helpers

The prepared SDK already includes both helpers. To rebuild from the Psibase root with the matching Rust toolchain and targets, run the following commands. Use the same compiler inputs as the release SDK.

```sh
ide=packages/user/PsiDE/ide
export CARGO_TARGET_DIR="$PWD/build/debug-kit"
cargo build --release --locked --target wasm32-unknown-unknown --manifest-path "$ide/debug-tools/Cargo.toml"
cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/pside_debug_tools.wasm" "$ide/sdk/debug-tools.wasm"
cargo build --release --locked --target wasm32-wasip1 --manifest-path packages/user/Cargo.toml -p pside-test-chain --lib --features debug-hooks
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_test_chain.wasm" "$ide/sdk/debug-service.wasm"
node "$ide/prepare-live.mjs" "$PWD"
```

The first module reads compiler-generated DWARF and instruments a short-lived Wasm copy. The second is a separate build of the test-chain interpreter with a synchronous observation hook. The ordinary test chain has no such import. The generated sandbox host can also observe one selected plugin instance. The deployed supervisor is unchanged.

Build the Cargo packaging helper as described in [cargo-tools](../cargo-tools/README.md). Recompute the pinned SDK inputs, update starter locks, rebuild the client plugin and regenerate the SDK manifest for intentional SDK updates. Run the tests in [Debugging](../Debugging.md) before shipping.
