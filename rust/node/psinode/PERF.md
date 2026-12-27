# Token transfers per second: `psinode-rs` and the C++ `psinode`

Measured 2026-12-02 on one machine (Apple M5 Max, 18 cores, 128 GB, macOS
26.3.1), Rust node at `34c7969e9`, C++ node the frozen reference build
`<home>/psibase-cpp-reference` (psinode 0.29.0, source `1d0510b10`).
Nothing was optimised; this is the measurement.

**Every number in this file predates the run queue's workers** (2026-12-05,
"After the measurement: the run queue's workers" at the end): since then
the speculative first execution of a pushed transaction and its signature
checks run on worker threads (as many as `service-threads`, at most 2), not
on the node thread. The
figures and the thread profile below have not been measured again.

## The answer

As the single producer of a fresh dev chain, pushed signed `tokens::credit`
transfers over 16 keep-alive connections, counted from the blocks, 60 s per
run, four runs each, alternating:

| | C++ `psinode` | Rust `psinode-rs` |
|---|---|---|
| transfers included in blocks per second, median (range) | **433** (260 to 521) | **341** (299 to 386) |
| node CPU per included transfer, user + system | 5.5 ms (4.7 to 5.6) | 2.9 ms (2.6 to 3.2) |
| cores the node used | 2.4 (1.5 to 2.4) | 0.98 (0.97 to 1.00) |
| transfers per block, median of runs | 425 | 1,676 |
| block interval under load | 1.00 s (max 1.22) | 3.9 to 5.2 s: **not held** |
| rejected or expired | 0 | 0 |
| push replies per second (HTTP accept rate, producer the limit) | 430 (256 to 521) | 341 (302 to 387) |
| GET-only requests per second (`/common/tapos/head`, 64 connections) | 3,758 (1,789 to 5,027) | 2,793 (2,414 to 3,185) |
| replay: a fresh node syncing the loaded chain, transfers per second | 1,318 (699 to 1,653) | 1,633 (1,204 to 1,836) |
| replay: node CPU per transfer | 0.84 ms (0.74 to 1.31) | 0.60 ms (0.53 to 0.75) |

The Rust node sustains about 0.8 of the C++ node's rate. **The machine was
never quiet** (load average 13 to 31 during every run, other sessions
building), the C++ range is a factor of two wide and the two ranges overlap,
so the ratio is good to perhaps +-25 %, not better. What does not depend on
the noise: the Rust node does the same work in about half the CPU time per
transfer, on one thread that is 100 % busy; the C++ node spreads it over nine
threads and is limited by its block thread, 90 % busy. Replaying blocks, with
no HTTP in the way, both are three to five times faster and the Rust node is
the faster one.

## Builds

* **C++**: `CMAKE_BUILD_TYPE=Release`, `-O3 -DNDEBUG` (assertions off),
  engine `wasmtime` (`PSIBASE_VM_BACKEND=WASMTIME`); its wasmtime is fork
  revision `64fad474`, version 51.0.0, built by cargo in release.
* **Rust**: `cargo build --release --offline -p psinode -p psinode-replay` in
  `rust/node/psizam` (rustc 1.100.0). The workspace has no `[profile.release]`
  and there is no cargo config or `RUSTFLAGS`, so cargo's release defaults
  apply: `opt-level = 3`, `debug-assertions = false`, `overflow-checks =
  false`, `lto = false` (thin local), `codegen-units = 16`, `panic = unwind`,
  no debug info. The same wasmtime revision and version (`Cargo.toml`).
  Every earlier run of this node was a debug build.
* **Load generator**: `cargo build --release --offline -p psibase-load` in
  `rust/`.

## Method

`live/tps_bench.py` (standard library only) does everything; its head
describes each step. One `run`:

