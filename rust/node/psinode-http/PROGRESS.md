# T32 (multi-threaded queries and WebSockets): progress

Branch `rust-node-threads`, worktree `~/psibase-rust-threads`, from
`6269d0f27`. Plan: `doc/rust-node-port-plan.md`, "T32". Nothing is pushed.

## State

| Phase | What | State |
|---|---|---|
| 0 | baseline on both nodes; what services assume about sockets; how per-block and audience events exist today | **done** (commit "T32 phase 0") |
| 1 | the shared database and revision types cross threads; the head published without a lock | **done** (commit "T32 phase 1") |
| 2 | read-only queries on service threads, long queries on query workers, budgets, per-connection memory, options | **done** (branch `rust-node-threads2`, worktree `~/psibase-rust-threads2`, from `b8153054f`; not pushed). `NOTES.md`, "Phase 2 as built" |
| 3 | pushed transactions through a ring, with the version they were read at | not started |
| 3a | the action of a posted speculative or verify run on `service-threads` workers of the run queue; continuations on the node thread | **done** (2026-12-05, branch `claude/rust-spec-threads`; `src/run_pool.rs`; `../psinode/NOTES.md`, "The run queue's workers") |
| 4 | WebSockets and UI events on service threads | not started; designed (`NOTES.md`, "Phase 4") |

## Phase 0: where things are

* Tool: `rust/psibase-load/src/bin/psibase-sockload.rs` (WebSockets held,
  echo at a rate, subscriptions with per-block fan-out statistics, stalled
  sockets, closed-loop and paced requests).
* Harness: `rust/node/psinode-http/live/sock_bench.py` (uses
  `rust/node/psinode/live/tps_bench.py`'s node and boot);
  `rust/node/psinode-http/live/count_calls.c` (allocations and mutex locks of
  the C++ node, by dyld interposition).
* Findings and numbers: `rust/node/psinode-http/NOTES.md`, "Threads, sockets and
  what a service can observe", "The traffic on sockets", "What that means
  for phase 4", "Baseline (T32, phase 0)".
* Raw results: `/tmp/psinode-rs-threads-p0/*.json` (request/response and
  idle sockets, both nodes, two runs each), `/tmp/psinode-rs-threads-p0f/`
  (per-block fan-out, C++).

## Phase 1: where things are

* `rust/node/psinode-storage/src/psitri_storage.rs`, `lib.rs`: `Arc`, one
  writer, `start_thread_session`, `SharedRoot::unshared`.
* `rust/node/psinode-native/src/published.rs` (new): the lock-free published
  value; `src/db.rs`: `SharedDatabase` as a thread's handle,
  `SharedDatabaseRef`, `SubjectiveStats`.
* Tests: `rust/node/psinode-native/tests/published.rs`, `tests/threads.rs`.
* Notes: `rust/node/psinode/NOTES.md` "Threads" (b), (c);
  `rust/node/psinode-storage/NOTES.md` "Threads";
  `rust/node/psinode-native/NOTES.md` "Threads after plan T32, phase 1" and
  "The node-local databases on a thread that is not the writer".
* Status target `/native/admin/rs/threads` (`rust/node/psinode/src/http.rs`).

## Phase 2: where things are

* Code: `src/threads.rs`, `src/server.rs`, `src/ring.rs`, `src/node.rs`
  (`new_thread`, `thread_reply`), `src/websocket.rs` (`Commands`);
  `../psinode-native/src/{budget,db,socket,vm_engine}.rs`;
  `../psizam/src/engine/{runtime,cache}.rs`;
  `../psinode-options/src/{options,config}.rs` (`thread_options`);
  `../psinode/src/{http,settings,run}.rs`.
* Tests: `tests/threads.rs` (where a request runs, the budget, restarts
  leave nothing, a full queue), `tests/ring.rs`, `tests/alloc.rs`
  (allocations per inline request with the list of sites, what an idle
  connection and an idle WebSocket hold);
  `../psinode-native/tests/threads.rs`;
  `../psinode-options/src/options.rs`
  (`thread_options_are_read_from_the_command_line_and_the_config_file`).
  The test node of `tests/support` runs with two service threads and two
  workers; `PSINODE_HTTP_TEST_THREADS=n` and `PSINODE_HTTP_TEST_LOCAL=0`
  (everything on the node thread) change that, `PSINODE_HTTP_REUSEPORT=1`
  gives every thread its own TCP listener.
* Harness: `live/sock_bench.py` (`--rs-extra`, `--tcp`, `--do
  get,getload,budget,stats,idle`; every result carries the node's thread
  counters and, with `live/count_locks.c` loaded, mutex acquisitions and
  allocations per request by thread); `../psinode/live/tps_bench.py` and
  `sync_live.py` pass `PSINODE_RS_EXTRA` to every `psinode-rs`;
  `psibase-sockload --header`.
* Results and judgment calls: `NOTES.md`, "Phase 2 as built" and "Phase 2:
  measured"; differences from the C++ for the owner:
  `doc/rust-node-review-notes.md`, "Threads, phase 2".

### What phase 3 or 4 starts from

* A request that needs the node thread is still run there whole. Phase 3
  sends the section's changes with the version they were read at through
  a ring per service thread (`../psinode-native/NOTES.md`, decision 3,
  second case); the node loop then scans rings instead of taking jobs
  (the judgment call about `Executor::post` in `NOTES.md`).
* WebSockets are read and written by service threads and executed by the
  node thread. Phase 4 moves `recv`/`close` to the owning thread and adds
  the event ring; the thread's table (`server::Conns`), its one timer and
  its buffer pool are what a subscribed socket's 1 kB lives in.
* The engine: about 46 mutex acquisitions and six `mmap`/`mprotect` calls
  per request come from wasmtime's instance pool (7.7 instantiations per
  `GET`), shared by every thread; they are what limits scaling
  (`NOTES.md`, "Phase 2: measured"). An instance cache per thread, or
  `linear_memory_keep_resident` sized to the services, is the next lever
  and is the engine's task (the C++ node has the same engine and the same
  cost).

