# psinode-storage and psinode-native::db: notes

Tasks T03 (storage adapter) and T08 (database layer) of
`doc/rust-node-port-plan.md`. This file covers both crates. "Verified" means
checked against bytes written or read by the C++ binaries of
`/Users/dlarimer/psibase-cpp-reference` (run in place, never written to);
where something is only Rust against a Rust model, it says so.

## What exists

| Where | What | Ports |
|---|---|---|
| `rust/node/psinode-storage/src/psitri_storage.rs` | `Database`, `DatabaseConfig`, `OpenMode`, `Durability`, `ReadSession`, `WriteSession`, `SharedRoot`, `Delta`, `Mark`, `OwnedWriter`, `CacheRoot`, `FullInfo`, `UsageInfo`, the sidecar files | `storage.hpp`, `psitriStorage.cpp` |
| `rust/node/psinode-storage/src/accounting.rs` | `check()`, `Scope`, `Cancelled`: the cancellation points of storage calls | the part of `CpuAccounting.hpp` the two files above use |
| `rust/node/psinode-native/src/db.rs` | `Revision`, `SharedDatabase`, `Database`, `Session`, `KvResult`, `DatabaseCallbacks`, `SubjectiveWrite` | native `db.hpp`, `usePsitri.cpp` |
| `rust/node/psinode-native/src/db_mode.rs` | `DbMode`, `check_open` (the per-database rules of `kvOpen`), `get_db_write` (what a write is charged) | `ExecutionContext.hpp:266-293`, `NativeFunctions.cpp:74-100`, `:868-930` |
| `rust/node/psinode-storage/tests/` | `storage_contract.rs` (16 cases), `model.rs` (adapter against a `BTreeMap`), `cpp_store.rs` (a C++ store, env-gated) | `tests/storage/storage_contract.cpp`, `identity_io_contract.cpp` |
| `rust/node/psinode-native/tests/` | `database.rs` (13 cases), `model.rs` (the database layer against a model), `fixture_state.rs` (captured state, signed checksum), `cpp_database.rs` (a C++ node directory in both directions, env-gated) | the database half of `PsitriDatabaseTests.cpp` |

