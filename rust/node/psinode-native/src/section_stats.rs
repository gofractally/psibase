//! Not in the C++: measurements of the sections of the node-local databases
//! (`checkoutSubjective` .. `commitSubjective`), for the questions of
//! gofractally/psibase#2276 and #2277: who opens sections and what they
//! write, how deep they nest, how long a thread is the writer of the
//! node-local root, and how long a thread waits to become it.
//!
//! One block of counters per database handle (so per thread), aligned to
//! its own cache lines; only the thread that owns the handle writes it
//! (plain load and store, no atomic read-modify-write) and a reader sums
//! the blocks. The list of blocks is behind a mutex that a thread takes
//! once, when it makes its handle, and that the reader takes to copy the
//! list (`Arc`s): never on the path of a section.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Bucket `i` counts times of less than `2^i` microseconds that are not in
/// a lower bucket; the last takes everything above.
pub const TIME_BUCKETS: usize = 26;
/// `depth[d]`: sections opened with `d` sections open around them, itself
/// included (1: outermost). The last takes everything deeper.
pub const DEPTH_BUCKETS: usize = 12;
const SERVICE_SLOTS: usize = 48;

#[inline]
fn bump(counter: &AtomicU64, n: u64) {
    counter.store(counter.load(Relaxed).wrapping_add(n), Relaxed);
}

#[derive(Default)]
pub struct Histogram {
    buckets: [AtomicU64; TIME_BUCKETS],
    count: AtomicU64,
    total_ns: AtomicU64,
    max_ns: AtomicU64,
}

impl Histogram {
    #[inline]
    fn record(&self, time: Duration) {
        let ns = time.as_nanos() as u64;
        let us = ns / 1000;
        let bucket = if us == 0 {
            0
        } else {
            (us.ilog2() as usize + 1).min(TIME_BUCKETS - 1)
        };
        bump(&self.buckets[bucket], 1);
        bump(&self.count, 1);
        bump(&self.total_ns, ns);
        if ns > self.max_ns.load(Relaxed) {
            self.max_ns.store(ns, Relaxed);
        }
    }
    fn add_to(&self, sum: &mut HistogramSum) {
        for (to, from) in sum.buckets.iter_mut().zip(&self.buckets) {
            *to += from.load(Relaxed);
        }
        sum.count += self.count.load(Relaxed);
        sum.total_ns += self.total_ns.load(Relaxed);
        sum.max_ns = sum.max_ns.max(self.max_ns.load(Relaxed));
    }
}

/// A histogram as a reader has it.
#[derive(Default, Clone)]
pub struct HistogramSum {
    pub buckets: [u64; TIME_BUCKETS],
    pub count: u64,
    pub total_ns: u64,
    pub max_ns: u64,
}

impl HistogramSum {
    /// The upper bound, in microseconds, of the bucket the `q`-th part of
    /// the times ends in (`0.5`: the median to within a factor of two).
    pub fn quantile_us(&self, q: f64) -> u64 {
        if self.count == 0 {
            return 0;
        }
        let rank = ((self.count as f64) * q).ceil().max(1.0) as u64;
        let mut seen = 0;
        for (i, n) in self.buckets.iter().enumerate() {
            seen += n;
            if seen >= rank {
                return if i + 1 == TIME_BUCKETS {
                    self.max_ns / 1000
                } else {
                    1u64 << i
                };
            }
        }
        self.max_ns / 1000
    }
    fn json(&self) -> String {
        format!(
            "{{\"count\":{},\"totalNs\":{},\"maxNs\":{},\"p50BelowUs\":{},\"p99BelowUs\":{},\"buckets\":[{}]}}",
            self.count,
            self.total_ns,
            self.max_ns,
            self.quantile_us(0.5),
            self.quantile_us(0.99),
            self.buckets.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
        )
    }
}

/// What one hold of the node-local root was made of, besides the service's
/// own code.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HoldDetail {
    /// The service whose section began the hold (0: native code).
    pub service: u64,
    /// Modules loaded or compiled during the hold, and the time that took.
    pub module_loads: u64,
    pub module_ns: u64,
    /// Instances made during the hold, and the time that took.
    pub instantiations: u64,
    pub instantiate_ns: u64,
    /// The time the holder waited for the memory databases.
    pub memory_wait_ns: u64,
    /// The time of the publication (the store's commit of the root).
    pub commit_ns: u64,
}

