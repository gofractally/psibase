//! The HTTP server in the node (`psinode-http`, the port of
//! `libraries/psibase_http` and `programs/psinode/init.cpp`), as the part
//! of the run loop it is.
//!
//! **The thread that applies and produces blocks executes nothing for an
//! HTTP request or its reply** (gofractally/psibase#2277). A request is
//! served by the thread that owns its connection or by a query worker
//! (`psinode_http::threads`), with its socket in that thread's set, also
//! when the service keeps it and answers later; a posted run and its
//! continuation by a worker of the run queue. What needs one owner lives on
//! a thread of its own, [`hub_main`] (`psinode-rs-http`), which has a
//! database handle and an engine write session of its own and runs
//! `Node::run`:
//!
//! * the run queue's cursor and its set of running rows (it gives the rows
//!   to the workers), `rpc` rows and the timer;
//! * WebSockets, the peers' among them: a peer's frames must not wait
//!   behind a request or a run, so that thread executes neither;
//! * the outgoing requests of services (`socketOpen`) and their replies;
//! * the native endpoints, whose state (the status, the keys, the health
//!   recorder) is the node's own.
//!
//! What crosses between it and the loop of [`crate::run`] is plain data:
//!
//! | from the HTTP thread to the loop ([`HubEvent`]) | |
//! |---|---|
//! | a peer connection x-peers made, and each message read from it | the peer manager is the loop's |
//! | r-transact has transactions; a key was added; a service asked for a shutdown | flags |
//! | a message for the producers (socket 0) | the producer's outbox |
//! | `push_boot` | the chain's own operation; the HTTP thread waits for the answer |
//!
//! | from the loop to the HTTP thread (jobs) | |
//! | writes to and closes of a peer connection, the request for its next message | |
//! | "a run row was written in block execution" (flag bits) | |
//!
//! `socketSend` / `socketSetFlags` of a service that ran in block execution
//! on a socket of a request (r-transact's callbacks answering `wait_for`)
//! go from the loop straight to the thread that has the socket
//! (`psinode_native::socket::SocketRouter`,
//! `psinode_http::node::attach_block_thread`).
//!
//! What this gives a syncing node besides HTTP: a socket set and the
//! watchdog manager in the `SystemContext` the fork database executes
//! blocks with, so `setMaxCpuTime` limits a run; and the node-local
//! services (`x-http`, `x-admin`, ...) are installed in a new database
//! from `<prefix>/share/psibase/packages`, as the C++ node installs them
//! (`initialize_database`).
//!
//! The Rust node's own status report is three targets,
//! `/native/admin/rs/status` (the C++ node's twin serves it too),
//! `/native/admin/rs/state-checksum` and `/native/admin/rs/sockets` (it
//! serves neither). They are `HttpConfig::extra_get`: looked at after
//! every C++ target, and under `/native/`, which no service route can
//! take.

use crate::settings::Settings;
use psinode_http::handle_request::HttpConfig;
use psinode_http::node::{Executor, JobQueue, Level, Node as HttpNode, NodeExecutor};
use psinode_http::server::ListenSpec;
use psinode_native::db::WriterPtr;
use psinode_native::fork_db::build_state_checksum;
use psinode_native::socket::{CloseCode, ConnectionBase, ReadHandler, WriteHandler};
use psinode_native::system_context::SystemContext;
use psinode_options::options::Options;
use psinode_options::startup::Startup;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// The Rust node's status targets.
pub const STATUS_TARGET: &str = "/native/admin/rs/status";
pub const STATE_CHECKSUM_TARGET: &str = "/native/admin/rs/state-checksum";
/// State deltas for a node that joins (`delta_sync.rs`), by block number
/// on this node's chain: `<N>` is the canonical bytes of the delta of
/// block N; `<N>/next-header` the header of block N + 1, which names it
/// (PSSZ, without `authCode`); `<N>/block` block N itself as the block log
/// has it (PSSZ `Block`: for measuring a delta against its block). 404 for
/// a block this node has no delta or no next block of.
pub const STATE_DELTA_TARGET: &str = "/native/admin/rs/state-delta/";
/// `GET`: the delta set of the node's last finished checkpoint
/// (doc/consensus/state-deltas.md, section 12), from the merge thread's
/// state file: `{"checkpoint": N, "id": "<set id>", "fanOut": F,
/// "lowestLevel": L, "rate": R, "deltas": [{"first", "last", "kind":
/// "base" or the level, "id", "size", "reserved"}], "decided": [{"first",
/// "last", "kind", "place", "bytes"}]}`; `{"checkpoint": null}` before the
/// first.
pub const STATE_DELTA_SET_TARGET: &str = "/native/admin/rs/state-delta-set";
/// The newest attested delta set, as the state at the head has it
/// (doc/consensus/delta-set-attestation.md, C8).
pub const DELTA_SET_ATTESTED_TARGET: &str = "/native/admin/rs/delta-set-attested";
/// `GET /native/admin/rs/delta-set-proof/newest`: the PSSZ of a
/// `psibase::DeltaSetProof` for the newest revealing block this node
/// holds a proof of finality of (`crate::delta_proof`), for a node that
/// joins by the attested set. 404: the node has none.
pub const DELTA_SET_PROOF_TARGET: &str = "/native/admin/rs/delta-set-proof/";
/// How many sockets the node has (the socket set, WebSockets, outgoing
/// requests): what a test looks at to see that nothing leaks.
pub const SOCKETS_TARGET: &str = "/native/admin/rs/sockets";
/// What the node thread did for the requests it executed (plan T32): how
/// many requests, how often they opened a section of the node-local
/// databases, took its write lock, published, wrote a native row directly,
/// and how often the thread took a newer published head or newer
/// node-local databases. Two readings around a load give the numbers per
/// request.
pub const THREADS_TARGET: &str = "/native/admin/rs/threads";
/// Rust only: the health sampler about itself (records, subscribers, the
/// time its thread has worked).
pub const HEALTH_TARGET: &str = "/native/admin/rs/health";
/// Rust only: the sections of the node-local databases, by thread
/// (`psinode_native::section_stats`): who opens them and what they write,
/// how deep they nest, how long a thread is the writer of the node-local
/// root and how long it waits to become it.
pub const SECTIONS_TARGET: &str = "/native/admin/rs/sections";

