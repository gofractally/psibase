# The life of a submitted transaction, kept by the node and told to its submitter

A design note. No code. For the owner, the Rust node session and whoever
changes RTransact. Read from head `bytemaster/head`; nothing was run. What I
could not establish is marked **NOT ESTABLISHED**.

The owner's words (12-09): "I thought traces were a debug only feature, not
something to be returned... when a client submits a transaction, the
provider should track its life time... 1. initial dry run stats / pass/fail /
fuel consumed. 2. what block is it in and the status of the block. 3. the
local node should track it for 2x the expiration time of the transaction,
then the web client should store it in dock's local storage."

Short names: `RT.hpp` = `include/services/system/RTransact.hpp`, `RT.cpp` =
`src/RTransact.cpp`, both under `packages/system/Transact`; `VS` =
`packages/system/VirtualServer/service/src`.

## What exists today

- **The reply.** `PushReply { level, outcome, id, head?, block?, trace?,
  error? }` (`RT.hpp:185-210`; `PUSH-LEVELS.md`, "Reply"). `events` is in the
  contract but not sent: "`events` waits for (5)" (`PUSH-LEVELS.md:236`).
- **What the node already keeps for a transaction, all node-local:**
  - who waits on which socket, the trial's packed trace and the head it ran
    on, until the signatures are checked (`TraceClientRow`, `RT.hpp:225-236`);
  - one that was applied: its id, block number and trace, in the write-only
    database (`TxSuccessRecord`, `RT.hpp:357-366`; opened `RT.cpp:894`);
  - one that failed: its id, expiration and trace, in the session database
    (`TxFailedRecord`, `RT.hpp:379-388`; opened `RT.cpp:895`).
  So a status record is a reshaping of rows that are there, not a new kind
  of thing. They hold TRACES today.
- **The charge.** The resource service emits one `Billed` record to the
  payer at the settlement of every transaction (`VS/billing.rs:210-213`,
  `VS/events.rs:60-72`): size, time and storage, each one's cost, the total
  and the fuel left. Time is charged before the settlement in the same run
  (`VS/lib.rs:79-89`), so the record includes it.
- **The browser** pushes at `block` and keeps only the block number
  (`packages/user/Supervisor/ui/src/supervisor.ts:90-100`, `:1116`). clpsi
  pushes at `block` and parses the whole reply
  (`rust/clpsi/src/node.rs:65-92`).

## (a) No trace in what a client gets

- `PushReply` loses `trace`. A failure is told as now, in words (`error`).
- A trace is returned only to a request that asks for it AND is allowed to:
  proposed, `?debug=trace` honoured only for a session the node's own
  configuration lists as an operator, or on a node started with tracing on.
  **NOT ESTABLISHED:** what marks an operator's session today; I found no
  such gate in `RT.cpp`.
- What reads the trace today and would have to change: clpsi's reply type
  (`rust/clpsi/src/node.rs:77-79`); **NOT ESTABLISHED** what else (the
  packages installer, tests, the legacy `transact` plugin).
- The rows above stop holding traces: they hold the status record of (b).
  The bound on a reply's trace (`PUSH-LEVELS.md:67-90`) goes with it.

## (b) The status record

One per submitted transaction, keyed by its id, kept by the node it was
pushed to.

```
TxStatus {
  id          the transaction id
  submitter   the account of the session that pushed it ("" for a push with no session)
  expiration  the transaction's own
  accepted    when this node accepted it
  trial       { outcome: passed | failed, error?, head: {number, id},
                size_bytes, cpu_ns, disk_bytes,          what the trial consumed
                cost, net_cost, cpu_cost, disk_cost }     at the trial's prices
  state       queued | in_block | failed | expired
  block       { number, id }?                             when in_block
  block_state published | irreversible | undone           undone: the block was replaced; the transaction is queued again
  applied     { size_bytes, cpu_ns, disk_bytes, cost, net_cost, cpu_cost, disk_cost, credit }?
  error       words, when failed
}
```

