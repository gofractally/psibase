# The host API: what a service imports and exports

The calls between a service's wasm and the node, the same on the C++ node and
the Rust node. The Rust node is the definition where this page is silent.

- THE TABLE is `host-api.json`, beside this page: every import (module, name,
  wasm types, who may import it, what an index service's call pays), every
  export the node calls, and every number. Both nodes' admission tables, both
  SDKs and `tools/check-wasm-imports.py` are held to that file. This page
  states no type and no amount the file has; where they differ the file is
  right.
- THE BYTES of a scan's result are pinned by `host-api-vectors/scan-result.json`.
- STATE OF THE TREE: this is the definition the nodes and SDKs are being moved
  to on this branch. Until the move is done the node's test of the table
  (`rust/node/psinode-native/tests/host_api_table.rs`) is set aside.

## 0. Summary of the change

| Area | Before | After |
|---|---|---|
| point read | `kvGet`, then `getResult` | `kvGet(..., dest, destSize, offset)` |
| ordered search / walk | `kvGreaterEqual`, `kvLessThan`, `kvMax`, then `getKey` x2 + `getResult`, one search per row | `kvScan`: up to 64 rows a call, one pSSZ result |
| remove many | search + `kvRemove` per row | `kvRemoveRange` |
| write | `kvPut` (callers read first to learn if a row exists) | `kvPut` with insert-only / update-only flags and an answer |
| call another service | packed Action envelope; host unpacks and repacks; callee calls `getCurrentAction` + `getResult` | `call(sender, service, method, args, ...)`; the callee's entry point receives the action |
| return value | host buffer, then `getResult` | written straight into the caller's destination |
| abort | text; the node prefixes the service's name; ends the transaction | typed bytes; returns to the caller; each caller words it; Transact annotates |
| trace | runtime switch, on by default | a build option of the node; off in release |
| console | always importable; text in the trace | a debug import, refused on a release chain; release messages are UI events |
| `getKey`, `kvGreaterEqual`, `kvLessThan`, `kvMax` | | removed |
| `getResult` | after every read | only for the remainder of a non-database result that did not fit |

The old imports are removed, not kept (nothing is released). No cursor, handle or other state
of a database read survives the call that made it.

## 1. The destination rule (every call that returns bytes)

Each such call takes `(dest, destSize)`, `destSize` a SIGNED 32-bit number (the owner,
2026-12-12: "0 = no limit, - means max alloc and + means pre-reserved max"):
- `destSize > 0`: the caller reserved `destSize` bytes at `dest`. `[dest, dest + destSize)`
  must lie inside memory at the call (trap otherwise). The host writes at most `destSize`
  bytes; bytes it does not write are left as they were.
- `destSize < 0`: the alloc form with a cap: the host may allocate at most `-destSize` bytes.
- `destSize == 0`: the alloc form with no cap of the caller's (the definition's own limits
  still bound it: the value limit, 64 rows, `MAX_ARGS_BYTES`).
- In the alloc form `dest` must be 0 (trap otherwise). The host finishes all its reading and
  positioning; calls the instance's export `psibase_alloc(size: u32) -> u32` EXACTLY ONCE with
  the exact number of bytes it will write (not at all when that is 0; the pointer is then 0);
  re-derives the memory's base and length; traps unless `[ptr, ptr + size)` lies inside memory
  (overflow checked); writes. The call returns `(size << 32) | ptr`.
- Wherever this page says "room" or `destSize` as a limit, read `destSize` when positive,
  `-destSize` when negative, and no limit when 0. So a scan's hard byte cap is the caller's
  own argument; there is no separate constant for it.
- Every size is meant to be below 2^31: a returned i64 is negative only when it says "no row"
  (-1) or, for `call`, an abort. NOTHING HOLDS THE VALUE A CALLEE RETURNS TO THAT: it is as
  long as the callee's memory lets it be. The destination form answers a value of any length
  as a value (section 4). The alloc form has the size in the upper 32 bits, so there a value
  of 2^31 bytes or more reads as negative, and its caller takes it for an abort. Only a chain
  whose limits admit a memory of 32,768 pages or more can meet that; and it turns a huge value
  into an abort, never an abort into a value (an abort is at most 4,096 bytes).
- While the export runs any host call traps, except `abort`; tested before any gas rule.
- STACK: the host takes `STACK_USAGE_FOR_CALL` (4,096) from the caller's remaining stack budget
  before calling `psibase_alloc` and fails "stack overflow" if less remains; the budget is
  restored on return; it does not count toward `maxCallDepth`. The export is metered as wasm.
- The export is resolved once at instantiation with the exact type `(i32) -> i32`; absent or
  of another type, the alloc form traps.
- Every input is read out of wasm memory before the export is called or the first byte of
  the destination is written, in both forms: an argument may lie inside the destination
  (a scan that goes on from the last key of the answer it is about to overwrite).
- Database bytes are copied ONCE, database to wasm. How a node holds the source meanwhile
  cannot be observed and is its own business (C++: the session's read lock and row views;
  Rust: a pass of lengths, then a pass that copies).

## 2. Database

### `kvGet(handle, key, keyLen, dest, destSize, offset) -> i64`
- The row's FULL value size, or -1 for no row (an empty value is 0).
- Copies `min(size - offset, destSize)` bytes from `offset`; `offset >= size` copies nothing.
- Alloc form: `(size << 32) | ptr`, `size` the full size; the export is not called when
  nothing is copied.