/// What the HTTP thread tells the loop. Plain data.
pub enum HubEvent {
    /// C++ `socketP2P`: x-peers made a WebSocket a peer connection.
    P2pAdd {
        pid: u64,
        socket: i32,
        endpoint: String,
        usage: Option<psinode_native::usage_meter::UsageHandle>,
    },
    /// The read the peer manager asked for ended: a message, or `None` for
    /// the end of the connection.
    P2pRead { pid: u64, message: Option<Vec<u8>> },
    /// A service wrote the `nextTransaction` notification row.
    TransactionsAvailable,
    /// A key was added through the native endpoint.
    KeyUpdate,
    /// A service asked the node to stop.
    ShutdownRequested,
    /// A service sent to the producers (socket 0).
    ProducerMessage(Vec<u8>),
    /// `POST /native/admin/push_boot`: the chain boots on the loop's
    /// thread; the HTTP thread waits for the answer.
    PushBoot {
        transactions: Vec<psibase::SignedTransaction>,
        reply: std::sync::mpsc::Sender<Result<psibase::TransactionTrace, String>>,
    },
    /// The HTTP thread panicked: the node stops with this text.
    Panicked(String),
}

thread_local! {
    /// On the HTTP thread: the peer connections the loop's peer manager
    /// holds a [`RemoteConnection`] of, by the number they were announced
    /// with.
    static P2P: RefCell<HashMap<u64, Rc<dyn ConnectionBase>>> = RefCell::new(HashMap::new());
}

/// The loop's handle of a peer connection that lives on the HTTP thread
/// (a `psinode_http` WebSocket): every operation is a job for that thread.
pub struct RemoteConnection {
    pid: u64,
    socket: i32,
    endpoint: String,
    usage: Option<psinode_native::usage_meter::UsageHandle>,
    executor: Arc<NodeExecutor>,
    events: mpsc::UnboundedSender<HubEvent>,
    /// The peer manager's callback for the read in progress.
    read: RefCell<Option<ReadHandler>>,
}

impl ConnectionBase for RemoteConnection {
    fn async_write(&self, data: Vec<u8>, callback: Option<WriteHandler>) {
        let pid = self.pid;
        // (A job that is dropped drops the callback: nothing was written
        // and the node is stopping.)
        self.executor.post(Box::new(move |_| {
            let connection = P2P.with(|p2p| p2p.borrow().get(&pid).cloned());
            match connection {
                Some(connection) => connection.async_write(data, callback),
                None => {
                    if let Some(callback) = callback {
                        callback(false);
                    }
                }
            }
        }));
    }
    fn async_read(&self, callback: ReadHandler) {
        *self.read.borrow_mut() = Some(callback);
        let pid = self.pid;
        let events = self.events.clone();
        let failed = self.events.clone();
        let posted = self.executor.post(Box::new(move |_| {
            let connection = P2P.with(|p2p| p2p.borrow().get(&pid).cloned());
            match connection {
                Some(connection) => connection.async_read(Box::new(move |message| {
                    if message.is_none() {
                        P2P.with(|p2p| p2p.borrow_mut().remove(&pid));
                    }
                    let _ = events.send(HubEvent::P2pRead { pid, message });
                })),
                None => {
                    let _ = events.send(HubEvent::P2pRead { pid, message: None });
                }
            }
        }));
        if !posted {
            let _ = failed.send(HubEvent::P2pRead { pid, message: None });
        }
    }
    fn close(&self, code: CloseCode) {
        let pid = self.pid;
        self.executor.post(Box::new(move |_| {
            let connection = P2P.with(|p2p| p2p.borrow_mut().remove(&pid));
            if let Some(connection) = connection {
                connection.close(code);
            }
        }));
    }
    fn endpoint(&self) -> String {
        self.endpoint.clone()
    }
    fn socket(&self) -> i32 {
        self.socket
    }
    fn usage_record(&self) -> Option<psinode_native::usage_meter::UsageHandle> {
        self.usage.clone()
    }
}

/// Socket 0 on the HTTP thread: what a service there sends to the
/// producers goes to the loop, which owns the producer's outbox.
struct ProducerForwardSocket {
    base: psinode_native::socket::SocketBase,
    events: mpsc::UnboundedSender<HubEvent>,
}

impl psinode_native::socket::Socket for ProducerForwardSocket {
    fn base(&self) -> &psinode_native::socket::SocketBase {
        &self.base
    }
    fn send(
        self: Rc<Self>,
        _writer: &psinode_native::db::Writer,
        data: &[u8],
        _flags: u32,
    ) -> psinode_native::Result<()> {
        let _ = self.events.send(HubEvent::ProducerMessage(data.to_vec()));
        Ok(())
    }
    fn info(&self) -> psibase::SocketInfo {
        psibase::SocketInfo::ProducerMulticastSocketInfo(psibase::ProducerMulticastSocketInfo {})
    }
}

/// What the HTTP thread is started with. All of it can cross threads.
struct HubArgs {
    database: psinode_native::db::SharedDatabaseRef,
    artifacts: Option<std::path::PathBuf>,
    usage: Option<Arc<psinode_native::usage_meter::UsageMeter>>,
    ui_events: Option<Arc<psinode_native::ui_events::UiEventHub>>,
    watchdog: Option<Arc<psinode_native::watchdog::WatchdogManager>>,
    packages: std::path::PathBuf,
    database_template: String,
    database_dir: std::path::PathBuf,
    http_timeout: i64,
    health_span: u32,
    health_recorder: bool,
    host_config: psibase::HostConfigRow,
    listen: Vec<ListenSpec>,
    tls: Option<Arc<dyn psinode_http::server::TlsAcceptor>>,
    /// `tls-trustfile` and, when there is one, the connecting side of TLS
    /// made from them at the start.
    tls_trustfiles: Vec<std::path::PathBuf>,
    tls_connector: Option<Arc<psinode_http::tls::Connector>>,
    threads: psinode_http::threads::ThreadsConfig,
    chain_thread: u64,
    prover: Arc<psinode_prover::CompoundProver>,
    config_path: std::path::PathBuf,
    follower_only: bool,
    status: Arc<Mutex<String>>,
    thread_status: Arc<Mutex<Option<Arc<psinode_http::threads::ThreadsStatus>>>>,
    stop_limit: std::time::Duration,
    /// The node's side of a host configuration change and of a shutdown
    /// request (made with the options and the startup, which do not cross).
    admin: Arc<crate::admin_config::AdminConfig>,
}

/// What the HTTP thread answers when the listeners are open.
struct Started {
    status: Arc<psinode_http::threads::ThreadsStatus>,
    bound: Vec<String>,
    run_workers: Option<usize>,
}

