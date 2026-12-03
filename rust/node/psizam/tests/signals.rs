//! A signal the process handles, delivered to a thread that is inside a
//! wasm trap. psinode handles SIGUSR1 (log rotation), SIGINT and SIGTERM,
//! and the kernel may deliver them to any thread that does not block them.
//!
//! On macOS wasmtime catches traps through Mach exception ports by default
//! (`Config::macos_use_mach_ports`), and gofractally/psizam#9 reports a
//! process that aborted when a signal landed on a trapping thread. This
//! test is the attempt to reproduce that with the node's engine as it is
//! configured: ten seconds of traps (a fault in a guard page) under a
//! signal every 50 microseconds. It has not failed with the default; it is
//! kept so that a change of trap handling is held to it.

use psizam::admission::{admit_with, Scope, VmOptions};
use psizam::engine::{EngineOptions, FloatProfile, InstanceLimits, Runtime, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

extern "C" {
    fn pthread_self() -> usize;
    fn pthread_kill(thread: usize, signal: i32) -> i32;
    fn signal(signal: i32, handler: extern "C" fn(i32)) -> usize;
    fn kill(pid: i32, signal: i32) -> i32;
    fn getpid() -> i32;
}

#[cfg(target_os = "macos")]
const SIGUSR1: i32 = 30;
#[cfg(not(target_os = "macos"))]
const SIGUSR1: i32 = 10;

static HANDLED: AtomicUsize = AtomicUsize::new(0);
static DONE: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: i32) {
    HANDLED.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn a_handled_signal_on_a_trapping_thread_does_not_end_the_process() {
    unsafe { signal(SIGUSR1, on_signal) };

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/memory.wat");
    let wasm = wat::parse_file(&path).unwrap();
    let costs = admit_with(&wasm, &VmOptions::default(), 0, Scope::Module)
        .unwrap()
        .costs;

    let (send, receive) = mpsc::channel();
    let trapping = std::thread::spawn(move || {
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
        send.send(unsafe { pthread_self() }).unwrap();
        let start = Instant::now();
        let mut traps = 0u64;
        while start.elapsed() < Duration::from_secs(10) {
            // A load beyond the memory: a fault in a guard page, which is
            // the trap that arrives as a hardware exception.
            assert!(instance
                .call_dynamic("load32", &[Value::I32(0x7fff_0000)])
                .is_err());
            traps += 1;
        }
        DONE.store(true, Ordering::Relaxed);
        traps
    });
    let thread = receive.recv().unwrap();
    let mut sent = 0u64;
    while !DONE.load(Ordering::Relaxed) {
        // One to the trapping thread, one to the process: the kernel gives
        // the second to any thread that does not block it, which includes
        // a thread the engine made for itself.
        assert_eq!(unsafe { pthread_kill(thread, SIGUSR1) }, 0);
        assert_eq!(unsafe { kill(getpid(), SIGUSR1) }, 0);
        sent += 2;
        std::thread::sleep(Duration::from_micros(50));
    }
    let traps = trapping.join().unwrap();
    println!(
        "{traps} traps, {sent} signals sent, {} handled",
        HANDLED.load(Ordering::Relaxed)
    );
    assert!(traps > 1000 && sent > 1000);
}
