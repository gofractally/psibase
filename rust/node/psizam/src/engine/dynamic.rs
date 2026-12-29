//! Stateless Wasm executed inside a proof. Only compiled modules cross
//! invocation boundaries. The child has a private linker, store and memory.
//! Its host has no account, database, clocks, network or service calls.

use super::{
    host_imports, CallError, CodeKey, EngineOptions, EntryPoint, FloatProfile, Host, HostContext,
    HostError, HostResult, Instance, InstanceLimits, Module, Ptr, Runtime, Span, TrapKind,
    VmOptions,
};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

pub const MAX_CODE: usize = 65_536;
pub const MAX_INPUT: usize = 65_536;
pub const MAX_OUTPUT: usize = 4096;
pub const MAX_FUEL: u64 = 400_000_000;
const MAX_PAGES: u32 = 16;
// Execution charges. Copies cost one per byte, hashes ten per input byte.
const HOST_CALL: u64 = 500;
const SHA256_BYTE: u64 = 10;
const IMPORTS: &[&str] = &["getCurrentAction", "getResult", "setRetval", "sha256"];

// Local policy. Never share entries with installed services, which admit
// more imports, and never write a persistent artifact for a dynamic module.
const CACHE_BYTES: usize = 64 << 20;
const CACHE_ENTRIES: usize = 256;
const MAX_COMPILATIONS: usize = 2;
type Flight = Arc<OnceLock<Result<Module, String>>>;

#[derive(Default)]
struct Entries {
    // Most recently used last. Eviction drops the cache's reference while
    // an outstanding invocation retains its own copy of the module.
    ready: VecDeque<(CodeKey, Module)>,
    bytes: usize,
    pending: HashMap<CodeKey, Flight>,
}

impl Entries {
    fn get(&mut self, key: &CodeKey) -> Option<Module> {
        let index = self.ready.iter().position(|(k, _)| k == key)?;
        let entry = self.ready.remove(index)?;
        let module = entry.1.clone();
        self.ready.push_back(entry);
        Some(module)
    }

    fn insert(&mut self, key: CodeKey, module: Module, budget: usize) {
        let size = module.image_bytes();
        if size > budget {
            return;
        }
        self.bytes += size;
        self.ready.push_back((key, module));
        while self.ready.len() > CACHE_ENTRIES || self.bytes > budget {
            let (_, old) = self.ready.pop_front().expect("nonempty cache");
            self.bytes -= old.image_bytes();
        }
    }
}

#[derive(Default)]
struct Cache {
    entries: Mutex<Entries>,
    available: Condvar,
}

impl Cache {
    fn obtain(
        &self,
        key: CodeKey,
        compile: impl FnOnce() -> Result<Module, String>,
    ) -> Result<Module, String> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let flight = loop {
            if let Some(hit) = entries.get(&key) {
                return Ok(hit);
            }
            if let Some(flight) = entries.pending.get(&key) {
                break flight.clone();
            }
            if entries.pending.len() < MAX_COMPILATIONS {
                let flight = Flight::default();
                entries.pending.insert(key.clone(), flight.clone());
                break flight;
            }
            entries = self
                .available
                .wait(entries)
                .unwrap_or_else(|e| e.into_inner());
        };
        drop(entries);

        // Threads requesting the same key share even a refusal. Other hits
        // continue executing while this key is admitted and compiled.
        let result = flight.get_or_init(compile).clone();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries
            .pending
            .get(&key)
            .is_some_and(|other| Arc::ptr_eq(other, &flight))
        {
            entries.pending.remove(&key);
            if let Ok(module) = &result {
                entries.insert(key, module.clone(), CACHE_BYTES);
            }
            self.available.notify_all();
        }
        result
    }
}

// Each float profile has exactly one fuel-counting engine. An unpooled
// instance cannot fail because a concurrent proof holds the last pool slot.
type Engine = OnceLock<Result<Runtime<DynamicHost>, String>>;
static STRICT: Engine = OnceLock::new();
static PERFORMANCE: Engine = OnceLock::new();

