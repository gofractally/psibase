# Block sections: what a block's body is and how its header names it

A block's header holds `trxHash`, one hash made of two things: the root of
a tree over what a node needs to compute the state, and a hash over the
proofs that the transactions were authorized. The tree has a leaf for each
transaction, so one transaction can be shown to be in a block without the
block's body. The body is three parallel sections, and the proofs section
can be left off a block without changing the block. This file is the
definition both nodes implement. The vectors are in
`vectors/block-sections.json` and, for the tree alone,
`vectors/transaction-tree.json`.

A block can have a fourth section, `failedEvents` (the record of failed
index events), after `proofs`. `header-v2.md`, section 10, defines it:
its place in `Block`, in the tree (section 2 here), in the stored
block (section 11) and in `BlockPartsMessage` (section 12). A block
without it is, to the byte, the block this file describes.

The header also has `previousDelta` (state deltas), after `authCode`:
`header-v2.md` is the header with both changes, its id, its vectors, and
the one list of what the C++ node builds. What this file says of the
header holds with that member added at the end.

Status: the Rust node implements all of it but section 7. The C++ node
implements it too, in its twin of header v2 (`trxHash`).

## 1. The block

```
BlockHeader {
    previous:        Checksum256
    blockNum:        BlockNum
    time:            BlockTime
    producer:        AccountNumber
    term:            TermNum
    commitNum:       BlockNum
    consensusState:  Checksum256
    trxHash:         Checksum256        // was trxMerkleRoot
    merkleRoot:      Checksum256        // provable-state.md
    newConsensus:    optional<Consensus>
    authCode:        optional<vector<BlockHeaderCode>>
}

Block {
    header:         BlockHeader
    transactions:   vector<nested<Transaction>>      // section 1
    subjectiveData: vector<vector<bytes>>            // section 2
    proofHash:      Checksum256
    proofs:         optional<vector<vector<bytes>>>  // section 3
}

SignedBlock {
    block:            Block
    signature:        bytes
    auxConsensusData: optional<bytes>
}
```

The header has the members it had, in the order and of the sizes they had:
`trxHash` is where `trxMerkleRoot` was. A program that reads a header as it
was (a service compiled before this change, which reads the status row)
reads every member it knows, and the block id is still the SHA-256 of the
header packed without `authCode`, with the block number over its first four
bytes.

The three sections have one entry each for each transaction of the block,
in the order the transactions were applied. Entry `i` of each is what a
`SignedTransaction` holds for transaction `i`:

| Section | Entry `i` | `SignedTransaction` member |
|---|---|---|
| `transactions` | the packed transaction: the PSSZ of a `Transaction`, as it was signed | `transaction` |
| `subjectiveData` | the results of the transaction's subjective calls, one item for each call, in the order the calls were made | `subjectiveData` |
| `proofs` | one proof for each claim of the transaction, in the order of the claims | `proofs` |

A block whose `subjectiveData` has another number of entries than its
`transactions`, or whose `proofs` is there and has another number, is
refused (`block sections differ in length`).

`proofs` is the last member of `Block` and optional. PSSZ leaves an absent
last optional member out of the encoding, so a block without its proofs
section is the block's bytes without the section: 4 bytes less of fixed
part, and the section. Nothing else in `Block` changes, and nothing in
`SignedBlock`: the header, the id, the producer's signature and the other
two sections are the same.

`proofHash` is the hash of the proofs section (section 2), whether or not
the section is there. It is what stands for the section in a block that
does not have it.

What a client pushes does not change: a `SignedTransaction` with its
`proofs` and without `subjectiveData`. Nor does a transaction's id, the
SHA-256 of its packed bytes, which a node computes where it needs it (for
duplicates, for the verify services, for traces). The transaction's leaf
of the tree is built on that id (section 2).

