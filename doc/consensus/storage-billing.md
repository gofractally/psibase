# Storage billing: what the node counts

gofractally/psibase#2437, and gofractally/psibase#2509 for what a row costs.
The node counts, for each execution, the bytes its writes add to and remove
from the billed databases. Services read the counts and decide what to
charge; the node charges nothing and calls no service when a row is written.
This file is the definition both nodes implement. The vectors are in
`vectors/storage-billing.json`.

## The counters

An execution context is what the node makes to run one transaction, and
equally one callback, verification, query or trial run. Each has four
counters, unsigned 64-bit:

| Counter | Database |
|---|---|
| `objectiveAdded`, `objectiveRemoved` | `service` and `native`, counted together, and the keys of `merkleSet` |
| `writeOnlyAdded`, `writeOnlyRemoved` | `writeOnly` |

- All four are zero when the context starts.
- They are changed by `kvPut`, by `kvRemove`, by `kvRemoveRange`, which
  counts as a `kvRemove` of each row it removes, and by `merkleSet`; and by
  nothing else.
- `merkleSet` adds `cost(40) + cost(104)` = 216 to `objectiveAdded` where the key
  had no value, and the same to `objectiveRemoved` where it takes out a key
  that had one: the row of two hashes and the fork it puts in the state tree
  ([provable-state.md](provable-state.md)). Another value under a key that has
  one adds nothing.
- They are never decreased. Nothing a service does undoes a count: not an
  abort, not a call that fails. (A failed transaction leaves no state, so its
  counts are seen by no one.)
- A write to any other database changes none of them.
- The node's own writes are not made through `kvPut` and are not counted:
  the rows it writes when a block starts or ends (the status row and the
  record of recent blocks, native table 30, among them) and the rows of
  genesis (`claims-build.md`, 2.2).

`writeOnlyRemoved` is always zero today. It is in the result so that the
encoding does not change if removals there are ever counted.

## What a row costs

```
n       = key.len + value.len
cost(n) = n + 12 + floor(n * n / 256)     for n <= 178
cost(n) = n + 136                         for n >= 179
```

in unsigned 64-bit integers. It is the same as
`n + min(136, 12 + floor(n * n / 256))`; the form with two cases never
squares a large `n`.

| n | 0 | 1 | 16 | 41 | 64 | 128 | 178 | 179 | 1000 |
|---|---|---|---|---|---|---|---|---|---|
| cost(n) | 12 | 13 | 29 | 59 | 92 | 204 | 313 | 315 | 1136 |

- `key.len` is the length of the whole key the node stores the row under in
  its database: the prefix of the handle the service wrote through, followed
  by the key it passed. The handle's prefix includes the service's account
  where the node requires one. Nothing the store adds (the database's own
  tag) is counted.
- `value.len` is the length of the value passed. For the row that is
  replaced or removed it is the length of the value that is stored.
- One more byte always costs more: one, two or three more up to 179 (from
  178 to 179 it is two), and exactly one more after that.
- The numbers 12, 256 and 136 are in the code of the node. No row of the
  chain holds them and no action changes them. A chain that needs other
  numbers needs another node.
