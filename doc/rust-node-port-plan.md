# Porting `psinode` to Rust: engineering plan

> **2026-12-03: the crates moved.** Every node crate is now under `rust/node/`
> (one workspace with a virtual manifest; `rust/psinode-X` here is
> `rust/node/psinode-X`, `rust/psitest` is `rust/node/psitest`), and
> `psinode-admission` and `psinode-vm` are one crate, `rust/node/psizam`
> (`psizam::admission`, and `psizam::engine` behind the feature `engine`).
> The paths below are as they were when each part was written.
> gofractally/psibase#2389.

Status: plan only. Nothing here has been built or run. It was written by reading
the tree at `bytemaster/head` (commit `6e2099fdc`), the pinned psizam checkout
(`412cf0b0`, found at `/Users/dlarimer/psibase-tokens/external/psizam`) and the
PSIO key specification. The existing build tree at
`/Users/dlarimer/psibase-cpp-reference` was built from the same commit
(`6e2099fdc`, with uncommitted changes to the Supervisor UI only), so its
`psinode`, `psitest` and `psibase` binaries are the reference implementation of
exactly what is described here.

Placement: `doc/` holds two kinds of thing. `doc/src/` is the published mdBook;
top-level files such as `doc/review-tour.md` and the directories
`doc/migrations/`, `doc/storage/`, `doc/runtime/` are internal engineering
documents. This file is an internal document and sits at the top level.

Conventions used below:

- `path:line` cites the C++ source at this commit. Paths are relative to the
  repository root unless they start with `psizam/` (the pinned psizam checkout)
  or `psio/` (the PSIO repository).
- **[inferred]** marks a statement that follows from the code I read but that I
  did not see stated or tested. **[not determined]** marks something I could
  not establish by reading. Both are collected again in section 7.
- "Objective" means part of what every node must compute identically.
  "Subjective" means node-local.

The goal being planned for: a Rust `psinode` that runs beside C++ `psinode`
nodes on one network. It syncs the chain from them, validates every block to the
same state, serves the same HTTP interface and eventually produces blocks.
Decisions already made (storage is psitri's Large Engine, the VM is wasmtime
only, serialization is PSIO, the wire protocol is the existing one, tokio / hyper
/ rustls, C libraries may be linked) are taken as given.

Three findings change the shape of the work and are stated first.

1. **"wasmtime only" means the gofractally fork of wasmtime, not the crates.io
   crate.** The C++ node does not link wasmtime's C API. It links a Rust static
   library (`psizam/wasmtime/shim/src/lib.rs`, 1,359 lines) over
   `wasmtime = { git = "https://github.com/gofractally/wasmtime", rev =
   "64fad474807ed464ec5754d1a521ea884008cfaa", version = "=51.0.0" }`
   (`psizam/wasmtime/shim/Cargo.toml`). The fork adds compiler features that are
   consensus rules: `Config::psizam_stack_meter` (the deterministic stack budget,
   enforced in generated code), `Config::psizam_unfused_madd` (the strict float
   profile) and a cancellable `CodeBuilder`. The Rust node must depend on the
   same fork at the same revision and can lift most of the shim directly, since
   it is already Rust.
