# psinode-native: executing blocks (notes)

Tasks T09 to T13 of `doc/rust-node-port-plan.md`: the native functions, the
transaction, action and execution contexts, the block context on the
validation path, auth state and signature verification, and the offline
replay tool (milestone M0). The database layer of this crate (T08, `db.rs`,
`db_mode.rs`) is described in `../psinode-storage/NOTES.md`.

"Verified" below means compared with what the C++ `psinode` 0.29.0 of
`<home>/psibase-cpp-reference` produced (run in place, never
written to). Everything ran on arm64 macOS, rustc 1.100.0.

## Result in one paragraph

Four chains produced by C++ nodes (three captures of the `single` scenario,
one of `cluster`) were executed here from an empty store, block by block, as
`ForkDb::execute_block` executes a received block. All 383 blocks were
accepted with the block ids of the C++; the `KvMerkle` roots of `service`
and `native` equal the checksum the C++ producers signed at all 291 blocks
that have one; `service`, `native`, `blockLog`, `blockProof` and
`prevAuthServices` equal the C++ node's rows at every state that was dumped
(8,200 rows); 326 block signatures and 6 transaction proofs were verified by
running the chain's verify services; and the trace of every transaction the
traced capture pushed and the node ran (83 applied, 90 that failed) equals
the C++ node's, the 117 cases of the native-function conformance service
among them. One answer of the C++ node differs in text, and comes from a
service the replay does not run ("Results", 2). No divergence in state is
open. `writeOnly` differs, and has to: see "What differs".

## What exists

| Where | What | Ports |
|---|---|---|
| `src/native_functions.rs` | `NativeFunctions` (what a wasm store holds) and `psizam::engine::Host` for it: the 42 host functions, the constrained-write checks, `kvNotify`, `getDelta` | `NativeFunctions.{hpp,cpp}` |
| `src/bucket_set.rs` | `Bucket`, `BucketSet`, `KvMode`, `KvResource*`, call flags | `BucketSet.{hpp,cpp}`, part of common `db.hpp` |
| `src/execution_context.rs` | `ExecutionContext`: `getCode`, the compiled module, lazy instantiation, `run`, the entry points, `onTransferControl`, the sudo rule | `ExecutionContext.hpp`, `ExecutionContextWasmtime.cpp:515-906` |
| `src/action_context.rs` | `ActionContext` | `ActionContext.hpp` |
| `src/transaction_context.rs` | `TransactionContext`: every `exec*`, the genesis action, run-mode calls and subjective data, `getExecutionContext`, the abort state, `admitCode` | `TransactionContext.{hpp,cpp}` |
| `src/block_context.rs` | `BlockContext`: both `start`s, `callStartBlock`, `exec`, `pushTransaction`, `replayTransaction`, `execAllInBlock`, `verifyProof`, `callOnBlock`, `callOnTransaction`, `callPreverify`, `getVerifyContextId`, `updateAuthServices`, `writeRevision`, block size, event counters | `BlockContext.{hpp,cpp}` |
| `src/system_context.rs` | `SystemContext` | `SystemContext.hpp` |
| `src/vm_engine.rs` | `set_code`, `WasmCache` over `psizam::engine::ModuleCache`, the process's engines | `VmEngine.cpp:138-166`, the cache half of `ExecutionContextWasmtime.cpp` |
| `src/prover.rs`, `src/verify_prover.rs` | `Prover`, `FixedProver`, `VerifyProver` | `Prover.hpp`, `VerifyProver.{hpp,cpp}` |
| `src/header_validation.rs` | `writeCode`, `updateCode`, `copyCodeByHash`, `updateCodeByHash`, `copyServices`, `updateServices` | common `headerValidation.hpp` |
| `src/fork_db.rs` | `ProducerSet`, `BlockAuthState`, `BlockHeaderState`, `validate_block_signature`, `validate_transaction_signatures`, `execute_block`, `build_state_checksum`; and, added by T14, the fork database itself: `ForkDb` (see "The fork database" below) | `ForkDb.hpp:26-537`, `:824-2374` without production |
| `src/fork_db_snapshot.rs` | added by T26: `LightHeaderState`, `SnapshotLoader`, `SnapshotSender`, `apply_snapshot` and the rest of the snapshot side of `ForkDb` (see "Snapshots in the fork database" below) | `ForkDb.hpp:539-812`, `:1306-1493`, `ForkDb.cpp:6-21` |
| `src/error.rs` | `Error { Timeout, Deferred, Other }` | the exception types the C++ tells apart |
| `src/db.rs` | added: `OwnedSession`, `Database::start_read_owned` / `start_write_owned` | (see "Changes to earlier work") |
| `tests/native_functions.rs`, `tests/data/conformance-scripts.json` | 169 host-function scripts held to `doc/consensus/host-api-vectors/conformance.json` (written by this node, `PSIBASE_WRITE_VECTORS=1`), and the cases for the modes a chain service cannot reach | |
| `../psinode-replay/` | the replay library and the `psinode-replay` binary; `tests/replay.rs` | plan T13 |
| `../conformance/` | the conformance service (Rust, `no_std`, 10 KB of wasm; the operations are in the head of its `src/lib.rs`), its build script | plan W2 |
| `../psinode-difftest/capture/capture_chain.py` | extended: records the node's answer to every pushed transaction; failing transactions; the conformance cases | |

## Workspaces (what changed in the layout, and why)