- A config row with `storageRowOverhead` or `storageMinObject` set (the two
  optional members the row had at its end before gofractally/psibase#2509)
  is refused where it is written, by a service or in a state delta, with
  `ConfigRow has invalid format`; where such a row is already stored the two
  members are skipped and the rest of the row is read as before, so the
  curve is for fresh chains only and nothing is migrated (Rust
  `rust/node/psinode-native/src/native_functions.rs`, `config_row_tests`).

The function is one function of two lengths, `storage_cost(key_len,
value_len)` (Rust: `psibase::storage_cost`). The node calls it for every
write it counts, and a service that wants to know what a row will be counted
as calls the same one.

**Sums that do not fit.** The function is defined for every pair of 64-bit
lengths: `key.len + value.len` that does not fit stays at 2^64 - 1, and
`n + 136` that does not fit stays at 2^64 - 1. No write reaches this. A node
refuses a key longer than `maxKeySize` and a value longer than
`maxValueSize` before it counts the write (`key is too big`, `value is too
big`: Rust `kv_put_impl` in
`rust/node/psinode-native/src/native_functions.rs`, C++ the same texts in
`libraries/psibase/native/src/NativeFunctions.cpp`), and it refuses a config
row whose `maxKeySize` is over 128 or whose `maxValueSize` is over 15 MiB
(Rust `verify_config_row`, the same file; C++ the same texts). So `n` is at
most 128 + 15,728,640 = 15,728,768 for a row that is counted by its
lengths. A row of stored code is counted by more than its length (below):
for it `n` is at most 37 + 4 * 15,728,640 = 62,914,597. The rule for larger
sums exists so that the two nodes and every service agree on every input,
not because the input occurs.

## Which writes count

A write counts exactly when the node treats the database as chargeable for
the caller's run mode (C++ `getDbWrite(...).chargeable`, Rust
`get_db_write`): the `service`, `native` and `writeOnly` databases, written
in a transaction.

**`service` and `native`** (the node reads the row that is there):

| Write | Effect |
|---|---|
| `kvPut`, no row with that key | `objectiveAdded += cost(key, value)` |
| `kvPut`, a row exists | with `c0 = cost(key, old value)` and `c1 = cost(key, new value)`: `objectiveAdded += c1 - c0` if `c1 > c0`; `objectiveRemoved += c0 - c1` if `c1 < c0`; nothing if equal |
| `kvRemove`, a row exists | `objectiveRemoved += cost(key, old value)` |
| `kvRemove`, no row | nothing |

**`writeOnly`** (the node does not read rows there: a node may not have
them):

| Write | Effect |
|---|---|
| `kvPut` | `writeOnlyAdded += cost(key, value)`, whether or not a row with that key exists |
| `kvRemove` | nothing |

**A row of stored code** (the row of `native` that holds code under its
hash: table 3, a key of 37 bytes) has two rules of its own.

1. It is counted by the larger of its length and what it states. Its
   `value.len` is

   ```
   max( value.len, 4 * inflatedSize )
   ```

   where `inflatedSize` is the member of the row that says what its code
   inflates to (`claims.md`, section 5, which has the row's bytes). The
   compiled form a node keeps is about 4 times the module, whatever the
   compressed bytes come to; and a compressed stream may be longer than 4
   times what it inflates to (it can carry bytes that give no output), which
   is then counted as any stored bytes are. The node has held `inflatedSize`
   to the code before it counts (next paragraph). A stored value that does
   not read as a code row (none that a block or a state delta wrote) is
   counted by its length.

2. IT IS NEVER COUNTED AS REMOVED. In place of the table above:

   | Write | Effect |
   |---|---|
   | `kvPut`, no row with that key | `objectiveAdded += cost(key, value)` |
   | `kvPut`, a row exists | `objectiveAdded += c1 - c0` if `c1 > c0`; nothing otherwise |
   | `kvRemove`, a row exists | nothing |

   Code is shared between the accounts that run it. An account that sets
   code another account's upload stored writes no code row and is counted
   nothing, so whoever let go of the code last would be counted the removal
   of what another's transaction was counted for, or of what nobody was (the
   code of the first block). Code is counted once, to the transaction that
   writes its row. (A `kvPut` over a code row can only write the same code,
   since the key is the code's hash: the two costs differ only where the row
   that is there states another size, which no row a block or a state delta
   wrote does.)

These hold for a row of the `native` database written in a transaction; a
node's own code rows (the node-local database) are never counted, and the
rows the first block's first action makes the node write are not counted.

A `native` row is held to the node's checks of its content first and counted
after; a row of another database is counted before it is written. A write
that is refused fails the transaction, and its counts are seen by no one.

## Reading them

```
kvGetStorageUsage() -> u32
```

A native function with no arguments. It makes the result 32 bytes and
returns 32; the bytes are read with `getResult`. They are the four counters
as they are at the call, each a little-endian u64, in this order:

```
objectiveAdded, objectiveRemoved, writeOnlyAdded, writeOnlyRemoved
```

