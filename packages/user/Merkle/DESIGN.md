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

1. **Where the root is computed.** The pages: by the merkle service on its
   index thread, collected by the producer at the close of each sub-block
   (PB-E5, E6). Here: the block's tree is appended inside the transaction and
   `transact` writes its root to the status row after every transaction, as
   before this branch. Reason: as both nodes are built, a block's header is
   closed, signed and written **before** the indexer is given the block, so
   nothing an indexer computes can be in that block's header. Changing that
   order is a change to how both nodes finish a block.
2. **Who holds the tree.** `merkle` forms the leaf and hands its hash to
   `events` (`events.merkleLeaf`, callable by `merkle` only); the tree's row
   stays in `events`. Reason: `transact` asks the registered event indexer
   (`events`) for the root in every transaction, and the names a transaction
   calls are pinned in `doc/consensus/vectors/service-count.json`
   (`chain.after: ["events"]`). Registering `merkle` instead would make that
   `["merkle"]` (counts unchanged). Not done; a decision below.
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
6. **The query account is `r-merkle`,** not `merkle+1`.
7. **Key length 32, days 1 to 30** are the pages' proposals (PB-E-O28, O17,
   O19), built as provisional limits.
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
account makes its host public at install (`http-server.setPublic`), and the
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
- **For the index to run for real** the node must hand merkle events to
  index code as it hands history events to `events.deliver` (sender
  `x-index`, a run that can read the database it writes). That needs, in
  both nodes: (a) merkle events in the block's event buffer (today a merkle
  event is a service call and the node never sees it; `emitEvent` has the
  kinds history and UI); (b) the indexer delivering a block's merkle events,
  in order, to `merkle` (emitter, key, value, days, with the block's number
  and time), in a database that is `merkle`'s own in that run. `merkle` then
  calls `merkle_core::index::insert` per event and serves from it. The root
  is a separate matter (difference 1).
- Not built: gas and the price per day; the record of failures; partitions;
  the range tree and checkpoints; the wallet's receipt; Explorer's view.

## Decisions open (none is taken here)

1. The root once events reach an index thread: stays in the transaction, or
   both nodes close the header after the indexer.
2. `merkle` registered as the holder of the tree (changes the pinned
   service-count list).
3. The count in the root (PB-E-O30).
4. Tokens' key: whether it should tell an account's addresses apart.
5. The SDK emitter's default key (PB-E-O33); the returned number (PB-E-O34).
