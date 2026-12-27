//! The node's engines, its compiled modules, and the artifacts it keeps
//! between runs.
//!
//! A port of `Runtimes` and `WasmCacheImpl`
//! (`ExecutionContextWasmtime.cpp:98-506`), `vm::RefusedCode`
//! (`VmEngine.hpp:36`) and the record format of `NativeAotCache`
//! (`NativeAotCache.hpp:102`). None of this is consensus: which engine an
//! instance comes from, what is cached and for how long are this node's
//! tuning. What is consensus is that code is admitted
//! (`psizam::admission`) under the chain's limits before it is compiled, and
//! compiled with the costs admission computed. `ModuleCache::obtain` is the
//! only place that compiles.
//!
//! Not ported here, because it is chain policy and belongs to
//! `psinode-native` (`VmEngine.cpp`'s `WasmCache`): when code is compiled
//! (speculative runs, producer deferral, compile threads, abandon, retry
//! memory).

use crate::admission::{
    admit_for_a_claim, admit_with, admits_tail_calls, FloatProfile, Refusal, Scope, VmOptions,
};
use crate::engine::config::{
    build_identity, Costs, EngineHandle, EngineOptions, DEFAULT_POOL_INSTANCES,
};
use crate::engine::error::CallError;
use crate::engine::host::Import;
use crate::engine::runtime::{
    CompileCancel, CompileError, Instance, InstanceLimits, Module, Runtime,
};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

fn profile_index(profile: FloatProfile) -> usize {
    match profile {
        FloatProfile::Strict => 0,
        FloatProfile::Performance => 1,
    }
}

/// The code versions that have engines: the positions of `Runtimes`' arrays.
const VERSIONS: [u8; 3] = [0, 1, 2];

/// The engines of one debugging mode (`Runtimes`): for each code version
/// one with an instance pool and one without, importing the same host
/// functions. The two of a version run the same compiled code; an instance
/// the pool cannot provide is created on the engine without one.
///
/// A version is a float profile (strict for 0, performance for 1 and 2)
/// and, for version 2, the tail-call proposal. wasmtime takes both for an
/// engine and not for a module, which is why version 2 has engines of its
/// own and the engines of versions 0 and 1 are configured as they were.
pub struct Runtimes<T: 'static> {
    /// By code version.
    pooled: [Runtime<T>; 3],
    unpooled: [Runtime<T>; 3],
    debug: bool,
}

