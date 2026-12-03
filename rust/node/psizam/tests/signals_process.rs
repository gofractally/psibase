//! A signal sent to the process (`kill`), with a handler, while an engine
//! exists. Run by itself as a process (`harness = false`), because which
//! thread the kernel gives such a signal to depends on every thread's mask.
//!
//! On macOS wasmtime catches traps on a thread of its own that waits on a
//! Mach port. If a Unix signal with a handler is delivered to that thread,
//! its wait returns MACH_RCV_INTERRUPTED and wasmtime aborts the process
//! (gofractally/psizam#9); nothing needs to be trapping. The node handles
//! SIGINT and SIGTERM, so `psizam::engine` makes its engines with every signal
//! blocked on the creating thread, which the engine's thread inherits
//! (`runtime::with_signals_blocked`). Here: every thread of the test blocks
//! SIGUSR1 after the engine is made, so the engine's own threads are the
//! only ones the kernel could choose if they did not block it too.

use psizam::admission::{admit_with, Scope, VmOptions};
use psizam::engine::{EngineOptions, FloatProfile, InstanceLimits, Runtime, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

extern "C" {
    fn signal(signal: i32, handler: extern "C" fn(i32)) -> usize;
    fn kill(pid: i32, signal: i32) -> i32;
    fn getpid() -> i32;
    fn sigemptyset(set: *mut [u64; 16]) -> i32;
    fn sigaddset(set: *mut [u64; 16], signal: i32) -> i32;
    fn pthread_sigmask(how: i32, set: *const [u64; 16], old: *mut [u64; 16]) -> i32;
}

#[cfg(target_os = "macos")]
const SIGUSR1: i32 = 30;
#[cfg(not(target_os = "macos"))]
const SIGUSR1: i32 = 10;
#[cfg(target_os = "macos")]
const SIG_BLOCK: i32 = 1;
#[cfg(not(target_os = "macos"))]
const SIG_BLOCK: i32 = 0;

static HANDLED: AtomicUsize = AtomicUsize::new(0);

extern "C" fn on_signal(_: i32) {
    HANDLED.fetch_add(1, Ordering::Relaxed);
}

fn main() {
    unsafe { signal(SIGUSR1, on_signal) };

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/memory.wat");
    let wasm = wat::parse_file(&path).unwrap();
    let costs = admit_with(&wasm, &VmOptions::default(), 0, Scope::Module)
        .unwrap()
        .costs;
    let runtime =
        Runtime::<()>::new(EngineOptions::unpooled(FloatProfile::Strict, false), &[]).unwrap();
    let module = runtime
        .engine()
        .compile_metered(&wasm, &costs, None)
        .unwrap();
    let mut instance = runtime
        .instantiate(&module, (), InstanceLimits::of(&VmOptions::default()))
        .unwrap();
    instance.init_without_start(1 << 20).unwrap();
    // One trap, so that whatever the engine starts lazily has started.
    assert!(instance
        .call_dynamic("load32", &[Value::I32(0x7fff_0000)])
        .is_err());

    // From here this thread, and the sender it starts, block the signal.
    unsafe {
        let mut set = [0u64; 16];
        sigemptyset(&mut set);
        sigaddset(&mut set, SIGUSR1);
        assert_eq!(pthread_sigmask(SIG_BLOCK, &set, std::ptr::null_mut()), 0);
    }
    let sender = std::thread::spawn(|| {
        let start = Instant::now();
        let mut sent = 0u64;
        while start.elapsed() < Duration::from_secs(5) {
            assert_eq!(unsafe { kill(getpid(), SIGUSR1) }, 0);
            sent += 1;
            std::thread::sleep(Duration::from_micros(50));
        }
        sent
    });
    let start = Instant::now();
    let mut traps = 0u64;
    while start.elapsed() < Duration::from_secs(5) {
        assert!(instance
            .call_dynamic("load32", &[Value::I32(0x7fff_0000)])
            .is_err());
        traps += 1;
    }
    let sent = sender.join().unwrap();
    println!(
        "{traps} traps, {sent} signals sent to the process, {} handled by a thread that did not block them",
        HANDLED.load(Ordering::Relaxed)
    );
    assert!(traps > 1000 && sent > 1000);
    println!("signals_process: ok");
}
