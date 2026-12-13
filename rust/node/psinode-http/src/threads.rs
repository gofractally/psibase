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
//! # A request on a thread ([`LocalExec::run`])
//!
//! A request is run as the node thread runs it (`handle_request`), with
//! these differences. Its reply is **held back** until the run has ended.
//! Its socket lives in the thread's own set, with a row of the thread's own
//! while the request is served. A socket of another thread that it names is
//! reached by message, and `socketOpen` is asked of the node thread
//! (`node.rs`). The run ends in one of these ways:
//!
//! * [`Ran::Reply`]: answered;
//! * [`Ran::Pending`]: the service kept the request's socket to answer it
//!   later (a pushed transaction that waits for its block, a request that
//!   waits for an outgoing one). The socket stays in this thread's set, its
//!   row is published, and the answer, from whichever thread's run sends
//!   it, arrives as a message for this thread
//!   ([`LocalExec::drain_foreign`]) and goes to the connection then;
//! * [`Ran::TimedOut`]: cut off at its limit;
//! * [`Ran::Elsewhere`]: it met a module no thread has loaded, on a thread
//!   that leaves loading to the workers.
//!
//! **No run is given up once anything of it has left its thread.** A
//! service thread runs a request under the inline budget and may start it
//! again on a worker if the budget passes or a module has to be loaded
//! (the last two results): that is only so while the run has changed
//! nothing outside the thread: no section of it has published, it has
//! written no row directly, it has sent nothing to a socket of another
//! thread and has opened no connection. The first such thing
//! (`SharedDatabase::commit_run`) makes the run one that is finished where
//! it is: its limit becomes the request's own (`http-timeout`, or the
//! client's hint), the thread loads what modules it needs, and a timeout
//! from then on is the request's answer. A run that was already stopped
//! when it gets there does not do the thing. A section therefore publishes
//! at its own commit and holds what it took (the memory databases, the
//! node-local root) for the section only.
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
    /// `HttpConfig::validate_host_config` for this thread: a request served
    /// here that writes the host configuration is checked here.
    pub validate_host_config: Option<psinode_native::db::SharedValidateHostConfig>,
    /// The node has index threads: a thread that tries a transaction runs
    /// its index requests too, and what they took is what the producer
    /// allows for them (`IndexThreads::for_trials`).
    pub trial_indexing: Option<psinode_native::index_threads::TrialIndexing>,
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
    /// The node's threads with a socket set: how a service on one thread
    /// reaches a socket of another.
    pub router: Arc<psinode_native::socket::SocketRouter>,
    /// The node's usage meter: what connections and the threads' runs
    /// charge to. `None`: nothing is metered.
    pub usage: Option<Arc<psinode_native::usage_meter::UsageMeter>>,
    /// The time between two blocks of the chain: a query that waits for a
    /// block (`parking.rs`) waits this long and `parking::WAIT_MARGIN`.
    pub block_interval: Duration,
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
            router: psinode_native::socket::SocketRouter::new(),
            usage: None,
            block_interval: Duration::from_secs(1),
        }
    }
}

