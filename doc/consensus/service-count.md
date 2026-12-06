# The service count of a transaction

`ConfigRow::maxServicesPerTransaction` limits how many services one
transaction may use (gofractally/psibase#2409). This is what is counted. It
is defined on the transaction, by the calls it makes, and by nothing an
implementation has: not instances, memories, caches or maps. The C++ node and
the Rust node may keep the count however they like; for every sequence of
calls they fail at the same call with the same message.

## The rule

1. **What counts.** A transaction's service count is the number of distinct
   service account names that *receive a call* during its objective
   execution:
   - the call the node makes to the transaction service to run the
     transaction;
   - every call a service makes (`call`), to another service or to itself;
   - every call the node makes for a service as part of executing it, which
     every node that applies the block also makes: `kvNotify` to the
     transaction service for a metered write, and whatever that calls in
     turn (the resource service). These are calls like any other: the name
     called is counted.
2. **Once, at the call.** A name is counted the first time it is called and
   not again, however often it is called afterwards and whatever becomes of
   the call. A call that fails has still been made: its name stays counted.
3. **A name, not a program.** The count is taken before the node looks at
   what the name is. A call to an account that has no code, or that does
   not exist, counts its name like any other and then fails as it always
   did (there is nothing to run). So whether a name counts never depends on
   state.
4. **The check.** A call that names a service the transaction has not
   called yet fails if the count already equals the limit:

   `service limit exceeded: at most N services in one transaction`

   The check is made at the call, before any instance or memory is
   involved, and is the first thing that can fail the call after the checks
   on the caller (stack, call depth, the form of the action, who may send
   as whom). The failure is the node's, not the called service's: no caller
   can catch it and the transaction fails.
5. **The limit is read when the transaction starts.** A transaction that
   changes `maxServicesPerTransaction` is itself held to the value before
   it.

## What has its own count

Every execution starts a count at zero. Nothing is carried from one
execution to the next: two transactions in one block each have their own.

| Execution | Limit | Consensus |
|---|---|---|
| A transaction applied in a block, and its trial run before it (`execTrx`) | `maxServicesPerTransaction` | yes |
| The node's own transaction at the start of a block (`startBlock`, with the objective callbacks the transaction service runs in it) | 1024, a constant (`ConfigRow::servicesPerTransactionCeiling`) | yes |
| The verification of one proof (a claim's verify service) | the proof wasm configuration's `numExecutionMemories` | yes |
| A query, a callback to a node-local service (`onBlock`, `onTransaction`, `nextTransaction`, `preverify`), a run of the node's queue, a timer | the transaction wasm configuration's `numExecutionMemories` | no: the node's own bound |

The start-of-block transaction is exempt from the producers' number, not
measured against it: if it failed the block would, and no setting may be
able to stop the chain. Its constant is the largest value the producers'
number may have. The message for every limit other than the first row's is
`exceeded maximum number of running services`.

## Calls in another run mode

Inside a transaction a service may make a call in RPC mode or in callback
mode (`CallFlags::runModeRpc`, `runModeCallback`). The producer runs such a
call and records its result; a node that applies the block does not run an
RPC-mode call at all and ignores the outcome of a callback-mode call. What
happens inside such a call is therefore not objective, and:

- the name such a call is made to, and every name called inside it, is
  **not** counted towards the transaction's service count, and a name counted
  there is not thereby counted for the transaction (and the reverse);
- those names have a count of their own, per transaction, bounded by the
  transaction wasm configuration's `numExecutionMemories` so that they
  cannot exhaust a producer's memory. Reaching that bound fails the call on
  the producer, which then does not put the transaction in a block; a node
  applying a block never evaluates it as an outcome (it does not make the
  RPC-mode call, and swallows a callback-mode call's failure). It is never a
  consensus outcome.

## What an implementation must not let decide

The pool of memories a node gives service instances from is sized from
these limits when an execution starts (the limit of the execution plus the
bound of the other run modes), so a transaction within its limit never
reaches the pool. A slot of the pool is bookkeeping until a service runs in
it; a service's memory is reserved when the service is instantiated.

## Vectors

`vectors/service-count.json` holds call sequences with the limit, the
expected count and the call that fails. Both testers run it
(`packages/psibase_tests/test/test_service_count.cpp`, under the C++
`psitest` and under `psitest-rs`).
