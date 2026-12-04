//! The health sampler (gofractally/psibase#2396): one thread that, once a
//! second on the second, gathers the node's figures, writes a record into
//! the ring file and gives it to the stream's subscribers.
//!
//! # What it may not do
//!
//! Nothing here runs on the node thread or on a request's thread but
//! [`Service::subscribe`], [`Service::set_enabled`], [`Service::enabled`]
//! and [`Service::range`], and each of those is a push onto a list under a
//! mutex that the sampler holds only to take the list (never while it
//! gathers, writes or sends), or the load of an atomic. The sampler never
//! waits for a subscriber: a frame is handed to the subscriber's sink, which
//! takes it or says it is too far behind, and then the subscriber is closed.
//!
//! # Time
//!
//! The sampler sleeps until the system clock shows the next whole second
//! and takes its sample then. The record's time is that second: the
//! record of second `t` is taken at the start of `t`, and its "in this
//! second" figures are what happened since the previous record (the second
//! before, when no sample was missed). A sampler that wakes late skips the
//! seconds it missed: their slots stay as they were, and the next record's
//! differences cover the whole gap.
//!
//! The first record after a start, and the first after the recorder was
//! turned on again, have nothing to take a difference from: their "in this
//! second" figures are 0 (flag bit 0, bit 7).

use super::counters::NodeTotals;
use super::record::{flags, Record, OPERATIONS, RECORD_SIZE};
use super::reduce::{self, frame, RangePlan};
use super::ring::Ring;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The HTTP threads' figures, summed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HttpTotals {
    /// Connections open now (WebSockets included).
    pub connections: u64,
    /// Requests answered since the start.
    pub requests: u64,
    /// Their handling time, microseconds, since the start.
    pub request_time_us: u64,
}

/// The process's own figures.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ProcessTotals {
    /// Resident bytes by kind: database, code, data, wasm memory, wasm
    /// code, unclassified. `None`: could not be measured.
    pub memory: Option<[u64; 6]>,
    /// Processor time used since the start, microseconds.
    pub cpu_user_us: u64,
    pub cpu_system_us: u64,
    pub threads: u32,
    /// Major page faults since the start.
    pub major_page_faults: u64,
    /// Bytes read from and written to storage since the start. `None`: the
    /// platform does not say.
    pub io: Option<(u64, u64)>,
}

/// The machine's figures. Each `None`: could not be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MachineTotals {
    /// Size and available bytes of the volume the store is on.
    pub volume: Option<(u64, u64)>,
    /// Total and available memory, MiB.
    pub memory_mib: Option<(u32, u32)>,
    /// The 1-minute load average times 100.
    pub load_x100: Option<u16>,
    pub cpus: u16,
}

/// The store's figures: gauges as they are, totals since the store was
/// opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StoreTotals {
    pub store_size: u64,
    pub store_limit: u64,
    pub limit_kind: u8,
    pub cannot_grow: bool,
    pub compactor: bool,
    pub prior_shutdown: u8,
    pub sessions: u32,
    pub recycled_queue: u32,
    pub segments: u32,
    pub segments_free: u32,
    pub segments_active: u32,
    pub segments_read_only: u32,
    pub segments_pending: u32,
    pub segments_queued: u32,
    pub segments_pinned: u32,
    pub segments_compactable: u32,
    pub reclaimable: u64,
    pub oldest_reader_lag: u32,
    pub compactor_heartbeat_age_ms: u64,
    pub control_block_zones: u32,
    pub cache_difficulty: u64,
    /// Totals.
    pub bytes_written: u64,
    pub mlock_failures: u64,
    pub operations: [u64; OPERATIONS],
}

