//! `psitestr`: the psibase chain-scenario test host
//! (`programs/psitest/main.cpp`) on the Rust node's execution code.
//!
//! It runs a test module (wasm, WASI preview 1) on its own engine
//! (`engine.rs`) and gives it host functions to create chains, start and
//! finish blocks, push transactions, run actions, make HTTP requests
//! against a chain's services and read any database (`host.rs`). The
//! services of a chain run on the node's service engine, through the node's
//! contexts, exactly as in `psinoder`.
//!
//! Command line, environment, exit status and messages are the C++ tool's;
//! `NOTES.md` lists what differs.

mod engine;
mod host;
mod logger;
mod state;
mod wasi;

use psitest_chain::chain::Shared;
use state::{Fail, State, TesterState};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use wasmtime::{Caller, Engine, Linker, Store, StoreLimitsBuilder, UpdateDeadline, WasmBacktrace};

const USAGE: &str = "USAGE: psitest [OPTIONS] file.wasm [args for wasm]...\n";
const HELP: &str = r#"
OPTIONS:
      -h, --help

            Show this message

      -V, --version

            Print version information

      -v, --verbose

            Show detailed logging

      --log-filter filter

            Set a filter for logging. This can be used to set a more specific
            log filter than -v.

      -s service.wasm debug.wasm
      --subst service.wasm debug.wasm

            Whenever service.wasm needs to run, substitute debug.wasm in its
            place and enable debugging support. This bypasses size limits and
            other constraints on debug.wasm. psibase still enforces
            constraints on service.wasm. (repeatable)

      --timing

            Show how long transactions take in µs.

      --timeout seconds

            Stop the test module, and fail, once it has run this long. Can
            also be set with PSITEST_TIMEOUT. Without it psitest does not
            limit how long a test runs.

      --debug-module

            Give an attached debugger (gdb, lldb) the test module's compiled
            code and source lines. The module is compiled again for this,
            more slowly. Can also be turned on with PSITEST_DEBUG_MODULE=1.

      --debug-services

            Run the services of test chains with debugging support: log
            where in a service a failed call was, and register compiled
            services with an attached debugger (gdb, lldb). Shows warnings
            unless -v or --log-filter says otherwise. Can also be turned on
            with PSIBASE_DEBUG_SERVICES=1.
"#;

fn err(text: &str) {
    wasi::write_stderr(text.as_bytes());
}

/// `callbacks::backtrace`: where the test module is, for a host function
/// that is about to end the run.
pub fn backtrace(caller: &Caller<'_, State>) {
    err("Generating backtrace...\n");
    engine::print_frames(&engine::frames_of(Some(&WasmBacktrace::capture(caller))));
}

struct RunOptions {
    /// `--timing`
    timing: bool,
    /// `--timeout`
    timeout: Option<Duration>,
    /// `--debug-module`
    debugger: bool,
}

/// How a run that did not return ended (the C++ exception types `main`
/// tells apart).
enum Failure {
    Timeout,
    Assert(Vec<u8>),
    Trap {
        text: String,
        interrupt: bool,
    },
    HostMemory(String),
    /// `wt::error`: the engine refuses the module, or anything else it
    /// reports.
    Engine(String),
    Exit(i32),
    Std(String),
}

