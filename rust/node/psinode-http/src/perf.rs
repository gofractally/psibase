//! The process statistics of `GET /native/admin/perf` (C++ `get_perf`,
//! `programs/psinode/main.cpp`): where the node's resident memory is and
//! how much processor time each thread has used. Node-local; nothing here
//! is consensus.
//!
//! # The answer (the C++ `Perf`, written as I-JSON)
//!
//! ```text
//! {"timestamp":<microseconds, monotonic>,
//!  "memory":{"database":<bytes>|null,"databaseAttribution":"file-backed"|"unavailable",
//!            "code":<bytes>,"data":<bytes>,"wasmMemory":<bytes>,
//!            "wasmCode":<bytes>,"unclassified":<bytes>} | null,
//!  "tasks":[{"id":<number>,"group":"chain"|"http"|"database"|"",
//!            "user":<microseconds>,"system":<microseconds>,
//!            "pageFaults":<count>,"read":<bytes>,"written":<bytes>}] | null,
//!  "events":{"written":<count>,"published":<count>,"dispatchLapped":<count>,
//!            "subscribers":<count>,"socketsShed":<count>,"socketsRefused":<count>} | null,
//!  "queryWaits":{"parked":<count>,"atBlock":<count>,"waitEnded":<count>,
//!                "sessionLimit":<count>,"noSession":<count>,"tooFar":<count>} | null,
//!  "callbackFailures":{"onTransaction":<count>,"onBlock":<count>,"callback":<count>}}
//! ```
//!
//! `events` is the C++ `EventStats` as far as this node has the thing
//! counted ([`EventStats`]); null when the node keeps no UI events.
//!
//! `queryWaits` is not in the C++ yet (gofractally/psibase#2425): the
//! queries that named a block to be answered at or after
//! ([`QueryWaits`]); null before the server has started.
//!
//! `callbackFailures` is not in the C++: the callbacks of the chain's
//! notify rows that failed since the node started, by the name the log
//! gives them ("onTransaction failed: ...";
//! `psinode_native::health::counters::CallbackFailures`). A failed
//! callback changes nothing else: the block goes on.
//!
//! An integer of 64 bits is written by PSIO's I-JSON rule, as the C++ node
//! writes it: a number up to 2^53 - 1, a decimal string beyond ([`I`]). A
//! reader takes either. `id` is always a number.
//!
//! On Linux the C++ node sums `Rss` of `/proc/self/smaps` per mapping:
//! a mapping inside a range the wasm engine reported is `wasmCode` or
//! `wasmMemory`; a mapping of a file inside the database directory is
//! `database`; of what is left, an executable mapping is `code`, a mapping
//! of a file is `data`, and the rest (anonymous memory, `[heap]`,
//! `[stack]`) is `unclassified`. A mapping is counted whole, for the
//! first range it intersects. The Rust node does the same (below,
//! "Linux").
//!
//! # The wasm engine's ranges
//!
//! The C++ node asks its engine: `SharedState::codeSpan()` (every cached
//! module's allocator and code span, under the cache's mutex) and
//! `linearMemorySpan()` (each execution memory's span, under the shared
//! state's mutex). psizam's own engines answer; the C++ wasmtime engine
//! answers with nothing ("wasmtime owns its code and memory mappings"), so
//! a C++ node on wasmtime reports 0 for both. The Rust node, which is on
//! wasmtime, keeps the ranges itself: `psizam::engine::ranges` (the
//! reservation of each instance pool, found once when the engine is made; the memory
//! of each live instance outside a pool, in a list per thread; the image
//! of each loaded module). [`engine_ranges`] takes them, sorted, for each
//! measurement on both platforms.
//!
//! # Linux
//!
//! **Memory.** `/proc/self/smaps` is read whole and each mapping's `Rss`
//! goes to a group by the rule above ([`procfs::classify_smaps`]), with the
//! engine's ranges and the database directory resolved (`canonicalize`).
//! The groups are what the mappings add up to; nothing is a remainder.
//! The kernel walks the page tables of every mapping to answer, so the
//! result is kept and reused as on macOS (100 times its cost). The C++
//! node reads it again on every request.
//!
//! **Threads.** For each entry of `/proc/self/task`: `stat` gives the
//! thread id, `majflt` (field 12), `utime` and `stime` (fields 14 and 15,
//! in clock ticks; `sysconf(_SC_CLK_TCK)` a second, converted to
//! microseconds as the C++ does); `comm` the name; `io` `read_bytes` and
//! `write_bytes` (0 if the file cannot be read). The fields of `stat` are
//! counted from the LAST `)`: the second field is the name in parentheses
//! and a name may hold spaces and parentheses. (The C++ splits the line on
//! white space, so a thread named `a b` shifts every field by one there.)
//! A thread whose `stat` cannot be read has ended and is left out. `group`
//! is as on macOS; the node's own thread is the one the caller names (the
//! C++ takes the process's first thread).
//!
//! # macOS (the algorithm; `programs/psinode/main.cpp` has the same one
//! # under `__APPLE__`, step for step)
//!
//! **Memory.**
//!
//! 0. *Footprint mode.* The sysctl `vm.self_region_footprint` is set to 1
//!    for the duration of steps 1 and 2 and then put back. With it the
//!    kernel counts, as a region's `pages_resident`, the pages that are in
//!    THIS process's page tables: what Linux calls Rss. Without it the
//!    count is of the pages of the mapped object that are in memory for
//!    anyone (for a file: its pages in the file cache, touched by this
//!    process or not), which is not the question. If the sysctl cannot be
//!    set there is no answer: `memory` is null.
//! 1. *Ranges.* The caller gives address ranges whose group it knows (the
//!    wasm engine's code and linear memories, see above), sorted. A cursor goes through them: the region at or after
//!    the cursor is asked for with `mach_vm_region_recurse` (full info; a
//!    submap is entered: depth + 1, same address). While that region
//!    starts before the range ends, `pages_resident` times the page size
//!    is added to the range's group and the cursor moves to the region's
//!    end, so a region is counted once, for the first range it
//!    intersects (the C++ rule on Linux).
//!
//!    Compiled code (`wasmCode`) is not asked for by region but with
//!    `mincore` over the range: the pages of it that are in memory. The
//!    engine maps a module's image once and then gives its parts their
//!    protections, which leaves several regions on one memory object, and
//!    for a region whose object is mapped more than once the kernel goes
//!    through every region of the process to tell whether the other
//!    mappings are this process's own. A running node has some 80,000
//!    regions (the kernel keeps a reservation in pieces of 128 MB and the
//!    two instance pools reserve terabytes) and about a hundred modules
//!    with three regions each: measured, 3 ms a region and 0.6 to 1.9 s a
//!    measurement. `mincore` looks at the pages and nothing else; the
//!    image is anonymous memory of this process alone, so a page of it in
//!    memory is a page this process holds. (A pool's reservation is gone
//!    through region by region, about 17,000 of them without pages, which
//!    the kernel answers in under a microsecond each.)
//! 2. *Files.* `proc_pidinfo(PROC_PIDREGIONPATHINFO2)` from address 0:
//!    each call answers the next region at or after the address that maps
//!    a file, with the file's path, and the walk goes on at that region's
//!    end. The kernel skips everything else itself, which is the point:
//!    a node has tens of thousands of anonymous regions and a few dozen
//!    file mappings. A region that intersects a range of step 1 is passed
//!    over. For the others the full info is asked for at the region's
//!    address (depth 0; it counts only if the answer is for that address),
//!    and `pages_resident` times the page size goes to: `database` if the
//!    file is inside the database directory (by path components, as
//!    `storageDiagnostics.hpp`); otherwise `code` if the region is
//!    executable, else `data`.
//! 3. If step 2 finds no region at all, the kernel does not have the
//!    query (a process always maps its own executable): `database` is
//!    null with attribution `unavailable`, `code` and `data` are 0.
//! 4. `task_info(TASK_VM_INFO)` gives `resident_size`, the total of the
//!    process by the same count. `unclassified` is `resident_size` less
//!    the sum of the groups, so the groups add up to `resident_size`.
//!
//! What differs from Linux, and why:
//!
//! * The system libraries are not files on macOS: they are the dyld
//!   shared cache, which step 2 does not answer. What this process has of
//!   them is in `unclassified`, with the anonymous memory (heap, stacks).
//!   On Linux the libraries count as `code` and `data`; here those two
//!   are the node's own binary and other mapped files.
//! * Compressed (swapped) memory is not resident and is not counted, as
//!   Linux does not count swap in `Rss`.
//! * Neither `PROC_PIDREGIONPATHINFO2` (22; XNU `bsd/sys/proc_info.h`,
//!   since 10.9) nor the sysctl is in the SDK's headers. The documented
//!   way is to walk every region with `mach_vm_region_recurse` and ask
//!   `proc_regionfilename` for each: measured on a running Rust node, that
//!   is 76,566 regions and 110 to 200 ms a call, and its counts are of the
//!   objects (more than 1 GB "resident" for the shared cache of a process
//!   whose resident size is 50 MB). Steps 0 and 3 say what happens where
//!   the two are missing.
//! * The footprint mode is a flag of the whole process: for the few
//!   milliseconds of a measurement, another thread that asks the kernel
//!   about regions gets the same kind of count. Nothing in the node does.
//!
//! The kernel looks at every page of a region it counts, so the cost
//! grows with the mapped size of the database. The result is therefore
//! kept and reused until 100 times the duration of the measurement that
//! made it has passed, which bounds the work to 1% of one core however
//! often the endpoint is asked.
//!
//! **Threads.** `task_threads` lists the threads; for each,
//! `thread_info` gives `THREAD_IDENTIFIER_INFO` (the system-wide thread
//! id), `THREAD_BASIC_INFO` (user and system time, in microseconds) and
//! `THREAD_EXTENDED_INFO` (the name). A thread that ended in between
//! fails the query and is left out. Every thread port is released
//! (`mach_port_deallocate`) and the list is freed (`mach_vm_deallocate`).
//!
//! * `id`: the thread id, the number `pthread_threadid_np` gives and
//!   debuggers show, reduced to 31 bits because the field is a `pid_t`.
//! * `group`: `chain` for the node's own thread (the caller says which),
//!   `http` for a name that starts with `http`, `database` for one that
//!   starts with `swap`, else empty. This is the Linux rule, where the
//!   node's own thread is the process's first.
//! * `pageFaults` (major faults), `read`, `written`: macOS counts these
//!   for the process, not per thread. They are 0; the Linux code has no
//!   value for "unknown".