- Prefix + `keyLen` above `maxKeySize` traps ("key is too big"). Every call is a fresh lookup.

### `kvScan(handle, lower, lowerLen, upper, upperLen, flags, dest, destSize, maxRows, maxValue) -> i64`
- RANGE `[lower, upper)` relative to the handle's prefix, as are the returned keys. Empty
  `upper` = the end of the handle's own key space (the host clamps).
- `flags`: bit 0 reverse; bit 1 `lower` EXCLUDED; bit 2 `upper` INCLUDED; other bits trap.
  `lower == upper` is empty unless both ends are included; `lower > upper` is empty; bit 2
  with an empty `upper` changes nothing; bit 1 with an empty `lower` excludes the empty key.
  The host applies the flags by appending one zero byte to its own copy of a bound; no service
  ever builds a key longer than a key.
- `maxRows`: 0 traps; above `MAX_SCAN_ROWS = 64` it is taken as 64.
- `maxValue`: the caller's own cut: each value is returned as its first
  `min(valueSize, maxValue)` bytes; 0 = keys only.
- RESULT, one pSSZ object, identical in both destination forms:
  ```
  ScanResult   (definitionWillNotChange)
     more       : bool
     need       : u32
     valueSizes : BoundedList<u32, 64>                      // TRUE size of each value
     keys       : BoundedList<BoundedBytes<128>, 64>        // 2-byte offsets
     values     : BoundedList<BoundedBytes<15728640>, 64>   // 4-byte offsets; EMPTY list
                                                            //   when maxValue = 0
  ```
- Encoded size with n rows (`vectors`: `host-api-vectors/scan-result.json`):
  `17 + 4n + (2n + sum of key lengths) + (maxValue == 0 ? 0 : 4n + sum of min(valueSize, maxValue))`.
- WHOLE ROWS AS ASKED: row n+1 is in iff the encoded size with it is `<= destSize`; the first
  row that is not stops the scan. The host never returns less of a row than was asked.
- `more` = true whenever `maxRows` or room stopped the scan (without looking further: a range
  of exactly `maxRows` rows answers `more` = true, and the next call returns no row); false
  when the range is done. `need` = the encoded size that would hold the rows returned plus the
  row that did not fit; 0 otherwise.
- A positive `destSize` below 17, or a cap (negative) smaller than 17, traps. Returns the encoded size, or `(size << 32) | ptr` in the alloc form.
- To go on: forward, `lower` = the last key with bit 1; reverse, `upper` = the last key with
  bit 2 clear. One row (the old searches): `maxRows = 1`, wrapped by the SDK.

### `kvRemoveRange(handle, lower, lowerLen, upper, upperLen, flags, maxRows) -> i64`
- Removes the rows `kvScan` would return for the same range and flags, in that order, at most
  `maxRows` (0 traps; above `MAX_REMOVE_ROWS = 1,024` taken as 1,024). Returns
  `(more << 32) | removed`. `more` as for `kvScan`: true whenever `maxRows` stopped it,
  without looking further.
- DEFINED as `kvRemove` of each key: refused wherever `kvRemove` is, counted in the storage
  counters exactly as `kvRemove` counts (the node walks key lengths and value sizes; no value
  bytes, no service called). Refused on `native`.
- So through a handle that only reads it is refused at the first row it would remove, in the
  words `kvRemove` of that row is refused in; over a range that holds no row it removes
  nothing and answers 0.

### `kvPut(handle, key, keyLen, value, valueLen, flags) -> i64`
- `flags`: 0 any; 1 insert only; 2 update only; anything else traps.
- Returns the size of the value that was there, or -1 if there was no row.
- Insert only and a row is there: nothing is written (the caller sees a size >= 0). Update only
  and no row: nothing is written (the caller sees -1). Storage is counted only when written.
