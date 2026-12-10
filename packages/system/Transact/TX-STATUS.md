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

**Phases.** PHASE 1, defined by the owner, is in section (f2): the gas in
the claim, recorded and priced like CPU. Everything else here is a later
phase; the first later step that stands alone is the id reaching the dock
(section (g), step 1).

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

## (f) The estimate before approval: a trial of a transaction that cannot be included

**The owner (12-09):** "there is a bit in the transaction that will prevent
it from being accidentally included." That is `do_not_broadcast` in the
transaction's tapos flags (bit 0): the node refuses to commit a transaction
that carries it, and login already requires it (`RT.cpp:2843`). (Relayed by
the node session; the node's refusal was not read by me.)

- **The owner's point 1 does not cover an estimate.** The trial at
  submission runs after the person approved and the key signed; an estimate
  shown BEFORE approval needs a run that is not queued.
- **The form.** The client builds the transaction WITH that bit set,
  unsigned, and pushes it. The transaction service sees the bit, runs the
  same trial, answers with the `trial` part of the record and the head, and
  never queues it and keeps no status record. Even a mistake in the service
  cannot put it in a block: the node refuses the bit. This replaces the
  `wait_for=estimate` of the first draft; nothing in the code argues for a
  separate level.
- **Unsigned.** A trial never has proofs (node side's fact, above). The one
  check before a trial is that there are as many proofs as claims: for a
  transaction with the bit the service takes empty proofs or waives the
  check. On the node the not-queued trial is a flag on the run queue.
- **Two transactions, two ids.** The estimate and the real transaction (built
  again without the bit, then signed) differ in the bit, so their ids
  differ. Nothing ties them on the node; the dock keeps the estimate with
  the question it was shown in, and the real one's id in the signing record.
- **What the dock shows from it**, in its first-write question (and later,
  where the owner wants, before any transaction): "About 0.0042 PSI of fuel"
  at the trial's prices, from the payer's `Billed` record of the trial, and
  if the trial failed, that it would fail and why, before the person is
  asked to approve. With the caveats that make it "about":
  - time is measured on that node at that moment; the producer's figure, the
    one that is billed, will differ;
  - storage depends on state, which can change before inclusion;
  - prices are the spot prices when consumed (`VS/lib.rs:76-77`);
  - the signed transaction is larger by its proofs, and the checking of its
    claims is charged too (the next section), which an unsigned trial does
    not run.
  **NOT ESTABLISHED:** a rule that a user is billed an upper estimate; I did
  not find one.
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
- **The events rule holds for it too:** the answer carries the payer's
  `Billed` only to a session that is the payer's.
- **Node-local.** It puts nothing in a block.

## (f2) The time spent checking claims, charged in a category of its own

### PHASE 1 (the owner, 12-09): the gas in the claim, recorded, priced like CPU

**His words:** "ok, so the first phase of this is to track the gas in the
claim, record it in the vserver, and set parallel difficulty adjustment like
CPU runtime, with a consensus producer config stating the target gas rate
per block". Everything else in this note is a LATER phase (listed at the
end of this section). `VS` = `packages/system/VirtualServer/service/src`.

**How CPU is priced on head** (what "like CPU" means):

- A row for each rate-limited resource (`RateLimitPricing`,
  `VS/tables.rs:196-230`): the use in the current block, an average, the
  number of blocks averaged, a doubling time, a halving time, a billable
  unit.
- Each block (`new_block`, `VS/tables/rate_limit_pricing.rs:182-195`): the
  average is updated as an exponential moving average over
  `num_blocks_to_average` blocks (`:66-96`), expressed in parts per million
  of the resource's CAPACITY, and fed to a controller in the `DiffAdjust`
  service, which holds the price. Above the "congested" share the price
  rises (doubling in `doubling_time_sec`); below the "idle" share it falls
  (halving in `halving_time_sec`) (`:201-231`).
- CPU's capacity is not a row of its own: it is derived, one second less the
  system's own time per block, divided by the replay factor
  (`VS/tables/network_specs.rs:33-43`; the variables,
  `VS/tables.rs:105-130`).
- A use is charged at the current price (`consume`, `:164-180`;
  `useCpuSys`, `VS/lib.rs:823-831`). A block that has reached capacity is
  "full" (`is_full`, `:242-243`).
- Who sets the parameters: the service's own account, by actions
  (`cpu_thresholds`, `cpu_rates`, `cpu_blocks_avg`, `cpu_min_unit`,
  `VS/lib.rs:642-680`; `set_network_variables`, `:411`), each of which
  requires `get_sender() == get_service()`.

**WHERE THE OWNER'S WORDS DO NOT FIT THE CODE AS IT IS, two points:**

1. *"The target gas rate per block."* CPU has no single target: it has a
   CAPACITY and two shares of it (idle and congested, in parts per million)
   between which the price holds. For claims the same shape needs a capacity
   in gas per block and the two shares. "The target" is then the congested
   share of the capacity (or the capacity itself, with the default shares):
   to be said which.
2. *"A consensus producer config."* CPU's parameters are not set by
   producers as such: they are set by whoever controls the resource
   service's own account. They are consensus state (rows of a service), but
   there is no producers' configuration row for them today. **AGREED with
   the node side:** the target is a row producers set IN THE RESOURCE
   SERVICE, beside CPU's; nothing native for it, because the price is
   computed by the service, in state. **NOT ESTABLISHED:** who controls
   that service's account on a running network, that is, by what producers
   set a row there.

**What each party builds:**

| Party | Builds |
|---|---|
| THE NODE (the Rust node session, and the C++ twin). A transaction format change, with or after `claude/rs-index-v2` | A claim carries its stated gas. Verification runs on the metered engine with the stated gas as the limit: running out is the claim failing, the same on every node. NOTHING extra is recorded in the block: billing is on STATED gas, which is in the claims (see the question below). No new native call |
| TRANSACT | Sums the stated gas of the transaction's claims itself and makes one call to the resource service with the total, `useClaimSys(user, gas)`, after `useCpuSys` and before `finishTx` (`VS/lib.rs:79-89`) |
| THE RESOURCE SERVICE | Claim gas as a rate-limited resource beside size and CPU: a third `ResourceType` (`VS/resource_type.rs:4-7`) with its own `RateLimitPricing` row and `DiffAdjust` controller, so its own price, moving by the SAME rule with its OWN parameters; its capacity in gas per block as a variable beside CPU's (`NetworkVariables`, `VS/tables.rs:105-130`); the actions that set them (`claim_thresholds`, `claim_rates`, `claim_blocks_avg`, `claim_min_unit`, as CPU's); `claim_units` and `claim_cost` in the `Billed` record, counted in `cost` (`VS/events.rs:27-56`); taken from the same fuel; shown on the Resources page beside the others; "full" by the same test |
| CLIENTS | State the gas WITHOUT the browser meter: the measured constant for each kind of key on the vault's signing path; the relay's plugin computing its proof's figure, with headroom. The host's attach calls and `Evidence` gain the figure (`rust/psibase_client_plugin/src/host.rs:91`, `:575`, `:723`), and the broker, both hosts and the signing check carry it |

