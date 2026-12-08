# Merkle service: receipts that prove an event happened

gofractally/psibase#2447. A page gives a person a **receipt** for what they
did or received: a small file that proves one event is in one block of this
chain. This document says where the two halves of that live, what a service
calls, what a receipt is, who may ask for one, how long anything is kept, and
how the service becomes an indexer (gofractally/psibase#2405). The exact
bytes are in [`RECEIPT-FORMAT.md`](RECEIPT-FORMAT.md), with vectors in
[`vectors/receipts.json`](vectors/receipts.json).

## What is there today (read from the code, and checked on a running chain)

- A block header has `eventMerkleRoot`. It is **not** always zero. On a chain
  booted from head on the Rust node, a transfer pushed with the `PROVE` flag
  put `6499C28B…BBD4` in the header of its block; the blocks before and after
  it, with no merkle event, have the zero hash. The root is non-zero exactly
  in the blocks in which some transaction emitted a merkle event.
- No node code computes it. A service emits a merkle event by calling
  `events.event(merkleEvent, type, data)`; the `events` service numbers it,
  stores it and appends it to a per-block tree (`psibase::Merkle`, kept in a
  row and reset by `transact` at the start of each block). At the end of
  **every** transaction `transact` calls `events.saveMerkle()` and writes the
  root into the status row; both nodes copy the status row's header into the
  block header. That is why the Rust node needs no code for it.
- Nothing builds a proof, nothing says how long a merkle event is kept (it is
  never removed), no page shows a receipt, and the `events` service's SQL
  query lets anyone list every merkle event of every service
  (`db=merkle`).

## 1. The two halves, and where each lives

**Commitment**: the root a header carries. **Receipts**: keeping the leaves
and building the path for one of them.

| | Now (this branch) | Once indexers exist (#2405) |
|---|---|---|
| Emitting | `merkle.emit(type, data, parties)`, a cross-service call | the node's emit path; the handler is repointed |
| Commitment | the tree in `events`, read by `transact` at the end of each transaction, **unchanged** | the merkle indexer's root, collected when the producer waits for the indexer threads before closing the block |
| Receipts | the `merkle` service: leaves in its write-only tables, read only by queries | the same service as an indexer, in its own root |

**What happens to the commitment when events are delivered to an indexer
thread.** Three ways were considered.

1. The commitment stays synchronous (a service or the node hashes each event
   as it is emitted) and only receipts move to the indexer.
2. A later block's header commits to block N's events. A verifier then needs
   two headers and a rule for how many blocks later; a receipt cannot be
   handed out until that later block, and every proof is longer.
3. The producer waits for the indexer threads before it closes a block and
   takes the root from the merkle indexer, so block N's header still commits
   to block N's events. This is what #2405 section 8 and the design book
   (events, PB-E6) already say.

**Recommended: 3**, as #2405 has it, with the present tree as the fixed
format. The root stays in the same block; a receipt is one header and one
path; nothing a verifier holds changes. It costs the producer a wait at the
end of each block for a thread that only hashes. If that wait ever proves too
long, 1 is the fallback (the node appends the leaf hash at emit: both nodes
already have this tree for `trxMerkleRoot`), and it changes nothing in a
receipt either. 2 is not recommended.

**Why the tree stays in `events` on this branch.** `transact` calls the
registered event indexer (`events`) for the root in every transaction, and
the names a transaction calls are pinned in
`doc/consensus/vectors/service-count.json` (`chain.after: ["events"]`).
Moving the tree into `merkle` now would change that list to `["merkle"]`,
and it would change again when the node takes the root from the indexer
thread. So for now `merkle` forms the leaf and hands its hash to `events`
(`events.merkleLeaf`, which only `merkle` may call), and `transact` is not
touched. The header commits to exactly what it did before: same leaf bytes,
same tree. The price is one more call (`merkle` → `events`) in a transaction
that emits a merkle event. The alternative, registering `merkle` as the
holder of the tree now, is a decision for the owner (see the end).

## 2. What a service calls

```
merkle.emit(type: MethodNumber, data: bytes, parties: [AccountNumber]) -> u64
```

- `type` is the event's name in the caller's schema and `data` its packed
  arguments, exactly what `events.event` took.
- The leaf's `service` is the **caller** (`getSender()`), set by `merkle`,
  never an argument: one service cannot forge another's events.
- `parties` are the accounts that may fetch the receipt (section 4). They are
  not in the leaf.
- It returns the event's number: 1 for the chain's first merkle event, rising
  by one. It is in the leaf, so two identical events are two different
  leaves.

Tokens' `proven` is the first caller. Repointing later is the caller's one
line: the node's emit call takes the same `type` and `data`, the node sets
the emitter, and the receipt format does not change.

`events.event` no longer takes merkle events (it fails and says to call
`merkle.emit`), its store of them and the SQL door on them go away.

## 3. The receipt

A receipt proves: **event E, emitted by service S, is in block N, whose id is
I.** It is a JSON file a person can keep (and the same record packed, for a
service).

```
{
  "format": "psibase-merkle-receipt/1",
  "chain":  "<chain id, hex>",
  "block":  { "number": N, "id": "<hex>", "header": "<hex: the packed header, without authCode>" },
  "event":  { "id": 17, "service": "tokens", "type": "proven", "data": "<hex>" },
  "index":  2,            position of the event among the block's merkle events, from 0
  "count":  5,            how many merkle events the block has
  "path":   ["<hex>", …]  the sibling hashes, from the leaf up
}
```

A verifier (`merkle_core::verify`, pure; the same code in the service's
query, the wallet's plugin and the tests):

1. leaf = `sha256(00 ‖ pssz(EventRecord{id, service, type, data}))`;
2. folds the path up by `index` and `count` to a root;
3. unpacks the header, and checks its `eventMerkleRoot` equals that root and
   its `blockNum` equals `block.number`;
4. computes the block id from the header (`sha256` of the packed header, the
   first four bytes replaced by the block number) and checks it equals
   `block.id`.

**The tree** is `psibase::Merkle`'s, unchanged, and it is sound: a leaf is
hashed with a `00` prefix and an inner node with `01` (no leaf can pass for
an inner node); a node without a sibling is carried up as it is, never
paired with itself (the fault that lets two different lists share a root in
Bitcoin's tree does not exist here). The shape is that of RFC 6962: the left
subtree holds the largest power of two below the count. One thing to know:
the root does not commit to the **count**, so a path alone does not prove a
position (the third of three leaves has the same turns as the second of
two). The leaf's `id` is what names an event uniquely; `index` and `count`
only say how to fold the path. (The design book's proposed leaf, emitter, key
and value with "the path proves position", has this gap; see the decisions.)

**What a receipt does not prove: that the block belongs to the chain and is
final.** That is the chain's finality proof, a separate thing that exists
today in part, and this design invents nothing for it:

- the header in the receipt gives the block id; a later header's `commitNum`
  at or above N, signed by its producer, is the CFT evidence (it trusts every
  producer singly);
- under BFT, `BlockConfirm` (the commits of a quorum, or one aggregate
  signature) for N or a descendant, plus the headers between; nodes keep it
  by block id, outside chain state;
- a verifier that does not know the current producers also needs each change
  of producers since the set it knows.

These are specified in the design book (consensus, "Finality proofs and
signature systems"; events, "Proving the block"; relay) and pinned in
`doc/consensus/vectors/consensus-finality.json`. No query serves them
together with a receipt yet; a person checking a receipt against this
network's own node compares `block.id` with the node's block N (the wallet
does this), and a relay to another chain adds the finality proof.

## 4. Who may ask for a receipt

Default deny.

- The emitting service names the parties with the event (`parties`). For
  Tokens: the trustee and beneficiary of both addresses, and the account that
  sent the transfer.
- `merkle`'s own query answers a signed-in account that is a party, on
  `merkle`'s own host, and lists that account's own receipts. Nobody else's.
- The emitting service's query service may fetch a receipt of **its own**
  events (`receiptFor(id, account)`, refused unless the caller is the
  emitter or its registered query service, and `account` is a party). This is
  how the wallet, on Tokens' host, gets one: Tokens' query knows who is
  signed in and asks for that account.
- A receipt that has been handed over is a bearer proof. Its holder may show
  it to anyone: that is what it is for.

## 5. Retention and cost

A proof for an event in block N needs every leaf hash of block N, so nothing
can be handed out before the block is complete, and something must be kept at
least until the receipt is fetched.

**Recommended:** hand the receipt out at once and treat the holder's copy as
the lasting one; keep the leaves for a bounded number of days, paid at
emission.

- At once: the wallet fetches the receipt as soon as the block is published
  and offers it as a file. `PushReply` at level `block` (#2419) is the
  natural carrier once it lands: a `receipts` member filled from the same
  query, so no second round trip.
- Kept: the leaf rows are in the service's write-only tables, which are
  counted to the emitting transaction as write-only bytes (the fourth market
  of the design book prices them). The days kept, at a fixed price a day, are
  PB-E16.
- **Not built here: expiry.** Nothing is removed yet (as before this branch).
  A service cannot read its write-only rows in a transaction, so dropping an
  expired event's rows (the leaf and one row per party) needs either a
  second, consensus-readable index or the indexer's own root, where the
  service can read what it wrote. It belongs with the move to an indexer.
- After expiry the root stays in the header for good and a receipt someone
  kept still verifies.

## 6. Becoming an indexer (#2405)

| Stays | Moves |
|---|---|
| The leaf, the tree, the receipt format, `verify`, the queries, the wallet | The store: from write-only tables to the indexer thread's own root |
| The entitlement rule | The call: `merkle.emit` becomes a message to the `merkle` indexer; `parties` travel in it |
| | The commitment: from the tree in `events` to the indexer's root at the close of the block; `transact` stops calling `events.saveMerkle`, and the pinned list of what a transaction calls loses `events` (one consensus change, in both nodes) |
| | Numbering: the event's `id` is assigned on the chain thread (the design book's event number, PB-E7) instead of by the service |
| | Expiry and its billing |

`merkle` keeps nothing in objective state that an action reads back except
its counter row, so nothing else has to be untangled.

## What a page may show

- **Explorer: per block, the root and the count of merkle events. Not their
  contents.** A merkle event's body is not secret from the network: every
  node computes it, a relayer carries it, and a receipt is a bearer document.
  Parties who want privacy on another chain encrypt what they relay. But a
  page for people does not list other people's activity, and a table of
  every proven transfer is exactly that. `merkle`'s query gives anyone
  `block(number) { count root }` and nothing else without being a party.
- **Wallet:** after a transfer made with "Get a receipt", the receipt is
  offered: what it proves in plain words, and a file to save. A receiver
  finds the receipts of transfers to them under their own receipts.

## Decisions for the owner

1. **Where the tree lives until indexers exist.** Built: it stays in
   `events`, `transact` untouched. Alternative: `merkle` is registered as the
   holder (`transact.regEvIdx`); `events` loses `startBlock`, `saveMerkle`
   and its tree; `doc/consensus/vectors/service-count.json` `chain.after`
   becomes `["merkle"]` (counts unchanged: pre 7, post 1), with the tests
   that read it.
2. **Commitment once events go to indexer threads**: the producer waits and
   takes the indexer's root (recommended, as #2405), or the node hashes at
   emit.
3. **The leaf.** Kept as it is today: `{id, service, type, data}`. The design
   book proposes `{emitter, key, value}` hashed without the `00` prefix, and
   relies on the path for position, which the tree does not give. If the
   keyed leaf is wanted, it should keep a number in the leaf or put the count
   in the header.
4. **Retention**: how many days, and whether expiry waits for the indexer.
5. **`PushReply.receipts`** at level `block` (#2419).
