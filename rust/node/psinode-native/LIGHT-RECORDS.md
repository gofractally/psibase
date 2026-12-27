# The node's records for a light client

A prototype in the Rust node (`psinode-rs`). The C++ node does not have it
yet; "What the C++ node must do" below is the list for it.

A relay that carries proofs of this chain to another chain needs three
things that a node did not offer to services before: the proof that a block
is irreversible (`BlockConfirm`), each change of the producers with what
proves it, and the header of the chain's first block. This adds them as
three databases a query service can read on every node, and makes the block
signatures (`blockProof`) readable the same way.

None of it is consensus. Nothing here is in a block, in a revision, in a
state checksum or in the rows of a snapshot; two nodes of one chain may
hold different rows (see "What differs between nodes").

Code: `rust/node/psinode-native/src/fork_db_light_records.rs` (the writes),
`fork_db_snapshot.rs` (a node that joins from a snapshot), `db_mode.rs` (who
may read), `db.rs` (where the rows are), `rust/psibase/src/db.rs` and
`native_tables.rs` (the numbers and the record). Tests:
`rust/node/psinode/tests/light_records.rs`,
`psinode-native/tests/database.rs`
(`the_record_databases_are_written_by_native_code_and_read_through_a_database`),
`psinode-native/tests/native_functions.rs` (`modes_and_local_checks`),
`db_mode.rs` (`open_rules_in_order`).

## Status

