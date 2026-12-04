//! The health routes on a serving node (gofractally/psibase#2396):
//! `/native/admin/health/stream` over a real WebSocket, `range` and
//! `recorder`, and the HTTP threads' counters as the sampler sums them.
//!
//! The node's sampler has the real sources (the store, the process, the
//! machine, the threads' counters) and a clock the test moves, so a record
//! is taken when the test says and no test waits for a second to pass.
//!
//! Like the other tests of this crate, these need the node-local services
//! of a C++ build (`PSINODE_CPP_BUILD`); without them they print SKIPPED.

mod support;
use psinode_http::health::{Health, SystemSources, ThreadsCell};
use psinode_native::health::record::{flags, is_valid, Record, RECORD_SIZE};
use psinode_native::health::reduce::{self, frame};
use psinode_native::health::ring::{self, Ring};
use psinode_native::health::Clock;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use support::{read_reply, Reply, Setup, TestNode, ROOT};

const CAPACITY: u32 = 600;
const T0: u64 = 1_800_000_000;

struct TestClock(AtomicU64);
impl Clock for TestClock {
    fn unix_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    fn wait_for(&self, _target_ms: u64) -> Duration {
        Duration::ZERO
    }
}

struct HealthNode {
    node: TestNode,
    clock: Arc<TestClock>,
    ring_path: PathBuf,
    second: u64,
}

/// A node whose ring is `ring_dir/health.ring` (the caller's directory, so
/// that it outlives the node).
fn start(name: &str, ring_dir: &Path, service_threads: usize) -> Option<HealthNode> {
    start_with(name, ring_dir, service_threads, &[])
}

/// The same with more of the command line.
fn start_with(
    name: &str,
    ring_dir: &Path,
    service_threads: usize,
    args: &'static [&'static str],
) -> Option<HealthNode> {
    let clock = Arc::new(TestClock(AtomicU64::new(T0 * 1000)));
    let ring_path = ring_dir.join(ring::FILE_NAME);
    let node = TestNode::start(
        name,
        Setup {
            args,
            service_threads: Some(service_threads),
            health: Some({
                let (clock, ring_path) = (clock.clone(), ring_path.clone());
                Box::new(move |database| {
                    let threads: ThreadsCell = Arc::new(OnceLock::new());
                    let sources =
                        SystemSources::new(database.health_reader(), &database.directory(), threads.clone());
                    Health::start_with(&ring_path, CAPACITY, Box::new(sources), clock, threads, database.store_sizes())
                        .unwrap()
                })
            }),
            ..Setup::default()
        },
    )?;
    Some(HealthNode {
        node,
        clock,
        ring_path,
        second: T0,
    })
}

impl HealthNode {
    fn records(&self) -> u64 {
        self.node.on_node(|node| node.config.health.as_ref().unwrap().service.stats().records)
    }
    fn subscribers(&self) -> u32 {
        self.node.on_node(|node| node.config.health.as_ref().unwrap().service.subscribers())
    }
    /// Moves the clock to the next second and waits for its record.
    fn tick(&mut self) -> Record {
        let before = self.records();
        self.second += 1;
        self.clock.0.store(self.second * 1000, Ordering::SeqCst);
        self.node.eventually("a record", || self.records() > before);
        self.record(self.second).expect("the record of the second")
    }
    fn ring(&self) -> Ring {
        Ring::open(&self.ring_path, CAPACITY, 0).unwrap().0
    }
    fn record(&self, second: u64) -> Option<Record> {
        self.ring().read(second).unwrap().map(|b| Record::decode(&b))
    }
    fn admin(&self, method: &str, target: &str, body: Option<&str>) -> Reply {
        let mut raw = format!("{method} {target} HTTP/1.1\r\nHost: x-admin.{ROOT}\r\n");
        if let Some(body) = body {
            raw.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
        }
        raw.push_str("\r\n");
        raw.push_str(body.unwrap_or(""));
        self.node.exchange(raw.as_bytes()).expect("a reply")
    }
}

struct Ws {
    stream: UnixStream,
    buf: Vec<u8>,
}

