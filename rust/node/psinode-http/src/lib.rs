//! The HTTP server of a psibase node: the Rust port of
//! `libraries/psibase_http` and of `programs/psinode/init.cpp`.
//!
//! | Module | C++ |
//! |---|---|
//! | [`server`] | `http.cpp`, `http_session_base.{hpp,cpp}`, `http_session.hpp`, the `tcp_` / `unix_` / `tls_http_session`s: listeners and connections |
//! | [`parser`] | the Beast request parser as the C++ configures it: limits and what is refused |
//! | [`message`] | the Beast request and response types as the C++ uses them |
//! | [`handle_request`] | `handle_request.cpp`, `close.cpp`: `x-http::serve`, `HttpSocket`, the native endpoints |
//! | [`websocket`] | `websocket.{hpp,cpp}`: a WebSocket a service holds, and one that is a peer connection |
//! | [`send_request`] | `send_request.cpp`: `socketOpen`, an outgoing request of a service |
//! | [`init`] | `programs/psinode/init.cpp`: the node-local services of a new database |
//! | [`node`] | the execution thread and the way onto it (`SharedState`, the wiring of `main.cpp`) |
//!
//! The entry point is [`serve`]: given a system context (the shared
//! database handle and module cache), a writer and a configuration, it
//! makes the [`node::Node`], installs the node-local services if the
//! database has none, runs `x-http::startSession` and starts the
//! listeners. The caller then runs [`node::Node::run`] on the thread that
//! owns the database. `NOTES.md` has the rest.

mod deployment;
pub mod deployment_wire;
pub mod handle_request;
pub mod health;
pub mod init;
pub mod marked;
pub mod message;
pub mod node;
pub mod parking;
pub mod parser;
pub mod perf;
pub mod ring;
pub mod rows;
pub mod run_pool;
pub mod send_request;
pub mod server;
pub mod threads;
pub mod tls;
pub mod websocket;

/// The WebSocket library, for a client of this server's streams.
pub use tokio_tungstenite::tungstenite;

use handle_request::{proxy_service, HttpConfig};
use node::{job_queue, JobQueue, Logger, Node, NodeExecutor};
use psibase::{AccountNumber, Action, HostConfigRow, MethodNumber};
use psinode_native::block_context::BlockContext;
use psinode_native::db::WriterPtr;
use psinode_native::run_queue::exec_async_action;
use psinode_native::system_context::SystemContext;
use server::{ListenSpec, Server, ServerConfig, TlsAcceptor};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// One request that was answered: the attributes of the C++ record
/// "Handled HTTP request" (`http_session_base.cpp`).
pub struct RequestLog<'a> {
    /// `RequestMethod`
    pub method: &'a str,
    /// `RequestHost`: the `Host` header.
    pub host: &'a str,
    /// `RequestTarget`: the target with the value of every query parameter
    /// replaced by `*` (C++ `loggable_target`).
    pub target: &'a str,
    /// `ResponseStatus`
    pub status: u16,
    /// `ResponseBytes`: the size of the body. `None` for a `101`.
    pub bytes: Option<u64>,
    /// `ResponseTime`, microseconds: from the request being read to its
    /// reply being ready. `None` for a native endpoint (the C++ sets it
    /// where a service's reply is taken).
    pub micros: Option<u64>,
    /// `RemoteEndpoint`; empty for a local socket.
    pub endpoint: &'a str,
}

/// What is told of every request that was answered (any thread).
pub type RequestLogger = Box<dyn Fn(&RequestLog<'_>) + Send + Sync>;

static REQUEST_LOGGER: std::sync::OnceLock<RequestLogger> = std::sync::OnceLock::new();

/// Sets what is told of every answered request. Once per process; a second
/// call is ignored.
pub fn set_request_logger(logger: RequestLogger) {
    let _ = REQUEST_LOGGER.set(logger);
}

pub(crate) fn request_logger() -> Option<&'static RequestLogger> {
    REQUEST_LOGGER.get()
}

