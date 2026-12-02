# psinode (Rust): a node that syncs, follows and verifies (notes)

(Snapshots, plan T26, were added later: the section "Snapshots" and the
entries marked T26.)

Tasks T14, T16 and T17 of `doc/rust-node-port-plan.md`, the plan's first
milestone (M1): a Rust node that connects out to C++ nodes, syncs their
chain from genesis or from its stored head, follows it live, verifies every
block, and tracks irreversibility as a C++ node that does not produce does.

"Verified" below means compared with the C++ `psinode` 0.29.0 of
`/Users/dlarimer/psibase-tokens2-build` (run in place, never written to),
live or through recordings of its peer traffic. Where something rests only
on reading the C++ sources it says so. Everything ran on arm64 macOS, rustc
1.100.0, one machine, nodes on unix sockets.

## What exists

| Where | What | Ports |
|---|---|---|
| `../psinode-native/src/fork_db.rs` (extended) | `ForkDb`: blocks and header states by id, head, irreversible block, fork choice, `insert`, `erase`, `set_subtree`, `blacklist_subtree`, `async_switch_fork`, `trySetHead`, `execute_fork`, `execute_block`, `commit` with the commit callback, `gc`, `get_common_ancestor`, `is_ancestor`, `in_best_chain`, block data rows, `getProducers`, the three `verify` overloads, `on_state_checksum`, `on_state_signature`, `should_make_snapshot`, `verify_state_checksum`, reload of `[irreversible, head]` from the store | `ForkDb.hpp:824-1305`, `:1502-1731`, `:1749-1967`, `:2163-2374` |
| `src/node.rs` | `Node`: the one object the C++ composes from mixins; the receive path of `routing_base` (dispatch, signature verification, "an error disconnects the peer") | `node.hpp`, `routing_base.hpp:102-219`, `peer_manager.hpp` as seen from above |
| `src/shortest_path_routing.rs` | the whole class: neighbour, route, source and selected tables, feasibility, retraction, seqno requests and their cache, `RequestRoutes`, envelopes (to this node; forwarded, with `validate_message`), deferred delivery, the broadcast forms, `incrementSeqno` and its timer | `shortest_path_routing.hpp` |
| `src/blocknet.rs` | connection states *start* and *ready*: the hello exchange, receiving blocks, sending blocks, `update_last_received`, `switch_fork`, `reset_producers`, `on_fork_switch`, `do_gc`, `peer_has_block`, state checksum messages | `blocknet.hpp:382-533`, `:1007-1191` |
| `src/snapshot.rs` (T26) | the connection states *SendFastForward*, *SendSnapshot*, *ReceiveFastForward*, *ReceiveSnapshot*; `adjust_peer_for_snapshot`; `light_verify` | `blocknet.hpp:535-587`, `:1193-1386`; `cft.hpp:602-624`; `bft.hpp:1636-1669` |
| `src/load_snapshot.rs`, `src/bin/psinode-rs-load-snapshot.rs` (T26) | loading a snapshot file into a database: the port of the wasm program `psibase load-snapshot` runs under `psitest` | `programs/snapshot/load-snapshot.cpp`, `LightValidator.hpp` |
| `../psinode-native/src/fork_db_snapshot.rs` (T26) | `LightHeaderState`, `SnapshotLoader`, `SnapshotSender`, `apply_snapshot`, `get_last_snapshot_id`, `get_next_light_header_num` | `ForkDb.hpp:539-812`, `:1306-1493` |
| `tests/snapshot.rs` (T26) | snapshot files of the capture loaded; corrupted files; the recorded C++ to C++ snapshot transfer replayed into the receiver and compared with the sender | plan T26 acceptance |
| `src/cft.rs` | what a node that does not vote runs: `set_producers`, `update_term`, `on_accept_block_header`, `on_accept_block`, the checks of the three message handlers | `cft.hpp:122-221`, `:259-305`, `:344-368`, `:486-586` |
| `src/bft.rs` | what a node that does not vote runs: `set_producers`, the leader rule, irreversibility proofs, prepare / commit bookkeeping, views, `set_root`, `post_send_block`, the four message handlers | `bft.hpp` except signing, timers and leadership |
| `src/run.rs` | the event loop: the peer link (`psinode-net`), SIGINT / SIGTERM, the status endpoint, the status line | the subset of `programs/psinode/main.cpp:1588-1700`, `:1948-1960` a node without services needs |
| `src/options.rs` | the command line | `main.cpp:2440-2630` (names) |
| `src/status.rs` | the status report and the state dump | (new) |
| `src/logger.rs` | a logger with the C++ channels and phrases | (new) |
| `src/main.rs` | the binary `psinode-rs` | |
| `tests/replay_capture.rs` | recordings of C++ peer traffic fed to the node (needs a capture) | plan T14 / T16 acceptance |
| `tests/routing.rs`, unit tests in `shortest_path_routing.rs` | `test_shortest_path_routing.cpp`, ported | plan T16 acceptance |
| `../psinode-native/tests/fork_db.rs` | fork choice, commit, pruning | plan T14 acceptance |
| `live/sync_live.py` | the M1 gate against live C++ nodes; phases `snapshot` and `snapshot-cluster` (T26) | plan T17 and T26 acceptance |
| `../psinode-difftest/src/bin/ws_relay.rs` (extended) | mutate mode: `--corrupt KIND@N`; for snapshots `part@N` and `snapsig@0` | plan T17 acceptance 6, T26 |

## How to run

From `rust/psinode-vm` (the node workspace). `external/psio` must exist (see
`../psinode-difftest/NOTES.md`).

```sh
# Offline (about 15 s after the first build): fork choice, routing, options.
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode -p psinode-native
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode -- -D warnings
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode-native -- -D warnings

# With a full capture of the C++ nodes' peer traffic (about 3 minutes; the
# capture is made as ../psinode-difftest/NOTES.md says). The second variable
# keeps compiled services between runs.
PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full \
PSINODE_RS_TEST_ARTIFACTS=/tmp/psinode-rs-sync-build/artifacts \
  perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode --test replay_capture -- --nocapture --test-threads 1

# The binary and the relay.
cargo build --offline -p psinode
cargo build --offline -p psinode-difftest --bins

# Live, against C++ nodes booted from an existing build. From the repository
# root; each phase is one chain in a new /tmp/psinode-rs-sync-* directory.
# state-dump.wasm is built as ../psinode-difftest/NOTES.md says (I used the
# copy another worktree of this commit had built).
SD=<...>/psinode-difftest/state-dump/target/wasm32-wasip1/release/state-dump.wasm
B=/Users/dlarimer/psibase-tokens2-build
perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py --build $B --state-dump $SD --phase single  --time-limit 1450
perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py --build $B --state-dump $SD --phase bad     --time-limit 1450
perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py --build $B --state-dump $SD --phase cluster --time-limit 1450
# not required for M1: a C++ node whose only peer is the Rust node
perl -e 'alarm 900; exec @ARGV' python3 rust/psinode/live/sync_live.py --build $B --state-dump $SD --phase through --time-limit 850 \
     --through-blocks 120 --rs-extra '--log-level trace'
# snapshots (T26; see "Snapshots"): a new scratch directory each
perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py --build $B --state-dump $SD --phase snapshot \
     --time-limit 1450 --work /tmp/psinode-rs-snap-run-A
perl -e 'alarm 1500; exec @ARGV' python3 rust/psinode/live/sync_live.py --build $B --state-dump $SD --phase snapshot-cluster \
     --time-limit 1450 --work /tmp/psinode-rs-snap-run-B

# snapshots offline (from rust/psinode-vm; 12 s): needs the full capture
PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full \
PSINODE_RS_TEST_ARTIFACTS=/tmp/psinode-rs-snap-build/artifacts \
  perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode --test snapshot -- --nocapture --test-threads 1

# a snapshot file into a database directory (new or existing), then the node
target/debug/psinode-rs-load-snapshot <database> <snapshot file>
target/debug/psinode-rs <database> --peer <a node of that chain>
```

The live script kills every child by PID however it ends, lists any process
whose command line still names its scratch directory (and fails if there is
one), and on success deletes the node databases and keeps `out/` (logs,
`report.json`). `--keep` keeps everything.

## The binary

```
psinode-rs <database> [options]
```

