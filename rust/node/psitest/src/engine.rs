//! The engine of the test module (`programs/psitest/main.cpp`, namespace
//! `test_module`, and `run`).
//!
//! The test module (the wasm `psitest` is given) runs on wasmtime: the same
//! build the node runs services on (the pinned fork, `psizam::engine`), with a
//! configuration of its own. It is the only engine there is for it: a module
//! wasmtime does not take is an error.
//!
//! A test module is a program of the developer's, not chain code, so none of
//! the chain's policy for services applies to it:
//!
//!  - No admission: neither `psizam::admission` nor the chain's `VMOptions`
//!    limits are applied. wasmtime validates the module under the proposal
//!    set of the node's engine, and that is all.
//!  - No stack byte budget: the module is compiled unmetered (every function
//!    costs nothing, `psizam::engine::stack_meter::unmetered`). Its recursion is
//!    bounded by a native stack allowance ([`TEST_MODULE_STACK_BYTES`]).
//!  - No memory or table limit beyond the format's (4 GiB, 2^32-1 elements).
//!  - No CPU limit and no watchdog. `--timeout` is the only bound.
//!  - Its imports are the tester's (`host.rs`, `wasi.rs`), not the services'.
//!  - One instance per process, no pool.
//!
//! What it shares with services: the wasmtime build, the proposal set,
//! deterministic floats (strict profile), and the directory of compiled
//! modules, under keys of its own.

use sha2::{Digest, Sha256};
use std::num::NonZeroUsize;
use wasmtime::{Config, Engine, Module, WasmBacktrace, WasmBacktraceDetails};

/// `test_module::engineName`.
pub const ENGINE_NAME: &str = "wasmtime";

/// `testModuleStackBytes`: native stack the test module's own wasm frames
/// may use. Beyond it the module traps (call stack exhausted).
pub const TEST_MODULE_STACK_BYTES: u64 = 64 << 20;

/// `nativeStackBytes`: the whole native stack the module is entered on.
/// Services the module runs are entered from its host functions, so they run
/// on this stack too, below the module's frames, and their engine counts on
/// a stack of `SERVICE_NATIVE_STACK_BYTES` to itself, what the engine of
/// every code version is given: 256 MiB, as the C++ `psitestc` has here.
pub const NATIVE_STACK_BYTES: u64 =
    TEST_MODULE_STACK_BYTES + psizam::engine::SERVICE_NATIVE_STACK_BYTES + (64 << 20);

/// `backtraceFrames`.
pub const BACKTRACE_FRAMES: u32 = 512;

/// `test_module::instanceLimits`.
pub const MAX_MEMORY_BYTES: u64 = 65536 * 65536;
pub const MAX_TABLE_ELEMENTS: u64 = 0xffff_ffff;

/// `test_module::engineOptions(debugger)` as the shim turns them into a
/// wasmtime `Config` (`pzwt_engine_new`). It starts from the node's own
/// configuration, so the proposal set, the deterministic floats and
/// everything the shim states for every engine are the node's by
/// construction; what follows is what `engineOptions` sets differently for
/// a test module.
pub fn engine_config(debugger: bool) -> Config {
    // Strict floats (`floatProfile`), no pool, epoch interruption on.
    let mut c = psizam::engine::engine_config(&psizam::engine::EngineOptions::unpooled(
        psizam::engine::FloatProfile::Strict,
        false,
    ));
    // o.backtrace, o.backtrace_details, o.backtrace_max_frames
    c.wasm_backtrace_max_frames(NonZeroUsize::new(BACKTRACE_FRAMES as usize));
    c.wasm_backtrace_details(WasmBacktraceDetails::Enable);
    // o.debug_info = debugger (--debug-module)
    c.debug_info(debugger);
    // o.max_wasm_stack
    c.async_stack_size(TEST_MODULE_STACK_BYTES as usize);
    c.max_wasm_stack(TEST_MODULE_STACK_BYTES as usize);
    c
}

