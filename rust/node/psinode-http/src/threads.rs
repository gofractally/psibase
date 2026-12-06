//! Not in the C++ (plan T32, phase 2): queries executed off the node
//! thread. `NOTES.md`, "Phase 2 as built", has the design and what was
//! measured; this is the summary the code needs.
//!
//! # Two kinds of thread
//!
//! * A **service thread** (`service-threads`; `server.rs`) owns
//!   connections for their whole life and executes a query **inline** when
//!   it may take no longer than the inline budget.
//! * A **query worker** (`query-threads`; here) has no sockets. It takes
//!   queries from the service threads, each through a ring of its own
//!   ([`crate::ring`]), and returns the reply through another to the thread
//!   that owns the connection, which writes it.
//!
//! Both have the same equipment ([`LocalExec`]): a database handle attached
//! to the store (an engine read session of the thread's own, the thread's
//! readers of the published head and node-local databases), a
//! `SystemContext` and module cache, a socket set and a node view
//! ([`crate::node::Node::new_thread`]), and a time budget
//! (`psinode_native::budget`).
//!
//! # What a thread may do alone ([`LocalExec::run`])
//!
//! A request is run exactly as the node thread runs it (`handle_request`),
//! with three differences: its reply is **held back** until the run has
//! ended; what it writes to `temporary` and the row of its own socket stay
//! in the thread; and whatever would take effect outside the thread fails
//! at that point and marks the run "needs the node thread". The run then
//! has one of three results:
//!
//! * [`Ran::Reply`]: answered; nothing outside the thread was touched;
//! * [`Ran::NeedsNode`]: nothing of the run is visible anywhere; the
//!   request is given to the node thread whole, which runs it from the
//!   start as it always has;
//! * [`Ran::TimedOut`]: cut off at its limit (stopped before it answered:
//!   a run that sent its reply is `Reply`, even if the limit passed in its
//!   last instants);
//!   likewise nothing of it is visible. Without a hint from the client it
//!   is run again on a worker (a restart, counted); otherwise the client
//!   gets the timeout.
//!
//! # Per-thread counters
//!
//! [`ThreadStats`] is one 128-byte-aligned block per thread that only its
//! owner writes (plain load and store, no atomic read-modify-write); a
//! reader sums the blocks.

use crate::handle_request::{handle_request, HttpReplyBuilder, Limits, Outcome};
use crate::message::{Peer, Request, Response};
use crate::node::{Level, Node};
use crate::ring::{Consumer, Producer};
use futures_util::task::AtomicWaker;
use psinode_native::budget::{BudgetClock, ThreadBudget};
use psinode_native::db::SharedDatabaseRef;
use psinode_native::socket::thread_socket_base;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// The request header a client may give its query's time budget in:
/// decimal milliseconds (`Psibase-Query-Budget: 1.5`). New with this node;
/// the C++ node passes it to the service like any header and enforces
/// nothing. A value that is not a positive number is no hint.
pub const BUDGET_HEADER: &str = "Psibase-Query-Budget";

/// A log sink any thread may call.
pub type SharedLogger = Arc<dyn Fn(Level, &str) + Send + Sync>;

/// What a thread needs to execute queries itself.
#[derive(Clone)]
pub struct LocalConfig {
    pub database: SharedDatabaseRef,
    /// The artifact store every thread's module cache sits on.
    pub artifacts: Option<PathBuf>,
    /// Modules kept in memory per thread (the node thread uses 128).
    pub cache_size: usize,
    pub logger: SharedLogger,
}

/// How requests are spread over threads. Every number is a node option
/// (`psinode-options`); the defaults here are the defaults there.
#[derive(Clone)]
pub struct ThreadsConfig {
    /// Threads that own connections (`service-threads`). At least 1.
    pub service_threads: usize,
    /// Threads that run the queries a service thread does not run inline
    /// (`query-threads`). 0: such queries run on the node thread.
    pub query_workers: usize,
    /// How long a query may run on the thread that owns its connection
    /// (`query-inline-budget`).
    pub inline_budget: Duration,
    /// Queries one service thread may have waiting at one worker
    /// (`query-queue-size`). Full: `503`.
    pub worker_queue: usize,
    /// Requests one service thread may have with the node thread
    /// (`node-queue-size`). Full: `503`.
    pub node_queue: usize,
    /// Bytes of read buffer a connection may keep while it has no request
    /// in hand (`connection-idle-buffer`); above that the buffer goes back
    /// to the thread's pool.
    pub idle_buffer: usize,
    /// `SO_SNDBUF` / `SO_RCVBUF` of every accepted connection
    /// (`connection-send-buffer`, `connection-recv-buffer`). 0: the
    /// system's.
    pub send_buffer: usize,
    pub recv_buffer: usize,
    /// `None`: no thread but the node thread executes anything (the
    /// behaviour before phase 2; what a caller without a shareable
    /// database gets).
    pub local: Option<LocalConfig>,
    /// The node's usage meter: what connections and the threads' runs
    /// charge to. `None`: nothing is metered.
    pub usage: Option<Arc<psinode_native::usage_meter::UsageMeter>>,
}

