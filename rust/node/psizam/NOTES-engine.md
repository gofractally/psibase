# psizam, module `engine`: notes

(Until 2026-12-03 this was a crate of its own, `psizam::engine`, and the root of the
node workspace; it is now `psizam::engine` in `rust/node/psizam`, behind the cargo
feature `engine`, and what was `src/` is `src/engine/`. The node workspace is
`rust/node`, and its lock file `rust/node/Cargo.lock`.)

What this crate is, what it was compared with, and what was not checked.
Written against psibase `66e557196` (`bytemaster/head` plus the admission
crate and the plan), psizam `412cf0b0f648eb6dba8cecbeb7ed0acdf58a42dc` (the
commit `cmake/PsibaseDependencies.cmake:42` pins) and `gofractally/wasmtime`
`64fad474807ed464ec5754d1a521ea884008cfaa`. Everything ran on arm64 macOS,
rustc 1.100.0 (stable), Apple clang 17.

Abbreviations: **shim** is `psizam/wasmtime/shim/src/lib.rs`; **wrapper** is
`psizam/include/psizam/wasmtime_backend.hpp`; **ECW** is
`libraries/psibase/native/src/ExecutionContextWasmtime.cpp`; **WH** is
`libraries/psibase/native/include/psibase/WasmtimeHost.hpp`.

## 1. What the C++ node runs services on (verified by reading)

The C++ node does not link stock wasmtime. `psizam/wasmtime/shim` is a Rust
static library (`libpsizam_wasmtime_shim.a`) with a C ABI, depending on
`wasmtime = { git = "https://github.com/gofractally/wasmtime", rev =
"64fad474…", version = "=51.0.0" }` (`shim/Cargo.toml:16`, and `Cargo.lock`).
The wrapper is the C++ side; ECW is psibase's adapter over the wrapper.

Three things in the fork are consensus rules, and stock wasmtime has none of
them:

- **the stack budget** (`Config::psizam_stack_meter`,
  `crates/environ/src/psizam.rs`): every wasm function takes the bytes
  remaining as a hidden trailing argument, traps with a stack overflow if that
  is less than its own cost, and passes the difference on. The costs come in a
  custom section `psizam.stack-costs`. The host-to-wasm trampoline reads the
  starting value from the store and puts it back when the call returns; the
  wasm-to-host trampoline stores what its caller passed, so the host sees what
  remains and may set what a re-entrant call starts with;
- **the strict float profile** (`Config::psizam_unfused_madd`), on top of
  wasmtime's own NaN canonicalization and deterministic relaxed SIMD;
