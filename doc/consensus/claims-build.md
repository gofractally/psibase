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

## Step 3, second part: a claim names code by its id

Written out part by part, each before it is built. The first part needs nothing else of the
step and changes no byte of a transaction.

### 3.1 The binding of code ids: native table 31

```
codeIdTable = 31             database `native`, objective
key         = (table u16, index u8 = 0, codeId 8 bytes)     11 bytes, as keys are written:
                                                            001f | 00 | codeId
CodeIdRow   = codeId 8 bytes, codeHash 32 bytes             definitionWillNotChange: 40 bytes
```

`codeId` is the first 8 bytes of `codeHash`, in order (`claims.md`, section 5). The rule a
row is put by is the library's `bind_code_id`, which `vectors/code-id.json` (`binding`) is
run against; the row's and the key's bytes are that file's `table`.

- **In a block the node alone writes it, and it only ever adds a row.** No block changes a
  row or removes one. A service's put there is refused, whether or not a row is there and
  whether or not the put's condition holds, and so is its removal of a row that is there,
  alone or in a range (the table is not in `serviceWrittenNativeTable`): `Unrecognized key
  in nativeConstrained`, as for table 30. The removal of a key that has no row is nothing,
  as in every table of `native`: the rule is the one of `delta-set-attestation.md` ("A
  service neither puts nor removes them"), which a node must not replace by a refusal by
  the key alone.
- **A code row written in a transaction** (`kvPut` of table 3 in `native`, any `vmType`):
  after checks 1 to 7 of `claims.md`, section 5, and before the row is counted, the node
  reads the row of the code's id:
  - the id is 8 zero bytes: refused, `the code's id is zero, which names no code`;
  - no row: the row (id, hash) is put;
  - a row with this hash: nothing is written;
  - a row with another hash: refused, `the code's id is bound to other code`.

  A refusal fails the write and with it the transaction, so nothing of it stays; a code
  row refused by any other check binds nothing for the same reason. The place of the check
  among the others shows in one thing only, the text a row that is wrong in two ways is
  refused with: code whose id is taken and whose stated size is wrong is refused for its
  size.
- **Not counted.** Storage billing counts nothing for the row: it is the node's own, 51
  bytes for each code that was ever stored. After the first block it cannot be had without
  a code row, which is counted, and whose count is never given back
  (`storage-billing.md`); the first block's code rows are counted to no one, and each
  binds.
- **Where nothing is bound:** a put whose condition does not hold (nothing is written; it is
  held to checks 1 to 4 only, as before); a node-local service's put in the node-local
  database, and the services a node installs for itself (a claim names code the chain
  holds); verify code that a block header carries, which goes into the separate state of
  the listed verify services and never into the chain's (step 5 says how a producer's
  claim finds listed code).
- **Removing a code row leaves the binding.** `kvRemove`, each row of a `kvRemoveRange`,
  and `setcode` letting go of code change nothing in table 31.
- **The first block.** Each service's code is bound as it is stored, in the order the
  action names the services and after its other checks. Two services with the same code
  bind once. A zero id, or two different codes of one id, refuse the block with the texts
  above.
