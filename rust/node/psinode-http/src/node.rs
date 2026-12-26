//! Where requests run: the node's execution thread, and the way onto it.
//!
//! # The abstraction
//!
//! Everything that executes a service (a request's `x-http::serve`, a
//! WebSocket message's `recv`, a socket's `close`, a posted run, the timer)
//! is a job given to an [`Executor`]. The I/O side never touches the
//! database or a context; it sends plain data in and gets plain data back.
//!
//! # What is behind it
//!
//! One thread ([`Node::run`]) that owns the [`Node`] of the node: the run
//! queue and its timer, the WebSockets (the peers' among them), the
//! outgoing requests of services, the native endpoints. The requests
//! themselves are served by the threads that own their connections and by
//! the query workers (`threads.rs`), each with a `Node` of its own
//! ([`Node::new_thread`]): a database handle, a system context and module
//! cache, and a socket set that holds the sockets of the requests that
//! thread is serving, also those a service keeps to answer later. Posted
//! `speculative` and `verify` runs execute on the run queue's workers with
//! their continuations (`run_pool.rs`).
//!
//! A service on one thread that names a socket of another (the reply to a
//! request that waits, from a continuation, from a block's callbacks, from
//! the reply of an outgoing request) does not touch it: the operation is a
//! message to the thread that has the socket
//! (`psinode_native::socket::SocketRouter`, [`Node::foreign`]). No request
//! is given up on one thread and run again on another because of what it
//! did; `socketOpen` on a thread that is not this one is a message to this
//! one, whose answer the caller waits for ([`Node::open_for`]).
//!
//! The order of events on one connection does not depend on it: a
//! connection gives one request at a time and waits for its reply.

use crate::handle_request::HttpConfig;
use psibase::{HostConfigRow, PendingShutdownRow};
use psinode_native::db::{DatabaseCallbacks, WriterPtr};
use psinode_native::log_socket::make_log_socket;
use psinode_native::run_queue::{runs_on_a_worker, Polled, RunQueue, Taken};
use psinode_native::socket::Sockets;
use psinode_native::system_context::SystemContext;
use psinode_native::transaction_context::monotonic_nanos;
use psinode_native::watchdog::WatchdogManager;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

/// Work for the execution thread, from any thread.
pub type Job = Box<dyn FnOnce(&Rc<Node>) + Send>;
/// Work the execution thread gives itself (a socket's `on_close`).
pub type LocalJob = Box<dyn FnOnce(&Rc<Node>)>;

/// Starts an outgoing connection on the I/O thread.
pub(crate) type ClientStart = Box<dyn FnOnce(&crate::server::Client)>;

/// The way onto the execution layer. See the module documentation.
pub trait Executor: Send + Sync {
    /// Queues `job`. `false`: the node has stopped and the job was dropped.
    fn post(&self, job: Job) -> bool;
}

/// The executor of [`Node::run`]: one queue, one thread.
#[derive(Clone)]
pub struct NodeExecutor {
    tx: mpsc::Sender<Job>,
}

impl Executor for NodeExecutor {
    fn post(&self, job: Job) -> bool {
        self.tx.send(job).is_ok()
    }
}

/// The queue of the execution thread. Made before the node, so that the
/// server can be given the executor first.
pub struct JobQueue {
    rx: mpsc::Receiver<Job>,
}

pub fn job_queue() -> (NodeExecutor, JobQueue) {
    let (tx, rx) = mpsc::channel();
    (NodeExecutor { tx }, JobQueue { rx })
}

/// How many jobs [`Node::run`] takes between two looks at the run queue.
const JOBS_BETWEEN_RUNS: usize = 256;

/// Severity of a log record (the levels of the C++ log).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Notice,
    Warning,
    Error,
    Critical,
}

pub type Logger = Box<dyn Fn(Level, &str)>;

/// What finishes a request whose answer was made on another thread.
pub(crate) type Deferred = Box<dyn FnOnce(std::result::Result<Vec<u8>, String>)>;

/// `ShutdownArgs` of `PendingShutdownRow::args` (JSON).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShutdownArgs {
    pub restart: bool,
    pub force: bool,
    pub soft: bool,
}

/// The kinds of work a [`Node`] executes on behalf of HTTP
/// (gofractally/psibase#2277: none of it is to run on the thread that
/// executes blocks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Work {
    /// Requests (`handle_request`), by why they came: a pushed transaction,
    Pushes,
    /// a native endpoint (`/native/`),
    Native,
    /// a request that asks for an upgrade to a WebSocket,
    Upgrades,
    /// and any other: one a thread began and could not finish (it opened a
    /// connection, its socket outlived its run), or one of a server without
    /// threads of its own.
    Other,
    /// Continuations of posted runs (`run_done`).
    Continuations,
    /// Posted runs and timers executed whole.
    Runs,
    /// Messages of WebSockets given to a service.
    SocketMessages,
    /// Sockets whose close was run.
    SocketCloses,
    /// Replies to and failures of a service's outgoing requests.
    ClientReplies,
    /// Replies of services to requests, made into HTTP replies
    /// (`HttpSocket::send`).
    Replies,
}

const WORK_KINDS: usize = 10;
const WORK_NAMES: [&str; WORK_KINDS] = [
    "pushes",
    "native",
    "upgrades",
    "other",
    "continuations",
    "runs",
    "socketMessages",
    "socketCloses",
    "clientReplies",
    "replies",
];

/// What the thread that executes blocks did that it would not have done
/// without HTTP. One block of counters that only that thread writes (plain
/// load and store) and anybody reads.
#[repr(align(128))]
pub struct BlockThreadWork {
    /// Work of a [`Node`] that ran on the thread that executes blocks: all
    /// of it must stay 0.
    kinds: [std::sync::atomic::AtomicU64; WORK_KINDS],
    /// `socketSend` of a service that ran in block execution (r-transact's
    /// callbacks answering `wait_for`), given to the thread that owns the
    /// socket, and `socketSetFlags` likewise.
    pub forwarded_sends: std::sync::atomic::AtomicU64,
    pub forwarded_flags: std::sync::atomic::AtomicU64,
    /// Notifications that a row the HTTP side acts on was written in block
    /// execution (the run queue's): a job of flag bits, no service code.
    pub flag_posts: std::sync::atomic::AtomicU64,
    /// Operations of the chain itself that a native endpoint asked for
    /// (`push_boot`).
    pub chain_calls: std::sync::atomic::AtomicU64,
}

static BLOCK_THREAD_WORK: BlockThreadWork = BlockThreadWork {
    kinds: [const { std::sync::atomic::AtomicU64::new(0) }; WORK_KINDS],
    forwarded_sends: std::sync::atomic::AtomicU64::new(0),
    forwarded_flags: std::sync::atomic::AtomicU64::new(0),
    flag_posts: std::sync::atomic::AtomicU64::new(0),
    chain_calls: std::sync::atomic::AtomicU64::new(0),
};

thread_local! {
    static IS_BLOCK_THREAD: Cell<bool> = const { Cell::new(false) };
}

/// The calling thread is the one that executes blocks, in a node whose
/// HTTP side runs on other threads. From here on any work of a [`Node`]
/// that runs on this thread is counted in [`block_thread_work`] (and a live
/// test fails on it).
pub fn mark_block_thread() {
    IS_BLOCK_THREAD.with(|flag| flag.set(true));
}

