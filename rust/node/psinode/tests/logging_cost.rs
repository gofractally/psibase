//! What a log record costs the thread that makes it (the rule of
//! gofractally/psibase#2401: "each of these logs consumes resources and
//! thus needs to be justified"; `LOGGING.md`, "What a record costs").
//!
//! * A record no logger and no stream reader wants is not formatted, takes
//!   no lock and allocates nothing: counted here with a global allocator
//!   that counts per thread, and a value whose `Display` counts.
//! * A record somebody wants is formatted once for each that wants it.
//! * The loggers can be replaced, and a reader of the stream can come and
//!   go, while other threads log.
//!
//! The process's logger is one, so this is one test.

use psinode_config::log::config::Config;
use psinode_config::log::stream::Sent;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

// SAFETY: every call is passed to the system allocator unchanged; the
// counter is a thread-local `Cell` with no destructor.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations() -> u64 {
    ALLOCATIONS.with(|count| count.get())
}

/// Counts how often it is formatted
struct Text<'a>(&'a AtomicUsize);

impl std::fmt::Display for Text<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fetch_add(1, Ordering::SeqCst);
        f.write_str("text")
    }
}

fn read(path: std::path::PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn a_record_nobody_wants_costs_nothing() {
    let dir = std::env::temp_dir().join(format!("psinode-rs-logs-cost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    let config =
        |options: &[(&str, &str)]| Config::from_options(options.iter().copied(), &dir).unwrap();
    let formatted = AtomicUsize::new(0);

    // The stock filter, to a file
    let stock = config(&[
        ("logger.f.filename", "node.log"),
        ("logger.f.filter", "Severity >= info"),
        ("logger.f.format", "[{Severity}]{?: [{Channel}]}: {Message}"),
        ("logger.f.type", "file"),
    ]);
    psinode::logging::configure(&stock, &dir).unwrap();
    assert_eq!(psinode::logging::root(), dir);

    // Warm up (the thread's first record reads the loggers)
    log::info!(target: "chain", "warm {}", Text(&formatted));
    assert_eq!(formatted.swap(0, Ordering::SeqCst), 1);

    // 100,000 records below the filter: no text, no allocation
    let before = allocations();
    for i in 0..100_000u32 {
        log::debug!(target: "chain", "block {i} {}", Text(&formatted));
        log::debug!(target: "block", "{}", Text(&formatted));
        log::trace!(target: "p2p", "{}", Text(&formatted));
        // (another crate's module path as the target: only warnings pass)
        log::info!(target: "cranelift::something", "{}", Text(&formatted));
    }
    assert!(!psinode::logging::wants(
        "chain",
        psinode_config::log::Level::Debug
    ));
    assert_eq!(
        allocations() - before,
        0,
        "allocations for records nobody wants"
    );
    assert_eq!(
        formatted.load(Ordering::SeqCst),
        0,
        "records nobody wants were formatted"
    );

    // A filter on a channel: the other channels cost nothing either, at
    // any severity
    let http_only = config(&[
        ("logger.f.filename", "node.log"),
        ("logger.f.filter", "Channel = http"),
        ("logger.f.format", "[{Severity}]{?: [{Channel}]}: {Message}"),
        ("logger.f.type", "file"),
    ]);
    psinode::logging::reload(&http_only).unwrap();
    let before = allocations();
    for _ in 0..100_000u32 {
        log::error!(target: "chain", "{}", Text(&formatted));
        log::warn!(target: "psinode", "{}", Text(&formatted));
    }
    psinode::logging::emit_record(psinode_config::log::Level::Critical, "chain", "not wanted");
    assert_eq!(
        allocations() - before,
        0,
        "allocations for records of channels nobody wants"
    );
    assert_eq!(formatted.load(Ordering::SeqCst), 0);
    log::debug!(target: "http", "wanted {}", Text(&formatted));
    assert_eq!(formatted.swap(0, Ordering::SeqCst), 1);

    // A reader of the stream that wants debug records of one channel:
    // those are made, for it alone; the file's filter still holds
    psinode::logging::reload(&stock).unwrap();
    let woken = Arc::new(AtomicUsize::new(0));
    let wake = woken.clone();
    psinode::logging::stream_open(
        41,
        Box::new(move || {
            wake.fetch_add(1, Ordering::SeqCst);
        }),
    );
    psinode::logging::stream_configure(
        41,
        r#"{"filter":"Channel = consensus","format":"{Severity} {Message}"}"#,
    )
    .unwrap();
    assert!(psinode::logging::wants(
        "consensus",
        psinode_config::log::Level::Debug
    ));
    log::debug!(target: "consensus", "for the reader {}", Text(&formatted));
    log::debug!(target: "chain", "for nobody {}", Text(&formatted));
    assert_eq!(formatted.swap(0, Ordering::SeqCst), 1);
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    let mut got = Vec::new();
    let taken = psinode::logging::stream_deliver(&mut |socket, frame| {
        got.push((socket, String::from_utf8(frame.to_vec()).unwrap()));
        Sent::Yes
    });
    assert_eq!(taken, 1);
    assert_eq!(got, [(41, "debug for the reader text".to_string())]);
    // A configuration that is refused: the reason, for the close frame
    let refused =
        psinode::logging::stream_configure(41, r#"{"filter":"Severity >="}"#).unwrap_err();
    assert!(!refused.0.is_empty());
    psinode::logging::stream_close(41);
    assert!(!psinode::logging::wants(
        "consensus",
        psinode_config::log::Level::Debug
    ));

    // The attributes of the node's own records, as the stock format and
    // the JSON format write them
    let all = config(&[
        ("logger.f.filename", "node.log"),
        ("logger.f.format", "{Severity}{?: [{Service}]}{?: [{RemoteEndpoint}]}{?: peer {PeerId}}: {Message}{?: {TransactionId}}{?: {BlockId}}"),
        ("logger.f.type", "file"),
        ("logger.j.filename", "node.json"),
        ("logger.j.filter", "Service or TransactionId or RemoteEndpoint"),
        ("logger.j.format", "{Json}"),
        ("logger.j.type", "file"),
    ]);
    psinode::logging::reload(&all).unwrap();
    std::fs::write(dir.join("node.log"), "").unwrap();
    let id = "5A".repeat(32);
    psinode::logging::set_peer_endpoint(77, "127.0.0.1:9000");
    log::info!(target: "p2p", "[peer 77] Connected");
    log::info!(target: "chain", "Transaction failed: too big {id}");
    log::info!(target: "block", "block 3 {id}: Accepted block");
    psinode::logging::emit_record(
        psinode_config::log::Level::Warning,
        psinode::logging::GENERIC,
        "[x-admin] from a service",
    );
    psinode::logging::notice(psinode::logging::GENERIC, "a notice");
    psinode::logging::forget_peer(77);
    assert_eq!(
        read(dir.join("node.log")),
        format!(
            "info [127.0.0.1:9000] peer 77: Connected\n\
             info: Transaction failed: too big {id}\n\
             info: Accepted block {id}\n\
             warning [x-admin]: from a service\n\
             notice: a notice\n"
        )
    );
    let json: Vec<serde_json::Value> = read(dir.join("node.json"))
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(json.len(), 3);
    assert_eq!(json[0]["RemoteEndpoint"], "127.0.0.1:9000");
    assert_eq!(json[1]["TransactionId"], id.as_str());
    assert_eq!(json[2]["Message"], "from a service");

    // Replacing the loggers while four threads log: nothing is lost,
    // nothing is written twice
    let (a, b) = (
        config(&[
            ("logger.f.filename", "a.log"),
            ("logger.f.format", "{Message}"),
            ("logger.f.type", "file"),
        ]),
        config(&[
            ("logger.f.filename", "b.log"),
            ("logger.f.format", "{Message}"),
            ("logger.f.type", "file"),
        ]),
    );
    psinode::logging::reload(&a).unwrap();
    std::thread::scope(|scope| {
        for t in 0..4 {
            scope.spawn(move || {
                for i in 0..500 {
                    log::info!(target: "chain", "{t}-{i}");
                }
            });
        }
        for i in 0..50 {
            psinode::logging::reload(if i % 2 == 0 { &b } else { &a }).unwrap();
        }
    });
    assert_eq!(psinode::logging::current().sinks.len(), 1);
    psinode::logging::shutdown();
    let mut lines: Vec<String> = [read(dir.join("a.log")), read(dir.join("b.log"))]
        .iter()
        .flat_map(|text| text.lines().map(String::from).collect::<Vec<_>>())
        .collect();
    lines.sort();
    let mut expected: Vec<String> = (0..4)
        .flat_map(|t| (0..500).map(move |i| format!("{t}-{i}")))
        .collect();
    expected.sort();
    assert_eq!(lines, expected);

    // Stopped: nothing is wanted, nothing is made
    log::error!(target: "chain", "{}", Text(&formatted));
    assert_eq!(formatted.load(Ordering::SeqCst), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