impl StoreTotals {
    /// The store's own sample as the record wants it.
    pub fn of(h: &psinode_storage::StoreHealth) -> StoreTotals {
        use psinode_storage::{HealthLimitKind, PriorShutdown};
        StoreTotals {
            store_size: h.store_bytes,
            // (with no limit the store reports the address space it
            // reserved: not a limit)
            store_limit: if h.limit_kind == HealthLimitKind::None { 0 } else { h.limit_bytes },
            limit_kind: h.limit_kind as u8,
            cannot_grow: h.cannot_grow,
            compactor: h.compactor_running,
            prior_shutdown: match h.prior_shutdown {
                Some(PriorShutdown::Clean) => 0,
                Some(PriorShutdown::ProcessStopped) => 1,
                Some(PriorShutdown::SystemStopped) => 2,
                None => 255,
            },
            sessions: h.sessions,
            recycled_queue: h.recycled_queue_depth,
            segments: h.segment_count,
            segments_free: h.segments_free,
            segments_active: h.segments_active,
            segments_read_only: h.segments_read_only,
            segments_pending: h.segments_pending,
            segments_queued: h.segments_queued,
            segments_pinned: h.segments_pinned,
            segments_compactable: h.segments_compactable,
            reclaimable: h.reclaimable_bytes,
            oldest_reader_lag: h.oldest_reader_lag,
            compactor_heartbeat_age_ms: h.compactor_heartbeat_age_ms,
            control_block_zones: h.control_block_zones,
            cache_difficulty: h.cache_difficulty,
            bytes_written: h.bytes_written,
            mlock_failures: h.mlock_failures,
            operations: h.operations,
        }
    }
}

/// Everything of one sample.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sample {
    pub node: NodeTotals,
    pub http: HttpTotals,
    pub process: ProcessTotals,
    pub machine: MachineTotals,
    /// `None`: the store's figures are not available.
    pub store: Option<StoreTotals>,
}

/// Where the sampler gets its figures. Called on the sampler thread only.
pub trait Sources: Send {
    fn sample(&mut self) -> Sample;
    /// The store's segments into `out` (cleared first), and the store's
    /// clock now in milliseconds (what a segment's age stamp is measured
    /// against). `None`: not available.
    fn segments(&mut self, out: &mut Vec<frame::Segment>) -> Option<u64>;
}

/// The sampler's clock.
pub trait Clock: Send + Sync {
    /// The system clock: milliseconds since the Unix epoch.
    fn unix_ms(&self) -> u64;
    /// How long the sampler may sleep before it looks at the clock again
    /// when it waits for `target_ms` (a test's clock answers 0 and moves
    /// itself).
    fn wait_for(&self, target_ms: u64) -> Duration {
        Duration::from_millis(target_ms.saturating_sub(self.unix_ms()))
    }
}

/// The system clock.
pub struct SystemClock;
impl Clock for SystemClock {
    fn unix_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    }
}

fn sat32(value: u64) -> u32 {
    value.min(u32::MAX as u64) as u32
}
fn sat16(value: u64) -> u16 {
    value.min(u16::MAX as u64) as u16
}

/// Turns samples into records: the differences, the flags, the sequence
/// number. No I/O, no clock: what the tests of the record's rules use.
#[derive(Default)]
pub struct Recorder {
    previous: Option<Sample>,
    /// The previous record's time.
    last_time: u64,
    seq: u32,
    started: bool,
    was_off: bool,
}

impl Recorder {
    pub fn new() -> Recorder {
        Recorder::default()
    }
    /// The recorder was turned off: the next record says so and takes no
    /// difference from before.
    pub fn turned_off(&mut self) {
        self.was_off = true;
        self.previous = None;
    }
    /// Records written since the start.
    pub fn seq(&self) -> u32 {
        self.seq
    }

