# Tickets native reference scenario

This developer tool reproduces the fixture in `../kit/native.json` from an isolated native psitest chain. PsiDE and clpsi already carry the captured inputs. Users running the browser and terminal scenarios do not need Python, the Psibase source tree or a node.

## Reproduce the reference

Use a disposable matching checkout with Tickets, the Rust build dependencies, cargo-psibase and psitest-rs. The prepared network package mirror must contain TestDefault, Tickets and their dependencies. Pin that entire set when reproducing a reference. Changing even a boot dependency outside the eleven selected modules can change the chain ID and invalidate the admission proofs. Run from the repository root.

```sh
export PATH="$PWD/build/bin:$PATH"
export CARGO_TARGET_DIR="$PWD/build/target"
export PSITEST="$PWD/build/bin/psitest-rs"
export PSIBASE_DATADIR="$PWD/build/share/psibase"
python3 packages/user/PsiDE/test-chain/prepare.py "$PSIBASE_DATADIR/packages"
python3 packages/user/PsiDE/test-chain/native/export.py
```

The first command verifies the service lock against the package mirror and prepares the compressed service modules. The exporter temporarily includes `generate.rs` as a child of the Tickets service test module, runs the selected native case, removes the include and compares the result with the fixture. Avoid concurrent edits to `packages/user/Tickets/tests/tickets.rs` while it runs. An interrupted process may leave an include named `pside_export` at the end of that file.

When adopting a new network kit, run the two Python commands in order with `--update` on both. Review the resulting lock, service hashes, fixture and scenario changes together. Rebuild the test runner and its browser and clpsi consumers. An incompatible service or a changed query schema may require changes to the scenario first. Use `--output path` with the exporter for a separate candidate fixture.

## What the exporter checks

Each fresh native boot can have a different head block ID. The normal verification run hands the native test only the two pinned header rows for comparison. It verifies chain ID, block number, time, consensus, current-to-head linkage, the Transact summary number and the TAPOS reference index. Only the native status row at key `000100` can differ between equivalent captures. The test verifies its chain identity and linkage before normalizing the fresh head and prior delta references. All other status fields must match. It then compares the application inputs, proofs, queries, replies, ledger changes and event bytes with the fixture. The running native chain always uses its own valid header and TAPOS. The transaction includes the reference index and the claim budget. Each verifier receives the digest bound to the full referenced block ID. Browser and clpsi use the same fixed captured block. An explicit fresh export can therefore differ in block metadata even when every application check passes.

It boots TestDefault in psitest and installs Tokens, Nft and Tickets from the configured registry. For each of 11 services, including the Tickets query service, it verifies the stored code hash against the compressed code row and compares the decompressed module with the selected package. Accounts and balances are synthetic. No live state, credentials, wallet or node connection is used. The existing Tickets tests provide the disposable signing key and the token, purchase and proof builders.

The fixture starts in a new block after funding. The native status row pins the test chain ID, time and block. The initial service rows cover Accounts, Tokens, NFT and Tickets, plus the Transact authentication setting and block summary. The 22 transaction payloads are unique in hash-mode TAPOS. Fourteen intentionally fail. The exporter checks each failure message and confirms that the three app ledgers stay unchanged. It captures the complete changed keys and values of those ledgers after successful transactions. Deleted rows have a null value. Final assertions check the receipt, owner, token balances, capacity, admission count and cleared binding.

The native run signs a time-bound statement using the Tickets test key, decodes its 72-byte presentation with the real client plugin, checks the recovered claim and proof and includes them in the admission transaction. The expiry case signs at the fixed clock minus 60 seconds. The signature failure case deliberately alters one proof byte. The fixture carries no private key.

Twelve PQL checks compile against the published schema and call `tickets+1.serveSys` in read-only RPC mode with synthetic identities supplied by the simulated `http` boundary. They compare full packed replies and also record human-readable queries and answers. The fixture includes the ordered 59 UI and history events from the three tested services, including audience and event-kind metadata as delivered by psitest. It does not capture wallet login, network transport, camera input, or a browser LiveQuery session.
