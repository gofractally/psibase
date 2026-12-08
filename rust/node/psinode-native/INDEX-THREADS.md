# Index threads in the Rust node: what is built

For the docs agent. Branch `claude/rs-index-threads`, a prototype, pushed
nowhere. Tracked in gofractally/psibase#2405.

This file says what the Rust node does on that branch. Each statement names
the requirement of the design pages it answers (`PB-E..` is
`psibase/events.md`, `PB-I..` is `psibase/index-billing.md`, `PB-S..` is
`psibase/storage.md`, `PB-T..` is `psibase/threading.md`). The last section
lists every place where the pages could not be built as written, were
silent, or where I chose.

Code: `src/index_threads.rs` (the log, the record, the threads, the join),
`src/block_context.rs` (`start`, `exec`, `emit_index_event`,
`write_revision`), `src/db.rs` and `src/db_mode.rs` (the databases and who
may read and write them), `src/native_functions.rs` (`index_event`,
`index_set_root`), `src/event_indexer.rs` (`index_stream`). Tests:
`tests/index_threads.rs`, the tests in `src/index_threads.rs`, and
`../psinode/live/index_threads_live.py`.

## Consensus: what changed and what did not

| | |
|---|---|
| A block that makes no index request | Has the same bytes, the same header and the same id as before. Nothing an existing service does is changed |
| Order of closing a block | Changed in the node, with no effect on bytes: the index threads are joined first, then the header is computed |
| New, in the Rust node only | The two host functions, the three databases, the record of failed events inside a block, one code row flag. A block that uses any of them is not understood by the C++ node. Listed under [The native surface](#the-native-surface) |
| Off unless a node is told | The index threads' root in the header (`IndexThreads::root_in_header`). Nothing sets it |

## The databases

| Name on the pages | In the code | Number a service passes to `kvOpen` | Part of a block's entry | Written by |
|---|---|---|---|---|
| `events0` | `DbId::WriteOnly` | 1 | `10` | Index thread 0 (the history index), and still the chain thread ([choice 1](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)) |
| `events1` | `DbId::Events1` | 17 | `11` | Index thread 1 only |
| `events2` | `DbId::Events2` | 18 | `12` | Index thread 2 only |
| `events3` | `DbId::Events3` | 19 | `13` | Index thread 3 only |

- There are four index threads. The number is one constant:
  `DbId::NUM_INDEX_THREADS` in `rust/psibase/src/db.rs`.
- Two sets of numbers, not to be confused. **In the state-delta format**
  the owner has decided: 0 `native`, 1 `service`, 2 to 5 `events0` to
  `events3`. This branch does not write `events` databases into state
  deltas, so it uses those numbers nowhere. **The number a service passes
  to `kvOpen`** (`DbId`: 17 to 19 here for `events1` to `events3`, and 1,
  the existing `writeOnly`, for `events0`) is still open and provisional.
  The mapping from a thread to its `DbId` is two functions in that file,
  `DbId::events(thread)` and `DbId::events_thread()`. Nothing else names
  the numbers.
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

**Who may read.** Any service that can open a database, in a transaction,
a trial run, a query or a callback. Not during proof verification. The
call is the ordinary one: `kvOpen(17, prefix, read)`, then `kvGet`,
`kvGreaterEqual`, `kvLessThan`, `kvMax`. A write is refused with "an events
database is written by its index thread only".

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
- `thread` is 1, 2 or 3. 0 is refused ([choice 2](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)). 4 and up are refused.
- `key` is at most 64 bytes (`MAX_INDEX_KEY`; PB-E-O28, settled by the
  owner). `value` is at most the size of a UI event.
  `flags` bit 0 makes it a tombstone, and `value` is then not read.
- The numbers are counted the same in a block, a replay and a trial run,
  whether or not the node has index threads.
- If the transaction fails or is not committed, its requests are forgotten
  and their numbers go to the next transaction.
- `gas` is recorded and handed on. Nothing is charged (PB-E2 is not
  built).

**Handing over (PB-T: "mark over the block's event log").** Each index
thread has an append-only log for the block. The chain thread appends while
the transaction runs and moves the log's mark when the transaction is
applied: one atomic store, and a wake-up if the thread sleeps. The index
thread reads only below the mark. So index work for a transaction starts as
soon as that transaction is applied, while the next ones run. The chain
thread never waits for an index thread until the join.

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

**Memory (PB-E14).** Every event runs in a new instance of the service, so
nothing in linear memory lasts from one event to the next. This holds for
services that cannot fail too ([choice 9](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)).

**What an index service may touch.** Its own thread's `events` database, to
read and to write. Nothing else of the chain: not `service`, not `native`,
not another thread's database, no node-local database, no sockets. It may
call other services, which run under the same rule. It cannot emit events,
make index requests, or change the run mode. The code of the service is
loaded by the node from the parent block's state, so a service installed in
block B indexes from block B + 1.

**The history index.** Thread 0 runs `x-index::run(blockNum)` once for a
block that has history events, as the node did before, with two changes: it
runs on its own thread, and `eventsWait` now waits for the chain thread to
publish more events instead of having them all at the start. It reads
`main` as the parent block left it, as it always has ([choice 3](#where-the-page-could-not-be-built-as-written-was-silent-or-i-chose)).

## The record of failed events

**In memory (PB-E11).** 65,536 bits for the block. An index thread marks a
failure with one atomic OR. Each thread also publishes the number of the
last event it finished (`BlockShared::progress`).

**Who decides (PB-E9, PB-E-O12).**

| On the node that produces the block | On every other node |
|---|---|
| Any failure of the service on an event marks the event: out of time, a trap, an abort, no such service | The bit is read before the event is run. Set: the event is not run. Clear: the event is run with no limit |
| The limit is time, not gas: nothing in the node counts gas. An event gets `gas` nanoseconds (`IndexThreads::ns_per_gas`, 1) | If an event the producer left clear fails here, its writes are undone, an error is logged, and the block is still accepted |

**In the block (PB-E11).** `count` in 16 bits, little-endian, then one bit
an event for exactly `count` events, as 64-bit words, zero-compressed with
the packing of Cap'n Proto in the one form the page gives
(`pack_record`, `unpack_record`). The sizes of the page's table are a test.

**Where in the block (PB-E-O7).** It is the last entry of the subjective
data of the block's first transaction. The header's transaction root covers
a transaction's subjective data, so the header commits to the record. No
field was added to a block.

- A block with index requests has a record. A block without has none.
- A node that follows refuses the block if the record is missing, is not in
  the one valid form, has a bit set past its count, has a count that is not
  the number of index requests the block made, or marks an event of a
  service that cannot fail (PB-E12).
- A node without index threads (a tool) still checks the form and the
  count.

## The join

`BlockContext::write_revision` begins with the join (PB-E6, PB-I3):

1. It closes every log of the block.
2. It waits until each thread that was given the block has handed back its
   result: the tree of its `events` database, the events it counted and
   failed, the time it worked, and its root.
3. On the producer it packs the record of failed events and appends it to
   the first transaction's subjective data.
4. Only then is the header computed: the transaction root (which now covers
   the record), the event root, the block id, the signature.
5. The status row, the block log entry and the `onBlock` callbacks follow
   as before.
6. The trees of the index threads are put into the block's state, and the
   state is stored.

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

## The root of an index thread

The node mechanism of PB-E5 and PB-E6, with a test service. `events` and
`transact` are not touched: the header's `eventMerkleRoot` is still what
`transact` wrote to the status row.

- A service whose code row has the flag `INDEX_CANNOT_FAIL` (bit 4) runs
  its events with no limit and is never marked (PB-E12).
- Such a service may call `indexSetRoot(root)` with 32 bytes. The thread's
  root for the block is the last value set in the block. If the event that
  set it fails, the value before it stands.
- After the join the chain thread combines them: zero if no thread set
  one; else `sha256` of the four roots in thread order, with zero for a
  thread that set none (PB-E-O5).
- The combined root does not depend on timing: each thread's root depends
  only on its own events in order.
- With `IndexThreads::root_in_header` set, the combined root is written to
  the header's `eventMerkleRoot` in place of the status row's value. A node
  that follows computes the header itself, so a different root is a
  different block id and the block is refused. Tested. **Off by default,
  and nothing in the node turns it on.**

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

## The native surface

| | |
|---|---|
| `indexEvent(gas: u64, thread: u32, service: u64, key: ptr, keyLen: u32, value: ptr, valueLen: u32, flags: u32) -> u32` | Wasm type `(i64 i32 i64 i32 i32 i32 i32 i32) -> i32`. Transaction and trial run only |
| `indexSetRoot(root: ptr, len: u32)` | Wasm type `(i32 i32) -> ()`. On an index thread, by a service that cannot fail |
| `kvOpen(17 \| 18 \| 19, prefix, mode)` | Read anywhere but a proof. Write on that database's index thread only. As for every database, the caller must be privileged or hold a handle another service exported |
| Action `index` on the index service | Arguments above. Sender 0 |
| `CodeRow::INDEX_CANNOT_FAIL` | `1 << 4` in the code row's flags |
| Admission | A module that imports `indexEvent` or `indexSetRoot` is admitted (`psizam::admission::INDEX_HOST_FUNCTIONS`, a table of its own after the two the C++ derives) |

## Failure, forks, restart, catch-up

| Case | Handled | How |
|---|---|---|
| A service fails or runs out of its limit on an event | Yes | Writes undone, bit set, block goes on. Tested, with a service that never ends |
| Replay gives what production gave | Yes | The record is followed. Tested: same ids and same rows on a producer, a follower on threads and a follower on the chain thread |
| A producer marks an event that would have fit | Yes | Every node follows it (PB-E-O12). Tested |
| Fork switch | Yes | The parts are under each block's id. Tested with two blocks on one parent |
| A block given up mid-way | Yes | Tested |
| Restart mid-block | Yes | Nothing of the block was stored; the parts of finished blocks are read back from their entries. The read-back is tested; a kill of a live node is not |
| Catch-up | By construction | The parts are in the state the run carries. Not tested live |
| A thread that cannot start (no storage session) | The block fails on that node | For index requests: the node's index would differ from every other node's. For the history index: logged once, the block goes on, as before |
| A node that joins by snapshot or state deltas | **Not handled** | `events1` to `events3` are in neither. Such a node starts with them empty and would disagree with the chain as soon as a transaction reads one |
| `psitest` | **Not handled** | Index requests are numbered; nothing indexes them |
| `psinode-rs-verify-store`, `--dump-state` | **Not handled** | They do not look at `events1` to `events3` |

## Measurements

All on one machine (Apple arm64) that was busy with other builds (load
average above 60), release build, one run each. Read them as rough.

**The join, in the node's library.** `cargo test -r -p psinode-native --test
index_threads -- --ignored --nocapture` (`measure_the_join`): 40 blocks of
500 transactions; each transaction is one small service call that makes 1 or
4 index requests; each request is one service call that writes one row.
"Join" is the time `write_revision` waits before it computes the header.

| | Transactions a second on the chain thread | Join, a block | Longest join | Index work, a block |
|---|---|---|---|---|
| No index threads, 1 request a transaction | 97,992 | none | | none |
| On the chain thread, 1 request | 52,017 | 5,047 us | 8,380 us | 5,028 us |
| On index threads, 1 request (one thread used) | 59,736 | 2,332 us | 9,673 us | 6,436 us |
| No index threads, 4 requests a transaction | 110,901 | none | | none |
| On the chain thread, 4 requests | 9,152 | 49,923 us | 214,314 us | 49,841 us |
| On index threads, 4 requests (three threads; one request in four fails) | 13,026 | 31,440 us | 74,538 us | 55,208 us |

- An index event costs about 10 us here: as much as the transaction that
  made it. Where the time goes was not measured; a new instance of the
  service for every event is the likely part.
- So the index threads cannot keep up with the chain thread in this test,
  and most of the work is still left at the join: with one request a
  transaction the chain thread waits 2.3 ms a block of 500 instead of
  5.0 ms. The gain is the work done while transactions ran, no more.
- The test's 4 requests go 2 to thread 1, 1 to thread 2, 1 to thread 3, so
  the join waits for thread 1.
- A block without index requests and without history events: no thread
  was given the block, so the join waits for nothing. Not measured apart.

**A live node.** `../psinode/live/index_threads_live.py`. The transfer load
could **not** be run: the services of the only C++ build I was allowed to
use (6 December) have a token service without the `transfer` action that
`psibase-load` and `tps_bench.py` of this branch call ("tokens does not
have an action called transfer"). So there is **no number for transfers a
second with and without index threads**. What was run is `--boot-only`: a
fresh producer boots the 71 packages of the dev chain in each of `off`,
`inline`, `threads`; in all three the history index holds the same rows
(`history.nft.ownerChange`: 24), the node logs no index failure, and the
boot takes the same 22 to 23 s. This is the only live run of `x-index` on
thread 0.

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
4. **Gas is time.** The node counts no gas. The producer stops an event
   after `gas` nanoseconds. PB-E13 (exact or fast) is not built; there is
   nothing to choose between.
5. **Any failure on the producer marks the event,** not only running out of
   gas: a trap, an abort, a service that does not exist. The page speaks
   only of gas. A set bit then always means "not indexed", for every cause.
6. **A node that follows runs a clear event with no limit.** PB-E-O12
   proposes the stated gas plus an ample bound, to stop a runaway. Not
   built: without counted gas the bound would be a clock.
7. **The record is in the first transaction's subjective data**
   (PB-E-O7 is open; it recommends a field of the block folded into the
   transaction chain). Chosen because it adds no field, the header already
   commits to it, and a block without index requests keeps its bytes. The
   first transaction is the block's own `startBlock` on a live chain.
8. **Only index requests have event numbers** (PB-E7 says every event).
   `emitEvent(kind, event)` events are not numbered and not in the record.
9. **A service that cannot fail keeps no memory between events either.**
   The page allows it, to hold the edge of a merkle tree. A service here
   must keep the edge in its `events` database.
10. **A cannot-fail service that fails anyway** (a trap): its writes are
    undone, the bit stays clear, an error is logged, and every node does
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
15. **The thread's root:** "the last value set in the block; zero combined
    root when no thread set one" is mine. The count of leaves is not in it
    (PB-E-O30 is a matter for the service).
16. **Each index thread compiles its own copy of a service** (it has a
    module cache of its own, sharing the node's directory of compiled
    code). The pages do not speak of it.
17. **Not built:** charging and the block bill (PB-E2, PB-I4 to PB-I8,
    PB-I11, PB-I12), the capacity of a thread and "block full" (PB-I6), the
    failed-events table a service can read (PB-I8), expiry (PB-I13,
    PB-E16), the merkle service itself (PB-E8, PB-E18, PB-E20), the UI
    event thread, state deltas and snapshots of the `events` databases.
18. **Who may read an `events` database** is the handle rule every
    database has (a privileged service, or a handle given by one). No
    service gives such handles yet, so today only privileged services can
    read or write one. Nothing was added that lets one account read
    another's rows.
