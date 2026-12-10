# A delta in parts by service

Status: DESIGN, for the owner's approval. Nothing here is built. It
changes what a delta's id is, so it is a consensus change to
`state-deltas.md` sections 2, 4, 10 and 11.

## 1. Why

The owner's use (2026-12-10): a node that will not hold a service's data
("a service hosting illegal content"), and a node that holds only what
its own users ask for ("a home user who only wants to store data relevent
to their own queries"). "The test we ran is for core services that most
will want, this feature is for user servicse that are more niche." Nodes
other than producers follow the producers' attested delta sets; they do
not need to run blocks.

Today a delta is one stream and its id is the hash of that stream in
1 MiB chunks. A node cannot check a delta it holds only part of. With
this design the id is a hash over one id for each service's part, so a
node checks the parts it takes and holds 32 bytes for each part it does
not.

## 2. The parts

| Rule | Specification |
|---|---|
| P1. A part | All records of a delta that are in one database and, outside `native`, begin with the same 8 key bytes (the owning service's account). `native` (database 0) is one part whole |
| P2. A key under 8 bytes outside `native` | Belongs to the part of service 0 of its database. (None exists today; the form does not forbid one) |
| P3. Order | Parts are in the order of (database, service as 8 key bytes compared as unsigned bytes). This is already the order of the records: every part is one run of today's stream |
| P4. A part's bytes | The canonical form of section 2 with version `02`, the first and last block, then `01` + database (4 bytes) + service (8 bytes), then the part's row records, then `00`. No other database record |
| P5. A part's id and size | Those of its bytes as one IPFS file (section 4, unchanged) |
| P6. An empty part | Does not exist: a service with no record in the delta has no part |

## 3. The delta

| Rule | Specification |
|---|---|
| D1. The list of parts | One entry a part, in order: database (1 byte), service (8 bytes), part id (32 bytes), part size (8 bytes, little-endian): 49 bytes. Before the entries: `50 53 53 4C` (`PSSL`), version `01`, first block (4), last block (4) |
| D2. The delta's id | The id of the list as one IPFS file (section 4). A block's delta has about 6 parts: its list is about 300 bytes and its id is one sha256 |
| D3. The delta's size | The sum of the part sizes. `StateDeltaRef {id, size}` in a header carries these two. Every rule that uses a delta's size (the base moves at half; the rate R) uses this sum |
| D4. A delta with no row | The list with no entry: 13 bytes |
| D5. Proof of one part | The list (or, above 1 MiB of list, which is 21,399 parts, its root node and the one chunk that holds the entry), then the part. Proof that a service has NO part: the same chunk, by the order of entries |

## 4. Merging, the base and the set

| Rule | Specification |
|---|---|
| M1. The schedule | Unchanged and global: the same ranges, checkpoints and moves of the base for every part (state-deltas.md 11) |
| M2. A merged delta | Part by part: the merged part of service S is the merge (section 10, unchanged, rules 4 to 9) of the parts of S in the inputs. A service in one input only keeps that part's id: nothing is read or written for it |
| M3. The base | The same: a list of parts. A move of the base rewrites only the parts that have a part in a delta after the base; every other entry is copied. On the bank run the dedup table and balances would still be rewritten; a chain of many services rewrites only those that were written |
| M4. The set | As today: one directory naming each delta by its id (the id of its list) |
| M5. A node that does not hold service S | Cannot make the merged part of S. It takes that entry from an attested set's list. So such a node does not attest: a producer holds every part (section 6) |

## 5. Following, serving and filtering

| Rule | Specification |
|---|---|
| F1. A subscriber's choice | With its request a subscriber gives a list of (database, service) it wants, or a list it does not want. The serving node sends each delta's list whole and only the chosen parts. Not consensus |
| F2. Checking | The list against the header (`previousDelta`) or the set; each part against its entry. A part not taken is 49 bytes held |
| F3. Starting to follow a service | Needs that service's part of the base and of every delta after it, in order: half the records of a block's delta are part records, which change a row the node must already hold |
| F4. `native` | Every node takes it: the status row, the configuration and all service code (code is kept by hash in `native`, shared, not with the service) |
| F5. UI events | Not in any delta. A subscriber to a node's deltas receives the head block's UI events beside its delta, all of them, and applies audiences itself; it may ask for fewer. (Owner, 2026-12-10) |
| F6. A node that dropped a part and is asked for it | Says it does not hold it; the asker goes to another peer. The list tells the asker the part exists and its id |

## 6. What this does not do

| | |
|---|---|
| Rows of one account inside a shared service (a balance in `tokens`) | Not separated: one part a service. A user's own rows of the core services are served by a node on request; a proof of single rows against the attested set would be a tree inside a part and is not proposed here |
| A producer that will not hold a service | Not possible by storage alone: a producer runs every transaction. It needs a state of the chain in which the service no longer runs and its rows are gone for every node (an eviction decided on chain). Separate design |
| The signed transactions that carried the content | Held by producers for audit; not addressed here |
| Fewer bytes | None saved: the same records. On the bank run 5 parts are 94.5% of the base and 5 of a block's 6 parts are written by the system in every block |

## 7. Cost, measured on the bank run (2026-12-10, load 16)

| | Today | In parts |
|---|---|---|
| Hashing a block's delta of 181 kB, 6 parts | 54.9 us | 55.6 us (+1.4%) |
| Hashing a block's delta of 1.7 kB, 5 parts | 0.55 us | 1.00 us |
| Hashing the base, 1.15 GB, 25 parts | 0.389 s | 0.391 s |
| Bytes a node fetches to hold one small service of the base | 1.15 GB | the part, and 1.2 kB of list |

(The layout timed was a binary tree over parts, not the list of D1; the
list is one hash for a block's delta, so D1 costs less than the figures
above. To be measured again when built.)

## 8. For the owner to decide

1. One part a service (this file), and no tree inside a part.
2. D1/D2: the delta's id is the id of a list of parts kept as an IPFS file (not a binary tree of hashes): any IPFS client can still fetch a delta and each part by content id.
3. M1: one global schedule; the base is rewritten only where it changed.
4. When: it changes every delta id, the header's `previousDelta` and every attested set. Cheapest before the format of `claude/rs-sync` reaches head and before the C++ twin is far along; it would add about a week on the Rust node (the form, the delta thread, merge, join, serve, vectors) and the same vectors for the C++.
