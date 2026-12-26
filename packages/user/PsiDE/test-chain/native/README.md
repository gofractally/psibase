# Tickets native reference scenario

This developer tool reproduces the fixture in `../kit/native.json` from an isolated native psitest chain. PsiDE and clpsi already carry the captured inputs. Users running the browser and terminal scenarios do not need Python, the Psibase source tree or a node.

## Reproduce the reference

The pinned `SignedHead` capture uses the full head ID for signing and the compressed-code network format. Always boot a fresh Rust test chain for this format.

Use a disposable matching checkout with Tickets, the Rust build dependencies, cargo-psibase and psitest-rs. The prepared network package mirror must contain TestDefault, Tickets and their dependencies. Run from the repository root.

```sh
export PATH="$PWD/build/bin:$PATH"
export CARGO_TARGET_DIR="$PWD/build/target"
export PSITEST="$PWD/build/bin/psitest-rs"
export PSIBASE_DATADIR="$PWD/build/share/psibase"
python3 packages/user/PsiDE/test-chain/prepare.py "$PSIBASE_DATADIR/packages"
python3 packages/user/PsiDE/test-chain/prepare.py "$PSIBASE_DATADIR/packages" --live
python3 packages/user/PsiDE/test-chain/native/export.py
```

The first two Python commands check the core and browser service locks and the zlib-packed copies of the original Wasm against the package mirror. The exporter temporarily includes `generate.rs` as a child of the Tickets service test module, runs the selected native case, removes the include and compares the result with the fixture. Avoid concurrent edits to `packages/user/Tickets/tests/tickets.rs` while it runs. An interrupted process may leave an include named `pside_export` at the end of that file.

When adopting a new network kit, append `--update` to each Python command in order, then run all three again without that flag to verify the new capture. Review the resulting lock, service hashes, fixture and scenario changes together. Rebuild the test runner and its browser and clpsi consumers. An incompatible service or a changed query schema may require changes to the scenario first. Use `--output path` with the exporter for a separate candidate fixture.

## What the exporter checks

Each fresh native boot can have a different head block ID. The normal verification run hands the native test only the two pinned header rows for comparison. It verifies chain ID, block number, time, consensus, current-to-head linkage, the Transact summary's current block number and each transaction's TAPoS reference index. It compares the remaining status fields after normalizing boot-dependent hashes, and prior state delta references. It then compares the application inputs, proofs, queries, replies, ledger changes and event bytes with the fixture. The running native chain always uses its own valid header and TAPOS. Browser and clpsi use the same fixed captured block. An explicit fresh export can therefore differ in block metadata even when every application check passes.

It boots TestDefault in psitest and installs Tokens, Nft and Tickets from the configured registry. For each of the 11 services, including the Tickets query service, it checks that the SHA-256 of the stored Brotli stream matches the native code row and records that digest in `storedCodeHashes`. It decodes the stream with the SDK, checks its declared inflated size, then compares the original Wasm digest in `codeHashes` to the package lock. Accounts and balances are synthetic. No live state, credentials, wallet or node connection is used. The existing Tickets tests provide the disposable signing key and the token, purchase and proof builders.

The fixture starts in a new block after funding. The native status row pins the test chain ID, time and block. The initial service rows cover Accounts, Tokens, NFT and Tickets, plus the Transact authentication setting and block summary. The 22 transaction payloads are unique in hash-mode TAPOS. Fourteen intentionally fail. The exporter checks each failure message and confirms that the three app ledgers stay unchanged. It captures the complete changed keys and values of those ledgers after successful transactions. Deleted rows have a null value. Final assertions check the receipt, owner, token balances, capacity, admission count and cleared binding.

The native run signs a time-bound statement using the Tickets test key, decodes its 72-byte presentation with the real client plugin, checks the recovered claim and proof and includes them in the admission transaction. The expiry case signs at the fixed clock minus 60 seconds. The signature failure case deliberately alters one proof byte. The fixture carries no private key.

Twelve PQL checks compile against the published schema and call `tickets+1.serveSys` in read-only RPC mode with synthetic identities supplied by the simulated `http` boundary. They compare full packed replies and also record human-readable queries and answers. The fixture includes the ordered 59 UI and history events from the three tested services, including audience and event-kind metadata as delivered by psitest. It does not capture wallet login, network transport, camera input, or a browser LiveQuery session.