impl<T: 'static> Runtimes<T> {
    /// `pool_instances` is `pooledInstances()`: 256 unless the node is told
    /// otherwise; zero turns the pool off.
    pub fn new(
        debug: bool,
        pool_instances: u32,
        imports: &[Import<T>],
    ) -> Result<Runtimes<T>, String> {
        Runtimes::make(debug, pool_instances, None, imports)
    }

    /// Engines whose code counts fuel ([`EngineOptions::fuel`]), by the
    /// engine's own table: the gas of the index threads.
    pub fn metered(
        debug: bool,
        pool_instances: u32,
        imports: &[Import<T>],
    ) -> Result<Runtimes<T>, String> {
        Runtimes::make(debug, pool_instances, Some(Costs::Engine), imports)
    }

    /// Engines whose code counts fuel, one for every operator
    /// ([`Costs::EveryOperator`]): the gas of a claim's run.
    pub fn metered_every_operator(
        debug: bool,
        pool_instances: u32,
        imports: &[Import<T>],
    ) -> Result<Runtimes<T>, String> {
        Runtimes::make(debug, pool_instances, Some(Costs::EveryOperator), imports)
    }

    /// `costs`: what the code counts, `None` for engines that count nothing.
    fn make(
        debug: bool,
        pool_instances: u32,
        costs: Option<Costs>,
        imports: &[Import<T>],
    ) -> Result<Runtimes<T>, String> {
        // What a code version asks of its engines: `pool` is the number of
        // pool slots, none for the engine without a pool.
        let options = |vm_version: u8, pool: Option<u32>| -> Result<EngineOptions, String> {
            let profile = FloatProfile::of_vm_version(vm_version)
                .ok_or_else(|| "vmVersion is not supported".to_string())?;
            let mut options = match pool {
                Some(slots) => EngineOptions::pooled(profile, debug, slots),
                None => EngineOptions::unpooled(profile, debug),
            };
            if admits_tail_calls(vm_version) {
                options = options.with_tail_calls();
            }
            Ok(match costs {
                None => options,
                Some(Costs::Engine) => options.metered(),
                Some(Costs::EveryOperator) => options.metered_every_operator(),
            })
        };
        let pooled = |vm_version: u8| {
            // The pool reserves address space for every slot up front. Where
            // the system refuses that, instances are created one at a time
            // (`pooledRuntime`).
            match EngineHandle::new(options(vm_version, Some(pool_instances))?) {
                Ok(handle) => Runtime::with_engine(handle, imports),
                Err(_) => Runtime::new(options(vm_version, None)?, imports),
            }
        };
        let unpooled = |vm_version: u8| Runtime::new(options(vm_version, None)?, imports);
        let [strict, performance, tail_calls] = VERSIONS;
        Ok(Runtimes {
            pooled: [pooled(strict)?, pooled(performance)?, pooled(tail_calls)?],
            unpooled: [
                unpooled(strict)?,
                unpooled(performance)?,
                unpooled(tail_calls)?,
            ],
            debug,
        })
    }

    /// With the default pool.
    pub fn with_defaults(debug: bool, imports: &[Import<T>]) -> Result<Runtimes<T>, String> {
        Runtimes::new(debug, DEFAULT_POOL_INSTANCES, imports)
    }

    /// The engine with a pool that runs code of this version; none for a
    /// version this node does not know.
    pub fn pooled(&self, vm_version: u8) -> Option<&Runtime<T>> {
        self.pooled.get(usize::from(vm_version))
    }

    /// The same, without a pool.
    pub fn unpooled(&self, vm_version: u8) -> Option<&Runtime<T>> {
        self.unpooled.get(usize::from(vm_version))
    }

    pub fn debug(&self) -> bool {
        self.debug
    }

    /// One tick of every engine: each running store looks at its interrupt
    /// flag once (see where the store's epoch callback is set). For a flag
    /// that several instances share (`Instance::set_interrupt_flag`).
    pub fn tick(&self) {
        for runtime in self.pooled.iter().chain(self.unpooled.iter()) {
            runtime.engine().engine.increment_epoch();
        }
    }
}

/// What a compiled module is cached under (`WasmCacheImpl::Key`): code under
/// different limits or versions compiles differently from the same bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodeKey {
    pub code_hash: [u8; 32],
    /// Every member of `VMOptions`, in the order of the C++ struct.
    options: Vec<u32>,
    pub vm_version: u8,
}

impl CodeKey {
    pub fn new(code_hash: [u8; 32], options: &VmOptions, vm_version: u8) -> CodeKey {
        CodeKey {
            code_hash,
            options: VmOptions::MEMBERS
                .iter()
                .map(|m| (m.get)(options))
                .collect(),
            vm_version,
        }
    }
}

/// A compiled module and the engine it belongs to (`WasmCacheImpl::Compiled`).
#[derive(Clone)]
pub struct Compiled {
    pub module: Module,
    /// The module belongs to the engine without an instance pool, because
    /// it does not fit a pool slot at all. The pool's slot size is this
    /// node's tuning and never decides whether a service can run
    /// (gofractally/psibase#2272).
    pub poolless: bool,
}

/// Why [`ModuleCache::obtain`] produced no module.
#[derive(Debug)]
pub enum ObtainError<E> {
    /// The code version is none this node knows.
    UnsupportedVersion,
    /// The caller could not supply the code.
    Code(E),
    /// Admission refuses the code under these limits.
    Refused(Refusal),
    /// The compiler refuses what admission admitted, or the compile was
    /// cancelled.
    Compile(CompileError),
}

