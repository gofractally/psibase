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
`TransactionContext::execVerifyProof`; in the Rust node `verify_proof_of`), the 32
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
and the signers' parts of this step, which follow, are held to that (`auth-multi` by its
rule of 3.3, which its service has and its clients have not yet).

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
VerifyArgs = signedHash 32 bytes, claim, proof      packed as before
```

(The names are the design's. In the Rust library the first member of `VerifyArgs` is still
`transactionHash` and a claim's 8 bytes are still the member `service`, typed as an account
number: the renames are a last commit that changes no byte. Until then a log or a trace
prints a claim's id as the account name that number would be.)

**The id as a number.** An action's `sender` and `service` are 64-bit numbers. Where one of
them carries a code id it is the id's 8 bytes read as a little-endian number, so the packed
action holds the id's bytes in their order.

**The check of one claim of a transaction.** It is made on the state the transaction's proofs
are checked against (the state at the start of the block). First the block the transaction
names is looked up (2.3: `NAMES_NO_BLOCK` where its slot holds none). Then, in this order,
the first that fails refusing the transaction:

| # | Check | Refused with |
|---|---|---|
| V1 | `verifier` is not 8 zero bytes | `a transaction's claim names no code` |
| V2 | the id is bound (table 31, 3.1); `codeHash` is what it is bound to | `the claim names code this chain does not hold` |
| V3 | a code row of that hash with `vmType` 0 is stored: a row of table 3 whose key begins `0003 | 00 | codeHash | 00`. Where several are (one hash under several `vmVersion`), the first in key order; they hold the same bytes | the same text |
| V4 | the module is loaded as any code is: taken from the node's compiled modules, or read, inflated, admitted and compiled; here under the limits for proofs | what loading any code is refused with |
| V5 | it is run (below) and returns `true` | the checker's own abort text, or `the claim's code did not accept the proof` |

- V1 to V3 are made in every check and by every way into it (a block's proofs and a node's
  own pre-check), whether or not the node holds the compiled module, so that a node which
  has it and one which does not agree (as for a service's code row today). After V3 the
  code is counted (below), then loaded. (The Rust node has one more entry to a claim's run,
  `exec_verify_proof`. The node itself uses it for producers' claims only, in the listed
  mode; by id only a test enters it. It makes V1 to V3 all the same.)
- Nodes must agree on taken or refused, and they refuse with the same texts (the rule at
  the top of these notes): the texts of V1 to V3 and of V5, of the table of calls below and
  of a call's checks are the ones the twin's tests are held to. Two things are outside
  that. The words of a refusal at V4 are the engine's own words for admission and
  compiling; no vector here holds them. And where a caller aborts after code it called
  did, a node ends the run with the caller's text, or with the first abort's text where it
  is set to show where an abort began: either way the claim is refused. On a node so set,
  the text for a caller that goes on is `a service went on after it was told of an abort: `
  followed by the first abort's text.
- **One profile.** The module is compiled under the strict profile (`vmVersion` 0) and the
  limits of the chain's settings for proofs (native table 6), whatever version the row was
  stored under: one id, one behaviour. The profile refuses no module. It settles how an
  operator that an engine may compute in one step or in two (the relaxed multiply-add) is
  computed: in two. What can refuse at V4 is the limits: a module that was stored under the
  limits for transactions and that the limits for proofs do not admit (more pages of memory
  than their `max_pages`, and so on) refuses every claim that names it for as long as those
  limits stand.
- **No account.** The run has no account and no flag of one: it is never privileged, and
  the flag `isVerify` of whoever holds the bytes is not read. (The flag keeps its other
  uses: it lists a service in the consensus record, for producers' claims, and it is how
  the services know a standard checker's account from an account of the same name that
  anybody made: 3.3, K3.)
- **The entry.** The first time a check enters a code (the claim's own, or one that is
  called) the node makes its one instance and runs, in this order and as one action: the
  module's start function, if it has one; its export `start`, if it has one, handed the
  code's id as a number; then `called`. A later call to the same code in the same check
  runs `called` alone. A call that reaches a code while its first entry is still in its
  start function or in `start` (it calls its own id there, or code it called calls back)
  is refused as for any service (host-api.md, section 9): `service was called while it
  was being initialized`. For the claim's own code `called` is handed `sender` 0, `service`
  the id as a number, `method` `verifySys`, and the packed `VerifyArgs` as the arguments.
  The claim is accepted when the run ends without an abort and the value the claim's own
  code returned is exactly the one byte `01`. That value is the last `setRetval` of its
  own action, whether it was made in the start function, in `start` or in `called`; a
  value that code it called returned is not it. No return value, any other bytes (`00`,
  `01 00`, ...): refused, `the claim's code did not accept the proof`. An abort in any of
  the three: refused, with the aborting code's text.
- **What it may ask of the node.** The node has 41 calls. Six are answered as for any
  code: `call` (next point), `setRetval`, `getResult`, `abortMessage`, `sha256`, and
  `writeConsole` (kept where a node keeps a trace, nowhere else). Two more are answered
  and can do nothing: `exportHandles` of an empty list, and `importHandles`, which gives
  an empty list, because verify code has no database handle and can come by none (it can
  open no database, and code that calls it or that it calls has none to pass). The other
  33 are refused, each with the text it has today, where the arguments are well formed
  (an argument that is wrong in itself, a mode that is none, a key too long, is refused
  as it is anywhere and may be said first):

  | Call | Refused with |
  |---|---|
  | `kvOpen` | `service may not open databases` (what code without the privilege is told: verify code never has it) |
  | `kvOpenAt`, `kvClose`, `kvPut`, `kvRemove`, `kvGet`, `kvScan`, `kvRemoveRange`; `exportHandles` of any handle | `Invalid bucket` (there is no handle) |
  | `clockTimeGet` | `clockGetTime cannot be called in a deterministic context` |
  | `getRandom` | `getRandom cannot be called in a deterministic context` |
  | `setMaxCpuTime` | `setMaxCpuTime requires privileges` |
  | `kvGetStorageUsage` | `kvGetStorageUsage requires privileges` |
  | `checkoutSubjective`, `commitSubjective`, `abortSubjective` | `subjective sections are disabled during proof verification` |
  | `socketOpen`, `socketSend`, `socketSetFlags`, `socketSubscribe` | `Sockets are only available during subjective execution` |
  | `readFile`, `fileAppend`, `fileCommit`, `fileRemove`, `fileSize`, `fileRead` | `Files are only available during subjective execution` |
  | `vault` | `The vault is only available during subjective execution` |
  | `emitEvent` | `events can only be emitted by a transaction` |
  | `indexEvent` | `index requests can only be made by a transaction` |
  | `indexGasStated` | `the gas of index requests is a transaction's` |
  | `getSequence` | `getSequence can only be called by a transaction` |
  | `eventsRegion`, `eventsWait` | `Service is not allowed to index events` |
  | `indexSetRoot` | `a root is reported on an index thread only` |

  The row of the three section calls is NEW with this part, and holds for a listed verify
  service too: the three were answered in verify mode before. They read no row (no
  database can be opened), but they touch the state of the node's own data, which no check
  of a proof may hang on. Every other row is the rule the call had already: the run is not
  a transaction's, not a node's own (subjective) work, not an index thread's, and it has no
  privilege.
- **What it may call.** Verify code, by its id, as itself: `call` with `service` the
  callee's id and `sender` its own id. It may call its own id (not before its first entry
  has reached `called`: The entry, above). The checks of a call, in
  their order: room on the stack and the chain's call depth, as for any call; the flags (a
  call that asks for another run mode, either of the two run-mode flags: `Can only change
  run mode in a transaction`; any other flag value: `Invalid call flags: N`); the sender
  (any other than its own id: `service is not authorized to call as another sender`, what
  code without the privilege is told today); the count (below); then the callee is found by
  V2 and V3 (`verify code calls code this chain does not hold`), loaded by V4, and run
  under the same rules. What the callee returns goes to its caller, which decides. A callee
  that aborts refuses the claim: the caller is told and may only abort in its turn, as any
  service; one that goes on is stopped by the node (`a service went on after it was told of
  an abort`).
- **The count.** One check runs at most as many different codes as the limits for proofs
  say (`numExecutionMemories` of table 6), the claim's own code included; a call to a code
  already counted is free; an id is counted before it is looked for. One more: `exceeded
  maximum number of running services`. Each code has one instance for the whole check.
- **A node's own shortcut.** A node that has run a claim before the block (its pre-check of
  a transaction it was sent) keeps a token of that run and need not run the claim again
  where the token still stands for the run. It stands for it only where everything the
  outcome hangs on is the same: the action (the claim, the proof, the hash that was
  signed), the code the id is bound to, the limits for proofs, and nothing else. So:
  - V1 to V3 are made whatever token there is, and what a token must equal is made from
    what they find in THIS state: the hash the id is bound to here, and this state's row of
    the limits;
  - a run that called other code leaves a token that stands for nothing. Its outcome hangs
    on the codes it called being held, which only running it again finds out. Such a claim
    is run where it is checked, by every node.

  This is a rule of safety, not of bytes: a token never leaves its node, and each node may
  make its own as it likes, as long as two honest nodes cannot come to disagree about a
  block by it. (Found by the second reading: the token had stood for a run whatever it had
  called, so a node holding one took a claim whose checker called code that was gone.)
- **What bounds a claim's run until it is metered (step 4).** Any stored code can be named
  by anyone's claim. Today its run is bounded by: the count and the depth above; the memory
  and stack of the limits for proofs; the time limit of a node's pre-check, and a producer's
  own limit for proofs where it has set one. Each of these is for ONE claim: a transaction
  carries as many claims as its size allows (nothing else caps their number), and each is
  a run of its own, with its own count and, where a time limit is set, its own limit. NOT
  bounded today: a node that applies a block sets no time limit on a claim's run (it never
  did, for a listed verify service either); and a claim makes a node compile, under the
  limits for proofs, every code its run enters that the node does not hold compiled for
  those limits: the code it names and the codes that one calls. That compile is outside
  any time limit and unbilled, and it is NOT once for good. A node holds a compiled module
  by the limits it was compiled under, for as long as its process runs and its store has
  room (the Rust node: a map that starts over at 4096 modules, and a store on disk only
  where the operator has set one). So it compiles again after a restart without a store
  on disk, after the map has started over, and every code again after a change of the
  limits for proofs that the compiled form hangs on (`vmOptions`; a change of
  `numExecutionMemories` alone compiles nothing again). Step 4 bills a claim's run in gas
  and charges `setup` for each code made ready (claims.md, section 7); `setup` has to be
  set knowing all of this. This branch does not go on a chain that takes strangers'
  transactions before then.
- **A producer's claim** still names the account of a listed verify service by its 8
  bytes, and a block's signature is checked as before, until step 5, with ONE change: a
  listed verify service too is refused the three section calls (the table above). The
  other node answers those calls in every mode today, so this refusal is part of its half
  of this part. No verify service in the tree makes the three calls (looked for in the
  verify services, in `auth-sig` and in the test verify services), so nothing that runs
  today changes.
- Gone with this part: running a transaction's claim by account. There is no second path.

Tests (Rust; checkers are small modules written as text, or the conformance module named
by the id of its code). 1 to 9 are one test of the node,
`a_transactions_claim_is_checked_by_the_code_its_id_names` (`native_functions`). It failed
before the change (the node took the 8 bytes for an account) and fails again with each of
these faults put into the change: any return accepted; the row's version deciding the
profile; the stored row not looked for; the flag `isVerify` asked for; a token standing
for a run that called other code; the limits for proofs left out of what a token stands
for; and a value set before `called` wiped when `called` is entered. The case of another
sender (in 5) cannot fail by a fault of this part: the refusal is the one any code without
the privilege gets. It is there for its text.

1. A checker that returns `true` is accepted by its id. Its code is a row of stored code
   and nothing else: no account holds it and no flag is anywhere.
2. Returns nothing, `00`, `01 00`, or aborts: refused, each with its text. Before `called`:
   `01` set in the start function, or in the export `start`, and nothing in `called`:
   accepted; `00` set in `called` after it: refused; an abort in either: refused with its
   text; `start` is handed the id `called` is handed.
3. A zero id; an id never bound; a row of that hash with `vmType` 1 only.
4. V1 to V3 are made when the module is compiled: the code is removed after a successful
   check and the claim is refused; stored again under another version it is taken again.
   The same bytes under versions 0 and 1 at once: taken while either row is there.
5. A checker that calls another by id and returns what it got (accepted, and refused where
   the callee returns `00`); one that calls an id not held; one that names another sender;
   one that opens a database.
6. Compiled strict whatever the row's version: a module that returns `true` only where a
   relaxed multiply-add is computed in two steps is accepted when stored under version 1.
   (This case can fail only on an engine and a machine that compute it in one step under
   the other profile.)
7. The other entry (`exec_verify_proof`) makes V1 to V3 with the same texts.
8. The node's shortcut, with tokens the node's own pre-check made (a posted verify run):
   taken without a run; run again with no token, with the token of another proof, after
   the limits for proofs changed, and always where the run called other code; refused,
   token or not, when the called code is gone, when the claim's code is gone, and for the
   zero id.
9. The count (room for one code: a checker that calls another is refused, and so is one
   that calls an id the chain does not hold, because an id is counted before it is looked
   for; room for two: the first is taken and the second refused for the id). V4 (a module
   of two pages under limits of one: refused; under the default
   limits: taken). The entry as the code is entered and as the trace has it: no sender,
   its own id, `verifySys`, the packed `VerifyArgs`. The lookup of V2 and V3 on a state
   that is only read.
10. What verify code named by its id is refused and allowed of the node
    (`modes_and_local_checks`): one case for each call of the table above that the
    conformance module can make, and for the two that can do nothing (an export of
    nothing; an import, after which a close of handle 0 finds no handle); a call to
    itself, as another sender, to an account, with each kind of flag; the three section
    calls in the listed mode too. `getSequence`:
    `get_sequence_is_a_transactions_and_a_block_has_2_to_the_24`. NO case by id, because
    the conformance module has no operation for them: `socketSubscribe`, the file calls
    other than `readFile`, `vault`, `indexEvent`, `indexGasStated`, `eventsRegion`,
    `eventsWait`, `indexSetRoot`. Each is refused first by a check of the kind a tested
    call has (the kind of run, or the privilege); that is read from the code, not shown
    by a test.
11. The host function `sha256` gives the same digests in code a claim names
    (`sha256_is_the_same_in_every_kind_of_run`, `index_threads`).
12. A producer's claim goes by account as before, in the mode for listed verify services.

Not tested by id: the call depth (the same counter as for any call, tested there). The
entry's bytes are a vector for both languages: `code-id.json`, member `entry` (the
method's 8 bytes, least significant byte first, and four cases, each with the hash a key
signs, the claim, the proof, the packed arguments and the packed action; each case's
`number` fixes the order of the id's bytes as a number, and two of the ids have their
top bit set, which shows that the number has no sign). The Rust library is held to it
(`the_entry_to_a_claims_code_is_the_files_bytes`: `make_verify`, which is what the node
hands the code, and the arguments packed back); the file was written by a program that
uses no node's code, with one member typed in there and not worked out: the method's 8
bytes (`doc/method-names/names.csv` has the number). The hashes of its cases are made
up (SHA-256 of the text `entry vector N`). The node program written in C++ has no test
of it yet. The three tests that sign with a key (two
of `system_services`, one of `consensus_sim`) were red with this part alone, because
their claims named an account and their checker returned nothing; they pass since the
services' part (3.3).

### 3.3 The services

BUILT IN RUST, IN PART. Run by the Rust node's own tests, which run the built modules:
the checkers `verify-k1`, `verify-r1`, `verify-bls`; `auth-sig`; `setcode`'s hold of
code; `producers`' use of a checker's answer; `get_active`, `credentials`' reader of
a transaction's claims; and `auth-multi`'s rule for a member that is a key (each a Rust
build of a system service). Of the library
(`rust/psibase`) those tests run `checker_code` and `hold_checker_code` (through
`auth-sig` and `auth-multi`), `checker_id` and `is_current_checker` (through
`get_active` and `auth-multi`) and `claimed_code_id`.
Changed and compiled, NOT run: the checkers `verify-384`, `verify-fn5` (Falcon) and
`verify-mld` (ML-DSA), `credentials`' check of a transaction sent as a credential
(`checkAuthSys`), and `auth-recover`. Their own tests run in the tester, which moves with
the other node's half. The tests of `verify-384` and of `auth-recover` that sign a
transaction form its claim with the id of the checker's code (`Chain::key_claim` of the
tester library, which reads the id from the test's chain); they are not run yet either.
The checkers' tests that run `verifySys` by itself still hand it a claim that names the
account: an action run alone, not a transaction's claim. Of `auth-multi` the service is
built; everything else of its package that forms
or shows a member's key (its plugin, its terminal side, its pages, its query service) has
NOT moved (below); its own tests in the tester are mended, compiled and not run.
WRITTEN IN C++ AND NOT BUILT OR RUN YET (the whole build is their first check):
`verify-br1` (it has a C++ build only), the C++ builds of `verify-k1`, `verify-r1` and
`verify-bls`, and the C++ callers that have a checker's account check something
(below). Not built: the relay (below, with step 5), and every other move of a service
in C++. (Names: the
package `Credentials` is the account `credential`, and `AuthRecover` is the account
`auth-rcovr`; this text says `credentials` and `auth-recover` for the two services.)

Nothing here is the node's: a service is replaced by a transaction. It is written as
exactly as the node's parts because both languages must build the same services. Until
the services a chain is started with have moved, no chain of this branch takes a signed
transaction; what has to have moved before this set joins the happy-path branch is listed
at the end ("Before it joins").

