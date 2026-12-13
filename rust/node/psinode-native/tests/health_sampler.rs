//! The health sampler with its sources and its clock given by the test
//! (gofractally/psibase#2396): what a record says of two samples, and what
//! the sampler thread writes and sends as the test moves the clock. No test
//! here waits for a real second.

use psinode_native::health::counters::NodeTotals;
use psinode_native::health::frame::{self, Segment};
use psinode_native::health::record::{flags, is_valid, Record, RECORD_SIZE};
use psinode_native::health::reduce;
use psinode_native::health::ring::{self, Opened, Ring};
use psinode_native::health::sampler::{
    HttpTotals, MachineTotals, ProcessTotals, Recorder, ServiceStats, StoreTotals,
};
use psinode_native::health::{Clock, Sample, Service, Sink, Sources};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn full_sample() -> Sample {
    let mut operations = [0u64; 25];
    for (kind, total) in operations.iter_mut().enumerate() {
        *total = 1000 * (kind as u64 + 1);
    }
    Sample {
        node: NodeTotals {
            has_chain: true,
            head_block: 500,
            head_block_time: 1_800_000_000,
            irreversible_block: 498,
            blocks_applied: 10_000,
            transactions_applied: 20_000,
            worst_block_us: 1500,
            worst_block_number: 500,
            largest_block_bytes: 4096,
            peers: 3,
            websockets: 4,
        },
        http: HttpTotals {
            connections: 12,
            requests: 1_000_000,
            request_time_us: 5_000_000,
        },
        process: ProcessTotals {
            memory: Some([1 << 30, 2 << 20, 3 << 20, 4 << 20, 5 << 20, 6 << 20]),
            cpu_user_us: 60_000_000,
            cpu_system_us: 10_000_000,
            threads: 14,
            major_page_faults: 77,
            io: Some((1 << 40, 2 << 40)),
        },
        machine: MachineTotals {
            volume: Some((1 << 40, 1 << 39)),
            memory_mib: Some((65536, 20000)),
            load_x100: Some(250),
            cpus: 12,
        },
        store: Some(StoreTotals {
            store_size: 64 << 20,
            store_limit: 1 << 30,
            limit_kind: 1,
            cannot_grow: false,
            compactor: true,
            prior_shutdown: 0,
            sessions: 5,
            recycled_queue: 2,
            segments: 2,
            segments_free: 0,
            segments_active: 1,
            segments_read_only: 1,
            segments_pending: 0,
            segments_queued: 0,
            segments_pinned: 0,
            segments_compactable: 1,
            reclaimable: 12345,
            oldest_reader_lag: 1,
            compactor_heartbeat_age_ms: 40,
            control_block_zones: 1,
            cache_difficulty: 0,
            bytes_written: 1 << 33,
            compactor_bytes_copied: 1 << 34,
            mlock_failures: 0,
            operations,
        }),
    }
}