impl ThreadsConfig {
    /// The node's options (`psinode_options::options::thread_options` and
    /// `service-threads`).
    pub fn of(
        options: &psinode_options::options::Options,
        local: Option<LocalConfig>,
    ) -> ThreadsConfig {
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
            router: psinode_native::socket::SocketRouter::new(),
            usage: None,
            block_interval: Duration::from_secs(1),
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

/// Sessions of the store the engine takes for itself: the compactor, the
/// release thread and an auxiliary session (the engine of the next pin; the
/// one pinned now takes fewer, and the room is left).
pub const ENGINE_SLOTS: usize = 3;

/// How many threads of a node hold a database handle of their own with
/// `service_threads` and `query_workers`, one session of the store each:
///
/// `1 + 1 + service_threads + min(max(service_threads, 1), 2) + query_workers`
///
/// the thread that executes blocks; the thread that runs the HTTP side's
/// `Node` (the run queue and its timer, WebSockets and peer connections,
/// outgoing requests, native endpoints: `psinode-rs-http`); the service
/// threads; the run queue's workers (`run_pool::run_workers`); the query
/// workers. (The acceptor, the budget clock and the health sampler execute
/// no service and hold no handle; the sampler's reader is one of
/// [`RESERVED_SLOTS`].)
pub fn executing_threads(service_threads: usize, query_workers: usize) -> usize {
    2 + service_threads + crate::run_pool::run_workers(service_threads) + query_workers
}

/// The sessions of the store (and reader slots of each published value:
/// `psinode_native::published::MAX_READERS`, 64, the store's session
/// slots) there are for [`executing_threads`]: 64 less [`ENGINE_SLOTS`]
/// less [`RESERVED_SLOTS`].
pub fn slots_for_threads() -> usize {
    psinode_native::published::MAX_READERS - ENGINE_SLOTS - RESERVED_SLOTS
}

/// Whether the store has a session and each published value a reader slot
/// for every thread of such a node. `Err`: the message a node that cannot
/// start with these settings gives. Nothing falls back to another thread
/// when the slots run out: the settings are refused.
pub fn check_slots(service_threads: usize, query_workers: usize) -> Result<(), String> {
    let limit = slots_for_threads();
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
        "service-threads = {service_threads} with query-threads = {query_workers} needs {needed} database sessions (the block thread, the thread of the run queue and the WebSockets, {service_threads} HTTP threads, {run} run threads, {query_workers} query threads) and the store has {limit} for them ({} less {ENGINE_SLOTS} of the engine's own and {RESERVED_SLOTS} of the node's): service-threads may be at most {most} with query-threads = {query_workers}",
        psinode_native::published::MAX_READERS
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
    /// Requests given to the node thread without a local attempt (native
    /// endpoints, upgrades to a WebSocket).
    pub to_node: AtomicU64,
    /// Runs that changed something outside this thread (a section that
    /// published, a message to a socket of another thread, a connection
    /// opened) and so were finished here whatever they took.
    pub effects: AtomicU64,
    /// Pushed transactions (`POST /push_transaction`) served here.
    pub pushes: AtomicU64,
    /// Requests whose socket outlived their run on this thread: answered
    /// later, by a message from the run that had the answer.
    pub kept: AtomicU64,
    /// Operations of services of other threads on this thread's sockets
    /// that were done here, and those that named a socket that had gone.
    pub foreign: AtomicU64,
    pub foreign_stale: AtomicU64,
    /// Continuations of posted runs executed here (a worker of the run
    /// queue).
    pub continuations: AtomicU64,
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
    /// Queries that named a block to be answered at or after
    /// (gofractally/psibase#2425; `parking.rs`), on the thread that owns
    /// their connection. Parked; of those, answered when the block was
    /// published, and answered when the wait ended without it (one that is
    /// parked now is in neither yet).
    pub parked: AtomicU64,
    pub parked_at_block: AtomicU64,
    pub parked_wait_ended: AtomicU64,
    /// Not parked, and answered at once: the session had its limit parked
    /// already; the request had no session; the block was too far above
    /// the head.
    pub unparked_session_limit: AtomicU64,
    pub unparked_no_session: AtomicU64,
    pub unparked_too_far: AtomicU64,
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
    counter.store(
        counter.load(Ordering::Relaxed).wrapping_add(n),
        Ordering::Relaxed,
    );
}
#[inline]
pub(crate) fn drop_one(counter: &AtomicU64) {
    counter.store(
        counter.load(Ordering::Relaxed).wrapping_sub(1),
        Ordering::Relaxed,
    );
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
            "{{\"kind\":\"{kind}\",\"index\":{index},\"accepted\":{},\"open\":{},\"requests\":{},\"executed\":{},\"execNs\":{},\"maxAwayNs\":{},\"toWorker\":{},\"toNode\":{},\"effects\":{},\"pushes\":{},\"kept\":{},\"foreign\":{},\"foreignStale\":{},\"continuations\":{},\"restarts\":{},\"timeouts\":{},\"busy\":{},\"dropped\":{},\"overruns\":{},\"moduleMisses\":{},\"sections\":{},\"lockedSections\":{},\"publishedSections\":{},\"directWrites\":{},\"parked\":{},\"parkedAtBlock\":{},\"parkedWaitEnded\":{},\"unparkedSessionLimit\":{},\"unparkedNoSession\":{},\"unparkedTooFar\":{},\"cutOff\":{cut},\"timesFloorUs\":{TIME_FLOOR_US},\"times\":[{}]}}",
            get(&self.accepted),
            get(&self.open),
            get(&self.requests),
            get(&self.executed),
            get(&self.exec_ns),
            get(&self.max_exec_ns),
            get(&self.to_worker),
            get(&self.to_node),
            get(&self.effects),
            get(&self.pushes),
            get(&self.kept),
            get(&self.foreign),
            get(&self.foreign_stale),
            get(&self.continuations),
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
            get(&self.parked),
            get(&self.parked_at_block),
            get(&self.parked_wait_ended),
            get(&self.unparked_session_limit),
            get(&self.unparked_no_session),
            get(&self.unparked_too_far),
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
        threads.extend(
            self.workers
                .iter()
                .map(|w| w.stats.json("worker", w.index, cut(&w.budget))),
        );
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
    /// The service kept the request's socket: the answer comes later, to
    /// the slot ([`ReplySlot::on_reply`]).
    Pending(Rc<ReplySlot>),
    /// Cut off at its limit, with the reply the failure produced, if it
    /// produced one. `restart`: nothing of the run left the thread and the
    /// limit was the thread's, not the request's: it may run again where
    /// long queries run. Otherwise the timeout is the request's answer.
    TimedOut {
        produced: Option<Response>,
        restart: bool,
    },
    /// The run met a module no thread has loaded, on a thread that does
    /// not load modules, before anything of it left the thread. It runs
    /// again on a query worker, which loads the module for every thread.
    Elsewhere,
}

/// Where the outcome of a request on a thread goes: kept until the run has
/// ended, and, for a request the service answers later, given to whoever
/// asked for it then.
#[derive(Default)]
pub struct ReplySlot {
    outcome: Cell<Option<Outcome>>,
    /// The request's socket went away without an answer.
    dropped: Cell<bool>,
    late: RefCell<Option<Box<dyn FnOnce(Option<Outcome>)>>>,
}

impl ReplySlot {
    fn give(&self, outcome: Option<Outcome>) {
        let late = self.late.borrow_mut().take();
        match (late, outcome) {
            (Some(late), outcome) => late(outcome),
            (None, Some(outcome)) => self.outcome.set(Some(outcome)),
            (None, None) => self.dropped.set(true),
        }
    }
    fn take(&self) -> Option<Outcome> {
        self.outcome.take()
    }
    /// `late` gets the request's outcome when there is one (at once, if
    /// there is one already); `None`: the socket went away unanswered and
    /// the connection is to be closed.
    pub fn on_reply(&self, late: Box<dyn FnOnce(Option<Outcome>)>) {
        match self.outcome.take() {
            Some(outcome) => late(Some(outcome)),
            None if self.dropped.get() => late(None),
            None => *self.late.borrow_mut() = Some(late),
        }
    }
    /// What `handle_request` is given: dropped without a call, the slot is
    /// told that there will be no answer.
    fn sender(slot: &Rc<ReplySlot>) -> crate::handle_request::ReplySender {
        struct Guard(Option<Rc<ReplySlot>>);
        impl Drop for Guard {
            fn drop(&mut self) {
                if let Some(slot) = self.0.take() {
                    slot.give(None);
                }
            }
        }
        let mut guard = Guard(Some(slot.clone()));
        Box::new(move |outcome| {
            if let Some(slot) = guard.0.take() {
                slot.give(Some(outcome));
            }
        })
    }
}

/// The limits of the run in hand, for the thread's run guard
/// (`SharedDatabase::set_run_guard`).
#[derive(Default)]
struct RunLimits {
    /// A run is in progress whose limit is the thread's own (`first`) and
    /// not yet the request's (`full`).
    armed: Cell<bool>,
    first: Cell<Duration>,
    full: Cell<Option<Duration>>,
    /// The guard found the run stopped already.
    refused: Cell<bool>,
}

/// A thread's equipment for executing queries. Made on the thread.
pub struct LocalExec {
    pub node: Rc<Node>,
    to_node: Arc<dyn crate::node::Executor>,
    budget: Arc<ThreadBudget>,
    /// The records of the run in hand: written out when the run is the
    /// one whose result is used, dropped with a run that is given up (it
    /// runs again elsewhere and logs there).
    logs: Rc<RefCell<Vec<(Level, String)>>>,
    logger: SharedLogger,
    limits: Rc<RunLimits>,
    /// Whether this thread leaves loading modules to the workers.
    defers: bool,
    /// Operations of services of other threads on this thread's sockets.
    inbox: std::sync::mpsc::Receiver<psinode_native::socket::Foreign>,
    inbox_waiting: Arc<std::sync::atomic::AtomicUsize>,
    /// Counters of this thread (plain cells; `mirror` copies them).
    effects: Cell<u64>,
    pushes: Cell<u64>,
    kept: Cell<u64>,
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
    /// that no thread has loaded yet for a run nothing of which has left
    /// the thread. A service thread with query workers does not:
    /// [`Ran::Elsewhere`].
    ///
    /// `to_node`: the way onto the node thread (`socketOpen`; and to tell
    /// it that this thread wrote a row the node acts on: the run queue's
    /// notification, the host configuration, a shutdown request).
    ///
    /// `router`, `wake`: the node's threads with sockets, and how this
    /// thread is woken when an operation on one of its sockets has been
    /// posted to it (`None`: the thread keeps no socket past a run and is
    /// not registered: a worker of the run queue).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: &LocalConfig,
        usage: Option<Arc<psinode_native::usage_meter::UsageMeter>>,
        limits: Arc<Limits>,
        clock: &BudgetClock,
        number: u32,
        loads_modules: bool,
        to_node: Arc<dyn crate::node::Executor>,
        router: &Arc<psinode_native::socket::SocketRouter>,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<LocalExec, String> {
        let database = config.database.attach().map_err(|e| e.to_string())?;
        let artifacts = config
            .artifacts
            .as_ref()
            .map(psizam::engine::ArtifactCache::in_directory);
        let cache = if loads_modules {
            WasmCache::new(config.cache_size, artifacts)
        } else {
            WasmCache::deferring(config.cache_size, artifacts)
        }
        .map_err(|e| e.to_string())?;
        let system = Rc::new(SystemContext::new(database, cache));
        *system.usage.borrow_mut() = usage;
        if let Some(node) = &config.trial_indexing {
            *system.index_threads.borrow_mut() = Some(Rc::new(
                psinode_native::index_threads::IndexThreads::for_trials(node.clone()),
            ));
        }
        let budget = clock.register();
        *system.thread_budget.borrow_mut() = Some(budget.clone());
        let logs: Rc<RefCell<Vec<(Level, String)>>> = Rc::new(RefCell::new(Vec::new()));
        let node = Node::new_thread(
            system,
            limits,
            thread_socket_base(number),
            router.clone(),
            to_node.clone(),
            config.validate_host_config.clone(),
            Box::new({
                let logs = logs.clone();
                move |level, message| logs.borrow_mut().push((level, message.to_string()))
            }),
        )?;
        let (inbox_tx, inbox) = std::sync::mpsc::channel();
        let inbox_waiting = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        if let Some(wake) = wake {
            let waiting = inbox_waiting.clone();
            router
                .register(
                    number,
                    Box::new(move |op| {
                        waiting.fetch_add(1, Ordering::SeqCst);
                        let sent = inbox_tx.send(op).is_ok();
                        wake();
                        sent
                    }),
                )
                .map_err(|e| e.to_string())?;
        }
        // Before the first thing of a run that leaves this thread: the
        // run is finished here.
        let run_limits = Rc::new(RunLimits::default());
        node.system.shared_database.set_run_guard(Some(Rc::new({
            let (run_limits, budget, system) =
                (run_limits.clone(), budget.clone(), node.system.clone());
            let defers = !loads_modules;
            move || {
                if run_limits.refused.get() {
                    return false;
                }
                if run_limits.armed.replace(false)
                    && !budget.extend(run_limits.first.get(), run_limits.full.get())
                {
                    run_limits.refused.set(true);
                    return false;
                }
                if defers {
                    system.wasm_cache.set_defer(false);
                }
                true
            }
        })));
        Ok(LocalExec {
            node,
            to_node,
            budget,
            logs,
            logger: config.logger.clone(),
            limits: run_limits,
            defers: !loads_modules,
            inbox,
            inbox_waiting,
            effects: Cell::new(0),
            pushes: Cell::new(0),
            kept: Cell::new(0),
            active: Cell::new(0),
        })
    }

    pub fn budget(&self) -> &Arc<ThreadBudget> {
        &self.budget
    }

    /// Runs `req` here. `limit`: when it is cut off while nothing of it
    /// has left the thread; `full`: when it is cut off once something has
    /// (the request's own limit). `timeout_is_final`: `limit` is the
    /// request's own limit already, and a run that is cut off is answered
    /// with the timeout.
    pub fn run(
        &self,
        req: Rc<Request>,
        peer: Peer,
        limit: Option<Duration>,
        full: Option<Duration>,
        timeout_is_final: bool,
    ) -> Ran {
        let db = &self.node.system.shared_database;
        let req_for_error = req.clone();
        let peer_secure = peer.secure;
        let is_push = req.method == "POST" && req.target.starts_with(b"/push_transaction");
        self.active.set(2);
        let slot = Rc::new(ReplySlot::default());
        db.begin_run();
        self.node.take_thread_flags();
        self.limits.refused.set(false);
        match limit {
            Some(first) if !timeout_is_final => {
                self.limits.first.set(first);
                self.limits.full.set(full);
                self.limits.armed.set(true);
            }
            _ => self.limits.armed.set(false),
        }
        if self.defers {
            self.node.system.wasm_cache.set_defer(true);
        }
        self.budget.begin(limit);
        handle_request(&self.node, req, peer, ReplySlot::sender(&slot));
        // The clock raises the thread's flag when the limit has passed,
        // whatever the thread is doing then: also after the service has
        // sent its reply, and after `serve` has returned and before this
        // line. A run is cut off only if it was stopped before it
        // answered: `serve` failed with the timeout and no reply had been
        // sent (or the run was refused its first change outside the thread
        // because the limit had passed). One that answered has its answer,
        // as a run the C++ watchdog fires on too late has (a reply that was
        // sent is sent; `catch (...) { if (timedOut) throw
        // TimeoutException{}; }`: only a failure becomes a timeout).
        let fired = self.budget.end();
        self.limits.armed.set(false);
        let cut_off = fired && (self.node.serve_timed_out.get() || self.limits.refused.get());
        let elsewhere = self.node.system.wasm_cache.take_deferred();
        let effects = db.run_has_effects();
        let socket = self.node.last_socket.borrow_mut().take();
        let given_up = (cut_off && !timeout_is_final || elsewhere) && !effects;
        let ran = if given_up {
            // Nothing of the run stays: its socket (if its context did not
            // close it) and that socket's row.
            if let Some(socket) = &socket {
                self.node.sockets.drop_socket(socket);
            }
            if elsewhere {
                Ran::Elsewhere
            } else {
                Ran::TimedOut {
                    produced: None,
                    restart: true,
                }
            }
        } else {
            match (slot.take(), cut_off) {
                (Some(Outcome::Response(response)), false) => Ran::Reply(response),
                (Some(Outcome::Response(response)), true) => Ran::TimedOut {
                    produced: Some(response),
                    restart: false,
                },
                // (A request that asks for a WebSocket is the node
                // thread's before it runs: `is_node_request`.)
                (Some(Outcome::Upgrade { .. }), _) => Ran::Reply(
                    HttpReplyBuilder::detached(
                        self.node.config.limits.clone(),
                        &req_for_error,
                        peer_secure,
                    )
                    .error(500, "a WebSocket was accepted on a thread that keeps none"),
                ),
                (None, true) => Ran::TimedOut {
                    produced: None,
                    restart: false,
                },
                (None, false) => match socket.filter(|socket| self.node.sockets.holds(socket)) {
                    // The service kept the socket: every thread's services
                    // may name it and read its row from here.
                    Some(socket) => match db.commit_run().and_then(|()| {
                        self.node
                            .sockets
                            .keep(&self.node.writer, &socket)
                            .map_err(|e| psinode_native::db::Error::Message(e.to_string()))
                    }) {
                        Ok(()) => {
                            self.kept.set(self.kept.get() + 1);
                            Ran::Pending(slot.clone())
                        }
                        Err(e) => {
                            let message = format!("the request's socket could not be kept: {e}");
                            self.logs.borrow_mut().push((Level::Error, message.clone()));
                            self.node.sockets.drop_socket(&socket);
                            Ran::Reply(
                                HttpReplyBuilder::detached(
                                    self.node.config.limits.clone(),
                                    &req_for_error,
                                    peer_secure,
                                )
                                .error(500, &message),
                            )
                        }
                    },
                    // (It cannot be: a socket that closes unanswered is
                    // answered by the node.)
                    None => Ran::Reply(
                        HttpReplyBuilder::detached(
                            self.node.config.limits.clone(),
                            &req_for_error,
                            peer_secure,
                        )
                        .error(500, "the request was not answered"),
                    ),
                },
            }
        };
        if db.run_has_effects() {
            self.effects.set(self.effects.get() + 1);
        }
        if is_push && !given_up {
            self.pushes.set(self.pushes.get() + 1);
        }
        // The node thread is told which rows it acts on were written (they
        // are published: a section publishes at its commit); if it has
        // stopped there is nobody to tell.
        let flags = self.node.take_thread_flags();
        if flags != 0 {
            let _ = self
                .to_node
                .post(Box::new(move |node| node.apply_thread_flags(flags)));
        }
        // Usage metering: the time of every run is charged where it ran
        // (`handle_request`); the request itself and its bytes are counted
        // once, by the run whose result is used.
        if let Some((who, bytes)) = self.node.request_usage.take() {
            if !given_up {
                who.add(psinode_native::usage::UsageField::Requests, 1);
                who.add(psinode_native::usage::UsageField::BytesIn, bytes);
            }
        }
        self.finish_logs(!given_up);
        ran
    }

    /// Does what services of other threads asked of this thread's sockets
    /// since the last call (a reply to a request that waits here, a change
    /// of its flags), and what that leaves behind (a socket's close). How
    /// many operations there were.
    pub fn drain_foreign(&self) -> usize {
        if self.inbox_waiting.load(Ordering::SeqCst) == 0 {
            return 0;
        }
        let mut done = 0;
        self.active.set(2);
        self.node.system.shared_database.begin_run();
        // What a socket's close runs (`x-http::close`) has the limit of a
        // request that is not run inline.
        let limit = worker_limit(&self.node.config.limits, None);
        while let Ok(op) = self.inbox.try_recv() {
            self.inbox_waiting.fetch_sub(1, Ordering::SeqCst);
            self.budget.begin(limit);
            self.node.foreign(op);
            self.node.drain_local();
            self.budget.end();
            done += 1;
        }
        let flags = self.node.take_thread_flags();
        if flags != 0 {
            let _ = self
                .to_node
                .post(Box::new(move |node| node.apply_thread_flags(flags)));
        }
        self.finish_logs(true);
        done
    }

    /// The version of the published head: it changes when a head is
    /// published (one load of a line that only a publication writes).
    pub fn head_version(&self) -> u64 {
        self.node.system.shared_database.head_version()
    }

    /// The number of the block that is the published head, as a query run
    /// on this thread now would read it; 0: the chain has no block. The
    /// thread holds the published head from here ([`idle`]).
    ///
    /// [`idle`]: LocalExec::idle
    pub fn head_block(&self) -> psibase::BlockNum {
        self.active.set(2);
        let head = self.node.system.shared_database.get_head();
        head.block_id().map_or(0, psibase::get_block_num)
    }

    /// Whether an operation on one of this thread's sockets waits to be
    /// done ([`LocalExec::drain_foreign`]).
    pub fn has_foreign(&self) -> bool {
        self.inbox_waiting.load(Ordering::SeqCst) != 0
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

    /// Copies what the thread's database handle and this value counted
    /// into the thread's block (plain stores).
    pub fn mirror(&self, stats: &ThreadStats) {
        let s = self.node.system.shared_database.subjective_stats();
        stats.sections.store(s.sections, Ordering::Relaxed);
        stats
            .locked_sections
            .store(s.locked_sections, Ordering::Relaxed);
        stats
            .published_sections
            .store(s.published_sections, Ordering::Relaxed);
        stats
            .direct_writes
            .store(s.direct_writes, Ordering::Relaxed);
        stats.effects.store(self.effects.get(), Ordering::Relaxed);
        stats.pushes.store(self.pushes.get(), Ordering::Relaxed);
        stats.kept.store(self.kept.get(), Ordering::Relaxed);
        stats
            .foreign
            .store(self.node.foreign_done.get(), Ordering::Relaxed);
        stats
            .foreign_stale
            .store(self.node.foreign_stale.get(), Ordering::Relaxed);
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
        self.node.system.shared_database.set_run_guard(None);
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

/// Whether a request is the node thread's, decided before it runs: a
/// native endpoint (the node thread has the node's own state behind them),
/// an upgrade (a WebSocket lives on the node thread), and a target that is
/// not a path.
pub fn is_node_request(req: &Request) -> bool {
    !req.target.starts_with(b"/")
        || req.target.starts_with(b"/native/")
        || req.headers.contains("upgrade")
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
pub fn timeout_reply(
    limits: &Arc<Limits>,
    req: &Request,
    peer: &Peer,
    produced: Option<Response>,
) -> Response {
    produced.unwrap_or_else(|| {
        // The refusal, as for any run of `serve` that failed
        let body = crate::handle_request::serve_refusal(&psinode_native::Error::Timeout, false);
        // (and, as that one, readable by the sibling page that asked)
        let builder = HttpReplyBuilder::detached_for(limits.clone(), req, peer.secure);
        let mut response = builder.error_with(500, &body, false, "application/json");
        builder.failure_for_sibling(&mut response);
        response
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

/// A worker's answer. The request comes back with it (it is the owning
/// thread's memory), unless the answer came after the run: then the
/// request's socket had it, and it went with the socket.
pub struct WorkDone {
    pub token: u64,
    pub ran: RanSend,
    pub req: Option<Request>,
    pub peer: Peer,
}

/// [`Ran`], as it crosses threads.
pub enum RanSend {
    Reply(Response),
    TimedOut(Option<Response>),
    /// The request's socket went away without an answer: the connection is
    /// closed.
    Closed,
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
    pub router: Arc<psinode_native::socket::SocketRouter>,
}

/// A query worker's loop.
pub fn worker(args: WorkerArgs) {
    let _ = args.shared.thread.set(std::thread::current());
    let wake: Arc<dyn Fn() + Send + Sync> = {
        let shared = args.shared.clone();
        Arc::new(move || shared.wake())
    };
    let exec = match LocalExec::new(
        &args.local,
        args.usage.clone(),
        args.limits.clone(),
        &args.clock,
        args.number,
        true,
        args.to_node.clone(),
        &args.router,
        Some(wake),
    ) {
        Ok(exec) => {
            let _ = args.shared.budget.set(exec.budget().clone());
            Some(exec)
        }
        Err(e) => {
            (args.local.logger)(
                Level::Error,
                &format!("query worker {}: {e}", args.shared.index),
            );
            None
        }
    };
    let stats = &args.shared.stats;
    let ports: Vec<Rc<WorkerPort>> = args.ports.into_iter().map(Rc::new).collect();
    // Never full for long: the service thread takes what is in the ring
    // back whenever it is woken.
    fn give_back(port: &WorkerPort, mut done: WorkDone, stop: &AtomicBool) -> bool {
        loop {
            match port.to.push(done) {
                Ok(()) => break,
                Err(back) => {
                    if stop.load(Ordering::SeqCst) {
                        return false;
                    }
                    done = back;
                    std::thread::yield_now();
                }
            }
        }
        port.thread.waker.wake();
        true
    }
    while !args.stop.load(Ordering::SeqCst) {
        let mut any = false;
        // What services of other threads asked of the sockets that wait
        // here (a request whose service answers later).
        if let Some(exec) = &exec {
            if exec.drain_foreign() != 0 {
                any = true;
                exec.mirror(stats);
            }
        }
        // One query from each service thread in turn.
        for port in &ports {
            let Some(item) = port.from.pop() else {
                continue;
            };
            any = true;
            let WorkItem {
                token,
                req,
                peer,
                limit,
            } = item;
            let (ran, req) = match &exec {
                Some(exec) => {
                    let req = Rc::new(req);
                    let started = Instant::now();
                    let ran = exec.run(req.clone(), peer.clone(), limit, limit, true);
                    let ns = started.elapsed().as_nanos() as u64;
                    stats.ran(ns);
                    exec.mirror(stats);
                    let ran = match ran {
                        Ran::Reply(response) => RanSend::Reply(response),
                        Ran::Pending(slot) => {
                            // Answered later: the answer goes to the
                            // connection's thread from here then.
                            let (port, stop, peer) =
                                (port.clone(), args.stop.clone(), peer.clone());
                            slot.on_reply(Box::new(move |outcome| {
                                let ran = match outcome {
                                    Some(Outcome::Response(response)) => RanSend::Reply(response),
                                    _ => RanSend::Closed,
                                };
                                give_back(
                                    &port,
                                    WorkDone {
                                        token,
                                        ran,
                                        req: None,
                                        peer,
                                    },
                                    &stop,
                                );
                            }));
                            continue;
                        }
                        // (A worker loads modules, and its limit is the
                        // request's: neither can be.)
                        Ran::Elsewhere | Ran::TimedOut { restart: true, .. } => {
                            RanSend::TimedOut(None)
                        }
                        Ran::TimedOut { produced, .. } => {
                            bump(&stats.timeouts, 1);
                            RanSend::TimedOut(produced)
                        }
                    };
                    // The run's contexts are gone, so the request is this
                    // thread's alone again.
                    let req = Rc::try_unwrap(req).unwrap_or_else(|rc| (*rc).clone());
                    (ran, req)
                }
                None => (RanSend::Failed, req),
            };
            if !give_back(
                port,
                WorkDone {
                    token,
                    ran,
                    req: Some(req),
                    peer,
                },
                &args.stop,
            ) {
                return;
            }
        }
        if !any {
            if let Some(exec) = &exec {
                exec.idle();
            }
            args.shared.parked.store(true, Ordering::SeqCst);
            if ports.iter().all(|p| p.from.is_empty())
                && !exec.as_ref().is_some_and(LocalExec::has_foreign)
                && !args.stop.load(Ordering::SeqCst)
            {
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
        // 64 sessions, 3 of the engine's own, 4 of the node's.
        assert_eq!(slots_for_threads(), 57);
        assert_eq!(executing_threads(51, 2), 57);
        assert!(check_slots(51, 2).is_ok());
        assert!(check_slots(52, 2).is_err());
        assert!(check_slots(53, 0).is_ok());
        assert!(check_slots(54, 0).is_err());
    }
}