use std::path::Path;

/// C++ `MemStats`. Bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemStats {
    pub database: Option<u64>,
    pub database_attribution: &'static str,
    pub code: u64,
    pub data: u64,
    pub wasm_memory: u64,
    pub wasm_code: u64,
    pub unclassified: u64,
}

impl MemStats {
    pub fn sum(&self) -> u64 {
        self.database.unwrap_or(0)
            + self.code
            + self.data
            + self.wasm_memory
            + self.wasm_code
            + self.unclassified
    }
}

/// C++ `ThreadInfo`. Times in microseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadInfo {
    pub id: i32,
    pub group: &'static str,
    pub user: u64,
    pub system: u64,
    pub page_faults: u64,
    pub read: u64,
    pub written: u64,
}

/// The group of a mapping whose group is known before the system is asked
/// what kind of mapping it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Database,
    Code,
    Data,
    WasmMemory,
    WasmCode,
}

/// An address range the caller knows the group of (C++ `RegionInfo`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub begin: u64,
    pub end: u64,
    pub group: Group,
}

/// The wasm engine's linear memories and compiled code at this moment,
/// sorted by address (module comment, "The wasm engine's ranges").
pub fn engine_ranges() -> Vec<Range> {
    let engine = psizam::engine::ranges::snapshot();
    let of = |group| {
        move |r: &std::ops::Range<usize>| Range {
            begin: r.start as u64,
            end: r.end as u64,
            group,
        }
    };
    let mut ranges: Vec<Range> = engine
        .memory
        .iter()
        .map(of(Group::WasmMemory))
        .chain(engine.code.iter().map(of(Group::WasmCode)))
        .collect();
    ranges.sort_unstable_by_key(|r| r.begin);
    ranges
}

/// C++ `psibase::storage::databaseMapping`: `file` is inside `directory`,
/// by path components.
pub fn database_mapping(file: &Path, directory: &Path) -> bool {
    if !directory.is_absolute() {
        return false;
    }
    match file.strip_prefix(directory) {
        Ok(rest) => !rest.as_os_str().is_empty(),
        Err(_) => false,
    }
}

/// The id of the calling thread, as `tasks[].id` identifies it before it
/// is reduced to 31 bits. 0 where threads are not reported.
pub fn current_thread_id() -> u64 {
    #[cfg(target_os = "macos")]
    {
        mach::current_thread_id()
    }
    #[cfg(target_os = "linux")]
    {
        linux::current_thread_id()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        0
    }
}

/// One measurement of the memory, not cached.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) fn measure_memory(ranges: &[Range], database_directory: &Path) -> Option<MemStats> {
    #[cfg(target_os = "macos")]
    {
        mach::measure_memory(ranges, database_directory).map(|(stats, _, _)| stats)
    }
    #[cfg(target_os = "linux")]
    {
        linux::measure_memory(ranges, database_directory)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod cache {
    use super::MemStats;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    struct Cached {
        directory: PathBuf,
        at: Instant,
        cost: Duration,
        value: MemStats,
    }
    static CACHE: Mutex<Option<Cached>> = Mutex::new(None);
    /// A measurement is reused for this many times what it cost to make.
    const REUSE_FACTOR: u32 = 100;

    pub fn memory(database_directory: &Path) -> Option<MemStats> {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = cache.as_ref() {
            if c.directory == database_directory && c.at.elapsed() < c.cost * REUSE_FACTOR {
                return Some(c.value.clone());
            }
        }
        let start = Instant::now();
        let value = super::measure_memory(&super::engine_ranges(), database_directory)?;
        *cache = Some(Cached {
            directory: database_directory.to_path_buf(),
            at: Instant::now(),
            cost: start.elapsed(),
            value: value.clone(),
        });
        Some(value)
    }
}

/// The memory statistics of this process, or `None` where there is no
/// implementation.
pub fn memory(database_directory: &Path) -> Option<MemStats> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        cache::memory(database_directory)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = database_directory;
        None
    }
}

/// The threads of this process, or `None` where there is no
/// implementation. `chain_thread`: `current_thread_id()` of the thread
/// whose group is `chain`.
pub fn tasks(chain_thread: u64) -> Option<Vec<ThreadInfo>> {
    #[cfg(target_os = "macos")]
    {
        let threads = mach::threads()?;
        Some(
            threads
                .into_iter()
                .map(|t| ThreadInfo {
                    id: (t.id & 0x7fff_ffff) as i32,
                    group: group(t.id == chain_thread, &t.name),
                    user: t.user,
                    system: t.system,
                    // Not counted per thread on macOS (module comment).
                    page_faults: 0,
                    read: 0,
                    written: 0,
                })
                .collect(),
        )
    }
    #[cfg(target_os = "linux")]
    {
        linux::tasks(chain_thread)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = chain_thread;
        None
    }
}

/// C++ `getThreadInfo`, the group of a thread.
#[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
fn group(is_chain: bool, name: &str) -> &'static str {
    if is_chain {
        "chain"
    } else if name.starts_with("http") {
        "http"
    } else if name.starts_with("swap") {
        "database"
    } else {
        ""
    }
}

/// A 64-bit integer as PSIO's I-JSON writes it: a number up to 2^53 - 1,
/// a decimal string beyond, where a reader's double would lose digits.
struct I(u64);

impl std::fmt::Display for I {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0 <= (1 << 53) - 1 {
            write!(f, "{}", self.0)
        } else {
            write!(f, "\"{}\"", self.0)
        }
    }
}

/// What the node's event hub did since the node started (C++ `EventStats`,
/// gofractally/psibase#2311), under the C++ names. Only what this node
/// counts: the C++ members about the chain thread's waits for the dispatch
/// thread and for the indexer, `skipped` and `answerOnly` are not written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventStats {
    /// Events checked and kept for delivery
    pub written: u64,
    /// Blocks handed to the hub (the C++ counts transactions and block ends)
    pub published: u64,
    /// Blocks the dispatch thread was too far behind to be given: always 0
    /// (see [`EventStats::of`])
    pub dispatch_lapped: u64,
    /// Sockets subscribed now: counted against the limit
    pub subscribers: u64,
    /// Connections closed "too slow" for their backlog
    pub sockets_shed: u64,
    /// Subscriptions over --max-websockets
    pub sockets_refused: u64,
}

impl EventStats {
    pub fn of(hub: &psinode_native::ui_events::UiEventHub) -> EventStats {
        use std::sync::atomic::Ordering::Relaxed;
        let c = &hub.counters;
        EventStats {
            written: c.events.load(Relaxed),
            published: c.published.load(Relaxed),
            // With events delivered a transaction at a time
            // (`ui_event_stream`) the dispatch thread is handed every block
            // and is never written over: there is no such count any more.
            // The field stays for the shape the C++ node answers with.
            dispatch_lapped: 0,
            subscribers: u64::from(hub.subscribers()),
            sockets_shed: c.shed.load(Relaxed),
            sockets_refused: c.refused.load(Relaxed),
        }
    }
}

/// What became of the queries that named a block to be answered at or
/// after (gofractally/psibase#2425; `parking.rs`), since the node started.
/// Not in the C++ yet. Each number is the sum of every service thread's own
/// counter (`ThreadStats`; relaxed loads, no thread is stopped or asked).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueryWaits {
    /// Requests parked. Each is answered in one of the next two ways (one
    /// that is parked now is in neither yet).
    pub parked: u64,
    /// Parked, and answered when the block was published.
    pub at_block: u64,
    /// Parked, and answered when the wait ended without the block.
    pub wait_ended: u64,
    /// Not parked: the session had its limit parked already.
    pub session_limit: u64,
    /// Not parked: the request had no session.
    pub no_session: u64,
    /// Not parked: the block was too far above the head.
    pub too_far: u64,
}

impl QueryWaits {
    pub fn of(status: &crate::threads::ThreadsStatus) -> QueryWaits {
        QueryWaits {
            parked: status.sum(|s| &s.parked),
            at_block: status.sum(|s| &s.parked_at_block),
            wait_ended: status.sum(|s| &s.parked_wait_ended),
            session_limit: status.sum(|s| &s.unparked_session_limit),
            no_session: status.sum(|s| &s.unparked_no_session),
            too_far: status.sum(|s| &s.unparked_too_far),
        }
    }
}

pub use psinode_native::health::counters::CallbackFailureTotals;

