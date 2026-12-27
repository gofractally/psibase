//! Engines with their host functions, compiled modules, and instances.
//!
//! A port of the shim (`psizam/wasmtime/shim/src/lib.rs`) together with the
//! C++ wrapper over it (`psizam/include/psizam/wasmtime_backend.hpp`):
//! `Runtime` is `wt::runtime<Host>`, `Module` is `wt::module`, `Instance` is
//! `wt::instance<Host>` (one store holding one instance), `Interrupter` is
//! `wt::interrupter`. `HostContext` is what a host function is handed: the
//! caller's store, through which it reads memory and may re-enter.

use crate::engine::config::{claim_draws, Costs, EngineHandle, EngineOptions};
use crate::engine::error::{
    call_error, message, pool_is_full, CallError, HostFailure, HostMemoryError,
};
use crate::engine::host::Import;
use crate::engine::native_stack::on_native_stack;
use crate::engine::stack_meter;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wasmtime::{
    AsContextMut, Caller, CodeBuilder, Engine, Extern, ExternType, Func, FuncType, Linker, Memory,
    ModuleExport, Store, StoreContextMut, StoreLimits, StoreLimitsBuilder, UpdateDeadline, ValRaw,
    ValType, WasmBacktrace,
};

pub use wasmtime::CompileCancel;

/// The exports a service is entered through (`wt::entry_point`). Each has a
/// fixed signature (`doc/consensus/host-api.json`, `exports`), which a
/// module that exports it must match exactly or it is not compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum EntryPoint {
    /// `start(thisService)`: once, when the instance is created.
    Start = 0,
    /// `called(sender, service, method, argsPtr, argsLen)`: an action, its
    /// arguments where `psibase_alloc` placed them. The service answers
    /// with `setRetval`.
    Called = 1,
    /// `serve(argsPtr, argsLen)`: an HTTP request or a callback of a
    /// node-local service.
    Serve = 2,
    /// `processTransaction(argsPtr, argsLen)`: the transaction service's
    /// entry.
    ProcessTransaction = 3,
    /// `recv(argsPtr, argsLen)`: a message of a socket, for x-http.
    Recv = 4,
    /// `close(argsPtr, argsLen)`: a socket that closed, for x-http.
    Close = 5,
    /// `psibase_alloc(size) -> ptr`: room in the instance's memory for
    /// bytes the node places (an entry's arguments, the answer of a host
    /// call in the alloc form).
    Alloc = 6,
}

const ENTRY_COUNT: usize = 7;
/// The most parameters an entry point takes.
const ENTRY_PARAMS: usize = 5;

impl EntryPoint {
    pub const ALL: [EntryPoint; ENTRY_COUNT] = [
        EntryPoint::Start,
        EntryPoint::Called,
        EntryPoint::Serve,
        EntryPoint::ProcessTransaction,
        EntryPoint::Recv,
        EntryPoint::Close,
        EntryPoint::Alloc,
    ];

    pub fn name(self) -> &'static str {
        match self {
            EntryPoint::Start => "start",
            EntryPoint::Called => "called",
            EntryPoint::Serve => "serve",
            EntryPoint::ProcessTransaction => "processTransaction",
            EntryPoint::Recv => "recv",
            EntryPoint::Close => "close",
            EntryPoint::Alloc => "psibase_alloc",
        }
    }

    /// The parameters: `true` an `i64`, `false` an `i32`.
    fn params(self) -> &'static [bool] {
        const BYTES: &[bool] = &[false, false];
        [
            &[true][..],
            &[true, true, true, false, false][..],
            BYTES,
            BYTES,
            BYTES,
            BYTES,
            &[false][..],
        ][self as usize]
    }

    /// Whether it returns an `i32` (only `psibase_alloc`); the others
    /// return nothing.
    fn returns(self) -> bool {
        self == EntryPoint::Alloc
    }
}

type Entries = [Option<ModuleExport>; ENTRY_COUNT];

/// Finds a module's entry points (the shim's `entries_of`). One that is
/// exported with any other signature than its own is an error: an entry
/// point is never called with a signature that was not checked here.
fn entries_of(module: &wasmtime::Module) -> Result<Entries, String> {
    let mut found: Entries = [None; ENTRY_COUNT];
    for (slot, entry) in found.iter_mut().zip(EntryPoint::ALL) {
        let name = entry.name();
        let Some(ty) = module.get_export(name) else {
            continue;
        };
        let matches = match &ty {
            ExternType::Func(f) => {
                let wide = |ty: &ValType| match ty {
                    ValType::I64 => Some(true),
                    ValType::I32 => Some(false),
                    _ => None,
                };
                let params: Vec<Option<bool>> = f.params().map(|ty| wide(&ty)).collect();
                let results: Vec<Option<bool>> = f.results().map(|ty| wide(&ty)).collect();
                let want: Vec<Option<bool>> =
                    entry.params().iter().map(|wide| Some(*wide)).collect();
                params == want
                    && results
                        == if entry.returns() {
                            vec![Some(false)]
                        } else {
                            vec![]
                        }
            }
            _ => false,
        };
        if !matches {
            return Err(format!(
                "export {name} does not have the signature of that entry point"
            ));
        }
        *slot = module.get_export_index(name);
    }
    Ok(found)
}

/// Why no module was produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompileError {
    /// The compilation was abandoned through its [`CompileCancel`]. Nothing
    /// is wrong with the module (`wt::compile_cancelled`).
    Cancelled,
    /// The engine refuses the module, or the artifact.
    Refused(String),
}