2. **The stack cost of every function is computed by psizam's parser and handed
   to wasmtime.** `admitNativeWasm` returns `costs` (one `u32` per defined
   function, psizam's `byte_stack_usage`), and `compile_metered` attaches them
   to the module in a custom section (`psizam/wasmtime/shim/src/stack_meter.rs`).
   Where a transaction overflows the stack is therefore decided by the admission
   crate (`rust/psinode-admission`), which must reproduce those numbers exactly,
   not only accept and refuse the same modules.
3. **A node cannot accept or open a peer connection without running local
   (node-side) wasm services.** There is no native "connect to peer" code. The
   `/p2p` WebSocket endpoint is served by the `x-peers` service through
   `x-http::serve` (`packages/local/XPeers/src/XPeers.cpp:575-623`), and an
   outgoing connection is opened by `x-peers` calling the `socketOpen` host
   function (`XPeers.cpp:153-224`). Native code only takes the WebSocket over
   once a service rewrites its `SocketRow` to `P2PSocketInfo`
   (`libraries/psibase/native/src/NativeFunctions.cpp:353-385`). The first
   milestone below avoids this dependency with a native outgoing-only connector
   and says what replaces it.

---

## 1. Inventory

Sizes are lines at this commit. "Depends on" lists what a port of the file needs
from elsewhere, not every include.

### 1.1 Database layer and key spaces

| File | Lines | What it does | Depends on |
|---|---|---|---|
| `libraries/psibase/native/include/psibase/storage.hpp` | 293 | The storage boundary: `database`, `read_session`, `write_session`, `owned_writer`, `delta` (changes kept aside with nested marks), `cache_root`, `shared_root`, `durability`, `open_mode`, `full_info` / `usage_info`. No engine type escapes it. | nothing |
| `libraries/psibase/native/src/psitriStorage.cpp` | 1,480 | Implements that boundary on `psitri::big_engine`: three engine roots (0 top/manifest, 1 node-local, 2 cache), root lists stored as subtrees, per-thread readers, one serialized writer, merged reads through `psitri::delta_store` / `merged_cursor`, storage-full reporting, the identity sidecar file `psibase-storage-format`. | psitri `engines/big.hpp`, `transactions.hpp`; `CpuAccounting.hpp` |
| `libraries/psibase/native/include/psibase/db.hpp` | 329 | `SharedDatabase` (head, revisions by block id, subjective publication, callbacks), `Database` (sessions, nested write sessions, subjective sections, `kv*Raw`), `DatabaseCallbacks`. | `storage.hpp`, common `db.hpp` |
| `libraries/psibase/native/src/usePsitri.cpp` | 1,393 | Implements `db.hpp`: the `Revision` (six chain roots), top-root key layout (`0x00` head, `0x01 ‖ blockId` revision, `0x02` subjective), `removeRevisions`, the subjective write lock, deferred fold, `adoptRoot`, `prevAuthServices`. | `storage.hpp`, `Socket.hpp`, `nativeTables.hpp` |
| `libraries/psibase/common/include/psibase/db.hpp` | 165 | `DbId`, `KvMode`, `KvHandle`, `KvResourceKey/Delta/Pair`, `EventDb`. Shared with services. | PSIO |
| `libraries/psibase/common/include/psibase/nativeTables.hpp`, `src/nativeTables.cpp` | 674 + 232 | Every native table: number, key type, row type, which database it lives in. | PSIO, `block.hpp`, `SocketInfo.hpp`, `usage.hpp` |
| `libraries/psibase/common/include/psibase/headerValidation.hpp` | 141 | `writeCode`, `updateCode`, `updateCodeByHash`, `copyServices`, `updateServices`: maintain the auth-service mini-database used to verify block signatures. | `nativeTables.hpp` |
| `libraries/psibase/native/include/psibase/BucketSet.hpp`, `src/BucketSet.cpp` | 34 + 95 | The handle table of a service: `open`, `add` (import), `close`, lookup. Handle numbers are visible to wasm. | common `db.hpp` |
| `libraries/psibase/native/include/psibase/CpuAccounting.hpp` | 221 | `accounting::Request` / `Scope` / `Publication` / `Cancelled`: cancellation points inside storage calls, driven by the watchdog. | nothing |
| `libraries/psibase/native/include/psibase/storageDiagnostics.hpp` | 40 | Attributes `/proc/self/smaps` mappings to the database directory (perf endpoint only). | nothing |
| `libraries/psibase/native/include/psibase/NativeAotCache.hpp`, `src/NativeAotCache.cpp`, `src/NativeAotDatabase.cpp`, `src/NativeArtifactCache.cpp` | 141 + 286 + 228 + 110 | The compiled-module store: digest-verified records under engine root 2 or a directory, size bound, discard counting. | `storage.hpp` |

The databases a transaction can name (`libraries/psibase/common/include/psibase/db.hpp:12-98`):

| `DbId` | Value | Lives in | Follows forks | In state root | Notes |
|---|---|---|---|---|---|
| `service` | 0 | revision root 0 | yes | **yes** | service tables |
| `writeOnly` | 1 | revision root 1 | yes | no | history / event index; written by transactions, read by RPC |
| `native` | 2 | revision root 2 | yes | **yes** | objective native tables; every write is checked |
| `blockLog` | 3 | revision root 3 | yes | no | `u32 blockNum` → `Block` |
| `blockProof` | 4 | revision root 4 | yes | no | `u32 blockNum` → signature bytes |
| `prevAuthServices` | 5 | revision root 5 | yes | no | not reachable from wasm; a copy of the `native` root as of the block before joint consensus began |
| `subjective` | 64 | local root, slot 0 | no | no | persistent, node-local, sections only |
| `nativeSubjective` | 65 | local root, slot 1 | no | no | persistent native subjective tables |
| `session` | 66 | memory only | no | no | lost at exit |
| `nativeSession` | 67 | memory only | no | no | sockets, env, host config, shutdown, timer |
| `temporary` | 68 | per `Database` | no | no | cleared when the transaction context ends |

### 1.2 Block and transaction execution

| File | Lines | What it does | Depends on |
|---|---|---|---|
| `libraries/psibase/native/include/psibase/SystemContext.hpp`, `src/SystemContext.cpp` | 91 + 156 | `SystemContext` (shared database, wasm cache, execution-memory slots, watchdog manager, sockets, mounts, usage, files, UI events, indexer, `trace`, `returnAborts`) and `SharedState` (a pool of system contexts). | everything below |
| `libraries/psibase/native/include/psibase/BlockContext.hpp`, `src/BlockContext.cpp` | 222 + 1,250 | One block: `start`, `callStartBlock`, `exec` / `pushTransaction` / `replayTransaction` / `execAllInBlock`, `verifyProof`, `writeRevision` (header completion, auth-service update, status row, block log, proof), notification callbacks, run-queue and timer callbacks, block size and event limits. | `Database`, `TransactionContext`, `Prover`, `UiEvents`, `EventIndexer` |
| `libraries/psibase/native/include/psibase/TransactionContext.hpp`, `src/TransactionContext.cpp` | 182 + 827 | One transaction or one non-transaction entry: execution contexts per service, the alternate (subjective) context map, stack budget, resource deltas, subjective data record/replay, the abort protocol, the compile policy (`prepareCode`), billing pause. | `ExecutionContext`, `Watchdog`, `WasmCache` |
| `libraries/psibase/native/include/psibase/ActionContext.hpp` | 16 | Binds a transaction context, an action and its trace; saves and restores the subjective-section depth. | — |
| `libraries/psibase/native/include/psibase/ExecutionContext.hpp` | 326 | `WasmCache` (the node's compile policy), `ExecutionMemory`, `DbMode`, `ExecutionContext`, `TimeoutException`, flag bits `callerSudo` (bit 62) and `isLocal` (bit 63). | `VmEngine.hpp` |
| `libraries/psibase/native/src/ExecutionContextWasmtime.cpp` | 934 | The wasmtime adapter: engines, module cache, artifact key, instantiation, entry points, stack budget, interruption. See 1.4. | psizam wasmtime backend |
| `libraries/psibase/native/src/ExecutionContext.cpp`, `ExecutionContextJit1.cpp`, `ExecutionContextJit2.cpp` | 724 + 5 + 5 | The psizam-engine adapter (JIT1, JIT2, LLVM AOT). **Not ported.** Read it only for behaviour both adapters share (`getCode`, `execCalled`, `onTransferControl`). | — |
| `libraries/psibase/common/include/psibase/serviceEntry.hpp`, `src/serviceEntry.cpp` | 31 + 25 | `transactionServiceNum = "transact"`, `proxyServiceNum = "x-http"`, `ProcessTransactionArgs`, `VerifyArgs`, `makeVerify`. | `block.hpp` |
| `libraries/psibase/common/include/psibase/trace.hpp`, `src/trace.cpp` | 69 + 483 | `ActionTrace`, `ConsoleTrace`, `InnerTrace`, `TransactionTrace`, pretty printing. | `block.hpp` |
| `libraries/psibase/native/include/psibase/saturating.hpp` | 130 | Saturating duration casts used when a service supplies a time limit. | — |

### 1.3 Native functions

`libraries/psibase/native/include/psibase/NativeFunctions.hpp` (81),
`NativeHostFunctions.hpp` (105), `src/NativeFunctions.cpp` (1,374). The list in
`NativeHostFunctions.hpp:27-71` is the single source: every engine registers
exactly these under module `env`, and admission checks imports against the same
table. The wasm signature is derived from the C++ one: an integer is `i32` or
`i64` by size, a `span` is `(ptr: i32, len: i32)`, an `argument_proxy<T*>` is one
`i32`.

Chain host functions (`PSIBASE_NATIVE_HOST_FUNCTIONS`): a module on chain may
import these and nothing else.

| Function | wasm signature | Semantics source |
|---|---|---|
| `getResult(dest, offset) -> u32` | `(i32 i32 i32) -> i32` | `NativeFunctions.cpp:664-670` |
| `getKey(dest) -> u32` | `(i32 i32) -> i32` | `:672-677` |
| `writeConsole(str)` | `(i32 i32)` | `:679-692` |
| `abortMessage(str)` | `(i32 i32)` | `:694-709` |
| `clockTimeGet(id, time*) -> i32` | `(i32 i32) -> i32` | `:711-735` |
| `getRandom(dest)` | `(i32 i32)` | `:737-742` |
| `setMaxCpuTime(ns)` | `(i64)` | `:744-754` |
| `getCurrentAction() -> u32` | `() -> i32` | `:756-759` |
| `call(data, flags) -> u32` | `(i32 i32 i64) -> i32` | `:761-860` |
| `setRetval(data)` | `(i32 i32)` | `:862-866` |
| `kvOpen(db, prefix, mode) -> u32` | `(i32 i32 i32 i32) -> i32` | `:868-932` |
| `kvOpenAt(handle, prefix, mode) -> u32` | `(i32 i32 i32 i32) -> i32` | `:934-945` |
| `kvClose(handle)` | `(i32)` | `:947-950` |
| `exportHandles(data)` | `(i32 i32)` | `:952-965` |
| `importHandles() -> u32` | `() -> i32` | `:967-972` |
| `kvPut(handle, key, value)` | `(i32 i32 i32 i32 i32)` | `:974-1040` |
| `kvRemove(handle, key)` | `(i32 i32 i32)` | `:1042-1076` |
| `kvGet(handle, key) -> u32` | `(i32 i32 i32) -> i32` | `:1078-1090` |
| `kvGreaterEqual(handle, key, matchKeySize) -> u32` | `(i32 i32 i32 i32) -> i32` | `:1092-1109` |
| `kvLessThan(handle, key, matchKeySize) -> u32` | `(i32 i32 i32 i32) -> i32` | `:1111-1128` |
| `kvMax(handle, key) -> u32` | `(i32 i32 i32) -> i32` | `:1130-1142` |
| `checkoutSubjective()` | `()` | `:1152-1155`, `usePsitri.cpp:916-933` |
| `commitSubjective() -> bool` | `() -> i32` | `:1156-1160`, `usePsitri.cpp:935-985` |
| `abortSubjective()` | `()` | `:1161-1164`, `usePsitri.cpp:986-1003` |
| `socketOpen(args) -> i32` | `(i32 i32) -> i32` | `:1166-1195` |
| `socketSend(fd, msg, flags) -> i32` | `(i32 i32 i32 i32) -> i32` | `:1197-1205`, `Socket.cpp` |
| `socketSetFlags(fd, mask, value) -> i32` | `(i32 i32 i32) -> i32` | `:1207-1216`, `Socket.cpp:225-300` |
| `readFile(path) -> u32` | `(i32 i32) -> i32` | `:1280-1313`, `Mount.cpp` |
| `emitEvent(kind, event)` | `(i32 i32 i32)` | `:1218-1229`, `BlockContext.cpp:1162-1187` |

Local host functions (`PSIBASE_LOCAL_HOST_FUNCTIONS`): only a node-local service
may import them. A chain service that imports one is refused exactly as if the
function did not exist.

| Function | wasm signature | Semantics source |
|---|---|---|
| `fileAppend(name, data) -> i32` | `(i32 i32 i32 i32) -> i32` | `:1334-1337`, `FileStore.cpp` |
| `fileCommit(pending, name) -> i32` | `(i32 i32 i32 i32) -> i32` | `:1339-1343` |
| `fileRemove(name, pending) -> i32` | `(i32 i32 i32) -> i32` | `:1345-1348` |
| `fileSize(name, pending) -> u32` | `(i32 i32 i32) -> i32` | `:1350-1360` |
| `fileRead(name, offset, length) -> u32` | `(i32 i32 i64 i32) -> i32` | `:1362-1372` |
| `socketSubscribe(fd, subscription) -> i32` | `(i32 i32 i32 i32) -> i32` | `:1258-1278` |
| `eventsRegion(region) -> u32` | `(i32 i32) -> i32` | `:1244-1248`, `EventIndexer.cpp` |
| `eventsWait(region, consumed) -> u32` | `(i32 i32 i32) -> i32` | `:1250-1256` |

`kvGetTransactionUsage` (`:1146-1150`) exists as a member but is deliberately
not in either list (`NativeHostFunctions.hpp:19-20`); only `psitest` exposes it.

The signatures above are derived by reading the C++ declarations and the
derivation rule; the authoritative table is built at run time
(`PsizamPolicy.cpp:545-585`). Task T07 dumps that table from the C++ build and
compares it with the Rust one.

The exact behaviour of each function is specified in section 2.6.

### 1.4 Wasm VM hosting

| File | Lines | What it does | Depends on |
|---|---|---|---|
| `libraries/psibase/native/include/psibase/VmEngine.hpp`, `src/VmEngine.cpp` | 225 + 885 | The seam between the node and engines (`vm::Cache`, `vm::Memory`, `vm::Context`, `vm::Engine`), engine selection, service debugging switch, and the body of `WasmCache`: the node's rule for when code is compiled (speculative runs, producer deferral, block application, compile threads, abandon, retry memory). | — |
| `libraries/psibase/native/src/ExecutionContextWasmtime.cpp` | 934 | Four wasmtime engines per debugging mode (pooled / unpooled × strict / performance), `WasmCacheImpl` (LRU of compiled modules keyed by `(codeHash, VMOptions, vmVersion)`), artifact key, `ExecutionContextImpl` (code lookup, instantiate, `run`, entry points, backtrace logging, interrupter). | `psizam/wasmtime_backend.hpp`, the shim, `PsizamPolicy.hpp` |
| `libraries/psibase/native/include/psibase/WasmtimeHost.hpp` | 50 | The proposal set (`wasmFeatures`) and `serviceNativeStackBytes = 256 MiB`; the `argument_proxy<T*>` binding. | psizam |
| `libraries/psibase/native/include/psibase/PsizamPolicy.hpp`, `src/PsizamPolicy.cpp` | 469 + 1,021 | **The admission rule**: `vmOptionCeilings`, `NativeVMOptions` (parser switches), `validateNativeWasm` (declaration pass), `admitNativeModule`, `admitNativeWasm` (imports, entry points, stack costs), `nativeBranchLocalPairs`, `nativeFloatProfile`, the host-function tables. | psizam parser. Being reimplemented as `rust/psinode-admission` |
| `libraries/psibase/native/include/psibase/NativeVM.hpp` | 35 | Selects the psizam profile for the psizam adapters. Not ported. | — |
| `libraries/psibase/native/include/psibase/Watchdog.hpp`, `src/Watchdog.cpp` | 123 + 143 | `RunClock` (monotonic wall time), `WatchdogManager` (one thread, 20 ms idle period), `Watchdog` (limit, pause / resume, elapsed, repeated cancel). | `CpuAccounting.hpp` |
| `psizam/wasmtime/shim/src/lib.rs`, `stack_meter.rs` | 1,359 + 73 | The Rust side of the C++ adapter: engine configuration, metered compile, serialize / deserialize, store with limits, dedicated native stack (`psm`), interrupter (epoch), entry-point table, trap classification, backtraces. | the wasmtime fork |
| `psizam/include/psizam/wasmtime_backend.hpp`, `wasmtime_admission.hpp` | 917 + 36 | The C++ wrapper over the shim's C ABI; `validate_and_cost`. | — |

What the C++ node configures, which the Rust node must configure identically
(`ExecutionContextWasmtime.cpp:71-96`, `psizam/wasmtime/shim/src/lib.rs:224-353`):

- Features on: SIMD, relaxed SIMD, bulk memory, sign extension, saturating
  float-to-int, reference types, multi-value, threads (atomics instructions, no
  shared memory), mutable globals, floats, wide arithmetic.
- Features off, each stated explicitly: shared memory, multi-memory, memory64,
  extended const, custom page sizes, function references, GC (collector `Null`),
  exceptions and legacy exceptions, stack switching, shared-everything threads,
  branch hinting, compact imports, tail calls.
- `cranelift_nan_canonicalization(true)`, `relaxed_simd_deterministic(true)`.
- `psizam_stack_meter(true)` always. `psizam_unfused_madd(profile == strict)`.
- `epoch_interruption(true)`. `psizam_memory16(false)`.
- `native_stack = 256 MiB`: the outermost call into wasm on a thread runs on a
  dedicated native stack of that size (`lib.rs:615-693`); nested service calls
  run on the same stack.
- Pool (tuning, not consensus): 256 slots (`PSIBASE_WASMTIME_POOL`), 65,536
  table elements per slot, 4 MiB core instance, fallback to an unpooled engine
  when a module or instance does not fit (`:172-180`, `:642-660`).
- Per instance: `max_memory_bytes = max_pages × 65536`, `max_table_elements`
  from the chain's `VMOptions` (`:638-641`).
- `max_stack_bytes × 16 ≤ 256 MiB` is checked when a context is created
  (`:575-576`); the ceiling 16 MiB in `vmOptionCeilings` follows from it.

Caches, and which remain meaningful with wasmtime only:

| Cache | Where | Keeps meaning? |
|---|---|---|
| In-memory compiled modules, LRU of 128 (`programs/psinode/main.cpp:1619`) keyed by `(codeHash, VMOptions, vmVersion)` | `ExecutionContextWasmtime.cpp:147-506` | Yes. Port as is. |
| Stored artifacts (`module.serialize()`), keyed by `sha256("psibase-wasmtime-artifact-v5", hash, vmOptions, vmVersion, features, fp, backtrace_details, debug_info, build_identity)` | `:213-229`, `NativeAot*.cpp` | Yes, under engine root 2 or `PSIBASE_NATIVE_AOT_CACHE`. The Rust node's artifacts need their own identity string; the two implementations must never load each other's. |
| `RefusedCode` (1,024 keys) | `VmEngine.hpp:36-52` | Yes: it stops a producer deferring forever. |
| Speculative-compile bookkeeping (in flight ≤ 4, bound 5 s, retry memory 10 min) | `ExecutionContext.hpp:95-231`, `VmEngine.cpp` | Yes, for a node that accepts transactions. Not needed for replay. |
| `ExecutionMemory` slots | `ExecutionContextWasmtime.cpp:510-513` | Only as a counter. With wasmtime the memory belongs to the instance; the vector's size is still what bounds the number of running services (an objective limit, 2.7). |
| psizam backend cache with check-out, LLVM AOT queue, `native_aot_identity` | `ExecutionContext.cpp`, `PsizamPolicy.cpp:139-158` | No. Not ported. |

### 1.5 Consensus and fork database

| File | Lines | What it does | Depends on |
|---|---|---|---|
| `libraries/psibase/native/include/psibase/ForkDb.hpp`, `src/ForkDb.cpp` | 2,374 + 23 | `ProducerSet`, `BlockAuthState`, `BlockHeaderState`, `LightHeaderState`, `SnapshotLoader`, `SnapshotSender`, `BuildStateChecksum`, and `ForkDb`: block and state maps, `byOrderIndex`, `byBlocknumIndex`, fork switch, block execution, commit, gc, block production, state signatures, startup from the database. | `BlockContext`, `Prover`, `KvMerkle`, `headerValidation.hpp` |
| `libraries/net/include/psibase/blocknet.hpp` | 1,428 | Block production loop and block distribution, the per-connection sync state machine, snapshot transfer, the producer multicast socket, the message types 32, 34, 42–45, 64. | `ForkDb` |
| `libraries/net/include/psibase/cft.hpp` | 627 | Raft-like CFT: `ConfirmMessage`, `RequestVoteRequest`, `RequestVoteResponse`, election timer, match index, joint majorities. | `blocknet`, `random_timer`, `auto_timeout` |
| `libraries/net/include/psibase/bft.hpp` | 1,672 | BFT: `PrepareMessage`, `CommitMessage`, `ViewChangeMessage`, `RequestViewMessage`, `BlockConfirm`, view tracking, `set_root`, irreversibility proof in `auxConsensusData`. | `blocknet` |
| `libraries/psibase/common/include/psibase/KvMerkle.hpp`, `src/KvMerkle.cpp` | 73 + 194 | The Merkle root of a key-value database. | `crypto.hpp` |
| `libraries/psibase/common/include/psibase/crypto.hpp`, `src/crypto.cpp` | 78 + 102 | `sha256`, `hmacSha256`, the append-only `Merkle`. | OpenSSL SHA-256 |
| `libraries/psibase/common/include/psibase/SnapshotHeader.hpp` | 60 | `SnapshotHeader`, `StateChecksum`, `StateSignature`, `StateSignatureInfo`, `SnapshotFooter`. | — |

`psinode` composes these as
`node<peer_manager, shortest_path_routing, bft(cft(blocknet)), ForkDb>` with
`boost::asio::system_timer` (`programs/psinode/psinode.hpp:12-34`). One object
handles both algorithms; which is active is decided per block by
`ProducerSet::algorithm`.

### 1.6 Networking

| File | Lines | What it does | Depends on |
|---|---|---|---|
| `libraries/net/include/psibase/peer_manager.hpp` | 182 | `connection_base` (async read / write / close, close codes), `peer_manager`: peer ids, the receive loop, `disconnect`. | asio |
| `libraries/net/include/psibase/routing_base.hpp` | 221 | `InitMessage`, the type-byte dispatch, signature verification of `SignedMessage<T>`, decode errors. | `message_serializer.hpp` |
| `libraries/net/include/psibase/message_serializer.hpp`, `SignedMessage.hpp` | 55 + 36 | `[type byte][PSSZ]` framing; signing; `SignedMessage<T>{data: nested T, signature}`. | PSIO |
| `libraries/net/include/psibase/shortest_path_routing.hpp` | 728 | Babel-style (RFC 8966) routing to producers: `RoutingEnvelope`, `RouteUpdateMessage`, `RouteSeqnoRequest`, `RequestRoutesMessage`; deferred delivery until the peer has a block. | `routing_base` |
| `libraries/net/include/psibase/direct_routing.hpp` | 124 | All-producers-are-peers routing with `ProducerMessage` (type 2). Tests only; `psinode` does not use it. | — |
| `libraries/net/include/psibase/node.hpp`, `net_base.hpp` | 29 + 10 | CRTP composition; `peer_id = int`, `producer_id = AccountNumber`. | — |
| `libraries/net/include/psibase/random_timer.hpp`, `auto_timeout.hpp` | 71 + 50 | Election timer with uniform random duration; adaptive timeout. | — |
| `libraries/net/include/psibase/mock_routing.hpp`, `mock_timer.hpp`, `libraries/net/test/*` | 212 + 115 + ~2,900 | Test doubles and the consensus tests (6.5). | — |
| `libraries/net/architecture.txt` | 235 | Design notes. Partly stale; the code is authoritative. | — |

### 1.7 Provers and signing

| File | Lines | What it does | Depends on |
|---|---|---|---|
| `libraries/psibase/native/include/psibase/Prover.hpp`, `src/Prover.cpp` | 53 + 91 | `Prover` interface; `CompoundProver` (first non-empty), `FixedProver` (a signature already made), `CheckedProver` (throws if no key, unless `claim.service == 0`). | — |
| `libraries/psibase/native/include/psibase/VerifyProver.hpp`, `src/VerifyProver.cpp` | 20 + 18 | "Proves" by verifying: runs the claim's verify service in `DbMode::verify()` over `sha256(data)`; a null claim is accepted without running anything. | `TransactionContext` |
| `libraries/psibase/native/include/psibase/OpenSSLProver.hpp`, `openssl.hpp`, `src/OpenSSLProver.cpp` | 35 + 58 + 303 | ECDSA P-256 / secp256k1 signing with OpenSSL: DER private key or WIF in, compact `r ‖ s` out, normalized to low S; SPKI DER public key as the claim. | OpenSSL 3 |
| `libraries/psibase/native/include/psibase/PKCS11Prover.hpp`, `pkcs11.hpp`, `src/PKCS11Prover.cpp`, `src/pkcs11.cpp` | 43 + 843 + 426 + 1,289 | A PKCS #11 binding (module loading, sessions, URIs per RFC 7512) and a prover over it. | a PKCS #11 module |
| `libraries/psibase/native/include/psibase/Secrets.hpp`, `src/Secrets.cpp` | 23 + 356 | Passphrase-encrypted store under `<db>/secrets` (token PINs). | OpenSSL |
| `libraries/psibase/common/include/psibase/verifier.hpp` | 200 | Which verify service handles which key type (`verify-k1`, `verify-r1`, `verify-br1`), the strict SPKI recognizer, `isLowS`. | — |
| `libraries/psibase/common/include/psibase/wif.hpp`, `pem.hpp`, `jwt.hpp`, `base64.hpp` (+ `src`) | 90 + 29 + 35 + 20 (+ 603) | Key and token text forms. | — |

Signature *verification* is never native: it is the verify service's wasm. The
node only chooses the state the service runs against (2.5).

### 1.8 HTTP server

| File | Lines | What it does |
|---|---|---|
| `libraries/psibase_http/include/psibase/http.hpp`, `http_types.hpp` | 194 + 17 | `http_config` (listen specs, limits, callbacks into the node), `http_status`, `server_service`, `HttpConnector`. |
| `libraries/psibase_http/http.cpp` | 574 | Listeners (TCP, TLS, unix socket), thread pool (`num_threads = 4`), reload of listeners on config change, shutdown. |
| `libraries/psibase_http/http_session_base.{hpp,cpp}`, `http_session.hpp`, `tcp_/tls_/unix_http_session.{hpp,cpp}` | 139 + 338 + 132 + ~230 | One HTTP/1.1 connection: parser with `body_limit = max_request_size` (20 MiB), idle timeout, keep-alive, pause while a service holds the socket, WebSocket upgrade. |
| `libraries/psibase_http/handle_request.cpp` | 1,178 | Request handling: target parsing, the native endpoints, the `x-http::serve` path, `HttpSocket` (the reply socket a service answers on), usage metering, CORS for sibling subdomains. |
| `libraries/psibase_http/websocket.{hpp,cpp}`, `websocket_log_session.*` | 865 + 121 + ~155 | `WebSocket` (a `Socket`, a `net::connection_base` and a `UiEventSink` at once), write queue, P2P takeover, event delivery, close; the log stream. |
| `libraries/psibase_http/send_request.{hpp,cpp}` | 20 + 509 | Outgoing HTTP and WebSocket client used by `socketOpen`. |
| `libraries/psibase_http/close.{hpp,cpp}`, `range_file_body.hpp`, `server_state.hpp` | 13 + 58 + 114 + 33 | `x-http::close` callback; `sendFile` bodies; shared server state. |

Served natively (`handle_request.cpp:733-870`), all under `/native/admin/`.
They are not matched before wasm runs: every request goes to `x-http::serve`
first, and only if the service finishes without replying and the target starts
with `/native/` does the node handle it itself (`HttpSocket::autoReply`,
`handle_request.cpp:370-376`). **[inferred]** That is how `x-admin` decides who
may reach them.

| Target | Method | Body |
|---|---|---|
| `/native/admin/push_boot` | POST `application/octet-stream` | PSSZ `vector<SignedTransaction>`; answers a `TransactionTrace` |
| `/native/admin/status` | GET | JSON list of state names (`http.hpp:58-82`) |
| `/native/admin/perf` | GET | JSON `Perf` |
| `/native/admin/metrics` | GET | OpenMetrics text |
| `/native/admin/log` | WebSocket | log stream |
| `/native/admin/keys` | GET / POST `application/json` | list claims / create or import a key |
| `/native/admin/keys/devices` | GET | PKCS #11 tokens |
| `/native/admin/keys/unlock`, `/keys/lock` | POST `application/json` | token login / logout |

Everything else goes to wasm: the request becomes
`Action{sender: 0, service: "x-http", rawData: pssz((socketId, HttpRequest))}`
and is run through the `serve` export in `DbMode::rpc()` on the head state
(`handle_request.cpp:1003-1165`). The service replies with `socketSend` on that
socket, possibly later; if it returns without replying or releasing the socket,
the node answers 500. Routing by `Host`, static sites, GraphQL, transaction
submission, peer management, login and all of `/admin` are services
(`x-http`, `x-admin`, `x-peers`, `x-packages`, `r-transact`, …), which the Rust
node runs unchanged.

### 1.9 Run queue, sockets, timers, subjective transactions

| File | Lines | What it does |
|---|---|---|
| `libraries/psibase/native/include/psibase/Socket.hpp`, `src/Socket.cpp` | 178 + 648 | `Socket`, `AutoCloseSocket`, `Sockets` (fd table, `SocketRow` maintenance in `nativeSession`), flags (`notifyClose = 1`, `autoClose = 2`, `recv = 4`), close and receive locks, `SocketChange` applied at subjective commit, `enableP2P`. |
| `libraries/psibase/native/include/psibase/RunQueue.hpp`, `src/RunQueue.cpp` | 39 + 267 | Executes `RunRow`s (table 15) and the `TimerRow` (table 19) on `WasmThreadPool` threads: lowest id first, the action then its continuation, proof timeout for `verify` runs. |
| `libraries/psibase/native/include/psibase/LogSocket.hpp`, `src/LogSocket.cpp` | 9 + 35 | Socket fd 1: a service writes `LogMessage` rows to the node's log. |
| Subjective sections | in `usePsitri.cpp:571-1053` | `checkoutSubjective` / `commitSubjective` / `abortSubjective`, nesting limit 8, the write lock, `checkoutEmptySubjective` for speculative runs, `saveSubjective` / `restoreSubjective` per action. |
| `libraries/psibase/native/include/psibase/Mount.hpp`, `src/Mount.cpp` | 54 + 322 | `--mount hostpath[:mountpath]`; safe path resolution for `readFile`. |
| `libraries/psibase/native/include/psibase/FileStore.hpp`, `src/FileStore.cpp` | 61 + 165 | Per-service plain files under `<db>/state/files` for the `file*` host functions. **[inferred]** from `SystemContext.cpp:38`: the path is `db.directory() / "files"`, and `directory()` is the `state` subdirectory. |
| `libraries/psibase/native/include/psibase/UiEvents.hpp`, `src/UiEvents.cpp`, common `UiEvent.hpp` | 839 + 1,817 + 311 | The event ring, per-block buffers, subscriptions, delivery to WebSockets, lag budget. |
| `libraries/psibase/native/include/psibase/EventIndexer.hpp`, `src/EventIndexer.cpp` | 172 + 325 | A second thread that runs the `events` service over a block's history events and hands back a `writeOnly` tree (`adoptRoot`). |
| `libraries/psibase/native/include/psibase/UsageMeter.hpp`, `src/UsageMeter.cpp`, common `usage.hpp`, `src/usage.cpp` | 317 + 511 + 241 + 324 | Node-local usage records per identity (account, address, peer, host, visitor), windows, retention, flush. |

### 1.10 Logging and configuration

| File | Lines | What it does |
|---|---|---|
| `libraries/psibase/native/include/psibase/log.hpp`, `LogQueue.hpp`, `src/log.cpp` | 117 + 75 + 3,195 | Boost.Log based: channels (`chain`, `block`, `consensus`, `p2p`, `http`, `transaction`), attributes (`TimeStamp`, `Severity`, `Host`, `PeerId`, `BlockId`, `BlockHeader`, `TransactionId`, `Trace`, `RemoteEndpoint`, request fields), a filter language, a format language (`{Attr}`, `{?: …}`, `{Indent:4:…}`), sinks (console, file with rotation, local socket, pipe), JSON output, live reconfiguration. **[not determined]** in detail: I read the header and the configuration surface, not the 3,195-line implementation. |
| `libraries/psibase/native/include/psibase/ConfigFile.hpp`, `src/ConfigFile.cpp` | 79 + 617 | The INI-like config file: parse, edit in place preserving comments, write. |
| `libraries/psibase/native/include/psibase/prefix.hpp`, `src/prefix.cpp` | 8 + 34 | The install prefix, from the executable's path. |

### 1.11 Programs

**`programs/psinode`** — `main.cpp` (2,830), `init.cpp` (227), `precompile.cpp`
(83), `psinode.hpp` (34), `config.in` (19).

- Command line: `psinode <database> [options]`. The complete option list is in
  `main.cpp:2440-2640` and printed by `psinode --help`. Groups: block production
  (`--producer`, `--key` as a `ClaimKey` JSON object or a secp256k1 WIF,
  `--pkcs11-module`, `--passphrase-file`, `--proof-timeout-ms`), listening
  (`--listen` port, `host:port`, `https://…` or a unix-socket path), TLS
  (`--tls-cert`, `--tls-key`, `--tls-trustfile`), storage (`--database-sync
  none|flush|full`, `--database-max-size`, `--database-min-free-space`,
  `--database-cache-policy disabled`, `--database-template`), services
  (`--mount`, `--service-threads`, `--http-timeout`), events
  (`--max-websockets`, `--socket-lag-budget`, `--ui-events`), traces
  (`--transaction-traces`), usage (`--usage-*`), engine (`--vm-engine`,
  `--debug-services`), logging (`logger.*` in the config file).
- Config file: `<database>/config`, created from
  `share/psibase/config.in` on first start (`main.cpp:1702-1713`). Every option
  is a key; unknown keys (`p2p`, `host`, `peer`, …) are collected and passed to
  services as the JSON document in `HostConfigRow.config` (`main.cpp:1319-1340`,
  `:1530-1538`). Services may write `HostConfigRow`; the node validates it,
  applies it and rewrites the file (`:1974-2033`).
- Environment variables: `PSIBASE_VM_ENGINE`, `PSIBASE_DEBUG_SERVICES`,
  `PSIBASE_WASMTIME_POOL`, `PSIBASE_NATIVE_AOT_CACHE`,
  `PSIBASE_NATIVE_AOT_CACHE_MB`, `PSIBASE_NATIVE_AOT_CACHE_CLEAR`,
  `PSIBASE_NATIVE_AOT_CACHE_ONLY`, `PSIBASE_SPECULATIVE_COMPILE_MS`,
  `PSIBASE_SPECULATIVE_COMPILE_RETRY_MS`, `PSIBASE_CALL_PROFILE`; and the
  process environment is copied into `EnvRow`s (`main.cpp:284-302`).
- Directory layout: `<database>/config`, `<database>/secrets`,
  `<database>/state/` (the psitri store, `usePsitri.cpp:185-196`). The node
  refuses a directory containing `db`, `psibase-storage-format`, `roots` or
  `segs` at the top level (a previous layout).
- Startup order (`main.cpp:1588-2397`): register host functions → open database
  → wasm cache → `SharedState` → event indexer and hub → usage meter → secrets →
  mounts → log socket (fd 1) → write `EnvRow`s and `HostConfigRow` →
  `initialize_database` (install the local packages of the template into
  `nativeSubjective`, `init.cpp`) → PKCS #11 → run queue → node (`ForkDb`
  constructor reloads `[irreversible, head]`) → `set_producer_id`,
  `load_producers` → callbacks → HTTP service → run `x-http::startSession` once
  → start HTTP threads → service threads → `chainContext.run()` (one thread
  runs the chain, consensus and all p2p handlers).
- Shutdown and restart: a service writes `PendingShutdownRow` (table 18); JSON
  args `restart`, `soft`, `deadline` (`main.cpp:400-406`, `:2035-2079`).
- `precompile.cpp`: a build-time tool that compiles service wasms into an
  artifact cache.

**`programs/psitest`** — `main.cpp` (2,466), `psibase.py` (154),
`psitest-gdb.py`, four `.wat` tests. A test VM: it runs a *test module* (wasm,
WASI preview 1) on its own wasmtime engine and gives it host functions to
create chains, start and finish blocks, push transactions, run actions, make
HTTP requests against the chain's services and read any database
(`main.cpp:2033-2086`). Services called by the chain run on the node's service
engine exactly as in `psinode`. Options: `-v`, `--log-filter`, `-s/--subst
service.wasm debug.wasm`, `--timing`. Environment: `PSITEST_TRACE`,
`PSITEST_RETURN_ABORTS`.

Tester imports, module `psibase` unless noted: `abortMessage`, `getResult`,
`getKey`, `kvGet`, `kvGreaterEqual`, `kvLessThan`, `kvMax`, `kvPut`, `kvRemove`
(these take a chain handle and a `DbId`, not a `KvHandle`),
`kvGetTransactionUsage`, `createChain`, `openChain`, `cloneChain`, `getFork`,
`destroyChain`, `startBlock`, `finishBlock`, `takeEvents`, `checkoutSubjective`,
`commitSubjective`, `abortSubjective`, `commitState`, `runAction`,
`pushTransaction`, `httpRequest`, `socketRecv`; `env.testerExecute`; and
`wasi_snapshot_preview1`: `args_get`, `args_sizes_get`, `clock_time_get`,
`environ_get`, `environ_sizes_get`, `fd_close`, `fd_fdstat_get`,
`fd_fdstat_set_flags`, `fd_filestat_get`, `fd_prestat_dir_name`,
`fd_prestat_get`, `fd_read`, `fd_readdir`, `fd_seek`, `fd_tell`, `fd_write`,
`path_filestat_get`, `path_open`, `proc_exit`, `random_get`, `sched_yield`.

**`programs/snapshot`** — `create-snapshot.cpp` (406), `load-snapshot.cpp`
(602), `LightValidator.hpp` (315), `cli.hpp` (199). These are **wasm programs
run by `psitest`**, not native programs (`programs/snapshot/CMakeLists.txt`:
they link `psitestlib` and install to `share/psibase/wasm`). `psibase
create-snapshot` and `psibase load-snapshot` run them
(`doc/src/run-infrastructure/cli/psibase-create-snapshot.md`). They open the
node's database directory through the tester's `openChain`. So the snapshot
*file* format is defined by wasm code that the Rust `psitest` will run
unchanged; what must be ported is `openChain` and the tester's database
functions. `LightValidator.hpp` is **[inferred, from its name and where it is
used]** a wasm-side re-implementation of the header validation in
`ForkDb.hpp:539-634`.

---

## 2. What must be identical, and what may differ

Everything in 2.1 to 2.11 is a rule every node must apply the same way. Each
item names where it is defined. "Identical" means byte-identical output for
data and the same accept / reject decision for checks.

### 2.1 Serialization

- All objective structures are PSSZ (`psio/docs/pssz-spec.md`); keys are the PSIO
  `key` format (`psio/docs/key-spec.md`). The pinned PSIO commit is `88cc0252`
  (`cmake/PsibaseDependencies.cmake:23-24`). The Rust node must use the Rust
  `psio` crate from the same commit as the C++ nodes it runs beside.
- Three levels of checking appear in native code and they are not
  interchangeable: `psio::validate_strict<T>(psio::pssz{}, bytes)` (canonical
  form required), `psio::validate_pssz<T>(bytes)` (well-formed) and
  `psio::trusted{…}` / a bare view (no check). Which one each call site uses
  decides whether a transaction succeeds. Section 2.6 names the level for every
  native function, and 2.8 for every table.
- `psio::shared_pssz<T>` / `psio::nested<T>` fields (`SignedTransaction::
  transaction`, `BlockMessage::block`, `SignedMessage::data`,
  `ProcessTransactionArgs::transaction`) are a byte list holding the PSSZ of
  `T`. **Hashes and signatures are taken over those bytes as carried, never over
  a re-encoding.** A Rust type that decodes and re-encodes will break ids if the
  sender's encoding was not the one the Rust encoder would produce.
- `AccountNumber` and `MethodNumber` are 8-byte little-endian `u64` in PSSZ and
  8-byte big-endian in a key
  (`libraries/psibase/common/include/psibase/AccountNumber.hpp:24-27`). Their
  text forms (name compression) are in `AccountNumber.hpp`, `MethodNumber.hpp`,
  `name.hpp`, `NameEncoder.hpp`; the Rust equivalents exist (section 3).
- Time: `TimePointUSec` is `i64` microseconds since the Unix epoch;
  `TimePointSec` is `i64` seconds (`common/include/psibase/time.hpp:13-16`).
  `Tapos::expiration` is a `TimePointSec`; `BlockHeader::time` is a
  `TimePointUSec`.
- `DbId` is a `u32` in PSSZ and in a key; its JSON is its name
  (`common/include/psibase/db.hpp:98-115`).

### 2.2 Block and header

Definitions: `libraries/psibase/common/include/psibase/block.hpp`.

| Type | Lines | Fields, in order |
|---|---|---|
| `Action` | 32-43 | `sender`, `service`, `method`, `rawData` |
| `GenesisService` | 45-53 | `service`, `flags: u64`, `vmType: u8`, `vmVersion: u8`, `code` |
| `GenesisActionData` | 58-63 | `memo` (UTF-8), `services` |
| `Claim` | 65-71 | `service`, `rawData` |
| `Tapos` | 102-118 | `expiration: TimePointSec`, `refBlockSuffix: u32`, `flags: u16`, `refBlockIndex: u8`; `definitionWillNotChange` |
| `Transaction` | 120-126 | `tapos`, `actions`, `claims` |
| `SignedTransaction` | 131-140 | `transaction: nested<Transaction>`, `proofs: vector<bytes>`, `subjectiveData: optional<vector<bytes>>` |
| `BlockHeaderAuthAccount` | 144-153 | `codeNum`, `codeHash`, `vmType`, `vmVersion` |
| `VMOptions` | 171-275 | 28 `u32` members, in the order of the `PSIO_REFLECT` at 244-272; extensible record |
| `BlockHeaderWasmConfig` | 283-289 | `numExecutionMemories: u32`, `vmOptions` |
| `Producer` | 291-298 | `name`, `auth: Claim` |
| `CftConsensus`, `BftConsensus` | 300-312 | `producers` |
| `ConsensusData` | 314 | variant, index 0 = CFT, 1 = BFT |
| `Consensus` | 316-323 | `data`, `services`, `wasmConfig` |
| `BlockHeaderCode` | 325-332 | `vmType`, `vmVersion`, `code` |
| `PendingConsensus` | 334-339 | `consensus`, `blockNum` |
| `JointConsensus` | 342-347 | `current`, `next: optional` |
| `BlockHeader` | 354-398 | `previous`, `blockNum: u32`, `time`, `producer`, `term: u32`, `commitNum: u32`, `consensusState`, `trxMerkleRoot`, `eventMerkleRoot`, `newConsensus: optional<Consensus>`, `authCode: optional<vector<BlockHeaderCode>>` |
| `TransactionInfo` | 400-414 | `transactionId`, `signatureHash`, `subjectiveDataHash` |
| `Block` | 417-422 | `header`, `transactions` |
| `SignedBlock` | 425-432 | `block`, `signature: bytes`, `auxConsensusData: optional<bytes>` |
| `BlockInfo` | 434-453 | `header`, `blockId` |

Hashing rules:

1. **Block id** (`block.hpp:442-448`, `common/src/block.cpp:5-9`):
   `id = sha256(pssz(header with authCode removed))`, then bytes 0..3 of `id`
   are overwritten with `blockNum` big-endian. So the block number is readable
   from the id (`getBlockNum`, `ForkDb.hpp:26-36`) and ids sort by height.
   The C++ loops assume a little-endian host (section 7, R9).
2. **Transaction id**: `sha256` of the bytes of `SignedTransaction::transaction`
   as carried (`block.hpp:403`, `BlockContext.cpp:1032`).
3. **Transaction Merkle root** (`BlockContext.cpp:666-674`): the `Merkle`
   (`common/include/psibase/crypto.hpp:38-76`, `src/crypto.cpp:66-101`) over
   `TransactionInfo{trx}` for each transaction in order. A leaf is
   `sha256(0x00 ‖ pssz(value))`; an inner node is `sha256(0x01 ‖ lhs ‖ rhs)`;
   the empty tree is 32 zero bytes; the tree has minimum depth with left
   subtrees filled first (`push_impl` combines while the low bits of the count
   are 1; `root` folds the stack right to left).
   `signatureHash = sha256(pssz(proofs))`,
   `subjectiveDataHash = sha256(pssz(*subjectiveData))`; a transaction without
   `subjectiveData` in a block is an error ("Missing subjective data").
4. **`consensusState`** = `sha256(pssz(JointConsensus))` of the status row's
   `consensus` after this block's updates (`BlockContext.cpp:852`).
5. **`eventMerkleRoot`** is copied from `StatusRow.current.eventMerkleRoot` at
   the end of the block (`:854`). It starts as zero (the header is rebuilt at
   `start`) and only changes if a privileged service rewrites the status row.
6. **Block signature preimage** (`block.hpp:455-469`): 36 bytes,
   `00 ce a8 'B' ‖ blockId`. **State signature preimage**
   (`SnapshotHeader.hpp:39-52`): `00 ce a8 'C' ‖ sha256(pssz(StateChecksum))`.
   Message type byte 0 is reserved so that these never collide with a signed
   network message, whose preimage starts with its type byte (4.3).

### 2.3 How a block is built and checked

The same code builds and validates; a validating node recomputes the header and
compares ids. Source: `BlockContext.cpp`.

`BlockContext::start(time, producer, term, irreversible)` (`:58-153`):

1. Read `StatusRow`; absent means a default row.
2. If there is a head: `previous = head.blockId`, `blockNum = head.blockNum + 1`,
   and `time` must be strictly greater than the head's ("block is in the past");
   with no time given it is head time + 1 s. With no head: genesis,
   `blockNum = 2`, `needGenesisAction = true`.
3. If `consensus.next` exists and `next.blockNum <= head.header.commitNum`:
   promote `next` to `current`, clear `next`, clear `prevAuthServices`.
4. `commitNum`: if `singleProducer(status, producer)` (`:39-55`: exactly one
   current producer and no `next`, or zero producers) then `blockNum - 1`, else
   the `irreversible` argument.
5. With no head, `consensus.next = {Consensus{}, blockNum}`.
6. `status.current = header`; write the status row.
7. Read `ConfigRow` (default if absent): `maxBlockSize`, `maxUiEvents`,
   `maxHistoryEvents` take effect from the block *after* the one that changes
   them.

`BlockContext::start(Block&&)` (`:155-169`) for a received block calls the above
with the block's `time`, `producer`, `term`, `commitNum`, then requires
`previous` and `blockNum` to match, sums `blockBytes` and applies
`checkBlockSize`.

`callStartBlock` (`:171-194`): for every block except number 2, the first
transaction is synthesized by the producer and stored in the block like any
other: no claims, no proofs, one action `transact::startBlock` with
`sender = 0`, `rawData = pssz(())`, and
`tapos.expiration = ceil_to_seconds(header.time + 1 s)`. A failure aborts the
block. On replay this transaction is simply the first in the block's list.

`exec` (`:1025-1096`) for each transaction: refuse `do_not_broadcast` when
committing; open a nested write session when undo is enabled; run
`TransactionContext::execTransaction` in `DbMode::transaction()`; on replay
require that all `subjectiveData` entries were consumed ("transaction has
unread subjective data"); commit; then the subjective `onTransaction` callback.

`execTransaction` (`TransactionContext.cpp:219-258`): read `ConfigRow` and the
`WasmConfigRow` of table 5 (defaults if absent); `remainingStack =
max_stack_bytes`; then either the genesis action (block 2, first transaction:
exactly one action, `rawData` is a strictly valid `GenesisActionData`; for each
service: account must be non-zero and new, write `CodeRow{codeNum, flags}`,
record verify services, admit the code if `vmType == 0`, `setCode`) or
`transact::processTransaction` via the `processTransaction` export with
`Action{sender: 0, service: "transact", method: 0, rawData:
pssz(ProcessTransactionArgs{transaction})}`.

`writeRevision` (`:788-896`), in this order:

1. `updateAuthServices` (`:677-786`): compute the list of verify services
   (accounts with `CodeRow::isVerify`) from the previous list and
   `modifiedAuthAccounts`, in `AccountNumber` order, dropping any whose code row
   is gone; compare with the previous list and the proof `WasmConfigRow`
   (table 6). If either changed: set `header.authCode` to the code not already
   known, and create or update `consensus.next` with `blockNum` = this block.
   `modifiedAuthAccounts` and `removedCode` are supersets (not rolled back when
   a transaction fails); the algorithm is written to give the same result
   either way and must be ported as written.
2. If `consensus.next.blockNum == current.blockNum`: if the new producer list is
   empty, substitute `[{header.producer, Claim{}}]`; set `header.newConsensus`.
3. If `singleProducer` now: require `commitNum == blockNum - 1` ("Forbidden
   consensus update") and set `commitNum = blockNum`.
4. If `next` exists and `next.blockNum <= commitNum`: write a
   `ConsensusChangeRow{start, commit, end}` (subjective).
5. Maintain `prevAuthServices` (`:834-850`).
6. `consensusState`, `trxMerkleRoot`, `eventMerkleRoot` as in 2.2.
7. `status.head = BlockInfo(header)` with `authCode` removed from the stored
   copy; at genesis `chainId = head.blockId`.
8. Set `status.current.previous / blockNum / time` to describe the next block
   (head id, +1, head time + 1 s).
9. Write the status row; write `blockLog[blockNum] = Block` and
   `blockProof[blockNum] = signature`.
10. `callOnBlock` (subjective).
11. Write the revision under the block id.

A validating node (`ForkDb::execute_block`, `ForkDb.hpp:1191-1252`) does:
verify the block signature against the *previous* block's auth state; `start`;
verify every transaction's proofs against the state at the start of the block;
`execAllInBlock`; `writeRevision` with the received signature; and finally
**`check(id == state->blockId(), "blockId does not match")`**. That comparison
is the whole of state validation per block: the header carries no state root,
so a divergence in `service` state that does not reach the header is only
caught by the periodic signed `StateChecksum` (2.10). The Rust port needs its
own per-block state comparison in tests (section 5).

Block size (`BlockContext.cpp:959-982`): a transaction counts
`transaction.size() + Σ proofs[i].size()`; a received block must satisfy
`isGenesisBlock || transactions.size() <= 1 || total <= maxBlockSize`.

### 2.4 Transaction execution rules that decide success

- **Modes** (`ExecutionContext.hpp:266-295`):
  `transaction = {subjective: false, sync: true, sockets: true, verifyOnly:
  false}`, `speculative = {false, true, false, false}`, `verify = {false, false,
  false, true}`, `callback = {true, true, true, false}`, `rpc = {true, false,
  true, false}`.
- **Which code runs for an account** (`ExecutionContextWasmtime.cpp:612-631`):
  in a subjective mode, first `CodeRow` in `nativeSubjective`; if present with a
  non-zero hash, flags are masked to `isPrivileged | isReplacement` and
  `isLocal` is added. Otherwise `CodeRow` in `native` ("unknown service account:
  X", "service account has no code"), flags masked to `isPrivileged | isVerify`.
  Then: the `CodeByHashRow` key must exist ("service code record is missing");
  `vmType == 0`; `vmVersion` 0 or 1; in verify mode the service must have
  `isVerify` and all other flags are dropped (`:540-576`).
- **One instance per service per transaction.** The first call instantiates,
  runs the module's start function (held back so that it runs under the stack
  budget), then the `start(i64 service)` export, then the entry point. Later
  calls in the same transaction re-enter the same instance; globals and memory
  persist across them (`:636-671`).
- **Entry points** (`PsizamPolicy.hpp:378-401`): `start: (i64)`, `called: (i64
  service, i64 sender)`, `serve: ()`, `processTransaction: ()`; `start` and
  `called` are required at admission.
- **Number of running services**: creating a context requires
  `executionContexts.size() < numExecutionMemories` ("exceeded maximum number of
  running services"); the combined count of normal and alternate contexts must
  also be below it, except that on replay outside alternate mode the alternate
  contexts are discarded to make room (`TransactionContext.cpp:614-666`).
- **Stack** (2.7).
- **Subjective calls inside a transaction** (`TransactionContext.cpp:479-543`):
  `call` with `flags = runModeRpc (1)` or `runModeCallback (2)` is only allowed
  in `transaction` mode. On the producer the callee runs in an alternate context
  map with `isSubjective = true` (and `isSync` only for callback), and its
  return value is appended to the transaction's `subjectiveData`. On replay the
  callee is **not** run for `runModeRpc`; for `runModeCallback` it is run and
  any failure is swallowed (the alternate contexts are cleared); in both cases
  the return value is the next recorded `subjectiveData` entry ("missing
  subjective data" if there is none). Exported handles are cleared before and
  imported handles after.
- **Abort protocol** (`NativeFunctions.cpp:694-709`, `:791-860`,
  `TransactionContext.cpp:209-214`): with `returnAborts` off (the default,
  `SystemContext.hpp:46`) an abort unwinds to the top. With it on, `call`
  returns `-(len(error)) - 1` to the caller, which may read the error and abort
  again but can do nothing that lasts: `call`, `kvPut`, `kvRemove`, `emitEvent`
  all fail once `aborting` is set, and the transaction fails when the root
  returns. Either way the transaction fails, so the setting cannot change
  objective state; it changes traces.
- **Events** (`BlockContext.cpp:1162-1187`): `emitEvent` increments a per-kind
  counter and fails with "transaction exceeds the events a block may emit" when
  `eventCount[kind] >= maxEvents[kind]`. The counters are per block, rolled
  back when a transaction fails (`TransactionContext.cpp:198-207`), and must be
  kept whether or not the node keeps the events.
- **Notifications are subjective.** `callOnBlock`, `callOnTransaction`,
  `callNextTransaction`, `callPreverify` run local or chain services in
  `callback` mode with errors ignored; nothing they write to objective
  databases survives (a `callback` context cannot write `native` or `service`,
  2.6 `kvOpen`). They still must run on a node that serves HTTP, because
  services depend on them.

### 2.5 Signature and claim verification

- A proof is verified by running the claim's service
  (`TransactionContext.cpp:355-400`): `Action{sender: 0, service:
  claim.service, method: "verifySys", rawData: pssz(VerifyArgs{transactionHash,
  claim, proof})}` through `called`, in `DbMode::verify()`, with the
  `WasmConfigRow` of table 6 (`proofWasmConfigTable`). It succeeds if the
  service returns without aborting. `proofs.size()` must equal
  `claims.size()`.
- **Against which state**: transaction proofs run against the state at the
  *start* of the block (`ForkDb.hpp:1169-1189`: a read-only `BlockContext` on
  `prev->revision`, started at the block's time). A proof that calls a
  subjective service is rejected ("proof called a subjective service",
  `BlockContext.cpp:929-930`). In verify mode `kvOpen` of `native` / `service`
  is refused ("database access disabled during proof verification").
- **Block signatures** (`ForkDb.hpp:1156-1167`, `VerifyProver.cpp:7-18`): the
  claim is the producer's `Claim` from the previous block's header state
  (`getNextProducerClaim`, `ForkDb.hpp:446-472`); "Invalid producer for block"
  if there is none. A claim with `service == 0` verifies trivially. Otherwise
  the verify service runs with `transactionHash = sha256(preimage)` against the
  **auth revision**: a small database holding only the `CodeRow`s (with flag
  `isVerify`), `CodeByHashRow`s and proof `WasmConfigRow` of the verify services
  named in the header chain (`BlockAuthState`, `ForkDb.hpp:190-271`;
  `headerValidation.hpp`). It is advanced only by `newConsensus` / `authCode` in
  headers, so a light client can maintain it. `authCode` must be present
  exactly when the services or the wasm config changed ("code must be provided
  when changing auth services", "authCode unexpected"), must only contain code
  for the new services ("Wrong code") and must contain every added one
  ("Missing required code").
- **Verify tokens** (`BlockContext.cpp:293-321`, `:898-945`,
  `ForkDb.hpp:1169-1189`): before verifying a block's transaction proofs the
  node asks a *subjective* callback (`preverifyTransaction`) for tokens. A token
  equal to `sha256(pssz(VerifyTokenData{true, RunMode::verify, action,
  sha256(pssz(services))}))` skips the verification. The token is only as
  trustworthy as the local service that returns it; this is a place where
  subjective code gates an objective check (section 7, R8).
- **Key and signature formats** are the verify services' business, but the
  node's own signer must produce what they accept: claim `rawData` is the DER
  SubjectPublicKeyInfo in the exact form `verifier.hpp:91-118` recognizes;
  signatures are 64 bytes `r ‖ s`, low S (`OpenSSLProver.cpp`,
  `verifier.hpp:62-73`), over SHA-256 of the preimage.

### 2.6 Native functions: exact behaviour

All in `libraries/psibase/native/src/NativeFunctions.cpp`. "Result" is the
per-context pair `(result_key, result_value)` that `getResult` / `getKey` read.
`clear` sets both empty and returns `0xffffffff`. Checks are listed in the
order the code applies them; the order is observable through which error a
failing call reports and, with `returnAborts`, through what a caller reads.
An error written `abort("…")` goes through the service-abort path (it sets
`serviceAbort`, and its text is prefixed `service 'X' aborted with message: `);
an error written `fail("…")` is a node failure that is never handed to a
caller.

| Function | Behaviour |
|---|---|
| `getResult(dest, offset)` | If `offset < len(value)` and `dest` non-empty, copy `min(len - offset, dest.len)` bytes. Return `len(value)`. Result unchanged. |
| `getKey(dest)` | Copy `min(len(key), dest.len)`. Return `len(key)`. |
| `writeConsole(str)` | Only when tracing: append to the last `ConsoleTrace` of the current action or start one. Never affects state or Result. |
| `abortMessage(str)` | Record `abortError = str`, set `serviceAbort`, remember the first abort, fail with `service '<name>' aborted with message: <str>`. |
| `clockTimeGet(id, *time)` | `fail("clockGetTime cannot be called in a deterministic context")` unless subjective. `clear`. `id` 0: system clock ns; 1: steady clock ns; 2 or 3: the transaction's billable time; otherwise return 28 (`EINVAL`) without writing. Write `u64` little-endian at `time` (unaligned allowed, bounds-checked for 8 bytes). Return 0. |
| `getRandom(dest)` | `fail("getRandom cannot be called in a deterministic context")` unless subjective. Fill from the OS. Result unchanged. |
| `setMaxCpuTime(ns)` | `fail("setMaxCpuTime requires privileges")` unless `isPrivileged`. `clear`. If the block context is producing, set the watchdog limit (saturating). Otherwise nothing. |
| `getCurrentAction()` | Result value = `pssz(Action)` of the current action, key empty. Return its size. |
| `call(data, flags)` | See below. |
| `setRetval(data)` | Set the current action's return value. `clear`. |
| `kvOpen(db, prefix, mode)` | `fail("key is too big")` if `prefix.len > maxKeySize`. `mode` must be 1, 2 or 3 else `abort("invalid mode")`. `abort("service may not open databases")` unless `isPrivileged`. Then by `db`: **native, service**: `fail("database access disabled during proof verification")` unless subjective or sync; `fail("database cannot be written in subjective context")` if writing in a subjective mode; `fail("database cannot be written in async context")` if writing when not sync. **blockLog, writeOnly**: `fail("subjective databases cannot be read in a deterministic context")` if reading in an objective mode; `fail("database cannot be written in async context")` if writing when not sync. **nativeSubjective, nativeSession, subjective, session, temporary**: `fail("subjective databases cannot be accessed in a deterministic context")` unless subjective; `fail("service may not open this db")` unless `isLocal`. **anything else** (`blockProof`, `prevAuthServices`, unknown): `fail("service may not read this db, or must use another intrinsic")`. Then allocate a handle (below). Result unchanged. |
| `kvOpenAt(handle, prefix, mode)` | Handle must be open (`fail("Invalid bucket")`). New prefix = old ‖ `prefix`, `fail("key is too big")` if longer than `maxKeySize`. `fail("Cannot increase permissions")` unless `(oldMode & mode) == mode`. Allocate (`fail("Invalid mode")` for mode 0). |
| `kvClose(handle)` | `fail("Invalid bucket")` if not open. Mark the slot free (its number is reused). |
| `exportHandles(data)` | `data` must be a strictly valid `vector<u32>` (`fail("Expected list of handles")`), at most `maxHandles` long (`fail("Too many handles exported")`). Replace the transaction's exported list with copies of those buckets (each must be open). |
| `importHandles()` | Move the transaction's imported list into this service's table (below). Result value = `pssz(vector<u32>)` of the new handle numbers. Return its size. |
| `kvPut(handle, key, value)` | See below. |
| `kvRemove(handle, key)` | See below. |
| `kvGet(handle, key)` | Handle open; `abort("Cannot read from this db handle db=<n> prefix=<hex> mode=<n>")` unless readable. Look up `prefix ‖ key`. Found: Result value = the value, key empty, return its size. Not found: `clear`. |
| `kvGreaterEqual(handle, key, matchKeySize)` | `fail("matchKeySize is larger than key")` if `matchKeySize > key.len`. Readable as above. Find the first key `>= prefix ‖ key`; it only counts if it is at least `prefix.len + matchKeySize` long and agrees with `prefix ‖ key` on that many bytes. Found: Result key = found key **with the handle's prefix removed**, value = its value, return value size. Else `clear`. |
| `kvLessThan(handle, key, matchKeySize)` | As above for the last key `< prefix ‖ key`. |
| `kvMax(handle, key)` | Readable. The last key that starts with `prefix ‖ key`. Result as above. |
| `checkoutSubjective()` | Open or nest a subjective section (1.9). Up to 8 nested; `fail("checkoutSubjective nesting exceeded limit")`. |
| `commitSubjective()` | `fail("commitSubjective requires checkoutSubjective")` if this action has none open. Returns 1, or 0 if the outermost commit could not apply its socket changes (the section is still open and must be run again). |
| `abortSubjective()` | `fail("abortSubjective requires checkoutSubjective")` if none open. |
| `socketOpen(args)` | Subjective, privileged and local required (three separate `fail`s, `:1168-1170`). `args` must be a valid `(HttpRequest, optional<TLSInfo>, optional<SocketEndpoint>)`. Returns the new fd, or `-52` (`ENOSYS`) when the node has no connector. |
| `socketSend(fd, msg, flags)` | Subjective, privileged, local, and `fail("Sockets disabled during speculative execution")` unless the mode has sockets. Returns a WASI errno or 0. |
| `socketSetFlags(fd, mask, value)` | Same preconditions. Flags: 1 `notifyClose`, 2 `autoClose`, 4 `recv`, 8 `lockClose` (`common/include/psibase/api.hpp:67-80`). Inside a subjective section the change is deferred to the commit. |
| `readFile(path)` | Subjective, privileged, local. Result value = file contents; `clear` on any error or if the file is ≥ 4 GiB − 1. |
| `emitEvent(kind, event)` | Fail if aborting. `fail("unknown kind of event")` unless `kind < 2`. `fail("events can only be emitted by a transaction")` unless objective and sync. `fail("event too large")` if `event.len > maxUiEventSize` (`common/include/psibase/UiEvent.hpp:81-82`). Then the block's counter (2.4). The event's content is never examined. |
| `file*`, `socketSubscribe`, `eventsRegion`, `eventsWait` | Local services only; node-local effects only. Sources in 1.3. |

**Handle allocation** (`BucketSet.cpp:33-80`): `open` reuses the lowest-numbered
free slot, otherwise appends, failing with "Too many database handles" when the
table already has `maxHandles` (64, a constant not stored on chain,
`nativeTables.hpp:97-101`) entries. `add` (import) fills free slots in
ascending order and appends the rest, failing if the remainder does not fit.
Handle numbers are returned to wasm, so this order is objective.

**Handle transfer** (`ExecutionContextWasmtime.cpp:778-782`, `:871-894`): on
every `called` entry and again on exit, `imported` is cleared and swapped with
`exported`. So what a caller exported before `call` is what the callee can
import, and what the callee exported before returning is what the caller can
import afterwards.

**`call(data, flags)`** (`:761-860`):

1. Stack: `remaining = this instance's remaining stack`;
   `fail("stack overflow")` if `< 4096`; the callee gets `remaining - 4096`
   (`VMOptions::stack_usage_for_call`). The caller's value is restored on
   return.
2. `data` must be a strictly valid `Action` (`fail("call: invalid data
   format")`).
3. `flags` 1 or 2: `fail("Can only change run mode in a transaction")` unless
   `sync && !subjective`. Any other non-zero value: `abort("Invalid call flags:
   <n>")`.
4. If `action.sender != this service`: `fail("service is not authorized to call
   as another sender")` unless privileged; the callee sees `callerSudo`.
5. Fail if aborting.
6. Run the callee (2.4). An on-chain service using sudo to call a node-local
   service that is not a replacement is refused ("on-chain service cannot sudo
   when calling a node-local service", `:876-882`).
7. Result value = the callee's return value, key empty; return its size. With
   `returnAborts`, an aborted callee gives Result = the abort text and return
   `-(len) - 1`.

**`kvPut`** (`:974-1040`), in order: fail if aborting; `clear`; handle open;
writable (`abort("Cannot write to this db handle …")`); full key = prefix ‖
key; `fail("key is too big")` if `> maxKeySize`; `fail("value is too big")` if
`> maxValueSize`; then by database:

- `subjective`, `session`, `temporary`: store.
- `nativeSubjective`: `verifyWriteSubjective` (`:459-474`: only tables 8, 2, 3,
  15 are writable; code rows are format- and key-checked; `CodeByHashRow` hash
  is checked); admit stored code with local imports allowed; store.
- `nativeSession`: `verifyWriteSession` (`:534-559`: tables 14, 16, 17, 18, 19,
  22). A `SocketRow` may only be rewritten from `WebSocketInfo` to
  `P2PSocketInfo` with the same endpoint and TLS, which hands the socket to the
  peer manager; a `SocketIdentityRow` is consumed, not stored.
- `writeOnly` in a subjective mode: store, no accounting.
- `writeOnly` in an objective mode: add `(records +1, keyBytes +len(fullKey),
  valueBytes +len(value))` to this service's delta for the database; **call
  `kvNotify`** with `oldValueLen = 0xffffffff`; store.
- `service`, `native`: add the same delta; read the existing value and, if
  present, subtract `(1, len(fullKey), len(existing))`; for `native` run
  `verifyWriteConstrained` (2.8) and `admitStoredCode`; **call `kvNotify`** with
  the old length or `0xffffffff`; store.
- Anything else: `fail("service may not write this db (<n>), or must use
  another intrinsic")`.

**`kvRemove`** (`:1042-1076`): fail if aborting; `clear`; handle open and
writable; for `service` / `native`, if the key exists: subtract its delta, run
`verifyRemoveConstrained` for `native` (records removed code and changed verify
services), **call `kvNotify`** with `newValueLen = 0xffffffff`; then remove.
Removing an absent key is not an error and notifies nobody. `writeOnly` removes
are neither charged nor notified.

**`kvNotify`** (`:616-661`). This is easy to miss and is objective: every
charged write synchronously calls
`Action{sender: 0, service: "transact", method: "kvNotify", rawData:
pssz((service: AccountNumber, db: DbId, keyLen: u32, oldValueLen: u32,
newValueLen: u32))}` through `called`, with the writing service's flags as
caller flags, under the same stack rule as `call` (4,096 bytes, "stack
overflow"). The transaction's imported and exported handle lists are saved and
restored around it. With tracing on it appears as an inner action trace.

### 2.7 Limits and resource accounting

| Limit | Source | Rule |
|---|---|---|
| `maxKeySize`, `maxValueSize` | `ConfigRow`, `nativeTables.hpp:54-91`; read at the start of each transaction context | `kvPut`, `kvOpen`, `kvOpenAt` as above. Not applied to keys passed to `kvGet` / `kvGreaterEqual` / `kvLessThan` / `kvMax` / `kvRemove`. |
| `maxBlockSize` | `ConfigRow`; as of block start | 2.3 |
| `maxUiEvents`, `maxHistoryEvents` | `ConfigRow`; as of block start | 2.4 |
| `numExecutionMemories` | `WasmConfigRow` table 5 (transactions) or 6 (proofs) | 2.4. Re-read after the transaction; `setNumMemories` resizes. |
| `VMOptions` (28 members) | same rows; `block.hpp:171-275` | Admission of stored code (`admitNativeWasm`), instance limits (`max_pages`, `max_table_elements`), stack (`max_stack_bytes`). Ceilings: `PsizamPolicy.hpp:175-263`. |
| `maxHandles = 64` | constant, `nativeTables.hpp:101` | handle tables |
| `stack_usage_for_call = 4096` | constant, `block.hpp:175` | `call`, `kvNotify` |
| Stack budget | `max_stack_bytes` per transaction context | Each wasm function costs psizam's `byte_stack_usage` (parameters + locals + deepest operand stack, by the sizes in `block.hpp:178`, plus 16). A call traps with "stack overflow" if less remains than the callee costs. The budget is one number shared by all nested services of the transaction: a callee starts with the caller's remaining amount minus 4,096. Running out of *native* stack is reported identically, so the native stack must never be the one that runs out first: 16 native bytes per budget byte in 256 MiB (`ExecutionContextWasmtime.cpp:41-47`). |
| CPU time | `setMaxCpuTime`; `Watchdog` | **Only enforced when producing** (`NativeFunctions.cpp:751-753`). A replaying node applies no time limit. The clock is monotonic wall time; compiling and waiting for a compile are excluded (`BillingPause`). The billed amount is visible to wasm only in subjective modes (`clockTimeGet` 2 / 3). |
| Storage accounting | `kvResourceDeltas`, sorted by `(service, db)` (`NativeFunctions.cpp:606-614`) | Delivered to `transact` through `kvNotify`. `kvGetTransactionUsage` is not importable on chain. |
| Admission CPU | none | Admission is bounded by the module limits, not by time. |
| Proof CPU | `--proof-timeout-ms` (200 ms) | Subjective: applied when a node admits a transaction, never when it validates a block (`ForkDb.hpp:1185`, `:2076`). |

Note on `getDelta` (`NativeFunctions.cpp:606-614`): it uses `lower_bound` and
inserts only when the position is the end, so a key that sorts *before* an
existing entry is not inserted; the function then returns a reference to the
existing, different entry and the delta is added to the wrong `(service, db)`.
The deltas reach wasm only through `kvGetTransactionUsage`, which is not
importable on chain, so this does not affect consensus today. Port it as
written and record it as a suspected bug to raise with the owner, not to fix
silently.

### 2.8 State key layout

**Inside a revision.** Each of the six chain databases is an independent ordered
byte-key → byte-value map. The state root covers `service` and `native` only.

`native` (`DbId` 2), `nativeSubjective` (65) and `nativeSession` (67) share one
key scheme: `key(u16 table, u8 index = 0, …)`, i.e. two bytes big-endian table
number, one zero byte, then the rest in key encoding
(`nativeTables.hpp:12-39`, `src/nativeTables.cpp`).

| # | Table | DB | Key after `tt tt 00` | Row | Write check (level; source) |
|---|---|---|---|---|---|
| 1 | status | native | — | `StatusRow{chainId, current: BlockHeader, head: optional<BlockInfo>, consensus: JointConsensus}` | strict; key must be exactly the status key (`NativeFunctions.cpp:102-113`) |
| 2 | code | native; also nativeSubjective for local services | `AccountNumber` (8 bytes BE) | `CodeRow{codeNum, flags: u64, codeHash, vmType, vmVersion}`; flags `isPrivileged = 1`, `isVerify = 2`, `isReplacement = 1<<32` | strict; key must match `codeNum`; a change to a verify service is recorded (`:115-142`, `:144-154`) |
| 3 | codeByHash | native; nativeSubjective | `codeHash` (32 bytes) `‖ vmType ‖ vmVersion` | `CodeByHashRow{codeHash, vmType, vmVersion, code}` | strict; `sha256(code) == codeHash`; key matches; if `vmType == 0` the code must pass admission under the transaction's `VMOptions` (`:156-201`); removal recorded (`:203-210`) |
| 4 | (removed) | | | | writes rejected as unrecognized |
| 5 | transactionWasmConfig | native | — | `WasmConfigRow{numExecutionMemories, vmOptions}` | strict; key; every member ≤ its ceiling; `max_pages ≤ 65536`; `max_stack_bytes ≤ i32::MAX` (`:241-260`, `PsizamPolicy.cpp:122-137`, `:174-181`) |
| 6 | proofWasmConfig | native | — | same | same |
| 7 | config | native | — | `ConfigRow{maxKeySize, maxValueSize, maxBlockSize, maxUiEvents, maxHistoryEvents, maxCallDepth?, maxServicesPerTransaction?}` | strict; key; `8 ≤ maxCallDepth ≤ 14`; `16 ≤ maxServicesPerTransaction ≤ 1024` (absent: 14 and 32); `maxKeySize ≤ 128`; `maxValueSize ≤ 15 MiB`; `1024 ≤ maxBlockSize ≤ 8 MiB`; `maxUiEvents + maxHistoryEvents ≤ 2^20` (`:212-239`) |
| 8 | notify | native; nativeSubjective | `NotifyType: u32` (4 bytes BE) | `NotifyRow{type, actions}` | none in native; in nativeSubjective a valid row of type `nextTransaction` wakes the producer loop (`:262-281`) |
| 9 | blockData | nativeSubjective | block id | `BlockDataRow{blockId, auxConsensusData}` | written by native only |
| 10 | consensusChange | nativeSubjective | `u32` start | `ConsensusChangeRow{start, commit, end}` | native only |
| 11 | snapshot | nativeSubjective | block id | `SnapshotRow{id, state: optional<Item>, other: vector<Item>}` | native only |
| 12 | scheduledSnapshot | native | `u32` blockNum | `ScheduledSnapshotRow{blockNum}` | strict; key (`:341-351`) |
| 13 | logTruncate | nativeSubjective | — | `LogTruncateRow{start}` | native only |
| 14 | socket | nativeSession | `i32` fd (sign-flipped BE) | `SocketRow{fd, info: SocketInfo}` | `:353-385` |
| 15 | run | nativeSubjective | `u64` id | `RunRow{id, mode, maxTime, action, continuation}` | valid row wakes the run queue (`:293-302`) |
| 16 | env | nativeSession | string | `EnvRow{name, value}` | none |
| 17 | hostConfig | nativeSession | — | `HostConfigRow{hostVersion, config}` | valid; key; node callback validates the JSON (`:392-410`) |
| 18 | pendingShutdown | nativeSession | — | `PendingShutdownRow{args}` | valid; key (`:412-423`) |
| 19 | timer | nativeSession | — | `TimerRow{expiration, service, method}` | valid row wakes the run queue (`:425-431`) |
| 20 | usage | nativeSubjective | `u8 kind ‖ string id` | `UsageRow` | native only |
| 21 | usageConfig | nativeSession | — | `UsageConfigRow` | native only |
| 22 | socketIdentity | nativeSession | `i32` fd | `SocketIdentityRow` | consumed, never stored (`:476-531`) |

A write to `native` with a table number not in {1, 2, 3, 5, 6, 7, 8, 12} fails
with "Unrecognized key in nativeConstrained" (`:433-457`); a key shorter than two
bytes fails the same way. This is the chain-upgrade tripwire described in
`common/include/psibase/db.hpp:32-46`: a node that does not know a table stops
following the chain. The Rust node must reject the same set.

Other databases:

- `blockLog`: key = `blockNum` as 4 bytes big-endian; value = `pssz(Block)`
  including `header.authCode` when the block carried it
  (`BlockContext.cpp:875`).
- `blockProof`: same key; value = `pssz(vector<char>)` of the block signature
  (`:876-877`).
- `service`, `writeOnly`, `subjective`, `session`, `temporary`: by convention
  the first 8 bytes are the owning service (big-endian). **Native code does not
  enforce this**; only privileged services can open a database at all
  (`kvOpen`), and the on-chain `db` service hands out prefixed handles with
  `kvOpenAt`. (`keyHasServicePrefix` at `NativeFunctions.cpp:68-72` is unused.)
- `prevAuthServices`: holds a whole `native` tree root, never individual writes
  (`usePsitri.cpp:1129-1170`).

**Outside a revision** (the node's own store, `usePsitri.cpp:16-33`,
`psitriStorage.cpp:46-59`, `:930-970`, `:485-523`). This is not consensus, but a
Rust node must use the same layout if a database directory is ever to be opened
by the other implementation, or by the C++ `psitest` for `create-snapshot`:

- Engine root 0 ("top"): key `00` → root list of the head revision; key
  `01 ‖ blockId` → root list of that block's revision.
- Engine root 1 ("local"): key `02` → root list of the two persistent
  subjective databases (`subjective`, `nativeSubjective`).
- Engine root 2 ("cache"): flat keys → compiled artifacts.
- A *root list* is a subtree with key `"count"` → 4-byte big-endian length and
  keys `index (4 bytes BE)` → subtree, absent for a null root.
- The store lives in `<database>/state`; identity string
  `"psibase.psitri.big.manifest.v1\n"` under key `\xffpsibase-storage-format`
  and in the sidecar file `psibase-storage-format`.

`removeRevisions` (`usePsitri.cpp:346-406`) relies on block ids sorting by
height: it deletes every revision whose id is `<=` the irreversible id by its
first four bytes, except the irreversible one and any with a `SnapshotRow`,
then every later revision whose parent revision is gone.

### 2.9 Consensus: messages, signing, fork choice

Message formats and state machines are in section 4. What must be identical:

- **Signed message preimage**: `[type byte] ‖ pssz(message)`, where the PSSZ is
  the `data` bytes as carried (`routing_base.hpp:170-187`,
  `message_serializer.hpp:19-36`). Verified by the claim's verify service
  (2.5) against the auth revision of the block named by `block_id` if the
  message has one (`ForkDb.hpp:2310-2321`, `getAuthRevision` `:491-507`), else
  of the head.
- **`CommitMessage` reconstruction** (`bft.hpp:61-63`, `:153-174`,
  `:376-389`): irreversibility proofs (`BlockConfirm` in
  `SignedBlock::auxConsensusData`) and view-change `prepares` carry only
  `(producer, signature)`. The verifier rebuilds
  `CommitMessage{block_id, producer, claim}` (or `PrepareMessage`), re-encodes
  it and checks the signature. So the PSSZ encoding of these two messages must
  be bit-identical between implementations; `CommitMessage` is declared
  `definitionWillNotChange`. Confirmations must be in strictly ascending
  producer order.
- **Producer order**: `ProducerSet::activeProducers` is a map ordered by
  `AccountNumber` value (`ForkDb.hpp:69-87`). The BFT leader of a term is the
  producer at index `term % n` in that order (`bft.hpp:417-443`); match-index
  and view vectors are indexed the same way. The order in the `Consensus`
  record is irrelevant.
- **Thresholds** (`ForkDb.hpp:131-154`): CFT `n/2 + 1`; BFT `2n/3 + 1`; weak:
  CFT 1, BFT `(n + 2)/3`.
- **Block order** (`ForkDb.hpp:530-533`): `(term, blockNum, blockId)`,
  lexicographic. The head is the greatest block in `byOrderIndex` with
  `term <= currentTerm` whose execution succeeds (`async_switch_fork`,
  `:1051-1099`); `byOrderIndex` holds only non-invalid descendants of the
  current subtree root (`set_subtree`, `:986-1025`). A block that fails
  execution blacklists its subtree (`:1028-1049`, `:1254-1277`).
- **Commit rules**: CFT: a block's header `commitNum` commits
  (`cft.hpp:259-305`); BFT: 2f+1 commits from the block's producers, plus a
  threshold of the next producers during joint consensus (`bft.hpp:267-300`).
  Single producer: the block commits itself (2.3).
- **Producer schedule from headers** (`ForkDb.hpp:348-381`, `:441-472`):
  `newConsensus` starts joint consensus at that block; it ends at the first
  block whose `commitNum >=` the starting block number. The block signer may be
  from the current set, or from the next set once joint consensus has started.
- **BFT block validity** (`bft.hpp:1516-1541`): the header's producer must be
  the leader of the header's term; a block that ends joint consensus must carry
  a valid `BlockConfirm` unless single-producer ("Missing irreversibility
  proof").

### 2.10 State root and snapshots

- **State checksum** (`ForkDb.hpp:273-300`): `StateChecksum{serviceRoot,
  nativeRoot}`, each the `KvMerkle` root of every key-value pair of the
  database in key order.
- **`KvMerkle`** (`common/include/psibase/KvMerkle.hpp:11-51`,
  `src/KvMerkle.cpp`): leaf = `sha256(00 ‖ keyLen u32 LE ‖ key ‖ valueLen u32
  LE ‖ value)`; inner = `sha256(01 ‖ lhs ‖ rhs)`; a binary trie over key bits
  where the node for a key is combined with the node for all keys that extend
  it, and an absent side is skipped (`combine` returns the other side when one
  is all zero); the empty database is 32 zero bytes. Keys must be pushed in
  increasing order. The stack discipline in `push_hash` / `pop_n`
  (`:143-193`) is the definition; port it line for line and test it against
  the C++ on generated key sets including prefixes and empty keys.
- **When**: a block with a `ScheduledSnapshotRow` for its number
  (`ForkDb.hpp:1755-1765`) gets its state checksummed when it becomes
  irreversible; producers sign it and broadcast a `StateChecksumMessage`
  (`blocknet.hpp:603-617`). Every node records signatures in `SnapshotRow` and
  **stops with a consensus failure** if a weak threshold of producers signed a
  different checksum than its own (`ForkDb.hpp:1930-1967`). This is the
  network's own cross-check and the strongest differential test available for
  a Rust node.
- **Snapshot file** (`programs/snapshot/create-snapshot.cpp:30-52`, `:218-229`,
  `:340-406`): header `magic u32 = 0x7388cf00`, `version u32 = 0`; then rows
  `dbId u32 ‖ keySize u32 ‖ key ‖ valueSize u32 ‖ value`: all of `service`, all
  of `native`, block-log / proof / block-data rows for the consensus-change
  headers (or everything with `--blocks`), and a footer with `dbId =
  0xffffffff`: the `StateChecksum` under key `(u16 0, u8 0)` and one
  `StateSignature` per signer under `(u16 1, u8 0, account)`. Integers are
  written in host byte order (little-endian on every supported host; R9).
  Optional gzip. Produced and consumed by wasm programs; the Rust port only
  has to run them.
- **Snapshot over p2p**: 4.6.

### 2.11 Wasm admission and float determinism

- **Admission** (`PsizamPolicy.hpp:442-467`, `src/PsizamPolicy.cpp`): the
  version names a float profile; the declaration pass `validateNativeWasm`
  (`:327-540`: types are function types only; function imports only; at most
  one table (funcref) and one memory; no memory64, shared memory, tags; every
  section and segment limit); psizam's parser and validator under
  `NativeVMOptions` (`PsizamPolicy.hpp:321-364`); the branch-local-pairs
  measures (`:77-174`); every import is `env.<host function>` with the exact
  signature; `start` and `called` exported with their signatures, `serve` and
  `processTransaction` if exported. Output: accept / reject, and the stack cost
  of each defined function. It runs when a `CodeByHashRow` with `vmType == 0`
  is written to `native` (failure fails the transaction), for genesis services,
  and again before compiling. Owned by `rust/psinode-admission`; this plan
  only states its contract (T07).
- **Float determinism**: wasmtime with NaN canonicalization and deterministic
  relaxed SIMD (1.4). `vmVersion 0` = strict (unfused multiply-add),
  `vmVersion 1` = performance (fused); any other version is refused
  (`PsizamPolicy.cpp:110-121`). `defaultVmVersion = 1`
  (`nativeTables.hpp:117-121`). Floating point is hardware floating point under
  those constraints on both x86-64 and AArch64; psizam's softfloat is used by
  the psizam engines only.
- **Traps are failures, not values**: any trap fails the transaction; no trap
  code is visible to wasm. So trap *classification* need not match, only
  *whether* a trap happens.

### 2.12 What may differ

- HTTP details that no client depends on: header order, the `Server` header,
  error page text, keep-alive tuning, thread counts.
- Logging: format engine, sink implementation, message text. (Tests grep logs
  for a few phrases; 6.4.)
- Contents of `subjective`, `nativeSubjective`, `session`, `nativeSession`,
  `temporary`, and of `writeOnly` (event indexes) and the on-disk layout.
- Compiled-module caches, pools, compile scheduling, speculative-compile
  policy, deferral policy of a producer.
- CPU-time limits and what a producer chooses to include.
- Transaction traces, their timings and error strings. (But `psitest`-based
  service tests match on error strings, so keep the strings of 2.6 where they
  are cheap to keep; T33.)
- Usage metering, metrics, perf.
- Timer values of consensus (election timeouts, view-change timeouts), as long
  as the protocol rules of 2.9 hold.
- Which messages a node forwards beyond what the routing rules require.

---

## 3. What already exists in Rust

The workspace is `rust/Cargo.toml`. `psio` is a path dependency on
`../external/psio/rust/psio`, the checkout CMake fetches at the pinned commit
(`rust/Cargo.toml:60-62`); a Rust node built outside CMake needs that checkout
present.

### 3.1 Usable as is

| What | File | Notes |
|---|---|---|
| `AccountNumber`, `MethodNumber`, name compression | `rust/psibase/src/account_number.rs` (259), `method_number.rs` (236), `rust/psibase_names/` | C++: `AccountNumber.hpp`, `MethodNumber.hpp`, `name.hpp`, `NameEncoder.hpp`. Cross-checked today by `programs/psinode/tests/test_name.py`. |
| Time types | `rust/psibase/src/time.rs` (143) | `TimePointSec`, `TimePointUSec` |
| Transactions and blocks | `rust/psibase/src/block.rs` (430) | `Action`, `Claim`, `Tapos`, `Transaction`, `SignedTransaction` (with `psio::pssz::Nested<Transaction>`, line 208), `Producer`, `ConsensusData`, `Consensus`, `JointConsensus`, `BlockHeader`, `Block`, `SignedBlock`, `BlockInfo`, `GenesisActionData` |
| Traces | `rust/psibase/src/trace.rs` (921) | `ActionTrace`, `InnerTrace`, `TransactionTrace`, and trace formatting |
| HTTP types | `rust/psibase/src/http.rs` (273), `rpc.rs` (370) | `HttpRequest`, `HttpReply`, `HttpHeader` as services see them |
| Socket and endpoint types | `rust/psibase/src/native_tables.rs:372-610`, `ip_text.rs` | `SocketInfo` variant, `SocketRow`, endpoints, text forms |
| Raw keys | `rust/psibase/src/to_key.rs` (60) | `RawKey`, `KeyView` |
| Signing | `rust/psibase/src/crypto.rs` (1,259), `verifier.rs` (242), `wif.rs` (258) | Pure-Rust P-256 (`p256`) and secp256k1 signing, low-S, SPKI and PKCS #8, WIF, the verifier mapping. Covers what `OpenSSLProver` does for software keys. |
| Packages | `rust/psibase/src/package.rs` (2,633), `semver.rs`, `depgraph.rs`, `schema.rs` | Reads `.psi` packages, manifests, dependency resolution. `init.cpp` needs exactly this to install local services. |
| Boot transactions | `rust/psibase/src/boot.rs` (354) | `create_boot_transactions`, `genesis_transaction`: builds what `psibase boot` posts to `/native/admin/push_boot`. A fixture generator for free. |
| The CLI | `rust/psibase/src/main.rs` (2,790) | `psibase boot / push / install / create-snapshot / load-snapshot …`. Talks to any node over HTTP, so it drives a Rust node unchanged. `create-snapshot` and `load-snapshot` locate and run `psitest` (`main.rs:1172-1190`, `:2618-2632`). |
| Load generators | `rust/psibase-load/`, `rust/burst-transfer/` | Signed token transfers at a controlled rate. Used in section 6. |
| Service SDK and test services | `rust/psibase_macros/`, `rust/psibase_service/`, `rust/test_contract/`, `rust/test_contract_2/`, `rust/test_subjective/`, `rust/test_panic/`, `rust/test_package/`, `rust/test_psibase_macros/` | Rust-built wasm services: ready-made workloads for the differential tests, including one that exercises subjective calls. |
| `cargo-psibase` | `rust/cargo-psibase/` | Builds services and runs their tests under `psitest`; becomes a consumer of the Rust `psitest`. |
| The wasm-side host API | `rust/psibase/src/native_raw.rs` (232), `native.rs` (478), `tester_raw.rs` (150), `tester.rs` (1,513) | Not node code, but the authoritative Rust statement of the import signatures a node (`native_raw.rs:36-231`) and a tester (`tester_raw.rs:15-117`) must provide. |

### 3.2 Needs extending

| What | File | Gap |
|---|---|---|
| Native tables | `rust/psibase/src/native_tables.rs` | Tables 19 to 22 are missing (`TimerRow`, `UsageRow`, `UsageConfigRow`, `SocketIdentityRow`; C++ `nativeTables.hpp:503-621`). `WasmConfigRow` has no `maxHandles` constant. `LogMessage` exists (`:574`). |
| `Consensus::wasmConfig` | `rust/psibase/src/block.rs:338-342` | Typed as `WasmConfigRow` (default `numExecutionMemories = 32`), where C++ has `BlockHeaderWasmConfig` (default 0, `block.hpp:283-289`). Same fields, different defaults. Whether a default can change an encoding or a hash depends on PSSZ's rules for extensible records; T01 must settle it with golden vectors and introduce a separate `BlockHeaderWasmConfig`. |
| `BlockHeader` | `rust/psibase/src/block.rs:377-411` | `consensusState`, `trxMerkleRoot`, `eventMerkleRoot`, `newConsensus`, `authCode` are private fields. The node needs to read and set them. |
| `VMOptions` | `rust/psibase/src/native_tables.rs:96-153` | Fields private; no `uniform`, no ceilings table. |
| `DbId` | `rust/psibase/src/db.rs:23-58` | No `numChainDatabases` / range helpers; fine to add beside it. |
| `CodeRow` flags | `rust/psibase/src/native_tables.rs:179-197`, `flags.rs` | Needs `isReplacement`, `chainServiceFlags`, `localServiceFlags`, and the two node-internal bits 62 and 63. |

### 3.3 Missing entirely (duplicates of C++ `common` that the node needs)

- Block id computation (`BlockInfo::makeBlockId` and the block-number prefix),
  `TransactionInfo`, `BlockSignatureInfo`, `StateSignatureInfo`.
- `Merkle` and `KvMerkle`.
- `headerValidation.hpp` (`writeCode`, `updateServices`, …).
- `SnapshotHeader.hpp` types other than `StateChecksum` / `StateSignature`
  (which exist at `native_tables.rs:280-292`).
- `ServiceMethod`, `VerifyArgs`, `ProcessTransactionArgs`, `makeVerify` on the
  node side (the service side has equivalents in `services/transact.rs`).
- UI event wire types (`UiEvent.hpp`), usage types (`usage.hpp`).
- All of `libraries/net` message types.

### 3.4 A dependency-weight problem to decide early

`rust/psibase` is one crate that is both the service SDK and the CLI. Its
non-wasm dependencies include `reqwest`, `clap`, `async-graphql`, `dialoguer`,
`indicatif`, `varisat`, `zip`, `brotli` (`rust/psibase/Cargo.toml`). C++
`common` is likewise shared by services and the node, so depending on
`psibase` mirrors the C++ structure, and that is what this plan does. If build
time or dependency surface becomes a problem, the protocol types move to a
small `psibase-types` crate that `psibase` re-exports; that is a mechanical
change and is not scheduled.

---

## 4. The wire protocol as implemented

### 4.1 Connection setup

A peer connection is a WebSocket carried by the node's ordinary HTTP listener
(TCP, TLS or a unix socket). There is no separate port and no native handshake.

Outgoing (`packages/local/XPeers/src/XPeers.cpp:153-224`):

1. `x-peers` normalizes the URL (`host:port` → `http://host:port`; a string that
   is not `http`, `https`, `ws` or `wss` is a unix-socket path).
2. It asks `x-http` for a WebSocket with `HttpRequest{method: "GET", target:
   "/p2p", host: "x-peers." + <url host>}` (for a unix socket, host
   `x-peers.psibase.localhost`), plus `Authorization: Bearer <token>` if one is
   stored for that URL. `x-http` adds the WebSocket headers and calls
   `socketOpen`; native code (`send_request.cpp`) connects and sends the
   request. TLS is used for `https` / `wss`, verified against `--tls-trustfile`
   or the system store, TLS 1.3 (`programs/psinode/main.cpp:1926-1945`).
3. On a `101` reply, `x-peers::onP2P` (`XPeers.cpp:799-837`) rewrites the
   socket's `SocketRow` from `WebSocketInfo` to `P2PSocketInfo`, which makes
   native code take the socket (below), and sends two service messages:
   `IdMessage` and `HostnamesMessage`.

Incoming (`XPeers.cpp:569-623`):

1. A request for `GET /p2p` on host `x-peers.<node host>` reaches
   `x-peers::serveSys` through `x-http::serve`.
2. Authorization (`checkP2PAuth`, `:477-499`): allowed if the node's `p2p`
   option is on (config key `p2p = on`; the default template has it **off**,
   `programs/psinode/config.in`), or if the request carries a login token of an
   account in the node's peer-user table. Otherwise `401` or `403`.
3. It must be a WebSocket handshake (else `426` with `Upgrade: websocket`); a
   cross-origin `Origin` is refused with `400`.
4. `x-http` accepts the upgrade; the `SocketRow` is rewritten to
   `P2PSocketInfo`; the service sends `IdMessage` and `HostnamesMessage`.

Native takeover (`NativeFunctions.cpp:353-385`, `Socket.cpp:466-496`,
`websocket.hpp:404-431`): the rewrite is only allowed from `WebSocketInfo` to
`P2PSocketInfo` with identical endpoint and TLS. At the commit of the
subjective section, `enableP2P` runs: the socket's log channel becomes `p2p`,
its usage record becomes the peer's, and `node.add_connection(conn)` is posted
to the chain thread (`main.cpp:2358-2360`). `add_connection`
(`peer_manager.hpp:66-75`) assigns the next `peer_id` (an `int` counting from
0), calls `network().connect(id)` and starts the receive loop.

### 4.2 Framing

- One protocol message per WebSocket message. Native messages are sent as
  **binary** frames (`websocket.hpp:735`, `QueueItem::binary = true`).
- Byte 0 is the message type. **Type `< 64` is native; type `>= 64` goes to
  wasm** (`websocket.cpp:95-120`): it is delivered to `x-http::recv` with
  `(socketId, data, flags)` and from there to `x-peers::recvP2P`. An empty
  message also goes to wasm. The frame type (text or binary) is not examined
  for native messages.
- Bytes 1.. are the PSSZ encoding of the message struct, or of
  `SignedMessage<T>` for messages that have a `signer` field
  (`message_serializer.hpp:18-52`, `routing_base.hpp:102-133`).
- Maximum message size: Boost.Beast's default `read_message_max` of 16 MiB
  **[inferred: no call sets it; `NativeFunctions.cpp:226-228` states "a block is
  sent to peers as one message, which they refuse above 16 MiB"; the log text
  is "The WebSocket message exceeded the locally configured limit"]**. A block
  larger than that cannot be transferred at all;
  `programs/psinode/tests/cross_engine.py:93-101` works around exactly this for
  large boot blocks.
- No per-message compression is negotiated **[inferred: the server strips
  `Sec-WebSocket-Extensions` before the service sees the request,
  `handle_request.cpp:1019-1022`, and no `permessage_deflate` option is set]**.
- Close codes (`websocket.hpp:482-499`): normal → 1000; duplicate and error →
  1008 (policy); shutdown → 1001; restart → 1012. The code is not actually
  propagated yet (`:512` "TODO: propagate code").
- Errors (`routing_base.hpp:102-133`): an empty message or a body that fails to
  decode **disconnects the peer**. An unknown type byte `< 64` is silently
  ignored. Any exception thrown while handling a decoded message (for example
  an invalid block signature, or "No common block found") also disconnects.
  A signed message whose signature does not verify is dropped without
  disconnecting (`:189-205`), because the receiver may simply be behind.

### 4.3 Signed messages

`SignedMessage<T>{data: nested<T>, signature: bytes}`
(`SignedMessage.hpp:10-32`, `definitionWillNotChange`). The signature is over
`[T::type] ‖ data` (2.9). The signer is `data.signer` (a `Claim`); a producer in
joint consensus with two different keys sends the message twice, once per key
(`blocknet.hpp:669-702`). Messages with a `block_id` field are verified against
that block's auth state and need the block's header state to exist.

### 4.4 Message catalogue

Types 1–31 routing, 32–63 consensus, 0 reserved (`routing_base.hpp:20-23`).
All integers little-endian per PSSZ. `Checksum256` is 32 raw bytes.
"S" marks a signed message.

| Type | Name | S | Fields in order | Defined |
|---|---|---|---|---|
| 1 | `InitMessage` | | `version: u32` (must be 0) | `routing_base.hpp:24-31` |
| 2 | `ProducerMessage` | | `producer` | `direct_routing.hpp:22-28` (not used by `psinode`) |
| 3 | `RoutingEnvelope` | | `destination: AccountNumber`, `data: bytes` (a complete framed message, type byte included) | `shortest_path_routing.hpp:116-126` |
| 4 | `RouteUpdateMessage` | | `producer`, `seqno: {value: u16}`, `metric: {value: u16}`, `router: u64` | `:80-93` |
| 5 | `RouteSeqnoRequest` | | `producer`, `seqno`, `ttl: u16` (64) | `:95-107` |
| 6 | `RequestRoutesMessage` | | (none) | `:109-114` |
| 32 | `HelloRequest` | | `xid: {_id: Checksum256, _num: u32}`, `committed: bool` | `blocknet.hpp:55-66`, `ForkDb.hpp:39-47` |
| 34 | `BlockMessage` | | `block: nested<SignedBlock>` | `blocknet.hpp:68-87` |
| 35 | `ConfirmMessage` | S | `term: u32`, `follower_id`, `head_num: u32`, `signer: Claim` | `cft.hpp:23-37` |
| 36 | `RequestVoteRequest` | S | `term`, `candidate_id`, `last_log_index: u32`, `last_log_term: u32`, `signer` | `cft.hpp:39-53` |
| 37 | `RequestVoteResponse` | S | `term`, `candidate_id`, `voter_id`, `vote_granted: bool`, `signer` | `cft.hpp:54-69` |
| 38 | `PrepareMessage` | S | `block_id`, `producer`, `signer` | `bft.hpp:35-47` |
| 39 | `CommitMessage` | S | `block_id`, `producer`, `signer`; `definitionWillNotChange` | `bft.hpp:49-63` |
| 40 | `ViewChangeMessage` | S | `term`, `producer`, `signer`, `best_prepared: Checksum256`, `best_prepared_term: u32`, `prepares: vector<ProducerConfirm>`, `nextPrepares: optional<vector<ProducerConfirm>>` | `bft.hpp:73-105` |
| 41 | `RequestViewMessage` | | (none) | `bft.hpp:111-117` |
| 42 | `StateChecksumMessage` | | `blockId`, `state: StateChecksum`, `signature: StateSignature{account, claim, rawData}` | `blocknet.hpp:89-103` |
| 43 | `SnapshotPartMessage` | | `blockId`, `db: DbId`, `lowKey: bytes`, `highKey: bytes`, `rows: vector<{key, value}>` | `blocknet.hpp:130-146`, `ForkDb.hpp:636-641` |
| 44 | `BlockHeaderMessage` | | `block: nested<SignedBlock>` with an empty transaction list | `blocknet.hpp:105-122` |
| 45 | `SnapshotVerifyMessage` | | `blockId`, `hash: StateChecksum`, `signatures: vector<StateSignature>` | `blocknet.hpp:148-160` |
| 64 | `WasmProducerMessage` | S | `data: bytes`, `producer`, `signer` | `blocknet.hpp:162-172`. Never sent bare: always inside a `RoutingEnvelope`, where the inner type byte 64 is dispatched natively. |

Type 33 is unused. Auxiliary records: `ProducerConfirm{producer, signature}`
(`bft.hpp:65-71`); `BlockConfirm{blockNum, commits, nextCommits: optional}`
(`bft.hpp:120-126`), the content of `SignedBlock::auxConsensusData` under BFT.

Service-level messages on the same socket (`XPeers.cpp:244-270`), type byte
then PSSZ, sent as binary frames by `x-peers`:

| Type | Name | Fields |
|---|---|---|
| 64 | `IdMessage` | `nodeId: u64`, `connectionId: i32` |
| 65 | `DuplicateConnectionMessage` | `connectionId: i32`, `secure: bool` |
| 66 | `HostnamesMessage` | `hosts: vector<string>` |
| 67 | `CheckDuplicatesMessage` | (none) |

They implement duplicate-connection detection (`XPeers.cpp:272-475`) and are
entirely in wasm. A native-only peer can ignore them: the other side then never
learns a node id for the connection and never closes it as a duplicate.

### 4.5 What happens on connect, in order

`shortest_path_routing::connect` (`shortest_path_routing.hpp:290-296`), then
`blocknet::connect` and `bft::connect`:

1. Send `InitMessage{version: 0}`. A received `InitMessage` with another
   version disconnects (`routing_base.hpp:161-169`).
2. Add the peer to the neighbour table with cost 1; send one
   `RouteUpdateMessage` per selected route, and one for self
   (`metric 0`, own `routerId`, own `seqno`) if this node is an active producer
   (`:325-340`).
3. `blocknet::connect` (`blocknet.hpp:382-389`): the connection enters state
   *start* and the first `HelloRequest` is sent.
4. `bft::connect` (`bft.hpp:1543-1547`, `:1613-1635`): if BFT is active, send
   the stored best `ViewChangeMessage` of every producer.

Receives are processed one at a time on the chain thread; sends are queued per
socket and the block sender waits for each write to complete before sending
the next block (`send_handler`, `blocknet.hpp:390-398`).

### 4.6 Synchronization state machine

Per connection (`blocknet.hpp:174-214`): `Start{hello, hello_sent, common}`,
`SendFastForward{blockNum}`, `ReceiveFastForward{LightHeaderState}`,
`SendSnapshot{blockId, sender}`, `ReceiveSnapshot{loader}`,
`Ready{last_sent, last_received}`. `doc/src/specifications/blockchain/
synchronization.md` describes the intent; the code is authoritative.

**Finding a common block** (`blocknet.hpp:412-533`):

- Each side sends a stream of `HelloRequest`s starting at its head and walking
  back one block per message (each sent when the previous write completes),
  with `committed = (num <= commit_index)`. The first committed id ends the
  stream. A node with no chain sends `{id: 0…0, num: 1}` **[inferred from the
  initial `BlockHeaderState`, `ForkDb.hpp:317-321`: block number 1, zero id]**.
- On receiving a hello (`recv(HelloRequest)`, `:457-533`), while still in
  *start* with no common block:
  - If it is committed and below this node's log start: switch to
    *SendFastForward* (the peer needs a snapshot).
  - Skip own hellos the peer cannot have: if own pending hello is above
    `peer.num + hello_sent`, jump it down to the peer's height.
  - Zero id: common = `{0, 1}` (sync from genesis).
  - Known block state: common = its ancestor in this node's best chain.
  - Known by number in the block log: common = that id.
  - Committed, not above this node's commit index, but a different id: throw
    "No common block found" (disconnect).
  - Committed and ahead of this node: remember it as common but do not become
    ready (the peer will send).
  - Unknown and not committed: wait for the next hello.
  - Once a common block is known and this node has sent its own committed
    hello, the connection becomes *Ready* with `last_sent = last_received =
    common`.
- A fork switch during *start* re-bases the pending hello and the common block
  onto the new best chain (`on_fork_switch`, `:1025-1046`).

**Ready: sending blocks** (`:1007-1020`, `:1025-1073`): while
`last_sent.num != head.num`, send `BlockMessage` for the best-chain block at
`last_sent.num + 1`, one at a time. After each, `post_send_block` flushes any
messages that were waiting for the peer to have that block (4.8) and, under
BFT, re-sends the stored prepares and commits for it (`bft.hpp:1452-1466`). On a
fork switch `last_sent` backs up to its ancestor in the new best chain, or
forward to the best-chain ancestor of `last_received` if that is higher, so a
block is never echoed to the peer that sent it.

**Ready: receiving blocks** (`recv(BlockMessage)`, `:1093-1115`;
`ForkDb::insert`, `ForkDb.hpp:831-881`):

1. Ignore a block at or below the commit index, or already known.
2. The parent's header state must exist, else the block is dropped ("parent is
   missing").
3. Verify the block signature against the parent's next-producer claim and
   auth state; failure throws (disconnect).
4. Create the header state (producer schedule transitions, auth-state update
   from `authCode`).
5. `on_accept_block_header`: CFT (`cft.hpp:259-289`) updates the term, restarts
   the election timer and makes the block named by `commitNum` the subtree
   root; BFT (`bft.hpp:1516-1541`) checks the leader and the irreversibility
   proof. A throw here erases the block and disconnects.
6. `update_last_received`; a first block received in *start* moves the
   connection straight to *Ready*.
7. `switch_fork` (`:1135-1149`): choose the best head (2.9), execute any
   unexecuted blocks on the path, set head, then `on_fork_switch` (peers,
   consensus) and garbage collection.

A node receives a block only if the peer believes it has the parent, so a
receiver never requests anything: there are no request messages for blocks.

**Fast forward and snapshot** (`:535-587`, `:1193-1386`,
`ForkDb.hpp:539-812`, `:1306-1447`):

- Sender, in *SendFastForward*: repeatedly find the next block after `blockNum`
  that starts, commits or ends a consensus change (`ConsensusChangeRow`s,
  `get_next_light_header_num`), up to the last signed snapshot, and send it as
  a `BlockHeaderMessage` (transactions stripped, signature and
  `auxConsensusData` kept). Then *SendSnapshot*: `SnapshotPartMessage`s of
  about 1 MiB (`SnapshotSender::next`, `ForkDb.hpp:769-811`: `service` then
  `native`, contiguous key ranges `[lowKey, highKey)` with an empty `highKey`
  meaning the end), then `SnapshotVerifyMessage`, then *Ready* at the snapshot
  block.
- Receiver: a `BlockHeaderMessage` above the commit index starts
  *ReceiveFastForward* with a `LightHeaderState` at the committed block. Each
  header must have `consensusState == sha256(state)`; a header ending joint
  consensus is verified by the consensus algorithm (`light_verify`: CFT checks
  the block signature, `cft.hpp:602-624`; BFT checks the `BlockConfirm` against
  both producer sets, `bft.hpp:1636-1669`); headers are stored in the block
  log. A `SnapshotPartMessage` starts *ReceiveSnapshot*; ranges must not
  overlap ("Snapshot parts overlap") and only `service` and `native` are
  accepted. `SnapshotVerifyMessage`: signatures must be from the snapshot
  block's producers in ascending account order, at least the weak threshold;
  both key ranges must be complete; the recomputed `StateChecksum` must equal
  the signed one; the status row's head id must equal the snapshot id. Then the
  snapshot becomes head and commit index, the block log start moves
  (`LogTruncateRow`), and every other peer connection is adjusted
  (`adjust_peer_for_snapshot`, `blocknet.hpp:1246-1315`).

### 4.7 Consensus state machines

Node state (`blocknet.hpp:225-233`): `unknown`, `follower`, `candidate`,
`leader`, `nonvoting`, `shutdown`. Invariant: there is a pending block exactly
when the state is `leader`.

**Block production** (`start_leader`, `blocknet.hpp:739-804`): block time =
`max(head time (truncated to seconds) + 1 s, now floored to 1 s)`; the block is
finished when the timer reaches block time + 1 s. Transactions come from the
subjective `nextTransaction` callback one at a time (`:933-988`); a transaction
that does not fit is held for the next block; one whose code is not compiled
is deferred. After `finish_block`: start the next block first, then update
producers, `on_produce_block`, `on_fork_switch`, gc.

**CFT** (`cft.hpp`), per `doc/src/specifications/blockchain/peer-consensus/
cft.md`:

- Follower → candidate on election timeout: random in `[T, 2T]`, `T` adaptive
  starting at 3 s, ×1.5 on expiry while a quorum is reachable, capped at 5 min
  (`:404-451`, `auto_timeout.hpp`). A sole producer skips the wait.
- `request_vote` (`:452-484`): `term += 1`, vote for self, multicast
  `RequestVoteRequest{term, self, head.blockNum, head.term, key}` to producers.
- On `RequestVoteRequest` (`:513-560`): ignore unless the signer is a current
  or next producer; adopt a higher term; a follower grants if
  `request.term >= current_term`, it has not voted for another candidate this
  term, and the candidate's `(last_log_term, last_log_index)` is `>=` its own
  `(head.term, head.blockNum)`. It always answers, to the candidate only, with
  `RequestVoteResponse{current_term, candidate, self, granted, key}`.
- On `RequestVoteResponse` (`:561-586`): count distinct voters per producer
  group; become leader when group 0 has **more than half** and, in joint
  consensus, group 1 has reached its threshold (`check_votes`, `:369-386`).
- Any message or block header with a higher term: adopt it, clear the vote, a
  leader steps down (`update_term`, `:344-368`).
- Follower on a new head in the current term above the commit index: send
  `ConfirmMessage{term, self, head.blockNum, key}` to the block's producer
  (`on_fork_switch`, `:236-256`).
- Leader on `ConfirmMessage` (`:486-512`): the block at `head_num` must exist
  in its chain with that term; update the follower's match index; the commit
  index is the threshold-th highest match index, the minimum over both groups
  in joint consensus (`update_match_index`, `:307-342`).
- Every node: on executing a CFT block, `commit(header.commitNum)`
  (`:298-305`). The leader's commit index travels in the next block's header.

**BFT** (`bft.hpp`), per `peer-consensus/bft.md`:

- Leader of term `t` = producer at sorted index `t % n` (`:417-443`). A block
  whose producer is not the leader of its own term is invalid.
- Views (`producer_views[2]`, one entry per producer per group: the highest
  term seen and the best `ViewChangeMessage`).
  - `ViewChangeMessage` ordering for one producer (`compare_view_change`,
    `:1020-1037`): higher term wins; same term: for the leader of that term a
    *better* `(best_prepared_term, best_prepared)` wins, for anyone else a
    *worse* one wins.
  - On a new or better view change (`recv`, `:1582-1597`): store it,
    `check_view_change_threshold` (jump to the term that more than one third
    are already at or beyond, skipping terms whose leaders have moved on,
    `:1168-1196`), `set_root`, `switch_fork`, and **re-broadcast it to all
    peers**.
  - A term is *ready* (`get_subtree_from_leader`, `:576-648`) when the leader's
    view change for it is known, its `best_prepared` block is known (or is the
    zero id, or is already in the committed chain), its prepares verify
    (`validate_view_change`, `:738-778`), and a threshold of each group has a
    view change for this term whose `best_prepared` is not better than the
    leader's. Only then may a producer prepare or commit, and only then does
    the leader produce.
  - `set_root` (`:804-859`): the fork-choice subtree is the leader's
    `best_prepared` if the term is ready, else the best block this node has
    seen prepared (or the committed block).
  - View-change timer (`start_timer`, `:545-568`): 10 s, ×1.5 each time it
    expires without a block committed in the term; restarted when a block
    commits. It only runs once a threshold of producers are in the current
    term (`maybe_start_timer`, `:1153-1166`). On expiry `increase_view`
    (`:993-1002`): advance only if a threshold are already at the current term.
  - `sync_current_term` (`:916-951`): sign and multicast own view change;
    retry every 30 s while it could not be signed.
  - `RequestViewMessage`: reply with all stored view changes; sent whenever
    the producer set changes.
- Prepare / commit:
  - After producing or accepting a block, `can_prepare` (`:1215-1241`): state
    leader or follower; block's producers are BFT; block term = current term;
    term ready; not a forbidden fork (`is_forbidden_fork`, `:1198-1212`: a
    block that conflicts with the best block this node has confirmed, in a
    term not higher than that block's); CFT-only joint producers do not
    prepare. Then sign and multicast `PrepareMessage` to producers
    (`do_prepare`, `:1279-1302`).
  - On the threshold-th prepare for a block (`on_prepare`, `:1259-1278`):
    record it as best prepared (and adopt its term); if `can_commit`, sign and
    multicast `CommitMessage`.
  - On the threshold-th commit (`on_commit`, `:1349-1373`): store the
    `BlockConfirm` as block data; if the block is in the best chain, commit
    it; otherwise check it is not a consensus failure (`verify_commit`) and
    make it the subtree root.
  - Thresholds in joint consensus (`block_info::confirm`, `:267-300`): group 0
    always; group 1 for commits always, for prepares only if group 1 is BFT.
  - A received prepare or commit also updates the sender's view to the
    block's term (`do_view_change`).
- `auxConsensusData` of a block = the stored `BlockConfirm` of the block named
  by its `commitNum` (`makeBlockData`, `:1397-1411`), verified by receivers
  (`validate_aux_consensus_data`, `:1468-1514`) and used to advance commit
  without the individual commit messages.

**Joint consensus** (`peer-consensus/joint-consensus.md`): handled in the code
above by the two producer groups (`active_producers[0]`, `[1]`); `set_producers`
in each algorithm (`cft.hpp:122-221`, `bft.hpp:452-543`) resets state on a
change of algorithm or membership.

### 4.8 Routing

`shortest_path_routing.hpp`. Only producers are destinations; every other node
is a router.

- `RouteUpdateMessage{producer, seqno, metric, router}`: ignored for self and
  for non-producers. Otherwise stored per `(producer, router, peer)`; the best
  *feasible* route per producer is selected (feasible: metric infinite, no
  source entry, or `(seqno newer) or (same seqno and smaller metric)` than the
  source table's entry; `Feasibility`, `:64-72`, `isFeasible`, `:385-397`) and
  advertised to all neighbours with metric + 1. `0xffff` is infinite. Sequence
  numbers are 16-bit and compared cyclically (`:21-38`).
- Losing the last feasible route: advertise a retraction (infinite metric) and
  multicast `RouteSeqnoRequest{producer, known seqno + 1}` (`:449-489`).
- `RouteSeqnoRequest` (`:560-576`, `:665-707`): answer if a route with a
  sufficient seqno is known; if it is about this node, increment own seqno (at
  most once per second) and re-advertise; else forward with `ttl - 1` toward
  the producer, once per `(producer, seqno)` per 30 s.
- `RequestRoutesMessage`: reply with all selected routes. Sent to all peers
  whenever the producer set changes (`on_producer_change`, `:341-384`).
- `RoutingEnvelope{destination, data}` (`:597-642`): if for this node, handle
  `data` as a received message from that peer. Otherwise decode `data`; if its
  type has a `validate_message` (the consensus messages 35–40, 42; today all
  "TODO: actual validation") forward it along the selected route, for messages
  tied to a block only once the next hop has that block; other types are
  dropped with a "Wrong message type" warning.
- **Deferred delivery** (`send_after_block`, `:269-289`): a message about block
  `B` is held until `peer_has_block(peer, B)` (`blocknet.hpp:1156-1177`: `B` is
  in the best chain at or below `last_sent`, or an ancestor of
  `last_received`), and flushed by `on_peer_block` when the block is sent. This
  is what guarantees a prepare, commit or state checksum never arrives before
  its block on a direct link.
- Broadcast forms: `multicast(msg)` to every neighbour (view changes, route
  updates, `RequestView`); `multicast(blockId, msg)` to every neighbour after
  the block (state checksums); `multicast_producers(msg)` = one envelope per
  known producer route (votes, wasm producer messages);
  `multicast_producers(blockId, msg)` the same after the block (prepares,
  commits); `sendto(producer, msg)` one envelope (confirms, vote responses).
- `routerId` is a random `u64` chosen at every start (`:204-214`).

### 4.9 The producer multicast socket

Socket fd 0 (`SocketRow::producer_multicast`) lets services send to all
producers: a `socketSend` on it becomes a signed `WasmProducerMessage` to each
producer (`blocknet.hpp:256-280`); a received one is delivered to
`x-http::recv` on fd 0 (`:1388-1399`, `ForkDb.hpp:2122-2156`). The transaction
queue (`r-transact`) uses it to forward pending transactions between
producers. A node that never produces can drop received ones.

---

## 5. Work breakdown

### 5.1 Crate layout

Under `rust/`, mirroring the C++ library boundaries (`libraries/psibase/common`
→ `psibase`; `libraries/psibase/native` → `psinode-native` plus the three parts
of it that are separable and heavy; `libraries/net` → `psinode-net`;
`libraries/psibase_http` → `psinode-http`; `programs/*` → binaries).

| Crate | Mirrors | Contents |
|---|---|---|
| `rust/psibase` (existing) | `libraries/psibase/common` | Protocol types shared with services. Gains modules `merkle`, `kv_merkle`, `block_id`, `header_validation`, `snapshot`, and the missing native tables. |
| `rust/psinode-admission` (separate effort) | `PsizamPolicy.{hpp,cpp}` + psizam's parser | `admit(code, &VMOptions, vm_version, allow_local) -> Result<Admission{costs, entry_points}>`, ceilings, host-function table check. |
| `rust/psinode-storage` | `storage.hpp`, `psitriStorage.cpp` | `Database`, `ReadSession`, `WriteSession`, `OwnedWriter`, `Delta`, `CacheRoot`, `SharedRoot` over `psitri::big_engine`. |
| `rust/psinode-vm` | `VmEngine.*`, `ExecutionContextWasmtime.cpp`, `WasmtimeHost.hpp`, `NativeAot*`, the psizam shim | Engines, module cache, artifact store, metered compile, instance, stack budget, interrupter. Generic over a host-state type; knows nothing about the chain. |
| `rust/psinode-native` | the rest of `libraries/psibase/native` | Modules: `db` (`usePsitri.cpp`), `bucket_set`, `native_functions`, `context::{system, block, transaction, action, execution}`, `wasm_cache` (the compile policy), `watchdog`, `accounting`, `fork_db`, `prover` (trait, `Compound`, `Fixed`, `Checked`, `Verify`), `socket`, `run_queue`, `ui_events`, `event_indexer`, `usage`, `mount`, `file_store`, `secrets`, `config_file`, `log`. |
| `rust/psinode-prover` | `OpenSSLProver`, `PKCS11Prover`, `pkcs11.*` | Software signer (reusing `psibase::crypto`), PKCS #11 signer (C binding). |
| `rust/psinode-net` | `libraries/net` | `messages`, `serializer`, `peer_manager`, `routing::{base, shortest_path}`, `blocknet`, `cft`, `bft`, timers. Generic over a `Chain` trait so the C++ test structure (mock routing, mock timers) carries over. |
| `rust/psinode-http` | `libraries/psibase_http` | hyper server, sessions, native endpoints, `HttpSocket`, `WebSocket`, client (`send_request`), log stream. |
| `rust/psinode` | `programs/psinode` | The binary: options, config, `run`, `init` (local packages). Built as `psinode-rs` until one implementation is chosen, so both can be installed side by side. |
| `rust/psitest` | `programs/psitest` | The tester binary (`psitest-rs`). |
| `rust/psinode-difftest` | (new) | Fixture capture, `p2p-tap`, `ws-relay`, `psinode-replay`, `state-dump`, comparison drivers. Test tooling only. |

Design patterns to carry over, because a reader of the C++ will look for them:
`SystemContext` → `BlockContext` → `TransactionContext` → `ActionContext` →
`ExecutionContext` keep their names and ownership; `Database::Session` becomes a
guard type with `commit` / `write_revision` and abort on drop; `psibase::finally`
becomes scope guards; the CRTP mixin `node<Link, Routing, Consensus, Chain>`
becomes traits with one concrete `Node`; the engine seam (`vm::Engine`) is kept
as a trait with one implementation, because `psitest` and the tests substitute
it. C++ exceptions become `Result` with one error enum that keeps the
distinctions the C++ makes by exception type: `Timeout`, `Deferred`,
`ServiceAbort`, `Cancelled`, `StorageFull`, `ConsensusFailure`, and `Other`.

### 5.2 Milestones

- **M0, offline replay.** A command-line tool replays a block log captured from
  a C++ node from genesis and ends with a byte-identical `service` and `native`
  state. No network, no HTTP, no subjective services.
- **M1, first milestone: "the Rust node syncs a chain from a C++ node and
  verifies every block."** A long-running process connects out to a C++ node,
  follows the chain live, and cross-checks signed state checksums.
- **M2, HTTP and queries.** The same HTTP interface, local services, incoming
  and service-initiated peer connections, serving blocks to peers.
- **M3, production.** Single-producer block production, transaction admission.
- **M4, consensus participation.** CFT and BFT as a voting producer, joint
  consensus.
- **M5, snapshots.** State signatures, snapshot send and receive over p2p.
- **M6, `psitest`.**

Smallest path to M1: **T00 → {T01, T02, T03, T04, T05, T07} → T08 → T09 → T10 →
T11 → T12 → T13 (M0) → T14 → {T15, T16} → T17 (M1).** Nothing else is needed.

### 5.3 Dependency graph

```
T00 fixtures ──────────────────────────────────────────────┐ (every acceptance test)
T01 types ─┬─ T02 hashing ─┬───────────────┐
           ├─ T05 messages ┼────────────┐  │
T03 storage ── T08 db ─────┤            │  │
T04 vm ─┬──────────────────┤            │  │
T07 admission contract ────┴─ T09 native fns ─ T10 contexts ─ T11 block ─ T12 auth/verify ─ T13 replay [M0]
                                                                                   │
                                           T15 p2p link ──┐                T14 fork db
                                                          ├─ T16 sync ─ T17 node [M1]
                                           T05 ───────────┘
after M1:
T18 sockets/subjective/runqueue ─ T19 http + local services ─ T20 p2p via services [M2]
T22 log/config ─────────────────────────────────────────────┘
T21 provers ─ T23 production [M3] ─┬─ T24 CFT ─┐
                                   └─ T25 BFT ─┴─ [M4] ─ T26 snapshots [M5]
T27 ui events, T28 usage/metrics, T29 files: after T19, independent of each other
T30 psitest [M6]: after T11 and T18
T31 mixed-network CI: grows with every milestone
T32 multi-threaded queries and WebSockets: after T19 and T20
```

Parallel groups: {T00, T01, T03, T04} can start on day one with no inputs from
each other. T02, T05 and T07 need only T01. T15 needs only T05. After M0, T14
and T15 are independent. After M1, {T18 → T19 → T20}, {T21}, {T22}, {T30 once
T18 lands} are independent tracks; T24 and T25 are independent of each other
given T23.

### 5.4 Tasks

Each task lists what it ports, what it creates, what it needs, and a
**differential acceptance test** that runs unattended against artifacts made by
the C++ binaries (section 6). "Fixture Fn" refers to 6.3. Task numbers are
identifiers, not a count: there is no T06.

---

**T00. Fixture capture and reference corpus.** *(no inputs; start first)*

- Scope: scripts and small Rust tools that drive the existing C++ binaries to
  produce the fixtures every other task tests against, and a parser for the
  snapshot file format (the format is `u32 db, u32 len, key, u32 len, value`
  rows; 2.10). No node code.
- Creates: `rust/psinode-difftest` with `capture-chain` (boot, load, stop,
  `create-snapshot --blocks`), `p2p-tap` (a minimal WebSocket client that
  performs the `/p2p` handshake of 4.1, sends `InitMessage` and a zero
  `HelloRequest`, and records every frame), `ws-relay` (sits between two C++
  nodes and records both directions), `snapshot-file` (reader / writer).
- Inputs: the build tree binaries; `programs/psinode/tests/psinode.py`.
- Acceptance: running `capture-chain` twice on a fresh directory yields
  fixtures F1 to F4 in which (a) `snapshot-file` parses every row and
  re-serializes the file byte-identically, (b) `p2p-tap`'s recording contains
  one `BlockMessage` per block from 2 to the head, and (c) for every block in
  F1, `block[n+1].header.previous` equals the id that T02 will compute; until
  T02 exists, (c) is checked with a 20-line Python function using
  `hashlib` and the PSIO Python package the existing tests already use
  (`programs/psinode/CMakeLists.txt:66-67`).

**T01. Protocol types: audit and completion.** *(no inputs)*

- Scope: make `rust/psibase` define every objective type of 2.2, 2.8 and 2.10
  with public fields, add the missing tables (3.2, 3.3), separate
  `BlockHeaderWasmConfig` from `WasmConfigRow`, add `ServiceMethod`,
  `VerifyArgs`, `ProcessTransactionArgs`, `SnapshotRow` items,
  `ConsensusChangeRow`, key constructors for every table.
- Ports: `common/include/psibase/block.hpp`, `nativeTables.hpp`,
  `src/nativeTables.cpp`, `db.hpp`, `SnapshotHeader.hpp`, `serviceEntry.hpp`,
  `SocketInfo.hpp`, `usage.hpp` (types only), `UiEvent.hpp` (types only).
- Acceptance: for every row in fixture F1, decode the value as the type its
  key says it is (table number for `native`; `Block` for `blockLog`) under
  `validate_strict`, re-encode, and require byte equality; do the same for the
  key (decode the key tuple, re-encode). Every `native` table present in a
  booted `DevDefault` chain must be covered, and the test fails if it meets a
  table number it has no type for. Plus: the PSSZ schema hash or schema JSON of
  each Rust type equals the one in the service schema JSON files the C++ build
  emits (`<build>/*-schema.json`) where the type appears there.

**T02. Hashing.** *(needs T01)*

- Scope: block id, `TransactionInfo`, `Merkle`, `KvMerkle`, the two signature
  preimages, `getBlockNum`.
- Ports: `block.hpp:400-469`, `common/src/block.cpp`, `crypto.hpp`,
  `src/crypto.cpp:66-101`, `KvMerkle.hpp`, `src/KvMerkle.cpp`.
- Creates: `psibase::{block_id, merkle, kv_merkle}`.
- Acceptance, all from F1 with no C++ tool: (a) for every consecutive pair of
  blocks, `block_id(block[n].header) == block[n+1].header.previous`; (b) for
  every block, the Merkle root of its transactions equals
  `header.trxMerkleRoot`; (c) `KvMerkle` over the file's `service` rows and
  over its `native` rows equals the `StateChecksum` in the file's footer;
  (d) `sha256(pssz(StatusRow.consensus))` equals the head block's
  `consensusState`; (e) a property test: `KvMerkle` over random key sets
  (including empty key, keys that are prefixes of others, 0x00 and 0xff runs)
  equals a naive recursive definition written from the comment at
  `KvMerkle.hpp:11-21`.

**T03. Storage adapter.** *(no inputs beyond the psitri Rust crate)*

- Scope: the `storage` boundary of 1.1 with the exact read semantics of
  `psitriStorage.cpp:560-650` (`get`, `get_greater_equal` = lower bound,
  `get_less_than` = predecessor of lower bound or last, `get_max` = last key
  with the prefix via the prefix upper bound, `is_empty`), root lists, the
  three engine roots, deltas with nested marks and merged reads
  (`:650-840`), `apply` in key order, storage-full reporting, durability
  levels, the identity sidecar.
- Ports: `storage.hpp`, `psitriStorage.cpp`.
- Acceptance: port `libraries/psibase/native/tests/storage/storage_contract.cpp`
  (630 lines), `identity_io_contract.cpp`, `serialized_contract.cpp` and the
  storage part of `PsitriDatabaseTests.cpp` as Rust tests with the same
  assertions. Differential part: a model test that applies the same random
  sequence of `upsert / remove / delta put / delta erase / save / restore /
  apply / seek` to the adapter and to a `BTreeMap` model and compares every
  read. On-disk compatibility with the C++ store is tested separately and may
  fail without blocking (R3): open a store written by C++ `psinode` and compare
  `get_greater_equal` iteration of every root with fixture F1.

**T04. wasmtime engine.** *(no inputs)*

- Scope: everything in 1.4 that is not chain policy: the engine configuration
  of `lib.rs:224-353` reproduced option for option against the same fork
  revision; metered compile with the costs custom section; deferred start;
  entry-point discovery and signature check; store limits; the dedicated
  256 MiB native stack; epoch interrupter; pooled and unpooled engines with
  fallback; serialize / deserialize; module LRU; artifact store with a key that
  includes an implementation tag distinct from the C++ one; refused-code set.
- Ports: `psizam/wasmtime/shim/src/{lib.rs, stack_meter.rs}` (lift),
  `psizam/include/psizam/wasmtime_backend.hpp` (the wrapper semantics),
  `ExecutionContextWasmtime.cpp:39-506`, `WasmtimeHost.hpp`, `NativeAot*.cpp`.
- Acceptance: (a) run the `.wat` fixtures the C++ tests use
  (`libraries/psibase/native/tests/vm-consensus-*.wat`, `psizam-*.wat`) and
  assert the outcomes `VmConsensusTests.cpp` and `PsizamTests.cpp` assert for
  them (NaN bit patterns, relaxed-SIMD results under both profiles, traps,
  table and memory limits, re-entry). (b) Stack parity: for each service wasm
  in the build tree and a generated family of recursive modules, with costs
  from the C++ admission (dumped once by T07's helper), find the smallest
  budget at which a fixed entry call succeeds, and require the same number
  from the C++ node (obtained by binary search over `max_stack_bytes` with
  `psitest`; the C++ test "byte budget ends recursion before the native stack
  can" in psizam is the model). (c) Interruption: an infinite loop is stopped
  within 50 ms of firing the interrupter, on every engine variant.

**T05. Network message codec.** *(needs T01)*

- Scope: every message of 4.4 as a Rust type, the `[type][PSSZ]` framing,
  `SignedMessage<T>` keeping the signed bytes verbatim, preimage construction,
  the dispatch table with the error behaviour of 4.2, `to_string` forms used in
  logs.
- Ports: `message_serializer.hpp`, `SignedMessage.hpp`, `routing_base.hpp`
  (dispatch only), the message structs in `blocknet.hpp`, `cft.hpp`, `bft.hpp`,
  `shortest_path_routing.hpp`, and the four service messages in `XPeers.cpp`.
- Creates: `psinode-net::{messages, serializer}`.
- Acceptance: decode and re-encode every frame in fixture F2 (which must
  include captures from a CFT cluster, a BFT cluster, a joint-consensus
  transition and a snapshot transfer; 6.3) and require byte identity; the test
  fails if any message type of 4.4 other than 2 never occurs in the corpus.
  For signed messages, also rebuild `CommitMessage` / `PrepareMessage` from
  `(block_id, producer, claim)` and require equality with the captured `data`
  bytes (the reconstruction rule of 2.9).

**T07. Admission contract.** *(needs the external `psinode-admission`; T01)*

- Scope: not the parser. The glue and the proof that the Rust admission agrees
  with the C++ one: the host-function table (1.3) as data, `VMOptions`
  ceilings, float-profile mapping, the call sites (`admitCode`,
  `admitStoredCode`, genesis, pre-compile).
- Ports: `NativeHostFunctions.hpp`, `PsizamPolicy.hpp:39-59`, `:175-287`,
  `PsizamPolicy.cpp:110-121`, `:174-195`, `:545-655`.
- Acceptance: (a) a one-off C++ helper built from
  `libraries/psibase/native/tests/VmAdmissionFuzz.cpp` (which already links the
  policy and prints measures) prints, for a module, `accept` or the error, the
  per-function costs and the entry-point indices; (b) over every `.wasm` in the
  build tree (579 modules per `PsizamPolicy.hpp:157`), psizam's admission
  corpus (`tests/run_vm_admission_corpus.py`), and the generated limit families
  (`gen_compile_cost_modules.py`), the Rust admission returns the same decision
  and, when accepted, the identical cost vector and entry points; (c) the
  host-function table printed by the helper equals the Rust table.

**T08. Database layer.** *(needs T03, T01)*

- Scope: `Revision`, `SharedDatabase` (head, revision by id,
  `removeRevisions`, subjective publication, callbacks), `Database` (read and
  nested write sessions over deltas, fold, `writeRevision`,
  `getModifiedRevision`, `prevAuthServices`, `temporary`), and the `kv*Raw`
  semantics including `matchKeySize`. Subjective sections may be stubbed to
  "always empty" for M0 and completed in T18.
- Ports: `db.hpp`, `usePsitri.cpp`.
- Acceptance: port the database half of `PsitriDatabaseTests.cpp` (1,250
  lines). Differential: load fixture F1's `service` and `native` rows into a
  revision, iterate each with `kvGreaterEqualRaw` exactly as
  `BuildStateChecksum::hash` does (`ForkDb.hpp:283-297`) and require the
  footer's checksum; nested-session test: random interleavings of
  `startWrite / commit / abort / put / remove / read` against a model.

**T09. Native functions, objective set.** *(needs T04, T07, T08)*

- Scope: `getResult`, `getKey`, `writeConsole`, `abortMessage`,
  `setMaxCpuTime`, `getCurrentAction`, `call`, `setRetval`, `kvOpen`,
  `kvOpenAt`, `kvClose`, `exportHandles`, `importHandles`, `kvPut`,
  `kvRemove`, `kvGet`, `kvGreaterEqual`, `kvLessThan`, `kvMax`, `emitEvent`,
  with `kvNotify`, the constrained-write checks of 2.8 and the handle rules.
  The subjective functions exist and fail with their "deterministic context"
  errors; `checkout/commit/abortSubjective` operate on the T08 stub.
- Ports: `NativeFunctions.cpp:25-1150`, `:1218-1229`, `BucketSet.cpp`.
- Acceptance: unit level: a table-driven test built from section 2.6, one case
  per check, in order, asserting which error fires first. Differential level
  is T13 (replay) on a chain that includes the native test services (6.3,
  workload W2), since the C++ node's behaviour is only observable through
  blocks at this stage.

**T10. Transaction, action and execution contexts.** *(needs T09)*

- Scope: `TransactionContext` (`execTransaction`, genesis action,
  `execProcessTransaction`, `execVerifyProof`, `execNonTrxAction`,
  `execCalledAction` with run-mode flags and subjective-data replay,
  `getExecutionContext` with the memory-slot rule, abort state),
  `ActionContext`, `ExecutionContext` (`getCode`, lazy instantiate, `run`,
  stack hand-off, `onTransferControl`, sudo rule), `setCode`. The watchdog is a
  no-op on the replay path; the compile policy is "compile here".
- Ports: `TransactionContext.{hpp,cpp}`, `ActionContext.hpp`,
  `ExecutionContext.hpp` (interface), `ExecutionContextWasmtime.cpp:515-934`,
  `setCode` in `VmEngine.cpp`.
- Acceptance: T13. Plus a focused test: replay, in isolation, each transaction
  of fixture F1 that carries `subjectiveData` and assert all entries are
  consumed.

**T11. BlockContext, validation path.** *(needs T10, T02)*

- Scope: `start` (both forms), `execAllInBlock` / `replayTransaction` /
  `exec`, `checkBlockSize`, event counters, `makeTransactionMerkle`,
  `updateAuthServices`, `writeRevision` with a `FixedProver`, `callOnBlock` and
  `callOnTransaction` as no-ops when no notify row exists (they cannot change
  objective state; they are completed in T18).
- Ports: `BlockContext.{hpp,cpp}` except `callNextTransaction`, `callRun`,
  `callTimer`, the production helpers and the UI-event plumbing.
- Acceptance: T13.

**T12. Auth state, verify mode, header validation.** *(needs T11)*

- Scope: `VerifyProver`, `DbMode::verify`, `verifyProof` including the
  "subjective service" rejection, `BlockAuthState`, `headerValidation`,
  `BlockHeaderState` (producer schedule transitions, `getNextProducerClaim`,
  `getAuthRevision`), `ProducerSet`, `validateBlockSignature`,
  `validateTransactionSignatures` (with preverify tokens always absent at this
  stage).
- Ports: `VerifyProver.*`, `Prover.*`, `headerValidation.hpp`,
  `ForkDb.hpp:26-537`, `:1156-1189`.
- Acceptance: over fixture F1 (workload W3: signed transactions with both key
  types, producer key changes, verify-service upgrades): every block signature
  and every transaction proof verifies; and a mutation test: flipping one bit
  of any signature, of the signed bytes, or of the producer name makes exactly
  that check fail.

**T13. Offline replay tool. (M0)** *(needs T08–T12)*

- Scope: `psinode-replay <snapshot-with-blocks>`: start from an empty store,
  apply blocks 2..N from the file exactly as `ForkDb::execute_block` does, and
  compare.
- Creates: `psinode-difftest::replay`.
- Acceptance (the M0 gate), for each fixture chain: (a) after every block the
  computed block id equals the next block's `previous` (and the last equals
  the status row's head id in the file); (b) after the last block, a dump of
  `service` and `native` in key order is **byte-identical** to the rows in the
  file, and the `KvMerkle` roots equal the footer; (c) for checkpointed
  fixtures (several snapshot files of one chain at increasing heights, 6.3),
  the same holds at every checkpoint, which localizes a divergence to a block
  range; (d) every `StateChecksumMessage` in the matching p2p capture F2 equals
  the checksum the replay computes at that block.

**T14. Fork database, validation side.** *(needs T12)*

- Scope: `ForkDb` without production: constructor (reload `[irreversible,
  head]` from the store), `insert`, `erase`, `get*`, `set_subtree`,
  `blacklist_subtree`, `async_switch_fork`, `trySetHead`, `execute_fork`,
  `execute_block`, `commit`, `gc`, `get_common_ancestor`, `is_ancestor`,
  `in_best_chain`, block data rows, `getProducers`, `verify` overloads,
  `on_state_signature`, `should_make_snapshot`, `snapshot_builder`,
  `verify_state_checksum`.
- Ports: `ForkDb.hpp:824-1305`, `:1502-1731`, `:1749-1967`, `:2163-2374`.
- Creates: `psinode-native::fork_db`.
- Acceptance: (a) feed the `BlockMessage`s of a capture F2 from a cluster that
  forked (6.3, workload W4: a partitioned CFT cluster that produces two
  branches and heals) in the captured order; the head after each insert and
  the final commit index must equal those of the C++ node that received the
  same stream (taken from its log lines "New head block" / "Committing block",
  which carry block ids); (b) restart test: stop after a random block, reopen,
  and require the same head, commit index and block set; (c) a block with a
  corrupted transaction is blacklisted with its descendants and the head stays
  on the last good block.

**T15. P2P link: native connector.** *(needs T05)*

- Scope: the M1 shortcut. A tokio WebSocket **client** that dials a peer URL
  (TCP, TLS with rustls, or unix socket), sends `GET /p2p` with `Host:
  x-peers.<host>` and an optional bearer token, and exposes the
  `connection_base` contract: ordered message read and write, close with a
  code. Frames with type `>= 64` are dropped (the service messages of 4.4).
  16 MiB receive limit. No server side.
- Ports: the contract of `peer_manager.hpp:25-55` and the framing of
  `websocket.cpp:95-120`; replaces, for now, `send_request.cpp` + `x-peers`.
- Acceptance: connect to a C++ node started with `p2p = on`; the C++ node's
  `x-peers` `/peers` endpoint lists the connection; frames received equal, byte
  for byte, those `p2p-tap` records from the same node at the same heights;
  the C++ node's log shows no decode error or disconnect for 10 minutes of
  idle traffic.

**T16. Sync and follower-side consensus.** *(needs T14, T15)*

- Scope: `peer_manager`; `routing_base`; `shortest_path_routing` complete (it
  is small, and a non-producer must still answer `RequestRoutes`, forward
  envelopes and never advertise itself); `blocknet`: the *start* / *ready*
  receive path, hello exchange, `update_last_received`, `switch_fork`,
  `reset_producers`, gc; the *ready* send path (so the node can also serve
  blocks, which costs nothing extra); CFT follower parts
  (`on_accept_block_header`, `on_accept_block` → `commit`), BFT follower parts
  (`on_accept_block_header` with `validate_aux_consensus_data`,
  `verifyIrreversibleSignature`, prepare / commit bookkeeping for commit
  advancement, view-change storage and re-broadcast, `set_root`), signed
  message verification, `StateChecksumMessage` handling. Timers and anything
  that *sends* a vote, prepare, commit or view change of its own are left for
  T24 / T25: the node is always `nonvoting`. Snapshot receive is T26; a
  `BlockHeaderMessage` or `SnapshotPartMessage` is logged and ignored.
- Ports: `peer_manager.hpp`, `routing_base.hpp`, `shortest_path_routing.hpp`,
  `blocknet.hpp:382-533`, `:1007-1191`, the follower subsets of `cft.hpp` and
  `bft.hpp` named above.
- Acceptance: deterministic replay of captures: feed each F2 capture (CFT, BFT,
  joint consensus, fork-and-heal) into the Rust state machine through a mock
  link and require (a) the same head and commit index after every frame as the
  C++ node that originally received it, and (b) that every frame the Rust node
  emits in response is one the C++ node also emitted to that peer in the
  capture (compared as multisets per quiescent interval, ignoring
  `routerId`). Port `libraries/net/test/test_shortest_path_routing.cpp` and
  the non-producing cases of `test_consensus.cpp`.

**T17. The node binary, first milestone. (M1)** *(needs T13, T16)*

- Scope: `psinode-rs <database> --peer <url> [--peer-token …]`: open or create
  the store, build `ForkDb`, connect out with T15, run T16, reconnect with
  back-off, log head and commit progress in the C++ log phrases the test
  harness greps for, expose one trivial status endpoint on a unix socket
  (`GET /native/admin/status`) so the Python harness can see it is up. On a
  scheduled-snapshot block that becomes irreversible it computes the state
  checksum and compares it with every `StateChecksumMessage` it has received
  for that block; a mismatch is fatal.
- Ports: the subset of `programs/psinode/main.cpp:1588-1700`, `:1948-1960`.
- Acceptance (the M1 gate), unattended, using the Python harness:
  1. **Catch-up**: a C++ node boots `DevDefault`, runs workloads W1–W3 for
     ≥ 2,000 blocks with `setSnapTime 1`; a Rust node then connects and reaches
     the C++ head; `get_block_header`-equivalent (head id and number from the
     status endpoint) equals the C++ node's.
  2. **Live follow**: both keep running under `psibase-load` for 30 minutes;
     the Rust head never lags by more than 3 blocks and never differs at equal
     height.
  3. **State**: every signed state checksum matches (no fatal mismatch), and
     at the end both nodes are stopped at the same block and their state dumps
     (C++: `psibase create-snapshot`; Rust: `state-dump`, which writes the same
     file format) are byte-identical in the `service` and `native` rows. This
     is `cross_engine.py`'s final check with a Rust validator.
  4. **Algorithms**: repeat 1–3 following a 3-producer CFT cluster, a
     4-producer BFT cluster, and a cluster that changes producers and
     algorithm while the Rust node follows (the sequence in
     `programs/psinode/tests/test_snapshot.py:14-27` without the snapshot
     steps).
  5. **Restart**: kill the Rust node with SIGKILL at a random moment ten
     times; each restart resumes and still passes 3.
  6. **Negative**: a C++ producer started with an environment that makes it
     compute differently is not available, so instead a proxy (`ws-relay` in
     mutate mode) corrupts one transaction in one block; the Rust node must
     reject that block, keep its head and disconnect the peer.

---

After M1.

**T18. Sockets, subjective execution, run queue, timers, watchdog.**
*(needs T10)*

- Scope: subjective sections in full (`usePsitri.cpp:571-1053`, the write lock
  with its same-thread refusal), `Sockets` and `SocketRow` maintenance, flags
  and close / receive locks, `SocketAutoCloseSet`, the subjective host
  functions (`clockTimeGet`, `getRandom`, `checkout/commit/abortSubjective`,
  `socketSend`, `socketSetFlags`), the `nativeSubjective` / `nativeSession`
  write checks and callbacks, `RunQueue` and the thread pool, `callRun`,
  `callTimer`, the notify callbacks, `WatchdogManager` / `Watchdog` /
  `accounting`, `BillingPause`, alternate execution contexts under `rpc` and
  `callback` modes, the log socket.
- Ports: `Socket.{hpp,cpp}`, `RunQueue.{hpp,cpp}`, `Watchdog.{hpp,cpp}`,
  `CpuAccounting.hpp`, `LogSocket.*`, the rest of `NativeFunctions.cpp`,
  `BlockContext.cpp:196-664`, `usePsitri.cpp:408-570`.
- Acceptance: port `WatchdogTests.cpp`, `storage/cpu_accounting_contract.cpp`,
  `StorageTimeoutTests.cpp`. Differential: `rust/test_subjective` and the
  subjective cases of `packages/psibase_tests` run through `psitest` on both
  implementations once T30 exists; until then, T19's HTTP differential covers
  this code.

**T19. Local services and the HTTP server. (M2, with T20 and T22)**
*(needs T18)*

- Scope: `initialize_database` (install the local packages of
  `--database-template` into `nativeSubjective` with local admission, register
  servers, run post-install requests, `init.cpp`); `x-http::startSession`; the
  hyper server: TCP, TLS (rustls; 2.12 allows differences, but certificate and
  trust-file options must behave the same), unix sockets; request translation
  (`handle_request.cpp:1003-1050`: methods, private headers, UTF-8 checks),
  `HttpSocket` and deferred replies, `autoReply` and the native endpoints of
  1.8, `sendFile` bodies, idle timeout, body limit 20 MiB, sibling-subdomain
  CORS, WebSockets for services (`x-http::recv` / `close`), the log stream,
  `socketOpen` for outgoing HTTP, listener reload on config change, graceful
  shutdown and restart through `PendingShutdownRow`.
- Ports: all of `libraries/psibase_http`, `programs/psinode/init.cpp`,
  `main.cpp:1702-1749`, `:1882-2397`.
- Acceptance: an HTTP differential harness: a C++ node and a Rust node synced
  to the same block (stop the producer first) are sent the same corpus of
  requests, built by recording every request the existing Python tests make
  (`test_psibase.py`, `test_sites.py`, `test_query.py`, `test_fetch.py`,
  `test_proxy.py`, `test_websocket.py`, `test_admin_login.py`, `test_config.py`,
  `test_timer.py`, `test_subjective.py`) plus the UI's GraphQL queries. Compare
  status code, the set of headers excluding `Server` / `Date` and volatile
  ones, and the body bytes; for WebSocket endpoints compare the message
  sequence. Then run those Python tests themselves with `--psinode` pointing at
  the Rust binary; the tests that do not need block production must pass.

**T20. Peer connections through services; serving peers.** *(needs T19, T16)*

- Scope: `enableP2P` on a service WebSocket (the `SocketRow` rewrite path),
  `onSocketP2P`, `socketOpen` for WebSocket clients, removal of the T15
  shortcut in favour of the `x-peers` flow, the producer multicast socket
  (fd 0) receive path.
- Ports: `websocket.{hpp,cpp}` P2P parts, `Socket.cpp:466-496`,
  `NativeFunctions.cpp:353-385`, `blocknet.hpp:256-280`, `:1388-1399`.
- Acceptance: `programs/psinode/tests/test_connect.py` and `test_routing.py`
  with mixed clusters: every node role in those tests is run once as Rust with
  the others C++ (the harness takes a per-node `executable`,
  `psinode.py:649`). A C++ node must be able to sync a full chain *from* a
  Rust node, ending with identical state dumps.

**T21. Provers and keys.** *(needs T01)*

- Scope: software keys (P-256, secp256k1; `--key` as `ClaimKey` JSON or WIF),
  `CompoundProver` / `CheckedProver`, PKCS #11 (C binding; module load /
  unload order, sessions, RFC 7512 URIs), `Secrets`, the key endpoints.
- Ports: `OpenSSLProver.*`, `PKCS11Prover.*`, `pkcs11.*`, `Secrets.*`,
  `main.cpp:304-345`, `:1752-1880`, `:2145-2353`.
- Acceptance: cross-verification both ways: signatures made by the Rust prover
  over random preimages are accepted by the `verify-k1`, `verify-r1` and
  `verify-br1` wasm services (run under T10), and by OpenSSL; signatures made
  by C++ `psinode` (captured block signatures in F1) verify with the Rust
  public-key code. `test_wif.py`, `test_block_signing.py` and the SoftHSM cases
  of `test_crash.py` against the Rust node. A secrets file written by one
  implementation is readable by the other.

**T22. Logging, configuration and command line.** *(no code inputs)*

- Scope: every option of 1.11 with the same names, defaults and config-file
  keys; the config file editor (comments preserved); `HostConfigRow` JSON
  (`PsinodeConfigJson`, `main.cpp:1372-1423`); the logger configuration
  language (filters, formats, sinks) to the extent the default template and
  the tests use it, with a documented list of what is not supported.
- Ports: `ConfigFile.*`, `log.*`, `main.cpp:54-300`, `:1258-1540`,
  `:2399-2830`.
- Acceptance: `test_config.py`, `test_shutdown.py`; a golden test that the Rust
  node, started on a directory with the stock `config.in`, publishes a
  `HostConfigRow.config` JSON equal (as JSON values) to the C++ node's, and
  that a config edit made through `x-admin` rewrites the file to the same text
  the C++ node writes; `psinode-rs --help` lists every option `psinode --help`
  lists.

**T23. Block production. (M3)** *(needs T19, T21)*

- Scope: `BlockContext` production path (`callStartBlock`, `pushTransaction`,
  `fits` / `fitsAlone`, `callNextTransaction`, `callPreverify`, deferral),
  `ForkDb::start_block` / `finish_block` / `pushTransaction` /
  `nextTransaction`, the `WasmCache` compile policy in full (speculative runs,
  bounds, deferral, `onCompilesFinished`), `blocknet::start_leader` /
  `process_transactions` / `push_boot`, the degenerate single-producer
  consensus path, `setMaxCpuTime` enforcement.
- Ports: `BlockContext.cpp:171-194`, `:323-488`, `:947-990`,
  `ForkDb.hpp:1733-1747`, `:1968-2110`, `VmEngine.cpp` (policy part),
  `blocknet.hpp:590-668`, `:736-988`.
- Acceptance: the roles of T17 reversed: a Rust node boots a chain
  (`psibase boot` against it), runs workloads W1–W3 under load, and a C++ node
  syncs from it and validates every block; state dumps identical; the C++ node
  logs no rejected block. Then `test_psibase.py`, `test_txqueue.py`,
  `block_size_limit.py`, `test_usage.py`'s production-dependent cases, and
  `cross_engine.py --engine cpp=… --engine rust=…` in both directions.

**T24. CFT as a producer.** *(needs T23)* — `cft.hpp` in full, `random_timer`,
`auto_timeout`. Acceptance: port `libraries/net/test/test_cft_consensus.cpp`
and the CFT cases of `test_consensus.cpp`, `test_integrated.cpp` on mock timers
and mock routing; then mixed clusters (1 Rust + 2 C++, 2 Rust + 1 C++) under
`test_routing.py`-style topologies with leader kills: the chain keeps
committing, every node ends on the same head, state dumps identical.

**T25. BFT as a producer; joint consensus. (M4, with T24)** *(needs T23)* —
`bft.hpp` in full; `set_producers` transitions of both algorithms. Acceptance:
port `test_bft_consensus.cpp` (665 lines), `bft_fuzz.cpp` and
`joint_bft_fuzz.cpp` (the fuzz harness `fuzz.hpp` drives the state machine from
a byte stream; run the same seeds through both implementations and compare the
emitted message sequences); mixed 4-node clusters with one Rust node in each
position, including a Rust leader, leader kills and a CFT→BFT→CFT transition.

**T26. Snapshots and state signatures. (M5)** *(needs T16; T23 for signing)* —
`on_state_checksum`, `SnapshotRow` handling, `LightHeaderState`,
`SnapshotLoader`, `SnapshotSender`, `get_next_light_header_num`,
`apply_snapshot`, the fast-forward states of 4.6, `LogTruncateRow`. Acceptance:
`test_snapshot.py` with Rust nodes in each role (loading a snapshot file made
by C++, serving a snapshot to a C++ node over p2p, receiving one from a C++
node); after each, state dumps identical and the node continues to follow.

**T27. UI events and the event indexer.** *(needs T19)* — `UiEvents.*`,
`EventIndexer.*`, `socketSubscribe`, `eventsRegion` / `eventsWait`,
`deferFold` / `adoptRoot`. Subjective, but user-visible. Acceptance:
`test_ui_events.py` (911 lines) and `test_tokens_live.py` against the Rust
node; and, on a pair of nodes synced to the same block, the history queries of
the `events` service return the same rows.

**T28. Usage metering, metrics, perf.** *(needs T19)* — `UsageMeter.*`,
`/native/admin/perf`, `/native/admin/metrics`. Acceptance: `test_usage.py`;
the metrics endpoint parses as OpenMetrics and exposes the same metric names.

**T29. Mounts and files.** *(needs T18)* — `Mount.*`, `FileStore.*`,
`readFile`, `file*`. Acceptance: port `MountTests.cpp`; `test_sites.py`.

**T30. `psitest`. (M6)** *(needs T11, T18)*

- Scope: the test-module engine (WASI preview 1 subset of 1.11, tester
  imports), chains in temporary and on-disk stores (`openChain` on a node
  directory), `--subst`, traces, `PSITEST_*` variables, exit codes.
- Ports: `programs/psitest/main.cpp`.
- Acceptance: run every `*-test.wasm` in the build tree (the C++ and Rust
  service test suites, `psibase-tests.wasm`) under both testers and require
  the same pass / fail result per test case and the same output up to timings;
  `programs/psitest/tests/*.wat` give the same exit status; `psibase
  create-snapshot` run with the Rust tester on a Rust node directory produces
  a file byte-identical to `state-dump`'s, and `load-snapshot` of a C++-made
  file produces a directory the Rust node starts from. This is also the
  differential test for native-function behaviour and traces: the tests assert
  on return values, traces and error strings.

**T31. Mixed-network CI.** *(grows with each milestone)* — a job that builds
both nodes, runs the Python suite three ways (all C++, all Rust, alternating)
and a nightly soak: a mixed BFT cluster under `psibase-load` with random
restarts and partitions for hours, with `setSnapTime` on so that any state
divergence stops a node (2.10). Acceptance: the job exists and a deliberately
injected divergence (a test build of the Rust node that adds one to a
`kvNotify` length) is detected within the soak's first checkpoint interval.

**T32. Multi-threaded queries and WebSockets.** *(needs T19, T20; owner's
requirement of 2026-12-02: "a robust high performance multi-threaded query and
websocket system; scalability is key and using patterns that avoid as much
dynamic memory allocation as possible, as few locks as possible, and avoiding
false sharing"; "we are moving in the direction of QUIC")*

Today every request executes on the node thread between two events of the
chain, and one I/O thread moves the bytes (`rust/psinode/NOTES.md`,
"Threads"). The C++ gives each of `service-threads` a `SystemContext` and
shares the rest behind mutexes (`headMutex`, `subjectiveMutex`, the socket
table's). T32 does not port those mutexes; it is where the Rust node stops
following the C++ structure. What a service observes stays the same.

- **Shape: a thread per core that shares nothing on the request path.** Each
  of `service-threads` threads owns, for its lifetime: a current-thread
  runtime; its connections, from accept to close (one listener per thread with
  `SO_REUSEPORT` on Linux; elsewhere one acceptor that hands descriptors
  round-robin); a psitri `ReadSession`; a `SystemContext` with its wasm
  instances; its buffers. A connection never changes thread, so its state
  needs no lock and no atomic, and the context types stay as they are (`Rc`,
  `Cell`: plan R11, a context never migrates).
- **The head, without a lock.** The node thread publishes each new head (and
  the subjective revision) as an immutable revision behind one atomic pointer
  with a version counter; a service thread compares the counter with the one
  it last saw (a load of a line nobody writes between blocks) and takes a
  reference only when it changed: one reference-count update per thread per
  block, none per request. A revision is freed by the node thread after the
  last thread has moved on (each thread's "seen" version in its own
  cache-line-padded slot: an epoch scheme, no `Arc` count bounced between
  cores per request).
- **To and from the node thread: one bounded single-producer ring per
  direction per service thread.** Transactions to push, subjective writes that
  must be ordered with the chain, `socketOpen`, P2P hand-over go in;
  replies, WebSocket messages a service sends, and closes come out. No shared
  multi-producer queue, no mutex; a full ring is back-pressure (HTTP 503 or a
  paused read), never an allocation. Wake-ups are one `eventfd`/pipe write
  when the consumer is asleep, found by a flag in the consumer's own line.
- **WebSockets** belong to the thread that accepted them. A message from a
  service that runs on the node thread is one immutable reference-counted
  buffer put in the owning thread's ring; a broadcast is the same buffer in
  several rings, not a copy per socket. `socket-lag-budget` and
  `max-websockets` are enforced by the owning thread from its own counters;
  the global count is the sum of per-thread padded cells read by whoever
  needs it. Socket numbers: each thread allocates from its own block of ids,
  so the socket table needs no lock; **check first that services see nothing
  of the allocation order** (the C++ takes the lowest free id).
- **Allocation.** Per connection: one task and one read buffer, both from the
  thread's slab and returned to it. Per request, in steady state: none. The
  head is parsed in place (`httparse` does); the request the service reads is
  encoded into a thread-owned buffer that is reset, not freed; the wasm
  instance comes from the thread's pool (wasmtime's pooling allocator); the
  reply is written from the service's bytes with a vectored write. The
  acceptance below measures this with a counting allocator, so that it stays
  true.
- **False sharing.** Everything a thread writes on the request path is in its
  own allocation aligned to 128 bytes (the line size the M-series prefetcher
  works in; two x86-64 lines): ring head and tail in separate lines, counters
  and metrics per thread and summed on read, no shared statistics, no shared
  free list.
- **A query has a time limit.** Today a query that does not return stops the
  node (the C++ loses a thread). Each thread's store carries an epoch deadline
  from `http-timeout`; the reply is the service-timeout error of 1.8.
  *This changes what a client can observe compared with the C++ node, which
  has no such limit: record it in the review notes.*
- **QUIC.** Above the bytes there is one interface: a *session* (a peer, with
  its address and, later, its certificate) gives *streams* (ordered bytes in
  each direction, closed independently). HTTP/1.1 is a session with one
  stream at a time; a WebSocket is a session whose stream carries messages.
  With quinn a session is a QUIC connection and every request or socket is a
  stream of it (HTTP/3 through `h3`; services' sockets and, after the node
  protocol moves, peers as streams and datagrams), with no head-of-line
  blocking between them. Request translation, the socket table and the rings
  are written against session and stream only, so adding QUIC adds a
  transport and nothing above it. A QUIC connection is pinned to a thread by
  the connection id the server chooses (the thread's number in its first
  bits), so a migrating client still reaches the thread that has its state.
- **Targets (owner, 2026-12-03).** First: 2,000 WebSockets active at once,
  each sending and receiving about one message a second, with a stated 99th
  percentile, while the node produces its blocks on time. Then, as the check
  that nothing in the design grows with the number of sockets: 100,000 idle
  sockets held by one node, and one broadcast to all of them. The count of
  sockets is not what limits a node (servers of ordinary applications hold
  tens of thousands to a hundred thousand connections each); the messages
  are, because every one runs a service: measured 2026-12-02, the node
  answers about 2,800 read requests a second on the one thread that also
  makes blocks (`rust/psinode/PERF.md`).
- **Order of work.** Phase 0: the baseline on both nodes (idle sockets held,
  memory per socket, broadcast latency, requests per second) and what
  `x-http` and the services assume about the socket table. Phase 1: the
  shared database and revision types cross threads; the head published
  without a lock. Phase 2: read-only queries on service threads. Phase 3:
  speculative runs of pushed transactions off the node thread (the transfer
  rate measured again against the C++ node). Phase 4: WebSockets owned by
  service threads, the rings, a broadcast encoded once, the lag budget.
  Phase 5: the query time limit, shutdown, limits. Phase 6: QUIC under the
  same session and stream interface.
  *State, 2026-12-03:* phases 0 and 1 done (`rust-node-threads`); **phase 2
  done** (`rust-node-threads2`), and with it, by the owner's additions of
  that day, two kinds of thread (service threads and query workers), an
  enforced inline budget with a client hint, and phase 5's query time
  limit and shutdown for HTTP requests: `rust/psinode-http/NOTES.md`,
  "Phase 2 as built" and "Phase 2: measured". Of the acceptance list
  below, (2) and (3) are met in the form "counted, listed and held", not
  "zero": the notes say exactly what remains and whose it is.
- Not in T32: TLS for TCP (rustls, T19's remainder), the QUIC transport
  itself, moving the node protocol to QUIC.
- Acceptance: (1) every HTTP differential of T19 and the live `http` and
  `peers` phases pass unchanged with `service-threads` 1, 4 and 16;
  (2) a test with a counting global allocator: 10,000 keep-alive `GET`s of a
  service query after warm-up allocate nothing on the service thread, and a
  WebSocket echo of 10,000 messages likewise; (3) no `Mutex`/`RwLock` is
  taken on the request path: the thread-shared types used there are listed in
  the notes, and a debug build counts lock acquisitions per request and the
  test requires zero; (4) load: closed-loop clients against the Rust and the
  C++ node on the same chain, on arm64 macOS and x86-64 Linux: requests per
  second at 1, 2, 4, 8 threads (the scaling curve, not only the peak), p50 and
  p99, 10,000 idle WebSockets plus a broadcast to all of them, and all of it
  again while the node applies blocks: block time must not move with query
  load, and the p99 of queries must not move with block application beyond
  the cost of taking a new head; (5) a query that never returns is cut off
  at `http-timeout` and the thread serves the next request; (6) SIGTERM
  closes every thread's connections within the shutdown limit.

---

## 6. Obtaining test material without a human

### 6.1 The reference binaries

Reuse the existing build; do not rebuild for fixtures.

| Thing | Path |
|---|---|
| `psinode` 0.29.0, wasmtime engine | `/Users/dlarimer/psibase-cpp-reference/psinode` |
| `psitest` | `/Users/dlarimer/psibase-cpp-reference/psitest` |
| `psibase` CLI, `cargo-psibase` | `/Users/dlarimer/psibase-cpp-reference/rust/release/{psibase,cargo-psibase}` |
| Packages (`.psi`) and `index.json` | `/Users/dlarimer/psibase-cpp-reference/share/psibase/packages/` |
| Snapshot tools (wasm) | `/Users/dlarimer/psibase-cpp-reference/share/psibase/wasm/psibase-{create,load}-snapshot.wasm` |
| Config template | `/Users/dlarimer/psibase-cpp-reference/share/psibase/config.in` |
| Service wasms, test wasms, schemas | `/Users/dlarimer/psibase-cpp-reference/*.wasm`, `*-test.wasm`, `*-schema.json` |
| Native test executables | `/Users/dlarimer/psibase-cpp-reference/native/libraries/net/test/test_*`, `psibase-common-tests`, `psibase-psio-tests` |
| Source it was built from | `/Users/dlarimer/psibase-tokens` at `6e2099fdc`; dependencies under its `external/` (`psio` `88cc025`, `psitri` `72b9e71`, `psizam` `412cf0b`) |

The build tree is read-only for this work: copy `share/psibase` if a tool wants
to write beside it, and always give nodes a fresh database directory elsewhere.
`psinode` finds `share/psibase` relative to its own path
(`libraries/psibase/native/src/prefix.cpp`), so run the binary in place.

If a rebuild is ever needed: the repository builds with CMake + Ninja; the
default backend is wasmtime (`external/psizam-core.cmake:29-36`); dependency
checkouts are pinned in `cmake/PsibaseDependencies.cmake`. Building takes long
(wasi-sdk, all services, the UI packages) and is not required by any task
before T07's helper, which only needs the native test targets.

### 6.2 Booting and driving a dev chain

The Python harness in `programs/psinode/tests/` already does everything; use it
as a library rather than re-deriving the steps. Requirements:
`programs/psinode/tests/requirements.txt` and
`PYTHONPATH=<psio checkout>/python/src` (`programs/psinode/CMakeLists.txt:66-74`).

```python
# run from programs/psinode/tests
import psinode, testutil, predicates
cluster = psinode.Cluster(dir=workdir)          # psinode.py:45
a = cluster.make_node('a', executable=PSINODE)  # psinode.py:62, :649
a.psibase = PSIBASE_CLI
a.boot(packages=['DevDefault'])                 # psinode.py:794 → `psibase boot`
a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})
key = a.post('/native/admin/keys', service='x-admin',
             json={"service": psinode.verifier_for_key_type("secp256k1")}).json()[0]
a.set_producers([{"name": a.producer, "auth": key}], algorithm='cft')
a.push_action('transact', 'transact', 'setSnapTime', {"seconds": 1})
b = cluster.make_node(executable=OTHER_PSINODE); b.connect(a)   # psinode.py:771
```

What the harness does underneath, for a tool that cannot use Python:

- Start: `psinode <dir> -l <dir>/socket` plus options (`psinode.py:682-711`);
  it writes `<dir>/config` first (`_write_config`, `:621`). Nodes listen on a
  unix socket; HTTP requests set `Host: <service>.<hostname>`.
- Ready: poll `GET /native/admin/status` on host `x-admin.<hostname>` until
  `startup` is gone (`:855-865`).
- Boot: `psibase boot -a <url> --proxy unix:<socket> -p <producer> [packages]`
  (`:794-800`), which posts the boot transactions to
  `/native/admin/push_boot` and then pushes the rest as ordinary transactions.
- Connect: `POST /connect` on host `x-peers.<hostname>` with
  `{"url": "<other's socket path or URL>"}` (`:771-778`).
- Transactions: `psibase push`, or `API.push_transaction` (`:457-469`), or the
  load generators `rust/psibase-load` (pre-signed transfers at a set rate) and
  `rust/burst-transfer`.
- Stop: `POST /shutdown` on host `x-admin.<hostname>` with `{"force": false}`
  (`Node.shutdown`, `:742-755`); the service writes `PendingShutdownRow`. The
  harness kills the process if it has not exited after 10 s.
- Topologies: `Cluster.star / ring / complete / line` (`:81-110`).

`programs/psinode/tests/cross_engine.py` is the template for a two-node
differential run: one producer, one validator on a different binary, compare
headers, then compare full state dumps byte for byte. It already takes
arbitrary binaries (`--engine NAME=PSINODE`), so once the Rust node exposes the
few endpoints the script uses (`/connect`, the block-header query, shutdown) it
runs unmodified; before that, T17's driver replaces those calls.

### 6.3 Fixtures

All produced by `rust/psinode-difftest capture-*` from the C++ binaries. Keep
them out of git (they are tens to hundreds of megabytes); store the capture
commands and seeds.

| Id | What | How |
|---|---|---|
| **F1** | Chain with full block log and final state: a snapshot file made with `psibase create-snapshot --blocks <dir> <file>` (2.10). Contains every `blockLog` and `blockProof` row, all `service` and `native` rows, and the signed `StateChecksum`. | Run a node, apply a workload, then follow `cross_engine.py:115-150`: raise `setSnapTime` so no new checkpoint is made, let a few blocks pass, shut down, run `create-snapshot`. **The file holds the state of the most recent *signed* checkpoint, not of the head** (`doc/src/run-infrastructure/cli/psibase-create-snapshot.md`), so checkpoints must be enabled and the producer needs a key. **[inferred]** The block log in the file ends at that block. |
| **F1-k** | Checkpointed series: several F1 files of one chain at increasing heights. | Stop the node, `create-snapshot`, restart, continue the workload, repeat. |
| **F2** | Peer traffic: every WebSocket frame with direction, peer and a monotonic timestamp. | `p2p-tap` as a syncing peer for the block stream; `ws-relay` between two C++ nodes for consensus traffic (both nodes are told to connect to the relay). |
| **F3** | Per-block state roots. | The `StateChecksumMessage`s in F2 (one per scheduled checkpoint; with `setSnapTime 1` roughly one per block **[inferred: the schedule is the `transact` service's, `packages/system/Transact/src/Transact.cpp:246`]**). If denser or exact per-block roots are wanted, add a test-only C++ tool beside `libraries/psibase/native/tests/VmConsensusReplay.cpp` that replays a block log through `BlockContext` and prints `BuildStateChecksum` after each block (about 150 lines; it changes no shipped code). |
| **F4** | HTTP corpus: requests and C++ responses at a fixed block. | Record through a logging reverse proxy while the Python tests run (T19). |

Workloads, each a script over the harness:

- **W1, system activity**: boot `DevDefault`; create accounts; token transfers
  (`psibase-load`); install and upgrade packages (`psibase install`); site
  uploads. Exercises `setcode` (admission on chain), `kvNotify`, events, block
  size limits.
- **W2, native-function coverage**: deploy the test services of
  `packages/psibase_tests` and `rust/test_contract*`, `rust/test_subjective`,
  `rust/test_panic` and push actions that hit every native function, every
  failure in 2.6 that a transaction can reach (failed transactions are not in
  blocks, so pair each failing call with a successful marker action), handle
  export / import, nested calls to the stack limit, subjective calls in both
  run modes. Where the existing services lack a case, add a small test service
  (wasm; not node code).
- **W3, authorization**: signed transactions with K1 and R1 keys, multiple
  claims, producer key rotation, an upgrade of a verify service (`authCode` in
  a header), a change of the proof wasm config.
- **W4, consensus**: 3-node CFT with leader kills and a partition that forks;
  4-node BFT with a leader kill and view changes; CFT→BFT→CFT with producer
  set changes (`test_snapshot.py:14-27`); a snapshot transfer to a new node.
- **W5, limits**: raise and lower `ConfigRow` and `WasmConfigRow` members;
  transactions at and one past each limit.

### 6.4 Observing the C++ node without modifying it

- Logs: start with `--log-filter` / a `[logger.*]` section that passes
  `Severity >= debug` and a format including `{BlockId}` (the default format
  already prints it, `programs/psinode/config.in`). Lines used by the
  acceptance tests: "Accepted block", "Produced block", "New head block",
  "Committing block N", "Validated block: …", "Consensus failure: …", and the
  `p2p` channel's "Sending message: …" / "Received message: …" with each
  message's `to_string` form (4.4), which gives a decoded transcript to
  compare a capture against.
- The log is also available as a WebSocket stream at `/native/admin/log` and
  through `Node.log()` in the harness.
- State: `psibase create-snapshot`; GraphQL through `explorer` and
  `x-peers` (`/peers`, `/urls`); `/native/admin/status`.
- A consensus failure raises `consensus_failure` and stops the node; a state
  checksum mismatch among producers is one of them (`ForkDb.hpp:1930-1967`).

### 6.5 Existing C++ tests that encode protocol behaviour

Mirror these as Rust tests in the crate that ports the code under test; the
assertions are the specification where no document exists.

| Test | Lines | What it pins down |
|---|---|---|
| `libraries/net/test/test_cft_consensus.cpp` | 172 | CFT elections and commit with mock timers and routing |
| `libraries/net/test/test_bft_consensus.cpp` | 665 | Prepare / commit / view change rules, forbidden forks, view-change ordering |
| `libraries/net/test/test_consensus.cpp`, `test_integrated.cpp` | 263 + 111 | Both algorithms and joint consensus over `TestNode`s (`test_util.{hpp,cpp}`, 855) |
| `libraries/net/test/bft_fuzz.cpp`, `joint_bft_fuzz.cpp`, `fuzz.{hpp,cpp}` | 131 + 173 + 646 | A byte-stream-driven network of BFT nodes checking safety; reusable as a cross-implementation fuzz oracle |
| `libraries/net/test/test_shortest_path_routing.cpp`, `test_direct_routing.cpp` | 261 + 69 | Route selection, feasibility, retraction, seqno requests |
| `libraries/net/test/test_signatures.cpp` | 66 | Signed-message verification against producer keys |
| `libraries/net/test/test_mock_timer.cpp`, `test_random_timer.cpp` | 23 + 35 | Timer doubles |
| `libraries/psibase/native/tests/PsitriDatabaseTests.cpp` | 1,250 | `Database` / `SharedDatabase` semantics, revisions, subjective sections |
| `libraries/psibase/native/tests/storage/*.cpp` | ~1,500 | The storage boundary contract, serialized-caller rule, identity file, CPU accounting inside storage |
| `libraries/psibase/native/tests/PsizamTests.cpp`, `VmLimitsTests.inc` | 2,862 + 1,909 | Host ABI as registered, every `VMOptions` limit at its edge, nested execution, float determinism, traps, watchdog cancellation, cache reuse |
| `libraries/psibase/native/tests/VmConsensusTests.cpp`, `vm-consensus-*.wat`, `VmConsensus*.inc` | 602 + fixtures | Engine-independent results for atomics, relaxed SIMD under both profiles, tables, traps, values |
| `libraries/psibase/native/tests/VmAdmissionFuzz.cpp`, `run_vm_admission_corpus.py`, `branch_local_pairs.py`, `gen_compile_cost_modules.py` | 187 + 137 + 405 + 181 | Admission against psizam's corpus; an independent definition of the branch-local-pairs measure |
| `libraries/psibase/native/tests/WatchdogTests.cpp`, `StorageTimeoutTests.cpp` | 300 + 172 | Limit, pause / resume, raise-in-flight, cancellation inside storage |
| `libraries/psibase/native/tests/UiEventsTests.cpp`, `UsageMeterTests.cpp`, `MountTests.cpp`, `SecretsTests.cpp`, `NativeAot*Tests.cpp`, `saturatingTests.cpp`, `ServiceDebugTests.cpp` | 2,814 + 1,142 + 313 + 96 + 1,204 + 84 + 613 | The subjective subsystems |
| `programs/psinode/tests/test_*.py` | ~6,000 | End-to-end: connect, routing, crash recovery, snapshots, shutdown, config, proxy, fetch, sites, queries, websockets, timers, subjective, tx queue, usage, UI events, block signing, WIF, names |
| `programs/psinode/tests/cross_engine.py`, `block_size_limit.py`, `storage_full.py` | 188 + 107 + 114 | Cross-binary validation; block size rule; storage-full stop |
| `programs/psitest/tests/*.wat` | 4 files | Tester exit, runaway, trap, unknown import |
| `packages/psibase_tests`, every `*-test.wasm` | — | Service-level behaviour under the tester, including native-function semantics as services observe them |

---

## 7. Risks and unknowns

### 7.1 Risks

**R1. The VM is a forked wasmtime.** (Finding 1.) The stack meter and the
strict float profile live in the compiler of `gofractally/wasmtime`. The Rust
node must pin the same revision the C++ nodes on the network use, and both must
move together. Three revisions appear in the tree: `64fad474…` in the pinned
shim's `Cargo.toml`, `f7f7b98cfbd3` in a measurement comment
(`PsizamPolicy.hpp:128`) and `e1d9508` in `TransactionContext.cpp:676`; the
first is what the reference build links. Compiled artifacts need not be
shareable, and must not be shared by accident (distinct cache identity).

**R2. Stack costs are a second consensus rule hidden in admission.**
(Finding 2.) Accept / reject parity is not enough; `byte_stack_usage` per
function must match psizam's parser exactly, including for unreachable code
and multi-value blocks. T07's corpus comparison is the guard. A single
off-by-one moves the overflow point of deep recursion and forks the chain on a
crafted transaction.

**R3. psitri's Rust port.** The adapter needs, beyond what the brief lists:
cursors with `lower_bound`, `prev`, `seek_last`, `key`, `value`, `is_subtree`;
**values that are subtrees** (`upsert_subtree`, `subtree_cursor`,
`subtree_shared`, `create_temporary_tree`, `get_tree`, `set_root`), because a
revision is a list of roots stored as a subtree (`psitriStorage.cpp:37-43`,
`:485-523`, `:945-970`); three independent top-level roots with separate
writers; `pooled_delta_store` with marks, `freeze` and `merged_cursor` over an
empty base; `storage_full` with its bound; sync modes; read-only open;
retained snapshots that outlive the writer. If the Rust engine lacks subtree
values, revisions need a different representation (for example one engine root
per revision is not available; a key-prefix scheme would lose O(1) fork
copies). Whether the Rust engine's file format equals the C++ one is unknown
and matters for two things only: running the C++ `psitest` tools on a Rust
node directory, and switching a node's binary in place. T17's `state-dump`
removes the first dependency.

**R4. PSSZ strictness and canonical form.** Native code mixes strict
validation, plain validation and unchecked views (2.1). A Rust decoder that is
stricter or laxer at any one site changes which transactions succeed.
Particular spots: `call` (strict `Action`), `exportHandles` (strict), native
row writes (strict) versus `NotifyRow`, `RunRow`, `TimerRow`,
`HostConfigRow`, `PendingShutdownRow` (plain); views over rows that were
validated when written (`verifyRemoveCodeRow`, `verifyRemoveCodeByHashRow`);
`psio::from_pssz` without `trusted` on subjective rows (throws on bad data).
Also unresolved: whether struct defaults influence encoding of extensible
records (3.2, `Consensus::wasmConfig`).

**R5. Exceptions carry control flow.** The C++ unwinds through wasm frames
(host function throws → trap → rethrown above the instance) and relies on
destructors and on *which* exception type arrives:
`TimeoutException` and `accounting::Cancelled` are re-thrown where other
errors are swallowed (`TransactionContext.cpp:519-531`, `NativeFunctions.cpp:
806-825`); `TransactionDeferred` is recognized by a side flag because the type
is lost crossing the engine (`BlockContext.hpp:147-150`); events are rolled
back in `~TransactionContext` using `std::uncaught_exceptions()`
(`TransactionContext.cpp:198-207`); `std::bad_alloc` is deliberately not
caught (`ForkDb.hpp:2083-2086`). In Rust each of these is an explicit branch on
an error enum, and every swallow site must be found. wasmtime turns a host
error into a trap carrying the error; the port must recover the original enum
(the shim's `HostFailure` marker shows how the C++ side does it).

**R6. Ordering.** Consensus paths use only ordered containers: `std::map`,
`std::set`, `boost::container::flat_map` keyed by `AccountNumber` (a `u64`
compare) or `Checksum256` (bytewise). I found no `unordered_*` container in
`libraries/net` or on the objective path of `libraries/psibase/native`; the
only ones are in `UiEvents.hpp`, `UsageMeter.hpp` and
`handle_request.cpp` (subjective). Rust must use `BTreeMap` / sorted `Vec`
with the same key order, never `HashMap`, wherever iteration order reaches a
message, a header or a database write: producer index (leader choice),
`modifiedAuthAccounts`, `removedCode`, `getCodeKeys` (sorted, deduplicated),
view vectors, `confirmations`, `pendingBlocks`, `kvResourceDeltas`.

**R7. Time and randomness.** Objective: block time must exceed the parent's;
`startBlock`'s expiration is a ceiling to seconds; the next-block time shown to
RPC is head + 1 s. Subjective but protocol-visible: producers choose block
time from the system clock floored to the block interval
(`blocknet.hpp:739-754`), so a Rust producer with a skewed clock produces
valid but oddly-timed blocks; election and view timers; `routerId` and the
`x-peers` node id are random. `clockTimeGet` and `getRandom` are refused in
objective modes. Wall-clock CPU limits mean a slow Rust producer includes
less, never something invalid.

**R8. Subjective code that gates objective checks.**
(a) Verify tokens (2.5): a local service can make a validating node skip
signature verification. Port the mechanism exactly and leave the policy to the
service, but note the Rust node's safety equals the installed `r-transact`'s.
(b) `subjectiveData`: a producer's subjective results are part of the block;
on replay `runModeCallback` re-runs the callee for its side effects and
ignores failure. A Rust node that fails differently there is still correct,
but one that *traps the whole transaction* is not.
(c) The number of alternate contexts counts against `numExecutionMemories` on
a producer but is cleared on replay (`TransactionContext.cpp:631-651`): a
transaction can succeed on replay with more subjective callees than a producer
would allow. Harmless, but the asymmetry must be kept.
(d) `isProducing` is forced true inside notification callbacks and read-only
contexts (`BlockContext.cpp:208-210`, `:32`), which changes `setMaxCpuTime` and
the subjective-call path.

**R9. Host assumptions.** Little-endian is assumed by the block-id prefix
loops (`block.hpp:444-447`, `ForkDb.hpp:26-36`), `KvMerkle::Item::fromStream`
(`KvMerkle.hpp:62-71`), the snapshot file writer (`create-snapshot.cpp:35-38`)
and `removeRevisions`' compare of the first four id bytes. Rust code should
write explicit big- or little-endian conversions that give the same bytes on
the supported (little-endian) hosts. Native code requires x86-64 or AArch64
(`external/psizam-core.cmake:11-13`). `/proc`-based perf data is Linux only;
`prefix.cpp` has a macOS branch.

**R10. Undefined or accidental behaviour to preserve or avoid.**
- `getDelta` returns the wrong entry for a key that sorts before an existing
  one (2.7). Not consensus today.
- `BlockContext::start` dereferences `status->head` when `consensus.next` is
  set (`:92-93`); safe only because `next` is never set without a head.
- `blocknet::get_connection` is `assert` + `__builtin_unreachable` for an
  unknown peer (`blocknet.hpp:334-345`); a message handler running after a
  disconnect would be undefined behaviour. The Rust port returns an error.
- `forwardSeqnoRequest` reads `bestRoute` uninitialized only when it is not
  used (`shortest_path_routing.hpp:691-706`); `isSelected` (`:407-411`)
  compares unlike types and is never instantiated.
- CFT counts votes for group 0 as "more than half" (`cft.hpp:371`) but for
  group 1 as "at least threshold" (`:372`); these are the same number for CFT
  and differ when group 1 is BFT. Keep as written.
- `bft.hpp:481-482`: `producer_views[1]` is reset when the new second group
  *equals* the old one (`*active_producers[1] == *prods.second`), which reads
  like an inverted condition. Keep as written and add a test that records the
  C++ behaviour (T25); raise with the owner.
- `_ready_term = -1` on an unsigned `TermNum` (`bft.hpp:322`).
- `routing_base::recv_impl` ignores unknown type bytes silently; an attacker
  cannot be disconnected for them.
- Text frames with a first byte below 64 are taken as native messages
  (`websocket.cpp:95-120`).

**R11. Threading model.** C++ runs the chain, consensus and every p2p handler
on one `io_context` thread; HTTP on 4 threads; posted runs on
`--service-threads`; plus watchdog, indexer, compile and cache-writer threads.
Invariants that tokio must not break: a psitri write session is created and
used on one thread (`storage.hpp:219-223`); the subjective write lock is owned
by a thread and held across wasm execution (`usePsitri.cpp:101-152`); wasm
runs on a dedicated 256 MiB native stack per outermost call and nested service
calls recurse on it. Wasm execution must therefore run on dedicated blocking
threads, never on async workers, and a `TransactionContext` must not migrate
between threads.

**R12. The node is not self-sufficient.** (Finding 3.) HTTP routing, peer
management, transaction admission, the admin API, login and timers are local
wasm services installed from the `--database-template` (`XDefault`) packages.
They are the same wasm for both implementations, which is good for
compatibility, but every one of the subjective host functions and callback
conventions (`x-http::serve / recv / close / startSession`, `RunRow`
continuations, `TimerRow`) must be right before the node answers its first
request. That is why M2 is a large step and why M1 sidesteps it.

**R13. One 16 MiB message per block.** A block whose `SignedBlock` exceeds the
WebSocket limit cannot be synced (4.2). `maxBlockSize ≤ 8 MiB` bounds
transactions but not `subjectiveData`, `authCode` or boot blocks. The Rust
node should use the same limit so that it never accepts over p2p what a C++
node cannot relay.

**R14. Error strings are a soft interface.** Not consensus, but the Python
tests and service tests match on some of them, and `returnAborts` hands abort
text to callers. Keep the strings of 2.6 and the log phrases of 6.4.

### 7.2 What I could not determine

- **psizam's parser** (`psizam/include/psizam/detail/parser.hpp` and the
  `AdmissionWriter` in `PsizamPolicy.cpp:700-1000`): I read the policy header
  and the surrounding code, not the parser. The exact definition of
  `byte_stack_usage` and of the validation order (which error a doubly-invalid
  module reports) must come from that source.
- **The wasmtime fork's semantics** for `psizam_stack_meter` (how host calls
  and re-entry interact with the hidden budget argument beyond what
  `stack_meter.rs` and `ExecutionContextWasmtime.cpp:691-732` state) and what
  "wide arithmetic is always on" implies for admission.
- **The Rust psitri API and file format** (in another repository, in
  progress): R3.
- **Boost.Beast defaults** relied on implicitly: the 16 MiB message limit,
  automatic fragmentation of outgoing messages, ping / pong and idle timeouts
  on WebSockets, the HTTP parser's header limits. I found no explicit settings
  for them in `libraries/psibase_http`; T19 must confirm by test against the
  C++ node rather than by reading.
- **`log.cpp`** (3,195 lines): the filter and format grammar in full.
- **`UiEvents.cpp`, `EventIndexer.cpp`, `UsageMeter.cpp`, `pkcs11.cpp`,
  `Secrets.cpp`, `ConfigFile.cpp`, `Mount.cpp`, `FileStore.cpp`,
  `http.cpp`, `http_session_base.cpp`, `send_request.cpp`, `VmEngine.cpp`,
  `RunQueue.cpp`, most of `Socket.cpp`, `programs/psitest/main.cpp`,
  `load-snapshot.cpp`, `LightValidator.hpp`**: read at the level of headers,
  comments and call sites, not line by line. Their tasks (T18–T22, T26–T30)
  start with a full read; nothing objective is defined in them except
  `VmEngine.cpp`'s `setCode` and the socket-flag semantics services depend on.
- **The local services** (`x-http`, `x-admin`, `x-peers`, `x-packages`,
  `x-timer`, `x-db`, `r-transact`): out of scope as code, but they define what
  the host functions must do in practice. I read `XPeers.cpp` and the
  WebSocket-opening part of `XHttp.cpp` only.
- **Whether a null-claim producer's state checksum counts toward a usable
  snapshot** (`ForkDb.hpp:1818-1827`, `:1467`): by reading, an empty signature
  is recorded and counted; `cross_engine.py` gives the producer a real key
  first, and fixtures should do the same.
- **How dense `setSnapTime 1` checkpoints are** and where exactly the block log
  in a `create-snapshot --blocks` file ends: determined by the `transact`
  service and `create-snapshot.cpp`, read only in part.
- **Whether PSSZ defaults affect encoding** for `Consensus::wasmConfig` (3.2).
- **`psibase-psio-tests`, `psibase-common-tests`** in the build tree: not
  examined; likely useful golden-vector sources for T01 and T02.

---

## Appendix: source index by task

| Task | C++ sources |
|---|---|
| T01 | `libraries/psibase/common/include/psibase/{block,nativeTables,db,SnapshotHeader,serviceEntry,SocketInfo,usage,UiEvent}.hpp`, `common/src/nativeTables.cpp` |
| T02 | `common/include/psibase/{crypto,KvMerkle}.hpp`, `common/src/{crypto,KvMerkle,block}.cpp` |
| T03 | `native/include/psibase/storage.hpp`, `native/src/psitriStorage.cpp`, `native/tests/storage/*` |
| T04 | `native/src/ExecutionContextWasmtime.cpp`, `native/include/psibase/{VmEngine,WasmtimeHost,NativeAotCache}.hpp`, `native/src/NativeAot*.cpp`, `psizam/wasmtime/shim/src/*`, `psizam/include/psizam/wasmtime_backend.hpp` |
| T05 | `libraries/net/include/psibase/{message_serializer,SignedMessage,routing_base,blocknet,cft,bft,shortest_path_routing}.hpp` (structs), `packages/local/XPeers/src/XPeers.cpp:244-270` |
| T07 | `native/include/psibase/{NativeHostFunctions,PsizamPolicy}.hpp`, `native/src/PsizamPolicy.cpp` |
| T08 | `native/include/psibase/db.hpp`, `native/src/usePsitri.cpp`, `native/tests/PsitriDatabaseTests.cpp` |
| T09 | `native/src/NativeFunctions.cpp`, `native/src/BucketSet.cpp` |
| T10 | `native/src/TransactionContext.cpp`, `native/include/psibase/{TransactionContext,ActionContext,ExecutionContext}.hpp`, `native/src/ExecutionContextWasmtime.cpp:515-934` |
| T11 | `native/src/BlockContext.cpp`, `native/include/psibase/BlockContext.hpp` |
| T12 | `native/src/{VerifyProver,Prover}.cpp`, `common/include/psibase/headerValidation.hpp`, `native/include/psibase/ForkDb.hpp:26-537` |
| T14 | `native/include/psibase/ForkDb.hpp:824-2374` |
| T15 | `libraries/net/include/psibase/peer_manager.hpp`, `libraries/psibase_http/websocket.cpp` |
| T16 | `libraries/net/include/psibase/*.hpp` |
| T17 | `programs/psinode/main.cpp`, `psinode.hpp` |
| T18 | `native/src/{Socket,RunQueue,Watchdog,LogSocket}.cpp`, `native/include/psibase/CpuAccounting.hpp` |
| T19 | `libraries/psibase_http/*`, `programs/psinode/init.cpp` |
| T21 | `native/src/{OpenSSLProver,PKCS11Prover,pkcs11,Secrets}.cpp` |
| T22 | `native/src/{log,ConfigFile}.cpp`, `programs/psinode/main.cpp` |
| T23 | `native/src/{BlockContext,VmEngine}.cpp`, `ForkDb.hpp:1733-2110`, `blocknet.hpp:590-988` |
| T24, T25 | `libraries/net/include/psibase/{cft,bft}.hpp`, `libraries/net/test/*` |
| T26 | `ForkDb.hpp:539-812`, `:1306-1501`, `:1749-1967`, `blocknet.hpp:535-587`, `:1193-1386`, `programs/snapshot/*` |
| T27–T29 | `native/src/{UiEvents,EventIndexer,UsageMeter,Mount,FileStore}.cpp` |
| T30 | `programs/psitest/main.cpp` |

