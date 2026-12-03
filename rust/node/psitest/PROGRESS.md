# psitest-rs: progress

Task T30 of `doc/rust-node-port-plan.md`. Branch `rust-node-psitest`,
worktree `~/psibase-rust-psitest`. Everything is in `NOTES.md`; this file
says where the work stands.

## Done (all committed)

1. Skeleton: command line, environment, exit codes and messages; the
   test-module engine; the WASI subset. `programs/psitest/tests/*.wat` and
   Catch2 modules without chains equal the C++ tool.
2. Chains: create / open / clone / destroy, the database functions,
   `startBlock` / `finishBlock`, `pushTransaction` / `runAction` with traces,
   `takeEvents`.
3. `httpRequest` / `socketRecv`, the subjective calls, `getFork`,
   `commitState`, `openChain` on a node directory.
4. The acceptance run (`compare.py`): 25 modules, 180 cases, 180 equal.
   Found on the way and ported in `psinode-native`: the history indexer
   (`event_indexer.rs`) and the file store (`file_store.rs`), both set by the
   tester only.
5. Rust service tests through `cargo-psibase test --psitest=...`: two
   crates, equal.
6. Snapshots: `create-snapshot` byte-identical; `load-snapshot` under
   `psitest-rs` gives a directory `psinode-rs` starts from.
7. `cargo test`, clippy `-D warnings` for `psitest`, `psinode-native`,
   `psinode-vm`.

## Open (see `NOTES.md`, "Not verified")

* A directory written by a running Rust follower (the `snapshot` phase of
  `rust/node/psinode/live/sync_live.py`) was not used for `create-snapshot`.
* `--debug-services` does not turn service debugging on.
* The two callback-failure warnings of the C++ log are not written.
* Linux / x86-64 never compiled.
