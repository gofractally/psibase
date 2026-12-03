//! Plan T32, phase 2: what a query that is answered on its service thread
//! allocates, counted by a global allocator with a counter per thread.
//!
//! The requirement was "nothing after warm-up, or every site listed with
//! its count and the count not growing". The count is not zero (the wasm
//! call, the request and reply objects, the contexts of a run all
//! allocate; `NOTES.md`, "Phase 2 as built", has the list this test
//! prints), so the test holds the node to the second form:
//!
//! * the allocations per request of a second window of 10,000 requests are
//!   not more than those of the first (nothing accumulates: every
//!   allocation of a request is freed, and no per-request state grows);
//! * the live bytes of the serving threads do not grow between the two
//!   windows either;
//! * no thread but the one that owns the connection allocates for these
//!   requests (the node thread, the acceptor, the workers and the budget
//!   clock do nothing for an inline query);
//! * the count per request is under a ceiling that is the measured count
//!   with a margin, so that a change which adds allocations to the path
//!   fails here and has to be looked at.
//!
//! Then it prints the sites: for 30 more requests every allocation of the
//! serving thread is attributed to the nearest frame in this workspace or
//! in the engine (a backtrace per allocation, which is why only 30).
//!
//! The allocator is the one `unsafe impl` outside the lock-free
//! structures: a test cannot count allocations any other way.

mod support;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use support::{get, read_reply, Setup, TestNode};

const SLOTS: usize = 128;

#[repr(align(128))]
struct Slot {
    allocations: AtomicU64,
    live_bytes: AtomicI64,
}

#[allow(clippy::declare_interior_mutable_const)]
const EMPTY: Slot = Slot {
    allocations: AtomicU64::new(0),
    live_bytes: AtomicI64::new(0),
};
static COUNTS: [Slot; SLOTS] = [EMPTY; SLOTS];
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);
static TRACING: AtomicBool = AtomicBool::new(false);
static SITES: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

thread_local! {
    static SLOT: Cell<usize> = const { Cell::new(usize::MAX) };
    static IN_TRACE: Cell<bool> = const { Cell::new(false) };
    static NOT_TRACED: Cell<bool> = const { Cell::new(false) };
}

fn slot() -> usize {
    SLOT.with(|s| {
        if s.get() == usize::MAX {
            s.set(NEXT_SLOT.fetch_add(1, Ordering::Relaxed).min(SLOTS - 1));
        }
        s.get()
    })
}

struct Counting;

fn site() {
    if !TRACING.load(Ordering::Relaxed) || NOT_TRACED.with(|n| n.get()) || IN_TRACE.with(|t| t.replace(true)) {
        return;
    }
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    // The nearest frame that is the node's or the engine's.
    let mut found = None;
    for line in trace.lines() {
        let line = line.trim_start();
        let Some((_, symbol)) = line.split_once(": ") else {
            continue;
        };
        if line.starts_with("at ") || symbol.contains("alloc::") || symbol.contains("Counting") || symbol.contains("backtrace") {
            continue;
        }
        let bare = symbol.trim_start_matches(['<', '&', '(', '[', '*']);
        let bare = bare.strip_prefix("mut ").or(bare.strip_prefix("dyn ")).unwrap_or(bare);
        if ["psinode_", "psibase", "psio", "wasmtime", "psitri", "tokio", "httparse", "serde_json", "hashbrown", "bytes"]
            .iter()
            .any(|c| bare.starts_with(c))
        {
            found = Some(symbol.to_string());
            break;
        }
    }
    let key = found.unwrap_or_else(|| "(elsewhere)".to_string());
    if let Ok(mut sites) = SITES.lock() {
        *sites.get_or_insert_with(HashMap::new).entry(key).or_insert(0) += 1;
    }
    IN_TRACE.with(|t| t.set(false));
}

// SAFETY: every call is passed to the system allocator unchanged; the
// counters are atomics and thread-locals without destructors.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let s = &COUNTS[slot()];
        s.allocations.fetch_add(1, Ordering::Relaxed);
        s.live_bytes.fetch_add(layout.size() as i64, Ordering::Relaxed);
        site();
        // SAFETY: the caller's contract is the system allocator's.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        COUNTS[slot()].live_bytes.fetch_sub(layout.size() as i64, Ordering::Relaxed);
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let s = &COUNTS[slot()];
        s.allocations.fetch_add(1, Ordering::Relaxed);
        s.live_bytes
            .fetch_add(new_size as i64 - layout.size() as i64, Ordering::Relaxed);
        site();
        // SAFETY: as above.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn snapshot() -> Vec<(u64, i64)> {
    COUNTS
        .iter()
        .map(|s| (s.allocations.load(Ordering::Relaxed), s.live_bytes.load(Ordering::Relaxed)))
        .collect()
}