(the pssz encoding of a struct of four u64 whose definition will not
change).

The caller must be a privileged service; otherwise the call fails with
`kvGetStorageUsage requires privileges`. A service may import the function
whether or not it is privileged: it is in the list of functions a service
may import, after `kvMax`.

The counters are those of the execution context the caller runs in, whatever
kind of execution it is. There is no separate rule for "outside a
transaction": a callback or a query has a context of its own, which started
at zero.

## What a billing service stores in its calls

Where its row names a billing service, `transact` tells it at a
transaction's end what each root action stored and, apart, what the system
stored on its own account (`endTransaction`: the members `storedByAction`
and `systemStored` of its record). **What a billing service stores in a
call of the interface is the system's own** (gofractally/psibase#3478): no
account is charged for it.

One call of the interface is made before a transaction's first root action
has returned: `startTransaction`. `transact` reads the counters before and
after it, takes what moved between the two readings out of what the first
root action is told to have stored, and adds it to the system's bytes of
the end. The other call, `endTransaction`, comes after the last root
action has returned, where everything is the system's, AND IS THE LAST
CALL OF A TRANSACTION: a transaction has exactly two calls of its billing
service.

- the reading `endTransaction` is told is taken before it is called;
- when it has returned no reading is taken for it and nobody is called.
  What the end itself stored is told to nobody in that transaction;
- it is kept, with whatever else is stored after that reading, for the
  next end (the next section), which tells it in `systemStored`.

So a billing service is told what its own end stored ONE TRANSACTION
LATER, as the system's, and once. A service that keeps a measure of what
the chain holds is behind by those bytes until then.

(A billing service that brings its figures up to the block being built
does so in the first call a block makes of it, which is
`startTransaction`.)

WHAT A BILLING SERVICE STORES WHILE A TRANSACTION'S ACTIONS RUN, called by
an action or by the check of an authority, IS IN THAT ROOT ACTION'S
FIGURE. `transact` takes no mark of a write as the system's from anybody:
the action `systemWrite`, by which the billing service bracketed such
writes, is gone. A billing service that wants such bytes charged to nobody
measures them itself and takes them off the figure it is told (the package
set's does: below).

The readings are two native calls and nothing else: no service is called
for them, and no row is written. Both forms of `transact` read at the same
points.

## A block's start, and what is stored after the last reading

The node's own transaction at the start of a block (its form is given in
`service-count.md`, "The start of a block") is counted like any other, and
no billing service is called in it (gofractally/psibase#3478). And a
transaction stores after the last reading its billing service is told,
which is the one taken before `endTransaction` is called: the billing
service may store in that call, and `transact` saves the root of the event
tree LAST, after `endTransaction` has returned, so that an event of the
proven kind a billing service emits while it settles is under the root,
and so that no code of a billing service runs after the save. So that a
billing service's
measure of what the chain holds does not drift, `transact` keeps what was
stored where nobody was told and hands it on:

- at the very end of the node's own transaction at a block's start, and
  of every transaction that was ended with a billing service, it reads the
  counters. Where its row names a billing service, and `objectiveAdded`
  and `objectiveRemoved` moved by different amounts since the reading it
  compares with (for a block's start, the one the transaction began at;
  for a transaction that was ended, the one taken before `endTransaction`
  was called), it adds the two
  differences to the one row of its table 8 (`StartBytesTable`: a record of
  two u64, `added` and `removed`; a row that is not there counts as 0 and
  0). Where they moved by the same amount, or no billing service is named,
  nothing is read from the table and nothing written;
- where that write made the row, it reads the counters once more and adds
  what the write itself moved to the row, in a second write (which is of a
  row that is there and keeps its size, and so moves nothing);
- the next transaction it ends with a billing service (every
  transaction but a block's start and the one transaction that names the
  billing service) removes the row before it reads the counters for its
  end, and adds what the row held to the system's bytes it tells
  the billing service. The removal is in that reading, so it meets the
  row's own bytes: what is told is what was stored;
- an action that names another billing service, or none, removes the row
  before anything else. Nobody is told what it held.

The write-only counters are not kept: what a block's start adds to the
write-only database is told to nobody.

WHAT THE ROW CAN HOLD BETWEEN TWO TRANSACTIONS, AND WHAT BOUNDS IT. Two
sums of 64 bits, added to without a check (they wrap like the counters
they are differences of). Between two ended transactions it holds what
the starts of the blocks between them stored, and what the one before
stored after its last reading: what the billing service itself stored in
`endTransaction`, and the save of the event tree's root (a write of the
node's status row, and what the event indexer stores in `saveMerkle`).
Each of those is one transaction's work, held to that transaction's
limits like any other (the end runs under the run limit in force when the
last action has returned); the number of blocks that may pass with no
transaction ended is not bounded, so neither is the sum. On a chain of
the package set an ordinary transaction stores nothing net after its last
reading and writes no row for it: its billing service keeps what it knows
of a transaction in memory between its two calls, and stores at the end
only where a settlement makes or frees a row of its own.

This is state, written by both forms of `transact` at the same points with
the same bytes.

### What the billing service of the package set does instead

`vserver` had an action `notifyBlock(block_num)`, which `transact` called at
every block's start: it moved the figures the service keeps of a block (the
use of bandwidth and of CPU, averaged, with the adjuster of each price; the
network's rate of taking disk, averaged, with the surge multiplier and its
controller; the running sum of the disk index and its points; the open
bars). THE ACTION IS GONE (gofractally/psibase#3478). The service keeps the
figures with the block and the time they are of, and brings them up to a
later block itself. This is state every node computes the same, so the rule
is given whole.

- THE MARKER is two fields of the surge figures in the disk pricing row:
  `block` (u32), and `time_us` (i64, NEW: the row is 8 bytes longer), the
  time of that block in microseconds since 1970. `startBilling` sets them to
  the block it runs in.
- WHERE. At the top of each of the two calls `transact` makes in a
  transaction (`startTransaction`, `endTransaction`),
  and before any other write of one of the rows
  named above: the status row is read, and where its block `B` is later than
  the marker's block `M`, the figures are rolled and stored, with the marker
  at `B` and `B`'s time. For a billed transaction that is in
  `startTransaction`, and what is stored there is the system's own (the
  section before this one).