impl CompileError {
    /// Whether the engine refused the module because it does not fit a slot
    /// of the engine's instance pool (`WasmCacheImpl::exceedsPool`). Such a
    /// module belongs to the engine without a pool.
    pub fn exceeds_pool(&self) -> bool {
        matches!(self, CompileError::Refused(m) if m.contains("pooling allocator"))
    }
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompileError::Cancelled => f.write_str("compilation was cancelled"),
            CompileError::Refused(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for CompileError {}

fn compile_error(error: wasmtime::Error) -> CompileError {
    if error.is::<wasmtime::CompileCancelled>() {
        CompileError::Cancelled
    } else {
        CompileError::Refused(message(&error))
    }
}

/// A compiled module and where its entry points are. Shared: any number of
/// instances of it run at once.
#[derive(Clone)]
pub struct Module(pub(crate) Arc<ModuleParts>);

/// Behind one reference count, so that a clone of a [`Module`] writes one
/// shared count, as a clone of the wasmtime module alone did.
pub(crate) struct ModuleParts {
    module: wasmtime::Module,
    entries: Entries,
    /// [`Module::memory_pages`]
    memory_pages: u64,
    /// Where the compiled code is, for the node's memory statistics
    /// (`ranges.rs`); registered until the last clone is dropped.
    #[allow(dead_code)] // held for its `Drop`
    pub(crate) code: crate::engine::ranges::CodeRange,
}

impl Module {
    fn with_entries(module: wasmtime::Module) -> Result<Module, CompileError> {
        let entries = entries_of(&module).map_err(CompileError::Refused)?;
        let code = crate::engine::ranges::CodeRange::of(&module);
        let memory_pages = module
            .resources_required()
            .max_initial_memory_size
            .unwrap_or(0);
        Ok(Module(Arc::new(ModuleParts {
            module,
            entries,
            memory_pages,
            code,
        })))
    }

    /// How many pages of 64 KiB an instance of the module has when it is
    /// made, before anything of the module runs: the least size its memory
    /// declares, and nothing for a module without a memory. Read from the
    /// module, so it is known before an instance is made and is the same
    /// on every host.
    pub fn memory_pages(&self) -> u64 {
        self.0.memory_pages
    }

    /// The compiled artifact. Valid only for the same engine build, target
    /// and engine options; key any store on all three
    /// ([`crate::engine::cache::artifact_key`]).
    pub fn serialize(&self) -> Result<Vec<u8>, String> {
        self.0.module.serialize().map_err(|e| message(&e))
    }

    pub fn has_entry(&self, entry: EntryPoint) -> bool {
        self.0.entries[entry as usize].is_some()
    }

    /// Name and kind of every export, in the module's order.
    pub fn exports(&self) -> Vec<(String, String)> {
        self.0
            .module
            .exports()
            .map(|e| {
                let kind = match e.ty() {
                    ExternType::Func(f) => {
                        let list = |types: Vec<ValType>| {
                            types
                                .iter()
                                .map(|t| t.to_string())
                                .collect::<Vec<_>>()
                                .join(",")
                        };
                        format!(
                            "func({})->({})",
                            list(f.params().collect()),
                            list(f.results().collect())
                        )
                    }
                    ExternType::Global(_) => "global".to_string(),
                    ExternType::Table(_) => "table".to_string(),
                    ExternType::Memory(_) => "memory".to_string(),
                    _ => "other".to_string(),
                };
                (e.name().to_string(), kind)
            })
            .collect()
    }
}

impl EngineHandle {
    /// Compiles a binary module with deterministic stack accounting
    /// (`runtime::compile_metered`). `costs` is the stack byte cost of each
    /// defined function, in order: `psizam::admission::Admitted::costs`.
    /// Validation here is wasmtime's; admission must already have passed.
    /// The instance's start function, if the module has one, is held back
    /// for [`Instance::run_start`].
    pub fn compile_metered(
        &self,
        wasm: &[u8],
        costs: &[u32],
        cancel: Option<&CompileCancel>,
    ) -> Result<Module, CompileError> {
        let wasm = stack_meter::with_costs(wasm, costs)
            .map_err(|e| CompileError::Refused(format!("stack accounting: {e}")))?;
        let mut builder = CodeBuilder::new(&self.engine);
        if let Some(cancel) = cancel {
            builder.cancel_handle(cancel);
        }
        let compiled = builder
            .wasm_binary(&wasm, None)
            .and_then(|b| b.compile_module())
            .map_err(compile_error)?;
        Module::with_entries(compiled)
    }

    /// Loads an artifact produced by [`Module::serialize`] (`runtime::load`).
    ///
    /// # Safety
    ///
    /// wasmtime does not validate machine code it is given: the bytes must
    /// be what `serialize` produced, unaltered. [`crate::engine::cache::ArtifactCache`]
    /// returns only records whose digest it has verified.
    pub unsafe fn load(&self, artifact: &[u8]) -> Result<Module, CompileError> {
        // SAFETY: the caller's contract.
        let module = unsafe { wasmtime::Module::deserialize(&self.engine, artifact) }
            .map_err(compile_error)?;
        Module::with_entries(module)
    }
}

/// The limits of one instance (`wt::instance_limits`); the node sets them
/// from the chain's `VMOptions` (`ExecutionContextWasmtime.cpp:638`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceLimits {
    /// `max_pages * 65536`. Growth beyond it fails (`memory.grow` returns
    /// -1); it is not a trap.
    pub max_memory_bytes: u64,
    /// `max_table_elements`. Growth beyond it fails (`table.grow` returns -1).
    pub max_table_elements: u64,
}

impl InstanceLimits {
    pub fn of(options: &crate::admission::VmOptions) -> InstanceLimits {
        InstanceLimits {
            max_memory_bytes: u64::from(options.max_pages) * 65536,
            max_table_elements: u64::from(options.max_table_elements),
        }
    }
}

/// One wasm frame of a backtrace (`wt::frame`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Index in the module's function index space (imports come first).
    pub function_index: u32,
    /// From the module's name section, as written there.
    pub function_name: Option<String>,
    /// Offset of the frame's instruction in the module binary.
    pub module_offset: Option<usize>,
    /// From the module's DWARF: only with service debugging.
    pub file: Option<String>,
    pub line: u32,
    pub column: u32,
}

fn frames_of(backtrace: Option<&WasmBacktrace>) -> Vec<Frame> {
    let Some(backtrace) = backtrace else {
        return Vec::new();
    };
    backtrace
        .frames()
        .iter()
        .map(|frame| {
            let symbol = frame.symbols().first();
            Frame {
                function_index: frame.func_index(),
                function_name: frame.func_name().map(str::to_owned),
                module_offset: frame.module_offset(),
                file: symbol.and_then(|s| s.file()).map(str::to_owned),
                line: symbol.and_then(|s| s.line()).unwrap_or(0),
                column: symbol.and_then(|s| s.column()).unwrap_or(0),
            }
        })
        .collect()
}

/// What a gate of grows has been asked since it was set
/// ([`Instance::gate_grows`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Grows {
    /// The grows it was asked to pay for: those the instance's limits and
    /// the memory's own maximum allow.
    pub asked: u64,
    /// The 64 KiB pages of the grows it granted. Those of a grant the
    /// engine then did not map are taken out again when the gate is next
    /// asked; where the host draws before that
    /// ([`Instance::grown_paid`]) the grant is forgotten and they STAY
    /// COUNTED for good. Nothing a run ends with hangs on this number:
    /// tests read it.
    pub granted: u64,
    /// It ended a run at a grow the run's gas did not cover.
    pub refused: bool,
}

/// THE GATE OF AN INSTANCE'S GROWS (doc/consensus/claims-build.md, 4.1,
/// "Memory"): where the run that holds the instance pays for memory by
/// the page, a grow is held to the gas of the run AT THE GROW, before
/// anything is mapped.
///
/// The engine asks its limiter at every grow and hands it no store, so
/// the gas the run has left cannot be read there. The gate asks with a
/// BOUND instead ([`GrowGate::left`]): what the run had left when the
/// host last set or charged the instance's gas (`gas`), less the price of
/// the pages granted that the host has not drawn yet (`unpaid`). While
/// wasm runs the gas only falls, so the bound is never under what the run
/// has left ONCE THE PAGES GRANTED AND MAPPED ARE PAID. (The gas itself
/// holds their price until the host draws it: set at 25, with two pages at
/// 10 granted and mapped and one unit used since, the gas reads 24, 20 of
/// it are owed, and the bound is 5 over the 4 the run has.) A GROW THE
/// BOUND DOES NOT COVER IS ONE THE RUN CANNOT PAY, and ends the run there.
/// A grow the bound covers is granted and its price is unpaid; the host
/// draws it from the real gas at its next chance
/// ([`Instance::grown_paid`]).
///
/// THE PRICE OF A GRANT IS TAKEN BEFORE THE ENGINE MAPS ANYTHING, and the
/// engine may then fail to map (a host with no memory to give): the
/// `memory.grow` answers -1 and the memory is as it was. Such a grant is
/// not owed, or the bound would be under what the run has. The gate goes
/// by the one thing it is told for certain, the size of the memory at
/// each grow: a memory does not shrink, so one that is smaller than the
/// last grant made it was not grown by that grant, whose price is taken
/// out of what is unpaid before the new grow is priced
/// ([`GrowGate::not_mapped`]). (The engine also says when a grow failed,
/// `memory_grow_failed`. The gate does not go by that: the engine says
/// nothing when a grow is mapped, and it reports a failure also where it
/// has not asked its limiter about the grow (`Memory::grow`, for a size
/// the memory's type cannot hold, which only a memory of 1-byte pages
/// has: not admitted by this engine's configuration). The last grant is
/// then one the report says nothing of, and may be one that was mapped.)
///
/// THE TWO NUMBERS ARE KEPT APART, AND THE BOUND IS WORKED OUT AT EACH
/// GROW. A host may set the gas under what is unpaid (after a grant that
/// was not mapped, whose price is still counted until the next grow). A
/// bound kept as one number is 0 then and has lost by how much; the price
/// given back at the next grow would lift it over the gas the host set,
/// and a run would be granted pages it never had the gas for. Kept apart,
/// a price given back only lowers what is unpaid: THE BOUND IS NEVER OVER
/// THE GAS THE HOST LAST SET, less what is granted, mapped and not drawn,
/// in whatever order a host fails a grow, draws and sets the gas.
#[derive(Default)]
struct GrowGate {
    /// The price of a 64 KiB page, in gas.
    page_gas: u64,
    /// What the run had left when the host last set or charged the
    /// instance's gas.
    gas: u64,
    /// The price of the pages granted and not drawn by the host yet; that
    /// of the last grant also where the engine did not map it, until the
    /// next grow finds that out.
    unpaid: u64,
    grows: Grows,
    /// The last grant, while its price is in `unpaid`.
    last: Option<Granted>,
}