pub fn new_engine(debugger: bool) -> Result<Engine, String> {
    psizam::engine::config::with_signals_blocked(|| Engine::new(&engine_config(debugger)))
        .map_err(|e| message(&e))
}

/// What identifies the compiled code of a test module: this tool's tag, the
/// module, every option that shapes the code, and the build. The C++ key
/// (`test_module::artifactKey`) hashes the same things under its own tag
/// and with psizam's build identity, so the two tools never load each
/// other's artifacts.
pub fn artifact_key(wasm: &[u8], debugger: bool) -> [u8; 32] {
    let mut hash = Sha256::new();
    let mut field = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    // The tag of a stored key, not the program's name (psitestr): a new
    // tag would have every stored test module compiled again.
    field(b"psitest-rs-wasmtime-test-module-v1");
    field(&Sha256::digest(wasm));
    field(&psizam::engine::EngineOptions::FEATURE_BITS.to_le_bytes());
    // float profile (strict), epoch_interruption, backtrace_details, debug_info
    field(&[0, 1, 1, u8::from(debugger)]);
    field(psizam::engine::build_identity().as_bytes());
    hash.finalize().into()
}

/// `test_module::obtain`: the module for `wasm`, from the store of compiled
/// modules, which returns only what it has verified, or compiled now and
/// stored.
pub fn obtain(
    engine: &Engine,
    wasm: &[u8],
    debugger: bool,
    artifacts: Option<&psizam::engine::ArtifactCache>,
) -> Result<Module, wasmtime::Error> {
    let key = artifact_key(wasm, debugger);
    let start = std::time::Instant::now();
    if let Some(artifacts) = artifacts {
        if let Some(stored) = artifacts.load(&key) {
            // SAFETY: `load` returns only a record whose digest it verified,
            // stored under a key that names this build and these options.
            if let Ok(module) = unsafe { Module::deserialize(engine, &stored) } {
                log::debug!(target: "psitest",
                    "Test module loaded from the compiled-module cache in {} ms",
                    start.elapsed().as_millis());
                return Ok(module);
            }
            // Intact, but this engine will not take it: compile again.
        }
    }
    let unmetered = psizam::engine::stack_meter::unmetered(wasm)
        .map_err(|e| wasmtime::Error::msg(format!("stack accounting: {e}")))?;
    let module = Module::from_binary(engine, &unmetered)?;
    let mut stored = 0;
    if let Some(artifacts) = artifacts {
        if let Ok(artifact) = module.serialize() {
            stored = artifact.len();
            artifacts.store(&key, &artifact);
        }
    }
    log::debug!(target: "psitest",
        "Test module compiled by {ENGINE_NAME} in {} ms: {} bytes of wasm, {stored} bytes of native code",
        start.elapsed().as_millis(), wasm.len());
    Ok(module)
}

/// `nativeAotCacheFromEnvironment`: where compiled modules are kept between
/// runs. `PSIBASE_NATIVE_AOT_CACHE` if set; else a directory of the user's
/// (`$XDG_CACHE_HOME/psibase` or `~/.cache/psibase`). The C++ tools keep
/// theirs in `native-aot` there; this tool uses `native-aot-rs` beside it,
/// so that it never writes into a directory the C++ tools manage. `None`:
/// nothing is kept (the C++ falls back to a directory of the process).
pub fn artifact_directory() -> Option<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("PSIBASE_NATIVE_AOT_CACHE") {
        if !path.is_empty() {
            return Some(path.into());
        }
    }
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if let Some(base) = absolute("XDG_CACHE_HOME") {
        return Some(base.join("psibase").join("native-aot-rs"));
    }
    absolute("HOME").map(|home| home.join(".cache").join("psibase").join("native-aot-rs"))
}

