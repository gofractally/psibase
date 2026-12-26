# Building the verify-code set: the steps, and what each node and service does

For the builders of the nodes, the libraries and the system services. What a transaction looks
like is in `claims.md`; this file says where each rule is enforced and in what order the work
lands on `bytemaster/next`. Design: gofractally/psibase#3275, #3274, #2480.

Rules of the work: the Rust side first, the C++ twin against the same vector files, a failing
test before each change, nothing old kept beside the new (no chain exists; a chain is booted
anew). A text a node refuses with is the same text in both nodes.

## The steps

| Step | What | State |
|---|---|---|
| 1 | The rules as functions, held to the vector files (`rust/psibase/src/claims.rs`) | Rust: done |
| 2 | The header's 13 bytes; what a key signs; the record of recent blocks | in work |
| 3 | Code stored compressed: its row, the stated size, the limit, the count. Then: a claim names code by its id; the binding | stored code: Rust built (node, service, callers), C++ to come; the rest to come |
| 4 | Verify runs metered; the budget enforced and billed | to come |
| 5 | The producers' list by id; refusals a signer reads; both nodes in one network | to come |

A step is on the branch when both libraries, both nodes and the services it touches build and
its own tests pass. Until step 4 a node accepts any `claimBudget`; signers state a real one
from step 2 on, so they are written once.

## Step 2: the header, what a key signs, the record

### 2.1 Both libraries

- `Tapos` = `expiration`, `flags`, `refBlockIndex`, `claimBudget` (u16), in that order, with
  `definitionWillNotChange`. `refBlockSuffix` goes.
- A twin of `rust/psibase/src/claims.rs` in C++ (`psibase/claims.hpp`): the tag, the 32 zero
  bytes, `signedHash` and its 86-byte preimage, `firstBlock`, the slots a block writes,
  `namedBlock`, `codeId`, the binding rule, and the budget's functions. One test reads the
  three vector files as `rust/psibase/tests/claims_vectors.rs` does, and also the `header`
  cases (13 bytes each way) and every packed transaction (unpacked and packed back to the same
  bytes), which the Rust test gains with the type.
- The head a signer reads, one record (not consensus; it may gain members; 67 bytes packed,
  laid out in `claims.md` section 8 and pinned by the `signingHead` cases of the vector file):

```
SigningHead   headNum        u32
              headTime       the head's time in whole seconds, as an expiration is written
              refBlockIndex  u8     the block to name
              refBlockNum    u32
              refBlockId     32 bytes
              isFinal        bool   the named block is final
              claimGasLimit  u64    the pair in force for a transaction that names that block
              claimGasSetup  u64
```

  The block to name is the newest final block if the record still holds it (the head is less
  than 128 blocks past it), otherwise the head with `isFinal` false.

### 2.2 The record of recent blocks: native table 30

```
recentBlockTable = 30        database `native`, objective
key              = (table u16, index u8 = 0, slot u8)        4 bytes, as keys are written
RecentBlockRow   = slot u8, blockId 32 bytes                  definitionWillNotChange: 33 bytes
```

- The node alone writes it: where it writes the status row at the end of a block
  (`BlockContext.cpp` `writeRevision`; `block_context.rs` `write_revision`), it puts the row
  of each slot the new head writes (`recentBlockSlots`: the number's low 7 bits; for a multiple
  of 8,192 the old slot; for the chain's first block slot 128).
- A service neither puts nor removes there (it is not in `serviceWrittenNativeTable`).
- In a state delta a put of such a row is accepted when the row unpacks, its key is its
  slot's key and the first 4 bytes of `blockId`, most significant first, are a block number
  that writes that slot. A removal is refused. (`verifyNativeRowOfDelta`.)

### 2.3 The proof check in both nodes

Wherever a transaction's claim is checked (`BlockContext::verifyProof` and
`TransactionContext::execVerifyProof`; `verify_proof_of`, `exec_verify_proof_index`), the 32
bytes handed to the verify code are no longer the transaction's id but

```
signedHash( blockId of the row at slot tapos.refBlockIndex, read from the state the check
            runs on;  the transaction's id )
```

No row at that slot: the transaction is refused with
`the transaction names a block this chain does not hold`. The checks that are not of a
transaction (a block's signature, consensus messages, commits to delta sets, snapshot
signatures) are unchanged: they hand over what they hand over today.

### 2.4 Transact (C++ and its Rust twin)

