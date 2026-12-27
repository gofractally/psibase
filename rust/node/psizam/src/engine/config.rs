//! The engine configuration: every option the C++ node sets on wasmtime,
//! set here to the same value.
//!
//! Sources, at psibase `bytemaster/head` and the psizam commit it pins:
//! `psizam/wasmtime/shim/src/lib.rs` `pzwt_engine_new` (the `Config`),
//! `psizam/include/psizam/wasmtime_backend.hpp` `runtime::runtime` (what the
//! C++ wrapper passes to it), `libraries/psibase/native/src/
//! ExecutionContextWasmtime.cpp` `engineOptions` (what the node asks for) and
//! `include/psibase/WasmtimeHost.hpp` (`wasmFeatures`,
//! `serviceNativeStackBytes`). `NOTES.md` has the table with line numbers.

use crate::admission::FloatProfile;
use std::num::NonZeroUsize;
use wasmtime::{
    Collector, Config, Engine, InstanceAllocationStrategy, PoolingAllocationConfig,
    WasmBacktraceDetails, WasmFeatures,
};

/// The revision of `gofractally/wasmtime` this crate is written against: the
/// one in `Cargo.toml`, which must be the one in psizam's
/// `wasmtime/shim/Cargo.toml`. A unit test compares this with `Cargo.lock`.
pub const WASMTIME_REVISION: &str = "247586ca11665d00f79027e317dcf1914e2de5cf";

// The native stack, by arithmetic from the largest `max_stack_bytes` a
// chain may set, `C` (`doc/consensus/tail-calls.md`, section 5). The
// engines of every code version have the same two figures:
//
//   one entry into wasm    (8 + 2) x C  = 160 MiB
//   the stack of a thread  (16 + 2) x C = 288 MiB
//
// The limit wasmtime enforces is the one of an entry, and it traps with
// the words the budget traps with, so the budget has to be what runs out
// first. Ordinary frames are taken to need at most 8 native bytes for a
// byte of budget (not proven: gofractally/psibase#2279); the tail calls
// of code version 2 add at most 2 (proven from the cost, given how the
// compiler passes arguments), and those 2 are given beside the 8, not
// out of them. An engine without tail calls is given the 2 as well: an
// instance that is called back runs on under the limit of its first
// entry, and what lies between the two entries may be code of version 2.
//
// (The C++ has 8 x C and 16 x C, 128 MiB and 256 MiB: `WasmtimeHost.hpp:49`
// `serviceNativeStackBytes`, `ExecutionContextWasmtime.cpp:47`
// `nativeBytesPerBudget`, `wasmtime_backend.hpp:600`. None of its code
// versions has tail calls.)

/// `C`: the largest `max_stack_bytes` the native stack is made for,
/// 16 MiB. A unit test holds it to the ceiling admission has for the limit.
pub const MAX_STACK_BYTES_CEILING: u64 = 16 << 20;

/// What the frames of ordinary calls are taken to need of the native stack
/// for every byte of `max_stack_bytes`.
pub const FRAME_NATIVE_BYTES_PER_BUDGET: u64 = 8;

/// What tail calls add to that for every byte of `max_stack_bytes`: the
/// room a function keeps for the arguments of the tail calls it makes,
/// less than twice its cost.
pub const TAIL_CALL_NATIVE_BYTES_PER_BUDGET: u64 = 2;

/// The native bytes one entry into wasm has for every byte of
/// `max_stack_bytes`, under every code version: 10.
pub const ENTRY_NATIVE_BYTES_PER_BUDGET: u64 =
    FRAME_NATIVE_BYTES_PER_BUDGET + TAIL_CALL_NATIVE_BYTES_PER_BUDGET;

/// The native bytes the stack of a thread has for every byte of
/// `max_stack_bytes`: 18, the 10 of an entry and 8 more for all else that
/// is on it (the frames of the host between the entries are).
pub const NATIVE_BYTES_PER_BUDGET: u64 =
    ENTRY_NATIVE_BYTES_PER_BUDGET + FRAME_NATIVE_BYTES_PER_BUDGET;

/// wasmtime's limit for one entry into wasm (`max_wasm_stack`), of the
/// engines of every code version: 160 MiB.
pub const ENTRY_NATIVE_STACK_BYTES: u64 = MAX_STACK_BYTES_CEILING * ENTRY_NATIVE_BYTES_PER_BUDGET;

/// The native stack every engine is given for the outermost call into wasm
/// on a thread: 288 MiB. Calls nested inside it stay on it, whatever
/// version their code is of, and the budget they share bounds what all of
/// them add. (Mapped, not touched: it is address space until it is used.)
pub const SERVICE_NATIVE_STACK_BYTES: u64 = MAX_STACK_BYTES_CEILING * NATIVE_BYTES_PER_BUDGET;

/// `pooledInstances()` without `PSIBASE_WASMTIME_POOL`
/// (`ExecutionContextWasmtime.cpp:53`). Tuning, not consensus.
pub const DEFAULT_POOL_INSTANCES: u32 = 256;

/// `o.pool_table_elements` (`ExecutionContextWasmtime.cpp`): the elements
/// a table in a slot of the pool holds. NOT TUNING ALONE. In a slot the
/// engine grows a table to this and no further, whatever the limits of the
/// chain say, and an instance made without the pool grows its table to the
/// limit; which of the two a run gets is the node's own matter. So a slot
/// holds no less than limits may allow: this is the ceiling of
/// `max_table_elements` (`admission::VmOptions::MEMBERS`), the same number.
/// With a smaller slot, limits a chain may write would have two nodes
/// answer one `table.grow` differently (gofractally/psibase#3399). A test
/// holds the two equal, and a table to grow alike in a slot and out of one
/// under limits at the ceiling (`tests/engine.rs`,
/// `a_table_grows_alike_in_a_slot_of_the_pool_and_out_of_one`).
pub const POOL_TABLE_ELEMENTS: u32 = 65536;

/// `backtraceFrames` (`ExecutionContextWasmtime.cpp:66`).
pub const BACKTRACE_FRAMES: u32 = 128;

/// `VMOptions::stack_usage_for_call` (`block.hpp:175`): what a call from one
/// service into another takes from the stack budget, in addition to what the
/// callee's functions cost.
pub const STACK_USAGE_FOR_CALL: u32 = 4096;

/// What the node asks of an engine (`engineOptions`,
/// `ExecutionContextWasmtime.cpp:71`). The proposal set is `wasmFeatures`,
/// fixed, and [`engine_config`] states it; the one proposal that is an
/// option is tail calls, which code version 2 has and no other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineOptions {
    /// Strict (code version 0) or performance (code versions 1 and 2).
    pub profile: FloatProfile,
    /// The tail-call proposal: on for the engines of code version 2
    /// (`doc/consensus/tail-calls.md`), off for every other, whose
    /// configuration and artifacts are as they were. wasmtime takes its
    /// proposals for an engine, not for a module, so the version has
    /// engines of its own.
    pub tail_calls: bool,
    /// Service debugging (`vm::serviceDebugging()`): backtraces with source
    /// positions and native debug information. Changes the code that is
    /// compiled, never what it computes.
    pub debug: bool,
    /// Instance slots of the pool; zero for an engine without a pool.
    pub pool_instances: u32,
    /// Table elements each pooled slot can hold.
    pub pool_table_elements: u32,
    /// The dedicated native stack the outermost call into wasm on a thread
    /// runs on; zero runs wasm on the calling thread's stack.
    pub native_stack: u64,
    /// The compiled code counts what it executes (wasmtime's fuel, by the
    /// table `costs` names: by the engine's own, one for each wasm operator
    /// but `nop`, `drop`, `block`, `loop`, `return`, `unreachable`, `else`
    /// and `end`), and a store stops when what it was given is used up. The
    /// engines of the index threads (`psinode-native/INDEX-THREADS.md`) and
    /// the engine that runs a claim's code; off for every other, whose code
    /// and artifacts are as they were.
    pub fuel: bool,
    /// With `fuel`: what one operator counts ([`Costs`]).
    pub costs: Costs,
}

/// What the compiled code of an engine that counts fuel counts for each
/// operator it executes. The engine has a table with one entry an operator
/// (`wasmtime::OperatorCost`); these are the two the node uses.
///
/// Whatever the table says, the engine counts three things more, and they
/// are the same under both: ONE FOR EACH FUNCTION OF THE MODULE THAT
/// BEGINS TO RUN (called by the module or entered from the node); one for
/// each byte of a `memory.fill`, `memory.copy` or `memory.init` and each
/// element of a `table.fill`, `table.copy` or `table.init`; and nothing
/// for an operator in code that cannot be reached. A GROW is where the two
/// differ: see each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Costs {
    /// The engine's own table: one for each operator, and nothing for
    /// `nop`, `drop`, `block`, `loop`, `return`, `unreachable`, `else` and
    /// `end`; one more for each page a `memory.grow` is granted and each
    /// element a `table.grow` is granted. The gas of the index threads.
    Engine,
    /// EVERY operator the code executes counts, `nop`, `drop`, `block`,
    /// `loop`, `return` and `unreachable` too: 1, or its weight where it
    /// has one ([`claim_weights`]). Nothing for `else` and `end`, which are
    /// no instructions of their own: they mark where a `block`, a `loop`,
    /// an `if` or a function body ends. A `memory.grow` and a `table.grow`
    /// cost their weight and nothing by their size, whatever is asked and
    /// whatever is granted.
    EveryOperator,
}

/// WHAT THE NODE DRAWS FROM A RUN OF VERIFY CODE besides what the engine
/// counts by [`every_operator_cost`] (`doc/consensus/claims-build.md`, 4.1:
/// "The node's calls" and "Memory"). The engine draws none of these: the
/// node does, from the gas of the run. They are kept beside the table
/// because the two are one price list, and one vector file holds both.
pub mod claim_draws {
    /// A call to the node, taken before the call is looked at. Not for
    /// `abortMessage`, which ends the run.
    pub const CALL: u64 = 500;
    /// A byte the node copies out of or into the caller's memory.
    pub const BYTE_COPIED: u64 = 1;
    /// A byte `sha256` hashes, in place of the byte copied.
    pub const BYTE_HASHED: u64 = 20;
    /// A page of memory an instance holds costs the chain's `setup`
    /// divided by this, rounded down.
    pub const PAGES_A_SETUP: u64 = 4;
    /// The page that is charged: 64 KiB, whatever the pages of the host.
    pub const PAGE_BYTES: u64 = 65536;
}

/// WHAT AN OPERATOR WEIGHS IN THE COUNT OF A CLAIM'S RUN WHERE IT IS NOT 1
/// (`doc/consensus/claims-build.md`, 4.1, "The weights"). A unit's worth
/// is "no code we could write takes more than a nanosecond for it on
/// either reference host", under the default limits for proofs: each
/// weight is the smallest power of two that brings the measured rows of
/// its operators to that, on both hosts
/// (`measure_what_a_counted_unit_buys`, the engine crate's tests, whose
/// header says what the two hosts are and that this is measured and not
/// proven).
///
/// THE WEIGHTS FOLLOW THE WORST ROW, NOT THE USUAL COST. With weights w
/// and worst times t, what a budget of B units bounds is B times the
/// largest t/w. Weights that follow the worst row make that factor 1 ns;
/// a flatter table makes it more, and a table of 1 for every operator
/// makes it the largest t there is (of the rows measured, a `memory.fill`
/// of nothing in memory that was never written: about 120 ns on the
/// x86-64 host; a call through a table is 58 ns there), and so lets a
/// hostile checker run that much longer against the count of the same
/// honest one. An honest checker's loads are from memory at hand and its
/// jumps are foreseen, and it counts 16 and 8 for them all the same: its
/// count is several times what its time is, and that is no loss, because
/// a budget is set from the honest checkers' counts and what shrinks is
/// the room a hostile one has over them. The usual cost is not what the
/// count is for.
///
/// WHAT THE BOUND IS OF: the two hosts measured, by the rows of that test.
/// The two highest rows stand at 0.965 (a load, on the arm64 host) and
/// 0.995 (`br_table`, on the x86-64 host) of a nanosecond a unit, so
/// another machine of the same kinds may pass 1. `if` at 8 and `br_if` at
/// 4 are what a jump costs that the processor could not foresee (5 to 6 ns
/// on the x86-64 host), and honest code pays it on every jump, foreseen or
/// not: that is the price of a bound.
///
/// EVERY WEIGHT IS CONSENSUS: a node that gives the engine another number
/// counts another total for the same run, and accepts a transaction the
/// others refuse. `doc/consensus/vectors/claim-gas-costs.json` has every
/// entry.
///
/// An entry of the engine's table is one byte: no weight is over 255, and
/// the largest here is 128.
pub mod claim_weights {
    /// A load of any width and kind. The address may be one the last load
    /// gave, anywhere in the memory, and it may lie across the end of a
    /// page of the host, which is what sets this.
    pub const LOAD: u8 = 16;
    /// A store of any width and kind: one that lies across the end of a
    /// page of the host.
    pub const STORE: u8 = 16;
    /// An integer `div` or `rem`, 32 or 64 bits, signed or not.
    pub const DIVIDE: u8 = 4;
    /// An integer `popcnt`, which one of the hosts has no instruction for.
    pub const POPCNT: u8 = 4;
    /// `call` (and `return_call`): to a function whose code is not at
    /// hand, from one whose code is not at hand when the call comes back:
    /// a chain of as many functions as a module may have.
    pub const CALL: u8 = 64;
    /// A call through a table (`call_indirect`, `return_call_indirect`):
    /// the same, with the bounds, the signature, and a target that cannot
    /// be foreseen. A call through a reference (`call_ref`,
    /// `return_call_ref`) is given the same, so that no entry of a call
    /// is left at 1: no code the node admits has one.
    pub const CALL_INDIRECT: u8 = 64;
    /// `if`: a jump over an arm that does not run, where there are more
    /// such jumps than a processor keeps the targets of.
    pub const IF: u8 = 8;
    /// `br_if`: the same jump, which takes a unit more to write.
    pub const BR_IF: u8 = 4;
    /// `br_table`: the same jump through a table of targets.
    pub const BR_TABLE: u8 = 8;
    /// `memory.copy`, for the operator; its bytes count 1 each besides. A
    /// copy of 2 bytes from across the end of one page of the host to
    /// across the end of another.
    pub const MEMORY_COPY: u8 = 32;
    /// `memory.init`, for the operator; its bytes count 1 each besides.
    pub const MEMORY_INIT: u8 = 8;
    /// `table.copy`, for the operator; its elements count 1 each besides.
    pub const TABLE_COPY: u8 = 4;
    /// `table.init`, for the operator; its elements count 1 each besides.
    pub const TABLE_INIT: u8 = 4;
    /// `elem.drop`.
    pub const ELEM_DROP: u8 = 8;
    /// `table.grow`, granted or refused.
    pub const TABLE_GROW: u8 = 16;
    /// `memory.grow`, granted or refused: the node is asked each time.
    /// (The pages granted are paid besides, by the node: `claim_draws`.)
    pub const MEMORY_GROW: u8 = 32;
    /// `memory.fill`, for the operator; its bytes count 1 each besides. A
    /// fill of no byte at an address in memory never written takes this
    /// engine as long on one host as a fill of thousands
    /// (`doc/consensus/claims-build.md`, 4.1).
    pub const MEMORY_FILL: u8 = 128;
}

