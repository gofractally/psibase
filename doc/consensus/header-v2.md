# The block header with `trxHash` and `previousDelta`

The [deployment directory](deployment-directory.md) specifies the deployment root that every
block's header carries, the tree it is the root of, and the encoding of a proof.


Two changes to a block's header were built apart and are one definition
here: block sections (`block-sections.md`: `trxHash`, over a tree of the
body and a hash of the proofs, in place of the Merkle root of
transactions, the body in three sections, the stored block)
and state deltas (`state-deltas.md`: `previousDelta`, the canonical bytes,
merging). This file is what the two have in common: the header, the id,
where a header is held and in which bytes, what the node program written
in C++ has to build, and what had to change in either piece of work for
both to stand in one node. The detail of each stays in its own file.

**State:** the Rust node implements it, together with index threads
(branch `claude/rs-index-v2`; section 10 is where the two meet). The
codec of the node program written in C++ supports the same fields and
IDs, including `deploymentRoot` and the vectors of section 3. The node
program written in C++ has that codec and not the rule of the
deployment root (section 1, rules 5 and 6; `deployment-directory.md`):
it keeps no tree, makes no root and checks none, and it gets the rule
after the Rust node. It does not yet run index requests. Section 12
describes how it handles chains that make those requests.

Owner, 2026-12-09, on landing index threads and this header as one change:
"together, index databases are just state their deltas need streamed like
all other state." The owner is leaving the C++ code base behind until the
Rust node is stable: nothing here waits for a C++ twin.

The vectors are `vectors/block-header-v2.json`.

## 1. The header

```
BlockHeader {
    previous:        Checksum256
    blockNum:        BlockNum                          // u32
    time:            BlockTime                         // u32, seconds since 1970 (gofractally/psibase#2581)
    producer:        AccountNumber                     // u64
    term:            TermNum                           // u32
    commitNum:       BlockNum
    consensusState:  Checksum256
    trxHash:         Checksum256                       // was trxMerkleRoot
    eventMerkleRoot: Checksum256
    newConsensus:    optional<Consensus>
    authCode:        optional<vector<BlockHeaderCode>>
    previousDelta:   optional<StateDeltaRef>
    deltaSet:        optional<DeltaSetRef>
    deploymentRoot:  optional<Checksum256>
}

StateDeltaRef {          // a fixed struct of 40 bytes (definitionWillNotChange)
    id:   Checksum256
    size: uint64
}
```