/// C++ `loggable_target`: the names of the query parameters are kept, their
/// values (which may be secrets) are not.
pub fn loggable_target(target: &str) -> String {
    let Some((path, query)) = target.split_once('?') else {
        return target.to_string();
    };
    let mut result = String::with_capacity(target.len());
    result.push_str(path);
    result.push('?');
    let mut first = true;
    let mut rest = query;
    while !rest.is_empty() {
        let (pair, next) = match rest.split_once('&') {
            Some((pair, next)) => (pair, next),
            None => (rest, ""),
        };
        if !first {
            result.push('&');
        }
        first = false;
        match pair.split_once('=') {
            Some((name, _)) => {
                result.push_str(name);
                result.push_str("=*");
            }
            None => result.push_str(pair),
        }
        rest = next;
    }
    result
}

#[cfg(test)]
mod request_log_tests {
    use super::loggable_target;

    #[test]
    fn query_values_are_not_logged() {
        assert_eq!(loggable_target("/a/b"), "/a/b");
        assert_eq!(loggable_target("/a?"), "/a?");
        assert_eq!(loggable_target("/a?x=1&y&z=secret=2"), "/a?x=*&y&z=*");
        assert_eq!(
            loggable_target("/push_transaction?wait_for=final"),
            "/push_transaction?wait_for=*"
        );
    }
}

/// What a node needs before it serves, besides the database.
pub struct Options {
    pub http: HttpConfig,
    /// The row a service reads the node's configuration from
    /// (`HostConfigRow`, `main.cpp:1724-1742`).
    pub host_config: HostConfigRow,
    /// Where the packages of the node-local services are
    /// (`<prefix>/share/psibase/packages`), and which one to install into
    /// a database that has no local services (`--database-template`,
    /// `XDefault`). `None`: the database is used as it is.
    pub local_packages: Option<(PathBuf, String)>,
    pub logger: Logger,
}

/// A node that serves HTTP: the state of the execution thread, its queue,
/// and the listeners.
pub struct Serving {
    pub node: Rc<Node>,
    pub queue: JobQueue,
    pub executor: NodeExecutor,
    pub server: Server,
}

/// The node-side setup of `psinode`'s `run` between opening the database
/// and the HTTP server (`main.cpp:1716-1749`): the socket set and the log
/// socket, the watchdog, the database callbacks, the environment and host
/// configuration rows, and the node-local services of a new database.
/// Must be called on the thread that owns the database.
///
/// A node that has blocks to apply before it serves applies them after
/// this (the services' callbacks need the local services) and before
/// [`start`].
pub fn prepare(
    system: Rc<SystemContext>,
    writer: WriterPtr,
    options: Options,
) -> Result<Rc<Node>, String> {
    let node = Node::new(
        system,
        writer,
        options.http,
        &options.host_config,
        options.logger,
    )?;
    // If this is a new database, initialize subjective services
    if let Some((packages, template)) = &options.local_packages {
        init::initialize_database(&node, packages, template)?;
    }
    Ok(node)
}

/// `x-http::startSession`, then the listeners (`main.cpp:2356-2393`). The
/// caller then runs `serving.node.run(serving.queue)` on this thread.
pub fn start(
    node: Rc<Node>,
    listen: Vec<ListenSpec>,
    tls: Option<Arc<dyn TlsAcceptor>>,
    threads: threads::ThreadsConfig,
) -> Result<Serving, String> {
    let pool_threads = threads.clone();
    let (executor, queue) = job_queue();
    // Before anything opens a socket here that a thread may be told of.
    node.attach_router(&threads.router, Arc::new(executor.clone()))?;
    start_session(&node)?;
    let mut server = Server::start(
        ServerConfig {
            listen,
            limits: node.config.limits.clone(),
            tls,
            threads,
        },
        Arc::new(executor.clone()),
    )?;
    node.set_reply_ports(server.take_node_ports());
    node.set_client(server.client());
    node.set_threads_status(server.status.clone());
    start_run_pool(
        &node,
        &pool_threads,
        server.clock(),
        Arc::new(executor.clone()),
        server.status.clone(),
    )?;
    if let Some(health) = &node.config.health {
        health.attach(server.status.clone(), Arc::new(executor.clone()));
    }
    node.attach_marked_outlet(Arc::new(executor.clone()));
    node.config.status.borrow_mut().startup = false;
    Ok(Serving {
        node,
        queue,
        executor,
        server,
    })
}

