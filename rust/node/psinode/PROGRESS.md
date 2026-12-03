# Progress (M1: T14, T16, T17)

Updated after each phase, so that a restart loses nothing. Details and
commands: `NOTES.md`. Logs of the live runs: `/tmp/psinode-rs-sync-build/keep/`.

| Acceptance item | State | Numbers | When |
|---|---|---|---|
| 1 catch-up (single producer) | passed | run 1: 190 blocks in 74 s; run 2: 267 blocks in 45 s; head id equal | before the interruption |
| 2 live follow, 130 s | passed | 130 samples, lag at most 0 blocks, in two runs | before |
| 1/2 state at the end | passed in run 1 (446 ids, 1,519 rows byte-identical, also read by the C++ psitest); run 2 was cut off before its end | | before |
| 3 cluster (CFT, BFT, view change, CFT, election) | passed, 16 checks | 99 ids, 56 commits in the same order, worst +0.16 s, 1,000 rows | before |
| 4 SIGTERM mid-sync, mid-follow | passed (run 1 and run 2) | resumed at stored head, nothing re-executed | before |
| 4 SIGTERM took 6 s when the peers were gone or the event queue was full | cause found and fixed in `run.rs` (the link's tasks report their end through the event queue, which nobody read during shutdown; now drained, and bounded by 2 s); measured 0.02 s with both peers gone | | after |
| 4 SIGKILL | does not recover (store has no recovery); reported | | before |
| 5 bad blocks | passed, 33 checks; same reasons and same actions as the C++ node | | before |
| 5b forged irreversibility proof accepted by the C++ (and by the port) | shown live | 8 proofs | before |
| 6 C++ peers content | yes in every run | | before |
| 6 a C++ node syncing through the Rust node | works on a small chain (`--phase through`: 59 blocks, 1,039 rows equal, the C++ node content); STALLED once on the big chain of `single` run 2 (after block 7: neither side received anything more on that connection); being reproduced with link tracing | | after |
| 7 cross_engine.py | analysed; create-snapshot comparison added to the script, not yet run | | after |
| 8 cargo test / clippy | passed: psinode 16, psinode-native 33; clippy clean | | before |

Found after the interruption (both in `run.rs`, both fixed; reruns pending):

* **The stall of a served peer** was starvation, not a deadlock: the link's
  tasks ran on the same current-thread runtime as block execution, and the
  runtime polls sockets only when it runs out of ready work (or every 61
  task polls). While the node was syncing, a peer being served got one
  socket buffer (8 KB on macOS unix sockets) of a block per pass: traced
  81 s for a 2.3 MB block and 45 s for a 4.1 MB block; in `single` run 2 the
  node never caught up, so block 8 never finished. The blocks themselves
  were right (`blocks_served_from_the_block_log_are_the_blocks_received`:
  207 blocks, byte-identical). Fix: a multi-thread runtime; the event loop
  (node, execution) stays on the main thread, the link runs on 2 workers.
* **SIGTERM taking 6 s**: the link's tasks report their end through the
  event queue; during shutdown nobody read it, so with a full queue (mid
  sync) or dead peers `PeerManager::shutdown` ran into its own limit. Fix:
  the loop drains the queue while the connections close, bounded by 2 s.
  The live script now times every stop and fails above 5 s.

* **0.3 s per block while serving a peer that synced from genesis**: the
  port of `get_block_id` unpacked the 11 MB genesis block on every new head
  (as the C++ does). Now cached below the commit index.

Reruns with the fixed binary (in order): through, single, bad, cluster.

* through (after): PASSED, 7 checks. A C++ node with an empty database
  whose only peer is the Rust node: 216 blocks, 1,221 rows byte-identical
  to the producer's, nothing above info in its log; slowest of 397 writes
  0.13 s (11 MB); SIGTERM to exit 0.02 s.

* single (after, run 3, fixed binary): 35 of 37 checks. Everything
  required passed: catch-up 239 blocks in 28 s; follow 129 samples, lag 0;
  SIGTERM mid-sync (block 82) and mid-follow (block 349), resumed; 656 ids
  equal; 1,665 rows byte-identical for rs1 and rs2, also read by the C++
  psitest; `psibase create-snapshot` of both Rust directories
  byte-identical to the producer's (38,454,043 bytes: cross_engine.py's
  final check); 5 stops on a signal, the longest 0.14 s; SIGKILL: store
  refuses to open. The 2 failures are the optional C++-node-behind-rs3
  part: the script stopped the producer while rs3 (started 435 blocks
  behind) was still 5 blocks from the head; the node behind it had every
  block rs3 had (651 ids equal). Script fixed to wait; the standalone
  `through` phase passed.
* next: single --no-through (clean final), bad, cluster.
* bad (after, fixed binary): PASSED, 34 checks, 0 failed (the 33 as before
  and the stop times: 5 stops, the longest 0.04 s).
* cluster (after, fixed binary): PASSED, 17 checks, 0 failed: 79 ids equal
  to the C++ follower's, the same 53 commits in the same order (worst
  +0.03 s), last irreversible 78 on both, 1,000 rows byte-identical; the
  C++ follower behind the proof-rewriting relay again committed on 8 proofs
  of one producer repeated.
* offline, final code: `cargo test` psinode 17 (7 replays with the capture:
  all pass, 219 s), psinode-native 33, psinode-replay 5, psinode-net 25 (+3
  ignored, run from `rust/`); clippy `-D warnings` clean for psinode,
  psinode-native, psinode-difftest, psinode-net.

Not done: a last full `single` run after the script was told to wait for
the node behind `rs3` (run 3 is the record: 35 of 37, see above).


# Progress (integration: branch `rust-node-integrate`)

Started 2026-12-02 in the worktree `/Users/dlarimer/psibase-rust-integrate`
(`rust-node` at `667e3c8ce`, merging `rust-node-sync` at `4319b6a73`).
Updated after each step. Scratch: `/tmp/psinode-rs-integ-*` (build logs in
`/tmp/psinode-rs-integ-build/`). Judgment calls are listed as they are made
and end up in `NOTES.md`.

## Steps

| # | Step | State |
|---|---|---|
| 1 | merge `rust-node-sync` (six add/add conflicts in `rust/node/psinode`) | done: commit `3e43914d9`; offline tests of both sides passed at it |
| 2 | the binary reads the C++ command line and config file; ported logging; "not implemented" report | code done and committed; offline: psinode-options 17 tests, psinode 19 (3 new in `tests/cli.rs`: help bytes, the 301-entry corpus through the binary: 179 taken / 122 refused as the C++, 160 host configurations equal, 120 messages equal; a start on the stock config). `live/sync_live.py` adapted (Rust nodes get the C++ harness's config file and command line; regexes read the C++ line format; new phase `kill`) |
| 3 | crash recovery (SIGKILL), `database-sync` none and flush | done: `live/sync_live.py --phase kill`, two runs, 22 of 22 checks each |
| 4 | threads: handles, notes, `run.rs` structure for a second subsystem | done: `run::Subsystem` / `NodeHandle` (the status endpoint is one); `NOTES.md`, "Threads" |
| 5 | acceptance runs, notes, review notes | done: see the runs below; `NOTES.md` is the one document; `doc/rust-node-review-notes.md` updated |
| 6 | (addition) merge `rust-node-http`, one binary that syncs and serves | **not done, not started**: see the end of this file and `NOTES.md`, "Not done: the merge of `rust-node-http`" |

## Judgment calls so far

1. **Layout.** `rust/node/psinode` is the node (node workspace, from the sync
   side). The `rust/` side's `rust/node/psinode` (program_options port, option
   table, listen specs, host configuration JSON, config rewriting, the
   config tool, the capture scripts, fixtures and the two offline tests)
   became a library crate **`rust/node/psinode-options`**, member of `rust/`,
   moved with `git mv` so history follows. Reason: the HTTP worker's crate
   (`rust/node/psinode-http`, branch `rust-node-http`, seen read-only in its
   worktree) depends on these modules, and the node will depend on
   `psinode-http`; had they become modules of `rust/node/psinode` that would be
   a dependency cycle. It also keeps the 301-entry corpus test out of the
   wasmtime build. `rust/node/psinode` re-exports the modules, so
   `psinode::options` etc. still name them.
   `psinode::run::prepare` of the `rust/` side is now
   `psinode_options::startup::prepare`.
2. **Options of `psinode-rs` only** (`--status-interval`, `--dump-state`,
   `--dump-dbs`, `--artifacts`, `--reconnect-seconds`, `--stop-at-block`)
   are in the Boost-port table as *exact-only* options: found by their
   whole name only, never by prefix, not in `--help`, not in the config
   file. So the C++ help is byte-identical and the 301-entry corpus reads
   the same with them present. `PSINODE_RS_HELP=1` appends them to
   `--help`. `--status-interval` now defaults to 0 (off): a C++ node prints
   nothing on stdout.