/// A grant of a gate.
struct Granted {
    /// The size of the memory once it is mapped, in bytes.
    to: usize,
    price: u64,
    pages: u64,
}

impl GrowGate {
    /// THE BOUND a grow is held to: what the run had when the host last
    /// set its gas, less what is granted and not drawn. Nothing where the
    /// host set the gas under what is unpaid.
    fn left(&self) -> u64 {
        self.gas.saturating_sub(self.unpaid)
    }

    /// The memory has `current` bytes: a last grant that would have made
    /// it larger was not mapped, and is not owed.
    fn not_mapped(&mut self, current: usize) {
        if let Some(granted) = self.last.take() {
            if current < granted.to {
                self.unpaid = self.unpaid.saturating_sub(granted.price);
                self.grows.granted -= granted.pages;
            }
        }
    }

    /// The host has drawn for every page the memory has: nothing of a
    /// grant is owed, whether or not it was mapped.
    fn paid(&mut self) {
        self.unpaid = 0;
        self.last = None;
    }
}

/// What a gate ends a run with: a failure of the engine's limiter, which
/// ends the `memory.grow` as a trap does.
#[derive(Debug)]
struct GrowOverGas;

impl std::fmt::Display for GrowOverGas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the gas of the run does not cover the pages of a memory.grow")
    }
}

impl std::error::Error for GrowOverGas {}

/// A store's limiter: the limits of its instance and, where one is set,
/// the gate of its grows.
struct Limits {
    store: StoreLimits,
    gate: Option<GrowGate>,
}

impl Limits {
    /// The host set or charged the instance's gas: `fuel` is what the run
    /// has left.
    fn gas_is(&mut self, fuel: u64) {
        if let Some(gate) = &mut self.gate {
            gate.gas = fuel;
        }
    }
}

impl wasmtime::ResourceLimiter for Limits {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        // The limits first, and the memory's own maximum: a grow they
        // refuse answers -1 as it always did, and is asked no price.
        if !self.store.memory_growing(current, desired, maximum)?
            || maximum.is_some_and(|maximum| desired > maximum)
        {
            return Ok(false);
        }
        let Some(gate) = &mut self.gate else {
            return Ok(true);
        };
        gate.not_mapped(current);
        let pages = (desired.saturating_sub(current) as u64).div_ceil(claim_draws::PAGE_BYTES);
        gate.grows.asked += 1;
        let price = u128::from(pages) * u128::from(gate.page_gas);
        if price > u128::from(gate.left()) {
            // NOT -1: code could see that and go another way. The run
            // ends here, and its host says what for (`Grows::refused`).
            gate.grows.refused = true;
            return Err(wasmtime::Error::new(GrowOverGas));
        }
        // (within the bound, so within the gas: the sum fits)
        gate.unpaid += price as u64;
        gate.grows.granted += pages;
        gate.last = Some(Granted {
            to: desired,
            price: price as u64,
            pages,
        });
        Ok(true)
    }

    fn memory_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.store.memory_grow_failed(error)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.store.table_growing(current, desired, maximum)
    }

    fn table_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.store.table_grow_failed(error)
    }

    fn instances(&self) -> usize {
        self.store.instances()
    }

    fn tables(&self) -> usize {
        self.store.tables()
    }

    fn memories(&self) -> usize {
        self.store.memories()
    }
}

/// What a store holds (the shim's `Data`, with the host object in place of
/// a pointer to it).
pub struct StoreData<T> {
    host: T,
    memory: Option<Memory>,
    native_stack: usize,
    limits: Limits,
    interrupt: Arc<AtomicBool>,
    instance: Option<wasmtime::Instance>,
    entries: Entries,
    entry_funcs: [Option<Func>; ENTRY_COUNT],
    failure_backtrace: Vec<Frame>,
}

/// An engine and the host functions modules may import (`wt::runtime`).
pub struct Runtime<T: 'static> {
    handle: EngineHandle,
    linker: Linker<StoreData<T>>,
}

impl<T: 'static> Runtime<T> {
    /// Makes the engine and registers `imports`, each as `env.<name>`.
    /// A module that imports anything else fails to instantiate.
    pub fn new(options: EngineOptions, imports: &[Import<T>]) -> Result<Runtime<T>, String> {
        Runtime::with_engine(EngineHandle::new(options)?, imports)
    }

    pub fn with_engine(handle: EngineHandle, imports: &[Import<T>]) -> Result<Runtime<T>, String> {
        let engine = &handle.engine;
        let mut linker = Linker::<StoreData<T>>::new(engine);
        for import in imports {
            let types = |codes: &[u8]| -> Result<Vec<ValType>, String> {
                codes
                    .iter()
                    .map(|code| match code {
                        0x7f => Ok(ValType::I32),
                        0x7e => Ok(ValType::I64),
                        _ => Err(format!("env.{}: unknown value type", import.name)),
                    })
                    .collect()
            };
            let ty = FuncType::new(engine, types(import.params)?, types(import.results)?);
            let call = import.call;
            let slots = import.params.len().max(import.results.len());
            // SAFETY: `call` reads exactly `params.len()` values of the
            // types of `ty`, which wasmtime has initialized, and writes
            // exactly `results.len()` values of the types of `ty`: both
            // were generated from one declaration (`host_functions!`).
            let defined = unsafe {
                linker.func_new_unchecked(
                    "env",
                    import.name,
                    ty,
                    move |caller: Caller<'_, StoreData<T>>, values: &mut [MaybeUninit<ValRaw>]| {
                        debug_assert!(values.len() >= slots);
                        let mut context = HostContext {
                            caller,
                            memory: None,
                        };
                        match call(&mut context, values) {
                            Ok(()) => Ok(()),
                            Err(e) => Err(wasmtime::Error::new(HostFailure(e))),
                        }
                    },
                )
            };
            if let Err(e) = defined {
                return Err(message(&e));
            }
        }
        Ok(Runtime { handle, linker })
    }

    pub fn engine(&self) -> &EngineHandle {
        &self.handle
    }

    /// Creates a store with `limits` holding `host`, and an instance of
    /// `module` in it (`wt::instance`'s constructor). Data and element
    /// segments are applied. The module's start function has not run:
    /// [`Instance::init`] runs it once a stack budget is set.
    ///
    /// [`CallError::PoolFull`] means that nothing ran and that this
    /// engine's pool has no free slot: an engine without a pool creates the
    /// same instance. [`CallError::Instantiation`] means that nothing ran,
    /// for any other reason. A trap (a segment out of bounds) is the
    /// module's own failure.
    pub fn instantiate(
        &self,
        module: &Module,
        host: T,
        limits: InstanceLimits,
    ) -> Result<Instance<T>, CallError> {
        let engine = &self.handle.engine;
        let native_stack = self.handle.options.native_stack as usize;
        let data = StoreData {
            host,
            memory: None,
            native_stack,
            limits: Limits {
                store: StoreLimitsBuilder::new()
                    .memory_size(limits.max_memory_bytes as usize)
                    .table_elements(limits.max_table_elements as usize)
                    .instances(1)
                    .memories(1)
                    .tables(1)
                    .trap_on_grow_failure(false)
                    .build(),
                gate: None,
            },
            interrupt: Arc::new(AtomicBool::new(false)),
            instance: None,
            entries: module.0.entries,
            entry_funcs: [None; ENTRY_COUNT],
            failure_backtrace: Vec::new(),
        };
        let mut store = Store::new(engine, data);
        store.limiter(|d| &mut d.limits);
        // How a store is interrupted (`Interrupter::fire`): its flag is
        // raised, then the engine's epoch is incremented once. Every tick
        // of an engine reaches every store of that engine; only the store
        // whose flag is raised stops, the rest move their deadline one tick
        // on. One tick is enough because the flag is raised BEFORE the
        // tick, and because the fork measures `Continue(1)` from the epoch
        // the store read before it called this callback (gofractally/
        // wasmtime, `new_epoch` in vm/libcalls.rs; gofractally/psibase#2263).
        // Do not move this to an engine without that change.
        if self.handle.options.fuel {
            // For what the engine counts while it makes the instance. An
            // index thread's instance keeps what is left until the host
            // says how much (`Instance::set_fuel`); a claim engine's has
            // it taken away again, below.
            let _ = store.set_fuel(u64::MAX);
        }
        store.set_epoch_deadline(1);
        store.epoch_deadline_callback(|state| {
            if state.data().interrupt.load(Ordering::SeqCst) {
                Ok(UpdateDeadline::Interrupt)
            } else {
                Ok(UpdateDeadline::Continue(1))
            }
        });
        let outcome = on_native_stack(native_stack, || {
            self.linker.instantiate(&mut store, &module.0.module)
        });
        match outcome {
            Ok(instance) => {
                // AN INSTANCE OF A CLAIM ENGINE HAS NO GAS UNTIL IT IS
                // GIVEN SOME. Nothing of the module has run (its start
                // function is held back), and nothing of it runs on what
                // the engine was given to make the instance: a host that
                // states no amount gets a run that ends at once, not one
                // without a limit.
                if self.handle.options.fuel && self.handle.options.costs == Costs::EveryOperator {
                    let _ = store.set_fuel(0);
                }
                // Host functions take pointers into the module's memory
                // whether or not the module exports it.
                let memory = instance
                    .get_memory(&mut store, "memory")
                    .or_else(|| instance.psizam_memory0(&store).map(|(memory, _)| memory));
                // A memory outside a pool is mapped for this instance
                // alone; a pool's slots are known since the engine was made
                // and nothing is done here for them (`ranges.rs`).
                let live_memory = match memory {
                    Some(memory) if self.handle.pool.is_none() => Some(
                        crate::engine::ranges::LiveMemory::new(memory.data_ptr(&store) as usize),
                    ),
                    _ => None,
                };
                let data = store.data_mut();
                data.memory = memory;
                data.instance = Some(instance);
                Ok(Instance {
                    live_memory,
                    store,
                    initialized: false,
                })
            }
            Err(e) => {
                let full = pool_is_full(&e);
                Err(match call_error(e) {
                    // Not a trap and not a host failure: no instance, no wasm ran.
                    CallError::Engine(message) if full => CallError::PoolFull(message),
                    CallError::Engine(message) => CallError::Instantiation(message),
                    other => other,
                })
            }
        }
    }
}