- Every check of the arguments is made whether or not anything is written (handle, run mode,
  key and value sizes, `native`'s row rules). The index gas is the same either way.
- On a WRITE-ONLY database (and any a service may write but not read) `flags` must be 0 and
  the return is always -2, "unknown" (the owner, 2026-12-12): whether an old row is still
  there is not the same on every node, so the answer is neither a size nor "no row".
- So `kvPut` returns: a size >= 0 (a row was there), -1 (no row was there), -2 (not known).

### Unchanged
`kvRemove`, `kvOpen`, `kvOpenAt`, `exportHandles`; `kvClose`, but for the two handles below.
An instance's table holds at most `MAX_OPEN_HANDLES = 64` entries, the two a service starts
with included: the open or the import that would make a 65th is refused
`Too many database handles` (cause `limit`). `exportHandles` still takes a list of up to 64
numbers (one handle may be named many times), though no table takes in more than 62: the
import that would pass the limit is refused whole, with those words.

### The two handles a service starts with
A hard-fork change (gofractally/psibase#3406).
- When the node makes an instance of a service, the instance's handle table holds two open
  handles before any code of the module runs, its start function included: number 0 and
  number 1. Every instance has its own.
- HANDLE 0, the service's own rows: the service database (number 0); the prefix is the
  account's number as 8 bytes, most significant first; read and write (mode 3). For `alice`:
  `09 17 8F 00 00 00 00 00`.
- HANDLE 1, its family's rows: the same database; the prefix is the first 7 of those bytes
  (the account whose last byte is `00` and its sub-accounts `01` to `FF`); read (mode 1).
- The account is the one the instance runs as: the account of its code row.
- On index thread `n` (1 to 3) both are of that thread's `events` database (number 16 + `n`)
  in place of the service database. The service cannot tell. They are the only way to its
  rows there: an index service's `call` is refused whatever it names (section 3), so no
  service gives it a handle, and `importHandles` answers the empty list.
- A VERIFY RUN HAS NEITHER (the code a claim names, code it calls, a listed verify service,
  the code a service asks with call flag 3): its table is empty, and a call that names 0 or 1
  is refused `Invalid bucket`.
- Nothing is asked to make them: no call between services, no read of a database, no rule of
  the service `db`, no gas. They follow from the account and the run mode alone.
- AT EACH USE they are held to what every handle is held to, in this order: the handle's
  mode, then the run mode of the call in hand for the handle's database. So handle 0 is
  written in a transaction and on an index thread, and in a query or a callback a write is
  refused `database cannot be written in subjective context`. A write through handle 1 is
  refused in every run that has one, cause `refused`:
  `Cannot write to this db handle db=0 prefix=09178F00000000 mode=1` (the account's own 7
  bytes; `db=17` to `db=19` on an index thread).
- `kvOpenAt` beneath either is as beneath any handle; the run mode is not asked there.
- `kvClose(0)` and `kvClose(1)` are refused:
  `the handles a service starts with cannot be closed`, cause `refused`. Their numbers are
  never free, so the first handle a service opens or imports has the number 2.
- `exportHandles` may name either. What is imported is a copy: in the importer's table an
  ordinary handle (a number from 2, closed like any other, counted against its own limit). A
  copy of handle 1 is read only. A COPY OF HANDLE 0 READS AND WRITES THE EXPORTER'S ROWS: a
  service that exports its handle 0 gives the importer every row it has, to change.
- `kvOpen` and the services `db` and `x-db` are as they were: they answer every other open.

## 3. Calls between services

### `call(sender, service, method, args, argsLen, flags, dest, destSize) -> i64`
- No packed envelope. `sender` other than the calling service is refused unless the caller is
  privileged (Transact runs a user's action as the user), as today.
- `flags` is one value, not bits: 0 none; 1 `runModeRpc` and 2 `runModeCallback`, as today;
  3 `runModeVerify`, a hard-fork addition (`claims-build.md`, 3.5). With 3, `service` is the
  id of stored code as a number and the node runs that code as it runs the code a
  transaction's claim names: no account, no flag, no database, `sender` 0, new instances for
  the call. Nothing is recorded for it. Each code it runs is counted with the services of
  the caller's run, once for an id in an execution (`service-count.md`, rule 5). An abort
  the code makes is an answer: the caller is told as of any abort and its run goes on
  (section 4). Refused from verify code (`Can only change run mode in a transaction`) and
  on an index thread. Any other value: `Invalid call flags: N`.
- ON AN INDEX THREAD `call` IS REFUSED WHATEVER IT NAMES, `db::open` of the caller's own rows
  too: `an index service cannot call another service`, cause `refused`, before the call is
  looked at and before any charge (the table's `indexGas` for `call` is `refused`). The node
  answers no call in a service's place there.
- Returns the size of the callee's return value, or `-size(error) - 1` if the callee aborted
  (section 4).

### Entry point `called(sender, service, method, argsPtr, argsLen)`
- Before entry the host calls the callee's `psibase_alloc(argsLen)` once and copies the
  arguments there, straight from the caller's memory (the caller is suspended; the callee has
  not run). `argsLen = 0`: no call, `argsPtr = 0`.
- `getCurrentAction` is REMOVED: the entry point has the three words and the arguments, and
  the host keeps no copy of the arguments to give again.
- ORDER, the same on both nodes: instantiate (running the start/init export if this is the
  instance's first entry in the transaction); `psibase_alloc(argsLen)`; re-derive both
  memories; copy; `called(...)`. The alloc runs inside the call's one stack charge.
- A callee without `psibase_alloc` called with `argsLen > 0` fails with the node's cause.
  `argsLen` above `MAX_ARGS_BYTES` (to set) fails before the alloc.
- Every entry the NODE makes uses the same form: the transaction to Transact, verify runs,
  callbacks, serve / RPC, startup and socket handlers. In the run modes where the callee does
  not run on other nodes, nothing is placed.

### The return value: a stack of return locations
- Each `call` pushes `(caller, dest, destSize)`; `setRetval` writes through the top; `call`
  pops it.
- DEST FORM: each `setRetval(ptr, len)` copies `min(len, destSize)` bytes from the callee's
  memory straight to the caller's `dest` (as memmove: a service may call itself); bytes beyond
  a shorter later value stay as the earlier one wrote them; `call` returns the LAST size. One
  copy; the host holds none, except: a build that keeps traces; a value longer than
  `destSize` (kept for `getResult`); a call in a subjective or callback run mode (recorded or
  replayed from the transaction's subjective data). None of these can be observed.
- ALLOC FORM: filled when `call` returns, from bytes the host kept; one alloc in the caller.
- The value is in the caller's `dest` before `call` returns; a callee that calls back into the
  caller's service after `setRetval` can read it. Deterministic.

### Other results, by the destination rule
`importHandles`, `readFile`, `fileRead`, `fileSize`, `kvGetStorageUsage`, `getCalledServices`,
the events wait, and
`getResult(dest, destSize, offset)` for the remainder of the last non-database result of this
instance's current action. Database reads never set or clear it.

## 4. Aborts

### The host call
- `abort(ptr, len)` takes bytes and keeps them as bytes: the node does not prefix, wrap, parse,
  check or log them in a release build, nor put them where a block's consumers read.
- ONE MAXIMUM LENGTH, `MAX_ABORT_BYTES` = 4,096, the same on both nodes. The node keeps the
  FIRST 4,096 bytes of what a service aborts with and no more, from the moment of the abort.
  Those are the bytes a caller is told of and given (`-size - 1` with a size of at most
  4,096) and the bytes `getResult` holds after the call. A trace shows their WORDS as the
  error (section 16), not the bytes: a character the cut divides, like any byte that is not
  UTF-8, is a replacement character there, so the words can be up to three times as long as
  the bytes. An abort is never refused for its length: a service that aborts with more has
  aborted, with its first 4,096 bytes. The cut is by bytes; the node does not look at what
  they are, and it cuts in the middle of a character where one lies across byte 4,096.
  THE RANGE IS CHECKED BEFORE THE CUT, as the argument of every host call is: an abort whose
  stated `[ptr, ptr + len)` is not wholly inside the service's memory is no abort of the
  service's but a failure the node raises, even where its first 4,096 bytes are inside.
  WHAT IS CUT DOES NOT UNPACK: a packed error longer than 4,096 bytes reaches a caller as its
  first 4,096 bytes, which are not a packed error; a service whose callers read its errors
  keeps them to that. (Built in the Rust node with the call of `claims-build.md`, 3.5, which
  made an abort's bytes consensus; the node program written in C++ follows.)

### Returning to the caller (always; today an option that is off on nodes)
- A service's own abort ends its action and returns to its caller: `call` answers
  `-size - 1` and the bytes are written to the caller's `dest` in place of a return value.
- From then on the transaction is ABORTING: it can never succeed and nothing it wrote is kept.
  Each caller in turn runs only to say what it tells ITS caller, and it MUST itself abort
  (the owner, 2026-12-12): with its own bytes, or passing the callee's on. Once told, the only
  host calls it can make are `abort` and a UI event; any other host call, a history or other
  kind of event, or a return ends the transaction at once with the node's own cause, and no
  caller above it runs again. The UI events go to the pusher with the failed run's (section 6).
  This holds through a service that is entered more than once: each entry is told in turn.
- The transaction's error is what the top-level action's service gave. A release build adds
  nothing: no inner service's name, no inner bytes.
- A failure the node raises (time, stack, memory, a trap, storage, gas, a refused host call)
  returns to no service and ends the transaction at once.
- INVARIANT: an execution that is aborting never succeeds, whatever its callers do or return
  (transaction, callback, verify run, index event alike). So none of this is consensus. On a
  node that applies a block the execution meant for a call in the callback mode is that call's
  run alone: a run that is aborting never succeeds, and the transaction that made the call
  goes on whatever the run did (below).
- ONE ABORT DOES NOT MAKE AN EXECUTION ABORTING: the abort of code a service asked with
  `call`'s flag value 3 (`claims-build.md`, 3.5; in the Rust node, the node program
  written in C++ follows). The caller is told in the same way (`-size - 1`, the bytes in
  its `dest`) and then runs on as after a return: any host call, any write, a return. The
  code wrote nothing. Inside that call the rules above hold as they are (code that the
  asked code called aborts: the asked code is told and must itself abort; if it goes on,
  the node ends the execution); what the call was told of aborts ends with the call. This
  IS consensus: that the code aborted, the size and the bytes are the same on every node
  and decide how the caller goes on, so the bytes a checker aborts with are bytes of its
  answer. A failure the node raises inside that call ends the execution as anywhere.
  The size is at most `MAX_ABORT_BYTES` and the bytes are the first that many of what the
  code aborted with ("The host call", above): for this value of `flags` the number is
  consensus. Whether `call` answers an abort or a value is the node's own record of what
  the callee did, carried beside the size and never read off it: in the destination form
  a value of any length is answered as a value. (In the alloc form the answer has the
  size in its upper 32 bits, so there a value of 2^31 bytes or more still reads as
  negative to the caller. That is the form's own and older than the value 3; nothing of
  it is changed here. Section 1 says which chains can meet it, and that it goes one way.)
- For index services and callbacks the abort bytes go nowhere.
- A CALL IN THE CALLBACK MODE, ON A NODE THAT APPLIES A BLOCK, LEAVES NO MARK OF AN ABORT ON
  THE TRANSACTION (gofractally/psibase#3326). `call` with the flag value 2 is answered there
  what the block recorded. The node runs the callee all the same, with code of its own where
  it has some in the chain's place, and whatever that run ends with is the node's own
  business and is dropped: an abort of the callee, an abort below it of which the callee was
  told, a callee that was told and went on (by a host call or by returning), a trap, a limit.
  Only a timeout comes out. When the run has ended, what the node knows of aborts is put back
  to what it was when the call began: that the execution is aborting, the abort that began
  it, that the failure in flight is a service's own, and the bytes of the last abort. So the
  caller is told of no abort from that run and goes on as it did on the node that produced
  the block; a failure the node raises afterwards is the node's and no abort handed to a
  caller; and an abort the transaction's own services make afterwards is theirs, named by
  itself. A call with the flag value 3 made inside that run (`claims-build.md`, 3.5) is made
  there as anywhere and is the node's own business with the rest of the run: the code is run
  and its abort is an answer to the service that asked, what the call was told of aborts ends
  with the call and what the run knows of them with the run, the code is counted with the
  run's own services and takes none of the transaction's room, and when the run has ended
  nothing of the call is left on the transaction, so that what the transaction asks and
  calls afterwards is answered, counted and refused as on the node that produced the block.
  On a node that PRODUCES nothing is dropped: the run's failure reaches the caller as
  any callee's does. (Built in the Rust node; the node program written in C++ follows.)

### Types
- Schema: an `errors` member beside `actions`: the service's error type, ONE pSSZ variant per
  service. Alternative 0 is plain text by the SDKs' convention (failed checks, panics). The
  node never reads the schema.
- What a pusher is handed: `{ cause: service | node, bytes }`; for `node` the bytes are the
  node's fixed code. A service cannot forge a node cause.
  IN THE TRACE (built; not yet seen by the owner): `TransactionTrace` has a third member
  after `error`, `cause: optional<u8>`: none when there is no error, 0 for a service's abort,
  otherwise the node's cause code (`causes` in the table). `error` is then the top-level
  service's bytes as they are (the node puts nothing before them: the words
  "service 'x' aborted with message: " are gone in every build; who aborted is the action of
  the trace), or the node's text for a node cause.
- TRANSACT words every transaction's failure:
  `{ trxId, actionIndex, service, method, error }`, `error` being the failing action's bytes,
  typed by that service's schema; a failure outside an action (authorization, expiry,
  duplicate) carries the id and no action. `service` and `method` are Transact's statement of
  what IT called; where an inner failure began is known only in a trace build.

## 5. Traces are a build option

"A trace (for each action and nested call: the action and its arguments, its return value, its
console output, its time, and each abort) exists only in a node BUILT to keep one. Such a build
is for development and tests. A release build keeps none and spends nothing on it. It answers a
push with: whether the transaction was applied; the error if not (section 4); the return value
of the transaction's top-level action; and, for a failed transaction, the UI events of section
6. No run-time option changes this. Both builds apply every block identically."
- Required with the change: the RELEASE build runs every test that does not read a trace; one
  test applies the same blocks on both builds of each node and compares state roots; the
  node's version answer says which build it is.
- To survey before it is done: every test, tool and page that reads a trace.

## 6. Console and messages

- `writeConsole` is a DEBUG import. A service built in debug has it; a service built in
  release generates nothing for console output and does not import it.
- THE CHAIN'S DEBUG STATUS is set at genesis and never changes: `GenesisActionData` gains a
  trailing `debug: bool` (false when absent), so it is under the chain id; the node copies it
  into the native `StatusRow` (a trailing `debug: bool`), where admission, services and pages
  read it. It is not in `ConfigRow`. There is no action that changes it and no seal.
  Services DO write the status row (a consensus change goes through it), so the node enforces
  it: a write of the status row whose `debug` differs from the row's present one is refused;
  in the genesis block admission reads `debug` from the genesis record itself (no row exists
  yet), and the node checks at the end of that block that the row's equals the record's.
- On a chain with `debug = false`, setting code that imports `writeConsole` fails, on every
  node whatever its build; the genesis services are held to the same rule.
- On a debug chain: a node built with traces keeps the output in the trace; one built without
  discards it (arguments still checked; the index gas charge is the same).
- NODE-LOCAL services may import `writeConsole` on any chain; their output goes to that node's
  log.
- A message for someone to read on a release chain is a UI EVENT of one conventional type the
  SDKs define (level, code, typed fields or text), with an audience like any UI event.
- A FAILED transaction's UI events are returned in the push answer ONLY, marked as from a
  failed run; a reader never applies them to state. EXACTLY: only when the transaction's
  proofs verified and its authorization passed on the node that answers; only the events of
  THAT node's own run (a failure on a producer after the node passed the transaction on
  returns none); only events whose audience is public or names an account that authorized the
  transaction (the senders of its top-level actions); events to a key audience other than the
  public one go to nobody. A transaction that failed before authorization returns no events.
  Events emitted while unwinding are included: they are how a caller gives a readable message.
- Node-local console output to the node's log has a level and a bound per line.
- Because test chains are debug chains: every service's RELEASE wasm is also built and admitted
  on a release chain in CI, and the suites that do not read the console run on it.

## 7. Crypto primitives as recognised wasm

- A hash or a signature check is ordinary wasm (a service or an SDK module); that wasm is the
  DEFINITION. A node may keep a table { code hash -> native function } and run the native
  function when `call` targets listed code; a node without the entry runs the wasm. The answers
  must be equal: a difference is that node's bug, never a change of the rules, and a new
  primitive needs no fork.
- Condition for a table entry: the module is a PURE function (it imports nothing but `abort`
  and `setRetval`; no database, events, calls, clock; nothing kept between calls), and has a
  declared stack bound B: both forms fail with the node's cause if less than B remains.
  "Equal" covers the return value, the abort bytes on a bad input, and when the call fails.
- Each entry ships with a differential test (wasm against native, fixed and random inputs,
  malformed ones included), run on both nodes. A trace build shows the same inner trace.
- The `sha256` host function STAYS in this migration: index services cannot `call`, and it is
  the one primitive on a metered path, already priced.

## 8. Limits and gas

- No state in the node survives a database read. Output is bounded by the caller's memory,
  `maxRows` (64) and `maxValue`; a range removal by 1,024 rows a call.
- TIMEOUT: checked at every internal step of a scan or range removal, including each removed
  row stepped over; the call fails as an interrupted wasm fails.
- GAS (index services only today; consensus; PROPOSED; today `HOST_CALL = 500`,
  `DATABASE_CALL = 5,000`, `HOST_BYTE = 1`): `kvGet`: `DATABASE_CALL` + a byte term for the key
  given and the bytes copied. `kvScan`: `DATABASE_CALL` + `SCAN_ROW = 1,000` per row returned +
  the byte term for the bounds and the object written. `kvRemoveRange`: `DATABASE_CALL` +
  `REMOVE_ROW = 2,500` per row removed + the byte term for the bounds and each removed key.
  The others: `HOST_CALL` + the byte term. A call returning nothing still pays the per-call
  amount; the alloc form adds nothing. Never per removed row stepped over.
- ONE TABLE OF NUMBERS both nodes build from: `MAX_SCAN_ROWS`, `MAX_REMOVE_ROWS`,
  `MAX_ABORT_BYTES`, `STACK_USAGE_FOR_CALL`, the handle limit, `ScanResult`'s bounds, the gas
  amounts.

## 9. Exports and admission
A module must export `called` with the exact type `(i64, i64, i64, i32, i32) -> ()`, and
`psibase_alloc` `(i32) -> i32` if it is to take arguments or use the alloc form; it may export
the start/init entry. A wrong type is refused when the code is set. A call into a service while it is being initialised is refused. A module
that imports anything outside this definition is refused when its code is set (with
`writeConsole` by section 6). One rule, the same on both nodes.

## 10. Named, shape unchanged
The subjective set (`call`'s flag values 1 and 2, checkout / commit / abort of subjective state),
sockets, files, `emitEvent` and the index calls, `clockTimeGet` / `getRandom` (with their run
modes), `setMaxCpuTime`. Where one of them answers with bytes it follows section 1.

`emitEvent` is unchanged by the notify mark (gofractally/psibase#2853): the mark is in the bytes
of the event the service packs (the top byte of `UiEventBody.type`), not in the call. The `kind`
argument, its check (`kind < numEventKinds`) and a block's count of events per kind are as they
were, so the mark changes no transaction's validity. What a node keeps of the mark is not
consensus: events are not in a block (`rust/node/psinode/UI-EVENTS.md`).

### `getSequence` (gofractally/psibase#2580)
`env.getSequence () -> i64`: a number no other call returns for the life of the chain, and a
time stamp. `(seconds << 32) | (root << 24) | count`. `seconds`: the time of the block the run
belongs to, `header.time`, which is the 32 bits themselves since gofractally/psibase#2581 (it was
`header.time / 1,000,000`, its low 32 bits: the same number) (in an index request the `blockTime`
it is handed; in a trial run the head's time and one second). `root`: 0 on the main state, and in
an index request the number of the `events` database it writes (1, 2, 3). `count`: the calls
answered before this one under that root in that block; 0 when the block starts, before its
block-start transaction.
- THE BLOCK-TIME RULE it rests on: a block is valid only if its time is later than its
  parent's (`block is in the past`), a block made and a block received alike. A block's time
  is a whole number of seconds by its type (unsigned 32 bits of seconds since 1970,
  gofractally/psibase#2581; under #2580 alone it was 64 bits of microseconds and a part of a
  second was refused in the node). So no two blocks share a second. What can still be handed
  a part of a second is a tester's call that starts a block (a skip in milliseconds, a time as
  text): it refuses it with `a block's time must be a whole number of seconds`; nothing is
  rounded. A 64-bit count of seconds that the 32 bits cannot hold is refused with
  `a block's time must be within 1970 to 2106`, never wrapped; and the last second the type
  holds (2^32 - 1) is no block's time, because the status row of a written block names the
  second after it.
- Allowed where the run is objective and synchronous: a transaction, a trial run, an index
  request. Refused everywhere else (a query, every subjective callback, proof verification,
  after a switch to a subjective run mode): `getSequence can only be called by a transaction`.
  Not privileged. After the transaction was told of an abort the call fails as `emitEvent` does.
- A SHARE: one execution (a transaction, a trial run of one, one index request, one block-end
  call) is answered at most 1,024 times. The call after that fails it:
  `getSequence: this transaction has no more sequence numbers`. Without the share one
  transaction took every number of its block (2^24 calls in about a sixth of a second) and
  every later transaction of the block failed (gofractally/psibase#2655); with it that takes
  16,384 executions in one block. A trial run counts as the real one does.
- The call after count `0xffffff` fails the transaction:
  `getSequence: the block has no more sequence numbers`.
- A transaction that is not included, an index request that fails and a block-end call of the
  root service that fails put the count back to what it was before them. Nothing is stored.
- Index gas: `HOST_CALL`.

### `getCalledServices` (gofractally/psibase#3275)
`env.getCalledServices (dest, destSize) -> i64`: the accounts the execution has called so far
in its own run mode, for the service that bills a transaction for the services it started.
The rule is `service-count.md`, "What a privileged service is told"; the cases are
`vectors/called-services.json`.
- THE ANSWER: 8 bytes for each account, its number with the low byte first, the lowest number
  first; each account once. Written by the destination rule (section 1), and the call returns
  its size: with a destination at most `destSize` bytes are written and the size is the whole
  size; with none the bytes are where the instance's `psibase_alloc` said and the size is above
  that place. At most 64 names, 512 bytes.
- WHICH ACCOUNTS: those the execution has counted in its own count when the call is made: the
  account its root call names, and every account a service of it called with no flag, the
  asking service's own among them. Not an account called in another run mode (`call`'s flag
  values 1 and 2) or inside such a call, unless it was also called with no flag. Not code a
  service asked by its hash (flag value 3). Asked from inside a call in another run mode, a
  service is told the same accounts: those of the execution's own count.
- WHO MAY ASK: a privileged service (bit 0 of its code row's flags). Any other code is
  refused, cause `refused`: `getCalledServices requires privileges`. Code named by its hash has
  no flag, whoever runs it: the code of a claim, a listed verify service and the code a
  privileged service asks are refused in those words. After the service was told of an abort
  the call fails as every call does but `abortMessage` and `emitEvent`.
- NOTHING IS KEPT FOR IT. The node holds the names of an execution for the service count
  already; the answer is one walk of them when a service asks. A call between services does
  nothing more than it did before this call was there.
- Index gas: `refused` (`an index service cannot call getCalledServices`).
- A HARD FORK. A new host function changes which code a node admits: a module that imports
  `getCalledServices` is refused by a node without the function when its code is set
  (section 9), and admitted by a node with it. No code that imports it is set on a chain
  before every node of the chain has the function. The node program written in C++ does not
  have it yet (`cpp-follows.md`).

## 11. Guest SDKs (C++ and Rust)
`kvGet`, `kvScan` (a view of `ScanResult`), `first` / `last` over one-row scans; table
iterators hold a batch and refill; `get`, `lower_bound`, range-for, `put`, `erase` keep their
shape; `call` and the dispatcher hide the entry point and the return stack; typed errors from
the schema; `psibase_alloc` provided; debug and release builds differ in console output only.
Services are rebuilt, not rewritten.

## 12. Tests that come with it
psio conformance vectors for `ScanResult` (the 17-byte empty object; `need` set; exactly fits;
one byte short; `destSize` 16 and 17; 64 keys-only rows; `maxRows` 65; empty key; empty values
against `maxValue = 0`; a cut value; reverse; each bound flag at a present and an absent key;
`lower > upper`; a bound of the greatest length with bit 2). Trace build against release build
state roots. The abort invariant (an aborting run never succeeds). Admission on a debug and a
release chain.

## 13. What changing costs
The host-function table of both nodes (twin commits); the genesis record and the status row;
the index gas table and the index services document; both SDKs and the schema format (errors);
Transact; both testers; re-recorded test corpora; every test, tool and page that reads a trace
or the console; every service wasm rebuilt.

## 14. Not in this definition
The node remembering cursors between calls (addable later with no fork); explicit cursors or
wasm resources; an engine-level range removal; signature checks as host functions.

## 15. Not yet pinned

Numbers (`status: proposed` in the table): `SCAN_ROW`, `REMOVE_ROW`,
`MAX_REMOVE_ROWS`, `MAX_ARGS_BYTES`.

Forms the table states, agreed between the two nodes' lines (2026-12-12):
1. `getResult(dest, destSize, offset)` returns i64 (it follows section 1).
2. The import of section 4's `abort` keeps the name `abortMessage`.
3. The node's other entries take their bytes as `called` does, placed through
   `psibase_alloc`: `serve`, `processTransaction`, and x-http's `recv` and
   `close`, each `(argsPtr, argsLen)` and optional. `start(i64)` stays and is
   optional: a module without it is initialised.
4. `fileRead(name, nameLen, offset, dest, destSize)`: the length asked for is
   the destination's size, at most `MAX_FILE_READ` a call; -1 for no file.
   `fileSize(name, nameLen, pending)` answers the size itself, -1 for no
   file. The events wait writes into the caller's own region and keeps its
   type.

Not decided:
5. What a release answer holds when a transaction has several top-level
   actions (proposed: one return value for each, in order).
6. Aborts: how bytes a caller passes on are typed (proposed: a reserved
   alternative 1 of the error variant, {service, bytes}), and whether the
   SDKs pass on by default.
7. The node's fixed cause codes (`causes` in the table): proposed, to be
   checked against the failures the C++ node raises.

## 16. The answer to a refused push (proposed; NOT yet seen by the owner)

Written by RTransact (service code, not the node), from the trace of section 4. One object,
the REFUSAL:

```
{ "cause": "service" | "node",
  "error": { "trxId": hex, "actionIndex": u32, "service": name, "method": name, "bytes": hex },
  "text":  string }
```
- THE TYPE, one for JSON and for the packed reply, members in this order, every member text
  as `PushReply`'s own are (Rust: `PushRefusal` in `rust/psibase/src/rpc.rs`):
  `PushRefusal { cause: string, error: PushRefusalError, text: string }`,
  `PushRefusalError { trxId: string, actionIndex: optional<u32>, service: optional<string>,
  method: optional<string>, bytes: string }`. `trxId` and `bytes` are LOWER-CASE hex;
  `service` and `method` are the names as text. An optional member with no value is written
  as the reply's other optional members are; a reader takes `null` and an absent member alike.
- `cause` is the WORD: "service" when the trace's `cause` is 0, "node" otherwise. For a node
  cause `error.bytes` is the node's cause code (`causes` in the table) as a u32, low byte
  first (8 hex digits); for a service cause it is the top-level service's bytes as they are.
  The number is nowhere else in this object. (The trace itself, where one is sent, keeps
  `cause` as the number.)
- `actionIndex`, `service`, `method` are the top-level action's that failed: Transact's
  statement of what it called. All three have no value when the failure is outside an action
  (authorization, expiry, a duplicate).
- `text`: for a service cause the bytes read as UTF-8. Today both SDKs abort with the bare
  words (no index of an alternative before them), so `bytes` and `text` say the same and a
  typed error cannot be told from text; when typed errors are defined (section 15, 6) this
  line and the SDKs change together. For a node cause: the node's text where a trace is
  kept, otherwise the cause's name.
- A push refused before anything is kept for it (RTransact's own refusal, there is no trace;
  the used-sequence refusal of PUSH-LEVELS.md is the case): status 500,
  `Content-Type: application/json`, the refusal with `cause` "service" and `error` holding
  `trxId` and `bytes` only.
- `bytes` is the hex of the trace's `error`. Today the node writes words there: bytes of an
  abort that are not UTF-8 are replaced, and where a trace is kept and a caller replaced a
  callee's abort the words are those of the FIRST abort. The service's bytes exactly as given
  come with typed errors (section 15, 6), on purpose not before.
- A RUN OF `serve` THAT FAILS (any query service; Transact's own refusals inside a push
  request, an expiry, an authorization, a sender that does not exist, are the case: RTransact
  is told of the abort and must itself abort, so it writes no body). THE NODE answers, status
  500, `Content-Type: application/json`, with the same object, `cause` and `bytes` as above,
  no action, and `trxId` the EMPTY string (the node knows no transaction; the type is
  unchanged). Built in the Rust node (psinode-http); a node without it answers the words as text, and
  a reader takes a 500 that is not JSON as the words.
- A failed trial (`trial_failed`; a duplicate is one, with the id and no action) stays status
  200 with a `PushReply`; `PushReply` gains a trailing optional member `refusal` holding the
  same object. Its `error` text stays as it is. Replies whose outcome is `failed` or `expired`
  carry no `refusal`.

## 17. The node's vault (node-local services)

`vault(request, requestLen) -> i32`, gate `local`, subjective execution
only, refused on an index thread. The service hands the node a packed vault
`Request` and the packed `Reply` is the call's result (`getResult`); the
return value is its size. The two types are the vault module's
(`rust/psibase_vault`), packed fields in this order:

- `Request`: `method` (text), `name` (text), `passphrase` (text), `text`
  (text), `bytes`, `file` (bytes), `entropy` (bytes).
- `Reply`: `error` (optional text), `text`, `bytes`, `file` (bytes), `flag`
  (bool).

Packed is pSSZ. Bytes are a `Request` if they unpack as one: a member more
at the end is taken, a member less is not, text that is not UTF-8 in any
of the four texts is not; bytes that are no `Request` get the reply whose
`error` is "not a request to the vault" (the byte strings both nodes
answer alike are in `libraries/psibase/native/tests/PsizamTests.cpp`).

The call itself fails, in this order: not subjective execution (cause
`refused`, "The vault is only available during subjective execution");
not a node-local service (cause `refused`, "Service is not allowed to ask
the node's vault"); the request's span is not in the caller's memory
(cause `argument`). Everything else is in the reply: a vault that is locked
(`error` "the node's vault is locked"), a node that has none (`error` "the
node has no vault yet"), a name with nothing under it. It writes no
database and never aborts a run.

The node puts the caller's account and a `.` before `name`, so a service
reaches only its own keys and secrets. What a service may send and what
x-admin alone may send, and which field carries what, is
`rust/node/psinode/VAULT.md`, sections 6 and 7. Not a consensus rule: a
node's vault is that node's.

Fixed bytes (`rust/node/psinode-vault/src/tests.rs`): the request `spki`
of the name `host` is
`1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374`,
and the reply of a node that has no vault is
`11000000110000002b0000002b0000002b0000000001746865206e6f646520686173206e6f207661756c7420796574`.

## 18. The time limit of a served request

A run of `serve` has a limit: the node's `http-timeout` if it has one, and
the request's `Psibase-Query-Budget` (decimal milliseconds, at most a day;
not a positive number: no hint) if that is less. With neither there is
none. Whatever thread the run is on and whatever headers the request has.

The limit bounds one run, not the life of a request. A reply that was sent
is sent, whichever run sent it. A run that is stopped at its limit is
answered by the node with the refusal of section 16 (`cause` "node", "transaction
timed out") only if the request has no reply AND the service had not kept
it (`deferReply`): a request that was kept stays with the service and is
answered by whoever sends its reply, exactly as one whose run aborted
after it was kept. A service that keeps a request and is stopped before it
recorded the socket leaves a request that the connection's own idle
timeout ends.