/// The table of [`Costs::EveryOperator`]: 1 for every operator, and the
/// weights of [`claim_weights`].
pub fn every_operator_cost() -> wasmtime::OperatorCost {
    use claim_weights::*;
    let mut cost = wasmtime::OperatorCost::new();
    cost.Nop = 1;
    cost.Drop = 1;
    cost.Block = 1;
    cost.Loop = 1;
    cost.Return = 1;
    cost.Unreachable = 1;
    macro_rules! weigh {
        ($weight:expr; $($operator:ident)*) => { $( cost.$operator = $weight; )* };
    }
    // Every load the engine names, at one weight: of an integer, a float
    // or a vector, atomic or not. (The loads of floats, of vectors and the
    // atomic ones are in no code this table counts: the code a claim names
    // holds no float, no vector and no atomic operator, and is refused
    // where it is admitted for a claim if it does,
    // `admission::admit_for_a_claim`. They are loads all the same, and no
    // entry is left to be thought of if that rule is ever changed. Of the
    // other operators of those families none is weighed: `i8x16.popcnt`
    // counts 1.)
    weigh!(LOAD;
        I32Load I64Load F32Load F64Load
        I32Load8S I32Load8U I32Load16S I32Load16U
        I64Load8S I64Load8U I64Load16S I64Load16U I64Load32S I64Load32U
        I32AtomicLoad I64AtomicLoad I32AtomicLoad8U I32AtomicLoad16U
        I64AtomicLoad8U I64AtomicLoad16U I64AtomicLoad32U
        V128Load V128Load8x8S V128Load8x8U V128Load16x4S V128Load16x4U
        V128Load32x2S V128Load32x2U
        V128Load8Splat V128Load16Splat V128Load32Splat V128Load64Splat
        V128Load32Zero V128Load64Zero
        V128Load8Lane V128Load16Lane V128Load32Lane V128Load64Lane);
    // Every store the engine names, as the loads are and for the reason
    // said with them. (Of the atomic operators on a memory the 7 loads
    // and the 7 stores carry these weights. The 49 that read, change and
    // write (42 `rmw`, 7 `cmpxchg`), the two waits, the notify, the fence
    // and the 35 on globals, tables and heap objects are in neither list
    // and count 1. No code this table counts has any of them: an operator
    // of the prefix 0xFE is refused where code is admitted for a claim.)
    weigh!(STORE;
        I32Store I64Store F32Store F64Store
        I32Store8 I32Store16 I64Store8 I64Store16 I64Store32
        I32AtomicStore I64AtomicStore I32AtomicStore8 I32AtomicStore16
        I64AtomicStore8 I64AtomicStore16 I64AtomicStore32
        V128Store V128Store8Lane V128Store16Lane V128Store32Lane V128Store64Lane);
    weigh!(DIVIDE;
        I32DivS I32DivU I32RemS I32RemU I64DivS I64DivU I64RemS I64RemU);
    weigh!(POPCNT; I32Popcnt I64Popcnt);
    // (`return_call` and `return_call_indirect` are in no code this table
    // counts either: code a claim names is stored without tail calls.)
    weigh!(CALL; Call ReturnCall);
    weigh!(CALL_INDIRECT; CallIndirect ReturnCallIndirect CallRef ReturnCallRef);
    weigh!(IF; If);
    weigh!(BR_IF; BrIf);
    weigh!(BR_TABLE; BrTable);
    weigh!(MEMORY_COPY; MemoryCopy);
    weigh!(MEMORY_INIT; MemoryInit);
    weigh!(TABLE_COPY; TableCopy);
    weigh!(TABLE_INIT; TableInit);
    weigh!(ELEM_DROP; ElemDrop);
    weigh!(TABLE_GROW; TableGrow);
    weigh!(MEMORY_GROW; MemoryGrow);
    weigh!(MEMORY_FILL; MemoryFill);
    // A grow costs nothing by its size IN THIS TABLE. What an instance may
    // grow to is bounded by the limits its code is held to. A page a
    // `memory.grow` is granted is paid besides, to the node and not by
    // this table: the node charges every 64 KiB page an instance holds,
    // those it grew by among them (`claim_draws`;
    // doc/consensus/claims-build.md, 4.1, "Memory"). An element a
    // `table.grow` is granted is paid by nothing but the operator's
    // weight. With a unit for each page or element in this table the
    // count would hang on the engine's compiler: it
    // counts them after the grow, and so only where it is granted, EXCEPT
    // where it sees their number as a constant of at most 128, which it
    // counts before, also for a grow that is then refused
    // (doc/consensus/claims-build.md, 4.1).
    cost.variable.memory_grow_per_page = 0;
    cost.variable.table_grow_per_element = 0;
    cost
}

impl EngineOptions {
    /// The node's engine without a pool.
    pub fn unpooled(profile: FloatProfile, debug: bool) -> EngineOptions {
        EngineOptions {
            profile,
            tail_calls: false,
            debug,
            pool_instances: 0,
            pool_table_elements: 0,
            native_stack: SERVICE_NATIVE_STACK_BYTES,
            fuel: false,
            costs: Costs::Engine,
        }
    }

    /// The node's engine with a pool of `pool_instances` slots.
    pub fn pooled(profile: FloatProfile, debug: bool, pool_instances: u32) -> EngineOptions {
        EngineOptions {
            pool_instances,
            pool_table_elements: POOL_TABLE_ELEMENTS,
            ..EngineOptions::unpooled(profile, debug)
        }
    }

    /// The same engine with fuel counted.
    pub fn metered(self) -> EngineOptions {
        EngineOptions { fuel: true, ..self }
    }

    /// The same engine with the tail-call proposal on: code version 2's.
    /// Nothing else of it is different: the native stack and the limit of
    /// an entry are those of every version.
    pub fn with_tail_calls(self) -> EngineOptions {
        EngineOptions {
            tail_calls: true,
            ..self
        }
    }

    /// The same engine with fuel counted by the table of a claim's run:
    /// every operator counts, 1 or its weight ([`Costs::EveryOperator`]).
    pub fn metered_every_operator(self) -> EngineOptions {
        EngineOptions {
            fuel: true,
            costs: Costs::EveryOperator,
            ..self
        }
    }

    /// wasmtime's limit for one entry into wasm, the same with and without
    /// tail calls: 10 of the 18 parts the native stack is made of, 8 for
    /// ordinary frames and 2 for what tail calls add: 160 MiB of the
    /// node's 288 ([`ENTRY_NATIVE_STACK_BYTES`]). (The C++ wrapper has
    /// half of its stack, `wasmtime_backend.hpp:600`: 8 of 16 parts.)
    pub fn max_wasm_stack(&self) -> u64 {
        self.native_stack / NATIVE_BYTES_PER_BUDGET * ENTRY_NATIVE_BYTES_PER_BUDGET
    }

    /// The bits of `wasmFeatures` (`WasmtimeHost.hpp:37`) as the shim numbers
    /// them: SIMD, relaxed SIMD, bulk memory, reference types, multi-value,
    /// threads, sign extension, saturating float-to-int. Only an input to
    /// artifact keys here; [`engine_config`] states each proposal itself.
    pub const FEATURE_BITS: u32 =
        1 << 0 | 1 << 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 5 | 1 << 7 | 1 << 8;

    /// The shim's bit for tail calls, which `wasmFeatures` does not have.
    pub const TAIL_CALL_BIT: u32 = 1 << 6;

    /// The proposal set of this engine as the shim numbers it:
    /// [`Self::FEATURE_BITS`], and the tail-call bit where it is on.
    pub fn feature_bits(&self) -> u32 {
        if self.tail_calls {
            Self::FEATURE_BITS | Self::TAIL_CALL_BIT
        } else {
            Self::FEATURE_BITS
        }
    }
}

/// The wasmtime `Config` of a node engine. One statement per statement of
/// `pzwt_engine_new`, in its order; a comment where the value comes from the
/// node and not from the shim.
pub fn engine_config(options: &EngineOptions) -> Config {
    let mut c = Config::new();

    // Debugging aids, each stated so that neither wasmtime's defaults nor
    // WASMTIME_BACKTRACE_DETAILS decide them. engineOptions: all three on
    // with service debugging, off without.
    c.wasm_backtrace_max_frames(if options.debug {
        NonZeroUsize::new(BACKTRACE_FRAMES as usize)
    } else {
        None
    });
    c.wasm_backtrace_details(if options.debug {
        WasmBacktraceDetails::Enable
    } else {
        WasmBacktraceDetails::Disable
    });
    c.debug_info(options.debug);

    // (false is wasmtime's default: stated, as everything here is)
    c.consume_fuel(options.fuel);
    if options.fuel && options.costs == Costs::EveryOperator {
        // (the engine's own table where this is not called)
        c.operator_cost(every_operator_cost());
    }

    // engine_options::memory16 is false for the node.
    c.psizam_memory16(false);

    // A trap is taken as a Unix signal on the thread that trapped, on macOS
    // as on Linux. wasmtime's default on macOS is a Mach exception: the
    // kernel messages a second thread and waits for its answer, about 18 us
    // a trap where the signal is about 4. Nothing here uses Mach exception
    // ports of its own (a crash reporter would be the reason to keep them).
    c.macos_use_mach_ports(false);

    if options.pool_instances != 0 {
        let slots = options.pool_instances;
        let mut pool = PoolingAllocationConfig::new();
        pool.total_core_instances(slots)
            .total_memories(slots)
            .total_tables(slots)
            .total_component_instances(0)
            .total_gc_heaps(0)
            // Any wasm32 memory fits; the store's limiter enforces the cap.
            .max_memory_size(1usize << 32)
            .table_elements(options.pool_table_elements as usize)
            .max_core_instance_size(4 << 20)
            .max_unused_warm_slots(slots)
            .linear_memory_keep_resident(256 << 10)
            .table_keep_resident(64 << 10);
        c.allocation_strategy(InstanceAllocationStrategy::Pooling(pool));
    }

    // Deterministic floating point: the positive canonical NaN from every
    // float operation, one fixed behaviour for each relaxed SIMD instruction.
    c.cranelift_nan_canonicalization(true);
    c.relaxed_simd_deterministic(true);

    // Every proposal is stated, on or off (wasmFeatures for the first nine).
    c.wasm_simd(true);
    c.wasm_relaxed_simd(true);
    c.wasm_bulk_memory(true);
    c.wasm_features(WasmFeatures::REFERENCE_TYPES, true);
    c.wasm_multi_value(true);
    c.wasm_threads(true);
    // Off, as wasmFeatures has it, but for the engines of code version 2.
    c.wasm_tail_call(options.tail_calls);
    c.wasm_features(WasmFeatures::SIGN_EXTENSION, true);
    c.wasm_features(WasmFeatures::SATURATING_FLOAT_TO_INT, true);
    c.wasm_features(WasmFeatures::MUTABLE_GLOBAL, true);
    c.wasm_features(WasmFeatures::FLOATS, true);
    c.shared_memory(false);
    c.wasm_multi_memory(false);
    c.wasm_memory64(false);
    c.wasm_extended_const(false);
    c.wasm_custom_page_sizes(false);
    c.wasm_wide_arithmetic(true);
    c.wasm_features(WasmFeatures::FUNCTION_REFERENCES, false);
    c.wasm_gc(false);
    c.collector(Collector::Null);
    c.wasm_features(WasmFeatures::EXCEPTIONS, false);
    c.wasm_features(WasmFeatures::LEGACY_EXCEPTIONS, false);
    c.wasm_stack_switching(false);
    c.wasm_shared_everything_threads(false);
    c.wasm_branch_hinting(false);
    c.wasm_compact_imports(false);

    // The compiler enforces the stack budget and selects the float profile.
    c.psizam_stack_meter(true);
    c.psizam_unfused_madd(options.profile == FloatProfile::Strict);
    // engine_options::epoch_interruption is true for the node.
    c.epoch_interruption(true);
    let max_wasm_stack = options.max_wasm_stack();
    if max_wasm_stack != 0 {
        // wasmtime requires its async stack size, which this engine never
        // uses, to be at least the wasm stack limit.
        c.async_stack_size(max_wasm_stack as usize);
        c.max_wasm_stack(max_wasm_stack as usize);
    }
    c
}

/// Runs `f` with every signal blocked on this thread, so that a thread `f`
/// starts never receives one (a thread starts with its creator's mask).
///
/// The first engine of a process starts wasmtime's trap-handling thread,
/// which on macOS waits on a Mach port. A Unix signal that has a handler
/// and is sent to the process may be given to any thread that does not
/// block it; given to that thread, it interrupts the wait and the next
/// trap kills the process (gofractally/psizam#9; tests/signals_process.rs
/// dies with SIGBUS without this). The node handles SIGINT and SIGTERM.
pub fn with_signals_blocked<R>(f: impl FnOnce() -> R) -> R {
    // SAFETY: the sets are initialised by sigfillset and pthread_sigmask
    // before they are read, and the old mask is put back on this thread.
    unsafe {
        let mut all: libc::sigset_t = std::mem::zeroed();
        let mut old: libc::sigset_t = std::mem::zeroed();
        libc::sigfillset(&mut all);
        libc::pthread_sigmask(libc::SIG_SETMASK, &all, &mut old);
        let result = f();
        libc::pthread_sigmask(libc::SIG_SETMASK, &old, std::ptr::null_mut());
        result
    }
}

/// An engine and what it was made with.
#[derive(Clone)]
pub struct EngineHandle {
    pub(crate) engine: Engine,
    pub(crate) options: EngineOptions,
    /// Where the pool's linear memories are, for the node's memory
    /// statistics (`ranges.rs`); registered while a handle is alive.
    pub(crate) pool: Option<std::sync::Arc<crate::engine::ranges::PoolRanges>>,
}

impl EngineHandle {
    pub fn new(options: EngineOptions) -> Result<EngineHandle, String> {
        match with_signals_blocked(|| Engine::new(&engine_config(&options))) {
            Ok(engine) => {
                let pool = (options.pool_instances != 0)
                    .then(|| {
                        crate::engine::ranges::PoolRanges::probe(&engine, options.pool_instances)
                    })
                    .flatten()
                    .map(std::sync::Arc::new);
                Ok(EngineHandle {
                    engine,
                    options,
                    pool,
                })
            }
            Err(e) => Err(format!("{e:#}")),
        }
    }

    pub fn options(&self) -> &EngineOptions {
        &self.options
    }

    /// The wasmtime engine, for what this crate does not wrap.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }
}

