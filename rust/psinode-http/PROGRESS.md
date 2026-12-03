# T32 (multi-threaded queries and WebSockets): progress

Branch `rust-node-threads`, worktree `~/psibase-rust-threads`, from
`6269d0f27`. Plan: `doc/rust-node-port-plan.md`, "T32". Nothing is pushed.

## State

| Phase | What | State |
|---|---|---|
| 0 | baseline on both nodes; what services assume about sockets; how per-block and audience events exist today | **done** (commit "T32 phase 0") |
| 1 | the shared database and revision types cross threads; the head published without a lock | **done** (commit "T32 phase 1") |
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

Not started in code. The requirements, including the owner's additions of
2026-12-03 (two kinds of thread, an enforced query budget with a hint,
restarts, options instead of constants), are collected in `NOTES.md`,
"Threads (T32): where it stands and what phase 2 builds". Design decisions
already recorded (do not redo): `../psinode-native/NOTES.md`, "The
node-local databases on a thread that is not the writer";
`NOTES.md`, "What would be visible if sockets were owned by different
threads".

Order of work:

1. `psinode-native/src/db.rs`: on a handle that is not the writer,
   node-local and `temporary` writes go to `storage::Delta`s with marks per
   section level; reads merge them (`get_through`); the outermost commit
   with node-local row changes fails with a distinct error ("needs the node
   thread"); a commit with only socket changes of the thread's own sockets
   applies them locally. Today such a handle refuses the write
   (`tests/threads.rs` pins that; change the test with the code).
2. `psinode-native/src/socket.rs`: a `Sockets` that is a thread's own
   (numbers from a block of its own; rows in the thread's `Delta` of
   `nativeSession`; an unknown number is "needs the node thread", not
   `EBADF`).
3. `psinode-http`: the service thread (a `current_thread` runtime, its
   connections, an attached `SharedDatabase`, a `SystemContext` and
   `WasmCache` of its own, no watchdog manager), `handle_request` run in
   place with the reply held back until the context has ended; on "needs
   the node thread" the request goes to the node's queue as today. Requests
   that are known to need the node (`/native/`, an `Upgrade`, `POST
   /push_transaction`) go there without a local attempt.
4. The acceptor handing descriptors round-robin (macOS, unix sockets);
   `SO_REUSEPORT` on Linux; `service-threads`.
5. Query workers, the inline budget, the hint header, epoch interruption
   per thread; the new options (see the cautions in `NOTES.md`).
6. The acceptance list (allocation and lock counting, the differentials at
   1, 4, 16 threads, scaling against the C++, the time limit, shutdown, the
   longest time away from the loop).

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
