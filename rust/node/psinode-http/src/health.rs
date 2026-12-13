//! The node's health service as the HTTP server holds it
//! (gofractally/psibase#2396): where the sampler's figures come from on a
//! real node ([`SystemSources`]), and what the routes under
//! `/native/admin/health/` need ([`Health`]). The record, the ring and the
//! sampler thread are `psinode_native::health`; the format is
//! `doc/node-files/health-ring.md`.
//!
//! # Where each figure comes from
//!
//! Everything is read on the sampler thread, once a second:
//!
//! * the chain's figures, peers and the socket set's WebSockets: the node
//!   thread's block of counters (`psinode_native::health::counters`);
//! * open connections, requests answered and their time: the sum of every
//!   service thread's own block ([`crate::threads::ThreadStats`]: `open`,
//!   `answered`, `answer_us`);
//! * the six kinds of memory: [`crate::perf`]'s measurement, made here (not
//!   through the cache of `/native/admin/perf`, whose lock a request
//!   holds) and reused for 100 times what it cost, as that cache does;
//! * processor time and major faults: `getrusage(RUSAGE_SELF)`;
//! * threads, storage bytes read and written: `/proc/self/stat` and
//!   `/proc/self/io` on Linux; `proc_pidinfo(PROC_PIDTASKINFO)` and
//!   `proc_pid_rusage(RUSAGE_INFO_V2)` on macOS;
//! * the volume: `statvfs` of the store's directory (`f_blocks` and
//!   `f_bavail` times `f_frsize`);
//! * machine memory: `/proc/meminfo` `MemTotal` and `MemAvailable` on
//!   Linux; on macOS `hw.memsize` and, as "available", the free and the
//!   inactive pages of `host_statistics64(HOST_VM_INFO64)` (what the
//!   system can hand out without compressing or swapping; purgeable and
//!   file-backed active pages are not counted, so it is a low estimate);
//! * load: `getloadavg`; processors: `available_parallelism`;
//! * the store: psitri's passive health reader (no lock a writer takes);
//!   segment ages against the store's clock, which is the machine's
//!   monotonic clock (`CLOCK_MONOTONIC_RAW` on macOS, `CLOCK_MONOTONIC` on
//!   Linux).

use crate::node::Executor;
use crate::threads::ThreadsStatus;
use psinode_native::health::frame::Segment;
use psinode_native::health::info::StoreSizes;
use psinode_native::health::sampler::{
    MachineTotals, ProcessTotals, Sample, Service, Sources, StoreTotals, SystemClock,
};
use psinode_native::health::{counters, ring};
use psinode_storage::{HealthReader, SegmentHealth};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// The HTTP threads' counters, once the server has started.
pub type ThreadsCell = Arc<OnceLock<Arc<ThreadsStatus>>>;

/// The sampler's sources on a real node.
pub struct SystemSources {
    store: Option<HealthReader>,
    /// The store's directory: whose mappings are "database" memory, and
    /// whose volume is reported.
    directory: PathBuf,
    threads: ThreadsCell,
    cpus: u16,
    /// The last memory measurement, when it was made and what it cost.
    memory: Option<([u64; 6], Instant, Duration)>,
    segment_buffer: Vec<SegmentHealth>,
}

/// A memory measurement is reused for this many times what it cost.
const MEMORY_REUSE_FACTOR: u32 = 100;

impl SystemSources {
    pub fn new(
        store: Option<HealthReader>,
        directory: &Path,
        threads: ThreadsCell,
    ) -> SystemSources {
        SystemSources {
            store,
            // (perf.rs compares resolved paths)
            directory: directory
                .canonicalize()
                .unwrap_or_else(|_| directory.to_path_buf()),
            threads,
            cpus: std::thread::available_parallelism()
                .map_or(0, |n| n.get().min(u16::MAX as usize) as u16),
            memory: None,
            segment_buffer: Vec::new(),
        }
    }

    fn memory(&mut self) -> Option<[u64; 6]> {
        if let Some((value, at, cost)) = &self.memory {
            if at.elapsed() < *cost * MEMORY_REUSE_FACTOR {
                return Some(*value);
            }
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let start = Instant::now();
            let m = crate::perf::measure_memory(&crate::perf::engine_ranges(), &self.directory)?;
            let value = [
                m.database.unwrap_or(0),
                m.code,
                m.data,
                m.wasm_memory,
                m.wasm_code,
                m.unclassified,
            ];
            self.memory = Some((value, Instant::now(), start.elapsed()));
            Some(value)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            None
        }
    }
}