- THE BLOCKS PASSED are `n = B - M`, numbered `j = 1 .. n`. With `T` the
  microseconds from `time_us` to `B`'s time (0 where that is not later),
  `each = T / n` and `rest = T % n` in whole numbers, block `j` is taken to
  be at `time_us + rest + each * j` microseconds, and an adjuster is handed
  that time cut down to the whole second. (A block's time is whole seconds.
  For blocks at an even pace of whole seconds these are the blocks' own
  times.)
- EACH BLOCK PASSED does what the call at its start did, in the same lines:
  the use counted enters the average over the last blocks, `(use + (N - 1)
  * average) / N`, the average as parts per million of the capacity (of the
  target rate, for disk) is counted into the adjuster at the time the
  block hands it (the next point), and the use counted is set to 0. Block 1
  takes in the use counted since the figures were written; every later one a
  use of 0.
- THE TIME A BLOCK HANDS ITS ADJUSTER. With `t` the block's time as above,
  `u` the adjuster's last update and `w` its window, in whole seconds: a
  block that is stepped by itself (the next point) and is not block `n`
  hands `min(t, u + 2 * w - 1)`, the last second by which no second window
  has run out. Block `n` hands `t`, and so do the two operations that take
  blocks at once. What a block did not hand stays in the adjuster as an
  older last update, and is taken in by the next operation handed a later
  time: one of the two at once, or block `n`. `w` is 1 for all three
  adjusters: where the blocks passed are no more than a second apart every
  `t` is at most `u + 2 * w - 1`, and each block hands its own time.
