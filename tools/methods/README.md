# Method name training and release

Run these commands from a Psibase checkout with its pinned PSIO source in `external/psio`. Normal training is offline and uses the Python standard library. Only the exported integers are protocol data. The development model fingerprint is `0885e99b9e0642a946873840176409e3381b0498c70fa5ad52536005bf48a7db`.

## Evidence and decision

The [review](../../doc/method-names/review.md) explains the 120 paired examples. The [per-name results](../../doc/method-names/names.csv) include the complete pre-fallback bit requirement of the compact model including termination and the exact uint64 in hexadecimal. The [coverage report](../../doc/method-names/coverage.csv) includes provider breakdowns, and the [size sweep](../../doc/method-names/sizes.csv) measures the cost of changing the vocabulary. A success means the entire lowercase spelling comes back, including digits and underscores. A hash or a substitution counts as a miss.

We selected a 4 KiB target for the native model after comparing the alternatives. It addresses how much table data an encoder or decoder can bring into a WASM service. It does not bound code size, stack usage or the JavaScript heap. Methods are dispatched by their precomputed integer. A runtime decoder is still needed for dynamic name handling, including some diagnostic paths.

| Variant | Table bytes | Current / 579 | Proposed / 120 | Held-out RPC / 116 | Held-out API / 433 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Four-bit character rows | 798 | 551 | 45 | 67 | 106 |
| Character rows and 142 two-character contexts | 4,064 | 572 | 93 | 90 | 163 |
| 64 components | 1,481 | 569 | 86 | 85 | 168 |
| 320 components | 3,891 | 579 | 120 | 95 | 229 |
| **340 components** | **4,068** | **579** | **120** | **96** | **236** |
| 1,024 components | 10,874 | 578 | 120 | 105 | 296 |

An extra dictionary entry can change tokenization and raise the cost of every index. More entries can therefore lose a previously readable name. Sparse character experiments rank observed contexts by weighted information gain over the preceding character alone. They budget two bytes for each context key and 21 for its row. Dictionary sizes include two-byte offsets and the C++ terminator. The old November hybrid used 109,746 bytes for its character CDF alone, before word tables. It recovers more long external identifiers. The chosen model favors a small deployed table, coverage of the services we ship, and readable alternatives to abbreviations.

## Inputs

