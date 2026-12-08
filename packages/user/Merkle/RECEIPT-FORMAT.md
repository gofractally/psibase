# Merkle receipts: the format

gofractally/psibase#2447. This is the definition another implementation
checks itself against. Vectors: [`vectors/receipts.json`](vectors/receipts.json),
written and compared by `merkle-core`'s tests. Hashes are SHA-256. "Packed"
is PSSZ, as everywhere on the chain.

What is consensus here: the leaf and the tree, since every node computes the
root that goes into a block header (`BlockHeader::eventMerkleRoot`). The
tree is what the chain built before this document. **The leaf is new**: it
was the `events` service's record (number, service, type, data) and is now
the design book's (emitter, key, value), so a block with merkle events has a
different root than it had for the same events before. The receipt file is
not consensus: it is how a proof is carried.

## The leaf

```
Leaf { emitter: AccountNumber, key: bytes, value: bytes }
```

- `emitter`: the account that emitted the event, set by the merkle service
  from its caller.
- `key`: the bytes the sender names the event by, at most 32.
- `value`: the event's packed bytes.

`leaf hash = sha256(00 || packed(Leaf))`.

Worked example: emitter `tokens`, key the six bytes `proven`, value
`01 02 03`.

```
packed(Leaf) = 10000000 00342d8afa07a40d 10000000 16000000 70726f76656e 010203
               (the fixed part's size, 16; the emitter, little-endian; where the
                key starts and where the value starts, counted from the end of
                the first word; the key; the value)
leaf hash    = 85a6f444544431c29ea225a29e1f4534d8a9087d5cfd352a382301c2a32eeebd
```

(C++: `psibase::Merkle::hash_leaf` of a struct reflected as `emitter, key,
value`. Rust: `merkle_core::Leaf`, `merkle_core::leaf_hash`.)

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

## The root in the header, and position

The header's `eventMerkleRoot` is the tree's root as it is
(`merkle_core::partition_root`). It does not commit to the number of
leaves, so the same hashes fold to the same root for more than one
(event, count): the third of three leaves has the path of the second of
two. `event` and `count` in a receipt say how to fold the path; the place
itself is not proven. Whether the root should commit to the count
(`sha256(02 || count || tree root)`, events.md PB-E-O30) is not decided;
a receipt already carries the count.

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
  "leaf":   { "emitter": account name, "key": hex, "value": hex },
  "event":  u32,             the leaf's place among the block's merkle events, from 0
  "count":  u32,             how many merkle events the block has
  "path":   [hex, 32 bytes, ...]   at most 32
}
```

## Checking one

1. `format` is the text above; every member decodes; the key is at most 32
   bytes.
2. `header` unpacks as a `BlockHeader` with no `authCode`, and packing it
   again gives the same bytes.
3. The leaf hash of `leaf`, folded up `path` by `event` and `count`, equals
   the header's `eventMerkleRoot`.
4. The header's `blockNum` equals `block.number`, and the block id computed
   from the header equals `block.id`: `sha256(header bytes)` with its first
   four bytes replaced by the block number, big-endian.

Then: **`leaf.emitter` emitted `leaf.value` under `leaf.key` in the block
whose id is `block.id`.**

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
relay.md's `CheckpointProof` and `EventsProof` are how a relay carries
them; this receipt is the `EventPath` part (partition 0) with the header.
A person checking a receipt against this network asks a node they trust for
block `block.number` and compares its id.

## To be added under `doc/consensus` (not done here)

- An entry (for example `doc/consensus/event-merkle.md`) with the sections
  "The leaf", "The tree" and "The root in the header" above: they define
  `eventMerkleRoot`.
- `vectors/receipts.json` copied or referenced from
  `doc/consensus/vectors/` and read by a C++ test (`psibase::Merkle` over
  the `trees` leaves' `packed` bytes gives each `root`; `hash_leaf` of a
  leaf gives each `hash`) beside the Rust one that writes it.
- In `doc/consensus/paths.txt`: `packages/user/Events/src/EventConfig.cpp`
  (the tree and `saveMerkle`) and `packages/user/Merkle/` (the leaf) are
  consensus that exists once, as services; they are not listed today.