impl Default for ThreadsConfig {
    fn default() -> ThreadsConfig {
        ThreadsConfig {
            service_threads: 1,
            query_workers: 2,
            inline_budget: Duration::from_millis(4),
            worker_queue: 64,
            node_queue: 1024,
            idle_buffer: 0,
            send_buffer: 65536,
            recv_buffer: 16384,
            local: None,
            usage: None,
        }
    }
}

impl ThreadsConfig {
    /// The node's options (`psinode_options::options::thread_options` and
    /// `service-threads`).
    pub fn of(options: &psinode_options::options::Options, local: Option<LocalConfig>) -> ThreadsConfig {
        let t = &options.rust.threads;
        ThreadsConfig {
            service_threads: options.service_threads.clamp(1, 60) as usize,
            query_workers: t.query_threads as usize,
            inline_budget: Duration::from_micros(t.query_inline_budget_us.max(1)),
            worker_queue: t.query_queue_size.max(1) as usize,
            node_queue: t.node_queue_size.max(1) as usize,
            idle_buffer: t.connection_idle_buffer as usize,
            send_buffer: t.connection_send_buffer as usize,
            recv_buffer: t.connection_recv_buffer as usize,
            local,
            usage: None,
        }
    }

    /// How often the budget clock looks: an eighth of the inline budget,
    /// between 50 microseconds and a millisecond.
    pub fn clock_tick(&self) -> Duration {
        (self.inline_budget / 8).clamp(Duration::from_micros(50), Duration::from_millis(1))
    }
}

/// Store sessions and reader slots kept for the node itself beside the
/// node thread's own handle: its write session, the writers of its own
/// that edit one database (the history index), a read session of a
/// read-only context, the health sampler's reader.
pub const RESERVED_SLOTS: usize = 4;

/// How many threads of a node hold a database handle of their own with
/// `service_threads` and `query_workers`: the thread that executes blocks,
/// the thread that runs the HTTP side's `Node` (the sockets that outlive a
/// run, the run queue: gofractally/psibase#2277), the service threads, the
/// query workers, and the run queue's workers (`run_pool::run_workers`: as
/// many as service threads, at most 2).
pub fn executing_threads(service_threads: usize, query_workers: usize) -> usize {
    2 + service_threads + crate::run_pool::run_workers(service_threads) + query_workers
}

/// Whether the store has a session and each published value a reader slot
/// (`psinode_native::published::MAX_READERS`: 64, the store's session
/// slots) for every thread of such a node. `Err`: the message a node that
/// cannot start with these settings gives. Nothing falls back to another
/// thread when the slots run out: the settings are refused.
pub fn check_slots(service_threads: usize, query_workers: usize) -> Result<(), String> {
    let limit = psinode_native::published::MAX_READERS - RESERVED_SLOTS;
    let needed = executing_threads(service_threads, query_workers);
    if needed <= limit {
        return Ok(());
    }
    let run = crate::run_pool::run_workers(service_threads);
    // The largest number of service threads that fits with these query
    // threads (0: none does).
    let most = (1..service_threads)
        .rev()
        .find(|n| executing_threads(*n, query_workers) <= limit)
        .unwrap_or(0);
    Err(format!(
        "service-threads = {service_threads} with query-threads = {query_workers} needs {needed} database sessions (the block thread, the thread of the sockets and the run queue, {service_threads} HTTP threads, {run} run threads, {query_workers} query threads) and the store has {limit} for them: service-threads may be at most {most} with query-threads = {query_workers}"
    ))
}