**DECIDED by the owner (12-09): "roger that, use the non-linear scale". The
16-bit code `gas16` (a 5-bit exponent and an 11-bit mantissa, decoded as
below, rounded up) is the form for BOTH the claim's stated gas and the
recorded CPU nanoseconds.**

- **The alternative not taken:** a linear scale of one second in 65,536
  steps. Its 15 µs steps overbill small transactions: one of 60 µs by up to
  27%.
- **The saving for a transaction with one signature, against today:** the
  CPU entry goes from 8 bytes to 2 (6 saved); the claim gains 2 bytes it
  does not have today; so about 4 bytes saved against today, and 12 against
  a plain 64-bit gas field. Exact fractions when the node side has measured
  a real block.

- **Where it is used: only in the Claim**, the one place a stated gas is
  signed and stored for each transaction. Every counter, limit, sum and
  price stays 64 bits. Index gas stays 64 bits (it is an argument of a host
  call, not carried per event in a transaction or a block).
- **The code `c`:** `e = c >> 11` (5 bits), `m = c & 0x7FF` (11 bits).

      decode(c) = m                        when e == 0
                = (0x800 | m) << (e - 1)   otherwise

  0 to 4,095 are exact; above that, 12 significant bits. The largest value
  is `4095 << 30` = 4,396,972,769,280.
- **`encode_up(g)`** = the smallest `c` with `decode(c) >= g`. A figure above
  the largest value cannot be stated. Rounding up overstates by less than
  `g / 2048` (under 0.05%).
- **ONLY `decode` IS CONSENSUS.** The node bills and limits on
  `decode(code)`. `encode_up` is a client's convenience: a client that
  rounds up further merely overpays, so a client's bug cannot make nodes
  disagree.
- **One way to write each amount.** Every 16-bit value is valid and
  distinct, and `decode` is strictly increasing. Code 0 is gas 0: valid, and
  it fails any claim whose check does work.
