# psinode-difftest: notes

Tasks T00, T01, T02 and T05 of `doc/rust-node-port-plan.md`. This file says
what exists, how to rerun it, what the fixtures hold, where the work departs
from the plan, what in the plan turned out wrong or was confirmed, what in the
C++ looks odd, and what was not verified. "Verified" below always means
"checked against bytes, ids or signatures produced by the C++ binaries"; where
something is only self-consistent Rust, it says so.

Reference binaries: `<home>/psibase-cpp-reference` (`psinode`,
`psitest`, `rust/release/psibase`, `share/psibase/packages`). They were run in
place and never written to. The plan says this tree was built from
`6e2099fdc`; that could not be confirmed from the tree itself (the source
worktree it names has since moved to another commit). Everything captured
from it decodes with types written from the `6e2099fdc` sources, which is
evidence, not proof.

## What exists

| Where | What |
|---|---|
| `rust/psibase/src/block_id.rs` | `block_id`, `get_block_num`, `transaction_id`, `BlockInfo::new` / `make_block_id`, `TransactionInfo`, `trx_merkle_root`, `BlockSignatureInfo` (T02) |
| `rust/psibase/src/merkle.rs` | `Merkle` (T02) |
| `rust/psibase/src/kv_merkle.rs` | `KvMerkle`, `kv_leaf_hash`, `kv_merkle_root` (T02) |
| `rust/psibase/src/snapshot.rs` | `SnapshotHeader`, `SnapshotFooter`, `StateSignatureInfo`, footer keys (T01/T02) |
| `rust/psibase/src/service_entry.rs` | `ProcessTransactionArgs`, `VerifyArgs`, `make_verify` (T01) |
| `rust/psibase/src/{block,native_tables,db,account_number,method_number}.rs` | corrections and additions, listed below (T01) |
| `rust/node/psinode-net/` | every peer message, framing, dispatch, signed-message handling, log strings (T05) |
| `rust/node/psinode-difftest/src/` | `snapshot_file` (reader / writer), `capture` (recording format), `sig` (verifies C++ signatures), `ws`, `corpus` |
| `rust/node/psinode-difftest/src/bin/` | `p2p-tap`, `ws-relay`, `snapshot-file`, `p2p-dump` |
| `rust/node/psinode-difftest/state-dump/` | a wasm program for the C++ `psitest` that dumps a stopped node's native databases |
| `rust/node/psinode-difftest/capture/capture_chain.py` | the capture: boots chains with the C++ binaries, runs the workloads, records |
| `rust/node/psinode-difftest/tests/{chain,p2p}.rs` | the differential tests |
| `rust/node/psinode-difftest/fixtures/` | the stored (reduced) fixtures |
| `rust/node/psinode-net/tests/golden.rs` | one captured frame of each message type, read from `doc/consensus/vectors/peer-messages.json` (shared with the C++ test `libraries/net/test/test_vectors.cpp`) |
| `rust/node/psinode-difftest/tests/peer_vectors.rs` | writes that file (`PSIBASE_WRITE_PEER_VECTORS=1`) and fails when it is not current |

## How to run

All commands from `rust/node`. Every command that runs a node or a test is under a
time limit.

```sh
# 0. Once per checkout: the PSIO crate is a path dependency on external/psio,
#    which CMake normally fetches. Without a CMake build, clone it at the
#    pinned commit (cmake/PsibaseDependencies.cmake):
git clone <a psio checkout or https://github.com/gofractally/psio.git> ../external/psio
git -C ../external/psio checkout 88cc02520365daecbafb044008f62f4c42244197

# 1. The tests, against the stored fixtures:
perl -e 'alarm 900; exec @ARGV' cargo test -p psinode-net -p psinode-difftest

# 2. A full capture (about 12 minutes; ~750 MB in the output directory):
cargo build -p psinode-difftest
cargo build --manifest-path psinode-difftest/state-dump/Cargo.toml \
      --target wasm32-wasip1 --release
perl -e 'alarm 880; exec @ARGV' python3 psinode-difftest/capture/capture_chain.py \
      --build <home>/psibase-cpp-reference --out /tmp/psinode-rs-fixtures-full \
      --scenario cluster --time-limit 820
perl -e 'alarm 880; exec @ARGV' python3 psinode-difftest/capture/capture_chain.py \
      --build <home>/psibase-cpp-reference --out /tmp/psinode-rs-fixtures-full \
      --scenario single --time-limit 820 --follow-seconds 170

# 3. The tests, against the full capture as well:
PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full \
  perl -e 'alarm 900; exec @ARGV' cargo test -p psinode-difftest -- --nocapture

# 4. Regenerate the stored fixtures from a full capture:
rm -rf psinode-difftest/fixtures/single psinode-difftest/fixtures/cluster
python3 psinode-difftest/capture/capture_chain.py --build <home>/psibase-cpp-reference \
      --out /tmp/psinode-rs-fixtures-full --reduce psinode-difftest/fixtures --reduce-only

# 5. The psibase crate's own tests (its schema tests read the packages of a build):
PSIBASE_DATADIR=<home>/psibase-cpp-reference/share/psibase \
  perl -e 'alarm 1500; exec @ARGV' cargo test -p psibase
```

