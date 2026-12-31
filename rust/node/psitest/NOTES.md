# psitestr: the chain-scenario test host on the Rust node (notes)

Task T30 of `doc/rust-node-port-plan.md`: a port of `programs/psitest/main.cpp`
(2,466 lines) that runs the existing test modules (C++ Catch2 suites and Rust
`#[psibase::test_case]` suites, compiled to wasm) against the Rust node's
execution code. The binary is `psitestr`; it takes the place of `psitest`
wherever one is expected (CTest's `./psitest -v X-test.wasm -s`,
`cargo-psibase test --psitest=PATH`, `psibase create-snapshot`).

"Verified" below means compared with the C++ `psitest` 0.29.0 of
`<home>/psibase-cpp-reference` (run in place, never written to;
its sources are `<home>/psibase-tokens`, whose
`programs/psitest/main.cpp` is byte-identical to this tree's). Everything ran
on arm64 macOS, rustc 1.100.0, offline.

## Result in one paragraph

Every `*-test.wasm` and `psibase-tests.wasm` of the reference build (25
modules, 180 Catch2 test cases) was run under both testers with the same
arguments. All 180 cases have the same verdict and the same report (every
assertion with its expansion, every section and message) up to timings,
addresses and what the tests themselves vary; all 25 exit statuses are equal.
Two Rust service test crates built and run with `cargo-psibase test
--psitest=psitestr`, offline, pass as under the C++ tester with the same
output. `psibase create-snapshot` with `psitestr` gives byte-identical
files to the C++ tool chain's, with and without `--blocks`, and the C++
`load-snapshot` program run by `psitestr` writes a directory the Rust node
starts from. No defect was found in the Rust node's execution or native
functions. Two subsystems the C++ tool gives every test chain did not exist
in the Rust node (the history indexer and the file store of node-local
services); 14 test cases need them, and they were ported in the form the
tester needs.

## What exists

| Where | What | Ports |
|---|---|---|
| `src/main.rs` | the command line, the environment, exit statuses and messages; `run` (the store, the instance, `_start`, the deadline thread) | `main.cpp:2122-2466` |
| `src/engine.rs` | the test module's engine: configuration, artifact key and store, backtraces (`printFrames`, the C++ ABI demangler) | `main.cpp:71-205`, `:917-960` |
| `src/wasi.rs` | the WASI preview 1 subset, 21 functions, and `env.testerExecute`, over the same C library calls | `main.cpp:207-298`, `:729-804`, `:994-1473` |
| `src/host.rs` | registers the `psibase.*` host functions with the engine | `register_callbacks` of `main.cpp` |
| `../psitest-chain/src/host.rs` | the `psibase.*` host functions, over any memory a caller hands in | the members of `callbacks` in `main.cpp` that `register_callbacks` names |
| `../psitest-chain/src/chain.rs` | `TestChain` (`test_chain`), `HttpSocket`, `NullSocket`, the check an event passes before a test is given it (`checkedRecord`) | `main.cpp:386-907`, part of `UiEvents.cpp` |
| `src/state.rs`, `../psitest-chain/src/state.rs` | what the store holds; how a host function fails; the pointer and span checks of the C++ wrapper | `state`, `callbacks`, `wasmtime_backend.hpp:374-393`, `WasmtimeHost.hpp:17-29` |
| `src/logger.rs`, `../psitest-chain/src/logger.rs` | the console logger in the C++ format, over `psinode-config`'s port of `log.cpp`; the chains' records and scoped thread tags | `ConsoleLog`, the scoped thread tags |
| `tests/cli.rs`, `tests/modules/*.wat` | 11 process-level tests: the five CTest cases of `programs/psitest/CMakeLists.txt`, the command line, arguments, `abortMessage`, a bad pointer, a chain and its databases | |
| `compare.py` | the differential acceptance run | plan T30 |

All 48 host functions of the C++ tool are registered (`main.cpp:2033-2086`):
`psibase`: `abortMessage`, `getResult`, `getKey`, `kvGet`, `kvGreaterEqual`,
`kvLessThan`, `kvMax`, `kvPut`, `kvRemove`, `kvGetStorageUsage` (in place of the C++ tool's
`kvGetTransactionUsage`, gofractally/psibase#2437),
`createChain`, `openChain`, `cloneChain`, `getFork`, `destroyChain`,
`startBlock`, `finishBlock`, `takeEvents`, `checkoutSubjective`,
`commitSubjective`, `abortSubjective`, `commitState`, `runAction`,
`pushTransaction`, `httpRequest`, `socketRecv`; `env.testerExecute`; and
`wasi_snapshot_preview1`: `args_get`, `args_sizes_get`, `clock_time_get`,
`environ_get`, `environ_sizes_get`, `fd_close`, `fd_fdstat_get`,
`fd_fdstat_set_flags`, `fd_filestat_get`, `fd_prestat_dir_name`,
`fd_prestat_get`, `fd_read`, `fd_readdir` (fails, as in C++), `fd_seek`,
`fd_tell`, `fd_write`, `path_filestat_get`, `path_open`, `proc_exit`,
`random_get`, `sched_yield`. None is missing.

Two more, for a state that is not made by running its blocks (the loader of
a snapshot file). The `events` databases of index threads 1 to 3 (`DbId`
17, 18, 19: `events1` to `events3`) are written on a chain by an index
service only, so `kvPut` and `kvRemove` refuse them ("may not write this
db, or must use another intrinsic"); a test reads them with the `kv*` calls.

* **`psibase.clearEvents(chain: u32)`** leaves all three without a row.
* **`psibase.putEventsRow(chain: u32, db: u32, key: ptr, keyLen: u32, value:
  ptr, valueLen: u32)`** writes one row of one of them; with any other `db`
  it fails with "not the events database of an index thread".

Either fails while a block is being built, with "may not write this db while
building a block". Like `kvPut`, what they write is in the chain's head after
`commitState`, and then in the state checksum's `eventsRoots`
(`tests/events_rows.rs`).

## The engine of the test module

The C++ `psitestc` runs the test module on **wasmtime**, not on psizam's own
JIT: `main.cpp:71-205` (namespace `test_module`), through psizam's wasmtime
wrapper (the shim, `psizam/wasmtime/shim/src/lib.rs`), the same build the
node runs services on. `psitest --version` of the reference build says so
("test module engine: wasmtime (wasmtime 51.0.0 source
git+https://github.com/gofractally/wasmtime?rev=64fad474...)"). `psitestr`
uses the same wasmtime (the pinned fork, one copy in the node workspace) with
the same configuration:

| Option | C++ (`test_module::engineOptions`, `pzwt_engine_new`) | Here (`engine.rs`) |
|---|---|---|
| proposals | `vm_wasmtime::wasmFeatures`, the node's | `psizam::engine::engine_config`, the node's, by construction |
| floats | strict profile; NaN canonicalization; deterministic relaxed SIMD | the same (`FloatProfile::Strict`) |
| admission | none: no psizam validator, no `VMOptions` limits | none: `psizam::admission` is not called |
| stack budget | none: compiled unmetered (`runtime.compile`: every function costs nothing, the start function runs at instantiation) | the same (`psizam::engine::stack_meter::unmetered`) |
| `max_wasm_stack` | 64 MiB (`testModuleStackBytes`) | 64 MiB |
| native stack | 384 MiB (64 + `serviceNativeStackBytes` 256 + 64); services run on it below the module's frames | the same (`psizam::engine::SERVICE_NATIVE_STACK_BYTES`; `run_on_native_stack`: service calls are nested and stay on it) |
| instance limits | 4 GiB of memory, 2^32-1 table elements, one instance, memory and table; growth beyond fails, no trap | the same |
| epoch interruption | on; only `--timeout` fires it | the same |
| backtraces | on, with source positions, 512 frames | the same |
| debug info | only with `--debug-module` | the same |
| CPU limit, watchdog, pool | none | none |
| imports | the tester's 48; anything else fails instantiation with wasmtime's text | the same |
| compiled-module store | `PSIBASE_NATIVE_AOT_CACHE` or `~/.cache/psibase/native-aot`, key "psitest-wasmtime-test-module-v1" | `PSIBASE_NATIVE_AOT_CACHE` or `~/.cache/psibase/native-aot-rs`, key "psitest-rs-wasmtime-test-module-v1" (see "Differences") |

Services inside a test chain run through the node's own contexts
(`psinode-native`: `SystemContext`, `BlockContext`, `TransactionContext`,
`ExecutionContext`, `NativeFunctions`) on the node's service engine
(`psizam::engine`): admission, stack metering, instance limits, the watchdog and
the module cache are the node's. Nothing in the tester runs a service any
other way. One module cache (128 modules, over the artifact directory) is
shared by all chains of a process, as in the C++.

## How a test chain works

* **A chain** is a database (`createChain`: a temporary store under
  `$TMPDIR`; `cloneChain`: a fork of another chain's; `openChain`: a
  directory, in the mode the WASI open flags say), a system context (traces
  on unless `PSITEST_TRACE=0`), a socket set with the two reserved sockets
  (a null producer-multicast socket and the log socket) unless the store is
  read-only, a file store, a history indexer, and the head revision.
* **`startBlock(time, producer, term, commitNum)`** finishes the block being
  built, if any, and starts one on the head with exactly that time
  (`BlockContext::start`: "block is in the past" if it is not after the
  head's; the first block is block 2 and needs the genesis action). The
  skipping of time, the default producer and automatic block starts are the
  test library's (`TestChain::startBlock` in the wasm), not the host's.
  **`finishBlock`** writes the revision with an empty proof (`NullProver`),
  makes it the head and irreversible, and logs "Produced block".
  THE TWO TEST LIBRARIES PASS ANOTHER `commitNum` (not mended; for the tester's owner):
  - the C++ library the head the block is built on (block n names n - 1), the Rust library
    the block before that head (n - 2). A test sees it only in the headers of a chain of
    more than one producer: on a chain of one the node writes the block's own number;
  - `push_stored_block` leaves the Rust library's kept status as it was (the C++ library
    reads it again): `signing_head` and `fill_tapos` name the head from before the pushed
    block until `finish_block` or `start_block`, and the next `commitNum` is counted from it.
  WHAT `finish_block` CHANGED IN THE RUST LIBRARY, which reads the head again there: nothing
  that a block's start is passed (its time, producer, term and `commitNum` are what they
  were); but a transaction a test fills after `finish_block` names the block just finished
  as its reference block (N, where it named N - 1), so that transaction's bytes and id, and
  with them the hash of the transactions (`trxHash`) in the header of the block that holds
  it, are not what they were before.
* **`pushTransaction`** needs a block being built ("Not building a block").
  It verifies every proof in a read-only context on the state at the start
  of the block, at the block's time, then runs the transaction with undo
  (`BlockContext::push_transaction`), or, if the transaction carries
  `subjectiveData`, replays it. The trace it returns holds the action
  traces of the proofs' verifications followed by the transaction's, as in
  the C++ (one `TransactionTrace` is handed through all of them there).
* **`runAction(mode, head, action)`** runs one action outside a transaction
  in the given run mode, on a new block context on the head or on the
  chain's read context. In the run mode `verify` the action names code by
  its id, and the run is counted as a node counts its own pre-check of a
  claim (`TransactionContext::count_pre_check`): it has a claim's action
  and no transaction, so it is given one more than the larger limit of the
  two pairs of the chain's claim gas record, and nothing is drawn for a
  code or a page. A run that ends over that fails with "a run is over the
  budget", whatever else it did. No other mode is counted
  (`tests/run_action.rs`). In the run mode `verifyTransaction` no action is
  run: the action's data is a pushed transaction, and its claims are
  checked under the budget it states by the function the node's run queue
  asks for such a row (`run_queue::check_pushed`), with no time limit. It
  is how a test runs the row `x-run::verify` posts
  (`TestChain::runQueueItem` of the tester library runs a row's action in
  the row's mode).
* **`httpRequest`** runs `x-http::serve` in `rpc` mode on the head with a
  socket of its own; the reply the service sends (then or later) is kept for
  `socketRecv`. A request whose context ends without a reply is answered 500
  with the error, or "service did not send a response".
* **The database functions** (`kvGet` ...) take a chain and a database
  number and go through the chain's read context (the block being built, or
  a context on the head made on demand); the subjective and session
  databases are read and written inside a section the call opens and
  commits. Chain databases can be written only between blocks, and
  **`commitState`** then stores what was written as the head's revision
  (what `load-snapshot` does).
* **`getFork(id)`** makes a stored revision the head.
* **`takeEvents`** returns the events of the blocks finished since the last
  call, as a subscriber of everything is given them (below).

## Differences from the C++ tool

Each of these was a judgment call; none changes a test's verdict in the
acceptance run.

1. **`--version`** prints `psitestr 0.29.0` and the Rust build identity
   ("psinode-rs vm 0.29.0 artifact 4; wasmtime 51.0.0 source ..."). The line
   CTest matches ("test module engine: wasmtime (") is there.
2. **`-s` / `--subst`** is described by the help and refused by the parser
   ("unknown option: -s"), exactly as in the C++ (its parsing is commented
   out there, `main.cpp:2368-2381`). `X-test.wasm -s` is an argument of the
   module (Catch2's), not of the tester.
3. **`--debug-services` / `PSIBASE_DEBUG_SERVICES=1`** is accepted and
   raises the log filter to warnings as in the C++, but services are not run
   with debugging: the node crates make their engines without it
   (`vm_engine::runtimes`) and have no switch.
4. **Compiled modules** are kept in `native-aot-rs` beside the C++ tools'
   `native-aot` (`$XDG_CACHE_HOME/psibase` or `~/.cache/psibase`), so that
   this tool never writes into a directory the C++ tools manage (their file
   names, sizes and clean-up are theirs). `PSIBASE_NATIVE_AOT_CACHE` is used
   as given. Without a usable home nothing is kept (the C++ falls back to a
   directory of the process). Keys of the two tools can never meet.
5. **Events for `takeEvents`.** The C++ streams a block's events through the
   node's UI event ring to a dispatch thread and taps what that thread was
   given. The ring and its subscribers are not ported (plan T27); here the
   block context keeps the events of its transactions that succeeded
   (`SystemContext::keep_events`) and the tester applies the dispatcher's
   check and rewrite itself (`chain::ui_event::checked_record`: a
   well-formed `UiEvent` with exactly one type bit; the emitting service and
   the kind's bit written into the copy). Verified by `psibase-tests.wasm`
   ("takeEvents: what blocks emitted, in order, by block", "test event in
   failed transaction") and unit tests against the service SDK's encoder.
6. **The history indexer runs at the end of the block, on the block's
   thread**, not on a thread of its own while the block is built (see "Node
   crates"). What `x-index` is given and reads is the same. One visible
   effect: the C++ tool logs "History events of block N are not indexed: No
   block is being indexed" when a chain is destroyed with a block open (its
   indexer thread took the abandoned block up; 0 to 38 times per module,
   varying from run to run). That cannot happen here.
7. **The log** (`-v`, on standard error). The records the tester itself
   makes are the C++ tool's, in its format: "Produced block" (id and header
   without `authCode`), "Transaction succeeded" / "failed" / "signature
   verification failed" with the transaction's id and its console output,
   "Handled HTTP request" with method, host, target, status and time,
   "x-http::serve succeeded" / "failed", and the records services send to
   the log socket. Not written: the two warnings of the C++ `BlockContext`
   when a notification callback fails ("onBlock failed: ...", "onTransaction
   failed: ..."; the Rust node does not log them, `PSINODE_RS_LOG_CALLBACKS`
   apart), and the debug records of the C++ native library (`-v -v` shows
   fewer lines). `DatabaseTime` of a request is always 0 (the node does not
   measure it apart).
8. **`commitState`** drops the chain's read context after it wrote the
   revision (the next database call makes one on the new head). The C++
   keeps a context whose session has ended.
9. **A malformed argument** of `runAction` / `pushTransaction` (bytes that
   are not an `Action` / `SignedTransaction`) ends the run with "std::exception:
   " and the Rust decoder's words, not the C++ decoder's.
10. **`PSIBASE_VM_REPLAY_CAPTURE`** (`VmConsensusReplay.hpp`, a capture hook
    of the C++ engine tests inside `test_chain`) is not ported.
11. **`random_get`** uses `getentropy`; the monotonic clock is the node's
    (`monotonic_nanos`). `testerExecute` is `system()`, as in C++.
12. **An `abortMessage` text** is printed up to its first NUL (a C++
    `what()`); a trace's error that is not UTF-8 carries replacement
    characters (`psinode-native`, deviation 7).

The exit status is the module's (`proc_exit`), 0 if `_start` returns, 124
for `--timeout`, 1 for every other failure, with the C++ tool's line for
each: "tester wasm asserted: ", "test module trapped: " (after the frames),
"test module passed a host function memory it does not have: ", "test module
failed on wasmtime: ", "std::exception: ".

## Node crates: what changed, and what the service tests exposed

**Defects of the Rust node's execution or native functions exposed by the
service tests: none.** In the first full run (before the two subsystems
below existed) 166 of 180 cases were equal; all 14 that were not asked for
history or for files. No test was special-cased.

| Finding | Tests | What was done |
|---|---|---|
| The node has no history indexer (plan T27: "not ported"); `eventsRegion` / `eventsWait` always failed. In the C++ every test chain has one (`EventIndexer`, `main.cpp:447-464`) | `Events-test.wasm`: all 7 cases; `psibase-tests.wasm`: "test event in failed transaction", "a history event whose name its service's schema does not have is not kept", "history of a service that has no schema yet is kept and indexed when it has one", "graphql" | `psinode-native/src/event_indexer.rs`: `EventIndexer` and its port without the thread and the ring: `x-index::run(blockNum)` runs in `BlockContext::write_revision` where the C++ chain thread waits for the indexer, in a `Database` of its own on the block's base revision with an engine session of its own, and the block adopts the tree it built (`defer_fold` / `adopt_root`, which `db.rs` already had). `BlockContext::begin_indexing`, `exec_indexer_action`, `indexer_finished`; `SystemContext::event_indexer`, `indexer_port`. Set by `psitestr` only: a node's behaviour is unchanged |
| The node has no file store (plan T29); `fileAppend` ... `fileRead` always failed with "This node has no file store" | `XIpfs-test.wasm`: 3 of 4 cases | `psinode-native/src/file_store.rs` (`FileStore.{hpp,cpp}`), the five host functions, `SystemContext::files`. Set by `psitestr` only. A reply that is part of a file (`sendFileFlag`) is read whole by the tester's socket, as in C++ |

Other changes, all additive hooks the tester needs, none on a consensus path:

* `psizam::engine`: `stack_meter::unmetered` (the shim's `with_costs(wasm,
  None)`); `run_on_native_stack` (the crate's own `on_native_stack`, public,
  so that the test module is the outermost wasm call of the thread and
  services stay on its stack).
* `psinode-native`: `vm_engine::WasmCache` is a shared handle (`Clone`), as
  the C++ `WasmCache` is, so that the chains of one process share one cache;
  `BlockContext::write_session_revision` (C++
  `blockContext.session.writeRevision`, for `commitState`);
  `BlockContext::emit_event` keeps events also while the block is indexed.
* `rust/node/psizam/Cargo.toml` (member `../psitest`), `rust/Cargo.toml`
  (`exclude`), `Cargo.lock` (the `psitest` package entry; no third-party
  package added, removed or changed: `wasmtime`, `wat`, `libc`, `sha2`,
  `log` were all in it).

`return_aborts` (`SystemContext`, "psitest turns on"; `psinode-native`'s
notes had it as "ported from the source, never run") is now on in every
test chain and every suite ran on that path.

## Acceptance

### 1. Every test module of the reference build, per Catch2 test case

```sh
cd rust/node && cargo build --offline --release -j 6 -p psitest
cd ../psitest
perl -e 'alarm 10800; exec @ARGV' python3 compare.py \
    --build <home>/psibase-cpp-reference \
    --rs ../target/release/psitestr \
    --out /tmp/psitestr-cmp --time-limit 1200
```

`compare.py` runs each module three times: twice under the C++ tester and
once under `psitestr`, as CTest runs it (`psitest -v X.wasm -s`) plus
`-r xml --rng-seed 1` (Catch2's XML report: every assertion with its
expansion, every section and message, per test case). Each tester runs in a
scratch directory that mirrors the build with symbolic links (the build is
never written to; the Rust tester is copied there next to a link to the
build's `share`, because a tester finds the packages a chain boots from
under its own executable). Per case it compares the verdict and the report
up to durations, addresses of at least six hex digits, time stamps and
temporary paths. Lines that differ between the two C++ runs are the test's
own variation (keys made from the system's random numbers, the wall clock)
and are masked ("vary" below is the number of cases that have any). A test
module is built without exceptions and ends at its first failed `REQUIRE`;
when a run stops, the cases after it are run one by one under all testers.
Each run has a time limit and is killed by its own process group.

Result of the last run (release build of the committed code):

| Module | Cases | Equal | Different | Vary | Exit C++/Rust | Seconds C++/Rust | Log lines C++/Rust | Boot prefix | C++ only: indexer | C++ only: callback | Rust only |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `AuthDelegate-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 1.8/2.3 | 398/398 | 180 | 0 | 0 | 0 |
| `AuthSig-test.wasm` | 29 | 29 | 0 | 20 | 0/0 | 3.5/4.7 | 2643/2636 | 178 | 7 | 0 | 0 |
| `BrotliSvc-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 0.0/0.0 | 0/0 | 0 | 0 | 0 | 0 |
| `Chainmail-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 0.0/0.0 | 0/0 | 0 | 0 | 0 | 0 |
| `Credentials-test.wasm` | 2 | 2 | 0 | 0 | 0/0 | 1.8/1.9 | 198/198 | 153 | 0 | 0 | 0 |
| `Events-test.wasm` | 7 | 7 | 0 | 0 | 0/0 | 11.2/16.8 | 1320/1320 | 179 | 0 | 0 | 0 |
| `Explorer-test.wasm` | 4 | 4 | 0 | 1 | 0/0 | 2.7/3.2 | 261/261 | 178 | 0 | 0 | 0 |
| `Invite-test.wasm` | 5 | 5 | 0 | 0 | 0/0 | 2.4/3.1 | 569/569 | 177 | 0 | 0 | 0 |
| `Nft-test.wasm` | 4 | 4 | 0 | 0 | 0/0 | 2.9/3.2 | 811/808 | 178 | 3 | 0 | 0 |
| `Packages-test.wasm` | 4 | 4 | 0 | 0 | 0/0 | 2.4/2.3 | 298/295 | 177 | 3 | 0 | 0 |
| `Producers-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 3.0/3.5 | 875/872 | 184 | 3 | 0 | 0 |
| `StagedTx-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 0.0/0.0 | 0/0 | 0 | 0 | 0 | 0 |
| `Subgroups-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 0.0/0.0 | 0/0 | 0 | 0 | 0 | 0 |
| `Symbol-test.wasm` | 4 | 4 | 0 | 0 | 0/0 | 2.6/2.8 | 902/898 | 178 | 4 | 0 | 0 |
| `Tokens-test.wasm` | 15 | 15 | 0 | 0 | 0/0 | 4.8/6.6 | 2884/2867 | 177 | 17 | 0 | 0 |
| `Tokens-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 0.0/0.0 | 0/0 | 0 | 0 | 0 | 0 |
| `Transact-test.wasm` | 9 | 9 | 0 | 0 | 0/0 | 5.6/5.5 | 897/890 | 179 | 4 | 3 | 0 |
| `TransferBench-test.wasm` | 2 | 2 | 0 | 2 | 0/0 | 6.3/9.0 | 782/782 | 178 | 0 | 0 | 0 |
| `VirtualServer-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 0.0/0.0 | 0/0 | 0 | 0 | 0 | 0 |
| `XBasic-test.wasm` | 2 | 2 | 0 | 0 | 0/0 | 2.2/2.1 | 196/196 | 196 | 0 | 0 | 0 |
| `XIpfs-test.wasm` | 4 | 4 | 0 | 0 | 0/0 | 2.0/2.3 | 226/226 | 226 | 0 | 0 | 0 |
| `XKeys-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 3.6/2.3 | 190/190 | 181 | 0 | 0 | 0 |
| `XSignup-test.wasm` | 6 | 6 | 0 | 2 | 0/0 | 2.1/2.6 | 490/490 | 177 | 0 | 0 | 0 |
| `XSites-test.wasm` | 1 | 1 | 0 | 0 | 0/0 | 1.8/2.1 | 181/181 | 181 | 0 | 0 | 0 |
| `psibase-tests.wasm` | 73 | 73 | 0 | 4 | 0/0 | 16.4/14.5 | 13714/13674 | 178 | 38 | 2 | 0 |
| **25 modules** | **180** | **180** | **0** | 29 | all equal | 79.1/90.8 | 27835/27751 | | 79 | 5 | 0 |

"log lines": records on standard error under `-v`, C++ / Rust. "boot
prefix": how many leading log lines are equal including every block id and
header (the blocks that boot a chain: genesis and the installation of the
default test chain's packages, blocks 2 to 37 with 76 transactions, produce
the same block ids, headers (state and transaction roots in them) and
transaction ids under both testers; after them a block's id depends on the CPU time its producer
measured, which is in the block, and differs between any two runs of the
C++ tester too). "C++ only" are the log records only the C++ tester wrote,
by kind: `indexer` is difference 6 above, `callback` difference 7 (the two
warnings, and one line of console output that belongs to one of them).
Record kinds only `psitestr` wrote: none. With those two kinds set aside,
the 27,751 records `psitestr` wrote are the C++ tester's by kind and by
count (a record's kind: its text with hashes, times and durations replaced).

The first run of this table, before the indexer and the file store existed,
was 166 equal, 14 different; those 14 are listed under "Node crates".

### 2. `programs/psitest/tests/*.wat`

`exit.wat`, `trap.wat`, `unknown-import.wat`, `runaway.wat` (with `--timeout
1` and `0.25`): the same exit status (0, 1, 1, 124) and the same bytes on
standard output and standard error as the C++ tool, also for a missing file
and each command-line error. They are `tests/cli.rs` too.

### 3. Rust service tests (`#[psibase::test_case]`)

No Rust service test wasm exists in the reference build. Two crates of this
tree were built and run offline (`CARGO_NET_OFFLINE=true`, wasm32-wasip1
is installed) with the reference build's `cargo-psibase`:

```sh
cd rust && CARGO_NET_OFFLINE=true <home>/psibase-cpp-reference/rust/release/cargo-psibase test \
    --manifest-path test_contract/Cargo.toml --target-dir /tmp/psitestr-cargo-target \
    --psitest /tmp/psitestr-run/psitestr    # a copy next to a link to the build's share/
```

| Crate | C++ `psitestc` | `psitestr` | Output |
|---|---|---|---|
| `rust/test_contract` | 4 passed | 4 passed | 1,057 lines (the printed transaction traces included) equal up to the test's duration and where cargo's own warning falls |
| `rust/test_subjective` | 1 passed | 1 passed | equal up to the duration |

### 4. Snapshots

Node directory written by the Rust node: `psinoder-load-snapshot` of
`/tmp/psinoder-fixtures-full/single/a.snapshot` (a snapshot the C++ tool
chain made of a C++ producer's directory, 204 blocks).

| Check | Result |
|---|---|
| `psitest psibase-create-snapshot.wasm DIR FILE`, C++ against `psitestr`, each on its own copy of the directory | byte-identical, 38,323,791 bytes, sha256 `c8419be5...ea41c` |
| the same with `--blocks` | byte-identical, 75,997,351 bytes; and identical to `a.snapshot` itself, the file the C++ tool chain made of the C++ node |
| `psibase create-snapshot DIR FILE` with a copy of the reference `psibase` next to `psitestr` named `psitest` | byte-identical to the reference `psibase create-snapshot` |
| `psibase-load-snapshot.wasm` run by `psitestr` on the `--blocks` file, into an empty directory | "Snapshot successfully loaded", chain and head ids as under the C++ tester; `create-snapshot` of that directory by the C++ tester gives the same bytes again; `psinoder` started on it reads head block 204 ("Read head block 000000CC75BB...", "Last irreversible block: 204", "Active producers: CFT:[a]") |
| a directory in which the Rust node executed 207 blocks (`psinode-replay --keep`), which holds no snapshot row | both testers: "No verified snapshot available", exit 1 |

### 5. `cargo test`, clippy

From `rust/node/psizam`:

```sh
perl -e 'alarm 2400; exec @ARGV' cargo test --offline -j 6 -p psitest -p psitest-chain -p psinode-native -p psizam --features psizam/engine
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psitest -p psitest-chain -p psinode-native -p psizam --features psizam/engine -- -D warnings
```

`psitest`: 39 process tests in ten programs (one of them ignored); `psitest-chain`: the 4 unit tests of the chains. `psinode-native`: 19 unit (3 of
the indexer port and 1 of the file store are new), 13 + 3 + 1 + 9 + 1 + 2 +
12 integration as before. `psizam::engine`: 10 unit (1 new), 18 + 10 + 1 + the
signals process as before. Clippy with `-D warnings` is clean for the three
crates. `psinode`, `psinode-http` and `psinode-replay` build unchanged.

## Not verified

* **x86-64, Linux.** arm64 macOS only. The C stream symbols and the
  `__cxa_demangle` link line have a Linux branch that was never compiled.
* **A directory written by a running Rust node** (a follower that synced
  and stored a signed snapshot row), as the `snapshot` phase of
  `rust/node/psinode/live/sync_live.py` makes: not run here (it starts C++ and
  Rust nodes for several minutes). The directory used was written by the
  Rust `load-snapshot`; the replayed directory has no snapshot row.
* **`--debug-module`, `PSITEST_DEBUG_MODULE`, `--log-filter` with a filter
  of its own, `-v -v`**: the options are parsed as in C++ (tested: a bad
  filter fails with "std::exception: "); their output was not compared.
* **`--timing`**: 78 "psibase transaction took N us" lines under both
  testers for one case; not part of the acceptance run.
* **Host functions no module that was run imports**:
  `kvGetTransactionUsage`, `abortSubjective`, `testerExecute`, `fd_readdir`,
  `fd_tell` (the other 43 are imported by at least one); and `openChain` in
  the modes `load-snapshot` and `create-snapshot` do not use (`trunc`,
  `create_new`): ported from the source. An import is not a call: which of
  the 43 a test actually reaches was not measured. `chain.wat` covers `kvPut`/`kvGet`/`kvRemove` on a subjective
  database, `cloneChain`, `destroyChain`, `takeEvents` against the C++ tool.
* **The indexer's region wrapping** (`restart`, a block with more history
  than the region holds) is unit-tested against the C++ source's rules and
  exercised by "events: a block with very many history events is indexed";
  a service that registers a region and then fails, or an indexer that
  cannot start (no `x-index`), is ported from reading (the block is then
  not indexed and a warning is logged once).
* **A reply sent as part of a file** (`sendFileFlag`) beyond what
  `XIpfs-test.wasm` does.
* **Schema generation** (`pack_service.cmake` runs a `*-schema-gen` wasm
  under `psitest`): not run with `psitestr`.
* That the reference build is the commit the plan names (as in the other
  notes).
