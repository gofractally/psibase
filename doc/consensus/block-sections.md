# Block sections: what a block's body is and how its header names it

A block's header no longer holds a Merkle root of its transactions. It holds
`trxHash`, one hash made of two: one over what a node needs to compute the
state, one over the proofs that the transactions were authorized. The body
is three parallel sections, and the proofs section can be left off a block
without changing the block. This file is the definition both nodes
implement. The vectors are in `vectors/block-sections.json`.

Status: the Rust node implements all of it but section 7. The C++ node has
the Merkle root (`TransactionInfo`, `BlockContext.cpp`), and no chain made by
one node is accepted by the other until it implements this too.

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
    eventMerkleRoot: Checksum256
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
duplicates, for the verify services, for traces). No hash of one
transaction is part of the header's hash.

All of a transaction's subjective data is needed to compute the state. An
item is the value a subjective call returned to the transaction when the
producer ran it (`TransactionContext::callSubjective`). Today a signed
transaction has two: what `transact` asks of `cpu-limit` around it, the
8 bytes of CPU time it is then billed for (`getCpuTime`) and the empty
result of `setCpuLimit`. A node that executes the block does not make the
call: the call returns the recorded item, and a transaction that has not
read every item, or wants one more, fails. Nothing in the section can be
left off for a node that executes blocks: an item that holds no bytes still
says that a call was made there.

A proof is not read by the execution of a transaction. It is given to the
claim's verify service, in a context of its own, before the transaction
runs, and nothing a service does in a transaction can see it. So the state
a block leads to does not depend on the proofs section.

## 2. The hashes

`le32(n)` is the four bytes of the 32-bit number `n`, least significant
first. For a list of byte strings `v`:

```
list(v) = le32(number of items of v)
          then, for each item in order: le32(length of the item), the item
```

For a block with transactions `0 .. n-1`, with `T[i]` the bytes of entry
`i` of `transactions`, `S[i]` entry `i` of `subjectiveData` and `P[i]` entry
`i` of `proofs`:

```
executionHash = SHA-256( for i in 0 .. n-1:  le32(length of T[i])  T[i]  list(S[i]) )
proofHash     = SHA-256( for i in 0 .. n-1:  list(P[i]) )
trxHash       = SHA-256( executionHash  proofHash )          // 64 bytes
```

- A block without transactions hashes nothing twice: `executionHash` and
  `proofHash` are both the SHA-256 of the empty string, and `trxHash` is the
  SHA-256 of those 64 bytes. There is no special case.
- Each hash is over a sequence of items that each say how long they are, so
  no two bodies give the same bytes to hash, and no item of one transaction
  can be read as part of another.
- Each hash can be fed one transaction at a time, in the order the
  transactions are applied. A producer feeds a transaction to both hashes
  at the moment the transaction joins the block it is building; a
  transaction that failed, was deferred or was undone was never fed.
  Finishing a block hashes 64 bytes.
- `executionHash` is not stored anywhere. `proofHash` is a member of
  `Block`. `trxHash` is in the header and so in the block id.

The hashes do not depend on execution: a node can check them before it
executes anything.

## 3. What a node checks

A node that has a block with its three sections:

1. computes `proofHash` from the proofs section and refuses the block if it
   is not the block's `proofHash` (`proofHash is not the hash of the proofs
   section`);
2. computes `executionHash` from the other two sections, and `trxHash` from
   the two hashes;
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
    version: u32      // 1
    proofs:  bool
}
```

Native type 1, as before; the protocol version is 1. Its log text is
`init: version=V proofs=true|false`. The frame is the type byte and the
PSSZ of the record, seven bytes:

```
01  05  01 00 00 00  01      proofs = true
01  05  01 00 00 00  00      proofs = false
    |   |            proofs
    |   version, least significant byte first
    the size of the record's fixed part
```

The frame as it was before was `01 04 00 00 00 00` (version 0, no
`proofs`). A node that receives an `InitMessage`
of another version closes the connection with the close code `error`, as
before. The message of version 0 was one member shorter, so a node of
version 0 fails to decode this one and a node of version 1 fails to decode
that one: each closes the connection, and neither sends the other a block.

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
  any node does.);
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
hex; `time` is decimal text, in microseconds.

| Member | |
|---|---|
| `transactions` | for each: `transaction` (the packed bytes), `id`, `subjectiveData` and `proofs` (the items) |
| `executionPreimage`, `executionHash` | what section 2 hashes for the first two sections, and its SHA-256 |
| `proofPreimage`, `proofHash` | the same for the proofs section |
| `trxHash` | the SHA-256 of the two hashes |
| `previous`, `blockNum`, `time`, `producer`, `term`, `commitNum`, `consensusState` | the header's other members (`eventMerkleRoot` zero, the optional ones absent) |
| `header` | the PSSZ of the header |
| `blockId` | the id |
| `signedBytes` | what the producer signs: `00 ce a8 42`, then the id |
| `signature` | the `SignedBlock`'s signature (six bytes of no meaning) |
| `block`, `signedBlock` | the PSSZ of the `Block` and of the `SignedBlock`, with the proofs section |
| `blockWithoutProofs`, `signedBlockWithoutProofs` | the same without it |