impl Sources for SystemSources {
    fn sample(&mut self) -> Sample {
        let mut process = sys::process();
        process.memory = self.memory();
        let mut machine = sys::machine();
        machine.volume = sys::volume(&self.directory);
        machine.cpus = self.cpus;
        Sample {
            node: counters::node().sample(),
            http: self.threads.get().map(|t| t.health()).unwrap_or_default(),
            process,
            machine,
            store: self
                .store
                .as_ref()
                .and_then(|r| r.sample())
                .map(|h| StoreTotals::of(&h)),
        }
    }

    fn segments(&mut self, out: &mut Vec<Segment>) -> Option<u64> {
        out.clear();
        let reader = self.store.as_ref()?;
        let count = reader.sample()?.segment_count as usize;
        self.segment_buffer.resize(count, SegmentHealth::default());
        let n = reader.segments(&mut self.segment_buffer)?;
        out.extend(self.segment_buffer[..n].iter().map(|s| Segment {
            flags: s.flags,
            freed: s.freed,
            vage_ms: s.vage,
        }));
        Some(sys::store_clock_ms())
    }
}

/// The health service of a node, as the routes use it.
pub struct Health {
    pub service: Service,
    threads: ThreadsCell,
    executor: OnceLock<Arc<dyn Executor>>,
    /// Writes the recorder's setting to the node's config file
    /// (`health-recorder`), so that it holds across a restart. `None`: the
    /// node has no config file to write (tests).
    persist: Option<PersistRecorder>,
    /// The store's segment size and compactor thresholds, read from the
    /// store once at start (its configuration does not change while the
    /// node runs). `None`: there was no open store to ask.
    store_sizes: Option<StoreSizes>,
    /// How long a subscriber of the stream may go without a write while
    /// frames wait, milliseconds.
    stream_idle_ms: std::sync::atomic::AtomicU64,
}

/// What writes the recorder's setting where the node reads it at its next
/// start; `Err` is why it could not.
pub type PersistRecorder = Box<dyn Fn(bool) -> Result<(), String> + Send + Sync>;

/// What a change of the recorder's setting did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecorderChange {
    /// The recorder was on and is off: the record (the ring file) is
    /// removed.
    pub removed: bool,
    /// The setting is where the node reads it at its next start. `false`:
    /// it could not be written and holds until the node stops.
    pub persisted: bool,
}

impl Health {
    /// Starts the sampler with the real sources and, unless the record is
    /// off, opens `<directory>/health.ring` (a file that is not a ring is
    /// put aside and a new one made; a ring of another length is made anew
    /// with the records that fit; all are logged). `span`, `enabled`: the
    /// node's `health-span` and `health-recorder`. `database`: the node's.
    pub fn start(
        directory: &Path,
        database: &psinode_native::db::SharedDatabase,
        span: u32,
        enabled: bool,
        persist: Option<PersistRecorder>,
    ) -> std::io::Result<Health> {
        let threads: ThreadsCell = Arc::new(OnceLock::new());
        let sources = SystemSources::new(
            database.health_reader(),
            &database.directory(),
            threads.clone(),
        );
        let mut health = Self::start_with(
            &directory.join(ring::FILE_NAME),
            span,
            enabled,
            Box::new(sources),
            Arc::new(SystemClock),
            threads,
            database.store_sizes(),
        )?;
        health.persist = persist;
        Ok(health)
    }

    /// The same with the sources, the clock and the store's sizes given
    /// (tests).
    pub fn start_with(
        path: &Path,
        span: u32,
        enabled: bool,
        sources: Box<dyn Sources>,
        clock: Arc<dyn psinode_native::health::Clock>,
        threads: ThreadsCell,
        store_sizes: Option<StoreSizes>,
    ) -> std::io::Result<Health> {
        let (service, opened) = Service::start(path, span, enabled, sources, clock)?;
        match opened {
            None => log::info!(target: "psinode", "health: the record is off ({}): no {}",
                if span == 0 { "health-span = 0" } else { "health-recorder = off" }, ring::FILE_NAME),
            Some(ring::Opened::Existing) => {}
            Some(ring::Opened::Created) => {
                log::info!(target: "psinode", "health: made {}", path.display())
            }
            Some(ring::Opened::Replaced(why, aside)) => log::warn!(target: "psinode",
                "health: {} was not a health ring ({why}); it is now {} and a new file was made",
                path.display(), aside.display()),
            Some(ring::Opened::Resized { from, kept }) => log::info!(target: "psinode",
                "health: {} held {from} seconds and now holds {span} (health-span); {kept} records were kept",
                path.display()),
        }
        Ok(Health {
            service,
            threads,
            executor: OnceLock::new(),
            persist: None,
            store_sizes,
            stream_idle_ms: std::sync::atomic::AtomicU64::new(
                crate::websocket::MAX_HEALTH_PENDING_MS,
            ),
        })
    }