/// [`start`] for a caller whose own loop is the execution thread: the
/// listeners post their jobs to `executor`, and the caller runs each job
/// with the node and calls [`node::Node::turn`] after it. (`start` is this
/// with the queue of [`node::Node::run`].)
pub fn start_on(
    node: &Rc<Node>,
    listen: Vec<ListenSpec>,
    tls: Option<Arc<dyn TlsAcceptor>>,
    executor: Arc<dyn node::Executor>,
    threads: threads::ThreadsConfig,
) -> Result<Server, String> {
    // Before anything opens a socket here that a thread may be told of.
    node.attach_router(&threads.router, executor.clone())?;
    start_session(node)?;
    let pool_threads = threads.clone();
    let mut server = Server::start(
        ServerConfig {
            listen,
            limits: node.config.limits.clone(),
            tls,
            threads,
        },
        executor.clone(),
    )?;
    node.set_reply_ports(server.take_node_ports());
    node.set_client(server.client());
    node.set_threads_status(server.status.clone());
    start_run_pool(
        node,
        &pool_threads,
        server.clock(),
        executor.clone(),
        server.status.clone(),
    )?;
    if let Some(health) = &node.config.health {
        health.attach(server.status.clone(), executor.clone());
    }
    node.attach_marked_outlet(executor);
    node.config.status.borrow_mut().startup = false;
    Ok(server)
}

/// The run queue's workers (`run_pool.rs`): as many as `service-threads`,
/// at most `run_pool::MAX_RUN_WORKERS` (the C++ `WasmThreadPool` has
/// `service-threads` of them). A caller that gave no shareable database
/// (`ThreadsConfig::local`) has no thread but the node thread executing
/// anything, as before. A pool that cannot start is the start's failure.
fn start_run_pool(
    node: &Rc<Node>,
    threads: &threads::ThreadsConfig,
    clock: Option<Arc<psinode_native::budget::BudgetClock>>,
    executor: Arc<dyn node::Executor>,
    status: Arc<threads::ThreadsStatus>,
) -> Result<(), String> {
    let (Some(local), Some(clock)) = (&threads.local, clock) else {
        return Ok(());
    };
    let service_threads = threads.service_threads.max(1);
    node.start_run_pool(run_pool::RunPoolConfig {
        threads: run_pool::run_workers(service_threads),
        local: local.clone(),
        usage: threads.usage.clone(),
        limits: node.config.limits.clone(),
        clock,
        executor,
        router: threads.router.clone(),
        status: Some(status),
        // After the service threads' and the query workers' numbers.
        first_number: (service_threads + threads.query_workers + 1) as u32,
    })
}

/// [`prepare`], then [`start`]: given a system context (the shared
/// database handle and the module cache), a writer and a configuration,
/// serve HTTP on these listeners.
pub fn serve(
    system: Rc<SystemContext>,
    writer: WriterPtr,
    options: Options,
    listen: Vec<ListenSpec>,
    tls: Option<Arc<dyn TlsAcceptor>>,
    threads: threads::ThreadsConfig,
) -> Result<Serving, String> {
    start(prepare(system, writer, options)?, listen, tls, threads)
}

/// `x-http::startSession` (`main.cpp:2362-2376`): runs after all callbacks
/// are set up, before any request or queued action.
pub fn start_session(node: &Rc<Node>) -> Result<(), String> {
    let bc = BlockContext::new(
        &node.system,
        node.system.shared_database.get_head(),
        node.writer.clone(),
        true,
    )
    .map_err(|e| e.to_string())?;
    let action = Action {
        sender: AccountNumber::default(),
        service: proxy_service(),
        method: MethodNumber::from("startSession"),
        rawData: psio::to_pssz(&()),
    };
    let (_, result) = exec_async_action(&bc, action);
    node.drain_local();
    // The error as it is, with no prefix: the C++ node logs `e.what()`. When
    // a service refuses the start (x-admin on a node that listens on TCP
    // with no passkey and no way to enrol one, gofractally/psibase#2395)
    // this is "startSession failed: ..." and the node ends with status 1
    // before any listener is opened. (A service's abort is its bytes
    // alone, and which service below x-http it was is not the node's to
    // say.)
    result.map_err(|e| format!("startSession failed: {e}"))
}