- **the epoch fix** (`new_epoch` in `vm/libcalls.rs`): `Continue(1)` is
  measured from the epoch the store read before the callback, so a store told
  to stop while answering another store's tick still stops
  (gofractally/psibase#2263).

The plan's R1 lists three revisions seen in the tree. `64fad474…` is the one
the shim's manifest and lock name, and it is what the reference build links:
the library in `<home>/psibase-cpp-reference` says so itself
(`pzwt_identity`: "wasmtime 51.0.0 source git+https://github.com/gofractally/
wasmtime?rev=64fad474…"; `cpp-reference/build.sh` refuses a library that does
not).

## 2. The dependency, and how to keep it in step

`Cargo.toml` depends on the same repository, revision, version and feature
list as `psizam/wasmtime/shim/Cargo.toml`. `src/config.rs` `WASMTIME_REVISION`
repeats the revision, and a unit test holds it equal to `Cargo.lock`.

**To move the engine**, change together: psizam's `wasmtime/shim/Cargo.toml`
and `Cargo.lock`; the psizam commit in `cmake/PsibaseDependencies.cmake`; this
crate's `Cargo.toml`, `Cargo.lock` and `WASMTIME_REVISION`; then rebuild the
reference and rerun the live test (section 9). Nothing does this
automatically.

`Cargo.lock` started as a copy of `psizam/wasmtime/shim/Cargo.lock`. The only
difference is the root package (`psizam-wasmtime-shim` out, `psizam::engine` and
`psizam::admission` in): every crate that takes part in compiling a service
(Cranelift, the forked `regalloc2`, `wasmparser`, …) is at the version the C++
node links. Fetching needed the network once; the fork was already in the
local cargo cache.

## 3. Judgment calls

**The crate is a workspace of its own**, not a member of `rust/`'s. In
`rust/`'s workspace the dependency does not resolve against the existing lock
file: it needs `libm` 0.2.16 (locked 0.2.8, through `num-traits`), a newer
`semver` (through `cargo_metadata`), `wat` 1.263.0 (locked 1.207.0, used by
`cargo-psibase`), and more behind those. Those are crates the service
toolchain builds wasm with; upgrading them to add a node crate is not a
minimal change, and the engine's lock file is better identical to the shim's
than shared with service tooling. **`rust/Cargo.toml` and `rust/Cargo.lock`
are unchanged.** Consequences: commands run from `rust/node/psizam`; the crate
has its own `target/`; and the node crates that will depend on this one
(`psinode-native`, …) face the same choice. The owner should decide whether
the node gets a workspace separate from the service tooling (my
recommendation) or `rust/Cargo.lock` takes the upgrades.

**Later (the execution task): this crate's workspace is the node workspace.**
`psinode-native` and the new `psinode-replay` are members
(`[workspace] members` in `Cargo.toml`), and `Cargo.lock` holds their
dependency tree as well: 117 packages became 481, none of the 117 removed or
at another version or source. `rust/Cargo.toml` lost the member
`psinode-native`. `../psinode-native/NOTES.md`, "Workspaces", has the exact
changes and the reasons. Commands for this crate are unchanged
(`cargo test -p psizam --features psizam/engine`); without `-p`, cargo now builds all three.

**`rust-version = "1.97"`**, the fork's own, against the workspace's 1.64.
Stable; nothing nightly is needed.

**`external/psio` is not needed** by this crate and no symlink is left.

**Dependencies are optimized in the `dev` profile** (`opt-level = 3`), so that
`cargo test` compiles real service modules in milliseconds.

**The artifact store is included** (the plan's T04 names it and T04 is on the
path to the first milestone), but only as far as this crate can go without
the node's database: the key, the verified record format, a trait for where
records live, and a directory implementation. The C++ node's default home for
artifacts, a root of its database (`NativeAot*.cpp`), is `psinode-native`'s.

**The chain policy around compiling is not here**: `VmEngine.cpp`'s
`WasmCache` (speculative compiles, producer deferral, compile threads,
abandon, retry memory), `getCode`, `BillingPause`, the watchdog. The plan puts
them in `psinode-native`. What they need from the engine is here: `obtain`,
`CompileCancel`, `refused`, `Interrupter`.

**Only metered compiles.** The shim can also compile a module without costs
(`pzwt_module_new`, used by `psitest` for test modules). The node never does,
so `compile_metered` is the only way to make a module.

**Every call into wasm goes through `Func::call_unchecked`**, as in the shim
(`pzwt_call`, `pzwt_call_entry`), including the dynamically typed call the
tests use. Section 8.1 says why that matters.

**The host interface is a trait with 38 typed methods** (`Host`), not a list
of closures: the node's native functions implement it for the type a store
holds, as `ExecutionContextImpl` derives from `NativeFunctions`. The wasm
signature of each is derived from the Rust one as the wrapper derives it from
the C++ one, and `host_imports` refuses a table that is not exactly
`psizam::admission`'s (`checkNativeHostFunction`).

**The test double is defined twice**, in `src/testing.rs` and in
`cpp-reference/vm_reference.cpp`, with a table of its behaviour in the first.
It is not the node's native functions.

**The test double and the by-name functions are behind the feature
`testing`.** `engine::testing` and the four functions that enter an export by
a name the caller gives (`Instance::call_void`, `Instance::call_dynamic`, the
same two of `HostContext`) are compiled only with it. The crate's own tests
and its example have it without naming it: the crate is a dev-dependency of
itself with that feature (`Cargo.toml`), so the commands below are unchanged,
and a run over the whole workspace builds the engine's tests as before. No
other crate turns it on; `tests/no_dependencies.rs` holds the builds of the
node's workspace to that. `Cargo.lock` lists the crate among its own
dependencies for it, which is that dev-dependency and nothing else.

**The C++ reference links the real pieces, standalone** (acceptance offered
`psitest` as a fallback; it was not needed). Real: `PsizamPolicy.cpp` (the
costs), the wrapper, WH, and the shim library the psibase build tree already
built, linked read-only. Replicated by hand, each marked `REPLICA` in the
source: `engineOptions` (ECW:71-96, in an anonymous namespace of a file that
needs the whole node), the stack handling of `ExecutionContextImpl::init` and
`run` (ECW:636-732) and `NativeFunctions::call`'s stack rule
(`NativeFunctions.cpp:763-769`). The wrapper's `instance` keeps its context
private and offers only statically typed calls; the reference reaches three
private members through explicit template instantiation (standard C++; the
header is not modified) to call exports whose types are known at run time.

**`init-budget` calls the `start` export of real services.** The task says
service modules are "not called without a chain"; the plan's T04 (b) asks for
the smallest budget at which a fixed entry call succeeds on each of them. I
took `start(1)` after the module's start function as that call: it is what
`ExecutionContextImpl::init` does, it needs no chain state, and both
implementations run it against the same double. No action (`called`) of a
real service is ever run.

**The C++ `.wat` fixtures were not used** (T04 (a): `vm-consensus-*.wat`,
`psizam-*.wat`). They import a module `consensus` that only psizam's own test
harness provides; neither the node's engine nor this crate registers it. The
corpus here covers the same instructions (section 7) against the reference
directly.

**The corpus is committed as text** (`tests/corpus/*.wat`) and assembled by
the tests with the `wat` crate (1.263.0, the version wasmtime resolves to),
so that no external assembler is needed; `wasm-tools parse` 1.246.2 also
assembles every file. The repository's `.gitignore` ignores `*.wat`;
`rust/node/psizam/.gitignore` re-includes `tests/corpus/*.wat` (checked with
`git add -n`: 21 `.wat` files of 59).

## 4. Every engine option

`src/config.rs` `engine_config`, statement for statement
`pzwt_engine_new` (shim:224-352). "Node" is what ECW's `engineOptions` passes.

| Option | Value | Source |
|---|---|---|
| `wasm_backtrace_max_frames` | `None`; 128 with service debugging | shim:259; ECW:66, :83-89 |
| `wasm_backtrace_details` | `Disable`; `Enable` with debugging | shim:260-264 |
| `debug_info` | off; on with debugging | shim:265 |
| `psizam_memory16` (force for untagged modules) | false | shim:270; wrapper:245 |
| `allocation_strategy` | pooling if `pool_instances != 0` | shim:272-290 |
| pool: `total_core_instances`, `total_memories`, `total_tables`, `max_unused_warm_slots` | `pool_instances` (256, or `PSIBASE_WASMTIME_POOL`) | shim:275-284; ECW:53-62 |
| pool: `total_component_instances`, `total_gc_heaps` | 0 | shim:278-279 |
| pool: `max_memory_size` | 4 GiB (the store's limiter is the cap) | shim:281 |
| pool: `table_elements` | 65,536 | shim:282; ECW:93 |
| pool: `max_core_instance_size` | 4 MiB | shim:283 |
| pool: `linear_memory_keep_resident`, `table_keep_resident` | 256 KiB, 64 KiB | shim:287-288 |
| `cranelift_nan_canonicalization` | true | shim:294 |
| `relaxed_simd_deterministic` | true | shim:295 |
| `wasm_simd`, `wasm_relaxed_simd`, `wasm_bulk_memory`, `REFERENCE_TYPES`, `wasm_multi_value`, `wasm_threads`, `SIGN_EXTENSION`, `SATURATING_FLOAT_TO_INT` | on | shim:299-310; WH:37-42 |
| `wasm_tail_call` | off (not in `wasmFeatures`); on for the engines of code version 2, which the native node program written in C++ does not have yet (`doc/consensus/tail-calls.md`) | shim:305 |
| `MUTABLE_GLOBAL`, `FLOATS`, `wasm_wide_arithmetic` | on | shim:311, :312, :318 |
| `shared_memory`, `wasm_multi_memory`, `wasm_memory64`, `wasm_extended_const`, `wasm_custom_page_sizes`, `FUNCTION_REFERENCES`, `wasm_gc`, `EXCEPTIONS`, `LEGACY_EXCEPTIONS`, `wasm_stack_switching`, `wasm_shared_everything_threads`, `wasm_branch_hinting`, `wasm_compact_imports` | off | shim:313-327 |
| `collector` | `Null` | shim:321 |
| `psizam_stack_meter` | true, always | shim:331 |
| `psizam_unfused_madd` | true for the strict profile (code version 0) | shim:332; ECW:78-80 |
| `epoch_interruption` | true | shim:333; ECW:82 |
| `max_wasm_stack`, `async_stack_size` | 160 MiB, for the engines of every code version: 10 of the 18 parts of `native_stack` (288 MiB), 8 for ordinary frames and 2 for what the tail calls of code version 2 add, which a span that began in an instance of another version can hold (`doc/consensus/tail-calls.md`, section 5). The C++ has `native_stack / 2`, 128 MiB of 256 | shim:334-339; wrapper:600-601 |
| native stack of the outermost call | mapped, one per thread, guard page below. The C++ maps 256 MiB; here every engine is given 288 MiB, because calls nested on it may be into code version 2 (`SERVICE_NATIVE_STACK_BYTES`) | shim:622-693; WH:49; ECW:46, :81 |

Per store (shim:702-750; `Runtime::instantiate`): `StoreLimits` with
`memory_size = max_pages × 65536`, `table_elements = max_table_elements`
(ECW:638-641), `instances(1)`, `memories(1)`, `tables(1)`,
`trap_on_grow_failure(false)`; `set_epoch_deadline(1)` and a deadline callback
that interrupts if the store's flag is raised and otherwise continues one tick.

Per module (`EngineHandle::compile_metered`; shim:427-453, `stack_meter.rs`):
every custom section the module's author wrote left out, but `psizam.execution`
(not in the shim: section 5, "What the compiler is handed"); then
the costs appended as `psizam.stack-costs`, then an empty `psizam.defer-start`;
`CodeBuilder` with an optional `CompileCancel`; the four entry points looked
up and their signatures checked (shim:391-411).

The six engines of one debugging mode (`Runtimes`; ECW:118-138, :795-838):
pooled and unpooled for each code version: 0 (strict), 1 (performance) and 2
(performance with tail calls). The C++ `Runtimes` has the four of versions 0
and 1. wasmtime takes its proposals for an engine, not for a module, so
version 2 cannot share the engines of version 1, and the engines of versions
0 and 1 are configured as they were. A pooled engine that cannot be made
falls back to an unpooled one (ECW:102-114).

## 5. Calling convention, limits, outcomes

**Entry points** (wrapper:218-222; shim:374-383; ECW:865-906): `start(i64)`
with the service's account number, once, after the module's own start
function; `called(i64 receiver, i64 sender)` for an action; `serve()`;
`processTransaction()`; and any `() -> ()` export by name (`exec`). None
returns a value. Arguments and results other than those two numbers go
through host functions: the service fetches the action with
`getCurrentAction` and `getResult`, and answers with `setRetval`.
Service side: `libraries/psibase/common/include/psibase/dispatch.hpp:136-141`,
`rust/psibase_macros/.../service_macro/mod.rs:675-687`.

**An instance** is one store holding one instance of one service, made when a
transaction first touches the service and kept for that transaction
(`TransactionContext::getExecutionContext`, `TransactionContext.cpp:614-666`).
Nothing is reset between actions; a failed call's writes to memory and
globals stay (undoing a failed action is the database's business). A new
transaction gets new instances. With the pool, a slot is reused by later
instances and comes back clean (tested).

**Initialization** (ECW:636-671; `Instance::init`): instantiate (data and
element segments applied; the start function held back), set the budget, run
the start function, enter `start`.

**The stack budget** (`max_stack_bytes`, one number per transaction):
`Instance::run(stack, …)` sets it and restores what the instance had
(ECW:691-716). A function costs what admission computed for it. A host
function sees what remained when wasm called it. `call` requires 4,096 bytes
(`STACK_USAGE_FOR_CALL`) and gives the callee the remainder minus that
(`NativeFunctions.cpp:763-769`); the callee may be the caller itself,
re-entered while its call is suspended (`HostContext::run`, `enter`), or
another instance in another store, in which case it runs on the same native
stack. `max_stack_bytes × 16 ≤ 256 MiB` is the node's check when a context is
created (ECW:575), `× 18 ≤ 288 MiB` for code of version 2; it is chain policy
and is not enforced here.

**Memory and tables**: growth beyond the limit fails (`memory.grow`,
`table.grow` return -1); it is not a trap. An initial size above the limit
never reaches the engine: admission refuses it.

**Interruption**: `Interrupter::fire` from any thread raises the store's flag,
then ticks the engine's epoch; the store traps (`interrupt`) at its next loop
back-edge or function entry. A host function in progress finishes first.
`classify` is ECW:709-731: a call that failed after the context was told to
stop is a timeout, whatever it failed with. The watchdog that decides when to
fire, and the rule that CPU time is only limited when producing, are not in
this crate.

**Outcome classes** (`CallError`, `TrapKind`; wrapper:155-195):

| Class | C++ |
|---|---|
| `Trap { kind }`, 13 kinds | `wt::trap` with `trap_kind` |
| `Host(HostError)` | the exception the host function threw, rethrown at the top (`store_state::pending`) |
| `PoolFull` | a `wt::instantiation_error` of a pool with no instance, no memory or no table left: nothing ran, and the engine without a pool makes the same instance. The C++ has no class of its own for it |
| `Instantiation` | every other `wt::instantiation_error`: nothing ran |
| `NoExport` | `wt::error`, "no callable export named …" |
| `Engine` | any other `wt::error` |
| `CompileError::{Cancelled, Refused}` | `wt::compile_cancelled`, `wt::error` |

**The engine without a pool stands in for a full pool and for nothing else**
(`ModuleCache::instantiate`; gofractally/psibase#3420). The C++ goes to its engine
without a pool for every `wt::instantiation_error` of the pool (`init` of
`ExecutionContextWasmtime.cpp`), and so did this crate. That hid a module the pool
never holds: one with an `externref` global asks the pool for a heap of the
collector, the node's pools have none, and such a module ran on the engine without
a pool every time, with no word of it. Here admission now refuses the type (the
admission notes, 3.3), and the cache goes to the other engine for `PoolFull` alone.
Any other reason a pool gives for making no instance of admitted code is handed on
as `Instantiation`, which the node reports as its own failure. One of those reasons
ends the process, as it does from the engine without a pool: a mapping or a change
of protection that the system refuses (`node_failure`). Before, such a refusal by a
pool was first tried again on the engine without one, and ended the process only if
that was refused too.

A full pool is told in ONE PLACE (`pool_is_full`, `error.rs`). The pinned engine
gives every limit of a pool on how many of a thing are live at once one type of
error (`PoolConcurrencyLimitError`), and says which limit in the error's words
alone, `maximum concurrent limit of <limit> for <kind> reached`: the type has no
member to ask. So the type is asked first, and the kind is then read out of the
words: `core instances`, `tables` and `memory stripe <n>` are a full pool, and the
engine's other kinds are not (`GC heaps`, of which a node's pool has none; nothing
of a node asks a pool for a component instance or a fiber). The unit test
`a_full_pool_is_told_by_the_engines_error_and_its_words` makes each of the three
full on the pinned engine and holds the words, so an engine that words one anew
fails the test, where it would otherwise end a node's run for want of a slot.

**What the compiler is handed** (`stack_meter::with_costs`;
gofractally/psibase#3420; `doc/consensus/claims.md`, section 7). The engine's
compiler reads custom sections by their names (the fork's
`crates/environ/src/compile/module_environ.rs`): it refuses a module with a
`webidl-bindings` or a `wasm-interface-types`; it holds every
`psizam.stack-costs` to one cost for each function and takes the last; it takes
`psizam.defer-start` and `psizam.execution`; it reads `name` always, the
`.debug_` sections where an engine makes debugging information, and
`metadata.code.branch_hint` where an engine is set to (the node's are not:
`wasm_branch_hinting(false)`). Admission judges none of that but
`psizam.execution`. So the module is handed on WITHOUT ITS AUTHOR'S CUSTOM
SECTIONS, but for that one: every section of id 0 is left out, whatever its
name, and the node's own two are put after everything the module holds. The C++
hands its compiler the module as its author wrote it, with the two after it;
this crate did so too. ONE PLACE does it, which every road to the compiler
passes, a claim's code and a service's alike: `with_costs`, under
`EngineHandle::compile_metered`. The test
`no_road_to_the_compiler_goes_round_the_one_place` reads the sources of the four
crates of the node for every way the engine has of taking a module to compile,
and holds them to the four that are known: that one; the module of the node's
own bytes with which it finds the memories of a pool (`ranges.rs`), through
`with_costs` too; a unit test's own modules (`error.rs`); and the tester
program's own test module (`psitest/src/engine.rs`, `stack_meter::unmetered`),
which is neither a claim's code nor a service's and keeps what its author wrote,
the names of its functions among it, for the developer whose test it is. A
service inside the tester is compiled by the node's own cache. Whether an engine
reads branch hints is thereby no question: a section that is not handed on is
read under no setting. No engine of this node, and none of the tester's
services, is made for the debugging of services (the C++ has such engines, which
read names and debugging information from these sections: under this rule they
would be handed none).

A host error keeps its type across any depth of wasm and host frames
(`HostError::downcast`); the failure of a nested call is the failure of the
host function that made it, unchanged, so the outermost caller sees the
innermost error, as a C++ exception arrives (plan R5; tested with a typed
error through wasm → host → wasm → host).

**Bounds-checked memory access** (`GuestMemory`, `Span`, `Ptr<T>`): every
span and pointer argument is checked against the caller's memory, in argument
order, before the function runs (wrapper:376-394; WH:17-29). An empty span is
accepted wherever it points, except in a memory16 module, where its start is
checked. The memory is the caller's memory 0, exported or not, also during
the module's start function (shim:1101-1119).

## 6. Caches

| | Here | C++ |
|---|---|---|
| Compiled modules, LRU (the node uses 128, `programs/psinode/main.cpp:1619`) keyed by `(codeHash, VMOptions, vmVersion)` | `ModuleCache`, `CodeKey` | ECW:147-506 |
| Refused code, 1,024 keys | `ModuleCache::refused` | `VmEngine.hpp:36-52` |
| Artifacts: record `artifact ‖ key ‖ SHA-256(artifact ‖ key)`, returned only if intact and under its own key | `ArtifactCache`, `ArtifactStore` | `NativeAotCache.hpp:102-140` |
| Artifact key | `artifact_key`: SHA-256 over the tag `psinode-rs-wasmtime-artifact-v1`, code hash, the 28 limits, version, features, profile, the debugging options, `build_identity()` | ECW:213-229 (`psibase-wasmtime-artifact-v5`, `pzwt_identity`) |

A key is of the code as it is stored (its hash), so what the compiler is handed
changes no key: two modules that differ in a custom section alone are two codes,
compiled once each, to the same code. `ARTIFACT_REVISION`, part of the build's
identity, moves where what is admitted or what the compiler is handed changes:
it is 4.

The two implementations' keys cannot coincide (different tag, different
identity string), so neither loads the other's artifacts even from a shared
store. Loading an artifact is `unsafe` here and says why: wasmtime executes
what it is given. The digest detects damage and is not a signature.

## 7. What was compared, and the result

`cpp-reference/vm-reference` and `psizam::engine::testing::run_scenario` take the
same command line and print the same lines: the admission verdict and a hash
of the costs; whether the engine compiled it; the entry points; then for each
step the outcome class, the trap kind, wasmtime's message, and the results
(floats and vectors as bits); the double's console and return value; size and
FNV-1a of the linear memory where a case asks. The comparison is of the whole
output of a case, text included.

Corpus: 21 modules (`tests/corpus/*.wat`; five generated by
`tools/gen_corpus.py`), 325 cases, plus the 119 `.wasm` files at the top of
`<home>/psibase-cpp-reference`.

| Group | Cases | Calls | What | Differing |
|---|---|---|---|---|
| `arith` | 37 | 6,890 | i32/i64 binary, unary, compare, extend, wrap; wide arithmetic; 106 traps | 0 |
| `float` | 42 | 7,109 | f32/f64 over up to 25 operands each (16 × 16 for binary operations) incl. signalling and payload NaNs, both signs; min/max/copysign/rounding; `a*b+c`; store/load, select; all conversions incl. saturating; both profiles; 106 traps | 0 |
| `simd` | 46 | 2,904 | f32x4/f64x2 arithmetic, pmin/pmax, rounding, compare with NaN lanes; 36 integer ops; conversions; shuffle, bitselect, lanes; both profiles | 0 |
| `relaxed` | 42 | 3,272 | all 20 relaxed SIMD instructions, both profiles | 0 |
| `stack` | 21 | 3,791 | 12 function shapes × 14 budgets (0 to 16 MiB); 4 shapes at every budget 0..255; bounded recursion at every depth 100..199; both profiles, pool, debugging. 1,594 overflows | 0 |
| `undercount` | 1 | 18 | the undercounted shape where the budget still binds (8.1) | 0 |
| `native-stack` | 3 | 36 | the same where the native stack binds: everything but the depth is compared | 0; **depth differs by 1 frame in 2 of 12** (8.1) |
| `memory` | 13 | 92 | every width at the edge; fill/copy/init/drop; growth to 512 pages and past; `max_pages` 0, 1, 2, 4, 600; a declared maximum; no memory; segments out of bounds at instantiation | 0 |
| `table` | 7 | 71 | null, out of bounds, wrong signature; get/set/fill/copy/init/drop; growth to 8,192 and past; limits 7, 8, 16 | 0 |
| `traps` | 3 | 185 | unreachable (also 50 and 200 frames deep), all division traps, conversions, atomics on an unshared memory (misaligned, wait, notify); state after a trap | 0 |
| `timeout` | 21 | 39 | three kinds of endless loop on five engine variants, stopped after 50 ms; a long finite loop; a loop of host calls | 0 |
| `start` | 58 | 24 | start function with every budget 2,200..3,375 in steps of 25; a host call from the start function; `init-budget` | 0 |
| `host` | 12 | 194 | 30 operations of a service against the double: spans and pointers at the edge, empty spans, results, key-value round trip, abort, unimplemented function, entry points, `exec`; a memory16 service; non-services | 0 |
| `reentry` | 15 | 952 | nested calls into the same instance and into a second one, 4 deep, at 400 budgets 0..24,000 in steps of 61 and 75 budgets 4,000..4,296 in steps of 4; unbounded re-entry at 11 budgets; wasm recursion then a nested call at 80 depths | 0 |
| `pool` | 3 | 3 | a table larger than a pool slot | 0 |
| `compile` | 1 | 0 | admitted by psizam, refused by the engine (8.3) | 0 |
| `services` | 119 | (89 inits) | 89 admitted, compiled, instantiated, memory hashed after instantiation, `init-budget`; 30 refused by admission with the same reason | 0 |

Total: 444 cases, 25,580 calls, **zero differences in outcome class, trap
kind, message, results, memory hash or overflow depth wherever the stack
budget decides the depth.** One listed difference, with its cause, in 8.1.

Details worth stating:

- Relaxed `madd`/`nmadd` differ between the profiles exactly where expected:
  `(1+2⁻¹²)² − (1+2⁻¹¹)` is 0 under strict and 2⁻²⁴ under performance (f32),
  and the f64 analogue 0 against 2⁻⁵⁴. Scalar `a*b+c` is never fused under
  either.
- `init-budget` over the real services: 24 bytes for 23 of them, 32 for 61,
  72, 76, 124, 132 for four; one aborts in `start` through `abortMessage`
  whatever the budget ("+1 != entrypoint"). Identical in both. Real `start`
  functions are shallow, so this is a weak depth test; the generated shapes
  are the strong one.
- Exports (Rust only; the wrapper cannot list them): for the 19 corpus modules
  the engine compiles and the 89 services, `Module::exports` equals
  `wasmparser`'s reading of the export section (640 exports), and the entry
  points the engine finds are those admission finds (181).

Rust-only tests (`tests/engine.rs`, 10) cover what the reference does not
expose: an interrupter stops each of three loops on all 8 engine variants
within 50 ms of firing (best of 3 held to the bound; the slowest single
attempt was 23 to 32 ms in the runs made, while other tests ran); firing three stores of one
engine back to back stops all three and not a fourth (20 rounds); the module
cache, refusals, eviction; artifacts stored, loaded, discarded when one bit is
flipped or the record is moved to another key; pool exhaustion and modules
that fit no slot running on the engine without a pool; typed host errors;
state between calls; cancellation.

## 8. Findings (not fixed; each reproduced on both implementations)

### 8.1 The native stack can run out before the budget, at the chain's defaults

`psizam::admission`'s notes (5.1) report from reading that psizam's parser
stops counting operands after two branches in one block, so a function can
cost 16 bytes of budget while needing an arbitrarily large frame, and that
this was not run. It is now run (`stack.wat`: `undercount` holds 100 `i64`
live across its recursive call, `undercount_big` 1,000; both cost 16):

| Shape | Budget | Depth the budget allows | Depth reached | What ran out |
|---|---|---|---|---|
| `counted` (same body, counted: 824 bytes) | 1 MiB | 1,272 | 1,272 | budget |
| `undercount` | 1 MiB | 65,536 | 65,536 | budget |
| `undercount` | 2 MiB | 131,072 | 131,072 | budget |
| `undercount` | 4 MiB | 262,144 | 190,649 | **native stack** |
| `undercount` | 16 MiB | 1,048,576 | 190,649 | **native stack** |
| `undercount_big` | 256 KiB | 16,384 | 16,384 | budget |
| `undercount_big` | **1 MiB (the default)** | 65,536 | **16,980** | **native stack** |

The frames are about 704 and 7,900 native bytes for 16 budget bytes, 44 and
494 native bytes per budget byte against the 16 that ECW:41-47 assumes. What
stops the recursion is then wasmtime's own limit, `max_wasm_stack` = 128 MiB
(160 MiB here since code version 2: `doc/consensus/tail-calls.md`, section 5),
and the call still ends in a clean stack-overflow trap (no crash, on either
implementation). But **how deep it gets is no longer a property of the wasm**:

- with service debugging on, the C++ reference reaches 186,413 frames and
  this crate 186,412, on the same machine, from the same engine source at the
  same revision, entering through the same wasmtime function. The two builds
  of wasmtime (the shim's release profile, this crate's) leave slightly
  different amounts of native stack between the entry and the first wasm
  frame. Without debugging the numbers happened to be equal (16,980 and
  190,649). The test group `native-stack` compares everything but the depth
  and prints both;
- the frame size is the compiler's and the architecture's, so an x86-64 node
  will differ from an arm64 node by far more than one frame. Not measured.

Whether an action fails is consensus, and a transaction can be built whose
success depends on this depth (recurse `n` levels, with `n` between two
nodes' limits). At the default `max_stack_bytes` this needs a function with
on the order of a thousand live operands after the `block br 0 br 0 end`
prefix, which `max_code_bytes` allows. This is a defect of the C++ rule
(psizam's cost for such a function), present in the C++ node today; this
crate reproduces the C++ engine faithfully and so inherits it. A Rust node
and a C++ node on the same architecture agree to within the frame or so
above; I would not rely on that. The fix belongs in psizam's parser (count
operands after the block ends) and is a consensus change. **Raise with the
owner.**

A related arithmetic point: a 256 MiB native stack with `max_wasm_stack` of
128 MiB (288 and 160 MiB here since code version 2) means the 16-to-1
assumption really has 8-to-1 of room per store
entry, and a nested service call starts a new 128 MiB allowance from wherever
its caller was. I did not construct a case where nested calls together exceed
the 256 MiB mapping; with undercounted frames it looks constructible, and the
result would be a fault on the guard page, not a trap. **Unverified.**

### 8.2 memory16 services run, and never trap on an address

A module with a `psizam.execution` section (psizam's memory16 profile: one
fixed 64 KiB page) passes the chain's admission rule (the admission notes ask
whether the node's engine is meant to run such modules). It is: the engine
compiles it without a pool ("memory16 is not supported by the pooling
allocator", which ECW's `exceedsPool` and `CompileError::exceeds_pool` both
take as "use the engine without a pool"), and runs it. In such a module a
load or store at 65,529, 65,536 or 4,294,967,288 **succeeds** where an
ordinary module traps: addresses are lowered to 16 bits. `memory.grow`
returns -1. Host functions check an empty span's start for these modules and
not for others. All identical in both implementations (`host` group). Whether
memory16 is meant to be available to chain services is the owner's question;
nothing here turns it off because the C++ does not.

**Since then (gofractally/psibase#3420): the profile stays allowed, for a
claim's code as for a service's, and how such code is run is a rule that is
written down:** `doc/consensus/claims.md`, section 7, with run cases in
`doc/consensus/vectors/claim-code-run.json` (54 modules; the node's test
`a_claims_code_is_run_as_the_run_vectors_say`). In short: the address of a load
or a store is the address from the stack in its low 16 bits plus the operator's
offset, which is not cut; the instance's memory is 131,086 bytes (65,535 +
65,535 + 16), of which the 65,550 above the page are reached by loads and
stores and by nothing else; bulk operators, data segments and calls to the node
hold an address, whole, to the page's 65,536 bytes; `memory.grow` answers -1
for a page or more and 1 for none; a span of no bytes handed to the node above
65,536 fails the call for such a module alone.

What a service's code meets and a claim's does not, since a claim's code holds
no vector and no atomic operator
(`a_services_code_with_the_profile_reaches_sixteen_bytes_at_once_and_its_atomics_ask_no_alignment`
of `tests/sections_the_engine_reads.rs`, on the engine of a service's run):

- an access of 16 bytes at the address 65,535 with the offset 65,535 writes the
  bytes 131,070 to 131,085, the last of the instance's memory, and reads them
  back. A claim's code reaches the byte 131,077 at the most;
- an atomic access asks no alignment: an atomic load at the address 1 reads the
  bytes 1 to 4, where the same code without the section ends its run
  (misaligned);
- `memory.atomic.notify` answers 0 at an address past the page, where the same
  code without the section ends its run (out of bounds); a wait ends the run
  both ways. By reading of the pinned engine and run for no more than that: a
  read-and-write and an exchange are made as a plain load and a plain store,
  the memory being shared with no one.

**An offset above 65,535 in such code is admission's to refuse, for every
operator that is written with one**
(`an_offset_above_65535_in_code_of_the_profile_is_refused_by_admission_whatever_the_operator`):
fifteen operators (a load and a store of integers, seven vector operators, six
atomic ones), each admitted with the offset 65,535 and refused with 65,536.
The engine's compiler refuses such a module too, in words of its own, and it
is admission's refusal that keeps those words from being a node's answer.

**The engine's own document of the profile** (`docs/memory16.md` of psizam's
source) says the same of all of it: the address rule; the 131,086 bytes, the
padding "private writable state" whose stores "are observable by later scalar,
SIMD or atomic accesses"; bulk operations, active data segments and validated
host pointers that "retain explicit logical-memory bounds of 65536 bytes" and
"do not wrap or expose padding"; "Empty ranges at the end are valid";
"`memory.grow(0)` returns 1; positive growth returns -1"; unaligned atomic
accesses with "the same byte semantics across backends", and waits that trap.
Nothing that was run here differs from it. What it does not say and the code
does: the node takes a span of no bytes at ANY address for a module without
the section (the node's own rule for a span, not the profile's). The two forms
of the profile are run alike here, the pointer's width being the toolchain's
matter, which is how the document reads too; the engine's corpus compares the
two node programs for the form with pointers of 32 bits alone
(`tests/corpus/host-memory16.wat`), so for the form with pointers of 16 bits
the other program's side of a call to the node is not compared by anything
yet. This tree does not carry the document, and the revision of psizam that
this tree pins could not be read where this was written, with no network: the
copy read is of other revisions, and is the same text in each of them.

### 8.3 Admitted by psizam, refused by the engine

Confirmed against the node's actual engine (the admission notes had it from
`wasmparser` only): `br-table-labels.wat`, a `br_table` whose labels have
different operand types, is admitted and then fails to compile ("type
mismatch: expected f64, found i64"), in both. On chain that is code that can
be stored and never run.

### 8.4 Smaller observations

- A module that is not a service can export `serve` with the wrong signature
  and be admitted as a plain module; the engine then refuses to make a module
  of it (shim:405). Only reachable outside the chain's rule.
- The message of an engine error is wasmtime's text and is compared here, but
  it is not an interface: a wasmtime upgrade changes it.
- `WasmCacheImpl::exceedsPool` decides by searching the error text for
  "pooling allocator" (ECW:177). Ported as is; an upgrade that rewords the
  error silently turns "use the other engine" into "refuse the code".

## 9. Not verified

- **x86-64, Linux.** Everything ran on arm64 macOS. The stack budget, float
  profile and limits are architecture-independent by design and I expect
  agreement; 8.1 is the known exception. Float results in particular were
  compared between two builds on one CPU, not between CPUs.
- **Against `psinode` or `psitest`.** The reference links the node's
  admission, the wrapper and the shim, but not ECW itself: its
  `engineOptions`, `init`, `run` and the stack rule of `call` are replicas
  (marked). Parity with a running node waits for `psinode-native` and replay.
- **The node's native functions.** Only the test double. Their behaviour is
  another task; this crate fixes their signatures and the checks at the
  boundary.
- **The watchdog, CPU limits, compile policy, `getCode`, verify mode,
  `numExecutionMemories`.** Read (ECW, `TransactionContext.cpp:614-682`), not
  ported: chain policy.
- **The shim built from source by me.** The reference uses the library the
  psibase build tree holds (`SHIM_BUILD=1` builds it instead; not run).
- **Service debugging beyond "results are the same".** Backtraces and DWARF
  are configured as in the C++ and `failure_backtrace` is ported, but no test
  looks at a frame.
- **Artifacts across processes and builds.** Store, load and damage are
  tested in one process. That a different build refuses an old artifact is
  wasmtime's own check plus the key; not tested.
- **Concurrency beyond the interrupter tests**: many threads instantiating
  from one pool, compiling the same module at once.
- **Panics in host functions.** A panic is caught on the dedicated stack and
  resumed on the caller's (tested without wasm in between); the shim is built
  with `panic = "abort"`. What the node should do is the node's decision.
- **The other two revisions the plan saw** (`f7f7b98cfbd3`, `e1d9508`) are
  mentions in comments; I did not diff them against `64fad474`.

## 10. What `psizam::admission` lacks for this crate

Nothing that blocks. `VmOptions` derives neither `Hash` nor `Ord`, so a cache
key cannot hold one; `CodeKey` holds the 28 values read through
`VmOptions::MEMBERS` instead. If the admission crate derived `Hash`, `CodeKey`
could hold the struct. `Admitted::costs` is exactly what the compile needs.

## 11. Commands

All from `rust/node/psizam`.

```
# the crate's own tests: no C++ needed (about 15 s after the first build)
perl -e 'alarm 1200; exec @ARGV' cargo test -j 6 -p psizam --features psizam/engine
perl -e 'alarm 1200; exec @ARGV' cargo clippy -j 6 -p psizam --features psizam/engine --all-targets -- -D warnings

# the same, with the service modules of a build tree (group `services`, exports)
PSINODE_VM_MODULES=<home>/psibase-cpp-reference \
  perl -e 'alarm 1200; exec @ARGV' cargo test -j 6 -p psizam --features psizam/engine -- --nocapture

# the C++ reference (needs psizam at the pinned commit, a built shim library,
# and psio, ucc, psitri, simdjson, boost, openssl headers: see the script)
perl -e 'alarm 900; exec @ARGV' cpp-reference/build.sh

# live comparison against it; add PSINODE_VM_RECORD=1 to rewrite
# tests/data/recorded from what the C++ says
PSINODE_VM_REFERENCE=$PWD/cpp-reference/build/vm-reference \
PSINODE_VM_MODULES=<home>/psibase-cpp-reference \
  perl -e 'alarm 1200; exec @ARGV' \
  cargo test -j 6 --test differential -- --ignored live_reference --nocapture

# one scenario, both sides
cpp-reference/build/vm-reference --mode service X.wasm enter:called:1:2 memory
cargo run --example vm_run -- --mode service X.wasm enter:called:1:2 memory

# the generated part of the corpus
tools/gen_corpus.py
```

The first build compiles wasmtime (about a minute here with `-j 6`). Without
`PSINODE_VM_RECORD`, the live test also fails if the recorded files are not
what the reference prints now.
