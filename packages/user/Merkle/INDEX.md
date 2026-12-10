# Merkle as an index service: scope

gofractally/psibase#2447, #2405. A note to be accepted before anything is
built. Branch `claude/merkle-index`: the node branch `claude/rs-index-threads`
at `812d531db` with head `b6e6226882` merged in. The contract is
`rust/node/psinode-native/INDEX-THREADS.md` on that branch; where this note
says "the contract" it means that file as it stands at `812d531db`.

The owner's rules this follows: merkle events cannot fail ("a special class,
a trusted service, with a defined workload"); they run on an index thread of
their own with no gas and no metering; at most 7 a transaction, 1,000 a
block, a value of at most 1,024 bytes, a key of 64; event threads "cannot
call other services, and can only read/write their own database"; "the
merkle index should be maintaining the tree with every insert, native can
read the root of the tree and store it in the block header"; "each indexer
does not get to know what thread it is on, it just sees the 'standard
database' mapped like other services".

## Where it stands (2026-12-09): the service is switched, on this branch

NOT TO LAND YET: the node change is consensus and has no C++ twin. This
branch (`claude/merkle-index`) has the node branch `claude/rs-index-threads`
merged in at `bc9082d263` and head at `210e831ed5`.

| Built | |
|---|---|
| The merkle service | The chain's index service that cannot fail and its event root service: `index` and `endBlock` (sender 0 only) run `merkle_core::handler` on the service's own rows, report the root after every insert, and hash with the node's SHA-256 (`psibase::host_sha256`). `setRange` is an index request to itself. `emit` and `blockStart` are gone. Its package sets the flag `indexCannotFail` and has `transact` name it the event root service |
| `merkle+1` | Reads the index's rows in database 17 under merkle's account, as of the head. The range-root leaf is found by its key: it is the last leaf of its checkpoint block |
| The typed emitter | `psibase::services::merkle::emit(key, value)`: an index request, gas 0, thread 1. Nothing is returned. Every proof is kept 30 days |
| The emitters | relay (it still checks that a message's days, the void window and the margin fit in the 30), Branding, Tokens, the echo test service, and the event macro's merkle emitter |
| Removed | `events.merkleLeaf`, `events.callAtBlockStart`, the block's tree and the block-start row in `events`, `events.saveMerkle` and `startBlock`, and `transact`'s saving of the event root and its call of `events` at a block's start |
| The service library | An events database is opened through `db` (read only for a query service); the tester polyfill has the three index calls |
| `transact` | `setEventRootService`, `setCannotFailEventLimits` (written earlier on this branch) |

**Run on the Rust tester** (`psitest-rs` built from this tree; the C++
tester cannot run any of it: the merkle package's install writes native
table 24, which the C++ node refuses):

| Package | Chain tests |
|---|---|
| Merkle | 3 passed |
| Relay (the echo service) | 31 passed: checkpoints, block proofs, names, changes of producers, voids and notices |
| Branding | 3 passed |
| Tokens | 28 passed |
| Bridge | 12 passed |
| VirtualServer | 91 passed |

**Run live** (a keyed BFT pair on the node built from this tree): the boot
passes, with Www's name event of the boot indexed (the boot order needs no
change); a message each way received on the proof of its own block; the
wrong body and the early void refused; by checkpoint as well (the
range-root leaf found as the last leaf). And the terminal client's
two-network test (`rust/clpsi/tests/two_networks_test.py`, the bridge's
send finished by clpsi): 54 checks passed.

**What an event costs on the node's path** (the tester ends a block of
280 events; the same block of 280 transactions with no event is taken
off; least of 5; load average about 8, so not clean):

| Value | The node's SHA-256 | SHA-256 compiled into the service |
|---|---|---|
| 129 bytes | 11.7 us an event | 13.7 us |
| 1,024 bytes | 20.7 us an event | 29.9 us |

So 1,000 events are about 12 ms, and about 21 ms at the largest value.
The handler alone, native with an in-memory store, was 2.7 and 4.2 us an
event: the rest is the node's cost of an event and the rows written
through it. The estimate made before the node side existed was 7 to 10
us and 8 to 12 us with a native hash: the largest value costs more than
estimated.