pub fn on_block_thread() -> bool {
    IS_BLOCK_THREAD.with(|flag| flag.get())
}

pub fn block_thread_work() -> &'static BlockThreadWork {
    &BLOCK_THREAD_WORK
}

impl BlockThreadWork {
    /// `counter += n`, by the thread that executes blocks.
    pub fn bump(counter: &std::sync::atomic::AtomicU64, n: u64) {
        use std::sync::atomic::Ordering::Relaxed;
        counter.store(counter.load(Relaxed).wrapping_add(n), Relaxed);
    }
    pub fn json(&self) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        let mut out = String::from("{");
        for (name, counter) in WORK_NAMES.iter().zip(&self.kinds) {
            out.push_str(&format!("\"{name}\":{},", counter.load(Relaxed)));
        }
        out.push_str(&format!(
            "\"forwardedSends\":{},\"forwardedFlags\":{},\"flagPosts\":{},\"chainCalls\":{}}}",
            self.forwarded_sends.load(Relaxed),
            self.forwarded_flags.load(Relaxed),
            self.flag_posts.load(Relaxed),
            self.chain_calls.load(Relaxed)
        ));
        out
    }
}

/// What a [`Node`] executed on behalf of HTTP, by kind. Plain cells: only
/// the node's own thread writes them, and it is asked for them (the status
/// target). Work that runs on the thread that executes blocks
/// ([`mark_block_thread`]) is counted there instead.
#[derive(Default)]
pub struct NodeWork {
    kinds: [Cell<u64>; WORK_KINDS],
}

impl NodeWork {
    pub(crate) fn count(&self, kind: Work) {
        if on_block_thread() {
            BlockThreadWork::bump(&BLOCK_THREAD_WORK.kinds[kind as usize], 1);
        } else {
            let counter = &self.kinds[kind as usize];
            counter.set(counter.get() + 1);
        }
    }
    pub fn get(&self, kind: Work) -> u64 {
        self.kinds[kind as usize].get()
    }
    pub fn json(&self) -> String {
        let fields: Vec<String> = WORK_NAMES
            .iter()
            .zip(&self.kinds)
            .map(|(name, counter)| format!("\"{name}\":{}", counter.get()))
            .collect();
        format!("{{{}}}", fields.join(","))
    }
}

/// Socket 0 in the set of a thread that is not the node thread: a message
/// for the producers is given to the node thread, which sends it on its
/// socket 0.
struct ProducersElsewhere {
    base: psinode_native::socket::SocketBase,
    shared: psinode_native::db::SharedDatabase,
    to_node: Arc<dyn Executor>,
}

impl psinode_native::socket::Socket for ProducersElsewhere {
    fn base(&self) -> &psinode_native::socket::SocketBase {
        &self.base
    }
    fn send(
        self: Rc<Self>,
        _writer: &psinode_native::db::Writer,
        data: &[u8],
        flags: u32,
    ) -> psinode_native::Result<()> {
        // The message leaves this thread.
        self.shared
            .commit_run()
            .map_err(|e| psinode_native::Error::msg(e.to_string()))?;
        let data = data.to_vec();
        let posted = self.to_node.post(Box::new(move |node| {
            match node.sockets.send(
                &node.writer,
                psibase::SocketRow::PRODUCER_MULTICAST,
                &data,
                flags,
                None,
            ) {
                Ok(0) => {}
                Ok(errno) => node.log(
                    Level::Warning,
                    &format!("a message for the producers from another thread: errno {errno}"),
                ),
                Err(e) => node.log(
                    Level::Warning,
                    &format!("a message for the producers from another thread: {e}"),
                ),
            }
        }));
        if posted {
            Ok(())
        } else {
            Err(psinode_native::Error::msg("Shutting down"))
        }
    }
    fn info(&self) -> psibase::SocketInfo {
        psibase::SocketInfo::ProducerMulticastSocketInfo(psibase::ProducerMulticastSocketInfo {})
    }
}

/// The state of the execution thread.
pub struct Node {
    /// What this node executed on behalf of HTTP.
    pub work: NodeWork,
    /// The number of WebSockets last given to the health counters.
    websockets_told: Cell<usize>,
    /// One immutable revision shared by all observers of signed deployments.
    pub(crate) deployment_feed: RefCell<crate::deployment::Feed>,
    pub system: Rc<SystemContext>,
    pub sockets: Rc<Sockets>,
    pub writer: WriterPtr,
    pub config: HttpConfig,
    pub run_queue: RunQueue,
    /// The run queue's workers (`run_pool.rs`), once the server has
    /// started. `None`: every posted run executes on this thread (a
    /// thread's node view; a caller that gave no shareable database).
    run_pool: RefCell<Option<Rc<crate::run_pool::RunPool>>>,
    posted: RefCell<VecDeque<LocalJob>>,
    run_queue_notified: Rc<Cell<bool>>,
    host_config_changed: Rc<Cell<bool>>,
    shutdown_changed: Rc<Cell<bool>>,
    /// The row that turns the hand-off of marked events on and off was
    /// written or removed (`marked.rs`).
    marked_outlet_changed: Rc<Cell<bool>>,
    /// The hand-off of marked events to x-notify, once the node serves
    /// (`marked.rs`).
    pub(crate) marked: RefCell<Option<Arc<crate::marked::Handoff>>>,
    /// Set when a service asked the node to stop (`x-admin`'s
    /// `/shutdown`).
    pub shutdown: RefCell<Option<ShutdownArgs>>,
    stop: Cell<bool>,
    /// Rust only: how many requests this thread has executed
    /// (`handle_request`), for the measurements of plan T32.
    pub requests: Cell<u64>,
    /// Rust only: whether the last request this thread executed
    /// (`handle_request`) was stopped at its limit before it answered: the
    /// call of `serve` failed with `Error::Timeout` and the service had not
    /// sent its reply. A run whose limit passes after the reply was sent,
    /// or after `serve` has returned, is not one (`LocalExec::run`).
    pub serve_timed_out: Cell<bool>,
    /// On a thread's node: whom the request `handle_request` just ran is
    /// charged to, and its bytes. The caller counts the request if the run
    /// is the one whose result is used (`threads.rs`).
    pub request_usage: Cell<Option<(psinode_native::usage_meter::UsageHandle, u64)>>,
    /// The node is stopping: no outgoing connection is started any more
    /// (C++ `Sockets::add` fails with "Shutting down" from the moment the
    /// socket set is shut down, which is before the peers are closed: a
    /// peer that x-peers would dial again when its connection closes is
    /// not dialled).
    pub closing: Cell<bool>,
    /// When the run queue's timer is due, for [`Node::turn`].
    next_timer: Cell<Option<std::time::Instant>>,
    /// When the run queue is looked at again after a worker could not
    /// start a run (its row, and rows that were held behind it, are still
    /// in the queue).
    run_retry: Cell<Option<std::time::Instant>>,
    pub(crate) websockets: RefCell<HashMap<u64, Rc<crate::websocket::WebSocket>>>,
    /// The outgoing requests that have not been answered (`send_request`).
    pub(crate) clients: RefCell<HashMap<u64, Rc<crate::send_request::HttpClientSocket>>>,
    /// Names WebSockets and outgoing requests to the I/O thread.
    pub(crate) next_websocket: Cell<u64>,
    /// The way onto the I/O thread for outgoing connections, once the
    /// server has started; until then they wait in `pending_clients`.
    client: RefCell<Option<crate::server::Client>>,
    pending_clients: RefCell<Vec<ClientStart>>,
    /// Plan T32: the rings the replies to the service threads' requests go
    /// back through, one per service thread; this thread is their one
    /// producer.
    reply_ports: RefCell<Option<Rc<Vec<crate::server::NodePort>>>>,
    /// Requests whose answer another thread is making (a range of the
    /// health ring): what to do with the answer when it is posted back.
    deferred: RefCell<HashMap<u64, Deferred>>,
    next_deferred: Cell<u64>,
    /// Every thread's counters, once the server has started (the perf
    /// figures read them).
    threads_status: RefCell<Option<Arc<crate::threads::ThreadsStatus>>>,
    logger: Logger,
    /// Plan T32: this is the view of a thread that is not the node thread
    /// (a service thread, a query worker, a worker of the run queue): its
    /// system context is attached to the database without the writer and
    /// its socket set is its own ([`Node::new_thread`]).
    pub thread: bool,
    /// On a thread's node: the socket of the request `handle_request` ran
    /// last, for the caller, which decides what becomes of it
    /// (`threads.rs`, `LocalExec::run`).
    pub(crate) last_socket: RefCell<Option<Rc<dyn psinode_native::socket::Socket>>>,
    /// The close locks this thread keeps for contexts of other threads on
    /// sockets they opened here ([`Node::open_for`]), until the context
    /// lets go ([`Node::foreign`]).
    parked: RefCell<HashMap<i32, psinode_native::socket::SocketAutoCloseSet>>,
    /// Operations of services of other threads on this node's sockets
    /// ([`Node::foreign`]): how many were done, and how many named a socket
    /// that had gone meanwhile.
    pub foreign_done: Cell<u64>,
    pub foreign_stale: Cell<u64>,
    /// On a thread's node: the rows the node acts on that the run in hand
    /// wrote (`DatabaseCallbacks` flags), until the run's writes are
    /// published and the node thread is told ([`Node::apply_thread_flags`]).
    thread_flags: Rc<Cell<psinode_native::db::CallbackFlags>>,
    this: Weak<Node>,
}