/// The loop's side of the HTTP server of a running node.
pub struct Http {
    /// The way onto the HTTP thread.
    executor: Arc<NodeExecutor>,
    events: mpsc::UnboundedReceiver<HubEvent>,
    events_tx: mpsc::UnboundedSender<HubEvent>,
    /// The status report as the loop last wrote it, for the status target.
    /// (A mutex two threads take: the loop to replace the text after an
    /// event, the HTTP thread to copy it for a request. Held for one
    /// assignment or one copy of a few hundred bytes.)
    status: Arc<Mutex<String>>,
    /// How requests are spread over threads (plan T32).
    threads: psinode_http::threads::ThreadsConfig,
    /// Every thread's counters, once the server has started.
    thread_status: Arc<Mutex<Option<Arc<psinode_http::threads::ThreadsStatus>>>>,
    /// What the peer connections of the services tell the peer manager
    /// (`crate::peer_manager`).
    pub p2p_events: crate::peer_manager::Events,
    /// The peer connections by the number the HTTP thread gave them.
    remote: HashMap<u64, Rc<RemoteConnection>>,
    start: Option<std::sync::mpsc::Sender<()>>,
    started: std::sync::mpsc::Receiver<Result<Started, String>>,
    done: Option<tokio::sync::oneshot::Receiver<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    shutdown_requested: bool,
    record_wait: bool,
    stop_limit: std::time::Duration,
}

/// The severity of "Handled HTTP request" (C++ `reply_level`,
/// `http_session_base.cpp`; gofractally/psibase#2401): a request that was
/// answered is counted, not told; one that the node failed (5xx) is told.
fn request_level(status: u16) -> psinode_config::log::Level {
    if status >= 500 {
        psinode_config::log::Level::Info
    } else {
        psinode_config::log::Level::Debug
    }
}

/// C++ `"Handled HTTP request"` with the request's and the reply's
/// attributes (`http_session_base.cpp`).
fn request_record(request: &psinode_http::RequestLog<'_>) -> psinode_config::log::Record {
    use psinode_config::log::{Record, Value};
    let mut record = Record::new(request_level(request.status), "Handled HTTP request");
    record.set("Channel", "http");
    record.set("RemoteEndpoint", request.endpoint);
    record.set("RequestMethod", request.method);
    record.set("RequestTarget", request.target);
    record.set("RequestHost", request.host);
    record.set("ResponseStatus", Value::Unsigned(u32::from(request.status)));
    if let Some(bytes) = request.bytes {
        record.set("ResponseBytes", Value::U64(bytes));
    }
    if let Some(micros) = request.micros {
        record.set("ResponseTime", Value::Micros(micros as i64));
    }
    record
}

fn log_request(request: &psinode_http::RequestLog<'_>) {
    crate::logging::emit(&request_record(request));
}

fn log(level: Level, message: &str) {
    use psinode_config::log::Level as L;
    let severity = match level {
        Level::Debug => L::Debug,
        Level::Info => L::Info,
        Level::Notice => L::Notice,
        Level::Warning => L::Warning,
        Level::Error => L::Error,
        Level::Critical => L::Critical,
    };
    crate::logging::emit_record(severity, crate::logging::GENERIC, message);
}

