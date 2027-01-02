# Provable state

Every block's header has `merkleRoot`, 32 bytes. It commits to what the block BEFORE it
left: the state root, over every account's code and every value a service chose to commit
to, and the event root, over that block's merkle events. With a header it trusts, a light
client or another chain can check from a few hashes that a key has a value, that it has none,
or that an event was emitted.

The root is of the block before so that no block waits for hashing: what block N left no
longer changes while block N + 1 runs.

This file is the rule. The hash rules are in `rust/psibase_provable`, which has no other
dependency than SHA-256 and can be built into a service or a client; its vectors
(`tests/vectors.txt`) are made by a program of their own (`tests/make_vectors.py`). The node
is `rust/node/psinode-native/src/state_tree.rs` and `deployments.rs`, and what it does is held
by `rust/node/psinode-native/tests/merkle_state.rs`.

## 1. Hashes

`H` is the first 20 bytes of the SHA-256. `|` joins bytes. Each input begins with a byte of its
own kind (hex below), so bytes of one kind are never read as another. An account and a count
are 8 bytes, least significant first.

| What | Is |
|---|---|
| path | `H(50 \| kind \| account \| key)` |
| value hash | `H(51 \| value)` |
| leaf | `H(52 \| path \| value hash)` |
| fork | `H(53 \| bit \| left \| right)` |
| state root | `H(57 \| count \| top)` |
| inner | `H(56 \| left \| right)` |
| event root | `H(58 \| count \| top)` |
| range root | `H(59 \| count \| top)` |
| `merkleRoot` | `SHA-256(55 \| state root \| event root)`, all 32 bytes |

A root over nothing is 20 zero bytes, with no hash made.

| Kind | Path of | In |
|---|---|---|
| 0 | an account's code; the key is empty | the state tree; the node alone writes it |
| 1 | a key of a service | the state tree |
| 2 | a merkle event | the event tree |

## 2. The state tree

A binary radix tree over the 160 bits of a path, the highest bit of the first byte first. A
fork is at the first bit in which the paths under it differ; `bit` is its place from 0, paths
with the bit 0 are under `left`. No node has one child. So the set of paths and value hashes
fixes the root, whatever the order of the writes, and the top of a tree of one leaf is the
leaf. `count` is the number of leaves.

### 2.1 The leaf of an account's code

The value is made from two rows of the `native` database: the code row (table 2) and the row of
code entries (table 34, [deployment-directory.md](deployment-directory.md), section 3).

| Bytes | What |
|---|---|
| 32 | the hash of the entry of kind 1; zero where there is none |
| 32 | `codeHash`; zero where there is no code |
| 2 | `vmType`, `vmVersion`; zero where there is no code |
| 33 each | every further entry by rising kind: the kind, the hash |

An account has the leaf if its `codeHash` is not zero or it has a row of entries. A number whose
primary is 0 is no account and has none. The code row's `flags` are not in it. Vectors:
`vectors/deployment-tree.json`.

### 2.2 A service's keys

`merkleSet(key, keyLen, value, valueLen)` commits to a value under a key of the calling
service; a `valueLen` of `ffffffff` takes the key out. A length of 0 is a value. The node keeps
the two hashes and not the key or the value: a service whose queries are to prove them stores
them itself. Only a transaction may call it, and what a failed transaction did is undone. The
last write of a path in a block is the one that counts.

No service reads the tree in a transaction, nor in a call a transaction makes in subjective or
callback mode. Where a call is not allowed (a query, a callback, the check of a proof, an index
thread) it fails.

## 3. The event tree

`merkleEvent(emitter, key, keyLen, value, valueLen)` appends an event, and returns its place in the
block, from 0. `emitter` is the calling service. Only the service that `IndexConfigRow::eventRootService`
names (`native` table 24, the row as it is at the call) may give another account: it takes events
from others, and names in the leaf who sent each. The privileged flag gives nothing here. An
event's leaf is the leaf of section 1 with the path of kind 2. The same event twice is two
leaves.

The tree is over the leaves in the order they came: a tree of n leaves, two or more, has the first
2^k of them on the left, the largest power of two below n. Its nodes are `inner`.

A RANGE root is the same tree over the event roots of a run of blocks, with 20 zero bytes for
a block without events. The node makes none; a service that commits to one lets old events
be proven against a newer header.

## 4. What a block writes