    /// The record of second `time` from `sample`. `clock_back`: the clock
    /// was seen to go back since the previous record (a record whose time
    /// is not after the previous record's says so by itself).
    pub fn record(&mut self, time: u64, sample: &Sample, clock_back: bool) -> Record {
        let mut r = Record {
            time,
            seq: self.seq,
            ..Record::default()
        };
        if !self.started {
            r.flags |= flags::FIRST;
        }
        if self.started && (clock_back || time <= self.last_time) {
            r.flags |= flags::CLOCK_BACK;
        }
        if self.was_off {
            r.flags |= flags::WAS_OFF;
        }
        // Without a previous sample every difference is 0.
        let before = self.previous.as_ref().unwrap_or(sample);
        let delta = |now: u64, then: u64| now.wrapping_sub(then);

        // chain
        let n = &sample.node;
        if !n.has_chain {
            r.flags |= flags::NO_CHAIN;
        }
        r.head_block = n.head_block;
        r.head_block_time = n.head_block_time;
        r.irreversible_block = n.irreversible_block;
        r.blocks_applied = sat32(delta(n.blocks_applied, before.node.blocks_applied));
        r.transactions_applied = sat32(delta(n.transactions_applied, before.node.transactions_applied));
        if self.previous.is_some() {
            r.worst_block_us = n.worst_block_us;
            r.worst_block_number = n.worst_block_number;
            r.largest_block_bytes = n.largest_block_bytes;
        }
        r.peers = sat16(n.peers as u64);
        r.http_connections = sat16(sample.http.connections);
        r.websockets = n.websockets;
        r.requests = sat32(delta(sample.http.requests, before.http.requests));
        r.request_time_us = sat32(delta(sample.http.request_time_us, before.http.request_time_us));

        // process
        let p = &sample.process;
        match p.memory {
            Some(m) => {
                r.memory_database = m[0];
                r.memory_code = m[1];
                r.memory_data = m[2];
                r.memory_wasm_memory = m[3];
                r.memory_wasm_code = m[4];
                r.memory_unclassified = m[5];
            }
            None => r.flags |= flags::NO_MEMORY,
        }
        r.cpu_user_us = sat32(delta(p.cpu_user_us, before.process.cpu_user_us));
        r.cpu_system_us = sat32(delta(p.cpu_system_us, before.process.cpu_system_us));
        r.threads = sat16(p.threads as u64);
        r.major_page_faults = sat32(delta(p.major_page_faults, before.process.major_page_faults));
        match (p.io, before.process.io) {
            (Some((read, written)), Some((read_before, written_before))) => {
                r.read_bytes = sat32(delta(read, read_before));
                r.written_bytes = sat32(delta(written, written_before));
            }
            (Some(_), None) => {}
            (None, _) => r.flags |= flags::NO_IO,
        }

        // disk and machine
        let m = &sample.machine;
        match m.volume {
            Some((size, free)) => {
                r.volume_size = size;
                r.volume_free = free;
            }
            None => r.flags |= flags::NO_MACHINE,
        }
        match m.memory_mib {
            Some((total, free)) => {
                r.machine_memory_mib = total;
                r.machine_memory_free_mib = free;
            }
            None => r.flags |= flags::NO_MACHINE,
        }
        match m.load_x100 {
            Some(load) => r.load_x100 = load,
            None => r.flags |= flags::NO_MACHINE,
        }
        r.cpus = m.cpus;

        // store
        match &sample.store {
            None => r.flags |= flags::NO_STORE,
            Some(s) => {
                r.store_size = s.store_size;
                r.store_limit = s.store_limit;
                r.limit_kind = s.limit_kind;
                r.cannot_grow = s.cannot_grow as u8;
                r.compactor = s.compactor as u8;
                r.prior_shutdown = s.prior_shutdown;
                r.sessions = sat16(s.sessions as u64);
                r.recycled_queue = sat16(s.recycled_queue as u64);
                r.segments = s.segments;
                r.segments_free = s.segments_free;
                r.segments_active = s.segments_active;
                r.segments_read_only = s.segments_read_only;
                r.segments_pending = s.segments_pending;
                r.segments_queued = s.segments_queued;
                r.segments_pinned = s.segments_pinned;
                r.segments_compactable = s.segments_compactable;
                r.reclaimable = s.reclaimable;
                r.oldest_reader_lag = s.oldest_reader_lag;
                r.compactor_heartbeat_age_ms = sat32(s.compactor_heartbeat_age_ms);
                r.control_block_zones = sat16(s.control_block_zones as u64);
                // The store's threshold is 64 bits wide: its high half.
                r.cache_difficulty = (s.cache_difficulty >> 32) as u32;
                // (a store that appeared since the previous sample has no
                // totals to take a difference from)
                if let Some(b) = before.store.as_ref() {
                    r.store_written = sat32(delta(s.bytes_written, b.bytes_written));
                    r.mlock_failures = sat16(delta(s.mlock_failures, b.mlock_failures));
                    for kind in 0..OPERATIONS {
                        r.set_operation(kind, sat32(delta(s.operations[kind], b.operations[kind])));
                    }
                }
            }
        }

        self.previous = Some(*sample);
        self.last_time = time;
        self.seq = self.seq.wrapping_add(1);
        self.started = true;
        self.was_off = false;
        r
    }
}