Options the C++ `psinode` has keep its names (so that the configuration
crate of branch `rust-node-cli` can take this parser's place); the others
are marked. This is everything that is parsed (`src/options.rs`):

| Option | In the C++ | Here |
|---|---|---|
| `<database>` | positional `database` | the database directory; created if missing, opened if it exists |
| `-p`, `--producer <name>` | yes | accepted only if empty: the node does not produce |
| `-l`, `--listen <path>` | yes (`endpoint`) | a unix socket path for the status endpoint; anything without a `/` is refused |
| `--peer <url>` | no option of this name: peers are the URL table of the `x-peers` service (`POST /connect`, the `peers` key it stores); the plan's T17 names the option | a peer to stay connected to; may be repeated. A unix socket path, `host:port`, `http://host:port` (`psinode_net::PeerUrl`). `https` has no TLS connector plugged in and fails to connect |
| `--database-sync none\|flush\|full` | yes | passed to the store |
| `--database-max-size <bytes>`, `--database-min-free-space <bytes>` | yes (with size suffixes) | plain numbers of bytes |
| `-h`, `--help`, `-V`, `--version` | yes | |
| `--log-level <level>` | no (`[logger.*]` sections of the config file) | Rust only. `error`, `warning`, `info` (default), `debug`, `trace`; to stderr |
| `--status-interval <seconds>` | no | Rust only. A status line on stdout when it changed, at most this often (default 1; 0: none) |
| `--dump-state <file>`, `--dump-dbs <n,n,...>` | no | Rust only. Writes the databases (default `0,2`: `service`, `native`) at the stored head and exits |
| `--artifacts <dir>` | no (the C++ uses `PSIBASE_NATIVE_AOT_CACHE`) | Rust only. Compiled services; default `<database>/native-aot-rs`; `none`: not kept |
| `--reconnect-seconds <n>` | no (30 in `x-peers`) | Rust only. Base and step of the reconnect delay |
| `--stop-at-block <n>` | no | Rust only, for tests |

No configuration file is read, and nothing else of the C++ command line is
accepted (keys, TLS, mounts, HTTP, usage metering, service threads, the
database template): an unknown option is an error, exit status 2.

**Status interface** (my choice of the three the brief offers: all three,
because each costs a few lines and tests want different ones):

* a line on stdout, `status head=<num> <id> irreversible=<num> <id> term=..
  peers=<ready>/<all> received=.. executed=.. checksums=<verified>/<computed>
  signatures=.. rejected=<id or ->`, printed when it changes, at most every
  `--status-interval` seconds, and once more when the node stops;
* `GET /native/admin/status` on the `--listen` socket: the same as JSON,
  with counters and the last rejected block and its reason
  (`src/status.rs`). `GET /native/admin/state-checksum`: the `KvMerkle`
  roots of `service` and `native` at the head, computed on request. This is
  not the node's HTTP server (plan T19): one request per connection, `GET`
  only, nothing else is served;
* `--dump-state <file>`: the state at the stored head in the file format of
  `psinode-difftest`'s `state-dump` tool, so that a dump of a C++ node's
  directory (made by the C++ `psitest`) and a dump by this binary are equal
  byte for byte exactly when the states are equal row for row.

**Stopping.** SIGINT and SIGTERM end the loop after the message being
handled (so after the block being executed): the connections are closed
with close code 1001 (the node waits at most 2 s for the peers to answer,
`run::SHUTDOWN_LIMIT`), the store is closed, exit status 0. A consensus
failure ends it with "Exiting because of consensus failure" and status 1,
as the C++. The next start reads the stored head and goes on from there.

**Logs** go to stderr: `<UTC time> [<level>] [<channel>] <text>`, with the
C++ channels (`chain`, `block`, `consensus`, `p2p`) and phrases: "Accepted
block", "New head block", "Committing block N", "Validated block: ...",
"Calculating state checksum", "Verified state checksum", "Active producers:
...", "Switching consensus: BFT", "view change: term=...", "Consensus
failure: ...", "Sending message: ...", "Received message: ...". A block is
named `block <num> <id>` in front of the phrase, where the C++ appends the
id.

## Results, by acceptance item

Live runs of 2026-12-02 (`live/sync_live.py`, psinode 0.29.0), each phase
one chain in a new scratch directory; the outputs are in
`/tmp/psinode-rs-sync-build/keep/` on the machine that ran them. The work
was interrupted once; `PROGRESS.md` says which run was before and which
after. The final binary differs from the one of the first runs in three
places, all found by the runs after the interruption: the link runs on
worker threads ("Threads"), the node drains the event queue while it shuts
down (item 4), and `get_block_id` caches ("In the C++", 10). The numbers
below are of the runs with the final binary unless they say otherwise:
single 35 of 37 checks (the two that failed are in the part that is not
required, item 6), bad 34 of 34, cluster 17 of 17, through 7 of 7. With
the first binary: single 29 of 29 (446 ids, 1,519 rows), bad 33 of 33,
cluster 16 of 16 (99 ids, 56 commits, 1,000 rows). Earlier runs failed on
mistakes in the script (a regular expression for lower-case ids, account
names that do not pack, a check that compared the reconnect behaviour of
the test set-up rather than of the nodes) and showed three real things:
item 5, and the two fixes of items 4 and 6.

**1. Catch-up: passed.** A C++ producer with a signing key and a signed
state checkpoint every second ran the capture's `single` workload (442
steps, 0 failed: accounts, signed transactions, a package install, tokens, a
producer key rotation, the failing transactions and the 114 conformance
cases, then a transfer a second). `rs1` started with an empty database at
C++ head 237 and synced 239 blocks in 28 s (a debug build; 45 s and
74 s in the two earlier runs, on a busier machine); its head had the id the C++ node
logged. At the end (item 2) the state was compared.