All of a transaction's subjective data is needed to compute the state. An
item is the value a subjective call returned to the transaction when the
producer ran it (`TransactionContext::callSubjective`). Today a signed
transaction has none where the chain names no billing service. Where one
is named it has ONE item: the 8 bytes of CPU time the transaction is then
billed for (`cpu-limit::getCpuTime`, which `transact` asks, and only where
the service the transaction is ended with is the one it was started
with). A limit the billing service sets leaves no item: it is its answer
to `startTransaction`, or a call of `transact::setTransactionLimits`, and
neither is a subjective call. (While the billing service of the package
set asked `cpu-limit::setCpuLimit` for it, each such call left an empty
item before the 8 bytes.)
(The default run limit that `transact` arms for every transaction is no
such call: gofractally/psibase#3471. The one transaction that names the
billing service, of exactly one action `transact::setBillingService` sent
by `transact`, has none either: no billing service is called in it and the
clock is not read, gofractally/psibase#3478.) A node that executes the block does
not make the call: the call returns the recorded item, and a transaction
that has not read every item, or wants one more, fails. Nothing in the
section can be left off for a node that executes blocks: an item that holds
no bytes still says that a call was made there.

A proof is not read by the execution of a transaction. It is given to the
claim's verify service, in a context of its own, before the transaction
runs, and nothing a service does in a transaction can see it. So the state
a block leads to does not depend on the proofs section.

## 2. The hashes

`le32(n)` is the four bytes of the 32-bit number `n`, least significant
first. `‖` puts byte strings one after another. For a list of byte strings
`v`:

```
list(v) = le32(number of items of v)
          then, for each item in order: le32(length of the item), the item
```

For a block with transactions `0 .. n-1`, with `T[i]` the bytes of entry
`i` of `transactions`, `S[i]` entry `i` of `subjectiveData` and `P[i]` entry
`i` of `proofs`:

```
leaf(i)       = SHA-256( 00 ‖ id of transaction i ‖ SHA-256( list(S[i]) ) )     32 bytes
node          = the first 16 bytes of
                SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )
executionRoot = the root of the tree over the block's leaves
proofHash     = SHA-256( for i in 0 .. n-1:  list(P[i]) )
trxHash       = SHA-256( executionRoot ‖ proofHash )
```

The id of transaction `i` is `SHA-256( T[i] )`, as everywhere. `previous`
is the header's member: the id of the block before, and 32 zero bytes in a
chain's first block.

### The leaves

A block's leaves, in this order:

1. One for each transaction, in the order the transactions were applied:
   `leaf(i)`, the hash of 65 bytes. The subjective data is hashed as its
   list, by itself. A transaction without subjective data has the hash of
   `00 00 00 00` there.
2. Then, if the block has a record of failed events (`failedEvents`;
   `header-v2.md`, section 10): `SHA-256( 02 ‖ F )`, with `F` the bytes of
   the record.
3. Then, if the block has commits to delta sets (`deltaCommits`;
   `delta-set-attestation.md`, section 9): `SHA-256( 03 ‖ P )`, with `P`
   the PSSZ of the list of commits.

A block without a section has no leaf for it. A section that is there has
its leaf, even if it holds no bytes. The first byte says what a hash is
of: `00` a transaction, `01` a node, `02` the failed events, `03` the
commits. So no leaf can be taken for a node, and no section for a
transaction.

The sections' leaves come after the transactions', so a transaction's
leaf and its place (its number among the block's transactions, from 0)
are the same whether or not the block has the sections. The tree above
the leaves is not: a section adds a leaf, and with it the nodes and a
transaction's path (below) can change.

### The tree

The tree over the leaves `[a, b)` (from leaf `a` up to, and without, leaf
`b`):

- one leaf (`b - a = 1`): the tree is that leaf, 32 bytes. No node is
  made.
- more: `k` is the largest power of two smaller than `b - a`. `left` is
  the tree over `[a, a+k)`, `right` the tree over `[a+k, b)`, and the tree
  is the node with `level = log2(k) + 1` and `index = a / 2^level`.

`a` is always a multiple of `2^level`, so `index` is a whole number, and
the node at `(level, index)` covers leaves from `index × 2^level` on.
`left` is 32 bytes when `level` is 1 and 16 bytes otherwise. `right` is 32
bytes when it is a single leaf and 16 bytes otherwise. So what a node
hashes after `index` is 64 bytes long (two leaves), 32 (two nodes) or 48
(a node and a lone leaf).

| Leaves | Nodes, bottom up, as `(level, index)` over `[a, b)` |
|---|---|
| 2 | `(1,0)` over `[0,2)`, the top |
| 3 | `(1,0)` over `[0,2)`; the top `(2,0)` over `[0,3)`, its right the leaf 2 |
| 5 | `(1,0)`, `(1,1)`, `(2,0)`; the top `(3,0)` over `[0,5)`, its right the leaf 4 |
| 6 | `(1,0)`, `(1,1)`, `(1,2)`, `(2,0)`; the top `(3,0)` over `[0,6)`, its right the node `(1,2)` |
| 7 | `(1,0)`, `(1,1)`, `(1,2)`, `(2,0)`; `(2,1)` over `[4,7)`, its right the leaf 6; the top `(3,0)` |

`executionRoot` is the tree over all the leaves:

| Leaves | `executionRoot` | What `trxHash` hashes |
|---|---|---|
| none | no bytes | 32 bytes: `proofHash` |
| one | the leaf, 32 bytes | 64 bytes |
| more | the top node, 16 bytes | 48 bytes |

No two of the three give the same bytes to hash.

- The shape is the Merkle service's (RFC 6962), so the tree can be fed
  one leaf at a time, in the order the transactions are applied. A
  producer keeps one hash for each bit set in the number of leaves so
  far, 32 at most. It feeds a transaction's leaf at the moment the
  transaction joins the block it is building; a transaction that failed,
  was deferred or was undone was never fed. It feeds each section's leaf
  once, after the last transaction. Finishing a block hashes the nodes
  from the last leaf to the top, and then the root with `proofHash`.
- A node is 16 bytes and a leaf 32. What that is enough for, and what it
  is not, is the rule of "What a path is for" below.
- `proofHash` is fed one transaction at a time too. It needs nothing of
  the tree and nothing of the header.
- `executionRoot` is not stored anywhere. `proofHash` is a member of
  `Block`. `trxHash` is in the header and so in the block id.
- Each leaf and each node hashes items of fixed lengths or one item that
  runs to the end, after a first byte that says which it is, so no two
  bodies give the same bytes to hash.

The hashes do not depend on execution: a node can check them before it
executes anything.

### What a path is for: the sender, and nobody else

The tree's inner nodes are 16 bytes on purpose: they keep a proof small
(`TREE_NODE_LENGTH` in `rust/psibase/src/transaction_tree.rs`). Every node
hashes the id of the block before, its level and its index, so nothing can
be searched for before the block before is known. The one exception is the
first block of a chain: it has 32 zero bytes there, so its tree alone could
be searched for ahead of time, by whoever boots the chain.

What that leaves: the producer of a block could, with about 2^64 hashes
done within its own unbroken turn of blocks, make one block id stand over
two different sets of transactions. Nobody else can.

Therefore the proof of a transaction under this tree is for the sender of
the transaction, about the sender's own transaction, and is not to be
presented to a third party. Nothing that pays or releases anything to
another party, and no other chain, may rely on it. Proofs for another
party or another chain are the Merkle service's events, whose hashes are
32 bytes.

The leaves are 32 bytes: a leaf is built on the transaction's own id.

### A path: one transaction without the body

The **path** of a leaf is the other side of every node between the leaf
and the root, from the leaf up. A hash of a path is 32 bytes where that
other side is a lone leaf, and 16 bytes where it is a node. Beside the
path go the leaf's **place** (its number among the block's leaves, from 0)
and the **number of leaves** of the block, each a 32-bit number. A tree
of one leaf has the empty path.

The form of a path follows from the place and the number of leaves alone:
for each step, the level and the index of the node it makes, the side the
path comes up on, and whether the other side is 32 or 16 bytes. **Folding**
a path makes those nodes in order, from the leaf, each from what was
folded so far and the next hash of the path. What is left at the end is
the root. Folding gives no root at all when the place is not below the
number of leaves, when the path has another number of hashes than its
form, or when one of them has another length than its form gives.

A path that folds to a block's `executionRoot` shows that the leaf is in
that block, at that place: every node commits its own level and index,
and the first node of a path fixes the place of the leaf. A reader who
has a header checks the root with the block's `proofHash`:
`SHA-256( root ‖ proofHash )` is the header's `trxHash`. Only a
transaction that was applied is in a block, so the path of a transaction
shows that it ran, and the subjective data in its leaf says what it was
billed.

The number of leaves is not committed beside the root, and a path holds
it only as far as it changes the form of the path. Leaf 0 of 6 and leaf 0
of 7 have paths of one form, so that path folds to the root under either
number. Leaf 0 of 5 and leaf 0 of 6 differ (the last other side is a lone
leaf under 5 and a node under 6), and so do leaf 4 of 6 and leaf 4 of 7.
Nothing here needs the number proven. A block with one leaf has no node:
its root is the leaf, whatever the block before.

The Rust functions are in `rust/psibase/src/transaction_tree.rs`
(`TransactionTree`, `transaction_tree_path`,
`fold_transaction_tree_path`) and `block_id.rs` (`BlockHashes`,
`execution_root`, `trx_hash`). `vectors/transaction-tree.json` has trees
of 0 to 11 leaves and of 812 to 814 with every leaf's inputs, the nodes,
the roots, paths, and what folding gives for paths that are and are not a
leaf's own (`vectors/README.md` describes its members).

## 3. What a node checks

A node that has a block with its three sections:

1. computes `proofHash` from the proofs section and refuses the block if it
   is not the block's `proofHash` (`proofHash is not the hash of the proofs
   section`);
2. computes `executionRoot` from the other two sections, the sections
   after the proofs where the block has them, and the header's `previous`;
   and `trxHash` from the root and `proofHash`;
3. requires the id of the header it has built, with that `trxHash`, to be
   the block's id.

A node that has a block without its proofs section does 2 and 3 with the
block's `proofHash` as it came. If that member is not the hash the producer
made the header with, the id is not the block's and the block is refused.
So such a node knows, from the header alone, that it has the transactions
and the subjective data the producer signed for, and holds the hash that
any proofs section it is ever given must have.

A node does this when the block arrives, before it executes anything: R7
(section 9) says at which point and what follows. `psibase::
body_matches_header` is the check.

## 4. Which form a node takes: `InitMessage`

The first message of a peer connection says it:

```
InitMessage {
    version:    u32      // 2
    proofs:     bool
    compressed: bool
}
```

Native type 1, as before; the protocol version is 2. Its log text is
`init: version=V proofs=true|false compressed=true|false`. The frame is
the type byte and the PSSZ of the record, eight bytes:

```
01  06  02 00 00 00  01  01      proofs = true,  compressed = true
01  06  02 00 00 00  01  00      proofs = true,  compressed = false
01  06  02 00 00 00  00  01      proofs = false, compressed = true
01  06  02 00 00 00  00  00      proofs = false, compressed = false
    |   |            |   compressed
    |   |            proofs
    |   version, least significant byte first
    the size of the record's fixed part
```

The frames as they were before are `01 04 00 00 00 00` (version 0, no
`proofs`) and `01 05 01 00 00 00 01|00` (version 1, `proofs`, no
`compressed`). A node that receives an `InitMessage` of another version
closes the connection with the close code `error`, as before. The earlier
messages were shorter, so a node of an earlier version fails to decode
this one and a node of this version fails to decode theirs: each closes
the connection, and neither sends the other a block.

`compressed` is section 12: what form the node asks to be sent blocks in.
It changes nothing of what follows here, which is about which sections a
block is sent with.

`proofs = true`: the node has the proofs sections. It is sent blocks with
the section, and the blocks it sends have it.

`proofs = false`: the node does not have the proofs sections. It is sent
blocks without the section. It sends blocks, which it has without the
section, only to a peer that said `false` too.

What a node says is the same on all its connections and for as long as it
runs. The Rust node says `false` when it is run with
`block-proofs = none` (the default is `keep`): `--block-proofs none` on the
command line or `block-proofs = none` in its config file, the command line
first, as for its other options. The key is the operator's: the node keeps
it when it rewrites the file, and it is not in the configuration the
services read or set. A node that may sign is refused with `none` wherever
it was said (section 5).

### Sending a block

For the `BlockMessage` of a block to a peer, by what the peer said and what
the sender has:

| The peer said | The sender has the proofs section | What is sent |
|---|---|---|
| `true` | yes | the block as the sender has it |
| `false` | yes | the block without the section: `Block` packed with `proofs` absent, every other member as it is |
| `false` | no | the block as the sender has it |
| `true` | no | nothing: the sender is not a source of blocks for this peer |

In the last case the sender sends that peer no `BlockMessage` at all. The
rest of the protocol goes on as it does: hello messages, routes, and the
messages of the producers that the sender passes on. A message that waits
for the peer to have a block the sender would have sent it keeps waiting.

No block is sent before the peer's `InitMessage` has been received (it is
the first frame, and a block is only sent after a hello message, which
comes after it).

`BlockHeaderMessage` and the snapshot messages do not change: a header
message carries a `SignedBlock` whose `Block` has the header and nothing of
the body (both sections empty, `proofHash` zero, `proofs` absent).

### Receiving a block

A node that said `true` and receives a block without its proofs section
refuses the block (`block has no proofs section`) before it verifies its
signature, keeps nothing of it, and closes the connection as for any block
it refuses.

A node that said `false` takes a block with or without the section. It
keeps the block as it came and does not verify the proofs.

## 5. A node without the proofs sections

Such a node:

- verifies the producer's signature on every block, as any node does;
- checks `trxHash` (section 3) and executes every block, so the state it has
  is the state the block leads to;
- does not verify the proofs of the transactions in received blocks: it
  takes the producers' word that each transaction was authorized. (The
  proofs of a transaction it is given directly, by a client, it verifies as
  any node does.) It LOADS no code of a claim and RUNS none. Every rule
  that reads only the transaction and the chain's rows it asks of every
  block it executes, as any node does: the budget a transaction states,
  the block it names, what the chain's limits for proofs say by themselves
  (a stack the engine allows, room for one running code, no more pages
  than a memory has, the stack the entry of a claim's code costs at the
  least), that each of its claims names code the chain holds, and what is
  asked without a run of a transaction that changes the claim gas pair.
  What loading a claim's code says (whether the code is admitted, the
  pages it is made with against the budget) and what a run of it says stay
  the producers' word (`claims-build.md`, 4.3, "A node that runs no code
  of a claim"). ONE THING IS OPEN THERE: under some limits for proofs that
  a block may write, loading refuses every code a claim can name, so such
  a node executes blocks that a node which verifies the proofs refuses, on
  a state that blocks made (the same section, "Limits a block may write
  under which no claim is accepted");
- does not check a block against `maxBlockSize` beyond what it has: the
  limit counts the bytes of the packed transactions and of the proofs, and
  it counts the transactions only. A block the limit forbids is refused by
  the nodes that have the proofs. This is decided, not open: such a node
  trusts the producers, and a block they made is the block it has;
- follows forks, catches up and loads snapshots as any node does: nothing
  of fork choice, of the hello exchange or of irreversibility reads the
  proofs section;
- stores in its block log what it was given: blocks without the section.

It never signs:

- It is not started with a producer's name or a signing key
  (`block-proofs = none is for a node that only follows`). The Rust node
  refuses at the start, before it opens its database.
- It takes neither later: the admin calls that set a producer's name, add a
  key or boot a chain are refused or absent.
- If it would sign a message of the producers (a prepare, a commit, a view
  change, a vote request, a leave message) or is found in the state of a
  producer, it does not sign, and it stops.

The reason is the same for a block producer and for a node that votes for a
block's finality under BFT: either signs for a block, and a signature is
for what the signer verified.

Its database says that it was followed that way (the Rust node writes the
file `TRANSACTION-PROOFS-NOT-VERIFIED` in the database directory before the
first such block), and a node that may sign does not open a database that
says so.

## 6. What stays checkable as sections are dropped

A node may drop sections of the blocks it stores. Dropping is deletion:
nothing else of the block is rewritten, and the header chain is as it was.

| A node has, of a block | It can check |
|---|---|
| the header and the signature | that the header follows its parent (`previous`), that the producer signed it, and whatever its `auxConsensusData` and later headers prove of its finality. Always. |
| and `transactions`, `subjectiveData`, `proofHash` | also `trxHash`: that these are the transactions the producer signed for, and that `proofHash` is the hash of their proofs. It can execute the block. |
| and `proofs` | also `proofHash`: that these are the proofs. It can verify that every transaction was authorized. |

The first row is a header-only block (`Block` with empty sections, as a
snapshot without blocks keeps them and a `BlockHeaderMessage` carries
them). A block whose `transactions` is empty and whose `trxHash` is not the
hash of an empty body (section 2) is a block without its body, not a block
without transactions.

A node gives no promise to keep any section. A node that is asked for a
section it does not have says that it does not have it; that is an ordinary
answer, not a fault, and the connection goes on.

## 7. Asking for a section afterwards (specified, not built)

A node that has a block without a section may ask a peer for it.

```
SectionRequest {            // native type 47
    blockId: Checksum256
    section: u8             // 1 transactions and subjectiveData, 3 proofs
}

SectionResponse {           // native type 48
    blockId: Checksum256
    section: u8
    data:    optional<bytes>
}
```

Neither is signed. `data` absent: the peer does not have the section (or
the block). Otherwise `data` is the PSSZ of

- section 3: `vector<vector<bytes>>`, the proofs section. The asker computes
  `proofHash` of it (section 2) and requires the `proofHash` of the block it
  has.
- section 1: `struct { transactions; subjectiveData; proofHash }`, the three
  members as in `Block`. The asker computes `trxHash` (section 2) and
  requires the `trxHash` of the header it has.

A response that fails its check is dropped and the peer is disconnected,
as for a block that is refused. A response nobody asked for is ignored. A
node may ask any peer, whatever either said in its `InitMessage`; a node
that said `proofs = true` is the one likely to have section 3.

Neither node implements these two messages. A node that does not know a
message type ignores the frame.

A node that has obtained and checked the proofs sections of blocks has not
verified the proofs: verifying them needs the state at the start of each
block. A database that was followed without them stays marked (section 5).

## 8. Vectors

`vectors/block-sections.json` has three members.

`blocks`: four blocks, with 0, 1, 3 and 2 transactions (among them a
transaction with no subjective data and no proofs, a proof of no bytes, and
an item of subjective data of no bytes). The last is a first block: block
2, `previous` zero, transactions without claims. Bytes and hashes are lower-case
hex; `time` is decimal text, in seconds.

| Member | |
|---|---|
| `transactions` | for each: `transaction` (the packed bytes), `id`, `subjectiveData` and `proofs` (the items) |
| `leaves` | the block's leaves in order (section 2), each 32 bytes: here one for each transaction |
| `executionRoot` | the root of the tree over them: the empty string for the block without transactions, 32 bytes for the block of one, 16 bytes otherwise |
| `proofPreimage`, `proofHash` | what section 2 hashes for the proofs section, and its SHA-256 |
| `trxHash` | the SHA-256 of the root and the proof hash |
| `previous`, `blockNum`, `time`, `producer`, `term`, `commitNum`, `consensusState` | the header's other members (`merkleRoot` zero, the optional ones absent) |
| `header` | the PSSZ of the header |
| `blockId` | the id |
| `signedBytes` | what the producer signs: `00 ce a8 42`, then the id |
| `signature` | the `SignedBlock`'s signature (six bytes of no meaning) |
| `block`, `signedBlock` | the PSSZ of the `Block` and of the `SignedBlock`, with the proofs section |
| `blockWithoutProofs`, `signedBlockWithoutProofs` | the same without it |

`init`: the four `InitMessage` frames, `proofs` and `compressed` each true
and false: `version`, `proofs`, `compressed`, `frame` (the type byte, then
the PSSZ) and `log`.

A reader builds each block from `transactions` and the header's members,
finds the leaves, the root, the proof preimage, the two hashes, the header,
the id and the four encodings, decodes each encoding and encodes it back to
the same bytes, and finds that the block without its proofs section has the
same id.

`initBefore`: the frames of the `InitMessage` as it was before
(`01 04 00 00 00 00`, version 0; `01 05 01 00 00 00 01` and `... 00`,
version 1). A reader finds that none of them decodes.

`blockParts`: section 12's vectors.

`failedEvents`: one block with its section of failed events
(`header-v2.md`, section 10). `of` names the block of `blocks` it is made
from; `failedEvents` is the record; `leaves` (the transactions' leaves
and, last, the record's), `executionRoot`, `trxHash`, `header`, `blockId`
are the block's with the section, and
`blockIdWithoutTheSection` is the id of the block of `blocks`. `block`,
`blockWithoutProofs`, `signedBlock`, `signedBlockWithoutProofs`,
`storedPlain`, `storedPlainWithoutProofs`, `frame` and
`frameWithoutProofs` are the forms it is held and sent in. `notStored`:
three rows a reader refuses.

The Rust reader is `rust/node/psinode-net/tests/block_sections.rs`, which
also writes the file:

```sh
cd rust/node
PSIBASE_WRITE_BLOCK_SECTIONS_VECTORS=1 cargo test --offline --locked --release -p psinode-net --test block_sections
cargo test --offline --locked --release -p psinode-net --test block_sections
```

## 9. Rules, by number

What the other sections say, as the rules a second implementation is read
against. "V:" names the members of `vectors/block-sections.json` that hold
the bytes.

**R1. The id and the signature are of the header.** A block's id is the
SHA-256 of its `BlockHeader` packed with `authCode` absent, with the block
number, most significant byte first, over the first four bytes: as before.
The producer signs the 36 bytes `00 ce a8 42` then the id
(`BlockSignatureInfo`): as before. Neither reads `Block.transactions`,
`subjectiveData`, `proofHash` or `proofs`; the body is in the id only
through `trxHash`. So a block has one id and one valid signature whether or
not it has its proofs section, and a node checks both without the section.
V: `header`, `blockId`, `signedBytes`; `signedBlock` and
`signedBlockWithoutProofs` have the same `header` and `signature` bytes.

**R2. Every transaction has an entry in `subjectiveData`, and the entry is
a list.** `Block.subjectiveData` is `vector<vector<bytes>>`, not a vector
of optionals: "absent" cannot be written in a block. A transaction that
made no subjective call has the empty list, which is encoded as a list of
no items and hashed for the transaction's leaf as `00 00 00 00`. An item
of no bytes is hashed as `00 00 00 00` in its place in the list (a count
of one more, then a length of zero): a call that returned nothing is not
the same as no call.

- In a `SignedTransaction` (what a client pushes, what a service is called
  with) `subjectiveData` is still optional. A pushed transaction has it
  absent: one that has it present is refused, as before. When a producer
  applies a transaction, the block's entry is the list of what the
  transaction's subjective calls returned, empty if there were none.
- When a node executes a block, transaction `i` runs with `subjectiveData`
  present and equal to entry `i`. "Missing subjective data" cannot happen
  for a transaction of a block; what can is `block sections differ in
  length` (R6).

V: block 3, transaction 1 (no subjective data: its leaf is over the
SHA-256 of `00000000`); block 3, transaction 3 (an item of no bytes);
every transaction of block 4.

**R3. The first block has no special case.** The block that boots a chain
(block 2, `previous` zero) has the same three sections and the same hashes:
the nodes of its tree are mixed with the 32 zero bytes of its `previous`.
Its transactions have no claims (`Genesis block may not have proofs`, as
before), so each entry of `proofs` is the empty list and `proofHash` is the
SHA-256 of `00 00 00 00` for each transaction; the section is there (a list
of empty lists), not absent, in a block with its proofs section. Its
`subjectiveData` entries are what the transactions' subjective calls
returned, as in any block.
V: block 4 (`the first block`).

**R4. "Without proofs" is the second member of `InitMessage`.** Native
type 1, the first frame of every peer connection in each direction: an
existing message with one more member, and the protocol version raised
from 0 to 1. (Section 12 added a third member, `compressed`, and raised it
to 2: the frames are section 4's.) Nothing is on the WebSocket upgrade and there is no new type
number. A node of the protocol before and a node of this one each fail to
decode the other's first frame (and would refuse the version if they did)
and close the connection; no block passes between them. The rest is
section 4.
V: `init` (`0106020000000101`, `0106020000000100`, `0106020000000001`,
`0106020000000000`), `initBefore` (`010400000000`, `01050100000001`,
`01050100000000`, none of which decodes).

**R5. Services see the stored block.** The block a service can read is the
row of the block log (`DbId::blockLog`, key the block number), and the row
is the block in the form section 11 defines: the header plain, the
transactions and the subjective data usually deflated, the proofs if the
node has them. The node gives a service those bytes and nothing else: it
assembles no view of the block as a list of `SignedTransaction`, and it
does not inflate the row beneath the key-value natives. A service that
reads blocks inflates them itself. (Decided by the owner: the storage
matters more; a reader of raw blocks is a niche, and one that shows users
each other's activity, which the chain's interface is not to do for a user
who has not changed a node.) Reasons for no view:

- A service reads the block log with the key-value natives, as bytes. A
  view would be a second encoding of every block, made at each read or
  stored beside the first.
- A view would have to put something for the proofs on a node that has
  none. Empty lists would be false (a transaction with claims and no
  proofs is one no node accepts); sections say it as it is: `proofs`
  absent.
- What services are called with does not change: `SignedTransaction` in
  `processTransaction`, in the verify services' `verifySys`, in
  `push_transaction`, in the tester. No service receives a block from a
  native. Blocks are read only by the services that read the block log.
- The header's layout is the same, so everything that reads the status row
  or a header reads on unchanged. (A service compiled before this change
  that reads only headers from the block log keeps working: the Explorer
  query service of the commit before, unchanged, answered header queries
  on a chain of this format in a live run. Its `transactions` field does
  not.)

A program that wants transaction `i` as a `SignedTransaction` reads the
row (section 11), and puts it together from entry `i` of each section; on a node without the proofs
section it has no proofs to put, and says so (GraphQL: `proofs: null`;
Explorer's `SignedTransactionQuery::proofs` is optional already). The Rust
library has `Block::take_transactions` for it.

A consequence: a query of a block's proofs has an answer on some nodes and
none on others. That is not a difference of state: the block log cannot be
read in a deterministic context (`subjective databases cannot be read in a
deterministic context`). A transaction reaches it only through a subjective
call, which only a producer makes (a producer has the proofs) and whose
result every other node takes from the block's `subjectiveData`.

Consumers found, by what they read:

| Reads | Where | Must change |
|---|---|---|
| block log rows as `Block` | `packages/user/Explorer/src/Explorer.cpp` (`blockLog()`, `BlockQuery::transactions`, the transaction search) | yes: read the stored form (section 11), then the sections; `proofs` null without the section |
| the same, in a test | `packages/user/Explorer/test/Explorer-test.cpp`, `packages/psibase_tests/test/test_subjective.cpp` (`kvGet<Block>` then `pushBlock`), `packages/psibase_tests/test/test_service_count.cpp` | rebuilt against the new `block.hpp`; `test_service_count` reads `transactions[i]` |
| Explorer's GraphQL | `packages/user/Explorer/client-plugin/src/service.rs` (the query texts), `ui/src/lib/types.ts`, `ui/src/pages/block-detail.tsx`, `ui/src/components/{blocks-table,global-search}.tsx`, `ui/src/store/live-chain.ts` | the header member's name; the rest only if the GraphQL shape changes |
| Explorer's plugin, from another package | `packages/deprecated/Homepage/plugin/explorer`, `packages/deprecated/Homepage/ui/src/hooks/use-explorer-chain.ts` | follows Explorer |
| block log rows as bytes | `packages/system/Db/src/Db.cpp`; and, until its package left the tree (gofractally/psibase#3698), a test of the billing service, which stood at `packages/system/VirtualServer/service/src/tests/differential.rs` | no: they pass on the stored row, and whoever reads it reads section 11. (Since this was written `Db.cpp` reads headers out of the rows itself, `blockHeader` and `blockHeaders`, and must change: `header-v2.md`, section 8) |
| `SignedTransaction` only | `rust/psibase/src/tester.rs`, `rust/node/psitest-chain/src/host.rs`, `packages/system/Transact` plugins, `packages/user/Supervisor/ui/src/host/transaction.ts`, service tests under `packages/` | no |
| `BlockHeader.trxMerkleRoot` by name | none among the services; `rust/psibase` (`BlockHeader`, renamed here) | the C++ `block.hpp` |

`packages/user/BtcWallet` reads no psibase block: its `transactions()` are
a Bitcoin wallet's.

**R6. The sections have one length.** A block whose `subjectiveData`, or
whose `proofs` when it is there, has another number of entries than
`transactions` is refused (`block sections differ in length`) before
anything of it is executed.

**R7. The body is held to the header when the block arrives.** For every
block a node is given by a peer (`BlockMessage`), in this order:

1. the block is ignored if it is at or before the last committed block,
   skipped if it is known, dropped if its parent is unknown (as before;
   none of these is a fault of the peer);
2. a node that verifies proofs refuses a block without its proofs section
   (`block has no proofs section`, section 4);
3. **the body check**: the three sections have one length (R6);
   `executionRoot` is computed from `transactions`, `subjectiveData`, the
   sections after the proofs and the header's `previous` (section 2);
   `proofHash` is computed from `proofs` if the section is there and must
   equal the block's `proofHash` member, else the member is taken as it
   came; and `SHA-256(executionRoot ‖ proofHash)` must equal the header's
   `trxHash`. A block that fails any of these is refused with the one
   message `block body does not match trxHash` (after the block's number
   and id, as the node's other messages of a block);
4. the producer's signature is verified (or, in catch-up, the block is
   taken on its hash link for now), the block is kept, and it may be passed
   on and executed.

A refused block (2 or 3) is treated as any block a node refuses from a
peer: nothing of it is kept (it is not in the fork database, so the same
id with its right body is still taken, from this peer or another), it is
not passed on, and the connection to the peer that sent it is closed.
The check is before the signature because it costs less than a signature
and needs nothing but the block.

The check is the same hashing as section 2, once over the sections. (When
the body was hashed in a row, before the tree, the check took as long on
the bench chain of section 10 as feeding the two hashes during execution,
within 1 %: about 0.7 us a transfer, 900 us for a block of 1,300, on a
quiet machine. The tree hashes each transaction's bytes once, as that
did, and adds three short hashes a transaction: of its subjective data,
its leaf, and about one node. It has not been measured on that chain.) The
Rust node does not make the tree of a body twice: a block
that passed the check is executed without feeding the tree again, and
the header it writes has the `trxHash` and the block the `proofHash` that
were checked. That is safe because execution runs every transaction of
exactly those sections, in order, or fails the block. In the Rust node a
block that did not come through this check (one read back from the block
log, one a producer builds) is hashed as it is executed or built, each
transaction's leaf from the id its execution computed. The C++ node makes
the tree twice for a block it received: on arrival
(`Block::bodyMatchesHeader`) and again, from the block's sections, when it
executes the block (`Block::executionRoot()`). Every block the C++ node
runs and did not build, one read back from its block log included, takes
its root that second way: once, at the end of the run, from the block's
own sections, and it is held to its header through the header that run
writes. A block the C++ producer builds is hashed as each transaction is
added, its id hashed again from the bytes that go into the block. These
are costs and not differences in what is accepted: both nodes end in the
comparison of the block's id.
V: any block of `blocks`, altered in one byte of `transactions`, of
`subjectiveData` or of `proofs`, or in its `proofHash` member, or with a
section one entry short, fails the check with the same header and id; the
Rust tests alter each (`rust/node/psinode/tests/block_proofs.rs`,
`rust/node/psinode-net/tests/block_sections.rs`).

## 10. Compression (not consensus; measured)

(The first measurements, with the command-line tools. What was built after
them, and the measurement in the process that chose its codec, is section
11.)

Nothing here is part of the definition. The hashes of section 2 are over
the bytes of the sections as they are, so whether a node compresses a
block where it stores it, or a connection compresses what it carries, is
that node's or that connection's own choice (as with state deltas:
compression is per chunk, a node's choice, not consensus). No compression
is built. These are measurements to decide with.

**What was measured.** The blocks of a bench chain made before this
change, rewritten into sections by `rust/node/psinode-native/examples/
block_sections_measure.rs` (`PSIBASE_DUMP_SECTIONS`): blocks 100 to 313,
214 blocks with 290,957 signed token transfers, about 1,360 a block. Each
part was written to a file and given to the command-line tools (zstd
1.5.7 and lz4 1.10.0 in their benchmark mode `-b`, one thread, in memory,
each file a frame of its own; brotli 1.2.0 by the wall clock of one run of
the tool over the files, so with its reading and writing). No zstd, lz4
or brotli crate with a compressor is used by the node today (brotli 7.0.0
is in the lock files, for package sites), so none was linked. The machine
is shared and was busy: sizes are exact, speeds moved by a factor of two
between runs and are for comparing rows, not for quoting. The last two
columns are for a block of 1,300 transfers; the hashes of section 2 cost
about 900 us for such a block (measured when the body was hashed in a
row; the tree adds three short hashes a transaction and was not measured
on this chain).

**The bench repeats itself more than a chain would**: its transfers are
among few accounts with few keys, and a transfer differs from another in a
few bytes. The ratios of the transactions are an upper bound. What does
not depend on that is the proofs.

A transfer is 344.0 bytes of block: 251.8 of transaction, 20.0 of
subjective data, 72.0 of proofs (a signature of 64 bytes and its lengths).
Without proofs 272.0.

Each block compressed alone, as it would be stored or sent:

| Part | Codec | Bytes a transfer | After | Ratio | Compress MB/s | Decompress MB/s | Compress us a block | Decompress us a block |
|---|---|---|---|---|---|---|---|---|
| full | zstd-1 | 344.0 | 91.7 | 3.75 | 468 | 806 | 955 | 554 |
| full | zstd-3 | 344.0 | 90.2 | 3.82 | 317 | - | 1410 | - |
| full | zstd-9 | 344.0 | 80.4 | 4.28 | 46 | 3261 | 9807 | 137 |
| full | lz4-1 | 344.0 | 114.8 | 3.00 | 1383 | 5076 | 323 | 88 |
| full | brotli-4 (CLI) | 344.0 | 86.5 | 3.98 | 76 | 1384 | 5908 | 323 |
| stripped | zstd-1 | 272.0 | 21.5 | 12.64 | 857 | 1738 | 413 | 203 |
| stripped | zstd-3 | 272.0 | 20.9 | 13.02 | 629 | 2166 | 562 | 163 |
| stripped | zstd-9 | 272.0 | 11.2 | 24.25 | 209 | - | 1692 | - |
| stripped | lz4-1 | 272.0 | 42.6 | 6.39 | 1955 | 8477 | 181 | 42 |
| stripped | brotli-4 (CLI) | 272.0 | 16.9 | 16.10 | 177 | 1267 | 1998 | 279 |
| transactions | zstd-1 | 251.8 | 15.6 | 16.11 | 1402 | 2708 | 233 | 121 |
| transactions | zstd-3 | 251.8 | 15.3 | 16.48 | 1212 | 2807 | 270 | 117 |
| transactions | zstd-9 | 251.8 | 5.7 | 44.24 | 300 | 8754 | 1093 | 37 |
| transactions | lz4-1 | 251.8 | 34.5 | 7.30 | 2467 | 9016 | 133 | 36 |
| transactions | brotli-4 (CLI) | 251.8 | 11.7 | 21.60 | 110 | 357 | 2968 | 916 |
| subjective | zstd-1 | 20.0 | 5.2 | 3.87 | 494 | 894 | 53 | 29 |
| subjective | zstd-3 | 20.0 | 5.1 | 3.91 | 367 | 904 | 71 | 29 |
| subjective | zstd-9 | 20.0 | 5.1 | 3.91 | 71 | - | 366 | - |
| subjective | lz4-1 | 20.0 | 8.0 | 2.52 | 1190 | 6279 | 22 | 4 |
| subjective | brotli-4 (CLI) | 20.0 | 4.8 | 4.16 | 16 | 64 | 1576 | 409 |
| proofs | zstd-1 | 72.0 | 70.3 | 1.02 | 798 | 1127 | 117 | 83 |
| proofs | zstd-3 | 72.0 | 70.2 | 1.03 | 617 | 1396 | 152 | 67 |
| proofs | zstd-9 | 72.0 | 68.9 | 1.05 | 83 | 6500 | 1133 | 14 |
| proofs | lz4-1 | 72.0 | 72.2 | 1.00 | 3862 | 23103 | 24 | 4 |
| proofs | brotli-4 (CLI) | 72.0 | 69.0 | 1.04 | 50 | 307 | 1880 | 305 |

Blocks compressed sixteen to a frame:

| Part | Codec | Bytes a transfer | After | Ratio | Compress MB/s | Decompress MB/s | Compress us a block | Decompress us a block |
|---|---|---|---|---|---|---|---|---|
| full | zstd-1 | 344.0 | 90.0 | 3.82 | 1584 | - | 282 | - |
| full | zstd-3 | 344.0 | 80.0 | 4.30 | 688 | - | 650 | - |
| full | zstd-9 | 344.0 | 76.3 | 4.51 | 113 | - | 3944 | - |
| full | lz4-1 | 344.0 | 114.8 | 3.00 | 846 | 8162 | 529 | 55 |
| full | brotli-4 (CLI) | 344.0 | 83.9 | 4.10 | 79 | 2426 | 5682 | 184 |
| stripped | zstd-1 | 272.0 | 19.1 | 14.21 | 2245 | 2900 | 158 | 122 |
| stripped | zstd-3 | 272.0 | 13.2 | 20.54 | 1199 | 4069 | 295 | 87 |
| stripped | zstd-9 | 272.0 | 8.6 | 31.70 | 217 | 6818 | 1630 | 52 |
| stripped | lz4-1 | 272.0 | 42.5 | 6.40 | 2382 | 9706 | 148 | 36 |
| stripped | brotli-4 (CLI) | 272.0 | 14.7 | 18.48 | 238 | 1589 | 1489 | 222 |
| transactions | zstd-1 | 251.8 | 14.1 | 17.88 | 1631 | - | 201 | - |
| transactions | zstd-3 | 251.8 | 9.0 | 28.13 | 1657 | 4336 | 198 | 76 |
| transactions | zstd-9 | 251.8 | 5.0 | 50.53 | 183 | 7702 | 1785 | 42 |
| transactions | lz4-1 | 251.8 | 34.4 | 7.33 | 2187 | 7804 | 150 | 42 |
| transactions | brotli-4 (CLI) | 251.8 | 10.5 | 23.88 | 232 | 1294 | 1413 | 253 |
| subjective | zstd-1 | 20.0 | 3.3 | 6.05 | 599 | 1431 | 43 | 18 |
| subjective | zstd-3 | 20.0 | 3.1 | 6.49 | 474 | 1593 | 55 | 16 |
| subjective | zstd-9 | 20.0 | 3.3 | 6.12 | 94 | 1396 | 278 | 19 |
| subjective | lz4-1 | 20.0 | 6.2 | 3.25 | 1140 | 7379 | 23 | 4 |
| subjective | brotli-4 (CLI) | 20.0 | 3.3 | 6.08 | 47 | 76 | 553 | 342 |
| proofs | zstd-1 | 72.0 | 70.0 | 1.03 | 730 | 1487 | 128 | 63 |
| proofs | zstd-3 | 72.0 | 67.5 | 1.07 | 232 | 3824 | 403 | 24 |
| proofs | zstd-9 | 72.0 | 67.5 | 1.07 | 72 | 5231 | 1307 | 18 |
| proofs | lz4-1 | 72.0 | 72.2 | 1.00 | 2588 | 24374 | 36 | 4 |
| proofs | brotli-4 (CLI) | 72.0 | 68.9 | 1.05 | 83 | 418 | 1133 | 224 |

brotli at 11 compresses at about 0.4 MB/s (a second and more for one
block): not for a block that is being produced. Its ratios, on the first
32 blocks only (`each block`, `16 blocks`):

| Part | Stored as | Ratio |
|---|---|---|
| full | each block | 4.61 |
| full | 16 blocks | 4.75 |
| stripped | each block | 32.92 |
| stripped | 16 blocks | 40.86 |
| transactions | each block | 52.87 |
| transactions | 16 blocks | 66.42 |
| subjective | each block | 6.17 |
| subjective | 16 blocks | 8.11 |
| proofs | each block | 1.09 |
| proofs | 16 blocks | 1.10 |

(zstd at 19 on the same 32 blocks: 4.48, 29.9 and 50.1 for the whole
block, the block without proofs and the transactions, at 0.5 to 0.8 MB/s.)

What the numbers say:

- **The proofs do not compress**: 72.0 bytes to 70.2 at best for a block
  alone (signatures are random bytes; what goes is the lengths), and lz4
  makes them longer. Compressing the proofs section costs time for
  nothing. It should be stored and sent as it is.
- **The rest compresses well, and the proofs are then most of the block.**
  zstd at 3: a whole block 344.0 to 90.2 bytes a transfer, of which the
  proofs are 70; a block without proofs 272.0 to 20.9. So the two changes
  multiply: a node that takes blocks without proofs and compresses them
  has 6 % of the bytes of a whole block as it is today (20.9 of 344.0),
  where either alone leaves 79 % (no proofs) or 26 % (compressed).
- **Sections do not need separate streams for the ratio.** The three
  sections compressed apart at zstd 3 are 15.3 + 5.1 + 70.2 = 90.6 bytes,
  the whole block in one stream 90.2: zstd finds nothing in the proofs
  either way. What sections give is that the proofs can be left out of the
  compressor (and of the stream) entirely, which saves its time on a fifth
  of the bytes.
- **Across blocks there is more to find, for small gain at this size.**
  Sixteen blocks a frame at zstd 3: 20.9 to 13.2 bytes a transfer without
  proofs. A dictionary trained on the transactions sections of other
  blocks (zstd `--train`, 1 MiB, even blocks to train and odd blocks to
  test): 16.2 to 20.8 at level 3, nothing at level 1. A block of 1,300
  transfers is itself enough history for the compressor. For small blocks
  it is not: the same sections cut into pieces of 4 KiB (a dozen
  transfers), each compressed alone, are 7.9 at level 3 and 13.3 with a
  dictionary of 110 KiB. A dictionary or a frame of several blocks is for
  a chain of small blocks, and both make a block unreadable without
  something else (the dictionary, or its neighbours), which a block log
  read by number and a feed of single blocks do not want. Not recommended
  first.
- **Speed.** lz4: 0.2 to 0.3 ms to compress a block, under 0.1 ms to
  decompress, ratio 3.0 (6.4 without proofs). zstd at 1 and 3: 0.3 to 1.4
  ms and ratio 3.8 (13 without proofs); 0.1 to 0.5 ms to decompress. zstd
  at 9: 2 to 10 ms for ratio 4.3 (24 without proofs). So zstd at a low
  level costs about what the hashes cost, and decompression is a fraction
  of it.
- **Blocks of other kinds.** The fifteen blocks that boot the chain (61.6
  MB, mostly service code and site files, some of them compressed
  already): zstd 1 1.83, zstd 3 2.09, zstd 9 2.25, lz4 1.53, brotli 4
  2.21, brotli 11 2.44; zstd 3 at about 400 MB/s. Ten later blocks of the
  bench carry 150 transactions of 120 KB each that hold bytes that do not
  compress: 1.00 at every codec. A stored or sent block needs a way to
  say "as it is" for such a block.

**Where it could sit**, neither touching what is hashed or signed:

- *The block log.* (Built since: section 11. The node does not inflate
  beneath the natives; R5 changed.) Written in `BlockContext::write_revision`
  (`rust/node/psinode-native/src/block_context.rs`, the `kv_put` of
  `DbId::BlockLog`) and by the snapshot loader (`fork_db_snapshot.rs`);
  read in `fork_db.rs` (`kv_get::<Block, _>(DbId::BlockLog, ..)`, five
  places) and **by services**, which read the rows with the key-value
  natives (R5). So the rows cannot simply become compressed bytes: either
  the natives give the block log's values uncompressed (compression
  beneath the database's interface, in the storage engine or in the node's
  `kv_get`/`kv_put` for that database), or R5 changes. The write is on the
  thread that executes blocks: at zstd 1 to 3 about a millisecond a block
  of 1,300 transfers if done there, next to 0.9 ms of hashes; it can be
  moved off that thread only if the block log write is (it is part of the
  block's commit today). Skip the proofs section in the compressor.
- *The peer connection.* `Node::async_send_next`
  (`rust/node/psinode/src/blocknet.rs`) sends a `BlockMessage` with the
  stored bytes, or the re-encoded block without proofs; `recv_block`
  takes it. Compression here is per connection and would be said in
  `InitMessage` (R4) like `proofs` (or be WebSocket's own per-message
  compression, negotiated in the upgrade). A producer sends the same block
  to every peer: compress once per form (with and without proofs), not per
  peer, and on the connection's writer, not on the node's thread. The
  receiver decompresses before R7, which is over the uncompressed bytes.
- If both are wanted, one compressed form of a block can serve both: what
  is stored is what is sent to a peer that takes the same form.

## 11. The stored block (not consensus; a format)

The block log (`DbId::blockLog`) has one row for each block, key the block
number (four bytes, most significant first, as before). The row's value is
the block in this form. Ids, hashes and signatures are not over it: they
are over the bytes sections 1 and 2 define. But both nodes write it and
every reader of the block log reads it, services too (R5), so it is
defined as a wire format is.

```
row  = 01                             the form
       le32(n) header                 the PSSZ of the BlockHeader, n bytes
       proofHash                      32 bytes, the Block's member
       part                           transactions:   the PSSZ of vector<nested<Transaction>>
       part                           subjectiveData: the PSSZ of vector<vector<bytes>>
       part                           proofs:         the PSSZ of vector<vector<bytes>>

part = 00                             absent
     | 01 le32(n) bytes               as it is: n bytes
     | 02 le32(n) le32(m) bytes       deflated: m bytes here, n bytes when inflated
```

`le32` as in section 2. "Deflated" is a raw deflate stream (RFC 1951): no
zlib or gzip wrapper, no checksum, no dictionary. A part's bytes, as they
are or once inflated, are the PSSZ of that member of `Block` (section 1),
the same bytes that are inside the block's PSSZ.

**S1.** The first byte is `01`. A row that begins otherwise is not a
stored block. A block as it was stored before, its PSSZ, is refused: no
row of that form is read.

**S2.** The header is plain and at a fixed place: bytes 5 to 5 + n of the
row. A reader that wants the header (a block's id, `previous`, a scan of
headers) inflates nothing.

**S3.** The transactions part and the subjective data part are each `01`
or `02`, never `00`. The proofs part is `00` exactly when the block has no
proofs section (`Block.proofs` absent: a node without proofs, section 5; a
header-only block), and otherwise `01` or `02`.

**S4.** A reader accepts `01` and `02` for every part, whatever wrote
them. A writer chooses for each part, and may store any part as it is
(`01`) for any reason: because it does not shrink, because it does not
look like it would, because the writer has no time. `02` only makes sense
where it is shorter. **Two rows of
one block need not be the same bytes**: the level, the compressor and the
choice of `01` or `02` are the writer's, and are not recorded. Only the
inflated parts matter. Nothing may compare, hash or sign rows of the block
log as bytes (S7).

**S5.** A row is all of one stored block, or it is refused: it ends in the
middle of anything; bytes follow the last part; a part's kind is not 0, 1
or 2; a deflated part does not inflate to exactly the `n` it says (the
stream ends before, goes on after, or does not use all `m` bytes); the
header is not a `BlockHeader`; a part is not the PSSZ of its member; the
three sections differ in length (R6). A reader must not allocate `n` bytes
on the row's word before the stream has produced them. The Rust library's
error is `block log row is not a stored block: ` and which of these.

**S6.** What the Rust node writes: deflate at level 3 (the `flate2` crate
of its lock file) for the transactions and the subjective data, each
tried if longer than 64 bytes and kept if at least 5 bytes shorter;
the proofs always `01` (signatures do not compress: section 10). A part
longer than 1 MiB is probed first (three pieces of 16 KiB, from its start,
middle and end, deflated at level 1) and stored as it is unless they
shrink by a tenth. This is
its choice and can change without anything else changing.

**A row may be rewritten in place, in another form of the same block, by
its node at any time.** The Rust node does: it writes a block's row with
every part as it is (`01`) in the block's own commit, a worker thread
deflates it afterwards, and the row is replaced in the commit of a later
block (usually the next). A block that came from a peer in compressed
parts (section 12) is written once, in those parts. A row may also stay as it was written for good
(the node stopped first, the worker was behind, nothing shrank). So a
reader reads a row each time it wants the block and keeps nothing that
depends on which form it found: not the row's length, not an offset into
it past the header (S2 holds in every form). The block read is the same
block either way. With `block-log-compression = off` (command line or
config file, the Rust node only) no row is rewritten, and the rows of the
blocks the node made or was sent as they are stay `01`. The design and its bounds are in `rust/node/psinode-native/NOTES.md`,
"The block log is compressed behind the block thread".

Measured with the node's own code (`block_sections_measure`, the same 214
blocks; a block is 1,360 transfers on average):

| | Bytes a transfer | Of the block's bytes |
|---|---|---|
| the block, with proofs (its PSSZ, what the log held) | 344.0 | |
| its row | 86.7 | 25.2 % |
| the block without proofs | 272.0 | |
| its row | 14.7 | 5.4 % |

A block to its row: 395 us; a row to its block: 292 us (the hashes of the
same block: 1,198 us on the same run). For the fifteen boot blocks (4.1 MB
each on average): rows 55.1 % of the blocks, 44 ms a block to store, 6 ms
to read. For the ten blocks of incompressible payloads (1.8 MB each): rows
100.0 %, and 28 ms a block spent finding that out. In a live run of three
nodes (the boot blocks and 41 signed transactions, 15 blocks) each node
spent 34 to 37 ms a block storing blocks, the longest 118 to 126 ms (the
first boot block, 11 MB), write included. (Those numbers are from before
the probe.)

With the probe: the ten incompressible blocks 29 ms to 1.3 ms a block,
their rows the same; the boot blocks 46 ms to 27 ms a block, their rows
55.1 % to 55.3 % of the blocks (a part or two of them now stored as it
is); the transfer blocks unchanged in size and time (their parts are
under 1 MiB; with the probe from 256 KiB on they paid 80 us a block for
it). In the live run 22 to 26 ms a block, the longest still 116 to 119 ms
(the first boot block compresses, so it is compressed). Deflate at level 1
for parts above 1 MiB was measured and not taken: on the boot blocks 24 ms
a block against 46, for rows of 63.7 % against 55.1 % (16 % longer), which
is more than a few percent. So: for blocks of transfers the cost on the
block thread is a third of what the hashes cost; a block of megabytes that
compresses still costs tens of milliseconds there. (All of the above is
with the row deflated on the block thread, as it first was.)

With the row written as it is and deflated on the worker (same tool, same
blocks): the block thread makes the row in 46 us a transfer block where it
spent 398; 237 us a boot block where it spent 31,762; 93 us a block of
incompressible payloads where it spent 1,351. The worker spends what the
block thread did (334 us, 33 ms, 1.7 ms a block). The rows end the same
size. What it costs is writing: each block's bytes are written once as
they are and once deflated, 1.25 times the block for transfers and 1.55
times for the boot blocks, where the block thread deflating wrote 0.25 and
0.55. In the live run (boot blocks and a few transactions, 21 blocks,
37.5 MB): 0.9 to 1.6 ms a block on the block thread to make and put the
row (the longest 5 to 10 ms, the 11 MB block) and 0.2 to 0.7 ms a block to
put the replacement, against 22 to 26 ms and 116 to 119 ms before; rows
replaced one block later on average, two at most; 51.5 MB written for
20.5 MB of rows.

**S7. Where blocks cross between nodes they are not rows.** Checked in the
Rust node; each must hold in the C++ node too.

| Where | What it carries or compares | Form |
|---|---|---|
| The state checksum (`StateChecksum`, `on_state_checksum`, the snapshot signatures) | the roots of the service and native databases (0 and 2) only | the block log is not in it; nothing to do |
| `BlockMessage`, `BlockHeaderMessage`, snapshot messages between peers | `SignedBlock` | PSSZ (section 1); the node inflates the row and packs the block (`ForkDb::get`) |
| A snapshot file (`psibase create-snapshot`, with or without `--blocks`) | rows of the block log | **the PSSZ of the `Block`, as before**: the writer inflates each row (`create_snapshot.rs`, `write_db` and `header_only`), the loader stores each block in its own form (`load_snapshot.rs`). A file is the same bytes whichever node wrote it. |
| `psinoder --dump-state` with database 3 | rows of the block log | the PSSZ of the `Block` (`status.rs`); the default dump is databases 0 and 2 |
| `truncate-block-log` | whether a row holds more than its header | compares blocks, not rows |
| State deltas | the writes to the `service` and `native` databases | the block log is in no delta (`header-v2.md`, section 5); the rewriting of a row is not a write a delta sees |

A program that reads rows directly from a node's database (a service, the
tester's `kvGet` of the block log, a tool that opens the store) reads this
form.

**Vectors** (`vectors/block-sections.json`). Each block of `blocks` has
`storedPlain` and `storedPlainWithoutProofs`: the block's row and the row
of the block without proofs, every part `01`. A writer that compresses
nothing writes exactly these bytes, and any reader gets `block` (or
`blockWithoutProofs`) back from them, and the header from bytes 5 on.
`stored` is a block whose parts deflate: `block` (its PSSZ), `row` (as the
Rust library wrote it: parts `02`, `02`, `01`; another writer's bytes may
differ, and a reader must get `block` from it) and `rowPlain`. `notStored`
is rows a reader refuses, each with `why`: the block's PSSZ, a row cut
short, a row with a byte after its last part, a row of another form, an
empty row. The Rust reader is the vectors test of section 8; the unit
tests of the pair are in `rust/psibase/src/block_store.rs`.

**The codec, measured in the process** (one thread, the transactions and
subjective data parts of each block compressed alone, fastest of three
runs; the 214 transfer blocks of section 10, 271.8 bytes a transfer before;
times for a block of 1,300 transfers; `rust/psibase` crates brotli 7.0.0,
flate2 with miniz_oxide, zstd 0.13 with libzstd 1.5.7 in a scratch
program):

| Codec | Bytes a transfer | Ratio | Compress us a block | Decompress us a block | Boot blocks: ratio, compress MB/s |
|---|---|---|---|---|---|
| deflate 1 | 22.0 | 12.4 | 248 | 249 | 1.67, 148 |
| **deflate 3** | **13.0** | **20.9** | **662** | **175** | 1.84, 60 |
| deflate 6 | 11.6 | 23.4 | 982 | 173 | 1.88, 29 |
| brotli 1 (window 4 MiB) | 46.4 | 5.9 | 1199 | 810 | 1.55, 124 |
| brotli 2 | 19.1 | 14.2 | 799 | 282 | 1.99, 151 |
| brotli 3 | 19.9 | 13.6 | 788 | 264 | 1.98, 142 |
| brotli 4 | 18.1 | 15.0 | 929 | 236 | 2.18, 99 |
| brotli 5 | 8.1 | 33.4 | 1671 | 157 | 2.25, 46 |
| zstd 1 | 20.8 | 13.1 | 227 | 113 | 1.83, 743 |
| zstd 3 | 20.4 | 13.3 | 247 | 118 | 2.10, 417 |

Who has what: zlib is linked by the C++ node and built for the C++ wasm
services (`wasm/CMakeLists.txt`); `flate2` is a dependency of `rust/psibase`
already, for the Rust node and Rust services. brotli is in `rust/psibase`
and a service (`BrotliSvc`) but in no C++ code. zstd is in nothing. So
deflate is the codec all three have, and by the rule (not more than about
1.5 ms a block on the thread that executes blocks, not more than 1.5 times
larger than the alternative) it wins outright: at level 3 it is 0.66 ms
and the smallest of all but brotli 5, which is over the time. What another
codec would buy: zstd 1 is three times faster to compress (0.23 ms) for
1.6 times the bytes; brotli 5 is 0.6 times the bytes for 2.5 times the
time. On the boot blocks (service code and site files) deflate is the
slowest and the largest of the three by a little; those are fifteen blocks
of a chain's life. As everywhere in section 10, the bench repeats itself
more than a chain would.

## 12. Blocks sent in compressed parts (not consensus; the peer protocol)

A block's parts are compressed once, by the node that first has the
block, and go from node to node and into each node's block log as those
bytes. A node inflates a block to check and execute it; it does not
compress a block it was sent compressed. Ids, hashes and signatures are
over what sections 1 and 2 define, as before: nothing here is signed.

```
BlockPartsMessage {              native type 47
    block:            bytes      Block in the stored block form (section 11):
                                 01, the header, proofHash, three parts
    signature:        bytes      SignedBlock.signature
    auxConsensusData: bytes?     SignedBlock.auxConsensusData
}
```

The frame is the type byte `2f` and the PSSZ of the record. Its log text
is `block parts: num=N id=ID bytes=B` (`B`: the length of `block`), with
` auxConsensusData` after it when that member is present. `BlockMessage`
(type 34) is unchanged, to the byte: a block that is not sent in parts is
sent as it was.

**W1. What is asked.** `InitMessage.compressed = true`: the node asks to
be sent every block as `BlockPartsMessage`. `false`: as `BlockMessage`.
What a node says is the same on all its connections and for as long as it
runs. The Rust node says `true` unless it is run with
`block-compression = off` (command line or config file, as
`block-proofs`).

**W2. What is sent is what the peer asked**, whatever the sender itself
asked: `BlockPartsMessage` to a peer that said `true`, `BlockMessage` to a
peer that said `false`, never the other. A node that said `false` and
receives a `BlockPartsMessage` refuses it (`block parts were not asked
for`) and closes the connection. Which sections a block is sent with is
section 4's table in both forms: to a peer that said `proofs = false` the
proofs part is `00` (the row of section 11 with its last part replaced by
`00`; the other parts are the same bytes), and a sender without the proofs
sections sends a peer that said `proofs = true` nothing.

**W3. A sender waits for the compressed parts.** To a peer that asked for
them, a block is not sent before its parts are in the form the sender
keeps them in: compressed, or as they are because the compressor found
that they do not shrink (S6: a part of 64 bytes or less, a part that
does not get 5 bytes shorter, a long part that the probe gives up on).
There is no limit of time after which the block goes as it is. The wait
holds only that peer's blocks: other peers, other messages to that peer,
the thread that executes blocks and the consensus timers do not wait.
Blocks to one peer stay in order.

**W4. The parts are kept as they came.** A node that takes a block from a
`BlockPartsMessage` keeps `block`'s bytes: they are the row it writes to
its block log, once, in the block's own commit (section 11: no second
write for such a block), and they are what it sends to its own peers that
asked for compressed blocks. It does not inflate and compress again, and
it does not compress a part that came as it is (`01`): the sender's word
that it does not shrink is taken. For a peer that asked for blocks as
they are, it sends the `BlockMessage` of the block it inflated. So of two
nodes that got a block over different paths from its producer, both have
the producer's parts.

**W5. What a receiver checks, in this order**, and it is the whole of the
defence: a node trusts nothing about the parts.

1. `block` is read as a stored block's outline (S1, S5: the form byte,
   the header's length, 32 bytes, three parts, nothing after) without
   inflating anything. The lengths the three parts say they have when
   inflated (`n`; of an absent part, 0) are added. If the sum is more than
   16 MiB (16,777,216: the most a frame may be, so the most a
   `BlockMessage` could have carried) the block is refused.
2. Each deflated part is inflated, to exactly the `n` it says and with all
   of its `m` bytes used (S5). No buffer of `n` bytes is made on the part's
   word: output is taken up to `n + 1` bytes and no further.
3. The parts are read as the PSSZ of their members, and the three sections
   must be of one length (R6).
4. The block they make is taken as any block is: its body is held to its
   header's `trxHash` before anything else (R7), then section 3.

A block that fails 1 to 3 is refused with `block parts are not a block: `
and the reason (the texts of S5; for 1, `its parts say they are longer
than a block may be`), and the connection is closed, as for any block that
is refused. Until 4 has passed nothing of the parts is kept, stored or
sent on. Section 5's rule for the proofs holds: a node that said
`proofs = true` refuses a block whose proofs part is `00`.

**W6. A node that receives a block it has** drops the parts and keeps
what it had.

**W7. Where the first compression happens.** The node that produces a
block, or takes it from a `BlockMessage` (its peer did not have it
compressed, or the node itself asked for blocks as they are), compresses
it once, off the thread that executes blocks, for both uses: its block log
(section 11: the row is written as it is and replaced) and its peers. In
the Rust node that is one worker and one result for each block, keyed by
the block's id. For a block that is only in the block log, the row there
is what is sent if it is compressed or has nothing to compress; else the
worker makes it first (W3 holds).

Vectors (`blockParts` in the vector file): one signed block as its
`BlockMessage` frame and as `BlockPartsMessage` frames with deflated
parts, with the parts as they are, and without proofs; five frames that
are refused, each with the limit it is refused under and the reason.