**Left, and whose:**

- The C++ library's merkle emitter (`MerkleEventProxy` in `Actor.hpp`)
  and the test service `EmitEvents` still call `merkle.emit`, which no
  longer exists: they need the C++ wrapper of `indexEvent`, which comes
  with the twin. Until then a C++ service cannot emit a merkle event.
- Every `rs-test-*` and `t-*` entry that boots a chain with the merkle
  package fails on the C++ tester, for the reason above.
- The rows are raw keys under the service's account, not declared tables:
  the service's schema does not describe them.

## What had to be decided or built by others (as first written)

These come first because three of them stop the work.

| # | What | Why it stops or bends the work | Whose |
|---|---|---|---|
| A | **The standard database inside an index service is not built** on the node branch (the contract's point 26: "AWAITING THE BUILD"). Today an index service opens database 17 itself and must be privileged | merkle is to use its ordinary tables. Until the node answers `db::open` on an index thread, the handler cannot open anything without the privileged flag and a database number | Rust-node agent |
| B | **`psitest` does not index** (the contract: "Index requests are numbered; nothing indexes them") | Every chain test that proves anything runs on `psitest`: Merkle's own, Relay's, Bridge's, Branding's, Tokens' proof tests, Explorer's. With merkle as an index service none of them has a leaf, a root or a proof until `psitest` runs the index work (the contract's `inline` mode would do) and `endBlock` | Rust-node agent |
| C | **The C++ node has none of it**: the three host functions, the databases, the flag, `eventRootService`, `endBlock` | A change of consensus lands in both nodes or not at all. A chain that names a root service cannot be followed by a C++ node | C++ agent |
| D | **How long a proof is kept has nowhere to travel.** `merkle.emit` takes `days` (1 to 30); `indexEvent` has no such argument and the handler is given none. It cannot go into the value: the leaf is (emitter, key, value) and nothing else | Proposed: ONE life for every merkle event, 30 days. Every caller but two passes 30 or close to it today (table below). The other way is a node change: one more number handed from `indexEvent` to the handler | Owner / coordinator |
| E | **No SDK call for `indexEvent` and `indexSetRoot`** in `rust/psibase` or the C++ library | Emitters and merkle need them. Small (two imports, two wrappers each side). I can write the Rust ones if `rust/psibase/src` is mine for this; the C++ library is not mine | Say who |
| F | **Snapshots and state deltas do not carry database 17** (the contract: "Not handled") | merkle's range tree row is in database 17 and feeds the header's root at the next checkpoint block. A node that joins by snapshot starts with it empty, computes another root there and refuses the chain | Rust-node agent, before any chain relies on it |
| G | **The flag and the root service hold from the next block** | See "At boot" below: an emit in the block that installs merkle fails its transaction | Needs a rule for the first block |

## 1. Every caller of `merkle.emit` on head, and what it becomes

`merkle.emit(thread, key, value, days) -> u32` goes away. An emitter calls
the node: `indexEvent(gas 0, thread 1, service merkle, key, value, flags 0)`.
The emitter is the caller, as now. The node refuses a key over 64 bytes, a
value over 1,024, the 8th in a transaction and the 1,001st in a block.

| Caller | Today | Becomes | Uses the return value |
|---|---|---|---|
| Tokens, a proven transfer (`Tokens/service/src/chain.rs`, `prove`) | `emit(0, proof_key, pssz(proven), 30)` | `indexEvent` with the same key and value | No |
| relay `send`, and the notice of `void` and `notify` (one function, `relay/service/src/lib.rs` `emit`) | `emit(0, message_key, pssz(record), min(days + 8, 30))` | The same key and value. The message's `seq` is relay's own count, not the merkle service's | No |
| Branding, the name event | `emit(0, "name", pssz(NameEvent), 30)` | The same | No |
| The Rust SDK's merkle emitter (`#[event(merkle)]`, `psibase_macros`, `events.rs`) | `emit(0, method number as 8 bytes, args, 1)` | The same key and value | No (dropped) |
| The C++ SDK's merkle emitter (`MerkleEventProxy`, `Actor.hpp`) | `emit(0, method number, args, 1)`, returns the `u32` | The same key and value. ITS RETURN VALUE CHANGES MEANING, see below | **Yes**: it hands the number to its caller |
| `EmitEvents::emitMerkle` (`psibase_tests`) and `test_event.cpp` | Checks the returned place is 0, then 0 and 1 | The test must stop reading the place from the call | **Yes** |
| `rly-echo.emitRaw` (Relay's test service) | Returns `emit`'s number | Returns nothing | Yes, in the action's signature only; no test reads it |
| merkle itself, the range-root leaf | Written in `blockStart`, handed to `events` as the block's first leaf | Written in `endBlock` into its own tree. No emit, no event number, counts against neither cap | - |

**The return value.** Today it is the leaf's place in the block's merkle
tree. `indexEvent` returns the event's number among ALL index requests of
the block (every thread), which is not the leaf's place once any other
index service exists, and is not the place in a checkpoint block either
way. So nothing may read a place from the call. The place is known to the
merkle index alone and is asked of `merkle+1` (`events(emitter, key)
{ block event }`), as every proof already does. The C++ proxy should
return nothing.

**What an emitter can no longer be told.** `emit` refused a key over 64
bytes and days outside 1 to 30 with its own words. The node's refusals
replace them, with the node's words.

## 2. The merkle service

One wasm, account `merkle`, flag `INDEX_CANNOT_FAIL`, named in
`ConfigRow::eventRootService`. Its tables are ordinary tables; on thread 1
the node maps them to the thread's database (blocker A).

**`index(emitter, key, value, eventNum, gas, blockNum, blockTime)`**, sender 0:

| Step | |
|---|---|
| 1. Drop | Up to two events whose expiry is before `blockTime`, earliest first (`merkle_core::index`, already written and tested on the host): their event row, key row and hash row |
| 2. Leaf | `sha256(00 ‖ pssz(emitter, key, value))`. The leaf's place is the service's own count for the block, from 0 |
| 3. Append | To the block's tree, kept in the instance's memory (the instance lives for the block) |
| 4. Rows | The event (block, place → emitter, key, value, expiry), the key index (emitter, key, block, place), the leaf hash, the block's count, the expiry index. The first event of a range marks the range as holding an event |
| 5. Root | `indexSetRoot(partition_root(count, root))` after every insert, as the owner said. The form of the root is the one on head: no proof format changes |

- **As built** (`core/src/handler.rs`): the rows are the index's three
  (event, key index, queue of expiries) and the handler's six (leaf hash,
  the block's count, the range length, a range that is growing by its
  checkpoint, a block's root, a checkpoint's range root). An insert
  writes six rows; a drop removes four, and six for a block's last event
  (its count and its root go with it); a range-root leaf's drop takes its
  checkpoint's range root too. At most seven removals an event dropped.
- **Two ranges can be growing at once**, which the note as first written
  did not say: an event in a checkpoint block is of the NEXT range and
  comes before that block's `endBlock`, which ends the range before. So a
  growing range is kept by its checkpoint.
- **A block's root is dropped with the block's last event.** A path in
  the range tree needs the roots of the range's other blocks, which
  expire up to one range length of seconds earlier. So in the last
  seconds of its 30 days (at most the range length in seconds) an event's
  proof may no longer be built. Stated, not fixed: keeping them longer
  costs a removal of unbounded size at a checkpoint leaf's drop.
  Accepted as it is: relay keeps a message's proof its days plus 8 inside
  the 30, so the last seconds of a 30-day life are never relied on.
- A tombstone (`value` absent) is refused by doing nothing: there is nothing
  to prove of it.
- **A new instance in the middle of a block** (after a trap, point 6): the
  tree is built again from the block's leaf-hash rows before the append.
  Nothing else is kept in memory only.
- It reads no status row and calls no service: the block number and time
  are arguments.

**`endBlock(blockNum, blockTime)`**, sender 0, every block:

| Step | |
|---|---|
| 1. In a checkpoint block (its number is a multiple of the range length) whose range held an event that is not a range-root leaf | The range root is computed; the range-root leaf (emitter `merkle`, key the checkpoint's number, value the root) is appended to THIS block's tree as its LAST leaf, its rows are written, and the root is set again |
| 2. Always | If the block's root is not zero, it goes into the range tree now growing, at the block's place; the row of a block that has a root is kept for `merkle+1` |
| 3. A block of a range with no event | Reads one row and writes nothing |

**What changes for a proof.** The range-root leaf was the FIRST leaf of its
checkpoint block (put there at the block's start). It becomes the LAST.
`merkle+1`'s checkpoint proof names place 0 today
(`query-service/src/lib.rs`, `EventPath { event: 0, .. }`); it will name the
place it finds. A proof carries the place, so I expect `relay-core` to
need no change; to be confirmed when built. The range a checkpoint covers
is unchanged: the P blocks before it.

**The range length.** `setRange` is a transaction; it writes merkle's table
in the chain's store, which the index cannot read. So `setRange` makes an
index request to merkle itself (emitter `merkle`, key `range`), and the
handler stores the length in its own database and makes no leaf of it. It
counts as one of the transaction's 7. As now, a range that is growing when
the length changes is given up.

**What goes away.**

| | Where | Mine |
|---|---|---|
| `merkle.emit`, `merkle.blockStart` | `packages/user/Merkle` | Yes |
| `events.merkleLeaf`, `events.callAtBlockStart`, the `EventMerkleTable` and `BlockStartTable`, the call of `blockStart` from `events.deliver` | `packages/user/Events` (C++) | I added them; say if they are mine to remove |
| `transact` reading the tree from `events` and writing `eventMerkleRoot` to the status row (`saveEventMerkleRoot`) | `packages/system/Transact` | No. On a chain that names a root service the node ignores it; it should be removed, not left |
| merkle's `callAtBlockStart` postinstall | `Merkle/service/Cargo.toml` | Yes |

The contract keeps the old path for "a chain that names no root service".
There are no such chains to keep: I would build the new path only, and
every boot set names merkle (Merkle is in every set today, through Tokens).

## 3. `merkle+1` and what "as of the head" means

- `merkle+1` reads database 17 under merkle's prefix, read only. merkle's
  proof tables are write-only tables in the chain's store today; they move.
  `Db::open` (`packages/system/Db/src/Db.cpp`) gets one line: 17 to 19 may be
  opened READ ONLY under the same prefix rule as the service database (the
  first seven bytes of the caller's account, so `merkle+1` reads `merkle`'s
  rows and nobody else's). Write stays refused there for everyone.
- **A query reads the index as of the end of its head block H**, the same
  block as the chain state it reads. So the events of H, H's root in H's
  header and the paths under it are all there together, and a proof of an
  event in the head block can be built at once. That is as today.
- **A transaction reads the index as of the block before its own.** Nothing
  of ours reads the merkle index in a transaction, and nothing should.
- A proof is still of use to another chain only from its checkpoint, once
  that block is irreversible. Unchanged.
- The node's records `merkle+1` reads (the block log, commits, producer
  changes) are unchanged.

## 4. At boot

What exists on the node branch: the flag `CodeRow::INDEX_CANNOT_FAIL`
(bit 4) and `ConfigRow::eventRootService`, both read by the node when a
block begins, so both hold from the block AFTER the one that sets them.
Nothing sets either: the package tools do not know the flag, and no
service writes `eventRootService` (the contract says so).

| Needed | Where | Mine |
|---|---|---|
| The package flag name (proposed `indexCannotFail`) in `translate_flags` | `rust/psibase/src/package.rs` | No |
| `setcode` allowing the flag (`CodeRow` flags in the C++ header, `SetCode`'s check) | `libraries/psibase`, `packages/system/SetCode` | No |
| `flags = ["indexCannotFail"]` in merkle's package metadata | `Merkle/service/Cargo.toml` | Yes |
| A privileged action that writes `eventRootService` (the row is written by `virtual-server` today, for the call limits) and merkle's postinstall calling it | `packages/system/VirtualServer`, or a few lines in a service the coordinator names | The action: no. The postinstall: yes |

**The first blocks (blocker G).** An `indexEvent` to thread 1 fails the
transaction unless the target had the flag when the block began. A boot
installs merkle and, in later transactions, things that emit: Www's
postinstall names the network, which emits the name event. If those are in
the block that installs merkle, the boot fails. Either the boot puts
merkle's install and its two settings in a block before any emitter's
postinstall, or the node takes the flag from the block's own state for the
first block. I need a ruling; I would rather the boot order, since it adds
no rule to the node.

## 5. The bound

No index service has a hash host call. Measured here, SHA-256 of the
`sha2` crate compiled to wasm with the services' release profile, in a
service on the tester's engine (wasmtime, the node's), 2,000 hashes a
transaction, least of 5, load average 5.3:

| Input | In wasm | Native (my bench, `claude/merkle-bench`) |
|---|---|---|
| 65 bytes (two hashes joined: one inner node) | 540 ns | 226 ns |
| 170 bytes (relay's record as a leaf) | 807 ns | 479 ns |
| 1,100 bytes (the largest leaf) | 4,384 ns | 2,024 ns (1,065 bytes) |

About 250 ns a 64-byte block in wasm against about 115 native: 2.2 times.

**1,000 events in a block, the handler as a whole, on the host.**
`core/src/handler.rs`, `a_block_of_1000_events` (native, speed profile, an
ordered map in memory as the store, an index that already holds 2,000
older events; least of 9 rounds; load average 11.6 to 14.3, so NOT a clean
number):

| Value | Nothing expired | Two expired events dropped an insert |
|---|---|---|
| 129 bytes (relay's record), key 41 | 2.65 ms: 2.7 us an event | 3.72 ms: 3.7 us an event |
| 1,024 bytes (the largest), key 41 | 4.25 ms: 4.2 us an event | 5.46 ms: 5.5 us an event |

- This is the leaf hash, the append, the root after every insert, six row
  writes an event (and eight removals with the drops), and the root
  reported 1,000 times. It has no node in it: no call into wasm, no
  database of the node's.
- The dearest single event of a block: 5.0 to 10.6 us across the four
  cases. In one run by place: the 1st 2.4 us, the 512th (it closes nine
  subtrees) 3.5 us, the 1,000th 3.2 us, the dearest 6.5 us.
- The end of the block: about 4 us.

**The same block in wasm on the node.** NOT MEASURED as a whole: no handler can run

yet (blockers A and B). Put together from measured parts:

| Per event | wasm hashing | With a native hash call (est.) |
|---|---|---|
| Leaf hash, 170 bytes / 1,100 bytes | 0.8 us / 4.4 us | 0.55 us / 2.1 us |
| Append (one inner hash on average) | 0.55 us | 0.3 us |
| Root after the insert (about 5 inner hashes at 1,000 leaves, and one for the count) | 3.0 us | 1.6 us |
| Hashing, an event | 4.4 us / 7.9 us | 2.5 us / 4.0 us |
| Rows: 5 puts, a read, and up to two drops of 3 rows each (the contract's 140 to 420 ns a call) | 2 to 4 us | the same |
| The node's own cost an event (the contract's stand-in handler) | 2 to 4 us | the same |
| **An event** | **8 to 12 us / 12 to 16 us** | **7 to 10 us / 8 to 12 us** |
| **1,000 events** | **8 to 12 ms / 12 to 16 ms** | **7 to 10 ms / 8 to 12 ms** |

- The native column adds 50 ns a call for crossing into the node (the
  contract's cheapest host call is 44 ns) and assumes the node's hash is no
  faster than the `sha2` crate was in my bench.
- **A host call saves about 2 to 4 ms in a full block.** It is not what
  bounds the block; rows and the node's own cost an event are as large.
- **The root after every insert is 3 ms of a full block in wasm.** Setting
  it once in `endBlock` instead costs 5 hashes a block. The owner allowed
  either ("I suppose it is probably more efficient to calculate the tree
  once at the end of the block"). I would set it after every insert as
  written above, because of what a trap in `endBlock` then leaves (point
  6), unless the 3 ms matter.
- The worst late flood is 7 events: about 0.1 ms.
- An idle chain pays for `endBlock` in every block: 6 to 7 us for the call
  (the contract's measurement, an `endBlock` that reads two rows and writes
  one), 28 us with the hand-over to the thread.

## 6. Hazards

**A trap in the handler.** A bug, the same on every node. The event's
writes are undone, the instance is dropped, an error is logged, no bit is
set, no row is written anywhere. THE TRANSACTION STANDS and the leaf does
not exist:

| Who | Sees |
|---|---|
| relay, sending | `send` returned a `seq` and the `Sent` count moved. `merkle+1` never lists the record. The message can never be accepted or voided on the other chain, and the sender is told nothing. The carrier reports it as not yet proven, for ever |
| Tokens | The transfer happened; its proof does not exist |
| Branding | The name is set; `Emitted` says it was emitted; `publishName` is refused for seven days |
| The block's tree | The later events of the block take the places after the last good leaf. The root is the one set after the last good insert |

What I can do about it: make the handler unable to trap on any input the
node lets through (no unwrap on a row, no arithmetic that can overflow, as
`blockStart` is written today), and have `merkle+1` answer "sent in block
B, not in the index" from relay's own `Sent` row so that a carrier can say
what happened. What I cannot do: tell the emitter.

**A trap in `endBlock`.** Its writes are undone and the root stays as last
set. In a checkpoint block that means no range-root leaf: the whole range's
events have no checkpoint and cannot be proven to another chain, though
each has its leaf. In another block it means the block's root is missing
from the range tree, and the range root at the next checkpoint is of a
tree with a hole: every proof under it fails. The step is written to be
unable to fail on any state, as `blockStart` is.

**The 8th event fails the transaction.** Who makes more than one:

| Who | Events a transaction |
|---|---|
| relay `send`, `void`, `notify`; Branding; the SDK emitters | 1 an action. A caller that batches 8 sends in one transaction fails |
| Tokens | 1 a proven transfer. A transfer is proven when its flags ask or when a standing order on the row it leaves says so. No exception for standing orders: a transaction with 8 such transfers fails |
| Bridge (`Bridge/service/src/chain.rs`) | One relay message for each transfer sent to the other chain; one more if the token movement it makes is itself a proven transfer (not checked here; the bridge builder knows) |
| Plugins, surveyed on head (the next table) | |
| `merkle.setRange` | 1 (the range length, above) |

**Which plugin on head can put more than 7 into one transaction.** Looked
at: every `plugin` and `client-plugin` under `packages/user` for the
transfer flag that asks for a proof, for relay sends, and for a
transaction built in a loop.

| Plugin | What it builds | More than 7? |
|---|---|---|
| Every plugin | NONE sets the transfer flag that asks for a proof. A transfer is proven on head only through a standing order on the row it leaves | - |
| Relay (`relay.carrier`) | `prove_into`, `void`, `notify`, `set_name`: one relay action a transaction. `void` and `notify` emit one notice | No |
| Bridge (`Bridge/client-plugin`, `send_actions`) | At most three actions: open, the transfer into the deposit, the bridge's send (one relay message). The transfer is proven too if the user's row has a standing order | No: 2 at most |
| Tokens client plugin (`commands`) | One command of a fixed few actions in one transaction; no list of transfers | No |
| Tokens legacy plugin, Escrow, Invite, Symbol | One transfer a call | No |
| Exchange (`Exchange/client-plugin/src/act.rs:326`, `settle_all`) | Up to 16 settle or claim actions in one transaction (`CLAIM_ROWS`, line 22), each paying out of a book's address `{exchange, exchange, 17, <market>}` into the user's trading balance | **No, as the Exchange is on head.** See below |

**Can the row an exchange pays from carry a standing order?** By Tokens'
rules (`Tokens/core/src/actions.rs`, `set_order`, line 929): a standing
order is set by a party of the address on ITS OWN bit and by nobody else,
the issuer included (`require(addr.has(sender))`, line 946). A book's
address has the exchange as trustee and as beneficiary
(`Exchange/service/src/custody.rs`, `book_of`), so only the exchange
service itself could set one there, and no code of the Exchange calls
`setOrder`. So `settle_all`'s payouts emit nothing and the batch of 16
stands.

**To-do, kept in case that changes** (not built; the Exchange is not
changed now): if the Exchange ever sets an order on a book's row, or
batches actions that spend from a user's trading balance, then in
`Exchange/client-plugin/src/act.rs` at `settle_all` (line 326) the plugin
reads the paying row's orders before it builds the batch and splits at the
merkle cap, read from the chain's configuration when a query for it
exists and 7 until then.

**The row that CAN carry one** is the user's trading balance
`{exchange, user, 16}`: the user is its beneficiary and may set
`BENEFICIARY_PROVES` on it. Then every exchange action that spends from
it (placing an order, a deposit to a book) emits one event. Each of the
Exchange plugin's commands is one such action a transaction today, so
none reaches 8. A service that an app calls in a loop of its own is not
covered by this survey.

**Tokens' tests that count `merkle.emit` actions in a trace**
(`Tokens/service/src/tests.rs`, `merkle_events`; also
`issuer_tests.rs:744`): after the switch an emit is a call of the node,
not an action, so a trace shows nothing. The replacement is to count
through `merkle+1` (`events(emitter: "tokens", key)` or
`blockEvents(block)`) once the tester indexes, or to read the index's
rows on the tester directly.

The failure names the limit ("transaction exceeds
maxCannotFailEventsPerTransaction (7)"). A plugin should say it in the
user's words.

**A block at 1,000.** The producer puts the transaction off to a later
block. A sender sees nothing but a later block; a transaction put off until
its expiration is dropped, as any transaction that never fits. A chain
whose blocks are full of proven transfers moves at most 1,000 of them a
block.

**The value's 1,024 bytes.** relay's record is 129 and Branding's is under
40. A Tokens `proven` carries the memo and the data: a proven transfer
with a long memo or data now FAILS where it passed before. Tokens needs
its own bound on memo plus data for a proven transfer, with its own words.
Not mine.

**The index is not in the transaction.** Today a merkle event that cannot
be kept fails its transaction. After this the transaction is applied
first. That is the design; it is why the handler must not fail.

**Snapshots** (blocker F).

## 7. Order of work, and what lands together

| Step | What | Needs |
|---|---|---|
| 1 | The SDK calls (`indexEvent`, `indexSetRoot`) in Rust and C++ | E |
| 2 | merkle: `index`, `endBlock`, `setRange` through an index request; `emit` and `blockStart` removed. `merkle-core` already has the leaf, the tree, the range tree and the index's drops; the host tests stay | A |
| 3 | `Db::open`: 17 to 19 read only under the prefix rule. `merkle+1` reads database 17; the checkpoint leaf's place | - |
| 4 | The flag and the root service at boot | The four rows of point 4, G |
| 5 | The emitters: relay, Branding, the Rust macro, `rly-echo`; Tokens (one line; say if it is mine), the C++ proxy and `EmitEvents` (not mine) | 1, D |
| 6 | Tests on `psitest`: Merkle, Relay, Branding, Bridge, Tokens' proofs, Explorer's; new ones: a trap leaves no leaf and the block goes on; the 8th event; a value of 1,025 bytes; the range-root leaf last; the root after a new instance in mid block | B |
| 7 | Remove `events.merkleLeaf`, `callAtBlockStart`, and transact's root path | The Events and Transact owners |
| 8 | Live: a pair as in `Relay/live`, a message each way, a name; the cost of a block of 1,000 events measured on the node | All |

**What must land in one piece with the node change**, on both nodes: the
host functions and `endBlock`, the standard database (A), `psitest` (B),
merkle (2 to 4), every emitter (5), and the removal in Events and Transact
(7). An emitter on the old call against a merkle on the new one has no
leaf; a merkle on the new call against a node without index threads has no
root. Steps 1 and 3's `Db` line can land before.

**Not in this:** billing a merkle event (it states no gas; what a sender
pays is `virtual-server`'s), expiry of the table of failed events (merkle
makes none), sub-blocks.
