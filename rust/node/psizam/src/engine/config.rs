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
// chain may set, `C` (`doc/consensus/tail-calls.md`, section 5):
//
//                          versions 0 and 1     version 2
//   one entry into wasm    8 x C  = 128 MiB     (8 + 2) x C  = 160 MiB
//   the stack of a thread  16 x C = 256 MiB     (16 + 2) x C = 288 MiB
//
// The limit wasmtime enforces is the one of an entry, and it traps with
// the words the budget traps with, so the budget has to be what runs out
// first. Ordinary frames are taken to need at most 8 native bytes for a
// byte of budget (not proven: gofractally/psibase#2279); tail calls add
// at most 2 (proven from the cost, given how the compiler passes
// arguments), and those 2 are given beside the 8, not out of them.

/// `serviceNativeStackBytes` (`WasmtimeHost.hpp:49`): the native stack an
/// engine without tail calls (code versions 0 and 1) is given for the
/// outermost call into wasm on a thread.
pub const SERVICE_NATIVE_STACK_BYTES: u64 = 256 << 20;

/// `nativeBytesPerBudget` (`ExecutionContextWasmtime.cpp:47`): that stack
/// holds this many bytes for every byte of `max_stack_bytes`.
pub const NATIVE_BYTES_PER_BUDGET: u64 = 16;

/// `C`: the largest `max_stack_bytes` that stack is made for, 16 MiB. A
/// unit test holds it to the ceiling admission has for the limit.
pub const MAX_STACK_BYTES_CEILING: u64 = SERVICE_NATIVE_STACK_BYTES / NATIVE_BYTES_PER_BUDGET;

/// What ONE entry into wasm has of the 16: wasmtime's own limit for an
/// entry is half of the stack (`wasmtime_backend.hpp:600`).
pub const ENTRY_NATIVE_BYTES_PER_BUDGET: u64 = NATIVE_BYTES_PER_BUDGET / 2;

/// What an engine with tail calls (code version 2) is given on top of
/// either for every byte of `max_stack_bytes`: the room a function keeps
/// for the arguments of the tail calls it makes, less than twice its cost.
pub const TAIL_CALL_NATIVE_BYTES_PER_BUDGET: u64 = 2;

/// The native bytes one entry into wasm has for every byte of
/// `max_stack_bytes`: 8, and 10 where the code may make tail calls.
pub const fn entry_native_bytes_per_budget(tail_calls: bool) -> u64 {
    if tail_calls {
        ENTRY_NATIVE_BYTES_PER_BUDGET + TAIL_CALL_NATIVE_BYTES_PER_BUDGET
    } else {
        ENTRY_NATIVE_BYTES_PER_BUDGET
    }
}

/// The native bytes the stack of a thread has for every byte of
/// `max_stack_bytes`: 16, and 18 where the code may make tail calls.
pub const fn native_bytes_per_budget(tail_calls: bool) -> u64 {
    if tail_calls {
        NATIVE_BYTES_PER_BUDGET + TAIL_CALL_NATIVE_BYTES_PER_BUDGET
    } else {
        NATIVE_BYTES_PER_BUDGET
    }
}

/// wasmtime's limit for one entry into wasm (`max_wasm_stack`): 128 MiB,
/// and 160 MiB where the code may make tail calls: the 128 and the whole
/// of what tail calls can add at the largest budget.
pub const fn entry_native_stack_bytes(tail_calls: bool) -> u64 {
    MAX_STACK_BYTES_CEILING * entry_native_bytes_per_budget(tail_calls)
}

/// The native stack an engine is given: [`SERVICE_NATIVE_STACK_BYTES`]
/// (256 MiB), and 288 MiB where its code may make tail calls: the 256 and
/// the same 32 MiB more. Nested entries share it, and the budget they
/// share bounds what all of them add.
pub const fn service_native_stack_bytes(tail_calls: bool) -> u64 {
    MAX_STACK_BYTES_CEILING * native_bytes_per_budget(tail_calls)
}

/// The stack a thread maps for its outermost call into wasm, whichever
/// engine that call enters. Calls nested inside it stay on it, and a
/// service of one version calls services of the others, so it is the
/// largest any engine is given. (Mapped, not touched: it is address space
/// until it is used.)
pub const MAPPED_NATIVE_STACK_BYTES: u64 = service_native_stack_bytes(true);

/// The size at which a thread maps that stack for an engine given
/// `native_stack`; none for an engine that runs wasm where it is called.
pub const fn mapped_native_stack(native_stack: u64) -> u64 {
    if native_stack == 0 || native_stack > MAPPED_NATIVE_STACK_BYTES {
        native_stack
    } else {
        MAPPED_NATIVE_STACK_BYTES
    }
}

/// `pooledInstances()` without `PSIBASE_WASMTIME_POOL`
/// (`ExecutionContextWasmtime.cpp:53`). Tuning, not consensus.
pub const DEFAULT_POOL_INSTANCES: u32 = 256;