/// Bump when what this crate attaches to a module before compiling it, or
/// how it stores an artifact, changes. The stack cost of every function is
/// attached, so a change to what admission computes for a function under
/// any code version (the costs of version 2's tail calls among them:
/// `doc/consensus/tail-calls.md`, section 3) is such a change: a stored
/// artifact holds the costs it was compiled with, and its key does not
/// say them. So is a change of what is admitted at all: a module found in
/// a store is loaded without being judged again
/// (`doc/consensus/tail-calls.md`, section 1, (c)).
///
/// 2: the code a claim names holds no float, no vector and no atomic
/// operator (`admission::admit_for_a_claim`).
///
/// 3: no code holds the type externref (`admission::module::no_externref`;
/// gofractally/psibase#3420). A store filled before it could hold the
/// compiled code of a module that writes the type.
///
/// 4: the compiler is handed a module without the custom sections its
/// author wrote, but for `psizam.execution` (`stack_meter::with_costs`;
/// gofractally/psibase#3420). What was compiled before it was compiled
/// from more than that.
const ARTIFACT_REVISION: u32 = 4;

/// Identifies what this build compiles a module into: the engine's source,
/// this crate, and the target. Part of every key under which a compiled
/// artifact is stored. It starts with a tag the C++ node's identity
/// (`pzwt_identity`: "wasmtime 51.0.0 source ...; psizam shim ...") can never
/// start with: the two implementations must never load each other's
/// artifacts, even from a shared store.
pub fn build_identity() -> String {
    format!(
        "psinode-rs vm {} artifact {}; wasmtime 51.0.0 source git+https://github.com/gofractally/wasmtime?rev={rev}#{rev}; {}-{}",
        env!("CARGO_PKG_VERSION"),
        ARTIFACT_REVISION,
        std::env::consts::ARCH,
        std::env::consts::OS,
        rev = WASMTIME_REVISION,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a trap costs, against a call that returns, and how the trap is
    /// delivered on macOS: by a Mach exception port (wasmtime's default,
    /// the node's) or by a Unix signal on the trapping thread. One process
    /// for each, since the choice is the process's:
    ///
    /// `cargo test -r -p psizam --features engine --lib measure_a_trap -- --ignored --nocapture`
    /// and the same with `PSIZAM_TEST_UNIX_SIGNALS=1`.
    #[test]
    #[ignore]
    fn measure_a_trap() {
        use crate::engine::runtime::{InstanceLimits, Runtime};
        const ROUNDS: u32 = 20_000;
        let unix_signals = std::env::var_os("PSIZAM_TEST_UNIX_SIGNALS").is_some();
        let options = EngineOptions::pooled(FloatProfile::Performance, false, 4);
        let mut config = engine_config(&options);
        if unix_signals {
            config.macos_use_mach_ports(false);
        }
        let engine = with_signals_blocked(|| Engine::new(&config)).unwrap();
        let runtime = Runtime::<()>::with_engine(
            EngineHandle {
                engine,
                options,
                pool: None,
            },
            &[],
        )
        .unwrap();
        let wasm = wat::parse_str(
            r#"(module
                 (memory (export "memory") 1)
                 (global $count (mut i32) (i32.const 0))
                 (func (export "returns") (global.set $count (i32.add (global.get $count) (i32.const 1))))
                 (func (export "traps") (global.set $count (i32.add (global.get $count) (i32.const 1))) (unreachable))
                 (func (export "divides") (param i32) (result i32) (i32.div_u (i32.const 1) (local.get 0))))"#,
        )
        .unwrap();
        let costs = crate::admission::admit_with(
            &wasm,
            &crate::admission::VmOptions::default(),
            0,
            crate::admission::Scope::Module,
        )
        .unwrap()
        .costs;
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        let limits = InstanceLimits::of(&crate::admission::VmOptions::default());
        let mut instance = runtime.instantiate(&module, (), limits).unwrap();
        instance.init_without_start(1 << 20).unwrap();
        let each =
            |began: std::time::Instant| began.elapsed().as_secs_f64() * 1e6 / f64::from(ROUNDS);
        for _ in 0..1000 {
            instance.call_void("returns").unwrap();
            instance.call_void("traps").unwrap_err();
        }
        let began = std::time::Instant::now();
        for _ in 0..ROUNDS {
            instance.call_void("returns").unwrap();
        }
        let returns = each(began);
        let began = std::time::Instant::now();
        for _ in 0..ROUNDS {
            instance.call_void("traps").unwrap_err();
        }
        let traps = each(began);
        let began = std::time::Instant::now();
        for _ in 0..ROUNDS {
            instance
                .call_dynamic("divides", &[crate::engine::Value::I32(0)])
                .unwrap_err();
        }
        let divides = each(began);
        println!(
            "{}: a call that returns {returns:6.2} us; a call that reaches `unreachable` {traps:6.2} us; a division by zero {divides:6.2} us",
            if unix_signals { "a trap is a Unix signal on its thread" } else { "a trap is a Mach exception (the node's setting)" }
        );
    }

    /// A module for the tests of gas: a loop of arithmetic and stores, and
    /// one bulk fill.
    fn gas_instance(metered: bool) -> crate::engine::runtime::Instance<()> {
        use crate::engine::runtime::{InstanceLimits, Runtime};
        let options = EngineOptions::pooled(FloatProfile::Performance, false, 4);
        let options = if metered { options.metered() } else { options };
        let engine = with_signals_blocked(|| Engine::new(&engine_config(&options))).unwrap();
        let runtime = Runtime::<()>::with_engine(
            EngineHandle {
                engine,
                options,
                pool: None,
            },
            &[],
        )
        .unwrap();
        let wasm = wat::parse_str(
            r#"(module
                 (memory (export "memory") 16)
                 (func (export "work") (param $n i32) (result i32)
                   (local $i i32) (local $x i32)
                   (block $done
                     (loop $next
                       (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
                       (local.set $x (i32.add (i32.mul (local.get $x) (i32.const 31)) (local.get $i)))
                       (i32.store (i32.and (local.get $x) (i32.const 0xfffc)) (local.get $x))
                       (local.set $i (i32.add (local.get $i) (i32.const 1)))
                       (br $next)))
                   (local.get $x))
                 (func (export "fill") (param $n i32) (result i32)
                   (memory.fill (i32.const 0) (i32.const 7) (local.get $n))
                   (i32.const 0)))"#,
        )
        .unwrap();
        let costs = crate::admission::admit_with(
            &wasm,
            &crate::admission::VmOptions::default(),
            0,
            crate::admission::Scope::Module,
        )
        .unwrap()
        .costs;
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        let limits = InstanceLimits::of(&crate::admission::VmOptions::default());
        let mut instance = runtime.instantiate(&module, (), limits).unwrap();
        instance.init_without_start(1 << 20).unwrap();
        instance
    }

    /// Gas (wasmtime's fuel) is a count of the operators that ran: the
    /// same every time, with nothing of the clock in it, and a call given
    /// too little ends at the same place every time. An engine that is not
    /// metered counts nothing.
    #[test]
    fn gas_is_a_count_of_operators() {
        use crate::engine::Value::I32;
        let mut instance = gas_instance(true);
        let used = |instance: &mut crate::engine::runtime::Instance<()>, export: &str, n: i32| {
            instance.set_fuel(1 << 40);
            instance.call_dynamic(export, &[I32(n)]).unwrap();
            (1u64 << 40) - instance.fuel().unwrap()
        };
        let small = used(&mut instance, "work", 1000);
        let large = used(&mut instance, "work", 2000);
        assert_eq!(used(&mut instance, "work", 1000), small);
        // The same for each turn of the loop
        let turn = (large - small) / 1000;
        assert_eq!(large - small, 1000 * turn);
        assert!(turn > 10 && turn < 30, "{turn}");
        // Exactly what it needs: it ends with none left
        instance.set_fuel(small);
        instance.call_dynamic("work", &[I32(1000)]).unwrap();
        assert_eq!(instance.fuel(), Some(0));
        // Too little: it fails. The engine looks at what is left only at
        // the head of a loop and at the entry of a function, so a call
        // can end with a few operators more than it was given; where it
        // looks is fixed by the module, so the outcome is the same every
        // time.
        instance.set_fuel(small - 5 * turn);
        assert!(instance.call_dynamic("work", &[I32(1000)]).is_err());
        let mut short = Vec::new();
        for less in 1..=turn {
            instance.set_fuel(small - less);
            short.push(instance.call_dynamic("work", &[I32(1000)]).is_ok());
        }
        println!("ends with less gas than it uses, by 1..={turn}: {short:?}");
        let again: Vec<bool> = (1..=turn)
            .map(|less| {
                instance.set_fuel(small - less);
                instance.call_dynamic("work", &[I32(1000)]).is_ok()
            })
            .collect();
        assert_eq!(short, again);
        // A bulk operation is charged by its size: a gas for each byte
        assert_eq!(
            used(&mut instance, "fill", 1 << 20) - used(&mut instance, "fill", 16),
            (1 << 20) - 16
        );

        let mut plain = gas_instance(false);
        assert_eq!(plain.fuel(), None);
        plain.set_fuel(1);
        plain.call_dynamic("work", &[I32(1000)]).unwrap();
    }

    /// What a vector's export `start` is called with (in a node: the number
    /// the code is entered under).
    const START_ARGUMENT: u64 = 1;

    /// What a call of `run` with `argument` does in an engine made with
    /// `options`, for each amount of gas in `given`: whether it ended, and
    /// the gas the store has left afterwards (also after a call that
    /// failed). What the module runs before the call (the function of its
    /// start section, its export `start`) runs on the same gas, and a
    /// module that fails there has not ended.
    fn gas_runs(
        options: EngineOptions,
        wasm: &[u8],
        argument: i32,
        given: &[u64],
    ) -> Vec<(bool, u64)> {
        use crate::engine::runtime::{InstanceLimits, Runtime};
        use crate::engine::Value::I32;
        let runtime = if options.pool_instances != 0 {
            Runtime::<()>::with_engine(EngineHandle::new(options).unwrap(), &[]).unwrap()
        } else {
            Runtime::<()>::new(options, &[]).unwrap()
        };
        let limits = crate::admission::VmOptions::default();
        let costs = crate::admission::admit_with(wasm, &limits, 0, crate::admission::Scope::Module)
            .unwrap()
            .costs;
        let module = runtime
            .engine()
            .compile_metered(wasm, &costs, None)
            .unwrap();
        given
            .iter()
            .map(|&gas| {
                // (a new instance each time: a call that failed leaves its
                // memory as it was)
                let mut instance = runtime
                    .instantiate(&module, (), InstanceLimits::of(&limits))
                    .unwrap();
                // THE NODE'S ORDER (claims-build.md, 4.4): the instance is
                // made, then given its gas, and only then does anything of
                // the module run: the function its start section names,
                // its export `start`, the call.
                instance.set_fuel(gas);
                let ended = instance.init(1 << 20, START_ARGUMENT).is_ok()
                    && instance.call_dynamic("run", &[I32(argument)]).is_ok();
                (ended, instance.fuel().unwrap())
            })
            .collect()
    }

    /// What a call uses, given far more than it needs.
    fn gas_used(options: EngineOptions, wasm: &[u8], argument: i32) -> u64 {
        const AMPLE: u64 = 1 << 40;
        let (ended, left) = gas_runs(options, wasm, argument, &[AMPLE])[0];
        assert!(ended);
        AMPLE - left
    }

    /// The engine of a claim's run, as the vectors of the unit are run.
    fn every_operator() -> EngineOptions {
        EngineOptions::unpooled(FloatProfile::Strict, false).metered_every_operator()
    }

    /// A GROW IS HELD TO THE GAS OF ITS RUN, AT THE GROW
    /// (claims-build.md, 4.1, "Memory"; `Instance::gate_grows`). The page
    /// here costs 250,000. This module grows by what it is called with,
    /// then writes one byte at address 0 and answers what the grow
    /// answered: a run the grow ended has written nothing.
    #[test]
    fn a_grow_the_gas_of_its_run_does_not_cover_ends_the_run_and_maps_nothing() {
        use crate::engine::runtime::{Grows, InstanceLimits, Runtime};
        use crate::engine::Value::I32;
        const PAGE: u64 = 250_000;
        let wasm = wat::parse_str(
            r#"(module (memory (export "memory") 1 8)
                 (func (export "run") (param $n i32) (result i32) (local $was i32)
                   (local.set $was (memory.grow (local.get $n)))
                   (i32.store8 (i32.const 0) (i32.const 7))
                   (local.get $was)))"#,
        )
        .unwrap();
        let runtime = Runtime::<()>::new(every_operator(), &[]).unwrap();
        let limits = crate::admission::VmOptions::default();
        let costs =
            crate::admission::admit_with(&wasm, &limits, 0, crate::admission::Scope::Module)
                .unwrap()
                .costs;
        let module = runtime
            .engine()
            .compile_metered(&wasm, &costs, None)
            .unwrap();
        let made = || {
            let mut instance = runtime
                .instantiate(&module, (), InstanceLimits::of(&limits))
                .unwrap();
            instance.gate_grows(PAGE);
            instance.set_fuel(1 << 40);
            instance.init(1 << 20, START_ARGUMENT).unwrap();
            instance
        };
        // One entry, given `gas`, that grows by `pages`: what the grow
        // answered (`None`: the run did not end), the gas the entry used,
        // the pages the memory has afterwards, whether the byte after the
        // grow was written, and what the gate was asked so far
        type Entry = (Option<i32>, u64, usize, bool, Grows);
        let enter =
            |instance: &mut crate::engine::runtime::Instance<()>, gas: u64, pages: i32| -> Entry {
                instance.memory_mut()[0] = 0;
                instance.set_fuel(gas);
                let answer = instance
                    .call_dynamic("run", &[I32(pages)])
                    .ok()
                    .map(|answer| match answer[0] {
                        I32(answer) => answer,
                        other => panic!("{other:?}"),
                    });
                (
                    answer,
                    gas - instance.fuel().unwrap(),
                    instance.memory().len() / 65536,
                    instance.memory()[0] == 7,
                    instance.grows(),
                )
            };
        let asked = |asked: u64, granted: u64, refused: bool| Grows {
            asked,
            granted,
            refused,
        };
        // What the whole entry counts (a `memory.grow` is 32, the
        // `i32.store8` 16, the other six 1 each), and what it has counted
        // when the grow is asked: the function, `local.get`, `memory.grow`
        const WHOLE: u64 = 6 + 16 + 32;
        const TO_THE_GROW: u64 = 2 + 32;

        // COVERED BY THE BOUND, to the unit: the run was given what two
        // pages cost. (THIS IS ALSO THE KNOWN GAP, pinned as it is and not
        // as it should be: claims-build.md, 4.1, "At the grow itself",
        // "WHAT DOES NOT, OPEN". By the grow the run has used 34 units
        // of that, the function, `local.get` and `memory.grow`, so it is
        // 34 short of the price and is granted the grow all the same;
        // its host finds it over when it draws for the pages. An engine
        // that hands its limiter the gas of the run refuses this grow.)
        assert_eq!(
            enter(&mut made(), 2 * PAGE, 2),
            (Some(1), WHOLE, 3, true, asked(1, 2, false))
        );
        // ONE UNIT UNDER: the run ends at the grow. Nothing is mapped, and
        // nothing after the grow has run: the byte is not written and the
        // count is what it was when the grow was asked.
        let mut under = made();
        let (answer, used, pages, written, grows) = enter(&mut under, 2 * PAGE - 1, 2);
        assert_eq!(
            (answer, pages, written, grows),
            (None, 1, false, asked(1, 0, true))
        );
        assert!(used <= TO_THE_GROW, "{used}");
        // NEVER -1 FOR GAS, and -1 as before for a grow the limits or the
        // memory's own maximum refuse, whatever gas the run has: it is
        // asked no price, and the run goes on.
        assert_eq!(
            enter(&mut made(), 100, 8),
            (Some(-1), WHOLE, 1, true, asked(0, 0, false))
        );
        // A grow by nothing costs nothing (the engine does not ask for it)
        assert_eq!(
            enter(&mut made(), 100, 0),
            (Some(1), WHOLE, 1, true, asked(0, 0, false))
        );
        // THE SAME FOR A GROW THE LIMITS OF THE INSTANCE REFUSE, with little
        // gas: this instance is held to two pages (its memory would let it
        // have eight). A grow to three answers -1, is asked no price, and
        // the run goes on; a grow to two is asked its price as any other.
        let two_pages = crate::admission::VmOptions {
            max_pages: 2,
            ..crate::admission::VmOptions::default()
        };
        let mut held = runtime
            .instantiate(&module, (), InstanceLimits::of(&two_pages))
            .unwrap();
        held.gate_grows(PAGE);
        held.set_fuel(1 << 40);
        held.init(1 << 20, START_ARGUMENT).unwrap();
        assert_eq!(
            enter(&mut held, 100, 2),
            (Some(-1), WHOLE, 1, true, asked(0, 0, false))
        );
        assert_eq!(enter(&mut held, 100, 1).0, None);
        assert_eq!(
            enter(&mut held, PAGE, 1),
            (Some(1), WHOLE, 2, true, asked(2, 1, true))
        );
        // WHAT IS GRANTED AND NOT YET DRAWN BY THE HOST IS KEPT BACK from
        // what the next entry is given: of 2 pages' worth, one page's is
        // owed for the page granted before.
        let mut twice = made();
        assert_eq!(enter(&mut twice, PAGE, 1).0, Some(1));
        assert_eq!(enter(&mut twice, 2 * PAGE, 2).0, None);
        // Once the host has drawn for the pages granted, the run has for
        // a grow all that it is given
        let mut paid = made();
        assert_eq!(enter(&mut paid, PAGE, 1).0, Some(1));
        paid.grown_paid();
        assert_eq!(
            enter(&mut paid, 2 * PAGE, 2),
            (Some(2), WHOLE, 4, true, asked(2, 3, false))
        );
        // AN INSTANCE WITH NO GATE grows as it always did
        let mut free = runtime
            .instantiate(&module, (), InstanceLimits::of(&limits))
            .unwrap();
        free.set_fuel(1 << 40);
        free.init(1 << 20, START_ARGUMENT).unwrap();
        assert_eq!(
            enter(&mut free, 100, 2),
            (Some(1), WHOLE, 3, true, Grows::default())
        );
    }

    /// A loop of `n` turns of nine operators, in a block; then one
    /// `local.get`. No operator in it is free under either table but
    /// `block` and `loop` themselves.
    const NINE_A_TURN: &str = r#"(module (memory (export "memory") 1)
        (func (export "run") (param $n i32) (result i32) (local $i i32)
          (block $done (loop $next
            (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br $next)))
          (local.get $i)))"#;

    const TWO_CALLS: &str = r#"(module (memory (export "memory") 1)
        (func $leaf (result i32) (i32.const 7))
        (func (export "run") (param i32) (result i32)
          (i32.add (call $leaf) (call $leaf))))"#;

    const FILL: &str = r#"(module (memory (export "memory") 1)
        (func (export "run") (param $n i32) (result i32)
          (memory.fill (i32.const 0) (i32.const 7) (local.get $n))
          (i32.const 0)))"#;

    /// A `br_table` of two entries in three blocks: 0 leaves the inmost
    /// and 1 the middle one, each to a `return` of its own; any other
    /// number leaves all three.
    const BR_TABLE: &str = r#"(module (memory (export "memory") 1)
        (func (export "run") (param $n i32) (result i32)
          (block $all
            (block $middle
              (block $inmost
                (br_table $inmost $middle $all (local.get $n)))
              (return (i32.const 10)))
            (return (i32.const 11)))
          (i32.const 12)))"#;

    /// One vector of the unit: a module, the argument `run` is called
    /// with, what the call has used when it ends, and the count by hand.
    struct Count {
        name: &'static str,
        text: &'static str,
        argument: i32,
        gas: u64,
        count: &'static str,
    }

    /// THE VECTORS OF THE UNIT OF A CLAIM'S GAS, each small enough to count
    /// by hand. `gas` is written as the sum `count` explains.
    fn counts() -> Vec<Count> {
        vec![
            Count {
                name: "one operator",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32) (i32.const 0)))"#,
                argument: 0,
                gas: 1 + 1,
                count: "1 the function that begins to run; 1 i32.const. end is nothing",
            },
            Count {
                name: "nop, drop and block are operators",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      nop nop nop (drop (i32.const 5)) (block nop) (i32.const 0)))"#,
                argument: 0,
                gas: 1 + 8,
                count: "1 the function; 8: nop nop nop i32.const drop block nop i32.const",
            },
            Count {
                name: "return",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32) (return (i32.const 0))))"#,
                argument: 0,
                gas: 1 + 2,
                count: "1 the function; 2: i32.const return",
            },
            Count {
                name: "a function that begins to run is one more",
                text: TWO_CALLS,
                argument: 0,
                gas: 1 + 2 * (64 + 1 + 1) + 1,
                count: "1 the function; twice 66: call 64, the function called 1, its i32.const 1; 1 i32.add",
            },
            Count {
                name: "a function entered through a table",
                text: r#"(module (memory (export "memory") 1)
                    (type $t (func (result i32)))
                    (table 1 funcref)
                    (elem (i32.const 0) $leaf)
                    (func $leaf (result i32) (i32.const 7))
                    (func (export "run") (param i32) (result i32)
                      (call_indirect (type $t) (i32.const 0))))"#,
                argument: 0,
                gas: 1 + (1 + 64) + 2,
                count: "1 the function; 65: i32.const 1, call_indirect 64; 2: the function called, its i32.const",
            },
            Count {
                name: "if, the first arm",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (if (result i32) (local.get $n)
                        (then (i32.const 1)) (else (i32.const 2)))))"#,
                argument: 1,
                gas: 1 + (1 + 8 + 1),
                count: "1 the function; 10: local.get 1, if 8, i32.const 1. else and end are nothing",
            },
            Count {
                name: "if, the other arm",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (if (result i32) (local.get $n)
                        (then (i32.const 1)) (else (i32.const 2)))))"#,
                argument: 0,
                gas: 1 + (1 + 8 + 1),
                count: "1 the function; 10: local.get 1, if 8, i32.const 1. else and end are nothing",
            },
            Count {
                name: "operators that are not reached",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      (block (br 0) nop nop) (i32.const 0)))"#,
                argument: 0,
                gas: 1 + 3,
                count: "1 the function; 3: block br i32.const. The two nop are not executed",
            },
            Count {
                name: "a loop of 100 turns",
                text: NINE_A_TURN,
                argument: 100,
                gas: 1 + 2 + 100 * (8 + 4) + (3 + 4) + 1,
                count: "1 the function; 2: block loop, once each; 100 turns of 12: eight operators 1 each and br_if 4, which does not leave; 7 of the turn that leaves: local.get local.get i32.ge_u 1 each, br_if 4; 1 local.get",
            },
            Count {
                name: "a loop of no turn",
                text: NINE_A_TURN,
                argument: 0,
                gas: 1 + 2 + (3 + 4) + 1,
                count: "1 the function; 2: block loop; 7 of the turn that leaves: local.get local.get i32.ge_u 1 each, br_if 4; 1 local.get",
            },
            Count {
                name: "memory.fill of 4096 bytes",
                text: FILL,
                argument: 4096,
                gas: 1 + (4 + 128) + 4096,
                count: "1 the function; 132: i32.const i32.const local.get i32.const 1 each, memory.fill 128; 4096 bytes",
            },
            Count {
                name: "memory.fill of 64 bytes, the size a constant",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      (memory.fill (i32.const 0) (i32.const 7) (i32.const 64))
                      (i32.const 0)))"#,
                argument: 0,
                gas: 1 + (4 + 128) + 64,
                count: "1 the function; 132: four i32.const 1 each, memory.fill 128; 64 bytes",
            },
            Count {
                name: "memory.copy of 4096 bytes",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (memory.copy (i32.const 0) (i32.const 8192) (local.get $n))
                      (i32.const 0)))"#,
                argument: 4096,
                gas: 1 + (4 + 32) + 4096,
                count: "1 the function; 36: i32.const i32.const local.get i32.const 1 each, memory.copy 32; 4096 bytes",
            },
            Count {
                name: "memory.init of 16 bytes",
                text: r#"(module (memory (export "memory") 1)
                    (data $d "0123456789abcdef")
                    (func (export "run") (param $n i32) (result i32)
                      (memory.init $d (i32.const 0) (i32.const 0) (local.get $n))
                      (i32.const 0)))"#,
                argument: 16,
                gas: 1 + (4 + 8) + 16,
                count: "1 the function; 12: i32.const i32.const local.get i32.const 1 each, memory.init 8; 16 bytes",
            },
            Count {
                name: "memory.grow of 3 pages, granted",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (memory.grow (local.get $n))))"#,
                argument: 3,
                gas: 1 + (1 + 32),
                count: "1 the function; 33: local.get 1, memory.grow 32; nothing for the 3 pages",
            },
            Count {
                name: "memory.grow of 3 pages, granted, the pages a constant",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      (memory.grow (i32.const 3))))"#,
                argument: 0,
                gas: 1 + (1 + 32),
                count: "1 the function; 33: i32.const 1, memory.grow 32; nothing for the 3 pages",
            },
            Count {
                name: "memory.grow of 1 page, refused",
                text: r#"(module (memory (export "memory") 1 1)
                    (func (export "run") (param $n i32) (result i32)
                      (memory.grow (local.get $n))))"#,
                argument: 1,
                gas: 1 + (1 + 32),
                count: "1 the function; 33: local.get 1, memory.grow 32; nothing for the page",
            },
            Count {
                name: "memory.grow of 1 page, refused, the pages a constant",
                text: r#"(module (memory (export "memory") 1 1)
                    (func (export "run") (param i32) (result i32)
                      (memory.grow (i32.const 1))))"#,
                argument: 0,
                gas: 1 + (1 + 32),
                count: "1 the function; 33: i32.const 1, memory.grow 32; nothing for the page",
            },
            Count {
                name: "memory.grow of 1 page, refused, the constant read from a local",
                text: r#"(module (memory (export "memory") 1 1)
                    (func (export "run") (param i32) (result i32) (local $p i32)
                      (local.set $p (i32.const 1))
                      (memory.grow (local.get $p))))"#,
                argument: 0,
                gas: 1 + (3 + 32),
                count: "1 the function; 35: i32.const local.set local.get 1 each, memory.grow 32; nothing for the page",
            },
            Count {
                name: "memory.grow of 1 page, refused, the constant read from a local in a loop",
                text: r#"(module (memory (export "memory") 1 1)
                    (func (export "run") (param i32) (result i32) (local $p i32) (local $r i32)
                      (local.set $p (i32.const 1))
                      (loop $next
                        (local.set $r (memory.grow (local.get $p)))
                        (br_if $next (i32.const 0)))
                      (local.get $r)))"#,
                argument: 0,
                gas: 1 + (7 + 32 + 4),
                count: "1 the function; 43: i32.const local.set loop local.get 1 each, memory.grow 32, local.set i32.const 1 each, br_if 4, local.get 1; nothing for the page",
            },
            Count {
                name: "table.fill of 10 elements",
                text: r#"(module (memory (export "memory") 1)
                    (table 16 funcref)
                    (func (export "run") (param $n i32) (result i32)
                      (table.fill (i32.const 0) (ref.null func) (local.get $n))
                      (i32.const 0)))"#,
                argument: 10,
                gas: 1 + 5 + 10,
                count: "1 the function; 5: i32.const ref.null local.get table.fill i32.const; 10 elements",
            },
            Count {
                name: "table.copy of 8 elements",
                text: r#"(module (memory (export "memory") 1)
                    (table 16 funcref)
                    (func (export "run") (param $n i32) (result i32)
                      (table.copy (i32.const 0) (i32.const 8) (local.get $n))
                      (i32.const 0)))"#,
                argument: 8,
                gas: 1 + (4 + 4) + 8,
                count: "1 the function; 8: i32.const i32.const local.get i32.const 1 each, table.copy 4; 8 elements",
            },
            Count {
                name: "table.init of 4 elements",
                text: r#"(module (memory (export "memory") 1)
                    (table 16 funcref)
                    (elem $e func $leaf $leaf $leaf $leaf)
                    (func $leaf (result i32) (i32.const 7))
                    (func (export "run") (param $n i32) (result i32)
                      (table.init $e (i32.const 0) (i32.const 0) (local.get $n))
                      (i32.const 0)))"#,
                argument: 4,
                gas: 1 + (4 + 4) + 4,
                count: "1 the function; 8: i32.const i32.const local.get i32.const 1 each, table.init 4; 4 elements",
            },
            Count {
                name: "table.grow of 5 elements, granted",
                text: r#"(module (memory (export "memory") 1)
                    (table 1 funcref)
                    (func (export "run") (param $n i32) (result i32)
                      (table.grow (ref.null func) (local.get $n))))"#,
                argument: 5,
                gas: 1 + (2 + 16),
                count: "1 the function; 18: ref.null local.get 1 each, table.grow 16; nothing for the 5 elements",
            },
            Count {
                name: "table.grow of 1 element, refused",
                text: r#"(module (memory (export "memory") 1)
                    (table 1 1 funcref)
                    (func (export "run") (param $n i32) (result i32)
                      (table.grow (ref.null func) (local.get $n))))"#,
                argument: 1,
                gas: 1 + (2 + 16),
                count: "1 the function; 18: ref.null local.get 1 each, table.grow 16; nothing for the element",
            },
            Count {
                name: "table.grow of 1 element, refused, the elements a constant",
                text: r#"(module (memory (export "memory") 1)
                    (table 1 1 funcref)
                    (func (export "run") (param i32) (result i32)
                      (table.grow (ref.null func) (i32.const 1))))"#,
                argument: 0,
                gas: 1 + (2 + 16),
                count: "1 the function; 18: ref.null i32.const 1 each, table.grow 16; nothing for the element",
            },
            // THE OPERATORS THAT WEIGH MORE THAN 1 (claims-build.md, 4.1,
            // "The weights"), each beside plain ones
            Count {
                name: "loads of every width",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      (i32.add
                        (i32.add (i32.load (i32.const 0)) (i32.load8_s (i32.const 4)))
                        (i32.add
                          (i32.load16_u (i32.const 8))
                          (i32.wrap_i64
                            (i64.add (i64.load (i32.const 16)) (i64.load32_u (i32.const 24))))))))"#,
                argument: 0,
                gas: 1 + 5 * (1 + 16) + 5,
                count: "1 the function; five times 17: i32.const 1 and a load 16 (i32.load i32.load8_s i32.load16_u i64.load i64.load32_u); 5: i32.add i32.add i32.add i64.add i32.wrap_i64",
            },
            // (with `i32.load8_u`, which the case of an active data segment
            // has, these are the twelve integer loads)
            Count {
                name: "the other integer loads",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      (i32.add
                        (i32.load16_s (i32.const 0))
                        (i32.wrap_i64
                          (i64.add
                            (i64.add (i64.load8_s (i32.const 8)) (i64.load8_u (i32.const 9)))
                            (i64.add
                              (i64.add (i64.load16_s (i32.const 10)) (i64.load16_u (i32.const 12)))
                              (i64.load32_s (i32.const 16))))))))"#,
                argument: 0,
                gas: 1 + 6 * (1 + 16) + 6,
                count: "1 the function; six times 17: i32.const 1 and a load 16 (i32.load16_s i64.load8_s i64.load8_u i64.load16_s i64.load16_u i64.load32_s); 6: i64.add i64.add i64.add i64.add i32.wrap_i64 i32.add",
            },
            Count {
                name: "stores of every width",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (i32.store (i32.const 0) (local.get $n))
                      (i32.store8 (i32.const 4) (local.get $n))
                      (i32.store16 (i32.const 6) (local.get $n))
                      (i64.store (i32.const 8) (i64.const 1))
                      (i64.store8 (i32.const 16) (i64.const 2))
                      (i64.store16 (i32.const 18) (i64.const 3))
                      (i64.store32 (i32.const 20) (i64.const 4))
                      (i32.const 0)))"#,
                argument: 7,
                gas: 1 + 7 * (2 + 16) + 1,
                count: "1 the function; seven times 18: the address and the value 1 each and a store 16 (i32.store i32.store8 i32.store16 i64.store i64.store8 i64.store16 i64.store32: the seven integer stores); 1 i32.const",
            },
            Count {
                name: "br_table, to an entry",
                text: BR_TABLE,
                argument: 1,
                gas: 1 + 3 + (1 + 8) + 2,
                count: "1 the function; 3: block block block; 9: local.get 1, br_table 8; 2 where the entry leaves to: i32.const return",
            },
            Count {
                name: "br_table, past its entries",
                text: BR_TABLE,
                argument: 7,
                gas: 1 + 3 + (1 + 8) + 1,
                count: "1 the function; 3: block block block; 9: local.get 1, br_table 8, the same whichever way it leaves; 1 i32.const",
            },
            Count {
                name: "i32 division and remainder",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (i32.rem_u
                        (i32.div_s (local.get $n) (i32.const 3))
                        (i32.rem_s (i32.div_u (local.get $n) (i32.const 2)) (i32.const 7)))))"#,
                argument: 100,
                gas: 1 + 5 + 4 * 4,
                count: "1 the function; 5: local.get i32.const local.get i32.const i32.const; four times 4: i32.div_s i32.div_u i32.rem_s i32.rem_u",
            },
            Count {
                name: "i64 division and remainder",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32) (local $w i64)
                      (local.set $w (i64.extend_i32_u (local.get $n)))
                      (i32.wrap_i64
                        (i64.rem_u
                          (i64.div_s (local.get $w) (i64.const 3))
                          (i64.rem_s (i64.div_u (local.get $w) (i64.const 2)) (i64.const 7))))))"#,
                argument: 100,
                gas: 1 + 9 + 4 * 4,
                count: "1 the function; 9: local.get i64.extend_i32_u local.set local.get i64.const local.get i64.const i64.const i32.wrap_i64; four times 4: i64.div_s i64.div_u i64.rem_s i64.rem_u",
            },
            Count {
                name: "popcnt",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param $n i32) (result i32)
                      (i32.add
                        (i32.popcnt (local.get $n))
                        (i32.wrap_i64 (i64.popcnt (i64.const 255))))))"#,
                argument: 7,
                gas: 1 + 4 + 2 * 4,
                count: "1 the function; 4: local.get i64.const i32.wrap_i64 i32.add; twice 4: i32.popcnt i64.popcnt",
            },
            Count {
                name: "elem.drop",
                text: r#"(module (memory (export "memory") 1)
                    (table 4 funcref)
                    (elem $e func $leaf $leaf)
                    (func $leaf (result i32) (i32.const 7))
                    (func (export "run") (param i32) (result i32)
                      (elem.drop $e) (elem.drop $e) (i32.const 0)))"#,
                argument: 0,
                gas: 1 + 2 * 8 + 1,
                count: "1 the function; twice 8: elem.drop, the second of a segment already dropped; 1 i32.const",
            },
            // WHAT A MODULE RUNS BEFORE THE CALL, AND WHAT IS DONE FOR IT
            // WHEN ITS INSTANCE IS MADE (claims-build.md, 4.4, "The order
            // of calls")
            Count {
                name: "a start section: its function runs first, on the call's gas",
                text: r#"(module (memory (export "memory") 1)
                    (global $g (mut i32) (i32.const 0))
                    (func $begin (global.set $g (i32.const 5)))
                    (start $begin)
                    (func (export "run") (param i32) (result i32) (global.get $g)))"#,
                argument: 0,
                gas: 3 + 2,
                count: "3 before the call: the start section's function, its i32.const and its global.set; then 1 the function, 1 global.get. Nothing for the global's initialiser",
            },
            Count {
                name: "an export start: it runs before the call, on the call's gas",
                text: r#"(module (memory (export "memory") 1)
                    (global $g (mut i64) (i64.const 0))
                    (func (export "start") (param $service i64)
                      (global.set $g (local.get $service)))
                    (func (export "run") (param i32) (result i32) (i32.const 0)))"#,
                argument: 0,
                gas: 3 + 2,
                count: "3 before the call: the function start, its local.get and its global.set; then 1 the function, 1 i32.const",
            },
            Count {
                name: "a start section, then the export start",
                text: r#"(module (memory (export "memory") 1)
                    (global $g (mut i32) (i32.const 0))
                    (func $begin (global.set $g (i32.const 1)))
                    (start $begin)
                    (func (export "start") (param i64)
                      (if (global.get $g) (then nop nop nop)))
                    (func (export "run") (param i32) (result i32) (i32.const 0)))"#,
                argument: 0,
                gas: 3 + (5 + 8) + 2,
                count: "3: the start section's function, i32.const, global.set; 13: the function start 1, global.get 1, if 8, and the three nop, which run only because the start section's function ran before it; then 1 the function, 1 i32.const",
            },
            Count {
                name: "an active data segment",
                text: r#"(module (memory (export "memory") 1)
                    (data (i32.const 16) "0123456789abcdef")
                    (func (export "run") (param i32) (result i32)
                      (i32.load8_u (i32.const 16))))"#,
                argument: 0,
                gas: 1 + (1 + 16),
                count: "1 the function; 17: i32.const 1, i32.load8_u 16. Nothing for the 16 bytes the segment places when the instance is made",
            },
            Count {
                name: "an active table segment",
                text: r#"(module (memory (export "memory") 1)
                    (type $t (func (result i32)))
                    (table 4 funcref)
                    (elem (i32.const 0) $leaf $leaf $leaf $leaf)
                    (func $leaf (result i32) (i32.const 7))
                    (func (export "run") (param i32) (result i32)
                      (call_indirect (type $t) (i32.const 3))))"#,
                argument: 0,
                gas: 1 + (1 + 64) + 2,
                count: "1 the function; 65: i32.const 1, call_indirect 64; 2: the function called, its i32.const. Nothing for the 4 elements the segment places when the instance is made",
            },
        ]
    }

    /// One vector of where the engine looks at the gas left: a module, a
    /// call, what the call uses, where the engine looks, and the largest
    /// amount of gas with which the call fails.
    struct Limit {
        name: &'static str,
        text: &'static str,
        argument: i32,
        gas: u64,
        fails_with: u64,
        looks: &'static str,
    }

    fn limits() -> Vec<Limit> {
        vec![
            Limit {
                name: "the head of each turn of a loop",
                text: NINE_A_TURN,
                argument: 100,
                gas: 1211,
                fails_with: 1203,
                looks: "the last look is at the head of the turn that leaves, with 1203 used; 8 more follow it",
            },
            Limit {
                name: "where a function begins",
                text: TWO_CALLS,
                argument: 0,
                gas: 134,
                fails_with: 132,
                looks: "the last look is where the second call's function begins, with 132 used (two calls at 64 among them); 2 more follow it",
            },
            Limit {
                name: "after a bulk operator",
                text: FILL,
                argument: 4096,
                gas: 4229,
                fails_with: 4228,
                looks: "the last look is after the fill, with 4228 used (the fill's 128 among them); 1 more follows it",
            },
            Limit {
                name: "what a start section's function uses is the call's",
                text: r#"(module (memory (export "memory") 1)
                    (func $begin nop nop nop nop nop nop nop nop)
                    (start $begin)
                    (func (export "run") (param i32) (result i32) (i32.const 0)))"#,
                argument: 0,
                gas: 11,
                fails_with: 10,
                looks: "the start section's function has used 9 when it ends; the last look is where run begins, with 10 used; 1 more follows it",
            },
        ]
    }

    /// One vector of code that never ends: a module, and what in it loops
    /// for ever. Whatever gas it is given, it stops when that is used.
    struct NoEnd {
        name: &'static str,
        text: &'static str,
    }

    /// The amounts each [`NoEnd`] is given.
    const NO_END_GIVEN: [u64; 4] = [1, 2, 1000, 1_000_000];

    fn no_ends() -> Vec<NoEnd> {
        vec![
            NoEnd {
                name: "a start section whose function loops for ever",
                text: r#"(module (memory (export "memory") 1)
                    (func $begin (loop $again (br $again)))
                    (start $begin)
                    (func (export "run") (param i32) (result i32) (i32.const 0)))"#,
            },
            NoEnd {
                name: "an export start that loops for ever",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "start") (param i64) (loop $again (br $again)))
                    (func (export "run") (param i32) (result i32) (i32.const 0)))"#,
            },
            NoEnd {
                name: "a call that loops for ever",
                text: r#"(module (memory (export "memory") 1)
                    (func (export "run") (param i32) (result i32)
                      (loop $again (br $again)) (i32.const 0)))"#,
            },
        ]
    }

    /// Where the vectors of the unit are: the file both node programs
    /// read.
    fn unit_vector_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../doc/consensus/vectors/claim-gas-unit.json")
    }

    fn one_line(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn quoted(text: &str) -> String {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    }

    fn hex_of(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn bytes_of(hex: &str) -> Vec<u8> {
        assert!(hex.len() % 2 == 0);
        (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// The vector file as the tables above make it.
    fn unit_vector_text() -> String {
        let about = "gofractally/psibase#3275, step 4: the unit of a claim's gas, which is what the engine counts for a run of verify code under the node's cost table (claims.md, section 7; claims-build.md, 4.1 and 4.4). Every module exports `run`, a function of one i32 parameter and one i32 result. A case is run IN THE ORDER A NODE ENTERS A CLAIM'S CODE: an instance of `module` is made (the bytes, as hex; `text` is the same module as text), which places its active segments and its globals and runs nothing of the module; THEN it is given its gas; then the function its start section names is run, if it has one; then its export `start` is called with the i64 1, if it has one; then `run` is called with `argument`. In `counts`, `gas` is what all of that has used when the call ends, given more than it needs, and `count` says how to count it by hand. In `limits`, `gas` is the same, and `given` says for each amount of gas whether the call ends and, where it does, what is left. In `no_end` the module never ends: with each amount of `given` it fails, wherever in that order it loops, and nothing is left.";
        let rule = [
            "1 for each operator executed, but else and end, which are nothing, and but the operators that weigh more: 16 a load of any width, 16 a store of any width, 64 a call, 64 a call_indirect, 8 an if, 4 a br_if, 8 a br_table, 4 an integer div or rem, 4 an integer popcnt, 32 a memory.copy, 8 a memory.init, 128 a memory.fill, 32 a memory.grow, 4 a table.copy, 4 a table.init, 16 a table.grow, 8 an elem.drop (the whole table, entry by entry: claim-gas-costs.json)",
            "1 more for each function of the module that begins to run, called by the module or entered from outside",
            "1 more for each byte of a memory.fill, memory.copy or memory.init",
            "1 more for each element of a table.fill, table.copy or table.init",
            "nothing more for a memory.grow or a table.grow: each is the operator's own weight, whatever is asked and whatever is granted",
            "the engine looks at the gas left where a function begins, at the head of each turn of a loop and after a bulk operator (a fill, a copy or an init, of memory or of a table; not a grow) whose size is not a constant of at most 128, and stops a call that has by then used as much as it was given, or more",
            "a limit R is held exactly by giving R + 1: the call is over R exactly where it fails for gas or ends with nothing left",
            "everything the module itself runs is counted, in this order: the function its start section names, its export start, the call. The gas is given after the instance is made and before any of them",
            "nothing for making the instance: the bytes of an active data segment, the elements of an active table segment and the initialiser of a global are placed before the gas is given, and are no part of any count",
        ];
        let mut out = String::from("{\n");
        out += &format!("  \"about\": {},\n", quoted(about));
        out += "  \"rule\": [\n";
        for (i, line) in rule.iter().enumerate() {
            let comma = if i + 1 < rule.len() { "," } else { "" };
            out += &format!("    {}{comma}\n", quoted(line));
        }
        out += "  ],\n  \"counts\": [\n";
        let counts = counts();
        for (i, case) in counts.iter().enumerate() {
            let comma = if i + 1 < counts.len() { "," } else { "" };
            out += "    {\n";
            out += &format!("      \"name\": {},\n", quoted(case.name));
            out += &format!("      \"text\": {},\n", quoted(&one_line(case.text)));
            out += &format!(
                "      \"module\": {},\n",
                quoted(&hex_of(&wat::parse_str(case.text).unwrap()))
            );
            out += &format!("      \"argument\": {},\n", case.argument);
            out += &format!("      \"gas\": {},\n", case.gas);
            out += &format!("      \"count\": {}\n", quoted(case.count));
            out += &format!("    }}{comma}\n");
        }
        out += "  ],\n  \"limits\": [\n";
        let limits = limits();
        for (i, case) in limits.iter().enumerate() {
            let comma = if i + 1 < limits.len() { "," } else { "" };
            out += "    {\n";
            out += &format!("      \"name\": {},\n", quoted(case.name));
            out += &format!("      \"text\": {},\n", quoted(&one_line(case.text)));
            out += &format!(
                "      \"module\": {},\n",
                quoted(&hex_of(&wat::parse_str(case.text).unwrap()))
            );
            out += &format!("      \"argument\": {},\n", case.argument);
            out += &format!("      \"gas\": {},\n", case.gas);
            out += &format!("      \"looks\": {},\n", quoted(case.looks));
            out += "      \"given\": [\n";
            let given: Vec<u64> = (case.gas.saturating_sub(10)..=case.gas + 3).collect();
            for (j, gas) in given.iter().enumerate() {
                let comma = if j + 1 < given.len() { "," } else { "" };
                if *gas <= case.fails_with {
                    out += &format!("        {{\"gas\": {gas}, \"ends\": false}}{comma}\n");
                } else {
                    out += &format!(
                        "        {{\"gas\": {gas}, \"ends\": true, \"left\": {}}}{comma}\n",
                        gas.saturating_sub(case.gas)
                    );
                }
            }
            out += "      ]\n";
            out += &format!("    }}{comma}\n");
        }
        out += "  ],\n  \"no_end\": [\n";
        let no_ends = no_ends();
        let given: Vec<String> = NO_END_GIVEN.iter().map(u64::to_string).collect();
        for (i, case) in no_ends.iter().enumerate() {
            let comma = if i + 1 < no_ends.len() { "," } else { "" };
            out += "    {\n";
            out += &format!("      \"name\": {},\n", quoted(case.name));
            out += &format!("      \"text\": {},\n", quoted(&one_line(case.text)));
            out += &format!(
                "      \"module\": {},\n",
                quoted(&hex_of(&wat::parse_str(case.text).unwrap()))
            );
            out += &format!("      \"given\": [{}]\n", given.join(", "));
            out += &format!("    }}{comma}\n");
        }
        out += "  ]\n}\n";
        out
    }

    /// A value of the vector file. Read here by hand: the tests of the
    /// engine crate have no JSON library, and the file needs little of
    /// one (no escape but of `"` and `\`, no number but a whole one).
    #[derive(Debug)]
    enum Json {
        Flag(bool),
        Number(u64),
        Text(String),
        List(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn read(text: &str) -> Json {
            let bytes = text.as_bytes();
            let mut at = 0;
            let value = Json::value(bytes, &mut at);
            Json::space(bytes, &mut at);
            assert_eq!(at, bytes.len(), "something follows the value");
            value
        }

        fn space(bytes: &[u8], at: &mut usize) {
            while *at < bytes.len() && bytes[*at].is_ascii_whitespace() {
                *at += 1;
            }
        }

        /// Reads over `byte`, which must be next.
        fn expect(bytes: &[u8], at: &mut usize, byte: u8) {
            Json::space(bytes, at);
            assert_eq!(bytes[*at], byte, "at byte {at}");
            *at += 1;
        }

        /// Whether `close` is next (read over then); otherwise a comma is
        /// read over before every member but the first.
        fn closes(bytes: &[u8], at: &mut usize, close: u8, first: bool) -> bool {
            Json::space(bytes, at);
            if bytes[*at] == close {
                *at += 1;
                return true;
            }
            if !first {
                Json::expect(bytes, at, b',');
            }
            false
        }

        fn value(bytes: &[u8], at: &mut usize) -> Json {
            Json::space(bytes, at);
            match bytes[*at] {
                b'{' => {
                    *at += 1;
                    let mut members = Vec::new();
                    while !Json::closes(bytes, at, b'}', members.is_empty()) {
                        let Json::Text(name) = Json::value(bytes, at) else {
                            panic!("a member has no name, at byte {at}")
                        };
                        Json::expect(bytes, at, b':');
                        members.push((name, Json::value(bytes, at)));
                    }
                    Json::Object(members)
                }
                b'[' => {
                    *at += 1;
                    let mut values = Vec::new();
                    while !Json::closes(bytes, at, b']', values.is_empty()) {
                        values.push(Json::value(bytes, at));
                    }
                    Json::List(values)
                }
                b'"' => {
                    *at += 1;
                    let mut text = Vec::new();
                    while bytes[*at] != b'"' {
                        if bytes[*at] == b'\\' {
                            *at += 1;
                            assert!(matches!(bytes[*at], b'"' | b'\\'), "at byte {at}");
                        }
                        text.push(bytes[*at]);
                        *at += 1;
                    }
                    *at += 1;
                    Json::Text(String::from_utf8(text).unwrap())
                }
                b't' | b'f' => {
                    let flag = bytes[*at] == b't';
                    let word: &[u8] = if flag { b"true" } else { b"false" };
                    assert!(bytes[*at..].starts_with(word), "at byte {at}");
                    *at += word.len();
                    Json::Flag(flag)
                }
                b'0'..=b'9' => {
                    let from = *at;
                    while *at < bytes.len() && bytes[*at].is_ascii_digit() {
                        *at += 1;
                    }
                    Json::Number(
                        std::str::from_utf8(&bytes[from..*at])
                            .unwrap()
                            .parse()
                            .unwrap(),
                    )
                }
                other => panic!("byte {other:#x} at {at}"),
            }
        }

        fn get(&self, name: &str) -> Option<&Json> {
            let Json::Object(members) = self else {
                panic!("not an object: {self:?}")
            };
            members
                .iter()
                .find(|(member, _)| member == name)
                .map(|(_, value)| value)
        }

        fn member(&self, name: &str) -> &Json {
            self.get(name).unwrap_or_else(|| panic!("no member {name}"))
        }

        fn text(&self) -> &str {
            let Json::Text(text) = self else {
                panic!("not text: {self:?}")
            };
            text
        }

        fn number(&self) -> u64 {
            let Json::Number(number) = self else {
                panic!("not a number: {self:?}")
            };
            *number
        }

        fn flag(&self) -> bool {
            let Json::Flag(flag) = self else {
                panic!("not true or false: {self:?}")
            };
            *flag
        }

        fn list(&self) -> &[Json] {
            let Json::List(values) = self else {
                panic!("not a list: {self:?}")
            };
            values
        }
    }

    /// The vector file, read. It is what the tables of this file make
    /// (`PSIZAM_WRITE_CLAIM_GAS_UNIT_VECTORS=1` writes it again), so that a
    /// change of a module or of a count is a change of the file.
    fn unit_vectors() -> Json {
        let text = unit_vector_text();
        let path = unit_vector_path();
        if std::env::var_os("PSIZAM_WRITE_CLAIM_GAS_UNIT_VECTORS").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let recorded =
            std::fs::read_to_string(&path).expect("doc/consensus/vectors/claim-gas-unit.json");
        assert!(
            recorded == text,
            "claim-gas-unit.json is not what the tables of this test make"
        );
        Json::read(&recorded)
    }

    /// Where the cost table of a claim's run is written out, entry by
    /// entry: the file both node programs read.
    fn cost_vector_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../doc/consensus/vectors/claim-gas-costs.json")
    }

    /// Every entry of a cost table by its name, in the engine's order: the
    /// operators, and the entries for work whose size is known only as it
    /// runs. Read from the table's own listing of itself, so that an entry
    /// the engine gains is an entry here.
    fn cost_entries(table: &wasmtime::OperatorCost) -> [Vec<(String, u64)>; 2] {
        let mut entries = [Vec::new(), Vec::new()];
        let mut by_size = 0;
        for line in format!("{table:#?}").lines() {
            let line = line.trim().trim_end_matches(',');
            if line.starts_with("variable:") {
                by_size = 1;
                continue;
            }
            // (the lines that open and close the listing have no entry)
            let Some((name, cost)) = line.split_once(": ") else {
                continue;
            };
            let cost = cost.parse().unwrap_or_else(|_| panic!("{line}"));
            entries[by_size].push((name.to_string(), cost));
        }
        entries
    }

    /// The cost vector file as the node's table makes it.
    fn cost_vector_text() -> String {
        let about = "gofractally/psibase#3275, step 4: the cost table the node gives the engine for a run of verify code, WHOLE (claims.md, section 7; claims-build.md, 4.1). `operators`: what each operator the engine knows counts where it is executed, by the engine's name for it, in the engine's order: 1 for every one but Else and End, which count nothing, and but the ones that weigh more (every load 16 and every store 16, the 7 atomic loads and the 7 atomic stores among them, while every other atomic operator counts 1; every call 64: Call, ReturnCall, CallIndirect, ReturnCallIndirect, CallRef, ReturnCallRef; If 8; BrIf 4; BrTable 8; MemoryCopy 32; MemoryInit 8; TableCopy 4; TableInit 4; the integer div and rem 4; the integer popcnt 4; ElemDrop 8; TableGrow 16; MemoryGrow 32; MemoryFill 128). An entry is one byte: no weight can be over 255. `bySize`: what is counted more for each byte, page or element of an operator whose work has a size. The engine counts one thing this table does not hold: 1 for each function of the module that begins to run. `node`: what the node draws from the same gas besides, which the engine does not count: `call` for each call to the node but `abortMessage`, before the call is looked at; `byteCopied` for each byte the node copies out of or into the caller's memory; `byteHashed` for each byte `sha256` hashes, in place of `byteCopied`; and for each page of `pageBytes` bytes that an instance of verify code holds (those its memory is made with and those it grows by, each once) the chain's `setup` divided by `pagesASetup`, rounded down. The Rust node's engine crate makes this file from the table it gives the engine and fails where the two differ, so that an engine whose own table changes (an operator it gains, a cost it sets otherwise) cannot change a count unseen.";
        let [operators, by_size] = cost_entries(&every_operator_cost());
        let mut out = String::from("{\n");
        out += &format!("  \"about\": {},\n", quoted(about));
        let node = vec![
            ("call".to_string(), claim_draws::CALL),
            ("byteCopied".to_string(), claim_draws::BYTE_COPIED),
            ("byteHashed".to_string(), claim_draws::BYTE_HASHED),
            ("pagesASetup".to_string(), claim_draws::PAGES_A_SETUP),
            ("pageBytes".to_string(), claim_draws::PAGE_BYTES),
        ];
        for (member, entries, last) in [
            ("operators", &operators, false),
            ("bySize", &by_size, false),
            ("node", &node, true),
        ] {
            out += &format!("  \"{member}\": {{\n");
            for (i, (name, cost)) in entries.iter().enumerate() {
                let comma = if i + 1 < entries.len() { "," } else { "" };
                out += &format!("    {}: {cost}{comma}\n", quoted(name));
            }
            out += if last { "  }\n" } else { "  },\n" };
        }
        out += "}\n";
        out
    }

    /// THE WHOLE COST TABLE OF A CLAIM'S RUN, ENTRY BY ENTRY. The node's
    /// table is the engine's own with some entries set
    /// ([`every_operator_cost`]), so an engine whose own table changes
    /// would change a count with no line of this crate changing. Here
    /// every entry is held: to the rule (1 for every operator, or its
    /// weight where it has one, nothing for `else` and `end`; 1 for each
    /// byte or element of a fill, a copy or an init, nothing for a page or
    /// an element of a grow), and to the
    /// vector file, which lists them all
    /// (`PSIZAM_WRITE_CLAIM_GAS_COST_VECTORS=1` writes it again).
    #[test]
    fn the_cost_of_every_operator_is_written_out() {
        let [operators, by_size] = cost_entries(&every_operator_cost());
        let mut weighted = 0;
        for (name, cost) in &operators {
            let rule = match name.as_str() {
                "Else" | "End" => 0,
                // every load and every store, of any width and kind
                load if load.contains("Load") => 16,
                store if store.contains("Store") => 16,
                "I32DivS" | "I32DivU" | "I32RemS" | "I32RemU" => 4,
                "I64DivS" | "I64DivU" | "I64RemS" | "I64RemU" => 4,
                "I32Popcnt" | "I64Popcnt" => 4,
                // every call: by its number, through a table, through a
                // reference; and each as a tail call
                "Call" | "ReturnCall" => 64,
                "CallIndirect" | "ReturnCallIndirect" => 64,
                "CallRef" | "ReturnCallRef" => 64,
                "If" => 8,
                "BrIf" => 4,
                "BrTable" => 8,
                "MemoryCopy" => 32,
                "MemoryInit" => 8,
                "TableCopy" => 4,
                "TableInit" => 4,
                "ElemDrop" => 8,
                "TableGrow" => 16,
                "MemoryGrow" => 32,
                "MemoryFill" => 128,
                _ => 1,
            };
            weighted += usize::from(rule > 1);
            assert_eq!(*cost, rule, "{name}");
        }
        // (38 loads, 21 stores, 8 of div and rem, 2 popcnt, 6 calls, 3
        // that jump, and the eight that stand alone: `memory.copy`,
        // `memory.init`, `memory.fill`, `memory.grow`, `table.copy`,
        // `table.init`, `table.grow`, `elem.drop`)
        assert_eq!(weighted, 38 + 21 + 8 + 2 + 6 + 3 + 8);
        // (the listing was read: these are operators every module has)
        for name in [
            "Unreachable",
            "Nop",
            "Block",
            "Loop",
            "If",
            "Else",
            "End",
            "Br",
            "BrIf",
            "Return",
            "Call",
            "CallIndirect",
            "Drop",
            "Select",
            "LocalGet",
            "I32Const",
            "I32Add",
            "MemoryGrow",
            "MemoryFill",
            "MemoryCopy",
            "MemoryInit",
            "TableGrow",
            "TableFill",
        ] {
            assert!(operators.iter().any(|(entry, _)| entry == name), "{name}");
        }
        assert!(operators.len() > 400, "{}", operators.len());
        let by_size: Vec<(&str, u64)> = by_size
            .iter()
            .map(|(name, cost)| (name.as_str(), *cost))
            .collect();
        assert_eq!(
            by_size,
            [
                ("memory_copy_per_byte", 1),
                ("memory_fill_per_byte", 1),
                ("memory_init_per_byte", 1),
                ("memory_grow_per_page", 0),
                ("table_copy_per_element", 1),
                ("table_fill_per_element", 1),
                ("table_init_per_element", 1),
                ("table_grow_per_element", 0),
                // (of a proposal the node does not admit: the engine's own)
                ("array_copy_per_element", 1),
                ("array_fill_per_element", 1),
                ("array_new_data_per_element", 1),
                ("array_init_data_per_element", 1),
                ("array_new_elem_per_element", 1),
                ("array_init_elem_per_element", 1),
                ("array_new_default_per_element", 1),
                ("array_new_per_element", 1),
            ]
        );

        let text = cost_vector_text();
        let path = cost_vector_path();
        if std::env::var_os("PSIZAM_WRITE_CLAIM_GAS_COST_VECTORS").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let recorded =
            std::fs::read_to_string(&path).expect("doc/consensus/vectors/claim-gas-costs.json");
        assert!(
            recorded == text,
            "claim-gas-costs.json is not the table the engine is given"
        );
        // (and the file reads as what it lists)
        let file = Json::read(&recorded);
        let Json::Object(listed) = file.member("operators") else {
            panic!("operators")
        };
        assert_eq!(listed.len(), operators.len());
        for ((name, cost), (listed, cost_listed)) in operators.iter().zip(listed) {
            assert_eq!((name, *cost), (listed, cost_listed.number()));
        }
    }

    /// WHAT A CLAIM'S RUN COUNTS ([`Costs::EveryOperator`]): every case of
    /// `counts` in the vector file, run from the file's bytes, has used
    /// exactly the file's `gas` when it ends. The cases are small enough
    /// to count by hand, and the file says how: one for each operator
    /// executed (`else` and `end` are none), one for each function that
    /// begins to run, one for each byte or element of a fill, a copy or an
    /// init, and nothing more for a grow.
    #[test]
    fn what_each_cost_table_counts() {
        let vectors = unit_vectors();
        let cases = vectors.member("counts").list();
        assert_eq!(cases.len(), counts().len());
        for case in cases {
            let wasm = bytes_of(case.member("module").text());
            let argument = case.member("argument").number() as i32;
            assert_eq!(
                gas_used(every_operator(), &wasm, argument),
                case.member("gas").number(),
                "{}",
                case.member("name").text()
            );
        }

        // The engine's own table, which is the gas of the index threads
        // and not a claim's, counts nothing for `nop`, `drop`, `block`,
        // `loop`, `return`, `unreachable`, `else` and `end` (a claim's
        // counts nothing for the last two alone): the same modules, and
        // what it gives for each.
        let engine = EngineOptions::unpooled(FloatProfile::Strict, false).metered();
        let by_the_engines_table = [
            ("one operator", 1 + 1),
            ("nop, drop and block are operators", 1 + 2),
            ("return", 1 + 1),
            ("a function that begins to run is one more", 1 + 3 + 3 + 1),
            ("a loop of 100 turns", 1 + 900 + 4 + 1),
            ("a loop of no turn", 1 + 4 + 1),
            ("memory.fill of 4096 bytes", 1 + 5 + 4096),
        ];
        for (name, gas) in by_the_engines_table {
            let case = cases
                .iter()
                .find(|case| case.member("name").text() == name)
                .unwrap();
            let wasm = bytes_of(case.member("module").text());
            let argument = case.member("argument").number() as i32;
            assert_eq!(gas_used(engine, &wasm, argument), gas, "{name}");
        }

        // `unreachable` ends the call, so no call that ends can show its
        // one. The engine writes its count down before it traps: a
        // constant, a drop, the `unreachable`, and the function.
        let trap = wat::parse_str(
            r#"(module (memory (export "memory") 1)
                 (func (export "run") (param i32) (result i32)
                   (drop (i32.const 0)) unreachable))"#,
        )
        .unwrap();
        assert_eq!(
            gas_runs(every_operator(), &trap, 0, &[100]),
            [(false, 100 - 4)]
        );
        assert_eq!(gas_runs(engine, &trap, 0, &[100]), [(false, 100 - 2)]);
    }

    /// The count does not hang on how the engine is set: the float
    /// profile, service debugging, a pool.
    #[test]
    fn the_count_is_the_same_however_the_engine_is_set() {
        let settings = [
            EngineOptions::unpooled(FloatProfile::Strict, false),
            EngineOptions::unpooled(FloatProfile::Performance, false),
            EngineOptions::unpooled(FloatProfile::Strict, true),
            EngineOptions::pooled(FloatProfile::Strict, false, 4),
        ];
        // Every case of the vector file, the ones that hang on what the
        // compiler sees as a constant among them.
        let vectors = unit_vectors();
        for options in settings {
            for case in vectors.member("counts").list() {
                let wasm = bytes_of(case.member("module").text());
                let argument = case.member("argument").number() as i32;
                assert_eq!(
                    gas_used(options.metered_every_operator(), &wasm, argument),
                    case.member("gas").number(),
                    "{}, {options:?}",
                    case.member("name").text()
                );
            }
            let nine = wat::parse_str(NINE_A_TURN).unwrap();
            assert_eq!(gas_used(options.metered(), &nine, 100), 906, "{options:?}");
        }
    }

    /// WHERE THE ENGINE STOPS IS NOT WHERE THE GAS RUNS OUT, AND HOW A
    /// LIMIT IS HELD EXACTLY ALL THE SAME. The engine looks at what is
    /// left where a function begins, at the head of each turn of a loop
    /// and after a bulk operator, and stops a call that has used AS MUCH
    /// AS it was given or more. So a call given a little less than it uses
    /// may still end (with nothing left). A limit `R` is exact when the
    /// call is given `R + 1` and counted over where it fails or ends with
    /// nothing left: that is so exactly when it uses more than `R`. The
    /// cases are `limits` of the vector file.
    #[test]
    fn a_limit_is_exact_when_the_call_is_given_one_more() {
        let vectors = unit_vectors();
        let cases = vectors.member("limits").list();
        assert_eq!(cases.len(), limits().len());
        for case in cases {
            let name = case.member("name").text();
            let wasm = bytes_of(case.member("module").text());
            let argument = case.member("argument").number() as i32;
            let uses = case.member("gas").number();
            assert_eq!(gas_used(every_operator(), &wasm, argument), uses, "{name}");
            // What the file says of each amount: whether the call ends,
            // and with how much left
            let mut said = std::collections::BTreeMap::new();
            for entry in case.member("given").list() {
                let given = entry.member("gas").number();
                let ends = entry.member("ends").flag();
                let (ended, left) = gas_runs(every_operator(), &wasm, argument, &[given])[0];
                assert_eq!(ended, ends, "{name}, given {given}");
                if ends {
                    assert_eq!(left, entry.member("left").number(), "{name}, given {given}");
                }
                said.insert(given, (ends, left));
            }
            // Given one more than the limit, over is: failed, or nothing
            // left. For every limit the file has the amount for.
            let mut limits_held = 0;
            for (&given, &(ends, left)) in &said {
                let Some(limit) = given.checked_sub(1) else {
                    continue;
                };
                let over = !ends || left == 0;
                assert_eq!(over, uses > limit, "{name}, a limit of {limit}");
                limits_held += 1;
            }
            // (limits on both sides of what the call uses)
            assert!(limits_held >= 11, "{name}");
            assert!(
                said.contains_key(&uses) && said.contains_key(&(uses + 2)),
                "{name}"
            );
        }
    }

    /// CODE THAT NEVER ENDS STOPS WHEN ITS GAS IS USED, WHEREVER IT LOOPS:
    /// in the function its start section names, in its export `start`, in
    /// the call. Each case of `no_end` in the vector file, with each
    /// amount the file gives: it fails, and nothing is left. (Run in the
    /// order of [`gas_runs`]: a module entered before it is given its gas
    /// would loop here for ever.)
    #[test]
    fn code_that_never_ends_stops_when_its_gas_is_used() {
        let vectors = unit_vectors();
        let cases = vectors.member("no_end").list();
        assert_eq!(cases.len(), no_ends().len());
        for case in cases {
            let name = case.member("name").text();
            let wasm = bytes_of(case.member("module").text());
            let given = case.member("given").list();
            assert_eq!(given.len(), NO_END_GIVEN.len());
            for given in given {
                let given = given.number();
                assert_eq!(
                    gas_runs(every_operator(), &wasm, 0, &[given]),
                    [(false, 0)],
                    "{name}, given {given}"
                );
            }
        }
    }

    /// The vectors of gas, for any node that runs this engine: a module, a
    /// call, the gas it is given, and whether it ends and with how much
    /// left. They pin where the engine looks at the gas left (the head of
    /// a loop, the entry of a function), which decides the event that has
    /// a little too little.
    ///
    /// The file is `tests/engine-data/gas-vectors.txt`: one vector a line,
    /// fields separated by a tab: name, the module in hexadecimal, the
    /// export called (one i32 parameter), its argument, the gas given,
    /// `ends` or `fails`, and the gas left when it ends. Written again
    /// with `PSIZAM_WRITE_GAS_VECTORS=1`.
    ///
    /// The lines named `stack-depth...` are of the stack, not of gas:
    /// the argument is the depth of a recursion, the gas is ample, and
    /// `fails` is a stack overflow (a stack of 1,048,576 bytes).
    #[test]
    fn gas_vectors() {
        use crate::engine::runtime::{InstanceLimits, Runtime};
        use crate::engine::Value::I32;
        let modules: [(&str, &str, &str, i32); 17] = [
            (
                "loop",
                r#"(module (memory (export "memory") 1)
                     (func (export "run") (param $n i32) (result i32) (local $i i32) (local $x i32)
                       (block $done (loop $next
                         (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
                         (local.set $x (i32.add (i32.mul (local.get $x) (i32.const 31)) (local.get $i)))
                         (i32.store (i32.and (local.get $x) (i32.const 0xfffc)) (local.get $x))
                         (local.set $i (i32.add (local.get $i) (i32.const 1)))
                         (br $next)))
                       (local.get $x)))"#,
                "run",
                100,
            ),
            (
                "calls",
                r#"(module (memory (export "memory") 1)
                     (func $leaf (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func $twice (param i32) (result i32) (call $leaf (call $leaf (local.get 0))))
                     (func (export "run") (param i32) (result i32)
                       (i32.add (call $twice (local.get 0)) (call $twice (call $twice (local.get 0))))))"#,
                "run",
                5,
            ),
            (
                "fill",
                r#"(module (memory (export "memory") 1)
                     (func (export "run") (param $n i32) (result i32)
                       (memory.fill (i32.const 0) (i32.const 7) (local.get $n))
                       (i32.const 0)))"#,
                "run",
                4096,
            ),
            // A bulk copy: a gas for each byte, as the fill
            (
                "copy",
                r#"(module (memory (export "memory") 1)
                     (func (export "run") (param $n i32) (result i32)
                       (memory.copy (i32.const 0) (i32.const 8192) (local.get $n))
                       (i32.const 0)))"#,
                "run",
                4096,
            ),
            // Growing the memory by this many pages
            (
                "grow",
                r#"(module (memory (export "memory") 1)
                     (func (export "run") (param $n i32) (result i32)
                       (memory.grow (local.get $n))))"#,
                "run",
                3,
            ),
            // More pages than a memory may have: -1, not a failure
            (
                "grow-refused",
                r#"(module (memory (export "memory") 1)
                     (func (export "run") (param $n i32) (result i32)
                       (memory.grow (local.get $n))))"#,
                "run",
                65536,
            ),
            // Calls through a table, in a loop
            (
                "indirect",
                r#"(module (memory (export "memory") 1)
                     (type $t (func (param i32) (result i32)))
                     (table 2 funcref)
                     (elem (i32.const 0) $inc $dbl)
                     (func $inc (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func $dbl (param i32) (result i32) (i32.shl (local.get 0) (i32.const 1)))
                     (func (export "run") (param $n i32) (result i32) (local $i i32) (local $x i32)
                       (block $done (loop $next
                         (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
                         (local.set $x (call_indirect (type $t) (local.get $x) (i32.and (local.get $i) (i32.const 1))))
                         (local.set $i (i32.add (local.get $i) (i32.const 1)))
                         (br $next)))
                       (local.get $x)))"#,
                "run",
                10,
            ),
            // Every kind of trap, after a little work: the call fails
            // with any gas (out of gas before the trap, the trap after)
            (
                "trap-unreachable",
                r#"(module (memory (export "memory") 1)
                     (func $leaf (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func (export "run") (param i32) (result i32)
                       (drop (call $leaf (call $leaf (local.get 0)))) unreachable))"#,
                "run",
                5,
            ),
            (
                "trap-divide-by-zero",
                r#"(module (memory (export "memory") 1)
                     (func $leaf (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func (export "run") (param i32) (result i32)
                       (i32.div_u (call $leaf (local.get 0)) (i32.sub (local.get 0) (local.get 0)))))"#,
                "run",
                5,
            ),
            (
                "trap-integer-overflow",
                r#"(module (memory (export "memory") 1)
                     (func $leaf (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func (export "run") (param i32) (result i32)
                       (drop (call $leaf (local.get 0)))
                       (i32.div_s (i32.const 0x80000000) (i32.sub (i32.const 4) (local.get 0)))))"#,
                "run",
                5,
            ),
            (
                "trap-bad-conversion",
                r#"(module (memory (export "memory") 1)
                     (func $leaf (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func (export "run") (param i32) (result i32)
                       (drop (call $leaf (local.get 0)))
                       (i32.trunc_f64_s (f64.mul (f64.convert_i32_s (local.get 0)) (f64.const 1e300)))))"#,
                "run",
                5,
            ),
            (
                "trap-memory-out-of-bounds",
                r#"(module (memory (export "memory") 1)
                     (func $leaf (param i32) (result i32) (i32.add (local.get 0) (i32.const 1)))
                     (func (export "run") (param i32) (result i32)
                       (drop (call $leaf (local.get 0)))
                       (i32.load (i32.add (i32.const 0x7ffffff0) (local.get 0)))))"#,
                "run",
                5,
            ),
            (
                "trap-fill-out-of-bounds",
                r#"(module (memory (export "memory") 1)
                     (func (export "run") (param $n i32) (result i32)
                       (memory.fill (i32.const 65000) (i32.const 7) (local.get $n))
                       (i32.const 0)))"#,
                "run",
                4096,
            ),
            (
                "trap-indirect-null",
                r#"(module (memory (export "memory") 1)
                     (type $t (func (param i32) (result i32)))
                     (table 2 funcref)
                     (func (export "run") (param i32) (result i32)
                       (call_indirect (type $t) (local.get 0) (i32.const 1))))"#,
                "run",
                5,
            ),
            (
                "trap-indirect-signature",
                r#"(module (memory (export "memory") 1)
                     (type $t (func (param i32) (result i32)))
                     (table 2 funcref)
                     (elem (i32.const 0) $other)
                     (func $other (param i64) (result i32) (i32.const 1))
                     (func (export "run") (param i32) (result i32)
                       (call_indirect (type $t) (local.get 0) (i32.const 0))))"#,
                "run",
                5,
            ),
            (
                "trap-table-out-of-bounds",
                r#"(module (memory (export "memory") 1)
                     (type $t (func (param i32) (result i32)))
                     (table 2 funcref)
                     (func (export "run") (param i32) (result i32)
                       (call_indirect (type $t) (local.get 0) (local.get 0))))"#,
                "run",
                5,
            ),
            // A recursion without end: the stack is used up (or, with
            // little gas, the gas first)
            (
                "trap-stack-overflow",
                r#"(module (memory (export "memory") 1)
                     (func $deep (export "run") (param i32) (result i32)
                       (i32.add (call $deep (i32.add (local.get 0) (i32.const 1))) (i32.const 1))))"#,
                "run",
                5,
            ),
        ];
        let options = EngineOptions::pooled(FloatProfile::Performance, false, 4).metered();
        let engine = with_signals_blocked(|| Engine::new(&engine_config(&options))).unwrap();
        let runtime = Runtime::<()>::with_engine(
            EngineHandle {
                engine,
                options,
                pool: None,
            },
            &[],
        )
        .unwrap();
        let mut lines = Vec::new();
        let mut ending = 0;
        for (name, text, export, argument) in modules {
            let wasm = wat::parse_str(text).unwrap();
            let costs = crate::admission::admit_with(
                &wasm,
                &crate::admission::VmOptions::default(),
                0,
                crate::admission::Scope::Module,
            )
            .unwrap()
            .costs;
            let module = runtime
                .engine()
                .compile_metered(&wasm, &costs, None)
                .unwrap();
            let run = |gas: u64| -> Option<u64> {
                // (a new instance each time: a call that failed leaves
                // its memory as it was)
                let mut instance = runtime
                    .instantiate(
                        &module,
                        (),
                        InstanceLimits::of(&crate::admission::VmOptions::default()),
                    )
                    .unwrap();
                instance.init_without_start(1 << 20).unwrap();
                instance.set_fuel(gas);
                instance
                    .call_dynamic(export, &[I32(argument)])
                    .ok()
                    .map(|_| instance.fuel().unwrap())
            };
            let hex: String = wasm.iter().map(|byte| format!("{byte:02x}")).collect();
            let Some(left) = run(1 << 40) else {
                // A call that traps fails with any gas
                assert!(name.starts_with("trap-"), "{name}");
                for gas in [0u64, 1, 2, 3, 4, 5, 6, 7, 8, 16, 1000, 5000, 1_000_000] {
                    assert_eq!(run(gas), None, "{name} {gas}");
                    lines.push(format!(
                        "{name}\t{hex}\t{export}\t{argument}\t{gas}\tfails\t"
                    ));
                }
                continue;
            };
            ending += 1;
            let uses = (1u64 << 40) - left;
            // From nothing to more than enough, and every amount within
            // 24 of what it uses
            let mut given: Vec<u64> = vec![0, 1, uses / 2, uses + 1, uses + 1000];
            given.extend(uses.saturating_sub(24)..=uses);
            if name.starts_with("grow") {
                given.extend(uses..=uses + 8);
            }
            given.sort_unstable();
            given.dedup();
            for gas in given {
                let line = match run(gas) {
                    Some(left) => {
                        format!("{name}\t{hex}\t{export}\t{argument}\t{gas}\tends\t{left}")
                    }
                    None => format!("{name}\t{hex}\t{export}\t{argument}\t{gas}\tfails\t"),
                };
                // The same again
                assert_eq!(run(gas).is_some(), line.contains("\tends\t"));
                lines.push(line);
            }
            // With exactly what it uses it ends with none left. (Not a
            // call that grows its memory: the engine looks at the gas
            // left again when the memory grows, and wants some.)
            if !name.starts_with("grow") {
                assert_eq!(run(uses), Some(0), "{name}");
            }
        }
        // The stack. An instance is given a stack of 1,048,576 bytes
        // (the chain's `max_stack_bytes`); a recursion of the depth
        // stated either ends or fails with "stack overflow", whatever
        // gas it has. The deepest call that ends, the one after it, and
        // some around them, for a function with a small frame and one
        // with a large one: they pin how many bytes a frame counts.
        let stack_modules = [
            (
                "stack-depth",
                r#"(module (memory (export "memory") 1)
                     (func $deep (export "run") (param $n i32) (result i32)
                       (if (result i32) (i32.eqz (local.get $n))
                         (then (i32.const 0))
                         (else (i32.add (call $deep (i32.sub (local.get $n) (i32.const 1))) (i32.const 1))))))"#,
            ),
            (
                "stack-depth-wide-frame",
                r#"(module (memory (export "memory") 1)
                     (func $deep (param $n i32) (param $a i64) (param $b i64) (result i64)
                       (local $c i64) (local $d i64) (local $e i64) (local $f f64) (local $g i32)
                       (local.set $c (i64.add (local.get $a) (local.get $b)))
                       (if (result i64) (i32.eqz (local.get $n))
                         (then (local.get $c))
                         (else (i64.add (call $deep (i32.sub (local.get $n) (i32.const 1)) (local.get $c) (local.get $b)) (local.get $a)))))
                     (func (export "run") (param $n i32) (result i32)
                       (i32.wrap_i64 (call $deep (local.get $n) (i64.const 1) (i64.const 2)))))"#,
            ),
        ];
        for (name, text) in stack_modules {
            let wasm = wat::parse_str(text).unwrap();
            let costs = crate::admission::admit_with(
                &wasm,
                &crate::admission::VmOptions::default(),
                0,
                crate::admission::Scope::Module,
            )
            .unwrap()
            .costs;
            let module = runtime
                .engine()
                .compile_metered(&wasm, &costs, None)
                .unwrap();
            let run = |depth: i32| -> Result<u64, String> {
                let mut instance = runtime
                    .instantiate(
                        &module,
                        (),
                        InstanceLimits::of(&crate::admission::VmOptions::default()),
                    )
                    .unwrap();
                instance.init_without_start(1 << 20).unwrap();
                instance.set_fuel(1 << 40);
                match instance.call_dynamic("run", &[I32(depth)]) {
                    Ok(_) => Ok(instance.fuel().unwrap()),
                    Err(e) => Err(e.to_string()),
                }
            };
            let hex: String = wasm.iter().map(|byte| format!("{byte:02x}")).collect();
            // (the deepest that ends, by bisection)
            let (mut ends, mut fails) = (1i32, 10_000_000i32);
            assert!(run(ends).is_ok(), "{name}");
            while fails - ends > 1 {
                let middle = ends + (fails - ends) / 2;
                if run(middle).is_ok() {
                    ends = middle;
                } else {
                    fails = middle;
                }
            }
            for depth in [
                1,
                100,
                ends - 2,
                ends - 1,
                ends,
                ends + 1,
                ends + 2,
                ends + 1000,
                10_000_000,
            ] {
                lines.push(match run(depth) {
                    Ok(left) => {
                        assert!(depth <= ends, "{name} {depth}");
                        format!("{name}\t{hex}\trun\t{depth}\t{}\tends\t{left}", 1u64 << 40)
                    }
                    Err(error) => {
                        assert!(
                            depth > ends && error.contains("stack overflow"),
                            "{name} {depth}: {error}"
                        );
                        format!("{name}\t{hex}\trun\t{depth}\t{}\tfails\t", 1u64 << 40)
                    }
                });
            }
        }
        let text = lines.join("\n") + "\n";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/engine-data/gas-vectors.txt");
        if std::env::var_os("PSIZAM_WRITE_GAS_VECTORS").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let recorded = std::fs::read_to_string(&path).expect("tests/engine-data/gas-vectors.txt");
        assert!(
            recorded == text,
            "the engine's gas is not what the vectors say"
        );
        // Some call ends with less than it uses, and some fails within
        // 24 of it: the vectors do pin the edge
        let ends_short = lines
            .iter()
            .filter(|line| line.contains("\tends\t0"))
            .count();
        assert!(ends_short > ending, "{ends_short}");
    }

    /// What metering costs, and what a unit of gas is worth in time. Not
    /// run by default:
    ///
    /// `cargo test -r -p psizam --features engine --lib measure_gas -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn measure_gas() {
        use crate::engine::Value::I32;
        const N: i32 = 20_000_000;
        let time = |instance: &mut crate::engine::runtime::Instance<()>, export: &str, n: i32| {
            let mut best = f64::MAX;
            for _ in 0..5 {
                instance.set_fuel(1 << 40);
                let began = std::time::Instant::now();
                instance.call_dynamic(export, &[I32(n)]).unwrap();
                best = best.min(began.elapsed().as_secs_f64() * 1e9);
            }
            (best, instance.fuel().map(|left| (1u64 << 40) - left))
        };
        let mut plain = gas_instance(false);
        let mut metered = gas_instance(true);
        let (plain_ns, _) = time(&mut plain, "work", N);
        let (metered_ns, gas) = time(&mut metered, "work", N);
        let gas = gas.unwrap();
        println!(
            "a loop of {N} turns: not metered {:.1} ms, metered {:.1} ms ({:+.0}%); {gas} gas, {:.3} ns a gas",
            plain_ns / 1e6,
            metered_ns / 1e6,
            (metered_ns / plain_ns - 1.0) * 100.0,
            metered_ns / gas as f64
        );
        let (fill_ns, fill_gas) = time(&mut metered, "fill", 1 << 20);
        println!(
            "memory.fill of 1 MiB: {:.1} us, {} gas, {:.0} ns a gas",
            fill_ns / 1e3,
            fill_gas.unwrap(),
            fill_ns / fill_gas.unwrap() as f64
        );
    }

    #[test]
    fn the_locked_engine_is_the_pinned_revision() {
        let lock = include_str!("../../../Cargo.lock");
        let source = format!(
            "source = \"git+https://github.com/gofractally/wasmtime?rev={WASMTIME_REVISION}#{WASMTIME_REVISION}\""
        );
        let mut found = 0;
        for package in lock.split("[[package]]").skip(1) {
            if package.lines().any(|l| l.trim() == "name = \"wasmtime\"") {
                assert!(package.contains(&source), "wasmtime is not the pinned fork");
                assert!(package.contains("version = \"51.0.0\""));
                found += 1;
            }
        }
        assert_eq!(found, 1);
    }

    #[test]
    fn every_engine_variant_can_be_made() {
        for profile in [FloatProfile::Strict, FloatProfile::Performance] {
            for debug in [false, true] {
                EngineHandle::new(EngineOptions::unpooled(profile, debug)).unwrap();
                EngineHandle::new(EngineOptions::pooled(profile, debug, 4)).unwrap();
            }
        }
    }

    /// Every figure of the native stack is held to its formula
    /// (doc/consensus/tail-calls.md, section 5).
    #[test]
    fn the_stack_ceiling_fits_the_native_stack() {
        // `C`: vmOptionCeilings has max_stack_bytes <= 16 MiB.
        let ceiling = crate::admission::VmOptions::MEMBERS
            .iter()
            .find(|m| m.name == "max_stack_bytes")
            .unwrap()
            .ceiling;
        let c = MAX_STACK_BYTES_CEILING;
        assert_eq!((u64::from(ceiling), c), (16 << 20, 16 << 20));

        // One entry: 8 for ordinary frames and the whole of what tail
        // calls can add, 2, for every byte of the largest budget.
        let (frames, room) = (
            FRAME_NATIVE_BYTES_PER_BUDGET * c,
            TAIL_CALL_NATIVE_BYTES_PER_BUDGET * c,
        );
        assert_eq!(ENTRY_NATIVE_STACK_BYTES, frames + room);
        assert_eq!(ENTRY_NATIVE_STACK_BYTES, ENTRY_NATIVE_BYTES_PER_BUDGET * c);
        // The stack: that, and what the C++ has beside one entry, as much
        // again as ordinary frames have. Tail calls take none of it.
        assert_eq!(
            SERVICE_NATIVE_STACK_BYTES,
            ENTRY_NATIVE_STACK_BYTES + frames
        );
        assert_eq!(SERVICE_NATIVE_STACK_BYTES, NATIVE_BYTES_PER_BUDGET * c);

        // The numbers.
        assert_eq!(
            [
                FRAME_NATIVE_BYTES_PER_BUDGET,
                TAIL_CALL_NATIVE_BYTES_PER_BUDGET,
                ENTRY_NATIVE_BYTES_PER_BUDGET,
                NATIVE_BYTES_PER_BUDGET
            ],
            [8, 2, 10, 18]
        );
        assert_eq!(
            [ENTRY_NATIVE_STACK_BYTES, SERVICE_NATIVE_STACK_BYTES],
            [160 << 20, 288 << 20]
        );
    }

    /// The engines of every code version are given that stack, and
    /// wasmtime's own limit for one entry is the one of the arithmetic,
    /// with tail calls and without: an instance without them that is
    /// called back runs under the limit of its first entry, and code with
    /// them may lie between.
    #[test]
    fn every_engine_has_the_one_stack_and_the_one_limit_of_an_entry() {
        for plain in [
            EngineOptions::unpooled(FloatProfile::Strict, false),
            EngineOptions::unpooled(FloatProfile::Performance, false),
            EngineOptions::unpooled(FloatProfile::Strict, true),
            EngineOptions::pooled(FloatProfile::Performance, false, 4),
            EngineOptions::pooled(FloatProfile::Performance, false, 4).metered(),
        ] {
            let tail = plain.with_tail_calls();
            for options in [plain, tail] {
                assert_eq!(options.native_stack, SERVICE_NATIVE_STACK_BYTES);
                assert_eq!(options.max_wasm_stack(), ENTRY_NATIVE_STACK_BYTES);
            }
            // Tail calls are the one thing that differs.
            assert!(tail.tail_calls && !plain.tail_calls);
            assert_eq!(
                EngineOptions {
                    tail_calls: false,
                    ..tail
                },
                plain
            );
            // (asked twice, it is the same engine)
            assert_eq!(tail.with_tail_calls(), tail);
        }
        // Of any stack an engine is given, 10 parts of 18 are an entry's.
        let small = EngineOptions {
            native_stack: 18 << 20,
            ..EngineOptions::unpooled(FloatProfile::Performance, false)
        };
        assert_eq!(small.max_wasm_stack(), 10 << 20);
        assert_eq!(small.with_tail_calls().max_wasm_stack(), 10 << 20);
        // An engine that runs wasm where it is called has no limit to set.
        let none = EngineOptions {
            native_stack: 0,
            ..small
        };
        assert_eq!(none.max_wasm_stack(), 0);
        assert_eq!(none.with_tail_calls().native_stack, 0);
    }

    /// One stack on a thread serves the nested calls of every engine (a
    /// service of version 1 calls one of version 2 on it): a thread maps
    /// the same stack whichever engine its first call enters.
    #[test]
    fn a_thread_maps_one_stack_for_the_engines_of_every_version() {
        use crate::engine::native_stack::idle_stack_bytes;
        use crate::engine::runtime::{InstanceLimits, Runtime};
        let wasm = wat::parse_str(r#"(module (func (export "nothing")))"#).unwrap();
        for options in [
            EngineOptions::unpooled(FloatProfile::Performance, false),
            EngineOptions::unpooled(FloatProfile::Performance, false).with_tail_calls(),
        ] {
            let wasm = wasm.clone();
            // (a thread of its own: this one may have mapped its stack)
            std::thread::spawn(move || {
                assert_eq!(idle_stack_bytes(), None);
                let runtime = Runtime::<()>::new(options, &[]).unwrap();
                let module = runtime
                    .engine()
                    .compile_metered(&wasm, &[16], None)
                    .unwrap();
                let limits = InstanceLimits::of(&crate::admission::VmOptions::default());
                let mut instance = runtime.instantiate(&module, (), limits).unwrap();
                instance.init_without_start(1 << 20).unwrap();
                instance.call_dynamic("nothing", &[]).unwrap();
                assert_eq!(
                    idle_stack_bytes(),
                    Some(SERVICE_NATIVE_STACK_BYTES as usize)
                );
            })
            .join()
            .unwrap();
        }
    }
}