/// `Deadline`: stops the test module once it has run for the limit. The
/// module stops at its next loop iteration or function entry; a host
/// function in progress, which includes every service call, finishes first.
struct Deadline {
    shared: Arc<(Mutex<bool>, Condvar)>,
    expired: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Deadline {
    fn new(engine: &Engine, interrupt: Arc<AtomicBool>, limit: Option<Duration>) -> Deadline {
        let shared = Arc::new((Mutex::new(false), Condvar::new()));
        let expired = Arc::new(AtomicBool::new(false));
        let thread = limit.map(|limit| {
            let shared = shared.clone();
            let expired = expired.clone();
            let engine = engine.clone();
            std::thread::spawn(move || {
                let (finished, done) = &*shared;
                let guard = finished.lock().unwrap_or_else(|e| e.into_inner());
                let (guard, _) = done
                    .wait_timeout_while(guard, limit, |finished| !*finished)
                    .unwrap_or_else(|e| e.into_inner());
                if !*guard {
                    expired.store(true, Ordering::SeqCst);
                    // The flag first, then the tick (psizam::engine,
                    // `Interrupter::fire`).
                    interrupt.store(true, Ordering::SeqCst);
                    engine.increment_epoch();
                }
            })
        });
        Deadline {
            shared,
            expired,
            thread,
        }
    }
}

impl Drop for Deadline {
    fn drop(&mut self) {
        {
            let (finished, done) = &*self.shared;
            *finished.lock().unwrap_or_else(|e| e.into_inner()) = true;
            done.notify_all();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What a failed call into the module, or its instantiation, was.
fn failure_of(error: wasmtime::Error) -> (Failure, Vec<engine::Frame>) {
    let frames = engine::frames_of(error.downcast_ref::<WasmBacktrace>());
    if error.downcast_ref::<Fail>().is_some() {
        let failure = match error.downcast::<Fail>() {
            Ok(Fail::Exit(code)) => Failure::Exit(code),
            Ok(Fail::Assert(message)) => Failure::Assert(message),
            Ok(Fail::Memory(text)) => Failure::HostMemory(text.to_string()),
            Ok(Fail::Std(text)) => Failure::Std(text),
            Err(error) => Failure::Engine(engine::message(&error)),
        };
        return (failure, frames);
    }
    if let Some(trap) = error.downcast_ref::<wasmtime::Trap>() {
        // An exhausted stack is wasmtime's own stack-overflow trap.
        let text = if *trap == wasmtime::Trap::StackOverflow {
            "stack overflow".to_string()
        } else {
            engine::message(&error)
        };
        let interrupt = *trap == wasmtime::Trap::Interrupt;
        return (Failure::Trap { text, interrupt }, frames);
    }
    (Failure::Engine(engine::message(&error)), frames)
}

fn run(wasm: &str, args: Vec<String>, options: &RunOptions) -> Result<(), Failure> {
    // psizam::read_wasm
    let code = std::fs::read(wasm).map_err(|_| Failure::Std("wasm file not found".into()))?;

    let engine = engine::new_engine(options.debugger).map_err(Failure::Engine)?;
    let mut linker = Linker::<State>::new(&engine);
    host::link(&mut linker)
        .and_then(|()| wasi::link(&mut linker))
        .map_err(|e| Failure::Engine(engine::message(&e)))?;

    let artifacts = engine::artifact_directory().map(psizam::engine::ArtifactCache::in_directory);
    // The module may be WebAssembly text.
    let binary = wat::parse_bytes(&code).map_err(|e| Failure::Engine(e.to_string()))?;
    let module = engine::obtain(&engine, &binary, options.debugger, artifacts.as_ref())
        .map_err(|e| Failure::Engine(engine::message(&e)))?;

    let service_artifacts =
        engine::artifact_directory().map(psizam::engine::ArtifactCache::in_directory);
    let shared = Rc::new(Shared {
        wasm_cache: psinode_native::vm_engine::WasmCache::new(128, service_artifacts)
            .map_err(|e| Failure::Std(e.what()))?,
        watchdog_manager: Arc::new(psinode_native::watchdog::WatchdogManager::new()),
        artifact_directory: engine::artifact_directory,
    });

    let interrupt = Arc::new(AtomicBool::new(false));
    let state = State {
        memory: None,
        limits: StoreLimitsBuilder::new()
            .memory_size(engine::MAX_MEMORY_BYTES as usize)
            .table_elements(engine::MAX_TABLE_ELEMENTS as usize)
            .instances(1)
            .memories(1)
            .tables(1)
            .trap_on_grow_failure(false)
            .build(),
        interrupt: interrupt.clone(),
        args,
        files: wasi::initial_files(),
        tester: TesterState {
            timing: options.timing,
            sockets: Vec::new(),
            chains: Vec::new(),
            remove_on_failure: Vec::new(),
            shared,
            result_key: Vec::new(),
            result_value: Vec::new(),
            write_stdout: wasi::write_stdout,
            write_stderr: wasi::write_stderr,
        },
    };
    let mut store = Store::new(&engine, state);
    store.limiter(|s| &mut s.limits);
    // What --timeout stops the module with (see psizam::engine, where a store's
    // deadline callback is set, for why one tick is enough).
    store.set_epoch_deadline(1);
    store.epoch_deadline_callback(|state| {
        if state.data().interrupt.load(Ordering::SeqCst) {
            Ok(UpdateDeadline::Interrupt)
        } else {
            Ok(UpdateDeadline::Continue(1))
        }
    });

    let stack = engine::NATIVE_STACK_BYTES as usize;
    let instance =
        psizam::engine::run_on_native_stack(stack, || linker.instantiate(&mut store, &module));
    let instance = match instance {
        Ok(instance) => instance,
        Err(e) => return Err(failure_of(e).0),
    };
    // Host functions take pointers into the module's memory whether or not
    // the module exports it.
    let memory = instance
        .get_memory(&mut store, "memory")
        .or_else(|| instance.psizam_memory0(&store).map(|(memory, _)| memory));
    store.data_mut().memory = memory;

    let deadline = Deadline::new(&engine, interrupt, options.timeout);
    let outcome = match instance.get_func(&mut store, "_start") {
        Some(start) => match start.typed::<(), ()>(&store) {
            Ok(start) => psizam::engine::run_on_native_stack(stack, || start.call(&mut store, ())),
            Err(_) => {
                return Err(Failure::Engine(
                    "export _start does not have the requested signature".into(),
                ))
            }
        },
        None => return Err(Failure::Engine("no callable export named _start".into())),
    };
    let expired = deadline.expired.load(Ordering::SeqCst);
    drop(deadline);
    let result = match outcome {
        Ok(()) => Ok(()),
        Err(e) => {
            let (failure, frames) = failure_of(e);
            match failure {
                Failure::Trap {
                    interrupt: true, ..
                } if expired => Err(Failure::Timeout),
                Failure::Trap { text, interrupt } => {
                    // Where the module was. A host function that threw has
                    // said so itself.
                    err("Generating backtrace...\n");
                    engine::print_frames(&frames);
                    Err(Failure::Trap { text, interrupt })
                }
                other => Err(other),
            }
        }
    };
    // The chains go before the engine's caches (C++: `state` is destroyed
    // when `run` returns).
    store.data_mut().tester.sockets.clear();
    store.data_mut().tester.chains.clear();
    // removeOnFailure: success is the start function returning, or
    // proc_exit(0).
    if !matches!(result, Ok(()) | Err(Failure::Exit(0))) {
        state::remove_what_was_made(&store.data().tester.remove_on_failure);
    }
    result
}

/// `strtod` of the whole text, as `parseTimeout` reads a number of seconds.
fn parse_timeout(text: &str) -> Option<Duration> {
    let c_text = std::ffi::CString::new(text).ok()?;
    let mut end: *mut libc::c_char = std::ptr::null_mut();
    // SAFETY: a NUL-terminated string and a valid end pointer.
    let seconds = unsafe { libc::strtod(c_text.as_ptr(), &mut end) };
    // SAFETY: `end` points into `c_text`.
    let consumed = unsafe { end.offset_from(c_text.as_ptr()) } as usize;
    if consumed == 0
        || consumed != text.len()
        || seconds.is_nan()
        || seconds <= 0.0
        || seconds > 1e9
    {
        return None;
    }
    Some(Duration::from_millis((seconds * 1000.0) as i64 as u64))
}

/// A double as a C++ stream prints it (`%g`).
fn format_g(value: f64) -> String {
    let mut buf = [0u8; 64];
    // SAFETY: the buffer is large enough for any %g and NUL-terminated by
    // snprintf.
    let n = unsafe { libc::snprintf(buf.as_mut_ptr().cast(), buf.len(), c"%g".as_ptr(), value) };
    String::from_utf8_lossy(&buf[..(n.max(0) as usize).min(buf.len() - 1)]).into_owned()
}

fn real_main() -> i32 {
    // Must run before any additional threads are started
    {
        // Where the packages are (`$PSIBASE_DATADIR/packages`): beside this
        // program as installed (`<prefix>/share/psibase`), unless the
        // caller says where. A tester run from a cargo target directory,
        // or against another build's package set, has nothing beside it.
        let given = std::env::var_os("PSIBASE_DATADIR").is_some_and(|dir| !dir.is_empty());
        if !given {
            if let Ok(prefix) = psinode_config::prefix::install_prefix() {
                std::env::set_var("PSIBASE_DATADIR", prefix.join("share").join("psibase"));
            }
        }
        // WASI libc resolves relative paths using PWD. Test launchers can
        // change cwd without updating that inherited environment variable.
        if let Ok(cwd) = std::env::current_dir() {
            std::env::set_var("PWD", cwd);
        }
    }
    let argv: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let argc = argv.len();
    let mut show_usage = false;
    let mut error = false;
    let mut show_version = false;
    let mut verbose = 0;
    let mut filter = logger::DEFAULT_FILTER.to_string();
    let mut debug_services = std::env::var_os("PSIBASE_DEBUG_SERVICES").is_some_and(|v| v == "1");
    let mut options = RunOptions {
        timing: false,
        timeout: None,
        debugger: false,
    };
    if let Some(text) = std::env::var_os("PSITEST_TIMEOUT").filter(|t| !t.is_empty()) {
        let text = text.to_string_lossy();
        match parse_timeout(&text) {
            Some(timeout) => options.timeout = Some(timeout),
            None => {
                err(&format!(
                    "PSITEST_TIMEOUT is not a number of seconds: {text}\n"
                ));
                return 1;
            }
        }
    }
    if let Some(text) = std::env::var_os("PSITEST_DEBUG_MODULE") {
        options.debugger = text == "1";
    }

    let mut next_arg = 1;
    while next_arg < argc && argv[next_arg].starts_with('-') {
        match argv[next_arg].as_str() {
            "-h" | "--help" => show_usage = true,
            "-V" | "--version" => show_version = true,
            "-v" | "--verbose" => verbose += 1,
            "--log-filter" => {
                next_arg += 1;
                if next_arg >= argc {
                    err(&format!("Missing argument for {}\n", argv[next_arg - 1]));
                    error = true;
                } else {
                    verbose = 0;
                    filter = argv[next_arg].clone();
                }
            }
            "--timing" => options.timing = true,
            "--debug-services" => debug_services = true,
            "--debug-module" => options.debugger = true,
            "--timeout" => {
                next_arg += 1;
                match argv.get(next_arg).and_then(|text| parse_timeout(text)) {
                    Some(timeout) => options.timeout = Some(timeout),
                    None => {
                        err("--timeout needs a number of seconds\n");
                        error = true;
                    }
                }
            }
            // (-s / --subst: the help describes it and the C++ does not
            // take it, "TODO". Neither does this.)
            other => {
                err(&format!("unknown option: {other}\n"));
                error = true;
            }
        }
        next_arg += 1;
    }
    if show_version {
        // The engines are part of what a test result means: say which.
        err(&format!(
            "psitestr {}\ntest module engine: {} ({})\nservice engine: wasmtime\n",
            env!("CARGO_PKG_VERSION"),
            engine::ENGINE_NAME,
            psizam::engine::build_identity()
        ));
        return 0;
    }
    if next_arg >= argc {
        error = true;
    }
    if show_usage || error {
        err(USAGE);
        if show_usage {
            err(HELP);
        }
        return i32::from(error);
    }
    // A service's backtrace is logged as a warning, which the tester does
    // not show by default. Someone who asked to debug services wants to see
    // it.
    if debug_services && filter == logger::DEFAULT_FILTER {
        filter = "Severity >= warning".into();
    }
    if verbose == 1 {
        filter = "Severity >= info".into();
    } else if verbose >= 2 {
        filter = "Severity >= debug".into();
    }
    let outcome = match logger::configure(&filter) {
        Ok(()) => {
            let args = argv[next_arg..].to_vec();
            run(&argv[next_arg], args, &options)
        }
        Err(e) => Err(Failure::Std(e)),
    };
    match outcome {
        Ok(()) => 0,
        Err(Failure::Timeout) => {
            let seconds = options
                .timeout
                .map_or(0.0, |t| t.as_millis() as f64 / 1000.0);
            err(&format!(
                "psitest: the test module was stopped: it ran longer than the {} s it was given (--timeout)\n",
                format_g(seconds)
            ));
            124
        }
        Err(Failure::Assert(message)) => {
            let mut text = b"tester wasm asserted: ".to_vec();
            // (what() of a C++ exception: up to the first NUL.)
            let end = message
                .iter()
                .position(|b| *b == 0)
                .unwrap_or(message.len());
            text.extend_from_slice(&message[..end]);
            text.push(b'\n');
            wasi::write_stderr(&text);
            1
        }
        Err(Failure::Trap { text, .. }) => {
            err(&format!("test module trapped: {text}\n"));
            1
        }
        Err(Failure::HostMemory(text)) => {
            err(&format!(
                "test module passed a host function memory it does not have: {text}\n"
            ));
            1
        }
        Err(Failure::Engine(text)) => {
            // Nothing else is tried: the test module runs on this engine or
            // not at all.
            err(&format!(
                "test module failed on {}: {text}\n",
                engine::ENGINE_NAME
            ));
            1
        }
        Err(Failure::Exit(code)) => code,
        Err(Failure::Std(text)) => {
            err(&format!("std::exception: {text}\n"));
            1
        }
    }
}

fn main() {
    let code = real_main();
    wasi::flush_all();
    // (The C++ returns the code from main: the low eight bits reach the
    // parent.)
    std::process::exit(code);
}
