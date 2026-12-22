# LuckyBlock on Psibase

LuckyBlock (`wasmpow`) runs a WebAssembly miner in a browser worker. Every spin plays for local points. With a live Psibase ticket, the same search can also earn network shares. Each nonempty round adds the lowest accepted proof digest to a chain of winners. Every five-minute epoch with accepted work allocates **100 POW** in proportion to each account's verified weight. LuckyBlock charges no entry fee. Mining uses CPU and power, and submitting a transaction can incur network costs.

## Playing LuckyBlock

Pull the red handle, press **Spin** or use the space bar. The worker searches for up to three seconds while the reels spin. It checks the deadline before each Wasm run and discards late results.

A **pair in any two positions** earns local points. A **triple** earns a larger award. Three different symbols score zero. The best hash and number of completed attempts determine one result for the whole spin. About 12.05% of spins score points. **Proof details** shows the best hash, nonce, gas, ticket, attempts and payline.

The counter beside **Spin** tracks session points. Points have no cash or token value. The game never deducts points for a spin. More attempts increase the points earned on a win while keeping the same odds across devices.

A live spin can also trigger the **POW jackpot** celebration when one or more hashes qualify for network submission, even if the reels miss. This marks a proof discovery. Only accepted work earns network shares. Open **Rewards** to check your queued and confirmed shares and any claimable POW. A failed, discarded or expired batch leaves your local points intact.

**Auto pull** starts off. Enable it and spin once to repeat, or enable it during a spin. Turning it off lets the current spin finish. **Stop**, opening a machine dialog, hiding the page or changing accounts ends mining and disables automatic pulls. A transaction already sent to the wallet can still complete.

The cabinet uses Three.js for the reels and lever, Canvas 2D when WebGL 2 is unavailable, and Web Audio for mechanical sounds. Use **Mute** in the top bar to silence all effects immediately, including during Auto pull. Use **Unmute** to restore them. The setting persists across reloads when local storage is available.

### Live batches

A batch can span several spins on the same ticket. When a spin finds more proofs than the batch can hold, the browser fills the remaining slots with that spin’s strongest proofs. Earlier queued proofs keep their places.

The browser removes duplicate nonces and sends one signed transaction when it collects **100 proofs** or reaches **five seconds before the hard close**, whichever comes first. **Send now** submits a smaller batch early. **Discard** cancels an unsent batch and switches off automatic pulls. A slow wallet, clock skew or a late block can still cause expiry.

- Stopping a spin leaves previously queued work eligible for automatic submission. Hiding the tab pauses new sends. Returning to the tab rechecks the deadline. Expired work cannot earn credit.
- Closing or reloading the page, or switching accounts, loses unsent work. Keep the page visible until the batch is confirmed.
- If a send fails, check **Rewards** in case the transaction succeeded despite a lost reply. Choose **Retry** before expiry or **Discard** to clear the pending batch. The browser waits for your choice. The same ticket sequence can earn credit only once.

### Local play

Once the app and its WebAssembly generator have loaded, you can play without signing in or connecting to Psibase. Loopback hosts and `?practice=1` always use **Local** mode. A spin without a live ticket uses a fresh local seed and the same scoring rules. Local spins never submit proofs or earn POW, even if you reconnect later.

After building the client plugin, preview the miner from the repository root.

```sh
cd packages/user/WasmPow/ui
yarn build
yarn preview --host 127.0.0.1 --port 8763
```