/// The body of the answer. `timestamp`: microseconds of the monotonic
/// clock. `waits`: `None` before the server has started (the member is
/// then null).
pub fn json(
    timestamp: u64,
    memory: Option<&MemStats>,
    tasks: Option<&[ThreadInfo]>,
    events: Option<&EventStats>,
    waits: Option<&QueryWaits>,
    callback_failures: &CallbackFailureTotals,
) -> Vec<u8> {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = write!(out, r#"{{"timestamp":{},"memory":"#, I(timestamp));
    match memory {
        None => out.push_str("null"),
        Some(m) => {
            out.push_str(r#"{"database":"#);
            match m.database {
                Some(v) => {
                    let _ = write!(out, "{}", I(v));
                }
                None => out.push_str("null"),
            }
            // The attribution is one of two words without characters to
            // escape.
            let _ = write!(
                out,
                r#","databaseAttribution":"{}","code":{},"data":{},"wasmMemory":{},"wasmCode":{},"unclassified":{}}}"#,
                m.database_attribution,
                I(m.code),
                I(m.data),
                I(m.wasm_memory),
                I(m.wasm_code),
                I(m.unclassified)
            );
        }
    }
    out.push_str(r#","tasks":"#);
    match tasks {
        None => out.push_str("null"),
        Some(tasks) => {
            out.push('[');
            for (i, t) in tasks.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    r#"{{"id":{},"group":"{}","user":{},"system":{},"pageFaults":{},"read":{},"written":{}}}"#,
                    t.id,
                    t.group,
                    I(t.user),
                    I(t.system),
                    I(t.page_faults),
                    I(t.read),
                    I(t.written)
                );
            }
            out.push(']');
        }
    }
    out.push_str(r#","events":"#);
    match events {
        None => out.push_str("null"),
        Some(e) => {
            let _ = write!(
                out,
                r#"{{"written":{},"published":{},"dispatchLapped":{},"subscribers":{},"socketsShed":{},"socketsRefused":{}}}"#,
                I(e.written),
                I(e.published),
                I(e.dispatch_lapped),
                I(e.subscribers),
                I(e.sockets_shed),
                I(e.sockets_refused)
            );
        }
    }
    out.push_str(r#","queryWaits":"#);
    match waits {
        None => out.push_str("null"),
        Some(w) => {
            let _ = write!(
                out,
                r#"{{"parked":{},"atBlock":{},"waitEnded":{},"sessionLimit":{},"noSession":{},"tooFar":{}}}"#,
                I(w.parked),
                I(w.at_block),
                I(w.wait_ended),
                I(w.session_limit),
                I(w.no_session),
                I(w.too_far)
            );
        }
    }
    let _ = write!(
        out,
        r#","callbackFailures":{{"onTransaction":{},"onBlock":{},"callback":{}}}}}"#,
        I(callback_failures.on_transaction),
        I(callback_failures.on_block),
        I(callback_failures.other)
    );
    out.into_bytes()
}

#[cfg(target_os = "macos")]
pub(crate) mod mach {
    use super::MemStats;
    pub use super::{database_mapping, Group, Range};
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// The Mach and libproc calls, declared by hand (no crate; they are in
    /// libSystem). Layouts from the SDK's `mach/task_info.h`,
    /// `mach/vm_region.h` (both `#pragma pack(4)`) and `mach/thread_info.h`.
    pub(crate) mod sys {
        use std::ffi::c_void;
        pub const KERN_SUCCESS: i32 = 0;
        pub const TASK_VM_INFO: u32 = 22;
        pub const THREAD_BASIC_INFO: u32 = 3;
        pub const THREAD_IDENTIFIER_INFO: u32 = 4;
        pub const THREAD_EXTENDED_INFO: u32 = 5;
        pub const VM_PROT_EXECUTE: i32 = 4;

        /// `task_vm_info` up to `phys_footprint`
        /// (`TASK_VM_INFO_REV1_COUNT`).
        #[repr(C, packed(4))]
        #[derive(Clone, Copy, Default)]
        pub struct TaskVmInfo {
            pub virtual_size: u64,
            pub region_count: i32,
            pub page_size: i32,
            pub resident_size: u64,
            pub resident_size_peak: u64,
            pub device: u64,
            pub device_peak: u64,
            pub internal: u64,
            pub internal_peak: u64,
            pub external: u64,
            pub external_peak: u64,
            pub reusable: u64,
            pub reusable_peak: u64,
            pub purgeable_volatile_pmap: u64,
            pub purgeable_volatile_resident: u64,
            pub purgeable_volatile_virtual: u64,
            pub compressed: u64,
            pub compressed_peak: u64,
            pub compressed_lifetime: u64,
            pub phys_footprint: u64,
        }
        const _: () = assert!(std::mem::size_of::<TaskVmInfo>() == 152);

        /// `vm_region_submap_info_64` (`VM_REGION_SUBMAP_INFO_V2_COUNT_64`).
        #[repr(C, packed(4))]
        #[derive(Clone, Copy, Default)]
        pub struct RegionInfo {
            pub protection: i32,
            pub max_protection: i32,
            pub inheritance: u32,
            pub offset: u64,
            pub user_tag: u32,
            pub pages_resident: u32,
            pub pages_shared_now_private: u32,
            pub pages_swapped_out: u32,
            pub pages_dirtied: u32,
            pub ref_count: u32,
            pub shadow_depth: u16,
            pub external_pager: u8,
            pub share_mode: u8,
            pub is_submap: i32,
            pub behavior: i32,
            pub object_id: u32,
            pub user_wired_count: u16,
            pub _pad: u16,
            pub pages_reusable: u32,
            pub object_id_full: u64,
        }
        const _: () = assert!(std::mem::size_of::<RegionInfo>() == 76);

        /// `thread_basic_info`.
        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        pub struct ThreadBasicInfo {
            pub user_seconds: i32,
            pub user_microseconds: i32,
            pub system_seconds: i32,
            pub system_microseconds: i32,
            pub cpu_usage: i32,
            pub policy: i32,
            pub run_state: i32,
            pub flags: i32,
            pub suspend_count: i32,
            pub sleep_time: i32,
        }

        /// `thread_identifier_info`.
        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        pub struct ThreadIdentifierInfo {
            pub thread_id: u64,
            pub thread_handle: u64,
            pub dispatch_qaddr: u64,
        }

        /// `thread_extended_info`.
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct ThreadExtendedInfo {
            pub pth_user_time: u64,
            pub pth_system_time: u64,
            pub pth_cpu_usage: i32,
            pub pth_policy: i32,
            pub pth_run_state: i32,
            pub pth_flags: i32,
            pub pth_sleep_time: i32,
            pub pth_curpri: i32,
            pub pth_priority: i32,
            pub pth_maxpriority: i32,
            pub pth_name: [u8; 64],
        }
        const _: () = assert!(std::mem::size_of::<ThreadExtendedInfo>() == 112);

        /// XNU `bsd/sys/proc_info.h`; not in the SDK (module comment).
        pub const PROC_PIDREGIONPATHINFO2: i32 = 22;
        /// `struct proc_regionwithpathinfo` (`sys/proc_info.h`): its size,
        /// and where `prp_prinfo.pri_address`, `prp_prinfo.pri_size` and
        /// `prp_vip.vip_path` (1024 bytes, to the end) are in it.
        pub const REGION_WITH_PATH_INFO_SIZE: usize = 1272;
        pub const REGION_ADDRESS_OFFSET: usize = 80;
        pub const REGION_SIZE_OFFSET: usize = 88;
        pub const REGION_PATH_OFFSET: usize = 248;
        #[repr(C)]
        pub struct RegionWithPathInfo(pub [u64; REGION_WITH_PATH_INFO_SIZE / 8]);

        extern "C" {
            pub static mach_task_self_: u32;
            pub fn task_info(task: u32, flavor: u32, info: *mut i32, count: *mut u32) -> i32;
            pub fn mach_vm_region_recurse(
                task: u32,
                address: *mut u64,
                size: *mut u64,
                depth: *mut u32,
                info: *mut i32,
                count: *mut u32,
            ) -> i32;
            pub fn proc_pidinfo(
                pid: i32,
                flavor: i32,
                arg: u64,
                buffer: *mut c_void,
                size: i32,
            ) -> i32;
            pub fn getpid() -> i32;
            pub fn getpagesize() -> i32;
            pub fn task_threads(task: u32, list: *mut *mut u32, count: *mut u32) -> i32;
            pub fn thread_info(thread: u32, flavor: u32, info: *mut i32, count: *mut u32) -> i32;
            pub fn mach_port_deallocate(task: u32, name: u32) -> i32;
            pub fn mach_vm_deallocate(task: u32, address: u64, size: u64) -> i32;
            pub fn mincore(address: *const c_void, length: usize, pages: *mut u8) -> i32;
            pub fn pthread_threadid_np(thread: *mut c_void, id: *mut u64) -> i32;
            pub fn sysctlbyname(
                name: *const std::ffi::c_char,
                old: *mut c_void,
                old_size: *mut usize,
                new: *mut c_void,
                new_size: usize,
            ) -> i32;
        }

        /// The number of `natural_t` in `T`, as the calls count.
        pub const fn count_of<T>() -> u32 {
            (std::mem::size_of::<T>() / 4) as u32
        }
    }

    pub fn current_thread_id() -> u64 {
        let mut id = 0u64;
        // SAFETY: a null thread means the calling thread.
        unsafe { sys::pthread_threadid_np(std::ptr::null_mut(), &mut id) };
        id
    }

    /// What `TASK_VM_INFO` says of this process.
    pub fn task_vm_info() -> Option<sys::TaskVmInfo> {
        let mut info = sys::TaskVmInfo::default();
        let mut count = sys::count_of::<sys::TaskVmInfo>();
        // SAFETY: `info` has room for `count` integers.
        let kr = unsafe {
            sys::task_info(
                sys::mach_task_self_,
                sys::TASK_VM_INFO,
                (&mut info as *mut sys::TaskVmInfo).cast(),
                &mut count,
            )
        };
        (kr == sys::KERN_SUCCESS).then_some(info)
    }

    /// Resident bytes per group, by `pages_resident` (module comment,
    /// steps 1 to 3). Call it in footprint mode.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RegionSums {
        pub database: u64,
        pub code: u64,
        pub data: u64,
        pub wasm_memory: u64,
        pub wasm_code: u64,
        /// Regions that map a file, as step 2 found them. 0: step 3.
        pub files: u32,
    }

    impl RegionSums {
        fn add(&mut self, group: Group, bytes: u64) {
            match group {
                Group::Database => self.database += bytes,
                Group::Code => self.code += bytes,
                Group::Data => self.data += bytes,
                Group::WasmMemory => self.wasm_memory += bytes,
                Group::WasmCode => self.wasm_code += bytes,
            }
        }
    }

    /// A region with the full info: where it is and what the kernel
    /// counted in it.
    struct Region {
        address: u64,
        size: u64,
        info: sys::RegionInfo,
    }

    /// The region at or after `address`, looking into submaps from
    /// `depth` down.
    fn region_at(address: u64, mut depth: u32) -> Option<Region> {
        let mut at = address;
        loop {
            let mut size = 0u64;
            let mut info = sys::RegionInfo::default();
            let mut count = sys::count_of::<sys::RegionInfo>();
            // SAFETY: every out pointer is to a local of the type the
            // call writes; `info` has room for `count` integers.
            let kr = unsafe {
                sys::mach_vm_region_recurse(
                    sys::mach_task_self_,
                    &mut at,
                    &mut size,
                    &mut depth,
                    (&mut info as *mut sys::RegionInfo).cast(),
                    &mut count,
                )
            };
            if kr != sys::KERN_SUCCESS {
                return None;
            }
            if info.is_submap != 0 {
                depth += 1;
                continue;
            }
            return Some(Region {
                address: at,
                size,
                info,
            });
        }
    }

    /// The next region at or after `address` that maps a file: its
    /// address, size and file.
    fn file_region_at(address: u64) -> Option<(u64, u64, PathBuf)> {
        let mut buffer = sys::RegionWithPathInfo([0; sys::REGION_WITH_PATH_INFO_SIZE / 8]);
        // SAFETY: the buffer has the size given.
        let n = unsafe {
            sys::proc_pidinfo(
                sys::getpid(),
                sys::PROC_PIDREGIONPATHINFO2,
                address,
                (&mut buffer as *mut sys::RegionWithPathInfo).cast::<c_void>(),
                sys::REGION_WITH_PATH_INFO_SIZE as i32,
            )
        };
        if n < sys::REGION_WITH_PATH_INFO_SIZE as i32 {
            return None;
        }
        // SAFETY: plain bytes of an initialized buffer.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                (&buffer as *const sys::RegionWithPathInfo).cast::<u8>(),
                sys::REGION_WITH_PATH_INFO_SIZE,
            )
        };
        let word = |offset: usize| {
            u64::from_ne_bytes(bytes[offset..offset + 8].try_into().expect("8 bytes"))
        };
        let path = &bytes[sys::REGION_PATH_OFFSET..];
        let len = path.iter().position(|&b| b == 0).unwrap_or(path.len());
        Some((
            word(sys::REGION_ADDRESS_OFFSET),
            word(sys::REGION_SIZE_OFFSET),
            PathBuf::from(std::ffi::OsStr::from_bytes(&path[..len])),
        ))
    }

    /// The bytes of `begin..end` whose pages are in memory, by `mincore`
    /// (module comment, step 1, compiled code). A part of the range that
    /// is not mapped any more (the module was dropped in between) has no
    /// page in memory and adds nothing; the rest of the range is counted
    /// all the same. `mincore` does not refuse a hole on this system:
    /// over 8 MB whose second quarter was written and whose second half
    /// was then unmapped it returns 0 and names 128 of the 512 pages.
    /// 0 if `mincore` does refuse the range.
    fn in_core(begin: u64, end: u64, page: u64) -> u64 {
        const MINCORE_INCORE: u8 = 1;
        let begin = begin / page * page;
        let pages = end.saturating_sub(begin).div_ceil(page) as usize;
        let mut state = vec![0u8; pages];
        // SAFETY: `state` has a byte for every page of the range.
        let rc = unsafe {
            sys::mincore(
                begin as *const c_void,
                pages * page as usize,
                state.as_mut_ptr(),
            )
        };
        if rc != 0 {
            return 0;
        }
        state.iter().filter(|s| **s & MINCORE_INCORE != 0).count() as u64 * page
    }

    /// Module comment, steps 1 to 3. `ranges` must be sorted by `begin`.
    /// `directory`: the database directory, resolved (`canonicalize`).
    pub fn walk_regions(ranges: &[Range], directory: &Path) -> RegionSums {
        let mut sums = RegionSums::default();
        // SAFETY: a plain call.
        let page = unsafe { sys::getpagesize() } as u64;

        // Step 1.
        let mut cursor = 0u64;
        for range in ranges {
            if range.group == Group::WasmCode {
                sums.add(
                    range.group,
                    in_core(range.begin.max(cursor), range.end, page),
                );
                cursor = cursor.max(range.end);
                continue;
            }
            cursor = cursor.max(range.begin);
            while cursor < range.end {
                let Some(region) = region_at(cursor, 0) else {
                    break;
                };
                if region.address >= range.end || region.size == 0 {
                    break;
                }
                sums.add(range.group, u64::from(region.info.pages_resident) * page);
                cursor = region.address.saturating_add(region.size);
            }
        }

        // Step 2.
        let mut address = 0u64;
        while let Some((start, size, file)) = file_region_at(address) {
            sums.files += 1;
            let end = start.saturating_add(size);
            if size == 0 || end <= address {
                break;
            }
            address = end;
            let first = ranges.partition_point(|r| r.end <= start);
            if ranges.get(first).is_some_and(|r| r.begin < end) {
                continue;
            }
            // Another thread may have changed the map in between: the
            // answer counts only if it is for the same region.
            let Some(region) = region_at(start, 0).filter(|r| r.address == start) else {
                continue;
            };
            let group = if database_mapping(&file, directory) {
                Group::Database
            } else if region.info.protection & sys::VM_PROT_EXECUTE != 0 {
                Group::Code
            } else {
                Group::Data
            };
            sums.add(group, u64::from(region.info.pages_resident) * page);
        }
        sums
    }

    /// Module comment, steps 3 and 4.
    pub fn combine(sums: &RegionSums, resident_size: u64) -> MemStats {
        let attributed = sums.files != 0;
        let grouped = sums.database + sums.code + sums.data + sums.wasm_memory + sums.wasm_code;
        MemStats {
            database: attributed.then_some(sums.database),
            database_attribution: if attributed {
                "file-backed"
            } else {
                "unavailable"
            },
            code: sums.code,
            data: sums.data,
            wasm_memory: sums.wasm_memory,
            wasm_code: sums.wasm_code,
            unclassified: resident_size.saturating_sub(grouped),
        }
    }

    /// Module comment, step 0: on from `enter` until it is dropped.
    struct FootprintMode {
        before: i32,
        /// The flag is the process's: one measurement at a time, or the
        /// end of one would turn it off under another.
        _one: std::sync::MutexGuard<'static, ()>,
    }
    static FOOTPRINT_MODE: Mutex<()> = Mutex::new(());

    impl FootprintMode {
        const NAME: &'static std::ffi::CStr = c"vm.self_region_footprint";

        fn set(value: i32) -> Option<i32> {
            let mut before = 0i32;
            let mut before_size = std::mem::size_of::<i32>();
            let mut value = value;
            // SAFETY: both buffers are an `int`, with their sizes.
            let rc = unsafe {
                sys::sysctlbyname(
                    Self::NAME.as_ptr(),
                    (&mut before as *mut i32).cast::<c_void>(),
                    &mut before_size,
                    (&mut value as *mut i32).cast::<c_void>(),
                    std::mem::size_of::<i32>(),
                )
            };
            (rc == 0).then_some(before)
        }

        fn enter() -> Option<FootprintMode> {
            let one = FOOTPRINT_MODE.lock().unwrap_or_else(|e| e.into_inner());
            Self::set(1).map(|before| FootprintMode { before, _one: one })
        }
    }

    impl Drop for FootprintMode {
        fn drop(&mut self) {
            Self::set(self.before);
        }
    }

    /// One measurement, not cached. With it, what it was made from.
    pub fn measure_memory(
        ranges: &[Range],
        database_directory: &Path,
    ) -> Option<(MemStats, sys::TaskVmInfo, RegionSums)> {
        let directory = std::fs::canonicalize(database_directory)
            .unwrap_or_else(|_| database_directory.to_path_buf());
        let sums = {
            let _mode = FootprintMode::enter()?;
            walk_regions(ranges, &directory)
        };
        let info = task_vm_info()?;
        Some((combine(&sums, info.resident_size), info, sums))
    }

    /// A thread of this process. Times in microseconds.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Thread {
        pub id: u64,
        pub name: String,
        pub user: u64,
        pub system: u64,
    }

    fn thread_query<T: Copy>(thread: u32, flavor: u32, zero: T) -> Option<T> {
        let mut info = zero;
        let mut count = sys::count_of::<T>();
        // SAFETY: `info` has room for `count` integers.
        let kr =
            unsafe { sys::thread_info(thread, flavor, (&mut info as *mut T).cast(), &mut count) };
        (kr == sys::KERN_SUCCESS).then_some(info)
    }

    fn read_thread(port: u32) -> Option<Thread> {
        let ident = thread_query(
            port,
            sys::THREAD_IDENTIFIER_INFO,
            sys::ThreadIdentifierInfo::default(),
        )?;
        let basic = thread_query(
            port,
            sys::THREAD_BASIC_INFO,
            sys::ThreadBasicInfo::default(),
        )?;
        let name = thread_query(
            port,
            sys::THREAD_EXTENDED_INFO,
            sys::ThreadExtendedInfo {
                pth_user_time: 0,
                pth_system_time: 0,
                pth_cpu_usage: 0,
                pth_policy: 0,
                pth_run_state: 0,
                pth_flags: 0,
                pth_sleep_time: 0,
                pth_curpri: 0,
                pth_priority: 0,
                pth_maxpriority: 0,
                pth_name: [0; 64],
            },
        )
        .map(|extended| {
            let len = extended
                .pth_name
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(extended.pth_name.len());
            String::from_utf8_lossy(&extended.pth_name[..len]).into_owned()
        })
        .unwrap_or_default();
        let micros = |seconds: i32, microseconds: i32| {
            seconds.max(0) as u64 * 1_000_000 + microseconds.max(0) as u64
        };
        Some(Thread {
            id: ident.thread_id,
            name,
            user: micros(basic.user_seconds, basic.user_microseconds),
            system: micros(basic.system_seconds, basic.system_microseconds),
        })
    }

    /// Module comment, "Threads".
    pub fn threads() -> Option<Vec<Thread>> {
        let mut list: *mut u32 = std::ptr::null_mut();
        let mut count = 0u32;
        // SAFETY: the kernel allocates the list in this address space and
        // gives one send right per thread; both are returned below.
        let task = unsafe { sys::mach_task_self_ };
        if unsafe { sys::task_threads(task, &mut list, &mut count) } != sys::KERN_SUCCESS {
            return None;
        }
        let mut result = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            // SAFETY: `i` is inside the list.
            let port = unsafe { *list.add(i) };
            if let Some(thread) = read_thread(port) {
                result.push(thread);
            }
            unsafe { sys::mach_port_deallocate(task, port) };
        }
        unsafe {
            sys::mach_vm_deallocate(
                task,
                list as u64,
                u64::from(count) * std::mem::size_of::<u32>() as u64,
            )
        };
        Some(result)
    }
}