/// One thread's counters. Written by its owner only; read by anyone.
#[repr(align(128))]
#[derive(Default)]
pub struct ThreadStats {
    pub accepted: AtomicU64,
    pub open: AtomicU64,
    pub requests: AtomicU64,
    pub refused: AtomicU64,
    pub idle_closed: AtomicU64,
    /// Requests whose outcome was ready (a reply, or the hand-over to a
    /// WebSocket), and the time from the request being read to that,
    /// microseconds, wherever the request ran: the health record's
    /// "requests" and "request time" are the sums of these over the
    /// service threads.
    pub answered: AtomicU64,
    pub answer_us: AtomicU64,
    /// Of `answered`, those answered with a 5xx: the "failed requests" of
    /// the log's activity line (gofractally/psibase#2401).
    pub answered_5xx: AtomicU64,
    /// Runs executed on this thread, and their time.
    pub executed: AtomicU64,
    pub exec_ns: AtomicU64,
    /// The longest single run: for a service thread, the longest time it
    /// was away from its loop.
    pub max_exec_ns: AtomicU64,
    /// Requests handed to a query worker (restarts included).
    pub to_worker: AtomicU64,
    /// Requests given to the node thread without a local attempt.
    pub to_node: AtomicU64,
    /// Runs that ended "needs the node thread".
    pub needs_node: AtomicU64,
    /// Queries cut off at the inline budget and run again on a worker.
    pub restarts: AtomicU64,
    /// Queries cut off at their limit and answered with the timeout.
    pub timeouts: AtomicU64,
    /// `503`: a queue was full.
    pub busy: AtomicU64,
    /// Connections the acceptor could not hand over (the ring was full).
    pub dropped: AtomicU64,
    /// Runs longer than the inline budget plus two ticks of the clock.
    pub overruns: AtomicU64,
    /// Runs that met a module no thread had loaded and went to a worker.
    pub module_misses: AtomicU64,
    /// What this thread did to the node-local databases
    /// (`SubjectiveStats` of its handle): sections it opened, and (all
    /// three must stay 0 on a thread that is not the writer) sections that
    /// took the write lock, sections that published, direct writes to the
    /// store.
    pub sections: AtomicU64,
    pub locked_sections: AtomicU64,
    pub published_sections: AtomicU64,
    pub direct_writes: AtomicU64,
    /// How long the runs on this thread took: `times[i]` counts the runs
    /// of at least `TIME_FLOOR_US << (i - 1)` and less than
    /// `TIME_FLOOR_US << i` microseconds (the first: everything under the
    /// floor; the last: everything above).
    pub times: [AtomicU64; TIME_BUCKETS],
}

pub const TIME_BUCKETS: usize = 16;
pub const TIME_FLOOR_US: u64 = 62;

/// `counter += n`, by the thread that owns the block.
#[inline]
pub(crate) fn bump(counter: &AtomicU64, n: u64) {
    counter.store(counter.load(Ordering::Relaxed).wrapping_add(n), Ordering::Relaxed);
}
#[inline]
pub(crate) fn drop_one(counter: &AtomicU64) {
    counter.store(counter.load(Ordering::Relaxed).wrapping_sub(1), Ordering::Relaxed);
}

impl ThreadStats {
    /// One run of `ns` nanoseconds on the thread that owns the block.
    #[inline]
    pub(crate) fn ran(&self, ns: u64) {
        bump(&self.executed, 1);
        bump(&self.exec_ns, ns);
        if ns > self.max_exec_ns.load(Ordering::Relaxed) {
            self.max_exec_ns.store(ns, Ordering::Relaxed);
        }
        let us = ns / 1000;
        let bucket = if us < TIME_FLOOR_US {
            0
        } else {
            ((us / TIME_FLOOR_US).ilog2() as usize + 1).min(TIME_BUCKETS - 1)
        };
        bump(&self.times[bucket], 1);
    }

