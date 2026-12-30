//! How a call into a service ends when it does not return.
//!
//! Whether an action fails is consensus; why is not (no trap code is visible
//! to wasm). The classes are kept anyway, as the C++ keeps them
//! (`psizam::wasmtime::trap_kind`, `wasmtime_backend.hpp:159`), because the
//! differential test compares them and logs name them.

use std::error::Error;
use std::fmt;

/// `psizam::wasmtime::trap_kind`, numbered as the shim numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TrapKind {
    Other = 0,
    /// The stack budget is exhausted (a function costs more than remains),
    /// or the native stack is; the native stack is sized so that the budget
    /// always runs out first.
    StackOverflow = 1,
    MemoryOutOfBounds = 2,
    TableOutOfBounds = 3,
    IndirectCallToNull = 4,
    BadSignature = 5,
    IntegerOverflow = 6,
    IntegerDivisionByZero = 7,
    BadConversionToInteger = 8,
    Unreachable = 9,
    /// The store's interrupter was fired.
    Interrupt = 10,
    HeapMisaligned = 11,
    AtomicWaitNonShared = 12,
}

impl TrapKind {
    pub(crate) fn of(trap: &wasmtime::Trap) -> TrapKind {
        use wasmtime::Trap;
        match trap {
            Trap::StackOverflow => TrapKind::StackOverflow,
            Trap::MemoryOutOfBounds => TrapKind::MemoryOutOfBounds,
            Trap::TableOutOfBounds => TrapKind::TableOutOfBounds,
            Trap::IndirectCallToNull => TrapKind::IndirectCallToNull,
            Trap::BadSignature => TrapKind::BadSignature,
            Trap::IntegerOverflow => TrapKind::IntegerOverflow,
            Trap::IntegerDivisionByZero => TrapKind::IntegerDivisionByZero,
            Trap::BadConversionToInteger => TrapKind::BadConversionToInteger,
            Trap::UnreachableCodeReached => TrapKind::Unreachable,
            Trap::Interrupt => TrapKind::Interrupt,
            Trap::HeapMisaligned => TrapKind::HeapMisaligned,
            Trap::AtomicWaitNonSharedMemory => TrapKind::AtomicWaitNonShared,
            _ => TrapKind::Other,
        }
    }

    /// The C++ enumerator's name.
    pub fn name(self) -> &'static str {
        match self {
            TrapKind::Other => "other",
            TrapKind::StackOverflow => "stack_overflow",
            TrapKind::MemoryOutOfBounds => "memory_out_of_bounds",
            TrapKind::TableOutOfBounds => "table_out_of_bounds",
            TrapKind::IndirectCallToNull => "indirect_call_to_null",
            TrapKind::BadSignature => "bad_signature",
            TrapKind::IntegerOverflow => "integer_overflow",
            TrapKind::IntegerDivisionByZero => "integer_division_by_zero",
            TrapKind::BadConversionToInteger => "bad_conversion_to_integer",
            TrapKind::Unreachable => "unreachable",
            TrapKind::Interrupt => "interrupt",
            TrapKind::HeapMisaligned => "heap_misaligned",
            TrapKind::AtomicWaitNonShared => "atomic_wait_non_shared",
        }
    }
}

/// What a host function fails with. It carries the host's own error through
/// the wasm frames between the host function and whoever called into wasm,
/// who gets it back unchanged ([`CallError::Host`]) and can recover its type
/// with [`HostError::downcast_ref`]: the C++ node relies on which exception
/// type arrives (`TimeoutException`, a service's abort, ...).
pub struct HostError(Box<dyn Error + Send + Sync + 'static>);

impl HostError {
    pub fn new(error: impl Error + Send + Sync + 'static) -> HostError {
        HostError(Box::new(error))
    }

    /// An error that is only a message (`psibase::check`, `abortMessage`).
    pub fn msg(message: impl Into<String>) -> HostError {
        HostError(Box::new(Message(message.into())))
    }

    pub fn downcast_ref<E: Error + 'static>(&self) -> Option<&E> {
        self.0.downcast_ref()
    }

    pub fn downcast<E: Error + 'static>(self) -> Result<E, HostError> {
        match self.0.downcast::<E>() {
            Ok(e) => Ok(*e),
            Err(e) => Err(HostError(e)),
        }
    }
}

impl fmt::Debug for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

#[derive(Debug)]
struct Message(String);
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl Error for Message {}

/// A host function was handed a pointer or a span that is not inside the
/// caller's linear memory (`psizam::wasmtime::host_memory_error`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostMemoryError(pub &'static str);
impl fmt::Display for HostMemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl Error for HostMemoryError {}

impl From<HostMemoryError> for HostError {
    fn from(e: HostMemoryError) -> HostError {
        HostError::new(e)
    }
}

/// A failure of a nested call (a service the host function called into) is
/// the failure of the host function, unchanged: the outermost caller sees
/// the innermost error, as a C++ exception would arrive. `CallError::Host`
/// is unwrapped, so the host's own error keeps its type at every level.
impl From<CallError> for HostError {
    fn from(e: CallError) -> HostError {
        match e {
            CallError::Host(host) => host,
            other => HostError(Box::new(other)),
        }
    }
}