/// `count` keep-alive requests on one connection, replies read into a
/// buffer that is not reallocated. What every thread but this one
/// allocated: (slot, allocations, change of bytes allocated minus freed).
fn window(node: &TestNode, stream: &mut std::os::unix::net::UnixStream, count: u64) -> Vec<(usize, u64, i64)> {
    let request = get("x-admin", "/common/rootdomain");
    let mine = slot();
    let before = snapshot();
    for _ in 0..count {
        stream.write_all(&request).unwrap();
        let reply = read_reply(stream).unwrap();
        assert_eq!(reply.status, 200);
    }
    let _ = node;
    let after = snapshot();
    (0..SLOTS)
        .filter(|i| *i != mine)
        .map(|i| (i, after[i].0 - before[i].0, after[i].1 - before[i].1))
        .filter(|(_, allocations, _)| *allocations != 0)
        .collect()
}

#[test]
fn an_inline_query_allocates_a_bounded_number_of_times_and_nothing_accumulates() {
    NOT_TRACED.with(|n| n.set(true));
    let Some(node) = TestNode::start(
        "alloc",
        Setup {
            args: &["--query-inline-budget", "30000000"],
            service_threads: Some(1),
            ..Setup::default()
        },
    ) else {
        return;
    };
    const N: u64 = 10_000;
    let mut stream = node.connect();
    // Warm-up: the modules, the pools, the buffers.
    window(&node, &mut stream, 500);
    let first = window(&node, &mut stream, N);
    let second = window(&node, &mut stream, N);
    println!("allocations of 10,000 keep-alive GETs, by thread (slot, allocations, bytes kept):");
    println!("  first window:  {first:?}");
    println!("  second window: {second:?}");
    // Of the thread that serves (the others are not per request, below).
    let per = |w: &[(usize, u64, i64)]| w.iter().map(|x| x.1).max().unwrap_or(0) as f64 / N as f64;
    let kept = |w: &[(usize, u64, i64)]| w.iter().map(|x| x.2).sum::<i64>();
    println!(
        "  per request: {:.2} then {:.2}; bytes kept per request: {:.2} then {:.2}",
        per(&first),
        per(&second),
        kept(&first) as f64 / N as f64,
        kept(&second) as f64 / N as f64
    );
    // One thread serves: the one that owns the connection. Another thread
    // may allocate a handful of times in 10,000 requests (a timer), not
    // per request.
    // (The node thread's own loop allocates when its timer looks at the
    // run queue, a few hundred times a second whatever the requests.)
    let serving = |w: &[(usize, u64, i64)]| w.iter().filter(|x| x.1 >= 10 * N).count();
    assert_eq!(serving(&first), 1, "{first:?}");
    assert_eq!(serving(&second), 1, "{second:?}");
    // Nothing accumulates: not in count, not in bytes.
    assert!(per(&second) <= per(&first) + 0.05, "{} then {}", per(&first), per(&second));
    assert!(kept(&second).abs() < 64 * 1024, "{} bytes kept over 10,000 requests", kept(&second));
    // The ceiling: see the module documentation.
    assert!(per(&second) < CEILING, "{} allocations per request", per(&second));
    // All of it inline, none through the node thread.
    let sum = |field: fn(&psinode_http::threads::ThreadStats) -> &AtomicU64| node.status.sum(field);
    assert_eq!(sum(|s| &s.needs_node) + sum(|s| &s.to_node) + sum(|s| &s.to_worker), 0);

    // The sites.
    const TRACED: u64 = 30;
    TRACING.store(true, Ordering::SeqCst);
    window(&node, &mut stream, TRACED);
    TRACING.store(false, Ordering::SeqCst);
    let sites = SITES.lock().unwrap().take().unwrap_or_default();
    let mut sites: Vec<(String, u64)> = sites.into_iter().collect();
    sites.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!("allocation sites of the serving thread, per request (over {TRACED} requests):");
    for (site, count) in &sites {
        println!("  {:8.2}  {site}", *count as f64 / TRACED as f64);
    }
}

/// Allocations per inline request above which the test fails: the count
/// measured when this was written, and a tenth more.
const CEILING: f64 = 500.0;