1. A node in a new directory under `--work`. Both get the same config file
   and the same command line: `-p prod --key <block key> --p2p --host
   psibase.localhost -l <unix socket> -l 127.0.0.1:<free port>
   --usage-metering off --ui-events off`, `service-threads = 4` (what the
   installed `config.in` has), loggers at `info`. Each has its own cache of
   compiled services, warm after the first boot (`PSIBASE_NATIVE_AOT_CACHE`
   for the C++, `--artifacts` for the Rust; `PSINODE_RS_PREFIX` names the C++
   build so both install the same node-local services).
2. `psibase boot -p prod --block-key <key>`: the dev chain (DevDefault, 70
   packages) from the C++ build's packages, so the same service wasm on both.
3. 16 accounts with one secp256k1 key (auth-sig, verify-k1). The dev chain
   bills resources, so each gets 500,000 psi of fuel from the producer's
   treasury (a `tokens` transfer to `vserver.<account>.fuel`). The first
   creates a token of the `tokens` service, takes its NFT, mints, and credits
   the others, who debit.
4. `psibase-load --mode push --duration 78 -c 16 --ring --signers 4`: signed
   `tokens::credit` of 1 unit from each account to the next, a memo per
   transaction (`load <run id> <n>`), 16 in flight. Signer threads keep a
   queue of 4,096 signed transactions full while the connections push
   (`sustained` in `rust/psibase-load/src/main.rs`; new for this). 15 s
   warm-up, 60 s window, 3 s tail.
5. Counting: the blocks are those the producer logged as produced inside the
   window; the transactions in each are read from the log of a node that
   synced them (`Validated block: N transactions`), less the one transaction
   every block has that is not a transfer (an idle block has exactly 1).
   Check, in all 8 runs: transfers in the blocks of the whole load = replies
   the client counted, to the transaction (e.g. 33,820 = 33,820). CPU is
   `ps -o utime,stime` of the node at both ends of the window.