1. The members before `newConsensus` are the ones the header had, in the
   order they had: 152 bytes of fixed part (156 while `time` was 8
   bytes; it is 4 since gofractally/psibase#2581). `trxHash` is where
   `trxMerkleRoot` was (bytes 88 to 120 of the fixed part) and as long.
2. `trxHash = SHA-256(executionRoot ‖ proofHash)`: the root of the tree
   over the block's leaves (no bytes, 32 or 16), then the proof hash, so
   32, 64 or 48 bytes hashed (`block-sections.md`, section 2).
3. `previousDelta` names the state delta of the block before
   (`state-deltas.md`, sections 1 and 4): absent in a chain's first block
   (block 2), present in every other block of a node that has state
   deltas.
4. The bytes are the PSSZ of the record, with the rule for trailing
   optionals: the optionals that are absent *at the end* are left out, and
   the four-byte fixed size that begins the record says how many places
   are there. This table is of headers without `deltaSet` and without
   `deploymentRoot`: the sizes of the codec. No block's header is
   without `deploymentRoot` (rule 6), and with it the fixed part is
   that of rule 5.

   | `newConsensus` | `authCode` | `previousDelta` | Fixed part |
   |---|---|---|---|
   | absent | absent | absent | 152 (`98 00 00 00`): the members every header has, with `trxHash` in the place of the root |
   | present | absent | absent | 156 |
   | any | present | absent | 160 |
   | any | any | present | 164 |

   With `previousDelta` present, an absent `authCode` is no longer at the
   end: its place is in the fixed part and one byte `00` is written for it
   where the place points; a present `authCode` is `01` and then the
   vector. An absent `newConsensus` before a present member takes a place
   and no bytes. The 40 bytes of the `StateDeltaRef` (the id, then the
   size least significant byte first) are the header's last. The vectors
   hold each case; a twin is read against them, not against this
   paragraph.

5. `deploymentRoot` is the fifth optional place, after `deltaSet`. With
   it the fixed part has 172 bytes (`ac 00 00 00`): the 152 of rule 1
   and five places of four bytes. The root is the header's last 32
   bytes. An absent `newConsensus`, `previousDelta` or `deltaSet` before
   it takes its place and no bytes; an absent `authCode` takes its place
   and the one byte `00` (rule 4). A root of 32 zero bytes is a root
   like any other: it has its 32 bytes and it is in the id. The packed
   type also reads and writes a header without the member: with
   `deltaSet` present its fixed part has 168 bytes, and without it the
   sizes of rule 4. Such bytes are a header to the codec. Rule 6 refuses
   them as the header of a block.
6. Every block's header has `deploymentRoot`, 32 bytes: the root of the
   deployment tree as the block leaves it (`deployment-directory.md`).
   A header without it is refused wherever a node takes a header
   (`rust/node/psinode-native/src/header_validation.rs`,
   `deployment_root`). There is no switch: no setting of a node and no
   row of a chain's state turns the rule on or off, and it holds from a
   chain's first block. The member stays optional in the packed type;
   the rule is that every block has it. A node never copies the root of
   a block it is sent. It makes the root from its own state and the id
   from its own header, and a block with another id is refused
   (`rust/node/psinode-native/src/block_context.rs`, `write_revision`;
   `fork_db.rs`, "blockId does not match"). In
   `vectors/block-header-v2.json` the seven `cases` have no member: they
   stay as cases of the codec, each marked `"use": "codec"`, a header no
   block may carry. The four `deploymentCases` are marked
   `"use": "rule"` and have the form a block's header has. An exact
   reader built before the member refuses a header with it. A reader
   that skips what it does not know reads the members it knows, and
   cannot make the signed bytes again by packing only those.

   With a root in every header, exact packing (section 4, L3) is the
   only rule of a header's form that refuses a sixth place after the
   root, whether the place holds a member no node knows or holds
   nothing. The rule above does not: the header has its root. A reader
   that skips what it does not know would take each such form as a
   header, the one it was made from, with an id of its own. What refuses
   is the comparison of the bytes given with the packing of what was
   read from them: `exact_by_packing_again`,
   `rust/psibase/src/block_id.rs:61-70`, behind `exact_pssz` (lines
   37-57), asked for a header's bytes at lines 340-342. The two forms
   are `unknownSixthAfterDeploymentRoot` and
   `sixthEmptyAfterDeploymentRoot` of `refused` in the vectors, made at
   `rust/node/psinode-net/tests/block_header_v2.rs:244-249` and held at
   lines 549-597 of that file.

## 2. The id

```
hashed = PSSZ(header with authCode absent, every other member as it is)
id     = SHA-256(hashed), then blockNum, most significant byte first,
         written over the first four bytes
```

The hash includes `newConsensus`, `previousDelta` and `deltaSet`
whenever present, and `deploymentRoot`, which every block's header has
(section 1, rule 6). Removing `authCode` preserves the ID. The
body is in the id only through `trxHash`; the state before the block is in
it through `previousDelta`.

"With `authCode` absent" is not "the header's bytes with the code cut
out": with `previousDelta` present the hashed bytes hold the place of
`authCode` and the byte `00` (section 1, rule 4). A twin packs the header
again with the member absent.

The producer signs what it signed before: the 36 bytes `00 ce a8 42` and
the id (`BlockSignatureInfo`).

Rust (`rust/psibase/src/block_id.rs`; the SDK, so a wasm service has
them too):

- `header_without_auth_code(packed: &[u8]) -> Result<Cow<[u8]>, PackedHeaderError>`:
  `hashed` from a header's packed bytes, without decoding the header and
  packing it again. It is the one implementation of the rule. Bytes that
  have no `authCode` already come back borrowed, as they are; bytes that
  are not a packed header are an error.
- `packed_header_block_id(packed: &[u8]) -> Result<Checksum256, PackedHeaderError>`:
  the id, from a header's packed bytes with or without `authCode`.
  `packed_header_block_num(packed)` is the number it writes over the hash.
- `block_id(&BlockHeader)` and `BlockInfo::make_block_id` pack the header
  and call `header_without_auth_code`.

Whoever has a header's bytes and wants `hashed` or the id calls these, and
does not decode the header, clear `authCode` and pack it again: a program
built with an earlier `BlockHeader` loses the members it does not know that
way (section 7, item 8), and the function keeps them.

## 3. Vectors

`vectors/block-header-v2.json`, made and read by
`rust/node/psinode-net/tests/block_header_v2.rs`
(`PSIBASE_WRITE_BLOCK_HEADER_V2_VECTORS=1` writes it). Each case has
`members` (what the header holds), `header` (its PSSZ), `hashed` (the bytes
the id is the hash of) and `id`:

| Case | Block | `newConsensus` | `authCode` | `previousDelta` | |
|---|---|---|---|---|---|
| `neither` | 2 | | | | a first block; `hashed` is `header` |
| `authCode` | 7 | | yes | | `hashed` is 156 bytes: no place for either |
| `previousDelta` | 7 | | | yes | `hashed` is `header`, with `00` for `authCode` |
| `both` | 7 | | yes | yes | the id and `hashed` of `previousDelta` |
| `newConsensus` | 7 | yes | | | |
| `newConsensusAndPreviousDelta` | 7 | yes | | yes | |
| `all` | 7 | yes | yes | yes | the id of `newConsensusAndPreviousDelta` |

The seven cases above have no `deploymentRoot`. They are marked
`"use": "codec"`: cases of the packing and of the id, which no block may
carry (section 1, rule 6). The four `deploymentCases` of the same file
are marked `"use": "rule"` and have the form a block's header has: a
zero root, a root after `authCode`, a root after `previousDelta`, and
all five places.

The cases of block 7 above differ in nothing but the three members. The test
holds every case to section 2 from the file's bytes alone, then requires
the node's functions to agree. `rust/node/psinode/tests/light_records.rs`
(`the_worked_examples_of_the_write_up`) reads the same file: what a light
record holds for each header is `hashed`.

The vectors of the two pieces of work are unchanged by the combination:
`block-sections.json` (its headers have no `previousDelta`, which is then
left out: the same bytes and ids), `state-deltas.json` and
`state-delta-merge.json` (no header is in them).

## 4. Where a header is held or sent, and in which bytes

| Where | Bytes | `authCode` |
|---|---|---|
| The status row (`native`, `StatusRow::current` and `StatusRow::head`) | PSSZ of the header, inside the row. It is state: in the state checksum, and in the block's own state delta (the row written in block N holds header N, which names the delta of N − 1) | `head`: absent (the block context clears it before it writes the row) |
| The block log (`DbId::blockLog`, key the block number) | the stored block (`block-sections.md`, section 11): `01`, `le32(n)`, then the PSSZ of the header at bytes 5 to 5 + n, plain in every form of the row | as the block has it |
| `BlockMessage` (34), `BlockHeaderMessage`, the snapshot messages | PSSZ of `SignedBlock`; a header message has `Block::header_only` (empty sections, `proofHash` zero, `proofs` absent) | as the block has it |
| `BlockPartsMessage` (47) | the stored block form | as the block has it |
| The node's light records (`DbId` 96 `blockConfirm`, 97 `producerChange`, 98 `firstBlock`; `rust/node/psinode-native/LIGHT-RECORDS.md`) and what a snapshot's headers derive for them | `hashed` of section 2: `startHeader`, `commitHeader`, `endHeader`, `finality.headers`, the row of `firstBlock`. Both delta fields and `deploymentRoot` are kept. A reader refuses a header with `authCode` | absent |
| A snapshot file | rows of the block log as the PSSZ of `Block` (not the stored form), header-only without `--blocks` | as the block has it |
| The `db` service (`blockHeader`, `blockHeaders`: `BlockHeaderRead.header`) | the header's bytes as they lie in the block log row (S2) | as the block has it |
| State deltas for a joiner (`/native/admin/rs/state-delta/<N>/next-header`, the delta message of the stream) | `hashed` of block N + 1 | absent |
| What a producer signs | the id | not in it |

**L1. A light-record header is exactly `hashed`.** The headers of tables
97 and 98 (`startHeader`, `commitHeader`, `endHeader`, `finality.headers`;
the row of `firstBlock`), the headers a snapshot's light records are
derived from as they are stored, and a delta's next-header are the bytes
`hashed` of section 2, nothing added or left out. A reader's id for such
a header is the SHA-256 of the bytes as stored, with the block number
(bytes 36 to 40 of them, least significant first) written over the first
four bytes, most significant first. A reader does not decode and pack the
header to get the id, and refuses a header that has `authCode`. In Rust:
`packed_header_block_id(stored)`; `header_without_auth_code(stored)`
returns the stored bytes themselves.

The vectors of L1 are the cases of `block-header-v2.json` as they are:
`hashed` is what a record holds for the header `header`, and `id` is the
SHA-256 of `hashed` with the number over it. Held by
`rust/node/psinode/tests/light_records.rs`:
`the_worked_examples_of_the_write_up` (every case of the file) and
`the_headers_the_records_hold_are_the_bytes_hashed_and_hash_to_the_blocks_id`
(the rows a node wrote, for headers with `previousDelta` and a block that
has `authCode`).

**L2 (P). A hash is over the bytes on the wire.** Every id and every
signed digest of an object that arrives as bytes is computed over THE
BYTES RECEIVED, a slice of them, never over a value unpacked and packed
again. A node that makes an object packs it once, and from then on
carries, stores, sends and hashes those bytes. (The owner's word,
2026-12-10: "hashes should always be over bytes on the wire, not
decoded re-encoded data".) Where a digest is over something other than
a slice of the bytes, it is a DERIVED FORM, and each is listed below:
there are no others.

**L3 (G). Received bytes are refused unless they are exactly the packing
of what is read from them.** The bytes of a header, a block, a signed
block, a commit to a delta set, a `BlockConfirm`, a peer message, a
state checksum or its signature, taken from a peer, a block log row, a
record, a proof, a joiner's stream or a snapshot: no place the type does
not have, no place at the end that holds nothing, no offset or byte that
packing would not write. Refused with a message that says so, before
any hash is taken, any signature is checked or anything is stored or
sent on. So one object has one byte string. With L2 in place this is a
guard, not what makes a hash right: L2 gives the same id on every node
for the same bytes with or without it; L3 keeps a second byte string
for the same object from existing at all.

Why both: PSSZ lets a reader skip places it does not know. A header with
six places whose fourth (`deltaSet`), fifth (`deploymentRoot`) and unknown
sixth hold nothing can be read as the header without them, but its bytes
hash to another id. A node that
hashed the bytes and a node that packed what it read would disagree
about the block; a node that packed and hashed would still store and
send on the other bytes under the first id. (Found by the C++ twinning
agent, on both nodes: `header_without_auth_code` and
`headerWithoutAuthCode` took such bytes; with four places and the fourth
empty both refused.)

In Rust: L3 is one function, `psibase::exact_pssz` (read, pack, compare).
L2 is `packed_header_block_id(bytes)` for a header's bytes wherever they
lie: `packed_signed_block_header_bytes` and `packed_block_header_bytes`
find them in a block's bytes, `stored_header_bytes` in a stored row,
`BlockInfo::from_packed` gives the header with that id, and
`stored_block_id(row)` the id of a row.

Each place bytes come in. "Digest": what an id or signed digest there is
taken over; **received** is a slice of the bytes that came.

| Entry | Object, from | Digest | L3 |
|---|---|---|---|
| `ForkDb::insert` (`psinode-native/src/fork_db.rs`), from `BlockMessage` (34) | the block id, of a `SignedBlock` from a peer | **received**: the header's bytes as they lie in the block's bytes. WAS a repack (`BlockInfo::new(header)`) | the whole `SignedBlock`. WAS a reader that skips; the raw bytes were kept, stored and sent on |
| A block this node makes (`insert_block`) | the block id | the bytes it packed once, the same path | its own |
| `from_stored`, `stored_block_id`, `stored_header` (`rust/psibase/src/block_store.rs`): `BlockPartsMessage` (47) and block log rows; `ForkDb::get`, `get_block_id`, `get_block_by_num`, `get_stored`; the block compressor | the block id of a stored row | **received**: bytes 5 to 5 + n of the row. WAS a repack (`block_id(&stored_header(row))`). A row of message 47 is first made a `SignedBlock` this node packs (the parts are inflated), and that is what `insert` hashes: a derived form, D4 | the header's bytes and each inflated part (transactions, subjective data, proofs, commits). WAS a reader that skips |
| `read_light_header` (`fork_db_light_records.rs`): headers of records 97, 98, 99 and of a proof's `reveal.headers` | the block id | **received**: the record's bytes (L1). WAS a repack | the header |
| `delta_proof::verify`, `delta_join::attested` | the first block's id against the trusted genesis; the ids of the changes and of the reveal | **received** for the first block (the header's bytes in the proof's `SignedBlock`) and for the reveal's headers. The headers of `changes` after the first go through `ForkDb`'s light path (next row) | the proof, each `SignedBlock`, the `BlockConfirm` |
| A delta's next-header: `delta_join` (`--trusted-head`), `delta_sync` | the id held against the trusted head | **received**. WAS a repack. The chain link between the headers of one run (`previous` against the header before) is still `block_id` of the header read: REMAINS a repack, equal by L3 | the header |
| `delta_stream::read_delta_frame`, `delta_sync::link` | the next-header of a streamed delta: its id, held against the trusted head and the link of the next | **received**: the frame carries `next_id`, of the header's bytes as the message has them. WAS a repack | the header |
| `BlockHeaderMessage` (44), the headers of a delta proof (`delta_proof.rs`) and the snapshot's light headers (`snapshot.rs` `recv_block_header`, `fork_db_snapshot.rs` `push_light_header`) | the block id; the light record's header; the block log's row of the header | **received**: `push_light_header` is given the signed block's bytes; the id, the record's header (`header_without_auth_code` of the bytes) and the row (`stored_from_packed`) are of them. WAS a repack | the frame, and the `SignedBlock` the message carries as bytes. WAS a reader that skips |
| `execute` of a block the fork database holds (`ForkDb::execute_block`) | the id of the block's state | **received**: the state made at insert, whose id is of the bytes that came, is the one executed; the id the executor computes from the header it built is compared with it. The free function `execute_block` (replay, tests) and `create_snapshot.rs` take the id of a header this node holds as a value: REMAINS a repack, of a header that was held to L3 when it came in | (inside) |
| The head of a state a joiner made from a delta or a set (`state_deltas.rs`: `apply_block_deltas`, `apply_set`) | the id the applied status row gives its head, held against the id of the head's header | **received**: the header's bytes as they lie in the status row that was applied (`packed_status_head`), and `packed_header_block_id` of them; bytes that are not exactly a header's are refused with the same text ("the state's head has another id than its header"). WAS a repack (`block_id` of the header read from the row) | the status row is read with a reader that skips; its head's header is held to L3 by the id check |
| A snapshot file (`load_snapshot.rs`) | ids of the blocks in it; the state signature | REMAINS a repack, equal by L3 | each block, the `StateChecksum`, each `StateSignature`, the `BlockConfirm` |
| A transaction (`transaction_id`; its leaf of the tree under `trxHash`; the proofs over it) | the transaction id, the leaf (which is over the id), what its signatures are over | **received**, always was: the carried bytes of `Nested<Transaction>` | the lists around the transactions; the inside of one by `Nested`'s own validation |
| `trxHash`, the part of commits, of a block that is received (`ForkDb::insert`: `received_body_matches_header`, R7) | the leaf of `deltaCommits` in the tree | **received**: the part's bytes as they lie in the block's bytes (`packed_block_parts`). WAS a repack. When a block is executed without that check having been made on these very bytes (a block read from the block log; `block_context.rs`), the commits are packed again: REMAINS a repack, of a row held to L3 when it was read | the list of commits |
| Signed peer messages (prepare, commit, view change, confirm, leave: `node.rs` `check_signature`; `SignedMessage::unpack`) | the signature of the sender | **received**, always was: the type byte and the message's bytes as carried (`data`) | the frame in the serializer, and `data` where the message is read (`SignedMessage::unpack`). WAS a reader that skips for `data`: a prepare with a place no node knows verified as a message over its bytes as carried, and could not verify again inside a `BlockConfirm`, where the message is packed from its members (D3) |
| `auxConsensusData` (`bft.rs`, `snapshot.rs`, `load_snapshot.rs`), stored in the block's data row and record 96 | the producers' signatures inside it | a derived form, D3 | the `BlockConfirm`. WAS a reader that skips; the bytes were stored as they came |
| `DeltaCommit` (48) and a block's commits | the producer's signature | a derived form, D2. Nothing is hashed from a commit's packing except the `trxHash` part above | the message; the list in a block |
| State signatures (message 42, a snapshot file: `StateSignatureInfo::new(checksum)`) | the producer's signature | a derived form, D5, built from a `StateChecksum` that was READ: its packing (65 to 203 bytes, with optional places) is hashed after being packed again. REMAINS a repack, equal by L3 | the message; the file's rows. WAS a reader that skips |
| `consensusState` and the hash of a `JointConsensus` (`BlockHeaderState`) from a received header's `newConsensus` | the header's `consensusState`, checked against the node's own | REMAINS a repack: the node packs the `JointConsensus` it holds (the current set and, from `newConsensus` as read, the next) and hashes that. Equal by L3 for the part that came in a header; the rest is the node's own | the header |
| A light record's header written by a node that received the block (`light_header_of`, `light_header_of_state`) | what the record holds, and what the next reader hashes | **received**: `header_without_auth_code` of the header as it lies in the bytes the fork database holds for the block. WAS a repack. Where the bytes held do not give a header (after L3 at insert: never) the record is not written and the caller has an error, "block N: the bytes this node holds for it do not give its header (...); a header is not packed again in their place" (L2); the same for the id (`block_info_of`). WAS a silent repack. A state the fork database holds no block for (made from a snapshot, or by this node) has its header packed | (written, not read) |
| The block log row of a block that came as message 34 (`block_context.rs`; the row a sender makes for the compressor, `blocknet.rs`) | what later readers take the id from | **received**: `stored_from_packed`, the header and every part as they lie in the bytes that came; none is packed again. WAS a repack. A block that came as parts (47) is stored as the row that came | (written, not read) |

**Derived forms**: digests that are not over a slice of received bytes.
Each is built from named members in a fixed layout, so no choice of
packing enters it.

| | Digest | Why it is not a slice |
|---|---|---|
| D1 | The block id: SHA-256 of the header's bytes with `authCode` cut out (section 2) | `authCode` is megabytes at times and is not part of the id. Done as an edit of the RECEIVED bytes (`header_without_auth_code`: the code's place is dropped or made `00` and the offsets after it moved), never by unpacking and packing; for a header without `authCode` it is the bytes themselves |
| D2 | What a commit to a delta set signs: `"psibase.dcommit\0"`, the producer (8 bytes), `through` (4), `commit` (32): 60 bytes | Joins members under a domain tag; the commit's packing also holds the proof |
| D3 | What a prepare or commit inside a `BlockConfirm` signs: the type byte and the packing of `{blockId, producer, signer}` (and for a prepare its own members) | A `BlockConfirm` carries the signatures and the signers, not the messages that were signed: the message is built again from the block's id and each signer. `CommitMessage` cannot change; `PrepareMessage` is extensible in PSSZ, so its signed form is "packed with exactly its members" |
| D4 | The id of a block that came as parts (message 47) | The parts come compressed; the header's bytes in the row ARE the header's, and the id is taken from them once the row is stored. On receipt the node inflates the parts and packs the `SignedBlock` once, and from then on that is the block's bytes |
| D5 | What a state signature signs: SHA-256 of the packing of `StateSignatureInfo` (a prefix and the `StateChecksum`'s two hashes, fixed size) | Joins a domain prefix and members; the object has no variable part |
| D6 | What a block signature signs: the packing of `BlockSignatureInfo` (a prefix and the block id) | The same |
| D7 | `trxHash` (`block-sections.md`, section 2): the root of a tree with a leaf for each transaction and for each section after the proofs, and a hash over the proofs | A block's parts come as separate compressed parts or inside one `SignedBlock`; a transaction's leaf is over its id (of the carried bytes) and its subjective data as a list, a section's leaf over the section's bytes, the proof hash over each transaction's proofs as a list |

**What remains a repack** (the rows above that say REMAINS): L3 makes
each equal to the received bytes, so no id or digest can differ today.
They are of two kinds.

1. A value this node holds, not a received object: the id of a header
   read back from the node's own state or block log (the free function
   `execute_block` of replay, `create_snapshot.rs`, a block of the
   block log executed again); the header of a light
   record for a state that has no block in the fork database.
2. A derived form built from a value that was read. The hash of a
   `JointConsensus` is of the node's own consensus state (which holds
   `newConsensus` as read from a header) and is compared with the
   header's `consensusState`. `StateSignatureInfo` (D5) is built from a
   `StateChecksum` as read from message 42 or a snapshot file, packed
   again. A snapshot file's block ids (`load_snapshot.rs`) are of
   headers as read. To finish: the handler of message 42 and the
   snapshot loader carry the checksum's and each header's bytes as they
   lie in what came; a consensus state keeps the bytes of the
   `newConsensus` it was given.