impl<E: std::fmt::Display> std::fmt::Display for ObtainError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ObtainError::UnsupportedVersion => f.write_str("vmVersion is not supported"),
            ObtainError::Code(e) => e.fmt(f),
            ObtainError::Refused(e) => e.fmt(f),
            ObtainError::Compile(e) => e.fmt(f),
        }
    }
}

/// `WasmCacheStats`, the part this cache counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub compiled: u64,
    pub loaded: u64,
    pub discarded: u64,
    pub compiled_poolless: u64,
    pub loaded_poolless: u64,
}

struct Entry {
    key: CodeKey,
    module: Module,
    poolless: bool,
    /// The module loaded into the engine without an instance pool, once an
    /// instance of it could not be taken from the pool.
    unpooled: Option<Module>,
}

#[derive(Default)]
struct Inner {
    /// Most recently used last.
    entries: VecDeque<Entry>,
    /// `vm::RefusedCode`: bounded, oldest first out.
    refused: VecDeque<CodeKey>,
}

const MAX_REFUSED: usize = 1024;

impl Inner {
    fn position(&self, key: &CodeKey) -> Option<usize> {
        self.entries.iter().position(|e| &e.key == key)
    }

    fn record_refused(&mut self, key: &CodeKey) {
        if self.refused.contains(key) {
            return;
        }
        self.refused.push_back(key.clone());
        if self.refused.len() > MAX_REFUSED {
            self.refused.pop_front();
        }
    }
}

/// Compiled modules, most recently used last, at most `capacity` of them
/// (the node uses 128, `programs/psinode/main.cpp:1619`). A module is
/// shared: entries are copied out, not checked out.
///
/// One thread's (plan T32): its map is behind a `RefCell`, not a mutex
/// (it was one, taken once per instantiation: 7.7 times per HTTP request).
/// What threads share of compiled modules is the modules themselves
/// (`psinode-native`'s `vm_engine::loaded`).
pub struct ModuleCache<'r, T: 'static> {
    runtimes: &'r Runtimes<T>,
    capacity: usize,
    inner: std::cell::RefCell<Inner>,
    artifacts: Option<ArtifactCache>,
    compiled: AtomicU64,
    loaded: AtomicU64,
    compiled_poolless: AtomicU64,
    loaded_poolless: AtomicU64,
}