impl Node {
    /// The node-side setup of `psinode`'s `run` up to the HTTP server
    /// (`main.cpp:1716-1749`, `:1962-2060`): the socket set with the log
    /// socket, the watchdog, the database callbacks, the environment and
    /// the host configuration rows, the node-local services if the
    /// database has none ([`crate::init::initialize_database`] is the
    /// caller's to run, before or after: it needs the package directory).
    pub fn new(
        system: Rc<SystemContext>,
        writer: WriterPtr,
        config: HttpConfig,
        host_config: &HostConfigRow,
        logger: Logger,
    ) -> Result<Rc<Node>, String> {
        let err = |e: psinode_native::Error| e.to_string();
        let sockets = match system.sockets() {
            Some(sockets) => sockets,
            None => {
                let sockets = Sockets::new(system.shared_database.clone()).map_err(err)?;
                *system.sockets.borrow_mut() = Some(sockets.clone());
                sockets
            }
        };
        if system.watchdog_manager.borrow().is_none() {
            *system.watchdog_manager.borrow_mut() = Some(Arc::new(WatchdogManager::new()));
        }
        let run_queue_notified = Rc::new(Cell::new(true));
        let host_config_changed = Rc::new(Cell::new(false));
        let shutdown_changed = Rc::new(Cell::new(false));
        let marked_outlet_changed = Rc::new(Cell::new(false));
        let callbacks = {
            let run_queue = run_queue_notified.clone();
            let host_config = host_config_changed.clone();
            let shutdown = shutdown_changed.clone();
            let marked_outlet = marked_outlet_changed.clone();
            move |node: &Node| DatabaseCallbacks {
                // C++ `node.chain().onChangeNextTransaction(...)`
                next_transaction: node.config.next_transaction.is_some().then(|| {
                    let node = node.this.clone();
                    Box::new(move || {
                        if let Some(node) = node.upgrade() {
                            if let Some(next_transaction) = &node.config.next_transaction {
                                next_transaction();
                            }
                        }
                    }) as Box<dyn Fn()>
                }),
                run_queue: Some(Box::new(move || run_queue.set(true))),
                validate_host_config: node.config.validate_host_config.clone().map(|validate| {
                    Box::new(move |row: &[u8]| validate(row))
                        as psinode_native::db::ValidateHostConfig
                }),
                host_config: Some(Box::new(move || host_config.set(true))),
                shutdown: Some(Box::new(move || shutdown.set(true))),
                marked_outlet: Some(Box::new(move || marked_outlet.set(true))),
                // C++ `node.chain().onSocketOpen(service.get_connector())`
                socket_open: Some(Box::new({
                    let node = node.this.clone();
                    move |args, add| match node.upgrade() {
                        Some(node) => {
                            crate::send_request::send_request(&node, args, add).map(|()| None)
                        }
                        None => Err(psinode_native::Error::msg("Shutting down")),
                    }
                })),
                // C++ `node.chain().onSocketP2P(...)`
                socket_p2p: node.config.socket_p2p.is_some().then(|| {
                    let node = node.this.clone();
                    Box::new(move |connection| {
                        if let Some(node) = node.upgrade() {
                            if let Some(socket_p2p) = &node.config.socket_p2p {
                                socket_p2p(connection);
                            }
                        }
                    }) as Box<psinode_native::socket::SocketP2P>
                }),
            }
        };
        let node = Rc::new_cyclic(|this| Node {
            work: NodeWork::default(),
            websockets_told: Cell::new(usize::MAX),
            deployment_feed: RefCell::default(),
            system,
            sockets,
            writer,
            config,
            run_queue: RunQueue::new(None),
            run_pool: RefCell::new(None),
            posted: RefCell::new(VecDeque::new()),
            run_queue_notified,
            host_config_changed,
            shutdown_changed,
            marked_outlet_changed,
            marked: RefCell::new(None),
            shutdown: RefCell::new(None),
            stop: Cell::new(false),
            requests: Cell::new(0),
            serve_timed_out: Cell::new(false),
            request_usage: Cell::new(None),
            closing: Cell::new(false),
            next_timer: Cell::new(Some(std::time::Instant::now())),
            run_retry: Cell::new(None),
            websockets: RefCell::new(HashMap::new()),
            clients: RefCell::new(HashMap::new()),
            next_websocket: Cell::new(1),
            client: RefCell::new(None),
            pending_clients: RefCell::new(Vec::new()),
            reply_ports: RefCell::new(None),
            deferred: RefCell::new(HashMap::new()),
            next_deferred: Cell::new(0),
            threads_status: RefCell::new(None),
            logger,
            thread: false,
            last_socket: RefCell::new(None),
            parked: RefCell::new(HashMap::new()),
            foreign_done: Cell::new(0),
            foreign_stale: Cell::new(0),
            thread_flags: Rc::new(Cell::new(0)),
            this: this.clone(),
        });
        node.system
            .shared_database
            .set_callbacks(Some(Rc::new(callbacks(&node))));
        // The log socket (`main.cpp:1717`).
        if node.sockets.get(psibase::SocketRow::LOG).is_none() {
            let weak = node.this.clone();
            let log = make_log_socket(Box::new(move |record| {
                if let Some(node) = weak.upgrade() {
                    let level = match record.severity {
                        0 => Level::Debug,
                        1 => Level::Info,
                        2 => Level::Notice,
                        3 => Level::Warning,
                        4 => Level::Error,
                        _ => Level::Critical,
                    };
                    let service = record
                        .service
                        .map(|s| format!("[{s}] "))
                        .unwrap_or_default();
                    node.log(level, &format!("{service}{}", record.message));
                }
            }));
            node.sockets
                .set(&node.writer, psibase::SocketRow::LOG, &log)
                .map_err(err)?;
        }
        node.write_session_rows(host_config).map_err(err)?;
        Ok(node)
    }

