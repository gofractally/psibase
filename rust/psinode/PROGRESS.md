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

    perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py \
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