impl<'r, T: 'static> ModuleCache<'r, T> {
    pub fn new(
        runtimes: &'r Runtimes<T>,
        capacity: usize,
        artifacts: Option<ArtifactCache>,
    ) -> ModuleCache<'r, T> {
        ModuleCache {
            runtimes,
            capacity,
            inner: std::cell::RefCell::new(Inner::default()),
            artifacts,
            compiled: AtomicU64::new(0),
            loaded: AtomicU64::new(0),
            compiled_poolless: AtomicU64::new(0),
            loaded_poolless: AtomicU64::new(0),
        }
    }

    pub fn runtimes(&self) -> &'r Runtimes<T> {
        self.runtimes
    }

    fn lock(&self) -> std::cell::RefMut<'_, Inner> {
        self.inner.borrow_mut()
    }

    /// The cached module, which becomes the most recently used.
    pub fn get(&self, key: &CodeKey) -> Option<Compiled> {
        let mut inner = self.lock();
        let at = inner.position(key)?;
        let entry = inner.entries.remove(at)?;
        let compiled = Compiled {
            module: entry.module.clone(),
            poolless: entry.poolless,
        };
        inner.entries.push_back(entry);
        Some(compiled)
    }

    pub fn contains(&self, key: &CodeKey) -> bool {
        self.lock().position(key).is_some()
    }

    /// Whether a compile of this code has ended without a module, and none
    /// has been made since (`vm::Cache::refused`).
    pub fn refused(&self, key: &CodeKey) -> bool {
        self.lock().refused.contains(key)
    }

    pub fn record_refused(&self, key: &CodeKey) {
        self.lock().record_refused(key);
    }

    pub fn add(&self, key: &CodeKey, compiled: &Compiled) {
        let mut inner = self.lock();
        inner.refused.retain(|k| k != key);
        if inner.position(key).is_some() {
            return;
        }
        inner.entries.push_back(Entry {
            key: key.clone(),
            module: compiled.module.clone(),
            poolless: compiled.poolless,
            unpooled: None,
        });
        while inner.entries.len() > self.capacity {
            inner.entries.pop_front();
        }
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            compiled: self.compiled.load(Ordering::Relaxed),
            loaded: self.loaded.load(Ordering::Relaxed),
            discarded: self.artifacts.as_ref().map_or(0, |a| a.discarded()),
            compiled_poolless: self.compiled_poolless.load(Ordering::Relaxed),
            loaded_poolless: self.loaded_poolless.load(Ordering::Relaxed),
        }
    }

    /// The module for code that is not in memory: from the artifact store,
    /// or admitted and compiled now and stored (`WasmCacheImpl::obtain`).
    /// `code` is called, for the wasm, only if it has to be compiled.
    /// `scope` is the admission rule: the C++ node uses `Scope::Local` here
    /// (`admitNativeWasm(..., true)`), because chain code reached this point
    /// through the chain's own rule when it was stored and what this must
    /// also let through is the code of node-local services.
    ///
    /// Called on the thread that needs the module, with no lock held: two
    /// threads that need the same new module both compile it. Does not add
    /// the module to the cache; the caller does ([`ModuleCache::add`]), as
    /// in the C++.
    pub fn obtain<E>(
        &self,
        key: &CodeKey,
        options: &VmOptions,
        scope: Scope,
        code: impl FnOnce() -> Result<Vec<u8>, E>,
        cancel: Option<&CompileCancel>,
    ) -> Result<Compiled, ObtainError<E>> {
        let (Some(pooled), Some(unpooled)) = (
            self.runtimes.pooled(key.vm_version),
            self.runtimes.unpooled(key.vm_version),
        ) else {
            return Err(ObtainError::UnsupportedVersion);
        };
        let (pooled, unpooled) = (pooled.engine(), unpooled.engine());
        let artifact_key = artifact_key(key, pooled.options());
        if let Some(artifacts) = &self.artifacts {
            if let Some(stored) = artifacts.load(&artifact_key) {
                // An artifact stored under this key was admitted and
                // compiled from this exact service under these exact limits
                // by this build, and the store returns it only if it is
                // what was stored.
                // SAFETY: `ArtifactCache::load` verified the record's digest
                // and key; see its documentation for what that does and
                // does not protect against.
                let loaded = match unsafe { pooled.load(&stored) } {
                    Ok(module) => Some(Compiled {
                        module,
                        poolless: false,
                    }),
                    // SAFETY: as above.
                    Err(e) if e.exceeds_pool() => {
                        unsafe { unpooled.load(&stored) }
                            .ok()
                            .map(|module| Compiled {
                                module,
                                poolless: true,
                            })
                    }
                    // Intact, but this engine will not take it: compile again.
                    Err(_) => None,
                };
                if let Some(module) = loaded {
                    self.loaded.fetch_add(1, Ordering::Relaxed);
                    if module.poolless {
                        self.loaded_poolless.fetch_add(1, Ordering::Relaxed);
                    }
                    return Ok(module);
                }
            }
        }
        let wasm = code().map_err(ObtainError::Code)?;
        // `code` may have waited for a compile of this module on another
        // thread.
        if let Some(ready) = self.get(key) {
            return Ok(ready);
        }
        // Admission is the chain's rule, applied again: the limits may have
        // changed since the code was stored.
        //
        // THE CODE A CLAIM NAMES IS HELD TO ONE RULE MORE, HERE, BEFORE A
        // COMPILER IS GIVEN IT (`doc/consensus/claims.md`, section 7): it
        // holds no float, no vector and no atomic operator, because the
        // count of a claim's run weighs none of them. Which code that is
        // is not the caller's to say: it is whatever is compiled on the
        // engines that count a claim's gas, so no code runs counted that
        // was not held to the rule. (An artifact found above under such an
        // engine's key was stored below, by a cache of those engines: it
        // was held to the rule when it was compiled.)
        let for_a_claim = pooled.options().fuel && pooled.options().costs == Costs::EveryOperator;
        let admit = if for_a_claim {
            admit_for_a_claim
        } else {
            admit_with
        };
        let admitted =
            admit(&wasm, options, key.vm_version, scope).map_err(ObtainError::Refused)?;
        let result = match pooled.compile_metered(&wasm, &admitted.costs, cancel) {
            Ok(module) => Compiled {
                module,
                poolless: false,
            },
            Err(e) if e.exceeds_pool() => Compiled {
                module: unpooled
                    .compile_metered(&wasm, &admitted.costs, cancel)
                    .map_err(ObtainError::Compile)?,
                poolless: true,
            },
            Err(e) => return Err(ObtainError::Compile(e)),
        };
        self.compiled.fetch_add(1, Ordering::Relaxed);
        if result.poolless {
            self.compiled_poolless.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(artifacts) = &self.artifacts {
            if let Ok(artifact) = result.module.serialize() {
                artifacts.store(&artifact_key, &artifact);
            }
        }
        Ok(result)
    }

    /// The module as the engine without an instance pool holds it
    /// (`WasmCacheImpl::unpooled`).
    fn unpooled(&self, key: &CodeKey, unpooled: &Runtime<T>, module: &Module) -> Option<Module> {
        {
            let inner = self.lock();
            if let Some(module) = inner
                .position(key)
                .and_then(|at| inner.entries[at].unpooled.as_ref())
            {
                return Some(module.clone());
            }
        }
        let artifact = module.serialize().ok()?;
        // SAFETY: the bytes were produced by `serialize` on the line above,
        // by an engine of the same build and options apart from the pool.
        let loaded = unsafe { unpooled.engine().load(&artifact) }.ok()?;
        let mut inner = self.lock();
        if let Some(at) = inner.position(key) {
            if inner.entries[at].unpooled.is_none() {
                inner.entries[at].unpooled = Some(loaded.clone());
            }
        }
        Some(loaded)
    }

    /// Creates the instance of a service (`ExecutionContextImpl::init`, up
    /// to where the instance exists): from the pool, or, if the pool is full
    /// or the module does not fit a slot of it, from the engine without a
    /// pool, which creates the same instance or reports why none can be
    /// created. `host` makes the object the store holds; it is called once
    /// for each attempt.
    ///
    /// THE ENGINE WITHOUT A POOL STANDS IN FOR A FULL POOL AND FOR NOTHING
    /// ELSE (gofractally/psibase#3420). A module that fits no slot is known
    /// where it is compiled ([`Compiled::poolless`]). A pool that has no
    /// free slot says so ([`CallError::PoolFull`]). Any other reason a pool
    /// gives for making no instance of code that admission admitted is the
    /// node's own failure and is handed on as it is: the other engine is
    /// not asked, so the failure is seen and not gone round. A mapping or a
    /// change of protection that the system refuses ends the process, from
    /// a pool as from the engine without one ([`node_failure`]).
    pub fn instantiate(
        &self,
        key: &CodeKey,
        compiled: &Compiled,
        host: impl Fn() -> T,
        limits: InstanceLimits,
    ) -> Result<Instance<T>, CallError> {
        let (Some(pooled), Some(unpooled)) = (
            self.runtimes.pooled(key.vm_version),
            self.runtimes.unpooled(key.vm_version),
        ) else {
            return Err(CallError::Engine("vmVersion is not supported".into()));
        };
        if compiled.poolless {
            return node_failure(unpooled.instantiate(&compiled.module, host(), limits));
        }
        match pooled.instantiate(&compiled.module, host(), limits) {
            Err(CallError::PoolFull(message)) => {
                let Some(module) = self.unpooled(key, unpooled, &compiled.module) else {
                    return Err(CallError::PoolFull(message));
                };
                node_failure(unpooled.instantiate(&module, host(), limits))
            }
            other => node_failure(other),
        }
    }
}

