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
| Merging on a schedule every node derives from the chain: fan-out F, lowest level L, rate R; checkpoint = last block of a level-L range (every F^L blocks; 256 at F = 16, L = 2) once irreversible; the base moves when what follows reaches half of it; a merge's result takes its place at a checkpoint fixed when the merge is decided | state-deltas.md 10, 11 | Yes; F, L, R are node settings, not chain state |
| The delta set: one IPFS directory block naming every delta up to the checkpoint; set id = its sha256 | book, "The delta set" | Yes; the schedule of decided merges travels beside the set, not in it as `pending` |
| Joining from a set, then the block deltas after it, then running blocks | state-deltas.md 12 | Yes: by the node itself (`--delta-sync-from`, `--trusted-head`; step 1 of section 7, state-deltas.md 12, "In the node") and by the tool `psinode-rs-delta-sync`, from ONE peer's admin stream, before the node starts. Unattested: the set id is that peer's word |
| A state loaded from a set carries the reference of its head's delta | state-deltas.md 6a | Yes |
| Commit, then reveal: `DeltaCommit`, `deltaSet` in a header, two thirds | book, "Attesting" (decided: PB-N-O5, O12) | No |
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
| C5. Reveal | `deltaSet`, a last optional member of the header. Valid when, counting the rows of C3 for `through`: the commits that equal sha256(id ++ producer ++ through) are from at least two thirds of the producers of the revealing block (two thirds of EACH set during a producer change), and `through` is greater than the last revealed checkpoint |
| C6. Which checkpoint | The leader reveals the newest checkpoint for which it holds an id that satisfies C5. Revealing C closes every checkpoint at or below C |
| C7. Who gives the id | A leader that committed has it. Otherwise any producer sends `DeltaReveal`; it needs no signature because the leader checks it against the rows by hashing before using it |
| C8. Attested | When the block that reveals is final |
| C9. A checkpoint inside a producer change (answers PB-N-O45; DECIDED 2026-12-09) | A level-L boundary block at which a producer change is pending is not a checkpoint for attesting: no commit for it is valid. The next boundary is. Every node sees this in the chain |
| C10. Sizes | A commit is about 110 bytes: 7 producers cost under 1 kB a checkpoint. A reveal is 36 bytes in one header. A block takes at most one commit a producer a checkpoint by C2 |

## 4. Tolerance of delay

| What is late or missing | What happens | What it costs |
|---|---|---|
| A producer merges slowly (a large merge, a busy disk) | It commits when it finishes (C4). The others' commits are already rows | The certificate comes later |
| A third or more are slow at C, and faster ones are already at C + 1 | Fast producers have committed to C and to C + 1. Whichever checkpoint first has two thirds is revealed; a later one closes the earlier (C6). A producer never needs to go back: each set holds everything before it | None beyond the wait |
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
| 2. F, L, R as chain state; the `pending` entry inside the set | Yes (state) | Owner: PB-N-O46 |
| 3. `DeltaCommit` rows and block member, `deltaSet` in the header, the reveal (section 3) | Yes (block and header format) | Owner: this file |
| 4. Light validation of headers and the kept proof (L1) | No | Step 3 |
| 5. Chunk table, fetch by hash from several peers | No | |
| 6. Removing replaced deltas and blocks behind the base | No | Step 3 attested on a live network |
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
