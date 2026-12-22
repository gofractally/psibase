# Browser proof of work experiment

Build the generator and serve the experiment on localhost.

```sh
cd experiments/wasm-pow
cargo build --locked --release --target wasm32-unknown-unknown --lib
python3 -m http.server 8000 --bind 127.0.0.1
```

Open `http://127.0.0.1:8000/browser/`. The page never mines on load. Click
**Start** to launch its Web Worker. **Cancel** stops between bounded Wasm calls.
The page defaults to zero nonce-gate bits.
The demo shows generated module bytes and code-section payload bytes, plus the
measured average, minimum, and maximum gas across completed Wasm runs.
The example seed and 30-second round are local demo inputs. A deployed network
must provide a canonical seed and round from its accepted chain state.

`protocol.mjs` exports `loadGenerator`, `preparePuzzle`, `mint`, and
`verifyProof` for reuse. A proof binds the network ID, recipient, exact UTF-8
message, seed, 30-second round index, and both difficulties. The message field
should be replaced with the canonical bytes or digest of the real network
claim. The SHA-256 gate is checked before generated Wasm is compiled or run by
`verifyProof`. A passing gate's final eight digest bytes become the Wasm i64
input. With `gateBits=0`, every nonce passes the threshold, while the same
domain-separated gate digest still supplies the Wasm input. The final digest
includes the challenge context, nonce, module hash, both output lanes,
seed-specific gas limit, and actual metered gas used. All integers in the hash
transcript are little endian. `fixture.json` and `fixture-gate-zero.json`
freeze positive-gate and zero-gate transcripts for an independent verifier.

The network must check round freshness and reject duplicate proofs.
`verifyProof` verifies the transcript only. It does not decide which head is
authoritative or enforce admission policy.

The experiment allows 0–12 gate bits, 1–12 final bits, 20 bits
combined, 200,000 nonce attempts, 30 seconds, a 34 KiB generated module with
a 16–32 KiB code-section payload, and two million gas. The seed sets a maximum
gas budget. Completed nonces can use different amounts. The displayed range
counts completed calls and excludes incomplete or trapping calls. The worker
reuses one module instance across eligible nonces to exercise the engine's
optimizing tiers. Each `run()` resets its metering globals and fills the
full 64 KiB page anew. Verification uses a fresh instance.

Each completed v3 run calls `env.sha256` twice. The synchronous browser
adapter copies the workload's 65,536-byte page into the separate buffer
at the generator's `checkpoint_ptr()`, calls `checkpoint_hash()`, then
copies the first 32 buffer bytes into the requested aligned slot on the
workload page. The hash includes the original contents of that slot.

Run the integration smoke test from the repository root.

```sh
node experiments/wasm-pow/browser/smoke.mjs
```

The smoke test mines both fixed fixtures, verifies each with a separately
regenerated module, rejects changed outputs and gas, confirms that a failed
positive gate does not reach the generator, and checks cancellation and input
limits. It compares checkpoint results with WebCrypto, confirms two calls
per completed v3 run and checks that every zero-gate nonce runs Wasm.
It also checks that a run with one unit too little fuel leaves the next
exact-budget execution unchanged.

The browser and native verifier use the v3 workload generator with the
experiment's message-bound v1 transcript. Changing the generator changes
the module hash, outputs, gas and possibly the first winning nonce. After
a deliberate change, rebuild the generator and refresh both fixtures
together from the repository root.

```sh
node experiments/wasm-pow/browser/smoke.mjs --write-fixture --write-gate-zero-fixture
node experiments/wasm-pow/browser/smoke.mjs
cargo test --locked --release --manifest-path experiments/wasm-pow/native/Cargo.toml
```