Shown below L3 (`rust/psibase/src/block_store.rs`,
`a_row_and_the_hash_of_the_commits_are_of_the_bytes_received`): for a
block whose part of commits is not what packing gives, the hash is over
the bytes that came and the row holds them; and for every combination
of sections the row made of the bytes is the row made of the block.

What L3 does not reach, and why that is sound:

| | |
|---|---|
| The inside of a transaction (`Nested<Transaction>`) | Its id and its signatures are over its carried bytes (L2 holds outright). Two byte strings that read as the same actions are two transactions with two ids, each needing its own signatures |
| How a part of a stored block is compressed | The row is not hashed. Two rows with the same parts inflated are the same block |
| Rows of the node's own store read back | They were held to L3 when they came in, and are read through the same functions |

The 23 `refused` cases of `block-header-v2.json` include an unknown sixth
place after an absent `deploymentRoot`, with and without `deltaSet`, and
after a root. They
also exercise a redundant empty fourth or first place. The last has its
place more INSIDE the header: a producer's claim of `newConsensus` with a
fixed part of 40 where a claim's is 36. A transaction's claim of that
shape is taken, by the first row of the table above
(`signed-transaction.json`, `takenLonger`); a claim in a header is exact
with the header, and the exact reader refuses it in the same words as a
place after the header's own. The `notExact`
cases of `delta-attest.json` cover a commit with a
second place, empty or populated, in message 48 and a stored block row.
Tests, `rust/node/psinode-net/tests/block_header_v2.rs`:
`bytes_that_are_not_exactly_a_packed_header_are_refused` (L3 on the
file's forms) and
`a_block_a_signed_block_and_a_message_with_a_place_nobody_knows_are_refused`
(a `Block`, a `SignedBlock`, message 34 and a prepare with a place
after their own that holds a number, bytes or nothing);
`delta_attest_vectors.rs` for the commits. L2 on its own, in the
library's unit tests (`rust/psibase/src/block_id.rs`,
`an_id_is_of_the_bytes_received_and_bytes_that_are_not_exact_are_refused`):
for a header's bytes, a signed block's and a stored row's, refused with
L3 on, and with L3 switched off the id is that of the received bytes
and not of the header packed again. The switch exists only in that
crate's unit-test build (`cfg(test)`): a build of the library for a
node has no flag and no read of one (`nm psinode-rs` shows no
`EXACT_GUARD` symbol).

