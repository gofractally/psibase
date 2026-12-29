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
| 4 | Verify runs metered; the budget enforced and billed | written out ("Step 4", below). Built in Rust: the engine's count and its vectors, the standard checkers measured under it, the record of the pair (native table 32), what a signer states for a check by each measured verifier and the default pair (provisional defaults from measurement on one machine). Written, not built: the rule of the transaction that changes the pair. To come: the check of a transaction's budget, the node's charges, billing; all of it in C++ |
| | The whole hash: a claim names its code by all 32 bytes, in a transaction's claim and in a block's; an action names code by its hash; native table 31 leaves | decided on 27 December 2026; written out ("The whole hash", below, before step 5), with its tests and the order of its build. Built in the Rust node: it finds a claim's code by its 32 bytes and keeps no table 31. The library written in C++ has the claim of 32 bytes. Owed: the rest of the set's own order (H.9), and the half of the node program written in C++ (`cpp-follows.md`), which owes nothing for table 31 |
| 5 | The producers' list by hash; the relay; refusals a signer reads; both nodes in one network | written out ("Step 5", below), read again on the whole hash, with its tests, its open points and its build order. Built: 5a (by id) and 5i. The rest not built |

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
- **Not counted.** Storage billing counts nothing for these rows: they are the node's own
  write at a block's end, as the status row is (`storage-billing.md`). A slot's row is new
  once and the same size ever after, so the table holds at most 256 rows for a chain's life
  (128 slots of recent blocks, 128 of old ones), 54 each as a row is counted: 13,824. (The
  bound is the key's and the row's form, a slot of one byte and a row of 33, which a state
  delta's put is held to as well: the last item here.)
  The billing service leaves the table out of what it measures as stored, the prealloc it
  records at `init` and puts on its curve (`NODE_OWN_NATIVE_TABLES`,
  `packages/system/VirtualServer/service/src/lib.rs`).
- In a state delta a put of such a row is accepted when the row unpacks, its key is its
  slot's key and the first 4 bytes of `blockId`, most significant first, are a block number
  that writes that slot. A removal is refused. (`verifyNativeRowOfDelta`.)

### 2.3 The proof check in both nodes

Wherever a transaction's claim is checked (`BlockContext::verifyProof` and
`TransactionContext::execVerifyProof`; in the Rust node `verify_proofs`, 4.3), the 32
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
  (2.5): the block from the status row and the record, and the pair as 4.2 has it ("The
  head a signer reads": the Rust build from the claim gas record, the C++ build the
  default pair). `BlockSummary` loses its suffixes: it stays as
  `{blockNum}`, which `startBlock` puts and `checkTapos` reads to know that `startBlock` ran
  in this block (and, absent, that the chain is in its first block).

### 2.5 RTransact, CommonApi and the node-local signers

- RTransact: every place that hands a transaction's id to a verify run hands `signedHash`
  instead, the block's id read from table 30 at the transaction's slot (a service may read
  `native`). A sign-in is checked against `signedHash` with the 32 zero bytes; the number that
  made two sign-ins in one second differ moves from the 4 bytes into the sign-in's own data:
  `LoginData` = `rootHost`, `nonce` (u32).
- CommonApi: `GET /common/tapos/head` answers `SigningHead`, packed, as
  `application/octet-stream`. It is what `Transact::signingHead` answers, the pair with
  it (4.2, "The head a signer reads"): the pair in force for the block the answer names.
  (The C++ build, the one in the packages, answered the default pair whatever the chain's
  row held; its reading of the row is written, gofractally/psibase#3467, and was not
  compiled where it was written: 4.7, at its end.)
- `XAdmin/src/Handover.cpp` and `XKeys/.../VaultSign.hpp` sign `signedHash`.

### 2.6 Signers and testers

`sign_transaction` and the testers of both libraries, the Python helpers
(`programs/psinode/tests/psibase.py`, `psinode.py`), `psicl`, the Transact plugins and the
pages: read the head (`SigningHead`), build the header with a budget, sign `signedHash`. The
order a signer works in is `claims.md`, section 8.

The numbers are constants of the libraries: a signer reads the pair from the head and
takes what a proof needs from its library. They are PROVISIONAL DEFAULTS FROM MEASUREMENT
ON TWO HOSTS (4.1, "The numbers"). In the Rust library: `claimGasLimit` 4,294,967,296 and
`claimGasSetup` 1,000,000 for a chain that has written no pair, and what a check needs as a
number for each verifier, which a signer asks by the type of its key. The C++ library's
default pair is the same one, held with the Rust library's to `table.default` of
`vectors/claim-gas.json` (its `claimGasSetup` was 100,000, a tenth of the rule's, until
gofractally/psibase#3416). The C++, the TypeScript and the Python library, and the Rust
signers that 4.1 lists as not moved, have one number of before step 4: 50,000,000 for
every check.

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

DECIDED ON 27 DECEMBER 2026, AND BUILT IN THE RUST NODE: a claim names its code by the
whole 32-byte hash, and 3.1 is gone ("The whole hash", before step 5, which says what each
part below becomes). The Rust node finds a claim's code by its 32 bytes and keeps no table
31; the library written in C++ has the claim of 32 bytes; the node program written in C++
owes its half (`cpp-follows.md`), and nothing for the table, which it never kept. SO 3.1
TO 3.5 DESCRIBE THE CODE AS IT STOOD, BY ID, and are kept as the record of that build.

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
  compiling; no vector here holds them (one refusal at V4 has words of the node's own, a
  tail call in the code: One profile, below). And where a caller aborts after code it called
  did, a node ends the run with the caller's text, or with the first abort's text where it
  is set to show where an abort began: either way the claim is refused. On a node so set,
  the text for a caller that goes on is `a service went on after it was told of an abort: `
  followed by the first abort's text.
- **One profile.** The module is compiled under the strict profile (`vmVersion` 0) and the
  limits of the chain's settings for proofs (native table 6), whatever version the row was
  stored under: one id, one behaviour. The profile refuses no module. It settles how an
  operator that an engine may compute in one step or in two (the relaxed multiply-add) is
  computed: in two. NO CODE NAMED BY ITS ID CAN SHOW THAT SINCE STEP 4: the operator is a
  vector operator, and such code holds no vector and no float (`claims.md`, section 7; 4.3,
  line 18a of the list), so bytes that would answer differently as a service of version 1
  or 2 and by their id are refused by their id. For whoever writes a checker that leaves
  one thing to know: its code is judged and run under the limits for proofs, not those for
  transactions (`tail-calls.md`, section 1, (b)). The rules of version 0 do
  refuse one kind of code that a chain runs:
  code with a tail-call instruction in it, which a block stores under `vmVersion` 2 and
  under no other. It refuses every claim that names it and every claim whose code calls it,
  `code named by its id has a tail call: it is run by the rules of code version 0, which have none`
  (`tail-calls.md`, section 1, CODE NAMED BY ITS ID: the rule and what it rests on). What
  else can refuse at V4 is the limits: a module that was stored under the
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
- **What it may ask of the node.** The node has 42 calls. Six are answered as for any
  code: `call` (next point), `setRetval`, `getResult`, `abortMessage`, `sha256`, and
  `writeConsole` (kept where a node keeps a trace, nowhere else). Two more are answered
  and can do nothing: `exportHandles` of an empty list, and `importHandles`, which gives
  an empty list, because verify code has no database handle and can come by none (it is not
  given the two handles a service starts with, it can open no database, and code that calls
  it or that it calls has none to pass). The other
  34 are refused, each with the text it has today, where the arguments are well formed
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
  | `getCalledServices` | `getCalledServices requires privileges` |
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
  outcome hangs on is the same. What that is differs with whether the run MADE A CALL:
  - **A run that made no call** hangs on the action (the claim, the proof, the hash that
    was signed), the code the id is bound to, the limits for proofs, and nothing else.
    Its token is the bytes it has always been.
  - **A run that made a call** hangs on two things more. THE CODES IT CALLED: each has to
    be held here as the code it was there, which is what V2 and V3 ask of the claim's
    own code, asked of each called id by the same lookup (the id is bound, table 31, to
    the same hash, AND a row of stored code of that hash which the chain runs is there,
    table 3). And THE CHAIN'S LIMIT OF CALLS OPEN ONE INSIDE ANOTHER (`maxCallDepth` of
    table 7, 14 where it is not set), which a run that makes no call cannot meet and a
    run that makes one can. Its token is made over these too (4.5).

  Nothing else is read by the run of a claim's code and of the codes it calls: no
  database, no clock, no other row. The version a called code's row was stored under is
  not among them: code named by its id runs strict whatever its row says (above).

  So:
  - V1 to V3 are made whatever token there is, and what a token must equal is made from
    what THIS state gives, every time: the hash the claim's id is bound to here, this
    state's row of the limits, and, for a run that made a call, this state's limit of
    open calls and, for each id the run called, the hash that id names here where the
    code is held here. The node remembers WHICH ids the run called (4.5) so that the
    check knows which rows to ask. It takes no hash from what it remembers.
  - Where a called id names nothing here, names other code here (another fork: 3.1), or
    names code of which no copy is left here, the token stands for nothing here and the
    claim is RUN. It is not refused by the lookup and not accepted by the memory: the
    run says what the claim is worth, with the run's own text (`verify code calls code
    this chain does not hold` where the code is gone), as on a node that holds no token.
    The same where the limit of open calls or the limits for proofs differ, where the
    node was started again, and where its memory has dropped the run.
  - MADE A CALL IS ASKED OF THE RUN, NOT OF ITS COUNT OF CALLED CODES. A code that calls
    its own id enters no other code: nothing is counted for it and no `setup` is drawn
    ("The count", above), so the run's `called` is 0. Its outcome hangs on the limit of
    open calls all the same: nine calls to itself one inside another are accepted under
    a limit of 14 and refused under a limit of 8. Such a run is a run that made a call,
    with no called code. (Found by a test before this was built: with such a run
    taken for one that made no call, a node holding its token accepted, under a limit
    lowered to 8, the claim the other node refused with `call depth exceeded: at most 8
    nested calls`.)
  - HELD IS ASKED, NOT BOUND. The binding of an id is for good (3.1): it stays when the
    last copy of the code is removed. A check that asked only whether each called id is
    still bound to the same hash would take a claim whose checker calls code that is
    gone, which is the fault the second reading found, by another door.
  - Only a pre-check that ACCEPTED is remembered. One that did not leaves a token no
    check makes, and its claim is run.

  This is a rule of safety, not of bytes: a token never leaves its node, and each node may
  make its own as it likes, as long as two honest nodes cannot come to disagree about a
  block by it. (Found by the second reading: the token had stood for a run whatever it had
  called, so a node holding one took a claim whose checker called code that was gone. From
  then until this form the token of a run that called other code stood for nothing, and
  such a claim was run again wherever it was checked.) BUILT in the Rust node
  (gofractally/psibase#3275): 4.5 has the token, what the node remembers and the steps of
  the check.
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
for a run that called other code whatever has become of that code; the limits for proofs
left out of what a token stands for; and a value set before `called` wiped when `called`
is entered. The case of another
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
   taken without a run, also where the run called other code; run again with no token,
   with the token of another proof, after the limits for proofs changed, and after the
   node forgot its runs; refused, token or not, when the called code is gone, when the
   claim's code is gone, and for the zero id.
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
    `get_sequence_is_a_transactions_and_a_block_has_2_to_the_24`. `getCalledServices`: one
    row more in that test, by a module of its own, and
    `a_privileged_service_is_told_the_names_its_execution_has_called`. NO case by id, because
    the conformance module has no operation for them: `socketSubscribe`, the file calls
    other than `readFile`, `vault`, `indexEvent`, `indexGasStated`, `eventsRegion`,
    `eventsWait`, `indexSetRoot`. Each is refused first by a check of the kind a tested
    call has (the kind of run, or the privilege); that is read from the code, not shown
    by a test.
11. The host function `sha256` gives the same digests in code a claim names
    (`sha256_is_the_same_in_every_kind_of_run`, `index_threads`).
12. A producer's claim goes by account as before, in the mode for listed verify services.

**The shortcut for a run that made a call** has tests of its own, written before it was
built (`nested_check_reuse`, `nested_check_reuse_doors`; gofractally/psibase#3275). Each
case is on TWO NODES ON THE SAME BLOCKS that differ in one thing, the token: one made the
pre-check and is handed its token by its own callback, the other holds nothing and runs
every claim. They have to say the same of every block, in the same words, in a block a
node makes and in one it is given.

- Taken with no run: through one called code and through two, and after code the check
  never enters was added and removed. What the claim used is to the unit what a run made
  there uses (the count, a `setup` for each called code, the pages of every instance): a
  proof that makes the run the whole of what the budget leaves is accepted by both, one
  unit more is refused by both as a run over the budget, and the node with the token
  makes no run for either.
- A CHECKER THAT GROWS ITS MEMORY. A pre-check draws nothing for a page, and its grows
  are asked the price 0; a run at a block draws the chain's price and is held, at each
  grow, to what it has left (4.1, "Memory"). Two things have to be so for the two to
  agree, and both are held here: a grow a run cannot pay for ENDS THE RUN and is never
  answered to the code as a grow that failed, and what a run counts does not hang on
  the price of a page or of a setup. The same price to the unit, and one unit over,
  where the claim's code grows before its call and after it and where a called code
  does; and a grow of six pages under the smallest budget that covers the same check
  with a grow of one, refused by both as a run over the budget, the node with the token
  by what the pre-check kept (where the claim's code grows and calls nothing, where it
  grows after its call, and where a called code grows).
- Among several claims: a transaction of three claims whose runs use what the budget
  leaves them to the unit, all three taken and the second run at the block between two
  taken; with one unit more in the first, the third is refused by both as runs together
  over the budget, whether it is run after two taken or taken.
- The chain's pair changed (the `setup` from 1,000,000 to 3,000,000): transactions that
  named a block before the change and were pre-checked before it are priced, after it,
  under the pair before; transactions named after it under the changed pair; each to the
  unit and one unit over; and a run at a block leaves the same count under both pairs.
- A called code removed and stored again: run and refused by both while it is gone,
  taken once it is back. And where the copy of another version is left of a called code,
  the run is taken.
- Run by both nodes, with the same verdict and text: a called code of which the last
  copy is gone (the id still bound); a called id bound to nothing on the block's fork;
  the same id naming other code on another fork; the limit of open calls lowered between
  the pre-check and the block, for ten codes of which each calls the next and for one
  code that calls its own id nine deep; the limits for proofs changed (where the token
  of a checker that calls nothing stops being taken too), and with room for one code
  only; a node started again; a run the memory dropped; a pre-check that did not accept,
  of which nothing is remembered.
- What a pre-check remembers of a run is what a run of the same claim at a block leaves,
  with the codes it called
  (`what_a_pre_check_remembers_of_a_run_is_what_a_run_at_a_block_leaves`): through one
  code, through two, one code called three times, a code that calls only its own id (a
  run that made a call, with no called code), a code that makes no call, and three that
  grow their memory (the claim's code before its call and after it, a called code, and
  a code that calls nothing).
- The token of a checker that calls nothing is the bytes it was (the rule made again
  from its parts, and one token pinned), and it is taken after the limit of open calls
  changed.
- The relay's shape, with the stored checker of secp256k1 signatures behind a checker
  that calls it once for each of 3 signatures, and of 15: one run, on a worker; none
  where the transaction is checked for a block by the node that made it, one by the
  other, and the same left by both. A signature that is not the key's is refused by the
  pre-check and by both nodes (4.5 has what was counted).
- Through the doors of the memory: the three counts, each thread's own and summed for a
  reader; and the memory bounded in bytes as well as in count (filled with the largest
  runs it starts over by the bound in bytes, before the bound in count, and the claim
  whose run it dropped is run again).

Seen failing with each of these faults put into the build by itself and taken out again
(the tests named are those that failed): the limit of open calls left out of what the
token is made over (the lowered limit: the node with the token accepted what the other
refused); a called code looked for by the binding of its id alone (the last copy gone;
and the test of 1 to 9 above); whether a run made a call decided by its count of called
codes (the lowered limit, at the code that calls its own id, accepted by the node with
the token; what a pre-check remembers); the called codes not recorded where
a called code is entered (the last copy gone, the id bound to nothing, the other fork,
the relay's shape, what a pre-check remembers, the bound in bytes, and 1 to 9); a
remembered run taken without the token made again from the state (the lowered limit,
the changed limits for proofs, and 1 to 9); a run remembered without its called codes
in what it used (thirteen of the tests, those of the price among them); the state not
asked for a called code, the remembered hash taken as held (the last copy gone, the id
bound to nothing, the other fork, and 1 to 9); a pre-check that did not accept
remembered too (its own test, by what the memory holds: no verdict hangs on it, the
token of a failure being one no check makes); and each of the three counts left out
(the test of the counts, and the relay's shape). And with these, for the tests added
after the second reading: a grow that cannot be paid answered -1 to the code and the
run not ended, in the engine (the grow the budget cannot pay: the node that ran the
claim accepted it); the pages a run has paid for counted against its later grows once
more, in the engine (the price to the unit where a code grows: the node that ran the
claim refused it); a pre-check keeping of an instance the pages it had when the node
first looked (the same, the grow the budget cannot pay, and what a pre-check
remembers); the count one unit more for each page that has a price (every test, the
pair's own first check among them); a taken run held to the whole of what the budget
leaves, nothing taken off what is left for a taken run, and a taken run that is over
refused in the words of a single run (each: the several claims); a taken run priced
under the default pair (the changed pair, named after) and under the pair in force now
(the changed pair, named before); a check that finds a called code not held dropping
the remembered run (stored again); a called code asked for under version 0 only (the
copy of another version).

NOT HELD BY A TEST, of what the second reading named: the amount G6 is asked with
(4.2) for a transaction whose calling claim was taken (the tests ask that the runs the
check leaves are the same on both nodes, and G6 is asked with those runs; no test has
such a transaction change the pair); and the claim's OWN id naming other code on
another fork, for a run that made a call (the test of another fork is of a called id;
that the token of a calling run commits to the claim's own code is asked of
`calling_context` alone, by a unit test).

The call depth by id is asked in those tests (the same counter as for any call). The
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
Changed and compiled, NOT run by those tests: the checkers `verify-384`, `verify-fn5`
(Falcon) and `verify-mld` (ML-DSA), `credentials`' check of a transaction sent as a
credential (`checkAuthSys`), and `auth-recover`. Their own tests run in the tester, which
moves with the other node's half. The tests of `verify-384` and of `auth-recover` that
sign a transaction form its claim with the hash of the checker's code (`Chain::key_claim`
of the tester library, which reads the hash from the test's chain); those of
`auth-recover` are not run yet, those of `verify-384` are (below).
The tests of `verify-384`, `verify-fn5` and `verify-mld` that run `verifySys` by itself
name the hash of the checker's code too, in the action and in the claim they hand it
(`Chain::code_hash_of`, `psibase::key_claim`): the tester runs such an action as the node
runs a claim's code, by hash, and 32 bytes that are the hash of no code the chain holds
are refused (V3 of H.3) before any code runs. THE TESTER COUNTS THAT RUN AS A NODE COUNTS ITS OWN PRE-CHECK OF A CLAIM
(4.5), in the tester program written in Rust: a claim's action by itself has no
transaction, so no budget and no pair, and the run is given one more than the larger
limit of the record's two pairs, with nothing drawn for a code or a page
(`run_action`, `rust/node/psitest/src/host.rs`, by `count_pre_check`); a run over that
fails with `a run is over the budget`, and no other run mode is counted. Held by
`rust/node/psitest/tests/run_action.rs`, a test for each of the three (the run counted;
the limit, to the unit and with the larger limit in either pair; the three other modes
not counted), whose chains are checkers written as text and need no package. Until
then the run was not counted: it had no gas and ended at
its first operator (`wasm trap: all fuel consumed by WebAssembly`). That was seen in
the test of `verify-384`; by reading it was so in the other two, and for every claim of
a transaction pushed through the C++ tester library, which asks each claim's code this
way before it pushes (`verifySignatures`, `libraries/psibase/tester/src/tester.cpp`).
RUN SINCE, under that tester, the package under test built from this tree and every
other package taken from a set built earlier: the 6 tests of `verify-384`, against the
set of `06c997bae7` (one commit after `4edc6fa192`, where this work began) and against
the set of `2073d56ad5` (240 commits before `4edc6fa192`); the 2 of `verify-fn5` and
the 2 of `verify-mld`, against the older set only, which holds neither package. All
pass. No package's tests have run against a set built from the tree this was written
at. Of `auth-multi` the service is
built, and what else of its package forms or shows a member's key has moved (below):
its client plugin and terminal side, run by their own tests with a
played host; its plugin (the component the browser's host calls), whose rules are run by
its own tests as plain functions, with NO host (the lines of its glue that read the
node's list and the record and hand them to those rules are held by reading only:
`packages/system/MultiAuth/plugin/src/lib.rs`, `current_checkers`, `wrap`,
`propose_set_record`); its query service, compiled; and its pages, run by their own
tests with the plugins played (their walks against a node are not run). Its own
tests in the tester are mended, compiled and not run.
WRITTEN IN C++ AND NOT BUILT OR RUN YET (the whole build is their first check):
`verify-br1` (it has a C++ build only), the C++ builds of `verify-k1`, `verify-r1` and
`verify-bls`, and the C++ callers that have a checker's account check something
(below). Where a checker ABORTS instead of answering, the two builds of one checker use
other words (a method that is not `verifySys`: `Unknown action` in C++,
`unknown service action: <name>` in Rust; arguments that do not unpack: each codec's own
words); the outcome is the same, an abort, and no caller may decide by an abort's words.
Not built: the relay (below, with step 5), and every other move of a service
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
builds of `verify-k1`, `verify-r1` and `verify-bls` (`verifySys`, and `verifyPop` and
`verifyAgg` of the last). Not moved: the relay's `verify-rly`, which returns nothing.
`verify-bls` has two more actions. `verifyPop` (the proof that a key is held, asked by
`producers`) returns `true` the same way. `verifyAgg` (a sum of keys) has no caller among
the services. It accepted by returning until step 5b, and returns `true` since (5.5).

**A caller by account takes `true` and nothing else.** A service that has a checker's
account check something (not a transaction's claim: the node checks those) declares the
action as returning `bool` and goes on only where the value is `true`. An answer that is
no `bool` (nothing, as from a checker that has not moved) aborts the caller where it
reads the answer; `false` aborts it with `the claim's code did not accept the proof`. So
"it did not abort" is never taken for "it accepted". Built: `producers`, in both places
where it has a checker's account check something: the proof of a candidate's key
(`regCandidate`, `verifySys`) and the proof that a finality key is held (`regFinality`,
`verifyPop`). Written in C++ the same way and not built or run yet: the C++ build of
`producers`, which still asks by account and moves with step 5. The other C++ callers
that asked by account ask by id, through the library's function (3.5, "Who moves to
it"): the sign-in and the guest sign-in of the transaction service's query side,
`x-signup`'s write of its list, and `x-keys`' `askAs`; written, not built or run yet. Until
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
the id. The service's queries are C++ (`RAuthSig`): as written, they answer every key
with `checker`, the 8 bytes of the id stored with it, to a compiled query (`POST /pql`,
in bytes) and to GraphQL text, and the member `verifier` is gone from them (a reader
that asks it is refused). Built and run: the service's own test
(`packages/system/AuthSig/test/src/AuthSig-pql-test.cpp`) holds it to the schema file
(`packages/system/AuthSig/schema.bin`) and to the request and answer bytes of
`test/vectors/record-pql.json` beside it, and writes both from the running service. The
`auth-sig` plugin and client plugin take a key's checker as those 8 bytes and nothing
else. Their one read of ONE ACCOUNT'S RECORD is built: both ask the compiled query at
`POST /pql` and read the answer through one crate (`packages/system/AuthSig/record`: the
one maker of the request and the one reader of the answer, held to that file byte for
byte), and from it comes everything that needs a key's checker from the record (the claim
of an account's own key, what a screen says of an account). A RECOVERY PARTNER'S TWO LISTS
are NOT read yet: their cases are in the file (`recovery`), their bytes are not, and until
the service's test has written them both plugins refuse the two lists in words. How many
sets of new keys wait for a frozen account is not read with one account's record, and
neither plugin states it as a number until it is (it is handed on as not read). What is
still asked of the service in GraphQL text asks nothing of a checker, and only the plugin
built as a component asks it (`packages/system/AuthSig/plugin/src/helpers.rs`): an
account's sign-in key ALONE (`account(name) { active { key } }`, `find_pubkey`) and the
accounts that have a key (`accWithKey`, `get_accounts_with_key`).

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
module compressed by another encoder or with another setting (as a rule other bytes, and
then another id). FOUND by the second reading: nothing kept the code, so such an install
would have left every key unable to sign, also to move itself. (When it was found a boot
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

**`auth-multi`: THE SERVICE IS BUILT AND RUN BY THE NODE'S TESTS (8 to 30 below); ITS
PLUGINS, ITS TERMINAL SIDE, ITS QUERY SERVICE AND ITS PAGES HAVE MOVED.** A
member that is a key is stored as a whole claim
(`Member.key`), and a transaction's claim counts for it where the two are equal. Before
this part `setRecord` checked only the length of the key's bytes, and the clients formed
the stored claim from a checker account's name: on a chain of 3.2
such a member can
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
    own, and, where it needs one, by one member's `transact::runAs`. That last way lets
    one member of an account that needs one close ANY staged transaction of the account,
    a staged change of control among them, which before only a member of an account
    that needs every seat could. Nothing that could have run is lost by it: where
    control is two or more no acceptance through the staged-transaction service runs a
    change of control (the rule above), and where control is one, one member acts for
    the account in everything already.
    (Settled by the session that coordinates this work, after the reading of this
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
    entry of the answer that may approve, and pairs a key that is there twice once.
    THE MAIN LINE'S MEND of gofractally/psibase#3339 DIFFERS IN THIS ONE COUNT: it does
    not pair keys, so a key a definer names twice is two seats there. Where the two
    lines join, the count of this line stands: it is what the direct path can do. With
    two seats for one key, an answer of one account and the same key twice that needs
    two would stay open after the account's rejection though nothing can approve it.)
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
    tests calls that. Where the target is itself among the accounts given,
    `transact::isAuth` answers yes by itself and asks no auth service, with an action or
    without (`packages/system/Transact/service-rs/src/auth.rs`, `Transact.cpp`): through
    that caller only the number is seen, never the half about the account's own word.
    ONE INPUT WHERE THE LETTER OF THIS IS NOT MET, by reading: a definer's answer is
    taken as it is and may name the account itself as a member that may approve (a
    stored record cannot). Asked outright about the account behind itself, with no
    method named or with a control method, the answer is then yes through the count of
    members where the number asked is 1. Nothing is gained by it: one approval is all
    that is asked there, and the account's own word is one.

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
  for a new key, and from the record for one that stays. MOVED, as follows. The package's
  two plugins (the component the browser's host calls, and the client plugin with its
  terminal side) take a member's key with its checker as 8 bytes and never as a name:
  - A KEY THAT STAYS is handed back with the 8 bytes that were read with it and is sent as
    it was read. It is never replaced by what its type's checker account holds now: the
    service would take that for a new key.
  - A NEW KEY is handed in with NO checker: no page works out an id. The plugin gives it
    the id that the default checker account of the key's type holds in the list, by the
    library's one function for a key no auth service has stored yet
    (`Checkers::for_key`, which the `credentials` and `auth-recover` plugins form their
    claims by), and refuses in words where the list has no entry for the type or cannot
    be read. Nothing is sent then.
  - THE RULE'S LIMIT: WHICH OF THE TWO A KEY IS, THE CALLER SAYS, by handing its checker in
    or not. Neither plugin looks at the record to check it. A key of the record that is
    handed in WITHOUT its checker is taken for a new key and is given the id its type's
    checker account holds now. Where that is another id than the record holds for the key,
    the service takes it for a new key as well (the id is current), and the key goes on
    under the code its checker's account holds now, as after a move that was asked for.
    Nothing the service's rule refuses is stored, and whoever approves the change is told
    of it. Where the record is shown to them, the description has ONE line for the key: it
    is the same key, to be checked by other code than now, with the id of the code it
    would be and of the code it is now. (To the service a key is the same member only
    under the same id, so this is one member taken out and one brought in; told as two
    lines that name the same key, a person reads that nothing happens to it.) Where the
    record is not shown to them, or was not read for any other reason, the description
    says that what the change does was not compared with the record, and why. A check
    in the plugins was weighed and left out: a plugin is not always shown the record
    (somebody who acts through a role is no member of the account: the service refuses
    them the record, or shows it without its members), so the check would hold for some
    callers and not for others.
  - An id of 8 zero bytes is refused where a record is read and where a member is packed:
    in a claim they mean "no code".
  The query service answers a key's `checker` as its 8 bytes (a list of 8 numbers in a
  text answer). Shown: in the client plugin by its own tests, with a played host; in the
  component by its own tests of these rules as plain functions, with no host (no test
  plays a host to it: the lines of its glue that read the list and the record and hand a
  member to the rules are held by reading only); and by one test of the query service in
  the tester (compiled where it was written, not run).
  WHY A RECORD DID NOT COME, the query service says as a value: `standing(account)` answers
  one word and is never refused. A read of an account is refused in THREE STATES, each in
  a sentence of its own: `no-session` (nobody is signed in where it was asked), `no-record`
  (the service holds no record of the account) and `not-member` (whoever asks is not one
  of the account's people); the other two words are `public` and `member`. A reader goes
  by the word and never by the words of a refusal, which a run that failed can carry too.
  `proposalStanding(id)` answers `not-member` for a proposal that is not open as well: no
  answer says whether a proposal somebody is not shown exists. WHAT THAT DOES NOT HIDE (by
  reading, not measured): for an OPEN proposal, asked about by anybody signed in, the
  record of its account is read and, where it names a definer, that is called before
  anything is answered; and `record(account)` reads the same before it looks at who asks.
  So a definer that aborts, or the time taken, can show somebody who is not shown a
  proposal that its id is open, and somebody who is not signed in that an account has a
  record.
  THE PAGES that read and propose such a record HAVE MOVED
  (`packages/system/MultiAuth/ui/site/hooks.js`, and the People tab that calls it,
  `packages/system/AuthSig/ui/site/main.js`):
  - They read a member's key with `checker` (the 8 bytes, as hex text from the client
    plugin) and hand a key that stays back to the plugin with the 8 bytes it was read
    with. The name the plugin answers beside it (`checker_account`) is for showing only:
    it is not carried into the page, and never back.
  - A NEW key goes to the plugin with NO checker, and the plugin gives it the id its
    type's checker account holds now. No page hands in a new key yet (somebody added
    there is an account, by invitation); the hook does it so, and a test holds it at the
    hook.
  - `auth-sig`'s own tab says "Checked by" in a key's Details: the checker account's
    name where the plugin hands one, else that no checker account holds that code any
    more, with the id (`packages/system/AuthSig/ui/site/security-data.js`). A key that
    comes without an id of 8 bytes is not shown.
  - The page that asks before a send (`packages/system/MultiAuth/ui/site/ask.js`) shows
    a failed read of the account's rule in the plugin's words, never as "no rule".
  SHOWN by the pages' own tests, which run the pages' modules as they are with the
  plugins played (`packages/system/MultiAuth/ui/new/account-page/key-member.test.ts`,
  `security.test.ts`, `ask-page.test.ts`): run by their author, not in this tree's
  runs. NOT RUN: the walks against a node
  (`packages/system/MultiAuth/ui/e2e/shared-account.mjs`,
  `packages/system/AuthSig/ui/e2e/account-page.mjs`).
  (The service's own tests in the tester are mended: "shown by no test yet".)
  LEFT FOR LATER in the plugins and the queries, BY READING (no code now):
  - The client plugin's `read_record` refuses only a member that cannot be read; a record
    that comes without its numbers, or as null, still reads as 0 for each of them with
    nothing said (`packages/system/MultiAuth/client-plugin/src/lib.rs`, `read_record` and
    `number`): what the component plugin does for a missing number (it refuses the record,
    in words) has no twin there yet.
  - `proposalStanding(id)` reads the proposal's own row before it looks at the session
    (`packages/system/MultiAuth/query-service/src/lib.rs`, the `match` on the two), where
    `proposal(id)` looks at the session first: one row's read, toward somebody who is not
    signed in.

**The library (Rust; of it the C++ library has `checkerCode`, `checkerId` and
`isCurrentChecker`, in `psibase/checker.hpp`, written and not built or run yet).**
`checker_code(account)`: the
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
still goes by the account. And the other way round: where a service calls the ACCOUNT
whose number a claim's 8 bytes are, while the auth service takes the same bytes for an
id, that account is nobody's until somebody makes it, and no rule keeps the number of an
id from being an account's (found by reading the sign-in, which did so; not tried). So
every reader of a claim's 8 bytes has moved, or refuses outright, before this set joins:

- the other node's half of 3.1 and 3.2, and the C++ builds of the services above;
- `setcode` with `holdCode`: on a chain whose `setcode` has none `auth-sig` can settle no
  key, and `auth-multi` can take no member that is a key (no record with a key can be
  set, an account's first record included: `settle_keys` ends in `holdCode`). The C++
  build has none yet;
- `auth-multi` by the rule above (its service has moved, and so have its plugins, its
  terminal side, its query service and its pages);
- the relay's four places (below), or the relay refusing every claim until step 5;
- the services that check a signature themselves and called a checker's account for it
  (`RTransact`'s sign-in and guest sign-in, `XSignup`'s list write, `XKeys::askAs`):
  WRITTEN IN C++ to ask by id through the library's function (3.5, "Who moves to it"),
  not built or run yet. The C++ build of `producers`, which no package carries, still
  asks by account and moves with step 5;
- `RAuthSig`, the plugins and the pages that show a key's `verifier` as an account's
  name, and everything that forms a claim (3.4).

Across chains nothing binds an id at all: the relay's point, below.

**The relay, with step 5 (not built; written out in "Step 5", 5.6, which settles the
point below on the first answer).** Four places of the relay go by a checker's account:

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
signature rule with it and calls nothing. WRITTEN WITH STEP 5 ON THE FIRST OF THE TWO
(5.6: the whole hash is the tie; the owner has not answered the ask, and the
recommendation is built until he says otherwise). Until the four places are built the
relay's proofs are refused on a chain of this branch (its claim names an account).

SO TWO ENTRIES OF THE FULL TEST RUN ARE RED ON THIS BRANCH, by this plan and not by a
fault, until the relay's four places are built. Neither is skipped or marked as ignored:
they stay in every run and stay red. Each ends at its first test that sends a relay
proof: in `register` of the relay's test library (`packages/user/Relay/testing`), whose
transaction carries the claim of place 1, with the node's words for V2, `the claim names
code this chain does not hold`:

- `rs-test-Relay`, at `tests::a_block_is_proven_by_the_commits_of_a_later_block`;
- `rs-test-Bridge`, at
  `real_tests::a_lock_that_expires_is_voided_by_the_real_relay_and_refunded_from_the_vault_once`.

(THE BUDGET IS ASKED FIRST: B2 of 4.3 is asked before any claim is looked at, so a sender
of relay claims that states no budget is refused as `the budget is under the setup of its
claims` and never comes to V2, which is what these two entries ended with for as long as
the relay's test library stated none; it now states the figure by a count of its claims,
as the relay's carrier does and through the same function of the library, 3.4.)

What else would end the same way, BY READING and not by a run (an entry ends at its
first red test). Of the 33 tests of `rs-test-Relay`, the 30 that call `register`, which
sends a Descent proof itself, before their Checkpoint and Block proofs: every test but
`a_range_root_is_made_only_for_a_range_with_an_event`,
`the_producers_authority_follows_the_producers_account` and
`the_producers_account_key_acts_for_root_and_for_every_account_root_owns`. Of
`rs-test-Bridge`, the four tests of `real_tests.rs`, each of which begins with
`register`; its eight other tests have a stand-in for the relay and send no relay proof.
No other entry sends one. `rs-test-Ipfs` takes a chain and its keys from the relay's
test library (`TestChain::boot`, `push_signed`, whose claims name ids) and sends no
relay proof.

Tests (Rust; the node's `system_services` and `consensus_sim`, which run the built
services).

1. The checkers, run as the node runs a claim's code: named by the id of their stored
   code, in the action and in the claim they are handed; each case of the existing
   vectors accepted or refused as before, an accepted one as the one byte `01`
   (`the_verify_services_accept_and_refuse_by_their_vectors`,
   `verify_bls_accepts_and_refuses`). That the node takes nothing but `01` for a yes is
   shown by the node's own tests (3.2), not here.
2. `auth_sig_stores_a_key_with_the_hash_of_its_checkers_code`. A key is stored with the id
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

8. `auth_multi_stores_a_new_key_by_the_hash_of_its_checkers_code_and_holds_that_code`. An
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
11. `auth_multi_counts_a_claim_for_a_members_key_only_under_the_hash_stored_with_it`. The
    stored claim approves; the same key claimed under code that accepts everything
    passes the node's check and approves nothing, for an ordinary action and for a
    change of the record; another key under the stored id, and no claim, approve
    nothing. Two of two keys: one claim is not enough, both are.
12. `auth_multi_counts_a_definers_key_only_under_the_hash_of_a_current_checker`. A definer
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
  first whole build of the joined tree on the Linux build machine runs them. The packages
  the tester boots carry the Rust builds of `setcode` (which has `holdCode`) and of
  `auth-sig` (which goes by the id stored with a key): CMakeLists.txt builds the services
  of both packages from `service-rs`. So these tests wait for no C++ build of either.

The tests' helper `run_naming` puts a transaction to the chain whatever the node said of
its proofs, so that the auth service's own answer shows beside the node's. No node does
that.

The stored modules were rebuilt in the commits that changed their sources (each
`build.sh`). With the checkers' part: `verify-k1` 108,902 bytes (was 108,042),
`verify-r1` 97,955 (97,102), `verify-bls` 137,427 (137,041). With this part: `setcode`
168,565 (was 162,869), `auth-sig` 229,548 (228,039 before the services moved; 229,711
since a claim holds every role its key has in the record, gofractally/psibase#3322),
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

NOT done: no tool has been run against a node. THE PAGES' SIDE HAS MOVED TOO, built by the
session that owns it and joined here as its two branches. The terminal's vault daemon
and host (`rust/psicl`): a key no record holds is claimed by the id of the code its
type's checker account holds, read from `/common/checkers` at every signing; a piece of
evidence is claimed by the id of the code its account holds; the host gives a client
plugin the node's list (`key_checkers`). The browser's hosts and pages (Supervisor ui,
Home ui, Vault ui, Invite ui, Accounts ui, MultiAuth ui, AuthSig ui, the common
library): a role's key comes with the id of its checker's code, never with a name; a key
no auth service stored is claimed with the code its checker account holds now; the
host answers a plugin's `key_checkers` from the node every time. The node's admin page
(`packages/local/XAdmin/ui`) is moved too (gofractally/psibase#3412): at every sending as
the producer's account, after the touch of the passkey and beside the signing head, it
reads `/common/checkers`, and its builder puts into the claim the id that list holds for
the default checker account of the vault key's type (the reading of row 2 below, as the
node's hand-over takes the id from state, though the record of `fndrkey` holds the key
with an id: the two are one id until that checker's account is given other code), and
where the list cannot be had or has no such entry it says so and builds and signs
nothing. What holds them is
their author's own tests and walks, as each commit says; of this tree's own runs only
the compile of the `rust/` workspace reaches `rust/psicl`, and no page test or walk
is among them. What the tools do beyond the table is under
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
signer: the vault's pages, the sign-in pages, the terminal, the plugins' library. WRITTEN IN
C++, NOT BUILT OR RUN YET: a path of the `common-api` service, which has a C++ build only
(`packages/user/CommonApi/src/CommonApi.cpp`; its test holds the answer to
`vectors/checkers.json`).

**How a plugin reads it.** The answer's bytes have ONE reader, the crate
`psibase_checker_list` (`of_bytes`; the library wraps it for its own types,
`psibase::Checkers::of_bytes`), which takes the answer whole or refuses it whole. What
differs is who fetches the bytes:

- a plugin built as a component (`auth-multi`'s, `auth-sig`'s, `credentials`,
  `auth-recover`) asks the node itself, through the host's http plugin: `get-bytes` of
  `/common/checkers`, where an answer that is not 2xx is a failure in words;
- a client plugin (`auth-multi`'s, `auth-sig`'s) asks its HOST, by the call
  `key_checkers` of the host's interface (`host::key_checkers()`,
  `rust/psibase_client_plugin/src/host.rs`): the host makes the one request, as nobody,
  keeps nothing, and hands the body back as it came or fails in its own words. NO HOST IN
  THIS TREE HAS THE CALL YET: the plugins' side of it is here, held by tests with a played
  host, and the browser's host brings its side with the change that moves its pages. A
  host without the call answers "no such method", and a client plugin that needs the list
  then fails in those words: it shows no name it did not read and gives no new key an id.

**The reading of row 3:** `setcode`'s query, `code(account)`, members `codeHash`, `vmType`,
made by a signed-in host about the account an app's plugin named. The test there: the row
is there, `codeHash` not zero, `vmType` 0, and no flag (rule 3); the id is the first 8
bytes of `codeHash`. A host that reads a STANDARD checker's id this way, until
`/common/checkers` is built and run, asks the flag as well (member `flags`): without it an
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
6. **What a person is shown about a stored key's checker:** a checker account's name
   where an account of the node's list of checkers (`/common/checkers`) holds the code of
   the stored id now: the FIRST account of that list, in the list's order, that holds it,
   of whatever key type that account checks. (It is another name than the key type's own
   checker only where two listed accounts hold one code, and then either name is true of
   the key.) Otherwise that the key is checked by code no checker account holds any more,
   with the id in the pages' form for code: its 16 hex digits in fours
   (`8f11 c000 ff01 7a3d`; the pages' function for it is named `fingerprintWords`, and
   what it writes is hex in fours, not a list of words), which is the beginning of the
   code's hash shown the same way. Nothing a person TYPES is plain hex; an id is only
   ever read, in that form. The record holds no account beside the id:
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

- Which accounts `auth-sig` is asked about: the accounts a person names as the holders of
  the keys (`--key-of ACCOUNT`), then the senders of the transaction's actions; it may have
  no record for one of them. For a key a named account holds, that record decides and the
  senders' are not looked at. Two accounts of one group that hold one key under different
  ids stop the signing: one claim names one id.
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
- A key in no record that was read takes the list's id. If the node then REFUSES WHAT WAS
  SENT, the push or the login of `psibase login`, the tool says in one more line which key
  that was (the end of its PEM text) and the accounts `auth-sig` was asked about, for none
  of which it holds the key. Asked about, and not "whose records were read": an account
  `auth-sig` has no record for is one of them. Those accounts and no others:
  `burst-transfer` asks about the funder and the named ones, not about `root` and not about
  the accounts it makes, though they send.
- What a refusal of what was sent is: a 400 (the node read what was sent and refuses it; a
  login whose claims the account's auth service does not take is answered so); a 500, which
  is what a node answers a failed run of a service with (doc/consensus/host-api.md, section
  16: the rule follows that section AS PROPOSED there, and changes with it); a push's reply
  that says the transaction failed, in the trial or in a block.
- A send that failed otherwise carries no such line:
  - no answer, or an answer that is not a reply;
  - any other 4xx: a sign-in is wanted (401), the address is wrong or a redirect ended
    there (404, 405), the request timed out (408), is too large (413), too many were sent
    (429), and the rest (403, 409, 415: who asks, a push that was not tried, the content
    type);
  - any other 5xx (a 503: the node ended the wait);
  - a refusal or a trace whose cause is the node's alone: its code 1, the run was stopped
    at its limit of time (host-api.md, section 18), and its code 12, the node failed;
  - an expiration that is refused, however it is said: a reply whose outcome is `expired`,
    with a trace or without one; a 500 or a failed trial that says "transaction has
    expired" or "submitted too early"; a login's "Login expired" or "Login expires too far
    ahead". The node looks at the expiration before it looks at any key.
- `psibase`'s pushes, its login and `burst-transfer` add the line; the other tools and
  programs do not. A failed push is named once ("Failed to push transaction").
- Where the list is needed and cannot be read, nothing is signed. The list is needed for
  EACH key that no record read holds: the error names those keys and the accounts asked
  about, and the list is unneeded only when each such key has its holder named.
- The stop for two accounts that hold one key under two ids names the key and the two
  accounts (for the other account's own actions see above: no id passes both).
- The option is spoken of only by a tool that has it, and the tool says so to the library
  (`SignsFor::with_key_of`: `psibase` and `burst-transfer`). To such a tool the three
  texts above say more: how to name the key's account (`--key-of ACCOUNT`) or, where
  accounts were named, which of the accounts asked about they are; that the option does
  not reach a shared account's member keys; and, in the stop, that naming one account
  decides. The load tools and the programs that sign with one key are told of the keys and
  of the accounts asked about, and of no option.
- Limits: only `auth-sig`'s records are read. Records of `auth-multi` are not, and naming
  an account does not reach them. A record `auth-sig` still holds for an account that has
  since chosen another auth service is read like any other.

**What the chain offers for this:** the auth service's record with the stored pair (built
in Rust, 3.3); `setcode`'s `code` query (there today); `GET /common/checkers` (written in
C++, not built or run yet);
the holds of rule 4 (built in Rust; their query not built).

Tests (hosts): a transaction signed for a stored key whose checker's account has since
been given other code is taken (the stored id is used); a credential's transaction formed
before the checker's account was given other code is refused, shown as refused, and taken
when the person forms it again; evidence whose account holds a copy of a key checker's
code is refused, for today's code and for code a key was once stored with; evidence from
an account with no flag is taken; no interface of rows 1 and 2 carries a checker as text;
the three readers of an id give the vector's bytes.

**Signers that state their budget by a count of claims** (step 4; LISTED HERE. One tool,
the mining proxy, has moved; the others are not mended here: each is its owner's). A
transaction's header states a budget for the checks of its
claims (4.1, "The numbers", 1). The signers below state ONE FIGURE FOR EVERY CLAIM,
50,000,000, whatever key signs: `claim_gas::SIGNATURE_CHECK` of the Rust library, with
`SigningHead::signature_budget(count)` and `hash_tapos_for(count)` (the three are marked
GOING); `SIGNATURE_CHECK_GAS` of the TypeScript and of the Python library;
`claim_gas::signatureCheck` of the C++ library. Under the default pair the figure covers
the check of a K1 signature by `verify-k1` (by its type a signer states 18,000,000) and of
an R1 one by `verify-r1` (36,500,000). IT IS UNDER WHAT THE CHECK OF A P-384 SIGNATURE
NEEDS (167,000,000) AND OF A BLS ONE (1,127,500,000). A transaction whose one claim is such
a check uses more than the budget it states, and a node that holds transactions to their
budgets (4.3) refuses it with `a run is over the budget`. Among more claims it is taken
only where the others leave it room: the runs together may use what the whole budget
leaves after the setups, and no more.

BUILT in the Rust library, beside the two entry points by count: two BY THE TYPES OF THE
KEYS, `SigningHead::key_signature_budget(keys)` and `SigningHead::hash_tapos_for_keys(keys)`.
They take the keys the transaction's claims are for, each as its claim holds it (a DER
SubjectPublicKeyInfo), in the claims' order, ONE KEY FOR EACH CLAIM AND NO OTHER CLAIM, and
state for each claim one `setup` and what the check of a key of its type needs, under the
head's pair (`key_signature_budget(pair, keys)` of `rust/psibase/src/verifier.rs`). The
need of a type is the need of its default verifier (`KeyType::check_need_parts`), never of
the id a claim names (4.1, "By the type of the key, never by the id").

WHAT HOLDS UNDER A HEAD'S PAIR. A need of a checker that calls no code has two parts
(`CheckNeed`; its third part, the codes a check calls, came with step 5i and is 0 for each
checker of this table: 5.7): counted units, which
are the same on every chain and carry the room of the rule the needs are made by, and the
pages of the checker's instance, as a count. A node charges a page the chain's own `setup`
divided by the divisor of a page (4 today: 4.1, "Memory"), so the need under a pair is the
units and each page at that pair's price (`CheckNeed::under`):

| Type of key | Units | Pages | Under the default pair (a page: 250,000) |
| --- | --- | --- | --- |
| K1 | 17,750,000 | 1 | 18,000,000 |
| R1 | 36,250,000 | 1 | 36,500,000 |
| P-384 | 166,750,000 | 1 | 167,000,000 |

(`verify-bls`, which checks no account's key: 1,127,250,000 and 1 page, 1,127,500,000.)
Under the default pair the two parts make the one number of the rule (the last column). A
head whose `setup` is larger states more, by its pages, and that covers what the node
charges the costliest
check measured under that pair (`claim_gas::Run::used`). The functions that take a pair
state under it (`signature_budget`, `key_signature_budget`, `check_needs_under`,
`key_check_needs_under`); those that take none state under the default pair
(`check_need`, `key_check_need`, their plurals).

THE LIBRARY'S OWN SIGNER STATES UNDER THE PAIR IT IS GIVEN. `sign_transaction` (the pair
of the head it signs for) and `sign_login` (the pair it is handed) take each key's need in
its two parts and under that pair (`key_check_need_parts`, `CheckNeed::under`,
`rust/psibase/src/crypto.rs`): what the head states for the same keys. BEFORE, they asked
`key_check_need` and so stated the pages at the default price whatever the pair, which was
wrong in two directions. Under a `setup` LARGER than the default it was under what the
check is charged, and a node refuses such a transaction: under the default limit, first at
a `setup` of 19,115,342 for a K1 key, 35,036,470 for an R1 key and 156,208,362 for a P-384
key (the pattern's rounding lets some later values through; from 19,128,450, 35,062,686
and 156,313,226 on, every one is over). Under a `setup` SMALLER than the default it was
over what the check needs: nothing was refused, and the sender stated room that no check
uses (at a `setup` of 300,000 a K1 key's need is 17,825,000, not 18,000,000). (The setups
are of the figures measured under the weights, 4.1; with the figures of before them, and
17 pages for P-384, they were 7,795,308, 14,047,216 and 8,157,052.) Under the default
pair the two are one number, and what the signer signed there did not move by a byte when
it began to ask the parts. The
library's test `a_head_states_the_pages_of_a_check_at_its_own_setup` has the numbers, and
`the_librarys_signer_states_the_pages_of_a_check_at_the_heads_setup` holds the signer to
the head's statement past them and pins a header, an id and a proof under the default
pair. A caller that states its needs itself (`sign_transaction_stating`) is taken at its
word under every pair. (Which pair a head carries is 4.2, "The head a signer reads": the
Rust build of `Transact` answers the pair in force for the block the head names; the C++
build, the one in the packages, still answers the default pair.)

Refused by the two entry points, and no header is made to sign:

- bytes that are no key of a type the table names: `no verify service takes this kind of
  key`;
- a key of a type whose check is not measured, in words that NAME THE TYPE: `what the
  check of a key of type R1 needs is not measured yet`. No type is without a need today
  (K1, R1 and P-384 each have one), so no key meets this refusal yet;
- more checks than the chain's whole limit holds, counted BY THE NEED, which has the
  rule's room, and not by the use measured: under the default pair the 26th P-384 key is
  refused, where the limit would hold 33 checks by the largest use measured. By design.

A claim that is for no such key has no need there: a piece of an app's evidence, a proof a
relay carries, a BLS key (it is no SubjectPublicKeyInfo; `check_need_parts(VERIFY_BLS)` is
the need of its verifier). Whoever signs with one states the needs of its claims itself:
`key_check_needs_under(pair, keys)` for its keys, a need for each other claim, and
`claim_gas::budget(pair, needs)`. The two entry points by count STAY until the signers
below have moved. Tests of the library (`rust/psibase/src/verifier.rs`), each seen failing
first: `a_signer_states_by_the_types_of_its_keys_what_their_checks_need`,
`a_type_of_key_whose_check_is_not_measured_is_refused_by_its_name` and
`a_need_is_held_in_two_parts_its_units_and_its_pages` (they did not compile);
`a_head_states_the_pages_of_a_check_at_its_own_setup` (it failed by its assertion, at a
`setup` of 7,795,308); `the_librarys_signer_states_the_pages_of_a_check_at_the_heads_setup`
(by its assertion, at a `setup` of 8,000,000, the first it tried then).
`under_the_default_pair_every_need_is_pinned_to_the_unit` pins the needs of the default
pair, and
`the_one_figure_by_count_holds_a_k1_and_an_r1_check_and_no_p384_or_bls_one` what is said
of the figure here.

WHO HAS TO MOVE. What the figure holds is known for the four checkers that are measured,
under the default pair: the check of a K1 or of an R1 signature BY THE DEFAULT VERIFIER OF
ITS TYPE (`verify-k1`, `verify-r1`) is within it (the costliest K1 check measured 3.7
times over, the costliest R1 check 1.8 times), and the check of a P-384 or of a BLS
signature is over it. It is NOT KNOWN for a check that is not measured:
one by `verify-br1` (an R1 key an account stored with that verifier's code, which the
terminal signs for: `ForClaim::claim_checker`, `rust/psicl/src/checker.rs:326`), and one
of a claim that is for no key (an app's evidence, a carried proof, a witness). (Of
`verify-br1` one thing more is known: as the packages build it today its code is refused
where it is admitted for a claim, before anything of it runs, whatever the budget states:
`claims.md`, section 7, and gofractally/psibase#3410.) So a signer
by count makes a transaction a node refuses where one of its claims is for a P-384 key,
and may make one where a claim is checked by code that is not measured. A signer whose
every claim is for a K1 or an R1 key checked by its type's default verifier is taken by a
node, and its senders state more than their checks use. Each row is read from the signer's
own code (nothing was run for it); lines are of this tree.

| Signer | Where it states by count | The keys it can sign with, from its code | A P-384 key or a BLS claim? |
| --- | --- | --- | --- |
| the terminal (`rust/psicl`) | the library's `to_sign`, `rust/psibase/src/claims.rs:876` (the figure for each claim of the transaction). Its tests go by the same figure: `rust/psibase/tests/claims_vectors.rs:1822`, `:1964`, `:1976`, and `rust/psicl/src/driver.rs:7193` | K1 and R1 only: its vault holds a P-256 or a secp256k1 key and no other (`rust/psibase_vault/src/lib.rs:186`). It signs for an R1 key whose claim names the code of `verify-br1` too (the checker the record holds beside the key, `rust/psicl/src/checker.rs:326`): whether the figure covers a check by that code is not known, since it is not measured (4.1). After the key's claim come the claims of an app's evidence (`rust/psicl/src/driver.rs:4895`), which are for no key | No. NO MOVE NEEDED for a key checked by its type's default verifier. `verify-br1` and evidence: not known, see below the table |
| Transact's plugins | `packages/system/Transact/plugin/admin/src/replay.rs:32` (hash mode) and `:34` (sequenced), asked with the count of EVERY claim (`admin/src/helpers.rs:200`); `packages/system/Transact/plugin/query-auth/src/sign_in.rs:42` (a sign-in: one claim or none). `shared/signing_head.rs:76` is a helper of their tests | They hold no key, and their own code bounds no type. The user's claim is handed over by the plugin of the account's auth service; that one and the claims of `add-signature` are signed through `host:crypto`, which takes a private key on P-256 or secp256k1 and no other (`packages/user/Host/plugin/crypto/src/lib.rs:23`). Then the claims of an app's evidence, which are for no key | No, with the hosts as they are: K1 and R1. NO MOVE NEEDED for those. Evidence: see below the table |
| the relay's carrier | `packages/user/Relay/carrier/src/main.rs:250` | K1 or R1, as it runs today. Its own key is loaded by the library (`main.rs:770`, `psibase::load_private_key`, `rust/psibase/src/crypto.rs:813`): a key in WIF (K1), as text or in a file; a PEM file of a K1 or an R1 key; a token's key (`pkcs11:`) of a type the table names. A PEM file of a P-384 key is REFUSED WHERE IT IS LOADED: such a key is used through verify-384's signer module (`crypto.rs:830`, `:835`), and the carrier gives the library none (`a key of verify-384 is used through its signer module, and this program loads none`, `crypto.rs:252`; only the `psibase` command gives it its modules, `rust/psibase/src/main.rs:4151`). A token's P-384 key is loaded, and what it signs is refused today for another reason (gofractally/psibase#3360). Before its key's claim, one claim for each relay proof it carries, which is for no key (`main.rs:225`) | A P-384 key from a token only, and that does not work today. STAYS BY COUNT: see below the table |
| the bridge relayer, and the deprecated one | `apps/eth-relay/offchain/relayer/src/main.rs:381` (in no earlier list); `packages/deprecated/EthBridge/relayer/src/main.rs:108` | K1 or R1. Keys loaded by the library (`main.rs:343`; the deprecated one `:78`), each from a file: on Unix a key that is no private regular file is refused before it is loaded (`main.rs:334`; `:69`), so no token's key; elsewhere that check is not compiled. The file holds a key in WIF (K1) or a PEM of a K1 or an R1 key; a PEM of a P-384 key is refused where it is loaded, as the carrier's is. After the keys' claims, one claim for each witness, checked by the bridge's own code: for no key (`main.rs:356`; `:88`) | No, on Unix. STAYS BY COUNT: see below the table |
| the mining proxy | NO LONGER BY COUNT. It asks the head for the budget of the key its claim is for: `header`, `rust/psibase_mining_proxy/src/main.rs:209` (`hash_tapos_for_keys`), used at `:128` | One key, from the environment and from no file (`main.rs:215` to `:222`: a text that names a file is refused), loaded by the library: a key in WIF (K1), or a token's key of a type the table names (a P-384 key there is loaded, and what it signs is refused today for another reason, gofractally/psibase#3360). No other claim | MOVED: the one of the four whose claims are its keys' and no other. Its test: `the_header_states_the_budget_by_the_type_of_the_key`. OPEN: `header` goes by the bytes of the key alone (`main.rs:209`), so for an R1 key it states the need of `verify-r1` WHICHEVER CODE THE CLAIM NAMES, and the claim names the code stored with the key in the sender's record where there is one (`main.rs:126`). Under the default pair what it states for one R1 key went from 51,000,000 (one `setup` and the figure by count) to 14,000,000 (one `setup` and the need of `verify-r1` as it was then; 37,500,000 with the need measured under the weights, 4.1): an account whose R1 key is stored with the code of `verify-br1`, which is not measured (4.1), may be refused where it was taken before. The library's own signer states the same way (`key_check_need_parts`, `rust/psibase/src/verifier.rs:686`). No code is changed for it now: when `verify-br1` is measured, the table by verifier gains it and both go by the code the claim names |
| the node's admin page (its wasm) | `packages/local/XAdmin/ui/wasm/src/lib.rs:332`; its tests: `:637`, `:660`, `:680` | K1 or R1: one claim, the key of the producer's account. The proof is the node's vault's, and the page takes a signature of 64 bytes and no other (`packages/local/XAdmin/ui/src/lib/producer-send.ts:83`). The Rust node's vault makes P-256 keys (`rust/node/psinode-vault/src/lib.rs:850`) | No. NO MOVE NEEDED |
| the TypeScript library | the figure, `packages/user/CommonApi/common/packages/common-lib/src/transaction-bytes.ts:340`; `signatureBudget(limit, setup, count)`, `:360`; `budgetFor`, `tapos.ts:86`, which `hashTapos` (`:96`; no page calls it) and `sequencedTapos` (`:123`) state | It signs nothing: its callers are the three pages below | By its callers |
| the Vault page | `packages/user/Vault/ui/src/passkey/signing.ts:47` (`oneSignatureBudget`), for a sign-up (`signup.ts:115`); the page signs no invite's transaction any more | K1 only: an account's key as the page makes it (`signing.ts:69`, `signup.ts:116`) | No. NO MOVE NEEDED |
| the Supervisor page | `packages/user/Supervisor/ui/src/host/publish-roots.ts:153`; `packages/user/Supervisor/ui/src/sign-in/owner-tx.ts:185` (through `sequencedTapos`) | K1 or R1. The first: the account's active key, signed by the Vault, and a signature of 64 bytes and no other is taken (`publish-roots.ts:163`). The second: the owner key the Vault signs with, a secp256k1 key (`packages/user/Vault/ui/src/passkey/account-keys.ts:30`), or a key a person pasted, on secp256k1 or P-256 (`sign-in/imported-key.ts:17`) | No. NO MOVE NEEDED |
| the Invite page | `packages/user/Invite/ui/src/create.ts:342` | R1 only: the invite's key, a P-256 key (`create.ts:77`) | No. NO MOVE NEEDED |
| the pages' scripts | `packages/user/Supervisor/ui/e2e/replay-modes.mjs:219`; `packages/local/XAdmin/ui/test/producer-send.test.mjs:48`; and the tests beside each page above | Tests and walks: they state what the pages state | With the pages |
| the Python test library | the figure, `programs/psinode/tests/psibase.py:163`; `programs/psinode/tests/psinode.py:677` (`sign_transaction`: the figure for each claim) | K1 or R1: any other key is refused where it is read (`psinode.py:424`). And the claims a transaction came with | No. NO MOVE NEEDED for its keys |
| the C++ library and its tester | the figure, `libraries/psibase/common/include/psibase/claims.hpp:259` (held by `libraries/psibase/common/tests/claims_vectors.cpp:448`); `libraries/psibase/tester/src/tester.cpp:621` (`signTransaction`) and `:655` (`signLogin`) | K1 or R1: a signature that is not 64 bytes ends the signing (`packages/system/AuthSig/src/PrivateKeyInfo.cpp:53`). And the claims a transaction came with | No. NO MOVE NEEDED for its keys |
| a test of Transact (C++) | `packages/system/Transact/test/Transact-test.cpp:451` (in no earlier list) | It signs nothing: a sign-in with the claims the test hands it | No |
| the two node-local signers (C++) | `packages/local/XAdmin/src/Handover.cpp:489`; `packages/local/XKeys/include/services/local/VaultSign.hpp:73` | R1 only: the key of the node's vault, a P-256 key (`packages/local/XAdmin/include/services/local/NodeVault.hpp:48`) | No. NO MOVE NEEDED |

WHAT THE TABLE COMES TO:

- MOVED: the mining proxy. It has one claim, its key's, and the head's entry points take
  one key for each claim.
- STAY BY COUNT FOR NOW: the relay's carrier and the two bridge relayers. Each has claims
  that are for no key beside its keys': the carrier one for each relay proof, before its
  key's; a relayer one for each witness, after its keys'. Called with the keys alone, the
  head's entry points would state a budget with nothing in it for those claims, neither
  their `setup` nor their checks. What these three need is `key_check_needs_under(pair,
  keys)` and a number for each other claim. THAT NUMBER IS OPEN: what the checker of a
  relay proof and of a witness uses is not measured, and it belongs to the relay's own
  step. (For a relay proof it is no one number: "Step 5", 5.7, has the rule a signer
  states by and says which measurements it still waits for.)
- THE FIGURE IS NOT WHAT STOPS A P-384 KEY IN THESE FOUR TODAY. None of them can load a
  P-384 key from a file (no signer module); the relayers on Unix take keys from files
  only; and what a token's P-384 key signs is refused for a reason of its own
  (gofractally/psibase#3360). When that is mended, the carrier with a token's P-384 key
  states the figure for a check that needs more: with one carried proof that check alone
  is over the budget, and with more it is taken only where the proofs' checks leave it
  room.
- NO SIGNER ON THE LIST CAN SIGN WITH A BLS KEY.
- NO MOVE NEEDED to be taken by a node, for a key checked by its type's default verifier:
  every other row signs with K1 or R1 only. They move when the figure goes, so that their
  senders state what their checks need.
- CLAIMS THAT ARE FOR NO KEY are given the same figure by count: an app's evidence in the
  terminal and in Transact's plugins, the proofs the carrier carries, the relayers'
  witnesses. What their checkers use is not measured, and nothing here says the figure
  covers them; the same holds for a check by `verify-br1`. One such checker can be
  `verify-bls`: the browser's host lets an app prove a BLS signature as evidence
  (`packages/user/Supervisor/ui/src/host/consent.ts:368`), and its check needs
  1,127,500,000. OPEN, for the owners of those signers: who states what a claim that is for
  no key needs (`claims.md`, section 9: "how a wallet learns what a proof needs").

### 3.5 A service has a claim checked: `call` in the run mode `verify`

BUILT IN RUST: in the Rust node, the flag value, the rules below and the tests at the end
(the fifteen listed there); in the Rust library, the one function
that asks and reads the answer (`checker_accepts`), with a stand-in service the node's
tests run (test 12). NOT built: the node program written in C++, which follows this text
(it refuses the flag's value with `Invalid call flags: 3`); the moves of node
administration and of `Producers` ("Who moves to it"). WRITTEN AND NOT BUILT OR RUN YET:
the C++ service library's function (`checkerAccepts`) and its refusal of the value in
every other call; the moves of the sign-in, the guest sign-in, the sign-up's list write
and the node's own keys ("Who moves to it"), which are C++ services. A
hard-fork addition: one more value of `call`'s `flags`. No new call of the node and no new
byte of a transaction or a row.

What a comparison of the two testers shows until then (`rust/node/psitest/compare.py`).
The node program written in C++ lacks the flag's value AND the rule of 3.2: it still
reads a claim's 8 bytes as an account. Until it has that rule, every case that pushes a
transaction signed by a key is expected to pass on the Rust tester and not on the other
(by reading: no comparison has been run since the rule), and a
comparison run of such cases would show only that lack: they are not listed by name. The
cases `RUST_ONLY` names for this are those about the DOORS (a service that has a
checker's code asked) and the library's function.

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
  it, a node's own run is held to its own limit. THE CODE'S RUN IS COUNTED BESIDES, as the
  run of a transaction's claim is, and held to the most one claim can be given, `limit -
  setup` of the chain's claim gas pair (4.3, "A service's question": one rule for what a
  checker's run costs, whoever asked). Over that, the node refuses and the asker's run
  ends. The codes are counted with the services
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

Never an id handed in by whoever makes the request, on that requester's word. Said as
what is required: a caller that takes `true` as proof of an ACCOUNT's key must first have
had that id and that key matched against the chain's record of the account (its auth
service's answer for the claim); a `true` from code that only the request names proves
nothing about anybody. A caller may still ASK such code and be refused by its no, as the
sign-in does for every claim a request carries ("The sign-in's order"); it lets nobody
in on its yes. A node-local
service reads the id from the chain's state each time it asks; it does not keep an id in
its node-local data, where nothing replaces it when the chain's record changes.

The id decides more than the answer. The asked code decides how many places of the
asker's group one call takes: each new code it calls stays counted there ("The count"),
so a call takes from no place (its id was counted already and the code calls nothing
new) up to all the room that is left. After a call that was
answered, the asker's next new service or new id can therefore be refused, and its
transaction fails; the asker cannot see how many places a call took and cannot bound it.

**The library's function (Rust; its C++ twin is `checkerAccepts`, in `psibase/checker.hpp`
and `service/src/callInto.cpp`, written and not built or run yet).**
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
  Metering the time of compiling is not built here. Step 4 counts the run of the code
  that is asked and draws `setup` from it for each code it calls (4.3, "A service's
  question"), and nothing more: the asked code's own `setup` is taken from what the call
  may use and billed to nobody, and the asker's time does not see a compile. That stands
  open, and is one more reason the branch does not go on a chain that takes strangers'
  transactions.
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

**Who moves to it.** Each asks through the library's function, with an id from the
chain's state at the time of asking. WRITTEN IN C++, NOT BUILT OR RUN YET: the first four
rows (the whole build is their first check, and they run only on the Rust node until the
node program written in C++ has the flag's value). NOT BUILT: the last two.

| Who | What it has checked | Where its id comes from |
|---|---|---|
| sign-in (`RTransact`, `POST /login`) | that the request is signed by keys of the account | each claim's own 8 bytes, which are the REQUEST's, asked AFTER the account's auth service has taken the claims together: for a stored key that service holds one claim's id and key to its record, read then (`auth-sig`). A claim it did not need, and every claim of an account on `auth-any`, names code on the request's word alone |
| guest sign-in (`RTransact`, `POST /guest-login`) | that the request is signed by the key it brings, which no service has stored | the id of the code that an account the table allows for the key's type holds then (`checkerId`): the account the request names, or the type's default. No code there: refused in words |
| sign-up (`XSignup`'s list write) | that the write is signed by the key it brings, which no service has stored | the same, of the default account for the key's type |
| the node's own keys (`XKeys::askAs`) | a signature by a key the node holds | the claim's 8 bytes, where `isCurrentChecker` accepts them for the key (K3; otherwise `Claim must name a verifier allowed for its key`, before any code is asked); then the account's auth service is asked with the claim as it is. The caller forms the claim with the id of the code the key type's default checker account holds when it asks (`VaultSign::claim`): not an id kept with the key in the node's own data |
| node administration (the administrator's key) | that a request to administer the node is signed by the administrator's key | the same: a current checker of the key's type by the chain's state when it asks, never an id kept in node-local data or sent with the request |
| `Producers`, with step 5 | a candidate's proof of its key, and `verifyPop` | the id the candidate's claim names, where the consensus record LISTS code of that id ("Step 5", 5.5). (This row said "the id it settles for the key as `auth-sig` does". The service never went by the table of verifiers: it asks the flag of the account a claim names, and a finality key is of no type the table has.) `verifyPop` needs a function of the library for that action |

**The sign-in's order.** The account's auth service is asked FIRST (no account: 404; the
claims refused: `Login failed`), and only then is each claim's proof put to the code its
8 bytes name; that the sign-in is spent is recorded after all of it, as before. THE AUTH
SERVICE'S ANSWER IS WHAT LETS A REQUEST IN AS THE ACCOUNT: it says, from its record read
at that moment, that these claims are the account's, which for a stored key takes a
claim of the id AND the key (`auth-sig`). The code of a claim can only refuse the
request afterwards. What the order gives is that a request which nobody paid for has no
stored code run for an account whose auth service refuses its claims. Before, the
sign-in called the ACCOUNT whose number a claim's 8 bytes are and asked the auth service
afterwards, while `auth-sig` held the same bytes to an id: the mixed state of 3.3
("Before it joins").

Where the id that is asked comes from, claim by claim. The auth service is handed all
the claims together and says nothing of each one. For the claim it went by, the id is
the one in the chain's record of the account. For a claim it did not need, and for every
claim of an account whose auth service takes them all (`auth-any`), the id is the
request's and nothing else's: the code it names is asked all the same, in the request's
order until one says no, and its `true` proves nothing about anybody. That is the
library's rule ("Where the id comes from", and `checkerAccepts` in psibase/checker.hpp):
a caller that takes `true` as proof of an account's key must first have had that id and
key matched against the chain's record of the account; a `true` from code that only the
request names lets nobody in. So a request that carries a claim the account's record has
(the id and the key are public) passes the auth service whatever else it carries, and
can have stored code run by adding claims, with no signature of anybody's. That costs
the node time and signs nobody in (every claim's code must say yes), and it is held to
the bound below.

**The bound on one request.** A sign-in holds AT MOST 16 CLAIMS (`maxSignInClaims`, a
constant beside the door): one more is refused with 400, `a sign-in holds at most 16
claims`, before the auth service or any code is asked. The reason: a sign-in is one
request that nobody paid for, and anybody can form one that an account's auth service
passes. A person signs in with one key, an account of several holders with a few.

Beneath that cap, a sign-in that has claims is held to its header's budget by the
library's rule for a transaction's proofs (claims.md, section 7): the setups of all its
claims are within the gas the header states, or the request is refused before anything
is asked (`the budget is under the setup of its claims`). THE PAIR IS THE ONE
`signingHead` ANSWERS ON THE NODE THAT CHECKS THE SIGN-IN, AT THE MOMENT IT CHECKS:
`RTransact` reads it from `transact` then. That is the pair a signer who asked that node
for its head was told, so the two agree also between a change of the pair and the
change being final, when the answer still names a block before the change and carries
the pair before it (4.2); held to the record's current pair, a sign-in would be held
in that stretch to a pair its signer was not told. A sign-in names no block and is
never in one, so this is a node's own door and NO RULE BETWEEN NODES: no node checks
what another's door took. What `signingHead` answers is the pair in force for the block
it names (4.2): in the Rust build of `Transact`, and in the C++ build, the one in the
packages, as it is written since gofractally/psibase#3467 (not compiled where it was
written: 4.7, at its end). A set of packages built before that answers the default pair
whatever the chain's row holds, and the door there goes by the default pair. Where the
answer has no head, or a pair whose setup is 0 (under
which the rule would hold nothing), the door refuses with 503, `this chain has no limit
for proofs yet`, and never takes that for "no bound". Two things the door does NOT do.
It reads the budget of a sign-in with no claim not at all (the library's rule, and the
Rust node's check of a transaction, refuse one with no claim that states a budget other
than 0: B1 of 4.3). And it works out no limit for a run from the sign-in's budget, and
sums no runs (B3 and B4 are not made for a sign-in): each run is in the request's own
time, and is counted by the node's own rule for a service's question where the node
counts one (4.3; the Rust node does, under another pair than the door's: 4.6).

An account whose auth service takes every claim (`auth-any`) asks for no key: a request
is signed in as it with no claim at all, and with claims unless code that one of them
names says no. Such a request has whatever stored code its claims name run, within the
cap and the limits of the verify run itself (above).

**A claim of 8 zero bytes** in a sign-in is the node's to refuse, as it refuses a
transaction's (V1 of 3.2, `a transaction's claim names no code`): the request ends. (The
rule that a claim which names no service has exactly the empty proof is a block's, for a
producer without a key: header-v2.md, L4.)

**A door's refusal.** The function answers `true` or `false`, and a checker's own abort
text does not come through it. So each of the four refuses a proof in its own words,
`the claim's code did not accept the proof`, where the node refuses a transaction's claim
with the checker's text (V5). What the NODE refuses (an id no code has, a limit, a trap)
ends the request with the node's words.

**The node's own keys.** The node's vault gives a service a public key and signatures,
and no id (`NodeVault`, a call of the node; everything else of this is C++ services).
`VaultSign::claim` forms the claim, for `askAs` and for a transaction the node signs
alike. It takes the id of the code the default checker account holds at that moment, not
the id in the auth service's record (3.4 has a signer read the record): the two are the
same until the checker's account is given other code, and from then on the account's
auth service refuses the node's claim until the key is set again there. What a person
meets: after a checker's code is replaced, everything the node does for an account with
its own key is refused (`askAs`, and the transactions the node signs, such as an invite
or a hand-over) until that account's key is set again at its auth service, and nothing
says so before the first refusal.

**The other C++ signers of a transaction** (WRITTEN, NOT BUILT OR RUN). The hand-over of
x-admin (`XAdmin/src/Handover.cpp`) forms the claim of the transaction it has the vault
sign the same way, by `checkerId` and `keyClaim`, read when it asks; where the checker's
account holds no code the chain runs as a checker it answers 503 in words and makes no
transaction (never a claim of 8 zero bytes). The C++ tester library forms the claim of
every transaction and sign-in it signs with `TestChain::keyClaim`, the twin of the Rust
tester's `Chain::key_claim`: the id of the code the key type's default checker account
holds on the test's chain, read each time (`codeIdOf`), and the key; it aborts in words
where that account holds no code. `signTransaction` and `signLogin` have no other form.
A producer's claim and the claim of a snapshot's own signature (`programs/snapshot`)
still name a verify service's account: they move with step 5.

Tests (C++; WRITTEN, NOT BUILT OR RUN, the first whole build runs them, on the Rust
tester). `Transact-test.cpp`, two cases that a sign-in is had with the key and is not had
without it. They were WRITTEN AFTER the door's change, and committed (5b98150e97) on the
tree as it was before it: their commit's parent holds no change of the door, so that the
test program can be run there. "A sign-in by key: the claim names the checker's code by
its id, and the key's signature signs in" (on that tree, by reading: refused, since the
door called the account of the id's number and no account has it); and "No sign-in
without the key: an account whose number is the id of the checker's code answers for no
claim" (the test puts an account of that number into the chain's state, holding code that
answers `true`; then a sign-in as an account whose key is stored, under that account's
own claim, with a proof that is no signature; on that tree, by reading: signed in).

Then: "A sign-in's claims are the account's by its auth service, then accepted by the
code each names by id". What it holds, and whose rule each part is:

- a claim by id with the stored key's signature: signed in;
- the old form, the number of the checker's account, for a stored key: `Login failed`.
  That is `auth-sig`'s rule, and the door as it was refused it the same way; the DOOR's
  part is the same form sent as an account on `auth-any`, where no auth service stands
  before the code: refused by the node (`the claim names code this chain does not hold`),
  where the door as it was called the account and signed the request in;
- stored code that says yes to whoever asks, under another account's claim: refused by
  the auth service. With code that answers `true` this shows nothing of the ORDER (the
  request is refused under either); the order is held by the two variants whose code
  says no, by answering `false` and by aborting: asked first, either would be the door's
  refusal of the proof (500) and not the auth service's `Login failed` (400);
- a changed signature; every claim's code asked; an id no code has and the zero id; an
  account on `auth-any`, taken only for the one byte `01`;
- the cap: 16 claims taken, 17 refused in the cap's words, for an account on `auth-any`
  and for one with a stored key alike (so before the auth service is asked);
- a header without the budget.

"Test login" holds what the door refuses of a proof: a signature of the transaction's id
alone, and one made for a block's id where a sign-in is signed for 32 zero bytes, each
passes the auth service (the claim is the account's) and is refused by the claim's code,
in the door's words; and that the tester's own claim names the id and not the account.

The flag. "A guest sign-in is taken only where the code its key's checker holds accepts
the signature", and "A guest sign-in is refused where the key's checker account holds
code without the verify flag": the account keeps its code and loses the flag, and the
same request is refused in words. `XSignup-test.cpp`: "x-signup: a list is written only
where the code the key's checker holds accepts the signature", and "x-signup: a list is
not written where the key's checker account holds code without the verify flag". Either
would be taken if the check were "holds code" alone (`checkerCode`).

`XKeys-test.cpp`: "x-keys asks the code the key's checker holds now, and goes on only
where it answers true" and "x-keys asks only under a claim that names the code a checker
of the key's type holds now".

Not held by a test: the 503. A tester's chain has a head, and whatever pair its row
holds (a test can write one), the `Transact` of the packages, the C++ build, answers the
default pair: the door is never answered no head or a setup of 0 there.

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
    number the node cuts an abort at is `MAX_ABORT_BYTES` of `host-api.json`. The Rust
    node's number is a constant of its own, which this test holds to the table; the node
    program written in C++ has no such number yet.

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
the time being the caller's, and a run that times out inside such a call; the gas of an
index thread, where the call is refused (the gas of the asked code's own run is step 4's,
and tested there: 4.8, 29); a producer that defers (point 14);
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

## Step 4: the budget, metered and billed

WRITTEN OUT, AND BUILT IN THE RUST NODE (billing, 4.7, is no part of a node: below): the
engine's setting of 4.1
with its vectors (the engine crate); what the node draws from a check for its calls to the
node, for the codes it calls and for the memory its instances hold (4.1); the measurement
of the standard checkers under all of it (4.1, "Measured"); the order in which a counted
run enters code and the gas that goes with a call (4.4); the record of the pair, native
table 32, with the six checks of a put (4.2); the one check of all the proofs of a
transaction under its budget, at every place a node checks proofs (4.3); the same count for
the code a service asks (4.3, "A service's question"); and a node's own shortcut under the
budget (4.5). EVERY TRANSACTION THE RUST NODE CHECKS THE PROOFS OF IS HELD TO THE BUDGET IT
STATES. Each part below says BUILT or NOT BUILT. NOTHING OF THIS STEP IS IN THE NATIVE NODE
PROGRAM WRITTEN IN C++, which accepts any `claimBudget` (4.9): the two do not agree on a
block until it follows.
BILLING (4.7) IS THE WORK OF TWO SERVICES: it is built in the Rust builds of `Transact` and
`VirtualServer`. In the C++ build of `Transact`, which is the one in the packages, it is
WRITTEN AND WAS NOT COMPILED OR RUN WHERE IT WAS WRITTEN (4.7, at its end), so no run has
shown yet that a chain booted from the packages bills a transaction for its proofs.
The rule is `claims.md`, section 7; its functions are the library's (`claim_gas` of
`rust/psibase/src/claims.rs`, held to `vectors/claim-gas.json` since step 1). This step is
the node's part: what is counted, where the pair lives, the order of the checks and their
texts, and where the stated gas goes.

THE UNIT IS DECIDED: gas is what the engine counts under the node's cost table (4.1), and
`claims.md`, section 7, says what that count is. A grow costs its operator's weight
(`memory.grow` 32, `table.grow` 16) and nothing by its size (4.1, "A grow").

MEMORY IS PAID BY THE 64 KiB PAGE (4.1, "Memory"; DECIDED 26 December by the conductor, an
engineering settlement): a check costs `setup`, a quarter of `setup` for each page its
instances hold, and the count.

A transaction that changes the pair is held to the pair it writes as well as to the pair in
force (4.2, G6): the node asks it at the put, with what the check of the transaction's
proofs left.

THE NUMBERS ARE PROVISIONAL DEFAULTS FROM MEASUREMENT ON TWO HOSTS (4.1, "The numbers"):
a `limit` of 4,294,967,296 and a `setup` of 1,000,000 for a chain that has written no pair
of its own, and what a signer states for a check as a number for each verifier, in the
library's table of verifiers. The first two are changed by writing table 32; the needs are
a signer's statement and no rule between nodes.

### 4.1 The unit: what is counted in verify mode

Gas is counted for EVERY RUN OF VERIFY CODE NAMED BY ITS ID, whoever asked for it: the
check of a transaction's claim (3.2, 4.3), a node's own pre-check of one (4.5), and the
code a service asks by `call` with the flag value 3 (3.5). One rule for what a checker's
run costs. It is counted for nothing else of the node: not for a transaction's actions,
not for a producer's claim (a listed verify service, run by its account), not for a query;
those are billed by time or not at all, elsewhere, and this section says nothing of them.

A CHECK COSTS, AS ONE TOTAL,

```
setup  +  PAGE * (the pages its memory was made with + the pages it grew by)  +  the count
```

for the code that is asked, and the same three for each code it calls. It is accepted
only where its budget covers the whole. Where in a run the node takes each part is the
node's own matter and no rule: the total and the answer are the same wherever it is drawn.

- THE COUNT is everything the code itself executes, from the first operator it runs (the
  function its start section names, if it has one; then its `start` export) to the end of
  the check, across every code the check enters ("What the engine counts"), and what the
  node takes for each call the code makes to it ("The node's calls").
- `setup` is the flat charge for making a code ready ("`setup`").
- `PAGE` is the charge for each 64 KiB page of memory an instance holds ("Memory").

Making an instance (its data segments, its tables, its globals) is in no count: `setup`
and the pages stand for it, and it is bounded by the module's size and the limits for
proofs. The order that holds the count and the rest apart is 4.4's, "The order of calls".

**What the engine counts** (the engine is the one both native node programs link; gas is
its fuel, with the cost of each operator set by the node; BUILT as the engine setting
`Costs::EveryOperator` of `rust/node/psizam/src/engine/config.rs`, and held to
`vectors/claim-gas-unit.json`):

| What runs | Units |
|---|---|
| any operator but those below, where it is executed (also `nop`, `drop`, `block`, `loop`, `return`, `unreachable`, `br`; `loop` is one each time it is entered from above, not each turn) | 1 |
| `else`, `end` (they mark where a `block`, a `loop`, an `if` or a function body ends) | 0 |
| a load of any width and kind: of an integer, a float or a vector, and the 7 atomic loads (`i32.atomic.load` to `i64.atomic.load32_u`) | 16 |
| a store of any width and kind: the same, and the 7 atomic stores (`i32.atomic.store` to `i64.atomic.store32`) | 16 |
| an integer `div` or `rem` (32 or 64 bits, signed or not) | 4 |
| an integer `popcnt` (32 or 64 bits; the vector operator `i8x16.popcnt` is 1) | 4 |
| `call` (and `return_call`) | 64 |
| `call_indirect` (and `return_call_indirect`, `call_ref`, `return_call_ref`) | 64 |
| `if`, whichever arm runs | 8 |
| `br_if`, taken or not | 4 |
| `br_table`, wherever it goes | 8 |
| `memory.copy` | 32 |
| `memory.init` | 8 |
| `table.copy` | 4 |
| `table.init` | 4 |
| `elem.drop` | 8 |
| `table.grow` | 16 |
| `memory.grow` | 32 |
| `memory.fill` | 128 |
| a function of the module that BEGINS TO RUN, whoever entered it: a `call` or `call_indirect` of the module, or the node entering an export (`called`, `start`, the start function, `psibase_alloc`) | 1 more |
| `memory.fill`, `memory.copy`, `memory.init` | 1 more for each byte |
| `table.fill`, `table.copy`, `table.init` | 1 more for each element |
| `memory.grow`, `table.grow` | nothing more: the operator's own weight, whatever is asked and whatever is granted |

THE WEIGHTS (BUILT: `claim_weights` beside the cost table; `claim-gas-costs.json` lists
every entry, and the unit vectors hold a case of each weighted class). WHAT A UNIT IS
WORTH: no code we could write takes more than a nanosecond for it on either reference
host, under the default limits for proofs. An operator weighs more than 1 where a row of
the measuring test showed that at 1 a unit of it buys more than that; its weight is the
smallest power of two that brings its rows to at most a nanosecond a unit on both hosts
(the rows: `measure_what_a_counted_unit_buys` of the engine crate's tests, whose header
names the two hosts by kind: a laptop of the arm64 kind whose pages are 16 KiB, and an
x86-64 server whose pages are 4 KiB). AN ENTRY OF THE ENGINE'S TABLE IS ONE BYTE: no
operator can weigh more than 255, and the largest weight is 128. The entries for a size
(a byte, an element, a page) are one byte each as well.

EVERY WEIGHT IS CONSENSUS: a node that gives the engine another number for one operator
counts another total for the same run, and accepts a transaction the others refuse.

THE WEIGHTS FOLLOW THE WORST ROW, NOT THE USUAL COST. The count is not there to say what
a checker usually takes. With weights `w` and worst times `t`, what a budget of `B`
units bounds is `B` times the largest `t / w`. Weights that follow the worst row make
that factor a nanosecond; a flatter table makes it more, and a table of 1 for every
operator makes it the largest `t` there is (of the rows measured, a `memory.fill` of
nothing in memory that was never written: about 120 ns on the x86-64 server; a call
through a table is 58 ns there), and so lets a hostile checker run that much longer
against the count of the same honest one. So the counts of the honest checkers rising
several times is no loss: a budget is set from their new counts, and what shrinks is the
room a hostile checker has over an honest one.

The row that sets each weight, at the highest of the runs that count (what a round of the
row took and so one operator of it; what a unit of the row then takes at the weight,
with the plain operators of the row counted in). A run counts for a host only while the
host does nothing else, which the test's plain rows show.

| Operator | Weight | The row | Host | ns a round | ns an operator | ns a unit |
|---|---|---|---|---|---|---|
| a load | 16 | 64 loads, each of the address the last gave, each across the end of a 16 KiB page | arm64 | 997.8 | 15.6 | 0.965 |
| a store | 16 | 31 stores at constant addresses, each across the end of a 16 KiB page | arm64 | 467.5 | 15.1 | 0.826 |
| `call` | 64 | a chain of 19,999 functions, each a call of another in no order | x86-64 | 1,002,489 | 50.1 | 0.771 |
| `call_indirect` | 64 | a chain of 8,192 functions, each a call of another through the table | x86-64 | 477,999 | 58.3 | 0.884 |
| `if` | 8 | 100,000 `if`, each over 2 stores of an `else` that never runs | x86-64 | 615,624 | 6.2 | 0.684 |
| `br_if` | 4 | 100,000 `br_if`, each over 2 stores that never run | x86-64 | 546,478 | 5.5 | 0.910 |
| `br_table` | 8 | 30,000 `br_table`, each leaving over 24 stores that never run | x86-64 | 328,692 | 11.0 | 0.995 |
| `memory.copy` | 32 | 128 copies of 2 bytes from across the end of a 16 KiB page to across another | arm64 | 3,259.1 | 25.5 | 0.687 |
| `memory.init` | 8 | 128 of 2 bytes to across the end of a 4 KiB page | x86-64 | 1,236.9 | 9.7 | 0.740 |
| `table.copy` | 4 | 128 of one element, from one place in every 512 of the table to another | x86-64 | 800.3 | 6.3 | 0.775 |
| `table.init` | 4 | 128 of one element, to one place in every 512 of the table | x86-64 | 904.6 | 7.1 | 0.877 |

(`div` and `rem` 4, `popcnt` 4, `elem.drop` 8, `table.grow` 16, `memory.grow` 32 and
`memory.fill` 128 stand as they were, by their rows.) Two things to read the table with:

- THE BOUND IS FOR THE TWO HOSTS MEASURED, BY THESE ROWS, AND IT IS MEASURED AND NOT
  PROVEN. The two highest rows stand at 0.965 and 0.995 of a nanosecond a unit: another
  machine of the same kinds may pass 1, and so may another run of these two. The rows
  are the code thought of, and no proof over all code. Where a weight sat near a step,
  the highest of the runs stands: the chain of calls measured 949,805 to 1,002,489 ns a
  round over fifteen runs on the x86-64 server (47.5 to 50.1 ns a function), and the
  50.1 is what the 64 is held to; the `memory.init` row gave about 997 ns in twelve of
  its runs and 1,154 and 1,237 in two, and is 8 by the two. `br_table` IS THE ROW THAT
  IS NEAREST. In four runs on that server before these weights were compiled in it gave
  310,700 to 316,859 ns a round. In six runs with them it gave 328,692, 327,116,
  327,661, 325,261, 318,787 and 325,564. The fourth and the fifth of these are two runs
  of one compiled program, so 2% is the row's own spread from run to run, and the step
  from the four runs before is the table as it is compiled. THE ROW STANDS AT THE
  HIGHEST OF THE SIX, 328,692 ns, 0.995 ns a unit: WITHIN 0.6% OF THE BOUND ON THAT
  HOST. A run of it over 330,404 ns makes `br_table` 16. THE ARM64 HOST: nine runs, the
  last three with these weights compiled in and of every row, the `br_table` rows among
  them (0.691 at the highest of the three; the load of the table above is of these). A
  row found later that passes 1 is a failure of that test and an issue: the table is
  frozen for this set of rows.
- `if` AT 8 AND `br_if` AT 4 ARE WHAT A JUMP COSTS THAT THE PROCESSOR COULD NOT FORESEE
  (5 to 6 ns on the x86-64 server), and honest code pays it on every jump, foreseen
  or not. The same holds of a load, which is 16 for one across the end of a page while
  an honest checker's are from memory at hand, and of a call. That is the price of a
  bound: an honest checker's count is several times what its time is.

AT 1, AND NAMED HERE BECAUSE A CLAIM'S CODE MAY HOLD EACH OF THEM and no row of the
table above is theirs: both `select`s; `memory.size` (where `memory.grow` is 32);
`table.get`, `table.set`, `table.size` and `table.fill` (its elements count 1 each
besides); `ref.null`, `ref.is_null` and `ref.func`; `data.drop` (where `elem.drop` is 8);
and the wide arithmetic, `i64.add128`, `i64.sub128`, `i64.mul_wide_s` and `i64.mul_wide_u`
(0xFC 19 to 22). What each is held to, by its row of the same test where it has one (ns a
unit at 1, the other operators of the row counted in; each host at the highest of its runs
with these weights compiled in, six on the x86-64 server and three on the arm64 host):

| Operator | The row | x86-64 | arm64 |
|---|---|---|---|
| `i64.mul_wide_u` | a line of 1,024 with nothing between, each multiplying the two halves the last gave: a unit a multiplication | 0.899 | 0.723 |
| `i64.mul_wide_s` | the same | 0.900 | 0.722 |
| either, by a number that stays | 64, the two halves made one by `i64.xor` for the next: 3 units a multiplication | 0.360 | 0.307 |
| `table.set` | 128, each of one element in every 512 of the table, with its index and a `ref.func` | 0.610 | 0.109 |
| `table.fill` | 128, each of one element in every 512 | 0.391 | 0.145 |
| `table.get` and `ref.is_null` | 128 `table.get`, each of one element in every 512 and asked whether it is null | 0.147 | 0.067 |
| `table.get` | 8 of one element, each dropped | 0.079 | 0.061 |
| `memory.size` | 16, added up | 0.041 | 0.043 |
| `ref.func` | 8, each dropped | 0.038 | 0.020 |
| `data.drop` | 8 | 0.028 | 0.029 |

THE WIDE MULTIPLICATION IS THE ONE THAT IS NEAR: on the x86-64 server only `br_table`,
`memory.grow`, `memory.fill` and `br_if` have a row above it, each at its weight. It
takes two values and gives two, so code can be a line of it and nothing else, and a unit
is then one multiplication of 64 bits by 64 that the next waits for: 0.91 ns there, four
cycles where the plain `i64.mul` takes three. (In such a line the halves run to nothing
within the first round. The row "by a number that stays" is the same operator on values
that do not, and takes the same for a multiplication and the one cycle of its `i64.xor`
more: nothing times nothing is no quicker.) It matters for the counts: the stored
`verify-r1` holds 307 operators of the wide arithmetic, and a weight for them would move
its figure. NOT MEASURED, BY RECKONING FAR UNDER:
`i64.add128` and `i64.sub128` (an addition with its carry, and four values to fetch for
two given, so at least three units each in a line that waits); both `select`s (a move
on a condition, with three values to fetch); `table.size` (a number the instance
holds); `ref.null` (a constant). Rows for a `select` and for the wide additions are to
be added to the measuring test.

OF THE ATOMIC OPERATORS ONLY THE 7 LOADS AND THE 7 STORES WEIGH 16, as the loads and the
stores they are. The 49 that read, change and write (those with `rmw` in their names, the
7 `cmpxchg` among them), `memory.atomic.wait32`, `memory.atomic.wait64`,
`memory.atomic.notify` and `atomic.fence` are at 1, and none has a row. No claim's code
holds any atomic operator, weighed or not: every operator of the prefix 0xFE is refused
in code named by its id (`claims.md`, section 7; 4.3, line 18a of the list).

NO CODE A CLAIM NAMES HAS A TAIL CALL OR A CALL THROUGH A REFERENCE: verify code is stored
without tail calls, and the node admits no code with `call_ref`. The four entries
(`return_call`, `return_call_indirect`, `call_ref`, `return_call_ref`) are given the
weight of the call they stand beside all the same, so that no entry of a call is left
at 1.

So a call to a function of the module costs 65 before the function's own operators: 64
for `call`, 1 for the function. An operator that is not executed counts nothing. The count
does not hang on how the engine is set (the profile, service debugging, a pool of
instances: every vector is run under each), on the machine, or on the clock.

Why this and not "one for each operator" alone (decided, and `claims.md` amended): the
engine has no setting that leaves the function's unit out, and a bulk operator has to
cost by its size or one unit would buy a fill of the whole memory. Counting the operators
alone was possible with two corrections made by the node (the call operators at 0, 1
added for a call to the node and for each export the node enters); two implementations
would have to make them alike, which is where they drift. (The engine's own table, which
the index threads' gas is, counts nothing for `nop`, `drop`, `block`, `loop`, `return`,
`unreachable`, `else` and `end`. It is NOT used for claims.)

**The vectors of the unit** are `vectors/claim-gas-unit.json`: 40 modules small enough to
count by hand, each with the bytes of the module, the argument its export `run` is
called with, what the call has used when it ends, and the count spelled out. A case is run
in the order a node enters a claim's code (4.4): the instance is made, then given its gas,
then the function its start section names runs, then its export `start`, then `run`. Five
of the 40 are of that order: a start section, an export `start`, both (the count tells
which ran first), an active data segment and an active table segment (nothing for either).
Nine are of the weights: loads of every width and the other integer loads (with the
`i32.load8_u` of the active data segment's case, each of the twelve integer loads is
run), the seven integer stores, a `br_table` that goes to an entry and one that goes
past its entries, the integer division and remainder of 32 and of 64 bits, `popcnt`,
`elem.drop`; a `call`, a call through a table, an `if` by either arm, a `br_if` taken
and not, a fill, a copy and an init of memory, a copy and an init of a table, a grow of
memory and of a table are in the cases that were there, at their weight. (NO CASE RUNS A
LOAD OR A STORE OF A FLOAT OR OF A VECTOR, OR AN ATOMIC ONE, and no counted run can: code
named by its id holds no float, no vector and no atomic operator (`claims.md`, section 7;
4.3, line 18a of the list). Nor does a case run a tail call or a call through a
reference. Those entries of the table are at their weight all the same, and what holds
them is the table whole, below, and no run.)
`limits` has four modules with what a call does for each amount of gas around what it uses,
and `no_end` three that never end, wherever they loop (the start section's function, the
export `start`, the call): each stops with nothing left, whatever it is given. The Rust
node's engine crate runs the file's bytes and makes the file from its own tables
(`what_each_cost_table_counts`); the native node program written in C++ is to run the
same file.

**The table, whole** is `vectors/claim-gas-costs.json`: the cost of EVERY operator the
engine knows (628 of them), by the engine's name for it, and the 16 costs by size. The
node does not write the table out to make it: it takes the engine's own and sets the
entries it has a word on (`nop`, `drop`, `block`, `loop`, `return` and `unreachable` to 1;
the 86 operators that weigh more, to their weight; the two grows by size to 0), so what
an operator costs is the engine's word wherever the node says nothing.
An engine that moves (an operator it gains, a default it changes) would change a count
with no vector of the 40 noticing, unless a case happened to use that operator. So the
whole table is written out and compared: the Rust node's engine crate makes the file's
text from the table it gives the engine and fails where the file differs, byte for byte
(`the_cost_of_every_operator_is_written_out`, which also holds every entry to the rule
above: 1, and nothing for `else` and `end`). A build whose engine has another table fails
that test; it is a test and no check a running node makes. The file is to be made again
only by someone who has read what changed. The names are the engine's (its parser's
operator names, and its fields for the costs by size); eight of the costs by size are of a
proposal the node admits no code of.

A node that keeps compiled code from one run of the program to the next keeps a claim
engine's code UNDER A DIGEST OF THIS TABLE: code compiled under another table counts
otherwise and is not found. That is a node's own matter and no rule between nodes; it is
said here because the table changed once with the key as it was (the two grows by size,
from 1 to 0), and only the engine's own comparison of a loaded artifact with its settings
kept the old code out (found by the second reading). BUILT: `artifact_key` of
`rust/node/psizam/src/engine/cache.rs`, where a fixed word stood for the table;
`an_artifact_compiled_under_another_cost_table_is_not_reused`.

**A grow costs its operator's weight and nothing by its size. DECIDED** (BUILT: the two
entries of the node's cost table for a grow, `memory_grow_per_page` and
`table_grow_per_element`, are 0, and nine of the vectors hold a grow at the operator's
weight, 32 for `memory.grow` and 16 for `table.grow`: granted and refused, the amount
read, a constant, and a constant read from a local in straight code and in a loop, for
memory and for a table). (This paragraph was headed "A grow costs 1": it did, until the
operators were weighed, "The weights", above. What was decided here is the second half,
nothing by its size, and that stands.)

`memory.grow` and `table.grow` cost the operator's weight IN THE ENGINE'S COUNT, whatever
is asked and whatever is granted. What an instance may grow to is bounded by the limits
the code of a proof is held to (`max_pages`, `max_table_elements`), once for each
instance. The pages a memory grew by are paid all the same, by the node and not by the
operator: at the page's charge, read from the size of the memory when the entry that grew
it ends ("Memory", below). A refused grow leaves the memory as it was and costs the
weight alone.

Why not a unit for each page and element, which is the engine's own setting: the count
would hang on the engine's compiler. It counts the units of a bulk operator after the
operator has done its work, so that one which fails is not counted, EXCEPT where it sees
the size as a constant of at most 128: then it counts them before, without looking at the
outcome. For a fill, a copy or an init that changes nothing: they succeed or the run
fails. A grow can be refused and the run go on, and under that setting a refused grow of
one page counted the page where the compiler saw a constant and not where it did not
(the first two columns measured before the decision, with `memory.grow` at 1 as it then
was; the last column is the vector file's, with `memory.grow` at 32, which is 31 more in
every row, and in the last row 3 more for the `br_if` that ends the loop, which is 4):

| `memory.grow` of 1 page, refused (the memory's limit is 1 page) | With a unit for each page, the operator at 1 | With nothing for the page, the operator at 1 | Now: nothing for the page, the operator at 32 |
|---|---|---|---|
| the number of pages read from a parameter | 3: the function, `local.get`, `memory.grow` | 3 | 34 |
| the number of pages an `i32.const` | 4: the same 3, and 1 for the page | 3 | 34 |
| a constant, set to a local and read back, in straight code | 6: 5, and 1 for the page | 5 | 36 |
| the same inside a loop | 10: nothing for the page | 10 | 44 |

What a compiler sees as a constant is no property of a module that a rule could state:
the same local holding the same constant is seen in straight code and not in a loop. No
second implementation could follow it. With both entries at 0 nothing of that compiler is
left in the count. (A page or an element at 129 to 255 units would also have kept a
constant grow from being counted before its outcome, for as long as the engine keeps its
128: not taken.) Nor does the engine look at the gas left after a grow any more (4.4): it
has nothing to charge there.

**The node's calls** (BUILT in the Rust node: `claim_charge` and `charge_copied` of
`native_functions.rs`; the three numbers are the engine crate's `claim_draws`, written out
in `vectors/claim-gas-costs.json` as its member `node`;
`a_claims_code_pays_for_its_calls_to_the_node`). On top of the 64 the engine counts for the
`call` operator that makes it, a call to the node costs 500, taken before the call is
looked at, and then 1 for each byte the node copies out of or into the caller's memory:

| Call | Besides the 500 |
|---|---|
| `call` | the bytes of the arguments given; then the bytes of the answer written to the caller (the callee's return value, or the text of its abort) |
| `getResult` | the bytes written to the caller |
| `setRetval`, `writeConsole` | the bytes given |
| `importHandles` | the bytes written to the caller (the empty list, packed) |
| `exportHandles` | the bytes of the list given |
| `sha256` | 20 for each byte hashed, in place of 1; nothing for the 32 bytes written |
| `abortMessage` | NOTHING, not the 500 either: it ends the run |
| each of the 34 calls that 3.2 refuses | the 500, then the call's refusal |

The bytes written to a caller are those the destination rule writes (`host-api.md`,
section 1): at most the size of the destination the caller gave, or all of them where
the caller's `psibase_alloc` makes room; the operators `psibase_alloc` executes for that
are counted like any others. A hashed byte costs 20 because it takes that much longer
than a copied one (the index threads' measurement, `SHA256_BYTE`); section 7 names the
copied byte only. What the claim's own code is handed when it is entered (the packed
`VerifyArgs`) is not counted: `setup` covers it. The arguments a callee is handed are
the bytes its caller paid for in `call`.

A call the run cannot pay for is refused with `a run is over the budget` (4.4), before the
call is looked at where it is the 500, and before the bytes are copied where it is they.

**`setup`** (BUILT in the Rust node: `ExecutionContext::new`;
`a_code_a_claims_code_calls_draws_its_setup_once`) is the flat charge for making one code
ready in one check: finding it, loading it (compiling it, on a node that does not hold it
compiled) and making its one instance. It is the same whatever a node had to do: a node
that holds the module compiled and one that compiles it charge the same. One check makes
each code ready once (3.2, "The count"), so:

- the `setup` of the claim's own code is not drawn from the run: the transaction's budget
  holds one `setup` for each of its claims before anything runs (4.3, B2);
- a code the run calls draws `setup` from the run the first time the check enters it:
  after the callee is found (V2, V3 of 3.2; code the chain does not hold draws nothing
  and refuses as 3.2 says) and before it is loaded. A second call to it, and a call of a
  code to its own id, draw nothing. A run that has less than `setup` left is over its
  budget, and nothing is loaded for it.

**Memory: paid by the 64 KiB page. DECIDED 26 December by the conductor, an engineering
settlement** (BUILT in the Rust node: `ExecutionContext::new` and `pay_grown`; the
library's `claim_gas::page`; `the_memory_of_a_claims_code_is_paid_by_the_page`). THE
MEMORY A CHECK HOLDS IS PAID BY THE PAGE:

```
PAGE = setup / 4, rounded down          250,000 under the default pair
```

for each 64 KiB page of the memory of each instance the check makes (a module has one
memory at most: the engine admits no more): the pages the memory is made with (what the
module's memory declares as its least size) and the pages it grows by. The unit is the 64
KiB page of a module's memory whatever the size of the host's own pages. `PAGE` is made
from the row's `setup` and is no third number of table 32. A `setup` that 4 does not
divide gives the quotient rounded down (`setup` 1,000,003: 250,000), and a `setup` under 4
a `PAGE` of 0: on such a chain memory costs nothing, which is that chain's choice of
`setup` and is not refused.

- **Where the node draws it** (the node's own matter; the total is the rule). The pages an
  instance is made with are drawn before the instance is made, so before a byte of a data
  segment is copied and before anything of it runs: for a called code together with its
  `setup`; for the claim's own code, whose `setup` the budget already holds (B2), as the
  first draw from its run. The pages a memory grew by are drawn AT THE INSTANCE'S NEXT
  CALL TO THE NODE, before that call is charged or looked at, and when the entry that
  grew it ends, however it ends: the node reads the size of the instance's memory, which
  does not shrink, and draws for what is beyond the pages already paid. AN ABORT IS THE
  ONE CALL TO THE NODE WITH NO DRAW BEFORE IT: `abortMessage` is charged nothing and ends
  its entry at once, and what the entry grew by is drawn there, as for any entry that
  ends. So a code the run calls is given what is left AFTER its caller's growth. A RUN THAT CANNOT PAY IS
  OVER ITS BUDGET, with the same refusal as one that runs out of count (`a run is over
  the budget`), whatever else the entry did.
- **At the grow itself: a grow the run cannot pay ends it, before anything is mapped**
  (BUILT in the Rust node: `Instance::gate_grows` of the engine crate;
  `a_grow_a_run_cannot_pay_ends_it_at_the_grow_with_nothing_mapped`). The engine has two
  places a host could act at a `memory.grow`. Its own charge for a page is taken before
  or after the grow by what its compiler sees of the operand ("A grow costs its operator's
  weight and nothing by its size", above: the reason the two entries are 0). Its
  limiter is asked at every grow, before anything
  is mapped, but is handed no store: it can neither read the gas the run has left nor
  draw from it. So the size is read, and the draw made, where the node has the run in
  hand (above), which hangs on no host and no compiler; and the limiter is given A BOUND
  to ask with: what the run had left when the node last set or charged the instance's
  gas (each entry, each call to the node, each return of a code it called), less the
  price of the pages granted and not yet drawn. The gate keeps the two numbers apart
  and works the bound out at each grow. While code runs its gas only falls, and the
  price of a grant the engine then does not map is taken out of what is not yet drawn
  before the next grow is priced (below), so where a grow is priced the bound is never
  under what the run has left ONCE THE PAGES GRANTED AND MAPPED ARE PAID, and never
  over what the run had when the node last set its gas. (The gas itself holds the
  price of those pages until the node draws it: set at 25, with two pages at 10
  granted and mapped and one unit used since, the gas reads 24, 20 of it are owed, and
  the bound is 5 over the 4 the run has.) A GROW THE BOUND DOES NOT COVER IS ONE THE
  RUN CANNOT PAY, AND THE RUN ENDS THERE: over its budget, with nothing mapped and
  nothing after the grow run. A grow the bound covers is granted, and its price is
  not yet drawn until the node draws it. THE GATE DEPENDS ON THE NODE SETTING THE
  INSTANCE'S GAS AFTER EACH DRAW, before the instance runs on: from a draw until the
  gas is set the bound is the whole gas of the last set, which is over by what was
  drawn. Every draw of this node is followed by one (`Instance::grown_paid` says where).
  - `memory.grow` NEVER ANSWERS -1 FOR GAS: code could see that and go another way,
    which would be a rule between nodes. It answers -1 as before for a grow the limits
    for proofs or the memory's own maximum refuse, which is asked no price.
  - NO OUTCOME AND NO NUMBER CHANGES BY THIS. Gas only goes down, so a run whose grow
    is not covered at the grow could not have paid for it when its entry ended either:
    the same transactions are accepted and refused, a run that is accepted has used
    what it used before, and what is billed is the same. It is a node's own matter and
    no rule between nodes: another implementation may find the same run over at either
    place.
  - A GRANT THE ENGINE DOES NOT MAP IS NOT OWED (BUILT:
    `a_grant_the_host_did_not_map_is_not_owed`). The gate takes the price of a grow when
    it grants it, before anything is mapped, and a host with no memory to give then
    fails the grow: -1, and the memory as it was. The gate is told the size of the
    memory at every grow, and a memory does not shrink: one that is smaller than the
    last grant made it was not grown by that grant, whose price is taken out of what is
    not yet drawn before the new grow is priced. (The engine also says when a grow
    failed. The gate does not go by that: the engine says nothing when a grow is
    mapped, and it reports a failure also where it has not asked its limiter about the
    grow: in the pinned engine, `Memory::grow` of
    `crates/wasmtime/src/runtime/vm/memory.rs`, lines 587 to 593, before the limiter is
    asked at 596 to 603, for a size the memory's type cannot hold, which
    `crates/environ/src/types.rs`, lines 2536 to 2538, says only a memory of 1-byte
    pages has. This node's engine admits no such memory. On that path the last grant is
    one the report says nothing of, and may be one that was mapped. No test can make a
    host fail to map memory the limits allow, so this is held by tests of the gate
    itself, asked as the engine asks it.)
  - THE PRICE THAT GOES BACK NEVER LIFTS THE BOUND OVER THE GAS THE NODE LAST SET
    (BUILT: `a_price_given_back_does_not_lift_the_bound_over_the_gas_last_set`,
    `after_the_hosts_draw_a_price_not_mapped_is_not_held_against_the_run`,
    `only_the_price_of_the_grant_not_mapped_goes_back`). Between a grant the engine
    did not map and the next grow the node may set the run's gas, at a call to the
    node, to less than that grant's price, which is still counted as not yet drawn
    then. A bound kept as one number would be 0 there and have lost by how much, and
    the price going back at the next grow would lift it over what the node set: a run
    left with 8 would be granted a page that costs 10. So the gate keeps the gas last
    set and what is not yet drawn apart: a price that goes back only lowers the second.
    ONLY THE PRICE OF THE GRANT THAT WAS NOT MAPPED GOES BACK: what is not yet drawn of
    the grants before it, which were mapped, stays owed. And nothing can go back twice:
    a draw of the node leaves nothing as not yet drawn, and what goes back is taken
    from that and no further. (A draw also forgets the last grant; the bound is the
    same either way, and it shows only in the count of pages granted that tests read.)
  - OPEN, NOT BUILT: A HOST THAT CANNOT MAP MEMORY THE LIMITS ALLOW answers -1 where
    another host grants, and code can go another way by that answer, so two nodes can
    differ on a verdict. Such a host should stop as a node at fault and give no
    verdict.
  - WHAT HOLDS: in one run, the pages all its instances grow by, times `PAGE`, are never
    more than the gas the run was given, and a run given less than a grow costs maps
    nothing by it. With 4.3 ("What a check costs a node") that is of all the runs of
    one transaction's check together.
  - WHAT DOES NOT, OPEN: the bound is exact where the node last set the gas, not at the
    grow. A run that had the gas for a grow then, and has used it in operators since
    with no call to the node in between, is granted the grow all the same and is found
    over at its next call to the node or when its entry ends (the test has the
    smallest case: given exactly two pages' price when its entry begins, the run is
    three operators short at the grow). What a run can so map without paying is at most
    its gas divided by `PAGE` in pages, which is worth at most the time that gas buys
    in count ("What the charge is held to", below): so the work of a run is within
    TWICE what its gas buys, where a draw from what is truly left would hold it to
    once. Closing the rest needs the engine to hand its limiter the gas of the store,
    which is a change to the engine: NOT BUILT.
- **Every instance pays for its own memory.** A checker that calls other verify code pays
  for the memory of each instance the check makes, the callee's beside its own. A second
  entry of an instance the check already has (a second call to a code, a code that calls
  its own id or is called back) pays NOTHING FOR THE PAGES ALREADY PAID: only for what
  the memory has grown by since.
- **One rule wherever verify code runs:** a transaction's claim, the code a service asks
  with the flag value 3, each under the pair it is held to (4.3). A node's own pre-check
  has no pair in hand: it draws nothing for a page and keeps how many its run held, and
  the claim is held to its budget by them where its transaction is checked (4.5). Its
  gate is set like any other, with a price of 0 for a page: every grow the limits for
  proofs allow is granted, as before.
- **The limits for proofs: 8 pages where a chain wrote none, 512 at the most. DECIDED 26
  December by the conductor, an engineering settlement** (BUILT in the Rust node
  program: `WasmConfigRow::default_for` of the library; `wasm_config_of`, `check_limits`
  and `PROOF_PAGES_CEILING` of `native_functions`). THE MEMORY OF AN INSTANCE OF VERIFY
  CODE IS BOUNDED BY THE CHAIN'S LIMITS FOR PROOFS, `max_pages` of the row of native
  table 6: a module whose memory declares more as its least size is not admitted
  (`native WASM exceeds max_pages: 9 is more than 8`), and a grow beyond them is
  answered -1 and maps nothing.
  - THE DEFAULT IS 8 PAGES (512 KiB), where it was 512 (32 MiB): what the limits for
    proofs are on a chain that holds no row of them, and what `Transact` writes into
    the row where a chain's boot ends. Every other member is the default of the type,
    as it was. THE LIMITS FOR TRANSACTIONS ARE NOT CHANGED, 512 pages by default
    (`the_limits_for_proofs_allow_8_pages_where_a_chain_wrote_none`: a claim's code made
    with 8 pages runs and one made with 9 is not admitted; a grow to 8 is granted and a
    grow to 9 answered -1; the bytes of 9 pages run as a service of a transaction).
  - THE CEILING IS 512 PAGES (32 MiB), where it was the 65,536 a memory has room for.
    Limits for proofs that allow more are refused wherever a node takes limits from
    (4.3, "Where limits are held": a service's write and a row of a state delta, a
    header, the state of a snapshot file), in words of their own: `wasm configuration
    for proofs: max_pages is 513, above its ceiling of 512`. It is asked after the
    ceilings every table has and before the floor of the stack. The limits for
    transactions keep the ceiling of 65,536
    (`a_chain_holds_its_limits_for_proofs_to_512_pages`; the row of a state delta, the
    header and the file each in the test of its own door). (The limits for proofs
    have a second ceiling of their own, for the elements of a table: "Tables", below.)
  - A MISSING ROW HAS ONE MEANING WHEREVER THE NODE READS IT: the default of ITS TABLE
    (`WasmConfigRow::default_for(table)`, read by `native_functions::wasm_config_of` and
    by nothing else). For the limits for proofs that is what a claim's code is admitted
    and run under, what B2a to B2d ask (4.3), what the code a service asks about is held
    to (the flag value 3), and WHAT A BLOCK'S HEADER SAYS OF THE LIMITS where a block
    ends. The last makes the default A RULE BETWEEN NODES: a chain starts with a
    consensus that announces no limits, and its first block ends by announcing the
    limits its state holds for proofs, which are the default where no row is written
    by then. That is every chain booted from the packages (the boot writes the rows
    in `finishBoot`, the last of its transactions, in a later block) and every chain
    that never writes the row. So the 8 pages are in the consensus that block 1 of
    such a chain writes, and in the id of every block after it. Two recorded files
    hold such blocks and so the 8 pages
    (`rust/node/psinode-native/tests/data/index-block-vectors.txt`,
    `vectors/state-delta-reference.json`). Each reader is held by a test: the
    admission, the grow, the service's question and what the headers say by
    `the_limits_for_proofs_allow_8_pages_where_a_chain_wrote_none`, the last also by
    the two files. (B2a to B2d read the same limits by the same function; none of the
    four reads the pages, so no test tells 8 from 512 there.)
  - THE DEFAULT IS OF THE TABLE AND NOT OF THE TYPE. The row is one type for both tables
    and for what a header says of the limits, and its packed form holds every member
    whatever its value: a new default of the type would be the transactions' default
    as well, and would change what the type's reader makes of bytes that say nothing
    of proofs. So the defaults of the type stand, and the default of the proofs' table
    is a function beside the type.
  - WHAT FITS UNDER THE DEFAULT. The six checkers that have a Rust build are linked
    with the stack their manifest names (`stack-size`): `verify-k1`, `verify-r1`,
    `verify-bls`, `verify-384` and `verify-fn5` declare ONE page each and `verify-mld`
    five. `verify-br1`, which has a C++ build only, declares one page as the packages
    of a Linux build hold it. A Rust service linked with the linker's own stack of 1
    MiB declares 17 pages and is no longer admitted as a claim's code under the
    default. (The relay's checker, `verify-rly`, was such a service until it named one
    page, gofractally/psibase#3546; `cargo-psibase` now refuses to build a service
    flagged `isVerify` that names no `stack-size`.)
    (The conformance module of the node's tests declares 22: the four tests
    that run it as verify code give their chains limits for proofs that admit it.)
  - THE STATE OF THE TWO BUILDS. `Transact` writes the limits of both tables where a
    chain's boot ends (`finishBoot`). Its Rust build writes each table's own default
    (`a_booted_chain_holds_the_default_limits_of_each_table`, which is RED with the
    stored module of that build until the stored modules are rebuilt, and passes with
    a module built from this tree and named by `PROOF_LIMITS_TRANSACT_WASM`). Its C++
    build, which is the one the packages hold, has the same lines
    (`WasmConfigRow::defaultFor` beside the C++ row type, asked by `Transact.cpp` for
    each table). They were written on a machine that did not compile them; every Linux
    build since compiles and packs them, so a chain booted from the packages holds 8
    pages for proofs from `finishBoot` on. (Seen 28 Dec at c255d855f1: a test chain
    booted from the packages refused the relay's checker, then of 17 pages, with
    `17 is more than 8`.) The native node program written in C++ has
    neither the default of the proofs' table for a missing row nor the ceiling of 512
    yet: that is its catching up, and its tests of the two recorded files fail until
    then.
  - WHAT A UNIT IS WORTH ON A CHAIN THAT RAISES ITS ROW. A load weighs 16 by the rows of
    8 pages ("The weights", above). What a chain of loads takes for each counted unit
    rises with the size of the memory it walks, so on a chain that allows more than 8
    pages a counted unit of such code buys more of a node's time than the weight was
    set for. OWED: the table of that figure at each size up to 512 pages on both
    hosts, written with the numbers as they are measured again.
- **Tables.** NO CHARGE IS MADE FOR A TABLE'S ELEMENTS, AND WHAT A RUN CAN BE GRANTED OF
  THEM IS BOUNDED: 8,192 ELEMENTS AN INSTANCE, ON EVERY CHAIN. A `table.grow` costs the
  operator's weight whatever it asks ("A grow", above), and filling a table by the
  code's own operators is counted by the element (above). What bounds the elements:
  - CODE HAS ONE TABLE AT THE MOST. It is admission's own rule and no member of the
    limits: a second table and a table that is imported are refused for every code,
    whatever the limits say (`native WASM permits one table and one memory`, `native
    WASM permits function imports only`; the member that counts a module's tables has
    a ceiling of 1 besides). An instance is of one module, so it has one table.
  - THE TABLE HOLDS `max_table_elements` OF THE LIMITS FOR PROOFS AT THE MOST, where
    it is made (a module whose table declares more as its least size is not admitted:
    `native WASM exceeds max_table_elements: 8193 is more than 8192`) and through
    every grow (a grow past it is answered -1 and changes nothing). A table never
    shrinks, so that is the most one instance is ever granted.
  - THE LIMITS FOR PROOFS ALLOW A TABLE 8,192 ELEMENTS AT THE MOST: A CEILING OF THEIR
    OWN, like that of their pages, and it is the default of the member. DECIDED 26
    December by the conductor, an engineering settlement: a limit, not a price (BUILT
    in the Rust node program: `PROOF_TABLE_ELEMENTS_CEILING` and `check_limits` of
    `native_functions`). Limits for proofs that allow more are refused wherever a node
    takes limits from (4.3, "Where limits are held"), in words of their own: `wasm
    configuration for proofs: max_table_elements is 8193, above its ceiling of 8192`.
    It is asked after the ceilings every table has and after the proofs' ceiling of
    the pages, and before the floor of the stack. The limits for transactions keep
    the ceiling of every table of limits, 65,536 (4.3).

  So the bound is no figure of one chain: under no limits a state can hold is an
  instance of a claim's code granted more than 8,192 elements, 64 KiB of table. A code
  that code calls by its id is another instance, with a table of its own, and draws a
  `setup` of its own the first time the check enters it.

  WHY 8,192 AND NO MORE: WHAT AN UNCHARGED TABLE COSTS A NODE, MEASURED. One host
  (x86-64 Linux), a release build, before the ceilings and under limits built by hand
  (`measure_a_table_grown_by_one_grow` of `rust/node/psizam/tests/engine.rs`): an
  instance whose start function grows its table of one element to the number by one
  `table.grow`, made, started and ended, beside the same instance with a grow of
  nothing, on the engine of a claim's run without a pool and from the pool; the
  medians of 201.

  | Elements | Engine | The whole, µs | With a grow of nothing, µs | More, µs | ns an element |
  |---|---|---|---|---|---|
  | 8,192 | without a pool | 5.8 | 3.1 | 2.7 | 0.33 |
  | 8,192 | from the pool | 3.9 | 1.8 | 2.1 | 0.26 |
  | 65,536 | without a pool | 21.1 | 3.0 | 18.1 | 0.28 |
  | 65,536 | from the pool | 78.2 | 1.7 | 76.5 | 1.17 |
  | 1,048,576 | without a pool | 370.2 | 3.1 | 367.1 | 0.35 |

  On that host and build a unit of the four stored checkers takes 0.022 ns (BLS) to
  0.077 ns (P-384), by `what_the_stored_checkers_use` run the same way, so `setup`,
  1,000,000 units, is worth 22 to 77 µs there. A table of 8,192 elements is then
  worth 27,000 to 123,000 units, 3% to 12% of `setup`: the kind of cost the `setup`
  pays for, like making the instance. One of 65,536, which the ceiling of every table
  allows, is worth 235,000 to 3,480,000 units, from a quarter of `setup` to three and
  a half times it; one of 1,048,576, which that ceiling was before, 5 to 17 times.
  Neither is within `setup`, and the same bytes as memory are charged by the page.
  THE FIGURES ARE OF ONE HOST AND ONE BUILD; no second host was measured for this.
  (Filled by a segment where it is made, a table of 8,192 added about 1 µs to an
  instance of 512 pages on the host of "The numbers", below: 28.8 µs for 27.6 µs.)
  The tests: `the_table_of_a_claims_code_is_one_and_grows_to_the_limit_and_no_further`
  of the engine's tests for the first two, and for the ceiling
  `a_chain_holds_its_limits_for_proofs_to_a_table_of_8192_elements` and the test of
  each other place limits enter a state (4.8, 37).
- **What this does not cover.** It is the budget of verify code only. The run of a
  transaction's actions, of a query or of any other service is billed by time, elsewhere,
  and holds its memory by its own limits; a producer's claim (a listed verify service) is
  not counted at all.

Why a page is charged, and what the charge is held to. The budget bounds a node's time by
the costliest time a charged unit can buy, not by the cheapest: a unit takes up to three
times as long in one standard checker as in another, and a limit is read at the costliest.
So the charge for a page is right where THE TIME A CHARGED UNIT BUYS IN A RUN THAT WRITES
EVERY PAGE IT HOLDS IS AT MOST WHAT A UNIT BUYS IN THE COSTLIEST STANDARD CHECKER. "The
numbers", 2, below, has the measurement that asked for a charge (memory a run WRITES was
paid by neither `setup` nor the count, 50 to 100 times under what it took), the figures
of two hosts for the comparison (it holds on both, with about a factor of two), what is
not covered and why the bound does not need it, and what would make the charge wrong.

**Measured: what the standard checkers use** (BUILT: `what_the_stored_checkers_use` of the
Rust node's `tests/claim_gas_checkers.rs`, which pins the counts and prints the times;
`cargo test -p psinode-native --test claim_gas_checkers -- --nocapture`). The Rust builds
of the four verify services, as the Rust node's tests store them, each run as the node
runs verify code: a context of its own, the instance made for the run, ample gas, the
node drawing as it does under the default pair. One check that is accepted and one that
is refused (a signature over another hash; for `verifyPop`, of another account). The
count is the engine's, by the table above, WITH THE NODE'S CALLS: an accepted check makes
one (`setRetval` with one byte: 501), a refused one aborts (nothing). Beside the count the
node draws a page for each 64 KiB the checker's instance holds ("Memory"): the last
column. The P-384 signatures are
the eight of the verifier's own vector file (`packages/system/VerifyP384/listing/
signer-vectors.json`: a key, the 32 bytes signed and the proof of each), so the node's
tests depend on nothing more for them.

EVERY NUMBER FROM HERE TO "THE NUMBERS" IS OF BEFORE THE WEIGHTS, AND IS TO BE WRITTEN
AGAIN ON THE JOINED TREE: the counts are of the runs made while every operator counted 1,
on the modules as they were stored then (`verify-384` with 17 pages), and every time
"for each unit" is of those counts. UNDER THE WEIGHTS ("The weights", above), with the
modules as the tree stores them now, each linked with the stack its manifest names and so
declaring ONE page, the test measured on 26 December on an x86-64 Linux host, twice, in
two separate builds of two trees with the engine compiled from each, and on the arm64 Mac
from one of the trees: an accepted check counted 13,043,687 (K1), 27,611,120 (R1),
866,949,969 and 866,945,014 (BLS `verifySys` and `verifyPop`) and 127,942,902 (P-384), a
module's `start` 6,603, and the most the node drew for one check was 13,464,847,
27,984,226, 867,199,969 and 128,192,902, the same to the unit in the three runs. THE
FOUR MODULES ARE BUILT AGAIN SINCE, with the claim that names its code by the whole hash
(H.2), and measured again, on the arm64 Mac only so far: an accepted check counts
13,050,785 (K1), 27,618,218 (R1), 866,957,006 and 866,944,949 (BLS `verifySys` and
`verifyPop`) and 127,950,060 (P-384), a module's `start` 6,603 (K1, R1, BLS) and 6,169
(P-384), and the most the node draws for one check is 13,471,945, 27,991,324,
867,207,006 and 128,200,060. Those four are what the library records and what "The
numbers", 1, is made from; the needs made from them by the rule are the same as before.
The x86-64 host's run of the same test on these modules is owed: it fails there where a
figure differs by one unit. On the x86-64 host a unit of a checker took, with the
modules of before, 0.017 ns (K1, R1), 0.010 ns (BLS) and 0.058 ns
(P-384), the node's own code not optimized; the checks themselves took what they take
below, within a twentieth, and an instance 36 to 42 µs to make, start and end. The Mac's
times under the weights are of a loaded machine and are owed.

| Check | Module, bytes | Accepted | The same on its instance | Refused | The module's `start` | Pages of its instance |
|---|---|---|---|---|---|---|
| K1 `verifySys` | 108,902 | 4,994,109 | 4,992,522 | 4,992,408 | 1,587 | 1 |
| R1 `verifySys` | 97,955 | 9,449,654 | 9,448,067 | 9,447,956 | 1,587 | 1 |
| BLS `verifySys` | 137,711 | 299,540,819 | 299,539,232 | 299,539,091 | 1,587 | 1 |
| BLS `verifyPop` (called by a service, by its account) | the same module | 299,540,045 | 299,538,458 | 299,538,193 | 1,587 | 1 (no claim: none is drawn) |
| P-384 `verifySys` | 207,176 | 96,333,284 | 96,331,697 | 96,331,607 | 1,587 | 17 |

- The count is the same on every run of one check, whether or not the module was
  compiled for that run.
- It was the same with nothing for the size of a grow as it was with a unit for each
  page and element (measured under both with the operator at 1, before `verify-384` was
  among them and before the operators were weighed): none of the three is granted a
  `memory.grow` or a `table.grow` in what is counted. So the pages of each
  instance are those its module's memory declares, for every input: 1, 1, 1 and 17, which
  the test holds.
- It moves with the key and with what is signed for K1 and R1. Over 32 other keys and
  hashes: K1 4,959,424 to 5,051,522 (0.9% either side of the middle), R1 9,408,345 to
  9,488,520 (0.4%). BLS used the same for each of 8, and P-384 the same for each of the
  8 signatures of its vector file, each by its own key over its own 32 bytes. THE LARGEST
  OF 32 IS NO BOUND: nothing here says what the most costly key and hash use.
- OVER ACCEPTED AND REFUSED INPUTS (the same test, pinned as `SEEN`). For each checker:
  those keys and hashes, each key in both forms a key has; each signature refused by the
  whole arithmetic (given another hash, given another key, the key in either form); and
  what is refused before the arithmetic, once each. The least and the most of each kind:

  | Input | K1 (32 keys) | R1 (32 keys) | P-384 (8 keys) |
  |---|---|---|---|
  | accepted, the key compressed | 4,959,424 to 5,051,522 | 9,408,345 to 9,488,520 | 96,333,284 |
  | accepted, the key uncompressed | 4,802,016 to 4,894,114 | 9,298,112 to 9,378,287 | 94,069,794 |
  | refused: another hash, the key compressed | 4,957,723 to 5,049,821 | 9,406,647 to 9,486,822 | 96,331,607 |
  | refused: another hash, the key uncompressed | 4,800,315 to 4,892,413 | 9,296,414 to 9,376,589 | 94,068,066 |
  | refused: another key, compressed | 4,957,723 to 5,049,821 | 9,406,647 to 9,486,822 | 96,331,607 |
  | refused: another key, uncompressed | 4,800,315 to 4,892,413 | 9,296,414 to 9,376,589 | 94,068,066 |
  | refused: the high `s` | 178,550 | 12,363 | 2,332,899 |
  | refused: an `s` of zero | 177,966 | 133,129 | 2,321,026 |
  | refused: a proof one byte short | 10,752 | 10,893 | 12,953 |
  | refused: a key that is no point of the curve | 174,820 | 130,014 | 2,316,216 |

  | Input | BLS `verifySys` (8 keys) |
  |---|---|
  | accepted | 299,540,819 |
  | refused: another hash | 299,539,091 |
  | refused: another key | 299,539,091 |
  | refused: the key in the uncompressed form (a key has one form, 48 bytes) | 14,164 |
  | refused: a proof one byte short (found after the key is taken) | 11,661,425 |
  | refused: a proof that is a point outside the group | 27,962,348 |
  | refused: a key that is a point outside the group | 11,661,148 |

  What it shows: THE MOST A CHECK USED IS AN ACCEPTED CHECK WITH THE KEY COMPRESSED, for
  every checker. A key in the uncompressed form uses less (the checker does not have to
  find `y`: 157,408 fewer for K1, 110,233 for R1, 2,263,490 for P-384). A signature
  refused by the whole arithmetic uses what an accepted one does, less the answer (about
  1,700 fewer, 501 of them the call to the node): it is checked to the end. What is
  refused before the arithmetic uses a small part. It is still a measurement of the
  inputs tried and NO
  BOUND: a checker's arithmetic takes more or fewer steps with the numbers it is given
  (K1 and R1 move by 2% over 32 keys), and nothing here finds the input that takes most.
- THE COUNT IS OF THIS CODE, AND EVERY NUMBER HERE IS OF ONE BUILD: the Rust build of
  the verifier as this tree stores it for the Rust node's tests
  (`tests/data/verify-{k1,r1,bls,384}-service.wasm`, each made by the `build.sh` beside
  its service's Rust sources). A checker built again, by another compiler, on another
  machine or from other sources, is other code with another id and perhaps another
  count. The packages a build makes hold Rust builds of the same sources for all four
  (K1, R1 and BLS since the packages took the Rust builds of six system services;
  `verify-384` has no other build), and NOTHING HOLDS A PACKAGE'S MODULE TO THE STORED
  BYTES: the numbers are of what a chain runs only where a build's own modules are
  measured, as below. The C++ builds of K1, R1 and BLS are in no package now and are not
  measured. `verify-br1` has a C++ build only and is not measured here.
- A BUILD MEASURES THE MODULES OF ITS OWN PACKAGES by naming them to the test in the
  environment: `CLAIM_GAS_VERIFY_K1`, `_R1`, `_BLS` and `_384` are each the path of a
  module that takes the stored one's place, and `CLAIM_GAS_VERIFY_BR1` is the module of
  `verify-br1`, which is given the keys and the signatures of R1. A NAMED MODULE IS HELD
  TO THE RULE FOR A CLAIM'S CODE LIKE ANY OTHER, and of `verify-br1` both have been seen:
  a module that holds a vector type or operator, as the C++ build of services makes it
  while it asks for vector instructions, is refused before anything of it runs, and the
  test fails at its first check with the rule's words (`the type v128: a claim's code may
  hold none`); a module that holds none, built from the same sources without asking for
  them, is admitted and its checks are measured as those of the others are. Nothing
  is pinned for a module that was named. WHAT A SIGNER STATES MUST COVER IT ALL THE
  SAME, or the test fails; for `verify-br1`, which has no number, the test prints the
  largest seen and what the rule of the numbers makes of it. A package is a zip archive
  that holds its module as `service/<account>.wasm`. The one command, in `rust/node`, with
  `B` the folder of a whole build (NOT RUN HERE: this machine has no whole build):

  ```
  for v in K1:k1 R1:r1 Bls:bls P384:384 Br1:br1; do \
    unzip -p $B/share/psibase/packages/Verify${v%:*}.psi service/verify-${v#*:}.wasm \
      > /tmp/verify-${v#*:}.wasm; \
  done; \
  CLAIM_GAS_VERIFY_K1=/tmp/verify-k1.wasm CLAIM_GAS_VERIFY_R1=/tmp/verify-r1.wasm \
  CLAIM_GAS_VERIFY_BLS=/tmp/verify-bls.wasm CLAIM_GAS_VERIFY_384=/tmp/verify-384.wasm \
  CLAIM_GAS_VERIFY_BR1=/tmp/verify-br1.wasm \
  cargo test --locked -p psinode-native --test claim_gas_checkers -- --nocapture
  ```
- THE MOST THE NODE DREW FOR ONE CHECK of each checker, over all of the above: the
  largest count (with the one call to the node an accepted check makes, 501) and the
  pages of the instance, at 250,000 a page under the default pair:

  | Checker | The largest count | Pages | The most drawn for one check |
  |---|---|---|---|
  | K1 | 5,051,522 | 1 | 5,301,522 |
  | R1 | 9,488,520 | 1 | 9,738,520 |
  | BLS `verifySys` | 299,540,819 | 1 | 299,790,819 |
  | P-384 | 96,333,284 | 17 | 100,583,284 |

  The last column is everything the node takes from a claim's run, and so everything a
  signer has to state for it beyond `setup`. These four figures are what the needs are
  made from, and the library records each beside its need (`VERIFY_K1_MEASURED` and the
  like); the test fails where a stored module no longer measures its figure, to the
  unit.

MAKING AN INSTANCE IS IN NO COUNT, AND IT IS THE NODE'S ORDER OF CALLS THAT KEEPS IT OUT,
NOT THE ENGINE. The engine does count while it makes an instance: the code by which it
sets a module up counts the initialisers of the globals, the elements of the active table
segments, and the bytes of the active data segments where it copies them. Where the host
maps a data segment in place of copying it, nothing is counted for it: that number differs
from host to host. The node throws the whole of it away. An instance is made before it is
given its gas, and the gas it is then given is the run's (4.4, "The order of calls"), so no
number that hangs on a host is in what a run used. (This section said before that the
engine counts nothing there. Found wrong by the second reading; the counts were right, the
reason given for them was not.) The parts of getting an instance ready that ARE in the
count are those the module itself executes: the function its start section names, and its
`start` export (for these three the setup of the Rust runtime: 1,587 units, the same for
each). By this section they are drawn from the run, not from `setup`. So what `setup`
stands for can be told in time only. The test prints it (the median of 21 runs each; one
arm64 desktop machine with other work going on; NOT PINNED, and no rule):

| Check | Build of the node | Make the instance | Its `start` | End the instance | The three | The rest of the check | For each unit |
|---|---|---|---|---|---|---|---|
| K1 `verifySys` | release | 5.6 µs | 0.3 µs | 5.2 µs | 11.1 µs | 0.173 ms | 0.035 ns |
| R1 `verifySys` | release | 10.4 µs | 0.7 µs | 7.7 µs | 18.8 µs | 0.418 ms | 0.044 ns |
| BLS `verifySys` | release | 18.5 µs | 1.2 µs | 12.1 µs | 31.8 µs | 8.090 ms | 0.027 ns |
| BLS `verifyPop` | release | 19.3 µs | 1.4 µs | 12.7 µs | 33.4 µs | 7.913 ms | 0.026 ns |
| K1 `verifySys` | not optimized | 25.3 µs | 2.3 µs | 10.8 µs | 38.4 µs | 0.184 ms | 0.037 ns |
| R1 `verifySys` | not optimized | 13.8 µs | 1.5 µs | 6.1 µs | 21.4 µs | 0.341 ms | 0.036 ns |
| BLS `verifySys` | not optimized | 45.4 µs | 3.8 µs | 25.5 µs | 74.7 µs | 6.454 ms | 0.022 ns |
| BLS `verifyPop` | not optimized | 41.9 µs | 3.2 µs | 24.6 µs | 69.7 µs | 6.522 ms | 0.022 ns |
| P-384 `verifySys` | not optimized, another day | 75.5 µs | 6.0 µs | 72.6 µs | 154.1 µs | 4.438 ms | 0.046 ns |

("Not optimized" is the node's own code only: the engine and the code it compiles are
optimized in both builds, so the run of a checker is the same code in both, and the two
sets of rows differ in the run by what else the machine was doing. Read the times to a
factor of two, no closer. The row of P-384 is of a later run with the machine busier: in
that run the other four lines took 51 to 59 µs to make an instance and 0.033 to 0.057 ns
for each unit.) The first run of a module in a process compiles it: 23 to 39 ms for each
of the three, 82 ms for P-384's in its run, once for a node that keeps what it compiled.

THE SAME TEST ON A SECOND HOST, an x86_64 Linux machine with pages of 4 KiB (one run, the
node's own code not optimized; NOT PINNED, and no rule). Every count was the one of the
tables above, to the unit: the test holds them and passed. The times:

| Check | Make the instance | Its `start` | End the instance | The three | The rest of the check | For each unit |
|---|---|---|---|---|---|---|
| K1 `verifySys` | 20.4 µs | 3.5 µs | 11.8 µs | 35.7 µs | 0.219 ms | 0.044 ns |
| R1 `verifySys` | 20.4 µs | 3.6 µs | 12.0 µs | 36.0 µs | 0.458 ms | 0.048 ns |
| BLS `verifySys` | 23.2 µs | 4.1 µs | 14.2 µs | 41.5 µs | 8.426 ms | 0.028 ns |
| BLS `verifyPop` | 21.6 µs | 3.9 µs | 13.3 µs | 38.8 µs | 8.402 ms | 0.028 ns |
| P-384 `verifySys` | 22.0 µs | 7.9 µs | 21.7 µs | 51.6 µs | 7.735 ms | 0.080 ns |

(The first run of a module compiled it in 43 to 56 ms for the three and in 108 ms for
P-384's.)

So: on the arm64 Mac a unit is 0.02 to 0.045 ns of one core, and a K1 check about 0.18
ms, R1 0.35 to 0.4 ms, BLS 6.5 to 8 ms; making an instance, entering its `start` and
ending it take 11 to 33 µs in the release build, which is what 250,000 to 1,300,000
units take to run. On the x86_64 Linux machine a unit is 0.028 to 0.080 ns, a K1 check
0.22 ms, R1 0.46 ms, BLS 8.4 ms and P-384 7.7 ms; the three take 36 to 52 µs, which is
what 450,000 to 1,850,000 units take to run there. A UNIT IS NOT ONE TIME: on one host,
in one run, a unit of P-384's arithmetic took nearly three times what a unit of BLS's
took (0.080 ns for 0.028 ns). What a number of units is worth in time is therefore a
range, and a bound on a node's time is made at its costly end ("The numbers", 2).

**The numbers. DECIDED: PROVISIONAL DEFAULTS FROM MEASUREMENT ON TWO HOSTS** (BUILT in
the Rust library; the C++, the TypeScript and the Python library have the numbers of
before: 4.9). Each can change as is said with it.

1. **What a signer states for a check: a number for each verifier, in ONE place.** The
   library's table of verifiers (`rust/psibase/src/verifier.rs`, where the verifiers
   allowed for a type of key already are) has what a signer states for one check by a
   verifier, beyond `setup`:

   | Verifier | The most the node drew for one check: the count with its call, and the pages | A signer states |
   |---|---|---|
   | `verify-k1` | 13,471,945 | 18,000,000 |
   | `verify-r1` | 27,991,324 | 36,500,000 |
   | `verify-bls` (`verifySys`, one key) | 867,207,006 | 1,127,500,000 |
   | `verify-384` | 128,200,060 | 167,000,000 |

   **ONE RULE MAKES ALL FOUR. DECIDED.** A need is THE MOST THE NODE DREW FROM THE RUN OF
   ONE CHECK by that checker as measured, over accepted and refused inputs: the count with
   its call and the pages of its instance ("Measured", above), and 30% more, up to a
   multiple of 500,000: the least multiple of 500,000 that is not under 13/10 of the
   figure (`need_by_the_rule`). One rule and no second term: the page charge is in the
   figure, not added to the need. `setup` is NOT in it: a signer's budget adds one `setup`
   for each claim from the pair it read (`claim_gas::budget`). Why a rule and not a number
   set by eye, which three of these were: a number set by eye cannot be made again when a
   checker is built again, nor by another implementation; and the 10% that `verify-bls`
   had is thin against a compiler that builds the same source otherwise. THE 30% IS A
   JUDGEMENT, NOT A BOUND: it is room for the keys and hashes not tried and for a build
   that counts a little otherwise, and nothing shows that no input uses more. The library
   has each need as the rule of the figure recorded beside it, so a need cannot drift from
   the rule (`every_need_is_made_by_the_one_rule_from_its_measured_figure`), and the Rust
   node's measurement holds each figure to what the node draws for the stored module, to
   the unit. A verifier that is not measured gets its number by the same rule when it is.

   THE FIGURES OF THE TABLE ARE OF THE FOUR MODULES AS THEY ARE BUILT AGAIN with the
   claim that names its code by the whole hash (H.2), MEASURED ON THE arm64 MAC ONLY SO
   FAR: the run of the same test on the x86_64 host is owed, and the test fails there
   where a figure differs by one unit. Each figure is about 7,100 over the one of the
   modules before (13,464,847, 27,984,226, 867,199,969 and 128,192,902), and every need
   is the one it was. What follows is of those figures of before.

   THE FOUR FIGURES WERE MEASURED UNDER THE WEIGHTS ON TWO HOSTS AND WERE THE SAME ON
   BOTH, TO THE UNIT: an arm64 Mac, whose own pages are 16 KiB, and an x86_64 Linux machine
   with 4 KiB pages, there twice, in two separate builds of two trees, each run with the
   engine compiled from its own tree. The same test (`what_the_stored_checkers_use`),
   which fails where a figure differs by one unit, printed 13,464,847 (K1), 27,984,226
   (R1), 867,199,969 (BLS) and 128,192,902 (P-384) as the most drawn for one check in
   each of the three runs, and the same counts of an accepted and of a refused check.
   (The three runs were of trees whose library still held the figures of before the
   weights, 5,301,522, 9,738,520, 299,790,819 and 100,583,284: each passed every pin of
   a count and failed at the comparison with the library's figure, and nowhere else.
   With the figures here the test passes on the x86_64 host; it is not run again on the
   Mac with them.) That is what the rule says should be: a count hangs on no machine
   (4.1) and a page is 64 KiB on every host, so what is drawn is arithmetic every node
   does alike. IT WAS SEEN, NOT ONLY PREDICTED. What differs between the hosts is time,
   and time is in no figure ("Measured" has the times of before the weights; the Mac's
   under them are of a loaded machine and are owed).

   STILL OWED, by the same rule and from a build that has them: `verify-br1`,
   `verify-fn5` and `verify-mld` ("Not measured, and given no number", below).

   THE FIGURES HOLD THE PAGES AT THE DEFAULT `setup` (250,000 a page). On a chain that
   has written a larger `setup` a page costs more, and a check draws more than was
   measured: at a `setup` of 20,000,000 the one page of a check by `verify-k1` is
   5,000,000 and the check 18,214,847, which 18,000,000 does not cover (the first such
   `setup` for each type of key: 3.4, "The library's own signer states under the pair it
   is given"). SO THE LIBRARY'S TABLE HOLDS A NEED IN TWO PARTS (`CheckNeed`): the units,
   which hang on no pair, and the pages, as a count. (Since step 5i a need has a third
   part, the codes a check calls, each at the pair's `setup`: 5.7. It is 0 for every
   checker of the table, and no number here moved.) Under a pair the need is the units
   and each page at that pair's price, and the functions that take a pair, a head's among
   them, state that (3.4, "What holds under a head's pair", with the numbers). The
   functions that take no pair state the need under the default pair: they are for a
   chain with the default pair and for the numbers of this text, and no signer of the
   library asks them. Its own signer takes each key's need under the pair it is given
   (3.4, "The library's own signer states under the pair it is given"). A signer can
   state its needs itself (`sign_transaction_stating`).

   `check_need(verifier)` is the number under the default pair, and
   `check_need_parts(verifier)` its parts; `key_check_need(key)`, the number of the
   default verifier of a key's type under the default pair, and
   `key_check_need_parts(key)` its parts, which the library's signer takes under its
   pair for each key it signs with; `check_needs`, those of several verifiers in their
   order;
   `signature_budget(pair, verifiers)`, the budget that covers them under that pair. One
   figure for every check (50,000,000, as it was) covers K1 3.7 times over and R1 1.8
   times AND DOES NOT COVER BLS, which draws seventeen times it, nor P-384, which draws
   two and a half times it; one figure that covered BLS would have every K1 signer state,
   and be billed for, more than sixty times what its check uses.

   - **A signer's statement, not consensus.** A node holds a transaction to the budget
     its header states, whatever its signer went by. These numbers change with the
     library, and no rule between nodes changes with them.
   - **By the type of the key, never by the id. DECIDED.** A transaction's claim names
     code by its id (3.2), and a signer is handed the id with the key (3.4). The need a
     signer states for a key is the number of the DEFAULT VERIFIER OF THE KEY'S TYPE
     (`verifier_for(key)`, the function that also picks the checker whose id a key no
     record holds is given: `Checkers::for_key`). The id is opaque here and is never
     looked up for a need: the numbers are of the code that was measured, kept under its
     verifier's account, and nothing holds a number for an id. So the number is the need
     of the code the claim names where the id is the measured code's, and a statement the
     node holds the transaction to where it is not:
     - the id of code the default verifier held before, stored with the key (3.4, row 1):
       such a key still states its type's number;
     - the id of code the verifier was given since the measurement (the OPEN point below);
     - on a chain that has `verify-br1`, the id of its code stored with a P-256 key: the
       key states `verify-r1`'s number.

     Where the number is under what the code uses the transaction is refused (`a run is
     over the budget`) and nothing else follows. A claim that is no signature of a key of
     a known type (an app's evidence, a caller's own claim) has its need stated by the
     caller (`sign_transaction_stating`), and so has a key whose code the caller knows to
     need another number.
   - **The room** is for what was not measured: the keys and hashes not tried (K1 and R1
     moved by one part in a hundred over 32 of them, BLS not at all over 8). It is NOT
     room for a verifier built again: that is other code, with another id and another
     count, and is measured again.
   - **OPEN, and not solved here.** A number is of the code its verifier holds today. A
     verifier whose code is replaced by costlier code makes the transactions that state
     the old need fail (`a run is over the budget`) until the library's number follows
     and the signers are built with it. That is the price of one table in a library. (A
     need belongs to a code id, which is what a claim names; the table goes by the
     verifier's account, and a signer by the type of its key, because a library holds a
     number only for code that was measured.
     `claims.md`, section 9: "how a wallet learns what a proof needs".)
   - **Not measured, and given no number:** `verify-br1` (a C++ build only), and
     `verify-fn5`, `verify-mld` (Rust builds that are not among the modules the Rust
     node's tests store, and in no table of key types either). (`verify-br1` as the
     packages build it today has no run to measure: its code is refused where it is
     admitted for a claim, before anything of it runs. `claims.md`, section 7, and
     gofractally/psibase#3410.) No number is made up for
     them: `check_need` answers each with `what a check by verify-br1 needs is not
     measured yet`, an account that is no verifier it knows with `<account> is no
     verifier whose check has a need stated`, and `key_check_need` answers bytes that
     are no key of a known type with `no verify service takes this kind of key`. None of
     the three is the default verifier of a type of key, so THE LIBRARY'S SIGNER SIGNS
     WITH EVERY KEY IT CAN HOLD (K1, P-256, P-384), and a test holds it to that. (A key
     is no longer given to a signer as `verify-br1=KEY`: 3.4.) A caller that knows what
     its checks need states it itself (`sign_transaction_stating`).
   - **`verify-384` IS MEASURED** (it was not, and for as long the `psibase` command line
     signed nothing with a P-384 key: `test_sign_p384` and `test_p384_needs_its_verifier`
     of `programs/psinode/tests/test_psibase.py`, the build's `rust-node-sign-p384`,
     failed on it). Its Rust build is stored among the modules of the Rust node's tests
     (`packages/system/VerifyP384/service/build.sh` makes it) and has its line in
     `what_the_stored_checkers_use`. Those two tests are NOT RUN HERE: they need a whole
     build.
   - **Who asks the table** (BUILT): the library's signer (`sign_transaction`,
     `sign_login`, by the type of each key and under the pair it is given, and with them
     the `psibase` command line and the load tools), the mining proxy (by the type of its
     key, through the head it read: `hash_tapos_for_keys`), the library's tester
     (`Chain::signature_budget(verifiers)`, under the pair of the chain's own record)
     and the six package tests that state a budget for the keys they sign with (five by
     the account their claims still name; `auth-multi`'s, whose claims name ids, by the
     verifier of each key's type).
     THE TESTER'S PATH UNDER A WRITTEN PAIR IS RUN by one test,
     `a_test_signs_under_the_pair_its_chain_wrote` (among the tests of the P-384
     checker's package, `rs-test-VerifyP384`, which sign as an account with a key): the
     chain's row is written, the tester's head (`Chain::signing_head`) carries the pair
     written, what the tester states under it is taken, and the budget of the default
     pair is refused there. (Seen failing with the tester as it was before it read the
     row: its head carried the default pair.) WHAT RAN AGAINST WHAT: the package under
     test was built from this tree, and every other package, the C++ `Transact` among
     them, came from a set built earlier. The test passed against the set of
     `06c997bae7` (one commit after `4edc6fa192`, where this work began) and against
     the set of `2073d56ad5` (240 commits before `4edc6fa192`); it was seen failing
     against the older set only. It has not run against a set built from the tree this
     was written at. THAT TEST PASSED WHERE A REAL SIGNER DID NOT: a signer reads the
     head from the chain, the chain's answer is `Transact`'s,
     and the `Transact` of the packages is the C++ build, which answered the default
     pair whatever the row said (4.2, "The head a signer reads"). The test compared
     what the chain's own answer and the tester's head NAME and not their pairs. That
     build reads the row as it is written now (gofractally/psibase#3467), and the test
     compares the pairs too: an assertion that HAS NOT RUN, and that fails against any
     set of packages built before that change. Still to do there: a transaction signed
     for the chain's own answer.
   - **Who does not yet.** Some signers still state one figure for every claim
     (`claim_gas::SIGNATURE_CHECK`, 50,000,000, by `SigningHead::signature_budget(count)`
     and `hash_tapos_for(count)`; the three are marked GOING in the library). THE LIST
     IS IN ONE PLACE: 3.4, "Signers that state their budget by a count of claims", each
     with the place where it does so, the types of key it can sign with, and whether it
     has to move. What a signer whose claims are all its keys' moves to is there too: the
     library's two entry points by the types of the keys
     (`SigningHead::key_signature_budget(keys)`, `hash_tapos_for_keys(keys)`). Of the four
     tools that load a key through the library that fits one, the mining proxy, which has
     moved; the other three have claims that are for no key, and 3.4 says what they need.

     What they state covers a check by `verify-k1` 3.7 times over and one by `verify-r1`
     1.8 times, so their senders are billed for more than their checks use. IT COVERS NO
     BLS CLAIM AND NO P-384 CLAIM, and whether it covers a check by `verify-br1` is not
     known, since that is not measured. This counts from now on: a node that holds
     transactions to
     their budgets (4.3) refuses a transaction of these signers whose check does not fit
     the figure, with `a run is over the budget`.
2. **`setup`: 1,000,000** (`DEFAULT_SETUP`; it was 100,000). AS IT WAS SET, BEFORE THE
   WEIGHTS: 100,000 units ran in 2 to 4 µs here; making and ending an instance took 11 to
   33 µs (release) and up to 75 µs (the node's code not optimized). 1,000,000 units ran
   in 26 to 44 µs at the rates measured then: about what the most costly of the three
   instances took, and two to three times what K1's and R1's took. (On the x86_64 Linux
   machine: 36 to 52 µs for an instance, the node's code not optimized, and 28 to 80 µs
   for 1,000,000 units. The same reading.)

   UNDER THE WEIGHTS IT STAYS. RULED 26 December by the conductor. The weights raised
   the counts of the checkers and not their times, so 1,000,000 units of a checker now
   run in 10 to 58 µs on the second host (0.010 to 0.058 ns a unit: "Measured"), where
   an instance takes 36 to 42 µs as it did. By the way it was derived, the units of a
   checker that take as long as an instance, `setup` would now be two to three times as
   much (the counts of K1, R1 and BLS rose 2.6 to 2.9 times). IT IS NOT MOVED, BECAUSE
   NOTHING IS UNDER-CHARGED BY IT: since the weights a budget is read at a nanosecond a
   unit, the most any code that was thought of takes ("The weights", above), and at that
   rate 1,000,000 units stand for a millisecond: six times the most an instance of
   these checkers was seen to take to make, start and end (154 µs, for the module of 17
   pages of then, the node's code not optimized, on a busy host; 42 µs at the most in
   the run under the weights). To move it would move the page with it, a quarter, and
   so every count that has a page in it, and would bound nothing more.

   `setup` is a flat charge and no bound: what an instance
   costs to make grows with its module's memory and data, which the limits for proofs
   bound, not `setup`. It does not cover compiling a module the node does not hold
   compiled (23 to 39 ms here: what a billion units took AT THE RATES OF BEFORE THE
   WEIGHTS, and more units than that under them, since the checkers' counts rose and
   their times did not). THAT IS NOT ONCE FOR EACH CODE
   A CHAIN STORES: it is for each node PROCESS, for each KEY a code is compiled under, and
   again after every restart. The key is the code's hash with the limits and the version
   it runs under (`CodeKey` of `rust/node/psizam/src/engine/cache.rs`), so the same bytes
   under other limits are compiled again; and it is not once at most, since two threads
   that need the same new module at the same time both compile it (the comment above
   `obtain` there). In the Rust node the cache of the claims' engines has no store on disk
   (`WasmCache::claims` of `rust/node/psinode-native/src/vm_engine.rs`: the store a node
   was given is the other cache's); a thread keeps 64 compiled modules (`CLAIM_MODULES`)
   and finds what another thread compiled in a map of the process, which starts over,
   empty, when it holds 4,096 (`LOADED_MAX`). THE NODE BEARS A COMPILE ITSELF, OUTSIDE
   THE GAS AND OUTSIDE THE TIME LIMIT: nothing is drawn from the run for it, and the
   run's time limit is stopped while it lasts (`ExecutionContext::new`, under
   `unbilled`). Storing code is paid for by its size (`claims.md`, section 5), once: that
   pays for the bytes a chain keeps, and for no compile that a claim causes later.

   OPEN: A NODE CAN BE MADE TO COMPILE THE SAME CODE AGAIN AND AGAIN, UNPAID. With more
   than 4,096 codes stored and named in turn (by claims, or called by the codes claims
   name), the process's map has started over before a code comes round again and the
   thread's 64 no longer hold it, so every naming is a compile: 23 to 39 ms of the node's
   time for a claim that pays `setup` and what its run counts. Storing the codes is paid
   once, and nothing bounds how often they are named afterwards. WHAT CLOSES IT: a kept
   store of compiled modules for claims, a node's own matter and no rule between nodes
   (the engine already keys a claim engine's code by a digest of the cost table where it
   is given a store: "The table, whole", above), so that a node compiles a code once and
   the storage charge of the upload is what pays for that one compile. NOT BUILT, and to
   be filed as an issue of its own.

   **What the largest instance the limits for proofs allow takes. MEASURED, and from it
   the charge for a page (4.1, "Memory").** The three instances `setup` was taken from are
   small: their modules ask for 1 page of memory (K1, R1, BLS; P-384's asked for 17 then
   and asks for 1 now), 21 KB of
   data and a table of about 130. The default limits a claim's code is held to allow 512
   pages, a table of 8,192, and a module and a data segment of 8 MiB. On an engine that
   counts a claim's gas, with a pool as the node has it (the engine crate's
   `measure_the_largest_instance_the_proof_limits_allow`, a test that is not run with the
   others and prints; the median of 201; one arm64 desktop machine with pages of 16 KiB
   and other work going on; NOT PINNED, and no rule):

   | Instance | Make | Run | End | The whole | Gas the run used | The whole in units, at 0.045 and at 0.02 ns a unit |
   |---|---|---|---|---|---|---|
   | 1 page, nothing in it | 2.0 µs | | 1.0 µs | 3.1 µs | 0 | 69,000 to 154,000 |
   | 512 pages, never written | 21.7 µs | | 5.8 µs | 27.6 µs | 0 | 613,000 to 1,379,000 |
   | 512 pages and a table of 8,192 filled by a segment | 23.1 µs | | 5.2 µs | 28.8 µs | 0 | 640,000 to 1,440,000 |
   | 512 pages and a data segment of 8 MiB | 538.8 µs | | 75.6 µs | 621.5 µs | 0 | 13.8 to 31.1 million |
   | 512 pages, a byte written in every 16 KiB | 43.6 µs | 1,623.7 µs | 339.3 µs | 2,040.6 µs | 22,530 | 45.3 to 102.0 million |
   | 512 pages, a byte written in every 4 KiB | 54.5 µs | 1,923.8 µs | 489.6 µs | 2,479.0 µs | 90,114 | 55.1 to 123.9 million |
   | 1 page grown to 512, a byte written in every 4 KiB | 38.7 µs | 2,346.9 µs (and 32.3 µs for the grow, in its start) | 590.7 µs | 3,061.9 µs | 90,118 | 68.0 to 153.1 million |

   (A later run on the same host, with less other work going on, took less: 14.5 µs for
   512 pages never written, 473.0 µs with the data segment, and 1,375.3 µs, 1,442.2 µs
   and 1,416.8 µs for the three that write. The table is the costlier run and is what the
   figures below are taken from.)

   The same test on the second host, an x86_64 Linux machine with pages of 4 KiB (release
   build, one run; the units are at that host's rates):

   | Instance | Make | Run | End | The whole | Gas the run used | The whole in units, at 0.080 and at 0.028 ns a unit |
   |---|---|---|---|---|---|---|
   | 1 page, nothing in it | 0.8 µs | | 0.6 µs | 1.4 µs | 0 | 18,000 to 50,000 |
   | 512 pages, never written | 0.8 µs | | 1.7 µs | 2.5 µs | 0 | 31,000 to 89,000 |
   | 512 pages and a table of 8,192 filled by a segment | 0.8 µs | | 2.0 µs | 2.9 µs | 0 | 36,000 to 104,000 |
   | 512 pages and a data segment of 8 MiB | 0.8 µs | | 3.8 µs | 4.7 µs | 0 | 59,000 to 168,000 |
   | 512 pages, a byte written in every 16 KiB | 1.6 µs | 977.9 µs | 133.3 µs | 1,114.1 µs | 22,530 | 13.9 to 39.8 million |
   | 512 pages, a byte written in every 4 KiB | 13.2 µs | 4,680.3 µs | 645.2 µs | 5,341.5 µs | 90,114 | 66.8 to 190.8 million |
   | 1 page grown to 512, a byte written in every 4 KiB | 26.7 µs | 4,748.8 µs (and 4.8 µs for the grow, in its start) | 633.3 µs | 5,416.6 µs | 90,118 | 67.7 to 193.5 million |

   THE LAST COLUMN OF EACH TABLE IS AT ITS OWN HOST'S RATES. A time is worth another
   number of units on every host, so the test is told the two rates of the host it runs
   on and prints them in its heading. (Until it was, it printed that column at the first
   host's 0.045 and 0.02 wherever it ran: a run of it on the second host from before
   then shows the second host's times at the first host's rates, which is a figure of
   neither. The second table's column here was worked out at the second host's rates.)

   The gas is the same on both hosts, to the unit. The times are not: an instance that is
   not written takes a tenth there of what it takes on the first host (2.5 µs for 27.6
   µs; the data segment is mapped and not copied, 4.7 µs for 621.5 µs), and a page that
   is written whole takes twice as long (5.3 ms for 2.5 ms over 512 pages: the host's
   page is 4 KiB, so a 64 KiB page written whole is 16 of them in place of 4), while a
   byte in every 16 KiB takes half (1.1 ms for 2.0 ms: one host page in four is given).

   What it shows:
   - The largest instance, made and never written, is what `setup` stands for: 28 µs,
     0.6 to 1.4 million units' worth.
   - A data segment as large as a module can hold takes 0.6 ms, 14 to 31 times `setup`.
     (This host copies a segment into the memory; one that maps it pays when its pages
     are written.)
   - THE HOLE AS IT STOOD: MEMORY THAT IS WRITTEN WAS PAID BY NEITHER `setup` NOR THE
     COUNT. A byte written in each page of 32 MiB is 22,530 to 90,118 units, which run in
     1 to 4 µs at the rates measured, and it takes 2 to 3 ms (1.1 to 5.4 ms on the second
     host): the host gives a page when it is first written and takes it back when the
     instance ends. That is 45 to 153
     million units' worth for a claim that stated `setup` and a tenth of it: paid 50 to
     100 times under what it took. At the default pair one transaction could hold some
     3,900 such claims: about 10 seconds of one core, under a limit that is worth a
     tenth to a fifth of a second in counted work.

   WHAT CLOSES IT. DECIDED 26 December by the conductor, an engineering settlement:
   memory a check holds is paid by the 64 KiB page (4.1, "Memory", which is the rule;
   BUILT in the Rust node).
   1. `setup` stays what it is, the flat charge of an instance: it covers the largest one
      that is not written.
   2. A PAGE IS A QUARTER OF `setup`: 250,000 under the default pair, and no new number
      in table 32. Measured on the first host: 3 ms for 512 pages written and given back,
      6 µs a page, which is what 130,000 to 300,000 units take to run there. On the
      second: 5.4 ms, 10.5 µs a page, what 130,000 to 375,000 units take to run there.
      (What the figure is held to: "What the charge is held to", below.) With it a check
      by any of the four standard checkers draws 250,000 more than it counts (one by
      P-384 drew 4,250,000 more while its module declared 17 pages); an instance of 512
      pages draws 128,000,000 beside its `setup`,
      so that the default limit holds 33 of them IN ALL THE RUNS OF ONE TRANSACTION'S
      CHECK TOGETHER (4.3, "What a check costs a node": a run is given what the runs
      before it left). Writing them all is then 0.1 s on the first host and 0.18 s on
      the second; reading every page before it is written, 0.29 s on the second ("A PAGE
      READ BEFORE IT IS WRITTEN", below: 33 times 8.8 ms). Both are within what the same
      limit is worth in count at the unit of that host's costliest checker, 0.34 s (item
      3 of "The numbers", `limit`, further down; not the item 3 just below this one).
      That is of the check a block's or a producer's queue's transaction gets; a node's
      own pre-check of a pushed transaction is the same check and is held to it too
      (4.5).
   3. TAKEN SINCE, for the memory: the default limits for proofs allow 8 pages and a
      chain's limits for proofs at most 512 (4.1, "Memory", "The limits for proofs").
      The instances of 512 pages measured here are therefore the largest a chain's own
      limits may allow, and no longer what the default allows: under the default an
      instance holds 8 pages at the most and draws 2,000,000 for them. NOT TAKEN: the
      size of a module (8 MiB by default).

   THE RATES OF THIS PART ARE OF BEFORE THE WEIGHTS: every "ns a unit" of a checker from
   "What the largest instance the limits for proofs allow takes" to "More than one fault
   for one charge", every number of units a time is said to be worth, and what the limit
   is said to be worth in time. No rule and no number of the part is changed for the
   weights here. Two facts, by the part's own times and the units of "Measured" under
   the weights:
   - THE ROW "512 PAGES, EVERY 4 KiB READ AND THEN WRITTEN" IS NO LONGER UNDER THE
     COSTLIEST CHECKER'S UNIT on the second host. The weights raised the checkers' counts
     and not their times: P-384's unit there is 0.058 ns where it was 0.080, and the row
     takes 0.068 ns for each charged unit (0.0679 by its count of then; the weights add
     to what such a run counts a few hundred thousand units in 129 million). 33 such
     instances take 0.29 s, and the limit is worth 0.25 s at that unit. The pages that
     are written without being read (0.0407 to 0.0420 ns) are still under it, 1.4 times.
   - BY THE WEIGHTS' OWN BOUND, a nanosecond a unit, THE PAGE IS COVERED MANY TIMES: a
     page is charged 250,000 units and took 10.3 to 17.1 µs there to be had, written and
     given back, so its charge stands for 15 to 24 times that at the bound.

   What a charge is held to is said again in terms of that bound on the joined tree, from
   the times there are: no new measurement is waited for.

   WHAT THE CHARGE IS HELD TO. DECIDED 26 December by the conductor. THE BUDGET BOUNDS
   THE NODE'S TIME BY THE COSTLIEST TIME A CHARGED UNIT CAN BUY, NOT BY THE CHEAPEST. A
   unit is not one time ("Measured", above), so what a limit of `L` units is worth in
   time is `L` times the unit of the costliest standard checker. A charge for memory is
   right if memory buys no more than that: THE TIME A CHARGED UNIT BUYS IN A RUN THAT
   WRITES EVERY PAGE IT HOLDS IS AT MOST WHAT A UNIT BUYS IN THE COSTLIEST STANDARD
   CHECKER. A later measurement, on another host or of another engine, is held to this
   comparison.

   Both hosts. A check that writes every page of the largest instance is charged a
   `setup`, 512 pages and its count: 129,090,114 units where its memory is made with 512
   pages, 129,090,118 where it grows to them. What a unit took in each checker is of
   "Measured"; what the two instances took is of the tables above.

   | Host | A unit in K1, R1, BLS, P-384 | 512 pages written: the whole; for each charged unit | 1 page grown to 512 and written: the same | The costliest checker's unit is this many times it |
   |---|---|---|---|---|
   | arm64 Mac, pages of 16 KiB | 0.035, 0.044, 0.027, 0.046 ns | 2,479.0 µs; 0.0192 ns | 3,061.9 µs; 0.0237 ns | 2.40 and 1.94 |
   | x86_64 Linux, pages of 4 KiB | 0.044, 0.048, 0.028, 0.080 ns | 5,341.5 µs; 0.0414 ns | 5,416.6 µs; 0.0420 ns | 1.93 and 1.91 |

   The costliest is P-384's on both. (The first host's times are of several runs with
   other work going on and are read to a factor of two; P-384's unit there is of a run in
   which the other checkers took 0.033 to 0.057 ns. Against the costliest of the one
   release run, R1's 0.044 ns, the two instances are covered 2.29 and 1.86 times. In the
   later run on that host the two took 0.0112 and 0.0110 ns for each charged unit.) FOR
   PAGES THAT ARE WRITTEN THE COMPARISON HOLDS ON BOTH HOSTS, WITH ABOUT A FACTOR OF TWO.
   FOR PAGES THAT ARE READ AND THEN WRITTEN IT HOLDS ON THE SECOND HOST BY 1.18, AND BY
   P-384'S UNIT ALONE ("A PAGE READ BEFORE IT IS WRITTEN", below): that row is the worst
   that was found, and it is what the margin of the charge is.

   WHAT IS NOT COVERED, AND WHY THE BOUND DOES NOT NEED IT. A charged unit of memory
   that is written buys more of a node's time than a unit of the cheapest checker. On
   the second host, at the 0.028 ns of a unit of BLS, the charge for the two instances
   is 68% and 67% of the time they took: a run that does nothing but write its memory
   buys 1.48 and 1.50 times the time that the same units buy in BLS's arithmetic. (On
   the first host both are covered at BLS's rate of the release run as well, 0.027 ns:
   1.41 and 1.14 times.) The bound is not made at BLS's rate. It is made at the unit of
   the costliest checker, which the limit has to be read at anyway, since a transaction
   may spend all of it there; and memory that is written is under that by half (read
   first and then written, by 15% on the second host). A page charged at the cheapest
   checker's rate would be half as much again and would bound nothing more.

   WHAT WOULD MAKE THE CHARGE WRONG, AND IS WATCHED FOR: a host or an engine where
   writing a page takes more for each charged unit than a unit of the costliest
   checker takes. On the second host that is a 64 KiB page that takes above about 20
   µs to be had and given back, the rest unchanged (written, it took 10.3 to 10.6 µs;
   read and then written, 17.1 µs); or a costliest checker made twice as fast (1.18
   times as fast, for the pages that are read first. In a later run on that host
   P-384's unit was 0.076 ns and not 0.080, which leaves 1.12). What measures it is
   `measure_the_largest_instance_the_proof_limits_allow` of the engine crate. It is told
   what a unit takes in the costliest and in the cheapest standard checker on the host
   it runs on (the `ns/gas` that `what_the_stored_checkers_use` prints there), and its
   last two columns are the time for each charged unit and how many times that the
   costliest checker's unit is: at least 1 where the comparison holds. IT IS RUN BY
   HAND (`--ignored`) AND IS NOT IN THE SET: it measures time, which no test of the set
   hangs on. In `rust/node`, with the host's own two figures:

   ```
   COSTLIEST_CHECKER_UNIT_NS=0.080 CHEAPEST_CHECKER_UNIT_NS=0.028 \
   cargo test --locked --release -p psizam --features engine --test engine \
     measure_the_largest_instance_the_proof_limits_allow -- --ignored --nocapture
   ```

   250,000 IS ONE OF "THE NUMBERS": a settlement, the round share of `setup` that meets
   the comparison on the hosts measured, which a chain changes with its `setup`. It is
   no measurement of every host.

   MORE THAN ONE FAULT FOR ONE CHARGE: what was looked for, so that the time for a
   charged unit is not more than these rows say.
   - An instance is made once for a code in a run: a second call of the code enters the
     instance the run has, and every instance a check makes pays for its own pages (4.1,
     "Memory"). No memory is made twice for one charge.
   - A grow that is refused (beyond the limits for proofs) maps nothing.
   - Giving the pages back when the instance ends IS in the times above ("End", and so
     "The whole").
   - A PAGE READ BEFORE IT IS WRITTEN is given twice by a host that gives a page of zeros
     to the read and a page of its own to the write. The test has the row (`512 pages,
     every 4 KiB read and then written`; the run counts 196,613 units, so the check is
     charged 129,196,613). On the first host, in the later run: 1,607.5 µs, 0.0124 ns
     for each charged unit, where the same pages written without being read took 1,442.2
     µs, 0.0112 ns, in the same run: a ninth more, and a quarter of the costliest
     checker's unit. On the second host (one release run, in which the same pages
     written without being read took 5,260.4 µs, 0.0407 ns, and grown and written
     5,323.4 µs, 0.0412 ns): 8,771.1 µs, 0.0679 ns for each charged unit. That is two
     thirds more than writing alone (its pages are 4 KiB: each read is given a page of
     zeros and each write another, 16 of each for a page of 64 KiB), and 85% of the
     costliest checker's unit there: P-384's 0.080 ns covers it 1.18 times. IT IS OVER
     THE UNIT OF EVERY OTHER CHECKER ON THAT HOST (R1 0.048, K1 0.044, BLS 0.028 ns).
     OPEN: whether the charge, or what it is held to, changes for this row is settled
     by the conductor together with what a counted unit buys in code that is no checker
     (`measure_what_a_counted_unit_buys` of the engine crate); no number is changed
     here.
   - A RUN THAT IS REFUSED PAYS NOTHING, so what a run can map and write before it is
     found over is unpaid work. While what a run grew by was drawn only when its entry
     ended, a run given some 100,000 units could grow to 512 pages and write them all
     first: 3 to 5.4 ms of a node's time, and one such instance for each code it had
     called by then, nested (a chain allows 14 nested calls at most). CLOSED AS FAR AS
     THE ENGINE ALLOWS, DECIDED 26 December by the conductor (4.1, "Memory", "At the
     grow itself"): a grow the gas of the run does not cover ends the run at the grow,
     before anything is mapped, and a caller's growth is drawn before its callee is
     given the gas. That run now maps no page by growing: one page costs 250,000. What
     is left open is there too: a run can still map, unpaid, at most as many pages as
     the gas it was given would have paid for.
3. **`limit`: 4,294,967,296 (2^32)** (`DEFAULT_LIMIT`, as it was). WHAT IT HOLDS UNDER
   THE WEIGHTS: with the numbers above one BLS claim is 1,128,500,000 (what its signer
   states and its `setup`), 26.3% of the limit, and one transaction's limit holds 3 BLS
   claims, 25 P-384, 114 R1 or 226 K1
   (`the_default_limit_holds_this_many_claims_of_each_verifier`). THAT IS COUNTED BY THE
   NEED, as a signer states it, with the rule's room: by the largest use measured the
   same limit would hold 33 checks of a P-384 signature, and the 26th P-384 key is
   refused all the same (3.4; the two numbers are of two things and do not contradict).
   (While every operator counted 1 the limit held 10 BLS claims, 32 P-384, 306 R1 or 536
   K1, and 12 BLS claims while a signer stated 330,000,000.) The least limit that holds
   one BLS claim at all is 1,128,500,000: a quarter of the default (2^30) holds none, and
   56 K1. The smallest step a budget can state is `limit / 1,048,512`, 4,096 units:
   under a thousandth of a K1 check.

   IT STAYS, AND `setup` WITH IT. RULED 26 December by the conductor, with the weights.
   UNDER THE WEIGHTS THE LIMIT IS FOR THE FIRST TIME A BOUND IN TIME: a unit is at most a
   nanosecond of one core in any code that was thought of ("The weights", above), so one
   transaction's proofs take about 4.3 s of one core at the worst. (Before, the limit
   bounded no time: it ran in a tenth to a fifth of a second in the checkers, and by the
   rows measured since, the slowest single operator named, a `memory.fill` of nothing,
   takes about 120 ns and a call through a table 58.3 ns; at a count of 1 for each, that
   makes the same limit minutes.) In the four checkers the whole limit runs in 0.04 to
   0.25 s on
   the second host (0.010 to 0.058 ns a unit: "Measured"); it ran in 0.12 to 0.34 s
   there before the weights. TO HOLD TEN BLS CLAIMS AGAIN the limit would have to be
   2.63 times larger (11,285,000,000): a second change of consensus, with a worst case
   of 11 s or more for one transaction's proofs. So THREE BLS CLAIMS IS WHAT THE DEFAULT
   HOLDS, and a chain that wants more writes its own pair in table 32 (4.2), and its own
   worst case with it. `setup` stays because nothing is under-charged by it (2, above).

The pair of 2 and 3 is the DEFAULT: the pair of a chain that has not written one, and a
chain changes it by writing table 32 (4.2). The default itself is a rule between nodes
(4.2).

These come from two hosts, an arm64 Mac and an x86_64 Linux machine with 4 KiB pages, each
with other work going on. The counts are exact and were seen the same on both, to the
unit. The times are of those two machines and are not the same on both (a unit of one
checker by up to a factor of two, a page that is written by two, an instance that is not
written by ten); so `setup`, the page and what the limit is worth in time are to be
measured again on the slowest machine a producer is expected to run before the numbers
are final.

### 4.2 The pair `L` and `setup`: native table 32 (BUILT in the Rust node)

```
claimGasTable = 32           database `native`, objective
key           = (table u16, index u8 = 0)                    3 bytes, as keys are written:
                                                             0020 | 00
ClaimGasRow   = limit u64, setup u64,                        the pair in force
                previousLimit u64, previousSetup u64,        the pair before it
                changeBlock u32                              the block that changed it
                                                             definitionWillNotChange: 36 bytes
```

One row, the record of `claims.md`, section 7. NO ROW is the record of a chain that never
set a pair: the library's default pair as both pairs (`DEFAULT_LIMIT` 4,294,967,296,
`DEFAULT_SETUP` 1,000,000: PROVISIONAL DEFAULTS FROM MEASUREMENT ON TWO HOSTS, 4.1, "The
numbers") and `changeBlock` 0 (`claim_gas::DEFAULT_RECORD`, which is what
`ClaimGasRow::default()` holds). The numbers stay settings: a chain changes them by writing
the row, and nothing in the node holds them but that default. The default is a rule between
nodes like any other: once chains run, changing it changes what every chain without a row
is held to. (The C++ library's default pair is the same one: its `setup` was 100,000, a
tenth of this, until gofractally/psibase#3416. Its tests hold it, as the Rust library's
hold theirs, to `table.default` of `vectors/claim-gas.json`.)

- **Who writes it.** A service with a write handle to `native`, which only a privileged
  service can open. The node holds the row to the rule below when it is put, whether or
  not the put's condition holds (as for every row of `native` a service writes), and
  counts it for storage as any such row: by its key and its value, 3 and 36 bytes.
- **The put**, checked in this order, with `before` the record there (the default record
  where there is no row) and `block` the number of the block the transaction is in:

  | # | Check | Refused with |
  |---|---|---|
  | G1 | the value is exactly a packing of the row | `ClaimGasRow has invalid format` |
  | G2 | the key is the table's one key | `ClaimGasRow has incorrect key` |
  | G3 | where the row's pair is `before`'s pair: its previous pair and `changeBlock` are `before`'s (the same record put again: nothing changes) | `ClaimGasRow changes its record without its pair` |
  | G4 | where the pair differs: `before`'s two pairs are equal, or `block - before.changeBlock` is at least 1,048,576 (`may_change`) | `the claim gas pair changed less than 1,048,576 blocks ago` |
  | G5 | and the row is `before` changed in this block: its previous pair is `before`'s pair, and `changeBlock` is `block` (`changed`) | `ClaimGasRow does not record its change` |
  | G6 | and the transaction that makes the put has a claim | `a transaction with no claim does not change the claim gas pair` |
  | | and its own proofs are accepted under the row's pair, as they were under the pair in force (below) | `this transaction's proofs are not accepted under the claim gas pair it writes: ` and then `the budget is under the setup of its claims`, `a run is over the budget` or `the runs together are over the budget` |

  No value of `limit` or `setup` is refused for itself: G6 refuses a pair by what it does
  to the transaction that writes it.
  - Why G3: a row that keeps the pair and makes the previous pair equal to it would read
    as a record that never changed, and could then change again at once (G4's first
    half); one that moves `changeBlock` moves which pair a transaction is held to.
  - A pair differs where either of its two numbers does: a change of `setup` alone is a
    change. So is a change BACK to the pair before: nothing takes a change back before
    the reach has passed (six days of half-second blocks).
  - Two puts in one transaction, or in one block: the second finds the record the first
    left. The same record twice is one change; another pair is G4, and the transaction
    fails with everything it did.
  - G3 to G5 are one function of the library (`claim_gas::written`, with the texts as
    `claim_gas::NotWritten`), which both libraries are to have. The node's part is G1, G2
    and the row there (`verify_claim_gas_put` of the Rust node's `native_functions.rs`),
    and for G6 what it knows of the proofs of the transaction it runs
    (`claim_gas_changed_by`, the same file).
    A row there that does not unpack is the node's own failure, not a rule: no put and no
    delta leaves one.
- **G6: a change is held to the pair it writes. BUILT in the Rust node.** A transaction that
  changes the pair is held to the pair in force AND to the pair it writes: its own claims
  must be accepted under both, or it fails and the write with it. So whoever changes the
  pair has shown, in the same transaction, that the same signers can change it again. A
  pair nobody can meet (a `setup` above the `limit`, a `limit` under what a signature
  check uses) would refuse every transaction that has a claim, the one that could set it
  right among them; G6 refuses the transaction that would write it.
  - **Where.** It is asked of a put that CHANGES the pair, after G5. The same record put
    again (G3) changes nothing and is not held to it. The node asks it at the put, of the
    transaction it is running, with what the check of that transaction's proofs left
    (4.3). The rule is one function of the library (`claim_gas::changed_by`, its texts in
    `claim_gas::NotWritten`), held to `table.changedBy` of the vector file, which the
    node's function is run against too.
  - **Whose put it is.** Every place that checks the proofs of a transaction before it
    runs it hands what the check left to the block that runs it (4.3): a block that is
    applied, a producer's queue, the door of a chain's first block, the tester, the
    replay tool. A put made by anything else
    is the put of no transaction whose proofs were checked, and changes no pair (the
    first text of G6): the block's start, a callback, a transaction run with nothing said
    of its proofs. ONE RUN IS NOT ASKED G6 AT ALL, and takes a change by G1 to G5: a
    node's trial run of a transaction, which decides no block and has no check of its
    proofs in hand (the transaction is asked where it is applied). And A NODE THAT WAS
    TOLD NOT TO CHECK THE PROOFS of the transactions in the blocks it receives made no
    run to ask with: of a block it executes it asks the two refusals of G6 that need
    none (the transaction has a claim; its budget covers its setups under the pair
    written), with the same function and texts, and takes the producers' word for the
    two that need what the runs used (4.3, "A node that runs no code of a claim").
  - **A put that writes nothing. DECIDED.** G6 is asked of EVERY put of the row whose pair
    differs from the record there, in the same place and order as G4 and G5: before the
    put's condition is looked at, and so also of a put whose condition does not hold and
    which writes nothing (as G1 to G5 are: "Who writes it", above). It is never asked of
    a row in a state delta, which has no transaction and no record before it. One place
    and one order for all six, so that no two nodes can differ on whether the condition
    was looked at first. The cost: a transaction can fail for a change it asked for and
    could not have made. (Tested, 4.8, 27: each of the two conditions failing, with a
    transaction that passes G6 and one that does not.)
  - **A claim.** The transaction that makes the put has at least one claim. A transaction
    with no claim shows nothing of what the new pair lets through, and changes no pair.
    Neither does a put that no transaction makes (code the node runs for a block and not
    for a transaction: the block's start). Both are refused with the first text of G6.
  - **Accepted under the pair it writes.** The runs are not made again. From the check of
    4.3 the node keeps, for each claim of the transaction it is running, what the claim's
    run `counted`: what it used (4.4) but for the `setup` of the codes it called and the
    pages of its instances; how many codes it `called` (each drew one `setup`: 4.1); and
    how many `pages` its instances held, its own and those of the codes it called (each
    drew one page: 4.1, "Memory"). With `P'` the row's pair:

    ```
    gas'   = P'.limit * value(claimBudget) / TOP          the same budget, under P'
    used'  = counted + called * P'.setup
                     + pages * (P'.setup / 4)             for each claim; the quotient
                                                          rounded down
    R'     = gas' - n * P'.setup                          n: the number of claims
    ```

    and B2, B3 and B4 of 4.3 are asked again with these (the three that hang on the
    pair; B2a to B2d read the chain's limits for proofs and not the pair, were asked
    before the transaction ran, and are not asked again): `n * P'.setup` is at most `gas'`; no
    `used'` is over `R'`; the `used'` added up are at most `R'` (products and sums in more
    than 64 bits). The first that fails refuses the put, with the second text of G6 and
    its own. A claim that a node's own shortcut stood for (4.5) has the `counted`, the
    `called` and the `pages` of the run the node remembers. They are those of a run made
    here: all three hang on nothing but what the token names (4.5).
  - **Under the pair in force** the transaction was accepted before any of it ran, or it
    did not run. Which pair that is, is not in doubt here: where G4 lets the pair change,
    every block a transaction can name is held to `before`'s pair.
  - A put that G6 refuses fails its transaction like any refused put: all it did is
    undone.
  - **What G6 does not show.** (1) It is a guard against a mistake, not against intent.
    The node cannot tell which claims the writing service took as its authority. A
    transaction made for the purpose (a claim for cheap code of its sender's own, beside
    a write that something else allows) passes G6 under a pair no signature check meets:
    who may ask for the write, and by what proof, is the rule of the service that writes
    the row. (2) The transaction that changes the pair again is other bytes, and what a
    check counts moves with what is signed (4.1: one part in a hundred, for K1 and R1). A
    pair the writing transaction only just fits under can refuse the next: leave room.
    (3) It shows the claims of this transaction, not those of others whose consent a
    later change needs (a change that several accounts agree to in turn is made by the
    last of their transactions, with that one's claims).
  - **A chain that is locked anyway** (a pair under which no transaction that its
    accounts can sign is accepted) has no way out by these rules, and none is provided:
    no transaction with a claim is accepted, and one with no claim changes no pair.
    NOTHING IS DONE FOR IT. G6 is what keeps a chain from getting there.
  - **What follows for what is there.** A chain does not boot with a pair of its own: the
    transactions of a boot have no claim. It starts on the default record and changes it
    by a transaction that has a claim. A chain none of whose accounts sign (a test chain
    on `auth-any`) keeps the default pair. The Rust node's tests of G1 to G5 (4.8: 8 and
    11 to 14) make their puts in a run of which G6 is not asked (the tests' own context,
    set as a trial run is), so that each shows its own check alone; G6 has its own tests
    (4.8: 27, 28), whose puts are made by transactions whose proofs were checked.
- **A removal is refused:** `the claim gas record is not removed`, by its key or in a
  range. A chain that has set a pair does not fall back to the default record. (The
  removal of a key that has no row is nothing, as everywhere in `native`.)
- **A state delta.** A put of the row is accepted where G1 and G2 hold; a removal is
  refused (`Unrecognized key in nativeConstrained`, as for tables 30 and 31). As every
  row check of a delta it looks at the row alone: that the record changed by the rule is
  held by the nodes that ran the blocks.
- **A snapshot** brings the row as it is. A row that does not unpack fails every check
  of a transaction's budget on the node that reads it.
- **The vectors** are the member `table` of `vectors/claim-gas.json`: the number, the key,
  the default record, a row with its bytes, 36 puts (`puts`: the row there or none, the
  block, the key, the value, and what the put ends with: each of G1 to G5 and what is
  accepted, with the cases at the reach, which no test chain gets to), 16 transactions
  that change the pair (`changedBy`, G6: the pair in force and the pair written, the
  budget, what each claim's run counted, how many codes it called and how many pages its
  instances held, what the runs used under either pair, and what the put ends with:
  accepted under both, the three refusals of a budget, the pages alone, a `setup` that 4
  does not divide and one under 4, no claim) and 10 rows of a delta (`rows`). Beside
  `table` the file has `page`: 12 values of `setup` with the page each gives.
- **Reading it.** `claim_gas_record` of the Rust node's `native_functions.rs` gives the
  record of a state: the row, or the default record. The check of a transaction's proofs
  reads it (4.3), a service's question does (4.3), and a node's pre-check (4.5).
- **Which pair a transaction is held to** (BUILT: `verify_proofs`, 4.3;
  `a_transaction_is_held_to_the_pair_in_force_at_the_block_it_names`). The
  block a transaction names is the one whose
  id is in the record of recent blocks at its `refBlockIndex` (2.2); its number is the
  first 4 bytes of that id, most significant first. With the row read from the state the
  proofs are checked on (the state at the start of the block): a named block before
  `changeBlock` is held to the previous pair, any other to the pair in force
  (`in_force`). The block that changes the pair has number `changeBlock`: transactions in
  it name earlier blocks and are held to the pair their signers read.
- **The head a signer reads** (2.1, `SigningHead`) carries the pair in force for the
  block it names, from this row: the pair before the change where that block is before
  `changeBlock`, as a transaction that names it is held. The block named is not always
  the head (the newest final block is named while the record of recent blocks holds it:
  `claims.md`, section 8), so the pair is chosen after the block is, by the number the
  answer carries.
  - BUILT IN THE RUST BUILD of `Transact` (`signing_head` of its
    `service-rs/src/state.rs`), and held by two tests of the Rust node's test of the
    stored services. `transact_answers_a_signer_the_pair_in_force_for_the_block_it_names`:
    with one producer and with two, the pair before in the block that changes the pair
    and for as long as the block named is before it, whatever the head is; the pair
    written once the block named is the one that changed it. (Seen failing with the
    default pair answered, and with the pair chosen by the head's number: the head is
    the block that changed the pair and the block named is before it.)
    `a_transaction_signed_for_the_head_transact_answers_is_taken_after_the_pair_changed`:
    the library's signer signs for the answer and the node takes the transaction; with
    the default pair in the answer's place the node refuses it, `a run is over the
    budget`.
  - WRITTEN IN THE C++ BUILD of `Transact`, AND NOT COMPILED OR RUN WHERE IT WAS WRITTEN
    (gofractally/psibase#3467), AND THAT IS THE BUILD IN THE PACKAGES: the Rust build is
    in no package and runs as the stored module of the Rust node's test only.
    `signingHead` of `Transact.hpp` reads the row (`ClaimGasRow` of
    `psibase/nativeTables.hpp`, which the C++ library did not declare before; no row: the
    default record) and answers `claim_gas::inForce` for the block its answer names,
    chosen after the block is. What holds it: the package test
    `a_test_signs_under_the_pair_its_chain_wrote` (4.1, "Who asks the table") compares the
    pair of the chain's own answer with the pair of the tester's head on a chain that
    wrote a pair; it has not run with this build. A chain booted from a set of packages
    built before that change still answers the default pair whatever its row says, and
    a signer that reads its head there states under a pair no node holds it to once the
    row is written.
- NOT BUILT, and not the node's: an action of a system service by which the producers
  write the row. A test writes it with a privileged test service. Such an action is
  given the new pair alone and makes the rest of the row itself: the previous pair from
  the row that is there (the default record where there is none), `changeBlock` from the
  block it runs in. A transaction cannot say which block it will be in, so a row whose
  `changeBlock` came from its sender is refused by G5 in every block but one.

### 4.3 The budget of a transaction: the checks, in their order (BUILT in the Rust node)

One function of the node checks ALL the proofs of one transaction
(`BlockContext::verify_proofs`; it replaces the check of one claim at a time, which four
callers made in a loop, and which is gone: a block that is applied, a producer taking a
transaction from its queue, the tester, the replay tool. A fifth caller asks the one
function now and made no check of a claim before: the door of a chain's first block,
4.6). It is made on the state at the start of the block, and for EVERY transaction, also
one with no claim. In this order, the first that fails refusing the transaction:

| # | Check | Refused with |
|---|---|---|
| B1 | a transaction with NO CLAIM AND NO PROOF: `claimBudget` is 0 (and the check ends here, accepted, with 0 gas; nothing else is asked of it) | `a transaction with no claim states the budget 0` |
| B0 | every other: the block the transaction names is held (2.3) | `the transaction names a block this chain does not hold` |
| B0a | it has as many proofs as claims | `proofs and claims must have same size` |
| B2 | `n * setup` is at most `gas`, with `n` the number of claims and `gas` the stated gas under the pair of 4.2 (`run_limit`; the product is taken in more than 64 bits) | `the budget is under the setup of its claims` |
| B2a | the chain's limits for proofs hold a stack the engine allows: `max_stack_bytes` is at most 16 MiB (below, "B2a to B2d") | `max_stack_bytes is larger than the wasmtime engine's native stack allows` |
| B2b | the chain's limits for proofs have room for the code a claim names: `numExecutionMemories` is at least 1 | `exceeded maximum number of running services` |
| B2c | the first stage of admission takes the chain's limits for proofs: `max_pages` is at most 65,536 | `native WASM policy exceeds memory32 page limit` |
| B2d | the chain's limits for proofs hold the stack the entry of a claim's code costs at the least: `max_stack_bytes` is at least 48 | `stack overflow` |
| B3 | each claim in the order of the claims: V1 to V5 of 3.2, its run held to `R = gas - n * setup` (4.4) | 3.2's texts; `a run is over the budget` |
| B4 | what the runs used, added up (in more than 64 bits), is at most `R` | `the runs together are over the budget` |

Before B1 the same function asks two things that are not of the budget, of every
transaction: that the context it was given is one a check is made on (`block is not
active`: a caller's fault, which no transaction brings about) and that the bytes are a
transaction (`invalid transaction: ` and the reader's words; below, "One reader for
the check's own reads"). Nothing else is asked of bytes that are no transaction, at any
door.

Accepted, the function answers `gas`, the whole stated amount: what the sender is billed
(4.7). The texts of B1, B2, B4 and of a run over are the library's (`claim_gas::Refusal`),
and so is B0's (`NAMES_NO_BLOCK`); B0a's is the node's; B2a's, B2b's and B2c's are those of
the path that loads a claim's code, which asks the same three (the node's for the stack
setting and the room, admission's for the pages); B2d's is the engine's for a run that
has too little stack left (`psizam::engine::STACK_OVERFLOW`).
It also answers, for each claim, what its run counted, how many codes it called and how
many pages its instances held (`ProofsChecked`). The caller hands that to the block that
runs the transaction (`proofs_checked`), where it is the transaction's for as long as it
runs: a put of the transaction that changes the pair is held to it (4.2, G6).

In B3 a run is given one unit more than it is held to, on the engines that count a
claim's gas (4.4), and the node draws from the same gas what the run's calls cost, the
`setup` of each code it calls and the page of each 64 KiB its instances hold (4.1).
`used`, here and in B4, is all of it. B3 and B4 are the rule: a transaction is accepted
exactly where every claim's code accepts and the runs together use at most `R`. How a
node asks them is below ("What a check costs a node").

- **What a transaction with no claim gets, in the node's words.** With no claim and no
  proof and a `claimBudget` that is not 0, whatever block it names: `a transaction with no
  claim states the budget 0`. With proofs and no claim (or claims and no proof, or any
  other two numbers): `the transaction names a block this chain does not hold` where the
  block it names is not held, and otherwise `proofs and claims must have same size`,
  whatever budget it states. With no claim, no proof and the budget 0 it is accepted,
  with 0 gas and nothing run.
- **A transaction with no claim is not asked which block it names** (B1 comes first, and
  ends the check). No key signed it for a block, and no run of it is held to a pair, so
  the node has nothing to look the block up for. Whether it names one is the rule of the
  service that runs it (2.4, `checkTapos`), as it was before this step: 2.3's check was
  made "wherever a transaction's claim is checked". THIS SECTION HAD B0 FIRST FOR EVERY
  TRANSACTION, WHICH WAS WRONG: the transactions of a chain's first block name no block
  that is held, and a node that asked B0 of them could not boot a chain (found in the
  building, by the tests of the tester and of the state deltas, which failed on it). A
  transaction with a proof and no claim is asked B0 and then refused by B0a.
- **One place decides the order of these checks and their words, and no door asks any of
  them first** (BUILT in the Rust node). B1 to B2d, and the two refusals before B1, are
  asked by one function (`before_runs`), which is given how many proofs the transaction
  came with. It is entered with nothing asked of the transaction before it: by a block
  that is applied (`fork_db::validate_transaction_signatures`), by a producer's queue
  (`ForkDb::push_transaction`), by the replay tool's trial of a transaction
  (`speculate`), and by the door of a chain's first block (4.6). THE FIRST THREE ASKED
  B0a THEMSELVES BEFORE THEY ENTERED THE CHECK, WHICH WAS WRONG in two ways:
  - A transaction that fails both B0 and B0a was refused for its count, where the table
    has the block it names first. The words of a refusal hung on the door the
    transaction came by.
  - A producer's queue answered the count as an error of its own function, which is how
    a failure of the producer is answered, and the node's production loop ends on such
    an error (`production_error`). A refused transaction is one that was not taken: the
    check answers it so, with its trace for whoever waits, and the queue goes on.

  The doors ask nothing now (tests: the rows `a claim, no proof and a block not held`
  and `a proof, no claim and a block not held` of 25a; the six queued transactions of
  25c; `a_node_that_trusts_the_producers_takes_blocks_without_proofs_and_asks_what_needs_none`).
  The replay tool keeps one question of its own, which decides nothing of the check:
  bytes that are no transaction are not compared. ONE DOOR IS NOT MENDED: the tester's
  (`rust/node/psitest/src/host.rs`, where a transaction is pushed), which still asks
  the count before it enters the check, so a transaction pushed in a tester that fails
  both B0 and B0a is refused there with B0a's words. It is mended when the branches of
  this work are joined.
- **Where a node's pre-check is asked** (BUILT in the Rust node:
  `BlockContext::verify_proofs_asking`). A node may have a pre-check of its own (4.5): a
  service of the node, named by the node's row as its `preverifyTransaction` callback,
  which is RUN for a transaction and answers, for each claim, the token of a run it
  made (`call_preverify`; zeros where it made none). Two doors ask it: a block that is
  applied, and a producer's queue. (At the door of a block a node that takes the
  producers' word does not ask it: it makes no run a token could stand for.) THE DOORS
  ASK IT THROUGH THE CHECK, AND THE CHECK ASKS IT ONCE, AFTER B0, B0a, B2 AND B2a TO B2d
  HAVE PASSED and before the first claim is looked at. `verify_proofs_asking` is
  `verify_proofs` with the tokens as a question in place of the tokens; `verify_proofs`
  itself takes the tokens at hand, and every caller of it has no pre-check and gives
  none: the tester's door, the replay tool, the door of a chain's first block. The
  question is not asked of a transaction that one of those checks refuses, nor of one
  with no claim (B1). Two reasons:
  1. Nothing is asked or run for a transaction that a count refuses. The two doors
     asked the pre-check before they entered the check, so a service of the node was
     run for a transaction that B0, B0a or B2 then refused: the fault of the bullet
     above, one step along.
  2. A failure of the question is THE NODE'S OWN: it has no writer for the callback, or
     its store failed. (What the callback's own run fails with is no failure of the
     question: the pre-check then left nothing, and the claim is run.) At a producer's
     queue a failure of the node ends the making of blocks. A transaction that is
     refused anyway must not be able to reach a path that can fail so; asked first, the
     callback is reached by junk.

  A failure of the question is the error of `verify_proofs_asking` itself and not the
  transaction's verdict: no trace is made of it, nobody is told that the transaction was
  refused, and each door answers it as it answers any failure of the node. (Test 25d,
  with a pre-check that counts its calls. THAT EACH DOOR HANDS THE FUNCTION'S ERROR ON
  AS ITS OWN IS BY READING, two lines; no test makes the callback's question fail at a
  door, which needs a store that fails.)
- **B2a to B2d are of the chain's limits for proofs, not of the transaction** (BUILT in
  the Rust node, asked in `before_runs`: `execution_context::check_stack_setting`,
  `transaction_context::check_room_for_claimed_code`,
  `execution_context::check_limits_admit_code_by_id`,
  `transaction_context::check_stack_enters_claimed_code`; the rows `a stack over the
  ceiling`, `room for no code`, `more pages than a memory has`, `no stack` and `a stack
  one byte short of the entry` of 25a). They are the refusals of the path that loads and
  runs a claim's code that READ ONLY THOSE LIMITS: one row (the limits for proofs; the
  default where there is none) and constants of the node, and no byte of any code. They
  are asked once for a transaction with claims, after B2 and before V1 of its first
  claim, IN THE ORDER B2a, B2b, B2c, B2d, by every kind of node; a transaction with no
  claim is not asked them (B1 ends the check). B2a to B2c are asked by the function the
  loading path asks with and so in its words; B2d, which that path asks in the code the
  engine compiles, by the accounting that code's figure comes from, in the words a run
  ends with. A row that does not decode refuses where it is read, as `row does not
  decode:` and the reader's words
  (`limits_for_proofs_that_do_not_decode_refuse_a_claim_on_every_kind_of_node`).
  - B2a. The engine's native stack is made for a `max_stack_bytes` of at most 16 MiB
    (`tail-calls.md`, section 5).
  - B2b. The check of a claim is an execution of its own, whose count of codes starts
    at nothing and is held to `numExecutionMemories` of the limits for proofs, at most
    64 (`service-count.md`); the code the claim names is the first it counts. Limits
    that hold 0 have room for no code.
  - B2c. Admission's first stage judges the limits and the code version before it reads
    a byte of a module (`psizam::admission::check_configuration`): a memory of 32-bit
    addresses has at most 65,536 pages. (It also says that `max_stack_bytes` fits a
    signed 32-bit number, which B2a says already, and that the code version is known,
    which for code named by its id is always 0.)
  - B2d. THE STACK RULE: a function costs of `max_stack_bytes` the bytes of its
    parameters, locals and operands at their most, and a fixed part more that every
    function costs (`byte_stack_usage`, in admission's accounting:
    `psizam/src/admission/body.rs`; the fixed part is 16 bytes, `FRAME_BYTES`, written
    there and nowhere else in the Rust node program). It is entered only where the run
    has that much left; the
    check is in the code the engine compiles, with the cost admission gave the
    function, and its failure ends the run as `stack overflow`. THE ENTRY: the node
    enters the code a claim names by `called`, with five parameters that the node
    fixes, three of 64 bits and two of 32: 32 bytes. So no function of that type costs
    less than 16 + 32 = 48, whatever its body is, and under limits for proofs with less
    stack no claim's entry is entered: no claim is accepted, whatever its code.
    - THE FLOOR IS THE LEAST COST OF A FUNCTION A RUN UNDER THE TABLE IS ENTERED BY AND
      CAN END WELL THROUGH. It is derived, not written
      (`transaction_context::stack_floor`): the entry points of the runs that read the
      table, each asked of admission's accounting for what a function of its type costs
      with no local and no operand (`psizam::admission::least_stack_of_entry`), the
      least of them. The type of an entry point is taken from admission's table of
      entry points (`psizam/src/admission/host.rs`, `KNOWN`), which a module's export
      of that name is held to: THE ONE DEFINITION. (The engine has the types a second
      time, to enter with; `the_engines_entry_points_are_admissions` holds them to
      admission's, name by name.) No figure of the floor is written in the Rust node
      program. The native node program written in C++ has the two floors as numbers
      (48 and 24, in `PsizamPolicy.hpp`), with the Rust definition named as the rule's:
      the parser it uses gives the cost of a body it has read, and has no function for
      the least cost of a type.
    - THE ENTRIES THE FLOOR IS TAKEN OVER ARE THE ENTRIES OF EVERY RUN, BY
      CONSTRUCTION. A code is entered by an entry point of the engine and by nothing
      else: every function of the node that begins a run names its entry point, and
      none takes the name of an export as text. (One did: the function a socket's
      message and its end are run by, `TransactionContext::exec_export`, entered any
      name it was given as a function that takes nothing, which costs 16 at the least,
      under the limits for services. Its four callers gave it `recv` or `close`. It
      takes an entry point now, and refuses every one but those two as the node's own
      mistake: `a_code_is_entered_by_an_entry_point_and_by_no_other_name`.) And which
      entry points begin a run under which table is asked of EVERY entry point there
      is, with no case for "the rest" (`transaction_context::enters_a_run_under`): an
      entry point added to the engine does not compile until that is said. THE ENGINE
      HAS FOUR FUNCTIONS THAT ENTER AN EXPORT BY A NAME THE CALLER GIVES
      (`Instance::call_void`, `Instance::call_dynamic`, and the same two of
      `HostContext`), and a module that uses them (`engine::testing`: the test double
      and the scenario runner of its own tests). THEY ARE NOT IN A BUILD OF THE NODE:
      they are behind the engine crate's feature `testing`, which the crate's own
      tests and its example turn on and no other crate does, so a call of one in the
      node does not compile
      (`no_build_of_the_node_has_the_engines_test_feature`, over the normal and build
      dependencies of every crate of the node's workspace). When this was first
      written the text named one of the four, all four and the module were in every
      build, and nothing but the node not calling them held it. Found by a reader.
    - What the node enters BESIDES the entry does not lower the floor: the function a
      module's start section names (16 at the least), its export `start` (24),
      `psibase_alloc` for the entry's arguments (20 by its one parameter, which is what
      `least_stack_of_entry` answers for it: a function of that type with no local and
      no operand. One that RETURNS holds its result as an operand, 4 bytes more: 24,
      the figure of the next sub-point). A run that enters them still has to enter
      `called`.
    - THE FLOOR IS EXACT, SEEN IN A RUN. Under limits for proofs with a stack of exactly
      48 a claim is ACCEPTED, by a node that checks as by one that loads no code, where
      its code costs no more: it accepts in the function its start section names (the
      claim's action is the current one while a module starts, so `setRetval` there is
      the claim's answer; 24), returns a constant from `psibase_alloc` (24), and has a
      `called` with nothing but its parameters (48). With 47 the same claim is refused
      by all (the rows `the stack of the entry and no more: a claim of the least code`
      and `a stack one byte short of the entry: a claim of the least code` of 25a). So
      the floor is neither too low nor too high, and FROM THE FLOOR UP EVERYTHING IS
      THE CODE'S DOING: a code one of whose functions costs more than the limits hold is
      refused by its run, where that function is entered, which is kind (iii) of the
      list below and the producers' word on a node that loads no code.
    - Under the floor, what the run of a claim would end with depends on the code: a
      stack overflow where `called` is entered or before it, or, for a module with no
      `psibase_alloc`, the words of line 25 of the list, or what a function that runs
      before `called` aborts with. B2d is asked before any of it and says `stack
      overflow` for all.
  - A block's write of a chain's limits is held to all four: the ceiling of
    `max_stack_bytes`, the floor 1 of `numExecutionMemories`, the 65,536 pages, the
    floor of the stack (`verify_wasm_config_row`, for a service's put and for a row of a
    state delta; the last in words of its own, `wasm configuration: max_stack_bytes is
    N, under its floor of F`, by the function B2d asks with:
    `transaction_context::check_stack_floor`). So B2a to B2d refuse only on a state that
    came in without that check. WHAT IS LEFT FOR THEM, in three sentences. (i) After
    the checks at the write, at the state delta, at the header and at the snapshot
    (below), no state a Rust node holds reaches B2a to B2d, bar a row put by hand while
    a change of producers is pending (the announcement of the limits waits for the
    change to end, and with it the node's check of its own state). (ii) They are kept
    as a second guard, asked by every kind of node as before, and their tests ask them
    through a door that says what it is: the row is put into the state by the node's
    own hand before each block and taken out before the block ends, so the block
    announces nothing (`Chain::hold_proofs_limits_by_hand` in
    tests/native_functions.rs). (iii) A node that has every one of those entrance
    checks needs none of the four, and whether they stay is OPEN (below).
  - WHERE LIMITS ARE HELD: THREE PLACES, ONE FUNCTION (BUILT in the Rust node program;
    of the three the native node program written in C++ has the first, and the other
    two follow). The check is `native_functions::check_limits`: the count of execution
    memories, every member's ceiling, for the limits for proofs the ceiling of their
    pages (512: 4.1, "Memory", "The limits for proofs") and then that of their table's
    elements (8,192: 4.1, "Tables"), the floor of the stack, in
    that order, in the same words wherever it is asked. (The function ends with two
    questions more, those of admission's first stage, in its words: at most 65,536
    pages, and a stack that fits a signed 32-bit number. NEITHER CAN FAIL WHERE IT
    STANDS: the ceilings asked before them hold `max_pages` to 65,536 and
    `max_stack_bytes` to 16 MiB.) THE ORDER IS THE RULE'S, since
    every node has to give the same words: limits with two faults are refused in the
    words of the one asked first. So no stack with 65,537 pages is refused for its
    pages, no stack with no execution memory for its memories, and for proofs no
    stack with 513 pages for the pages and no stack with a table of 8,193 elements
    for the table
    (`limits_are_not_written_with_less_stack_than_an_entry_costs`); and for proofs 513
    pages with a table of 8,193 elements are refused for the pages
    (`a_chain_holds_its_limits_for_proofs_to_a_table_of_8192_elements`). The lines of
    the native node program written in C++ ask in the same order and the same words,
    as they are written; of the five questions it lacks the two ceilings of the
    limits for proofs, of their pages and of their table. Limits come into a state a
    node runs code under by three ways, and each asks it:
    1. A SERVICE'S WRITE of the row, of either table, and a row of a state delta
       (above).
    2. A HEADER. A header that changes the side of the verify services states the
       limits for proofs, and a node writes them from the header alone, where it makes
       the state of the header as the block arrives and before it executes the block,
       into the database that the signatures of later blocks are checked with
       (`BlockHeaderState::next`, `header_validation::update_services`; the loader of a
       snapshot file advances the same database by the same function, where a change
       ends). THE RULE, the same for every node:
       - a header that announces limits other than those in force is refused unless
         they pass the check of a write of the row of limits for proofs;
       - limits equal to those in force are not checked again;
       - a chain starts with the all-zero limits, under which no code runs (so a chain
         does not go back to them: that is a change, and it is refused).

       The limits are asked before any code of the header is read, and before the
       header is asked whether it carries code at all (`BlockAuthState::next`): a
       header that fails on both is refused in the words of its limits, whether it
       carries too little code or has no `authCode`. (One with no `authCode` was
       asked for its code first when this was first written, and refused as `code
       must be provided when changing auth services`: the same kind of refusal, in
       other words. Found by a reader.) The refusal is the
       header's own: the block is refused as it arrives, and no state is made of the
       header. Two tests in tests/replaced_change.rs hold it:
       `a_header_is_held_to_the_limits_for_proofs_a_block_could_have_written` and
       `a_block_whose_header_announces_limits_no_block_could_have_written_is_refused_as_it_arrives`.
       WHAT THIS CLOSES, AND NO MORE. It changes no verdict on a chain a node executes:
       a node that executes a block refuses a header its own state does not make
       (`blockId does not match`), and the state never holds a row the write refuses.
       What it closes is the time before the execution, and above all the case where
       the check of the block's signature is put off (the node could not run it as the
       block arrived): there the limits of the header are the only bound on code that
       nobody has signed for yet, as far as this node knows. No harm from that gap was
       shown.
    3. THE STATE OF A SNAPSHOT, from a file and from a peer, whose rows are stored as
       they come. Two things of it are asked, by one function for both loaders
       (`fork_db::verify_state_limits`), after the rows were read against the checksum
       the snapshot states, and before anything of the snapshot is the node's:
       - THE TWO ROWS OF LIMITS, those for services and those for proofs, each as the
         snapshot's bytes through the check of the write (the form, the key, the
         limits);
       - THE LIMITS FOR PROOFS THAT ITS CONSENSUS ANNOUNCES (the status row's
         `consensus`), those in office and those of a change that is pending, each by
         the rule of a header (2) as a change from the all-zero limits.

       A snapshot that fails is refused as `Snapshot holds limits no block could have
       written: ` and the words of the check.
       - A FILE (the node program's `load_snapshot`): the database is as it was, the
         node's own rows of the file not written
         (`a_file_whose_state_holds_limits_no_block_could_have_written_is_refused`,
         `a_file_whose_consensus_announces_limits_no_block_could_have_written_is_refused`).
       - A PEER'S (`ForkDb::apply_snapshot`, after the producers' signatures over the
         checksum and the checksum itself): the node is at the head it had, nothing is
         recorded, the snapshot's block is not a block the node holds, and the rows
         that came go with the loader, as for a snapshot whose checksum is not the
         signed one
         (`a_peers_snapshot_whose_state_holds_limits_no_block_could_have_written_is_refused`,
         `a_peers_snapshot_whose_consensus_announces_limits_no_block_could_have_written_is_refused`).

       THE PEER'S WAS NOT HELD WHEN THIS LIST WAS FIRST WRITTEN, and the list said
       "three places" all the same. A node that joined from a peer's snapshot took the
       two rows as they came, and for its state B2a to B2d were the only guard, not
       the second. Found by a reader of the commit that built the file's check.

       THE LIMITS OF THE CONSENSUS WERE NOT ASKED OF A SNAPSHOT WHEN ITS ROWS FIRST
       WERE. The headers that come with a snapshot are asked where a change ENDS (2),
       so the limits of a change still pending at a file's block were asked by
       nothing before the store changed; and nothing holds the status row of a peer's
       snapshot to the headers that came before it, so its limits were asked by
       nothing before the node took the snapshot's block for its own. What asked
       them was the node writing the state as its own ("A node reading its own
       state", below), of the newest consensus alone. Seen by the two tests before
       the mend: such a file was refused as the node's own failure (`the state holds
       limits for proofs that no block could have written: `) after three of the
       node's own rows of the file were written, and such a snapshot of a peer in the
       same words after the node held its block. And with only the newest consensus
       asked, a peer's state whose limits IN OFFICE no block could have written,
       with a change pending that a block could have written, is TAKEN (seen by the
       same test with the mend made to ask the newest alone). Found by a reader of
       the commit that built the file's check.

    THE STATUS ROW IS NOT A WAY IN. The limits a state's consensus has in office
    (`consensus.current.wasmConfig` of the status row), with the producers and the
    verify services in office, are the node's to write, by its own hand, where a change
    ends: the change it makes current is one a service asked for (the producers) or
    one the node announced from the state (the verify services, with the limits for
    proofs it took from their row). A SERVICE'S PUT of the status row that changes
    `consensus.current` in any member is refused, IN A CHAIN'S FIRST BLOCK AS IN EVERY
    OTHER, as `a service does not write the consensus in office: it asks for a change
    of it` (`native_functions::verify_status_change`;
    `a_service_does_not_write_the_consensus_in_office`, and for a first block
    `a_first_blocks_service_does_not_write_the_consensus_in_office`). The put is held
    to the row as it was before the put, which the node wrote: so a service does not
    remove the status row, and a put that finds none is refused ("The row before is
    always there", below). And OF THE ROW A SERVICE WRITES TWO THINGS AND NO OTHER, the
    change it asks for and the root of events: every other member is the node's, a
    change is numbered for the block it is asked in, and the block's number is the
    node's own ("A service writes the change and the root of events", below). What a
    service asks is a change (`consensus.next`), and a
    change a service asks for is of the producers' side alone: its verify services and
    its limits are those in office (`header-v2.md`, L5, which the same check of the put
    asks). BUILT in the Rust node program; the native node program written in C++ takes
    such a put, and the removal, until it asks the same (4.9), so a block with one is
    refused by the one program and taken by the other.
    - THIS PUT WAS NOT HELD WHEN THE THREE PLACES ABOVE WERE FIRST WRITTEN. The check
      of the put held the row's form, its key and the change it asked for, and asked
      nothing of `consensus.current`: a privileged service could put limits into the
      consensus in office, alone, or with a change that had them too (which the check
      of a change took for no change of the services' side). By reading, and not
      run: the block's own header then announced those limits, and where no block
      could have written them the block's end failed as the node's own for what a
      transaction of the block did. Found by a reader of the commit that built the
      header's check.
    - A CHAIN'S FIRST BLOCK WAS EXEMPT, AND IS NOT (gofractally/psibase#3430). The
      check of the put returned at once in a first block, so a privileged service of
      a first block could put anything into the consensus in office. Limits for
      proofs put there that no block could have written were asked by nothing while
      they were in office: where a block ends the database asks the limits of the
      newest consensus alone, and that was the pending one, which the node announces
      from the state. SEEN BY A TEST while the road was open: a node that loaded the
      state of such a first block as its current one held the written limits as in
      office, where the node that had made the block and followed its header held
      none; and the function both loaders of a snapshot ask refused that state, which
      the node had made by executing a block and held as its head. No code was
      admitted or run under the written limits meanwhile (the code of a
      transaction's claim goes by the state's own row; a verify service for a
      producer's signature by the row of the database signatures are checked with,
      which had the pending consensus's limits).
      A FIRST BLOCK NEEDS NO SUCH PUT. The node begins it with no consensus in office
      and a change of the block itself pending (`consensus.next`, of block 2); what
      the block's services ask goes into that change; where the block ends the node
      writes the verify services and the limits of the state into it; and with no
      producers in office the block is final by itself, however many producers it
      names, so the block after it begins with the change in office. A first block's
      put is asked what the put of any block is, in the same order and the same
      words, with ONE DIFFERENCE AND NO OTHER: nothing is asked of the claims of the
      change it asks for (the next point). (The row's debug status is asked there as
      in any block: the row before a first block's put has the node's copy of the
      genesis record's, written when the node read that record, before any service of
      the block ran. Where the block ends the node holds the row to the record once
      more.)
      SHOWN BY RUNS, before the rule was built, of a node made to refuse every put of
      a first block that changes `consensus.current`: the boots of the tests of the
      stored system services; the chains the tests of a service boot from the package
      sets, on the tester program (`verify-p384`'s tests: the development set, the
      production set and a minimal one); and a first block whose boot calls
      `producers::setProducers` with two producers and their keys
      (`a_first_block_names_two_producers_and_the_next_block_is_signed_under_them`).
      After that first block a block of the one producer is signed with its key and
      checked by the chain's `verify-k1`, a block of the other under the first's
      signature is refused, a block of the other under its own is taken, and an
      account the first block did not name makes no block.
    - THE VERIFY SERVICES OF A FIRST BLOCK'S CHANGE ARE THE NODE'S TO ANNOUNCE TOO
      (gofractally/psibase#3430). In every other block the change of a put has the
      verify services and their limits as in office (`header-v2.md`, L5). A first
      block's put was not asked, and where the block ended the node took the services
      its change listed as the list it starts from (`update_auth_services`): an entry
      of that list for an account the block did not touch was kept without its code
      being looked up. SEEN BY A RUN before the
      rule: a first block whose service listed an account with no code row, under the
      hash of a stored verify code. The put was taken and the block's end passed; the
      header announced that account and the state's verify service and carried the
      code of neither; and no state is made of such a header (`Missing required
      code`), by the node that made the block or by a node that is sent it.
      THE RULE: in a first block too such a put is refused, as `a service does not
      write the verify services of a change: the node announces them from the state`
      (`a_first_blocks_service_does_not_write_the_verify_services_of_its_change`:
      an account with no code row under the hash of stored code and under a hash of
      none, a verify service exactly as the state has it, limits; each alone and
      with producers asked for too). ONE QUESTION, ONE TEXT, IN EVERY BLOCK. The
      put's check asks it once, after it has asked whether a change is pending, and
      these are its words wherever a put asks for a change with other verify services
      or other limits than in office, with other producers or without
      (`the_writes_of_a_service_that_would_change_both`). They are the true sentence
      in every block: a put never writes the services' side of a change. Until the
      two were made one, every block but a chain's first refused such a put in the
      words of a change of both sides (`header-v2.md`, L5, 1), which a change of the
      services' side alone is not. Those words stay where they are the right ones:
      for a header, and for a put that asks for other producers in the block that
      announces the verify services. NOT ASKED of a first block's change: its claims
      (`header-v2.md`, L5, 2), which name verify services that the state has and the
      consensus in office does not have yet. That is all a first block's put is
      spared. A boot's keyed producers
      pass: the two producers of the test above are both under keys of `verify-k1`,
      which the
      genesis transaction stores, and `Producers` hands the services' side of the
      change back as it is in office.
    - THE ROW BEFORE IS ALWAYS THERE (gofractally/psibase#3430). Everything above
      holds a put to the row as it was before the put, and a service could take that
      row away. The removal of a row of `native` was asked whether a service writes
      the row's table, which for the status row it does, and nothing more. A put
      after the removal found no row, and with none it was held to nothing: what it
      wrote as in office was compared with nothing, and the change it asked for with
      the put's own `consensus.current`. So the road of the two points above was open
      again, by a removal and then a put; and in a block that is not a chain's first
      it had been open since the put was first held. By reading, and not run: a
      verify flag taken, or a code row removed, in a state with no status row was
      passed in the same way where it is asked whether a claim names the service.
      SEEN BY A RUN before the rule: in a first block the removal alone was taken and
      the state then had no status row; the removal and then a put that named an
      account with no code as a verify service, in office and in the change, were
      taken, and the row then had that account in office; in a later block the
      removal and then a put with 513 pages as the limit for proofs in office (the
      ceiling is 512) were taken, and the row then had them.
      THE RULE, in every block, a chain's first too:
      (1) A service's removal of the status row is refused, as `a service does not
      remove the status row` (`native_functions::verify_remove_constrained`; a
      removal of a range is asked row by row). The row is the node's: the node
      writes it before any service of a block runs and where the block ends, so its
      removal never has a meaning.
      (2) A write that is held to the status row and finds none is refused, as `the
      state has no status row: the node writes one before any service runs`: a put
      of the row (`verify_status_change`), and outside a first block the put or the
      removal of a code row or of a row of stored code, of which it is asked whether
      the code under a producer's claim stays (`check_claimed_code_stays`, which by
      hash took the place of `check_no_claim_names`: that one was asked where the
      verify flag was taken from a verify service or its code row removed).
      This is no second rule: it ends a silent pass on a state the node never makes,
      and with (1) no service makes it either.
      Tests: `a_service_does_not_remove_the_status_row` (the removal alone; and the
      removal followed by a put of the row as it was, of the account with no code
      and of the 513 pages; each in a first block and in a later one),
      `a_service_does_not_remove_the_status_row_by_a_range` (the ranges that hold the
      row's key: the whole database, with room for many rows and for one; from the
      key on; the key alone, from the bottom and from the top; up to the key, with
      it: refused. The ranges beside the key: taken, nothing removed. The code row of
      an account that is no verify service, in a range: removed. Each in a first
      block and in a later one) and
      `a_write_that_finds_no_status_row_is_refused` (the row taken away by the
      test's own hand, since no service can; with the row put back the same writes
      are taken). No test of `psizam` or of `psinode-native`, and no chain their
      tests boot, makes a write that (1) or (2) refuses: seen by a run of both with
      the refusals in. A key of the status row's table other than the row's own is
      not the status row: no put makes a row there (`StatusRow has incorrect key`),
      and of its removal nothing more is asked than before. The native node program
      written in C++ has neither refusal (4.9).
    - A SERVICE WRITES THE CHANGE AND THE ROOT OF EVENTS, AND NOTHING ELSE
      (gofractally/psibase#3430). The put was held in what it wrote as in office and
      in the services' side of its change, and in nothing else of the row; and of
      what it was not held in the node reads two numbers. SEEN BY TWO RUNS before the
      rule (x86-64 Linux):
      A CHANGE NUMBERED FOR ANOTHER BLOCK. The block's end announces a change whose
      number (`consensus.next.blockNum`) is the block's, and a block's start makes a
      change current once its number is no later than what the head commits. The put
      was not asked the number. With nothing pending, block 3 took a change of the
      producers numbered 2. Its header announced nothing; block 4 began with those
      producers in office in the state's row, and announced nothing; and a node that
      followed the headers held the producers of before. A consensus was in office
      in the state that no header had announced.
      THE NUMBER OF THE BLOCK BEING BUILT, WRITTEN BY THE PUT. Whether a change is
      pending was told by the put's own `current.blockNum`, and the block's end reads
      the same member of the stored row. With a change pending from block 3, a put
      of block 4 with another change was refused as pending with the row's number as
      it was, and TAKEN with the number written as 3. The block's end then announced
      that change in block 4's header, which no node takes while a change is pending
      (`header-v2.md`, L6): the fork database refused the block its own node had
      made, and the store's head had by then moved to it (gofractally/psibase#3434).
      THE RULE, in every block, a chain's first too:
      (1) OF THE STATUS ROW A SERVICE WRITES the change it asks for
      (`consensus.next`) and the root of events of the header being built
      (`current.eventMerkleRoot`), and nothing else. Every other member is the
      node's: the chain's id, the head, the debug status, the consensus in office,
      and the rest of the header being built, from which the block's end forms the
      block's own header. The row as it may be is THE ROW BEFORE WITH THOSE TWO TAKEN
      FROM THE PUT, and the put is compared with it whole, so that a member the row
      gains later is the node's until this rule names it. A put that differs is
      refused, as `a service writes only the pending change and the root of events of
      the status row: the rest is the node's` (`native_functions::verify_status_change`).
      The debug status and the consensus in office are asked before it and keep
      their own words. A put that says `false` for a debug status that the row does
      not have differs from the row before, and is refused in these words: the node
      writes that member absent or true, never false.
      (2) A CHANGE IS NUMBERED FOR THE BLOCK IT IS ASKED IN. A change that is not the
      row's as it was has the block's number, or the put is refused as `a change of
      consensus is numbered for the block it is asked in`.
      (3) THE BLOCK'S NUMBER IS THE NODE'S OWN, that of the header the node is
      building. With it (2) is asked, and whether a change is pending: not with the
      row's number and not with the put's.
      WHO WRITES THE ROOT OF EVENTS: `Transact`, on a chain that has an event
      indexer, after a transaction is settled, with the root the indexer reports
      (`save_event_merkle_root` of `packages/system/Transact/service-rs/src/state.rs`;
      `saveEventMerkleRoot` of `packages/system/Transact/src/Transact.cpp`). It reads
      the row, sets that one member and puts the row. SEEN BY TWO RUNS of the tests
      of the service `verify-p384`, each of which boots a chain from a package set,
      on the tester program built with the rule (macOS, arm64). With the rule as it
      is: 6 passed, 0 failed, the chain of the development set and that of the
      production set among them. With the root NOT allowed, on the chain of the
      development set: the first transaction pushed after the boot's first block was
      refused, `a service writes only the pending change and the root of events of
      the status row: the rest is the node's`. So a service of that chain writes the
      root after a transaction, and in those runs (the boots and the tests' own
      transactions) no service of those chains wrote any other member that is the
      node's; that no other service under `packages` writes the row is by a search
      of the sources, not by a run. The refusal does not name the service: that it is
      `Transact` is by reading, the two functions above being the only writers of
      that member in the repository. AND SEEN BY A RUN of the tests of `psizam` and
      `psinode-native` (x86-64 Linux) with the rule in and the root NOT allowed:
      nothing failed but two tests whose own scripts write the root. No chain of
      those tests has an event indexer, so the stored `Transact` wrote no root
      there; and no service of those tests, the stored system services among them,
      writes any member of the row but the change (`Producers`).
      A SERVICE THAT WRITES THE ROW IS BUILT WITH THE ROW'S PRESENT FORM. A service
      built before the row, or a header in it, gained a member reads every member it
      knows and packs the row back without the new one: its put is the row before
      less a member that is the node's, and it is refused, every time, in the words
      of (1). Before the rule such a put was taken, and the state's row silently lost
      the member. SEEN BY RUNS (x86-64 Linux): the bare `transact` the consensus
      simulation boots its chains with (`MockTransact.wasm`, stored beside
      `rust/node/psinode/tests/consensus_sim`) had been stored when the header had
      no deployment root. At every change it asked for it put the row back without
      `head.header.deploymentRoot`, the one difference between its put and the row
      before; with the rule, 33 of the simulation's tests failed, at that put or
      later for want of the change, and with the module built again from the same
      source the simulation passes (128 passed, 0 failed, 2 ignored). SO WHEN THE
      ROW GAINS A MEMBER, THE SERVICES THAT WRITE IT ARE REPLACED BEFORE THE NODE
      THAT KNOWS THE MEMBER. A service of the new form writes the same bytes as one
      of the old while the member is absent, so it can be in place first; one of
      the old form, on a node that writes the member, has its every put of the row
      refused, which for `Transact` on a chain with an event indexer is every
      transaction. The writers are `Producers`, `Transact` and that test service.
      Tests (`tests/replaced_change.rs`):
      `a_service_writes_only_the_change_and_the_event_root_of_the_status_row` (one
      put for each member of the node's, alone and with the two a service writes
      changed too, in a first block and in a later one; the row as a service built
      before the header's last member packs it, the head's header without its
      deployment root and nothing else changed; the two taken, and the block's
      header with the root);
      `a_change_is_numbered_for_the_block_it_is_asked_in` (numbers of the past and of
      the future, in a first block and in a later one; block for block the producers
      in office in the state are those of a node that followed the headers);
      `a_service_does_not_write_the_number_of_the_block_being_built` (the second run
      above: refused, and block 4 is made and taken);
      `a_put_is_asked_with_the_nodes_own_number_of_the_block` (the row's number made
      to differ by the test's own hand, since no service can: the put is asked with
      the node's number all the same);
      `a_change_taken_back_in_the_block_that_asked_for_it_was_never_asked_for` (a
      change asked for in the block being built is taken back, in a later block and
      in a first block, and asked for again in a later one: taken; the block
      announces what the row holds where it ends, a verify service installed in it
      too when the change was taken back; `header-v2.md`, L6). The native node
      program written in C++ has none of the three (4.9).
    - No service of the repository, built from the tree as it is, makes such a put,
      in any block, and none removes the row (a stored module of an older form did:
      above, "A service that writes the row is built with the row's present form").
      `Producers` writes
      the change (`consensus.next`), `Transact` the root of events of the header being
      built (`current.eventMerkleRoot`, which is the row's block header and not its
      consensus), and both hand `consensus.current` back as they read it; so does the
      test service `MockTransact`. (One test of a service takes the row away to see
      what the service says without it: by the tester program's own write between
      two blocks, which is no service's removal and is asked nothing.)
    - WHAT A NODE THAT LOADS A STATE HOLDS AS IN OFFICE
      (`BlockAuthState::load_current`, which takes `consensus.current` and asks
      nothing of it) is therefore what a node that followed the chain's headers
      holds: no put of any block changes it, no service takes the row away to put
      another, and a change comes into office only after the header of the block it
      was asked in has announced it. Before, this was the one place where two Rust
      nodes could hold different limits, or different producers, as in force. It is
      these rules that keep it so, not a check where the state is loaded. The tests
      `a_service_does_not_write_the_consensus_in_office` and
      `a_first_blocks_service_does_not_write_the_consensus_in_office` assert the two
      equal in the verify services and the limits, for the block their puts were
      tried in (a later block, and a first block), and
      `a_change_is_numbered_for_the_block_it_is_asked_in` in the producers.
    - A row of a state delta is not held to the row before it: the status row of a
      delta is the node's own write of the block that made it, where the consensus in
      office may have changed. It is held to its form and its key, as before. AND A
      DELTA DOES NOT REMOVE IT (gofractally/psibase#3430): the node writes the row
      where every block ends and no service removes it in a block, so the delta of
      no block has its removal, and a delta that has it is refused where a joiner
      applies it, as the removal of a row the node alone writes is (`state delta:
      native table 1: Unrecognized key in nativeConstrained`;
      `native_functions::verify_native_row_of_delta`). It is the row's own key that
      is refused, as in a block: a block's removal at another key of the table is
      taken and leaves a remove record (`state-deltas.md`, "a removal of a row that
      never was"), which a joiner takes too. Test (`tests/state_deltas.rs`):
      `a_delta_does_not_remove_the_status_row`. The native node program written in
      C++ takes the removal (4.9).

    A NODE READING ITS OWN STATE asks the same of the limits its state's consensus
    announces, as a change from the all-zero limits a chain starts with
    (`header_validation::copy_services`: where a node loads a state, and where the
    database, finishing a revision whose consensus is not the one its record of it
    holds, writes again the rows that signatures are checked with: `write_light`. Not
    at every revision: a block that leaves the consensus as it was copies nothing).
    The rows of a state that blocks made were each held at the put, so this
    guards rows that came in by a put of the node's own hand: a test's, and a
    snapshot's as the second guard (the first asks them before anything of the
    snapshot is kept: 3 above).
    There the failure is THE NODE'S OWN (`Error::Storage`, `the state holds limits
    for proofs that no block could have written: ` and the words): it is no verdict
    on a block, and a block being executed is not called invalid for it. So a node
    does not finish a block on a state that would announce such limits. (Where the
    database writes those rows, a store that is full under the copy is still told as
    a refusal of what was asked: gofractally/psibase#3380.)
    (`a_state_whose_consensus_announces_limits_no_block_could_have_written_gives_no_auth_state`,
    `a_state_with_limits_no_block_could_have_written_is_not_made_final`).

    A table with no row has the default of that table (4.1, "Memory", "The limits for
    proofs"), and THE DEFAULT PASSES ITS OWN CHECK, in both tables and as a header
    announces it
    (`the_default_limits_pass_their_own_check`): a later change of a default, of a
    ceiling or of a floor is held to the others by it.

    THE CEILING OF A TABLE IS WHAT A SLOT OF THE ENGINE'S INSTANCE POOL HOLDS, 65,536
    ELEMENTS, where it was 1,048,576 (gofractally/psibase#3399; BUILT in the Rust node
    program, and in the native node program written in C++ the one number WRITTEN AND
    NOT COMPILED). It is a ceiling of every table of limits, the services' and the
    proofs', and it is there because of a fault that limits above it open. An
    instance comes from the engine's pool or, where no slot is free or the module fits
    none, from the engine without a pool, and which of the two a node gives is its own
    matter: the size of its pool, which is a setting, and what else it is running. In
    a slot the engine takes what the slot holds as the table's maximum and grows the
    table no further, whatever the chain's limits say; out of a slot a table grows to
    the limit. So under limits that allow more than a slot holds, one `table.grow` is
    answered with the size before by one node and with -1 by another, or by one node
    at two times (SEEN SO under limits of 65,537, a table of one element grown by
    65,536: granted without a pool, refused in a slot). No state holds such limits:
    `max_table_elements` above 65,536 is refused wherever a node takes limits from, in
    the words of every ceiling (`wasm configuration: max_table_elements is 65537,
    above its ceiling of 65536`). THE CEILING AND THE SLOT ARE ONE NUMBER, WRITTEN
    TWICE (the ceiling in the table of the limits' members, the slot in the engine's
    configuration), and a test of the engine asks that they are equal, so that neither
    is moved alone, and that under limits at the ceiling a table grows alike in a slot
    and out of one, to the limit and no further
    (`a_table_grows_alike_in_a_slot_of_the_pool_and_out_of_one`, which fails if a slot
    ever holds less than the ceiling, and
    `limits_that_allow_a_table_larger_than_a_slot_of_the_pool_are_refused`, of
    `rust/node/psizam/tests/engine.rs`;
    `a_chain_holds_its_limits_to_a_table_that_a_slot_of_the_instance_pool_holds` for a
    service's write; the row of a state delta, the header and the file each in the
    test of its own door). No default is touched: both tables allow 8,192.
    - A TABLE MADE LARGER THAN A SLOT was taken care of before: such a module is
      compiled for the engine without a pool and runs there
      (gofractally/psibase#2272). Under the ceiling no limits admit such a module, so
      no chain takes that road by a table any more. THE ROAD IS LEFT AS IT WAS (a
      module that fits no slot for another reason takes it still: one that declares
      another shape of memory than a slot has, one whose instance is larger than a
      slot), and the engine is held to it under limits built by hand, which no state
      can hold
      (`a_table_made_larger_than_a_slot_runs_without_a_pool_under_limits_built_by_hand`).
    - No file of vectors holds the limits' rules (the ceilings, the floors): each is
      held by the tests of the places limits enter a state. What is recorded is the
      admission's: the names, defaults and ceilings of the members
      (`rust/node/psizam/tests/admission-data/recorded/members.txt`), and what the
      admission says of each module of its corpora with every member at its ceiling
      (`ceilings.txt` beside it), both as the reference tool of the C++ admission
      printed them. THE TOOL WAS NOT RUN FOR THIS, AND SIX LINES WERE CHANGED BY HAND
      to what the Rust admission says under the new ceiling: the member's line, and
      the lines of five modules whose table is made with more than 65,536 elements
      (two that were admitted at the ceilings and are refused, `table-min65537` and
      `table-min-1000000`, and three that were refused in words that state the
      ceiling: `table-min-u32`, `spec/table/table.19` and `table.6`). So for those
      six lines the recorded file is the Rust admission's word and not yet the
      other's: they are to be recorded again by the tool when the C++ number is
      compiled (`live_at_ceilings` and `live_tables` of
      `tests/admission_differential.rs`, which compare the two line by line). THE SIX
      ARE NAMED WHERE A READER OF THE RECORDED FILES MEETS THEM, in a list beside them
      (`recorded/NOT-YET-PRINTED-BY-CPP.txt`: the file and the line as it holds it),
      and a test fails if the list names a line its file does not hold, so that it
      cannot go stale
      (`the_lines_not_yet_printed_by_the_cpp_tool_are_in_the_recorded_files`).

    OPEN, two lines:
    - no other row of a snapshot's `native` database is held to the check of its write
      (gofractally/psibase#3379). What holds a snapshot's rows today is the producers'
      signatures over the checksum of the state, and nothing of this node's own check;
      the rows of a state delta do have the check. It is a check the node lacks, not a
      way in.
    - B2a to B2d themselves. A node that has every entrance check (the write, the
      state delta, the header, the snapshot) needs none of the four: no state a block
      made can reach them, so taking them out would change no block's verdict. It is
      decided when the native node program written in C++ has the entrance checks;
      until then they stay, code and rule.
  - THE FLOOR IS A FIGURE OF EACH TABLE, by the same function, and the write of either
    row is held to its own (`limits_are_not_written_with_less_stack_than_an_entry_costs`,
    and the rows of the wasm configuration in
    `a_native_row_no_block_could_have_written_is_refused_when_applied`):
    - the limits for PROOFS: 48. Every run under them is the check of a claim or a
      service's question in the run mode `verify`, and is entered by `called`;
    - the limits for SERVICES: 24. A transaction is entered by `processTransaction`,
      which has two parameters of 32 bits: 16 + 8. `serve`, `recv` and `close` have the
      same type, and `called`, by which an action outside a transaction and every call
      of a service is entered, costs 48. Under limits for services with a stack of less
      than 24 no transaction is entered, so none could run to mend them.
      THE FLOOR FOR SERVICES DOES NOT SECURE THAT A TRANSACTION CAN RUN TO MEND THE
      LIMITS. It refuses only what no code can do, by the engine's accounting alone,
      and reads no code. From 24 up `processTransaction` can be entered. But a call
      from one service to another asks that the caller have 4,096 bytes of its stack
      left (`VMOptions::STACK_USAGE_FOR_CALL`, asked where the call is made) and gives
      the callee what is left beyond them, and the callee's `called` costs 48 at the
      least: out of `processTransaction` no service is called under 24 + 4,096 + 48 =
      4,168. So with 24 to 4,167 the transaction service runs as far as it calls no
      other service, and a transaction that would mend the limits calls one. From
      4,168 up, which limits let the chain's own services run depends on their code,
      kind (iii): that is the authority's to keep, as with any code it sets, and
      nothing is built for it.
    No B2d is asked of the limits for services where a transaction is run: every kind
    of node runs the transactions, so no two kinds part there.
  - As first built the node asked each of B2a to B2c only on the path that loads a code:
    the stack setting where a code is about to be loaded (`ExecutionContext::new`), the
    room where the run counts the code it enters (`TransactionContext::count_call`), the
    pages where the code is admitted. So a node that loads no code of a claim asked
    none: on such a state a block with a claim was executed by that node, with the
    proofs section and without, and refused by a node that checks (SEEN SO for each, by
    the rows `a stack over the ceiling: a claim within its budget`, `room for no code:
    a claim within its budget`, `more pages than a memory has: a claim within its
    budget`). B2a was found by one reading, B2b by the next, and B2c by the listing
    below, which was made so that no fourth is found the same way. (IT DID NOT END
    THEM. The reading after found limits a block may write under which admission
    refuses every module a claim can name. Those refusals read the code, so the
    listing has them as (ii), and they are OPEN: "Limits a block may write under
    which no claim is accepted", under the list.) The listing found
    the fourth: B2d was asked by no function at all, and NO FLOOR HELD THE WRITE, so a
    block could write limits for proofs with a stack under the floor, and from then on
    a node that checks refused every transaction with a claim and a node that loads no
    code executed it (SEEN SO, by the rows `no stack: a claim within its budget` and `a
    stack one byte short of the entry: a claim within its budget`: applied, applied,
    `stack overflow`). The floor at the write closes it for a state that blocks made;
    the same check at the state delta, the header and the snapshot closes every other
    way in ("Where limits are held", above); B2d is the second guard behind them.
  - The loading path asks B2a to B2c still, by the same functions, of whatever limits a
    code is loaded under, and the compiled code checks the stack at every function. For
    the code a claim names they are the limits B2a to B2d read, so none of the four
    refuses there for the limits alone: the count can refuse only a code that code
    calls, and the stack only a function that costs more than the entry's least.
  - What moved with them, for a node that checks, on such a state:
    - a transaction whose claim names no code, or code the chain does not hold, is
      refused by B2a to B2d, where it was refused by V1 to V3: the loading path asks
      them after V1 to V3 of the claim it loads (the rows `a claim that names no code`
      and `a claim that names code the chain does not hold` of 25a, under each of the
      four);
    - the order is B2a, B2b, B2c, B2d. The loading path asks the room first, then the
      stack setting, then the pages, and the stack of a function where the code runs.
      So limits that fail B2a and B2b refuse in B2a's words where they refused in B2b's
      (the row `all three`); the other pairs keep their order (limits that fail B2c and
      B2d refuse in B2c's words: the row `more pages than a memory has and no stack`;
      B2a and B2d cannot both fail);
    - B2c is asked before the stored bytes of a code are read. The loading path inflates
      them first, so a code whose stored bytes do not inflate (which no block can store)
      was refused in the inflating's words;
    - under a stack below the floor a claim whose code would have said something of its
      own before `called` (no `psibase_alloc`; an abort in a function that runs while
      the module starts; a run over its budget there) is refused as `stack overflow`;
    - and so is, under such a stack, a claim whose code ADMISSION refuses (V4, line 18
      of the list), which was refused in admission's words: B2d is asked before any
      code is loaded (the row `a stack one byte short of the entry: a claim whose code
      admission refuses` of 25a). Under limits that fail B2a, B2b or B2c nothing moved
      for such a claim: the loading path asks those three before the stage of
      admission that reads the module;
    - a transaction whose claims are all taken by their tokens (4.5), which loads no
      code, is asked the four too. THIS HOLDS BY THE ORDER ONLY AND CANNOT BE SEEN IN A
      RUN: a token stands for a run only where this process made that run under these
      same limits (the token is made from the bytes of their row) and the run accepted,
      and under limits that fail B2a to B2d the pre-check's run fails where the code is
      counted, loaded or entered. So no such token exists on such a state.
- **What a node that checks can refuse before a claim's code runs: the whole list**
  (the Rust node; read from the code, top to bottom, from where `before_runs` returns to
  the first instruction of the code a claim names). Each line says what the refusal
  READS, which is what decides who asks it: (i) only the transaction and the chain's
  rows; (ii) a byte of the claim's code, or what loading it says; (iii) a run. EVERY (i)
  IS ASKED BY EVERY KIND OF NODE: B2a to B2d and the read of the limits in
  `before_runs`, V1 to V3 of each claim. (ii) and (iii) are the producers' word on a
  node that loads no code of a claim: the declared difference. THE KINDS SAY WHAT A
  REFUSAL READS, NOT WHAT DECIDES IT, and "every (i) is asked by every kind" says no
  more than that: under some limits a block may write, a (ii) refuses EVERY code a
  claim can name, so there the limits decide, and a node that loads no code does not
  ask. That is OPEN ("Limits a block may write under which no claim is accepted",
  under the list). Two more marks: NEVER,
  for a refusal the code keeps and that cannot be reached after what was asked before
  it, with the reason;
  NODE, for one that is of the node and not of the chain (its threads, its memory, a
  failure of its database), which decides no block.

  | # | Where | Refused with | Reads | Kind |
  |---|---|---|---|---|
  | 1 | `verify_proofs`: the library makes the claim's action (`make_verify_of`) | `proofs and claims must have same size` | the transaction | NEVER: the checked reader took these bytes and B0a asked the count ("One reader for the check's own reads") |
  | 2 | `remembered_run`, where this node's pre-check left a token for the claim: V1 to V3 | 3.2's texts | the rows an id is bound by | (i): V1 to V3, asked by every kind (`check_claimed_code`) |
  | 3 | the same: the check's context has applied a transaction | `Internal error: a block context used to verify signatures should not have any transactions applied.` | the context | NEVER on a context at the state of the start of the block, which every caller makes the check on |
  | 3a | the same, where the remembered run made a call: each code that run called is looked for on this state, before any code runs (`claim_memory::held_copy`, the lookup of line 11) | nothing of its own. A called code that is not held here: the claim is RUN, and line 11 refuses that run. Other code under its id here: the claim is RUN, with that code. A row of the lookup that does not decode: `row does not decode:` and the reader's words | for each called id the row it is bound by (native table 31) and the first key of its stored code (table 3) | (i) by what it reads, and asked only by a node that holds a token for the claim (4.5). It decides nothing the run does not: a run made here reads the same rows by the same lookup where it enters each code |
  | 3b | the same, where the remembered run made a call: the chain's settings are read for the limit of open calls (native table 7, `ConfigRow`) | `row does not decode:` and the reader's words | a row | NEVER, as line 5: the check's context was started on this state, which read that row by the same call |
  | 4 | the same: a remembered run used more than is left | `a run is over the budget`, `the runs together are over the budget` | what a run of this process used | (iii) |
  | 5 | `prepare`: the chain's settings (native table 7, `ConfigRow`) do not decode | `row does not decode:` and the reader's words | a row | NEVER: the check's context was started on this state (`check_active` asks that it was), and starting it reads that row by the same call. On such a state both kinds of node refuse the block there, before any transaction is looked at |
  | 6 | `prepare`: the limits for proofs do not decode | the same | a row | (i): the read of B2a to B2d, in `before_runs` |
  | 7 | `exec_root_called`: V1 to V3 of the claim | 3.2's texts | the rows an id is bound by | (i): V1 to V3 |
  | 8 | `count_call`: no room for the code | `exceeded maximum number of running services` | the limits for proofs | (i): B2b. NEVER here for the code a claim names |
  | 9 | `get_execution_context`: the context has timed out | a timeout | the node's clock | NODE: a time limit of the node's own (a producer's `proof-timeout-ms`, the time a thread that answers requests is given); a block that is applied has none |
  | 10 | the same: the node's pool of instances has no room (two places) | `exceeded maximum number of running services` | the pool, of 128 instances on every node | NEVER for the code a claim names: it is the first instance of its context |
  | 11 | `ExecutionContext::new`: the code is not held, its row is missing | `verify code calls code this chain does not hold`, `service code record is missing` | the rows V2 and V3 read | NEVER for the code a claim names: V2 and V3 found both on the same state a moment before |
  | 12 | the same: the kind or version of the code. The version is asked twice more, where the engine's cache is asked for the module and where it makes the instance (`ModuleCache::obtain`, `ModuleCache::instantiate`) | `vmType is not 0`, `vmVersion is not supported` | nothing of the chain | NEVER: code named by its id is run as type 0 and version 0, and a cache that has its engines (line 14) has those of version 0 |
  | 13 | the same: the stack setting | `max_stack_bytes is larger than the wasmtime engine's native stack allows` | the limits for proofs | (i): B2a. NEVER here |
  | 14 | the same: the node cannot make its engines for claims | the engine's words | nothing of the chain | NODE |
  | 15 | the same: the thread does not load modules | `the service's module is not loaded yet: it is loaded on another thread` | the thread's rule | NODE: a thread that answers requests; the one that executes blocks loads |
  | 16 | the same, and lines 17 to 19 with it, only for a module this process has not yet compiled under these limits: the stored row of the code does not decode, or its bytes do not inflate to the stated size | `row does not decode:`, the library's words for stored code (`claims.md`, section 5) | the stored code | (ii): V4 |
  | 17 | admission, first stage (`check_configuration`) | `native WASM policy exceeds memory32 page limit`; `native WASM stack policy exceeds signed code-offset limit`; `vmVersion is not supported` | the limits for proofs | (i): B2c. NEVER here (the second by B2a, the third as line 12) |
  | 18 | admission, the rest: the declarations against the limits, the parser and validator (a tail call among what they refuse), the rules of a service's imports and entry points | admission's words; `code named by its id has a tail call: ...` | the code, and for its declarations the limits for proofs | (ii): V4. BUT UNDER SOME LIMITS A BLOCK MAY WRITE THIS REFUSES EVERY MODULE A CLAIM CAN NAME, and then the limits decide and not the code: OPEN (under the list, "Limits a block may write under which no claim is accepted") |
  | 18a | what admission admitted holds a float, a vector or an atomic operator: the type f32, f64 or v128 wherever a value type is written, an operator of floats, any operator of the prefix 0xFD or 0xFE (`claims.md`, section 7; `admission::admit_for_a_claim`). Asked where a cache of the engines that count a claim's gas admits a module (`ModuleCache::obtain`), so of every code that runs counted and of no other; before a compiler is given the module | the first found, by its bytes, and `: a claim's code may hold none` | the code | (ii): V4 |
  | 19 | what admission admitted is refused where it is compiled (`compile_metered`): by the step that hands the compiler each function's cost of the stack (admission's costs are not one for each function of the module, or one is 2^31 or more), or by the compiler | `stack accounting: ` and that step's words; the compiler's words | the code, and admission's costs of it | (ii): V4 |
  | 20 | the draw of the pages the module declares (4.1, "Memory") | `a run is over the budget` | the code (the pages its memory declares) and what the budget left | (ii) |
  | 21 | `exec_called`: a caller that acts for another calls a node-local service | `on-chain service cannot sudo when calling a node-local service` | flags | NEVER: the check has no caller and code named by its id no flag |
  | 22 | `run`: the instance is entered while it starts | `service was called while it was being initialized` | the context | NEVER before the code has run |
  | 23 | the instance is made: a data or element segment lies outside its memory or table | the engine's words | the code | (ii) |
  | 24 | the same: the system gives the node no memory for it | (the node ends) | the host | NODE |
  | 24a | the same: the engine cannot make the instance for another reason of its own, which is no trap of the module (its pool and then the engine without a pool cannot hold it; anything else it reports that is not of the module's code) | the engine's words | the host | NODE |
  | 25 | the code has no `psibase_alloc` for the claim's arguments | `no callable export named psibase_alloc` | the code | (ii) where the module has no start function and no export `start`; after one of those ran, (iii) |
  | 26a | from here the module's code runs: the function its start section names, its export `start`, `psibase_alloc`, `called`. The limits for proofs hold less stack than `called` costs at the least, so the run cannot end well whatever the code is | `stack overflow`, or what the code says before `called` is reached | the limits for proofs | (i): B2d. NEVER here |
  | 26b | the same, with the stack at that floor or above: a function that is entered costs more stack than the run has left; an operator costs more than the gas the run has left | `stack overflow`; `a run is over the budget` | the code as it runs | (iii) |

  - A failure of the node's database may come from any read above. It is NODE.
  - WHAT A BLOCK'S DOOR DOES WITH EACH `NODE` LINE. A failure that is the node's own
    says nothing of the block: the block is left as it is and tried again, and is
    NEVER marked invalid. A node that marked it would refuse a good block with
    everything built on it, for a fault of its own. The door decides by the KIND of
    the error it is handed, not by its words (`ForkDb::execute_block`): `Error::Other`
    is the block's own failure and marks it invalid with what builds on it; every
    other kind is the node's (`index_threads::is_node_failure`, the closed list). So
    each NODE line is held to the kind it is raised with:
    - a failure of the database: `Error::Storage`, or `Error::StorageFull` where the
      store has no room. The block is not marked; the error goes back to the node,
      which stops.
    - line 9, a time limit: `Error::Timeout`. The block is left untaken. (A block that
      is applied sets none.)
    - line 14, the engines for claims cannot be made: `Error::Engine`. The block is
      left untaken, and is the block the node holds to try again (`ForkDb::untaken`):
      `a_node_that_cannot_make_its_engines_for_claims_leaves_a_block_untaken` (compiled
      with the feature `test-faults` only, and run by
      `every_block_a_node_is_given_is_held_to_the_rules_that_need_no_run`: the cache it
      makes, one whose engines for claims cannot be made, is behind that feature and in
      no node). AS FIRST
      BUILT THIS WAS RAISED AS `Error::Other`. A node that could not make those
      engines marked a good block with a claim invalid, and every later block with a
      claim the same way, since the failure is kept for the process: it left its
      chain for a fault of its own. Found by the second reading of this list, which
      asked of the mark NODE what the door does with it. The engines of services and
      of the index threads fail by the same function now (`vm_engine::engines_unmade`).
    - line 15, a thread that does not load modules: `Error::Engine`, in the same
      words. IT IS NEVER RAISED AT A BLOCK'S DOOR: only a cache made for a thread that
      answers requests puts a load off (`WasmCache::deferring`), and the thread that
      executes blocks has none such. That is the first guard, and the kind is the
      second: were it raised there, the block would be left untaken and not marked
      (`a_module_left_to_another_thread_is_the_nodes_own_failure` holds the kind; no
      test brings it to a block's door, where it cannot be raised). AS FIRST BUILT IT
      WAS `Error::Other` with the node's cause, and the first guard was the only one.
    - line 24, no memory for an instance: the process ends, and no block is judged.
    - line 24a, an instance the engine cannot make for another reason of its own:
      `Error::Engine` (what the engine reports that is no trap, no failure of a call
      to the node and no missing export becomes that kind: `impl From<CallError> for
      Error`). The block is left untaken. BY READING: no test makes an engine fail so.
  - Lines 2 to 4 are entered only where a pre-check of this node left a token (4.5).
    The check asks the node's pre-check for such tokens once B0 to B2d have passed, at
    the two doors that have one (`call_preverify`, by `verify_proofs_asking`; above,
    "Where a node's pre-check is asked"); what a service fails with there refuses
    nothing: the claim is run. The question has two failures of its own, and neither
    is a line of the table. ITS STORE FAILED: NODE (`Error::Storage`; the block is not
    marked, and the node stops). IT HAS NO WRITER (`block context has no writer`):
    NEVER at the two doors, each of which asks the question of the block's own
    context, and that one is made with its writer (`BlockContext::new`). The kind of
    this second failure is `Error::Other`, the kind a block is marked invalid for:
    construction is its only guard, where line 15 has its kind for a second. NOT
    MENDED.
  - WHERE V1 TO V3 ARE ASKED differs between the kinds, and is the one (i) not asked in
    `before_runs`: a node that checks asks them of a claim where it comes to it, after
    the runs of the claims before it; a node that loads no code asks them of every
    claim after `before_runs`. Both ask them of every claim they reach, so both refuse
    the block; the words differ where an earlier claim's run refuses first ("A block
    that both refuse may be refused in different WORDS", below).
  - Lines 26a and 26b, and the stack. The check of a function's cost of the stack is
    made where the function is entered, in the code the engine compiles, with that
    function's own cost: by what it READS it is of the code as it runs, (iii). One part
    of it reads the limits alone: the node enters a claim's code by `called`, whose
    parameters it fixes, so the least that entry costs is a figure of the node, and
    under limits that hold less the run of every claim fails whatever its code is.
    That part is 26a, kind (i), asked by every kind of node as B2d and held at the
    write of the limits ("B2a to B2d", above, with the derivation of the figure). What
    is left is 26b: with the stack at the floor or above, whether a claim's functions
    fit is its code's, and at exactly the floor one claim is accepted and another
    refused (the rows `the stack of the entry and no more` of 25a).
  - What the list is for. Four times a rule that reads only the chain's rows was found
    on the path that loads and enters a code, asked by no node that loads no code (B2a,
    B2b, B2c, and B2d, which no function of the node asked at all). The
    sentence "every rule that reads only the transaction and the chain's rows is asked
    by both" is to be checked against this list, line by line, and a change to the
    path that loads or enters a claim's code adds its line here.
  - **LIMITS A BLOCK MAY WRITE UNDER WHICH NO CLAIM IS ACCEPTED: OPEN.** The write of a
    row of limits holds every member to a ceiling, and only two to a floor: the count
    of execution memories and the stack. SEVENTEEN OTHER MEMBERS OF THE LIMITS FOR
    PROOFS HAVE VALUES THAT A BLOCK MAY WRITE AND UNDER WHICH NO CLAIM IS ACCEPTED,
    WHATEVER ITS CODE. The node requires things of every module a claim can name (an
    export `called` with its five parameters, `psibase_alloc` for the claim's
    arguments, a memory, a way to accept), and under these values admission admits no
    module that has them, or no run of one can accept:

    | Member of the limits for proofs | No claim is accepted where it is |
    |---|---|
    | `max_pages` | 0 |
    | `max_memory_section_elements` | 0 |
    | `max_module_bytes` | under 68 |
    | `max_type_section_elements` | under 2 |
    | `max_function_section_elements` | under 2 |
    | `max_export_section_elements` | under 2 |
    | `max_symbol_bytes` | under 13 |
    | `max_type_size` | under 12 |
    | `max_function_params` | under 5 |
    | `max_function_results` | 0 |
    | `max_function_locals` | under 5 |
    | `max_func_local_bytes` | under 32 |
    | `max_code_bytes` | under 4 |
    | `max_nested_structures` | 0 |
    | `max_branch_local_pairs` | 0 |
    | `max_module_branch_local_pairs` | 0 |
    | `max_import_section_elements` | 0, if `setRetval` is the only way to accept |

    THE TABLE WAS COUNTED FROM ADMISSION'S CODE BY A SECOND READER, NOT RUN. Some of
    its figures are higher if `true` has to be set inside `called`. Two of its lines
    were looked at again for this text: `max_function_params`, by reading (admission
    holds the parameters of every type of a module to it, the five of `called` among
    them, whatever the code: `psizam/src/admission/prepass.rs`); and `max_pages`, in
    a run (below).

    WHAT A BLOCK DOES UNDER SUCH LIMITS: A NODE THAT CHECKS REFUSES EVERY TRANSACTION
    WITH A CLAIM, AND A NODE THAT LOADS NO CODE EXECUTES THE BLOCK (where each claim
    names code the chain holds: V1 to V3 are asked by both). What refuses on the node
    that checks is admission, of the module (line 18), or the run. Both read the
    code, so by the list they are (ii) and (iii), the producers' word on a node that
    loads no code. But there is no code that would not be refused: the limits decide,
    a block may write them, and the two kinds of node part on a state that blocks
    made. That is what B2a to B2d were built to close.
    - SEEN IN A RUN FOR ONE OF THE SEVENTEEN: `max_pages` 0, in limits for proofs
      written as a block's write leaves them (the rows `no pages` of 25a). A claim
      whose code declares a page (the stored checker; the least code): refused by
      the node that checks in admission's words, `native WASM exceeds max_pages: 1 is
      more than 0`, and executed by the node that loads no code, with the proofs
      section and without. A claim whose code declares a memory of no page: admitted,
      and refused by its run, `host span is outside linear memory` (a claim is
      accepted by a byte of its code's memory, and there is none); executed by the
      node that loads no code, the same way. A claim that names code the chain does
      not hold: V3's words from all three. THE ROWS PIN THE OPEN STATE AS IT IS: the
      rule that closes it turns them.
    - The other sixteen are by the reading alone.

    THE STACK'S PART IS CLOSED: B2d, and the floor wherever limits come into a state
    ("B2a to B2d", above). THE REST IS OPEN. It is to be closed by ONE RULE, when the
    branches of this work are joined, and not by seventeen figures: the limits for
    proofs are held, where a row of them is written and wherever else limits come
    into a state, and in `before_runs`, TO ADMIT THE LEAST MODULE, a constant module
    of the rule (the two exports the node requires, one page, accepting), BY
    ADMISSION'S OWN ACCOUNTING. Every floor then follows from admission, and none is
    a number of its own. NOT BUILT. Until it is, limits for proofs with one of these
    values part the nodes that check from the nodes that load no code, and no node
    refuses the write of them.
- **One reader for the check's own reads: the checked one, on every kind of node. A
  second line: a peer's block is refused before it, where the block is read** (BUILT in
  the Rust node: `block_context::read_transaction`). The serialization library has two readers
  of a packed value. The CHECKED one holds the bytes to their structure and to
  everything the type DECLARES: a cap on the encoded size, a bound on a member's
  length, an order, an invariant (`from_pssz`). The TRUSTED one holds them to their
  structure only (`try_from_pssz_trusted`); it is for bytes a program wrote itself.
  The check reads a transaction with the checked reader where `before_runs` begins (no
  door reads one before it), on a node that checks and on one that runs no code of a
  claim alike. A transaction whose bytes that reader refuses, AND WHICH REACHES THE CHECK,
  is refused by every kind of node, at the same place, as `invalid transaction:` and the
  reader's words. (One in a peer's block does not reach it: the block's own reader refuses
  the block first, on both kinds, in other words. The first sub-point says which
  transactions do.) It is also
  the reader the library makes the action for a claim's code with (`make_verify_of`),
  which therefore can never refuse: the bytes are ones that reader took, and the count
  of proofs against claims was asked (B0a). The node keeps the branch for its answering
  nothing as what it is, an error that cannot happen.
  - WHAT THIS IS, AND WHAT IT IS NOT: a second line, not a closed gap between nodes. A
    block that comes from a peer is read before the check is entered
    (`ForkDb::insert`, by the exact reader of a block, `exact_pssz`), and that reader
    holds each transaction in the block (`Nested<Transaction>`) to everything
    `Transaction` declares, under the same switch as the checked reader. So a peer's
    block with a transaction the checked reader refuses is refused by BOTH kinds of
    node where the block is read, as `block:` and the reader's words, whichever reader
    the check uses. What the one reader does is make the check's own reads agree with
    each other and with the library's, for a transaction that reaches the check by any
    way other than a peer's block: a block handed to the node as a value
    (`ForkDb::insert_block`, which packs the block and reads nothing back), a
    producer's own queue, the tester. On a network the block's reader refuses first.
  - Why it is built all the same. As first built the check read with the trusted
    reader, and only `make_verify_of`, which a node that runs no code never reaches,
    with the checked one. `Transaction` and what it holds (`Tapos`, `Action`, `Claim`,
    the numbers of accounts and methods, the bytes) declare nothing today, so the two
    readers took the same bytes and nothing was judged differently. With a bound
    declared there they part, for a transaction that did not come through the block's
    reader: a node that checks refuses in the library, before any run and in B0a's
    words, what a node that runs none takes. SHOWN ONCE, by a bound of one claim
    planted on `Transaction` and taken out again, with the block GIVEN AS A VALUE (the
    test's `Chain::apply`, not a peer's bytes): a block of one transaction with two
    claims within their budget was executed by the node that runs none, with the
    proofs section and without, and refused by the node that checks (`proofs and
    claims must have same size`); with the one reader, refused by all three as
    `invalid transaction: pssz: BoundedList overflow`. That run is kept nowhere in the
    tree: neither the planted bound nor the test's fast write of the transaction was
    committed.
  - No test holds this on the tree as it is, and none honest can: what tells the two
    readers apart is a declaration, and there is none. A declaration added to one of
    those types is a change of consensus; the block above is the case to try it with
    (the row `two claims within their budget` of 25a, written by the fast write).
  - Where the trusted reader still reads a transaction, and decides nothing the check
    decides: in the block's execution of it, after the check, on bytes the checked
    reader took (the value is the same: the flags, the budget and the number of claims
    for G6, the form of the node's own transaction at the start of a block, the
    genesis transaction); and in `BlockContext::signed_hash_of`, which reads the block
    a transaction names for the tests and is called by no path of the node. (The count
    of proofs against claims that a producer's queue and the tester make at their own
    doors, before they enter the check, read with the trusted reader until the reading
    after: they read with the checked one now.)
- **What a check costs a node: at most the budget, on every path a transaction takes**
  (BUILT in the Rust node;
  `the_work_for_a_transactions_proofs_is_within_the_budget_it_states`, and for a node's
  own pre-check `a_pushed_transactions_pre_check_is_held_to_the_budget_it_states`). THE
  WORK A NODE DOES FOR THE PROOFS OF ONE TRANSACTION IS BOUNDED BY THE BUDGET THE
  TRANSACTION STATES. The node asks B3 and B4 claim by claim, in the order of the claims:
  a run is given WHAT THE RUNS BEFORE IT LEFT OF `R`, and one unit more; the first run
  that cannot end in that ends the check, the transaction is refused, and the claims
  after it are not run. So the runs of one check use at most `R + 1` units, whatever the
  number of claims: under the default pair at most 2^32, which is a tenth to a fifth of
  a second of one core on the first host and 0.12 to 0.34 s on the second (4.1, "The
  numbers", 3). A refused transaction is still billed nothing; what it can cost a node
  is what it stated, and no more.
  - The paths: a block that is applied, a producer's queue, the door of a chain's first
    block (4.6), the tester, the replay tool, and a node's own pre-check of a
    transaction it is pushed (4.5). All six ask the one function.
  - A NODE'S OWN PRE-CHECK OF A PUSHED TRANSACTION WAS THE ONE PATH THE BOUND DID NOT
    REACH, AND IT REACHES IT NOW. Before, the node-local services queued one run for
    each claim, and each claim was run by itself: bounded by the chain's limit for one
    run (the larger `limit` of the record's two pairs) and by the time limit of its
    row. Nothing added the runs of one transaction up, so a transaction of many claims
    could cost the node that took it in up to the number of its claims times that
    limit, before a producer's queue refused it within its budget; and the claims after
    one that failed were run all the same where a worker had them already. Now the
    services hand the node the TRANSACTION: `x-run` writes one row for it, in the mode
    `verifyTransaction`, that holds it as it was pushed, and the node makes the check
    of this section for it on a worker of its run queue
    (`run_queue::check_transaction`, `BlockContext::pre_check_proofs`, which is the
    function of a block's check and no second one). So a transaction with more claims
    than the gas it states pays setups for is refused with nothing run (B2); the claims
    are run in their order and none after one that failed; and the runs together use
    `R + 1` units at the most. The service counts no claim and adds up no run, so it
    has no rule of its own that could differ from the node's. THIS DECIDES NO BLOCK: it
    is what a node does at its own door, for a transaction nobody has paid for yet, and
    a transaction it refuses there is one a block's check refuses too, in the same
    words.
  - WHAT IS LEFT OF THE OLD PATH. The node still runs a row in the mode `verify` (one
    claim's action by itself, counted as 4.5 has it: `count_pre_check`) if one is
    written. No service writes one: `x-run` posts the transaction's row and refuses
    the mode in `post` and `postFor`. The tests of 4.5 make their pre-checks by such a
    row, and the tester's and the replay tool's own run of one claim's action is
    counted the same way. Taking the row out of the node, and moving those tests to the
    transaction's row, is a piece of work of its own: not built in this step. The node
    program written in C++ does not know the transaction's row
    (`doc/consensus/cpp-follows.md`).
  - Before this was written every run was given `R` anew and the sum was looked at after
    the last. A transaction of `n` claims, each within `R` and together over it, made a
    node run up to `n * R` and was then refused and billed nothing; `n` is at most `gas
    / setup`. At the default pair that is 2,147 claims and about 4.6 * 10^12 units,
    some 1,073 times the limit: minutes of one core (found by the second reading).
- **The verdict is the rule; the order of the runs and the text of a refusal are not.**
  Asking claim by claim with what is left reaches the verdict of running every claim
  under `R` and adding up afterwards: the runs so far are over `R` exactly where a run
  cannot end in what the runs before it left. What a run uses does not hang on what it
  is given, as long as it ends: code cannot read its gas. So a node may as well run the
  claims in another order, or side by side each under `R`, and add up: it accepts and
  refuses the same transactions, and gives up the bound above. A transaction that is
  refused may be refused for more than one reason, and nodes that look in different
  orders meet different ones first: WHICH TEXT A NODE REFUSES WITH IS ITS OWN (4.4: the
  text of a refusal is not consensus).
- The Rust node's texts and traces. A run that had the whole of `R` and is over it: `a
  run is over the budget`. A run that is over what the runs before it left: `the runs
  together are over the budget`, whether or not it would be over `R` by itself too (it
  is not run on to find out; the library's `claim_gas::settle`, which is handed what
  every run used, says `a run is over the budget` there). A claim its code refuses
  within what is left: that claim's refusal. The traces are of the claims whose code was
  run, in their order; a refusal that is no run's (B0 to B2d, a claim a remembered run is
  over for) is a trace of its own with the text and no action.

**A node that runs no code of a claim** (BUILT in the Rust node: `check_before_runs`,
`ProofsOf::NotRun`;
`a_node_that_runs_no_code_of_a_claim_holds_a_block_to_the_rules_that_need_no_run`,
`every_block_a_node_is_given_is_held_to_the_rules_that_need_no_run`). A node may be
started to take the producers' word for the proofs of the transactions in the blocks it
receives (`block-sections.md`, section 5). THE RULE IS BY WHAT SUCH A NODE READS. IT
LOADS NO CODE OF A CLAIM AND RUNS NONE, AND IT ASKS EVERY RULE THAT READS ONLY THE
TRANSACTION AND THE CHAIN'S ROWS, of every transaction of every block it EXECUTES. (A
node that joins from state deltas or from a snapshot runs no transaction of the blocks
behind the state it starts from, and asks this of them as little as it asks anything
else of them.) Those rules read no proof and no byte of a claim's code:

- B1, or B0, B2 and B2a to B2d, with the table's texts, by the same function a node
  that checks asks them with (`before_runs`). (B2a to B2d read the chain's limits for
  proofs and constants of the node: a row, and no code);
- B0a, where the block came with its proofs section: by that same function and in the
  table's order, after B0 (`check_before_runs`, which is given how many proofs the
  transaction came with). The door of a block asks nothing of a transaction itself
  (above, "One place decides the order of these checks and their words"). So a
  transaction of such a block that has a claim and no proof, or a proof and no claim, is
  refused with B0's text where the block it names is not held and with B0a's otherwise,
  by both kinds of node. Without the section there is nothing to count: B0a is not
  asked, and a transaction with no claim is taken for one with no proof (B1);
- V1 to V3 of each claim (3.2), in the order of the claims, after B2d: by the function
  the full check asks them with where it comes to a claim, before it counts or loads
  the code. They read the rows that say what an id is bound to and that a module of
  that hash is stored, not the module;
- of G6 (4.2) the two refusals that need no run: a transaction with no claim changes
  no pair, and the budget covers the setups under the pair written. They are asked at
  the put, as on every node, by the library's function (`claim_gas::changed_by`), with
  runs that used nothing.

WHAT IT DOES NOT ASK is what loading a claim's code says and what a run of it says. For
both it takes the producers' word:

- what LOADING says, with nothing of the code run (`ExecutionContext::new`):
  - V4: the stored bytes are inflated and admitted, under the limits for proofs and by
    the rules of code version 0. A module those limits do not admit is refused there,
    and so is one with a tail call in it, which a row of code version 2 may hold (3.2);
  - the first draw of pages: the pages a code's memory is made with are drawn from the
    run before the instance is made (4.1, "Memory"), so a claim whose code is made with
    more pages than its budget leaves is over its budget with nothing of it run;
- what a RUN says: whether the code accepts (V5), B3, B4, and the two refusals of G6
  that are asked with what the runs left: a run over the budget under the pair
  written, and the runs together over it.

(This text said that such a node "skips the runs, and nothing else", and counted V4
among what only a run can say. That said too much: the two things loading says need no
run, but they need the code LOADED, and such a node loads none. Found by the reading
after. It then counted a third thing among what loading says, the stack setting of the
limits for proofs, because the node looked at it where a code is loaded. That one reads
a row and no code: it is B2a, asked by every kind. Found by the reading after that.
Three more of the same kind were on the path that loads and enters a code, and are B2b,
B2c and B2d: "What a node that checks can refuse before a claim's code runs", above,
lists that path whole.)

- Such a node also takes a block that comes WITHOUT its proofs section. It then has the
  claims and nothing to count against them: a transaction with no claim is taken as one
  with no proof (B1), and of a transaction with claims B0, B2, B2a to B2d and V1 to V3
  are asked and B0a is not.
- So, given the same block with its proofs section, THE TWO KINDS OF NODE DIFFER IN
  WHAT LOADING A CLAIM'S CODE SAYS AND IN WHAT A RUN OF IT SAYS: a claim whose code is
  not admitted, or is made with more pages than its budget leaves, or does not accept;
  a run over `R`, a sum over `R`, a put that G6 refuses for what the runs used. Every
  rule of the check that reads only the transaction and the chain's rows is asked by
  both: the list above ("What a node that checks can refuse before a claim's code
  runs") has every refusal of the checking node's path with what it reads, and each one
  marked (i) there is B2a, B2b, B2c, B2d, the read of the limits, or V1 to V3. (B2a to
  B2d were left out, one after the other, and are asked.) THAT DOES NOT COVER EVERY
  STATE ON WHICH THE LIMITS ALONE DECIDE: under limits for proofs with one of seventeen
  values a block may write, a node that checks refuses every claim, by a refusal that
  reads the code, and this node asks nothing. OPEN ("Limits a block may write under
  which no claim is accepted", above). (A block without its proofs
  section a node that checks does not take at all.)
  NO BLOCK THAT A NODE THAT CHECKS APPLIES IS REFUSED BY THIS ONE: each of its
  questions is one the checking node asks of the same transaction on the same state,
  the state at the start of the block for the check and the state of the put for G6,
  by the same function.
- THE DIFFERENCE IS DECLARED, AND A TEST HOLDS BOTH SIDES OF IT (4.8, 25a). A block
  whose claim's id is bound to bytes with a tail call in them, stored under code
  version 2, a block whose claim's id is bound to bytes with an operator of floats in
  them (line 18a of the list), and a block whose claim's code is made with more pages
  than its budget leaves, are REFUSED by a node that checks, with nothing of the code
  run, and EXECUTED by this node, with the section and without. So is a block with a
  claim on a chain
  whose limits for proofs hold the stack of the entry and no more, where the claim's
  code has a function that costs more (line 26b of the list). And so, as things are,
  is a block with a claim on a chain whose limits for proofs give a memory no page,
  whatever the claim's code is: the one of the open values that is pinned in a run
  (the rows `no pages`). A change that made
  such a node load a claim's code, or a checking node stop refusing there, fails that
  test.
- A block that both refuse may be refused in different WORDS. A node that checks stops
  at the first run that refuses; this node, which makes no run, goes on to what comes
  after it. So a transaction whose first claim never ends and whose second names no
  code is refused as `a run is over the budget` by the one and as `a transaction's
  claim names no code` by the other; likewise a block where a run refuses in one
  transaction and a later one breaks B1 (4.4: the text of a refusal is not consensus).
- Before this was written the Rust node asked nothing but B0a there: a block whose
  transaction states a budget with no claim, has a claim and states the budget 0, or
  has a claim and names a block that is not held was applied by such a node and refused
  by every other (found by the second reading). And as first written it asked B1, B0,
  B0a and B2 only: a block whose transaction's claim names no code, or code the chain
  does not hold, or whose transaction changes the pair with no claim or with a budget
  that does not cover its setups under the pair written, was applied by such a node and
  refused by every other (found by the reading after).

**A service's question: the same count, the budget of one claim** (BUILT in the Rust
node: `exec_verify_call`; `the_code_a_service_asks_is_held_to_the_budget_of_one_claim`).
The code a service asks by `call` with the flag value 3 (3.5) is verify code named by its
id, and ITS RUN COSTS WHAT THE RUN OF A CLAIM COSTS: the same engines and table, the
node's calls, `setup` for each code it calls, the page for each instance of the check
(the asked code's among them), in the order of calls of 4.4. One rule for what a
checker's run costs, whoever asked.

What it is held to. A service's question has no budget of its own: the transaction that
asks stated a budget for its claims, and a node's own run states none. So the asked code
is given THE MOST THAT ONE CLAIM OF ANY TRANSACTION CAN BE GIVEN: `limit - setup` under
the pair in force (`in_force` with no block, for the call names none), which is `R` of a
transaction of one claim that states the whole limit. Code that answers a claim within a
budget answers a service too, and no question runs longer than a claim can.

- The pair is read from the state as it is at the call, as the limits for proofs are
  (3.5), not from the start of the block.
- Each such call has that much, whatever the calls before it used. What bounds how many
  a run makes is what bounded it before: the asker's time (3.5, "What it costs").
- OVER, the run ends with the node's refusal `a run is over the budget`, whatever else
  the code did (returned `true`, aborted). It is one of the things the node refuses
  inside the call (3.5): it ENDS THE RUN OF THE SERVICE THAT ASKED and is no answer to
  it. Code that never ends therefore ends its asker's transaction, at a cost the chain's
  `limit` bounds.
- A `setup` above the `limit` (a pair under which nothing with a claim passes) refuses
  every question with `the budget is under the setup of its claims`, the same way.
- The stated gas of 4.7 is that of a transaction's claims. Nothing is added to it for a
  question: the asker pays for it in time, as before.

### 4.4 The limit of one run, held exactly (BUILT in the Rust node)

`used` is what a run counted by 4.1, from its entry to its end, with the `setup` of each
code it called (its own `setup` not) and the page of every 64 KiB of every instance the
check made, its own among them. A run is over where `used > R`.

The engine does not stop at the operator that passes a limit: it looks at the gas left
where a function begins, at the head of each turn of a loop and after a bulk operator
(a fill, a copy or an init, of memory or of a table, whose size is not a constant of at
most 128; not a grow, which costs nothing by its size), and stops a run that has by then
used AS MUCH AS it was given, or more. So a run given `R` could end having used a few units
more (`limits` of `vectors/claim-gas-unit.json`: a module for each of the three places,
with what a call does for each amount of gas around what it uses). The node therefore
gives a run ONE UNIT MORE THAN IT IS HELD TO (no more where that does not fit 64 bits)
and counts it over where

- the engine stopped it for gas, or
- a charge of the node (4.1: a call's 500, its bytes, a callee's `setup`, the pages of
  an instance) was more than it had left, or
- it ended, in whatever way, with nothing left.

Each of the three is so exactly when the run used more than it is held to, wherever the
engine looks, and a run that ends with something left has used exactly what it was given
less what is left. What a run is held to is `R` where it has the whole of it; the Rust
node holds a run to what the runs before it left of `R` (4.3, "What a check costs a
node"), and `R` in the rest of this section stands for that. A run that is over is
refused for the budget (`a run is over the budget`, or `the runs together are over the
budget` where runs before it used some of `R`), whatever else it did: returned `true`,
returned anything else, aborted.

A RUN THAT GOES OVER `R` AND THEN FAILS BY A TRAP (an out-of-bounds access, a division by
zero, ...) before the engine has looked again is refused with the trap's text, not with
the budget's. The engine writes its count down where a stretch of straight code ends (a
branch, an `if`, a `loop`, a call, a `return`, `unreachable`, an `end`), not at each
operator, so an operator that traps leaves its stretch uncounted. REFUSED EITHER WAY, AND
THE TEXT OF A REFUSAL IS NOT CONSENSUS. Nothing else hangs on it: a trap ends the whole
check, also a trap in code the checker called (3.2: only a code's own abort is given to
its caller), so no run goes on with a count that a trap left short. An abort is a call to
the node, where the count is exact: an abort after `R` is passed is
`a run is over the budget`.

**The order of calls. DECIDED** (BUILT in the Rust node for every run that is counted:
`ExecutionContext::run` and `call_impl`; `what_a_claims_code_runs_while_it_starts_is_counted`
and `what_a_callee_runs_is_counted_in_the_callers_run` of `tests/native_functions.rs`, and
the unit's vectors, which are run in this order). NOTHING A CLAIM'S CODE CAN MAKE LONG RUNS
BEFORE THE RUN HAS ITS GAS. For each code a check enters, the claim's own and each code it
calls, the first time the check enters it:

1. The code is found and admitted (3.2: V1 to V4; for a called code V2 to V4). For a
   called code `setup` is drawn from the run here, after it is found and before it is
   loaded; then, for every code, the pages its memory is made with (4.1, "Memory"). A run
   that cannot pay either is over, and no instance is made for it.
2. THE INSTANCE IS MADE: its memory, its tables, its globals with their initialisers, its
   active data segments and its active table segments. NOTHING OF THE MODULE RUNS in this
   step: the function a start section names is held back. Nothing of this step is counted;
   an engine that counts something while it does it has that count thrown away.
3. THE INSTANCE IS GIVEN THE GAS: for the claim's own code one unit more than its run is
   held to (above); for a called code what its caller has left at the `call`.
4. The function the module's start section names runs, if the module has a start section.
5. The module's export `start` is entered with the number the code was entered under (its
   id), if the module has that export.
6. Where the action has arguments, the module's export `psibase_alloc` is entered with
   their size, and the node writes them at the address it returns.
7. `called` is entered.

Steps 4 to 7 run on the one gas of step 3, each function the node enters at the 1 of a
function that begins (4.1). A failure in any of them, for gas too, is the failure of the
run. A later entry of an instance the check already has (a second call to a code, a code
that calls its own id or is called back) is steps 6 and 7 alone, on what the run has left.
When an entry of any code of the check ends, in whatever way, the pages its memory grew
by in that entry and that were not drawn at a call to the node before are drawn from
what is left (4.1, "Memory"), and what is then left goes back to its caller: one count
for the whole check, and a callee that never ends stops the whole run with nothing left.

Steps 1 and 2 are the node's and the engine's own work. A module cannot make them long:
they are bounded by the module's size and by the limits for proofs, and they are what
`setup` stands for (4.1, "The numbers", 2: the largest instance the limits allow is
measured there. Made and never written it is within `setup`; memory that a run WRITES is
not, and is paid by the page: 4.1, "Memory").

**An instance has no gas until step 3** (BUILT). On the engines that count a claim's gas
the instance step 2 makes HAS NONE: what the engine was given to make it is taken away
again, and a run that states no amount is not run on what an engine or an earlier run left
in a store. Such a run ends before its first operator, in the function of a start section
too, on a new instance and on one that ran before alike. So step 3 cannot be left out
unseen: a path that forgets it runs nothing, where before it ran without a limit (an
instance of these engines was made holding the largest amount there is, and kept it unless
the node set another; found by the second reading). The engines of the index threads are
as they were.

**A start section runs, and is counted. DECIDED** (the simpler of two: the other was to
refuse code that has a start section where it is entered for a claim). It is step 4, and
nothing else is said of it: no refusal with a text of its own, no rule for telling code
"entered for a claim" from the same code entered as a service's, and one order for every
module. The count of a start section's function is of its operators, like any function's,
and so the same on every host: the bytes of a segment and the initialiser of a global are
step 2's and in no count. What it asks of an implementation: the engine must be able to
make an instance WITHOUT running the function its start section names, so that the gas
can be given in between. (An engine that can only run it while it makes the instance
would run it uncounted, which is the hole this order closes.) The vectors: `a start
section: its function runs first, on the call's gas`, `a start section, then the export
start` (the count tells the order), `what a start section's function uses is the call's`
(`limits`), and `a start section whose function loops for ever` (`no_end`).

What the Rust node did before this order was written down. On the one path that counted
(the measurement) a claim's own code was entered in this order. The harness of the unit's
vectors was not: it ran the start section's function before it gave the gas, and no
vector had one (found by the second reading). And the gas did not go with a call: a
called code was given the whole amount again, and what it used was lost when its caller
ended, so a run could have used any multiple of its limit through the codes it called
(this section had the rule, and nothing built it). Both are mended with this text.

Gas is carried from code to code: when verify code calls other code the callee goes on
with what the caller has left, and the caller with what the callee left, whether the
callee is another instance or the caller's own (a code that calls its own id, or is
called back).

### 4.5 A node's own shortcut under the budget (BUILT in the Rust node)

3.2's token stands for a run only where everything the outcome hangs on is the same.
With a budget the outcome hangs on what the run USED. So:

- A NODE'S PRE-CHECK OF A TRANSACTION IT IS PUSHED IS THE CHECK OF 4.3, MADE ON THE
  HEAD, UNDER THE BUDGET THE TRANSACTION STATES (`RunMode::verifyTransaction`;
  `run_queue::check_transaction`, `BlockContext::pre_check_proofs`;
  `a_pushed_transactions_pre_check_is_held_to_the_budget_it_states`). The row of the
  run queue holds the transaction as it was pushed (its action is not run: the action's
  data is the packed signed transaction, and `x-run::verify` writes the row). A worker
  reads it with the checked reader and asks what a block's check asks, by the same
  function: everything asked before any run (B0, B0a, B2, B2a to B2d), then the claims
  in their order, each run given what the runs before it left of `R` and one unit
  more, with the node's draws for a called code and for a page under the pair the
  transaction is held to. The first claim that fails ends the check. The words of a
  refusal are the check's, and the row's continuation is handed them in the trace, so
  a waiting sender is told `the budget is under the setup of its claims`, `a run is
  over the budget`, `the runs together are over the budget`, or what a claim's code
  refused with.
  - Each run that accepted is remembered under its token as below, and the token is
    the bytes it has always been (made over the claim's action in the run mode
    `verify`). THE TOKEN THE CONTINUATION IS HANDED IS THE TOKENS OF THE CLAIMS' RUNS,
    32 bytes each in the order of the claims; no byte where the transaction was
    refused. The service keeps it as it came and answers the node's
    `preverifyTransaction` with it, one entry for the transaction; the node reads each
    claim's token out of the entry (`BlockContext::call_preverify`: an entry is the
    tokens of the claims it holds, the entries follow each other, and one that is none
    or is no whole number of tokens stands for one claim with no token).
  - The row's time limit (a producer's proof timeout where it has one) is of each
    claim's run, as it was of each when a claim was a row of its own. It is the node's
    own and decides no block.
  - A RULE OF A NODE'S OWN DOOR. It decides what this node queues and sends on, and no
    block: a transaction it refuses is refused by every block's check in the same
    words, and one it accepts is checked again where it goes into a block (by its
    tokens or by its runs). A node with no local services makes no pre-check, and the
    node program written in C++ does not know the row (`doc/consensus/cpp-follows.md`);
    both take the same blocks.
- A posted verify run of ONE claim (a row in the mode `verify`) IS COUNTED like any run
  of a claim's code (`count_pre_check`): the same engines, the same table, the node's
  calls. NO SERVICE POSTS ONE ANY MORE (`x-run` refuses the mode, and posts the row
  above for a transaction's claims); the node runs one that is written, the tests of
  this section make their pre-checks by it, and the tester and the replay tool count
  their own run of one claim's action the same way. It has the
  claim's action in hand and no transaction, so no budget and no pair. It is given the
  larger `limit` of the record's two pairs, as a bound of its own: no transaction can
  give one run more. The node draws nothing from it for a code it calls or for a page,
  whose price hangs on the pair, and keeps how many codes it called and how many pages
  its instances held, its own and those of the codes it called; and, where a called code
  is entered the first time, the code's id with the hash the id named
  (`ExecutionContext::new`, into `claim_called_codes`). A pre-check that ends with
  nothing left is refused with `a run is over the budget`, and its token stands for a
  run that failed. Its time limit stays: it is the node's own and decides no block.
  SUCH A RUN IS HELD TO NO TRANSACTION'S BUDGET, having none: it is bounded by that
  limit and that time. Taking the row out of the node is not built (4.3, "What is left
  of the old path").
- THE TOKEN IS 32 BYTES, AS IT WAS: the hash of the outcome, the run mode, the action
  and a context, which is itself a hash of what the run hangs on in the chain's state
  (`run_queue::run_action`, which asks the run whether it made a call:
  `verify_made_call`, set where the node's `call` is entered, before the node looks at
  the call; what ends the run earlier leaves no run to remember: the charge for entering
  the function, the charge for the copy of the arguments, and the read of them):

  ```
  a run that made no call          sha256 of ( codeHash, limits, false )           the bytes it was
  a run that made a call
    and accepted                   sha256 of { codeHash, limits, depthLimit,
                                               called: (id, hash) (id, hash) ... }
  a run that made a call
    and did not accept             sha256 of ( codeHash, limits, true )            the bytes it was
  ```

  `codeHash`: the hash the claim's id is bound to. `limits`: the hash of the row of the
  limits for proofs as it is stored, or of none. `depthLimit`: the chain's limit of open
  calls, 4 bytes. `called`: every code the run entered besides the claim's own, each
  once, as its id (8 bytes) and the hash it was loaded by (32 bytes), in the order of
  the ids' bytes; none for a run that called only its own id (3.2). The first and third
  are `BlockContext::claim_run_context`, the second `claim_memory::calling_context`
  (packed as the serialization packs a record of those four members). The two forms
  cannot be equal for any values: one is the hash of 65 bytes and the other of more.
- WHAT THE RUN LEFT THE NODE REMEMBERS BESIDE THE TOKEN, in the process that made the run
  and nowhere else, for a run that accepted (`claim_memory`: from the token to these):
  - what it used: what it counted, how many codes it called, how many pages its
    instances held;
  - whether it made a call;
  - the id of each code it called, with the hash the id named.

  IT IS BOUNDED TWICE: 65,536 runs, as before, and 8 MiB, a run counted as 56 bytes and
  40 more for each code it called (`MAX_RUNS`, `MAX_BYTES`, `bytes_of`). One run more
  than either and the memory starts over with that run. STARTING OVER IS ALL OR
  NOTHING: whoever can have this node pre-check claims that accept (65,536 of them, or
  about 3,256 of the largest) has it drop every run it remembers, and each claim whose
  run was dropped then costs the node the one run a node that made no pre-check makes
  where the transaction is checked; no verdict changes. The second bound is there
  because runs are no longer of one size: a check enters at most 64 codes ("The count",
  3.2), so a run can name 63 others, and 65,536 such runs would be 169 MB. Under the
  bound in bytes 3,256 of the largest are kept; runs that called nothing fill the count
  first, as before.
- A check that is handed a token makes V1 to V3 as before. Then
  (`BlockContext::remembered_run`):
  1. The process remembers no run under the token: the claim is RUN.
  2. The remembered run made a call: each id it called is looked up on the state the
     check is made on, by the lookup a run makes for a code it enters
     (`claim_memory::held_copy`, which is `execution_context::code_of_id`). An id that
     is not held there, or names another hash there: the claim is RUN.
  3. What the token must equal is made from this state: the hash the claim's id is bound
     to here, this state's limits for proofs, and for a run that made a call this
     state's limit of open calls and the hashes step 2 read. Not equal to the token
     handed: the claim is RUN.
  4. Equal: the remembered run is TAKEN. The claim is held to what the runs before it
     left of `R` by what the remembered run used under the pair the transaction is held
     to (`counted + called * setup + pages * PAGE`; over: refused as a run made here
     would be, 4.3), and what it used is taken from what is left for the claims after it
     and goes into what G6 is asked with (4.2), exactly as if the run had been made
     here. It costs the check no run: for each called code a lookup of two rows, of
     which there are 63 at the most, one read of the chain's settings, and two hashes as
     before.

  THE LOOKUP OF STEP 2 IS WHAT THE VERDICT HANGS ON. It may not be left out, nor
  answered by the binding of the id alone, nor by the hash the memory holds. A called
  code whose last copy is gone keeps its binding (3.2, "HELD IS ASKED, NOT BOUND"), and
  the hash the memory holds is the hash it had: made from either, the token of step 3
  is the token handed, the run would be taken, and the node would accept a claim that a
  node which runs it refuses, because the code it calls is not held. Only the
  COMPARISON in step 2 (the hash found against the hash remembered) decides nothing,
  since step 3 would find a differing hash: it makes a context that differs.
- A token whose run the process does not remember (the node was started again, the
  memory started over) stands for nothing, and the claim is run. So does the token of a
  pre-check that did not accept: nothing is remembered of it.

Why the node remembers the run and the token does not carry it (this section had the
token as the hash followed by `used` as 8 bytes, the hash made over that too): what a run
used is no longer one number that is the same under every pair. It is a count, a number
of called codes and a number of pages, and the last two are priced by the pair the
transaction is held to, which a pre-check does not know. A token never leaves the node
that made it, so a form for it buys nothing; the memory has nothing to parse and nothing
a service that hands tokens on could change.

Why a remembered run may be taken for a run made here. What a run that made no call
counted, and the pages it held, hang on the code, the arguments and the limits for
proofs, which its token names. A run that made a call reads, besides those, the code of
each id it calls (by the lookup of step 2, on the state it runs on) and the limit of
open calls, and nothing else; its token names each of them. So where the token made
from this state is the token handed, a run made here would enter the same codes in the
same order, count the same, hold the same pages and end the same. A node with a token
and a node without reach the same verdict, with the same text and the same runs' use
(`a_claim_taken_by_a_token_is_held_to_its_budget_by_what_its_run_used`, and for runs
that made a call the tests of `nested_check_reuse`: 3.2, "The shortcut for a run that
made a call"). That a pre-check keeps for such a run what a run at a block leaves, to
the unit, is a test of its own there
(`what_a_pre_check_remembers_of_a_run_is_what_a_run_at_a_block_leaves`).

A token is the node's own matter (3.2): its form is no rule between nodes. `RTransact`
hands tokens on as bytes, and they are the 32 bytes they were. It keeps a token for as
long as it keeps the transaction, whatever becomes meanwhile of the rows the token was
made over, and hands it back for whichever block the transaction goes into: its own
flush of what it keeps is for a change of a listed verify service and for nothing a
claim's code or the codes it calls hang on. That is harmless only because of step 3,
and is the reason step 3 reads the state of the block every time.

WHAT A NODE COUNTS (the node's own figures; they decide nothing): runs of a claim's code
made as pre-checks, runs made where a transaction is checked for a block, and remembered
runs taken there in place of a run (`count_on_worker` in `run_action`, `count_at_block`
in `run_claim`, `count_taken` in `remembered_run`). Each thread counts its own, with no
counter two threads write on the path of a run; a reader has the sum over every thread,
with what threads that have ended had counted (`claim_memory::counts_summed`). No page
of the node shows them yet.

WHAT IT IS FOR. One packaged checker calls: the relay's
(`packages/user/Relay/verify`), which has a key checker look at each signature of the
other chain, one call for each, all to one other code. In that shape, with the stored
checker of secp256k1 signatures behind a checker written for the test
(`the_relays_shape_is_checked_once_on_a_worker_in_a_block_a_node_makes` and
`..._is_given`, on one x86-64 Linux machine), a claim of 3 signatures counted
39,240,174 units and one of 15 counted 196,047,153 under the weights of 4.1 (17,442,621
and 87,170,565 as the test stood before those weights): a node
that holds no token makes that run where the transaction is checked for a block (0.7 ms
and 3.0 ms there, the modules loaded), and the node that made the pre-check makes none
(0.04 ms for either). THE TWO COUNTS AND THE TIMES WERE MEASURED ONCE AND ARE ASSERTED
NOWHERE: the test prints them. What it asserts is that the node with the token makes no
run, that both nodes leave the same, and that each call is a whole check of a signature
(what one direct check counts, within a twentieth). The relay's own module was not run:
it is not among the stored modules a test of the node can load.

### 4.6 A sign-in, a block, a producer

- **A node applying a block** sets no time limit on a claim's run and needs none: gas
  ends every run, the same on every node. No clock decides whether a block is taken.
  BUILT (`validate_transaction_signatures`;
  `a_node_that_applies_a_block_holds_its_transactions_to_their_budgets`: a block whose
  transaction's claim never ends is refused, wherever in the code it loops). A node that
  was told not to check the proofs of the transactions in the blocks it receives runs no
  code of a claim and loads none, so it asks neither B3 nor B4: it takes the
  producers' word for what loading a claim's code says (V4, the pages the code is made
  with) and for what a run of it says.
  What reads only the transaction and the chain's rows (B1, B0, B0a, B2, B2a to B2d, V1
  to V3 of each claim, and of G6 what is asked without the runs) it asks of every block it
  executes, as every node does (4.3, "A node that runs no code of a claim").
- **A producer** taking a transaction from its queue makes the same check. Its own time
  limit for proofs (`proof-timeout-ms`), where it has set one, stays: by it a producer
  declines a transaction it could have taken, which is no rule of the chain. BUILT
  (`ForkDb::push_transaction`). A producer's OWN claim, a listed verify service run by
  its account, is not counted (4.1).
- **The node that makes a chain's first block** takes its transactions by a door of its
  own (`push_boot`), which refuses a transaction that comes with a proof: proofs are
  checked on the state the block starts from, and that state is empty. It makes the
  same check there as every other door (BUILT in the Rust node;
  `a_boot_transaction_with_no_claim_states_the_budget_0`): with no proof no code is run,
  a transaction with no claim states the budget 0 (B1), and one with a claim is refused
  (B0: the empty state holds no block to name). Before this the door asked for no proof
  and nothing else, and a boot transaction that stated a budget made a first block that
  every RUST node executing it refused by B1 (found by the second reading; seen failing
  so: the boot taken and the block made). That is said of the Rust node only. The
  native node program written in C++ asks one thing of every transaction of a block it
  applies, that it has as many proofs as claims, and runs a check only where there are
  proofs; of the budget a transaction with no proof states it asks nothing, so it takes
  such a first block: what it lacks is not this door but the checks of 4.3 themselves,
  which are not built there (4.9).
- **A sign-in** names no block and is never in one: its hash is signed over 32 zero
  bytes (`claims.md`, section 3), nobody is billed, and NO RULE BETWEEN NODES HOLDS IT.
  What holds it is the door of the node that checks it, a node-local service
  (`RTransact`, 3.5), and the pair is the one `signingHead` answers on that node at
  that moment: the pair a signer who asked that node was told (3.5 says why that and
  not the record's current pair). BUILT IN THE DOOR: at most 16 claims, and the setups
  of the claims within the gas the header states under that pair (B2's comparison). NOT
  BUILT: B3 and B4 for a sign-in; the door works out no limit for a run and sums no
  runs. WHAT THE RUST NODE DOES OF ITS OWN, UNDER ANOTHER PAIR: the door has each
  claim's code asked by its id (`checkerAccepts`, 3.5), and the node counts each such
  run as a service's question (4.3): under the record's CURRENT pair (`in_force` with
  no block; `exec_verify_call`, `rust/node/psinode-native/src/transaction_context.rs`),
  given that pair's limit less one setup, whatever the sign-in stated. THAT IS NOT ALWAYS
  THE PAIR THE DOOR WENT BY, and how often hangs on the build of `Transact` that answers
  `signingHead` (3.5, 4.2). Where the Rust build answers, the two differ between a change
  of the pair and the change being final. Where the C++ build answers, the one in the
  packages, the door goes by the default pair ALWAYS: on a chain booted from the packages
  that wrote another pair the two differ at all times, until that build reads the row
  (4.9). OPEN: nothing is changed for it here. The code of such a run is loaded under the
  limits for proofs like any other, so what refuses on those limits there is what B2a to
  B2d name (4.3); B0 is asked of no sign-in, for it names no block.

### 4.7 Billing: where the stated gas goes (BUILT in the Rust builds; WRITTEN, NOT COMPILED, in the C++ Transact)

SINCE THE TWO CALLS OF THE BILLING INTERFACE (gofractally/psibase#3478;
`rust/psibase/src/services/billing.rs`): the stated gas is the member `claimGas` of the record
of `startTransaction`, read before the transaction's actions run, and the time of the run is
`cpuNs` of the record of `endTransaction`. The billing service of the package set keeps the
gas from the start and bills the two together at the end, by the same arithmetic.
`useCpuSys` and `finishTx`, which the text below names as it was written, are gone: where it
says "the third argument of `useCpuSys`", read `claimGas` of `startTransaction`; where it
says `useCpuSys` fails, read `endTransaction`. Nothing else of this section changed: which
gas, under which pair, at which rate, and the three refusals.

How processor time is billed: the node pushes nothing. `Transact`'s `processTransaction`,
after the actions and the callbacks and only where a billing service is set and authority
is enforced, reads the time (`CpuLimit::getCpuTime`) and calls
`VirtualServer::useCpuSys(sender, nanoseconds, proofGas)`, then `finishTx`. (Not in the one
transaction that names the billing service, of exactly one action
`transact::setBillingService` sent by `transact`: it calls no billing service and reads no
clock, gofractally/psibase#3478. What it states for its claims is billed to nobody.)

THE HAND-OFF IS THE THIRD ARGUMENT OF THAT CALL, a plain 64-bit number: the gas the
transaction STATES for the checks of its claims, in the units a run is counted in. It is
the whole stated amount: not the 16 bits of the header, and not what the runs used. 0 for
a transaction with no claim. A transaction that was refused for its proofs never reaches
`Transact`, so nothing is billed for it.

The argument is not optional. No chain exists, so the interface is written once as it is
meant to stay. A Rust caller through the library's view that does not hand it does not
compile. A C++ caller through the header is stopped by the serialization library's static
check, `psio::method_args_to_pssz: too few arguments passed to the method`: BY READING, in
`cpp/include/psio/pssz.hpp` of the PSIO source the build fetches, which is no file of this
tree; no C++ was compiled where this was written. And the library does not read two packed
arguments as these three (`pssz: required record field missing`, which is what the node's
test below failed with before the service handed three).

THE GAS NEEDS NOTHING OF THE NODE. `Transact` has the transaction (its `claimBudget` and
its `refBlockIndex`), the head's number in the status row and the claim gas record (table
32) in `native`, and computes `gas = claim_gas::gas(in_force(record, named block).limit,
claimBudget)` with the library's functions, the ones the node's check used. The number of
the named block is `named_block(head, refBlockIndex)`, which reads no row: the record of
recent blocks is not read for this (WHICH block it is, by its whole id, is in what the keys
signed, and the node has checked that). `Transact` reads table 32 at the end of the
transaction and the node read it before the transaction ran; the change rule (4.2, G4)
makes the two agree: a transaction of the block that changed the pair names an earlier
block and is held to the previous pair by both (held by the third test of item 2 below:
the transaction that makes the change, and one after it in the same block). For a
transaction with no claim no row is read.

THE PRICE. `VirtualServer` bills the stated gas AS PROCESSOR TIME: `proofGas` times a rate
in picoseconds a unit, rounded UP to a nanosecond, ADDED to `nanoseconds`. The sum is
priced as the transaction's time was before (the CPU row of `RateLimitPricing`: its
billable unit and its price curve), counts as the block's use of CPU, and is the CPU time
the payer's billing event says. There is no event, call or row more than a transaction
with no claim causes: the rate is a field of the CPU pricing row (`proof_ps_per_unit`),
which `useCpuSys` read and wrote already. The arithmetic is ONE function of the library,
`claim_gas::billed_time`: the product in 128 bits, a sum that does not fit 64 bits held at
the largest 64-bit number.

THAT CAP IS THE FUNCTION'S; THE SERVICE BILLS NOTHING AT IT. The service refuses a time
that does not fit a signed 64-bit number of nanoseconds: a sum above 2^63 - 1 ns (some 292
years) makes `useCpuSys` fail, and the transaction with it, at its end, with `Consumed CPU
overflow`. ONLY A CHAIN'S OWN SETTINGS REACH IT: under the default pair the most a
transaction can state is billed as 343,597,384 ns, at the default rate no limit reaches
it, and a limit of 2^64 - 1 does at a rate of 500 ps a unit or more.

TWO MORE REFUSALS OF `useCpuSys` HAVE BOUNDS OF THEIR OWN, and each is met before that one.
`CPU usage overflow`: the price of the sum does not fit 64 bits, the price being the sum in
billable units, rounded up, times the price of a unit now; a sum of any size meets it where
a unit's price is high enough. `CPU usage of the block overflow`: the sum would take the
time billed in its block past 2^64 - 1 ns. The block's time is a sum that never wraps.

NO BILLED QUANTITY OF THE SERVICE WRAPS OR DROPS BITS SILENTLY. The packages' release
build does not check arithmetic, so the rule is in the service's code, line by line: a
sum, a product, a difference or a narrowing of billed quantities either cannot pass its
type, and the line says by what bound, or it fails the transaction in words. No build
profile is changed for it. The words it added, and the words that were there and now have
more cases:

- `CPU usage of the block overflow`, above, and `Net usage of the block overflow`, the same
  for the bandwidth billed in a block (NEW);
- `billed cost overflow`: as before, what a transaction cost a payer in all, or its disk
  cost, does not fit a signed 64-bit number; now also what one payer is charged for
  bandwidth, or for processor time, in one transaction passes 64 bits, or the discount on
  the two does; or what it is charged for disk, summed over the transaction's root
  actions, does; or the price of bytes taken from the disk market does, the curve's price
  and the two surge fees together (the last two were held at the largest 64-bit number);
- `commission overflow`: as before, what a payer owes its inviter passes 64 bits; now also
  a commission that does not fit them before it is added;
- `fees owed overflow`: as before, what the fee receiver is owed passes 64 bits; now also
  what one transaction adds to it, added up in 128 bits and narrowed once, and what a
  transaction's disk movements collect for it (that sum was held at the largest number);
- `fuel overflow`: as before, fuel taken from an escrow passes 64 bits; now also what a
  payer can spend, or the fuel written back at settlement, after a refund;
- `buffer capacity overflow` (NEW): a price so high that what a simple action costs, or a
  buffer capacity counted from it, does not fit 64 bits;
- `disk accounting overflow` and `disk accounting underflow` (NEW): a figure of the disk
  accounts that has no bound of its own would pass 64 bits, or go below zero: the bytes
  reserved, in all and for an account; an account's cost basis and its cost in use, which
  are money (a give-back pays from the basis); the bytes of the pool of freed bytes; an
  account's bytes paid for and the sum of all accounts'; what a transaction's payer is
  told it moved; the count of what is stored when billing starts. Each fails so wherever
  it changes, and a line that cannot fail says by what bound. Most of them were held at
  0 or at the largest number instead. THAT IS FOR WHAT A TRANSACTION ASKS FOR: `buy_disk`,
  `sell_disk`, and the settlement of the bytes its own actions stored or removed. ONE
  MOVEMENT NO TRANSACTION ASKS FOR MAY NOT FAIL, AND IS NOT HELD AT A BOUND EITHER: the
  redemption at the start of every billed transaction, where what the pool has accrued to
  the payer becomes its reserved bytes. It moves the pool's bytes, the payer's bytes paid
  for and the sum of all accounts', the payer's reserved bytes, and its cost basis by
  their share of its cost in use; and where more is still accrued to the payer than it
  has bytes paid for, and no other account has paid for a byte, the excess returns to
  the curve, out of the pool and out of the bytes reserved in all. A failure there, on
  books that disagree, would refuse
  every transaction of every account with a claim, the one that mends the books among
  them. So the service first tests what those lines would check, changing nothing
  (`redemption_moves_exactly`), and WHERE A FIGURE COULD NOT MOVE EXACTLY NOTHING IS
  REDEEMED in that transaction: nothing of the books is written, the claim stays, and the
  transaction goes on. The return of an excess claim to the curve is held back the same
  way where a settlement reaches it (after the account's bytes paid for changed): the pool
  or the bytes reserved in all do not hold the excess, nothing of it moves, and the rest
  of the settlement is done. A MOVEMENT HELD BACK IS NOT SILENT. The first one is kept,
  the account and the block, in one row of the service's own (`HeldRedemption`, its table
  14), written by the first and by no later one, and the service's query answers it
  (`heldRedemption`; nothing while none was held back). No action removes the row. A
  transaction whose redemption is made reads and writes nothing for it. BY READING, no
  sequence of actions makes the books disagree; the tests make them disagree by writing
  the pool's figures in the chain's state directly (`service/src/tests/redeem_held.rs`:
  a billed transaction of the account goes through, its claim and the books are what
  they were, the row is there and the query answers it, a second held redemption writes
  nothing more; and once the books are set right the claim is redeemed). In the test of
  the excess claim the row is the start's, written before the settlement held the excess
  back: NO TEST HOLDS THE WRITE OF THE ROW AT A SETTLEMENT. By reading, that write is
  the first only for an account row with a claim and no bytes paid for, which the
  service leaves only after a hold.
  STILL HELD AT A BOUND, each saying so where it is:
  the surge measure and an account's average of bytes taken (measures and no money;
  the first is what moves the surge multiplier at a block's start, and at the cap of the
  second an account pays the most surge there is); the bytes accrued to an account from
  the pool (no more is ever redeemed than its bytes paid for); a transaction's storage in
  all and the count of unpaid bytes (figures to show, and the count runs wherever the
  figures of a block's start are made); and the two surge fees where they are worked out
  (no fee so held is charged: its total fails);
- `Billable unit must be greater than 0` (NEW): `cpu_min_unit` and `net_min_unit`, which
  the service's own account sends as it sends its other prices, refuse 0. Use is divided
  by the unit. Before the refusal a unit of 0 for bandwidth was taken, and every
  transaction after it failed at its start, by a division by zero, the one that could set
  the unit back among them; for processor time the transaction that set it failed at its
  own end, by the same division and in no words of the service.

THE SETTINGS A BLOCK'S CAPACITIES ARE DERIVED FROM ARE HELD THE SAME WAY. Every block's
start divides the use of the block before by the block's capacity, so a capacity of 0
stops the chain: no block after that one starts, and no transaction can set it back. The
settings are the network's variables and the server's specs, each set by an action the
service's own account sends (`set_network_variables`, `set_specs`), as it sends its prices:

- `per_block_sys_cpu_ns leaves the network no CPU time` (NEW): `set_network_variables`
  refuses a share of the second for the system that leaves a block less than 1 ns of CPU
  after the division by the replay factor. Before the refusal a share above the second
  was taken and the capacity wrapped to a huge figure; at the second, or under it by less
  than the factor, it was taken, the capacity was 0 and the start of the next block
  failed, by a division by zero. And where the capacity is derived (`init`, `set_specs`,
  `set_network_variables`), for a stored row no setter wrote: `CPU capacity underflow`
  for a share above the second, and `CPU capacity must be greater than 0` for one that
  leaves nothing (both NEW);
- `Block CPU capacity must be at least 50000000 ns` (NEW): A BLOCK'S CPU CAPACITY HAS A
  LEAST, 50 ms (`NetworkSpecs::MIN_BLOCK_CPU_NS`). `set_network_variables` holds the
  share and the replay factor it is handed to it, and the same figure is held in the same
  words where the capacity is derived. THE REASON IS A CHAIN THAT BILLS. With billing on,
  a transaction's time limit is what its payer's fuel affords and never more than the
  block's CPU capacity (`cpu_limit` in the service), and a node that makes blocks stops a
  transaction at its limit, with `transaction timed out` (`set_max_cpu_time` in
  `rust/node/psinode-native/src/native_functions.rs`; a node that only applies blocks
  sets no limit). So under a capacity that is less than a transaction takes, no billed
  transaction runs on a node that makes blocks, the one that would set the capacity
  again among them: from the next transaction on, and whatever the price of CPU does,
  while blocks go on being made. Before the refusal a capacity down to 1 ns was taken.
  EVERY WRITER OF THE CAPACITY CHECKS IT, AND NOTHING READS IT AGAINST THE LEAST AGAIN.
  One function writes the capacity, `NetworkSpecs::update`, by its `derive_cpu`, which
  checks it; `init`, `set_specs` and `set_network_variables` call that function. And
  `NetworkVariables::set`, which `set_network_variables` calls first, checks the share
  and the factor it is handed before it keeps them. Where the capacity is read
  (`cpu_limit`, the figures of a block's start) it is taken as it is stored: no chain
  exists whose capacity was stored before the least, so no code holds a stored one to it.
  WHY 50 ms. The figure is to be many times what the transaction that sets the variables
  takes, on a slow producer too. The tree's own notes record a billed transaction
  stopped by the clock at a limit a few milliseconds over 5 ms, on a busy machine
  (`service/src/tests/chain.rs`, at the test of a named reserve), and the transaction
  that sets the variables is heavier than that one: a staged proposal that runs the
  setter, which calls the producers' service. 50 ms is some six times that limit. It
  refuses nothing that is set today (the default settings derive 196 ms), and it leaves
  the replay factor room up to 19 at the default share of the second.
  WHAT WAS MEASURED, AND WHAT WAS NOT. No test asserts a ratio of times. The test that
  runs billed transactions at exactly the least capacity is on the clock only in that
  each of its transactions must fit the least once; it prints the time the service was
  told each took, in nanoseconds. Four runs printed these lines, all on one arm64 Mac
  with the release build of the tester and wasmtime. At `46e2ac96f8`, where the test's
  least was 10 ms and the service held none yet:
  "the setter's transaction 429750 and 456875 at a capacity of 196000000, and
  405042 at the least capacity, 10000000; another payer's transaction at the least
  capacity 125709". At `f5fb2de3ff`, a least of 10 ms: "the setter's transaction 485084
  and 470333 at a capacity of 196000000, and 473125 at the least capacity, 10000000;
  another payer's transaction at the least capacity 134958". At `7375642349`, where
  the least is 50 ms: "the setter's transaction 512833 and 732709 at a capacity of
  196000000, and 667666 at the least capacity, 50000000; another payer's transaction at
  the least capacity 153833". At `871d60a41d`, the same least: "the setter's
  transaction 543166 and 864250 at a capacity of 196000000, and 579500 at the least
  capacity, 50000000; another payer's transaction at the least capacity 165875". So the
  setter's transaction took 0.41 to 0.86 ms there, and the least is 57 times the
  largest of those. (Other builds ran on the machine at the same time; how many is not
  recorded.)
  WHAT THESE FIGURES DO NOT COVER: more than one sample of each in a run; any
  other machine, x86-64 Linux among them; a debug build of the node, or an engine that
  does not compile; the C++ build of `Transact`, which is the one in the packages (these
  chains ran the Rust build, put into a copy of the package set); and all that the
  node's clock counts against the limit, which runs to the transaction's end: the
  figures are the time `Transact` read before it called `useCpuSys`, and the settlement
  comes after that. So that a transaction fits the least on every producer is not
  shown. Nor is the least a sensible capacity: use over a small capacity still raises
  the price of CPU at every block's start;
- `CPU billable unit must not be more than the block CPU capacity` (NEW): THE OTHER ROAD
  TO A TIME LIMIT NO TRANSACTION FITS. A transaction's limit counts the WHOLE billable
  units of CPU that fit a block's capacity (`cpu_limit`). With a unit over the capacity
  none fits, and every payer's limit was the 5 ms of leeway, whatever fuel it had. It is
  refused, in these words, at every place that moves either figure: by `cpu_min_unit`,
  for a unit over the capacity as it is stored; by `set_network_variables`, for a share
  or a replay factor that leaves a block less than the unit as it is stored
  (`NetworkVariables::set`); and where the capacity is derived (`derive_cpu`, reached
  from `init`, `set_specs` and `set_network_variables`), which holds for a stored row no
  setter wrote. The replay factor has one setter, `set_network_variables`. A unit of
  exactly the capacity is taken: one unit fits a block. NOTHING IS CORRECTED QUIETLY: the
  limit is counted as it was, and a setting that would leave no unit in a block fails
  the transaction that asks for it, which keeps nothing. Before the refusal each was
  taken. A unit already stored over the capacity is not looked for where the limit is
  counted: no chain exists that has one;
- `Total storage allocation must not exceed available server storage`: as before, the
  objective and the subjective storage allotment that `set_network_variables` is handed
  are together more than the server's storage; now also two allotments whose sum passes
  64 bits, which wrapped and was taken as the small figure left. And the same sum where
  `set_specs` holds the server's storage to what is allotted (`Storage space cannot be
  decreased below what has already been allocated to the network`): a stored sum that
  passes 64 bits is refused in those words, where it wrapped and was read as small;
- `Block replay factor must be greater than 0` (NEW): `set_network_variables` refuses a
  factor of 0. Both of a block's capacities are divided by the factor. Before the refusal
  the transaction that set 0 failed by that division, in no words of the service, and
  nothing of it was kept. (A stored factor of 0 that no setter wrote still fails that
  way, where the capacities are derived.)

KNOWN, AND NOT MENDED HERE: one setting still fails the transaction that derives the
capacities by a division by zero, in no words of the service, and keeps nothing of it:
a stored replay factor of 0 that no setter wrote, just above. It does not stop any
other transaction: the capacities the figures of a block's start are divided by are
the stored ones. (No block's start calls the service: gofractally/psibase#3478.)
(There was a second: a block's bandwidth is divided by the most producers there may
be, and the producers' service took 0 for it. Its action `setMaxProds` is gone. The
most producers is changed by a decision of the producers, `MaxProducers`, which the
service holds to at least the number of producers in force: it is never 0.)

The rate is set as that service's other prices are, by the service's own account: the
action `cpu_proof_rate(ps_per_unit)`. 0 is allowed and bills nothing for proofs. Until it
is set the rate is `claim_gas::DEFAULT_PICOSECONDS_A_UNIT`, 80, which the service's `init`
writes. THAT FIGURE IS THE PRICE RECOMMENDED TO THE OWNER, NOT A SETTLED ONE, AND IT MAY
CHANGE; the constant's own comment says it is set again after the weights of a run's count
change. (80 ps is what a unit took in the costliest standard checker on the slower of the
two measured hosts BEFORE THE WEIGHTS, 4.1: 0.080 ns. Under the weights the same unit
measured 0.058 ns there, and a checker's count is 1.3 to 2.9 times what it was: THE FIGURE
IS NOT MOVED HERE, and is the owner's to set again.) At that rate the whole default limit,
stated, is billed
as 343.6 ms, and the one figure a signer by count states for a check (50,000,000) as 4 ms.
No page and no plugin sets the rate: the action is all there is.

BUILT, and what holds it:

1. The arithmetic: the library's test
   `stated_proof_gas_is_billed_as_time_rounded_up_and_clamped` (native; every expected
   figure written out).
2. `Transact`, THE RUST BUILD (`service-rs/src/state.rs`, `stated_proof_gas`; the stored
   module of the node's tests rebuilt): the node's tests
   `transact_hands_the_billing_service_the_gas_a_transaction_states` (the stated budget in
   units, equal to the node's own figure for it; two budgets for the same check give two
   figures, each above what the run drew; 0 with no claim),
   `the_gas_transact_hands_is_stated_under_the_pair_of_the_block_named` (the record put
   by the test, both transactions in a later block) and
   `a_transaction_of_the_block_that_changes_the_pair_is_billed_under_the_pair_before`
   (the pair changed in the block by a service's put of the row, which the node holds to
   G1 to G6; the transaction that makes the put and a second one after it in that block
   are billed under the pair before, and one that names that block, a block later, under
   the changed pair) (`rust/node/psinode-native/tests/system_services.rs`). Their chain
   has `vserver` set as the billing service and, there, a module that takes every call and
   does nothing; the arguments are read from the transaction's trace. They show nothing of
   what a billing service does with the argument.
3. `VirtualServer` (one build, in Rust: `packages/system/VirtualServer/service`): the
   third argument, the rate's field and its action, and the service's view in the library
   (`rust/psibase/src/services/virtual_server.rs`). Its tests are the package's
   (`service/src/tests/proof_gas.rs`):
   `stated_proof_gas_is_billed_as_cpu_time_at_the_rate_kept`,
   `the_rate_of_proof_gas_is_the_services_to_set_and_0_bills_nothing` and
   `a_time_over_the_largest_the_service_bills_fails_the_transaction` (2^64 - 1 units: at
   499 ps a unit the charge reaches the payer, at 500 it fails for its size); and, of the
   arithmetic the billed time goes through, with no proof gas in them,
   `the_time_billed_in_a_block_never_wraps` and `a_billable_unit_of_0_is_refused`; and, of
   the settings the capacities are derived from (`service/src/tests/network_settings.rs`),
   `the_systems_share_of_the_second_leaves_a_block_cpu_time` (the setter),
   `a_stored_share_no_setter_wrote_fails_where_the_capacity_is_derived` (a row the test
   writes in the chain's state directly, then `set_specs`),
   `allotments_whose_sum_passes_64_bits_are_over_the_servers_storage` (both roads),
   `a_replay_factor_of_0_is_refused`, the three of the least CPU capacity on a chain
   that bills: `at_the_least_cpu_capacity_billed_transactions_run_and_it_can_be_set_again`
   (ON THE CLOCK, and meant to be: red with `transaction timed out` on a machine where one
   of its transactions takes longer than the least capacity; it prints the times the
   service was told),
   `a_cpu_capacity_under_the_least_is_refused_where_it_is_set_and_where_it_is_derived` and
   `after_a_cpu_capacity_of_1_ns_is_asked_billed_transactions_still_run`, and the three
   of the CPU billable unit against the capacity, on a chain that bills, each reading
   from a billed transaction's trace the time limit the service gave it:
   `a_cpu_unit_over_the_block_cpu_capacity_is_refused_by_its_setter`,
   `a_cpu_capacity_under_the_billable_unit_is_refused_where_it_is_set` (the replay
   factor, then the share) and
   `a_stored_capacity_under_the_billable_unit_fails_where_it_is_derived`; and, of the sums
   of money that pass 64 bits (`service/src/tests/price_sums.rs`),
   `a_disk_price_that_passes_64_bits_is_refused_not_told_as_the_largest_number` and
   `the_fees_of_one_transaction_that_pass_64_bits_fail_it_and_nothing_is_kept`; and, of a
   redemption the books cannot carry (`service/src/tests/redeem_held.rs`),
   `a_redemption_the_books_cannot_carry_is_held_back_and_shows`,
   `an_excess_claim_that_cannot_return_to_the_curve_stays_and_the_free_goes_through` and
   `a_redemption_is_held_back_exactly_where_a_figure_could_not_move` (the look itself,
   figure by figure, and the row's shape).
   WHAT RAN, AND WHERE. These twenty ran, all green, at `871d60a41d`, the last commit
   that changes the package, on one arm64 Mac: the tester built from this tree in its
   release build, services under wasmtime, the tests run as the package's own
   (`cargo psibase test`). THE CHAIN OF THOSE RUNS RAN THE RUST BUILD OF `Transact`, NOT
   THE C++ BUILD THAT IS IN THE PACKAGES. Its packages were a set built on Linux at an
   earlier commit, with `VirtualServer` and `TestStorage` built from this tree in
   their place; and in a copy of that set the Rust build of `Transact` (the stored
   module of the node's tests) was put where the set's own was, because the set's C++
   `Transact` calls `useCpuSys` with two arguments and this service takes three. Nine
   of the twenty were seen red there before they were green, each as it was predicted:
   `the_systems_share_of_the_second_leaves_a_block_cpu_time`,
   `a_cpu_capacity_under_the_least_is_refused_where_it_is_set_and_where_it_is_derived`
   and `after_a_cpu_capacity_of_1_ns_is_asked_billed_transactions_still_run` (of the
   least capacity; not the one on the clock), the three of the billable
   unit and two of the held redemption, each at the commit that holds the test without
   the change it tests; and the third of the held redemption by a fault planted in the
   look and taken out again. THE OTHER ELEVEN WERE NOT SEEN RED BY ANY RUN: they were
   written where the package's tests could not run. NOT SHOWN BY THESE RUNS: anything
   on x86-64 Linux, or against a set built whole from this tree. Of the package's other
   tests only the 22 of `service/src/tests/disk.rs` and the test of a named reserve in
   `chain.rs` ran at that commit, green, in the same way. The other refusals of the first
   list above have no test of their own. The first three call `useCpuSys` AS `transact`
   THEMSELVES, with a third argument that is not 0, for the reason below; so they do not
   show that a real transaction with a claim is billed on a packaged chain. The library's
   own `services::virtual_server::verify_schema` holds the view to the packaged service,
   and fails against any set built before this change (`the number of fields differs
   (2 / 3)`): it too waits for such a set.

WRITTEN, AND NOT COMPILED OR RUN WHERE IT WAS WRITTEN: THE C++ BUILD OF `Transact`,
WHICH IS THE ONE IN THE PACKAGES (`packages/system/Transact/src/Transact.cpp`; the Rust
build is in no package and runs as the stored module of the Rust node's test only;
gofractally/psibase#3467). It passed 0 for the third argument, so on a chain booted from
the packages no transaction was billed for its proofs, whatever it stated. Now it hands
what the Rust build hands, worked out the same way (`statedProofGas`, the twin of
`stated_proof_gas`): the claim gas record read from `native`, the pair in force at the
block the transaction names, the gas of its `claimBudget` under that pair's limit, 0 with
no claim and no row read for it. The functions were the C++ library's already
(`psibase/claims.hpp`: `namedBlock`, `claim_gas::inForce`, `claim_gas::gas`); WHAT IT
LACKED WAS THE ROW, which `psibase/nativeTables.hpp` declares now (`ClaimGasRow`, native
table 32, 36 bytes), read member by member from the Rust library's row and held with it
to `table` of `vectors/claim-gas.json` (the case "claims: the claim gas row is the bytes
the vectors say" of `libraries/psibase/common/tests/claims_vectors.cpp`, beside the Rust
library's `the_claim_gas_row_is_the_bytes_the_vectors_say`). The same reading serves its
`signingHead` (4.2). A test of its own holds the argument on the default chain: the case
"Transact hands the billing service the gas a transaction states for its proofs" of
`packages/system/Transact/test/Transact-test.cpp` (one claim: the gas of the budget
stated; no claim: 0; read from each transaction's trace). NOT HELD IN C++: the pair of
the block NAMED on a chain that changed its pair, which the second and the third test of
item 2 hold for the Rust build; no C++ test writes the record. NONE OF THIS WAS COMPILED
OR RUN WHERE IT WAS WRITTEN, so THAT A REAL TRANSACTION WITH A CLAIM IS BILLED ON A
PACKAGED CHAIN IS SHOWN BY NO RUN YET. The node program written in C++ is as it was: it
accepts any budget a transaction states (4.9), so on a chain that program runs the gas
billed is what the transaction states, and nothing there holds the transaction to it.

THE THIRD ARGUMENT COULD NOT BE ADDED IN THE RUST BUILDS ALONE. `VirtualServer` has one
build, but in C++ there is the header that declares its actions for C++ callers
(`service/cpp/include/services/system/VirtualServer.hpp`), and two checks hold the actions
of the Rust service and that header to each other:

- the C++ test `VirtualServer-test` (`CHECK_SCHEMA(VirtualServer)`) compares the actions
  of the built service with the header's: an action more, an action less, or other
  parameter types fail it;
- `libraries/psibase/common/tests/rust-twins.json` is written from the C++ declarations
  (the C++ test that writes it fails when the file is not what they give), and the
  library's test `rust_views_name_parameters_as_the_implementation_does` holds the
  parameter names of each Rust view to that file.

So the third parameter of `useCpuSys` and the new action `cpu_proof_rate` are one change
in these places, all of them changed together:

- the Rust service: the two actions (`service/src/lib.rs`) and the rate's field and
  setter (`service/src/tables.rs`, `service/src/tables/rate_limit_pricing.rs`);
- the service's own tests that call `useCpuSys` (`service/src/tests/chain.rs` and
  `service/src/tests/differential.rs`, which hand 0 now; `proof_gas.rs` is new);
- the service's view in the library (`rust/psibase/src/services/virtual_server.rs`);
- the Rust `Transact`'s own call (`packages/system/Transact/service-rs/src/state.rs`),
  which goes through that view, and the stored module built from it;
- the header: the two declarations and their two lines of the reflection list;
- the twin file: the line of `vserver`;
- the call in `Transact.cpp`, which hands as many arguments as the header declares.

THE C++ LINES OF THIS CHANGE WERE WRITTEN AND NOT COMPILED WHERE THEY WERE WRITTEN: the
header's two declarations and two reflection lines, the one call in `Transact.cpp` (a
zero of the parameter's type, with a line that says this build bills no proof gas yet;
both are gone since the change described above),
and the twin file's line, edited by hand in its generator's form. Nothing else in C++ was
changed. What holds them, none of it run there: the build of `Transact`, the C++ test
`VirtualServer-test`, and the C++ test that writes the twin file, which must leave the
file as it is.

### 4.8 Tests

BUILT, the engine crate (`cargo test -p psizam --features engine --lib`):

The four read `vectors/claim-gas-unit.json` and run the bytes it holds, in the order of
4.4 ("The order of calls"); the file is what the tables of the tests make, so a count
changes in both or the tests fail.

1. `what_each_cost_table_counts`: the 40 modules of `counts`, each using exactly what
   the file says: one operator; `nop`, `drop` and `block`; `return`; a function called
   and one entered through a table; `if` with either arm; operators that are not
   reached; a loop of 100 turns and of none; `memory.fill` (a size read and a constant
   size), `memory.copy`, `memory.init`; `memory.grow` granted and refused, with the
   number of pages read, a constant, and a constant read from a local in straight code
   and in a loop; `table.fill`, `table.copy`, `table.init`; `table.grow` granted and
   refused; every grow its operator's weight and no more (32 for memory, 16 for a
   table); the operators that weigh more, each beside plain ones (the twelve integer
   loads, over three cases; the seven integer stores; `br_table` to an entry and past
   its entries; the integer division and remainder of 32 and of 64 bits; `popcnt`;
   `elem.drop`); a start section, an export `start`, both in their order; an
   active data segment and an active table segment, each nothing.
   Beside the file: what the engine's own table gives for seven of them, and that the
   count is written down before an `unreachable` traps.
2. `the_count_is_the_same_however_the_engine_is_set`: every one of the 40 under both
   profiles, with service debugging, and in a pool.
3. `a_limit_is_exact_when_the_call_is_given_one_more`: the four modules of `limits`
   (the head of a loop's turn, where a function begins, after a bulk operator, and a
   start section's function whose use is the call's). A run of 1,211 units ends when it
   is given 1,204 to 1,210: the engine does not look after 1,203. For every limit the file has,
   "given one more, failed or nothing left" is exactly "used more than the limit".
3a. `code_that_never_ends_stops_when_its_gas_is_used`: the three modules of `no_end`
    (a loop in the start section's function, in the export `start`, in the call), each
    with four amounts: it fails and nothing is left.
3d. `the_cost_of_every_operator_is_written_out`: the table the engine is given, whole,
    against `vectors/claim-gas-costs.json` byte for byte, and against the rule (every
    operator 1, `else` and `end` 0; by size 1, the two grows 0); and the file's member
    `node`, what the node draws besides (a call, a byte copied, a byte hashed, the pages
    a `setup` buys, the bytes of a page). (Seen failing with one entry of the file
    changed, and before the file had `node`.)
3g. `a_module_says_how_many_pages_its_memory_is_made_with` (`tests/engine.rs`): the
    number the node draws pages by before an instance is made is the module's own (the
    least size its memory declares) and is what the instance then has; no memory: 0.
3h. `a_grow_the_gas_of_its_run_does_not_cover_ends_the_run_and_maps_nothing` (4.1,
    "Memory", "At the grow itself"): an instance whose grows are held to its gas at
    250,000 a page. Given two pages' price, a grow by two is granted; ONE UNIT UNDER,
    the run ends at the grow: the memory is as it was, the byte the code writes after
    the grow is not written, the count is what it was when the grow was asked, and the
    limiter says it refused. A grow the memory's own maximum refuses answers -1 with
    100 units of gas, is asked no price, and the run goes on; so does one the LIMITS of
    the instance refuse (an instance held to two pages, whose memory would let it have
    eight). The first case is also the known gap of 4.1 ("WHAT DOES NOT, OPEN"), pinned
    as it is: the run given two pages' price is 34 units short of it by the grow (the
    function 1, `local.get` 1, `memory.grow` 32) and is granted all the same. What was
    granted and not
    yet drawn by the host is kept back from what the next entry is given, until the
    host says it has drawn. An instance with no gate grows as before. (Seen failing
    with the limiter granting whatever it was asked: one unit under, three pages and
    the byte written.)
3i. `a_grant_the_host_did_not_map_is_not_owed` (a test of the gate itself, asked as the
    engine asks it: 4.1, "A GRANT THE ENGINE DOES NOT MAP IS NOT OWED"). A page costs
    10 and the run has 25: a grow by two pages is granted; the engine fails it and the
    memory is as it was; THE SAME GROW AGAIN IS GRANTED WITHIN THE SAME GAS. And a grant
    that was mapped stays owed whatever the engine reports afterwards: one page more is
    refused. (Seen failing before the gate took a grant back: the second grow refused.)
3j. `a_price_given_back_does_not_lift_the_bound_over_the_gas_last_set`,
    `after_the_hosts_draw_a_price_not_mapped_is_not_held_against_the_run` and
    `only_the_price_of_the_grant_not_mapped_goes_back` (the gate itself: 4.1, "THE
    PRICE THAT GOES BACK NEVER LIFTS THE BOUND"). After the grant that was not mapped:
    the node sets the run's gas to 8, and one page, which costs 10, ends the run; set
    to 12, the page is granted and leaves 2. And where the node draws and sets the gas
    to 25 again, the same grow is granted and leaves 5. And with 35, one page granted
    and mapped and two more granted and not mapped: one page more is granted and
    leaves 15, and three more, which cost 30 of the 25, end the run. (The first seen
    failing while the gate kept its bound as one number: the page was granted to the
    run that had 8. The second seen failing three ways: on that one-number gate with a
    draw that kept the grant, which left 25; on the gate as built with a draw that
    did not clear what was not yet drawn, which ends the run; and on the gate as built
    with a draw that kept the grant, which leaves the same 5 and shows only in the
    pages granted, 2 for 4. The third seen failing on the gate as built with every
    price not yet drawn going back when the last grant was not mapped: 25 left for 15,
    and the grow by three granted.)

BUILT, the order of calls (4.4; the Rust node, `tests/native_functions.rs`; each run as a
claim's code is run, on the engines that count a claim's gas, the counts by hand):

3b. `what_a_claims_code_runs_while_it_starts_is_counted`: `called` alone, with an export
    `start`, with a start section, with both; a limit held to the unit across the three;
    code that loops for ever in each of the three places stops with nothing left. (Seen
    failing with the gas given after the start: 6 counted for 10.)
3c. `what_a_callee_runs_is_counted_in_the_callers_run`: a code called once and twice (its
    `start` once), one with a start section, a call through two codes, a code that calls
    its own id; a limit of the whole run, with the gas running out in the callee; a callee
    that loops for ever in each of the three places stops the whole run with nothing left.
    (Seen failing before the gas went with the call: 14 counted for 24.)
3e. `a_run_on_the_claim_engines_that_is_given_no_gas_has_none`, and in the engine crate
    (`tests/engine.rs`) `an_instance_of_a_claim_engine_has_no_gas_until_it_is_given_some`:
    an instance of the engines that count a claim's gas has none when it is made, with and
    without a pool; a call on it fails; a start section that loops for ever fails at once;
    given 10 it runs and leaves 8. In the node: a run that states no amount fails on a new
    instance and on one an earlier run left gas in. (Seen failing: the instance held the
    largest amount there is, less what the engine had counted while it made it.)
3f. `an_artifact_compiled_under_another_cost_table_is_not_reused` (the engine crate,
    `tests/engine.rs`): the key of a claim engine's stored artifact differs under a table
    with the grows by size at 1 and under one with one operator's entry changed; the
    table is no part of another engine's key; in a store, an artifact kept under the other
    table's key is not loaded and the code is asked for. (Seen failing: the same key.)

BUILT, the measurement (the Rust node, `tests/claim_gas_checkers.rs`):

4. `what_the_stored_checkers_use`: one accepted and one refused check of each stored
   checker, run as a claim's code is under the default pair, its count pinned (4.1,
   "Measured") and the pages of its instance; then, for each checker, other keys in both
   forms of a key and every kind of refusal (another hash, another key, the high `s`, an
   `s` of zero, a proof one byte short, a key that is no point; for BLS the key in the
   other form and points outside the group), each kind's least and most pinned; and the
   most the node drew for one check, the count with its call and the pages, is to the
   unit the figure the library records for that verifier, and what a signer states is
   the rule's from it. (Seen failing with nothing pinned for the new inputs, with the
   figures of before the pages, and with the pages an instance is made with not drawn
   by the node: 0 pages for K1's 1.)

BUILT, what a signer states (4.1, "The numbers"). The library:

4a. `a_signer_states_what_the_verifier_of_each_claim_needs` (`src/verifier.rs`): the four
    numbers; the three verifiers that are not measured, and an account that is no
    verifier, each refused with its text; a number for the default verifier of every
    type of key; by a key, the number of the default verifier of its type, and bytes
    that are no key refused; the needs of several verifiers in their order; the budget,
    which is the smallest that covers them; 3 BLS claims within the default limit and
    4 not.
4a''. `the_default_limit_holds_this_many_claims_of_each_verifier` (the same file): 226 by
    `verify-k1`, 114 by `verify-r1`, 3 by `verify-bls`, 25 by `verify-384`, each with its
    `setup`, and one more of each is beyond the whole limit. (Seen failing with the needs
    of before the pages: 318 for R1.)
4a'. `every_need_is_made_by_the_one_rule_from_its_measured_figure` (the same file): the
    rule on seven figures, at and beside a multiple of 500,000; each of the four needs is
    the rule's from the figure recorded beside it; a verifier that is not measured has no
    figure. (Seen failing while three needs were as they had been set by eye: 6,500,000
    for 7,000,000.)
4b. `the_budget_stated_covers_what_each_keys_verifier_needs_and_no_more`
    (`tests/sign_for_block.rs`): the signer, with a K1 key, a P-256 key, a P-384 key and
    several; a sign-in by the same rule; the same budget whatever id a key's claim names
    and wherever the id was read.
4c. `a_caller_states_what_its_checks_need_itself` (the same file): the needs stated by
    the caller, one for each key, and the table not asked; not one need for each key.

BUILT, table 32 (4.2). The library, `rust/psibase/tests/claims_vectors.rs`:

5. `the_claim_gas_row_is_the_bytes_the_vectors_say`: the table's number, its key, the
   default record and its row, a row's 36 bytes and back, for the file's `table`.
6. `a_put_of_the_claim_gas_record_is_as_the_vectors_say`: G3 to G5 by every case of
   `table.puts` whose form and key are right, and every `change` case as a put.

G6 (4.2) and the page, in the library, the same file:

6a. `what_the_library_answers_for_a_change_of_the_claim_gas_pair`: the 16 cases of
    `table.changedBy` through `claim_gas::changed_by`, each a transaction the pair in
    force accepts; that "accepted" is exactly "it has a claim and the budget rules take
    what its runs used under the pair written", the use made by hand from the count, the
    codes called and the pages; the 12 values of `page`; and the largest numbers (a
    `setup` of the whole 64 bits, a page of 2^61 - 1: nothing overflows, and a unit, a
    page or a called code beyond what is left is over). (Seen failing with the pages
    left out of what a run used.)

The Rust node, `tests/native_functions.rs`, each on a chain whose privileged test service
puts and removes the row, in blocks with their own numbers:

7. `a_chain_with_no_claim_gas_row_is_held_to_the_default_record`.
8. `a_service_changes_the_claim_gas_pair_by_writing_its_record`: the first change, read
   back by the node; counted for storage by its key and value; the same record again; a
   service without the privilege.
9. `a_claim_gas_row_of_another_form_is_refused` (G1, and before the key).
10. `a_claim_gas_row_under_another_key_is_refused` (G2).
11. `the_claim_gas_record_does_not_change_without_its_pair` (G3, with and without a row).
12. `the_claim_gas_pair_does_not_change_again_within_its_reach` (G4: another pair, back to
    the pair before, another setup alone, twice in one transaction).
13. `a_change_of_the_claim_gas_pair_is_recorded_in_its_row` (G5: the block before, the
    block after, block 0, another previous pair).
14. `a_put_of_the_claim_gas_row_is_checked_whether_or_not_its_condition_holds`.
15. `the_claim_gas_record_is_not_removed` (by its key, in a range; no row: nothing).
16. `a_put_of_the_claim_gas_row_is_as_the_vectors_say`: all 36 cases of `table.puts`
    through the function a put calls, with the cases at the reach, and the `change`
    cases.

The Rust node, `tests/state_deltas.rs`:

17. `a_claim_gas_row_in_a_delta_is_held_to_its_form_and_its_key`: the 10 cases of
    `table.rows`; a removal; what a delta brought is the record the node reads. (And the
    table's line in `a_native_row_no_block_could_have_written_is_refused_when_applied`.)

BUILT, what the node draws and the budget (4.1, 4.3 to 4.6; the Rust node,
`tests/native_functions.rs`; every count by hand, the numbers of the rule written in the
tests and not read from the node). The code of these tests was written before the tests
were run, against the rule: each test was then SEEN FAILING WITH A FAULT PUT INTO THE
NODE, named with it (eleven faults of one line each, in four runs; a fault that several
tests hold is named with each). Several stand on one checker of the tests' own that
counts exactly what the last 8 bytes of its proof say
(`the_checker_of_the_budget_tests_counts_what_its_proof_says`; seen failing with the
pages of an instance not drawn, made with and grown by).

18. `a_transactions_proofs_are_held_to_its_budget_as_the_vectors_say`: the 15 cases of
    `budget` of `vectors/claim-gas.json` through the node's check of a transaction, each
    on a chain whose pair is the case's, as a transaction whose claims' code uses exactly
    what the case says, with the file's outcome, text and billed gas. 12 can be made with
    code; 3 (a run of nothing, a run of one unit) are of the library's arithmetic alone,
    since a run uses at least its page and what it takes to accept. (Seen failing with
    the pages an instance is made with not drawn: a run of 287,500 for 300,000; and with
    the runs not added up, B4 left out: three claims that are together over, accepted.)
19. `the_checks_of_a_transactions_budget_are_made_in_their_order`: B0 to B4 each refusing
    before the next is looked at (a block that is not held before a missing proof, that
    before the budget, the budget before a claim that names no code); a transaction with
    no claim and no proof is held to the budget 0 and not asked which block it names
    (seen failing: refused for the block); claims and budget
    0, `n * setup` over the stated gas, no claim and a budget; a run of exactly `R`
    accepted and of `R + 1` over, by its count and by the pages of an instance that
    grows; a run that has used `R + 1` when it aborts is over, and within `R` is refused
    by its abort; code that never ends, in each of the three places; two runs each
    within `R` and together over, in either order of the claims; a run over and a sum
    over (refused for the run where it is the first claim's; where it comes after a run
    that used some of `R` it is given what is left, and the node says the runs together
    are over); a claim its code refuses, with the claims after it not run. (Seen failing
    also with the pages a memory grew by not drawn: a run of 1 page for 3; with B4 left
    out: two runs that are together over, accepted; and, before a run was given what is
    left: the second claim's run over `R`, refused as a run over.)
19a. `the_work_for_a_transactions_proofs_is_within_the_budget_it_states` (4.3, "What a
    check costs a node"): eight claims under a budget that leaves their runs 8,004,048,
    the work counted and not timed (a trace for each run made, and the units the runs
    used: `claim_work`). Every run three eighths of `R`: refused for the runs together
    after THREE runs and `R + 1` units. The third claim's code never ending: the same,
    and as the first claim it is a run over, one run and `R + 1` units. Eight runs that
    use `R` between them: accepted, `R` units; with one unit more in the last, refused
    after eight runs and `R + 1` units. A claim its code refuses within what is left:
    that refusal, and two runs; the same code where it would refuse after more than is
    left: the runs together. (Seen failing with every run given `R`: eight runs, nine
    traces and three times `R` in units for the first case.)
20. `a_transaction_is_held_to_the_pair_in_force_at_the_block_it_names`: after a change, a
    transaction that names a block before it is held to the pair before, and one that
    names a later block to the new pair, each way round. (Seen failing with the pair in
    force at the head taken whatever block is named: `a run is over the budget` for a
    transaction that is accepted.)
21. `a_claims_code_pays_for_its_calls_to_the_node`: each line of 4.1's table: the 500 of
    every call but an abort, before the call is looked at (a limit one under it refuses);
    the bytes of `call`'s arguments and of the answer, a value and an abort's text; of
    `getResult`, `setRetval`, `writeConsole`, `importHandles`, `exportHandles`; `sha256`
    at 20 a byte and nothing for the 32 written; a call the node refuses costs the 500
    and no byte. (Seen failing with the 500 of a call not taken: 5 counted for 505. The
    same fault fails every test here that counts a run by hand, the three of the order
    of calls and the measurement among them: 4,993,609 for K1's 4,994,109.)
22. `a_code_a_claims_code_calls_draws_its_setup_once`: a callee's `setup` drawn once, also
    when it is called twice; a call of a code to its own id draws nothing; the claim's
    own code draws none; a code the chain does not hold draws nothing and is refused by
    3.2's text; a run that cannot pay the `setup` is over; what the node keeps has the
    setups apart from the count. (What the callee RUNS is counted in its caller's run:
    test 3c. Seen failing with a called code drawing no `setup`: no code called for 1.)
23. `the_memory_of_a_claims_code_is_paid_by_the_page`: the pages a memory is made with
    (one, three), from the run's gas to the unit, and drawn before anything of the
    module runs (a run that cannot pay them never reaches the abort its start section's
    function makes); the pages grown by, in `called` and in the start section's
    function; a grow the memory's limit refuses adds none; A RUN THAT GROWS AND CAN PAY
    THE COUNT BUT NOT THE PAGES IS REFUSED, AND ONE UNIT MORE AND IT IS ACCEPTED; a
    callee's instance pays for its own; a second entry of an instance, after the first
    ended and while the first waits, pays only for what the memory grew by; under a
    `setup` of 3 a page costs nothing and the pages are counted all the same. (Seen
    failing with the pages an instance is made with not drawn: 0 pages for 1; with the
    pages grown by not drawn: 1 page for 3; and, where a callee's instance pays, with a
    called code drawing no `setup`.)
23a. `a_grow_a_run_cannot_pay_ends_it_at_the_grow_with_nothing_mapped` (4.1, "Memory",
    "At the grow itself"), under the default pair's draws, asserting the refusal and the
    pages the instances of the run held when it ended, read from their memories. A code
    that grows by two pages, one unit under what the grow needs when its entry begins:
    over its budget, and ONE page (the one it was made with). Given exactly the two
    pages' price: the grow is granted (the run is three operators short by then, which
    the node cannot see) and the run is over at its next call to the node: three pages.
    THAT CASE IS THE KNOWN GAP (4.1, "WHAT DOES NOT, OPEN"), PINNED AS IT IS AND NOT AS
    IT SHOULD BE: with an engine that hands its limiter the gas of the run it becomes
    ONE page. A code with no maximum of its own that asks for more than the limits for
    proofs allow, given its count, its page and one unit: -1, no price asked, accepted
    with its one page.
    A caller of that code, short by less than the two pages cost: the run ends at the
    callee's grow, two pages. A caller that grows by two itself and then calls it, short
    by more than one page's cost: its own grow is granted and drawn at its call, the
    callee is entered with less than its grow needs: four pages, not six. Each code
    given all it needs: accepted, with the count and the pages it had before this was
    built. (Seen failing with no bound given to the limiter: three pages for one.)
24. `a_claim_taken_by_a_token_is_held_to_its_budget_by_what_its_run_used` (4.5): the same
    verdict, text and runs with a token and without; a run one unit over is refused by
    its token as by its run; a claim by its token and one by its run are added up (B4);
    a pre-check of code that never ends stops at the chain's limit. And in
    `a_transactions_claim_is_checked_by_the_code_its_id_names`: a token whose run the
    process has forgotten stands for nothing, and the claim is run. (Seen failing with a
    run a token stands for not held to `R`: refused for the sum where the run is over;
    and with B4 left out: a claim by its token and one by its run, together over,
    accepted.)
25. `a_node_that_applies_a_block_holds_its_transactions_to_their_budgets` (4.6): two
    chains built alike, one making a block and the other applying it; a block whose
    transaction is over its budget, and one whose claim's code never ends in its start
    section's function, in its export `start` or in `called`, is refused by the node that
    checks, with the budget's text and without a clock; what the check left is the
    transaction's when the block runs (G6); a node that takes the producers' word runs
    no claim's code and takes the change, which has a claim and a budget that covers its
    setups under the pair written. (Seen failing with a block's transaction that
    has no claim not checked: the block of a transaction with no claim and a budget,
    applied; with G6 not asked at the put: a block applied with nothing said of its
    proofs; and with the pages an instance is made with not drawn: the block of a
    transaction over its budget, applied.)
25a. `a_node_that_runs_no_code_of_a_claim_holds_a_block_to_the_rules_that_need_no_run`
    (4.3): sixty-six blocks, each made by a producer that did not check its
    transactions' proofs, and each answered by three nodes built alike: one that takes
    the producers' word, given the block with its proofs section; the same, given it
    without; and one that checks. Each is given to the node's own function for a block's
    proofs (`fork_db::validate_transaction_signatures`) and then executed.
    - A budget with no claim (B1), a claim and the budget 0 (B2), a claim and a block
      not held (B0; with the budget 0 too, so B0 comes first): refused by all three,
      with the table's texts. A claim with no proof, and a proof with no claim (B0a):
      refused by the two that have the section. Each of those two with a block not held
      as well: B0's text and not B0a's, from all three for the claim with no proof, and
      from the two that have the section for the proof with no claim (without the
      section it is a transaction with no claim and no proof: B1, applied).
    - A claim that names no code (V1), code bound to nothing (V2), code the chain held
      and holds no more (V3); two claims of which the second names no code: refused by
      all three with 3.2's texts. With the budget 0 as well, B2's text; with a block
      not held as well, B0's: V1 to V3 come after both. With no proof as well, B0a's
      text by the two that have the section and V1's by the one that has not.
    - A put that changes the pair by a transaction with no claim, and by one whose
      budget does not cover its setups under the pair written: refused by all three,
      with G6's texts. By one whose run is over the budget under the pair written: by
      the node that checks only. By one whose run is within it: by none.
    - A claim whose code never ends, and one whose code does not accept: applied by the
      node that runs no code, with the section and without, and refused by the node that
      checks. Two claims, the first never ending and the second naming no code: refused
      by all three, as V1 by the node that runs no code and as a run over the budget by
      the node that checks (the one kind of block whose words differ).
    - THE DECLARED DIFFERENCE IN WHAT LOADING SAYS, three blocks of their own kind. A
      claim whose id is bound to bytes with a tail call in them, stored under code
      version 2 (the module would accept, were it run): refused by the node that checks,
      in the words of the tail-call rule, which admission says before anything is
      compiled. A claim whose id is bound to bytes that would accept after an operator
      of floats (a constant and a square root): refused by the node that checks in the
      words of 4.3's line 18a, `the float operator 0x44: a claim's code may hold none`.
      A claim whose code is made with three pages, where its budget leaves
      room for one, and whose start section's function aborts: refused by the node
      that checks as a run over the budget (had anything of the code run, the refusal
      would be its abort's text). All three are applied by the node that runs no code,
      with the section and without.
    - BLOCKS OF TWO TRANSACTIONS with the fault in the second (a budget and no claim;
      a claim that names no code; no claim and a change of the pair): refused by all
      three. With the second changing the pair by a claim, and with two within the
      rules: applied by all three.
    - No claim, the budget 0 and a block not held; a claim within its budget; two
      claims within their budget: applied by all three. (The last is the block that
      showed the two readers of 4.3 apart, under a bound planted on `Transaction` for
      the showing: "One reader decides".)
    - B2a, B2b AND B2c, FIFTEEN BLOCKS UNDER LIMITS NO NODE COMES TO HOLD: the chains'
      limits for proofs are held by the node's own hand around each block (the test's
      door `Chain::hold_proofs_limits_by_hand`: put into the state a block starts from,
      taken out before the block ends; a block's write of them, a row of a state delta,
      a header and a snapshot are each held to the ceilings and the floors, and a node
      does not finish a block on a state that announces them) and hold a stack of 16
      MiB and 16 bytes, or 0 running services, or 65,537 pages. Under each: a claim
      within its budget is
      refused by all three, in the rule's words; a claim that names no code, and one
      that names code the chain held and holds no more, in the same words, so the rule
      comes before V1 to V3. Under the first two also: a claim and the
      budget 0 in B2's words, so the rule comes after B2; no claim, applied by all
      three. Under limits that fail all three, B2a's words; under limits that fail B2b
      and B2c, B2b's: the order among them.
    - B2d, TEN BLOCKS UNDER SUCH LIMITS, HELD THE SAME WAY: the limits for proofs hold
      no stack, or 47 bytes, one short of what `called` costs at the least. With no
      stack: a claim within its budget, a claim that names no code and one that names
      code the chain holds no more are refused by all three as `stack overflow` (before
      V1 to V3); a claim and the budget 0 in B2's words (after B2); no claim, applied
      by all three. With 47: a claim within its budget, one that names no code, a
      claim of THE LEAST CODE (it accepts in the function its start section names, and
      its `called` has nothing but its parameters: no accepted code costs less of the
      stack), and one whose code admission refuses (the bytes with a tail call in them:
      before V4), refused by all three as `stack overflow`. With 65,537 pages and no
      stack: B2c's words, so B2c comes before B2d.
    - THE STACK OF THE ENTRY AND NO MORE, FOUR BLOCKS UNDER LIMITS A BLOCK MAY WRITE:
      `max_stack_bytes` 48 in the limits for proofs. A claim of the least code:
      APPLIED BY ALL THREE, so the floor is not too high. A claim within its budget
      whose code's `called` has operands: applied by the node that runs no code, with
      the section and without, and refused by the node that checks as `stack overflow`,
      where that function is entered. A run's refusal: the declared difference (4.3,
      line 26b of the list). A claim that names no code, and one that names code the
      chain holds no more: V1's and V3's words from all three.
    - NO PAGE, FOUR BLOCKS UNDER LIMITS A BLOCK MAY WRITE, PINNED AS THEY ARE ANSWERED
      TODAY (4.3, "Limits a block may write under which no claim is accepted": OPEN):
      `max_pages` 0 in the limits for proofs. A claim within its budget and a claim of
      the least code, whose modules declare a page: applied by the node that runs no
      code, with the section and without, and refused by the node that checks in
      admission's words (`native WASM exceeds max_pages: 1 is more than 0`). A claim
      of that least code with a memory of no page: the same, in its run's words (`host
      span is outside linear memory`). A claim that names code the chain holds no
      more: V3's words from all three. The rule that closes the open line turns the
      first three.

    (Seen failing with the node as it was, which asked only B0a there: the first four
    blocks applied, with the section and without. Then with the node that asked B1, B0,
    B0a and B2 only: the ten blocks of V1 to V3 and of G6's two refusals applied by the
    node that runs no code. With the node's function ending at the first transaction of
    a block for such a node: the two-transaction blocks with a budget and no claim, and
    with a claim that names no code, applied where the block had its section. With V1 to
    V3 asked of the first claim only: the second claim's blocks applied. With the budget
    left out of the put's question: the change whose setups are not covered, applied.
    The two blocks of the declared difference, from each side. With code named by its id
    judged by the version it is stored under, and with the pages a code is made with not
    drawn: the first applied by the node that checks, the second refused there with the
    text of its abort. With a node that takes the producers' word made to run the check
    all the same where the block has its section: both refused by it, as are the three
    blocks that only a run refuses, and the block of two claims in the run's words.
    With the stack setting looked at only where a code is loaded, as first built: on
    the unchecked state the claim within its budget applied by the node that runs no
    code, with the section and without, and refused by the node that checks; and the
    claim that names no code refused by all three as V1. The same two blocks the same
    way for B2b, with the room asked only where a run counts the code it enters, and
    for B2c, with the pages asked only where a code is admitted. With no floor of the
    stack asked before the runs: under no stack and under 47 bytes the claim within
    its budget and the claim of the least code applied by the node that runs no code
    and refused by the node that checks, and the claim that names no code refused by
    all three as V1. With the fixed part of a function's cost planted one byte larger:
    the three blocks under 48 bytes refused by all three as `stack overflow`. With B2d
    asked before B2c: the block under 65,537 pages and no stack refused in B2d's
    words. With the door of a block asking the count before the check does: the two
    blocks whose transaction fails both B0 and B0a refused with B0a's text where the
    block had its section. With B2a to B2d not asked before the runs: the four blocks
    of a claim that names code the chain holds no more, under the limits held by
    hand, refused by all three as V3, and the block of a claim whose code admission
    refuses, under 47 bytes, applied by the node that runs no code and refused by the
    node that checks in the words of the tail-call rule. The blocks under no page as
    first written, which expected all three nodes to apply them: refused by the node
    that checks, two in admission's words and the third in its run's. The block of a
    claim whose code holds an operator of floats, before the rule of line 18a was
    built: applied by all three.)
25a-2. `limits_for_proofs_that_do_not_decode_refuse_a_claim_on_every_kind_of_node`
    (4.3, line 6 of the list): limits for proofs of one byte, put by the node's own
    hand. A transaction with a claim is refused by the check of a node that checks and
    by that of a node that loads no code, both as `row does not decode:` and the
    reader's words; one with no claim by neither. (Seen failing with the read of B2a
    to B2d taking the default for a row that does not decode: accepted by the node that
    loads no code, refused by the other.)
25a-3. `limits_are_not_written_with_less_stack_than_an_entry_costs` (4.3, B2d): a
    privileged service's put of the limits for proofs with a stack of 0, 1 or 47 and of
    the limits for services with 0, 1 or 23 is refused as `wasm configuration:
    max_stack_bytes is N, under its floor of F`, and the row stays as it was; with 48
    and with 24 it is written, and the chain's next run, which enters a service by
    `called`, ends as `stack overflow`. The same figures for a row of a state delta:
    `a_native_row_no_block_could_have_written_is_refused_when_applied`. (Seen failing
    with no floor at the write: the put with no stack taken, the row of the delta not
    refused.) The figures the floors are derived from:
    `the_least_an_entry_point_costs_of_the_stack` in the admission crate (a `called`
    with nothing costs what `least_stack_of_entry` says, a local or an operand more
    costs more; 48, 24, 24, 20) and in the engine's tests (functions with nothing but
    their parameters cost 16, 20, 48 and 24, and each is entered with exactly its cost
    and not with one byte less, on every engine a node has and on the engine of a
    claim's run); `the_engines_entry_points_are_admissions`. (Seen failing with the
    fixed part planted one byte larger, each of them; and the last with the type of
    `serve` planted different in admission's table.)
25b. `a_node_that_runs_no_code_of_a_claim_holds_a_budget_to_the_pair_at_the_block_named`
    (4.2, 4.3: B2 under a changed pair): on chains whose last block changed the pair, a
    budget that covers one setup of the pair written and not of the pair before. Naming
    the block of the change: applied by all three kinds. Naming the block before it:
    `the budget is under the setup of its claims`, by all three. (Seen failing with
    every budget held to the newest pair: the second block applied.)
25c. `every_block_a_node_is_given_is_held_to_the_rules_that_need_no_run` (4.3): THE REAL
    PATH. Nodes as a program runs them (`ForkDb`): one produces a chain, with its
    transactions taken from its queue (`ForkDb::push_transaction`), and two are given
    its blocks (`insert_block`, `async_switch_fork`), one that checks and one that takes
    the producers' word. Every block a producer makes after the first begins with the
    node's own transaction for the start of the block, so each fault here is in a
    SECOND transaction or later. The runs each node begins for a block are counted. A
    block within the rules: the head of both, one run by the node that checks, none by
    the other. A claim that names no code, a claim that names code no chain holds, a
    later transaction with a budget and no claim, a change of the pair with no claim:
    refused by both in the same words, and the node that takes the producers' word began
    no run. A claim whose code never ends: the head of the node that runs none, refused
    by the other. And of six queued transactions (a budget and no claim; one within
    the rules; a claim that names no code; a claim with no proof; a proof with no
    claim; a claim with no proof that names a block not held) the producer's block
    holds the one: each of the others is answered as a transaction that was not taken,
    and none as an error of the queue. (Seen failing with the node before V1 to V3 were
    asked there: the block whose claim names no code was the head of the node that takes
    the producers' word; with the node's function ending at the first transaction: the
    same; and with the queue's door asking the count itself: the fourth queued
    transaction answered as the queue's own error, `proofs and claims must have same
    size`.)
    WHERE A REFUSED BLOCK'S WORDS COME FROM. What the node's own two calls answer for a
    refused block has no words in it: `insert_block` takes the block in, and the switch
    executes it, marks it invalid, stays on the head it had and answers as any switch
    does; the reason goes to the log. The test asserts that much of the two calls: both
    answer without an error, the head is the one before, and the block's state is
    marked invalid. The WORDS it compares are from executing the block once more on
    that head, by the function the switch ran for it (`fork_db::execute_block`), after
    the runs were counted. So the test holds THAT the node's own path refused the
    block, and holds the words to the function that path calls, not to the path. (The
    mark is what lets the node go on. With it left out the best block the node holds
    is the refused block once more, and the switch ends there with an error of its
    own, `a refused block was offered again: it was not marked invalid`: SEEN SO, the
    test failing where it asserts that the switch answered without an error. That
    guard is the node's own, one compare a turn of the switch's loop, and no rule
    between nodes; before it was built the switch executed the refused block without
    end, and the test did not come back.)
    In `tests/fork_db.rs`,
    on a state that holds no block:
    `a_node_that_trusts_the_producers_takes_blocks_without_proofs_and_asks_what_needs_none`
    (a block without its proofs section, refused by a node that checks and taken by one
    that does not; B0 and B0a by both, and B0 before B0a: a transaction that fails both
    is refused for the block it names. Seen failing with the door asking the count
    first: B0a's text for it).
25d. `the_pre_check_is_asked_only_of_a_transaction_the_checks_before_any_run_let_by`
    (4.3, "Where a node's pre-check is asked"): nodes as in 25c, with A PRE-CHECK THAT
    COUNTS ITS CALLS: a service of the node, written in WAT, named by the node's row as
    its `preverifyTransaction` callback, which leaves a row one byte longer for each
    call. The chain names the same service as the one told of refused transactions, and
    it keeps the last refusal it was told of. Four transactions with a claim, each at
    the door of a block (in a block whose producer ran it unchecked, given to a node
    that checks) and from a producer's queue. One within the rules: one call at each
    door, and none at the door of a block of a node that takes the producers' word. One
    that names a block not held (B0), one with a proof more than it has claims (B0a),
    one whose budget is under the setup of its claim (B2): NO CALL at either door, and
    the refusal in that check's words, which at the queue are what the node told of the
    transaction it did not take; the block made from the queue holds the node's own
    transaction and no other.
    And of `verify_proofs_asking` itself, with a question that fails: for a transaction
    within the rules the function's own error, and no refusal told; for one that names
    a block not held B0's verdict, told. (Seen failing with the two doors asking the
    pre-check before the check, as they did: two calls at the door of a block for the
    transaction that names a block not held, one for each time the block was executed.
    With the queue alone asking first: one call there for that transaction. With the
    failure of the question made the transaction's verdict: answered as a refusal of
    the transaction.)
26. `transact_hands_the_billing_service_the_gas_a_transaction_states`,
    `the_gas_transact_hands_is_stated_under_the_pair_of_the_block_named` and
    `a_transaction_of_the_block_that_changes_the_pair_is_billed_under_the_pair_before`
    (4.7): an accepted transaction's whole stated gas reaches `useCpuSys` FROM THE RUST
    BUILD OF `Transact`, on a chain with `vserver` set as the billing service and a module there
    that takes every call and does nothing; the third holds the pair it is stated under in
    the block that changes the pair. (Seen failing with the service handing two arguments;
    with the header's 16 bits handed as they are; with 0 handed; and, the second test and
    the third, with the gas worked out under the record's current pair whatever block is
    named.) WRITTEN, NOT RUN: the same from the C++ build of `Transact`, the one in the
    packages. Its case in `Transact-test.cpp` (4.7, at its end) holds the first of the
    three on the default chain; the other two have no C++ test.

THE BILLING SERVICE'S PACKAGE TESTS, AND WHAT A RUN OF THEM ON A BUILT SET OF PACKAGES
SHOULD SHOW (none ran where it was written: 4.7, item 3). At a tree before the tests of
the disk invariant were mended (`code_over_count`, in the service's tests/chain.rs), 29
tests fail, by one cause: the node counts code stored after the boot at the larger of its
length and 4 times what it inflates to, and the tests' scan counted the stored row. SEEN,
in a run on a set of packages built from such a tree: the 29 failing, and for one of them
(`free`) its difference, -270,509, at tests/disk.rs:385 there. BY READING: 28 of the 29
install TestStorage (18 in tests/disk.rs, 7 in tests/disk_market.rs, 3 in
tests/storage.rs) and fail at that line with that figure, which is its one module's; the
29th, `invites`, installs Invite and Credentials and fails at its last check ("end of
invites", the assert at tests/chain.rs:1403 there) with -12,010,755. THAT FIGURE IS
COMPUTED, from the ten modules those two packages and what they need store in that set,
AND WAS NOT READ FROM A RUN. From the mend on, the 29 are to pass.
The name of the action `cpu_proof_rate` (4.7) was checked for a clash with another
method's number by the tree's Python codec alone: it packs to 458511655904772096, reads
back as itself and is no hash name. The checker of the four ports
(`tools/methods/README.md`) was NOT RUN.

BUILT, G6 in the node (4.2):

27. `a_change_of_the_claim_gas_pair_is_held_to_the_proofs_of_its_transaction`: on a chain
    whose producer checks each transaction's proofs and then runs it. A change by a
    transaction whose claims fit both pairs; one that fits the pair in force and not the
    pair it writes (a `setup` the budget does not cover; a `limit` under what its own
    run used, to the unit; two runs each within and together over; a run that called a
    code, under a larger `setup`; a run whose instance grew to three pages, under a
    larger `setup`), each failing with its write; a change by a transaction with no
    claim, and by one of whose proofs nothing was said; the same record put again by a
    transaction with no claim, accepted; EACH OF THE PUT'S TWO
    CONDITIONS FAILING, with a transaction that passes G6 (the put writes nothing, the
    transaction goes on) and one that does not (it fails for a change it could not have
    made). (Seen failing with G6 not asked at the put: a `setup` the budget does not
    cover, written; and, at the cases that stand on the pages, with the pages made with
    and the pages grown by not drawn.)
28. `a_change_of_the_claim_gas_pair_by_a_transaction_is_as_the_vectors_say`: the 16 cases
    of `table.changedBy` through the function the put asks (`claim_gas_changed_by`), with
    the file's texts; a run that is no transaction's changes no pair; a run that is not
    asked is not asked. It holds the judgment of a node that ran no code of the
    transaction's claims too (4.3; `ProofsOf::NotRun`, which knows the budget and the
    number of claims): for every case, refused in the file's words where the file
    refuses for no claim or for setups the budget does not cover under the pair
    written, and accepted where the file refuses for what the runs used. (Seen failing
    with a run that is no transaction's answered as one that is not asked; and, for the
    node that ran no code, with the budget left out of the put's question.)

BUILT, a service's question under the budget (3.5; 4.3):

29. `the_code_a_service_asks_is_held_to_the_budget_of_one_claim`: on a chain whose pair
    is small enough to reach; the asked code within `limit - setup`, to the unit, by its
    count, by a code it calls and by its pages; one unit over, the asker's run ends with
    the budget's text, whether the code returned `true` or aborted; code that never ends;
    a `setup` above the `limit`. (Seen failing with the asked code given a thousand
    times `limit - setup`: answered where it is one unit over; with a called code
    drawing no `setup`: answered under a limit that does not hold it; and with the pages
    an instance is made with not drawn.)

BUILT, what code named by its id may hold (`claims.md`, section 7; 4.3, line 18a of the
list):

30. `rust/node/psizam/tests/claim_code.rs`, the cases of the rule, each a module that
    admission admits as code (every test asks that first, so a refusal is the rule's):
    - `every_operator_of_floats_is_refused_and_no_other_numeric_operator`: every load
      and store (0x28 to 0x3E), the four constants, every one-byte numeric operator
      (0x45 to 0xC4) and 0xFC 0 to 7, each by its bytes between two `unreachable`, which
      is sound whatever the operator takes and gives. One that the engine's validator
      names as of floats is refused in words that give its bytes; every other is
      admitted for a claim; the refused are 76. AND NONE IS LEFT OUT: every name of
      floats in the engine's own list of its operators, the vectors apart, is among the
      refused, so an operator of floats the engine gains fails the test until the rule
      has it.
    - `the_types_of_floats_and_vectors_are_refused_wherever_a_type_is_written`: sixteen
      modules with no operator of floats or of vectors that could be what is found: a
      parameter, a result, a type no function has, a local (of the second function
      too), a global, the type of a block, of a loop and of an `if`, a `select` with a
      type.
    - `every_vector_operator_and_every_atomic_operator_is_refused`: fourteen operators
      of the prefix 0xFD, one of each form the family has (two of the relaxed ones among
      them), and eight of the prefix 0xFE.
    - `the_first_found_is_said_and_code_with_none_is_admitted`: the order (types,
      globals, the locals of every function, then the operators of every function), and
      a module of the later operators of integers (the sign extensions, the bulk
      operators of memory and of tables, the references), admitted for a claim.
    - `what_admission_refuses_is_refused_in_its_own_words`: admission's refusal comes
      first.
    - `a_shared_memory_and_an_imported_global_are_in_no_code_at_all`: admission refuses
      both for every code, under each of its four rules. It is what the rule rests on
      where it says neither, and it fails if admission ever admits one.
    - `a_table_of_externref_and_a_select_of_references_without_a_type_are_in_no_code_at_all`:
      the bound on references that is admission's and not the rule's (`claims.md`,
      section 7). A table of externref, an element segment of externref that is put into
      a table of funcref, and a `select` that states no type and is given two references
      are each refused in admission's words, as code and for a claim, under each of its
      four rules; and the table of funcref, the same segment of funcref and the same
      `select` with its type stated are each admitted for a claim. The segment is
      refused for the type it states, where that is read, before it is compared with
      its table's (39 below; it was refused for the comparison while externref was in
      code). And two modules more, each refused in the words of externref: a global of
      funcref whose value is the null of externref, and a segment of funcref with that
      null as its item, beside the same global with the null of its own type. A module
      that holds either is refused with the bound or without it, the null of one
      reference type being no value of the other; the bound is asked before the two
      types are compared, and decides the words alone. The `select`, the segment that
      is put into a table and these two are no cases of the vector file. The table of
      externref, and the segments of externref that are put into no table, are: among
      the 16 that the file says admission refuses.
    - `admission_for_a_claim_follows_the_vectors`: the 117 modules of
      `vectors/claim-code.json`. 101 of them are admitted as code, and accepted for a
      claim or refused in the file's words as the file says of each. The other 16 the
      file says ADMISSION refuses (`"refused_by": "admission"`): each is refused as
      code in the file's words, and for a claim in the same words and as the same
      refusal, so it is no refusal of the rule's. The file is not this test's:
      `vectors/claim_code_vectors.py` puts each module together byte by byte and takes
      each verdict from the numbers of `claims.md`, so it is a reading of the rule that
      is not the Rust node program's. Each of f32, f64 and v128 as a parameter, a
      result, a local, a global, the result of a block, of a loop and of an `if`, the
      type of a `select` that states one, and a parameter of a function type that no
      function has (27: in each of the last four the type is written nowhere else in the
      module, and the module holds no operator of the rule); each of the three as the
      type of a group of NO locals (3, refused: a body of the bytes `01 00` and the type
      where it states its locals, and no operator; a tool that prints the module shows a
      function with no local, and a reading that went by the locals a function has would
      admit all three); the operator at each end
      of each range of the rule and the operator just outside each end, 0xA7 and 0xFC 8
      (`memory.init`) among them (16 refused, 14 accepted); 0xFD 15 and 0xFD 174, whose
      number is written in two bytes; 0xFE 3 and 0xFE 16; a module of integers alone with
      an integer type as a parameter, a result, a local, a global and the result of a
      block; each of i32 and i64 in each of the other four places (8, accepted: the
      modules of the refused types in those places with the type alone changed, so what is
      refused there is the type that is written and not the place); the reference type
      funcref in each of the nine places (9, accepted: the same modules again with the
      type alone changed and, in the global, its value, the null of the type; a reading
      of the rule that let i32 and i64 alone be written would refuse every one); the
      reference type externref wherever a module writes it (16, refused by admission:
      the nine modules once more with the type alone changed; the type of a group of no
      locals; a table of it, refused in the words of every table that is not of
      funcref; an element segment that states it and is kept for the code to use, and
      one that declares, the flags 5 and 7, each with one item, the null of the type,
      and with no item; and `ref.null` of it in a function, between two `unreachable`.
      Each of the 16 is a valid module of the format as it is with reference types);
      funcref where no value type is written, and the operators
      of references (10, accepted: a table of funcref; an element segment that writes
      that type, with one item, its null, with the flags 5, 6 and 7; `ref.null` of
      funcref, `ref.is_null`, `ref.func`, `table.get` and `table.set`, each between two
      `unreachable`; and one module in which every one of those operators is reached.
      No case of these holds externref); the other operators of tables that admission
      admits (8, accepted: `table.init` and `elem.drop` of a segment that is kept for the
      code to use, `table.copy`, `table.grow`, `table.size`, `table.fill` and
      `call_indirect`, each between two `unreachable`, in a module with a table of
      funcref, but for `elem.drop`, which names no table and whose module has none; and
      one module in which every one of the seven is reached, with the null of funcref
      where an operator takes a reference. The first version of the format has
      `call_indirect` and the table; the other six operators it has not); and a module
      whose custom section
      `target_features` names
      `simd128` and that holds no vector operator and no vector type, which is accepted
      (`claims.md`, section 7: the rule takes nothing from a custom section, and of this
      one admission reads the name alone). The test names every case that differs, and
      fails on a line of the file that it cannot read, and where the file's refusals
      are none of them admission's or all of them.

    (Seen failing: the first five with the rule not built, each finding nothing. With
    one operator too many in the rule's numbers, 0xA7: the first, at `I32WrapI64`, and
    the fourth, whose module has that operator. With the first pass made to admit a
    shared memory: the last. The test of the vectors: with no file; and, in one run,
    with 0xA7 among the rule's numbers, with the words of one case of the file changed
    and with the verdict of another turned round: it named those cases, four of them,
    the module of integers alone being one, which holds 0xA7. And with the rule made to
    see no type: it named all 27 cases of a type, the 12 of the four places that were
    added later among them. And with admission made to refuse a module whose
    `target_features` names `simd128`: it named that one case and no other. And with
    the rule made to refuse whatever type is written in one of the last four places, a
    run for each place (a loop that states a type; an `if` that does; a `select` that
    does; a parameter of any function type after the first): each run named the two
    accepted cases of its place, of i32 and of i64, and no refused case. The last two
    runs failed `the_first_found_is_said_and_code_with_none_is_admitted` as well, whose
    module of integers has such a `select` and a second function type; of the tests of
    this item the file's cases alone hold a loop or an `if` that gives an integer. And
    with the rule made to refuse a reference type in one of the nine places, a run for
    each place: each run named the two accepted cases of its place, of funcref and of
    externref, and no other case, and failed no other test of this item. (The file then
    had each place's module of externref accepted too. Since externref is in no code,
    such a run has the one case of funcref to name; those runs were not made again.)
    And with the
    rule made to skip a group of 0 locals: it named the three cases of such a group and
    no other, and failed no other test. And with the rule made to refuse, a run for
    each: a table; an element segment that writes its type; `ref.null` in a function;
    `ref.is_null`; `ref.func`; `table.get`; `table.set`. Each run named the accepted
    cases that hold what it refused and no other case: five for the table (the table
    alone, the segment that is put into it, `table.get`, `table.set`, and the module in
    which every operator is reached); the three segments; and for each of the five
    operators its own case and that module. The runs of the table and of the five
    operators failed `the_first_found_is_said_and_code_with_none_is_admitted` as well,
    whose module of integers holds each, and those of the table, of the segment and of
    `ref.null` failed the test of what admission refuses of references too, where it
    asks that what stands beside each refusal is admitted. (The file had 102 cases in
    those runs. With the eight of the other operators of tables, the run of the table
    names twelve, the five and every one of the eight but `elem.drop`'s, whose module
    has no table; and the run of `ref.null` names three, the module in which the seven
    are reached being the third: both were run again.) And with the rule made to
    refuse, a run for each: `table.init`; `elem.drop`; `table.copy`; `table.grow`;
    `table.size`; `table.fill`; `call_indirect`. Each run named two cases and no other,
    the operator's own and the module in which the seven are reached, and failed
    `the_first_found_is_said_and_code_with_none_is_admitted` as well, whose module of
    integers holds each, and no other test. That test: with the first
    pass made to admit a table of externref; with an element segment let be of another
    type than its table; with a `select` that states no type let take any two values of
    one type: each run failed it at its case, and failed no other test. (Of the second
    of those three: since externref is in no code, a segment and its table are both of
    funcref, and the comparison of their types has nothing left to refuse.) And for
    externref (39 below), on x86-64 Linux, warnings denied. With the sixteen cases in
    the file and admission as it was: the test of the vectors named the fifteen whose
    refusal is new, each as admitted, and not the table's, which the first pass refused
    before; and the test of what admission refuses of references failed at its segment,
    refused in the words of the comparison. And with admission made to pass over the
    type in one place, a run for each: a parameter (the test of the vectors named the
    two cases of a parameter); a result (one); the type of a group of locals (two: the
    local, and the group of no locals); the type of a block, a loop or an `if` (three);
    the type a `select` states (one); the type an element segment states (the two
    segments of no item: the two with an item are still refused, for the item; and the
    test of what admission refuses of references failed at its segment, refused once
    more in the words of the comparison); `ref.null` in a function (one); the type of
    a global together with the null that is its value (one); the type of a segment
    together with the null that is its item (the four segments, and the test of what
    admission refuses of references). Each run named those cases and no other. And
    with the null that is a global's value passed over alone, and with the null that
    is a segment's item alone: each run failed the test of what admission refuses of
    references at its module, the global of funcref and the segment of funcref, then
    refused in the words of the comparison, and no other test. (Those two modules were
    added for these two runs, which had failed nothing without them. The run of a
    global's type together with its value was made before they were added, and would
    fail that test now as well.))
31. `the_operators_of_floats_are_those_the_parsers_table_gives_a_float` (the unit test
    of `rust/node/psizam/src/admission/claim.rs`): all 256 bytes; a one-byte operator is
    of floats by the rule's numbers exactly where the table generated from psizam's
    parser says it takes or gives an f32 or an f64, or it is one of the two constants.
    (Seen failing with 0xA7 among the rule's numbers.)
32. `a_cache_of_the_claim_engines_refuses_a_float_before_it_compiles`
    (`rust/node/psizam/tests/engine.rs`): a module with a float is refused by a cache of
    the engines that count a claim's gas, in the rule's words, and nothing is compiled;
    the same module with an operator of integers in its place is compiled there; a
    cache of the engines that count nothing, and one of the index threads' engines,
    compile the module with the float. (Seen failing with the rule not built: the
    module is compiled.)
33. In the node: the block of 25a above; and three tests that were there, which had run
    code that tells the float profiles apart (a relaxed multiply-add) as a claim's code
    and now hold that it is refused by its id:
    `a_transactions_claim_is_checked_by_the_code_its_id_names` (a claim that names it,
    stored under version 1), and `verify_mode_makes_no_tail_call_by_account_or_by_id`
    and `code_named_by_its_id_is_answered_the_same_whatever_the_node_has_compiled` of
    `rust/node/psinode-native/tests/tail_calls.rs` (`tail-calls.md`, section 1). (Seen
    failing with the rule built and the tests as they were: each refused in the rule's
    words where it expected the claim accepted.)

NOT SHOWN by a test: a vector operator or an atomic one for each of their numbers (the
rule is of the prefix, and fourteen and eight of them are run); the three checkers of
this chain that the node's tests store no module of, under the rule (`claims.md`,
section 7: `VerifyFalcon` and `VerifyMlDsa` read, and run by hand: admitted; `VerifyBr1`
as it is built today REFUSED, at the type of the three v128 locals the C++ compiler put
into one function of it, which is read before any operator; the 78 vector operators it put
in would be refused too, gofractally/psibase#3410. CORRECTED: this said "read, not run" of
all three, which was wrong of `VerifyBr1`: another file had been read for it).

BUILT, the ceiling of a table (4.3, "Where limits are held"; gofractally/psibase#3399):

34. `a_table_grows_alike_in_a_slot_of_the_pool_and_out_of_one`
    (`rust/node/psizam/tests/engine.rs`): the ceiling of `max_table_elements` and what
    a slot of the pool holds are one number; under limits at the ceiling a table of
    one element is granted the grow to the limit, and refused one more, by the engine
    of a claim's run without a pool and from the pool. (Seen failing as it was first
    written, under limits of one element more than a slot, which the ceiling then
    allowed: `[("without a pool", 1, -1, 65537), ("from the pool", -1, 1, 2)]`, the
    answer to the grow, to a grow by one after it, and the size then. And with the
    ceiling as it was: the two numbers differ.)
35. `limits_that_allow_a_table_larger_than_a_slot_of_the_pool_are_refused` (the same
    file): 65,536 passes the ceilings and 65,537 is refused in their words; and where
    a node takes limits from: `a_chain_holds_its_limits_to_a_table_that_a_slot_of_the_instance_pool_holds`
    (a service's write of either table's row: 8,192 taken, 65,537 and 1,048,576
    refused, and 65,536 taken for the services), the row of a state delta in
    `a_native_row_no_block_could_have_written_is_refused_when_applied`, the header's
    limits in the list of `tests/replaced_change.rs` (a table at its ceiling, a table
    over it), and the state of a snapshot file in the node program's
    `tests/light_records.rs`. (Seen failing with the ceiling as it was, each of them:
    65,537 was taken.)
36. `a_table_made_larger_than_a_slot_runs_without_a_pool_under_limits_built_by_hand`
    (the same file as 34): a table made with 70,000 elements under a limit of 100,000,
    which the ceilings refuse, is compiled for the engine without a pool and runs;
    under the highest limits a state can hold the module is no code. (It was a part
    of `what_the_pool_cannot_hold_runs_on_the_engine_without_one`, which keeps the
    other reasons a module fits no slot.) And `recorded_tables` and
    `recorded_at_ceilings` of `tests/admission_differential.rs` hold the members'
    ceilings, and what is admitted with every member at its ceiling, to the recorded
    files, of which six lines were changed by hand (4.3, "Where limits are held").
    (Seen failing with the ceiling moved and the files as they were: the member's
    line, and ten judgments of five modules.)
    `the_lines_not_yet_printed_by_the_cpp_tool_are_in_the_recorded_files` (the same
    file) holds the list of those six lines to the recorded files: every line it
    names is in the file it names. (Seen failing with one line of the list changed.)

BUILT, the bound on the elements of a claim's table (4.1, "Tables"):

37. `the_table_of_a_claims_code_is_one_and_grows_to_the_limit_and_no_further`
    (`rust/node/psizam/tests/engine.rs`): two tables, a table that is imported, and
    both, are refused for a claim under the default limits, under every member at its
    ceiling, and under limits whose own member would allow two tables; a table made
    with 8,193 elements is no code under the default; and on the engine of a claim's
    run without a pool and from the pool a table of one element is granted 8,191
    more, refused one more (and a grow of 2^32 - 1), granted a grow of nothing, and a
    grow of 8,192 in one step is refused whole. (Seen failing with the engine's limit
    one element too high: the grow of one more is granted, `left: 8192, right: -1`;
    and with the first pass letting two tables by: such a module gets as far as the
    question of its entry point.)
38. The ceiling of the limits for proofs:
    `a_chain_holds_its_limits_for_proofs_to_a_table_of_8192_elements` (a service's
    write: 8,192 and 8,191 taken, 8,193 and 65,536 refused in the proofs' words,
    65,537 in the words of every table's ceiling, 513 pages with 8,193 elements in
    the words of the pages; the limits for transactions take 8,193 and 65,536; and
    the default of the member is 8,192 in both tables); a stack of nothing with a
    table of 8,193 in `limits_are_not_written_with_less_stack_than_an_entry_costs`;
    the row of a state delta in
    `a_native_row_no_block_could_have_written_is_refused_when_applied`; two lines of
    the header's list in `tests/replaced_change.rs` (8,193, and 65,536), which three
    tests read; and the state of a snapshot file in the node program's
    `tests/light_records.rs`. (Seen failing with the ceiling not built, each of them:
    8,193 was taken.)

BUILT, externref is in no code, and what the engine without a pool stands in for
(`claims.md`, section 7; gofractally/psibase#3420). Each "seen failing" of these four
is of a run on x86-64 Linux, warnings denied:

39. `code_that_holds_externref_is_refused_by_admission_for_a_service_and_for_a_claim`
    (`rust/node/psizam/tests/sections_the_engine_reads.rs`): twelve modules of a
    service's shape, each with the type in one place (a global that is read, one that
    is not, one that changes; a local; a group of no locals; a parameter; a result;
    the result of a block; a `select` that states it; an element segment; `ref.null`;
    a table). Each is refused as a service's code and for a claim, and a cache of the
    engines of a service's run and one of the engines of a claim's run each answer
    with admission's refusal and compile nothing: in the words `externref not
    enabled`, and the table in the words of every table that is not of funcref. The
    module with the group of no locals is admitted and compiled where the type is
    funcref. AND funcref STAYS: a global of it that is read, a local, `ref.null`, a
    `select` that states it and `table.get` are each admitted, compiled, and run from
    a pool, on an engine of a service's run and on one of a claim's. (Seen failing
    with admission as it was: the first module is admitted and compiled. And in each
    of the runs of 30 that failed with admission made to pass over the type in one
    place.)
40. `code_that_holds_externref_is_not_stored_and_code_of_funcref_is_run`
    (`rust/node/psinode-native/tests/native_functions.rs`): in a node, a put of the
    code row of a module with an externref global that is read, with one that is not,
    with an externref local, and with `ref.null` of the type each ends in admission's
    words and as the code's fault, and leaves no row: no claim names such code and no
    service has it. A module with a funcref global that is read, a funcref local,
    `ref.null` of funcref, and `table.get` from a table of funcref is each stored,
    checked as a claim's code (it counts more than the module without, and a second
    check answers as the first) and run as a service's. (Seen failing with admission
    as it was: the first put is taken.)
41. What the engine without a pool stands in for.
    `the_engine_without_a_pool_stands_in_for_a_full_pool_and_for_nothing_else` (the
    file of 39), on the engines of a service's run and on those of a claim's, each
    with a pool of four slots. With four instances held the pool refuses a fifth as a
    full pool (`maximum concurrent limit of 4 for core instances reached`), and the
    cache makes the fifth on the engine without a pool, and the code runs in it. A
    module with an externref global, compiled past admission as code that admission
    had wrongly let through would be, gets no instance from the cache: the pool's
    refusal (`maximum concurrent limit of 0 for GC heaps reached`) is handed on as it
    is, and the engine without a pool, which would make the instance, is not asked.
    (Seen failing with the cache as it was: `an instance was made, and not by the
    pool`.) And `a_full_pool_is_told_by_the_engines_error_and_its_words` (the unit
    test of `rust/node/psizam/src/engine/error.rs`), on engines of the pinned source
    with a pool of chosen sizes: the error of a pool with no instance left, with no
    memory left and with no table left is each a full pool, in the words `maximum
    concurrent limit of 2 for core instances reached`, `... for memory stripe 0
    reached` and `... for tables reached`; that of a pool with no heap for a
    collector (`... of 0 for GC heaps reached`) is none; and an error of another type
    that says the words of a full pool is none. THE ONE PLACE that tells a full pool
    is `pool_is_full` of that file. The pinned engine gives every such limit of a
    pool one type of error and says which limit in the error's words alone, so the
    type is asked first and the kind is then read out of the words; an engine that
    words one of the three anew fails this test, where it would otherwise end a
    node's run of code for want of a slot. (Seen failing: with the kind of a pool's
    heap taken for a full pool, at the heap, and the test above with it; with the
    kind of the tables read by other words, at the tables.) A mapping or a change of
    protection that the system refuses a pool ends the process, as it does when the
    engine without a pool is refused one: it is among what is handed on, and is no
    longer tried on the other engine first. NOT SHOWN by a test: that end of the
    process, from a pool or without one.
42. THE RECORDED FILES. What admission says of the modules of the comparison with the
    C++ admission is held to recorded files (36 above), which that program's tool
    printed. 559 of their lines, each one unit of the comparison (a module, or a
    module and its 14 mutations), are now the Rust admission's word and were printed
    by nothing of the C++ side: 161 of `ceilings.txt`, 237 of `mutations.txt`, 1 of
    `probes.txt`, 13 of `spec.txt` and 147 of `structured.txt`, under
    `rust/node/psizam/tests/admission-data/recorded/`. The tests wrote them from the
    Rust rule (`PSINODE_ADMISSION_RECORD_RUST=1`, on arm64 macOS), and every one is
    named in `recorded/NOT-YET-PRINTED-BY-CPP.txt` after the six of 36, which
    `the_lines_not_yet_printed_by_the_cpp_tool_are_in_the_recorded_files` holds to the
    files. EACH MOVED FOR externref AND FOR NOTHING ELSE. The 322 lines of one module
    each now hold the one refusal, under both of their rules: 60 of those modules were
    admitted, and 262 were refused for something admission comes to after it has read
    the type. Of the 237 units of mutations every judgment was listed under admission
    as it was and as it is: 1,728 judgments of 864 inputs differ, in those 237 units
    and in no other, 174 of them admissions before and 1,554 refusals in other words,
    and every one of the 1,728 is now the refusal of externref. The list of valid
    modules that admission refuses (`recorded/wasmparser-accepts.txt`, held by
    `tests/admission_wasmparser_differences.rs`) has the refusal as a line of its own,
    of 138 inputs: 131 were admitted before, and 7 were refused for a `select` that
    states a type. And the engine's corpus: the function of `tests/corpus/table.wat`
    that held `ref.null` of externref is gone, with its one call
    (`tests/corpus/cases.txt`), and `tests/engine-data/recorded/table.txt` was
    recorded again from the Rust engine (`PSINODE_VM_RECORD_RUST=1`): the six cases
    of that module state 16 functions where they stated 17, and the hash of their
    stack costs is another; the call's line is gone; nothing else of the file moved.
    (Seen failing with the rule built and the files as they were:
    `recorded_spec_testsuite`, `recorded_limit_probes`, `recorded_structured_corpus`,
    `recorded_at_ceilings`, `recorded_mutations`,
    `differences_with_the_webassembly_validator` and `recorded_table`.)

BUILT, nothing an author writes in a custom section reaches the compiler (`claims.md`,
section 7; gofractally/psibase#3420). Each "seen failing" of these three is of a run on
x86-64 Linux, warnings denied:

43. THE ONE PLACE is `stack_meter::with_costs`
    (`rust/node/psizam/src/engine/stack_meter.rs`), which `EngineHandle::compile_metered`
    hands every module through, and its unit test
    `no_custom_section_of_an_authors_is_handed_on_but_the_profile`: a module of two
    functions with thirteen custom sections before, between and after its own (the two
    of which the compiler refuses a module; an author's own costs and an author's own
    word to hold the start function back; names; debugging information; branch hints;
    a list of features; a section whose name only begins as the profile's does; one of
    no name; the profile twice; and one whose name is of 100,001 bytes) comes out as
    its own sections in their order, the profile where it stood each time, and the
    node's two, byte for byte. The same module made ready for a tester program's own
    use keeps every byte of it. THE SECTION OF THE LONG NAME: the engine's parser takes
    a name of at most 100,000 bytes, and admission holds the name of a custom section
    to the limit `max_symbol_bytes`, whose ceiling is that number, so no admitted
    module has a longer one. The one place does not lean on the ceiling: it leaves the
    sections out first and counts the module's functions in what is left, so that no
    parser of the engine's is given a section that is left out, there or in a compiler.
    `a_module_whose_sections_cannot_be_read_is_refused`: a section that says it is
    longer than the module, and a custom section whose name is longer than the section,
    are handed to no compiler. (Seen failing with the place as it was: the first, at
    the first section that was to be left out.) BRANCH HINTS need no test of an
    engine's setting: a section that is not handed on is read under no setting.
    PLANTED IN THE ONE PLACE, each taken out again and the sources compared with what
    they were, on x86-64 Linux, warnings denied: every custom section handed on, as
    before the rule (the unit test, and of 44 the first, second, fourth and fifth); the
    profile left out too (the unit test, the fifth of 44, and the two tests that a
    module which declares the profile is compiled without a pool and is run by the
    profile's rules); the two names of interface types left out and no other (the unit
    test, and of 44 the second and the fourth); every section kept whose name begins as
    the profile's does (the unit test alone); the functions counted in the module as
    its author wrote it (the unit test alone, at the long name); and one more call that
    hands an engine a module as it is, in the engine crate's sources (the last of 44
    alone).
44. `rust/node/psizam/tests/sections_the_engine_reads.rs`, where a module is asked of
    admission for a service and for a claim, and of a cache of the engines of a
    service's run and of a claim's, as a node asks one:
    - `a_section_of_interface_types_never_reaches_the_compiler`: `webidl-bindings` and
      `wasm-interface-types`, empty and not, after everything the module holds and
      before it: admitted and compiled.
    - `an_authors_stack_costs_never_reach_the_compiler`: an author's own costs of no
      byte, of three bytes, of one cost too few, of one too many, of one byte too many,
      and of the right length (2^30 bytes for each function, and nothing for each):
      admitted and compiled, and the run enters 170 frames under a stack budget of
      4,096 bytes and 2,730 under 65,536, as the module without the section does, so
      the costs it runs under are the node's.
    - `an_authors_defer_start_changes_nothing`: with an author's own, empty or not, a
      module's start function is held back until a budget is set, as without it.
    - `code_with_an_authors_section_runs_as_the_code_without_it`: each of eleven
      sections, after and before: the same result and the same count on the engine of a
      claim's run, the same frames on the engine of a service's.
    - `every_engine_of_a_node_is_handed_the_module_without_its_authors_sections`: the
      three sets of engines a node makes (a service's run, the index threads, a claim's
      run), each code version, with a pool and, for a module that declares the profile
      of one page, without one: a module with a section of interface types is compiled
      by every one.
    - `no_road_to_the_compiler_goes_round_the_one_place`: the sources of every crate
      of the node's workspace (each folder of `rust/node` that has a `src`; the test
      finds them itself and holds that the crates it knows to use the engine are
      among them) are read for every way the engine has of
      taking a module to compile, and there are four, each handed what it is known to
      be handed: `compile_metered`; the
      module of the node's own bytes with which it finds a pool's memories, through the
      one place too; the unit test of 41; and the tester program's own test module,
      which is neither a claim's code nor a service's and is compiled on an engine of
      its own with the names of its functions, for the developer whose test it is. A
      service inside the tester is compiled by the node's own cache, so by the first.
      And for every way of handing an engine code that is compiled already
      (`Module::deserialize` and its kin), of which there are two: the node's own load
      of what its store of compiled code holds, whose key has the revision, and the
      tester program's of its own test module. One more of either kind anywhere in
      those sources fails the test. (It reads the text of the sources: a call through
      another name for the engine's type is not found by it.)
    (Seen failing with the place as it was: the first, the second, the fourth and the
    fifth, each in the compiler's words, and the unit test of 43.)
45. In the node (`rust/node/psinode-native/tests/native_functions.rs`):
    `a_claims_code_is_run_as_the_run_vectors_say` holds the node to
    `vectors/claim-code-run.json`, whose first 27 modules are of this rule: each is
    stored; a transaction with one
    claim that names it is checked and the claim accepted with the count the file
    states, the same as the code without the section (570; 572 where the start
    function is what accepts), having called no code and held one page; and the same
    code given to an account and called as a service returns. The file is what the
    test's table makes, the test holds it to that, and each count is stated by the
    rule's numbers. WHAT EACH OF THE 27 HOLDS: two are the code alone, which has no
    custom section at all (the test's text names nothing, so its assembler writes no
    section `name`, and the test holds that). TEN HOLD THAT THE SECTION IS LEFT OUT,
    since the compiler refuses the module if it is handed the section: `webidl-bindings`
    (3), `wasm-interface-types` (2), an author's costs of no byte (3) and of one cost
    for two functions (2). FIFTEEN HOLD THAT THE SECTION CHANGES NOTHING, and are
    accepted with the same count on this engine where the section is handed on: a
    `name` that is no list of names (2), `.debug_info` (2), the branch hints (2),
    `target_features` (2), an author's `psizam.defer-start` (5) and an author's costs of
    the right length (2). (Shown by a planted fault, on x86-64 Linux, warnings denied:
    with every custom section handed on and the ten taken out of the test's table,
    every other case of the file was as the table says.)
    `a_block_whose_claim_names_code_with_an_authors_section_is_applied`:
    a producer takes a transaction whose claim names code with a `webidl-bindings`, or
    with an author's costs of no byte, and a node that checks a block which holds such
    a claim applies it. `an_authors_stack_costs_and_defer_start_change_nothing_of_a_run_in_the_node`
    stands as it was. (Seen failing with the place as it was, and again with every
    custom section handed on by a planted fault: the first at its second
    case and the second at its first, each in the compiler's words. Until this rule the
    test in their place held what was found: such a claim was refused in the compiler's
    words, and a block that held one was refused as the block's own fault.)

THE KEY OF COMPILED CODE is of the bytes as they are stored (the hash of the code, the
limits, the code version), in memory and in a store. Two modules that differ in a
custom section alone are two codes and are compiled once each, to the same code: the
rule changes no key. The number that keeps out what was compiled before a change of
what the compiler is handed moves with it (`ARTIFACT_REVISION`: 4).

THE RUN OF CODE THAT DECLARES THE ONE-PAGE PROFILE (`claims.md`, section 7, "`psizam.execution`
ON A CLAIM'S CODE IS ALLOWED"; gofractally/psibase#3420). No source of a node changes
for it: the rule is what the pinned engine and the node's check of a span do, written
down and held by cases, so that neither can move without a test failing.

46. `a_claims_code_is_run_as_the_run_vectors_say` (45) holds the node to 54 modules
    more of `vectors/claim-code-run.json`, which has 81 with them, 53 accepted and 28
    refused. Nineteen codes of one page that may never be more, each with the section
    in its two forms (pointers of 16 bits, and of 32) and, for sixteen of them, without
    it:
    - the byte at the address 65,536 read, and accepted if it is the byte at 0 (with
      the section: accepted, 597; without: the run ends, out of bounds);
    - a byte written at the address 4,294,967,295 and read at 65,535 (615; without:
      out of bounds);
    - a byte written at the address 65,535 with the offset 65,535, the byte 131,070,
      read back there, and the bytes 65,534 and 65,535 of the page still zero (669;
      without: out of bounds). The byte 65,534 is the one a sum cut to 16 bits would
      write, and the byte 65,535 the one a store that added no offset would;
    - eight bytes written at the bytes 131,070 to 131,077, the last a claim's code
      reaches, and read back (615; without: out of bounds);
    - the byte 131,070 zero as a run begins, and then written (615, and the same at
      the second check: what a run writes above the page the next run does not find);
    - the byte 131,070 written and handed to the node as what the code returns (the
      call fails: the span is outside the memory);
    - the one byte at the address 65,536 handed to the node (the call fails, with the
      section and without it: the node cuts no address);
    - no bytes at the address 65,537 handed to the node (with the section the call
      fails; without it the call is taken and the claim accepted, 1,136);
    - no bytes at the address 65,536 handed to the node (taken, 1,136, all three);
    - `memory.grow` of one page answering -1, of none answering 1, and `memory.size`
      1 (667, all three);
    - `memory.fill` of one byte at the address 65,536 (the run ends, all three: the
      operator cuts no address);
    - the byte 131,070 written and copied to the address 16 by `memory.copy` (the run
      ends);
    - `memory.fill` of no bytes at the address 65,536 (701, all three) and at 65,537
      (the run ends, all three);
    - `memory.init` of one byte of a data segment to the address 65,536 (the run
      ends, all three) and of none (581, all three);
    - `memory.copy` of the byte at the address 0 to the address 65,536 (the run ends,
      all three) and of none (605, all three): where the operator writes, as the
      case above is of where it reads;
    - a data segment of one byte at the address 65,536 (no instance is made, all
      three: a segment is placed by its address whole).
    The two forms of the profile come to the same in every case. Each count was stated
    in the test's table by the rule's numbers before the code was run, and was what the
    run counted (a load 16, a store 16, `if` 8, `memory.grow` 32, `memory.fill` 128,
    `memory.copy` 32, `memory.init` 8,
    `call` 64, the node's call 500). Every verdict was as the table said too. The
    words of a refusal are the Rust node program's and no rule, and the table had the
    words of one wrong before its first run: an access of eight bytes that is out of
    bounds by its constant address and offset is refused without the address in the
    words, where an access of one byte is refused with it. Every check is made twice
    and comes to the same, and the
    same code called as a service returns where the claim is accepted and fails in
    the same words where the check fails: a claim's code and a service's are run
    alike.
47. `a_services_code_with_the_profile_reaches_sixteen_bytes_at_once_and_its_atomics_ask_no_alignment`
    (`rust/node/psizam/tests/sections_the_engine_reads.rs`): what a service's code
    meets and a claim's does not, on the engine of a service's run. A vector written
    at the address 65,535 with the offset 65,535 fills the bytes 131,070 to 131,085,
    the last of the instance's memory, and is read back; an atomic load at the
    address 1 reads the bytes 1 to 4; `memory.atomic.notify` at an address past the
    page answers 0; a wait ends the run. Without the section the first three end the
    run (out of bounds, misaligned, out of bounds). No claim names such code: it
    holds a vector and an atomic operator.
48. `an_offset_above_65535_in_code_of_the_profile_is_refused_by_admission_whatever_the_operator`
    (the same file): fifteen operators that are written with an offset into memory
    (a load and a store of integers; seven vector operators, a whole vector read and
    written, a widening load, a splat, a load that fills with zero, a lane read and a
    lane written; six atomic ones, a load, a store, one that reads and writes, the
    exchange, notify and wait). In a module of the profile, each form, the offset
    65,535 is admitted for a service and compiled without a pool, and 65,536 is
    refused by admission for a service and for a claim, and by a cache of the engines
    of each in admission's words. Handed the module past admission, the engine's
    compiler refuses it in words of its own: admission's refusal is what keeps those
    from being a node's answer. Without the section the offset 65,536 is admitted and
    compiled.
    PLANTED, each taken out again and the sources compared with what they were, on
    x86-64 Linux, warnings denied: the profile's section left out where a module is
    handed to the compiler, so that such code is run as code without it (46 at its
    first case of the profile; 47; and the three tests that such code is compiled
    without a pool and is run by the profile's rules); the node taking a span of no
    bytes at any address for a module of the profile (46, at that case); the node
    holding a span of no bytes to the page for every module (46, at the case without
    the section); admission holding no load, no store and no vector operator of such
    a module to the offset (48, at its first operator); admission holding no atomic
    operator to it (48, at the first atomic one). WHAT NO PLANT HERE REACHES: the cut
    of an address, the offset added to it and the 131,086 bytes are the pinned
    engine's, which this tree does not change; the cases hold them from outside, and
    this is what each holds. THE CUT: the first two cases of 46. An engine that cut no
    address, or cut to another width, fails them. THE SUM: the third case of 46, by
    its two bytes of the page that are still zero. An engine that cut the sum to 16
    bits fails it at the byte 65,534, and one that added no offset at the byte
    65,535. THE BYTES ABOVE THE PAGE: the fourth case, to the byte 131,077, and 47,
    to the byte 131,085; and the fifth, that they are zero as each run begins. Those
    two and 47 write and read back through one address and one offset, so they hold
    how far the memory reaches and not where an access lands: that is the third
    case's alone. SHOWN OF THE THIRD CASE, on x86-64 Linux, warnings denied, with the
    offset taken out of its store and out of the load that reads the byte back, which
    is the module as an engine that added no offset would run it: the run ends at the
    hold of the byte 65,535, and the claim is refused. With that hold taken out as
    well, as the case stood before it was mended, the same module was accepted in
    both forms of the profile with the count of the true one, 642: the case then held
    the sum against a cut and against nothing else. AND OF THE FOUR CASES OF
    `memory.init` AND OF WHERE `memory.copy` WRITES, that each stands at the bound:
    with the address one lower the one byte is written and the claim accepted (582
    and 606), and with the address one higher the range of no bytes ends the run.
    No engine was built to leave the offset out or to bound those operators another
    way: the plants are of the cases' modules, and of nothing else.

### 4.9 The other half

What the native node program written in C++ and the C++ services have to do for this
step, from this text and the vector files:

- WHAT CODE NAMED BY ITS ID MAY HOLD (`claims.md`, section 7; 4.3, line 18a of the list):
  NOT BUILT there. That program runs by its id code that holds floats, vectors and atomic
  operators. Until it is built a block with a claim whose code holds one is refused by the
  Rust node program and taken by the other. Where it belongs: where that program admits a
  module to run it by its id, after its admission and before a compiler is given the
  module. Its cases are the tests of 4.8, 30 (`rust/node/psizam/tests/claim_code.rs`), and
  `vectors/claim-code.json` has 117 modules by their bytes, for that program's test to
  read as the Rust one does: a module of which the file says that admission refuses it
  (16, of externref: the bullet of that rule, below) is refused as code, and every
  other is admitted as code and is then accepted or refused as the file says. The
  rule's numbers are in `claims.md`. The words
  of the refusal are the Rust node program's own, and no rule between nodes: the file has
  them for a reader to see what was found. The file's maker
  (`vectors/claim_code_vectors.py`) is in the table of `tools/check-vector-makers.py`,
  which holds the file to be what the maker writes;
- THE ENGINE'S SETTING, AND EVERY WEIGHT OF IT (4.1, "What the engine counts" and "The
  weights"). The piece: the count of a claim's gas. The Rust side has it: the cost table
  the Rust node program gives the engine (`every_operator_cost` and `claim_weights` of
  `rust/node/psizam/src/engine/config.rs`). What the C++ side lacks: all of it. The
  native node program written in C++ is to give the same engine the same table through
  the shim, with "give `R + 1`", entry by entry from `vectors/claim-gas-costs.json` (the
  628 operators by the engine's names, of which 86 weigh more than 1, and the 16 costs
  by size), and to run `vectors/claim-gas-unit.json` as the Rust node program does (the
  40 modules of `counts`, the 4 of `limits`, the 3 of `no_end`). EVERY WEIGHT IS
  CONSENSUS: one entry that differs makes another count of the same run, and with it a
  transaction one program accepts and the other refuses. The table has moved twice (the
  first weights; then, by the rows of 26 December, a load and a store at 16, the calls
  at 64, `if` at 8, `br_if` at 4, `br_table` at 8, `memory.copy` at 32, `memory.init` at
  8, `table.copy` and `table.init` at 4), so it is taken from the file as it stands and
  from no earlier copy. Tests that fail there meanwhile: none, that program has no test
  that reads either file yet. WHAT A SIGNER STATES MOVES WITH THE WEIGHTS. The largest
  count of a check by each of the four stored checkers, with its call to the node,
  measured on the same modules under the table as it was and as it is:

  | Checker | The first weights | These weights | Times |
  |---|---|---|---|
  | `verify-k1` | 5,877,581 | 13,214,847 | 2.25 |
  | `verify-r1` | 11,087,278 | 27,734,226 | 2.50 |
  | `verify-bls` | 371,345,113 | 866,949,969 | 2.33 |
  | `verify-384` | 100,873,863 | 127,942,902 | 1.27 |

  (Both columns are of the modules as they were stored when the weights changed. Built
  again with the claim that names its code by the whole hash, H.2, the same four count
  13,221,945, 27,741,324, 866,957,006 and 127,950,060 under these weights: 4.1.)

  The Rust library's four figures, from which what a signer states is made (4.1, "The
  numbers"), WERE older than both columns: they were measured while every operator
  counted 1, on the modules as they were stored then (5,301,522, 9,738,520, 299,790,819
  and 100,583,284: the largest counts of then, 5,051,522, 9,488,520, 299,540,819 and
  96,333,284, each with its pages). The first weights fitted under what a signer stated
  from them, by
  the 30% of the rule. These did not. A TRANSACTION SIGNED WITH A FIGURE THAT THE CHECK
  PASSES IS REFUSED (`a run is over the budget`), on every node that counts. THE
  FIGURES HAVE FOLLOWED: the library recorded the right column with the one page of each
  (the node drew 13,464,847, 27,984,226, 867,199,969 and 128,192,902; of the modules
  built again, 13,471,945, 27,991,324, 867,207,006 and 128,200,060), and its signers
  state 18,000,000, 36,500,000, 1,127,500,000 and 167,000,000 (4.1, "The numbers", 1).
  The two tests of the Rust node program that were red until then pass:
  `named_block::a_transaction_is_taken_only_on_the_fork_that_has_the_block_it_was_signed_for`
  and `what_the_stored_checkers_use`. A SIGNER BUILT WITH THE FIGURES OF BEFORE IS STILL
  REFUSED for `verify-k1` (it states 7,000,000), `verify-r1` (13,000,000) and
  `verify-bls` (390,000,000). What it states for `verify-384` (131,000,000) covers the
  module of one page that the node's tests store, by 2%, and not a module of 17 pages
  (132,192,902). The one figure that the C++ library's signers
  and the browser's library state for every check (`signatureCheck`,
  `SIGNATURE_CHECK_GAS`: 50,000,000) still covers a check by `verify-k1` (by the rule a
  signer would state 18,000,000) and by `verify-r1` (36,500,000, so what that figure
  has over R1's need falls from 37,000,000 to 13,500,000) and, as before, none by
  `verify-384` or `verify-bls`. Whoever builds the count into the other program is to
  expect those refusals and not read them as a fault of the count;
- THE ORDER OF CALLS (4.4), for a claim's own code and for each code it calls, the first
  time the check enters it: (1) make the instance, with its segments and its globals,
  running nothing of the module and counting nothing; (2) give it the gas, one unit more
  than the run is held to (4.3, "What a check costs a node": what the runs before it
  left of `R`) or what the caller has left; (3) run the function its start section
  names, if it has one; (4) enter its export `start`, if it has one; (5) enter
  `psibase_alloc` where there are arguments; (6) enter `called`. Steps 3 to 6 on the one
  gas. What a callee leaves goes
  back to its caller, however the call ended. An engine that runs a start section's
  function while it makes the instance has to be made to hold it back. The vector file's
  cases are run in this order (its `about`), and `no_end` is what shows a module that is
  entered before it has its gas: it does not come back;
- table 32 (4.2): the row and its key; G1 to G5 on a put, with `before` the default
  record where there is no row and `block` the block the put is in; the removal refused;
  the delta's check of the row and of its removal; held to `table` of
  `vectors/claim-gas.json` (`puts`, `rows`, `removed`, `default`);
- G6 (4.2): asked at the put, with what the one function of 4.3 left for the transaction
  that is running; held to `changedBy` of the same file;
- the library's `claim_gas` twin (step 2.1), with the default record, the rule of a put
  (`written`) and the rule of the transaction that changes the pair (`changed_by`);
- every run of verify code named by its id on the engine that counts, whoever asked for
  it (4.1); the charges of the node's calls and the page of each 64 KiB an instance
  holds (4.1; the numbers are the member `node` of `vectors/claim-gas-costs.json`, the
  page of a `setup` the member `page` of `vectors/claim-gas.json`); `setup` for a called
  code; the one function of 4.3 in place of the check of one claim, held to `budget` and
  `inForce` of `vectors/claim-gas.json` for its verdicts (a refusal's text is its own
  where the file's is that of a run over after runs that used some of the budget: 4.3),
  and with its work for one transaction bounded by what the transaction states (4.3,
  "What a check costs a node"); that function entered with nothing asked of the
  transaction before it at any door, the count of its proofs against its claims
  neither, and the node's pre-check asked by it only after B0 to B2d have passed (4.3,
  "One place decides the order of these checks and their words" and "Where a node's
  pre-check is asked"); the budget of a service's question (4.3); a shortcut of its own
  under the budget (4.5: its own form, the same rule);
- a service's put of the status row that changes the consensus in office refused, in
  the words of 4.3 ("The status row is not a way in"), where the put's change is
  checked, after the chain's debug status and before anything is asked of the change;
  and IN A CHAIN'S FIRST BLOCK TOO, whose put is asked what any block's is, in the
  same order, with one difference: nothing is asked of the claims of its change (4.3;
  that program's check of the put returns at once in a first block, as the Rust one
  did);
  that the put's change has the verify services and their limits as in office ASKED
  ONCE, after whether a change is pending, and refused IN ONE TEXT IN EVERY BLOCK, `a
  service does not write the verify services of a change: the node announces them from
  the state` (4.3; that program refuses it as a change of both sides, `changesBoth` in
  `verifyStatusChange`, words that stay for a change of the producers asked of the
  block that announces the verify services); and, in every block, A SERVICE'S REMOVAL
  OF THE STATUS ROW REFUSED, and a put of the row, a verify flag taken and a code row
  removed REFUSED WHERE THE STATE HAS NO STATUS ROW, in the words of 4.3 ("The row
  before is
  always there"): that program's check of a removal asks nothing of the status row
  (`verifyRemoveConstrained`), its check of the put passes with no row before it
  (`verifyStatusChange`) and its check of a claim's verify service returns with no
  status row (`checkNoClaimNames`); and THE HOLD OF THE WHOLE ROW (4.3, "A service
  writes the change and the root of events"): a put that differs from the row before
  in anything but the change it asks for and the root of events refused, in every
  block; a change that is not the row's as it was numbered for the block it is asked
  in; and the block's number, for that and for whether a change is pending, the
  node's own. That program has none of the three: its check asks whether a change is
  pending with the number the put wrote (`oldNext->blockNum != status.current.blockNum`
  in `verifyStatusChange`), asks nothing of the number of a change, and holds no
  member of the row but the debug status to the row before. Until it does, it takes
  the two puts of 4.3's runs, which the Rust node program refuses; and A STATE
  DELTA'S REMOVAL OF THE STATUS ROW REFUSED where a joiner applies the delta (4.3, "A
  row of a state delta"): that program's check of a delta's removal takes any key of
  the status row's table (`verifyNativeRemovalOfDelta`);
- the limits (4.3, "B2a to B2d" and "Where limits are held"). THE FLOOR OF THE STACK AT
  THE WRITE of a row of limits is WRITTEN in the native node program written in C++ and
  NOT COMPILED (`verifyWasmConfigRow`, `checkStackFloor`, the two floors as the numbers
  48 and 24), in the order and the words of the Rust check, of whose questions it lacks
  the two ceilings of the limits for proofs: that of their pages (512) and that of their
  table's elements (8,192: 4.1, "Tables"), NEITHER BUILT there. Until they are, that
  program takes limits for proofs with more of either, which the Rust node program
  refuses. B2a TO B2d ARE NOT IN IT, nor is the check of the
  limits a header announces, of a snapshot's, or of the node's own state. Until it is
  built, that program takes a put of limits with a stack under the floor, which the
  Rust node program refuses: a block with such a put is refused by the one program and
  taken by the other;
- THE CEILING OF A TABLE (4.3, "Where limits are held"; gofractally/psibase#3399): the
  number is WRITTEN in that program's table of ceilings and NOT COMPILED
  (`vmOptionCeilings` of `PsizamPolicy.hpp`: 65,536 where it was 1,048,576), and its
  check of a row's ceilings reads that table, so the write of a row follows from the
  one number. Two cases of its tests build a module at the ceilings in the belief that
  its table passes a slot of the pool (`VmLimitsTests.inc`: "A module at the ceilings
  that size an instance at once is stored and runs", which still passes a slot by its
  instance's size, and the case after it, of a table larger than a slot against a
  stored artifact) and are to be written again with it, as the Rust test of the same
  was. That program has the fault itself, the same engine and the same slot: until the
  number is compiled, it takes limits above a slot. WHAT IS TO BE DONE THERE, IN THIS
  ORDER: compile the number; run `live_tables` and `live_at_ceilings` of the Rust
  admission's tests against the reference tool of the C++ admission
  (`rust/node/psizam/tests/admission_differential.rs`, whose head says how), which
  compare the two line by line; then DELETE
  `rust/node/psizam/tests/admission-data/recorded/NOT-YET-PRINTED-BY-CPP.txt`, the list
  of the six recorded lines that were set by hand to the Rust admission's word (4.3,
  "Where limits are held"). Until then those six lines are confirmed by nothing of the
  C++ side;
- externref IS IN NO CODE, AND WHAT THE ENGINE WITHOUT A POOL STANDS IN FOR (`claims.md`,
  section 7; 4.8, 39 to 42; gofractally/psibase#3420). NEITHER IS BUILT in the native
  node program written in C++. (1) THE RULE: its admission is to refuse a module that
  writes the type, for every code, a service's as a claim's, at each place the Rust
  admission asks it (`no_externref` of `rust/node/psizam/src/admission/module.rs`,
  whose text lists them), and at once where the type is read, so that both programs
  refuse a module for the same thing where it holds something else to refuse after
  the type. Its cases are the 16 of `vectors/claim-code.json` that the file says
  admission refuses, and the tests of 4.8, 39 and 40. Until it is built that program
  stores and runs code that the Rust node program refuses: a block with a put of such
  code is taken by the one program and refused by the other. (2) THE RECORDED FILES,
  IN THIS ORDER: build the rule; run every live test of
  `rust/node/psizam/tests/admission_differential.rs` against the reference tool of
  the C++ admission, which compares the two line by line; then take the 559 lines of
  this rule out of `recorded/NOT-YET-PRINTED-BY-CPP.txt` (and delete the file where
  the six of the table's ceiling are confirmed too). Until then those lines are
  confirmed by nothing of the C++ side. The engine's corpus lost one function of
  `table.wat` and its call, and its recorded file of that module is the Rust engine's
  word (4.8, 42): it is to be compared again by `live_reference` of
  `rust/node/psizam/tests/engine_differential.rs`. (3) THE POOL: where its pool makes
  no instance that program asks its engine without a pool, whatever the pool said
  (`init` of `ExecutionContextWasmtime.cpp`). It is to ask it for a full pool alone
  (no instance, no memory or no table left), as `ModuleCache::instantiate` and
  `pool_is_full` of the Rust node program do, and to hand on every other refusal of
  a pool as the node's own failure. Among those is a mapping or a change of
  protection that the system refuses a pool: BEFORE, both programs tried once more on
  the engine without a pool and ended the process only if that was refused too; NOW
  the Rust node program makes no second try and ends the process at once, as the
  node's failure, with the engine's words for the system's refusal. A second try
  would be a quiet way round for a machine that is out of mappings or of memory, and
  such a thing is to be said and not worked around: that program is to be narrowed to
  the same, and not to the Rust node program's old shape. With (1) built, no module
  that admission admits
  is known to be refused by a pool for another reason, so (3) changes no answer that
  is known: it is so that such a module, if there is one, is seen and is not run
  outside the pool every time without a word. (4) COMPILED CODE STORED BEFORE THE RULE
  is kept out as of the rule for a claim's code (below): the Rust node program's
  number is 3 with this rule;
- NOTHING AN AUTHOR WRITES IN A CUSTOM SECTION REACHES THE COMPILER (`claims.md`,
  section 7; 4.8, 43 to 45; gofractally/psibase#3420). NOT BUILT in the native node
  program written in C++, which hands its compiler a module as its author wrote it,
  with the node's two sections after it. So that program refuses, in its compiler's
  words, a claim whose code has a section named `webidl-bindings` or
  `wasm-interface-types`, or an author's own `psizam.stack-costs` of another length
  than one cost for each function, where the Rust node program accepts the claim; and a
  block that holds such a claim is taken by the one program and refused by the other.
  The piece: where that program makes a module ready for its compiler (the costs and
  the word to hold the start function back are put after it there), every section of
  id 0 is to be left out first, whatever its name, but `psizam.execution`; every other
  section stays as it is and in its place. In ONE place that every road to its compiler
  passes, for a claim's code and for a service's, with a test that no road goes round
  it. Its cases: the first 27 modules of `vectors/claim-code-run.json`, each accepted
  with the count the file states, and the Rust tests of 4.8, 43 to 45. TWO THINGS OF THAT
  PROGRAM TO SETTLE WITH IT: its engines for the debugging of services read the names of
  functions and debugging information out of those sections
  (`libraries/psibase/native/tests/psizam-debug-service.wasm` and
  `psizam-debug-dwarf-service.wasm` are its test modules for it), and under this rule
  they are handed none; the Rust node program has no such engine, so nothing is lost
  there. And its store of compiled code is to be keyed anew where the rule is built
  (the Rust node program's number is 4 with it);
- THE RUN OF CODE THAT DECLARES THE ONE-PAGE PROFILE (`claims.md`, section 7; 4.8, 46 to
  48; gofractally/psibase#3420). Nothing is known to differ between the two programs,
  and nothing is asked to be built: the rule is what the engine both run does, and what
  each program's check of a span does. NOT YET HELD in the native node program written
  in C++: it reads no file of run cases. It is to be held to the 54 modules of the
  profile in `vectors/claim-code-run.json`, a claim's code in both forms of the
  profile, each accepted with the count the file states or refused. Three things that
  nothing compares yet: (1) the engine's corpus records a service of the profile the
  same in both programs for the form with pointers of 32 bits alone
  (`rust/node/psizam/tests/corpus/host-memory16.wat`, the `host` group); the form with
  pointers of 16 bits has no such record, and the engine's own document of the profile
  speaks of conversions of a pointer of their own for a call to the host, so that
  program's side of a call to the node is to be shown for that form: an address is
  handed over whole, and the address 65,536 is no byte of the memory. (2) That
  program's admission is shown to hold the offset of a load of integers and of an
  atomic load to 65,535 in such a module (the probes), and is not shown for a vector
  operator: 4.8, 48, has the fifteen operators, and such a module is to be refused by
  admission there too, before its compiler says so in its own words. (3) Where that
  program runs code on an engine of psizam's other than this one, each of the cases
  holds there as well: the bytes above the page are state that a run writes and reads,
  and an engine that kept fewer of them, or cut an address elsewhere, answers another
  way;
- `Transact::signingHead` (4.2, "The head a signer reads"): WRITTEN, NOT COMPILED OR RUN
  WHERE IT WAS WRITTEN (gofractally/psibase#3467). The C++ build reads the row
  (no row: the default record) and answers the pair in force for the block its answer
  names, chosen after the block is, as the Rust build does. The tester's test
  `a_test_signs_under_the_pair_its_chain_wrote` compares the pairs of the two heads
  (4.1, "Who asks the table"); STILL TO DO there: a transaction signed for the chain's
  own answer. The door for a
  sign-in (`RTransact`, 3.5) needs no change of its own for it: it takes its pair from
  this answer, and with the row read a sign-in is held to the pair in force for the
  block the node's answer names, which is what a signer who asked that node was told;
- `Transact` (4.7): WRITTEN, NOT COMPILED OR RUN WHERE IT WAS WRITTEN
  (gofractally/psibase#3467). The C++ build reads the budget and hands `useCpuSys` the
  gas the transaction states, where it handed 0, with a test of its own that holds the
  argument on the default chain (4.7, at its end).
  (`VirtualServer` has one build, and nothing of it is left to do in C++: its header
  declares the third parameter and the rate's action already);
- the checkers the C++ services build are other code than the Rust builds measured here,
  with other ids: what each uses is to be measured as 4.1 does before a signer is told
  what a check by them needs;
- the numbers (4.1, "The numbers"): the C++ library's signers state one figure for every
  check (`signatureCheck`) where they are to state the need of each claim's verifier: the
  four figures of 4.1 and the one rule that makes a need of each (13/10 of the figure, up
  to a multiple of 500,000), so that both libraries state the same. (MENDED,
  gofractally/psibase#3416: the C++ library's default `setup` was 100,000 where the rule's
  is 1,000,000, so its `Transact`, the one in the packages, told every signer a setup that
  is a tenth of what a node holds each claim to on a chain with no row. NOTHING THAT IS
  TAKEN NOW WAS REFUSED FOR IT, BY ARITHMETIC ON THE FIGURES OF 4.1 AND NO RUN: a signer
  that read that head stated 900,000 too little of setup for each claim and, where it
  states pages, 225,000 too little for the one page each of the four standard checkers
  holds, and the room the rule gives a need (4,535,153 at the least, for a K1 check)
  covered both, as the one figure by count did for the K1 and R1 checks it covers. THE
  OTHER WAY, THE MOST CHECKS ONE TRANSACTION CAN STATE FELL TO THE RULE'S COUNTS: 226 of a
  K1 signature where that head let a signer state 240, 114 of an R1 one where it let 118,
  84 by count where it let 85 (25 of a P-384 one and 3 of a BLS one either way). The
  default pair is the rule's in both libraries now. What stayed was the bullet on
  `Transact::signingHead` above: the C++ build did not read the row, so a chain that
  wrote a pair of its own was still answered the default one by it, until the change
  that bullet names.)

- COMPILED CODE STORED BEFORE THE RULE OF WHAT CODE NAMED BY ITS ID MAY HOLD IS KEPT OUT
  (the first bullet of this list is the rule). A module found in a store of compiled code
  is loaded without being judged again, so a store filled before the rule can hand a node
  the compiled code of a module the rule refuses. The Rust node program keeps it out by a
  number in the key of everything it stores, moved where what is admitted changes
  (`ARTIFACT_REVISION` of `rust/node/psizam/src/engine/config.rs`: 2 with the rule, 3
  since no code holds externref, and 4 since the compiler is handed a module without
  its author's custom sections). NOT
  BUILT in the native node program written in C++: where it builds the rule, it is to
  move the part of its own key that says what it admits, or begin with an empty store, so
  that nothing compiled before the rule is loaded after it.
- `verify-br1` AS THE C++ SERVICES BUILD IT TODAY IS REFUSED BY THAT RULE (`claims.md`,
  section 7): the module holds three locals of the type v128 and 78 vector operators, the
  compiler's own, because the C++ build of services asks for vector instructions. It is
  refused at the type of the locals, which is read before any operator; the operators
  would be refused too. THE RULE IS UNCHANGED; the build stops asking for them
  (gofractally/psibase#3410). So with the rule built, the native node program written in
  C++ refuses every claim that names `verify-br1` from a set of packages built before that
  change, as the Rust node program does: that is the rule and no fault of it, and a check
  by `verify-br1` under the rule needs the module built after the change.

## The whole hash: a claim names its code by all 32 bytes

DECIDED BY THE OWNER ON 27 DECEMBER 2026, AND BUILT IN PART. This is the text it is built
from, tests first. BUILT: the Rust node finds a claim's code by its 32 bytes and keeps no
table 31 (H.3, H.4), and the Rust library and the library written in C++ have the claim of
32 bytes and the action by hash (H.2, H.5). OWED: the rest of this set's own order (H.9),
and the half of the node program written in C++, which a builder of its own builds
following the Rust node (`cpp-follows.md`); it owes nothing for table 31, which it never
kept. It stands before step 5 because step 5 is built on it: no part of step 5 is
built on an 8-byte id, and step 5 was read again against this section (its first lines say
what that struck). Steps 3 and 4 above describe the code as it stood,
by id; H.6 says what each of their parts becomes. What this section says of the code as it
stands was read in the tree it stands on; where a statement rests on a search, on the text
above or on the second reading of step 5, and not on a function's body read for this
section, it says so.

MENDED AFTER THE SECOND READING OF THIS SECTION, each where it stands. Three rules were
given and are written in as rules: code named by its hash is told nothing of who called
it and no name, in all four places and at the root (H.5); no text and no name keeps the
word "id" for code (H.7); the entry action is formed in one place for each node program
(H.5). With them: the key of a run's instances, the doors this section had missed, and
every place that forms the entry by hand (H.5); the 32 bytes of a call, counted (H.5);
the third loader of snapshots, the C++ sources that stop compiling, the node program
written in C++, which shares the claim's struct, and the files no compiler reads, with
the width counted again (H.9, H.10); where the list of a producer's check comes from,
and which profile listed code has from Hc to 5c (5.3). "(second reading)" marks what was
taken from either reading and not read again.

MENDED AGAIN AFTER A NARROW READING OF THOSE MENDS, each where it stands. Four rulings
came with it and are written in as rulings: the rules the node program written in C++
shares with other users ask by hash there, in the width landing (H.9); `rust/psicl`,
which is compiled with the tool, changes in that landing by its keeper's commit (H.10);
the width lands as one set with the other keepers' commits in it, held by the check
(H.9, H.10, H.11); and the check fails on every old name and on the words that say "id"
of code (H.7, H.10). With them: a key at rest names the key's type and no code, and
keeps its bytes (H.2); what becomes of the provers' fixtures (H.10); in which of two
steps C1 of 5.4 lands (H.9, 5.4); what the making of the vectors turns red, and what of
it lands when (H.9); the width counted a third time (H.9).

Why. An id is the first 8 bytes of a hash, and code whose hash begins with 8 GIVEN bytes
takes about 2^64 tries of SHA-256 to make, divided by the number of codes aimed at (3.1):
money, and not a wall. Under the binding of 3.1 whoever stores such look-alike code first
has the id for good, and the chain can never store the code it was made to look like. So a
given checker could be kept off a chain for the price of the tries and of one code row,
and two chains could be kept apart for good. With the whole hash there is no id to take.
Code that answers to a given hash is a second preimage of SHA-256.

THE RULE THAT DECIDES EVERYTHING BELOW: NO PLACE FINDS CODE BY A SHORT NAME. Not a claim,
not a call, not a row, not a list between two chains. H.5 is where that rule costs
something, and it is the part to read first.

It lands on `bytemaster/next`, and nothing of it goes to head without the owner's word.
No chain exists: nothing old is read beside the new, in no place and for no stretch.

### H.1 What changes

| | Today (read) | With this change |
|---|---|---|
| The first member of a claim | 8 bytes: a code id in a transaction's claim, an account's number in a producer's | 32 bytes: the hash of the code, in both |
| A packed claim | `0c000000`, the 8 bytes, `0c000000`, `rawData` | `24000000`, the 32 bytes, `24000000`, `rawData`: 24 bytes more |
| "No code" | 8 zero bytes | 32 zero bytes |
| How the node finds the code of a transaction's claim | the id's row of native table 31 gives a hash; then a row of table 3 of that hash | a row of table 3, by the claim's own 32 bytes (H.3) |
| Two codes under one name | kept apart by table 31: the second is refused for good | cannot be: the name is the hash |
| Native table 31; check 7a of a code row; their two refusals; the three row checks of a state delta | there | gone (H.4) |
| How an action names code (the entry of a claim's code, a call by verify code, a service's question, a posted run) | `service` is the code's id as a number | `service` is 0 and the code's hash is the first 32 bytes of the action's data (H.5) |
| What code named by a claim is told | its id, as the `service` it is entered under; a code that verify code calls, its caller's id as `sender` | no name of its own and nothing of who called it: sender 0 and `service` 0, wherever it is entered (H.5) |
| A key stored with its checker (`auth-sig`, `auth-multi`) | 8 bytes beside the key | 32 bytes beside the key |
| The node's list of key checkers (`GET /common/checkers`) | 16 bytes an entry | 40 bytes an entry |
| The consensus record, and every header that carries one | claims of 8 bytes; `aggregateFinality` 8 bytes | claims of 32 bytes; `aggregateFinality` 32 bytes |
| Between two chains | the id on trust, and the hash compared afterwards (5.6 as it stood) | the hash, and nothing beside it (5.6) |

What does not change: what a key signs; the header's 13 bytes; code stored compressed and
known by the hash of the compressed bytes; the code's row and its checks 1 to 7 and 8; who
keeps a code's bytes stored (`setcode`'s hold, 3.3); the pair of a key and its checker in an
auth service; the flag `isVerify` and what it is for; the one profile; every rule of the
budget (step 4); the node's calls, of which there are 41 before and after (42 since
`getCalledServices`, which is no part of this change). Each rule is
read with "the code's hash" where it says "the code's id". One count moves under a rule
that stands: a call by verify code hands 32 bytes more, and they are counted as copied
bytes (H.5).

### H.2 The claim, in bytes

```
Claim      = verifier 32 bytes, rawData bytes
packed     = 24000000 | verifier | 24000000 | rawData
             36 as a u32: the size of the fixed part (the 32 bytes and one 4-byte offset);
             the 32 bytes; 36 as a u32: where rawData begins, from the fixed part's start;
             rawData, to the end
VerifyArgs = signedHash 32 bytes, claim, proof      packed as before, around the new claim
```

`verifier` is a `codeHash`: the SHA-256 of the code as it is stored, the compressed bytes
(`claims.md`, section 5). The packing is the one every record has; nothing in it is new. It
was read: an array of 32 bytes is a member of fixed size and packs as its bare bytes
(`rust/psio/src/pssz.rs`, the packer of `[T; N]`, at the pin of `external/psio`), as
`codeHash` does in a code row, and `claims.md`, section 2, lays today's claim out the same
way around its 8 bytes. The first vector (H.8, 1) holds both libraries to it. A transaction
with one claim is 24 bytes longer, and a consensus record 24 bytes longer for each claim it
holds and for `aggregateFinality`.

WHAT A READER TAKES. RULED on 27 December 2026, after a run of every shape
(`rust/psibase/tests/claim_shapes.rs` pins the run). The form above is the PLAIN form, and
whoever forms a claim forms that one. A claim is READ by the format's own reader of a
record, which is the one reader at all three doors: of a transaction before a claim is
checked (`read_transaction`), of the record that is pushed, and of a transaction in a
block that comes from a peer. The rule is the format's, for a record that gains members
(PSSZ: `external/psio/docs/pssz-optional-evolution.md`, lines 5 and 9; `pssz-spec.md`, 7.3
and 7.4), and this text adds nothing to it and takes nothing from it:

- UNDER 36 the fixed part is refused, and the claim is never read as a shorter one: a size
  that ends inside a member (`pssz: header cuts a known field`: 12, the form before the
  whole hash; 13; 35) and a size that ends before a member begins (`pssz: required record
  field missing`: 0; 32);
- AT 36 the offset is 36 (any other: `pssz: invalid record payload offset`), `rawData`
  begins at once after the fixed part, and every byte after it is `rawData`;
- OVER 36 the fixed part grows only by whole places of 4 bytes (37, 38, 39: `pssz: partial
  unknown optional slot`), each an offset, in order: the offset of `rawData` is the size
  of the fixed part itself, the next place says where `rawData` ends, and the bytes from
  there on are DROPPED by this version.

So one claim (the hash and `rawData`) has more than one byte string. That is sound for the
reason `header-v2.md` gives for the inside of a transaction ("What L3 does not reach"): the
id and the signatures are over the bytes as they are sent, so two byte strings are two
transactions and nobody but the signer can put such bytes there; a claim's code is shown
the hash and `rawData` as before, and never the dropped bytes. A RULE OF EXACTNESS FOR THE
INSIDE OF A TRANSACTION WAS WEIGHED AND NOT TAKEN: it would be a consensus rule of its own
on every record a transaction holds, apart from the format's design, for no gain. The old
form can still never be read as the new: 12 is under 36. The cases are `refused` and
`takenLonger` of `signed-transaction.json`. The library written in C++ has the same frame
in the same words (`external/psio/cpp/include/psio/detail/pssz_record_layout.hpp:74-113`;
read, nothing compiled), and none of its tests reads either member yet (`cpp-follows.md`).

ONE FORM, FOR A TRANSACTION'S CLAIM AND FOR A BLOCK'S. The struct is one, and in both its 32
bytes are the hash of code, or 32 zero bytes. They are never an account's number, in no
commit (H.9 says how the build keeps to that).

- **A transaction's claim** holds the hash of code the chain HOLDS: a row of stored code
  which the chain runs (H.3), under whichever account or none. `rawData` is what is
  claimed: for a signature, the key.
- **A block's claim** is a producer's `auth` or its `finality` in a consensus record. It
  holds the hash of LISTED code: the `codeHash` of an entry of `vmType` 0 of `services` of
  the same record (5.2). `aggregateFinality` of the record is the bare 32 bytes of such a
  hash, where it was 8 bytes (`rust/psibase/src/block.rs`: an optional account number
  before, an optional hash now).
- **32 zero bytes name no code.** A producer without a key has such a claim, with the empty
  proof (`header-v2.md`, L4, whose name and whose refusal keep the words "names no
  service" from when a claim named an account); a transaction's
  claim of 32 zero bytes is refused (V1). No rule keeps code from having that hash and none
  is needed: check 3 of a code row holds `codeHash` to the SHA-256 of the row's code, and
  bytes that hash to zero are not to be had.
- **No part of the 32 bytes is a name.** No place compares, stores, sends or looks up a
  prefix of a hash in place of the hash. A page may SHOW a hash shortened to a person;
  what a person pastes, a program sends or a row holds is the 32 bytes.

In JSON `verifier` is the 32 bytes as 64 hex digits. THE MEMBER'S NAME: the design's name is
`verifier`. It was `service`, typed as an account number (3.2), and is renamed `verifier`
in the landing that widens it: every line that reads it changes then anyway, and a member
named `service` that holds a hash would be read as an account by the next reader. The Rust
library has it so now; the service library written in C++ has `service` until it is
widened (H.5). (Ours, and settled here.)

THE RENAME IS OF `Claim` ALONE. `ClaimKey` IS NOT A CLAIM, IS NOT WIDENED AND IS NOT
RENAMED. It is the form of a KEY AT REST, with the private key in `rawData`
(`rust/psibase/src/block.rs`; `block.hpp` of the library written in C++; read): the `key`
lines of a node's options file are written from it (`rewrite_keys`,
`rust/node/psinode-options/src/config.rs`), `--key` and those lines are read as it
(`prover_from_key_option`, `rust/node/psinode-prover/src/software.rs`:
`{"service":"verify-k1","rawData":..}`), and `get_claim_keys` gives it. Its first member
names THE KEY'S TYPE AND NO CODE: the word is the account name the type's standard checker
has, and it is read to choose how the key signs (`signing_type_verified_by`,
`verified_key_type`) and for nothing else. A key file with a hash in it would be tied to
one stored module of one chain, could not be read before a chain is at hand (the boot),
and would stop being read when that chain replaced its checker. So a node's options
file, `--key`, and the node's call for its keys keep their bytes; nothing copies that
member into a claim; and what forms a claim reads the hash on a chain (5.5). THE OTHER
WAY, a member of its own name (`keyType`) so that no `service` is left beside a
`rawData` anywhere, was weighed: it changes every node's options file and both node
programs for a word, and is not taken. Its cost is in the check of H.10, which must be
told by file where such a pair is a key and may stay. (Ours, and settled here.)

### H.3 How the node finds the code

```
codeByHashTable = 3          database `native`, objective
key (37 bytes)  = 0003 | 00 | codeHash (32) | vmType (1) | vmVersion (1)
                  the table (a u16) and the index, most significant byte first
```

THE CODE A HASH NAMES is the first row in key order whose key begins with these 36 bytes:
`0003 | 00 | the hash | 00` (the table, the index, the 32 bytes, `vmType` 0). The key's last
byte is the version the row was stored under, and it decides nothing (3.2, "One profile").
That is so as built for a transaction's claim: the row the node runs by is made up with
version 0 whatever the stored row's version, and the module's key is made from it (read:
`code_of_id` and `get_code`, `execution_context.rs`). For a block's claim it is so from Hc
(5.3, "Which profile").
Where several rows are there, one hash under several versions, they hold the same bytes,
because check 3 holds each row's hash to its code. No row: the chain does not hold that
code. This is V3 as it stands (read: `code_of_id`, `execution_context.rs`), with one
change: the 32 bytes are given, where they were what table 31 held for 8 given bytes. It is
read from the state every time, and no value is copied.

ONE LOOKUP, ON THE STATE THE ASKER STANDS ON:

| Who asks | The state |
|---|---|
| the check of a transaction's claim, and every code that check calls | the chain's state at the start of the block (3.2) |
| a service that has code asked, and every code that question calls | the state the service runs on, as it is at the call (3.5) |
| the check of a producer's claim, and every code that check calls | the state the check is handed (5.3): an auth state, which holds the code of the list's entries under this same key. THE LIST IS ASKED BEFORE THE STORE, for the claim's code and for every code it calls (P1 of 5.3, C1 of 5.4): one caller hands the chain's whole state today, where a lookup alone would find every stored code (5.3) |

The check of one claim of a transaction, in this order (3.2's table, read again):

| # | Check | Refused with |
|---|---|---|
| V1 | `verifier` is not 32 zero bytes | `a transaction's claim names no code` |
| V2 | GONE: there is no binding to ask | |
| V3 | a row of stored code of that hash with `vmType` 0 is there, as above | `the claim names code this chain does not hold` |
| V4 | the module is loaded, under the limits for proofs | what admission refuses any code with; the tail-call text |
| V5 | it is run and returns the one byte `01` | the checker's own abort text, or `the claim's code did not accept the proof` |

V1 and V3 are made in every check and by every way into it, as V1 to V3 are today. The
numbers V3 to V5 are kept, so that what points at them still points.

OWED AT V4, and said by the second reading of step 5: whether code may run is judged before
it is compiled. What ADMISSION refuses, refuses the claim. A failure of the step that
compiles what admission took is a failure of the node's own and says nothing of the claim,
since compilers differ by node and by engine. 4.3 counts both as V4's refusal today (line
19 of its table: "refused where it is compiled ... or by the compiler"); the sentence is
written there and in 3.2 with the width landing, and 5.3 has it for a producer's claim (P3).

### H.4 What leaves, and what it takes with it

- **Native table 31, whole** (3.1): `codeIdTable`, `CodeIdRow` and its key; the binding at
  a code row's put (check 7a of `claims.md`, section 5) and at the first block; "Removing
  a code row leaves the binding"; the row in a state delta, with its three checks; the row
  in a snapshot; the line that storage billing counts nothing for it. A node then does not
  know the table. A service's put there, and a row of it in a state delta, is refused as
  every table a node does not know is (`Unrecognized key in nativeConstrained`; INFERRED
  from 3.1's fourth test, which says a node without the table passes it).
- **Five texts**: `the code's id is zero, which names no code`; `the code's id is bound to
  other code`; `CodeIdRow has invalid format`; `CodeIdRow has incorrect key`; `CodeIdRow
  has incorrect codeId`.
- **In the library** (`rust/psibase/src/claims.rs`, `native_tables.rs`):
  `claimed_code_id`, `bind_code_id`, `CodeIdRefusal`, `CodeIdRow`, `code_id_key`,
  `CODE_ID_TABLE`. `CodeId` and `code_id` LEFT LAST, with the signers, the testers, the
  tools and the scripts of Hc (H.9): they stayed until the plugins and the tests that
  still called them were turned (the last was the admin page's wasm), and found no code
  for a node meanwhile. BUILT: the library has neither. `key_claim` stays and takes a
  hash. **In the node**:
  `code_of_id` becomes the lookup of H.3; `code_id_of_number` goes (H.5); `bind_code` and
  its two callers go.
- **Of the node's shortcut** (3.2; 4.5; read: `claim_memory.rs`, which keeps each called
  code as its id and the hash the id named): what is kept for a called code is its hash.
  "HELD IS ASKED, NOT BOUND" has nothing left to tell apart and stays as "held is asked":
  for each code a run called, whether a row of that hash is there now. The cases of a
  called id bound to nothing on the block's fork, and of one id naming other code on
  another fork, are gone: a hash names the same code on every fork.
- **The vectors.** `code-id.json`: `ids` loses its `codeId` and keeps name, code and hash;
  `binding` and `table` go; `entry` is written again (H.5). What is left is written as
  `code-hash.json`, by `claim_vectors.py`, and `code-id.json` is removed (the name is ours).
  `checkers.json`: 40 bytes an entry. And every file that holds a packed claim, a packed
  consensus record, or the id of a block after a first block that bound ids, is made again
  by its own maker (H.10).
- **What 3.1 gave is given by the hash itself**: no two different codes that a chain ever
  stored answer to one name. Its paragraph on what it costs to stand in the way goes with
  it, and so does 3.3's "Not settled for 4" (by the second reading; not read again here).

The first block leaves no row of table 31, so every block id after it is another, as it
was when the table came (3.1's last paragraph): the captures and reference files that hold
such ids are made again.

### H.5 A call, and every other action that names code: the 32 bytes ride in the action

THE POINT THAT DECIDES THE REST OF THIS SECTION AND OF STEP 5. The claim is not the only
place where 8 bytes name code. An action's `sender` and `service` are 64-bit numbers, and
today a code id rides in `service` in four places (read: `exec_root_called`,
`exec_verify_call` and `exec_called_action` of `transaction_context.rs`; `call_impl` of
`native_functions.rs`; `get_code` of `execution_context.rs`; `run_queue.rs`):

1. the action the node enters a claim's code with (`make_verify`: `sender` 0, `service` the
   id, `verifySys`), which is also what a trace shows and what a token of the node's
   shortcut is made over;
2. a call made by verify code: `call` with `service` the callee's id and `sender` its own;
3. a service's question: `call` with `flags` 3 and `service` the id (3.5);
4. a posted run in the mode `verify`, whose row holds such an action (the node-local
   service `x-run` writes the row; read: `packages/local/XRun/src/XRun.cpp`, and
   `run_queue.rs`, which runs it). SINCE 4.5 HOLDS A PRE-CHECK TO ITS BUDGET `x-run`
   writes no such row: it posts one row for a pushed transaction, which holds the
   transaction, and the node forms each claim's action itself, by `make_verify_of`, as
   at a block. The node runs a row in the mode `verify` that is written all the same,
   by this rule.

THESE FOUR ARE NOT ALL. Beside them the number is read where NOTHING IS ENTERED: a run
keeps its instances by it, three lookups find a claim's code by it and run nothing, and
two more doors reach the root (the tester's call and the replay tool). And the entry
action is formed by hand in more than a dozen places. "The key of a run's instances",
"The doors" and the table of hand-formed entries, below, have each.

A hash does not fit a number. And 8 bytes cannot be left there: to find code from 8 bytes
the node needs table 31 again, or a rule that picks one of several stored codes whose
hashes begin alike, and then whoever makes look-alike code which that rule picks answers
in place of the code that was meant. Everything struck from 5.6 would come back, one call
further in.

**Two forms keep to the rule that no code is found by 8 bytes.**

FORM A: THE CALLEE IS AN ACCOUNT, RESOLVED IN THE LIST IN OFFICE. A call by verify code
keeps `call` as it is, `service` being an account's number; the node finds the entry of
that account in the consensus record's `services`, which ties it to a whole hash, and runs
the code of that hash. A transaction's checker may then call listed code only.

FORM B: THE CALL CARRIES THE CALLEE'S 32-BYTE HASH, and the node finds the code by H.3.

What each does:

| | Form A: an account, by the list | Form B: the hash, in the call |
|---|---|---|
| New in the node's interface | nothing for a call by verify code. But a SERVICE'S question (3.5) cannot go by account: a key is stored with its checker's code, which need not be what any account holds now. So the 32 bytes must ride in a call in any case | the same carrier, used by verify code too. Nothing more |
| New in the node | a lookup that no run has today: for each call of a transaction's checker, the status row's record at the start of the block, its list searched by account (in office, and pending where a change is). The listed mode has a code row by account in the auth state (read); a run on the chain's state has nothing like it | none: the lookup of H.3, which the claim's own code is found by |
| The node's shortcut (3.2, 4.5) | a token commits to what the list said of each called account, and the list changes at block ends: every change of the list makes the tokens of runs that called stand for nothing | a token commits to the hashes called; "held" is asked. Simpler than today |
| A transaction's checker | calls listed code only. A checker that has a helper of its own needs the helper listed: a change of the consensus record, which waits for the producers (`claims.md`, section 1, says an upload is an ordinary `setCode`: no longer so for such a checker) | calls any code the chain holds, as today |
| 5.6, the tie between chains | `verify-rly` on B cannot read B's list, so it cannot find B's account for a hash of A's. The claim must carry pairs of B's account and the hash, the chain service must hold each pair to B's list in office, and B must LIST every checker A's producers use: a change of B's consensus for each. A checker stored on B by a third party serves nothing (test 31 of 5.10 falls) | `verify-rly` calls the hash A's record names. What answers on B is code of that hash or nothing. No list, no comparison, no second check |
| 5h, what a checker calls in its turn | comes back whole, in another dress: a callee is an account's NAME, and a name means what each chain's list says. A checker of A's that calls `helper` reaches, on B, B's account of that name. So every account a checker of A's may call must be listed on B under the same name with the same code, the claim must name them, and the service must compare | struck whole: a callee is a hash wherever the caller runs |
| `verifiers`, the list in the relay's claim | stays, as pairs, and is the tie again, with its bound of 16 and the rule that it be exact | no longer a tie. It leaves the claim and the channel's row (5.6) |
| 5l, a channel follows a new checker | only after B's authority has listed the new checker | follows by itself where B holds the code. No step |

PROPOSED: FORM B, AND THE HASH RIDES IN `call` ITSELF. It is the form with the least new
surface, for three reasons that the table has. The carrier of 32 bytes is owed to a
service's question whichever form verify code gets, so form B adds nothing beside it,
while form A adds a second way of finding code, a new lookup in every run of a
transaction's checker, and a harder shortcut. Form A puts the names of one chain's
accounts between two chains, and brings back for accounts every comparison that the hash
was decided to remove. And form A takes away what the set gave: a checker that anyone
uploads, with no word of the producers.

**The one rule: an action by hash.** Wherever an action names CODE and not an account, the
action AS IT IS ENTERED is:

```
sender   0
service  0
method   the action of the code
rawData  the code's hash, 32 bytes | the arguments
```

The node finds the code by the first 32 bytes of the data (H.3). That is all four places,
and the root of every run in the mode `verify`.

CODE NAMED BY ITS HASH IS TOLD NOTHING OF WHO CALLED IT, AND NO NAME OF ITS OWN: sender 0
and `service` 0, in all four places and at the root. For a service's question it is what
is built today under `flags` 3: the node sets the sender to 0 before it enters the code,
whoever asked and as whomever (`exec_verify_call`,
`rust/node/psinode-native/src/transaction_context.rs`: "Entered as a claim's code is: by
nobody"). THE PIN is the test `the_code_a_service_asks_sees_no_sender_and_its_own_id`
(`rust/node/psinode-native/tests/native_functions.rs`; read): the callee returns the three
words it was entered with, and the first is 0 for an asker that names itself and for a
privileged asker that names another account. With this change the same holds of the
second word, where the code was handed its own id, and of a call by verify code, where a
callee was handed ITS CALLER'S id as its sender (place 2 changes here; places 1 and 3 had
sender 0 already). The test is written again as "no sender and no name", and expects 0
and 0.

WHAT A TRACE RECORDS, AND WHAT THE CODE IS HANDED. Today one value is both: the action of
an `ActionContext` (`action_context.rs`; read) is what a trace copies and what the code
reads as its current action, and the entry is given that action's three words and its
`rawData` (`ExecutionContext::run`, `execution_context.rs`; read). With this change they
are two values:

- THE TRACE RECORDS THE ACTION AS IT IS ENTERED: `sender` 0, `service` 0, the method, and
  `rawData` with the 32 bytes before the arguments. So a trace names the code that ran. A
  token of the node's shortcut is made over that same action (`VerifyTokenData.action`,
  `run_queue.rs`; read), and a posted row holds it.
- THE CODE IS HANDED the three words 0, 0 and the method (and `start` 0), and as its
  current action `sender` 0, `service` 0, the method, and as `rawData` THE ARGUMENTS: the
  bytes after the 32. A checker unpacks its arguments as it does today and reads no hash
  before them.
- What a caller WRITES in a `call` is a third thing only in place 3: a service writes its
  own account as `sender`, as in every call it makes, and the node hands on none of it and
  records none of it (the trace of the pin above shows sender 0).

THE ROOT HAS A RULE FOR `service` AND FOR `sender` TOO. Today the root of a run in the
mode `verify` reads `service` as the id and never asks `sender` (`exec_root_called`,
`transaction_context.rs`; read), so whatever a door hands it as a sender reaches the code.
With this change the root refuses, before V1 and before anything is counted or loaded, an
action whose `service` is not 0 (`an action that names code by its hash has service 0`),
whose `sender` is not 0 (`a verify run has sender 0`), or whose data is shorter than 32
bytes (`an action that names code has the code's 32-byte hash before its arguments`). The
root of the listed mode is the same function and has the same rule.

The four places:

1. **The entry of a claim's code.** Formed in the one place below: `sender` 0, `service`
   0, `verifySys`, and as data the claim's `verifier` followed by the packed `VerifyArgs`.
   The hash is there twice, before the arguments and in the claim inside them: 32 bytes of
   a trace, paid so that the entry is found as every other action by hash is.
2. **A call by verify code** (3.2, "What it may call"): `call` with `flags` 0, `sender` 0,
   `service` 0, the callee's hash before the arguments. The checks keep their order: the
   stack and the call depth; the flags; the sender; `service` 0 and the 32 bytes; the
   count; then the callee found by H.3 (`verify code calls code this chain does not
   hold`), loaded by V4, run under the same rules. A callee that aborts refuses the claim.
   (Where two of these fail in one call, which text comes first decides no state: the
   text of a failed call is in no block. No test holds the order of two.)
   A `sender` other than 0 is refused by the rule of every call, in today's words
   (`service is not authorized to call as another sender`; `call_impl`,
   `native_functions.rs`; read): the caller's own number is 0, since it has none.
3. **A service's question** (3.5): `call` with `flags` 3, `service` 0, the hash before the
   arguments, and as `sender` the asker's own account by that same rule. Every rule of 3.5
   stands: where it may be made; new instances for each such call; an abort made by the
   code is an answer; what the node refuses inside ends the asker's run; counted and held
   to `limit - setup`; the two counts.
4. **A posted run in the mode `verify`**: its row's action is an action by hash, and the
   root's rule holds it. Its writer was read ("The doors", below).

THE 32 BYTES OF A CALL ARE COUNTED. A call's arguments are counted as copied bytes before
they are read, one unit a byte (`charge_copied(cx, args.len)` in `call_impl`,
`native_functions.rs`; `BYTE_COPIED`, `rust/node/psizam/src/engine/config.rs`; read). So
each call by verify code counts 32 units more than the same call by id, at the same place
on every node, and a run's use moves by 32 for each call it makes. In the one measured run
that calls (`the_relays_shape`, 5.7) that is 96 units beside 39,240,174 for 3 signatures,
and 480 beside 196,047,153 for 15. No rule of the budget moves. The counts that tests pin
are measured again with the checkers (H.6), and the node program written in C++ owes the
same 32. THE BYTES OF THE ENTRY ARE NOT COUNTED for a claim's code: where an entry is
handed its arguments only an index service pays for them (`ExecutionContext::run`,
`execution_context.rs`; second reading, and read). But the code's own `psibase_alloc` is
asked for the length of what it is handed. So THE 32 BYTES ARE TAKEN OFF BEFORE THE ALLOC
IS ASKED, as "what the code is handed" has it above, or the count of every entry would
move by whatever a module's allocator does with 32 bytes more.

THE KEY OF A RUN'S INSTANCES. A run keeps one instance for each code it has entered, in
two maps keyed by the action's `service` (`execution_contexts` and `alt_exec_contexts` of
`TransactionContextImpl`, `transaction_context.rs`; found and kept in
`get_execution_context`; read). With `service` 0 for every code named by its hash, a
callee would be handed ITS CALLER'S INSTANCE, memory and all, and the program would
compile. So:

- the key of an instance is WHAT NAMES THE CODE: an account's number for code named by an
  account, the 32-byte hash for code named by its hash. The two kinds never share a key.
  So no instance is shared between a caller and its callee, and none between code named
  by its hash and an account's instance, also where an account holds code of that very
  hash;
- the same key is used wherever a run keeps something for each code it entered: the
  counts of 3.2 and 3.5 (the sets of `count_call`, by `service` today), the codes a run
  called (`claim_called_codes`, which go into the token), and "the first code entered is
  the claim's", which is read off the map being empty today. The row the node makes up
  for code named by its hash (`get_code`) has the id as its `codeNum` today, and 0 then;
- the new instances of a service's question (3.5) stay as they are: a map of their own
  for each question, by the same key.

Test 8a of H.8 fails where two codes named by their hashes share an instance.

THE DOORS. Code named by its hash is entered at the root of a run, by a call of verify
code, and by a service's question: three functions of the node (`exec_root_called`,
`exec_called_action` and `exec_verify_call`, `transaction_context.rs`). What reaches the
root:

| Door | Where (read) | Today | With this change |
|---|---|---|---|
| the check of a transaction's claim | `block_context.rs`, by `make_verify_of` | the action of `make_verify` | the same call, and the action by hash |
| the check of a producer's claim | `exec_verify_proof`, `transaction_context.rs`, asked by `VerifyProver::prove` | FORMS THE ACTION BY HAND, with the claim's account as `service` | calls the one place below |
| a posted row in the mode `verify` | `run_queue.rs`; the row is written by `x-run` | the row's action, as written | the same, held by the root's rule |
| the tester's call | `run_action`, `rust/node/psitest/src/host.rs` | runs whatever action a test hands it, under any sender, in the run mode asked, counted as a transaction's pre-check (`count_pre_check`). The run mode `verify` is the mode by id (`db_mode.rs`), and no run mode is the listed mode | the same door. The root's rule refuses what is no action by hash, and tests form theirs in the one place |
| the replay tool | `rust/node/psinode-replay/src/lib.rs` | takes a recorded run for a claim's check where its method is `verifySys` and its sender is 0, and runs it as a pre-check | knows a claim's run by the FORM of its action, `service` 0 and `sender` 0, and not by a method's name: a run of `verifyPop` is one too |

Three places look a claim's code up by the claim's number and run nothing. Each takes the
hash from the claim, or from the action by the one function below: the checks made before
any run (`check_before_runs`, `block_context.rs`); the context of a token, found by
`action.service` today (`run_queue.rs`, `block_context.rs`); and the held copy of the
node's shortcut (`held_copy`, `claim_memory.rs`).

THE ENTRY ACTION IS FORMED IN ONE PLACE FOR EACH NODE PROGRAM, AND EVERY OTHER DOOR CALLS
IT. For the Rust node program, and for everything written in Rust, the place is the
library's `make_verify` (`rust/psibase/src/service_entry.rs`). For the node program
written in C++, and for everything written in C++, it is `makeVerify`
(`libraries/psibase/common/src/serviceEntry.cpp`). Both are there today, and form the
entry by id. TWO FUNCTIONS BESIDE EACH ARE NOT THERE YET AND WILL BE MADE IN Hc, in the
same file of each library: one that will form an action by hash for any method
(`verifyPop`, a test's own), which `make_verify` will call; and one that will take the
hash OUT of an action by hash, which the node's three entries, the token and the three
lookups above will call. They live in the libraries and not in the node programs,
because the testers and the tools need them too. After Hc no other line writes `service`
0 beside a hash, and none reads 32 bytes off the front of an action's data.

BOTH FORMERS WERE LIVE ON ONE NETWORK of the Rust node program: `make_verify` for a
block's check, and the C++ `makeVerify` inside `x-run` for a posted check. The node's
shortcut takes a token only where the two actions are the same bytes. A difference
cost the shortcut and no safety, since the root's rule is the rule. SINCE 4.5 HOLDS A
PRE-CHECK TO ITS BUDGET ONE FORMER IS: `x-run` hands the node the transaction and
forms no action, and the node forms the action of a claim by `make_verify_of` for a
pre-check as for a block. (The C++ `makeVerify` stays the library's, for the node
program written in C++ and the testers.)

WHERE THE ENTRY IS FORMED BY HAND TODAY (a search for `verifySys`, in both languages; each
place read), and the step that folds each into the one place:

| Where | Folded in |
|---|---|
| RUST: `exec_verify_proof` (`rust/node/psinode-native/src/transaction_context.rs`), the listed mode's entry | Hc |
| the tests of three checkers: `service/src/tests.rs` of `VerifyP384` (two), `VerifyFalcon`, `VerifyMlDsa` | Hc |
| the node's tests: `claim_gas_checkers.rs` (and one for `verifyPop`), `native_functions.rs` (two), `system_services.rs`; `rust/node/psitest/tests/run_action.rs` (two) | Hc |
| C++: `libraries/psibase/tester/src/tester.cpp`, which forms the action to compare it with a token's | Hc |
| `XRun::verify` (`packages/local/XRun/src/XRun.cpp`) | Hc |
| `programs/snapshot`: `LightValidator.hpp` (two) and `load-snapshot.cpp` (one) | Hc (H.9) |
| `packages/psibase_tests/test/test_verifier_differential.cpp` | Hc |
| `doc/verify-sig/gen/gen.cpp` and `doc/verify-sig/diff/gen_cases.cpp` | Hc. No CMake file compiles them (second reading: their own shell scripts build them), so no compiler finds them: the pattern of H.10's check does |
| the node program written in C++: `libraries/psibase/native/src/TransactionContext.cpp`, its listed mode's entry | with that program's own half, by its own builder (H.9). Its check of a transaction's claim asks the library for the action (`BlockContext.cpp` :1501); the function it calls is `makeVerifyByHash` now, and the line does not compile until it is moved (H.9) |

A CALL that names code is formed by hand in more places, and each goes through the
library's two functions (`checker_accepts`, and the one for a call by verify code):
`checker_accepts` itself (`rust/psibase/src/verifier.rs`); `callInto.cpp` of the service
library written in C++; the test services that ask (`CheckerAsker.cpp`, and the asker of
`rust/node/conformance`); the relay's checker (`packages/user/Relay/verify/src/lib.rs`,
three calls); and the modules the node's tests write out as text.

NOT IN THE TABLE, AND FOUND BY NO PATTERN: tests that hand a root its `service` through a
helper, with the id as the service (for one, `chain.act(mode, .., "verifySys", ..)` in
`tests/system_services.rs`; second reading). The root's rule refuses each at its first
run after Hc, in words that say why, and that is how the builder finds them.

`x-run`, THE ROW'S WRITER (`packages/local/XRun/src/XRun.cpp`; read). `verify` forms the
entry by hand and posts it in the mode `verify`: it calls `makeVerify`. `post` and
`postFor` take ANY mode and hold the action's sender to the poster's account (`Wrong
sender`), so through them a row in the mode `verify` has a sender that is not 0. With
this change they refuse the mode `verify`, in the service's own words (`a verify run is
posted by verify`; the words are ours): a verify run has sender 0, and `verify` alone
forms one. Behind the service the node's root refuses such a row where it is run, in the
root's words, whoever wrote it. (Only `RTransact` may post at all: `checkAuth`, read.
That it posts a claim's check through `verify` is the second reading's.)

SINCE 4.5 HOLDS A PRE-CHECK TO ITS BUDGET (`packages/local/XRun/src/XRun.cpp`,
`packages/system/Transact/src/RTransact.cpp`, `scheduleVerify`): `verify` takes the
pushed TRANSACTION and posts ONE row for it, in the mode `verifyTransaction`, whose
action holds the transaction's bytes and is not run; `RTransact` calls it once for a
transaction with a claim and not at all for one with none. `post` and `postFor` refuse
that mode with the mode `verify`, in the same words. `x-run` forms no action for a
claim and writes no row in the mode `verify`.

THE SERVICES THE PACKAGE SET BUILDS FROM C++, AND WHAT EACH DOES WITH A CLAIM. READ on 27
December 2026, in the build list and in each source named; NOTHING OF IT IS EDITED OR
BUILT, and no line below was run. DECIDED on 27 December 2026: of the node programs only
the Rust one is built now; a service may be written in C++ or in Rust, and a service
written in C++ follows this change in C++, in this set. So the edits of the table are this
set's, made after the Rust node program: written by reading, and first compiled by the
Linux build. What stays outside is the node program written in C++ with its tester, its
tools and the tests written in C++ (`doc/consensus/cpp-follows.md`).

Of the 68 service modules that the `psibase_package` blocks of the build list name
(`CMakeLists.txt`), six come from a Rust crate: `auth-sig`, `verify-k1`, `verify-r1`,
`verify-bls`, `producers`, `setcode`. The other 62 are compiled from C++ against the
service library written in C++, whose `Claim` holds an account's 8 bytes. (The packages
that cargo builds whole are Rust and are not among the 68.) FOUR OF THE 62 HAVE A RUST
FORM IN THE TREE THAT THE SET DOES NOT PACKAGE: `transact`, `auth-delg`, `auth-any` and
`auth-none` (`packages/system/<Package>/service-rs`). The others of the table have none.

ONE EDIT IN THE LIBRARY REACHES ALL 62, AND THEN ALL ARE BUILT AGAIN. A module built
before it reads a claim by the frame that left: a fixed part of 12 bytes, where the
bytes have 36. By the frame of H.2 a reader takes a longer fixed part as the members it
knows, so such a module takes the first 8 bytes of the hash for an account and bytes 8
to 11 of the hash for the place of `rawData`: it refuses nearly every claim, and what it
does not refuse is not the claim. "Left as it is" says what a chain of the Rust node
program does at that place while the module is one built before the edit.

| File and lines | What is there | The smallest edit | Left as it is |
|---|---|---|---|
| THE LIBRARY. `libraries/psibase/common/include/psibase/block.hpp:96-101`; `:353`, `:361`; `:409` | `Claim` with `AccountNumber service`; a producer's `auth` and `finality`, of that type; `std::optional<AccountNumber> aggregateFinality` | the member is `Checksum256 verifier`, in the struct and in its reflection; `aggregateFinality` is `std::optional<Checksum256>`. `ClaimKey` (`:112-116`) stays | every row below |
| `libraries/psibase/common/src/serviceEntry.cpp:7-14` | `makeVerify` forms the entry with `.service = claim.service` | the action by hash: `sender` 0, `service` 0, the claim's hash before the packed arguments; the two functions of this section beside it | `x-run` has nothing to form an entry with that the root takes |
| `libraries/psibase/common/include/psibase/checker.hpp:46-51`, `:55-61`, `:69`, `:83-95`, `:150`, `:161`, `:175-183`; `claims.hpp:147-192` | `checkerId`; `claimedCodeId`; `keyClaim`, `isCurrentChecker` and the declaration of `checkerAccepts`, each taking a `CodeId`; `checkers()`, an entry of 16 bytes; `CodeId`, `codeId`, `CodeIdRefusal`, `bindCodeId` | `checkerHash` gives the code row's `codeHash`; `claimedCodeId` leaves and a claim's `verifier` is read; the three take a `Checksum256`; an entry of `checkers()` holds the hash, 40 bytes; the four of `claims.hpp` leave (H.4) | the callers below |
| `libraries/psibase/service/src/callInto.cpp:85-113` | `checkerAccepts`: the claim it shows the code holds the id as an account (`:97`), and the call names the id as its `service` (`:111`) | the claim holds the hash; the call has `service` 0 and the hash before the arguments | the node refuses each question, `an action that names code by its hash has service 0`, and that ends the asker's run (3.5) |
| `packages/system/Transact/src/Transact.cpp:1108`, `:1140`, `:1175`, `:1352`, `:1405`; the status row, `:202` and on (`transact`; a Rust form is in the tree) | unpacks a transaction's claims and hands them to the sender's auth service; reads the status row, whose records hold every producer's claim | none in the source: built again. Or the set packages the Rust form | NO TRANSACTION WITH A CLAIM IS TAKEN: its claims are read by the frame that left, and what `transact` hands `auth-sig`, which reads by hash, is refused there. Whether the read of the status row fails every transaction was not established |
| `packages/system/AuthDelegate/src/AuthDelegate.cpp:24`, `:29`, `:171`, `:193`; `packages/system/AuthAny/src/AuthAny.cpp:18`; `packages/system/AuthNone/src/AuthNone.cpp:9` (`auth-delg`, `auth-any`, `auth-none`; each has a Rust form in the tree) | take a list of claims and hand it on | none in the source: built again, or the Rust forms | as `transact`; they agree with it only while both are of one build |
| `packages/system/Transact/src/RTransact.cpp:2280-2290`; `:3830-3833`; `:3984-3985` (`transact+1`, the queue; no Rust form) | hands each claim of a pushed transaction to `x-run`'s `verify`; `checkerId` and `checkerAccepts` for a guest's sign-in; `claimedCodeId` and `checkerAccepts` for the claims of a signed sign-in | `checkerHash` for `checkerId`; `claim.verifier` for `claimedCodeId(claim)`. The calls keep their shape | the pre-check of every pushed transaction is refused (the next row), so nothing pushed over HTTP reaches a block; both sign-ins end with the node's refusal of the question |
| `packages/local/XRun/src/XRun.cpp:57-68` (`x-run`) | `verify` forms the entry by hand, `.service = args.claim.service`, and posts it in the mode `verify` | it calls `makeVerify`; `post` and `postFor` refuse the mode `verify` (above) | every posted check is refused at the root: `an action that names code by its hash has service 0` |
| `packages/user/CommonApi/src/CommonApi.cpp:1159-1176`; `:1245-1261` (`common-api`, `x-common`) | answers `GET /common/checkers` from `checkers()`, 16 bytes an entry; packs a transaction from JSON by the library's declaration | none in the source but the comment's "16 bytes": built again | every signer reads 40 bytes an entry and refuses the answer, so no signer can name the checker of a key that no service has stored (test 15 of H.8); a transaction packed there has its claims in the frame that left |
| `packages/local/XKeys/src/XKeys.cpp:37-43`, `:51`; `include/services/local/VaultSign.hpp:39-46`, `:84` (`x-keys`) | `claimedCodeId`, `isCurrentChecker` and `checkerAccepts` of a claim it is shown; `checkerId` and `keyClaim` for the claim of a transaction the node signs with a key of its own | `claim.verifier`; `checkerHash` | a transaction the node signs itself carries a claim in the frame that left and is refused where it is read; `askAs` ends with the node's refusal of the question |
| `packages/local/XAdmin/src/Handover.cpp:501-510` (`x-admin`, the hand-over) | `checkerId`, and `keyClaim` into the transaction it forms | `checkerHash` | the hand-over's transaction is refused where it is read |
| `packages/local/XSignup/src/XSignup.cpp:2981-2989` (`x-signup`) | `checkerId` and `checkerAccepts` for a signed write | `checkerHash` | the write ends with the node's refusal of the question |
| `packages/system/AuthSig/src/RAuthSig.cpp:51`, `:62`, `:153-159` (`auth-sig+1`, the query side of the Rust `auth-sig`) | its own declaration of the stored rows, `psibase::CodeId checker` in `AuthKey` and in `PriorOwnerKey`; `checkerOf`, which makes 8 bytes of a stored account | both members are `Checksum256`; `checkerOf` leaves. `schema.bin` and `record-pql.json` turn with it (H.10) | it reads rows that hold 32 bytes as rows that hold 8: no stored key is answered rightly |
| `packages/system/Producers/src/RProducers.cpp:19`, `:38-58` (`producers+1`, the query side of the Rust `producers`) | reads the candidates' rows and the records of the status row, each producer with its claims | none in the source: built again | reads each claim by the frame that left |
| `packages/system/VerifyBr1/src/VerifyBr1.cpp:171-174` (`verify-br1`, the one checker the set builds from C++) | unpacks `VerifyArgs` and reads `claim.rawData` | none in the source: built again, and stored under its new hash | it is handed arguments whose claim has a fixed part of 36 bytes, reads them by 12, and accepts no proof |
| `packages/system/Db/src/Db.cpp:271`; `packages/user/Explorer/src/Explorer.cpp:49`, `:209`, `:404`, `:413`; `packages/system/Transact/include/services/system/InclusionProof.hpp:99-101`, `:228-237` (`db`, `explorer`, and the proof that a transaction is in a block, in `transact+1`) | read a block's header, which carries a consensus record where the set changes, and make its id or hold it to its exact packing | none in the source: built again | a header that carries a record is read by the frame that left: its id comes out wrong, or the header is refused as not exact. A header without a record is read as before |

What the table does not hold: the node program written in C++, its tools and every test
written in C++. They follow, and nothing waits for them
(`doc/consensus/cpp-follows.md`).

What follows from it:

- **Code cannot know its own hash.** No call is added by which code could ask for it, and
  a module cannot hold the hash of its own bytes. Code calls itself only where it is
  HANDED its hash, in its arguments (test 8 of H.8; test 12 of 5.10). The other way hands
  it the first 8 bytes of its hash as a number, for a log: a number that looks like a
  name, which is what this change takes away.
- **What the checkers read.** The relay's `verify-rly` compares the claim's first member
  with a CONSTANT, the account `verify-rly` (`packages/user/Relay/verify/src/lib.rs`;
  read), and not with the number it was entered under. The comparison goes (5.6, place
  3): no account's number is in a claim, and the node runs a claim's code only where the
  claim names its hash. Of the seven checkers' packages (`VerifyK1`, `VerifyR1`,
  `VerifyBr1`, `VerifyBls`, `VerifyP384`, `VerifyFalcon`, `VerifyMlDsa`) none reads the
  number it is entered under (second reading, by a search).
- **A transaction's action never names code.** `service` 0 with a hash before the
  arguments is read so only where the node enters code named by its hash: at the root of
  a run in the mode `verify` or in the listed mode, in a call by verify code, in a call
  with `flags` 3. No account has the number 0 and none can hold code
  (`check_code_row_account`, `native_functions.rs`; read), so nothing else answers there.
  Everywhere else 0 keeps the meanings it has: the action of a first block, which names no
  service (`rust/node/psitest/tests/run_action.rs`; read); "any service" in the patterns
  of the auth services, and an action of `service` 0 that the JSON reader of the library
  written in C++ refuses (second reading). An action of a transaction whose `service` is 0
  finds no code, as today (INFERRED, not run).
- **Three new texts**, pinned by tests 7, 8 and 9 of H.8 and by no vector file: `an
  action that names code by its hash has service 0` (a call by verify code, a call with
  `flags` 3, the root); `an action that names code has the code's 32-byte hash before its
  arguments` (the same three); `a verify run has sender 0` (the root).
- **The counts** count hashes where they counted ids: the codes of one check (3.2, "The
  count") and the group of a service that asks (3.5, "The count"). A hash and an
  account's name are counted apart, as an id and a name are.
- **The library.** `checker_accepts` takes a hash and forms from that one hash both the
  claim inside the arguments and the action by hash, as it forms both from one id today
  (read: `rust/psibase/src/verifier.rs`): the claim the code is shown names the code that
  is asked. A second function beside it forms a call by verify code. Both form their
  action by the one function of `service_entry.rs`, and `checker_accepts` then writes
  the asker's own account as `sender`, which the rule of every call asks of it (place
  3). The service library written in C++ has the same two (`checkerAccepts`, written and
  not built: 3.5).

THE OTHER SPELLING OF FORM B, NOT PROPOSED: a new call of the node, `callCode(code, method,
args, argsLen, dest, destSize)`, with the hash as a parameter of its own. It reads more
plainly. It adds a 42nd call to an interface every service is compiled against, in both
service libraries, in the table of what a module may import, in `host-api.md` and in the
conformance module; and it leaves the entry and the posted run to name code some other
way, so there would be two ways where the rule above is one. (Ours to settle. H.11, the
first point.)

### H.6 What each built part becomes

Each part is written again where it stands, in the landing that changes it. Until then
it describes the code.

| Part | With this change |
|---|---|
| 3.1 The binding | goes whole (H.4) |
| 3.2 A transaction's claim (the node) | the lookup and the table of H.3; "The id as a number" goes and the action by hash takes its place; the entry, what verify code may call and the count as H.5 has them; the shortcut as H.4 has it; the sentence owed at V4. Everything else stands: the profile, no account, what verify code may ask of the node, what bounds a run |
| 3.3 The services | every stored id is a stored hash: `AuthKey.verifier` and `PriorOwnerKey.verifier` of `auth-sig` (read: `rust/psibase/src/services/auth_sig.rs`), and what `auth-multi` stores for a member that is a key (not read). `checker_id` is renamed `checker_hash` (H.7) and gives the hash of the code a checker's account holds; `is_current_checker` compares hashes. The rules (the key and its checker are a pair; how a shared account counts keys; K3; `setcode`'s hold) stand, read by hash. The seven checkers (H.5) are built again: the claim inside their arguments is longer |
| 3.4 The signers | read hashes where they read ids: `GET /common/checkers` (40 bytes an entry), `ClaimIds` (renamed `ClaimHashes`, H.7), `key_claim`; the hosts of the browser and of the terminal, which are their keepers' (H.10); the tools; the scripts of the node's tests |
| 3.5 A service has a claim checked | the action by hash, under `flags` 3 (H.5). The rules stand. Its test 2 is written again: the code is entered with no sender and NO NAME, 0 and 0 |
| The test modules that hand on or read a number | written again: the modules of the node's tests in which code hands its own number to a callee as `sender`, or answers by the number it was entered under (`tests/nested_reuse/mod.rs`, `tests/claim_gas_checkers.rs`, `tests/tail_calls.rs`), and `CheckerStub.cpp` of `packages/psibase_tests` (second reading; not read again for this text) |
| 4.1 to 4.9 The budget | no rule moves. The stored checkers are other code after they are built again, and each call by verify code counts 32 units more (H.5), so their counts are measured and pinned again, and the four standard needs are made from the new counts by the rule that stands (4.1; `need_by_the_rule`). The node's memory of a run (4.5) holds hashes |
| `claims.md`; `header-v2.md` | `claims.md`, sections 1, 2 and 5, and every vector's bytes; `header-v2.md` wherever a record is laid out and where L4 and L5 speak of a claim's service: written again with the landing. Until then the first lines of `claims.md` say that this is decided and not built |

### H.7 Every refusal, and its words

NO REFUSAL AND NO NAME KEEPS THE WORD "ID" FOR CODE. Every text that says "id" of code
says "hash", and every name of H.10's search goes or is renamed. The second table has each
such text with the place that truly pins its words today: a test that compares them, a
vector file, or nowhere. Each pin is changed in the commit that changes its text.

STAY, word for word (the bytes they speak of are 32; none says "id"):

| Words | Where |
|---|---|
| `a transaction's claim names no code` | V1 |
| `the claim names code this chain does not hold` | V3 |
| what admission refuses any code with | V4 |
| the checker's own abort; `the claim's code did not accept the proof` | V5 |
| `verify code calls code this chain does not hold` | a callee, by H.3 |
| `service is not authorized to call as another sender` | a call by verify code with a `sender` other than 0 |
| `Can only change run mode in a transaction` | `flags` 1, 2 or 3 in a call by verify code |
| `exceeded maximum number of running services`; `service limit exceeded: at most N services in one transaction` | the counts |
| `a claim that names no service has the empty proof` | a block's claim of 32 zero bytes (L4) |
| `a producer's claim names a verify service the chain does not have yet`; `a producer's claim names this verify service` | L5, by hash (5.2, 5.3) |
| the texts of B0 to B4 | the budget |

The three of L4 and L5 say "service" and "verify service" of what is code now. They are
outside the rule above, which is of the word "id", and they are the words of
`header-v2.md`: they stay until that text moves.

CHANGED, "id" to "hash" and 8 to 32 (found by the second reading and by a search for each
text; each place read):

| Today | Becomes | Said in | Pinned by |
|---|---|---|---|
| `code named by its id has a tail call: it is run by the rules of code version 0, which have none` | `code named by its hash has a tail call: it is run by the rules of code version 0, which have none` | `CODE_BY_ID_HAS_TAIL_CALL`, `rust/node/psinode-native/src/execution_context.rs` (renamed with it); the text of `doc/consensus/tail-calls.md`, section 1 | the node's tests `tests/tail_calls.rs` and `tests/native_functions.rs`, each with the words as a constant. NO VECTOR FILE holds them |
| `... answered a key's checker in N bytes: an id is 8 bytes` | `... in N bytes: a code's hash is 32 bytes` | `rust/psibase/src/checkers.rs` | `rust/psibase/tests/claim_ids.rs`, which asks for the last five words |
| `... answered a key's checker as 8 zero bytes, which name no code` | `... as 32 zero bytes, which name no code` | the same file | nowhere (no test holds these words): Hc adds the case beside the one above |
| `the id it gives X is 8 zero bytes, which name no code`; `its N bytes are no whole number of 16-byte entries` | `the hash it gives X is 32 zero bytes, which name no code`; `... of 40-byte entries` | `rust/psibase_checker_list/src/lib.rs`, and its twin in `programs/psinode/tests/psibase.py` | the tests of the two client plugins (`client-plugin/tests/checkers.rs` of `AuthSig` and of `MultiAuth`, and `new_keys.rs` and `live.rs` beside them); `test_psibase_types.py` and `test_signer_claims.py`; `rust/psibase/tests/claim_ids.rs`. `vectors/checkers.json` names the cases and gives a `why` of its own for the first (`verify-r1's id is 8 zero bytes, which names no code`), which changes with it |
| `the id stored with the key K is 8 zero bytes, which name no code` | `the hash stored with the key K is 32 zero bytes, which name no code` | `packages/system/AuthSig/record/src/lib.rs` | `record/tests/vector.rs`, and a test inside `plugin/src/helpers.rs` |
| `8 zero bytes, which name no code` (the constant `ZERO_ID`) | `32 zero bytes, which name no code` (`ZERO_HASH`) | `packages/system/MultiAuth/plugin/src/logic.rs` and `client-plugin/src/lib.rs` | `plugin/tests/logic.rs` (five places) and `client-plugin/tests/new_keys.rs` |
| `the claim's checker is not the 8 bytes of its code's id (its length is N)` (the function `not_an_id`) | `the claim's checker is not the 32 bytes of its code's hash (its length is N)` (`not_a_hash`) | `packages/system/Transact/plugin/shared/packed_claim.rs` | that file's own test, and a test in `plugin/transact/src/lib.rs` |
| `the id of the code that checks the producer's key is N bytes: an id is 8 bytes`; `... is 8 zero bytes, which name no code`; and a third, `... is the number of the account X: a claim names the code, never the account` | `the hash of the code that checks the producer's key is N bytes: a code's hash is 32 bytes`; `... is 32 zero bytes, which name no code`. THE THIRD GOES: 32 bytes are no account's number, and nothing is left to tell apart | `packages/local/XAdmin/ui/wasm/src/lib.rs` (`checker_of`) | the tests of the same file, the third among them |
| `a checker whose id names no code` | `a checker whose hash names no code` | `packages/user/CommonApi/common/packages/common-lib/src/checkers.ts`: the pages' library, THIS SET'S, changed in Hc (H.10) | `common-lib/test/checkers.test.mjs`, which asks for the words in two places |
| "to run it by its id", "code named by its id" in what a vector file says of itself (its member `what`) | "by its hash" | `doc/consensus/vectors/claim-code.json`, written by its maker `claim_code_vectors.py` (three lines of it) | the file is its maker's output: the maker changes and writes it again |
| `a code id is 8 bytes`; `a code id is 16 hex digits` | GONE with the two functions that say them (`codeIdHex`, `codeIdOfHex`): a hash is written as every 32 bytes are | `packages/user/CommonApi/common/packages/common-lib/src/transaction-bytes.ts`: the pages' library, THIS SET'S, changed in Hc (H.10) | `common-lib/test/transaction-bytes.test.mjs` |
| `a code id is 8 bytes that are not all zero` | `a code's hash is 32 bytes that are not all zero` | `programs/psinode/tests/psibase.py` | nowhere found by the search |
| four texts of the terminal's signer | by its keeper | `rust/psicl/src/checkers.rs` (second reading): its keeper's, changed by its keeper's commit in the landing of Hc (H.10) | not read |

NEW: `an action that names code by its hash has service 0`; `an action that names code
has the code's 32-byte hash before its arguments`; `a verify run has sender 0` (H.5: the
node's, pinned by tests 7, 8 and 9 of H.8); `a verify run is posted by verify` (`x-run`,
H.5: pinned by that service's test, which Hc adds). Step 5 has its own new texts (5.3,
5.4). The two texts this section had before the second reading, which began `a call that
names code`, are these first two: the rule is of an action, at the root as in a call.

GONE: the five texts of H.4. The two of check 7a are pinned by the node's test of the
binding (`tests/native_functions.rs`) and said in both libraries (`rust/psibase/src/claims.rs`,
`libraries/psibase/common/include/psibase/claims.hpp`); the three of the row are in
`native_functions.rs`, in the vector `code-id.json` as the `why` of its cases, and in
that file's maker, `claim_vectors.py`. Each goes with its pin.

THE NAMES. Beside what H.4 removes: `checker_id` is `checker_hash` (`rust/psibase/src/verifier.rs`,
and `checkerId` in the library written in C++); `verify_by_id`, the node's own name for
the mode in which a claim's code runs (`rust/node/psinode-native/src/db_mode.rs`, used in
four sources of the node, in the tester's host and in three of its tests), is
`verify_by_hash`; `CODE_BY_ID_HAS_TAIL_CALL`, `ZERO_ID` and `not_an_id` as the table
has them; the test `the_code_a_service_asks_sees_no_sender_and_its_own_id` is written
again under a name without "id" (H.5); `rust/psibase/tests/id_as_account.rs`, which
said what a code id is when it is read as an account's number, is REMOVED (built, with
`code_id`, which it called): nothing of 32 bytes is read so. `ClaimIds` is `ClaimHashes`, and its test file `claim_hashes.rs`; the
members `codeId` of `vectors/checkers.json` are `codeHash`; the vector `code-id.json` is
`code-hash.json` (H.4); the tool's `code-id` is `code-hash`
(H.11, 9). In the files no compiler reads: `vectors/README.md` ("code named by its id");
the `about` of `packages/system/AuthSig/test/vectors/record-pql.json`; the description of
`Key.checker` in `packages/system/AuthSig/client-plugin/api/schema.graphql`; and the WIT
texts that say "8 bytes" of a claim's checker (H.10 lists them). The names are ours. The
check of H.10 fails while any of the old ones is left, name or phrase: its patterns hold
every name of this section and of H.4, and the phrases that say "id" of code.

BUILT AT Hc, BESIDE THE TABLE. The rows above are as built, and the third text of the
admin page's wasm is gone. Each text below came with Hc and is no rule of a node: a
signer, a reader or a page says it, of what it will not form or read.

| Words | Said in | Pinned by |
|---|---|---|
| `a claim names its checker by the 32 bytes of a hash, and was given N` | `programs/psinode/tests/psibase.py`, where a claim is made | `test_psibase_types.py`, `test_transaction`, which holds the refusal and not its words |
| `a code's hash is 32 bytes that are not all zero` (the row above said "nowhere") | the same file, `key_claim` | `test_psibase_types.py`, `test_checkers` |
| `this chain has no checker for that type of key (its node lists no code for X): no producer can have such a key here` | `programs/psinode/tests/psinode.py`, `producer_claim` | `test_signer_claims.py`, `test_no_claim_without_the_hash` |
| `a key came without the 32 bytes that name its checker` | `packages/system/AuthSig/cli-view/src/lib.rs`; the view writes a checker as its 64 hex digits, in sixteen groups of four | `cli-view/tests/screen.rs` |
| `The node did not answer its block-signing key.` | `packages/local/XAdmin/ui/src/lib/vault-key.ts`: what the node's call for its keys answers is a key, and the page names it one | `ui/test/create-flow.test.mjs` |

### H.8 Tests, failing first

WHERE: (V) a vector file and its maker; (L) the library, `rust/psibase`; (N) the node's own
tests; (S) a service's tests, in the node's tests where they run the built modules. Each is
written before what it tests and seen to fail for the reason given.

1. (V) The makers first, then their files: `signed-transaction.json` with claims of 32
   bytes (its worked example is 166 bytes where it was 142, and its claim begins
   `24000000`); `code-hash.json` with the entry of H.5 as both values (the action as
   entered: `sender` 0, `service` 0, the data beginning with the hash; and what the code
   is handed: the same without the 32 bytes); `checkers.json` at 40 bytes an entry, its
   members named `codeHash`; `candidate-key.json`. Fails first in the library's
   `claims_vectors`: the library packs 8 bytes. (Of the four, the first three are
   `claim_vectors.py`'s and are made again by it in the held pair, H.9.
   `candidate-key.json` is written by a test when it is told to write, H.10, and is made
   again in Hc with the code under that test.)
2. (L) `a_claim_packs_its_32_bytes`: the packed form of H.2, and back. BYTES OF THE OLD
   FORM ARE NO CLAIM: a claim packed with a fixed part of 12 is refused where a
   transaction is read, in the reader's words `pssz: header cuts a known field`. The
   checked reader refuses a fixed part that ends inside a member
   (`rust/psio/src/pssz_checked.rs`, at the pin; read), and the node reads a transaction
   with it (`read_transaction`, `block_context.rs`; read). With it every other shape that
   reader does not take, each in the reader's words, and the longer fixed part that it
   does take (H.2, "What a reader takes"):
   `a_claim_the_reader_of_a_record_does_not_take_is_refused`,
   `a_claim_with_a_longer_fixed_part_is_taken_as_its_known_members`, and the table of
   `claim_shapes.rs`. The reader of the library written in C++ was read since and has the
   same frame; the cases are in the vector file, which holds that half to it once a test
   of it reads them.
3. (L) `key_claim` forms a claim around a hash; a hash of 32 zero bytes forms the claim
   that names no code.
4. (L) `listed_finds_an_entry_by_its_hash` (step 5a, read again): the entry whose hash IS
   the hash; none for a hash that shares its first 8 bytes, or its first 31, with an
   entry's; none for 32 zero bytes; none for an entry of another `vmType`.
5. (N) `a_transactions_claim_is_checked_by_the_code_its_hash_names`: the nine cases of
   3.2's first test, by hash. Fails first: the node reads 8 bytes. With it THE LOOK-ALIKE:
   a row of stored code whose hash shares its first 8 bytes with the claim's (written by
   the node's own hand under a made-up hash, as 3.1's tests made what cannot be made) is
   not run for the claim, which is refused by V3.
6. (N) `no_code_is_bound`: after a first block and after a code row's put there is no row
   under table 31's key; a service's put there, and a state delta's row there, are refused
   as an unknown table.
7. (N) `code_named_by_its_hash_is_told_no_name_and_no_caller`: the code returns the three
   words it was entered with, the size of its arguments and its current action: 0, 0 and
   the method; `start` was handed 0; its `rawData` is the arguments alone. The trace's
   action has `sender` 0, `service` 0 and data that begins with the hash. Entered at the
   root, called by verify code, and asked by a service that names itself as sender: the
   same answer each time. THE ROOT'S RULE, through the tester's call and through a posted
   row: an action in the mode `verify` with a `service` other than 0, with a `sender`
   other than 0, with 31 bytes of data, each refused in its own text (H.5) before
   anything runs. Fails first: the root asks neither, and a callee is handed its caller's
   id.
8. (N) `verify_code_calls_code_by_its_hash`: taken, and refused where the callee returns
   `00`; a hash the chain does not hold; a hash that begins like held code's; a `service`
   other than 0, and data of 31 bytes, each with its new text; a `sender` other than 0; a
   code handed its own hash calls it, to the limit of open calls. And the count: the run
   of a caller that makes one call counts 32 units more than the same run by id did
   (H.5), which the pinned counts of `claim_gas_checkers` show when they are measured
   again.
8a. (N) `two_codes_named_by_their_hashes_share_no_instance`. Code A, entered by its hash,
   writes a mark into its memory and calls code B by B's hash. B answers `01` only where
   its own memory holds no mark and holds what B's module starts with, and leaves a mark
   of its own. Back in A, A's mark is as A left it. A calls B a second time in the same
   run, and B finds its own mark: one instance for each code of a run. Then the same
   between code named by its hash and an account's instance: a service whose ACCOUNT
   holds code H asks H by its hash (`flags` 3), and the code asked finds nothing of the
   service's memory. THE FAULT IT CATCHES: instances keyed by the action's `service`,
   which is 0 for both codes, so that B is handed A's instance and finds A's mark. It
   fails first for that reason as soon as `service` is 0.
9. (N) `a_service_has_code_asked_by_its_hash`: the fifteen tests of 3.5, by the action by
   hash; a `service` other than 0 under `flags` 3 is refused with the new text; test 2
   of 3.5 expects 0 and 0 (H.5, the pin).
9a. (N) The doors (H.5). `x-run`'s `post` and `postFor` refuse the mode `verify` in the
   service's words, and `verify` posts a row whose action the vector's entry equals
   (SINCE 4.5: they refuse the mode `verifyTransaction` too, and `verify` posts one row
   for the transaction that holds the pushed bytes;
   `packages/psibase_tests/test/test_verify_run_doors.cpp`, which also pushes two claims
   under a budget for one and reads the budget's words in the answer). The
   replay tool takes a recorded run of `verifyPop` for a claim's, by its form. Every test
   that formed an entry by hand forms it by `make_verify`, and a search of the tree for
   `verifySys` beside a struct's member `service` finds the one place of each language
   and no other (the check of H.10 has the pattern).
10. (N) The node's shortcut (`nested_check_reuse`, `nested_check_reuse_doors`), by hash:
    every case that stands, and a called code removed and stored again. The two cases of
    H.4 are removed, with the fault each was seen to fail for.
11. (N) A block's claim by hash: the tests of 5.10 that land with the width (H.9).
11a. (N) `listed_code_is_compiled_under_version_0_whatever_its_entry_says` (5.3, "Which
    profile"): from Hc to 5c.
11b. (N) `a_state_signature_is_checked_on_the_list_and_not_on_the_whole_state` (5.3,
    "Where P1's list comes from"). Three cases, since the first passes with one of the
    two mends alone. A listed checker that calls code the chain holds and the list lacks
    is refused in C1's words under a block's signature and under a state signature
    alike. With the chain's own limit of open calls at 8, a listed checker 14 deep is
    taken under a block's signature AND under a state signature: on the whole state it
    would be held to 8, so this case shows that the caller hands an auth state. And a
    state signature for the head of a state that came by a snapshot: taken where the
    state keeps its auth services, and refused as the node's own (`Missing auth services
    ..`) where it keeps none, never checked on the whole state. THE THIRD CASE HOLDS
    TODAY'S BEHAVIOUR, WHICH HAS A KNOWN LIMIT, and is named so in the test: a state
    taken from a peer keeps them where no change of the producers is pending, and keeps
    none for the producers in office where one is (5.3, "A known limit"). The case
    changes with the mend, which is not of this step.
12. (N) A state delta and a snapshot of a chain with no table 31: taken; the reference
    files made again.
13. (S) `auth-sig` and `auth-multi`: a key is stored with the 32 bytes; a claim counts for
    it only where all 32 are its checker's; a claim whose hash shares 8 bytes with it
    does not count.
14. (S) Each of the seven checkers, built again, takes and refuses what it did, by its
    vectors; `claim_gas_checkers` with the counts measured again, and the four standard
    needs made from them.
15. (S) `GET /common/checkers` answers the bytes of `checkers.json`.
16. The signers: the library's (`sign_transaction`, `ClaimHashes`), the browser's hosts
    and the terminal's, each against `signed-transaction.json` and `checkers.json`. The
    hosts are their keepers' (H.10).
16a. The tree's check `code-is-named-by-its-hash`, and its unit (H.10): no file this set
    keeps holds a name or a text of the old form, and every file of another keeper that
    does is on the check's list with its keeper. THE UNIT FIRST: a case for each old
    name and each phrase of H.10's patterns, each of the three wider phrases with a
    word for code beside it and without one, and a key at rest that may stay. Then the
    check, written with an empty list: it fails on every file of H.10. It lands in Hb
    with them all listed, and its second mode (no entry is this set's, and no file that
    forms or signs a claim is listed, whoever keeps it) fails from then until Hc's last
    commit.
17. The whole test run, with no red entry that this text does not name.

What no test makes: two codes whose hashes share 8 bytes. Where a test needs one, a
made-up hash is written by the node's own hand, as 3.1's tests did.

### H.9 The order of the build, and no stretch with an account in the 32 bytes

THE QUESTION. The struct is one. A block's claim names a verify service's ACCOUNT today,
and step 5 moves it to listed code. Widening the struct touches both kinds of claim at
once. Three ways:

| | Way | For | Against |
|---|---|---|---|
| A | The width first, a block's claim holding the account's 8 bytes and 24 zero bytes; then the flip, as a second commit | the first commit is the old rules on a wider member, line for line | the padded form needs a rule of its own for one commit (the 24 bytes are zero, or one account has 2^192 spellings), with its tests; everything that forms a producer's claim is written twice; the node's run of a claim by account is fitted to the wide member in one commit and removed in the next; and a commit exists that must never be a tip anyone builds on |
| B | Everything in one step: the width and all of step 5c | no in-between | the largest landing of the set grows by all the rules step 5 adds; a reader cannot tell the mechanical lines from the new rules |
| C | The width gives a block's claim its final bytes and its final lookup at once; the rules step 5 ADDS land after, each by itself | no commit holds an account in the 32 bytes, so nothing has to be kept from a tip or from head; nothing is written twice; what is left for after touches no byte | the width landing carries the part of the flip that reads a block's claim |

RECOMMENDED: C. The reason is in what the width landing must do in any case. It has to
change every line that reads or forms a block's claim, because the member's type changes
under it: the node's places (5.2, 5.3), `Producers`, the relay's core, the provers, the
boot, and everything else that forms a claim (5.5). At almost every one the final line is
no longer than the padded one: `Consensus::listed` of the hash where the account's number
was compared; the lookup of H.3 on the auth state, which holds the list's code under that
key already (read: `copy_code_by_hash`, `header_validation.rs`), where a code row by
account was read. And the node's entry of a producer's checker becomes the entry of code
named by its hash, which the same landing builds for a transaction's claim. So under C the
padded form is never written, and the question of where it may live does not come up.

What the width landing then holds of step 5, and what is left:

- IN THE WIDTH LANDING, because the bytes or the lookup force it: the record's three
  members; a block's claim found in the list by its hash, its stored code read from the
  state the check is handed, and its code entered by hash (P0, P1, P2 and the entry of P4
  of 5.3), with the list handed to the check by every caller (5.3, "Where P1's list comes
  from"), on the listed mode's engines as they are and under version 0 (5.3, "Which
  profile"); the claims rule as the library's one function, at the checks that are there
  today (a header that arrives, the end of a block, the write of the status row); the
  rule of 5.2 for what a write may do to the list, in its final form, since today's check
  compares an ACCOUNT with a claim and cannot be kept; `Producers` asking by hash (5.5);
  a prover that names its key; the boot; EVERY OTHER FORMER OF A PRODUCER'S CLAIM (the
  table below); and every line of the relay that reads a claim's first member (5.6:
  places 1 to 3, the call of place 4, `listed` in its core). AND C1 OF 5.4, WITH ITS
  WORDS: a call made by listed code asks the list before the store. It cannot wait for
  5c: by hash the state alone does not carry the rule wherever the state handed is the
  chain's own (5.3). Tests 1a, 3, 5, 13 to 16, 19 to 22, 25 and 26 of 5.10, and 11a and
  11b of H.8.
- AFTER IT, each a step of its own that touches no byte of a claim or of a record: what
  the flip leaves (5c: listed code on the engines that count, under its ceiling; C2 and
  C3 of 5.4, with tests 9 and 9a, of which 9 holds C1 again on those engines; the auth
  state without its rows by account; the list made in one place; the loaders, the third
  among them), the first block (5d), what a signer is told (5e), the relay's answers and
  its lists (5f, 5g). 5.12 has the rows.

The steps, in order. Rust only. Sizes are estimates from searches and from reading; no
line was written:

| Step | What | Tests | Size | What it needs |
|---|---|---|---|---|
| 5b | A listed checker accepts by `01` only; the tests' verify services return `true` (5.12) | 6 of 5.10 | about 300 lines | nothing of this section. First, so that the width landing does not also change what the tests' checkers return |
| Ha | `Consensus::listed` takes the whole hash (5a, read again): the argument's type, equality in place of the comparison of a beginning, the same question of a bare list, the test's cases | 4 | about 60 lines | nothing: the function has no caller |
| Hb | The tree's check of H.10 with its list of every file; then the makers of the vectors, and the files they make without a node | 16a, then 1 | about 250 lines of the check and its unit, beside a list of about 300 files; about 400 of makers; the files are made | nothing. THE CHECK LANDS BY ITSELF, green. The makers and their files are built next and LAND WITH Hc, as its first commits: every reader of the three files is red from the commit that changes them (below) |
| Hc | THE WIDTH, ONE LANDING, WITH THE FLIP IN IT. In this order inside it: the library (the claim, `key_claim`, the record's `aggregateFinality`, the claims rule, the action by hash and its one former, what leaves); the node (H.3, H.4, H.5; a block's claim, above); the services and their stored modules, each stored module made by the tree's own command for it; the C++ side (below); the signers, the testers, the tools and the scripts; then the files a node makes (the record, the reference of a state delta, the peers' messages); the texts (3.1 to 3.5, `claims.md`, `header-v2.md`) | 2, 3, 5 to 17 | about 14,200 lines, where the first count was 10,500 and the second 13,000 (below): about 9,400 for a transaction's claim and what both kinds share, about 4,800 for a block's (5.12). A third of the whole is tests, and about 1,600 lines are these texts. About 1,300 of the 14,200 are in files of other keepers, whose commits are part of the landing | 5b, Ha, Hb; and the keepers of the browser's host and of `rust/psicl` told before its first commit (H.11, 16). Nothing between its first commit and its last builds a chain: the red entries between them are its own. IT LANDS AS ONE SET, the other keepers' commits in it |
| then | step 5, by 5.12 | | | Hc |

WHAT Hb TURNS RED, AND WHAT OF IT LANDS WHEN. This text had "the library's vector tests
are red until Hc". That was too small. By a search, 56 files name one of the three files
Hb makes again (`signed-transaction.json`, `code-id.json`, `checkers.json`): the two
vector tests of the libraries, the node's tests (`native_functions.rs`,
`state_deltas.rs`), `rust/psibase_checker_list` and the client plugin's test, the tests
of the plugins of `AuthSig`, `MultiAuth`, `Transact`, `AuthRecover` and `Credentials`,
two Python tests of the node, `rust/psicl`, AND THE BROWSER'S TESTS in `Supervisor`,
`Vault`, `Invite`, `common-lib` and `x-admin` (which of the 56 read a file and which
only name it was not read). Every one that reads a file WHEN IT RUNS is red from the
commit that changes the file until its own side is moved, which is Hc. TWO DO NOT BUILD,
which is more than red (second reading of the build): `native_functions.rs` and
`state_deltas.rs` of the node take `code-id.json` WHEN THEY ARE COMPILED (`include_str!`),
so from the commit that removes the file neither program compiles and not one of their
tests runs, and `native_functions.rs` is the node's largest test program. Seen by runs,
of the library's two programs that read the files when they run: `claims_vectors` (27
tests) and `claim_ids` (14) pass with the files as they are before the makers' change,
and fail in 5 and in 7 tests with the files as made. So Hb is two parts. THE CHECK, with
its list and its unit, is green by itself and lands at once: from then no new file can
name code by an id unseen. THE MAKERS AND THE THREE FILES are built next, as the tests
Hc fails first on (H.8, 1), and are held as Hc's first commits: they land with it, and
no landing leaves another keeper's tests red (H.11, 16 and 19). (Ours to settle. The other
way, the files landed in Hb, has about 50 readers red on next for as long as Hc takes.)

THE SHAPE OF THE HELD PAIR INSIDE Hc (second reading of the build; ORDERED, and built with
Hc, not before it). The pair as it was first made removes `code-id.json` in the commit
that makes the three files. Landed commit by commit, every commit from that one to the one
that moves the two programs above would leave all of `native_functions.rs` and
`state_deltas.rs` unbuilt, and the library's commits of Hc could not be tried against the
node's tests. So:

1. `code-id.json` IS REMOVED IN THE COMMIT THAT MOVES ITS LAST COMPILE-TIME READER (the two
   `include_str!` lines), and in no earlier one. Until then the file stands as it was,
   written by no program any more and still on the check's list. No commit of Hc leaves a
   test program of the node unbuilt.
   SET ASIDE FOR THIS BRANCH, RULED on 27 December 2026: the library's switch is a commit
   of its own, and from it to the node's commit the crates of `rust/node` do not build;
   that commit's message says so and names them. Why: the two builders of the browser side
   and of the terminal wait on the library's `Claim` and on the vector files, not on the
   node. What stands: the branch lands only when every commit after the node's builds and
   the whole workspaces are green at its tip, and `code-id.json` still leaves with the
   commit that moves its last compile-time reader.
2. `doc/consensus/claims.md` CHANGES IN THE SAME COMMIT AS THE VECTOR FILES where it shows
   their bytes or names them: its worked example (lines 79 to 98: "the first case of
   `vectors/signed-transaction.json`", 142 bytes, the claim `0c000000 93a44bbb96c75121
   0c000000`), where the file as made has 166 bytes and the claim `24000000`, 32 bytes,
   `24000000`; and line 149, which names the removed file. No commit stands with a public
   text that shows bytes the file beside it no longer holds.
3. THE WORDS. A commit's message says "does not build" of a program that does not compile,
   and "red" only of a test that ran and failed; and it names the commit a red begins at.

HOW Hc WAS SIZED, AND COUNTED AGAIN. By search, 777 lines in 126 files name an id, and 441
lines in 148 files read a claim's first member, enter a checker or name
`aggregateFinality` (H.10). Each is one line to change and brings others with it: a
helper, a test's data, a text. The first count was about 10,500 lines. The second reading
found parts it left out, and reading for them found more: about 13,000. The narrow
reading after it found more again: the rules the node program written in C++ shares,
`rust/psicl`, the provers' fixtures, the cases of test 11b, and the words that say "id"
of code where no name does. It is about 14,200, and can be off by a third either way.
"Was" is the first count:

| Part | Was | Is | What changed |
|---|---|---|---|
| the library | 800 | 850 | the one function that forms an action by hash, and the one that takes the hash out (H.5) |
| the node | 2,100 | 2,500 | the key of a run's instances and of what a run keeps for each code; the root's rule; the trace's action and the code's as two values; `exec_verify_proof` through the one place; the list handed to the check by each caller, and the state signature on an auth state (5.3); C1 of 5.4 and its words; the tester's call and the replay tool |
| the node's tests | 2,700 | 3,300 | tests 7, 8a, 9a, 11a and 11b of H.8, the last with its three cases; the test modules that handed on a number, written again (H.6) |
| the Rust services, their plugins and the relay | 1,700 | 1,800 | the texts of H.7 and the tests that pin them |
| the service library written in C++, the services and the tests built from it | 700 | 1,100 | the tests the member's type reaches (by a search, 85 lines in 25 files outside the node program read or form a claim's first member; `Producers-test.cpp` has 20 of them); `x-run` |
| `programs/snapshot` | not counted | 120 | below |
| the node program written in C++: the rules it shares, by hash; the lines its compiler forces; its tests. NOT THIS SET'S: that program's own builder's, and the figure is information for it | not counted | 450 | below. It was 250 while its two rules were left out. The sum under this table still holds it |
| the C++ builds of `Producers` and `AuthSig`, out of the build | not counted | 40 | below |
| the scripts | 300 | 560 | the files of H.10 that no compiler reads: 12 Python files of the node's tests, 8 capture and live scripts, two `two-chains.sh`; the provers' fixtures taken again by their maker on the Rust node program, with the tests that read them (H.10: about 110) |
| `x-admin`'s page: `vault-key.ts`, its tests and walks | not counted | 150 | what the node's call answers is a key and no claim, and the page forms the claim by hash (below) |
| the texts | 1,500 | 1,600 | the WIT and GraphQL texts of H.10 |
| the words that say "id" of code where no name does: comments, the names of tests, texts | not counted | 400 | by a search (H.10): about 370 lines of four phrases and about 230 of three wider ones beside a word for code, in about 240 files, 115 of which the 17 names do not find. A line each, and a part of them in other keepers' files |
| THIS SET'S | 9,800 | 12,900 | the check of H.10 is Hb's and is not in this figure |
| the browser's hosts and pages: their keeper's, listed in H.10 and edited in no step of this set | 700 | 1,000 | `inclusion-proof.ts`, `consent.ts`, `transaction.ts` and their tests; `world.wit` of `Host`; `record.graphql`; the words above in its files. ITS KEEPER READS THIS FIGURE AS TOO SMALL (H.10: 35 files more by its own search, the pages that show a key's checker among them) and gives none in its place |
| `rust/psicl`: compiled with the tool, changed by a commit of its own in Hc's landing, which this set does not write | not counted | 300 | its `Claim` was formed with `service` and read by it, and its `code_id` gave 8 bytes; by that commit the claim is formed with `verifier` and the code is named by `code_hash`, 32 bytes; its texts and its tests (H.10). A search's figure: its keeper counts it, and reads it as too small (H.10) |
| TOGETHER | 10,500 | 14,200 | |

Beside the lines: 18 stored modules are made again (`tools/check-stored-modules.py
--list`), and every vector file of H.10.

WHO BUILDS WHICH PART OF THE C++ SIDE, SINCE 27 DECEMBER 2026. THE SPLIT IS BY FILE.

THIS SET'S: the library written in C++ (`libraries/psibase/common`, but for the one
header named below; `libraries/psibase/service`), the services and the tester's library
built from it, the test services and the tests of the packages, the library's own tests,
and the two C++ builds that leave the build. With them, though they stand in that
program's folder: THE PYTHON SCRIPTS OF THE NODE'S TESTS (`programs/psinode/tests`) and
the scripts of the `live` folders. They are signers, and no compiler reads them:
`psibase.py` reads the list of checkers at 16 bytes an entry and forms a claim from the
first 8 bytes of a code's hash; `test_psibase_types.py` reads `checkers.json` so, by a
member `codeId` the file no longer has, and opens a vector file that has left. They turn
with the signers of this set's order, after the services.

NOT IN THIS SET, AND OWED TO THE BUILD OF THE NODE PROGRAM WRITTEN IN C++
(`cpp-follows.md`): EVERY FILE OF THAT PROGRAM. That is
`libraries/psibase/native`, `libraries/net`, `libraries/psibase_http`, the C++ sources of
`programs/psinode`, `programs/psitest`, the snapshot programs (`programs/snapshot`), and
one header of the shared library, with the tests of each. The header is
`libraries/psibase/common/include/psibase/headerValidation.hpp`.
That program has a builder of its own, who
builds its half FOLLOWING THE RUST NODE, piece by piece: 5.2 whole, the lookup of H.3, the
entry of H.5, a block's claim run from the list. This set edits none of those files.

THIS SET LANDS ON THE RUST NODE ALONE. `cpp-follows.md` carries what the node program
written in C++ lacks meanwhile. That program is built only with `PSIBASE_BUILD_CPP_NODE`,
which is off unless asked for; with it on, the tree does not compile from the commit that
gives the library's `Claim` its 32 bytes until that builder's pieces land.

NOBODY BUILDS THE STOPGAP THIS TEXT HAD. It said that Hc itself would change that
program a little: its two rules asking by hash "and nothing they do not ask today", which
it called "not 5.2's rule whole", and the program refusing "in words" where a whole
feature was the other half's. That was written while no one built the other half. Neither
is built: a rule that is knowingly less than 5.2 and a refusal put in to be taken out
again are work for nothing, now that the half itself is being built. What this text
counted in that program stays below AS INFORMATION FOR ITS BUILDER, and is no part of
this set.

THE C++ SIDE AT Hc: ONE STRUCT IS SHARED. `Claim` of the library written in C++
(`libraries/psibase/common/include/psibase/block.hpp`, with `ClaimKey` and the record's
`aggregateFinality` beside it; read) is ONE struct. The services built from that library
read it, and so do its tester, the programs of `programs/snapshot`, AND the node program
written in C++ (`programs/psinode`, `libraries/psibase/native`, `libraries/net`). This
text said that Hc reaches "the service library" and stops before the other node program.
The tree has no such line: when the member is widened, everything that reads it is
changed or does not compile. So Hc holds, of each:

- THE SERVICES AND THE TESTER built from the library (`RTransact`, `RAuthSig`, `x-keys`,
  `x-run`; `libraries/psibase/tester`; the test services and the tests of
  `packages/psibase_tests` and of the packages): their modules run on this node, and they
  move whole. (Which of them a chain booted by the node's tests carries was not read.)
- THE NODE PROGRAM WRITTEN IN C++: ALL OF IT WAITS FOR THAT PROGRAM'S OWN BUILD
  (`cpp-follows.md`). WHAT IS COUNTED HERE IS INFORMATION FOR IT. Two of its files hold
  RULES that read a claim's first
  member as an account, and the first is in the shared library's folder:
    - `libraries/psibase/common/include/psibase/headerValidation.hpp`. `claimedServices`
      gathers the ACCOUNTS a record's claims name, `checkClaims` holds each to an
      entry's `codeNum` in L5's words, and `checkConsensusChange` asks it. That is the
      claims rule of the library written in C++. It is run by that node program
      (`ForkDb.hpp`, `BlockContext.cpp`, `NativeFunctions.cpp`), by `programs/snapshot`
      (`LightValidator.hpp`) and by the library's test against `consensus-change.json`
      (`libraries/net/test/test_consensus_change.cpp`). Its twin is `claims_are_listed`
      of 5.2, with `listed` inside it: the hashes a record's claims name, 32 zero bytes
      left out, each held to an entry of `vmType` 0 with that `codeHash`. Only files of
      that program, of `programs/snapshot` and of `libraries/net/test` include the
      header (by a search);
    - `libraries/psibase/native/src/NativeFunctions.cpp`, the rule at a write. Where
      the status row is written with a new set, each account a claim names must have a
      code row with the flag; and `checkNoClaimNames` refuses, where a code row loses
      the flag or goes, the account a claim names. THAT IS LESS THAN 5.2 ASKS, whatever
      it compares: it is asked at two writes, and 5.2 is asked also where the code is
      replaced, where `vmType` changes, where stored code is removed and at the second
      entry; and where two accounts hold one code, a rule by account refuses a write
      5.2 takes. That builder builds 5.2 whole, as the Rust node has it.

  THE LINES THE COMPILER FORCES THERE were counted, each one
  read (the "20 lines in 9 files" this text had was a search's, and wrong of four
  files): about 36 lines in 9 files, beside the shared header's 25, and one line of a
  test. They are
  `NativeFunctions.cpp`, the rule above; `OpenSSLProver.cpp`, 5 (a claim formed with a
  service, and answered for by it); `Prover.cpp`, `VerifyProver.cpp` and `proveKey.cpp`,
  one each (the test for no code); `TestVault.cpp`, one (a claim formed);
  `TransactionContext.cpp`, one (the entry); `BlockContext.cpp`, one (:1501, the entry of
  a TRANSACTION's claim, below); and `programs/psinode/main.cpp`, ONE, where
  a claim's member is compared with a key's. `ForkDb.hpp` and `bft.hpp` have none of
  their own: they call the shared rule. Ten more lines
  of `main.cpp` read the `service` of a KEY, which names the key's type and stays (H.2).
  The member is 32 bytes, compared and copied as bytes.
  THE LINE OF `BlockContext.cpp` WAS ONE NO COMPILER FORCED, and this text said the file
  had none. It asks the library for the action that checks
  proof `i` of a transaction and runs it (`execNonTrxAction`). The library's function
  kept its name and its arguments while the action it makes changed: `service` was the
  claim's account, and is 0 with the hash before the arguments. The line compiled as it
  stood and entered account 0. So the function has a name of its own now,
  `makeVerifyByHash` (`libraries/psibase/common/include/psibase/serviceEntry.hpp`), and
  the line does not compile until it is moved to enter the code the hash names. The
  same call is in a test of that program,
  `libraries/psibase/native/tests/PsizamTests.cpp` (:1522, the action a token is made
  over), which stops compiling with it. Both are left so on purpose.
  A LINE THE COMPILER FORCES IS NOT THE WHOLE OF WHAT A FILE OWES: the entry by hash,
  the lookup of H.3 and a block's claim run from the list are whole features of that
  half, and no count of lines here measures them.

  ITS TESTS, likewise for that builder. `test_consensus_change.cpp` runs against the
  vector made again: its helper forms each claim from the hash of the code the named
  account holds (by a search, 59 of its lines name a verify account; the helper's body
  was not read), and its cases of the two writes stay. The tests that hold L5's two texts beside it
  (`test_keys_in_running_chain.cpp`, `test_snapshot_tools.cpp`) and those of
  `libraries/net/test` that form a claim by account (`test_consensus_record.cpp`,
  `test_candidate_key.cpp`, `test_exact_bytes.cpp`, `test_producer_message_claim.cpp`,
  `test_unasked_headers.cpp`, `test_vectors.cpp`, `fuzz.cpp`) change where they form
  it, about 20 lines by a search, and three lines of
  `libraries/psibase/native/tests/TestVaultTests.cpp`. Which of that program's tests run
  a keyed chain was NOT READ. With its tests the lines counted here are about 450, where
  this text had 250.

  WHAT WAS WEIGHED BEFORE THE SPLIT, AND IS SETTLED BY IT. This text chose between that
  program changed a little in Hc and that program out of the build until its half
  landed, and took the first. The tree has since put the program behind
  `PSIBASE_BUILD_CPP_NODE`, off unless asked for, and given it a builder: so it is out
  of the default build, and its half is built whole.
- THE C++ BUILDS OF `Producers` AND `AuthSig` LEAVE THE BUILD AT Hc. Both are compiled
  today (`add_system_service` in `packages/system/Producers/CMakeLists.txt` and in
  `packages/system/AuthSig/CMakeLists.txt`; read) and read a claim's first member as an
  account: `Producers.cpp` in 15 of its 632 lines, `AuthSig.cpp` in `claimed()`, where
  the member is compared with a key's `verifier`, an account in three structs of
  `AuthSig.hpp`. After Hc neither compiles, and a source that does not compile stops the
  whole build of the services, every entry `t-...` with it: "red until its step" is not
  to be had. Two ways are left. TO MOVE THEM in Hc is to write the C++ twins of 3.3 and
  5.5: about 150 changed lines of `Producers.cpp`, since each of the 15 is a rule by
  account (the flag asked, the account called), and for `AuthSig.cpp` the pair of a key
  and its checker of 3.3, which that source never got. TO TAKE THEM OUT is the two build
  lines, `AuthSig`'s link line and one test case. TAKEN OUT, to come back with the other
  half. (DONE FOR `AuthSig`: its build line and its link line, and its name off the list
  `SERVICES` of the top build file, which only names the files the services' build
  leaves behind and which no rule installs, packs, cleans or copies by. DONE FOR
  `Producers` TOO, after the merge of the producers' app: its C++ build,
  `src/Producers.cpp`, is out of the build
  (`packages/system/Producers/CMakeLists.txt`).) No
  package carries either: the package `Producers` carries the Rust service, and
  no package names `AuthSig.wasm` (by a search). ONE FILE OF A TEST NAMES BOTH MODULES:
  `rust/node/psizam/tests/engine-data/recorded/services.txt`, the recorded list of the
  engines' test (read). That test compares only the modules that are present, and a
  recorded line with no module is never asked (second reading), so taking the two out
  fails nothing there. BUT A BUILD FOLDER THAT WAS NOT CLEANED KEEPS THE TWO OLD
  MODULES, built by account, and that test would go on reading them: the landing of Hc
  says to remove the two files from such a folder, by path. And what they would be moved
  to is the other half's work, which nothing here waits for. WHAT GOES WITH THEM, BY
  NAME: the case "Producers, the C++ build: a key is proven only where its checker
  answers true" of `Producers-test.cpp`, which stores `Producers.wasm`; its entry,
  `t-Producers-test`, stays with its other cases. The structs of `AuthSig.hpp` stay and
  move in Hc, since `RAuthSig.cpp` and the C++ tests read the Rust service's records by
  them (INFERRED from the build's files; the compiler says).

  CORRECTED (gofractally/psibase#3523): THE BUILD NOW PACKS ONE FORM OF A SERVICE, AND ITS
  DEFAULT BUILD COMPILES NO OTHER. `cmake/ServiceForms.cmake` lists the thirteen services
  that are written in C++ and in Rust, with the form each is packed in and an option to
  choose the other. `Producers` AND `AuthSig` ARE TAKEN OUT, as this item says, AND THE
  LIST SAYS SO OF EACH: `CPP_NOT_BUILT`, with the reason. The C++ form of the two is in
  no target: not in the default build, not in `wasm-tests`, and no schema is generated
  for it; its source is kept. So "no package carries either" and "out of the build" are
  rules of the configure and no longer a search. `-DPSIBASE_FORM_Producers=cpp`, and the
  same for `AuthSig`, stops the configure with the reason. A BUILD LINE THAT COMES BACK
  through `add_system_service` while the list says `CPP_NOT_BUILT` stops it too
  (`psibase_service_form_cpp_place`). A target of the name that comes back by another
  way is a finding of the check of the list (`tools/build-time/check-service-forms.py`,
  the entry `one-form-per-service`). So is the other mistake, a list that says the tests
  build a C++ form which no target builds; of a form that is not built the check asks for
  no module. TO BRING ONE BACK, with the other half, is then two things in one change:
  its build line, and its entry of the list without `CPP_NOT_BUILT`. Four more services
  are packed in their Rust form and have a C++ form that is built: `SetCode`, `VerifyK1`,
  `VerifyR1` and `VerifyBls`. Those four C++ modules are compiled by the target
  `wasm-tests` alone: they are no part of the default build, and no schema is generated
  for them (`psibase_cpp_form`, `wasm/CMakeLists.txt`). A SOURCE of those four THAT DOES
  NOT COMPILE stops `wasm-tests`, and with it every entry that requires its fixture,
  which every `t-...` does; it stops neither the default build nor a package. The warning
  of A BUILD FOLDER THAT WAS NOT CLEANED holds from this change on for those four as
  well: such a folder keeps the C++ modules and schemas at its top that its last default
  build left, until `wasm-tests` builds the modules again. Nothing reads the schemas.
- `programs/snapshot`, A THIRD LOADER, WHICH CHECKS BY ITSELF (`psibase-create-snapshot`
  and `psibase-load-snapshot`: programs the tester runs, linked to its library; read).
  They check producers' signatures themselves. They build an auth state of their own in
  a tester's chain, from the stored code and the list of the headers
  (`LightValidator.hpp`), and run the claim's code through the tester's call in the run
  mode `verify`, as a transaction's pre-check. The rule of P0 is written by hand three
  times, and the entry is formed by hand three times (`LightValidator.hpp`, twice;
  `load-snapshot.cpp`). A key is named by the type its claim's ACCOUNT stands for, and
  producers are ordered by that account (`load-snapshot.cpp`). THEY WAIT FOR THE
  BUILD OF THE NODE PROGRAM WRITTEN IN C++ (above), and this set edits neither.
  What the library forces there: the three entries through
  `makeVerify`; the member read as 32
  bytes; a key's type taken from the key's own bytes; the order by the member's bytes.
  So changed and no further, they would go on checking through the tester's call, which
  runs the action by hash
  as a transaction's pre-check on the programs' own state. THAT IS NOT P0 TO P4 of 5.3.
  P1 is not asked: a claim whose code that state lacks is refused in V3's words. The run
  is counted as a pre-check, with its draws, and is under no ceiling. And P0 is the
  programs' own copy. IN 5c they move to the node's one place: a door of the tester that
  asks `VerifyProver::prove` with a list and its state, which the programs call, and
  their copy of P0 goes (5.3; test 18 of 5.10). They run on the Rust tester by default
  (second reading). Whether they check a keyed producer rightly today was not
  determined: nothing was run.

WHAT FORMS A PRODUCER'S CLAIM MOVES IN Hc, ALL OF IT, AND NOTHING OF IT IN 5m. A former
left behind forms a claim the chain no longer reads, so no former can wait for a later
step:

| Former | Found by | Step |
|---|---|---|
| the boot (`rust/psibase/src/boot.rs`) | read (5.5) | Hc |
| the provers, which each form a claim of their own with an ACCOUNT today (5.5); and the node's call for its keys (`/native/admin/keys`, `rust/node/psinode/src/producer.rs`), which makes a key for a verify service's ACCOUNT NAME and answers `{service, rawData}`, taken as a claim by whoever asks | read | Hc: a prover names its key and forms no claim. THE CALL KEEPS ITS BYTES: its word names the key's TYPE, as `ClaimKey` does (H.2), and what it answers is a key. Nothing may hand that answer on as a claim: a claim is formed with the hash read on the chain (5.5) |
| `x-admin`'s page, which posts that call with `{service}` and returns the answer as "the claim of the vault's block-signing key" (`ui/src/lib/vault-key.ts`; its callers not read), and its `checker_of`, which takes 8 bytes (`ui/wasm/src/lib.rs`) | read | Hc: the page takes the answer as a KEY and forms the claim with the hash it reads on the chain; `checker_of` takes 32 bytes |
| the library's wrapper of `Producers`; the plugin of `Producers`; the plugin of `Config` | the compiler (the plugin of `Producers` does not compile after the width: second reading) | Hc |
| the relay's test library; the node's tests (`system_services`, `replaced_change`, `consensus_sim`, the tests of `VirtualServer`) | the compiler | Hc |
| the scripts that start test networks (`programs/psinode/tests`, the `live` folders), which name the checker's ACCOUNT (`psinode.py`, `verifier_for_key_type`); and the Python signer of the same folder (`psibase.py`, `test_psibase_types.py`: above, "Who builds which part"). THIS SET'S, though the folder is the other node program's | the check of H.10 | Hc, with the signers |
| `Config`'s page of block production, and any other page that FORMS a claim | the check of H.10; NOT READ | Hc where the page is this set's, and else its keeper's commit IN THE SAME LANDING |

5m keeps what SHOWS a claim or a channel's checkers, and the walks.

WHICH PAGES ARE RED, AND FROM WHEN TO WHEN. Between Hc's first commit and its last,
everything that signs is red, and that is Hc's own: none of those commits is landed by
itself. AFTER Hc HAS LANDED NO PAGE THAT FORMS OR SIGNS A CLAIM IS RED. RULED: Hc lands
as ONE SET, with the change of the browser's host and that of `rust/psicl` in it, each
by its keeper's commit, and head never stands with every signing page red. The host
forms every claim a page signs with, from `GET /common/checkers`, and `rust/psicl` is
built by the same command as the tool (H.10). Neither is this set's to edit, so both
keepers are told before Hc's first commit, and Hc does not land without their commits.
The check holds that, and no promise does: its second mode fails while any file that
forms or signs a claim is still on its list, whoever keeps the file (H.10). A page that
only SHOWS a claim reads a member `service` that is gone and shows nothing for it, from
Hc until 5m. Which pages those are was not read: the check lists each of their files.
THREE FILES LISTED SO DID MORE THAN SHOW (second reading of the build): they hold the
width of a checker IN CODE. `packages/user/Supervisor/ui/src/host/roles-wire.ts` takes a
record's key only with a checker of exactly 8 bytes, `packages/user/Home/ui/src/roles-core.ts`
only with one of 16 hex digits, and `packages/system/AuthSig/ui/site/security-data.js`
throws at a key whose checker is not 8 bytes. From Hc on these do not fall silent: the
roles of an account and the keys page of `AuthSig` would stop, and the check's second mode
would have let them by. The list has the three as files that form a claim, their
keeper's, for Hc: the landing waits for them. Whether a page that SIGNS goes through
`roles-wire.ts` was not followed. Their tests (`roles-wire.test.ts`, `roles-core.test.ts`)
are still listed for 5m and move with them.

OWED AFTER IT BY THE NODE PROGRAM WRITTEN IN C++: the lookup of H.3 for a transaction's
claim and for a block's; the action by hash, with the value 3 of `flags`; the entry,
formed in its one place (`makeVerify`; its `TransactionContext.cpp` forms the listed
mode's by hand today, H.5); the key of a run's instances; the root's rule and the three
new texts; the two values of a trace and of the code; the 32 units of a call by verify
code; the texts of H.7; the vectors of H.8, 1; and the rest of 5.2's rule at a write (above).
The claim of 32 bytes and the record around it are in its library with Hc. Its claims
rule (`headerValidation.hpp`) and its checks at a write are NOT moved by Hc: they are
that program's builder's, who builds 5.2 whole (above). It never had table 31 or check
7a, so those debts fall away. Until it has all of this the two node programs make no
network together.

OWED BACK WITH THAT PROGRAM'S STEP, BECAUSE Hc TAKES IT AWAY: the record of what that
program does with a key (`rust/node/psinode-prover/fixtures/prover-check.json`, a run of
2 December; H.10 has what becomes of the file). Two things in it can be made by no
program after Hc: which of 17 unusual key encodings THAT program takes (it took four
that the Rust prover refuses on purpose; the crate's notes keep the four by name), and
transactions signed by the Rust prover and applied by it. Its half makes the record
again, against the Rust one.

WHAT TURNS RED IN THE FULL RUN AT Hc, AND IS THE OTHER HALF'S TO MEND. The second reading
of step 5 asked whether an entry of the full run starts the node program written in C++
on the packaged Rust `Producers` with a keyed producer. YES, by reading (no entry was
run). The entries `psinode_test_...` start the target `psinode`, which is that program
(`programs/psinode/CMakeLists.txt`, `add_psinode_test`), on packages of the build, whose
`Producers` carries the Rust service (`CMakeLists.txt`, the package `Producers`:
`PRODUCERS_RUST_WASM`). Three of them set producers with keys, through `regCandidate` and
`setConsensus` of that service: `psinode_test_snapshot` (`test_snapshot.py`),
`psinode_test_crash` (`test_crash.py`, keys of a hardware device) and
`psinode_test_consensus_record` (`test_consensus_record.py`). A fourth,
`psinode_test_block_signing`, sends a keyed set that `Producers` must refuse. Each forms
its claim with the checker's ACCOUNT NAME today (`psinode.py`, `verifier_for_key_type`;
`/native/admin/keys` of `x-admin`), and forms it by hash after Hc (the table above). With
Hc the packaged `Producers` asks by hash, and that node program, built with the lines
its compiler forces, refuses to run code named by its hash: these entries go red and stay
red until its half lands. So does every other entry that starts it on the build's
packages and sends a transaction signed by a key, which 3.5 already says of the cases it
names. Whether these entries are green today was not determined: nothing was run.

### H.10 The files

`git grep -l -w -e CodeId` gives 45 files on this branch (44 on next, and `block.rs` since
step 5a): they are marked \* below. The wider search that this list is,

    git grep -l -E 'A|B|...'        with these 17 names, joined by `|`:
    code_id  claimed_code_id  CodeIdRow  CODE_ID_TABLE  codeIdTable  CodeIdRefusal
    bind_code_id  code_of_id  codeId  CodeId  claimedCodeId  bindCodeId  code-id\.json
    ClaimIds  claim_ids  claimIds  codeOfId

gives 126: the Rust side, the TypeScript and C++ sides, the vectors and their makers, the
scripts. Found by the search and not read one by one; a file may hold the word for another
reason (`packages/deprecated/EthBridge`, `packages/user/Ipfs` and `VirtualServer` were not
looked at).

- `doc/consensus/` (7): `claims-build.md`, `claims.md`, `state-deltas.md`,
  `vectors/checkers.json`, `vectors/claim_vectors.py`, `vectors/code-id.json`,
  `vectors/README.md`
- `libraries/psibase/` (6): `common/include/psibase/checker.hpp`\*,
  `common/include/psibase/claims.hpp`\*, `common/tests/claims_vectors.cpp`,
  `service/src/callInto.cpp`\*, `tester/include/psibase/tester.hpp`\*, `tester/src/tester.cpp`\*
- `packages/deprecated/EthBridge/` (1): `service/src/tests.rs`
- `packages/local/XAdmin/` (4): `ui/e2e/production-walk.mjs`, `ui/src/lib/producer-send.ts`,
  `ui/test/producer-send.test.mjs`, `ui/wasm/src/lib.rs`\*
- `packages/local/XKeys/` (3): `src/XKeys.cpp`\*, `test/XKeys-test.cpp`\*,
  `test/XKeysCaller.hpp`\*
- `packages/psibase_tests/include/` (1): `services/test/CheckerAsker.hpp`\*
- `packages/psibase_tests/src/` (1): `CheckerAsker.cpp`\*
- `packages/psibase_tests/test/` (3): `test_checker_accepts.cpp`\*, `test_service_count.cpp`,
  `test_verifier_keys.cpp`\*
- `packages/system/AuthRecover/` (2): `plugin/src/claim.rs`\*, `service/src/lib.rs`
- `packages/system/AuthSig/` (14): `client-plugin/src/lib.rs`, `client-plugin/tests/callers.rs`,
  `client-plugin/tests/checkers.rs`, `client-plugin/tests/common/mod.rs`,
  `client-plugin/tests/record.rs`, `client-plugin/tests/status.rs`, `plugin/src/lib.rs`\*,
  `plugin/src/signer.rs`\*, `plugin/src/status.rs`\*, `plugin/src/types.rs`\*,
  `service-rs/src/lib.rs`\*, `src/RAuthSig.cpp`\*, `test/src/AuthSig-pql-test.cpp`\*,
  `test/vectors/record-pql.json`
- `packages/system/Credentials/` (2): `plugin/src/claim.rs`\*, `service/src/lib.rs`
- `packages/system/MultiAuth/` (11): `client-plugin/src/lib.rs`,
  `client-plugin/tests/checkers.rs`, `client-plugin/tests/new_keys.rs`,
  `client-plugin/tests/reads.rs`, `plugin/src/lib.rs`\*, `plugin/src/logic.rs`\*,
  `plugin/tests/logic.rs`\*, `query-service/src/lib.rs`, `service/src/lib.rs`,
  `service/src/tests.rs`, `service/src/tests/queries.rs`
- `packages/system/SetCode/` (1): `test/RSetCode-test.cpp`
- `packages/system/Transact/` (3): `plugin/shared/packed_claim.rs`\*, `src/RTransact.cpp`,
  `test/Transact-test.cpp`\*
- `packages/system/VerifyFalcon/` (1): `service/src/tests.rs`
- `packages/system/VerifyMlDsa/` (1): `service/src/tests.rs`
- `packages/system/VerifyP384/` (1): `service/src/tests.rs`
- `packages/system/VirtualServer/` (1): `service/src/lib.rs`
- `packages/user/CommonApi/` (5): `common/packages/common-lib/src/checkers.ts`,
  `common/packages/common-lib/src/transaction-bytes.ts`,
  `common/packages/common-lib/test/checkers.test.mjs`,
  `common/packages/common-lib/test/transaction-bytes.test.mjs`, `test/CommonApi-test.cpp`
- `packages/user/Invite/`: this list had three files of it. THEY ARE NOT IN THE TREE: the
  package has left, and nothing under that folder is tracked at next's 7ec7621ec5
- `packages/user/Ipfs/` (1): `service/src/tests/deploy.rs`
- `packages/user/Supervisor/` (7): `ui/e2e/client-host.mjs`, `ui/src/host/consent.ts`,
  `ui/src/host/evidence.test.ts`, `ui/src/host/key-ids.test.ts`, `ui/src/host/key-ids.ts`,
  `ui/src/plugin/empty-bytes.test.ts`, `ui/src/supervisor.ts`
- `packages/user/Vault/`: this list had six files of it, all under `ui/src/passkey/`
  (`checker-label.test.ts`, `invite.test.ts`, `new-form.testkit.ts`, `signing.test.ts`,
  `signing.ts`, `signup.test.ts`). NONE OF THEM HOLDS A NAME OF THE SEARCH ANY MORE:
  `invite.test.ts` holds none on next, where other work changed it, and the other five
  were taken to the whole hash by the browser side. The search finds nothing under that
  folder
- `programs/psinode/` (4): `tests/psibase.py`, `tests/psinode.py`,
  `tests/test_psibase_types.py`, `tests/test_signer_claims.py`. These are Python scripts
  of the node's tests, and THIS SET'S (H.9, "Who builds which part"); the C++ sources of
  that folder are the builder's of the node program written in C++
- `rust/psicl/` (4): `src/checker.rs`, `src/checkers.rs`, `src/driver.rs`,
  `tests/checkers_command.rs`
- `rust/node/psinode-native/` (12): `src/block_context.rs`, `src/claim_memory.rs`\*,
  `src/execution_context.rs`\*, `src/native_functions.rs`, `tests/claim_gas_checkers.rs`,
  `tests/index_threads.rs`, `tests/native_functions.rs`, `tests/nested_check_reuse.rs`\*,
  `tests/nested_reuse/mod.rs`, `tests/state_deltas.rs`, `tests/system_services.rs`\*,
  `tests/tail_calls.rs`
- `rust/node/psinode/` (1): `tests/consensus_sim/harness.rs`
- `rust/node/psitest/` (2): `tests/reject_callback.rs`\*, `tests/run_action.rs`
- `rust/psibase_checker_list/` (2): `src/lib.rs`, `tests/vector.rs`
- `rust/psibase/` (16): `src/block.rs`\*, `src/checkers.rs`\*, `src/claims.rs`\*,
  `src/crypto.rs`\*, `src/main.rs`\*, `src/native_tables.rs`\*, `src/rpc.rs`\*,
  `src/services/auth_sig.rs`\*, `src/tester.rs`\*, `src/verifier.rs`\*, `tests/claim_ids.rs`\*,
  `tests/claims_vectors.rs`, `tests/id_as_account.rs`, `tests/p384.rs`\*,
  `tests/sign_for_block.rs`\*, `tests/wif.rs`

`rust/psicl` IS ANOTHER KEEPER'S, AND IT IS COMPILED WITH THE TOOL. It is a member of the
Rust workspace (`rust/Cargo.toml`) and is built by the same command as `psibase`
(`CMakeLists.txt`: `cargo build -r --bin psibase --bin psicl`). Before the commit that
turned it, it formed a `psibase::Claim` with the member `service`, an account made from 8
bytes, and read that member back (`src/checker.rs`; read then), and its `code_id` gave 8
bytes. So it did not compile once the member was widened, and "no edit of it is planned
here", as this text had it, could not stand. IT CHANGES IN Hc, BY A COMMIT OF ITS OWN,
WHICH RIDES IN Hc'S LANDING (RULED). Its two members have the names of the width now:
the claim's member is `verifier`, and what gave 8 bytes as `code_id` gives the 32 bytes
of the hash as `code_hash` (its keeper's names, taken here on its keeper's word: that
commit was not read for this text). The browser side keeps it, and nobody of this set
edits it. Its keeper is told before Hc's first commit, with this list and the library's
new names (H.7); and Hc does not land without that commit, which the check holds (below).
By a search three of its sources hold about 110 lines that name an id or the member, some
for another reason; with its tests it is about 300 lines.

BEYOND THE ID. The type of the claim's first member changes under every file that forms,
holds or reads a claim, whether or not it names an id. A second search, for the claim's
type, its member, the checkers' three actions and `aggregateFinality`, gives 245 files
more. It is wide on purpose and holds files that will not change. For a file that a
compiler reads, the compiler's list, once the member is widened, is the true one. FOR A
FILE THAT NO COMPILER READS IT IS NOT, and those have a list and a check of their own,
below. By place:

`NEXT.md` 1, `apps` 4, `doc/consensus` 19, `libraries/net` 14, `libraries/psibase` 32,
`packages/deprecated/EthBridge` 1, `packages/local/XAdmin` 2, `packages/local/XKeys` 2,
`packages/local/XRun` 1, `packages/local/XSignup` 2, `packages/psibase_tests/include` 3,
`packages/psibase_tests/src` 4, `packages/psibase_tests/test` 2, `packages/system/AuthRecover`
1, `packages/system/AuthSig` 1, `packages/system/Credentials` 1, `packages/system/Producers` 5,
`packages/system/Transact` 5, `packages/system/VerifyBls` 4, `packages/system/VerifyBr1` 2,
`packages/system/VerifyFalcon` 1, `packages/system/VerifyK1` 3, `packages/system/VerifyMlDsa` 1,
`packages/system/VerifyP384` 1, `packages/system/VerifyR1` 3, `packages/user/Bridge` 2,
`packages/user/Escrow` 3, `packages/user/Ex` 19, `packages/user/Explorer` 1,
`packages/user/Hosts` 2, `packages/user/Invite` 1, `packages/user/Merkle` 1, `packages/user/Psi`
3, `packages/user/Relay` 7, `packages/user/Supervisor` 3, `packages/user/Tokens` 1,
`packages/user/UnionVote` 1, `programs/psitest` 2, `programs/snapshot` 2,
`rust/node/conformance` 2, `rust/node/psinode` 15, `rust/node/psinode-difftest` 6,
`rust/node/psinode-native` 28, `rust/node/psinode-net` 6, `rust/node/psinode-prover` 9,
`rust/node/psinode-replay` 1, `rust/node/psitest` 1, `rust/psibase` 13, `tools` 1

THE FILES NO COMPILER READS. TypeScript, Python, shell, JSON, WIT and GraphQL: nothing
fails to build when one of them still says `service` of a claim's first member, or 8
bytes. Found by a search of those kinds of file for a claim's member `service`, a
record's claim, `aggregateFinality`, `verifier_for_key_type` and the call
`/native/admin/keys` (49 files), and for the texts "8 bytes", "code id" and "16 hex" in
WIT and GraphQL (11 files; a file may match for another reason). The five the second
reading named were read; the others are listed from the search. BY KEEPER:

- THIS SET'S, changed in Hc. The node's tests in Python, `programs/psinode/tests/`:
  `cross_engine.py`, `psinode.py`, `test_admin_login.py`, `test_block_signing.py`,
  `test_consensus_record.py`, `test_crash.py`, `test_psibase.py`, `test_psibase_types.py`,
  `test_signer_claims.py`, `test_snapshot.py`, `test_vault.py` (and `psibase.py`, above).
  The capture and live scripts under `rust/node/`: `psinode-config/capture/log_capture.py`,
  `psinode-difftest/capture/capture_chain.py`, `psinode-http/live/http_diff.py`,
  `psinode-options/capture/config_check.py` and `config_corpus.py`,
  `psinode-prover/capture/prover_check.py`, `psinode/live/bank_bench.py` and
  `delta_attest_live.py`. `packages/user/Bridge/live/two-chains.sh` and
  `packages/user/Relay/live/two-chains.sh`. The texts of the plugins' WIT files that say
  what a claim's checker is: `packages/system/AuthSig/plugin/wit/world.wit`,
  `MultiAuth/plugin/wit/world.wit` and `wit/deps/supervisor-roles.wit`,
  `Transact/plugin/transact/wit/world.wit`,
  `packages/user/UnionVote/plugin/wit/deps/supervisor-roles/world.wit`; and
  `packages/user/PowerPlay/client-plugin/api/schema.graphql`,
  `tools/schema-docs/page/tokens.client.schema.graphql`.
- THIS SET'S, changed in Hc, because it takes the answer of the node's own call for its
  keys as a claim (H.9): `x-admin`'s page. `packages/local/XAdmin/ui/src/lib/vault-key.ts`,
  which posts `/native/admin/keys` with `{service}`, compares `claim.service` and returns
  the answer as a claim (read). The post keeps its bytes, since the pair is a key
  (below); what the page makes of the answer changes. Its tests
  `test/admin-requests.test.mjs`, `admin-watch.test.mjs` and `create-flow.test.mjs`; its
  walks `e2e/admin-login.mjs`, `health-standin.mjs`, `production-secret.mjs`,
  `production-walk.mjs` and `vault-gate.mjs`; `ui/wasm/wit/world.wit`.
- MADE AGAIN BY THEIR MAKERS (below), and missing from the list of makers as it stood:
  `doc/consensus/vectors/inclusion-proof.json` (its cases with new producers and with
  `newConsensus` hold claims) and `leaving.json` (a `signer` with `"service":
  "verify-k1"`; read); `libraries/psibase/common/tests/rust-twins.json`;
  `packages/system/Producers/test/candidate-key.json`;
  `packages/user/Home/test/vectors/standing.json`. Which program makes each of these
  five was not read: Hc finds the maker or writes one, and the check of the vector
  files' makers (`tools/check-vector-makers.py`) gains each.
  READ AT Hc, AND RULED on 27 December 2026 (no test of the Rust side stays red waiting
  for a C++ program):
  - `inclusion-proof.json` was written by the C++ test
    `libraries/psibase/common/tests/inclusion_proof.cpp`. It has a Rust maker now,
    `rust/psibase/tests/inclusion_proof_vectors.rs`, told to write as the others; the C++
    test becomes a reader (`cpp-follows.md`).
  - `block-header-v2.json` holds a producer's claim too, inside the packed record of four
    of its headers, and was on no list: no pattern of words sees a claim in hex. Its maker
    is `rust/node/psinode-net/tests/block_header_v2.rs`. It gains a 23rd form of
    `refused`: a header whose producer's claim has a fixed part of 40. A CLAIM IN A HEADER
    AND IN A PROOF'S RECORD IS EXACT with the bytes around it (`header-v2.md`, L3); the
    longer shape of H.2 is a transaction's alone.
  - `leaving.json` is written by `rust/node/psinode-net/tests/golden.rs`, and
    `block-sections.json` by `tests/block_sections.rs` beside it: with the node's commit.
  - `rust-twins.json` is written by the C++ test `rust_twins.cpp`. Its 18 lines with a
    claim are written BY HAND, and the C++ `[twins]` case on the Linux build machine
    confirms them. The 17 lines of values, calls and the transaction are expected to
    stand. LINE 2, THE SCHEMA, WILL DIFFER and is taken from that run: the writer numbers
    a type without a name by how many types it met before, the hand kept the old
    numbers, and an optional hash is now met earlier (`cpp-follows.md` has the two
    numbers).
  - `candidate-key.json` is written by a test of the node
    (`rust/node/psinode/tests/consensus_sim/candidate_key.rs`) and copied to
    `packages/system/Producers/test/`: with the node's commit.
  - `standing.json` of `Home`: not read; the browser side's.
  - `packages/system/AuthSig/test/vectors/record-pql.json` and
    `packages/system/AuthSig/schema.bin` are written by ONE run of the C++ test
    `AuthSig-pql-test.cpp` on the running service, and the pages' prepared queries are
    compiled from `schema.bin`. THE TWO TURN TOGETHER, in one commit made from the files
    of the Linux build of this branch, and in no commit before it.
  A maker that is a test of a Rust crate is held to its file by that test, which fails
  where the file is not what it writes; `tools/check-vector-makers.py` runs the makers
  written in Python and has no compiler. What sees a claim packed in hex is the check of
  code named by hash (`tools/check-code-by-hash.py`: the 8 bytes of a `verify-` account,
  or 8 zero bytes, before one member of bytes).
- THE PROVERS' FIXTURES: TAKEN AGAIN AT Hc BY THEIR MAKER, ON THE RUST NODE PROGRAM.
  `rust/node/psinode-prover/fixtures/keys.json`, `prover-check.json` and, found by no
  search of text, the recording `tap-a.reduced.p2pcap.gz`. This text had the first two
  "made again by their makers". Their maker is `capture/prover_check.py`, which boots
  chains with a node program and records what it does with keys, and
  `prover-check.json` is its record of a run on the node program written in C++, which
  runs no keyed chain after Hc. That record can then be made by nothing. NO TEST IS
  LEFT READING A FILE NOTHING CAN MAKE:
    - THE MAKER IS THERE, AND NO NEW PROGRAM IS WRITTEN. The script takes `--psinode-rs`
      and then makes the same checks on the Rust node program; `keys.json` and the
      recording were last taken so (the crate's `NOTES.md`; read). At Hc it is run so
      again and all three files are that run's: `keys.json`, the recording, and
      `prover-check.json` as the record of the Rust node program's run;
    - what the script must write. Where it forms a claim (`signed`, and where it sets
      a producer's key) it reads the hash on the chain it booted, as every former does
      (5.5), and `producer_keys` then hold claims with `verifier`. `keys` and
      `config_vectors` are KEYS, named by their type: they keep their bytes and their
      lines (H.2). About 60 lines of the script;
    - the tests that read the files (`tests/cpp_keys.rs`, `tests/node_signatures.rs`),
      about 50 lines. `config_lines_written_by_the_node` compares keys where it
      compared claims. `key_encodings_the_node_was_given` holds the crate to what the
      recorded node did with each of 17 encodings; its list of four that the other
      program took goes, since this one refuses them (INFERRED: the Rust node program
      loads a key through this crate). `the_recorded_run_passed` asserts the new
      record's counts. `blocks_signed_with_every_kind_of_key` waits for this recording
      today, under a mark that expects it to fail (read: the recording's blocks are of
      an older form): the recording is taken ONCE, after the bytes have moved, and the
      mark goes then;
    - WHAT IS LOST, and owed back with the other program's step (H.9): the comparison
      with that program.

  THE OTHER FORM, the record and the two tests that read it out of the tree until that
  step, is about 20 lines; it loses the same comparison, and the pin of the 17
  encodings with it. RECOMMENDED: the first, about 110 lines. (That the script's part
  for key encodings runs on the Rust node program is by the crate's notes: nothing was
  run here. The corpus of `psinode-difftest` holds recorded blocks as well, by the
  words of `tests/node_signatures.rs`, and is taken again by its capture script, listed
  above: NOT READ.)
- A KEY AT REST KEEPS `service` BESIDE `rawData`, AND MAY (H.2). Listed so that the
  check is told, file by file, where that pair is a key and names no code. `ClaimKey` in
  both libraries (`rust/psibase/src/block.rs`, `block.hpp`). The `key` line of a node's
  options file and `--key`: `rust/node/psinode-options/src/config.rs` (`rewrite_keys`),
  `rust/node/psinode-prover/src/software.rs` (`prover_from_key_option`), and ten lines
  of `programs/psinode/main.cpp`. The node's call for its keys
  (`rust/node/psinode/src/producer.rs`) and `vault-key.ts`, which posts it. `keys` and
  `config_vectors` of the provers' `keys.json`, and the key lines of
  `tests/cpp_keys.rs`. (All read.) And, from the search and NOT READ: the captures of
  the options file (`psinode-options/capture/config_check.py`, `config_corpus.py`), and
  whatever else writes or reads a `key` line. Each is on the check's list as MAY STAY,
  with this reason.
- ANOTHER KEEPER'S: THE BROWSER'S HOST. LISTED, AND EDITED IN NO STEP OF THIS SET.
  `packages/user/Supervisor/ui/src/host/inclusion-proof.ts`, which reads a claim as
  `{service: account, rawData}` and `aggregateFinality` as an optional account, and is
  strict by its own words (read); `inclusion-proof.test.ts`; `consent.ts`,
  `evidence.test.ts` and `transaction.ts` beside it;
  `packages/user/Supervisor/ui/src/queries/record.graphql`;
  `packages/user/Host/plugin/types/wit/world.wit`, whose claim has a `checker` of
  "EXACTLY 8 BYTES" (read): what that text says of `checker` after the width is its
  keeper's to write. With them the files of `Supervisor` (7) and `Vault` (6) in the first
  list above. `CommonApi`'s `common-lib` IS NOT AMONG THEM, as this text had it: its four
  files of the first list (`src/checkers.ts`, `src/transaction-bytes.ts` and their two
  tests) are THIS SET'S and change in Hc (H.7). Their keeper changes the others, in the
  landing of Hc (H.9, "Which pages are red").
- THE BROWSER SIDE IS WIDER THAN THE LISTS ABOVE, BY ITS KEEPER'S OWN SEARCH (taken from
  the keeper's reading of H.7 and of this section; every path below is tracked at next's
  7ec7621ec5, each asked of that commit). What it keeps, by folder: under
  `packages/user/`, `Supervisor`, `Vault`, `Home`, `Host`, `Profiles`, `Hosts` and
  `KeyRoots`; `packages/system/Accounts`; the `ui` folders of `MultiAuth`, `AuthSig` and
  `AuthDelegate`; `packages/shared-ui`; `rust/psicl`, `rust/psibase_broker` and
  `rust/psibase_vault`. (Its keeper names two folders more under `packages/user/`:
  nothing under either is tracked at that commit.) For the 17 names and the old names of
  H.7 the first list is complete for those folders. Beyond it the search finds 35 files
  that say "8 bytes", "8-byte" or "16 hex" beside "checker" or "code" (the number after
  each is the search's count of lines; the keeper did not read them one by one):
    - `packages/shared-ui/lib/fingerprint.ts` 1;
    - `packages/system/Accounts/`: `cli-view/tests/screen.rs` 1, `ui/src/page.test.ts` 1;
    - `packages/system/AuthSig/ui/`: `e2e/account-page.mjs` 1, `e2e/security-mock.mjs` 1,
      `site/hooks.js` 2, `site/security-data.js` 2;
    - `packages/system/MultiAuth/ui/`: `e2e/shared-account.mjs` 1,
      `new/account-page/key-member.test.ts` 3, `new/account-page/security.test.ts` 2,
      `new/src/account-hooks.js` 1;
    - `packages/user/Home/ui/`: `e2e/roles.mjs` 1, `src/intro-wire.ts` 1,
      `src/roles-core.test.ts` 2, `src/roles-core.ts` 2, `src/roles-hooks.test.ts` 1;
    - `packages/user/Supervisor/ui/src/`: `auth-record.ts` 2, `auth-record.test.ts` 2,
      `host-submit.test.ts` 4, `host/publish-roots.ts` 1, `host/publish-roots.test.ts` 2,
      `host/publish-roots-doors.ts` 1, `host/publish-roots-doors.test.ts` 2,
      `host/roles-wire.ts` 2, `host/roles-wire.test.ts` 1, `sign-in/device.ts` 3,
      `sign-in/device-record.test.ts` 1, `sign-in/owner-tx.test.ts` 4,
      `stored-checker.ts` 1 (and 11 such lines in `e2e/client-host.mjs`, which the first
      list has);
    - `rust/psicl/`: `README.md` 2, `src/brokerd.rs` 1, `src/main.rs` 1,
      `tests/checkers_on_node.mjs` 1, `tests/new_form_walk.py` 4, `tests/pty_test.py` 1.

  The pages that SHOW a key's checker (`Accounts`, `AuthSig`, `MultiAuth`, `Home`'s
  roles) are in it. ITS SIZE: 35 files and about 60 lines beyond the lists above, by the
  search; and by its keeper's word the two figures of H.9, about 1,000 lines of the hosts
  and pages and about 300 of `rust/psicl`, are too small to hold its side. The keeper
  gives no figure in their place. THE CHECK HAS THESE FILES FROM Hb, AS THE BROWSER
  SIDE'S: it asks those three texts of every file, on a line that says `code` or
  `checker`, and its list as built has 62 files under that keeper: 38 that form or sign a
  claim, 8 that show a key's checker, 12 texts and 4 that may stay. Four of the 35 are on
  no list, because nothing on their lines is of a code's name (read): the two of
  `Accounts` give the size of a file in bytes, and `src/brokerd.rs` and
  `tests/pty_test.py` give the hex digits of a socket's name. `src/intro-wire.ts` gives
  those of a label, and is listed as what may stay.
- ANOTHER KEEPER'S, AND READ BY A COMPILER: `rust/psicl`, as said above. Its keeper's
  commit, in the landing of Hc.

THE CHECK THAT FAILS IF ONE IS FORGOTTEN: `code-is-named-by-its-hash`, a check of the
tree in the form its others have (`tools/check-code-by-hash.py`, entered in
`rust/CMakeLists.txt` beside `no-home-paths`, with `code-is-named-by-its-hash-unit` for
the patterns' own cases; the names are ours). It reads the tracked files by pattern and
needs no build:

- THE PATTERNS. The 17 names of the first search, in every file. EVERY OTHER OLD NAME,
  in every file: `verify_by_id`, `checker_id`, `checkerId`, `ZERO_ID`, `not_an_id`,
  `CODE_BY_ID_HAS_TAIL_CALL` and `id_as_account` (H.7). THE WORDS THAT SAY "id" OF CODE,
  in every file, comments and the names of tests with the rest: "id of the code",
  "code's id", "code id" and "named by its id" wherever they stand; and "by its id", "an
  id is" and "whose id" where the same line, the one before it or the one after it has
  a word for code (`code`, `checker`, `claim`, `verif`). In the kinds of file no
  compiler reads: a claim's first member read or written as `service`
  (`claim.service`, `claim["service"]`, `"service": "verify-`, `service: account,
  rawData`), `aggregateFinality` typed as an account, `verifier_for_key_type`, and the
  texts of H.7 that say 8 bytes, 16 hex digits or 16-byte entries of a code's name. And,
  in every source file, an action formed with the method `verifySys` beside a member
  `service`, outside the one place of each language (H.5);
- WHAT THE WORDS FIND, by a search at this commit. The four phrases: about 370 lines.
  The three wider ones: 507 lines in 275 files where they stand alone, most of them of
  a request, a block or a row, and 227 lines in 85 files beside a word for code. That
  is why the three are asked with a neighbour: a check of the whole tree must not fail
  on "a request, by its id" in a file of another keeper. THE OLD NAMES AND THE WORDS
  FIND 115 FILES THAT THE 17 NAMES DO NOT: 89 by the names and the four phrases, 26
  more by the three. None of them is among the 126 above, and many are another
  keeper's. The check's list has them all from Hb, each read then. (The neighbour's
  rule is ours to settle; the unit has each phrase with a neighbour and without one.)
- THE LIST: the script holds a list of the files that may still match, each with its
  KEEPER, the STEP that mends it, and its KIND: it FORMS OR SIGNS a claim; it SHOWS
  one; it is a text; or it MAY STAY, with the reason (a key at rest, H.2; words of that
  shape about a chain, a channel, a block or a file; a line of history). An entry that
  may stay names its pattern and the number of its lines, so that one line more in that
  file fails. A file that matches and is not on the list fails the check. So does a
  file on the list that no longer matches: the list can only shrink, and it is always
  the truth;
- WHEN: it lands in Hb, by itself, with every file of this section on its list (test
  16a of H.8). Each commit of Hc takes off what it mends, and the other keepers'
  commits take off theirs. THE SECOND MODE IS THE LANDING'S: it fails while any entry
  is this set's, AND WHILE ANY FILE THAT FORMS OR SIGNS A CLAIM IS LISTED, WHOEVER
  KEEPS IT. Hc's last commit runs it, and Hc is not landed while it fails: "rides in
  the same landing" is held by the check and by no promise (H.9; H.11, 16). What may be
  left then is what only SHOWS a claim, by keeper and with 5m as its step; what may
  stay; and the texts that tell of the id on purpose, as a line of history.

THE VECTOR FILES AND THEIR MAKERS. Made without a node, by `claim_vectors.py`:
`signed-transaction.json`, `code-hash.json` (it was `code-id.json`), and `checkers.json`.
BUILT, AS THE FIRST COMMITS OF Hc (H.9): the program first, then the three files as it
writes them. `code-id.json` stayed in the tree from there, written by no program, until the
commit that moved the two tests of the Rust node which took it when they were compiled
(H.9, "The shape of the held pair"): that commit took native table 31 out of the Rust node
and removed the file. With the three the program writes `stored-code.json`
and `code-window.json` again, for one line of text in each that said "id" of code where
there is none any more; no case's bytes moved in either. NO PATTERN OF THE CHECK FINDS THOSE TWO LINES, and none was added:
the words are "its id" and "an id", which beside a word for code are in 145 and in 308
lines of the tree, most of them a block's id or an account's, and the second line has no
word for code but "encoder". They were found by reading.
READ: the program wrote five files (those two, `claim-gas.json`, `stored-code.json` and
`code-window.json`), and `checkers.json` was not one. It came into the tree as a file
alone and nothing wrote it. It is the program's sixth file since Hb: the program first
wrote the file as it stood, byte for byte, and only then was changed. The program's own
`--check` holds it to its six, and `tools/check-vector-makers.py` runs it with the other
makers and names each file it writes, so that none of them is edited by hand. Holding a claim
or a record and made by a test of a node or of a library when it is told to write (the
`PSIBASE_WRITE_...` variables; 39 files of the tree name one): `candidate-key.json`,
`claim-without-service.json`, `consensus-change.json`, `consensus-finality.json`,
`consensus-record.bin` and `.json`, `block-header-v2.json`, `peer-messages.json`,
`delta-attest.json`, `delta-attest-rules.json` (with `delta-attest-rules.py`),
`state-delta-reference.json`. Which of them hold a claim's bytes and which only a block
id that moves was not read: each maker is run, and what differs is read before it is
stored. `vectors/README.md` names the reader of each on both sides.

THE LIST AS IT STANDS AT THE END OF Hc, by the check (`tools/check-code-by-hash.py`, which
holds every file with its keeper and its kind, and for a file that may stay the count of
each pattern and the reason). Of this set's files, what still FORMS OR SIGNS a claim in
the form that left is four files, and each waits for a program this set cannot run where
it was built:

- `rust/node/psinode-prover/fixtures/keys.json` and `prover-check.json`, with the
  recording: taken again by `capture/prover_check.py` on a chain the Rust node program
  boots (above). The script is turned: it forms each claim with the hash it reads on that
  chain. The two tests that read the files turn with the files;
- `doc/consensus/vectors/peer-messages.json`: the capture taken again on a Rust node whose
  packages name code by the hash. Its tests wait under a mark that expects them to fail;
- `doc/consensus/vectors/join-fallback.json`: written again by the test of the node program
  written in C++ (`cpp-follows.md`).

`packages/system/AuthSig/test/vectors/record-pql.json` was a fifth, with `schema.bin`. BOTH
ARE WRITTEN, as a Linux build of this branch wrote them in the write run of the C++ test
(above; commit 60a8ceaf7e), and every checker in them is the 32 bytes of a hash. The record
crate's one maker of a key takes `[u8; 32]` by its type since
(`packages/system/AuthSig/record/src/lib.rs`, `key`), and the words that refused another
width are said nowhere. The check keeps the vector among the files that may stay: its rule
5 says an account's number is 8 bytes, on the line that names
`rust/psibase/src/checkers.rs`.

READ AT Hc, AND WHAT EACH IS:

- `doc/consensus/vectors/delta-attest-rules.json` and its maker: the ten members `claim`
  of its keys hold a KEY BY ITS TYPE, `service` beside `rawData`, and no claim of the
  chain. No test reads the name: the test of the Rust node reads `public`, and the test
  written in C++ reads `claim.rawData`. RULED on 28 December 2026: the file and its maker
  keep their bytes. A hash written there would be read by nothing, and no test would see
  it go stale. The member's name is turned to say a key the next time the maker is run,
  together with the C++ reader.
- `rust/node/psinode-native/tests/data/index-block-vectors.txt`: of the present form. The
  test that makes it holds it to what the node writes; what a pattern finds in it is a
  producer named 0 before a claim of 32 bytes.
- The scripts that form a claim (the five capture and live scripts under `rust/node`, the
  two `two-chains.sh`, `tools/roles-demo/roles-demo.sh`, and the admin page's
  `e2e/production-walk.mjs`) read the hash from `GET /common/checkers` where they form it.
  NONE WAS RUN ON A CHAIN at Hc: each needs a chain booted from this set's packages. The
  roles demo takes the hash as the one line `psicl checkers <account>` prints, which is its
  keeper's to turn.
- A key as the node's call for its keys takes and answers it (`/native/admin/keys`:
  `service` beside `rawData`) STAYS wherever it is that and no claim: in the Python
  library of the node's tests and its callers, in the capture scripts, in the admin page.
  The check lists each such file with that reason.
- The texts. `claims.md`, `tail-calls.md`, `cpp-follows.md` and `NEXT.md` say the hash
  wherever they state a rule. THIS TEXT keeps its sections 3 to 5 as they were written,
  before the whole hash: they tell the id of 8 bytes, the table that bound it and the names
  that went with it as the step this section replaces, and this section names them to say
  what left. It is read with H.1 to H.11 over it, and it is not rewritten.

### H.11 Open points

OURS, AND SETTLED HERE (each can be reopened by whoever builds it, with a reason). The
first is the one to read before the rest is taken:

1. **How an action names code.** SETTLED: form B of H.5, the hash in the action's data,
   in `call` itself: one rule for the entry, a call by verify code, a service's question
   and a posted run. Not taken: an account resolved in the list in office (form A); a new
   call of the node. It is a hard-fork change of what `call` means for verify code and
   under `flags` 3, and it is the one point of this section that changes how a service is
   written, so it is said to the owner with the rest.
2. The order, and no padded form. SETTLED: C of H.9.
3. The member's name. SETTLED: `verifier`, renamed in the width landing (H.2).
4. What code named by its hash is told. RULED after the second reading: nothing of
   itself and nothing of who called it, sender 0 and `service` 0 in all four places and
   at the root (H.5, with the pin).
5. The vector file's name. SETTLED: `code-hash.json` (H.4).
6. A posted run in the mode `verify`. SETTLED, the row's writer read (`x-run`, H.5):
   `verify` forms the entry in the one place; `post` and `postFor` refuse the mode; the
   node's root holds the row whoever wrote it. (SINCE 4.5: `verify` posts the
   transaction's row and forms no entry; nothing writes a row in the mode `verify`.)
7. Bytes of the old form. SETTLED: no claim; test 2 of H.8 says how the unpacker is held
   to it.
8. The compile step at V4 (H.3). SETTLED as the second reading has it: admission refuses a
   claim, a compiler's failure is the node's own. It changes what 4.3 counts as a refusal
   of V4, which is built: written and built with Hc.
9. `psibase code-id`, the tool's command that prints an id (`rust/psibase/src/main.rs`).
   SETTLED: it prints the whole hash, under the name `code-hash`.
10. Where the entry action is formed. RULED: in one place for each node program,
    `make_verify` and `makeVerify`, and every other door calls it (H.5, with the table of
    what is folded when).
11. The key of a run's instances. SETTLED: what names the code, an account or the 32
    bytes, never shared between the two kinds (H.5; test 8a).
12. No text and no name keeps "id" for code. RULED (H.7), and held by the check on
    every old name and on the words (H.10). The new names are ours: `checker_hash`,
    `verify_by_hash`, `ClaimHashes`, `ZERO_HASH`, `not_a_hash`, `codeHash` in
    `checkers.json`. Ours too: the three wider phrases are asked beside a word for code
    and not alone (H.10 has the counts that say why).
13. The node program written in C++ at Hc. RULED ANEW, SINCE THAT PROGRAM HAS A BUILDER
    OF ITS OWN: this set edits no file of it. Its claims rule (`headerValidation.hpp`),
    its checks at a write (`NativeFunctions.cpp`), the lines its compiler forces and
    its tests are that builder's, who follows the Rust node and builds 5.2 whole. The
    smaller way this point had, two rules by hash in Hc and a refusal in words, is
    built by nobody (H.9, which keeps the count of lines as information). The program
    is behind `PSIBASE_BUILD_CPP_NODE`, off unless asked for.
14. The C++ builds of `Producers` and `AuthSig`. SETTLED: out of the build at Hc, with
    the one test case H.9 names, to come back with the other half.
15. `programs/snapshot`. SETTLED ANEW: the same builder's as the node program written
    in C++ (13), and edited by no step of this set. What the library forces there, and
    the node's one place it moves to in 5c, are in H.9 and 5.3. The other way, the two programs checking no
    signature of their own and leaving it to the node that loads, was not weighed: what
    uses them beyond the tests was not read.
16. The files no compiler reads, and the other keepers' files. SETTLED: a list by
    keeper and a check of the tree (H.10). RULED: Hc LANDS AS ONE SET, with the browser
    host's change and `rust/psicl`'s in it, each by its keeper's commit; head never
    stands with every signing page red. Both keepers are told BEFORE Hc's first commit,
    with H.10's list and H.7's names, and Hc does not land without their commits: the
    check's second mode fails while any file that forms or signs a claim is listed,
    whoever keeps it. `x-admin`'s page is taken as this set's because it speaks the
    node's own call. If it has another keeper the list says so, and that keeper's commit
    is one more of the set.
17. A key at rest. SETTLED, ours: `ClaimKey`, the `key` line of the options file, `--key`
    and the node's call for its keys keep their bytes, and their first member names
    the key's TYPE and no code (H.2). Not taken: a member of its own name there.
18. The provers' fixtures. RECOMMENDED, and to be ruled before Hc starts: their maker
    takes all three again on the Rust node program, about 110 lines; what is lost, the
    comparison with the other node program, is owed back with its step (H.9, H.10).
19. What of Hb lands when. SETTLED, ours: the check at once; the makers and the three
    vector files as Hc's first commits (H.9).

## Step 5: the producers' list by hash, the relay, what a signer is told

NOT BUILT, but for the steps that 5.12 marks BUILT. This is the text the step is built
from, tests first: the rules (5.2 to 5.8), what moves in `claims.md` (5.9), the tests that
fail first (5.10), the open points (5.11), and the order of the build with what the node
program written in C++ owes after each step (5.12). It is built in Rust and waits for
nothing on the other side.

READ AGAIN ON THE WHOLE HASH. This step was written by id and read a second time against
the code. Then it was decided that a claim names its code by all 32 bytes ("The whole
hash", above), and the step was read again, against that section and against what the
second reading found. The section numbers are kept. The numbers of the tests of 5.10 are
kept: a struck test keeps its number and the word STRUCK, and a new one has a letter. What
it says of the code as it stands was read in the tree this set stands on. Where a
statement rests on a search, or on this text, and not on a function's body, it says NOT
READ or INFERRED; where it rests on the second reading and was not read again for this
text, it says (second reading).

STRUCK, because it was there only while 8 bytes could name two codes:

- the binding of an id, wherever the step leaned on one: in the auth state (5.2), as the
  ground of P1 (5.3), in C1 (5.4), in the relay's tie (5.6);
- "one id names one code in a list" (5.2), with its check of a record that comes in a
  header;
- T2, the relay's second check, and "why asking after the proof was run is enough" (5.6);
- "what a checker calls in its turn", and step 5h whole (5.6, 5.12);
- the open point for the owner about a chain shut out by one stored module, and point 14
  (5.11);
- tests 2, 4, 30, 36a and 36b, and the clauses of tests 1, 5, 11, 20, 25 and 33 that spoke
  of a binding or of an account's number taken for an id (5.10).

GONE WITH IT, because it was kept only so that the second check covered every signature
(5.6 says why of each): `verifiers` in the relay's claim and in a channel's row; the text `a
signature of the proof is checked by code the claim does not name`, and test 27; the rule
of a change of the sending chain's producers, `register the chain again`, and test 28; T1
as the chain service's question, and test 33; step 5l as a step; place 3 of the relay.

MENDED AFTER THE SECOND READING, each where it stands: what a write may do to the list,
one rule stated by its result (5.2); the list made in one place (5.2); the ground of P1,
the compile step, the engines and the ceiling of a listed run, the limit of open calls
(5.3, 5.4); the loaders of a snapshot (5.3); the boot, and what a prover's claim names
(5.5); a record and a checker that the sending chain has left (5.6, open); the block in a
refusal, as bytes (5.8); the tests that could not fail, and the rules that had none
(5.10); the sizes (5.12).

Why it is needed. Since step 3 the first member of a claim names CODE in a transaction's
claim and still an ACCOUNT in a producer's claim. The relay's checker is verify code: it
can look up no account, so it can have a signature of another chain's producers checked
only by code which that chain's record names as code. Until a producer's claim names its
checker's code, no message crosses between two chains, and two entries of the full test
run stay red by plan (3.3, "The relay, with step 5").

MENDED AFTER THE SECOND READING OF THE WHOLE-HASH TEXT, each where it stands: where P1's
list comes from, and a state signature that was checked on the whole state (5.3); which
profile listed code has from Hc to 5c (5.3); the third loader (5.3, H.9); C1 asks the
list (5.4); the one checker in the tree that calls code (5.4); every former of a
producer's claim in one step (5.5, H.9); where a descent's list is built, and the list
settled once (5.6, 5.11); the 32 units of a call (5.7); the test of the compile step,
written so that it can fail, and the ceiling's edge (5.10); the ceiling's mark in one
place (5.3); the sizes (5.12).

MENDED AGAIN AFTER THE NARROW READING OF THOSE MENDS, each where it stands: C1 lands in
the width, and C2 and C3 after it (5.4, 5.12); the file's loader hands the list of the
record in office, and asks who signed before it runs a check (5.3); the cases of test
11b, and what `get_base_auth_services` gives (5.3; H.8); what the third loader holds a
loaded record to (5.3; test 18); the node's call for its keys keeps its bytes (5.5);
whether stored code can stand without a count, asked before 5k leans on a hold, and what
a hold by any account means for a checker that was left (5.11); the sizes (5.12).

ON THE RELAY ACROSS CHAINS: the tie between two chains is that two hashes are equal, and
the call makes it (5.6). The decision of 27 December answers the ask that stood open here.

### 5.1 What changes

| | Today (read) | With this step |
|---|---|---|
| The first member of a producer's claim | the number of an account that carries the flag `isVerify`, 8 bytes | the hash of listed code (5.2), 32 bytes. The bytes and the lookup land with the width (H.9); the rules of listed code after it (5.12) |
| How the node finds that code | a code row by account in the auth state, whose flag is asked | the record's list is asked for the hash; then the stored code of that hash in the auth state: the lookup of a transaction's claim (H.3), on another state |
| How that code accepts | anything it returns without an abort | the one byte `01`, as the code of a transaction's claim (V5) |
| By which rules it runs | those of the version its row was stored under; a tail call is refused | those of code named by its hash (3.2), on the engines that count (5.3) |
| What it may call | an account the auth state has | listed code, by hash (5.4) |
| Counted and billed | not counted; not billed | counted, under one fixed ceiling; held to no budget; billed to nobody (5.3). TURNED BY THE OWNER'S WORD (24 December 2026: "a white listed set has no gas limit"; applied here on 27 December 2026): listed code is NOT counted and has NO ceiling. This cell, P3 and the ceiling of P4 (5.3) and step 5c of 5.12 as far as they count listed code are rewritten when that step is taken up; none of it is to be built from the text as it stands |
| `Producers` proves a candidate's key by | the account the claim names, whose flag it asks | the hash the claim names, which the list must have (5.5) |
| The relay's claim names | the account `verify-rly` | the hash of the code that account holds on the receiving chain (5.6) |
| The checkers of a sending chain's producers | account and hash, compared with the receiving chain's own list | the hash in the sending chain's record, by which the relay's checker calls. Nothing is compared (5.6) |
| The need of a relay proof | one figure by count | a function of the proof's shape; proposed, and waiting for measurements (5.7) |
| A refusal names the block the node used | no (`claims.md`, section 4, says it does) | where a claim's code does not accept: as bytes, beside the refusal's cause (5.8) |

### 5.2 The list

**Listed code** is code whose hash stands in `services` of a consensus record, in an entry
of `vmType` 0. Nothing else makes code listed: not being stored, not being held by an
account that some key's record names.

**The record's bytes change.** `Consensus` keeps its four members, and an entry of
`services` stays `{codeNum, codeHash, vmType, vmVersion}`. Three places of a record named
a checker by an account's 8 bytes and name it by its code's 32: the first member of a
producer's `auth`, the first member of its `finality`, and `aggregateFinality`. A record
is 24 bytes longer for each of them it holds; every header that carries a record changes
with it; and `header-v2.md` moves wherever it lays a record out (H.2, H.6). 32 zero bytes
name no code (`header-v2.md`, L4).

Where the list lives, and who writes it. None of this moves:

- in the status row, as `consensus.current.services` and, while a change is pending, the
  pending record's. A header's `consensusState` is the hash of the status row's
  `consensus`; a header that changes a record carries the new one in `newConsensus` and
  code of the new list in `authCode` (`header-v2.md`);
- THE NODE ALONE WRITES IT, at the end of a block (`update_auth_services`,
  `rust/node/psinode-native/src/block_context.rs`): one entry for each account whose code
  row carries the flag `isVerify` and whose code is stored, with that code's hash. It is
  written where no change is pending and in the first block, from the accounts the block
  touched; the first block after a change ends reads every code row (second reading). A
  service's write of the status row cannot change the services side
  (`verify_status_change`, `native_functions.rs`);
- which accounts carry the flag is the chain's authority's: the first block, and
  `setcode`'s `setFlags`, which takes the sender only where it is `setcode` itself and
  aborts while a change is pending (second reading). "The chain's authority decides what
  is listed" therefore reads: whoever may act as `setcode`, and any privileged writer of a
  code row. Who holds that account's authority was not read;
- a node keeps the list's code in a small state of its own, the auth state, advanced by
  `newConsensus` and `authCode` (`header_validation.rs`, `copy_services` and
  `update_services`). A node that runs blocks also makes it from the state's rows when the
  record changes (second reading). A producer's signature is checked against the auth
  state and nothing else.

THE LIST IS MADE IN ONE PLACE. Today it is made in two, and they differ (second reading):
the end of a block lists a flagged account only where its code is stored, and the loader
of a snapshot file lists every flagged row (`get_auth_services`,
`rust/node/psinode/src/load_snapshot.rs`). One function makes the list, by the block's
rule, and both call it (5c).

How an entry is found, and what a record's claims must name. TWO FUNCTIONS OF THE LIBRARY
ANSWER IT, for the node, for `Producers`, and for the relay, which reads another chain's
record. They live with the record (`rust/psibase/src/block.rs`):

    Consensus::listed(hash)          the entry of vmType 0 whose codeHash is the hash, if
                                     any; none for 32 zero bytes
    Consensus::claims_are_listed()   THE CLAIMS RULE: every producer's auth, every
                                     producer's finality and aggregateFinality names an
                                     entry by listed, or names no code

The first is built by id (5a) and is restated with the width (Ha of H.9): all 32 bytes
are compared, where a beginning was. It is asked of a LIST as well as of a record, since
the auth state keeps the list beside its code (`BlockAuthState.services`, `fork_db.rs`;
read) and P1 of 5.3 asks there (5.3 says how the list reaches the check from each
caller). The second WAS written twice before this step, each time comparing `codeNum`
with a claim: in the node (`check_claims`, `header_validation.rs`) and in `Producers`
(`check_change` of the service; read then). BUILT: the node calls the library's
(`check_claims_are_listed`, `header_validation.rs`) and the rule is not written in the
node; the service's `check_change` is gone, and no service calls the library's rule or
writes it: the node asks it at the service's put of the status row (5.5). Three more
places compared `codeNum` with a claim, in the relay's core: `commits_of`,
`key_services` and one line of `check_change`. Each calls `listed` (built). (Five
places and not four; and the relay's chain service compares two LISTS by account and
hash, in `require_verifiers`, which goes: 5.6.)

Two entries with one hash, two accounts that hold the same code, are one code: `listed`
gives the first of them, and nothing reads which.

**The auth state holds the list's code, and no account.** Today it holds, for each entry,
a code row by ACCOUNT with the flag (`write_code`), the stored code by hash
(`copy_code_by_hash`) and the limits for proofs. With this step a producer's claim is
found by its hash among the stored code (H.3), which is the lookup of a transaction's
claim read from the auth state, where it finds listed code and only listed code. (One
caller hands the chain's whole state today, so the listed mode asks the list before the
store and does not lean on that: 5.3.) THE LOOKUP IS NOT WRITTEN A SECOND TIME. The code
rows by account lose their one reader, the listed mode's lookup, and go (5c; that nothing
else reads them is INFERRED, and is asked by a search before they are removed). What the
auth state holds for a hash stays while ANY
entry of the list has that hash, and goes when the LAST such entry leaves: the code is
kept by the set of the list's code keys already (`update_services`; read). The auth state
is each node program's own and is in no hash: the node program written in C++ owes the
behaviour, not these rows.

**The code under a producer's claim stays.** `header-v2.md`, L5, has this rule by account,
for two writes. It is ONE RULE, STATED BY ITS RESULT. After every write a service makes,
this is true of each record the status row holds, the one in office and, where a change is
pending, the pending one:

    every hash that a claim of the record names is HELD BY AN ENTRY of that record's list:
    an entry of the record's own `services` has that hash; the code row of that entry's
    account, as the write leaves it, carries the flag `isVerify`, that hash and vmType 0;
    and a row of stored code of that hash with vmType 0 is there (H.3)

A write that would leave it false is refused. The node asks it at every write that can
make it false: a put of a code row (the flag taken off, the code replaced, `vmType`
changed), the removal of a code row, the removal of a row of stored code, and a service's
write of the status row with a new set's claims. No list of writes is the rule: a write
not named here that could make the sentence false is held to it as well. Refused at a
write of code with `a producer's claim names this verify service`, and at the write of the
status row with `a producer's claim names a verify service the chain does not have yet`.
The sentence is true of a chain from its first block, whose record is held to the claims
rule and whose list is made from the rows (below), so the rule never refuses a write for
what an earlier write left.

WHICH ENTRIES, AND READ WHEN. The entries are those of the record's own list, as the
status row has it at the write: not every flagged row of the state. The list is written at
a block's end, so an account flagged earlier in the same block is no entry yet. The rows
are read as the write leaves them: not as they were when the block began, and not by the
list's `codeHash` alone, which shows an account's old code until the block ends. Two
cases need both halves, and both are in test 13:

- the list has (X, H) and a claim names H. In one block Y is flagged with code H, and
  then X's code is replaced. REFUSED: Y is no entry of the list in office;
- X and Y are both listed with H. X's code is replaced: TAKEN, since Y's row holds H. Then
  Y's flag goes: REFUSED, though the list shows X with H until the block ends.

Today the node asks by ACCOUNT, where the flag goes and where the row goes, and nowhere
else (`check_no_claim_names`; read). Replacing a flagged account's code is asked nothing,
and by account it changed the producers' checker under their claims. Removing stored code
and changing `vmType` are asked nothing either; only `setcode`, a caller, keeps them from
happening (second reading). Such a write is taken today and the block is lost at its end;
with a change pending, every block after the change ends is lost until the code is put
back (second reading). The rule refuses the write itself.

So the code that checks the producers' signatures is replaced in three steps, by the
chain's authority and its producers, and never under a claim: a second account is flagged
with the new code, and is an entry from that block's end; the producers register their
keys again with claims that name the new hash (5.5) and are set; once that change is in
office, the old account's code may change or lose its flag. (5.11, point 2, has the other
way and why it is not taken.)

**The first block is held to the claims rule.** Today `check_consensus_change` asks
nothing of a change from a consensus with no producers (read), so a first block whose
producers' claims name code its own list lacks makes a chain whose second block nobody
can sign. With this step the first block's record is asked `claims_are_listed`, the one
thing that needs no consensus before it. It is not asked "a change changes one thing"; it
writes both sides. Refused in the rule's words, `a producer's claim names a verify service
the chain does not have yet`. The boot is what forms the first producers' claims, and it
moves with the bytes (5.5).

### 5.3 A producer's claim: the check, and when

IN THE NODE, ONE PLACE CHECKS EVERYTHING A PRODUCER SIGNS: `VerifyProver::prove`
(`rust/node/psinode-native/src/verify_prover.rs`), which runs the claim's code in the
listed mode on the state it is made with. OUTSIDE THE NODE A THIRD LOADER OF SNAPSHOTS
CHECKS BY ITSELF, through the tester (`programs/snapshot`: H.9, and "The loaders" below).
Who asks the one place, and what each holds when it asks (each caller's lines were read):

| What is signed | Asked by | The state it hands, and the list at hand |
|---|---|---|
| a block | `validate_block_signature` (`fork_db.rs`) | the auth state the block before left (`get_next_auth_revision`): out of a `BlockAuthState`, which holds the state and the list it was made from (`services`) |
| the commit of a set of state deltas | `validate_delta_commit_signature` (`fork_db.rs`) | the same |
| the signed messages between producers | `verify_block` and `verify_at_head` (`fork_db.rs`), through `verify_revision` | the state of `get_auth_revision`, taken out of a `BlockAuthState` |
| a signature a `BlockConfirm` carries; the proof of a state delta; the blocks of a snapshot | `verify_msig` (`psinode`'s `bft.rs`), `delta_proof.rs` and `snapshot.rs`, through `verify_revision` | a state the caller took out of a `BlockAuthState` (read in `delta_proof.rs` and `snapshot.rs`; the other callers of `verify_msig` were not read) |
| a snapshot's state, from a peer | `verify_snapshot_signatures` (`fork_db_snapshot.rs`), through `verify_revision` | the producers' `BlockAuthState` |
| A STATE SIGNATURE | `fork_db.rs`, through `verify_revision` | NO AUTH STATE. Where no change is pending it hands THE STORED STATE OF THE BLOCK ITSELF, the chain's whole state; where one is pending, the auth services the state keeps of the outgoing producers (`get_prev_auth_services`, `db.rs`). It holds the block's status row, whose record has the list |
| the state of a snapshot file | the file's loader (`verify_on`, `rust/node/psinode/src/load_snapshot.rs`) | a state the loader made, and the record IN OFFICE of the status row it loaded |

The check, in this order, the first that fails refusing the signature:

| # | Check | Refused with |
|---|---|---|
| P0 | the claim names no code (32 zero bytes): the proof is empty, and nothing is run. Unchanged | `a claim that names no service has the empty proof` |
| P1 | THE LIST HAS THE HASH: `listed` of the list the caller hands with the state (below) | `a producer's claim names code the consensus does not list` |
| P2 | a row of stored code of that hash is in the state handed (H.3) | a failure of the node's own, and none of the signature: an auth state is made from headers that carried the code |
| P3 | the module is admitted as V4 has it, under the limits for proofs the consensus announces and by the rules of code named by its hash | what ADMISSION refuses any code with; the tail-call text of 3.2. A failure where what admission took is compiled is a failure of the node's own, and none of the signature |
| P4 | it is run as H.5 enters code named by its hash (sender 0, `service` 0, the action `verifySys`, the strict profile), under the ceiling below, and returns the one byte `01` | the checker's own abort text; `the claim's code did not accept the proof`; `a producer's check is over the ceiling of a listed run` |

P1 ASKS THE RECORD, NOT THE STORE. With no binding to ask, "this code is not listed" and
"this node lost the code" would look alike if P1 were a lookup of stored code. So P1 is
`listed`, asked of the list, and P2 alone is the store's: the first refuses a signature
and the second is the node's own fault.

WHERE P1'S LIST COMES FROM. `verify_revision` and `VerifyProver::new` take a state and
nothing else today (read), so P1 as this text had it asked for a list its callers do not
hand. THE CHECK IS HANDED BOTH, AS ONE VALUE: the state and the list it stands for, so
that no caller can hand one without the other. Every caller but two takes its state out
of a `BlockAuthState` already and hands that (the table). The two others hold a record,
and hand its list: the state signature, the list of the record in office in the block's
status row, whose producers it checks the signer against; the file's loader, the list of
THE RECORD IN OFFICE of the status row it loaded. A status row holds two records while a
change is pending, and the loader's state at the footer is that of the one in office: it
moves only when a pending change is applied, and where the loaded row has a change
pending the loader writes that state as the outgoing producers' (second reading, in
`load_snapshot.rs`). It is built with Hc, since P1 is.

IN ONE CASE THE CODE DOES NOT DO THAT YET, AND 5c PUTS IT RIGHT (second reading of the
build; lines of `rust/node/psinode/src/load_snapshot.rs` at 689b0f23e9). Where the node
that a file is loaded INTO has a change pending in its own status row, the loader makes
its auth state from that PENDING record: it takes the pending record where there is one
and the one in office where there is none (:222-225), copies the code of that record's
services and makes the list from that record (:236-243), and checks the producers in
office on it (:336, :366) before it moves it. The same state goes to the footer's check
with the list of the loaded record in office (:1192-1198) and is written as the outgoing
producers' (:1209-1212). So until 5c the loader's state is the pending record's there,
and the record in office's everywhere else. It shows only where the pending change is of
the services' side and a checker of the producers in office calls code the pending list
lacks: the code under a claim itself is in both lists (5.2). The choice of the pending
record is older than the width, which made the list from the same record. No test loads
a file into a node whose own status has a change pending; 5c's first is that one.

THE FILE'S LOADER ASKS WHO SIGNED BEFORE IT RUNS ANYTHING. Today it runs the check for
EVERY signature of the file's footer, and asks afterwards whether the signer is a
producer: a good signature of a key that is none is noted and not counted
(`load_snapshot.rs`, where the footer's signatures are read; read). From 5c each such
run may go to the ceiling of 2^36 units, and a file with many signatures would keep a
loader running for as long as its writer likes. With 5c the loader asks `is_producer`
FIRST and runs the code of a producer's claim only; a signature of any other signer is
noted as not checked (test 18 has the case).

A STATE SIGNATURE IS NOT CHECKED ON THE WHOLE STATE. Found while the callers were read.
Where no change is pending, a state signature is checked in the listed mode ON THE
CHAIN'S WHOLE STATE: the block's stored state is handed where an auth state is expected
(`fork_db.rs`; read). By account that state answers as an auth state does, because the
listed mode asks the flag of the code row it finds (`ExecutionContext::new`,
`execution_context.rs`; read. This text named `get_code` for it, which does not ask
it). By hash it does not. Every code the chain stores is found there, so a lookup
alone would take a claim under unlisted code, and C1 of 5.4 would let a producer's
checker call any code the chain holds: one signature judged by two rules, by the door it
came through. Two things keep that out, and both are built in Hc:

- THE LIST IS ASKED BEFORE THE STORE, for the claim's code (P1) and for every code it
  calls (C1), whatever state is handed. The listed mode does not lean on what a state
  lacks;
- that caller hands the auth services the block's state keeps, as the callers beside it
  do: `get_base_auth_services` where no change is pending, beside
  `get_prev_auth_services` where one is (`db.rs`). The first gives the auth services of
  the newest consensus of the block the database was opened on, by its body (read here
  after the second reading: the part `AuthCurrent` of that block's light tree). WHERE
  THAT PART IS EMPTY IT GIVES NONE, and the caller refuses in the node's own words
  (`Missing auth services ..`): closed, and not open. Which states hold the part was
  not established at the second reading. Test 11b established it for a state taken from
  a peer: "A known limit", below.

Test 11b of H.8, in three cases. The same listed checker, which calls code the chain
holds and the list lacks, is refused in C1's words under a block's signature and under
a state signature alike; fails first by hash, since on the whole state the call is
answered. That case passes with the first of the two mends alone, so a second shows
that the caller hands an auth state: with the chain's own limit of open calls at 8, a
listed checker 14 deep is taken under a block's signature and under a state signature
(on the whole state it would be held to 8: "What stays different", below). The third is
a state signature for the head of a loaded state.

A KNOWN LIMIT, WHICH THE THIRD CASE HOLDS AS TODAY'S BEHAVIOUR (found by test 11b, 27
December 2026; RULED the same day: no mend in this step; gofractally/psibase#3506 is
the mend). The block's state keeps two parts of auth services: those of its newest
consensus, and, while a change is pending, those of the outgoing producers, who are the
ones in office. The first is made of the state's own rows wherever a state is stored
as a block's (`write_revision`, `db.rs`).
The second is no row of the state. It is written where a block ends on this node
(`BlockContext::write_revision`, `block_context.rs`), where one state delta is applied
(`state_deltas.rs`; a set of deltas whose head is inside a change is refused for this
reason, in words of its own), and by the loader of a snapshot FILE, from the headers
it checked (`psinode/src/load_snapshot.rs`). THE TRANSFER OF A SNAPSHOT FROM A PEER
WRITES NONE (`ForkDb::apply_snapshot`, `fork_db_snapshot.rs`). So, for the head of a
state taken from a peer:

- with NO change of the producers pending, a state signature is checked on the list
  and on the first part, as on a node that made the block: a listed checker that calls
  unlisted code is refused in C1's words, one 14 deep is taken;
- with a change PENDING, the state has no part for the producers in office, and every
  state signature for that head ends in the node's own words, `Missing auth services
  for state signature`: a valid one too. It is checked on no state, the whole one
  least of all. Read, not tested: the node takes a peer's message that ends so for the
  peer's fault, warns in those words and closes the connection (`Node::recv`,
  `psinode/src/node.rs`); and the next block the node runs writes the part again, from
  the auth state it holds in memory, so the limit is of that one head.

The limit refuses and takes nothing that the rule refuses. What it costs is the
signatures of that head, and the connections they came by. THE LEAST MEND SEEN, NOT
BUILT: the transfer writes the second part where the state's status row has a change
pending, from the auth services of the headers it checked, as the file's loader does.

THE COMPILE STEP REFUSES NO SIGNATURE (P3). Whether code may run is judged before it is
compiled: what admission refuses (4.3, lines 16 to 18a of its table) refuses the
signature. A failure at the step that compiles what admission took (line 19) is a failure
of the node's own and none of the signature, as P2 says of missing code. Compilers differ
by node program and by engine, and two honest nodes must not judge one block differently.
C2 of 5.4 follows it, and H.3 owes the same sentence at V4.

THE ENGINES, AND THE CEILING (P3, P4). Listed code runs on the engines that count a
claim's gas: one admission and one set of engines for all code named by its hash. Today
the admission of a claim's code is asked only where those engines admit a module, and a
listed checker is not held to it: a float in listed code is taken (second reading). On
those engines a run has the gas it was given and no other, and a run given none ends at
once (4.4; read: `vm_engine.rs`, `execution_context.rs`). So a listed run is GIVEN gas: one
number, the same in both node programs, which no chain's record changes:

    the ceiling of a listed run = 68,719,476,736 units (2^36)

That is 16 times what one transaction can state under the default pair, and about 79
times the count of the largest standard check (`verify-bls`, 866,957,006). It is counted
by 4.1's table and by nothing else: no `setup` is drawn for the code or for a code it
calls, and no page has a price. A run over it refuses the signature, at the same unit on
every node, with `a producer's check is over the ceiling of a listed run`. THE NUMBER IS A
PROPOSAL, AND UNMEASURED. This is the one place that says so, and every other mention of
the ceiling in this text and in `claims.md` stands under it: how long a run to the
ceiling takes was not measured, and the number is settled against that time when test 8
is written (5.10). It is a constant of the node programs and not the chain's pair,
because a node that has headers and no state has no pair: the auth state carries the
limits for proofs and nothing of native table 32.

WHICH PROFILE, FROM Hc TO 5c. Today the listed mode compiles a checker under the version
its ENTRY carries: the auth state's code row by account has the entry's `vmVersion`, 0 or
1 (`write_code`, `header_validation.rs`; `check_verify_code_version`,
`native_functions.rs`), the module's key is made from that row (`get_code`), and version
1 is the profile that fuses a multiply-add (`FloatProfile::of_vm_version`,
`rust/node/psizam/src/admission/mod.rs`; all read). FROM Hc ON, LISTED CODE IS COMPILED
UNDER VERSION 0, THE STRICT PROFILE, WHATEVER `vmVersion` ITS ENTRY CARRIES: it is found
by the one lookup of H.3, which makes its row up with version 0. That changes what a
listed checker of version 1 computes, and it lands with the bytes. From Hc to 5c the run
is still on the engines that do not count, where admission's rule for a claim's code (no
float, no vector) is not asked: a float in listed code is taken there, and computed
strictly. 5c moves the run to the engines that count, and the rule is asked.

THE TEST THAT PINS IT is 11a of H.8, and lands with Hc. The module the node's tests have
for telling the two profiles apart (a relaxed multiply-add that gives 0 in two steps and
2^-24 fused: `tests/native_functions.rs`, "NO FLOAT AND NO VECTOR"; read) is listed under
`vmVersion` 1 and checks a block: the block is taken. Fails first: under its entry's
version the product is fused, the checker does not answer `01`, and the block is refused
(5b is in by then). With 5c the same module is refused by admission, and the test
becomes the float's case of test 7. (The engines that do not count admit that
instruction under every version, and the strict profile computes it in two steps: this
text had it as INFERRED, and the second reading read it in `psizam`'s admission and
engine settings. So the test stands in this one shape.)

WHAT IS NEW AGAINST TODAY (read in `transaction_context.rs` and `execution_context.rs`).
The lookup is by hash and not by account, so the words `service account <name> cannot be
used in verify mode` go. A listed checker accepts only by returning `01`, where today
anything it returns without an abort accepts. It is run by the rules of code named by its
hash, whatever version its row was stored under and whatever version its entry carries
("Which profile", above). And its run is counted, where today nothing counts it.

WHAT STAYS DIFFERENT FROM A TRANSACTION'S CLAIM. Three things, and no fourth:

- the lookup reads the auth state and not the chain's;
- the run is held to no stated budget, draws no `setup` and no page's price, and is
  billed to nobody (`claims.md`, section 9). What bounds it is the ceiling, the limits for
  proofs, and the chain's authority, which decides what is listed;
- THE LIMIT OF OPEN CALLS IS THE CONSTANT 14, not the chain's. A run takes the limit from
  a row of the database it runs on, and the default where the row is absent
  (`transaction_context.rs`; second reading). The auth state has no such row, so a listed
  run has `ConfigRow::CALL_DEPTH_CEILING`, 14 (`rust/psibase/src/native_tables.rs`), in the
  words `call depth exceeded: at most 14 nested calls`. A transaction's claim runs on the
  chain's state and takes the chain's row, 8 to 14. Both node programs must judge a
  checker 14 calls deep alike.

"LISTED" IS NOT "CAN CHECK A BLOCK". P1 cannot fail on a chain whose records passed the
rules below; it is the node's guard, and what a node says of a signature under a claim
that is no producer's. P3 and P4 CAN fail on such a chain. Through `Producers` every key
of a set was proven once by running its checker (5.5), but the first block's producers
are taken as they are given, and a privileged write of the status row runs nothing
(second reading). A record may name listed code that cannot be admitted, or that never
answers `01`: its producers sign nothing any node takes.

A THIRD WAY, WHICH NO RULE REFUSES: CODE THAT A PRODUCER'S CHECKER CALLS LEAVES THE LIST
WHILE THE CHECKER STAYS (second reading of the build). 5.2 holds the code UNDER a claim
and nothing that this code calls: `claims_are_held` (`header_validation.rs`) asks the
hashes the claims themselves name. A change of the services that drops called code is
therefore taken. A call is asked of the list before the store (C1, 5.4:
`ExecutionContext`), so from the first block that is checked on the coming list, the one
after the block that ends the change, the call is refused in C1's words, `listed verify
code calls code that is not listed`, and with it every signature under that checker, on
every node: its producers sign nothing any node takes. By account this did not happen: a
call went to whatever code the callee's account then had, so called code was replaced in
place. By hash the code that replaces it is other code.
WHAT AN OPERATOR DOES. Code that a producer's checker calls stays stored and flagged for
as long as the checker of any claim calls it. To replace it: a new checker that calls
the new code, and the three steps of 5.2 ("replaced in three steps"). NO GUARD IS BUILT.
A node cannot know what a checker calls before it runs it, and the write that drops the
code needs the producers' own authority. No producer's checker in the tree calls code
today (5.4).

WHEN A CLAIM IS HELD TO THE LIST. The rule is L5 of `header-v2.md`, read by hash: every
claim of a consensus record names listed code or none (`claims_are_listed`, 5.2).

| When | Where | What is asked | Refused with |
|---|---|---|---|
| a candidate registers a key | `Producers` (5.5) | the hash is listed in the record the next change will carry; the key is proven by that code | 5.5's texts |
| a change of the producer set is written | the node, at a service's write of the status row (`verify_status_change`) | as today: the consensus in office is not written, no change is pending, the services side is not changed. And the rule of 5.2, of the record that is written | today's texts; `a producer's claim names a verify service the chain does not have yet` |
| a code row or a row of stored code is written or removed | the node (5.2) | the rule of 5.2, of each record the status row holds | `a producer's claim names this verify service` |
| a block ends | the node (`write_revision`, `block_context.rs`) | the list is written again from the flagged accounts; where a change began, `check_consensus_change` | the texts of L5 and L6 |
| the first block ends | the same place | 5.2: `claims_are_listed` | L5's text |
| a header arrives | `BlockHeaderState::next` (`fork_db.rs`), before the block is run | `check_consensus_change` of `newConsensus`: `claims_are_listed`; one side changes; `authCode` holds no code the new list lacks and holds the code of every entry new to the list (the code of an entry that stays may ride with it; second reading) | the text of each |
| a state delta | its block's header, as above; its commit's signature by P0 to P4 | the rows of a state delta do not advance the auth state: the header gives the record, and the entries' code is read from the state's rows (second reading) | |
| a snapshot's headers | the header's rule (`fork_db_snapshot.rs`, `load_snapshot.rs`) | as a header that arrives | the same texts |
| a snapshot's LOADED record | each loader of the node, beside its comparison of the state's flagged accounts with the record's list: `verify_state` (`rust/node/psinode/src/load_snapshot.rs`) and `ForkDb::apply_snapshot` (`rust/node/psinode-native/src/fork_db_snapshot.rs`, beside `verify_state_limits`). And the third loader, `programs/snapshot` (below) | `claims_are_listed` of each record of the loaded status row. NEW: neither loader of the node asks anything of the claims today, and nothing holds the status row of a peer's snapshot to the headers before it (second reading). THE THIRD holds a loaded record to three things and not to the claims rule: the hash of the row's `consensus` against the head header's `consensusState`; the list against the state's flagged accounts; the record in office against the one its headers reached (`load-snapshot.cpp`, `verifyState` and what follows its call; read). It asks the claims rule of headers only (`LightValidator.hpp`). Test 18 asks it of all three, and says what it can ask of the third | L5's text |
| a snapshot's state signature | P0 to P4 | | |

THE LOADERS ARE THREE. Two are the node's (above). The third is `programs/snapshot`, two
programs the tester runs, which check producers' signatures themselves and through the
tester's call (H.9 has what was read). At Hc they change as far as the library forces
and go on checking as a transaction's pre-check on a state of their own, which is not P0
to P4. In 5c they ask the node's one place through a door of the tester, with a list and
its state, and their own copy of P0 goes. Until 5c a claim whose code their state lacks
is refused in V3's words and not in P1's, and their run is under no ceiling.

Two things follow. `verify-br1` as the C++ services build it holds vector instructions
(4.9) and cannot be listed code that checks a block until it is built after
gofractally/psibase#3410. And every listed checker must return `true`: the Rust checkers
do (3.3), and a test's verify service that returns nothing stops being a checker (the
row of 5b in 5.12 names the tests that this turned red).

### 5.4 Listed code calls listed code only

A call made by code that runs in the listed mode names its callee by hash, as every call
by verify code does (H.5), and the callee is found where the caller was: in the auth
state. So it finds listed code or nothing.

| # | Check | Refused with |
|---|---|---|
| C1 | the callee's hash is listed: `listed` of the list the check was handed, as P1 asks it; and a row of stored code of that hash is in the state (H.3) | `listed verify code calls code that is not listed`; a row missing for a listed hash is the node's own failure, as P2 |
| C2 | it is admitted as P3 has it: admission's refusals refuse the signature, a compiler's failure is the node's own | P3's texts |
| C3 | the limits of a listed run hold: the open calls, 14 (5.3); the number of codes in one run, counted as 3.2 counts them and held to the limits for proofs | `call depth exceeded: at most 14 nested calls`; `exceeded maximum number of running services` |

WHEN EACH LANDS. C1 AND ITS WORDS LAND IN Hc, with test 11b of H.8: by hash the rule
cannot wait for the step after (5.3, "A state signature"). C2 and C3 are 5c's, with
tests 9 and 9a of 5.10; test 9 holds C1 again there, on the engines that count. (This
text had C1 in both steps.)

Why. A producer's signature must be checkable from headers alone. A node that has the
headers and not the state (one that loads a snapshot, one that follows headers) has the
list and nothing else, so whatever a producer's checker runs must have come in a header.
It is today's rule read by hash: the auth state holds the listed accounts only, so a call
to any other account finds no code there (second reading). By hash the state alone does
not carry the rule where the state handed is the chain's own (5.3), so the list is
asked, here as in P1. The words are new. Of code
that a transaction's claim names the node says `verify code calls code this chain does
not hold`; here the chain may well hold the code and it is refused all the same, and a
reader of a log must be able to tell.

A caller takes the callee's `true` and nothing else, as every caller of a checker does
(3.3): the library's function for a call by verify code gives `true` for the one byte
`01` only (H.5; test 10). Of the seven checkers' packages none calls code (second
reading, by a search). ONE CHECKER IN THE TREE DOES: the relay's `verify-rly` calls the
checker of each producer's claim, in three places (`packages/user/Relay/verify/src/lib.rs`;
read), and it carries the flag `isVerify`, so it is listed code on every chain that has
it. No producer's claim names it; were one to, its calls would be held to C1.

THE COUNT IN THE LISTED MODE IS INFERRED: the count of a transaction's check is held to
the limits for proofs (`count_call`, `transaction_context.rs`; read), which the auth
state has; that the listed mode counts the same way, and in the same words, was not
read. Test 12a says the number before anything is built on it.

### 5.5 `Producers`, and what forms a producer's claim

`Producers` (the Rust service, `packages/system/Producers/service-rs`) WENT BY ACCOUNT
before this step (read then): `regCandidate` asked the flag of the account the claim named
and called that account's `verifySys`; `regFinality` called that account's `verifyPop`;
`check_verify_services` asked the flag of each account a set's claims named; and its
`check_change` repeated the node's claims rule, by `codeNum`. It never went by the table
of verifiers. BUILT as the table below has it (`check_listed`, `checker_accepts` and
`checker_accepts_possession`, `service-rs/src/lib.rs`; the service has neither
`check_verify_services` nor `check_change` any more):

| Action | Asked | Refused with |
|---|---|---|
| `regCandidate(endpoint, claim, proof)` | the claim's hash is listed: `listed` of the status row's record, the pending one where a change is pending | `a producer's claim names code the consensus does not list` |
| | that code accepts the proof of the key: the library's `checker_accepts` (3.5), which asks by hash in the run mode `verify` and takes `true` only | `the claim's code did not accept the proof` |
| `regFinality` | the same two, by the action `verifyPop`: a second function of the library beside `checker_accepts`, for that action | the same two |
| `takeKey`, and the vote that decides a change of the set (`Admit`, `Remove`, `Set`, by `propose` or `vote`) | nothing of a claim's code, by the service. The node asks the claims rule of the record the action would write, at the service's put of the status row (5.2; `verify_status_change`) | refused by the node, in its words (`a producer's claim names a verify service the chain does not have yet`), cause `argument`; the service writes no second check |
| `setProducers` (a chain's first block) | nothing of a claim's code, by the service; and nothing by the node either, which asks nothing of a first block's claims yet (the row `setProducers` of the table below: NONE YET) | nothing refuses it yet |

(The service has no `setConsensus`, `addProducer`, `removeProducer` or `setFinality` any
more: the producers decide a change of their set by the votes of their accounts, and
nothing sets the code that checks a sum of signatures. If something ever does, its
argument is 32 bytes and `claims_are_listed` holds of the record with it.)

`check_verify_services` goes, and nothing takes its place. It asked an account's flag,
and no claim names an account; and what it stood for, that a set's claims name code the
chain lists, is the node's rule, which is not written a second time beside the place that
decides it. So the service asks of a claim's code where a key is REGISTERED and nowhere
else (the first three rows): there no record is written, the node is not asked, and the
service's refusal is the only one. Where the service asks for a SET, the node decides and
the caller is told the node's words. Between a registration and a seat the record may
change (the code's account loses its flag), and then the node is what refuses:

| Action | The node's refusal is shown by |
|---|---|
| `takeKey` | `the_node_refuses_a_set_whose_claim_names_code_the_record_lost` (`rust/node/psinode-native/tests/system_services.rs`; 21a) |
| the vote that decides a change of the set | the same test; and, through the service's own doors, `a_seats_key_is_of_a_checker_the_chain_has` (`packages/system/Producers/service-rs/src/tests.rs`), where an admission is refused with the cause 8 |
| `setProducers` | NONE YET. The action is a first block's alone, and the node asks nothing of a first block's claims until "The first block is held to the claims rule" (5.2) is built: test 17, a later step. Until then a first block may seat a claim of code its own list lacks, as 5.2 says of today |

The service and the node each call the library (`listed`; `claims_are_listed`), and
neither decides what code is.

IN A CHAIN'S FIRST BLOCK THE SERVICE ASKS NOTHING OF THE RECORD at a registration (it
knows the first block as `setProducers` does: no producers are in office). There is no
record to ask: the node writes the list of the chain's verify code at that block's end,
so a record that lists nothing would refuse every key, and the first set could seat no
finality key, which is its account's registration of that block
(`a_first_block_seats_no_finality_key_its_account_has_not_registered`,
`system_services.rs`). The proof is asked of the claim's code all the same. What a first
block seats is the node's to hold, by "The first block is held to the claims rule" (5.2).

The producers' authority is not touched. An account acts for the producers by the
producers' ACCOUNTS (3.3; `checkAuthSys`, second reading), and a block signing key signs
blocks and nothing else.

`aggregateFinality` names listed code by hash. Nothing in the Rust node program runs a
check of a sum of keys: a search of `psinode-native` and of `psinode` finds the member
only where a record is compared and copied. So `verify-bls`'s `verifyAgg` has no caller
here, and what runs it is not this set's. It returns `true` (3.3 left it): BUILT, ahead of
5c where this text first put it and before 5b's rule, which needs it. The node's test of
the service enters each of its actions as a node enters code, `verifyAgg` in the listed
mode (`verify_bls_accepts_and_refuses`, `system_services.rs`), and from 5b a run in that
mode that does not end in `01` is a refusal.

WHAT FORMS A PRODUCER'S CLAIM reads the hash from the chain the claim is for, as a signer
does for a key (3.4): the hash of the code the key type's standard checker account holds
(`checker_id` of 3.3, which is `checker_hash` and gives the hash once the width has
landed), which is listed while that account carries the flag. EVERY FORMER MOVES IN Hc,
AND NONE WAITS FOR 5m: H.9 has the table, with how each is found and which pages are red
from when to when. Found by a search for the names of the two actions, and NOT READ: the
library's wrapper of the service; `Producers`' plugin; `Config`'s plugin and its page of
block production; the relay's test library; the node's tests
(`system_services`, `replaced_change`, `consensus_sim`, the tests of `VirtualServer`); and
the scripts that start test networks (`programs/psinode/tests`, the `live` folders),
which form a claim with the checker's account NAME today (`psinode.py`,
`verifier_for_key_type`; read).

THE BOOT HAS NO CHAIN TO READ. It forms the first producers' claims by ACCOUNT today
(`rust/psibase/src/boot.rs`: the `service` of the key it is given, or no claim; read).
With the width it takes the hash from the stream it stores for the key type's checker
account: the hash of those very bytes. A hash taken of anything else names no code, since
the name is of the STORED stream, and the boot and the tester compress differently
(second reading). A boot with a block signing key is test 17.

A NODE'S OWN SIGNING is no rule between nodes. A prover holds a key. Today each prover
forms a claim of its own with an ACCOUNT (`SoftwareProver::claim`, and the like in
`pkcs11.rs` and `vault.rs` of `psinode-prover`), and answers for a claim whose account is
its own, or one its key type allows, or where it was given none (`answers_for`; read).
With the width:

- a prover names its KEY and no code. What it lists is keys (`get_claim_keys`), and it
  cannot know a hash: the hash is a chain's. A claim is formed where a chain is at hand,
  as the paragraph above says;
- the node's call for its keys (`/native/admin/keys`, `rust/node/psinode/src/producer.rs`;
  read) makes a key for the verify service's ACCOUNT NAME it is posted, and answers
  `{service, rawData}` with the public key, which whoever asks takes as a claim today.
  THE CALL KEEPS ITS BYTES. Its word names a key as `ClaimKey` does, by its TYPE (H.2),
  and what it answers is a key and no claim: nothing may hand the answer on as one.
  `x-admin`'s page, which does, forms the claim with the hash it reads on the chain
  (H.9, H.10);
- it answers for a claim whose `rawData` is its key, whatever code the claim names. The
  claim is the chain's record of that producer, taken by `Producers` with a proof made by
  the same key, and the key signs the same bytes under any checker;
- the node's check of its own keys at start (`check_keys`, `rust/node/psinode/src/run.rs`;
  read) signs with each key and checks the signature natively, by a checker that is
  marked as not for a node and asks whether the claim's ACCOUNT is allowed for the key.
  It asks the key's type of the key's own bytes instead: it checks a key, and runs no
  claim's code.

FOUND, AND NOT TO BE COPIED: the rule of P0 is written twice in the Rust tree, in the
node's `VerifyProver` and in a second `VerifyProver` of `psinode-prover` (`prover.rs`).
The listed lookup is added to the node's only. What the second is used for beyond the
check at start was not read; 5c says, and shares the rule or removes the copy.

### 5.6 The relay's four places

Chain A SENDS and chain B RECEIVES. On B the node checks a relay transaction's claim by
running the relay's checker, `verify-rly`. A's consensus record reaches B inside a proof,
tied by hash to A's headers; with the width it names each producer's checker by the hash
of its code, and lists that hash (5.2). The places are 3.3's.

**Places 1 to 3: the relay's own code, by hash.**

| Place | Before this step (read then) | With this step |
|---|---|---|
| 1 | `RelayClaim::to_claim()` named the account `verify-rly` (`packages/user/Relay/core/src/lib.rs`) | `to_claim(hash)`: the hash of the code the account `verify-rly` holds ON B, read by whoever forms the transaction (the carrier, the test library) as it reads a key's checker (3.4). BUILT |
| 2 | the chain service's `carried` asked `is_among` with the account (`service/src/lib.rs`) | `is_among(claims, hash)`, with the hash of the code the account holds at that moment: `checker_hash` (`checker_id` of 3.5, renamed: H.7), which asks the flag. BUILT |
| 3 | `verify-rly` compared the claim's 8 bytes with the account's number, and returned nothing (`verify/src/lib.rs`) | THE COMPARISON GOES: code named by its hash is told no name (H.5), and the node enters it only for a claim that names its hash. BUILT: it is gone. It RETURNS `true`: NOT BUILT YET, step 5f (5.12). Until then `verifySys` returns nothing, and the node refuses every relay claim with `the claim's code did not accept the proof` |

Place 2 holds, though the node checked the proof on the state at the block's start and
the service reads the account's code row now. A hash names one code. If the account's
code was replaced since, the hash read now is another than the claim's and the action is
refused: nothing is accepted. If the claim names the hash read now, the node ran the code
of that hash, and that is the code the account holds.

**Place 4: A's producers' signatures. The call is the tie.**

`verify-rly` calls the code a producer's claim names, by the hash A's record gives it (an
action by hash, `verifySys`: H.5), and goes on only where the answer is `true`. Before
this step it called the account of that number, in three places, and took "did not abort"
(read then). BUILT in one function, `ask_each` (`packages/user/Relay/verify/src/lib.rs`),
which asks through the library's `verify_code_asks` and aborts on any answer but `true`.
On B the node finds stored code of that hash, or none (H.3). NOTHING ELSE CAN ANSWER: there is
no name between the two chains that B could have given to other code. So:

1. A's record carries the hash, and `verify-rly` holds A's record to A's own rule: it
   finds the entry for a producer's claim by `listed`, and a claim whose hash A's own
   record does not list fails the proof, in today's words (`a producer's key names a
   verify service the consensus does not`). A's own nodes refuse a signature under such a
   claim (P1), and B takes nothing A's nodes would not.
2. The call names it. What runs on B for a signature of A's is code of the hash A's
   record names, whoever stored it on B and under whichever account or none.
3. That is all. B compares nothing, keeps no list of A's checkers, and asks nothing after
   the proof was run.

WHAT GOES, AND WHY EACH. These were there so that a second check, of the hash, covered
every signature whose checker had been called by 8 bytes on trust. With the call by hash
there is nothing left for them to cover:

- `verifiers`, the list of pairs of an account and a hash, in the claim that opens a
  channel (`DescentClaim`, `packages/user/Relay/core/src/lib.rs`) and in the channel's row
  (`service/src/lib.rs`), with its bound of 16 (read). Where this text speaks of
  `checkers` in a relay claim, it is this list;
- `require_verifiers` of the chain service and its two callers, which compare A's list
  with B's OWN list by account today (read): B need not list what A lists, nor hold it
  under the same account;
- the comparison in `check_descent`, of the claim's list with the last set's checkers.
  That it left the checker of an early set uncompared (found when this step was first
  written) was a hole only while lists were the tie;
- the rule of a change of A's producers, that every checker of the new set is one of the
  old set's, and its text `the chain's new producers use a verify service, or a version
  of one, its old producers did not: register the chain again` (`check_change`; read);
- T1 as a question of the chain service. The node says it, below.

THE LIST LEAVES IN 5g, FOR GOOD, AND 5k BRINGS NOTHING OF IT BACK. With the call by hash
the list ties nothing, and a list kept in a channel's row goes stale the moment the
channel follows A's producers to a new checker, unless every claim that carries a change
names the new set's checkers too: a rule added for a use nothing has. What 5k needs, the
hashes of the codes a proof's signatures are checked by, is in the proof's own records,
which whoever sends the proof holds; so the code is held by the sender's account, by
`setcode`'s hold as it stands, and no claim and no row names a code (5.11, 9).

WHAT THE NODE SAYS, AND THE CURE. Where a signature of the proof needs code B does not
store, the node refuses the transaction at the proof, with `verify code calls code this
chain does not hold`, and no action runs. Which code: whoever sends the proof holds it,
and A's records in it name each checker by its hash. The cure is anyone's: store the code
on B, under any account (the flag is not needed: a call by hash asks whether code is
HELD, 3.2), then send the same transaction again. Code whose hash only begins like the
hash A names is not found (test 32).

A CHANGE OF A'S PRODUCERS IS FOLLOWED. Where A's producers move to other code (5.2's
three steps, on A), the record that carries the change names the new hash, and the old
producers signed that record. A channel follows where B holds the new code, and where it
does not the node says so in the words above. A channel never follows anything but A's
own signed record. The set that comes in with a pending change is checked by the code the
PENDING record names (read by the second reading in `packages/user/Relay/core/src/lib.rs`):
by its hash, like every other.

A CHECKER THAT CALLS CODE. On A a producer's checker calls listed code only (5.4). On B
the same checker runs as code named by its hash, and what it calls need only be held. A
callee is a hash wherever the caller runs, so the same code answers on both chains or on
neither. One difference is left, and is to be said to whoever lists such code: a checker
that calls code its own chain does not list, by a hash it takes out of the PROOF, say, is
refused that call on its own chain and may be answered on another.

KNOWN LIMIT, OLDER THAN THIS STEP, AND OPEN (5.11, 17): B GOES ON ACCEPTING UNDER A RECORD
AND A CHECKER THAT A HAS LEFT. Anyone may register a channel at ANY consensus A ever had:
a channel's id is the hash of the chain and that consensus, and a channel that is not
carried forward stays where it is (second reading, `packages/user/Relay/service/src/lib.rs`).
So where A's producers leave a checker because it is broken, nothing on B withdraws it. A
channel at A's old record is still opened and fed under the old code, for as long as B
holds that code. The whole hash does not change this, and this step does not mend it.
What an app takes a channel for was not read.

What else moves with these places: `commits_of`, `key_services` and `check_change` find a
claim's code by `listed`; the carrier and the test library (5.7). THE LIST OF A DESCENT
IS BUILT IN `Merkle`'s QUERY SERVICE, not in the relay's: `descent`
(`packages/user/Merkle/query-service/src/lib.rs`; read) makes `DescentClaim.verifiers`
from `key_services` of the last record, and 5g changes it with the claim. The relay's
plugin and its pages, wherever they show a channel's verifiers, were NOT READ. The
action that takes events checks no signature for an events claim (second reading), and
the rule stands for it as for the others: what a claim's proof had checked, the node
checked by hash. `verify-rly` keeps the flag `isVerify` for now, because place 2's
function asks it; the node no longer needs the flag to run it (5.11, 10).

### 5.7 The budget of a relay proof

**The node's rule: nothing new.** A relay proof is a claim like any other and is held to
B1 to B4 (4.3). What its run uses is `Run::used` (`rust/psibase/src/claims.rs`): the count
of the whole run, the called code's with it; one `setup` for each code it called,
whatever the number of calls; and the price of a page for each page of every instance.
The whole hash changes no rule of it, and one count: each call by verify code hands 32
bytes more, counted as copied bytes, one unit each (H.5). A relay proof's run therefore
counts 32 units more for each signature it has checked: 96 for the run of 3 below, 480
for the run of 15. A relay transaction is 24 bytes longer for its claim.

**What is measured, and what is not.** One test of the node, `the_relays_shape`
(`rust/node/psinode-native/tests/nested_check_reuse.rs`), runs a TEST checker that calls
the stored `verify-k1` once for each signature, 3 times and 15 times, with one key and
one signed hash: 39,240,174 units for 3 and 196,047,153 for 15, about 13,070,000 a
signature, in a run of one called code and two pages (4.5, "WHAT IT IS FOR"). The units
are printed and asserted nowhere; the shape of the run is asserted. These are counts of
today's modules, called by id; the checkers are other code once the width has landed, and
every figure here is measured again then (H.6). It shows what a signature adds, and the
shape of the charge. IT SHOWS NOTHING OF THE RELAY'S OWN WORK: decoding the proof, the
merkle paths, hashing headers, and more than one called code where a set's keys are of
more than one type. `verify-rly` has never been run under the meter.

**What the signing library states.** A need had two parts (`CheckNeed`: units and
pages), and the rule that makes a need from a measured run stopped at a run that called
code (`by_the_rule`, `rust/psibase/src/verifier.rs`, in the words "a checker that calls
code needs a setup for each: a third part"). The first two points below are BUILT (5i;
the test `a_need_has_a_third_part_for_the_codes_a_check_calls`, beside the rule), and
stand as they are under the whole hash: nothing in them names code. The other two are not
built:

- `CheckNeed` has a third part, `called`: the number of codes the check calls, each
  priced at the pair's `setup` in `under(pair)`, as the node prices it;
- `by_the_rule` takes a run that called code. The whole is the rule's (13/10 of what the
  run uses under the default pair, up to the next multiple of 500,000); `called` and
  `pages` are the run's; `units` is the rest. For a run that called nothing this is
  the arithmetic it was, and the four standard needs did not move by a unit;
- THE NEED OF A RELAY PROOF IS NO CONSTANT. It is a function of the proof's shape, which
  whoever sends the proof knows, since it holds the proof:

      units  = the relay's own work for a proof of this kind and size
             + for each signature, the units of the checker of that key's type
      called = the number of different checkers the proof's signatures are checked by
      pages  = the pages of verify-rly + the pages of each of those checkers

  The function lives with the relay's proof forms (`packages/user/Relay/core`), takes the
  proof's counts and no verifier's account, and gives a `CheckNeed`. The units and pages
  of a called checker are those the library's table has for the key's type. For a checker
  the table has no number for, the function gives none, and the carrier says so in words
  and does not guess;
- the carrier and the test library state `claim_gas::budget` over the need of the
  sender's own key and the need of each relay proof by its shape, where they state by
  count today (`head.hash_tapos_for(claims.len())`, `carrier/src/main.rs`; `post`,
  `post_in_block` and `post_raw` of the test library).

THE RELAY'S OWN WORK IS NOT KNOWN, so the first line of `units` cannot be written yet.
Until it is measured and asserted (5.10, tests 37 and 38) the rule above is PROPOSED AND
NOT SHOWN, and the carrier and the test library go on stating by count: 50,000,000 a
claim. With the claim of the sender's K1 key beside it, that covers the signatures of at
most six K1 keys before the relay's own work is counted (by arithmetic on the figures
above and no run): a proof of a small set and no more. THAT THE RELAY'S TESTS GO GREEN
UNDER 50,000,000 A CLAIM IS LIKELY AND NOT SHOWN: the test chains have one producer
(second reading), so a proof has few signatures, and nothing has measured the relay's own
work against what is left.

WHAT NO BUDGET CAN STATE. One transaction states at most `L`, 4,294,967,296 under the
default pair. By arithmetic on the figures above and no run, the signatures of a proof
alone reach it at about 328 of K1 and about 154 of R1 as measured. By the UNITS of the
needs the rule gives, which is what each signature adds, it is 241 of K1 and 118 of R1;
the whole need of a K1 key, its `setup` and its page with it, goes into `L` about 238
times. The relay lets a proof carry 256 signatures (`MAX_SIGNATURES`). So a descent
through many changes of a large set of producers does not fit one transaction, and for
keys of R1 the relay's own limit is above the chain's. The function above says so before
anything is signed (`the proof needs more than one transaction can state`). What lets
such a chain be registered at all is 5.11's, point 11.

### 5.8 What a signer is told on each refusal

**The block in a refusal.** `claims.md`, section 4, says a refusal names the block the
node used, number and id, so that a signer can tell "another block than I signed" from "a
bad signature"; section 8 says what a signer does then. NOTHING BUILDS IT: no text of the
node names a block (a search of `psinode-native` and of the library), and no part of this
text had it. With this step:

- where the code of a TRANSACTION'S claim does not accept (V5: its abort, or `the claim's
  code did not accept the proof`), the refusal CARRIES the block the transaction's
  `refBlockIndex` named on this node: its number, a u32, and its id, 32 bytes. They are
  BYTES, in a member of the refusal beside its cause. V5 is the only refusal that can
  come of another block than the signer meant: the block's id is in what the key signed
  (2.3) and in nothing else the check asks;
- THE WORDS OF A REFUSAL ARE FOR A PERSON, AND NOTHING READS THEM BACK. No function writes
  a block's number or id into a refusal's text, and none takes one out. A signer compares
  the member's 32 bytes with the id it signed for. It reads nothing out of a refusal's
  words;
- ONLY THE NODE SETS THE MEMBER, from the block it used. A checker's abort text sets
  nothing, whatever it says, and a refusal of any other cause carries no such member. So
  words that look like a block's name name no block (test 24a);
- a sign-in names no block (2.3), and its refusal carries none.

WHERE THE MEMBER RIDES (PROPOSED: the writer of the refusal was not read beyond its
head). The node's trace of a transaction gains an optional member after `cause`,
`checkedFor { number, id }` (`TransactionTrace`, `rust/psibase/src/trace.rs`; read). The
refusal a pusher is handed (`PushRefusal`: made in one place, `makePushRefusal` of
`RTransact`, and described in `host-api.md`, section 16) gains the same member, copied
from the trace. In the packed reply it is the 4 bytes and the 32. In JSON a member of 32
bytes is 64 hex digits, as every such member is: that is the member's form in JSON and no
text to take apart. (`trxId` and `bytes` of that object are hex TEXT in both forms today.
That is its own text's matter, marked there as proposed, and is not changed here.) One
case in the vector file holds the other half to the same bytes.

**Each refusal, and what a signer does.** "Sign again" means a new signature, which a
wallet asks the person for as for any signature. "Send again" means the same bytes.

| Refused with | It means | What the signer does |
|---|---|---|
| `a transaction with no claim states the budget 0` (B1) | a budget was stated for no claim | a fault of the program that built it: state 0 |
| `the transaction names a block this chain does not hold` (B0) | the slot the transaction names was never written here: a young chain, or another chain | read the head, name a block it gives, sign again |
| `proofs and claims must have same size` (B0a) | a proof is missing or one is too many | a fault of the program that built it |
| `the budget is under the setup of its claims` (B2) | the pair in force is not the one the budget was stated under | read the head for the pair, state again, sign again |
| the four texts of B2a to B2d | the chain's limits for proofs let no claim's code run | nothing: it is the chain's authority's to mend |
| `a run is over the budget`, `the runs together are over the budget` (B3, B4) | a check used more than was stated for it | state each claim's need: a key's by its type (3.4), a relay proof's by its shape (5.7); sign again. Over `L`: a smaller proof |
| `a transaction's claim names no code` (V1) | a claim of 32 zero bytes | a fault of the program that built it |
| `the claim names code this chain does not hold` (V3) | no code of that hash is stored here: the hash was read on another chain, or long ago | read the hash again where the claim's kind has it (a key's from its auth service, the relay's from the account `verify-rly`); sign again |
| what admission refuses code with; the tail-call text (V4) | this chain cannot run that code as the code of a claim | nothing: the key's owner settles the key again under a current checker |
| the checker's abort, or `the claim's code did not accept the proof`, each with the block as a member of the refusal (V5) | THE BLOCK IS THE ONE SIGNED FOR: a bad signature, or not this key. ANOTHER BLOCK: the chain went another way after the signature | the first: stop. The second: do not sign again without the person; a program run with a key file may, once (`claims.md`, section 8) |
| `verify code calls code this chain does not hold` | for a relay proof: this chain does not store the code that chain's producers' signatures are checked by. The proof's records name it by its hash | have the code stored here, under any account; send again |
| `an action that names code by its hash has service 0`; `an action that names code has the code's 32-byte hash before its arguments` (H.5) | a fault in a checker's code, or in the program that formed the entry | nothing a signer can do |
| `a verify run has sender 0` (H.5) | a fault of whatever handed the node the run: a posted row, a tool. No transaction's claim is refused so, since the node forms that entry | nothing a signer can do |
| `the proof needs more than one transaction can state` (the library's, before anything is signed) | the proof's need is over `L` | a smaller proof |
| `a producer's claim names code the consensus does not list` | to a candidate, from `Producers`: the hash is not that of a listed checker | read the hash of the type's checker from this chain, register again |
| `a producer's claim names this verify service` | to the chain's authority: the write would take away code that checks the producers' signatures | 5.2's three steps |
| `a producer's check is over the ceiling of a listed run` | to the chain's authority: listed code ran past what any listed run is given | list other code, by 5.2's three steps |

### 5.9 What moves in `claims.md`

CHANGED WITH THIS TEXT, because this text makes it untrue:

- the first lines: a notice that the whole hash is decided and not built, and where it is
  written out. Sections 1, 2 and 5 go on describing the code as it stands, by id, until
  the width lands (H.6);
- section 9, "The producers' own signatures": by the hash, the ceiling, and where it is
  written out.

MOVES WHEN A STEP IS BUILT, and not before:

- WITH THE WIDTH (Hc of H.9): sections 1, 2 and 5, wherever they speak of an id, of
  native table 31 or of check 7a; section 10, the vector files; every vector's bytes;
- section 5, the table "Built, and not yet", the row "the same in the relay and its
  checker `verify-rly` (with step 5) ...": its Rust column, with the step that turns the
  relay green (5f; 5.12);
- section 9, "Written down, not built yet", the first point, "in the relay (with step
  5)": with the same step;
- section 9, the paragraph on the producers' own signatures: its "not built" goes with
  5c;
- section 8, the paragraph on what one proof needs: a relay proof's need by its shape,
  with 5j.

NOT TRUE OF THE CODE TODAY, and left as it is because this text does not make it so:

- section 4, "The refusal names the block the node used, number and id, so a signer can
  tell ...", and section 8, point 6, which rests on it. Built by 5e (5.8). Until then no
  refusal names a block. WITH 5e THE SENTENCE IS NARROWED: it reads as of every refusal,
  and it is V5's only.

IN THIS FILE, untrue once a step is built, and changed with that step:

- 3.2, "A producer's claim still names the account of a listed verify service by its 8
  bytes, and a block's signature is checked as before, until step 5", and its test 12, "A
  producer's claim goes by account as before": with the width;
- 4.1, its first paragraph: gas is counted for "not ... a producer's claim (a listed
  verify service, run by its account)". With 5c a producer's claim IS such a run and is
  counted, under the ceiling; what stays true is that it states and draws on no budget;
- 4.6, "A producer's OWN claim, a listed verify service run by its account, is not
  counted (4.1)": with 5c;
- 4.3, line 19 of its table, and 3.2's V4: the compile step is the node's own failure
  (H.3): with the width.

`header-v2.md`: L4 says "names no service" of a claim whose first member is 0, and lays
the claim out as `{service, rawData}`; L5 speaks of a claim that names a listed SERVICE
and of that service's flag and code row; its list of what is signed between producers is
the fuller one (5.3 has it now). With the width L4 and L5 read by hash and the record's
layout moves; with it L5 has the rule of 5.2 in place of its two writes.

`host-api.md`, section 16, gains the member of 5.8 with 5e.

### 5.10 Tests, failing first

Each is written before what it tests and seen to fail for the reason given, where one is
given. Each can fail: for every rule below there is a fault of the node, the library or
the service that turns its test red, and where the second reading found a test that
passed whatever the node did, the test is written again here and says what it now holds.
WHERE: (L) a unit test of the library, `rust/psibase`; (N) the node's own tests,
`rust/node/psinode-native` and `rust/node/psinode`, of which `system_services` and
`consensus_sim` run the built services; (C) a unit test of the relay's core,
`packages/user/Relay/core`; (R) `rs-test-Relay`; (B) `rs-test-Bridge`; (P) the tests of
`Producers`, in `system_services`. The tests of the width itself are H.8's.

The list and a producer's claim:

1. (L) `listed_finds_an_entry_by_its_hash`. BUILT by id (`listed_finds_an_entry_by_its_id`)
   and written again with Ha: the entry whose hash IS the hash; none for a hash no entry
   has, for one that shares its first 8 bytes or its first 31 with an entry's, for 32 zero
   bytes, for an entry of another `vmType`; and the same of a bare list.
1a. (L) `the_claims_rule_is_the_librarys`: `claims_are_listed` of a record whose claims
   are all listed or name no code; of one with a producer's `auth` unlisted; a `finality`
   unlisted; `aggregateFinality` unlisted. Fails first: there is no such function. The
   node's own copy of the rule is removed in the same change, and the service has none
   (5.5), so a fault planted in the library's turns 14, 15 and 21a red as well.
2. STRUCK (two codes of one id).
3. (N) `a_block_is_signed_under_a_claim_by_hash`: a producer whose claim names the hash of
   listed code signs a block, and it is taken. Fails first: the node looks for an account
   of that number.
4. STRUCK (an account's number in the place of an id: nothing of 32 bytes is an account's
   number, and a made-up hash is test 5's).
5. (N) `stored_code_that_is_not_listed_checks_no_block`: code the chain holds, under an
   account without the flag, named by a producer's claim: refused at the write of the
   status row, and as a header. And the one place asked directly, with a claim whose hash
   the list lacks: refused in P1's words, and not as a failure of the node's own.
6. (N) `a_listed_checker_accepts_by_true_only`: listed code that returns nothing, and
   listed code that returns `00`: the signature is refused with `the claim's code did not
   accept the proof`. Fails first: both accept today. BUILT (`replaced_change.rs`), with
   listed code that returns `01` beside the two, whose signature is taken. (Seen failing
   so: both signatures were taken.)
7. (N) `listed_code_runs_by_the_rules_of_code_named_by_its_hash`: listed code with a tail
   call, and listed code with a float: each refused in the words a transaction's claim
   that names it is refused with. Fails first: the float is taken in the listed mode.
7a. (N) `listed_code_is_entered_as_code_named_by_its_hash`: a listed checker that answers
   `01` only where `called` was handed sender 0 and `service` 0, and `start` 0.
7b. (N) `a_compilers_failure_refuses_no_signature_and_no_claim`. THE FAILURE IS PLANTED IN
   THE COMPILE ITSELF: behind the feature the node's other planted faults are behind
   (`test-faults`, `rust/node/psinode-native/Cargo.toml`; read), the cache answers for ONE
   module, named by its hash, what it answers where a compiler refuses what admission
   took (`ObtainError::Compile`, `rust/node/psizam/src/engine/cache.rs`; read). The test
   names the kind it expects, `Error::Engine`, the node's own. A block signed under a
   listed claim whose code is that module arrives: it is NOT marked invalid, its peer is
   not dropped, it is counted among the signatures the node could not check as it arrived
   (`signature_checks_put_off`, `fork_db.rs`; read) and is not executed while the fault
   stands; with the fault lifted the same block is taken. And for V4: a transaction
   whose claim names that module is refused with the node's own cause, and a block that
   carries it is not called invalid for it. THE FAULT IT CATCHES IS IN THE TREE TODAY:
   where a module is loaded, every failure of the cache that is not the caller's own is
   turned into a refusal OF THE CODE, a compiler's with the rest (`Error::caused(
   Cause::Code, ..)`, which is an `Error::Other`; `execution_context.rs`; read), and the
   door of a block takes every `Error::Other` of this check as "the signature is not the
   producer's" (`fork_db.rs`; read). So it fails first with the block refused. AS IT
   WAS WRITTEN BEFORE IT COULD NOT FAIL: with the engines for claims left unmade
   (`new_without_claim_engines_for_test`) the failure is raised as `Error::Engine` where
   the engines are asked for (`vm_engine.rs`; read), and what the compile step does with
   a compiler's refusal is never reached. That stays the test of that fault, where it
   is.
8. (N) `a_producers_check_is_counted_under_the_ceiling_and_no_budget`, in three parts.
   The chain's pair is set so low that the listed checker's run is over the chain's `L`:
   the block is checked. The run's shape, read where the node keeps it, has the counted
   units of the checker and of the listed code it calls, and no `setup` and no page's
   price in it. THE EDGE IS TESTED AT A LOW CEILING: the function that runs a listed
   check takes the ceiling as an argument, the node hands it the constant and nothing
   else, and the test hands it a small number; a listed checker made to use exactly that
   is taken, and one made to use one unit more is refused with the ceiling's text. AT
   THE REAL CONSTANT THERE IS ONE RUN: a checker that never ends, refused with the
   ceiling's text, and a second assertion that the constant the node hands is 2^36. That
   run is also the measurement the number is settled against (5.3), and its time is
   written into the landing. (As written before, three runs went to the real ceiling.)
   Fails first: nothing counts a listed run. (It asserted "counted against nothing",
   which no budget would have changed.)
9. (N) `listed_code_calls_listed_code_only`: a listed checker that calls listed code by
   hash is taken; one that calls code the chain holds and the list lacks, and one that
   calls a hash nothing has, are refused with C1's text. (C1 and its text are in the
   tree since Hc, held there by test 11b of H.8; this test holds them on the engines
   that count, and is 5c's.)
9a. (N) `a_listed_callee_is_admitted_as_its_caller_is`: a listed callee with a tail
   call, and one with a float: refused in P3's words (C2).
10. (N) `a_call_by_verify_code_takes_true_only`: a stored module built from the library's
    function for a call by verify code (H.5) goes on where its callee returns `01`, and
    fails where the callee returns nothing, `00`, two bytes, or aborts. (It tested the
    test's own checker; it now holds the library's function, which every checker that
    calls code is built from.)
11. (N) `the_auth_state_has_the_lists_code_and_no_account`: after `copy_services` and
    after `update_services` the auth state holds the stored code of each entry and no
    code row by account. With two entries of one hash, the first that leaves the list
    takes nothing with it, and a signature under that hash is still checked; the last
    takes the code.
12. (N) `the_listed_mode_holds_open_calls_to_14`: with the chain's own limit set to 8, a
    listed checker that is HANDED ITS OWN HASH and calls it without end (code cannot know
    its hash: H.5) is refused with `call depth exceeded: at most 14 nested calls`, and
    one 14 deep is taken.
12a. (N) `the_listed_mode_counts_its_codes`: a listed checker that calls one more
    different listed code than the count allows is refused in the count's words, and the
    test says the number.
13. (N) `the_code_under_a_producers_claim_stays`: every write of 5.2's rule, each through
    the service that makes it and, where `setcode` would refuse first, by a write of the
    row itself: the code replaced; the flag taken off; the code row removed; `vmType`
    changed; the stored code removed. The two cases of 5.2: the first refused; the second
    taken, then refused. A PENDING claim, with the set and the replacement asked in ONE
    block (across blocks `setcode` aborts first, with `Cannot update verify services while
    a consensus update is pending`, and the node's rule is not reached). Taken once the
    producers have moved. Fails first: the replacement is taken today.
14. (N) `a_change_of_the_set_names_listed_code`: the status row written with a new set by
    a privileged test service that is not `Producers` (else the service's refusal comes
    first and the node's rule is not reached): one claim naming a hash the list lacks,
    refused; one naming an entry whose account lost the flag earlier in the same block,
    refused.
15. (N) `a_header_with_an_unlisted_claim_is_refused_as_it_arrives`: `newConsensus` whose
    producer names a hash its own `services` lacks.
15a. (N) the same for `aggregateFinality`: a record whose `aggregateFinality` names a
    hash its list lacks is refused as a header and at the write of the status row.
16. (N) `consensus_sim`, CFT and BFT: producers by hash through a change of the set, and
    through 5.2's three steps to another checker; the signatures of a `BlockConfirm` and
    the commit of a set of state deltas are checked under claims by hash.
17. (N) `the_first_block_is_held_to_the_claims_rule`: a first block whose producer names
    a hash its list lacks is refused in L5's words; one whose producers name none is
    taken. THE TREE'S OWN BOOT, WITH A BLOCK SIGNING KEY, is taken, its producer's claim
    names the hash of the stream the boot stored, and the second block is signed and
    taken. (Without a key the boot's claim is empty, and the case passed for nothing.)
18. (N) `a_loaded_record_is_held_to_the_claims_rule`: a snapshot whose HEADERS pass and
    whose loaded status row names, in a producer's claim, a hash its list lacks: refused
    by each loader, the file's, the peer's and `programs/snapshot`'s. (The header's rule,
    which is there today, does not reach that record.) A snapshot of a chain whose
    producers' claims are by hash is loaded and its state signature is checked. And the
    list a loader makes for a state with a flagged account whose code is not stored is
    the block's list. THE THIRD LOADER ASKS THE NODE'S ONE PLACE: a snapshot of a chain
    with a keyed producer is made and loaded by the two programs of `programs/snapshot`,
    and a signature under a claim whose hash the list lacks is refused there in P1's
    words (from Hc to 5c it is V3's: 5.3). Fails first: the programs check through the
    tester's call, as a transaction's pre-check. FOR THE THIRD LOADER THE FIRST CASE MAY
    NOT BE THERE TO MAKE: it ties a loaded record to the hash in the head's header and
    to the record its headers reached (5.3), so a row that differs from its headers is
    refused before any claims rule is asked. Whether a row can pass both ties and still
    name a hash its list lacks is NOT ESTABLISHED (second reading). Where none can, the
    test holds THE TIE for that loader: such a row is refused, in the tie's own words
    (`Consensus state does not match block header`), and the test says that this is
    what it holds. AND THE FILE'S LOADER RUNS NO CODE FOR A SIGNER THAT IS NO PRODUCER:
    a file whose footer carries, beside its producers' signatures, one by a signer that
    is no producer, under a listed checker that never ends, is LOADED, and that checker
    is not run (5.3). Fails first: the check runs before the signer is asked for, to
    the ceiling.
19. (N) `a_prover_answers_for_its_key_under_any_code` (`psinode-prover`): for a claim
    with its key and any hash; not for another key; and what a prover lists is keys.
20. (P) `a_candidate_registers_by_hash`: `regCandidate` with the hash of listed code and a
    good proof is taken; with the hash of stored code that is not listed, refused with
    P1's text; with a good hash and a bad proof, `the claim's code did not accept the
    proof`.
21. (P) `a_finality_key_is_proven_by_hash`: `regFinality` the same way, by `verifyPop`.
21a. (N) `the_node_refuses_a_set_whose_claim_names_code_the_record_lost`
    (`system_services.rs`): two keys registered while the record lists their code; the
    code's account loses its flag and the record lists it no more; `takeKey`, and the
    vote that decides an admission, are each refused BY THE NODE in L5's words, cause
    `argument`, and the set in force is what it was. Fails with BOTH of the node's
    calls taken out of its check of the put (`check_claims_are_listed` and
    `claims_are_held`, in `verify_status_change`), and only so: code that is held is
    listed, and both calls refuse in the same words with the same cause, so with the
    first call alone taken out no test turns red and none can. The service writes no
    check at these actions (5.5), so there is no test of one: `a_set_names_listed_code`,
    a refusal by the service, is STRUCK. `setProducers` is a first block's: 17. (No
    action sets a sum's code any more: 5.5.)
22. (P) the tests of the producers' authority that are there, unchanged and green.

What a signer is told:

23. (L) `a_refusal_carries_its_block`: the member is packed and read back as a number and
    32 bytes; a refusal without it reads as none; the case of the vector file. No
    function of the library takes a block out of words.
24. (N) `a_claim_not_accepted_carries_the_block_checked_for`: a transaction signed for one
    block and sent where that slot holds another is refused with the other block's number
    and id in the member; one with a bad signature, with the block it signed for; a
    sign-in's refusal has none. Fails first: no refusal names a block.
24a. (N) `words_that_look_like_a_block_name_none`: a checker that aborts with a text
    ending in a number and 64 hex digits of its own choosing: the member is the node's
    block, not the text's. A service's abort with such a text, in an action: the refusal
    has no member.

The relay:

25. (C) `a_relay_claim_names_the_code_it_is_given`: `to_claim(hash)` and `is_among` by
    hash; a claim that names another hash is not among.
26. (C) `a_producers_checker_is_found_by_hash_in_its_own_record`: `commits_of` gives the
    hash of each signature's checker; a claim whose hash the record's own list lacks
    fails the proof.
27. STRUCK (a descent names every checker: the list is gone).
28. STRUCK (a change keeps within the old set's checkers: the rule is gone; 36 has what
    takes its place).
29. (R) the 30 tests that send a relay proof go green, the first of them
    `a_block_is_proven_by_the_commits_of_a_later_block`. Until 5f they are red, and each
    landing before it says in which words (INFERRED, not run).
30. STRUCK (other code under the sending chain's id: no code sits under another's name.
    The look-alike is in 32.)
31. (R) `a_checker_stored_by_a_third_party_serves`: A's checker stored on B by an account
    that is no verify service and has no flag, and listed nowhere on B: the channel opens
    and a message is taken. Fails first: B's own list is compared.
32. (R) `a_checker_not_held_here_is_asked_for_in_words`: the proof is refused by the node
    with `verify code calls code this chain does not hold` before any action; after the
    code is stored the SAME transaction is taken. With it THE LOOK-ALIKE: B holds a row of
    stored code whose hash shares its first 8 bytes with the hash A's record names (a
    made-up row, as in H.8): the proof is refused in the same words.
33. STRUCK (a named checker that signed nothing: no claim names checkers).
34. (R) `a_checker_that_answers_false_fails_the_proof`: a sending chain whose producers'
    checker is a test code that returns `00` without an abort. Fails first on the tree
    before place 4: "did not abort" is taken. THE CALL WAS BUILT AHEAD OF THIS TEST, in
    the commit "Relay: a producer's checker is called by its hash" of step Hc: `verify-rly`
    asks through the library's `verify_code_asks` in one function (`ask_each`,
    `packages/user/Relay/verify/src/lib.rs`) and refuses an answer that is not `true`
    with `the claim's code did not accept the proof`. No test of the tree could reach
    it there (the relay's tests run on a build's packages, and are red until 5f), so
    the refusal has no test yet and this one cannot fail first by itself: 5f writes
    it, and sees it red once with the answer thrown away in `ask_each`.
35. (R) `the_relays_checker_replaced_since_the_claim_was_formed`: the code of `verify-rly`
    on B is replaced after the claim is formed: the action is refused and nothing is
    accepted (place 2).
36. (R) `a_new_checker_on_the_sending_chain`: A's producers move to other code by 5.2's
    three steps. Where B holds the new code the channel follows and a message signed
    under it is taken; where it does not, the proof is refused in 32's words, and taken
    once the code is stored. Fails first: `register the chain again`.
36a. STRUCK. 36b. STRUCK.
37. (R) THE MEASUREMENTS, WITHOUT WHICH THE RULE OF 5.7 IS NOT SHOWN: `verify-rly` itself
    under the meter, with proofs of 1, 3 and 15 signatures of one key type, and with one
    proof whose signatures are of two key types (two called codes), for each kind of
    claim the carrier sends. The count, the called codes and the pages of each run are
    ASSERTED, to the unit, and the relay's own work is what is left when the signatures'
    part is taken off.
38. (R) `the_need_by_shape_holds_every_measured_proof`: the function of 5.7 gives, for
    each proof of 37, a need that covers the run and is not over the rule's room; a proof
    stated one unit under its use is refused with `a run is over the budget`.
39. (C) `a_proof_over_the_limit_is_said_before_it_is_signed`: 256 signatures of R1.
40. (B) the four tests of `real_tests.rs` go green, each as it is written.

RULES OF THE EARLIER TEXT THAT NEED NO TEST NOW, each because the rule is gone: place 3
of the relay; "at most 16, in order, none twice", and a checker left out of the claim's
list; what a checker calls, asked again after `register`. The tests of the width that
this step's rules lean on are H.8's: 7 (no name and no caller), 8a (no shared instance),
11a (the profile from Hc to 5c) and 11b (a state signature and the list).

WHERE TEST 37 CAN LIVE. `verify-rly` is not one of the modules the node's tests store, and
its proofs are made by the relay's test library on booted chains. So it lives in
`rs-test-Relay`, on the tester, which runs the node's own check: the use of a run is
found there with nothing new, as the least budget under which the transaction is taken
(given one unit less it is refused with B3's text). The other place is the node's
`nested_check_reuse.rs`, beside `the_relays_shape`: it needs `verify-rly` built for the
node's tests as their other Rust modules are, and proofs written out as vectors by the
relay's tests. It is taken only if the tester cannot do the first. (Whether the tester
shows a run's three parts was NOT READ; by the least budget it shows the sum, and the
parts are told apart by proofs that differ in one count.)

The pages, and the whole run:

41. The pages that form or show a producer's claim (5.5). A candidate registers from the
    page with a claim by hash: with Hc, where every former moves (H.9). The page shows
    the hash and the account that holds the code, and the walks are written: with 5m.
42. The whole test run with no red entry that this text does not name.
43. Both node programs in one network: the other half's, with its last row (5.12).

### 5.11 Open points

FOR THE OWNER, OF THIS STEP: NONE. Point 1 as it stood, a chain shut out of another by one
stored module, is answered by his decision and STRUCK. What goes to him with the whole
hash is H.11's first point, the form of a call; and nothing of this step goes to head
without his word.

OPEN, AND NOT SETTLED HERE:

17. **B goes on accepting under a record and a checker that A has left** (5.6). Options:
    (a) leave it, said plainly to whoever takes a channel for something; (b) B's
    authority can WITHDRAW a code hash for the relay: the relay's chain service keeps the
    withdrawn hashes and takes no claim whose proof was checked by one. (b) needs the
    claim to say, under its digest, which codes checked its signatures: the exact list
    that 5.6 took out of the claim, in the form the second reading asked of it (exactly
    the set, in ascending order of the hashes' bytes, a claim with any other list
    failing in `verify-rly`); (c) a channel names the newest record of A it has seen, and
    B's authority can close channels behind it. RECOMMENDED: decide it with the relay's
    ask and not inside this step, and take (b) then: it is the only one that answers a
    checker found to be broken. Its list is a member of its own, written out with that
    decision; nothing of this step keeps one for it (point 16). Until it is decided, (a)
    is what is so. AND (a) IS WIDER THAN IT READS: a hold by ANY account keeps a left
    checker's code on B (point 9), and `setcode` has no action by which B's authority
    drops another account's hold (second reading). "For as long as B holds that code"
    is for as long as any one account wishes, and (b) is the only cure.

OURS, AND SETTLED HERE (each can be reopened by whoever builds it, with a reason):

1. STRUCK.
2. Replacing the code that checks the producers' signatures. (i) The write is refused
   while a claim names the code, and the change goes in three steps (5.2). (ii) The node
   keeps replaced code listed while a claim names it. SETTLED: (i). (ii) needs entries of
   the list that no account holds any more and a rule for when they go; the checkers
   change rarely.
3. The first block and the claims rule. SETTLED: held to it (5.2).
4. What the auth state holds. SETTLED: the list's stored code and the limits, no rows by
   account, so that one lookup serves both kinds of claim (5.2).
5. The words where listed code calls unlisted code. SETTLED: words of their own (5.4).
6. For which claim a prover answers, and what it names. SETTLED: for its key, whatever
   code; a prover names keys and no code (5.5).
7. Which refusals name the block, and how. SETTLED: V5's only, as bytes in a member of
   the refusal; no text is read back (5.8). PROPOSED and not read against the writer: the
   member's place in the trace and in the refusal object.
8. Does a channel follow a new checker? SETTLED by the call by hash: it follows A's own
   signed record wherever B holds the code (5.6). No step builds it.
9. Who keeps the code of a channel's checkers stored on B while the channel lives?
   Without a holder a channel stops when the last account that holds the checker lets go
   of it, until someone stores the code again; nothing is lost, and the same transaction
   is taken once the code is back (5.6). SETTLED: WHOEVER SENDS THE PROOFS HOLDS THE
   CODE, and the relay's chain service holds none. Any account may hold stored code
   (`holdCode` of `setcode`, 3.3; read: `packages/system/SetCode/service-rs/src/lib.rs`),
   and the sender knows the hashes: they are in the records of the proof it holds. 5k is
   that step: the carrier and the test library hold, under the account they sign with,
   the code of each checker their proofs name, and say in words where B lacks one. THE
   OTHER WAY, a hold by the chain service for each channel, needs the service to know
   which codes a channel's proofs are checked by, and only a claim can tell it: the list
   5g removes, made exact and bounded, and written again at every change of A's
   producers. Not taken (5.6 has the reason). Who is counted for a hold is 3.3's
   question. ONE THING IS NOT ESTABLISHED, AND 5k's FIRST STEP ANSWERS IT; it is a
   question of the tree as it stands, whatever 5k does: CAN A ROW OF STORED CODE STAND
   WITHOUT A COUNT ROW? `holdCode` takes the size of such code from the stored row
   itself and starts its count at 1; `releaseCode` takes the count to 0 and REMOVES
   THE CODE (`stored_size`, `decrement_ref_count`; read, with the second reading). So
   if stored code can stand uncounted after `init` (written past `setcode`), any
   account removes it with two actions, a listed checker's among them. The second
   reading found no such row on a chain booted the usual way and did not show there is
   none. First a test that asks it of a booted chain, every row of stored code against
   its count. Where one can stand: `holdCode` refuses code that has no count row, in
   words of its own, before 5k leans on it.
10. `verify-rly` and the flag `isVerify`. The node no longer needs the flag to run it,
    and with the flag its code rides in every chain's list and headers. RECOMMENDED: keep
    the flag through 5g (place 2 uses 3.5's function, which asks it), then take it off in
    a step of its own, with a function that asks no flag.
11. A proof that needs more than one transaction can state (5.7). Options: a descent
    taken in parts, the channel's row keeping the consensus reached; a lower
    `MAX_SIGNATURES`. RECOMMENDED: the first, after 5j, when the measurements say how
    large a proof fits. Until then the signer is told before it signs. (Whether
    `register` can be sent in parts today was NOT READ; the channel's row has a member
    `descentProven`.)
12. A checker the library's table has no number for (a sending chain's own). SETTLED for
    now: the carrier is given the number by whoever runs it, or says it has none.
13. The second `VerifyProver` (5.5): the rule shared or the copy removed, when 5c touches
    it.
14. STRUCK.
15. On which engines listed code runs, and under what. SETTLED: the engines that count,
    with one fixed ceiling and no budget (5.3). The other way, the same admission asked
    again on the engines that do not count, keeps two sets of engines for one kind of
    code and leaves a listed run with no end of its own. The number is not settled: 5.3
    has the one mark of that, and how it is settled.
16. `verifiers` in the relay's claim and in a channel's row. SETTLED ONCE: it leaves in
    5g, and no step of this text brings any of it back, 5k included (point 9; 5.6).
18. Does `verify-rly` hold A's record to A's own list? SETTLED: yes, as today (5.6, 1).
    Without it B would take a signature under code A's record names and does not list,
    which A's own nodes refuse.

### 5.12 The order of the build, and the other half

Rust only. Each step lands by itself: after it the full test run has no red entry it did
not have before, but for the width, whose red entries H.9 names. THE FLIP IS IN THE WIDTH
LANDING (Hc of H.9): a block's claim gets its 32 bytes and its lookup by hash there, with
everything that the bytes force, and no commit holds an account in the 32 bytes. What is
left for 5c is the rules this step ADDS for listed code.

Sizes are of what changes, tests with it. They are estimates made from searches and from
reading, with no line written, and each can be off by a third either way. The second
reading of step 5 found the first sizes of this table too small on the whole hash, 5c's
by more than two: what 5c was by id, about 2,500 lines, was then about 3,500 inside the
width and about 1,600 after it. The second reading of the whole-hash text found more
that the width must carry, about 4,400 inside the width and about 1,850 after it; and
the narrow reading after it, more again: it is about 4,800 inside the width and about
1,850 after it.

| Step | What | Tests of 5.10 | Size | Owed after it by the node program written in C++ |
|---|---|---|---|---|
| 5a | The library: `Consensus::listed`. No caller yet. BUILT by id (`rust/psibase/src/block.rs`, with test 1 beside it); taken to the whole hash, and to a bare list, by Ha of H.9 | 1 | built: about 100 lines. Ha: about 60 | nothing after Hc: its library's claims rule asks by hash there, with `listed` inside it (H.9) |
| 5b | A listed checker accepts by `01` only; the tests' verify services return `true`. BUILT. THE RULE IS ASKED IN ONE PLACE, the root every run of verify code is entered through (`exec_root_called`, `transaction_context.rs`): what held the code of a transaction's claim to `01` there (3.2, V5) is asked of both verify modes, so a root of the listed mode is held to it by whatever way it is entered. WHAT TURNED RED, with the rule tried alone on the whole node workspace: 12 tests. Nine of `consensus_sim`, three in `attest.rs` and six in `joint.rs`, whose verify services returned nothing. And three this text had not named, each entering code at a root of the listed mode that did not answer `01`: `sha256_is_the_same_in_every_kind_of_run` (`index_threads.rs`) and `verify_mode_makes_no_tail_call_by_account_or_by_id` (`tail_calls.rs`), whose flagged modules answer `true` after what they check; and `verify_bls_accepts_and_refuses` (`system_services.rs`), by `verifyAgg`, which returns `true` (5.5: built before this step's rule, which needs it). NOT RED, though this text named them (second reading, the last two bodies not read): `consensus_sim`'s `routing.rs`, whose module answers `true` all the same, so that what its test says of it stays so (the chain's verify service takes the key); `replaced_change.rs` and `light_records.rs`, where no test turned red and the verify services are as they were | 6 | about 300 lines | the same in its listed mode; its builds of the checkers return `true` (3.3, owed already) |
| Hb, Hc | THE WIDTH, AND THE FLIP IN IT (H.9). Of this step: the record's three members; P0, P1, P2 and the entry of P4, with the list handed to the check by every caller and a state signature checked on an auth state (5.3); listed code under version 0 (5.3); C1 of 5.4 and its words; the library's claims rule in the node and in `Producers`; the rule of 5.2 at every write; `Producers` by hash; the provers and the node's call for its keys; the boot; EVERY former of a producer's claim (H.9's table: none is left for 5m); `programs/snapshot` as far as the library forces; and every line of the relay that reads a claim's first member (places 1 to 3; place 4's call; `listed` in its core) | 1a, 3, 5, 13 to 16, 19 to 22, 25, 26; 11a and 11b of H.8 | Hc is about 14,200 lines, where the first count was 10,500 and the second 13,000 (H.9 has what changed); about 4,800 of them are this step's | all of it (H.9): its claim and record are widened in its library with Hc, and no file of the program is edited by this set. Its claims rule, its checks at a write by 5.2 whole, the lines its compiler forces and every whole feature are its own builder's. The C++ builds of `Producers` and `AuthSig` are out of the build from Hc. Until its twin lands the two node programs make no network together |
| 5c | WHAT THE FLIP LEAVES. Listed code on the engines that count, under the ceiling (P3, P4); the compile step, at V4 and at P3; C2 and C3 of 5.4 (C1 and its words are in the width; test 9 holds them here on the engines that count); the auth state without its rows by account; the list made in one place; the node's two loaders hold a loaded record to the claims rule, and the file's loader asks who signed before it runs a check; the file's loader makes its auth state from the record IN OFFICE of the node it loads into where that node has a change pending, test first: a load into a node whose own status has a change of the services pending (5.3, "In one case the code does not do that yet", with the lines); the third loader, `programs/snapshot`, asks the node's one place through a door of the tester, and its own copy of P0 goes; the second `VerifyProver`. (`verifyAgg` returns `true`: BUILT ahead of this step, before 5b, 5.5) | 7, 7a, 7b, 8, 9, 9a, 10, 11, 12, 12a, 18 | about 1,850 lines, more than half of them tests (it was 1,600 before the third loader) | the same rules in its listed mode; the ceiling's number; the constant 14; its loaders |
| 5d | The first block held to the claims rule | 17 | about 200 lines | the same check at its first block |
| 5e | A refusal at V5 carries the block, as bytes: the trace's member, the refusal's member and `RTransact`'s writer, the library, the vector; the Rust signers read the member | 23, 24, 24a | about 800 lines; the least certain of these sizes, since the writer was not read | the same member, from the vector; its signers read it |
| 5f | The relay's answers: `verify-rly` returns `true`, and takes `true` only from a producer's checker (place 4). `rs-test-Relay` and `rs-test-Bridge` GREEN | 29, 34, 35, 40 | about 500 lines | nothing in the node. The relay has a Rust build only |
| 5g | The list goes, for good: `verifiers` in the claim and in the row, `require_verifiers`, the comparison in `check_descent`, the rule of a change, and where `Merkle`'s query service builds it (5.6); a channel follows A's record | 31, 32, 36 | about 900 lines, most of them removed lines and tests | nothing in the node beyond what the width owes |
| 5h | STRUCK | | | |
| 5i | The library: a need of three parts; the rule for a run that called code. BUILT (`rust/psibase/src/verifier.rs`, with its test beside it), and unchanged by the whole hash | (L) the four standard needs unmoved; a need of a run that called one code | about 250 lines | the third part in its signing library |
| 5j | The measurements; the need by shape; the carrier and the test library state by it | 37 to 39 | about 600 lines | nothing in the node |
| 5k | Whoever sends the proofs holds the code: the carrier and the test library hold, by `holdCode`, the code of each checker their proofs name, and say where B lacks one. No list, in no claim and in no row (5.11, 9). ITS FIRST STEP is the question of 5.11, 9: whether stored code can stand without a count row, which a hold and a release would then remove | first: every row of stored code of a booted chain has its count. Then one test: the checker's last other holder lets go and a message is still taken; one for a checker B does not store, said before anything is sent | about 300 lines | nothing in the node |
| 5l | STRUCK as a step: a channel follows with 5g (test 36) | | | |
| 5m | The pages that SHOW a producer's claim or a channel's checkers, and the walks. What FORMS a claim moved in Hc (H.9) | 41 | not estimated: NOT READ | nothing in the node |

Together: about 360 lines before the width (5b, Ha), about 14,850 in it (Hb, with the
check of H.10, and Hc), and about 5,150 after it (5c to 5g, 5j, 5k). Of these about
10,300 are this step's: what is before the width, about 4,800 of the width, and what is
after it. By id the same steps were about 7,200. The other 10,050 or so of the width are
step 3, taken to the whole hash, and the check; about 1,300 of them are in files of
other keepers. Before the second reading of the whole-hash text these sums were 10,900
in the width and 5,200 after it, and after it 13,650 and 5,150: H.9 has what the width
gained each time; after it 5c gained the third loader, and 5k lost its list.

5b and Ha need nothing and land first. The check of Hb needs nothing either, and lands
by itself (H.9). The width needs all three. 5c needs the width. 5d needs
the width, since its test boots with a key. 5e and 5i need nothing of the others; 5e's
tests that compare V5's whole text move with it. 5f needs the width. 5g needs 5f. 5j
needs 5f and 5i. 5k needs 5f, and nothing of 5g: it keeps no list.

WHEN THE TWO RED ENTRIES GO GREEN. With 5f, and nothing before it makes them green. That
they go green with 5f, while the lists still compare A's entries with B's own, is
INFERRED: the test chains are booted from one set of packages, so the two lists are
equal. Where that does not hold they go green with 5g, and the landing of 5f says so.
That they fit the budget stated by count is likely and not shown (5.7).

OWED AT 5f, AND NOT IN THE TREE BEFORE IT. Three tests, named here so that the landing
of 5f is held to each:
- test 34, `a_checker_that_answers_false_fails_the_proof`: until it is written, place
  4's refusal `the claim's code did not accept the proof` has no test;
- test 35, `the_relays_checker_replaced_since_the_claim_was_formed`: until it is
  written, place 2 at the service (the code of `verify-rly` replaced, or its flag lost,
  after the claim was formed) is held by the core's test of `is_among` alone
  (`a_relay_claim_names_the_code_it_is_given`, `packages/user/Relay/core/src/tests.rs`);
- a test of the carrier's read of the relay's checker (`relay_checker`,
  `packages/user/Relay/carrier/src/main.rs`): it refuses an account with no code row,
  without the verify flag, with a hash of 32 zero bytes or with a `vmType` that is not
  0, and reads the hash as hex text from `setcode`'s query. It was compiled for the
  host and never run, and no test holds it.

`verify-rly` loses its flag (5.11, 10), a descent is taken in parts (5.11, 11) and the
point that is open (5.11, 17) come after this order, each as a step written out when it
is taken.

WHAT TURNS RED AT THE WIDTH AND IS NOT THIS HALF'S TO MEND is in H.9: the entries of the
full run that start the node program written in C++ on the packaged Rust `Producers` with
a keyed producer.

What stays the other half's alone: both node programs in one network (test 43), and the
C++ builds of `Producers` and `AuthSig`, which no package carries, which still go by
account (3.3), and which are OUT OF THE BUILD from Hc until that half brings them back
(H.9: they do not compile once the member is 32 bytes).

## Steps 3 to 5, in outline (each is written out here before it is built)

- **Step 3.** Native table 31, the node's alone: code id to full hash (3.1 above, built in
  the Rust node). A claim names its checker by id: 3.2 above for the node, 3.3 and 3.4 for
  the services and the signers, 3.5 for a service that has a claim checked for itself.
  DECIDED SINCE, and not built: a claim names its code by the whole hash, and table 31
  leaves ("The whole hash", above).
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
- **The whole hash.** Written out above, before step 5; decided, and not built: a claim's
  first member is the 32 bytes of its code's hash, in a transaction's claim and in a
  block's; the node finds the code among the stored code by those bytes; an action names
  code by its hash; native table 31 and the binding leave.
- **Step 5.** Written out above ("Step 5"), read again on the whole hash, not built but
  for 5a and 5i: a producer's claim names listed code by its hash; listed code calls listed
  code only and runs counted, under one ceiling (TURNED BY THE OWNER'S WORD: listed code is
  not counted and has no ceiling; 5.1 has the mark); the relay's four places, with the call by
  hash as the tie between chains; the need of a relay proof; what a signer is told on each
  refusal. Both node programs in one network, the whole test set and the browser walks are
  its last tests (5.10, 41 to 43).