- **A state delta.** A put of a row of table 31 is accepted when the bytes are exactly a
  packing of the row (`CodeIdRow has invalid format`), the key is the row's (`CodeIdRow has
  incorrect key`), and the id is the first 8 bytes of the hash and not zero (`CodeIdRow has
  incorrect codeId`), looked at in that order. A removal is refused (`Unrecognized key in
  nativeConstrained`, as for table 30). As every row check of a delta, this looks at the
  row alone, without the row before (`state-deltas.md`, 3a): a put of another well-formed
  row over an id that is bound is not refused by it. That an id is bound once and that
  its row never changes is held by the nodes that ran the blocks and signed the state, as
  everything about a state's history is. A code row in a delta binds nothing by itself:
  where the block bound the id, its row of table 31 is in the same delta, and where the
  id was bound before (the same code stored again, under another version, or after its
  removal) the delta has the code row alone.
- **A snapshot** brings the table's rows as they are, like any other. A row that does not
  unpack, which no block leaves and no delta is taken with, fails the write of code of
  its id when the node reads it there.

What it gives: from this part on no two different codes that a chain ever stored have one
id, whoever stored them and whenever. Its one reader is the check of a claim, 3.2.

What it costs to stand in the way, and what that gains. Two codes of one id take about
2^32 hashes to make and gain nothing: the second is refused. To take the id of code that
is known and not yet stored on a chain (the services of a published release, whose
streams the install tool makes the same way each time) takes about 2^64 hashes divided by
the number of such codes, and one counted code row. That exact stream can then never be
stored on that chain; the answer is another stream of the same module (compressed
otherwise), which has another hash and another id. It gains nothing else as long as an id
is taken from the code a chain in fact holds, never from a release's files: the services'
and the signers' parts of this step, which follow, are held to that.

Tests (Rust; the C++ twin reads the same vectors). Each failed before the node change went
in, except 4, which a node without the table passes too (it refuses every table it does
not know):

1. The row packs to the 40 bytes and the key to the 11 bytes of `code-id.json`
   (`table.row`): the library's `claims_vectors`.
2. A code row put by a service binds its id (the row of table 31 is there, with its hash);
   the same code put again, under another version, and again after its rows were removed,
   is accepted and the table's row is unchanged; other code that meets a bound id is
   refused with the text, and neither its code row nor anything else its transaction
   stored stays; code whose id is taken and whose stated size is wrong is refused for its
   size (`a_code_row_binds_the_id_of_its_code_for_good`, in the node's `native_functions`
   tests, as are 3 to 6).
3. The binding is not counted: the counters of a transaction that stores new code are what
   the code row alone gives.
4. A service's put in table 31 (also under a condition, which holds or does not), its
   removal of a row that is there and its removal of a range that holds rows are refused,
   with the privilege or without; its removal of a key that has no row, and of a range
   that holds none, is taken and changes nothing.
5. A put whose condition does not hold binds nothing.
6. The first block binds each of its codes, and two services with the same code bind
   once. The rule itself, by the cases of
   `code-id.json` (`binding`), through the one function a code row's put and the first
   block both call (`bind_code`): free, the same code, other code, a zero id.
7. A state delta: the row cases of `code-id.json` (`table.rows`), each with its text, a
   removal, and a put of another well-formed row over an id that is bound, which is taken
   (the node's `state_deltas` tests).

What no test makes: two different codes with one id, and code whose id is zero (2^32 and
2^64 hashes). Where a test needs one, the node's own hand writes the binding of a made-up
hash first, and the zero id is given to the function as a hash. Not tested by themselves:
that a node-local put binds nothing (the binding is called on the one path that writes a
code row of `native` for a service, and on the first block's); a first block that is
refused; a speculative run, whose writes are dropped whole.

The first block now leaves rows a chain before this part did not have, so every block id
after it is another: `vectors/state-delta-reference.json` is written again by the node
(the same keys, other ids), and a capture of a chain made before this part does not replay.

### 3.2 A transaction's claim names its checker by code id (the node)

BUILT IN THE RUST NODE, not in the C++ node. It changes no byte of a transaction: the 8
bytes of a claim that held an account now hold a code id. A chain works again only when the
node (this part), the services (3.3) and the signers (3.4) have all moved: they join the
happy-path branch together.

```
Claim      = verifier 8 bytes, rawData bytes        packed as before (claims.md, section 2)
VerifyArgs = signedHash 32 bytes, claim, proof      packed as before; the first member's name
```

**The id as a number.** An action's `sender` and `service` are 64-bit numbers. Where one of
them carries a code id it is the id's 8 bytes read as a little-endian number, so the packed
action holds the id's bytes in their order.

**The check of one claim of a transaction.** It is made on the state the transaction's proofs
are checked against (the state at the start of the block), in this order; the first that
fails refuses the transaction:

| # | Check | Refused with |
|---|---|---|
| V1 | `verifier` is not 8 zero bytes | `a transaction's claim names no code` |
| V2 | the id is bound (table 31, 3.1); `codeHash` is what it is bound to | `the claim names code this chain does not hold` |
| V3 | a code row of that hash with `vmType` 0 is stored: a row of table 3 whose key begins `0003 | 00 | codeHash | 00`. Where several are (one hash under several `vmVersion`), the first in key order; they hold the same bytes | the same text |
| V4 | the module is loaded: compiled, or taken from the node's cache | what loading any code is refused with |
| V5 | it is run (below) and returns `true` | the checker's own abort text, or `the claim's code did not accept the proof` |

- V1 to V3 are made in every check, whether or not the node holds the compiled module, so
  that a node which has it and one which does not agree (as for a service's code row today).
- **One profile.** The module is compiled under the strict profile (`vmVersion` 0) and the
  limits of the chain's settings for proofs (native table 6), whatever version the row was
  stored under: one id, one behaviour. It is admitted again before it is compiled, as any
  code is when it is loaded. A module the strict profile does not take refuses every claim
  that names it.
- **No account.** The run has no account and no flag of one: it is never privileged, and
  the flag `isVerify` of whoever holds the bytes is not read. (The flag keeps its other use:
  it lists a service in the consensus record, for producers' claims.)
- **The entry.** `called`, with `sender` 0, `service` the id as a number, `method`
  `verifySys`, and `VerifyArgs` as the arguments. The claim is accepted when the run ends
  without an abort and the value it returned (`setRetval`) is exactly the one byte `01`.
  No return value, any other bytes (`00`, `01 00`, ...): refused, `the claim's code did not
  accept the proof`. An abort: refused with the checker's text, as before.
- **What it may call.** `call` with `service` the id of other verify code and `sender` its
  own id (any other sender: `service is not authorized to call as another sender`, the
  refusal a service without the privilege gets today). The callee is found by V2 and V3
  (its texts say `verify code calls code this chain does not hold`), loaded by V4, and runs
  under the same rules; what it returns goes to its caller, which decides. A call that asks
  for another run mode (either of the two run-mode flags) is refused as verify mode refuses
  it today, `Can only change run mode in a transaction`; any other flag value as today
  (`Invalid call flags: N`). How many
  different codes one check may run, and how deep, are the limits verify mode has today
  (the proof settings' number of services; the chain's depth).
- **Nothing else.** No database, clock, randomness, socket or event, as verify mode refuses
  them today, each with its present text.
- **A node's own shortcut** (a token from its local pre-check that a proof was already run):
  it skips V4 and V5 only. V1 to V3 read the state and are made either way: code that was
  held when the token was made may be gone.
- **A producer's claim is not changed here.** Its 8 bytes still name the account of a listed
  verify service, and a block's signature is checked as before, until step 5.
- Gone with this part: running a transaction's claim by account. There is no second path.

Tests (Rust; checkers are small modules written as text). 1 to 7 are one test of the node,
`a_transactions_claim_is_checked_by_the_code_its_id_names` (`native_functions`), which
failed before the change (the node took the 8 bytes for an account) and fails again with
each of five faults put into the change: any return accepted; the token standing for the
state too; the row's version deciding the profile; the stored row not looked for; the flag
`isVerify` asked for.

1. A checker that returns `true` is accepted by its id. Its code is a row of stored code
   and nothing else: no account holds it and no flag is anywhere.
2. Returns nothing, `00`, `01 00`, or aborts: refused, each with its text.
3. A zero id; an id never bound; a row of that hash with `vmType` 1 only.
4. V1 to V3 are made when the module is compiled: the code is removed after a successful
   check and the claim is refused; stored again under another version it is taken again.
5. A checker that calls another by id and returns what it got (accepted, and refused where
   the callee returns `00`); one that calls an id not held; one that names another sender;
   one that opens a database.
6. Compiled strict whatever the row's version: a module that returns `true` only where a
   relaxed multiply-add is computed in two steps is accepted when stored under version 1.
7. The node's shortcut: with the token of a claim whose code would refuse it, the claim is
   taken without a run; with the code removed, and for the zero id, the token does not
   help.
8. The host function `sha256` gives the same digests in code a claim names
   (`sha256_is_the_same_in_every_kind_of_run`, `index_threads`).
9. A producer's claim and every verify-mode check of the host API go by account as before,
   in the mode for listed verify services (the tests that were there, unchanged but for
   the mode's name).

Not made yet: the entry's bytes as a vector both languages read (`code-id.json`, a new
member `entry`). The three tests that sign with a key (two of `system_services`, one of
`consensus_sim`) were red with this part alone, because their claims named an account and
their checker returned nothing; they pass since the services' part (3.3).

### 3.3 The services

BUILT IN RUST FOR THE SERVICES THE RUST NODE'S TESTS RUN: the library (`rust/psibase`), the
checkers `verify-k1`, `verify-r1`, `verify-bls` and `auth-sig` (each the Rust build of a
system service, `packages/system/<Name>/service-rs`). Not built yet: the checkers that have
one build only (`verify-br1` in C++; `verify-384`, the Falcon and ML-DSA checkers and the
relay's in Rust), `credentials` and `auth-recover`, and every service in C++. Nothing here
is the node's: a service is replaced by a transaction. It is written as exactly as the
node's parts because both languages must build the same services. Until the services a
chain is started with have moved, no chain of this branch takes a signed transaction.

**A checker returns `true`.** `verifySys(signedHash, claim, proof) -> bool`. Every verify
service returns `true` where it returned, and every refusal stays an abort with its text:
`verify-k1`, `verify-r1`, `verify-br1`, `verify-bls`, `verify-384`, the Falcon and ML-DSA
checkers, the relay's (`verify-rly`). A caller by account gets the value; it may ignore it,
because a refusal aborts. Verify code that calls verify code (`verify-rly`) names the
callee by the id its claim's data carries, and takes the claim only where the callee
returned `true`.

**An auth service stores the id.** In `auth-sig` the member `verifier` of a stored key
(`AuthKey { verifier, key, seq }`, in `owner`, `active` and each of `priorOwners`) holds
the id of the key's checker: 8 bytes where the checker's account was, so the record's
packed form is as it was. What a caller hands in does not change: `KeySpec.verifier` is
still, optionally, the ACCOUNT of a standard checker. Every action that stores a key
(`newAccount`, `newNamed`, `setKeys`, `setActive`, `requestOwnerChange`, `proposeRecovery`,
`unfreezeWith`) settles it the same way, in this order:

| # | Check | Refused with |
|---|---|---|
| K1 | the key is of a type that has a standard checker | `unsupported public key` |
| K2 | the account named (the type's default where none is named) is one the table of verifiers allows for the type | `verifier is not allowed for this type of key` |
| K3 | that account holds code the chain runs: its code row (native table 2) is there, its `codeHash` is not zero and its `vmType` is 0 | `this chain has no <account> service: <type> keys cannot be used here` |

and the stored `verifier` is the first 8 bytes of that `codeHash`. The flag `isVerify` is
not asked any more: it has no part in a transaction's claim. The table of verifiers
(`psibase::verifier`, `psibase/verifier.hpp`) is unchanged: it names accounts.

A claim counts for a stored key where its 8 bytes are the stored id and its `rawData` is
the key. So:

- replacing the code of a standard checker's account changes no stored pair: every key goes
  on being checked by the code it was stored with, for as long as some account holds those
  bytes (a new version of a checker goes to a new account, and the old one stays);
- an account moves a key to the code its checker's account holds now by storing the key
  again (any of the actions above);
- `getRecord` and the service's queries answer the id.

**A claim on its own** (a credential's key, a recovery key: `credentials`, `auth-recover`).
Today such a claim must name an account the table allows for its key. By id: its 8 bytes
must be the id of the code that one of those accounts holds at that moment
(`is_current_checker`; at most two code rows are read). The texts are unchanged.

**The library, both languages.** `checker_id(account)`: the id of the code an account
holds, where it holds code the chain runs (K3); a service reads it from `native`, which
every service may read. `current_checker_ids(key)` and `is_current_checker(id, key)` over
the accounts the table allows for the key's type, the default first.

**Not in this part:** the plugins and pages that show a key's `verifier` as an account's
name, and everything that forms a claim (3.4); the node-local services that check a
signature themselves by calling a checker's account (`RTransact`'s sign-in, `XSignup`,
`XKeys`), which need a checker run by id from a service: written out as its own part
before it is built.

Tests (Rust; the node's `system_services` and `consensus_sim`, which run the built
services). All of them failed on the services as they were, each for its reason (a checker
that returned nothing: `the claim's code did not accept the proof`; a key stored with an
account's number where an id was expected).