**Since 2026-12-03 (gofractally/psibase#2389) there is one node workspace,
`rust/node`, with a virtual manifest at its root; every node crate is a
member, `rust/` names none of them, and the engine and admission are one
crate, `rust/node/psizam` (`psizam::engine` behind the feature `engine`,
`psizam::admission` without dependencies). The lock file of the node
workspace is the engine's, moved to `rust/node/Cargo.lock`. The rest of
this section is the record of how the two workspaces came about; where it
says `psizam::engine` or `psizam::admission` the crates were then
`psinode-vm` and `psinode-admission`, and the root of the node workspace was
the engine crate.**

`psinode-native` needs the node's wasmtime (`psizam::engine`) and `rust/Cargo.lock`
cannot hold it (`../psizam/NOTES-engine.md`, 3). So there are now two
workspaces:

* **the node workspace, whose root is `rust/node/psizam/Cargo.toml`.**
  Members: `psizam::engine` (the root package), `psinode-native`,
  `psinode-replay`. I made the engine crate's workspace the node workspace
  instead of adding a manifest above it so that the engine's lock file stays
  where it is, the engine crate's own test of its pinned revision keeps
  reading it, and the commands in its notes still work. Commands for these
  crates run from `rust/node/psizam` (`cargo test -p psinode-native`).
* **`rust/`**, unchanged apart from losing one member. `psizam::admission`,
  `psinode-storage`, `psinode-net`, `psinode-difftest` and `psibase` stay
  members of `rust/` and are used by the node workspace as path
  dependencies (cargo resolves their `workspace = true` keys against
  `rust/Cargo.toml`). They were not moved because other branches work on
  `rust/` members that depend on them (`psinode-prover` dev-depends on
  `psinode-difftest`), and a crate can be a member of one workspace only.

Exactly what changed:

* `rust/Cargo.toml`: `psinode-native` removed from `members`; `exclude =
  ["psinode-vm", "psinode-native", "psinode-replay"]` added.
* `rust/Cargo.lock`: the `psinode-native` entry removed (10 lines). Nothing
  else.
* `rust/node/psizam/Cargo.toml`: `[workspace] members = [".",
  "../psinode-native", "../psinode-replay"]`, and the `[patch.crates-io]` of
  `psibase-rust-workspace-hack` (which `rust/Cargo.toml` has; a patch only
  applies from the root in use). No dependency, feature or profile of the
  engine changed.
* `rust/node/Cargo.lock`: 117 packages before, 481 after. **None of
  the 117 was removed or changed version or source.** 19 of them have a
  dependency line rewritten from `name` to `name version` because a second
  version of that dependency is now in the file (wasmtime, cranelift,
  regalloc2 and wasmparser are among these; their dependency sets are
  unchanged). 5 gained dependencies through features other crates enable:
  `cc` (`jobserver`, `libc`), `digest` (`const-oid`, `subtle`), `futures`
  (`futures-executor`), `futures-util` (`futures-macro`), `generic-array`
  (`zeroize`); none takes part in compiling a service. The 364 added are
  `rust/psibase`'s tree and the node crates. They were resolved offline from
  the local registry, so 197 of them are at a newer version than
  `rust/Cargo.lock` has (`serde_json` 1.0.154 against 1.0.137, `tokio`,
  `reqwest`, ...) and 28 are not in `rust/Cargo.lock` at all. None of these
  is on an objective path except through `psio` (a path dependency, the
  same source in both) and `sha2` (unchanged, 0.10.9). If the two lock
  files should agree on the shared tree, that is a decision for whoever
  unifies the workspaces.
* `rust/node/psinode-native/Cargo.toml`: its own `version` and so on (it no
  longer inherits from `rust/`), `workspace = "../psinode-vm"`,
  dependencies `psizam::engine` and `psizam::admission`, dev-dependencies `wat
  =1.263.0` (assembles the small services tests write as text; the version
  the engine resolves to) and `serde_json` (reads the recorded C++ answers).
  Both were already in the lock file. `rust-version` is 1.97, the engine's.
* New crate `rust/node/psinode-replay` (see "Deviations").
* The profile of the node workspace is the engine crate's: dependencies are
  optimized in `dev` too, so psitri, `psibase` and wasmtime are optimized
  and the three member crates are not. A replay of 207 blocks takes 29 s in
  a `dev` build.

No new third-party dependency was added anywhere.

## The fork database (plan T14, added after the rest of this file)

`ForkDb` in `src/fork_db.rs` is the C++ class without block production and
without snapshot transfer: `insert`, `erase`, `get*`, `set_subtree`,
`blacklist_subtree`, `async_switch_fork`, `trySetHead`, `execute_fork`,
`execute_block`, `commit` (with the commit callback of
`blocknet::load_producers` inside it), `gc`, `get_common_ancestor`,
`is_ancestor`, `in_best_chain`, block data rows, `getProducers`, the three
`verify` overloads, `on_state_checksum`, `on_state_signature`,
`should_make_snapshot`, `verify_state_checksum`, and the constructor that
reloads `[irreversible, head]` from the store. The rules it implements
(fork choice, commit, pruning), each with its C++ source, the consensus
modules that drive it, the results against C++ nodes, and what was found in
the C++ are in `../psinode/NOTES.md`.

What changed in this crate for it:

* `src/fork_db.rs`: `execute_block` was split (`execute_block_state` takes
  the header state `insert` made; `execute_block` is as before for the
  replay tool); `ForkDb`, `ForkError` (`ConsensusFailure` is not an
  `Error`: nothing between where it is raised and `main` may swallow it),
  `Xid`, `BlockOrder`, `StoredBlock` (a block is kept as the bytes that were
  received, which is what is sent on), `TestExecutor`.
* `Cargo.toml`: `log = "0.4"` (the fork database logs on the C++ channels
  `chain` and `block`, in the C++ phrases). Already in the lock file.
* `tests/fork_db.rs`: 9 tests of fork choice, commit and pruning on
  synthetic blocks (a test executor stands in for the services).
* Nothing else: `db.rs`, the contexts, the native functions, `psizam::engine`,
  `psinode-storage` and psitri are untouched. **No defect was found in any
  of them**; the live runs add 1,519 + 1,519 rows and several hundred
  signed state checksums to the evidence that execution agrees with the
  C++.

Differences from the C++ class, all of form: blocks are named by id where
the C++ holds pointers (a `BlockHeaderState` is cloned out); `on_accept_block`
is a closure that is given the `ForkDb` back, because it commits from inside
the fork switch; `gc` returns the ids it removed; a consensus failure is an
error value; `on_state_checksum` does not sign (no prover: plan T21, T23);
`get_block_id` remembers the ids it read from the block log below the
commit index, where the C++ unpacks a whole block each time.

## Snapshots in the fork database (plan T26, added after T14)

`src/fork_db_snapshot.rs` is the snapshot part of `ForkDb.hpp`. It is a
child module of `fork_db` (declared there with `#[path]`, re-exported from
`fork_db`), because it is the same C++ class and uses its private members;
`fork_db.rs` itself gained only the declaration (10 lines).

| Rust | C++ | What |
|---|---|---|
| `LightHeaderState` (`new`, `maybe_advance`), `ForkDb::light_validate`, `ForkDb::push_light_header` | `ForkDb.hpp:539-634`, `:1306-1315` | Follows the producer sets through headers alone, from the committed block. Each header: `sha256(JointConsensus)` must equal its `consensusState`; a header that ends a consensus change is verified by the consensus algorithm (the `light_verify` callback, in `../psinode/src/snapshot.rs`) and recorded as a `ConsensusChangeRow`; the header goes into the block log (`blockLog`, `blockProof` if it has a signature, a `BlockDataRow` if it has `auxConsensusData`) of a revision that is not the head's |
| `KeyRanges`, `SnapshotLoader` | `:643-758` | The rows of a snapshot as they arrive, written on the validator's revision; only `service` and `native` ("Wrong database in snapshot"); ranges must not overlap ("Snapshot parts overlap") |
| `SnapshotSender`, `ForkDb::send_snapshot` | `:760-812`, `:1489-1493` | `service` then `native` of a stored revision in parts of about a mebibyte: the same parts as the C++ (verified byte for byte, `../psinode/tests/snapshot.rs`) |
| `ForkDb::get_next_light_header_num` | `:1316-1349` | The next header a light validator needs: the start, the committed block or the end of a `ConsensusChangeRow`; every header once the snapshot block is in joint consensus |
| `ForkDb::start_snapshot`, `add_to_snapshot` | `:1350-1366` | |
| `ForkDb::apply_snapshot` | `:1369-1447`, `ForkDb.cpp:6-21` | "Incomplete snapshot"; each signature: "Not a producer X" (account and key must be a producer of the validated set), "Producers must be in order", the verify service in the validated auth state; "Not enough signatures on snapshot" (weak threshold); "State checksum does not match" (the `KvMerkle` roots of what was loaded); "Invalid status row in snapshot"; "Wrong id in snapshot". Then the snapshot block is the head, the commit index and the only block of the best chain; its revision is stored under its id and made the store's head; the `SnapshotRow` and the `LogTruncateRow` are written |
| `ForkDb::get_last_snapshot_id` | `:1448-1488` | The newest `SnapshotRow` with this node's own checksum and a weak threshold of signatures: what can be sent |

**What a follower stores** (so that `psibase create-snapshot`, the C++ tool,
can make a snapshot from a Rust node's directory, and so that the node can
serve one): for every block with a `ScheduledSnapshotRow` that becomes
irreversible, the `SnapshotRow` with its own checksum (`on_state_checksum`)
and every verified producer signature (`on_state_signature`); the revision
of such a block stays stored under its id (`remove_revisions` keeps it);
`ConsensusChangeRow`s (`BlockContext::write_revision` when it executes the
block; `push_light_header` and the file loader for the part of the chain it
did not execute); `BlockDataRow`s for blocks that prove irreversibility;
the block log. A node that started from a snapshot has all of these from
the snapshot on, and the consensus-change headers from before.

Differences from the C++, all of form: the validator and loader are passed
by value or `Box` where the C++ moves `unique_ptr`s; `light_verify` is a
closure that gets the `ForkDb` back; `get_next_light_header_num` and
`get_last_snapshot_id` read all `ConsensusChangeRow`s / `SnapshotRow`s and
pick, where the C++ seeks (`kvLessThanRaw`, `kvMaxRaw`); `apply_snapshot`
returns the id of the new head; "Wrong id in snapshot" is raised before the
state is inserted (the C++ inserts, erases, and then reads the erased
state for the message).

## Transaction flow

`BlockContext::exec` → `TransactionContext::exec_transaction`
(`TransactionContext.cpp:219-258`):

1. `ConfigRow` and the `WasmConfigRow` of table 5 are read (defaults if
   absent); the number of running services is set from it; the stack budget
   of the transaction is `max_stack_bytes`.
2. Block 2's first transaction is the genesis action: exactly one action,
   its data a strictly valid `GenesisActionData`; for each service: account
   not zero and new, `CodeRow{codeNum, flags}`, verify services recorded,
   the code admitted (`vmType == 0`), `set_code`.
3. Every other transaction: `Action{sender: 0, service: transact, method: 0,
   rawData: pssz(ProcessTransactionArgs)}` entered through the
   `processTransaction` export of `transact`.
4. `transact` calls each action through the native `call`; each service is
   instantiated at its first use in the transaction (`ExecutionContext::run`:
   instantiate, the module's start function, the `start` export, then the
   entry point), and re-entered in the same instance afterwards.
5. The `WasmConfigRow` is read again.

**Nested calls and re-entrancy.** A callee's instance is another store. A
service that is called while one of its calls is suspended in a host
function (`A → B → A`) cannot be entered through its instance, which the
engine has borrowed: the host function that calls out leaves a pointer to
its own `HostContext` in the execution context (`native_functions::nested`),
and `ExecutionContext::run` re-enters through it. This is the one `unsafe`
block of the crate; it relies on calls being strictly nested on one thread.

**The stack rule** (`call`): the caller's remaining budget is
read from its store (`HostContext::stack_remaining`), must be at least 4,096
("stack overflow"), and the callee starts with the remainder minus 4,096;
`TransactionContext::remaining_stack` carries it and is restored on return.

**Speculative write sessions.** `exec` with `enable_undo` opens a nested
session that is kept by `commit` or abandoned when the transaction fails.
A block that is applied runs every transaction without undo: a failure
fails the block.

**Traces.** With `SystemContext::trace` (the default) every action trace
holds its action, return value, console output, inner traces and time; a
failed action's trace has its `error`, and the transaction's trace has the
error of the failure that ended it. Traces are built by value: an action's
trace is owned by its `ActionContext` while it runs and is appended to the
caller's inner traces when the call returns (the C++ appends it before the
call and passes a reference; the order is the same because nothing else is
appended to the caller's trace meanwhile).

**The abort protocol** is ported as written (`service_abort`, `abort_error`,
`aborting`, `first_abort`, `fail_if_aborting`), including `return_aborts`,
which no node sets. With it off, an abort unwinds to the top.

**Run-mode calls** (`call` with flags 1 or 2): a producer runs the callee in
the alternate context map, subjective, and records its return value; a node
that applies a block does not run an `rpc` callee, runs a `callback` callee
and ignores its failure, and takes the return value from the block's
`subjectiveData` in both cases ("missing subjective data" if none is left).
`exec` requires every recorded entry to have been read ("transaction has
unread subjective data"). Every one of the 514 + 177 + 96 replayed
transactions passed that check; the chains hold 167 run-mode calls in the
traced capture alone (`transact` asks `cpu-limit` in `rpc` mode).

## Block flow (validation path)

`fork_db::execute_block(prev, block)`:

1. `BlockHeaderState::next(prev, header)`: the producer schedule and, if
   the header has `newConsensus`, the next auth state (`BlockAuthState::next`:
   `authCode` must be present exactly when services or the proof wasm
   configuration change).
2. `validate_block_signature`: the producer's claim from `prev`
   ("Invalid producer for block" if none); a claim without a service is not
   checked; otherwise the claim's verify service runs in `verify` mode in a
   read-only block context on `prev`'s auth revision, with
   `sha256(00 ce a8 'B' ‖ blockId)`.
3. `BlockContext::start_block`: status row (previous, number, time, the
   promotion of a pending consensus, `commitNum`), block size rule.
4. `validate_transaction_signatures`: a read-only block context on the state
   at the start of the block, started at the block's time; each proof runs
   its claim's verify service unless a verify token matches (there are none
   without node-local services).
5. `exec_all_in_block`.
6. `write_revision` with a `FixedProver` holding the received signature:
   `update_auth_services`, `newConsensus`, the single-producer commit rule,
   `ConsensusChangeRow` (node-local), `prevAuthServices`, `consensusState`,
   `trxMerkleRoot`, `eventMerkleRoot`, the status row, `blockLog`,
   `blockProof`, `call_on_block`, then the revision under the block id.
7. The id this node computed must be the id of the header as received
   ("blockId does not match").

What is written to which database is in the table at the top of
`block_context.rs`.

## Native functions

All in `src/native_functions.rs`; C++ lines are of `NativeFunctions.cpp`.
"Abort" is a service abort (text prefixed `service 'X' aborted with message:
`); everything else is a plain failure. The order of checks is the C++'s and
is tested (see "Results", 4).

| Function | C++ | Notes |
|---|---|---|
| `getResult` | 664-670 | Copies only if `offset < len` and the destination is not empty. |
| `getKey` | 672-677 | |
| `writeConsole` | 679-692 | Only with tracing; appends to the last console trace of the action or starts one. |
| `abortMessage` | 694-709 | Sets `service_abort`, `abort_error`, `first_abort`. The text in the error is UTF-8 with replacement (see "Deviations"). |
| `clockTimeGet` | 711-735 | Refused unless subjective. Clocks 2 and 3 are the time since the transaction context was made (no watchdog). |
| `getRandom` | 737-742 | Refused unless subjective; `/dev/urandom`. |
| `setMaxCpuTime` | 744-754 | Privilege check, clears the result. **Sets nothing**: only a producer limits CPU time and there is no watchdog yet. |
| `getCurrentAction` | 756-759 | |
| `call` | 761-860 | Order: stack, strict `Action`, flags (1, 2: only in a transaction; other non-zero: abort), sender (sudo needs privilege), aborting. The inner trace is in the tree whether or not the call failed. |
| `setRetval` | 862-866 | Clears the result. |
| `kvOpen` | 868-932 | Order: prefix length, mode (abort), privilege (abort), then per database (`db_mode::check_open`). |
| `kvOpenAt` | 934-945 | Order: handle, key length, permissions, then `open` ("Invalid mode" for 0). |
| `kvClose` | 947-950 | |
| `exportHandles` | 952-965 | Strict `vector<u32>`; at most 64; each must be open (a failure half way leaves the list half filled, as in C++). |
| `importHandles` | 967-972 | |
| `kvPut` | 974-1040 | Order: aborting, clear, handle, writable (abort), key length, value length, `getDbWrite`, then the old value, the storage count (doc/consensus/storage-billing.md), the constrained checks and admission for `native`, the write. |
| `kvRemove` | 1042-1076 | Notifies and refunds only if the key exists; no key length check. |
| `kvGet`, `kvGreaterEqual`, `kvLessThan`, `kvMax` | 1078-1142 | `matchKeySize` is checked before the handle. The found key is returned without the handle's prefix. |
| `checkoutSubjective`, `commitSubjective`, `abortSubjective` | 1152-1164 | The database layer's sections. Not gated by mode: a chain service in a transaction can open one (and cannot open a node-local database in it). |
| `socketOpen`, `socketSend`, `socketSetFlags`, `socketSubscribe` | 1166-1216, 1258-1278 | The three precondition checks each, with the C++ texts. Then: `socketOpen` validates its arguments and gives them to the `socket_open` callback of the database (the HTTP side's connector), which makes a socket that is added to the socket set under the calling context's close lock; without a callback or a socket set it returns `-52`. `socketSubscribe` returns `-52` without validating the subscription; `socketSend` and `socketSetFlags` fail with "this node has no sockets" in a node that has none. A chain service never gets past the `isLocal` check. |
| `readFile` | 1280-1313 | Checks, then the file under the node's mounts (`mount.rs`), or -1. Stricter than the C++ in what it reads: `../psinode/MOUNTS.md`. |
| `emitEvent` | 1218-1229 | Order: aborting, kind, mode, size (2,591 bytes), then the block's counter. |
| `fileAppend` ... `fileRead` | 1334-1372 | `filesOf`'s checks, then "This node has no file store". |
| `eventsRegion`, `eventsWait` | 1244-1256 | `indexerOf`'s checks, then "Events are indexed on the indexer's thread only" outside the indexer's context. In it: the region and the wait of `event_indexer.rs` ("Events" below). |
| `socketSubscribe` | 1274-1294 | The checks, then "Malformed arguments to socketSubscribe" for bytes that are not a `UiSubscription`; `-ENOSYS` on a node that keeps no events or serves no sockets, `-EBADF` for a number that is no socket, `-ENOTSUP` for a socket that cannot be sent events; otherwise the socket's sink and the subscription go to the hub (`ui_events.rs`) and the result is 0. |
| `kvGetStorageUsage` | | gofractally/psibase#2437: the four storage counters of the execution, privileged services only. It replaced `kvGetTransactionUsage`. |
| `getCalledServices` | | gofractally/psibase#3275: the accounts the execution has counted in its own run mode (`TransactionContext::called_services`: one walk of the service count's names, nothing kept for it), privileged services only. Not in the C++ node yet (`doc/consensus/cpp-follows.md`). |

`kvNotify` is gone (gofractally/psibase#2437): a write calls no service. The node counts what the write adds or removes (`TransactionContext::storage_usage`) and the transaction service reads the counts.

The constrained writes (102-572): `native` accepts tables 1, 2, 3, 5, 6, 7,
8, 12 only ("Unrecognized key in nativeConstrained", also for a key shorter
than two bytes); each row is checked strictly and against its key;
`CodeByHashRow` hashes its code and admits it under the transaction's VM
options; a wasm configuration row is checked against the ceilings
(`psizam::admission::VmOptions::check_ceilings`). `nativeSubjective` and
`nativeSession` writes are ported as far as they do not need sockets, the
usage meter or the host-configuration validator: a `SocketRow` can only be
rewritten unchanged (the WebSocket-to-P2P hand-over fails). A
`SocketIdentityRow` (taken from the local `x-http` only) and a `RunOriginRow`
(taken from the local `x-run` only, for an account, while the run's row
exists) are checked as the C++ checks them and consumed (`usage_meter.rs`):
they tell the usage meter whom a socket's requests and a posted run are
charged to (gofractally/psibase#2368; `../psinode/NOTES.md`, "Usage
metering").

## Limits and accounting

| Limit | Where |
|---|---|
| `maxKeySize`, `maxValueSize` | `TransactionContext::config`, read when the context starts an entry; `kvPut`, `kvOpen`, `kvOpenAt` |
| `maxBlockSize` | `BlockContext::start`, `check_block_size` |
| `maxUiEvents`, `maxHistoryEvents` | `BlockContext::start`, `emit_event`; counted whether or not events are kept; rolled back when a transaction context ends failed |
| `numExecutionMemories` (1..64, checked when the row is written) | the limit of an execution other than a transaction and of the other run modes (`start_service_count`); `SystemContext::execution_memories` is a constant, 128 |
| `maxCallDepth` (`ConfigRow`, optional; absent 14; 8..14) | `TransactionContext::enter_call`, from `call` and `kvNotify` before the call has a trace; "call depth exceeded: at most N nested calls" (gofractally/psibase#2409) |
| `maxServicesPerTransaction` (`ConfigRow`, optional; absent 32; 16..64) | `TransactionContext::count_call`, at every call, before `get_execution_context`: the names called, as doc/consensus/service-count.md defines; "service limit exceeded: at most N services in one transaction" |
| `VMOptions` | admission of stored code, instance limits, `max_stack_bytes`; `max_stack_bytes × 16 ≤ 256 MiB` when a context is made |
| 64 handles, 4,096 bytes for a call | constants |
| CPU time | none: only a producer applies one |
| Storage deltas | `kv_resource_deltas`, through `get_delta`, with the C++ defect (below) |

## Results, by acceptance item

Commands, from `rust/node/psizam`:

```sh
# everything that needs no capture (about 10 s after the first build)
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-native -p psinode-replay
perl -e 'alarm 1500; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode-native -p psinode-replay -- -D warnings

# with the captures (70 s)
PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full \
PSINODE_REPLAY_CAPTURE=/tmp/psinode-rs-exec-cap2/out/single \
  perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-replay --test replay -- --nocapture --test-threads 1

# the tool
cargo build --offline -p psinode-replay
F=/tmp/psinode-rs-fixtures-full/single
perl -e 'alarm 900; exec @ARGV' target/debug/psinode-replay $F/a.snapshot $F/tap-a.p2pcap $F/a.statedump
F=/tmp/psinode-rs-exec-cap2/out/single
perl -e 'alarm 900; exec @ARGV' target/debug/psinode-replay --expect-traces $F/traces.jsonl \
    $F/a.snapshot $F/tap-a.p2pcap $F/a.db0.statedump $F/a.db1.statedump $F/a.db2.statedump \
    $F/a.db3.statedump $F/a.db4.statedump $F/a.db5.statedump
```

The capture with traces (about five minutes; then the dumps of every
database, which need the kept node directory):

```sh
# from the repository root; p2p-tap, ws-relay and state-dump.wasm built as
# ../psinode-difftest/NOTES.md says (I used the copies another worktree of
# this commit had built: --tools, --state-dump)
C=/tmp/psinode-rs-exec-cap2
perl -e 'alarm 880; exec @ARGV' python3 rust/node/psinode-difftest/capture/capture_chain.py \
    --build <home>/psibase-cpp-reference --out $C/out --work $C/work --keep \
    --scenario single --time-limit 820 --follow-seconds 15 --transfers 6
for d in 0 1 2 3 4 5; do perl -e 'alarm 100; exec @ARGV' <home>/psibase-cpp-reference/psitest \
    <state-dump.wasm> $C/work/single/a $C/out/single/a.db$d.statedump $d; done
# (the offline test's fixture was extracted from this capture then; with
# the host API of doc/consensus/host-api.md its answers are written by this
# node: doc/consensus/host-api-vectors/conformance.json)
```

**1. Replay of `single`: equal.** Three captures of the scenario:

| Capture | Blocks | Transactions | Signed checksums equal | Rows equal at the dumped states |
|---|---|---|---|---|
| `/tmp/psinode-rs-fixtures-full/single` (the capture of T00) | 207 of 207 | 514 | 192 of 192 | 1,969: `service` 951, `native` 612 (two states: the snapshot's block 204 and the dump's block 208), `blockLog` 203, `blockProof` 203 |
| `/tmp/psinode-rs-storage-cap1/out/single` | 59 of 59 | 160 | 39 of 39 | 2,494: `service` 1,960 and `native` 306 (two states each: blocks 56 and 60), `blockLog` 114, `blockProof` 114, `prevAuthServices` 0 |
| `/tmp/psinode-rs-exec-cap2/out/single` (with failing transactions and the conformance service) | 57 of 57 | 177 | 42 of 42 | 2,527: `service` 1,991 and `native` 316 (two states each: blocks 54 and 58), `blockLog` 110, `blockProof` 110, `prevAuthServices` 0 |

The signed checksums come from the `StateChecksumMessage`s of the peer
recording, so a state root is compared after nearly every block (all but
the boot blocks and the last few): a divergence would be located to a
block. Block ids: `execute_block` requires the id computed here (from the
header this node completes: `consensusState`, `trxMerkleRoot`,
`newConsensus`, `commitNum`) to be the received one, for every block.
`blockLog` rows are the blocks as this node re-encodes them, `authCode`
included, byte for byte the C++ rows.

**2. Traces: equal for every transaction the node ran; one refusal differs
in text.** In the traced capture the harness pushed 175 transactions (the
`psibase` command line pushes others, which are in blocks but whose answers
the capture does not see):

| Kind | Compared | Equal |
|---|---|---|
| applied (in a block): the trace of the block's execution here against the trace the C++ producer returned | 83 | 83 |
| failed, answered with a trace | 90 | 90 |
| refused with a text only | 2 | 1 |

5,574 action traces were compared in full (action with arguments, return
value, console, error, inner traces in order; not the time). 167 inner
traces of run-mode calls were compared by return value alone, which is the
C++'s own difference between a producer and a node that applies the block
(`../psinode-replay/src/traces.rs`).

How the C++ traces were obtained: `capture_chain.py` records the answer of
`POST /push_transaction?wait_for=block` for every transaction it pushes
(`traces.jsonl`: the trace of the `PushReply`, with the reply's `level`,
`outcome` and `block` beside it; the level was called `applied` and the
body was the bare trace before gofractally/psibase#2419). A transaction that fails is not in a block; the node's
answer is the trace of its speculative run (`transact::execTrx` posted by
`r-transact`, run by `BlockContext::callRun`), which the replay reproduces
on the state of the head the C++ node had (`psinode-replay`'s
`speculative_run`: a producing block context, `transaction` mode, an empty
abandoned section). Which head that is: the run is posted, and a thread of
the run queue executes it on the head the node has when it takes the run
(`RunQueue.cpp`, `WasmThreadPool::Impl::run`; here
`run_queue::RunQueue::run_one`), which can be a block after the head the
capture read before it pushed. Every such trace held the block it ran in
(`virtual-server::useNetSys` → `diff-adj::getQDiff` →
`transact::currentBlock`: the road of a price before the adjuster moved into
billing, which now reads the block's time from the status row and calls no
service for it), so one block's difference was a trace difference.
The capture records the head before the push and after the answer; the
replay compares on the first and, if that differs, on each later one up to
the second, and reports how many were equal on a later head (first seen on
Linux with the C++ of the same commit: 1 of 90, gofractally/psibase#2389;
`tests/replay.rs` `a_failed_push_is_compared_on_the_heads_the_node_had`).
The failures: an action on a missing service; an
insufficient balance and an existing account (aborts in a service called by
`transact`); an abort in a service called by a service called by `transact`;
a bad signature (`service 'verify-k1' aborted with message: signature
invalid`, the verify run); code over `max_pages` (admission's text:
`native WASM exceeds max_pages: 640 is more than 512`); the events limit of
a block; the stack budget (`stack overflow`); traps (`wasm trap: wasm
`unreachable` instruction executed`, a memory fault with its address);
spans and pointers outside memory; and the 83 failing conformance cases.
The two refusals with a text (status 500, no trace): an auth failure
(`service 'transact' aborted with message: Authorization for davidcapa ->
tokens::credit failed`), which is also the error of this node's run, so it
is equal; and

> **the one difference**: after block 22, transaction `ff3dd69f5bad900f`
> (`tokens::nosuchmethod` by `alice`, one claim, no proof). C++ answered
> `service 'transact+1' aborted with message: proofs and claims must have
> same size`; the error here is `proofs and claims must have same size`.

Analysis: `transact+1` is `r-transact`, the chain service that handles
`POST /push_transaction`. It checks the sizes in its HTTP handler
(`RTransact.cpp:62`) and aborts there; the transaction never reaches the node's execution. A replay
does not run HTTP handlers (plan T19), so what it reports is the node's own
check of the same condition (`ForkDb.hpp:1178`, `TransactionContext.cpp:346`:
the same words, without a service's prefix). Nothing was changed to make the
texts meet; `psinode-replay --expect-traces` exits 1 on this capture because
of it, and `single_chain_with_traces` allows a difference only among
refusals and prints it.

**3. Replay of `cluster`: equal.** 60 of 60 blocks (CFT with three
producers, BFT with four, a producer stopped and restarted, back to CFT, an
election), 96 transactions, 18 of 18 signed checksums, 1,210 rows
(`service` 854, `native` 248 in two states (blocks 55 and 61), `blockLog`
54, `blockProof` 54). 47 block signatures verified here (the 13 before the
producers have keys are unsigned). Mutations of a signed block of the
three-producer phase, each rejected by the check meant to reject it (15 in
all): six flipped signature bits, no signature, the signature of the block
before, four header changes (each changes the signed id), a producer not in
the schedule ("Invalid producer for block"), the two other producers of the
schedule (their claim is found; the signature is not of their key), a
transaction removed ("blockId does not match"). And on `single`: three
flipped bits of a transaction's proof, and the proof removed. The unmutated
block is accepted in the same test.

**4. Native-function conformance: equal.** The service
(`../conformance/src/lib.rs`) runs a script of native calls
given in its action's data and returns what each call returned and left in
the result and key buffers. The capture deploys it on the C++ chain
(`setcode`), runs 63 cases unprivileged, makes it privileged, and runs 51
more: 114 cases, 83 of which end in an error. Under Rust they run twice:
inside the replay of that chain (item 2: all traces equal), and offline in
`tests/native_functions.rs` against the recorded answers, on a chain of two
services made in the test: 111 of 114 equal in error text, return value and
console; 3 are named as depending on the surrounding chain (the size of the
status row; two run-mode calls that the C++ answered from a block) and are
only required to end the same way. Covered: every chain host function,
normal, at a boundary and invalid (handles: none, closed, 64, 65, reuse
order, export and import; keys at and over the limit; modes; every database
number; the `native` tables; `matchKeySize`; empty and out-of-memory spans;
nested and re-entrant calls four deep; sudo; run modes; sections; events;
the stack budget; traps). Not coverable on a chain: the local host
functions (a chain service that imports one is refused), and what lies
behind `isLocal`. `modes_and_local_checks` (23 cases, Rust only, from the
C++ source) covers the mode rules of `kvOpen` and the first check of the
socket and file functions.

**5. `cargo test`, `cargo clippy`.** Offline: `psinode-native` 24 tests (4
unit, 13 + 1 + 1 + 3 of the database layer as before, 2 new; 33 with the 9
of `tests/fork_db.rs` added by T14), `psinode-replay`
1 (the 4 that need captures print SKIPPED), `psizam::engine` 37 as before. With
the captures: all 5 of `psinode-replay`. Clippy with `-D warnings` is clean
for the two crates.

## What differs, and is not a divergence

**`writeOnly`** (not in the state root; plan 2.12 lets it differ). At the
head of the traced capture the C++ node has 1,458 rows and this node 18; 2
are equal. Only in C++: 1,453 rows of `events` and of its index, written by
the node's history indexer (plan T27), and 3 rows of `r-transact`, written
by its `onBlock` / `onTrx` notification callbacks. Here those callbacks run
too (they are chain services named in the `native` notify rows) and fail
with `unknown service account: x-db`: they need a node-local service, and a
replay has none. Only here: 16 rows that the chain's `events` service wrote
in its own `onBlock` callback, which on the C++ node finds the indexer
instead. All of it is subjective execution (`callback` mode), which cannot
write `service` or `native`. Set `PSINODE_RS_LOG_CALLBACKS` to see each
callback failure.

## Deviations from the plan, and judgment calls

1. **The replay tool is the crate `rust/node/psinode-replay`**, not
   `psinode-difftest` as the plan says: it depends on wasmtime, and
   `psinode-difftest` has to stay in `rust/` for the crates that read
   fixtures there.
2. **`header_validation` is in this crate**, not `rust/psibase`: it is
   written against the node's `Database`.
3. **Compile policy: compile where the module is needed.** A code row that
   is written is admitted (the objective part) and not compiled; the module
   is compiled at the first execution. The C++ compiles in the background
   when a block is applied and at the write when it produces. `WasmCache`'s
   scheduling (speculative bound, deferral, compile threads) is production
   policy (T23) and is not ported. An artifact store on disk is optional
   (`psinode-replay --artifacts`).
4. **No watchdog.** No time limit is applied anywhere, `BillingPause` does
   not exist, `clockTimeGet` 2/3 is wall time since the context was made,
   and `setMaxCpuTime` sets nothing even on a producing context. Correct
   for applying blocks; a gap for production (T18, T23).
5. **`callOnBlock`, `callOnTransaction` and `callPreverify` are ported in
   full**, not left as no-ops: they run whatever the rows name, in
   `callback` mode, errors ignored. See "What differs".
6. **Traces and events for tools**: `BlockContext::transaction_traces`
   (what `exec_all_in_block` made, the failing one included) and
   `BlockContext::events` with `SystemContext::keep_events` are not in the
   C++, which logs traces and hands events to a ring.
7. **Errors are text.** `Error::Other(String)`: an abort message that is
   not UTF-8 is carried with replacement characters, so the `error` of such
   a trace would differ from the C++'s bytes. `Timeout` and `Deferred` are
   variants and every place the C++ catches treats them as the C++ does.
   `Deferred` is raised by `emit_event` for a producer; nothing raises
   `Timeout` yet; a cancelled storage call is an `Other`.
8. **A service called while it is being initialized** (its start function
   or `start` export calls out, and the callee calls back) is refused with
   an error. The C++ would construct a second instance over the running
   one.
9. **Rows are read with the checked decoder** where the C++ uses an
   unchecked view (`execTransaction`'s transaction, the tapos flags in
   `exec`, old code rows in the remove checks): a row that does not decode
   is an error or is skipped instead of being read as garbage.
10. **`TransactionContext` and `BlockContext` are `Rc` with cells**; a
    context's failure is told to it (`set_failed`) where the C++ destructor
    looks at `std::uncaught_exceptions()`.
11. **The psitri dependency** is still the path dependency
    `psinode-storage` declares.
12. **Capture**: `capture_chain.py` gained `traces.jsonl`, the failing
    transactions, the conformance cases and `--no-conformance`. The stored
    fixtures of `psinode-difftest` were not regenerated.

## Changes to earlier work

* `src/db.rs`: `OwnedSession` and two constructors added (a session that
  holds an `Rc<Database>`, for an owner that keeps database and session in
  one object). Nothing existing changed; the database tests pass as before.
* `rust/node/psizam/Cargo.toml` and `Cargo.lock`: see "Workspaces". The
  engine configuration, `psizam::admission`, `psinode-storage` and psitri
  are untouched. **No defect was found in any of them.**

## Threads

Everything here is single-threaded: `Rc`, `Cell`, `RefCell`, and the raw
pointer to the suspended host context. That followed the storage layer
(psitri's handles were not `Send`; from revision `e52df935` they are, and
the adapter `psinode-storage` and `db.rs` here are what is left: the list of
types and the order of work for queries on other threads is in
`../psinode/NOTES.md`, "Threads"). What a move to threads touches: the
context types become `Arc` with a lock per context or stay thread-confined
(the C++ rule is that a `TransactionContext` never migrates, plan R11,
which is what the `Rc` types already enforce at compile time); the engines
(`vm_engine::runtimes`) are already process-wide and `Sync`; `WasmCache` is
internally locked. Nothing in the design shares a context between threads,
so a node can run one execution thread now and one context per thread
later without restructuring.

## In the C++ (reproduced as it is, not fixed)

1. **`getDelta`** (`NativeFunctions.cpp:606-614`) returns the entry at the
   lower bound without checking its key: a `(service, db)` that sorts before
   an existing entry is charged to that entry. Not consensus (the deltas
   reach wasm only through `kvGetTransactionUsage`). Known to the plan. Gone
   with the deltas (gofractally/psibase#2437).
2. **`BlockHeaderState`'s header constructor takes the auth state of the
   current producers as the base of a `newConsensus`** (`ForkDb.hpp:583-584`),
   where `initAuthState` (`:404-407`) takes the pending set's if there is
   one. `updateAuthServices` computes `authCode` against the pending
   services. If a second change of verify services lands while the first
   is not yet irreversible, the first path would look for code the header
   does not carry ("Missing required code") and reject a block its own
   producer made. From reading; not run (the captures have no such
   overlap).
3. **"database access disabled during proof verification" cannot be
   reached**: in verify mode a service keeps only `isVerify`, so `kvOpen`
   aborts at its privilege check first (`ExecutionContextWasmtime.cpp:568-574`,
   `NativeFunctions.cpp:892-903`). Harmless; the plan's 2.6 lists the
   unreachable text.
4. **A service re-entered during its own initialization** overwrites its
   instance (deviation 8).
5. **A transaction with a bad proof and a failing action is answered with
   the action's failure**: the speculative run does not verify proofs; the
   verification is a separate posted run. Not wrong, but the answer to "is
   my signature good" depends on what else the transaction does.
6. The plan's R10 item on `BlockContext::start` reading `status->head`
   without a check stands; here it is a match on both.
7. **`SnapshotLoader::KeyRanges::add`, "merge both"** (`ForkDb.hpp:665-672`):
   a part that closes the gap between two ranges sets the left range's end
   to the right range's end, erases the right range, and then falls
   through to "merge left", which sets the end to the *new part's* end. The
   merged range ends where the gap ended, the right range is lost, and the
   loader can never be complete. Reproduced
   (`key_ranges_merge_both_as_in_the_cpp`). A C++ sender sends parts in
   key order, where it cannot happen.
8. **`apply_snapshot`, "Producers must be in order"** (`ForkDb.hpp:1376-1386`):
   `prev` is never advanced, as in `verifyMsig` (`../psinode/NOTES.md`, "In
   the C++", 1): the check only refuses the null account, and one
   producer's signature repeated counts as many. Under CFT the weak
   threshold is 1, so it changes nothing there; under BFT a snapshot
   carrying one producer's signature `n/3 + 1` times passes. Reproduced.
9. **`apply_snapshot` reads a state it has just erased**
   (`ForkDb.hpp:1395-1400`: `states.erase(pos)` and then
   `pos->second.blockId()` for the text of "Wrong id in snapshot"). Not
   reproduced: the id is compared before the state is inserted.
10. **A snapshot is loaded on top of the state the node had.** The loader
    writes the snapshot's rows onto the revision of the committed block
    (`LightHeaderState::revision`) and never removes a row. A node with an
    empty database gets exactly the snapshot; a node that had executed
    blocks keeps every row the snapshot does not have, and "State checksum
    does not match" refuses the snapshot. So a node that is behind a
    truncated log but not empty cannot be brought up to date over p2p. From
    reading; reproduced as it is, not run (every node that received a
    snapshot in a test was empty).

## Not verified

* **x86-64, Linux.** arm64 macOS only.
* **`prevAuthServices` while two consensus configurations are in force.**
  Every dumped state has it empty (as this node has). What it holds during
  joint consensus is never compared; an error there would surface as a
  failed block signature only on a node started in that window.
* **BFT irreversibility proofs** (`auxConsensusData`) and every other
  consensus rule: `execute_block` does not look at them (T14, T25). "Every
  block signature verified" is the producer's signature of the block.
* **A verify-service upgrade or a change of the proof wasm configuration
  after genesis** (`authCode` in a later header). The captured chains carry
  `authCode` in block 2 and where producers get keys; `blockLog` rows with
  it are equal. The plan's W3 upgrade case was not captured.
* **Limits not reached by any capture**: `maxValueSize`, `maxBlockSize`
  with more than one transaction over it, `numExecutionMemories`, the
  4,096-byte rule of `call` at its edge, a changed `ConfigRow` or
  `WasmConfigRow` (W5).
* **A `callback` callee that fails on a node applying the block** (the
  swallow in `exec_called_action_with_flags`): the captured case of it
  failed on the producer and is in no block.
* **`return_aborts`**: ported from the source, never run.
* **Node-local services and everything behind `isLocal`**: subjective
  databases through host functions, sockets, files, the indexer.
* **R1 keys and hardware keys**: the chains sign with `verify-k1`.
* **A fork on a real chain.** A block that fails, a fork switch and a store
  reopened between blocks are covered since T14 (`tests/fork_db.rs` on
  synthetic blocks; `../psinode/tests/replay_capture.rs` and the live runs
  for failing blocks and restarts on real chains), but no real chain forked
  in any run.
* **The reduced fixtures stored in `psinode-difftest`** cannot be replayed
  (they lack the genesis block); the milestone tests need a full capture.
* That the reference build is the commit the plan names (as in
  `../psinode-difftest/NOTES.md`).

---

# T18: sockets, sections with sockets, the run queue, timers, the watchdog

Added by the HTTP task (plan T18 and T19; branch `rust-node-http`). The
server that uses all of this is `../psinode-http`, whose `NOTES.md` has the
differential results (449 requests to a C++ node and to this code at the
same block: 446 equal). This section is what changed in this crate. It
supersedes these statements above: "No watchdog" (deviation 4, and the
"CPU time: none" row of the limits), "there are no sockets here", the
`socketSend` / `socketSetFlags` / `setMaxCpuTime` rows of the native
function table, and "One answer of the C++ node differs in text" (the
answer is `r-transact`'s HTTP handler's, and with the handler running it
is the C++ text; the replay tool, which runs no handler, still prints its
own).

## What exists

| Where | What | Ports |
|---|---|---|
| `src/socket.rs` | `Socket` (trait) and `SocketBase`, `Sockets`, `SocketAutoCloseSet`, `SocketChange`, `CloseLock`, `BlockStamp` | `Socket.{hpp,cpp}` |
| `src/log_socket.rs` | socket 1 | `LogSocket.{hpp,cpp}` |
| `src/watchdog.rs` | `WatchdogManager`, `Watchdog`; 8 tests | `Watchdog.{hpp,cpp}`, `WatchdogTests.cpp` |
| `src/run_queue.rs` | `RunQueue::run_one`, `call_run`, `call_timer`, `exec_async_action`, `exec_async_export` | `RunQueue.{hpp,cpp}`, `BlockContext.cpp:510-645`, `:992-1011` |
| `tests/sockets_watchdog.rs` | 12 tests with node-local services written as text | |

Existing files changed (each change is additive; nothing a caller without
sockets or a watchdog sees differs, and the 383 blocks of the captures
replay as before):

* `src/system_context.rs`: `watchdog_manager` and `sockets`, both optional
  and `None` from `SystemContext::new`.
* `src/transaction_context.rs`: `owned_sockets`; the watchdog of the
  context and what it shares with the watchdog's thread; `set_watchdog`,
  `unbilled`, `timed_out`, `add_interrupter`; `get_billable_time` is the
  watchdog's; `reportError` and the destructor release the socket locks.
* `src/execution_context.rs`: an instance's interrupter is registered with
  its context; a run that failed in a context that timed out fails with
  `Timeout`; compiling is unbilled.
* `src/db.rs`: socket changes of a section (`SubjectiveRevision::socket_change_pos`,
  `commit_subjective_sockets`, `socket_set_flags`); a nested commit keeps
  the parent's position.
* `src/native_functions.rs`: `socketSend`, `socketSetFlags`,
  `commitSubjective` with the socket set, `setMaxCpuTime`.
* `src/block_context.rs` (three insertions): `reporting_in_block`,
  `head_stamp`, and `call_on_transaction` setting the former around its
  callbacks (gofractally/psibase#2357, which the reference build has and
  this tree's C++ does not; see `../psinode-http/NOTES.md`).
* `src/lib.rs`: the four modules.
* `../psinode-replay/src/lib.rs`: `Replayer::system_context` and `writer`
  (accessors; a caller installs local services before it applies blocks).

## The socket model

A socket is an object with a number (`SocketRow` in `nativeSession`, table
14); 0 and 1 are reserved (the producer multicast socket, which does not
exist here, and the log). A service names it in `socketSend(fd, bytes,
flags)` and `socketSetFlags(fd, mask, value)`; both need a subjective
context, a privileged node-local service, and a mode with sockets (not a
speculative run), with the C++ texts.

State of a socket that can close itself (`can_auto_close`): `closed`,
`force_close` (the host wants it closed: the peer went away),
`auto_closing` (flag `autoClose` = 2), `notify_close` (flag 1: call
`x-http::close`), `receiving` (flag `recv` = 4), `close_locks`,
`pending_recv`. It closes, once, when a close is wanted (`force_close ||
auto_closing`) and `close_locks == 0`; closing calls `Socket::on_close`,
which must not run wasm and posts its work.

* **Owner** (`SocketAutoCloseSet`, one per transaction context): a socket
  added for a context starts with `autoClose` and one lock held by the
  context; the flag `lockClose` (8) adds or removes the context's lock.
  When the context ends (`TransactionContext`'s drop, or `reportError`
  with the failure's text) the locks are released and what is then closing
  is closed, with the text if there is one.
* **In a section** (`checkoutSubjective` ... `commitSubjective`), flag
  changes are recorded and applied when the outermost section is published
  (`Sockets::apply_changes`): all are checked first; if any socket began to
  close meanwhile, none is applied, nothing is published, the section is
  reset to what is published and `commitSubjective` returns false (the
  service runs it again). An aborted section drops its changes. Outside a
  section a change applies at once.
* **Receiving**: `lock_recv` gives a lock at once if `recv` is set
  (clearing it) or remembers that a message waits; setting `recv` then
  calls `on_lock`. One message per time the service sets the flag.
* **`BlockStamp`**: `socketSend` gives the socket the means to ask for the
  head block of the sending run; only an HTTP request's socket asks.

Tested (`tests/sockets_watchdog.rs`): a reply and the close with the
context; a failed context closing its socket with the error; what was sent
before the failure staying sent; the privilege checks; a deferred reply
(a section clearing `autoClose`, a later send, the host's close, closing
twice, flags refused on a closing socket, `BADF` afterwards); an aborted
section; `recv` in both orders with a close during the handling; reserved
numbers, the log socket, shutdown, and that a socket table must start
empty.

## The run queue and the timer

`RunQueue::run_one(system, writer)` is one turn of
`WasmThreadPool::Impl::run`: the timer row first (if its expiration, on the
clock `clockTimeGet(1)` reads, has passed, its action runs in `rpc` mode),
else the `RunRow` with the lowest id not below the last one taken (then
wrapping); the row's action runs in its mode on the head state in a
producing block context with the row's `maxTime` as limit (the proof
timeout for `verify`), a speculative one on empty node-local databases
that are dropped; then the continuation runs in `rpc` mode with `(id,
trace, token)`, the token being the hash the C++ computes
(`VerifyTokenData`). It returns `Ran` or `Idle` with the timer's time.
The continuation removes the row; a row that stays is run again when the
queue comes round (as in C++).

Whoever owns the execution thread calls `run_one` between other work
(`psinode-http`'s `Node::run`, told by the database's `run_queue` callback
that a section wrote a row): everything on that thread.

**With workers (2026-12-05)** the queue is still the node thread's (the
cursor and `running` need no mutex: one thread takes rows), and a row is
run in two halves. `RunQueue::take` gives out the timer or the next row
and marks the row running (a running row is not taken again; a row for a
worker is left in the queue while the caller says no worker is free);
`run_action` is the row's action and may run on another thread for a
`speculative`, `verify` or `verifyTransaction` row (`runs_on_a_worker`),
on that thread's own system context, under its time budget instead of a
watchdog; its result (`ActionResult`: the trace and the token, made with
the verify context of the state the action ran on) is plain data. A
`verifyTransaction` row's action is not run: the row holds a pushed
transaction, and the node checks its claims under the budget it states
(`check_transaction`; its token is the claims' tokens, 32 bytes each). `RunQueue::finish` runs the
continuation with it on the node thread and reports both traces;
`run_taken` runs a taken row or the timer whole. A run on a worker that
tries what only the node thread can do fails with a text naming the call
(`NOT_ON_A_WORKER`; `db.rs`, `set_needs_node_for` and `needs_node_what`);
the list, and why no speculative or verify row can get there, is at the
head of `run_queue.rs`. `call_run` and `run_one`
are the two halves in a row, unchanged in what they do. The pool itself is
`psinode-http`'s (`run_pool.rs`); the account of what a worker can touch
and why no lock was added is in `../psinode/NOTES.md`, "The run queue's
workers". `budget.rs`: `ThreadBudget::expire` (the node stops: the run in
progress is cut off), the clock parks again after a timeout with nothing
to watch instead of ticking for a while, and `resume` wakes a parked clock
as `begin` does (a run that went on after a long compile could otherwise
pass its limit by the rest of the clock's park, up to 500 ms).

## The watchdog and CPU limits

One thread (`WatchdogManager`) for all contexts, as in C++: it sleeps to
the earliest deadline, at most 20 ms, cancels a context whose deadline has
passed and cancels it again on every look while it exists. A context's
watchdog measures from the context's creation; `set_watchdog` sets the
limit (`setMaxCpuTime` on a producing context, `call_run`); `unbilled`
pauses it around compiles. Cancelling sets the context's `timed_out` and
fires the `psizam::engine::Interrupter` of every instance the context made
(one made later is fired when it is made). The wasm stops at its next loop
iteration or function entry; whatever the run then fails with becomes
`Error::Timeout` ("transaction timed out"), and a timed-out context makes
no further execution context.

A system context without a watchdog manager (the replay tool) limits
nothing, as before.

Not ported: `accounting::Request` (cancelling a storage call that is in
progress; a run is interrupted in wasm, and a host function in progress
finishes first), `CpuAccounting.hpp`'s per-call budget in storage,
`StorageTimeoutTests.cpp` and `storage/cpu_accounting_contract.cpp`
therefore. `psizam`'s `timed_run_has_timed_out` mark has no counterpart
(wasmtime only).

Tested: the manager alone (limit, repetition, a short limit waking a
sleeping worker, pause and resume, a limit raised in flight and after the
cancel, removal, twenty at once); an endless loop under a limit, through
`setMaxCpuTime`, as a posted run with `maxTime` (its continuation runs and
gets the trace with the error); the node going on afterwards. Against the
C++: an endless loop pushed as a transaction is ended after 1.005 s there
and 1.009 s here with the same trace.

## Threads after plan T32, phase 1 (2026-12-03)

The two "Threads" sections of this file describe the state before it; what
is different now:

* `db.rs`: `Revision` / `ConstRevisionPtr` are `Send + Sync` (`Arc`); the
  shared state of a store is `Send + Sync`; a `SharedDatabase` is one
  thread's handle and another thread attaches through a `SharedDatabaseRef`
  (the module documentation of `db.rs` has the rules).
* `published.rs` (new, not in the C++): the head and the published
  node-local databases are read without a lock. The protocol, why a reader
  never uses a released value and why versions never go back are argued at
  the top of the file; the `unsafe` blocks (two `Send`/`Sync`
  implementations, the dereference in `Reader::load`, the frees in the
  publisher's pass and in `Drop`, the test hook) each say what they rely
  on. `tests/published.rs` is the stress test: 8 and 48 readers against a
  publisher at full speed (about 170,000 publications a second in a debug
  build on this machine), released values poisoned and kept so that a
  reader holding one is caught deterministically, versions per reader never
  decreasing, every value dropped exactly once and only by the publisher's
  thread. Two deliberately broken variants (a pass that ignores `HOLD`
  slots; a reader that takes the pointer before it pins) were run against
  it once and both fail it. **AddressSanitizer and Miri were not used: both
  need a nightly toolchain and this machine has stable 1.100.0 only.**
* `tests/threads.rs`: six threads attach and read the head (two chain
  databases that must agree, so a torn revision would show) and a
  node-local row while the writer publishes 400 blocks; a thread that is
  not the writer cannot write anything; the store closes cleanly after
  other threads had sessions.
* What a reader costs: `get_head()` is a `RefCell` borrow, one atomic load
  and a copy of the thread's own `Arc` (no line another thread writes).
  When a new head was published: one pass R1..R4 (four `SeqCst` operations,
  one of them a store to the reader's own 128-byte line) and seven
  allocations (the thread's own handles of the six trees and of the
  revision). `Database::db_root` now borrows a chain database's root
  instead of copying it on every read.
* The context types, `Sockets`, `ForkDb` are thread-confined as before.

### Results of phase 1 (2026-12-03, the node unchanged in behaviour)

```sh
# from rust/node/psizam (the storage crate from rust/)
cargo test --offline -p psinode -p psinode-native -p psinode-http -p psitest      # 28 test binaries, no failure
(cd .. && cargo test --offline -p psinode-storage)                                   # no failure
cargo clippy --offline -p psinode-native -p psinode-http -p psinode --all-targets --no-deps -- -D warnings   # clean
(cd .. && cargo clippy --offline -p psinode-storage --all-targets --no-deps -- -D warnings)                  # clean
cargo build --release --offline -j 6 -p psinode -p psinode-replay -p psinode-http -p psitest
L="python3 rust/node/psinode/live/sync_live.py --build $B --state-dump $SD --psinode-rs $R/psinode-rs --tools $R --time-limit 1450"
$L --phase single     # 37 checks, 0 failed
$L --phase http       # 4 checks, 0 failed; 720 of 726 requests answered alike, 6 differ in a PSSZ error text (as before)
$L --phase produce    # 39 checks, 0 failed
```

`rust/node/psitest/compare.py` (the command of `rust/node/psitest/NOTES.md`, release
`psitest-rs` of this build): 25 modules, 180 cases, 180 equal, 0 different.

**Replay speed is not worse.** One chain produced by the C++ node under the
transfer load of `tps_bench.py` (16 accounts, 16 connections, 30 s; 81
loaded blocks, 18,701 transfers; `psibase create-snapshot --blocks`),
executed by `psinode-replay` of the base (`6269d0f27`) and of this build,
alternating, three runs each, same warm artifact cache; transfers per
second over the loaded blocks (the tool's own per-block times), load
average 23 to 35:

| run | base | phase 1 |
|---|---|---|
| 1 | 1,003 (the first run of the series: cold) | 1,660 |
| 2 | 1,530 | 1,503 |
| 3 | 1,634 | 1,681 |

Every run: no difference in block ids, state checksums or state rows. The
request path is not slower either (`../psinode-http/NOTES.md`, "Threads
(T32)").

### The node-local databases on a thread that is not the writer

**Superseded on 2026-12-05 (gofractally/psibase#2276, #2277): every thread
writes the node-local databases through an engine write session of its
own, a section is the engine's transaction on the node-local root from its
first write, and no request is abandoned for having written.
`../psinode/NOTES.md`, "HTTP off the node thread, stage 2", has the rules;
what follows is the history.**

**How the C++ guards them** (`usePsitri.cpp`, `db.hpp`): the four
node-local databases (`subjective`, `nativeSubjective`, persistent;
`session`, `nativeSession`, gone with the process) are one
`IndependentRevision` of trees behind `subjectiveSnapshotMutex`. A read
outside a section copies the tree's pointer under that mutex. A section
(`checkoutSubjective` .. `commitSubjective`, the `PSIBASE_SUBJECTIVE_TX`
loop of a service) takes `subjectiveMutex` (through `WriteLock`) for its
whole length, on whichever thread, edits copies of the trees through the
one writer (behind the writer's gate), and publishes by replacing the
pointers. A direct write of a native row (`kvPutSubjective`: the node's
socket rows, the host configuration) takes the same lock for the one row.

**What queries do with them.** Counted on this node (the status target
`/native/admin/rs/threads`, two readings around a load; the numbers are in
`../psinode-http/NOTES.md`, "Threads (T32)"): every request opens sections
and the node writes the socket's row twice; a request that changes
node-local state for real (a login, a session, a cache a service keeps, a
deferred reply, a WebSocket handler, a pushed transaction's queue entry)
publishes from a section.

**Decision** (owner's constraint: no lock on the common read path; and the
judgment that a first step with one mutex around all of this would put
that mutex on every request, about five times):

1. **Reads**: the published `IndependentRevision` is a `Published` value
   like the head. A thread takes it when its version changed and reads its
   own copy. Done (phase 1), on every thread including the node's.
2. **A section on a thread that is not the writer takes no lock.** It reads
   one published snapshot, which is what the lock gave it in the C++ (no
   other writer's change appears in the middle). Done (phase 1) for
   sections that write nothing: `checkout_subjective` with a thread
   session does not touch the write lock, and its commit publishes nothing.
3. **A write on such a thread does not go to the store.** Phase 2 keeps it
   aside in that thread (`storage::Delta`, with marks for nested sections,
   as the chain databases' changes already are), merged under its reads.
   Two cases at the outermost commit:
   * **nothing was written to a node-local database** (only `temporary`
     rows, which are the context's; socket flag changes of the request's
     own socket): the commit is local. This is every request that is
     answered inside its own `serve`;
   * **something was written**: the thread cannot publish. The first step
     (phase 2) is to give the whole request to the node thread, which runs
     it again from the start exactly as today (nothing the thread did has
     left it: its writes were kept aside and its reply had not been sent).
     The later step, where it pays (phase 3: pushed transactions), is to
     send the changes with the version they were read at through the
     thread's ring; the node thread applies them if the databases it read
     have not been published since, and otherwise answers `false`, which is
     the answer a service already handles by running its section again
     (`commitSubjective` returning false exists today for sockets that
     began to close).
4. **The socket's row** of a request that a thread serves is that thread's
   (kept aside in the thread, removed with the socket), not a write to the
   shared table: `../psinode-http/NOTES.md`, "What would be visible if
   sockets were owned by different threads".

No mutex is taken on any of these paths. The write lock (`WriteLock`, an
atomic flag) stays what it was: the node thread's, held by its own
sections, and a second `lock` is the C++ error text.

### Built in phase 2 (2026-12-03): 3 and 4, and the time budget

*(Superseded on 2026-12-06 where it says "needs the node thread": a thread
that is not the writer writes the node-local databases in its own sections,
which publish at their commit; a socket of another thread is reached by
message (`socket.rs`, `SocketRouter`); `NEEDS_NODE_THREAD`, `needs_node`
and `clear_thread` are gone. What a thread may still give up, and until
when, is `SharedDatabase::commit_run`. `../psinode/NOTES.md`, "HTTP off the
node thread, stage 2d", has it. Native code's read of a node-local row
(`kv_get_subjective`, `kv_scan_subjective`) is of what is published, also
while a section of the thread is open, as the C++
`SharedDatabase::kvGetSubjective` reads the published roots
(`libraries/psibase/native/src/usePsitri.cpp`); `tests/threads.rs`,
`native_code_reads_what_is_published_while_a_section_of_its_thread_is_open`.)*

In a `Database` whose handle is not the writer's (`DatabaseImpl::detached`):

* **`temporary`** is `temp_pending`, a `storage::Delta` read over an empty
  tree, with a mark per section level (`SubjectiveRevision::temp_mark`):
  a nested section that is abandoned rolls back to its mark, the outermost
  abort to the mark of the section's start, `clear_temporary` clears it.
* **A write of a node-local row** (`subjective`, `nativeSubjective`,
  `session`, `nativeSession`), in a section or direct, fails with
  `NEEDS_NODE_THREAD` and sets the handle's flag
  (`SharedDatabase::needs_node`). This is the first of the two cases of 3
  taken at the write instead of at the outermost commit: the outcome is
  the same (the request is run again whole by the node thread) and the
  thread does not go on with a run that cannot be used. A section that
  writes a row and then abandons it would have stayed local under the
  commit rule; no service of the tree does that.
* **The rows of the thread's own sockets** (keys under `socket_prefix` in
  `nativeSession`, written by the thread's `Sockets`) are the exception:
  `kv_write_subjective` keeps them in `Local::thread_rows`, a `Delta` that
  this thread's reads of `nativeSession` are merged through and nobody
  else sees; it is cleared when the last row goes.
* **Socket flag changes of a section** are applied at the outermost commit
  to the thread's own sockets (`apply_changes`), without a publication.
* **Changes of the chain's state** are kept aside as on the writer's
  thread and dropped with the session; making trees of them (`fold`) is
  "needs the node thread".
* `socket.rs`: `Sockets::new_thread(handle, base)`: numbers `base +
  position` (`thread_socket_base(n) = n << 20`), the reserved numbers
  shared (`set_in_place` puts the thread's own log socket at 1 without a
  row), a number that is not in the set is "needs the node thread" for
  `send` and `set_flags`, `clear_thread` drops what an abandoned run left.
* `tests/threads.rs`,
  `what_a_thread_that_is_not_the_writer_writes_stays_in_the_thread`,
  replaces the phase 1 test and is the database half of "nothing of a
  cut-off run is visible outside the thread": after the thread wrote
  `temporary` rows through nested sections, a socket row, a chain row and
  tried a node-local row, the writer sees no row, no publication and the
  same head version; the thread took no lock.

**`budget.rs`** (not in the C++): the time limit of what a thread runs,
without the watchdog's mutexes. A thread has one `ThreadBudget`; its
deadline is an atomic in a 128-byte line of its own, its flag is the
interrupt flag of every instance the thread makes
(`psizam::engine::Instance::set_interrupt_flag`,
`TransactionContext::watch_instance`). One `BudgetClock` thread looks at
every deadline once a tick and cuts a run off with a compare-and-swap of
the deadline, the flag, then a tick of every engine
(`vm_engine::tick_engines`). The file's head argues why a flag raised for
one run can never cut off the next. A `SystemContext` with
`thread_budget` set gives its transaction contexts no watchdog; `unbilled`
takes module loading off the clock. A host function in progress (a storage
call) is not interrupted, as with the watchdog.

**`vm_engine.rs`**: a module any thread has loaded is in a map of the
process (`loaded`, a mutex taken only on a miss of the thread's own
cache); `WasmCache::deferring` is a cache that does not load at all (a
service thread's): the run fails with `MODULE_ELSEWHERE` and goes to a
thread that loads.

## Threads

(2026-12-06: a socket set is still one thread's, `Rc` and cells, but every
thread that executes services has one, and a service on one thread reaches
a socket of another by message: the head of `socket.rs`, "Threads".)

As first built: one thread, `Rc` and cells. The watchdog's thread shares with a
context only an atomic flag and a locked list of interrupters (both
`Send`). `Sockets` is single-threaded like the database under it; the
socket implementations of `psinode-http` reach their connections on the
I/O thread through channels. What changes with thread-capable storage is
listed in `../psinode-http/NOTES.md`, "Where a query runs".

## Not verified

* (`Psibase-In-Block` and `reporting_in_block`, once listed here, are
  gone: gofractally/psibase#2419. The block a transaction is in is `block`
  in the body of the reply to its push, and what `onBlock` answers is held
  until that block is the head: `Sockets::hold_for_block`,
  `ForkDb::release_block_hold`.)
* `Sockets::enable_p2p` and the `socketOpen` callback (T20) are run by
  `psinode-http`'s `tests/p2p.rs` and live (`../psinode/NOTES.md`, "Peers
  through services (T20)"); the path where the rewrite of the row happens
  *outside* a section (the hand-over at once instead of at publication) is
  ported from reading: x-peers always rewrites inside one.
* The run queue against the C++ beyond what HTTP reaches: `verify` runs
  with the proof timeout, the timer through `x-timer`.
* A commit that fails because a socket change cannot be applied
  (`commitSubjective` returning false) with a real service retrying; the
  state reset is ported from reading.


## Block production in the fork database (plan T23; branch `rust-node-produce`)

`fork_db.rs`, the section marked T23, is the production side of
`ForkDb.hpp`: `set_prover` / `sign` (`CheckedProver`, `prover.rs`: "No key
found for ..." unless the claim names no service), `start_block`
(`BlockContext::new` on the head's revision, `start`, `call_start_block`),
`abort_block`, `finish_block` (`write_revision` with the node's prover and
the claim the head names for this producer, the new header state and the
read of the block's proof, then `set_head`, then the block with its proof
into the fork database; "Produced block"), `fits_in_block`,
`push_transaction` (the proofs against the state at the start of the
block, with `call_preverify`'s tokens and `set_proof_watchdog_limit`; then
`BlockContext::push_transaction` with undo), `next_transaction`
(`call_next_transaction` in a write session on the block's database).
`async_switch_fork` keeps a pending block when it is better than every
other head (the three conditions of `ForkDb.hpp:1068-1088`).
`on_state_checksum` signs as `me` and returns the signature; `commit`
leaves it in `state_signatures_made` for the node to broadcast.

Different from the C++: `finish_block` makes the state of the block's
header and reads the block's proof BEFORE the store's head moves
(gofractally/psibase#3434); the C++ moves the head first (`ForkDb.hpp`:
`setHead` `:3939`, the state `:3953-3954`, the proof `:3959`), so a throw
from either (caught at `:3980`) leaves a block that was not produced as
the store's head, and its mend follows. `finish_block` has no `makeData`
argument (the caller sets the `auxConsensusData` of the stored block
with `set_produced_block_data`); `push_transaction` defers a transaction for
one of the C++'s two reasons only, a block with no room left for its
events (`BlockContext::emit_event`, gofractally/psibase#2423), never for
code that is not compiled. The events of a produced block are handed to the
node's hub when the block is the head ("Events" below).
How it is driven, and every result: `../psinode/NOTES.md`, "Production".

`get_block_id` (not production, changed with it): the cache of
irreversible block ids now also holds block 1, whose id is zero; it used
to take a zero id for "not found" and read and unpacked block 2 (the boot
block) at every call for block 1, which a node serving a peer that synced
from genesis makes at every new head. `../psinode/NOTES.md`, "Production",
"Different from the C++", 9.

## Events (plan T27; gofractally/psibase#2389, gap b)

What the C++ has in `UiEvents.{hpp,cpp}` and `EventIndexer.{hpp,cpp}`, as
it is here. Nothing of it is consensus: a block's header covers none of it
(`eventMerkleRoot` is copied from the status row as before), and whether a
transaction fits a block depends on the counters only, which are kept the
same whether or not the events are.

| C++ | here |
|---|---|
| the ring (`EventStream`), written event by event, published per transaction | the block's own buffer, `BlockContext::events`: one copy out of wasm memory per event, truncated when a transaction fails |
| `BlockContext::keepUiEvents`, set by the fork database | `BlockContext::keep_ui_events`, set by `ForkDb::start_block` and `execute_block_state` |
| `EventIndexer` on a thread of its own, reading the ring; the chain thread waits for it at the end of the block | `event_indexer.rs`: `x-index::run` on the chain thread at that point, reading the buffer through `eventsRegion` / `eventsWait`. A block without history events does not call it |
| `UiEventHub`: the chain thread's end and a dispatch thread | `ui_events.rs`, `UiEventHub`, over `ui_event_stream.rs` (the channel, the chain thread's calls, the dispatch thread's loop): `publish_transaction` when a transaction is applied, `publish` when the block is the head, `abandon`; a dispatch thread (`Dispatcher`) |
| `UiEventDispatcher`: topics, subscribers, `deliver`, `replay`, `shed`, `reset` | `Dispatcher`, the same rules |
| `UiEventSink` (a WebSocket): runs in the ring, copied out by the connection | `UiEventSink`: finished messages; `psinode-http/src/websocket.rs`, `WsSink` |
| `EventLimits` (`max-websockets`, `socket-lag-budget`), answer-only sockets | `EventLimits`, the same numbers and close codes |
| `ForkDb::publishUiEvents`, `uiEventsHeadIs` | `ForkDb::publish_ui_events`, `ui_events_head_is`, and `finish_block` |

**Different from the C++, deliberately** (the owner's rule: the chain
thread never waits for delivery; a subscriber that cannot keep up is
closed, not waited for):

1. **A transaction's events are delivered when the transaction is
   applied** (since gap 11 of gofractally/psibase#2389; before, when the
   block was the head, whole), as on the C++ node: one `EventsOfBlock` per
   subscription per transaction, the block event when the block is the
   head, and a block that is given up is taken back (`EventsReset`). How it
   is built, where it differs from the C++ (a channel and not a ring; the
   chain thread only pushes; a block of a catch-up run is still delivered
   whole) and what it measures: `../psinode/UI-EVENTS.md`.
   `PSINODE_UI_EVENTS_DELIVERY=block` is the node as it was.
2. **The chain thread does not wait** for the dispatch thread, at all (the
   C++ waits up to `socket-lag-budget`, once per episode). When
   `MAX_BLOCKS_WAITING` (64) blocks, 4,096 transactions' events or 4 MiB of
   them are waiting, the next is dropped and
   every subscriber is told `EventsReset` at the next block that is taken.
   That is also the bound on what the hub holds for a dispatch thread that
   is stuck (the C++ bound is the ring's size).
3. **Events are kept whether or not anyone is subscribed** (the C++
   writes none without a subscriber, and the first subscriber is told to
   read again at the end of the block it fell into). The cost is the copy
   of each event into the block's buffer, which the indexer needs anyway
   for history events; what it buys is that a first subscription is
   replayed from the last 5 s of blocks instead of reset.
4. **A sink that cannot take a replayed block is ended** ("too slow"); the
   C++ stops replaying to it and says nothing.
5. **Answer-only sockets**: "asked nothing for 2 s" is counted from the
   socket's last `socketSubscribe` (every query on the socket makes one),
   not from its last message of any kind.
6. `socket-lag-budget` is therefore only the dispatch thread's own budget
   (later than that at a block, it ends the hundredth of the subscribers
   with the most waiting); `max-websockets` is the C++ limit; `ui-events =
   off` makes no hub (`socketSubscribe`: `-ENOSYS`). History is indexed
   either way.

Not ported: the
ring (`EventStream`, `copyRun`, `release`, `ringShortOf`); the counters of
`/native/admin/perf` for events (the hub has its own `Counters`, read by
nothing yet); the idle grace (`idleGraceMs`: nothing to switch off). Tests:
`src/ui_events.rs` (the cases of `UiEventsTests.cpp` that are about what a
subscriber is sent), `../psinode-http/src/websocket.rs` (the sink's
bounds), `../psinode-http/tests/events.rs` (x-events over a real
WebSocket).

## The block log is compressed behind the block thread (branch `claude/rs-trx-hash`, 2026-12-08)

The owner's design: "you store it once uncompressed, commit, then compress
it and update". The format of a row is in
`doc/consensus/block-sections.md`, section 11; this is how the node gets
from one form of a row to the other. None of it is consensus: the block
log is in no state checksum (`StateChecksum` is the roots of the service
and native databases only), and snapshot files and `--dump-state` carry the
block's PSSZ, not its row.

1. **At a block's write** (`BlockContext::write_revision`) the row is
   `psibase::to_stored_with(block, None)`: every part as it is. The block
   thread never deflates. The row is in the block's own commit, as before:
   a block that is committed can be read.
2. **One worker**, the node's own thread `block-log`
   (`block_compressor::BlockCompressor`), is given the row's buffer (an
   `Arc`, not a copy) with the block's number and id after the revision is
   written. It makes the row the node would have written at once
   (`psibase::compress_stored`: deflate at level 3, the probe for parts
   above 1 MiB) or finds that nothing shrinks. It is not the block thread,
   not a service thread, not the network's.
3. **The row is replaced by the block thread, in a later block's commit.**
   `write_revision` of every block first takes what the worker has finished
   (`finished`, which never waits) and applies the replace rule
   (`block_compressor::replace`) against the row at that number in the
   revision it is writing: replace only if there is a row, its header's id
   is the id the worker was given, and its transactions and subjective data
   are still both as they are. Otherwise the result is dropped: no row
   (`Missing`), another block at that number, which is a fork that was
   abandoned (`AnotherBlock`), or a row that is compressed already. A block
   on a fork the node switched away from is therefore never written over
   the block that replaced it; and if the fork becomes the chain again its
   row is as it was written, which is a valid row.
4. **Bounds**: 64 blocks or 64 MiB of rows waiting (for the worker or to be
   replaced). One more is not given to the worker and its row stays as it
   is; nothing waits and nothing fails. Only a restart looks at it again.
5. **Stopping does not wait.** What was not replaced stays as it was
   written. A crash between the two writes leaves the same thing: a valid
   row.
6. **At a start** the last 64 rows of the head's chain that are still
   wholly as they are go to the worker again (`requeue`). That is the whole
   retry: one look for each start, at most 64 blocks back. A row older than
   that which was never compressed stays so for good. A row in which
   nothing shrinks looks the same as one never tried, so it is tried again
   at each start while it is among the last 64 (for a long part that is the
   probe).
7. **Readers** take either form (`psibase::from_stored`,
   `stored_header`). Nothing holds a row across a block's write.
8. **`block-log-compression = off`** (command line or config file, this
   node only; default `on`): no second write; the rows this node makes
   stay as written. The worker still runs, for the peers (below), and a
   block that came in compressed parts is still stored as it came. Rows a
   node wrote while it was on stay as they are.
9. **Not through the worker**: `Database::put_block`, used by the snapshot
   loader and the fork database's snapshot path, still deflates where it is
   called. Those are not the block thread executing a block, and there is
   no later block's commit to carry the replacement.

Counters: `block_store_stats`; one line (`Block log: ...`) at the stop.
`--dump-state` prints `block-log rows=.. compressed=.. row-bytes=..
block-bytes=..` on standard error.

Measured (`examples/block_sections_measure.rs` on a bench chain's log;
the live numbers from `programs/psinode/tests/test_block_proofs.py`):

| | Row made on the block thread, before | now | The worker |
|---|---|---|---|
| a block of 1,360 transfers (468 KB) | 398 us | 46 us | 334 us |
| a boot block (4.1 MB on average) | 31,762 us | 237 us | 33,239 us |
| a block of incompressible payloads (1.8 MB) | 1,351 us | 93 us | 1,656 us |

Live, the boot blocks and a few transactions (21 blocks, 37.5 MB): making
and putting the row 0.9 to 1.6 ms a block (the longest 5 to 10 ms, the
11 MB block), putting the replacement 0.2 to 0.7 ms a block; before,
22 to 26 ms a block and 116 to 119 ms the longest. The worker: 15 to 30 ms
a block, the longest 104 to 152 ms. Rows were replaced one block after
their own on average, two at most. Written: 37.5 MB of rows as they are,
then 14.1 MB of replacements for the 31.0 MB that shrank: 51.5 MB written
for 20.5 MB of rows kept, where deflating on the block thread wrote
20.5 MB. For transfer blocks the same arithmetic from the tool: 1.25 times
the block written, 0.25 kept.

Not measured: how far the worker falls behind under a sustained load of
full transfer blocks in a live node (no bench run was made on this branch).
From the tool, the worker needs 0.33 ms for a block of 1,360 transfers, so
one worker keeps up with several hundred such blocks a second; a run of
boot-sized blocks (33 ms each) at more than 30 a second would fill the
queue, and the rest would stay as written.

Tests: `rust/psibase/src/block_store.rs` (a row written as it is and
compressed afterwards is the row written at once),
`src/block_compressor.rs` (the replace rule; the bounds),
`programs/psinode/tests/test_block_proofs.py`
(`test_block_log_is_compressed_behind_the_block_thread`: with and without
the worker the same block ids and state; all rows but the last compressed;
a node stopped with rows as written compresses them at its next start).

## Blocks go to peers in the parts their producer made (branch `claude/rs-trx-hash`, 2026-12-08)

The protocol is `doc/consensus/block-sections.md`, section 12 (W1 to W7).
The owner's rules: compress once, at the node that first has the block; a
sender waits for the compressed parts, without a time limit; a node that
gets a block in parts keeps those bytes, stores them once, and sends them
on. This is where each of those is in the node.

- **One result for each block.** `BlockCompressor` (the worker of the
  section above) keeps rows by block id (`kept`, at most 256 blocks or
  64 MiB, the oldest dropped first): the row the worker made, or the row a
  block came in. The block log and the senders both read it.
- **Sending** (`psinode::blocknet::block_parts_for`, in the send loop of a
  peer that said `compressed`). The row is, in order: the kept one; the
  block log's row if it is deflated or has nothing worth deflating; else
  `BlockCompressor::want` gives the block to the worker (once, however
  many peers ask) and answers `Pending`. On `Pending` the peer's `last
  sent` is not moved, the peer is put in `Node::awaiting_row`, and the
  send loop returns: nothing waits on the node's thread. The worker's
  waker posts one task to the node's loop (`run.rs`), which calls
  `Node::rows_ready`: every waiting peer's send loop runs again. A clean
  stop keeps its links while a peer is owed the head (as before, 2 s at
  most), and takes those tasks meanwhile.
- **Receiving** (`recv_block_parts`): `psibase::from_stored_within(row,
  16 MiB)` (the bound, then the inflating, then the PSSZ), then the block
  is inserted as any block (`ForkDb::insert`: R7 first). Only when it was
  inserted is the row kept, and that is before the block is executed.
- **Storing** (`BlockContext::write_revision`): if a row is kept for the
  block's id, with the block's header and with or without proofs as the
  block is, that row is written, once; nothing is given to the worker. So
  a relay and a follower compress nothing and write each row once. A
  block the node produced, or got as a `BlockMessage`, is written as it is
  and replaced (the section above), unless a sender had the worker make
  its row before it was written.
- A node without the worker (the tests that make a `Node` by hand) sends
  parts as they are.

Measured, three nodes in a line (producer, relay, follower; the relay's
peer is the only source of the follower), the boot blocks and 41 signed
transactions, 28 blocks, 37,476,406 bytes of blocks
(`test_blocks_cross_a_line_of_nodes_in_the_parts_their_producer_made`):
each hop carried 20,507,356 bytes (54.7 %), the same on both hops; the
producer's worker compressed 28 rows, the relay's and the follower's none;
the relay and the follower wrote 28 rows once each (72 and 550 us a
block) and their block logs are the same bytes. Three of the producer's 28
sends waited for the worker, 4.4 ms on average and 8.0 ms at the longest;
for the others the parts were done when the send loop came to the block.
(A second run, 88 blocks, most of them small: 23 sends waited, 2.1 ms on
average, 8.8 ms at the longest; the hop below 7.5 ms, 2.2 ms of it
executing.)
From the relay accepting a block to the follower accepting it: 7.9 ms on
average over the last 8 blocks, 2.9 ms of it the follower executing. (The
machine had a load average near 400 during these runs.)

For blocks of transfers, from `block_sections_measure` (214 blocks of
1,360 transfers): a hop carries 344.0 bytes a signed transfer as a
`BlockMessage`, 86.7 in parts, 14.7 in parts to a peer without proofs;
compressing is 334 us a block, once; inflating is 292 us a block at each
node. The link speed below which the compressed block is there sooner
(bytes saved over time added): 4.5 Gbit/s on the first hop (compress and
inflate), 9.6 Gbit/s on each later hop (inflate only). For the 11.4 MB
boot block (5.1 MB in parts; 230 ms to compress, 55 ms to inflate):
177 Mbit/s on the first hop, 908 Mbit/s on later hops.

Not done: the parts are not required to be the canonical PSSZ of their
members (a relay could send the same block in other bytes; every reader
decodes them); a block served from a block log whose row is as written is
compressed by the worker each time it has left `kept` (the row in the log
is not replaced by that); no test holds the worker back to show a sender
waiting for long (the unit test of `want` and the three waits of the live
run are what there is); the C++ node has none of this.