- **Which database.** Node-local (the service's subjective tables, where
  `TraceClientRow` is), not the write-only one: it is about one node's
  handling of one client's push, must survive a fork without being rolled
  back, and must not be something other nodes hold. It does not follow
  forks by itself; the service updates it when a block is undone
  (`block_state: undone`, `state: queued`), which it already notices for the
  held replies (`PUSH-LEVELS.md`, N1 and `lost`). **NOT ESTABLISHED:**
  whether the subjective database survives a node restart on both nodes;
  the session database does not.
- **Where the trial's figures come from.** The trial is a full run, so the
  resource service's settlement runs in it and emits the same `Billed`
  record. The transaction service needs it handed to the trial's callback.
  That is the node change already listed as (5) in `PUSH-LEVELS.md:217-220`
  ("the UI events of a run ... handed to `onSpecTrx` / `onTrx` beside the
  trace. A trial delivers nothing today").
- **Where the applied figures come from.** The same: the `Billed` UI event
  of the run in the block, handed to `onTrx`. Nothing new on chain: no row,
  no event, no call per transaction beyond what is emitted now. The
  alternatives, both worse: the transaction service calling the resource
  service for "what did this cost" (a call per transaction), or the resource
  service writing the figure somewhere (a row per transaction).
- **CANNOT AS STATED for some accounts.** An account that set
  `BILLING_QUIET` is sent no `Billed` event (`VS/events.rs:62-66`): its
  record has no figures unless the settlement's result reaches the
  transaction service another way. And the event goes to the PAYER
  (`VS/events.rs:68`): where the payer is not the submitter (a sponsor, a
  named reserve), the figures are the payer's; whether the submitter should
  see them is a decision.
- **NOT ESTABLISHED:** whether the time the node reports for a run is the
  same on every node (it is what `useCpuSys` is passed, `VS/lib.rs:823`).

## (c) How long it is kept

- **Proposed:** until `expiration + (expiration - accepted)`: the time it
  could still be included, and as long again. A transaction that expires in
  30 s is kept 60 s from acceptance; one given an hour, two hours. Capped
  (proposed: 24 h) so a far expiration cannot pin a row.
- **The bound.** Without traces a record is small: about 300 bytes with both
  sets of figures and an error of at most 200 characters (a proposal). A
  node accepting 1,000 transactions a second with 60 s kept: 60,000 rows,
  about 18 MB. The held-transaction totals the service already keeps
  (`HeldTotalsRecord`, `RT.hpp:292-298`) are where a hard limit per account
  and overall would sit. **NOT ESTABLISHED:** today's limits on those.
- Dropped by expiry, as the failed records are indexed now
  (`TxFailedRecord::ByExpiration`, `RT.hpp:385`).

## (d) Who reads it, and how it reaches the browser

- **The submitter only.** A lookup `GET /tx_status?id=<id>` on the transact
  host answers the record to a session whose account is `submitter`, and
  404 to anyone else, the same 404 as for an id it never saw. A push with no
  session has no reader.
- **A push to the browser as it changes.** The channel that exists is the
  event socket of the node service `x-events`
  (`packages/user/Supervisor/ui/src/host/events.ts:1-8`): a query of one
  service, then that service's events. **CANNOT AS STATED on it as it is:**
  what it carries are a service's UI events emitted in a run, and the status
  record changes outside any run of the transaction (queued, block
  published, irreversible, undone, expired). Either the transaction service
  is given a way to send its submitter a message on that socket (node work),
  or the client asks `tx_status` at the moments it cares about (after its
  held reply, and when a block it was in is replaced).
- **The reply can then be small:** `{ level, outcome, id, head? | block?,
  error? }`, plus the trial's figures at `speculative`. The waiting levels
  stay: the browser host and clpsi both rely on `block` to know that what
  they read next has the write (`supervisor.ts:1186-1200`,
  `rust/clpsi/src/node.rs:88-92`). `none` and `speculative` are for callers
  that will follow by status. **NOT ESTABLISHED:** who uses `final`.

## (e) The client

The supervisor under the dock copies each change into its own store: the
signing record of `packages/user/Home/SESSION-MODEL.md` Part C (on
`claude/session-model`), keyed by the id: trial figures, block, block state,
what was charged. Once the node has dropped its record, the dock's copy is
the only one. A browser that was closed while a transaction waited asks
`tx_status` for its unfinished ids when it next opens, within the time of
(c); after that the entry stays "outcome not known".

## (f) A dry run that is not submitted

- **The owner's point 1 does not cover it.** The trial at submission runs
  after the person approved and the key signed; an estimate shown BEFORE
  approval needs a run that is not queued.
- **Proposed:** `POST /push_transaction?wait_for=estimate`: the same trial,
  answered with the `trial` part of the record and the head, and nothing is
  queued and no status record kept.
- **Before signing.** "The signature checks are other runs"
  (`PUSH-LEVELS.md:93`), so an estimate runs the transaction without
  proofs. **NOT ESTABLISHED:** whether the trial run itself refuses a
  transaction whose claims have no proofs, and so whether the request
  carries the claims alone.
- **Who is billed.** The caller's session, as every request. A run that
  leaves nothing cannot take fuel on chain; it would count against the
  node's own allowance for that account. **NOT ESTABLISHED:** that allowance
  as it is today for queries, and whether a trial's subjective writes are
  discarded with its objective ones.
- **How good it is.** Fixed by the transaction: its size, though the signed
  one is larger by its proofs. By state at the time: storage. By the node
  and the moment: time. All three are priced at the spot price when consumed
  (`VS/lib.rs:76-77`). So it is an estimate of the order of the charge, to
  be shown as "about". **NOT ESTABLISHED:** a rule that a user is billed an
  upper estimate; I did not find one.
- **Node-local.** It puts nothing in a block.

## (g) What changes, and in what order

| Step | Where | Whose | Consensus |
|---|---|---|---|
| 1. The id reaches the dock: read `id` where `block` is read and pass it to the plugin and the record | `packages/user/Supervisor/ui/src/supervisor.ts:90-100`, `:1116`; `host/frame.ts:200-201` | browser host | no |
| 2. The run's UI events handed to `onSpecTrx` and `onTrx` (PUSH-LEVELS (5)) | both nodes | the Rust node session, and the C++ twin | **NOT ESTABLISHED**; I expect none: it changes what a node hands a node-local callback |
| 3. `TxStatus` in place of the three trace-holding rows; `tx_status`; the kept time | `RT.hpp`, `RT.cpp` | RTransact | none: node-local tables and HTTP |
| 4. `PushReply` without `trace`, with the trial's figures; the debug gate | `RT.hpp`, `RT.cpp`, `PUSH-LEVELS.md`; `rust/clpsi/src/node.rs`; whatever else reads `trace` | RTransact, clpsi | none |
| 5. The dock's record filled from the reply and `tx_status` | browser host, `packages/user/Home` | browser | no |
| 6. `wait_for=estimate` | `RT.cpp`, `PUSH-LEVELS.md`; the host and the dock's question | RTransact, browser | none |
| 7. A message to the submitter on the event socket when the status changes, if wanted | both nodes, `x-events` | node sessions | none |

`doc/consensus/paths.txt` has no line naming Transact; **NOT ESTABLISHED**
how it classes the transaction service's HTTP part. Nothing above changes a
block, a transaction's id or what a transaction is charged.

## Decisions wanted

1. What gates a trace (a).
2. Whether a submitter who is not the payer sees the payer's figures (b).
3. The kept time and its cap (c).
4. Status by asking, or pushed on the socket (d).
5. Whether an estimate before approval is wanted (f).