    pub(crate) fn json(&self, kind: &str, index: usize, cut: u64) -> String {
        let get = |c: &AtomicU64| c.load(Ordering::Relaxed);
        format!(
            "{{\"kind\":\"{kind}\",\"index\":{index},\"accepted\":{},\"open\":{},\"requests\":{},\"executed\":{},\"execNs\":{},\"maxAwayNs\":{},\"toWorker\":{},\"toNode\":{},\"needsNode\":{},\"restarts\":{},\"timeouts\":{},\"busy\":{},\"dropped\":{},\"overruns\":{},\"moduleMisses\":{},\"sections\":{},\"lockedSections\":{},\"publishedSections\":{},\"directWrites\":{},\"cutOff\":{cut},\"timesFloorUs\":{TIME_FLOOR_US},\"times\":[{}]}}",
            get(&self.accepted),
            get(&self.open),
            get(&self.requests),
            get(&self.executed),
            get(&self.exec_ns),
            get(&self.max_exec_ns),
            get(&self.to_worker),
            get(&self.to_node),
            get(&self.needs_node),
            get(&self.restarts),
            get(&self.timeouts),
            get(&self.busy),
            get(&self.dropped),
            get(&self.overruns),
            get(&self.module_misses),
            get(&self.sections),
            get(&self.locked_sections),
            get(&self.published_sections),
            get(&self.direct_writes),
            self.times.iter().map(|t| get(t).to_string()).collect::<Vec<_>>().join(","),
        )
    }
}

/// What every thread shares of one service thread.
pub struct ThreadShared {
    pub index: usize,
    /// Wakes the thread's loop: something is in one of its rings, or the
    /// server is stopping.
    pub waker: AtomicWaker,
    pub stats: ThreadStats,
    pub budget: OnceLock<Arc<ThreadBudget>>,
}

/// What every thread shares of one query worker.
pub struct WorkerShared {
    pub index: usize,
    pub stats: ThreadStats,
    parked: AtomicBool,
    thread: OnceLock<std::thread::Thread>,
    pub budget: OnceLock<Arc<ThreadBudget>>,
}

impl WorkerShared {
    /// Wakes the worker whatever it is doing (the server stops).
    pub fn unpark(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }
    /// Something was pushed into one of the worker's rings.
    #[inline]
    pub fn wake(&self) {
        // The worker raises `parked` and then looks at its rings again;
        // the push happened before this load: one of the two sees the
        // other (both SeqCst).
        if self.parked.load(Ordering::SeqCst) {
            if let Some(thread) = self.thread.get() {
                thread.unpark();
            }
        }
    }
}

/// The status of every thread, for `/native/admin/rs/threads`.
pub struct ThreadsStatus {
    pub service: Vec<Arc<ThreadShared>>,
    pub workers: Vec<Arc<WorkerShared>>,
    /// The run queue's workers (`run_pool.rs`), once they have started.
    pub run: OnceLock<Vec<Arc<crate::run_pool::RunnerShared>>>,
    pub config: ThreadsConfig,
}

impl ThreadsStatus {
    /// What the health sampler takes of the HTTP threads: open
    /// connections, requests answered and their time, each the sum of
    /// every service thread's own counter (relaxed loads; no thread is
    /// stopped or asked).
    pub fn health(&self) -> psinode_native::health::sampler::HttpTotals {
        psinode_native::health::sampler::HttpTotals {
            connections: self.sum(|s| &s.open),
            requests: self.sum(|s| &s.answered),
            request_time_us: self.sum(|s| &s.answer_us),
        }
    }

    /// What the log's activity line takes of the HTTP threads: requests
    /// answered, and how many of them with a 5xx (relaxed loads of every
    /// service thread's own counters).
    pub fn activity(&self) -> (u64, u64) {
        (self.sum(|s| &s.answered), self.sum(|s| &s.answered_5xx))
    }

    /// The sum of one counter over the service threads and the run
    /// queue's workers (each thread's own block; relaxed loads).
    pub fn sum(&self, field: impl Fn(&ThreadStats) -> &AtomicU64) -> u64 {
        let run = self.run.get().map(|r| r.as_slice()).unwrap_or(&[]);
        self.service
            .iter()
            .map(|t| &t.stats)
            .chain(run.iter().map(|r| &r.stats))
            .map(|stats| field(stats).load(Ordering::Relaxed))
            .fold(0u64, u64::wrapping_add)
    }

