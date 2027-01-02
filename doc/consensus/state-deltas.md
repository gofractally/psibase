# State deltas

A block's **state delta** is the rows the block wrote in the covered
databases, with their new values. The header of every block names the
delta of the block before it, so a node that runs blocks finds a fault in
its state one block later, and a node that has no state can take it from
deltas without running any service. This file is the definition of the
first version: what the bytes are, what names them, and what a node does
with the header member. The design and its reasons are in
`doc/src/psibase/snapshots.md`, "Proposed: state deltas".

**State:** both nodes implement it: the Rust node, and the C++ node in
its twin of header v2 (the bytes, the header member, the join). The
vectors are `vectors/state-deltas.json`. The header with this member and
`trxHash` (block sections), its id and its vectors are in `header-v2.md`,
with the one list of what the C++ node builds.

## 1. The header member

```
BlockHeader {
    ...
    authCode:      optional<vector<BlockHeaderCode>>
    previousDelta: optional<StateDeltaRef>     // new, last
}
StateDeltaRef {
    id:   Checksum256   // section 4
    size: uint64        // the length of the canonical bytes, section 2
}
```

1. `previousDelta` is the last member of the header, a trailing optional:
   a header without it has the bytes it had before the member existed.
   (A header with it has a place for `authCode` whether or not that
   member is there: `header-v2.md`, section 1.)
   `StateDeltaRef` is a fixed struct of 40 bytes.
2. It is part of the block id: the id is the hash of the header without
   `authCode`, and `previousDelta` stays.
3. The first block of a chain (block 2) has none. Every other block N
   carries the id and size of the delta of block N − 1.
4. A producer takes the id and size from the reference it keeps of the
   delta of the block it builds on (section 6). Closing a block waits for
   nothing; the delta of block N must be finished when the header of
   block N + 1 is made.