/// A subscriber of the stream as the sampler sees it. The sampler calls it
/// on its own thread; an implementation queues the frame for its connection
/// and returns at once.
pub trait Sink: Send + Sync {
    /// Takes a frame. `false`: the subscriber is too far behind (or gone);
    /// the sampler closes it and forgets it.
    fn frame(&self, data: Vec<u8>) -> bool;
    /// Closes the connection; what waits to be written is dropped.
    fn close(&self, reason: &'static str);
    /// The connection is still there.
    fn alive(&self) -> bool;
}

/// What a range request gets: the answer's bytes, or why not.
pub type RangeDone = Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>;

#[derive(Default)]
struct Control {
    stop: bool,
    /// Subscribers that have not had their backfill yet.
    joining: Vec<Arc<dyn Sink>>,
    ranges: Vec<(RangePlan, RangeDone)>,
    /// The sampler should look at the control block now.
    poke: bool,
}

struct Shared {
    control: Mutex<Control>,
    wake: Condvar,
    /// The recorder setting as last asked for; the sampler writes it to the
    /// file's header.
    enabled: AtomicBool,
    subscribers: AtomicU32,
    records: AtomicU64,
    /// Nanoseconds the sampler spent working (not sleeping) in total, and
    /// in its longest turn.
    busy_ns: AtomicU64,
    worst_ns: AtomicU64,
}

impl Shared {
    fn control(&self) -> std::sync::MutexGuard<'_, Control> {
        self.control.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// How the service did, for the node's status and for tests.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ServiceStats {
    pub enabled: bool,
    pub subscribers: u32,
    pub records: u64,
    pub busy_ns: u64,
    pub worst_ns: u64,
}

/// The running health service: the sampler thread and the way to it.
pub struct Service {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// What [`Service::start`] found when it opened the ring.
pub use super::ring::Opened;

impl Service {
    /// Opens (or makes) the ring file `path` and starts the sampler thread
    /// `health`. The recorder is on or off as the file's header says; when
    /// it is off the thread samples nothing and only serves the stream's
    /// subscribers (a backfill and the notice) and range requests.
    pub fn start(
        path: &Path,
        capacity: u32,
        sources: Box<dyn Sources>,
        clock: Arc<dyn Clock>,
    ) -> std::io::Result<(Service, Opened)> {
        let started_ms = clock.unix_ms();
        let (ring, opened) = Ring::open(path, capacity, started_ms / 1000)?;
        let enabled = ring.enabled()?;
        let shared = Arc::new(Shared {
            control: Mutex::new(Control::default()),
            wake: Condvar::new(),
            enabled: AtomicBool::new(enabled),
            subscribers: AtomicU32::new(0),
            records: AtomicU64::new(0),
            busy_ns: AtomicU64::new(0),
            worst_ns: AtomicU64::new(0),
        });
        let thread = std::thread::Builder::new().name("health".to_string()).spawn({
            let shared = shared.clone();
            move || {
                let mut recorder = Recorder::new();
                if !enabled {
                    recorder.turned_off();
                }
                Sampler {
                    ring,
                    sources,
                    clock,
                    shared,
                    recorder,
                    subscribers: Vec::new(),
                    enabled,
                    segments: Vec::new(),
                    segment_words: Vec::new(),
                    segments_sent_at: 0,
                    write_error: None,
                    seen_ms: started_ms,
                    clock_back: false,
                }
                .run((started_ms / 1000 + 1) * 1000)
            }
        })?;
        Ok((
            Service {
                shared,
                thread: Some(thread),
            },
            opened,
        ))
    }

    /// The recorder setting.
    pub fn enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::Relaxed)
    }
    /// Turns the recorder on or off. The sampler thread writes the byte to
    /// the file's header and starts or stops sampling; the caller does not
    /// wait for it.
    pub fn set_enabled(&self, enabled: bool) {
        self.shared.enabled.store(enabled, Ordering::Relaxed);
        self.poke();
    }
    /// Adds a subscriber of the stream. The sampler thread sends it the
    /// backfill and what follows.
    pub fn subscribe(&self, sink: Arc<dyn Sink>) {
        let mut control = self.shared.control();
        control.joining.push(sink);
        control.poke = true;
        drop(control);
        self.shared.wake.notify_one();
    }
    /// Answers a range from the ring on the sampler thread; `done` is
    /// called there with the answer.
    pub fn range(&self, plan: RangePlan, done: RangeDone) {
        let mut control = self.shared.control();
        control.ranges.push((plan, done));
        control.poke = true;
        drop(control);
        self.shared.wake.notify_one();
    }
    fn poke(&self) {
        self.shared.control().poke = true;
        self.shared.wake.notify_one();
    }
    pub fn stats(&self) -> ServiceStats {
        ServiceStats {
            enabled: self.enabled(),
            subscribers: self.shared.subscribers.load(Ordering::Relaxed),
            records: self.shared.records.load(Ordering::Relaxed),
            busy_ns: self.shared.busy_ns.load(Ordering::Relaxed),
            worst_ns: self.shared.worst_ns.load(Ordering::Relaxed),
        }
    }
    /// Subscribers of the stream now.
    pub fn subscribers(&self) -> u32 {
        self.shared.subscribers.load(Ordering::Relaxed)
    }
}