/// Stops one instance from any thread (`wt::interrupter`). Takes effect at
/// the instance's next loop iteration or function entry; a host function in
/// progress finishes first. Outlives the instance it was made from. The
/// instance must not be used again afterwards.
#[derive(Clone)]
pub struct Interrupter {
    flag: Arc<AtomicBool>,
    engine: Engine,
}

impl Interrupter {
    pub fn fire(&self) {
        // Flag first, then the tick: see where the store's callback is set.
        self.flag.store(true, Ordering::SeqCst);
        self.engine.increment_epoch();
    }

    /// Whether [`fire`](Interrupter::fire) has been called.
    pub fn fired(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// A value of a dynamically typed call. Floats are their bits: the test
/// compares NaN payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    I32(i32),
    I64(i64),
    F32(u32),
    F64(u64),
    V128(u128),
}

// What is common to a top-level call and a call from inside a host function:
// both hold a borrow of the store.

fn finish<T: 'static>(
    mut cx: StoreContextMut<'_, StoreData<T>>,
    outcome: wasmtime::Result<()>,
) -> Result<(), CallError> {
    match outcome {
        Ok(()) => Ok(()),
        Err(e) => {
            cx.data_mut().failure_backtrace = frames_of(e.downcast_ref::<WasmBacktrace>());
            Err(call_error(e))
        }
    }
}

/// Enters through an entry point with `args`, one for each of its
/// parameters (an `i32` parameter takes the low half). Returns what the
/// entry returns: `psibase_alloc`'s pointer, 0 for the others.
fn enter_in<T: 'static>(
    mut cx: StoreContextMut<'_, StoreData<T>>,
    entry: EntryPoint,
    args: &[u64],
) -> Result<u32, CallError> {
    let index = entry as usize;
    let missing = || CallError::NoExport(format!("no callable export named {}", entry.name()));
    let func = match cx.data().entry_funcs[index] {
        Some(func) => func,
        None => {
            let export = cx.data().entries[index].ok_or_else(missing)?;
            let instance = cx.data().instance.ok_or_else(missing)?;
            let Some(Extern::Func(func)) = instance.get_module_export(&mut cx, &export) else {
                return Err(missing());
            };
            cx.data_mut().entry_funcs[index] = Some(func);
            func
        }
    };
    let params = entry.params();
    if args.len() != params.len() {
        return Err(CallError::NoExport(format!(
            "export {} does not take the given arguments",
            entry.name()
        )));
    }
    let native_stack = cx.data().native_stack;
    cx.data_mut().failure_backtrace.clear();
    // The arguments go straight into the slots the call reads; the one
    // result, if any, comes back in the first.
    let mut values = [ValRaw::i64(0); ENTRY_PARAMS];
    for ((slot, arg), wide) in values.iter_mut().zip(args).zip(params) {
        *slot = if *wide {
            ValRaw::i64(*arg as i64)
        } else {
            ValRaw::i32(*arg as u32 as i32)
        };
    }
    let outcome = on_native_stack(native_stack, || {
        // SAFETY: `entries_of` checked this export against exactly this
        // signature, which reads its parameters from the first slots and
        // writes at most one result to the first.
        unsafe {
            func.call_unchecked(
                &mut cx,
                std::ptr::slice_from_raw_parts_mut(values.as_mut_ptr(), ENTRY_PARAMS),
            )
        }
    });
    let returned = if entry.returns() {
        values[0].get_i32() as u32
    } else {
        0
    };
    finish(cx, outcome).map(|()| returned)
}

/// Calls `func` with `values`, which holds the arguments from index 0 and
/// receives the results from index 0 (the shim's `pzwt_call`). This is the
/// one way into wasm for everything that is not an entry point, as in the
/// C++: how much native stack lies between the host and the first wasm frame
/// is then the same for every kind of call.
///
/// # Safety
///
/// `values` must hold the parameters of `func`'s type, initialized, and have
/// room for its results.
unsafe fn call_raw_in<T: 'static>(
    mut cx: StoreContextMut<'_, StoreData<T>>,
    func: Func,
    values: &mut [ValRaw],
) -> Result<(), CallError> {
    let native_stack = cx.data().native_stack;
    cx.data_mut().failure_backtrace.clear();
    let outcome = on_native_stack(native_stack, || {
        // SAFETY: the caller's contract.
        unsafe { func.call_unchecked(&mut cx, std::ptr::from_mut::<[ValRaw]>(values)) }
    });
    finish(cx, outcome)
}

/// An export by a name the caller gives: with the three functions below,
/// for this crate's own tests and its scenario runner alone (the feature
/// `testing`). The node enters a module by an entry point ([`enter_in`]).
#[cfg(any(test, feature = "testing"))]
fn func_named<T: 'static>(
    cx: &mut StoreContextMut<'_, StoreData<T>>,
    name: &str,
) -> Result<Func, CallError> {
    let missing = || CallError::NoExport(format!("no callable export named {name}"));
    let instance = cx.data().instance.ok_or_else(missing)?;
    instance.get_func(&mut *cx, name).ok_or_else(missing)
}

/// `instance::call<void>(name)`: an export that takes nothing and returns
/// nothing, looked up by name.
#[cfg(any(test, feature = "testing"))]
fn call_void_in<T: 'static>(
    mut cx: StoreContextMut<'_, StoreData<T>>,
    name: &str,
) -> Result<(), CallError> {
    let func = func_named(&mut cx, name)?;
    let ty = func.ty(&cx);
    if ty.params().len() != 0 || ty.results().len() != 0 {
        return Err(CallError::NoExport(format!(
            "export {name} does not have the requested signature"
        )));
    }
    // SAFETY: the function takes and returns nothing.
    unsafe { call_raw_in(cx, func, &mut [ValRaw::i64(0)]) }
}