impl Ws {
    fn connect(node: &TestNode, extra_headers: &str) -> Result<Ws, Reply> {
        let mut stream = node.connect();
        stream
            .write_all(
                format!(
                    "GET /native/admin/health/stream HTTP/1.1\r\nHost: x-admin.{ROOT}\r\nUpgrade: websocket\r\n\
                     Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                     Sec-WebSocket-Version: 13\r\n{extra_headers}\r\n"
                )
                .as_bytes(),
            )
            .unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).unwrap(), 1, "the reply ended early");
            head.push(byte[0]);
        }
        let text = String::from_utf8(head.clone()).unwrap();
        if !text.starts_with("HTTP/1.1 101 ") {
            // an ordinary reply: read its body
            let mut both = std::io::Cursor::new(head).chain(stream);
            return Err(read_reply(&mut both).expect("a reply"));
        }
        // RFC 6455's example key and its accept value
        assert!(text.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"), "{text}");
        Ok(Ws {
            stream,
            buf: Vec::new(),
        })
    }
    fn need(&mut self, n: usize) -> Option<Vec<u8>> {
        let mut chunk = [0u8; 65536];
        while self.buf.len() < n {
            match self.stream.read(&mut chunk) {
                Ok(0) | Err(_) => return None,
                Ok(read) => self.buf.extend_from_slice(&chunk[..read]),
            }
        }
        Some(self.buf.drain(..n).collect())
    }
    /// One frame: its opcode and payload. `None` when the stream ends.
    fn recv(&mut self) -> Option<(u8, Vec<u8>)> {
        let head = self.need(2)?;
        assert_eq!(head[0] & 0x80, 0x80, "the node does not fragment");
        assert_eq!(head[1] & 0x80, 0, "a server frame is not masked");
        let len = match head[1] & 0x7f {
            126 => u16::from_be_bytes(self.need(2)?.try_into().unwrap()) as usize,
            127 => u64::from_be_bytes(self.need(8)?.try_into().unwrap()) as usize,
            n => n as usize,
        };
        Some((head[0] & 0x0f, self.need(len)?))
    }
    /// The next binary message of the stream.
    fn frame(&mut self) -> Vec<u8> {
        let (opcode, data) = self.recv().expect("a frame");
        assert_eq!(opcode, 2, "the stream sends binary frames only");
        data
    }
}