/// `o.pool_table_elements` (`ExecutionContextWasmtime.cpp:93`). Tuning.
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
    /// The native stack this engine's code is given, of the dedicated
    /// stack the outermost call into wasm on a thread runs on (which is
    /// mapped at [`mapped_native_stack`] of this); zero runs wasm on the
    /// calling thread's stack.
    pub native_stack: u64,
    /// The compiled code counts what it executes (wasmtime's fuel: one for
    /// each wasm instruction but `nop`, `drop`, `block` and `loop`), and a
    /// store stops when what it was given is used up. The engines of the
    /// index threads (`psinode-native/INDEX-THREADS.md`); off for every
    /// other, whose code and artifacts are as they were.
    pub fuel: bool,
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
    /// Its native stack is larger in the proportion of
    /// [`native_bytes_per_budget`], 18 to 16: 288 MiB for the node's 256.
    pub fn with_tail_calls(self) -> EngineOptions {
        EngineOptions {
            tail_calls: true,
            native_stack: self.native_stack / native_bytes_per_budget(self.tail_calls)
                * native_bytes_per_budget(true),
            ..self
        }
    }

    /// wasmtime's limit for one entry into wasm. Without tail calls, as
    /// the C++ wrapper derives it (`wasmtime_backend.hpp:600`): half of
    /// the native stack, 128 MiB of the node's 256. With tail calls it is
    /// NOT half: it is 10 of the 18 parts the stack was made of, the 8 of
    /// an entry without tail calls and the 2 that tail calls can add:
    /// 160 MiB of the node's 288 ([`entry_native_stack_bytes`]). Half
    /// would be 144 MiB, and take from what ordinary frames have.
    pub fn max_wasm_stack(&self) -> u64 {
        if self.tail_calls {
            self.native_stack / native_bytes_per_budget(true) * entry_native_bytes_per_budget(true)
        } else {
            self.native_stack / 2
        }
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
/// say them.
const ARTIFACT_REVISION: u32 = 1;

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

        // Versions 0 and 1, as the C++ has them: a stack of 16 x C, and
        // half of it for one entry.
        assert_eq!(SERVICE_NATIVE_STACK_BYTES, NATIVE_BYTES_PER_BUDGET * c);
        assert_eq!(
            service_native_stack_bytes(false),
            SERVICE_NATIVE_STACK_BYTES
        );
        assert_eq!(
            entry_native_stack_bytes(false),
            SERVICE_NATIVE_STACK_BYTES / 2
        );

        // Version 2: each of the two, and the whole of what tail calls can
        // add at the largest budget, 2 x C.
        let room = TAIL_CALL_NATIVE_BYTES_PER_BUDGET * c;
        assert_eq!(
            entry_native_stack_bytes(true),
            entry_native_stack_bytes(false) + room
        );
        assert_eq!(
            service_native_stack_bytes(true),
            service_native_stack_bytes(false) + room
        );
        // A thread maps the larger, whichever engine is entered first.
        assert_eq!(MAPPED_NATIVE_STACK_BYTES, service_native_stack_bytes(true));

        for tail_calls in [false, true] {
            // For a byte of budget, at the largest budget.
            assert_eq!(
                entry_native_bytes_per_budget(tail_calls) * c,
                entry_native_stack_bytes(tail_calls)
            );
            assert_eq!(
                native_bytes_per_budget(tail_calls) * c,
                service_native_stack_bytes(tail_calls)
            );
            // What the stack has beside one entry at its limit is the
            // same under every version: tail calls take none of it.
            assert_eq!(
                service_native_stack_bytes(tail_calls) - entry_native_stack_bytes(tail_calls),
                8 * c
            );
        }

        // The numbers.
        assert_eq!([false, true].map(entry_native_bytes_per_budget), [8, 10]);
        assert_eq!([false, true].map(native_bytes_per_budget), [16, 18]);
        assert_eq!(
            [false, true].map(entry_native_stack_bytes),
            [128 << 20, 160 << 20]
        );
        assert_eq!(
            [false, true].map(service_native_stack_bytes),
            [256 << 20, 288 << 20]
        );
    }

    /// The engines are given those stacks, and wasmtime's own limit for
    /// one entry is the one of the arithmetic: half of the stack without
    /// tail calls, as it was, and with them the same and the whole of what
    /// the stack has more.
    #[test]
    fn an_engine_with_tail_calls_is_given_the_larger_native_stack() {
        for options in [
            EngineOptions::unpooled(FloatProfile::Performance, false),
            EngineOptions::unpooled(FloatProfile::Strict, true),
            EngineOptions::pooled(FloatProfile::Performance, false, 4),
            EngineOptions::pooled(FloatProfile::Performance, false, 4).metered(),
        ] {
            assert_eq!(options.native_stack, 256 << 20);
            assert_eq!(options.max_wasm_stack(), 128 << 20);
            assert_eq!(options.max_wasm_stack(), entry_native_stack_bytes(false));
            let tail = options.with_tail_calls();
            assert_eq!(tail.native_stack, 288 << 20);
            assert_eq!(tail.max_wasm_stack(), 160 << 20);
            assert_eq!(tail.max_wasm_stack(), entry_native_stack_bytes(true));
            assert_eq!(
                tail.max_wasm_stack() - options.max_wasm_stack(),
                tail.native_stack - options.native_stack
            );
            assert_eq!(
                EngineOptions {
                    tail_calls: false,
                    native_stack: options.native_stack,
                    ..tail
                },
                options
            );
            // (asked twice, it is the same engine)
            assert_eq!(tail.with_tail_calls(), tail);
        }
        // An engine that runs wasm where it is called has no stack to scale.
        let none = EngineOptions {
            native_stack: 0,
            ..EngineOptions::unpooled(FloatProfile::Performance, false)
        };
        assert_eq!(none.with_tail_calls().native_stack, 0);
        assert_eq!(mapped_native_stack(0), 0);
        assert_eq!(mapped_native_stack(256 << 20), 288 << 20);
        assert_eq!(mapped_native_stack(288 << 20), 288 << 20);
        assert_eq!(mapped_native_stack(512 << 20), 512 << 20);
    }

    /// One stack on a thread serves the nested calls of every engine (a
    /// service of version 1 calls one of version 2 on it), so a thread
    /// whose first call enters an engine without tail calls maps the stack
    /// an engine with them is given.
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
                assert_eq!(idle_stack_bytes(), Some(MAPPED_NATIVE_STACK_BYTES as usize));
            })
            .join()
            .unwrap();
        }
    }
}