## Log

* 2026-12-03 01:03 worktree made; release build of the base (4 min).
* 01:15 `psibase-sockload` and `sock_bench.py` first runs (both nodes).
* 01:20 to 01:41 baseline, both nodes alternating, load average 60 to 180.
* 01:20 to 01:40 phase 1 code and tests written beside it (not in the
  measured binary: the baseline ran `/tmp/psinode-rs-threads-bin/psinode-rs-baseline`,
  built from `6269d0f27`).
* 01:41 coordinator: the workload is per-block fan-out with audience events
  and some queries; phase 0 extended (UI events of the reference build read
  and measured).
* 01:50 to 02:10 phase 0 extended and finished: fan-out, mixture, slow
  readers and call counts on the C++ node; committed.
* 02:10 to 02:40 phase 1 acceptance: tests, clippy, live phases `single`,
  `http`, `produce`, replay timing (three runs each), `compare.py`.
* Phase 2 not started: the session ends at the phase 1 boundary.
* 2026-12-03 02:18 (second session, branch `rust-node-threads2`): phase 2.
  02:18 to 02:50 the database layer for threads that are not the writer,
  the budget clock, the ring, service threads and workers, options; the
  HTTP crate's tests pass with two service threads.
* 02:50 to 03:30 first live runs; modules shared between threads (the
  first request of each thread was away 24 to 125 ms loading them);
  per-thread run-time histogram; the default budget raised to 4 ms on the
  measured distribution; idle WebSocket memory (133 kB to 2.7 kB).
* 03:30 to 04:15: measurements (the machine at load 15 to 55, once 106:
  other sessions compile and run nodes): the scaling curve, locks and
  allocations by thread and site, requests under transfer load, the
  budget mix, idle sockets, transfers. The per-thread module cache's
  mutex removed on what the lock counter showed.
* 04:15 to 05:35: the final binary through every live phase at 4, 1 and
  16 service threads and `compare.py` (results: `NOTES.md`, "Phase 2:
  measured", section 7); then to 05:50, the machine quieter (load 7 to
  12), the scaling series, the budget run and one pair of transfer runs
  again; the tests of every changed crate and the `http` phase once more
  on the last commit's binary. (Committed at 10:10: the session stood
  still in between.)
* State at the end: everything committed on `rust-node-threads2` (not
  pushed); no process of the session left. Raw results (JSON and logs,
  with the node directories of each run, 26 GB in all; removing them was
  not permitted to this session):
  `/tmp/psinode-rs-threads2-m1` and `-m1q` (scaling, two series), `-m2`
  (under transfers), `-m3` and `-m3b` (transfers), `-m4` and `-m4q`
  (budget), `-m5` (locks; the counter's table is
  `/tmp/psinode-rs-threads2-scratch/m5.locks.keep`), `-m6` and `-m6b`
  (idle sockets), `-live` (the phases), `-cmp` (`compare.py`),
  `-scratch` (the scripts that ran them: `sb.sh`, `m1.sh`, `m2.sh`,
  `m3.sh`, `final.sh`, `live.sh`).