Built and tested at cargo level on branch `claude/rs-light-records` (Rust
node only; no live two-chain run yet). **Fixed:** the three numbers 96, 97,
98, the key encoding, the value bytes of each record as written below, the
access rule. The optional `finality` part of a `producerChange` record was added
after the first draft: a record that has it has other offsets (see "The
encoding changed"). **May still change:** the C++ node has none of this; the
offline snapshot-file loader does not write the records; whether services
that are not privileged get a way in through the `db` service.

The proof in a `producerChange` record out of a BFT set is the proof the
node already checks at the end of a change: the `auxConsensusData` the end
block E itself carried (not E+1). Consensus refuses E without it
("Missing irreversibility proof"), it must name a block C with
`E.commitNum <= C <= E`, and it must hold commits by a quorum of the old
set and `nextCommits` by a quorum of the new set over `id(C)`. Every node
that accepted E holds it. C is usually `E.commitNum`, which is below E; it
is E only when a node could not use the carried proof and holds a confirm
of E itself.

## The databases

| `DbId` | number | name in JSON | key | value |
|---|---|---|---|---|
| `BlockProof` | 4 | `blockProof` | block number | `pssz(bytes)`: the block's signature (existing; now readable) |
| `BlockConfirm` | 96 | `blockConfirm` | number of the block the confirm is of | `pssz(BlockConfirm)`, the bytes the node holds |
| `ProducerChange` | 97 | `producerChange` | number of the block that started the change | `pssz(ProducerChangeRecord)` |
| `FirstBlock` | 98 | `firstBlock` | 2 | `pssz(BlockHeader)` of block 2, without `authCode` |
| `DeltaReveal` | 99 | `deltaReveal` | the number of a block whose header has `deltaSet`; and 0, on a node that joined by an attested set: the headers of the changes of the producers it was given (the PSSZ of a list of `SignedBlock`s) | `psibase::DeltaRevealRecord`: `doc/consensus/delta-set-attestation.md`, section 10 |

96 to 99 are a new range, "node records" (`DbId::BEGIN_NODE_RECORDS` = 96,
`END_NODE_RECORDS` = 100). The existing numbers are unchanged: 0 to 5 are the
chain's databases, 64 to 68 the node-local ones.

**Keys.** In all four a key is a block number as the block log has it: four
bytes, most significant first. Block 2 is `00 00 00 02`; block 16909060 is
`01 02 03 04`. So `kvGreaterEqual` from an empty key walks a database in
order of block number, and `kvMax` gives the newest row.

**Where the rows are.** In the store's node-local tree (engine root 1),
beside `subjective` (`40`) and `nativeSubjective` (`41`): a key there is the
`DbId` byte (`60`, `61`, `62`) and then the key above. They are not in a
block's state, so they do not follow forks; a row is only written for a
block that is irreversible, so there is nothing to undo.

## Who may read and write

The rule is `check_db_access` in `db_mode.rs`, applied when a handle is
opened (`kvOpen`) and again at each use of the handle.

* **Read:** a privileged service, in RPC mode or in callback mode. The same
  rule a read of `blockLog` has. The service need not be a node-local one.
* **Refused to read:** any service inside a block (transaction mode, and
  speculative mode, which is a transaction run ahead of its block) and in
  verify mode: "service may not read this db, or must use another
  intrinsic" (the C++ node's text for `blockProof` today). A service that is not privileged cannot open any database
  itself: "service may not open databases".
* **Write:** never, in any mode, by any service: "database is written by
  the node only". `kvPut` and `kvRemove` refuse too.

This applies to all four databases. For `blockProof` the change is that a
privileged service reads it in RPC and callback modes, where it was refused,
and that a write is refused with the text above.

A service that is not privileged opens databases through the `db` service
(`packages/system/Db`), which today lets `blockLog` through for privileged
senders and the explorer and refuses every database it does not know. It
was not changed: until it is, only a privileged service reads these.

## `blockConfirm` (96)

The value is the `BlockConfirm` the node holds for the block, byte for
byte: what `bft.hpp` puts in `SignedBlock::auxConsensusData`.

```
BlockConfirm {
    blockNum:      u32
    commits:       list of ProducerConfirm { producer: AccountNumber, signature: bytes }
    nextCommits:   optional list of ProducerConfirm
    aggregate:     optional AggregateConfirm { signers: bytes, signature: bytes }
    nextAggregate: optional AggregateConfirm
}
```

`blockNum` is the key. Each entry of `commits` is one producer's signature,
with its `auth` key (not its `finality` key), of the bytes
`27 ‖ pssz(CommitMessage{block_id, producer, signer})` (`27` hex is 39, the
message type; the verify service is handed their SHA-256), where `block_id` is the id of block `blockNum` and `signer`
is that producer's `auth` claim in the set it signs for. `commits` are by
producers of the set in force for the block; `nextCommits` is present for a
block made while a change of the producers is pending (from `start` to
`end`, see below) and holds the signatures of producers of the set that
takes over. The lists are in order of producer name.

Worked example: block 6, committed by `a` (signature `a1`) and `b` (`b1`) of
the set in force and by `a` (`a2 a3`) of the next set.

```
0c 00 00 00                  the fixed part is 12 bytes long
06 00 00 00                  blockNum = 6
0c 00 00 00                  commits: 12 bytes after the start of the fixed part
36 00 00 00                  nextCommits: 54 bytes after it
                             (aggregate, nextAggregate: absent at the end, left out)
-- commits, a list of two
08 00 00 00                  entry 0: 8 bytes after the start of the list
19 00 00 00                  entry 1: 25 bytes after it
0c 00 00 00                  entry 0: fixed part 12 bytes
00 00 00 00 00 00 00 03      producer a
0c 00 00 00                  signature: 12 bytes after the start of the fixed part
a1                           the signature
0c 00 00 00                  entry 1
00 00 00 00 00 00 c0 59      producer b
0c 00 00 00
b1
-- nextCommits
01                           present
04 00 00 00                  a list of one: entry 0 is 4 bytes after the start of the list
0c 00 00 00
00 00 00 00 00 00 00 03      producer a
0c 00 00 00
a2 a3
```

**Which blocks have a row.** Only a block the node holds a confirm of that
names that block:

* a producer, or a node that is sent the commit messages, has one for each
  block a quorum committed directly (`save_commit_data`);
* a node that only receives blocks has one for each block that a later
  block carried the confirm of (a BFT block may carry the confirm of the
  block its `commitNum` names);
* a block that became irreversible because a later block was committed has
  none;
* a CFT chain has none.

A row is written when its block becomes irreversible on the node, or, if
the confirm is stored after that (a single producer commits its block before
it signs the commit), when the confirm is stored.

**Retention.** A row is dropped once its block's time is more than
`confirm-retention` before the time of the newest irreversible block. Kept
for good:

* the confirm a producer change record names (`commit` of a row of
  `producerChange` with `proofKind` 1);
* while a change of the producers is pending, every confirm from its
  `start` on (the record is not written yet).

A confirm of a block whose header the node no longer has (after
`psinode-rs-truncate-block-log`) is dropped as old. At most 64 rows go per
commit, so a node that starts with a backlog works it off over many blocks.

## `producerChange` (97)

One row for each change of the producers (or of the verify services, or of
the proof wasm configuration: anything a header announces with
`newConsensus`), the first block's included. Kept for good.

```
ProducerChangeRecord {
    start:        u32     the block whose header carries newConsensus
    commit:       u32     the block the proof says is irreversible
    end:          u32     the first block whose commitNum >= start
    startHeader:  bytes   pssz(BlockHeader) of block start, authCode absent
    commitHeader: bytes   the same of block commit
    endHeader:    bytes   the same of block end
    proofKind:    u8      0 or 1
    proof:        bytes
    finality:     optional ProducerChangeFinality    may be absent; see below
}

ProducerChangeFinality {
    blockNum:     u32             the block the confirm is of, end or later
    headers:      list of bytes   the headers of end + 1 ..= blockNum, each as above
    confirm:      bytes           the BlockConfirm of block blockNum
}
```

`start <= commit <= end`; two or all three may be one block, and then their
headers are the same bytes. Blocks `start` to `end` are made under the
outgoing set and name `sha256(pssz(JointConsensus{current: outgoing,
next: {newConsensus of start, start}}))` as their `consensusState`. Block
`end + 1` is the first under the new set alone.

* `proofKind` 0: the outgoing set is CFT. `proof` is the signature of block
  `end` by its producer, who must be a producer of the outgoing set: the
  signature, by that producer's `auth` key, of the 36 bytes
  `00 ce a8 42 ‖ id(end)` (`BlockSignatureInfo`; the verify service is
  handed their SHA-256). `commit` is `commitNum` of `end`. Nothing is
  verified where there is no key: for the first block of a chain (its
  outgoing set has no producers; `start = commit = end = 2`), and for a
  producer whose `auth` claim names no service (a chain booted without a
  block signing key). `proof` is then whatever the block's signature field
  held, normally empty.
* `proofKind` 1: the outgoing set is BFT. `proof` is a `BlockConfirm` (the
  encoding above) whose `blockNum` is `commit`: `commits` by a quorum
  (`2n/3 + 1`) of the outgoing set and `nextCommits` by a quorum of the new
  set, over the id of block `commit`, which is the id `commitHeader` gives.
  When the record is written these are the bytes of the row `commit` of
  `blockConfirm`. That row can later be replaced by a fuller confirm of
  the same block (one that arrives late with more signatures), so a
  reader must not expect the two to stay equal; each is a valid confirm
  of the block. The same holds for `finality.confirm` and the row
  `finality.blockNum`.

**A header without `authCode`.** The header is the combined one of
`doc/consensus/header-v2.md`: `trxHash` where `trxMerkleRoot` was, and
`previousDelta`, `deltaSet` and `deploymentRoot` after `authCode`. A
record holds `pssz(BlockHeader)` with `authCode` absent and every other
member as the block has it. The SHA-256 of these bytes, with the block
number written over its first four bytes (most significant first), is
the block's id.

Every block's header has `deploymentRoot`, the root of the deployment
tree (`doc/consensus/deployment-directory.md`), and it is the header's
last member. So the fixed part of every header in a record is 172 bytes
long: the 152 of the members every header has, and the places of the
five optional ones. A header without the root is refused where a
record's header is read. Example, the header of a first block (no
`newConsensus`, and a first block has no `previousDelta`), with `44` for
the bytes of the root:

```
ac 00 00 00                  the fixed part is 172 bytes long
00 × 32                      previous
02 00 00 00                  blockNum = 2
01 00 00 00                  time = 1 second
00 00 00 00 00 00 00 03      producer a
00 00 00 00                  term
02 00 00 00                  commitNum
11 × 32                      consensusState
22 × 32                      trxHash
33 × 32                      eventMerkleRoot
ac 00 00 00                  newConsensus: absent (it ends where authCode starts)
ac 00 00 00                  authCode: 172 bytes after the start of the fixed part
ad 00 00 00                  previousDelta: absent
ad 00 00 00                  deltaSet: absent
ad 00 00 00                  deploymentRoot: 173
00                           authCode, absent and not at the end: one byte
44 × 32                      deploymentRoot (to the end of the header)
```

SHA-256 of these 209 bytes is `d2 fd 92 59 95 1c b8 7d ...`; the id is
`00 00 00 02 95 1c b8 7d 6e a6 48 7b 34 5c 82 9f d8 2a bc 1a 07 82 65 5b 04
58 a1 7c 47 ae 5e 98`. A header that carries `newConsensus` has the same
fixed part; the bytes of `newConsensus` come first after it.

Every block after the first names the state delta of the block before it
(`previousDelta`): the 40 bytes of the reference come after the byte of
`authCode` and before the root, and the header is 249 bytes. The bytes
are those of `doc/consensus/vectors/block-header-v2.json` (`hashed` of
the cases `deploymentRoot-previousDelta` and `deploymentRoot-all`; the
cases without `deploymentRoot` in their name are the packing's, and no
record holds such a header). A reader that takes members by their place
in the fixed part (the first 152 bytes) reads on unchanged.