1. The checkers, run as the node runs a claim's code: named by the id of their stored
   code, with no account's flag, each case of the existing vectors accepted or refused as
   before, and an accepted one only because `true` came back
   (`the_verify_services_accept_and_refuse_as_the_cpp_services_do`,
   `verify_bls_accepts_and_refuses`).
2. `auth_sig_stores_a_key_with_the_id_of_its_checkers_code`. A key is stored with the id
   of the code its checker's account holds; a transaction signed with it is taken where
   its claim names that id. A claim that names the checker's ACCOUNT: the node refuses the
   proof and the service does not count the claim. A checker's account with no flag
   `isVerify`: its keys are stored. K3 for an allowed checker the chain does not have. A
   checker named for a key gives the same id as the default.
3. The same test, on. The checker's account is given other code (another stream of the
   same module): the stored pairs are as they were, and the key still signs by the first
   id, whose bytes another account holds. A claim that names the code the account holds
   now passes the node's check and is not counted for a key stored with the other id. A
   key stored again takes the new id; the key not stored again keeps its own. When no
   account holds the first code any more, the key stored with it cannot sign: not when
   the same module is stored compressed another way (other bytes, another id), and again
   as soon as the same bytes are stored by any account.
4. A transaction is taken only on the fork that has the block it was signed for
   (`named_block`), its claim naming the checker's id; and
   `a_proof_is_checked_against_the_block_the_transaction_names`,
   `auth_sig_keys_and_the_states_of_an_account`, signed the same way.

