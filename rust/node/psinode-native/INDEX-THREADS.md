# Index threads in the Rust node: what is built

For the docs agent. On `bytemaster/head`, in both nodes. Tracked in
gofractally/psibase#2405.

The C++ node has the same host functions, rows, block section and gas
rules (`libraries/psibase/native`: `IndexThreads.hpp`, `indexRequests.hpp`,
`indexGas.hpp`) and is held to the same vectors. It runs a block's index
requests on the block's own thread, the requests of index thread 1, then
2, then 3 (`BlockContext.cpp`): the form this file calls inline. It has no
worker threads for them. The threads are the Rust node's.

This file says what the Rust node does on head **now**: one design.
What was built before and replaced is in one place at the end,
[Earlier designs](#earlier-designs). The files a second implementation can
check itself against are listed in [Vectors](#vectors). Each statement names
the requirement of the design pages it answers (`PB-E..` is
`psibase/events.md`, `PB-I..` is `psibase/index-billing.md`, `PB-S..` is
`psibase/storage.md`, `PB-T..` is `psibase/threading.md`). The last section
lists every place where the pages could not be built as written, were
silent, or where I chose.

Code: `src/index_threads.rs` (the log, the record, the threads, the join),
`src/block_context.rs` (`start`, `exec`, `emit_index_event`,
`write_revision`), `src/db.rs` and `src/db_mode.rs` (the databases and who
may read and write them, `starting_handles`), `src/native_functions.rs`
(`index_event`, `index_set_root`), `src/index_gas.rs` (what an index
service may call), `src/event_indexer.rs` (`index_stream`). Tests:
`tests/index_threads.rs`, `tests/index_vectors.rs` (the vector files), the
tests in `src/index_threads.rs`,
`../psinode/live/index_threads_live.py` (the history index) and
`../psinode/live/index_requests_live.py` (index requests, a producer and a
node that follows).

## Consensus: what changed and what did not

| | |
|---|---|
| A block that makes no index request | Has the same bytes, the same header and the same id as before. Nothing an existing service does is changed |
| Order of closing a block | Changed in the node, with no effect on bytes: the index threads are joined first, then the header is computed |
| New (in both nodes on head) | The three host functions of index requests (`indexEvent`, `indexSetRoot`, `indexGasStated`), the host function `sha256` (for every service, in every kind of run), the three databases, the record of failed events inside a block, one code row flag, one native row (`IndexConfigRow`, table 24), one member of the signed state checksum (`eventsRoots`, absent on a chain without index requests), the gas rules of an index event, and the removal of erased rows of the table of failed events by blocks. `ConfigRow` is unchanged. Listed under [The native surface](#the-native-surface) |
| Consensus constants | `NUM_INDEX_THREADS` 4. `MAX_BLOCK_INDEX_EVENTS` 65,535. `MAX_INDEX_KEY` 64. `MAX_CANNOT_FAIL_EVENT_VALUE` 1,024. `FAILED_INDEX_EVENT_LIFETIME` 3,600 s. `FAILED_INDEX_EVENT_REMOVALS` 64 and `FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE` 2. `HOST_CALL` 500, `DATABASE_CALL` 5,000, `HOST_BYTE` 1, `SHA256_BYTE` 20 (gas). Defaults of `IndexConfigRow`: 7, 1,000, no root service |
| On a chain whose `IndexConfigRow` names a root service (`eventRootService`) | The header's `eventMerkleRoot` is that service's root, and the service's `endBlock` runs in every block. A chain that names none is as before: the root is what `transact` wrote to the status row |

## The databases

| Name on the pages | In the code | Number from outside its thread | Part of a block's entry | Written by |
|---|---|---|---|---|
| `events0` | `DbId::WriteOnly` | 1 | `10` | Index thread 0 (the history index), and still the chain thread ([choice 1](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)) |
| `events1` | `DbId::Events1` | 17 | `11` | Index thread 1 only |
| `events2` | `DbId::Events2` | 18 | `12` | Index thread 2 only |
| `events3` | `DbId::Events3` | 19 | `13` | Index thread 3 only |

- There are four index threads. The number is one constant:
  `DbId::NUM_INDEX_THREADS` in `rust/psibase/src/db.rs`.
- **The number is `16 + thread`, final** (coordinator, 2026-12-09, after
  the owner's "we need a correlation between emit thread and database
  number"). Thread 1 is 17, thread 2 is 18, thread 3 is 19. 16 is not a
  database: thread 0 is the history index and its database is the
  existing `writeOnly`, number 1. The formula is two functions in
  `rust/psibase/src/db.rs`, `DbId::events(thread)` and
  `DbId::events_thread()`, and is written beside `indexEvent` in
  `src/native_functions.rs`. Nothing else names the numbers.
- **Who uses the number.** Only a reader outside the index thread. An
  index service never names a database
  ([The standard database](#the-standard-database-of-an-index-service-built)).
- **The state-delta format has its own numbers** (state-deltas.md,
  PB-N-O47, decided): 0 `native`, 1 `service`, 2 to 5 `events0` to
  `events3`. That is `2 + thread`, the same order. A block's state delta
  holds `events1` to `events3` as 3, 4, 5; `events0` (2) is in no delta:
  see [With header v2](#with-header-v2).
- Part `11` to `13` of a block's entry is written only once its thread has
  stored something. A reader takes a missing part as an empty database. So
  a chain without index requests stores what it stored before.
- The parts are stored in the same storage transaction as the block's other
  parts (PB-S: "stored in the block's transaction").

## The prior block's database

**What it is.** An `events` database read from anywhere but its own index
thread is the database as the parent block left it (PB-I10; storage.md,
"Databases by thread"). It is not a prior-block view of `main`.

**How.** Every run in the node has a base state: the entry of one block.
A read of `events1` to `events3` goes to that entry's part. No copy is made
and nothing is locked: the part is a tree that never changes. The trees the
index threads build for the block in progress are put into the block's
state only after the last service of the block has run.

**Who may read.** In a transaction, a trial run, a query or a callback.
Not during proof verification. The database is named by its number
(17, 18, 19), then `kvGet`, `kvGreaterEqual`, `kvLessThan`, `kvMax`. A
write is refused by the node with "an events database is written by its
index thread only". Who gets a handle, and to which rows, is in
[The standard database](#the-standard-database-of-an-index-service-built).

**`events0` is not part of this.** A transaction still cannot read
`writeOnly`, as before: its content is not the same on every node today
(the history index is a node-local service, and node-local callbacks put
rows there).

**"The block before", case by case.**

| Kind of run | Its base state | So an `events` read gives |
|---|---|---|
| A block being produced, B on parent P | P's entry | The index as of the end of P, for every transaction of B and for B's `onBlock` callbacks. It does not change while B is built |
| A received block being executed, B on P | P's entry, where P is B's own parent on B's fork | The same as on the node that produced B |
| A query or RPC run | The head's entry, H | The index as of the end of H. The same block as the `main` state the query reads |
| A trial run of a transaction | The head's entry, H (the run pretends to be in H + 1) | The index as of the end of H. The block that later holds the transaction may be on a later parent, and then reads a later index: like the block's time, this differs between the trial and the block |
| A pushed transaction's trial, on the producer as on any node | The head it runs on, H | See [A pushed transaction](#a-pushed-transaction) below |
| The `onBlock` callbacks of B | P's entry still | The index as of P. A choice, not forced: see [The `onBlock` callbacks](#the-onblock-callbacks) below |
| A fork switch | Nothing is switched: every block's entry has its own parts | A block on fork A reads fork A's index, a block on fork B reads fork B's. Tested |
| Catch-up (blocks executed without each being published) | The block before in the run | The same as when executed one by one. The parts are in the state that is stored at the end of the run. Not tested live |
| After a restart | The stored entry of the parent | The same. A block that was not finished left nothing |
| An index service on thread n | P's entry for its own database, plus its own writes of this block so far | Its own index as it stands. It cannot open any other database |

### A pushed transaction

A pushed transaction is run twice, and the two runs may read different
index state.

- **The trial.** The node that receives it, the producer or any other,
  runs it once in run mode `speculative` (`run_queue.rs`, `run_action`) on
  a block context made on its head, H. A read of `events1` to `events3`
  there gives the index as of the end of H on that node. Nothing the trial
  does is kept, and nothing of it is in any block. Its index requests are
  numbered from 0 and given to no index thread.
- **In the block.** When a producer puts the transaction into block B on
  parent P, it executes it again (`BlockContext::push_transaction`), and
  every node that receives B executes it again too. That run reads
  `events` as of the end of P. Only this read is consensus.
- P may be later than H, or on another fork, and nodes may have had
  different heads at the trial. So the trial can succeed where the block
  run fails, or the reverse, as with any state a transaction reads.

### The `onBlock` callbacks

The callbacks of B read `events` as of P. **This is a choice** made to
keep one rule for everything a block runs ("the block before"), and the
page states it. It is not forced by the order of steps.

- The order in `write_revision` is: join, header, status row and block
  log, `onBlock` callbacks, then the threads' trees are put into the
  block's state (`adopt_events`, `adopt_root`). The trees exist from the
  join on. Only my placing of the last step after the callbacks makes them
  read P.
- **What it would take** for them to read B's index: move that step (the
  loop over `joined.revisions`) to before `call_on_block`. About ten
  lines. `adopt_events` needs the block's top-level write session and no
  write by the chain thread to that database, and both hold at that point.
- **Is it safe?** For `events1` to `events3`, yes: after the join their
  content is the same on every node, and the callbacks are node-local runs
  whose writes to chain state are not allowed, so nothing they read can
  change the block. It would also agree with a query, which reads B's
  index as soon as B is the head. For `events0` there is one thing to
  settle first: a callback may itself put rows to `writeOnly`, and those
  are put on top of thread 0's tree; today that happens after the
  callbacks, and the tree would have to be taken in before them with their
  puts still on top. I did not try it.
- Not changed. The rule in the code is "P".

## Index requests

**Emitting (PB-E1, PB-E7, PB-E10, PB-E19).** A service calls
`indexEvent(gas, thread, service, key, value, flags)` in a transaction.

- The chain thread gives the event the next number of the block, from 0,
  and returns it. Only index requests are numbered. History and UI events
  made with `emitEvent(kind, event)` are not.
- A block holds at most 65,535. The transaction that would make one more
  fails; a producer that took it from its queue puts it off to a later
  block instead (the rule the node already has for the other events).
- Thread 1 is for the services that cannot fail, with `gas` 0
  ([The cannot-fail thread](#the-cannot-fail-thread)). Every other index
  service is on thread 2 or 3.
- `thread` is 1, 2 or 3. 0 is refused ([choice 2](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)). 4 and up are refused.
- `key` is at most 64 bytes (`MAX_INDEX_KEY`; PB-E-O28, settled by the
  owner). `value` is at most the size of a UI event.
  `flags` bit 0 makes it a tombstone, and `value` is then not read.
- The numbers are counted the same in a block, a replay and a trial run,
  whether or not the node has index threads.
- If the transaction fails or is not committed, its requests are forgotten
  and their numbers go to the next transaction.
- `gas` is the event's limit: the index thread gives the engine exactly
  that much for the event ([rule 1](#the-rules)). For thread 1 it must
  be 0.
- The node adds `gas` to the sum a privileged service reads with
  `indexGasStated` ([Billing](#billing-where-the-hand-over-is-step-e-the-node-side-is-built-the-service-side-is-not)).
  Charging the user for it is the service side, which is not built
  (PB-E2).

**Handing over (PB-T: "mark over the block's event log").** Each index
thread has an append-only log for the block. The chain thread appends while
the transaction runs and moves the log's mark when the transaction is
applied: one atomic store, and a wake-up if the thread sleeps. The index
thread reads only below the mark. So index work for a transaction starts as
soon as that transaction is applied, while the next one runs.

**How far behind a thread may be (owner, 2026-12-08).** The chain thread
never waits for an index thread while it builds a block. The only wait is
the join. The owner's words: "the assumption is variance between
transactions can make up.. the main only waits at the end of the block...
the point is that the indexer should be far from the start of the block of
events.. nearing the end right behind."

- At every applied transaction the chain thread moves the mark and wakes
  the thread. It does not look at how far the thread is.
- A thread that falls behind catches up while later transactions run, or
  at the join, which waits for all of it. Tested: with events that each
  use 20,000,000 gas, ten transactions are applied in less than half the time the
  block takes to close.
- A thread starts on a transaction's events as soon as the transaction is
  applied, not when the block closes. Tested: with the block held open,
  every thread finishes everything it was given.
- `IndexStats::max_queued` and `max_queued_events` say how far behind a
  thread got at the worst: the transactions and the events that were
  published and not done when it took up an event.
- **What can grow.** The log of a block for threads 1 to 3 holds at most
  65,535 requests in all, each a key of at most 64 bytes and a value of at
  most 2,591 (`MAX_UI_EVENT_SIZE`): under 180 MB at the very worst, freed
  at the join. Thread 0's log holds the block's history events, which the
  chain's limit on events a block may emit bounds (`max_events`). Nothing
  is carried from one block to the next but the compiled modules (a cache
  of fixed size) and the databases. In the databases the table of failed
  events holds a row for an hour and then a block removes it
  ([The table of failed events](#the-table-of-failed-events)).

- One allocation per event (its key and value are copied once), and one
  per 1,024 events for the log itself.
- A thread is given a block when the block's first event for it is
  published. That hand-off is one message on a channel per thread per
  block.

**What the index service is given (PB-E17, PB-I1).** The node calls the
service named in the request: action `index`, sender account 0, with

```
index(emitter: AccountNumber, key: bytes, value: optional bytes,
      eventNum: u32, gas: u64, blockNum: u32, blockTime: BlockTime)
```

`value` absent is a tombstone. The transaction number is kept with the
request in the node (`IndexRequest::trx_num`) and is not given to the
service.

**Order.** One thread sees its events in increasing event number. Events of
different threads have no order between them.

**A transaction per event (PB-I2, PB-I5).** Each event runs in a database
transaction of its own. If the service fails, everything the event wrote is
undone.

**Instances and memory (PB-E14; owner: "long lived, not reset between
events").** See [Instances](#instances) below. In short: one instance of
a service on a thread for a block; memory and globals carry over from
event to event and from transaction to transaction of the block.

**What an index service may touch.** Its own thread's `events` database, to
read and to write. Nothing else of the chain: not `service`, not `native`,
not another thread's database, no node-local database, no sockets. It
cannot call another service ([rule 4](#the-rules)): every call it makes is
refused, whatever it names. It cannot emit events,
make index requests, or change the run mode. The code of the service is
loaded by the node from the parent block's state, so a service installed in
block B indexes from block B + 1.

**The history index.** Thread 0 runs `x-index::run(blockNum)` once for a
block that has history events, as the node did before, with two changes: it
runs on its own thread, and `eventsWait` waits for the chain thread to
publish more events instead of having them all at the start. It reads
`main` as the parent block left it, as it always has ([choice 3](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)).

## The standard database of an index service (BUILT)

The owner, 2026-12-09: "each indexer does not get to know what thread it is
on, it just sees the 'standard database' mapped like other services, only
native knows that it mapped a different dedicated db". And for a reader
outside: "from outside an event service, they are mapped to fixed indexes
that can be opened by thread number... which means we need a correlation
between emit thread and database number".

**Inside an index thread.**

- An index service is an ordinary service. It has no flag for it and needs
  no privilege. It reaches its rows the way every service reaches its own
  tables: through the two handles its instance starts with
  (gofractally/psibase#3406; `doc/consensus/host-api.md`, "The two handles
  a service starts with"). Handle 0 is its own rows, read and write.
  Handle 1 is its family's rows, read only. A table is opened beneath one
  of them with `kvOpenAt`.
- On an index thread both are of the thread's `events` database
  (`starting_handles` in `src/db_mode.rs`). The service cannot tell. No
  call is made for them and no gas is paid. A sibling's rows are read
  through handle 1 only where the sibling is indexed on the same thread.
  The two count against the limit of 64 handles.
- **It makes no call.** Every `call` of an index service is refused,
  whatever it names: "an index service cannot call another service". No
  `db` service runs on an index thread, and the node answers nothing in
  its place.
- **What was there before.** A service's library called the service `db`,
  action `open(db: service, prefix, mode)`, for its own tables, and then
  `importHandles`. On an index thread the node answered that one call
  itself, with the prefix rule of `db` written a second time in the node.
  Both are gone from this node. The rule of `db` is in `db` only. A
  service built with a library from before the two handles still makes
  the call, and its events fail on an index thread.
- `tests/data/standard-open-vectors.txt`, the 25 cases that held the two
  writings of the rule to the same answers, is gone with its last
  reader: the node program written in C++ answers no call either since
  gofractally/psibase#3511 (`doc/consensus/cpp-follows.md`).
  No Rust test reads it.
- The service never names a thread or a database number. Which thread it
  is on is decided by the `thread` of the `indexEvent` that asked for it.
- **One account, two stores.** The same account running in a transaction
  has the `service` database through the same two handles. Its rows there
  and its rows in the `events` database are different rows under the same
  keys.
  If requests for one service name two threads, it has a store on each.
- The trusted merkle service on thread 1 follows the same mapping. Nothing
  is special about thread 1 here.

**Keys, and what a service has to declare** (asked by psibase-ea,
answered from the code):

- **A range read gives the key without the handle's prefix.**
  `kvGreaterEqual`, `kvLessThan` and `kvMax` return the row's key with the
  prefix of the handle removed, and `getKey` copies that. A handle derived
  with `kvOpenAt` removes its own, longer prefix. It is the same code for
  every handle on every database (`Bucket::trim_result`): handle 0 on an
  index thread differs from handle 0 in a transaction only in the
  database it names. So the calls return the same thing.
- **Nothing in the node needs tables declared.** To the node an `events`
  database is keys and values. A service may keep raw keys under its
  account, as merkle does. The only rules on a key are the prefix rule
  (it begins with the service's 8 bytes) and the chain's key size. The
  table of failed events is found by its own prefix (account 0). Outside
  reads go by prefix. A schema is for tools and queries, not the node.
  A snapshot carries the raw rows, as it does for `service`
  ([Snapshots](#snapshots-and-the-signed-state-checksum-built)).

**What else is refused inside** (each fails the event):

| The service does | |
|---|---|
| `call`, whatever it names: `db::open` of its own rows, another service, itself | Refused: "an index service cannot call another service", before the call is looked at and before any charge |
| A put, a remove or a range removal that finds a row, through handle 1 | Refused by the handle's mode: "Cannot write to this db handle db=N prefix=... mode=1" |
| `kvOpen` with any number | Refused for everyone, with the privileged flag or not (coordinator, 2026-12-09: "no service names an events database number from inside, privileged or not (merkle too)") |
| `exportHandles` | Refused |

No handle it has names another service's rows: handle 0 is under its own
account, and handle 1 under the 7 bytes it shares with its family, to
read. The node's table of failed events is under account 0.

`importHandles`, `kvOpenAt` and `kvClose` cost `HOST_CALL` (500
gas) and a gas a byte
([Host calls](#host-calls-what-an-index-service-may-call-and-what-it-costs)).

**From outside an index thread.**

- A reader names the database by number: `16 + thread`.
- The node lets a privileged service open it read only (`kvOpen`). That is
  all the node does.
- **An ordinary service opens 17 to 19 through the `db` service**, read
  only, with the read rule of `service` (the first 7 bytes of the
  caller's account): `Db::open` in `packages/system/Db/src/Db.cpp` and
  its Rust twin.
- **The node's own test uses a stand-in.** `opener()` in
  `tests/index_threads.rs` is a privileged service named `db` that opens
  `events3` under that rule. It is not the real `db`. The test
  `a_service_without_a_flag_reads_its_index_from_outside` reads through
  it: a service without a flag reads the count of the account beside its
  own, one block late; a write is refused by the node.
- The table of failed events is under account 0, so by the read rule no
  ordinary service reaches it from outside. A privileged or system service
  can, and can answer a query (coordinator, 2026-12-09: "the owner's
  position is that app indexers must not fail; a system query can expose
  it"). Not built: the query.

**A service built with the real Rust service library.**
`rust/test_indexer` is one: `#[psibase::service]`, two tables, an action
`index` with the arguments the node sends. Nothing in it knows of index
threads.

- It works as an index service **unchanged**. With the library of the
  two handles its own tables open from handle 0 (`kvOpenAt`), and it
  makes no call on an index thread. Its wasm still imports `call` and
  `importHandles`, which the library has for the other databases: an
  import that is not called is not refused.
- Test: `a_service_built_with_the_library_is_an_index_service` (ignored by
  default, because the node's workspace does not build wasm services; the
  test's comment has the two commands). Its two tables are in `events3`
  under its account, nothing of it is in `service`, and a node that
  follows on the chain thread reaches the same blocks and rows.
- Live: 40 events, none failed, 38,494 gas an event, 17.7 us an event at
  load average 8.3 (not a clean number; measured when its tables opened
  by the call to `db`, and not measured again).
- Building it needs `cargo psibase build` and a `psitest` for the schema
  step. The wasm itself is written before that step.
- The wrappers for `indexEvent`, `indexSetRoot` and `indexGasStated`, the
  shapes of `index` and `endBlock`, and the cannot-fail flag in a package
  are in
  [The service library](#the-service-library-the-native-layer-built).

Tests: `an_ordinary_service_is_an_index_service_with_its_standard_database`
(no flag; rows under its account in the thread's database, through
handle 0; nothing in `service`; `kvOpen` by a privileged service fails
the event),
`an_index_services_starting_handles_are_of_its_threads_database` (handle
1 reads the account beside it on the same thread and does not write),
`an_index_service_cannot_call_another_service` (another service, and
`db::open` of its own rows).
**Every test index service and every one of the live run uses handle 0
and makes no call, and none has the privileged flag** (but the one that
is there to be refused).

## Instances

**Lifetime.** An index thread makes one instance of an index service at
the service's first event of a block and keeps it to the end of the block.
Every event of the block for that service runs in it. Its linear memory,
its globals and its tables are not touched between events. An index
service calls no other service, so there is no other instance. The
compiled module is kept for the life of the node (the thread's module
cache).

**The one boundary: the start of a block.** A block's first event for a
service finds memory, globals and tables as the module defines them. Why
there:

- A node starts, restarts, replays and joins only between blocks. So what
  an instance holds never depends on when the node started. Tested: a node
  that ran straight through, a node stopped and started again in the
  middle of the chain, a node that only follows, and a node that does the
  work on the chain thread store the same rows from an indexer that counts
  in a global and in memory.
- The code of an index service is read from the parent block's state. It
  can change at a block and not inside one.
- A block that is given up takes its instances with it.
- No rollback inside a block is needed for transactions: an event is
  handed over only after its transaction is applied
  (`BlockContext::exec`: `index.publish()` follows `session.commit()`; a
  transaction that fails, or that a producer puts off, has its logged
  events truncated and its numbers given again). A producer keeps every
  transaction it ran that did not fail. Tested with transactions that make
  their requests and then fail.

**The second boundary, which the block boundary alone does not cover: an
event that failed.** The writes of a failed event are undone, but what the
service did to its memory before it failed cannot be. So after a failed
event the service's instance is dropped, and the service's next event in
the block starts with a new one. Every node runs every event and sees it
fail at the same place ([Limits](#limits-gas-budget-postponement-owner-2026-12-08)),
so every node does this alike.

Every node sees the same failed events (the record), so this boundary is
shared too. Tested: a service that fails on its third event since its
memory was new stores the same rows on all four nodes above. An indexer
that never fails has one instance a block.

**How memory is put back.** There is no entry point that resets a live
instance: the engine (wasmtime behind `psizam::engine`) cannot set a
global the module does not export, and cannot shrink a memory that grew.
So the reset is the one the node already uses for every transaction and
query: the old instance's slot goes back to the engine's pool and the new
instance is taken from the pool (`WasmCache::instantiate`). Taking a slot
again zeroes the pages that were touched, maps the module's data segments
back in, sets the memory to its initial size, and gives globals and tables
their initial values. Nothing is compiled. Then the module's `start` runs
once. It happens once a block for a service, and once more after each
failed event: never for an event. Its cost is in
[Measurements](#measurements).

**Who pays the gas of `start`.** The event that finds no instance of its
service. On threads 2 and 3:

| | |
|---|---|
| What runs when an instance is made | The module's start function (the wasm start section), if it has one, then its export `start(service)`. Both run under the gas of the event that needed the instance, before the event's action |
| So the payer is | The service's first event of a block, and its first event after one of its events failed |
| An event that finds an instance | Pays nothing for `start`: not even the one gas an empty `start` costs |
| Data segments, the memory's first size, tables, globals | No gas. Making the instance is not counted: only operators that run are |
| `start` uses more than the event has | The event fails (out of gas). No instance is kept, so the service's next event pays for `start` again and may fail the same way |
| `start` traps | The same: the event fails, and so does every later one |
| Thread 1 | No gas is counted, so nobody pays |
| `endBlock` | No gas is counted. If the root service had no event in the block, its instance is made for `endBlock` |
| A trial run | Each transaction's trial is a block of its own: its first event for a service pays for `start` there, whatever it will find in the real block. That is the producer's estimate only |

Vector: the case `start-is-paid-by-the-event-that-needs-the-instance` in
`tests/data/index-event-vectors.txt`. Seven events to a service whose
`start` makes 1,000 turns of a loop and whose third event in an instance
fails: 17,017 gas, 9, fails, 17,017, 9, fails, 17,017. Also
`start-export-1000-turns`, `start-function-1000-turns`,
`data-segment-4096` (the same gas as `empty`), `start-out-of-gas`,
`fails-trap-in-start`.

**Is this "a reset, not a re-instantiation"?** Not in the strict sense,
and it cannot be with this engine. What is not done again: reading the
code, admitting it, compiling it. What is done again: a store and an
instance object are made for the module, in the pool slot the old one
left, and `start` runs. If the reset must keep the very same instance
object, the engine needs a new entry point that puts back the globals a
module does not export and the size of its memory; wasmtime has none.

**What the reset costs.** On a nearly quiet machine (load 12): 1.6 us for
a module that touched a few bytes, 44.7 us for one that touched 1 MiB
(copying 1 MiB: 14.6 us). The first, loaded-machine measurement is in
[Earlier designs](#earlier-designs).

**The owner chose the pool (2026-12-08).** No entry point that resets a
live instance is added to the wasmtime fork, no partial reset is built,
and no spare instances are made ahead. Why: a new instance from the pool
is 2 to 4 us for a small indexer. The megabyte case is the cost of
using pages again after the pool gave them back; if a real indexer needs
it, the lever is the pool's `linear_memory_keep_resident` (256 KiB today,
`psizam/src/engine/config.rs`), which is not changed now.

**Handles.** A handle a service got for its standard database, and the
handles it derived from it with `kvOpenAt`, are kept with its instance:
good until the end of the block, or until an event of the service fails.
A service may open once in a block or at every event. The Rust service
library opens at every event.

## The record of failed events

**In memory (PB-E11).** 65,536 bits for the block. An index thread marks a
failure with one atomic OR. Each thread also publishes the number of the
last event it finished (`BlockShared::progress`).

**Who decides (PB-E9, PB-E-O12).** Nobody: an event fails by what it
does, the same on every node.

| On the node that produces the block | On every other node |
|---|---|
| It runs the event with the event's stated gas and sets the bit when the event fails ([How an event fails](#how-an-event-fails-the-closed-list)). No clock | It runs the event with the same gas, marked or not |
| Why an event failed stays in this node's log (debug level). It is not in the block and not in any database | Fails here and not marked: **the block is refused**. Marked and does not fail here: **the block is refused** |

Each event runs in a database transaction of its own on the thread's
`events` database (a nested write session). It is committed when the event
succeeds. When the event fails, nothing of it is in the
database: tested with a service that writes a row and traps, and one that
writes a row and never ends.

**A service that cannot fail** (`CodeRow::INDEX_CANNOT_FAIL`) is outside
all of this:

- No node gives its events a gas limit, and the producer never marks one.
- A block whose record marks one of its events is refused.
- If it traps, that is the same on every node: the event's writes are
  undone, its instance is dropped, an error is logged, the bit stays
  clear, there is no row in the table of failed events, and the block goes
  on. This is the one case where an event that is not marked may fail on a
  node that follows.

## The table of failed events

Every `events` database has a table the node writes (PB-I8, in part).

| | |
|---|---|
| Where | In the `events` database of the thread the request was for. `psibase::FailedIndexEventRow`, `psibase::failed_index_event_key` |
| Key | `(account 0, table: u16 = 0, index: u8 = 0, blockNum: u32, eventNum: u32)` in key order: the 8 zero bytes of account 0, which no service has, the two zero bytes of the table, one zero byte (11 zero bytes in all), then block number and event number, big-endian. 19 bytes. A scan gives the rows in block and event order. Vectors: `failed-key` |
| Value | pssz of `{ blockNum: u32, blockTime, eventNum: u32, service, emitter, key: bytes, value: optional bytes, gas: u64 }` (vectors: `failed-row`, with a value, with an empty value, and a tombstone): the time of the block, the index service the request was for, the service that made it, the request's key, its value (absent for a tombstone) and its stated gas. `blockTime` is there because erasure is counted from it and an index thread cannot read the chain's blocks |
| Cost of the value | Writing the row of a failed event: 0.51 us with a value of 5 bytes, 1.00 us with one at the limit (2,591 bytes, `MAX_UI_EVENT_SIZE`). Measured in release, load average 7.5 to 8.5. The row then holds up to about 2.7 KB for an hour |
| What is not in it | Why the event failed. The block's record has one bit an event and no reason, and the producer's reason is its own. No text made on a node is in the database |
| Rows | Exactly one for each bit set in the record of a block. Every node writes the row when the event fails on it, and the record is checked against that, so they are the same on every node. Tested on a producer, a follower on threads, a follower on the chain thread, and a restarted node |
| When | In a database transaction of its own, after the event's own was rolled back |
| Who may write | The node only. A service's put or remove under the table's prefix in an `events` database is refused ("the table of failed events is written by the node only"). No index service reaches the table to write: handle 0 is under its own account and handle 1 only reads. A transaction does, in `events0`: that is the write-only database, which a service that may open databases opens by its number and writes. Tested there, `a_service_cannot_write_the_table_of_failed_events`: a put and a remove of a key of the table are refused, a put of the first key above the table is taken. (A remove of a range reaches the guard row by row, for rows that are there; none can be, so no test has one.) THE NODE PROGRAM WRITTEN IN C++ DOES NOT REFUSE IT IN `events0`: its guard is for `events1` to `events3`. The refusal is the rule and that program follows (gofractally/psibase#3464; `doc/consensus/cpp-follows.md`) |
| Who may read | No index service a chain can hold. Handle 1 reads the rows of the accounts that share the first 7 bytes of its service's, and the table is under account 0, so a service of an account 0 to 255 would read its thread's table through it; those numbers are no accounts, and the node refuses a code row of one ("CodeRow is of no account"). From outside, one block late: a privileged or system service only (coordinator, 2026-12-09). An ordinary service that wants to know has to be told by a query of such a service; none is built |
| Erased after an hour | `psibase::FAILED_INDEX_EVENT_LIFETIME`: 3,600 seconds of block time, a consensus constant. A row is **erased** for a block when `block time - row.blockTime > 3,600` (strictly more; `FailedIndexEventRow::is_erased`). From then on no read by a service returns it: `kvGet` finds nothing, `kvGreaterEqual` goes past it, `kvLessThan` and `kvMax` go below the table (the table is in block order, so every row under an erased row is erased). The read is filtered by the reading block's time, so it is the same on every node whatever is still stored. The owner: "they are considered erased after 1 hour.. they can then be dropped" |
| Removed by a block (consensus) | See the rule below. The removals are writes of the block: every node makes the same ones, and they are in the block's state, its roots and its state delta |
| Tested | `a_failed_event_is_read_for_an_hour`: read by all four calls at 59 minutes; not read at 61 minutes while the row is still stored; a follower on threads and a node working on the chain thread reach the same blocks. `erased_rows_are_removed_by_blocks_the_same_on_every_node`: below |
| In a snapshot and the state checksum | Every row the state holds, erased or not: a row is state until the block that removes it ([Snapshots](#snapshots-and-the-signed-state-checksum-built)) |

**The removal rule** (coordinator and the C++ agent, 2026-12-09, so that
state deltas can carry it; consensus):

1. **When.** In every block, for each of `events1` to `events3`, after
   the thread's last event of the block and, on thread 1, after the root
   service's `endBlock`. Before the join hands the database to the block.
2. **Which rows.** Rows of the table of failed events that are erased for
   this block's time (the same test as the read: `block time -
   row.blockTime > FAILED_INDEX_EVENT_LIFETIME`).
3. **Order.** In key order from the start of the table. That is block
   order, so the oldest first, and an erased row is never behind a row
   that is not.
4. **How many.** At most `FAILED_INDEX_EVENT_REMOVALS` (64), and
   `FAILED_INDEX_EVENT_REMOVALS_PER_FAILURE` (2) more for each row this
   block added to this database's table. Both are constants in
   `rust/psibase/src/native_tables.rs`. (A failed event of a service that
   cannot fail adds no row and so adds nothing here.)
5. **A block with no event for a thread still removes.** The chain thread
   reads the first row of the table in the state of the block before; if
   it is erased for this block's time, the thread is given the block at
   the join (`index_threads::has_erased`).
6. **What is over the limit waits.** A block can add up to 65,535 rows,
   and an hour later they are all erased at once. They leave at 64 a
   block (more in blocks that fail events). Until then they are stored
   and are in the state and its roots, and **no read returns them**: the
   read filter of the row above does not depend on the removal. A backlog
   only delays freeing the storage.
7. **Why the two for each added row.** With 64 alone, a chain that fails
   more than 64 events in every block would add rows faster than it could
   ever remove them. With two more for each row added, a block removes at
   least as many as it adds once there is a backlog. This part is my
   choice; the coordinator proposed 64 alone.
8. **Every node the same.** A producer, a node that follows, a node that
   replays, a node that works on the chain thread and the tester all run
   the same code (`remove_erased` in `src/index_threads.rs`). A trial run
   makes the removals too and keeps nothing.
9. **A node without index threads** (`PSINODE_INDEX_THREADS=off`) makes
   no removals and cannot follow a chain that has failed events.

Test: `erased_rows_are_removed_by_blocks_the_same_on_every_node`. 200
events fail in one block. 59 minutes later all are read. At 61 minutes a
transaction reads none of the 200 that are stored, and its block removes
64 (136 left). The next block fails an event of its own: it adds one row
and removes 66 (71 left). The next block's transaction reads the new row
past 70 erased ones by every range call, and the block removes 64 (7
left). A block with no transaction removes the last 6. The row that is
left is the new one. After every block the three `events` databases have
the same bytes, and the state checksum is the same, on: the producer; a
node that works on the chain thread; a node that follows; a node that was
stopped and started when 136 erased rows were still stored; and a node
that began on the rows a snapshot of that same block holds.

This is **in addition** to the record in the block. The record is what
makes nodes agree; the table is how a system service learns of it.

**In the block (PB-E11).** One byte that says what
a set bit means, `count` in 16 bits, little-endian, then one bit an event
for exactly `count` events, as 64-bit words, zero-compressed with the
packing of Cap'n Proto in the one form the page gives (`pack_record`,
`unpack_record`). No record when no event failed. The whole rule and the
sizes are in [The record's form](#the-records-form).

**Where in the block (PB-E-O7).** It is a section of the block of its
own: the member `failedEvents` of `Block`, the last one, optional
(`doc/consensus/header-v2.md`, section 10, M2 to M4). It is in no
transaction's subjective data. The header commits to it: the tree under
`trxHash` has a leaf for it after the last transaction's
(`doc/consensus/block-sections.md`, section 2). A block without a record
has the bytes, the header and the id of a block without the member.

- A block in which an index request failed has a record. Any other block
  has none, and that says that no event failed.
- **How a node that follows finds it.** It reads the section when it
  starts the block, before the block's first transaction. A section that
  is there must unpack as a record ("the block's record of failed events
  is not valid"). The bits are given to the index threads before any
  event is, so no event runs before its bit is known. At the join the
  record's count must be the number of index requests the block made
  ("the block's record of failed events does not match its index
  requests"). Replay and a tool read the same section.
- A node that follows refuses the block if the record is not in the one
  valid form, has a bit set past its count, has a count that is not the
  number of index requests the block made, or marks an event of a service
  that cannot fail (PB-E12). A block without a record in which an event
  fails is refused like any failure that is not marked.
- A node without index threads (a tool) still checks the form and the
  count.

## The join

`BlockContext::write_revision` begins with the join (PB-E6, PB-I3):

1. It closes every log of the block. A thread that had no event in the
   block is given the block now if it has work without one: thread 1 on a
   chain with a root service (`endBlock`), and any thread whose table of
   failed events has rows to remove.
2. It waits until each thread that was given the block has handed back its
   result: the tree of its `events` database, the events it counted and
   failed, the time it worked, and its root. Each thread, after its last
   event: `endBlock` (thread 1, root service), then the block's removals
   from the table of failed events.
3. It appends each thread's write log to the block's write log, for the
   block's state delta.
4. On the producer it packs the record of failed events and puts it in
   the block's section `failedEvents`.
5. Only then is the header computed: the root of the tree (the record's
   leaf is fed after the last transaction's), `trxHash`, the event root,
   the block id, the signature.
6. The status row, the block log entry and the `onBlock` callbacks follow
   as before.
7. The trees of the index threads are put into the block's state, the
   state is stored, and the block's delta is closed.

Before this branch the order was: header, id, signature, rows, `onBlock`,
then the history index on the chain thread.

- A block that is given up (its context is dropped) marks its logs
  abandoned. A thread stops at its next event, and what it built is
  dropped. Nothing was stored.
- **Sub-blocks** are not built in this node. The join is once a block. For
  sub-blocks the same steps 1 to 3 would run at each sub-block's close on
  the events published so far, without closing the logs: wait until each
  thread's `progress` reaches the sub-block's last event, then pack the
  bits of that range. `progress` exists for that and is not yet waited on.

## The root in the header

The owner, 2026-12-09: "the merkle index should be maintaining the tree
with every insert, native can read the root of the tree and store it in
the block header. I suppose it is probably more efficient to calculate the
tree once at the end of the block".

- One tree, one root. A chain names one root service in
  `IndexConfigRow::eventRootService`. There is no root for each thread and no
  combined root.
- The root service reports its root with `indexSetRoot(root)`, 32 bytes.
  It may do so at every event (the tree kept with every insert) or once in
  `endBlock` (the tree computed at the end). The service chooses.
- The header's `eventMerkleRoot` is the last value the root service
  reported in the block. If it reported none, the root is 32 zero bytes.
  Nothing is carried from one block to the next.
- **Who may call `indexSetRoot(root: ptr, len: u32)`, exactly** (the
  checks in this order, `index_set_root` in `src/native_functions.rs`):

  | The caller | What happens |
  |---|---|
  | Any service outside an index thread (a transaction, a query, a callback) | The call fails: "a root is reported on an index thread only". In a transaction that fails the transaction |
  | A service running on thread 2 or 3 | First the host-call rule: `HOST_CALL` gas. Then the call fails: "only an index service that cannot fail reports a root". The event fails |
  | A service running on thread 1, `len` not 32 | The call fails: "a root is 32 bytes". The event fails (a failure of a service that cannot fail: logged, not marked) |
  | A service running on thread 1, the 32 bytes not inside its memory | The call fails. The same |
  | The chain's root service, on thread 1, in an event or in `endBlock` | The 32 bytes become the block's root so far |
  | Any other service on thread 1 | Nothing is kept. The call returns normally |

  "Running on thread 1" is the test the node makes, not the flag: the
  chain thread lets only flagged services be asked on thread 1, and the
  root service's `endBlock` runs there whether or not the account has the
  flag.
- **A failed event's root is taken back.** When an event of the root
  service fails, or its `endBlock` fails, the block's root is set back to
  what it was before that event or call began. So the header has the last
  root reported in an event (or `endBlock`) of the block that did not
  fail, and zero if there is none. Tests:
  `a_failed_event_leaves_the_root_as_it_was` (the second event of every
  instance reports and then fails: the header has the root of the event
  before; every event fails: zero; a block with no event: zero),
  `an_end_of_block_that_fails_leaves_the_root_as_it_was`.
- A chain that names no root service is unchanged: the header's root is
  what `transact` wrote to the status row. So the services on head work
  until the merkle service is rewritten.
- A node that follows computes the header itself. Another root is another
  block id, and the block is refused.

Details and tests: [The end-of-block call](#the-end-of-block-call-built).

## Running the same work on the chain thread

`PSINODE_INDEX_THREADS` is read when the node opens its database.

| Value | |
|---|---|
| `threads` (default) | As above |
| `inline` | The index requests run on the chain thread, at the join. The history index runs on the chain thread after the block is complete, as before. Phase 1 of events.md |
| `off` | No index threads. History as before. Index requests are numbered and recorded as not failed, and nothing indexes them |

The tests hold `threads` and `inline` to the same block ids, the same
record and the same rows in every `events` database, on the producer and on
a node that follows (PB-E15).

## The tester (`psitestr`) (BUILT)

Service tests run on the tester (`rust/node/psitest`). A test chain now
indexes.

- **The node's own code, not a copy.** A test chain gets
  `IndexThreads::new(Spawn::Inline(..))`, the same object a node gets with
  `PSINODE_INDEX_THREADS=inline`, and its blocks are marked as blocks of
  the chain. That is all the tester adds (`psitest-chain/src/chain.rs`, about 30
  lines). Everything else is `psinode-native`.
- **When.** At `finishBlock`, before the header is closed. Not while the
  block is built.
- **What a test chain therefore does, as a node does:**
  - an event goes to the `events` database of the thread its request
    named: the two handles its service starts with are of that database;
  - threads 2 and 3 count gas; thread 1 does not;
  - a failed event is in the block's record and in the table of failed
    events under account 0, and a block removes erased rows of that
    table;
  - the limits and the root service come from `IndexConfigRow`, read at
    the start of each block;
  - the root service's `endBlock` runs in every block and the header has
    its root;
  - the flag and the code of a service are the parent block's;
  - a service in a transaction reads an `events` database as the block
    before left it.
- **A test reads the databases by number.** The tester's `kvGet`,
  `kvGreaterEqual`, `kvLessThan` and `kvMax` take 17, 18 and 19
  (`16 + thread`). The tester's `kvPut` and `kvRemove` refuse them: only
  an index service writes there.
- **A test names the root service or sets the limits** by writing the row
  `IndexConfigRow` to `native` with the tester's `kvPut` and
  `commitState`, between blocks. (The tester's own writes are not checked
  as a service's are.) It holds from the next block.
- **The history index** is as before in the tester (`x-index`, after the
  block).
- **Not in the tester:** trial runs, the producer's budget and
  postponement (it has no queue), and threads. The blocks and the
  databases do not depend on them.

Tests, in `psitest/tests/index.rs`, each a test module that uses only the
tester's host functions:

- `a_block_of_a_test_chain_is_indexed`: rows under each service's account
  in the thread's database and none in `service`; a read by number
  between blocks; a transaction's read is the block before; failed rows
  and records.
- `a_test_chain_has_a_root_service_and_the_limits`: the header's root in
  the block after the row is written, in a block without a transaction
  and in a block whose only transaction was refused; a limit of 0 refuses
  a transaction.
- `a_service_built_with_the_library_is_indexed_on_a_test_chain`
  (ignored by default; needs the built `rust/test_indexer`).

The test services are shared with the node's tests
(`psinode-native/tests/common/index_services.rs`).

## Snapshots and the signed state checksum (BUILT)

The owner, 2026-12-09: "Add the events databases to the signed state
checksum, yes".

A node joined by snapshot must have the root service's rows (merkle's
tree): they feed every later root. So a snapshot carries `events1` to
`events3`, and the checksum producers sign covers them.

**The checksum** (`psibase::StateChecksum`, `rust/psibase/src/native_tables.rs`).

| | |
|---|---|
| Form | `{ serviceRoot, nativeRoot, eventsRoots: optional { events1, events2, events3 } }`. One more member at the end. `EventsRoots` is three roots of 32 bytes, in the order of index threads 1 to 3, a fixed 96 bytes |
| A root | The `KvMerkle` root of every row of the database in key order: the same computation as `serviceRoot` and `nativeRoot` (`hash_events`, beside `hash_database` in `src/fork_db.rs`) |
| Absent | When all three databases have no row. Then the checksum is the 65 bytes it was (one byte `40` hex = 64, the size of the fixed part; then the two roots). A chain that makes no index request signs what it signed before |
| Present | When any of the three has a row. All three roots are then there; an empty database's root is 32 zero bytes. 162 bytes: one byte `41` hex = 65 (the fixed part: two roots and a one-byte offset), the two roots, the offset `41` hex = 65, the three roots |
| One form only | Three empty roots written out is refused wherever a checksum is taken from outside ("State checksum is not in its one form", "Snapshot checksum is not in its one form"). `StateChecksum::is_canonical` |
| With header v2 | The checksum has one more member after `eventsRoots`: `headDelta`, what names the state delta of the block (`doc/consensus/state-deltas.md`, section 6a, with the four packed forms). Every checksum a node signs has it, so the byte counts above are those of a checksum without it (a tester's chain): on a node's chain they are 107 and 203 |
| `events0` (`writeOnly`) | **Not covered.** It is not the same on every node (the history index is node-local), and nothing of a node's own is in a snapshot. One kind of row there is NOT a node's own and is in a snapshot file: the bytes of the chunks the state names in the file store's replicated tier (gofractally/psibase#3522). A node that followed the chain from its first block, or was started from an image, holds them all. They need no root of their own: each is named, by its hash, in a row of `service`, which is covered (`psinode/SNAPSHOT-AND-BLOCKLOG.md`, "Rows of 1"). A snapshot from a peer and a state delta carry none of them yet, so a node that joined by either does not hold them |
| Rows of the table of failed events | Rows like any other. An erased row is state until the block that removes it ([the removal rule](#the-table-of-failed-events)), the same block on every node, so the root needs no special case. A node that joins has the erased rows the chain still holds, reads through the same filter, and removes them in the same blocks |
| Vectors | `state-checksum`, `state-checksum-refused` and `events-root` in `tests/data/index-bytes-vectors.txt` |
| What is signed | As before: `sha256` of the packed checksum, after 4 fixed bytes (`StateSignatureInfo`) |

**The two paths.** Both carry the rows and check them against the signed
root. Any other database number is still refused.

- **File** (`psinode/src/create_snapshot.rs`, `load_snapshot.rs`). The
  rows of 17, 18, 19 come after the block proofs (4) and before the node's
  own rows (65): rising numbers, as the file requires. A database without
  a row writes nothing, so a chain without index requests has the file it
  had. Loading empties the three databases first, computes the three
  roots from the rows it reads and refuses the file if the checksum in
  the footer differs ("Snapshot checksum failed").
- **Between nodes** (`src/fork_db_snapshot.rs`). `SnapshotSender` goes on
  from `native` to each `events` database that has a row.
  `SnapshotLoader` takes parts of 17, 18 and 19. A database no part came
  for is taken as empty; what is missing shows in the checksum. After the
  signatures are checked the node computes the checksum of what it was
  given and refuses the snapshot if it differs ("State checksum does not
  match").
- A node that does not know index requests cannot take a snapshot of a
  chain that has them (a database number it refuses, a checksum form it
  does not know). On a chain without them a snapshot is what it is on
  head.

**Not in a snapshot:** a service's instance (memory, handles). It is made
again at the start of each block.

**State deltas** carry the three databases too:
[With header v2](#with-header-v2).

**Tests.**

- `the_events_roots_are_there_only_when_there_is_a_row`
  (`rust/psibase/src/snapshot.rs`): absent when empty and then the old
  bytes; the 162 bytes when present; the form that is not canonical.
- `the_state_checksum_and_a_snapshot_cover_the_events_databases`
  (`tests/index_threads.rs`): no member before anything is indexed; then
  the three roots, the same on threads and on the chain thread; an erased
  row that is still stored is in the checksum and in what is sent, like
  any row; a chain without index requests sends `service` and `native`
  only.
- `erased_rows_are_removed_by_blocks_the_same_on_every_node`: a node that
  begins on the rows a snapshot holds, 136 erased rows among them, has
  the producer's bytes and checksum after every later block.
- `a_snapshot_through_the_loader_brings_the_events_databases`
  (`../psinode/tests/light_records.rs`): **a join through the loader a
  peer's parts go through, in one process, without a live chain.** A new
  node is given the headers a snapshot comes with, then parts through
  `start_snapshot`, `add_to_snapshot` and `apply_snapshot`: `service`,
  `native`, `events1` (two rows) and `events3` (a row of the table of
  failed events and a row of 300 bytes); `events2` is empty and has no
  part. The node ends at the snapshot's block with those rows in its head
  state, also after it is stopped and started, and the checksum of its
  head state is the signed one (with `eventsRoots`; the two other roots
  are those of the same join without the parts). Refused, with the node
  left where it was and no row kept: a row whose value is not the signed
  one, a row more, a row less, a database that was signed and did not
  come, rows in a database the signed checksum has as empty, rows under a
  checksum signed without them ("State checksum does not match"); half a
  database ("Incomplete snapshot"); the same part twice ("Snapshot parts
  overlap"); a part of database 16, 20, `subjective` or the block log
  ("Wrong database in snapshot"). **What it does not test:** a signature.
  The chain of that file is scripted, not executed, and its producers
  have no key, so the loader's check there is that the checksum it
  computes over the rows is the one it was handed as signed. That a
  checkpoint is signed by producers' keys and verified is the live run's.
- **Live** (`../psinode/live/index_requests_live.py`, steps 8 to 10;
  2026-12-09, run again after the checksum and snapshots came to cover
  plain state; load average 18 at the start and 26 at the end, so no
  timings; release build; the services of the 6 December C++ build). All
  41 checks of the script held.
  - A producer with a root service and index events; `setSnapTime(1)`.
    A node that followed is stopped and `psinoder-create-snapshot`
    makes a file of its directory (block 79, 1 signature; 2, 42 and 122
    rows of databases 17, 18, 19 in it).
  - The file with one bit of a row of `events1` changed is refused by
    `psinoder-load-snapshot`: "Snapshot checksum failed".
  - `psinoder-load-snapshot` loads the file into an empty directory
    ("Verified signature") and a node starts there.
  - An empty node whose only peer is that node is sent the snapshot over
    p2p (1 header, 44 parts, 4,938 rows: `service`, `native` and the
    three).
  - Ten more transactions follow. The producer, the node that followed
    from the start, the node loaded from the file and the node that was
    sent the snapshot all end at block 95 with the same id, the same
    rows in all three databases (2, 52 and 152) and the root service's
    root in the header. The two joined nodes could not have followed
    otherwise: the header's root after the snapshot depends on the root
    service's rows in it.
  - **A query over HTTP reads the index** (step 9). `idxquery` is a
    **test-only** privileged service, registered with the service `http`
    as the server of its subdomain. It opens 17, 18 and 19 by number,
    read only, and answers with four counts. No packaged service serves
    a query from the index yet, and the real `db` service does not open
    17 to 19, so an ordinary service cannot do this today. `GET
    http://idxquery.<host>/counts` on the node that followed, the node
    loaded from the file and the node that was sent the snapshot, at the
    last head: the same 16 bytes on each (50 events and 46 blocks ended
    for the root service, 50 for `idxb`, 50 for `idxa`), and they are
    the rows a dump of the three databases holds.
  - **Tools** (step 10). `psinoder-verify-store` reads the store of
    each of the five stopped nodes ("The store is whole"). `psinode-replay`
    executes the 78 blocks of a snapshot file made with `--blocks` from an
    empty store, index requests included: the signed checksum is equal,
    and so is every row (4,590 of `service`, 182 of `native`, 2, 42 and
    122 of databases 17, 18, 19).
  - No row was an hour old in the run: the removal of erased rows is not
    exercised live. Its test is in one process
    (`erased_rows_are_removed_by_blocks_the_same_on_every_node`), and
    block 6 of `index-block-vectors.txt` records one.
- **Not tested:** a changed part in the transfer between two live nodes
  (in one process: `a_snapshot_through_the_loader_brings_the_events_databases`,
  above). A file round trip without a live chain: a file needs a
  checkpoint that producers signed, so the live run is that test.

## The service library: the native layer (BUILT)

In `rust/psibase` (`src/index_event.rs`, `src/native_raw.rs`,
`src/package.rs`). The calls and the shapes only. psibase-ea's builder
writes the service macros on top.

| In the library | |
|---|---|
| `index_event(gas, thread, service, key, value) -> u32` | `indexEvent` with a value. Returns the event's number in its block |
| `index_tombstone(gas, thread, service, key) -> u32` | `indexEvent` with flag bit 0 (`INDEX_TOMBSTONE`) and no value |
| `index_set_root(root: &Checksum256)` | `indexSetRoot`, 32 bytes |
| `index_gas_stated() -> u64` | `indexGasStated` |
| `native_raw::indexEvent`, `indexSetRoot`, `indexGasStated` | The three imports, with the node's wasm types |
| `IndexArgs { emitter, key, value: Option<bytes>, eventNum, gas, blockNum, blockTime }` | The arguments of the action `index` (`INDEX_ACTION`, `index_method()`), in this order |
| `EndBlockArgs { blockNum, blockTime }` | The arguments of the action `endBlock` (`END_BLOCK_ACTION`, `end_block_method()`) |
| `CANNOT_FAIL_INDEX_THREAD` (1), `INDEX_THREADS` ([2, 3]), `MAX_INDEX_KEY` (64), `MAX_CANNOT_FAIL_EVENT_VALUE` (1,024) | Constants |
| `DbId::events(thread)`, `DbId::events_thread()` | `16 + thread`, for a reader outside (already there) |
| `IndexConfigRow`, `index_config_key()`, `INDEX_CONFIG_TABLE` (24) | The settings row (already there) |
| `FailedIndexEventRow`, `failed_index_event_key`, `failed_index_event_prefix` | The table of failed events (already there) |
| `"indexCannotFail"` in a package's service flags | `CodeRow::INDEX_CANNOT_FAIL` (`1 << 4`) |

- **One definition of the shapes.** The node packs the two actions'
  arguments from `IndexArgs` and `EndBlockArgs`
  (`the_shapes_are_the_lists_the_node_packs`). Vectors: `index-action`
  and `end-block-action` in `tests/data/index-bytes-vectors.txt`.
- **How a service declares the actions.** As ordinary actions with those
  arguments: `fn index(emitter, key, value: Option<Vec<u8>>, eventNum,
  gas, blockNum, blockTime)` and `fn endBlock(blockNum, blockTime)`.
  `rust/test_indexer` does the first.
- **The flag in a package.** A service's `flags` in the package metadata
  (`[package.metadata.psibase] flags = ["indexCannotFail"]`, which becomes
  `meta.json`) may name `indexCannotFail`. The installer then adds
  `setcode::setFlags(account, flags)` to the installation, as it does for
  `isPrivileged`. `setFlags` is `setcode`'s own to call, so installing
  such a package needs the same authority as a privileged one. At boot the
  flag goes into the genesis service. A node-local package may not name it
  (refused, "Invalid service flags").
- **`rust/test_indexer` uses the wrapper** (`ask` calls `index_event`).
  Its wasm imports `env.indexEvent` with the node's type and is admitted
  when deployed. No test calls `ask`: the test chains' `transact` runs no
  action.
- **Not done here** (the builder's): macros for an index service, a
  typed emitter, the tester's own polyfill for the three calls (a test
  module that reaches one of them directly has no local copy to bind).

## The native surface

| | |
|---|---|
| `indexEvent(gas: u64, thread: u32, service: u64, key: ptr, keyLen: u32, value: ptr, valueLen: u32, flags: u32) -> u32` | Wasm type `(i64 i32 i64 i32 i32 i32 i32 i32) -> i32`. Transaction and trial run only |
| `indexSetRoot(root: ptr, len: u32)` | Wasm type `(i32 i32) -> ()`. Succeeds only for a service running on thread 1 with `len` 32; kept only when the caller is the chain's root service. Every case: [The root in the header](#the-root-in-the-header) |
| `indexGasStated() -> u64` | Wasm type `() -> i64`. In a transaction, by a privileged service. The gas the transaction's `indexEvent` calls have stated so far |
| `sha256(data: ptr, len: u32, out: ptr)` | Wasm type `(i32 i32 i32) -> ()`. In every kind of run, by any service. The SHA-256 of the input, 32 bytes at `out` ([The sha256 host call](#the-sha256-host-call-built)) |
| `kvOpen(17 \| 18 \| 19, prefix, read)` | Outside an index thread, by a privileged service, anywhere but a proof. `16 + thread`. A write mode is refused. On an index thread `kvOpen` is refused for everyone |
| Handles 0 and 1, which every service starts with | On an index thread: of the thread's `events` database ([The standard database](#the-standard-database-of-an-index-service-built)). `call` is refused there |
| Action `endBlock(blockNum, blockTime)` on the root service | Sender 0, every block |
| `IndexConfigRow` | Native database, table 24: the two limits of thread 1 and the root service ([the row](#the-cannot-fail-thread), rule 5) |
| Action `index` on the index service | Arguments above. Sender 0 |
| `CodeRow::INDEX_CANNOT_FAIL` | `1 << 4` in the code row's flags |
| `FailedIndexEventRow`, under account 0 in each `events` database | Written and removed by the node only ([the table](#the-table-of-failed-events)) |
| `StateChecksum::eventsRoots` | [Snapshots](#snapshots-and-the-signed-state-checksum-built) |
| The record of failed events | The block's section `failedEvents` ([the form](#the-records-form); its place: `doc/consensus/header-v2.md`, section 10) |
| Admission | A module that imports `indexEvent`, `indexSetRoot`, `indexGasStated` or `sha256` is admitted (`psizam::admission::HOST_FUNCTIONS`, the C++ node's `PSIBASE_NATIVE_HOST_FUNCTIONS`, where the four are the last entries) |

## Vectors

Files a second implementation runs or reads. Plain lines, fields
separated by a tab, bytes and modules in hexadecimal. Each is written
again from the code by the test named, which fails when the file and the
node differ. Paths are under `rust/node/`.

| File | What it pins | Test (and how it is written again) |
|---|---|---|
| `psizam/tests/engine-data/gas-vectors.txt` | The engine's gas: one gas an operator, one a byte of `memory.fill` and `memory.copy`, `memory.grow` granted and refused, `call_indirect`, nested calls, a loop; where the engine looks at the gas left (every amount within 24 of what a call uses); one module for each kind of trap, a recursion without end among them. **The stack:** for a function with a small frame and one with a large frame, the deepest recursion that ends on a stack of 1,048,576 bytes and the first that fails (37,448 and 37,449; 11,396 and 11,397), with ample gas: these lines pin how many bytes of stack a frame counts. 326 lines, 19 modules. A line: name, module, export (one i32 parameter), argument, gas given, `ends` or `fails`, gas left | `gas_vectors` in `psizam/src/engine/config.rs` (`cargo test -p psizam --features engine --lib gas_vectors`; `PSIZAM_WRITE_GAS_VECTORS=1`) |
| `psinode-native/tests/data/index-event-vectors.txt` | Index events as an index thread runs them: a case is the events of one block for one service. For each event: thread, the code under the service's account, key, value, gas stated, `ends` / `fails` / `node`, gas used. 185 lines: the gas of each allowed host function with its bytes; the least gas each case ends with and one less; who pays for `start`; data segments; every way an event fails ([the closed list](#how-an-event-fails-the-closed-list)); thread 1, where nothing is counted. Its head says what is fixed (accounts, block number, block time, empty databases) | `index_event_vectors` in `psinode-native/tests/index_vectors.rs` (`PSINODE_WRITE_INDEX_VECTORS=1`) |
| `psinode-native/tests/data/index-bytes-vectors.txt` | Bytes. `record`: the block's record for (count, failed set), with none, one, all but one, all, every other, and 65,535 events; `record-refused`: 15 records a node refuses. `failed-key`, `failed-row` (with a value, an empty value, a tombstone). `index-config-key`, `index-config` (the default row first). `state-checksum` (member absent and present), `state-checksum-refused`, `events-root` (the root of a small fixed set of rows, and of none). `method`, `index-action`, `end-block-action` (the packed actions the node makes). `sha256`, `sha256-repeat`: known answers of the host function `sha256` (13 inputs). Its head gives each line's fields | `index_bytes_vectors`, the same file and variable |
| `psinode-native/tests/data/index-block-vectors.txt` | **A chain of five whole blocks with index requests.** For each block: its id and its bytes (`psibase::Block`, packed); the header's time, `previous`, `trxHash` and `eventMerkleRoot`; the record (count, failed events); every row of databases 17, 18 and 19 after it; the packed state checksum after it. Block 2 is the genesis block and carries every service's code, so a node that starts empty and applies the five blocks needs nothing else. Block 3: three transactions, twelve requests, three fail; the first transaction names the root service. Block 4: the header has the root service's root. Block 5: no transaction, the root service still ends the block. Block 6: 61 minutes later; the five rows of failed events of blocks 3 and 4 are erased and the block removes them, and adds its own. The services are the test's (hand-written modules; `transact` is the test's own and does only this), not the chain's packages. Its head says the rest | `recorded_blocks_vectors` in `psinode-native/tests/index_threads.rs` (`PSINODE_WRITE_INDEX_VECTORS=1`). It produces the blocks, compares them with the file, then applies the file's own bytes to a node on threads and a node on the chain thread and compares every line |
| `psinode-native/tests/data/index-refusal-vectors.txt` | **Which `indexEvent` calls are refused.** 147 calls, 74 refused. A `call` line is one call and what the block holds, 15 fields: `call`; the thread; the flags of the target's `CodeRow` in the parent block's state (`-`: no row; bit 4, 16, is `indexCannotFail`); the gas; the key's length; the value's length; the call's flags argument; the index requests the block holds before the call, and how many of them this transaction made; the same two counts for thread 1; `maxCannotFailEventsPerTransaction` and `maxCannotFailEventsPerBlock` in force; `accept` or `refuse` on a node that executes the transaction (**consensus**); `accept`, `refuse` or `postpone` on a node that builds the block (not consensus). After `#`: the Rust node's error, which is not consensus, as the order of the checks is not. Sections: the thread (0, 4 and up refused); thread 1 takes the services with the flag and threads 2 and 3 the others; gas 0 on thread 1, any on 2 and 3; a key of 64 bytes; a value of 2,591 bytes, 1,024 on thread 1, held for a tombstone too; the flags argument; 65,535 requests a block; 7 a transaction to thread 1 and other configured numbers; 1,000 a block and other configured numbers; a transaction over the block's limit alone. A `code` line is the flag itself: `row` (flags, the packed `CodeRow`: the row keeps the bit, and the node refuses no row for a flag), `running` (the mask of the flags a chain or a local service's code runs with: the bit is in neither), `name` (the flag's name in a package). The file's head has all of this and what is not in it (a call outside a transaction is always refused). `index-block-vectors.txt` has the accepting side in whole blocks and no refused call | `index_refusal_vectors` in `psinode-native/tests/index_threads.rs`. The cases and their outcomes are written by hand and the test holds the node to them; `PSINODE_WRITE_INDEX_VECTORS=1` writes only the error texts and the rows' bytes |

What no file pins, and where it is instead:

| | |
|---|---|
| The removal of erased rows past one block | Block 6 of `index-block-vectors.txt` removes five rows. The cap (a table that takes several blocks to empty) is in the rule and its test ([The table of failed events](#the-table-of-failed-events)); no file |
| A block a node refuses (a record that does not match, an event that fails unmarked) | Tests of `tests/index_threads.rs`; the refused records' bytes are in `index-bytes-vectors.txt` |
| An `indexEvent` call outside a transaction (a query, a callback, an index thread) | Always refused. Tests only. Every other refusal of `indexEvent` and the limits of thread 1 are in `index-refusal-vectors.txt` |
| Trial runs, the budget, postponement, what the node shows | Not consensus. No vectors on purpose |

## With header v2

**BUILT** on branch `claude/rs-index-v2`: index threads and header v2
(block sections, state deltas) in one node.

Owner, 2026-12-09: "together, index databases are just state their deltas
need streamed like all other state." The two land together. The owner is
leaving the C++ code base behind until the Rust node is stable, so no C++
twin is waited for.

The rule for where the two meet is in the consensus pages, not here:

- `doc/consensus/header-v2.md`, section 10, M1 to M5: the join comes
  first; the record of failed events is the block section `failedEvents`;
  the tree under `trxHash` has its leaf; its place in the stored block, in
  `BlockPartsMessage` and in a block without proofs; the order of the
  checks.
- `doc/consensus/state-deltas.md`, section 14: the events databases in a
  state delta.

What that means here:

| Question the C++ agent raised | Answer |
|---|---|
| Where the record of failed events goes | Its own section, the last member of `Block`. Present exactly when an index request of the block failed. The producer writes it at the join |
| What commits to it | The tree under `trxHash`: after the last transaction's leaf, the leaf `SHA-256( 02 ‖ the record )`. No header member was added. A block without the section hashes as before |
| Replay and "unread subjective data" | The record is in no transaction's subjective data. Every transaction must have read every entry it has, as before index threads |
| The order of closing | The join is the first thing `write_revision` does. `trxHash`, `eventMerkleRoot`, the id and the signature come after it |
| Deltas of the `events` databases | Delta databases 3, 4, 5 are `events1`, `events2`, `events3`. The records are ordinary: puts, parts and removes. The removals of erased rows are remove records |
| `events0` in a delta | Number 2 stays defined and unused: `events0` is the history index, each node's own. A node refuses to apply a delta that holds it |
| When the threads' writes enter the write log | Each thread logs its own writes while it works (a failed event's are cut with its database transaction). The chain thread appends the logs to the block's write log after the join, before the delta is closed |
| `eventsRoots` in the signed checksum | Stays. A root is over a whole database, a delta over one block's changes: neither gives the other. Nothing was removed |

**Tests.**

- `a_node_built_from_deltas_has_the_same_events_databases`
  (`tests/index_threads.rs`). Two chains: one fills the table of failed
  events with 200 rows and removes them an hour later; one has events on
  all three threads. For every block: the producer on index threads, a
  node that does the index work on the chain thread, and a follower make
  the same delta bytes; the header of the next block names it; the delta
  holds exactly the rows the block changed in the three databases (new
  rows, changed rows, 200 remove records). A node built from the deltas
  alone holds the same three databases and the same state checksum
  (`eventsRoots` included) as the producer, and as a node loaded from a
  snapshot of the same block. It then runs the next block on its index
  threads and reaches the same id.
- `a_block_whose_record_is_not_valid_is_refused`: the same cases as
  before, with the record in the section.
- `doc/consensus/vectors/block-sections.json`, member `failedEvents`,
  read by `rust/node/psinode-net/tests/block_sections.rs`: the hash
  preimage, `trxHash`, the id, the block with and without proofs, the
  stored row (a fourth part), the `BlockPartsMessage` frames, three rows
  that are refused.
- `recorded_blocks_vectors`: `tests/data/index-block-vectors.txt` was
  written again (the blocks have the new header and the section).


## Failure, forks, restart, catch-up

| Case | Handled | How |
|---|---|---|
| A service fails or runs out of its gas on an event | Yes | Writes undone, instance dropped, bit set, a row in the table of failed events, block goes on. Tested, with a service that never ends. Every way: [How an event fails](#how-an-event-fails-the-closed-list) |
| An event fails on a node that follows and the record does not mark it | Yes | The block is refused on that node. Tested |
| Replay gives what production gave | Yes | The record is followed. Tested: same ids and same rows on a producer, a follower on threads and a follower on the chain thread |
| A producer marks an event that would have fit | Yes | Every node follows it (PB-E-O12). Tested |
| Fork switch | Yes | The parts are under each block's id. Tested with two blocks on one parent |
| A block given up mid-way | Yes | Tested |
| Restart mid-block | Yes | Nothing of the block was stored; the parts of finished blocks are read back from their entries. The read-back is tested; a kill of a live node is not |
| Catch-up | By construction | The parts are in the state the run carries. Not tested live |
| A thread that cannot start (no storage session) | The block fails on that node | For index requests: the node's index would differ from every other node's. For the history index: logged once, the block goes on, as before |
| A node that joins by snapshot | Yes | The snapshot carries `events1` to `events3` and the signed checksum covers them ([Snapshots](#snapshots-and-the-signed-state-checksum-built)). Tested live, and in one process through the loader a peer's parts go through |
| A node that joins by state deltas | Built | [With header v2](#with-header-v2) |
| `psitest` | Yes | A test chain indexes with the node's code ([The tester](#the-tester-psitestr-built)) |
| `--dump-state` | Yes | With `--dump-dbs` it writes the rows of 17, 18 and 19; the live script compares nodes with it. Without `--dump-dbs` it writes `service` and `native` only (0 and 2), as before: say 17,18,19 to have them |
| `psinoder-verify-store` | Yes (fixed 2026-12-09) | It read `service`, `writeOnly`, `native`, the block log, the proofs and `prevAuthServices` of every stored state, and not 17 to 19. Now it reads them too. Run live on five stopped nodes with index rows |
| `psinode-replay` | Yes (fixed 2026-12-09) | It had no index threads: it would not have run the events, so on a chain with index requests its checksum lacked `eventsRoots` and its rows of 17 to 19 were none. Now it runs them on its thread, as a node with `PSINODE_INDEX_THREADS=inline`; a state dump's databases 17 to 19 are compared (16 is not: node-local); the report of a checksum that differs shows the three roots. Run live: see [Live nodes](#live-nodes) |
| `psinoder-create-snapshot`, `psinoder-load-snapshot` | Yes | Since the checksum covers the three ([Snapshots](#snapshots-and-the-signed-state-checksum-built)) |
| `psinoder-truncate-block-log` | Nothing to do | It rewrites the block log and proof rows of stored states only. Read, not run on a store with index rows |
| The difftest tools (`psinode-difftest`: capture, `SnapshotFile`) | Nothing to do | A capture is frames; a snapshot file is read row by row with the database's number, whatever it is; the footer's checksum is the struct with `eventsRoots` |
| Table 24 of `native` (`IndexConfigRow`) | Nothing to do | It is a row of `native`: every tool that walks `native` carries it as bytes (snapshot, dump, checksum, replay's row comparison). No tool reads its fields |

## Limits: gas, budget, postponement (owner, 2026-12-08)

This section is the owner's design of 2026-12-08 for limiting index events,
with what is built of it. Each item is marked **BUILT** or **NOT BUILT**.
Words in quotation marks are the owner's.

### The rules

| # | Rule | State |
|---|---|---|
| 1 | Every event has a gas limit, set by the service that emits it, in `indexEvent(gas, ...)`. "your service needs to hard code the upper limit and everyone pays it." The producer sets no limit | **BUILT**: `gas` is the limit the index thread gives the engine. No node adds or removes any |
| 2 | An event fails only by what it does: an abort, a trap, or out of its gas. "All events must fail objectively, not subjectively - producers cannot unilaterally alter consensus within a transaction." "index threads must run through until gas runs out.. correct." | **BUILT**: no clock stops an event on any node. See [What is built](#what-is-built-steps-a-and-b) |
| 2a | The block's record of failed events stays. "Producer always logs the failed index (either fail list, bitset, or success list depending on size)". Every node runs every event and compares | **BUILT** as a check in both directions. The form: **BUILT** as one coder with two meanings, and no record when nothing failed, see [The record's form](#the-records-form) |
| 3 | "the producers wall clock stop still remains, it cancels the active transaction and any events it emitted, indexers cannot see any events until a transaction is committed." | **BUILT** and tested: a transaction that the producer's clock stops after it made three index requests leaves nothing on any index thread |
| 4 | "event processing threads cannot call other services, and can only read/write their own database." | **BUILT**: every call of an index service fails the event, the one to `db` too ("an index service cannot call another service"). Tested |
| 5 | "the virtual server needs to charge based on estimate gas when indexEvent(gas...) so the total cost of gas is billed like CPU." "the user is always billed the upper estimate." | **The node side is BUILT** (`indexGasStated`); the service side and the C++ twin are not. See [Billing](#billing-where-the-hand-over-is-step-e-the-node-side-is-built-the-service-side-is-not) |
| 6 | The node's trial run of a transaction also runs its events, one after another on one worker, and records for each transaction and thread the gas used and the time | **BUILT** and tested, and seen on a live node: every thread that tries transactions runs them. See [Trial runs, records and the budget](#trial-runs-records-and-the-budget-steps-c-and-d) |
| 7 | The producer's budget for an index thread: time to the block's deadline, less a reserve (50 ms, configurable), less what is already admitted. A transaction whose events do not fit on every thread it uses is put off to the next block; nothing is recorded. The thread publishes real gas and time; the chain thread takes back the difference. "the producer still maintains its own subjective measure of gas per sec, per service and uses estimated wallclock remaining to soft-fail transaction that might blow past the limit regardless of the objective gas left." "basic principle, the producer attempts to use its own metrics to determine if it should 'soft abort' a transaction, the user is always billed the upper estimate." | **BUILT** and tested, and wired into the producer's loop. See the same section |
| 8 | "each indexer service gets a reputation for the variance in its runtime, and variance in its gas usage relative to dry-run estimate. We can track this subjectively, logging it in block summary." For each index service: ns a gas, variance of time, the ratio of real gas to trial gas and its variance. The budget charges the trial estimate widened by the variance, never more than the stated limit at the service's ns a gas (this last reading is the coordinator's, not the owner's words). One log line a block for each active service; shown under `/native/admin/perf` | **BUILT**: the record, the log line, and the member `indexThreads` of `GET /native/admin/perf` ([what the node shows](#trial-runs-records-and-the-budget-steps-c-and-d)) |
| 9 | A consensus cap on stated event gas for a thread in a block | **OPEN**. The coordinator's proposal. Not confirmed by the owner. Not built |
| 10 | "* merkle events cannot fail *... they are a special class, a trusted service, with a defined workload." "there is no gas estimate for merkles, and they run without gas metering." | **BUILT** (`CodeRow::INDEX_CANNOT_FAIL`): its events state no gas (`gas` must be 0), run in an engine that counts none, are never marked, and a record that marks one is refused. A trap in one: [The record of failed events](#the-record-of-failed-events) |
| 11 | "as a result there is a consensus budget of number merkle events per block, and all merkle events go to a single thread so that they do not compete with other threads. The problem we face is that the last transaction of a block could flood the merkle index... thus we have a max merkle event emit per transaction... configured by producers, defaulting to 7." | **BUILT** and tested. The block's limit is 1,000 and a value is at most 1,024 bytes ("1000 is fine. value size of 1024", 2026-12-09): [The cannot-fail thread](#the-cannot-fail-thread) |
| 12 | "failed events go into a simple fail table sorted by blocknum/the event number/data... and they are considered erased after 1 hour.. they can then be dropped." | **BUILT** and tested: the row holds the event's key and value, is erased one hour of block time after its block, and is then removed by a block, the same on every node. See [The table of failed events](#the-table-of-failed-events) |

### What is built (steps A and B)

**Gas is the engine's count of operators (step A).**

- The engine is wasmtime (the fork both nodes use). It has one
  deterministic meter: fuel (`Config::consume_fuel`). Gas here is fuel.
- The unit: one gas for each WebAssembly operator that runs. A loop turn of
  20 operators costs exactly 20 (tested). A bulk memory operation costs one
  gas a byte (`memory.fill` of n bytes: n + 6, tested). To the engine a
  call to a host function is one gas; the node charges an index service
  more for it
  ([Host calls](#host-calls-what-an-index-service-may-call-and-what-it-costs)).
- It has nothing of the clock in it. The same call uses the same gas every
  time (tested).
- **The definition** (accepted by the coordinator, 2026-12-08): gas is
  this engine's fuel, checked where this engine checks it. Both nodes run
  the same revision of the engine.
- **Where the engine looks.** It compares the gas left with zero only at
  the head of a loop and at the entry of a function. So a call can end
  with up to a few operators more than it was given. Where it looks is
  fixed by the module and the engine, so every node running this engine
  fails the same events.
- **Vectors.** `rust/node/psizam/tests/engine-data/gas-vectors.txt`, for
  the C++ twin to run. One vector a line, fields separated by a tab: a
  name, the module in hexadecimal, the export to call (one i32
  parameter), its argument, the gas given, `ends` or `fails`, and the gas
  left when it ends. 326 vectors under 19 names, of 18 modules (`grow` and
  `grow-refused` are one). Seven that end (a loop,
  nested calls, a bulk fill, a bulk copy, `memory.grow` that is granted
  and one that is refused, `call_indirect` in a loop): from no gas to
  more than enough, and every amount within 24 of what the call uses.
  Ten that trap, one for each kind of trap (`unreachable`, division by
  zero, integer overflow, a float that is no integer, memory read out of
  bounds, a fill out of bounds, `call_indirect` to null, with the wrong
  signature, and past the table, a recursion without end): they fail
  with any gas. Two for the stack (`stack-depth`,
  `stack-depth-wide-frame`): the argument is the depth of a recursion,
  the gas is ample, and `fails` is a stack overflow. Example: the
  loop uses 2,006 and ends from 2,002 up; the calls use 43 and end from
  40 up; `memory.grow` of 3 pages uses 6 and ends only from 7 up. The
  test `gas_vectors` (engine crate) holds the engine to the file.
- **The least gas a call ends with is not always the gas it uses.** It can
  be a few less (the engine does not look between two checks) or one more
  (where the engine looks, it wants some gas left, not none). The vectors
  give both numbers. An event of a service that does nothing uses 2 gas
  and needs 3.
- **Two kinds of engine in one process.** Index threads 1 to 3 run their
  services in engines made with `EngineOptions::metered()`
  (`WasmCache::metered`, `Runtimes::metered`). Every other execution
  (transactions, proofs, queries, thread 0) uses the engines it used
  before, unchanged. A compiled module of a metered engine has its own
  cache key (the field `fuel`); the key of an unmetered one is the bytes it
  always was. The compile path of consensus execution is not touched.
- **Cost of counting**, measured in release on a loop of 20,000,000 turns:
  not metered 19.1 ms, metered 19.0 ms. No difference that can be
  measured. Load average 7.3 / 8.4 / 9.6 (not a quiet machine).
- **Host calls are charged** (`src/index_gas.rs`: every constant and the
  rule for every host function are in that one file; they are consensus).
  See [Host calls](#host-calls-what-an-index-service-may-call-and-what-it-costs).
- **The C++ node** uses the same engine through psizam's shim. The shim
  does not turn fuel on. It would need the same setting and the same
  "set fuel before the call, read it after". With the same engine revision
  the count is then the same by construction. Not checked there.
- **PB-E13** ("two events that count gas differently") is the choice
  between this count (the design's fast way, gas.md PB-G7) and a count made
  by rewriting the module (the reference way). Only the first exists for
  this engine. So there is one way and nothing to choose.

**Conflict with `psibase/gas.md`.** PB-G1, PB-G4, PB-G5 and PB-G6 say gas
is the producer's own measure, is never counted on replay, and that an
outcome never depends on a node counting gas. Under rule 2 every node
counts the gas of every index event, on replay too, and the outcome
depends on it. One of the two has to change. The code follows rule 2.

**Objective failure (step B).**

| | |
|---|---|
| Every node runs every event (**decided**, the owner, 2026-12-09: "all nodes run the indexers (event processors)"; it is what was built) | With `gas` as its limit. Marked or not. The producer, a node that follows, a node that replays, and a node that does the work on the chain thread do the same |
| An event fails | In the ways listed in [How an event fails](#how-an-event-fails-the-closed-list), and no other |
| The producer | Sets the event's bit when it fails |
| Any other node | Compares. An event that fails here and is not marked: the block is refused ("event N of the block is not in its record of failed events and failed in index service S here"). An event that is marked and does not fail here: the block is refused ("the block's record of failed events marks event N and index service S indexed it here"). A producer cannot fail an event by its own word. Tested both ways |
| After a failed event | Its writes are undone, what it reported as root is taken back, its instance is dropped, its row is written to the table of failed events. On every node, by running it |
| A service that cannot fail | On thread 1, in an engine that counts no gas. A record that marks one of its events is refused. If it fails anyway: [The record of failed events](#the-record-of-failed-events) |
| Calls | `call` from an index service is refused before anything else is looked at. So an index service also cannot reach another service's database through a call |
| A node's own failure | A closed list: [A node's own failure](#a-nodes-own-failure-the-closed-list) |
| Thread 0 (the history index) | Not metered. It still runs under the node's watchdog. It takes no index requests, and nothing it does is in the record |
| A node without index threads (a tool) | Cannot run the events, so it cannot check the bits. It checks the record's form and count. Accepted by the coordinator; stated here so nobody takes a tool's replay for a check of the record. `psinode-replay` is not such a tool any more: since 2026-12-09 it runs the events on its thread and so checks the record, the checksum and the rows |

Tests (`tests/index_threads.rs`): `an_event_out_of_gas_fails_the_same_on_every_node`
(two endless events of 20,000,000 gas use 40,000,000 and some on the
producer, on a node that works on the chain thread and on a follower: the
same number on all three), `a_block_whose_record_is_not_valid_is_refused`
(a mark too many and a mark too few), `an_index_service_cannot_call_another_service`,
`only_an_applied_transaction_reaches_an_index_service` (with a
transaction the producer's clock stops), `a_failed_event_is_read_for_an_hour`,
`a_host_call_is_paid_in_gas`, `a_failure_of_the_node_is_not_the_events`.
In the engine crate: `gas_is_a_count_of_operators`, `gas_vectors`, and the
ignored `measure_gas`. Ignored here: `measure_host_calls`.

### How an event fails: the closed list

An event **fails** when the call of its action ends in an error that is
not the node's own. These are all the ways. Each is the same on every
node, because each follows from the block, the state of the block before
and the engine. The node's text is in quotation marks; it goes to this
node's log only. "Vector" names a case in
`tests/data/index-event-vectors.txt` (run by the test
`index_event_vectors`), or a module in the engine's `gas-vectors.txt`.

*The service is not there or cannot run* (checked when the event needs an
instance; the state read is the block before's):

| # | Way | Node's text | Vector |
|---|---|---|---|
| 1 | The account has no code row | "unknown service account: S" | `fails-no-such-account` |
| 2 | Its code hash is zero | "service account has no code" | `fails-account-without-code` |
| 3 | The row of the code itself is missing | "service code record is missing" | `fails-code-record-missing` |
| 4 | `vmType` is not 0, or `vmVersion` is not one the node runs | "vmType is not 0", "vmVersion is not supported" | `fails-vm-type-1` |
| 5 | The code is not a module the chain's limits admit (not wasm, an import that is not a host function, over a limit of `WasmConfigRow`) | the admission's text | `fails-code-that-is-not-wasm` |
| 6 | The module has no export `called`, or no export `start` | "no callable export named ..." | `fails-no-called-export`, `fails-no-start-export` |

*The code traps* (in the start function, in `start`, or in the action):

| # | Way | Vector |
|---|---|---|
| 7 | `unreachable` | `fails-trap-unreachable`, `fails-trap-in-start`, `fails-trap-in-start-function` |
| 8 | Integer division by zero | `fails-trap-divide-by-zero` |
| 9 | Integer overflow (`i32.div_s` of the least number by -1) | `fails-trap-integer-overflow` |
| 10 | A float that cannot be made an integer | engine: `trap-bad-conversion` |
| 11 | Memory read or written out of bounds, by an operator or a bulk operation | `fails-trap-memory-read-out-of-bounds`, `fails-trap-memory-write-out-of-bounds`, `fails-trap-fill-out-of-bounds` |
| 12 | `call_indirect` to a null entry, to a function of another signature, or past the table | `fails-trap-indirect-call-null`, `fails-trap-indirect-call-signature`, `fails-trap-table-out-of-bounds` |
| 13 | The stack is used up (more than the chain's `max_stack_bytes`, 1,048,576 by default) | `fails-trap-stack-overflow`; engine: `trap-stack-overflow`, and `stack-depth`, `stack-depth-wide-frame` (the deepest recursion that ends and the first that does not, for a small frame and a large one) |
| 14 | **Out of gas** (threads 2 and 3 only): the engine finds no gas left at the head of a loop, at the entry of a function or when the memory grows | `fails-out-of-gas`, `start-out-of-gas`, every case named `/short` |

*A host function ends the event:*

| # | Way | Node's text | Vector |
|---|---|---|---|
| 15 | `abortMessage` | the service's own text | `fails-abortMessage` |
| 16 | **Out of gas in a host call** (threads 2 and 3): the event has less gas left than the call's fixed charge or than its bytes. All its gas is gone | "the event is out of gas" | `fails-out-of-gas-in-a-host-call`, `fails-out-of-gas-in-sha256`, cases named `/short` |
| 17 | A host function an index service may not call ([the table](#host-calls-what-an-index-service-may-call-and-what-it-costs)) | "an index service cannot call NAME" | `fails-refused-NAME`, one for each of the 16 a chain service can import |
| 18 | `call`, whatever it names: `db::open` of its own rows, another service, itself, nothing. (One refusal comes before this one, on every thread and for every host function but `abortMessage`: a call made while the service's `psibase_alloc` runs is refused in the words "call was called while psibase_alloc runs") | "an index service cannot call another service" | `fails-call-db-open-of-its-own-rows`, `fails-call-another-service`, `fails-call-itself`, `fails-refused-call` |
| 19 to 22 | (The ways of the node's own answer to `db::open`: gone with it, gofractally/psibase#3406) | | |
| 23 | A database call with a handle that does not exist, or a write through a handle that only reads (handle 1) | the database's text | `fails-host-no-such-handle`, `fails-write-through-a-handle-to-read` |
| 24 | A key longer than the chain's `maxKeySize`, a handle whose whole prefix is, or a value longer than its `maxValueSize` | "key is too big", "value is too big" | `fails-host-key-too-long`, `fails-kvOpenAt-prefix-longer-than-maxKeySize` (`kvOpenAt-prefix-of-maxKeySize` ends), `fails-host-value-too-big` (8 MiB and a byte; `kvPut-value-of-maxValueSize`, 8 MiB exactly, ends) |
| 25 | A put or a remove under the prefix of the table of failed events | "the table of failed events is written by the node only" | None, and none can be: no handle a service has on an index thread reaches it to write (handle 0 is under the service's own account, which is not account 0; handle 1 only reads). The refusal is tested where a service does reach it, from a transaction in `events0`: `a_service_cannot_write_the_table_of_failed_events` ([The table of failed events](#the-table-of-failed-events)) |
| 26 | A pointer or a length a host function is given that is not inside the service's memory | the engine's text | `fails-host-pointer-out-of-memory`, `fails-host-getResult-out-of-memory`, the four `fails-host-sha256-...-out-of-memory` |
| 27 | More handles than `WasmConfigRow::MAX_HANDLES` (64) open at once, the two a service starts with included | the database's text | `fails-host-65-handles` (`kvOpenAt-to-64-handles` ends; so does `kvOpenAt-63-opens-one-closed`: a closed handle is free again) |
| 28 | `indexSetRoot` on thread 2 or 3, or on thread 1 with a length other than 32 | [The root in the header](#the-root-in-the-header) | `fails-indexSetRoot-on-a-thread-that-counts-gas`, `thread-1-fails-indexSetRoot-31-bytes` |

*What is not in the node's list because it is the service's own doing:*
an action the service does not have, arguments it cannot unpack, a rule of
its own. The node gives every action to the export `called`; a service
that refuses one does so with `abortMessage` or a trap (ways 7 and 15).
The node does not look at the method or the arguments.

*What is not a failure:* `memory.grow` past what a module may have
returns -1 and the event goes on (`memory-grow-refused`). A read that
finds nothing returns -1. `kvClose` of a handle, `importHandles` with
nothing to import.

**What follows a failure**, on every node: the event's database
transaction is dropped; the root it reported is taken back; its instance
is dropped; on threads 2 and 3 its bit is set (producer) or checked (any
other node) and its row is written to the table of failed events; on
thread 1 an error is logged and nothing is marked or written.

**A storage error is never the event's failure.** A database call that
ends in an error of the store (an I/O error, a damaged file, no room, a
write that was cancelled) ends the block on that node: it is in
[the node's list](#a-nodes-own-failure-the-closed-list), kinds 1 and 2.
Every way of this list that has "the database's text" is a refusal of
what the service asked (a handle it does not have, a key too long): the
store itself did not fail.

### A node's own failure: the closed list

`index_threads::is_node_failure`. These, and no other:

| # | Kind | When |
|---|---|---|
| 1 | `Error::StorageFull` | The store refused a write for lack of room |
| 2 | `Error::Storage` | Any other error of the storage layer under a database call: an I/O error (`Io`), an error of the storage engine such as a damaged file (`Engine`), a state the store should not be in (`Runtime`), a write that was cancelled (`Cancelled`). The owner's rule (coordinator, 2026-12-09): "a node with a bad disk must stop, not mark events failed and diverge". The mapping is in one place, `From<db::Error> for Error` in `src/error.rs`: every `db::Error::Storage` is this kind or kind 1; only `db::Error::Message` (the database's refusal of what the caller asked) is the caller's failure |
| 3 | `Error::Engine` | The engine could not make an instance (the module does not link, the pool has no free slot), or it reported something that is neither a trap, a host function's failure nor a missing export (the engine's `Instantiation` and `Engine` errors) |
| 4 | `Error::Timeout` | This node's clock. Nothing raises it for an index event: threads 1 to 3 have no watchdog |
| 5 | `Error::Deferred` | This node's queue. Nothing raises it for an index event |
| 6 | The thread could not begin the block at all: no context, no storage session, a thread that is gone | "index thread N could not run: ..."; it reaches the chain thread as `Error::Engine` (`index_threads::thread_failure`), as kinds 3 to 5 from a thread do |

Then: the thread stops, no event is marked, no row is written, and the
block is not valid **on this node**. A producer does not produce it. A
node that follows does not take it, and can take it later when the cause
is gone. Tested (`a_failure_of_the_node_is_not_the_events`) with an
engine failure put under an event, on threads and on the chain thread,
and with a failure of the store put under an event's `kvPut` (an I/O
error, by a test hook in the database, `Database::fail_next_put`): the
producer does not produce the block ("index thread 2 could not run: ...
the store failed"), marks nothing, and produces it when the store works
again; a node that follows refuses the block the same way and takes it
later. The same test holds each kind of storage error to the node's
list, and the database's own refusal (`Message`) to the event's. In the
vector file such an outcome would be the word `node`; no case has it (a
second implementation cannot be handed a broken disk by a file).

**What a node does with each kind when the block is one it received**
([issue 2500](https://github.com/gofractally/psibase/issues/2500);
`fork_db.rs`, `execute_block` and `execute_fork`). The rule is the same
for a failure on the chain thread (a transaction of the block, the
check of the block's signature in catch-up) and for one that comes back
from an index thread: the thread's error keeps its kind through the join
(`index_threads::thread_failure`; its text begins "index thread N could
not run:"), and the fork database reads the kind, never the text. None of
them marks the block invalid, puts it in `lastRejected`, or makes the
node try another fork: nothing is known about the block.

| Kind | The node |
|---|---|
| 1, no room | Stops, as before: the block is named in the log at severity `critical`, the run loop is left at the end of the turn, everything is stopped in order, the store is closed, exit status 1 (`psinode/src/storage_full.rs`). The block is executed after the restart with room |
| 2, another error of the store | **Stops the same way** (the owner's rule: a node with a bad disk must stop): `The store failed (<error>); block N ID: not executed. Stopping: a node whose store fails does not go on.` at severity `critical`, then `Stopped because the store failed; see the error above`, exit status 1. A producer stops the same way when the store fails under the block it is making, on the chain thread or under an index thread's write (`block N: not produced`), and when it fails under the start of a block (`block N: not started`; `doc/consensus/state-deltas.md`, section 1, rule 6: the one error of starting a block that is not tried again) |
| 3 to 6: the engine, the node's clock or queue, a thread that could not begin the block | **The block is left untaken.** The call ends with the head on the block before, and the node goes on (it answers peers, takes blocks that build on the untaken one into the fork database, and, if it is a producer, is one whose head is behind). The block is executed again: when a block that builds on it has arrived, a second after the last attempt at the soonest; and whether or not anything arrives, after 1 s, then 2 s, 4 s and so on, doubling up to 60 s (the schedule of a block that cannot be started, `doc/consensus/state-deltas.md`, section 1, rule 6). Never twice in one turn of the node's loop, and a call that comes sooner executes nothing. The block stays in the fork database, so it is not asked for again from peers. There is no count after which the block becomes invalid: an engine that fails every time on an admitted module is a defect of this node, to be seen in its status, not a reason to call a valid block invalid |

What is promised of the log and the status for kinds 3 to 6:

- the log has `block N ID: not executed, this node could not run it: <error>`
  at the first failure and then at the lengthening intervals above, each
  later line with `(<K> attempts failed in <S> s; the block is not invalid and is tried again)`;
  and `block N ID: executed, after <K> attempts failed in <S> s. The last error was: <error>`
  when it is taken;
- the node's status (`/native/admin/rs/status`) has
  `"blockNotExecuted": {"blockNum": N, "id": "<ID>", "error": "<the last error>", "since": <seconds since 1970 of the first failure>, "attempts": <K>}`
  while it lasts and `"blockNotExecuted": null` otherwise; `lastRejected`
  does not name the block. It lasts while the node waits for the block:
  when the head is at the block's height or above (it is then on another
  branch, and that covers a block the irreversible chain leaves out,
  which is never above the head) the member is `null` at once, no retry
  is asked for, and the log has one line that says so; the block need
  not have been pruned. If its branch becomes the best again it is
  executed as any block is, and a failure then is a new one.

A block whose signature cannot be checked for one of these causes when
the signatures of blocks taken on their hash links are settled
(`settle_signatures`) stays as it is, not settled, and is the block the
node could not take (`untaken`), with that block's waits: the check is
made again when the wait has passed and when a path through the block is
executed, and nothing its header asks for is done before; the blocks that
came after it wait behind it. A block the store had no room for there is
dropped without a mark and comes again from a peer. For kind 2 the node
stops there too, and also when the store fails under the check
of the signature of a block as it arrives (`insert`; `block N ID: its
signature was not checked`). At arrival the other kinds are classified
too (`insert`): where the engine could not run the check, or it timed
out or was deferred, the block is taken on its hash link as a block of
the past is, its peer is not dropped, and the signature is checked
before the block is executed (by `settle_signatures`, or by
`verify_path`, which leaves a block it cannot check untaken and tries
again); where the store had no room the node is told so and stops as it
does for a block it had no room to execute, and the block is not kept
and not rejected. (Until this the block was not taken and the peer that
sent it was dropped, for a failure that was the node's.) Test:
`psinode/tests/arrival_fault.rs` (feature `crash-points`; the fault
places `signature-arrival` and `signature-settle` with the kinds
`!engine`, `!timeout`, `!deferred`, and `signature-arrival!full`).

**A block the node finishes** (`ForkDb::finish_block`;
[issue 3434](https://github.com/gofractally/psibase/issues/3434)).
What can fail for the block itself comes before the store's head
moves: the block's end, the state of its header (the producers and the
verify services in force after it, which every node that is sent the
block makes of it too), and the read of its proof. A block that fails at
one of them is this node's head nowhere: the fork database stays on the
block before, and so does the store, which is what a node that is
started again reads. What the node then does is what it does for any
failure under the block it is making (above); nothing of that changes.
After the move nothing leaves `finish_block` by an error. One step that
can fail is inside the move (`SharedDatabase::set_head`): the store
commits the head's row with the block's entry and then writes its copy
of the head's state (the head cache), and the second can fail with the
row moved. `finish_block` then gives no block, the fork database stays
on the block before, and the store's head row is the block. That is
left as it is: the block is whole and valid by then; the failure is the
store's own and has its type (`Error::Storage`, noted in `store_failed`,
and the node's loop ends; a full store is `Error::StorageFull`, and the
store itself tells the node's full-store watch at the write that found
no room), so the node stops; and a node started again has a valid block
as its head that nobody was sent, as after a stop between the head's
move and the block's sending. No order makes the two publications one.
(The store's head used to move before the header's state was made: a
block that failed there was the head of the store and not of the fork
database, and a node started again on that store took it for its head.)
Tests: `psinode-native/tests/store_head.rs` (feature `test-faults`; the
fault places `produce-state`, before the header's state, and
`produce-proof`, before the proof's read, each as `!full` and as the
store's other failure).

**Under the check of a block's consensus data** (the `BlockConfirm` a
block arrives with, and the row stored under a block's id;
`psinode/SNAPSHOT-AND-BLOCKLOG.md`, "The consensus data stored under a
block of the node's own chain"). The same list, and the same rule: data
is bad only where the check ANSWERS no. For kinds 3 to 6 nothing is
known of the data:

| Where | The node |
|---|---|
| A block that does not end a change arrives with data (`validate_aux_consensus_data`) | The data is not checked: not used, not stored, the block is taken as it came (with its data, which an ordinary block may carry on, within the bound), the peer stays and nothing is counted against its connection |
| The block that ends a change arrives (the one block that needs its data) | The block is NOT TAKEN YET: kept, nothing its header asks for is done, not executed whatever asks for a fork switch (`ForkDb::data_untaken`), nothing stored from its data; the peer stays and nothing is counted. It is the block the node could not take (`blockNotExecuted` in the status, the schedule of 1 s doubling to 60 s) and waits in `catch_up_unsettled`, with what comes after it behind it; its data is checked again on that schedule and when a block arrives, and once the check has run and holds the block is taken with its data stored. A node is never left holding the end of a change without a checked proof, and nothing of this is kept across a restart (the block was not stored: it comes again from a peer) |
| A stored row is checked (`ForkDb::check_block_data`: at a commit, at start, where verified data or a kept proof meets a row) | The row is left as it is, not as one the node verified; no light record takes its confirm; it is checked again at the next commit (a block that became irreversible) or when its block becomes irreversible. Never removed and never reported as not verifying |

For kinds 1 and 2 the node stops as it does anywhere (`block N ID: its
stored consensus data was not checked` / `the consensus data it came
with was not checked`). Tests, with a fault put under the check
(`fork_db::block_data_fault`, of the test's thread):
`psinode/tests/light_records.rs`,
`a_row_the_node_could_not_check_is_left_and_checked_again`,
`data_the_node_could_not_check_as_its_block_arrives_is_not_bad_data` and
`an_end_of_a_change_whose_data_the_node_could_not_check_is_not_taken_yet`.

**What a C++ node takes from this:** the classification (a failure of
its own while it executes a received block is never `invalid`), the two
outcomes (stop for the store, with a line that names the block; leave
the block and try again for the rest), the retry bound (no second
attempt in the same turn; lengthening waits of 60 s at most), and the
status member `blockNotExecuted` with its five members. The exact
instants and the wording of the log lines are not promised.

Tests: `psinode-native/tests/fork_db_node_failure.rs` (each kind at the
fork database; the schedule), `tests/index_threads.rs`,
`a_threads_failure_keeps_its_kind_through_the_join` (no room, an I/O
error, the engine, a thread that cannot begin: on threads and on the chain
thread), and `psinode/tests/consensus_sim`,
`cft::a_follower_that_cannot_run_a_block_leaves_it_and_takes_it_later`
and `cft::a_follower_whose_store_fails_under_a_block_names_it_for_the_stop`.
`fork_db_node_failure.rs` also has the block that leaves the status when
the head passes it on another branch, and `consensus_sim` the leader
whose store fails at the start of a block
(`cft::a_leader_whose_store_fails_at_the_start_of_a_block_names_it_for_the_stop`).

The stop itself, on real nodes: `psinode/live/delta_join_live.py`, phase
`s` (ctest `rust-node-live-delta-join`). The store is made to fail once
at a named place by `PSINODE_RS_STORE_FAULT=<place>:<n>`
(`fork_db::store_fault`; compiled only with psinode-native's feature
`test-faults`, which psinode's `crash-points` turns on, as the CI's test
build of the node has): under a node that follows while it executes a
block, while it checks the signature of a block that arrives, and while
it checks those of blocks taken on their hash links (two places: when
catch-up ends, which the runs made reached, and before a path is
executed, which they did not; the script says which were reached and
asks for one of the two); under a producer while it finishes a block and
while it starts one. Each time: the
critical line, the final line, exit status 1, and the node started again
on the same directory follows or produces with the other node's state.
Not tested: a store that fails under an index thread's write on a real
node (the fault places are on the chain thread), and kinds 3 to 6 on a
real node.

### Trial runs, records and the budget (steps C and D)

Everything in this section is this node's own: its clock, its
measurements, its judgement. Nothing of it is in a block and no node
checks another's.

**A sample.** For every index event an index thread measures the gas it
used and the time it took (`Sample`). The join hands them to the chain
thread.

**The record of an index service** (`ServiceStats`, the owner's
"reputation"; `IndexThreads::reputation`). For each index service, since
the node started:

- events, failed events, gas used, time;
- time for one gas (time / gas);
- the mean and the standard deviation of an event's time;
- for events that had a trial run: the mean and the standard deviation of
  (gas used in the block / gas used in the trial run).

One log line a block for each service that had events in it (level info):
`Block N: index service S: E events (F failed), G gas, T us; so far X ns a
gas, Y us an event (deviation Z us), gas against the trial run R
(deviation D, C events)`.

**The trial run** (`IndexThreads::trial`, `BlockContext::trial_index`,
`BlockContext::run_trial_index`).

- A block context that is a trial keeps the index requests its
  transaction makes instead of handing them to a thread.
- After the transaction, they are run one after another on the same
  thread, each as its index thread would run it (the same engine, the same
  gas, the same host rules), on the parent block's state.
- Nothing they write is kept.
- What each used (gas, time) is remembered under a key made from the
  request itself: emitter, service, gas, key, value (`event_key`). The
  same request in a block finds it by that key. So no transaction id is
  needed, and a request whose value differs between trial and block is
  simply not compared. At most 131,072 are remembered; then the node
  forgets them all and begins again.
- A trial sees each thread's database as the parent block left it, not as
  earlier transactions of the block being built will leave it. It is an
  estimate.

**The budget** (`BlockIndex::emit`, `IndexThreads::estimate_ns`).

- Used only by the node that produces a block, only for a transaction it
  took from its queue, only when it was told the block's deadline, and
  only for threads 2 and 3. Thread 1 is limited by count.
- The time allowed for a request, before it runs:
  - its trial run's time plus one standard deviation of the service's
    times;
  - with no trial run but a record: the service's mean time plus two
    standard deviations (my choice);
  - with neither: its stated gas at 0.3 ns a gas (`DEFAULT_NS_PER_GAS`,
    the dearest thing measured);
  - and never more than its stated gas at the service's own time for a
    gas (the coordinator's reading of the owner).
- A thread's backlog is the sum of the time allowed for the requests it
  was given and has not finished. The thread publishes how far it is
  (`BlockShared::progress`); the chain thread takes finished requests off
  the backlog each time it looks. So time that was allowed and not used
  comes back, without the thread sending a number.
- A request is admitted when backlog + its allowed time is at most the
  time to the deadline less the reserve (`IndexThreads::reserve`, 50 ms
  unless set). Otherwise the transaction is put off to a later block, like
  the one that does not fit the block's event count. Nothing is recorded.
  `IndexThreads::postponed` counts them.
- This is also the owner's "uses estimated wallclock remaining to
  soft-fail transaction that might blow past the limit regardless of the
  objective gas left": the judgement is in time, from this node's
  measured time for a gas, not in gas.
- A transaction that fails or is put off gives back what was allowed for
  its requests.
- The producer's loop tells the block its deadline before each
  transaction (`producer.rs`, from the block timer).

**Trial runs on a running node** (`IndexThreads::trial_indexing`,
`IndexThreads::for_trials`; `psinode-http/src/threads.rs`,
`psinode/src/http.rs`). BUILT.

- Every thread that tries a transaction before it is in a block (the HTTP
  threads and the workers of the run queue) has an `IndexThreads` of its
  own that does trial runs and nothing else. It starts no index thread.
- All of them share the node's memory of trial runs (`Estimates`), so the
  producer's budget finds what any of them measured.
- A trial needs contexts of its own (one for each engine: counted and not
  counted). A thread makes them the first time it runs a trial, with the
  factory the node's index threads use. So each such thread compiles its
  own copy of an index service the first time it meets it (from the
  node's shared directory of compiled code when it is there).
- A trial and the real index thread can work at the same moment on the
  same `events` database. The trial reads the state of the block before
  and throws its writes away. It waits for no index thread, and nothing
  of it reaches the block.
- Only index threads that are threads (`PSINODE_INDEX_THREADS=threads`)
  give trial runs to other threads. With `inline` the chain thread's
  contexts cannot be made elsewhere, and there are none.

**A transaction that never fits** (coordinator, 2026-12-08: no new rule).

- It is put off like any transaction that does not fit a block: the
  producer keeps it (`deferred_transactions`) and tries it again at the
  start of the next block (`retry_deferred_transactions`).
- It does not hold back those behind it. The producer's loop goes on to
  the next transaction in the same block.
- It leaves the queue when its own expiration passes: the transaction
  service refuses it then, as it refuses any expired transaction.
- Until then it costs the producer one more execution of the transaction
  in every block. Nothing bounds that but the expiration.
- **A first request can look as if it never fits.** With no trial run and
  no record of the service, the time allowed is the stated gas at 0.3 ns a
  gas. A request that states more than about 3,000,000,000 gas is then
  allowed more than a whole block of one second and is put off. It gets in
  once a trial run of it exists (normally before the producer first sees
  it) or the service has a record. On a node with
  `PSINODE_INDEX_THREADS=inline` there are no trial runs, so such a
  request waits for the service's record, which only another, smaller
  request can begin.

**What the node shows** (`GET /native/admin/perf`, member `indexThreads`;
`IndexPerf`). BUILT. The member is not in the C++ node's answer. It is
absent on a node without index threads. Written by the chain thread at
every join. Times in nanoseconds.

| Member | Meaning |
|---|---|
| `blocks`, `blocksWithWork` | blocks joined; those with an event of either sort |
| `joinNs`, `joinMaxNs` | time the chain thread waited at the join, total and the longest |
| `busyNs` | time the index threads worked, all together |
| `requests`, `historyEvents`, `failed`, `gasUsed` | counts since the node started |
| `postponed` | transactions put off because an index thread had no time left |
| `backlogHighNs` | for each of the 4 threads, the most time ever allowed at one moment for requests it had not finished |
| `trialsRemembered` | trial runs in the node's memory |
| `services` | one record for each index service |

A service's record: `service`, `events`, `failed`, `gasUsed`, `ns`,
`nsPerGas` (null when it used no gas), `meanNs`, `deviationNs`,
`comparedWithTrial` (events that had a trial run), `gasRatio` and
`gasRatioDeviation` (gas in the block divided by gas in the trial; null
without a trial).

**What is not done.**

- The record is not stored: it starts empty when the node starts.
- `postponed` counts each time a transaction is put off, not each
  transaction: one that is put off in three blocks counts three.

Tests: `a_trial_run_measures_index_requests_and_keeps_nothing`,
`a_trial_run_beside_an_open_block_neither_waits_nor_is_seen`,
`a_producer_puts_off_what_an_index_thread_has_no_time_for`,
`a_transaction_put_off_does_not_hold_back_the_next`.

### Billing: where the hand-over is (step E: the node side is BUILT, the service side is not)

**How CPU is billed today.** The node does not push a number. The
transaction service pulls it:

1. In `Transact`'s `processTransaction`, after the actions and the
   `onTransaction` callbacks (`packages/system/Transact/src/Transact.cpp`,
   the block under `billingService()`), it calls
   `CpuLimit::getCpuTime()`.
2. `CpuLimit` calls the host function `clockTimeGet` with the CPU clock
   (2 or 3). The node answers with `TransactionContext::get_billable_time`
   (`native_functions.rs`, `clock_time_get`).
3. `Transact` gives the number to
   `VirtualServer::useCpuSys(sender, ns, proofGas)`, then calls
   `VirtualServer::finishTx`. (The third argument is the gas the
   transaction states for the checks of its claims, 0 with no claim:
   `doc/consensus/claims-build.md`, 4.7.)

**What the node has for event gas** (one number a transaction, as
psibase-ea asked). BUILT on the node side.

- The node keeps the sum of the gas stated in the transaction's
  `indexEvent` calls so far (`BlockContext::index_gas_stated`). It begins
  at zero with each transaction. Thread 1 states none, so only threads 2
  and 3 add to it. It is the stated gas (the upper estimate the user is
  always billed), not what the events use.
- `indexGasStated() -> u64` reads it. Only a privileged service may call
  it, and only in a transaction. An index service is refused it.
- Unlike the CPU time it is the same on every node. So it needs no
  subjective service in between: `Transact` can call it where it calls
  `CpuLimit::getCpuTime()` and pass it to `VirtualServer` next to
  `useCpuSys`.
- **It changes which modules a node admits.** A node without the function
  refuses a service that imports it. The C++ node needs the same function
  with the same count before any service imports it. Nothing in
  `packages/` imports it.
- Not built: the service side (`Transact`, `VirtualServer`). The C++ node
  has the function.

Test: `the_gas_a_transaction_states_can_be_read`.

### Host calls: what an index service may call and what it costs

An index service runs with a small host surface. The node checks every
host call of an index service before the call is made (`Host::enter`).
For any other execution nothing is checked or charged.

| Host function | On an index thread |
|---|---|
| `getCurrentAction` | 500 (`HOST_CALL`) + the length of the packed action |
| `getResult(dest, len, offset)` | 500 + the smaller of `len` and the length of the result |
| `getKey(dest, len)` | 500 + the smaller of `len` and the length of the key |
| `setRetval(data, len)`, `writeConsole(text, len)` | 500 + `len` |
| `kvOpenAt`, `kvClose`, `importHandles` | 500 |
| `call` | Refused, whatever it names: the event fails, before any charge |
| `indexSetRoot` | 500 on threads 2 and 3, and then it fails there ([who may call it](#the-root-in-the-header)). Nothing on thread 1 |
| `sha256(data, len, out)` | 500 + 20 (`SHA256_BYTE`) for each byte of `len`. Nothing for the digest written ([The sha256 host call](#the-sha256-host-call-built)) |
| `kvPut(handle, key, value)` | 5,000 (`DATABASE_CALL`) + the length of the key + the length of the value |
| `kvRemove(handle, key)` | 5,000 + the length of the key, whether or not there was a row |
| `kvGet(handle, key)` | 5,000 + the length of the key + the length of the value found (0 when none) |
| `kvGreaterEqual`, `kvLessThan`, `kvMax` | 5,000 + the length of the key given + the length of the key found and of the value found (0 when none). The key found is counted whole, with the handle's prefix. A range call returns one row; there is no call that returns many |
| `abortMessage` | Free: it ends the event |
| Every call | Besides the above, the engine counts the call as one operator (1 gas), and the operators that put its arguments on the stack |
| Order | The fixed charge is taken before the call is looked at, the bytes inside it. A call the event cannot pay takes all the gas left and fails the event |
| `kvOpen`, `exportHandles` | Refused: no database by number, no other service |
| `getCalledServices` | Refused: an index service calls no service, and has no privilege to ask with |
| `clockTimeGet`, `getRandom`, `setMaxCpuTime` | Refused: nothing of this node's clock or chance |
| `kvGetStorageUsage`, `checkoutSubjective`, `commitSubjective`, `abortSubjective`, `readFile`, `fileAppend`, `fileCommit`, `fileRemove`, `fileSize`, `fileRead` | Refused: this node's own stores |
| `socketOpen`, `socketSend`, `socketSetFlags`, `socketSubscribe` | Refused |
| `emitEvent`, `indexEvent`, `eventsRegion`, `eventsWait` | Refused: an index service makes no events and is not the history index |

- **Cost of the check for everything else.** Every host call of every
  execution passes one test of a flag before it runs. Measured on the
  transaction path with no index threads, release, load average 8.9 to
  9.4 (not clean): 148,000 to 173,000 transactions a second with the
  check, 152,000 to 173,000 without it, over three loads and two to
  three runs each. No difference outside the spread between runs.
- **Vectors.** `tests/data/index-event-vectors.txt` has a case for each
  allowed function, with the gas the event used, the least gas it ends
  with and one less. The test also holds differences between cases to
  the rule: a second `kvPut` of a 2-byte key and a 5-byte value costs
  5,000 + 7 + 6 operators = 5,013; a `kvGet` that finds 5 bytes costs
  5,000 + 2 + 5 + 4 = 5,011; `kvClose` 500 + 2; a value 995 bytes longer
  costs 995 more in `getCurrentAction` and in `kvPut`.
- A refused call fails the event ("an index service cannot call NAME").
- A call the event cannot pay for fails it ("the event is out of gas"),
  with all its gas gone.
- One hashing native, `sha256`
  ([The sha256 host call](#the-sha256-host-call-built)), and
  no other host function. The list above
  is every host function the engine links; a test
  (`every_host_function_has_a_rule`) fails if one is added without a rule.
- On thread 1 (cannot fail) nothing is counted; the same calls are
  refused.

**The constants come from this measurement** (release, load average
6.0 / 45.8 / 43.2: the 5-minute figure says the machine had been very busy
just before; one run; a small database in memory):

| What the service does | Time | Gas | ns a gas |
|---|---|---|---|
| A loop turn of 8 operators | 0.8 ns | 8 | 0.095 |
| `getCurrentAction` | 44 ns | 593 | 0.074 |
| `kvOpen` and `kvClose` (as it was then; today a service starts with its handles and opens beneath them with `kvOpenAt`, not measured again) | 42 ns | 1,014 | 0.042 |
| `kvPut`, a new key, 8-byte value | 420 ns | 5,033 | 0.083 |
| `kvPut`, the same key, 8-byte value | 141 ns | 5,030 | 0.028 |
| `kvPut`, 4,096-byte value | 283 ns | 9,118 | 0.031 |
| `kvPut`, 1 MiB value | 55.6 us | 1,053,623 | 0.053 |
| `kvGet`, 8-byte value | 101 ns | 5,031 | 0.020 |
| `kvGet`, 4,096-byte value | 154 ns | 9,121 | 0.017 |
| `kvGet` and `getResult`, 4,096 bytes | 206 ns | 13,721 | 0.015 |
| `kvGet`, 1 MiB value | 25.2 us | 1,106,301 | 0.023 |
| `kvGet`, no such key | 52 ns | 5,020 | 0.010 |
| `kvGreaterEqual` | 336 ns | 5,040 | 0.067 |
| `kvMax` | 393 ns | 5,039 | 0.078 |
| `kvPut` and `kvRemove` | 219 ns | 10,042 | 0.022 |

- **The band.** Host calls: 0.010 to 0.083 ns a gas, a factor of 8.
  With ordinary code (0.047 to 0.095 ns a gas): 0.010 to 0.095, a factor
  of 9.5.
- **Two things the engine itself puts outside that band.** A loop with
  nothing in it but its own jump: about 0.3 ns a gas (the dearest thing a
  service can do). A bulk memory fill: 0.008 ns a gas (the cheapest). With
  them the whole band is 0.008 to 0.3, a factor of about 37. Both are the
  engine's fixed rules (one gas an operator, one gas a byte).
- **What bounds an event's time is the dear end:** about 0.3 ns a gas on
  this machine. An event of 1,000,000 gas takes at most about 0.3 ms.
- **Taken again at a lower load** (5.1 / 8.1 / 18.7, one run): the same
  within a few per cent. Host calls 0.011 to 0.081 ns a gas (a factor of
  7.4); the loop turn 0.090.
- **Not covered: a read that misses the cache.** These numbers are from a
  small database in memory. I could not make a cold read in this test
  harness (the database is a few rows in a memory-mapped file that was
  just written). A database call that has to fetch a page from disk costs
  tens of microseconds to milliseconds for the same 5,000 gas, so the
  constants do **not** hold for it. Gas cannot see whether a read was
  cold: that differs from node to node, and gas must not. Two ways:
  1. A dearer `DATABASE_CALL`, set from a cold read measured on the
     slowest storage a producer may have. Simple. It overcharges every
     warm read by the same factor (a cold read of 100 us at 0.3 ns a gas
     would be about 330,000 gas a call, 66 times today's).
  2. Keep `DATABASE_CALL` for the warm case and let the producer's budget
     carry the rest: it already works in measured time, so a service whose
     reads are cold has a slower record and fewer of its requests are
     admitted. Gas then bounds time only for warm reads.
  Recommendation: 2 now, with the number in 1 measured on real storage
  before the constants are final.
- **Decided: way 2.** The constants stay. The producer's time budget
  carries cold reads. Owner, 2026-12-09: "CPU subjective billing already
  captures cold reads".

### The record's form

**BUILT.** The owner allows "fail list, bitset, or success list depending
on size". Built as one coder with two meanings, which is within a few
bytes of the best of the three everywhere:

- **No record when no event failed.** A block whose index requests were
  all indexed has no entry.
- Otherwise: one byte, 0 or 1; the count of the block's index requests in
  16 bits, little-endian; then one bit an event for exactly that many, as
  64-bit words packed as Cap'n Proto packs words.
- Byte 0: a set bit is a failed event. Byte 1: a set bit is an indexed
  event.
- **One valid record for a set of failures:** the meaning that sets fewer
  bits; when they are equal, 0. A record in the other meaning, with no
  failure at all, with a byte other than 0 or 1, or not packed in the one
  way, is refused.

Sizes in bytes. The lists are what a form of one tag byte, a 16-bit count
and 16 bits an entry would take:

| Events, failed | Built | Before (count and bits) | List of failed | List of indexed |
|---|---|---|---|---|
| 500, none | 0 | 4 | 3 | 1,003 |
| 500, 1 | 9 | 8 | 5 | 1,001 |
| 500, 250 (every other one) | 69 | 68 | 503 | 503 |
| 500, 499 | 9 | 68 | 1,001 | 5 |
| 500, all | 5 | 68 | 1,003 | 3 |
| 65,535, none | 0 | 10 | 3 | 131,073 |
| 65,535, 1 | 15 | 14 | 5 | 131,071 |
| 65,535, half | 8,203 | 8,202 | 65,531 | 65,545 |
| 65,535, all but one | 15 | 8,202 | 131,071 | 5 |

Tests: `the_record_has_these_sizes`, `a_record_expands_to_what_was_packed`,
`a_record_in_any_other_form_is_refused` (in `src/index_threads.rs`), and
`a_block_whose_record_is_not_valid_is_refused`.

### The cannot-fail thread

**BUILT**, for rules 10 and 11. The owner, 2026-12-09: "1000 is fine.
value size of 1024, all nodes run the indexers (event processors)".

1. **One thread.** Thread 1 (`IndexConfigRow::CANNOT_FAIL_INDEX_THREAD`, a
   constant). An `indexEvent` to thread 1 whose target is not a
   cannot-fail service fails the transaction. An `indexEvent` to thread 2
   or 3 whose target is a cannot-fail service fails the transaction. On
   every node, in trial runs too. What the target is, is what it was
   when the block began: the parent block's state, which is also where its
   index thread reads its code. So a flag set in block B is refused in B
   and holds from B+1; a flag taken away in B still sends B's requests to
   thread 1, where they run as cannot-fail. Tested
   (`a_service_is_what_it_was_when_the_block_began`). The chain thread
   reads the parent state once a service a block and remembers it.
2. **No gas there.** `gas` must be 0 in an `indexEvent` to thread 1;
   anything else fails the transaction. Thread 1's engine counts no gas.
   (Counting is a setting of the engine, not a rewrite of the module. One
   module can be compiled both ways, each with its own cache key. Which
   engine is used follows the thread number alone.)
3. **Limit for a transaction.** `IndexConfigRow::maxCannotFailEventsPerTransaction`,
   7 when absent (the owner's number). The transaction that makes one more
   fails with "transaction exceeds maxCannotFailEventsPerTransaction (7):
   the index requests a transaction may make to the services that cannot
   fail". The number in brackets is the limit in force.
4. **Limit for a block.** `IndexConfigRow::maxCannotFailEventsPerBlock`, 1,000
   when absent (the owner: "1000 is fine"). A
   producer that meets it puts the transaction off to a later block (as at
   65,535 events), unless the transaction is over the limit alone. A
   block over it is not valid: its transaction fails on the node that
   follows with "block exceeds maxCannotFailEventsPerBlock (N)". With
   the stand-in handler here (2.1 to 4.2 us an event) 1,000 events use 2
   to 4 ms; the merkle service's own cost is psibase-ea's to measure. At
   most 65,535.
4a. **Limit for a value.** `IndexConfigRow::MAX_CANNOT_FAIL_EVENT_VALUE`, 1,024
   bytes, a constant (the owner: "value size of 1024"). An `indexEvent` to
   thread 1 with a longer value fails the transaction on every node, in
   trial runs too, with "index request value exceeds
   MAX_CANNOT_FAIL_EVENT_VALUE (1024)". Threads 2 and 3 keep the limit of
   a UI event. Tested at 1,024 and 1,025.
5. **The row: `psibase::IndexConfigRow`, a native row of its own**
   (vectors: `index-config-key`, `index-config`).

   | | |
   |---|---|
   | Database | `native` |
   | Table | 24 (`INDEX_CONFIG_TABLE`), the next free number of the native tables |
   | Key | `(table: u16 = 24, index: u8 = 0)`, as the other rows there is one of: bytes `00 18 00` |
   | Value | Fixed, 16 bytes, little-endian, no header: `maxCannotFailEventsPerTransaction: u32`, `maxCannotFailEventsPerBlock: u32`, `eventRootService: account (u64)`. The pssz of a struct of three plain members whose definition will not change |
   | No root service | `eventRootService` is 0. No account is 0 |
   | Row absent | 7, 1,000, no root service. The default row is `07000000 E8030000 0000000000000000` |
   | Checked on write, whoever writes | The form (exactly 16 bytes), the key, and `maxCannotFailEventsPerBlock` at most 65,535, the index requests a block may hold. Errors: "IndexConfigRow has invalid format", "IndexConfigRow has incorrect key", "maxCannotFailEventsPerBlock is more than the index requests a block may hold" |
   | Written by | A privileged service, `kvPut` to `native` |
   | Read by the node | At the start of each block. A change made in block B holds from block B+1 (tested) |

   - **Why a row of its own.** psibase-ea found it: `transact`'s C++
     setters (`setMaxUiEvents` and the like) read `ConfigRow`, change a
     member and write it back through the C++ struct, which does not know
     members added at the end. Any such setter silently dropped the root
     service and both limits. And the C++ tester refused a row that had
     them. `ConfigRow` is exactly as on head.
   - **The form is fixed on purpose.** A setting added later gets a row
     or a table of its own, not a member at the end, so the same thing
     cannot happen again. This is my choice.
   - `MAX_CANNOT_FAIL_EVENT_VALUE` (1,024) is a constant, not in the row.
   - Test: `the_index_settings_are_a_row_of_their_own` (the bytes, the
     key, each refusal).
6. **Who can read the row.** A service that is not privileged cannot open
   the native database itself. A plugin gets the numbers through a query
   of a privileged system service. Which packaged service answers it, and
   which has the action that writes the row, is psibase-ea's choice. Not
   built here: either.
7. **The producer's side.** Thread 1's budget is the count, not gas or
   time. The worst late flood is 7 events: under 30 us of work at the
   stand-in's cost. The join measured here costs 0.3 to 0.5 ms a block.
   Well inside a reserve of 50 ms.
8. **What the end-of-block call writes is not an event.** It counts
   against neither limit
   ([The end-of-block call](#the-end-of-block-call-built)).

Test: `the_thread_of_the_services_that_cannot_fail_takes_only_them_and_so_many`
(another service on thread 1; a cannot-fail service on thread 3; a gas
other than 0; 7 pass and the 8th fails; a row that sets other limits holds
from the next block; a producer puts off the transaction that does not fit
and takes it in the next block; a node that follows refuses a block over
the limit).

### The end-of-block call (BUILT)

Needed by merkle: a service is not told which event is its last of a block.

1. **Naming the root service.** `IndexConfigRow::eventRootService`
   ([the row](#the-cannot-fail-thread), rule 5). 0: no root service. It
   is written by a privileged service to the native database. The node
   reads it when a block begins, so naming a service in block B holds
   from block B+1, like the cannot-fail flag.
2. **The call.** Action `endBlock(blockNum, blockTime)`, sender 0, on the
   root service, on thread 1, at the join: after the thread's last event
   of the block and before the header.
3. **Every block.** Also a block with no event for the service, and a
   block with no transaction.
4. **Not an event.** It has no event number. It counts against neither
   limit of the cannot-fail thread. It is in no record of failed events.
   No gas is counted. A trial run does not make it.
5. **What it may do.** What an event of a cannot-fail service may do: read
   and write its own database, and call `indexSetRoot`. It cannot call a
   service.
6. **The same instance.** If the service had an event in the block,
   `endBlock` runs in the same instance, with the same memory.
7. **If it fails** (a trap, an abort): its writes are undone, its instance
   is dropped, an error is logged, and the root is the last one the
   service reported in an event of this block that did not fail, or zero
   if there is none. The same on every node, since a trap does not depend on the node.
   The block is valid.
8. **A failure of the node** (no storage, the engine): as for an event.
   The block is not valid on this node.
9. **Naming is trust.** Nothing limits what `endBlock` does or how long it
   runs. Naming a service as the root service trusts it as the
   cannot-fail flag does. The node does not check that the named account
   has the flag or any code: if it has no code, the call fails in every
   block and the root is zero.
10. **Without index threads** (`PSINODE_INDEX_THREADS=off`) nothing calls
    it and the header's root is the status row's. Such a node cannot
    follow a chain that names a root service.

Tests: `the_root_service_ends_every_block_and_its_root_is_the_headers`
(a producer with threads, a producer on the chain thread, a node that
follows each way, and a node that applies the whole chain afterwards all
reach the same block ids; a block of no transaction is ended; the block
that names the service is not), and
`an_end_of_block_that_fails_leaves_the_root_as_it_was`.

**What it costs a chain on which nothing happens.** See
[The end of a block](#the-end-of-a-block-2026-12-09).

**Both of these are my choices, accepted by the coordinator
(2026-12-09):**

- `indexSetRoot` from a service that is not the root service is ignored.
  The call does not fail.
- The node does not check that the account named in `eventRootService`
  has the cannot-fail flag, or any code. If the call fails, the node
  logs an error for the block and the root is what it was before the
  call (rule 7 above).

**Live** (2026-12-09): the live script names a root service and checks
the header of the head block on both nodes
("A live node with index requests" under [Live nodes](#live-nodes)).
It names it with `idxconf`, a **test-only** privileged service that writes
the row `IndexConfigRow`. No package has an action that names a root
service; one is needed before a real chain can.

**Not done.** `indexSetRoot` is still a host call. The fixed-key form was
not built: with `endBlock` in every block the service can always report.

### The sha256 host call (BUILT)

The owner, 2026-12-09: "sha256 host call for all contexts is approved".

**What existed before.** No host function hashed, in any kind of run.
A service that needs SHA-256 computes it in wasm: `psibase::sha256` of
the Rust service library (the `sha2` crate compiled into the service),
or the service's own code. Verify services hash the same way: they had
no other.

**The call.**

| | |
|---|---|
| Name | `sha256`, import `env.sha256`. The existing names are short and lower camel case (`kvGet`, `getRandom`); a hash has one word |
| Signature | `sha256(data: ptr, len: u32, out: ptr)`. Wasm type `(i32 i32 i32) -> ()` |
| What it does | Writes the SHA-256 (FIPS 180-4) of the `len` bytes at `data` to the 32 bytes at `out` |
| One shot | The whole input is given in one call. The node keeps nothing between calls: no streaming state, no handle |
| The two ranges | Both are checked against the caller's memory before anything runs; either outside fails the call. They may overlap: the digest is complete before it is written. `len` 0 is allowed, with `data` anywhere up to the end of memory |
| The current result and key | Not touched: `getResult` and `getKey` return what they returned before the call. By the code; no test of it |

**Where it may be called: everywhere.** A transaction in a block, a
trial run, a query or RPC run, a callback, proof verification, index
threads 1 to 3, the tester. It reads the caller's memory and nothing
else, so it is the same on every node and in every kind of run. The
function has no check of the run's mode.

- **Proof verification** was looked at on its own, because verify
  services hash most and that mode refuses most: there a service may
  open no database, read no clock, emit no event. None of these is
  involved. The mode's own rules are untouched: only a service with the
  verify flag runs, under the proof's wasm limits (`PROOF_WASM_CONFIG_TABLE`).
- Test `sha256_is_the_same_in_every_kind_of_run`
  (`tests/index_threads.rs`). One module hashes `abc`, no bytes and 1,100
  bytes and fails by a trap on a digest that is not SHA-256's. It is the
  chain's `transact` (every transaction of a block hashes), an index
  service on thread 3, and a service called in each of the five modes a
  call can be in; for proof verification also through the node's own
  entry (`verify_proofs`, a transaction's claim). A second module
  that expects another digest fails in every one of these, so the
  comparison is made everywhere. A node that follows takes the block.
- Thread 1: the vector `thread-1-sha256-1100-bytes`, and every
  known-answer line is run on thread 1 and on thread 3.

**What it costs.**

| Where | Cost |
|---|---|
| Index threads 2 and 3 | `HOST_CALL` (500) and `SHA256_BYTE` (**20**) for each byte of input. Nothing for the 32 bytes written. Plus what the engine counts for any call (1 gas and the operators that push the arguments). `HOST_BYTE` is not used: a byte hashed takes far longer than a byte copied |
| Thread 1 | Free, like everything there |
| The chain thread (transactions, trial runs), queries, callbacks, proofs | No gas exists there. The time is in what is already measured: a transaction's billed CPU time is the time its watchdog ran (`TransactionContext::get_billable_time`), and that clock runs through host calls. The proof's and the query's time limits are the same clock. Confirmed by reading the code, not by a test of a bill |
| Order | 500 on entry; then both ranges are checked against the memory; then the bytes are charged; then the input is hashed. An event that cannot pay loses all its gas and fails ("the event is out of gas"). Either way the event fails, so the order shows only in the node's text |

So `sha256` of N bytes is 526 + 20 N gas as the vectors make the call
(500, 20 N, and 26 for the call and the comparison of the digest):
65 bytes 1,826; 1,100 bytes 22,526.

**Why 20 a byte: the measurement** (2026-12-09, Apple M5 Max, release;
load average 5 to 6 for the first table and 8 to 10 for the second: not
clean, the second more so).

SHA-256 alone, no engine (a scratch program; best of 7 runs):

| Input | With the processor's SHA instructions | Without (software) |
|---|---|---|
| 0 to 55 bytes (one block) | 16 ns | 104 to 117 ns |
| 64 or 65 bytes (two blocks) | 31 ns | 208 to 222 ns |
| 170 bytes | 49 ns | 311 to 334 ns |
| 1,100 bytes | 340 ns | 1,890 to 1,970 ns |
| 4,096 bytes | 1,248 ns | 6,700 to 7,200 ns |
| 1 MiB | 0.331 ms, **0.31 ns a byte** | 1.70 to 1.79 ms, **1.6 to 1.7 ns a byte** |

The host call from an index service on a metered thread
(`measure_host_calls`; with the instructions):

| Input | Time a call | Gas | ns a gas |
|---|---|---|---|
| No bytes | 51 ns | 504 | 0.102 |
| 65 bytes | 66 ns | 1,804 | 0.036 |
| 170 bytes | 76 ns | 3,904 | 0.020 |
| 1,100 bytes | 388 ns | 22,504 | 0.017 |
| 4,096 bytes | 1.35 us | 82,424 | 0.016 |
| 1 MiB | 0.350 ms | 20,972,056 | 0.017 |

- With the instructions a gas of this call is 0.016 to 0.036 ns once
  there are bytes: inside the band of the other host calls (in the same
  run 0.011 to 0.118). The call with no bytes is the price of any host
  call (`getCurrentAction` in the same run: 54 ns, 0.093).
- **On a processor without SHA instructions** the same call is the
  software column plus about 35 ns for the call: about 245 ns for 65
  bytes (0.14 ns a gas), 1.93 us for 1,100 (0.086), 1.7 ms for 1 MiB
  (0.083). A slower core at 3 ns a byte gives 0.15. All are under the
  dear end that bounds an event's time (0.3 ns a gas, an empty loop).
  At 1 gas a byte (`HOST_BYTE`) the software case would have been 1.7 ns
  a gas, far outside; that is why the byte has its own price.
- The software figures were not measured through the engine: the
  node's build takes the instructions when the processor has them, and
  the software path is chosen at build time (`--cfg sha2_backend="soft"`).

**Against hashing in wasm** (for psibase-ea, whose figures for the
merkle service's hashes in wasm are 540, 807 and 4,384 ns):

| Input | In wasm (psibase-ea) | Host call, with SHA instructions | Host call, software (computed: the software column and 35 ns) |
|---|---|---|---|
| 65 bytes | 540 ns | 66 ns (8 times less) | about 245 ns (2.2 times less) |
| 170 bytes | 807 ns | 76 ns (11 times less) | about 345 ns (2.3 times less) |
| 1,100 bytes | 4,384 ns | 388 ns (11 times less) | about 1.93 us (2.3 times less) |

**The implementation.**

- `sha256` in `src/native_functions.rs`: charge on an index thread, hash,
  write. The engine's declaration is one line in
  `psizam/src/engine/host.rs`; admission's is one line in
  `psizam/src/admission/host.rs`, in `HOST_FUNCTIONS` (the C++ node's
  `PSIBASE_NATIVE_HOST_FUNCTIONS`, which has it too). The rule is in `RULES` in `src/index_gas.rs`.
- **A new dependency:** `sha2` 0.11 for this function alone, beside the
  0.10 the rest of the node uses (six crates more in `Cargo.lock`).
  **0.10 does not use the SHA instructions on aarch64** without its `asm`
  feature; 0.11 does on aarch64 and x86. I measured it: on this machine
  0.10 hashes at 1.7 ns a byte, the software speed. **So everything else
  the node hashes on Apple silicon today (block ids, merkle roots,
  `psibase::sha256`) is hashed in software, about 5 times slower than
  the processor can.** Not changed here: it is not this task's.
- **Consensus.** A module that imports `sha256` is refused by a node
  without it. The C++ node has it: the same name, type, admission and gas.

**The library** (`rust/psibase/src/sha256.rs`, `src/native_raw.rs`).

- `native_raw::sha256(data, len, out)`: the import.
- `psibase::host_sha256(data: &[u8]) -> Checksum256`: the host call in a
  service, the library's own hash anywhere else (a tool, a test on the
  build machine).
- **`psibase::sha256` is not changed, on purpose.** If it called the
  host function, every service built with the library that hashes
  anything would import `sha256`, and the C++ node (and any Rust node
  before this commit) would refuse its code. That is a breaking choice
  and not mine to make. When every node of a chain has the host
  function, `psibase::sha256` can become `host_sha256` in one line.

**The tester.** Nothing to add: `psitestr` runs services with the
node's host functions. Test `a_test_chain_has_the_sha256_host_function`
(`../psitest/tests/index.rs`).

**Vectors.**

- `index-bytes-vectors.txt`, lines `sha256 <input> <digest>` and
  `sha256-repeat <byte> <count> <digest>`: no bytes, `abc`, the
  standard's 56-byte example, a million `a`, and inputs of 1, 55, 56, 63,
  64, 65, 119, 120 and 1,100 bytes (around the end of a 64-byte block,
  and over many). The digests are computed by another implementation
  than the host function's; four are held to the standard's own values;
  the test then runs the host function on every input, on thread 1 and
  thread 3.
- `index-event-vectors.txt`: `sha256-N-bytes` for 0, 55, 64, 65, 170 and
  1,100 bytes with the gas used, the least gas each ends with and one
  less (`/least`, `/short`); `fails-out-of-gas-in-sha256`;
  `fails-host-sha256-data-out-of-memory`, `-length-out-of-memory`,
  `-digest-out-of-memory`, `-digest-pointer-out-of-memory`; and the
  edges that end: `sha256-digest-at-the-end-of-memory`,
  `sha256-data-to-the-end-of-memory`,
  `sha256-no-bytes-at-the-end-of-memory`,
  `sha256-digest-over-its-input`; `thread-1-sha256-1100-bytes`. A case
  that ends also compares the digest in the service and would fail on
  another.

**Recorded for psibase-ea, not built here.** The owner, 2026-12-09:
"fixed 30 day for merkle is fine". It is the merkle service's (how long
it keeps what it keeps); nothing in the node depends on it.

## Measurements

One machine (Apple arm64), release build.

### The end of a block (2026-12-09)

`measure_the_end_of_a_block`: 500 blocks of no transaction, one run. Load
average 5.3 / 5.8 / 6.4 at the start and 8.5 / 6.4 / 6.6 at the end (the
end is above 8: not a clean number).

| | A block | The join | `endBlock` itself |
|---|---|---|---|
| Threads, no root service | 19.1 us | 0.0 us | - |
| Threads, an `endBlock` that reads two rows, writes one and reports | 46.7 us | 23.1 us | 6.8 us |
| Threads, the same and 20,000 turns of integer work | 58.0 us | 35.3 us | 21.1 us |
| Chain thread, no root service | 16.3 us | 0.0 us | - |
| Chain thread, the plain `endBlock` | 29.6 us | 8.9 us | 5.5 us |
| Chain thread, with 20,000 turns | 44.1 us | 23.6 us | 20.1 us |

- An idle chain pays about 28 us a block for the call on threads and about
  13 us on the chain thread. Of that the call itself is 6 to 7 us (a new
  instance every block, a database transaction, three database calls).
- On threads the rest, about 16 us, is giving thread 1 the block and
  waiting for its answer: the thread is asleep when a block of no event
  reaches the join.
- The 20,000 turns stand for ten SHA-256 compressions. They are not
  SHA-256: no index service has a hash function to call, so a real merkle
  service computes its hashes in its own code. They add about 14 us.
- Against a block of one second this is 0.003 to 0.006 per cent.


### With host charges, the cannot-fail thread and the budget (2026-12-08, 18:08)

Release build, `measure_the_join`, 500 transactions a block. Load average
4.9 / 8.0 / 18.6 at the start and 5.4 / 8.0 / 18.6 at the end. One run.
Gas an event is mostly what the host takes.

| Load | Transactions a second, chain thread | Join, us a block | Gas an event | Behind by at most |
|---|---|---|---|---|
| No index threads, 1 request | 170,700 | | | |
| Chain thread, 1 request | 125,300 | 1,016 | 16,820 | |
| Index threads, 1 request | 146,500 | 269 | 16,820 | 12 events |
| No index threads, 3 requests | 172,200 | | | |
| Chain thread, 3 requests, none fails | 80,700 | 3,140 | 11,214 | |
| Index threads, 3 requests, none fails | 118,500 | 518 | 11,214 | 13 events |
| Index threads, 4 requests, none fails | 119,100 | 494 | 9,771 | 36 events |
| Index threads, 4 requests, one traps | 45,600 | 6,826 | 9,789 | 790 events |
| Index threads, 4 requests, one aborts | 86,900 | 1,701 | 9,790 | 496 events |
| Index threads, 1 request, out of 1,000,000 gas | 3,300 | 73,709 | 1,000,000 | 490 events |
| Index threads, 1 request that traps, value of 5 bytes | 56,000 | 5,427 | 5,514 | |
| Index threads, 1 request that traps, value of 2,591 bytes | 54,200 | 5,587 | 5,514 | |

- No deadline is set in this measurement, so nothing is put off.
- The store-and-count test service uses about 17,000 gas an event: three
  database calls and two other host calls.

### With counted gas (2026-12-08, 16:20)

Release build, `measure_the_join`, 500 transactions a block. Load average
7.5 / 8.9 / 9.6 at the start and 8.6 / 9.0 / 9.6 at the end: not a quiet
machine. One run. (Tables taken before gas was counted are in
[Earlier designs](#earlier-designs).)

| Load | Transactions a second, chain thread | Join, us a block | Index work, us an event | Gas an event |
|---|---|---|---|---|
| No index threads, 1 request | 169,800 | | | |
| Chain thread, 1 request | 126,400 | 1,076 | 2.12 | 48 |
| Index threads, 1 request | 145,100 | 286 | 2.61 | 48 |
| Chain thread, 3 requests, none fails | 76,900 | 3,412 | 2.24 | 50 |
| Index threads, 3 requests, none fails | 120,600 | 511 | 4.22 | 50 |
| Index threads, 4 requests, one traps | 45,800 | 7,021 | 7.15 | 41 |
| Index threads, 4 requests, one aborts | 81,800 | 1,796 | 4.82 | 42 |
| Index threads, 1 request, out of 1,000,000 gas | 3,700 | 65,249 | 265 | 1,000,000 |
| Index threads, 1 request that traps, value of 5 bytes | 57,000 | 5,376 | 16.4 | 12 |
| Index threads, 1 request that traps, value of 2,591 bytes | 52,100 | 5,911 | 17.8 | 12 |

- A failed event by a trap: 10.6 to 11.9 us up to the failure, 2.2 to 2.7
  us the next instance, 1.2 to 1.7 us dropping the old one, 0.5 to 1.0 us
  its row.
- A failed event by `abortMessage`: 1.9 to 2.6 us up to the failure.
- An event out of 1,000,000 gas: 262 to 308 us.
- The index thread was behind by at most 14 to 18 transactions where
  nothing failed.

### The engine alone (2026-12-08)

Load average 12.1 to 12.6.

`measure_a_trap` and `measure_a_new_instance` (engine crate, ignored by default):

| | |
|---|---|
| A call that returns | 0.09 us |
| `unreachable`, a division by zero, as a Mach exception (the node's setting on macOS) | 11.8 us, 13.8 us |
| The same as a Unix signal (`macos_use_mach_ports(false)`) | 3.5 us, 3.6 us |
| A new instance from the pool, after a module that touched a few bytes | 1.6 us |
| A new instance from the pool, after a module that touched 1 MiB | 44.7 us (copying 1 MiB: 14.6 us) |

- A failure through `abortMessage` is a host function that returns an
  error, no trap: about 2 to 3 us up to the failure. That is how services
  fail in practice (a Rust service's panic ends in `abortMessage`).
- On macOS the engine takes a trap as a Mach exception: a round trip
  between two threads. The coordinator is putting
  `macos_use_mach_ports(false)` on head; it is not on this branch. No
  Linux number was taken.

### Live nodes

**A live node.** `../psinode/live/index_threads_live.py`. The transfer load
could **not** be run: the services of the only C++ build I was allowed to
use (6 December) have a token service without the `transfer` action that
`psibase-load` and `tps_bench.py` of this branch call ("tokens does not
have an action called transfer"). So there is **no number for transfers a
second with and without index threads**. What was run is `--boot-only`: a
fresh producer boots the 71 packages of the dev chain in each of `off`,
`inline`, `threads`; in all three the history index holds the same rows
(`history.nft.ownerChange`: 24), the node logs no index failure, and the
boot takes the same 21 to 23 s. This is the only live run of `x-index` on
thread 0.

**A live node with index requests** (2026-12-09, standard database
and root; load average 8.3 / 9.3 / 8.3 at the start, 7.2 / 8.7 / 8.2 at
the end: **not clean**, so the times below are upper figures).
`../psinode/live/index_requests_live.py`; release build; the services of
the 6 December C++ build. Every check of the script held.

- **No index service is privileged.** `idxa`, `idxb`, `idxfail`,
  `idxslow` and `idxlib` have no flag. `idxtree` has the cannot-fail flag
  only. Each made the standard call for its database then (today each
  has its rows through handle 0).
- `idxlib` is `rust/test_indexer`, built with the Rust service library.
  40 events, none failed, 41 rows under its account in database 19.
- **The root.** `idxtree` is named root service by `idxconf`, a
  **test-only** privileged service that writes the row `IndexConfigRow`.
  From the next block the node called `endBlock` in every block (24 calls
  to the head; 2.7 ms for the first 23, 116 us a call at this load).
  `idxtree` reports its count of events and of blocks ended as its root.
  The header of the head block (block 68) has exactly that root, 40 and
  24, on the producer and on the node that follows. Both have the same
  head id.
- 40 transactions that each ask `idxa`, `idxb`, `idxfail`, `idxtree`,
  `idxlib`: all applied, in one block. `idxfail` failed 40 times; nothing
  else failed. 40 rows in the table of failed events, under account 0 in
  database 19, each with the time of block 48.
- 8 requests to thread 1 in one transaction: refused ("transaction exceeds
  maxCannotFailEventsPerTransaction (7)").
- 6 slow transactions: all applied, 1 in block 61, 3 in block 62, 2 in
  block 63; put off 6 times.
- **Gas against the trial run is not exactly 1 for every service:**
  `idxa` and `idxb` 0.94, `idxlib` 1.007, `idxfail` and `idxslow` 1.000.
  A trial runs each event alone, on the database as the parent block left
  it. In the block the service's instance is kept and earlier events of
  the same block have written. So a service that opens its database once
  for the block uses less than its trials, and one whose rows grew in the
  block reads more bytes than its trials saw. Both are small here. It is
  the producer's estimate only, not consensus.
- The three `events` databases hold the same rows on both nodes (2, 42
  and 122).

**Memory of the tests** (2026-12-08). The full run of
`tests/index_threads.rs` once ended with "Cannot allocate memory". It was
the tests, not a leak in the node.

- Every open store keeps about 145 MB resident whatever size it is asked
  for (a test with two nodes: 290 MB; all tests at once: 3.9 GB; one at a
  time: 0.7 GB).
- The process's own memory stays under 30 MB through a run.
- The test file lets 4 tests hold stores at a time (`Turn`). The peak
  is 1.2 GB.

## Where the page could not be built as written, was silent, or I chose

1. **PB-S-O11, a service's put to `writeOnly` on the chain thread: not
   changed.** It is still made by the chain thread and put on top of the
   tree thread 0 built, at the join (storage.md's own "Commit flow" still
   says this). So `events0` has two writers and the one-writer rule holds
   for `events1` to `events3` only. Why: turning the put into an event
   applied by thread 0 changes `x-index`, IPFS uploads and every service
   that writes history tables, which are services, not the node; and
   because no transaction can read `events0`, the second writer cannot
   reach consensus. To finish it: `writeOnly` puts on the chain thread
   become index requests to thread 0, and `events0` becomes readable one
   block late like the others.
2. **Thread 0 takes no index requests.** `x-index::run` is one call that
   lasts the whole block and waits inside `eventsWait`, so thread 0 cannot
   also run per-event calls in order with it. Index requests go to threads
   1 to 3. To finish it: the history index becomes an index service that
   receives history events as index requests.
3. **Thread 0 reads `main`.** The pages say an index thread never reads
   `main`. `x-index` reads the parent block's `main` (event schemas), as it
   does on both nodes today. Index services on threads 1 to 3 cannot open
   `main` at all, as the pages say. The node itself reads `main` of the
   parent block to load an index service's code.
4. **Gas is the engine's count of operators** (wasmtime's fuel), counted
   on every node. This contradicts gas.md
   (PB-G1, PB-G4 to PB-G6: gas is never counted on replay). See
   [Limits](#limits-gas-budget-postponement-owner-2026-12-08). The engine
   looks at the gas left only at loop heads, at function entries and
   when the memory grows, so a call can end a few operators over its
   limit, or need one gas more than it uses; to the engine a host call is
   one gas, and the node charges the rest
   ([Host calls](#host-calls-what-an-index-service-may-call-and-what-it-costs)).
5. **Any failure marks the event,** not only running out of gas
   ([the closed list](#how-an-event-fails-the-closed-list)).
   The page speaks only of gas. A set bit then always means "not
   indexed", for every cause.
6. **Every node runs every event with its stated gas, and refuses the
   block when the event's outcome and its bit differ, either way.**
   PB-E-O12 proposes that a difference is "logged loudly and nothing
   more". The owner confirmed the refusal on 2026-12-08, and that a
   producer cannot fail an event by its own word. The page's PB-E-O12 is
   what is to change.
7. **The record is a section of the block, `failedEvents`**
   (`doc/consensus/header-v2.md`, section 10; one byte for the
   meaning of a bit, two bytes of count, little-endian, then the bits as
   64-bit words packed as Cap'n Proto packs zeros, in the one canonical
   form; absent when no event failed). Until header v2 it was the last
   entry of the first transaction's subjective data.
   (PB-E-O7 recommended a field of the block; that is what it is
   now). Mine in it: the member's name and place (last in `Block`), the
   marker `ff ff ff ff` in the hash (since gofractally/psibase#3278 the
   record has a leaf of the tree instead, with the first byte `02`), and
   that the stored block's fourth part is always as it is.
8. **Only index requests have event numbers** (PB-E7 says every event).
   `emitEvent(kind, event)` events are not numbered and not in the record.
9. **An instance is put back at the start of a block and after a failed
   event,** not kept for the life of the node. The owner asked for a long
   lived instance; the coordinator chose the block start as the shared
   boundary; the failed event is mine, and without it a producer and a
   follower would differ ([Instances](#instances)). One consequence for
   a merkle service: it can hold the edge of its tree in memory within a
   block and store it once, in `endBlock`
   ([The end-of-block call](#the-end-of-block-call-built)).
10. **A cannot-fail service that fails anyway** (a trap): its writes are
    undone, its instance is dropped, the bit stays clear, there is no row
    in the table of failed events, an error is logged, and every node does
    the same, since a trap does not depend on the node. The page does not
    say.
11. **The name `indexEvent`.** The page's `emitEvent(gas, thread, service,
    key, value)` has the name of the existing `emitEvent(kind, event)`.
    The new call has a name of its own, and a `flags` argument for the
    tombstone.
12. **The handler's name and arguments** (`index`, sender 0, with the block
    number added) are mine. The page lists the inputs and not the call.
13. **Key length 64**, as the owner settled for a merkle event's key
    (PB-E-O28). One constant, `MAX_INDEX_KEY`. Tested at 64 and 65.
14. **The 65,536th event** (PB-E-O8, open): as recommended, the producer
    leaves the transaction for a later block; on a node that follows such a
    block is invalid.
15. **The root:** "the last value the root service set in the block; zero
    when it set none", "what a failed event or a failed `endBlock`
    reported is taken back" and "what another service on thread 1 reports
    is not kept, and the call does not fail" are mine. The count of leaves is not in it
    (PB-E-O30 is a matter for the service).
16. **Each index thread compiles its own copy of a service** (it has a
    module cache of its own, sharing the node's directory of compiled
    code). The pages do not speak of it.
17. **Not built:** charging the user and the block bill (PB-E2, PB-I4 to
    PB-I8, PB-I11, PB-I12; the node's side of it is `indexGasStated`),
    the capacity of a thread and "block full" (PB-I6), expiry of the rows
    an index service itself stores (PB-I13, PB-E16; the node's table of
    failed events does expire), the merkle service itself (PB-E8, PB-E18,
    PB-E20), the UI event thread, state deltas of the `events` databases.
18. **Who may read an `events` database from outside** is, in the node,
    a privileged service only. The owner wants the read rule of `service`
    for ordinary services; that is a change to `Db::open` in `packages/`,
    asked of psibase-ea, not built. Nothing was added that lets one
    account read another's rows beyond what `service` already allows
    (accounts that share 7 bytes).
19. **An index service cannot call another service** (owner, 2026-12-08).
    Until the two handles (gofractally/psibase#3406) the node answered
    one call itself, the standard open (point 26); it answers none now.
    The pages allowed it. `packages/user/Merkle` called
    `events.merkleLeaf` inside a transaction until it took the block's
    tree itself (gofractally/psibase#3769); it calls no service for a
    leaf now.
20. **The failed-events row has `blockTime`**, which the owner's and the
    coordinator's lists of its members do not name. It is what the hour is
    counted from.

21. (Withdrawn: see point 26 and [Earlier designs](#earlier-designs).)
22. **A transaction that never fits** has no rule of its own (coordinator,
    2026-12-08). Its expiration removes it. Until then the producer runs
    it once in every block.
23. **`indexGasStated`** is the name and form I chose for step E's
    hand-over. The pages do not name it.
24. **The member `indexThreads` of `/native/admin/perf`** is not in the
    C++ node's answer. Its members are mine.
25. **Each thread that tries transactions has its own contexts for trial
    runs**, and so its own compiled copy of each index service. With many
    such threads and many index services that is memory and compile time
    the pages do not count.

26. **The standard database of an index service: BUILT** (owner,
    2026-12-09; see
    [the section](#the-standard-database-of-an-index-service-built)).
    What is mine or the coordinator's in it, not the owner's words:
    - The node answered `db::open` itself on an index thread (way (a),
      chosen by the coordinator), so `Db.cpp`'s prefix rule was written
      twice. REPLACED by the two handles a service starts with
      (gofractally/psibase#3406): the node answers no call there, and
      the rule is in `db` only.
    - `kvOpen` is refused for everyone on an index thread (coordinator).
    - The table of failed events is under account 0 (coordinator). No
      ordinary service reads it.
    - `db = 16 + thread` is final (coordinator).
    - Outside reads by an ordinary service wait for `Db::open` in
      `packages/`. The test reads through a stand-in.
27. **The handle of the standard database is kept for the block.** The
    pages do not say how long a handle lives on an index thread. A service
    may open once and keep it until the block ends or an event of it
    fails.
28. **The sha256 host call** (built 2026-12-09, the owner: "sha256 host
    call for all contexts is approved";
    [The sha256 host call](#the-sha256-host-call-built)). What I chose:
    the name `sha256`; the form (pointer, length, pointer to 32 bytes;
    one shot); 20 gas a byte on threads 2 and 3, from a measurement; a
    second version of the `sha2` crate for it, because the node's own
    does not use the SHA instructions on aarch64; `psibase::sha256` of
    the library left as it is and `host_sha256` added beside it, because
    changing the first would make every service that hashes unloadable
    on a node without the host function.
29. **`events` databases are in snapshots and in the signed state
    checksum** (owner, 2026-12-09;
    [Snapshots](#snapshots-and-the-signed-state-checksum-built)). Mine in
    it: the member's form, "absent when all three are empty", and that a
    database without a row sends no part. They are in every block's
    state delta too ([With header v2](#with-header-v2)).
30. **No package can name a root service.** The live run uses a test-only
    privileged service to write `eventRootService`.
32. **`rust/psibase/tests/psio_twins.rs`: closed by the C++ twin.** The
    test failed at `DbId` and at `StateChecksum` while the C++
    declarations had neither `events1` to `events3` (17, 18, 19) nor the
    member `eventsRoots`. The C++ node's twin of header v2 declares both
    (`db.hpp`, `SnapshotHeader.hpp`: `serviceRoot`, `nativeRoot`,
    `eventsRoots`, `headDelta`) and brings `rust-twins.json` written
    again.
31. **The tester (`psitestr`) indexes** (built 2026-12-09; see
    [The tester](#the-tester-psitestr-built)). It works at the join, on
    one thread, as a node with `PSINODE_INDEX_THREADS=inline`. A test
    cannot see index work happen during a block, only after
    `finishBlock`.

33. **The removal of erased rows of the table of failed events** is a
    rule of the block (coordinator and the C++ agent, 2026-12-09). Mine
    in it: the removals come after the thread's last event and after
    `endBlock`; the test for "erased" is the read's (strictly more than
    an hour); two more removals for each row the block added (the
    coordinator proposed 64 alone; why I kept it is rule 7 of
    [the removal rule](#the-table-of-failed-events)); and that the chain
    thread looks at the table's first row to give an idle thread the
    block.
34. **A storage error is the node's failure** (closed 2026-12-09; before,
    only "no room" was, and an I/O error under a database call marked
    the event failed on that node). The page did not say. The
    coordinator's rule: "a node with a bad disk must stop, not mark
    events failed and diverge". See
    [A node's own failure](#a-nodes-own-failure-the-closed-list), kind 2.
    One thing follows that a reader may not expect: on thread 1, too, a
    storage error is not "an event of a service that cannot fail
    failed" (logged, block goes on) but the end of the block on that
    node.
35. **The least gas an event ends with is not the gas it uses,** by a
    few operators either way. That is the engine's. A second
    implementation must run the same engine revision, or match the
    vectors exactly.
36. **Who pays for `start`** (the event that needs the instance) and
    **that data segments cost no gas** are what the code did; the pages
    do not say. Stated and pinned in [Instances](#instances).
37. **`indexSetRoot` is charged and then refused on threads 2 and 3.**
    The order (charge first) only matters to an event with less than 500
    gas left, which fails either way.
38. **Where index threads meet header v2** (2026-12-09; the coordinator
    proposed the section and the hash, the owner said the databases are
    state like any other). Mine in it:
    - The member is named `failedEvents` and is the last member of
      `Block`, after `proofs`. So a block with the section and without
      its proofs has a place for `proofs` in its fixed part.
    - The hash marker is `ff ff ff ff` in the place of a transaction's
      length. (Since gofractally/psibase#3278 the record has a leaf of
      the tree instead, with the first byte `02`.)
    - The stored block's fourth part is `01` only, never deflated, and a
      row without the section ends where it ended before. The form byte
      of a row did not change.
    - The body check at arrival (R7) only hashes. Whether the section is
      a valid record is checked when the block is started, and its count
      at the join.
    - Each index thread always logs its writes, also on a node that
      makes no state delta (a tester). The cost is one copy of each key
      and value written. Not measured apart.
    - `events0` keeps delta number 2 and is refused when a delta is
      applied.
39. **A snapshot names the state delta of its head.** The signed
    `StateChecksum` has a fourth member, `headDelta`, beside
    `eventsRoots` (`doc/consensus/state-deltas.md`, section 6a): both
    ways of loading a snapshot carry and check it, and a node loaded
    from a snapshot runs and produces the next block like any other
    node. A checksum of a chain a node runs always has it, so the
    checksum of a chain without index requests is 107 bytes, not the 65
    it was (`eventsRoots` is still absent there).

### Settled for now: two events that count gas differently (PB-E13)

Gas is counted, and there is one way of counting it (the engine's
fuel). No event can choose another. If a second way is ever added (a count
made by rewriting the module), the choice must be per service and by a
consensus flag, never per event.

## Earlier designs

For the record only. Nothing in this section is how the node works now.

| What was built | When | What replaced it |
|---|---|---|
| Gas was time: an index thread stopped an event by the wall clock (`ns_per_gas`, a watchdog on threads 1 to 3), and a node that followed skipped a marked event without running it | Until 2026-12-08 | Counted gas; every node runs every event ([Limits](#limits-gas-budget-postponement-owner-2026-12-08)) |
| The chain thread waited inside the block until a thread had finished the transaction before (commit 4b8d0168b, `lag_wait_ns`). A misreading of the owner's "at most 1 trx behind" | A few hours on 2026-12-08 | The chain thread waits at the join only |
| One instance of a service for each event (commit 628a17ac3) | Until 2026-12-08 | One instance a block ([Instances](#instances)) |
| The record in a block was always there: a count and the bits | Until 2026-12-08 | No record when nothing failed; one byte for the meaning ([The record's form](#the-records-form)) |
| An index service could call other services | Until 2026-12-08 | It cannot (rule 4) |
| An index service opened its database with `kvOpen`, so on a live chain it had to be privileged (seen in the first live run; it was point 21 of the list) | Until 2026-12-09 | The standard database |
| The table of failed events began with three zero bytes | Until 2026-12-09 | Under account 0: 11 zero bytes |
| A root for each thread and a combined root in the header | Until 2026-12-09 | One root service |
| The limits of thread 1 and the root service were members at the end of `ConfigRow` | Until 2026-12-09 | `IndexConfigRow` |
| Each node dropped erased rows of the table of failed events from its own store when it liked (64 a block and two for each failed event), and the state checksum and snapshots left erased rows out and refused a snapshot that held one (commit 828b6e663) | One commit on 2026-12-09 | Removal is a rule of the block ([the removal rule](#the-table-of-failed-events)) |

### Measurements of earlier designs

#### On a nearly quiet machine (2026-12-08, about 16:00), before gas was counted

Load average 11 to 13 over one minute and 8.5 to 9 over five, read with
`uptime` before each run (part of it is the test's own threads). Not
idle, but these are the numbers to use. Two runs of
`measure_the_join` (40 blocks of 500 transactions), then the others.

*Throughput and the join:*

| | Run 1 (load 11.2) | Run 2 (load 12.9) |
|---|---|---|
| No index requests: transactions a second | 120,203 | 139,495 |
| **1 request a transaction, on the chain thread: transactions a second** | 95,624 | 91,998 |
| **1 request a transaction, on index threads: transactions a second** | 101,779 | 120,621 |
| the same, chain thread: join, a block | 1,475 us | 1,600 us |
| **the same, index threads: join, a block (longest)** | 526 us (1,928) | 376 us (609) |
| **the same, index threads: behind by at most** | 54 events (54 transactions) | 25 events |
| 3 requests, none fails, chain thread / index threads: transactions a second | 59,330 / 89,133 | 64,344 / 95,300 |
| the same, index threads: join, a block; behind by at most | 876 us; 49 events | 898 us; 95 events |
| 4 requests, one fails by `abortMessage`, chain thread / index threads: transactions a second | 38,513 / 52,192 | 38,615 / 52,753 |
| the same, index threads: join, a block; behind by at most | 3,732 us; 822 events | 3,782 us; 748 events |
| 4 requests, one fails by a trap, chain thread / index threads: transactions a second | 16,753 / 21,475 | 24,052 / 23,424 |
| the same, index threads: join, a block; behind by at most | 18,392 us; 1,000 events | 16,328 us; 970 events |

*One event:*

| | Run 1 | Run 2 |
|---|---|---|
| An event that succeeds, on the chain thread | 2.5 to 3.0 us | 2.6 to 3.2 us |
| An event that succeeds, on an index thread | 4.5 to 7.3 us | 3.7 to 7.4 us |
| of which its database transaction, chain thread / index thread | 0.2 / 0.3 to 0.6 us | 0.2 / 0.3 to 0.6 us |

*A failed event, split (chain thread / index thread):*

| | By a trap, run 1 | By a trap, run 2 | By `abortMessage`, run 1 | By `abortMessage`, run 2 | Stopped at 1 ms, run 2 |
|---|---|---|---|---|---|
| The call up to the failure being known | 31.3 / 29.5 us | 18.4 / 25.4 us | 2.7 / 4.1 us | 2.7 / 4.1 us | 1,289 / 1,243 us |
| A new instance from the pool | 3.7 / 4.1 us | 2.6 / 4.1 us | 2.3 / 3.9 us | 2.3 / 3.8 us | 8.0 / 9.4 us |
| The module's `start` | 0.2 / 0.2 us | 0.1 / 0.2 us | 0.1 / 0.1 us | 0.1 / 0.1 us | 0.4 / 0.4 us |
| Dropping the instance and its context | 2.9 / 3.5 us | 2.2 / 3.5 us | 1.4 / 2.5 us | 1.4 / 2.5 us | 5.1 / 6.3 us |
| The row of the table of failed events | 1.4 / 1.4 us | 0.9 / 1.3 us | 0.7 / 0.8 us | 0.6 / 0.8 us | 1.8 / 2.6 us |
| A new execution context | 0.3 / 0.6 us | 0.2 / 0.5 us | 0.2 / 0.7 us | 0.2 / 0.7 us | 0.7 / 0.8 us |

What they say:

- With one request a transaction, index threads cost the chain thread 13
  to 15 percent (120,000 to 140,000 transactions a second down to 102,000
  to 121,000) where the same work on the chain thread costs 20 to 34
  percent. The thread is 25 to 54 transactions behind at the worst in a
  block of 500, and the join is about half a millisecond.
- An event that succeeds is about 3 us of work. Its database transaction
  is 0.2 us of that.
- A failure through `abortMessage` costs about 7 us in all on the chain
  thread (call 2.7, new instance 2.3, drop 1.4, row 0.7) and about 11 us
  on an index thread.
- A failure by a trap costs 25 to 40 us, and 18 to 31 us of that is the
  trap. In the engine alone a trap is 12 to 14 us as a Mach exception and
  3.5 us as a Unix signal. The coordinator is putting
  `macos_use_mach_ports(false)` on head; it is not on this branch.
- An event stopped by the producer's time limit runs 240 to 290 us past
  the limit.
- Where a transaction's index work is longer than the transaction (the
  trap load) the thread is behind by the whole block and the join is the
  rest of the block's index work, 16 to 18 ms here.


#### On a loaded machine

Everything from here to "A live node" was measured with a load average
of 60 to 770 and is kept for the record. Use the numbers above.

**In the node's library.** `cargo test -r -p psinode-native --test
index_threads measure_the_join -- --ignored --nocapture`: 40 blocks of 500
transactions; each transaction is one small service call that makes its
index requests; each request is one service call that writes two rows.

*As built now (no wait in the block, one instance a block). Two runs, load
average 81 and 107:*

| | Run 1 | Run 2 |
|---|---|---|
| No index requests: transactions a second | 121,288 | 121,067 |
| **1 request a transaction, on the chain thread: transactions a second** | 78,600 | 83,662 |
| **1 request a transaction, on index threads: transactions a second** | 91,575 | 91,733 |
| the same on index threads: join, a block (longest) | 553 us (1,094) | 599 us (1,515) |
| the same on the chain thread: join, a block | 1,942 us | 1,744 us |
| the same on index threads: behind by at most | 77 events (77 transactions) | 52 events |
| 3 requests, none fails, chain thread / index threads: transactions a second | 48,991 / 73,525 | 51,495 / 78,189 |
| the same on index threads: join, a block; behind by at most | 1,651 us; 412 events | 1,198 us; 310 events |
| 4 requests, one fails, chain thread / index threads: transactions a second | 14,712 / 14,640 | 8,132 / 15,032 |
| the same on index threads: join, a block; behind by at most | 28,707 us; 990 events | 27,578 us; 994 events |
| One event, nothing failing, chain thread / index thread | 3.8 / 4.7 to 8.1 us | 3.4 / 5.1 to 8.2 us |
| of which its database transaction, chain thread / index thread | 0.21 / 0.35 us | 0.22 / 0.37 us |

- With one request a transaction the chain thread loses a quarter to index
  threads (121,000 to 92,000 transactions a second) where it loses a third
  with the work on itself (to 79,000 to 84,000). What is left of the cost
  is making the request and handing it over.
- The thread was at most 52 to 77 transactions behind in a block of 500,
  and the join was 0.6 ms a block.
- Where the index work of a transaction is longer than the transaction
  (the load with a failing request: 80 us of index work on thread 1 for 8
  us of transaction) the thread is behind by nearly the whole block and
  the join is the block's index work. Threads cannot help there beyond
  the number of threads.

*A failed event, split (the load where one request in four fails; sums
over 20,000 failed events):*

| | Chain thread, run 1 / run 2 | Index thread, run 1 / run 2 |
|---|---|---|
| The call up to the failure being known: its database transaction opened, the call, the trap, the engine's report of it, the transaction dropped | 35.1 / 84.1 us | 46.6 / 43.9 us |
| A new instance from the pool | 4.5 / 5.9 us | 5.4 / 5.4 us |
| The module's `start` | 0.2 / 0.3 us | 0.2 / 0.2 us |
| Dropping the instance and its context | 3.5 / 4.6 us | 4.4 / 4.6 us |
| The row of the table of failed events | 1.5 / 1.9 us | 1.8 / 1.7 us |
| A new execution context | 0.4 / 0.6 us | 0.7 / 0.7 us |

- **The trap is the cost: 35 to 85 us of about 50 to 95**, and it is how
  macOS delivers it. Found on 2026-12-08:

| How the event fails (load average 61 to 89) | The call up to the failure being known |
|---|---|
| It returns (no failure), the whole event | 3.5 us |
| `abortMessage` after the same `kvOpen` and `kvPut` | 4.1 us on the chain thread, 5.2 us on an index thread |
| `unreachable` after the same | 39 us |
| It never ends and the producer stops it at 1 ms | 1,240 to 1,290 us: 240 to 290 us past its limit |
| In the engine alone, one process, no node: a call that returns / `unreachable` / a division by zero | 0.10 / 22.0 / 17.6 us |
| The same with traps delivered as Unix signals (`Config::macos_use_mach_ports(false)`) | 0.11 / 4.4 / 4.2 us |

  - On macOS wasmtime takes a trap as a Mach exception: the kernel sends
    a message to a thread of wasmtime's that waits on a port, that thread
    answers, and the trapping thread goes on. That round trip between two
    threads is 18 of the 22 us in the engine alone, and more in a node
    whose threads are busy. Linux has no such thread: a trap is a signal
    on the trapping thread. **No Linux number was taken**; the 4.4 us of
    the Unix-signal run on this machine is the nearest thing to one.
  - Nothing is collected that nobody reads: wasm backtraces are off unless
    service debugging is on (`wasm_backtrace_max_frames(None)`), no core
    dump on a trap, `RUST_BACKTRACE` is not set, and the text of the error
    is built once (`engine/error.rs`, `message`).
  - **A failure through `abortMessage` is already cheap** (4 to 5 us for
    the whole call): it is a host function that returns an error, no trap.
    That is how services fail in practice (a Rust service's panic ends in
    `abortMessage`). So the trap path matters for a service that hits
    `unreachable`, divides by zero or reads out of bounds.
  - **Nothing was changed.** The one cut is `macos_use_mach_ports(false)`
    in `psizam/src/engine/config.rs`. It is the process's setting, so it
    cannot be the index threads' alone; it changes how a trap reaches the
    node on macOS for consensus execution too (not what executes, and no
    result); and the C++ shim would have to do the same. The text of a
    trap reaches transaction traces, so the report itself stays. For the
    owner.
  - The 240 to 290 us past a time limit is the watchdog's thread waking
    and the engine noticing at its next tick. It is paid on the producer
    only, for an event that is being failed anyway.
- The new instance, its drop and the row together are about 10 us.

*Earlier designs, for the record (load average 75 to 290; not comparable
run for run):*

| | One instance an event (628a17ac3) | One instance a block, with the removed bound (4b8d0168b) |
|---|---|---|
| One event, on the chain thread | 10.1 us | 3.9 to 5.5 us |
| 1 request a transaction, on index threads: transactions a second | 59,736 | 35,000 to 69,000 |
| the same: join, a block | 2,332 us | 600 to 970 us |
| the same: the chain thread waited inside the block, a block | none | 1,240 to 7,600 us |
| 3 requests, none fails, on index threads: transactions a second | not run | 3,900 to 41,700 |

The bound cost the chain thread a hand-over between two threads at nearly
every transaction. That is why it is gone.

- An index service that opens a database handle at every event and does
  not close it runs out of handles (`WasmConfigRow::MAX_HANDLES`, 64)
  now that its instance lives for the block, and that event fails. The
  test services open none: they use handle 0, which they start with.


**What the reset cost on a loaded machine** (`cargo test -r -p psizam --features
engine --test engine measure_a_new_instance -- --ignored --nocapture`;
two runs with the machine's load average at 265 and 772, so **not clean
numbers**):

| | A new instance from the pool, after the old one was used | Copying as much memory as was touched |
|---|---|---|
| A module that touched a few bytes | 2.8 to 3.9 us | nothing |
| A module that touched 1 MiB | 126 to 143 us (it writes the 1 MiB again into pages the pool gave back) | 18 to 27 us |

So for a small indexer the pool's reset is about 3 us, and the 65 us of a
failed event is mostly not the new instance (the failure itself, its
report, a new execution context). For an indexer with a megabyte of live
memory a reset that puts a saved copy back would be about five times
cheaper than the pool's.


**The first live node with index requests** (2026-12-09, before the
standard database; load average 5.7 / 5.1 /
8.4 at the start, 7.2 / 6.0 / 8.2 at the end).
`../psinode/live/index_requests_live.py`; release build; the services of
the 6 December C++ build.

- No package makes an index request yet. So the run deploys test services
  written by the ignored test `write_live_services`: `idxa` and `idxfail`
  on thread 3, `idxb` and `idxslow` on thread 2, `idxroot` (cannot fail)
  on thread 1, and three services whose every action makes requests.
- A producer and one node that follows it.
- 40 transactions that each ask `idxa`, `idxb`, `idxfail`, `idxroot`: all
  applied, in one block. `idxfail` never ends and ran out of its 2,000,000
  gas 40 times. Nothing else failed.
- One transaction with 8 requests to thread 1: refused with
  "transaction exceeds maxCannotFailEventsPerTransaction (7)".
- 6 transactions at once that each ask `idxslow` (about 270 ms of work,
  5,600,005,520 gas used of 6,301,000,000 stated): all applied, 2 in block
  53, 3 in block 54, 1 in block 55. The producer put a transaction off 5
  times (`postponed`: 5). The most time allowed at once on thread 2 was
  852 ms.
- Every event in a block had a trial run from another thread, and used
  exactly the gas of its trial (`gasRatio` 1.000, deviation 0.000, for
  all four services that count gas).
- Time for a gas as the node measured it: `idxa` 0.74, `idxb` 0.74 (short
  events: mostly the fixed cost of an event), `idxfail` 0.29 (an empty
  loop), `idxslow` 0.049 (a counting loop).
- The join: 56 blocks, 15 ms waited in all, the longest 1.1 ms.
- The node that follows logged no error. After both were stopped they were
  at the same head (block 60, the same id), and their three `events`
  databases held the same rows (41, 42 and 81).
- The table of failed events held 40 rows, all in `events3`, one for each
  failed event. Each has the time of block 40, a whole second, which is
  the block's time and not the node's clock.
- **Not checked live: that a failed row is gone after an hour.** The run
  lasts a minute. The rule is tested with block times 59 and 61 minutes
  apart (`a_failed_event_is_read_for_an_hour`).
- **What the first try showed.** An index service that is not privileged
  cannot open its `events` database: `kvOpen` is for privileged services
  only, so every event failed with "service may not open databases" (the
  same on both nodes; 126 failed rows; the cannot-fail service's failures
  were logged as errors). The run gives each index service the privileged
  flag with `setcode::setFlags`. **This is no longer so:** see the run
  above and
  [The standard database](#the-standard-database-of-an-index-service-built).
- **What is missing for the transfer load** (`index_threads_live.py`
  without `--boot-only`): services built from this branch. The token
  service of the only build I may use has no `transfer` action with the
  arguments `psibase-load` and `tps_bench.py` send, and the accounts of
  the load get their resources by such a transfer. A cmake build of this
  branch's `packages/` (a build tree of my own) is all it needs. I did
  not make one in this round.
