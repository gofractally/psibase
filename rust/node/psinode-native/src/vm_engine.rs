//! The seam between the node and its engine (`VmEngine.hpp`, the parts of
//! `VmEngine.cpp` that are not the producer's compile scheduling): `setCode`
//! and the node's module cache.
//!
//! **The compile policy here is "compile where the module is needed".** The
//! C++ `WasmCache` (speculative compiles with a bound, producer deferral,
//! compile threads, abandon, retry memory) decides *when* a node compiles
//! and never *whether* code runs; it belongs to block production and
//! transaction admission (plan T23) and is not ported.

use crate::db::Database;
use crate::error::{check, Error, Result};
use crate::native_functions::NativeFunctions;
use psibase as nt;
use psibase::{AccountNumber, CodeByHashRow, CodeRow};
use psizam::engine::{
    host_imports, ArtifactCache, CallError, CodeKey, Compiled, Instance, InstanceLimits,
    ModuleCache, ObtainError, Runtimes, Scope, VmOptions,
};
use std::sync::OnceLock;

/// C++ `setCode` (`VmEngine.cpp:138-166`): gives an account that has none
/// its code. Used by the genesis action only. The code's id is bound as
/// it is when a service stores code (native table 31), and the first
/// block is refused where the binding rule refuses.
pub fn set_code(
    database: &Database,
    service: AccountNumber,
    vm_type: u8,
    vm_version: u8,
    inflated_size: u32,
    code: &[u8],
) -> Result<()> {
    check(!code.is_empty(), "native setCode can't clear code")?;
    let code_hash = psibase::sha256(code);

    let account = database.kv_get::<CodeRow, _>(CodeRow::DB, &nt::code_key(service))?;
    let Some(mut account) = account else {
        return Err(Error::msg("setCode: unknown service account"));
    };
    check(
        account.codeHash == [0u8; 32],
        "native setCode can't replace code",
    )?;
    account.codeHash = code_hash;
    account.vmType = vm_type;
    account.vmVersion = vm_version;
    database.kv_put(CodeRow::DB, &account.key(), &account)?;

    crate::native_functions::bind_code(database, &code_hash)?;
    let key = nt::code_by_hash_key(&code_hash, vm_type, vm_version);
    let code_obj = match database.kv_get::<CodeByHashRow, _>(CodeByHashRow::DB, &key)? {
        Some(existing) => existing,
        None => CodeByHashRow {
            codeHash: code_hash,
            vmType: vm_type,
            vmVersion: vm_version,
            inflatedSize: inflated_size,
            code: code.to_vec(),
        },
    };
    database.kv_put(CodeByHashRow::DB, &code_obj.key(), &code_obj)?;
    Ok(())
}

/// WHAT A NODE FAILS WITH THAT CANNOT MAKE ITS ENGINES: ITS OWN FAILURE
/// ([`Error::Engine`]), with what making them said. It says nothing of
/// the code that was to run, nor of the block that asked for it: a block
/// whose check or execution ends with it is left untaken, to be tried
/// again, and is never marked invalid (`ForkDb::execute_block`), and an
/// index thread that fails so has failed as a node and not at an event
/// (`index_threads::is_node_failure`). The failure is kept for the
/// process, so every later block that needs the engines ends the same
/// way: raised as a block's own failure, as it once was, it made a node
/// refuse good blocks for a fault of its own.
///
/// One place for the three sets of engines below, and for a cache made
/// to fail so by a test (`WasmCache::new_without_claim_engines_for_test`,
/// behind the feature `test-faults`).
fn engines_unmade(why: &str) -> Error {
    Error::Engine(why.to_string())
}

/// The engines of this process (C++ `runtimes(debug)`, a function-local
/// static): six, for the three code versions (strict floats, performance
/// floats, and performance floats with tail calls), each with and without
/// an instance pool, with the node's host functions registered. Making them
/// checks the host functions against the admission table; a node whose
/// engine disagrees with the admission rule must not start.
fn runtimes() -> Result<&'static Runtimes<NativeFunctions>> {
    static RUNTIMES: OnceLock<std::result::Result<Runtimes<NativeFunctions>, String>> =
        OnceLock::new();
    RUNTIMES
        .get_or_init(|| {
            let imports = host_imports::<NativeFunctions>()?;
            Runtimes::with_defaults(false, &imports)
        })
        .as_ref()
        .map_err(|e| engines_unmade(e))
}

