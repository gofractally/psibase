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
vectors are `vectors/state-deltas.json`.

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

1. **Covered databases:** `service` (0) and `native` (2). Not `writeOnly`
   (the history index is each node's own), not the block log and its
   proofs, not the node-local databases. (The design also covers the state
   of index threads; no node has an index thread whose state is part of
   consensus.)
2. Databases are in ascending order of their numbers. A database with no
   row in the delta has no database record.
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
service stores a file (`packages/user/Ipfs/FORMAT.md`): chunks of
1,048,576 bytes (the last may be shorter), raw leaves, a balanced dag-pb
UnixFS tree of at most 174 links a node, CIDv1, sha2-256. Nothing is
compressed before it is hashed.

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
5. Each delta is applied in one transaction of the store together with
   the move of the head. The status row is a row of the delta, so the
   state itself records its last block: a delta is applied whole or not at
   all, and by rule 2 never twice.
6. The delta of the last block cannot be checked (no header names it
   yet). The node stops one block short and runs blocks from there.

Not in this version: light validation of the headers. The caller of the
join must know that the headers are of the chain (their hashes link back
from a block it trusts).

### How a node gets them (not consensus)

In this version a node serves its deltas over its own HTTP listener, to
whoever may use its admin targets, and a joining database is filled by a
tool before the node is started on it:

| | |
|---|---|
| `GET /native/admin/rs/state-delta/<N>` | The canonical bytes of the delta of block N of the node's chain. 404 if the node does not have it |
| `GET /native/admin/rs/state-delta/<N>/next-header` | The header of block N + 1 (PSSZ, without `authCode`). 404 if there is no such block yet |
| `GET /native/admin/rs/state-delta/<N>/block` | Block N as the node's block log has it (PSSZ `Block`), for measuring a delta against its block |
| `psinode-rs-delta-sync [--trusted-head ID] DATABASE ADDRESS` | Fetches the headers from the block after the database's head, checks that each builds on the one before (and, with `--trusted-head`, stops at that block and fails if the chain does not reach it), then fetches and applies each delta as above. Run again, it goes on from where the database is |

A node finds a block by its number in its block log, so a node that
itself joined by deltas serves only the blocks it has run since. Deltas
are files (`state-deltas/<block id>.delta` in the database's directory),
so any file host could serve them; nothing here does.

## 6. Limits of this version

| | |
|---|---|
| Merged deltas, the base, confirmation by producers, pruning | Not built |
| Transaction delta size, recorded and charged | Not built |
| Compression of stored and sent deltas | None |
| A delta of a block that a fork replaced | Its file stays |
| The largest block delta | Not limited. The delta thread holds a block's rows in memory |
| A node whose head has no delta file (stopped before the file was written, or its state came from a snapshot file) | Cannot name the delta of its head, so it neither produces the next block nor accepts one. It joins again |
| A chain made by a tester (`psitest`) or run by a tool without the delta service | Its headers carry what they are given; no delta is made or checked |

## 7. Tests

| Test | Holds |
|---|---|
| `rust/node/psinode-native/src/state_delta.rs`, `tests::the_vectors` | `vectors/state-deltas.json`: for each case the changes, the canonical bytes, the kinds of the records, the size, the id, the content id; and that applying the bytes to the rows before gives the rows after |
| the same file, `the_id_is_the_content_id_the_ipfs_tools_compute` | section 4 against the `ipfs` service's vectors |
| `rust/node/psinode-native/tests/state_deltas.rs` | sections 1 and 5 on real blocks: a producer, a validating node, a node that joins |
