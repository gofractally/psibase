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
/// With `TRACING`: every allocation that has not been freed, by address:
/// its site and size (what is still here at the end of a window is what
/// the window's connections hold).
static LIVE: Mutex<Option<HashMap<usize, (String, usize)>>> = Mutex::new(None);
static TRACK_LIVE: AtomicBool = AtomicBool::new(false);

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

fn forget(ptr: *mut u8) {
    if !TRACK_LIVE.load(Ordering::Relaxed) || IN_TRACE.with(|t| t.replace(true)) {
        return;
    }
    if let Ok(mut live) = LIVE.lock() {
        if let Some(live) = live.as_mut() {
            live.remove(&(ptr as usize));
        }
    }
    IN_TRACE.with(|t| t.set(false));
}

fn site(ptr: *mut u8, size: usize) {
    if !TRACING.load(Ordering::Relaxed)
        || NOT_TRACED.with(|n| n.get())
        || IN_TRACE.with(|t| t.replace(true))
    {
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
        if line.starts_with("at ")
            || symbol.contains("alloc::")
            || symbol.contains("Counting")
            || symbol.contains("backtrace")
        {
            continue;
        }
        let bare = symbol.trim_start_matches(['<', '&', '(', '[', '*']);
        let bare = bare
            .strip_prefix("mut ")
            .or(bare.strip_prefix("dyn "))
            .unwrap_or(bare);
        if [
            "psinode_",
            "psibase",
            "psio",
            "wasmtime",
            "psitri",
            "tokio",
            "httparse",
            "serde_json",
            "hashbrown",
            "bytes",
        ]
        .iter()
        .any(|c| bare.starts_with(c))
        {
            found = Some(symbol.to_string());
            break;
        }
    }
    let key = found.unwrap_or_else(|| "(elsewhere)".to_string());
    if TRACK_LIVE.load(Ordering::Relaxed) {
        if let Ok(mut live) = LIVE.lock() {
            live.get_or_insert_with(HashMap::new)
                .insert(ptr as usize, (key, size));
        }
    } else if let Ok(mut sites) = SITES.lock() {
        *sites
            .get_or_insert_with(HashMap::new)
            .entry(key)
            .or_insert(0) += 1;
    }
    IN_TRACE.with(|t| t.set(false));
}

// SAFETY: every call is passed to the system allocator unchanged; the
// counters are atomics and thread-locals without destructors.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let s = &COUNTS[slot()];
        s.allocations.fetch_add(1, Ordering::Relaxed);
        s.live_bytes
            .fetch_add(layout.size() as i64, Ordering::Relaxed);
        // SAFETY: the caller's contract is the system allocator's.
        let ptr = unsafe { System.alloc(layout) };
        site(ptr, layout.size());
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        COUNTS[slot()]
            .live_bytes
            .fetch_sub(layout.size() as i64, Ordering::Relaxed);
        forget(ptr);
        // SAFETY: as above.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let s = &COUNTS[slot()];
        s.allocations.fetch_add(1, Ordering::Relaxed);
        s.live_bytes
            .fetch_add(new_size as i64 - layout.size() as i64, Ordering::Relaxed);
        forget(ptr);
        // SAFETY: as above.
        let ptr = unsafe { System.realloc(ptr, layout, new_size) };
        site(ptr, new_size);
        ptr
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn snapshot() -> Vec<(u64, i64)> {
    COUNTS
        .iter()
        .map(|s| {
            (
                s.allocations.load(Ordering::Relaxed),
                s.live_bytes.load(Ordering::Relaxed),
            )
        })
        .collect()
}

/// `count` keep-alive requests on one connection, replies read into a
/// buffer that is not reallocated. What every thread but this one
/// allocated: (slot, allocations, change of bytes allocated minus freed).
fn window(
    node: &TestNode,
    stream: &mut std::os::unix::net::UnixStream,
    count: u64,
) -> Vec<(usize, u64, i64)> {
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

/// The tests of this file count what other threads allocate: one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Bytes allocated and not freed, by every thread but this one.
fn held_by_others() -> i64 {
    let mine = slot();
    snapshot()
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != mine)
        .map(|(_, s)| s.1)
        .sum()
}