The capture needs Python 3 with `requests` (the existing harness
`programs/psinode/tests/psinode.py` imports it) and the PSIO Python package
from `external/psio/python/src`; the script adds both source directories to
`sys.path` itself. It does not need the `websockets` or `cryptography`
modules, which this machine does not have.

Tools:

```
p2p-tap --socket <node>/socket --out FILE [--seconds N] [--until-block N]
ws-relay --listen PATH --target <node>/socket --out FILE [--seconds N] [--corrupt KIND@N ...]
p2p-dump dump|summary|samples|reduce ...
snapshot-file check|info|reduce ...
psitest state-dump.wasm <database dir> <out> [db numbers]
```

## What the capture does

`capture_chain.py` uses the C++ test harness as a library (plan 6.2). Every
node gets a new database directory under a new `/tmp/psinode-rs-fixtures-*`
work directory and listens **only on a unix socket inside it**: no TCP port is
opened at all, which is stricter than "loopback on a free high port" and
cannot collide with other sessions' nodes. Compiled services are cached in
`/tmp/psinode-rs-fixtures-cache/native-aot` (the harness would otherwise use
`~/.cache/psibase/native-aot`). Every child process (nodes, relays, taps) is
killed by PID in a `finally`; signals (`SIGALRM` from the outer time limit,
`SIGTERM`, `SIGINT`) take the same path; at the end the script lists any
process whose command line names the work directory and fails if there is
one. The work directory is deleted on success.

**Scenario `single`** (plan workloads W1 and W3, in small):

1. Node `a` boots `Minimal Explorer AuthSig TokenUsers`.
2. `p2p-tap` connects to `a` as a peer with no chain and records everything
   it is sent for the rest of the run: `tap-a.p2pcap`.
3. `root` is switched to `auth-any`; `a` gets a signing key (CFT with one
   producer, a `newConsensus` header); `setSnapTime 1` (a signed state
   checkpoint about every second, so `StateChecksumMessage`s flow).
4. A second C++ node (not a producer) connects to `a` **through `ws-relay`**
   and syncs: `relay-b-a.p2pcap` holds both directions.
5. Workload: three accounts; an account with a secp256k1 key and a
   transaction signed with it (claims and proofs in a block); `psibase install
   Symbol` (on-chain `setCode`, sites data; pulls in `Tokens`, `DiffAdjust`);
   faucet tokens debited; a token created and minted; transfers.
6. `a`'s producer key is rotated (a second `newConsensus`, joint consensus).
7. More accounts, another signed transaction, then a transfer about every
   second for `--follow-seconds`.
8. `setSnapTime` off, a few blocks, `a` stops, then the other node; then
   `psibase create-snapshot --blocks` of both nodes (`a.snapshot`,
   `b.snapshot`: identical if the two nodes agree), `create-snapshot` without
   blocks (`a.light.snapshot`), and `state-dump` of both databases.

**Scenario `cluster`** (plan workload W4, in small): four producers `a b c d`
in a line, **every link through its own relay**, so traffic between producers
that are not neighbours travels in `RoutingEnvelope`s:

1. boot on `a`; the others sync; each node makes a key;
2. CFT with `a b c`; then BFT with `a b c d` (prepares, commits, view changes;
   blocks carry `BlockConfirm` irreversibility proofs);
3. `d` is stopped (view change timeouts), restarted, reconnects, catches up;
4. back to CFT with `a b c`; a direct `c`-`a` link is added (so the next step
   cannot partition the line); the CFT leader is stopped: an election
   (`RequestVoteRequest` / `RequestVoteResponse`);