3. **`--log-level` is gone**: the log is the config file's `[logger.*]`
   sections, as in the C++; no logger, no log. `PSINODE_RS_TRACE=1` lets
   trace records (the link's write timing) through as `debug`.
4. **`--peer` is not Rust-only after all**: the C++ takes `--peer URL` /
   `--peer=URL` on the command line and `peer = URL` in the config file;
   they are service options that x-admin reads
   (`XAdmin.cpp:636-700`). `psinode_options::options::AdminOptions` ports
   that reading (hosts, peers, p2p; "Unknown option: X" for anything else,
   which stops the node as it stops the C++ node). The peers go to the
   outgoing connector.
5. **Log bridge**: the node crates keep logging through the `log` crate;
   `psinode::logging` turns each record into a C++-kind record (Channel =
   target; a leading `block <num> <id>: ` becomes the `BlockId` attribute,
   a leading `[peer N] ` the `PeerId` attribute) for the configured
   loggers. Chosen over rewriting ~90 call sites; the replay tests read the
   raw texts and are unchanged.
6. **"Not implemented" report**: every option that was *given* (command
   line or config file) and has no subsystem is logged at `warning` as
   `not implemented in psinode-rs yet: <option>` when the node starts
   (`psinode::settings`). Defaults are not reported. `producer`,
   `passphrase-file`, `database-template` only when not empty; `p2p` only
   when on.
7. **Keys**: `--key` values are loaded by `psinode-prover` (as the option
   reader already did) and each is checked at start by proving and
   natively verifying its own claim; the node does not sign. Block
   signatures are still verified by the chain's verify services (a
   consensus rule), not natively.
8. **`PSINODE_RS_PRINT_CONFIG=1`** makes the binary print the effective
   configuration as JSON and exit 0 (what `psinode-rs` of the `rust/` side
   did always); the differential check uses it.
9. `psinode-config`'s file logger now creates the directories of its file
   (Boost does); a first start configures loggers before the database
   directory exists.
10. The database is opened with the C++ arguments: `open_mode::resize`,
   32 MiB sizing hints (the sync side used `Create` and 1 GiB hints; the
   hints reserve nothing).

## Live runs with the integrated binary (logs: `/tmp/psinode-rs-integ-build/live-*.log`)

* through (run 0): PASSED, 7 checks, 0 failed. 209 blocks, 1,256 rows
  byte-identical on the C++ node behind the Rust node, slowest of 378
  writes 0.12 s, SIGTERM 0.02 s.
* kill (run 0, seed 20261202, `--before-seconds 90`): PASSED, 22 checks,
  0 failed. 20 SIGKILLs: 5 mid-sync + 5 mid-follow for `database-sync`
  none and for flush; every restart said "recovering", read a head not
  behind the last head it had reported (equal in all 20), went on; both
  nodes ended on the producer's last block 269 with 268 ids equal and
  1,336 rows byte-identical, also when their stores were read by the C++
  psitest. (In this run the kill came within a millisecond of a status
  answer; the script now waits a random 0 to 80 ms first, so that it lands
  anywhere in a block. Rerun pending.)
* clippy `-D warnings` clean: psinode, psinode-native (node workspace);
  psinode-options, psinode-config, psinode-storage (`rust/`). Two findings
  fixed in `run.rs` and `main.rs` after the two runs above (no behaviour
  change); all phases are rerun with the final binary: single, bad,
  cluster, through, kill, in that order (`live-*-final.log`).
* single (final binary, `--no-through`): PASSED, 32 checks, 0 failed.
  Catch-up 188 blocks in 24.0 s; follow 130 samples, lag 0; SIGTERM
  mid-sync (block 65 of 187) and mid-follow (block 289), resumed from the
  stored head; 380 ids equal for rs1 and rs2; 1,485 rows (1,005 + 480)
  byte-identical, also read by the C++ psitest; `psibase create-snapshot`
  of both Rust directories byte-identical to the producer's (39,433,682
  bytes); 4 stops, longest 0.13 s.
* bad (final binary): PASSED, 34 checks, 0 failed: for the five kinds of
  corrupted block the same reason and the same action as the C++ node
  (three disconnect the peer; a changed transaction and a changed
  `startblock` end both nodes with a consensus failure, exit status 1);
  both recover; 5 stops, the longest 0.07 s.
* cluster (final binary, run 1): 17 checks, **1 failed**, and the failure
  is the script's: "the Rust node behind the same kind of relay did the
  same (8 proofs, last commit 59)". The pair of followers behind the
  proof-rewriting relays starts when the chain is ~50 blocks long; the
  script evaluated both right after the tenth BFT block, 24 s later, when
  rs-aux (which needs ~22 s for the nine package-installing blocks in a
  debug build, nothing compiled: "0 compiled, 23 loaded from the cache")
  was at block 59 and 0.3 s short of the first rewritten proof. Its log
  shows it then committed 62, 63, 65 ... 73, each on a rewritten proof, as
  the C++ follower did (which had committed 62..69 by the evaluation). In
  the sync branch's runs the BFT phase came at blocks 36..43 and the race
  went the other way. Script fixed: it waits (at most 120 s) until rs-aux
  has the block the C++ follower has before it compares. Everything else
  in this run passed: 110 ids equal to the C++ follower's, the same 58
  commits in the same order (worst +0.04 s), last irreversible 109 on
  both, 1,014 rows byte-identical, view change and election followed.
  Rerun pending (after through and kill).
* through (final binary, `--through-blocks 120 --rs-trace`): PASSED, 7
  checks, 0 failed. 328 blocks to the C++ node behind the Rust node, 1,375
  rows byte-identical, slowest of 735 writes 0.40 s, SIGTERM 0.04 s. (The
  machine's load average was 30 to 50 from other sessions' builds: the
  first 130 blocks took 131 s where run 0 took 55 s.)
* kill (final binary, seed 20261203, 0 to 80 ms between status and kill):
  PASSED, 22 checks, 0 failed. 20 SIGKILLs (5 mid-sync + 5 mid-follow,
  `database-sync` none and flush), 20 recoveries; head read after the
  restart never behind the head last reported (equal 19 times, 4 blocks
  ahead once); both nodes on the producer's last block 363, 362 ids equal,
  none missing over 11 starts each, 1,419 rows (983 + 436) byte-identical,
  also read by the C++ psitest; 694 and 520 state checksums verified, no
  consensus failure.
* next: cluster rerun (script fix), capture replays, node-workspace
  offline tests, config_check.py against the live C++ node, notes.
* cluster (final binary, run 2, with the script's wait): PASSED, 17 checks,
  0 failed. 88 ids equal to the C++ follower's (blocks 2..89), the same 55
  commits in the same order (worst +0.04 s), last irreversible 85 on both,
  1,040 rows byte-identical; view change (term 1 to 2) and election (2 to
  3) followed; both followers behind the proof-rewriting relays committed
  on the 8 rewritten proofs (blocks 41..48); 2 stops, the longest 0.02 s.
* offline, final code, node workspace: psinode 21 (the 7 replays skipped
  without the capture variable), psinode-native 33, psinode-replay 5,
  psinode-vm 37 (1 ignored): all pass. `rust/`: psinode-options 17,
  psinode-config 28, psinode-prover 30, psinode-net 25 (3 ignored),
  psinode-storage 21, psinode-difftest 18, psinode-admission 20 (9
  ignored): all pass.
* capture replays (`PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`):
  7 of 7, 224 s.
* `psinode-options/capture/config_check.py` against the live C++ node with
  the node's binary (25 minutes): no difference between the programs. 297
  of 301 entries agreed at once; 4 consecutive ones failed because the C++
  node did not start ("share/psibase/packages/index.json: json: expected
  '{'": another session rewrote that file of the build tree at that
  minute); their group of 28 was run again (`--only 'style:'`) and agrees.
  Rewrites 83 of 83 identical; help equal. The new record is not committed
  (free ports differ).

## Addition from the coordinator (arrived during the acceptance runs)

Merge `rust-node-http` (`4452df94e`) and make `psinode-rs` sync and serve
HTTP, AFTER the original scope is committed; allowed to stop after the
original scope if it cannot be finished cleanly.

**Decision: stopped after the original scope. The HTTP merge is not
started; the tree is not half-merged.** Reason: it is a second integration
of this one's size (two run loops onto one thread, the local services, the
watchdog and sockets inside a syncing node, and then every live phase and
`http_diff.py` again), and every result in this file is about the
committed code; a merged tree whose live gate had not been rerun would not
be. What was looked at without changing anything (`git merge-tree`: three
one-line conflicts; `psinode-http` must depend on `psinode-options`; how
its `Executor` maps onto `NodeHandle`) and the order of work are in
`NOTES.md`, "Not done: the merge of `rust-node-http`, and what the next
tasks need".