/// Plan T32, requirement 5: what a connection that is doing nothing holds
/// in user space. (The kernel's socket buffers are not in this number;
/// `NOTES.md` has the resident memory of the node at 2,000 and 100,000
/// sockets.)
#[test]
fn an_idle_connection_holds_a_small_fixed_amount() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    NOT_TRACED.with(|n| n.set(true));
    let Some(node) = TestNode::start(
        "idle",
        Setup {
            args: &["--query-inline-budget", "30000000"],
            service_threads: Some(1),
            ..Setup::default()
        },
    ) else {
        return;
    };
    const N: usize = 400;
    let request = get("x-admin", "/common/rootdomain");
    let settle = || std::thread::sleep(std::time::Duration::from_millis(400));
    // Warm-up: the same number of connections once, so that the thread's
    // table, its buffer pool and tokio's own slabs have their size.
    let open = |count: usize| -> Vec<std::os::unix::net::UnixStream> {
        (0..count)
            .map(|_| {
                let mut stream = node.connect();
                stream.write_all(&request).unwrap();
                assert_eq!(read_reply(&mut stream).unwrap().status, 200);
                stream
            })
            .collect()
    };
    drop(open(N));
    node.eventually("the warm-up connections are closed", || {
        node.stats.open.load(Ordering::Relaxed) == 0
    });
    settle();
    let before = held_by_others();
    let connections = open(N);
    settle();
    let held = held_by_others() - before;
    let per_connection = held as f64 / N as f64;
    println!(
        "an idle keep-alive HTTP connection holds {per_connection:.0} bytes ({held} bytes for {N})"
    );
    drop(connections);
    node.eventually("the connections are closed", || {
        node.stats.open.load(Ordering::Relaxed) == 0
    });
    settle();
    let after = held_by_others() - before;
    println!("after they closed: {after} bytes more than before they were opened");
    // No read buffer (16 kB before phase 2), no timer entry: the task,
    // the stream's registration and its entry in the thread's table.
    assert!(
        per_connection < IDLE_HTTP_BYTES,
        "{per_connection} bytes per idle connection"
    );
    assert!(
        after < 16 * 1024,
        "{after} bytes kept after {N} connections closed"
    );
}

/// The ceiling of the test above: the measured amount and a margin.
const IDLE_HTTP_BYTES: f64 = 2048.0;

