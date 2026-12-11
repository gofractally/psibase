# Block stream: a block sent while it is built

Status: PROPOSED. Nothing here is built. The owner gave the flow on
2026-12-10; where a sentence is his decision it is marked (owner). The rest
is the design that follows from it and from the code as it is, and the open
points are listed in section 10.

No rule of blocks changes. A block, its header, its id and its signature
are what `block-sections.md` and `header-v2.md` say. The stream is a second
way for a block's content to reach a node, ahead of the block; a node that
does not get it, or cannot use it, takes the whole block as today.

## 1. Aims

1. A transaction is routed to the leader, not sent to every producer
   (owner).
2. Every node builds the block the leader is building, in the leader's
   order, while the leader builds it. When the leader closes the block the
   others have it already, compare, and acknowledge (owner).
3. No computation is done twice that can be done once (owner). The count
   that results is in section 8.
4. A dry run is against the leader's latest partial block, so a transaction
   that conflicts with the block in progress is refused early (owner).
5. Latency from the signing of a transaction to the receipt of the block
   that holds it is measured, by a time in the memo (owner).

## 2. Terms

- **Origin**: the node a client pushed the transaction to.
- **Hop**: a node between the origin and the leader on the route.
- **Open block**: the block a node is building, on the leader from its own
  queue, on every other node from the leader's bundles.
- **Partial state**: the state of the open block after the last bundle
  published (section 5). It is named by `(previous, count)`: the id of the
  block the open block builds on and the number of its transactions the
  published state holds (`count` 0: the state of `previous`, before
  any).
- **Dry run**: the trial of a transaction (speculative mode) with the check
  of its claims.

## 3. From the client to the leader

### 3.1 Origin

The origin checks the claims and dry-runs the transaction on its worker
threads against its partial state. If it fails the client is answered and
nothing is sent. If it passes the origin sends `TransactionRelay` (section
6) to the peer that is the next hop of its route to the current leader
(CFT: the leader of the term; BFT: the leader of the view), and keeps the
transaction.

An origin need not be a producer. `TransactionRelay` carries no producer
signature: the transaction is signed by its sender, and each node that
takes it applies the rule of 3.2 to the connection it came on. (Today a
push to a node that is not a producer is dropped in
`send_producer_messages`; this removes that.)

### 3.2 A hop

What a hop does before it sends the transaction on depends on a setting of
the connection it arrived on (owner). Two levels:

- **Trusted**: the hop takes the sender's word that the claims were
  checked. It reads the annotation `checkedAt = (previous, count)` and dry-runs
  the transaction (without the claim check) only if its own partial state is
  past `checkedAt`; if it is not, it sends the transaction on unchanged.
- **Not trusted** (the default): the hop checks the claims and dry-runs
  before it sends on.

A hop that dry-runs sets `checkedAt` to its own partial state when it sends
on. A hop whose dry run fails sends nothing on and sends
`TransactionRefused` to the peer the transaction came from; that peer does
the same toward the peer it had it from, and the origin answers the client.
For this each node remembers, per transaction id, the peer it came from,
until the transaction is in a block or has expired, within a fixed bound of
entries.

A hop that has the id already (pending, in its open block, or in the chain)
does nothing with it: the lookup is before anything is run (as
`claude/rtransact-relay` does for `recv`).

A check of claims a node made is kept (the verify token) and is not made
again when the transaction comes back in a bundle.

### 3.3 Leader

The leader's worker threads check the claims and dry-run every transaction
against the leader's partial state; only a transaction that passed is
attempted on the block thread (owner). The block thread applies it into the
open block. A transaction that fails there is left out and
`TransactionRefused` goes back as in 3.2.

## 4. From the leader to everyone

### 4.1 Bundles

After each transaction is applied the block thread appends it (its bytes as
signed, the subjective data recorded, its proofs) to a buffer and goes on.
A second thread, the bundle thread, takes all that the buffer holds, makes
one `BlockBundle` (section 6) of it, signs it and hands it to the peers;
then it takes what has gathered meanwhile (owner). A bundle is therefore as
large as the load makes it, and the cost of signing is per bundle.

The first bundle of a block, `seq` 1, begins with what a node needs to open
the block: the header members known at the start (`previous`, `blockNum`,
`time`, `producer`, `term`, `previousDelta`) and the block's parts that are
set at its start (`deltaCommits`, `deltaSet`). The `startBlock` transaction
is the block's first transaction and is in this bundle like any other.