- AT ONCE, WITH THE SAME RESULT. A figure is stepped block by block while
  its average is above 0 or a use is counted. From there on each step is a
  use of 0 counted into the adjuster, and all the blocks left are two
  operations of the adjuster: one at the first of them whose time is a
  window or more after the adjuster's last update (none where there is no
  such block), and one at the last, each at its block's time. The index's
  running sum grows by `n`
  times the spot price, modulo 2^64. A point of it is due at the first block
  passed that is `max(index_window_blocks / 16, 1)` blocks or more after the
  last point kept, and every that many blocks from there; the points the
  window of the last point made has left behind are dropped but one, and of
  the points due only those are made that this keeps.
- THE BOUND. `N` is at most 255: 8 bits for bandwidth and CPU, and
  `set_disk_params` refuses a `surge_blocks_avg` over 255 (NEW: `surge_blocks_avg
  must be at most 255`). The largest 64-bit average over 255 blocks is at 0
  after 10,027 steps of a use of 0. So a roll takes at most 10,028 single
  steps and then one closed step for each of the three figures, whatever
  `n` is, and makes at most 32 points.
- THE ROUNDS OF A FALL. An adjuster's fall is a loop of one round for each
  window run out, which ends at the floor. A setter of a rate of falling
  runs that loop from 2^64 - 1 down to the record's floor, and refuses a
  rate at which it makes more than 200,000 rounds (NEW: `halving time must
  be short enough that the price falls from its highest to its lowest in at
  most 200000 steps` from `net_rates` and `cpu_rates`, and the same of
  `surge_halving_sec` and `the surge` from `set_disk_params`). With the
  floors 1 (a price) and 1,000,000 (the surge) the slowest rates taken are
  182 and 153 parts per million a window: THE LONGEST HALVING TIME IS 3,818
  SECONDS FOR A PRICE AND 4,545 FOR THE SURGE, where it was 1,386,294 for
  each. (At the defaults, 1,800 and 3,600 seconds, the loop makes 96,283
  and 158,241 rounds from the top.) A block stepped by itself that is not
  block `n` takes in one window at most, so one round; block `n` stepped by
  itself makes one fall; the two operations at once make one fall and at
  most one round more; and a roll has block `n` stepped by itself or the
  two operations, not both. So a roll makes at most 10,028 + 200,000 + 1
  rounds for each of the three figures, whatever the time passed. The roll
  that brings the figures up is taken in two parts (the next point), and
  each part may end in the two operations at once: the blocks stepped by
  themselves are those of the one roll, the fall is one, and each operation
  after the one that ended the fall finds the value at its floor and makes
  one round. So bringing the figures up makes at most 10,028 + 200,000 + 3
  rounds for each of the three figures. No loop
  is cut. The limit on the halving times is made by this loop and by
  nothing else.
- ONCE A ROLL, NOT ONCE A BLOCK: the history event `block_summary` is
  emitted for the newest block passed whose number is a multiple of 10,
  with the figures as that block's start left them (the roll is taken in
  two parts there); the open bars take one sample, of block `B`, and a bar
  whose bucket that sample is not in is emitted as closed.
- A READ STORES NOTHING and is answered with the figures rolled in memory to
  the block it runs in, by the same arithmetic: a query, a quote, the index
  (`get_disk_index`), a price. `canPushTransaction` answers by the stored
  row of bandwidth, with a use of 0 where the marker is of a block before
  the one the question names (the queue hands the block it is filling).
- ITS OWN WRITES INSIDE AN ACTION ARE NOBODY'S CHARGE, as they were while
  `transact` took `systemWrite`: a row of fuel made when an escrow is
  taken in `refresh_res` or `bill_to_sub`, the escrow's row that transfer
  frees, the rows a payment of commission makes, an account row made for
  an inviter. The service reads the node's counters before and after each
  such write (`kvGetStorageUsage`), and once as the last thing of
  `startTransaction`. At the end it works out the counters at the return
  of each root action (that reading, and what `endTransaction` says each
  root action stored, added up in order), takes each measured write off
  the figure of the first root action whose return is not before the
  write's end, each of the four counts down to nothing at the most, and
  adds what it took to the system's bytes. A write measured after the
  last root action returned is taken off nothing: it is the system's by
  `transact`'s own count. Nothing is measured inside `startTransaction`
  or after `endTransaction` has begun, where everything is the system's
  already.