6. A GET-only run (20,000 requests, 64 connections) for HTTP alone.
7. Replay: a fresh C++ node, then a fresh Rust node, each started with
   `--peer <producer socket>` and timed over the blocks of the load (first
   to last `Accepted block` line; they execute one block after the other, so
   wall time and the nodes' own `Validated block ... ms` agree within 1 %).

Commands (from the repository root; `B` is the C++ build):

```sh
(cd rust/node && cargo build --release --offline -p psinode -p psinode-replay)
(cd rust && cargo build --release --offline -p psibase-load)
T="python3 rust/node/psinode/live/tps_bench.py --build $B --work /tmp/psibase-tps-final"
for n in 1 2 3 4; do for impl in cpp rust; do
  uptime
  perl -e 'alarm 580; exec @ARGV' $T run --impl $impl --label r$n --connections 16 --seconds 60 --warmup 15
done; done
# where each node stops taking more (short loads on one chain):
perl -e 'alarm 590; exec @ARGV' $T sweep --impl cpp  --connections-list 1,2,4,8,16,32,64 --seconds 12 --warmup 4
perl -e 'alarm 590; exec @ARGV' $T sweep --impl rust --connections-list 1,2,4,8,16,32,64 --seconds 12 --warmup 4
# profiles (15 s of `sample` inside the window; not counted as runs):
perl -e 'alarm 500; exec @ARGV' $T run --impl rust --label prof --connections 16 --seconds 40 --warmup 10 --followers '' --gets 0 --sample 15
$T profile /tmp/psibase-tps-final/rust-prof.sample.txt
# the block log replayed by psinode-replay as well:
perl -e 'alarm 580; exec @ARGV' $T run --impl cpp --label replay --connections 16 --seconds 30 --warmup 10 --snapshot-replay
```

Judgment calls: 16 connections because both nodes are on their plateau there
(below); a block signing key on both (a producer has one, and
`create-snapshot` needs signed states), so what the producers authorize is
signed with it; `service-threads = 4`, though the C++ default without a
config file is 1 (4 runs of 20 s each: 393 to 495 replies/s with 1, 336 to
420 with 4: no gain from 4, if anything a loss inside the noise); the
`tokens` service's `credit`, as asked, not `tokens::transfer`, which is
what moves the chain's own token; a fourth pair of runs after the third C++
run came out at 260 (its follower was also at half speed: the machine, not
the node).

## Runs

Load is the 1-minute load average before the run / at the start of the window
/ at its end. Replay columns: the C++ follower, then the Rust follower, of
that chain.

| run | included/s | blocks | per block (min..max) | interval median (max) | CPU ms/transfer (user + sys) | cores | p50 reply | GET/s | load | replay C++ | replay Rust |
|---|---|---|---|---|---|---|---|---|---|---|---|
| C++ 1 | 417.2 | 60 | 397 (336..540) | 1.00 (1.02) | 5.62 (2.56 + 3.06) | 2.35 | 35 ms | 3,615 | 26/24/24 | 1,258 | 1,204 |
| Rust 1 | 354.0 | 11 | 1,821 (1,551..2,156) | 5.18 (5.22) | 2.75 (1.59 + 1.16) | 0.97 | 41 ms | 3,185 | 20/17/17 | 1,653 | 1,741 |
| C++ 2 | 448.1 | 60 | 453 (341..547) | 1.00 (1.02) | 5.37 (2.37 + 2.99) | 2.40 | 32 ms | 3,901 | 17/29/24 | 1,462 | 1,706 |
| Rust 2 | 386.3 | 14 | 1,653 (1,550..1,806) | 4.30 (4.36) | 2.59 (1.50 + 1.10) | 1.00 | 39 ms | 2,949 | 18/25/16 | 1,341 | 1,745 |
| C++ 3 | 260.1 | 60 | 173 (78..520) | 1.00 (1.22) | 5.63 (2.65 + 2.98) | 1.47 | 34 ms | 1,789 | 14/15/28 | 699 | 1,560 |
| Rust 3 | 327.1 | 15 | 1,305 (1,158..1,346) | 3.93 (3.95) | 3.04 (1.78 + 1.26) | 0.99 | 47 ms | 2,414 | 18/17/14 | 1,534 | 1,553 |
| C++ 4 | 520.8 | 60 | 546 (264..598) | 1.00 (1.03) | 4.67 (1.98 + 2.69) | 2.43 | 27 ms | 5,027 | 15/13/14 | 1,295 | 1,836 |
| Rust 4 | 298.6 | 11 | 1,699 (623..1,817) | 5.21 (5.27) | 3.24 (1.89 + 1.36) | 0.97 | 46 ms | 2,637 | 13/13/18 | 725 | 1,394 |

No transaction failed, expired or was rejected in any of these runs.

**The client was not the limit.** It used 0.07 to 0.11 of a core; its
connections waited for a signed transaction 0.01 to 0.02 % of the time (the
queue was always full: 4,100 more prepared than sent); and the same client
got 1,800 to 5,000 GETs per second from the same nodes, 7 to 10 times the
push rate of the same run.

**Where each node stops** (replies per second; one 12 s load per point on one
chain, so each number is a single noisy sample):

| connections | 1 | 2 | 4 | 8 | 16 | 32 | 64 |
|---|---|---|---|---|---|---|---|
| C++ | 326 | 540 | 502 | 468 | 465 | 475 | 273 |
| Rust | 224 | 360 | 320 | 319 | 373 | 326 | 307 |

A push is answered when the transaction has been applied, so the number in
flight is the number of connections. Both nodes are saturated from 2
connections on. With more in flight neither gets faster and the C++ gets
slower: in an earlier sweep (`service-threads` 1) 592 at 8, 312 at 64, 176 at
256, 137 at 512 and 1,024, 92 at 2,048 with 319 client timeouts; the Rust
node 254 at 8, 192 to 219 at 32 to 128, 185 at 1,024 (one transaction timed
out). The machine's load average also rose to 100 during those sweeps, so
the deep-queue numbers are a lower bound and the cause was not looked for.

**Replay by `psinode-replay`** (one run, a C++-produced chain, from `psibase
create-snapshot --blocks`): 16,182 transfers in 10.0 s, 1,613 per second,
9.3 s of CPU; block ids and the signed state checksum equal, and the state
equal to the C++ node's row for row (20,512 rows). The followers of that
chain: C++ 1,329 per second, Rust 1,297.

## Why they differ

**1. One thread against nine.** A pushed transfer is worked on three times:
`x-http::serve` takes the request (and `r-transact` checks it), a posted run
of the run queue executes it speculatively, and the block executes it, with
`r-transact`'s `nextTransaction` and `onTransaction` callbacks around it. In
the C++ these are different threads; profile of the C++ node under this load
(`sample`, 15 s, 2.61 cores on CPU):

| C++ thread | busy | share of the process's CPU |
|---|---|---|
| main (blocks: the transaction loop) | 90 % | 34.5 % |
| 4 x `WasmThreadPool` (`callRun`: the run queue) | 25 % each | 38.0 % |
| 4 x `http-N` (`handle_request`, `execServe`) | 14 % each | 21.6 % |
| `EventIndexer::run` | 10 % | 3.9 % |

On the main thread, of its busy time: `ForkDb::pushTransaction` 80.8 %,
`callOnTransaction` (inside it) 26.5 %, `callNextTransaction` 16.1 %.

In `psinode-rs` all of it is the one loop of `run.rs` ("Threads" in
NOTES.md): its main thread was on CPU in 11,710 of 11,738 samples, the
process 1.05 cores. So the C++ ceiling is its block thread, about 2.4 ms per
transfer (90 % busy at the 369 per second of the profiled run), and the Rust
ceiling is everything, 2.9 ms per transfer. The
part of the Rust thread's time that is on the native stack (34 %; the rest is
on the wasm stack, where `sample` loses the caller) splits run queue 36 %,
block path 43 %, HTTP 21 %: the same proportions as the C++ threads.

