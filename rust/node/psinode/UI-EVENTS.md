# UI events: from a transaction to a page

gofractally/psibase#2389, gap 11. How an event a service emits reaches the
WebSockets subscribed to it: in the C++ node, in the Rust node as it was,
and in the Rust node as it is now. With the time each hop takes.

The decision this is built to (owner, 2026-12-06): "if we are streaming a
produced block (everyone but producer) then there is no 'provisional'... and
if a roll back were needed that is just a UI event that tells the front end
to requery". So: a transaction's events are sent at once, as the transaction
is applied, with no marker that says "not final" and no confirmation frame;
a rollback is ONE message, the `EventsReset` that already exists, and the
front end reads again.

## What an event is, and who is sent it

* A service calls the host function `emitEvent(kind, event)` while a
  transaction executes. `event` is a packed `UiEvent{audience, body}`;
  `body` is `UiEventBody{service, type, data}` (the node writes the emitting
  service and the kind into it; `data` is at most 2,048 bytes the node does
  not look at). `kind` is `ui` (delivered, not stored) or `history` (also
  given to the indexer, off the socket path). Merkle events are not this
  path. `audience` is up to 64 accounts, or the key of all zeros (public).
* **The type** is one 64-bit value. The low 56 bits say which of the
  service's events it is (exactly one bit, written by the service). The
  top byte is the node's: bits 56 and 57 are the kind (`ui`, `history`),
  written from the `kind` given to `emitEvent`, whatever the service wrote
  there. A filter's kind is tested on those two bits only.
