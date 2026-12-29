# Cross-engine PoW checks

## Dynamic batch verification in Psizam

Use Node 22+ and the repository Rust toolchain. Run these commands in `experiments/wasm-pow`.

```sh
cargo build --release --locked --target wasm32-unknown-unknown --lib
generator=target/wasm32-unknown-unknown/release/pow.wasm
node bench/verify-batches.mjs "$generator" 21
PSIBASE_VM_VERSION=0 node bench/verify-batches.mjs "$generator" 21
```

The first argument can also be a [WasmPow.psi](../../../packages/user/WasmPow/README.md#build-and-test) file. In that case the script uses `unzip` to extract its browser generator. With no arguments the script uses the local generator above and takes three samples per batch size.

V8 mines 100 winning nonces using a public ticket with all 32 seed bytes set to 1, difficulty 4, owner 1 and sequence 7. The Rust harness builds the batch program with `pow::generate_batch`, the same generator as the `--batch` CLI. Each call passes the 49-byte ticket and an ascending list of little-endian 64-bit nonces to [Psizam's dynamic engine](../../../rust/node/psizam/src/engine/dynamic.rs). The budget is 4,000,000 fuel per share, including native SHA-256 calls.

V8 computes the expected 94-byte result independently. The harness checks every byte of the ticket, count, summed weight, best nonce and best digest for every timed run. It also checks all 100 winners individually and rejects an altered seed, a truncated nonce, duplicates, descending order, 101 shares, zero shares, an empty owner, out-of-range difficulty, a legal but missed target, a tampered losing nonce and insufficient fuel. A separate check runs chain admission on 257 batch programs and module admission on the corresponding browser workloads.

The first 100-share call includes engine startup, admission, compilation and execution. Warm calls reuse compiled code. Both timings include hashing the program for cache lookup, creating a fresh instance, evaluating and scoring every nonce, returning the result and dropping the instance. They exclude program generation, mining, file I/O, comparison with V8, the outer [`verify-wsm` service](../../../packages/system/VerifyWasm/service/src/lib.rs), watchdog and transaction processing. Thread CPU time excludes work done by other compiler threads.

### Local batch timings

Apple M5 Max with Wasmtime revision `247586ca11665d00f79027e317dcf1914e2de5cf`. The browser generator SHA-256 was `4b9b05e4ad19a0f0937a6e4da56939a05b3f7d9953849c07e77a3ec8cc1b6797`. The browser code section was 32,707 bytes. The complete batch program was 33,810 bytes, at the top of the observed 18,418–33,810 byte range. A binary search found the minimum passing budget for these 100 shares was **330,988,380 fuel** under both VM profiles, 82.75% of the 400,000,000 limit. This measures one batch and does not establish a worst-case bound.

The first 100-share batch took **45.313 ms wall time** on VM 1 and **56.763 ms** on VM 0. Each warm result below is the mean of 21 samples after two warmups. The runs alternated ascending and descending batch sizes. Other builds were active on the machine and contributed to variation in wall time.

| Shares | VM 1 thread CPU (ms) | VM 1 wall (ms) | VM 0 thread CPU (ms) | VM 0 wall (ms) |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.382 | 0.407 | 0.448 | 0.498 |
| 2 | 0.725 | 0.790 | 0.856 | 0.972 |
| 4 | 1.377 | 1.447 | 1.649 | 1.906 |
| 8 | 2.700 | 2.801 | 3.185 | 3.609 |
| 16 | 5.446 | 6.235 | 6.356 | 7.186 |
| 32 | 10.836 | 11.572 | 12.448 | 14.384 |
| 100 | 34.447 | 36.845 | 38.734 | 45.004 |

### Fuel bound for the current generator

The [workload](../src/lib.rs) and [batch wrapper](../src/batch.rs) have bounded loops. The pinned Wasmtime fuel schedule charges at most one per ordinary operator, one per function entry and an additional unit per byte for `memory.copy` and `memory.fill`. The dynamic host charges 500 per call, 10 per byte hashed and one per byte copied. The following estimate charges even the shared batch setup to each nonce.

| Work per nonce | Conservative calculation | Fuel |
| --- | --- | ---: |
| Fill, two sweeps and fold | 8,192 words × (19 + 2 × 37 + 24) operators, including loop tails | 958,464 |
| Helper calls | 96 rounds × 63 helpers × 200 units | 1,209,600 |
| Native SHA-256 | 4 × 500 + 10 × (2 × 65,536 + 2 × 128) bytes | 1,315,280 |
| Remaining work | Scoring, winner selection, loop control, setup, I/O and copies | 50,000 |
| **Total** | **88.34% of the 4,000,000 allowance** | **3,533,344** |

The helper count varies with seed. Each helper executes the same 14 step types in a different order. Counting both branch arms, even the failure paths, gives 192 units including the caller's 12 precharge and 14 dispatch operators, one function entry, one initial load, 42 step prefixes, 89 non-branch operators, 32 branch operators and the final end. Both short SHA-256 transcripts fit within 128 bytes each.

The remaining work includes at most 24 binary search steps of 28 byte multiplications each, bounded by `24 × (28 × 32 + 64) = 23,040` operators. Winner comparison takes at most `32 × 64`, round control at most `96 × 16`, and the four page-loop setups, two checkpoint bodies, outer loops, service setup and other straight-line code together fit within 4,096. Input and output cost at most `3 × 500 + 849 + 94`. Three ticket copies, a digest fill and a best-digest copy add at most 211 byte charges. These bounds leave room in the 50,000 allowance.

As a regression check, each run sweeps seeds with first byte `00` through `ff` and 31 zero bytes. It mines a V8 winner at each of the 31 helper counts and includes all seven seeds with 63 helpers. Among those 37 single-share batches, both VM profiles gave the same highest minimum of **3,315,175 fuel**, for seed `55` followed by 31 zero bytes. Revisit the arithmetic if the generator or fuel schedule changes.

## Cross-engine generator and raw workload

Build the generator from `experiments/wasm-pow`:

```sh
cargo build --release --target wasm32-unknown-unknown --lib
node bench/run.mjs
```

`run.mjs` uses `target/wasm32-unknown-unknown/release/pow.wasm` by default. Pass another generator path as its first argument. Set `JSC` to another JavaScriptCore shell path. `POW_BENCH_WARMUP` and `POW_BENCH_REPETITIONS` control warmup calls and measured reused-instance calls per nonce (both default to 100; repetitions must be at least 20 for a useful p95).

The benchmark executes six 32-byte seeds in Node/V8 and, when present, the macOS system JavaScriptCore shell. `low-code` (`1d` followed by zero bytes) and `high-code` (`15` followed by zero bytes) represent the measured code-size endpoints of the current variable-helper generator. For each seed it checks identical generated module bytes across repeated generation and fresh generator instances; exact byte equality across engines; the generated module's output lanes, gas count, and completion state for five distinct nonces; an exact gas budget; one unit less gas; and repeated runs on one instance.

It reports the full generated module size separately from the code section payload size (section 10 contents, excluding its section ID and length field). Full-run gas average/min/max and sample size use a separate sweep of 64 distinct deterministic nonce inputs, each run once at the module's gas limit. The runner checks the sample count and recomputes the summary from those records; Node and JavaScriptCore must agree on each sampled nonce's output and gas. It requires gas to vary within every seed's sample. This sweep does not add warmup, repeated timing, or exact-budget checks; those remain on five representative nonces. It times generator compilation and instantiation, module generation, generated-module compilation and instantiation, the first run, and the median and p95 of measured reused-instance runs. The displayed `warm/compile` ratio is warm median run time divided by generated-module compilation time. It checks each module with `wasm-validate` when available.

The displayed run timings use nonce 0, after the stated warmup count. The p95 uses the nearest-rank value of the measured calls. A first call can include lazy code compilation; later calls may trigger new JIT tiers, so warmup does not guarantee the final optimized tier. Compare first-call and warm timings, and repeat the benchmark when using the ratio to tune workload size. This measures engine shell behavior, not browser scheduling or page responsiveness.

For v3, Node hashes the guest page via its native crypto library. The JavaScriptCore shell uses the synchronous RustCrypto helper in the generator. Their timings include these different host implementations. Wasmtime CLI compilation is checked when installed. Its CLI cannot link the custom host import, so only older import-free versions also run there.

## Chrome worker and full-page benchmark

Build the generator above. Run from `experiments/wasm-pow` with Node
22.13 or later, Chrome and `playwright-core` available on the Node module
search path. A private loopback server provides an isolated worker, the
generator and the app's actual `host.ts` adapter and `pow.ts` evaluation code.

```sh
node bench/browser-memory.mjs --all-sizes --out target/checkpoint-v3-sweep.json
node bench/browser-memory.mjs --baseline target/pow-v2.wasm --out target/comparison.json
node bench/browser-memory.mjs --sync-host --out target/checkpoint-v3-sync.json
```

The optional comparison takes a previously saved generator as its baseline.
Each version uses the first seed prefix for each chosen helper count,
followed by 31 zero bytes. The default compares 33, 47 and 63 helpers.
`--all-sizes` selects every observed count. `--smoke` shortens the run.

The default v3 path suspends the guest while WebCrypto computes each
checkpoint if supported. Use `--sync-host` to force the portable host.
Each worker warms up with 512 full attempts, then separately times Wasm
calls including both checkpoints and full attempts with the same inputs.
The full attempt adds both outer WebCrypto hashes, export reads, validation
and transcript construction.
Timing excludes worker setup, reel animation, score calculation, networking
and wallet actions. The script checks digest and gas determinism on reuse.
The report records individual samples and means over 16-call groups.
See [checkpoint results](checkpoint-results.md) and [prior baseline](memory-results.md).

## Crossover benchmark

Run `node bench/crossover.mjs [generator.wasm] [--out OUTPUT_PARENT]` to write six generated modules and `report.json` into a printed output directory. `--out` creates a unique `run-*` child under the chosen parent; without it, the output remains in a temporary directory. The report gives the absolute module path and seed bytes for each workload, plus `nonces.txt` containing the exact timed nonce sequence `0..255`. Module generation happens before the timed engine probes and is excluded from their measurements.

For each engine and module, the probe times synchronous module compilation, instantiation, the first raw `run(0, gas_limit)` call, and raw calls on the same instance for nonces `1..63`. It reports cumulative compile + instantiate + raw execution through 8 and 64 candidates. It then makes 100 untimed warmup calls with nonces `0..99` and times one warm pass through `0..255`. Output getters and gas/completion checks occur outside each raw `run` timer. `report.json` contains the timing summaries; the per-engine JSON files contain all candidate records and timings.

The engines are Node/V8, the system JavaScriptCore shell, and JavaScriptCore with `--useBBQJIT=false --useOMGJIT=false --useWasmOSR=false` to retain its Wasm interpreter path. The runner requires identical result records across all available engines. Its warm checksum is SHA-256 of the UTF-8 concatenation of 256 lines `nonce,low,high,gas,completed\n`, where nonce is decimal `0..255`, low/high are unsigned 64-bit decimal, gas is decimal `u32`, and completed is `1`. This checksum and the saved modules allow an external executor to use precisely the same inputs. First-call time can include lazy compilation, while the warm path may have reached a different tier.