    /// Plan T32: the view of a thread that serves requests (or executes
    /// rows of the run queue) and is not the node thread. `system`: a
    /// context of this thread, whose database handle was attached
    /// (`SharedDatabaseRef::attach`). `sockets_base`: the thread's block of
    /// socket numbers (`psinode_native::socket::thread_socket_base`).
    /// `router`: the node's threads with sockets; `to_node`: the way onto
    /// the node thread.
    ///
    /// Such a node runs `handle_request` whole, whatever the request does:
    /// it writes node-local rows in its sections, its socket lives in this
    /// thread's set for as long as the service keeps it, a socket of
    /// another thread is reached by message, and `socketOpen` is asked of
    /// the node thread, which has the outgoing connections. Its
    /// configuration has no native endpoint (`/native/` is the node
    /// thread's, as are upgrades to a WebSocket: `threads::is_node_request`).
    pub fn new_thread(
        system: Rc<SystemContext>,
        limits: Arc<crate::handle_request::Limits>,
        sockets_base: i32,
        router: Arc<psinode_native::socket::SocketRouter>,
        to_node: Arc<dyn Executor>,
        validate_host_config: Option<psinode_native::db::SharedValidateHostConfig>,
        logger: Logger,
    ) -> Result<Rc<Node>, String> {
        let shared = system.shared_database.clone();
        if shared.is_writer() {
            return Err("a thread's node needs an attached database handle".into());
        }
        let sockets = Sockets::new_thread(shared.clone(), sockets_base);
        sockets.attach_router(router);
        let to_node_for_producers = to_node.clone();
        *system.sockets.borrow_mut() = Some(sockets.clone());
        let writer = shared.create_writer();
        let mut config = HttpConfig::new(0, None);
        config.limits = limits;
        {
            let mut status = config.status.borrow_mut();
            status.startup = false;
            status.needgenesis = false;
        }
        let thread_flags = Rc::new(Cell::new(0));
        let node = Rc::new_cyclic(|this| Node {
            work: NodeWork::default(),
            websockets_told: Cell::new(usize::MAX),
            deployment_feed: RefCell::default(),
            system,
            sockets,
            writer,
            config,
            run_queue: RunQueue::new(None),
            run_pool: RefCell::new(None),
            posted: RefCell::new(VecDeque::new()),
            run_queue_notified: Rc::new(Cell::new(false)),
            host_config_changed: Rc::new(Cell::new(false)),
            shutdown_changed: Rc::new(Cell::new(false)),
            marked_outlet_changed: Rc::new(Cell::new(false)),
            marked: RefCell::new(None),
            shutdown: RefCell::new(None),
            stop: Cell::new(false),
            requests: Cell::new(0),
            serve_timed_out: Cell::new(false),
            request_usage: Cell::new(None),
            closing: Cell::new(false),
            next_timer: Cell::new(None),
            run_retry: Cell::new(None),
            websockets: RefCell::new(HashMap::new()),
            clients: RefCell::new(HashMap::new()),
            next_websocket: Cell::new(1),
            client: RefCell::new(None),
            pending_clients: RefCell::new(Vec::new()),
            reply_ports: RefCell::new(None),
            deferred: RefCell::new(HashMap::new()),
            next_deferred: Cell::new(0),
            threads_status: RefCell::new(None),
            logger,
            thread: true,
            last_socket: RefCell::new(None),
            parked: RefCell::new(HashMap::new()),
            foreign_done: Cell::new(0),
            foreign_stale: Cell::new(0),
            thread_flags: thread_flags.clone(),
            this: this.clone(),
        });
        // A row the node acts on, written by this thread: remembered, and
        // the node thread told when the run has ended.
        let flag = |bit: psinode_native::db::CallbackFlags| {
            let flags = thread_flags.clone();
            Some(Box::new(move || flags.set(flags.get() | bit)) as Box<dyn Fn()>)
        };
        shared.set_callbacks(Some(Rc::new(DatabaseCallbacks {
            next_transaction: flag(DatabaseCallbacks::NEXT_TRANSACTION_FLAG),
            run_queue: flag(DatabaseCallbacks::RUN_QUEUE_FLAG),
            // The write of the host configuration is checked on the thread
            // that executes it, before it is stored.
            validate_host_config: validate_host_config.map(|validate| {
                Box::new(move |row: &[u8]| validate(row)) as psinode_native::db::ValidateHostConfig
            }),
            host_config: flag(DatabaseCallbacks::HOST_CONFIG_FLAG),
            shutdown: flag(DatabaseCallbacks::SHUTDOWN_FLAG),
            marked_outlet: flag(DatabaseCallbacks::MARKED_OUTLET_FLAG),
            // An outgoing connection is the node thread's: this thread asks
            // for it and waits for the socket's number. (The handles in
            // the closure make a cycle with the handle's own callbacks;
            // `shutdown_sockets` breaks it.)
            socket_open: Some(Box::new({
                let shared = shared.clone();
                let sockets = node.sockets.clone();
                move |args, _add| {
                    // The node thread writes the socket's row, and would
                    // wait for a section of this thread for ever (as it is
                    // refused inside a section on the node thread).
                    if shared.in_section() {
                        return Err(psinode_native::Error::msg(
                            "socketOpen inside a section of the node-local databases",
                        ));
                    }
                    // The connection exists whatever becomes of this run.
                    shared
                        .commit_run()
                        .map_err(|e| psinode_native::Error::msg(e.to_string()))?;
                    let (answer, opened) = mpsc::channel();
                    let args = args.to_vec();
                    let posted = to_node.post(Box::new(move |node| {
                        let _ = answer.send(node.open_for(&args));
                    }));
                    if !posted {
                        return Err(psinode_native::Error::msg("Shutting down"));
                    }
                    match opened.recv() {
                        Ok(Ok((fd, serial))) => {
                            // The node thread keeps the context's close
                            // lock on the socket; it is let go from here.
                            sockets.hold_foreign(fd, serial);
                            Ok(Some(fd))
                        }
                        Ok(Err(e)) => Err(psinode_native::Error::msg(e)),
                        Err(_) => Err(psinode_native::Error::msg("Shutting down")),
                    }
                }
            })),
            ..DatabaseCallbacks::default()
        })));
        // The log socket: its row is the node thread's.
        let weak = node.this.clone();
        let log = make_log_socket(Box::new(move |record| {
            if let Some(node) = weak.upgrade() {
                let level = match record.severity {
                    0 => Level::Debug,
                    1 => Level::Info,
                    2 => Level::Notice,
                    3 => Level::Warning,
                    4 => Level::Error,
                    _ => Level::Critical,
                };
                let service = record
                    .service
                    .map(|s| format!("[{s}] "))
                    .unwrap_or_default();
                node.log(level, &format!("{service}{}", record.message));
            }
        }));
        node.sockets
            .set_in_place(psibase::SocketRow::LOG, &log)
            .map_err(|e| e.to_string())?;
        // Socket 0, the producers: what a service here sends to them (a
        // pushed transaction on its way to the producer, from the request
        // or from its run's continuation) is sent by the node thread,
        // which has the socket (its row is the node's).
        let producers: Rc<dyn psinode_native::socket::Socket> = Rc::new(ProducersElsewhere {
            base: psinode_native::socket::SocketBase::new(),
            shared: node.system.shared_database.clone(),
            to_node: to_node_for_producers,
        });
        node.sockets
            .set_in_place(psibase::SocketRow::PRODUCER_MULTICAST, &producers)
            .map_err(|e| e.to_string())?;
        Ok(node)
    }