/// What a run ends with where a function costs more of the stack than
/// the run has left ([`TrapKind::StackOverflow`]).
pub const STACK_OVERFLOW: &str = "stack overflow";

/// How a call into wasm, or the creation of an instance, failed.
#[derive(Debug)]
pub enum CallError {
    /// A wasm trap (`psizam::wasmtime::trap`). `message` is wasmtime's text,
    /// without frames; for a stack overflow it is "stack overflow".
    Trap { kind: TrapKind, message: String },
    /// A host function failed; this is what it failed with.
    Host(HostError),
    /// THE ENGINE'S POOL IS FULL: every slot of its instances, of its
    /// memories or of its tables is in use ([`pool_is_full`]). No instance
    /// was created and no wasm ran; the engine without a pool creates the
    /// same instance, and [`crate::engine::ModuleCache::instantiate`] has
    /// it from there. How many slots a node has never decides what code
    /// does.
    PoolFull(String),
    /// No instance could be created and no wasm ran, for any other reason
    /// (`psizam::wasmtime::instantiation_error`): the module does not link,
    /// or the engine could not make what the instance needs. No other
    /// engine is asked: of code that admission admitted it is the node's
    /// failure.
    Instantiation(String),
    /// The export is missing or is not what was asked for
    /// (`psizam::wasmtime::error`, "no callable export named ...").
    NoExport(String),
    /// Anything else the engine reports.
    Engine(String),
}

impl CallError {
    /// The class and, for a trap, its kind: what the differential test
    /// compares with the C++ reference.
    pub fn class(&self) -> String {
        match self {
            CallError::Trap { kind, .. } => format!("trap:{}", kind.name()),
            CallError::Host(_) => "host".into(),
            CallError::PoolFull(_) | CallError::Instantiation(_) => "instantiation".into(),
            CallError::NoExport(_) => "no-export".into(),
            CallError::Engine(_) => "error".into(),
        }
    }

    pub fn trap_kind(&self) -> Option<TrapKind> {
        match self {
            CallError::Trap { kind, .. } => Some(*kind),
            _ => None,
        }
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallError::Trap { message, .. } => f.write_str(message),
            CallError::Host(e) => fmt::Display::fmt(e, f),
            CallError::PoolFull(m)
            | CallError::Instantiation(m)
            | CallError::NoExport(m)
            | CallError::Engine(m) => f.write_str(m),
        }
    }
}

impl Error for CallError {}

/// Carries a [`HostError`] inside a `wasmtime::Error` across wasm frames.
#[derive(Debug)]
pub(crate) struct HostFailure(pub(crate) HostError);
impl fmt::Display for HostFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("host function failed")
    }
}
impl Error for HostFailure {}

/// The text of an error without the wasm frames wasmtime attaches to it when
/// backtraces are captured (the shim's `message`).
pub(crate) fn message(error: &wasmtime::Error) -> String {
    let frames = error
        .downcast_ref::<wasmtime::WasmBacktrace>()
        .map(|b| b.to_string());
    let parts: Vec<String> = error
        .chain()
        .map(|part| part.to_string())
        .filter(|part| Some(part) != frames.as_ref())
        .collect();
    parts.join(": ")
}

/// WHETHER AN ENGINE'S ERROR SAYS THAT ITS POOL IS FULL: every slot of its
/// instances, of its memories or of its tables is in use. THE ONE PLACE
/// that decides it.
///
/// The pinned engine has one type of error for every limit of a pool on how
/// many of a thing are live at once (`PoolConcurrencyLimitError`), and says
/// WHICH limit in the error's words alone, `maximum concurrent limit of
/// <limit> for <kind> reached`: the type has no member to ask. The three
/// kinds here are of the things a node's pool has one of for each of its
/// slots. The engine's other kinds are no full pool: a pool of the node has
/// no collected heap at all (`GC heaps`, with the limit 0), and nothing of a
/// node asks a pool for a component instance or a fiber.
///
/// An engine that worded a kind anew would make this false of a full pool,
/// and a node would then end a run for want of a slot. The test
/// `a_full_pool_is_told_by_the_engines_error_and_its_words`, below, makes
/// each of the three pools full and holds the words.
pub(crate) fn pool_is_full(error: &wasmtime::Error) -> bool {
    let Some(limit) = error.downcast_ref::<wasmtime::PoolConcurrencyLimitError>() else {
        return false;
    };
    let words = limit.to_string();
    let kind = words
        .strip_prefix("maximum concurrent limit of ")
        .and_then(|rest| rest.split_once(" for "))
        .and_then(|(_, rest)| rest.strip_suffix(" reached"));
    match kind {
        Some("core instances" | "tables") => true,
        // (a pool's memories are in stripes, one where the memories are not
        // kept apart by protection keys, and the engine names the stripe)
        Some(kind) => kind
            .strip_prefix("memory stripe ")
            .is_some_and(|stripe| stripe.parse::<u32>().is_ok()),
        None => false,
    }
}

