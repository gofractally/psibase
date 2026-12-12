# trade (Rust build): progress

Branch `claude/trade-rs` on https://github.com/gofractally/psibase (base `c6b235727`, bytemaster/head).
Service account: `trade`. QUERY SERVICE ACCOUNT: `trade+1` (the platform's pattern; the crate is `r-trade`, registered as trade's server; its host is `trade.<root>`: `POST /pql`, `GET /pql-schema`, and GraphQL text at `/graphql` through the node's `http`).
Deposit funding address in the token service: `{trustee: sender, beneficiary: trade, kind: 16, tag: ""}` (SPEC-PROBLEMS.md A1).

BUILD, from a clean checkout of the branch (needs the tree's Rust toolchain with the wasm32-wasip1 target, and a built `cargo-psibase` of this tree):

    # psio at the revision cmake/PsibaseDependencies.cmake pins (cmake does this in a full build)
    git clone https://github.com/gofractally/psio.git external/psio && git -C external/psio checkout fe1b43a67f98ee958fff1d03c440a5a3a264c570
    cargo-psibase package --manifest-path packages/user/Trade/Cargo.toml --target-dir <T>
    # -> <T>/wasm32-wasip1/release/trade.wasm        (the action service, account trade)
    #    <T>/wasm32-wasip1/release/trade-index.wasm  (the index service, account trade+2, no flag)
    #    <T>/wasm32-wasip1/release/r-trade.wasm      (the query service, account trade+1)
    #    <T>/wasm32-wasip1/release/packages/Trade.psi
    # tests (what the ctest target rs-test-Trade runs), PSIBASE_DATADIR naming a directory with packages/ (Tokens.psi and the system packages):
    PSIBASE_DATADIR=<share/psibase> cargo-psibase test --manifest-path packages/user/Trade/service/Cargo.toml --target-dir <T> --psitest=<psitest>

| time | commit | what works |
|---|---|---|
| 12-12 02:26 | f09f1c854 | service (all nine actions), query service (public / me roots, pql), UI + history events; one smoke chain test green (deposit, create, the pinned pool leg, place, withdraw). Tests, audit and measurements not yet. |
| 12-12 02:47 | 6df726d01 | Amendments 1-6 in (incl. notes 1-3, K1). THREE wasm files now: `trade.wasm` (account `trade`), `r-trade.wasm` (account `trade+1`, trade's server), `trade-index.wasm` (INDEX SERVICE, account `trade+2`, NO code flag, ordinary service with the action `index`). Index requests: thread 2 (gas counted; thread 1 is for cannot-fail services), gas stated 60,000, no key, value 57 bytes (70 for a take that traded). Nothing else had to be set: no IndexConfigRow written, no install order beyond one block between install and first use. Query service reads the index through `db.open(18, prefix trade+2, read)`; if (and only if) its own code row is privileged it opens database 18 itself (L2). MY TEST RUNS USE L2 (`flags = ["isPrivileged"]` in query-service/Cargo.toml: the Db of 108f622d11 is C++ and I do not build it). 6 chain tests green on the tools copy's `psitest`: pinned numbers, every refusal, 3 seeded sequences of 400 actions with the full audit after each. Not yet: directed tests, measurements. Contest-ready for throughput: no (untuned, unmeasured); for queries: no. |
| 12-12 02:54 | 3a93d5d03 | **Amendments 1-6 in (with the addendum, notes 1-3, K1); contest-ready for throughput: yes; for queries: yes.** (Behaviour is final unless an amendment changes it, e.g. SPEC-PROBLEMS A9; later commits tune speed and size only and add the measurements.) 12 chain tests green (65 s) on the tools copy's `psitest`, query service installed privileged (L2); the one wasm asks `db` first when not privileged (L1, not run here: no Db.wasm of 108f622d11). GraphQL text through the node's `http` checked equal to pql. Wasm sizes now: trade 105,033, r-trade 338,511, trade-index 71,559 bytes. |
| 12-12 03:02 | 905482942 | **Amendments 1-8 in; contest-ready for throughput: yes; for queries: yes.** 14 chain tests green (67 s; three seeded sequences with G1 and H2, the pinned numbers of H2). A fault of H2 is reported with numbers (SPEC-PROBLEMS A10: after a sell moves the pool to a bid level every later sell is refused); the build follows H2 as written. Rows are now keyed 8 bytes shorter (no behaviour change). Tests run with `packages/user/Trade/run-tests.sh`; the measurements with `run-tests.sh bench_` (being written). |
| 12-12 03:16 | 94bacac9e | **Amendments 1-10 in; contest-ready for throughput: yes; for queries: yes.** 13 chain tests green (71 s) plus the measurement tests (idle unless run with the filter `bench_`): G1 as narrowed by H1, H2's level half, N1 (a pool leg that pays nothing is skipped: 200 sells against one bid level all trade), Q1 (closed in the take that left it, with the event), G3 (`Order.open`), G6. Still to come on this branch: measurements written up, tuning (speed and size only). |