- **Sums and caps are over the decoded 64-bit values.**
- **A vector file for `decode`** (every exponent's boundaries, both ends)
  sits beside the engine's gas vectors.
- **Headroom:** about a million signature checks in one claim, at the low
  millions of gas a signature is expected to cost (the node side's
  measurement will confirm).
- **The format.** A Claim is not of fixed size (it carries its data); the
  gain is 2 bytes in its fixed part where 8 would be. The new form is the
  ONLY form accepted from the block where it lands: no path for the old
  one. It changes the id of every signed transaction, so EVERY BUILDER OF A
  CLAIM changes in the same push. On the client and library side, found by
  a search for what builds or reads a transaction's claims (read, not
  exhaustively):

  | What | Where |
  |---|---|
  | The Claim itself, Rust and C++ | `rust/psibase/src/block.rs:100`; `libraries/psibase/common/include/psibase/block.hpp:65` |
  | The Rust library's transaction builder, boot and command line | `rust/psibase/src/transaction_builder.rs`, `boot.rs`, `main.rs` |
  | The library's mirrors of the auth and other services that make or check claims | `rust/psibase/src/services/` (`auth_sig`, `auth_any`, `auth_delegate`, `auth_dyn`, `auth_none`, `auth_recover`, `credentials`, `producers`, `transact`) |
  | The testers | `rust/psibase/src/tester.rs`; `libraries/psibase/tester/src/tester.cpp`; `programs/psitest/main.cpp` |
  | The transaction plugin (where the key's claim is put on a transaction in the browser) | `packages/system/Transact/plugin/transact/src/lib.rs`, `plugin/admin/src/helpers.rs`, `plugin/shared/open_tx_table.rs` |
  | The plugin library's attach call and `Evidence`; the broker | `rust/psibase_client_plugin/src/host.rs:91`, `:575`, `:723`; `rust/psibase_broker` |
  | The browser host's packing and its check of the claims | `packages/user/Supervisor/ui/src/host/transaction.ts:32`, `host/consent.ts` |
  | The sign-in pages' own transactions | `packages/user/Supervisor/ui/src/sign-in/owner-tx.ts` |
  | The vault's signing path and its sign-up | `packages/user/Vault/ui/src/passkey/signup.ts`, and where the key's claim is made (**NOT ESTABLISHED** which file) |
  | The terminal client | `rust/clpsi/src/driver.rs`, `node.rs` |

  Also every plugin that attaches a claim of its own (the relay's), and the
  services' own C++ and Rust sources that read `claims`, which are the node
  session's and the services' builders' to list.

**DECIDED with the above (the owner asked "could we do the same thing with
CPU measurements?"; facts from the node session, not read by me unless a
file is named): the producer's measured time is recorded as the same 16-bit
code.** `getCpuTime` returns the 2-byte code; `Transact` bills
`decode(code)`.

- **What is recorded today (node side's fact).** A block carries, for each
  transaction, a list of byte strings: one for each mode-changing call the
  transaction made, each the raw return value as the producer got it
  (`Block.subjectiveData`). In the path of an ordinary transaction the only
  such call is `Transact`'s reading of the time, so one entry: the packed
  nanoseconds, 8 bytes. With framing (INFERRED by the node side from the
  list's form, not read off a block: 4 bytes for the transaction's slot and
  4 for the entry) about 16 bytes a transaction. The entry's bytes are
  defined by the SERVICE; the node records and replays them as opaque.
- **Where that reading is on this head:**
  `packages/system/Transact/src/Transact.cpp:1346` (`cpuLimit.getCpuTime()`),
  passed at once to `useCpuSys` (`:1347`). The call is the `CpuLimit`
  service's (`packages/system/CpuLimit/src/CpuLimit.cpp:13-18`).
- **The change.** `getCpuTime` returns the 2-byte `gas16` code of the
  nanoseconds, rounded up, and `Transact` bills `decode(code)`. The
  producer's `Transact` receives the same bytes that are recorded and that
  every other node reads, so producer and validators bill the same value by
  construction. A change to services only: no node format change, though it
  changes what blocks contain. It saves 6 of about 16 bytes a transaction.
  The unit stays nanoseconds; the largest value is about 73 minutes. The
  figure is the node's watchdog time (elapsed less pauses; node side's
  fact), whose own noise is far above the 0.05% of rounding.
- **Where the decode is applied: ONE place,** in `Transact`, on the value
  just returned (`Transact.cpp:1346`), so that everything after it has
  64-bit nanoseconds as today: `useCpuSys(user, amount_ns)`
  (`VS/lib.rs:823-831`), the pricing's `consume`
  (`VS/tables/rate_limit_pricing.rs:164-180`), the payer's balance for the
  transaction (`VS/tx_cache/balance_cache.rs:277`) and `cpu_ns` in `Billed`
  (`VS/events.rs:32`). None of those changes.
- **MEASURED by the node session** (packed with the SDK's types on head
  `7392dbdef`, not a captured live block). An ordinary one-signature
  transfer (one `tokens.credit` action with 28 bytes of arguments, one
  `verify-k1` claim with an 88-byte uncompressed key, one 64-byte proof):
  the transaction is 199 bytes (action 64, claim 108, tapos and list
  framing 27). In the block: 283 with no recorded entry, 300 with one
  8-byte entry, 294 with one 2-byte entry. So ONE entry costs 17 today (8
  of value and 9 of framing) and 11 with the code: 6 saved, 2.0% of a
  transfer; net of the claim gaining 2, 4 bytes, 1.3%. EVERY recorded entry
  costs 4 bytes even when its value is empty. The proof (68) and the key
  claim (108) are 59% of the transaction; a compressed key would save 32.
- **The clock (node side's fact; no contradiction):** `CpuLimit`'s wasm runs
  on the Rust node too; its clock call is answered by the node with the
  transaction's billable time, which is watchdog elapsed time less pauses.
- **WHICH CALLS RECORD AN ENTRY IN AN ORDINARY BILLED TRANSFER** (read from
  the code on this head; every call to the `CpuLimit` service is listed).
  `Transact` calls it in the recorded mode (`Transact.cpp:1255`), and the
  resource service by `CpuLimit::rpc()`:

  | Call | Where | When it runs | Value |
  |---|---|---|---|
  | `setCpuLimit` | `VS/lib.rs:1077`, in `setBillableAcc` | EVERY transaction, first (also with billing off: it is called with no limit) | empty |
  | `getCpuTime` | `Transact.cpp:1346` | every transaction for which authorization is enforced | 8 bytes |
  | `setCpuLimit` | `VS/lib.rs:460`, in `refresh_res` | only in a transaction that calls that action (a refill of fuel) | empty |
  | `setCpuLimit` | `VS/lib.rs:535`, in `bill_to_sub` | only in a transaction that calls that action, and only if its sender is the payer | empty |
  | `getCpuTime` | `VS/lib.rs:538`, in `bill_to_sub` | every call of that action; the figure goes only to the console (`:539`) | 8 bytes |
  | `setCpuLimit` | `VS/lib.rs:994`, in `refresh_cpu_limit` | only from `del_res_sub` (`:488`), when a reserve is closed | empty |

  `bill_to_sub` runs only when a transaction includes it: the sender asks
  for one of its named reserves to be billed. It is not part of an ordinary
  transfer. I found no other call to the service.
- **So, by the node side's figures for an entry** (9 bytes of framing with
  the first, 4 with each further one, plus the value):

  | Recorded entries of one transaction | Today | With the code | With the unneeded entry gone |
  |---|---|---|---|
  | An ordinary billed transfer: `setCpuLimit` (empty), `getCpuTime` | 2 entries, 21 bytes | 15 | 15 |
  | The same, billed to a reserve (`bill_to_sub`): two more entries | 4 entries, 37 bytes | 25 | 3 entries, 19 |
  | Each `refresh_res` in a transaction | +4 | +4 | +4 |

  **This differs from the node side's "17 today"**, which counted one entry:
  if the `setCpuLimit` of `setBillableAcc` is recorded as the node side says
  `bill_to_sub`'s is, an ordinary transfer has two. To be confirmed on a
  captured block.
- **PROPOSED, in the same service-only change: drop `bill_to_sub`'s
  `getCpuTime`** (`VS/lib.rs:538-539`). It costs 12 bytes of block today (6
  with the code) for a line on the console.
- **Whether each `setCpuLimit` must be a recorded call.** Each one sets the
  time the producer will let the transaction run, from what its payer can
  pay: at the start (`:1077`), when the payer becomes a reserve (`:535`),
  after a refill (`:460`), after a reserve is closed (`:994`). None can
  simply be removed: without it a payer with no credit runs to the node's
  own limit, or a refilled one is cut off at the old limit. They return
  nothing, and a node that replays does not need the limit at all (it reads
  the recorded time). What they cost is the 4 bytes every recorded entry
  costs. Recording nothing for them is not something the service can do by
  itself: either the node does not record a call that returns nothing (a
  node format change), or the limit is set by a native call that is not
  recorded (a node change too). One thing the service could do alone, **NOT
  ESTABLISHED as safe:** skip the call in `setBillableAcc` when billing is
  off, where it passes "no limit"; that is only sound if a transaction
  starts with no limit, which I did not read.
- **AN OPTION, NOT PROPOSED: removing the framing** (one fixed 2-byte slot
  for each transaction in place of a list of byte strings). It saves up to
  8 bytes more, but it is a node format change and removes the generality
  that any service may record a subjective result. Only with the Claim
  change, and only if the owner wants it.

**A QUESTION FOR THE OWNER: is USED gas recorded?** Billing needs only the
stated gas, which every node reads from the claims; so by itself phase 1
records nothing new in a block. The owner's rule was "even if we use
objective gas, we should record the gas so that replay doesn't have to track
it". Applied here that would mean recording what each check USED, which
nothing bills. Recorded: a replay need not meter the checks (it must still
know none ran out). Not recorded: the block is smaller and a replay meters
again. The node side asks which.

**PROPOSAL 1, for the owner (the node side's): A HARD CAP, native.** The
price reacts only after a block; it does not bound what ONE block makes
every validating node verify. Claim gas is objective, so it can be bounded
exactly:
- for a claim, its stated gas is itself the limit;
- for a transaction and for a block, the sum of stated claim gas is at most
  a maximum. A block over it is refused by every node; the producer
  postpones a transaction that does not fit, as it does for index events;
- the two maxima are in a native row read at the start of a block (as the
  index configuration row is), set through `Transact` by producers, with a
  default that is a multiple of the target, so that the price has room to
  act before the cap does.
If the owner wants the price only, the node enforces nothing beyond each
claim's own limit.

**PROPOSAL 2, for the owner (the node side's): PAYABLE BEFORE VERIFYING.**
The order of work in the transaction service when a transaction is pushed,
as a subjective gate (only the block's application can charge):
1. the cheap checks: shape, as many proofs as claims, expiration, tapos,
   each claim's stated gas within the per-transaction maximum;
2. a read of the payer's standing in the resource service against stated gas
   times the current price: one query-mode call, node-local, no proofs;
3. only then the verify runs and the trial, side by side as today.
A payer that cannot afford its own stated claims is refused before anything
is verified. "Verified, and then the trial fails" stays charged to nothing
and is covered by the node's limit for the session.

**MEASURED by the node session, and the constants it proposes** (100,000
random valid signatures for each kind of key, plus a constructed worst case;
the engine's count; the verify wasms of head `f4a4c38c04`; its harness is on
its own branch; not run or read by me):

| Verify service | PROPOSED constant | Its `gas16` code (decodes to) | Random signatures, uncompressed key: min / median / max | Compressed key: min / median / max | Worst valid found |
|---|---|---|---|---|---|
| `verify-k1` | 750,000 | 19314, `0x4B72` (750,080) | 541,256 / 575,193 / 600,925 | 608,476 / 638,387 / 664,055 | 687,406 |
| `verify-r1` | 3,600,000 | 23996, `0x5DBC` (3,600,384) | 2,861,078 / 3,015,326 / 3,095,399 | 3,052,508 / 3,212,306 / 3,288,231 | 3,340,036 |
| `verify-br1` | 9,300,000 | 26847, `0x68DF` (9,302,016) | about 6,603,860 | about 9,241,400 to 9,242,410 | (constant-time code) |

- **`k1` and `r1` are NOT constant:** their multiplication and inverse take
  variable time. A maximum over 100 samples lands near the 99th percentile,
  about 5% (`k1`) and 2.5% (`r1`) below what a CHOSEN valid signature
  reaches. The constants are a loose analytic bound above the worst found.
  This answers the earlier open point: an observed maximum is not enough; a
  bound is used.
- **A compressed key costs MORE gas** in every service (about +63,000,
  +197,000, and +2,600,000 for `br1`), to be set against the 32 bytes it
  saves.
- **The constant belongs to a service AND its code** (hashes: VerifyK1
  `f807c738…`, VerifyR1 `e2bbee39…`, VerifyBr1 `b9c51d82…`): a rebuild needs
  measuring again.
- **A FAILED verification is not cheap for the node.** An invalid signature
  (wrong key, wrong hash, a corrupted r or s) costs the FULL amount; only a
  malformed input is cheap (10,000 to 25,000). This is the work the node's
  per-session limit has to cover (the gap, and proposal 2 below): a sender
  of bad signatures makes the node do a whole check each time and is
  charged nothing on chain.
- **Host charges. PROPOSED by the node side:** outside an index thread the
  node charges nothing beyond operators today, so the figures above are
  operators only. Under the index rule a check would cost about 1,450 more
  (inside the headroom). The proposal: verify mode uses the same host-charge
  constants as index services, so that there is ONE gas rule.
- **Wall time** (a loaded machine, the median, with the instance's
  creation): `k1` 23 µs, `r1` about 120 µs, `br1` about 225 µs: about 0.025
  to 0.04 ns for each unit of gas.
- **A relay proof** is roughly n checks of `k1` plus its own parsing
  (`verify-rly` calls `verify-k1` once for each signature). For 13
  producers: between 9 signatures (two thirds and one) and all 13, so
  6,750,000 to 9,750,000 of gas for the signatures at the constant, before
  parsing; code 26957, `0x694D` (9,752,576) covers 13 at the constant with
  nothing for parsing. The plugin states the real count times the constant
  plus its parsing, with headroom. `verify-rly` itself is NOT measured.
- **Not measured:** `verify-bls`, `verify-rly`.

**The default capacity: DECIDED by the owner (12-09): 1,000,000,000 of gas a
block.** His words: "1 billion gas per block is a better round number and
lets us get over 1k tps". What that is, at the proposed constants:

| In a block | How many |
|---|---|
| `verify-k1` checks (750,000 each) | about 1,333 |
| `verify-r1` checks (3,600,000 each) | about 277 |
| `verify-br1` checks (9,300,000 each) | about 107 |
| 13-producer relay proofs, signatures only | about 102 with all 13 signatures (9,750,000 each), about 148 with 9 (6,750,000 each); fewer once the proof's own parsing is counted (not measured) |

All `k1`, it is about 31 ms of one core at the measured median, off the main
thread. The capacity is a 64-bit figure in a row and needs no code. Shares,
averaging and doubling and halving times: CPU's own defaults, until there is
use to judge by. If proposal 1 is taken, the hard cap is a multiple of this.

**The order of landing.** The format change, the node's metered
verification, `Transact`'s call and the resource service's new resource land
TOGETHER: nodes that disagree on whether a claim can run out, or on whether
claim gas is billed, fork. The native cap row, if proposal 1 is taken, lands
with them. Before them, in
any order and harmless alone: the measured constants; the client's attach
calls taking a figure (ignored by a node that does not read it yet: **NOT
ESTABLISHED** whether an older node accepts a claim with the extra field, so
the client change may have to land with the rest too). After them: the
Resources page's figures.

**The tests that would show it:**

- a claim that states less gas than its check uses FAILS, the transaction
  is not included, and nothing is billed;
- a claim that states more than its check uses passes and is billed the
  STATED figure: `claim_units` in `Billed` equals what was stated, not what
  was used;
- every node agrees on which claims run out: the same block is valid or
  refused everywhere (and, if used gas is recorded, a replay reads it and
  meters nothing);
- if proposal 1 is taken: a block whose stated claim gas is over the maximum
  is refused by every node, and the producer postpones the transaction that
  would not fit;
- if proposal 2 is taken: a payer that cannot afford its stated claims is
  refused before any verify run is posted;
- with blocks held above the congested share of the capacity, the claim
  price rises from block to block at the doubling time; below the idle
  share it falls; CPU's price does not move with it;
- a transaction with no claim is billed no claim gas and its `Billed`
  record is otherwise unchanged;
- one call for a transaction with several claims: the total, once.

**NOT in phase 1** (later phases, as written elsewhere in this note): the
browser instrumenter and the exact figure in the question; the status
record, its token and the lookup ((b) to (e)); the estimate that is not
queued ((f)); the dock's two-part question; signing again to find a cheaper
signature.


**The owner (12-09):** "we need to include the CPU (subjective) time of the
proof/claim validation; even the producer needs to log the time it spent
validating it and add that to the total CPU time of the transaction. That
said the claim validation could be objective gas, they run off of the main
thread and don't access the database." And: "As a general rule even if we
use objective gas, we should record the gas so that replay doesn't have to
track it... the vserver resource billing should have a separate category for
claim validation charges from general CPU. That way we can rate limit it
and/or make it cheaper than actual CPU to encourage people to put more work
in claims than in main thread validation."

Today the signature checks are separate runs, and nothing charges for them
(the billing points are `VS/lib.rs:79-89`: none is for claims). The design:

- **One total for a transaction**, in units the node records in the block
  (time the producer measured, or gas; recorded either way, so that replay
  reads the figure and does not measure or count again). A block format and
  consensus change on the node side, riding with or after
  `claude/rs-index-v2`: the node session's.
- **Billed by `Transact` in ONE call to the resource service**, in a
  category of its own beside size and time. Its place in the sequence
  (`VS/lib.rs:79-89`): after `useCpuSys` (step 4) and before `finishTx`
  (step 5), so that it is settled with the rest:

  ```
  1. setBillableAcc      who pays; the payer's limits are set
  2. useNetSys           size
  3. (the actions run)
  4. useCpuSys           the time the transaction ran
  4a. useClaimSys(user, units)     NEW: the checking of its claims, one total
  5. finishTx            the settlement, which sends the payer its one record
  ```

- **What the resource service needs:**
  - a price and a capacity for the new category, as size and time have
    (the rate-limited pricing `useCpuSys` uses, `VS/lib.rs:823-831`), set
    apart so that it can be made cheaper than time and limited by itself;
  - its place in `Billed`: one more pair of fields, `claim_units` and
    `claim_cost`, counted in `cost`. The same record, the same UI event and
    history event: no extra row, event or call per transaction
    (`VS/events.rs:27-56`, `rust/psibase/src/services/virtual_server.rs:1010`);
  - the Resources page's figures: the category's price and use beside the
    others (`packages/system/VirtualServer/ui`).
- **Who pays: the payer of the transaction.** A proof a relay checks is such
  a claim, so whoever carries a message across pays for the checking of its
  proof.
- **For the status record:** the per-claim figures (which verify service,
  how many units) come to the transaction service with `onVerify` or the
  trial's third argument, node-local, for the record's `trial` part and for
  a rate limit. They are the transaction's own, not an event.
- **THE GAP: checking done for a transaction whose trial then fails is
  charged to nothing.** No transaction is applied, so no payer is billed.
  The order (trial first, then the verify runs, queued only after both)
  already spends the cheap run before the costly ones; what remains (a
  transaction that passes its trial and fails a signature, or is never
  included) is held to the node's own subjective limit for the sender and
  the connection, as the unqueued trial is.
- **NOT ESTABLISHED:** how the producer's figure for claims is kept apart
  from the time it records for the run today.

### DECIDED (the owner, 12-09): a claim carries its own gas

**His words:** "The truth is the claims gas prices can be checked in the
browser if we go with objective; the node only has to estimate the runtime
of the actual actions." And: "So the user can build the gas of the claim
charge into the claim, and if their assertion is false then the claim
fails."

- **The rule.** Checking claims is charged in objective gas. Every claim
  STATES its gas.
  - Stated too low: the check runs out and the claim fails. The transaction
    cannot be included and nothing is charged on chain; the work done is
    held to the node's own per-session limit (the gap, above).
  - Stated too high: it passes and is billed the stated figure IN FULL.
  - The node records the total in the block, so replay reads it.
- **Before signing** the browser knows the claim part of the charge: it is
  the figures in the claims times the price. The estimate of (f) (the
  `do_not_broadcast` trial, which has no proofs) estimates only the ACTIONS.
- **It is a transaction format change:** the claim gains a gas field. With
  or after `claude/rs-index-v2`; the node session's. `useClaimSys` is then
  called with the sum of the stated figures.
- (A stated gas per verify service, the other form considered, is not
  taken.)

**What it means on the client side:**

1. **Every plugin that attaches a claim states its gas.** The host's two
   attach calls gain the figure: `Transaction::evidence(verify_service,
   claim, proof)` and `SharedTransaction`'s proving call
   (`rust/psibase_client_plugin/src/host.rs:575`, `:723`), and `Evidence`
   itself (`:91`), with its bounds (`:117`). The broker and both hosts carry
   it; the signing check counts it among what it pins
   (`packages/user/Supervisor/ui/src/host/consent.ts`, EVIDENCE).
2. **A key's signature** (the claim the key store adds for the account's own
   key): a constant for each kind of key (`verify-k1`, `verify-r1`, …).
   **DECIDED (the owner, 12-09): the constant is MEASURED, not guessed.** His
   words: "the constant used for the key side should be determined by
   running the wasms with 100 different signature checks and taking the max
   gas... or if there is variance run until statistically we have identified
   the maximum likely gas cost for each sig type." Measured on the verify
   wasm with the engine's own count; the node side's work. Three points
   raised with the node side, OPEN:
   - **The figure belongs to a pair: the verify service and its code.** It
     must be measured again when that code changes. Where the browser reads
     the figure that matches the code INSTALLED on the network it is talking
     to is not settled (with the service, beside its code's hash; not a
     constant compiled into a client).
   - **An observed maximum can be exceeded** by a rarer input, and an
     understated figure fails the claim. So either a worst case DERIVED from
     the code, or an observed maximum plus a stated headroom. (Answered by
     the measurement in PHASE 1: a bound above the worst valid signature
     found; the proposed constants are there.)
   - **The measurement is kept reproducible**, beside the engine's gas
     vectors, so that anyone can run it again and get the figure.
   Where the constant is used on the client: with the code that makes that
   claim, the vault's signing path. **NOT ESTABLISHED:** which file that is;
   I did not read the vault's signing path for this note.
3. **A relay proof:** computed by the relay's plugin from the proof it has
   just built: so much for each producer's signature to check, each header,
   each change of producers not yet followed
   (`packages/user/Relay/client-plugin`). The plugin knows these counts; the
   per-item figures are constants it shares with the verify service.
4. **How exact the stated figure can be, and the margin.** The owner
   (12-09): "if the user runs the same wasm-injected gas metering in their
   browser, they will get it exactly right; but we will only fail them if
   they under-estimated. That gives us some flexibility. They get billed for
   what they agreed to in the claim." So: a claim fails ONLY when stated is
   less than used; it is billed the stated figure.
   - **The present state (node side's fact).** The node's gas is not
     injected into the wasm: it is the engine's own count (1 for each
     operator, plus what the host charges: 500 for a host call, 1 for a host
     byte, 20 for a byte of sha256; the rule and its test vectors are in
     `rust/node/psizam/tests/engine-data/gas-vectors.txt` on the index
     branches; not read by me). A browser gets the exact figure only with
     an instrumenter that reproduces that count, and none exists. Until one
     does, a plugin states a CONSTANT (a key's signature) or a COMPUTED
     figure with headroom (a relay proof), which the rule allows.
   - **A REQUIREMENT of the design, not a later improvement (the owner,
     12-09):** "I had assumed a signature check over a pre-computed hash...
     I didn't factor in the hash cost per byte... this is why we should make
     sure we can run the verifier in the browser and get the exact number
     for the user." The SAME verify wasm is run in the browser under a meter
     that reproduces the engine's count, with the claim and proof at hand,
     and that exact number is what the claim states. The measured constant
     for each kind of key (2, above) becomes the FALLBACK, for where the
     meter cannot run.
   - **How it is built: an instrumenter (the node side stands behind it).**
     A wasm-to-wasm rewrite that injects the count by the engine's rule,
     used by the browser and by a node test. Kept in step in CI two ways:
     the engine's gas vectors, and a differential test that runs each
     installed verify wasm over random and special-case claims through both
     the engine and the instrumented copy and requires equal counts. What
     the host charges is added by the browser's host shim from the same
     constants. A drift that CI missed shows up as FAILED CLAIMS, not as
     wrong state; a plugin may carry a small stated margin until the
     differential test has history.
     - Not taken: the engine's interpreter run in the browser. It does not
       exist: the Rust node's engine is a pinned wasmtime fork (compiled
       code with wasmtime's fuel), not an interpreter (node side's fact).
     - Kept out: the node metering a claim on request (free work on the
       node, and a round trip for every signature).
   - **A CONSEQUENCE FOR THE OWNER, plainly:** the instrumenter makes the
     engine's exact fuel rule (which operators count 1 and which 0, where
     the checks sit) a PUBLISHED CONTRACT. An engine upgrade may not change
     it without a consensus change. It already is consensus for index
     events; this makes it visible outside the node, to every client that
     meters.
   - **What a key's signature check costs (node side's fact,** read by it in
     `packages/system/VerifyK1/src/VerifyK1.cpp` on the node branch; not
     read by me). The node computes the transaction's hash natively and
     hands the service 32 bytes; the service makes ONE host call that
     carries data (the hash, the key claim and the 64-byte proof: a
     near-constant 150 to 200 bytes) and then runs the curve library on the
     hash. No sha256 host call, and nothing that grows with the
     transaction. So the owner's first assumption holds for `verify-k1`,
     and by the same shape for `verify-r1`; `verify-br1` and bls were not
     read. What varies is the curve arithmetic, which is being measured
     (1,000 and more signatures for each kind of key, special cases,
     invalid paths; figures to follow).
   - **Where it runs on the client:** in the supervisor's host, beside the
     plugins, when the claim is made: on the vault's signing path for a
     key's signature, in the relay's plugin for a proof.
   - **The question comes before the signature, so for a key's signature
     the figure shown is one of two things**, by what the measurement shows:
     - *The spread is small* (the count hardly depends on the signature's
       own bytes): the measured constant IS the figure shown before
       signing, and it is what the claim states. The meter runs after the
       key has signed, only to confirm that the made signature does not
       exceed it. If it does (a rare input): the client does NOT push. It
       either signs again where the scheme allows another signature of the
       same message, or goes back to the person with the higher figure,
       which is a new question; it never states more than the person was
       shown, and never pushes a claim it knows will fail.
       **Accepted by the owner (12-09):** "I suppose a client could run the
       signature several times to see which one costs the least gas... that
       is a client side optimization." Signing more than once, to pick the
       cheapest or one at or under the figure shown, is ALLOWED and is the
       CLIENT's optimization, not a rule of the design. The rule stays:
       billed what the claim states; fails only if understated. Two limits:
       - *A key held by a passkey or other hardware* signs once for each
         press, so the client cannot loop. There the figure shown must be
         the BOUND (the measured maximum with its headroom), and a signature
         that meters above it is a new question.
       - *A software key with deterministic signing* gives the same
         signature every time. The vault's signer is that today: "ECDSA
         over the 32 bytes given, with no further hashing. Deterministic
         nonce (RFC 6979), low S"
         (`packages/user/Vault/ui/src/core.ts:261-264`; the call,
         `packages/user/Vault/ui/src/keystore-codec.ts:97-99`, takes only
         `lowS`). So as it is it cannot produce a second signature of the
         same message. The library it uses (`@noble/curves`) can mix extra
         randomness into the nonce; the vault's signer does not pass any.
         Doing so would be a change to the vault's signing path, and
         **NOT ESTABLISHED:** whether anything relies on the vault's
         signatures being repeatable. Without it, the only other way to a
         different signature is a different message (the transaction built
         again, for example with another expiration).
     - *The spread is not small:* the figure shown is the measured maximum
       (with its stated headroom), the claim states that, and the person
       usually pays more than the check used; or the question is asked in
       two steps (sign, meter, then show the exact figure and ask), which
       costs a second press. To be chosen once the figures are in.
     For a relay proof there is no such order problem: the proof exists
     before the question, so the metered figure is exact when it is shown.
   - **The headroom, where the meter cannot run.** The check is objective, so the same proof
     costs the same on every node; the headroom only has to cover a formula
     that is slightly off. Proposed: the computed figure plus one item's
     worth, not a percentage. An understated figure costs the person a
     failed transaction (and their wait); an overstated one costs them the
     difference. A test in the relay's plugin holds its formula against the
     verify service's real use for proofs of several shapes.
5. **The dock's first-write question** shows the two parts apart, because
   one is exact and one is not:

       Checking its proofs:   0.0008 PSI     (exact)
       Running it:            about 0.0042 PSI

   The first is the claims' stated gas times the price the browser read;
   the second is the estimate of (f), with its caveats. The first is exact
   IN GAS (it is what the claims state, and what is billed). **Still open:**
   whether the claim category's price can move between the question and
   inclusion, as the spot prices of the others do; if it can, the fuel shown
   is "at the price now".
6. **The signing record and the notification** (SESSION-MODEL.md Part C)
   carry the claim charge as its own figure beside the rest, as `Billed`
   does (`claim_units`, `claim_cost`).

**NOT ESTABLISHED:** how the node enforces "runs out and fails" for a check
that runs off the main thread; the node session's.

## (g) What changes, and in what order

| Step | Where | Whose | Consensus |
|---|---|---|---|
| 1. The id reaches the dock: read `id` where `block` is read and pass it to the plugin and the record | `packages/user/Supervisor/ui/src/supervisor.ts:90-100`, `:1116`; `host/frame.ts:200-201` | browser host | no |
| 2. The run's events handed to `onSpecTrx` / `onTrx` beside the trace (their signatures change), and the trial's index figures as a third argument to `onSpecTrx` | both nodes and `RT.cpp`, together | the Rust node session and the C++ twin; RTransact | none (node side's view, 1) |
| 2a. The record across forks, by the pass `onBlock` already makes; no new callback | `RT.cpp` | RTransact | none |
| 3. `TxStatus` in place of the three trace-holding rows; `tx_status`; the kept time | `RT.hpp`, `RT.cpp` | RTransact | none: node-local tables and HTTP |
| 4. `PushReply` without `trace` and without `events` (struck), with the status token and the trial's figures; the debug gate | `RT.hpp`, `RT.cpp`, `PUSH-LEVELS.md`; `rust/clpsi/src/node.rs`; whatever else reads `trace` | RTransact, clpsi | none |
| 5. The dock's record filled from the reply and `tx_status` | browser host, `packages/user/Home` | browser | no |
| 6. The estimate: a trial of a transaction built with `do_not_broadcast`, unsigned, answered and never queued; a flag on the node's run queue; the node's limit for it | both nodes; `RT.cpp`, `PUSH-LEVELS.md`; the host and the dock's question | node sessions, RTransact, browser | none |
| 8. Claims charged in a category of their own, each claim stating its gas: the gas field in the claim and the total recorded in the block; `useClaimSys`; the price, capacity and `Billed` fields; the Resources page | both nodes; `Transact.cpp`; `packages/system/VirtualServer` | node sessions; Transact; the resource service | **YES: transaction format, block format and consensus**, with or after `claude/rs-index-v2` |
| 9. The client states the gas: the host's attach calls and `Evidence`; the key path's constants; the relay plugin's formula; the dock's two-part question | `rust/psibase_client_plugin`, `rust/psibase_broker`, the browser host; the vault's signing path; `packages/user/Relay/client-plugin`; `packages/user/Home` | browser and plugin builders | none of its own; it follows 8 |
| 7. A message to the submitter on the event socket when the status changes, if wanted: an action on `x-events` and a message type | the `x-events` service, `RT.cpp`, the browser host | the service side (not node work: node side's fact) | none |

`doc/consensus/paths.txt` has no line naming Transact; **NOT ESTABLISHED**
how it classes the transaction service's HTTP part. Steps 1 to 7 change no
block, no transaction's id and nothing a transaction is charged. Step 8
does: it is consensus.

## Decisions wanted

1. (Settled: a trace is gated by `XAdmin.isAdmin`. Decided: the record is in
   the Session tables and does not survive a restart.) Whether the applied
   record stays as an id index without its trace (c).
3. The caps per connection and in total (c).
4. Status by asking, or pushed on the socket (d).
5. Whether an estimate before approval is wanted (f).
6. An estimate with no session: the connection's allowance, or refused (f).
