# Native verifier experiment

This is an isolated verifier for the browser proof format in
[`../browser/protocol.mjs`](../browser/protocol.mjs). It does not modify or
integrate with live psibase consensus or transaction validation.

`RoundCache::install(round, seed)` generates and decodes one Wasm module for an
installed round, retains at most four rounds, and rejects a different seed for
an already installed round. A `RoundVerifier` checks message-bound claims with
`verify_claims`, where every `(Challenge, Proof)` pair has its own context hash
and all pairs share the compiled module. For every claim, it checks the SHA-256
gate first. Passing claims run in a fresh Wasmi store and instance, so Wasm
memory and globals do not carry across claims. The verifier recomputes both
output lanes, **actual nonce-dependent gas used**, and the final hash.
`gas_limit` is the upper bound. The claimed `gasUsed` must be in `1..=gas_limit`
and equal the recomputed value. Batches accept at most 1,024 claims
and use at most four worker threads. Results preserve input order. The
synthetic benchmark repeats one challenge but hashes its context per claim.

The verifier and `interpreter_timing` example share a Wasmi implementation
of the v3 workload's `env.sha256` import. It accepts only a single 65,536-byte
page starting at offset zero and a 32-byte aligned output within that page.
The host uses `sha2` to hash the complete page before replacing the output
slot. Both checkpoints are included in the execution timing.

The caller must install **only** the network's canonical finalized round and
supply each canonical challenge from network policy, including network ID,
recipient, message, and difficulty. It must not accept a claimant-selected
challenge. The caller must separately enforce round freshness and claim replay
protection. This experiment accepts those values as inputs.

Run the cross-runtime fixture tests from this directory.

```sh
cargo test --offline
```

Measure verifier throughput with either browser-generated fixture.

```sh
cargo run --release --offline -- ../browser/fixture.json 10000
cargo run --release --offline -- ../browser/fixture-gate-zero.json 10000
```

The benchmark uses synthetic repeats of one fixture proof to isolate
verification throughput. An actual network must reject duplicate submissions.
It includes module generation and decoding time separately, then measures
parallel valid proofs, gate-passing proofs with a false output claim, and gate
rejects. The zero-gate fixture returns `null` for the two gate rejection
timings because every nonce passes that gate. The per-claim figures measure
**amortized throughput** with up to four workers. They exclude JSON parsing,
networking, round lookup, or replay-cache work.

A canonical challenge may set `gateBits` to zero. The verifier still hashes
the context and nonce for the Wasm input, but every candidate then reaches
Wasm after the cheap claim bounds check. An ingress layer needs admission
limits and a bounded queue before verification. It should distinguish
stale rounds, mismatched contexts, invalid claims and local execution
failures when deciding whether to disconnect a peer. The zero-gate fixture is
`../browser/fixture-gate-zero.json`.
