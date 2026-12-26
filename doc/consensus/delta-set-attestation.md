# Producers certifying the state: attesting a delta set

Status: DECIDED by the owner, 2026-12-09 (section 8: "yes on 1 through 6,
we will have the c++ work after you work out the kinks in rust"). What is
built is what section 1 and section 7 say is built; the Rust node is built
first and the C++ node follows. It gathers what is already written
(`doc/consensus/state-deltas.md` in this repository; the book's page
"State deltas", sections "The delta set", "Attesting", "Joining", and its
decisions PB-N-O2, O5, O12, O44, O45, O46) and fills in what those leave
open, for two aims: a light client stays light, and a slow or absent
producer delays nothing but the certificate.

"Snapshot" here is the **delta set**: the base and the merged deltas up to
a checkpoint. There is no other snapshot format in this design.

## 1. What exists

| Piece | Where written | Built (Rust node, `claude/rs-index-v2`) |
|---|---|---|
| Each header names the delta of the block before it (`previousDelta`: id, size) | state-deltas.md 1 | Yes |
| Canonical delta bytes, IPFS file id, 1 MiB chunks | state-deltas.md 2 to 4 | Yes |
| Merging on a schedule every node derives from the chain: fan-out F, lowest level L, rate R; checkpoint = last block of a level-L range (every F^L blocks; 512 at the default F = 8, L = 3, the owner's choice of 2026-12-14) once irreversible; the base moves when what follows reaches half of it; a merge's result takes its place at a checkpoint fixed when the merge is decided | state-deltas.md 10, 11 | Yes; F, L, R are node settings, not chain state |
| The delta set: one IPFS directory block naming every delta up to the checkpoint; set id = its sha256 | book, "The delta set" | Yes; the schedule of decided merges travels beside the set, not in it as `pending` |
| Joining from a set, then the block deltas after it, then running blocks | state-deltas.md 12 | Yes: by the node itself (`--delta-sync-from`, `--trusted-head`; step 1 of section 7, state-deltas.md 12, "In the node") and by the tool `psinode-rs-delta-sync`, from ONE peer's admin stream, before the node starts. Unattested: the set id is that peer's word |
| A state loaded from a set carries the reference of its head's delta | state-deltas.md 6a | Yes |
| Commit, then reveal: `DeltaCommit`, `deltaSet` in a header, two thirds | book, "Attesting" (decided: PB-N-O5, O12) | Yes, on the Rust node (branch `claude/rs-sync`): section 9 says exactly what, and where it differs from section 3 |
| Light validation of the headers a joiner is given | book, "Joining" | No |
| Fetching chunks by hash from any peer; the table of chunk hashes | book, "Where it is kept" | No |
| Removing replaced deltas and blocks behind the base | book, "What a node keeps" | No |

Decided before and kept here: two thirds of the producers; a producer
commits to its set id before any id is shown; a joiner learns the id from
headers alone; closing a block waits for nothing; one merge thread.

## 2. The design in one page

1. Every node that merges reaches, at its own pace, the same set id for
   checkpoint C. It needs nothing from another node to do so.
2. A producer that has finished C signs a **commit**: the hash of (set id,
   its name, C). It tells nobody the id.
3. The leader puts the commits it holds in its block. They are also rows
   of `native`, so counting them never reads old blocks.
4. When two thirds of the producers have commits for C in the chain, any
   producer that holds the id gives it to the leader, who puts
   `deltaSet = {through: C, id}` in a header. The block is valid only if
   the id matches the commits of two thirds. Every node checks that by
   hashing; none needs to have merged.
5. When that block is final, the set is **attested**: 36 bytes in one
   final header name every byte of the state at C.
6. A joiner trusts one block (the first block, or one the operator names),
   follows the headers that change the producers, checks the finality of
   the newest header that carries `deltaSet`, and from there checks
   everything it fetches by hash. No peer is trusted and no service runs.

Only two things wait for an attested set: removing what a merge replaced,
and removing blocks behind the base. Block production, validation and
merging never wait for it.

## 3. Messages and members

```
struct DeltaCommit {            // in a block; a row of native
    producer: AccountNumber,
    through:  BlockNum,         // the checkpoint
    commit:   Checksum256,      // sha256(set id ++ producer ++ through LE)
    proof:    bytes,            // the producer's signature over the three
}
struct DeltaSetRef { through: BlockNum, id: Checksum256 }   // header member deltaSet
struct DeltaReveal { through: BlockNum, id: Checksum256 }   // between producers, unsigned
```

| Rule | Specification |
|---|---|
| C1. Signing key | The producer's block-signing key as the state has it at the block that includes the commit. The commit carries no claim (DECIDED 2026-12-09, a change from the book's struct: the key is in state, and 100 bytes a commit are saved) |
| C2. In a block | A list `deltaCommits`, a last optional member of the block beside `failedEvents`, covered by the block's hash the way that member is. A commit is valid in a block when: its checkpoint C is irreversible in that block's chain; no set with `through >= C` has been revealed; the producer is a producer of that block (either set during a change); the signature verifies; no commit of that producer for C is already in the chain |
| C3. As state | Each accepted commit is a row of `native` keyed by (through, producer). The rows of every checkpoint at or below C are removed by the block that reveals C. So the rows are bounded by producers x outstanding checkpoints, and they travel in deltas like any state |
| C4. No deadline | A commit for C may come in any later block until C2 closes it. A producer commits to each checkpoint it finishes, in order |
| C5. Reveal | `deltaSet`, a last optional member of the header. Valid when, counting the rows of C3 for `through`: the commits that equal sha256(id ++ producer ++ through) are from more than two thirds of the producers of the revealing block, `n * 2 / 3 + 1` of `n` (5 of 7, 3 of 4, 3 of 3, 2 of 2, 1 of 1; of EACH set during a producer change). "Two thirds" in this document means that number, and `through` is greater than the last revealed checkpoint |
| C6. Which checkpoint | The leader reveals the newest checkpoint for which it holds an id that satisfies C5. Revealing C closes every checkpoint at or below C |
| C7. Who gives the id | A leader that committed has it. Otherwise any producer sends `DeltaReveal`; it needs no signature because the leader checks it against the rows by hashing before using it |
| C8. Attested | When the block that reveals is final |
| C9. A checkpoint inside a producer change (answers PB-N-O45; DECIDED 2026-12-09) | A level-L boundary block at which a producer change is pending is not a checkpoint for attesting: no commit for it is valid. The next boundary is. Every node sees this in the chain. "Pending at a block" is said of the state after it, so the block whose header ends the change is inside it too (section 9) |
| C10. Sizes | A commit is about 110 bytes: 7 producers cost under 1 kB a checkpoint. A reveal is 36 bytes in one header. A block takes at most one commit a producer a checkpoint by C2 |

## 4. Tolerance of delay

| What is late or missing | What happens | What it costs |
|---|---|---|
| A producer merges slowly (a large merge, a busy disk) | It commits when it finishes (C4). The others' commits are already rows | The certificate comes later |
| A third or more are slow at C, and faster ones are already at C + 1 | Fast producers have committed to C and to C + 1. Whichever checkpoint first has two thirds is revealed; a later one closes the earlier (C6). A producer never needs to go back: each set holds everything before it | None beyond the wait |
| One producer of two or three is away | Two thirds of two is two and of three is three: no set is revealed while it is away, on any node. Blocks go on (CFT needs a majority). Attesting begins again at the first checkpoint the returned producer commits to; the checkpoints between are never attested | A longer tail to keep and to fetch; nothing is pruned meanwhile |
| No id ever reaches two thirds for C (a fault, or a base rewrite few finished) | Nothing is revealed for C. C + 1 takes its place. A leader that holds an id which fewer than two thirds of the PRESENT commits match, while two thirds have committed, reports a state fault | A longer tail to keep and to fetch |
| A producer was offline for days | It need not merge the history. It fetches the attested set as a joiner does (section 5), takes up the schedule from the set's `pending` entry, and commits to the checkpoints after | Nothing of the others |
| The leader leaves out commits or the reveal | The next leader includes them. Nothing wrong can be attested by omission | One turn |
| The reveal's block is not yet final | The set is not yet attested; nothing is pruned | Disk |
| Attesting stops altogether | The chain runs. Nodes keep every delta since the last attested set. A joiner uses that set and a longer tail of block deltas, each still named by a header | Disk, and a joiner's fetch |
| A new producer is elected | It counts from the block it becomes a producer (C2, C5). Commits for an open checkpoint by a producer that has left no longer count | Possibly one checkpoint skipped |

The merge schedule itself carries the other half of the tolerance: when a
merge is decided, the checkpoint at which its result takes its place is
fixed far enough ahead for the required rate R, so the set at C never
names a file that an honest machine at rate R could not have finished.

## 5. What a light client holds, and how a node joins

A light client holds: one trusted block id; the headers that change the
producers, each with its proof of finality; and the newest final header
that carries `deltaSet`. It never reads a block body, a commit or a delta.
It trusts `deltaSet` exactly as it trusts any header member of a final
block: two thirds of the producers refused to sign unless C5 held.

| Step of a joining node | Checked against |
|---|---|
| 1. Headers that change the producers, from the trusted block | Each one's proof of finality, by the producers before it |
| 2. A header with `deltaSet`, and its proof of finality | The producers of step 1. A peer may offer an older one than the newest: it is still true, and costs a longer tail, not trust |
| 3. The set's one block | sha256 = the id in that header |
| 4. Each delta's link nodes, then chunks, from any peers, in any order | Each by the hash in the link that names it. A wrong chunk names the peer that sent it and spoils nothing else |
| 5. Apply the base, then each merged delta in order | The state then says its head is C with the id the headers give |
| 6. Headers from C to the head, and the block deltas of that tail | Headers link by `previous` to a final header; each delta is the one the next header names |
| 7. The head block itself | Run, not applied: no header names its delta yet |

| Rule | Specification |
|---|---|
| L1. The proof kept (DECIDED 2026-12-09) | A node keeps the proof of finality of every block that reveals a set, as it does for a block that ends a producer change (gofractally/psibase#2469), and serves it with the header. Without it step 2 cannot be answered for a block that is no longer near the head |
| L2. Finding the reveal | The serving peer names the block. A lying peer can only offer an older true one or fail the check |
| L3. A full node that is not a producer | Need not merge. It may fetch each attested set's files instead of making them, and serve them |
| L4. In the node, not a tool | A node started on an empty database with peers and a trusted block does steps 1 to 7 itself and then runs blocks. The tool remains for filling a database offline |

## 6. Against a dishonest third

| Attempt | Result |
|---|---|
| Attest a wrong id | Needs commits of two thirds that match it; fewer than a third are dishonest |
| Commit without merging, then copy the id | The id is not shown until two thirds have committed (C5); a commit made of anything else does not match and is signed evidence |
| Two producers share an id in private | Cannot be prevented; one of them merged |
| A leader reveals an id that does not match | The block is invalid for every node, by hashing |
| A peer serves a wrong file | Fails its hash at one chunk |
| A peer serves an old attested set | True state of an older block; the joiner applies a longer tail |

## 7. Order of building

| Step | Consensus change | Depends on |
|---|---|---|
| 1. Joining in the node from peers, unattested, tied to a block the operator names (L4 without steps 1 and 2) | No | BUILT (branch `claude/rs-sync`), from one peer, over that peer's admin listener: state-deltas.md 12, "In the node" |
| 2. F, L, R as chain state; the `pending` entry inside the set | Yes (state) | Owner: PB-N-O46. NOT BUILT, and step 3 was built so that it does not need it (section 9, "What consensus does not read") |
| 3. `DeltaCommit` rows and block member, `deltaSet` in the header, the reveal (section 3) | Yes (block and header format) | BUILT on the Rust node (section 9). The C++ node and the services follow |
| 4. Light validation of headers and the kept proof (L1) | No | BUILT on the Rust node (section 10): `--trusted-genesis` |
| 5. Chunk table, fetch by hash from several peers | No | |
| 6. Removing replaced deltas and blocks behind the base | No | The delta files: BUILT on the Rust node (section 11). The blocks of the block log: NOT BUILT, the owner's decision (section 11, "Not built") |
| 7. Compression of each chunk as stored and sent | No | |

## 8. Decided by the owner, 2026-12-09

All six were put to the owner and answered "yes on 1 through 6, we will
have the c++ work after you work out the kinks in rust".

1. C1: commits carry no claim; the key is the one in state.
2. C3: commits are rows of `native` as well as a block member.
3. C6: the newest checkpoint with two thirds is revealed, and closes the older ones.
4. C9: a boundary inside a producer change is skipped.
5. L1: the proof of finality of a revealing block is kept and served.
6. Step 3 is built now on the Rust node alone; the C++ node follows when the Rust node has it working.

## 9. As built on the Rust node

Step 3 of section 7. Code: `rust/psibase/src/block.rs`, `block_id.rs`,
`block_store.rs`, `native_tables.rs` (the forms);
`rust/node/psinode-native/src/delta_attest.rs` (the rules);
`block_context.rs` (`apply_delta_attest`, in `start`) and `fork_db.rs`
(signatures, the held commits); `rust/node/psinode/src/delta_attest.rs`
(the producer); `psinode-net` messages 48 and 49. Vectors:
`vectors/delta-attest.json`. New form only: there is no reader of
another form and no switch.

### What consensus does not read

F, L and R are node settings (`PSINODE_RS_STATE_DELTA_MERGE`), not
chain state. So no rule of a block asks whether a block is a
checkpoint: a commit may name any irreversible block. An honest
producer commits only to the checkpoints its merge thread finishes; a
commit to another block is a row that no honest producer matches, and
C2's bound (below) keeps such rows few. Nodes that run with different
F, L, R never agree on a set id, so nothing is attested, and no node
refuses a block for it. Every node of a network must be given the same
three numbers; the tests give them alike. Step 2 would put them in the
state; nothing here waits for it.

### The forms

| What | Bytes |
|---|---|
| `DeltaSetRef` | `through` le32, `id` 32 bytes: 36 bytes, fixed (the definition will not change) |
| `DeltaCommit` | PSSZ of `{producer: AccountNumber, through: u32, commit: Checksum256, proof: bytes}` |
| `commit` | sha256 of 44 bytes: the set id (32), the producer's number le64, `through` le32 |
| What `proof` signs | 60 bytes: the 16 bytes `psibase.dcommit` and one zero byte, the producer's number le64, `through` le32, `commit`. The verify service of the producer's claim is given the sha256 of these, as it is for a block's signature. A claim that names no service has the empty proof |
| `BlockHeader.deltaSet` | The last optional member, after `previousDelta`: the fourth place after the fixed members. Absent, the header has the bytes it had. Present with `previousDelta` absent, `previousDelta` is a place that holds the byte `00` (PSSZ). The block id covers it (`header_without_auth_code` keeps every place after `authCode`) |
| `Block.deltaCommits` | The last optional member, after `failedEvents`: `optional<vector<DeltaCommit>>`. Present exactly when the block includes a commit; an empty list is refused |
| The tree under `trxHash` (`block-sections.md`, section 2) | The last leaf, after those of the transactions and, where there is one, of the record of failed events: `SHA-256( 03 ‖ P )`, where P is the PSSZ of the list of commits. A block without commits has no such leaf. So `trxHash` covers the commits, and a block without its proofs is still held to them |
| Message 48, `DeltaCommitMessage` | `{commit: DeltaCommit}`, unsigned as a message, in a routing envelope to each producer |
| Message 49, `DeltaRevealMessage` | `{through: u32, id: Checksum256}`, unsigned (C7), the same way |

**The stored block row** (the block log, `BlockPartsMessage` 47;
replaces S8 of `header-v2.md` section 10):

```
01  le32(n) header  proofHash
part: transactions   part: subjectiveData   part: proofs
[ part: failedEvents  [ part: deltaCommits ] ]
```

1. A row ends after the proofs part, after the failed events part, or
   after the commits part. Nothing follows the last part.
2. The failed events part is `01 le32(n) bytes` (the record) or, only
   when the commits part follows, `00` (the block has no record). A row
   that ends with that `00` is refused.
3. The commits part is `01 le32(n) bytes`, and `bytes` is exactly the
   PSSZ of a `vector<DeltaCommit>` that has at least one commit. Any
   other first byte there is refused. **The part is present only with
   at least one commit**: a block without commits has no commits part
   (the row ends before it), and a part that holds a list of no
   entries is refused, in each form such a list can be written:

   | The part | What it is | |
   |---|---|---|
   | `01 00000000` (n = 0, no bytes) | the packing of the empty list | refused: "its part of commits to delta sets is an empty list" |
   | `01 04000000 00000000` (four bytes, a table of offsets of length 0) | a list with bytes but no entries; not what packing writes | refused: "its part of commits to delta sets is not a list of commits" |
   | `01 le32(n)` with 1 to 3 bytes | too short for a table | refused, the same |
   | a table whose length is not a multiple of four, or longer than the bytes; an offset that does not point at a commit; a commit that is not exactly its packing (a place after `proof`: `notExact` of `vectors/delta-attest.json`); bytes after the last commit | not the packing of a list of commits | refused, the same |

   The test the Rust node applies (`from_stored`,
   `rust/psibase/src/block_store.rs`): the bytes are read as a
   `vector<DeltaCommit>` and must be exactly what packing that list
   gives (L3 of `header-v2.md`); then the list must have an entry. So
   the first four bytes are the length of the table of offsets, a
   multiple of four and at least four, each offset points at one commit
   packed with exactly its members, in order and without gaps, and
   nothing follows the last.

   The `Db` service's reader of a stored row (`readStoredRow`,
   `packages/system/Db/include/services/system/BlockLogRow.hpp`)
   applies the same test: the bytes are validated and read as a
   `vector<DeltaCommit>`, must be exactly what packing that list gives,
   and the list must have an entry. The two readers are one test: both
   refuse every row of the table, and there is no input on which they
   differ. Each `stored` of `notExact` in `vectors/delta-attest.json`
   is refused by both (`packages/system/Db/test/StoredRowVectors.hpp`
   holds such rows for the service's test).
4. Neither part is compressed, and the row without proofs keeps both.

**The rows of `native`** (written by the node when it applies a block,
never by a service, neither put nor removed; they travel in state deltas
and snapshots like any row of `native`):

| Table | Key | Value |
|---|---|---|
| 25, a commit | `00 19`, `00`, `through` 4 bytes big-endian, the producer's number 8 bytes big-endian: 15 bytes | `DeltaCommitRow {producer, through, commit}`: 44 bytes, fixed. The proof is in the block, not in the row |
| 26, one row | `00 1a`, `00` | `DeltaAttestRow {revealed: optional<DeltaSetRef>, revealedAt: u32, attested: optional<DeltaSetRef>, attestedAt: u32, changes: vector<{first: u32, last: u32}>}` |

**A service neither puts nor removes them.** A service that holds a
write handle to `native` (a privileged service, in a transaction) and

- puts a row of table 25 or 26, whatever the value, whether or not the
  row is there, or
- removes a row of table 25 or 26 that is there,

is refused: the call fails, as a put to a table `native` does not have
fails (`Unrecognized key in nativeConstrained`; the text is not
consensus), so the transaction fails and no row changes. The removal of
a key that has no row is nothing, as in every table. The rule is one for
all of `native`: the tables a service writes are 1 (status), 2 (code),
3 (code by hash), 5 and 6 (the wasm configurations), 7 (the
configuration), 8 (notify), 12 (scheduled snapshots) and 24 (the index
threads' settings); a put to any other table was always refused, and a
removal of a row of any other table is refused with it. Before this the
removal looked at the code tables only (`verifyRemoveConstrained`), so
such a service could remove a commit row or the row of table 26, and
the nodes would have followed it. Vectors: `serviceWrites` of
`vectors/delta-attest-rules.json`; test:
`psinode-native/tests/native_functions.rs`.

### The rules, as a block is applied

Before the block's first transaction, in this order
(`BlockContext::start`). "The block's irreversible block" is its
`commitNum` as a node sets it when it starts the block: the header's
`commitNum`, and with one producer the block before.

| Step | Rule |
|---|---|
| 1. C8 | If a set is revealed, is not the attested one, and `revealedAt` is at or below the block's irreversible block: it is the attested one (`attested`, `attestedAt`). So the state of a block names the newest set attested in its chain, at most one block late, and every node agrees on it |
| 2. C9 | If the state before the block has a change of the producers pending (`consensus.next`, before this block promotes it), the block before is added to `changes` (ranges of blocks). The first block of a chain leaves one pending, so the blocks until the first producers take over are in it. **The block whose header ends the change is inside it**: see below |
| 3. C2, each commit in order | Refused unless: `through` is at or below the block's irreversible block; no set with a checkpoint at or after `through` has been revealed; `through` is in no range of `changes`; the producer is one of the block's (the current set, or the next during a change, after this block's promotion); the state has no commit of that producer for `through`; the block has no earlier commit of that producer; the signature verifies with the producer's key (C1: in the set the block is made under, else in the next), in the auth revision of the block before. Then the row is written. A producer that has 16 rows loses the one with the lowest `through` |
| 4. C5, `deltaSet` | Refused unless: `through` is above the set revealed last; and for the current producers, and for the next ones too during a change, the commits for `through` that are the hash of `id` with their producer are those of `n * 2 / 3 + 1` of them (5 of 7, 3 of 4, 3 of 3, 1 of 1: what the consensus calls two thirds; a producer listed twice counts once). Then C3 and C6: every commit with `through` at or below the set's is removed, the set is `revealed` and the block's number `revealedAt`, and the ranges of `changes` that end at or below it are dropped |

**Vectors.** `vectors/delta-attest-rules.json` has these rules as
cases a second implementation runs: the state before a block (the rows
of tables 25 and 26), what the rules read of the block, and whether it
is accepted, with exactly the rows after, or refused. 71 cases: C8, C9's
record, each condition of C2 alone, C1 with fixed secp256k1 keys (a
wrong key, a changed byte, a signature of another checkpoint, a key the
producer had before), one commit of a producer in a block, the bound of
16, C5 for 1, 2, 3, 4 and 7 producers and for both sets during a
change, C3 and C6, a boundary inside a change that is skipped, one
producer; `freshChain`, the rows of the first five blocks of a
chain (the third block of every chain writes the row of table 26); and
`serviceWrites`, a service's puts and removes in the two tables. The
outcomes are written by a model of this section
(`vectors/delta-attest-rules.py`), not by the node; the node is held to
the file by `psinode-native/tests/delta_attest_rules.rs` (and
`native_functions.rs` for `serviceWrites`). No rule of the table moved
when the file was made: the model, written from this section, and the
node agree on every case.

A refused commit or reveal refuses the block, as a wrong
`previousDelta` does. A commit's signature is checked by every
node that runs the block, also where the block's own signature is not
checked again (it was when the block was inserted) or was taken on its
hash link by a node that catches up.

Where this is more than section 3 says, each PROPOSED for the owner's
word:

| Addition | Why |
|---|---|
| At most one commit of a producer in a block | C10's bound, made a rule |
| A producer holds at most 16 commits; one more drops its lowest | Without the schedule in the state a producer could add a row for every irreversible block while nothing is revealed |
| C9 is "the state after the block has a change pending", for any block | The schedule is not in the state, so "a level-L boundary" cannot be asked; the test is the one a joiner's set is refused by (`state-deltas.md` 12) |
| `attested` in the state (step 1) | A node answers "the newest attested set" from its state, a joiner included, and step 4 of section 7 has the revealing block's number |
| Two thirds is `n * 2 / 3 + 1` for CFT producers too | One rule for every algorithm |

**The blocks inside a change.** A change is announced by a block (the
state after it has `consensus.next`) and ended by a header: the first
one whose `commitNum` is at or above the announcing block. The state is
changed when the *next* block starts: that block promotes the next
producers before it does anything else. So the state after the block
whose header ends the change still has `consensus.next`, and that block
is inside the change, with every block from the announcing one on.

| Block | Its header | The state after it | Inside the change |
|---|---|---|---|
| 136 | | no change pending | no |
| 137 | announces the change | `consensus.next` | yes |
| 138 | `commitNum` 136 | `consensus.next` | yes |
| 139 | `commitNum` 137: ends the change | `consensus.next` (not promoted yet) | **yes** |
| 140 | | promoted as the block started: no change pending | no |

`changes` gets the range 137 to 139 (block 138 adds 137, block 139
adds 138, block 140 adds 139: each sees `consensus.next` in the state
before it). A checkpoint at 137, 138 or 139 is skipped; one at 136 or
at 140 is attested as any other. The same three blocks are the ones a
joiner's set is refused at (`state-deltas.md` 12), which is what the
rule is for.

What a query shows is one block ahead of this. A query over HTTP runs
in a block context started on the head, and starting it promotes as a
block would: asked at head 139 for the producers, a node answers with
the new set and no change pending, though the state after block 139
has `consensus.next` and 139 is inside the change. (At heads 137 and
138 it answers with the change pending.) The header state the node
keeps of block 139 has the next set too.

Tests: `consensus_sim`, `attest::the_block_whose_header_ends_a_change_is_within_it_and_the_next_is_not`
(the table above, block by block; a checkpoint at the block whose
header ends the change is not attested, one at the block after is),
`attest::a_commit_is_signed_again_when_the_key_of_its_producer_changes`,
`attest::a_held_commit_gives_way_only_when_its_key_is_gone_and_the_new_one_verifies`;
live, the phase `rotate` of `delta_attest_live.py` (ctest
`rust-node-live-delta-attest`).

**One producer.** Its commit and the reveal are in one block: step 3
writes the row, step 4 counts it. With more producers a leader whose
own commit completes two thirds reveals in the same block as well.

### The producer

| When | What the node does |
|---|---|
| After each block, it reads the merge thread's slot (`SystemContext::delta_set_slot`; a mutex held for the copy of 36 bytes) | If the slot holds a checkpoint it has not seen: it knows that set's id; if it is a producer it signs a commit, holds it, and sends message 48 to every producer. **It sends it again every 4 seconds** until the state of the chain's irreversible block has the commit or a reveal there has closed the checkpoint (a single send would be lost for good to a leader that was not reached or whose head did not have this producer's key yet). Nothing waits for the merge thread, and a node that has not finished a checkpoint commits when it has |
| After each block, for each commit of its own that is not settled so | **If the claim its commit is verified with in a block after the head (C1) is no longer the one it signed with, it signs the commit again with the claim it has now**, holds that, and sends it to every producer at once (not at the next 4 seconds). The set id is the same, so `commit` is; `proof` differs. A producer may so sign again a commit whose checkpoint a block has already revealed while that block is not yet irreversible (the Rust node does: it stops when the state of the irreversible block has the commit or the reveal), or may stop at the reveal: both are allowed, and a peer declines the extra commit by the ordinary rule (C2: nothing for a checkpoint at or below the set revealed at its head). This is what a change of a producer's key asks: a commit signed a block or two before the header that ends the change reaches no block under the old key, and under the old key it verifies in no later block (C1 reads the key of the set the block is made under). The line `Delta commit: P signs its commit to its set at block C again, with the key it has now`. Without it the checkpoint before a change of keys was lost: [issue 2496](https://github.com/gofractally/psibase/issues/2496) |
| Message 48 comes (unsigned as a message, from any peer) | The commit is checked as C1 asks of a block that follows this node's head: the producer has a key there, and the signature over the 60 bytes verifies with it. **Only what verifies is held** (`ForkDb::delta_commits_held`, one a producer and checkpoint, until a set at or after it is revealed); what does not is dropped, also when it would verify later, because its producer sends it again. So a commit somebody made up in a producer's name cannot take the place of the real one. One already held for the producer and checkpoint: the new one is not looked at, **unless the held one was taken under a claim that is not the producer's at the head any more** (its key changed; the held one can enter no block now). Then the new one is checked as any commit is, and takes the held one's place if it verifies (`The delta commit of P for block C held under the key it had is replaced by one under the key it has`); if it does not, it is dropped and the held one stays. A held commit that still verifies is never replaced, so nobody can turn over what a node holds. Before the signature, the checks that cost nothing: the checkpoint is above the set revealed at the head and not above the head, and the account has a key to commit with at the head (a commit of an account that is no producer is not held). A verification runs the producer's verify service, so they are rationed: after 8 commits in one producer's name that did not verify, no more in that name are looked at until the next block (the first of them is logged, `A delta commit of P for block C is dropped: ...`). A peer that sends made-up commits in a producer's name faster than that can delay that producer's real commit, which is offered again every 4 seconds; it cannot stop it for good, and it cannot make a node hold anything. (On a chain whose producers have no key the empty proof is the one that verifies, L4 of `header-v2.md`, and anybody can commit in a producer's name: such a chain has no signatures at all) |
| It starts a block as leader | The held commits that the state does not have yet and whose signature verifies are offered to the block, **newest checkpoint first**; the block takes those that are valid in it, one a producer, and leaves out a commit below the lowest row of a producer that has 16 rows (the bound would drop it in the same block). A node holds at most 16 commits a producer. Held commits whose checkpoint is inside a change of the producers (C9) are not offered, and the node says so once a checkpoint: `Delta commits for block C are left out of this node's blocks (K held): the block is within a change of the producers that began at block F, so its set is not attested`. Then it reveals the newest set it knows the id of that step 4 allows (C6) |
| After each block: a set it knows the id of can be revealed by the state at its head | It sends message 49 to every producer (C7), and again every 4 seconds until a block reveals a set at or after it: a leader that did not merge then has the id |
| Message 49 comes (unsigned, from any peer) | The id is kept only if a producer's commit vouches for it: its checkpoint is above the set revealed at the head, and a commit for that checkpoint, in the state at the head or held by this node (so verified), is the hash of this id with its producer and the checkpoint. An id of a made-up checkpoint, or a made-up id of a real one, has no such commit and is not stored. Several ids may be known for one checkpoint (no more than it has commits): a wrong id does not take the place of the right one. It is used only if step 4 holds for it |
| After each block, on every node, whether it makes blocks or not | What a reveal has closed is forgotten: held commits and known ids at or below the checkpoint revealed at the head, and commits of an account that has no key at the head. A node holds at most 16 commits a producer and the ids of the newest 16 checkpoints (its own sets included: during a stall of attesting the older ones go, as the rows do). `GET /native/admin/rs/delta-set-attested` says what is held: `held: {commits, sets}` |
| A block with `deltaSet` becomes irreversible on this node | The line `Delta set attested: the set at block C is ID (revealed by block N, which is irreversible)` |

**Why newest first.** Which valid commits a leader offers is its own
choice: no rule of a block reads the order. But the choice decides
whether attesting comes back after a stall. Seen live with seven
producers of which three did not commit for more than 16 checkpoints:
when they committed again, a leader that offered the oldest commits
first filled each producer's 16 rows with old checkpoints, the next
block's commits pushed those out again, and no checkpoint ever gathered
five of seven. A second implementation's leader must make the same
choice, or it makes valid blocks that stall attesting the same way.
Unit test: `after_many_open_checkpoints_the_newest_is_revealed`
(`psinode-native/src/delta_attest.rs`); live: the phase `prune7` of
`delta_attest_live.py`.

`GET /native/admin/rs/delta-set-attested` (an admin target):
`{"attested": {"through", "id", "revealedBy"} | null, "revealed": the
same | null, "commits": [{"through", "producer"}]}`, from the state at
the head.

A producer that joined by deltas commits to the set it was given: if
the peer lied about it, its commit is evidence against itself and it
has a wrong state in any case (section 5's steps close that).

### What a service must change

Nothing under `packages/` was edited. In the order of what breaks
first:

1. **`packages/system/Db/include/services/system/BlockLogRow.hpp`,
   `readStoredRow`**: it accepts a fourth part of kind `01` with
   nothing after it and refuses anything else. It must take the rule
   above (a fourth part `01` or `00`, a fifth part `01`). Until then
   Db's reads of a block that includes a commit abort ("block log row
   is not a stored block"), and with them Explorer's block queries for
   that block. `packages/system/Db/test/StoredRowVectors.hpp` and
   `Db-test.cpp` gain the rows of `vectors/delta-attest.json`
   (`blocks[].stored`, `notStored`).
2. **The header mirrors**: `libraries/psibase/common/include/psibase/block.hpp`
   (`BlockHeader` gains `std::optional<DeltaSetRef> deltaSet` after
   `previousDelta`; `Block` gains `failedEvents`, which it does not
   have yet, and `deltaCommits`), and with it every service that packs
   or unpacks a `BlockHeader` or a `StatusRow` with its own compiled
   type: Db (`BlockHeaderRead`), Explorer (`plugin/src/block_log.rs`,
   the GraphQL header in `ui/src/lib/types.ts` and
   `pages/block-detail.tsx`), Merkle, Relay
   (`core/src/lib.rs` reads the fixed members only and is not
   affected; its tests' header literals are). A service built before
   the member existed reads a header with `deltaSet` as one with an
   unknown trailing member; whether its reader skips that or refuses
   it was not tested service by service. On the live networks of
   section "Proofs" the services of the index-v2 build (without the
   member) served `get_producers`, token transfers and the block
   queries the scripts make.
3. **`libraries/psibase/common/include/psibase/nativeTables.hpp`**:
   tables 25 and 26 and the two rows (it ends at 23; 24 is missing
   too). `NativeFunctions.cpp`, `verifyWriteConstrained`: no branch
   for them (a service must not write them).
4. **Anything that recomputes `trxHash` or the root of its tree from a
   block's body** (Merkle, Relay, the bridge's tests): the leaf of the
   commits, after that of the failed events.
5. **Explorer** may show a block's commits and a header's `deltaSet`;
   nothing depends on it.

### Tests that are red, and why

The sixteen of `header-v2.md` section 11 and the two it names beside
them (`psio_twins`, `verify_schema`) are red on this branch as before.
This work adds none: the new forms have a vector file of their own
(`delta-attest.json`) and the existing vector files are as they were,
but for `rust/node/psinode-native/tests/data/index-block-vectors.txt`,
which is made again (the row of table 26 exists from a chain's third
block, so the state deltas and the block ids of that recorded chain
differ).

### Proofs

| What | Where | Run |
|---|---|---|
| Each rule, kept and broken (12 tests) | `rust/node/psinode-native/src/delta_attest.rs` | `cargo test -p psinode-native --lib delta_attest` |
| The forms and their vectors | `rust/node/psinode-net/tests/delta_attest_vectors.rs`, `rust/psibase/src/block_store.rs`, `block_id.rs` | `cargo test -p psinode-net --test delta_attest_vectors` |
| The real consensus code on a mock clock, 8 scenarios: one producer; seven BFT producers of which two never commit (attested) and of which three never commit (never attested, blocks go on); a producer that commits to garbage; a producer that is slow by many blocks; a leader that includes no commits (the next leader does); a change of the producers across a checkpoint (that checkpoint is skipped by every node, the next is attested); a node that is no producer | `rust/node/psinode/tests/consensus_sim/attest.rs` | `cargo test -p psinode --test consensus_sim attest` |
| Live, real `psinode-rs` processes with F = 4, L = 1 under token transfers: one producer and a follower; three, then seven BFT producers; six of seven; the seventh back | `rust/node/psinode/live/delta_attest_live.py`; ctest `rust-node-live-delta-attest` | see the script's head |

With keys (the script's phase `keys`: seven BFT producers, each with a
secp256k1 key of its own that `verify-k1` verifies; the transactions
that change the producers are signed with the producers' keys):

| What | How it is seen |
|---|---|
| Every commit's signature is checked with the producer's key, by the leader that includes it and by every node that runs the block | Every checkpoint is attested on all seven and no commit is dropped while all sign rightly |
| A commit signed with the key the producer had before its key was changed | g goes on signing with its first key (`PSINODE_RS_TEST_DELTA_COMMIT=old-key`). After the change the leaders drop its commits: `A delta commit of g for block N is dropped: ... service 'verify-k1' aborted with message: signature invalid`; no row of g enters the state; the other six attest on |
| A commit with a bad signature, in a block | The leader is told to change a byte of its commits' signatures and to include the commits it holds unchecked (`bad-signature-in-block`). The other producers refuse its block for the first such commit in it, by `verify-k1` (`delta commit of g for block N: its signature does not verify: ... signature invalid <block id>`), the view changes, and attesting goes on under the next leader. This run found that a node which had the block's own signature settled did not check the commits' signatures again when it ran the block; it does now (`execute_checked_block_state`) |

The words of `PSINODE_RS_TEST_DELTA_COMMIT` (for tests; `file:PATH`
reads the word from a file each time, so a test changes it while the
node runs): `old-key`, `bad-signature`, `bad-signature-in-block`.

Not proved: that a node refuses a *received block* that breaks each of
the other rules (C2's bounds, C5's count) is tested at the rule
functions and through `BlockContext::start`, not by a peer that sends
such a block.

## 10. Joining by an attested set, as built on the Rust node

Step 4 of section 7: rule L1 and steps 1 to 3 of section 5. No rule of
a block is in it. Code: `rust/node/psinode-native/src/fork_db_light_records.rs`
(`record_delta_reveal`), `rust/node/psinode/src/delta_proof.rs` (`build`,
`verify`), `delta_join.rs` (`attested`), `delta_sync.rs`
(`JoinOptions::attested`).

### The options

| Started with | An empty database | A database with a state |
|---|---|---|
| `--delta-sync-from A --trusted-genesis G` | Asks `A` for its proof and checks it from `G`, the id of the chain's first block (the chain id). Then takes the set the proof names, and no other, and the block deltas up to the block before the revealing block; the revealing block and what follows are run, from the peers | Takes nothing: it catches up by running blocks |
| the same, and `A` has no proof (nothing is attested yet, or `A` joined after the chain's first producers) | Refused, nothing applied | |
| `--delta-sync-from A --trusted-genesis G --trusted-head T` | As the first row; if `A` has no proof, as `--trusted-head` alone: `A`'s newest set before `T`, UNATTESTED (`state-deltas.md` 12, "In the node"), and the log says so | As `--trusted-head` alone |
| `--delta-sync-from A --trusted-head T` | As before this section | As before |

A proof that is given and fails its check always refuses the start: the
fallback is for a node that has none, not for one that lies.

### L1: what a node keeps

One more record database of the node, beside those of
`rust/node/psinode-native/LIGHT-RECORDS.md`: `deltaReveal`, number 99
(`DbId::DeltaReveal`). It is no chain state, is in no delta and no
snapshot, and is written by the node alone.

| Key | Value |
|---|---|
| The number of a block whose header has `deltaSet`, 4 bytes big-endian | `DeltaRevealRecord {reveal, through, id, headers: vector<bytes>, proofKind: u8, proof: bytes}` (PSSZ) |

| When | What is written |
|---|---|
| A block with `deltaSet` becomes irreversible on the node | The record with `proofKind` 0 and no headers |
| A later block X, at most 256 after it, becomes irreversible, no change of the producers is pending at X, every header from the revealing block to X has X's `consensusState`, and: the producers are BFT and the node holds a `BlockConfirm` of X that passes the consensus's check; or they are CFT and X's header has `commitNum` at or after the revealing block | `headers`: those from the revealing block to X, each without `authCode` (the bytes its id is the hash of). `proofKind` 2 and the `BlockConfirm` (BFT), or `proofKind` 1 and X's signature (CFT). Once; the record is then never changed and never removed (`confirm-retention` does not reach it: the record has its own copy of the confirm) |

**A reveal inside a change of the producers.** Three things, apart:

| What | What happens |
|---|---|
| The checkpoint's attestation, in the chain | Nothing differs. The set is revealed by C5 (with the commits of two thirds of both sets) and is the attested one when the revealing block is irreversible (C8, `DeltaAttestRow.attested`): on every node, in the state. (C9 is another matter: a checkpoint whose *own block* is inside a change is skipped, not attested at all, and the next one is) |
| The node's record of that revealing block | It never gets a proof: the headers from it to the proven block do not all have one `consensusState`. The same for a reveal of which the node held no confirm within 256 blocks |
| A joiner | Is given the newest record that has a proof: the reveal before the change. It takes that older set, a longer tail (the block deltas up to that revealing block), and then runs the blocks from there, through the change, as any node does. Once a reveal after the change is proven it is given that one, with the change's headers. `light_records.rs`, `a_joiner_is_given_the_reveal_before_a_change_until_one_after_it_is_proven` |

**A set whose checkpoint is within a change of the producers** cannot
be joined from (`state-deltas.md`, section 12: a set does not carry the
auth services of the outgoing producers). By C9 such a checkpoint is
never attested, so the attested set a proof names is not one. A joiner
does not rely on that: given a set that is refused for it, it applies
nothing, asks the node for the proof of the newest attested set before
that checkpoint (`delta-set-proof/before/<N>`, below), checks that proof
from the chain's first block as it checked the first, and joins from
that set. It fails only when the node has no older attested set it can
prove and give the blocks after: "the attested delta set at block C is
within a change of the producers and cannot be joined from, and the
node has no older attested set it can prove and give the blocks after.
Nothing was applied". With `--trusted-head` the same fallback takes the
node's newest older set, unattested (live: `delta_join_live.py`, phase
g). The attested fallback has no test on real nodes: no chain that
follows C9 makes the case.

With checkpoints far apart and a change of the producers under way at
every reveal a chain would have no new reveal a joiner can use, and
its tail would grow; proving a reveal inside a change (both sets'
commits on the proven block) is NOT BUILT.

### What is served

`GET /native/admin/rs/delta-set-proof/newest` (an admin target, as the
delta stream is): the PSSZ of

```
DeltaSetProof {
  changes: vector<bytes>,     // each a SignedBlock with no transactions
  reveal:  DeltaRevealRecord  // the newest one that has its proof
}
```

`GET /native/admin/rs/delta-set-proof/before/<N>` (N a block number in
decimal, no leading zero): the same, of the newest record that has its
proof and whose set has its checkpoint before block N. 404 if there is
none.

`changes`: for every change of the producers that ended before the
revealing block (the node's `producerChange` records), the headers of
its `start`, `commit` and `end` blocks, from the block log, with
`authCode` where the header has it (the verify services of the
producers it brings in); the `end` block has the record's proof (its
signature, or the `BlockConfirm` as `auxConsensusData`). It is what a
node that is sent a snapshot is sent before it (`BlockHeaderMessage`).
404: the node has no record with a proof, or not the block log of an
earlier change (a node that itself joined by deltas or from a snapshot:
it has not those blocks; said in its log).

### What the joiner checks

| Step of section 5 | The check | Refused with |
|---|---|---|
| 1 | The first header is block 2 and its id is `G` | "not at the chain's first block" |
| 1 | Each header, in order, through the light validator a snapshot's headers go through (`ForkDb::push_light_header`, `snapshot::light_verify`): `consensusState` is what the headers before imply; the end of a change is signed by the producers before it (BFT: `commits` of two thirds of the outgoing set and `nextCommits` of two thirds of the incoming, of a block of the change; CFT: the end block's signature by a producer of the outgoing set) | the validator's own words |
| 1 | The headers do not stop inside a change | "end inside a change of the producers" |
| 2 | The record's first header is of block `reveal`, after the last change, and its `deltaSet` is `{through, id}` | "does not name the delta set", "not after the last change" |
| 2 | Each further header names the one before as `previous` (at most 257 headers) | "does not build on" |
| 2 | Every one of them has the `consensusState` of the producers step 1 ended with and no change pending: so no change was left out of step 1, and none is under way | "a change of the producers is missing or under way" |
| 2 | BFT: `proof` is a `BlockConfirm` of the last header's block with commits of `n * 2 / 3 + 1` distinct producers, each verified with the producer's key service. CFT: the last header's `commitNum` is at or after `reveal`, its producer is one of the set, and `proof` verifies as its signature | "Not enough confirmations", "Not a valid producer", "does not commit the revealing block", ... |
| 3 | The stream's set is the one at `through` with that id (the joiner asks for the newest set before `through + 1`), and its block hashes to the id | "not the attested one" |
| 4 to 7 | As without attesting, with the revealing block as the trusted block: every file and chunk against the set, every block delta against the next header, the headers after the set link to the revealing block | `state-deltas.md` 12 |

The verify services run in the joiner's own (empty) database, on the
code the headers of step 1 carry, before anything of the set is
written.

What the joiner trusts: `G`, and that fewer than a third of each
producer set it passes through signed what they should not have (BFT),
or that no producer of a CFT set did. What it does not check, as
section 5 says of a light client: that a change of the producers which
is *newer* than the revealing block exists (the proof may be old; the
node then runs blocks from the revealing block and meets the change
there).

### Not built, and known limits

| What | State |
|---|---|
| A node that joined by an attested set gives a proof to the next joiner, but not at once | It keeps the headers of `changes` it was given (`deltaReveal`, key 0: the PSSZ of that list) and the record it was given, and gives the next joiner those headers followed by its own later `producerChange` records. The record it gives is the newest proven one whose set it has the blocks after (block `through + 1` is in its block log): the joiner will ask it for the block deltas from the checkpoint on, each with the next header, and of the set it took itself it has not those blocks. So it answers 404 until the first set after its join is revealed and proven on it: about two checkpoints where the node learns at once what is irreversible. A node that does not vote on a BFT chain learned it in steps, up to 45 s apart in the live runs, and gives nothing until then. Keeping the tail's headers too, to give at once, is NOT BUILT |
| A node that joined by `--trusted-head` | Gives no proof, ever: it was given no headers of the changes before it. Joiners with `--trusted-genesis` alone are refused by it; with `--trusted-head` too they fall back, unattested |
| A change of the producers that was replaced before it ended | There is none: a header that announces while a change is pending is refused (`header-v2.md`, L6) |
| A reveal inside a change | No proof (above) |
| Several peers, fetch by hash (L2, L3 in full; step 5 of section 7) | One peer, over its admin listener, as step 1 |
| A database with a state and `--trusted-genesis` alone | Runs blocks; it does not take a newer attested set |

### Proofs

| What | Where | Run |
|---|---|---|
| L1's record under BFT (own confirm; a later block's confirm with the headers between; kept past `confirm-retention`) and CFT; none inside a change | `rust/node/psinode/tests/light_records.rs`: `a_revealing_block_is_recorded_with_its_proof_of_finality`, `a_reveal_inside_a_change_of_the_producers_has_no_proof`, `the_proof_of_an_attested_set_under_cft` | `cargo test -p psinode --test light_records` |
| The proof a node builds is accepted by an empty node that has the first block's id alone, and refused, each for its reason: another first block, a change left out, headers that stop inside a change, a change's end without its confirm or with the old set's alone, a confirm by too few / by a producer of another set / by one named twice / of another block, the wrong kind, another set id or checkpoint than the header names, a header that reveals nothing, headers that do not link, a reveal from before the last change, a database with a state | the same file: `the_proof_of_an_attested_set_from_the_chains_first_block` | the same |
| Live: one producer (CFT): a joiner from the producer and one from the node that follows it; a wrong first block refused with nothing taken. Seven producers (BFT) under transfers: an eighth node joins from one of them with `--trusted-genesis` alone, follows, has the state and the attested sets of the others | `rust/node/psinode/live/delta_attest_live.py`; ctest `rust-node-live-delta-attest` | the script's head |
| A node that joined keeps what it was given and gives it on; a chain of joins | `light_records.rs`: `a_node_that_joined_gives_the_headers_it_was_given`. Live, phase `one`: b ran the chain from its first block; k joins from b; m joins from k alone (its only peer). Phase `keys`: h joins from e, i from h alone, with keys |
| With keys (phase `keys`) | The eighth node checks three changes of the producers and the proof of finality with `verify-k1`, run in its own empty database on the code the headers carry. A node told to forge (`PSINODE_RS_TEST_DELTA_PROOF`) is refused: `bad-signature` (a byte of a signature of the `BlockConfirm`): `the BlockConfirm of block N: service 'verify-k1' aborted with message: signature invalid`; `other-set` (the revealing header and the record name another set id, the headers after it made to follow): refused by the same check, the commits being of another block id. Nothing is taken in either case |
| The fallback | Phase `one`: u joined by `--trusted-head`; x, with `--trusted-genesis` alone, is refused by u; v, with both, joins from u by `--trusted-head` and its log says the set is UNATTESTED |

The unit tests' producers have no key (a claim that names no service
has nothing to verify): there a changed header is caught where its id
is linked or counted. That a signature is checked against a key is
what the phase `keys` shows.

## 11. Removing replaced delta files, as built on the Rust node

Step 6 of section 7, for the delta files. The blocks of the block log
are not touched (below, "Not built").

Code: `rust/node/psinode-native/src/state_delta_prune.rs` (the rule and
the pass over the files), called by the merge thread
(`state_delta_merger.rs`), which is the one writer of these files and
the one that removes them. Nothing of this is consensus: two nodes that
keep different files agree on every block.

### When a file goes

All three must hold:

| | |
|---|---|
| (i) An attested set has replaced it | A set that does not name the file and whose range covers it is attested: the state at the node's head names it (`DeltaAttestRow.attested`), the node itself says the block that reveals it is irreversible (the fork database's commit index, not a header's `commitNum`), and the node's own set at that checkpoint has the attested id. If the ids differ the node logs an error and removes nothing |
| (ii) The grace time has passed | Since the node first saw an attested set above the file's set: the bytes of the attested set ÷ the slowest supported rate. So a joiner that was given the proof of the older set, or began to take it, at that rate or faster, finishes |
| (iii) No stream is giving it | A stream of the node (`delta_stream.rs`) holds the set it gives until that set is whole on the joiner's side of the queue, and the blocks' deltas from where it is, until it ends |

**The slowest supported rate** is a node setting until the chain has
the number (PB-N-O22 of the book is open): the environment variable
`PSINODE_RS_STATE_DELTA_SLOWEST_RATE`, in bits a second. Default
15,000,000 (the book's example: 75 GB in about 11 hours). `0`: no wait
(for tests). PROVISIONAL, like the three merge parameters.

For each kind of file:

| File | Goes when |
|---|---|
| A set older than the attested one: `sets/<c>.state`, then `sets/<c>.set` | (i) to (iii) for the set at `c` |
| A merged delta, `merged/<id>.delta` | No schedule that is kept names it and the merge thread's own state does not (the deltas that stand, the merges done before their place). So it stays for as long as any older set that names it stays |
| A block's delta, `<block id>.delta` | Its block is below the attested checkpoint, below the checkpoint of every kept set, and below where every stream is |
| The delta of a block of a fork that was abandoned | The node's chain is irreversible past its number, the block of that number in the node's chain has another id, and the grace time of the file's own size has passed. Only while a set is attested |
| `merged/*.partial` that no merge under way is writing | At once, while a set is attested (a node that starts also removes them, as before) |

Never removed: what the attested set names; a block's delta from the
attested checkpoint on (the tail a joiner is given after the set, the
head's with it); what a newer, not yet attested set names; what the
merge thread works with. **With no attested set nothing is removed**: a
chain whose producers do not commit keeps every file, as before.

### Through a stop at any point

A set's schedule file is removed before its directory block, and a
merged delta only when no schedule file names it. So at any point every
schedule that is there has all its files, and a file whose schedule is
gone is named by nothing. A node that starts again reads the schedules
that are there, and removes what nothing names at its next pass; the
grace time is counted again from the start (longer, never shorter). The
schedule files are the truth: nothing else records what was removed.

### What a node shows

`GET /native/admin/rs/delta-set-attested` has one more member, `files`:

| Member | |
|---|---|
| `standingBytes` | The bytes of the merged deltas that the attested set, a newer set or the merge thread names, and of the blocks' deltas from the attested checkpoint on. With no attested set: of every file |
| `waitingBytes` | The bytes of files an attested set has replaced and that are still there: the grace time, a stream |
| `freedBytes`, `removedFiles` | What was removed since the node started |
| `slowestRate` | The setting |

As of the merge thread's last pass (at least every 5 s). Each pass that
removes something logs `Delta files removed: N files, B bytes freed
(the attested set is at block C); ...`.

`psinode-rs-delta-merge --check <database>/state-deltas` reads every
file the kept sets name and holds it to its id and size, and each
directory block to its schedule; it prints the sets and the number of
merged deltas that nothing names.

### What a joiner sees

| | |
|---|---|
| It asks for a set that is there | As before |
| It asks for the set below block N (`before`) and the node has removed every set below N | Refused: `this node's delta sets below block N have been removed: a newer set is attested and has replaced them`. Nothing is applied; the joiner asks for the proof again and is given the newer set |
| It asks for the set below block N and the node, which has removed no file of a set or delta since it started, has none below N (its oldest is at block O) | Refused: `this node has no delta set below block N: its oldest is the one at block O, and it has removed none since it started. There is no older set to join from here` |
| A node with state that is behind every kept set asks for the blocks' deltas from its head | Refused (`this node does not have the state delta of block N`): it runs the blocks from a peer instead, or starts from an empty database |

### Proofs

Unit: `state_delta_prune.rs` (11 tests: each predicate, the grace time,
a lease, a stop in the middle of a pass, a fork that was abandoned) and
`after_many_open_checkpoints_the_newest_is_revealed`
(`psinode-native/src/delta_attest.rs`).

Live, `rust/node/psinode/live/delta_attest_live.py --phases prune,prune7`
(2026-12-10, both passed; the numbers are of those runs):

| | One producer (`prune`, 31 checks) | Seven producers with keys, BFT (`prune7`, 32 checks) |
|---|---|---|
| How the state grows, so that the base moves | 24 packages installed one after another | `alice` uploads 2 MB of random bytes every 5 s (32 files, 64 MB). Not packages: an install is sent by `root`, whose authority is the producers', and where they have keys an unsigned one is refused (`Authorization for root -> setcode::stagecode failed`) |
| `merged/` on the node that removes at once, against the bytes of the current set, at every sample | at most 2.07 times | at most 2.08 times (the set: 37.7 MB to 101.7 MB) |
| The base moved | 2 times | 2 times |
| At the end, against the node that keeps everything | 66.9 MB against 201.9 MB; 2 sets against 88 | 101.7 MB against 341.1 MB; 3 sets against 75 |
| A joiner given the proof of a set that is replaced while it waits 10 s, default rate | is given that set, and follows | the same (a grace time of about 26 s there) |
| The same at rate 0 | refused, "have been removed"; takes no delta | the same |
| A joiner after the removal | is given the attested set or a newer one | the same |
| A slow stream (a joiner paused) from a node that removes at once | the set is kept while it is given, removed once the stream ends | the same: 23.4 s, newer sets attested 35 times meanwhile |
| A node killed four times in the middle of a removal | its files are consistent each time, and it goes on | (not run there) |
| Every file that remains hashes to its id; the attested set is among them (`--check`) | yes, on every node | yes |
| Three of seven never commit | | after 60 more blocks the attested set is the same on all seven, and the four that remove at once removed nothing: each keeps 15 more sets |
| They commit again | | a newer set is attested and the 22 sets kept meanwhile are removed. This failed before the leader offered its newest commits first (section 9, "Why newest first") |

### Not built, and known limits

| | |
|---|---|
| Removing blocks behind the base from the block log | NOT BUILT: the owner's next decision. It would need: (1) the chain's first kept block as a node record, and every reader of the block log (peers that ask for old blocks, the explorer's queries, the light records' headers, `delta_proof::build`, which reads block `through + 1`) told that blocks before it are gone; (2) the headers of the changes of the producers kept apart from the blocks, which section 10 already does (`producerChange`, `firstBlock`); (3) a rule for what a peer that asks for a removed block is told, and for a node that must replay from before the base (it cannot: it joins by the set); (4) the grace time again, for peers that are fetching blocks; (5) a decision on history: events and the explorer read old blocks today |
| The proof a node gives names the newest set it can prove, which can be older than the attested set it removes by | The grace time covers it at any rate above zero. With `0` a joiner can be given a proof of a set that is removed a moment later; it is refused as above and asks again |
| The grace time is not kept through a restart | Counted again from the start |
| The rate is not a chain parameter | Section 7, step 2 |
| A node that joined by a set keeps that set's schedule and removes by its own sets from there on | It never had older files |