* [Core](data/core.txt) comes from `python3 tools/methods/corpus.py`. The scan collects C++ `method(...)` declarations in service headers and sources, and Rust `#[action]` functions in service and query crates under system, local and user packages. This is a source scan of distinct spellings. Generated methods, separate Rust events and extensions can fall outside it.
* [Suggestions](../../doc/method-names/suggestions.csv) are reviewed alternatives. Keep each current name, proposal, reason and source together. This change leaves the APIs in place.
* [Public inputs](public/README.md) come from 59 pinned files in 14 projects. The 2,767 provider/name pairs contain 2,753 distinct exact spellings. The RPC/API sets deduplicate within each family. The combined count deduplicates across both families.
* [Historical weights](data/training.tsv) retain 25,128 exact spellings and binary-exact hex weights. [External names](data/external.txt) and [descriptive probes](data/preferred.txt) preserve the November split. [Original source weights and provenance](https://github.com/gofractally/psibase/blob/b0a71d5720d237c716dea799577439aadfef5e45/experiments/method-names/action-name-training/inputs/provenance.json) and [source inventory](https://github.com/gofractally/psibase/blob/b0a71d5720d237c716dea799577439aadfef5e45/experiments/method-names/EXPANDED-CORPUS.md) cover service APIs, blockchain, C++, Rust and JavaScript. `corpus.py --archive` can recreate the historical files from that commit.
* [Boosted components](data/boost.txt) receive an extra 0.012 in vocabulary selection. These are 18 reusable words reviewed against long Psibase identifiers. They have no special runtime treatment.

Before mixing providers, reserve names whose lowercase SHA-256 interpreted as a big-endian integer is 0 modulo 5. Exclude the local coverage sets from that split. Remove all case variants of the held-out names from every training input. The older external test also excludes all overlaps with the local and new public sets. The compact model uses 26,708 training spellings. Use the held-out samples to estimate generalization within the sampled APIs. They are neither unseen providers nor traffic-weighted request frequencies. The comparison models have independent training histories.

The starting mass factors are 0.30 for previous weights, 0.17 for RPC, 0.15 for service APIs, 0.17 for current declarations, 0.18 for proposals and 0.03 for older descriptive examples. RPC and API training weights are shared equally among providers in each family. The historical contribution is reduced by removing overlaps. Component scores favor frequent, longer words from long identifiers. A second pass tokenizes canonical spellings greedily and quantizes smoothed frequencies to four-bit exponents. Model and alphabet changes require a coordinated protocol update.

## Reproduce and retune

The pinned model uses a frozen snapshot of 579 core spellings. The `codex/account-names` branch added the `newNamed` action and the `accountNames` query. All four codecs recover the lowercase spelling of all 581 names without hashing. Reproduce the model with the checked-in snapshot. Run `corpus.py` only when preparing a retune, since it overwrites that snapshot.

```sh
python3 tools/methods/train.py --check
python3 external/psio/tools/method_model.py --check
printf 'newNamed\naccountNames\n' | python3 external/psio/tools/check-methods.py tools/methods/data/core.txt /dev/stdin
python3 tools/methods/train.py --words 0 64 128 192 256 320 340 384 512 768 1024
python3 tools/methods/report.py
```

The four-port checker requires Node, the PSIO JS dependencies, Rust and a C++23 compiler. The historical comparison alone needs the original Git objects. If absent, fetch `codex/action-name-encoding` from the Psibase origin and the old PSIO revision `fe1b43a67f98ee958fff1d03c440a5a3a264c570` in PSIO. The comparison runs the pinned historical Python references in a temporary directory.

1. Save the current results and refresh declarations. If a new name misses, first inspect the component split and the full bit length. Keep clear source spellings. Add a reusable component to the boost file only after reviewing the effect on the other groups. Compare exact IDs as well as coverage.
2. Work on a development branch of PSIO. `python3 tools/methods/train.py --write` writes the reviewed dictionary and frequency model to that checkout. It rejects regressions on the protected groups and exceeding the current 4 KiB budget. Use `python3 external/psio/tools/method_model.py` to regenerate all four runtime tables. The runtime code and its callers remain unchanged.
3. Rebuild the PSIO conformance emitter, regenerate its fixture and run the four ports and tests. Rerun the report and review the ID changes. Audit duplicates within each action and event scope. Record the model fingerprint, size, coverage, inputs and source revisions in Git.
4. Publish the reviewed PSIO commit, then update the dependency pin in Psibase and its dependency proof. Regenerate C++ twins with `PSIBASE_WRITE_RUST_TWINS=1 build/psibase-psio-tests '[twins]'`, the Supervisor fixture with `python3 packages/user/Supervisor/ui/e2e/refresh-methods.py --write`, all node service WASMs and both SDK conformance modules. Refresh exact-ID goldens, run native and WASI builds, schema checks, node tests and UI tests.
5. At release freeze the model, tie rules, hash, length limit and codec together. Pin the same fingerprint across clients and services. After release accept fallback for new outliers until a coordinated protocol change. Treat any retune as a breaking ID change, including at unchanged coverage.

### Refresh the node fixtures

Method IDs are present in action bytes, embedded WASM modules and the hashes of blocks that contain them. When combining account and method changes, regenerate the shared fixtures from the combined sources. Choosing either branch's generated files can silently preserve the other codec's old IDs.

Rebuild `cargo-psibase`, then build the stored Rust service modules again with `python3 tools/check-stored-modules.py . <scratch folder>`. It builds all nineteen (thirteen under `packages/system/*/service-rs`; AuthDyn, MultiAuth, StagedTx and VerifyP384 under `packages/system/*/service`; `rust/node/conformance/sdk` and `rust/node/conformance/asker`; `--list` names each) and says for each whether the stored file is what the tree builds. Where one is not, `--store NAME` writes the rebuilt module over its stored file in `rust/node/psinode-native/tests/data`. Copy the rebuilt C++ `SdkConform.wasm` to `rust/node/psinode-native/tests/data/sdkconform-cpp.wasm`. Check service behavior first. Then run the following from the Psibase root with the native node dependencies configured.

```sh
node_fixture_tests() {
    cargo test --manifest-path rust/node/Cargo.toml -p psinode-native --release --locked "$@"
}
node_fixture_tests --test system_services
python3 tools/methods/refresh-host-scripts.py --write
PSINODE_WRITE_INDEX_VECTORS=1 node_fixture_tests --test index_vectors
PSINODE_WRITE_INDEX_VECTORS=1 node_fixture_tests --test index_threads -- recorded_blocks_vectors index_refusal_vectors
PSIBASE_WRITE_VECTORS=1 node_fixture_tests --test native_functions -- every_case_ends_as_recorded
PSIBASE_WRITE_STATE_DELTA_VECTORS=1 node_fixture_tests --test state_deltas -- a_node_loaded_from_a_snapshot_refuses
```

Refresh the host script inputs before recording answers. The scripts contain nested calls, database prefixes and a native code key. An old sender or callee ID can turn a successful call into an authorization or missing-service error. Compare each case's success, cause and error against the previous release, including the privileged calls and handle transfers. Run `python3 tools/methods/refresh-host-scripts.py` without `--write` to check the inputs.

Review the changes to the recorded bytes and hashes. Keep empty tab-separated fields in the index vectors. Rerun without write flags and verify the same data with the C++ node.

```sh
node_fixture_tests --test index_vectors --test index_threads --test native_functions --test state_deltas
cmake --build build --target IndexBytesTests IndexRefusalTests IndexEventVectorsTests IndexBlockVectorsTests HostApiConformanceTests StateDeltaTests DeltaAttestRulesTests StorageLayoutTests
ctest --test-dir build -R '^(IndexBytes|IndexRefusal|IndexEventVectors|IndexBlockVectors|HostApiConformance|StateDelta|DeltaAttestRules|StorageLayout)Tests$' --output-on-failure
```