    pub fn json(&self) -> String {
        let cut = |b: &OnceLock<Arc<ThreadBudget>>| b.get().map_or(0, |b| b.cut());
        let mut threads: Vec<String> = self
            .service
            .iter()
            .map(|t| t.stats.json("service", t.index, cut(&t.budget)))
            .collect();
        threads.extend(self.workers.iter().map(|w| w.stats.json("worker", w.index, cut(&w.budget))));
        if let Some(run) = self.run.get() {
            threads.extend(run.iter().map(|r| r.stats.json("run", r.index, r.cut())));
        }
        let c = &self.config;
        format!(
            "{{\"serviceThreads\":{},\"queryThreads\":{},\"inlineBudgetUs\":{},\"clockTickUs\":{},\"queryQueueSize\":{},\"nodeQueueSize\":{},\"local\":{},\"threads\":[{}]}}",
            c.service_threads,
            c.query_workers,
            c.inline_budget.as_micros(),
            c.clock_tick().as_micros(),
            c.worker_queue,
            c.node_queue,
            c.local.is_some(),
            threads.join(",")
        )
    }
}

/// What a run on a thread that is not the node thread ended with.
pub enum Ran {
    Reply(Response),
    NeedsNode,
    /// Cut off. With the reply the failure produced, if it produced one.
    TimedOut(Option<Response>),
    /// The run met a module no thread has loaded, on a thread that does
    /// not load modules. Nothing of it is visible; it runs again on a
    /// query worker, which loads the module for every thread.
    Elsewhere,
}

/// A thread's equipment for executing queries. Made on the thread.
pub struct LocalExec {
    pub node: Rc<Node>,
    to_node: Arc<dyn crate::node::Executor>,
    budget: Arc<ThreadBudget>,
    /// The records of the run in hand: written out when the run is the
    /// one whose result is used, dropped with a run that is abandoned (it
    /// runs again elsewhere and logs there).
    logs: Rc<RefCell<Vec<(Level, String)>>>,
    logger: SharedLogger,
    held: Rc<Cell<Option<Outcome>>>,
    /// 2: a run since the last look of the timer; 1: none since then, and
    /// the thread still holds the published values it last read; 0: it
    /// holds none.
    active: Cell<u8>,
}

