//! The rules for a service, on top of the module's admission: every import
//! is a host function with that function's signature, and the entry points
//! the node calls a service through are exported with their fixed signatures.
//!
//! Source: `PsizamPolicy.cpp` (`checkImports`, `nativeEntryPoints`) and
//! `NativeHostFunctions.hpp` (the lists). In C++ each signature is derived
//! from the C++ member function of `NativeFunctions`; here the table is
//! written out, and the differential test's live run compares it with what
//! the C++ derives (`admission-reference --host-functions`).

use crate::admission::module::{ExternalKind, Module};

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;

/// One importable function. Types are value types as a module encodes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostFunction {
    pub module: &'static str,
    pub name: &'static str,
    pub params: &'static [u8],
    pub results: &'static [u8],
}

const fn env(name: &'static str, params: &'static [u8], results: &'static [u8]) -> HostFunction {
    HostFunction {
        module: "env",
        name,
        params,
        results,
    }
}

/// `PSIBASE_NATIVE_HOST_FUNCTIONS`: what a service on chain may import. A
/// consensus rule: a change here changes which code every node accepts.
pub const HOST_FUNCTIONS: &[HostFunction] = &[
    env("getResult", &[I32, I32, I32], &[I64]),
    env("writeConsole", &[I32, I32], &[]),
    env("abortMessage", &[I32, I32], &[]),
    env("clockTimeGet", &[I32, I32], &[I32]),
    env("getRandom", &[I32, I32], &[]),
    env("setMaxCpuTime", &[I64], &[]),
    env("call", &[I64, I64, I64, I32, I32, I64, I32, I32], &[I64]),
    env("setRetval", &[I32, I32], &[]),
    env("kvOpen", &[I32, I32, I32, I32], &[I32]),
    env("kvOpenAt", &[I32, I32, I32, I32], &[I32]),
    env("kvClose", &[I32], &[]),
    env("exportHandles", &[I32, I32], &[]),
    env("importHandles", &[I32, I32], &[I64]),
    env("kvPut", &[I32, I32, I32, I32, I32, I32], &[I64]),
    env("kvRemove", &[I32, I32, I32], &[]),
    env(
        "kvRemoveRange",
        &[I32, I32, I32, I32, I32, I32, I32],
        &[I64],
    ),
    env("kvGet", &[I32, I32, I32, I32, I32, I32], &[I64]),
    env(
        "kvScan",
        &[I32, I32, I32, I32, I32, I32, I32, I32, I32, I32],
        &[I64],
    ),
    env("kvGetStorageUsage", &[I32, I32], &[I64]),
    env("merkleSet", &[I32, I32, I32, I32], &[]),
    env("merkleEvent", &[I64, I32, I32, I32, I32], &[I32]),
    env("merkleCount", &[], &[I32]),
    env("merkleProve", &[I32, I32, I32, I32, I32, I32], &[I64]),
    env("checkoutSubjective", &[], &[]),
    env("commitSubjective", &[], &[I32]),
    env("abortSubjective", &[], &[]),
    env("socketOpen", &[I32, I32], &[I32]),
    env("socketSend", &[I32, I32, I32, I32], &[I32]),
    env("socketSetFlags", &[I32, I32, I32], &[I32]),
    env("readFile", &[I32, I32, I32, I32], &[I64]),
    env("emitEvent", &[I32, I32, I32], &[]),
    env("sha256", &[I32, I32, I32], &[]),
    env(
        "indexEvent",
        &[I64, I32, I64, I32, I32, I32, I32, I32],
        &[I32],
    ),
    env("indexGasStated", &[], &[I64]),
    env("getSequence", &[], &[I64]),
    env("getCalledServices", &[I32, I32], &[I64]),
];

/// `PSIBASE_LOCAL_HOST_FUNCTIONS`: what a node-local service may import in
/// addition. Not a consensus rule.
pub const LOCAL_HOST_FUNCTIONS: &[HostFunction] = &[
    env("fileAppend", &[I32, I32, I32, I32], &[I32]),
    env("fileCommit", &[I32, I32, I32, I32], &[I32]),
    env("fileRemove", &[I32, I32, I32], &[I32]),
    env("fileSize", &[I32, I32, I32], &[I64]),
    env("fileRead", &[I32, I32, I64, I32, I32], &[I64]),
    env("socketSubscribe", &[I32, I32, I32], &[I32]),
    env("eventsRegion", &[I32, I32], &[I32]),
    env("eventsWait", &[I32, I32, I32], &[I32]),
    env("vault", &[I32, I32], &[I32]),
];

/// The one function of [`HOST_FUNCTIONS`] that a service on a chain may
/// import only when the chain's debug status is set (a node-local service
/// always may): `doc/consensus/host-api.md`, section 6.
pub const DEBUG_HOST_FUNCTION: &str = "writeConsole";

/// The functions the node calls a service through, as the module exports
/// them: each is the index, in the function index space (imported functions
/// count), of the export of that name.
///
/// `called` `(i64, i64, i64, i32, i32) -> ()` is required. Optional:
/// `start` `(i64) -> ()` (a module without it is initialised);
/// `psibase_alloc` `(i32) -> i32`, needed to take arguments or an answer
/// in the alloc form; `serve`, `processTransaction`, `recv` and `close`,
/// each `(i32, i32) -> ()` (`doc/consensus/host-api.json`, `exports`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntryPoints {
    pub start: Option<u32>,
    pub called: Option<u32>,
    pub serve: Option<u32>,
    pub process_transaction: Option<u32>,
    pub recv: Option<u32>,
    pub close: Option<u32>,
    pub alloc: Option<u32>,
}

