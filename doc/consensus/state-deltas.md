# State deltas

A block's **state delta** is the rows the block wrote in the covered
databases, with their new values. The header of every block names the
delta of the block before it, so a node that runs blocks finds a fault in
its state one block later, and a node that has no state can take it from
deltas without running any service. This file is the definition of the
first version: what the bytes are, what names them, and what a node does
with the header member. The design and its reasons are in
`doc/src/psibase/snapshots.md`, "Proposed: state deltas".

**State:** a prototype in the Rust node. The C++ node has no state deltas:
a block of one node is not a block of the other while this stands. The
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
4. A producer takes the id and size from its own delta of the block it
   builds on. Closing a block waits for nothing; the delta of block N must
   be finished when the header of block N + 1 is made.
5. A node that runs a received block makes the delta of every block it
   runs. Before it starts block N it compares the header's `previousDelta`
   with its own delta of block N − 1: the same id and the same size, or
   absent for the first block. If they differ the block is refused with

   `the state delta of block <N-1> is not the one the header of block <N> names: this node made <id> of <size> bytes, the header names <id> of <size> bytes`

   (`none` for an absent one). The design says a node that differs has a
   state fault and stops. This version refuses the block and goes on: it
   cannot tell its own fault from a producer that wrote a wrong id.
6. The status row holds the header (`StatusRow::current`, `head`), so the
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

   One function each way holds this
   (`state_delta.rs`: `number_of`, `database_of`, `is_defined`). A
   reader refuses a delta with any other number.
2. Databases are in ascending order of these numbers, so `native` comes
   before `service`. A database with no row in the delta has no database
   record.
2a. **What a block's delta holds:** the writes to `native`, `service`,
   `events1`, `events2` and `events3` (section 14). `events0` in this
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
its admin targets, as one stream; a joining database is filled by a tool
before the node is started on it.

**The stream.** A WebSocket at `/native/admin/rs/state-delta-stream`
(`rust/node/psinode/src/delta_stream.rs`).

| Who | Sends |
|---|---|
| The joiner, once | A text message `{"after": N, "id": "<hex>"}`: the last block whose state it has, and that block's id. `{"after": 1}` with no state |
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

**The joiner.** `psinode-rs-delta-sync [--trusted-head ID] [--batch N]
DATABASE ADDRESS` (`rust/node/psinode/src/delta_sync.rs`) opens the
stream at the database's head and for each message checks that it is of
the next block, that its header names its delta, and that the header
builds on the header before; then rules 1 to 5 above. It applies the
deltas in groups (64 deltas, or 8 MiB of them), each group one
transaction of the store with the move of the head, so a joiner that is
killed at any point has applied a group whole or not at all and goes on
from its head when it is run again. With `--trusted-head` it stops at
that block and fails if the stream does not reach it. The headers come
with the deltas, so a stream of another chain is found out only at its
end: the database then holds a state nobody vouched for, and the error
says so.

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

## 6. Through a restart (not consensus)

A node must be able to name the delta of its head after any stop, or it
could neither produce the next block nor check its header.

The delta thread writes a delta's file before it gives out what names
it. So a delta that a header names is in its file on every node that
made or checked that header.

| The head is | Its delta's file |
|---|---|
| A block the node executed as it was given it (live or catching up) | Is written before the head is published: the node waits for the delta thread there (`fork_db.rs`, `set_head_executed`). It would wait for the same delta when the next block starts |
| A block the node produced | May not be written when the head is published: closing a block waits for nothing. The state the block was produced on is kept in the fork database beside the head, in the same publication (keys `02 <part>` of the top root, `SharedDatabase::set_head_produced`), until the head moves again. A node that starts with a head that has no file runs the head block again on that state, from its block log, and keeps nothing of the run but the delta (`ForkDb::regenerate_head_delta`); the block id of the run must be the head's |
| The last block of a group of deltas a joiner applied | Is written before the group's state is published |

A clean stop waits for the delta thread before it goes on stopping
(`run.rs`, `StateDeltas::finish`).

Why this and not the write log in the store: a delta needs the values
before the block (for part records, and to tell a put of an equal value
from a change), so a durable log of the writes would still need the
state before the head; and with that state kept, the block log already
holds everything else. Nothing is written for it on the thread that
closes a block except three more keys in a publication it makes anyway.

What it holds against: a process that ends at any point (SIGKILL), since
the store and the files are then as the process left them. Against a
loss of power it is as good as the store's sync mode for the store; the
delta files are written without `fsync` in this version, so a node that
loses power can find the file of its head missing or short. A producer
then makes it again as above; a node whose head was not its own block
cannot, and joins again.

