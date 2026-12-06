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
   another service or to itself;
3. `kvNotify`: a call the node makes for a service, to the transaction
   service, method `kvNotify`, sender 0, when the service writes a metered
   row. It is made, as part of the write and before the write returns, for:
   - `kvPut` to the database `service` or `native`: always;
   - `kvPut` to the database `writeOnly`: when the caller is not in another
     run mode;
   - `kvRemove` from `service` or `native`: when the row existed.

   It is not made for the databases `subjective`, `session`, `temporary`,
   `nativeSubjective`, `nativeSession`, for a `writeOnly` write made in
   another run mode, or for the removal of a row that does not exist. It is
   made whoever writes, the transaction service included. What `kvNotify`
   does is the transaction service's code: on the default chain it calls
   the resource service (`vserver`), whose own write is again followed by a
   `kvNotify`. Those are calls of kind 2 and 3 like any other.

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

## The order of the checks at a call

For a call a service makes (`call`), in this order; the first that fails is
the outcome:

| # | Check | Message |
|---|---|---|
| 1 | the caller has stack left for a call | `stack overflow` |
| 2 | the call is not deeper than `maxCallDepth` | `call depth exceeded: at most N nested calls` |
| 3 | the action is well formed | `call: invalid data format` |
| 4 | the flags: a run mode may only be asked for from the ordinary run mode of a transaction; any flag other than 0, 1, 2 is invalid | `Can only change run mode in a transaction`; `Invalid call flags: F` |
| 5 | a service that sends as another account is privileged | `service is not authorized to call as another sender` |
| 6 | no service of this execution has aborted (only where aborts return to callers) | the first abort's message, or `the transaction was aborted` |
| 6a | only for a call with a run-mode flag, which is the call that changes the run mode: the code row of the service that call names (the chain's row, `DbId::native`, as it is at that moment, with what the transaction has written so far) has the flag for the mode asked for, `allowSubjectiveMode` (bit 2) for RPC mode, `allowCallbackMode` (bit 3) for callback mode; an account with no code row has neither (gofractally/psibase#2416) | `service may not be called in subjective mode`; `service may not be called in callback mode` |
| 7 | **the count** (rule 4) | above |
| 8 | the execution has not timed out | `transaction timed out` |
| 9 | the name has code | rule 3 |

A name is counted at step 7 and only there: when one of the checks 1 to 6a
fails the name has **not** been counted. When 8 or 9 fails it has.

For `kvNotify` the node makes checks 1 and 2 for the writing service, then
7, 8, 9. For a root call: 7, 8, 9.

If the call has a run-mode flag (and passed checks 4 and 6a), the node enters
the other run mode between 6a and 7: the count at step 7 is then the count of
the other run modes, with its own bound (below). A node that applies a
block makes check 6a like the producer (it reads chain state only) and
does not make an RPC-mode call at all: no check from 7 on is made
for it and the result recorded in the block is returned
(`missing subjective data` if the block has none).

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
other: the transaction service, those it calls to authorize, meter and
record the transaction, and those `kvNotify` reaches. What a transaction's
actions may use is the limit less those names. Some of them are first
called *after* the actions (on the default test chain `events`): a
transaction whose actions fit can still fail there, at a chain service,
with the limit's message. On the default test chain 7 names are counted
before and during the first action that writes (`transact`, `vserver`,
`accounts`, `cpu-limit`, `auth-any`, `diff-adj`, and the action's own
service) and 1 after; the vectors pin them.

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
(the registered event indexer, the resource service) and the objective
transaction callbacks, which the transaction service runs in every
transaction, this one included. Only the transaction service can register
an objective callback (`transact::addCallback` with `objective` requires
the sender `transact`, and the callback's action must have the sender
`transact`): the producers, through the governance path.

## Which state the limits are read from, and when

All limits of an execution are read once, when it starts, before its root
call, from the state the execution starts in:

- `maxServicesPerTransaction`: `ConfigRow` (native table `configTable`),
  member `maxServicesPerTransaction`; 32 when the member or the row is
  absent.
- `numExecutionMemories`: `WasmConfigRow` of `transactionWasmConfigTable`
  or of `proofWasmConfigTable`; 32 when the row is absent.

A transaction that changes one of them is itself held, to its end, to the
value it started with; the new value holds from the next execution, which
may be the next transaction of the same block. This is so for the setter
`transact::setMaxServicesPerTransaction` too.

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
  wasm configuration. The chain's own services use it too (opening a table
  is a call in RPC mode to `db`: 1 name on the default chain). Reaching the
  bound fails the call on the producer, which then does not include the
  transaction.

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
  modes. Each node keeps a pool of exactly 128 slots per context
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
the producers' governance path calls 11 names with billing on; 5 are to
spare.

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

## Vectors and tests

`vectors/service-count.json`:

- `chain`: what the default test chain calls in every transaction, by name
  and in order, and how many names are counted (`pre`, `post`,
  `otherModes`). Each tester measures them and is held to the file, so the
  two nodes must count the same names.
- `texts`: every message above.
- `cases`: call sequences with the limit, the expected count and the call
  that fails.

`packages/psibase_tests/test/test_service_count.cpp` (one wasm, run under
the C++ `psitest` in `t-psibase-tests` and under `psitest-rs` in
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
