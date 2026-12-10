# Claim gas: how the constants for key verification were measured

What one claim verification costs in gas, for each key verify service, and
how to produce the figures again. Run it again whenever a verify service is
rebuilt, a library it links changes, or the node's way of counting gas
changes: the constants below hold only for the code and the count named
here.

## The count

Gas here is the engine's own count: the fuel the pinned wasmtime fork's
compiled code keeps (one per operator that runs, checked at loop heads and
function entries; `../../INDEX-THREADS.md`, "Limits", and
`../../../psizam/tests/engine-data/gas-vectors.txt`). It is not a count
injected into the wasm by a rewrite. The same call gives the same gas every
time (the harness runs each case twice and requires it). Host charges are
not in the figures: outside an index thread the node charges none; with an
index service's charges a verification adds about 1,450.

## The harness

`../claim_gas_measure.rs` (ignored unless asked for) makes the call the
node makes for a proof (`BlockContext::verify_proof_of`) on a metered
module cache and reads the fuel used. It generates the signatures itself:
random valid ones, special values, invalid ones, and a search for an
expensive input.

    cd rust/node
    CLAIM_GAS_WASM_DIR=<build dir holding VerifyK1.wasm, VerifyR1.wasm, VerifyBr1.wasm> \
    CLAIM_GAS_N=100000 CLAIM_GAS_HILL=40000 CLAIM_GAS_SEED=7 \
    CLAIM_GAS_TRY_S=psinode-native/tests/claim-gas/try_s.txt \
    CLAIM_GAS_CSV=/tmp/claim-gas/final100k.csv \
    cargo test --release -p psinode-native --test claim_gas_measure -- --ignored --nocapture

About five minutes. The CSV (one line per case, about 230 MB at 100,000)
is not kept in the repository; `final100k.log` is the printed summary of
the run the constants came from.

## The scripts (read the CSV)

- `final.py`: percentiles by service and key encoding.
- `model.py`, `model100k.py`: the linear fit of gas on the algorithm's own
  counts (additions, doublings, steps of the inverse), which says where the
  ceiling is.
- `adversarial_s.py`: builds `try_s.txt`, values of s that make the inverse
  slow, for the harness's search.
- `analyze.py`: the first look (histograms, which input drives the gas).

## Result of 2026-12-09

Services built from f4a4c38c0: VerifyK1.wasm sha256 f807c7388866d01972b15ea5b9652c7b70b67f79c52f77cdce7ed607f7631a0a,
VerifyR1.wasm e2bbee39d74c13b02ac178ea96369e9fed6578fe1e081a747994e8a1a5620b36,
VerifyBr1.wasm b9c51d82715e2790852cd0e3c471f06169ceb6946d0356ac5c0e0f612057869d.

| service | random max of 100,000 | worst valid signature found | proposed constant |
|---|---|---|---|
| verify-k1 | 664,055 | 687,406 | 750,000 |
| verify-r1 | 3,288,231 | 3,340,036 | 3,600,000 |
| verify-br1 | 9,242,410 | 9,242,430 | 9,300,000 |

The constants are proposals, not decided. The maximum of a random sample
is not the worst case for verify-k1 and verify-r1 (variable-time
arithmetic): the constant covers a loose bound on the inverse of s, which
the search did not reach. Not measured: verify-bls, verify-rly.