#[test]
fn the_stream_sends_the_backfill_the_segments_and_then_each_seconds_record() {
    let dir = tempfile::tempdir().unwrap();
    let Some(mut h) = start("health-stream", dir.path(), 2) else {
        return;
    };
    let mut written = Vec::new();
    for _ in 0..5 {
        written.push(h.tick());
    }
    assert_eq!(written[0].flags & flags::FIRST, flags::FIRST);
    // A real store behind the record.
    assert_eq!(written[4].flags & flags::NO_STORE, 0);
    assert!(written[4].store_size > 0 && written[4].segments > 0);
    assert!(written[4].sessions > 0);
    assert!(written[4].threads > 2 && written[4].cpus > 0);

    let mut ws = Ws::connect(&h.node, "").unwrap_or_else(|reply| panic!("no upgrade: {reply:?}"));
    let backfill = ws.frame();
    assert_eq!(backfill[0], frame::BACKFILL);
    assert_eq!(backfill[1..5], 5u32.to_le_bytes());
    assert_eq!(backfill.len(), 5 + 5 * RECORD_SIZE);
    for (i, bytes) in backfill[5..].chunks_exact(RECORD_SIZE).enumerate() {
        let bytes: &[u8; RECORD_SIZE] = bytes.try_into().unwrap();
        assert!(is_valid(bytes));
        assert_eq!(Record::decode(bytes), written[i], "oldest first, as they are in the file");
    }
    let segments = ws.frame();
    assert_eq!(segments[0], frame::SEGMENTS);
    assert_eq!(segments[1..5], (h.second as u32).to_le_bytes());
    let count = u32::from_le_bytes(segments[5..9].try_into().unwrap());
    assert_eq!(count, written[4].segments);
    assert_eq!(segments.len(), 9 + count as usize * 8);
    // the frame's flags agree with the record's counts of the same store
    let with = |bit: u32| {
        segments[9..].chunks_exact(8).filter(|e| u32::from_le_bytes(e[..4].try_into().unwrap()) & bit != 0).count() as u32
    };
    assert_eq!(with(16), written[4].segments_free);
    assert!(with(4) >= 1, "a segment is being written");
    h.node.eventually("the subscriber", || h.subscribers() == 1);

    // each second, the record that was written
    for _ in 0..3 {
        let record = h.tick();
        let mut live = ws.frame();
        if live[0] == frame::SEGMENTS {
            // (the first sample after a subscriber came sends the segments to all)
            live = ws.frame();
        }
        assert_eq!((live[0], live.len()), (frame::RECORD, 1 + RECORD_SIZE));
        assert_eq!(Record::decode(live[1..].try_into().unwrap()), record);
        assert!(record.websockets >= 1, "the subscriber itself is a WebSocket");
        assert!(record.http_connections >= 1);
    }

    // the recorder is turned off: a notice, and no more records
    let reply = h.admin("PUT", "/native/admin/health/recorder", Some(r#"{"enabled":false}"#));
    assert_eq!((reply.status, reply.text().as_str()), (200, r#"{"enabled":false}"#));
    let mut notice = ws.frame();
    if notice[0] == frame::SEGMENTS {
        notice = ws.frame();
    }
    assert_eq!(notice, b"\x04recorder off");
    let before = h.records();
    h.second += 5;
    h.clock.0.store(h.second * 1000, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(h.records(), before);
    // one who connects now gets the history and the notice
    let mut late = Ws::connect(&h.node, "").unwrap_or_else(|reply| panic!("no upgrade: {reply:?}"));
    let backfill = late.frame();
    assert_eq!((backfill[0], backfill[1..5].to_vec()), (frame::BACKFILL, 8u32.to_le_bytes().to_vec()));
    assert_eq!(late.frame(), b"\x04recorder off");
    // on again: records, to both
    let reply = h.admin("PUT", "/native/admin/health/recorder", Some(r#"{"enabled":true}"#));
    assert_eq!(reply.status, 200);
    h.node.eventually("the setting", || h.ring().enabled().unwrap());
    let record = h.tick();
    assert_eq!(record.flags & flags::WAS_OFF, flags::WAS_OFF);
    for ws in [&mut ws, &mut late] {
        let mut live = ws.frame();
        if live[0] == frame::SEGMENTS {
            live = ws.frame();
        }
        assert_eq!(Record::decode(live[1..].try_into().unwrap()), record);
    }

    // a client that closes is forgotten
    drop(late);
    h.tick();
    h.tick();
    h.node.eventually("one subscriber left", || h.subscribers() == 1);

    // the upgrade is an admin request of the same origin: a page of another origin is refused
    let refused = Ws::connect(&h.node, "Origin: https://evil.example\r\n").err().expect("refused");
    assert_eq!(refused.status, 400);
    // and without an upgrade it is not a stream
    let plain = h.admin("GET", "/native/admin/health/stream", None);
    assert_eq!(plain.status, 400);
}

/// The node's send buffer for the test below, as small as a system takes
/// (Linux doubles the number and has a floor of a few kB). The rule under
/// test is about the node's own queue: frames wait there only once the
/// kernel takes no more, and with the default buffer a Linux kernel takes
/// the whole backfill of this test (as a 1 MiB buffer does on macOS: the
/// client is then not behind as far as the node can tell).
const SLOW_ARGS: &[&str] = &["--connection-send-buffer", "4096"];

#[test]
fn a_client_that_does_not_read_is_closed_and_the_sampler_does_not_wait() {
    let dir = tempfile::tempdir().unwrap();
    let Some(mut h) = start_with("health-slow", dir.path(), 2, SLOW_ARGS) else {
        return;
    };
    // 300 seconds of history: a backfill of 115 kB, more than a socket's buffers hold
    for _ in 0..300 {
        h.tick();
    }
    h.node.on_node(|node| node.config.health.as_ref().unwrap().set_stream_idle_ms(200));
    let mut slow = Ws::connect(&h.node, "").unwrap_or_else(|reply| panic!("no upgrade: {reply:?}"));
    let mut reader = Ws::connect(&h.node, "").unwrap_or_else(|reply| panic!("no upgrade: {reply:?}"));
    assert_eq!(reader.frame()[0], frame::BACKFILL);
    assert_eq!(reader.frame()[0], frame::SEGMENTS);
    h.node.eventually("two subscribers", || h.subscribers() == 2);
    // `slow` reads nothing. Its backfill cannot be written; after the
    // limit the next frame is refused and the socket closed.
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    h.tick();
    h.node.eventually("the slow one is forgotten", || h.subscribers() == 1);
    assert!(started.elapsed() < Duration::from_secs(2), "the sampler did not wait for it");
    // the sampler and the client that reads go on
    let record = h.tick();
    loop {
        let live = reader.frame();
        if live[0] == frame::RECORD && Record::decode(live[1..].try_into().unwrap()) == record {
            break;
        }
    }
    // The slow client's connection ends. What it gets if it reads now: the
    // message that was being written to it (the backfill), then the close
    // frame that says why; the frames that waited behind (the segments,
    // the record) were dropped. A client that still does not read gets
    // nothing more: the connection is ended a second after the close.
    let mut frames = Vec::new();
    while let Some(frame) = slow.recv() {
        frames.push(frame);
    }
    // (If the backfill itself did not get through within that second,
    // nothing whole arrives.)
    assert!(frames.len() <= 2, "{} frames", frames.len());
    if let Some(first) = frames.first() {
        assert_eq!((first.0, first.1[0]), (2, frame::BACKFILL));
    }
    if let Some((opcode, payload)) = frames.get(1) {
        assert_eq!(*opcode, 8, "a close frame, not a frame of the stream");
        assert_eq!(payload[..2], 1008u16.to_be_bytes());
        assert_eq!(&payload[2..], b"too slow");
    }
}

#[test]
fn a_range_is_reduced_from_the_ring_and_bad_requests_say_why() {
    let dir = tempfile::tempdir().unwrap();
    let Some(mut h) = start("health-range", dir.path(), 2) else {
        return;
    };
    for _ in 0..30 {
        h.tick();
    }
    let range = |query: &str| h.admin("GET", &format!("/native/admin/health/range?{query}"), None);
    let ask = |from: u64, to: u64, points: u64| {
        let reply = range(&format!("from={from}&to={to}&points={points}"));
        assert_eq!(reply.status, 200, "{}", reply.text());
        assert_eq!(reply.header("content-type"), Some("application/octet-stream"));
        let plan = reduce::plan(from, to, points, CAPACITY).unwrap();
        assert_eq!(reply.body, reduce::range(&h.ring(), &plan).unwrap(), "the same as reducing the file");
        reply.body
    };
    // one bucket over everything
    let body = ask(T0, T0 + 31, 1);
    assert_eq!(body.len(), 16 + reduce::BUCKET_SIZE);
    assert_eq!(body[0..8], T0.to_le_bytes());
    assert_eq!(body[8..12], 31u32.to_le_bytes());
    assert_eq!(body[12..16], 1u32.to_le_bytes());
    assert_eq!(body[16..20], 30u32.to_le_bytes());
    let record = |n: usize| Record::decode(body[24 + n * RECORD_SIZE..24 + (n + 1) * RECORD_SIZE].try_into().unwrap());
    let (min, max, mean) = (record(0), record(1), record(2));
    assert_eq!((min.time, max.time, mean.time), (T0, T0, T0));
    assert_eq!((min.seq, max.seq, mean.seq), (0, 29, 29));
    assert_eq!(max.flags & flags::FIRST, flags::FIRST);
    assert_eq!(min.flags & flags::FIRST, 0);
    assert!(min.store_size <= mean.store_size && mean.store_size <= max.store_size && min.store_size > 0);
    // several buckets, one of them before the first record and so empty
    let body = ask(T0 - 10, T0 + 30, 4);
    assert_eq!(body[8..12], 10u32.to_le_bytes());
    assert_eq!(body[12..16], 4u32.to_le_bytes());
    assert_eq!(body[16..20], 0u32.to_le_bytes());
    assert!(body[16..16 + reduce::BUCKET_SIZE].iter().all(|b| *b == 0));
    assert_eq!(body[16 + reduce::BUCKET_SIZE..][..4], 9u32.to_le_bytes(), "seconds 1 to 9");
    // wider than the ring: clipped to its capacity
    let body = ask(0, T0 + 31, 2000);
    assert_eq!(body[0..8], (T0 + 31 - CAPACITY as u64).to_le_bytes());
    assert_eq!(body[8..12], 1u32.to_le_bytes());
    assert_eq!(body[12..16], CAPACITY.to_le_bytes());

    for (query, why) in [
        ("from=10&to=10&points=5", "from must be less than to"),
        ("from=11&to=10&points=5", "from must be less than to"),
        ("from=1&to=10&points=0", "points must be 1 to 2000"),
        ("from=1&to=10&points=2001", "points must be 1 to 2000"),
        ("from=1&to=10", "from, to and points are required"),
        ("", "from, to and points are required"),
        ("from=1&to=x&points=3", "to must be a whole number"),
        ("from=-1&to=5&points=3", "from must be a whole number"),
        ("from=1&to=5&points=3&step=2", "Unknown parameter step"),
        ("from=1&from=2&to=5&points=3", "from is given twice"),
    ] {
        let reply = range(query);
        assert_eq!((reply.status, reply.text().as_str()), (400, why), "{query}");
    }
    assert_eq!(h.admin("POST", "/native/admin/health/range?from=1&to=2&points=1", Some("{}")).status, 405);
    assert_eq!(h.admin("GET", "/native/admin/health/nothing", None).status, 404);
}

#[test]
fn info_gives_the_constants_the_stores_sizes_and_the_setting() {
    let dir = tempfile::tempdir().unwrap();
    let Some(h) = start("health-info", dir.path(), 1) else {
        return;
    };
    // The store's own sizes, asked of the store the node opened: psitri's
    // segment is 32 MiB and its thresholds are 16 and 4 MiB at 207d27eb.
    let sizes = h.node.on_node(|node| node.system.shared_database.store_sizes()).expect("an open store");
    assert_eq!(
        (sizes.segment_size, sizes.compact_threshold, sizes.compact_threshold_pinned),
        (32 << 20, 16 << 20, 4 << 20)
    );
    let body = |enabled: bool| {
        format!(
            "{{\"version\":1,\"recordSize\":384,\"capacity\":{CAPACITY},\"segmentSize\":33554432,\
             \"compactThreshold\":16777216,\"compactThresholdPinned\":4194304,\"enabled\":{enabled}}}"
        )
    };
    let get = h.admin("GET", "/native/admin/health/info", None);
    assert_eq!((get.status, get.text()), (200, body(true)));
    assert_eq!(get.header("content-type"), Some("application/json"));
    // `enabled` is the recorder's setting, as /health/recorder gives it
    h.admin("PUT", "/native/admin/health/recorder", Some(r#"{"enabled":false}"#));
    assert_eq!(h.admin("GET", "/native/admin/health/info", None).text(), body(false));
    // (a query is not part of the name)
    assert_eq!(h.admin("GET", "/native/admin/health/info?x=1", None).text(), body(false));
    for method in ["POST", "PUT", "DELETE"] {
        assert_eq!(h.admin(method, "/native/admin/health/info", Some("{}")).status, 405, "{method}");
    }
}

#[test]
fn the_recorder_setting_is_kept_by_the_file_across_a_restart_of_the_node() {
    let dir = tempfile::tempdir().unwrap();
    {
        let Some(mut h) = start("health-setting-1", dir.path(), 1) else {
            return;
        };
        let get = h.admin("GET", "/native/admin/health/recorder", None);
        assert_eq!((get.status, get.text().as_str()), (200, r#"{"enabled":true}"#));
        assert_eq!(get.header("content-type"), Some("application/json"));
        h.tick();
        for (body, status) in [
            (r#"{"enabled":"no"}"#, 400),
            (r#"{"enabled":false,"more":1}"#, 400),
            (r#"[false]"#, 400),
            ("", 400),
        ] {
            assert_eq!(h.admin("PUT", "/native/admin/health/recorder", Some(body)).status, status, "{body}");
        }
        assert_eq!(h.admin("DELETE", "/native/admin/health/recorder", None).status, 405);
        assert!(h.ring().enabled().unwrap(), "a refused request changes nothing");
        let put = h.admin("PUT", "/native/admin/health/recorder", Some(r#"{"enabled":false}"#));
        assert_eq!((put.status, put.text().as_str()), (200, r#"{"enabled":false}"#));
        assert_eq!(h.admin("GET", "/native/admin/health/recorder", None).text(), r#"{"enabled":false}"#);
        h.node.eventually("the byte of the header", || !h.ring().enabled().unwrap());
        // byte 32 of the file, and nothing else of the header
        let file = std::fs::read(&h.ring_path).unwrap();
        assert_eq!(file[32], 0);
        assert_eq!(&file[..8], b"psihlth1");
    }
    // another node object on the same directory
    let Some(mut h) = start("health-setting-2", dir.path(), 1) else {
        return;
    };
    assert_eq!(h.admin("GET", "/native/admin/health/recorder", None).text(), r#"{"enabled":false}"#);
    h.second += 3;
    h.clock.0.store(h.second * 1000, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(h.records(), 0, "off: nothing is written after the restart either");
    h.admin("PUT", "/native/admin/health/recorder", Some(r#"{"enabled":true}"#));
    h.node.eventually("the byte of the header", || h.ring().enabled().unwrap());
    let record = h.tick();
    assert_eq!(record.flags & (flags::FIRST | flags::WAS_OFF), flags::FIRST | flags::WAS_OFF);
    assert_eq!(std::fs::read(&h.ring_path).unwrap()[32], 1);
}

#[test]
fn each_thread_counts_in_a_block_of_its_own_and_the_sampler_sums_them() {
    let dir = tempfile::tempdir().unwrap();
    let Some(mut h) = start("health-counters", dir.path(), 3) else {
        return;
    };
    // every service thread's block, and the node thread's, are at least 128 bytes apart
    let mut addresses: Vec<usize> = h
        .node
        .status
        .service
        .iter()
        .map(|t| &t.stats as *const psinode_http::threads::ThreadStats as usize)
        .collect();
    assert_eq!(addresses.len(), 3);
    let (node_slot, sampler_slot) = psinode_native::health::counters::node().addresses();
    addresses.push(node_slot);
    addresses.push(sampler_slot);
    for (i, a) in addresses.iter().enumerate() {
        assert_eq!(a % 128, 0, "a block starts on its own line");
        for b in &addresses[i + 1..] {
            assert!(a.abs_diff(*b) >= 128, "{a:#x} and {b:#x} share a line");
        }
    }
    assert_eq!(std::mem::size_of::<psinode_http::threads::ThreadStats>() % 128, 0);

    // 8 clients, each on a connection of its own, 25 requests each: spread over the threads
    h.tick();
    let answered = |h: &HealthNode| h.node.status.sum(|s| &s.answered);
    let before = answered(&h);
    let clients: Vec<_> = (0..8)
        .map(|_| {
            let mut stream = h.node.connect();
            std::thread::spawn(move || {
                for _ in 0..25 {
                    stream.write_all(&support::get("x-admin", "/native/admin/status")).unwrap();
                    assert_eq!(read_reply(&mut stream).expect("a reply").status, 200);
                }
            })
        })
        .collect();
    for client in clients {
        client.join().unwrap();
    }
    assert_eq!(answered(&h) - before, 200, "every request is in exactly one thread's count");
    // (none of them failed: the log's activity line, gofractally/psibase#2401)
    assert_eq!(h.node.status.activity().1, 0);
    let per_thread: Vec<u64> =
        h.node.status.service.iter().map(|t| t.stats.answered.load(Ordering::Relaxed)).collect();
    assert!(per_thread.iter().filter(|n| **n != 0).count() >= 2, "more than one thread answered: {per_thread:?}");
    // the record of the next second has them: the sampler's sum is what the threads did.
    // (`records()` asks the node thread through its job queue, not through a request.)
    let record = h.tick();
    assert_eq!(record.requests, 200);
    let time: u64 = h.node.status.sum(|s| &s.answer_us);
    assert!(record.request_time_us > 0 && record.request_time_us as u64 <= time);
    // and the second after has none
    let record = h.tick();
    assert_eq!((record.requests, record.request_time_us), (0, 0));
}