/// The parsers of the Linux `/proc` files. They are here for every
/// platform so that their tests run wherever the crate is tested.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) mod procfs {
    use super::{database_mapping, Group, MemStats, Range};
    use std::path::Path;

    /// The first line of a mapping in `smaps` (C++ `parse_map_line`):
    /// `begin-end perms offset dev inode   pathname`.
    #[derive(Debug, PartialEq, Eq)]
    pub struct Mapping<'a> {
        pub begin: u64,
        pub end: u64,
        pub executable: bool,
        /// Empty for an anonymous mapping; `[heap]`, `[stack]`, ... for
        /// the kernel's own; else a file, as the kernel names it (with
        /// ` (deleted)` after it if the file was removed).
        pub pathname: &'a str,
    }

    /// `None` for a line that is not the first line of a mapping (the
    /// `Key:   value` lines that follow one).
    pub fn parse_map_line(line: &str) -> Option<Mapping<'_>> {
        let (addresses, rest) = line.split_once(' ')?;
        let (begin, end) = addresses.split_once('-')?;
        let begin = u64::from_str_radix(begin, 16).ok()?;
        let end = u64::from_str_radix(end, 16).ok()?;
        let mut rest = rest;
        let mut field = || {
            rest = rest.trim_start_matches(' ');
            let end = rest.find(' ').unwrap_or(rest.len());
            let (field, after) = rest.split_at(end);
            rest = after;
            field
        };
        let perms = field();
        let (_offset, _device, _inode) = (field(), field(), field());
        Some(Mapping {
            begin,
            end,
            executable: perms.contains('x'),
            pathname: rest.trim_start_matches(' '),
        })
    }

    /// The value of a `Key:   <n> kB` line after its key, in bytes (C++
    /// `parse_mapping_field`).
    pub fn parse_kb(value: &str) -> Option<u64> {
        value
            .trim_start_matches(' ')
            .strip_suffix(" kB")?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    }

    /// C++ `getMemStats`: the `Rss` of every mapping of `smaps`, by group.
    /// `ranges` sorted by `begin`; `directory` the database directory,
    /// resolved.
    pub fn classify_smaps(smaps: &str, ranges: &[Range], directory: &Path) -> MemStats {
        let mut stats = MemStats {
            database: Some(0),
            database_attribution: "file-backed",
            ..MemStats::default()
        };
        let mut add = |mapping: &Mapping<'_>, rss: u64| {
            // C++ `RegionInfo::get`: the first range the mapping
            // intersects.
            let first = ranges.partition_point(|r| r.end <= mapping.begin);
            let group = match ranges.get(first) {
                Some(range) if range.begin < mapping.end => Some(range.group),
                _ if database_mapping(Path::new(mapping.pathname), directory) => {
                    Some(Group::Database)
                }
                _ => None,
            };
            let special = mapping.pathname.starts_with('[') && mapping.pathname.ends_with(']');
            let to = match group {
                Some(Group::Database) => stats.database.get_or_insert(0),
                Some(Group::WasmCode) => &mut stats.wasm_code,
                Some(Group::WasmMemory) => &mut stats.wasm_memory,
                Some(Group::Code) => &mut stats.code,
                Some(Group::Data) => &mut stats.data,
                None if mapping.executable => &mut stats.code,
                None if !mapping.pathname.is_empty() && !special => &mut stats.data,
                None => &mut stats.unclassified,
            };
            *to += rss;
        };
        let mut current: Option<(Mapping<'_>, u64)> = None;
        for line in smaps.lines() {
            if let Some(mapping) = parse_map_line(line) {
                if let Some((mapping, rss)) = current.take() {
                    add(&mapping, rss);
                }
                current = Some((mapping, 0));
            } else if let (Some(value), Some((_, rss))) =
                (line.strip_prefix("Rss:"), current.as_mut())
            {
                *rss = parse_kb(value).unwrap_or(0);
            }
        }
        if let Some((mapping, rss)) = current {
            add(&mapping, rss);
        }
        stats
    }

    /// What `/proc/<pid>/task/<tid>/stat` says that the answer has.
    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct Stat {
        pub id: i32,
        pub major_faults: u64,
        /// Clock ticks.
        pub utime: u64,
        pub stime: u64,
    }

    /// The fields are counted from the last `)` (module comment).
    pub fn parse_stat(stat: &str) -> Option<Stat> {
        let id = stat[..stat.find(" (")?].trim().parse().ok()?;
        // After the name: state is field 3.
        let mut fields = stat[stat.rfind(')')? + 1..].split_ascii_whitespace();
        let mut field = |number: usize, at: &mut usize| -> Option<u64> {
            let value = fields.nth(number - *at)?.parse().ok()?;
            *at = number + 1;
            Some(value)
        };
        let mut at = 3;
        Some(Stat {
            id,
            major_faults: field(12, &mut at)?,
            utime: field(14, &mut at)?,
            stime: field(15, &mut at)?,
        })
    }

    /// C++ `read_as_microseconds`.
    pub fn ticks_to_microseconds(ticks: u64, ticks_per_second: u64) -> u64 {
        ticks / ticks_per_second * 1_000_000
            + (ticks % ticks_per_second) * 1_000_000 / ticks_per_second
    }

    /// `read_bytes` and `write_bytes` of `/proc/<pid>/task/<tid>/io`.
    pub fn parse_io(io: &str) -> (u64, u64) {
        let (mut read, mut written) = (0, 0);
        for line in io.lines() {
            match line.split_once(": ") {
                Some(("read_bytes", value)) => read = value.trim().parse().unwrap_or(0),
                Some(("write_bytes", value)) => written = value.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
        (read, written)
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod linux {
    use super::{group, procfs, MemStats, Range, ThreadInfo};
    use std::path::Path;

    extern "C" {
        fn sysconf(name: i32) -> i64;
    }
    /// `<bits/confname.h>`, the same on every Linux architecture.
    const SC_CLK_TCK: i32 = 2;

    /// The kernel's id of the calling thread (what `gettid` answers and
    /// `/proc/self/task` lists): `/proc/thread-self` is a link to
    /// `<pid>/task/<tid>`. Should that fail, the process's id, which is
    /// its first thread's.
    pub fn current_thread_id() -> u64 {
        std::fs::read_link("/proc/thread-self")
            .ok()
            .and_then(|link| link.file_name()?.to_str()?.parse().ok())
            .unwrap_or_else(|| u64::from(std::process::id()))
    }

    /// Module comment, "Linux", memory.
    pub fn measure_memory(ranges: &[Range], database_directory: &Path) -> Option<MemStats> {
        let smaps = std::fs::read("/proc/self/smaps").ok()?;
        let directory = std::fs::canonicalize(database_directory)
            .unwrap_or_else(|_| database_directory.to_path_buf());
        Some(procfs::classify_smaps(
            &String::from_utf8_lossy(&smaps),
            ranges,
            &directory,
        ))
    }

    /// Module comment, "Linux", threads.
    pub fn tasks(chain_thread: u64) -> Option<Vec<ThreadInfo>> {
        // SAFETY: a plain call.
        let ticks_per_second = match unsafe { sysconf(SC_CLK_TCK) } {
            n if n > 0 => n as u64,
            _ => 100,
        };
        let mut result = Vec::new();
        for entry in std::fs::read_dir("/proc/self/task").ok()? {
            let Ok(entry) = entry else { continue };
            let task = entry.path();
            let Some(stat) = std::fs::read(task.join("stat"))
                .ok()
                .and_then(|s| procfs::parse_stat(&String::from_utf8_lossy(&s)))
            else {
                continue;
            };
            let name = std::fs::read(task.join("comm")).unwrap_or_default();
            let name = String::from_utf8_lossy(&name);
            let (read, written) = std::fs::read_to_string(task.join("io"))
                .map(|io| procfs::parse_io(&io))
                .unwrap_or((0, 0));
            result.push(ThreadInfo {
                id: stat.id,
                group: group(stat.id as u64 == chain_thread, name.trim_end_matches('\n')),
                user: procfs::ticks_to_microseconds(stat.utime, ticks_per_second),
                system: procfs::ticks_to_microseconds(stat.stime, ticks_per_second),
                page_faults: stat.major_faults,
                read,
                written,
            });
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_shape() {
        let memory = MemStats {
            database: Some(1),
            database_attribution: "file-backed",
            code: 2,
            data: 3,
            wasm_memory: 4,
            wasm_code: 5,
            unclassified: 6,
        };
        let tasks = [ThreadInfo {
            id: 7,
            group: "http",
            user: 8,
            system: 9,
            page_faults: 0,
            read: 0,
            written: 0,
        }];
        let text = String::from_utf8(json(
            10,
            Some(&memory),
            Some(&tasks),
            None,
            None,
            &CallbackFailureTotals::default(),
        ))
        .unwrap();
        assert_eq!(
            text,
            concat!(
                r#"{"timestamp":10,"memory":{"database":1,"databaseAttribution":"file-backed","#,
                r#""code":2,"data":3,"wasmMemory":4,"wasmCode":5,"unclassified":6},"#,
                r#""tasks":[{"id":7,"group":"http","user":8,"system":9,"pageFaults":0,"read":0,"written":0}],"#,
                r#""events":null,"queryWaits":null,"#,
                r#""callbackFailures":{"onTransaction":0,"onBlock":0,"callback":0}}"#
            )
        );
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["tasks"][0]["id"], 7);
        let none = String::from_utf8(json(
            10,
            None,
            None,
            None,
            None,
            &CallbackFailureTotals::default(),
        ))
        .unwrap();
        assert_eq!(
            none,
            concat!(
                r#"{"timestamp":10,"memory":null,"tasks":null,"events":null,"queryWaits":null,"#,
                r#""callbackFailures":{"onTransaction":0,"onBlock":0,"callback":0}}"#
            )
        );
        let events = EventStats {
            written: 1,
            published: 2,
            dispatch_lapped: 3,
            subscribers: 4,
            sockets_shed: 5,
            sockets_refused: 6,
        };
        let with = String::from_utf8(json(
            10,
            None,
            None,
            Some(&events),
            None,
            &CallbackFailureTotals::default(),
        ))
        .unwrap();
        assert_eq!(
            with,
            concat!(
                r#"{"timestamp":10,"memory":null,"tasks":null,"events":{"written":1,"published":2,"#,
                r#""dispatchLapped":3,"subscribers":4,"socketsShed":5,"socketsRefused":6},"queryWaits":null,"#,
                r#""callbackFailures":{"onTransaction":0,"onBlock":0,"callback":0}}"#
            )
        );
        let waits = QueryWaits {
            parked: 1,
            at_block: 2,
            wait_ended: 3,
            session_limit: 4,
            no_session: 5,
            too_far: 6,
        };
        let with = String::from_utf8(json(
            10,
            None,
            None,
            None,
            Some(&waits),
            &CallbackFailureTotals::default(),
        ))
        .unwrap();
        assert_eq!(
            with,
            concat!(
                r#"{"timestamp":10,"memory":null,"tasks":null,"events":null,"queryWaits":{"parked":1,"#,
                r#""atBlock":2,"waitEnded":3,"sessionLimit":4,"noSession":5,"tooFar":6},"#,
                r#""callbackFailures":{"onTransaction":0,"onBlock":0,"callback":0}}"#
            )
        );
        let failures = CallbackFailureTotals {
            on_transaction: 1,
            on_block: 2,
            other: 9007199254740992,
        };
        let with = String::from_utf8(json(10, None, None, None, None, &failures)).unwrap();
        assert_eq!(
            with,
            concat!(
                r#"{"timestamp":10,"memory":null,"tasks":null,"events":null,"queryWaits":null,"#,
                r#""callbackFailures":{"onTransaction":1,"onBlock":2,"callback":"9007199254740992"}}"#
            )
        );
        // The edge of what a double holds, as the C++ node's writer has it.
        let edge = String::from_utf8(json(
            9007199254740991,
            None,
            None,
            None,
            None,
            &CallbackFailureTotals::default(),
        ))
        .unwrap();
        assert!(
            edge.starts_with(r#"{"timestamp":9007199254740991,"#),
            "{edge}"
        );
        let over = String::from_utf8(json(
            9007199254740992,
            None,
            None,
            None,
            None,
            &CallbackFailureTotals::default(),
        ))
        .unwrap();
        assert!(
            over.starts_with(r#"{"timestamp":"9007199254740992","#),
            "{over}"
        );
    }

    #[test]
    fn groups() {
        assert_eq!(group(true, "http-0"), "chain");
        assert_eq!(group(false, "http-0"), "http");
        assert_eq!(group(false, "swap"), "database");
        assert_eq!(group(false, "watchdog"), "");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use super::mach::{self, sys};
    use super::*;
    use std::ffi::c_void;
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    extern "C" {
        fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> i32;
        fn mach_thread_self() -> u32;
        fn mach_port_get_refs(task: u32, name: u32, right: u32, refs: *mut u32) -> i32;
    }
    const PROT_READ: i32 = 1;
    const MAP_SHARED: i32 = 1;
    const MACH_PORT_RIGHT_SEND: u32 = 0;
    const MB: u64 = 1 << 20;

    /// Maps a new file of `len` bytes and reads the pages of its first
    /// `touch` bytes.
    fn map_file(path: &std::path::Path, len: usize, touch: usize) -> (*mut c_void, std::fs::File) {
        std::fs::write(path, vec![1u8; len]).unwrap();
        let file = std::fs::File::open(path).unwrap();
        let p = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ,
                MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        assert_ne!(p as isize, -1);
        let mut sum = 0u64;
        for offset in (0..touch).step_by(4096) {
            sum += u64::from(unsafe { std::ptr::read_volatile((p as *const u8).add(offset)) });
        }
        assert_eq!(sum, (touch / 4096) as u64);
        (p, file)
    }

    #[test]
    fn database_mapping_is_by_component() {
        let dir = std::path::Path::new("/a/db");
        assert!(mach::database_mapping(
            std::path::Path::new("/a/db/data/segs"),
            dir
        ));
        assert!(!mach::database_mapping(
            std::path::Path::new("/a/db-other/segs"),
            dir
        ));
        assert!(!mach::database_mapping(std::path::Path::new("/a/db"), dir));
        assert!(!mach::database_mapping(
            std::path::Path::new("/a/db/x"),
            std::path::Path::new("a/db")
        ));
    }

    /// The groups against what the process is known to hold, and their sum
    /// against `TASK_VM_INFO`.
    #[test]
    fn memory_is_classified() {
        let temp = tempfile::Builder::new()
            .prefix("psinode-rs-perf")
            .tempdir_in("/tmp")
            .unwrap();
        let db = temp.path().join("db");
        let other = temp.path().join("db-other");
        std::fs::create_dir(&db).unwrap();
        std::fs::create_dir(&other).unwrap();
        let len = 4 * MB as usize;
        let before = mach::measure_memory(&[], &db).unwrap().0;
        assert_eq!(before.database, Some(0));
        let (in_db, _f1) = map_file(&db.join("segs"), len, len);
        let (in_other, _f2) = map_file(&other.join("segs"), 2 * len, 2 * len);
        // Anonymous memory, touched: it must show as unclassified.
        let anonymous = vec![7u8; 64 * MB as usize];
        std::hint::black_box(&anonymous);

        let (stats, info, sums) = mach::measure_memory(&[], &db).unwrap();
        // Every page of the file was read through the mapping: all of it,
        // exactly.
        assert_eq!(stats.database, Some(len as u64), "{stats:?}");
        assert_eq!(stats.database_attribution, "file-backed");
        // db-other is not the database: its 8 MB are data, with the other
        // files the process maps.
        assert!(
            stats.data >= before.data + 2 * len as u64 - MB,
            "{before:?} {stats:?}"
        );
        // The test binary's own text.
        assert!(stats.code > 0, "{stats:?}");
        assert!(stats.unclassified >= 64 * MB, "{stats:?}");
        assert_eq!((stats.wasm_memory, stats.wasm_code), (0, 0));
        // The binary, the two files, and little else: not every region.
        assert!((3..200).contains(&sums.files), "{sums:?}");

        // The groups add up to the resident size the measurement read
        // (unclassified is the remainder). Exact: no tolerance.
        assert_eq!(stats.sum(), { info.resident_size }, "{stats:?}");
        // Against an independent, later reading of TASK_VM_INFO the
        // tolerance is 32 MB: nothing is wrong with either number, but the
        // other tests of this binary run on other threads and allocate and
        // free in between. (A wrong classification, such as counting the
        // shared cache's resident pages, is off by more than 1 GB.)
        let later = mach::task_vm_info().unwrap().resident_size;
        assert!(
            stats.sum().abs_diff(later) <= 32 * MB,
            "sum {} resident {later}",
            stats.sum()
        );

        // The public call (cached) answers the same.
        let public = memory(&db).unwrap();
        assert_eq!(public.database, Some(len as u64));

        // A file whose pages are all in the file cache (it was just
        // written) and of which this process has read the first quarter:
        // what counts is what the process has mapped, as Rss does. The
        // kernel maps some neighbours of a page it faults in, hence the
        // allowance of 1 MB; the whole file would be 16 MB more.
        let (partly, _f3) = map_file(&db.join("partly"), 4 * len, len);
        let after = mach::measure_memory(&[], &db).unwrap().0.database.unwrap();
        assert!(
            (2 * len as u64..=2 * len as u64 + MB).contains(&after),
            "{after}"
        );
        unsafe { munmap(partly, 4 * len) };

        unsafe {
            munmap(in_db, len);
            munmap(in_other, 2 * len);
        }
    }

    /// A region inside a range the caller gave has the range's group.
    #[test]
    fn caller_ranges_are_grouped() {
        const PROT_WRITE: i32 = 2;
        const MAP_PRIVATE: i32 = 2;
        const MAP_ANON: i32 = 0x1000;
        let len = 8 * MB as usize;
        let p = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANON,
                -1,
                0,
            )
        };
        assert_ne!(p as isize, -1);
        unsafe { std::ptr::write_bytes(p as *mut u8, 1, len) };
        let range = mach::Range {
            begin: p as u64,
            end: p as u64 + len as u64,
            group: mach::Group::WasmMemory,
        };
        let (stats, info, _) =
            mach::measure_memory(&[range], std::path::Path::new("/nonexistent/db")).unwrap();
        // At least the mapping; more if the kernel joined it with a
        // neighbour (the C++ rule on Linux has the same reach).
        assert!(stats.wasm_memory >= len as u64, "{stats:?}");
        assert_eq!(stats.wasm_code, 0);
        assert_eq!(stats.sum(), { info.resident_size });
        unsafe { munmap(p, len) };
    }

    /// Compiled code is counted by page, whatever regions it is in.
    #[test]
    fn code_ranges_are_counted_by_page() {
        const PROT_NONE: i32 = 0;
        const PROT_WRITE: i32 = 2;
        const MAP_PRIVATE: i32 = 2;
        const MAP_FIXED: i32 = 0x10;
        const MAP_ANON: i32 = 0x1000;
        let len = 8 * MB as usize;
        let p = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANON,
                -1,
                0,
            )
        };
        assert_ne!(p as isize, -1);
        // The second quarter, and a range that starts and ends inside a
        // page.
        unsafe { std::ptr::write_bytes((p as *mut u8).add(len / 4), 1, len / 4) };
        let range = mach::Range {
            begin: p as u64 + 100,
            end: p as u64 + len as u64 - 100,
            group: mach::Group::WasmCode,
        };
        let (stats, info, _) =
            mach::measure_memory(&[range], std::path::Path::new("/nonexistent/db")).unwrap();
        assert_eq!(stats.wasm_code, len as u64 / 4, "{stats:?}");
        assert_eq!(stats.wasm_memory, 0);
        assert_eq!(stats.sum(), { info.resident_size });
        // A range whose pages were given back counts nothing. They are
        // given back by mapping the range again with no access, not by
        // unmapping it: an unmapped range is free for any other thread of
        // the process to map into, the tests that run beside this one
        // do, and what they had in memory there was counted here now and
        // then. What this no longer shows is a range with NO mapping at
        // the moment of the count. `mincore` answers the two alike on this
        // system, no page in memory (see `in_core`); a system whose
        // `mincore` refuses a hole, as Linux's does, would need that case
        // shown again.
        let again = unsafe { mmap(p, len, PROT_NONE, MAP_PRIVATE | MAP_ANON | MAP_FIXED, -1, 0) };
        assert_eq!(again, p);
        let (stats, _, _) =
            mach::measure_memory(&[range], std::path::Path::new("/nonexistent/db")).unwrap();
        assert_eq!(stats.wasm_code, 0);
        unsafe { munmap(p, len) };
    }

    #[test]
    fn unclassified_is_the_remainder() {
        let sums = mach::RegionSums {
            database: 25,
            code: 10,
            data: 5,
            files: 3,
            ..Default::default()
        };
        let stats = mach::combine(&sums, 60);
        assert_eq!(
            (stats.database, stats.database_attribution),
            (Some(25), "file-backed")
        );
        assert_eq!(stats.unclassified, 20);
        assert_eq!(stats.sum(), 60);
        // Groups over the resident size (the two are read one after the
        // other): nothing is left, nothing wraps.
        let stats = mach::combine(
            &mach::RegionSums {
                code: 70,
                files: 1,
                ..Default::default()
            },
            60,
        );
        assert_eq!((stats.database, stats.unclassified), (Some(0), 0));
        // No file region found: the kernel lacks the query (step 3).
        let stats = mach::combine(
            &mach::RegionSums {
                wasm_memory: 10,
                ..Default::default()
            },
            60,
        );
        assert_eq!(
            (stats.database, stats.database_attribution),
            (None, "unavailable")
        );
        assert_eq!((stats.wasm_memory, stats.unclassified), (10, 50));
    }

    #[test]
    fn a_busy_named_thread_is_reported() {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("http-perf-test".into())
            .spawn({
                let stop = stop.clone();
                move || {
                    tx.send(current_thread_id()).unwrap();
                    let mut x = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        x = std::hint::black_box(
                            x.wrapping_mul(6364136223846793005).wrapping_add(1),
                        );
                    }
                }
            })
            .unwrap();
        let id = rx.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let raw = mach::threads().unwrap();
        let reported = tasks(current_thread_id()).unwrap();
        stop.store(true, Ordering::Relaxed);
        thread.join().unwrap();

        let busy = raw
            .iter()
            .find(|t| t.name == "http-perf-test")
            .expect("the named thread");
        assert_eq!(busy.id, id);
        // It ran for 100 ms; half of that is asked for.
        assert!(busy.user >= 50_000, "{busy:?}");
        let busy = reported
            .iter()
            .find(|t| t.id == (id & 0x7fff_ffff) as i32)
            .unwrap();
        assert_eq!(busy.group, "http");
        assert!(busy.user >= 50_000);
        assert_eq!((busy.page_faults, busy.read, busy.written), (0, 0, 0));
        let me = (current_thread_id() & 0x7fff_ffff) as i32;
        assert_eq!(reported.iter().find(|t| t.id == me).unwrap().group, "chain");
    }

    /// `task_threads` gives a send right per thread on every call; each
    /// must be given back or the count of this thread's port grows without
    /// end.
    #[test]
    fn thread_ports_are_released() {
        let refs = |port: u32| {
            let mut refs = 0u32;
            let kr = unsafe {
                mach_port_get_refs(sys::mach_task_self_, port, MACH_PORT_RIGHT_SEND, &mut refs)
            };
            assert_eq!(kr, sys::KERN_SUCCESS);
            refs
        };
        let port = unsafe { mach_thread_self() };
        let before = refs(port);
        for _ in 0..100 {
            assert!(mach::threads()
                .unwrap()
                .iter()
                .any(|t| t.id == current_thread_id()));
        }
        assert_eq!(refs(port), before);
        unsafe { sys::mach_port_deallocate(sys::mach_task_self_, port) };
    }
}

/// The Linux parsers, from text: they run on every platform.
#[cfg(test)]
mod procfs_tests {
    use super::procfs::*;
    use super::*;

    /// An excerpt of a node's `/proc/self/smaps` (x86-64, Linux 6.8), with
    /// the fields of each mapping cut down to a few and the addresses of
    /// the engine's mappings chosen for the test.
    const SMAPS: &str = "\
55d0c8a00000-55d0c8e00000 r--p 00000000 fd:01 1310790                    /usr/local/bin/psinode-rs
Size:               4096 kB
KernelPageSize:        4 kB
Rss:                3072 kB
Pss:                3072 kB
VmFlags: rd mr mw me sd
55d0c8e00000-55d0c9c00000 r-xp 00400000 fd:01 1310790                    /usr/local/bin/psinode-rs
Size:              14336 kB
Rss:                9000 kB
VmFlags: rd ex mr mw me sd
55d0ca000000-55d0ca100000 rw-p 00000000 00:00 0                          [heap]
Size:               1024 kB
Rss:                 512 kB
VmFlags: rd wr mr mw me ac sd
7f0000000000-7f0000010000 rw-p 00000000 00:00 0
Size:                 64 kB
Rss:                  48 kB
VmFlags: rd wr mr mw me ac sd
7f0000010000-7f00ffffc000 ---p 00000000 00:00 0
Size:            4194224 kB
Rss:                   0 kB
VmFlags: mr mw me sd
7f00ffffc000-7f0100000000 rw-p 00000000 00:01 2054                       /memfd:wasm-memory-image (deleted)
Size:                 16 kB
Rss:                  16 kB
VmFlags: rd wr mr mw me ac sd
7f2000000000-7f2000020000 r-xp 00000000 00:00 0
Size:                128 kB
Rss:                 100 kB
VmFlags: rd ex mr mw me sd
7f2000020000-7f2000030000 r-xp 00000000 00:00 0
Size:                 64 kB
Rss:                  20 kB
VmFlags: rd ex mr mw me sd
7f3000000000-7f3040000000 rw-s 00000000 fd:01 2621444                    /var/lib/psibase/my db/data/segs
Size:            1048576 kB
Rss:              204800 kB
VmFlags: rd wr sh mr mw me ms sd
7f3040000000-7f3040001000 rw-s 00000000 fd:01 2621445                    /var/lib/psibase/my db-other/header
Size:                  4 kB
Rss:                   4 kB
VmFlags: rd wr sh mr mw me ms sd
7f4000000000-7f4000200000 r-xp 00000000 fd:01 1312345                    /usr/lib/x86_64-linux-gnu/libc.so.6
Size:               2048 kB
Rss:                1500 kB
VmFlags: rd ex mr mw me sd
7f4000200000-7f4000204000 r--p 00200000 fd:01 1312345                    /usr/lib/x86_64-linux-gnu/libc.so.6
Size:                 16 kB
Rss:                  16 kB
VmFlags: rd mr mw me ac sd
7f5000000000-7f5000800000 rw-p 00000000 00:00 0
Size:               8192 kB
Rss:                6000 kB
VmFlags: rd wr mr mw me ac sd
7ffd1c000000-7ffd1c021000 rw-p 00000000 00:00 0                          [stack]
Size:                132 kB
Rss:                  40 kB
VmFlags: rd wr mr mw me gd ac
7ffd1c100000-7ffd1c102000 r-xp 00000000 00:00 0                          [vdso]
Size:                  8 kB
Rss:                   8 kB
VmFlags: rd ex mr mw me de sd
";

    #[test]
    fn a_mapping_line() {
        let line = "7f3000000000-7f3040000000 rw-s 00000000 fd:01 2621444                    /var/lib/psibase/my db/data/segs";
        assert_eq!(
            parse_map_line(line),
            Some(Mapping {
                begin: 0x7f30_0000_0000,
                end: 0x7f30_4000_0000,
                executable: false,
                pathname: "/var/lib/psibase/my db/data/segs"
            })
        );
        let anonymous = parse_map_line("7f2000000000-7f2000020000 r-xp 00000000 00:00 0").unwrap();
        assert_eq!((anonymous.executable, anonymous.pathname), (true, ""));
        assert_eq!(
            parse_map_line("7f2000000000-7f2000020000 r-xp 00000000 00:00 0 ")
                .unwrap()
                .pathname,
            ""
        );
        for line in [
            "Rss:                3072 kB",
            "VmFlags: rd ex mr mw me sd",
            "Private_Clean:         0 kB",
            "",
            "THPeligible:           0",
        ] {
            assert_eq!(parse_map_line(line), None, "{line}");
        }
        assert_eq!(parse_kb("                3072 kB"), Some(3072 * 1024));
        assert_eq!(parse_kb("  7"), None);
    }

    #[test]
    fn smaps_by_group() {
        const KB: u64 = 1024;
        let range = |begin, end, group| Range { begin, end, group };
        let ranges = [
            // A linear memory: the 4 GiB from its base. Its pages, the
            // reservation after them and a file mapped inside it.
            range(0x7f00_0000_0000, 0x7f01_0000_0000, Group::WasmMemory),
            // A module's image, which the kernel shows as one mapping, and
            // a second that ends inside the mapping after it: that mapping
            // is counted whole (the C++ rule).
            range(0x7f20_0000_0000, 0x7f20_0002_0000, Group::WasmCode),
            range(0x7f20_0002_0000, 0x7f20_0002_8000, Group::WasmCode),
        ];
        let stats = classify_smaps(SMAPS, &ranges, Path::new("/var/lib/psibase/my db"));
        assert_eq!(
            stats,
            MemStats {
                // "my db-other" is not inside "my db".
                database: Some(204800 * KB),
                database_attribution: "file-backed",
                // The binary's text, libc's text, the vdso.
                code: (9000 + 1500 + 8) * KB,
                // The binary's and libc's read-only data, the other file.
                data: (3072 + 16 + 4) * KB,
                wasm_memory: (48 + 16) * KB,
                wasm_code: (100 + 20) * KB,
                // The heap, the stack, anonymous memory.
                unclassified: (512 + 6000 + 40) * KB,
            }
        );
        // The groups are every mapping's Rss.
        let total: u64 = SMAPS
            .lines()
            .filter_map(|l| l.strip_prefix("Rss:"))
            .map(|v| parse_kb(v).unwrap())
            .sum();
        assert_eq!(stats.sum(), total);

        // Without ranges the engine's memory is what the kernel says it is:
        // anonymous (unclassified), executable (code), a file (data).
        let plain = classify_smaps(SMAPS, &[], Path::new("/var/lib/psibase/my db"));
        assert_eq!((plain.wasm_memory, plain.wasm_code), (0, 0));
        assert_eq!(plain.unclassified, stats.unclassified + 48 * KB);
        assert_eq!(plain.code, stats.code + 120 * KB);
        assert_eq!(plain.data, stats.data + 16 * KB);
        assert_eq!(plain.sum(), total);
        // A directory that is not absolute holds nothing.
        assert_eq!(
            classify_smaps(SMAPS, &[], Path::new("var/lib/psibase/my db")).database,
            Some(0)
        );
        assert_eq!(classify_smaps("", &[], Path::new("/db")).sum(), 0);
    }

    #[test]
    fn a_stat_line() {
        // `/proc/<pid>/task/<tid>/stat` of an idle thread: majflt 7,
        // utime 1234, stime 56.
        let tail = "S 1 4321 4321 0 -1 4194368 250 0 7 0 1234 56 0 0 20 0 9 0 5000 1000000 300 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 -1 3 0 0 0 0 0";
        let expected = Some(Stat {
            id: 4330,
            major_faults: 7,
            utime: 1234,
            stime: 56,
        });
        assert_eq!(parse_stat(&format!("4330 (http-3) {tail}")), expected);
        // Names the thread itself chose: spaces, parentheses, a state
        // letter and numbers that look like fields.
        for name in ["tokio runtime w", "a) R 1 (b", ") S 9 9 9 9 9 9", "(((", ""] {
            assert_eq!(
                parse_stat(&format!("4330 ({name}) {tail}\n")),
                expected,
                "{name}"
            );
        }
        assert_eq!(parse_stat("4330 (x) S 1 2 3"), None);
        assert_eq!(parse_stat(""), None);
    }

    #[test]
    fn ticks_and_io() {
        assert_eq!(ticks_to_microseconds(1234, 100), 12_340_000);
        assert_eq!(ticks_to_microseconds(1, 1024), 976);
        // 50 days of processor time at 100 ticks a second.
        assert_eq!(ticks_to_microseconds(432_000_001, 100), 4_320_000_010_000);
        let io = "rchar: 11\nwchar: 22\nsyscr: 3\nsyscw: 4\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 5\n";
        assert_eq!(parse_io(io), (4096, 8192));
        assert_eq!(parse_io(""), (0, 0));
    }
}

/// The wasm engine's memory and code in the measurement, on the platform
/// the test runs on.
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod wasm_tests {
    use super::*;
    use psizam::engine::{EngineOptions, FloatProfile, InstanceLimits, Runtime};

    const WASM_PAGE: usize = 65536;
    const MB: u64 = 1 << 20;

    /// `(module (memory 64))`: 4 MiB, no function.
    const MODULE: &[u8] = &[0, b'a', b's', b'm', 1, 0, 0, 0, 5, 3, 1, 0, 64];
    /// The pages the test writes to.
    const TOUCHED: usize = 48;

    fn limits() -> InstanceLimits {
        InstanceLimits::of(&psizam::admission::VmOptions::default())
    }

    fn check(options: EngineOptions) {
        let nowhere = Path::new("/nonexistent/db");
        let runtime = Runtime::<()>::new(options, &[]).unwrap();
        let module = runtime.engine().compile_metered(MODULE, &[], None).unwrap();
        let mut instance = runtime.instantiate(&module, (), limits()).unwrap();
        assert_eq!(instance.memory().len(), 64 * WASM_PAGE);
        let base = instance.memory().as_ptr() as u64;

        // The registry has this memory, once.
        let ranges = engine_ranges();
        let mine: Vec<Range> = ranges
            .iter()
            .copied()
            .filter(|r| r.begin <= base && base < r.end)
            .collect();
        assert_eq!(mine.len(), 1, "{mine:?}");
        assert_eq!(mine[0].group, Group::WasmMemory);
        let pooled = options.pool_instances != 0;
        // Outside a pool the range is this memory's; a pool's range is the
        // whole pool, whose other slots are not in use.
        assert!(pooled || mine[0].begin == base);
        assert!(ranges.iter().any(|r| r.group == Group::WasmCode));

        // In this memory's range alone (other tests of this binary run
        // wasm at the same time): what was written to is resident, and
        // not much else. The allowance of 1 MiB is for what the system
        // maps around a page it faults in.
        let before = measure_memory(&mine, nowhere).unwrap().wasm_memory;
        for page in 0..TOUCHED {
            for offset in (0..WASM_PAGE).step_by(4096) {
                instance.memory_mut()[page * WASM_PAGE + offset] = 1;
            }
        }
        let after = measure_memory(&mine, nowhere).unwrap().wasm_memory;
        let touched = (TOUCHED * WASM_PAGE) as u64;
        assert!(before <= MB, "{before}");
        assert!(
            (touched..=touched + MB).contains(&(after - before)),
            "before {before} after {after}"
        );

        // With every range of the engine, as the endpoint measures.
        let start = std::time::Instant::now();
        let ranges = engine_ranges();
        let all = measure_memory(&ranges, nowhere).unwrap();
        eprintln!(
            "a measurement with {} engine ranges: {:?}",
            ranges.len(),
            start.elapsed()
        );
        assert!(all.wasm_memory >= touched, "{all:?}");
        assert!(all.wasm_code > 0, "{all:?}");

        // A pool's slot stays the engine's when the instance is gone.
        // (That a memory outside a pool leaves the list with its instance
        // is tested where the list is: `psizam::engine::ranges`.)
        drop(instance);
        if pooled {
            assert!(engine_ranges().contains(&mine[0]));
        }
    }

    #[test]
    fn wasm_memory_and_code_in_a_pool() {
        // The node's pool: 256 slots.
        check(EngineOptions::pooled(
            FloatProfile::Strict,
            false,
            psizam::engine::DEFAULT_POOL_INSTANCES,
        ));
    }

    #[test]
    fn wasm_memory_and_code_outside_a_pool() {
        check(EngineOptions::unpooled(FloatProfile::Strict, false));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::*;
    use std::ffi::c_void;
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    extern "C" {
        fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: i32,
            flags: i32,
            fd: i32,
            offset: i64,
        ) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> i32;
    }
    const PROT_READ: i32 = 1;
    const MAP_SHARED: i32 = 1;
    const MB: u64 = 1 << 20;

    /// `VmRSS` of `/proc/self/status`, in bytes.
    fn vm_rss() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status
            .lines()
            .find_map(|l| l.strip_prefix("VmRSS:"))
            .unwrap();
        procfs::parse_kb(line.trim_start()).unwrap()
    }

    /// Set in the process that measures ([`memory_is_classified`]).
    const MEASURED_ALONE: &str = "PSINODE_HTTP_MEMORY_IS_CLASSIFIED_ALONE";

    /// The groups against what the process is known to hold, and their sum
    /// against `VmRSS`.
    ///
    /// The figures are of the whole process, so they are taken in a process
    /// that runs this test and no other: the other tests of this binary
    /// run on other threads and map and unmap stores of 128 MiB meanwhile,
    /// which no allowance covers. This test starts that process (this
    /// binary again, asked for this one test) and holds that it ran the
    /// test and that the test passed.
    #[test]
    fn memory_is_classified() {
        if std::env::var_os(MEASURED_ALONE).is_none() {
            let run = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "perf::linux_tests::memory_is_classified",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(MEASURED_ALONE, "1")
                .output()
                .unwrap();
            let said = format!(
                "{}\n{}",
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr)
            );
            assert!(run.status.success(), "the process that measures: {said}");
            assert!(
                said.contains("test result: ok. 1 passed"),
                "the process that measures ran no test: {said}"
            );
            return;
        }
        let temp = tempfile::Builder::new()
            .prefix("psinode-rs-perf")
            .tempdir_in("/tmp")
            .unwrap();
        let db = temp.path().join("db");
        let other = temp.path().join("db-other");
        std::fs::create_dir(&db).unwrap();
        std::fs::create_dir(&other).unwrap();
        let before = linux::measure_memory(&[], &db).unwrap();
        assert_eq!(
            (before.database, before.database_attribution),
            (Some(0), "file-backed")
        );

        let len = 4 * MB as usize;
        let map = |path: &Path, len: usize| {
            std::fs::write(path, vec![1u8; len]).unwrap();
            let file = std::fs::File::open(path).unwrap();
            let p = unsafe {
                mmap(
                    std::ptr::null_mut(),
                    len,
                    PROT_READ,
                    MAP_SHARED,
                    file.as_raw_fd(),
                    0,
                )
            };
            assert_ne!(p as isize, -1);
            let mut sum = 0u64;
            for offset in (0..len).step_by(4096) {
                sum += u64::from(unsafe { std::ptr::read_volatile((p as *const u8).add(offset)) });
            }
            assert_eq!(sum, (len / 4096) as u64);
            p
        };
        let in_db = map(&db.join("segs"), len);
        let in_other = map(&other.join("segs"), 2 * len);
        let anonymous = vec![7u8; 64 * MB as usize];
        std::hint::black_box(&anonymous);

        let stats = linux::measure_memory(&[], &db).unwrap();
        let rss = vm_rss();
        // Every page of the file was read through the mapping: all of it.
        assert_eq!(stats.database, Some(len as u64), "{stats:?}");
        // db-other is not the database. 1 MiB: other files this process
        // maps may have lost pages in between.
        assert!(
            stats.data + MB >= before.data + 2 * len as u64,
            "{before:?} {stats:?}"
        );
        // The test binary's own text.
        assert!(stats.code > 0, "{stats:?}");
        assert!(stats.unclassified >= 64 * MB, "{stats:?}");
        assert_eq!((stats.wasm_memory, stats.wasm_code), (0, 0));
        // The groups are the Rss of every mapping; VmRSS is the kernel's
        // own total, read a moment later, and the kernel keeps VmRSS in
        // per-thread batches. 32 MiB: more than this process needs now
        // that it runs this test alone; the figure is from when the other
        // tests of the binary ran beside it.
        assert!(
            stats.sum().abs_diff(rss) <= 32 * MB,
            "sum {} VmRSS {rss}",
            stats.sum()
        );

        // The public call (cached, with the engine's ranges).
        assert_eq!(memory(&db).unwrap().database, Some(len as u64));
        unsafe {
            munmap(in_db, len);
            munmap(in_other, 2 * len);
        }
    }

    /// A named thread that computes shows processor time, its group, and
    /// the thread that asked is `chain`. Prints what the endpoint would
    /// answer for this process.
    #[test]
    fn a_busy_named_thread_is_reported() {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("http-perf-test".into())
            .spawn({
                let stop = stop.clone();
                move || {
                    tx.send(current_thread_id()).unwrap();
                    let mut x = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        x = std::hint::black_box(
                            x.wrapping_mul(6364136223846793005).wrapping_add(1),
                        );
                    }
                }
            })
            .unwrap();
        let id = rx.recv().unwrap() as i32;
        let me = current_thread_id();
        assert_ne!(me as i32, id);
        // Until it has 50 ms of processor time; 20 s for a busy machine.
        let start = std::time::Instant::now();
        let reported = loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let reported = tasks(me).unwrap();
            let busy = reported
                .iter()
                .find(|t| t.id == id)
                .expect("the named thread");
            if busy.user >= 50_000 || start.elapsed().as_secs() >= 20 {
                break reported;
            }
        };
        let body = json(
            1,
            memory(Path::new("/nonexistent/db")).as_ref(),
            Some(&reported),
            None,
            None,
            &CallbackFailureTotals::default(),
        );
        stop.store(true, Ordering::Relaxed);
        thread.join().unwrap();

        let busy = reported.iter().find(|t| t.id == id).unwrap();
        assert_eq!(busy.group, "http");
        assert!(busy.user >= 50_000, "{busy:?}");
        assert_eq!(
            reported.iter().find(|t| t.id == me as i32).unwrap().group,
            "chain"
        );
        assert_eq!(reported.iter().filter(|t| t.group == "chain").count(), 1);
        // Past the test harness's capture, for the log of a Linux run.
        let mut err = std::io::stderr().lock();
        let _ = writeln!(err, "PERF-JSON-LINUX {}", String::from_utf8_lossy(&body));
    }
}