- `checkTapos`: the comparison of the 4 bytes goes. The named block is
  `namedBlock(head, refBlockIndex)`; where that is nothing the transaction is refused with
  today's text for a block that does not exist. Everything else stays as #2512 has it, with
  one change decided on 24 Dec: a SEQUENCED transaction may use the old form (index 128 or
  more); its life is then the slot's, and the 120-block rule applies to the short form only.
- `headTapos` goes; in its place the action `signingHead` answers the head a signer reads
  (2.5), from the status row and the record. `BlockSummary` loses its suffixes: it stays as
  `{blockNum}`, which `startBlock` puts and `checkTapos` reads to know that `startBlock` ran
  in this block (and, absent, that the chain is in its first block).

### 2.5 RTransact, CommonApi and the node-local signers

- RTransact: every place that hands a transaction's id to a verify run hands `signedHash`
  instead, the block's id read from table 30 at the transaction's slot (a service may read
  `native`). A sign-in is checked against `signedHash` with the 32 zero bytes; the number that
  made two sign-ins in one second differ moves from the 4 bytes into the sign-in's own data:
  `LoginData` = `rootHost`, `nonce` (u32).
- CommonApi: `GET /common/tapos/head` answers `SigningHead`, packed, as
  `application/octet-stream`. Until step 4 the pair is the node's default pair.
- `XAdmin/src/Handover.cpp` and `XKeys/.../VaultSign.hpp` sign `signedHash`.

### 2.6 Signers and testers

`sign_transaction` and the testers of both libraries, the Python helpers
(`programs/psinode/tests/psibase.py`, `psinode.py`), `clpsi`, the Transact plugins and the
pages: read the head (`SigningHead`), build the header with a budget, sign `signedHash`. The
order a signer works in is `claims.md`, section 8.

Provisional numbers until the measurement of step 4 (constants of the libraries; a signer
reads the pair from the head and takes what a proof needs from the library):
`claimGasLimit` 4,294,967,296; `claimGasSetup` 100,000; what one signature check needs, for
every standard checker, 50,000,000.

### 2.7 Tests, failing first

1. `Tapos` packs to the 13 bytes of the `header` cases, both libraries (15 today).
2. The vector files, in C++ (step 1 has the Rust reader).
3. Each node: after block N the record holds N's id in each slot N writes, and nothing else
   changed; a service's put or removal in table 30 is refused; a state delta with a row whose
   id's number does not write its slot is refused.
4. Each node: a transaction signed for the named block is accepted; signed for an id with the
   same last 4 bytes and other bytes before them it is refused (accepted today: the weakness
   this closes); naming an empty slot it is refused with the text above.
5. Transact: index 128 on a young chain names block 2; a sequenced transaction in the old
   form is accepted; the 4 bytes are gone from every refusal.
6. One transaction on two forks that differ at the named number: accepted on one, refused on
   the other, the same id on both (the consensus simulation; `libraries/net/test`).
7. The head's answer: the final block's id is the record's; two sign-ins in a second differ.

## Steps 3 to 5, in outline (each is written out here before it is built)

- **Step 3.** `Claim.service` becomes `verifier` (8 bytes). Native table 31, the node's alone:
  code id to full hash, written when a code row is put (and at genesis), never removed; the
  put is refused where the binding rule refuses. A verify run finds its code by id, under the
  strict profile, and accepts only on the returned `true`. `call` in verify mode takes a code
  id. One new call lets a service run a checker by id. The auth services store the id beside
  each key. Code is one Brotli stream whose uploader states what it inflates to; the node
  holds the row to it when the row is written (in a transaction, in a state delta, in the
  first block), and counts it once, never at its removal (`claims.md`, section 5, which
  says what of this is built). The decoder is one Rust crate, run by both native node
  programs; its C interface is linked by native programs only, and no service decides what
  code is.
- **Step 4.** Verify runs on the metered engine; the charge table of verify mode; native table
  32, the pair with its change record, written by a privileged service and checked by the
  node; the budget's rules; Transact hands the stated gas to billing in the call it already
  makes. (A size claim of a `setCode`, with a checker that reads its transaction, was planned
  here and is withdrawn: the node holds the size itself, in step 3.)
- **Step 5.** A producer's claim names listed code by id; listed code calls listed code only;
  what a signer is told on each refusal; the C++ node and the Rust node in one network; the
  whole test set; the browser walks.