/// The same for a WebSocket a service holds (the echo service of the C++
/// test packages, installed as `tests/websocket.rs` installs it). Here
/// the node thread holds part of it: the socket object, its place in the
/// socket set, and the channel to the connection.
#[test]
fn an_idle_websocket_holds_a_small_fixed_amount() {
    use std::io::Read;
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    NOT_TRACED.with(|n| n.set(true));
    let Some(package) = support::prefix()
        .map(|p| p.join("test-packages/WSEcho.psi"))
        .filter(|p| p.exists())
    else {
        support::missing(
            "no test-packages/WSEcho.psi; PSINODE_CPP_BUILD (or PSINODE_HTTP_PREFIX) must name a C++ build directory with test-packages/",
        );
        return;
    };
    let Some(node) = TestNode::start(
        "idle-ws",
        Setup {
            service_threads: Some(1),
            ..Setup::default()
        },
    ) else {
        return;
    };
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&package).unwrap()).unwrap();
    let mut read = |name: &str| {
        let mut out = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        out
    };
    let code = read("service/x-echo.wasm");
    let info: serde_json::Value = serde_json::from_slice(&read("service/x-echo.json")).unwrap();
    if let Some(server) = info["server"].as_str() {
        let body = format!(r#"{{"service":"x-echo","server":"{server}"}}"#);
        let reply = node
            .exchange(&support::post(
                "x-http",
                "/register_server",
                "application/json",
                body.as_bytes(),
            ))
            .unwrap();
        assert_eq!(reply.status, 200, "{}", reply.text());
    }
    let flags: Vec<String> = info["flags"]
        .as_array()
        .map(|f| {
            f.iter()
                .map(|f| format!("{}=1", f.as_str().unwrap()))
                .collect()
        })
        .unwrap_or_default();
    let query = if flags.is_empty() {
        String::new()
    } else {
        format!("?{}", flags.join("&"))
    };
    let mut raw = format!(
        "PUT /services/x-echo{query} HTTP/1.1\r\nHost: x-admin.{}\r\nContent-Type: application/wasm\r\nContent-Length: {}\r\n\r\n",
        support::ROOT,
        code.len()
    )
    .into_bytes();
    raw.extend_from_slice(&code);
    assert_eq!(node.exchange(&raw).unwrap().status, 200);

    let open = |count: usize| -> Vec<std::os::unix::net::UnixStream> {
        (0..count)
            .map(|_| {
                let mut stream = node.connect();
                stream
                    .write_all(
                        format!(
                            "GET /echo HTTP/1.1\r\nHost: x-echo.{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
                            support::ROOT
                        )
                        .as_bytes(),
                    )
                    .unwrap();
                // The handshake reply: to the empty line.
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    head.push(byte[0]);
                }
                assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
                // One masked text message, echoed: the socket has been
                // through its whole path once.
                stream.write_all(&[0x81, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2]).unwrap();
                let mut echo = [0u8; 4];
                stream.read_exact(&mut echo).unwrap();
                assert_eq!(&echo, &[0x81, 2, b'h', b'i']);
                stream
            })
            .collect()
    };
    const N: usize = 300;
    let settle = || std::thread::sleep(std::time::Duration::from_millis(500));
    drop(open(N));
    node.eventually("the warm-up sockets are closed", || {
        node.stats.open.load(Ordering::Relaxed) == 0
    });
    node.eventually("and removed", || node.sockets() == (1, 1));
    settle();
    let before = held_by_others();
    let sockets = open(N);
    settle();
    let held = held_by_others() - before;
    let per_socket = held as f64 / N as f64;
    println!("an idle WebSocket holds {per_socket:.0} bytes ({held} bytes for {N})");
    drop(sockets);
    node.eventually("the sockets are closed", || {
        node.stats.open.load(Ordering::Relaxed) == 0
    });
    node.eventually("and removed", || node.sockets() == (1, 1));
    settle();
    println!(
        "after they closed: {} bytes more than before",
        held_by_others() - before
    );
    // Where it is: every allocation of 20 more sockets that is still
    // there while they are idle.
    TRACK_LIVE.store(true, Ordering::SeqCst);
    TRACING.store(true, Ordering::SeqCst);
    let traced = open(20);
    settle();
    TRACING.store(false, Ordering::SeqCst);
    let live = LIVE.lock().unwrap().take().unwrap_or_default();
    TRACK_LIVE.store(false, Ordering::SeqCst);
    let mut by_site: HashMap<String, (usize, usize)> = HashMap::new();
    for (site, size) in live.into_values() {
        let entry = by_site.entry(site).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += size;
    }
    let mut by_site: Vec<_> = by_site.into_iter().collect();
    by_site.sort_by_key(|site| std::cmp::Reverse(site.1 .1));
    println!("held per idle WebSocket, by the site that allocated it (bytes, allocations; over 20 sockets):");
    for (site, (count, bytes)) in &by_site {
        println!(
            "  {:8.0} {:6.2}  {site}",
            *bytes as f64 / 20.0,
            *count as f64 / 20.0
        );
    }
    drop(traced);
    assert!(
        per_socket < IDLE_WEBSOCKET_BYTES,
        "{per_socket} bytes per idle WebSocket"
    );
}

/// Measured, with a margin. (Before phase 2: about 133,000, of which
/// 131,072 were the library's read buffer.) 3,083 measured since `session`
/// and `nativeSession` are in process memory (gofractally/psibase#2277):
/// about 250 bytes of it are the socket's rows there (its `SocketRow` and
/// x-http's row for it: keys, values and the map's nodes), which were
/// pages of the store's file before and are counted here now.
const IDLE_WEBSOCKET_BYTES: f64 = 3584.0;