Worked example of the record, with stand-ins for the headers (`05 05 05`,
`06 06`, `07`) and the proof (`cc cc cc cc`):

```
1d 00 00 00                  the fixed part is 29 bytes long
05 00 00 00                  start = 5
06 00 00 00                  commit = 6
07 00 00 00                  end = 7
1d 00 00 00                  startHeader: 29 bytes after the start of the fixed part
20 00 00 00                  commitHeader: 32
22 00 00 00                  endHeader: 34
01                           proofKind = 1 (BlockConfirm)
23 00 00 00                  proof: 35
05 05 05                     startHeader (it ends where commitHeader starts)
06 06                        commitHeader
07                           endHeader
cc cc cc cc                  proof (to the end of the record)
```

**`finality`: optional, may be absent.** `start`, `commit`, `end` and the
proof show that the change is irreversible (both sets committed a block
that has `start` behind it). They do not show that block `end` itself is.
`finality` does, on the nodes that have it: the first `BlockConfirm` the
node held of a block at or after `end`.

* `blockNum = end`, `headers` empty: `confirm` has `commits` by a quorum of
  the outgoing set and `nextCommits` by a quorum of the new set, over
  `id(end)`. Block `end` is the last block under both sets.
* `blockNum > end`: `confirm` has `commits` by a quorum of the **new set
  alone**, over the id of block `blockNum`. `headers` are the blocks
  `end + 1` to `blockNum` in order; each names the id of the one before as
  `previous`, the first names `id(end)`, the last is the confirmed block.
  (If one of them carries `newConsensus`, a further change is pending at
  `blockNum` and `confirm` also has `nextCommits`, by that further set.)
* At most 256 headers. A node whose first confirm is further from `end`
  leaves the part out.

The part is **absent**:

* until the node holds such a confirm (the record is written when `end`
  is irreversible, and written again, once, with the part);
* for good when the new set is CFT (there are no confirms after `end`,
  and `end` itself is not committed by commit messages once the node has
  switched: a later CFT block that names `end` or later as `commitNum`,
  signed by a producer of the new set, is what shows it there, and that
  is in `blockLog` and `blockProof`);
* for good on a node that joined from a snapshot taken after `end` (it
  has neither the confirm nor the headers after `end`);
* for good if a further change ended before the node held a confirm.