#[cfg(any(test, feature = "testing"))]
fn call_dynamic_in<T: 'static>(
    mut cx: StoreContextMut<'_, StoreData<T>>,
    name: &str,
    args: &[Value],
) -> Result<Vec<Value>, CallError> {
    let func = func_named(&mut cx, name)?;
    let ty = func.ty(&cx);
    let mismatch =
        || CallError::NoExport(format!("export {name} does not take the given arguments"));
    if ty.params().len() != args.len() {
        return Err(mismatch());
    }
    let results: Vec<ValType> = ty.results().collect();
    let mut values = vec![ValRaw::i64(0); args.len().max(results.len()).max(1)];
    for ((arg, want), slot) in args.iter().zip(ty.params()).zip(values.iter_mut()) {
        *slot = match (arg, want) {
            (Value::I32(v), ValType::I32) => ValRaw::i32(*v),
            (Value::I64(v), ValType::I64) => ValRaw::i64(*v),
            (Value::F32(v), ValType::F32) => ValRaw::f32(*v),
            (Value::F64(v), ValType::F64) => ValRaw::f64(*v),
            (Value::V128(v), ValType::V128) => ValRaw::v128(*v),
            _ => return Err(mismatch()),
        };
    }
    if results.iter().any(|t| {
        !matches!(
            t,
            ValType::I32 | ValType::I64 | ValType::F32 | ValType::F64 | ValType::V128
        )
    }) {
        return Err(CallError::NoExport(format!(
            "no callable export named {name}"
        )));
    }
    // SAFETY: every parameter slot was written with a value of the
    // parameter's type, and there is a slot for every result.
    unsafe { call_raw_in(cx, func, &mut values) }?;
    Ok(results
        .iter()
        .zip(&values)
        .map(|(ty, raw)| match ty {
            ValType::I32 => Value::I32(raw.get_i32()),
            ValType::I64 => Value::I64(raw.get_i64()),
            ValType::F32 => Value::F32(raw.get_f32()),
            ValType::F64 => Value::F64(raw.get_f64()),
            _ => Value::V128(raw.get_v128()),
        })
        .collect())
}

fn run_start_in<T: 'static>(mut cx: StoreContextMut<'_, StoreData<T>>) -> Result<(), CallError> {
    let Some(instance) = cx.data().instance else {
        return Ok(());
    };
    let Some(func) = instance.psizam_deferred_start(&mut cx) else {
        return Ok(());
    };
    // SAFETY: a start function takes and returns nothing.
    unsafe { call_raw_in(cx, func, &mut [ValRaw::i64(0)]) }
}

/// One store holding one instance of a service (`wt::instance`), with the
/// part of `ExecutionContextImpl` that is not chain policy: initialization
/// and the stack budget around a call.
///
/// An instance lives as long as its transaction's execution context: the
/// node creates one per service a transaction touches and runs every action
/// of that transaction on that service in it. Nothing is reset between
/// actions: memory, globals and tables carry over, as in the C++ node. A new
/// transaction gets new instances.
pub struct Instance<T: 'static> {
    /// Before `store`: the memory leaves the statistics, then is unmapped.
    #[allow(dead_code)] // held for its `Drop`
    pub(crate) live_memory: Option<crate::engine::ranges::LiveMemory>,
    store: Store<StoreData<T>>,
    initialized: bool,
}

impl<T: 'static> Instance<T> {
    pub fn host(&self) -> &T {
        &self.store.data().host
    }

    pub fn host_mut(&mut self) -> &mut T {
        &mut self.store.data_mut().host
    }

    /// Sets the stack bytes available to wasm: what the next call into wasm
    /// starts with. A call leaves the value as it found it, however it ends.
    pub fn set_stack_remaining(&mut self, bytes: u32) {
        self.store.psizam_set_stack_remaining(u64::from(bytes));
    }

    /// Stack bytes still available: the value last set.
    pub fn stack_remaining(&self) -> u32 {
        // The budget is set from a u32 and only ever decreases.
        self.store.psizam_stack_remaining() as u32
    }

    /// The fuel the store has left; `None` on an engine that counts none
    /// ([`EngineOptions::fuel`]).
    pub fn fuel(&self) -> Option<u64> {
        self.store.get_fuel().ok()
    }

    /// What the store may use from here on. Nothing on an engine that
    /// counts no fuel.
    pub fn set_fuel(&mut self, fuel: u64) {
        let _ = self.store.set_fuel(fuel);
        self.store.data_mut().limits.gas_is(fuel);
    }

    /// FROM HERE ON A GROW OF THIS INSTANCE'S MEMORY IS HELD TO THE GAS OF
    /// ITS RUN ([`GrowGate`]): each 64 KiB page costs `page_gas`, and a
    /// grow that what the run has left does not cover ends the run at the
    /// grow, with nothing mapped ([`grows`](Self::grows) then says
    /// `refused`). Set after the instance is made: the pages a memory is
    /// made with are the host's to draw before.
    pub fn gate_grows(&mut self, page_gas: u64) {
        let gas = self.store.get_fuel().unwrap_or(0);
        self.store.data_mut().limits.gate = Some(GrowGate {
            page_gas,
            gas,
            ..GrowGate::default()
        });
    }

    /// What the gate of this instance's grows has been asked; nothing
    /// where none is set.
    pub fn grows(&self) -> Grows {
        self.store
            .data()
            .limits
            .gate
            .as_ref()
            .map(|gate| gate.grows)
            .unwrap_or_default()
    }

    /// The host has drawn, from the gas of the run, the price of every
    /// page the gate granted so far.
    ///
    /// THE GATE DEPENDS ON THE HOST SETTING THE INSTANCE'S GAS
    /// ([`set_fuel`](Self::set_fuel)) AFTER A DRAW, BEFORE THE INSTANCE
    /// RUNS ON. From this call the gate's bound is the whole gas of the
    /// last set, which is over what the run has by what was just drawn,
    /// until the gas is set again: a grow asked in between would be held
    /// to a bound that is too high by that much. Every caller sets it
    /// today (`psinode-native`, `execution_context.rs`: the draw at a call
    /// to the node, `pay_grown_at_call`, charges the instance or leaves it
    /// nothing, and both set its gas; the draws when an entry ends,
    /// `pay_grown`, are from the transaction's count, and the instance is
    /// given its gas when it is next entered or, where a call of its own
    /// was waiting for that entry, when that call returns to it). A host
    /// that draws and lets the instance run on without setting its gas
    /// breaks the bound.
    pub fn grown_paid(&mut self) {
        if let Some(gate) = &mut self.store.data_mut().limits.gate {
            gate.paid();
        }
    }

    /// Runs the module's start function, if it has one. It was held back
    /// until the host had set a stack budget.
    pub fn run_start(&mut self) -> Result<(), CallError> {
        run_start_in(self.store.as_context_mut())
    }

    /// `ExecutionContextImpl::init` after the instance exists: with `stack`
    /// bytes available, the module's start function, then the service's
    /// `start` export with `service`.
    pub fn init(&mut self, stack: u32, service: u64) -> Result<(), CallError> {
        self.set_stack_remaining(stack);
        self.run_start()?;
        // `start` is optional: a module without it is initialised
        if self.has_entry(EntryPoint::Start) {
            self.enter(EntryPoint::Start, &[service])?;
        }
        self.initialized = true;
        Ok(())
    }

    /// [`init`](Instance::init) for a module that is not a service and has
    /// no `start` export (tests and tools): the start function only.
    pub fn init_without_start(&mut self, stack: u32) -> Result<(), CallError> {
        self.set_stack_remaining(stack);
        self.run_start()?;
        self.initialized = true;
        Ok(())
    }

    /// Whether [`init`](Instance::init) has completed.
    pub fn initialized(&self) -> bool {
        self.initialized
    }

    /// `ExecutionContextImpl::run` for an instance that is initialized: `f`
    /// runs with `stack` bytes available, and the budget the instance had
    /// before is restored afterwards, however `f` ends.
    pub fn run<R>(&mut self, stack: u32, f: impl FnOnce(&mut Instance<T>) -> R) -> R {
        let previous = self.stack_remaining();
        self.set_stack_remaining(stack);
        let result = f(self);
        self.set_stack_remaining(previous);
        result
    }

    /// Whether the module exports the entry point.
    pub fn has_entry(&self, entry: EntryPoint) -> bool {
        self.store.data().entries[entry as usize].is_some()
    }

    /// Enters the instance through an entry point, with one argument for
    /// each of its parameters.
    pub fn enter(&mut self, entry: EntryPoint, args: &[u64]) -> Result<(), CallError> {
        enter_in(self.store.as_context_mut(), entry, args).map(|_| ())
    }

    /// Calls the instance's `psibase_alloc(size)`: where the instance
    /// made room. The pointer is the instance's word, not checked here.
    pub fn alloc(&mut self, size: u32) -> Result<u32, CallError> {
        enter_in(
            self.store.as_context_mut(),
            EntryPoint::Alloc,
            &[u64::from(size)],
        )
    }

    /// Calls an export that takes nothing and returns nothing, by a name
    /// the caller gives. For this crate's tests and its scenario runner
    /// (the feature `testing`): the node enters a module through
    /// [`enter`](Instance::enter) and has no function that takes a name.
    #[cfg(any(test, feature = "testing"))]
    pub fn call_void(&mut self, name: &str) -> Result<(), CallError> {
        call_void_in(self.store.as_context_mut(), name)
    }

    /// Calls any export with numeric parameters and results, by a name the
    /// caller gives. As [`call_void`](Instance::call_void): the feature
    /// `testing`.
    #[cfg(any(test, feature = "testing"))]
    pub fn call_dynamic(&mut self, name: &str, args: &[Value]) -> Result<Vec<Value>, CallError> {
        call_dynamic_in(self.store.as_context_mut(), name, args)
    }

    /// The instance's linear memory; empty if it has none.
    pub fn memory(&self) -> &[u8] {
        match self.store.data().memory {
            Some(memory) => memory.data(&self.store),
            None => &[],
        }
    }

    pub fn memory_mut(&mut self) -> &mut [u8] {
        match self.store.data().memory {
            Some(memory) => memory.data_mut(&mut self.store),
            None => &mut [],
        }
    }

    /// Makes `flag` the flag this instance is stopped by, in place of its
    /// own (plan T32): one flag for every instance a thread runs, raised
    /// by whoever watches that thread's time budget, which then ticks the
    /// engines ([`crate::engine::Runtimes::tick`]). The order is the one of
    /// [`Interrupter::fire`]: the flag first, then the tick. An
    /// [`Interrupter`] taken before this call no longer stops the instance.
    pub fn set_interrupt_flag(&mut self, flag: Arc<AtomicBool>) {
        self.store.data_mut().interrupt = flag;
    }

    pub fn interrupter(&self) -> Interrupter {
        Interrupter {
            flag: self.store.data().interrupt.clone(),
            engine: self.store.engine().clone(),
        }
    }

    /// The wasm frames that were on the stack when the most recent call
    /// into this instance failed, innermost first; empty without service
    /// debugging.
    pub fn failure_backtrace(&self) -> &[Frame] {
        &self.store.data().failure_backtrace
    }
}

