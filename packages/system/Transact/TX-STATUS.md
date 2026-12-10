# The life of a submitted transaction, kept by the node and told to its submitter

A design note. No code. For the owner, the Rust node session and whoever
changes RTransact. Read from head `bytemaster/head`; nothing was run. What I
could not establish is marked **NOT ESTABLISHED**. Corrected on 12-09 from
the Rust node session's check against the node (read, not run): what it
established is marked **node side's fact**.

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
  error? }` (`RT.hpp:186-210`; `PUSH-LEVELS.md:27-45`). `events` is in the
  contract (`PUSH-LEVELS.md:45`) but not in the type and not sent: "`events`
  waits for (5)" (`PUSH-LEVELS.md:236`). **Node side's fact:** that "node
  change (5)" does not exist in the node.
- **What the node already keeps for a transaction:**
  - who waits on which socket, the trial's packed trace and the head it ran
    on, until the signatures are checked (`TraceClientRow`, `RT.hpp:225-238`),
    in the SESSION tables (`RT.hpp:510`);
  - one that failed: its id, expiration and trace (`TxFailedRecord`,
    `RT.hpp:379-390`), in the SESSION tables (`RT.hpp:516`);
  - one that was applied: its id, block number and trace (`TxSuccessRecord`,
    `RT.hpp:357-369`), in the WRITE-ONLY tables (`RT.hpp:522-524`).
  So a status record is a reshaping of rows that are there. They hold TRACES
  today.
- **The three kinds of table (node side's fact, Rust node):** Subjective
  survives a restart; Session is a map in the process, empty at every start;
  WriteOnly is on disk and follows forks. A service without privilege reads
  these only through `x-db` under its own account's prefix; there is no scan
  over HTTP.
- **What the push records of who pushed (node side's fact): nothing.** It
  stores `{socket, json, waitFor}` (`RT.hpp:214-223`); the user is kept only
  for a held transaction (`after=N`, `HeldTransactionRecord`,
  `RT.hpp:249-268`); `wait_for=none` records no client; a proxied request
  reaches `serveSys` with no user.
- **The callbacks the transaction service gets (node side's fact):**
  `onTrx(id, trace)`, `onBlock()` with no arguments, `onSpecTrx(id, trace)`,
  `onVerify(id, trace, token)`. There is NO undo, fork or irreversible
  callback: `lost` is sent by the node, and finality is worked out inside
  `onBlock`.
- **An admin gate exists (node side's fact):** `/jwt_key` and `/stats` ask
  `XAdmin.isAdmin` (`RT.cpp:2925`, `:2939`).
- **The charge.** The resource service emits one `Billed` record to the
  payer at the settlement of every transaction (`VS/billing.rs:210-213`,
  `VS/events.rs:60-72`): size, time and storage, each one's cost, the total
  and the fuel left. Time is charged before the settlement in the same run
  (`VS/lib.rs:79-89`), so the record includes it.
- **The time figure (node side's fact).** In a BLOCK it is the same on every
  node: only the producer measures (`getCpuTime`), the value is recorded in
  the block, and every other node uses the recorded value; so the pricing in
  `useCpuSys`, the settlement and `Billed` are objective once in a block. A
  TRIAL measures on the node that received it and will differ. The clock is
  the watchdog's elapsed wall time less pauses, not the process's CPU time.
- **A trial never has proofs (node side's fact).** It runs the transaction
  without them; the signatures are separate verify runs; a transaction is
  queued only after both. The only refusal before a trial is that there are
  as many proofs as claims.
- **The browser** pushes at `block` and keeps only the block number
  (`packages/user/Supervisor/ui/src/supervisor.ts:90-100`, `:1116`). clpsi
  pushes at `block` and parses the whole reply
  (`rust/clpsi/src/node.rs:65-92`).

## (a) No trace in what a client gets

- `PushReply` loses `trace`. A failure is told as now, in words (`error`).
- A trace is returned only to a request that asks for it (`?debug=trace`)
  AND passes the gate that exists: `XAdmin.isAdmin`, as `/jwt_key` and
  `/stats` do (`RT.cpp:2925`, `:2939`; node side's fact).
- What reads the trace today and would have to change: clpsi's reply type
  (`rust/clpsi/src/node.rs:77-79`); **NOT ESTABLISHED** what else (the
  packages installer, tests, the legacy `transact` plugin).
- **`events` is struck from PUSH-LEVELS.md (node side's view, 7)**: it was
  never built ("waits for (5)"), and the status record carries what it was
  for (the bill of the run). Not left as "waits".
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
                cost, net_cost, cpu_cost, disk_cost,      at the trial's prices
                index: [{ declared_gas, gas_used, ns }],  per index thread (node side's view, 1)
                events_used, events_cap,                  cannot-fail events against the per-transaction cap
                would_postpone }                          whether the producer would postpone it now
  state       queued | postponed | in_block | irreversible | failed | expired
  block       { number, id }?                             when in_block or irreversible: the number AND the id
  applied     [{ block: {number, id}, size_bytes, cpu_ns, disk_bytes, cost, net_cost, cpu_cost, disk_cost, credit }]
  error       words, when failed
}
```