fn runtime(profile: FloatProfile) -> Result<&'static Runtime<DynamicHost>, CallError> {
    let engine = match profile {
        FloatProfile::Strict => &STRICT,
        FloatProfile::Performance => &PERFORMANCE,
    };
    engine
        .get_or_init(|| {
            let mut imports = host_imports::<DynamicHost>()?;
            imports.retain(|function| IMPORTS.contains(&function.name));
            Runtime::new(EngineOptions::unpooled(profile, false).metered(), &imports)
        })
        .as_ref()
        .map_err(|error| CallError::Engine(error.clone()))
}

/// Called after raising the monitored thread's shared interrupt flag.
/// A timer tick should never initialize an engine.
pub fn tick() {
    for engine in [&STRICT, &PERFORMANCE] {
        if let Some(Ok(runtime)) = engine.get() {
            runtime.engine().engine().increment_epoch();
        }
    }
}

/// Execute one fresh child. The caller supplies the proof context's VM
/// configuration, the remaining stack after the call overhead, and the
/// callback that registers the child with the current watchdog.
pub fn execute(
    code: &[u8],
    input: &[u8],
    options: &VmOptions,
    vm_version: u8,
    stack: u32,
    fuel: u64,
    watch: impl FnOnce(&mut Instance<DynamicHost>),
) -> Result<Vec<u8>, CallError> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    if code.is_empty()
        || code.len() > MAX_CODE
        || input.len() > MAX_INPUT
        || !(1..=MAX_FUEL).contains(&fuel)
    {
        return Err(CallError::Engine(
            "dynamic Wasm request exceeds limits".into(),
        ));
    }
    options
        .check_ceilings()
        .map_err(|e| CallError::Engine(e.to_string()))?;
    let profile = FloatProfile::of_vm_version(vm_version)
        .ok_or_else(|| CallError::Engine("unsupported dynamic Wasm version".into()))?;
    let runtime = runtime(profile)?;
    let key = CodeKey::new(Sha256::digest(code).into(), options, vm_version);
    let mut limits = options.clone();
    limits.max_pages = limits.max_pages.min(MAX_PAGES);
    let module = CACHE
        .get_or_init(Cache::default)
        .obtain(key, || {
            let admitted = crate::admission::admit_restricted(code, &limits, vm_version, IMPORTS)
                .map_err(|e| e.to_string())?;
            runtime
                .engine()
                .compile_metered(code, &admitted.costs, None)
                .map_err(|e| e.to_string())
        })
        .map_err(CallError::Engine)?;

    let host = DynamicHost {
        input: input.to_vec(),
        exposed: false,
        output: None,
    };
    let mut child = super::cache::node_failure(runtime.instantiate(
        &module,
        host,
        InstanceLimits::of(&limits),
    ))?;
    child.set_fuel(fuel);
    watch(&mut child);
    // A thread sharing its interrupt flag may already have received a tick
    // while waiting for a compile, before this instance existed.
    if child.interrupter().fired() {
        return Err(CallError::Trap {
            kind: TrapKind::Interrupt,
            message: "dynamic Wasm interrupted".into(),
        });
    }
    child.init(stack.min(options.max_stack_bytes), 0)?;
    child.enter(EntryPoint::Called, 0, 0)?;
    Ok(child.host_mut().output.take().unwrap_or_default())
}

/// A child sees just the bytes supplied to this call. Calling
/// getCurrentAction exposes those bytes to getResult until setRetval.
pub struct DynamicHost {
    input: Vec<u8>,
    exposed: bool,
    output: Option<Vec<u8>>,
}

fn charge(cx: &mut HostContext<'_, DynamicHost>, extra: u64) -> HostResult<()> {
    if cx.charge_gas(HOST_CALL + extra) {
        Ok(())
    } else {
        Err(HostError::msg("dynamic Wasm host call ran out of fuel"))
    }
}

