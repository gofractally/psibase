# Merkle service: what this branch implements

gofractally/psibase#2447. The design is the design book's: `psibase/events.md`
(the merkle service, the leaf, the key index, how long a proof is kept),
`services/relay.md` (what consumes a proof) and `psibase/privacy.md` (who is
shown what). This file says which part of those pages is built here, in
which phase, and every difference from them with its reason. The caller's
view is [`INTERFACE.md`](INTERFACE.md); the bytes are
[`RECEIPT-FORMAT.md`](RECEIPT-FORMAT.md).

## Phase

**Phase 1** of events.md, "Order of implementation": the index service runs
on the chain thread, each event as it is emitted. Here that is a
cross-service call, `merkle.emit(thread, key, value, days)`, standing for the
index request `emitEvent(gas, thread, service, key, value)` until the node
has it.

Checked against phase 1's rules:

| Rule | Here |
|---|---|
| The same leaf as phase 2 | Yes: (emitter, key, value), nothing else (PB-E18). The emitter is `getSender()`, never an argument |
| A partition never reads another's state | One partition (thread 0); a request naming another is refused |
| Each partition keeps its own top root | **No.** The rows are in the `merkle` account's write-only tables in the chain's one store. Moving to an index thread's own root moves them |
| A transaction never reads what the index wrote in the same block | Yes for everything the service keeps: no action, its own included, reads it (write-only tables). The block's tree itself is read and appended in the transaction (difference 1) |
| Gas counted and failures recorded as in phase 2 | Not built: no gas, no record of failures. `days` stands where the stated gas will; nothing is charged |
| What `emit` returns | The leaf's place in its partition's tree, which a path proves (PB-E-O34, proposed). Provisional: an index thread can return it only if the chain thread numbers events (PB-E7), which it does not yet |

## What is built