/// A pointer and a length into the caller's linear memory, as a host
/// function receives a `std::span`: two `i32`. It was checked against the
/// memory's size when the host function was entered; an empty span is
/// accepted wherever it points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub ptr: u32,
    pub len: u32,
}

/// One `i32` pointing at a `T` in the caller's linear memory
/// (`argument_proxy<T*>`), checked for `size_of::<T>()` bytes when the host
/// function was entered. No alignment is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ptr<T> {
    pub ptr: u32,
    marker: std::marker::PhantomData<T>,
}

impl<T> Ptr<T> {
    pub(crate) fn new(ptr: u32) -> Ptr<T> {
        Ptr {
            ptr,
            marker: std::marker::PhantomData,
        }
    }
}

pub(crate) const SPAN_OUTSIDE: HostMemoryError =
    HostMemoryError("host span is outside linear memory");
pub(crate) const POINTER_OUTSIDE: HostMemoryError =
    HostMemoryError("host pointer is outside linear memory");

/// The span rule of `value_traits<std::span>::load`
/// (`wasmtime_backend.hpp:380`).
pub(crate) fn check_span(
    span: Span,
    memory_size: usize,
    memory16: bool,
) -> Result<(), HostMemoryError> {
    let ptr = u64::from(span.ptr);
    let count = u64::from(span.len);
    let size = memory_size as u64;
    if count == 0 {
        // Ordinary memories accept an empty span wherever it points. A
        // memory16 module's is checked, start included.
        if memory16 && ptr > size {
            return Err(SPAN_OUTSIDE);
        }
        return Ok(());
    }
    if ptr > size || count > size - ptr {
        return Err(SPAN_OUTSIDE);
    }
    Ok(())
}

/// The pointer rule of `value_traits<argument_proxy<T*>>::load`
/// (`WasmtimeHost.hpp:22`).
pub(crate) fn check_pointer(
    ptr: u32,
    bytes: usize,
    memory_size: usize,
) -> Result<(), HostMemoryError> {
    let ptr = u64::from(ptr);
    let size = memory_size as u64;
    if ptr > size || bytes as u64 > size - ptr {
        return Err(POINTER_OUTSIDE);
    }
    Ok(())
}

/// The caller's linear memory during a host call. Every access is checked;
/// nothing here can read or write outside it.
pub struct GuestMemory<'a> {
    data: &'a mut [u8],
    memory16: bool,
}

impl<'a> GuestMemory<'a> {
    pub fn size(&self) -> usize {
        self.data.len()
    }

    pub fn slice(&self, span: Span) -> Result<&[u8], HostMemoryError> {
        check_span(span, self.data.len(), self.memory16)?;
        if span.len == 0 {
            return Ok(&[]);
        }
        Ok(&self.data[span.ptr as usize..span.ptr as usize + span.len as usize])
    }

    pub fn slice_mut(&mut self, span: Span) -> Result<&mut [u8], HostMemoryError> {
        check_span(span, self.data.len(), self.memory16)?;
        if span.len == 0 {
            return Ok(&mut []);
        }
        Ok(&mut self.data[span.ptr as usize..span.ptr as usize + span.len as usize])
    }

    /// Copies as much of `bytes` as fits into `dest`; returns how much.
    pub fn copy_to(&mut self, dest: Span, bytes: &[u8]) -> Result<usize, HostMemoryError> {
        let dest = self.slice_mut(dest)?;
        let n = dest.len().min(bytes.len());
        dest[..n].copy_from_slice(&bytes[..n]);
        Ok(n)
    }

    pub fn read_u64(&self, at: Ptr<u64>) -> Result<u64, HostMemoryError> {
        check_pointer(at.ptr, 8, self.data.len())?;
        let at = at.ptr as usize;
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&self.data[at..at + 8]);
        Ok(u64::from_le_bytes(bytes))
    }

    pub fn write_u64(&mut self, at: Ptr<u64>, value: u64) -> Result<(), HostMemoryError> {
        check_pointer(at.ptr, 8, self.data.len())?;
        let at = at.ptr as usize;
        self.data[at..at + 8].copy_from_slice(&value.to_le_bytes());
        Ok(())
    }
}

/// What a host function is handed: the store of the instance that called it
/// (the shim's `PzwtContext` during a host call, and the wrapper's
/// `store_state::active`).
pub struct HostContext<'a, T: 'static> {
    caller: Caller<'a, StoreData<T>>,
    /// The caller's memory and whether it is a memory16 one, once looked up.
    memory: Option<(Option<Memory>, bool)>,
}