Which block it names differs between nodes: a producer that saw the
commits of `end` has `end`; a node that only receives blocks has the block
whose confirm the next block with a confirm carried. The confirm it holds
is checked again against the producers of that block before it is written
(`psinode::snapshot::verify_block_confirm`: the consensus's own rule), and
the row `blockNum` of `blockConfirm` is then kept for good like the row
`commit`.

**The encoding changed with this part; read this if you parse the bytes.**
A record without the part is byte for byte what it was. A record with the
part has a fixed part of 33 bytes instead of 29: the first four bytes are
`21 00 00 00`, one more offset (of `finality`) follows the offset of
`proof`, and the four offsets of `startHeader`, `commitHeader`, `endHeader`
and `proof` are each 4 more. `proof` no longer runs to the end of the
record: it ends where `finality` starts. A reader that follows the pssz
rules (fixed-part length first, then offsets) reads both. The example
above with `finality {blockNum 9, headers [08 08, 09], confirm dd dd dd}`:

```
21 00 00 00                  the fixed part is 33 bytes long
05 00 00 00                  start = 5
06 00 00 00                  commit = 6
07 00 00 00                  end = 7
21 00 00 00                  startHeader: 33 bytes after the start of the fixed part
24 00 00 00                  commitHeader: 36
26 00 00 00                  endHeader: 38
01                           proofKind = 1
27 00 00 00                  proof: 39
2b 00 00 00                  finality: 43
05 05 05                     startHeader
06 06                        commitHeader
07                           endHeader
cc cc cc cc                  proof (it ends where finality starts)
-- ProducerChangeFinality
0c 00 00 00                  its fixed part is 12 bytes long
09 00 00 00                  blockNum = 9
0c 00 00 00                  headers: 12 bytes after the start of its fixed part
17 00 00 00                  confirm: 23
08 00 00 00                  headers, entry 0: 8 bytes after the start of the list
0a 00 00 00                  entry 1: 10
08 08                        the header of block 8
09                           the header of block 9
dd dd dd                     confirm (to the end)
```

**How a record is made.** Never copied from another node.

* On a node that executes the chain: when block `end` becomes irreversible.
  The node takes its own headers and, for the proof, the signature of
  `end`, or the confirm block `end` carried (if the node started again
  since it was sent the block: the confirm it stored for `end`, or for the
  block `end`'s `commitNum` names). It then runs the light check a
  snapshot's headers go through (`psinode::snapshot::light_verify`, the
  port of `light_verify` of `cft.hpp` and `bft.hpp`) on them, and writes the
  record only if the check passes. If it does not, an error is logged
  ("the block's light records were not written"), `light_record_errors`
  counts it, and the node goes on.
* On a node that joins from a snapshot: see the next section.

**One announcement for each change.** A header that announces
`newConsensus` while a change is pending is refused by every node, the
light validators included: "a change of consensus is pending"
(`doc/consensus/header-v2.md`, L6). A producer does not make one: while a
change is pending, a block whose state changes a verify service's code or
the proof wasm configuration announces nothing, and the first block after
the change has ended announces the difference (L5; `block_context.rs`,
`write_revision`). So each change has one announcement and one record,
and a node that joins from a snapshot is sent the headers of each change
in turn (`a_joiner_takes_a_change_announced_after_the_end_of_another`,
`psinode/tests/light_records.rs`).

## `firstBlock` (98)

One row, key `00 00 00 02`: the header of block 2 without `authCode`, as
above. There is no block 1; block 2 has `previous` zero, and its id is the
chain id (`StatusRow::chainId`). Written when block 2 becomes irreversible
on the node; on a node that joins from a snapshot, when the snapshot is
applied, after its id has been compared with the chain id of the snapshot's
state.

It is also `startHeader` of the row 2 of `producerChange`. It has a
database of its own so that a reader need not know that.

## Snapshots

**The format did not change.** A snapshot sent between peers already
begins with the headers of every producer change the receiver does not
have (`BlockHeaderMessage`: the `start`, `commit` and `end` block of each,
with the signature and the confirm), and the receiver already passes them
through the light check before it takes any row. A new node is sent block
2 first, because block 2 starts the first change. So the records are not
carried: the receiver **makes them** from those headers.

* Each header that passes is kept with the light validator
  (`LightHeaderState::records`). When the header that ends a change passes
  the light check, the record is put together from the three headers and
  the proof that header came with.
* Nothing is written until the snapshot is verified. In `apply_snapshot`,
  after the state's signatures and checksum: the id of the block 2 that
  was sent must equal the chain id of the snapshot's state ("The first
  block that came with the snapshot is not the first block of the chain"),
  and a node that would end without a first block refuses the snapshot
  ("The snapshot came without the first block of the chain"). Then the
  rows are written: `firstBlock`, each `producerChange`, and for a BFT
  change the confirm into `blockConfirm`.
* A header or confirm that was changed on the way is refused where it was
  before (no quorum, a signer that is no producer, a confirm of a block
  that was not sent, a `consensusState` that does not follow), and then
  nothing is written.

A sender is not asked for anything new, so a Rust node gets its records
from a C++ sender.

## What differs between nodes

For a change out of a BFT set, the proof is whichever valid confirm the
node was given:

* a node that was sent block `end` records the confirm `end` carried: of
  the block `end`'s `commitNum` names (or a later one up to `end`);
* a node that joined from a snapshot records the confirm the sender put on
  the header of `end`. A sender reads an old block from its block log and
  attaches the confirm it holds for that block: often the confirm of `end`
  itself, and then `commit = end`.

Both prove the same change; `commit`, `commitHeader` and `proof` differ.
A reader must take `commit` from the record and not assume it.

Whether a confirm of exactly `end`, signed by both sets, exists is not
something the consensus rules guarantee: see "Not built".

## Options

`confirm-retention` (seconds). Default 2592000 (30 days). 0: every confirm
is kept for good. On the command line (`--confirm-retention 86400`) and in
the config file (`confirm-retention = 86400`); the command line wins. An
option of `psinode-rs` only, read like the query options
(`options::thread_options`): the node keeps it when it rewrites its config
file and it is not passed to the services.

## What the C++ node must do to match

Nothing here changes what a node accepts or computes for a block.

1. `DbId`: `blockConfirm = 96`, `producerChange = 97`, `firstBlock = 98`
   (`db.hpp`, with the reflected names).
2. `checkDbAccess` / `kvOpen` / `getDbWrite`: the rule above for 4, 96, 97
   and 98.
3. Storage for the three databases outside the chain's state, written by
   native code only.
4. `ProducerChangeRecord` and `ProducerChangeFinality`
   (`nativeTables.hpp`), same members in the same order.
5. `ForkDb::commit`: for each block that becomes irreversible, write
   `firstBlock` (block 2), `blockConfirm` (if `getBlockData(id)` is a
   confirm whose `blockNum` is the block's), and, if the block ends joint
   consensus, the `producerChange` record after `light_verify`.
   `setBlockData`: write `blockConfirm` at once if the block is already
   irreversible.
6. `LightHeaderState::push` and `apply_snapshot`: make the records from the
   headers, check the first block against the chain id, write on apply.
7. Pruning by `confirm-retention`, sparing the rows `commit` and
   `finality.blockNum` of every record.
8. The `finality` part: when a `blockConfirm` row is written for a block
   at or after the `end` of the newest record that has none (and no
   further change has ended), verify the confirm as
   `verify_irreversible_signature` does and write the record again with
   the part.

## Not built

* **Snapshot files.** `psinode-rs-load-snapshot` (the port of `psibase
  load-snapshot`) verifies the same headers with its own validator and
  does not write the records: a node loaded from a file has no
  `firstBlock` row and no `producerChange` rows for the changes before the
  file's head. It would make them the way the peer transfer does, in
  `verify_headers` (`load_snapshot.rs`); the file already holds the headers
  and, for a new database, already has its first block checked against the
  chain id. Not done because no snapshot file was at hand to test with.
* **State-delta sets** are not on this base. When they are, they need the
  same: the receiver makes the records from the headers it verifies.
* **The `db` service** (`packages/system/Db`) does not let these databases
  through, so a service that is not privileged cannot read them.
* **Aggregated confirms.** A `BlockConfirm` with `aggregate` /
  `nextAggregate` (one signature for all producers, checked with the
  `finality` keys) is stored and served as it is, but the Rust node's
  light check reads only `commits` / `nextCommits`, so a change proved
  only by an aggregate gets no record here.
* **A `finality` part on every node.** See its section for where it is
  absent. Giving it to a node that joins from a snapshot would take a
  sender that also sends the headers after `end` and the confirm (a
  change between nodes, not a consensus rule); a bound on how far after
  `end` the first confirm is, or a confirm at all when the new set is
  CFT, would take a consensus rule.
* **A confirm of exactly `end` by both sets** as the proof of a BFT
  change. Producers do commit `end` with both sets when they commit it
  directly, but the rules do not require that it ever is (a later block
  may be committed instead, and from `end + 1` on only the new set
  signs), nor that any later block carries that confirm. What the rules
  do require is what the record holds: block `end` is refused without a
  confirm, by both sets, of a block from `end`'s `commitNum` to `end`.
* **`BlockDataRow`** (`nativeSubjective`, by block id), where the node
  kept confirms before, is unchanged and is still never pruned: a confirm
  is now stored there and in `blockConfirm`.
* The retention applies to block time, not to the time the node wrote the
  row; a node far behind prunes as it catches up.
* No counters of these databases in the status report.