/// Names are bytes that the parser found to be UTF-8.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `checkImports(module, allowLocal)`
pub(crate) fn check_imports(
    module: &Module<'_>,
    allow_local: bool,
    allow_debug: bool,
) -> Result<(), String> {
    for import in &module.imports {
        let name = format!("{}.{}", text(import.module), text(import.field));
        if import.kind != ExternalKind::Function {
            return Err(format!("native WASM permits function imports only: {name}"));
        }
        let matches = |function: &&HostFunction| {
            function.module.as_bytes() == import.module && function.name.as_bytes() == import.field
        };
        // The last entry of that name, as the C++ loop leaves it.
        let mut found = HOST_FUNCTIONS.iter().rfind(matches);
        if found.is_none() && allow_local {
            found = LOCAL_HOST_FUNCTIONS.iter().rfind(matches);
        }
        let Some(found) = found else {
            return Err(format!(
                "native WASM imports {name}, which is not a host function"
            ));
        };
        if !allow_debug && found.name == DEBUG_HOST_FUNCTION {
            return Err(format!(
                "native WASM imports {name}, which only a service of a debug chain may"
            ));
        }
        // `module.types.at(import.type.func_t)`: the parser checked the index.
        let Some(ty) = module.types.get(import.func_type as usize) else {
            return Err("vector".into());
        };
        if found.params != ty.params.as_slice() || found.results != ty.results.as_slice() {
            return Err(format!(
                "native WASM imports {name} with a signature that is not the host function's"
            ));
        }
    }
    Ok(())
}

struct EntryPoint {
    name: &'static str,
    params: &'static [u8],
    results: &'static [u8],
    set: fn(&mut EntryPoints, u32),
    get: fn(&EntryPoints) -> Option<u32>,
    signature: &'static str,
    /// Whether a module without it is refused.
    required: bool,
}

const KNOWN: &[EntryPoint] = &[
    EntryPoint {
        name: "called",
        params: &[I64, I64, I64, I32, I32],
        results: &[],
        set: |e, i| e.called = Some(i),
        get: |e| e.called,
        signature: "(i64, i64, i64, i32, i32) -> ()",
        required: true,
    },
    EntryPoint {
        name: "psibase_alloc",
        params: &[I32],
        results: &[I32],
        set: |e, i| e.alloc = Some(i),
        get: |e| e.alloc,
        signature: "(i32) -> i32",
        required: false,
    },
    EntryPoint {
        name: "start",
        params: &[I64],
        results: &[],
        set: |e, i| e.start = Some(i),
        get: |e| e.start,
        signature: "(i64) -> ()",
        required: false,
    },
    EntryPoint {
        name: "serve",
        params: &[I32, I32],
        results: &[],
        set: |e, i| e.serve = Some(i),
        get: |e| e.serve,
        signature: "(i32, i32) -> ()",
        required: false,
    },
    EntryPoint {
        name: "processTransaction",
        params: &[I32, I32],
        results: &[],
        set: |e, i| e.process_transaction = Some(i),
        get: |e| e.process_transaction,
        signature: "(i32, i32) -> ()",
        required: false,
    },
    EntryPoint {
        name: "recv",
        params: &[I32, I32],
        results: &[],
        set: |e, i| e.recv = Some(i),
        get: |e| e.recv,
        signature: "(i32, i32) -> ()",
        required: false,
    },
    EntryPoint {
        name: "close",
        params: &[I32, I32],
        results: &[],
        set: |e, i| e.close = Some(i),
        get: |e| e.close,
        signature: "(i32, i32) -> ()",
        required: false,
    },
];

/// THE LEAST AN ENTRY POINT COSTS OF THE STACK, by the stack rule: what a
/// function of its type costs with no local and no operand
/// (`body::least_stack_cost`). The type is the one [`KNOWN`] gives the
/// name, which a module's export of that name is held to
/// ([`entry_points`]): THE ONE DEFINITION OF AN ENTRY POINT'S TYPE that
/// the stack rule reads. The node enters code by these functions, with
/// the parameters it fixes, so with less stack than this no code is
/// entered by that entry point, whatever the code is. `None`: no entry
/// point has this name.
pub fn least_stack_of_entry(name: &str) -> Option<u32> {
    let (params, _) = entry_type(name)?;
    super::body::least_stack_cost(params).ok()
}

/// The type of an entry point as [`KNOWN`] has it: its parameters and its
/// results, each the byte of a value type (0x7f an `i32`, 0x7e an `i64`).
/// `None`: no entry point has this name.
pub fn entry_type(name: &str) -> Option<(&'static [u8], &'static [u8])> {
    KNOWN
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| (entry.params, entry.results))
}

/// `nativeEntryPoints(module)`
pub(crate) fn entry_points(module: &Module<'_>) -> Result<EntryPoints, String> {
    let mut result = EntryPoints::default();
    for exported in &module.exports {
        for entry in KNOWN {
            if entry.name.as_bytes() != exported.field {
                continue;
            }
            let refuse = || {
                format!(
                    "native WASM export {} must be a function {}",
                    entry.name, entry.signature
                )
            };
            if exported.kind != 0 {
                return Err(refuse());
            }
            // `module.get_function_type(exported.index)`: the parser checked
            // the index.
            let ty = module.function_type(exported.index).map_err(|_| refuse())?;
            if entry.params != ty.params.as_slice() || entry.results != ty.results.as_slice() {
                return Err(refuse());
            }
            (entry.set)(&mut result, exported.index);
        }
    }
    for entry in KNOWN {
        if entry.required && (entry.get)(&result).is_none() {
            return Err(format!(
                "native WASM must export {}, a function {}",
                entry.name, entry.signature
            ));
        }
    }
    Ok(result)
}