Each bundle carries a running hash,
`h(seq) = sha256(h(seq-1) ++ sha256(bundle body))`, `h(0)` being the hash
of the start members, and the producer's signature of
`"block bundle" ++ h(seq)`. One signature so covers all the block so far.

Bounds: the transactions of all bundles of a block are held to the limits
of a block; a bundle that takes the stream past them is refused. A bundle
is not made more often than a least gap (a node setting; 10 ms proposed),
so that a light load does not make a bundle of every transaction.

### 4.2 Who gets bundles

Every peer that blocks are sent to, producer or not. A node passes on a
bundle it has taken (signature good, `seq` next) to its other peers, once.

Bundles never wait behind a slow peer. A peer whose queue of frames is
above a mark gets no more bundles of this block and gets the whole block
when it is closed. (Today a full queue disconnects the peer; a bundle must
not be what fills it.)

### 4.3 A node that takes a bundle

A node acts on a bundle only if `previous` is its head, the producer is the
one it takes as the leader for that term, the signature is good and `seq`
is the next one. It then:

1. gives the claims of the bundle's transactions to its worker threads
   (those it has a token for are not checked again);
2. on the block thread, applies each transaction in order into its open
   block, with the recorded subjective data, as a received block is run
   (`BlockContext::replay_transaction`);
3. publishes the partial state by the rule of section 5.2.

A bundle that cannot be applied (a claim that fails, a transaction that
fails or does not consume its subjective data, a limit passed): the node
drops its open block, takes no more bundles of that block, and waits for
the whole block, which it judges as it judges any block. It does not vote
on the strength of a bundle. Two bundles with the same `(previous, term,
seq)` and different content, both signed, are kept and logged as evidence;
nothing acts on it in this version (section 10).

### 4.4 Closing

When the block's time is up the leader finishes the block as now and sends
`BlockClose`: the last `seq`, the full header and the block signature (and
`auxConsensusData`). A node whose open block has all bundles through that
`seq` finishes its own block and compares its header with the one received,
member by member; if they are the same it has the block: it stores it,
makes it its head, and under BFT sends its prepare. It never received the
body as a block.

If they differ, or bundles are missing, the node drops the open block and
asks for the whole block (`BlockParts`, as today).

`failedEvents` is made at the end of the block on the leader and is read at
the start by a node that runs a received block. `BlockClose` carries it;
how the index threads of a following node work without it until then is
open (section 10).

### 4.5 The seal

When a node first holds the proof that a block is irreversible (BFT: the
commits of a quorum; CFT: the leader's `commitNum`) it sends it to its
peers at once as `BlockSeal`, and does not wait for the next block's header
to carry it. A node that verifies a seal commits the block and passes the
seal on, once.

## 5. The partial state, and the threads

### 5.1 Why the leader does not publish as it goes

A state other threads can read is a root of the copy-on-write tree that is
shared. While the block thread alone holds the root it writes nodes where
they are. Once a root is published, every node on the path of the next
write to it is copied first, for each path, again after each publication. A
leader that published after every transaction or bundle would pay that copy
over and over on its hottest rows, on the one thread that bounds the
chain's throughput. So (owner):

- A block has ONE open write transaction on the leader's block thread.
- Each transaction is applied in a transient delta of its own over it. A
  transaction that succeeds has its delta merged into the open transaction;
  one that fails has its delta dropped, and has cost the tree nothing.
- The open transaction is published, and a new one begun, once every
  0.25 s (owner), and when the block is closed.

Dry runs therefore read a state that is behind by at most 0.25 s. That is
safe: the block thread is what decides, and a transaction that passes a
stale dry run and conflicts is refused when it is applied.

### 5.2 One rule for every node

Every node publishes its open block's state **once every 0.25 s** (a node
setting; the aim the owner set): between two transactions, when 0.25 s
have passed since its last publication and something was applied since,
and when the block is closed. With blocks of one second that is four
publications a block. A following node applies bundles as they come and
publishes by the same clock.

A reader never waits. It takes the state that is published at the moment
it starts, which is that of the last batch finished, and reads it to its
end; a batch that is being applied is not seen and is not waited for. A
publication replaces the pointer and does not disturb a reader that holds
the state before it.

Dry runs and claim checks read the newest published state for the head,
else the head. Queries read the head. The `PartialState` a dry run read is
`(previous, count)` of what was published, and is what goes into
`checkedAt`.

### 5.3 The state machine

The block thread of a node is in one of three states:

```
IDLE(head)
  leader: the block's time has come        -> OPEN, source = own queue
  other:  bundle 1 on head from the leader -> OPEN, source = bundles
OPEN(previous, count)
  input has a transaction -> apply it in a delta:
                               ok   -> merge, count += 1, append to the log
                               fail -> drop the delta (leader: refuse it;
                                       other node: -> DROPPED)
  0.25 s since the last publication, count changed -> publish
  input is empty          -> wait
  close (leader: the block's time is up; other: BlockClose and all bundles
         through lastSeq applied, headers the same)
                          -> the block is the head -> IDLE(new head)
  leader or head changes, a bundle is missing or bad, headers differ
                          -> drop the open transaction -> DROPPED
DROPPED(previous)
  takes no bundle of that block; the whole block or a new head -> IDLE
```

The leader and the others run the same code; they differ in where
transactions come from and who closes. The leader is never in DROPPED for
its own block: it goes from OPEN to IDLE by `abort_block` as today.

### 5.4 What passes between threads

Three things, each one way, none of which the block thread waits on:

1. **Into the block thread**: one queue. On the leader the worker threads
   put validated transactions in it; on other nodes the network thread puts
   bundles in it. "Input is empty" is this queue being empty.
2. **Out of the block thread**: one log of the open block, written only by
   the block thread, to which it appends `Start`, each applied transaction,
   and `Close` or `Abort`, and a counter of entries. On the leader the
   stream thread reads from where it last stopped up to the counter, signs
   that as a bundle and sends it; `Close` makes it send `BlockClose`. It is
   the only thread that sends stream messages, so they leave in order. The
   same reader makes the one `sequenced` notice to the service per bundle.
3. **The published state**: one pointer, replaced by the block thread, read
   by any thread without a lock.

Nothing else is shared. The stream thread and the workers never touch the
open transaction.

Measured (`psinode-native/tests/publish_cost.rs`, a loaded machine, 1M
rows): a publication folds the rows changed since the last one, about 2 us
a row in thousands, and is not extra work, since closing the block would
do it; the writes after it are not slower; a reader that holds an older
state is not disturbed. What grows with the block is the history database:
its rows are kept aside until the block is closed and every publication
applies all of them again to a copy, about 1 us a row each time (100 ms
when 100,000 are kept aside). At four publications a block that is borne;
a publication after every transaction is not, unless the published state
leaves the history out, which a dry run does not read. That is open.

## 6. Messages

Numbers 50 to 54 are free. Forms are PSSZ and are held to exact bytes as
`header-v2.md` section 4 says.

```
50 TransactionRelay  { trx: SignedTransaction, checkedAt: PartialState }
51 TransactionRefused{ id: Checksum256, at: PartialState, reason: string }
52 BlockBundle       { previous: Checksum256, blockNum, term, producer,
                       seq: u32, firstIndex: u32,
                       start: optional<BlockStart>,      // seq 1 only
                       transactions, subjectiveData, proofs,  // as sections
                       runningHash: Checksum256, signature: bytes }
53 BlockClose        { lastSeq: u32, header: BlockHeader, signature: bytes,
                       auxConsensusData: optional<bytes>, failedEvents }
54 BlockSeal         { blockId: Checksum256, proof: bytes }

PartialState { previous: Checksum256, count: u32 }
BlockStart   { time, previousDelta, deltaCommits, deltaSet }
```

A peer says in `InitMessage` whether it takes bundles; one that does not
gets whole blocks only.

## 7. When things go wrong

- **A bundle is lost or late at one node**: that node takes the whole
  block. No other node is affected.
- **The leader stops within a block**: no `BlockClose` comes. On the change
  of leader every node drops its open block. The transactions of the
  bundles are kept by every node that applied them, claims checked; the
  next leader was one of those nodes and puts them at the front of its
  queue. Nothing is sent again for them. (Today transactions taken into a
  block that is abandoned are lost: `producer.rs:762-768`.)
- **A transaction is in no bundle**: its origin sees every bundle. If the
  leader changes, or a time passes (proposed: two block intervals), and the
  transaction is in no bundle and not refused, the origin sends it again
  toward the leader of the moment. The leader's lookup makes a second copy
  cost nothing.
- **The route changes while a transaction is on it**: the hop that holds it
  sends it by its route of the moment; a hop with no route sends
  `TransactionRefused` with that reason and the origin sends again later.
- **A trusted peer passes a bad transaction**: the leader's own dry run
  refuses it; the cost is the relay and one dry run at the leader. The
  refusal goes back along the route, so the peer that trusted can see whom
  it trusted.
- **A leader that sends bundles it does not close, or two streams**: each
  node loses the work of one open block and falls back to whole blocks. See
  section 10 for whether more should follow.