impl<'a, T: 'static> HostContext<'a, T> {
    pub fn host(&self) -> &T {
        &self.caller.data().host
    }

    /// Takes `gas` from what the call into wasm that led here has left.
    /// `false`: it has less, and now has none. In an engine that counts
    /// no gas ([`EngineOptions::metered`] not set) nothing is taken and
    /// the answer is `true`.
    pub fn charge_gas(&mut self, gas: u64) -> bool {
        match self.caller.get_fuel() {
            Ok(left) if left >= gas => {
                self.set_fuel(left - gas);
                true
            }
            Ok(_) => {
                self.set_fuel(0);
                false
            }
            Err(_) => true,
        }
    }

    /// The gas the call into wasm that led here has left; `None` in an
    /// engine that counts none.
    pub fn fuel(&self) -> Option<u64> {
        self.caller.get_fuel().ok()
    }

    /// What the call into wasm that led here has left from now on: a host
    /// function that ran other code on this gas hands back what that code
    /// left. Nothing in an engine that counts none.
    pub fn set_fuel(&mut self, fuel: u64) {
        let _ = self.caller.set_fuel(fuel);
        self.caller.data_mut().limits.gas_is(fuel);
    }

    /// [`Instance::grows`] of the instance that called.
    pub fn grows(&self) -> Grows {
        self.caller
            .data()
            .limits
            .gate
            .as_ref()
            .map(|gate| gate.grows)
            .unwrap_or_default()
    }

    /// [`Instance::grown_paid`] of the instance that called, with what it
    /// depends on: the host sets the gas ([`set_fuel`](Self::set_fuel) or
    /// [`charge_gas`](Self::charge_gas)) after the draw, before the
    /// instance runs on.
    pub fn grown_paid(&mut self) {
        if let Some(gate) = &mut self.caller.data_mut().limits.gate {
            gate.paid();
        }
    }

    pub fn host_mut(&mut self) -> &mut T {
        &mut self.caller.data_mut().host
    }

    // The caller's memory 0, exported or not: during the module's start
    // function too, when the store has no memory cached yet.
    fn resolve_memory(&mut self) -> (Option<Memory>, bool) {
        if let Some(memory) = self.memory {
            return memory;
        }
        // The profile is the caller's own, never the engine's override or
        // that of a memory the store cached earlier.
        let memory = match self.caller.psizam_memory0() {
            Some((memory, memory16)) => (Some(memory), memory16),
            None => (self.caller.data().memory, false),
        };
        self.memory = Some(memory);
        memory
    }

    /// The size of the caller's linear memory in bytes (zero if it has
    /// none), and whether the module declared psizam's memory16 profile.
    pub fn memory_shape(&mut self) -> (usize, bool) {
        match self.resolve_memory() {
            (Some(memory), memory16) => (memory.data_size(&self.caller), memory16),
            (None, _) => (0, false),
        }
    }

    /// The size of the caller's linear memory in bytes; zero if it has none.
    pub fn memory_size(&mut self) -> usize {
        self.memory_shape().0
    }

    /// The caller's linear memory.
    pub fn memory(&mut self) -> GuestMemory<'_> {
        self.memory_and_host().0
    }

    /// The caller's linear memory and the host object, at once: most host
    /// functions copy between the two.
    pub fn memory_and_host(&mut self) -> (GuestMemory<'_>, &mut T) {
        match self.resolve_memory() {
            (Some(memory), memory16) => {
                let (data, store) = memory.data_and_store_mut(&mut self.caller);
                (GuestMemory { data, memory16 }, &mut store.host)
            }
            (None, _) => (
                GuestMemory {
                    data: &mut [],
                    memory16: false,
                },
                &mut self.caller.data_mut().host,
            ),
        }
    }

    /// Stack bytes that remained when wasm called this host function.
    pub fn stack_remaining(&mut self) -> u32 {
        // The budget is set from a u32 and only ever decreases.
        self.caller.as_context_mut().psizam_stack_remaining() as u32
    }

    /// Sets what a re-entrant call starts with.
    pub fn set_stack_remaining(&mut self, bytes: u32) {
        self.caller
            .as_context_mut()
            .psizam_set_stack_remaining(u64::from(bytes));
    }

    /// `ExecutionContextImpl::run` for a service that is re-entered while
    /// one of its calls is suspended in this host function: `f` runs with
    /// `stack` bytes available, and the suspended call's remaining stack is
    /// restored when `f` finishes, however it finishes.
    pub fn run<R>(&mut self, stack: u32, f: impl FnOnce(&mut HostContext<'a, T>) -> R) -> R {
        let previous = self.stack_remaining();
        self.set_stack_remaining(stack);
        let result = f(self);
        self.set_stack_remaining(previous);
        result
    }

    /// Re-enters the calling instance through an entry point.
    pub fn enter(&mut self, entry: EntryPoint, args: &[u64]) -> Result<(), CallError> {
        enter_in(self.caller.as_context_mut(), entry, args).map(|_| ())
    }

    /// Whether the calling instance's module exports the entry point.
    pub fn has_entry(&self, entry: EntryPoint) -> bool {
        self.caller.data().entries[entry as usize].is_some()
    }

    /// Calls the calling instance's `psibase_alloc(size)` on the stack
    /// budget that is set now: for the arguments of an entry into the
    /// instance, whose one charge covers it.
    pub fn alloc_on_this_stack(&mut self, size: u32) -> Result<u32, CallError> {
        let outcome = enter_in(
            self.caller.as_context_mut(),
            EntryPoint::Alloc,
            &[u64::from(size)],
        );
        self.memory = None;
        outcome
    }

    /// Calls the calling instance's `psibase_alloc(size)` from inside a
    /// host call, for the bytes that call is about to write: the export
    /// runs with what the caller has left of its stack less
    /// [`STACK_USAGE_FOR_CALL`](crate::engine::STACK_USAGE_FOR_CALL),
    /// which is restored when it returns. `Ok(None)`: less than that is
    /// left. The pointer is the instance's word: the caller checks the
    /// range against the memory, which it must look up again
    /// ([`forget_memory`](Self::forget_memory) is done here).
    pub fn alloc(&mut self, size: u32) -> Result<Option<u32>, CallError> {
        let remaining = self.stack_remaining();
        let Some(stack) = remaining.checked_sub(crate::engine::STACK_USAGE_FOR_CALL) else {
            return Ok(None);
        };
        self.set_stack_remaining(stack);
        let outcome = enter_in(
            self.caller.as_context_mut(),
            EntryPoint::Alloc,
            &[u64::from(size)],
        );
        self.set_stack_remaining(remaining);
        // The export may have grown the memory
        self.memory = None;
        outcome.map(Some)
    }

    /// Re-enters the calling instance through a `() -> ()` export, by a
    /// name the caller gives (the feature `testing`).
    #[cfg(any(test, feature = "testing"))]
    pub fn call_void(&mut self, name: &str) -> Result<(), CallError> {
        call_void_in(self.caller.as_context_mut(), name)
    }

    /// Re-enters the calling instance through any export, by a name the
    /// caller gives (the feature `testing`).
    #[cfg(any(test, feature = "testing"))]
    pub fn call_dynamic(&mut self, name: &str, args: &[Value]) -> Result<Vec<Value>, CallError> {
        call_dynamic_in(self.caller.as_context_mut(), name, args)
    }

    /// The wasm frames of this instance now on the stack, innermost first;
    /// empty without service debugging.
    pub fn backtrace(&self) -> Vec<Frame> {
        frames_of(Some(&WasmBacktrace::capture(&self.caller)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasmtime::ResourceLimiter;

    const PAGE: usize = 65536;

    /// THE ENGINE'S ENTRY POINTS ARE ADMISSION'S, WITH THE SAME TYPES. An
    /// entry point's type is written twice: here ([`EntryPoint::params`],
    /// what the engine enters a module with) and in admission's table
    /// (what a module's export of that name is held to, and what the
    /// least stack of an entry is derived from:
    /// `admission::least_stack_of_entry`). Admission's is the definition;
    /// this holds the engine's to it, name by name, so that the stack an
    /// entry is said to cost is that of the function the engine enters.
    #[test]
    fn the_engines_entry_points_are_admissions() {
        const I32: u8 = 0x7f;
        const I64: u8 = 0x7e;
        for entry in EntryPoint::ALL {
            let name = entry.name();
            let (params, results) =
                crate::admission::entry_type(name).unwrap_or_else(|| panic!("{name}"));
            let own: Vec<u8> = entry
                .params()
                .iter()
                .map(|wide| if *wide { I64 } else { I32 })
                .collect();
            assert_eq!(params, own, "{name}");
            let returns: &[u8] = if entry.returns() { &[I32] } else { &[] };
            assert_eq!(results, returns, "{name}");
            assert!(
                crate::admission::least_stack_of_entry(name).is_some(),
                "{name}"
            );
        }
    }

    /// EVERY ENTRY POINT IS IN THE LIST AT ITS OWN NUMBER.
    /// [`EntryPoint::ALL`] is a list written by hand. What the engine
    /// keeps of a module for each entry point is filled by going over
    /// that list and read by the entry's number (`Entries`), and the
    /// type an export is held to is the one of the list's entry: with
    /// the list out of step with the numbers, the engine would enter one
    /// export where another was meant, with the other's type. The node
    /// goes over the same list for the least stack of each entry.
    #[test]
    fn every_entry_point_is_in_the_list_at_its_own_number() {
        assert_eq!(EntryPoint::ALL.len(), ENTRY_COUNT);
        for (index, entry) in EntryPoint::ALL.into_iter().enumerate() {
            assert_eq!(entry as usize, index, "{}", entry.name());
        }
    }

    /// A GRANT THE HOST THEN DOES NOT MAP IS NOT OWED
    /// (doc/consensus/claims-build.md, 4.1, "Memory", "At the grow
    /// itself"). The gate takes the price of a grow when it grants it,
    /// before the engine maps anything; a host that cannot map the pages
    /// leaves the memory as it was, and the run has not grown. The gate is
    /// asked here as the engine asks it (no test can make a host fail to
    /// map memory that the limits allow): a page costs 10, and the run has
    /// 25.
    #[test]
    fn a_grant_the_host_did_not_map_is_not_owed() {
        let mut limits = Limits {
            store: StoreLimitsBuilder::new().build(),
            gate: Some(GrowGate {
                page_gas: 10,
                gas: 25,
                ..GrowGate::default()
            }),
        };
        let gate = |limits: &Limits| {
            let gate = limits.gate.as_ref().unwrap();
            (gate.left(), gate.unpaid, gate.grows)
        };
        let asked = |asked: u64, granted: u64, refused: bool| Grows {
            asked,
            granted,
            refused,
        };
        // From one page to three: granted, and 20 of the 25 are taken
        assert!(limits.memory_growing(PAGE, 3 * PAGE, None).unwrap());
        assert_eq!(gate(&limits), (5, 20, asked(1, 2, false)));
        // The host cannot map them. The engine says so and answers -1;
        // the memory is the one page it was.
        limits
            .memory_grow_failed(wasmtime::Error::new(GrowOverGas))
            .unwrap();
        // THE SAME GROW AGAIN, WITHIN THE SAME GAS: granted. The gate is
        // told the memory still has one page, so the pages it granted
        // before are not there and their price is the run's again.
        assert!(limits.memory_growing(PAGE, 3 * PAGE, None).unwrap());
        assert_eq!(gate(&limits), (5, 20, asked(2, 2, false)));
        // A GRANT THAT WAS MAPPED STAYS OWED, whatever the engine reports
        // afterwards: the memory has the three pages, and a fourth is more
        // than the 5 that are left.
        limits
            .memory_grow_failed(wasmtime::Error::new(GrowOverGas))
            .unwrap();
        assert!(limits.memory_growing(3 * PAGE, 4 * PAGE, None).is_err());
        assert_eq!(gate(&limits), (5, 20, asked(3, 2, true)));
    }

    /// A gate where a page costs 10, of a run that has 25, after a grow by
    /// two pages that was granted and that the host then did not map.
    fn granted_and_not_mapped() -> Limits {
        let mut limits = Limits {
            store: StoreLimitsBuilder::new().build(),
            gate: Some(GrowGate {
                page_gas: 10,
                gas: 25,
                ..GrowGate::default()
            }),
        };
        assert!(limits.memory_growing(PAGE, 3 * PAGE, None).unwrap());
        limits
            .memory_grow_failed(wasmtime::Error::new(GrowOverGas))
            .unwrap();
        limits
    }

    /// What a gate has left, what is unpaid, and what it was asked.
    fn state(limits: &Limits) -> (u64, u64, Grows) {
        let gate = limits.gate.as_ref().unwrap();
        (gate.left(), gate.unpaid, gate.grows)
    }

    /// THE BOUND OF A GATE IS NEVER OVER WHAT THE RUN HAD WHEN ITS HOST LAST
    /// SET ITS GAS, less what is granted and not drawn
    /// (doc/consensus/claims-build.md, 4.1, "At the grow itself"), also
    /// where the host sets the gas between a grant it did not map and the
    /// next grow. The run burned operators and called the node, whose draw
    /// for grown pages found none and cleared nothing, and which left the
    /// run 8. One page costs 10: the run cannot pay it, and ends there.
    /// What the grant took is not owed, and it is not handed to the run on
    /// top of the 8 either. And where the node left the run 12, the page
    /// is granted and leaves 2: the price that is not owed is not held
    /// against the run, which would end a run that can pay.
    #[test]
    fn a_price_given_back_does_not_lift_the_bound_over_the_gas_last_set() {
        let mut limits = granted_and_not_mapped();
        limits.gas_is(8);
        assert!(limits.memory_growing(PAGE, 2 * PAGE, None).is_err());
        assert_eq!(
            state(&limits),
            (
                8,
                0,
                Grows {
                    asked: 2,
                    granted: 0,
                    refused: true
                }
            )
        );
        let mut limits = granted_and_not_mapped();
        limits.gas_is(12);
        assert!(limits.memory_growing(PAGE, 2 * PAGE, None).unwrap());
        assert_eq!(
            state(&limits),
            (
                2,
                10,
                Grows {
                    asked: 2,
                    granted: 1,
                    refused: false
                }
            )
        );
    }

    /// AFTER THE HOST'S DRAW, A PRICE THAT WAS NOT MAPPED IS NOT HELD
    /// AGAINST THE RUN. The host draws between a grant it did not map and
    /// the next grow: it drew for the pages the memory has, which are no
    /// more than before, and sets the gas to the 25 the run has. The same
    /// grow is granted and leaves 5: this is what the bound pins, and a
    /// draw that left the price counted as unpaid would end the run here.
    ///
    /// That nothing goes back TWICE is not this test's: after a draw
    /// nothing is unpaid, and what goes back is taken from what is unpaid
    /// and no further (`GrowGate::paid` with the subtraction of
    /// `GrowGate::not_mapped`), so the bound is the same whether or not the
    /// draw forgets the grant. That it forgets it shows only in `granted`,
    /// which this test also pins: 4, the two pages that were not mapped
    /// stay counted for good (2 if the draw kept the grant).
    #[test]
    fn after_the_hosts_draw_a_price_not_mapped_is_not_held_against_the_run() {
        let mut limits = granted_and_not_mapped();
        limits.gate.as_mut().unwrap().paid();
        limits.gas_is(25);
        assert!(limits.memory_growing(PAGE, 3 * PAGE, None).unwrap());
        assert_eq!(
            state(&limits),
            (
                5,
                20,
                Grows {
                    asked: 2,
                    granted: 4,
                    refused: false
                }
            )
        );
    }

    /// ONLY THE PRICE OF THE GRANT THAT WAS NOT MAPPED GOES BACK: what is
    /// unpaid of the grants before it, which were mapped, stays owed. A
    /// page costs 10 and the run has 35. A grow by one page is granted and
    /// mapped; a grow by two more is granted, and the host does not map
    /// it: the memory stays at two pages. Of the 30 that were taken, 20 go
    /// back and 10 stay: a grow by one page is granted and leaves 15, and a
    /// grow by three, which costs 30 of the 25, ends the run.
    #[test]
    fn only_the_price_of_the_grant_not_mapped_goes_back() {
        let one_mapped_and_two_not = || {
            let mut limits = Limits {
                store: StoreLimitsBuilder::new().build(),
                gate: Some(GrowGate {
                    page_gas: 10,
                    gas: 35,
                    ..GrowGate::default()
                }),
            };
            assert!(limits.memory_growing(PAGE, 2 * PAGE, None).unwrap());
            assert!(limits.memory_growing(2 * PAGE, 4 * PAGE, None).unwrap());
            assert_eq!(
                state(&limits),
                (
                    5,
                    30,
                    Grows {
                        asked: 2,
                        granted: 3,
                        refused: false
                    }
                )
            );
            limits
        };
        let mut limits = one_mapped_and_two_not();
        assert!(limits.memory_growing(2 * PAGE, 3 * PAGE, None).unwrap());
        assert_eq!(
            state(&limits),
            (
                15,
                20,
                Grows {
                    asked: 3,
                    granted: 2,
                    refused: false
                }
            )
        );
        let mut limits = one_mapped_and_two_not();
        assert!(limits.memory_growing(2 * PAGE, 5 * PAGE, None).is_err());
        assert_eq!(
            state(&limits),
            (
                25,
                10,
                Grows {
                    asked: 3,
                    granted: 1,
                    refused: true
                }
            )
        );
    }
}