/// The native endpoints and status targets of this node, made on the HTTP
/// thread (the closures are that thread's).
fn hub_config(
    args: &HubArgs,
    system: &Rc<SystemContext>,
    events: &mpsc::UnboundedSender<HubEvent>,
) -> HttpConfig {
    let mut http = HttpConfig::new(args.http_timeout, system.shared_database.is_slow())
        .with_native_defaults_for(args.chain_thread);
    http.tls_trustfiles = args.tls_trustfiles.clone();
    if let Some(connector) = &args.tls_connector {
        let _ = http.tls_connector.set(Ok(connector.clone()));
    }
    // T23: push_boot and the key endpoints of a node that produces.
    crate::producer::install_native_endpoints(
        &mut http,
        &crate::producer::HubHooks {
            prover: args.prover.clone(),
            config_path: args.config_path.clone(),
            follower_only: args.follower_only,
            events: events.clone(),
            vault: system.vault.borrow().clone(),
        },
    );
    // C++ `node.chain().onChangeNextTransaction(...)`: r-transact has
    // transactions for the producer.
    http.next_transaction = Some({
        let events = events.clone();
        Box::new(move || {
            let _ = events.send(HubEvent::TransactionsAvailable);
        })
    });
    // Configuration changes, restart and shutdown through x-admin: the
    // check of a new document, and what follows its write (the config file,
    // the loggers, the producer name: on `psinode-rs-config`, not on this
    // thread and never on the one that executes blocks).
    args.admin.clone().install(&mut http);
    // A shutdown request does two things, in this order: its arguments are
    // kept for `main` (`admin_config::take_restart`: with `restart` the
    // node starts again when it has stopped), then the loop is told to
    // stop.
    let keep_restart = http.on_shutdown.take();
    http.on_shutdown = Some({
        let events = events.clone();
        Box::new(move |node, shutdown| {
            if let Some(keep_restart) = &keep_restart {
                keep_restart(node, shutdown);
            }
            let _ = events.send(HubEvent::ShutdownRequested);
        })
    });
    http.log_stream = Some(crate::logging::http_log_stream());
    http.extra_get.push((STATUS_TARGET, {
        let status = args.status.clone();
        Box::new(move |_| {
            status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .into_bytes()
        })
    }));
    http.extra_get.push((STATE_CHECKSUM_TARGET, {
        Box::new(move |node: &HttpNode| {
            let head = node.system.shared_database.get_head();
            match build_state_checksum(&node.system, &head) {
                // (`blockId`: the block whose state this is, the published
                // head; the status can be at another block for a moment)
                Ok(checksum) => format!(
                    "{{\"blockId\":\"{}\",\"serviceRoot\":\"{}\",\"nativeRoot\":\"{}\"}}",
                    head.block_id().map(psio::hex::to_hex).unwrap_or_default(),
                    psio::hex::to_hex(checksum.serviceRoot),
                    psio::hex::to_hex(checksum.nativeRoot)
                ),
                Err(e) => format!("{{\"error\":{:?}}}", e.to_string()),
            }
            .into_bytes()
        })
    }));
    http.extra_streams.push((
        crate::delta_stream::STATE_DELTA_STREAM_TARGET,
        crate::delta_stream::http_delta_stream(
            system.shared_database.share(),
            psinode_native::state_deltas::directory_of(&system.shared_database.directory()),
        ),
    ));
    http.extra_get_under.push((
        STATE_DELTA_TARGET,
        Box::new(|node: &HttpNode, rest: &[u8]| serve_state_delta(node, rest)),
    ));
    http.extra_get.push((
        crate::delta_stream::STATE_DELTA_STREAMS_TARGET,
        Box::new(|_: &HttpNode| crate::delta_stream::streams_status()),
    ));
    http.extra_get.push((
        DELTA_SET_ATTESTED_TARGET,
        Box::new(|node: &HttpNode| delta_set_attested_status(node)),
    ));
    http.extra_get_under.push((
        DELTA_SET_PROOF_TARGET,
        Box::new(|node: &HttpNode, rest: &[u8]| {
            // `newest`, or `before/<N>`: the newest whose set has its
            // checkpoint before block N.
            let before = match rest {
                b"newest" => None,
                _ => Some(std::str::from_utf8(rest).ok()?.strip_prefix("before/")?.parse::<u32>().ok().filter(|n| n.to_string().as_bytes() == &rest[7..])?),
            };
            match crate::delta_proof::build_before(&node.system.shared_database, before) {
                Ok(proof) => proof.map(|proof| match std::env::var("PSINODE_RS_TEST_DELTA_PROOF") {
                    Ok(how) => psio::to_pssz(&crate::delta_proof::forged(proof, &how)),
                    Err(_) => psio::to_pssz(&proof),
                }),
                Err(e) => {
                    log::warn!(target: "psinode", "No proof of an attested delta set is given: {e}");
                    None
                }
            }
        }),
    ));
    http.extra_get.push((STATE_DELTA_SET_TARGET, {
        let directory =
            psinode_native::state_deltas::directory_of(&system.shared_database.directory());
        Box::new(move |_: &HttpNode| state_delta_set_status(&directory))
    }));
    http.extra_get.push((SOCKETS_TARGET, {
        Box::new(move |node: &HttpNode| {
            let (sockets, websockets, clients) = node.socket_counts();
            format!("{{\"sockets\":{sockets},\"webSockets\":{websockets},\"clients\":{clients}}}")
                .into_bytes()
        })
    }));
    // The health sampler's own account of itself: records written,
    // stream subscribers, and the time its thread has spent working.
    http.extra_get.push((HEALTH_TARGET, {
        Box::new(move |node: &HttpNode| {
            match &node.config.health {
                Some(health) => {
                    let s = health.service.stats();
                    format!(
                        "{{\"enabled\":{},\"subscribers\":{},\"records\":{},\"busyNs\":{},\"worstNs\":{}}}",
                        s.enabled, s.subscribers, s.records, s.busy_ns, s.worst_ns
                    )
                }
                None => "null".to_string(),
            }
            .into_bytes()
        })
    }));
    http.extra_get.push((SECTIONS_TARGET, {
        Box::new(move |_| {
            psinode_native::section_stats::json(&|service| {
                psibase::AccountNumber::new(service).to_string()
            })
            .into_bytes()
        })
    }));
    http.extra_get.push((THREADS_TARGET, {
        let thread_status = args.thread_status.clone();
        let block_thread = args.chain_thread;
        let http_thread = psinode_http::perf::current_thread_id();
        Box::new(move |node: &HttpNode| {
            let stats = node.system.shared_database.subjective_stats();
            // `nodeThread`: what the thread that executes blocks did for
            // HTTP (every kind of work must be 0). The first members and
            // `httpThread` are the HTTP thread's own; `server` is every
            // other thread's.
            format!(
                "{{\"requests\":{},\"sections\":{},\"lockedSections\":{},\"publishedSections\":{},\"directWrites\":{},\"publicationsTaken\":{},\"headVersion\":{},\"threadIds\":{{\"block\":{block_thread},\"http\":{http_thread},\"answering\":{}}},\"nodeThread\":{},\"httpThread\":{},\"server\":{},\"runPool\":{}}}",
                node.requests.get(),
                stats.sections,
                stats.locked_sections,
                stats.published_sections,
                stats.direct_writes,
                stats.publications,
                node.system.shared_database.head_version(),
                psinode_http::perf::current_thread_id(),
                psinode_http::node::block_thread_work().json(),
                node.work.json(),
                thread_status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .map_or("null".to_string(), |s| s.json()),
                node.run_pool_json()
            )
            .into_bytes()
        })
    }));
    // The health recorder (gofractally/psibase#2396): `health.ring` in
    // the node's directory, and the sampler thread. A node whose ring
    // cannot be opened runs without it (the targets are not found).
    // Its length is `health-span`; with a span of 0 or `health-recorder
    // = off` there is no file (gofractally/psibase#2400). The recorder
    // turned on or off through its route is written to the config file.
    let persist_recorder: psinode_http::health::PersistRecorder = {
        let config_path = args.database_dir.join("config");
        Box::new(move |enabled| {
            let existing = std::fs::read(&config_path).unwrap_or_default();
            let text = psinode_options::config::rewrite_health_recorder(&existing, enabled)?;
            std::fs::write(&config_path, text)
                .map_err(|e| format!("{}: {e}", config_path.display()))
        })
    };
    http.health = match psinode_http::health::Health::start(
        &args.database_dir,
        &system.shared_database,
        args.health_span,
        args.health_recorder,
        Some(persist_recorder),
    ) {
        Ok(health) => Some(health),
        Err(e) => {
            log::warn!(target: "psinode", "health: no recorder: {} in {}: {e}",
                psinode_native::health::ring::FILE_NAME, args.database_dir.display());
            None
        }
    };
    // C++ `node.chain().onSocketP2P(...)` (`main.cpp:2358`): a WebSocket
    // x-peers made a peer connection goes to the loop's peer manager. The
    // connection stays here; the loop gets its number.
    http.socket_p2p = Some({
        let events = events.clone();
        let next = std::cell::Cell::new(0u64);
        Box::new(move |connection: Rc<dyn ConnectionBase>| {
            let pid = next.get();
            next.set(pid + 1);
            let event = HubEvent::P2pAdd {
                pid,
                socket: connection.socket(),
                endpoint: connection.endpoint(),
                usage: connection.usage_record(),
            };
            P2P.with(|p2p| p2p.borrow_mut().insert(pid, connection));
            let _ = events.send(event);
        })
    });
    http
}

