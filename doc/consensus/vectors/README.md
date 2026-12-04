# Shared consensus vectors

The C++ node and the Rust node are two implementations of one protocol. A
file in this directory pins a part of that protocol with bytes that both test
suites read, so neither implementation can change a format alone.

| File | Read by (C++) | Read by (Rust) |
|---|---|---|
| `peer-messages.json` | `libraries/net/test/test_vectors.cpp` (target `test_vectors`) | `rust/node/psinode-net/tests/golden.rs` |
| `consensus-record.bin`, `consensus-record.json` | the same file, test case `consensus record: the file the Rust node wrote` | `rust/node/psinode/tests/consensus_record_vector.rs` |

## The rule

A vector changes only in a commit that changes both tests, or that leaves
both passing. A change to a message format, to what is signed, or to an id
therefore shows up as a diff of this directory, next to the change of both
implementations.

## `peer-messages.json`

One JSON array of objects. Every object has a `name` (its own), a `kind` and
a `source`: `captured` (bytes a C++ psinode 0.29.0 sent, possibly followed by
where in the stored capture) or `constructed` (built by the generator from
fixed values; none today). Bytes and checksums are lower-case hex, account
names are text, 64-bit integers are decimal text, smaller integers are JSON
numbers.

### `frame`

One peer message as it travels: the type byte, then the PSSZ of the message,
or of `SignedMessage<T>` for a message with a `signer`.

| Member | |
|---|---|
| `message` | the C++ struct name |
| `type` | the type byte |
| `enveloped` | the frame was the content of a `RoutingEnvelope`: it is decoded with the native dispatch table whatever its type (type 64 is then `WasmProducerMessage`, not the `x-peers` service's `IdMessage`) |
| `signed` | the frame is a `SignedMessage` |
| `frame` | the bytes |
| `log` | the text the C++ node logs for it after "Sending message: "; empty for a message of the `x-peers` service (types 64 to 67 off a socket) |
| `fields` | the decoded members, by their C++ names. A signed message lists the members of the message it carries. A block lists `blockId` (computed), a few members of its header, the number of transactions, `signature` and `auxConsensusData` |
| `signature` | of a signed frame: the signature |

A reader decodes `frame`, encodes it back to the same bytes, and finds
`message`, `type`, `log`, `fields` and `signature`.

### `signed-preimage`

What was signed in a signed frame: one for each distinct signed `frame`
vector, and at least one for each signed message type (`ConfirmMessage` 35,
`RequestVoteRequest` 36, `RequestVoteResponse` 37, `PrepareMessage` 38,
`CommitMessage` 39, `ViewChangeMessage` 40, `WasmProducerMessage` 64).

| Member | |
|---|---|
| `message`, `type`, `frame` | as above |
| `preimage` | the type byte, then the PSSZ of the unsigned message |
| `sha256` | of `preimage`: what the ECDSA signature is over |
| `signer` | the message's `signer` claim: `service` and `rawData` (for `verify-k1`, the key's SubjectPublicKeyInfo) |
| `signature` | 64 bytes, `r` then `s` |

A reader builds the preimage from the frame two ways, as the sender does
(the decoded message packed again behind its type byte) and as the receiver
does (the type byte and `data` as carried), requires both to be `preimage`,
checks `sha256`, and verifies `signature` with the key of `signer`.

### `block-signature`

| Member | |
|---|---|
| `header` | the PSSZ of a `BlockHeader` |
| `blockNum`, `producer` | of the header |
| `blockId` | the id of the block |
| `preimage` | `00 ce a8 'B'`, then the id |
| `sha256`, `signer`, `signature` | as above; the signature is the `SignedBlock`'s, the claim is the producer's from the chain's consensus |

### `state-signature`

| Member | |
|---|---|
| `frame` | a `StateChecksumMessage` |
| `blockId`, `serviceRoot`, `nativeRoot`, `account` | its members |
| `state` | the PSSZ of the `StateChecksum` |
| `stateSha256` | its SHA-256 |
| `preimage` | `00 ce a8 'C'`, then `stateSha256` |
| `sha256`, `signer`, `signature` | as above, from the message's `StateSignature` |

### `bft-proof`

An irreversibility proof: the `BlockConfirm` a later block carries in
`auxConsensusData`.

| Member | |
|---|---|
| `auxConsensusData` | the PSSZ of the `BlockConfirm` |
| `header` | the PSSZ of the header of the block the proof is for |
| `blockNum`, `blockId` | of that block |
| `commits` | for each entry of the proof, in its order (ascending producer): `producer`, `signature`, the producer's claim as `signer`, and `preimage` and `sha256` of the `CommitMessage{blockId, producer, signer}` rebuilt for it (type byte 39, then its PSSZ) |
| `nextCommits` | the same for the proof's `nextCommits`, or `null` |

## `consensus-record.bin`

A consensus record file (`ConsensusRecord.hpp`,
`rust/node/psinode/src/consensus_record.rs`: what a producer keeps across a
restart), 196,608 bytes, written by the Rust node's store from fixed values
in three updates: both slots hold a state, and the one to read is the one
with the higher sequence number. `consensus-record.json` lists what a reader
must find in it:

| Member | |
|---|---|
| `size`, `sha256` | of the file |
| `headerSize`, `slotSize`, `slotCount` | the constants of the layout |
| `slot`, `sequence` | the slot that holds the state, and its sequence number |
| `payload` | the payload of that slot: what the encoder gives for the state |
| `chain` | the chain id |
| `records` | for each producer: `producer`, `term`, `votedFor`, `bestConfirm` and `bestPrepared` (`term`, `blockNum`, `id`), `prepares` and `nextPrepares` (`producer`, `signature`; `nextPrepares` may be `null`) |

Each side reads the file with the reader its node uses, compares with the
list, and encodes the state back to `payload`. The Rust test also fails when
the file is not what its store writes today for the same values. To write
the file and the list again:

```sh
cd rust/node
PSIBASE_WRITE_RECORD_VECTOR=1 cargo test --offline --locked --release -p psinode --test consensus_record_vector
cargo test --offline --locked --release -p psinode --test consensus_record_vector
```

## Regenerating `peer-messages.json`

The `frame` vectors are captures: their `message`, `enveloped`, `frame` and
`log` members are the input and are edited by hand (a new frame is added as
an object with `name`, `kind`, `source` and those four). Everything else is
derived by the Rust codec, from those frames and from the stored capture
`rust/node/psinode-difftest/fixtures/cluster`:

```sh
cd rust/node
PSIBASE_WRITE_PEER_VECTORS=1 cargo test --offline --locked --release -p psinode-difftest --test peer_vectors
```

Without the variable the same test fails when the file is not what it would
write. Then run both readers:

```sh
cargo test --offline --locked --release -p psinode-net --test golden
cmake --build <build> --target test_vectors && ctest --test-dir <build> -R test_vectors
```

The C++ reader does not write the file. If it disagrees with a file the Rust
side wrote, the two implementations differ: that is a finding to report, not
a file to regenerate.