5. a snapshot transfer over p2p: one survivor is stopped, `create-snapshot`
   (no blocks) of its database is loaded into a new node `e` with
   `load-snapshot`; a fresh node connects to `e` through a relay and receives
   `BlockHeaderMessage`s, `SnapshotPartMessage`s and a
   `SnapshotVerifyMessage`: `relay-g-e.p2pcap`;
6. snapshot files and state dumps of the surviving nodes.

Beside the recordings each scenario directory gets:

* `block-ids.txt`: every block id a C++ node logged ("Produced block",
  "Accepted block", "New head block", ...), with its number. This is "what the
  C++ node reported" for block ids.
* `messages-logged.txt`: every distinct "Sending message: ..." / "Received
  message: ..." text of the nodes' `p2p` log channel: the C++ `to_string` of
  every message, i.e. a C++-decoded transcript.
* `meta.json`: the outcome of every workload step, the heads, the time.
* `logs/`: the nodes' full logs (full capture only).

Recording format (`src/capture.rs`): `"PSIP2P\0\1"`, then records `kind u8,
link u8, dir u8, micros u64, size u32, payload`. Snapshot files are the C++
format (`src/snapshot_file.rs`). A state dump is the same row format without
a footer.

**Added by the execution task** (T09 to T13; `../psinode-native/NOTES.md`):
the `single` scenario now also records, in `traces.jsonl`, every transaction
the harness pushes with the node's answer (the trace, or the status and
text); pushes transactions that fail (a missing service, an auth failure,
aborts in called services, bad signatures, code over a limit); and deploys
the native-function conformance service of `../conformance`
and runs its 114 cases. `--no-conformance` leaves the last two out. The
stored fixtures below are of a capture made before this.

**Added by the sync task** (T14, T16, T17; `../psinode/NOTES.md`):
`ws-relay` has a mutate mode. `--corrupt KIND@N` changes the first block
numbered `N` or more that the target sends, once: `signature` (one bit of
the signature), `header` (the time, so the id), `producer` (a producer that
does not exist), `transaction` (the last action of the last transaction of
a block with two or more; the header is untouched), `startblock` (the same
for any block). `--corrupt aux@N` is a standing rewrite: every
irreversibility proof from block `N` on holds its first commit repeated and
bare prepares and commits are not passed on. The recording holds what the
target sent and a note of each change.

## What the fixtures contain

`fixtures/` is a **reduction** of one full capture. Since 2026-12-09 the
capture is of the **Rust node** (`capture_chain.py --psinode-rs`, on the
branch whose block header has `trxHash` and `previousDelta`,
`doc/consensus/header-v2.md`): the fixtures pin what the Rust node writes
and sends, they are not a comparison with another node. The C++ node cannot
make them until it has the header. Before that the capture was of the C++
psinode 0.29.0 (2026-12-02), and the tables and numbers below describe
that one where they name sizes and counts. `--reduce` drops every `service` row, with it every
row of `writeOnly` (the bytes of a chunk such a row names: a file with the bytes and not the
row is refused by every loader), and every row or
message larger than 64 KiB. A dropped peer message leaves a record of its
size, SHA-256 and type byte, so sequence checks still see it. Reduced files
are named `*.reduced.*`; the tests skip only the state-root check on them
(it needs every row). Sizes: 2.2 MB in 25 files.