/// The HTTP thread: the node-side setup (`main.cpp:1716-1749`: the socket
/// set, the database callbacks, the session rows, and the node-local
/// services of a new database), then, when the loop says so,
/// `x-http::startSession` and the listeners, then `Node::run` until the
/// loop stops it.
fn hub_main(
    args: HubArgs,
    queue: JobQueue,
    executor: Arc<NodeExecutor>,
    events: mpsc::UnboundedSender<HubEvent>,
    prepared: std::sync::mpsc::Sender<Result<(), String>>,
    start: std::sync::mpsc::Receiver<()>,
    started: std::sync::mpsc::Sender<Result<Started, String>>,
) {
    let made = (|| -> Result<Rc<HttpNode>, String> {
        let database = args.database.attach().map_err(|e| e.to_string())?;
        // The sockets that outlive a run live on this thread.
        database.set_socket_owner();
        let artifacts = args
            .artifacts
            .as_ref()
            .map(psizam::engine::ArtifactCache::in_directory);
        let cache =
            psinode_native::vm_engine::WasmCache::new(128, artifacts).map_err(|e| e.to_string())?;
        let system = Rc::new(SystemContext::new(database, cache));
        *system.usage.borrow_mut() = args.usage.clone();
        *system.ui_events.borrow_mut() = args.ui_events.clone();
        *system.watchdog_manager.borrow_mut() = args.watchdog.clone();
        // (trial runs of index requests, and the node's record of its
        // index threads for `/native/admin/perf`)
        if let Some(node) = args
            .threads
            .local
            .as_ref()
            .and_then(|local| local.trial_indexing.clone())
        {
            *system.index_threads.borrow_mut() = Some(Rc::new(
                psinode_native::index_threads::IndexThreads::for_trials(node),
            ));
        }
        let http = hub_config(&args, &system, &events);
        let writer: WriterPtr = system.shared_database.create_writer();
        let node = psinode_http::prepare(
            system,
            writer,
            psinode_http::Options {
                http,
                host_config: args.host_config.clone(),
                local_packages: Some((args.packages.clone(), args.database_template.clone())),
                logger: Box::new(log),
            },
        )?;
        // Socket 0 here (its row is written where the producer's own
        // socket 0 is installed, on the loop's thread).
        let producers: Rc<dyn psinode_native::socket::Socket> = Rc::new(ProducerForwardSocket {
            base: psinode_native::socket::SocketBase::new(),
            events: events.clone(),
        });
        node.sockets
            .set_in_place(psibase::SocketRow::PRODUCER_MULTICAST, &producers)
            .map_err(|e| e.to_string())?;
        Ok(node)
    })();
    let node = match made {
        Ok(node) => {
            let _ = prepared.send(Ok(()));
            node
        }
        Err(e) => {
            let _ = prepared.send(Err(e));
            return;
        }
    };
    if start.recv().is_err() {
        // The node ended before it served.
        node.shutdown_sockets();
        return;
    }
    let mut server = match psinode_http::start_on(
        &node,
        args.listen.clone(),
        args.tls.clone(),
        executor as Arc<dyn Executor>,
        args.threads.clone(),
    ) {
        Ok(server) => server,
        Err(e) => {
            let _ = started.send(Err(e));
            node.shutdown_sockets();
            return;
        }
    };
    *args.thread_status.lock().unwrap_or_else(|e| e.into_inner()) = Some(server.status.clone());
    let _ = started.send(Ok(Started {
        status: server.status.clone(),
        bound: server
            .bound
            .iter()
            .map(|bound| format!("{bound:?}"))
            .collect(),
        run_workers: node.run_pool_counts().map(|(workers, _)| workers),
    }));
    node.run_on(&queue);
    // The node is stopping: no new connections; requests that are being
    // answered get the jobs they still need, and WebSockets (the peers')
    // the time to finish their close handshake; then the connections are
    // closed and the sockets of the services end.
    node.closing.set(true);
    server.close_listeners();
    let open = server.stats.clone();
    node.finish(&queue, args.stop_limit, &|| {
        open.open.load(std::sync::atomic::Ordering::Relaxed)
    });
    // Nothing is taken from the queue any more: a thread that waits for
    // this one's answer (`socketOpen`) is told so now, before the threads
    // are joined.
    // What is still open now is held: a request that waits for something
    // a service was to tell it. It is answered by the node, on whichever
    // thread has it, and has a moment to be written (gofractally/psibase#2419).
    if open.open.load(std::sync::atomic::Ordering::Relaxed) != 0 {
        server.end_waits();
        node.end_waits();
        node.finish(&queue, END_WAITS_LIMIT, &|| {
            open.open.load(std::sync::atomic::Ordering::Relaxed)
        });
    }
    drop(queue);
    server.stop();
    P2P.with(|p2p| p2p.borrow_mut().clear());
    node.shutdown_sockets();
}

/// How long the answers of held requests have to be written when the
/// node stops.
const END_WAITS_LIMIT: std::time::Duration = std::time::Duration::from_millis(500);