The clean point to fall back to, or to start the HTTP merge from, is the
commit whose subject starts "One NOTES.md for the node and its
configuration".

# Progress (the HTTP merge: `rust-node-http` `4452df94e` into `rust-node-integrate`)

Started from `415446fab` (accepted by the coordinator; `rust-node` on GitHub
is that commit). Fall-back point: `415446fab`.

| # | Step | State |
|---|---|---|
| H1 | `git merge rust-node-http`; `psinode-http` depends on `psinode-options`; both workspaces build; offline tests of every side | done (merge commit): 3 list conflicts; node workspace offline: psinode 22, psinode-http 21, psinode-native 52 (12 unit + 12 sockets/watchdog new), replay 5, vm 37 |
| H2 | HTTP server in the run loop: `Executor` on the node thread, local services installed, listeners from the real options | code done in the merge commit (`psinode/src/http.rs`; `psinode_http::start_on`, `Node::turn`, `HttpConfig::extra_get`); smoke test on an empty database: local services installed, `/native/admin/status` answered through x-admin, SIGTERM 0.15 s. Live acceptance pending |
| H3 | watchdog and sockets live in the syncing node | done: `psinode_http::node::Node::new` puts them into the fork database's `SystemContext`; every live phase ran with them |
| H4 | acceptance: offline, `http_diff.py` (stopped state, then while following), `sync_live.py` five phases with HTTP, SIGTERM with open connections | done: see "HTTP merge, runs" below |
| H5 | NOTES.md: the merged state, the next tasks (T23, T20, T26) | done: "The HTTP server in the node", "Results of the HTTP merge", "What the next tasks need"; `doc/rust-node-review-notes.md` |

Judgment calls of the HTTP merge:

1. **The HTTP server is not a `run::Subsystem`** as the earlier outline
   said. A `Subsystem` lives off the node thread; the HTTP crate's `Node`
   executes services and so lives *on* it. The loop knows it by name
   (`crate::http::Http`): one `select!` arm for its jobs, one for the run
   queue's wake-up, a `turn()` after every event.
2. **`Executor::post` goes to a queue of its own** (unbounded, like the
   C++), not through `NodeHandle::call`: its jobs take the HTTP node, not
   the chain's `Node`.
3. **Without `share/psibase/packages` beside the binary there is no HTTP
   server** (a warning says so) and the unix sockets serve the old status
   endpoint; `PSINODE_RS_PREFIX` names an installation for a binary in a
   build directory. This keeps the offline tests and bare runs working.