/// The text of an error without the wasm frames wasmtime attaches to it
/// (the shim's `message`).
pub fn message(error: &wasmtime::Error) -> String {
    let frames = error.downcast_ref::<WasmBacktrace>().map(|b| b.to_string());
    let parts: Vec<String> = error
        .chain()
        .map(|part| part.to_string())
        .filter(|part| Some(part) != frames.as_ref())
        .collect();
    parts.join(": ")
}

/// One wasm frame of a backtrace (`wt::frame`).
#[derive(Debug, Clone)]
pub struct Frame {
    pub function_index: u32,
    pub function_name: Option<String>,
    pub module_offset: Option<usize>,
    pub file: Option<String>,
    pub line: u32,
}

pub fn frames_of(backtrace: Option<&WasmBacktrace>) -> Vec<Frame> {
    let Some(backtrace) = backtrace else {
        return Vec::new();
    };
    backtrace
        .frames()
        .iter()
        .map(|frame| {
            // DWARF lists inlined functions innermost first, so the first
            // symbol is the source position of the frame's own instruction.
            let symbol = frame.symbols().first();
            Frame {
                function_index: frame.func_index(),
                function_name: frame.func_name().map(str::to_owned),
                module_offset: frame.module_offset(),
                file: symbol.and_then(|s| s.file()).map(str::to_owned),
                line: symbol.and_then(|s| s.line()).unwrap_or(0),
            }
        })
        .collect()
}

#[cfg_attr(target_os = "macos", link(name = "c++abi"))]
#[cfg_attr(all(unix, not(target_os = "macos")), link(name = "stdc++"))]
extern "C" {
    fn __cxa_demangle(
        mangled: *const libc::c_char,
        out: *mut libc::c_char,
        length: *mut libc::size_t,
        status: *mut libc::c_int,
    ) -> *mut libc::c_char;
}

/// `callbacks::demangle`: the C++ ABI's demangler, as the C++ tool uses it.
pub fn demangle(name: &str) -> String {
    let Ok(c_name) = std::ffi::CString::new(name) else {
        return name.to_string();
    };
    let mut status: libc::c_int = 0;
    // SAFETY: a NUL-terminated name; the result, if any, is malloc'ed and
    // freed here.
    unsafe {
        let text = __cxa_demangle(
            c_name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut status,
        );
        let result = if status == 0 && !text.is_null() {
            std::ffi::CStr::from_ptr(text)
                .to_string_lossy()
                .into_owned()
        } else {
            name.to_string()
        };
        libc::free(text.cast());
        result
    }
}

/// `callbacks::printFrames`. Innermost first: source file and line where
/// the module's DWARF has them, and the function's name from the name
/// section.
pub fn print_frames(frames: &[Frame]) {
    use std::fmt::Write;
    let mut out = String::new();
    let mut i = 0;
    while i < frames.len() {
        let frame = &frames[i];
        match (&frame.file, frame.module_offset) {
            (Some(file), _) if !file.is_empty() => {
                let _ = write!(out, "{}:{}", file, frame.line);
            }
            (_, Some(offset)) => {
                let _ = write!(out, "<wasm offset 0x{offset:08x}>");
            }
            _ => {
                let _ = write!(out, "<wasm function {}>", frame.function_index);
            }
        }
        if let Some(name) = frame.function_name.as_ref().filter(|n| !n.is_empty()) {
            let _ = write!(out, ": {}", demangle(name));
        }
        // Runaway recursion is the same frame over and over.
        let mut same = 0usize;
        while i + 1 < frames.len()
            && frames[i + 1].function_index == frame.function_index
            && frames[i + 1].module_offset == frame.module_offset
        {
            i += 1;
            same += 1;
        }
        if same != 0 {
            let _ = write!(out, " (and {same} more of the same)");
        }
        out.push('\n');
        i += 1;
    }
    if frames.len() == BACKTRACE_FRAMES as usize {
        out.push_str("(outer frames not shown)\n");
    }
    crate::wasi::write_stderr(out.as_bytes());
}