**2. Live follow: passed.** 129 samples over 130 s with a transfer
a second: `rs1` was at most 0 blocks behind the C++ head at any sample
(a C++ node that does not produce, `b`, attached the same way: see the
run's output), its irreversible block within 2 of its head. At the end,
with the producer stopped and every node on the producer's last block
(657):

| Compared | `rs1` | `rs2` (stopped and restarted twice) |
|---|---|---|
| block ids equal to the ids the C++ producer logged at the same heights | 656 of 656 | 656 of 656 |
| rows of `service` and `native` equal to the C++ producer's (`state-dump` of its directory by the C++ `psitest` against `--dump-state`) | 1,665 (958 + 707) of 1,665 (958 + 707), files byte-identical | 1,665 (958 + 707) of 1,665 (958 + 707), byte-identical |
| the same rows read from the Rust node's directory by the C++ `psitest` | byte-identical | byte-identical |
| state checksums computed over the whole run / of those, the ones for which a signed checksum of the producer was verified and equal / mismatches | 591 / 367 / 0 | 994 / 388 / 0 |
| blocks rejected, peers disconnected for an error | 0, 0 | 0, 0 |

Every `StateChecksumMessage` is verified against the producer's key by the
chain's verify service and compared with the node's own `KvMerkle` roots
(a mismatch at the weak threshold is a consensus failure and would have
stopped the node): none in any run. The counts differ between "computed"
and "verified" because a restarted node recomputes old checkpoints ("In the
C++", 6) and a node that is catching up receives no signature for blocks
that were checkpointed before it connected.

**3. Cluster: passed.** Four C++ producers `a b c d` (links `a-b`, `b-c`,
`c-d`, `a-c`, `b-d`), a C++ node `f` that does not produce and the Rust node
`rs`, both connected to `a` and `c`. 32 steps, 0 failed. The phases, with
the heads of the first cluster run (the second went the same way, 20 blocks
shorter because the producers changed faster):

| Phase | `rs` head at its start | What happened |
|---|---|---|
| CFT with `a b c` | 35 | joint consensus `CFT:[a]` → `CFT:[a,b,c]` |
| BFT with `a b c d` | 46 | joint consensus, "Switching consensus: BFT", prepares, commits, proofs in blocks |
| BFT, leader `b` stopped | 61 | the others time out; "view change: term=2 leader=c"; blocks of term 2 |
| `b` restarted | 67 | |
| CFT with `a b c` again | 74 | joint consensus `BFT` → `CFT`, "Switching consensus: CFT" |
| CFT, leader `c` stopped (one of the Rust node's two peers) | 83 | an election: term 3; the Rust node keeps trying to reconnect to `c` |
| end | 95 | |

| Compared | Result |
|---|---|
| block ids of `rs` equal to the ids `f` logged at the same heights | 79 of 79 (blocks 2 to 80); first run 99 of 99 |
| last block | 80 on both; first run 100 |
| "Committing block N" lines after the first producer change: `f` against `rs` | the same 53 numbers in the same order; first run 56 |
| when `rs` reached each commit of `f` | worst +0.03 s, mean +0.001 s; first run worst +0.16 s |
| last irreversible block | 78 on both; first run 95 |
| head of `rs` behind the front producer, sampled twice a second | at most 1 block |
| rows of `service` and `native` at the end, `rs` against `f` | 1,000 of 1,000 (868 + 132), files byte-identical |
| messages | 521 received, 389 sent, 0 envelopes (the producers are directly connected); first run 567 received, 375 sent (56 blocks, 162 state checksums, 40 view changes, 27 prepares, 64 route updates, 6 seqno requests, route and view requests) |
| consensus failures, rejected blocks, peers disconnected for an error | 0, 0, 0 |

Envelope forwarding, which the live topology did not need, is covered by
the recorded line `a-b-c-d` (offline, below: 284 envelopes verified and
forwarded).

**4. Kill and restart: SIGTERM passed (after a fix); SIGKILL does not
recover.** *The fix:* a node told to stop while its event queue was full
(mid-sync) or whose peers had just died took 6 s to exit, and in one case
(the stalled connection of item 6, with trace logging on) more than 60 s:
the link's tasks report their end through the event queue, and during
shutdown nobody read it, so `PeerManager::shutdown` ran to its own limit.
The loop now drains the queue while the connections close and gives up on
peers after 2 s. The live script times every stop and fails above 5 s:
5 stops in the single run, the longest 0.14 s; 0.02 s with both peers gone (`--phase through`).


`rs2` got SIGTERM mid-sync (at block 82 of 237), exited with status 0, was
started again, read its stored head ("Read head block" 82), executed
no block at or below it again, and caught up; again mid-follow (at block
349), same. It ends equal to the producer (table above). In the `bad`
phase a node that had stopped on a consensus failure was restarted the same
way. Offline: `restart_resumes_from_the_stored_head` reopens the store at
three points of a sync.

SIGKILL (tried once per single run, four runs): the next start fails, exit
status 1, with

> sal: the store at .../state was not shut down cleanly (or was never
> completely created); recovery requires a read-write open

That is the storage engine (`psitri`'s Rust port has no recovery; the
storage adapter says so at `psinode-storage/src/psitri_storage.rs:1226-1231`).
Nothing was done about it, as instructed. A node killed this way has to be
synced again from an empty directory until the engine can recover.

**5. Bad blocks: the Rust node does what the C++ node does, which for a
changed transaction is to stop.** A relay between the C++ producer and the
node under test changes one block; a Rust node and a C++ node are each put
behind such a relay.

| Change | Both nodes say | Both nodes do | Recovery |
|---|---|---|---|
| one bit of the block signature (same id) | warning on the peer: `service 'verify-k1' aborted with message: signature invalid` | disconnect the peer; the block is not kept | the genuine block on the next connection (the Rust node reconnects by itself; the C++ test node is told to) |
| the header's time (another id) | the same text | the same | the same |
| the header's producer (another id) | warning on the peer: `Invalid producer for block` | the same | the same |
| the last action of a user's transaction (same id, same signature) | warning on the block: `service 'accounts' aborted with message: invalid argument encoding for newaccount: mode out of range`, then `Consensus failure: failed to switch forks, because there is no viable head block`, `Exiting because of consensus failure` | exit with status 1 | started again, both read the block before as their head, take the genuine block and reach the producer's head |
| the block's first transaction (`transact`'s) | `service 'transact' aborted with message: invalid argument encoding for startblock: pssz: record fixed region truncated`, then the same consensus failure | exit with status 1 | the same |

In every case the reason text of the two nodes is the same, the Rust node
accepted no block that is not a block of the producer, and it ended on the
producer's head. "Does not crash" holds for the first three; for the last
two the Rust node exits deliberately, with the C++ node's messages and exit
status. Why that happens, and why it is a defect of the protocol
implementation rather than something to work around here, is "In the C++",
2: the brief says to match the C++, and a Rust node that survived would
have to decide by itself that a block with a valid id is not the block.

**5b. Irreversibility proofs (not asked for; found while porting).** In the
cluster run a second pair of followers sat behind relays that rewrote every
`BlockConfirm` to hold one producer's commit repeated and withheld the bare
prepares and commits. The C++ node advanced its irreversible block on all 8
rewritten proofs, with no complaint in its log, in both cluster runs
(blocks 50 to 57, and 36 to 43); so did the Rust node. "In the C++", 1.

**6. The C++ peers are content: yes.** No C++ node logged anything above
info about the Rust peer in any phase. What the C++ logs do hold above
info, all of it: `shutdown: Socket is not connected` on the `http` channel
(the harness closing HTTP connections); `Broken pipe` on connections that
the *relays* closed (bad phase and the aux relays, the C++ node's relay as
much as the Rust node's); and in the cluster 8 `Wrong message type`, which
is "In the C++", 3, between C++ producers (the Rust node sent no envelope
in that run, and only an envelope can cause it). No C++ node dropped the
Rust peer.

*A C++ node syncing through the Rust node* (not required): it works when
the Rust node makes both connections (`--peer` to the producer and to the
empty C++ node). `--phase through`: the C++ node got 216 blocks from the
Rust node and nothing from anyone else, ended on the producer's last block
with 1,221 rows of `service` and `native` byte-identical to the
producer's, and logged nothing above info. In the single run the same thing was started 435 blocks behind: the C++ node behind `rs3` got 651 blocks, all with the producer's ids, but the script stopped the producer while `rs3` was still 5 blocks from the head, so that run's end-state comparison of the node behind it failed (its two failed checks; the script now waits). It does not work
the other way round: the Rust node has no listener, so a C++ node cannot
connect *to* it (plan T20). Getting here took two fixes, both found by
this test: the starved writes ("Threads") and "In the C++", 10.

**7. `programs/psinode/tests/cross_engine.py`: cannot drive `psinode-rs`
yet; its checks were run by other means.** The script starts the validator
through the Python harness and then needs from it, in order:

1. the C++ command line and config file: `<binary> <dir> -l <dir>/socket
   --host <name> --host psibase.localhost --p2p`, a `<dir>/config` with
   `mount`, `http-timeout`, `usage-flush-interval` and a `[logger.stderr]`
   section. `psinode-rs` refuses `--host` and `--p2p` and reads no config
   (the configuration crate of branch `rust-node-cli` is where this lands);
2. `GET /native/admin/status` on host `x-admin.<name>` without `startup` in
   the answer: `psinode-rs` answers (any host);
3. `POST /connect` on host `x-peers.<name>` with `{"url": <socket>}`: the
   `x-peers` service, so local services and the HTTP server (plan T18 to
   T20). `--peer` does the same thing from the command line;
4. `get_block_header`: a GraphQL query to the chain's `explorer` service
   over HTTP, to compare headers at equal heights: needs RPC service
   execution over HTTP (T19);
5. `POST /shutdown` on `x-admin`: the same;
6. `psibase create-snapshot <dir> <file>` on the stopped validator's
   directory, compared byte for byte with the producer's: **this works on a
   Rust node's directory today** (the C++ tool reads the Rust store).
   In the single run `psibase create-snapshot` of `rs1`'s and of `rs2`'s directory gave the file it gave for the C++ producer's and for C++ node `b`'s: 38,454,043 bytes, sha256 `c53d5927...`, all four identical. That is the script's final "IDENTICAL".

So the script needs milestone M2 (or a 60-line shim that answers 3 to 5
natively, which would be throwaway). `live/sync_live.py --phase single` is
the same experiment with the calls replaced: connect by option, heads from
the status endpoint, ids from both logs, and both of the script's final
checks (item 6 above, and the row-for-row state dump).

**8. `cargo test`, `cargo clippy`.** Offline, from `rust/psinode-vm`:
`psinode` 17 tests (6 unit: routing arithmetic, deferred messages, options;
4 multi-node routing tests ported from `test_shortest_path_routing.cpp`; 7
capture replays that print SKIPPED without a capture), `psinode-native` 33
(9 new, of fork choice). With the capture
(`PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full`), the 7 replays:

| Test | What it shows |
|---|---|
| `follower_of_a_single_producer` | the frames C++ producer `a` sent C++ node `b`, fed to the Rust node: 207 "New head block" ids equal to `b`'s log, in order; the 204 "Committing block N" equal to `b`'s, in order; the frames sent back equal to `b`'s by type and count (1 hello, 5 route requests, 5 route updates, 192 state checksums; the init is the link's); 192 state checksums computed and 192 verified, as `b`; `native` (306 rows) and `prevAuthServices` equal to `b`'s dump |
| `restart_resumes_from_the_stored_head` | the store reopened after 82, 206 and 329 of 412 frames: the head is the stored one each time, the hello names it, the final head is the C++ chain's (208) |
| `follower_of_a_cluster_on_links_c_b_and_c_a` | both directions of the recorded links `b-c` and `c-a` of the four-producer line: CFT, BFT, CFT, the election (terms 0, 1, 2); head 61, the chain's; irreversible 59; 284 envelopes verified and forwarded, 339 signed messages verified, none dropped; nobody disconnected |
| `follower_of_a_cluster_on_link_b_a` | the same on link `a-b` (head 50, the last block that link carried) |
| `a_proof_of_one_producer_repeated_advances_irreversibility_as_in_the_cpp` | "In the C++", 1: 21 proofs rewritten, 22 prepares and commits withheld, irreversibility advances through the BFT phase |
| `blocks_served_from_the_block_log_are_the_blocks_received` | a second peer with an empty chain is served while the node syncs, its writes completing late: 207 blocks served, 203 of them from the block log, every one byte-identical to the block as it was received |
| `a_block_with_a_changed_transaction_ends_in_a_consensus_failure` | "In the C++", 2, on the three-producer chain: block 18 rejected ("blockId does not match"), the head stays on 17, then "invalid block made irreversible by a subsequent block" |

`cargo clippy --no-deps --all-targets -- -D warnings` is clean for
`psinode`, `psinode-native` and `psinode-difftest`.

What the plan's acceptance for T14 and T16 asks and was not done as
written: T14 (a) wants a capture of a *forked* cluster (workload W4 with a
partition); no capture has a fork, so fork switching is tested on synthetic
blocks only. T16 wants the frames the node emits compared with the C++
node's per quiescent interval; they are compared by type and count over the
whole recording, for the one recording of a C++ node that does not produce.
`test_consensus.cpp`'s non-producing cases were not ported as such (they
need the C++ test's mock chain); the capture replays cover the same paths
with real signatures.

## Fork choice and irreversibility, with their C++ sources

All in `ForkDb` (`../psinode-native/src/fork_db.rs`); the consensus modules
only decide the *term*, the *subtree root* and *when to commit*.

1. **Order** (`ForkDb.hpp:530-533`, `BlockHeaderState::order`): `(term,
   blockNum, blockId)`, lexicographic.
2. **The head** (`async_switch_fork`, `:1051-1099`): the greatest block of
   `byOrderIndex` with `term <= currentTerm` whose execution succeeds.
   `byOrderIndex` holds the descendants of the current subtree root that are
   not invalid (`insert`, `:857-872`; `set_subtree`, `:986-1025`). No viable
   block: consensus failure.
3. **Switching** (`trySetHead`, `:1100-1153`; `execute_fork`, `:1254-1277`):
   the block-number index is rewritten down to the fork point, the blocks
   from there up are executed in order (each on the revision of the one
   before; a block executed before is not executed again), each becomes the
   store's head as it succeeds. A switch that would cross the commit index
   is a consensus failure ("multiple conflicting forks confirmed").
4. **A block that fails** (`execute_block`, `:1191-1252`;
   `blacklist_subtree`, `:1028-1049`): it and its descendants are invalid
   and leave `byOrderIndex`; the head becomes the block before it on that
   fork and the choice is made again. The reason is logged as a warning and
   kept in `ForkDb::last_rejected`. Making an invalid block the subtree
   root is a consensus failure.
5. **Insertion** (`insert`, `:831-881`): ignored at or below the commit
   index; ignored if known; dropped if the parent has no state; the block
   signature is verified against the parent's next-producer claim and auth
   state (an error here disconnects the peer); the header state is made
   (producer schedule, auth state from `authCode`).
6. **Commit** (`commit`, `:1526-1561`): `max(min(num, head), commitIndex)`.
   For each block passed, the commit callback runs (below); fork choice is
   confined to descendants of the committed block. Never back, never past
   the head. Because `on_accept_block` runs while a fork is being executed,
   when the head is still the old one, a block that commits itself is
   committed when the *next* block is accepted: a follower's irreversible
   block is one behind its head on a single-producer chain, in both nodes.
7. **When to commit**:
   * CFT (`cft.hpp:259-305`): the header's `commitNum`, when the block is
     accepted. If the block named by `commitNum` is not in the best chain it
     becomes the subtree root when the header is accepted.
   * BFT (`bft.hpp:1468-1514`, `:1349-1373`, `:1420-1446`): the
     `BlockConfirm` a block carries for the block named by its `commitNum`
     (`validate_aux_consensus_data`: `verifyIrreversibleSignature`, then
     `commit`), or the threshold-th `CommitMessage` this node has seen for a
     block (`on_commit`). During joint consensus a threshold of each producer
     set (`block_info::confirm`, `:267-300`). A committed block outside the
     best chain becomes the subtree root or is marked to be committed when
     it is applied. A single producer's block commits itself.
   * The BFT leader rule (`:1516-1541`): the producer of a block is the
     producer at index `term % n` in account order ("Wrong producer"); a
     block that ends joint consensus carries a proof ("Missing
     irreversibility proof").
8. **Terms**: CFT adopts the term of any header it accepts (`update_term`,
   `:344-368`). BFT moves to the term of a block that got a threshold of
   prepares or commits, and to the term more than a third of the producers
   are at or beyond (`set_view`, `check_view_change_threshold`,
   `:1004-1018`, `:1168-1196`); the subtree root follows the leader's view
   change if the term is ready, else the best prepared block (`set_root`,
   `:804-859`).
9. **Joint consensus** (`ForkDb.hpp:348-381`, `:441-472`): `newConsensus` in
   a header starts it; it ends at the first block whose `commitNum` reaches
   the block that started it; the signer of a block may be from the current
   set or, once the change is pending, from the next. `get_producers` is the
   pair the consensus modules run on.
10. **Pruning** (`gc`, `:1583-1628`): blocks before the irreversible block,
    blocks at its height that are not it, blocks whose parent is gone; then
    the store's revisions before the irreversible one, except those that
    have a snapshot row.
11. **State checksums** (`blocknet.hpp:603-617`, `ForkDb.hpp:1755-1967`): a
    block with a `ScheduledSnapshotRow` gets its `KvMerkle` roots computed
    when the commit index passes it. Every `StateChecksumMessage` is
    verified (the producer must be one of the block's, the signature is
    checked by the verify service) and recorded in the block's
    `SnapshotRow`; a weak threshold of producers on a checksum other than
    this node's is a consensus failure ("state does not match producers").
    This is the cross-check the plan calls the strongest differential test:
    it ran for every checkpoint of every live run.
12. **Restart** (`ForkDb::ForkDb`, `:2192-2288`): from the stored head back
    through every stored revision. See "In the C++", 6: the irreversible
    block after a restart is the oldest block of that run of revisions, not
    the block that was irreversible when the node stopped.

## The sync state machine, as implemented

Per connection (`blocknet.rs`, `ConnectionState`):

* **Start** `{hello, hello_sent, common}`. On connect the node queues a
  hello for its head; each time a hello has been written the next one names
  the block before, until one is at or below the commit index (`committed`),
  which ends the stream. A hello from the peer: a zero id is "sync from
  genesis"; a block this node has a state for gives its ancestor in the best
  chain as the common block; a block of the block log gives itself; a
  committed block that conflicts is "No common block found" (disconnect); a
  committed block ahead of this node is remembered and the peer is waited
  for; anything else is skipped. Own hellos the peer cannot have are
  skipped. With a common block and the committed hello sent, the connection
  is ready.
* **Ready** `{last_sent, last_received}`. While `last_sent` is below the
  head, the next block of the best chain is sent, one at a time (the next
  when the write completed), followed by the prepares and commits held for
  it and whatever was deferred until the peer had it. A block received sets
  `last_received` (and `last_sent` if it is in the best chain), so nothing is
  echoed. A first block received in *start* makes the connection ready.
* A fork switch re-bases `hello`, `common`, `last_sent` on the new best
  chain.
* **Receiving a block**: `ForkDb::insert`; `on_accept_block_header` (BFT
  then CFT; an error erases the block and disconnects);
  `update_last_received`; `switch_fork`: `async_switch_fork` with
  `on_accept_block` for each block executed, then, if the head changed,
  `reset_producers` (the consensus modules get the new producer pair and
  the routing layer purges and asks for routes), the peers are re-based,
  `gc`.

*SendFastForward*, *SendSnapshot*, *ReceiveFastForward* and
*ReceiveSnapshot* are in `snapshot.rs` since T26: see "Snapshots" below.

## Snapshots (plan T26)

Added after the first milestone, on branch `rust-node-snapshot`. Everything
below was compared with the C++ `psinode` and `psibase` 0.29.0 of
`/Users/dlarimer/psibase-tokens2-build`, live or through the capture of
`../psinode-difftest` (`/tmp/psinode-rs-fixtures-full`), unless it says
"from reading".

### What a snapshot is, and the two ways one arrives

A snapshot is the `service` and `native` databases at a block whose state
checksum (`StateChecksum`: the two `KvMerkle` roots) the producers signed,
with the signatures, and with enough block headers to get from a producer
set the receiver trusts to the producer set that signed.

* **As a file** (`psibase create-snapshot`, a wasm program the C++ `psitest`
  runs on a stopped node's directory): all rows, then block log rows that
  are header-only blocks (the start, the committed block and the end of
  every consensus change; or the whole log with `--blocks`), their block
  proofs, the block data rows (BFT irreversibility proofs), and a footer
  with the checksum and the signatures. Loaded by `psibase load-snapshot`,
  another wasm program. **`psitest` is not ported, so the Rust node has a
  native loader**: `psinode-rs-load-snapshot DATABASE SNAPSHOT-FILE` (a
  second binary of this crate, `src/bin/`; judgment call 1 below), which
  is `load-snapshot.cpp` and `LightValidator.hpp` function for function
  (`src/load_snapshot.rs`). Creating a file stays with the C++ tool, which
  reads a Rust node's directory.
* **Between peers.** A node whose block log does not reach back to what a
  peer has (it started from a snapshot itself) sends the peer the headers,
  the rows in parts and the signatures. The states are in `src/snapshot.rs`,
  the objects in `../psinode-native/src/fork_db_snapshot.rs`.

### The connection states (`src/snapshot.rs`)

`ConnectionState` has the C++'s six alternatives. What the four new ones
own in the C++ (`unique_ptr`s) is in `Node::snapshot`, by peer.

| State | Entered | Does | Left |
|---|---|---|---|
| *SendFastForward* `{block_num}` | a hello that is committed and below this node's block log start, while in *Start* (`blocknet.hpp:467-479`); or this node loads a snapshot while the peer is *Ready* and has not been sent that block, is receiving headers that end before it, or is receiving an older snapshot (`adjust_peer_for_snapshot`, `:1246-1315`) | one `BlockHeaderMessage` per write: the next block after `block_num` that starts, commits or ends a consensus change (`get_next_light_header_num`), up to the last snapshot this node can send (`get_last_snapshot_id`: its own checksum with a weak threshold of signatures). The header is the block without its transactions, with its signature and `auxConsensusData` | no header left: *SendSnapshot* |
| *SendSnapshot* `{block_id}` | from *SendFastForward* | one `SnapshotPartMessage` per write (`SnapshotSender::next`: about a mebibyte of rows, `service` then `native`, key ranges `[low, high)`, an empty `high` ends a database) | the last part written: `SnapshotVerifyMessage` (the `SnapshotRow`'s checksum and signatures), and the connection is *Ready* at the snapshot block |
| *ReceiveFastForward* | a `BlockHeaderMessage` above the commit index, in any state but the two receive states (`start_receive_fast_forward`, `:1193-1212`); a `LightHeaderState` is made at the committed block | each header: `LightHeaderState::push` (the checks below); stored in the block log of a revision that is not the head | a `SnapshotPartMessage`: *ReceiveSnapshot* |
| *ReceiveSnapshot* `{block_id}` | a `SnapshotPartMessage` (there may have been no header) | each part: "Unexpected snapshot blockId", then `SnapshotLoader::add` | `SnapshotVerifyMessage`: verified and applied (*Ready* at the snapshot block; every other peer adjusted; `do_gc`; `switch_fork`), or ignored ("in the past", "its state is already known"); a header above the snapshot block: back to *ReceiveFastForward* with the same validator |

Any error in a handler disconnects the peer (the rule of `routing_base`),
and the validator, the loader and everything they wrote go with the
connection: the rows of a snapshot are written to a revision of their own
and become the node's head only in `apply_snapshot`, after every check.
(Two kinds of node-local rows are written before that, as in the C++:
`ConsensusChangeRow`s and `BlockDataRow`s of the headers. They stay after
a refused transfer.)

### What is checked, and where (in the order of the C++)

**Light headers** (`LightHeaderState::push`, `ForkDb.hpp:567-620`):

1. a header at or below the validator's block is skipped;
2. `newConsensus` while a change is pending: "Already in joint consensus";
   a change of verify services must come with their code
   (`BlockAuthState::next`: "code must be provided when changing auth
   services");
3. `sha256(JointConsensus)`, as the headers so far imply it, must be the
   header's `consensusState`: "consensus state does not match". This is
   what ties what one header announces to what the next one's producers
   signed;
4. a header whose `commitNum` reaches the start of the pending change ends
   it and is verified by `light_verify`: under CFT the block signature, by
   the producer's key in the current set, in the current auth state
   ("X is not a producer at block ..."; no check at all while the set is
   empty); under BFT the `BlockConfirm` in `auxConsensusData` must name a
   block that was seen since the change started ("Missing committed
   block") and hold a threshold of commits of the current set and of the
   next set (`verifyMsig`, with its flaw: "In the C++", 1).

**The snapshot** (`apply_snapshot`, `ForkDb.hpp:1369-1447`): "Incomplete
snapshot" (both key ranges whole); for every signature "Not a producer X"
(account and key of the validated set), "Producers must be in order", the
verify service; "Not enough signatures on snapshot" (weak threshold: 1
under CFT, `ceil(n/3)` under BFT); "State checksum does not match" (the
`KvMerkle` roots of the rows received against the signed checksum);
"Invalid status row in snapshot"; "Wrong id in snapshot" (the head of the
loaded state must be the block the parts named).

**A file** (`load_snapshot`, in the order of `load-snapshot.cpp`): the
header ("Not a snapshot file", "Unexpected snapshot version"); the row
loop ("Unexpected database id: N", "Databases are in the wrong order",
"wrong key size in blockLog", "read" for a file that ends inside a row);
"Snapshot checksum failed" (the roots of the rows read against the
footer's checksum); "Missing status row"; the chain ("Snapshot is for a
different chain" for an existing database; for a new one the block log
must start at the chain id's block: "Snapshot cannot be loaded in a new
database", "Snapshot chainId is inconsistent with block log"); the state
against its own head (`verifyState`: "Head block id does not match
header", "Consensus state does not match block header", "Auth services in
chain state do not match block header"); the producer chain
(`verifyHeaders`, `LightValidator::push`: every block of the block log
below the head, in order: "Blocks must be added in order", "Already in
joint consensus", "consensus state does not match", and at the end of a
change the proof under the *old* producers: CFT the block signature, BFT
"BFT requires auxConsensusData to prove irreversibility", "Not enough
confirmations", "Confirmations must be ordered by producer", "Missing
commits", "Block N not known"; a signature that fails is "Signature
verification failed: <the verify service's words>"); "Verification of
current producers failed" (the set the headers arrive at must be the
state's); the footer's signatures ("Snapshot is not signed", "Snapshot is
not signed by the block producers", "Not enough block producer signatures
on snapshot"). Nothing is written to the store before the last check: the
rows go to a session that is dropped on a refusal, the node-local rows are
collected and written in one batch at the end.

The file loader is stricter than the node in two places, as in the C++:
BFT commits must be in strictly ascending producer order (the tool
advances `prevAccount`; the node's `verifyMsig` does not), and a weak
threshold under BFT is `n/3 + 1` in the tool and `ceil(n/3)` in the node.

### What a loaded node is

After either way of loading: the head, the irreversible block and the
only block of the best chain are the snapshot block; its revision is
stored under its id and is the store's head; the block log holds the
consensus-change headers (and, from a `--blocks` file, the blocks);
`LogTruncateRow.start` is the snapshot block (from a file: the start of
the run of blocks that ends at the head); the `SnapshotRow` of the block
holds the checksum and the signatures, so `get_last_snapshot_id` names it
and the node can serve it at once. The node then says hello with that
block as committed; a peer that has it sends the next block. Restarting
reads the same (`ForkDb::new`): tested offline and live.

`LogTruncateRow` has exactly three uses, all ported: read when the fork
database is made, written by `apply_snapshot` and by the file loader, and
compared with a peer's committed hello to decide that the peer needs a
snapshot.

### Results, by acceptance item

Live runs of 2026-12-02 (`live/sync_live.py`), each one chain in a new
`/tmp/psinode-rs-snap-*` directory, every node on a unix socket; logs and
reports of the runs are in `/tmp/psinode-rs-snap-build/keep/` on the
machine that ran them. `snapshot`: two runs, 64 checks each, 0 failed (the
first had a script mistake in the `--blocks` part, so the second is the
record). `snapshot-cluster`: 34 checks, 0 failed, in the run with the final
script (before it: one run stopped by a script mistake, one whose create
comparison was wrong about what C++ nodes hold, see (create), and one in
which a C++ producer did not start: "Invalid zip" reading the build tree's
packages, nothing of ours). Offline: `tests/snapshot.rs`, 8 tests, with the
full capture.

**(file) passed.** A C++ producer with a key, a signed checkpoint every
second, accounts created about every second and a key rotation at block
110 (so the file's block log has five headers: two consensus changes);
stopped at block 220; `psibase create-snapshot` of its directory: the
snapshot is of block 219 (1,198 `service` rows, 319 `native` rows, 5 block
log rows, 3 proofs, checksum and one signature; 38,167,911 bytes).

| Compared | Result |
|---|---|
| what `psinode-rs-load-snapshot` and the C++ `psibase load-snapshot` write when they load it into new directories | the same four lines ("Verified signature", "Snapshot successfully loaded", chain id, head id), exit 0 |
| the loaded state: `service`, `native`, block log and block proofs of the Rust directory (`--dump-state`) against the C++ directory (`state-dump` under the C++ `psitest`) | 1,525 rows equal, files byte-identical (38,167,652 bytes) |
| the same for the file made with `--blocks` | 1,953 rows equal (218 blocks, 218 proofs), byte-identical (75,667,157 bytes) |
| the Rust node started on that directory (`rsf`), peer the C++ producer | synced from block 220 on and followed: 70 s of samples, at most 1 block behind; ended on the producer's last block (315); 96 block ids equal to the ids the producer logged; state at the end 1,687 rows byte-identical to the producer's; 79 signed state checksums verified, no consensus failure (run 1: block 312, 93 ids, 78) |
| 14 damaged files, each given to both programs, each into a new directory | every one refused by both, with the same lines on stderr and the same exit status; the Rust directory is empty afterwards (head 1, no rows) |
| a refused file over a database that holds the good snapshot | refused; the database is byte for byte what it was |

The damaged files and what both programs say:

| File | Both say |
|---|---|
| one bit of the state signature | "Signature verification failed: service 'verify-k1' aborted with message: signature invalid", "Snapshot is not signed by the block producers" |
| one bit of a `service` row; of a `native` row | "Snapshot checksum failed" |
| the tail cut inside the last row; inside a `service` row | "read" (the C++ tester: "tester wasm asserted: read") |
| the signatures cut off | "Snapshot is not signed" |
| the whole footer cut off | "Warning: snapshot does not include a checksum", "Snapshot is not signed" |
| a producer set that does not chain: each of the five headers removed in turn (blocks 2, 12, 14, 111, 113) | "Snapshot cannot be loaded in a new database"; "consensus state does not match"; "Already in joint consensus"; "consensus state does not match"; "Verification of current producers failed" |
| every header removed | "Snapshot cannot be loaded in a new database" |
| one bit of the signature of the header that ends the key rotation (block 113) | "Signature verification failed: service 'verify-k1' aborted with message: signature invalid" |
| (`snapshot-cluster`) one bit of the BFT irreversibility proof | the same "Signature verification failed: ..." |

In `snapshot-cluster` the chain went CFT `[a,b,c]`, BFT `[a,b,c,d]`, CFT
`[a,b,c]`: the file (snapshot of block 40; 7 headers, 4 proofs, one block
data row with the `BlockConfirm`, three signatures) is loaded by both
programs with the same lines and the same 1,052 rows.

Offline (`cpp_snapshot_files_load_into_an_empty_database`,
`corrupted_snapshot_files_...`): the capture's five snapshot files; four
load with the file's rows as the state (951 + 306 and 854 + 124 rows), the
fork database starts at the file's head, and for the file the capture's
C++ node `e` was loaded from, the node-local rows (snapshot row, three
consensus changes, block data, log start: 7 rows) are those in `e`'s dump;
the fifth (`cluster/c.snapshot`, `--blocks`, BFT history) is refused by the
C++ program and by the port with the same words ("In the C++", 11). 14
corruptions of a capture file, into a new database and over a good one.

**(replay) passed.** `the_recorded_transfer_replays_into_the_receiver`: the
frames C++ node `e` sent C++ node `g` in the capture
(`cluster/relay-g-e.p2pcap`: 7 headers, 22 parts, 1 verify message), fed
to a Rust node with an empty database: it applies the snapshot of block
55; head, irreversible block and log start are `g`'s; 854 `service` and
124 `native` rows equal to `g`'s dump and to the snapshot the C++ made of
`g`'s directory; the 7 node-local rows, the 7 block log rows and the 2
proofs equal `g`'s; it sends back what `g` sent, by type; reopened, the
fork database is at the snapshot.
`the_sender_sends_the_frames_the_cpp_sender_sent`: a Rust node loaded from
the file `e` was loaded from, given what `g` sent, sends 30 snapshot frames
(35,066,785 bytes) that are **byte for byte** the frames `e` sent.
`a_node_that_received_a_snapshot_serves_it`: Rust to Rust, 987 rows and
the node-local rows equal. `a_changed_transfer_is_refused`: 15 changes
(a bit of a row, a row removed, a part withheld, sent twice, of another
database, of another snapshot; a bit of a signature, no signatures, a
signer that is not a producer, another checksum; headers withheld; a bit
of a commit in the BFT proof): each disconnects the peer with the C++
text, the head stays at block 1, nothing of the snapshot is in the head
state, also after a restart.

**(receive) passed.** `rsp`, a Rust node with an empty database whose
peers are C++ node `e` (loaded from the file by the C++ tool, following
the producer) and an empty C++ node: 0.3 s after it started it had loaded
the snapshot of block 219 from `e` (5 headers, 25 parts, 1,517 rows;
"Verifying snapshot with producers: CFT:[a]"), then followed through `e`
(lag at most 1 block), ended on the producer's last block with 96 ids and
1,687 rows equal, 78 signed checksums verified. In `snapshot-cluster`: the
snapshot of block 48, 7 headers (through BFT), 23 parts, 1,039 rows,
producers `CFT:[a,b,c]`.
A Rust node and a C++ node each behind a relay that changes one bit of one
row of the fourth part: both log "State checksum does not match" on the
peer and disconnect it; behind a relay that changes one bit of the
signature: both log "service 'verify-k1' aborted with message: signature
invalid". The Rust nodes reconnected by themselves (2 s), loaded a clean
snapshot (blocks 234 / 235: `e` had newer signed checkpoints by then),
followed, and ended with the producer's state and ids.

**(create) passed, with one thing learned about the C++.** At the end
(checkpoints switched off, six more blocks, everything stopped on one
block) `psibase create-snapshot`, the C++ tool, of every directory:

| Directory | File |
|---|---|
| C++ producer `a`; C++ `e` (loaded from the file) | 38,174,855 bytes, identical |
| Rust `rsg` (followed from genesis), `rsf` and `rss` (started from the snapshot file) | **byte-identical to the producer's** |
| C++ `g` (got its state over p2p from C++ `e`), C++ `h` and `h2` (got it from Rust nodes), the two C++ nodes behind the corrupting relays | 38,174,823 bytes, identical to each other: the producer's file less two block proof rows with an empty value ("In the C++", 12) |
| Rust `rsp` and the two Rust nodes behind the corrupting relays (got their state over p2p) | **byte-identical to C++ `g`'s**; equal to the producer's but for those two rows |

So "byte-identical to the producer's" holds for a Rust node that followed
from genesis and for one that started from a snapshot *file*; a node that
started from a snapshot *over p2p* gives the file a C++ node in that
position gives, which is not the producer's, in C++ as in Rust.
With three producers (`snapshot-cluster`) the signatures a node holds for
a checkpoint also depend on where it sits, between C++ nodes too: the
producer and nodes with two producers as peers hold all three (in the
order they arrived: C++ `e`'s file and producer `b`'s differ only in that
order), nodes with one way to the producers hold one (C++ `g`, `h`, `h2`).
There: `rsg` and `rsf` (peers `b`, `c`) byte-identical to C++ `e`'s
(36,053,018 bytes); `rsp` byte-identical to C++ `g`, `h`, `h2`
(36,052,628); `rss` (from the file, one producer peer) has every row of
the producer's file and one of its three signatures (36,052,660; no C++
node sat in that position). Why a C++ node passes on only one producer's
signature to a peer behind it was not analysed (seen in `e`'s log: the
other two are sent to the peers that are producers, not to `g`).

**(serve) passed, by dialling.** The protocol does not care who dialled:
the node that finds the peer's committed hello below its block log start
sends. Two C++ nodes with empty databases, each with a Rust node as its
only peer (the Rust node dials it):

| C++ node | Served by | Result |
|---|---|---|
| `h` | `rss`: loaded from the snapshot file (so its block log starts there), following the producer | `h` logs "Receiving snapshot from peer", "Verifying snapshot with producers: CFT:[a]"; `rss` sent 5 headers, 25 parts, 1,517 rows; `h` then got every block through `rss`, ended on the producer's last block, state 1,687 rows byte-identical to the producer's, nothing above info in its log, and `create-snapshot` of its directory is the file of the C++ node served by a C++ node |
| `h2` | `rsp`: itself just loaded over p2p; `h2` was connected before that (the `h` of `test_snapshot.py`) | the same |

In `snapshot-cluster` (7 headers with the BFT proof, 23 parts) the
same two, with the same results (1,109 rows). Not done: a C++ node that
connects *to* the Rust node (no listener, plan T20), and a Rust producer
(T23); neither is needed for serving. What the listener task must provide
is only the accepted connection: `Node::connect(peer)` is all the sender
needs.

**State signatures as a follower.** Unchanged code (`on_state_checksum`,
`on_state_signature` are from T14); what T26 adds is the evidence above
that the rows they keep are the C++'s (create), for nodes that started
from a snapshot too, and that every signed checkpoint after a snapshot is
verified (75 to 79 per node in the `snapshot` run, no mismatch).

**`cargo test`, `cargo clippy`** (offline, from `rust/psinode-vm`):
`psinode` 9 unit tests (3 new, of the file loader), `tests/snapshot.rs` 8
(7 print SKIPPED without the capture; with it 12 s), the older 7 + 4;
`psinode-native` 36 (3 new, of `KeyRanges`). `cargo clippy --no-deps
--all-targets -- -D warnings` clean for `psinode`, `psinode-native`,
`psinode-difftest`.

**The existing phases still pass** (rerun after all of the above, with the
final binary): `through` 6 checks (a C++ node synced 70 blocks through the
Rust node, 1,183 rows identical), `bad` 34, `cluster` 17, `single` 37; 0
failed in each.

### Existing files changed for T26

Counted with `git diff --numstat 4319b6a73` at the end (added / removed):

| File | + / - | What |
|---|---|---|
| `src/blocknet.rs` | 32 / 32 | four `ConnectionState` variants; the arms for them in `async_send_next`, `blocknet_on_fork_switch`, `update_last_received` (each marked `T26`); the hello branch that used to say "cannot send" calls `start_send_fast_forward`; the three stub handlers removed (they are in `snapshot.rs`); `peer_index`, `async_send_next`, `reset_producers` are `pub(crate)`; `consensus_disconnect` forgets the peer's snapshot state |
| `src/bft.rs` | 18 / 2 | `verify_msig` is also a free function over a `ForkDb` (the method calls it): `light_verify` runs while the node is borrowed |
| `src/node.rs` | 4 / 0 | the field `Node::snapshot` |
| `src/status.rs` | 9 / 1 | `logStart` and `snapshot` in the status JSON |
| `src/lib.rs` | 5 / 1 | the two modules |
| `Cargo.toml` | 3 / 0 | `flate2` |
| `live/sync_live.py` | 887 / 3 | the phases `snapshot` and `snapshot-cluster` and their options; nothing of the other phases changed |
| `../psinode-native/src/fork_db.rs` | 10 / 0 | the `mod` declaration and re-exports |
| `../psinode-difftest/src/bin/ws_relay.rs` | 44 / 3 | `--corrupt part@N`, `snapsig@0` |
| `../psinode-vm/Cargo.lock` | 1 / 0 | `flate2` under `psinode` |
| `NOTES.md`, `PROGRESS.md`, `../psinode-native/NOTES.md` | | notes |

New files: `src/snapshot.rs`, `src/load_snapshot.rs`,
`src/bin/psinode-rs-load-snapshot.rs`, `tests/snapshot.rs`,
`../psinode-native/src/fork_db_snapshot.rs`. `main.rs`, `options.rs`,
`run.rs` and `logger.rs` are untouched. No defect was found in an
existing crate; nothing in one was "fixed".

### Judgment calls

1. **The file loader is a tool binary, not a mode of `psinode-rs`**:
   `psinode-rs-load-snapshot`, in this crate's `src/bin/`. The C++ offers
   it as a separate program too; and it keeps `main.rs` / `options.rs`,
   which another branch is restructuring, untouched. It opens the database
   itself (1 GiB cache sizes, as `run::open_database`), keeps compiled
   verify services in `<database>/native-aot-rs` (`--artifacts DIR|none`).
   It writes the C++ program's lines to stderr and exits 0, 1 (refused) or
   2 (usage). `-` reads standard input; gzip is recognised by the first
   byte, as the C++ does.
2. **`flate2` is a new dependency of `psinode`** (a snapshot file may be
   gzip). It was in the node workspace's lock file already
   (`psinode-difftest`); the lock file gained one line.
3. **The snapshot states keep their objects in `Node::snapshot`**, by peer,
   instead of inside the enum, so `ConnectionState` stays `Clone` and the
   existing code that copies it out did not have to change.
4. **`fork_db_snapshot.rs` is a child module of `fork_db`** (`#[path]`), so
   the snapshot members of `ForkDb` are in a file of their own without
   opening the class's private fields to the crate.
5. **Uninitialized values of the C++ loader are zero / the right value
   here**: `LightValidator::stateHash` (the hash of the empty consensus;
   the C++ reads it uninitialized if the first block of the file does not
   announce a consensus, which a boot block always does), and the
   `StateChecksum` a file's rows are hashed into (zero for a database the
   file never leaves; the C++ compares whatever was on the stack). "In the
   C++", 16.
6. **Two log lines and two status members are Rust only**: "Loaded
   snapshot from peer N: ...", "Sent snapshot to peer N" (info, channel
   `consensus`); `logStart` and `snapshot{...}` in the status JSON.
7. **`ws-relay` gained `--corrupt part@N` and `snapsig@0`** (test tooling).
8. **A second live phase, `snapshot-cluster`**, was added beside `snapshot`
   because `test_snapshot.py`'s chain (CFT, BFT, CFT) and a chain of a few
   hundred blocks with one producer do not fit one time limit.
9. **A signature whose claim names no service** in a file's footer: the
   C++ runs the null service and fails; here it is refused with a text of
   its own ("unknown service account: "). Not compared.
10. **`keyId`** ("Good signature from unverified key ...") prints the
    SHA-256 of the claim's key; the C++ prints the fingerprint of the
    SubjectPublicKeyInfo, or the claim as JSON for a key type it does not
    know. Not compared (no file in any run had such a signature).

### Not verified

* **Serving to a C++ node that connects *to* the Rust node.** The Rust
  node has no listener; in every test it dialled the C++ node it served.
  The protocol is symmetric after the WebSocket upgrade, and the sender
  never depends on who dialled, so nothing is expected to change; but it
  was not run.
* **A Rust producer signing state checksums** (`on_state_checksum` signs
  as `me` in the C++): needs a prover and block production (plan T21,
  T23). The Rust node records what others sign.
* **A snapshot taken while the chain is in joint consensus** (the sender
  then sends every header after the change started;
  `prevAuthServices` of the loaded node): from reading; no run produced
  one. The file loader's `writePrevAuthServices` is ported as
  `set_prev_auth_services` (the whole tree is replaced, where the C++
  writes rows over what is there).
* **A node that is behind a truncated log but not empty** (`../psinode-native/NOTES.md`,
  "In the C++", 10): from reading.
* **Snapshots larger than memory.** The file loader reads the file whole;
  a part is a message in memory, as in the C++. The largest in any run was
  38 MB.
* **`adjust_peer_for_snapshot` for peers in the send or receive states**
  (a node that loads a snapshot while it is sending an older one, or
  receiving one from a second peer): from reading. The *Start* and *Ready*
  cases ran live.
* **BFT with a weak threshold above 1 at the snapshot block**: every
  snapshot in a run was signed under CFT (the chains that went through BFT
  were back in CFT at the snapshot); BFT irreversibility proofs on the way
  were verified, live and offline.
* x86-64, Linux, TCP, TLS: as for the rest of the node.

## What a node that does not produce sends

Observed equal, by message type and count, to what C++ node `b` (not a
producer) sent in the recording of the same traffic
(`follower_of_a_single_producer`):

| Message | When |
|---|---|
| `InitMessage` | on connect (the link, `psinode-net`) |
| the two `x-peers` service messages | on connect (the link) |
| `HelloRequest` | the stream described above; one message when the head is committed |
| `RequestRoutesMessage` | to every peer whenever the producer pair changes (`on_producer_change`) |
| `RouteUpdateMessage` | to a new peer for every selected route; to every peer when a route is selected, changes or is lost (a retraction has an infinite metric). Never for itself |
| `RouteSeqnoRequest` | to every peer when the last feasible route to a producer is lost; forwarded toward the producer otherwise |
| `StateChecksumMessage` | every one received whose signature is new: to **every** peer, the sender included, after the block |
| `RoutingEnvelope` | forwarded along the selected route if its content is a confirm, a vote request or response, a prepare, a commit (signature verified first; prepare and commit after the block), or a state checksum. Anything else in an envelope is not forwarded ("Wrong message type") |
| `BlockMessage` | to a ready peer that is behind |
| `BlockHeaderMessage`, `SnapshotPartMessage`, `SnapshotVerifyMessage` (T26) | to a peer whose committed hello is below this node's block log start (only a node that itself started from a snapshot has one), and to every ready peer when this node loads a snapshot: the consensus-change headers up to the last signed snapshot, its rows, its signatures |
| `PrepareMessage`, `CommitMessage` | those held for a block, to a peer when it gets or sends that block (`post_send_block`) |
| `ViewChangeMessage` | each one received that is new or better: to every peer; all stored ones to a peer on connect (under BFT) and on `RequestViewMessage` |
| `RequestViewMessage` | to every peer when BFT starts or the producer sets change |

It never sends a confirm, a vote, a prepare, a commit or a view change of
its own, a state checksum of its own, or a route to itself.

## Threads

**One thread decides and executes; two move bytes.** `psinode-rs` runs a
tokio runtime with two worker threads (`run::LINK_THREADS`). The event loop
runs on the main thread inside `block_on`, and the node (every block's
execution, signature check and state checksum, every decision about a peer)
runs inside that loop between two awaits. Everything spawned runs on the
workers: the connections of `psinode-net` (reads, writes, reconnects), the
completions of writes, the status listener. The two sides meet in queues:
the link's event queue (8 messages for all peers together; full, it stops
the reads), each peer's outbox (4,096 messages), `Node::actions`.

Consequences:

* while a block executes the node handles no message, the status endpoint
  does not answer, and a signal waits; reads and writes in progress go on.
  A block of the captured chains takes 2 to 40 ms; the genesis block and
  package installs take seconds (they compile services);
* a state checksum is computed on the main thread when the commit index
  passes its block (the C++ does the same in `onCommit`);
* there is no watchdog and no time limit on a block (as in
  `psinode-native`).

Why the link is not on the main thread too (it was, at first): a
current-thread runtime looks at its sockets only when it has no task ready,
or every 61 task polls. A node that is syncing always has a task ready, so
a peer it was serving got one socket buffer of a block per pass (8 KB on a
macOS unix socket). Traced: 81 s to write a 2.3 MB block, 45 s for 4.1 MB;
in one live run a C++ node behind the Rust node got 6 blocks in 5 minutes.
The blocks were right (`blocks_served_from_the_block_log_are_the_blocks_received`);
the bytes just did not move.

Where the single-thread assumption is made: `Rc` / `RefCell` in `ForkDb`,
`Node` and everything of `psinode-native`; `Node` is not `Send`, so the
compiler keeps it on the thread of `block_on`. Nothing the workers run
touches the chain. Moving block execution to a thread of its own needs the
storage layer's handles to be `Send` (another branch).

## Deviations from the plan, and judgment calls

1. **The consensus and routing modules are in a new crate `rust/psinode`,
   not in `psinode-net`, and are not generic over a `Chain` trait.**
   `psinode-net` is a member of `rust/`, whose lock file cannot hold the
   node's wasmtime, so it cannot depend on `psinode-native`; a trait wide
   enough for `ForkDb` (states, producer sets with auth revisions,
   re-entrant commit from inside a fork switch) would have been a second
   interface to keep in step for no user yet. The modules are `impl Node`
   blocks named after the C++ headers, in the plan's `rust/psinode` crate
   (5.1). When producers arrive (T24, T25) and the C++ mock-timer tests are
   ported, the trait can be cut along `Node`'s use of `self.chain`.
2. **The node is a synchronous state machine with an action queue**
   (`Node::actions`), driven by `run.rs` or by a test. This is what makes
   the capture replays and the multi-node routing tests possible without
   sockets.
3. **`ForkDb`'s callbacks**: `on_accept_block` is a closure that gets the
   `ForkDb` back (`OnAcceptBlock`), because it commits from inside the fork
   switch; the commit callback of `load_producers` is inside `ForkDb`
   (`on_commit`), because for a node that does not sign it touches only the
   chain; `gc` returns the ids it removed instead of calling back.
4. **Blocks are named by id** between the modules (a `BlockHeaderState` is
   cloned out of the fork database where the C++ holds a pointer).
5. **`--peer`**, and no configuration file: see "The binary".
6. **Three status interfaces** instead of one: see "The binary".
7. **A bounded outbox** (4,096 messages per peer; the C++ queue has no
   bound): a peer that falls that far behind is disconnected.
8. **Snapshots**: plan T16 says headers and parts are logged and ignored;
   they were until T26 ("Snapshots" below).
9. **The live gate is smaller than the plan's**: a chain of a few hundred
   blocks and two minutes of following (the brief's figures), not 2,000
   blocks and 30 minutes; SIGTERM, not ten SIGKILLs (the store has no
   recovery yet, see results); the load is the capture's workload and a
   transfer a second, not `psibase-load`.
10. **Errors in a completion handler.** The C++ `send_handler` runs
    `async_send_next` with no `try`; an exception there would leave the
    chain thread. Here the peer is disconnected.
11. **`get_connection` for a peer that is gone** is undefined behaviour in
    the C++ (plan R10); here the handler does nothing.
12. **`log` is a new dependency of `psinode-native`** (the fork database
    logs); `tokio`'s `signal` feature is on in `psinode`. Both are in the
    node workspace's lock file already; no package was added to it besides
    the new crate.
13. **`ws-relay` gained a mutate mode** (`--corrupt`), in
    `psinode-difftest`: test tooling.
14. **`psinode-net/src/connection.rs` gained three `log::trace!` lines**
    (target `p2p-link`: each write's start and end with its size, each
    native message read). No behaviour changed; they are what located the
    starved writes ("Threads"). `--log-level trace` shows them; other
    crates' trace output is not shown (the compiler logs every function).
15. **`ForkDb::get_block_id` caches** ids below the commit index ("In the
    C++", 10).

## In the C++ (reproduced as it is, not fixed)

Most serious first.

1. **An irreversibility proof does not have to hold distinct producers.**
   `verifyMsig` (`bft.hpp:153-174`) means to require ascending producer
   order ("mostly to guarantee that the producers are unique") but compares
   each producer with `prevAccount`, which is never advanced. A
   `BlockConfirm` (or the `prepares` of a view change) that holds one valid
   signature of one producer `threshold` times passes; and
   `validate_aux_consensus_data` (`:1468-1514`) then calls
   `chain().commit(data.blockNum)` without counting. `auxConsensusData` is
   not covered by the block signature. So whoever relays a BFT block (not
   only its producer) can make a receiving node treat the block named by
   `commitNum` as irreversible on the signature of a single producer: a
   safety failure of BFT for every node that takes its commits from blocks.
   Reproduced here as it is (`bft.rs` `verify_msig`), so that the two nodes
   accept the same blocks. Offline: the test
   `a_proof_of_one_producer_repeated_advances_irreversibility_as_in_the_cpp`
   shows the ported rule accepting such proofs on the captured chain. Live
   against a C++ node: see "Results", 5b. The fix is one line
   (`prevAccount = prod;`) and is a consensus rule change only in the sense
   that blocks no honest producer makes become invalid.
2. **A block with a valid header and signature and a changed transaction
   poisons the receiver until it restarts.** `insert` stores the block under
   its id (which covers the header only, with `trxMerkleRoot`); execution
   then fails ("blockId does not match"), the state is marked invalid, and
   the real block, which has the same id, is "already known" from then on;
   every later block is a child of an invalid block. The node stays at the
   block before for as long as it runs; a restart forgets the bad copy.
   Verified live on both nodes ("Results", 5). The C++ has a TODO about the
   signature variant of this (`ForkDb.hpp:1154`).
3. **Envelopes that carry a `WasmProducerMessage` or a `ViewChangeMessage`
   are not forwarded** (`shortest_path_routing.hpp:597-642`: no
   `validate_message` overload, so "Wrong message type", a warning). View
   changes are flooded and do not need it; `WasmProducerMessage` is how
   `r-transact` forwards pending transactions between producers
   (`blocknet.hpp:256-280`), and it only ever travels in an envelope, so it
   reaches producers that are direct neighbours and no others. The capture
   of the four-producer line has 32 such warnings on the two middle nodes.
   The plan's 4.8 lists types 35 to 40 and 42 as forwarded; 40 is not.
4. **`ForkDb::insert` leaves a block in `blocks` when making its header
   state throws** (`:840-858`: only the signature check is in the `try`):
   the block is then "already known" with no state. Reproduced.
5. **`bft::set_producers` resets the second view vector when the pending
   producer set equals the old one** (`bft.hpp:481-482`), known to the plan
   (R10). Reproduced. Also: `ProducerSet::operator==` is defaulted and so
   compares the `authState` pointer, which makes two sets with the same
   producers "different" when their auth state objects differ.
6. **After a restart the irreversible block is the oldest block of the
   stored run of revisions**, not the block that was irreversible. The
   constructor walks back from the head while a revision is stored;
   `removeRevisions` keeps every revision that has a snapshot row; with
   state checkpoints on, that is nearly every block since checkpoints began.
   Seen live on both nodes: a C++ node restarted at head 153 logged "Read
   last committed block" for block 13, the Rust node restarted at that head
   reports `irreversible=13`. Both then recompute the state checksum of
   every block in between when the next block commits (the C++ node: 141
   "Calculating state checksum" lines in the second after it started), and
   send their hello stream from the head down to that block. Nothing
   incorrect follows from it, but the node forgets what it had made final,
   and the store keeps a revision per checkpoint forever (nothing in native
   code removes a snapshot row).
7. **The default-constructed `ProducerSet` has no initializer for
   `algorithm`.** It is only safe because every one is made by
   `std::make_shared<ProducerSet>()` or as a member that is
   value-initialized, which zeroes it to `cft`; the consensus code reads it
   for the producer set of a chain that has not booted. Here the default is
   `Cft`.
8. **`shortest_path_routing::sendto(producer, id, msg)`** logs
   `msg.destination` of a message that has none (`:260`); it is never
   instantiated. `isSelected` compares unlike types (plan R10).
9. **A peer that the node has disconnected can still get an exception
   charged to another peer**: `peer_manager::async_send` throws "unknown
   peer" inside whatever handler was running. Not reproduced: a frame for a
   peer that is gone is dropped.

10. **`ForkDb::get_block_id(num)` for a block below the commit index reads
    and unpacks the whole block `num + 1`** to take its `previous`
    (`ForkDb.hpp:925-949`), and `blocknet::on_fork_switch` asks for the
    common ancestor of every ready peer's `last_received` on every new
    head. For a peer that synced from genesis and never sent a block, that
    is block 2, the genesis block (11 MB here): once per peer per block. In
    the Rust debug build it cost 0.3 s a block. **Not reproduced**: the Rust
    `ForkDb` remembers the ids it read below the commit index (they cannot
    change). The answers are the same.

Found by the snapshot work (T26). Those in `ForkDb` itself (the key ranges
of the loader, the order check of `apply_snapshot`, a use after erase, a
snapshot loaded on top of old state) are in `../psinode-native/NOTES.md`,
"In the C++", 7 to 10.

11. **A snapshot file with the whole block log (`create-snapshot --blocks`)
    of a chain that ever left BFT cannot be loaded into a new database.**
    `create-snapshot.cpp` writes block data rows (the `BlockConfirm` that
    proves a change out of BFT) only for the headers it selects itself,
    which it does only without `--blocks` (`:368-383`); `load-snapshot`
    then reaches the header that ends the change and stops with "BFT
    requires auxConsensusData to prove irreversibility". Shown with the C++
    tool on the capture's `cluster/c.snapshot`; the port refuses the file
    with the same words (`tests/snapshot.rs`). The file without `--blocks`
    of the same chain loads.
12. **A node that got its state over p2p makes a different snapshot file
    than the node it got it from.** `LightHeaderState::push` stores a block
    proof only for a header with a signature (`ForkDb.hpp:606-610`); a node
    that executed the block, and `load-snapshot`, store the proof row also
    when it is empty (a block made while the producer had no key). So
    `create-snapshot` of a p2p-loaded node lacks those rows: 32 bytes for
    two of them in the capture (`c.light.snapshot` 35,060,255 bytes,
    `g.light.snapshot` 35,060,223) and in every live run. Everything else
    is equal, and both files load. Reproduced: a Rust node loaded over p2p
    gives the file a C++ node loaded over p2p gives.
13. **Of the light headers only the one that ends a consensus change is
    authenticated, and under CFT only by its block signature.** The others
    (the header that announces the change, the one it commits at) are
    stored in the block log as they arrive; what they announce is covered
    by the `consensusState` of the ending header, but their other fields
    and their signatures are not checked by anything. In the capture a
    changed signature of block 43 (of the headers 2..43 a C++ node sent) is
    not noticed and ends up in the receiver's block log; one of block 20 is
    refused (`which_header_signatures_the_light_validator_checks`). Nor is
    the chain of `previous` ids checked. While the producer set is empty
    (the first change of a chain) nothing is verified at all, by design.
14. **One `BlockHeaderMessage` above the commit index puts a connection
    into *ReceiveFastForward* from any state** (`start_receive_fast_forward`,
    `blocknet.hpp:1193-1212`), also from *Ready*; from then on this node
    sends that peer nothing (`async_send_next` has no case for the state)
    until a `SnapshotVerifyMessage` arrives. A peer can stop being served
    blocks this way, and the validator it makes this node build stays for
    the life of the connection. From reading; reproduced as it is.
15. **"Snapshot ignored"** (`blocknet.hpp:1360-1363`): `apply_snapshot`
    returned null after the loader was moved into it; the connection stays
    in *ReceiveSnapshot* with a moved-from loader, and the next part
    dereferences it. Here the loader is gone and a further part
    disconnects the peer. From reading.
16. **`load-snapshot.cpp` and `LightValidator.hpp` read values they never
    set**: `LightValidator::stateHash` for a new database (until a header
    announces a consensus), and the `StateChecksum` the rows are hashed
    into (`serviceRoot` is assigned when the rows leave `service`,
    `nativeRoot` when they leave `native`: a file that ends inside `native`
    compares an unset root with the footer). In the tester's wasm memory
    these are whatever was there. Here: the hash of the empty consensus,
    and zero.
17. **`load-snapshot` and the node disagree about a weak threshold under
    BFT**: `producers.size() / 3 + 1` in the tool (`load-snapshot.cpp:98`),
    `(n + 2) / 3` in `create-snapshot.cpp:293`, in `ProducerSet` and so in
    `apply_snapshot` and `get_last_snapshot_id`. With 3 or 6 BFT producers
    the node serves, and `create-snapshot` writes, a snapshot with one
    signature fewer than `load-snapshot` accepts. From reading.
18. **`load-snapshot` exits with status 1 after printing "Verified
    signature"** when the footer holds enough good producer signatures and
    one that does not verify (`verifySignatures` returns `result`): the
    last line says the opposite of the exit status. Reproduced (the port
    exits 1 after the same lines).

## Not verified

* **x86-64, Linux.**
* **TLS and TCP peers of the binary.** The link's TCP path is tested in
  `psinode-net`; the binary was only run over unix sockets, and has no TLS
  connector.
* **A fork on a live network.** No live run produced two blocks at one
  height; fork switching is covered by the unit tests (synthetic blocks)
  and by the code path every block takes.
* **Joint consensus with two different BFT sets**, a consensus failure of
  any kind, and a state checksum mismatch: none occurred, none was
  provoked.
* **A node that serves blocks to a C++ node.** The send path is ported and
  exercised by the replays (the node sends blocks back over the mock link)
  but no C++ node synced from the Rust node: it only connects out. See
  "Results", 6.
* **Snapshot transfer**: see "Snapshots", "Not verified".
* **Reconnect timing against the C++**, more than two peers, long runs
  (the longest live run is about ten minutes).
* **Exactly which frames the C++ sends in response to each frame**: the
  comparison with C++ node `b` is by type and count over the whole
  recording, not per interval.
* That the reference build is the commit the plan names (as in
  `../psinode-difftest/NOTES.md`).