/// What became of the outermost sections one service opened.
#[derive(Default)]
struct ServiceSlot {
    /// The service's account number; 0: the slot is free. (The node's own
    /// sections are counted under [`NATIVE`].)
    service: AtomicU64,
    opened: AtomicU64,
    /// Of those, the ones that became the writer of the store's node-local
    /// root (they touched a persistent node-local database).
    took_root: AtomicU64,
    no_write: AtomicU64,
    persistent: AtomicU64,
    memory: AtomicU64,
    aborted: AtomicU64,
}

/// The "service" of a section that native code opened.
pub const NATIVE: u64 = u64::MAX;

/// How an outermost section ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Committed having changed no node-local row.
    NoWrite,
    /// Committed having changed `subjective` or `nativeSubjective` (the
    /// store's root is written), and `memory`: `session` or `nativeSession`
    /// too.
    Persistent { memory: bool },
    /// Committed having changed `session` or `nativeSession` only.
    Memory,
    /// Left without a commit.
    Aborted,
}

/// One thread's block.
#[repr(align(128))]
pub struct ThreadSections {
    thread: String,
    /// How long this thread was the writer of the node-local root, each
    /// time it was.
    hold: Histogram,
    /// How long it waited to become it, each time (the engine's
    /// `start_transaction` on the root).
    wait: Histogram,
    /// The longest hold of this thread, and what it was made of.
    longest_ns: AtomicU64,
    longest: [AtomicU64; 7],
    /// Holds during which a module was loaded or compiled, and the time
    /// of those loads.
    holds_loading: AtomicU64,
    loading_ns: AtomicU64,
    /// The same of the memory databases (`session`, `nativeSession`): how
    /// long this thread was their writer each time (a section from its
    /// first access of one to its end, a direct write), how long it waited
    /// to become it, and how long the published maps were locked for
    /// writing when it applied its changes.
    memory_hold: Histogram,
    memory_wait: Histogram,
    memory_apply: Histogram,
    depth: [AtomicU64; DEPTH_BUCKETS],
    max_depth: AtomicU64,
    services: [ServiceSlot; SERVICE_SLOTS],
    /// Sections of services that found no free slot.
    unslotted: AtomicU64,
}

static REGISTRY: Mutex<Vec<Arc<ThreadSections>>> = Mutex::new(Vec::new());

impl ThreadSections {
    /// The block of the calling thread's new database handle.
    pub fn register() -> Arc<ThreadSections> {
        let block = Arc::new(ThreadSections {
            thread: std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string(),
            hold: Histogram::default(),
            wait: Histogram::default(),
            longest_ns: AtomicU64::new(0),
            longest: Default::default(),
            holds_loading: AtomicU64::new(0),
            loading_ns: AtomicU64::new(0),
            memory_hold: Histogram::default(),
            memory_wait: Histogram::default(),
            memory_apply: Histogram::default(),
            depth: Default::default(),
            max_depth: AtomicU64::new(0),
            services: std::array::from_fn(|_| ServiceSlot::default()),
            unslotted: AtomicU64::new(0),
        });
        REGISTRY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(block.clone());
        block
    }
    #[inline]
    pub fn held(&self, time: Duration, detail: HoldDetail) {
        self.hold.record(time);
        if detail.module_loads != 0 {
            bump(&self.holds_loading, 1);
            bump(&self.loading_ns, detail.module_ns);
        }
        let ns = time.as_nanos() as u64;
        if ns > self.longest_ns.load(Relaxed) {
            self.longest_ns.store(ns, Relaxed);
            for (to, from) in self.longest.iter().zip([
                detail.service,
                detail.module_loads,
                detail.module_ns,
                detail.memory_wait_ns,
                detail.commit_ns,
                detail.instantiations,
                detail.instantiate_ns,
            ]) {
                to.store(from, Relaxed);
            }
        }
    }
    #[inline]
    pub fn waited(&self, time: Duration) {
        self.wait.record(time);
    }
    #[inline]
    pub fn memory_held(&self, time: Duration) {
        self.memory_hold.record(time);
    }
    #[inline]
    pub fn memory_waited(&self, time: Duration) {
        self.memory_wait.record(time);
    }
    #[inline]
    pub fn memory_applied(&self, time: Duration) {
        self.memory_apply.record(time);
    }
    #[inline]
    pub fn opened_at_depth(&self, depth: usize) {
        bump(&self.depth[depth.min(DEPTH_BUCKETS - 1)], 1);
        if depth as u64 > self.max_depth.load(Relaxed) {
            self.max_depth.store(depth as u64, Relaxed);
        }
    }
    fn slot(&self, service: u64) -> Option<&ServiceSlot> {
        let service = if service == 0 { NATIVE } else { service };
        let start = (service ^ (service >> 29)) as usize % SERVICE_SLOTS;
        for i in 0..SERVICE_SLOTS {
            let slot = &self.services[(start + i) % SERVICE_SLOTS];
            match slot.service.load(Relaxed) {
                found if found == service => return Some(slot),
                0 => {
                    slot.service.store(service, Relaxed);
                    return Some(slot);
                }
                _ => {}
            }
        }
        bump(&self.unslotted, 1);
        None
    }
    /// An outermost section of `service` (0: native code) was opened.
    pub fn opened(&self, service: u64) {
        if let Some(slot) = self.slot(service) {
            bump(&slot.opened, 1);
        }
    }
    /// An outermost section of `service` became the writer of the store's
    /// node-local root.
    pub fn took_root(&self, service: u64) {
        if let Some(slot) = self.slot(service) {
            bump(&slot.took_root, 1);
        }
    }
    /// And how it ended.
    pub fn ended(&self, service: u64, how: Ended) {
        let Some(slot) = self.slot(service) else {
            return;
        };
        match how {
            Ended::NoWrite => bump(&slot.no_write, 1),
            Ended::Persistent { memory } => {
                bump(&slot.persistent, 1);
                if memory {
                    bump(&slot.memory, 1);
                }
            }
            Ended::Memory => bump(&slot.memory, 1),
            Ended::Aborted => bump(&slot.aborted, 1),
        }
    }
}

