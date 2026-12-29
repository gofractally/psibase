# Psibase Wasm proof of work experiment

A 32-byte seed produces one deterministic Wasm workload for an epoch. The
browser runs Wasm for every nonce by default. The standalone demo also
supports an optional preliminary hash gate. A second SHA-256 digest commits to the challenge, nonce, module hash,
output and injected gas. The browser and native verifier share the transcript.

Build the generator and run the checks from this directory.

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release --target wasm32-unknown-unknown --lib
node checks/page.mjs
node bench/run.mjs
node browser/smoke.mjs
./checks/psibase-admission.sh
cargo test --locked --release --manifest-path native/Cargo.toml
```

Run `python3 -m http.server 8000 --bind 127.0.0.1` and open
`http://127.0.0.1:8000/browser/` to mine and verify a demo proof. Mining runs
in a Web Worker after Start, with a timeout, attempt limit and Cancel button.
See the [browser protocol and fixture](browser/README.md).

The native command emits the generated module to standard output.

```sh
cargo build --locked --release
./target/release/psibase-wasm-pow-experiment \
  0000000000000000000000000000000000000000000000000000000000000000 \
  > target/validator.wasm
```

## Generated workload and metering

The psizam bulk generator provided the model of seeded, well-typed generation.
This emitter controls the instruction grammar and bounds. It feeds the 32 seed
bytes through SHA-256 to initialize a specified xoshiro256** stream. The
v3 workload retains the v2 stream for the helper count, code order and constants for the page
and generated functions. Two passes run 33–63 helpers for 48 rounds each. The helpers
exercise integer arithmetic, shifts, bit counts, division, branches, selects,
linear memory and bounded floating point operations. They update a two-word
state.
Browser modules export one fixed page and import only the Psibase `env.sha256`
function. The generated code has no recursion or Wasm start section. Divisors and addresses are bounded by construction.
Floating point inputs cannot produce NaN or a subnormal in this workload.

### Full-page state

1. Fill all 8,192 aligned 64-bit words in order. The input comes from the
   ticket and nonce hash in the app. A chain of seeded multiply, add and
   rotate operations initializes the entire page even after a prior abort.
2. Run 48 rounds of shuffled helpers. Every helper includes a 16-, 32- or
   64-bit lookup and a separate 64-bit read, update and store. Stored values
   persist across rounds and affect the scalar state as well. After one
   selected round in each pass, hash the entire page through the host.
3. Update the whole page in place. The evolving state selects a starting
   word and an odd stride in words. An odd stride visits all 8,192 indices
   exactly once before repeating. Each update also selects a second word
   using the current word and the preceding result.
4. Repeat steps 2 and 3 using the accumulated page and scalar state.
5. Fold every final word into the two 64-bit output lanes. For a fixed word
   the lane update is invertible, using XOR, multiplication by an odd
   constant, rotation, addition and swap. Holding the incoming state and
   every other final word fixed, a change to any one word must change the
   returned pair.

The workload uses 96 helper rounds in total, down from 132 to budget time
and gas for the page operations. The input and authenticated outputs
determine verification. An equivalent implementation can produce them
without using a Wasm engine. The construction gives a full-page dependency
but makes no proof of a minimum physical memory or execution time.

`node checks/page.mjs` requires WABT. It instruments temporary copies of
the actual modules, checks memory coverage, trace variation, reads of
earlier writes, dirty-page reuse and exact gas, then flips a bit in each
final word in turn. It also checks that the two digest writes affect the
result and that a budget one unit short blocks each individual host call.

### SHA-256 checkpoints

The single imported function has the signature
`env.sha256(data: i32, length: i32, out: i32) -> ()`. All arguments are
byte offsets or lengths. The workload always passes `(0, 65536, out)`.
The host reads the entire original page, hashes it with standard SHA-256
and writes the 32 digest bytes into the same page starting at `out`.
That overlap follows the Psibase host ABI. Copying first or finishing
the digest before the first store gives identical results.

The immutable trigger within a pass is `1 + (low32(high) % 48)` on the
remaining-round counter. In execution order that is round
`48 - (low32(high) % 48)` of the pass. The first selector uses the nonce
input XOR a generated constant. The second uses the high lane after the
first sweep. The changing low lane at the selected round determines
`out = low32(low) & 65504`, an aligned slot in the page. All four digest
words are loaded little-endian. Each state lane combines its pair by XOR
then wrapping addition. The write remains visible to subsequent rounds.

Every completed attempt performs exactly two calls. Each guard prepays
65,560 logical gas units, one per byte and 24 for the call sequence and
digest consumption. The selector and its comparisons are fixed outer loop
control. The host uses no local randomness and elapsed time has no effect
on consensus. Any node can replay both calls from the ticket and nonce.

The [WasmPow worker](../../packages/user/WasmPow/ui/src/miner/host.ts) uses
WebAssembly JavaScript Promise Integration to suspend the guest for the
browser's WebCrypto service when available. The portable path stages the
page at the generator's `checkpoint_ptr()` and runs `checkpoint_hash()`,
which uses RustCrypto SHA-256. The standalone browser experiment uses that
portable path. The generator's staging area belongs to a separate Wasm
instance. The generated workload still has one page.

