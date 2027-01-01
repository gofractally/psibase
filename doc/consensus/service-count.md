# The service count of a transaction

`ConfigRow::maxServicesPerTransaction` limits how many services one
transaction may call (gofractally/psibase#2409). This document is the rule.
It is defined on the calls an execution makes and on chain state, and on
nothing an implementation has (instances, memories, caches, maps). The C++
node and the Rust node implement it; a third implementation needs nothing
but this text, the shared vectors and the test cases named at the end.

## Terms

**Execution.** One run the node starts: it makes one call (the *root call*)
to a service, and everything that call leads to belongs to the execution.
The executions are listed under "Every execution has its own count".

**Objective execution.** The part of an execution that every node which
applies the block performs identically: the root call and every call made
below it in the ordinary run mode. A call made with a run-mode flag
(`CallFlags::runModeRpc` = 1, `runModeCallback` = 2), and everything below
such a call, is **not** objective: see "Calls in another run mode".

**The transaction service.** The account `transact`. To run a transaction
the node calls its entry `processTransaction` with sender 0 (no account).

**A call** is one of:

1. the root call of the execution;
2. a call a service makes with the host function `call(action, flags)`, to
   another service or to itself.

A write makes no call. (Before gofractally/psibase#2437 the node called
`transact::kvNotify` for every metered write, and that was a third kind of
call; storage is now counted by the node itself: `storage-billing.md`.)

## The rule

1. **What counts.** The service count of an execution is the number of
   distinct account names that *receive a call* in its objective execution.
2. **Once, at the call.** A name is counted the first time it is called and
   not again, however often it is called afterwards and whatever becomes of
   the call. A call that fails after it was counted stays counted (the
   failure ends the transaction unless the chain returns aborts to callers;
   either way the count is not undone).
3. **A name, not a program.** The count is taken before the node looks at
   what the name is. A call to an account that has no code, or that does not
   exist, counts its name and then fails as it always did
   (`unknown service account: <name>` when there is no account,
   `service account has no code` when it has none). Whether a name counts
   never depends on state.
4. **The check.** A call that names a service not yet counted fails if the
   count already equals the limit of the execution. For a transaction:

   `service limit exceeded: at most N services in one transaction`

   (N is the limit). For every other execution, and for the count of the
   other run modes: `exceeded maximum number of running services`. The
   failure is the node's: it is raised in the caller, the name is not
   counted, and no caller can catch it; the execution fails.
5. **The codes a service asks count with the names.** A call with the flag
   value 3 (`claims-build.md`, 3.5) names stored code by its hash, and the
   node runs that code and every code it calls by hash. Each such hash is
   counted where the service that asks is counted: in the execution's own
   count, or in the count of the other run modes where the service runs in
   one of them. A hash is counted once in an execution, however often it is
   asked or called and in however many such calls, and it stays counted
   when the call ends. Names and hashes together are held to the one limit
   of rule 4: a call that names a service not yet counted, and a code not
   yet counted, each fail if the names and the hashes counted already equal
   the limit, with rule 4's message for that count. A hash and a name are
   counted apart: code named by its hash has no account. (In the Rust node; the
   node program written in C++ follows.)

## The order of the checks at a call

For a call a service makes (`call`), in this order; the first that fails is
the outcome:

| # | Check | Message |
|---|---|---|
| 1 | the caller has stack left for a call | `stack overflow` |
| 2 | the call is not deeper than `maxCallDepth` | `call depth exceeded: at most N nested calls` |
| 3 | the action is well formed | `call: invalid data format` |
| 4 | the flags: a run mode may only be asked for from the ordinary run mode of a transaction (the value 3, a claim's code run for a service, `claims-build.md` 3.5: from any run but that of verify code); any flag other than 0, 1, 2, 3 is invalid | `Can only change run mode in a transaction`; `Invalid call flags: F` |
| 5 | a service that sends as another account is privileged | `service is not authorized to call as another sender` |
| 6 | no service of this execution has aborted (only where aborts return to callers) | the first abort's message, or `the transaction was aborted` |
| 6a | only for a call with a run-mode flag, which is the call that changes the run mode: the code row of the service that call names (the chain's row, `DbId::native`, as it is at that moment, with what the transaction has written so far) has the flag for the mode asked for, `allowSubjectiveMode` (bit 2) for RPC mode, `allowCallbackMode` (bit 3) for callback mode; an account with no code row has neither (gofractally/psibase#2416) | `service may not be called in subjective mode`; `service may not be called in callback mode` |
| 7 | **the count** (rule 4) | above |
| 8 | the execution has not timed out | `transaction timed out` |
| 9 | the name has code | rule 3 |

A name is counted at step 7 and only there: when one of the checks 1 to 6a
fails the name has **not** been counted. When 8 or 9 fails it has.

For a root call the node makes checks 7, 8, 9.

If the call has a run-mode flag (and passed checks 4 and 6a), the node enters
the other run mode between 6a and 7: the count at step 7 is then the count of
the other run modes, with its own bound (below). A node that applies a
block makes check 6a like the producer (it reads chain state only) and
does not make an RPC-mode call at all: no check from 7 on is made
for it and the result recorded in the block is returned
(`missing subjective data` if the block has none).

A call with the flag value 3 (`claims-build.md`, 3.5; in the Rust node,
the node program written in C++ follows) names code by its hash and not a
service. Checks 1 to 6 are made as for any call and 6a is not made.
Then, in place of 7 to 9, in this order:

- V1 to V3 of the code the hash names, with their texts;
- the limits for proofs are read, from the state as it is at this call
  ("Which state the limits are read from", below);
- the count of this one call: it starts at zero with each such call and is
  held to `numExecutionMemories` of the *proof* wasm configuration just
  read, as the verification of one proof is (below). No room:
  `exceeded maximum number of running services`;
- the count of rule 5: the hash, if this execution has not counted it, is
  counted with the names of the service that asks, against that count's
  limit. No room: rule 4's message for that count;
- the time; V4.

Each code the asked code calls passes the two counts in the same order
before it is looked for. A code refused by either count is counted in
neither. When the call ends its own count is gone and the instances it
made are gone; what it counted by rule 5 stays. Every node makes the
call: the outcome is a consensus outcome wherever the caller's is, and
for a transaction's own count the limit of rule 5 is the consensus number
`maxServicesPerTransaction`.

Check 6 after such a call: where the code that was asked aborted, the
service that asked is told and no service of the execution "has aborted"
by it: the execution goes on (`claims-build.md`, 3.5).

## Every execution has its own count

A count starts at zero when its execution starts. Nothing is carried from
one execution to another: two transactions in one block each have their
own.

| Execution | Root call | Limit | Consensus |
|---|---|---|---|
| A transaction applied in a block | `transact::processTransaction` | `maxServicesPerTransaction` | yes |
| The node's own transaction at the start of a block (a transaction of the form given below) | the same | 64, a constant (`ConfigRow::servicesPerTransactionCeiling`) | yes |
| The genesis transaction (the first of block 1) | none: the node itself stores the services its one action lists | nothing is called; the count stays 0 | yes |
| The verification of one proof | `verifySys` of the claim's service | `numExecutionMemories` of the *proof* wasm configuration | yes |
| The trial run of a transaction before a producer includes it | `transact::execTrx`, by the node-local transaction service | `maxServicesPerTransaction` | no: it decides what a producer admits, not whether a block is valid. A producer that admitted more would have its block refused under the first row. |
| A query, a callback to a node-local service (`onBlock`, `onTransaction`, `nextTransaction`, `preverify`), a run of the node's queue, a timer | the service's entry | `numExecutionMemories` of the *transaction* wasm configuration | no: the node's own bound |

**The usable number.** The chain's own services are counted like any
other: the transaction service and those it calls to authorize, meter and
record the transaction. What a transaction's
actions may use is the limit less those names. Some of them are first
called *after* the actions (on the default test chain `events`): a
transaction whose actions fit can still fail there, at a chain service,
with the limit's message. The default test chain names no billing
service. On it 5 names are counted before and during the first action that
writes (`transact`, `db`, `accounts`, `auth-any`, and the action's own
service) and 1 after, and none of the chain's own is called in another run
mode; the vectors pin them (`chain`). At the default limit of 32 that
chain leaves a transaction's actions 26 names beyond the first action's
own service.

Where a chain names a billing service, that service is counted too: 6
names before and during the first action that writes (`transact`, `db`,
the billing service, `accounts`, `auth-any`, and the action's own service)
and 1 after, which leaves 25 names at the default limit. `cpu-limit`, which
a trace then shows after the actions, where `transact` asks it for the time
the run took, is not counted: it is asked in RPC mode only, see "Calls in
another run mode". The vectors pin this chain as well (`billed`): the test
has `transact` name a billing service that answers every call and calls no
service. (`transact` makes every call to a billing service, and its one
call to `cpu-limit`, only where its row names a billing service; `db` it
calls itself, before any of them. What a billing service calls in its turn
is counted like any other call: these figures are of one that calls
nothing.)

**The start of a block.** Each block but the genesis block and block 2
starts with a transaction of the node's own, which the producer makes and
puts first in the block; a node that applies the block executes it with the
block's other transactions. It is known by its form, which is what both
have: **a transaction with exactly one action, whose sender is 0, whose
service is `transact` and whose method is `startBlock`**. (The transaction
service lets one such transaction run in a block, and no account can send
one.) Its outcome is the block's: if it fails the block is invalid. So it
is not held to the producers' number (no setting may be able to stop the
chain) but to the constant 64, the largest value the producers' number may
have, and its message is `exceeded maximum number of running services`.
What it calls is the transaction service's `startBlock`, what that calls
(the registered event indexer, which calls the merkle service where one has
registered) and the objective
transaction callbacks, which the transaction service runs in every
transaction, this one included. No billing service is called in it
(gofractally/psibase#3478; it was, for the block's number and to settle
what the transaction stored): a call that fails there gives the block up,
and a billing service is a network's own code. Only the transaction service can register
an objective callback (`transact::addCallback` with `objective` requires
the sender `transact`, and the callback's action must have the sender
`transact`): the producers, through the governance path.

## Which state the limits are read from, and when

All limits of an execution are read once, when it starts, before its root
call, from the state the execution starts in (with one exception, after
the list):

- `maxServicesPerTransaction`: `ConfigRow` (native table `configTable`),
  member `maxServicesPerTransaction`; 32 when the member or the row is
  absent.
- `numExecutionMemories`: `WasmConfigRow` of `transactionWasmConfigTable`
  or of `proofWasmConfigTable`; 32 when the row is absent.

A transaction that changes one of them is itself held, to its end, to the
value it started with; the new value holds from the next execution, which
may be the next transaction of the same block. This is so for the setter
`transact::setMaxServicesPerTransaction` too.

**The exception: the limits for proofs of a call with the flag value 3.**
Such a call runs under the `WasmConfigRow` of `proofWasmConfigTable`, all
of it (`numExecutionMemories` for the call's own count, and every limit a
module is admitted, compiled and run under), and that row is read AT THE
CALL, from the state as it is then, what the execution has written so far
included. An execution that writes the row is held to what it wrote in
its later calls of this kind, and two such calls of one execution can run
under different limits. Nothing else is read again: the limit the hashes are
counted against by rule 5 is the execution's own, read at its start.

A node accepts a row only within these ranges, whoever writes it, and the
write fails otherwise:

| Value | Range | Message outside it |
|---|---|---|
| `maxServicesPerTransaction` | 16 to 64 | `maxServicesPerTransaction too small for the transaction that sets it`, `maxServicesPerTransaction too big` |
| `numExecutionMemories` (either table) | 1 to 64 | `numExecutionMemories too small for a service to run`, `numExecutionMemories too big` |

## Calls in another run mode

Inside a transaction a service may make a call in RPC mode or in callback
mode. The producer runs such a call and records its result in the block. A
node that applies the block does not run an RPC-mode call at all, and runs
a callback-mode call but ignores how it ends (a failure inside it is
dropped and the recorded result is used). What happens inside such a call
is therefore not objective, and:

- the name such a call is made to, and every name called inside it, is
  **not** counted towards the transaction's service count; a name counted
  there is not thereby counted for the transaction, and the reverse;
- inside such a call no run mode can be asked for again (check 4): a call
  with a run-mode flag fails there and its name is counted nowhere. A call
  without a flag stays in the other run mode;
- check 6a is made for the name in the call that changes the run mode and
  for no other: a service reached by a call without a flag from inside
  such a call runs in that run mode whatever the flags of its code row.
  The flags say which services may be *entered* in a run mode from a
  transaction, not which services may run in one;
- those names have one count of their own for the transaction (RPC and
  callback together), bounded by `numExecutionMemories` of the transaction
  wasm configuration. The chain's own services use it too: where a chain
  names a billing service, `transact` asks `cpu-limit` in RPC mode for the
  time the run took, in every transaction that is ended with the service
  it was started with. That is 1 name there (the vectors' `billed`). Where
  no billing service is named, as on the default test chain, nothing is
  asked of `cpu-limit` and it is no name: 0 names (the vectors' `chain`).
  (Opening a table is not such a call. A service's own rows are opened
  from the two handles it starts with, which is no call at all; for every
  other open a service asks `db`, or `x-db` for a database of the node's
  own, without a run-mode flag, and that name is counted like any service
  called.) Reaching
  the bound fails the call on the producer, which then does not include
  the transaction;
- the codes a service asks from inside such a call (rule 5) are counted
  with those names, against that bound.

The bound's *value* is chain state, read like every other limit, so every
producer evaluates the same number. It is not a consensus *outcome*: a node
applying a block never fails a block for it (it does not make the RPC-mode
call, and drops a callback-mode call's failure).

## The ceilings: what a node must be able to honour

A value a node accepts into chain state must be one every node can honour,
and running out of address space must never be the outcome of a
transaction or a block. Each service that runs reserves address space for
its linear memory, so the ranges above are derived from the address space:

- **Slots.** One execution context (a thread of the node that executes)
  can have at most `ceiling + max numExecutionMemories` = 64 + 64 = **128**
  services running at once: the execution's own and those of the other run
  modes. The codes of a call with the flag value 3 are within the 128:
  each is counted with the names of the service that asks (rule 5), so the
  services a count has entered and the codes of its open call are together
  at most that count's limit, and such a call is never open inside
  another. Each node keeps a pool of exactly 128 slots per context
  (`WasmConfigRow::executionMemorySlots`), made with the context and never
  resized.
- **Bytes per slot in use.** The psizam engines (JIT, LLVM): **8 GiB** and
  two guard pages, kept for the life of the context (`max_memory = 4 << 31`:
  twice the 4 GiB a wasm32 memory can address, so that base + 32-bit index
  + 32-bit offset cannot pass the guard). The wasmtime engine, the node's
  default: an instance's memory is the instance's, **4 GiB + 64 MiB** (4
  GiB reserved, a 32 MiB guard before and after), released with the
  instance; the first 256 instances of each engine come from a pool
  reserved once when the engine is made, 256 × (4 GiB + 32 MiB) ≈ 1.01 TiB
  for each of at most four engines (two float profiles, with and without
  debugging), ≈ 4.03 TiB; a node whose system refuses that reservation
  runs without the pool.
- **Contexts.** At most **64**: every thread that executes holds a session
  of the store, which has 64 (a node uses at most 60 for its threads; the
  context that verifies block proofs and the indexer's are within the
  rest).
- **Everything else.** The store reserves up to 32 TiB.

| | psizam engines | wasmtime |
|---|---|---|
| slots × bytes × contexts | 128 × 8 GiB × 64 = **64 TiB** | 128 × 4.0625 GiB × 64 = **32.5 TiB** |
| engine pools | 0 | 4.03 TiB |
| store | 32 TiB | 32 TiB |
| total | 96 TiB | 68.5 TiB |
| left of 128 TiB (47 bits) | 32 TiB | 59.5 TiB |

So the ceiling of `maxServicesPerTransaction` is **64** and
`numExecutionMemories` is accepted from **1 to 64**. (The worst case needs
every slot of every context in use, which no workload reaches; it is the
bound, not an estimate.) The former ceiling of 1024 with an unbounded
`numExecutionMemories` would have needed 1056 × 8 GiB × 64 = 528 TiB. A
build that has both kinds of engine is within 100 TiB.
`nativeTables.hpp` asserts the arithmetic at compile time.

If a reservation is refused all the same (a limit on the process's address
space or on its number of mappings), that is the node's failure: the node
says so on standard error and ends (`abort`). It is never a failed
transaction or a refused block.

## The floor, and objective callbacks

The floor of 16 is what the transaction that sets the limit again needs:
the producers' governance path calls 10 names with billing on; 6 are to
spare. (11 and 5 before the adjuster moved into billing.)

An objective callback is run in every transaction, after its actions, so
the service it names is counted in every transaction, including the one
that sets the limit and the one that removes the callback. The transaction
service therefore keeps

`maxServicesPerTransaction ≥ 16 + (distinct services the objective callbacks name)`

from both sides: `setMaxServicesPerTransaction` refuses a lower value
(`maxServicesPerTransaction must be at least N while objective callbacks name C services`),
and `addCallback` refuses an objective callback that would break it
(`objective callbacks naming C services need maxServicesPerTransaction of at least N`).
No sequence of its actions reaches a state in which the governance path
no longer fits. This is the transaction service's rule, not the node's:
the node's range is 16 to 64. What a callback's service calls in turn is
not known to the transaction service; the transaction that adds a callback
already runs it and fails if the limit has no room for all it calls, and
after that the producers answer for what their callback calls.

## What a privileged service is told

The host function `getCalledServices(dest, destSize) -> i64`
(`host-api.md`, section 10; gofractally/psibase#3275) gives a privileged
service the names its execution has counted so far. It is there so that
the service that bills a transaction can be handed, once a transaction,
the services whose code the transaction started. The answer is read off
the count above when a service asks: the node keeps nothing more for it,
and a call between services does nothing it did not do before.

- **The answer.** The names in the execution's own count (rules 1 to 3) as
  it stands at the call: 8 bytes for each, the account's number with the
  low byte first, the lowest number first (by the number, not by its
  bytes: 255 is told before 256). Each name once. The name of the root
  call and the asking service's own are among them like any other. The
  bytes are written by the destination rule (`host-api.md`, section 1) and
  the call returns their size.
- **Not in it.** A name that is counted with the other run modes ("Calls
  in another run mode"): the service a call with a run-mode flag names,
  and everything called inside such a call. A node that applies a block
  does not make those calls as the producer did, so they are no part of
  an answer every node has to give alike. A name called both ways is in
  the execution's own count and is told. No hash is told: the codes a
  service asked (rule 5) are counted beside the names and stay out.
- **Asked from inside a call in another run mode**, a service is told the
  same names: those of the execution's own count, not those of the run
  mode it is in. Its own name is then among them only if it was also
  called with no flag.
- **How many.** No more than the limit of the count, and no limit is above
  64 ("The ceilings"): at most 64 names, 512 bytes.
- **Every name told has run.** A name is counted before its code is looked
  for (rule 3), but a call that then finds no code fails the execution,
  and a service that was told of an abort is answered nothing more by the
  node. So where the call is answered, each name told is an account whose
  code the execution entered.
- **Who may ask.** A service whose code row has the privilege
  (`isPrivileged`, bit 0). Any other is refused, with the node's cause
  `refused`: `getCalledServices requires privileges`. Code named by its
  hash has no row and no flag, so it is refused in those words whoever
  runs it: the code of a claim, a listed verify service, and the code a
  privileged service asks with the flag value 3. An index service is
  refused every call but its own:
  `an index service cannot call getCalledServices`.
- **Every execution.** The rule is of an execution, whatever its kind
  ("Every execution has its own count"): in a query or a callback of the
  node a privileged service is told the names of that execution. A count
  starts at zero with its execution, so nothing of an earlier one is
  told.
- **A hard fork.** A node admits a module only if it has every function
  the module imports (`host-api.md`, section 9). Code that imports
  `getCalledServices` is therefore set only on a chain all of whose nodes
  have the function. The Rust node has it; the node program written in
  C++ follows (`cpp-follows.md`).

`vectors/called-services.json` has the answer for sequences of calls, and
the two refusals. The Rust node's tests
(`rust/node/psinode-native/tests/native_functions.rs`):
`a_privileged_service_is_told_the_names_its_execution_has_called` (the
order, the three forms of the destination rule, a second execution of one
context, and who is refused) and `called_services_are_as_the_vectors_say`
(every case of the file).

## Vectors and tests

`vectors/service-count.json`:

- `chain`: what the default test chain calls in every transaction, by name
  and in order, and how many names are counted (`pre`, `post`,
  `otherModes`). Each tester measures them and is held to the file, so the
  two nodes must count the same names. The default test chain names no
  billing service.
- `billed`: the same for that chain once `transact` names a billing
  service (in the test, one that answers every call and calls no service).
- `texts`: every message above.
- `cases`: call sequences with the limit, the expected count and the call
  that fails.

`packages/psibase_tests/test/test_service_count.cpp` (one wasm, run under
the C++ `psitestc` in `t-psibase-tests` and under `psitestr` in
`rust-node-service-count`) runs the cases and, with the numbers and texts
of the file: the setter and the next transaction of its block; a trial run
against a run in a block; the range of `numExecutionMemories`; the other
run modes at their bound; a proof at its bound; objective callbacks.

`rust-node-live-service-count` (the phase `service-count` of
`rust/node/psinode/live/sync_live.py`): a chain a C++ node produces is
executed from its first block by a Rust node, and a chain a Rust node
produces by a C++ node, with transactions at the limit and at the other
modes' bound in their blocks; each node refuses the transaction one over
with the same message; and the start of a block runs an objective callback
above the producers' limit on both.

Rule 5 (the Rust node alone, until the node program written in C++ has the
flag value; `rust/node/psinode-native/tests/native_functions.rs`):
`the_codes_a_service_asks_are_counted_with_the_services_it_enters` (names
and hashes at a limit of 16 in a transaction, and at the node's bound in a
query) and
`two_groups_and_the_codes_they_ask_have_no_more_than_128_instances` (the
largest limits: 64 and 64 and a call of 64 codes). `claims-build.md`, 3.5,
says what each holds and by which faults it was seen to fail. The vectors
file has no case of rule 5 yet: both nodes run it.