Cost of L3, measured (release builds, an M-series Mac). The rule is
read, pack, compare; `psibase::exact_pssz` first reads with psio's
exact reader (`decode_strict`: it refuses a place the type does not
have as it reads, and costs what the read costs), and only for bytes
that reader refuses falls back to the rule. The exact reader also looks
inside a packed value (a transaction) and L3 does not, so a block with
a transaction that has a place nobody knows is refused by the exact
reader and taken by the rule: L3 is unchanged. The two are held to
each other over the vectors, the refused forms, a block with
transactions and every one-byte neighbour, cut and tail of each
(`the_exact_reader_and_packing_again_answer_the_same`, 41,000 inputs:
whatever the exact reader takes is its own packing), and on every call
in a build with debug assertions.

| A `SignedBlock` of 1,000 transactions | |
|---|---|
| read (a reader that skips) | 94 us (363,289 bytes) |
| read, pack, compare (the rule, and what the node did) | 122 us: 28 us more |
| `exact_pssz` now | 97 us: 3 us more |
| one SHA-256 of its bytes, for scale | 110 us (3.3 GB/s, the processor's SHA instructions) |

(`the_cost_of_the_exact_reader` in `rust/psibase/src/block_id.rs`. An
earlier figure here, 620 us for the hash, was of a test build that
hashed with the portable code.) So every object is checked whole,
always.

**L4. A claim that names no service has exactly the empty proof.** A
claim is `{verifier, rawData}`: `verifier` is the 32 bytes of the hash
of the code that checks the claim, as that code is stored
(`claims-build.md`, H.2), and a proof is the bytes that are checked
against the claim by running that code. A claim whose `verifier` is 32
zero bytes (a producer without a key has `{32 zero bytes, empty}` in
the producers' set) names no code: nothing is run, and its proof is the
empty byte string and no other. (The rule's name and the words of its
refusal, `a claim that names no service has the empty proof`, are from
when a claim named its checker by an account; they are kept.) A proof
of one byte or more for such a claim is refused, wherever a proof is
held to a claim:

| Where | Refused means | Objective |
|---|---|---|
| A block's signature (`SignedBlock.signature`), producer without a key | the block is refused | yes: every node that runs the block checks it (a node that catches up on hash links checks the linked blocks' signatures as the link rule says) |
| A commit to a delta set (`DeltaCommit.proof`) | the block that holds it is refused; a commit that came as message 48 is dropped | yes |
| A signed peer message (prepare, commit, view change, ...) and each signature inside a `BlockConfirm` | the check of that signature fails, and the node does with the message or the `BlockConfirm` what it does with any signature that does not verify | yes for a `BlockConfirm` that a block or a proof carries |
| A block signature in a snapshot's headers | the header is refused | (a snapshot load) |
| A transaction's claim | refused WHATEVER the proof, the empty one too: a transaction's claim is checked by running the code it names, and there is none. Not new | yes, for a node that verifies transaction proofs; when a producer takes the transaction (speculative), in a block, and on replay it is the same call. A node set to take the producers' word for transaction proofs (`verify_transaction_proofs` off) runs no code of a claim and refuses this one all the same, in a block it executes: that a claim names code is asked without a run (`claims-build.md`, 4.3, "A node that runs no code of a claim") |
| A state signature of a snapshot (`StateSignature.rawData`): in a file's footer, in a snapshot transfer, and as message 42 | the signature is not counted, as one that does not verify: a file or a transfer without enough others is refused, a message is dropped. The file loader refused such a claim whatever the proof until 2026-12-10, so a snapshot file of a chain whose producers have no key did not load; the node's own checks (transfer, message 42) already went through `VerifyProver::prove` | (a snapshot load; a message) |

What existed before, and why it mattered. `VerifyProver::prove`
(`psinode-native`, and the same in `psinode-prover` and in the C++
`VerifyProver`) returned for such a claim before it looked at the
proof. Which hashes cover a proof:

| Proof | Covered by |
|---|---|
| A block's signature | NOTHING. The block id is of the header; the signature travels beside the block and is stored in `blockProof`. So anyone handing on a block of a producer without a key could put any bytes there, up to a message's size: every node took the block, stored the bytes and sent them on, and two nodes could hold different "signatures" of one block |
| `auxConsensusData` (a `BlockConfirm`) | nothing either; the same for each signature in it of a producer without a key |
| A commit's `proof` | `trxHash` (the part of commits), so only the block's producer chooses it; a producer could put bytes there that every node then stored |
| A transaction's proofs | `proofHash`, which the header's `trxHash` covers |

Chains whose producers all have keys were not affected. The block's
signature and the transaction's claim are tested; a commit's proof, a
message's signature and a `BlockConfirm`'s go through the same function
(`VerifyProver::prove`) and have no test of their own. Vectors:
`vectors/claim-without-service.json`. Tests, each seen to fail before
the fix where the rule is new:
`the_state_signature_of_a_producer_without_a_key`
(`psinode/src/load_snapshot.rs`: the empty signature was refused),
`a_block_of_a_producer_without_a_key_has_the_empty_signature`
(`psinode-native/tests/state_deltas.rs`: the block with one byte of
signature was taken), `a_transactions_claim_that_names_no_service_is_refused`
(`native_functions.rs`: passed before, the rule is not new there).

**L5. A change of consensus changes one thing.** A header's
`newConsensus` is held against the consensus it changes from (the
current one: the one in force for the block, not one that is pending).
A `Consensus` has two sides:

| Side | Members |
|---|---|
| The producers | `data` (the algorithm; each producer's name, `auth` claim and `finality` claim; their order) and `aggregateFinality` |
| The verify services | `services` (each account with the hash of its code) and `wasmConfig` (the configuration their code runs under) |

1. A header changes one side or neither. A header whose `newConsensus`
   differs from the current consensus on both sides is refused: "a change
   of consensus changes the producers or the verify services, not both".
2. Every claim of `newConsensus` (each producer's `auth`, each
   `finality` that is present, and `aggregateFinality`) names LISTED
   CODE of its `services`, or names no code (L4). Listed code is an
   entry of `vmType` 0 whose `codeHash` is the 32 bytes the claim has as
   `verifier`: all 32 are compared, and nothing of the entry's account.
   Otherwise the header is refused: "a producer's claim names a verify
   service the chain does not have yet". (The words are from when a
   claim named an account; they are kept, and say "verify service" of
   listed code.) This holds for a change of either side, so a change of
   the services does not take away code that a claim names. The rule is
   in one place, the library's `Consensus::claims_are_listed`, and
   which claims a record has is said in one place too
   (`Consensus::claimed_code`).
3. The first change of a chain is not held to 1 and 2: the change from
   the consensus with no producers that a chain starts with, which the
   chain's first block (block 2) announces. It sets both sides.

The reason: the verification of what the next set signs never depends
on code that the pending change brings.

Where it is checked: where a header's state is made from the header
(`BlockHeaderState::next`, every node, before the block is run), when a
block is closed (`BlockContext::write_revision`), and in both light
validators (`push_light_header`; the loader of a snapshot's headers).
The one function is `check_consensus_change`
(`psinode-native/src/header_validation.rs`).

What a producer does so that it never makes such a block:

| What is asked of a block | What the block does |
|---|---|
| A service writes the status row with a pending consensus whose services side is not the current one, in any block | the write fails: "a service does not write the verify services of a change: the node announces them from the state". One text in every block, whatever the put has on the producers' side: a put never writes the services side of a change |
| ... whose claims name code that its own list does not have, or that no entry of the list HOLDS in the state as it is now: an entry holds a hash where it has that hash, the code row of its account has the verify flag, that hash and `vmType` 0, and a row of stored code of that hash is there | the write fails with the text of 2 |
| In the chain's first block, a service writes the status row with a pending consensus | it is asked what the put of any block is, in the same order and the same words (its current consensus has no verify services and no limits, and the node writes the services side of the first change where the block ends, from the state), with one difference: the claims of that put are not asked about: they name code the current consensus does not list yet (3) |
| Outside the chain's first block, a service writes or removes a code row or a row of stored code (a flag taken off, the code replaced, the `vmType` changed, the row removed), and after the write a hash that a claim of the current consensus or of the pending one names is held by no entry of that record's list | the write fails: "a producer's claim names this verify service". The rule is stated by its result and asked after every such write; an account may lose its flag or its code while another listed account holds the same code. The first block is not asked: no claim is in office there, and the claims of its change name code of a list that the node writes where the block ends |
| A service writes the status row, and the put differs from the row before in anything but the pending consensus and the root of events of the header being built (the block's number, time, producer or any other member of that header; the head; the chain's id; the debug status), in any block | the write fails: "a service writes only the pending change and the root of events of the status row: the rest is the node's". The block's end forms the block's own header from the row. A service built before the row gained a member packs the row without it, and so is refused at every put until it is built again (`claims-build.md`, 4.3) |
| A service writes the status row with a pending consensus that is not the row's as it was and whose block number is not the block's, in any block | the write fails: "a change of consensus is numbered for the block it is asked in". The block's number is the node's own, here and where it is asked whether a change is pending (L6): not the row's and not the put's. A change of another number was announced by no header, and a later block's start made it current |
| A service removes the status row, in any block | the removal fails: "a service does not remove the status row". Each write of this table is held to the row as it was before the write, which the node wrote before any service of the block ran |
| A service writes the status row, or outside the chain's first block writes or removes a code row or a row of stored code, and the state has no status row; or a service writes the status row, and the row that is there does not unpack (states the node never makes, and with the row above no service does) | the write fails: "the state has no status row: the node writes one before any service runs" |
| The verify services of the state change (code set, flag set or cleared, the proof wasm configuration) in a block where a change is pending, or that is asked for a change of the producers | the block announces nothing of it. The first block after the pending change has ended compares the verify services of the whole state with the consensus and announces the difference, as a change of the services alone |
| A change of the producers is asked of that first block, when it has a difference to announce | the write fails with the text of 1; asked again in a later block it is taken when the change of the services has ended |

So of two changes that meet, the one that is pending or was asked for
first in a block goes first, and a change of the services that has
waited goes before a change of the producers asked for in the block
that announces it. The services of the state and of the consensus
differ while a change of them waits; what verifies a producer's
signature is the consensus's (the auth state keeps its own copy of the
code, by hash), as it is during any pending change.

Vectors: `vectors/consensus-change.json` (the two consensuses packed,
taken or refused, the text). Tests: `a_change_of_consensus_changes_one_thing`
(`header_validation.rs`, the vectors), `tests/replaced_change.rs`
(blocks made by a block context: what is announced and when, the writes
that fail), `consensus_sim/joint.rs`
(`producers_are_not_moved_to_claims_under_a_verify_service_in_the_block_that_installs_it`,
`a_verify_service_installed_in_the_block_that_changes_the_producers_waits`,
`a_change_of_the_verify_services_while_one_is_pending_waits`),
`tests/light_records.rs`
(`a_node_that_follows_takes_a_header_that_changes_one_thing`,
`a_node_that_joins_takes_a_header_that_changes_one_thing`).

**L6. One change of consensus at a time.** A change is pending from the
block whose header announces it until a block's `commitNum` reaches that
block; the block after that one is the first under the new consensus. A
header with `newConsensus` while a change is pending is refused, whatever
it announces: "a change of consensus is pending". The first header that
may announce again is the one of the first block under the new
consensus. (Before this rule a second announcement replaced the first
and the change started over at its block.)

Where it is checked: `BlockHeaderState::next` (every node) and both
light validators, before L5. The auth state a header's change starts
from is therefore always the current consensus's.

A producer never makes such a block, by L5's table: the verify services
of the state are announced only by a block with no change pending. And
a service's write of the status row that changes the pending consensus
while a change announced by an earlier block is pending fails with the
same text, whether it sets another, the same again from this block, or
none. (A change asked for in the block being built is not announced
yet; the same block may ask again, or for none, and the block then ends
as one that was asked for no change.)

Tests: `tests/replaced_change.rs`
(`a_block_asked_for_producers_and_a_verify_service_announces_the_producers`:
the writes that fail and the header that is refused;
`a_change_taken_back_in_the_block_that_asked_for_it_was_never_asked_for`:
a change taken back, or asked for again, in the block that asked for
it, and what that block announces),
`tests/light_records.rs`
(`a_node_that_follows_refuses_a_second_announcement_while_a_change_is_pending`,
`a_node_that_joins_refuses_a_second_announcement_while_a_change_is_pending`,
`a_joiner_takes_a_change_announced_after_the_end_of_another`).

**A test reads a block's header by number.** The Rust tester has
`Chain::block_header_bytes(num)` (the header's packed bytes as the block
has it), `Chain::block_header(num)` (decoded) and
`Chain::block_header_hashed(num)` (`hashed`), in
`rust/psibase/src/tester.rs`. They read the block log's row with the
tester's `kvGet` and take the header with `psibase::stored_header_bytes`
(S2: bytes 5 to 5 + n of the row), the one function of the SDK that knows
where the header lies in a row; no host function was added, so the C++
tester needs none either. A test does not read a row of the block log as
a `Block`.

A reader that takes members by their place in the first 152 bytes of the
fixed part (the `Relay` service's `read_header`) reads every form above
unchanged.

**A database of before the 4-byte time is refused.** No row of a database
says which version wrote it, and nothing converts one. A header or a
status row written while `time` was 8 bytes is not read as one of now by
any of PSIO's readers, the one that trusts its input included (C++:
`libraries/psibase/common/tests/block_time.cpp`). The first row a node
reads when it opens a database is the status row, and a node that cannot
read it does not start and says:

    the status row of this database cannot be read (<the reader's words>): it was not written by a node of this version

The node program written in C++ reads the row through a read-only opening of the store
before it opens it to write (`psinode`, `checkStatusAtOpen`), so a
database it refuses is left as it was, byte for byte, and the node that
wrote it still runs it. One that was not closed cleanly is first
recovered by the storage engine, which writes; the check comes after
that, and before anything of the node's is written.

## 5. What a node does with the two members

In the order a received block meets them:

1. When the block arrives (`ForkDb::insert`): the body is held to
   `trxHash` (`block-sections.md`, R7), before anything is executed. The
   header's id is over `previousDelta` already; nothing checks the member
   here.
2. When the block is executed, before it starts
   (`execute_checked_block_state`): on a node that has state deltas, the
   header's `previousDelta` is compared with the node's own delta of the
   block before (`state-deltas.md`, section 1, rule 5), and the block is
   refused if they differ. The tree of the body is not made a second
   time.
3. A producer sets `previousDelta` when it starts the block and `trxHash`
   when it finishes it. The tree under `trxHash` is started with the
   block, on the header's `previous`.

A node without proofs sections (`block-proofs = none`) makes and checks
state deltas as any node does: no proof is read by a transaction, so the
delta does not depend on the section.

A delta numbers the databases it holds itself
(0 `native`, 1 `service`, 2 to 5 `events0` to `events3`) and holds the
writes to `native`, `service` and `events1` to `events3` (section 10,
M4; `events0`, number 2, is in no block's delta). The block log (and so the rewriting
of a row in a later block's commit, when its compressed form is ready) is
in no delta, and neither are the light records, which are not written
through a block's session at all; 96 to 98 are not numbers of the delta
form (`state_delta.rs`, test `what_is_not_a_delta_is_refused`).

## 6. What the node program written in C++ builds

One list; the section named has the rule and its vectors.

**The header (this file).**

- `BlockHeader`: `trxMerkleRoot` renamed `trxHash`; `previousDelta`,
  `optional<StateDeltaRef>`, after `authCode`; `StateDeltaRef`.
  `BlockInfo::makeBlockId` keeps `previousDelta`. Vectors:
  `block-header-v2.json`.
- `libraries/psibase/common/tests/rust-twins.json` has none of
  `BlockHeader`, `Block`, `SignedBlock`, `StateDeltaRef`, `StatusRow`,
  `BlockInfo` today, so `psio_twins` does not hold either node to these
  types. They are added there with the twin.
- The light records: the same rule, the member kept
  (`LIGHT-RECORDS.md`, "A header without `authCode`").

**Block sections (`block-sections.md`).**

- `Block`: `transactions`, `subjectiveData`, `proofHash`, `proofs`
  (section 1); the tree, `executionRoot`, `proofHash`, `trxHash` and a
  path (section 2); the
  checks R1 to R7 (section 9), R7 at arrival.
- `InitMessage` version 2 with `proofs` and `compressed` (section 4), and
  what is sent to whom; a node without proofs never signs (section 5).
- The stored block, S1 to S7 (section 11): every write and read of the
  block log, the snapshot file kept as PSSZ.
- `BlockPartsMessage`, type 47, W1 to W7 (section 12).
- Section 7 (asking for a section afterwards) is specified and built by
  neither node.
- Vectors: `block-sections.json`. `peer-messages.json` is made by C++
  nodes and has the frames from before (`InitMessage` version 0, blocks
  with the root): `golden_frames_round_trip` and `simplest_frames_by_hand`
  of `rust/node/psinode-net/tests/golden.rs` fail against it until it is
  made again. So does `a_file_whose_rows_do_not_match_its_checksum_is_refused`
  of `rust/node/psinode/tests/snapshot.rs`, against the stored snapshot
  fixture (`rust/node/psinode-difftest/fixtures/single/`), whose blocks
  are of the form before.

**State deltas (`state-deltas.md`).**

- The canonical bytes and which record a row has (sections 2 and 3); the
  id, the file's of the profile `unixfs-v1-2025` (section 4). Vectors:
  `state-deltas.json`.
- Making a block's delta, naming it in the next header, refusing a block
  whose header names another, with no check skipped (section 1); the
  reference of each block's delta kept in the store, apart from the
  bytes (section 6); `headDelta` in the signed `StateChecksum`, carried
  and checked by both ways of loading a snapshot (section 6a).
- Joining by deltas (section 5).
- Merging, which deltas are merged and when, the delta set (sections 10
  and 11). Vectors: `state-delta-merge.json`.
- Not consensus, each node's own: how deltas are served and fetched, the
  merge thread and its files (sections 5 "How a node gets them", 12).

**Services (owned by neither node's agent; listed in section 8).**

## 7. What combining changed in either piece of work

Nothing of what a node accepts or computes under either definition
changed. What did:

1. **Readers of the block log in the state-delta code read the stored
   block.** They read a row as the PSSZ of `Block`, which a row no longer
   is: the merge thread (the id of block N from the header of N + 1), the
   delta stream, `/native/admin/rs/state-delta/<N>/block` and
   `/next-header`, and `psinode-rs-delta-bench`. They now read the header
   from the row (`Database::get_block_header`, nothing inflated) or the
   block (`get_block`). What they answer is the same bytes as before:
   `<N>/block` is still the PSSZ of the `Block`.
2. **The light records read the stored block.** `block_time_micros` read
   a row as the PSSZ of `Block`; it reads the row's header. The
   header-only blocks the records' checks build are
   `Block::header_only`.
3. **A light record's header is `hashed` with `previousDelta` in it.** No
   code changed (`light_header_bytes` drops `authCode` and nothing else),
   but what `LIGHT-RECORDS.md` said did: "absent, `authCode` takes no
   bytes" holds only for a header without `previousDelta`, which is the
   first block's alone. A reader of the records that is not built with
   this header (a service compiled against a `BlockHeader` without the
   member) does not read them.
4. **The block context keeps its header after its block is finished.**
   Block sections moved the finished block out of the context
   (`ForkDb::finish_block`, to save a copy of the body), leaving an empty
   header there; the tests of `tests/replaced_change.rs` read the
   header from the context after the block is finished, also when the
   fork database has refused it. The body is still moved; the
   header is copied and stays.
5. **Where the head moves, both happen, the delta first.** Push levels
   hold what `onBlock` answered until the block is the head
   (`release_block_hold`); state deltas put a block's delta in its file
   before a received block becomes the head (`set_head_executed`, which
   waits for the delta thread). At the two places a received block
   becomes the head the order is: the delta's file, the head, the held
   replies. So on a node that has state deltas a held reply of a
   received block also waits for that block's delta to be written; push
   levels alone did not wait for it. A block the node produced does not
   wait (its state before is kept beside the head instead), and its
   replies go as before. The hold still wraps `onBlock` alone in
   `BlockContext::write_revision`: the compressed rows are replaced
   before it, and the delta thread is told the block is closed after the
   revision is made.
6. **Test executors write stored blocks.** The scripts of
   `tests/light_records.rs` and `tests/bft_producer.rs` wrote the PSSZ of
   a block to the block log; they call `Database::put_block`.
7. **`psinode-rs --help`** has 17 options of its own (6, the 3 of block
   sections, 8 thread options with `confirm-retention`); `tests/cli.rs`
   counts them.

8. **A program built with the header as it was reads less than block
   sections promised.** Block sections kept the header's layout so that a
   reader compiled before (a service that reads the status row) reads
   every member it knows and packs the header back to the same bytes.
   With `previousDelta` present it still reads every member it knows
   (`trxHash` as `trxMerkleRoot`), but what it packs again has lost the
   member: its bytes, and an id computed from them, are not the block's
   (`rust/psibase/src/block_id.rs`,
   `a_reader_of_the_header_as_it_was_finds_its_members`).

Stale in `block-sections.md`, written before the `db` service read
headers: the table of R5 says `packages/system/Db/src/Db.cpp` passes rows
on and need not change. It now finds the header inside the row itself
(section 8).

## 8. Services: what does not work on a chain of this form

Not changed here. The services under `packages/` are psibase-ea's, which
makes every edit of this section in one commit that lands in the same push
as the node change of both nodes; until then the tests of those services
(Explorer's, for one, which names `trxMerkleRoot`) are red on the node
branches, as expected.

1. **`db`: `blockHeader` and `blockHeaders` fail on every block.**
   `Db.cpp` finds the header with `blockLogHeaderSlice`
   (`packages/system/Db/include/services/system/BlockLogRow.hpp`), which
   reads a row as the PSSZ of `Block`: fixed size at byte 0, the header's
   and the transactions' offsets at bytes 4 and 8. A stored row begins
   `01`, `le32(n)`, the header: the three numbers it reads are not those,
   and it aborts with `block log row is not a block` or returns bytes
   that are not the header. The file has the fix written and not called:
   the body of `blockLogHeaderSlice` becomes
   `return storedRowHeaderSlice(prefix, rowSize);` and
   `blockLogHeaderPrefix` becomes `storedRowHeaderPrefix` (5). `idOf` then
   works as it is (`previous` of the next row's header, or the status
   row). `blockRange` reads keys only and works now.
2. **Everything that reads headers through `db` fails with it:**
   Explorer's block list and block pages (`Explorer.cpp`), the `Merkle`
   query service (`header_of`), and what is built on them.
3. **C++ services and tests decode `BlockHeader` and `Block` with the
   C++ `block.hpp`**, which has neither member: `Explorer.cpp`
   (`psio::from_pssz<BlockHeader>` of what `db` returns; a header with
   `previousDelta` has a fixed part of 164 bytes), `Db.cpp` (`idOf`'s last
   resort), `Explorer-test.cpp`, `Db-test.cpp` and
   `packages/psibase_tests/test/test_subjective.cpp` (`kvGet<Block>` of
   the block log, which is a stored row). They follow the C++ twin.
4. **`trxMerkleRoot` by name:** Explorer's GraphQL and UI
   (`plugin/src/block_log.rs`, `ui/src/lib/types.ts`,
   `ui/src/pages/block-detail.tsx`, `test/Explorer-test.cpp`), a comment
   and two tests of `packages/user/Relay/core`. The Rust services are
   built against `rust/psibase`: `Relay/core/src/tests.rs` (two
   `BlockHeader` literals, also without `previousDelta`) does not compile
   until it is changed; `packages/user/Relay/testing/src/lib.rs` reads
   the block log as the PSSZ of `Block`.
5. **`Merkle` and `Relay` hold headers as `hashed`, and make them by
   decoding and packing again.** They should call
   `psibase::header_without_auth_code` and `packed_header_block_id`
   (section 2) on the bytes they have:
   - the `Merkle` query service (`merkle+1`,
     `packages/user/Merkle/query-service/src/lib.rs`): `header_of`
     decodes what `db` returned, and `header_bytes` packs
     `BlockHeader { authCode: None, ..header }`;
   - `Merkle` core's receipts (`packages/user/Merkle/core/src/lib.rs`):
     the same re-encoding where a receipt is made, and where one is
     checked it decodes the header and refuses bytes that do not pack
     back the same;
   - `relay-testing` (`packages/user/Relay/testing/src/lib.rs`): `header`
     reads the block log as the PSSZ of `Block` (a row is a stored block
     now) and `header_bytes` packs the header again; `Chain::block_header`
     and `Chain::block_header_hashed` are what it wants.

   Built against this tree's `rust/psibase` the re-encoding gives the
   right bytes today; a module built with a `BlockHeader` that lacks a
   member the header has does not.
6. **A stored row can have a fourth part** (section 10, S8). Nothing
   under `packages/` reads past the header of a row today
   (`storedRowHeaderSlice` reads the header, which is where it was). A
   service that reads the sections of a row, when one is written, must
   take a row that ends after the proofs part and a row with a fourth
   part `01`. A Rust service built against `rust/psibase` gets the member
   `Block::failedEvents` from `from_stored`. No struct literal of `Block`
   is under `packages/`.

## 9. Not verified

(Written before index threads were combined with this header. Section 10
has what was run since.)

- The two together on running nodes. The tests run are the cargo tests
  of both pieces of work and of the light records, the hold and the fork
  database; no node was started, so the row compressor and the delta
  thread have not run in one process, and no chain was booted (the
  services of section 8 would have to be changed first for Explorer to
  be looked at). `rust/node/psinode/live/state_deltas_live.py`,
  `state_deltas_restart_live.py`, `state_delta_merge_live.py` and
  `programs/psinode/tests/test_block_proofs.py` are the live checks.
- A node that joined by deltas has no block log below where it joined,
  and so no row in `firstBlock` and no producer change records from
  before: neither piece of work says what its light records are.

## 10. Where index threads meet the header (the meeting rule)

Index threads (`rust/node/psinode-native/INDEX-THREADS.md`) run a block's
index requests on threads of their own, in the databases `events1`,
`events2`, `events3` (`DbId` 17, 18, 19). They give the block three
things: the record of the index requests that failed, the header's
`eventMerkleRoot` on a chain with a root service, and the writes to the
three databases. This section says where each goes in a block of this
header. The rules are M1 to M5.

### M1. The join comes first

The **join** is the point where the thread that builds or executes the
block has waited for every index thread to finish the block's index
requests, the root service's `endBlock` and the removal of erased rows.

1. The join happens when the block is closed, before anything of the
   header is decided.
2. After the join, in this order: the record of failed events is known
   (M2); its leaf is fed to the tree and `trxHash` is finished (M3);
   `eventMerkleRoot` is set; the id is computed; the block is signed.
3. The writes of the index threads enter the block's write log after the
   join and before the block's delta is closed (M5).

In the Rust node the join is the first thing
`BlockContext::write_revision` does.

### M2. The record of failed events is a block section

```
Block {
    header:         BlockHeader
    transactions:   vector<nested<Transaction>>
    subjectiveData: vector<vector<bytes>>
    proofHash:      Checksum256
    proofs:         optional<vector<vector<bytes>>>
    failedEvents:   optional<bytes>                  // new, last
}
```

1. `failedEvents` is the block's record of failed events, in the form
   INDEX-THREADS.md defines ("The record of failed events": one byte that
   says what a set bit means, the count of the block's index requests in
   16 bits, one bit an index request). It is a few kilobytes at most.
2. It is **not** in any transaction's subjective data. (Before this
   header it was the last entry of the subjective data of the block's
   first transaction. That place is gone: a transaction's subjective data
   is hashed when the transaction joins the block, and the record is
   known only at the join.)
3. **Present exactly when at least one index request of the block
   failed.** A block without index requests, and a block all of whose
   index requests were indexed, has the member absent.
4. It is the last member of `Block` and optional. PSSZ leaves an absent
   last optional member out. So a block without the section has exactly
   the bytes, the header and the id of a block of `block-sections.md`:
   nothing of sections 1 to 9 changes for such a block.
5. A block with the section and without its proofs section has a place
   for `proofs` in its fixed part (the member is no longer the last one).
   The vectors hold the bytes (`vectors/block-sections.json`,
   `failedEvents`).
6. The producer writes the section at the join. A node that follows, a
   node that replays its block log and a tool read the record from the
   section and from nowhere else.

### M3. What in the header commits to it

The tree under `trxHash` (`block-sections.md`, section 2) has a leaf for
the section. With `F` the bytes of `failedEvents`:

```
the section's leaf = SHA-256( 02 ‖ F )
```

It comes after the leaf of the last transaction, and before the leaf of
`deltaCommits` where the block has commits
(`delta-set-attestation.md`, section 9). `proofHash` and the way
`trxHash` is made of the root and `proofHash` are as for any block.

1. With the section absent there is no such leaf: the root, `trxHash`
   and the id are those of the block without index requests.
2. A section that is there has its leaf, even if the record has no
   bytes.
3. The leaf's first byte is `02`. A transaction's leaf hashes a first
   byte `00` and a node `01`, so the section is not taken for a
   transaction, and no body with the section has the tree of a body
   without it.
4. The tree is still fed in order. A producer feeds each transaction's
   leaf as the transaction joins the block and feeds the section's leaf
   once, after the join (M1).
5. `proofHash` does not cover the section. The section is needed to
   compute the state, the proofs are not.
6. The header has no new member.

### M4. Where the section is held, sent and checked

| Where | Form |
|---|---|
| `Block`, `SignedBlock`, `BlockMessage` (34), a snapshot file with `--blocks` | The member `failedEvents` of the PSSZ |
| The block log, `BlockPartsMessage` (47) | A fourth part of the stored block (below) |
| A block sent or stored without its proofs section | **The section is there.** A node that executes blocks needs it. Leaving the proofs off does not touch it |
| A header-only block (`Block::header_only`, a snapshot without `--blocks`) | Absent, like the rest of the body |

The stored block (`block-sections.md`, section 11) with the section:

```
row  = 01
       le32(n) header
       proofHash
       part                 transactions
       part                 subjectiveData
       part                 proofs
       [ 01 le32(n) bytes ] failedEvents: the record's bytes
```

- **S8a (the fifth part; `delta-set-attestation.md`, section 9).** S8
  below is as it was written for the fourth part alone. Since
  `Block::deltaCommits` a row may also have a fifth part and the fourth
  may be `00`: section 9 of that file has the whole rule, and it
  replaces "Nothing follows the fourth part" and "Any other first byte
  there is refused".
- **S8.** A row without the section ends after the proofs part: the
  bytes it had. A row with the section has a fourth part after the
  proofs part. The fourth part is always `01` (as it is). Any other
  byte after the proofs part is refused like any byte after a row's
  last part (`it has bytes after its last part`): `00` and `02` are not
  forms of the fourth part. Nothing follows the fourth part.
- The form byte stays `01`. No row of an earlier form exists.
- The compressor does not touch the fourth part. `stored_without_proofs`
  (the row sent to a peer that asked for no proofs) keeps it.
- W5, step 1: the length of the fourth part is added to the sum that is
  held to 16 MiB.

The order of the checks, for a block a node is given:

| When | Check | Refused with |
|---|---|---|
| Arrival (R7, step 3) | The tree is made with the section's leaf as M3 says, and `trxHash` must be the header's | `block body does not match trxHash` |
| Before the block's first transaction runs | The section, if present, is a valid record: the one record of what it says (INDEX-THREADS.md, `unpack_record`) | `the block's record of failed events is not valid` |
| At the join | The record's count is the number of index requests the block made; an absent section on a block where an index request failed here, a marked request that was indexed here, an unmarked request that failed here, and a marked request of the thread that cannot fail each refuse the block | `the block's record of failed events does not match its index requests`, or the index thread's own message |
| After the join | The header the node built (with `eventMerkleRoot`) must have the block's id | as before |

A node does not make the tree twice (R7): the tree checked at arrival
has the section's leaf, and execution holds the node's own failures to
the section.

### M5. The events databases are state like any other

1. **In the state delta.** A block's delta holds the block's writes to
   `events1`, `events2`, `events3` as delta databases 3, 4, 5
   (`state-deltas.md`, section 14). The record kinds, the key order and
   the order of the databases are the delta format's: nothing is special.
2. `events0` (delta number 2, `DbId::WriteOnly`, the history index) is in
   no block's delta and under no root: it is not consensus. The history
   index is each node's own. The bytes of the file store's replicated
   chunks are rows of that database too, and are not a node's own: a row
   of `service` names each by its hash, and a snapshot file carries them
   (gofractally/psibase#3522; `rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md`,
   "Rows of 1"). No delta carries them.
3. **When the writes enter the write log.** An index thread keeps the
   records of its own writes while it works. The thread that executes
   the block appends them to the block's write log after the join and
   before the delta is closed. A failed event's writes were undone on
   its thread and are not in the records.
4. **A node built from deltas holds the same events databases, byte for
   byte, as one built by running the blocks or from a snapshot**: the
   same rows with the same values in `events1` to `events3`, and so the
   same roots.
5. **In the header, through `previousDelta`.** The header of block N + 1
   names the delta of block N, so it commits to every write block N made
   to the events databases. `eventMerkleRoot` is another thing: the root
   the chain's root service reported, computed by that service.
6. **In the state checksum.** `StateChecksum.eventsRoots` holds the roots
   of the three databases as a whole (INDEX-THREADS.md, "Snapshots and
   the signed state checksum"). A delta holds one block's changes; a root
   holds the whole database. Neither can be computed from the other
   alone, so both stay: nothing is redundant. The checksum also names
   the delta of the block itself (`StateChecksum.headDelta`,
   `state-deltas.md`, section 6a): a node loaded from a snapshot holds
   the next header to it, and no check is skipped.

### What was built and run

`rust/node/psinode-native/INDEX-THREADS.md`, "With header v2", has the
list of tests and the live runs.

## 11. Tests that were red until the services followed, and what is still red

The services have the header since 2026-12-09 (`claude/header-v2-services-2`:
`Db`, `Explorer`, `Merkle`, `Relay`, and the C++ header mirror). The
Python node harness boots a chain on the Rust node again (Explorer's
`blocks` query answers).

### 11.1 Made again by the Rust node (14 of the 16)

The fixtures below were captures of the node program written in C++ in the old block form. They
are now captures of the **Rust node** of this branch (2026-12-09). They pin
what the Rust node writes, sends and signs. They do not compare it with
another node. Tests and files whose names said "cpp" are renamed.

| Test (crate, file, tests) | Fixture | Made with |
|---|---|---|
| `psinode-difftest`, `tests/chain.rs`: `status_row_matches_the_chain`, `signatures_verify_over_rust_preimages`, `blocks_decode_link_and_hash` | `psinode-difftest/fixtures/{single,cluster}` | `capture_chain.py --psinode-rs`, then `--reduce` |
| `psinode-difftest`, `tests/p2p.rs`: `a_tap_receives_the_chain_in_order`, `every_frame_round_trips`, `block_ids_are_the_ids_the_nodes_logged` (was `..._cpp_logged`), `message_type_coverage`, `signatures_verify_over_rust_bytes` | the same | the same |
| `psinode-difftest`, `tests/peer_vectors.rs`: `peer_vectors_are_current` | `doc/consensus/vectors/peer-messages.json` | the 23 `captured` frames taken from the new recordings (the first frame of each message type), then `PSIBASE_WRITE_PEER_VECTORS=1` |
| `psinode-net`, `tests/golden.rs`: `simplest_frames_by_hand`, `golden_frames_round_trip` | the same file | the same |
| `psinode`, `tests/snapshot.rs`: `a_file_whose_rows_do_not_match_its_checksum_is_refused` | `psinode-difftest/fixtures/single/a.light.reduced.snapshot.gz` | the capture |
| `psinode-prover`, `tests/node_signatures.rs` (was `cpp_signatures.rs`): `blocks_signed_with_every_kind_of_key`, `difftest_fixtures_verify` | `psinode-prover/fixtures/tap-a.reduced.p2pcap.gz`, `keys.json` | `prover_check.py --psinode-rs --scenario main` (143 checks passed, 0 failed), then `p2p-dump reduce` |

What changed in the vector file `peer-messages.json`, for its second reader
(`libraries/net/test/test_vectors.cpp`):

1. Every `captured` frame is a frame of the new form. `InitMessage` has
   version 2 and its two members `proofs` and `compressed`.
2. A state checksum has two more members, in the `fields` of
   `StateChecksumMessage` and `SnapshotVerifyMessage` and in the
   `state-signature` vector: `eventsRoots` (`null`, or `events1`,
   `events2`, `events3`) and `headDelta` (`null`, or `id` and `size`).
3. The C++ reader does not pass on this file until the node program
   written in C++ has the header and `StateChecksum` has the two members.

What the capture found in the node, fixed in the same commit: a BFT
producer sent the block it had just produced without its
`auxConsensusData` when the peer asked for compressed parts
(`ForkDb::get_stored` read the data stored under the block's own id, which
is of its own commits and does not exist yet). Four Rust producers going
from BFT to CFT stopped at the block that ends the joint consensus
("Missing irreversibility proof"). Test:
`psinode/tests/bft_producer.rs`,
`a_block_in_memory_is_sent_with_the_consensus_data_it_has`.

### 11.2 Still red

| Test | Why | What unblocks it |
|---|---|---|
| `psinode-config`, `tests/cpp_log_lines.rs`: `every_format_gives_the_line_the_cpp_node_wrote`, `every_filter_passes_the_records_the_cpp_node_passed` | The fixture (`psinode-config/fixtures/log`) is the log of the node program written in C++. Some of its records hold a block header as JSON without `trxHash`. It was **not** made again by the Rust node: `log_capture.py --psinode-rs` runs, but the Rust node writes no record with `TransactionId` in that workload (the node program written in C++ logs `Transaction succeeded` on the `transaction` channel; the Rust node logs only failures, on `chain`) and no record with console output (`flt-console`), so the test's "every attribute is in some record" fails. Passing it would take removing checks. | Either the node program written in C++ with the header (then the capture is made again as it was), or the owner's word that the Rust node's log is the reference, with the two kinds of record either added to the node or taken out of the test. |

Not red any more: the `verify_schema` tests of the `psibase` crate (43 of
43 with `PSIBASE_DATADIR` naming the packages of a build of this branch).
With the packages of a build made before the services of the delta-set
attestation were merged (`claude/delta-set-services`, 2026-12-10), three
of them are red: `services::db`, `services::x_db` (`DbId` has
`deltaReveal`, 99) and `services::transact` (the header has `deltaSet`).
They pass against packages built from this branch (43 of 43, the
services' own tree).

### 11.3 `ctest -L rust-node` entries that were red with a C++ build that did not have the header

The twin in the node program written in C++ has the header now. The table is the run named
below, made with C++ programs built before the twin; it has not been made
again with the twin's programs.

Run on 2026-12-10 with the services of `claude/header-v2-services-2`
(84a15b375). 40 entries ran; 27 passed (28 with the storage-full script's fix, below). Each red one below has a C++
program in it that reads or writes a form this branch changed.

| Entry | What fails | What unblocks it |
|---|---|---|
| `rust-node-capture-corpus`, `-capture-kept`, `-capture-logs`, `rust-node-live-p2p`; `rust-node-crates` and `rust-node-admission-live` (not run: they need the captures) | The scripts boot **the node program written in C++** through the Python harness. The harness waits for Explorer's `blocks` query. On the node program written in C++ the `db` service answers `block log row is not a block`: the node program written in C++ writes a block's PSSZ in the block log, the services read a stored block (`packages/system/Db/include/services/system/BlockLogRow.hpp`). Boot times out. | The node program written in C++, once it writes the stored block and the header, or these entries moved to Rust-only nodes. |
| `rust-node-live-single`, `-live-produce`, `-live-snapshot`, `-live-snapshot-make`, `-live-run-pool` (two of its checks) | `psibase create-snapshot` (the C++ snapshot program, run by the C++ `psitest`) on a directory of this branch. Without `--blocks` it stops: `view: the bytes are not a frame of the type`. With `--blocks` it writes a file, but each block row is the stored row copied as it is (first byte `01`), not the block; `psinode-rs-create-snapshot` writes the block. So the byte-for-byte comparisons fail, `psinode-replay` cannot read the C++ file (`block row: pssz: record fixed region truncated`), and the checks that look for a pushed transaction's bytes in the C++ file's block rows find none ("in 0 blocks"). | The C++ snapshot program on the stored block and the new status row, or the scripts reading the Rust program's file where they only need a block log. |
| `rust-node-psitest-compare` | 248 cases, 232 equal, 16 different. 9 are `Db` and `Explorer` cases that pass on `psitest-rs` and stop on the C++ `psitest` (no stored block there). 6 are `push_transaction` cases that pass on both with other transaction and block ids (the header differs). 1 is `replay subjective` (`packages/psibase_tests/test/test_subjective.cpp`): it reads a row of the block log as a `Block` (`t.kvGet<Block>(DbId::blockLog, i)`), which it is not on `psitest-rs` (`pssz: partial unknown optional slot`). | The C++ tester with the header for the 15. For `replay subjective`: the test taking the block another way than decoding the block log's row. |

`rust-node-live-storage-full` is not red any more. Its script worked the
limit out from every file under a follower's `state/` (386 MiB). The
engine holds `database-max-size` against the segment file alone
(`state/segs`, 224 MiB), so no node reached the limit. The script now
takes the segment file's size (`sync_live.py`, `segment_bytes`).

## 12. The node program written in C++ at header-v2 and index requests

The twin in the node program written in C++ has this header and
everything in sections 1 to 9, except the rule of the deployment root
(section 1, rule 6). It does not yet run index requests (section 10,
`INDEX-THREADS.md`). On a chain where nothing asks for them the two node
programs make and accept the same blocks, except under the rule of the
deployment root: the node program written in C++ makes no root
(`libraries/psibase/common/include/psibase/block.hpp:543-546`;
`libraries/psibase/native/src/BlockContext.cpp` sets no `deploymentRoot`
in the header it makes), so it cannot make or follow a chain under that
rule until its twin of the rule is written. Where something does ask
for index requests, the node program written in C++ refuses, at the
first place the difference could reach its state:

| What a chain does | The node program written in C++ |
|---|---|
| `setCode` of a module that imports `indexEvent`, `indexSetRoot`, `indexGasStated` or `sha256` | refuses the action: the transaction fails on it |
| A block with a `failedEvents` section | refuses the block |
| A write to native table 24 (`IndexConfigRow`) | refuses the write |

So a network of both kinds does not go on past such a block as one
network: it stops, or it splits by the kind of node at that block (the
Rust nodes take it, the node program written in C++ does not). The node
program written in C++ never computes another state silently: it holds
no state that a Rust node would not hold for the same blocks, because
it holds no block that needed an index request run.