A capture made from the Rust programs today differs from the table below in one node, `g`,
which gets its state from a peer. A transfer between peers carries no row of `writeOnly`
yet, so `g` has the small rows of the file store's replicated chunks and not their bytes,
and `psinode-rs-create-snapshot` makes no file of it (gofractally/psibase#3522). Such a
capture holds no `cluster/g.light.snapshot`. It holds what the program said,
`cluster/g.create-snapshot.refused.txt`, and its dump of `g` (`cluster/node-1.statedump`)
has `g`'s rows of `service`, its block log and its block proofs beside `native`,
`prevAuthServices` and `nativeSubjective`. The build's corpus step asks for the refusal file
(`psinode/ci/rust_node_ci.py`), and `psinode/tests/snapshot.rs` reads both.

| File (under `fixtures/`) | From | Holds |
|---|---|---|
| `single/tap-a.p2pcap.gz` | `p2p-tap` on producer `a` | 417 records: blocks 2..=208 in order (196 whole, the 11 boot and install blocks elided), 192 state checksums, the hello |
| `single/relay-b-a.p2pcap.gz` | relay between the syncing node and `a` | both directions of a sync from genesis and 200 blocks of following |
| `single/{a,b}.reduced.snapshot.gz` | `create-snapshot --blocks` | blocks 2..=204 less the large ones, their proofs, `native` less the code rows, the signed checksum. The two full files are byte-identical |
| `single/a.light.reduced.snapshot.gz` | `create-snapshot` | the header-only blocks of the consensus changes, `native`, the checksum |
| `single/{a,b}.reduced.statedump.gz` | `state-dump` under `psitest` | `native`, `prevAuthServices`, `nativeSubjective` rows up to 64 KiB |
| `cluster/relay-{b-a,c-b,d-c}.p2pcap.gz` | relays on the line `a-b-c-d` | CFT, BFT with view changes, joint consensus, routing envelopes, a node restart |
| `cluster/relay-c-a.p2pcap.gz` | relay on the link added before the election | the CFT election |
| `cluster/relay-g-e.p2pcap.gz` | relay between a fresh node and a node loaded from a snapshot | block headers and snapshot parts (elided: they carry code), the snapshot verify message |
| `cluster/{a,c}.reduced.snapshot.gz`, `cluster/{c,g}.light.reduced.snapshot.gz` | snapshot files | as above; `g` is the node that received its state over p2p |
| `cluster/node-{a,e,1}.reduced.statedump.gz` | `state-dump` | as above (`1` is the fresh node `g`, `e` the node loaded from a file) |
| `*/block-ids.txt` | node logs | the ids the C++ nodes logged: 207 (single), 60 (cluster) |
| `*/messages-logged.txt` | node logs | the C++ text of every peer message: 405 and 893 distinct lines |
| `*/meta.json` | the script | every workload step and its outcome (single: 285 steps, all succeeded; cluster: 38, all succeeded) |

A full capture of the same scenarios is 752 MB and is not stored: the
genesis block alone is 11 MB of service code, and `native` holds the same code
again.

The plan (6.3) says to keep fixtures out of git altogether; the task brief
asked for small commit-ready ones. The reduction is the compromise: default
`cargo test` runs on real C++ bytes with no setup, and everything that needs
megabytes (the state root over all rows, the genesis and boot blocks, the
snapshot parts) runs when `PSINODE_DIFFTEST_CORPUS` names a full capture.

## Results

Numbers are from the full capture listed above plus the stored fixtures (the
tests read both, so shared data is counted twice where noted).

Two runs: `cargo test -p psinode-net -p psinode-difftest` (stored fixtures
only) and the same with `PSINODE_DIFFTEST_CORPUS` naming the full capture
(which also reads the stored fixtures, so the second column counts those
again). All tests pass in both.

**T00, fixture capture: passed.** Both scenarios run unattended from fresh
directories (`single`: 285 steps, 0 failed; `cluster`: 38 steps, 0 failed, in
the final runs; earlier runs were used to debug the workload and are
discarded). `snapshot-file check` semantics (parse every row, write the same
bytes back): 14 of 14 files (7 full, 7 reduced). The tap's recording holds one
`BlockMessage` per block from 2 to 208, in order. The snapshot files of two
different C++ nodes on the same chain are byte-identical (`single` a = b,
`cluster` a = c). No process of any capture was left running. F4 (HTTP
corpus) is not part of this task.

**T01, protocol types: passed for everything a C++ node stores or sends;
partly overall** (see "not verified" for the tables with no C++ data).

| Check | Stored fixtures | Full capture + stored |
|---|---|---|
| Block rows decoded under `validate_strict` and re-encoded identically | 492 | 1,025 |
| Transactions decoded and re-encoded identically (the nested bytes) | 1,042 | 2,240 (3,870 actions) |
| Headers with `newConsensus` / with `authCode` | 18 / 0 | 43 / 7 |
| `native` rows, strict decode, identical re-encode, key decode and re-encode, key = `row.key()`: tables 1, 2, 3, 5, 6, 7, 8, 12 | 1,862 | 4,260 |
| `nativeSubjective` rows, the same: tables 2, 3, 8 (local services), 9, 10, 11, 13, 20 | 587 | 1,244 |
| A table number with no Rust type | 0 | 0 |
| `rust-twins.json` (C++-written schema and vectors for 60 types) | passes | passes |

Row counts per table, full capture + stored: `native` status 24, code 1,240,
codeByHash 680, wasm configs 24 + 24, config 24, notify 72,
scheduledSnapshot 2,172; `nativeSubjective` code 170, codeByHash 100, notify
6, blockData 54, consensusChange 36, snapshot 808, logTruncate 4, usage 66.
`prevAuthServices` rows (code, codeByHash) are counted with `native`.

**T02, hashing: passed.**

| Check | Stored fixtures | Full capture + stored |
|---|---|---|
| `block_id(block[n]) == block[n+1].previous` (snapshot files) | 470 | 980 |
| The same over the tap's stream, with `trxMerkleRoot` | 196 blocks | 403 blocks |
| Distinct block ids computed from captured blocks, each one an id a C++ node logged | 248 (196 + 52; the large blocks are elided) | 267 in the full capture (207 + 60: every block of both chains, every id the C++ nodes logged) |
| `trxMerkleRoot` recomputed = header (snapshot files) | 476 | 990 |
| `StatusRow.head.blockId` = `block_id(head.header)`; `consensusState` = `sha256(pssz(consensus))`; `chainId` = id of block 2 | 7 files | 14 files |
| `KvMerkle(service)`, `KvMerkle(native)` = the signed `StateChecksum` of the file | needs all rows | 7 of 7 complete files (up to 951 + 306 rows) |
| Block signatures verify over `00 ce a8 'B' ‖ id` | 463 (files) + 522 (messages) | 930 + 1,048 |
| State signatures verify over `00 ce a8 'C' ‖ sha256(pssz(StateChecksum))` | 11 (footers) + 817 (messages) + 2 (snapshot verify) | 22 + 1,634 + 4 |
| `KvMerkle` against a recursive definition written from the header comment | 3,000 random key sets and all 8,192 subsets of a 13-key space (Rust against Rust) | |
| `Merkle` against the recursive definition | 1 to 70 leaves (Rust against Rust) | |
| `HelloRequest` and `StateChecksumMessage` ids = ids Rust computes for those blocks | all | all |

**T05, network message codec: passed.**

| Check | Stored fixtures | Full capture + stored |
|---|---|---|
| Frames decoded and re-encoded identically | 2,699 | 5,467 |
| Frames that failed to decode or hit no handler | 0 | 0 |
| Native message types seen, of the 19 in psinode's dispatch table | 19 | 19 |
| Service message types seen, of 4 | 3 (64, 66, 67) | 3 |
| Routing envelopes whose content decodes and re-encodes identically | 748 | 1,496 |
| Signed messages whose `data` decodes and re-encodes identically | 953 | 1,906 |
| Signatures of signed messages verified over `[type] ‖ data` (Confirm 57, RequestVote 1 + 1, Prepare 394, Commit 328, ViewChange 104, WasmProducer 68) | 953 | 1,906 |
| `CommitMessage` / `PrepareMessage` rebuilt from `(block_id, producer, claim)` = the signed bytes | 722 | 1,444 |
| Commits in `BlockConfirm` proofs (which carry only producer and signature) verified over the rebuilt `CommitMessage` | 204 in 64 proofs | 408 in 128 |
| Prepares inside view changes verified over the rebuilt `PrepareMessage` | 92 | 184 |
| Log string = a line a C++ node logged, for every native frame | 2,662 | 5,393 |
| Mutated frames (truncations, byte and bit flips, type swaps, junk, splices), no panic | 465,937 | 465,937 |
| Golden frames in `doc/consensus/vectors/peer-messages.json` (`psinode-net/tests/golden.rs`) | 23 frames, 18 native types + 3 service types; the 19th (snapshot part) is built by hand | |

`psinode-net` and `psinode-difftest`: `cargo clippy --no-deps --all-targets`
is clean. `rust/psibase`: no clippy finding in the five new files; `cargo test
-p psibase` passes (129 unit tests, 50 integration tests, doctests) with
`PSIBASE_DATADIR` set; `cargo check` of the workspace's default members
passes on the host; `cargo check -p psibase --lib --target wasm32-wasip1`
and `cargo check -p test-contract -p subjective -p psibase_service --target
wasm32-wasip1` pass.

## What was added or corrected in `rust/psibase` (T01)

Additions:

* `BlockHeaderWasmConfig` (C++ `block.hpp:283-289`), with the C++ default
  (all zero); `Consensus::wasmConfig` now has this type instead of
  `WasmConfigRow`. **This is an API change** for code that builds a
  `Consensus` by hand; nothing in the workspace did. The encoding is the same
  (PSSZ prunes only absent trailing optionals, spec 7.2, so member defaults
  never reach the bytes): the plan's question in 3.2 is settled, by the spec
  and by every captured `StatusRow` and header re-encoding identically.
* `TransactionInfo`, `BlockSignatureInfo`, `ClaimKey`, `TermNum` made public.
* `Merkle`, `KvMerkle`, `StateSignatureInfo`, `SnapshotHeader`,
  `SnapshotFooter`, `SNAPSHOT_FOOTER_ID`, footer keys of `StateChecksum` /
  `StateSignature`.
* `ProcessTransactionArgs`, `VerifyArgs`, `make_verify`, `make_verify_for`.
* Native tables 19 to 22: `TimerRow`, `UsageRow` (+ `UsageCounters`,
  `usage_kind`), `UsageConfigRow`, `SocketIdentityRow`; their table numbers;
  `MonotonicTimePointUSec`.
* Key constructors for every table (`code_key`, `code_by_hash_key`,
  `get_code_keys`, `notify_key`, `block_data_key`, `consensus_change_key`,
  `snapshot_key`, `scheduled_snapshot_key`, `socket_key`, `run_key`,
  `timer_key`, `usage_key` pieces, `socket_identity_key`, the prefixes).
* `VMOptions::uniform`, `as_array`, `COUNT`, `STACK_USAGE_FOR_CALL`;
  `Default` for `VMOptions`, `WasmConfigRow`, `ConfigRow` (the C++ member
  initializers); `WasmConfigRow::MAX_HANDLES`.
* `CodeRow::CHAIN_SERVICE_FLAGS`, `LOCAL_SERVICE_FLAGS`, `ALL_FLAGS`;
  `notify_type` constants; `SocketRow::UNRESERVED_START`.
* `DbId::from_u32`, `is_chain_database`, `NUM_CHAIN_DATABASES`,
  `BEGIN_INDEPENDENT`, `END_PERSISTENT`, `END_INDEPENDENT`.

Corrections:

* `SocketRow::DB` was `NativeSubjective`; C++ is `nativeSession`.
* `BlockHeader`'s `consensusState`, `trxMerkleRoot`, `eventMerkleRoot`,
  `newConsensus`, `authCode` were private; so were the members of
  `VMOptions`, `WasmConfigRow`, `NotifyRow`, `SocketRow`, `RunRow`, the four
  `*SocketInfo` records and `RunMode`'s number. All public now.
* `AccountNumber` and `MethodNumber` gained `PartialOrd, Ord` (by value, as the
  C++ `operator<=>`): producer order, and so the BFT leader of a term, depends
  on it. `DbId` gained `PartialEq, Eq`.
* `PartialEq, Eq` (and `Default` where C++ has a default) on the block and
  native-table records that lacked them, so tests and the node can compare.
  `ConsensusData::default()` is `CftConsensus` (a default C++ variant holds
  its first alternative).

Not done in T01: the node-internal `CodeRow` flag bits 62 and 63 the plan
mentions (they are not in `nativeTables.hpp`; they belong with the code that
uses them); `headerValidation.hpp` (it is logic, T12); the `UiEvent.hpp`
types (subjective, T27); `usage.hpp` beyond the row types.

## Deviations from the plan, and other judgment calls

1. **`capture-chain` is a Python script, `p2p-tap` and `ws-relay` are Rust.**
   The plan lists all of them as Rust tools of `psinode-difftest` and, in 6.2,
   says to use the Python harness as a library. The orchestration uses the
   harness (boot, push, set producers, shutdown are already there); the
   WebSocket tools are Rust because this machine has no Python `websockets`
   module and because T15 needs the same handshake in Rust anyway.
2. **Stored fixtures** exist, reduced (above); directory
   `rust/node/psinode-difftest/fixtures/` (the plan names none).
3. **`state-dump` is a wasm program run by the C++ `psitest`**, not a native
   tool: the on-disk store can only be opened through the C++ storage code
   until T03 exists. It is its own cargo workspace so that building it for
   wasm does not touch `rust/Cargo.toml` or `rust/Cargo.lock`.
4. **New crates and workspace changes.** `rust/Cargo.toml`: two lines added to
   `members` (`psinode-difftest`, `psinode-net`); not added to
   `default-members`. `rust/Cargo.lock`: two package entries added
   (`psinode-difftest`, `psinode-net`); no version of any existing package
   changed and no new third-party package was added.
5. **Dependencies** (all already in the lock file at these versions):
   `tungstenite 0.28` without TLS (WebSocket handshake and framing for the tap
   and the relay); `secp256k1 0.27` (verifying the C++ node's signatures over
   Rust-built preimages: the only way to show a preimage is right without a
   C++ tool); `flate2` (gzip fixtures and gzip snapshot files); `anyhow`.
   `psinode-net` depends only on `psibase` and `psio`.
6. **`psinode-net` depends on the whole `psibase` crate** (plan 3.4 accepts
   this). A clean build of the two new crates takes about a minute because of
   it.
7. **`SnapshotPartMessage::db` is a `u32`**, not `DbId`: the C++ decoder
   accepts any number and the handler refuses all but `service` and `native`;
   a Rust enum would refuse at decode. Same outcome (disconnect), but the
   number keeps the order of checks and re-encodes whatever was sent.
8. **`ProducerMessage` (type 2) has a type but is not in the dispatch table**,
   because `psinode` uses shortest-path routing; a frame of type 2 is ignored,
   as the C++ node ignores it.
9. **`to_string` is `log_string` / `to_log_string`** in Rust (clippy objects to
   an inherent `to_string`).
10. **`external/psio`** was cloned from the local checkout
    `<home>/psibase-tokens/external/psio` at the pinned commit
    `88cc025` (the directory is git-ignored). The checkout at
    `<home>/gofractally/psio` is newer (`7e1d35b`) and was not used.
11. Blocks are produced about once a second, so "a few hundred blocks" costs
    a few hundred seconds: `--follow-seconds` sets it.

## The plan: confirmed, imprecise, wrong

Confirmed by capture (the plan marked these **[inferred]**):

* A node with no chain sends `HelloRequest{id: 0..0, num: 1}` (4.6). Seen
  from every fresh C++ node in the relay recordings.
* With `--blocks`, the block log in a snapshot file ends at the checkpoint
  block, not the head (6.3 F1).
* With `setSnapTime 1` there is about one `StateChecksumMessage` per block
  (6.3 F3).
* No per-message compression; native messages are binary frames (4.2): the
  relay negotiated none and saw only binary messages.
* Type 64 inside a `RoutingEnvelope` is `WasmProducerMessage` (4.4): captured
  and its signature verified.

Imprecise or missing:

* **Signatures are over the SHA-256 of the preimage.** 2.2 item 6 and 2.9 give
  the preimages (`00 ce a8 'B' || id`, `[type] || data`, ...). What
  `verify-k1` checks is ECDSA over `sha256(preimage)`, signature = 64 bytes
  `r || s`; the claim's `rawData` is the key's SubjectPublicKeyInfo DER.
* **A snapshot without `--blocks` stores header-only blocks**: its `blockLog`
  rows are `Block`s with the transactions removed and the original
  `trxMerkleRoot`, and it has `blockProof` rows for only some of them. The
  plan's T02 acceptance (b) cannot run on those rows.
* **`psio::to_hex` is upper-case** in the C++ node's log strings
  (`SnapshotPartMessage::to_string`). Found by comparing against
  `messages-logged.txt`.
* **PSSZ record headers here are one byte** for small records (`InitMessage`
  is 6 bytes on the wire: type, header `04`, `u32`). Nothing to do; the psio
  crate does it. Worth knowing when reading a hex dump.
* T00 acceptance asks for fixtures "F1 to F4"; F4 (the HTTP corpus) belongs to
  T19 and was not attempted.
* T01 acceptance asks that the schema of each Rust type equal the one in the
  C++ build's schema JSON. The repository already has a stronger mechanism for
  60 types (`libraries/psibase/common/tests/rust-twins.json`, written by C++
  and checked by `rust/psibase/tests/psio_twins.rs`); it passes with the
  changes here. The types added here are **not** in that file: adding them
  needs `rust_twins.cpp` extended and a C++ build, which this task may not do.
* 3.2 lists `LogMessage` field order as fine; it is (`severity, message,
  service` is the reflected order although the C++ members are declared
  `message, severity`).
* `cargo clippy` cannot be run over the workspace: `rust/psibase` has three
  deny-level findings (`never_loop` in `crypto.rs:617`, `crypto.rs:758`,
  `trace.rs:482`) and about 250 warnings that predate this work. The new
  crates are checked with `cargo clippy --no-deps -p psinode-net -p
  psinode-difftest --all-targets` (clean).
* `cargo test -p psibase` needs `PSIBASE_DATADIR` (46 `verify_schema` tests
  unwrap it).
* `cargo check -p psibase --target wasm32-wasip1` fails in the *binary*
  (`main.rs` uses `std::os::unix`), before and after this work; `--lib`
  passes.

## Things in the C++ that look odd

None of these was investigated further; none blocks the port.

* **`psibase create-snapshot` leaves a partial file behind when it fails.** In
  one cluster run it failed on the node that had received its state over p2p
  with `tester wasm asserted: Block 40 is not in the block log`, exit status
  non-zero, and left a 34 MB truncated snapshot file. That run had lost its
  CFT leader (my script had partitioned the line) when the snapshot was
  transferred; in the next run, with a live chain, the same command on the
  same kind of node succeeded. So: a node that loads a snapshot over p2p
  while the source chain is stalled can end up unable to `create-snapshot`.
  Not reproduced deliberately.
* **`/push_transaction?wait_for=applied` returns before the transaction is in
  a block the next push sees.** A `tokens::debit` returned a trace without
  error; an immediate second push still saw the old shared balance; a third
  saw the new one. The existing tests wait for a new block between such
  steps. The capture retries instead. Probably intended (speculative
  execution), but the name suggests otherwise. (Answered by
  gofractally/psibase#2419: `applied` is gone, the capture pushes at
  `block`, whose reply the Rust node holds until the block is the head.
  The C++ node the capture runs against does not hold it yet, so the
  capture still retries.)
* **`psibase install <package>` with no package source prints "Nothing to
  install." and exits 0** even though the package is not installed.
* The node logs service-level messages on a peer socket only as
  `Sending message: 14 bytes`, so `IdMessage`, `HostnamesMessage` and
  `CheckDuplicatesMessage` have no C++ transcript to compare with.
* `HelloRequest::to_string` does not print `committed`, the one field that
  decides what the receiver does.

## What was not verified

* **Accept / reject parity on malformed input.** The mutation test shows the
  Rust codec never panics. It does not show that Rust refuses exactly the
  frames C++ refuses: there is no C++ tool to ask without building one. (A
  ~60-line C++ program linking `libraries/net` headers that reads frames from
  stdin and prints accept / reject per frame would close this; it changes no
  shipped code. Not built: the task forbids building the C++ tree.)
* **Native tables with no C++ data to compare.** `nativeSession` lives in
  memory only, so its rows cannot be read from a stopped node, and no query
  exposes them raw. `EnvRow`, `HostConfigRow`, `PendingShutdownRow` have
  C++-written vectors in `rust-twins.json`. **`SocketRow` (14), `TimerRow`
  (19), `UsageConfigRow` (21) and `SocketIdentityRow` (22) are written from
  the header only.** `RunRow` (15) was declared before this work and did not occur in any dump. Tables 9, 10, 11, 13 and 20 are covered by the state dumps.
* **`DuplicateConnectionMessage` (type 65)** never occurred in a capture.
  `ProducerMessage` (2) is not used by psinode.
* **`VerifyArgs` / `make_verify` and `ProcessTransactionArgs`**: written from
  `serviceEntry.{hpp,cpp}`; nothing captured contains them (they exist only
  as arguments of calls into wasm).
* **`KvMerkle`** matches the signed `StateChecksum` of every complete
  snapshot file and a from-the-comment recursive definition on generated key
  sets, including every subset of a small key space. Real state has no empty
  key and few keys that are prefixes of others, so those cases rest on the
  property test (Rust against Rust).
* **`eventMerkleRoot`**: zero in every captured header; nothing computes it.
* **Transaction ids** have no direct C++ report in a capture (the node does
  not log them). They are verified indirectly: `trxMerkleRoot` in every
  C++-produced header is the root over `TransactionInfo`s whose first member
  is the id, and `rust-twins.json` pins two ids written by C++.
* **Block signatures by keys other than `verify-k1`** (R1, hardware keys):
  the captures use K1 only.
* **A fork.** Every capture is one chain; no block id appears that is not on
  it. Fork handling is T14.
* **Byte order.** Everything ran on a little-endian AArch64 host.
* **wasm32 for services**: `cargo check -p psibase --lib --target
  wasm32-wasip1` passes; `test-contract`, `subjective` and
  `psibase_service` check for that target too. Nothing was run under wasm.

## Added for the HTTP task (T18, T19)

`capture/capture_chain.py` gained two options, both off by default:

* `--follower-hook FILE`: in the two-node scenarios, when the producer has
  stopped and the follower still runs at its head, `run(capture, scenario,
  a, b, out, heads)` of the Python file is called (the producer's snapshot
  is made before it, so the hook has the whole chain). The HTTP
  differential is such a hook: `../psinode-http/live/http_diff.py`.
* `--loop-service`: the `single` scenario also deploys `loopercap`, a
  service whose every action is an endless loop (nothing in the capture
  calls it).