    /// What a range is clipped to, seconds: the configured span, which is
    /// the capacity of the ring whenever the node holds one; a week when
    /// the span is 0 (there is never a ring then, and every bucket is
    /// empty).
    pub fn range_span(&self) -> u32 {
        match self.service.span() {
            0 => ring::MAX_CAPACITY,
            span => span,
        }
    }
    /// For tests: what writes the recorder's setting.
    pub fn set_persist(&mut self, persist: PersistRecorder) {
        self.persist = Some(persist);
    }
    /// Turns the recorder on or off (`PUT /native/admin/health/recorder`)
    /// and writes the setting to the node's config file. `Err`: on was
    /// asked for and the span is 0; nothing changed.
    pub fn set_recorder(&self, enabled: bool) -> Result<RecorderChange, &'static str> {
        let before = self.service.set_enabled(enabled)?;
        let persisted = match &self.persist {
            None => true,
            Some(persist) => match persist(enabled) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!(target: "psinode",
                        "health: the recorder is {} until the node stops: the setting could not be written to the config file: {e}",
                        if enabled { "on" } else { "off" });
                    false
                }
            },
        };
        Ok(RecorderChange {
            removed: before && !enabled,
            persisted,
        })
    }
    /// The body of `GET /native/admin/health/info`, or `None` when the
    /// store's sizes are not known.
    pub fn info(&self) -> Option<String> {
        let sizes = self.store_sizes.as_ref()?;
        Some(psinode_native::health::info::body(
            self.service.capacity(),
            sizes,
            self.service.enabled(),
            self.service.span(),
        ))
    }
    pub fn stream_idle_ms(&self) -> u64 {
        self.stream_idle_ms
            .load(std::sync::atomic::Ordering::Relaxed)
    }
    /// For tests: another limit than [`crate::websocket::MAX_HEALTH_PENDING_MS`]
    /// for the streams accepted from now on.
    pub fn set_stream_idle_ms(&self, ms: u64) {
        self.stream_idle_ms
            .store(ms, std::sync::atomic::Ordering::Relaxed);
    }

    /// The server has started: its threads' counters, and the way back
    /// onto the node thread for an answer made elsewhere.
    pub fn attach(&self, threads: Arc<ThreadsStatus>, executor: Arc<dyn Executor>) {
        let _ = self.threads.set(threads);
        let _ = self.executor.set(executor);
    }
    pub fn executor(&self) -> Option<&Arc<dyn Executor>> {
        self.executor.get()
    }
}

/// The system calls.
pub mod sys {
    use super::{MachineTotals, ProcessTotals};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    fn micros(t: libc::timeval) -> u64 {
        t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64
    }

    /// Processor time, major faults, threads and storage I/O of this
    /// process. (`memory` is the caller's.)
    pub fn process() -> ProcessTotals {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        // SAFETY: a valid rusage to fill.
        unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
        let (threads, io) = threads_and_io();
        ProcessTotals {
            memory: None,
            cpu_user_us: micros(usage.ru_utime),
            cpu_system_us: micros(usage.ru_stime),
            threads,
            major_page_faults: usage.ru_majflt.max(0) as u64,
            io,
        }
    }

    #[cfg(target_os = "linux")]
    fn threads_and_io() -> (u32, Option<(u64, u64)>) {
        // Field 20 of /proc/self/stat, counted from the last ')': the
        // second field is the name and may hold anything.
        let threads = std::fs::read_to_string("/proc/self/stat")
            .ok()
            .and_then(|stat| {
                let rest = &stat[stat.rfind(')')? + 1..];
                rest.split_ascii_whitespace().nth(17)?.parse::<u32>().ok()
            })
            .unwrap_or(0);
        let io = std::fs::read_to_string("/proc/self/io")
            .ok()
            .and_then(|io| {
                let field = |name: &str| {
                    io.lines()
                        .find_map(|line| line.strip_prefix(name))
                        .and_then(|value| value.trim().parse::<u64>().ok())
                };
                Some((field("read_bytes:")?, field("write_bytes:")?))
            });
        (threads, io)
    }