**A checker returns `true`.** `verifySys(signedHash, claim, proof) -> bool`. A verify
service returns `true` where it returned, and every refusal stays an abort with its text.
Moved: `verify-k1`, `verify-r1`, `verify-bls`, `verify-384`, the Falcon and ML-DSA
checkers. Written to return `true` and not built or run yet: `verify-br1` and the C++
builds of `verify-k1`, `verify-r1` and `verify-bls` (`verifySys`, and `verifyPop` of
the last). Not moved: the relay's `verify-rly`, which returns nothing.
`verify-bls` has two more actions. `verifyPop` (the proof that a key is held, asked by
`producers`) returns `true` the same way. `verifyAgg` (a sum of keys) has no caller among
the services and still accepts by returning; it moves with step 5.

**A caller by account takes `true` and nothing else.** A service that has a checker's
account check something (not a transaction's claim: the node checks those) declares the
action as returning `bool` and goes on only where the value is `true`. An answer that is
no `bool` (nothing, as from a checker that has not moved) aborts the caller where it
reads the answer; `false` aborts it with `the claim's code did not accept the proof`. So
"it did not abort" is never taken for "it accepted". Built: `producers`, in both places
where it has a checker's account check something: the proof of a candidate's key
(`regCandidate`, `verifySys`) and the proof that a finality key is held (`regFinality`,
`verifyPop`). Written in C++ the same way and not built or run yet: the sign-in and the
guest sign-in of the transaction service's query side, `x-signup`'s write of its list,
`x-keys`' `askAs`, and the C++ build of `producers`; each still asks by account. Until
the build of `verify-br1` that returns `true` has been built and run, a candidate's key
that names it cannot be proven on a chain of Rust services, and that is the refusal
meant. Verify code that
calls verify code names the callee by the id of its code (3.2) and takes the claim only
where the callee returned `true`.

**Every reader of a transaction's claims asks which code a claim names.** The node has
each claim checked by the code its 8 bytes name, and any stored code can be named: code
that accepts everything is one upload away. So a claim says "the code of this id took a
proof for these bytes" and nothing more, and a service that decides anything by a claim
must decide by the id as well as by the bytes. The readers, found by reading every use of
a transaction's claims and of the claims handed to `checkAuthSys`:

| Reader | What it decides by a claim | Its rule for the id |
|---|---|---|
| `auth-sig`: `checkAuthSys` and its own actions that need a key | which key of the account signed | the id stored with that key (below) |
| `auth-multi`: a member that is a key | whether that member approved | the id stored with that key; for a key in a definer's answer, a current checker of the key's type as well (below) |
| `credentials`: `checkAuthSys` | whether a transaction sent as `cred-sys` carries a credential's key | a current checker of the key's type (below) |
| `credentials`: `get_active` | which credential the transaction carries (`invite` accepts an invite by it) | the same |
| `auth-recover`: `checkAuthSys` | whether the account's key, the key being set or the recovery key signed | the same |
| the relay's chain service: `carried` | whether the transaction carries a relay claim | not moved (below) |

These pass claims on and decide nothing by them: `transact` (to the sender's auth
service), `auth-delg` (to the owner's auth service, in `checkAuthSys` and in `actAs`),
`producers` (to each producer's auth service), `auth-multi` for a member that is an
account. These are handed claims and read none: `auth-any`, `auth-none`, `auth-dyn`,
`union-vote`. `auth-multi`'s `propose` and `approve` read no claim either: a proposal's
approvals are counted by seat, by who sent the action ("how approvals are counted",
below). A new reader goes into this table with its rule, or it is a fault:
`get_active` was one (found by the second reading: it took a credential's key from a
claim that named any code).

**`auth-sig` stores the id.** The member `verifier` of a stored key (`AuthKey { verifier,
key, seq }`) holds the id of the key's checker: 8 bytes where the checker's account was,
so the record's packed form is as it was. What a caller hands in does not change:
`KeySpec.verifier` is still, optionally, the ACCOUNT of a standard checker. A key is
settled when the action that names it runs, in this order:

| # | Check | Refused with |
|---|---|---|
| K1 | the key is of a type that has a standard checker | `unsupported public key` |
| K2 | the account named (the type's default where none is named) is one the table of verifiers allows for the type | `verifier is not allowed for this type of key` |
| K3 | that account is a verifier of this chain: its code row (native table 2) is there and carries the flag `isVerify`, its `codeHash` is not zero and its `vmType` is 0 | `this chain has no <account> service: <type> keys cannot be used here` |

and the settled `verifier` is the first 8 bytes of that `codeHash`. Then the service
holds that code (next paragraph). The table of verifiers (`psibase::verifier`,
`psibase/verifier.hpp`) is unchanged: it names accounts.

**Why K3 asks the flag.** The node asks no flag of a transaction's claim (3.2): any
stored code can be named. So the services have to know which code is a checker OF THIS
CHAIN, and the table gives only names. A name is not enough: any sender can make an
account that this chain does not have (a chain of Rust services has no `verify-br1`; a
chain may lack `verify-384`) and give it code that accepts everything. The flag
`isVerify` of a code row is set in the first block and after it only by `setcode` for its
own authority (`setFlags`), so an account of the table that carries the flag is one the
chain's authority made a checker. FOUND by the second reading, in its second round: with
the flag not asked, such code was settled as the checker of a key that named the account,
and was taken for every credential's key and every key under `auth-recover` of its type.
The flag keeps the meaning it has today (the C++ `auth-sig` asks it): the account's code
is one of the chain's verify services, listed in the consensus record. K3 does not ask
whether the limits for proofs admit that code (3.2, V4): if the chain's authority gives a
checker's account code that they refuse, keys settled with it cannot sign. The chain's
authority answers for the code of the accounts it has flagged.

What a taken name still does: a sender who makes an account under the name of a checker
the chain lacks gets no checker, and the chain's ordinary install of that checker's
package is then refused (the account is there, under another owner), so keys of that
type cannot be used on that chain until its authority has the account. That is so for
every system service's name and is not of this set (gofractally/psibase#3318).

Where a settled pair is kept, and when it takes effect:

- `newAccount`, `newNamed`, and `setKeys` (which is for an account that does not use
  `auth-sig` yet; it refuses one that does) write `owner` and `active` at once;
- `setActive` (signed with the owner key) writes `active` at once;
- `requestOwnerChange` settles both keys and keeps them in `pending`; they become the
  record's keys when the pause has passed or the partner confirms. Where the change took
  effect without the partner's confirmation, the replaced owner key stays in
  `priorOwners` with the id it had;
- `proposeRecovery` settles both and keeps them in a recovery request; `unfreeze` makes
  them the record's keys. `unfreezeWith` settles and writes at once.

A pair is NOT settled again when it takes effect: it has the id of the code its
checker's account held when the action ran, which may be other code than that account
holds by then.

A claim counts for a stored key where its 8 bytes are the stored id and its `rawData` is
the key. So replacing the code of a standard checker's account changes no stored pair,
and every key goes on being checked by the code it was settled with. An account moves
its active key to the code the checker's account holds now with `setActive` of the same
key, and its owner key with `requestOwnerChange` of the same keys, each signed with the
owner key as it is stored (checked by the code that is held for it). `getRecord` answers
the id. The service's queries are C++ (`RAuthSig`) and have not moved.

**A claim holds every role stored for it** (the Rust service; gofractally/psibase#3322).
One pair (id, key) can be in a record more than once: as the active key and as a replaced
owner key still in `priorOwners` (an account made with one key for both changes its owner
key and keeps the old one as its active key). The claims of a transaction hold EVERY role
the record stores for them, and `checkAuthSys` takes an action that any of those roles may
send. The service has no order of roles. Before, the claims held one role, the first of
owner key, replaced owner key, active key. What changed is in an account that is neither
paused nor frozen, where no claim is the owner key's. Three shapes of it:

- one key that is the active key and a replaced owner key: its ordinary actions are taken
  (before, they were refused until the replaced key left the record);
- a transaction that carries two claims, the active key's and a DIFFERENT replaced owner
  key's: its ordinary actions are taken (before, the replaced owner's role won and they
  were refused);
- likewise one transaction that holds an ordinary action and, after it, `freeze`.

None is a new power: each key could do its part in a transaction of its own. The rest is
as it was. The owner key does everything. A key that is only a replaced owner key freezes,
pauses once and proposes a recovery in a frozen account, and no more. A paused account
takes `freeze` and a frozen one `proposeRecovery`, from the owner key or a replaced owner
key; that the key is the active key too adds nothing there. The service written in C++
keeps the order and follows.

**The key service keeps the code.** A stored key can be used only while the code of its
id is stored, and `setcode` removes a code's row when its last holder lets go. A
checker's account lets go whenever it is given other code: a new version, or the same
module compressed by another encoder or with another setting (which is other bytes and
another id). FOUND by the second reading: nothing kept the code, so such an install would
have left every key unable to sign, also to move itself. (When it was found a boot
compressed the first block's code with one setting and an install with another, so any
later install of a checker's package was such an install. A boot now stores what an
install stores: "An id names the stored bytes, not the program", below.) The rule:

- `setcode` has two more actions and one more table (index 4).
  `holdCode(codeHash, vmType, vmVersion)`: the sender holds code that is stored, as one
  more holder of it, without running it. Refused for code that is not stored under
  exactly that type and version, and for the zero hash, which names no code (`the code
  to hold is not stored`; version 0 is not read as the chain's default). A hold the
  sender already has changes nothing.
  `releaseCode(codeHash, vmType, vmVersion)`: the sender lets go
  (`the sender does not hold that code` where it has none); the code's row goes where it
  was the last holder, as for any holder. The row is `CodeHoldRow { holder, codeHash,
  vmType, vmVersion }`, keyed by all four in that order. `init` counts the holds beside
  the accounts' code and the staged code. A hold is counted like any later holder of
  code that is already stored: nothing (claims.md, section 5; who is counted for shared
  code is with the owner, and a hold follows what he says for a later holder).
- `auth-sig` holds the code of every pair it settles, when it settles it (after K3), and
  never lets go: its code has no call of `releaseCode`. (Whoever may act as the account
  `auth-sig` could send one; that is whoever may replace the key service itself.) So
  every version of a standard checker that a key was ever settled with stays stored for
  good. Their number is bounded by how often the chain's own authority gives a checker's
  account other code: only code those accounts held can be settled.
- In a chain's first block a hold can come before `init` has counted the accounts that
  run the same code. Until `init` has run, a `setCode` that takes that code from an
  account that runs it removes the code under the hold. So a chain's boot runs `init`
  before any `setCode` that replaces an account's code; `setcode` does not refuse
  otherwise yet (gofractally/psibase#3306).
- The same holds, written from `setcode`'s table, are the record of "every id a key was
  ever stored with" that the signers' hosts need (3.4, rule 4): the holds of `auth-sig`
  and of `auth-multi`.

What this rule costs, said plainly:

- **A checker cannot be withdrawn by giving its account other code.** Code found to be
  wrong goes on checking the keys settled with it until each owner settles the key again,
  or until a new build of the key service refuses the id. That is the price of "no upload
  by anyone can reach a stored key". (A list of withdrawn ids in the key service, set by
  the chain's authority, would be the short path. Proposed, not built.)
- **A signer cannot say which code it means when a key is settled.** It names an account
  (or the default), and the id is whatever that account holds when the action runs. A
  signer that must know reads the record afterwards.
- **An id names the stored bytes, not the program.** The stored bytes are the compressed
  ones, and the same program compressed in another place (another encoder, another
  version or another build of one: the tools' library runs natively in the `psibase` tool
  and as wasm in a browser) or at another setting can have other bytes and another id.
  That is accepted (claims.md, section 5, "The compressed form": what must hold is that
  two different codes never answer to one id). To compare deployed code with a build,
  inflate both and compare the programs, never the ids. For a checker it means that its
  account, given the same program compressed elsewhere, holds code of another id, as
  after any other change of its code: keys settled before go on working by the held code,
  and are shown as checked by code that the checker's account does not hold any more
  (3.4, rule 6).

  A boot from packages makes the first block's code as an install makes it: both compress
  a module with the published setting, and a package compresses each of its modules once
  for all of its steps (`PackagedService::get_genesis` for the first block;
  `CodeOfModules` and `set_code_of` for the boot's later packages and for an install; all
  in `rust/psibase/src/package.rs`. `set_code_action` in `rust/psibase/src/actions.rs` is
  the tool's deploy of one module, with the same setting). What that is good for: the
  same package installed again by the same tool stores nothing twice (tests
  `the_first_block_and_an_install_store_the_same_code_for_a_module` and
  `a_package_compresses_each_of_its_modules_once` in `rust/psibase/src/boot.rs`). A test's
  own service and the code a node keeps for itself are compressed quickly: their ids are
  read, never worked out.

  "Nothing twice" holds ONLY WHILE THE CHAIN'S DEFAULT VM VERSION IS THE FIRST BLOCK'S (1,
  which is also the default while `setcode` has been given no other). The first block
  states version 1; an install states 0, "the chain's default". `setCode` of the code an
  account already runs,
  under the same type and version, checks the version, the sender's right to set that
  account's code (a consent given for it is used up) and the stated size, and then
  returns: no row is written, no holder is counted and the verify sequence does not move.
  Staged, `stageCode` counts one more holder of the stored code, and `setCodeStaged`
  removes the staged row with its hold and leaves the account's row as it is. After
  `setDefaultVmVersion(0)` the same install names the same bytes under version 0: they
  are written and counted again, as a second code record (the one under version 1 goes
  when its last holder lets go), the account's row changes, and for a checker's account
  the verify sequence moves (or the install is refused while a change of consensus is
  pending: the next point). The id, which is of the bytes, stays.
- **A checker's code cannot always be replaced at once.** A flagged account's code and
  the flag itself are part of the consensus record, and `setcode` refuses to change
  either (`setCode`, `setCodeStaged`, a `setFlags` that changes the flag) while a change
  of consensus that began in an earlier block is not final yet, whatever began it, a
  change of producers included: `Cannot update verify services while a consensus update
  is pending`. So a release that replaces two checkers puts both into one block or waits
  between them (otherwise the second is refused and the set is half installed), and a
  pending change of producers holds back the replacement of a checker, also of one found
  wrong. A reinstall is such a change too. Stored keys are not touched by any of this:
  a hold does not pass that check, a key is settled with the code the account holds at
  that moment, and a claim by id does not read the consensus record. Standing behaviour,
  not of this set; said here because a release of checkers meets it.

**A claim for a key that no service stored with an id** (`credentials`, `auth-recover`).
A credential is stored as the hash of its key, and `auth-recover` stores keys without a
checker. For these a claim counts where its 8 bytes are the id of the code that one of
the accounts the table allows for the key's type, being a verifier of this chain (K3's
test, the flag included), holds at that moment
(`is_current_checker`; at most two code rows are read for each claim tried), and its
`rawData` is the key. Both readers in `credentials` apply it: `checkAuthSys` refuses the
transaction (`Claim must name a verifier allowed for its key`), and `get_active` does not
see a credential in a claim that names other code. The texts are the old ones, and that
one now says less than it means: a signer that names the id of code the checker's account
held earlier gets it too. WHAT THIS RESTS ON:
these keys are checked by whatever code the checker's account holds when they are used.
Whoever may replace that code replaces the check of every open credential and, for an
account under `auth-recover`, of all three of its keys (the account's key, a key being
set, the recovery key). That is the chain's authority, as before this set, and it is NOT
the pair rule: "no upload by anyone can reach a stored key" is true of `auth-sig` and of
a key in an `auth-multi` record that this build of the service wrote (nothing made
before it is carried over: this set starts on a new chain), not of these two (nor of a
key in a definer's answer to `auth-multi`, below).

**`auth-multi`: THE SERVICE IS BUILT AND RUN BY THE NODE'S TESTS (8 to 22 below); ITS
CLIENTS HAVE NOT MOVED.** A member that is a key is stored as a whole claim
(`Member.key`), and a transaction's claim counts for it where the two are equal. Before
this part `setRecord` checked only the length of the key's bytes, and the clients form
the stored claim from a checker account's name: on a chain of 3.2 such a member can
never approve (its 8 bytes name no code), and its 8 bytes are an unbound id that code
could be made for on purpose ("Before it joins"). The rule, as the service has it:

- A member's key is a claim BY ID, in the action and in the record alike (the record is
  read, changed and written back whole, so one form serves both). No packed form
  changed: the 8 bytes that held an account's number hold an id.
- `setRecord`, and `setDefiner` when it gives the members back to the record
  (`settle_keys`): a key that is in the stored record already, with the same 8 bytes and
  the same key bytes, is kept as it is. Any other key must be of a type the table of
  verifiers knows and name the code that an account allowed for that type holds now
  (`is_current_checker`); refused with `a new key must name the code a verifier allowed
  for its type holds now`. The service then holds that code (`holdCode`), as `auth-sig`
  does, and has no call of `releaseCode`. (A key of a checker that is not in the table,
  `verify-fn5` or `verify-mld`, can be stored by no auth service: meant, until the table
  lists them.) What follows from it, each shown by a test:
  - it holds for the first record of an account, which is set before the account
    selects the service, as for a change under the control rule;
  - no members are stored while a definer is named, so when the members come back every
    key of the definer's answer is a new key, also one the record had before the
    definer was named;
  - a stored key moves to the code its checker's account holds now by a `setRecord` that
    names it with that id (other 8 bytes: a new key), and from then it cannot be given
    the id it had.
- The bound and the three costs written for `auth-sig`'s holds (above) hold for
  `auth-multi`'s too. Any account can make it hold whatever a flagged checker of a key's
  type holds now, by a first record on itself, at most 32 keys an action; the hold stays
  when the key leaves the record or a definer is named; nothing is released. And a
  stored key under code its checker's account holds no more moves only by the control
  rule (the `setRecord` just said), not by its one holder.
- A LIST OF MEMBERS NEVER HOLDS ONE KEY TWICE: no two members that are keys have the
  same key, whatever code each names and in whichever of its forms each has it (next;
  `validate`; refused with `the same key is a member twice`). A claim is an id and a
  key's bytes, so one key under two ids is two claims, and its one holder would be two
  approvals. FOUND by the second reading: members were told apart by whole claims, so a
  key came in a second time under the id of a second checker of its type, or, once its
  checker's account held other code, under the id of that code beside the id it was
  stored with.

  A DEFINER's answer (`authSet`) is taken as it is each time the members are needed, and
  it may hold a key twice: the same whole claim in two members, or one key under two ids
  or in its two forms. THE KEY THEN COUNTS ONCE, FOR ONE MEMBER: a transaction's claims
  of one key are one thing a member is paired with (`claims_meet`, below), so its holder
  is one approval, and the account goes on by its other keys. While the definer is named
  the key counts BY ANY of the members that have it: by the claim of each, under its id
  and in its form (where it may approve and its id is a current checker's). GIVEN BACK
  TO THE RECORD (`setDefiner` with none), which never holds one key twice, EACH KEY
  STAYS ONCE (`each_key_once`): of the members that have one key, the first the key
  counted by (it may approve, and its id is a current checker's), or the first of them
  where it counted by none; the others leave, and no code is held for them. FROM THEN
  THE KEY COUNTS ONLY BY THE CLAIM OF THE MEMBER THAT STAYED, under its id and in its
  form: a holder who signed by the claim of a member that left (the other id, the other
  form) is met no more. The list that stays is then held to the rule of `setRecord`, as
  every answer given back is. So BOTH numbers the definer answered must be within the
  approvers that stay. Where the approvals needed are more, the giving back is refused
  with `the approvals needed are from 1 to the number of approvers`; where only the
  control rule's number is more, with `the control rule is from the approvals needed to
  the number of approvers`. (An answer of one key twice that needs two approvals could
  approve nothing while it was in force.)
  FOUND by the second reading: as first built, an answer that held a key twice met no
  claims at all, so one repeated key stopped the account for every transaction of its
  own, and the answer could not be given back. Test 21.
- ONE KEY IS ONE KEY IN EITHER OF ITS FORMS. A key of a curve has two forms that the
  checkers take, its point compressed (02 or 03, then X) or uncompressed (04, X, Y), and
  they are other bytes. Wherever this service tells keys apart it compares them in ONE
  form, the compressed (`compressed_key`, in the library beside the function that reads
  a key's point): 04 || X || Y becomes 02 or 03, by whether Y is even or odd, then X. No
  curve arithmetic. Bytes that are no key of a known type, and a point in the hybrid
  form that the checkers refuse, are compared as they are. (OPEN, for the test of the
  checkers built in C++: whether `verify-br1` takes an UNCOMPRESSED P-256 point whose X
  is not below the field prime. `VerifyBr1.cpp:117` checks that on the compressed path
  alone; an uncompressed point goes as it is to the library that checks the signature.
  If it is taken, it is the key of the point with X below the prime in other bytes,
  which `compressed_key` tells apart: not settled by reading.) Three places, and one
  function: `validate` (one key in both forms is one key twice, and refused:
  `one_key_twice`), the pairing in `claims_meet`, and `each_key_once`, which tells the
  keys of a definer's answer apart when the answer is given back to the record. A record
  keeps the bytes it was given, and a member is still met only by its own whole claim:
  the id, and the key in the form the record has it in.
  FOUND by the second reading of this part: keys were told apart by their bytes, so in a
  transaction of the account two members that hold one key, one in each form (two
  accounts' own keys, or two members that are keys), were two approvals by its one
  holder, who lists both claims with the one signature. Test 20.
- HOW APPROVALS ARE COUNTED: BY KEY IN A TRANSACTION OF THE ACCOUNT'S OWN, BY SEAT ON A
  PROPOSAL. "One key is one approver" holds on the direct path, and only there. The
  owner's words (26 December 2026, 00:38, relayed by the session at his terminal; as he
  wrote them): "same person two roles, it it should apply to the role / path they were
  in and not another path.  However, I can see cases where one person may need to sign
  in two capacities in a complex ownership tree; in theory that would be the same key
  twice.. but that would be via a proposed transaction not immeidate execute". Only
  those words are his. S1 to S5 are what the session that coordinates this work settled
  from them:

  - S1. THE DIRECT PATH IS UNCHANGED (a transaction of the shared account's own, his
    "immediate execute": `checkAuthSys`, `claims_meet`). ONE KEY IS ONE MEMBER, WHATEVER
    IDS IT IS CLAIMED UNDER AND IN WHICHEVER OF ITS FORMS: one signature counts once. A
    member is met only by its own whole claim, the id and the key's bytes; what is
    COUNTED is keys, told apart by the key alone, in its one form. The claims are taken
    key by key: the claims of the same key are one thing a member is paired with, and a
    member is met by a key where one of that key's claims is the member's. So no claim
    that is rightly there is dropped, wherever in the list it stands.
  - S2. A PROPOSAL'S APPROVALS ARE COUNTED BY SEAT. A seat is one member that is an
    account and may approve. An approval is the explicit act of one seat: `approve(id)`
    sent as that member, and what `propose` records for a proposer that may approve. It
    is the member's by whatever the chain takes as sent by that member: a route the
    member's own auth service allows, or one of the three that the chain lets through
    without asking that service (the routes, below). It counts for that seat and for no
    other, and a seat approves once (`already approved`). `approvals_of` is the number
    of seats that have approved and are approvers now. THE SAME KEY BEHIND THE APPROVALS
    OF TWO SEATS COUNTS TWICE: that is his case of one person in two capacities, and it
    is no longer something to prevent.
    WHERE A DEFINER NAMES THE MEMBERS, the definer says who the members are now, and an
    approval stands while its approver is in the answer. Nobody tells this service that
    an answer changed, so the row keeps the approval of whoever left the answer, and the
    count leaves it out (`refresh`, which anybody may send, takes it out of the rows).
    An approver that returns to the answer before that is counted again, by the
    approval it gave. Test 25.
  - S3. WHAT WAS BUILT TO PREVENT IT IS GONE, with its tests: the keys kept with an
    approval (`Approval.keys`; the row is the member and the time), the choice of them
    (`approval_keys`: its questions to the approver's auth service and its refusals),
    their carrying through a member team (`keys_of`, at most 32), the number over a key
    (`claim_number`), and the refusal of an approval, or of an approver's proposal,
    whose transaction carries more than 8 claims. The service reads no claim for an
    approval. Nothing reads a row of the shape that was: this set starts on a new chain.
  - S4. WHAT STAYS: `claims_meet` and its pairing; a record never holds one key twice
    (`validate`); `each_key_once`; the rules for a definer's answer; the holds of code;
    the levels; the votes of a former approver leave the open proposals when the record
    changes; who may send.
  - S5. FROM A WALK OF WHO STANDS BEHIND WHOM AT MOST ONE SEAT IS COUNTED. (Settled by
    the session that coordinates this work, from the owner's rule: one key, one approver
    at once; the same person in two capacities only by a proposal, each capacity its own
    act.) Two services act for an account on the word of others, with no proposal of
    the account: `transact::runAs`, for whoever asks it, and the staged-transaction
    service, for the accounts that accepted. (WHO ELSE PUTS THE SAME QUESTION, none of
    them acting on a walk's count: `transact::isAuth`, by the same walk as `runAs`
    (`check_auth`, in both builds of transact), which only answers whoever asked it, and
    its answers change with this rule too; `auth-delg`, which puts it to the service of
    its account's one owner, with the owner alone; and the library's
    `psibase::auth::is_auth`, by which two query services ask about the one account
    that is signed in: their answers do not change. The staged-transaction service asks
    through its policy, `does_auth` and `does_reject`, at four call places: where a
    staged transaction is proposed, accepted, rejected and executed.) Each of the two
    finds who stands behind the account by a walk
    (`getDlgsSys`: this service answers the members that may approve, `auth-delg` an
    account's owner, and so on down) and puts those it found to the account's auth
    service (`isAuthSys`). A walk says who is REACHED from one requester or one
    accepter, not who acted: an account that a member owns is found behind that member's
    one signature. So `isAuthSys` answers yes only where
    - the account itself is among them, for what `needed` may do: a method that is
      named and changes no control (gofractally/psibase#2666); or
    - the number asked (`needed`; `control` for a change of control) is 1, and one
      member that may approve is among them.

    THE ACCOUNT'S OWN WORD REJECTS: `isRejectSys` answers yes where the account itself
    is among the rejecters, whatever the method. A refusal needs no control rule; the
    account rejects by a transaction of its own with enough keys or by a proposal of its
    own. (Settled by the session that coordinates this work, after the reading of this
    rule on the main line FOUND that there was no answer for the account itself: where
    not every approving seat is needed NOTHING closed what was asked for the account,
    not its members, whose rejections are one seat, and not the account. RUN, test 30 on
    the module before this, log 132: no, for an ordinary action, for a change of control
    and with no method named.)

    Otherwise `isRejectSys` takes the rejecters a walk found for ONE seat, and only
    where a member that is an account and may approve is among them (nobody rejecting
    closes nothing): yes where that one seat taken away leaves fewer approving seats
    than the number asked. The seats are EVERY approving seat of the record, ITS KEYS
    INCLUDED: a key rejects nothing through a walk, which finds accounts, and is a seat
    that may still approve. (For a STORED record they are the seats `validate` counts
    toward `needed`. A DEFINER'S ANSWER is never seen by `validate`: an account or a key
    it names twice is one seat here, while the direct path, `claims_meet`, takes every
    entry of the answer that may approve, and pairs a key that is there twice once.)
    (Settled by the session that coordinates this work, after the second reading of this
    rule FOUND that the rejecters were weighed against the approvers that are accounts.
    RUN, test 29 on the
    module of this rule as first built, log 126: for an account of one account and one
    key that needs two the answer was yes with NOBODY rejecting, with which the
    staged-transaction service stages nothing for it, `sender ... rejects the action`,
    by reading; and one account's rejection closed what another account and a key could
    still approve.)

    A QUESTION WITH NO METHOD NAMED (`method: None`) ASKS ABOUT EVERY ACTION
    (`rust/psibase/src/auth.rs`, `is_auth`, says so), the control actions among them. In
    both answers the number asked is then the LARGER of `needed` and `control`, and
    `isAuthSys` does not take the account's own word, as it does not for a control
    action. (Settled by the same session after the same reading, which FOUND it answered
    at `needed` with the own word taken: one member of an account that needs one, and
    two for a change of control, stood behind "all actions". RUN, test 30, log 132: yes
    for one member behind such an account, and for the account behind itself.) Only
    `transact::isAuth` asks so, for a target with no action, and nothing in the tree but
    tests calls that.

    So, BY THIS SERVICE'S ANSWERS, AN ACCOUNT THAT NEEDS TWO OR MORE IS ACTED FOR ONLY
    BY ITS OWN TRANSACTION WITH ENOUGH KEYS (S1) OR BY ITS OWN PROPOSAL, BY SEAT (S2),
    AND NOT BY A WALK. Not every road asks this service, and those that do not are the
    chain's rules, for the account itself as for a member (below, said there for a
    member): transact puts no question to an auth service where the requester of a
    `runAs` is the account itself, or the base account of a shared account that is a
    SUB-ACCOUNT (`packages/system/Transact/service-rs/src/lib.rs`, `runAs`), and a
    service with the PRIVILEGE calls as any sender.

    WHAT WAS THERE BEFORE, RUN (gofractally/psibase#3339; test 23 as first written,
    against the module of the rule by seat; logs 100 and 101, "The runs behind", below).
    A team needs two of its two members: an
    account with a key, and an account the first OWNS (under `auth-delg`). The first
    member, with its one signature, asked `transact::runAs` to run actions of the team:
    an ordinary action ran, and so did the change of the team's auth service to one that
    asks nothing, which the control rule (two) holds. Only the change of its record was
    refused, by this service's own reading of the transaction's keys (`changing who
    controls the account needs its control rule`). A team that needs one, two for a
    change of control: the same member changed its auth service the same way. Asked as a
    walk asks, `isAuthSys` answered yes for the two members of the team that needs two,
    and for the two behind the control rule of two; `isRejectSys` answered yes for two
    of the three members of a team that needs two. Somebody who is no member was refused
    (`runAs: caller is not authorized`). The staged-transaction service asks the same
    two questions with the accounts its own walk found
    (`packages/system/StagedTx/service/src/policy.rs`, `does_auth` and `does_reject`):
    by reading, the same member staged an action of the team, and its one acceptance was
    two seats. That service has no stored module here and is not run.

    WHAT THE RULE TAKES AWAY, ON PURPOSE. A member no longer runs an action of an
    account that needs two through `transact::runAs`, nor gives a consent for it
    (`allowedActions` are put to the same walk). A staged transaction of such an account
    runs once THE ACCOUNT accepts it, by a proposal of its own (its own acceptance is
    enough for what `needed` may do); the acceptances of its members, however many, are
    one seat. A staged CHANGE OF CONTROL of an account whose control rule is two or more
    is run by no acceptances at all: the account's own is not enough for it
    (gofractally/psibase#2666), and its members' are one seat. It is made by the
    account's own proposal or its own transaction. (Where the control rule is one, one
    member's acceptance still runs it.) A rejection found by a walk closes a staged
    transaction only where a member rejected and every approving seat is needed; THE
    ACCOUNT'S OWN REJECTION closes it always.
    And where a walk is refused
    the words are transact's in every case (`runAs: caller is not authorized`): they do
    not tell "this account needs a proposal" from "you are no member". Where the walk is
    enough and the service's own control rule refuses, the words are the service's
    (`changing who controls the account needs its control rule`).

    WHAT IS LOST WITH IT, AND NOBODY IS TOLD (by reading; the staged-transaction service
    is not run here, and is not changed):
    - a member who accepts gets no word. `accept` returns clean and nothing runs;
      `execute` aborts with `Authorization for <account> failed`, which does not say
      that the account needs a proposal of its own.
    - an account owned through `auth-delg` by an account that needs two or more, and an
      account that has one for a member, lose the same: what that account's members
      accept does not add up to its word there either.
    - the staged-transaction service's own description still promises "the combined
      authorization of multiple other accounts" (gofractally/psibase#3339).

  WHAT SOMEBODY CAN DO WHO HOLDS ONE KEY THAT STANDS BEHIND TWO MEMBER ACCOUNTS (it is
  the key of both; or of one and of the owner of the other; or of one and of whoever
  passes the proposals of a member team): approve a proposal once as each, and so pass
  as two. Where the account needs two approvals, that one holder passes a proposal
  alone. In a transaction of the account's own the same holder is one member and passes
  nothing alone. The seats are given by whoever sets the record (a change of control):
  to make two accounts with one key members is to give that key two seats. A SHARED
  ACCOUNT WHOSE MEMBERS EACH HAVE A KEY OF THEIR OWN IS NOT AFFECTED: no key stands
  behind two of its seats, and counted by seat or by key its approvals are the same.

  The routes an approval comes by, each counted for the seat of the account that sent it
  (tests 17 to 19, 26 and 27):
  - a transaction of the member's own: each seat in its own, or two seats in one. ONE
    TRANSACTION THAT HOLDS THE `approve` OF TWO SEATS, SIGNED ONCE WITH THE KEY OF BOTH,
    IS TWO APPROVALS: each is an explicit approval in its own capacity. (The
    settlement's one example of what the owner may overrule.)
  - a proposal of the member's own, where the member is itself an account of this
    service (a member team): the team's seat, whoever's keys passed the team's proposal
    and whoever sent it, however deep;
  - the owner of a member under `auth-delg`: through `auth-delg::actAs`, through
    `transact::runAs`, and in a transaction of the owned account that its owner's key
    signs. The owned account's seat, never the owner's: an owner, and an account that a
    member owns, approve nothing as themselves where they are no members (test 26);
  - a member that is a service, from its own code, whoever called it and whoever signed
    the transaction: the seat of the service whose code sent `approve`, and never of
    the account that called that service (test 27).

  THREE ROUTES DO NOT ASK THE MEMBER'S AUTH SERVICE. They are the chain's rules, not
  this service's, and an approval that comes by one of them is the member's seat like
  any other:
  - `transact::runAs` runs an action as the member where the member's BASE ACCOUNT asks
    (the member is a sub-account; `packages/system/Transact/service-rs/src/lib.rs`,
    `runAs`: `requester != action.sender.base()`);
  - `transact::runAs` runs it where A CONSENT IS IN FORCE for that method: the
    `allowedActions` of a `runAs` that is still running as the member, given to the
    service that `runAs` runs (`run_as_matches`). The consent was the member's own, or
    passed the walk, when it was given;
  - a service with the PRIVILEGE calls as any sender, as `staged-tx` runs an accepted
    transaction's actions as their senders.

  By reading: no test runs these three.

  WHOEVER SIGNS AND PAYS FOR A SEND IS NO APPROVER BY IT: a member's signature on the
  send of a proposal adds nothing to that proposal, and what the proposal's account then
  does (an approval at another account, a proposal there) is that account's seat and
  nobody else's (test 22). While a member's send runs a proposal's actions, the claims
  of its transaction are not read for the control rule either (`transaction_claims`).

  On the direct path the pairing closed two faults, both FOUND while it was built:
  - A CLAIM A TRANSACTION LISTS TWICE. Nothing refuses such a transaction (the node
    checks each claim with its proof, and the one proof serves both), and the service
    paired the claims with the members as they were listed. Where two members that are
    accounts answer to one key, its one holder listed the claim twice and was two
    approvals, for a send and for the control rule. By reading this was there before
    this set. Test 15, whose three members are accounts; the same holds by reading where
    one member is the key and another an account with that key, which no test shows.
  - ONE KEY UNDER TWO IDS. Two members that are accounts, whose own auth service has the
    same key stored under two ids (of two checkers of its type; or one settled before
    the checker's account was given other code and one after), were two approvals by
    that key's one holder in a transaction of the account that lists both claims: claims
    were told apart by the 8 bytes and the key together. Test 16.

  WHAT WAS BUILT FOR A PROPOSAL BEFORE THE OWNER'S WORDS, AND WHAT A RUN OF IT SHOWED.
  The rule was first read as one key, one approver on a proposal too: an approval was
  kept with the keys its approver's own auth service took, the keys went through a
  member team, and an approval that reached the service by another route kept every key
  of its transaction. Run once against the module of that state, by a scratch test that
  is NOT IN THE TREE (put at the end of `system_services.rs` for the run and taken out;
  the builder's `vii-scratch.rs` and log 88, see "The runs behind" below): two accounts
  on `auth-sig` with one key, each approving in a transaction of its
  own, were ONE approval (`1 of 2`). The same holder was TWO where a service that acts
  for the second account ran its `approve` in a transaction another key signed (a
  stand-in for `staged-tx`, which has no stored module here); and where the second seat
  was an account the first owns, approved through `transact::runAs` in a transaction
  that carried a second key made for the purpose (with the owner's key alone: one). By
  seat each of these is two, by rule.
- NO ACTION GOES ON FROM A ROW IT READ BEFORE SOMEBODY ELSE'S CODE RAN. Two calls of this
  service run code that is not the chain's own: a definer is asked who the members are
  (`set_of`), and a member's own auth service is asked about a claim (`claims_meet`).
  Either may send this service's actions while it is asked. So an action reads the row
  again after such a call and goes on from that: the proposal after the definer
  (`approve`, `reject`, `sendPreApproved`, and the check that lets the account's own
  send in); the record after the members' auth services (`setRecord`, `setDefiner`,
  `inviteMembers`), and after the definer where `setDefiner` gives its answer back.
  Where the proposal was closed meanwhile, `approve` answers false and `reject` does
  nothing more, neither writing anything: it STAYS CLOSED. A SEND IS REFUSED with `no
  such proposal`, AND A REFUSAL ENDS THE TRANSACTION: what the definer's code did in it
  is undone with it, so the proposal is OPEN AGAIN as it was before the send, and
  nothing of it was sent (test 24's last step).
  A vote given meanwhile stays in the row beside the action's own. (Whether
  `approve` and `reject` should rather end the transaction there is a detail the
  builder settled: they return, so that what the definer's code did is not undone.)
  The other actions were read and need nothing: `propose` writes a new row; `withdraw`
  and `sweep` close before they ask; `refresh` reads the proposals after it asked;
  `acceptInvite`, `declineInvite`, `withdrawInvite` and `newAccount` ask no definer (an
  account with a definer has no invites taken) and no member's auth service;
  `checkAuthSys`, `isAuthSys`, `isRejectSys` and `getDlgsSys` write nothing. The other
  calls an action makes are to the chain's own services, which run nobody's code but
  the actions of a proposal that is sent, and a proposal is erased before its actions
  run.
  FOUND by the reading of the rule by seat: `approve` wrote back the row it had read
  before the definer was asked, so a proposal that a definer's code closed meanwhile
  was open again, with the approval; `reject` and `sendPreApproved` went on the same
  way. RUN before the mend: the first member's approval of a proposal its proposer
  withdrew meanwhile answered true and the second member sent it, and the account's own
  send ran a proposal withdrawn meanwhile (log 103). Test 24; the record's side is shown
  by no test.
  KNOWN AND LEFT AS IT IS: `setDefiner` asks a definer it has just named AFTER it stored
  the record, and then drops votes and tells the registry by that answer; if that
  definer's code gave the members back to the record meanwhile, the registry holds an
  answer the record no longer has, until somebody sends `refresh`. No authority is
  gained by it.
- A key in a DEFINER's answer was never settled by this service: it counts only where
  the transaction's claim equals it AND its id is a current checker of the key's type
  (`claims_meet`; the code rows are read only for a claim that equals the key, at most
  two for each). So such a key stops counting when its checker's account is given other
  code, until the definer answers the id of that code: a definer's keys rest on what the
  checker's account holds when they are used, as a credential's key does (above), and
  not on the pair rule. The service holds no code for them.
- Whoever forms such a member's key takes the id from the list of 3.4 (`/common/checkers`)
  for a new key, and from the record for one that stays. NOT MOVED: the package's plugin
  and its terminal side form a member's key from a checker account's NAME, its query
  service answers a key's 8 bytes as an account's name, and its pages carry that text.
  Against this service every key they form is refused with the rule's text, so through
  them no key can be made a member, and nothing wrong is stored, until they move with
  3.4. (The service's own tests in the tester are mended: "shown by no test yet".)

**The library (Rust; the C++ library has none of it yet).** `checker_code(account)`: the
code row of an account, where it holds code the chain runs (K3); a service reads it from
`native`, which every service may read. `checker_id(account)`: the id of that code.
`is_current_checker(id, key)`: whether an account the table allows for the key's type
holds code of that id now. `hold_checker_code(code)`: `setcode::holdCode` for a code row.
`compressed_key(key)`: the one form of a key, for comparing (its point compressed;
`auth-multi`, above).

**Before it joins the happy-path branch.** An id is 8 bytes. It is safe to go by 8 bytes
where the id is BOUND (3.1: the first code of an id is its only code on this chain), and
every id that `auth-sig` settles or that `is_current_checker` accepts is bound, because
its code is stored. It is NOT safe in a mixed state. While one reader takes a claim's 8
bytes for an account's number and the node takes them for an id, the number of a
checker's account is 8 bytes that no code is bound to yet, the same on every chain, and
known to everyone: whoever makes a module whose hash begins with them (about 2^64 hashes,
once, for all chains) binds them first and is then "the checker" for every reader that
still goes by the account. So every reader of a claim's 8 bytes has moved, or refuses
outright, before this set joins:

- the other node's half of 3.1 and 3.2, and the C++ builds of the services above;
- `setcode` with `holdCode`: on a chain whose `setcode` has none `auth-sig` can settle no
  key, and `auth-multi` can take no member that is a key (no record with a key can be
  set, an account's first record included: `settle_keys` ends in `holdCode`). The C++
  build has none yet;
- `auth-multi` by the rule above (its service has moved; its clients, which have not,
  are with the last item of this list);
- the relay's four places (below), or the relay refusing every claim until step 5;
- the node-local services that check a signature themselves by calling a checker's
  account (`RTransact`'s sign-in, `XSignup`, `XKeys`): they need a checker run by id
  from a service (3.5);
- `RAuthSig`, the plugins and the pages that show a key's `verifier` as an account's
  name, and everything that forms a claim (3.4).

Across chains nothing binds an id at all: the relay's point, below.

**The relay, with step 5 (not built, and one point not settled).** Four places of the
relay go by a checker's account:

1. the claim a relay transaction carries (`RelayClaim::to_claim`): its 8 bytes become the
   id of the code the account `verify-rly` holds;
2. the chain service's test that a transaction carries that claim (`is_among`): the id of
   the code `verify-rly` holds at that moment (`checker_id`);
3. `verify-rly`'s own test that the claim it is handed is one of the relay's: it compares
   the claim's 8 bytes with its account's number. By id its code cannot know its own id
   before it is stored; it is handed its id as `service` when it is entered (3.2) and
   compares with that;
4. `verify-rly`'s calls to have the signatures of the SENDING chain's producers checked.
   Today it calls the account a producer's claim names, in three places, and throws the
   answer away each time: it takes "did not abort" for "accepted", which the rule above
   for a caller by account forbids. It cannot be reached on a chain of this set (the
   relay's proofs are refused); with step 5 each of the three takes `true` only. Verify
   code can look up no account, so by id it can call only a checker that the sending
   chain's record names by the id of its code: that is step 5, producers' claims by id.

Not settled for 4: an id is bound to one code for good on ONE chain (3.1). Nothing binds
it across chains. Where the receiving chain has not yet bound the id a sending chain's
record names, whoever stores code under that id first decides what the relay's checker
calls, and 8 bytes do not hold against someone who makes other code of the same id on
purpose. So the relay may not take a sending chain's id on trust: either the channel's
record on the receiving chain holds the whole hash of each checker and the chain service
compares it with what the id is bound to here, or the relay's checker brings the
signature rule with it and calls nothing. To be decided and written with step 5, before
the relay's four places are built. Until then the relay's proofs are refused on a chain
of this branch (its claim names an account).

Tests (Rust; the node's `system_services` and `consensus_sim`, which run the built
services).

1. The checkers, run as the node runs a claim's code: named by the id of their stored
   code, in the action and in the claim they are handed; each case of the existing
   vectors accepted or refused as before, an accepted one as the one byte `01`
   (`the_verify_services_accept_and_refuse_by_their_vectors`,
   `verify_bls_accepts_and_refuses`). That the node takes nothing but `01` for a yes is
   shown by the node's own tests (3.2), not here.
2. `auth_sig_stores_a_key_with_the_id_of_its_checkers_code`. A key is stored with the id
   of the code its checker's account holds; a transaction signed with it is taken where
   its claim names that id. A claim that names the checker's ACCOUNT: the node refuses the
   proof and the service does not count the claim. A key of another type is stored with
   the id of its own type's checker. K3 for an allowed checker the chain does not have.
   Naming the default checker's account gives the same id as naming none. The name of
   that missing checker, taken by an account anybody made and given code that accepts
   everything: refused by K3 as before, and the record is as it was.
3. The same test, on. After `setcode`'s `init` the first code has three holders: the
   checker's account, a second account that runs it, and `auth-sig`, which stored keys
   with its id in the first block. The checker's account is given other code (another
   stream of the same module): the stored pairs are as they were, and the key still signs
   by the first id. A claim that names the code the account holds now passes the node's
   check and is not counted for a key stored with the other id. A key stored again takes
   the new id; the key not stored again keeps its own. Then the second account is given
   other code too, so that no account runs the first code: its row stays, held by
   `auth-sig` alone, and the owner key stored with it still signs and moves the account's
   active key. The code a key was stored with later is held as well. Last, a change of
   the owner key is asked while the checker's account holds one code and confirmed after
   the account was given another: the new keys have the id of the code held at the
   asking, sign by it, and are not counted for a claim that names the code the account
   holds now. (A checker's code changes consensus, so `setcode` refuses a second change
   while the first is not final, `Cannot update verify services while a consensus update
   is pending`: the test shows that refusal, then a block whose header says the first
   change's block is final, before the account is given its third code.)
4. `setcode_keeps_code_that_an_account_holds`. A hold taken before `init` is counted by
   `init`; code that is not stored, or not under that version, is not held; a second hold
   by the same account changes nothing and another account's is its own; the only account
   that runs the code lets go and the code stays; `init` counts the holds again; letting
   go is refused without a hold, and the last holder's removes the code; the zero hash is
   not held, also where `init` has counted an account with flags and no code under it.
   `setcode_reads_a_stored_codes_size_from_the_head_of_its_row`: the service reads what a
   stored code inflates to from the first 42 bytes of its row (the size is bytes 38 to
   42) and unpacks no row (the library's `stored_code_size`; in C++ `storedCodeSize`). A
   row of exactly those 42 bytes is held and counted by the size it states; a row one
   byte shorter ends `holdCode`, and `init`, with `CodeByHashRow has invalid format`.
   No node stores a row of 42 bytes (the smallest is 46: `claims.md`, section 5, and
   every put to the table is held to the row's strict form), so the read takes for a
   row anything of 42 bytes or more; holding it to more is a change for both languages
   together.
5. `producers_take_a_proof_only_from_a_checker_that_answers_true`. A candidate's key
   whose checker answers `false` is refused with the text; one whose checker answers
   nothing is refused where the answer is read (`value returned from verifySys was not
   serialized as expected`); one whose checker answers `true` is proven. The same three
   for a finality key (`regFinality`, `verifyPop`). `verify_bls_accepts_and_refuses`: a
   good proof that a key is held is answered `01`.
6. `a_credential_is_active_only_by_a_claim_that_names_its_keys_checker`. With no claim no
   credential is active; with the key's claim naming the code its checker's account
   holds, the credential is; with the same key claimed under code that accepts
   everything, the node takes the proof and no credential is active. And K3's flag: a
   credential for a P-256 key, claimed under code that an account named `verify-br1`
   holds with no flag, is not active either (seen to fail against the module as it was
   before the flag was asked again).
7. A transaction is taken only on the fork that has the block it was signed for
   (`named_block`), its claim naming the checker's id; and
   `a_proof_is_checked_against_the_block_the_transaction_names`,
   `auth_sig_keys_and_the_states_of_an_account`, signed the same way.

`auth-multi` (8 to 28), on a chain with the Rust `transact`, `accounts`, `setcode` and
verify services. What the service calls beside those has no stored module and is stood
in by a module that answers one packed value: `roles`, the registry it tells an
account's members to (it answers who was told before: nobody), and a definer (it answers
one set of members to every `authSet`). Two more modules are made by the tests: a
definer whose code acts while it is asked (24), and a service that sends on to
`auth-multi`, as itself, the action it is called with (27).

8. `auth_multi_stores_a_new_key_by_the_id_of_its_checkers_code_and_holds_that_code`. An
   account sets its first record with a key that names the code `verify-k1` holds: the
   key is stored as that claim, `auth-multi` is one more holder of the code, and the key
   signs for the account once it has selected the service. Then, by the control rule: a
   P-256 key with the id of `verify-r1`'s code is stored and that code held; a second
   key of the first type leaves its code held once.
9. `auth_multi_refuses_a_new_key_that_names_no_current_checker_of_its_type`. Six keys,
   each as an account's first record and beside the stored key of an account under the
   service, each refused with the rule's text: the number of the checker's account
   (today's form); the zero id; the id of code that accepts everything under an account
   the table does not name; the id of such code under `verify-br1`, which the table
   allows for the key's type and which carries no flag here (K3); the id of another
   type's checker; a checker's id for bytes that are no key of a known type. The record
   is as it was and nothing more is held.
10. `auth_multi_keeps_a_stored_key_when_its_checkers_account_is_given_other_code`.
    `verify-k1` is given another stream of its module. The stored key signs by the id it
    has: `auth-multi` alone holds that code, and its row stays. A claim that names the
    code the account holds now passes the node's check and is not the member's. The
    record is set again with the key as it is, beside a new key under the code held now:
    taken, the key unchanged, the new code held. Another key under the stored key's id
    is refused. The key named with the id of the code held now is taken as a new key,
    signs by that id and no more by the first, and cannot be given the first again.
11. `auth_multi_counts_a_claim_for_a_members_key_only_under_the_id_stored_with_it`. The
    stored claim approves; the same key claimed under code that accepts everything
    passes the node's check and approves nothing, for an ordinary action and for a
    change of the record; another key under the stored id, and no claim, approve
    nothing. Two of two keys: one claim is not enough, both are.
12. `auth_multi_counts_a_definers_key_only_under_the_id_of_a_current_checker`. A definer
    answers four keys. The one under the code `verify-k1` holds approves. The one under
    code that accepts everything, and a P-256 key under the code of the unflagged
    `verify-br1`, pass the node's check and approve nothing. A K1 key under the code of
    `verify-r1`, which is a checker of this chain and of another type of key, approves
    nothing (that code takes no proof for such a key, so the node refuses the proof too;
    what is shown is the service's answer). After `verify-k1` is given other code the
    first key approves no more, under the id the definer answers (its code is still
    stored, held for the key the record once had) or under the new one.
13. `auth_multi_takes_the_members_back_from_a_definer_by_the_rule_of_set_record`. Three
    definers in turn, each handing the account to the next. The answer with a key under
    code that accepts everything is refused with the rule's text; so is the answer with
    the key the record had before a definer was named, under the id it had then, once
    `verify-k1` holds other code; the answer with keys under the code `verify-k1` and
    `verify-r1` hold now becomes the record, both codes are held, and the key signs.
14. `auth_multi_refuses_one_key_as_two_members_whatever_code_each_names`. On this chain
    `verify-br1` carries the flag (here a module that accepts everything), so a P-256 key
    has two checkers; the key under the second one's code alone is taken and that code
    held. The one key under both ids is refused with `the same key is a member twice`,
    as an account's first record and beside the stored key by the control rule. Then
    `verify-k1` is given other code, and the stored key named again under the id of
    that code, beside itself, is refused. Nothing of it is stored or held. (A definer's
    answer that holds a key twice: 21.)
15. `auth_multi_counts_a_claim_a_transaction_carries_twice_once`. Three accounts under
    the service are the members of a team that needs two of them; the first two have the
    same key. That key's claim is one approval, also where the transaction lists it
    twice (the node takes both proofs), for an ordinary action and for a change of the
    record. With the third member's key it is two, also where it is listed twice.
16. `auth_multi_counts_one_key_once_in_the_accounts_own_transaction_under_whatever_ids`.
    On a chain where a P-256 key has two checkers (as in 14), three accounts under the
    service are the members of a team that needs two of them. The first two have the
    same key, one stored under each checker's id; each is met by its own claim and not
    by the other's. In a transaction of the team that key's two claims (the node takes
    both proofs) are one approval, for an ordinary action and for a change of the
    record; with the third member's key they are two. Then the first member leaves the
    record: the second's claim, listed after the claim of the same key under the other
    id, is still met; and the key under the id no member has it stored with is nobody's.
17. `auth_multi_counts_a_proposals_approvals_by_seat`. A team needs two of three accounts
    under `auth-sig`; the first two have THE SAME KEY, the third another. Beside them a
    member that may only propose and one that may only view. A transaction of the team's
    own signed once with the shared key is refused (`Authorization for team ->
    accounts::getauthof failed`); with the other key beside it, taken. On a proposal:
    the first member proposes, and a send by the third (who signs and pays) is refused
    with `proposal is not approved: 1 of 2 approvals`; the first approving again is
    refused with `already approved`; the second approves in a transaction of its own
    that the same key signs, `approve` answers true, and it is sent. A proposal by the
    member that may only propose carries no approval; ONE transaction that holds the
    first's `approve` and the second's, signed once, answers false and true, and it is
    sent. The member that may only view, the one that may only propose and somebody who
    is no member are each refused with `not authorized: only a member who may approve`.
    The second approves a third proposal; the record is then changed, by a proposal of
    the team, so that the second may only view: its approval is gone from the row, a
    send is refused with `1 of 2`, and it approves no more. The third approves in a
    transaction that carries nine claims, its key the ninth, and the first proposes so:
    both taken. The rows are read for who approved: an approval is its sender's (the
    first and the second; nobody; the first alone after the change).
18. `auth_multi_counts_a_member_teams_approval_by_its_own_proposal_for_the_teams_seat`. A
    team needs two of three: an account with a key, an account with another key, and an
    inner team that needs one of its two members, which are an account with the first
    key again and a middle team whose one member is that account. The first member
    proposes, and the inner team approves by a proposal of its own, made by its member
    by that key: sent by the inner team itself, the row holds the first member and the
    inner team, and the team's proposal is sent. A second proposal of the inner team for
    the same approval ends with `already approved`. The same where the inner team's
    proposal is sent by its member, who pays and is no member of the team; and where the
    middle team, by a proposal of its own, proposes the inner team's approval at the
    inner team: two teams deep, and a proposal made by running a proposal.
19. `auth_multi_counts_an_owned_members_approval_through_its_owner_for_the_owned_seat`. A
    team needs two of three: an account under `auth-sig`, an account it owns (under
    `auth-delg`) and an account with another key. The third proposes; the owner sends
    the owned account's `approve` through `auth-delg::actAs`: the row holds the third
    and the owned account, and the owner then approves as itself (it had not). The owner
    proposes, and the owned account approves through `transact::runAs` by its owner: two
    seats by the owner's one key, and it is sent. The same where the owned account
    approves in a transaction of its own that its owner's key signs.
20. `auth_multi_takes_a_key_in_either_of_its_forms_for_one_key`. Three accounts under the
    service are the members of a team that needs two; the first has a key with its point
    compressed, the second THE SAME KEY with its point uncompressed, the third another
    key. Each of the two is met by the key in the form it has it in (the checker takes
    the proof for either), and the second not by the compressed form. In a transaction
    of the team the key in both forms, with the one signature, is one approval; with the
    third member's key it is two. The key in both forms is refused as two members with
    `the same key is a member twice`, beside the stored key by the control rule and as
    an account's first record. The records keep the bytes they were given.
21. `auth_multi_counts_a_key_a_definer_answers_twice_once`. On a chain where a P-256 key
    has two checkers, a definer answers seven members, two of them needed: a key once;
    one key under the ids of its type's two checkers; the same whole claim twice; and
    one key under an id that is no checker's and then under its checker's. The key
    under two ids is one approval by both its claims, and so is the claim answered
    twice, carried twice. The account goes on: a key answered once with a repeated key,
    the two repeated keys, and the key under its checker's id with a key answered once
    are each two approvals. Given back, the record has four members, each key once, the
    one under two ids by the first and the one under no checker's id by its checker's;
    the code of the keys that stayed is held and none for a member that left. The
    record's key is then met by its own whole claim and not under the id that left.
22. `auth_multi_counts_whoever_pays_for_a_send_for_nothing`. An inner team needs two of
    three accounts under `auth-sig`, each with a key of its own; a team needs all three
    of its members: the first of those accounts, the inner team and the third. The first
    proposes at the team. The inner team's approval of that is proposed by the first and
    approved by the second, and THE THIRD SENDS IT, signs and pays: the row holds the
    first and the inner team. The third then sends the team's proposal, signs and pays:
    refused with `proposal is not approved: 2 of 3 approvals`, the row as it was. Its
    own `approve` is the third seat, and the proposal is sent.
23. `auth_multi_counts_at_most_one_seat_from_a_walk_of_who_stands_behind_whom`. A member
    under `auth-sig` owns an account (under `auth-delg`); the two are the members of a
    team that needs two, of a team that needs one and two for a change of control, and,
    with a third account, of a team that needs two of three. The member, with its one
    signature, asks `transact::runAs` to run as the team that needs two an ordinary
    action, a change of its record and a change of its auth service: each refused with
    `runAs: caller is not authorized`. As the team that needs one: the ordinary action
    runs, and the change of its auth service is refused the same way. Somebody who is
    no member is refused with the same words. Where a walk is enough (a team that needs
    one for a change of control too, one of its members an account that needs no key),
    that member's change of the record through `runAs` passes the walk and is refused
    by the service's own control rule, in the service's words (`changing who controls
    the account needs its control rule`). Then the service is asked as a walk asks it.
    `isAuthSys`: no for the two members of the team that needs two, and for one of
    them; yes for one member of the team that needs one; no for its two members where
    the change of control needs two, and for accounts that are no members; yes for the
    team itself behind itself, and no for that where control changes. `isRejectSys`: no
    for two and for one of the three where two are needed; yes for one where both
    members are needed. Both teams have the service and the record they had.
24. `auth_multi_goes_on_from_a_proposal_as_it_is_after_a_definers_code_ran`. Two teams,
    each with a definer that answers two accounts and itself, two needed, and that ACTS
    while it is asked: told so earlier in the transaction, it withdraws or rejects a
    proposal, as itself, before it answers. The definer proposes; the first member's
    `approve` asks it who the members are, and it withdraws then: `approve` answers
    false, the proposal is gone, and a send finds `no such proposal`. A member proposes;
    the definer rejects while the second member approves: the row holds both votes. The
    definer rejects while the second member rejects: the two are counted together, and
    two of three close it. The other definer proposes at its team and the first member
    approves; the account's own send asks the definer twice (to be let in, and when it
    runs), and the second time the definer withdraws: the send is refused with `no such
    proposal`, the transaction is undone with it, and the proposal stands as it was.
25. `auth_multi_counts_no_approval_of_whoever_a_definers_answer_no_longer_names`. A
    definer answers three accounts, two needed. The first proposes and the second
    approves (`true`). The definer's account is given code that answers the first and
    the third, and nobody sends `refresh`: the third's send is refused with `1 of 2`,
    the row still holds the second's approval, and the second approves no more. The
    definer answers all three again: the same send goes through, by the approval that
    was there.
26. `auth_multi_takes_no_approval_from_an_owner_or_an_owned_account_that_is_no_member`.
    Two teams that need two: in one an account that another owns is a member, in the
    other its owner is. The owner's `approve` where only the account it owns is a
    member, the owned account's where only its owner is, and that one again sent by the
    owner through `transact::runAs`, are each refused with `not authorized: only a
    member who may approve`, and the rows hold the proposer alone. Each then approves
    where it is a member.
27. `auth_multi_takes_a_services_approval_as_that_services_own`. A team needs all three
    of its members: two accounts and a service. The second member calls a service that
    is no member with `approve`: refused, the row as it was. Somebody who is no member
    calls the service that is a member: that service's seat is in the row. The second
    member calls it too: `already approved`, and the second member is in no row.
28. `auth_multi_reads_the_approvals_of_one_proposal_for_no_other`. A member proposes the
    same actions twice at a team that needs two, and the other member approves the
    first. A send of the second is refused with `1 of 2`, before the first is sent and
    after, and its row holds its proposer alone.
29. `auth_multi_takes_nobodys_rejection_for_none_and_counts_a_key_as_a_seat`. A team of
    one account and one key that needs two; a team of two accounts and one key that
    needs two; a team that needs two of three accounts. `isRejectSys` is asked as a walk
    asks it. For the first: no with nobody rejecting, no with somebody who is no member,
    yes with its one account (both seats are needed). For the second: no with one of
    its accounts (the other account and the key are the two that are needed). For the
    third: no with one of the three.
30. `auth_multi_takes_the_accounts_own_rejection_and_asks_every_action_where_none_is_named`.
    Three teams of plain accounts: one of two for a send and both for a change of
    control; one of two for both; one of three for a send and all three for control. The
    service is asked as a walk asks it, thirteen questions. `isRejectSys` with the team
    itself among the rejecters: yes for an ordinary action, for a change of control and
    with no method named; no with somebody who is no member, and with one member where
    one of two is needed. `isAuthSys` with one member behind the first team: yes for an
    ordinary action, no with no method named; yes with no method named for the second
    team, whose control needs one too. The team behind itself: yes for an ordinary
    action, no with no method named, in both teams. One of three rejecting where control
    needs all three: no for an ordinary action, yes with no method named.

THE RUNS BEHIND "SEEN TO FAIL" AND "RUN", for 8 to 30 and for the two scratch runs. Each
is `cargo test --locked --offline -p psinode-native --test system_services -- auth_multi_`
in `rust/node` (or one test's name), against the stored module that is said. A module of
an earlier state is that state's file put in place for the run. A fault is one change of
the service's source made by hand, the module built from it
(`packages/system/MultiAuth/service/build.sh`), the run, and both restored. THE LOGS ARE
THE BUILDER'S OWN AND NOT IN THE REPOSITORY: they are in its scratch folder beside the
worktrees (`tmp/step3i`), and "log 04" below is the file there whose name begins with
`04-`. Of 8 to 30, a claim that names no log has none: not kept. (The runs of 1 to 7,
further down, are of the parts built before `auth-multi`'s; this part names no log for
them.)

How each of 8 to 13 was seen to fail (14 and the fourth key of 12: after them). Run
against the module built from the service as it was before this part (logs 04 and 05):
8, no hold (`held(.., "auth-multi", ..)` false); 9, all six
stored, twice each; 10, the node refused the stored key's proof after the change, `the
claim names code this chain does not hold`; 12, the definer's key under code that
accepts everything approved; 13, that definer's answer became the record. 11 did NOT
fail there: the service compared whole claims before too. It fails, with 10 and 12,
where a fault is put into the service that counts a claim by its key alone (log 10). A
second fault, every key asked for a current checker whether it is in the record or not,
fails 10 alone, where the record is set again with the key as it is (log 09).

14 was run against the module as it was before its rule (the module of 8 to 13; log 16):
the key under both ids was stored, as a first record and beside the stored key, and the
stored key was taken a second time under the id of the code held now. (As first built it
also had a definer whose answer holds the key twice, refused whole; that is 21 now.) The
fourth key of 12 did NOT fail there: the id was asked for the key's own type from the
start. It fails where a fault is put into the service that asks whether the id is that
of ANY checker's code, of whatever type of key (log 20). 15 was run against the module
before its mend (the one of 14; log 21): the claim listed twice approved as two members.
16 was run against the module of 15 (log 25, under the name the test had then): the
key's two claims approved the team's action and its change of the record. (As first
built it also had the two as approvals of a proposal; that part went with the rule by
seat.) Its last case but one, a member's claim listed after the claim of the same key
under another id, did NOT fail there (claims were paired one by one): it fails, alone,
where a fault is put into the service that lets the first claim of a key stand for the
key (log 29).

17, 18, 19 and 22 are the tests of the rule by seat. They were run against the module as
it was before that rule (log 82), in which an approval was kept with keys and no two
approvals counted by the same one key. In 17 the second member's approval by the same
key answered
false and the send was refused with `1 of 2`; the two approvals in one transaction
answered false and false; the approval and the proposal with nine claims were refused
(`the transaction of an approval carries at most 8 claims`). In 18 none of the team's
three proposals could be sent (`1 of 2`). In 19 the owned account's approval through
`transact::runAs`, and the one in its own transaction, answered false (`1 of 2`); the
one through `actAs`, beside the third member's other key, counted there too. 22's steps
passed there, and its reading of the rows failed: an approval's row held more than the
member and the time.

What is the same against that module was seen to fail by a fault put into the service by
hand, one at a time, each built and run (logs 89 to 94, in the order of this list):

- a key counts for every member it meets on the direct path: 17's transaction of the
  team signed once with the shared key is taken (15, 16, 20 and 21 fail with it);
- `approve` does not refuse a seat that approved already: in 17 the first member's
  second approval is taken, in 18 the inner team's second proposal is sent;
- `approve` takes whoever sends it: in 17 the member that may only view, the one that
  may only propose, somebody who is no member and the former approver are each taken
  (and not counted: the count looks at approvers only);
- a former approver's votes stay in the open proposals: in 17 the row after the change
  still holds the second member (the send is refused all the same, by the count);
- an approval is recorded for whoever sent the transaction's first action: in 22 the
  third's own approval is refused with `already approved`; 17, 18 and 19 fail where an
  approval's sender is not its transaction's first sender;
- a member's send counts its sender as an approval: in 22 the third's send of the team's
  proposal goes through, and in 17 the third's send of a proposal with one approval.

20 was run against the module before its rule (log 36): the key in both forms approved
the team's action, and the key was stored in both forms, beside the stored key and as a
first
record. (As first built it also had the two forms as approvals of a proposal; that part
went with the rule by seat.) The library's function has its own test, for each type of
key (`a_key_in_either_form_has_one_compressed_form`, `rust/psibase/src/verifier.rs`).

21 was run against the module of 20 (log 43), in which a definer's answer that holds a
key twice met no claims: its three cases of two approvals were refused, the answer was
not given back (`a member is named twice`), and so the account stayed with its definer
and the last case was refused too.

23 to 28 came with the rule for a walk. They were run against the module as it was
before it, the module of the rule by seat (log 104: 19 of the 21 passed). 23 failed
there as S5 says (what ran is in logs 100 and 101, of the test as first written, which
set down what it saw). 24 failed there: the approval of a proposal that its proposer
withdrew meanwhile answered true, the row was written back open, and the second member
sent it; the account's own send ran a proposal withdrawn meanwhile (log 103). 25 to 28
PASSED there: what they hold was there already, and no test showed it. Each was seen to
fail by a fault put into the mended service by hand, one at a time, each built and run
(logs 110 to 118, in the order of this list):

- the count keeps the approval of whoever is no approver now (the filter by the members
  as they are is taken out of `approvals_of`): 25 fails, alone, where the third member's
  send goes through;
- `approve` goes on from the row it read before it asked the definer: 24 fails, the
  approval answers true and the proposal is sent;
- `reject` does: 24 fails, the row is open still, with its proposer's approval and ONE
  rejection: the definer's, given meanwhile, is lost;
- `sendPreApproved` does: 24 fails, the account's send of what was withdrawn meanwhile
  goes through;
- the approvals of every open proposal of the account are read for each: 28 fails,
  alone;
- `approve` takes whoever sends it: 26 and 27 fail, with 17 and 25;
- an approval is recorded for whoever sent the transaction's first action: 27 fails,
  with 17, 18, 19, 22 and 24;
- `isAuthSys` counts every member a walk found, as it did: 23 fails, alone, at its four
  refusals through `runAs` and at two answers;
- `isRejectSys` does: 23 fails, alone, at one answer.

After these the service was changed once more (the record read again after the definer
where `setDefiner` gives its answer back; words), and 23 was given an assertion of its
own for each step that ran before the rule. The 21 tests pass on the module built from
that (log 123); the faults were not put in again.

29 came with the second reading of the rule for a walk. It was run against the module of
that rule as first built (log 126: 21 of the 22 passed): the answer was yes with nobody
rejecting, with somebody who is no member, and for one account of the team of two
accounts and one key. Each of the two parts of the mended rule has its own answers
there: that a member rejected (the first two), and that a key is a seat (the third). In
the same commit 23's assertions of single steps, which stood after the comparison of its
whole list and so never failed by themselves, were put before it; 23 passed there. The
22 tests pass on the module built from the mend (log 128). No fault was put in by hand
for 29: the module before the mend is the fault.

30 came with the reading of the same rule on the main line. It was run against the
module as it stood then (log 132: 22 of the 23 passed): seven of its thirteen answers
were the other way. The account's own rejection was no, for an ordinary action, for a
change of control and with no method named. With no method named, one member stood
behind the team that needs both for control, and each of the two teams behind itself.
And one of three rejecting, with no method named, where control needs all three, was no.
The 23 tests pass on the module built from the mend (log 135). No fault was put in by
hand for 30: the module before the mend is the fault. The same questions, and the same
two rules through the staged-transaction service, are tests of the service's own on the
main line's branch of this mend: compiled there, not run.

How each was seen to fail. 1, 2 and 7 failed on the services as they were before this
part (a checker that returned nothing: `the claim's code did not accept the proof`; a key
stored with an account's number where an id was expected). 2 and 3 fail with a fault
put into `auth-sig`: a claim counted by its key alone. 3 (its count of three holders), 4,
5 and 6 were run against the modules as they were before the second reading's mends, and
each failed for its reason: the first code had two holders; `setcode` knew no action
`holdCode`; `producers` took the key of the checker that answered `false`; `get_active`
answered the credential for the claim under code that accepts everything. The cases of
the reading's second round were run against the modules as they were before its mends
and failed the same way: a key was settled with code that anybody had put under the
name of a checker the chain lacked; the zero hash was held; `producers` took the
finality key of the checker that answered `false`; a good proof that a key is held was
answered with nothing. The case of the stored size failed against the module that
unpacked the whole row: the row of 42 bytes ended the service with the unpacker's words.
The K1 and K2 refusals are in `auth_sig_keys_and_the_states_of_an_account`, as they were.

Said above and shown by no test yet:

- K3's other two conditions (a zero `codeHash`; a `vmType` that is not 0);
- `credentials`' `checkAuthSys` and `auth-recover` (also their part of K3's flag: for
  `credentials` the flag is shown through `get_active` only), and the three Rust-only
  checkers returning `true` (they run in the tester);
- a checker other than a type's default stored with a key (the only one, `verify-br1`,
  has no Rust build);
- an id carried through a recovery request across a change of the checker's code, and
  through an owner change that takes effect when its pause has passed (the confirmed
  change is shown);
- the packed bytes of a record, pinned as bytes;
- of `auth-multi`: a member that is an ACCOUNT whose own auth service is `auth-multi`
  with a definer (the same function, entered again; not run); a P-384 key (`verify-384`
  has no stored module); a hold taken in a chain's first block, before `init` (shown for
  `setcode` and `auth-sig`); a definer's key counting again under the new id once the
  definer answers the id of the code its checker's account holds now; a `setRecord` that
  is proposed and carried out later (its keys are settled when it runs, by what the
  checkers' accounts hold then);
- of `auth-multi`: a P-256 or P-384 key in both forms (the test's key is K1; the
  library's own test has every type);
- of a definer's answer to `auth-multi` that holds a key twice: one whose numbers
  cannot be met by the keys that stay (its giving back is refused); one of its two
  members a key that may not approve;
- of `auth-multi`'s approvals by seat: an approval that comes by one of the three routes
  that do not ask the member's auth service: its base account, a consent in force, a
  service with the privilege (the staged-transaction service has no stored module here);
- of `auth-multi`'s rows read again: the record's side (`setRecord`, `setDefiner`,
  `inviteMembers` after the members' auth services were asked; `setDefiner` after the
  definer). No stored module is a member's auth service that acts while it is asked;
- of `auth-multi`'s direct path with many members that are accounts: a transaction has 64
  database handles and the Rust `accounts` keeps one for each question it is asked
  (gofractally/psibase#2725, not this service's to mend). In a run on this tree, with
  members under `auth-sig`, each with a key of its own, and two needed, a change of the
  record signed by the keys of the last two members listed went through with 2 and with 3
  members and was refused with `Too many database handles` from 4 on; signed by the first
  two listed it went through at every size tried, 2 to 16; an ordinary action signed by
  the last two went through up to 7 members. (A scratch test that is not in the tree,
  put at the end of `system_services.rs` for the run and taken out: the builder's
  `handles-scratch.rs` and log 95.) Test 17 changes its record by a proposal for this
  reason and no other: that detour goes when the issue is mended;
- of the rule for a walk: the staged-transaction service's side of it. That service has
  no stored module here: `transact::runAs` is run, and `isAuthSys` and `isRejectSys`
  are asked outright, as that service asks them (S5, above);
- `auth-multi`'s own tests, which run in the tester
  (`packages/system/MultiAuth/service/src/tests.rs`, `tests/invites.rs`): MENDED BY
  READING AND COMPILED, NOT RUN. Their `claim(chain, key)` takes the id of the code the
  key type's checker account holds on the test chain, read from the chain's code row as
  a signer reads it, for a transaction's claim and for a member that is a key alike.
  Before, it took the checker account's number, and every `setRecord` with a member that
  is a key was refused by the rule. With the rule by seat two of them changed, by
  reading as well: `a_key_two_members_share_is_one_member_directly_and_two_seats_of_a_proposal`
  (two accounts with one key are two approvals of a proposal, in two transactions and in
  one; one member on the direct path, as before) and
  `what_a_sent_proposal_does_never_depends_on_who_paid_for_the_send` (what a team gives
  by a proposal of its own is the team's seat, read from the rows, whoever paid for the
  send; a member's signature on a send is no approval). With the rule for a walk, by
  reading as well: `a_teams_own_acceptance_does_not_hide_its_members` (it had three
  members' acceptances of a staged change of control meet a control rule of three; now
  the team's control rule is one, its own acceptance is not enough and one member's
  is), and, new, `a_walk_of_who_stands_behind_a_team_is_one_seat` (a member's `runAs`
  and every member's acceptance of a staged action run nothing of a team that needs
  two; the team's own acceptance, by a proposal of its own, does). They cannot be run
  where this part was built: the
  first whole build of the joined tree on the Linux build machine runs them. By reading,
  the packages the tester boots carry the C++ builds of `setcode` (no `holdCode`: every
  record with a key ends there) and of `auth-sig` (not moved to ids: the key of a member
  that is an account), so these tests wait for those two as well ("Before it joins").

The tests' helper `run_naming` puts a transaction to the chain whatever the node said of
its proofs, so that the auth service's own answer shows beside the node's. No node does
that.

The stored modules were rebuilt in the commits that changed their sources (each
`build.sh`). With the checkers' part: `verify-k1` 108,902 bytes (was 108,042),
`verify-r1` 97,955 (97,102), `verify-bls` 137,427 (137,041). With this part: `setcode`
168,565 (was 162,869), `auth-sig` 229,548 (228,039 before the services moved),
`producers` 207,397 (207,002 before the services moved), `verify-bls` 137,711 (its
`verifyPop` answers `true`), and `credentials` 172,851, new among the stored modules
(`packages/system/Credentials/service/build.sh`). With the stored size read from the
head of the row: `setcode` 166,827. None holds a folder path of the machine that built
it. With `auth-multi`'s part: `auth-multi` 305,811 bytes (299,827 built from the service
as it was), new among the stored modules
(`packages/system/MultiAuth/service/build.sh`); no folder path either. With the second
reading's mend of it (one key, one member): 306,074. With a claim listed twice taken
once: 306,327. With one key counted as one approver: 306,513. With an approval that
carries the keys its approver's auth service takes, and through a member team: 311,652.
With a key taken in either of its forms for one key: 312,838. With a key a definer
answers twice counted once: 315,054. (The mend of these words that followed changed
comments of the service's source and no line's number: the module built from it is the
same bytes.) With a proposal's approvals counted by seat, and nothing of keys kept with
them: 306,356. With at most one seat counted from a walk, and rows read again after
code that is not the chain's own ran: 306,922. With a rejection found by a walk taken
only where a member rejected, and weighed against every approving seat, keys included:
307,259. With the account's own rejection taken, and a question that names no method
answered for every action: 307,335.

### 3.4 The signers (the browser's and the terminal's hosts)

BUILT IN PART. Built: the Rust library's readers of the two readings below and its signing
seam (a signer is given each key's id; `rust/psibase/src/checkers.rs`, `rpc.rs`,
`crypto.rs`), and the Rust tools that sign through it: `psibase`, `cargo-psibase`,
`burst-transfer`, `psibase-load`, `psibase-bank`, the mining proxy, the relay's carrier and
the Ethereum relayer. What holds them is not the same for all:

- held by tests: the library (its readers against bytes; reading, signing and sending
  together against a played node), the parsing of `psibase`'s signing options, and
  `cargo-psibase`'s handing of them on to `psibase`;
- compiled, and held by no test of signing: `burst-transfer` (it has no test),
  `psibase-load` and `psibase-bank` (one test each, of another thing);
- compiled only (`cargo check`), no test run: the mining proxy, the relay's carrier, the
  Ethereum relayer;
- not compiled: the deprecated bridge's relayer, changed alike (its manifest names a
  folder this tree does not have).

NOT done: no tool has been run against a node. NOT built: the pages' side (the browser's hosts,
the plugins, the vault's pages, the terminal's vault daemon), which this section was read
twice against by the session that builds them. What the tools do beyond the table is under
"The terminal's tools, as built" below.

No byte of the chain changes here but one path (below): this is
what whoever forms a transaction must put into a claim's 8 bytes, and where it reads them.
It joins the happy-path branch together with 3.2 and 3.3, because a chain of 3.2 takes no
claim that names an account. Which app may attach which proof (row 3) stays by account,
with one added refusal by id (rule 4), unless the owner says otherwise (board ask
`2026-12-25-ea-evidence-by-code-id`).

**Three kinds of claim, three sources of the id.**

| The claim is for | Its 8 bytes are | Who puts them there, reading what |
|---|---|---|
| 1. a key an auth service has stored for the account (`auth-sig`: `owner`, `active`, a prior owner key; a role's keys) | the id stored WITH that key | whoever forms the claim reads the account's record, the pair (`checker`, `key`), and takes its id (`checker`: the 8 bytes of the id, as the record's query answers them; a member `verifier`, an account's name in text, is not read). Never worked out from the checker account's name: the stored id may be of code that account no longer holds |
| 2. a key no auth service has stored: a credential's key, a recovery key, a key proven for the first time (sign-up, an invite) | the id of the code that the key type's default checker account holds NOW (the first 8 bytes of its `codeHash`; the rule `is_current_checker` of 3.3 takes it) | whoever forms the claim reads it from the chain when the transaction is formed, each time |
| 3. a proof an app attaches with a checker of its own (evidence) | the id of the code the checker account the app's plugin NAMED holds now | the HOST, never the plugin: the plugin names an account, as today; the host decides by that account, reads its code's id and writes it into the claim |

**The reading of row 2: `GET /common/checkers`,** answered by every host as the head is
(`GET /common/tapos/head`), to anybody, as bytes, never kept (`no-store`):

```
Checkers = Checker, Checker, ...       16 bytes each, nothing before, between or after
Checker  = account 8 bytes, codeId 8 bytes
```

No count and no length: the answer's size is 16 times the number of entries, and no entry
is zero bytes (answered `200` with the content type all the same). A reader refuses the
whole answer where its size is not a multiple of 16, where a `codeId` is zero, or where an
account is there twice. Two accounts with the same `codeId` are taken (they hold the same
code).

One entry for each account of the table of verifiers (`psibase::verifier`) that is a
verifier of this chain (its code row is there and carries the flag `isVerify`, `codeHash`
not zero, `vmType` 0: the test K3 of 3.3 makes), in the table's order; `codeId` is the first
8 bytes of that `codeHash`. An account that fails the test has no entry: a name of the table
is not enough, because anybody can make an account a chain does not have. A signer takes the
entry of the default checker account of its key's type; no entry: it cannot sign with that
type of key on this chain. It must be readable with no session, because the first claim a
new person signs (sign-up, an invite) is of this row and that person's browser has none. It
says nothing that a signed-in reader could not read from `setcode`. One reading for every
signer: the vault's pages, the sign-in pages, the terminal, the plugins' library. NOT BUILT:
a path of the `common-api` service, which has a C++ build only.

**The reading of row 3:** `setcode`'s query, `code(account)`, members `codeHash`, `vmType`,
made by a signed-in host about the account an app's plugin named. The test there: the row
is there, `codeHash` not zero, `vmType` 0, and no flag (rule 3); the id is the first 8
bytes of `codeHash`. A host that reads a STANDARD checker's id this way, while
`/common/checkers` is not built, asks the flag as well (member `flags`): without it an
account that anybody made under a standard checker's name would be read as one.

The readers of the two are held to one vector file.

**Rules.**

1. For rows 1 and 2 a claim's id is 8 BYTES from where it is formed to the packed
   transaction. The interfaces that carry a key's claim today carry the checker as an
   account's name in text (`verify-service: string` in the Transact plugins' `claim`
   record, and what the `auth-sig`, `credentials`, `auth-recover` and `multi-auth` plugins
   hand in; a role's keys on their way through the host): that member becomes the 8 bytes.
   Nothing on the way turns a name into an id or shows an id as an account's name.
2. For row 3 the member stays the account's NAME up to the host, because the host's rule
   is about accounts (not a key checker; the app's own account or one of its owner's
   package; what the person is shown) and an id names no one account. Only the host writes
   the id. A plugin that handed in an id could show one account and name another's code.
3. **No flag for evidence.** A host does not ask whether the account an app's plugin
   named has the flag `isVerify`. The node reads no flag for a transaction's claim (3.2),
   and the flag says "one of the chain's own verify services" (a standard checker of
   keys, a checker of producers' signatures: 3.3, K3), which an app's checker is not.
   What "a checker of the app's" rests on is the account (the host's rule, unchanged) and
   that it holds code the chain runs (the reading above). The flag is asked where a KEY's
   checker is decided (rows 1 and 2): by the chain's services when a key is settled or
   used, and in what `/common/checkers` lists.
4. **Evidence never names a key checker, by id.** A host refuses evidence whose id is one
   that a key's claim could carry: the ids the standard checker accounts hold now, and
   every id an auth service has ever stored with a key. The second is `setcode`'s table
   of holds (3.3): an auth service holds the code of every id it stores a key with and
   never lets go, so the holds of `auth-sig` and of `auth-multi` are
   that record, and nothing is kept twice. It is the record the owner's page speaks of
   ("the chain keeps that record and only ever adds to it"). BUILT in the Rust `setcode`,
   `auth-sig` and `auth-multi`; the query a host reads it by is NOT built (`setcode`'s query service
   has a C++ build only). Until a host can read it, it holds the ids the standard checker
   accounts hold now and the ids in the sender's own record: that is the whole rule on a
   chain where no standard checker's code has been replaced.
5. **No kept id, no second signature.** An id of row 2 or 3 is read when the transaction
   is formed, every time (the head is read then anyway). A transaction refused because
   its claim's code is gone or has changed is shown as refused; nothing signs again by
   itself.
6. **What a person is shown about a stored key's checker:** the checker account's name
   where the stored id is the id of the code that one of the key type's allowed checker
   accounts holds now; otherwise that the key is checked by code no standard checker
   account holds any more, with the id in the pages' form for code (the fingerprint words
   over its 8 bytes, which are the beginning of the words of the code's hash). No key or
   id a person reads or types is plain hex. The record holds no account beside the id:
   8 more bytes for every key of every account, to show a name that the two readings
   above already give in the usual case.
7. The constant that names `verify-k1` in key DERIVATION (the vault's label) is not a
   claim: it stays the account's number for good. Its two uses part here.

**The places that form a claim** (found by reading; the hosts' session's list):

- Row 1: the `auth-sig` plugin (`signer::claim_of`; it reads the record already); the
  browser host's read of `active { key verifier }` (its fallback to a constant goes); the
  sign-in pages' owner-level transaction (a constant today); the terminal's vault daemon
  (`prepare` names the default checker for every signature today and reads no record);
  a role's keys from the `multi-auth` plugin through the host. A member's key that is NEW
  to an `auth-multi` record takes its id from `/common/checkers`, one that stays takes it
  from the record (3.3).
- Row 2: the `credentials` and `auth-recover` plugins; the vault's sign-up and invite
  pages, which form and sign their own transactions.
- Row 3: the Transact plugin's `evidence`, the broker (carries it by name), the browser
  host's and the terminal client's evidence rule.
- The terminal's tools that sign (`psibase`, the test tools, the Python tests' signer)
  follow rows 1 and 2.

**The terminal's tools, as built** (rows 1 and 2; the choices the table leaves open):

- Whose records are read: the accounts a person names as the holders of the keys
  (`--key-of ACCOUNT`), then the senders of the transaction's actions. For a key a named
  account holds, that record decides and the senders' are not looked at. Two accounts of one
  group that hold one key under different ids stop the signing: one claim names one id.
- What follows from "the named account decides". Where a named account holds a key under
  one id and a sender holds it under another, the tool signs with the named account's id
  and the node refuses that sender's own actions: no id passes both, and the tool does not
  stop. `burst-transfer` signs `root`'s setup and the funder's transfers with one set of
  keys, so there the setup is taken and the transfers are refused. So an account named
  without need can fail a transaction that passes without the option.
- A key one record holds twice under two DIFFERENT ids (as the active key and as a replaced
  owner key): for a transaction whose actions are only `auth-sig`'s `pause`, `freeze` and
  `proposeRecovery`, the id of the replaced owner's role is taken (the roles are looked at
  as owner, replaced owners, active); for any other, the id of the active role (owner,
  active, replaced owners). The order is the tool's, not the service's: `auth-sig` has none,
  a claim holds every role the record stores under the id it names (3.3) and no role
  stored under another id, and one claim names one id. The active key may send none of the
  three, and a replaced owner key nothing else.
- What that choice cannot do. A transaction that mixes an ordinary action with one of the
  three has, for such a key, no single id that passes both: the tool signs with the active
  role's id and the node refuses the transaction; the two go in transactions of their own.
  A key that is in the replaced owner keys twice under two ids is taken at its first
  entry, also where that entry has used its one `pause` and the second has not.
- A key in no record that was read takes the list's id. If the push, or the login of
  `psibase login`, is then refused, the tool says in one more line which key that was and
  how to name its account (`--key-of ACCOUNT`); where accounts were named, that none of
  them holds the key. The line says that the option does not reach a shared account's
  member keys. `psibase`'s pushes, its login and `burst-transfer` add the line; the other
  tools and programs do not.
- Where the list is needed and cannot be read, nothing is signed. The error names the key
  the list was asked for and says that naming the key's account makes the list unneeded.
- The stop for two accounts that hold one key under two ids names `--key-of` as the way to
  say whose record decides (for the other account's own actions see above: no id passes
  both).
- Limits: only `auth-sig`'s records are read. Records of `auth-multi` are not, and naming
  an account does not reach them. A record `auth-sig` still holds for an account that has
  since chosen another auth service is read like any other.

**What the chain offers for this:** the auth service's record with the stored pair (built
in Rust, 3.3); `setcode`'s `code` query (there today); `GET /common/checkers` (not built);
the holds of rule 4 (built in Rust; their query not built).

Tests (hosts): a transaction signed for a stored key whose checker's account has since
been given other code is taken (the stored id is used); a credential's transaction formed
before the checker's account was given other code is refused, shown as refused, and taken
when the person forms it again; evidence whose account holds a copy of a key checker's
code is refused, for today's code and for code a key was once stored with; evidence from
an account with no flag is taken; no interface of rows 1 and 2 carries a checker as text;
the three readers of an id give the vector's bytes.

### 3.5 A service has a claim checked: `call` in the run mode `verify`

BUILT IN RUST: in the Rust node, the flag value, the rules below and the tests at the end
(the ten of this text and one with a real checker); in the Rust library, the one function
that asks and reads the answer (`checker_accepts`), with a stand-in service the node's
tests run (test 12). NOT built: the node program written in C++, which follows this text
(it refuses the flag's value with `Invalid call flags: 3`); the move of the services
named under "Who moves to it". WRITTEN AND NOT BUILT OR RUN YET: the C++ service
library's function (`checkerAccepts`) and its refusal of the value in every other call. A
hard-fork addition: one more value of `call`'s `flags`. No new call of the node and no new
byte of a transaction or a row.

**Why it is needed.** A key is stored with the id of its checker's code (3.3), and that code
need not be what any account holds now. A service that has a signature to check for itself
(a sign-in, a sign-up, a node's own question to a key, a producer's proof that it holds its
key) cannot find an account to call, and where it found one, the account's code could be
other code than the node would run for a transaction's claim of the same id. So the service
asks the node to run the code the id names, by the rules of 3.2.

```
call(sender, service, method, args, argsLen, flags = 3, dest, destSize) -> i64

flags: 0 none, 1 runModeRpc, 2 runModeCallback (as today), 3 runModeVerify (new)
```

- `service` is a code id as a number (3.2). `sender` is the caller's own account, as for
  any call (another sender: the rule of any call). `method` and `args` are the caller's to
  choose: `verifySys` with a packed `VerifyArgs` for a claim; another action of a checker
  where the caller knows it (`verifyPop` of `verify-bls`).
- **What runs.** The code is found by V1 to V3 on the state the caller runs on, as it is at
  the call (a transaction's own writes so far included); loaded by V4 under the limits for
  proofs of that state and the strict profile; entered as in 3.2 with `sender` 0, whoever
  asked. It runs by every rule of 3.2: no account, no flag, no database, the same table of
  what it may ask of the node, calls to verify code by id as itself, the count of codes.
  It cannot tell a service's question from a node's check of a transaction's claim: one
  id, one behaviour of the code. That is not one OUTCOME for the two runs: "What an answer
  means", below.
- **New instances for each such call.** Every code it runs is instantiated for this call
  and let go at its end, so nothing a checker keeps in its memory reaches the next
  question. (The node's check of a transaction's claim does the same for each claim.)
- **What comes back.** As for any call: the size of the value the callee returned, or an
  abort (`-size - 1`, its bytes at the destination; an abort is its first 4,096 bytes,
  point 15). The node decides nothing: `01` is the
  checker's yes, and the caller reads it ("The library's function", below, is how a
  service reads it).
- **An abort made by the code is an answer, not the end of the asking run; nothing else
  is an answer.** The checkers refuse a bad signature by aborting, and a service that
  asks has to be able to say "no" in its own words, to count a failed attempt, or to try
  a second key. So for this value of `flags`, and for no other, an abort that the code
  which was asked made ITSELF (it called `abortMessage`: for itself, or in its turn after
  code it called aborted) is given to the caller as any abort is, and the caller's run
  GOES ON: nothing is aborting, the caller may make any call, and what it does afterwards
  is kept. The code wrote nothing and its instances are gone, so nothing is left half
  done.
  Everything the NODE refuses inside the call ends the run of the service that asked, as
  it ends any run and as a call to an account with no code does: V1 to V4, for the code
  that is asked and for a code it calls; the counts; a trap; memory, the stack, the call
  depth, gas or time used up inside the call; a call of the node the code may not make;
  and code that goes on after it was told of an abort (point 13). None of these is given
  to the caller as an abort. Two of them could not be: time used up, and a producer's
  putting a run off (point 14), are not the same on every node. The others are (a trap,
  the stack, the counts): they end the run because the rule says so, an answer being
  only what the code itself said, and not because nodes would differ.
  So a service that asks code named by another party trusts that code NOT TO END ITS
  TRANSACTION, and for WHAT THE CALL COSTS (the time is the caller's: the code can use
  all that the run is allowed and still answer), and trusts it for nothing else: the code
  reads nothing, writes nothing and reaches no one. (What its answer is worth is another
  matter: "Where the id comes from".) The code can end the run by any of the refusals
  above whenever it chooses, a trap being the shortest, and by using up the room of the
  asker's count (the same place).
  Whether the code aborted, and the bytes it aborted with, are the same on every node:
  they are part of the outcome of a transaction that asked, where an abort was no part of
  any outcome before (`host-api.md`, section 4, which also says how long an abort may
  be).
- **Where it may be made.** From a transaction's run and from a node's own runs (a query, a
  callback, a node-local service). Refused from verify code of either kind (`Can only
  change run mode in a transaction`, the text of the other two values there: verify code
  calls verify code with no flag) and on an index thread (`an index service cannot call
  another service`).
- **What it costs.** The time is the caller's, as for any call: a transaction is billed for
  it, a node's own run is held to its own limit. The codes are counted with the services
  of the caller's run ("The count", below). The call depth goes on from the caller's.
- **Nothing is recorded.** Unlike the two other values, the answer is the same on every
  node, so a block carries nothing for it.

**The count.** (`service-count.md` has it among the other counts.) Every code such a call
runs, the code that is asked and each code it calls by id, is counted in two places
before it is looked for:

1. In the call's own count. It starts at nothing with each such call and is held to
   `numExecutionMemories` of the limits for proofs as they are at the call (at most 64),
   as the check of a transaction's claim is. No room: `exceeded maximum number of running
   services`.
2. In the group of the service that asks. That is the execution's own group where the
   service runs in the execution's own mode, and the group of the other run modes where a
   transaction called the service in one of them. An id is counted there ONCE IN AN
   EXECUTION, however often it is asked or called, and it stays counted when the call
   ends (the instances do not stay). The names the group has entered and the ids counted
   for it are together at most the group's limit: `maxServicesPerTransaction` for a
   transaction's own group, the node's bound for every other. No room: the words the
   group's count has for a service, `service limit exceeded: at most N services in one
   transaction` for a transaction's own group, `exceeded maximum number of running
   services` for every other.

The first is asked first. A code refused by either is counted in neither. A service the
run enters is held to the same sum: once names and ids together are at the limit, no new
service is entered and no new id is run, and what was counted is called or asked again
freely. An id and an account's name are counted apart, even where the numbers are equal.

So: no call has more instances than the limits for proofs allow, nor more than the room
its group has left; a group's instances and those of its open call are never more than
the group's limit; and one thread of a node never has more than the 128 instances that
`service-count.md` gives the two groups ("The ceilings"). The service that asks is
counted itself, so one call runs at most one code less than its group's limit: 63 at the
largest limit, where the limits for proofs alone would allow 64. No constant, table or
assertion changes; the pool's own check of the 128 now sees the instances a call keeps
aside, which it did not. For a transaction's own group the count is a consensus number,
as the count of its services is: every node makes the call and counts the same.

The codes that the asked code calls are counted in the group as well as the asked code
(decided in the building: a code that calls whatever id it is handed would otherwise
stand for any number of codes under one count). So the number of different codes one
execution can have run, and so compiled, by asking is capped as the number of services it
can enter is: by the same limit, and they share it.

**What an answer means.** The code behaves alike wherever it is run, but a service's
question is not the node's check of a transaction's claim of the same id, and the two can
end differently:

- the state: here the code is found, and the limits for proofs are read, on the state as
  it is at the call; a transaction's claims are checked on the state at the start of the
  block (3.2). Code that is stored or removed, an id that is bound, limits that are
  written in between: each can make one run and refuse the other;
- the stack and the call depth go on from the caller's here (point 5), and a claim's check
  starts with all of both: a run can end here by `stack overflow` or by the depth and go
  through there;
- the count: here the room of the caller's group counts as well;
- the arguments are what the caller packed; the node packs a claim's own.

So "my question was answered yes" does not mean the node will take a transaction's claim
of that id, and a refusal here does not mean it will refuse one. A service that decides by
a transaction's claim reads the claims the node has checked (3.3); a service that asks
decides for itself, by the answer it was given at that moment.

**Where the id comes from.** The node runs whatever stored code an id names, and code that
accepts everything is one upload away (3.3). So the answer is worth exactly as much as the
caller's reason for asking THAT id, and a service that has a key checked asks the id the
chain's record gives for the key at the time of asking:

- for a key a service stored with the id of its checker's code: the id stored beside the
  key (`auth-sig`'s record of the account's key);
- for a key no service stored: an id that `is_current_checker` accepts for the key's type
  (3.3, K3), which reads the chain's state as it is then.

Never an id handed in by whoever makes the request, on that requester's word. A node-local
service reads the id from the chain's state each time it asks; it does not keep an id in
its node-local data, where nothing replaces it when the chain's record changes.

The id decides more than the answer. The asked code decides how many places of the
asker's group one call takes: each new code it calls stays counted there ("The count"),
so a call takes from no place (its id was counted already and the code calls nothing
new) up to all the room that is left. After a call that was
answered, the asker's next new service or new id can therefore be refused, and its
transaction fails; the asker cannot see how many places a call took and cannot bound it.

**The library's function (Rust; the C++ library has none yet).**
`checker_accepts(id, signed_hash, key, proof) -> bool` (`rust/psibase`, beside the rules
for verifiers) is the one way the library makes this call. It forms the claim of the key
with the id, packs `VerifyArgs`, calls `verifySys` of the code with the flag value 3 as
the calling service, and answers `true` only where the call returned with EXACTLY the one
byte `01`. An abort by the code, no value, `00`, `01 00`, any other value or size: `false`.
It reads the answer into a buffer of its own, zeroed for each question, and goes by the
full size the node states, so a longer value cut to the buffer is not taken and an abort
whose first byte is `01` is not taken. The node's refusals end the caller's run and never
come back as `false`.

No other way of the library reaches the value 3: `call` and `call_into`, and with them
every typed wrapper of a service's actions (whose reading of a returned `bool` is the
ordinary one), abort where they are handed it (`the run mode verify is asked through
checker_accepts`). (The raw import `native_raw::call` is the node's call itself, `unsafe`,
and takes any value: it is not a way of the library's, and a service that uses it reads
the answer on its own account.) A service that asks another action of a checker than
`verifySys` (`verifyPop`) has to wait for a function of its own for that action; none is
built.

**Settled in the building.** The text above left these open. Each is decided by what 3.2
and a call of any kind already do.

1. **The checks of the call, in their order.** On an index thread the service pays the
   gas of a call and of the bytes of its arguments, as for its one call, and the node then
   asks whether this is that one call, which it answers itself: `open` of the service
   `db`, and with no flag. A call with the flag value 3 fails the first of the two, or
   the second where the id's number and the method happen to be those, and is refused
   with the text above; nothing else of it is looked at (not the sender, not the id).
   Everywhere else: a caller that was told of an abort makes no call, as always; room on
   the stack and the chain's call depth, as for any call; the flag (from verify code of
   either kind: the refusal above); the sender (the rule of any call, `service is not
   authorized to call as another sender` without the privilege: it is held to it although
   the callee is not told who asked); V1, V2, V3; the limits for proofs are read; the
   count, in its two places; V4; the entry.
2. **The texts of V1 to V3 are 3.2's, word for word**, though no transaction's claim is
   there: `a transaction's claim names no code`, `the claim names code this chain does not
   hold`. Code the callee calls and the chain does not hold: `verify code calls code this
   chain does not hold`. The count: the two texts under "The count". V4: the engine's
   words.
3. **The flag is the value 3, not a bit.** 4 and above stay `Invalid call flags: N`.
4. **The limits for proofs are read at each such call**, from the state as it is then: all
   of the row (what a module is admitted and compiled under, the stack, the call's own
   count). An execution's own limits are read once, at its start (`service-count.md`,
   which names this exception); "of that state" above is taken to mean the state at the
   call, so a transaction that wrote the row is held to what it wrote in its later calls
   of this kind. The limit of the caller's GROUP is the execution's, read once.
5. **The stack.** The callee has the stack the caller has left after the call's own charge,
   or the `max_stack_bytes` of the limits for proofs where that is less. The call depth
   goes on from the caller's, as said. So the callee may be stopped here where a claim's
   check would let it go on (`stack overflow`, `call depth exceeded: at most N nested
   calls`): that is the node's refusal and ends the caller's run. It cannot ask how much
   it has of either, so the one behaviour holds for every run that ends.
6. **Handles.** What the caller had exported for its next call is dropped when this call is
   made and reaches no one, as with the two other values. The callee has no handle to
   export, so the caller imports an empty list after it.
7. **The value that comes back** is the callee's by "The entry" of 3.2: the last
   `setRetval` of its own action, one made in its start function or in `start` included.
   Nothing returned: `call` answers 0.
8. **Inside a call of the two other values** (a service that a transaction called in
   another run mode asks): allowed, as in a node's own run. Nothing more is recorded: its
   answer is part of what the outer call returns, which a block carries already. Its
   codes are counted in the group of the other run modes.
9. **No token.** A service's question is run every time. The node's shortcut of 3.2 is
   for a transaction's claim alone.
10. **The trace** (where a node keeps one) has the callee's action in the caller's, as any
    called action is: `sender` 0, `service` the id as a number, the method and the
    arguments as the caller gave them; where the code aborted, the action has the abort's
    text as its error, in a run that may have none.
11. **After the call the caller's run is what it was**, however the call ended: its mode,
    its own instances (those of calls in the two other run modes included), its limits,
    and what the node keeps of the run (that the code of a claim made a call is kept of a
    claim's run, not of the caller's). Its count has the ids of the call more. The node
    restores all of it in one place that every end of the call passes, a failure that a
    node drops included (a node that applies a block drops the failure of a call in the
    callback mode: the transaction goes on there, as itself).
12. **An abort inside the call is the call's.** While the call is open, an abort is told
    to callers as in any run: code that the asked code called aborts, the asked code is
    told, and may only abort in its turn. When the call ends, what it was told of aborts
    is forgotten with it: the service that asked is told of the asked code's abort as of
    an answer, goes on, and an abort later in its run begins there and not at the answer.
    The bytes of an answered abort are the caller's result as the bytes of any call's
    answer are: written to its destination, and its result for `getResult` until its next
    one. Beside those the node has their words in the trace of the call, where it keeps
    one (point 10), and nowhere else: no later abort is named by them.
13. **The asked code goes on after it was told of an abort.** That is the node's refusal,
    not an abort of the code's, and it ends the run of the service that asked, as every
    refusal of the node does (the principle at "An abort made by the code is an answer").
    The service is told of an abort only where the asked code itself aborted. The texts:
    where the code returns, or makes a call of the node other than `abortMessage` and
    `emitEvent`, the node ends it as it ends any service that does (`a service went on
    after it was told of an abort`); where it sends an event for the user interface,
    which a service that was told may do, it is refused as verify code is refused every
    event, by its mode and with that text (`events can only be emitted by a transaction`,
    3.2's table). The same holds at every depth of the call: for a code under the asked
    code that goes on after a code it called aborted. Where such a code goes on by a call
    of the node it is stopped at that call. Where it goes on by RETURNING, one check
    alone stops it, the one made where its caller's `call` returns: the asked code would
    otherwise be handed a value, could abort for itself, and that abort would be an
    answer to a service whose run the rule ends.
14. **A producer that defers.** Where a node that produces has put the run off (its code is
    not ready), no abort is told to any caller, as before: the run is given up and made
    again.
15. **An abort is its first 4,096 bytes** (`MAX_ABORT_BYTES`; `host-api.md`, section 4,
    has the rule). Since an abort can be an answer, how long one can be is a number every
    node has to have, and there was none. The node cuts where it takes the bytes from the
    service that aborts, so there is one place and one rule for every abort, an answer or
    not: what a caller is told and given and what `getResult` holds are the same at most
    4,096 bytes, and what a trace shows is their words (a character the cut divides,
    like any byte that is not UTF-8, is a replacement character there, so the words can
    be up to three times as long as the bytes). The cut is by bytes, in the middle of a
    character where one lies across byte 4,096. An abort is not refused for its length.
    It is refused, as before, where the range the code states is not wholly inside its
    memory: the node reads the range before it cuts, so such an abort is the node's
    refusal even where its first 4,096 bytes are inside, and for the value 3 that is the
    end of the asker's run where a range inside the memory would have been an answer.
    A packed error longer than 4,096 bytes arrives cut, and what arrives does not
    unpack: code whose askers read its errors keeps them to 4,096 bytes. With the
    number, whether a call ended in an abort is carried beside the size of its answer;
    it was read from the sign of a 32-bit number formed from the size, which took a
    value of 2^31 bytes or more for an abort, for a call of any flag. (In the alloc form
    such a value still reads as an abort to its caller: `host-api.md`, section 1.)

**Open: found in the building, not settled by it.**

- **Compiling is outside the caller's time.** A code the node does not hold compiled for
  the limits for proofs is compiled when a call needs it, and that is unbilled and outside
  any time limit: exactly as for the first entry of any service by its account, and as
  3.2 says of a claim ("What bounds a claim's run"). A query can cause it, as a query
  that calls services can. What one execution can cause is capped by "The count": as many
  different codes as it could enter services. What stands, and is not of this part: a
  thread keeps 128 compiled modules and the process's map starts over at 4,096, so
  executions that between them ask for more codes than that make a node compile the same
  code again and again; the limits for proofs are one more set a code is compiled for.
  Metering the time of compiling is not built here. Step 4's `setup` is written for a
  claim; it has to cover this way in too. Until then this is one more reason the branch
  does not go on a chain that takes strangers' transactions.
- **The second half of test 6 passes without this part**: an index service was refused
  every call but its one already. The test holds the text and the place of the check.

**What a hostile service can do with it.** Run stored code that can read nothing, write
nothing, call nothing but other such code, and learn nothing about who asked; within the
time the service's own run is allowed and pays for (but see "Compiling", above), and
within the count of its own services. It can do most of that by bringing the same code as
its own. What asking by id gives beyond that: the code runs under the limits for proofs
and the strict profile and not under those the service's own code has; it is entered with
`sender` 0 and its own id, at any method the service names, as the node enters it; it has
new instances each time; and its abort does not end the service's run. What the service
gets is the answer the code gives, which is the node's answer for a claim only as far as
"What an answer means" says.

**Who moves to it. NOT BUILT, none has moved.** Each asks through the library's function,
with an id from the chain's state at the time of asking:

| Who | What it has checked | Where its id comes from |
|---|---|---|
| sign-in (`RTransact`'s sign-in, and its check of a kept key) | that the request is signed by a key of the account | the id stored beside that key in the record of the account's auth service (`auth-sig`), read when the request is checked |
| sign-up (`XSignup`'s list write) | that the request is signed by the key it brings, which no service has stored | an id `is_current_checker` accepts for the key's type (K3) |
| the node's own keys (`XKeys::askAs`) | a signature by a key the node holds | an id `is_current_checker` accepts for the key's type (K3), read from the chain's state when it asks: not an id kept with the key in the node's own data |
| node administration (the administrator's key) | that a request to administer the node is signed by the administrator's key | the same: a current checker of the key's type by the chain's state when it asks, never an id kept in node-local data or sent with the request |
| `Producers`, with step 5 | a candidate's proof of its key, and `verifyPop` | the id it settles for the key as `auth-sig` does (3.3); `verifyPop` needs a function of the library for that action |

`XRun::verify` posts a run in the mode `verify` already: its action's `service` becomes
the id, as the node's pre-check has it (3.2).

Tests (Rust node, `native_functions`; the caller is the conformance module under its
account, or a small module written as text; the callees are small modules written as
text, or the conformance module named by the id of its code). 1 to 7 were written before
the node had the value and seen to fail without it, at their first question, because the
node refused the value (`Invalid call flags: 3`); in 6 that was verify code being told
that text and not the one of a run mode. 8 and 9, and what the second round changed in 1,
7 and 11, were written before the two rules they hold ("An abort made by the code is an
answer", "The count") and seen to fail on the node as it was: said with each. The second
function of 9 was parted from the first after the rule was built, and 10 holds what the
node did already: each of their parts was seen to fail by a fault put into the node (the
table after the list). 12 was seen to fail by faults put into the library (the second
table). 13 was written before the node kept an abort to its first 4,096 bytes and seen to
fail on the node as it was (said with it); what it and 11 hold of `getResult` the node
did already, and that was seen to fail by a fault (the table). 14, and what the third
round added to 8 (the event) and to 12 (the claim's `service`), hold what the node and
the library did already: each was seen to fail by a fault (the tables). So do 15 and
what the fourth round added to 8 (the code under the asked code) and to 13 (what the
code inside the call was told, the character across the cut, the range): each was seen
to fail by a fault (the last five rows of the table).

1. `a_service_has_a_claim_checked_by_the_code_an_id_names`: a checker that reads its
   proof answers `01` for a good one, `00` for a bad one, two bytes, or nothing, and the
   caller is given each as it is; the checker's abort reaches the caller as `-size - 1`
   with its bytes and the caller's run is taken; a caller that aborts in its turn ends
   its run with its own text, and one that goes on and returns is taken. (Before the
   rule: the run ended with `a service went on after it was told of an abort: no`.)
2. `the_code_a_service_asks_sees_no_sender_and_its_own_id`: the conformance module, asked
   by its id, returns the words it was entered with (op 8): `sender` 0, its id, the
   caller's method and the size of the arguments; the same for a caller with the
   privilege that names another sender, and in a node's own run; a caller without the
   privilege that names another sender is refused. The trace has the same action.
3. `the_checks_of_a_claims_code_end_the_run_of_the_service_that_asks`: the zero id, an id
   never bound, code that was removed, code of `vmType` 1; a module the limits for proofs
   do not admit; a checker that calls another with room for one code, and with room for
   two. Each ends the caller's run with the node's text and not as an abort. On the state
   at the call: code stored, code removed, and limits written earlier in the same run.
4. `the_code_a_service_asks_is_held_to_what_verify_code_may_ask`: a caller with the
   privilege, in a transaction and in a node's own run: the callee is refused each call
   of 3.2's table that the conformance module can make, imports no handle where the
   caller had exported one (the same callee called with no flag imports it), and calls
   its own id with no flag. After the call the caller opens a database and writes as
   before, reads the clock in a query, and calls an account it had not called. The same
   for a caller that a transaction called in another run mode (point 8): after the call
   it is in that mode and among its own instances.
5. `each_call_in_the_run_mode_verify_has_new_instances`: two calls in one run to code that
   counts its entries in its memory and in a global: both see 1. Inside one call the same
   code entered twice sees 2 (one instance for the whole call), and the call after sees 2
   again, not 4.
6. `verify_code_and_an_index_service_cannot_ask`: from the code a claim names and from a
   listed verify service, with the text of a run mode; on an index thread, with its text.
7. `a_block_with_a_call_in_the_run_mode_verify_replays_the_same`: a `transact` written as
   text asks in its `processTransaction` and stores what it was told. A node that applies
   the blocks comes to the same block ids and the same row as the node that produced
   them, and the blocks hold no subjective data for the transactions. The last block's
   transaction is answered an abort and stores it: it is in the block, and the node that
   applies the block stores the same. (Before the rule: the producer could not put that
   transaction in a block.)
8. `an_abort_by_the_code_a_service_asks_is_an_answer`: told of the abort, the caller
   writes a row and returns, and the row is there; the same with a second question that
   is accepted and a third that is refused again; an abort with no bytes, and one made
   in the code's start function; in a node's own runs; the trace has the abort's text at
   the call, in a run with no error. After an answer, the abort of an ordinary callee
   names itself and not the answer, and the caller's own abort has its own text and
   cause. Point 12: the asked code aborts in its turn after code it called did, and the
   caller is told its bytes and goes on. Point 13: the asked code returns, or makes a
   call of the node, after it was told: the run ends with the node's text. It sends an
   event for the user interface after it was told: the run ends with the text of its
   mode (`events can only be emitted by a transaction`), the same as when it was not
   told; an event of another kind after it was told is going on. One call down: a code
   UNDER the asked code returns after it was told, and the asked code then aborts for
   itself: the run ends with the node's text, `no` named, and the service is not
   answered that abort. A trap in the
   code, and a write to memory it was refused: the run ends, with the engine's text.
   (Before the rule, at its first run: `a service went on after it was told of an abort:
   no`.)
9. `the_codes_a_service_asks_are_counted_with_the_services_it_enters`: with room for 16,
   15 names and an id are taken and a new service is then refused with the transaction's
   words; a service already entered and an id already asked are free; an id asked twice
   counts once and a second id counts; 16 names leave no room for an id; a code that
   calls a second needs room for two, and both stay counted; the call's own count is
   asked first; in a query the node's bound and its words. (Before the rule: the 17th
   was taken.)
   And `two_groups_and_the_codes_they_ask_have_no_more_than_128_instances` ("9 at 64" in
   the table): the same at the largest limits a chain can have (64 for a transaction, 64
   for the other run modes, 64 codes for a proof). 64 services entered by a transaction,
   64 in another run mode, and there one call that runs 64 codes (a code that calls 63
   others): refused at the call's first code. A service by itself asks a call of 63
   codes: taken, and a new service is then refused; a call of 64 codes: refused at the
   last of them, inside the call. 64 and 64 entered and one id asked, on either side:
   refused. 63 and an id on each side: the run is taken, and one code more on either side
   is refused. (Run against the node as the first round left it, the first of these went
   through: 64 and 64 and the 64 of one call, 192 instances at once in a context that has
   room for 128.)
10. `a_call_in_the_run_mode_verify_leaves_the_callers_run_as_it_was`: after a call under
    limits for proofs of one page the caller enters a new service of two pages; a node
    that applies a block makes a call in the callback mode in which the question is
    refused, drops the failure, and the transaction then enters that service, asks and
    writes; the run of a service whose asked code made a call has no mark of it; a
    recursion that has room in the caller's stack is stopped by a smaller
    `max_stack_bytes` of the limits for proofs; a value set in the start function, or in
    `start`, is the answer, and the last value set counts.
11. (beside the ten, in `system_services`)
    `a_service_has_a_signature_checked_by_the_code_of_verify_k1`: an account without the
    privilege asks the stored code of `verify-k1`, by its id, about a real signature: `01`
    for the signature of the hash by the key; for another hash and for a changed signature
    it is told of the checker's abort (`-18`, the first bytes of `signature invalid`) and
    its run is taken. (Before the rule: `a service went on after it was told of an abort:
    signature invalid`.) The abort's bytes are then the account's result: it gave room
    for 8 of the 17, and `getResult` states the 17 and has those after the 8th.
12. (in `system_services`) `the_library_asks_a_code_and_takes_only_true`: the stand-in
    service (`rust/node/conformance/asker`, built with the Rust library; its module is
    stored with the node's test data) hands a question to `checker_accepts` and returns
    its answer, for codes that return `01`, `00`, `01 00`, `02` and nothing, and for
    codes that abort with the byte `01` and with a text: true, and false six times. Two
    questions in one action, the second after an abort, after a `01` and before one: each
    has its own answer. The stored code of `verify-k1`, asked about a real signature:
    true; false for another hash, for a changed signature and for the key named as one of
    another curve. The claim the library forms names the code that is asked: a code that
    accepts only where the `service` of the claim in its arguments is the id it was
    entered as accepts the library's question, and returns nothing where the test puts
    another number there, or the number of the account that asks. (`verify-k1` does not
    read that field, so nothing held it.) An id bound to nothing ends the service's run
    with the node's text.
    The library's `call` and `call_into`, handed the value 3, abort.
13. `an_abort_is_its_first_4096_bytes_and_no_more` (point 15): code that aborts with as
    many bytes as it is asked for. For 4,097 the service is told of 4,096 (`-4097`) and
    has the first 4,096 at its destination and nothing after them; for exactly 4,096,
    and for 4,095, all of them; for 40,000, the first 4,096. A value of 4,097 bytes that
    a code returned is not cut. A code inside the call that passes on what it was told
    passes on 4,096. After a call with room for 8, `getResult` states 4,096 and has
    them, read from the start and from near the end, and the trace has the same 4,096 as
    the call's error. An abort of 17 bytes into room for 8: `getResult` has the rest.
    And the service's own abort of 4,097 bytes ends its run with the first 4,096 as the
    error, and with a service's cause. (Before the rule, at its first question: told of
    4,097, `-4098`.)
    Added by the second reading. The code inside the call says what it was TOLD, in an
    abort of 24 bytes: `-4097`, the last 8 of the 4,096 bytes, and 8 bytes after them
    that nothing wrote (what it passes on would be cut to the same bytes whatever it had
    been told). The cut is by bytes: an abort whose bytes 4,096 and 4,097 are the two
    bytes of one character is told as 4,096, the first byte of the character is the last
    byte given, and the trace has the words, 4,095 bytes and a replacement character.
    The range is read before the cut: an abort of the 4,096 bytes that end where the
    code's memory ends is an abort; of 4,097 from the same place, the node's refusal
    (`host span is outside linear memory`), which ends the service's run.
14. `an_id_and_an_account_of_one_number_are_counted_apart` ("The count": an id and a
    name are counted apart): an account whose name is the number of the id of a code.
    Called, it answers nothing; the code, asked, answers `01`. With room for two, the
    service that runs and the account leave no room for the id, and the service and
    the id none for the account; each of the two by itself is taken twice over. With
    room for three both are taken, each is then free, and a service the run has not
    entered is refused.
15. `the_abort_maximum_is_the_tables` (in `tests/host_api_table.rs`; point 15): the
    number the node cuts an abort at is `MAX_ABORT_BYTES` of `host-api.json`, the table
    both node programs build from.

Faults put into the node after the change was committed, one at a time, each caught by
the test named and by no test of another thing but where said. The first ten rows are the
first round's. Nine of them were put again into the second round's code and caught as
before; the tenth is of a line that is gone (the caller's count is no longer set aside
for the call). The rows after them, down to the value set while a code starts, are the
second round's, each run with the tests 1 to 12 in place. The nine rows after those are
the third round's (the largest abort, and what a second reading found held by no test),
each put into the code as it was then and run against both test binaries. The last five
rows are the fourth round's (what a second reading of the third round found held by no
test), each put in by hand and alone into the code as it is now, and run against the
test binaries. The rows of a round were not put again into the code of a later one.

| The fault | Caught by | With |
|---|---|---|
| the instances of one such call are kept for the next | 5 (and 4) | the counts 1, 2, 4, 6, 7 where 1, 1, 2, 2, 1 are right |
| the caller's exported handle is left for the callee | 4 | the callee imported handle 0 |
| the callee is told who asked | 2 | the caller's account where 0 is right |
| V1 to V3 are not made for the code that is asked | 3 | `verify code calls code this chain does not hold` for the zero id |
| verify code may ask | 6 | the call was made and answered `01` |
| the answer is recorded in the block, as for the two other values | 7 | the block held `01` as subjective data |
| the node refuses an answer that is not `01`, as V5 does | 1 (and 2, 4, 5, 7, 10) | `the claim's code did not accept the proof` for the checker's `00` |
| the caller's limits stand in place of those for proofs | 3 (and 10) | a module of two pages ran where the limits for proofs admit one |
| after the call the caller is among the transaction's own instances | 4 | `Invalid bucket`: its handle was closed in another instance |
| after the call the caller is held to the count of the limits for proofs (the first round's code only) | 4 | `service limit exceeded: at most 1 services in one transaction` |
| an id is run for a service whatever room its group has | 9 and 9 at 64 | 16 names and then an id were taken; a service by itself had a call of 64 codes run. (64 and 64 and a call of 64 codes was still refused: by the pool's own check, next row) |
| the same, and the pool's check does not see the instances a call keeps aside | 9 at 64 (and 9) | the run of 64 and 64 and 64 went through |
| the ids asked do not count against the services a run enters | 9 and 9 at 64 | the 17th was entered; a service was entered after a call of 63 codes |
| the count is given back when the call ends | 9 and 9 at 64 | the same two |
| the names the caller's group had counted are lost with the call | 9 and 9 at 64 | the same two |
| an id the group has counted is asked for room again | 9 | an id asked a second time, at the limit, was refused |
| the call's own count is not asked | 9 and 3 | a code that calls a second ran with room for one |
| after the call the caller is still told of the abort inside it | 8 | `a service went on after it was told of an abort`, after the nested abort was answered |
| where an abort began is kept from the call | 8 | the later abort was named `no`, the answer, where `b` is right |
| asked code that returns after it was told of an abort is not stopped | 8 | the caller was answered and went on |
| every failure of the asked code is told to the caller as an abort | 8 and 3, 4, 6, 9, 9 at 64, 10 | the zero id, a refused module, the count's refusals and the refusal of asked code that asks in its turn were answers, and the runs went on |
| after the call the caller runs under the limits for proofs | 10 | `native WASM exceeds max_pages: 2 is more than 1` for the service of two pages |
| the asked code has all the stack its caller has left | 10 | the recursion of 10,000 ran |
| the caller's context is not given back where the call was refused | 10 | the same text on the node that applies the block, after the dropped failure |
| that the asked code made a call is kept of the caller's run | 10 | the mark was set |
| a value set while a code starts is dropped before `called` | 10 (and 3.2's test) | answered nothing where `01` is right |
| the node keeps one byte less of an abort than 4,096 | 13 | told of 4,095 (`-4096`) for an abort of 4,097 bytes |
| an abort of exactly 4,096 bytes loses its last byte | 13 | told of 4,095 at the question of exactly 4,096; the question of 4,097 passed |
| only what a caller is told is cut, and the trace keeps all of an abort | 13 | the call's error in the trace had 4,097 bytes |
| the bytes of an abort are not left as the caller's result | 13 and 11 | `getResult` stated 0 and had nothing, where 4,096 and 17 are right |
| the abort of code that was asked is said to be a value | 13 and 1, 7, 8, 11, 12 | `4096` where `-4097` is right; `2` for the abort `no`; the library took the abort with the byte `01` for a yes |
| an id is not counted where its group has entered an account of its number | 14 | with room for two, the id was run after the account |
| an account is not counted where an id of its number was run for its group | 14 | with room for two, the account was entered after the id |
| an event for the user interface is held to the check of going on | 8 | `a service went on after it was told of an abort: no` where the text of the mode is right |
| a code that was told may send its event whatever its mode | 8 | the event was taken, the code aborted in its turn, and the service was answered and its run taken |
| the table of numbers states another maximum than the node's (4,097) | 15 | `4097` where the node has `4096` |
| a service that returns after it was told of an abort is not stopped where its caller's `call` returns | 8, at the code under the asked code and nowhere else | the run was taken: the asked code's own abort (`o`) was an answer. The asked code that itself returns was still stopped, and no other test of the two binaries failed |
| an abort is cut at the end of its last whole character | 13 | told of 4,095 (`-4096`) for the abort with a character across byte 4,096 |
| the cut is made where an abort is an answer, not where it is made | 13 | the code inside the call reported `-4098` and the 4,097th byte after its 4,096; what it passed on was cut to the same bytes as before |
| the length an abort states is cut before its range is read | 13 | the abort of 4,097 bytes that ends one byte past the memory was an answer, where the node's refusal is right |

Faults put into the library after the function was committed, one at a time, the stand-in
service built again with each. Each was caught by test 12, at the question named:

| The fault | Test 12 saw |
|---|---|
| a longer answer, cut to the buffer, is taken | `true` for `01 00` |
| the bytes of an abort are read as a value | `true` for the abort with the byte `01` |
| any byte but `00` is a yes (the ordinary reading of a `bool`) | `true` for `02` |
| any value returned is a yes | `true` for `00` |
| no value is a yes | `true` for the code that returns nothing |
| the buffer is kept from one question to the next, and a value of no bytes is read from it | in one action, `true` for the code that returns nothing, asked after a `01` |
| `call` takes the value 3 | `byCall` was answered `01` and returned |
| `call_into` takes the value 3 | `byCallInto` was answered `01` and returned |
| the hash that was signed is not handed on | `false` for the real signature |
| the claim the library forms names no code (its `service` is 0) | `false` for the code that accepts only a claim that names it |
| the claim the library forms names the service that asks | the same |

(The zeroed buffer has no fault of its own that a test can see: while the size is read
exactly, the one byte that is read is one the node wrote. So it is faulted together with
a reading that takes a value of no bytes.)

Not tested: the call depth going on from the caller's (the same counter as for any call);
the time being the caller's, and a run that times out inside such a call; gas, which only
an index thread counts and where the call is refused; a producer that defers (point 14);
the pool's check of 128 by itself (no run reaches it while the count is in place: the
table has it with the count taken out); that abort or value is not read off a size
(point 15: only an answer of 2^31 bytes or more differs, which takes a module of 32,768
pages and an answer of 2 GiB, and an abort can no longer be that long).

Held by no test, because no test could fail without it. That the caller has its figure
of the stack back after the call: the host function `call` gives it back, as after any
call, and the node sets the figure again from the engine's own at every `call`, so
nothing reads what a call left. The library's zeroed buffer by itself (above). And that
the bytes of an answered abort are taken out of the node's record of the last abort
rather than copied: every abort writes that record before anything reads it.

## Steps 3 to 5, in outline (each is written out here before it is built)

- **Step 3.** Native table 31, the node's alone: code id to full hash (3.1 above, built in
  the Rust node). A claim names its checker by id: 3.2 above for the node, 3.3 and 3.4 for
  the services and the signers, 3.5 for a service that has a claim checked for itself.
  Code is one Brotli stream whose uploader states what it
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