**2. What the time goes to is the same on both, and it is not the
transfer.** Classes by nearest named frame (`tps_bench.py profile`):

| | C++ main thread | C++ process | Rust main thread |
|---|---|---|---|
| instance creation (`Instance::new_started`: pool slot `mprotect`, data segments copied in) | 32.2 % | 33.9 % | 18.3 % |
| instance end (`reset_with_anon_memory`: the pool slot wiped by `mmap`; store dropped) | 26.4 % | 23.4 % | 23.7 % |
| wasm code of the services | 16.6 % | 13.8 % | 20.6 % |
| database (psitri) | 7.3 % | 9.2 % | 13.1 % |
| wasmtime runtime (calls, trampolines, linking, lookups) | 2.6 % | 1.8 % | 6.9 % |
| other native code of the node | 4.6 % | 3.3 % | 5.9 % |
| http, json, sockets | 0.9 % | 7.2 % | 0.8 % (2.6 % of the process: the I/O thread) |
| logging | 1.0 % | 1.1 % | 1.2 % |
| signature verification in native code | 0.0 % | 0.0 % | 1.5 % (`k256`: `Prover::prove` from `flush_production`) |
| sha256, merkle, state checksum | 0.1 % | 0.1 % | 0.4 % |

Top self-time symbols are the same three on both: `__mmap` (22.5 % C++ main,
22.7 % Rust), `_platform_memmove` (24.2 %, 17.9 %), wasm code (16.9 %,
20.9 %). A transfer on the dev chain was some dozens of service calls
(transact, vserver's billing five times, accounts, auth-sig, cpu-limit,
diff-adj, tokens, events: measured before the adjuster moved into billing,
which calls `diff-adj` no more), each a new instance, in each of the three
passes.
Transaction signatures are verified by the verify-k1 service in wasm (in the
C++ follower's own account of a block: signatures 6.0 %, execution 91.3 %,
commit 2.7 %). State checksums, HTTP parsing and the compile cache (warm: 3
modules compiled in a run, 45 loaded) do not show.

**3. The C++ pays more per transfer for running it in parallel.** 5.5 ms
against 2.9 ms, and the difference is mostly system time (3.0 ms against
1.2 ms): the `mmap` and `mprotect` of every instance, issued from nine
threads of one process. Not verified beyond that arithmetic.