/// The shim's `report` and `finish_call`, and the C++ wrapper's `fail`: a
/// host failure gives back the host's error (and, if that is the failure of
/// a nested call, the nested call's error); a trap its kind.
pub(crate) fn call_error(error: wasmtime::Error) -> CallError {
    if error.downcast_ref::<HostFailure>().is_some() {
        return match error.downcast::<HostFailure>() {
            Ok(HostFailure(host)) => match host.downcast::<CallError>() {
                Ok(nested) => nested,
                Err(host) => CallError::Host(host),
            },
            Err(error) => CallError::Engine(message(&error)),
        };
    }
    if let Some(trap) = error.downcast_ref::<wasmtime::Trap>() {
        let kind = TrapKind::of(trap);
        // An exhausted budget is wasmtime's own stack-overflow trap.
        let message = if kind == TrapKind::StackOverflow {
            STACK_OVERFLOW.to_string()
        } else {
            message(&error)
        };
        return CallError::Trap { kind, message };
    }
    CallError::Engine(message(&error))
}

/// The outcome of an action as `ExecutionContextImpl::run` decides it
/// (`ExecutionContextWasmtime.cpp:709-731`): a call that failed after the
/// context was told to stop is a timeout, whatever it failed with.
pub fn classify<R>(result: &Result<R, CallError>, timed_out: bool) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(_) if timed_out => "timeout".into(),
        Err(e) => e.class(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasmtime::{
        Config, Engine, Instance, InstanceAllocationStrategy, Module, PoolingAllocationConfig,
        Store,
    };

    /// What a pool of the pinned engine says where it is asked for one
    /// instance more than it has of a thing: a pool with these totals of
    /// instances, memories, tables and collected heaps, and instances of
    /// the module made until one is refused.
    fn refused_by_a_pool(totals: [u32; 4], module: &str) -> wasmtime::Error {
        let mut pool = PoolingAllocationConfig::new();
        pool.total_core_instances(totals[0])
            .total_memories(totals[1])
            .total_tables(totals[2])
            .total_gc_heaps(totals[3])
            .max_memory_size(1 << 16);
        let mut config = Config::new();
        config.allocation_strategy(InstanceAllocationStrategy::Pooling(pool));
        // A process takes its traps one way, and the engine refuses a second
        // (it panics where an engine is made): this crate's engines take
        // them as Unix signals on macOS too (`engine_config`), and its
        // tests run in one process.
        config.macos_use_mach_ports(false);
        let engine = Engine::new(&config).unwrap();
        let module = Module::new(&engine, module).unwrap();
        let mut store = Store::new(&engine, ());
        for _ in 0..8 {
            if let Err(refused) = Instance::new(&mut store, &module, &[]) {
                return refused;
            }
        }
        panic!("a pool of {totals:?} made eight instances");
    }

    /// A FULL POOL IS TOLD BY THE ENGINE'S ERROR AND ITS WORDS. Each of the
    /// three pools that a node has one slot of for every instance is made
    /// full here, on the pinned engine, and what the engine then says is
    /// held word for word: [`pool_is_full`] reads the kind out of those
    /// words, and the node's cache goes to the engine without a pool for
    /// those three and for nothing else. An engine that words one anew
    /// fails this test, and does not end a node's run for want of a slot.
    ///
    /// The fourth is no full pool: a module with an `externref` global asks
    /// for a collected heap, and a pool with none refuses it in the same
    /// type of error, of another kind. (Admission refuses such a module:
    /// `admission::module::no_externref`.) And an error that is no limit of
    /// a pool is none, whatever its words.
    #[test]
    fn a_full_pool_is_told_by_the_engines_error_and_its_words() {
        const PLAIN: &str = "(module)";
        const MEMORY: &str = "(module (memory 1))";
        const TABLE: &str = "(module (table 1 funcref))";
        const HEAP: &str = "(module (global externref (ref.null extern)))";
        for (totals, module, words, full) in [
            (
                [2, 8, 8, 8],
                PLAIN,
                "maximum concurrent limit of 2 for core instances reached",
                true,
            ),
            (
                [8, 2, 8, 8],
                MEMORY,
                "maximum concurrent limit of 2 for memory stripe 0 reached",
                true,
            ),
            (
                [8, 8, 2, 8],
                TABLE,
                "maximum concurrent limit of 2 for tables reached",
                true,
            ),
            (
                [8, 8, 8, 0],
                HEAP,
                "maximum concurrent limit of 0 for GC heaps reached",
                false,
            ),
        ] {
            let refused = refused_by_a_pool(totals, module);
            assert_eq!(message(&refused), words);
            assert_eq!(pool_is_full(&refused), full, "{words}");
        }
        // The words alone are no full pool: the engine's own error is.
        let words = wasmtime::Error::msg("maximum concurrent limit of 2 for tables reached");
        assert!(!pool_is_full(&words));
    }
}