`rust/Cargo.toml`: two members added (`psinode-native`, `psinode-storage`),
not to `default-members` (psitri maps files and does not build for wasm).
`rust/Cargo.lock`: six packages added (`psinode-native`, `psinode-storage`,
and psitri's `psitri`, `adb`, `sal`, `sal_art_ref`); 44 added lines, nothing
changed or removed. Both crates declare `rust-version = "1.82"` (psitri needs it; the
workspace says 1.64).

**psitri is a path dependency** on `/Users/dlarimer/psitri-rust-api/rust/psitri`
(`psinode-storage/Cargo.toml`). It must become a git dependency on
gofractally/psitri at a pinned commit (the port is on `main` at `5b3c56cf`).
Nothing in the psitri crates was modified.

## The on-disk representation

All of this is the C++ layout, reproduced; nothing was invented.

**Where.** A node directory `<dir>` holds the store in `<dir>/state`
(`usePsitri.cpp:205-218`); a directory with `db`, `psibase-storage-format`,
`roots` or `segs` at its top is refused as a previous layout. A temporary
database is a new directory `psibase-temporary-XXXXXX` under the given one (or
the system temporary directory), removed when the last handle goes.

**Identity** (`psitriStorage.cpp:46-52`, `:1105-1215`). The file
`state/psibase-storage-format` holds `psibase.psitri.big.manifest.v1\n`; the
same bytes are under key `ff "psibase-storage-format"` of engine root 0 and
are written again by every top-root publication. `state/psibase-storage-initializing`
exists from before the engine's first file until the sidecar is durable.

**Engine roots** (`psitriStorage.cpp:53-59`, `:1340`):

| Engine root | Name | Holds | Published |
|---|---|---|---|
| 0 | top | the manifest: head, revisions by block id, the identity | by a transaction commit, synced as `database-sync` says |
| 1 | local | the persistent node-local databases | `set_root`, never flushed |
| 2 | cache | flat keys: compiled modules (`cache_root`) | `set_root`, never flushed |
| 3 | owned | the last tree an `owned_writer` committed; nothing reads it | `set_root` |

**Root list** (`psitriStorage.cpp:485-523`, `:945-970`): a value that is a
*subtree* with key `"count"` → the length as 4 bytes big-endian, and key
`index` (4 bytes big-endian) → the tree as a subtree, absent for a null root.
At most 4096 entries.

**Keys of the top root** (`usePsitri.cpp:16-33`):

| Key | Value |
|---|---|
| `00` | root list of the head revision |
| `01 ‖ blockId` (33 bytes) | root list of that block's revision |
| `ff "psibase-storage-format"` | the identity |

A revision's root list has six entries, in `DbId` order: `service` 0,
`writeOnly` 1, `native` 2, `blockLog` 3, `blockProof` 4, `prevAuthServices` 5.

**Key of the local root**: `02` → root list of two entries: `subjective`
(`DbId` 64), `nativeSubjective` (65). (A store from before the local root kept
this key in the top root; it is still read from there, `usePsitri.cpp:224-233`.)

**Not on disk**: `session` (66) and `nativeSession` (67) are trees of the same
store that no root refers to; `temporary` (68) is a tree of one `Database`.
(The plan's 1.1 says "memory only"; they are engine trees, as in the C++.)

**Inside a database** keys and values are the caller's bytes, unchanged; the
key layouts of plan 2.8 belong to the callers. The database layer itself
builds only the status key (`00 01 00`) and snapshot keys (`00 0b 00 ‖ id`)
that `removeRevisions` reads.

**Revisions and their collection** (`usePsitri.cpp:346-406`): `writeRevision`
stores the session's six trees under `01 ‖ blockId`; `setHead` under `00`;
both publish the top root. `removeRevisions(irreversible)` walks the `01` keys
in order: every revision whose first four id bytes (the block number) are
`<=` the irreversible one's is removed, except the irreversible one itself and
any whose id has a `SnapshotRow` in `nativeSubjective`; then, only if the
irreversible revision was found, every later revision whose `StatusRow`'s
`head.header.previous` has no revision is removed. A removed revision that
someone still holds stays readable.

## Compatibility with a C++-written database

**Verified, both directions**, on the database directories of two cleanly
stopped C++ nodes (a producer and a node that synced from it; head block 60,
40 and 41 revisions by id, `database-sync` at its default `none`):

1. *Rust reads C++* (`psinode-storage/tests/cpp_store.rs`,
   `psinode-native/tests/cpp_database.rs`). A copy of each `state` directory
   opened read-only and read-write. The head revision's six databases and the
   two persistent node-local ones equal, row for row, what the C++ `psitest`
   read from the same directory (2,716 and 2,709 rows per node); through the
   database layer every read operation agrees with those rows (130,250 and
   130,000 reads per node and mode); the revision stored for the snapshot
   block (56) holds exactly the `service` and `native` rows of the snapshot
   file the C++ `create-snapshot` made of that directory, and their `KvMerkle`
   roots equal the `StateChecksum` in that file's footer, which the C++
   producer signed.
2. *C++ reads Rust* (`cpp_database.rs`, needs `PSINODE_CPP_BUILD`). (a) A
   directory created by the Rust layer and loaded with the snapshot's rows:
   the C++ `psitest` reads back the same 1,246 rows of five databases, and the
   node-local row the Rust wrote. (b) A C++ node's directory to which the Rust
   added a block (1,967 rows put, rewritten or removed across four chain
   databases, two node-local rows, a new revision, the head moved): the C++
   `psitest` reads all eight databases at the new head equal to the expected
   2,301 rows.
3. A read-only open by Rust, and the reads of the C++ `psitest`, leave every
   file of the directory unchanged (checked by hash in both cases).

How the material was made (the capture keeps the node directories; about four
minutes):

```sh
cd rust
cargo build -p psinode-difftest
cargo build --manifest-path psinode-difftest/state-dump/Cargo.toml --target wasm32-wasip1 --release
C=/tmp/psinode-rs-storage-cap1
perl -e 'alarm 880; exec @ARGV' python3 psinode-difftest/capture/capture_chain.py \
    --build /Users/dlarimer/psibase-cpp-reference --out $C/out --work $C/work --keep \
    --scenario single --time-limit 820 --follow-seconds 20
# every database of both nodes, one file each (one psitest run cannot hold them all;
# psitest needs absolute paths):
W=$PWD/psinode-difftest/state-dump/target/wasm32-wasip1/release/state-dump.wasm
for n in a 1; do for d in 0 1 2 3 4 5 64 65; do
  perl -e 'alarm 100; exec @ARGV' /Users/dlarimer/psibase-cpp-reference/psitest \
      $W $C/work/single/$n $C/out/single/$n.db$d.statedump $d
done; done
```

**Not compatible, or not known:**

- A store its C++ writer did not close (killed, crashed) is refused by the
  Rust engine in both modes; the C++ recovers it on a read-write open. Tested
  only by removing the `shutdown` record of a Rust-written store.
- `database-sync = flush` or `full`. The C++ sets the engine's
  `checksum_on_commit` with either; the Rust engine refuses a session with it
  (`sal/src/allocator_session.rs:90`). `DatabaseConfig::allow_sync_without_checksums`
  (Rust only, default false) opens such a store without commit checksums. No
  store written by a C++ node with flushing on was tried, in either direction.
- A C++ `psinode` *running* on a directory the Rust wrote was not tried; only
  the C++ `psitest` reading it.

## What psitri's Rust port lacks (do not work around in psitri; for its workers)

**State on 2026-12-02, with psitri at git revision `e52df935`** (the table
below was written against the earlier local checkout and is kept for what
each gap blocked):

* 2 (recovery) and 3 (`checksum_on_commit`) are closed in psitri **and used
  here**: a read-write open recovers a store that was not closed
  (`storage_contract.rs`), `Flush` and `Full` are opened with commit
  checksums as the C++ does, and `needs_recovery(path)` says whether an open
  will recover. Verified with the node: 20 SIGKILLs per run of
  `rust/node/psinode/live/sync_live.py --phase kill`, `database-sync` none and
  flush (`rust/node/psinode/NOTES.md`, "Crash recovery and durability").
  `DatabaseConfig::allow_sync_without_checksums` is no longer needed by
  anything.
* 1 (handles that cross threads) is closed in psitri (`Database`,
  `SharedTree`: `Send + Sync + Clone`; sessions: `Send`; a `Transaction`
  stays on its thread) **and in this adapter** (plan T32, phase 1,
  2026-12-03): see "Threads" below.
* 4 to 6 (compactor, the numbers of a refused write, `usage()`): psitri has
  them at this revision according to the commit that pinned it
  (`667e3c8ce`); this adapter does not use them yet (`usage()` still reports
  `disk_bound` false and `blocks_reserved` true). Not looked at further.

| # | Missing | C++ equivalent | What it blocks here |
|---|---|---|---|
| 1 | Handles that cross threads: `psitri::big::{Database, WriteSession, ReadSession, Tree, Cursor}` are `Rc`, not `Send` | `engine.start_read_session()` per reading thread and a pool of 32 (`psitriStorage.cpp:158-195`, `:413-460`); the cache root's writer thread with its own `start_write_session()` (`:197-330`); `owned_writer`'s own session (`:1340-1395`); `shared_tree` copied and dropped on any thread | Every type of both crates is single-threaded. Enough for offline replay (M0) and a one-thread sync loop; **blocks** HTTP queries beside block execution, service threads, the event indexer thread, the compile-cache writer (M2 onward) |
| 2 | Recovery of a store that was not closed (`Error::NotCleanlyClosed`) | `radix_tree::recover_before_use` on a read-write open | **Blocks** restarting a node after a kill or crash; until then such a directory needs one run of the C++ node, or a resync |
| 3 | `checksum_on_commit` | `cfg.checksum_on_commit = sync != none` (`psitriStorage.cpp:1165`) | **Blocks** `database-sync = flush / full` as the C++ configures it |
| 4 | Compactor | the engine's background compaction | A store only grows. The model test's stores end at 256 to 288 MiB after about 500 small blocks each (what a new store starts at was not measured). **Blocks** long-running use |
| 5 | The numbers of a refused write: `sal::Error::StorageFull { what }` is a text | `psitri::storage_full`: `which`, `limit_bytes`, `size_bytes`, `disk_free_bytes`, `disk_margin_bytes` | `FullInfo` is filled from the configuration and `usage()`: `disk_bound` is always false, `disk_free_bytes` 0. The node's message to the operator (`main.cpp:1904-1909`) needs them |
| 6 | `usage()`'s `limit_bytes`, `bound`, `blocks_reserved`; `usage()` on a read-only database | `engine->usage()` (`psitriStorage.cpp:1414-1421`) | `UsageInfo.disk_bound` always false, `blocks_reserved` always true; zeros when read-only (`main.cpp:1663`) |

Present and sufficient: values that are subtrees (`upsert_subtree`,
`subtree_cursor`, `subtree`), trees in no root (`create_temporary_tree`,
`start_write_transaction`, `get_tree`), `set_root` in both forms, independent
roots, `PooledDeltaStore` with marks, `freeze`, `at`, `MergedCursor` over a
tree and over `EmptyCursor`, read-only open, `closed_cleanly`, the size bounds.
Risk R3 of the plan (subtree values missing) did not materialize.

## Threads (plan T32, phase 1)

`Database`, `SharedRoot`, `CacheRoot`: `Send + Sync` (`Arc`; the compiler
checks it, `lib.rs`). `ReadSession`, `WriteSession`, `OwnedWriter`: `Send`.

* **The writer is one thread's.** `start_write_session()` is the session of
  the thread that opened the store: the store's writer and the store's own
  reader. The C++ `SerializedNativeAccess` (a gate that lets any thread use
  the one writer in turn) is **not ported**: the node's design gives the
  writer to the node thread alone. Nothing stops a caller from moving that
  session to another thread (it is `Send`); two threads that used it at
  once would take turns inside the engine (psitri's sessions serialize
  their own calls), but a sequence of calls would no longer be atomic.
* **`start_thread_session()`** (not in the C++) is the session of any other
  thread: an engine read session of its own (one of the store's 64 session
  slots, taken at its first read), and every mutating method refuses with
  "this session only reads: the store is written by the thread that opened
  it" before anything is touched. It has the type of a writer because that
  is what the database layer holds.
* **Nothing of this crate is locked on a read.** A read goes: the caller's
  `ReadSession`, its engine session, a cursor borrowed on the root's tree.
  The engine itself takes its session's own mutex for the length of each
  call (psitri `engines/big.rs`, `Gate`): uncontended when a thread has its
  own session, and not this crate's to remove.
* **Mutexes that exist**: the view's two published roots (`top`, `local`:
  taken by `get_top_root` / `set_top_root` / `get_local_root` /
  `set_local_root`, which only the writer calls) and `on_full`'s callback
  (taken when a write was refused for lack of room). `on_full` now needs a
  `Send + Sync` closure.
* **A root's reference count is shared by its copies.** `SharedRoot` is an
  `Arc`; every copy and drop writes the count. `SharedRoot::unshared()`
  gives a thread a handle with a count of its own (one write to the tree's
  own count, once); the database layer takes one per thread per published
  revision and borrows roots instead of copying them on every read
  (`db.rs`, `db_root`).
* The store closes when the last holder on any thread is gone (every root,
  view and session holds the `State`); `needs_recovery` is false afterwards
  (`psinode-native/tests/threads.rs`).
* Not ported: `ReaderPool` (32 pooled readers for threads that come and go:
  the node's threads live as long as the node), the cache root's writer
  thread (`CacheRoot` writes through the store's writer on the caller's
  thread; from a thread that is not the writer that waits inside the
  engine, and is correct), `serialized_contract.cpp`.

## Deviations from the plan and from the C++, and judgment calls

1. **One writer thread, readers on any** ("Threads" above; until plan T32
   this entry said "one thread"). The writer's gate
   (`SerializedNativeAccess`), the reader pool and the cache root's writer
   thread are not there, on purpose: the node does not port the C++ mutexes
   (owner's requirement for T32). `serialized_contract.cpp` and the threaded
   cases of the two C++ test files test those mutexes and are **not
   ported**; `psinode-native/tests/threads.rs` and `tests/published.rs`
   test what replaces them.
2. **The write lock of the node-local databases** is kept, but a second `lock`
   on the one thread is always the C++ error ("the node-local database was
   written directly inside a section that is writing it"); there is no other
   thread to wait for.
3. **Sockets are left out** (T18): no `SocketChange`, `socketSetFlags`,
   `socketEnableP2P`, `socketOpen` / `socketP2P` callbacks.
   `Database::commit_subjective()` takes no socket set and never returns
   `false`. Sections themselves are implemented in full, not stubbed as the
   plan allowed.
4. **No sequential (event) databases.** The brief asks for them; this C++ has
   none. `emitEvent` (`BlockContext.cpp:1162-1187`) counts the event against
   the block's limit and appends it to the UI event ring; nothing reaches a
   database and there is no sequence number. Nothing was invented for them.
5. **`DatabaseConfig::allow_sync_without_checksums`** is not in the C++ (gap 3).
   With the default the adapter does what the C++ does and the open fails.
6. **`accounting`** is the seam only: `check()` at every place the C++ calls
   it, and `Scope` to install a check. `accounting::Publication` (holding a
   cancellation back while a publication finishes), `Request`, the watchdog:
   not ported; the places are marked in comments.
7. **`Mark`** owns what it marks (psitri's Rust delta store) instead of being
   two integers; `Mark::default()` is the C++ default mark.
8. **Results own their bytes.** `kv_get_raw` returns `Vec<u8>` and `KvResult`
   two vectors; the C++ returns spans into the database's buffers. One copy
   more per read. Out-parameters of the storage sessions are
   `Option<&mut Vec<u8>>` as in the C++; the reads through a delta have the
   suffix `_through` (no overloading).
9. **Typed reads validate.** `kv_get` and `remove_revisions` decode rows with
   `psio::from_pssz`, where the C++ uses `psio::trusted`; a row that does not
   decode is an error instead of undefined behaviour.
10. **`Session`** is a guard borrowing the `Database`, whose methods take
    `&self` (state in a `RefCell`). As in the C++, a `commit` or
    `write_revision` that fails leaves the session to be aborted when the
    guard goes.
11. **Names**: `SharedDatabase::clone()` is `clone_database()` and
    `storage::database::clone()` is `clone_view()` (`Clone` is the handle
    copy); `upsert(root, key, roots)` is `upsert_roots`.
12. **Temporary directory names** come from the adapter's own generator
    (created with mode 0700, retried on collision) instead of `mkdtemp`, to
    avoid a `libc` dependency.
13. **Engine environment overrides** (`HEART_*`) are refused as in the C++,
    though the Rust engine does not read them.
14. **The cache root and the owned writer** write through the database's one
    engine session on the caller's thread (gap 1). `CacheRoot::writer_thread`
    and `set_write_hook` are not there.
15. **Crate layout**: T08 is module `db` of a new crate `psinode-native`, as
    plan 5.1 says; `db_mode` was added beside it because the brief asks for
    the permission rules per database kind, which in the C++ are in `kvOpen`
    (T09 will call it).
16. Not ported (other tasks, or nothing uses them yet): `storageDiagnostics.hpp`,
    `NativeAot*`, `cpu_accounting_contract.cpp`, the write counters of
    `PSIBASE_CALL_PROFILE`.

Observations about the plan: 1.1 calls `session` / `nativeSession` "memory
only" (they are unpublished engine trees); 2.8's description of
`removeRevisions` omits that the second pass only runs when the irreversible
revision is itself in the store.

## Results

Commands, from `rust/node`:

```sh
# offline, stored fixtures only (anything needing C++ material prints SKIPPED)
perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-storage -p psinode-native -- --nocapture
perl -e 'alarm 900; exec @ARGV' cargo clippy --offline --no-deps --all-targets -p psinode-storage -p psinode-native

# with the full capture, the kept C++ node directories and the C++ psitest
PSINODE_DIFFTEST_CORPUS=/tmp/psinode-rs-fixtures-full \
PSINODE_STORAGE_CPP_CAPTURE=/tmp/psinode-rs-storage-cap1 \
PSINODE_CPP_BUILD=/Users/dlarimer/psibase-cpp-reference \
  perl -e 'alarm 1500; exec @ARGV' cargo test --offline -p psinode-storage -p psinode-native -- --nocapture
```

| Acceptance item | Result |
|---|---|
| 1. Captured state through the database layer | Stored fixtures (reduced): 12 files, 3,464 rows, 245,706 reads compared. With the full capture: 24 files, 13,844 rows, 969,916 reads; **7 of 7 complete snapshot files hash to the C++-signed `StateChecksum`**, each three ways (through the pending changes before anything is a tree, at the reopened head, at the revision by block id) |
| 2. A C++ node's database directory | Opens read-only and read-write; see "Compatibility" above. 2 nodes × 2 modes; state checksum of the snapshot block equal to the signed one in all four |
| 3. Model test of the database layer | 5 seeds, 110,094 operations, 366,560 reads compared, 0 differences: 3,281 blocks (2,482 written, 799 abandoned, 974 started from an older revision), 3,180 nested sessions rolled back, 2,221 sections, 91 prunings, 41 reopenings. Three injected faults (no mark restore on abort; no frame fold; an off-by-one in pruning) were each caught, then removed |
| 3b. Model test of the adapter (T03) | 4 seeds, 100,000 operations, 1,026,538 reads compared |
| 4. `cargo test`, `cargo clippy` | 41 tests pass offline (storage: 16 contract, 3 model, 1 C++ store; native: 3 unit, 13 database, 1 fixture, 1 model, 3 C++ directory; the 4 C++ ones and the checksum part of the fixture test print SKIPPED without the variables); all 41 pass with them; clippy reports nothing for the two crates |

## Risks

- **Store growth** (gap 4) is the practical limit of anything long-running.
- **The move to threads** touches every public type of both crates
  (deviation 1). The API was kept in the C++ shape so that it is mechanical,
  but it is not done.
- **When changes are folded early** differs: `FOLD_BYTES` (256 MiB) is
  compared with psitri's Rust `bytes()`, which counts allocations, not the C++
  arena. State is unaffected; the point at which a transaction's budget can
  be exhausted inside a fold moves.
- **Speed is not measured.** A psitri Rust cursor seek is a descent per call,
  every read makes a cursor, and results are copied (deviation 8).
- The Rust delta store has no 4 GiB region limit; the session's memory bound
  argued in `usePsitri.cpp:468-474` rests on `FOLD_BYTES` alone.

## Not verified

- Everything under "Not compatible, or not known" above.
- Threads, in any form.
- Directories of the `cluster` scenario (CFT/BFT nodes, a node loaded from a
  snapshot): only the two `single` nodes' directories were read. Their state
  was loaded from snapshot files and dumps (item 1), which is Rust-written.
- A C++ directory whose `prevAuthServices` is not empty (a node stopped
  during joint consensus): both nodes had 0 rows there. Rows of it from the
  cluster's state dumps round-trip through a Rust store.
- `removeRevisions` against the C++ on the same store: it is held to the
  model, to the ported C++ test case, and to the fact that the C++ nodes'
  retained revisions (40 and 41) are all readable.
- `Durability::Full` beyond "opens, writes, reopens"; power loss; a full disk
  (the size bound is tested, the free-space bound is not).
- Values over 16 MiB in a C++-written store (the largest read was a block of
  11,174,641 bytes); 16 MiB values are tested Rust to Rust.
- That the reference build is the commit the plan names (see
  `psinode-difftest/NOTES.md`).
- Only arm64 macOS.