/// Whether an engine's message says that the system refused it address
/// space or a change of protection (C++ `vm::isReservationFailure`). What a
/// module asks for beyond the chain's limits is refused in other words and
/// is the module's failure.
pub fn is_reservation_failure(message: &str) -> bool {
    message.contains("mmap failed") || message.contains("mprotect failed")
}

/// The engine without a pool maps a memory for each instance, and a pool
/// asks the system for a mapping or a change of protection where it puts an
/// instance into a slot. If the system
/// refuses the mapping the node has failed, not the service, and it is never
/// an outcome of what was running: every limit a node accepts into chain
/// state is one it must be able to honour
/// (`WasmConfigRow::EXECUTION_MEMORY_SLOTS`). The process ends (C++
/// `vm::memoryReservationFailed`).
///
/// WHY IT ENDED IS WRITTEN TO THE PROCESS'S OWN STANDARD ERROR, and not by
/// the print macro: under the test harness the macro's output is kept
/// with the test's and shown when the test ends, and here no test ends,
/// the process does. A program of tests that came to the end of its
/// address space then ended with no word of why.
fn node_failure<I>(outcome: Result<I, CallError>) -> Result<I, CallError> {
    if let Err(CallError::Instantiation(message)) = &outcome {
        if is_reservation_failure(message) {
            use std::io::Write;
            let mut stderr = std::io::stderr().lock();
            // (nothing can be done about a failure to write it)
            let _ = writeln!(
                stderr,
                "psibase: out of address space for a service's memory ({message}). Every limit \
                 this node accepts into chain state is one it must be able to honour, so this \
                 is the node's failure and not an outcome of what it was running: the process \
                 ends. Check the address space limit (ulimit -v) and the number of memory \
                 mappings the system allows."
            );
            let _ = stderr.flush();
            std::process::abort();
        }
    }
    outcome
}