    /// The environment and the host configuration (`main.cpp:1719-1747`):
    /// rows of `nativeSession`, which is empty in a new process.
    fn write_session_rows(&self, host_config: &HostConfigRow) -> psinode_native::Result<()> {
        use psinode_native::db::Database;
        let shared = &self.system.shared_database;
        let db = Database::new(shared.clone(), shared.empty_revision());
        let _session = db.start_write(self.writer.clone())?;
        db.checkout_subjective()?;
        for (name, value) in std::env::vars_os() {
            use std::os::unix::ffi::OsStrExt;
            let row = psibase::EnvRow {
                name: name.as_bytes().to_vec().into(),
                value: value.as_bytes().to_vec().into(),
            };
            db.kv_put(psibase::EnvRow::DB, &row.key(), &row)?;
        }
        db.kv_put(HostConfigRow::DB, &host_config.key(), host_config)?;
        let closing = psinode_native::socket::SocketAutoCloseSet::new();
        if !db.commit_subjective_sockets(&self.sockets, &closing)? {
            return Err(psinode_native::Error::msg("Failed to initialize database"));
        }
        Ok(())
    }

    /// On a thread's node: the flags of the rows written since the last
    /// call.
    pub(crate) fn take_thread_flags(&self) -> psinode_native::db::CallbackFlags {
        self.thread_flags.replace(0)
    }

    /// On the node thread: another thread published rows the node acts on
    /// (a job that thread posted). Nothing of the request that wrote them
    /// runs here: the node looks at its run queue, reads the host
    /// configuration or the shutdown request, tells the producer, as it
    /// does when a service wrote them on this thread.
    pub fn apply_thread_flags(&self, flags: psinode_native::db::CallbackFlags) {
        if flags & DatabaseCallbacks::RUN_QUEUE_FLAG != 0 {
            self.run_queue_notified.set(true);
        }
        if flags & DatabaseCallbacks::HOST_CONFIG_FLAG != 0 {
            self.host_config_changed.set(true);
        }
        if flags & DatabaseCallbacks::SHUTDOWN_FLAG != 0 {
            self.shutdown_changed.set(true);
        }
        if flags & DatabaseCallbacks::MARKED_OUTLET_FLAG != 0 {
            self.marked_outlet_changed.set(true);
        }
        if flags & DatabaseCallbacks::NEXT_TRANSACTION_FLAG != 0 {
            if let Some(next_transaction) = &self.config.next_transaction {
                next_transaction();
            }
        }
    }

    pub fn rc(&self) -> Rc<Node> {
        self.this.upgrade().expect("in use")
    }

    pub fn log(&self, level: Level, message: &str) {
        (self.logger)(level, message)
    }

    /// Queues work for this thread, to run when what is running has
    /// returned (C++ `session->post(...)` from a socket callback).
    pub fn post_local(&self, job: LocalJob) {
        self.posted.borrow_mut().push_back(job);
    }

    /// Runs what was posted from this thread.
    pub fn drain_local(&self) {
        let node = self.rc();
        loop {
            let job = self.posted.borrow_mut().pop_front();
            match job {
                Some(job) => job(&node),
                None => break,
            }
        }
    }

    /// The server has started: outgoing connections can run (those a
    /// service opened earlier, in `x-http::startSession`, start now).
    pub fn set_client(&self, client: crate::server::Client) {
        let pending = std::mem::take(&mut *self.pending_clients.borrow_mut());
        for start in pending {
            start(&client);
        }
        *self.client.borrow_mut() = Some(client);
    }

    /// The server has started: its threads' counters.
    pub fn set_threads_status(&self, status: Arc<crate::threads::ThreadsStatus>) {
        *self.threads_status.borrow_mut() = Some(status);
    }

    pub fn threads_status(&self) -> Option<Arc<crate::threads::ThreadsStatus>> {
        self.threads_status.borrow().clone()
    }

    /// The server has started: where the replies to its threads go.
    pub fn set_reply_ports(&self, ports: Vec<crate::server::NodePort>) {
        *self.reply_ports.borrow_mut() = Some(Rc::new(ports));
    }

    /// How a request that service thread `thread` gave to this thread is
    /// answered: through that thread's ring, to the connection `token`
    /// names. Dropped without a call, the connection is closed.
    pub(crate) fn thread_reply(
        &self,
        thread: usize,
        token: u64,
    ) -> crate::handle_request::ReplySender {
        struct Guard {
            ports: Option<Rc<Vec<crate::server::NodePort>>>,
            thread: usize,
            token: u64,
        }
        impl Guard {
            fn send(&mut self, outcome: Option<crate::handle_request::Outcome>) {
                let Some(ports) = self.ports.take() else {
                    return;
                };
                let Some(port) = ports.get(self.thread) else {
                    return;
                };
                // The ring holds as many replies as the thread may have
                // requests here (it counts them and takes a reply out
                // before it counts one less), so it has room.
                let pushed = port.to.push((self.token, outcome));
                debug_assert!(
                    pushed.is_ok(),
                    "the reply ring of a service thread was full"
                );
                port.thread.waker.wake();
            }
        }
        impl Drop for Guard {
            fn drop(&mut self) {
                self.send(None);
            }
        }
        let mut guard = Guard {
            ports: self.reply_ports.borrow().clone(),
            thread,
            token,
        };
        Box::new(move |outcome| guard.send(Some(outcome)))
    }

    /// Keeps `finish` until [`Node::finish_deferred`] is called with the
    /// number returned. Dropped unanswered when the node ends: the
    /// request's connection is closed.
    pub(crate) fn defer(&self, finish: Deferred) -> u64 {
        let id = self.next_deferred.get();
        self.next_deferred.set(id + 1);
        self.deferred.borrow_mut().insert(id, finish);
        id
    }
    /// The answer of deferred request `id` (posted to this thread by the
    /// thread that made it).
    pub fn finish_deferred(&self, id: u64, answer: std::result::Result<Vec<u8>, String>) {
        let finish = self.deferred.borrow_mut().remove(&id);
        if let Some(finish) = finish {
            finish(answer);
        }
    }

    pub(crate) fn spawn_client(&self, start: ClientStart) {
        match &*self.client.borrow() {
            Some(client) => start(client),
            None => self.pending_clients.borrow_mut().push(start),
        }
    }

    /// Rust only, for tests and the node's status: how many sockets the
    /// socket set has, how many WebSockets (peer connections included) and
    /// how many outgoing requests are open.
    pub fn socket_counts(&self) -> (usize, usize, usize) {
        (
            self.sockets.count(),
            self.websockets.borrow().len(),
            self.clients.borrow().len(),
        )
    }

    /// Asks [`Node::run`] to return.
    pub fn stop(&self) {
        self.stop.set(true);
    }