**4. Replay**: the Rust node is the cheaper one (0.60 ms against 0.84 ms of
CPU per transfer). Its production overhead is entirely the ingestion path.

## The block timer is starved (a defect this found)

Under load `psinode-rs` produces a block every 3.9 to 5.5 s, not every
second (idle, or with one connection: 1.00 s). `on_deadline` takes 0.1 % of
the thread, so the timer is not slow, it is not called. In `run.rs` the
deadline arm of the loop's `select!` is a new `sleep_until(node.next_deadline())`
every pass, and `next_deadline` answers `Instant::now() + (block_timer -
SystemTime::now())`: once the timer is due that is "now", which tokio rounds
up to the next millisecond, so the sleep is pending when first polled, a job
of the HTTP queue (always ready under load) wins the pass, and the sleep is
dropped. A small model of exactly this loop (biased `select!`, the
deadline recomputed each pass, a queue that is never empty, 3 ms jobs; tokio
1.54.1 as in the lock file) fired its 1 s timer 0 times in 12 s; with the
deadline kept as one fixed `Instant` it fired 11 times, 1.001 to 1.003 s
apart. The transfers are not lost or slowed by it (they are applied as they
arrive and answered in 40 ms); the blocks are 4 to 5 times larger and later.

## The three changes most likely to move the Rust number

1. **Take `serve` and the run queue off the execution thread**, as the C++
   does with 4 HTTP and `service-threads` threads. Evidence: the thread is
   100 % busy; 57 % of its attributable time is run queue and HTTP; block
   execution alone costs 0.60 ms of the 2.9 ms per transfer. If the split of
   the native-stack time holds for the whole thread, the block path is about
   1.25 ms per transfer, a ceiling near 800 per second (an estimate from
   those proportions, not a measurement).
2. **Make an instance cheaper to start and end, or start fewer.** 42 % of
   the Rust thread (57 % of the C++ process) is creating instances and wiping
   their pool slots; the transfer's own wasm code is 21 %. It is the shared
   engine configuration, so it would move both nodes; the system-call half
   of it is macOS behaviour (see below).
3. **The Rust node's own overhead around the engine**: wasmtime runtime
   6.9 % against 2.6 % on the C++ main thread (`Linker` instantiation and
   `Module::imports` by name, `string_pool`, `func_loc` at every
   instantiation), database 13.1 % against 7.3 %, and 1.5 % signing with the
   block key in `flush_production` on a chain with one producer. Together
   around a tenth of the thread.

And the block timer above, which moves block times rather than this number.

## Not comparable, not verified

* **Noise.** Load average 13 to 31 in every run (the limit asked for was
  about 10; it was never reached in the two hours this took). Runs alternated, so both
  sides saw it, but four runs do not average it out: see C++ 3 and the
  replay of Rust 4.
* When these runs were made the C++ node logged 3.6 `info` lines per
  transfer (`Transaction succeeded`, `x-http::serve succeeded`, `Handled
  HTTP request`), the Rust node 1. Since gofractally/psibase#2401 those
  lines are `debug` in both nodes and neither logs a line per transfer at
  the default filter (one `Chain activity` line a minute instead); the
  bench's filter adds the block channel, for the `Produced block` lines it
  times blocks by. The figures above have not been measured again.
* The C++ node runs an event indexer thread and has the socket and usage
  machinery the Rust node lacks; `usage-metering` and `ui-events` were
  turned off on both for that reason, `transaction-traces` was left at its
  default (on; the Rust node reports the option as not implemented).
* macOS only. On Linux wasmtime resets a pooled memory with `madvise` and
  maps images copy-on-write, so the largest class in both profiles may be
  much smaller there, and the ratio different. Not run on the x86 server.
* One producer, no peers during the load, 16 senders, a small state,
  `database-sync = none` (the default).
* Whether a credited account takes the credit at once or it stays pending
  was not looked at; it is the same service code on both.