Open [LuckyBlock](http://127.0.0.1:8763/). The preview serves `../client-plugin/dist/pow.wasm` directly. Run `yarn test` in the UI directory to check the miner and its verifier transcript.

## Work and difficulty

A round lasts 30 seconds of chain time. Both opening and closing are shifted three seconds past the nominal boundary, leaving the previous submission margin intact. For example, the round for 12:00:00 accepts batches until just before 12:00:33, when its successor becomes eligible to open. The browser queues the final send at 12:00:28. The challenge field `expiresAt` is the hard close. There is no overlap between parents and children.

A permissionless `tick` seals the expired round, generates the next batch program and saves its SHA-256 digest. This requires no code installation or change of consensus. Miners request a tick when the challenge is inactive. A clean Files deployment initializes the token on the first tick. Empty rounds add no block. A late tick skips any number of empty rounds without iterating over them. Only accepted shares from the same active round compete. Miners can continue batching throughout the round without losing work to a new leader.

### Linked winners

Each batch supplies its lowest full 256-bit digest. The service keeps the minimum across batches, breaking exact ties by the numeric owner, sequence and nonce in that order. Each sealed block's ID is its winning digest. That digest already commits to the ticket, nonce, Wasm output and actual gas. The next ticket uses the following round seed, with fixed-size fields concatenated in the order shown.

```text
SHA256("psibase-wasmpow/seed/v2\0" || chainId || anchor || roundLE64 || parent)
```

The domain ends with a single zero byte. The three hashes are 32 bytes each. The anchor is the Psibase head block ID observed at opening. The parent is the last sealed winning digest, initially 32 zero bytes. Producers and rollover timing can influence the head used as an anchor.

### What the work witnesses

A winning share provides probabilistic evidence of computation directed at a particular Psibase history. Changing the chain ID, opening head, round number or parent changes the challenge. Copying an old proof cannot earn credit for that new challenge. This depends on the consuming service checking the active round. The generic computation verifier only checks the supplied program, input and output.

Two forks can still share the same open ticket until their anchors or other ticket fields diverge. The head is sampled at opening, so a proof does not attest to later blocks in the same round. A verifier of exported data must check the intended chain ID and authenticate the anchors against Psibase history.

The winner chain records the strongest accepted proof in each nonempty round. It omits the losing attempts and the rest of the accepted batches. A lucky digest alone establishes neither total computation nor a monetary valuation. Rewards use capped multipliers. Psibase consensus gives no extra voting power to a miner.

Psibase determines admission, ordering and finality. The proof links are replayable separately. To inspect the most recently sealed block and read a block by height, query WasmPow GraphQL.

```graphql
{
  powHead { height digest }
  powBlock(height: "1") {
    height round chainId anchor parent seed difficulty ticket nonce digest
  }
}
```

Save the `powBlock` results from height 1 through the head as an ordered JSON array. From `experiments/wasm-pow`, run `node checks/replay-chain.mjs blocks.json`. This verifies the linked seeds, tickets, Wasm results and declared targets even if Psibase has pruned the batch proofs. To check anchor canonicality, difficulty policy and selection of the actual minimum among admitted claims, a reader also needs Psibase history. The application has no separate fork choice or producer network.

The browser compiles one deterministic module per seed and reuses it across attempts. Its generated code section is 16–32 KiB. Each nonce fills all 8,192 words of a 64 KiB page. The v3 workload runs two passes of 48 rounds, sweeping the whole page after each pass. It folds every word into the output. Injected gas charges the paths actually executed. The final digest commits to the work ticket, nonce, both output lanes and gas consumed. There is no preliminary hash gate.

Each pass calls the browser module's sole import, `env.sha256`, once. The initial state derived from the seed and nonce selects the checkpoint round in the first pass. The state after the first sweep selects the round in the second pass. Each checkpoint costs **65,560 gas** and hashes the full page before overwriting a 32-byte aligned slot in that same page. The module mixes all four digest words into its running state immediately. Both the digest and its location affect later work.

Browsers with WebAssembly JavaScript Promise Integration (JSPI) suspend execution while Web Crypto hashes the page. Other browsers use the synchronous RustCrypto implementation in `pow.wasm`. On Psibase the generated service calls the node's native `env.sha256` twice on its own page. Use a node and tester with that intrinsic. Wasmi serves as a reference miner for tests.

### Running the generated Wasm on Psibase

The network installs [VerifyWasm](../../system/VerifyWasm/README.md) once. LuckyBlock uses two ordinary services, `wasmpow` and `wasmpow+1`. A round change updates app state. The next batch can be submitted in the same block as the opening tick.

The client plugin independently generates the same batch program from the ticket seed and includes it in the proof. Psizam checks and compiles the code on a cache miss and starts each batch in a fresh instance. Inside the program, page zero holds the miner's full 64 KiB working set. A second page keeps the ticket, nonces, hash inputs and summary. The node supplies the two page hashes and both outer SHA-256 calls per nonce. The program checks ordering, eligibility and completion and calculates all weights and the winning digest.

See the [generator](../../../experiments/wasm-pow/README.md) and [measured checkpoint timings](../../../experiments/wasm-pow/bench/checkpoint-results.md). Reload miners whenever an app update changes the transcript or program generator.

Difficulty targets **100 accepted proofs per produced block**. A batch of 12 contributes 12 to the rate sample regardless of weight. The controller counts verified nonces once, including in the three-second settlement margin. The target is a controller setting. Live node throughput remains unmeasured.

Difficulty starts at six leading zero bits, with a floor of four and a ceiling of 24. At rollover, an average below 75 proofs per block lowers difficulty by one bit. An average above 150 raises it by one bit. The controller holds steady between those limits, inclusive. Skipped empty rounds ease difficulty toward the floor.

## Local points and network shares

Interpret each 32-byte digest as an unsigned big-endian integer `H`. Smaller values are better. Local scoring uses the smallest value across a spin. A live ticket also lets the worker check each hash against the network difficulty.

### Local points

LuckyBlock uses its own symbols with the three-credit award frequencies from [Bally's model 8200 math sheet, page 1](https://easy.vegas/games/slots/par_sheets/Blazing7s.pdf#page=1). Of 373,248 equally likely outcomes, 44,964 pay **2 to 5,000** base points. Four award the top prize, or one in 93,312 spins. Every displayed pair or triple pays. A miss always shows three different symbols.

Let `H` be the best full digest and `n > 0` the number of completed attempts. The game computes the probability `q` that a spin of that size would find a hash as small as `H` or smaller. Lower indices select larger awards.

```text
q = 1 − (1 − (H + 1) / 2^256)^n
index = min(373,247, floor(q × 373,248))
spin points = base award at index × n / 1,000
```

For a fixed attempt count and independent uniform hashes, this calculation gives every device approximately the same distribution of outcomes. The base award scales with work. A 20-point result earns 10 points for 500 attempts or 40 points for 2,000 attempts.

Across the full table, awards total 1,038,054 base points. That averages **2.7811 points per 1,000 attempts**. Scaling the sheet’s three credits per play to three reference credits per 1,000 attempts gives a theoretical return of `1,038,054 / 1,119,744 ≈ 92.70%`. The three credits are for comparison only. LuckyBlock charges no credits, and this percentage says nothing about POW earnings.

### Network shares

With a live ticket of difficulty `d`, let `K = 2^(256 − d)`. A hash qualifies for submission when `H < K`. The verifier scores each proof independently using exact integer arithmetic. One base reward share is **10,000 weight units**.

```text
H >= K    units = 0
H <  K    units = min(10,000,000, floor(K × 10,000 / (H + 1)))
```

Batch weight is the sum of individually rounded units. Weight rises in steps of 0.0001 share up to the 1,000-share cap. A proof at 304.91% of the network target earns 3.0491 shares if accepted. Neither the spin's attempt count nor its local points enter the network calculation.

## Compact batch format

The browser calls `submit_batch` with one ticket, an array of decimal nonce strings and matching digest hex strings. The plugin sends one `verify-wsm` claim, one proof and one top-level `wasmpow.submit(bestDigest, summary, inputHash)` action. Normal account authentication also applies.

| Object | Layout |
| --- | --- |
| Ticket, 49 bytes | Seed (32 bytes), difficulty (1 byte), owner and sequence (each u64 LE) |
| Input, 49 + 8N bytes | Ticket followed by 1–100 strictly increasing u64 LE nonces |
| Summary, 13 bytes | Count (u8), total weight (u32 LE), winning nonce (u64 LE) |
| Program output, 94 bytes | Ticket, summary and winning digest (32 bytes) |
| Proof | Fuel (u64 LE), code size (u32 LE), batch program, input |
| Claim, 64 bytes | [VerifyWasm commitment](../../system/VerifyWasm/README.md#wire-format) to program, input, fuel and output |

Fuel is 4,000,000 times the count. It bounds the execution of the entire verification program. The workload's injected gas remains part of each share digest. A 100-share batch can total at most 1,000,000,000 weight units.

1. The shared verifier checks the request commitment and runs the supplied program. The program rejects any miss, repeated nonce, wrong seed, invalid count or incomplete run. The verifier checks the output digest.
2. The serial action reconstructs the active ticket from the seed, difficulty, signed sender and next sequence. It checks the claim against the saved program hash and expected output, credits one aggregate weight, advances the sequence once and compares one digest with the current leader. It never traverses the nonces.
3. Psibase [schedules verification per claim](../../system/Transact/src/RTransact.cpp#L1741). The [block processor](../../../rust/node/psinode-native/src/block_context.rs#L1585) can reuse a matching successful verification token. A node lacking a token may still run the verifier synchronously. Nonces within a claim run sequentially.

For the public ticket (seed bytes all 1, difficulty 4, owner 1, sequence 7), nonces 14, 20 and 21 score 11,204, 30,491 and 14,903 units. The claim reports three proofs worth 56,598 units and nonce 20 wins.

### Batch sizing

Each proof carries the full program so a cold node can independently replay it. The observed program sizes ranged from 18,418 to 33,810 bytes. A full batch adds 861 bytes to the program size. Batching amortizes both bandwidth and setup.

In a [local Psizam benchmark](../../../experiments/wasm-pow/bench/README.md), VM 1 averaged 0.407 ms wall time for one warm share and 36.845 ms for 100. These figures cover the dynamic program, including fresh instantiation, and exclude the outer service and transaction processing. The default [verification request](../../system/Transact/src/RTransact.cpp#L1757) budgets 200 ms. Test admission on the target hardware.

### Upgrading existing installations

The proof format, action arguments and state schema have changed. Use fresh app state for testing. There is no automatic migration of earlier rounds or pending batches.

## Claiming rewards and comparing batch costs

The epoch closes three seconds after its five-minute boundary. Each account can then claim its fraction of 100 `wasmpow.POW` once. The service mints on claim. Cumulative rounding distributes exactly 100 POW when all eligible accounts claim. An empty epoch issues nothing. If your account requires deposit approval, accept the pending transfer from `wasmpow` in Tokens.

The reward query reports `shares` and `totalShares` in weight units. It reports `claimableUnits` in token units, with 10,000 token units per POW. A 1,000-share proof increases your fraction of the same pool.

To compare an extra batch with its transaction cost, let `T > 0` be the current total epoch weight, `A` your portion of that total and `B` the additional batch weight. Use the same weight units for all three. Holding everyone else's work fixed, the incremental reward before token rounding is

```text
100 × ((A + B) / (T + B) − A / T) = 100 × B × (T − A) / (T × (T + B)) POW
```

If you already own all the weight, another batch adds zero POW under that assumption. If the epoch is empty, the first accepted batch would earn the full 100 POW if nobody else submits. Other miners can change the final result before close. Batching spreads any fixed submission cost across more proofs, while waiting longer raises the risk of expiry.

Open **Rewards** and scroll to **What is another batch worth?** to try different pool sizes, batch weights and transaction costs. The estimate uses the inputs you provide. It does not control automatic submission.

The [search range model](../../../experiments/wasm-pow/browser/reservations.html) compares crediting every winner with crediting only the strongest proof in a range. It also models a hypothetical reservation fee.

## Build and test

Build the `LuckyBlock` CMake target for a deployable `LuckyBlock.app` folder. See [AppStore instructions](APPSTORE.md) for the release layout and deployment checks. The `WasmPow_ext` target produces a standalone `WasmPow.psi` for package-based test installations.

Set `CARGO_PSIBASE_PSITEST` to this checkout's `psitest-rs` and use a matching package registry with `VerifyWasm`. Run `cargo psibase --manifest-path packages/user/Cargo.toml -p wasmpow test` from the repository root to exercise dynamic proofs, program substitution, replay, linked rounds, token balances and deployment through Files.