/// The key of a stored artifact: everything that determines the compiled
/// code (`WasmCacheImpl::artifactKey`): the service, the chain limits it was
/// admitted and metered under, the engine's proposal set and float profile,
/// the debugging options, and the build. The digest starts from a tag of
/// this implementation, and the build identity names it too: an artifact of
/// the C++ node is never found under a key of this one.
///
/// A claim engine's key ([`Costs::EveryOperator`]) holds a digest of the cost
/// table itself: code compiled under another table counts otherwise, and is
/// not found under this one's key.
pub fn artifact_key(key: &CodeKey, options: &EngineOptions) -> [u8; 32] {
    // (the table in use is the same for the life of the program)
    static IN_USE: OnceLock<[u8; 32]> = OnceLock::new();
    let table =
        IN_USE.get_or_init(|| cost_table_digest(&crate::engine::config::every_operator_cost()));
    artifact_key_with(key, options, table)
}

/// [`artifact_key`] for an engine whose cost table of a claim's run
/// ([`Costs::EveryOperator`]) is `claim_costs`.
pub fn artifact_key_under(
    key: &CodeKey,
    options: &EngineOptions,
    claim_costs: &wasmtime::OperatorCost,
) -> [u8; 32] {
    artifact_key_with(key, options, &cost_table_digest(claim_costs))
}

