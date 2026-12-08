# Merkle receipts: the format

gofractally/psibase#2447. This is the definition another implementation
checks itself against. Vectors: [`vectors/receipts.json`](vectors/receipts.json),
written and compared by `merkle-core`'s tests. Hashes are SHA-256. "Packed"
is PSSZ, as everywhere on the chain.

What is consensus here: the leaf and the tree, since every node computes the
root that goes into a block header (`BlockHeader::eventMerkleRoot`). Both
are what the chain computed before this document; nothing was changed. The
receipt file is not consensus: it is how a proof is carried.

## The leaf

One merkle event is the record

```
Leaf { id: u64, service: AccountNumber, type: MethodNumber, data: bytes }
```

- `id`: the number of the event. The chain's merkle events are numbered
  from 1 in the order they are emitted.
- `service`: the account that emitted it.
- `type`: the event's name in the emitter's schema.
- `data`: the event's packed arguments.

`leaf hash = sha256(00 || packed(Leaf))`.

(C++: `UserService::EventRecord` and `psibase::Merkle::hash_leaf`. Rust:
`merkle_core::Leaf`, `merkle_core::leaf_hash`.)

## The tree

Over the leaf hashes of one block's merkle events, in the order emitted
(`psibase::Merkle`, the tree of a block's transactions too):

- no leaves: the root is 32 zero bytes;
- one leaf: the root is its hash;
- n ≥ 2 leaves: `root = sha256(01 || root(first k) || root(the rest))`, where
  k is the largest power of two smaller than n.

A leaf and an inner node are hashed with different first bytes, so neither
can be passed off as the other. A subtree without a sibling is carried up
unchanged; nothing is ever paired with itself. This is the shape of RFC 6962.

## The path

The path of leaf i among n is the list of sibling roots from the leaf up:
`path(i, [one leaf]) = []`; for n ≥ 2 with k as above, if i < k:
`path(i, first k) ++ [root(the rest)]`, else
`path(i − k, the rest) ++ [root(first k)]`.

Folding: walk the same division from the root down to learn, at each level,
whether the sibling is the left or the right; the path must have exactly as
many hashes as there are levels; then from the leaf up,
`h = sha256(01 || sibling || h)` when the sibling is the left one and
`sha256(01 || h || sibling)` otherwise.

## Position

The root does not commit to the number of leaves. The same hashes fold to
the same root for more than one (index, count): the third of three leaves
has the path of the second of two, and the third of five folds like the
third of eight. So `index` and `count` in a receipt say how to fold the
path and prove nothing else. What names an event is the `id` in its leaf,
which is unique on a chain. A consumer that must not accept one event twice
remembers ids (or the leaf hash), not positions.

## The receipt

JSON, UTF-8. Hex is lower case, two digits a byte, no prefix.

```
{
  "format": "psibase-merkle-receipt/1",
  "chain":  hex, 32 bytes   the chain id of the node that made it (told, not proven)
  "block":  {
    "number": u32,
    "id":     hex, 32 bytes,
    "header": hex            packed(BlockHeader) with authCode absent
  },
  "event":  { "id": u64, "service": account name, "type": event name, "data": hex },
  "index":  u32,             the event's place among the block's merkle events, from 0
  "count":  u32,             how many merkle events the block has
  "path":   [hex, 32 bytes, ...]   at most 32
}
```

## Checking one

1. `format` is the text above; every member decodes; `event.type` is written
   the way its number reads back.
2. `header` unpacks as a `BlockHeader` with no `authCode`, and packing it
   again gives the same bytes.
3. The leaf hash of `event`, folded up `path` by `index` and `count`, equals
   the header's `eventMerkleRoot`.
4. The header's `blockNum` equals `block.number`, and the block id computed
   from the header equals `block.id`: `sha256(header bytes)` with its first
   four bytes replaced by the block number, big-endian.

Then: **event `event.id` of `event.service`, with this type and data, is in
the block whose id is `block.id`.**

## What a receipt does not prove

That the block is part of a chain and final. That is the chain's finality
proof, which is separate and is not defined here:

- CFT: a later header whose `commitNum` is at or above the block, signed by
  its producer. It trusts each producer singly.
- BFT: `BlockConfirm` for the block or a descendant (a quorum's commits, or
  one aggregate signature), with the headers between.
- Each change of producers since the set the verifier knows.

(Design book: consensus, "Finality proofs and signature systems"; events,
"Proving the block". Vectors: `doc/consensus/vectors/consensus-finality.json`.)
A person checking a receipt against this network asks a node they trust for
block `block.number` and compares its id.

## To be added under `doc/consensus` (not done here)

- An entry (for example `doc/consensus/event-merkle.md`) with the sections
  "The leaf", "The tree" and "Position" above: they define
  `eventMerkleRoot`.
- `vectors/receipts.json` copied or referenced from
  `doc/consensus/vectors/` and read by a C++ test (`psibase::Merkle` over
  the `trees` leaves' `packed` bytes gives each `root`; `hash_leaf` of an
  `EventRecord` gives each `hash`) beside the Rust one that writes it.
- In `doc/consensus/paths.txt`: `packages/user/Events/src/EventConfig.cpp`
  (the tree and `saveMerkle`) and `packages/user/Merkle/` (the leaf) are
  consensus that exists once, as services; they are not listed today.