#[test]
fn an_inline_query_allocates_a_bounded_number_of_times_and_nothing_accumulates() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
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
    // Usage metering is on, as in a node: what the meter counted for these
    // requests, and how often anything took its mutex.
    let usage = |node: &TestNode| {
        node.on_node(|node| {
            let meter = node
                .system
                .usage
                .borrow()
                .clone()
                .expect("the test node has a meter");
            let requests: Vec<(String, u64, u64)> = meter
                .rows()
                .into_iter()
                .filter(|row| row.total.requests != 0)
                .map(|row| {
                    (
                        format!("{}:{}", row.kind, row.id),
                        row.total.requests,
                        row.total.requestNs,
                    )
                })
                .collect();
            (meter.lookups(), requests)
        })
    };
    let (lookups_before, counted_before) = usage(&node);
    let first = window(&node, &mut stream, N);
    let second = window(&node, &mut stream, N);
    let (lookups_after, counted_after) = usage(&node);
    println!(
        "usage meter: {} lookups under its mutex in 20,000 requests",
        lookups_after - lookups_before
    );
    println!("  counted before: {counted_before:?}");
    println!("  counted after:  {counted_after:?}");
    // No request took the meter's mutex: the connection keeps its record
    // and the thread keeps the record of the host x-http named.
    assert_eq!(lookups_after, lookups_before);
    // Every request was counted, against the connection (kind 0,
    // `local:unix`) and against the host it asked (kind 5), with its time.
    for kind in ["0:", "5:"] {
        let of = |rows: &[(String, u64, u64)]| {
            rows.iter()
                .find(|row| row.0.starts_with(kind))
                .map_or((0, 0), |row| (row.1, row.2))
        };
        assert_eq!(
            of(&counted_after).0 - of(&counted_before).0,
            2 * N,
            "{kind} {counted_after:?}"
        );
        assert!(
            of(&counted_after).1 > of(&counted_before).1,
            "{kind} {counted_after:?}"
        );
    }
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
    assert!(
        per(&second) <= per(&first) + 0.05,
        "{} then {}",
        per(&first),
        per(&second)
    );
    assert!(
        kept(&second).abs() < 64 * 1024,
        "{} bytes kept over 10,000 requests",
        kept(&second)
    );
    // The ceiling: see the module documentation.
    assert!(
        per(&second) < CEILING,
        "{} allocations per request",
        per(&second)
    );
    // All of it inline, none through the node thread.
    let sum = |field: fn(&psinode_http::threads::ThreadStats) -> &AtomicU64| node.status.sum(field);
    assert_eq!(
        sum(|s| &s.effects) + sum(|s| &s.to_node) + sum(|s| &s.to_worker),
        0
    );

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

/// gofractally/psibase#2396: what the health record's counters cost where
/// they are written.
///
/// * The node thread's (a block applied, the head, the peers, the
///   WebSockets): 100,000 rounds of every call allocate nothing. They take
///   no lock either: `counters.rs` is loads and stores of atomics in the
///   thread's own block, which this test cannot count but a reader can see.
/// * The service threads' (a request answered and its time, in
///   `server.rs`): they are in the path the test above counts, which
///   measures 452.00 allocations per request with them, the number
///   recorded in `NOTES.md` before they existed; and its meter check finds
///   no lookup under the meter's mutex.
#[test]
fn the_health_counters_allocate_nothing() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let counters = psinode_native::health::counters::NodeCounters::new();
    let mine = slot();
    let before = COUNTS[mine].allocations.load(Ordering::Relaxed);
    for n in 0..100_000u32 {
        counters.block_applied(n, n as u64 % 977, 4096, 3);
        counters.set_head(true, n, 1_800_000_000 + n, n.saturating_sub(2));
        counters.set_peers(n as usize % 5);
        counters.set_websockets(n as usize % 7);
        if n % 1000 == 0 {
            // (the sampler's read, here on the same thread)
            std::hint::black_box(counters.sample());
        }
    }
    let after = COUNTS[mine].allocations.load(Ordering::Relaxed);
    assert_eq!(
        after - before,
        0,
        "allocations in 100,000 rounds of the node thread's counters"
    );
    let totals = counters.sample();
    assert_eq!(
        (totals.blocks_applied, totals.transactions_applied),
        (100_000, 300_000)
    );
}