**After a snapshot.** A state loaded from a snapshot file has no delta
of its head and not the state before it. Not built; the node logs that
it cannot produce or check the next block. What is specified: the
snapshot carries the `StateDeltaRef` of its head's delta beside the
state (40 bytes; the node keeps it where it keeps deltas, as a
reference without bytes), so the node names it in the next header or
checks the next header against it like any other. The producers'
signatures on a snapshot do not cover that reference; the header of the
next block, which they sign, does, and a node that only checks is no
worse off for taking it from the snapshot. It needs a member in the
snapshot file, which both nodes read.

## 7. Limits of this version

| | |
|---|---|
| Confirmation of a delta set by producers (`DeltaCommit`, `deltaSet` in a header), pruning of replaced files and of blocks | Not built |
| Transaction delta size, recorded and charged | Not built |
| Compression of stored and sent deltas | None |
| A delta of a block that a fork replaced | Its file stays |
| The largest block delta | Not limited. The delta thread holds a block's rows in memory; a delta is one message of the stream |
| A node whose state came from a snapshot file | Cannot name the delta of its head (section 6) |
| A delta file lost to a loss of power | Section 6 |
| Light validation of the headers a joiner is given | Not built |
| A chain made by a tester (`psitest`) or run by a tool without the delta service | Its headers carry what they are given; no delta is made or checked |

## 8. Tests

| Test | Holds |
|---|---|
| `rust/node/psinode-native/src/state_delta.rs`, `tests::the_vectors` | `vectors/state-deltas.json`: for each case the changes, the canonical bytes, the kinds of the records, the size, the id, the content id; and that applying the bytes to the rows before gives the rows after |
| the same file, `the_id_is_the_content_id_the_ipfs_tools_compute` | section 4 against the `ipfs` service's vectors |
| `rust/node/psinode-native/tests/state_deltas.rs` | sections 1 and 5 on real blocks: a producer, a validating node, a node that joins |
| `rust/node/psinode/live/state_deltas_live.py` | On real nodes: a producer serves every delta; a peer that runs every block agrees with every header; for a reader of the stream that reads nothing the node reads 10 deltas or fewer (`GET /native/admin/rs/state-delta-streams`) and its thread ends when it leaves; the joiner, killed three times part way and run again, ends with the producer's state, then runs blocks as a peer |
| `rust/node/psinode/live/state_deltas_restart_live.py` | Section 6 on real nodes, with the delta thread made late: a producer killed just after a block, and while transactions come in, makes its head's delta again and goes on producing, and a peer accepts its blocks; a peer killed just after a block has the file; a producer stopped cleanly has the file |
| `rust/node/psinode/src/bin/psinode-rs-delta-bench.rs` | Not a test: the time to reach a chain's head by running every block and by applying every delta |

The tests of merging, of the delta set and of joining from one are in section 12.

## 9. Measured

One chain, one machine (shared with other work: load average 9 to 34
during the runs; a repeat of the same run differed by up to 1.7 times),
release build, `psinode-rs-delta-bench`, one thread on both sides, a new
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
`psinode-rs-delta-merge DIR --fan-out F --lowest-level L --rate R --out OUT`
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
parameters than its files were made with refuses to start.

**The files**, under `state-deltas/` beside the database:

| File | Is |
|---|---|
| `<block id, upper-case hex>.delta` | A block's delta (section 5) |
| `merged/<delta id, lower-case hex>.delta` | A merged delta or a base: its canonical bytes. Written as `merged/<first>-<last>.partial` and renamed when whole |
| `sets/<checkpoint, 8 hex digits>.set` | The directory block of the set at that checkpoint |
| `merge-state.txt` | The schedule after the last finished checkpoint, as text: the parameters, the checkpoint, each standing delta (range, kind, id, size, `Tsize`, reserved), each decided merge (range, kind, place, bytes), and each decided merge whose result is already made. Replaced whole, after the files it names are there |

Nothing is removed yet: not a replaced delta, not a block's delta (the
design removes them after the set that no longer names them is
attested). Nothing is compressed.

**Through a stop at any point.** A node that starts again reads
`merge-state.txt`, removes `*.partial`, and goes on: a merge that was
under way is made again from its inputs, which are still named.

**What a node shows.** `GET /native/admin/rs/state-delta-set`: the last
finished checkpoint, its set id, the parameters, the standing deltas and
the decided merges, as JSON, read from `merge-state.txt`.