* `sample` cannot walk from the wasm stack back to the native one in the
  Rust node, so its time is not split by activity directly (the 36/43/21
  split is of the native-stack third).
* The profiles are of separate, shorter runs with `sample` attached (C++ 369
  replies/s, Rust 317 during them).
* The C++ follower always ran before the Rust one; `psinode-replay` was
  timed once.
* Why both nodes slow down with hundreds of transactions in flight was not
  investigated, nor was the C++ node's reason for the extra system time.

Raw results of these runs (JSON per run, the two `sample` reports) were left
in `/tmp/psibase-tps-final`.

## After the measurement: the block timer

The starved block timer found above is fixed in `run.rs` (the loop looks at a
deadline that has passed against the clock at the top of every pass, before
anything else but a signal). One run of the same load on the fixed node, on a
machine far busier than during the measurement (load average 64 to 77, so the
rate is not comparable): 40 blocks in the 40 s window, block interval median
1.001 s (0.978 to 1.022), 17,005 transfers accepted in 53 s, none failed. The
numbers in the tables above are from before the fix and have not been
measured again.

## After T32 phase 2 (2026-12-03): queries off the node thread

`psinode-rs` now serves read requests on `service-threads` service threads
and query workers (`../psinode-http/NOTES.md`, "Phase 2 as built"); a
pushed transaction still executes whole on the node thread. The same
measurement, the two nodes alternating (`service-threads = 4`), is in
"Phase 2: measured", section 6, with the table of the runs. In short:

* **transfers per second: unchanged relative to the C++ node.** Rust 298,
  332 and 428 a second against C++ 357, 422 and 594 in three pairs of runs
  (ratios 0.83, 0.79, 0.72; it was 0.79), the last pair on a quiet machine
  (load average 7 to 10); one more pair ran at a load average of 79 to 106
  and both nodes dropped transactions as expired. The node thread is still
  the one core this load saturates: phase 3 (the first execution of a
  pushed transaction off the node thread) is what addresses it;
* **read requests while the node takes transfers** (16 connections each):
  `GET` 3,416 a second and GraphQL 2,428 with four service threads,
  against the C++ node's 1,698 and 766, the Rust node taking 199 transfers
  a second meanwhile against the C++ node's 260;
* **read requests alone** (64 connections; the quieter of two series):
  3,784 `GET`s a second with one service thread, 5,749 with two, 5,978
  with four, fewer with eight: every thread that runs queries slows the
  others through the instance pool's `mmap` and `mprotect` (the cost "Why
  they differ" found for transfers, here in parallel). The C++ node's
  four HTTP threads: 4,972 and 5,364. GraphQL: 1,505, 2,694 and 3,326
  against about 1,500. (On the loaded machine: 2,144 and 3,146 `GET`s with
  one and four threads against 2,353 and 3,825.);
* block interval under each of these loads: 1.00 s, worst 1.04 s.

## After the measurement: the run queue's workers (2026-12-05)

Change 1 of "The three changes" above, its run-queue half
(gofractally/psibase#2277, first step; `NOTES.md`, "Threads", "The run
queue's workers"). Not measured: the numbers above are from before it.
What runs where now, for a pushed transfer:

| | thread |
|---|---|
| the request (`x-http::serve`, `r-transact` taking the transaction and posting its runs) | node thread, as before |
| the verify run of each claim (`verify-k1`'s `verifySys`) and the speculative run (`transact::execTrx`) | a worker of the run queue (`run-N`: as many as `service-threads`, at most 2), on the head the worker reads when the run starts |
| the continuations of those runs (`r-transact::onVerify`, `onSpecTrx`: node-local rows, the queue for the producer) | node thread, when the result returns |
| the block: `nextTransaction`, the transaction's execution, `onTransaction`, the reply | node thread, as before |

So of the three passes "Why they differ" counts (request, speculative run,
block), the second has left the node thread, and with it the signature
checks, which the block does not repeat (the verify token). The first and
the callbacks around the third are what the C++ node has on its `http-N`
threads and its main thread; here they are still the node thread's.