4. **The Rust node's status targets moved** to `/native/admin/rs/status`
   and `/native/admin/rs/state-checksum` when HTTP is on (the C++
   `/native/admin/status` is the HTTP crate's); host `x-admin.<host>`.
5. `service-threads` is accepted and reported ("queries run on the
   execution thread, between blocks"); TLS listeners are reported; `host`,
   `http-timeout`, `database-template`, plain `listen` are acted on.
6. The host configuration a service changes (`PUT /config`) only changes
   the HTTP idle timeout (the HTTP crate does that itself); rewriting the
   config file, the loggers and the listeners on such a change is not
   wired (`on_host_config` is not set).

HTTP merge, runs:

* First start with `--peer`: `x-http::startSession` aborted, "Failed to
  open socket": x-admin hands the peers of the service options to x-peers,
  which calls `socketOpen` (not ported in `psinode-http`). The node's own
  connector has the peers, so the document the services read is now written
  without them (`AdminOptions::without_peers`).
* `http_diff.py` with the unified binary as the Rust side
  (`PSINODE_HTTP_RS=.../psinode-rs`; the Rust node gets the chain from the
  C++ follower as a peer and serves at its head, block 44): **444 of 449
  equal**. The 5: the 3 known PSSZ wordings (`push_boot` with garbage), and
  2 new ones, both `GET /peers` on x-peers: the C++ follower lists one peer,
  which is the Rust node that is connected to it for this test, and the
  Rust node lists none (its connection is the native connector's, which
  x-peers does not know: the gap of T20). With `psinode-http-serve` (no
  peer on either side) these two were equal. Limits and timeouts measured
  equal (4.0 s). Log: `/tmp/psinode-rs-integ-build/http-diff-2.log`.
* next: `sync_live.py --phase http` (the corpus while both follow a live
  producer), then single, bad, cluster, through, kill with HTTP listening.
* `sync_live.py --phase http` (unified binary, the corpus twice, while a
  C++ follower and the Rust node follow a producer from block 21 to 135):
  PASSED, 4 checks. 716 of 726 answers alike; 614 name a block, 92
  different blocks named; 31 requests sent again (heads differed); the 10
  that differ: 6 = the 3 PSSZ wordings twice, 4 = `GET /peers` twice in two
  forms (the Rust node's x-peers lists no peer). SIGTERM with 5 open
  connections (one half a request) and requests in flight: status 0 in
  0.15 s (first run).
* running: single, bad, cluster, through, kill with HTTP listening
  (`/tmp/psinode-rs-integ-build/live2-*.log`, `all2.log`).
* single with HTTP listening and local services installed: PASSED, 32 of
  32. State still byte-identical: 395 ids, 1,500 rows (1,005 + 495) for
  rs1 and rs2, also read by the C++ psitest; `create-snapshot` identical
  (39,454,555 bytes). Catch-up 189 blocks in 28.9 s; lag 0; 4 stops, the
  longest 0.26 s.
* bad with HTTP: PASSED, 34 of 34; 5 stops, the longest 0.14 s.
* cluster with HTTP: PASSED, 17 of 17: 89 ids, the same 56 commits, 1,041 rows byte-identical; 2 stops, the longest 0.20 s.
* through with HTTP: PASSED, 7 of 7: 220 blocks, 1,267 rows byte-identical; slowest of 407 writes 0.13 s; SIGTERM 0.13 s.
* kill with HTTP (seed 20261204): PASSED, 22 of 22: 20 SIGKILLs (one during the installation of the local services, before the node answered), 20 recoveries, never behind; 278 ids, 1,345 rows byte-identical for both modes, also read by the C++ psitest.
* `http_diff.py`, stopped state, unified binary, no peer on either side
  while comparing (the Rust node syncs from the C++ follower, then is
  started again without the peer):
  - on the kept capture of the first run: 445 of 449; the 3 PSSZ wordings
    and `GET /common/common-lib.js` on x-admin (224,625 bytes on the C++
    node, 227,698 on the Rust node). Cause: another session rebuilt
    `XAdmin.psi`, `XCommonApi.psi`, `CommonApi.psi` in the build tree at
    07:47, between the C++ node's installation of its local services
    (07:29) and the Rust node's (07:56). Not the node's.
  - on a fresh capture (`/tmp/psinode-rs-integ-http2`): **446 of 449**, the
    3 known PSSZ wordings. `/tmp/psinode-rs-integ-build/http-diff-4.log`.
* next: offline tests of every side with the final code, clippy, notes,
  review notes, commit.
* offline, final code: `rust/` 159 passed (12 ignored); node workspace:
  psinode 22, psinode-http 21, psinode-native 53, psinode-replay 5,
  psinode-vm 37 (1 ignored); capture replays 7 of 7 (228 s); clippy clean
  (psinode, psinode-http, psinode-native, psinode-options, psinode-config,
  psinode-storage).
* `psinode-http/tests/data/recorded-unbooted.json` recorded again
  (`http_diff.py --record-unbooted`): the test reads the node-local
  services from the build tree, where another session rebuilt `XAdmin.psi`
  and `XCommonApi.psi` at 07:47; 1 exchange of 413 changed (`GET
  /common/common-lib.js` on x-admin). It passed before that rebuild with
  the old record and passes after it with the new one.

**State: the HTTP merge is complete and committed.** The binary that ran
every live phase above was built at 07:30 from the sources of commit
`8b73ac3e3`; nothing under `src/` changed after it. Open, in the order
they matter: `GET /peers` is empty on the Rust node (T20); queries on the
execution thread; a configuration change through x-admin is not applied;
subjective state not compared with a C++ node's. `NOTES.md`, "What the
next tasks need", has T23, T20 and T26 (what the merge of
`rust-node-snapshot` will touch).

# Progress (frozen C++ reference; merge of `rust-node-snapshot`)

Started from `5efda97e1` (accepted; `rust-node` on GitHub is that commit).

| # | Step | State |
|---|---|---|
| F1 | every script default and NOTES.md names `/Users/dlarimer/psibase-cpp-reference` instead of the live build tree; fixtures that read the tree re-recorded; offline tests of both workspaces | done. 20 files changed path (the five recorded fixture files that *mention* the live tree as where they were recorded are left as records). `psinode-http/tests/data/recorded-unbooted.json` re-recorded against the frozen copy: 4 of 413 exchanges changed (x-admin's `/`, `/` as a browser, `/index.html`, `/common/common-lib.js`: the rebuilt XAdmin package). No other test reads the tree. `psinode --help` of the frozen copy equals the fixture. `cargo test --offline --no-fail-fast`: `rust/` (the seven node crates) 159 passed, 0 failed, 12 ignored; node workspace (`--workspace`) 138 passed, 0 failed, 1 ignored. Missing from the frozen copy: `rust/release/cargo-psibase`, `_deps/simdjson-src/include`, `native/external/psizam-wasmtime/cargo/release/libpsizam_wasmtime_shim.a`, `native/libraries/net/test/`, `share/psibase/services` (none used by the gate, the HTTP differential or the option check; the two `cpp-reference/build.sh` need the second and third) |
| F2 | merge `rust-node-snapshot` (`6782456b2`); the load-snapshot tool on the current option code; offline tests incl. its 8; `sync_live.py` snapshot, snapshot-cluster, single | merged (`0b4201875`): 4 conflicts (`lib.rs`, `live/sync_live.py`, `PROGRESS.md`, `NOTES.md`); `Cargo.toml`, `status.rs` and the rest merged by themselves; the tool has its own two-argument reader and needed no port (its database open now uses the node's arguments). Offline: node workspace 152 passed, 0 failed; `rust/` 159 passed; the 8 snapshot tests pass with the capture (11 s). Live with the unified binary (HTTP on) and the frozen reference: see below |

Runs after the snapshot merge (`/tmp/psinode-rs-integ-build/live3-*.log`):

* snapshot (unified binary, frozen reference): PASSED, 64 checks, 0 failed.
* snapshot-cluster: PASSED, 34 checks, 0 failed (1,150 rows byte-identical on every node).
* single --no-through: PASSED, 32 checks, 0 failed (385 ids, 1,508 rows byte-identical, create-snapshot identical).
* `rust/` offline after the merge: 159 passed, 0 failed.

**State: both steps done and committed.** Nothing open from them. Missing from the frozen reference copy (not needed by anything that was run): `rust/release/cargo-psibase`, `_deps/simdjson-src/include`, `native/external/psizam-wasmtime/cargo/release/libpsizam_wasmtime_shim.a`, `native/libraries/net/test/`, `share/psibase/services`.

# T20 (peers through services): branch `rust-node-peers`

Worktree `/Users/dlarimer/psibase-rust-peers`, from `01d7d7f2e`. Updated
after each step. Scratch `/tmp/psinode-rs-peers-*`; logs of the live runs
`/tmp/psinode-rs-peers-build/live-*.log`. The live phase is
`live/sync_live.py --phase peers [--peers-parts serve,connect,reconnect,duplicates,snapshot,robust]`:

    perl -e 'alarm 1500; exec @ARGV' python3 rust/node/psinode/live/sync_live.py \
      --build /Users/dlarimer/psibase-cpp-reference \
      --state-dump /tmp/psinode-rs-peers-build/state-dump.wasm \
      --phase peers --time-limit 1450 --work /tmp/psinode-rs-peers-runN

What was built (details in `NOTES.md`, "Peers through services (T20)"):

* `psinode-native`: `Socket::enable_p2p`, `ConnectionBase` (C++
  `net::connection_base`), `Sockets::enable_p2p`, the `SET_P2P_FLAG` change
  applied at publication, `Database::socket_enable_p2p`, the row rewrite
  `WebSocketInfo` -> `P2PSocketInfo` in `verify_write_session`, the
  `socket_open` / `socket_p2p` callbacks, the native function `socketOpen`.
* `psinode-http`: `websocket.rs` (the P2P state, the two kinds of frame,
  `ConnectionBase for WebSocket`), `send_request.rs` (new: the connector
  behind `socketOpen`, `HttpClientSocket`, upgrade to a client WebSocket),
  `server.rs` (`Client`: outgoing connections on the I/O thread; the
  WebSocket loop in either role; write completions).
* `psinode`: `peer_manager.rs` (new: C++ `peer_manager.hpp` over the
  connections the services hand over), `run.rs` (the loop drains it),
  `http.rs` (the peers are back in the configuration document; the
  `socketP2P` callback; `/native/admin/rs/sockets`), `settings.rs` (`p2p`
  no longer reported). The native connector of `psinode-net` is used only
  by a node without node-local services.

| Step | State | Numbers |
|---|---|---|
| reading (notes, plan, C++: XPeers, Socket, websocket, send_request, peer_manager) | done | |
| hand-over + `socketOpen` + peer manager | done | commit `7ed263d2d` |
| **stopping point 1** (a C++ node dials the Rust node over unix and TCP and is served; `/peers` both ends) | **passed** | final: run 9 below |
| **stopping point 2** (old phases through x-peers; `http` phase `/peers` count) | **passed** with the final binary (`live-old-b-*.log`): through 6/6, single 32/32, bad 34/34, cluster 17/17, kill 22/22, http 4/4, snapshot 64/64, snapshot-cluster 34/34 | `http`: **720 of 726** alike (was 716); the 6 others are the PSSZ error text |
| **stopping point 3** (`/connect`, `/disconnect`, reconnect, duplicates) | **passed** | 15 of 15 requests alike; `--p2p` off 401 on both; reconnect: failed dial at 30.0 s, connected again at 90.0 s on both; duplicates: (made, ended) per node (4,2) (4,2) (5,2) in the mixed trio and in the C++ trio, nothing after 45 s of 75 s |
| **stopping point 4** (snapshot to a C++ node that dials in) | **passed** | far: "Receiving snapshot from peer", 3 headers, 23 parts, 1,668 rows, head 380, followed to 573, state byte-identical |
| **stopping point 5** (robustness of `/p2p`) | **passed** | 11 kinds of client, 28 connections; 10 as the C++; 1 known difference (the C++ keeps a dead socket, the Rust node closes it); socket set back at baseline (4 sockets, 3 WebSockets) |
| the whole `--phase peers` (run 9, final binary) | **102 checks, 0 failed** | `/tmp/psinode-rs-peers-build/live-peers-9.log`; 7 Rust nodes and 11 C++ followers on block 573, 1,916 rows byte-identical to the producer's |
| offline | passed | node workspace (`rust/node/psinode-vm`, `--workspace`): 158 passed, 0 failed, 1 ignored; `rust/` node crates: 159 passed, 0 failed, 12 ignored; clippy `-D warnings` clean for psinode, psinode-http, psinode-native |
| notes | done | `NOTES.md` "Peers through services (T20)" (the "not started" section is replaced); `../psinode-http/NOTES.md`, `../psinode-native/NOTES.md`, `../psinode-net/NOTES.md`; `doc/rust-node-review-notes.md` |

Runs of `--phase peers` (logs `/tmp/psinode-rs-peers-build/live-peers-N.log`):
1-2 serve only (the hand-over worked at the first run; the failures were
the script's); 3 connect; 4 hung in the script (`activity(seconds=0)` ran
for ever; fixed); 5 reconnect + duplicates (C++ disconnects were counted by
the wrong log line; a node that was still syncing kept the C++ producer
from shutting down); 6 all parts (robust: the test client did not answer
close frames; one socket left over: the dead-socket case); 7 serve + robust
(no close frame on a protocol error: fixed); 8 all parts, 105 checks, 2
failed (a C++ peer logged "Socket is not connected" for an orderly close:
the teardown was missing; a C++ node of the reference trio hung at
shutdown: C++ only); **9: 102 checks, 0 failed**.

Found in the node on the way (each fixed and in the notes): a stopping
node let x-peers dial its peers again; no close frame on protocol errors;
no teardown after the close handshake; a WebSocket whose service failed
and that had a second message waiting was never read again (as in the
C++; judgment call 2).

Found, not T20's: a Rust node that serves peers spends about 0.3 s per
block between "New head block" and its next log line (`reset_producers` /
`blocknet_on_fork_switch` / `gc`), in the pre-T20 logs too
(`/tmp/psinode-rs-integ-1j9jpb9q/out/through/logs`): a debug build that
serves peers while it syncs gains about half a block a second on the chain.

**State: all five stopping points reached and committed.** Open: TLS;
x-proxy not run; what is in `NOTES.md`, "What a C++ node does that this
one still does not" and "Not verified". No process left running.

# Progress of branch `rust-node-snapshot` (T26), as its worker wrote it

# Snapshots (plan T26; branch `rust-node-snapshot`)

Updated after each step. Order: file -> replay -> receive -> create -> serve.
Scratch: `/tmp/psinode-rs-snap-*`. Build dir: `CARGO_TARGET_DIR=/tmp/psinode-rs-snap-build/target`.

Plan of files (new modules; edits to existing files are listed at the end):

* `../psinode-native/src/fork_db_snapshot.rs` (child module of `fork_db`,
  so it reaches `ForkDb`'s private fields with a one-line `mod`):
  `LightHeaderState`, `SnapshotLoader` (`KeyRanges`), `SnapshotSender`,
  `ForkDb::{light_validate, push_light_header, get_next_light_header_num,
  start_snapshot, add_to_snapshot, apply_snapshot, get_last_snapshot_id,
  send_snapshot}`.
* `src/snapshot.rs` (psinode): the four connection states and their
  handlers (`blocknet.hpp:535-587`, `:1193-1386`), `light_verify` of cft/bft.
* `src/load_snapshot.rs` + `src/bin/psinode-rs-load-snapshot.rs`: the port
  of `programs/snapshot/load-snapshot.cpp` + `LightValidator.hpp` (native,
  since `psitest` is not ported).

| Step | State | Notes |
|---|---|---|
| reading (plan, C++ sources, existing Rust) | done | |
| `fork_db_snapshot.rs` (native): LightHeaderState, SnapshotLoader, SnapshotSender, apply_snapshot, get_last_snapshot_id, get_next_light_header_num | written, compiles, 3 unit tests of `KeyRanges` | |
| `snapshot.rs` (psinode): the 4 connection states, sender + receiver, light_verify | written | marked edits in blocknet.rs / node.rs / bft.rs / lib.rs |
| `load_snapshot.rs` + `src/bin/psinode-rs-load-snapshot.rs` | written; loads `single/a.light.snapshot` of the capture (head 204) | new dep of psinode: flate2 (already in the lock file) |
| offline tests `tests/snapshot.rs` (need `PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`) | **8 of 8 pass** (12 s) | file load x5 (4 load, `cluster/c.snapshot` refused exactly as the C++ tool refuses it), 14 corrupted files refused with db unchanged, replay of `relay-g-e.p2pcap` into the receiver (state = g's: 854 + 124 rows, 7 node-local rows, 7 block log rows, 2 proofs), the sender's 30 frames byte-identical to C++ `e`'s (35,066,785 bytes), Rust->Rust serve, 15 changed transfers refused, header signature check map |

Found so far (details go to NOTES.md):
* C++: `create-snapshot --blocks` of a chain that left BFT cannot be loaded into a new database by `load-snapshot` ("BFT requires auxConsensusData to prove irreversibility"): confirmed with the C++ tool on `cluster/c.snapshot`.
* C++: a node that got its snapshot over p2p stores no block proof for a header with an empty signature; the producer does (empty value). So `create-snapshot` of such a node differs from the producer's by those rows (capture: `c.light.snapshot` 35,060,255 bytes, `g.light.snapshot` 35,060,223: two empty BlockProof rows).
* C++: `KeyRanges::add` "merge both" then falls through to "merge left" and loses the right range's end.
* C++: `apply_snapshot` "Producers must be in order": `prev` never advanced (as verifyMsig).
* C++: light headers: only the header that ends a CFT change has its signature checked (block 20 of the capture); the others (block 43) are stored unverified.
* C++: `LightValidator::stateHash` and `StateChecksum hash` in load-snapshot.cpp are uninitialized.

Next: cargo test of all crates + clippy, commit; then `sync_live.py --phase snapshot` (file, receive, create, serve live).
| commit 1 (`rust: snapshots: ...`, offline work) | done | |
| `ws-relay --corrupt part@N / snapsig@0` (difftest tool) | done | |
| status JSON: `logStart`, `snapshot{...}`; two Rust-only info log lines | done | status.rs: additive |
| `load_snapshot` takes `notes` out-parameter (stderr lines also on refusal) | done; tests 8/8 | |
| `live/sync_live.py --phase snapshot` | written; run 1 started (`/tmp/psinode-rs-snap-run1`, log `/tmp/psinode-rs-snap-build/live-snapshot-1.log`) | command below |

Live command (from the repository root):

    perl -e 'alarm 1500; exec @ARGV' python3 rust/node/psinode/live/sync_live.py \
      --build /Users/dlarimer/psibase-tokens2-build \
      --state-dump /tmp/psinode-rs-snap-build/state-dump.wasm \
      --phase snapshot --time-limit 1450 --work /tmp/psinode-rs-snap-runN --keep

(`state-dump.wasm` copied from `/Users/dlarimer/psibase-rust-node/rust/psinode-difftest/state-dump/target/wasm32-wasip1/release/`.)
| live `--phase snapshot` run 1 | **PASSED: 64 checks, 0 failed** (log and out kept in `/tmp/psinode-rs-snap-build/keep/`) | file: snapshot at block 219 of a 220-block chain, 1,525 rows equal to the C++ tool's load; 14 corrupted files, both tools the same words, Rust db empty after each; receive: rsp loaded block 219 from C++ e (5 headers, 25 parts, 1,517 rows); corrupt relays: same reason as C++ ("State checksum does not match", "signature invalid"), clean retry loads; serve: C++ h from rss (file-loaded), C++ h2 from rsp (p2p-loaded), states byte-identical to the producer's (1,684 rows), nothing above info in their logs; follow 70 s lag <= 1; create-snapshot: rsg/rsf/rss byte-identical to the producer's (38,174,783 bytes), p2p-loaded Rust nodes byte-identical to p2p-loaded C++ g (38,174,751: the empty block proofs) |
| caveat of run 1 | the `--blocks` file check used a file made without `--blocks` (script bug, fixed): rerun needed | |
| live `--phase snapshot` run 2 (script with the `--blocks` fix; final binary) | **PASSED: 64 checks, 0 failed** | snapshot at block 219; `--blocks` file: both tools load it, 1,953 rows equal (218 block log rows, 218 proofs), 75,667,157-byte dumps identical; the rest as run 1 (producer ended on 315; create-snapshot 38,174,855 bytes identical for a, e, rsg, rsf, rss; 38,174,823 for g, h, h2, cpart, csnapsig, rsp, rspart, rssnapsig) |
| offline: Rust-loaded `cluster/c.light.snapshot` (BFT history) has the node-local rows the C++ loader wrote (`node-e.statedump`): 7 rows | passes | |
| native NOTES: section "Snapshots in the fork database", "In the C++" 7-10 | written | |
| psinode NOTES: table rows, commands; the "Snapshots" section drafted in `/tmp/psinode-rs-snap-build/notes-snapshots.md` (not yet in NOTES.md) | in progress | |
| `--phase snapshot-cluster` (test_snapshot.py's chain: CFT, BFT, CFT; BFT proof in the file) | written, not yet run | next |
| reruns of single / bad / cluster / through | pending | after snapshot-cluster |
| live `--phase snapshot-cluster` run 2 (run 1: script pushed to a non-producer, timed out) | 34 checks, **2 failed, both in the script's create comparison, not in the node**: with 3 CFT producers a node with one way to the producers holds only b's signature for a checkpoint (C++ g, h, h2 too: 36,049,842 bytes; rsp byte-identical to g), nodes with peers b and c hold all three (b, e, rsg, rsf byte-identical: 36,050,232). rss (file-loaded, single producer peer b) = b's file less two signatures. Everything else passed: file with a BFT proof loaded by both tools (1,052 rows identical), damaged BFT proof refused with the same words, receive (7 headers, 24 parts, 1,041 rows, producers CFT:[a,b,c]), serve to h and h2, states identical (1,108 rows) | criterion rewritten (rows equal, signatures a subset of the producer's); rerun as run 3 |
| live `--phase snapshot-cluster` run 3 | did not start: C++ node d exited at startup with "Invalid zip" while mounting the build tree's packages (not ours; another session was presumably writing there); 0 checks | rerun |
| live `--phase snapshot-cluster` run 4 (final script) | **PASSED: 34 checks, 0 failed** (`/tmp/psinode-rs-snap-build/keep/live-snapshot-cluster-4.log`) | snapshot at block 40 (CFT:[a,b,c] after BFT), 7 headers; rsp loaded block 48 over p2p; all ended on 109; create-snapshot: rsg, rsf byte-identical to C++ e (3 signatures; b's differs from e's only in signature order); rsp byte-identical to C++ g, h, h2 (1 signature); rss = b's rows with 1 of b's 3 signatures |
| reruns of the old phases (through, bad, cluster, single), sequential, logs `/tmp/psinode-rs-snap-build/live-old-<phase>.log` | started | |
| reruns of the old phases (final binary) | **all pass**: through 6 checks, bad 34, cluster 17, single 37; 0 failed | logs in `/tmp/psinode-rs-snap-build/keep/live-old-*.log` |
| final offline: `cargo test` psinode (9 unit, 7 replay, 4 routing, 8 snapshot; with the capture) and psinode-native (36); from `rust/`: psinode-difftest and psinode-net (43 pass, 3 ignored); clippy `-D warnings` clean for psinode, psinode-native, psinode-difftest | passed | |
| NOTES.md: section "Snapshots (plan T26)", "In the C++" 11-18; native NOTES | written | |

**T26 state: done in every acceptance item** (file, replay, receive, create, serve). Open, by design or dependency: a C++ node connecting *to* the Rust node (needs the listener, T20); a Rust producer signing checkpoints (T23); see NOTES.md "Snapshots", "Not verified". No process is left running; scratch directories of the runs are deleted; `/tmp/psinode-rs-snap-build/` keeps logs (6 MB), compiled artifacts and `state-dump.wasm`.

# Production (plan T23, T24, T25; branch `rust-node-produce`)

Started 2026-12-02 in the worktree `/Users/dlarimer/psibase-rust-produce`
(`rust-node` at `9d554e53a`). Updated after each step, so that a restart
loses nothing. Scratch: `/tmp/psinode-rs-prod-*`; build directory
`CARGO_TARGET_DIR=/tmp/psinode-rs-prod-build/target` (logs beside it).
C++ reference: `/Users/dlarimer/psibase-cpp-reference` (read-only).

Order of work: A (single producer, T23) -> B (CFT as a producer, T24) ->
C (BFT as a producer, joint consensus, T25).

## Files

New: `src/producer.rs` (the producing half of `blocknet.hpp`, signing,
the producer broadcast forms, timers, the producer socket, the native
endpoints `push_boot` and `keys`).
Rewritten: `src/cft.rs` (the whole of `cft.hpp`: election timer, votes,
match index).
Existing files changed (additive, marked `T23`): `src/blocknet.rs`
(`reset_producers` leader part, `consensus_on_fork_switch`,
`on_produce_block`, `consensus_on_accept_block`), `src/node.rs` (two fields,
`Node::unloaded`, `WasmProducerMessage` to the services), `src/run.rs`
(deadline arm, transaction arm, `flush_production`, the loan of the node to
HTTP jobs, `new_producer`, `async_shutdown`), `src/http.rs` (one line:
`install_native_endpoints`), `src/settings.rs` (`producer`, `key`,
`proof-timeout-ms` are implemented), `src/bft.rs` (producer hooks),
`src/lib.rs`; `../psinode-native/src/fork_db.rs` (production side:
`start_block`, `finish_block`, `push_transaction`, `next_transaction`,
`sign`, the pending block in `async_switch_fork`, `on_state_checksum`
signs), `block_context.rs` (`call_next_transaction`,
`verify_proof_limited`), `prover.rs` (`CheckedProver`).

## Steps

| # | Step | State |
|---|---|---|
| A0 | reading (plan, C++ sources, the Rust node) | done |
| A1 | ForkDb production side, block context additions | written, compiles |
| A2 | `producer.rs`, `cft.rs` in full, loop integration, endpoints | written, compiles; not yet run |
| A3 | first boot of a chain by the Rust node (`psibase boot`) | done: `psibase boot` of the frozen reference against the Rust node's `push_boot` (Minimal, Explorer, AuthSig: 24 s in a debug build); blocks on the second; `push_transaction` applied |
| A4 | `live/sync_live.py --phase produce` (written) | run 1 (`/tmp/psinode-rs-prod-build/live-produce1.log`): 30 checks, 6 failed. Passed: 167 steps of the `single` activity on the Rust producer, 0 failed; C++ follower from genesis and a C++ node syncing 66 blocks from genesis later, both ended on the Rust producer's last block (117) with 116 ids equal, rejected nothing, nothing above info in their logs; states byte-identical (1,226 rows) for the Rust producer, both C++ nodes, and the Rust database read by the C++ psitest; 2 SIGKILLs mid-production, stored head not behind the last produced block, production resumed; SIGTERM 0.13 s; `psinode-replay` of the chain equal; `psibase` create account / install package against it. Failed: (1) state checksum messages mostly not sent: the signature was published after `gc` had dropped the block from the best-chain index, so `peer_has_block` was false and the message waited for ever (fixed: `do_gc` publishes first); (2) create-snapshot differed for that reason (the followers had no signatures); (3) the push comparison compared the root action's data, which is the transaction itself with each chain's tapos (script fixed) |
| A5 | produce run 2 with the gc fix (`live-produce2.log`) | 30 checks, 3 failed, all three in the script: state checksums 83 of 83 verified by the C++ follower from genesis; `create-snapshot` byte-identical for the Rust producer and both C++ nodes (39,524,397 bytes); states identical (1,226 rows); psinode-replay equal. Script: (a) a C++ node that syncs later has no signature for checkpoints made before it connected (broadcast once; C++ producers the same): criterion now "every checkpoint of a block produced while connected"; (b) the push comparison still compared the root action (old script was loaded) |
| A6 | produce runs 3 to 6 (script work: the push comparison, the packing check, the CLI) | run 4: 36 of 36; run 5: 38 checks, 2 failed, both understood (below); **run 6 (final script and binary, `--follow-seconds 60 --seed 20261206`, `live-produce6.log`): 38 checks, 0 failed.** Run 5's two: (a) the C++ follower verified 111 of 112 checkpoints: the producer was killed (SIGKILL) 0.2 s after it had signed and stored the signature of block 67's checkpoint and before the message left; after the restart the signature is in the row, and only a newly made signature is broadcast (`ForkDb.hpp:1818-1839`): the C++ has the same window. The script now tells this case from a defect by the producer's log (verified before the kill, never "Sending message: state checksum") and notes it. (b) two answers differed in `transact::kvNotify`'s size of the status row: 1,511 bytes on the Rust chain, 1,130 on the C++ chain. The row holds the pending consensus from the block N that changes the producers until N is irreversible, and during block N+1 also N's header with its `newConsensus` (as `head`); on the Rust chain two pushes ran in block N+1, on the C++ chain all ran in N. Objective state (the C++ followers hold it byte for byte), timing of the pushes. Masked with the other four chain-specific values; the sizes are in the report |
| A7 | `--phase produce-dev` (the dev packages, `--block-key`, both kinds of producer) | **13 checks, 0 failed** (`live-dev4.log`): 70 packages on both; the Rust producer's dev chain byte-identical on its C++ follower (4,511 rows, 61,844,758 bytes); every psibase command the same exit status and last line on both (the dev chain refuses what needs root's authorization, on both). `psibase boot` took 58 s against the Rust node (debug build, one thread) and 15 s against the C++ node |
| B1 | `--phase produce-cft` run 1 (`live-cft1.log`): CFT [ra,ca,cb] -> [ra,rb,ca] -> [ra,rb,rc] (r = Rust, c = C++; hub = C++ non-producer every producer connects to; Rust producers dial the hub and the C++ producers) | 45 checks, 9 failed, none in the node. Passed: three producer-set changes (joint consensus) pushed to a Rust producer; elections: Rust leader stopped -> C++ leader (term 1 -> 2), C++ leader stopped -> Rust leader (2 -> 3), Rust -> Rust (3 -> 4, 4 -> 5); a transaction pushed to a non-leader is forwarded to the leader (C++ -> Rust leader, Rust -> via C++); every node committed the same 126 blocks; state byte-identical on 3 Rust + 2 C++ producers and the hub (1,060 rows); 48 or 49 state checksums verified on every node (three signers); 6 stops <= 0.15 s. Failed: 3 x a script bug (step result); 2 x forwarding between two Rust producers, which are not neighbours here (the C++ hub drops such envelopes: "Wrong message type", review notes 6a); 3 x C++ nodes logging that warning (also for envelopes from C++ producers: `to cb: wasm prod: producer=ca`). Script fixed; rerun for the record pending |
| B2 | produce-cft run 2 (script fixed) | **44 checks, 0 failed** (`live-cft2.log`) |
| C1 | `bft.rs` producer side; `--phase produce-bft`: CFT [ra,ca,cb] -> BFT [ra,ca,cb,cc] -> BFT [ra,rb,ca,cb] -> BFT [ra,rb,rc,ca] -> CFT [ra,rb,ca] | run 1 (`live-bft1.log`): 71 checks, 2 failed; run 2: 73 checks, 2 failed: both times the two were the script's end (it stopped the producers one after another while those left elected a leader and produced more blocks, so two nodes ended a block or two behind and their head state differed in one row of a time-dependent service). Everything else passed in both: every change of the set, view changes with a Rust and with a C++ leader stopped (term +1 each, 14 s), SIGKILL of a Rust producer mid-round and its return, irreversibility on every node, the same committed blocks everywhere, state byte-identical on the nodes that ended on the hub's block, what each Rust producer signed (run 1: ra 89 prepares / 84 commits, rb 64 / 63, rc 38 / 34; never two blocks at one height in one term). Script: every producer is now stopped, then started again without a producer name, and all nodes converge on one block before the comparison. Run 3 running |
| C2 | `tests/bft_producer.rs`: a BFT producer and three scripted peers | 3 tests pass: it prepares the leader's block and commits it on a quorum of prepares; it does not prepare or commit a conflicting block of the same term whatever the others send; a view change to the next term takes it to the other fork |
| D1 | clippy `-D warnings` for psinode and psinode-native | clean |
| C3 | produce-bft run 3 (script: all nodes converge before the comparison) | **74 checks, 0 failed** (`live-bft3.log`): six leaders stopped (three Rust, three C++), SIGKILL twice, all 7 nodes on block 195, state byte-identical (1,101 rows), ra 106 prepares / 97 commits, rb 74 / 73, rc 38 / 33, never two at one height and term |
| D2 | every phase with the binary of commit `303518418` plus a clippy type alias (`live-old-*.log`, `live-final-produce.log`) | all passed: through 7, bad 34, cluster 17, kill 22 (20 SIGKILLs of followers), http 4 (716 of 726 alike, the 10 known), snapshot 64, snapshot-cluster 34, single 32; produce 39 (`live-final-produce.log`), produce-cft 45, produce-bft 76, produce-dev 13. (One produce run in between, `live-old-produce.log`: 38 checks, 2 failed, both in the script's criteria and both refined: a late C++ node misses the checkpoints signed before its connection was up, measured from the first one it verified; and a C++ node that was writing to the producer when it was killed logs "Broken pipe".) Offline: node workspace 155 passed, 0 failed, 1 ignored; `rust/` (the seven crates) 159 passed, 0 failed, 12 ignored |
| D3 | found in the final produce run's log: 0.27 s between a block's commit and its leaving, every block | cause: `ForkDb::get_block_id(1)` unpacked the boot block at every new head for a peer that synced from genesis (its `last_received` is block 1, the zero id; the cache of irreversible ids took zero for "unknown"). Measured with temporary timing lines (removed): `on_fork_switch` 266 ms, of which the common ancestor of `last_received` all of it; after the fix the block and the state signature leave in the millisecond of the commit. It also explains why 2 of 16 SIGKILLs hit the "signature stored, not sent" window (it was 0.27 s wide). One line in `psinode-native/src/fork_db.rs` |
| D4 | every phase again with the final binary (the fix of D3; `/tmp/psinode-rs-prod-build/live-fin-*.log`) | **all passed, 0 failed checks**: produce 39 (141 blocks, 110 of 110 checkpoints verified by the C++ follower from genesis, 1,257 rows and `create-snapshot` 39,524,074 bytes byte-identical on the Rust producer and both C++ nodes, 163 of 163 answers equal to a C++ producer's, 2 SIGKILLs, SIGTERM 0.15 s, psinode-replay equal); produce-dev 13 (70 packages, 4,511 rows byte-identical); produce-cft 45 (five leaders stopped, all 6 nodes on block 113, 1,054 rows byte-identical); produce-bft 72 (four BFT leaders stopped, 3 SIGKILLs of Rust producers mid-round, all 7 nodes on block 151, 1,081 rows byte-identical; signed ra 88/83, rb 64/63, rc 38/34 prepares/commits, no two at one height and term); through 7 (a C++ node synced 130 blocks through the Rust node in 25 s, where it took 59 s before D3; 1,238 rows); single 32 (388 ids, 1,511 rows, `create-snapshot` identical); cluster 17 (84 ids, 53 commits, 1,058 rows); bad 34; http 4 (716 of 726, the 10 known); snapshot 64; snapshot-cluster 34; kill 22 (20 SIGKILLs of followers, 20 recoveries; 264 ids, 1,350 rows byte-identical) |
| D5 | offline, final code | node workspace `cargo test --offline --workspace --no-fail-fast`: 155 passed, 0 failed, 1 ignored (3 new: `tests/bft_producer.rs`; `tests/settings.rs` updated: `producer`, `key`, `proof-timeout-ms` are no longer reported). With the capture (`PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`): replay_capture 7 of 7 (144 s), snapshot 8 of 8. `rust/` (psinode-options, -config, -prover, -net, -storage, -difftest, -admission): 159 passed, 0 failed, 12 ignored. clippy `-D warnings` clean: psinode, psinode-native. (One run of the workspace tests beside three live phases had `psinode-http --test robustness` fail once with "Connection refused"; alone and in the final run it passes; that crate is unchanged.) |

## Judgment calls (production)

The list is in `NOTES.md`, "Production", "Judgment calls": the Rust
producers dial and a C++ hub connects two of them; `psinode-http` and
`psinode-net` untouched (callback wrapping, a thread-local for the
endpoints, a loan of the node for `push_boot`); nothing persisted that the
C++ does not persist; `verifyMsig` kept; software keys only; no deferral
of uncompiled code; acceptance 2 as two chains with five named values
masked; two Rust-only debug log lines; the mixed clusters end by
restarting every producer without a name; the C++ tests the plan names
were not run (they need `POST /connect`).

## Every existing file changed (for the merge with `rust-node-integrate`)

`git diff 9d554e53a --stat`: `rust/node/psinode/src/run.rs` (+54: the HTTP
hooks and the `nextTransaction` flag before `Http::prepare`,
`Node::new_producer`, the deadline arm, the transaction arm,
`flush_production`, the loan around `http.run(job)`, `async_shutdown`; all
marked `T23`), `src/node.rs` (two fields, `Node::unloaded`,
`WasmProducerMessage`), `src/http.rs` (2 lines), `src/blocknet.rs`,
`src/cft.rs` (rewritten), `src/bft.rs`, `src/settings.rs`, `src/lib.rs`,
`tests/settings.rs`, `live/sync_live.py`, `NOTES.md`, `PROGRESS.md`;
`rust/node/psinode-native/src/fork_db.rs`, `block_context.rs`, `prover.rs`,
`NOTES.md`; notes only: `rust/node/psinode-http/NOTES.md`,
`rust/node/psinode-prover/NOTES.md`, `doc/rust-node-review-notes.md`. New:
`rust/node/psinode/src/producer.rs`, `rust/node/psinode/tests/bft_producer.rs`.
Not touched: `rust/node/psinode-http/src`, `rust/node/psinode-net`,
`rust/node/psinode-native/src/socket.rs`.

## Open

In `NOTES.md`, "Production", "Not verified", and "What the next tasks
need", 1. No unresolved failure: no C++ node rejected a block a Rust node
produced, in any run.

**State (2026-12-02): A, B and C are done and committed on
`rust-node-produce` (not pushed).** No process is left running. Scratch:
only `/tmp/psinode-rs-prod-build/` remains: the harness output of every
run (`live-*.log`; the final ones are `live-fin-<phase>.log`), the node
logs and reports of the final runs (`keep/<phase>/`), the scripts used
along the way (`scripts/`), the compiled artifacts and the cargo target
directory (4.7 GB; delete at will).


# Progress (merge of T20 with T23 to T25: branch `rust-node-merge2`)

Started 2026-12-02 in the worktree `/Users/dlarimer/psibase-rust-merge2`
(`rust-node` at `32fdaa90b`, merging `rust-node-peers` at `00367a7c3`).
Scratch: `/tmp/psinode-rs-merge2-*` (build and run logs in
`/tmp/psinode-rs-merge2-build/`). Updated after each step.

| # | Step | State |
|---|---|---|
| 1 | merge: textual conflicts (`lib.rs`, `sync_live.py`, three notes files) | done |
| 2 | one owner of the database callbacks (`psinode-http` `Node::new`; `HttpConfig::next_transaction`); `producer::watch_next_transaction` and the thread-local hooks removed; the production flush after the services' and the peers' turn; the node lent to HTTP jobs during shutdown too | done, builds (`cargo build --workspace --all-targets` in `rust/node/psinode-vm`) |
| 3 | offline tests, clippy | done on the final tree: `rust/node/psinode-vm` workspace 162 passed, 0 failed, 1 ignored; `rust/` node crates 159 passed, 0 failed, 12 ignored; clippy `-D warnings` clean for psinode, psinode-native, psinode-http (`/tmp/psinode-rs-merge2-build/test-vm-final.log`, `test-rust-final.log`, `clippy-final.log`) |
| 4 | the 13 existing live phases with the merged binary | done, all pass with binary 2: "Runs" below |
| 5 | new live phases: `produce-peers`, `produce-cft-mesh`, `produce-bft-mesh` | done: 52, 64, 129 checks, 0 failed |
| 6 | notes, review notes | done: `NOTES.md`, "Production with peers through services"; `../psinode-http/NOTES.md`; `doc/rust-node-review-notes.md` |

## Judgment calls and findings (merge)

1. **Owner of the database callbacks: `psinode_http::node::Node::new`.**
   It builds the whole `DatabaseCallbacks` and calls `set_callbacks` once.
   The node's two (`nextTransaction`, `socketP2P`) are given in the
   `HttpConfig` (`next_transaction` is new, beside `socket_p2p`).
   `producer::watch_next_transaction` (which re-installed a wrapped copy
   and would have dropped `socket_open` / `socket_p2p`) is gone. A node
   without local services has no HTTP side: `run.rs` installs a set with
   `next_transaction` alone there.
2. **The thread-local `HTTP_HOOKS` is gone**: `Http::prepare` takes the
   `producer::HttpHooks` (it existed only so that the production branch
   did not have to touch `http.rs`). `Http` keeps the loan and lends the
   node around every job, also the jobs it runs while the node stops.
3. **`Node::flush_production` runs after the services' turn and the
   peers' turn** of a pass (it ran before them): a posted run of
   r-transact or a block from a peer is where "transactions available",
   socket-0 messages and state signatures come from.
4. **Acceptance 3d as worded cannot pass, in the C++ either.** A
   transaction pushed to a node that is not in the producer set is not
   forwarded: C++ `ProducerMulticastSocket::send` (`blocknet.hpp:260-277`)
   sends only when the node is leader, follower or candidate. Shown live
   with two C++ nodes (`/tmp/psinode-rs-merge2-build/scripts/fwd_ref.py`):
   HTTP 200 with `"error":"Transaction expired"` after 10.7 s. The
   `produce-peers` phase pushes to a C++ and to a Rust node that do not
   produce, with a Rust and with a C++ producer, and checks that all four
   do what the C++ pair does (run t1: all four "Transaction expired", not
   included). What is forwarded is a transaction pushed to a *producer
   that is not the leader*: the mesh phases check that in all four
   pairings between direct neighbours.
5. **A C++ node that dialled over TCP does not dial again** when its peer
   is killed and restarted; one that dialled a unix socket does (at once,
   then after 30 s). Shown with C++ nodes only
   (`scripts/tcp_reconnect_ref.py`: unix back after 30 s, TCP not in
   140 s). `produce-peers` therefore runs the kill on a reference chain
   with a C++ producer first and compares who comes back by itself; a
   peer that does not is told to connect (`POST /connect`).
6. **Restart cost with checkpoints every second** (not from the merge):
   on start a node reads back from the head while the store has the
   previous block's revision (C++ `ForkDb` constructor, the same loop),
   and with `setSnapTime 1` that is every block since the first
   checkpoint; the first commit then computes every one of those state
   checksums again. The C++ does the same (`scripts/restart_ref.py`:
   "Read last committed block" 13 at head ~150) and produces 0.7 s after
   the start; the Rust debug build needs 0.07 to 0.3 s per checksum on
   the chain thread (290 checkpoints: 80 s before the next block; run
   t1). Open issue, reported.
7. **Mesh phases: C++ diallers are connected with `POST /connect`** (as
   the C++ tests do), Rust diallers have `--peer`. A C++ node with live
   `--peer`s may not shut down (T20 notes, "In the C++"), and the mesh
   phases stop and restart leaders.
8. **Found by `produce-bft-mesh` (first run, binary 1): two Rust nodes
   that write a large message to each other at the same moment stop
   talking for good.** `psinode-http`'s `websocket_session` wrote a
   message with `ws.send(..).await` inside its loop and did not read
   meanwhile. In the mesh the Rust producers rb and rc both forwarded the
   11 MB boot block to each other at 00:09:27: each waited for the other
   to read; the connection stayed open and carried nothing for 4 minutes
   (until rc was restarted). Nothing failed in that run (126 of 126; the
   only trace: 8 "Wrong message type" on C++ node cc, which was relaying
   the two nodes' forwarded transactions), and the same had happened in
   `produce-cft-mesh` (66 of 66). Neither branch could see it: it needs
   two Rust nodes that are neighbours and both have the block (T20 had no
   producers; production had no Rust neighbours). Fixed: the session has
   an outbox and reads while a message is being flushed (C++: Beast reads
   and writes independently). Offline test
   `two_nodes_that_write_a_large_message_to_each_other_at_once_both_get_it`
   (`psinode-http/tests/p2p.rs`: fails in 20 s without the fix, passes in
   5 s with it). The mixed-cluster and `produce-peers` phases now check
   every peer connection of every Rust node for silence (open 20 s or
   more, fewer than one message received per 10 s); on the logs of the
   runs with binary 1 the check names exactly rb's and rc's connection in
   both mesh runs.

9. **`produce-bft` (the hub phase) failed 2 of 75 with binary 2, and why
   it is the script that changed.** In the last set a transaction pushed
   to C++ producer ca 12 s after ca had been restarted was not applied
   (HTTP read timed out after 10 s): the Rust leader ra was not ca's
   neighbour at that moment. ra has ca as `--peer`; when ca was stopped
   ra's x-peers dialled at once (refused, 00:47:14) and would dial again
   30 s later (00:47:44); ca was back at 00:47:26 and the push came at
   00:47:38, so ca's forwarded transaction went to the hub, which does
   not relay it. On the production branch the Rust node's own connector
   retried every second (`--reconnect-seconds 1`), and the phase relied
   on that without saying so. The node now does what a C++ node with
   `--peer` does (the same wasm decides; T20 measured the same schedule
   on both), so the phase was changed, not the node: when a C++ producer
   is restarted the Rust producers that have it as `--peer` are told to
   connect at once (`POST /connect`), in the hub phases as in the mesh
   phases. `produce-cft` passed (48 of 48) before that change by timing;
   both hub phases are run again with it.

## Runs

Binary 1 (the merge commit `8112277e4`; logs in
`/tmp/psinode-rs-merge2-build/binary1/`): `through` 6 of 6, `single` 32
of 32, `bad` 34 of 34, `cluster` 17 of 17, `produce-peers` 48 of 48,
`produce-cft-mesh` 66 of 66, `produce-bft-mesh` 126 of 126 (with finding
8 present in the two mesh runs). `kill` was stopped for the rebuild.

Binary 2 (with the fix of finding 8): every phase is run again; results
below as they come.

Binary 2, as they finish (`/tmp/psinode-rs-merge2-build/live-A-*.log`,
`live-B-*.log`; two streams at a time):

* `produce-bft-mesh`: 129 checks, 0 failed (no silent connection, no
  "Wrong message type" on any C++ node).
* `produce-cft-mesh`: 64 checks, 0 failed.
* `through`: 6 of 6. `single --no-through`: 32 of 32.
* `produce-peers`: 52 checks, 0 failed. `produce-cft` (hub): 48 of 48.
* `bad` 34 of 34, `cluster` 17 of 17, `kill` 22 of 22 (20 SIGKILLs),
  `http` 4 of 4.
* `produce-bft` (hub): **73 of 75** (finding 9); to be run again with the
  changed script.
* `snapshot` 64 of 64, `snapshot-cluster` 34 of 34, `peers` 102 of 102.
* `produce`: 38 of 39 with the unchanged script (the late C++ node was
  dialled 25 s after it started: x-peers' retry; the same reliance on the
  old connector as finding 9); with the producer told to connect: **39 of
  39** (`live-C-produce.log`). `produce-dev` 13 of 13.
* With the changed script (finding 9): `produce-bft` **75 of 75**,
  `produce-cft` **49 of 49** (`live-C-*.log`).

Final state: every one of the 13 older phases and the 3 new ones passes
with binary 2; offline tests and clippy on the final tree are clean; the
binary that ran is byte-identical to a build of the final tree.

Second runs of the mesh phases with the final script
(`live-C-produce-*-mesh.log`): `produce-bft-mesh` 129 of 129,
`produce-cft-mesh` 74 of 74.

Nothing is left running (checked: no process whose command line names
`/tmp/psinode-rs-merge2`). Not pushed.
