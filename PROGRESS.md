# trade (Rust build): progress

Branch `claude/trade-rs` on https://github.com/gofractally/psibase (base `c6b235727`, bytemaster/head).
Service account: `trade`. QUERY SERVICE ACCOUNT: `trade+1` (the platform's pattern; the crate is `r-trade`, registered as trade's server; its host is `trade.<root>`: `POST /pql`, `GET /pql-schema`, and GraphQL text at `/graphql` through the node's `http`).
Deposit funding address in the token service: `{trustee: sender, beneficiary: trade, kind: 16, tag: ""}` (SPEC-PROBLEMS.md A1).

BUILD, from a clean checkout of the branch (needs the tree's Rust toolchain with the wasm32-wasip1 target, and a built `cargo-psibase` of this tree):

    # psio at the revision cmake/PsibaseDependencies.cmake pins (cmake does this in a full build)
    git clone https://github.com/gofractally/psio.git external/psio && git -C external/psio checkout fe1b43a67f98ee958fff1d03c440a5a3a264c570
    cargo-psibase package --manifest-path packages/user/Trade/Cargo.toml --target-dir <T>
    # -> <T>/wasm32-wasip1/release/trade.wasm      (the action service)
    #    <T>/wasm32-wasip1/release/r-trade.wasm    (the query service)
    #    <T>/wasm32-wasip1/release/packages/Trade.psi
    # tests (what the ctest target rs-test-Trade runs), PSIBASE_DATADIR naming a directory with packages/ (Tokens.psi and the system packages):
    PSIBASE_DATADIR=<share/psibase> cargo-psibase test --manifest-path packages/user/Trade/service/Cargo.toml --target-dir <T> --psitest=<psitest>

| time | commit | what works |
|---|---|---|
| 12-12 02:26 | f09f1c854 | service (all nine actions), query service (public / me roots, pql), UI + history events; one smoke chain test green (deposit, create, the pinned pool leg, place, withdraw). Tests, audit and measurements not yet. |