**Joining from a set.** The stream of section 5 has two more messages.
A joiner with no state sends `{"after": 1, "set": true}`. If the node
has finished a checkpoint it answers with:

| First byte | Then |
|---|---|
| `03`, once | 4 bytes: the checkpoint. 32: the set id. 4 and that many bytes: the set's directory block. The rest: the schedule at that checkpoint as text (as in `merge-state.txt`, without the results made ahead) |
| `04`, for each delta of the set in order, for each 1 MiB of its file in order | 4 bytes: the delta's place in the set. 4: the chunk's place in the file. The rest: the chunk |
| `01`, as before | From the delta of the checkpoint's own block on |

and if it has no set, with the block deltas from block 2 as before.

The joiner (`psinode-rs-delta-sync`, which asks for a set unless
`--block-deltas` is given):

1. checks that the directory block hashes to the set id, and that the
   schedule's standing deltas give that block byte for byte: every
   delta's id, size and `Tsize` are then the ones the set id names;
2. hashes each chunk as it comes, writes it to the delta's file, and
   when a file is whole builds its tree and compares the id, the size
   and `Tsize` with the set's link;
3. applies the deltas in range order in one transaction of the store
   (`state_deltas::apply_set`), which must begin with no state: each
   begins after the one before, the first at block 2, the last ends at
   the checkpoint; the state after them must say its head is the
   checkpoint, with the id of its own header; it is refused if the
   checkpoint is within a change of consensus (the light tree's record
   of the outgoing producers' auth services is not in a delta: not
   built);
4. keeps the schedule as its own `merge-state.txt`, so the node that
   starts on the database goes on merging from there;
5. takes the delta of the checkpoint's own block, checks it against the
   header after it and that header against its head, and keeps it
   without applying it (the node must name it when it runs the next
   block);
6. goes on with the block deltas after the checkpoint as in section 5.

UNATTESTED: the set id is the word of the node the joiner syncs from.
`DeltaCommit` and `deltaSet` in a header are not built. What ties the
state to the chain is what tied it before: the headers of the tail link
to each other and, with `--trusted-head`, to a block the operator names.

Not as the design has it: one peer, in order, over one WebSocket (not
by hash from any peer); the base is applied in one transaction, so a
joiner stopped inside it begins again; a joiner that stops after the
set is applied and before the checkpoint block's own delta is kept has
a head whose delta it cannot name if no block follows.

**Tests.**

| Test | Holds |
|---|---|
| `state_delta_merge.rs`, `tests` | Section 10: the vectors; the worked examples by their bytes; every grouping gives the same bytes; the merged delta is the range's; into the base it is the state as puts |
| `state_delta_set.rs`, `tests` | Section 11 with made-up sizes: the sets at the first thirteen checkpoints with F = 4, L = 1; places under a small rate; the directory block byte for byte |
| `rust/node/psinode/live/state_delta_merge_live.py` | On real nodes with F = 4, L = 1 and a small rate, under load: a producer's sets come to hold a base that moved and two levels; a peer that ran every block has the same set at every checkpoint; a node joined from the set has the producer's state, and goes on to the same sets; the producer killed while a merge's file is half written starts again and still agrees at every checkpoint; a node joins from a set made after that |
| `psinode-rs-delta-merge` | Not a test: section 11's tool |
| `psinode-rs-delta-bench --mode set` | Not a test: the time to join from a set and the tail |

## 13. Measured: merging and joining from a set

(Measured before the databases were renumbered in section 2. The
renumbering moves the `native` rows of a delta before its `service`
rows and changes no size.)

The bench chain of section 9 (blocks 2 to 335, 111.3 MB of block deltas),
release build, one thread, store sync `none`, on a machine under heavy
other load (load average over 200 during the runs): differences of less
than twice are not reliable.

**Through the merge** (`psinode-rs-delta-merge --report`), bytes a second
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

**Joining** (`psinode-rs-delta-bench`, the same session, two runs each):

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
   - the rows the root service wrote in `endBlock`;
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

Tests: `rust/node/psinode-native/tests/index_threads.rs`,
`a_node_built_from_deltas_has_the_same_events_databases` (a producer on
index threads with failed events and removals of erased rows; a follower
that checks every header's `previousDelta`; a node built from the deltas
alone; the three compared row by row and by `eventsRoots`), and
`the_index_threads_writes_are_in_the_delta_after_the_join` (rule 5).
Live: `rust/node/psinode/live/index_requests_live.py`.
