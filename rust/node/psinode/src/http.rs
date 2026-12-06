//! The HTTP server in the node (`psinode-http`, the port of
//! `libraries/psibase_http` and `programs/psinode/init.cpp`), as the part
//! of the run loop it is.
//!
//! `psinode-http` has an execution thread of its own in its test binary
//! (`psinode_http::node::Node::run`). In the node there is one execution
//! thread, the loop of [`crate::run`], which also applies blocks; so here
//! the HTTP crate's `Executor` posts its jobs to a queue the loop reads,
//! each job runs on the node thread between two events of the chain, and
//! [`Http::turn`] does what `Node::run` does between jobs (what sockets
//! posted, the rows services wrote for the node, one posted run of the run
//! queue). Connections are read and written by the HTTP crate's I/O
//! thread, as before.
//!
//! What this gives a syncing node besides HTTP: the socket set and the
//! watchdog manager are put into the `SystemContext` the fork database
//! executes blocks with (`psinode_http::node::Node::new`), so
//! `setMaxCpuTime` limits a run and services see their sockets; and the
//! node-local services (`x-http`, `x-admin`, ...) are installed in a new
//! database from `<prefix>/share/psibase/packages`, as the C++ node
//! installs them (`initialize_database`).
//!
//! The Rust node's own status report is three targets the C++ does not have,
//! `/native/admin/rs/status`, `/native/admin/rs/state-checksum` and
//! `/native/admin/rs/sockets`
//! (`HttpConfig::extra_get`: looked at after every C++ target, and under
//! `/native/`, which no service route can take).

use crate::settings::Settings;
use psinode_http::handle_request::HttpConfig;
use psinode_http::node::{Executor, Job, Level, Node as HttpNode};
use psinode_http::server::{ListenSpec, Server};
use psinode_native::db::WriterPtr;
use psinode_native::fork_db::build_state_checksum;
use psinode_native::system_context::SystemContext;
use psinode_options::options::Options;
use psinode_options::startup::Startup;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tokio::sync::mpsc;

/// The Rust node's status targets.
pub const STATUS_TARGET: &str = "/native/admin/rs/status";
pub const STATE_CHECKSUM_TARGET: &str = "/native/admin/rs/state-checksum";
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

struct LoopExecutor {
    jobs: mpsc::UnboundedSender<Job>,
}

impl Executor for LoopExecutor {
    fn post(&self, job: Job) -> bool {
        self.jobs.send(job).is_ok()
    }
}