The test of 2 and 3 fails with each of two faults put into `auth-sig`: a claim counted by
its key alone (it then takes the claim that names the checker's account), and the flag
`isVerify` asked of the checker's account (the key of the account with no flag is then
refused). The K1 and K2 refusals are in `auth_sig_keys_and_the_states_of_an_account`, as
they were.

The stored modules of the five services were rebuilt in the same commit (each
`service-rs/build.sh`): `verify-k1` 108,902 bytes (was 108,042), `verify-r1` 97,955
(97,102), `verify-bls` 137,427 (137,041), `auth-sig` 228,425 (228,039), `producers`
207,160 (207,002; its source is unchanged, the declaration of the checker it calls is
not). None holds a folder path of the machine that built it.

### 3.4 The signers (the browser's and the terminal's hosts; the owner's answer is asked)

A signer reads the pair the auth service stored and puts its id in the claim. Which app may
attach which proof stays by account, with one added refusal by hash, unless the owner says
otherwise (board ask `2026-12-25-ea-evidence-by-code-id`).

## Steps 3 to 5, in outline (each is written out here before it is built)

- **Step 3.** Native table 31, the node's alone: code id to full hash (3.1 above, built in
  the Rust node). A claim names its checker by id: 3.2 above for the node, 3.3 and 3.4 for
  the services and the signers. Code is one Brotli stream whose uploader states what it
  inflates to; the node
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