// The typed host trait also describes installation and node-local services.
// These methods are never registered with this runtime.
macro_rules! forbidden {
    ($($name:ident($($arg:ty),*) -> $ret:ty;)*) => {
        $(fn $name(_: &mut HostContext<'_, Self>, $(_: $arg),*) -> HostResult<$ret> {
            Err(HostError::msg("forbidden dynamic Wasm import"))
        })*
    };
}

impl Host for DynamicHost {
    fn get_current_action(cx: &mut HostContext<'_, Self>) -> HostResult<u32> {
        charge(cx, 0)?;
        let host = cx.host_mut();
        host.exposed = true;
        Ok(host.input.len() as u32)
    }

    fn get_result(cx: &mut HostContext<'_, Self>, dest: Span, offset: u32) -> HostResult<u32> {
        let len = if cx.host().exposed {
            cx.host().input.len() as u32
        } else {
            0
        };
        let copied = len.saturating_sub(offset).min(dest.len);
        charge(cx, u64::from(copied))?;
        if copied > 0 {
            let (mut memory, host) = cx.memory_and_host();
            memory.copy_to(dest, &host.input[offset as usize..])?;
        }
        Ok(len)
    }

    fn set_retval(cx: &mut HostContext<'_, Self>, data: Span) -> HostResult<()> {
        if data.len as usize > MAX_OUTPUT || cx.host().output.is_some() {
            return Err(HostError::msg("invalid dynamic Wasm result"));
        }
        charge(cx, u64::from(data.len))?;
        let (memory, host) = cx.memory_and_host();
        host.output = Some(memory.slice(data)?.to_vec());
        host.exposed = false;
        Ok(())
    }

    fn sha256(cx: &mut HostContext<'_, Self>, data: Span, out: Ptr<[u8; 32]>) -> HostResult<()> {
        charge(cx, SHA256_BYTE * u64::from(data.len))?;
        let mut memory = cx.memory();
        // The 32 output bytes can overlap the input.
        let digest = Sha256::digest(memory.slice(data)?);
        memory
            .slice_mut(Span {
                ptr: out.ptr,
                len: 32,
            })?
            .copy_from_slice(&digest);
        Ok(())
    }

    forbidden! {
        call(Span, u64) -> u32;
        abort_message(Span) -> ();
        verify_wasm(Span, Span, u64) -> u32;
        get_key(Span) -> u32;
        write_console(Span) -> ();
        clock_time_get(u32, Ptr<u64>) -> i32;
        get_random(Span) -> ();
        set_max_cpu_time(u64) -> ();
        kv_open(u32, Span, u32) -> u32;
        kv_open_at(u32, Span, u32) -> u32;
        kv_close(u32) -> ();
        export_handles(Span) -> ();
        import_handles() -> u32;
        kv_put(u32, Span, Span) -> ();
        kv_remove(u32, Span) -> ();
        kv_get(u32, Span) -> u32;
        kv_greater_equal(u32, Span, u32) -> u32;
        kv_less_than(u32, Span, u32) -> u32;
        kv_max(u32, Span) -> u32;
        kv_get_storage_usage() -> u32;
        checkout_subjective() -> ();
        commit_subjective() -> bool;
        abort_subjective() -> ();
        socket_open(Span) -> i32;
        socket_send(i32, Span, u32) -> i32;
        socket_set_flags(i32, u32, u32) -> i32;
        read_file(Span) -> u32;
        emit_event(u32, Span) -> ();
        file_append(Span, Span) -> i32;
        file_commit(Span, Span) -> i32;
        file_remove(Span, u32) -> i32;
        file_size(Span, u32) -> u32;
        file_read(Span, u64, u32) -> u32;
        socket_subscribe(i32, Span) -> i32;
        events_region(Span) -> u32;
        events_wait(Span, u32) -> u32;
        index_event(u64, u32, u64, Span, Span, u32) -> u32;
        index_set_root(Span) -> ();
        index_gas_stated() -> u64;
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod attack;
#[cfg(test)]
mod route;