/// The HTTP server of a running node. Lives on the node thread.
pub struct Http {
    pub node: Rc<HttpNode>,
    listen: Vec<ListenSpec>,
    /// The TLS context of the listeners (`tls-cert`, `tls-key`).
    tls: Option<Arc<dyn psinode_http::server::TlsAcceptor>>,
    executor: Arc<LoopExecutor>,
    jobs: mpsc::UnboundedReceiver<Job>,
    server: Option<Server>,
    /// The status report as the loop last wrote it, for the status target.
    status: Rc<RefCell<String>>,
    /// How requests are spread over threads (plan T32).
    threads: psinode_http::threads::ThreadsConfig,
    /// Every thread's counters, once the server has started.
    thread_status: Rc<RefCell<Option<Arc<psinode_http::threads::ThreadsStatus>>>>,
    /// What the peer connections of the services tell the peer manager
    /// (`crate::peer_manager`): the `socketP2P` callback fills it.
    pub p2p_events: crate::peer_manager::Events,
    /// The loan of the chain's node that the native endpoints (`push_boot`)
    /// reach it through: whoever runs a job lends the node around it.
    pub loan: crate::producer::NodeLoan,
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

impl Http {
    /// The node-side setup (`main.cpp:1716-1749`): sockets, watchdog,
    /// database callbacks, the session rows, and the node-local services of
    /// a new database. Before the fork database's node exists is fine;
    /// before any block is applied is required (the services' callbacks
    /// need the local services).
    pub fn prepare(
        system: Rc<SystemContext>,
        writer: WriterPtr,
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
                let acceptor = psinode_http::tls::Acceptor::from_pem_files(&files.certificate, &files.key)?;
                Some(acceptor as Arc<dyn psinode_http::server::TlsAcceptor>)
            }
            None => None,
        };
        let status = Rc::new(RefCell::new(String::from("{}")));
        let mut http = HttpConfig::new(options.http_timeout.0, system.shared_database.is_slow())
            .with_native_defaults();
        // T23: push_boot and the key endpoints of a node that produces.
        crate::producer::install_native_endpoints(&mut http, hooks);
        // Configuration changes, restart and shutdown through x-admin.
        crate::admin_config::AdminConfig::new(options, startup).install(&mut http);
        // C++ `node.chain().onChangeNextTransaction(...)`: r-transact has
        // transactions for the producer. With `socket_p2p` below this is
        // the node's part of the database callbacks; `psinode-http` adds
        // its own (the run queue, the host configuration, shutdown,
        // `socketOpen`) and installs the set, once (`HttpNode::new`).
        http.next_transaction = Some({
            let flag = hooks.transactions_available.clone();
            Box::new(move || flag.set(true))
        });
        http.extra_get.push((STATUS_TARGET, {
            let status = status.clone();
            Box::new(move |_| status.borrow().clone().into_bytes())
        }));
        http.extra_get.push((STATE_CHECKSUM_TARGET, {
            Box::new(move |node: &HttpNode| {
                let head = node.system.shared_database.get_head();
                match build_state_checksum(&node.system, &head) {
                    Ok(checksum) => format!(
                        "{{\"serviceRoot\":\"{}\",\"nativeRoot\":\"{}\"}}",
                        psio::hex::to_hex(checksum.serviceRoot),
                        psio::hex::to_hex(checksum.nativeRoot)
                    ),
                    Err(e) => format!("{{\"error\":{:?}}}", e.to_string()),
                }
                .into_bytes()
            })
        }));
        http.extra_get.push((SOCKETS_TARGET, {
            Box::new(move |node: &HttpNode| {
                let (sockets, websockets, clients) = node.socket_counts();
                format!("{{\"sockets\":{sockets},\"webSockets\":{websockets},\"clients\":{clients}}}").into_bytes()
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
        let thread_status: Rc<RefCell<Option<Arc<psinode_http::threads::ThreadsStatus>>>> =
            Rc::new(RefCell::new(None));
        http.extra_get.push((THREADS_TARGET, {
            let thread_status = thread_status.clone();
            Box::new(move |node: &HttpNode| {
                let stats = node.system.shared_database.subjective_stats();
                // The first members are the node thread's own (as before
                // phase 2); `server` is every other thread's.
                format!(
                    "{{\"requests\":{},\"sections\":{},\"lockedSections\":{},\"publishedSections\":{},\"directWrites\":{},\"publicationsTaken\":{},\"headVersion\":{},\"server\":{},\"runPool\":{}}}",
                    node.requests.get(),
                    stats.sections,
                    stats.locked_sections,
                    stats.published_sections,
                    stats.direct_writes,
                    stats.publications,
                    node.system.shared_database.head_version(),
                    thread_status.borrow().as_ref().map_or("null".to_string(), |s| s.json()),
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
            let config_path = settings.database.join("config");
            Box::new(move |enabled| {
                let existing = std::fs::read(&config_path).unwrap_or_default();
                let text = psinode_options::config::rewrite_health_recorder(&existing, enabled)?;
                std::fs::write(&config_path, text).map_err(|e| format!("{}: {e}", config_path.display()))
            })
        };
        http.health = match psinode_http::health::Health::start(
            &settings.database,
            &system.shared_database,
            options.health_span,
            options.health_recorder,
            Some(persist_recorder),
        ) {
            Ok(health) => Some(health),
            Err(e) => {
                log::warn!(target: "psinode", "health: no recorder: {} in {}: {e}",
                    psinode_native::health::ring::FILE_NAME, settings.database.display());
                None
            }
        };
        // Test only (`crash-points`): PSINODE_RS_RUN_FAULT.
        #[cfg(feature = "crash-points")]
        psinode_http::run_pool::fault::arm_from_env();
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
            }),
            usage: system.usage.borrow().clone(),
        };
        // C++ `node.chain().onSocketP2P(...)` (`main.cpp:2358`): a
        // WebSocket x-peers made a peer connection goes to the peer
        // manager.
        let p2p_events = crate::peer_manager::Events::new();
        http.socket_p2p = Some(p2p_events.socket_p2p());
        // The document the services read, as the C++ node writes it: with
        // the peers, which x-admin gives to x-peers, which dials them.
        let host_config = psibase::HostConfigRow {
            hostVersion: psinode_options::config::host_version(),
            config: startup.config.to_json_text(),
        };
        let node = psinode_http::prepare(
            system,
            writer,
            psinode_http::Options {
                http,
                host_config,
                local_packages: Some((packages, options.database_template.clone())),
                logger: Box::new(log),
            },
        )?;
        let (tx, jobs) = mpsc::unbounded_channel();
        Ok(Http {
            node,
            listen: settings.http_listen.clone(),
            tls,
            executor: Arc::new(LoopExecutor { jobs: tx }),
            jobs,
            server: None,
            status,
            threads,
            thread_status,
            p2p_events,
            loan: hooks.loan.clone(),
        })
    }

    /// Every HTTP thread's counters, once the server has started.
    pub fn thread_status(&self) -> Option<Arc<psinode_http::threads::ThreadsStatus>> {
        self.thread_status.borrow().clone()
    }

    /// `x-http::startSession`, then the listeners (`main.cpp:2356-2393`).
    pub fn start(&mut self) -> Result<(), String> {
        let server = psinode_http::start_on(
            &self.node,
            self.listen.clone(),
            self.tls.clone(),
            self.executor.clone(),
            self.threads.clone(),
        )?;
        *self.thread_status.borrow_mut() = Some(server.status.clone());
        let t = &self.threads;
        log::info!(target: "psinode",
            "HTTP: {} service thread(s), {} query thread(s), inline budget {} us, clock tick {} us, queues {} (query) and {} (node), connection buffers: idle {} B, SO_SNDBUF {} B, SO_RCVBUF {} B",
            t.service_threads, t.query_workers, t.inline_budget.as_micros(), t.clock_tick().as_micros(),
            t.worker_queue, t.node_queue, t.idle_buffer, t.send_buffer, t.recv_buffer);
        // C++ `tpool.setNumThreads(service_threads)`; here at most
        // `MAX_RUN_WORKERS` (one thread produces blocks: `run_pool.rs`).
        if let Some((workers, _, _)) = self.node.run_pool_counts() {
            log::info!(target: "psinode",
                "Run queue: {workers} worker thread(s) (service-threads = {}, at most {}) execute posted speculative and verify runs; their continuations run on the node thread",
                t.service_threads, psinode_http::run_pool::MAX_RUN_WORKERS);
        }
        for bound in &server.bound {
            log::info!(target: "psinode", "Listening on {bound:?}");
        }
        self.server = Some(server);
        Ok(())
    }

    /// The next job of the I/O side. Never ends while the server runs.
    pub async fn next_job(&mut self) -> Option<Job> {
        self.jobs.recv().await
    }

    /// Runs a job of the I/O side with the chain's node lent to the native
    /// endpoints (`producer::NodeLoan`).
    pub fn run(&self, chain: &mut crate::node::Node, job: Job) {
        self.loan.lend(chain, || job(&self.node));
    }

    /// See `psinode_http::node::Node::turn`.
    pub fn turn(&self) -> Option<std::time::Instant> {
        self.node.turn()
    }

    pub fn set_status(&self, json: String) {
        *self.status.borrow_mut() = json;
    }

    /// A service asked the node to stop (`POST /shutdown` on x-admin).
    pub fn shutdown_requested(&self) -> bool {
        self.node.shutdown.borrow().is_some()
    }

    /// The node is stopping: from here on a service cannot open a
    /// connection (x-peers dials a peer again when its connection closes;
    /// the connections are about to be closed). Before the peers are
    /// disconnected.
    pub fn closing(&self) {
        self.node.closing.set(true);
    }

    /// No new connections; requests that are being answered get the jobs
    /// the loop still runs for `limit`, and WebSockets (the peers') the
    /// time to finish their close handshake; then the connections are
    /// closed and the sockets of the services end.
    pub async fn stop(&mut self, chain: &mut crate::node::Node, limit: std::time::Duration) {
        self.closing();
        if let Some(server) = &self.server {
            server.close_listeners();
        }
        // A request that is being answered may still need jobs (its
        // reply, its close): run them until none comes for a moment and
        // every connection has ended.
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            self.node.turn();
            let quiet = tokio::time::Instant::now() + std::time::Duration::from_millis(100);
            match tokio::time::timeout_at(quiet.min(deadline), self.jobs.recv()).await {
                Ok(Some(job)) => self.run(chain, job),
                _ => {
                    let open = self
                        .server
                        .as_ref()
                        .map_or(0, |server| server.stats.open.load(std::sync::atomic::Ordering::Relaxed));
                    if open == 0 || tokio::time::Instant::now() >= deadline {
                        break;
                    }
                }
            }
        }
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        self.node.shutdown_sockets();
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
        assert!(matches!(record.get("Message"), Some(Value::Str(text)) if &text[..] == b"Handled HTTP request"));
        assert!(matches!(record.get("ResponseStatus"), Some(Value::Unsigned(200))));
        assert!(matches!(record.get("ResponseBytes"), Some(Value::U64(12))));
        assert!(matches!(record.get("ResponseTime"), Some(Value::Micros(435))));
        for name in ["Channel", "RemoteEndpoint", "RequestMethod", "RequestTarget", "RequestHost"] {
            assert!(record.get(name).is_some(), "{name}");
        }
    }
}
