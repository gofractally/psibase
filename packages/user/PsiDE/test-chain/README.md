# PsiDE application test chain

A Rust library runs unchanged service instructions under Wasmi with portable dispatch, SIMD, wide integer arithmetic, host limits and fuel accounting. The PsiDE browser worker loads the library's WASI artifact. The clpsi command plugin links the same library, takes an optional local file handle and never calls the node to run the scenario. `kit/chain.json` is the editable default script in both hosts.

## What is pinned

The kit digest is SHA-256 of the concatenated binary SHA-256 digests of services.json and native.json, in that order. The package mirror contributes eleven 0.29.0 service modules, their archive and code hashes, and five typed action schemas. The baseline is a deterministic funded test snapshot. The runner verifies each original module and typed schema, checks code identities against the native service rows and exports memory only in private execution copies where the ABI left it unexported. No runtime adapter is written to the release folder.

Every transaction receives fresh instances, including a single reentrant instance per called service, plus an isolated copy of the current state. Proof verification and Transact's processTransaction run the original deployed instructions. Normal account checks go through Accounts and test authorization. The host supplies the nested action ABI, scoped handles, ordered row ranges, event capture, sequence numbers and rollback. The read-only query fork invokes tickets+1 as the local HTTP boundary. An additional fresh call at the entrance reads the current binding and uses the Tickets client scanner to reconstruct evidence from the original 72 bytes.

For matching steps the runner checks Tickets, Tokens and NFT mutations against the reference. It compares exactly packed answers and the final application event log. The full native-match flag requires the original transactions in order, the pinned kit, unchanged expected outcomes and no extra modules. Additional custom steps can assert return bytes or arbitrary Tickets PQL answers. A service refusal can satisfy an expected rejection. A host failure cannot.

The scripted runner is a scoped test environment. Genesis, peer networking, consensus, economic metering and live wallet login are outside its scope. The fixture uses AuthAny test accounts and has monitoring disabled. Storage usage counters read zero. A time jump changes the pending block time and leaves the committed head in place. Custom action modules must use the supported host ABI. Deployments are in-memory service registrations and never update a live CodeRow. A kit refresh is an explicit maintainer action.

## Transaction compatibility

The pinned native fixture uses `SignedHead` with the SDK's current TAPoS header, a proof budget for the test chain's default gas schedule and a signing hash that includes the entire head block ID. Historical captures omit `transactionFormat` and use a block suffix. Both paths retain the hash of the packed transaction as its ID. Scripts and live requests cannot select the format or provide the head.

Run the pinned scenario and the interactive tests with the WASI runner installed.

```sh
CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime cargo test --locked --release --target wasm32-wasip1 -p pside-test-chain --lib --features live
```

Project builds use the current ABI. When the capture predates that ABI, staged projects and scenarios with installed services use the repository's Rust Transact module from `rust/node/psinode-native/tests/data/transact-service.wasm`. The private VM calls `startBlock` to initialize its summary and reports the SDK service's actual code hash and the original kit hash. The original Tickets service reads the older `getTransaction` layout. The VM removes it and its companion services when installing an unrelated app and rejects partial mixtures of captured and rebuilt Tickets code. Replaying the original scenario or staging the entire unchanged Tickets set keeps the captured Transact module.

The wire tests round-trip captured inputs, check the current transaction IDs and proof digests and call the real `getTransaction` service to verify the new header and replay protection. A fresh native capture is required to certify an entire upgraded package set.

## Interactive browser sessions

Build the browser library with `--features live`. Its `chain_live` entry point shares the JSON input buffer and result encoding with `chain_test`. The worker owns the ledger and the fixed test identity at each call. Switching account replaces the client session and its subscriptions while keeping the same worker ledger. Booting again creates a clean ledger. Closing the worker discards it.

- `boot` takes Unix seconds in `now` and an optional boolean `seed`. In Tickets mode, Alice, Bob, Carol, Door and Other each start with 100.00 of token #1. The optional sample is an open 24-seat event organized by Alice with Door assigned.
- `query` takes `now`, `user` (empty for anonymous), `service`, `path` and a hex `body`. Tickets, NFT, Tokens and Accounts use their own pinned PQL servers. The host compiles GraphQL text against each published schema. Each read runs in an isolated fork. The HTTP service uses a fixed local root host and RPCs can read write-only history. This snapshot includes balances and omits pre-boot transfer history.
- `submit` takes `now`, `user`, packed `actions` and optional `evidence`. The worker supplies the sender to every action. Accepted submissions advance a synthetic local header and run Transact's startBlock for the next TAPoS reference. Failed submissions commit neither ledger changes nor events. The broker filters UI events by service and audience before delivery. Each body contains the stamped service, type and data. The host clock can move forward while different submissions in the same second keep distinct blocks.

The extra hashes in `kit/live.json` cover the network's HTTP service and the three additional query modules. Verify them with `python3 packages/user/PsiDE/test-chain/prepare.py "$PSIBASE_PACKAGE_DIR" --live`. The original scenario lock and CLI report remain independent of these browser RPC inputs.

### Running a new application