- THE SIZE OF A TRANSACTION IS CHARGED AT ITS END, with its time
  (`endTransaction`; the size is told at the start and kept for it). It
  was charged in a call of its own before the first action. A payer whose
  fuel does not pay for its bytes is now run, under the limit its fuel
  affords, and refused when it is settled. The charge is to the payer's
  own fuel, as it was, whatever reserve an action of the transaction
  names.

WHAT CHANGES IN STATE against a call at every block's start. The rows named
are written by the first billed transaction of a block and not by the
block's start: after a block with no billed transaction they are as the
last billed transaction left them. What the roll stores is in the system's
bytes of the transaction it runs in, and no longer among what blocks'
starts stored. Where the blocks passed were not at an even pace of whole
seconds, an adjuster may take a window in a block earlier or later than
it did by the blocks' own times; the time passed in all is the same.
Where blocks passed were more than a window apart, a block stepped by
itself takes one window in, and the time beyond that is taken in at the
roll's end: it falls or does not by the use carried there, not by the
use of each block it passed over, and after the rises of the blocks
stepped by themselves. (One block passed is as it was, however long it
took.) A halving time over 3,818 seconds for a price, or over 4,545 for
the surge, is refused, where one up to 1,386,294 was taken. The
history has `block_summary` for one tenth block of a stretch without a
billed transaction, not for each; the bars have one sample for it.

The arithmetic is one file with no state (`service/src/roll.rs` of the
package), and its tests step the old lines block by block against it, each
block handing the time of the rule above, at 1, 2, the window, the window +
1, ten windows and 3,000 blocks passed; count the steps from the largest
figures over 4,000,000,000 blocks; count the rounds of a roll over the
longest time there is, quiet and at the largest figures; and hold a
stand-still to the same fall however its time is given out
(`service/src/tests/roll.rs`).

## What is gone