impl LocalExec {
    /// `number`: which thread of the node this is (1, 2, ...): its block
    /// of socket numbers.
    ///
    /// `loads_modules`: whether this thread loads (or compiles) a module
    /// that no thread has loaded yet. A service thread with query workers
    /// does not: [`Ran::Elsewhere`].
    ///
    /// `to_node`: the way to tell the node thread that this thread wrote a
    /// row the node acts on (the run queue's notification, the host
    /// configuration, a shutdown request).
    pub fn new(
        config: &LocalConfig,
        usage: Option<Arc<psinode_native::usage_meter::UsageMeter>>,
        limits: Arc<Limits>,
        clock: &BudgetClock,
        number: u32,
        loads_modules: bool,
        to_node: Arc<dyn crate::node::Executor>,
    ) -> Result<LocalExec, String> {
        let database = config.database.attach().map_err(|e| e.to_string())?;
        let artifacts = config.artifacts.as_ref().map(psizam::engine::ArtifactCache::in_directory);
        let cache = if loads_modules {
            WasmCache::new(config.cache_size, artifacts)
        } else {
            WasmCache::deferring(config.cache_size, artifacts)
        }
        .map_err(|e| e.to_string())?;
        let system = Rc::new(SystemContext::new(database, cache));
        *system.usage.borrow_mut() = usage;
        let budget = clock.register();
        *system.thread_budget.borrow_mut() = Some(budget.clone());
        let logs: Rc<RefCell<Vec<(Level, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let node = Node::new_thread(
            system,
            limits,
            thread_socket_base(number),
            Box::new({
                let logs = logs.clone();
                move |level, message| logs.borrow_mut().push((level, message.to_string()))
            }),
        )?;
        Ok(LocalExec {
            node,
            to_node,
            budget,
            logs,
            logger: config.logger.clone(),
            held: Rc::new(Cell::new(None)),
            active: Cell::new(0),
        })
    }

    pub fn budget(&self) -> &Arc<ThreadBudget> {
        &self.budget
    }

    /// Runs `req` here. `limit`: when it is cut off. `timeout_is_final`:
    /// a run that is cut off is answered with the timeout (its log
    /// records are written); otherwise it runs again elsewhere and logs
    /// there.
    pub fn run(&self, req: Rc<Request>, peer: Peer, limit: Option<Duration>, timeout_is_final: bool) -> Ran {
        let db = &self.node.system.shared_database;
        let req_for_error = req.clone();
        let peer_secure = peer.secure;
        db.clear_needs_node();
        self.active.set(2);
        self.held.set(None);
        // What the run writes to the node-local databases stays in this
        // thread until the run is known to be the one whose result is
        // used: a run that is abandoned leaves nothing behind.
        db.begin_deferred();
        self.node.take_thread_flags();
        self.budget.begin(limit);
        handle_request(
            &self.node,
            req,
            peer,
            Box::new({
                let held = self.held.clone();
                move |outcome| held.set(Some(outcome))
            }),
        );
        // The clock raises the thread's flag when the limit has passed,
        // whatever the thread is doing then: also after the service has
        // sent its reply, and after `serve` has returned and before this
        // line. A run is cut off only if it was stopped before it
        // answered: `serve` failed with the timeout and no reply had been
        // sent. One that answered has its answer, as a run the C++
        // watchdog fires on too late has (a reply that was sent is sent;
        // `catch (...) { if (timedOut) throw TimeoutException{}; }`: only
        // a failure becomes a timeout). Without this a query that had
        // answered was counted as a timeout and its 200 sent as "the
        // timeout", or, with no hint, run a second time on a worker.
        let fired = self.budget.end();
        let cut_off = fired && self.node.serve_timed_out.get();
        let needs_node = db.needs_node();
        let elsewhere = self.node.system.wasm_cache.take_deferred();
        // Nothing of an abandoned run stays: its socket (if its context
        // did not close it) and that socket's row.
        if self.node.sockets.count() > 1 {
            self.node.sockets.clear_thread();
            db.clear_thread_rows();
        }
        let ran = match (needs_node, cut_off, self.held.take()) {
            (true, _, _) => Ran::NeedsNode,
            _ if elsewhere => Ran::Elsewhere,
            (false, true, Some(Outcome::Response(response))) => Ran::TimedOut(Some(response)),
            (false, true, _) => Ran::TimedOut(None),
            (false, false, Some(Outcome::Response(response))) => Ran::Reply(response),
            // An upgrade, or a request whose socket outlives its context
            // without anything having been written (it cannot be: the
            // write is what "needs the node thread"): the node thread's.
            (false, false, _) => Ran::NeedsNode,
        };
        // Usage metering: the time of every run is charged where it ran
        // (`handle_request`); the request itself and its bytes are counted
        // once, by the run whose result is used.
        let final_run = matches!(ran, Ran::Reply(_)) || (timeout_is_final && matches!(ran, Ran::TimedOut(_)));
        // The node-local rows the run wrote are published now, before its
        // reply leaves: a request that follows the reply reads them on
        // whatever thread it runs. Those of an abandoned run are dropped.
        let flags = self.node.take_thread_flags();
        let ran = match db.end_deferred(&self.node.writer, final_run) {
            Ok(published) => {
                if published && flags != 0 {
                    // The node thread is told what it has to look at; if it
                    // has stopped there is nobody to tell.
                    let _ = self.to_node.post(Box::new(move |node| node.apply_thread_flags(flags)));
                }
                ran
            }
            Err(e) => {
                // Not published: the reply the run made says something
                // that is not so.
                let message = format!("the node-local databases could not be written: {e}");
                self.logs.borrow_mut().push((Level::Error, message.clone()));
                Ran::Reply(HttpReplyBuilder::detached(self.node.config.limits.clone(), &req_for_error, peer_secure).error(500, &message))
            }
        };
        if let Some((who, bytes)) = self.node.request_usage.take() {
            if final_run {
                who.add(psinode_native::usage::UsageField::Requests, 1);
                who.add(psinode_native::usage::UsageField::BytesIn, bytes);
            }
        }
        let mut logs = self.logs.borrow_mut();
        if final_run {
            for (level, message) in logs.iter() {
                (self.logger)(*level, message);
            }
        }
        logs.clear();
        ran
    }

    /// The thread is about to run something that is not a request (a row
    /// of the run queue): it holds published values again ([`idle`]).
    ///
    /// [`idle`]: LocalExec::idle
    pub(crate) fn mark_active(&self) {
        self.active.set(2);
    }

    /// The records the log socket of this thread took since the last call:
    /// written (`write`), or dropped with a run whose result is not used.
    pub(crate) fn finish_logs(&self, write: bool) {
        let mut logs = self.logs.borrow_mut();
        if write {
            for (level, message) in logs.iter() {
                (self.logger)(*level, message);
            }
        }
        logs.clear();
    }

    /// Copies what the thread's database handle counted into the thread's
    /// block (four stores).
    pub fn mirror(&self, stats: &ThreadStats) {
        let s = self.node.system.shared_database.subjective_stats();
        stats.sections.store(s.sections, Ordering::Relaxed);
        stats.locked_sections.store(s.locked_sections, Ordering::Relaxed);
        stats.published_sections.store(s.published_sections, Ordering::Relaxed);
        stats.direct_writes.store(s.direct_writes, Ordering::Relaxed);
    }

    /// The thread is going to be idle: it stops holding the head and the
    /// node-local databases it last read, so that the node thread can
    /// release them.
    ///
    /// Called from a timer: the values are let go at the second call in a
    /// row with no run in between, so a thread that is serving keeps them.
    pub fn idle(&self) {
        match self.active.get() {
            // Ran since the last call.
            2 => self.active.set(1),
            1 => {
                self.active.set(0);
                self.node.system.shared_database.release_published();
            }
            _ => {}
        }
    }

    /// The end of the thread.
    pub fn shutdown(&self) {
        self.node.shutdown_sockets();
    }
}

/// The time budget a client gave with its request, if it gave one.
pub fn budget_hint(req: &Request) -> Option<Duration> {
    let text = req.headers.get(BUDGET_HEADER)?;
    let millis: f64 = std::str::from_utf8(text).ok()?.trim().parse().ok()?;
    (millis.is_finite() && millis > 0.0)
        .then(|| Duration::from_nanos((millis.min(86_400_000.0) * 1e6) as u64))
}

/// Whether a request is the node thread's without a local attempt: a
/// native endpoint, an upgrade, a pushed transaction, and a target that is
/// not a path.
pub fn is_node_request(req: &Request) -> bool {
    !req.target.starts_with(b"/")
        || req.target.starts_with(b"/native/")
        || req.headers.contains("upgrade")
        || (req.method == "POST" && req.target.starts_with(b"/push_transaction"))
}

/// The limit of a query that is not run inline: `http-timeout` if the node
/// has one, and the client's hint if that is less.
pub fn worker_limit(limits: &Limits, hint: Option<Duration>) -> Option<Duration> {
    let usec = limits.idle_timeout_us.load(Ordering::Relaxed);
    let node = (usec >= 0).then(|| Duration::from_micros(usec as u64));
    match (node, hint) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// The reply to a query that was cut off at its limit: what the failed run
/// produced, or the same failure in the node's words.
pub fn timeout_reply(limits: &Arc<Limits>, req: &Request, peer: &Peer, produced: Option<Response>) -> Response {
    produced.unwrap_or_else(|| {
        HttpReplyBuilder::detached(limits.clone(), req, peer.secure)
            .error(500, &psinode_native::Error::Timeout.to_string())
    })
}

/// The reply when a queue is full.
pub fn busy_reply(limits: &Arc<Limits>, req: &Request, peer: &Peer) -> Response {
    let mut response = HttpReplyBuilder::detached(limits.clone(), req, peer.secure)
        .error(503, "The node is busy; try again");
    response.headers.set("Retry-After", "1");
    response
}

/// A query for a worker.
pub struct WorkItem {
    /// Names the connection to the thread that owns it.
    pub token: u64,
    pub req: Request,
    pub peer: Peer,
    pub limit: Option<Duration>,
}

/// A worker's answer. The request comes back with it: it is the owning
/// thread's memory, and a query that needs the node thread goes on from
/// there.
pub struct WorkDone {
    pub token: u64,
    pub ran: RanSend,
    pub req: Request,
    pub peer: Peer,
}

/// [`Ran`], as it crosses threads.
pub enum RanSend {
    Reply(Response),
    NeedsNode,
    TimedOut(Option<Response>),
    /// The worker could not run anything (it failed to start).
    Failed,
}

/// The rings between one worker and one service thread, the worker's ends.
pub struct WorkerPort {
    pub from: Consumer<WorkItem>,
    pub to: Producer<WorkDone>,
    pub thread: Arc<ThreadShared>,
}

pub struct WorkerArgs {
    pub shared: Arc<WorkerShared>,
    pub ports: Vec<WorkerPort>,
    pub local: LocalConfig,
    pub usage: Option<Arc<psinode_native::usage_meter::UsageMeter>>,
    pub limits: Arc<Limits>,
    pub clock: Arc<BudgetClock>,
    /// The worker's thread number in the node (socket numbers).
    pub number: u32,
    pub stop: Arc<AtomicBool>,
    /// The way onto the node thread ([`LocalExec::new`]).
    pub to_node: Arc<dyn crate::node::Executor>,
}

/// A query worker's loop.
pub fn worker(args: WorkerArgs) {
    let _ = args.shared.thread.set(std::thread::current());
    let exec = match LocalExec::new(&args.local, args.usage.clone(), args.limits.clone(), &args.clock, args.number, true, args.to_node.clone()) {
        Ok(exec) => {
            let _ = args.shared.budget.set(exec.budget().clone());
            Some(exec)
        }
        Err(e) => {
            (args.local.logger)(Level::Error, &format!("query worker {}: {e}", args.shared.index));
            None
        }
    };
    let stats = &args.shared.stats;
    while !args.stop.load(Ordering::SeqCst) {
        let mut any = false;
        // One query from each service thread in turn.
        for port in &args.ports {
            let Some(item) = port.from.pop() else {
                continue;
            };
            any = true;
            let WorkItem { token, req, peer, limit } = item;
            let (ran, req) = match &exec {
                Some(exec) => {
                    let req = Rc::new(req);
                    let started = Instant::now();
                    let ran = exec.run(req.clone(), peer.clone(), limit, true);
                    let ns = started.elapsed().as_nanos() as u64;
                    stats.ran(ns);
                    exec.mirror(stats);
                    let ran = match ran {
                        Ran::Reply(response) => RanSend::Reply(response),
                        // (A worker loads modules: `Elsewhere` cannot be.)
                        Ran::NeedsNode | Ran::Elsewhere => {
                            bump(&stats.needs_node, 1);
                            RanSend::NeedsNode
                        }
                        Ran::TimedOut(response) => {
                            bump(&stats.timeouts, 1);
                            RanSend::TimedOut(response)
                        }
                    };
                    // The run's contexts are gone, so the request is this
                    // thread's alone again.
                    let req = Rc::try_unwrap(req).unwrap_or_else(|rc| (*rc).clone());
                    (ran, req)
                }
                None => (RanSend::Failed, req),
            };
            // Never full: the service thread counts what it has here and
            // the ring back is as large as the ring in.
            let mut done = WorkDone { token, ran, req, peer };
            loop {
                match port.to.push(done) {
                    Ok(()) => break,
                    Err(back) => {
                        if args.stop.load(Ordering::SeqCst) {
                            return;
                        }
                        done = back;
                        std::thread::yield_now();
                    }
                }
            }
            port.thread.waker.wake();
        }
        if !any {
            if let Some(exec) = &exec {
                exec.idle();
            }
            args.shared.parked.store(true, Ordering::SeqCst);
            if args.ports.iter().all(|p| p.from.is_empty()) && !args.stop.load(Ordering::SeqCst) {
                std::thread::park_timeout(Duration::from_millis(250));
            }
            args.shared.parked.store(false, Ordering::SeqCst);
        }
    }
    if let Some(exec) = &exec {
        exec.shutdown();
    }
}

impl WorkerShared {
    pub fn new(index: usize) -> WorkerShared {
        WorkerShared {
            index,
            stats: ThreadStats::default(),
            parked: AtomicBool::new(false),
            thread: OnceLock::new(),
            budget: OnceLock::new(),
        }
    }
}

#[cfg(test)]
mod slot_tests {
    use super::*;
    use crate::run_pool::{run_workers, MAX_RUN_WORKERS};

    #[test]
    fn the_run_queue_has_at_most_two_workers_and_the_slots_follow() {
        assert_eq!(MAX_RUN_WORKERS, 2);
        assert_eq!([0, 1, 2, 3, 4, 60].map(run_workers), [1, 1, 2, 2, 2, 2]);
        assert_eq!(executing_threads(1, 2), 2 + 1 + 1 + 2);
        assert_eq!(executing_threads(4, 2), 2 + 4 + 2 + 2);
        assert_eq!(executing_threads(54, 2), 60);
        assert!(check_slots(54, 2).is_ok());
        assert!(check_slots(55, 2).is_err());
        assert!(check_slots(56, 0).is_ok());
        assert!(check_slots(57, 0).is_err());
    }
}
