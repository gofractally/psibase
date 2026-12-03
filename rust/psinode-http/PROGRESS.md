# T32 (multi-threaded queries and WebSockets): progress

Branch `rust-node-threads`, worktree `~/psibase-rust-threads`, from
`6269d0f27`. Plan: `doc/rust-node-port-plan.md`, "T32". Nothing is pushed.

## State

| Phase | What | State |
|---|---|---|
| 0 | baseline on both nodes; what services assume about sockets; how per-block and audience events exist today | **done** (commit "T32 phase 0") |
| 1 | the shared database and revision types cross threads; the head published without a lock | code and tests written, acceptance runs in progress (not in this commit) |
| 2 | read-only queries on service threads | **not started in code**; designed (see below) |

## Phase 0: where things are

* Tool: `rust/psibase-load/src/bin/psibase-sockload.rs` (WebSockets held,
  echo at a rate, subscriptions with per-block fan-out statistics, stalled
  sockets, closed-loop and paced requests).
* Harness: `rust/psinode-http/live/sock_bench.py` (uses
  `rust/psinode/live/tps_bench.py`'s node and boot);
  `rust/psinode-http/live/count_calls.c` (allocations and mutex locks of
  the C++ node, by dyld interposition).
* Findings and numbers: `rust/psinode-http/NOTES.md`, "Threads, sockets and
  what a service can observe", "The traffic on sockets", "What that means
  for phase 4", "Baseline (T32, phase 0)".
* Raw results: `/tmp/psinode-rs-threads-p0/*.json` (request/response and
  idle sockets, both nodes, two runs each), `/tmp/psinode-rs-threads-p0f/`
  (per-block fan-out, C++).

## Phase 1: where things are

* `rust/psinode-storage/src/psitri_storage.rs`, `lib.rs`: `Arc`, one
  writer, `start_thread_session`, `SharedRoot::unshared`.
* `rust/psinode-native/src/published.rs` (new): the lock-free published
  value; `src/db.rs`: `SharedDatabase` as a thread's handle,
  `SharedDatabaseRef`, `SubjectiveStats`.
* Tests: `rust/psinode-native/tests/published.rs`, `tests/threads.rs`.
* Notes: `rust/psinode/NOTES.md` "Threads" (b), (c);
  `rust/psinode-storage/NOTES.md` "Threads";
  `rust/psinode-native/NOTES.md` "Threads after plan T32, phase 1" and
  "The node-local databases on a thread that is not the writer".
* Status target `/native/admin/rs/threads` (`rust/psinode/src/http.rs`).

## Phase 2: what the next session starts from

Design decisions already recorded (do not redo): `psinode-native/NOTES.md`,
"The node-local databases on a thread that is not the writer" (sections on
a thread take no lock; writes kept aside in a `Delta`; a request that has
something to publish is given to the node thread whole);
`psinode-http/NOTES.md`, "What would be visible if sockets were owned by
different threads" (a request answered inside its `serve` keeps its socket
and row in its thread) and "Threads (T32)" (the list of what must reach the
node thread, the order of work).

First steps, in order:

1. `db.rs`: on a handle that is not the writer, node-local and `temporary`
   writes go to `Delta`s with marks per section level; reads merge them;
   the outermost commit with node-local changes fails with a distinct error
   ("needs the node thread").
2. `socket.rs`: a `Sockets` that is a thread's own (numbers from a block of
   its own, rows in the thread's `Delta` of `nativeSession`).
3. `psinode-http`: a service thread (`current_thread` runtime, its
   connections, an attached `SharedDatabase`, a `SystemContext` and
   `WasmCache` of its own, no watchdog manager), `handle_request` run in
   place with the reply held back until the context has ended; on "needs
   the node thread" the request goes to the node's queue as today.
4. The acceptor handing descriptors round-robin; `service-threads`.
5. The acceptance list of the brief (allocation and lock counting, the
   differentials at 1, 4, 16 threads, scaling, the time limit, shutdown).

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
