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
use psinode_vm::{
    host_imports, ArtifactCache, CallError, CodeKey, Compiled, Instance, InstanceLimits,
    ModuleCache, ObtainError, Runtimes, Scope, VmOptions,
};
use std::sync::OnceLock;

/// C++ `setCode` (`VmEngine.cpp:138-166`): gives an account that has none
/// its code. Used by the genesis action only.
pub fn set_code(
    database: &Database,
    service: AccountNumber,
    vm_type: u8,
    vm_version: u8,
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

    let key = nt::code_by_hash_key(&code_hash, vm_type, vm_version);
    let code_obj = match database.kv_get::<CodeByHashRow, _>(CodeByHashRow::DB, &key)? {
        Some(existing) => existing,
        None => CodeByHashRow {
            codeHash: code_hash,
            vmType: vm_type,
            vmVersion: vm_version,
            code: code.to_vec(),
        },
    };
    database.kv_put(CodeByHashRow::DB, &code_obj.key(), &code_obj)?;
    Ok(())
}

/// The engines of this process (C++ `runtimes(debug)`, a function-local
/// static): four, for strict and performance floats, each with and without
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
        .map_err(|e| Error::msg(e.clone()))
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
#[derive(Clone)]
pub struct WasmCache {
    cache: std::rc::Rc<ModuleCache<'static, NativeFunctions>>,
}

impl WasmCache {
    /// `size`: the number of modules kept in memory (the C++ node uses 128).
    pub fn new(size: usize, artifacts: Option<ArtifactCache>) -> Result<WasmCache> {
        Ok(WasmCache {
            cache: std::rc::Rc::new(ModuleCache::new(runtimes()?, size, artifacts)),
        })
    }
    pub fn get(&self, key: &CodeKey) -> Option<Compiled> {
        self.cache.get(key)
    }
    pub fn add(&self, key: &CodeKey, compiled: &Compiled) {
        self.cache.add(key, compiled)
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
    pub fn stats(&self) -> psinode_vm::CacheStats {
        self.cache.stats()
    }
}