/// A digest of every entry of a cost table: of each operator's name with
/// its cost and of each cost by size, as the engine's type lists them.
fn cost_table_digest(table: &wasmtime::OperatorCost) -> [u8; 32] {
    Sha256::digest(format!("{table:?}").as_bytes()).into()
}

fn artifact_key_with(key: &CodeKey, options: &EngineOptions, claim_costs: &[u8; 32]) -> [u8; 32] {
    let mut hash = Sha256::new();
    let mut field = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    field(b"psinode-rs-wasmtime-artifact-v1");
    field(&key.code_hash);
    for option in &key.options {
        field(&option.to_le_bytes());
    }
    field(&[key.vm_version]);
    // (FEATURE_BITS for every engine but code version 2's, which has the
    // tail-call bit as well: the keys of the others are as they were)
    field(&options.feature_bits().to_le_bytes());
    field(&[profile_index(options.profile) as u8]);
    // backtrace_details and debug_info: both follow service debugging.
    field(&[u8::from(options.debug), u8::from(options.debug)]);
    if options.fuel {
        // (only then: the keys of every other engine are as they were)
        field(b"fuel");
        if options.costs == Costs::EveryOperator {
            // (and only then: the keys of the index threads' engines too)
            field(b"cost table");
            field(claim_costs);
        }
    }
    field(build_identity().as_bytes());
    hash.finalize().into()
}

/// Where artifact records are kept (`NativeArtifactStore`). The C++ node
/// keeps them in a root of its database or in a directory
/// (`PSIBASE_NATIVE_AOT_CACHE`); the node supplies its own.
pub trait ArtifactStore: Send + Sync {
    fn read(&self, key: &[u8; 32]) -> Option<Vec<u8>>;
    fn write(&self, key: &[u8; 32], record: &[u8]);
    fn erase(&self, key: &[u8; 32]);
}

/// Compiled modules kept between runs: native code the engine executes as it
/// is, so only verified content is returned (`NativeAotCache`). A record is
///
/// ```text
/// artifact || key || SHA-256(artifact || key)
/// ```
///
/// and `load` returns the artifact only if the digest matches and the key is
/// the one asked for. Anything else is erased and counted, and the caller
/// compiles again. The digest detects damage; it is not a signature, so the
/// store must be writable only by the user the node runs as.
pub struct ArtifactCache {
    store: Box<dyn ArtifactStore>,
    discarded: AtomicU64,
}

impl ArtifactCache {
    /// `NativeAotCache::maxArtifactSize`.
    pub const MAX_ARTIFACT_SIZE: usize = 256 * 1024 * 1024;

    pub fn new(store: Box<dyn ArtifactStore>) -> ArtifactCache {
        ArtifactCache {
            store,
            discarded: AtomicU64::new(0),
        }
    }

    /// Records under `directory`, one file each.
    pub fn in_directory(directory: impl Into<PathBuf>) -> ArtifactCache {
        ArtifactCache::new(Box::new(DirectoryStore {
            directory: directory.into(),
            usable: std::sync::OnceLock::new(),
        }))
    }