/// The sum of every block whose thread has the same name, as JSON: for the
/// node's status target. `name_of`: an account number as text.
pub fn json(name_of: &dyn Fn(u64) -> String) -> String {
    let blocks: Vec<Arc<ThreadSections>> =
        REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    struct Sum {
        thread: String,
        handles: usize,
        hold: HistogramSum,
        wait: HistogramSum,
        longest_ns: u64,
        longest: [u64; 7],
        holds_loading: u64,
        loading_ns: u64,
        memory: [HistogramSum; 3],
        depth: [u64; DEPTH_BUCKETS],
        max_depth: u64,
        services: std::collections::BTreeMap<u64, [u64; 6]>,
        unslotted: u64,
    }
    let mut sums: Vec<Sum> = Vec::new();
    for block in &blocks {
        let pos = match sums.iter().position(|s| s.thread == block.thread) {
            Some(pos) => pos,
            None => {
                sums.push(Sum {
                    thread: block.thread.clone(),
                    handles: 0,
                    hold: HistogramSum::default(),
                    wait: HistogramSum::default(),
                    longest_ns: 0,
                    longest: [0; 7],
                    holds_loading: 0,
                    loading_ns: 0,
                    memory: Default::default(),
                    depth: [0; DEPTH_BUCKETS],
                    max_depth: 0,
                    services: Default::default(),
                    unslotted: 0,
                });
                sums.len() - 1
            }
        };
        let sum = &mut sums[pos];
        sum.handles += 1;
        block.hold.add_to(&mut sum.hold);
        block.wait.add_to(&mut sum.wait);
        let longest_ns = block.longest_ns.load(Relaxed);
        if longest_ns > sum.longest_ns {
            sum.longest_ns = longest_ns;
            sum.longest = std::array::from_fn(|i| block.longest[i].load(Relaxed));
        }
        sum.holds_loading += block.holds_loading.load(Relaxed);
        sum.loading_ns += block.loading_ns.load(Relaxed);
        block.memory_hold.add_to(&mut sum.memory[0]);
        block.memory_wait.add_to(&mut sum.memory[1]);
        block.memory_apply.add_to(&mut sum.memory[2]);
        for (to, from) in sum.depth.iter_mut().zip(&block.depth) {
            *to += from.load(Relaxed);
        }
        sum.max_depth = sum.max_depth.max(block.max_depth.load(Relaxed));
        sum.unslotted += block.unslotted.load(Relaxed);
        for slot in &block.services {
            let service = slot.service.load(Relaxed);
            if service == 0 {
                continue;
            }
            let row = sum.services.entry(service).or_insert([0; 6]);
            for (to, from) in row.iter_mut().zip([
                &slot.opened,
                &slot.no_write,
                &slot.persistent,
                &slot.memory,
                &slot.aborted,
                &slot.took_root,
            ]) {
                *to += from.load(Relaxed);
            }
        }
    }
    let threads: Vec<String> = sums
        .iter()
        .map(|s| {
            let services: Vec<String> = s
                .services
                .iter()
                .map(|(service, n)| {
                    let name = if *service == NATIVE { "(native)".to_string() } else { name_of(*service) };
                    format!(
                        "{{\"service\":\"{name}\",\"opened\":{},\"tookRoot\":{},\"noWrite\":{},\"persistent\":{},\"memory\":{},\"aborted\":{}}}",
                        n[0], n[5], n[1], n[2], n[3], n[4]
                    )
                })
                .collect();
            format!(
                "{{\"thread\":\"{}\",\"handles\":{},\"hold\":{},\"wait\":{},\"longestHold\":{},\"holdsLoadingModules\":{},\"moduleLoadNsInHolds\":{},\"memoryHold\":{},\"memoryWait\":{},\"memoryApply\":{},\"depth\":[{}],\"maxDepth\":{},\"unslotted\":{},\"services\":[{}]}}",
                s.thread,
                s.handles,
                s.hold.json(),
                s.wait.json(),
                format!(
                    "{{\"ns\":{},\"service\":\"{}\",\"moduleLoads\":{},\"moduleNs\":{},\"memoryWaitNs\":{},\"commitNs\":{},\"instantiations\":{},\"instantiateNs\":{}}}",
                    s.longest_ns,
                    match s.longest[0] {
                        0 => "(native)".to_string(),
                        service => name_of(service),
                    },
                    s.longest[1],
                    s.longest[2],
                    s.longest[3],
                    s.longest[4],
                    s.longest[5],
                    s.longest[6]
                ),
                s.holds_loading,
                s.loading_ns,
                s.memory[0].json(),
                s.memory[1].json(),
                s.memory[2].json(),
                s.depth.iter().map(u64::to_string).collect::<Vec<_>>().join(","),
                s.max_depth,
                s.unslotted,
                services.join(",")
            )
        })
        .collect();
    format!(
        "{{\"timeBuckets\":\"bucket i: less than 2^i microseconds\",\"threads\":[{}]}}",
        threads.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_fall_in_their_buckets_and_the_quantiles_follow() {
        let h = Histogram::default();
        for us in [0u64, 1, 1, 3, 3, 3, 3, 900, 70_000] {
            h.record(Duration::from_micros(us));
        }
        let mut sum = HistogramSum::default();
        h.add_to(&mut sum);
        assert_eq!(sum.count, 9);
        assert_eq!(sum.buckets[0], 1); // 0
        assert_eq!(sum.buckets[1], 2); // 1
        assert_eq!(sum.buckets[2], 4); // 2..3
        assert_eq!(sum.buckets[10], 1); // 512..1023
        assert_eq!(sum.buckets[17], 1); // 65536..131071
        assert_eq!(sum.quantile_us(0.5), 4);
        assert_eq!(sum.quantile_us(0.99), 1 << 17);
        assert_eq!(sum.max_ns, 70_000_000);
    }

    #[test]
    fn sections_are_counted_by_service_and_by_how_they_ended() {
        let block = ThreadSections::register();
        for _ in 0..3 {
            block.opened(7);
        }
        block.took_root(7);
        block.took_root(7);
        block.ended(7, Ended::NoWrite);
        block.ended(7, Ended::Persistent { memory: true });
        block.ended(7, Ended::Aborted);
        block.opened(0);
        block.ended(0, Ended::Memory);
        block.opened_at_depth(1);
        block.opened_at_depth(4);
        let text = json(&|n| format!("s{n}"));
        assert!(text.contains("{\"service\":\"s7\",\"opened\":3,\"tookRoot\":2,\"noWrite\":1,\"persistent\":1,\"memory\":1,\"aborted\":1}"), "{text}");
        assert!(text.contains("{\"service\":\"(native)\",\"opened\":1,\"tookRoot\":0,\"noWrite\":0,\"persistent\":0,\"memory\":1,\"aborted\":0}"), "{text}");
        assert!(text.contains("\"maxDepth\":4"), "{text}");
    }
}