**The states** (node side's view, 5: a small machine the node already has
the events for):

```
trial ──passed──▶ queued ──▶ in_block (number AND id) ──▶ irreversible
   │                 │  ▲            │
   └─failed          │  └── lost ────┘   the block was replaced: queued again if unexpired, else expired
                     ├──▶ postponed      the index budget (a state of the index branch); back to queued
                     ├──▶ failed         when applied, with the reason
                     └──▶ expired
```

**The charge is reported when applied, and AGAIN if the transaction is
applied in another block after a fork**: it can differ. `applied` is a list
for that reason; the last entry is the one that stands.

- **Which tables: SESSION. DECIDED by the owner (12-09):** "transaction
  records outside of a block need not survive a restart; they would
  typically be expired by then anyway." The record stays in the service's
  in-memory tables, where the two rows it replaces are today
  (`RT.hpp:510`, `:516`). Nothing moves to the subjective tables for
  durability. Not WriteOnly: that follows forks and is on disk for every
  node that applies the block. **Node side's view (4):** node-local, never
  where another service or a query can scan it (which the facts above say
  holds for these tables).
- **Across forks, with the callbacks there are.** No undo callback exists
  and none is asked for (the node side's recommendation): the record is
  keyed by id and holds the block's id AND number; the pass the service
  already makes in `onBlock` (where it works out finality) checks whether
  that block is still the one at its number, and corrects the record:
  `lost`, then queued again or expired. If a case turns up that this pass
  cannot see, the node side adds an undo notification. **NOT ESTABLISHED:**
  that every lost block is visible to that pass before the client asks.
- **Who pushed has to be stored at the push.** It is not today (above). The
  record stores the session's account then. **NOT ESTABLISHED, and looked
  for:** whether a browser's push arrives with a user. The browser's push is
  made by the transaction plugin through the host's request plugin, which
  attaches `Authorization: Bearer <token>` when its `get_auth_token` has one
  (`packages/user/Host/plugin/http/src/lib.rs:38-46`; the push,
  `packages/system/Transact/plugin/admin/src/helpers.rs:198-201`). Whether a
  token is held for that call, and whether the http service's handing-on
  leaves the transaction service a user for it, I did not establish. The
  status token (d) makes the record readable without one.
- **Node side's view (1): the trial's numbers mostly exist** on the node
  branch `claude/rs-index-v2`: outcome and error, the time of the chain
  part, each index thread's declared gas, gas used and time, the count of
  cannot-fail events against the per-transaction cap, and whether the
  producer would postpone it now. No consensus change. (Not read by me: that
  branch is the node session's.)
- **Where the figures come from (node side's fact).** The AMOUNTS are
  already in the trace handed to `onSpecTrx` and `onTrx`: the bytes
  (`useNetSys(user, bytes)`), the time (`useCpuSys(user, ns)`, the return of
  `getCpuTime`), the storage (`finishTx(storage, system)`). The transaction
  service reads them there; a client is never sent the trace. What is NOT
  there: the costs, the credit left and the disk-market figures. Those are
  the payer's `Billed` record of the run, and need a small node change: the
  run's events handed to `onSpecTrx` / `onTrx` beside the trace, which
  alters those two callbacks' signatures and lands on both sides together.
  The trial's index figures (thread, service, key, gas stated, gas used,
  time, failed) can come to `onSpecTrx` as a third argument. Nothing new on
  chain: no row, event or call per transaction beyond what is emitted now.
- **THE RULE FOR EVENTS (the owner, 12-09): "the only events that a user
  gets to see beside the trace are the ones where they are in the UI
  audience."** So:
  - the node hands `onSpecTrx` / `onTrx` only the run's UI events, each with
    its audience. Index, history and merkle events are not handed over at
    all;
  - the transaction service gives a reader only the events whose audience
    includes that reader: the rule `x-events` applies to a subscriber. A
    submitter sees nothing addressed to somebody else;
  - the transaction service needs no other kind of event for its own use:
    what it records of a run it reads from the trace (the amounts, above)
    and from the UI events (the payer's `Billed`). No objection.
- **CONSEQUENCE: when the payer is not the submitter, the submitter's status
  shows no charge.** `Billed` is addressed to the PAYER
  (`VS/events.rs:68`). The submitter's record then holds only what is its
  own: the outcome, the block and the state. The payer sees the figures
  (through its own subscription, as today; it has no status record unless it
  pushed). The amounts the service reads from the trace are the payer's bill
  too and are withheld from a submitter who is not the payer, by the same
  rule. This settles the decision that was open.
- **Accounts with no figures (node side's fact).** `BILLING_QUIET` drops the
  UI event only, so such a payer's status has the amounts and no costs (the
  history event, where the account keeps one, is not handed over: the rule
  above). There are no figures at all where billing or resource monitoring
  is off, and no time where authorization is not enforced.
- **A RULE (node side's view, 2): a trial's subjective writes are discarded,
  always, as its objective ones are. A service must not be able to tell from
  any state that a trial ran.** This holds for the trial at submission and
  for the not-queued one of (f).

## (c) How long it is kept

- **For each record:** until `expiration + (expiration - accepted)`: the
  time it could still be included, and as long again (the owner's "2x the
  expiration time"). A transaction that expires in 30 s is kept 60 s from
  acceptance.
- **And a hard cap (node side's view, 6):** a number of records per
  connection and a number in total; when either is reached the OLDEST is
  dropped. The client's copy in the dock is the durable one; the node's is a
  convenience for the time a transaction is in flight.
- **The size.** Without traces a record is about 300 bytes with one set of
  applied figures and an error of at most 200 characters (a proposal). At
  1,000 transactions a second kept 60 s: 60,000 records, about 18 MB. The
  caps bound it whatever the expirations are. Proposed: 256 per connection,
  200,000 in total; to be set by the node session.
- **A restart: the record does not survive one (decided, above).** After a
  restart the node answers "unknown" for an id it no longer holds. What is
  in a block can still be found in the chain: the applied record in the
  write-only tables is an index by id today (`TxSuccessRecord`,
  `RT.hpp:357-369`; it follows forks). **Proposed: keep it as that index,
  without the trace** (id and block number): then "in block N" can still be
  answered after a restart, to whoever holds the id and its token's session
  is gone, as a public fact (an id and its block are in the chain anyway),
  with no figures. The dock's own copy is the durable record of everything
  else.

## (d) Who reads it, and how it reaches the browser

- **The submitter only, and NOT by the id alone (node side's view, 4).** A
  transaction's id is public: it is in the block. So the reply to a push
  carries a random STATUS TOKEN, made by the node for that push, and the
  record is read with the id AND the token, or by the same authenticated
  session that pushed it. `GET /tx_status?id=<id>&token=<token>` on the
  transact host; anything else gets the same 404 as an id the node never
  saw. A push with no session is read by its token alone. The token is
  kept by the client beside the id (in the dock, in the signing record) and
  is worth nothing once the record is dropped.
- **A push to the browser as it changes.** The channel that exists is the
  event socket of the node service `x-events`
  (`packages/user/Supervisor/ui/src/host/events.ts:1-8`). What it carries
  today are a service's UI events emitted in a run; the status changes
  outside any run. **Node side's fact: sending on that socket outside a
  transaction is not node work.** `socketSend` needs subjective mode and a
  service that is privileged AND local; the transaction service is
  privileged but not local; `x-events` knows each socket's user. What is
  missing is an action on `x-events` and a message type: the SERVICE side's
  to write. Until then the client asks `tx_status` at the moments it cares
  about (after its held reply; when it opens again).
- **The reply can then be small:** `{ level, outcome, id, token, head? |
  block?, error? }`, plus the trial's figures at `speculative`. The waiting levels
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
  queued and no status record kept. (`PUSH-LEVELS.md:93`: "The signature
  checks are other runs".)
- **Before signing (node side's fact).** A trial never has proofs, so an
  estimate is the same run. The request must still carry as many proofs as
  claims to pass the one check before a trial; the service's estimate route
  would take the transaction with its claims and waive that check, or take
  empty proofs. On the node the not-queued trial is a flag on the run queue;
  the service decides who may ask.
- **Who is billed: nobody on chain, so the node limits it (node side's
  view, 3). THIS IS THE ABUSE SURFACE, decided here:** a trial that is not
  queued takes nothing from any account, so it is free time on the node. It
  is held to the node's own subjective limit: the per-sender and
  per-connection CPU allowance that speculative runs have today, counted
  whether or not the trial is queued. An UNSIGNED trial cannot be attributed
  by a signature, so it is limited by the connection and by the credential
  it came with (the session), NOT by the account it names: anybody can name
  any account in an unsigned transaction. A request with no session gets the
  connection's allowance alone, or is refused: to be set by the node
  session. Its subjective writes are discarded (the rule in (b)).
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
| 2. The run's events handed to `onSpecTrx` / `onTrx` beside the trace (their signatures change), and the trial's index figures as a third argument to `onSpecTrx` | both nodes and `RT.cpp`, together | the Rust node session and the C++ twin; RTransact | none (node side's view, 1) |
| 2a. The record across forks, by the pass `onBlock` already makes; no new callback | `RT.cpp` | RTransact | none |
| 3. `TxStatus` in place of the three trace-holding rows; `tx_status`; the kept time | `RT.hpp`, `RT.cpp` | RTransact | none: node-local tables and HTTP |
| 4. `PushReply` without `trace` and without `events` (struck), with the status token and the trial's figures; the debug gate | `RT.hpp`, `RT.cpp`, `PUSH-LEVELS.md`; `rust/clpsi/src/node.rs`; whatever else reads `trace` | RTransact, clpsi | none |
| 5. The dock's record filled from the reply and `tx_status` | browser host, `packages/user/Home` | browser | no |
| 6. The not-queued trial: a flag on the node's run queue, `wait_for=estimate` on the service (which decides who may ask), and the node's limit for it | both nodes; `RT.cpp`, `PUSH-LEVELS.md`; the host and the dock's question | node sessions, RTransact, browser | none |
| 7. A message to the submitter on the event socket when the status changes, if wanted: an action on `x-events` and a message type | the `x-events` service, `RT.cpp`, the browser host | the service side (not node work: node side's fact) | none |

`doc/consensus/paths.txt` has no line naming Transact; **NOT ESTABLISHED**
how it classes the transaction service's HTTP part. Nothing above changes a
block, a transaction's id or what a transaction is charged.

## Decisions wanted

1. (Settled: a trace is gated by `XAdmin.isAdmin`. Decided: the record is in
   the Session tables and does not survive a restart.) Whether the applied
   record stays as an id index without its trace (c).
3. The caps per connection and in total (c).
4. Status by asking, or pushed on the socket (d).
5. Whether an estimate before approval is wanted (f).
6. An estimate with no session: the connection's allowance, or refused (f).