    #[cfg(target_os = "macos")]
    fn threads_and_io() -> (u32, Option<(u64, u64)>) {
        // SAFETY: both calls fill a struct of the size given for this
        // process.
        unsafe {
            let pid = libc::getpid();
            let mut task: libc::proc_taskinfo = std::mem::zeroed();
            let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
            let threads = if libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTASKINFO,
                0,
                &mut task as *mut _ as *mut libc::c_void,
                size,
            ) == size
            {
                task.pti_threadnum.max(0) as u32
            } else {
                0
            };
            let mut usage: libc::rusage_info_v2 = std::mem::zeroed();
            let io = (libc::proc_pid_rusage(
                pid,
                libc::RUSAGE_INFO_V2,
                &mut usage as *mut _ as *mut libc::rusage_info_t,
            ) == 0)
                .then_some((usage.ri_diskio_bytesread, usage.ri_diskio_byteswritten));
            (threads, io)
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn threads_and_io() -> (u32, Option<(u64, u64)>) {
        (0, None)
    }

    /// Size and available bytes of the volume `directory` is on.
    pub fn volume(directory: &Path) -> Option<(u64, u64)> {
        let path = std::ffi::CString::new(directory.as_os_str().as_bytes()).ok()?;
        let mut fs: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: a NUL-terminated path and a valid statvfs to fill.
        if unsafe { libc::statvfs(path.as_ptr(), &mut fs) } != 0 {
            return None;
        }
        let unit = fs.f_frsize as u64;
        Some((fs.f_blocks as u64 * unit, fs.f_bavail as u64 * unit))
    }

    /// Machine memory and load. (`volume` and `cpus` are the caller's.)
    pub fn machine() -> MachineTotals {
        let mut load = [0f64; 1];
        // SAFETY: room for one average.
        let load_x100 = (unsafe { libc::getloadavg(load.as_mut_ptr(), 1) } == 1)
            .then(|| (load[0] * 100.0).clamp(0.0, u16::MAX as f64) as u16);
        MachineTotals {
            volume: None,
            memory_mib: machine_memory(),
            load_x100,
            cpus: 0,
        }
    }

    #[cfg(target_os = "linux")]
    fn machine_memory() -> Option<(u32, u32)> {
        let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb = |name: &str| {
            meminfo
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .and_then(|value| {
                    value
                        .trim()
                        .trim_end_matches("kB")
                        .trim()
                        .parse::<u64>()
                        .ok()
                })
        };
        let mib = |kb: u64| (kb / 1024).min(u32::MAX as u64) as u32;
        Some((mib(kb("MemTotal:")?), mib(kb("MemAvailable:")?)))
    }

    #[cfg(target_os = "macos")]
    fn machine_memory() -> Option<(u32, u32)> {
        // SAFETY: sysctlbyname fills a u64 for hw.memsize;
        // host_statistics64 fills a vm_statistics64 of the count given.
        unsafe {
            let mut total = 0u64;
            let mut size = std::mem::size_of::<u64>();
            if libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                &mut total as *mut u64 as *mut libc::c_void,
                &mut size,
                std::ptr::null_mut(),
                0,
            ) != 0
            {
                return None;
            }
            let mut vm: libc::vm_statistics64 = std::mem::zeroed();
            let mut count = (std::mem::size_of::<libc::vm_statistics64>()
                / std::mem::size_of::<libc::integer_t>())
                as libc::mach_msg_type_number_t;
            #[allow(deprecated)]
            let host = libc::mach_host_self();
            if libc::host_statistics64(
                host,
                libc::HOST_VM_INFO64,
                &mut vm as *mut _ as *mut libc::integer_t,
                &mut count,
            ) != libc::KERN_SUCCESS
            {
                return None;
            }
            let page = libc::sysconf(libc::_SC_PAGESIZE).max(0) as u64;
            let available = (vm.free_count as u64 + vm.inactive_count as u64) * page;
            let mib = |bytes: u64| (bytes >> 20).min(u32::MAX as u64) as u32;
            Some((mib(total), mib(available)))
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn machine_memory() -> Option<(u32, u32)> {
        None
    }

    /// The clock the store stamps segments with, in milliseconds
    /// (psitri's `get_current_time_msec`).
    pub fn store_clock_ms() -> u64 {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        #[cfg(target_os = "macos")]
        let clock = libc::CLOCK_MONOTONIC_RAW;
        #[cfg(not(target_os = "macos"))]
        let clock = libc::CLOCK_MONOTONIC;
        // SAFETY: a valid timespec to fill.
        unsafe { libc::clock_gettime(clock, &mut ts) };
        ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
    }
}