| Where | What | In state deltas and snapshots |
|---|---|---|
| database 6, `MerkleRows` | path (20 bytes) to value hash (20 bytes), for every leaf of the state tree | yes |
| database 7, `MerkleTree` | the node's own tree over database 6, in a form of its choice | no |
| `native` `00 21 00` | `EventRootRow { blockNum, eventRoot }`, 24 bytes: put at the end of a block that had events | yes |
| `native` `00 21 01` | `ProvenRootsRow { blockNum, stateRoot, eventRoot }`, 44 bytes: put at the end of block N + 1 if block N had events, with N and N's two roots | yes |

No service writes any of them, and none opens databases 6 and 7. Both `native` rows are never
removed. If `blockNum` of the first is not the head's, the head had no event.

At the end of block N + 1 the node:

1. brings the leaves of section 2.1 to the code rows the block wrote;
2. makes the state root of what block N left, from the state block N + 1 began from;
3. puts the two rows above, where they are due;
4. makes `merkleRoot` from that state root and block N's event root.

Block 2, a chain's first, commits to an empty state and no events: `SHA-256(55 | 40 zero bytes)`.

LIMITS. A block takes 10,000 calls of `merkleSet`, and 10,000 events beside them. A transaction that
makes the next one fails; a producer that took it from its queue offers it again in a later
block, unless it is over the limit alone. The numbers are provisional until the work is
measured. The leaves of accounts' code are under neither limit and are no calls: each needs
a code row or a row of entries written, which the block pays for as such. Nothing of its own
bounds a key or a value: they are hashed in the run's time.

COST. A key with a value is billed as 216 bytes of storage, and removing it gives them back
([storage-billing.md](storage-billing.md)). `merkleCount()` gives how many times the transaction called
`merkleSet`: the work on the tree, which storage does not show.

## 5. Where the root is checked

A node never copies the `merkleRoot` of a block it is sent: it makes its own, and a block whose id
is then another is refused. A state brought by a state delta is checked against the next
block's header before it is taken, so a delta whose rows of database 6 are wrong is refused
there. A snapshot's signed checksum has the state root (`StateChecksum.stateRoot`), and a node
makes it from ALL the rows that came: one that has a tree of its own drops it first.

A node that has a state and no tree makes the tree from database 6.

## 6. Proofs

A proof about a path in the state tree is the count, the path and the value hash of the leaf that the
path's own bits lead to, the forks on the way (20 bytes, a bit for each place), and the
other child of each fork from the leaf up: 68 bytes and 20 for each fork. If the leaf found is
another path's, the path has none: that is the proof of absence. The checker walks the
forks of the leaf and refuses the proof if the path asked for goes another way at any of them.

`psibase_provable::state_holds` and `event_holds` take a header's `merkleRoot` and everything the
checker wants to know; only the proof and the other of the two roots come from the prover.

`merkleProve(key, keyLen, value, valueLen, dest, destSize)` makes one for a query, of the calling service's
own key. It answers from the head's state, whose tree is that of the block before, so the proof is
under the `merkleRoot` of the head's own header. The answer is that block's event root, 20
bytes, then the proof. It proves what that root holds, which is what the block before the head
left, and refuses everything else: what the head's own block wrote is proven by the next
block's header. So a value the head's block replaced is still proven, as the one before.

A proof of a leaf of an event or range tree is its place and the count of leaves (8 bytes each), then the
other side of each join from the leaf up. The place tells two equal events apart. Its length
is never that of a proof about a path.

For an event of block N the prover needs the leaves of that block's event tree, which a service
keeps, and N's state root, from `ProvenRootsRow`.

Not built: a way to ask a node for the proof of an account's code (kind 0). `merkleProve` makes
proofs of kind 1 only. The node's tree has what such a proof needs.

## 7. What a proof does not show

- That a header is the chain's: the checker needs its own reason to trust it.
- What a value was between two blocks: only what a block left.
- That a service committed to all it should have: a service chooses what it commits to.
- Who called for an event. The leaf names an account. Either that account emitted it, or the
  service `eventRootService` named when the block ran did so in its name. A service that can
  write the configuration row can name itself, so whoever may write `native` is trusted
  with every emitter's name.
- More than 160 bits can. Finding two inputs with one hash takes about 2^80 SHA-256 runs, not
  2^128. Whoever does that work can find a key of a service of their own and a key under ANOTHER
  account's name that have one path. They write their own, and a proof then shows the other
  account's key with their value. The same holds for an event under another emitter's name, and
  for two values with one value hash, where the one who chooses the value can later show the
  other. To find an input for a hash that is already there takes about 2^160. A service whose proofs
  guard more than that work costs should not rest on one proof alone.