### Output and metering

The generator exports `memory`, `seed_ptr`, `generate` and `module_ptr`.
The workload exports `memory` and `run(input: i64, fuel: i32)`, which returns the low
output lane. `output_hi`, `gas_used`, `completed` and `gas_limit` report
the high lane, charged gas, completion and full budget. Each run resets the
result globals and fills the entire page before reading it. The generator
emits a budget guard before each helper call. That guard prepays dispatch,
shared work, and the cheaper arm. The expensive arm checks and charges its
additional work on entry. A failed guard returns with completion clear.
Each completed helper charges one unit for dispatch plus one for each
workload opcode executed, excluding structural delimiters, injected meter
instructions and fixed outer control. The fill, each sweep and the final
fold are separately prepaid at entry, charging their fixed setup and all
8,192 iterations including loop bookkeeping. The verifier supplies `gas_limit`,
the upper bound assuming all expensive arms execute. The proof requires
completion and uses the recomputed `gas_used`. These charges are independent
of wall time and the engine's instruction count.

The benchmark separates generation, compilation and execution. Reusing a
module for a round tests warm execution. The first call into a new generator
and the first run of a new module exercise compiler startup. A prover can
use equivalent native code, so browser engine improvements are an indirect
incentive. The benchmark and reference outputs let engine developers measure
changes independently of nonce luck.

The code section is capped at 32 KiB and the full module at 34 KiB.
A sweep of 256 seeds hit all 31 helper counts, with code sections of
17,377–32,707 bytes. Code size measures the compiler input. Gas depends on
the seed's workload and the branch choices for each nonce. Nonces that take
the same number of expensive arms can use the same gas.
The ratio of execution time to compilation depends on the engine, seed
and compiler state. The [benchmark](bench/README.md) reports warm latency,
p95 and first call separately. The browser benchmark also times both
outer hashes. See the [v3 checkpoint results](bench/checkpoint-results.md)
and [earlier page-only benchmark](bench/memory-results.md).

With one module prepared per round, compare cold setup and the first run
with the cumulative execution time through later runs. A six-bit final
target calls Wasm 64 times on average. With the same target, the larger
profiles cost more to solve than the smaller profiles.

`node bench/crossover.mjs --out target/crossover` prepares identical workload
files and measures V8 and JavaScriptCore. The Wasmi comparison accepts those
same files. It reports validation and bytecode translation, instantiation,
and cumulative raw Wasm time through 1, 8 and 64 calls.

```sh
cargo run --locked --release --manifest-path native/Cargo.toml \
  --example interpreter_timing -- target/crossover/run-*/*.wasm
```

Set **Gate zero bits** to **0** in the demo to test verification without a
hash difficulty gate. The protocol still hashes the claim context and nonce
to get the Wasm input. The final target stays the same. Zero gate bits
reduces the cheap hash search and sends every well-formed candidate to Wasm.

## Psibase claim integration

The standalone demo emits raw Wasm with `generate(seed)`. [LuckyBlock](../../packages/user/WasmPow/README.md) uses the same generator and metering in the browser and in a [batch program](src/batch.rs). To emit the latter, add `--batch` after the seed in the native command above.

At each round opening the app calls `generate_batch(seed)` and saves the SHA-256 hash of the program. The client supplies the same program bytes and a ticket with 1–100 winning nonces to [VerifyWasm](../../packages/system/VerifyWasm/README.md). The node checks the Wasm and caches the compiled module by hash and execution policy. One fresh instance handles a whole batch. Page zero contains the original browser workload. Page one holds the batch data, including the 94-byte result. The program calls native SHA-256 for the input, both checkpoints and the final digest of each share. Wasmi is a separate reference miner for tests.

`r-transact` can schedule each claim on a worker through `XRun`. Block processing can reuse a successful verification token when its context matches. It can also run verification synchronously. The objective `submit` action checks a single aggregate against the active program hash, signed owner and sequence. An app round can change without changing the network verification context. See [the Psizam benchmark](bench/README.md).

A header seed can be derived from chain ID, epoch and the canonical block ID
at fixed finalized heights. Thirty finalized blocks is roughly 30 seconds
at one block per second. Producers can influence a block ID before
finalization, and aggregating last round's proofs lets miners choose or
withhold inputs. For stronger unpredictability, fix a finalized anchor
before a designated threshold beacon output is known. Hash chain ID, epoch,
anchor and verified beacon output under a versioned domain. All validators
must agree on the beacon round and how to handle a late output.
[Psibase BFT](https://docs.psibase.io/specifications/blockchain/peer-consensus/bft.html),
[drand threshold beacon](https://docs.drand.love/docs/cryptography/).

With zero gate bits, reserve a bounded verification slot before evaluating
Wasm. Keep at most one proof in flight for each untrusted peer and enforce a
global verification limit. Disconnect a peer after a definitively invalid
proof for an accepted round. Handle stale rounds and local timeouts
separately. Limits on admission across reconnects still matter because a
disconnect occurs after the first verification. Measure verification
capacity and phone solve latency before picking live thresholds.