5. A node that runs a received block makes the delta of every block it
   runs, and keeps what names it (section 6). Before it starts block N
   it compares the header's `previousDelta` with the reference it keeps
   of the delta of block N − 1: the same id and the same size, or absent
   for the first block. If they differ the block is refused with

   `the header of block <N> names <id> of <size> bytes as the state delta of the block before it, and this node made <id> of <size> bytes for block <P>, which it builds the block on`

   (`<P>` is the node's block the new one is built on: `<N-1>` on a node; `none` stands for a reference that is not there)

   (`none` for an absent one). The design says a node that differs has a
   state fault and stops. This version refuses the block and goes on: it
   cannot tell its own fault from a producer that wrote a wrong id.
6. **No check is skipped, not even once.** A node never takes a
   header's word for the delta of the block before. Every node has the
   reference of the delta of its head, whatever its state came from: a
   block it ran, a block it produced, deltas it applied, a snapshot
   (sections 6 and 6a). A node that has state deltas and no reference of
   the delta of block N − 1 neither runs nor produces block N:

   `this node has no reference of the state delta of block <id of N-1>`

   No way of getting a state leaves a node there; it is a fault of the
   node's store.

   **A leader that cannot start a block**, for this or for any other
   error of starting one but one (a service the start calls, the state,
   the engine, a store that is full): it makes no block, abandons what
   it had begun, stays up, and tries again at the next block time, for
   as long as it is the leader.

   The one error that is not tried again: **the store failed under the
   start, and not for lack of room** (an I/O error, a damaged file, a
   store that is closed or read-only). The node stops, as it does when
   its store fails under a block it executes or finishes: one critical
   line `The store failed (<error>); block <N>: not started. Stopping: a node whose store fails does not go on.`,
   everything is stopped in order, and the exit status is 1. No
   `blockStartFailure` is reported for it. (Rust node:
   `psinode-native/INDEX-THREADS.md`, "A node's own failure: the closed
   list".)

   Nothing else is done about it: it does not stand down, and the other
   producers' timers treat it as they treat any leader that makes no
   blocks. The error is not hidden and not repeated every second:

   - the log has `Failed to start a block: <error>` at the first
     failure, and then again at lengthening intervals: no sooner than
     1 s after that line, then 2 s, 4 s and so on, doubling up to 60 s.
     What is promised is that: intervals that lengthen and are capped at
     a minute, and the count of attempts in each line. The exact
     instants are not (a line is written at an attempt, and attempts are
     at block times). Each later line has
     `(<K> attempts failed in <S> s; the node tries again at each block time)`;
     and when a block starts again, one line
     `A block starts again (block <N>), after <K> attempts failed in <S> s. The last error was: <error>`;
   - the node's status has
     `"blockStartFailure": {"error": "<the last error>", "since": <seconds since 1970 of the first failure>, "attempts": <K>}`
     while it lasts, and `"blockStartFailure": null` otherwise
     (`/native/admin/rs/status` on the Rust node).
     The member means: this node is the leader and cannot start a
     block. A node that stops leading (another leader is elected, it is
     no longer a producer, it may not sign, it stops) has `null` from
     then on, with no line in the log; if it leads again and fails
     again, that is a new failure with its own `since` and count.

   Both nodes retry; the log schedule (as promised above), the status member
   `blockStartFailure` (`error`, `since`, `attempts`) and the stop for a
   store that failed are what the C++ node takes from here. Tests:
   `consensus_sim`,
   `cft::a_leader_that_cannot_start_a_block_tries_again_and_says_so_less_and_less`,
   `cft::a_leader_whose_store_fails_at_the_start_of_a_block_names_it_for_the_stop`
   and `cft::a_node_that_stops_leading_reports_no_block_start_failure`;
   the stop itself on a real node: `psinode/live/delta_join_live.py`,
   phase `s`.
7. The status row holds the header (`StatusRow::current`, `head`), so the
   member is in the state from the block that carries it.

## 2. The canonical bytes

All integers are little-endian. A **length** is an unsigned integer in
seven bits a byte, the low bits first, the high bit of a byte set when
another byte follows, in its shortest form (unsigned LEB128).

| Part | Bytes | |
|---|---|---|
| Magic | 4 | `50 53 53 44` (`PSSD`) |
| Version | 1 | `01` |
| First block | 4 | the number of the first block of the range |
| Last block | 4 | the number of the last block of the range. A block's delta has both equal to the block's number |
| Records | | below |
| End | 1 | `00`. Nothing follows it |

| Record | Bytes |
|---|---|
| Database | `01`, the database's number in 4 bytes. Every row record after it, up to the next database record, is in that database |
| Put | `02`, key length, key, value length, value |
| Remove | `03`, key length, key |
| Part | `04`, key length, key, value length, runs (section 3) |

1. **The database's number** is the delta's own, not the number
   services use for a database:

   | Number | Database | In the Rust node |
   |---|---|---|
   | 0 | `native` state | `DbId::Native` |
   | 1 | `service` state | `DbId::Service` |
   | 2 | `events0` | `DbId::WriteOnly`. In no block's delta (section 14) |
   | 3, 4, 5 | `events1`, `events2`, `events3` | `DbId::Events1`, `Events2`, `Events3` (17, 18, 19) |
   | 6 | `merkleRows` | `DbId::MerkleRows` (6): what can be proven ([provable-state.md](provable-state.md)) |

   One function each way holds this
   (`state_delta.rs`: `number_of`, `database_of`, `is_defined`). A
   reader refuses a delta with any other number.
2. Databases are in ascending order of these numbers, so `native` comes
   before `service`. A database with no row in the delta has no database
   record.
2a. **What a block's delta holds:** the writes to `native`, `service`,
   `events1`, `events2`, `events3` (section 14) and `merkleRows`. The
   tree over the last (`DbId::MerkleTree`, 7) is each node's own and in
   no delta. `events0` in this
   node is the history index, each node's own: no block's delta holds
   it, and a node that applies a delta (section 5, section 12) refuses
   one that does: `state delta: database 2 (events0) is in the delta and
   is no part of the chain's state`.
3. The rows of a database are in ascending order of their keys, compared
   as unsigned bytes; a shorter key that is the beginning of a longer one
   comes first. One record a key.
4. Keys and the values of put records are written whole.
5. A delta with no row is the 14 bytes of the header and the end.

### Which record a row has

For every key the block wrote (a put or a removal that a transaction of
the block, or the node itself while it runs the block, made and that was
not undone), with *before* the row as the block before left it and *after*
the last value written:

| Case | Record |
|---|---|
| The last write removed the row | Remove. Also when the row was not there before the block (made and removed within it, or a removal of a row that never was) |
| The row was there before, *after* has the length of *before*, and the runs are fewer bytes than the value | Part |
| Otherwise | Put |

1. Before and after are compared for the block as a whole, never for one
   transaction.
2. A row written with the value it already had is a record (a part whose
   runs say that nothing changed, or a put if the value is shorter than
   three bytes). So is a row changed and restored within the block.
3. A write that was undone (its transaction failed, or a nested call's
   changes were dropped) is not a write. A row only such writes touched
   has no record.
4. A part and a put of the same row differ only after the value's length,
   so "shorter than the put" is: the bytes of the runs are fewer than the
   bytes of the value. As long is a put.

## 3. The runs of a part record

Let `x` be the exclusive-or of *before* and *after*, byte by byte. The
runs cover `x` from its first byte to its last:

```
run = zeros: length, literal: length, literal bytes of x
```

1. A run stands for `zeros` bytes of `x` that are zero, then `literal`
   bytes of `x` as they are.
2. A literal run begins at a byte of `x` that is not zero. It goes on
   over a gap of one or two zero bytes that is followed by a byte that is
   not zero, and ends before a gap of three or more zero bytes and before
   the zero bytes `x` ends with. (A new run costs two bytes at least; a
   gap of two is never longer as literals.)
3. Only the first run may have `zeros` = 0, and only the last may have
   `literal` = 0 (it then says that `x` ends with zero bytes).
4. A value of no bytes has no runs.

Applying: the row must be there with the value length the record states;
the new value is the old one with each literal byte exclusive-ored in at
its place.

## 4. The file and the id

The canonical bytes are stored as one IPFS file exactly as the `ipfs`
service stores a file (`packages/user/Ipfs/FORMAT.md`), which is the IPFS
profile unixfs-v1-2025 (IPIP-0499): chunks of 1,048,576 bytes (the last
may be shorter), raw leaves, a balanced dag-pb UnixFS tree of at most
1,024 links a node, CIDv1, sha2-256. Nothing is compressed before it is
hashed. So a delta of up to 1,024 MiB is one node over its chunks, and a
second level of nodes starts above that.

1. `id` is the sha2-256 of the file's root block. For a delta of at most
   1,048,576 bytes the root is the one chunk and `id` is the sha2-256 of
   the canonical bytes. For a larger one it is the sha2-256 of the root
   node.
2. The content id an IPFS client asks for is CIDv1 with that hash; its
   codec is raw (`0x55`) when `size` ≤ 1,048,576 and dag-pb (`0x70`)
   otherwise.
3. The tree builder is held to the vectors of the `ipfs` service
   (`packages/user/Ipfs/vectors/vectors.json`), which kubo and
   ipfs-unixfs-importer both computed.

## 5. Joining by deltas

A node with no state takes, for N from the first block: the delta of
block N and the header of block N + 1.

1. The bytes must be the ones the header's `previousDelta` names: the id
   of their file and their length.
2. The delta must be of one block, the one after the node's head (block 2
   for a node with no state).
3. It is applied in native code: a put record writes the row, a remove
   record removes it if it is there, a part record reads the row, changes
   it and writes it. A part record of a row that is not there, or of
   another length, refuses the delta.
3a. A row of `native` (database 0) is held, before it is written, to
   what a write by a service gets in a block, without what needs the
   block (the row before, the sender): no block could have left any
   other row there. By the table in the key: 1 `StatusRow`, 2 `CodeRow`,
   3 `CodeByHashRow` (its `codeHash` is the hash of its code; the size it
   states is within the limit for a module, and its code is one Brotli
   stream that inflates to exactly that size: `claims.md`, section 5,
   checks 2 to 6, with their texts), 5 and 6
   `WasmConfigRow` (with the limits of the write check), 7 `ConfigRow`
   (with its limits), 12 `ScheduledSnapshotRow`, 24 `IndexConfigRow`
   (with its limit), 25 `DeltaCommitRow`, 26 `DeltaAttestRow`, 30
   `RecentBlockRow` (the block its id names is one that writes its slot:
   `claims-build.md`, 2.2), 32 `ClaimGasRow`
   (`claims-build.md`, 4.2; that the record changed by its rule needs
   the row before and the block, and is not looked at here): the bytes
   are exactly a packing of the row (the strict reader) and the key is
   the row's. 8 (notify): nothing, as in a block. Any other table is
   refused (31 among them, which is the number of no table: no code is
   bound to a name shorter than its hash, `claims-build.md`, H.4); a
   remove record's key must be of one of these tables, and
   not of 30 or 32, whose rows are never removed, nor the status
   row's own key (1): the node writes that row where every block ends
   and no service removes it in a block, so the delta of no block has
   its removal (`claims-build.md`, 4.3; test
   `a_delta_does_not_remove_the_status_row`). A part
   record is held to this with the row as it is after the change. The
   refusal is `state delta: native table N: ` and the write check's own
   text, for example `state delta: native table 7: ConfigRow has invalid
   format`. The same for every delta of a set. Code is not admitted or
   compiled when a delta is applied: a node that joined admits a code
   when it first runs it.
4. The state after it must say its head is block N, with the id the
   header of block N + 1 has as `previous`, and that id must be the id of
   the header the status row holds.
5. Deltas are applied in one transaction of the store together with the
   move of the head: one delta, or several in a row (a delta that changes
   the consensus begins a transaction of its own). The status row is a
   row of every delta, so the state itself records its last block: a
   delta is applied whole or not at all, and by rule 2 never twice.
6. The delta of the last block cannot be checked (no header names it
   yet). The node stops one block short and runs blocks from there.

Not in this version: light validation of the headers. The caller of the
join must know that the headers are of the chain (their hashes link back
from a block it trusts).

### How a node gets them (not consensus)

A node serves its deltas over its own HTTP listener, to whoever may use
its admin targets, as one stream. A node started with `--delta-sync-from`
takes them itself before anything else of it starts (section 12, "In the
node"); the tool `psinoder-delta-sync` fills a database offline.

**Who can fetch.** Every request under `/native/` is given to `x-admin`
first (`XAdmin::checkAuth`), and the stream is such a request. It is
answered for:

| Who | |
|---|---|
| A connection over the node's unix socket | On a node started in test mode (`--insecure-test-mode`). On any other node the socket is not an administrator |
| A request with the admin page's session (a passkey sign-in) | Always. The joiner sends none |

There is no admission by address any more (loopback, `PSIBASE_ADMIN_IP`)
and no password of a service. So a node joins from a test-mode node on its
own machine; from a node that is not in test mode nothing joins this way.
NOT BUILT: a target or a listener for deltas only, and serving them over
the peer connection (below). No new rule of trust was made for this.

**The stream.** A WebSocket at `/native/admin/rs/state-delta-stream`
(`rust/node/psinode/src/delta_stream.rs`).

| Who | Sends |
|---|---|
| The joiner, once | A text message `{"after": N, "id": "<hex>"}`: the last block whose state it has, and that block's id. `{"after": 1}` with no state (and what section 12 adds to it) |
| The node | One binary message for each block after N, in order, up to the block below its head as the head is when the stream gets there. Then one end message. Or one error message and nothing after it (the joiner's block is not of this chain; a delta's file is missing) |

A delta's message, integers little-endian:

| Bytes | Is |
|---|---|
| 1 | `01` |
| 4 | The block's number |
| 32, 8 | The id and the size of its delta, as the next block's header names them |
| 4, then that many | The header of the next block (PSSZ `BlockHeader`, without `authCode`) |
| The rest | The delta's canonical bytes |

The end message is `00` and the number of the last block sent; the error
message is `02` and the reason as text. The stream ends at the head: it
does not follow the chain. The joiner closes the socket, starts the node,
and the node runs the blocks from there as a peer.

Who waits for whom: each reader has a thread of its own in the node, with
a read session of its own, which reads the block log and the delta files
4 messages ahead and then waits; the reader's connection takes a message
from it only while fewer than 4 wait to be written to the socket. A
joiner that does not read costs the node at most 9 messages of memory and
a sleeping thread. No other thread of the node waits for a reader.

Why the admin listener and not the peer connection: a peer connection
carries the consensus messages, in order, and a delta of megabytes in
that queue would hold them up; a stream of its own has the socket's own
back-pressure and adds no peer message. The cost is that only who may use
a node's admin targets can join from it. Serving peers at large is not
built.

**The joiner.** `psinoder-delta-sync [--trusted-head ID] [--batch N]
DATABASE ADDRESS` (`rust/node/psinode/src/delta_sync.rs`) opens the
stream at the database's head and for each message checks that it is of
the next block, that its header names its delta, and that the header
builds on the header before; then rules 1 to 5 above. It applies the
deltas in groups (64 deltas, or 8 MiB of them), each group one
transaction of the store with the move of the head, so a joiner that is
killed at any point has applied a group whole or not at all and goes on
from its head when it is run again. The first delta it is given must be
of a block that builds on its head (rule 4 of
`state_deltas::apply_block_deltas`): a peer on another fork is refused
there. With `--trusted-head` it stops at the block before that block
(the delta of the trusted block is named only by the header after it)
and fails if the stream does not reach it; a header of the trusted
block's number that is another block is refused when it comes, and the
delta it came with is not applied. The headers come with the deltas, so
what was applied before such a header is a state nobody vouched for,
and the error says so. (The node asks for that one header before it
applies anything: section 12, "In the node".)

The same code is the joiner of the tool and of the node
(`delta_sync.rs`, `Join`: one message of the stream at a time, no
connection in it).

For looking at single blocks, and for measuring against the stream
(`--fetch-each`):

| | |
|---|---|
| `GET /native/admin/rs/state-delta/<N>` | The canonical bytes of the delta of block N of the node's chain. 404 if the node does not have it |
| `GET /native/admin/rs/state-delta/<N>/next-header` | The header of block N + 1 (PSSZ, without `authCode`). 404 if there is no such block yet |
| `GET /native/admin/rs/state-delta/<N>/block` | Block N as the node's block log has it (PSSZ `Block`), for measuring a delta against its block |

A node finds a block by its number in its block log, so a node that
itself joined by deltas serves only the blocks it has run since. Deltas
are files (`state-deltas/<block id>.delta` in the database's directory),
so any file host could serve them; nothing here does.

## 6. The reference a node keeps (not consensus, except 6a)

A node must be able to name the delta of its head after any stop, or it
could neither produce the next block nor check its header. What names a
delta (`StateDeltaRef`: id and size, 40 bytes) is therefore kept apart
from the delta's bytes:

| | Where | Lost when |
|---|---|---|
| The reference | In the store, as a part of the block's entry in the fork database: key `01 <block id> 21`, value the id then the size as a little-endian `u64` (`BlockPart::DeltaRef`). It goes when the entry goes (a block below the last irreversible one, a fork that died) | Never apart from the block's state |
| The bytes | One file a delta, outside the store (section 4) | The file is lost or short. A peer can send the bytes again; the node still names the delta |

**The keys.** The fork database is the tree under top root 0 of the
store (`rust/node/psinode-storage/src/layout.rs`). Its keys, all of them:

| Key | Value |
|---|---|
| `00` | The id of the head block, 32 bytes |
| `01 <block id> 00` | A tree: the block's light state |
| `01 <block id> 01` | A tree: the block's objective state |
| `01 <block id> 10` | A tree: `events0` after the block. Always written, empty or not |
| `01 <block id> 11`, `12`, `13` | A tree: `events1`, `events2`, `events3`. Written only once the thread has stored something |
| `01 <block id> 20` | Reserved. Never written |
| `01 <block id> 21` | 40 bytes: the id of the block's delta (32), then its size as a little-endian `u64`. Not a tree |
| `02 <part>` | The state the head was produced on, parts as in a block's entry: the trees `02 00`, `02 01`, `02 10` and, where the block's entry would have them, `02 11` to `02 13`; and `02 21`, what names the delta of the block before the head (40 bytes as in `01 <block id> 21`, not a tree; absent when that block has no delta). The head is run again on these alone, so the parent's own entry may be pruned. Only on a node that produced its head, until the head moves |
| `ff` then the text `psibase-storage-format` | The store's identity string and a line feed |

**A store after a snapshot load of block N** has, in the fork database,
exactly:

1. `00`, with the id of block N;
2. `01 <id of N> 00`, `01`, `10` (and `11` to `13` for an events
   database that has rows): the trees of the state the snapshot gave;
3. `01 <id of N> 21`, with `headDelta` of the snapshot's checksum (6a);
4. the store's format key.

It does not have: an entry of any other block; the keys `02`; a file of
any delta (a peer has the bytes of block N's); a row of the block log
for block N or any block below it.

Sample: `doc/consensus/vectors/state-delta-reference.json`, every key
and the two byte values of such a store for a block 5, and the same
entry on the node that produced the block. The Rust test
`a_node_loaded_from_a_snapshot_refuses_a_block_that_names_another_delta`
holds the node to it:

```
00                        -> 0000000535d7df64...7bab6d13
01 0000000535d7...6d13 00 -> tree
01 0000000535d7...6d13 01 -> tree
01 0000000535d7...6d13 10 -> tree
01 0000000535d7...6d13 21 -> adcd304a3843f1a0...6d26eaeb 2701000000000000   (size 295)
ff "psibase-storage-format" -> "psibase.psitri.big.manifest.v2\n"
```

The reference is written in the storage transaction that writes the
block's entry and moves the head to it:

| The block is | Its reference is written | The bytes |
|---|---|---|
| A block the node ran as it was given it (live or catching up) | In the publication that makes the block the head: the entry, the reference and the head's key together. The node waits for the delta thread there (`fork_db.rs`, `set_head_executed`); it would wait for the same delta when the next block starts. A block of a catch-up that is stored without being the head (one with a scheduled snapshot) gets it when it is stored | In the file before that publication |
| The last block of a group of deltas a joiner applied | In the publication of the group's state (`apply_block_deltas`): the reference is the id and size of the bytes it applied, which the next header named | In the file before that publication |
| The last block of a delta set a joiner applied | In the publication that makes the set's state the head (`state_deltas::apply_set_with_head_delta`): a joiner applies a set only when the delta of its last block has come, which the stream sends after the set (section 12) | In the file before that publication |
| The head of a snapshot | In the publication that makes the snapshot's state the head, from the snapshot (6a) | None. A peer has them |
| A block the node produced | **Not** with the entry: closing a block waits for nothing (rule 4), and the delta thread may still be at the block. It is written when the node first reads it from the delta thread, which is when the next block starts, or at a clean stop (`fork_db.rs`, `delta_reference`), in a transaction of the fork database that is not flushed; the next publication of a head flushes it. Until then the state the block was produced on stands for it: it is kept in the fork database beside the head, in the head's own publication (keys `02 <part>` of the top root, `SharedDatabase::set_head_produced`), until the head moves again | May not be in the file when the head is published |

**At start** (`ForkDb::regenerate_head_delta`):

| The head's entry has | The file is | The state before the head is kept | The node |
|---|---|---|---|
| The reference | There | | Does nothing |
| The reference | Gone | No | Goes on. It checks the next header and produces the next block from the reference. It has no bytes of that delta for a peer, and says so in its log |
| The reference | Gone | Yes (its own block) | Runs the head block again on that state, from its block log, to write the file again. The delta it makes must be the one the entry names |
| No reference | | Yes (its own block, stopped before the next one started) | Runs the head block again, writes the file and the reference. The block id of the run must be the head's; nothing else of the run is kept |
| No reference | | No | Cannot be reached (rule 6 of section 1). The node logs it and neither runs nor produces the next block |

A clean stop waits for the delta thread before it goes on stopping
(`run.rs`, `StateDeltas::finish`).

**The rule for a block the node produced.** The owner's rule is
"Closing block N waits for nothing" (`doc/src/psibase/state-deltas.md`
of the design pages, the table of threads), and it stands above the
rule that the reference is written with the entry:

1. The close of a produced block writes no reference and waits for
   nothing.
2. The same publication keeps the state the block was produced on,
   beside the head.
3. The reference is written when the next block starts, or at a clean
   stop.
4. A node killed between 1 and 3 starts with a head that has no
   reference. It runs the head again on the kept state and writes the
   reference (and the file) before it does anything else.

Tests of the window: `a_producer_whose_heads_delta_has_no_file_makes_it_again_at_start`
(the entry of a produced head has no reference; after a start it has,
and the next block names it), and on real nodes
`state_deltas_restart_live.py` (a producer killed just after a block,
with the delta thread made late).

Why: the reference of a block
exists only when the delta thread has sorted and hashed the block's
records, so writing it with the entry of a block the node closes would
make the close wait for that. A block the node was given is published
after its delta is made in any case. For its own block the node keeps
the state before instead: with the block log that is everything the
reference is made from, and it costs the closing thread three more keys
in a publication it makes anyway.

What it holds against: a process that ends at any point (SIGKILL), and
a delta file that is lost or short for any reason (the files are written
without `fsync` in this version). Against a loss of power the reference
is as good as the store's sync mode is for the store.

### 6a. A snapshot carries the reference of its head (consensus)

A state does not hold what names the delta of its head: the delta is
made from the values before the block, which the state after it does
not have. So a snapshot carries it, and the producers sign it.

```
StateChecksum {
    serviceRoot: Checksum256
    nativeRoot:  Checksum256
    stateRoot:   byte[20]                   // of the state itself (provable-state.md)
    eventsRoots: optional<EventsRoots>      // section 14
    headDelta:   optional<StateDeltaRef>    // new, last
}
```

1. `headDelta` of the checksum of the state after block N is the id and
   size of the delta of block N: what the header of block N + 1 carries
   as `previousDelta`.
2. It is there on every chain whose headers carry `previousDelta`. That
   is every chain a node runs: a node makes a delta of every block from
   the first one (block 2), so every checksum a node signs has the
   member. The property "a chain with nothing new signs the bytes it
   signed before" is not kept for this member: under header v2 no chain
   of nodes is without it. It is kept for `eventsRoots`, which is absent
   exactly when the three events databases are empty.
3. The member is absent only for a chain whose headers carry no
   `previousDelta`: one made by a tester or a tool that runs blocks
   without the delta service (section 7). A node does not sign, send or
   take such a checksum.
4. What producers sign is unchanged in form: `00 ce a8 43` then
   `sha256` of the packed `StateChecksum`. The member is in the packed
   bytes, so every signature of a state covers it.
5. The packed bytes (the checksum is an extensible struct; an offset is
   one byte, counted from the byte after the first):

   | `eventsRoots` | `headDelta` | Bytes |
   |---|---|---|
   | absent | absent | 85: `54`, the roots |
   | there | absent | 182: `55`, the roots, `55`, the three roots |
   | absent | there | 127: `56`, the roots, `56 56` (the place of `eventsRoots`, which is empty: it ends where `headDelta` begins; the place of `headDelta`), the id, the size as a little-endian `u64` |
   | there | there | 223: `56`, the roots, `56 b6`, the three roots, the id, the size |

   Vectors: `doc/consensus/vectors/state-checksum.json` (eight
   checksums: one of each form without `eventsRoots`, 85 and 127
   bytes, and three of each form with it, 182 and 223 bytes; each with
   its members, its packed bytes
   and the 36 bytes a producer signs; one packed form that is refused).
   The same bytes are the lines `state-checksum` of
   `rust/node/psinode-native/tests/data/index-bytes-vectors.txt`. The
   test `index_bytes_vectors` makes both files and reads the JSON back.
6. **A producer** that computes the checksum of block N (when it commits
   a block with a scheduled snapshot) takes `headDelta` from the
   reference it keeps of block N. If the delta thread is still at that
   block it waits for it there. Its signature goes out as before
   (`StateSignatureMessage`, which carries the checksum that was
   signed). A node counts the signatures of each checksum apart, as
   before: a signature of a checksum with another `headDelta` is a
   signature of another checksum and does not count for the node's own.
7. **A snapshot file** has the checksum in its footer as before; the
   member is in it. `psinoder-create-snapshot` reads the reference
   from the block's entry and refuses to make a file of a block that has
   none (`This database has no reference of the state delta of block
   <id>`). That includes block 1, the state before the chain's first
   block: no delta is made of it, so its checksum has no member, and by
   rule 9 no node takes such a file. The tool says so and makes none
   (`No snapshot is made of block 1: ...`). Making and taking agree:
   there is no file a tool makes that a node refuses for this member.
8. **A snapshot sent by a peer** has the checksum in `SnapshotVerify`
   (`hash`) as before; the member is in it.
9. **A node that loads a snapshot** (either way) computes the roots from
   the rows it was given, sets `headDelta` to what the snapshot's
   checksum says, and holds the snapshot's signatures to that checksum
   as before. The roots prove the rows; the signatures prove
   `headDelta`. Then:

   | The checksum | The node |
   |---|---|
   | Has no `headDelta` | Refuses the snapshot: `The snapshot does not name the state delta of its head` (a peer's), `Snapshot does not name the state delta of its head` (a file) |
   | A file without a checksum | Refused: `Snapshot does not include a checksum`. (The C++ loader takes such a file with a warning; nothing in it names the delta) |
   | Has it | Writes it as the reference of the head's entry, in the publication that makes the snapshot's state the head |

   There is no form without the member that a node accepts, and no
   migration: there are no chains to keep.
10. A node loaded from a snapshot of block N − 1 then holds block N to
    rule 5 like any other node, and a producer loaded from one names the
    delta of block N − 1 in block N. A chain whose only producer starts
    from a snapshot goes on.

**What a lying header can do to a node loaded from a snapshot: nothing.**
A header of block N that names another delta of block N − 1 than the
snapshot's signed checksum names is refused by rule 5, with the same
text as on any node. A snapshot whose `headDelta` is false cannot be
made without the producers' signatures; a node loaded from one refuses
the true block N, as a node with a false row in its state would.

## 7. Limits of this version

| | |
|---|---|
| Confirmation of a delta set by producers (`DeltaCommit`, `deltaSet` in a header) | Built on the Rust node: delta-set-attestation.md, sections 9 and 10 |
| Removing the delta files an attested set has replaced | Built on the Rust node: delta-set-attestation.md, section 11 |
| Removing blocks behind the base from the block log | Not built |
| Transaction delta size, recorded and charged | Not built |
| Compression of stored and sent deltas | None |
| A delta of a block that a fork replaced | Removed once the chain is irreversible past it, while a set is attested (delta-set-attestation.md, section 11); otherwise its file stays |
| The largest block delta | Not limited. The delta thread holds a block's rows in memory; a delta is one message of the stream |
| A node whose state came from a snapshot | Has the reference of its head's delta and not the bytes: it runs and produces the next block, and a peer that asks it for that one delta gets none (section 6) |
| A delta file that is lost | The node goes on (section 6). The bytes are not fetched again from a peer in this version |
| Light validation of the headers a joiner is given | Not built |
| A chain made by a tester (`psitest`) or run by a tool without the delta service | Its headers carry what they are given; no delta is made or checked |

## 8. Tests

| Test | Holds |
|---|---|
| `rust/node/psinode-native/src/state_delta.rs`, `tests::the_vectors` | `vectors/state-deltas.json`: for each case the changes, the canonical bytes, the kinds of the records, the size, the id, the content id; and that applying the bytes to the rows before gives the rows after |
| the same file, `the_id_is_the_content_id_the_ipfs_tools_compute` | section 4 against the `ipfs` service's vectors |
| `rust/node/psinode-native/tests/state_deltas.rs` | sections 1 and 5 on real blocks: a producer, a validating node, a node that joins |
| the same file, `a_node_whose_delta_file_is_gone_still_checks_and_still_produces` | section 6: a node whose file of its head's delta is deleted refuses a header that names another delta, runs the one that names it, and produces the next block with the right `previousDelta` |
| the same file, `a_node_loaded_from_a_snapshot_refuses_a_block_that_names_another_delta` | section 6a, rule 10, on a store left as a snapshot load leaves it (the rows, the head, the reference in the head's entry; no block, no file): block N with another `previousDelta` is refused and nothing of it is taken; the true block N and those after it are run; a store whose reference is false refuses the true block; a store without a reference neither runs nor produces (section 1, rule 6) |
| the same file, `a_producer_started_from_a_snapshot_produces_the_next_block` | section 6a, rule 10: the only producer, started from such a store, produces block N naming the delta of N − 1; a node that ran every block takes it; the chain goes on through a restart |
| `rust/psibase/src/snapshot.rs`, `the_head_delta_is_signed`; `rust/node/psinode-native/tests/index_vectors.rs` | section 6a, rules 4 and 5: the packed forms, and that another id, another size or no member are other bytes to sign |
| `rust/node/psinode/live/index_requests_live.py` | section 6a on real nodes with real signatures: a node loaded from a snapshot file and a node sent a snapshot by a peer run the blocks after it; a file whose `headDelta` was changed is refused; a producer started from the file produces |
| `rust/node/psinode/live/state_deltas_live.py` | On real nodes: a producer serves every delta; a peer that runs every block agrees with every header; for a reader of the stream that reads nothing the node reads 10 deltas or fewer (`GET /native/admin/rs/state-delta-streams`) and its thread ends when it leaves; the joiner, killed three times part way and run again, ends with the producer's state, then runs blocks as a peer |
| `rust/node/psinode/live/state_deltas_restart_live.py` | Section 6 on real nodes, with the delta thread made late: a producer killed just after a block, and while transactions come in, makes its head's delta again and goes on producing, and a peer accepts its blocks; a peer killed just after a block has the file; a producer stopped cleanly has the file |
| `rust/node/psinode/src/bin/psinoder-delta-bench.rs` | Not a test: the time to reach a chain's head by running every block and by applying every delta |
| `rust/node/psinode/tests/delta_join.rs`, `rust/node/psinode/live/delta_join_live.py` | A node that joins by itself: section 12, "In the node" |

The tests of merging, of the delta set and of joining from one are in section 12.

## 9. Measured

One chain, one machine (shared with other work: load average 9 to 34
during the runs; a repeat of the same run differed by up to 1.7 times),
release build, `psinoder-delta-bench`, one thread on both sides, a new
database, store sync `none`. The chain: a dev chain's boot, then 249
blocks of signed `tokens` transfers (331,936 transactions, 1,333 a
block), then 10 blocks of file uploads (160 transactions of 113 kB).

| Blocks | Running every block | Applying every delta (id checked) | Without the id check |
|---|---|---|---|
| Boot, 15 blocks, 60.9 MB of deltas | 1.04 s | 0.131 s | 0.026 s |
| Transfers, 249 blocks, 32.2 MB of deltas | 82.1 s (4,044 transactions/s) | 0.355 s (935,000 transactions/s) | 0.297 s |
| Uploads, 10 blocks, 18.1 MB of deltas | 0.311 s | 0.038 s | 0.006 s |

Running: 87% in the services, 11% in the proofs of the transactions
(transfers). Applying: 60% making the store's revision, 16% the id, 12%
the records, 11% keeping the file (transfers); 81 to 84% the id where
values are large. With sync `flush` the totals were 79.7 s and 0.82 s;
with `full` 79.4 s and 4.30 s, or 0.78 s with 64 deltas to a
publication. Over the stream from a node on the same machine the whole
chain took 1.35 to 2.26 s (five runs), with one request for each delta
2.02 to 2.36 s.

## 10. Merging

The deltas of adjoining ranges, oldest first, give the delta of the whole
range. The design is `doc/src/psibase/state-deltas.md`, "The merge"; this
is what is built (`rust/node/psinode-native/src/state_delta_merge.rs`).
The vectors are `vectors/state-delta-merge.json`: every rule below has a
case there, every refusal too.

`merge(inputs, toBase)` gives canonical bytes (section 2) or refuses. A
refused merge has no output.

1. **Inputs.** Each input is a delta as section 2 defines one; an input
   that is not refuses the merge: another magic or version, a range that
   ends before it begins, a database whose number is greater than 5,
   databases or keys out of order, a database record with no row record
   after it (before the next database record or the end), a row before
   any database record, a length not in its shortest form, runs that are
   not well formed (section 3, rules 3 and 4, and runs that pass the end
   of the value or stop short of it), an unknown tag, bytes that end
   inside a record, bytes after the end. (The same reader reads a
   block's delta: all of these refuse it too.) There are two inputs or more;
   with `toBase`, one or more. Fewer refuses.
2. **Adjoining.** The first block of each input is the last block of the
   input before it, plus one. Otherwise the merge is refused.
3. **Header.** Magic and version as in section 2 (nothing but the range
   marks a delta as merged or as the base), the first block of the first
   input, the last block of the last input.
4. **Order.** One cursor an input. At each step the lowest (database
   number, key) under any cursor is taken, the key compared as unsigned
   bytes, from every input that has it; those cursors move on. The
   output has one record or none for it (rules 6 to 9).
5. **Database records.** `01` and the database's number is written
   before the first row record that is written for that database. A
   database of which no row record is written has none.
6. **Newest record is a put:** the record is the output, byte for byte.
   Older records of the key are not looked at (not their kind, not their
   lengths).
7. **Newest record is a remove:** the record is the output, byte for
   byte; with `toBase` there is no output. Older records are not looked
   at.
8. **Newest record is a part, and no other input has the key:** the
   record is the output, byte for byte (its runs are not written again).
   With `toBase` the merge is refused.
9. **Newest record is a part, and an older input has the key:** let `n`
   be its value length and `x` be `n` zero bytes. Going from the newest
   to the oldest input that has the key:
   - a part: its value length must be `n`, or the merge is refused; its
     literal bytes are exclusive-ored into `x` at their places;
   - a put: its value length must be `n`, or the merge is refused. The
     output is a put: tag `02`, key, `n`, and the put's value
     exclusive-or `x`. Older records are not looked at;
   - a remove: the merge is refused.

   If the oldest input that has the key was reached and it was a part:
   with `toBase` the merge is refused; otherwise the output is a part:
   tag `04`, key, `n`, and the runs of `x` by section 3. It is a part
   whatever its length beside a put's. If `x` is all zero bytes the runs
   are one run, `n` zero bytes and no literal: the bytes `n`, `00` after
   the value length (for `n` = 4: `04 04 00`). If `n` is 0 there are no
   runs: the record ends with the value length `00`.
10. **End.** `00` when no cursor has a record.

Consequences the tests hold: the bytes are the same in any grouping
(merge A, B, C at once; A with B, then C; A with the merge of B and C;
and into the base, the base of a first part with the rest merged in);
the merged delta applied to the state before its range gives the state
after it.

Not as the design has it: an input is read whole into memory (or mapped),
and a value with parts over it is held whole while it is joined. The
output is produced a step at a time.

## 11. Which deltas are merged, and the delta set

The design is `doc/src/psibase/state-deltas.md`, "Which ranges are
merged", "The delta set" and "Order of work on the thread"; this is what
is built (`rust/node/psinode-native/src/state_delta_set.rs`,
`Schedule`). Everything here is a function of the block deltas of the
chain and three parameters.

**Parameters.** F, the fan-out (default 16); L, the lowest merged level
(default 2); R, bytes a block (default 100,000,000: PROVISIONAL, not
approved). F ≥ 2, L ≥ 1, R ≥ 1, and 3 ≤ F^L ≤ 2^30. They are given to a
node when it starts (section 12); the design has them in chain state.

**Terms.** The chain's first block is 2. A *checkpoint* is a block C
with (C + 1) a multiple of F^L and C ≥ 2, once it is irreversible. A
*standing* delta is one in the set. A delta is *reserved* when it is an
input of a merge that is decided and has not taken its place. The
*size* of a delta is the length of its canonical bytes. Each standing
delta has a kind: the base, or a level k ≥ L. There is at most one
base, and it is first.

At each checkpoint C, in order of C, these steps in this order:

0. **Place.** Every decided merge whose place is ≤ C takes its place: its
   inputs leave the set and its result stands in their stead, not
   reserved, with the merge's kind (level k, or the base). In order of
   place, then of first block.
1. **Level L.** The block deltas of blocks max(2, C − F^L + 1) to C are
   merged (section 10, not `toBase`), and the result stands, level L. If
   that range is one block (only the chain's first range can be, when
   F^L = 3), the result is that block's delta unchanged: the same bytes
   and id.
2. **Upward.** For k = L + 1, L + 2, … while F^k ≤ 2^32, scanning the set
   in range order: wherever F deltas stand one after another that are
   all of level k − 1, none reserved, and the first of them begins at a
   multiple of F^k (the chain's first block counts as 0), their merge is
   decided, of level k, not `toBase`. A result decided here does not
   stand, so nothing cascades within one checkpoint.
3. **The base.** If no merge into the base is decided and not yet
   placed: let RUN be the standing deltas after the base (from the
   first standing delta if there is no base), one after another, up to
   and not including the first that is reserved. If RUN is not empty and
   2 × (the sum of the sizes of RUN) ≥ the size of the base (0 if there
   is none), the merge of the base (if any) and RUN is decided, `toBase`.
4. **The set at C** is every standing delta, in range order (reserved
   ones too; decided results that have not taken their place are not in
   it).

**Deciding** a merge reserves its inputs and fixes its place: with
B the sum of the sizes of its inputs (the base included) and
d = max(1, ceil(B ÷ R)), the place is the first checkpoint whose block
number is ≥ C + d. It is never C. The bytes of the result are not needed
before its place.

Consequences: at the first checkpoint the one level-L delta is reserved
for the first base (2 × its size ≥ 0), which takes its place at the next
checkpoint at the earliest; until then the set names that delta. The
level-k range that holds the chain's first block, and any that lost a
member to the base, never completes.

**The delta set** at a checkpoint is one IPFS directory block: dag-pb,
a UnixFS directory, as the `ipfs` service writes a folder
(`packages/user/Ipfs/FORMAT.md`; `files_format::folder_node`). One link
a standing delta, in range order:

| Member of the link | Is |
|---|---|
| `Hash` | The content id of the delta's file (section 4): CIDv1, sha2-256, codec raw (`0x55`) when the delta is at most 1,048,576 bytes, dag-pb (`0x70`) otherwise |
| `Name` | The first and last block of the delta's range as it is in the delta's header, each as eight lower-case hexadecimal digits, joined by `-` (`00000002-000000ff`) |
| `Tsize` | The bytes of every block of the delta's file: its size if it is one chunk, otherwise its size plus the bytes of every node of its tree |

Byte for byte: for each link `12`, the varint length of the link's
body, and the body `0a 24` + the 36 bytes of the content id
(`01 55 12 20` or `01 70 12 20`, then the 32 bytes of the delta id),
`12 11` + the 17 bytes of the name, `18` + `Tsize` as a varint; after
the last link `0a 02 08 01`.

The **set id** is the sha2-256 of that block.

**The tool both nodes are compared with.**
`psinoder-delta-merge DIR --fan-out F --lowest-level L --rate R --out OUT`
reads every file of `DIR` whose name ends in `.delta` as one block's
delta (its block is in its bytes), needs every block from 2 to the last
with none twice, and for each checkpoint up to the last block prints one
line:

```
checkpoint <C> set <set id> : <name> <delta id> <size> <name> <delta id> <size> ...
```

C and the sizes in decimal, the ids as lower-case hex, the names as in
the set, single spaces, the entries of the set at C in order. It writes
each merged delta to `OUT/<delta id>.delta` and each set's block to
`OUT/<C as 8 hex digits>.set`.

## 12. The merge thread, the files, joining from a set (not consensus)

**The thread.** A node has one merge thread
(`rust/node/psinode-native/src/state_delta_merger.rs`; the schedule with
its files is `state_delta_set.rs`, `Merger`). It has a read session of
its own on the database and owns every file below. No other thread of
the node waits for it or is called by it: the thread that makes blocks
shares nothing with it, and whoever serves reads the files.

| Step of its loop | |
|---|---|
| 1 | It reads the head's status row. Blocks up to the head header's `commitNum` are irreversible |
| 2 | If the next checkpoint is irreversible: the merges that take their place there are finished, the level-L merge is made, steps 0 to 4 of section 11 are done, the set's block and the state file are written. Then step 1 again |
| 3 | Otherwise a step (4 MiB of output) of the decided merge whose place comes first and that is not done. Then step 1 again: a long merge gives way to a checkpoint |
| 4 | Otherwise it sleeps 100 ms |

A block's delta is found by the block's id: the `previous` of the next
block's header in the block log, or the head's id. A node that joined by
deltas has files of blocks that are not in its block log; those are
found by their names (a block's id begins with its number).

**The parameters** F, L and R are the node's, not the chain's: the
defaults (16, 2, 100,000,000), or `PSINODE_RS_STATE_DELTA_MERGE=F,L,R`
in the node's environment. PROVISIONAL: the design reads them from
chain state, and R is not approved. A node started with other
parameters than its files were made with refuses to start. (The files
are opened and the parameters held against them before the merge
thread exists: the refusal is the start's own error, exit status 1.) A
node whose merge thread ends by itself later, on an error of a file or
of the database, stops too (`Stopping: the merge thread has stopped,
and a node does not run without it: ...`, exit status 1): without the
thread it would make no set, commit to none and remove no file.

**The files**, under `state-deltas/` beside the database:

| File | Is |
|---|---|
| `<block id, upper-case hex>.delta` | A block's delta (section 5) |
| `merged/<delta id, lower-case hex>.delta` | A merged delta or a base: its canonical bytes. Written as `merged/<first>-<last>.partial` and renamed when whole |
| `sets/<checkpoint, 8 hex digits>.set` | The directory block of the set at that checkpoint |
| `sets/<checkpoint, 8 hex digits>.state` | The schedule at that checkpoint as text (as in `merge-state.txt`, without the results made ahead): what a joiner that takes this set, and not the newest, is given to go on merging from |
| `merge-state.txt` | The schedule after the last finished checkpoint, as text: the parameters, the checkpoint, each standing delta (range, kind, id, size, `Tsize`, reserved), each decided merge (range, kind, place, bytes), and each decided merge whose result is already made. Replaced whole, after the files it names are there |

The files an attested set has replaced are removed by this thread:
delta-set-attestation.md, section 11. With no attested set nothing is
removed. Nothing is compressed.

**Through a stop at any point.** A node that starts again reads
`merge-state.txt`, removes `*.partial`, and goes on: a merge that was
under way is made again from its inputs, which are still named.

**What a node shows.** `GET /native/admin/rs/state-delta-set`: the last
finished checkpoint, its set id, the parameters, the standing deltas and
the decided merges, as JSON, read from `merge-state.txt`.

**Joining from a set.** The stream of section 5 has two more messages.
A joiner with no state sends `{"after": 1, "set": true}`, or
`{"after": 1, "set": true, "before": N}` for the newest set whose
checkpoint is below block N (the schedules kept beside the sets; a set
an attested one has replaced is there for its grace time, then removed,
and a joiner that asks for it is told so: delta-set-attestation.md,
section 11).
A joiner that stops at a trusted block asks so, with that block's
number: the headers after the set must lead to the trusted block. If
the node has such a set it answers with:

| First byte | Then |
|---|---|
| `03`, once | 4 bytes: the checkpoint. 32: the set id. 4 and that many bytes: the set's directory block. The rest: the schedule at that checkpoint as text (as in `merge-state.txt`, without the results made ahead) |
| `04`, for each delta of the set in order, for each 1 MiB of its file in order | 4 bytes: the delta's place in the set. 4: the chunk's place in the file. The rest: the chunk |
| `01`, as before | From the delta of the checkpoint's own block on |

and if it has no such set, with the block deltas from block 2 as before.

The joiner (`psinoder-delta-sync`, which asks for a set unless
`--block-deltas` is given):

1. checks that the directory block hashes to the set id, and that the
   schedule's standing deltas give that block byte for byte: every
   delta's id, size and `Tsize` are then the ones the set id names;
2. hashes each chunk as it comes, writes it to the delta's file, and
   when a file is whole builds its tree and compares the id, the size
   and `Tsize` with the set's link;
3. refuses a set whose checkpoint is not below the trusted block, if
   one is named, before it takes a chunk;
4. when every delta of the set is in its file, waits for the delta of
   the checkpoint's own block, which the stream sends next. Nothing is
   applied before it has come;
5. keeps the schedule as its own `merge-state.txt` (and the set's block
   and schedule under `sets/`), so the node that starts on the database
   goes on merging from there;
6. applies the deltas in range order in one transaction of the store
   (`state_deltas::apply_set_with_head_delta`), which must begin with no
   state: each begins after the one before, the first at block 2, the
   last ends at the checkpoint; the state after them must say its head
   is the checkpoint, with the id of its own header; the delta of the
   checkpoint's own block must be of that block alone and the one the
   header after it names, and that header must build on the state's
   head. The same publication writes what names that delta to the
   head's entry (section 6); its bytes are kept, not applied. The set
   is refused if the checkpoint is within a change of consensus (the
   light tree's record of the outgoing producers' auth services is not
   in a delta), with "delta set: the checkpoint is within a change of
   consensus: such a set cannot be joined from, an older one can", and
   nothing of it is applied. (Within a change: the state after the
   checkpoint's block has a change pending. That is every block from
   the one that announces the change through the one whose header ends
   it, since the block after that one is the one that promotes:
   `delta-set-attestation.md`, section 9, "The blocks inside a
   change".) The joiner then falls back by itself: it
   asks the same node for the newest set before that checkpoint (and
   again, if that one is within a change too), says so in its log
   ("Delta join: the delta set at block C is within a change of the
   producers and cannot be joined from: nothing of it was applied. The
   newest set before it is asked for"), and takes the block deltas from
   that older checkpoint on, through the change. A refused set leaves
   nothing behind, whatever it was refused for: the set's block, its
   kept schedule, the merge state and the files of the deltas it named
   are removed with the refusal, so that a node which fell back gives
   no joiner anything of a set it refused. A joiner that asked for a
   set from before block N refuses a set that is not below N before it
   takes anything of it ("the delta set is at block C, which is not
   below block N, where a set was asked for from before: nothing of it
   is applied"): a node that does not heed `before` would otherwise be
   asked for ever. The fallback is bounded besides: after 16 sets in
   turn that are within a change the join is given up. It fails
   otherwise only when the node has no older set (the node says "this
   node has no delta set below block N: its oldest is the one at block
   O, and it has removed none since it started. There is no older set
   to join from here"), or not the block deltas after it;
7. goes on with the block deltas after the checkpoint as in section 5.

A joiner that is stopped before step 6 is published has no state and
takes a set again from its first chunk; one stopped after it has the
checkpoint as its head, can name that block's delta, and goes on with
the block deltas.

**The mark of a join that did not finish.** The file
`<database>/join-unfinished`, at the root of the database's directory
(wherever a node keeps its deltas), is created and synced before the
first thing of a join is applied (the set, or the first group of block
deltas) and removed when the join has ended at the block before the
trusted one. Its content is one line for the operator, the trusted head
in upper-case hex or `-`; it is not read back. While it is there the
state is the word of the node it came from, not yet tied to the block
the operator trusts, and only the join opens the database:

| Who opens a database with the mark | What happens |
|---|---|
| A node without `--delta-sync-from`; replay, the snapshot tools, the check of a store, the tester on a directory; `psinoder-delta-merge --check` | Refused: `this database holds a join by deltas that did not finish: start with --delta-sync-from to continue it` |
| A node with `--delta-sync-from` and `--trusted-head` | Continues from the head it finds, by block deltas however near the trusted block is (the threshold is for a database with no mark). First the peer's block of the head's number must be the head; if not: `this database holds a join by deltas that did not finish, and it is not of the chain the options name: ...`, and nothing is applied |
| A node with `--delta-sync-from` and `--trusted-genesis` | Continues to the block that revealed the attested set, from the proof the database kept when the join began, checked again from the chain's first block as the option names it now (in an empty database beside the mark, `join-unfinished.proof-check`, removed again). A proof that does not check is refused with the same text as above |
| A join that finds the database at or past its block (it ended, and was stopped before the mark went) | Removes the mark |

A set that is refused when it is applied leaves no mark on a database
that had no state. A file and not a row: it is there before the first
transaction of the store and gone after the last, and it is no state of
the chain.

UNATTESTED: the set id is the word of the node the joiner syncs from,
and stays so until a set is attested
(`doc/consensus/delta-set-attestation.md`; `DeltaCommit` and `deltaSet`
in a header are not built). What ties the state to the chain is what
tied it before: the headers of the tail link to each other and, with a
trusted head, to a block the operator names; the state of the set's
checkpoint says its head is the block the first of those headers builds
on. Every other row of that state is as the serving node gave it: a
serving node that lies about a row is not found out by the join.

Not as the design has it: one peer, in order, over one WebSocket (not
by hash from any peer); the set is applied in one transaction, so a
joiner stopped inside it, or while it takes the set's files, begins the
set again.

**In the node.** `psinoder DATABASE --delta-sync-from ADDRESS
--trusted-head BLOCK-ID` (`rust/node/psinode/src/delta_join.rs`;
`delta-set-attestation.md`, rule L4 without its steps 1 and 2). Before
it opens its database as a node, the node brings it to the block before
the trusted one by deltas from the node at `ADDRESS` (`host:port` of
its HTTP listener, or the path of its unix socket), with the joiner
above. Then it starts as on any database: its merge thread goes on from
the schedule it was given, it connects to its peers, runs the trusted
block and those after it, and produces if it is a producer (section 6:
it names the delta of its head).

| Option | |
|---|---|
| `--delta-sync-from ADDRESS` | The node to take deltas from. It must answer this node's requests for its admin targets (section 5, "Who can fetch") |
| `--trusted-head BLOCK-ID` | Required with it: a block of the chain that the operator vouches for, 64 hexadecimal digits. No delta of that block or a later one is applied; those blocks are run |
| `--trusted-genesis BLOCK-ID` | Instead of `--trusted-head`, or with it: the id of the chain's first block. An empty database then takes only a set the producers attested, proven from that block (`delta-set-attestation.md`, section 10) |
| `--delta-sync-threshold BLOCKS` | Default 256. A database that has a state takes deltas only if its head is more than this many blocks before the block before the trusted one |
| `--delta-sync-host NAME` | The host name of `x-admin` on that node. Default: `x-admin.` and the address, or `x-admin.psibase.localhost` for a unix socket |

| The database has | The node |
|---|---|
| No state | Takes the newest set from before the trusted block, then the block deltas up to the block before the trusted one |
| A state more than the threshold before that block | Takes the block deltas after its head (no set: a merged delta is not applied to a state) |
| A state within the threshold, or at or past that block | Takes nothing and catches up by running blocks. If it is past the trusted block's number its own block of that number must be the trusted block, or it does not start |

The threshold is one level-L range of the default parameters (256
blocks): below it a connection for deltas saves little over running the
blocks, which also checks the producers' signatures; above it applying
is some hundred times faster than running (section 9). The choice is
made once, when the node starts: a node that falls behind while it runs
catches up by blocks.

1. Before anything is written the node asks the peer for the header of
   the trusted block's number (`GET /native/admin/rs/state-delta/<N-1>/next-header`).
   A peer that does not have the block, or has another block there, is
   refused: `... the node is on another chain or another fork. Nothing
   was applied`.
2. Any failure of the join stops the node before it starts, with the
   reason, exit status 1. The database holds what was applied before
   it, each group whole; nothing past the last good delta.
3. Started again with the same options, the node goes on from its
   head: every request names it, and a delta is applied only to the
   block before its own, so none is applied twice. A node that was
   stopped while it took a set has no state and takes a set again; one
   that is already at the block before the trusted one takes nothing.
4. While the join runs the node serves nothing: no HTTP listener, no
   peer.
5. A node that joined this way serves joiners in turn: the set it was
   given, the sets it makes, and the block deltas of the blocks it has
   run (it finds a block by its block log, which begins at its join).

Not built: several peers; taking a set again from where it stopped; an
older set when the newest below the trusted block is within a change of
consensus (the operator names a later block); a choice by deltas while
the node runs.

**Tests.**

| Test | Holds |
|---|---|
| `state_delta_merge.rs`, `tests` | Section 10: the vectors; the worked examples by their bytes; every grouping gives the same bytes; the merged delta is the range's; into the base it is the state as puts |
| `state_delta_set.rs`, `tests` | Section 11 with made-up sizes: the sets at the first thirteen checkpoints with F = 4, L = 1; places under a small rate; the directory block byte for byte |
| `rust/node/psinode/live/state_delta_merge_live.py` | On real nodes with F = 4, L = 1 and a small rate, under load: a producer's sets come to hold a base that moved and two levels; a peer that ran every block has the same set at every checkpoint; a node joined from the set has the producer's state, and goes on to the same sets; the producer killed while a merge's file is half written starts again and still agrees at every checkpoint; a node joins from a set made after that |
| `rust/node/psinode/tests/delta_join.rs` | The joiner a message at a time, against the messages a producer's stream gives (a producer whose sets have a base that moved): a join from the set below the trusted block and the tail, after which the node runs blocks and merges on to the producer's sets; a join stopped after each message in turn and taken up, with no state before the set and its head's delta are published; a wrong trusted block (at the set, in the tail, beyond the peer's head) and a set not below it; one byte changed in the set's block, in a chunk of the base, in a chunk of the last delta, in the delta of the set's last block, in a block delta of the tail (the database stays at the block before it); a node that ran blocks and is far behind takes the block deltas after its head, also when stopped part way, and merges on over blocks it never ran; a node on another fork is refused by the peer, and by the store if the peer sends deltas all the same |
| `rust/node/psinode/live/delta_join_live.py` (ctest `rust-node-live-delta-join`) | "In the node" on real nodes with F = 4, L = 1 under a load of transfers: a node started on an empty database with the options joins, follows by p2p, has the producer's state, merges on to its sets, and serves a joiner itself; joiners killed (SIGKILL) while the base is written, while a later delta is, with the set whole, with the set applied, and inside the tail, each started again with the same options; a node that ran every block, stopped: near the head by blocks, far behind by block deltas, also killed part way; a wrong trusted block refused with nothing written; a peer whose file of the base, and of a block delta, has one byte changed is refused, the database not past the last good delta, and joined from once the file is put right; a producer of three (CFT) that never ran joins on an empty database, the chain goes on with it when another producer stops, and as the only producer it makes blocks the others take; three, then seven producers (BFT): a node joins each by deltas under load and follows, and every node has the same set at every checkpoint it has made |
| `psinoder-delta-merge` | Not a test: section 11's tool |
| `psinoder-delta-bench --mode set` | Not a test: the time to join from a set and the tail |

## 13. Measured: merging and joining from a set

(Measured before the databases were renumbered in section 2. The
renumbering moves the `native` rows of a delta before its `service`
rows and changes no size.)

The bench chain of section 9 (blocks 2 to 335, 111.3 MB of block deltas),
release build, one thread, store sync `none`, on a machine under heavy
other load (load average over 200 during the runs): differences of less
than twice are not reliable.

**Through the merge** (`psinoder-delta-merge --report`), bytes a second
on one thread:

| Run | Merge (compare, join, copy), of input | Hash (sha256 of each 1 MiB), of output | Write, of output | All three, of input |
|---|---|---|---|---|
| F = 4, L = 1: 110 merges of 2 to 5 inputs, 421 MB in | 1,728 MB/s | 209 MB/s | 3,382 MB/s | 177 MB/s |
| F = 16, L = 1: 23 merges of up to 16 inputs, 255 MB in | 2,261 MB/s | 263 MB/s | 2,761 MB/s | 218 MB/s |
| F = 16, L = 2: one merge of 254 block deltas, 85 MB in | 176 to 304 MB/s | 253 to 378 MB/s | 3,650 MB/s | 101 to 162 MB/s |

Hashing bounds it. The merge looks at every cursor for each key, so a
merge of 254 inputs is several times slower than one of 16. Compression
is not built and not in any id; `zstd -3` (the CLI, 1.5.7, one thread,
each 1 MiB alone) on a merged delta did 394 MB/s at 2.15 to 1 on the
boot's rows (mostly service code) and 436 MB/s at 2.82 to 1 on a delta of 64 blocks of transfers.

**A level-L delta beside the sum of its block deltas:**

| Blocks | Sum of the block deltas | Merged | |
|---|---|---|---|
| Boot, 2 to 15 | 56,734,148 | 56,710,383 | 1.000 |
| 16 blocks of 1,333 transfers (240 to 255) | 2,202,803 | 2,175,898 | 0.988 |
| 64 blocks of transfers (192 to 255) | 8,881,496 | 8,768,484 | 0.987 |
| 128 blocks of transfers (128 to 255) | 16,769,159 | 16,541,458 | 0.986 |
| 16 blocks with no transaction but the block's own (32 to 47) | 14,860 | 6,356 | 0.428 |
| 2 to 255, F = 16, L = 2 | 85,142,337 | 84,456,015 | 0.992 |

The bench's transfers are between accounts that are each written once
or twice in the run, so nearly every record is of another row and
merging saves only the rows every block writes. A load that writes the
same rows again and again is not measured.

**Joining** (`psinoder-delta-bench`, the same session, two runs each):

| | Time |
|---|---|
| Every block's delta, 64 to a publication (`--mode deltas --batch 64`) | 1.16 s, 1.29 s |
| The set at block 255 with F = 16, L = 2 (one delta of 84.5 MB, each chunk hashed, its id checked, one transaction), then the 78 block deltas after it (`--mode set`) | 0.90 s, 0.92 s (the set 0.66 s) |
| The set at block 331 with F = 4, L = 1 (the base of 105.5 MB and one delta of 4.6 MB), then 2 block deltas | 0.89 s, 0.90 s |

The first row was 0.52 s when section 9 was measured, on a machine less
loaded: the figures of this table compare with each other, not with
section 9. On this chain a set saves little: the deltas are nearly all
of rows written once, so the set is as many bytes as the block deltas.
Hashing is 35% of joining from a set, the store's revision 43%.
Over the stream on real nodes (`state_delta_merge_live.py`): a set of
35.8 MB at block 147 in 7 deltas, and 3 block deltas after it, in 0.35 s.

## 14. The events databases

Owner, 2026-12-09: "together, index databases are just state their deltas
need streamed like all other state."

The databases `events1`, `events2`, `events3` (`DbId` 17, 18, 19) are
written by the index threads
(`rust/node/psinode-native/INDEX-THREADS.md`). They are state of the
chain: every node holds the same rows. `header-v2.md`, section 10, is the
rule for where index threads meet the header; this section is the part
of it that is about deltas.

1. **Numbers.** Delta database 3 is `events1`, 4 is `events2`, 5 is
   `events3`. Number 2, `events0`, is defined by the form and used by no
   block's delta.
2. **Records.** Every row an index thread wrote in the block and did not
   undo has one record, by the table of "Which record a row has", with
   *before* the row as the block before left it. That is:
   - the rows index services wrote for events that were indexed;
   - the rows added to the table of failed events;
   - the removals of erased rows of the table of failed events. They are
     removals the block makes, the same on every node, so they are
     ordinary remove records.
3. A failed event's writes were undone. They are not writes (rule 3 of
   "Which record a row has").
4. **Order.** Databases in ascending order of their numbers: `native`,
   `service`, `events1`, `events2`, `events3`. Rows of a database in key
   order. A database the block did not write has no database record. So
   a block without index work has the delta it had before this section.
5. **When.** The index threads' writes enter the block's write log after
   the join (the block thread has waited for every index thread) and
   before the delta is closed. The delta thread reads the value before
   each row from the state of the block before, as for any row.
6. **Applying.** A node that joins by deltas writes the records of 3, 4,
   5 to its events databases like the records of 0 and 1. It runs no
   index service. Its events databases are the same, byte for byte, as
   those of a node that ran every block, and as those a snapshot of the
   same block loads.
7. **Reading is not in a delta.** A row of the table of failed events
   that is erased by time and still stored is still a row: it is in the
   state until the block that removes it, and that block's delta has the
   remove record.
8. **The roots.** `StateChecksum.eventsRoots` (what producers sign for a
   snapshot) are the roots of the three databases as a whole. The id of
   a delta is over one block's changes. A node that applied deltas from
   block 2 has the same roots as every other node, and the test compares
   them. Neither value replaces the other: a root cannot be computed
   from deltas without the state before, and a delta cannot be computed
   from two roots. Nothing was removed.
9. **Merging.** A merged delta (section 10) holds the records of
   databases 3 to 5 merged by the same rules as those of 0 and 1.
10. **Database 2 (`events0`).** No block's delta has a record of it.
    A delta that has one is still a delta of the right form:
    - **Reading** takes it. The form defines the numbers 0 to 5.
    - **Merging** takes it and merges its records by the same rules as
      any database's: nothing is refused for the number. Vector: `events
      databases: events0 (2) and events3 (5) are merged as any database`
      in `vectors/state-delta-merge.json`.
    - **Applying** refuses it. A node that applies a delta to its state
      refuses the delta at the first record of database 2, of any kind
      (put, remove, part), with `state delta: database 2 (events0) is in
      the delta and is no part of the chain's state`. What it wrote for
      the records before that one is not kept: the group of deltas is
      not published. So a merged delta that holds database 2 is refused
      when a joiner applies it, not when it is made.
    Vectors: `refusedWhenApplied` in `vectors/state-deltas.json` (four
    deltas, `applied: refused`). Tests: `the_vectors` in
    `state_delta.rs` (the form is right, the record is there) and
    `a_delta_with_events0_is_refused_when_applied` in
    `rust/node/psinode-native/tests/state_deltas.rs` (each is applied to
    a store and refused; the store is as it was).

Tests: `rust/node/psinode-native/tests/index_threads.rs`,
`a_node_built_from_deltas_has_the_same_events_databases` (a producer on
index threads with failed events and removals of erased rows; a follower
that checks every header's `previousDelta`; a node built from the deltas
alone; the three compared row by row and by `eventsRoots`), and
`the_index_threads_writes_are_in_the_delta_after_the_join` (rule 5).
Live: `rust/node/psinode/live/index_requests_live.py`.
