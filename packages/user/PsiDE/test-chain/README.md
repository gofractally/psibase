# PsiDE application test chain

A Rust library runs unchanged service instructions under Wasmi with portable dispatch, SIMD, wide integer arithmetic, host limits and fuel accounting. The PsiDE browser worker loads the library's WASI artifact. The clpsi command plugin links the same library, takes an optional local file handle and never calls the node to run the scenario. `kit/chain.json` is the editable default script in both hosts.

## What is pinned

The kit digest is SHA-256 of the concatenated binary SHA-256 digests of services.json and native.json, in that order. The package mirror contributes eleven 0.29.0 service modules, their archive and code hashes, and five typed action schemas. The baseline is a deterministic funded test snapshot. The runner verifies each original module and typed schema, checks code identities against the native service rows and exports memory only in private execution copies where the ABI left it unexported. No runtime adapter is written to the release folder.

Every transaction receives fresh instances, including a single reentrant instance per called service, plus an isolated copy of the current state. Proof verification and Transact's processTransaction run the original deployed instructions. Normal account checks go through Accounts and test authorization. The host supplies the nested action ABI, scoped handles, ordered row ranges, event capture, sequence numbers and rollback. The read-only query fork invokes tickets+1 as the local HTTP boundary. An additional fresh call at the entrance reads the current binding and uses the Tickets client scanner to reconstruct evidence from the original 72 bytes.

For matching steps the runner checks Tickets, Tokens and NFT mutations against the reference. It compares exactly packed answers and the final application event log. The full native-match flag requires the original transactions in order, the pinned kit, unchanged expected outcomes and no extra modules. Additional custom steps can assert return bytes or arbitrary Tickets PQL answers. A service refusal can satisfy an expected rejection. A host failure cannot.

This is a scoped test environment. The genesis procedure, peer networking, block production, economic metering, live wallet login and continuous client plugin subscriptions are outside the runner. The fixture uses AuthAny test accounts and has monitoring disabled. Storage usage counters read zero. A time jump changes the pending block time and leaves the committed head in place. Custom action modules must use the supported host ABI. Deployments are in-memory service registrations and never update a live CodeRow. A kit refresh is an explicit maintainer action.

## Rebuilding

Read [native/README.md](native/README.md) to verify the test snapshot or capture a new one. A build from the checked-in kit needs no node or package server. Use the matching Psibase checkout and Rust toolchain with wasm32-wasip1 and Wasmtime. These commands run from the repository root. Set PSIDE_DIR to the independent browser source folder.

```sh
export CARGO_TARGET_DIR="$PWD/build/target-plugin"
mkdir -p "$CARGO_TARGET_DIR"
export CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime
cargo run --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --bin pside-test-chain > "$CARGO_TARGET_DIR/chain.json"
cmp "$CARGO_TARGET_DIR/chain.json" packages/user/PsiDE/test-chain/kit/chain.json
cargo test --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --lib
cargo build --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --lib
cargo build --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-client-plugin -p pside-cli-view
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_test_chain.wasm" "$PSIDE_DIR/sdk/test-chain.wasm"
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_client_plugin.wasm" "$PSIDE_DIR/client/client-plugin.wasm"
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_cli_view.wasm" "$PSIDE_DIR/cli/cli.wasm"
cp packages/user/PsiDE/test-chain/kit/chain.json "$PSIDE_DIR/examples/tickets/test/"
node "$PSIDE_DIR/examples.mjs"
sh "$PSIDE_DIR/test-chain.sh"
```

Create the target directory before redirecting the generated script if this is a fresh build. When intentionally changing kits, review and replace the editable script after generation, then run the comparison again. Refresh the offline launcher's chain ID in the new kit too. Browser packaging and regression tests are in the independent source archive.