    pub fn load(&self, key: &[u8; 32]) -> Option<Vec<u8>> {
        let mut record = self.store.read(key)?;
        let intact = record.len() >= 64 && {
            let (body, digest) = record.split_at(record.len() - 32);
            body[body.len() - 32..] == key[..] && Sha256::digest(body)[..] == digest[..]
        };
        if !intact {
            self.store.erase(key);
            self.discarded.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        record.truncate(record.len() - 64);
        Some(record)
    }

    pub fn store(&self, key: &[u8; 32], artifact: &[u8]) {
        if artifact.len() > Self::MAX_ARTIFACT_SIZE {
            return;
        }
        let mut record = Vec::with_capacity(artifact.len() + 64);
        record.extend_from_slice(artifact);
        record.extend_from_slice(key);
        let digest = Sha256::digest(&record);
        record.extend_from_slice(&digest);
        self.store.write(key, &record);
    }

    pub fn remove(&self, key: &[u8; 32]) {
        self.store.erase(key);
    }

    /// Records `load` found damaged and erased.
    pub fn discarded(&self) -> u64 {
        self.discarded.load(Ordering::Relaxed)
    }
}

/// Records are native code executed as it is, and a record's digest says
/// that it is whole, not who wrote it. So the directory is used only if it
/// is this user's and nobody else can write to it, and so is each record:
/// the rule of the C++ node (`NativeAotCache.cpp`, `privateDirectory` and
/// `privateFile`), which shares the directory and takes only mode 0700 and
/// 0600. The directory is made 0700 and records 0600; one of this user's
/// that others cannot write but that has another mode (made by an earlier
/// build) is given that mode. A directory that is refused is said once, and
/// the node compiles without a store.
struct DirectoryStore {
    directory: PathBuf,
    usable: std::sync::OnceLock<bool>,
}

/// `Some(mode)` if the file is this user's, of the kind asked for and not
/// writable by anybody else.
fn private(metadata: &std::fs::Metadata, directory: bool) -> Option<u32> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let mode = metadata.permissions().mode() & 0o7777;
    // SAFETY: geteuid has no preconditions.
    let own = metadata.uid() == unsafe { libc::geteuid() };
    let kind = match directory {
        true => metadata.file_type().is_dir(),
        false => metadata.file_type().is_file(),
    };
    (own && kind && mode & 0o022 == 0).then_some(mode)
}

fn set_mode(path: &std::path::Path, mode: u32) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).is_ok()
}

impl DirectoryStore {
    fn path(&self, key: &[u8; 32]) -> PathBuf {
        let name: String = key.iter().map(|b| format!("{b:02x}")).collect();
        self.directory.join(name)
    }

    /// Makes the directory if it is not there, and says whether it is one
    /// to use. Decided once.
    fn usable(&self) -> bool {
        *self.usable.get_or_init(|| {
            use std::os::unix::fs::DirBuilderExt;
            let made = std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&self.directory);
            // (Not through a link: what is checked is what is used.)
            let usable = match (made, std::fs::symlink_metadata(&self.directory)) {
                (Ok(()), Ok(metadata)) => match private(&metadata, true) {
                    Some(0o700) => true,
                    Some(_) => set_mode(&self.directory, 0o700),
                    None => false,
                },
                _ => false,
            };
            if !usable {
                eprintln!(
                    "warning: the compiled-module cache {} is not used: it must be a directory of this user that nobody else can write to (mode 0700). Modules are compiled at every start",
                    self.directory.display()
                );
            }
            usable
        })
    }
}

impl ArtifactStore for DirectoryStore {
    fn read(&self, key: &[u8; 32]) -> Option<Vec<u8>> {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        if !self.usable() {
            return None;
        }
        let path = self.path(key);
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)
            .ok()?;
        // The file that was opened is the one that is judged.
        match private(&file.metadata().ok()?, false) {
            Some(0o600) => {}
            Some(_) => {
                if !set_mode(&path, 0o600) {
                    return None;
                }
            }
            None => {
                let _ = std::fs::remove_file(&path);
                return None;
            }
        }
        let mut record = Vec::new();
        file.read_to_end(&mut record).ok()?;
        Some(record)
    }

    fn write(&self, key: &[u8; 32], record: &[u8]) {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if !self.usable() {
            return;
        }
        // Written beside its place and moved there, so that a reader never
        // sees part of a record. A failure only means compiling again.
        let path = self.path(key);
        let temporary = path.with_extension(format!("tmp{}", std::process::id()));
        let _ = std::fs::remove_file(&temporary);
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
            .and_then(|mut file| file.write_all(record));
        if written.is_err() || std::fs::rename(&temporary, &path).is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
    }

    fn erase(&self, key: &[u8; 32]) {
        let _ = std::fs::remove_file(self.path(key));
    }
}