/// The engines of the index threads: the same, with fuel counted
/// (`index_threads.rs`). Made when the first index thread makes its cache.
/// Their pool is small: an index thread has one instance of each service
/// it has events for in the block.
fn metered_runtimes() -> Result<&'static Runtimes<NativeFunctions>> {
    static RUNTIMES: OnceLock<std::result::Result<Runtimes<NativeFunctions>, String>> =
        OnceLock::new();
    RUNTIMES
        .get_or_init(|| {
            let imports = host_imports::<NativeFunctions>()?;
            Runtimes::metered(false, 64, &imports)
        })
        .as_ref()
        .map_err(|e| engines_unmade(e))
}

/// The engines of a claim's metered run: fuel counted, one for every
/// operator (`doc/consensus/claims.md`, section 7; the engine's
/// `Costs::EveryOperator`). Made when the first cache of them is made.
/// Their code is neither of the others': a module compiled here is found
/// by no other cache.
fn claim_runtimes() -> Result<&'static Runtimes<NativeFunctions>> {
    static RUNTIMES: OnceLock<std::result::Result<Runtimes<NativeFunctions>, String>> =
        OnceLock::new();
    RUNTIMES
        .get_or_init(|| {
            let imports = host_imports::<NativeFunctions>()?;
            Runtimes::metered_every_operator(false, 64, &imports)
        })
        .as_ref()
        .map_err(|e| engines_unmade(e))
}

/// One tick of every engine of this process: every running instance looks
/// at its interrupt flag (plan T32, `budget.rs`). Nothing if no engine was
/// made yet.
pub fn tick_engines() {
    if let Ok(runtimes) = runtimes() {
        runtimes.tick();
    }
}

/// C++ `WasmCache`: compiled modules in memory (an LRU keyed by code hash,
/// VM options and code version), over the artifact store if there is one.
///
/// A handle, as in the C++ (`WasmCache` holds a `shared_ptr` to its
/// implementation): a clone is the same cache. A node has one system
/// context and never clones it; `psitest` gives every chain of a test
/// process the same cache (`state.shared_wasm_cache`).
///
/// # Threads (plan T32)
///
/// A cache is one thread's (`Rc`). So that a module is loaded once in the
/// process and not once per thread, every cache also puts what it loads
/// into [`loaded`], a map of the process, and looks there when it misses:
/// a compiled module is the engine's and is shared by reference. The map's
/// mutex is taken on a miss of the thread's own cache only, never for a
/// module the thread has used.
///
/// A thread that must not stop for the tens of milliseconds a module takes
/// to load or compile (a service thread) makes its cache with
/// [`WasmCache::deferring`]: a module that no thread has loaded yet is not
/// loaded there; the run fails with [`MODULE_ELSEWHERE`] and
/// [`WasmCache::take_deferred`] says so, and the caller gives the request
/// to a thread that may load (a query worker), after which every thread
/// finds the module in the map. That is for a run nothing of which has
/// left its thread: once something has, the run is finished where it is
/// and the thread loads what it needs ([`WasmCache::set_defer`]).
#[derive(Clone)]
pub struct WasmCache {
    cache: std::rc::Rc<ModuleCache<'static, NativeFunctions>>,
    defer: std::rc::Rc<std::cell::Cell<bool>>,
    deferred: std::rc::Rc<std::cell::Cell<bool>>,
    /// What the modules of this cache count.
    counts: Counts,
    /// The cache of the engines that count a claim's gas, for the runs of
    /// verify code that this cache's thread makes ([`WasmCache::claims`]):
    /// made when the first such run is. A cache of those engines has none:
    /// it is that cache.
    claims: std::rc::Rc<std::cell::OnceCell<WasmCache>>,
    /// Test only (the feature `test-faults`, which `psinode`'s
    /// `crash-points` turns on; a node built without it has no trace of
    /// this): the engines for claims cannot be made for this cache, and
    /// this is what making them said
    /// ([`WasmCache::new_without_claim_engines_for_test`]).
    #[cfg(feature = "test-faults")]
    claim_engines_unmade: Option<&'static str>,
}