* **The notify mark** (#2853) is the one thing of the top byte a service
  may write: bit 58, "worth telling the readers of when no page of theirs
  is open", and bits 60 to 63, how soon (16 steps: now, 5 s, 15 s, 30 s,
  1, 2, 5, 10, 15, 30 min, 1, 2, 6, 12 h, 1 day, and "never by itself").
  Bit 59 is spare and always dropped; the how-soon bits are kept only with
  bit 58. THE PRIVACY RULE: the node keeps the mark ONLY on a `ui` event
  whose audience is named accounts; on a public event, an event for a key
  or a `history` event it is dropped. A subscriber is sent the type with
  the mark in it. No filter selects by a mark bit. The mark changes
  nothing else: not `emitEvent`'s argument, its check or a block's count
  of events, and not who is sent the event on a socket. By itself it tells
  nobody anything new; it makes the event eligible for the node's
  notifier (#2854), which is not on this path: a marked event reaches it
  when its block is irreversible ("Marked events leave the node when
  their block is irreversible", below). Both nodes do the same
  (`ui_events.rs` `event_kept_mark`, `UiEvent.hpp` `eventKeptMark`), and their
  tests expect the same types of the same events.
* A page has ONE socket per browser, to the node-local service `x-events`
  (`GET /subscribe`). The client sends packed `EventSocketRequest`s (a
  token; filters; a query). `x-events::recv` runs once per client message,
  never per event: it keeps the socket's filters and calls the host function
  `socketSubscribe(socket, UiSubscription{filters})`. A filter is
  `{service, mask, user, sub, from}`: events of `service` whose type bit is
  in `mask`, public ones and those that name `user` (the account the socket
  proved with its token), under the subscription number `sub`, from block
  `from` on (0: from the next block).
* What a socket is sent, all packed (`EventSocketMessage`):
  `EventsSubscribed{block}` (events of the blocks after `block` follow),
  `EventsOfBlock{block, sub, events, time}` (`time`: the block's, its
  header's, seconds since 1970; gofractally/psibase#2659. It is known when
  the block starts, so the events of a transaction carry it before the
  block is finished. The bytes: `doc/consensus/vectors/events-of-block.json`),
  `EventsReset{block}` (what you hold
  is to be read again; your subscriptions continue with the blocks after
  `block`), `EventsGap{sub, oldest}`, and `QueryResult` (written by
  `x-events`). The node's own `BlockEvent{blockNum, time, producer,
  commitNum, blockId, previous}` is a public event of `transact` with type
  bit 55, the last event of every block.
* **The stamp** (#2357): every `EventsOfBlock` names its block by number. It
  has no field for the block's id and none for the transaction. The id of a
  block reaches a subscriber in that block's `BlockEvent`, which is sent
  when the block is the head. On a producer the id does not exist while the
  block is built; on a follower it is known when the block is applied, but
  the frame cannot carry it. (Adding a field changes the wire format in
  both nodes and in the browser's codec: not done here.)

## The C++ node

Read from `libraries/psibase/native/src/UiEvents.cpp`,
`include/psibase/UiEvents.hpp`, `src/BlockContext.cpp`,
`include/psibase/ForkDb.hpp`, `packages/local/XEvents/src/XEvents.cpp`.
It is native and already per transaction; no service runs per event, and no
service calls `socketSend` for an event. (`x-events` calls `socketSubscribe`
once per client message, `XEvents.cpp:34`.)

| hop | where | on which thread | time |
|---|---|---|---|
| emit | `BlockContext::emitEvent` -> `UiEventBlock::append` (`BlockContext.cpp:1285`): one copy from wasm memory into a ring (one mapping, 1 GiB by default, `UiEvents.hpp:519`), only if some reader wants the kind | executing | a copy of at most 2.6 kB |
| transaction applied | `BlockContext::publishEvents` (`BlockContext.cpp:1162`, `1226`) -> `UiEventHub::stream` (`UiEvents.cpp:1093`): a `transactionEnd` record, one store of `published`, a wake of the dispatch thread if it sleeps | executing | a store; **then `checkLag` (`UiEvents.cpp:1057-1092`): if the dispatch thread has not reached the transaction before, the executing thread waits on a mutex and a condition variable for up to `socket-lag-budget` (50 ms), once per episode of lateness**; and up to the index budget for the history indexer (`1032-1055`) |
| dispatch | the hub's thread reads the ring from its cursor, checks each event (`wellFormed`, `UiEvents.cpp:396`), matches `(service, account) -> subscribers` and gives each matched connection entries that point into the ring | dispatch | a thread wake-up, then per event and per matching subscriber |
| copy out | each connection, on its HTTP thread, copies its events out of the ring behind a header that makes a packed `EventsOfBlock` (`copyRun`, `UiEvents.cpp:177`: the service and kind are written into the copy), and writes | HTTP | a post to the connection's strand, a copy per socket, a socket write |
| block is the head | `ForkDb::publishUiEvents` (`ForkDb.hpp:1316`) -> `UiEventHub::publish`: the `BlockEvent`, a `blockEnd` record | executing | as a transaction |
| block given up | `~UiEventBlock` -> `UiEventHub::abandon` (`UiEvents.cpp:709`, `1227`): a `blockAbandoned` record, if part of the block was told; the dispatcher sends `EventsReset(block - 1)` to exactly the sockets that were sent part of it | executing, then dispatch | |
| head reached another way | `ForkDb::uiEventsHeadIs` (`ForkDb.hpp:1331`) -> `headChanged`: everyone is sent `EventsReset(head)` | | |

So in the C++ node an event leaves for its subscribers when its transaction
has been applied in the block being built (a producer) or in the received
block being executed (a follower): two thread hand-offs (executing ->
dispatch -> connection) and a socket write after the transaction. Nothing
on the wire says the block is not the head yet. Trial runs deliver nothing.

## The Rust node as it was (per block)

`psinode-native/src/ui_events.rs`, `fork_db.rs`, `block_context.rs`.

| hop | where | thread | time |
|---|---|---|---|
| emit | `BlockContext::emit_event`: one copy into the block's own buffer (`BlockContext::events`), kept whether or not anyone is subscribed | executing | a copy |
| transaction applied | nothing | | |
| **block is the head** | `ForkDb::finish_block` / `publish_ui_events` -> `UiEventHub::publish`: the buffer moved into a channel | executing | **up to one block interval after the transaction** |
| dispatch | the hub's `ui-events` thread checks each event once, matches, builds one `EventsOfBlock` per subscription with the whole block's events, the `BlockEvent` last, and gives it to the socket's sink | dispatch | a wake-up |
| write | the sink queues the message for the connection's task on its service thread, which writes | service | a wake-up and a write |

A subscriber saw an event when its block was the head: after the
transaction by whatever was left of the block interval. Never part of a
block that does not become the head; `EventsReset` only on a fork switch or
when blocks were dropped.

## The Rust node now (per transaction)

New module: `psinode-native/src/ui_event_stream.rs` (the channel, the one
call of the executing thread, the consumer's loop, the one function a frame
leaves through). The matching and framing are `ui_events.rs`
(`Dispatcher::transaction`, `abandoned`, `block`).

| hop | where | thread | time |
|---|---|---|---|
| emit | as before: one copy into the block's buffer | executing | a copy |
| **transaction applied** | `BlockContext::exec`, after the commit and before the transaction callbacks: `publish_transaction_events` -> `UiEventHub::publish_transaction` -> `ui_event_stream::Publisher::publish_if_wanted` -> `publish(block_num, tx_index, tx_id, events)`. **A push onto a channel and nothing else**: no socket, no service code, no lock a subscriber could hold, no wait. The events are copied once more (the block keeps its buffer for the history indexer and for the block's own hand-off). **With nobody subscribed it is one check** (`Publisher::wanted`: three relaxed loads of counters other threads own) and nothing else: no copy, no allocation; the events stay in the block's buffer and go with the next transaction's once somebody listens, or with the block | executing | with a subscriber: one clone of the events, one clock read, one channel send. Without: three loads. A transaction that emitted nothing does nothing |
| dispatch | `ui_event_stream::run` on the `ui-events` thread -> `Dispatcher::transaction`: each event checked once, matched through `(service, account) -> subscriptions`, one `EventsOfBlock{block, sub, [the transaction's events for this subscription]}` per subscription that is sent any | consumer | a thread wake-up (the channel's), then per event and per matching subscription |
| hand to the socket | `ui_event_stream::send_to_subscriber(socket, socket_id, frame)`: THE one place a frame leaves. Today it gives the frame to the sink the socket registered when it subscribed (`WsSink`: the socket's command queue, a wake of the connection's task) | consumer | a mutex-guarded queue push, a wake-up |
| write | the connection's task on its service thread writes | service | a wake-up and a write |
| block is the head | `UiEventHub::publish(PublishedBlock)` as before. The dispatcher sees that it is the block whose transactions it delivered (same number; what was handed over is the beginning of its events) and sends only what is left: events of transactions applied while nobody was subscribed, and the `BlockEvent`. What was sent is not checked or sent again | executing, then consumer | |

A frame per transaction per subscription, each naming the block (a
frame holds more than one transaction's events only for what was applied
while nobody was subscribed). Frames of
a block are in transaction order, blocks are in order (one channel, one
consumer, one queue per socket).

**Where it applies.** The block a producer builds (`ForkDb::start_block`
sets `BlockContext::stream_ui_events`), and a received block that is
published as the head as soon as it is executed and whose predecessor was
(`ForkDb::execute_fork`: `store && prev_published`). A block of a catch-up
run (many irreversible blocks executed before any is published) is
delivered as before, whole, when it is published: its frames would
otherwise run ahead of earlier blocks'. On a follower the gain over
per-block is the execution time of the rest of the block (the block arrives
whole), not the block interval.

**The setting.** `PSINODE_UI_EVENTS_DELIVERY` in the node's environment:
`transaction` delivers as described here, `block` gives the node as it was
(a block at a time). **`transaction` is the default.** A frame can arrive
before its block is the head, and a page that reads at once would see the
block before; so a page names the frame's block in its request
(`Psibase-At-Least-Block`) and the node answers at or after it
(gofractally/psibase#2425). Until both halves of that were on head the
default was `block`. The setting costs one branch per transaction.
(An environment variable and not an option: the option list mirrors the C++
node's.)

### Rollback: one `EventsReset`

Nothing marks a frame as not final. What takes a block back is
`EventsReset{block}`: the client reads again (see "The browser side").
It is sent once per rollback, after the last frame of the block taken back
and before the first frame of what replaces it.

| what happens | what the node does | who is told |
|---|---|---|
| The producer gives up the block it is building. Every such path ends with the block's context dropped without `finish_block` having handed the block over: `ForkDb::abort_block` or a failed `ForkDb::finish_block`. `abort_block` is called by `stop_leader` (`producer.rs:489`): the head changed under the pending block (`blocknet.rs:689`, a block of another producer or a fork switch), the node stops being leader (CFT: a higher term, a change of producers that leaves it non-voting, `cft.rs:257-529`; BFT: a view change, `bft.rs:363`, `896`), it may not sign (`stand_down`, `consensus_record.rs:1816`), the node shuts down (`producer.rs:718`); and when `start_block` or booting fails (`producer.rs:398`, `540-560`). `finish_block` fails when the node is not a producer of the next block, the pending block does not follow the head, the block cannot be written, the state of its header cannot be made, its proof cannot be read, or the store's head cannot be moved (the first five before the head moves: gofractally/psibase#3434) | the context's `ui_event_stream::StreamedBlock` is dropped unpublished -> `Publisher::abandon(block_num)` -> `Dispatcher::abandoned` | exactly the sockets that were sent part of that block: `EventsReset(block - 1)` |
| A received block fails while it is executed (after some of its transactions were applied) | its context goes, and the `StreamedBlock` with it -> `abandon` | the same |
| A received block is executed and never published as the head | `ExecutedBlock::ui_stream` (the `StreamedBlock`, moved out of the context) is dropped by whoever held it (`ForkDb::executed_ui_stream`) -> `abandon` | the same |
| A block in progress ends without a word (no path is known that does; kept as a second line): the next transaction published is of another block number, or its index does not go on; or the block that becomes the head has fewer events than were handed over | inferred by the consumer (`Dispatcher::transaction`, `Dispatcher::block`) | the sockets that were sent part of it, before the first frame of what follows |
| A fork switch executes a block at or below the last block delivered | seen at that block's first transaction (`Dispatcher::transaction`: `block_num <= last_num`) | everyone: `EventsReset(block - 1)`, then the other fork's frames |
| A fork switch whose blocks emitted nothing; a head reached without executing (a fork switched back to) | `Dispatcher::block` (`previous` is not the last block delivered), `Dispatcher::head_is` (`ForkDb::ui_events_head_is`) | everyone |
| The consumer was too far behind and events were dropped (below) | at the next block that becomes the head | everyone: `EventsReset(that block)` |
| The node restarts or stops | the connections end with the process | every client (its socket closes; it connects again and reads again: `host/events.ts`, `lost`) |

A fork that fails half way and returns to the old head can send a socket
more than one reset (one for each direction): each is a rollback.

**The guard.** `StreamedBlock` is made by the block's context at its first
hand-over and says "abandoned" when it is dropped, unless whoever hands the
block over as the head told it `published()` (`ForkDb::finish_block`,
`ForkDb::publish_ui_events`). So a way for a block to end that is added
later is covered without a line for it.

**An execution that is not committed** (`exec` without `commit`; no caller
does it today) leaves no event in the block's buffer, whether it succeeded
or failed: nothing of it can reach a later frame, the indexer or the
block's hand-off.

### A slow subscriber, a slow consumer

* **A socket that does not read** (`WsSink`, unchanged): it holds at most
  256 kB not yet written and nothing older than 5 s; a frame it cannot take
  ends it: unsubscribed and closed with `1008 "too slow"`. The client
  connects again and reads again. Nothing waits for it.
* **The consumer behind the executing thread**: the channel holds at most
  4,096 transactions' events or 4 MiB of them, and 64 blocks
  (`MAX_TRANSACTIONS_WAITING`, `MAX_BYTES_WAITING`, `MAX_BLOCKS_WAITING`).
  Subscriptions (and sockets saying they go) are in the same channel, so
  that a subscription and the blocks around it are in one order; at most
  8,192 of them wait (`MAX_SUBSCRIPTIONS_WAITING`): one more subscription
  is refused (`socketSubscribe` answers EAGAIN, `x-events` closes the
  socket, the client connects again), and a departure that is not queued
  is found by the consumer at the next block. (What the executing thread
  itself adds beside events is one item per abandoned block and per head
  change.)
  One more transaction or block is dropped and counted; nothing more of the block in progress is
  sent; at the next block that becomes the head every subscriber is sent
  `EventsReset(that block)` and delivery goes on from the block after. That
  is the marker a client acts on: it reads again. The executing thread never
  waits (the C++ waits up to 50 ms, once per episode).
* **The consumer late by more than `socket-lag-budget`** at a transaction
  or a block: it first ends the hundredth of the subscribers with the most
  waiting (as before, now also checked per transaction).

### Counters

Per thread, each on its own cache line, summed or subtracted by whoever
reads: `ui_event_stream::PublisherCounters` (written by the executing
thread: transactions and bytes handed over, blocks, what was dropped, blocks
abandoned), `SubscriberCounters` (written by the threads that subscribe,
once per client message), `ConsumerProgress` and `ui_events::Counters` (written by the
consumer: what it took, frames, resets, blocks taken back, subscribers
shed). The bound on the channel is the difference of the two ends' counts:
no counter is written by two threads. (Before: `UiEventHub::waiting`, an
atomic both threads wrote with `SeqCst`, per block.) Nothing reads them
but the tests, except the hand-off's (the member `marked` of
`/native/admin/perf`, below).

### Trial runs

Not delivered, in either node. The hook would be
`BlockContext::publish_transaction_events` for an `exec` without `commit`
(the speculative run), with a kind of item of its own in the channel so that
a consumer can tell "a trial said" from "a block has". Not built: the
trial-run code is another session's.

## Marked events leave the node when their block is irreversible

(#2856. The Rust node only: the C++ node has no outlet, #2857. It holds
the rule of the row below and does nothing else.)

A UI event that carries the notify mark is sent to the sockets like any
other. It is also the one kind of event that may leave the node for
somebody who has no page open, and what has left cannot be taken back. So
the wait for final is here, in the node, and nowhere after it:

```
executing thread          dispatch thread                 node's thread
  block N is the head  ->   outbox keeps N's marked events
  commit point is N    ->   N is the block kept? release ->  x-notify::marked(N)
```

* **The outbox** (`psinode-native/src/ui_events.rs`, `Outbox`) is the
  dispatch thread's. It keeps ONE chain: the blocks that became the head
  since the last irreversible block it knows, each the next of the one
  before by id (a block's header names its parent), with the events of
  each that carry the mark and name readers. A block that is not the next
  of the newest one replaces what is at and above its number; if what is
  left does not end in its parent, all that is kept is taken back.
* **Irreversible is the node's own commit point**, with that block's id:
  `ForkDb::commit` tells the hub when `commit_index` moves
  (`UiEventHub::committed`). It is NOT a block header's `commitNum`: with
  BFT and more than one producer that is one producer's word, which the
  node does not act on (it commits on its own count of confirmations,
  `bft.rs`). The blocks of the chain up to the committed number are
  released when the chain's block of that number IS the committed block.
  If it is another block, the chain kept is of a fork that lost: all of it
  is taken back. A commit point that is said before its block has come
  through (it happens: a single producer) is settled when the block comes.
* **The outlet** (`psinode-http/src/marked.rs`, `Handoff`): one job for
  the node's thread per released block that has a marked event. That
  thread calls the node-local service `x-notify`, action
  `marked(block: MarkedBlock)`, in `rpc` mode, with no sender, as it calls
  a timer's callback. `MarkedBlock{block, id, time, events}`;
  `MarkedEvent{service, type, readers, data}` (`rust/psibase/src/ui_events.rs`,
  `UiEvent.hpp`): the type as a subscriber is sent it, with the how-soon
  step in it, and the accounts the service named. A service that takes
  this action must refuse a call that has a sender.
* **Off unless a row says on.** `MarkedOutletRow{on}` (`nativeSubjective`,
  table 29, one row). A put or a removal of it is taken from the code of
  the LOCAL service `x-notify` and from nobody else ("Only x-notify may
  turn the hand-off of marked events on or off"); both nodes hold that
  rule, so that one set of packages boots on both. The Rust node reads
  the row when it begins to serve and whenever it is written, on whichever
  thread ran the request. Off: no outbox, the executing thread does not
  say where its commit point is (one borrow and one load per commit),
  nothing is called. A node without `x-notify`, or where nobody has a
  device registered, does no work for this.
* **What the executing thread pays when it is on:** one item on the
  channel per move of the commit point (a number and an id). It is not
  sent when the dispatch thread is 64 blocks behind. The marked events
  ride in the block the thread hands over anyway. It never waits.
* **Bounds,** all named in one place with what each means
  (`ui_events.rs`, `marked_bounds`): the outbox keeps at most 1,024
  blocks, 16,384 marked events and 4 MiB of their data (the oldest go);
  at most 256 released blocks wait for the node's thread (one more is not
  taken); the commit point is not said while the dispatch thread is 64
  blocks behind. They are constants: an option for one has to be taken
  by both nodes' option parsers, and none is. What goes over a bound is
  dropped and counted. A call that fails is counted, logged (the
  first, then at each doubling) and not made again; it does not turn the
  hand-off off.
* **Once.** A block leaves the outbox when it is released, so nothing is
  handed over twice by a running node, and nothing that was taken back is
  handed over at all.
* **What is NOT handed over** (so `x-notify` must not count on every
  marked event): the blocks the node did not execute one at a time as its
  head (a node that catches up, and it should not notify about the past
  anyway; a fork switch over more than one block), blocks dropped on the
  way to a dispatch thread that is too far behind, what is over a bound,
  and the marked events that waited for final in a node that stopped (the
  outbox is memory). The first kinds are counted as taken back or dropped
  where the hub can see them; the last is not counted anywhere.
* **Counters**, the member `marked` of `/native/admin/perf` (absent on a
  node without a hub): `on`; `waiting` (marked events in the outbox);
  `handed`, `blocks` (released); `takenBack`; `dropped`; `lag`, `lagMax`
  (how many blocks the newest block was ahead of the block handed over,
  at the last hand-over and at most: the wait for final in blocks);
  `callsWaiting`, `calls`, `delivered`, `failed` (the node's thread).
  Each counter has one writer.

How long a marked event waits for final, measured in the consensus
simulation (`consensus_sim/marked.rs`; one block a second, a marked event
in every block, the wait in blocks as `lag` counts it; the same for five
seeds):

| chain | links | wait, blocks |
|---|---|---|
| CFT, 1 producer | - | 0 |
| BFT, 1 producer | - | 0 |
| CFT, 4 producers | 30 ms | 0 on the leader, 1 on the others |
| CFT, 4 producers | 900 ms | 1 on the leader, 2 on the others |
| BFT, 4 producers | 30 ms | 0 |
| BFT, 4 producers | 900 ms | 1 or 2 |

(0: handed over before the next block is the head. CFT: the leader has a
block irreversible one round trip after it is made, the others learn of it
from the next block's header. BFT: every producer by its own count, three
link times after the block is made.) Not measured: real machines.

## The browser side (read, not changed)

* `packages/user/Supervisor/ui/src/host/events.ts` (`received`):
  `EventsOfBlock` under the block subscription moves the head
  (`on.head(block)`); under another, `on.events(sub, block, bodies)`.
  `EventsReset` ends EVERY subscription of the socket with
  `failure("reset", "the chain switched forks")`; whoever made a
  subscription asks again (a new query, answered at a block, events after
  it). The socket stays. `EventsGap` ends one subscription the same way. A
  message it cannot unpack is dropped silently.
* `packages/user/Supervisor/ui/src/own-events.ts` (the stopgap for pages):
  events, a reset or a gap all mean "something changed": the page is told
  and asks its service again.
* `rust/psibase_client_plugin/src/stamp.rs`: a row the client wrote from
  its own transaction is provisional for 5 s or until a read stamped at its
  block or above confirms it; "`EventsReset` on the socket makes every
  provisional row stale at once: read again, and the answer stands".

So today's clients do re-query on the reset, all subscriptions of the
socket at once, which is what a rollback needs. One thing to know (it is so
on the C++ node already): **an event of block N now arrives while the head
is still N - 1. A client that reads over HTTP the moment it sees the event
is answered at N - 1, without the event's effect.** The event's data is
right; a re-read is only as new as the head. A client that re-reads on
events should do it when the head reaches the event's block (the
`BlockEvent`, `on.head(block)`), or use the event's data. `own-events.ts`
tells the page at once ("something changed"); whether a page then reads too
early was not tested here.

## Latency, measured

`ui-events` phase of `live/sync_live.py` (`live/ui_events_client.py`): one
producer with 1 s blocks, on this Mac, nodes on unix sockets. A client
subscribes to the test service `ui-emitter` and to the block event, then
pushes transactions one after another (`wait_for=applied`, which was the
level then; the client pushes at `block` since gofractally/psibase#2419,
so its answer now waits until the block is the head and the two measures
below that use `answered` are of the node as it was), each emitting
one public event, with a pause of 0.15 to 0.85 s between them so that they
fall anywhere in the block interval. Times are taken in the client:
`t0` just before the push is written, `answered` when its answer is read,
`event` when the event's frame is read, `block` when the `BlockEvent` of
the block the frame names is read.

One run, 2026-12-06 05:09 to 05:14, 150 transactions per node, release
builds of this tree (wasmtime). Load average of the machine (18 cores,
other sessions' work on it): 12.6 when it began, 13.8 when it ended. The
raw timings of every transaction are the phase's `timings-*.json`.
Milliseconds.

**Push to event** (`event - t0`): what a page waits for the event of its
own transaction.

| node | median | p90 | p99 | max |
|---|---|---|---|---|
| Rust producer, before (a block at a time, `PSINODE_UI_EVENTS_DELIVERY=block`) | 499.4 | 871.9 | 995.5 | 996.9 |
| **Rust producer, now (a transaction at a time)** | **2.2** | 5.4 | **7.7** | 10.1 |
| C++ producer | 2.1 | 5.0 | 17.5 | 24.9 |
| Rust follower of the Rust producer, now | 540.1 | 915.1 | 1006.2 | 1006.5 |

**Event to block** (`block - event`): how long before its block was the
head the event was on the socket.

| node | median | p90 | p99 |
|---|---|---|---|
| Rust producer, before | 0.0 | 0.0 | 0.0 |
| Rust producer, now | 535.9 | 910.7 | 996.7 |
| C++ producer | 523.1 | 894.3 | 988.3 |
| Rust follower, now | 1.4 | 2.0 | 4.0 |

**Answer to event** (`event - answered`): the event against the answer to
the push. Rust now: median -0.4, between -3.9 and -0.3 (the event's frame is
read before the push's answer, every time). C++: median -0.4, between -1.4
and -0.2. Push to answer was the same on all three (median 3.0, 3.0, 2.6).

What the numbers say:

* Before, a page waited for the rest of the block interval: uniform over
  0 to 1 s, median half a second. Now it waits about 2 ms, the same as on
  the C++ node at the median, and less at the 99th percentile in this run
  (7.7 against 17.5; one run of 150, so the tail is two transactions: not
  a claim that the Rust node is faster).
* The event's frame reaches the client before the answer to its own push
  on both nodes.
* On a follower nothing changes that a person would notice: a block
  arrives whole when it is produced, so its events arrive then (median
  540 ms after the push here), a millisecond or two before the block's own
  event, a frame per transaction.

The hops inside the node (the channel push, the consumer's wake-up, the
socket's queue) were not timed separately: together with the client's
socket read they are inside the 2.2 ms, with the push's own way to
being applied (HTTP, the queue, execution). The event is read 0.4 ms before
the push's answer, which is the only bound on them this run gives.

Not measured: many subscribers, events with large audiences, a node under
load, TLS, a browser.

How to run it again (with the build tree `$B`, the Rust node's tools `$T`):

    python3 rust/node/psinode/live/sync_live.py --build $B --phase ui-events \
      --psinoder $T/psinoder --tools $T --state-dump $B/rust-node-fixtures/state-dump-target/wasm32-wasip1/release/state-dump.wasm \
      --aot-cache $B/rust-node-fixtures/aot-cache --events-count 150

`ctest -R rust-node-live-ui-events` runs the same phase with 60
transactions per node and checks the order, the framing and that an event
is there before its block (it does not assert the milliseconds above,
except that the median from an event to its block is over 100 ms and the
median from the answer to the event under 250 ms).

## Tests

* The notify mark (#2853): `psinode-native/src/ui_events.rs`,
  `the_notify_mark_is_kept_only_on_a_ui_event_with_named_readers` and the
  mask cases in `type_masks`; the tester's twin in `psitest-chain/src/chain.rs`;
  the SDK's bytes in `rust/psibase/src/history_event.rs`; a service on a
  chain in `rust/test_contract`. The C++ node's twins are in
  `UiEventsTests.cpp` and `packages/psibase_tests/test/test_emitted_events.cpp`
  under the same name, with the same types and the same packed bytes.
* The hand-off of marked events (#2856):
  `psinode-native/src/ui_events.rs`, 10 unit tests of the outbox (off
  until turned on; once, when irreversible, and how long it waited; only
  what carries the mark and names somebody; a commit point said before its
  block; a block forked away; a block not built on what is kept; the
  bounds; an outlet that takes nothing; turned off; through the hub's own
  thread). `psinode-native/tests/ui_event_publish.rs`,
  `a_marked_event_leaves_the_node_when_the_fork_database_commits_its_block`:
  a real fork database. `psinode-http/src/marked.rs`, 3 unit tests (the
  bound on waiting calls, a stopped node, the perf member).
  `psinode-http/tests/marked.rs`, 2 tests on a real node with the C++ test
  service `MarkedOutletWriter` as `x-notify`: the row turns it on from
  whichever thread, another local service turns nothing on or off, a
  block is given once with exactly its marked events (the service decodes
  what the node packed), a fork, a call that fails, off, and a node that
  starts with the row on. `psinode/tests/consensus_sim/marked.rs`, 6
  tests on real nodes under the real consensus code: what every node
  hands over is its irreversible chain, in order and once, through 30
  random partitions with CFT and with BFT and through a leader killed and
  started again three times; and the waits of the table above. The rule
  of the row in both nodes: `packages/psibase_tests/test/test_subjective.cpp`,
  "only x-notify's own code writes or removes the row of the marked
  events' outlet", run by the C++ tester and by the Rust tester.
  Not tested: real machines; the real `x-notify` (#2854), which is not
  written yet.
* `psinode-native/tests/ui_event_publish.rs`, 3 tests on real block
  contexts and a real fork database, with a `transact` that emits for every
  transaction: an execution that is not committed publishes nothing, ever
  (it fails without the truncation); with nobody subscribed 10,000
  publications allocate nothing (a counting allocator) and a subscriber
  that arrives inside the block is sent the whole block; a block is said to
  be abandoned by the context dropped, by `ForkDb::abort_block`, by a
  received block that fails in `execute_block_state`, by an executed block
  left unpublished, and not by `finish_block` or a published block.
* `psinode-native/src/ui_event_stream.rs`, 11 unit tests (with the bound on
  waiting subscriptions and the guard): a frame per
  transaction in order and blocks in order; two subscribers with different
  filters; an abandoned block (one reset, only to those sent part of it); a
  block given up without a word; a fork switch below the last block
  delivered; a subscription made inside a block; `publish` only pushes
  (nobody reading; and the socket is given its frames on another thread);
  the bounded queue and the reset that marks what was dropped; the
  per-block setting.
* `psinode-http/tests/events.rs`,
  `a_subscribed_socket_is_sent_each_transactions_events_as_it_is_applied`:
  the same over a real WebSocket through `x-events`, the chain's side
  played by the test.
* The `ui-events` live phase: real nodes, a producer and a follower.
* Not tested on live nodes: a producer abandoning a block that holds a
  transaction (a single producer never does).