| Part of the pages | Built |
|---|---|
| The leaf: emitter, key, value (PB-E18, settled) | Yes. Hash `sha256(00 ‖ pssz(Leaf))`, inner node `sha256(01 ‖ left ‖ right)` |
| The index keyed by (emitter, key, block number, event number); a key used again is a separate event; lookup by key gives the latest (PB-E20, settled) | Yes, in write-only tables |
| Queries: `proof(emitter, key)`, `proofAt(emitter, key, block, event)`, `events(emitter, key)` | Yes, without `changesKnown`: they give the event's path and its block's header (a receipt). `proofs`, `producerChanges`, `identity` are not built |
| The root in the block's header | Yes, in the same block: computed inside the transaction (difference 1) |
| Expiry at the block's time plus the days stated (PB-E16, settled) | Recorded with each event. **Nothing is dropped** (see the development state) |
| The rule for dropping (the owner's): before inserting a new event the index drops up to two expired ones, earliest first; no sweep, no timer | Written as the index's own code (`merkle_core::index`), over a store that is the index's own, and tested there. It does not run on a chain yet |
| Who is given a proof: anyone, with no session (privacy.md: public by declaration; the owner's decision) | Yes. `blockEvents(block)` lists a block's merkle events in full, for an explorer |
| A receipt and its check | `merkle_core::verify`: leaf, path, header's event root, block id. Pure; the same code in the query and the tests, and usable by a page's plugin |

## Differences from the pages, each with its reason

1. **Where the root is computed.** INTENDED (the pages, PB-E5 and E6, now
   being prototyped in the Rust node on its own branch): the merkle service
   runs on an index thread, the producer joins the index threads at the
   close, before the header is closed, and takes the root from the merkle
   service's thread into the header of the same block. CURRENT (this
   branch, phase 1): the block's tree is appended inside the transaction and
   `transact` writes its root to the status row after every transaction, as
   before this branch, because today's nodes close and sign a header before
   the indexer is given the block. The receipt is the same either way.
2. **Who holds the tree.** `merkle` does (gofractally/psibase#3769): it
   forms the leaf and puts its hash in the block's tree, one row of its
   own. `merkle` is the event indexer `transact` has registered: `transact`
   tells it of every block's start (`startBlock`) and asks it for the root
   as the last thing of every transaction (`saveMerkle`). `transact`
   also tells it when it becomes the indexer and when it is replaced
   (`indexerSet`, inside `regEvIdx`): while it is not the indexer it
   takes no event, since nothing would put its root in a header, and on
   being replaced it empties its tree. The install script opens the tree
   (`init`) and then registers, in that order: an account whose tree is
   not open refuses `indexerSet` and is not registered. The names a
   transaction calls are pinned in
   `doc/consensus/vectors/service-count.json`, where `merkle` stands in the
   place `events` had (counts unchanged). The row is written once in a
   transaction that put a leaf in the tree, at the save, and in no other:
   the row names its block, and in any other block the tree is empty.
3. **One partition, no combined root** (PB-E-O5 is not approved). The
   header's root is partition 0's tree root as it is.
4. **The count is not in the root** (PB-E-O30, proposed, not decided). A
   path therefore fits more than one place (the third of three leaves has
   the path of the second of two), which a test records. The root is behind
   one function (`merkle_core::partition_root`) and a receipt already
   carries the count, so adopting the proposal is that function.
5. **Paths are computed when asked,** from the block's kept leaf hashes, not
   stored per event when the block's tree is complete (PB-E-O20, not
   approved). Reason: nothing calls a service at the close of a block.
6. (None: the query service is the account `merkle+1`, as the pages have it.)
7. **Key length 64** is settled (PB-E-O28: a relay message's key, the packed
   chain id and number, is 40 bytes). **Days 1 to 30** are the pages'
   proposals (O17, O19), built as provisional limits.
8. **No tombstones.**
9. **The proof of the block is not built**: no range tree, no checkpoint
   leaf, no `BlockConfirm` or producer changes in what a query returns.
   A receipt proves the event is in a block with a given id. relay.md's
   `EventPath` is this receipt's `event` and `path` (with `partition` 0);
   its `CheckpointProof` and the range-root siblings of `EventsProof` are
   what remains to be added, from the node's own records and the range tree.
10. **Event numbers** are places among the block's merkle events, not among
    all its events (PB-E7): the chain thread does not number events.

## The SDK's emitter, and Tokens

- A service's declared merkle event (`#[event(merkle)]`, `Events::Merkle`),
  emitted through the generated emitter, gets the key **the event's name as
  a number, 8 bytes** (PB-E-O33, proposed) and one day. Consequence: every
  such event of that service is listed with its value and proof to anyone
  who asks. It suits only events meant for everyone.
- **Tokens' `proven`** goes through `merkle.emit`. Key: the token and the
  two beneficiaries (`tokens::proof_key`: token u32, the beneficiary the
  funds left, the beneficiary they are at; 20 bytes, little-endian), which
  both people and a relayer can compute. Value: the packed `proven` record
  (token, both addresses, amount, memo, data), in clear. Kept 30 days. The
  key does not tell one account's addresses apart: transfers between two
  accounts in one token are separate events under one key, each found by
  its block and place (`events`, `proofAt`).

## Who is given a proof (the owner's decision for now)

Merkle events are **public**. No audience, no parties, no unguessable keys.
A proof is fetched **without signing in**, because its reader is another
chain or a relayer, which cannot do a browser sign-in. So the `merkle`
account makes its host public at install (`http.setPublic`), and the
query service serves nothing but those queries: no page, no file. Asking for
a receipt therefore makes that transfer's facts public and provable to
anyone; the wallet must say so where a person asks for one and where an
address has a standing order. Named by the owner as a possible later
addition, not planned: an `Audience` on a merkle event, as UI events have,
with queries that then require a login.

## Development state

- **Nothing expires in practice.** Proofs are computed from the leaves phase
  1 keeps, and phase 1 keeps them for good: a transaction cannot read its
  own write-only rows, so it cannot find what to drop, and a second table of
  expiries in objective state is not its job (it is the index's). This is
  where the build stands, not a design choice.
- **What the service needs from the node to supply the root from its own
  thread** (the intended design):
  - *Handed to it, per event, in event-number order within its partition:*
    the emitter (set by the node), the key, the value, the stated gas (or
    days) and the event's number; and per block, the block's number and
    time, and where the block starts and ends (so that its tree starts
    empty and its root is asked for once all the block's events are in).
    Today a merkle event is a service call the node never sees
    (`emitEvent` has the kinds history and UI): it must become an index
    request in the block's event buffer.
  - *Returned at the join:* 32 bytes, the partition's root for the block:
    `merkle_core::partition_root(count, root of the leaf hashes)`, the zero
    hash for a block with no merkle event. The node writes it where
    `transact` writes it today (`eventMerkleRoot`); `transact` then stops
    calling `merkle.saveMerkle`, `merkle` loses its tree's row, and the
    pinned list of what a transaction calls loses `merkle`.
  - *What it may read and write:* a database that is its own in that run
    and no other: the kept events, the key index and the queue of expiries
    (`merkle_core::index`: each insert first drops up to two expired
    events), and the edge of the block's tree between events (or its
    memory, for a service that cannot fail, PB-E14). Never chain state.
  - *Must not fail:* a merkle event is never left out of the root (PB-E12).
  - Queries then read that database (as history queries read the history
    index's) and the block log for the header.
- **Where a proof's header comes from.** A receipt carries its block's
  header. `merkle+1` reads it from the block log, which the `db` service
  opens for it as a trusted system utility (the owner's word; one allowance
  in `packages/system/Db/src/Db.cpp`, beside the block-log rule). One
  function (`header_of` in the query service) takes the header out of the
  row and nothing else leaves it; a test checks that no query returns
  anything of a block's body. When `db` has its read of a header by number
  that any service may call (`blockHeader`, on the Explorer branch), that
  function calls it and the allowance is removed.
- **Receipts are built only in queries** (`merkle+1`, answering a request),
  never inside a transaction: the block log cannot be read in one, and the
  service that runs in transactions reads nothing back.
- Not built: gas and the price per day; the record of failures; partitions;
  the range tree and checkpoints; the wallet's receipt; Explorer's view.

## Decisions open (none is taken here)

1. (Settled by the pages: the root comes from the index thread at the
   join. Nothing to decide; it waits for the node.)
2. `merkle` registered as the holder of the tree (changes the pinned
   service-count list).
3. The count in the root (PB-E-O30).
4. Tokens' key: whether it should tell an account's addresses apart.
5. The SDK emitter's default key (PB-E-O33); the returned number (PB-E-O34).