Under the rule before this one (gofractally/psibase#2437) a row cost
`storageRowOverhead + max(key.len + value.len, storageMinObject)`, with the
two numbers in the chain's config row. That is gone, whole:

- `ConfigRow` has no member `storageRowOverhead` and no member
  `storageMinObject`. Its last member is `maxServicesPerTransaction`. The node
  has no range to check for them: the messages `storageRowOverhead too big`
  and `storageMinObject too big` no longer exist. A row written with either
  member has bytes that mean nothing to a node; no chain has such a row,
  since a chain is made new (below).
- `transact` has no action `setStorageRowOverhead` and no action
  `setStorageMinObject`.
- Nothing is read from the chain when a row is counted, so there is no
  longer a rule about which configuration an execution counts with.

Gone since #2437, as before:

- The node does not call `transact::kvNotify` when a service writes. A
  write makes no call: it adds no service to the transaction's count
  (`service-count.md`, the call of kind 3), uses no level of the call depth
  and none of the stack.
- `kvGetTransactionUsage` and the per-service deltas behind it.

There is no activation height, for this change or for the one before it. A
node counts every block with the rule it has. A chain whose blocks were made
by a node with another rule (one that called `kvNotify`, or one that counted
with the two numbers) cannot be replayed or continued by a node with this
one, and the reverse: the counts are arguments of calls in the blocks, and
they differ from the first write. Nothing converts such a chain. A chain is
made new.

## Where the charge departs from the engine

The figure is a charge. It is not a measurement of the bytes the storage
engine uses for the row. It is a function of `n` alone, so that it is the
same on every node whatever the engine does; the engine's bytes depend on
more than `n`. This section says how far the two are apart.

The numbers below are computed, not measured. They come from reading the
engine's source (psitri at 54e629124b) and from arithmetic; nobody ran a
node to get them (the C++ agent's report selah-0091). They are not part of
the rule, and nothing in a node depends on them.

What is compared. The charge is `cost(n)`. The engine, by its source, with
`suffix = key.len - shared prefix` (the bytes of the key that the row's page
does not already hold for its neighbours):

- `suffix + value.len <= 128` (the value is stored in the page):
  `F * (suffix + value.len + 8)`
- otherwise (the value is stored in a node of its own):
  `round_up(29 + value.len, 128) + 8 + F * (suffix + 10)`

`F` is the page factor: the bytes of a page a row takes for each byte of its
own. It is 1.17 below unless said. 1.053 is a page with no free byte, 1.17 a
page 90% full, 1.45 a page 73% full. "High" means the charge is above the
engine's bytes, "low" below, in percent of the engine's figure.

### 1. Rows of a service: around the engine's inline limit

A row of a service shares at least 10 bytes of its key with its neighbours.
With a shared prefix of 10 and a page factor of 1.17, for `n` from the key's
length to 4096:

| key | suffix | n | the charge is | at most | at |
|---|---|---|---|---|---|
| 16 | 6 | 16 to 138 | high | 77% | n = 16 (no value): 29 against 16 |
| 16 | 6 | 218 to 243 | high | 34% | n = 243: 379 against 283 |
| 32 | 22 | 32 to 138 | high | 41% | n = 138: 224 against 159 |
| 32 | 22 | 139 | low | 25.0% | n = 139 (value 107): 226 against 301 |
| 32 | 22 | 241 to 259 | high | 31% | n = 259: 395 against 301 |
| 64 | 54 | 64 to 138 | high | 41% | n = 138: 224 against 159 |
| 64 | 54 | 157 to 163 | high | 32% | n = 163: 278 against 211 |
| 64 | 54 | 288 to 291 | high | 26% | n = 291: 427 against 339 |

Everywhere else in `n` up to 4096 the charge is within 25% of the engine for
these keys.

The under-charge. The low place is always the same `n`: the first at which
the engine moves the value out of the page, `suffix + value.len = 129`,
which with a shared prefix of 10 is `n = 139` for every key length. There
the charge is 226.

| key | lowest against the engine | at | more than 25% low for |
|---|---|---|---|
| 16 | 20.1% low | n = 139 (value 123): 226 against 283 | no n |
| 32 | 25.0% low | n = 139 (value 107): 226 against 301 | n = 139 alone (25.03%) |
| 64 | 17.1% low | n = 164 (value 100): 281 against 339 | no n |

- It moves with the key's length. Over every key of 11 to 255 bytes with a
  shared prefix of 10 the worst is 27.0% low, at key 39, `n = 139` (value
  100: 226 against 310). The charge is more than 25% low only for `n` = 139
  to 143 with keys of 32 to 43.
- It moves with the page factor. Key 32: 24.1% low at 1.053, 25.0% at 1.17,
  27.2% at 1.45 (then `n` = 139 to 142). Key 16: 19.5%, 20.1%, 21.3%. Key
  64: 15.2%, 17.1%, 21.2%. A fuller page makes the under-charge smaller and
  the over-charge of small rows larger.

The over-charge. What stays is the over-charge of rows that are stored in
the page: 41% at `n = 138` for keys of 32 and 64, and 77% for a key of 16
with no value.

### 2. The tops of the first 128-byte steps

Past the inline limit the engine's bytes go up in steps of 128 and the
charge goes up with every byte, so the charge is highest against the engine
just before a step. In the first table these are the rows `n` = 218 to 243
(key 16, at most 34%), 241 to 259 (key 32, 31%) and 288 to 291 (key 64,
26%). Later steps are within 25%.

### 3. Keys that share more, or nothing

`n` counts every byte of the key. The page stores a shared prefix once.

A long shared prefix is over-charged. With a page factor of 1.17, for a key
of 32 of which 24 are shared, of 48 with 36 shared, and of 64 with 48
shared: the charge is high from `n = key.len` up to `n` = 152, 164 and 176,
by at most 156%, 195% and 228% (the row with no value: 48 against 19, 69
against 23, 92 against 28); high again within `n` = 221 to 291 (by at most
39%, 42% and 45%) and within `n` = 381 to 419 (27%, 29% and 31%); low by
10.2% at most (key 32, `n = 153`), and never low for the key of 64.

No shared prefix is the other end. It is not a row of a service; it is here
because it is where the under-charge is largest. Page factor 1.17:

| key = suffix | n | the charge is | at most | at |
|---|---|---|---|---|
| 8 | 119 to 128 | high | 28% | n = 128: 204 against 159 |
| 8 | 129 to 132 | low | 28% | n = 129: 206 against 285 |
| 8 | 221 to 235 | high | 30% | n = 235: 371 against 285 |
| 16 | 119 to 128 | high | 28% | n = 128: 204 against 159 |
| 16 | 129 to 136 | low | 30% | n = 129: 206 against 294 |
| 16 | 233 to 243 | high | 29% | n = 243: 379 against 294 |
| 32 | 119 to 128 | high | 28% | n = 128: 204 against 159 |
| 32 | 132 to 143 | low | 32% | n = 132: 212 against 313 |
| 32 | 256 to 259 | high | 26% | n = 259: 395 against 313 |
| 64 | 119 to 128 | high | 28% | n = 128: 204 against 159 |

### What is not in the charge at all

The engine's figures above are the bytes one row occupies at rest in its
leaf page and its value node, nothing else. Neither they nor the charge
have:

- the path from the row's page to the root, which is copied on every write
  (copy on write, pages of 2048 bytes);
- the inner pages above the leaves;
- space the compactor has not yet taken back.

## Vectors

`vectors/storage-billing.json` is written by
`tools/gen-storage-billing-vectors.py`, which is a model of this document:
every number in the file is computed from the function above and from lists
of writes. It is not edited by hand. `--check` fails when the file is not
what the script writes.

- `cost`: `n` and `cost(n)`, for every `n` from 0 to 300, then for larger
  ones: the largest a service can write, values around 2^32 and 2^53, and
  the values around 2^64 - 137 where `n + 136` stops fitting.
- `costOfLengths`: `keyLen`, `valueLen` and the cost, the function as it is
  called: that the two lengths are added, and sums that do not fit.
- `sequences`: writes made in one execution, after the writes of `setup`
  were made in an earlier execution, and the four counters at the end. They
  include a row removed and one of equal cost added under another key
  (added equals removed: net zero), a replaced row crossing the end of the
  curve in each direction, rows of 178, 179 and 180 bytes, and the
  `writeOnly` rules. The first thirty are the cases of the rule before this
  one, with the same writes and the new counts.
- `usage`: the 32 bytes of a result.

The numbers of `cost` and `costOfLengths` go up to 2^64 - 1. A reader takes
them as unsigned 64-bit integers, not as floating point.

What a row of stored code is counted as is in another file,
`vectors/stored-code.json` (`counted`: rows on both arms of the `max`, on
both arms of the cost reached by the stated size and by the value's length,
and at the limit, each with what is counted when it is written and when it
is removed, which is 0; `row`: the bytes of one row), which
`vectors/claim_vectors.py` writes. The Rust node runs it in
`a_code_row_is_counted_as_four_times_what_it_inflates_to` (which also
writes a row of code the chain runs over itself, in later blocks: counted
once, and nothing more for the same row written again) and
`a_code_row_is_held_to_the_size_stated_for_it`
(`rust/node/psinode-native/tests/native_functions.rs`), with the count of
one write over a code row in `stored_code_count_tests`
(`rust/node/psinode-native/src/native_functions.rs`); the library in
`rust/psibase/tests/claims_vectors.rs`. The native node program written in
C++ counts the same way (`storedRowCost` and `countedChange`,
`libraries/psibase/native/src/NativeFunctions.cpp`); it runs the file in
`StoredCodeVectorsTests.cpp` and a row put through a transaction, and put
again, in `PsizamTests.cpp`.

Each node runs them: Rust in
`rust/node/psinode-native/tests/native_functions.rs`
(`storage_usage_is_as_the_vectors_say`) and
`rust/node/psinode-native/src/native_functions.rs`
(`the_storage_cost_is_as_the_vectors_say`), and `psibase::storage_cost` has
the check values in a test beside it.