impl Drop for Service {
    /// Stops the sampler thread and waits for it (it finishes the turn it
    /// is in: a sample takes well under a second).
    fn drop(&mut self) {
        self.shared.control().stop = true;
        self.shared.wake.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Sampler {
    ring: Ring,
    sources: Box<dyn Sources>,
    clock: Arc<dyn Clock>,
    shared: Arc<Shared>,
    recorder: Recorder,
    subscribers: Vec<Arc<dyn Sink>>,
    /// The recorder setting as this thread last applied it.
    enabled: bool,
    segments: Vec<frame::Segment>,
    /// The first word of each entry of the segments frame last sent.
    segment_words: Vec<u32>,
    /// Unix second of the segments frame last sent to everyone.
    segments_sent_at: u64,
    /// The last write failed, with these words.
    write_error: Option<String>,
    /// The clock as last read, and whether it was seen to go back since
    /// the last record.
    seen_ms: u64,
    clock_back: bool,
}

impl Sampler {
    /// `target_ms`: the first whole second after the service started.
    fn run(mut self, mut target_ms: u64) {
        loop {
            // Wait for the second, or for something to do.
            let (stop, joining, ranges) = {
                let mut control = self.shared.control();
                loop {
                    if control.stop || control.poke {
                        break;
                    }
                    if !self.enabled {
                        // Off: nothing is due until someone asks.
                        control = self.shared.wake.wait(control).unwrap_or_else(|e| e.into_inner());
                        continue;
                    }
                    let now = self.clock.unix_ms();
                    if now < self.seen_ms {
                        // The clock went back: the next record says so, and
                        // is due at the next whole second of the new time.
                        self.clock_back = true;
                        target_ms = (now / 1000 + 1) * 1000;
                    }
                    self.seen_ms = now;
                    if now >= target_ms {
                        break;
                    }
                    let wait = self.clock.wait_for(target_ms).max(Duration::from_micros(200));
                    control = self
                        .shared
                        .wake
                        .wait_timeout(control, wait)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
                control.poke = false;
                (
                    control.stop,
                    std::mem::take(&mut control.joining),
                    std::mem::take(&mut control.ranges),
                )
            };
            let started = std::time::Instant::now();
            // The setting, if it was changed.
            let wanted = self.shared.enabled.load(Ordering::Relaxed);
            if wanted != self.enabled {
                self.apply_enabled(wanted);
                target_ms = (self.clock.unix_ms() / 1000 + 1) * 1000;
            }
            if stop {
                // What was asked for is answered before the thread ends.
                for (_, done) in ranges {
                    done(Err("the node is stopping".to_string()));
                }
                return;
            }
            for sink in joining {
                self.join(sink);
            }
            for (plan, done) in ranges {
                done(reduce::range(&self.ring, &plan).map_err(|e| e.to_string()));
            }
            if self.enabled {
                let now = self.clock.unix_ms();
                if now >= target_ms {
                    self.sample(now / 1000);
                    // (from the second sampled, not from the clock now: a
                    // sample that ran into the next second is followed at
                    // once by that second's)
                    target_ms = (now / 1000 + 1) * 1000;
                }
            }
            let ns = started.elapsed().as_nanos() as u64;
            self.shared.busy_ns.fetch_add(ns, Ordering::Relaxed);
            self.shared.worst_ns.fetch_max(ns, Ordering::Relaxed);
        }
    }

    fn apply_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if let Err(e) = self.ring.set_enabled(enabled) {
            log::warn!(target: "psinode", "health: the recorder setting was not written to {}: {e}", self.ring.path().display());
        }
        log::info!(target: "psinode", "health: recorder turned {}", if enabled { "on" } else { "off" });
        if !enabled {
            self.recorder.turned_off();
            self.send_all(|| frame::notice(frame::NOTICE_OFF));
        }
    }

    /// Hands a frame to every subscriber; one that does not take it is
    /// closed and forgotten.
    fn send_all(&mut self, make: impl Fn() -> Vec<u8>) {
        self.subscribers.retain(|sink| {
            if !sink.alive() {
                return false;
            }
            if sink.frame(make()) {
                return true;
            }
            sink.close("too slow");
            false
        });
        self.shared.subscribers.store(self.subscribers.len() as u32, Ordering::Relaxed);
    }

    /// A new subscriber: the backfill, the segments, and the notice if
    /// there is one to give.
    fn join(&mut self, sink: Arc<dyn Sink>) {
        let now = self.clock.unix_ms() / 1000;
        let mut records: Vec<[u8; RECORD_SIZE]> = Vec::new();
        let span = frame::BACKFILL_SECONDS.min(self.ring.capacity() as u64);
        // The last 300 seconds, the current one included.
        let first = (now + 1).saturating_sub(span);
        if let Err(e) = self.ring.for_each(first, now + 1, |r| records.push(*r)) {
            log::warn!(target: "psinode", "health: the ring could not be read: {e}");
        }
        let mut ok = sink.frame(frame::backfill(&records));
        if ok && self.enabled {
            if let Some(now_ms) = self.sources.segments(&mut self.segments) {
                ok = sink.frame(frame::segments(now, now_ms, &self.segments));
            }
        }
        if ok && !self.enabled {
            ok = sink.frame(frame::notice(frame::NOTICE_OFF));
        }
        if ok {
            if let Some(error) = &self.write_error {
                ok = sink.frame(frame::notice(&format!("{}{error}", frame::NOTICE_WRITE_ERROR)));
            }
        }
        if ok {
            // (connections that ended while nothing was being sent)
            self.subscribers.retain(|s| s.alive());
            self.subscribers.push(sink);
            self.shared.subscribers.store(self.subscribers.len() as u32, Ordering::Relaxed);
        } else {
            sink.close("too slow");
        }
    }

    /// One sample: the record into the ring and to the subscribers; the
    /// segments if they are due and have changed.
    fn sample(&mut self, time: u64) {
        let mut sample = self.sources.sample();
        // The stream's own subscribers are WebSockets too (they are not in
        // the node's socket set, which is where the node thread counts).
        sample.node.websockets = sample.node.websockets.saturating_add(self.subscribers.len() as u32);
        let record = self.recorder.record(time, &sample, std::mem::take(&mut self.clock_back)).encode();
        match self.ring.write(&record) {
            Ok(()) => self.write_error = None,
            Err(e) => {
                let error = e.to_string();
                // Said once per failure, not once a second.
                if self.write_error.as_ref() != Some(&error) {
                    log::warn!(target: "psinode", "health: {} could not be written: {error}", self.ring.path().display());
                    let text = format!("{}{error}", frame::NOTICE_WRITE_ERROR);
                    self.send_all(|| frame::notice(&text));
                    self.write_error = Some(error);
                }
            }
        }
        self.shared.records.fetch_add(1, Ordering::Relaxed);
        if self.subscribers.is_empty() {
            return;
        }
        self.send_all(|| frame::record(&record));
        if self.subscribers.is_empty() || time < self.segments_sent_at + frame::SEGMENTS_EVERY && time >= self.segments_sent_at {
            return;
        }
        if let Some(now_ms) = self.sources.segments(&mut self.segments) {
            // Changed: another number of segments, or another flags and
            // freed word of one. (Ages change every second; they do not
            // count.)
            let same = self.segments.len() == self.segment_words.len()
                && self
                    .segments
                    .iter()
                    .zip(&self.segment_words)
                    .all(|(segment, word)| frame::segment_word(segment) == *word);
            if !same {
                self.segment_words.clear();
                self.segment_words.extend(self.segments.iter().map(frame::segment_word));
                self.segments_sent_at = time;
                let bytes = frame::segments(time, now_ms, &self.segments);
                self.send_all(|| bytes.clone());
            }
        }
    }
}