Stage the compiled primary service in slot 0 and its query service in slot 1 with `chain_stage_input(index, byte_length)`. Copy their raw bytes into the returned addresses. Supply the primary account in `app` and the two lowercase SHA-256 hashes in slot order. For example, the Give project uses the following boot request, replacing the hash placeholders with the actual digests.

```json
{"op":"boot","now":1800000000,"app":"give","services":["<give.wasm hash>","<give+1.wasm hash>"]}
```

The primary account must be a new canonical name. The runtime blocks existing accounts, the local issuer, infrastructure names beginning with `x-` and subaccount spellings. It checks the pair against all loaded service IDs and asks Accounts to create both names with `requireNew`. The manifest returned by boot identifies both modules with `source` set to `project`. The Tickets sample event option is unavailable in this mode.

The runtime clears the disposable copy of the Tokens tables and creates the local `psi` issuer. It runs the pinned Tokens service through Transact to create token #1 with precision 4, mint it, name it `psi`, enable automatic acceptance, and transfer 100.0000 PSI into each of the five test accounts. Only the five test accounts can submit actions. Pass the application's packed action arguments in hex as `bytes`. The transaction can include a direct Tokens transfer and the application action together. Rejected transactions discard all changes and events. For queries, send the primary name in `service` and use `/pql-schema` and `/pql` to call the staged query service through the local HTTP boundary.

The host can issue `{"op":"balances"}` in either mode. Each balance comes from the pinned Tokens service's `getBalance` action, called as the respective test account on a private read-only fork. The reply includes `token`, `symbol`, `precision`, `block`, `clock`, `trace` and `balances` keyed by account name in whole base units. This inspection is for test assertions only.

The live build also accepts `"fixture":"psi"` in a `chain_test` script. This isolated regression fixture starts Alice, Bob and Carol at 1.0000 PSI apiece and leaves the initial `setName` action to the script. It gives the local HTTP account test authorization for scripted `serveSys` requests. These requests run only in the script's temporary VM. A script using this fixture always reports `nativeParity: false`. The default scripted reference and kit files remain unchanged.

### Running a rebuilt Tickets project

The browser host stages exactly three rebuilt services in a new local worker. It first allocates each binary using `chain_stage_input(index, byte_length)` and copies bytes into the returned address. Slots 0, 1 and 2 correspond to `server/tickets.wasm`, `server/tickets+1.wasm` and `server/verify-tkt.wasm`. A zero address rejects an invalid index or size. The limit is 8 MiB per service. The JSON script size limit stays at 2 MiB.

The next `boot` passes a `services` array of three lowercase SHA-256 hex strings in that order. The runtime consumes the buffers once, checks the raw hashes, validates Wasm and the service ABI, and installs the code before seeding example events. The interpreter may add a memory export to a private execution copy. Each project entry in the returned service list reports the supplied module’s `sha256`, its original `kitSha256` and `source` set to `project`. Incomplete or inconsistent replacements fail the boot. Without staged code or hashes the pinned deployment is used.

In addition to the Transact selection above, the worker retains the kit’s test permissions, action definitions and funded ledgers. Use compatible actions and tables or refresh the kit before testing an ABI change. Changing the compiled client or any of the three services starts a new session. UI-only rebuilds can keep the local ledger. The scripted `chain_test` runner and clpsi’s native parity reference always use their own locked modules.

## Rebuilding

Read [native/README.md](native/README.md) to verify the test snapshot or capture a new one. A build from the checked-in kit needs no node or package server. Use the matching Psibase checkout and Rust toolchain with wasm32-wasip1 and Wasmtime. These commands run from the repository root. The IDE source folder must be next to `test-chain` for the final steps.

```sh
export PSIDE_DIR="$PWD/packages/user/PsiDE/ide"
export CARGO_TARGET_DIR="$PWD/build/target-plugin"
mkdir -p "$CARGO_TARGET_DIR"
export CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime
cargo run --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --bin pside-test-chain > "$CARGO_TARGET_DIR/chain.json"
cmp "$CARGO_TARGET_DIR/chain.json" packages/user/PsiDE/test-chain/kit/chain.json
cargo test --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --lib --features live
cargo build --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --lib --features live
cargo build --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-client-plugin -p pside-cli-view
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_test_chain.wasm" "$PSIDE_DIR/sdk/test-chain.wasm"
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_client_plugin.wasm" "$PSIDE_DIR/client/client-plugin.wasm"
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_cli_view.wasm" "$PSIDE_DIR/cli/cli.wasm"
cargo build --locked --manifest-path packages/user/Cargo.toml --release --target wasm32-wasip1 -p pside-test-chain --lib --features debug-hooks
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside_test_chain.wasm" "$PSIDE_DIR/sdk/debug-service.wasm"
# Use --update only after reviewing a new capture.
node "$PSIDE_DIR/prepare-test-kit.mjs" --update
node "$PSIDE_DIR/prepare-test-kit.mjs"
node "$PSIDE_DIR/examples.mjs"
sh "$PSIDE_DIR/test-chain.sh"
```

Create the target directory before redirecting the generated script if this is a fresh build. When intentionally changing kits, review and replace the editable script after generation, then run the comparison again. The IDE preparation script updates both example scenarios and the chain ID in `test-chain.sh`. Omit `--update` for a read-only check. Save the live runner before building the debug runner because both builds produce the same filename.