## 8. Computation per transaction

| Node | Claim check | Runs |
|---|---|---|
| Origin | once | dry run (workers) + bundle (block thread) |
| Hop, not trusted | once | dry run + bundle |
| Hop, trusted | once, when the bundle comes | bundle; a dry run only if its state is past `checkedAt` |
| Leader | once | dry run (workers) + apply (block thread) |
| Other producers, observers | once | bundle |

The block thread of every node runs each transaction once. On the code as
it is (with `claude/rtransact-relay`): every producer makes a trial and
runs the block; a following node checks all claims of a block on the block
thread, one after another, before it runs the block.

## 9. What the client can be told

Beside the levels of `PUSH-LEVELS.md`, a level between `speculative` and
`block` becomes possible: the leader applied it, in bundle `seq` of the
block on `previous`, signed. Proposed name `sequenced`. It is the leader's
word, not a block.

## 10. Open

For the owner:

1. A node that cannot apply a bundle only falls back to the whole block
   (4.3). The earlier proposal in the book (Streamed block production) had
   it abort and vote the leader out on signed evidence. Which?
2. The least gap between bundles (4.1): 10 ms proposed. The earlier
   proposal had a fixed 125 ms.
3. The level `sequenced` (section 9).
4. Whether there is a third level of trust that never reruns (3.2 has two).
5. Whether a hop also reports that it passed a transaction on. As written
   a hop reports only a failure (`TransactionRefused`); success is seen in
   the stream. A mark per hop would be a few bytes per batch.

Design, to be settled by reading and measuring:

5. `failedEvents` and the index threads on a following node (4.4).
6. Whether the published state leaves the history database out, so that
   it can be published more often than four times a block (5.4).
7. The bundle thread needs a signer usable off the block thread.
8. The interface of section 11 is psibase-ea's proposal, not yet built on
   either side.
9. The bound on what a node remembers of where a transaction came from
   (3.2), and a false `TransactionRefused` (only the peer the node sent to
   is believed).
10. `BlockSeal` under CFT: whether a `commitNum` without a proof is worth
    passing on.

## 11. Between the node and the service (proposed by psibase-ea)

The service (`RTransact`) keeps: what is run (claim checks and dry runs are
run rows it schedules), the pending store the block thread reads, the
client's levels and answers, sending again at the origin. The node has:
messages 50 and 51, the memory of which peer an id came from, routes, the
leader of the moment, bundles.

Calls the service makes (local to the node; they work on a node that is not
a producer):

- `toLeader(trx, checkedAt) -> { routed, leader, isSelf }`. `isSelf`: this
  node is the leader, nothing is sent, the service queues the transaction
  for the block thread. `routed` false: no route now; the service keeps it.
- `refuse(id, reason)`: the node sends `TransactionRefused` toward the peer
  the id came from. At the origin it does nothing; the service answers its
  client.
- `partialState() -> PartialState`.

Calls the node makes into the service:

- `relayed(trx, checkedAt, trust, rerun)`: a `TransactionRelay` arrived.
  `rerun` is the node's answer to whether its partial state is past
  `checkedAt` (another `previous` counts as past). The node drops a relay
  whose id it remembers before it calls the service. The service: not
  trusted, claim check and dry run; trusted and not `rerun`, `toLeader`
  unchanged; trusted and `rerun`, dry run without the claim check. Passed:
  `toLeader` with its own partial state. Failed: `refuse`.
- `refused(id, at, reason)`: a `TransactionRefused` came back for an id this
  node sent on. The node passes it on by itself; the service drops its
  pending row and, at the origin, answers the client. `reason` is passed on
  unchanged and shown to the submitter; only the peer the node sent the
  transaction to is believed.
- `sequenced(previous, seq, ids)`: once per bundle applied (on the leader:
  taken by the bundle thread). The service clears the ids from pending,
  stops sending them again, and answers clients that wait for `sequenced`.
- `leaderChanged(leader, term)` and `openBlockDropped(previous)`.
- A transaction that fails when the leader applies it is told as today
  (`onTrx`), and the service calls `refuse`.

Run rows: a trial says which state it wants (partial when there is one) and
its result names the `PartialState` it ran against, which is what goes into
`checkedAt`. A verify row for a pushed transaction carries the
transaction's bytes (as gofractally/psibase#2480 also needs).

Sending again (section 7) is the service's: on `leaderChanged`, or two
blocks after `toLeader` with the id neither sequenced nor refused.

This replaces `sendProds` for transactions, `recv` from producers and the
`received` mark of `claude/rtransact-relay`, which is the interim.