    /// The rows a service wrote for the node (the `hostConfig` and
    /// `shutdown` callbacks of the database, `main.cpp:1985-2060`).
    fn handle_changes(&self) {
        if self.marked_outlet_changed.replace(false) {
            self.apply_marked_outlet();
        }
        if self.host_config_changed.replace(false) {
            // The node binary owns the configuration file, the loggers and
            // the listeners (`on_host_config`). Here: the one setting this
            // crate applies itself.
            if let Ok(Some(row)) = self.system.shared_database.kv_get_subjective(
                &self.writer,
                HostConfigRow::DB,
                &psio::to_key(&psibase::host_config_key()),
            ) {
                if let Ok(row) = psio::from_pssz::<HostConfigRow>(&row) {
                    // `http_config->idle_timeout_us = http_timeout`: the
                    // document has microseconds, or null for no timeout
                    // (which the C++ keeps as -1 s).
                    if let Ok(config) = serde_json::from_str::<serde_json::Value>(&row.config) {
                        let timeout = &config["host"]["http_timeout"];
                        let usec = if timeout.is_null() {
                            Some(-1_000_000)
                        } else {
                            timeout.as_i64()
                        };
                        if let Some(usec) = usec {
                            self.config
                                .limits
                                .idle_timeout_us
                                .store(usec, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    if let Some(on_host_config) = &self.config.on_host_config {
                        on_host_config(self, &row);
                    }
                }
            }
        }
        if self.shutdown_changed.replace(false) {
            let row = self
                .system
                .shared_database
                .kv_get_subjective(
                    &self.writer,
                    PendingShutdownRow::DB,
                    &psio::to_key(&psibase::pending_shutdown_key()),
                )
                .ok()
                .flatten();
            let Some(row) = row else {
                return;
            };
            let Ok(row) = psio::from_pssz::<PendingShutdownRow>(&row) else {
                return;
            };
            match serde_json::from_str::<serde_json::Value>(&row.args) {
                Ok(args) if args.is_object() => {
                    let flag =
                        |name: &str| args.get(name).and_then(|v| v.as_bool()).unwrap_or(false);
                    let args = ShutdownArgs {
                        restart: args.get("restart").is_some_and(|v| !v.is_null()),
                        force: flag("force"),
                        soft: flag("soft"),
                    };
                    self.config.status.borrow_mut().shutdown = true;
                    self.config
                        .limits
                        .shutdown
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    self.log(Level::Info, "Shutdown requested");
                    if let Some(on_shutdown) = &self.config.on_shutdown {
                        on_shutdown(self, &args);
                    }
                    *self.shutdown.borrow_mut() = Some(args);
                }
                _ => self.log(
                    Level::Error,
                    "Ignoring shutdown request with invalid arguments",
                ),
            }
        }
    }

    /// Starts the run queue's workers. From then on the action of a
    /// posted `speculative` or `verify` run executes on one of them and
    /// only its continuation here. An error: they could not start, and the
    /// caller does not serve.
    pub fn start_run_pool(&self, config: crate::run_pool::RunPoolConfig) -> Result<(), String> {
        let pool = crate::run_pool::RunPool::start(config)?;
        *self.run_pool.borrow_mut() = Some(Rc::new(pool));
        // Rows that waited for it.
        self.run_queue_notified.set(true);
        Ok(())
    }

    /// The run queue's workers: how many, how many rows are with them, how
    /// many rows they gave back, and each worker's counters. `null`
    /// without workers.
    pub fn run_pool_json(&self) -> String {
        self.run_pool
            .borrow()
            .as_ref()
            .map_or("null".to_string(), |pool| pool.json())
    }

    /// Rust only, for tests: (workers, rows with a worker).
    pub fn run_pool_counts(&self) -> Option<(usize, usize)> {
        self.run_pool
            .borrow()
            .as_ref()
            .map(|pool| (pool.threads(), pool.in_flight()))
    }

    /// A worker has ended a row (posted to this thread by the worker): its
    /// action and its continuation ran there. Here the row is no longer
    /// marked running and the worker is free. A worker that could not even
    /// make the run's context says so; the row stays in the queue and is
    /// given to a worker again when the queue comes round.
    pub(crate) fn run_done(&self, done: crate::run_pool::RunDone) {
        let pool = self.run_pool.borrow().clone();
        let Some(pool) = pool else {
            // The pool has stopped: the row stays in the queue.
            return;
        };
        pool.returned(&done, self.system.shared_database.head_version());
        self.run_queue.release(done.id);
        // The rows the node acts on that the continuation wrote.
        self.apply_thread_flags(done.flags);
        match done.result {
            // A worker is free and the row is no longer running: look
            // again.
            Ok(()) => self.run_queue_notified.set(true),
            Err(e) => {
                // (As when the node thread cannot make the context of a
                // run: logged, and the row stays.) The queue is looked at
                // again in a second: at once would spin while the store
                // refuses, and never would leave this row, and the rows
                // that were held while no worker was free, waiting for a
                // notification that has nothing to do with them.
                self.log(
                    Level::Warning,
                    &format!("run queue: run {} on a worker: {e}", done.id),
                );
                self.run_retry
                    .set(Some(std::time::Instant::now() + Duration::from_secs(1)));
            }
        }
    }

    /// One turn of the run queue: the timer or a row that is this thread's
    /// runs here; a row for a worker is given to one (or left in the queue
    /// while none is free).
    fn run_queue_turn(&self) -> psinode_native::Result<Polled> {
        let pool = self.run_pool.borrow().clone();
        let Some(pool) = pool else {
            let polled = self.run_queue.run_one(&self.system, &self.writer);
            if matches!(polled, Ok(Polled::Ran)) {
                self.work.count(Work::Runs);
            }
            return polled;
        };
        let taken = self.run_queue.take(&self.system, &self.writer, &|row| {
            runs_on_a_worker(row) && !pool.has_idle()
        })?;
        match taken {
            Taken::Run(row) if runs_on_a_worker(&row) => {
                let usage = psinode_native::run_queue::origin(&self.system, &row);
                let id = row.id;
                if !pool.dispatch(
                    row,
                    usage,
                    self.run_queue.proof_timeout(),
                    self.system.shared_database.head_version(),
                ) {
                    // The pool has stopped (the node is ending): the row
                    // stays in the queue for the next start.
                    self.run_queue.release(id);
                    return Ok(Polled::Idle {
                        timer_at_micros: None,
                    });
                }
                Ok(Polled::Ran)
            }
            other => {
                if matches!(other, Taken::Run(_) | Taken::Timer(_)) {
                    self.work.count(Work::Runs);
                }
                self.run_queue.run_taken(&self.system, &self.writer, other)
            }
        }
    }

    /// Whether the look at the run queue that follows a worker's failure
    /// to start a run is due (it is then no longer pending).
    fn run_retry_due(&self) -> bool {
        match self.run_retry.get() {
            Some(at) if at <= std::time::Instant::now() => {
                self.run_retry.set(None);
                true
            }
            _ => false,
        }
    }

    /// One turn of the run queue. The wait before the next look, if
    /// nothing is ready now.
    fn poll_run_queue(&self) -> Option<Duration> {
        // A run can post a run; look again until the queue says idle.
        match self.run_queue_turn() {
            Ok(Polled::Ran) => {
                self.run_queue_notified.set(true);
                Some(Duration::ZERO)
            }
            Ok(Polled::Idle { timer_at_micros }) => {
                self.run_queue_notified.set(false);
                timer_at_micros.map(|at| {
                    let now = (monotonic_nanos() / 1000) as i64;
                    Duration::from_micros((at - now).max(0) as u64 + 1)
                })
            }
            Err(e) => {
                self.log(Level::Warning, &format!("run queue: {e}"));
                self.run_queue_notified.set(false);
                None
            }
        }
    }

    /// Run once per node turn. Only a new publication wakes the deployment
    /// subscribers. For health, report changes in the number of WebSockets.
    fn tell_websockets(&self) {
        let mut feed = self.deployment_feed.borrow_mut();
        feed.published(self);
        let open = self.websockets.borrow().len() + feed.len();
        if self.websockets_told.replace(open) != open {
            psinode_native::health::counters::node().set_websockets(open);
        }
    }

    /// The execution thread's loop: jobs from the I/O side, what sockets
    /// posted, posted runs and the timer. Returns when [`Node::stop`] was
    /// called or every executor handle is gone.
    pub fn run(&self, queue: JobQueue) {
        self.run_on(&queue);
    }

    /// [`Node::run`] for a caller that goes on using the queue afterwards
    /// ([`Node::finish`]).
    pub fn run_on(&self, queue: &JobQueue) {
        let node = self.rc();
        let mut timer_wait: Option<Duration> = Some(Duration::ZERO);
        while !self.stop.get() {
            if !self.thread {
                self.tell_websockets();
            }
            self.drain_local();
            self.handle_changes();
            if self.run_retry_due() {
                self.run_queue_notified.set(true);
            }
            if self.run_queue_notified.get() || timer_wait == Some(Duration::ZERO) {
                timer_wait = self.poll_run_queue();
                self.drain_local();
                self.handle_changes();
            }
            // Other work goes between two posted runs: everything that is
            // waiting (up to a bound, so that the run queue is looked at
            // again under a flood of jobs).
            if self.run_queue_notified.get() {
                for _ in 0..JOBS_BETWEEN_RUNS {
                    match queue.rx.try_recv() {
                        Ok(job) => {
                            job(&node);
                            self.drain_local();
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => return self.drain_local(),
                    }
                    if self.stop.get() {
                        break;
                    }
                }
            } else {
                // Without a timer, wake now and then anyway: a job that
                // does not come is not a reason to miss a stop.
                let wait = timer_wait.unwrap_or(Duration::from_millis(200));
                let started = std::time::Instant::now();
                match queue.rx.recv_timeout(wait.min(Duration::from_millis(200))) {
                    Ok(job) => {
                        timer_wait = timer_wait.map(|w| w.saturating_sub(started.elapsed()));
                        job(&node);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        timer_wait = timer_wait.map(|w| w.saturating_sub(started.elapsed()));
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        }
        self.drain_local();
    }

    /// After [`Node::run_on`] has returned because the node is stopping:
    /// requests that are being answered get the jobs they still need (a
    /// reply, a close), until none comes for a moment and `open` says that
    /// every connection has ended, or `limit` has passed.
    pub fn finish(&self, queue: &JobQueue, limit: Duration, open: &dyn Fn() -> u64) {
        let node = self.rc();
        let deadline = std::time::Instant::now() + limit;
        loop {
            self.turn();
            let now = std::time::Instant::now();
            let wait = Duration::from_millis(100).min(deadline.saturating_duration_since(now));
            match queue.rx.recv_timeout(wait) {
                Ok(job) => job(&node),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if open() == 0 || std::time::Instant::now() >= deadline {
                        break;
                    }
                }
            }
        }
        self.drain_local();
    }

    /// This node's sockets become sockets of the node's threads
    /// (`psinode_native::socket::SocketRouter`): a service of another
    /// thread that names one has the operation posted to `executor`, this
    /// thread's queue ([`Node::foreign`]), and a service here that names
    /// one of another thread has it posted there. For the node thread's
    /// `Node` (the block of the low socket numbers); a thread's node is
    /// made with the router ([`Node::new_thread`]).
    pub fn attach_router(
        &self,
        router: &Arc<psinode_native::socket::SocketRouter>,
        executor: Arc<dyn Executor>,
    ) -> Result<(), String> {
        self.sockets.attach_router(router.clone());
        router
            .register(
                self.sockets.thread_number(),
                Box::new(move |op| executor.post(Box::new(move |node| node.foreign(op)))),
            )
            .map_err(|e| e.to_string())
    }

    /// `socketOpen` of a service that runs on another thread, done here,
    /// where the outgoing connections live ([`crate::send_request`]): the
    /// socket's number and serial, or why it could not be opened. The
    /// context that asked has a close lock on the socket, as a context of
    /// this thread would have (`Sockets::add` with an owner); it is kept
    /// here until that context lets go, which arrives as a message
    /// ([`Node::foreign`], `Foreign::Flags`).
    pub fn open_for(&self, args: &[u8]) -> Result<(i32, u32), String> {
        let node = self.rc();
        let owner = psinode_native::socket::SocketAutoCloseSet::new();
        let mut fd = -1;
        let opened = crate::send_request::send_request(&node, args, &mut |socket| {
            self.sockets.add(&self.writer, socket, Some(&owner), None)?;
            fd = socket.base().id.get();
            Ok(())
        });
        let release = |owner: psinode_native::socket::SocketAutoCloseSet, why: &str| {
            owner.close(&self.writer, &self.sockets, Some(why));
        };
        if let Err(e) = opened {
            let why = e.to_string();
            release(owner, &why);
            return Err(why);
        }
        let Some(serial) = self.sockets.serial_of(fd) else {
            release(owner, "socketOpen failed to add a socket");
            return Err("socketOpen failed to add a socket".into());
        };
        self.parked.borrow_mut().insert(fd, owner);
        Ok((fd, serial))
    }

    /// An operation on a socket of this node's set by a service that ran
    /// on another thread (`psinode_native::socket::SocketRouter`): done as
    /// if the service had run here. A socket that has gone since the
    /// operation was made (its number is free, or another socket's) gets
    /// nothing: the service saw the socket, and it closed afterwards.
    pub fn foreign(&self, op: psinode_native::socket::Foreign) {
        use psinode_native::socket::Foreign;
        if self.sockets.serial_of(op.fd()) != Some(op.serial()) {
            self.foreign_stale.set(self.foreign_stale.get() + 1);
            return;
        }
        self.foreign_done.set(self.foreign_done.get() + 1);
        match op {
            Foreign::Send {
                fd,
                data,
                flags,
                head,
                ..
            } => {
                let head_of = move || head;
                match self
                    .sockets
                    .send(&self.writer, fd, &data, flags, Some(&head_of))
                {
                    Ok(0) => {}
                    Ok(errno) => self.log(
                        Level::Debug,
                        &format!("socket {fd}: a send from another thread: errno {errno}"),
                    ),
                    Err(e) => self.log(
                        Level::Debug,
                        &format!("socket {fd}: a send from another thread: {e}"),
                    ),
                }
            }
            Foreign::Flags {
                fd,
                mask,
                value,
                message,
                ..
            } => {
                // As the context that made the change did it: under its
                // lock, which is then released (with why it ended, if it
                // failed): a socket that is to close closes now. The lock
                // is the one this thread kept for the context if the
                // context opened the socket here.
                use psinode_native::socket::socket_flags::LOCK_CLOSE;
                let owner = self.parked.borrow_mut().remove(&fd).unwrap_or_default();
                let errno =
                    self.sockets
                        .set_flags(fd, mask | LOCK_CLOSE, value | LOCK_CLOSE, &owner, None);
                owner.close(&self.writer, &self.sockets, message.as_deref());
                if errno != 0 {
                    self.log(
                        Level::Debug,
                        &format!("socket {fd}: flags from another thread: errno {errno}"),
                    );
                }
            }
        }
    }

    /// What [`Node::run`] does between two jobs, for a caller that has a
    /// loop of its own on the execution thread (the node binary, whose loop
    /// also applies blocks): what sockets posted, the rows services wrote
    /// for the node, and at most one posted run. Call it after every job
    /// and after every block. Returns when it wants to be called again if
    /// nothing else happens first: now (a posted run is ready, and other
    /// work may go before it), at a time (the run queue's timer), or never.
    pub fn turn(&self) -> Option<std::time::Instant> {
        if !self.thread {
            self.tell_websockets();
        }
        self.drain_local();
        self.handle_changes();
        let now = std::time::Instant::now();
        if self.run_retry_due() {
            self.run_queue_notified.set(true);
        }
        if self.run_queue_notified.get() || self.next_timer.get().is_some_and(|at| at <= now) {
            let wait = self.poll_run_queue();
            self.next_timer
                .set(wait.map(|w| std::time::Instant::now() + w));
            self.drain_local();
            self.handle_changes();
        }
        if self.run_queue_notified.get() {
            Some(std::time::Instant::now())
        } else {
            match (self.next_timer.get(), self.run_retry.get()) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }
    }

    /// Everything a single job leaves behind, run to the end: what sockets
    /// posted, and posted runs until the queue is idle. For callers
    /// without [`Node::run`] (tests, tools).
    ///
    /// With workers (after the server has started) "idle" means that
    /// every row is run or with a worker: this does not wait for the
    /// workers, whose results are jobs of the caller's own queue and are
    /// run when the caller runs its jobs. A caller that needs the results
    /// before it goes on runs its jobs until [`Node::run_pool_counts`]
    /// says that no row is in flight.
    pub fn settle(&self) {
        for _ in 0..10_000 {
            self.drain_local();
            self.handle_changes();
            if !self.run_queue_notified.get() {
                break;
            }
            self.poll_run_queue();
        }
        self.drain_local();
    }

    /// The node is stopping: every request of this thread that is still
    /// held is answered `wait_ended`
    /// (`packages/system/Transact/PUSH-LEVELS.md`).
    pub fn end_waits(&self) {
        self.sockets.end_waits();
    }

    /// C++ `Sockets::shutdown` and the end of the session rows.
    pub fn shutdown_sockets(&self) {
        // The run queue's workers first: a run in progress is cut off and
        // its result dropped (its row stays in the queue).
        let pool = self.run_pool.borrow_mut().take();
        if let Some(pool) = pool {
            pool.stop();
        }
        self.deployment_feed.borrow_mut().close();
        self.websockets.borrow_mut().clear();
        self.clients.borrow_mut().clear();
        self.pending_clients.borrow_mut().clear();
        self.last_socket.borrow_mut().take();
        // (The locks kept for contexts of other threads go with the
        // sockets.)
        for (_, owner) in self.parked.borrow_mut().drain() {
            owner.sockets.borrow_mut().clear();
        }
        self.sockets.shutdown();
        self.system.shared_database.set_callbacks(None);
    }
}

/// The thread that executes blocks, in a node whose HTTP side (the
/// [`Node`]) runs on other threads (gofractally/psibase#2277: the thread
/// that applies and produces blocks executes nothing for a request or its
/// reply). `system` is the context blocks execute in. This gives it:
///
/// * a socket set of its own that holds the reserved sockets only; a
///   service that runs in block execution and names any other socket
///   (r-transact answering `wait_for` from its callbacks) has the operation
///   sent to the thread that has the socket (`router`; [`Node::foreign`]
///   there);
/// * the database callbacks of its handle: a row the HTTP side acts on that
///   is written in block execution (the run queue, the host configuration,
///   a shutdown request) becomes a job of flag bits for the node's thread
///   (`executor`); `next_transaction` is the caller's own;
/// * the watchdog manager, if it has none;
/// * the log socket (its row is the node's).
///
/// Call it before the [`Node`] is made (both socket sets look for a socket
/// table that starts empty), on the thread that executes blocks.
pub fn attach_block_thread(
    system: &Rc<SystemContext>,
    router: &Arc<psinode_native::socket::SocketRouter>,
    executor: Arc<dyn Executor>,
    next_transaction: Option<Box<dyn Fn()>>,
    validate_host_config: Option<psinode_native::db::SharedValidateHostConfig>,
    log: Box<dyn Fn(Level, &str)>,
) -> Result<(), String> {
    use psinode_native::socket::Foreign;
    mark_block_thread();
    let shared = &system.shared_database;
    let sockets = Sockets::new(shared.clone()).map_err(|e| e.to_string())?;
    sockets.attach_router(router.clone());
    sockets.set_reserved_only();
    sockets.observe_foreign(Some(Rc::new(|op: &Foreign| {
        let work = block_thread_work();
        BlockThreadWork::bump(
            match op {
                Foreign::Send { .. } => &work.forwarded_sends,
                Foreign::Flags { .. } => &work.forwarded_flags,
            },
            1,
        );
    })));
    *system.sockets.borrow_mut() = Some(sockets.clone());
    if system.watchdog_manager.borrow().is_none() {
        *system.watchdog_manager.borrow_mut() = Some(Arc::new(WatchdogManager::new()));
    }
    let flag = |bit: psinode_native::db::CallbackFlags| {
        let executor = executor.clone();
        Some(Box::new(move || {
            BlockThreadWork::bump(&block_thread_work().flag_posts, 1);
            let _ = executor.post(Box::new(move |node| node.apply_thread_flags(bit)));
        }) as Box<dyn Fn()>)
    };
    shared.set_callbacks(Some(Rc::new(DatabaseCallbacks {
        next_transaction,
        run_queue: flag(DatabaseCallbacks::RUN_QUEUE_FLAG),
        validate_host_config: validate_host_config.map(|validate| {
            Box::new(move |row: &[u8]| validate(row)) as psinode_native::db::ValidateHostConfig
        }),
        host_config: flag(DatabaseCallbacks::HOST_CONFIG_FLAG),
        shutdown: flag(DatabaseCallbacks::SHUTDOWN_FLAG),
        marked_outlet: flag(DatabaseCallbacks::MARKED_OUTLET_FLAG),
        socket_open: Some(Box::new(|_, _| {
            Err(psinode_native::Error::msg(
                "socketOpen: not available in block execution",
            ))
        })),
        ..DatabaseCallbacks::default()
    })));
    let log_socket = make_log_socket(Box::new(move |record| {
        let level = match record.severity {
            0 => Level::Debug,
            1 => Level::Info,
            2 => Level::Notice,
            3 => Level::Warning,
            4 => Level::Error,
            _ => Level::Critical,
        };
        let service = record
            .service
            .map(|s| format!("[{s}] "))
            .unwrap_or_default();
        log(level, &format!("{service}{}", record.message));
    }));
    sockets
        .set_in_place(psibase::SocketRow::LOG, &log_socket)
        .map_err(|e| e.to_string())?;
    Ok(())
}
