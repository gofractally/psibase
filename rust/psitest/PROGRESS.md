# psitest-rs: progress

Task T30 of `doc/rust-node-port-plan.md`. Branch `rust-node-psitest`,
worktree `~/psibase-rust-psitest`. Updated after each step.

## Done

1. **Skeleton** (step 1): command line, environment, exit codes and
   messages of the C++ `main`; the test-module engine (`src/engine.rs`);
   the WASI subset (`src/wasi.rs`). The four `programs/psitest/tests/*.wat`
   and two Catch2 modules without chains (`psibase-psio-tests.wasm`,
   `Tokens2-test.wasm`) give the exit status and output of the C++ tool
   (Catch2's random seed apart).

## Written, not yet run against tests

2. Chains (`src/chain.rs`), all `psibase.*` host functions (`src/host.rs`),
   the logger (`src/logger.rs`).

## Node crates touched (all additive)

* `psinode-vm`: `stack_meter::unmetered`, `run_on_native_stack`.
* `psinode-native`: `WasmCache` is a shared handle (`Clone`);
  `BlockContext::write_session_revision`.

## Next

* Run a chain test module (`psibase-tests.wasm`), fix.
* `compare.py`, the acceptance table.
* create-snapshot on a Rust node directory.
* `cargo test`, clippy, `NOTES.md`.