`init`: the two `InitMessage` frames, `proofs` true and false: `version`,
`proofs`, `frame` (the type byte, then the PSSZ) and `log`.

A reader builds each block from `transactions` and the header's members,
finds the two preimages, the three hashes, the header, the id and the four
encodings, decodes each encoding and encodes it back to the same bytes, and
finds that the block without its proofs section has the same id.

`initBefore`: the frame of the `InitMessage` as it was before
(`01 04 00 00 00 00`). A reader finds that it does not decode.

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
no items and fed to `executionHash` as `00 00 00 00` after the
transaction's bytes. An item of no bytes is fed as `00 00 00 00` in its
place in the list (a count of one more, then a length of zero): a call
that returned nothing is not the same as no call.

- In a `SignedTransaction` (what a client pushes, what a service is called
  with) `subjectiveData` is still optional. A pushed transaction has it
  absent: one that has it present is refused, as before. When a producer
  applies a transaction, the block's entry is the list of what the
  transaction's subjective calls returned, empty if there were none.
- When a node executes a block, transaction `i` runs with `subjectiveData`
  present and equal to entry `i`. "Missing subjective data" cannot happen
  for a transaction of a block; what can is `block sections differ in
  length` (R6).

V: block 3, transaction 1 (no subjective data: its part of
`executionPreimage` ends `00000000`); block 3, transaction 3 (an item of no
bytes); every transaction of block 4.

**R3. The first block has no special case.** The block that boots a chain
(block 2, `previous` zero) has the same three sections and the same hashes.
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
from 0 to 1. Nothing is on the WebSocket upgrade and there is no new type
number. A node of the protocol before and a node of this one each fail to
decode the other's first frame (and would refuse the version if they did)
and close the connection; no block passes between them. The rest is
section 4.
V: `init` (`01050100000001`, `01050100000000`), `initBefore`
(`010400000000`, which does not decode).

**R5. Services see the sections.** The block a service can read is the row
of the block log (`DbId::blockLog`, key the block number), and the row is
the PSSZ of `Block` as section 1 defines it, with the proofs section if the
node has it. The node assembles no view of it as a list of
`SignedTransaction`. Reasons:

- A service reads the block log with the key-value natives, as bytes. A
  view would be a second encoding of every block, made at each read or
  stored beside the first; the node would then keep, and both nodes would
  have to agree on, two forms of one block.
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

A program that wants transaction `i` as a `SignedTransaction` puts it
together from entry `i` of each section; on a node without the proofs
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
| block log rows as `Block` | `packages/user/Explorer/src/Explorer.cpp` (`blockLog()`, `BlockQuery::transactions`, the transaction search) | yes: read the sections; `proofs` null without the section |
| the same, in a test | `packages/user/Explorer/test/Explorer-test.cpp`, `packages/psibase_tests/test/test_subjective.cpp` (`kvGet<Block>` then `pushBlock`), `packages/psibase_tests/test/test_service_count.cpp` | rebuilt against the new `block.hpp`; `test_service_count` reads `transactions[i]` |
| Explorer's GraphQL | `packages/user/Explorer/plugin/src/block_log.rs` (`trxMerkleRoot`, `transactions { ... proofs }`), `ui/src/lib/types.ts`, `ui/src/pages/block-detail.tsx`, `ui/src/components/{blocks-table,global-search}.tsx`, `ui/src/store/live-chain.ts` | the header member's name; the rest only if the GraphQL shape changes |
| Explorer's plugin, from another package | `packages/deprecated/Homepage/plugin/explorer`, `packages/deprecated/Homepage/ui/src/hooks/use-explorer-chain.ts` | follows Explorer |
| block log rows as bytes | `packages/system/Db/src/Db.cpp`, `packages/system/VirtualServer/service/src/tests/differential.rs` | no |
| `SignedTransaction` only | `rust/psibase/src/tester.rs`, `rust/node/psitest/src/host.rs`, `packages/system/Transact` plugins, `packages/user/Supervisor/ui/src/host/transaction.ts`, service tests under `packages/` | no |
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
   `executionHash` is computed from `transactions` and `subjectiveData`;
   `proofHash` is computed from `proofs` if the section is there and must
   equal the block's `proofHash` member, else the member is taken as it
   came; and `SHA-256(executionHash proofHash)` must equal the header's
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

The check is the same hashing as section 2, once over the sections: on the
bench chain (section 10) it took as long as feeding the two hashes during
execution, within 1 % (about 0.7 us a transfer, 900 us for a block of
1,300, on a quiet machine). A node does not hash a body twice: a block
that passed the check is executed without feeding the hashes again, and
the header it writes has the `trxHash` and the block the `proofHash` that
were checked. That is safe because execution runs every transaction of
exactly those sections, in order, or fails the block. A block that did
not come through this check (one read back from the block log, one a
producer builds) is hashed as it is executed or built.
V: any block of `blocks`, altered in one byte of `transactions`, of
`subjectiveData` or of `proofs`, or in its `proofHash` member, or with a
section one entry short, fails the check with the same header and id; the
Rust tests alter each (`rust/node/psinode/tests/block_proofs.rs`,
`rust/node/psinode-net/tests/block_sections.rs`).