#[test]
fn a_record_is_the_gauges_and_the_differences_of_the_totals() {
    let mut recorder = Recorder::new();
    let a = full_sample();
    let first = recorder.record(1_800_000_100, &a, false);
    assert_eq!(first.flags, flags::FIRST);
    assert_eq!(first.seq, 0);
    // gauges are there from the first record
    assert_eq!(
        (
            first.head_block,
            first.head_block_time,
            first.irreversible_block
        ),
        (500, 1_800_000_000, 498)
    );
    assert_eq!(
        (
            first.peers,
            first.http_connections,
            first.websockets,
            first.threads,
            first.cpus
        ),
        (3, 12, 4, 14, 12)
    );
    assert_eq!(first.memory_database, 1 << 30);
    assert_eq!(first.memory_unclassified, 6 << 20);
    assert_eq!((first.volume_size, first.volume_free), (1 << 40, 1 << 39));
    assert_eq!(
        (
            first.machine_memory_mib,
            first.machine_memory_free_mib,
            first.load_x100
        ),
        (65536, 20000, 250)
    );
    assert_eq!(
        (
            first.store_size,
            first.store_limit,
            first.limit_kind,
            first.compactor
        ),
        (64 << 20, 1 << 30, 1, 1)
    );
    assert_eq!(
        (
            first.segments,
            first.segments_active,
            first.segments_read_only,
            first.reclaimable
        ),
        (2, 1, 1, 12345)
    );
    // nothing to take a difference from: every "in this second" figure is 0
    assert_eq!(
        (
            first.blocks_applied,
            first.transactions_applied,
            first.requests,
            first.request_time_us
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(
        (
            first.cpu_user_us,
            first.cpu_system_us,
            first.major_page_faults
        ),
        (0, 0, 0)
    );
    assert_eq!(
        (
            first.read_bytes,
            first.written_bytes,
            first.store_written,
            first.mlock_failures
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(first.store_compacted, 0);
    assert_eq!(
        (
            first.worst_block_us,
            first.worst_block_number,
            first.largest_block_bytes
        ),
        (0, 0, 0)
    );
    assert!((0..25).all(|kind| first.operation(kind) == 0));

    let mut b = a;
    b.node.head_block = 502;
    b.node.blocks_applied += 2;
    b.node.transactions_applied += 7;
    b.node.worst_block_us = 900;
    b.node.worst_block_number = 501;
    b.node.largest_block_bytes = 2048;
    b.http.requests += 250;
    b.http.request_time_us += 31_000;
    b.process.cpu_user_us += 400_000;
    b.process.cpu_system_us += 20_000;
    b.process.major_page_faults += 3;
    b.process.io = Some(((1 << 40) + 8192, (2 << 40) + 4096));
    let store = b.store.as_mut().unwrap();
    store.bytes_written += 65_536;
    store.compactor_bytes_copied += 40_000;
    store.mlock_failures += 2;
    store.operations[0] += 11;
    store.operations[16] += 5;
    store.operations[24] += 1;
    let second = recorder.record(1_800_000_101, &b, false);
    assert_eq!(
        (second.flags, second.seq, second.time),
        (0, 1, 1_800_000_101)
    );
    assert_eq!(
        (
            second.head_block,
            second.blocks_applied,
            second.transactions_applied
        ),
        (502, 2, 7)
    );
    assert_eq!(
        (
            second.worst_block_us,
            second.worst_block_number,
            second.largest_block_bytes
        ),
        (900, 501, 2048)
    );
    assert_eq!((second.requests, second.request_time_us), (250, 31_000));
    assert_eq!(
        (
            second.cpu_user_us,
            second.cpu_system_us,
            second.major_page_faults
        ),
        (400_000, 20_000, 3)
    );
    assert_eq!((second.read_bytes, second.written_bytes), (8192, 4096));
    assert_eq!((second.store_written, second.mlock_failures), (65_536, 2));
    // the compactor's bytes: the difference of its total, at offset 252
    assert_eq!(second.store_compacted, 40_000);
    assert_eq!(
        psinode_native::health::record::read(&second.encode(), 252, 4),
        40_000
    );
    assert_eq!(
        (
            second.op_cursor_get,
            second.op_txn_upsert,
            second.op_tree_remove_range_counted
        ),
        (11, 5, 1)
    );
    assert_eq!(
        (0..25)
            .map(|kind| second.operation(kind) as u64)
            .sum::<u64>(),
        17
    );

    // differences that do not fit their field saturate
    let mut c = b;
    c.node.blocks_applied += 1 << 40;
    c.http.request_time_us += 1 << 33;
    c.process.io = Some((u64::MAX, u64::MAX));
    c.store.as_mut().unwrap().mlock_failures += 70_000;
    c.store.as_mut().unwrap().bytes_written += 1 << 32;
    c.store.as_mut().unwrap().compactor_bytes_copied += 1 << 32;
    c.store.as_mut().unwrap().compactor_heartbeat_age_ms = 1 << 40;
    c.store.as_mut().unwrap().cache_difficulty = (7 << 32) + 5;
    c.node.peers = 100_000;
    c.http.connections = 100_000;
    let third = recorder.record(1_800_000_102, &c, false);
    assert_eq!(
        (third.blocks_applied, third.request_time_us),
        (u32::MAX, u32::MAX)
    );
    assert_eq!(
        (third.read_bytes, third.written_bytes, third.mlock_failures),
        (u32::MAX, u32::MAX, u16::MAX)
    );
    assert_eq!(
        (third.store_written, third.store_compacted),
        (u32::MAX, u32::MAX)
    );
    assert_eq!(third.encode()[252..256], [0xff; 4]);
    assert_eq!(
        (third.compactor_heartbeat_age_ms, third.cache_difficulty),
        (u32::MAX, 7),
        "the high half of the 64 bits"
    );
    assert_eq!((third.peers, third.http_connections), (u16::MAX, u16::MAX));
    assert_eq!(recorder.seq(), 3);
}

#[test]
fn flags_say_what_is_missing_and_what_happened_to_the_clock() {
    let mut recorder = Recorder::new();
    let mut s = full_sample();
    s.node.has_chain = false;
    s.process.memory = None;
    s.process.io = None;
    s.machine.memory_mib = None;
    s.store = None;
    let r = recorder.record(100, &s, false);
    assert_eq!(
        r.flags,
        flags::FIRST
            | flags::NO_CHAIN
            | flags::NO_MEMORY
            | flags::NO_IO
            | flags::NO_MACHINE
            | flags::NO_STORE
    );
    assert_eq!(
        (
            r.memory_database,
            r.memory_code,
            r.read_bytes,
            r.machine_memory_mib
        ),
        (0, 0, 0, 0)
    );
    // what could be read of the machine is there
    assert_eq!((r.volume_size, r.load_x100, r.cpus), (1 << 40, 250, 12));
    let bytes = r.encode();
    assert!(
        bytes[168..356].iter().all(|b| *b == 0),
        "no store: its part of the record is 0"
    );

    // the store and the I/O figures appear: gauges at once, differences from the next record on
    let mut s2 = full_sample();
    s2.process.io = Some((500, 600));
    let r = recorder.record(101, &s2, false);
    assert_eq!(r.flags, 0);
    assert_eq!(
        (r.store_size, r.store_written, r.read_bytes, r.op_cursor_get),
        (64 << 20, 0, 0, 0)
    );
    assert_eq!(
        r.store_compacted, 0,
        "a store that appeared: nothing to take a difference from"
    );
    let mut s3 = s2;
    s3.process.io = Some((700, 600));
    s3.store.as_mut().unwrap().operations[0] += 9;
    s3.store.as_mut().unwrap().compactor_bytes_copied += 77;
    let r = recorder.record(102, &s3, false);
    assert_eq!(
        (r.read_bytes, r.written_bytes, r.op_cursor_get),
        (200, 0, 9)
    );
    assert_eq!(r.store_compacted, 77);

    // the same second again, an earlier second, and a step back that the sampler saw
    assert_eq!(recorder.record(102, &s3, false).flags, flags::CLOCK_BACK);
    assert_eq!(recorder.record(90, &s3, false).flags, flags::CLOCK_BACK);
    assert_eq!(recorder.record(91, &s3, false).flags, 0);
    assert_eq!(recorder.record(92, &s3, true).flags, flags::CLOCK_BACK);

    // off and on again: the flag, and no difference across the gap
    recorder.turned_off();
    let mut s4 = s3;
    s4.http.requests += 1_000;
    let r = recorder.record(200, &s4, false);
    assert_eq!((r.flags, r.requests), (flags::WAS_OFF, 0));
    s4.http.requests += 3;
    let r = recorder.record(201, &s4, false);
    assert_eq!((r.flags, r.requests, r.seq), (0, 3, 8));
}

// ---- the sampler thread ----

struct TestClock(AtomicU64);
impl Clock for TestClock {
    fn unix_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    fn wait_for(&self, _target_ms: u64) -> Duration {
        // The test moves the clock: look again soon.
        Duration::ZERO
    }
}

#[derive(Clone)]
struct TestSources {
    sample: Arc<Mutex<Sample>>,
    segments: Arc<Mutex<Option<Vec<Segment>>>>,
    samples_taken: Arc<AtomicU64>,
}
impl Sources for TestSources {
    fn sample(&mut self) -> Sample {
        self.samples_taken.fetch_add(1, Ordering::SeqCst);
        *self.sample.lock().unwrap()
    }
    fn segments(&mut self, out: &mut Vec<Segment>) -> Option<u64> {
        out.clear();
        out.extend(self.segments.lock().unwrap().as_ref()?.iter().copied());
        Some(1_000_000)
    }
}

#[derive(Default)]
struct TestSink {
    frames: Mutex<Vec<Vec<u8>>>,
    refuse: AtomicBool,
    closed: Mutex<Option<&'static str>>,
    gone: AtomicBool,
}
impl Sink for TestSink {
    fn frame(&self, data: Vec<u8>) -> bool {
        if self.refuse.load(Ordering::SeqCst) {
            return false;
        }
        self.frames.lock().unwrap().push(data);
        true
    }
    fn close(&self, reason: &'static str) {
        *self.closed.lock().unwrap() = Some(reason);
    }
    fn alive(&self) -> bool {
        !self.gone.load(Ordering::SeqCst)
    }
}
impl TestSink {
    fn types(&self) -> Vec<u8> {
        self.frames.lock().unwrap().iter().map(|f| f[0]).collect()
    }
    fn frame_at(&self, i: usize) -> Vec<u8> {
        self.frames.lock().unwrap()[i].clone()
    }
    fn count(&self) -> usize {
        self.frames.lock().unwrap().len()
    }
}

struct Harness {
    dir: PathBuf,
    clock: Arc<TestClock>,
    sources: TestSources,
    service: Option<Service>,
    /// What the next start is given: `health-span`, `health-recorder`.
    span: u32,
    enabled: bool,
    opened: Option<Opened>,
}

fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_micros(100));
    }
}

impl Harness {
    fn new(name: &str, start_ms: u64) -> Harness {
        let dir = std::env::temp_dir().join(format!(
            "psinode-health-sampler-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut h = Harness {
            dir,
            clock: Arc::new(TestClock(AtomicU64::new(start_ms))),
            sources: TestSources {
                sample: Arc::new(Mutex::new(full_sample())),
                segments: Arc::new(Mutex::new(Some(vec![
                    Segment {
                        flags: 1,
                        freed: 640,
                        vage_ms: 940_000,
                    },
                    Segment {
                        flags: 4,
                        freed: 0,
                        vage_ms: 999_000,
                    },
                ]))),
                samples_taken: Arc::new(AtomicU64::new(0)),
            },
            service: None,
            span: 600,
            enabled: true,
            opened: None,
        };
        h.start();
        h
    }
    fn path(&self) -> PathBuf {
        self.dir.join(ring::FILE_NAME)
    }
    fn start(&mut self) {
        let (service, opened) = Service::start(
            &self.path(),
            self.span,
            self.enabled,
            Box::new(self.sources.clone()),
            self.clock.clone(),
        )
        .unwrap();
        self.service = Some(service);
        self.opened = opened;
    }
    fn stop(&mut self) {
        self.service = None;
    }
    fn service(&self) -> &Service {
        self.service.as_ref().unwrap()
    }
    fn stats(&self) -> ServiceStats {
        self.service().stats()
    }
    /// Moves the clock to `ms` and waits for the record that makes due.
    fn tick(&self, ms: u64) {
        let before = self.stats().records;
        self.clock.0.store(ms, Ordering::SeqCst);
        until("a record", || self.stats().records > before);
    }
    /// Gives the sampler time to do something it must not do.
    fn settle(&self) {
        std::thread::sleep(Duration::from_millis(30));
    }
    /// The file as a reader opens it (which would make it: only when it
    /// is there).
    fn ring(&self) -> Ring {
        assert!(self.path().exists(), "no ring file");
        Ring::open(&self.path(), self.span, 0).unwrap().0
    }
    fn record(&self, second: u64) -> Option<Record> {
        self.ring()
            .read(second)
            .unwrap()
            .map(|b| Record::decode(&b))
    }
    fn subscribe(&self) -> Arc<TestSink> {
        let sink = Arc::new(TestSink::default());
        self.service().subscribe(sink.clone());
        until("the backfill", || {
            sink.count() != 0 || sink.closed.lock().unwrap().is_some()
        });
        sink
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.service = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_sampler_writes_a_record_on_each_second_into_the_slot_of_that_second() {
    // started 300 ms into second 1_800_000_000
    let h = Harness::new("seconds", 1_800_000_000_300);
    assert_eq!(h.opened, Some(Opened::Created));
    assert!(h.service().enabled());
    h.settle();
    assert_eq!(
        h.stats().records,
        0,
        "nothing before the first whole second"
    );
    // 999 ms: not yet
    h.clock.0.store(1_800_000_000_999, Ordering::SeqCst);
    h.settle();
    assert_eq!(h.stats().records, 0);
    h.tick(1_800_000_001_000);
    let first = h.record(1_800_000_001).unwrap();
    assert_eq!(
        (first.seq, first.flags, first.time),
        (0, flags::FIRST, 1_800_000_001)
    );
    assert_eq!(first.websockets, 4);

    // within the same second nothing more
    h.clock.0.store(1_800_000_001_900, Ordering::SeqCst);
    h.settle();
    assert_eq!(h.stats().records, 1);

    h.sources.sample.lock().unwrap().http.requests += 42;
    h.tick(1_800_000_002_004);
    let second = h.record(1_800_000_002).unwrap();
    assert_eq!((second.seq, second.flags, second.requests), (1, 0, 42));

    // the sampler was held up for three seconds: one record, at the second
    // it woke in, with the whole gap's differences; the seconds between
    // have no record
    h.sources.sample.lock().unwrap().http.requests += 300;
    h.tick(1_800_000_005_250);
    assert!(h.record(1_800_000_003).is_none() && h.record(1_800_000_004).is_none());
    let late = h.record(1_800_000_005).unwrap();
    assert_eq!((late.seq, late.flags, late.requests), (2, 0, 300));

    // the bytes in the file are where the format says
    let file = std::fs::read(h.path()).unwrap();
    assert_eq!(file.len(), 4096 + 600 * RECORD_SIZE);
    let slot = (1_800_000_005u64 % 600) as usize;
    let at = 4096 + slot * RECORD_SIZE;
    assert_eq!(&file[at..at + RECORD_SIZE], &late.encode()[..]);
    assert!(is_valid(file[at..at + RECORD_SIZE].try_into().unwrap()));

    // the clock steps back 100 seconds: the next record is at the next
    // whole second of the new time and says so
    h.clock.0.store(1_799_999_905_500, Ordering::SeqCst);
    h.settle();
    assert_eq!(h.stats().records, 3);
    h.tick(1_799_999_906_000);
    let back = h.record(1_799_999_906).unwrap();
    assert_eq!((back.seq, back.flags), (3, flags::CLOCK_BACK));
    // a step back of less than a second is seen too
    h.clock.0.store(1_799_999_905_700, Ordering::SeqCst);
    h.settle();
    h.tick(1_799_999_906_000);
    let again = h.record(1_799_999_906).unwrap();
    assert_eq!(
        (again.seq, again.flags),
        (4, flags::CLOCK_BACK),
        "the second came twice: its slot has the later record"
    );
    h.tick(1_799_999_907_000);
    assert_eq!(h.record(1_799_999_907).unwrap().flags, 0);
    assert_eq!(
        h.sources.samples_taken.load(Ordering::SeqCst),
        6,
        "one sample per record"
    );
}

#[test]
fn a_subscriber_gets_the_backfill_then_the_segments_then_a_record_each_second() {
    let h = Harness::new("stream", 1_800_000_000_000);
    // 400 seconds of history
    for second in 1..=400u64 {
        h.tick((1_800_000_000 + second) * 1000);
    }
    // seconds 150 and 151 are spoiled in the file: one zeroed, one with a wrong check
    {
        let ring = h.ring();
        let mut bad = ring.read(1_800_000_151).unwrap().unwrap();
        bad[300] ^= 1;
        ring.write(&bad).unwrap();
        use std::os::unix::fs::FileExt;
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(h.path())
            .unwrap();
        file.write_all_at(
            &[0u8; RECORD_SIZE],
            4096 + (1_800_000_150u64 % 600) * RECORD_SIZE as u64,
        )
        .unwrap();
    }
    let sink = h.subscribe();
    until("backfill and segments", || sink.count() == 2);
    assert_eq!(sink.types(), [frame::BACKFILL, frame::SEGMENTS]);
    let backfill = sink.frame_at(0);
    let count = u32::from_le_bytes(backfill[1..5].try_into().unwrap()) as usize;
    // the last 300 seconds are 101..=400, less the two spoiled ones
    assert_eq!(count, 298);
    assert_eq!(backfill.len(), 5 + count * RECORD_SIZE);
    let times: Vec<u64> = backfill[5..]
        .chunks_exact(RECORD_SIZE)
        .map(|r| Record::decode(r.try_into().unwrap()).time - 1_800_000_000)
        .collect();
    let expected: Vec<u64> = (101..=400).filter(|s| *s != 150 && *s != 151).collect();
    assert_eq!(times, expected, "oldest first, the spoiled slots skipped");
    // the segments, as the format packs them
    let segments = sink.frame_at(1);
    assert_eq!(segments[1..5], (1_800_000_400u32).to_le_bytes());
    assert_eq!(segments[5..9], 2u32.to_le_bytes());
    assert_eq!(segments[9..13], (1u32 | 10 << 6).to_le_bytes());
    assert_eq!(segments[13..17], 60u32.to_le_bytes());
    assert_eq!(segments[17..25], [4, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(h.stats().subscribers, 1);

    // each second: a record; the subscriber is counted among the WebSockets
    h.tick(1_800_000_401_000);
    until("the record", || sink.count() >= 3);
    let record = sink.frame_at(2);
    assert_eq!((record[0], record.len()), (frame::RECORD, 1 + RECORD_SIZE));
    let decoded = Record::decode(record[1..].try_into().unwrap());
    assert_eq!((decoded.time, decoded.websockets), (1_800_000_401, 5));
    assert_eq!(
        Some(decoded),
        h.record(1_800_000_401),
        "what is sent is what is written"
    );
    // the first sample after a subscriber came sends the segments to everyone once
    until("the segments", || sink.count() == 4);
    assert_eq!(sink.types()[3], frame::SEGMENTS);

    // unchanged segments are not sent again, however long
    for second in 402..=425u64 {
        h.tick((1_800_000_000 + second) * 1000);
    }
    until("the records", || sink.count() == 4 + 24);
    assert!(sink.types()[4..].iter().all(|t| *t == frame::RECORD));
    // a change is sent, but not before 10 seconds have passed since the last frame
    h.sources.segments.lock().unwrap().as_mut().unwrap()[1].freed = 6400;
    h.tick(1_800_000_426_000);
    until("record and segments", || sink.count() == 4 + 24 + 2);
    assert_eq!(sink.types()[28..], [frame::RECORD, frame::SEGMENTS]);
    h.sources.segments.lock().unwrap().as_mut().unwrap()[1].freed = 12800;
    for second in 427..=435u64 {
        h.tick((1_800_000_000 + second) * 1000);
    }
    until("nine records", || sink.count() == 30 + 9);
    assert!(
        sink.types()[30..].iter().all(|t| *t == frame::RECORD),
        "within 10 seconds of the last segments frame"
    );
    h.tick(1_800_000_436_000);
    until("record and segments", || sink.count() == 39 + 2);
    assert_eq!(sink.types()[39..], [frame::RECORD, frame::SEGMENTS]);
    let last = sink.frame_at(40);
    assert_eq!(last[17..21], (4u32 | 200 << 6).to_le_bytes());

    // a second subscriber, and one that is gone
    let other = h.subscribe();
    until("its segments", || other.count() == 2);
    assert_eq!(h.stats().subscribers, 2);
    sink.gone.store(true, Ordering::SeqCst);
    h.tick(1_800_000_437_000);
    until("its record", || other.count() == 3);
    assert_eq!(h.stats().subscribers, 1);
    assert_eq!(
        sink.count(),
        41,
        "nothing is sent to a connection that ended"
    );
}

#[test]
fn a_subscriber_that_does_not_keep_up_is_closed_and_the_sampler_goes_on() {
    let h = Harness::new("slow", 1_800_000_000_000);
    h.tick(1_800_000_001_000);
    let slow = h.subscribe();
    let fine = h.subscribe();
    slow.refuse.store(true, Ordering::SeqCst);
    let started = Instant::now();
    h.tick(1_800_000_002_000);
    until("the close", || slow.closed.lock().unwrap().is_some());
    assert_eq!(*slow.closed.lock().unwrap(), Some("too slow"));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "nobody waited for it"
    );
    h.tick(1_800_000_003_000);
    until("the other's records", || {
        fine.types().iter().filter(|t| **t == frame::RECORD).count() == 2
    });
    assert_eq!(h.stats().subscribers, 1);
    assert!(fine.closed.lock().unwrap().is_none());
    // one that cannot even take the backfill is closed at once
    let never = Arc::new(TestSink::default());
    never.refuse.store(true, Ordering::SeqCst);
    h.service().subscribe(never.clone());
    until("the close", || never.closed.lock().unwrap().is_some());
    assert_eq!(h.stats().subscribers, 1);
}

#[test]
fn turning_the_recorder_off_removes_the_file_and_the_stream_goes_on_from_memory() {
    let mut h = Harness::new("setting", 1_800_000_000_000);
    assert_eq!(h.opened, Some(Opened::Created));
    assert_eq!((h.service().span(), h.service().capacity()), (600, 600));
    h.tick(1_800_000_001_000);
    h.tick(1_800_000_002_000);
    let sink = h.subscribe();
    until("backfill and segments", || sink.count() == 2);

    assert_eq!(h.service().set_enabled(false), Ok(true), "it was on");
    until("the notice", || sink.count() == 3);
    assert_eq!(sink.frame_at(2), b"\x04recorder off");
    assert!(!h.service().enabled());
    until("the file to go", || !h.path().exists());
    assert_eq!((h.service().span(), h.service().capacity()), (600, 0));
    assert_eq!(
        h.service().set_enabled(false),
        Ok(false),
        "it was off already"
    );

    // the stream goes on: a record each second, written nowhere
    h.tick(1_800_000_003_000);
    until("the record and the segments", || sink.count() == 5);
    assert_eq!(sink.types()[3..], [frame::RECORD, frame::SEGMENTS]);
    let record = Record::decode(sink.frame_at(3)[1..].try_into().unwrap());
    assert_eq!(
        (record.time, record.seq, record.flags),
        (1_800_000_003, 2, flags::WAS_OFF)
    );
    h.sources.sample.lock().unwrap().http.requests += 7;
    h.tick(1_800_000_004_000);
    until("the record", || sink.count() == 6);
    let record = Record::decode(sink.frame_at(5)[1..].try_into().unwrap());
    assert_eq!(
        (record.time, record.flags, record.requests),
        (1_800_000_004, 0, 7)
    );
    assert!(!h.path().exists(), "off means no file");

    // a client that connects while it is off: no history, the segments, the notice
    let late = h.subscribe();
    until("backfill, segments and notice", || late.count() == 3);
    assert_eq!(
        late.types(),
        [frame::BACKFILL, frame::SEGMENTS, frame::NOTICE]
    );
    assert_eq!(late.frame_at(0), [frame::BACKFILL, 0, 0, 0, 0]);
    // a range: every bucket is empty
    let plan = reduce::plan(1_800_000_000, 1_800_000_004, 4, 600).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    h.service()
        .range(plan, Box::new(move |answer| tx.send(answer).unwrap()));
    let answer = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(answer.len(), 16 + 4 * reduce::BUCKET_SIZE);
    assert_eq!(answer[0..8], 1_800_000_000u64.to_le_bytes());
    assert!(answer[16..].iter().all(|b| *b == 0));

    // nobody listens any more: after the sample that finds it out, the sampler rests
    sink.gone.store(true, Ordering::SeqCst);
    late.gone.store(true, Ordering::SeqCst);
    h.tick(1_800_000_005_000);
    until("the subscribers to be forgotten", || {
        h.stats().subscribers == 0
    });
    let taken = h.sources.samples_taken.load(Ordering::SeqCst);
    h.clock.0.store(1_800_000_010_000, Ordering::SeqCst);
    h.settle();
    assert_eq!(
        h.sources.samples_taken.load(Ordering::SeqCst),
        taken,
        "off and nobody listens: nothing is sampled"
    );
    // one comes: the first record says that there was a pause
    let again = h.subscribe();
    until("backfill, segments and notice", || again.count() == 3);
    h.tick(1_800_000_011_000);
    until("the record", || again.count() >= 4);
    let record = Record::decode(again.frame_at(3)[1..].try_into().unwrap());
    assert_eq!((record.time, record.flags), (1_800_000_011, flags::WAS_OFF));

    // a node started with the recorder off (as its config file says after
    // the route): no file, and nothing is sampled
    h.stop();
    h.enabled = false;
    h.start();
    assert_eq!(h.opened, None);
    assert!(!h.service().enabled() && !h.path().exists());
    h.clock.0.store(1_800_000_020_000, Ordering::SeqCst);
    h.settle();
    assert_eq!(h.stats().records, 0);

    // on again, without a restart: a new, empty ring of the span
    assert_eq!(h.service().set_enabled(true), Ok(false));
    assert_eq!(h.service().capacity(), 600);
    until("the file", || {
        std::fs::metadata(h.path()).is_ok_and(|m| m.len() == 4096 + 600 * 384)
    });
    assert!(h.service().enabled());
    h.tick(1_800_000_021_000);
    let first = h.record(1_800_000_021).unwrap();
    assert_eq!((first.seq, first.flags), (0, flags::FIRST | flags::WAS_OFF));
    assert!(
        h.record(1_800_000_002).is_none(),
        "what was recorded before went with the file"
    );
    // off and on at once: still a ring removed and a new one made
    assert_eq!(h.service().set_enabled(false), Ok(true));
    assert_eq!(h.service().set_enabled(true), Ok(false));
    until("the new ring", || {
        std::fs::read(h.path())
            .is_ok_and(|b| b.len() >= 32 && b[24..32] == 1_800_000_021u64.to_le_bytes())
    });
    h.tick(1_800_000_022_000);
    assert_eq!(h.record(1_800_000_022).unwrap().flags, flags::WAS_OFF);
    assert!(
        h.record(1_800_000_021).is_none(),
        "gone with the ring that was removed"
    );
    h.tick(1_800_000_023_000);
    assert_eq!(h.record(1_800_000_023).unwrap().flags, 0);
    // and on after a restart
    h.stop();
    h.enabled = true;
    h.start();
    assert_eq!(h.opened, Some(Opened::Existing));
    assert!(h.service().enabled());
    h.tick(1_800_000_024_000);
    assert_eq!(h.record(1_800_000_024).unwrap().flags, flags::FIRST);

    // a node that starts with the recorder off removes the file it finds
    h.stop();
    h.enabled = false;
    std::fs::write(h.dir.join("health.ring.resize"), b"left by a resize").unwrap();
    h.start();
    assert_eq!(h.opened, None);
    assert!(!h.path().exists() && !h.dir.join("health.ring.resize").exists());
}

#[test]
fn a_span_of_zero_is_no_record_and_cannot_be_turned_on() {
    let mut h = Harness::new("zero", 1_800_000_000_000);
    h.tick(1_800_000_001_000);
    h.stop();
    h.span = 0;
    h.start();
    assert_eq!(h.opened, None);
    assert!(!h.path().exists(), "the file of the run before is removed");
    assert_eq!(
        (
            h.service().enabled(),
            h.service().span(),
            h.service().capacity()
        ),
        (false, 0, 0)
    );
    assert_eq!(
        h.service().set_enabled(true),
        Err(psinode_native::health::sampler::SPAN_IS_ZERO)
    );
    assert_eq!(h.service().set_enabled(false), Ok(false));
    h.settle();
    assert!(!h.service().enabled() && !h.path().exists());
    // the stream works all the same
    let sink = h.subscribe();
    until("backfill, segments and notice", || sink.count() == 3);
    assert_eq!(
        sink.types(),
        [frame::BACKFILL, frame::SEGMENTS, frame::NOTICE]
    );
    h.tick(1_800_000_002_000);
    until("the record", || sink.count() >= 4);
    assert_eq!(sink.types()[3], frame::RECORD);
    assert!(!h.path().exists());
}

#[test]
fn a_node_started_with_another_span_keeps_the_records_that_fit() {
    let mut h = Harness::new("span", 1_800_000_000_000);
    for second in 1..=300u64 {
        h.tick((1_800_000_000 + second) * 1000);
    }
    h.stop();
    // shorter
    h.span = 120;
    h.clock.0.store(1_800_000_300_500, Ordering::SeqCst);
    h.start();
    assert_eq!(
        h.opened,
        Some(Opened::Resized {
            from: 600,
            kept: 120
        })
    );
    assert_eq!(std::fs::metadata(h.path()).unwrap().len(), 4096 + 120 * 384);
    assert_eq!(h.service().capacity(), 120);
    h.tick(1_800_000_301_000);
    let sink = h.subscribe();
    let backfill = sink.frame_at(0);
    let times: Vec<u64> = backfill[5..]
        .chunks_exact(RECORD_SIZE)
        .map(|r| Record::decode(r.try_into().unwrap()).time - 1_800_000_000)
        .collect();
    assert_eq!(
        times,
        (182..=301).collect::<Vec<u64>>(),
        "the span, the new record included"
    );
    assert_eq!(h.record(1_800_000_301).unwrap().flags, flags::FIRST);
    h.stop();
    // longer
    h.span = 3600;
    h.start();
    assert_eq!(
        h.opened,
        Some(Opened::Resized {
            from: 120,
            kept: 120
        })
    );
    assert_eq!(
        std::fs::metadata(h.path()).unwrap().len(),
        4096 + 3600 * 384
    );
    for second in 182..=301u64 {
        assert!(h.record(1_800_000_000 + second).is_some(), "{second}");
    }
    assert!(h.record(1_800_000_181).is_none());
}

#[test]
fn a_file_that_is_not_a_ring_is_put_aside_when_the_service_starts() {
    let mut h = Harness::new("foreign", 1_800_000_000_000);
    h.stop();
    std::fs::write(h.path(), b"not a ring").unwrap();
    h.start();
    let aside = h.dir.join("health.ring.bad-1800000000");
    assert_eq!(
        h.opened,
        Some(Opened::Replaced("shorter than a header", aside.clone()))
    );
    assert_eq!(std::fs::read(&aside).unwrap(), b"not a ring");
    h.tick(1_800_000_001_000);
    assert!(h.record(1_800_000_001).is_some());
}

#[test]
fn a_range_is_answered_from_the_ring_by_the_sampler_thread() {
    let h = Harness::new("range", 1_800_000_000_000);
    for second in 1..=20u64 {
        h.sources.sample.lock().unwrap().http.requests += second;
        h.tick((1_800_000_000 + second) * 1000);
    }
    let plan = reduce::plan(1_800_000_001, 1_800_000_021, 4, 600).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    h.service()
        .range(plan, Box::new(move |answer| tx.send(answer).unwrap()));
    let answer = rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    assert_eq!(answer, reduce::range(&h.ring(), &plan).unwrap());
    assert_eq!(answer.len(), 16 + 4 * reduce::BUCKET_SIZE);
    // the second bucket: seconds 6..=10, whose requests were 6, 7, 8, 9, 10
    let at = 16 + reduce::BUCKET_SIZE;
    assert_eq!(answer[at..at + 4], 5u32.to_le_bytes());
    let mean = Record::decode(
        answer[at + 8 + 2 * RECORD_SIZE..at + 8 + 3 * RECORD_SIZE]
            .try_into()
            .unwrap(),
    );
    assert_eq!((mean.time, mean.requests), (1_800_000_006, 8));
}