/// How many modules a thread's cache of the claim engines keeps in memory:
/// the verify code a chain's keys name is a handful.
const CLAIM_MODULES: usize = 64;

/// What the compiled code of a cache counts as it runs: which engines the
/// cache compiles on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Counts {
    /// Nothing: every run but the two below.
    Nothing,
    /// The gas of an index thread (the engine's own cost table).
    IndexGas,
    /// The gas of a claim's run (one for every operator).
    ClaimGas,
}

/// The failure of a run on a thread that does not load modules.
pub const MODULE_ELSEWHERE: &str =
    "the service's module is not loaded yet: it is loaded on another thread";

const _: fn() = || {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Compiled>();
    send_sync::<CodeKey>();
};

/// The modules any thread of this process has loaded, of the engines that
/// count this: the code of one set of engines is not another's.
fn loaded(
    counts: Counts,
) -> std::sync::MutexGuard<'static, std::collections::HashMap<CodeKey, Compiled>> {
    static LOADED: [OnceLock<std::sync::Mutex<std::collections::HashMap<CodeKey, Compiled>>>; 3] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    LOADED[counts as usize]
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// More than any node has services in use; beyond it the map starts over.
const LOADED_MAX: usize = 4096;

impl WasmCache {
    /// `size`: the number of modules kept in memory (the C++ node uses 128).
    pub fn new(size: usize, artifacts: Option<ArtifactCache>) -> Result<WasmCache> {
        Ok(WasmCache {
            cache: std::rc::Rc::new(ModuleCache::new(runtimes()?, size, artifacts)),
            defer: Default::default(),
            deferred: Default::default(),
            counts: Counts::Nothing,
            claims: Default::default(),
            #[cfg(feature = "test-faults")]
            claim_engines_unmade: None,
        })
    }
    /// Test only (the feature `test-faults`): a cache as
    /// [`WasmCache::new`] makes it, of a node that cannot make its
    /// engines for claims. Asked for the cache of those engines
    /// ([`WasmCache::claims`]) it fails as a node does whose system gave
    /// it no room for them ([`engines_unmade`]), every time, with `why`
    /// for what making them said. The engines of a process are made once
    /// for all its caches, so a test cannot fail them for one node of
    /// several without this. A node built without the feature has no way
    /// to make a cache without its engines.
    #[cfg(feature = "test-faults")]
    pub fn new_without_claim_engines_for_test(size: usize, why: &'static str) -> Result<WasmCache> {
        let mut cache = WasmCache::new(size, None)?;
        cache.claim_engines_unmade = Some(why);
        Ok(cache)
    }
    /// The cache of an index thread: what it compiles counts fuel, and an
    /// instance stops when the fuel it was given is used up
    /// (`Instance::set_fuel`).
    pub fn metered(size: usize, artifacts: Option<ArtifactCache>) -> Result<WasmCache> {
        Ok(WasmCache {
            cache: std::rc::Rc::new(ModuleCache::new(metered_runtimes()?, size, artifacts)),
            defer: Default::default(),
            deferred: Default::default(),
            counts: Counts::IndexGas,
            claims: Default::default(),
            #[cfg(feature = "test-faults")]
            claim_engines_unmade: None,
        })
    }
    /// The cache of a claim's metered run: what it compiles counts one
    /// for every operator, and an instance stops when the gas it was
    /// given is used up. Nothing but a claim's run may use it: a run that
    /// sets no gas has none and ends at once (the engine makes an instance
    /// with none, and `ExecutionContext::run` leaves none in one that ran
    /// before).
    pub fn for_claims(size: usize, artifacts: Option<ArtifactCache>) -> Result<WasmCache> {
        Ok(WasmCache {
            cache: std::rc::Rc::new(ModuleCache::new(claim_runtimes()?, size, artifacts)),
            defer: Default::default(),
            deferred: Default::default(),
            counts: Counts::ClaimGas,
            claims: Default::default(),
            #[cfg(feature = "test-faults")]
            claim_engines_unmade: None,
        })
    }
    /// THE CACHE A RUN OF VERIFY CODE NAMED BY ITS ID IS COMPILED AND RUN
    /// ON, whichever cache its thread has (doc/consensus/claims-build.md,
    /// 4.4): the engines that count a claim's gas, on which a run has the
    /// gas it was given and no other. One rule for the check of a
    /// transaction's claim, a node's own pre-check of one and a service's
    /// question (`call` with the flag value 3): none of them runs verify
    /// code that is not counted. A cache of those engines is its own.
    ///
    /// It follows its thread's rule on loading modules (`set_defer`). It
    /// has no store of artifacts on disk: the store a node was given is
    /// the other cache's, so a node compiles verify code again after a
    /// restart.
    pub fn claims(&self) -> Result<WasmCache> {
        if self.is_for_claims() {
            return Ok(self.clone());
        }
        if let Some(cache) = self.claims.get() {
            return Ok(cache.clone());
        }
        #[cfg(feature = "test-faults")]
        if let Some(why) = self.claim_engines_unmade {
            return Err(engines_unmade(why));
        }
        let mut cache = WasmCache::for_claims(CLAIM_MODULES, None)?;
        cache.defer = self.defer.clone();
        cache.deferred = self.deferred.clone();
        Ok(self.claims.get_or_init(|| cache).clone())
    }
    /// Whether this is an index thread's cache ([`WasmCache::metered`]).
    pub fn is_metered(&self) -> bool {
        self.counts == Counts::IndexGas
    }
    /// Whether this is the cache of a claim's metered run
    /// ([`WasmCache::for_claims`]): on its engines a run has the gas it
    /// was given and no other.
    pub fn is_for_claims(&self) -> bool {
        self.counts == Counts::ClaimGas
    }
    /// A cache of a thread that does not load modules itself: see the
    /// type's documentation.
    pub fn deferring(size: usize, artifacts: Option<ArtifactCache>) -> Result<WasmCache> {
        let cache = WasmCache::new(size, artifacts)?;
        cache.defer.set(true);
        Ok(cache)
    }
    /// Whether this thread leaves a module no thread has loaded to another
    /// thread (`true`), or loads it itself. Changed by a thread that made
    /// its cache with [`WasmCache::deferring`], for the run in hand.
    pub fn set_defer(&self, defer: bool) {
        self.defer.set(defer);
    }
    /// Whether a module that is not loaded anywhere must not be loaded
    /// here. Marks the run as one for another thread.
    pub fn defers(&self) -> bool {
        let defer = self.defer.get();
        if defer {
            self.deferred.set(true);
        }
        defer
    }
    /// Whether a run since the last call met a module it did not load.
    pub fn take_deferred(&self) -> bool {
        self.deferred.replace(false)
    }
    pub fn get(&self, key: &CodeKey) -> Option<Compiled> {
        if let Some(compiled) = self.cache.get(key) {
            return Some(compiled);
        }
        // Loaded by another thread: this thread's own reference from now.
        let compiled = loaded(self.counts).get(key).cloned()?;
        self.cache.add(key, &compiled);
        Some(compiled)
    }
    pub fn add(&self, key: &CodeKey, compiled: &Compiled) {
        self.cache.add(key, compiled);
        let mut loaded = loaded(self.counts);
        if loaded.len() >= LOADED_MAX {
            loaded.clear();
        }
        loaded.insert(key.clone(), compiled.clone());
    }
    pub fn obtain<E>(
        &self,
        key: &CodeKey,
        options: &VmOptions,
        scope: Scope,
        code: impl FnOnce() -> std::result::Result<Vec<u8>, E>,
    ) -> std::result::Result<Compiled, ObtainError<E>> {
        self.cache.obtain(key, options, scope, code, None)
    }
    pub fn instantiate(
        &self,
        key: &CodeKey,
        compiled: &Compiled,
        host: impl Fn() -> NativeFunctions,
        limits: InstanceLimits,
    ) -> std::result::Result<Instance<NativeFunctions>, CallError> {
        self.cache.instantiate(key, compiled, host, limits)
    }
    pub fn stats(&self) -> psizam::engine::CacheStats {
        self.cache.stats()
    }
}