impl Http {
    /// Starts the HTTP thread and waits until it has done the node-side
    /// setup (`main.cpp:1716-1749`). On the thread that executes blocks,
    /// before any block is applied (the services' callbacks need the local
    /// services): that thread's own socket set, watchdog and database
    /// callbacks are made here (`psinode_http::node::attach_block_thread`).
    pub fn prepare(
        system: Rc<SystemContext>,
        options: &Options,
        startup: &Startup,
        settings: &Settings,
        hooks: &crate::producer::HttpHooks,
    ) -> Result<Http, String> {
        let packages = settings.packages.clone().ok_or("no package directory")?;
        psinode_http::set_request_logger(Box::new(log_request));
        // C++ `main.cpp`, the `ssl::context`: the certificate and the key
        // are loaded before anything else of the node runs, and a file
        // that cannot be used ends the start.
        let tls = match &settings.tls {
            Some(files) => {
                let acceptor =
                    psinode_http::tls::Acceptor::from_pem_files(&files.certificate, &files.key)?;
                Some(acceptor as Arc<dyn psinode_http::server::TlsAcceptor>)
            }
            None => None,
        };
        // C++ `sslContext.load_verify_file(ca)` for each `tls-trustfile`:
        // a file that cannot be used ends the start. With none the
        // system's store is read when a service first connects with TLS.
        let tls_connector = match settings.tls_trustfiles.is_empty() {
            true => None,
            false => Some(psinode_http::tls::Connector::new(&settings.tls_trustfiles)?),
        };
        // Configuration changes, restart and shutdown through x-admin
        // (`admin_config.rs`). Made here, where the options are; its hooks
        // are installed on the HTTP thread (`hub_config`), and its check of
        // a new document goes to every thread that can execute the write.
        let admin = Arc::new(crate::admin_config::AdminConfig::new(options, startup));
        // Test only (`crash-points`): PSINODE_RS_RUN_FAULT.
        #[cfg(feature = "crash-points")]
        psinode_http::run_pool::fault::arm_from_env();
        // Test only (`crash-points`): PSINODE_RS_STORE_FAULT.
        #[cfg(feature = "crash-points")]
        psinode_native::fork_db::store_fault::arm_from_env();
        if options.service_threads == 0 {
            // The C++ node with 0 makes no thread for the run queue and
            // never runs a posted run (no pushed transaction is ever
            // tried). This node takes it as 1.
            log::info!(target: "psinode", "service-threads = 0: one run thread is used");
        }
        let t = &settings.threads;
        let threads = psinode_http::threads::ThreadsConfig {
            service_threads: settings.service_threads,
            query_workers: t.query_threads as usize,
            inline_budget: std::time::Duration::from_micros(t.query_inline_budget_us.max(1)),
            worker_queue: t.query_queue_size.max(1) as usize,
            node_queue: t.node_queue_size.max(1) as usize,
            idle_buffer: t.connection_idle_buffer as usize,
            send_buffer: t.connection_send_buffer as usize,
            recv_buffer: t.connection_recv_buffer as usize,
            local: Some(psinode_http::threads::LocalConfig {
                database: system.shared_database.share(),
                artifacts: settings.artifacts.clone(),
                cache_size: 128,
                logger: Arc::new(log),
                validate_host_config: Some(admin.validator()),
                trial_indexing: system
                    .index_threads
                    .borrow()
                    .as_ref()
                    .and_then(|threads| threads.trial_indexing()),
            }),
            router: psinode_native::socket::SocketRouter::new(),
            usage: system.usage.borrow().clone(),
            block_interval: crate::producer::BLOCK_INTERVAL,
        };
        let (executor, queue) = psinode_http::node::job_queue();
        let executor = Arc::new(executor);
        // This thread's part: its socket set (the reserved sockets; any
        // other socket a service names in block execution is the HTTP
        // thread's, and the operation a job for it), its callbacks, the
        // watchdog.
        psinode_http::node::attach_block_thread(
            &system,
            &threads.router,
            executor.clone(),
            Some({
                let flag = hooks.transactions_available.clone();
                Box::new(move || flag.set(true))
            }),
            Some(admin.validator()),
            Box::new(log),
        )?;
        let status = Arc::new(Mutex::new(String::from("{}")));
        let thread_status = Arc::new(Mutex::new(None));
        let stop_limit = crate::run::SHUTDOWN_LIMIT / 2;
        let args = HubArgs {
            database: system.shared_database.share(),
            artifacts: settings.artifacts.clone(),
            usage: system.usage.borrow().clone(),
            ui_events: system.ui_events.borrow().clone(),
            watchdog: system.watchdog_manager.borrow().clone(),
            packages,
            database_template: options.database_template.clone(),
            database_dir: settings.database.clone(),
            http_timeout: options.http_timeout.0,
            health_span: options.health_span,
            health_recorder: options.health_recorder,
            // The document the services read, as the C++ node writes it:
            // with the peers, which x-admin gives to x-peers, which dials
            // them.
            host_config: psibase::HostConfigRow {
                hostVersion: psinode_options::config::host_version(),
                config: startup.config.to_json_text(),
            },
            listen: settings.http_listen.clone(),
            tls,
            tls_trustfiles: settings.tls_trustfiles.clone(),
            tls_connector,
            threads: threads.clone(),
            chain_thread: psinode_http::perf::current_thread_id(),
            prover: hooks.prover.clone(),
            config_path: hooks.config_path.clone(),
            follower_only: hooks.follower_only,
            status: status.clone(),
            thread_status: thread_status.clone(),
            stop_limit,
            admin,
        };
        let (events_tx, events) = mpsc::unbounded_channel();
        let (prepared_tx, prepared) = std::sync::mpsc::channel();
        let (start, start_rx) = std::sync::mpsc::channel();
        let (started_tx, started) = std::sync::mpsc::channel();
        let (done_tx, done) = tokio::sync::oneshot::channel();
        let thread = std::thread::Builder::new()
            .name("psinode-rs-http".into())
            .spawn({
                let executor = executor.clone();
                let events = events_tx.clone();
                move || {
                    let panicked = events.clone();
                    // A panic on this thread is not survived: what it left
                    // of the thread's state is unknown. The loop is told
                    // and stops the node with it.
                    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                        hub_main(
                            args,
                            queue,
                            executor,
                            events,
                            prepared_tx,
                            start_rx,
                            started_tx,
                        )
                    }));
                    if let Err(payload) = ran {
                        let what = payload
                            .downcast_ref::<&str>()
                            .map(|s| s.to_string())
                            .or_else(|| payload.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "a panic that is not a text".to_string());
                        let text = format!("the HTTP thread panicked: {what}; the node stops");
                        crate::logging::critical("psinode", &text);
                        let _ = panicked.send(HubEvent::Panicked(text));
                        // (The thread's contexts may be what is broken:
                        // they were dropped by the unwinding or leaked.)
                    }
                    let _ = done_tx.send(());
                }
            })
            .map_err(|e| format!("the HTTP thread: {e}"))?;
        match prepared.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                let _ = thread.join();
                return Err(e);
            }
            Err(_) => {
                let _ = thread.join();
                return Err("the HTTP thread ended as it started".into());
            }
        }
        Ok(Http {
            executor,
            events,
            events_tx,
            status,
            threads,
            thread_status,
            p2p_events: crate::peer_manager::Events::new(),
            remote: HashMap::new(),
            start: Some(start),
            started,
            done: Some(done),
            thread: Some(thread),
            shutdown_requested: false,
            record_wait: false,
            stop_limit,
        })
    }

    /// Every HTTP thread's counters, once the server has started.
    pub fn thread_status(&self) -> Option<Arc<psinode_http::threads::ThreadsStatus>> {
        self.thread_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// `x-http::startSession`, then the listeners (`main.cpp:2356-2393`),
    /// on the HTTP thread; this waits for them.
    pub fn start(&mut self) -> Result<(), String> {
        let start = self
            .start
            .take()
            .ok_or("the HTTP server was started before")?;
        start
            .send(())
            .map_err(|_| "the HTTP thread has ended".to_string())?;
        let started = self
            .started
            .recv()
            .map_err(|_| "the HTTP thread ended as it started the server".to_string())??;
        let t = &self.threads;
        log::info!(target: "psinode",
            "HTTP: {} service thread(s), {} query thread(s), inline budget {} us, clock tick {} us, queues {} (query) and {} (node), connection buffers: idle {} B, SO_SNDBUF {} B, SO_RCVBUF {} B",
            t.service_threads, t.query_workers, t.inline_budget.as_micros(), t.clock_tick().as_micros(),
            t.worker_queue, t.node_queue, t.idle_buffer, t.send_buffer, t.recv_buffer);
        // C++ `tpool.setNumThreads(service_threads)`; here at most
        // `MAX_RUN_WORKERS` (one thread produces blocks: `run_pool.rs`).
        if let Some(workers) = started.run_workers {
            log::info!(target: "psinode",
                "Run queue: {workers} worker thread(s) (service-threads = {}, at most {}) execute posted speculative and verify runs and their continuations; the thread that executes blocks runs none",
                t.service_threads, psinode_http::run_pool::MAX_RUN_WORKERS);
        }
        for bound in &started.bound {
            log::info!(target: "psinode", "Listening on {bound}");
        }
        let _ = started.status;
        Ok(())
    }

    /// What the HTTP thread told the loop next. Never ends while the
    /// server runs.
    pub async fn next_event(&mut self) -> Option<HubEvent> {
        self.events.recv().await
    }

    /// Does what the HTTP thread told the loop.
    pub fn handle(&mut self, chain: &mut crate::node::Node, event: HubEvent) {
        match event {
            HubEvent::P2pAdd {
                pid,
                socket,
                endpoint,
                usage,
            } => {
                let connection = Rc::new(RemoteConnection {
                    pid,
                    socket,
                    endpoint,
                    usage,
                    executor: self.executor.clone(),
                    events: self.events_tx.clone(),
                    read: RefCell::new(None),
                });
                self.remote.insert(pid, connection.clone());
                self.p2p_events.add(connection);
            }
            HubEvent::P2pRead { pid, message } => {
                let ended = message.is_none();
                let callback = self
                    .remote
                    .get(&pid)
                    .and_then(|c| c.read.borrow_mut().take());
                if ended {
                    self.remote.remove(&pid);
                }
                if let Some(callback) = callback {
                    callback(message);
                }
            }
            HubEvent::TransactionsAvailable => chain.production.transactions_available.set(true),
            HubEvent::KeyUpdate => chain.production.key_update.set(true),
            HubEvent::ShutdownRequested => self.shutdown_requested = true,
            HubEvent::ProducerMessage(data) => chain
                .production
                .producer_outbox
                .borrow_mut()
                .push_back(data),
            HubEvent::PushBoot {
                transactions,
                reply,
            } => {
                use psinode_http::node::{block_thread_work, BlockThreadWork};
                BlockThreadWork::bump(&block_thread_work().chain_calls, 1);
                let _ = reply.send(chain.push_boot(transactions));
            }
            HubEvent::Panicked(text) => panic!("{text}"),
        }
    }

    pub fn set_status(&self, json: String) {
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if *status != json {
            *status = json;
        }
    }

    /// "consensus-record-wait" in `/native/admin/status`.
    pub fn set_record_wait(&mut self, waiting: bool) {
        if self.record_wait != waiting {
            self.record_wait = waiting;
            self.executor.post(Box::new(move |node| {
                node.config.status.borrow_mut().record_wait = waiting;
            }));
        }
    }

    /// A service asked the node to stop (`POST /shutdown` on x-admin).
    pub fn shutdown_requested(&self) -> bool {
        self.shutdown_requested
    }

    /// The node is stopping: from here on a service cannot open a
    /// connection (x-peers dials a peer again when its connection closes;
    /// the connections are about to be closed). Before the peers are
    /// disconnected.
    pub fn closing(&self) {
        self.executor.post(Box::new(|node| node.closing.set(true)));
    }

    /// The HTTP thread ends (`hub_main`: no new connections; requests that
    /// are being answered are finished within the limit; the connections
    /// are closed and the sockets of the services end). The loop goes on
    /// answering what that thread asks of it meanwhile.
    pub async fn stop(&mut self, chain: &mut crate::node::Node) {
        // The block thread's services reach no socket of the HTTP thread
        // from here.
        if let Some(sockets) = chain.chain.system_context().sockets() {
            sockets.detach_router();
        }
        self.start.take();
        self.executor.post(Box::new(|node| {
            node.closing.set(true);
            node.stop();
        }));
        if let Some(mut done) = self.done.take() {
            let limit = tokio::time::sleep(self.stop_limit + std::time::Duration::from_secs(8));
            tokio::pin!(limit);
            loop {
                tokio::select! {
                    biased;
                    _ = &mut done => break,
                    _ = &mut limit => {
                        log::error!(target: "psinode", "the HTTP thread did not stop; the node stops without it");
                        self.thread.take();
                        return;
                    }
                    Some(event) = self.events.recv() => match event {
                        // (The loop has ended: nothing boots a chain now.)
                        HubEvent::PushBoot { reply, .. } => drop(reply),
                        HubEvent::Panicked(text) => log::error!(target: "psinode", "{text}"),
                        other => self.handle(chain, other),
                    },
                }
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psinode_config::log::{Level, Value};

    fn request(status: u16) -> psinode_http::RequestLog<'static> {
        psinode_http::RequestLog {
            method: "GET",
            host: "x-admin.psibase.localhost",
            target: "/native/admin/status",
            status,
            bytes: Some(12),
            micros: Some(435),
            endpoint: "127.0.0.1:50000",
        }
    }

    /// gofractally/psibase#2401: a request that was answered is counted,
    /// not told; a 5xx is told. The record is the same either way.
    #[test]
    fn handled_http_request_is_debug_unless_the_node_failed_it() {
        for status in [101, 200, 204, 304, 400, 401, 404, 429, 499] {
            assert_eq!(request_level(status), Level::Debug, "{status}");
        }
        for status in [500, 502, 503, 504, 599] {
            assert_eq!(request_level(status), Level::Info, "{status}");
        }
        let severity = |status| match request_record(&request(status)).get("Severity") {
            Some(Value::Level(level)) => *level,
            other => panic!("{other:?}"),
        };
        assert_eq!(severity(200), Level::Debug);
        assert_eq!(severity(503), Level::Info);
        let record = request_record(&request(200));
        assert!(
            matches!(record.get("Message"), Some(Value::Str(text)) if &text[..] == b"Handled HTTP request")
        );
        assert!(matches!(
            record.get("ResponseStatus"),
            Some(Value::Unsigned(200))
        ));
        assert!(matches!(record.get("ResponseBytes"), Some(Value::U64(12))));
        assert!(matches!(
            record.get("ResponseTime"),
            Some(Value::Micros(435))
        ));
        for name in [
            "Channel",
            "RemoteEndpoint",
            "RequestMethod",
            "RequestTarget",
            "RequestHost",
        ] {
            assert!(record.get(name).is_some(), "{name}");
        }
    }
}

/// [`DELTA_SET_ATTESTED_TARGET`]: the rows of `native` at the head.
/// `attested`: the newest set whose revealing block (`revealedBy`) the
/// chain of the head says is irreversible; `revealed`: the set revealed
/// last, which may not be attested yet; `commits`: the commits no reveal
/// has closed. `files`: what the merge thread's last look at the delta
/// files found (`state_delta_prune.rs`): the bytes in files that stand
/// (of the attested set, of newer sets, the tail), the bytes in files an
/// attested set has replaced and that wait (the grace time, a stream),
/// what was removed since the node started, and the slowest supported
/// rate the grace time is counted with.
fn delta_set_attested_status(node: &HttpNode) -> Vec<u8> {
    use psinode_native::db::Database;
    use psinode_native::delta_attest;
    let shared = &node.system.shared_database;
    let database = Database::new(shared.clone(), shared.get_head());
    let read = || -> Option<String> {
        let _reading = database.start_read().ok()?;
        let row = delta_attest::state(&database).ok()?;
        let commits = delta_attest::commits(&database).ok()?;
        let set = |set: &Option<psibase::DeltaSetRef>, by: u32| match set {
            Some(set) => format!(
                "{{\"through\":{},\"id\":\"{}\",\"revealedBy\":{by}}}",
                set.through,
                psio::hex::to_hex(&set.id).to_lowercase()
            ),
            None => "null".to_string(),
        };
        let commits: Vec<String> = commits
            .iter()
            .map(|c| {
                format!(
                    "{{\"through\":{},\"producer\":\"{}\"}}",
                    c.through, c.producer
                )
            })
            .collect();
        let files = {
            let deltas = psinode_native::state_deltas::directory_of(&shared.directory());
            let files = psinode_native::state_delta_prune::shared(&deltas);
            let files = files.lock().unwrap_or_else(|e| e.into_inner());
            format!(
                "{{\"standingBytes\":{},\"waitingBytes\":{},\"freedBytes\":{},\"removedFiles\":{},\"slowestRate\":{}}}",
                files.held.standing_bytes, files.held.waiting_bytes, files.held.freed_bytes, files.held.removed_files, files.rate
            )
        };
        // What the node holds for the blocks it makes: bounded on every
        // node (`ForkDb::forget_closed_delta_attest`).
        let held = format!(
            "{{\"commits\":{},\"sets\":{}}}",
            delta_attest::HELD_COMMITS.load(std::sync::atomic::Ordering::Relaxed),
            delta_attest::KNOWN_SETS.load(std::sync::atomic::Ordering::Relaxed)
        );
        Some(format!(
            "{{\"attested\":{},\"revealed\":{},\"commits\":[{}],\"held\":{held},\"files\":{files}}}",
            set(&row.attested, row.attestedAt),
            set(&row.revealed, row.revealedAt),
            commits.join(",")
        ))
    };
    read()
        .unwrap_or_else(|| "{\"attested\":null,\"revealed\":null,\"commits\":[]}".to_string())
        .into_bytes()
}

/// [`STATE_DELTA_SET_TARGET`]: a read of one file. Nothing waits for the
/// merge thread.
fn state_delta_set_status(directory: &std::path::Path) -> Vec<u8> {
    use psinode_native::state_delta_set::{set_directory, set_id, Kind, Schedule};
    let schedule =
        std::fs::read_to_string(psinode_native::state_delta_merger::state_file(directory))
            .ok()
            .and_then(|text| Schedule::from_text(&text, |_| Some(())).ok());
    let Some((schedule, checkpoint)) = schedule.and_then(|s| s.checkpoint.map(|c| (s, c))) else {
        return b"{\"checkpoint\":null}".to_vec();
    };
    let kind = |kind: Kind| match kind {
        Kind::Base => "\"base\"".to_string(),
        Kind::Level(level) => level.to_string(),
    };
    let deltas: Vec<String> = schedule
        .entries
        .iter()
        .map(|e| {
            format!(
                "{{\"first\":{},\"last\":{},\"kind\":{},\"id\":\"{}\",\"size\":{},\"reserved\":{}}}",
                e.first,
                e.last,
                kind(e.kind),
                psio::hex::to_hex(&e.made.reference.id).to_lowercase(),
                e.made.reference.size,
                e.reserved
            )
        })
        .collect();
    let decided: Vec<String> = schedule
        .decided
        .iter()
        .map(|d| {
            format!(
                "{{\"first\":{},\"last\":{},\"kind\":{},\"place\":{},\"bytes\":{}}}",
                d.first,
                d.last,
                kind(d.kind),
                d.place,
                d.bytes
            )
        })
        .collect();
    format!(
        "{{\"checkpoint\":{checkpoint},\"id\":\"{}\",\"fanOut\":{},\"lowestLevel\":{},\"rate\":{},\"deltas\":[{}],\"decided\":[{}]}}",
        psio::hex::to_hex(&set_id(&set_directory(&schedule.entries))).to_lowercase(),
        schedule.params.fan_out,
        schedule.params.lowest_level,
        schedule.params.rate,
        deltas.join(","),
        decided.join(",")
    )
    .into_bytes()
}

/// [`STATE_DELTA_TARGET`]: a read of the block log at the head and of a
/// file. Nothing is made here.
fn serve_state_delta(node: &HttpNode, rest: &[u8]) -> Option<Vec<u8>> {
    use psinode_native::db::Database;
    let rest = std::str::from_utf8(rest).ok()?;
    let (number, header) = match rest.strip_suffix("/next-header") {
        Some(number) => (number, true),
        None => (rest, false),
    };
    let (number, block) = match number.strip_suffix("/block") {
        Some(number) => (number, true),
        None => (number, false),
    };
    let number: u32 = number.parse().ok()?;
    let shared = &node.system.shared_database;
    let database = Database::new(shared.clone(), shared.get_head());
    let _reading = database.start_read().ok()?;
    let block_of = |n: u32| database.get_block(n).ok().flatten();
    if block {
        return Some(psio::to_pssz(&block_of(number)?));
    }
    let next = block_of(number.checked_add(1)?)?.header;
    if header {
        // (the bytes the next block's id is the hash of: header-v2.md, L1)
        return psibase::header_without_auth_code(&psio::to_pssz(&next))
            .ok()
            .map(|bytes| bytes.into_owned());
    }
    // (the id of block N is what the next header builds on)
    let directory = psinode_native::state_deltas::directory_of(&shared.directory());
    psinode_native::state_deltas::read_stored(&directory, &next.previous)
        .ok()
        .flatten()
}
