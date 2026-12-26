//! `http.cpp`, `http_session_base.{hpp,cpp}`, `http_session.hpp`, the
//! `tcp_` / `unix_` / `tls_http_session`s: listeners and connections.
//!
//! # Threads (plan T32, phase 2; the C++ has four HTTP threads)
//!
//! `service-threads` **service threads**, each with a current-thread tokio
//! runtime of its own and the connections it was given, for their whole
//! life. A connection is one task of its thread. A request is executed
//! * **on the thread that owns the connection**, if the thread can execute
//!   ([`crate::threads::LocalExec`]) and the request is not known to be
//!   the node thread's: within the inline budget, or within the client's
//!   hint if that is smaller;
//! * **on a query worker** ([`crate::threads::worker`]) if the client's
//!   hint is larger than the inline budget, or if the query was cut off at
//!   the inline budget, gave no hint, and nothing of it had left the thread
//!   (a restart; `threads.rs` says when a run can no longer be given up);
//! * **on the node thread** (the [`Executor`]) if it is a native endpoint
//!   or an upgrade to a WebSocket: decided by the request, before it runs.
//!   No run that began on one thread is finished on another.
//!
//! A query that names a block to be answered at or after
//! (`Psibase-At-Least-Block`, gofractally/psibase#2425) and finds the
//! published head behind it waits first, parked in its thread's list
//! ([`crate::parking`]); it runs, as above, when the block is published or
//! its wait ends.
//!
//! Every hand-over is bounded: a ring per pair of threads to the workers
//! and back ([`crate::ring`]), a ring from the node thread back, and a
//! count of what a service thread has with the node thread. A full queue
//! is a `503`; nothing grows.
//!
//! # A service thread's loop
//!
//! The thread's root future ([`Svc::dispatch`]) takes what other threads
//! put into its rings: accepted connections, replies of the node thread
//! and of the workers. It is woken through an `AtomicWaker` (no lock: the
//! root future of a current-thread runtime is woken with a flag and an
//! unpark of the driver). After every query it runs inline the thread
//! looks at its rings again, so the longest it is away from them is one
//! inline run (`ThreadStats::max_exec_ns`).
//!
//! Each connection has an entry in the thread's table ([`Conns`]): its
//! waker, its idle deadline, the reply it is waiting for. The deadlines
//! are looked at by the thread's one timer every [`TICK`]: a request does
//! not touch tokio's timer wheel, and a connection that waits holds no
//! buffer (its read buffer is the thread's pool's until bytes arrive).
//!
//! # One connection (`http_session_base`)
//!
//! * Requests are read with the limits of [`crate::parser`]. A request
//!   that is refused is not answered: the connection is closed, as the
//!   C++ does on a parser error.
//! * One request at a time: the next is read (or taken from the buffer, if
//!   the client pipelined) when the reply to this one has been written.
//!   The C++ pauses reading while a service holds the request
//!   (`pause_read`) and queues at most 8 replies it writes itself; the
//!   order of replies on the wire is the same.
//! * The idle timer (`start_socket_timer`): from the accept, and again
//!   from the end of every reply, the client has `idle_timeout` to begin
//!   its next request, and from the request's first bytes the same time
//!   again to get it in, whole. The timer does not run while a request is
//!   being served, and it runs again for the writing of the reply, from
//!   the start with each part of it that is written. When it
//!   fires (up to [`TICK`] late) the socket is looked at once more (with a
//!   system call: `bytes_waiting`): a connection with nothing in it is
//!   closed without a reply; a request that arrived while the timer fired
//!   is served. (The C++ closes at the
//!   timer whatever has arrived.) A negative timeout is no timer.
//! * `Connection: close` (or HTTP/1.0 without keep-alive, or a node that
//!   is shutting down) closes after the reply: shutdown of both
//!   directions, then close.
//! * A `101` hands the connection to [`websocket_session`]. WebSockets
//!   stay with the node thread in this phase: the connection is read and
//!   written by the service thread that accepted it, and every message is
//!   a job for the node thread, as before.
//!
//! # Listeners (`listener`, `make_listener`)
//!
//! TCP with `SO_REUSEADDR`; a unix socket whose path is probed first: in
//! use, it is left alone and the listener fails; stale, it is removed.
//! TLS is a trait ([`TlsAcceptor`]); [`crate::tls::Acceptor`] fills it with
//! rustls.
//!
//! Who accepts: on Linux each service thread has a listener of its own on
//! every TCP address (`SO_REUSEPORT`: the kernel spreads connections over
//! them). Elsewhere (macOS and the BSDs do not balance over `SO_REUSEPORT`
//! sockets), for unix sockets everywhere, and when a second bind is
//! refused, one acceptor thread accepts and hands the descriptors to the
//! service threads in turn through a ring per thread; a thread whose ring
//! is full is skipped, and a connection no thread has room for is closed.
//!
//! # The transport
//!
//! A connection is a [`BoxStream`] (bytes in order, both ways) and a
//! [`Peer`]; nothing above this file knows about TCP. A transport with
//! several streams per connection (QUIC) gives each request stream to
//! [`session`] as a `BoxStream` of its own, with the same thread table,
//! budgets and queues; it is not implemented.

use crate::handle_request::{handle_request, Limits, Outcome};
use crate::message::{Peer, Request};
use crate::node::Executor;
use crate::parking::{self, ParkingList, Release, Wish};
use crate::parser;
use crate::ring::{ring, Consumer, Producer};
use crate::threads::{
    budget_hint, bump, busy_reply, drop_one, is_node_request, timeout_reply, worker, worker_limit,
    LocalExec, Ran, RanSend, ThreadShared, ThreadStats, ThreadsConfig, ThreadsStatus, WorkDone,
    WorkItem, WorkerArgs, WorkerPort, WorkerShared,
};
use crate::websocket::{self, WsCommand, WsLink};
use futures_util::task::AtomicWaker;
use futures_util::{SinkExt, StreamExt};
use psibase::{
    IPV4Address, IPV4Endpoint, IPV6Address, IPV6Endpoint, LocalEndpoint, SocketEndpoint,
};
use psinode_native::budget::BudgetClock;
use psinode_native::usage::UsageField;
use psinode_native::usage_meter::{UsageConnection, UsageHandle, UsageMeter};
use std::cell::{Cell, RefCell};
use std::future::{poll_fn, Future};
use std::net::SocketAddr;
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Message, Role, WebSocketConfig};
use tokio_tungstenite::WebSocketStream;

pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> AsyncStream for T {}
pub type BoxStream = Box<dyn AsyncStream>;

/// The server side of TLS. [`crate::tls::Acceptor`] is the node's (rustls);
/// a test may give another.
pub trait TlsAcceptor: Send + Sync {
    fn accept(
        &self,
        stream: tokio::net::TcpStream,
    ) -> Pin<Box<dyn Future<Output = std::io::Result<BoxStream>> + Send + '_>>;
}

/// C++ `listen_spec`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenSpec {
    /// `tcp_listen_spec<false>`
    Tcp(SocketAddr),
    /// `tcp_listen_spec<true>`
    Tls(SocketAddr),
    /// `local_listen_spec`
    Local(PathBuf),
}

/// One counter of the server: the sum of what each service thread counted
/// in its own block ([`ThreadStats`]).
pub struct Counter {
    status: Arc<ThreadsStatus>,
    field: fn(&ThreadStats) -> &AtomicU64,
    /// Counted outside the service threads (outgoing connections, which
    /// the node thread starts).
    extra: Option<Arc<AtomicU64>>,
}

impl Counter {
    pub fn load(&self, _: Ordering) -> u64 {
        self.status
            .sum(self.field)
            .wrapping_add(self.extra.as_ref().map_or(0, |e| e.load(Ordering::Relaxed)))
    }
}

/// Counters for tests and metrics.
pub struct ServerStats {
    pub accepted: Counter,
    pub open: Counter,
    pub requests: Counter,
    pub refused: Counter,
    pub idle_closed: Counter,
}

pub struct ServerConfig {
    pub listen: Vec<ListenSpec>,
    pub limits: Arc<Limits>,
    pub tls: Option<Arc<dyn TlsAcceptor>>,
    pub threads: ThreadsConfig,
}

/// What a listener is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bound {
    Tcp(SocketAddr),
    Local(PathBuf),
}

enum Listener {
    Tcp(std::net::TcpListener, bool),
    Local(std::os::unix::net::UnixListener, PathBuf),
}

/// A connection the acceptor hands to a service thread.
enum Accepted {
    Tcp(std::net::TcpStream, SocketAddr, bool),
    Local(std::os::unix::net::UnixStream, Vec<u8>),
}

/// A reply of the node thread for a connection of a service thread.
/// `None`: the node dropped the request; the connection is closed.
pub(crate) type NodeReply = (u64, Option<Outcome>);

/// The node thread's end of the ring back to one service thread.
pub struct NodePort {
    pub(crate) to: Producer<NodeReply>,
    pub(crate) thread: Arc<ThreadShared>,
}

pub struct Server {
    threads: Vec<std::thread::JoinHandle<()>>,
    workers: Vec<std::thread::JoinHandle<()>>,
    acceptor: Option<std::thread::JoinHandle<()>>,
    /// The first service thread's runtime and what its connections share:
    /// outgoing connections (`send_request`) run there.
    client: Client,
    stop: watch::Sender<u8>,
    shared: Arc<Shared>,
    worker_stop: Arc<AtomicBool>,
    pub bound: Vec<Bound>,
    pub stats: Arc<ServerStats>,
    /// Every thread's counters (`/native/admin/rs/threads`).
    pub status: Arc<ThreadsStatus>,
    local_paths: Vec<PathBuf>,
    node_ports: Option<Vec<NodePort>>,
    /// Dropped (and its thread joined) after the threads that use it.
    _clock: Option<Arc<BudgetClock>>,
}

const RUNNING: u8 = 0;
/// Listeners closed; connections finish what they have (C++
/// `async_close`).
const CLOSING: u8 = 1;
/// The time connections had to finish is over: a request that is still
/// held (it waits for something a service was to tell it) is answered by
/// the node (`Socket::end_wait`), and has a moment to be written.
const ENDING: u8 = 2;
const STOPPED: u8 = 3;

/// How often a service thread looks at its connections' idle deadlines.
pub const TICK: Duration = Duration::from_millis(50);
/// What a connection reads into at a time.
const READ_CHUNK: usize = 16384;
/// What must arrive of a request within `http-timeout` for the request to
/// get that time again: more than any head (so a head has the time once,
/// whatever it trickles), and little for a body on the slowest line that
/// is worth waiting for (16 KiB a second at the default 4 s).
const MIN_PROGRESS: usize = 65536;
/// Buffers a thread keeps for its connections, and the largest it keeps.
const POOL_BUFFERS: usize = 64;
const POOL_BUFFER_MAX: usize = 4 * READ_CHUNK;
/// Connections the acceptor may have waiting at one service thread.
const ACCEPT_RING: usize = 1024;

fn bind_tcp(addr: SocketAddr) -> std::io::Result<std::net::TcpListener> {
    // tokio's TcpSocket sets SO_REUSEADDR the way Asio's
    // `reuse_address(true)` does; std's bind does on unix too.
    let listener = std::net::TcpListener::bind(addr)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// One more listener on `addr`, beside others bound the same way
/// (`SO_REUSEPORT`). Needs a runtime to be entered.
fn bind_tcp_shared(addr: SocketAddr) -> std::io::Result<std::net::TcpListener> {
    let socket = match addr {
        SocketAddr::V4(_) => tokio::net::TcpSocket::new_v4()?,
        SocketAddr::V6(_) => tokio::net::TcpSocket::new_v6()?,
    };
    socket.set_reuseaddr(true)?;
    socket.set_reuseport(true)?;
    socket.bind(addr)?;
    socket.listen(1024)?.into_std()
}

fn bind_local(path: &PathBuf) -> std::io::Result<std::os::unix::net::UnixListener> {
    use std::io::{Error, ErrorKind};
    // take a sniff and see if anything is already listening at the given
    // socket path, or if the socket path exists but nothing is listening
    match std::os::unix::net::UnixStream::connect(path) {
        // looks like a service is already running on that socket, don't
        // touch it... fail out
        Ok(_) => {
            return Err(Error::new(
                ErrorKind::AddrInUse,
                "http unix socket is in use",
            ))
        }
        // socket exists but no one home, go ahead and remove it
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            let _ = std::fs::remove_file(path);
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(Error::new(
                e.kind(),
                format!("unexpected failure when probing existing http unix socket: {e}"),
            ))
        }
    }
    let listener = std::os::unix::net::UnixListener::bind(path)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Whether every service thread gets a listener of its own on a TCP
/// address. `PSINODE_HTTP_REUSEPORT` (1 or 0) overrides the platform's
/// answer, for tests.
fn listener_per_thread() -> bool {
    match std::env::var("PSINODE_HTTP_REUSEPORT").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => cfg!(target_os = "linux"),
    }
}

/// What one service thread is started with.
struct ThreadStart {
    runtime: tokio::runtime::Runtime,
    me: Arc<ThreadShared>,
    shared: Arc<Shared>,
    accept: Consumer<Accepted>,
    from_node: Consumer<NodeReply>,
    to_workers: Vec<(Producer<WorkItem>, Arc<WorkerShared>)>,
    from_workers: Vec<Consumer<WorkDone>>,
    listeners: Vec<(std::net::TcpListener, bool)>,
    clock: Option<Arc<BudgetClock>>,
}

impl Server {
    /// Binds every listener and starts serving. Fails if none could be
    /// bound (`server_impl::start`); `Err` carries the reasons.
    pub fn start(config: ServerConfig, executor: Arc<dyn Executor>) -> Result<Server, String> {
        let mut threads_config = config.threads.clone();
        threads_config.service_threads = threads_config.service_threads.max(1);
        if threads_config.local.is_none() {
            threads_config.query_workers = 0;
        }
        let n = threads_config.service_threads;
        let w = threads_config.query_workers;
        // Every thread that executes holds a session of the store and a
        // reader slot of each published value.
        if threads_config.local.is_some() {
            crate::threads::check_slots(n, w)?;
        }
        let mut runtimes = Vec::new();
        for _ in 0..n {
            runtimes.push(
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())?,
            );
        }
        let per_thread = n > 1 && listener_per_thread();
        let mut listeners = Vec::new();
        let mut thread_listeners: Vec<Vec<(std::net::TcpListener, bool)>> =
            (0..n).map(|_| Vec::new()).collect();
        let mut bound = Vec::new();
        let mut local_paths = Vec::new();
        let mut errors = Vec::new();
        for spec in &config.listen {
            match spec {
                ListenSpec::Tcp(addr) | ListenSpec::Tls(addr) => {
                    let secure = matches!(spec, ListenSpec::Tls(_));
                    if secure && config.tls.is_none() {
                        errors.push(format!("{addr}: no TLS acceptor was given"));
                        continue;
                    }
                    if per_thread {
                        // The first bind decides the port (it may be 0) and
                        // the error; the others join it.
                        let _guard = runtimes[0].enter();
                        match bind_tcp_shared(*addr) {
                            Ok(first) => {
                                let actual = first.local_addr().unwrap_or(*addr);
                                bound.push(Bound::Tcp(actual));
                                thread_listeners[0].push((first, secure));
                                for listeners in thread_listeners.iter_mut().skip(1) {
                                    match bind_tcp_shared(actual) {
                                        Ok(l) => listeners.push((l, secure)),
                                        Err(e) => errors.push(format!(
                                            "unable to open listen socket {actual}: {e}"
                                        )),
                                    }
                                }
                            }
                            Err(e) => {
                                errors.push(format!("unable to open listen socket {addr}: {e}"))
                            }
                        }
                        continue;
                    }
                    match bind_tcp(*addr) {
                        Ok(l) => {
                            bound.push(Bound::Tcp(l.local_addr().unwrap_or(*addr)));
                            listeners.push(Listener::Tcp(l, secure));
                        }
                        Err(e) => errors.push(format!("unable to open listen socket {addr}: {e}")),
                    }
                }
                ListenSpec::Local(path) => match bind_local(path) {
                    Ok(l) => {
                        bound.push(Bound::Local(path.clone()));
                        local_paths.push(path.clone());
                        listeners.push(Listener::Local(l, path.clone()));
                    }
                    Err(e) => errors.push(format!("{}: {e}", path.display())),
                },
            }
        }
        if bound.is_empty() {
            return Err(if errors.is_empty() {
                "no listener".to_string()
            } else {
                errors.join("; ")
            });
        }

        let service: Vec<Arc<ThreadShared>> = (0..n)
            .map(|index| {
                Arc::new(ThreadShared {
                    index,
                    waker: AtomicWaker::new(),
                    stats: ThreadStats::default(),
                    budget: OnceLock::new(),
                })
            })
            .collect();
        let workers_shared: Vec<Arc<WorkerShared>> =
            (0..w).map(|i| Arc::new(WorkerShared::new(i))).collect();
        let status = Arc::new(ThreadsStatus {
            service: service.clone(),
            workers: workers_shared.clone(),
            run: std::sync::OnceLock::new(),
            config: threads_config.clone(),
        });
        let clients_open = Arc::new(AtomicU64::new(0));
        let counter =
            |field: fn(&ThreadStats) -> &AtomicU64, extra: Option<Arc<AtomicU64>>| Counter {
                status: status.clone(),
                field,
                extra,
            };
        let stats = Arc::new(ServerStats {
            accepted: counter(|s| &s.accepted, None),
            open: counter(|s| &s.open, Some(clients_open.clone())),
            requests: counter(|s| &s.requests, None),
            refused: counter(|s| &s.refused, None),
            idle_closed: counter(|s| &s.idle_closed, None),
        });
        let (stop, stop_rx) = watch::channel(RUNNING);
        let shared = Arc::new(Shared {
            limits: config.limits.clone(),
            tls: config.tls.clone(),
            executor: executor.clone(),
            clients_open,
            stop: stop_rx,
            stop_flag: AtomicU8::new(RUNNING),
            threads: service.clone(),
            config: threads_config.clone(),
            accept_dropped: AtomicU64::new(0),
            sessions: Arc::new(parking::Sessions::default()),
        });
        let clock = threads_config
            .local
            .as_ref()
            .map(|_| Arc::new(BudgetClock::new(threads_config.clock_tick())));
        let client = Client {
            runtime: runtimes[0].handle().clone(),
            shared: shared.clone(),
        };

        // The rings. Each has one producer thread and one consumer thread.
        let mut accept_tx = Vec::new();
        let mut node_ports = Vec::new();
        let mut starts = Vec::new();
        let mut worker_ports: Vec<Vec<WorkerPort>> = (0..w).map(|_| Vec::new()).collect();
        for ((runtime, me), listeners) in runtimes.into_iter().zip(&service).zip(thread_listeners) {
            let (atx, arx) = ring::<Accepted>(ACCEPT_RING);
            accept_tx.push((atx, me.clone()));
            let (ntx, nrx) = ring::<NodeReply>(threads_config.node_queue.max(1));
            node_ports.push(NodePort {
                to: ntx,
                thread: me.clone(),
            });
            let mut to_workers = Vec::new();
            let mut from_workers = Vec::new();
            for (ports, worker) in worker_ports.iter_mut().zip(&workers_shared) {
                let (wtx, wrx) = ring::<WorkItem>(threads_config.worker_queue.max(1));
                let (dtx, drx) = ring::<WorkDone>(threads_config.worker_queue.max(1));
                to_workers.push((wtx, worker.clone()));
                from_workers.push(drx);
                ports.push(WorkerPort {
                    from: wrx,
                    to: dtx,
                    thread: me.clone(),
                });
            }
            starts.push(ThreadStart {
                runtime,
                me: me.clone(),
                shared: shared.clone(),
                accept: arx,
                from_node: nrx,
                to_workers,
                from_workers,
                listeners,
                clock: clock.clone(),
            });
        }

        let mut threads = Vec::new();
        for start in starts {
            let name = format!("http-{}", start.me.index);
            threads.push(
                std::thread::Builder::new()
                    .name(name)
                    .spawn(move || service_thread(start))
                    .map_err(|e| e.to_string())?,
            );
        }
        let worker_stop = Arc::new(AtomicBool::new(false));
        let mut workers = Vec::new();
        if let (Some(local), Some(clock)) = (&threads_config.local, &clock) {
            for (ports, worker_shared) in worker_ports.into_iter().zip(&workers_shared) {
                let args = WorkerArgs {
                    shared: worker_shared.clone(),
                    ports,
                    local: local.clone(),
                    usage: threads_config.usage.clone(),
                    limits: config.limits.clone(),
                    clock: clock.clone(),
                    number: (n + worker_shared.index + 1) as u32,
                    stop: worker_stop.clone(),
                    to_node: executor.clone(),
                    router: threads_config.router.clone(),
                };
                workers.push(
                    std::thread::Builder::new()
                        .name(format!("query-{}", worker_shared.index))
                        .spawn(move || worker(args))
                        .map_err(|e| e.to_string())?,
                );
            }
        }
        let acceptor = if listeners.is_empty() {
            None
        } else {
            let shared = shared.clone();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            Some(
                std::thread::Builder::new()
                    .name("http-accept".into())
                    .spawn(move || runtime.block_on(accept(listeners, accept_tx, shared)))
                    .map_err(|e| e.to_string())?,
            )
        };
        Ok(Server {
            threads,
            workers,
            acceptor,
            client,
            stop,
            shared,
            worker_stop,
            bound,
            stats,
            status,
            local_paths,
            node_ports: Some(node_ports),
            _clock: clock,
        })
    }

    /// The budget clock of the server's threads, where they execute
    /// (`ThreadsConfig::local`): the run queue's workers use it too.
    pub fn clock(&self) -> Option<Arc<BudgetClock>> {
        self._clock.clone()
    }

    /// The node thread's ends of the rings back to the service threads:
    /// for [`crate::node::Node::set_reply_ports`], once.
    pub fn take_node_ports(&mut self) -> Vec<NodePort> {
        self.node_ports.take().unwrap_or_default()
    }

    /// The way onto the I/O thread for outgoing connections (C++
    /// `server_service::get_connector`).
    pub fn client(&self) -> Client {
        self.client.clone()
    }

    fn set_stop(&self, state: u8) {
        self.shared.stop_flag.fetch_max(state, Ordering::SeqCst);
        self.stop.send_if_modified(|current| {
            let changed = *current < state;
            if changed {
                *current = state;
            }
            changed
        });
        for thread in &self.shared.threads {
            thread.waker.wake();
        }
    }

    /// C++ `server_service::async_close`: no new connections; a connection
    /// ends when it has written what it owes.
    pub fn close_listeners(&self) {
        self.set_stop(CLOSING);
    }

    /// Requests that are still held are answered by the node on every
    /// thread (`ENDING`). The caller ends its own thread's
    /// ([`crate::node::Node::end_waits`]) and gives them a moment.
    pub fn end_waits(&self) {
        self.set_stop(ENDING);
    }

    /// C++ `server_impl::stop`: every connection is dropped and the
    /// threads end.
    pub fn stop(&mut self) {
        self.set_stop(STOPPED);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        if let Some(acceptor) = self.acceptor.take() {
            let _ = acceptor.join();
        }
        self.worker_stop.store(true, Ordering::SeqCst);
        for worker in &self.status.workers {
            worker.unpark();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        for path in self.local_paths.drain(..) {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts outgoing connections on the server's first service thread.
#[derive(Clone)]
pub struct Client {
    runtime: tokio::runtime::Handle,
    shared: Arc<Shared>,
}

impl Client {
    /// Runs `connection` on the I/O thread. It is dropped, wherever it is,
    /// when the server stops.
    pub(crate) fn spawn<F, Fut>(&self, connection: F)
    where
        F: FnOnce(Arc<Shared>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        // Counted like an accepted connection while it is open.
        self.shared.clients_open.fetch_add(1, Ordering::Relaxed);
        let open = OpenGuard(self.shared.clients_open.clone());
        let connection = connection(self.shared.clone());
        self.runtime.spawn(async move {
            let _open = open;
            connection.await;
        });
    }
}

pub(crate) struct Shared {
    pub(crate) limits: Arc<Limits>,
    tls: Option<Arc<dyn TlsAcceptor>>,
    pub(crate) executor: Arc<dyn Executor>,
    /// Outgoing connections that are open (started by the node thread).
    clients_open: Arc<AtomicU64>,
    /// For WebSockets and outgoing connections, which wait on it. A
    /// connection that serves requests reads its thread's own copy of
    /// `stop_flag` instead (no lock).
    stop: watch::Receiver<u8>,
    stop_flag: AtomicU8,
    threads: Vec<Arc<ThreadShared>>,
    config: ThreadsConfig,
    /// Connections the acceptor closed because no thread had room
    /// (written by the acceptor only).
    accept_dropped: AtomicU64,
    /// How many requests each session has parked, on every service thread
    /// (`parking.rs`).
    sessions: Arc<parking::Sessions>,
}

#[cfg(test)]
impl Shared {
    /// What one connection needs when a test runs it by itself
    /// ([`websocket_session`] on a stream the test made): no listener, no
    /// service thread, no TLS. `executor` is given what the connection
    /// tells the node thread. The second value is the node's stop signal
    /// ([`Shared::close_listeners_for_test`]); the connection also closes
    /// when it is dropped.
    pub(crate) fn for_test(executor: Arc<dyn Executor>) -> (Arc<Shared>, watch::Sender<u8>) {
        let (stop, stop_rx) = watch::channel(RUNNING);
        let shared = Arc::new(Shared {
            limits: Arc::new(Limits {
                max_request_size: 0,
                idle_timeout_us: std::sync::atomic::AtomicI64::new(-1),
                shutdown: AtomicBool::new(false),
            }),
            tls: None,
            executor,
            clients_open: Arc::new(AtomicU64::new(0)),
            stop: stop_rx,
            stop_flag: AtomicU8::new(RUNNING),
            threads: Vec::new(),
            config: ThreadsConfig::default(),
            accept_dropped: AtomicU64::new(0),
            sessions: Arc::new(parking::Sessions::default()),
        });
        (shared, stop)
    }

    /// What `Server::close_listeners` tells every connection when the
    /// node stops: finish and close.
    pub(crate) fn close_listeners_for_test(stop: &watch::Sender<u8>) {
        let _ = stop.send(CLOSING);
    }
}

async fn stopped(stop: &mut watch::Receiver<u8>, at_least: u8) {
    loop {
        if *stop.borrow() >= at_least {
            return;
        }
        if stop.changed().await.is_err() {
            return;
        }
    }
}

pub(crate) fn tcp_endpoint(addr: SocketAddr) -> SocketEndpoint {
    match addr {
        SocketAddr::V4(a) => SocketEndpoint::IPV4Endpoint(IPV4Endpoint {
            address: IPV4Address {
                bytes: a.ip().octets(),
            },
            port: a.port(),
        }),
        SocketAddr::V6(a) => SocketEndpoint::IPV6Endpoint(IPV6Endpoint {
            address: IPV6Address {
                bytes: a.ip().octets(),
                zone: a.scope_id(),
            },
            port: a.port(),
        }),
    }
}

/// `SO_SNDBUF` / `SO_RCVBUF` as the node is configured (0: the system's),
/// and on a TCP connection `TCP_NODELAY`: the node writes a reply in
/// pieces (a TLS record at a time, a file a piece at a time), and with
/// Nagle's algorithm the last, short segment of each send buffer waits
/// for the peer's acknowledgement, which the peer delays: a 2 MB file
/// over https on loopback took 1.5 s, 64 KiB and then 40 ms, again and
/// again. (Not an option of a UNIX socket: the error is not looked at.)
fn set_buffers<S: std::os::fd::AsFd>(stream: &S, config: &ThreadsConfig) {
    let socket = socket2::SockRef::from(stream);
    let _ = socket.set_tcp_nodelay(true);
    if config.send_buffer != 0 {
        let _ = socket.set_send_buffer_size(config.send_buffer);
    }
    if config.recv_buffer != 0 {
        let _ = socket.set_recv_buffer_size(config.recv_buffer);
    }
}

/// The acceptor thread: accepts on every listener that is not a service
/// thread's own and hands each connection to a service thread.
async fn accept(
    listeners: Vec<Listener>,
    threads: Vec<(Producer<Accepted>, Arc<ThreadShared>)>,
    shared: Arc<Shared>,
) {
    let threads = Rc::new(threads);
    let next = Rc::new(Cell::new(0usize));
    // In turn; a thread whose ring is full is skipped.
    let hand_over = {
        let shared = shared.clone();
        move |threads: &[(Producer<Accepted>, Arc<ThreadShared>)],
              next: &Cell<usize>,
              mut accepted: Accepted| {
            for _ in 0..threads.len() {
                let at = next.get() % threads.len();
                next.set(at + 1);
                match threads[at].0.push(accepted) {
                    Ok(()) => {
                        threads[at].1.waker.wake();
                        return;
                    }
                    Err(back) => accepted = back,
                }
            }
            // No thread has room: the connection is closed (dropped).
            shared.accept_dropped.fetch_add(1, Ordering::Relaxed);
        }
    };
    let local = tokio::task::LocalSet::new();
    for listener in listeners {
        let shared = shared.clone();
        let threads = threads.clone();
        let next = next.clone();
        let hand_over = hand_over.clone();
        local.spawn_local(async move {
            let mut stop = shared.stop.clone();
            match listener {
                Listener::Tcp(l, secure) => {
                    let Ok(l) = tokio::net::TcpListener::from_std(l) else {
                        return;
                    };
                    loop {
                        tokio::select! {
                            _ = stopped(&mut stop, CLOSING) => break,
                            accepted = l.accept() => {
                                let Ok((stream, addr)) = accepted else {
                                    // (C++ `fail(logger, ec, "accept")`, and
                                    // accepts again.) Do not spin on a
                                    // persistent failure (EMFILE).
                                    tokio::time::sleep(Duration::from_millis(10)).await;
                                    continue;
                                };
                                let Ok(stream) = stream.into_std() else { continue };
                                set_buffers(&stream, &shared.config);
                                hand_over(&threads, &next, Accepted::Tcp(stream, addr, secure));
                            }
                        }
                    }
                }
                Listener::Local(l, path) => {
                    let Ok(l) = tokio::net::UnixListener::from_std(l) else {
                        return;
                    };
                    loop {
                        tokio::select! {
                            _ = stopped(&mut stop, CLOSING) => break,
                            accepted = l.accept() => {
                                let Ok((stream, addr)) = accepted else {
                                    tokio::time::sleep(Duration::from_millis(10)).await;
                                    continue;
                                };
                                // The peer of a socket that was never bound
                                // has no name.
                                let name = addr
                                    .as_pathname()
                                    .map(|p| {
                                        use std::os::unix::ffi::OsStrExt;
                                        p.as_os_str().as_bytes().to_vec()
                                    })
                                    .unwrap_or_default();
                                let Ok(stream) = stream.into_std() else { continue };
                                set_buffers(&stream, &shared.config);
                                hand_over(&threads, &next, Accepted::Local(stream, name));
                            }
                        }
                    }
                    drop(l);
                    let _ = std::fs::remove_file(path);
                }
            }
        });
    }
    let mut stop = shared.stop.clone();
    local.run_until(stopped(&mut stop, CLOSING)).await;
    // The listeners' tasks see the same state at their next poll and end
    // (a unix socket's path is removed there).
    local.await;
}

struct OpenGuard(Arc<AtomicU64>);
impl Drop for OpenGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Milliseconds on the monotonic clock, never 0.
fn now_ms() -> u64 {
    psinode_native::transaction_context::monotonic_nanos() / 1_000_000 + 1
}

/// The deadline `start_socket_timer` would set now (0: none).
fn idle_deadline(limits: &Limits) -> u64 {
    let usec = limits.idle_timeout_us.load(Ordering::Relaxed);
    if usec >= 0 {
        now_ms() + (usec as u64).div_ceil(1000)
    } else {
        0
    }
}

/// C++ `do_close`: shutdown of both directions, then close.
async fn graceful_close(mut stream: BoxStream) {
    let _ = stream.shutdown().await;
}

/// A request that is refused before it was read in whole, in words: the
/// reply, and the connection is closed (what is left of the request is not
/// read). A client that is still sending may not read it; one that does
/// (a browser, at the end of its upload or when its send fails) can say
/// what happened. The log has it in every case.
async fn refuse_unread(mut stream: BoxStream, status: u16, reason: &str, text: &str) {
    log::warn!(target: "http", "A request was refused before it was read: {status} {reason}: {text}");
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        text.len()
    );
    let written = async {
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(text.as_bytes()).await?;
        stream.flush().await
    };
    // (not for longer than a moment: the peer may not be reading)
    let _ = tokio::time::timeout(Duration::from_secs(2), written).await;
    let _ = tokio::time::timeout(Duration::from_secs(2), stream.shutdown()).await;
}

/// What a connection's entry in its thread's table receives.
enum Delivered {
    Node(Option<Outcome>),
    Worker(WorkDone),
    /// The wait of a parked request ended (`Svc::park_tick`).
    Released(Release),
}

struct Entry {
    generation: u32,
    used: bool,
    waker: Option<Waker>,
    /// The idle deadline passed.
    expired: bool,
    delivered: Option<Delivered>,
}

/// A service thread's connections. `deadlines` is beside the entries so
/// that the timer reads one dense array.
#[derive(Default)]
struct Conns {
    entries: Vec<Entry>,
    /// Milliseconds on the monotonic clock; 0: none.
    deadlines: Vec<u64>,
    free: Vec<u32>,
}

/// The state of one service thread. Lives on the thread.
struct Svc {
    shared: Arc<Shared>,
    me: Arc<ThreadShared>,
    exec: Option<LocalExec>,
    conns: RefCell<Conns>,
    /// The thread's reading of `Shared::stop_flag`.
    stop: Cell<u8>,
    accept: Consumer<Accepted>,
    from_node: Consumer<NodeReply>,
    to_workers: Vec<(Producer<WorkItem>, Arc<WorkerShared>)>,
    from_workers: Vec<Consumer<WorkDone>>,
    next_worker: Cell<usize>,
    /// Requests of this thread the node thread has not answered.
    node_in_flight: Cell<usize>,
    /// Read buffers no connection is using.
    pool: RefCell<Vec<Vec<u8>>>,
    /// The thread's own accept loops, to be told when listeners close.
    accept_wakers: RefCell<Vec<Option<Waker>>>,
    /// A run longer than this is counted as an overrun.
    overrun_ns: u64,
    /// The requests of this thread's connections that wait for a block
    /// (`parking.rs`), each as the token of its connection.
    parking: RefCell<ParkingList<u64>>,
    /// The version of the published head at the last look of
    /// [`Svc::park_tick`] (`u64::MAX`: look at the head whatever its
    /// version).
    park_seen: Cell<u64>,
    /// How long a parked request waits: a block interval and the margin.
    park_wait: Duration,
    /// This thread's handle of the database for replies sent from rows
    /// (`rows.rs`), when it has no executor whose handle it can use.
    rows_db: RefCell<Option<psinode_native::db::SharedDatabase>>,
    this: Weak<Svc>,
}

/// A parked request's record, for as long as its connection waits for it:
/// taken out of the list if the connection's task ends first.
struct Parked<'a> {
    svc: &'a Svc,
    ticket: u64,
    /// When the request arrived: its wait is counted from here.
    arrived: std::time::Instant,
}

impl Drop for Parked<'_> {
    fn drop(&mut self) {
        if let Ok(mut parking) = self.svc.parking.try_borrow_mut() {
            parking.cancel(self.ticket);
        }
    }
}

/// A connection's place in its thread's table, for as long as it lives.
struct Conn {
    svc: Rc<Svc>,
    id: u32,
}

impl Conn {
    fn new(svc: &Rc<Svc>) -> Conn {
        let mut conns = svc.conns.borrow_mut();
        let id = match conns.free.pop() {
            Some(id) => id,
            None => {
                conns.entries.push(Entry {
                    generation: 0,
                    used: false,
                    waker: None,
                    expired: false,
                    delivered: None,
                });
                conns.deadlines.push(0);
                (conns.entries.len() - 1) as u32
            }
        };
        conns.entries[id as usize].used = true;
        bump(&svc.me.stats.open, 1);
        Conn {
            svc: svc.clone(),
            id,
        }
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        let Ok(mut conns) = self.svc.conns.try_borrow_mut() else {
            return;
        };
        let entry = &mut conns.entries[self.id as usize];
        entry.generation = entry.generation.wrapping_add(1);
        entry.used = false;
        entry.waker = None;
        entry.expired = false;
        entry.delivered = None;
        conns.deadlines[self.id as usize] = 0;
        conns.free.push(self.id);
        drop_one(&self.svc.me.stats.open);
    }
}

enum Waited<T> {
    Done(T),
    /// The idle deadline passed.
    Expired,
    /// The listeners closed (only if asked to watch for it).
    Closing,
}

impl Svc {
    /// This thread's handle of the database, to read the rows of a reply.
    fn rows_db(
        &self,
        rows: &crate::rows::RowsBody,
    ) -> Result<psinode_native::db::SharedDatabase, String> {
        if let Some(exec) = &self.exec {
            return Ok(exec.node.system.shared_database.clone());
        }
        let mut kept = self.rows_db.borrow_mut();
        if kept.is_none() {
            let shared = rows
                .db
                .as_ref()
                .ok_or("a reply of rows without a database")?;
            *kept = Some(shared.attach().map_err(|e| e.to_string())?);
        }
        Ok(kept.clone().expect("set above"))
    }
    fn stats(&self) -> &ThreadStats {
        &self.me.stats
    }

    fn token(&self, id: u32) -> u64 {
        ((id as u64) << 32) | self.conns.borrow().entries[id as usize].generation as u64
    }

    fn set_deadline(&self, id: u32, deadline: u64) {
        let mut conns = self.conns.borrow_mut();
        conns.deadlines[id as usize] = deadline;
        conns.entries[id as usize].expired = false;
    }

    /// Polls `future` for connection `id` until it is done, the
    /// connection's deadline passes or (if `watch_closing`) the listeners
    /// close.
    async fn wait<F: Future>(&self, id: u32, watch_closing: bool, future: F) -> Waited<F::Output> {
        let mut future = std::pin::pin!(future);
        poll_fn(|cx| {
            {
                let mut conns = self.conns.borrow_mut();
                let entry = &mut conns.entries[id as usize];
                if entry.expired {
                    entry.expired = false;
                    return Poll::Ready(Waited::Expired);
                }
                if watch_closing && self.stop.get() >= CLOSING {
                    return Poll::Ready(Waited::Closing);
                }
                if !entry
                    .waker
                    .as_ref()
                    .is_some_and(|w| w.will_wake(cx.waker()))
                {
                    entry.waker = Some(cx.waker().clone());
                }
            }
            future.as_mut().poll(cx).map(Waited::Done)
        })
        .await
    }

    /// What another thread sent for connection `id`.
    async fn delivery(&self, id: u32) -> Delivered {
        poll_fn(|cx| {
            let mut conns = self.conns.borrow_mut();
            let entry = &mut conns.entries[id as usize];
            match entry.delivered.take() {
                Some(delivered) => Poll::Ready(delivered),
                None => {
                    if !entry
                        .waker
                        .as_ref()
                        .is_some_and(|w| w.will_wake(cx.waker()))
                    {
                        entry.waker = Some(cx.waker().clone());
                    }
                    Poll::Pending
                }
            }
        })
        .await
    }

    fn deliver(&self, token: u64, delivered: Delivered) {
        let (id, generation) = ((token >> 32) as usize, token as u32);
        let mut conns = self.conns.borrow_mut();
        // A connection that went away meanwhile: the reply is dropped.
        if let Some(entry) = conns.entries.get_mut(id) {
            if entry.used && entry.generation == generation {
                entry.delivered = Some(delivered);
                if let Some(waker) = &entry.waker {
                    waker.wake_by_ref();
                }
            }
        }
    }

    /// The thread's loop body: what other threads put into its rings, and
    /// the server's state. Called by the root future when it is woken and
    /// after every inline run.
    fn dispatch(&self) {
        let state = self.shared.stop_flag.load(Ordering::SeqCst);
        if state != self.stop.get() {
            let ending = self.stop.get() < ENDING && state >= ENDING;
            self.stop.set(state);
            if ending {
                if let Some(exec) = &self.exec {
                    exec.node.end_waits();
                }
            }
            for entry in &self.conns.borrow().entries {
                if let Some(waker) = &entry.waker {
                    waker.wake_by_ref();
                }
            }
            for waker in self.accept_wakers.borrow().iter().flatten() {
                waker.wake_by_ref();
            }
        }
        while let Some((token, outcome)) = self.from_node.pop() {
            self.node_in_flight
                .set(self.node_in_flight.get().saturating_sub(1));
            self.deliver(token, Delivered::Node(outcome));
        }
        for from in &self.from_workers {
            while let Some(done) = from.pop() {
                self.deliver(done.token, Delivered::Worker(done));
            }
        }
        // What services of other threads asked of this thread's sockets:
        // the answer to a request that waits here goes to its connection.
        if let Some(exec) = &self.exec {
            if exec.drain_foreign() != 0 {
                exec.mirror(self.stats());
            }
        }
        if state == RUNNING {
            while let Some(accepted) = self.accept.pop() {
                self.adopt(accepted);
            }
        } else {
            // Handed over while the listeners were closing: closed.
            while self.accept.pop().is_some() {}
        }
    }

    /// A connection the acceptor handed over becomes a task of this
    /// thread.
    fn adopt(&self, accepted: Accepted) {
        let Some(svc) = self.this.upgrade() else {
            return;
        };
        match accepted {
            Accepted::Tcp(stream, addr, secure) => {
                let Ok(stream) = tokio::net::TcpStream::from_std(stream) else {
                    return;
                };
                svc.clone().adopt_tcp(stream, addr, secure);
            }
            Accepted::Local(stream, name) => {
                let Ok(stream) = tokio::net::UnixStream::from_std(stream) else {
                    return;
                };
                let peer = Peer {
                    endpoint: Some(SocketEndpoint::LocalEndpoint(LocalEndpoint {
                        path: name.into(),
                    })),
                    secure: false,
                    usage: Default::default(),
                };
                let socket = Some(stream.as_raw_fd());
                tokio::task::spawn_local(session(svc, Box::new(stream), socket, peer));
            }
        }
    }

    fn adopt_tcp(self: Rc<Self>, stream: tokio::net::TcpStream, addr: SocketAddr, secure: bool) {
        let peer = Peer {
            endpoint: Some(tcp_endpoint(addr)),
            secure,
            usage: Default::default(),
        };
        // (Under TLS too: bytes waiting in the socket are a record of the
        // client's, a request's or its goodbye.)
        let socket = Some(stream.as_raw_fd());
        if secure {
            tokio::task::spawn_local(async move {
                let Some(tls) = self.shared.tls.clone() else {
                    return;
                };
                // The handshake has the idle time of a connection to
                // finish in: a client that connects and says nothing is
                // dropped like one that never sends a request. (The C++
                // session starts its timer after the handshake.)
                let usec = self.shared.limits.idle_timeout_us.load(Ordering::Relaxed);
                let stream = if usec >= 0 {
                    match tokio::time::timeout(
                        Duration::from_micros(usec as u64),
                        tls.accept(stream),
                    )
                    .await
                    {
                        Ok(Ok(stream)) => stream,
                        _ => return,
                    }
                } else {
                    let Ok(stream) = tls.accept(stream).await else {
                        return;
                    };
                    stream
                };
                session(self, stream, socket, peer).await;
            });
        } else {
            tokio::task::spawn_local(session(self, Box::new(stream), socket, peer));
        }
    }

    /// The thread's timer: connections whose idle deadline passed.
    fn tick(&self) {
        let now = now_ms();
        let mut conns = self.conns.borrow_mut();
        let conns = &mut *conns;
        for (deadline, entry) in conns.deadlines.iter_mut().zip(conns.entries.iter_mut()) {
            if *deadline != 0 && *deadline <= now {
                *deadline = 0;
                entry.expired = true;
                if let Some(waker) = &entry.waker {
                    waker.wake_by_ref();
                }
            }
        }
        if let Some(exec) = &self.exec {
            // Nothing ran since the last tick but one: let go of the head.
            exec.idle();
        }
    }

    fn take_buffer(&self) -> Vec<u8> {
        self.pool
            .borrow_mut()
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(READ_CHUNK))
    }

    /// A connection that has nothing in its buffer gives it back.
    fn give_back(&self, reader: &mut parser::Reader) {
        if reader.buffer_capacity() > self.shared.config.idle_buffer {
            if let Some(buffer) = reader.release_buffer() {
                let mut pool = self.pool.borrow_mut();
                if buffer.capacity() <= POOL_BUFFER_MAX && pool.len() < POOL_BUFFERS {
                    pool.push(buffer);
                }
            }
        }
    }

    /// Reads into the connection's buffer, which is the pool's until bytes
    /// arrive.
    fn poll_fill(
        &self,
        stream: &mut BoxStream,
        reader: &mut parser::Reader,
        cx: &mut Context<'_>,
    ) -> Poll<std::io::Result<usize>> {
        if reader.buffer_capacity() == 0 {
            reader.install_buffer(self.take_buffer());
        }
        let result = {
            let buffer = reader.buffer();
            if buffer.capacity() - buffer.len() < READ_CHUNK / 4 {
                buffer.reserve(READ_CHUNK);
            }
            let read = stream.read_buf(buffer);
            std::pin::pin!(read).poll(cx)
        };
        if result.is_pending() {
            self.give_back(reader);
        }
        result
    }

    /// Hands a query to a worker, or gives it back if every worker's ring
    /// is full. (The error is the query itself, moved, not copied: the
    /// caller answers `503` with it.)
    #[allow(clippy::result_large_err)]
    fn push_worker(&self, mut item: WorkItem) -> Result<(), WorkItem> {
        let n = self.to_workers.len();
        for _ in 0..n {
            let at = self.next_worker.get() % n;
            self.next_worker.set(at + 1);
            let (ring, worker) = &self.to_workers[at];
            match ring.push(item) {
                Ok(()) => {
                    worker.wake();
                    return Ok(());
                }
                Err(back) => item = back,
            }
        }
        Err(item)
    }

    /// The request goes to the node thread (a native endpoint, an upgrade
    /// to a WebSocket; every request of a server whose threads execute
    /// nothing). `None`: the connection is to be dropped.
    async fn to_node(&self, id: u32, request: Request, peer: &Peer) -> Option<Outcome> {
        if self.node_in_flight.get() >= self.shared.config.node_queue.max(1) {
            bump(&self.stats().busy, 1);
            return Some(Outcome::Response(busy_reply(
                &self.shared.limits,
                &request,
                peer,
            )));
        }
        self.node_in_flight.set(self.node_in_flight.get() + 1);
        let token = self.token(id);
        let thread = self.me.index;
        let job_peer = peer.clone();
        let posted = self.shared.executor.post(Box::new(move |node| {
            let reply = node.thread_reply(thread, token);
            handle_request(node, Rc::new(request), job_peer, reply);
        }));
        if !posted {
            return None;
        }
        match self.delivery(id).await {
            Delivered::Node(outcome) => outcome,
            Delivered::Worker(_) | Delivered::Released(_) => None,
        }
    }

    /// The request names a block to be answered at or after
    /// (gofractally/psibase#2425) and the published head is behind it: the
    /// request is parked in this thread's list, on no thread, until the
    /// block is published or its wait has ended ([`Svc::park_tick`]); its
    /// connection waits for that ([`Svc::released`]) and serves it then.
    /// `None`: it is served at once.
    fn park(&self, id: u32, request: &Request) -> Option<Parked<'_>> {
        let exec = self.exec.as_ref()?;
        // A request without the header: one look through its fields.
        parking::at_least_block(request)?;
        let arrived = std::time::Instant::now();
        let stats = self.stats();
        let (block, session) =
            match parking::wish(request, exec.head_block(), &self.shared.sessions) {
                Wish::Park { block, session } => (block, session),
                refused => {
                    match refused {
                        Wish::TooFar => bump(&stats.unparked_too_far, 1),
                        Wish::NoSession => bump(&stats.unparked_no_session, 1),
                        Wish::SessionLimit => bump(&stats.unparked_session_limit, 1),
                        _ => {}
                    }
                    return None;
                }
            };
        bump(&stats.parked, 1);
        let ticket = self.parking.borrow_mut().park(
            block,
            Some(session),
            arrived + self.park_wait,
            self.token(id),
        );
        // A head published since this request read it is seen by the next
        // look, whatever the version the last look saw; and the thread's
        // loop starts looking, if this is the first.
        self.park_seen.set(u64::MAX);
        self.me.waker.wake();
        Some(Parked {
            svc: self,
            ticket,
            arrived,
        })
    }

    /// Waits until the parked request of connection `id` is given back.
    /// How long it was parked, from its arrival.
    async fn released(&self, id: u32, parked: Parked<'_>) -> Duration {
        let stats = self.stats();
        match self.delivery(id).await {
            Delivered::Released(Release::AtBlock) => bump(&stats.parked_at_block, 1),
            Delivered::Released(Release::WaitEnded) => bump(&stats.parked_wait_ended, 1),
            // (Nothing else is sent to a connection that has no request
            // with another thread.)
            Delivered::Node(_) | Delivered::Worker(_) => {}
        }
        parked.arrived.elapsed()
    }

    /// The thread's look for its parked requests, every `parking::TICK`
    /// while it has any: those whose block is published by now and those
    /// whose wait has ended go back to their connections, which serve
    /// them. When no head was published since the last look this is one
    /// load of the head's version and a look at the nearest deadline.
    fn park_tick(&self) {
        let Some(exec) = &self.exec else {
            return;
        };
        let mut released: Vec<(u64, Release)> = Vec::new();
        {
            let mut parking = self.parking.borrow_mut();
            let version = exec.head_version();
            if version != self.park_seen.get() {
                self.park_seen.set(version);
                parking.published(exec.head_block(), |token| {
                    released.push((token, Release::AtBlock))
                });
            }
            parking.expired(std::time::Instant::now(), |token| {
                released.push((token, Release::WaitEnded))
            });
        }
        for (token, release) in released {
            self.deliver(token, Delivered::Released(release));
        }
    }

    /// Serves one request: here or on a worker (or on the node thread, if
    /// it is one of the node thread's: `is_node_request`).
    async fn serve(&self, id: u32, request: Request, peer: &Peer) -> Option<Outcome> {
        let limits = &self.shared.limits;
        let Some(exec) = &self.exec else {
            return self.to_node(id, request, peer).await;
        };
        if is_node_request(&request) {
            bump(&self.stats().to_node, 1);
            return self.to_node(id, request, peer).await;
        }
        let inline_budget = self.shared.config.inline_budget;
        let hint = budget_hint(&request);
        let mut request = request;
        // Without workers every query runs here, to its own limit.
        let alone = self.to_workers.is_empty();
        if alone || hint.is_none_or(|hint| hint <= inline_budget) {
            let shared_request = Rc::new(request);
            let started = std::time::Instant::now();
            let full = worker_limit(limits, hint);
            let ran = if alone {
                exec.run(shared_request.clone(), peer.clone(), full, full, true)
            } else {
                exec.run(
                    shared_request.clone(),
                    peer.clone(),
                    Some(hint.unwrap_or(inline_budget)),
                    full,
                    hint.is_some(),
                )
            };
            let ns = started.elapsed().as_nanos() as u64;
            let stats = self.stats();
            stats.ran(ns);
            if ns > self.overrun_ns {
                bump(&stats.overruns, 1);
            }
            exec.mirror(stats);
            // The service kept the request: its answer comes to this
            // thread as a message, from whichever run has it.
            if let Ran::Pending(slot) = &ran {
                let (token, this) = (self.token(id), self.this.clone());
                slot.on_reply(Box::new(move |outcome| {
                    if let Some(svc) = this.upgrade() {
                        svc.deliver(token, Delivered::Node(outcome));
                    }
                }));
            }
            // Back at the loop: what arrived while the query ran.
            self.dispatch();
            // The run's contexts are gone: the request is this task's
            // alone again.
            let unshare = |rc: Rc<Request>| Rc::try_unwrap(rc).unwrap_or_else(|rc| (*rc).clone());
            match ran {
                Ran::Reply(response) => return Some(Outcome::Response(response)),
                Ran::Pending(_) => {
                    drop(shared_request);
                    return match self.delivery(id).await {
                        Delivered::Node(outcome) => outcome,
                        Delivered::Worker(_) | Delivered::Released(_) => None,
                    };
                }
                Ran::Elsewhere => {
                    bump(&stats.module_misses, 1);
                    request = unshare(shared_request);
                }
                Ran::TimedOut {
                    produced,
                    restart: false,
                } => {
                    bump(&stats.timeouts, 1);
                    return Some(Outcome::Response(timeout_reply(
                        limits,
                        &shared_request,
                        peer,
                        produced,
                    )));
                }
                Ran::TimedOut { restart: true, .. } => {
                    // The inline budget passed and nothing of the run left
                    // this thread: the query may simply be a long one. It
                    // runs again, from the start, where long queries run.
                    bump(&stats.restarts, 1);
                    request = unshare(shared_request);
                }
            }
        }
        let item = WorkItem {
            token: self.token(id),
            req: request,
            peer: peer.clone(),
            limit: worker_limit(limits, hint),
        };
        if let Err(item) = self.push_worker(item) {
            bump(&self.stats().busy, 1);
            return Some(Outcome::Response(busy_reply(limits, &item.req, peer)));
        }
        bump(&self.stats().to_worker, 1);
        let Delivered::Worker(done) = self.delivery(id).await else {
            return None;
        };
        match done.ran {
            RanSend::Reply(response) => Some(Outcome::Response(response)),
            RanSend::TimedOut(produced) => {
                bump(&self.stats().timeouts, 1);
                let produced = produced.or_else(|| {
                    done.req
                        .as_ref()
                        .map(|req| timeout_reply(limits, req, peer, None))
                })?;
                Some(Outcome::Response(produced))
            }
            RanSend::Closed => None,
            RanSend::Failed => {
                // (Said in the log when the worker failed to start.)
                let req = done.req?;
                Some(Outcome::Response(
                    crate::handle_request::HttpReplyBuilder::detached(
                        limits.clone(),
                        &req,
                        peer.secure,
                    )
                    .error(
                        500,
                        "the query worker that had this request could not start",
                    ),
                ))
            }
        }
    }
}

/// One service thread.
fn service_thread(start: ThreadStart) {
    let ThreadStart {
        runtime,
        me,
        shared,
        accept,
        from_node,
        to_workers,
        from_workers,
        listeners,
        clock,
    } = start;
    let exec = match (&shared.config.local, &clock) {
        (Some(local), Some(clock)) => {
            // With workers, a module is loaded there and not here: this
            // thread is not away from its loop for a load.
            let loads_modules = to_workers.is_empty();
            let wake: Arc<dyn Fn() + Send + Sync> = {
                let me = me.clone();
                Arc::new(move || me.waker.wake())
            };
            match LocalExec::new(
                local,
                shared.config.usage.clone(),
                shared.limits.clone(),
                clock,
                me.index as u32 + 1,
                loads_modules,
                shared.executor.clone(),
                &shared.config.router,
                Some(wake),
            ) {
                Ok(exec) => {
                    let _ = me.budget.set(exec.budget().clone());
                    Some(exec)
                }
                Err(e) => {
                    // The thread serves all the same: through the node
                    // thread.
                    (local.logger)(
                        crate::node::Level::Error,
                        &format!(
                            "service thread {}: {e}; its requests go to the node thread",
                            me.index
                        ),
                    );
                    None
                }
            }
        }
        _ => None,
    };
    let config = &shared.config;
    let overrun_ns = (config.inline_budget + 2 * config.clock_tick()).as_nanos() as u64;
    let svc = Rc::new_cyclic(|this| Svc {
        shared: shared.clone(),
        me,
        exec,
        conns: RefCell::new(Conns::default()),
        stop: Cell::new(RUNNING),
        accept,
        from_node,
        to_workers,
        from_workers,
        next_worker: Cell::new(0),
        node_in_flight: Cell::new(0),
        pool: RefCell::new(Vec::new()),
        accept_wakers: RefCell::new(Vec::new()),
        overrun_ns,
        parking: RefCell::new(ParkingList::new(shared.sessions.clone())),
        park_seen: Cell::new(u64::MAX),
        park_wait: config.block_interval + parking::WAIT_MARGIN,
        rows_db: RefCell::new(None),
        this: this.clone(),
    });
    let local = tokio::task::LocalSet::new();
    local.block_on(&runtime, async {
        for (at, (listener, secure)) in listeners.into_iter().enumerate() {
            svc.accept_wakers.borrow_mut().push(None);
            tokio::task::spawn_local(accept_own(svc.clone(), at, listener, secure));
        }
        let mut timer = tokio::time::interval(TICK);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // Polled only while a request of this thread is parked: a thread
        // without one has no such timer running. (The first poll after a
        // pause is ready at once: a request that is parked is looked at
        // then.)
        let mut park_timer = tokio::time::interval(parking::TICK);
        park_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        poll_fn(|cx| {
            // First: whatever is pushed after this is seen by a wake.
            svc.me.waker.register(cx.waker());
            svc.dispatch();
            if svc.stop.get() == STOPPED {
                return Poll::Ready(());
            }
            while timer.poll_tick(cx).is_ready() {
                svc.tick();
            }
            while !svc.parking.borrow().is_empty() && park_timer.poll_tick(cx).is_ready() {
                svc.park_tick();
            }
            Poll::Pending
        })
        .await;
    });
    // Every connection of the thread is dropped with its tasks.
    drop(local);
    drop(runtime);
    if let Some(exec) = &svc.exec {
        exec.shutdown();
    }
}

/// A service thread's own listener (`SO_REUSEPORT`).
async fn accept_own(svc: Rc<Svc>, at: usize, listener: std::net::TcpListener, secure: bool) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    loop {
        let accepted = poll_fn(|cx| {
            if svc.stop.get() >= CLOSING {
                return Poll::Ready(None);
            }
            svc.accept_wakers.borrow_mut()[at] = Some(cx.waker().clone());
            listener.poll_accept(cx).map(Some)
        })
        .await;
        match accepted {
            None => return,
            Some(Ok((stream, addr))) => {
                set_buffers(&stream, &svc.shared.config);
                svc.clone().adopt_tcp(stream, addr, secure);
            }
            Some(Err(_)) => tokio::time::sleep(Duration::from_millis(10)).await,
        }
    }
}

fn same_record(kept: &Option<UsageHandle>, now: Option<&UsageHandle>) -> bool {
    match (kept, now) {
        (Some(kept), Some(now)) => Arc::ptr_eq(kept, now),
        (None, None) => true,
        _ => false,
    }
}

/// C++ `resolveUsage`: the record an unauthenticated request is charged
/// to: the client's address, kept with the connection. Forwarding headers
/// are looked at only if the transport peer is a trusted proxy, and
/// resolved again only when they differ from the last request's.
fn resolve_usage<'a>(
    meter: &UsageMeter,
    connection: &'a mut UsageConnection,
    endpoint: &Option<SocketEndpoint>,
    request: &Request,
) -> Option<&'a UsageHandle> {
    let trusted = connection.trusted(meter, || endpoint.clone());
    // Proxies send one or two of these; more than fit are not believed
    let mut forwarded: [(&str, &[u8]); 8] = [("", &[]); 8];
    let mut count = 0;
    if trusted {
        for field in &request.headers.0 {
            if field.name.eq_ignore_ascii_case("forwarded")
                || field.name.eq_ignore_ascii_case("x-forwarded-for")
            {
                if count == forwarded.len() {
                    count = 0;
                    break;
                }
                forwarded[count] = (field.name.as_str(), &field.value[..]);
                count += 1;
            }
        }
    }
    connection.record(meter, &forwarded[..count])
}

/// Whether bytes are waiting in a socket's receive buffer. A system call:
/// what tokio knows of a socket is as old as the thread's last look at its
/// events, and the idle timer needs to know what is there now.
fn bytes_waiting(socket: RawFd) -> bool {
    let mut byte = 0u8;
    // SAFETY: one byte is peeked into a byte of this frame; the caller
    // holds the stream that owns the descriptor.
    let n = unsafe {
        libc::recv(
            socket,
            (&mut byte as *mut u8).cast(),
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    n > 0
}

/// One connection. `socket`: the descriptor under `stream`, which owns it
/// (`None`: a stream that is not a socket of this process).
async fn session(svc: Rc<Svc>, mut stream: BoxStream, socket: Option<RawFd>, mut peer: Peer) {
    let limits = svc.shared.limits.clone();
    // Usage metering: the connection's identity, resolved once and kept
    // here (C++ `usage_connection`).
    let meter = svc
        .shared
        .config
        .usage
        .clone()
        .filter(|meter| meter.enabled());
    let mut usage_connection = UsageConnection::default();
    bump(&svc.stats().accepted, 1);
    let conn = Conn::new(&svc);
    let id = conn.id;
    let mut reader = parser::Reader::new(limits.max_request_size);
    svc.set_deadline(id, idle_deadline(&limits));

    loop {
        // Read one request.
        // What has arrived of the request being read since its deadline
        // was last set ([`MIN_PROGRESS`]).
        let mut progress = 0usize;
        let request = loop {
            match reader.next_request() {
                Ok(Some(request)) => break request,
                Ok(None) => {}
                Err(parser::ParseError::BodyLimit) => {
                    // (The C++ closes without a word. A page that sends
                    // too much is told so.)
                    bump(&svc.stats().refused, 1);
                    let text = format!(
                        "the request's body is larger than this node takes ({} bytes)",
                        limits.max_request_size
                    );
                    return refuse_unread(stream, 413, "Payload Too Large", &text).await;
                }
                Err(_) => {
                    // "read: <reason>", close_on_error: no reply.
                    bump(&svc.stats().refused, 1);
                    return;
                }
            }
            let closing = svc.stop.get() >= CLOSING;
            if closing && reader.is_idle() {
                // Nothing is owed on this connection.
                return graceful_close(stream).await;
            }
            // Nothing of a next request is here yet: the connection is
            // idle, and what arrives now is a request's first bytes.
            let was_idle = reader.is_idle();
            let filled = svc
                .wait(
                    id,
                    !closing,
                    poll_fn(|cx| svc.poll_fill(&mut stream, &mut reader, cx)),
                )
                .await;
            match filled {
                // The peer closed (end_of_stream: do_close) or the read
                // failed (close_on_error).
                Waited::Done(Ok(0)) => return graceful_close(stream).await,
                Waited::Done(Err(_)) => return,
                Waited::Done(Ok(n)) => {
                    // A request that has begun has the idle time, from its
                    // first bytes, to be in whole: one whose head came just
                    // before the idle deadline is not dropped because its
                    // body came just after.
                    if was_idle {
                        svc.set_deadline(id, idle_deadline(&limits));
                        progress = 0;
                    } else {
                        progress += n;
                    }
                }
                Waited::Expired => {
                    // The timer is looked at before the socket, and it is
                    // looked at late (up to `TICK`, and after whatever
                    // this thread was executing): a request can have
                    // arrived on a connection its sender saw open. Closing
                    // now would drop it unread, and its sender cannot tell
                    // whether it was executed ("Remote end closed
                    // connection without response" for a client that
                    // reuses a connection `http-timeout` after its last
                    // request). So the socket is looked at once more, and
                    // only a connection with nothing in it is closed:
                    // first what tokio has (bytes the thread was told of
                    // before the timer), then the socket itself, as the
                    // last thing before the close (bytes that came since
                    // the thread last looked at its events; they are read
                    // when it is told of them, in the request's own
                    // time). A request that had begun before the deadline
                    // and is not whole has had its time.
                    if was_idle {
                        let late =
                            poll_fn(|cx| Poll::Ready(svc.poll_fill(&mut stream, &mut reader, cx)))
                                .await;
                        if matches!(late, Poll::Ready(Ok(n)) if n > 0)
                            || socket.is_some_and(bytes_waiting)
                        {
                            svc.set_deadline(id, idle_deadline(&limits));
                            continue;
                        }
                    }
                    // A request that is arriving has the time again: a
                    // large body over a slow line (a chain's boot is one
                    // request of 11 MB) is not a client that says nothing.
                    // One that trickles is: less than [`MIN_PROGRESS`] in
                    // the whole of the time is not progress.
                    if !reader.is_idle() && progress >= MIN_PROGRESS {
                        progress = 0;
                        svc.set_deadline(id, idle_deadline(&limits));
                        continue;
                    }
                    // "Idle connection closed"
                    bump(&svc.stats().idle_closed, 1);
                    if !reader.is_idle() {
                        // A request that had begun and is not whole: its
                        // sender is told why it is not served (a large
                        // upload over a slow line otherwise ends in a
                        // connection that was reset, and nothing anywhere
                        // says why).
                        let usec = limits.idle_timeout_us.load(Ordering::Relaxed).max(0) as u64;
                        let text = format!(
                            "the request did not arrive in whole within {} s, nor 64 KiB of it (http-timeout): it is not served",
                            usec.div_ceil(1_000_000)
                        );
                        return refuse_unread(stream, 408, "Request Timeout", &text).await;
                    }
                    return;
                }
                // Closing: finish what is owed (looked at above).
                Waited::Closing => {}
            }
        };
        bump(&svc.stats().requests, 1);
        // The buffer goes back unless the client pipelined.
        svc.give_back(&mut reader);

        // Whom the request is charged to unless it turns out to be an
        // account's while it is served. A reference count is touched only
        // when the record is another than the last request's.
        if let Some(meter) = &meter {
            let record = resolve_usage(meter, &mut usage_connection, &peer.endpoint, &request);
            if !same_record(&peer.usage.0, record) {
                peer.usage.0 = record.cloned();
            }
        }

        // Serve it. The idle timer does not run meanwhile.
        svc.set_deadline(id, 0);
        // What the log says of the request (C++ "Handled HTTP request").
        // When the request was read: for the log's response time and for
        // the health record's request time. (One value for both: the
        // connection's task is not made larger by the second use.)
        let served = std::time::Instant::now();
        let logged = crate::request_logger().map(|logger| {
            let target = String::from_utf8_lossy(&request.target);
            (
                logger,
                request.method.clone(),
                request.headers.text("host").to_string(),
                crate::loggable_target(&target),
                target.starts_with("/native/"),
            )
        });
        // A query that names a block the published head is behind waits
        // for it first (gofractally/psibase#2425): in the thread's list,
        // this task suspended (it is not made larger by the request that
        // waits: a ticket and a time).
        let waited = match svc.park(id, &request) {
            Some(parked) => Some(svc.released(id, parked).await),
            None => None,
        };
        let Some(mut outcome) = svc.serve(id, request, &peer).await else {
            // The node dropped the request (it is stopping).
            return;
        };
        // The answer of a request that was parked says for how long.
        if let (Some(waited), Outcome::Response(response)) = (waited, &mut outcome) {
            crate::handle_request::set_waited(response, waited);
        }
        // For the health record: a request answered and how long that
        // took, in this thread's own block of counters. The wait a request
        // asked for is not the node's time to answer it (the log's
        // response time, below, has it).
        {
            let stats = svc.stats();
            bump(&stats.answered, 1);
            let took = served.elapsed().saturating_sub(waited.unwrap_or_default());
            bump(&stats.answer_us, took.as_micros() as u64);
            let status = match &outcome {
                Outcome::Response(response) => response.status,
                Outcome::Upgrade { response, .. } => response.status,
            };
            if status >= 500 {
                bump(&stats.answered_5xx, 1);
            }
        }
        if let Some((logger, method, host, target, native)) = logged {
            let (status, bytes) = match &outcome {
                Outcome::Response(response) => (response.status, Some(response.body_len())),
                Outcome::Upgrade { response, .. } => (response.status, None),
            };
            let endpoint = peer
                .endpoint
                .as_ref()
                .map(|e| e.to_string())
                .unwrap_or_default();
            logger(&crate::RequestLog {
                method: &method,
                host: &host,
                target: &target,
                status,
                bytes,
                micros: (!native).then(|| served.elapsed().as_micros() as u64),
                endpoint: &endpoint,
            });
        }

        match outcome {
            Outcome::Response(response) => {
                svc.set_deadline(id, idle_deadline(&limits));
                let bytes = response.serialize();
                let mut sent_from_rows = 0u64;
                // The idle time is for each part of the reply, not for the
                // whole of it: a client that reads a large reply slowly is
                // making progress, and is cut off only when nothing more
                // could be written for the idle time
                // (gofractally/psibase#2440).
                let written = svc
                    .wait(id, false, async {
                        let mut rest = &bytes[..];
                        while !rest.is_empty() {
                            let n = stream.write(rest).await?;
                            if n == 0 {
                                return Err(std::io::ErrorKind::WriteZero.into());
                            }
                            rest = &rest[n..];
                            svc.set_deadline(id, idle_deadline(&limits));
                        }
                        // A body of rows (`rows.rs`): each is read when
                        // the one before has been taken.
                        if let Some(rows) = response.rows.as_ref().filter(|rows| !rows.parts.is_empty()) {
                            let shared = svc.rows_db(rows).map_err(std::io::Error::other)?;
                            for index in 0..rows.parts.len() {
                                let read = |db, key: &[u8]| crate::rows::read_row(&shared, db, key);
                                let part = rows.read_part(index, &read).map_err(|e| {
                                    log::error!(target: "http", "FAULT: a reply was cut short: {e}");
                                    std::io::Error::other(e)
                                })?;
                                sent_from_rows += part.len() as u64;
                                let mut rest = &part[..];
                                while !rest.is_empty() {
                                    let n = stream.write(rest).await?;
                                    if n == 0 {
                                        return Err(std::io::ErrorKind::WriteZero.into());
                                    }
                                    rest = &rest[n..];
                                    svc.set_deadline(id, idle_deadline(&limits));
                                }
                            }
                        }
                        // A body from a file: a piece is read when the
                        // one before has been taken. (Boxed: its state is
                        // held while a file is sent, not by every
                        // connection that is idle.)
                        if let Some(file) = response.file.as_deref() {
                            let sent = &mut sent_from_rows;
                            let stream = &mut stream;
                            let (svc, limits) = (&svc, &limits);
                            Box::pin(async move {
                                let cut = |e: std::io::Error| {
                                    log::error!(target: "http", "FAULT: a reply was cut short: {e}");
                                    e
                                };
                                for part in file.parts.iter().filter(|part| part.length != 0) {
                                    let from = part.open().map_err(cut)?;
                                    let mut done = 0u64;
                                    while done < part.length {
                                        let piece = part.piece(&from, done).map_err(cut)?;
                                        done += piece.len() as u64;
                                        *sent += piece.len() as u64;
                                        let mut rest = &piece[..];
                                        while !rest.is_empty() {
                                            let n = stream.write(rest).await?;
                                            if n == 0 {
                                                return Err(std::io::Error::from(
                                                    std::io::ErrorKind::WriteZero,
                                                ));
                                            }
                                            rest = &rest[n..];
                                            svc.set_deadline(id, idle_deadline(limits));
                                        }
                                    }
                                }
                                Ok(())
                            })
                            .await?;
                        }
                        stream.flush().await
                    })
                    .await;
                if !matches!(written, Waited::Done(Ok(()))) {
                    return;
                }
                // The reply belongs to the request's identity as it was
                // when it was answered; a reply of the node's own to the
                // connection's.
                if let Some(who) = response.usage.0.as_ref().or(peer.usage.0.as_ref()) {
                    who.add(UsageField::BytesOut, bytes.len() as u64 + sent_from_rows);
                }
                if !response.keep_alive {
                    return graceful_close(stream).await;
                }
                svc.set_deadline(id, idle_deadline(&limits));
            }
            Outcome::Upgrade { response, link } => {
                let mut bytes = response.serialize_head_only();
                // A handshake reply has no body and no Content-Length.
                bytes.extend_from_slice(b"\r\n");
                if stream.write_all(&bytes).await.is_err() || stream.flush().await.is_err() {
                    let key = link.key;
                    if let Some((log, id)) = &link.log {
                        (log.close)(*id);
                    }
                    svc.shared
                        .executor
                        .post(Box::new(move |node| websocket::on_closed(node, key)));
                    return;
                }
                if let Some(who) = response.usage.0.as_ref().or(peer.usage.0.as_ref()) {
                    who.add(UsageField::BytesOut, bytes.len() as u64);
                }
                // The WebSocket is a task of its own, and this one ends:
                // what a request's connection keeps (the reader, the
                // handshake reply) is not kept by every idle WebSocket.
                // The connection stays counted as open.
                drop(bytes);
                // (The entry's waker is this task's; kept, it would keep
                // the task's memory after the task has ended.)
                svc.conns.borrow_mut().entries[id as usize].waker = None;
                let rest = reader.into_rest();
                let shared = svc.shared.clone();
                tokio::task::spawn_local(async move {
                    let _conn = conn;
                    websocket_session(stream, rest, link, shared, Role::Server).await;
                });
                return;
            }
        }
    }
}

/// The least a WebSocket's read buffer is: a frame header and a small
/// message without growing.
const WS_READ_BUFFER_MIN: usize = 256;
/// How much a WebSocket collects before it writes (the library's default
/// is 128 KiB; nothing is allocated for it until something is written).
const WS_WRITE_BUFFER: usize = 16 * 1024;

/// The connection after a `101` (`WebSocketImpl::readLoop` / `writeLoop`).
/// `role`: `Server` for a connection this node accepted, `Client` for one
/// it opened (`send_request`).
pub(crate) async fn websocket_session(
    stream: BoxStream,
    leftover: Vec<u8>,
    mut link: WsLink,
    shared: Arc<Shared>,
    role: Role,
) {
    let key = link.key;
    let post = |job: crate::node::Job| shared.executor.post(job);
    // Beast's defaults: messages up to 16 MiB.
    let mut config = WebSocketConfig::default();
    config.max_message_size = Some(16 * 1024 * 1024);
    config.max_frame_size = Some(16 * 1024 * 1024);
    // The library's default is a 128 KiB read buffer for every socket,
    // allocated when the socket is made and kept (measured: 110 kB of an
    // idle WebSocket's 112 kB). A frame larger than the buffer grows it by
    // what the frame needs, so the size only decides how much an idle
    // socket holds: `connection-idle-buffer`, and at least one small
    // frame.
    config.read_buffer_size = shared.config.idle_buffer.max(WS_READ_BUFFER_MIN);
    config.write_buffer_size = WS_WRITE_BUFFER;
    let mut ws = WebSocketStream::from_partially_read(stream, leftover, role, Some(config)).await;
    post(Box::new(move |node| websocket::on_ready(node, key)));
    let mut stop = shared.stop.clone();
    // C++ `WebSocketImpl::close`: code `normal` whatever the reason ("TODO:
    // propagate code" there), then the peer's close frame is waited for,
    // so that what the peer was writing meanwhile is taken and its writes
    // do not fail. A peer that does not answer is dropped after a second.
    //
    // `said`: what the close frame carries when it is not 1000 and no
    // reason. Either the code and the reason of a socket the event hub
    // closed (C++ `uiCloseCode`, `closeReason`): such a peer may not be
    // reading at all (which is why it is too slow), so the whole of that
    // close has a deadline (C++ `uiCloseDeadline`). Or the code and the
    // reason a service kept for its own close of the socket
    // (`WsCommand::Close`), which has no deadline.
    async fn close(
        ws: &mut WebSocketStream<BoxStream>,
        said: Option<(u16, std::borrow::Cow<'static, str>)>,
    ) {
        let frame = match said {
            Some((code, reason)) => CloseFrame {
                code: CloseCode::from(code),
                reason: reason.as_ref().into(),
            },
            None => CloseFrame {
                code: CloseCode::Normal,
                reason: "".into(),
            },
        };
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            let _ = ws.close(Some(frame)).await;
            while let Some(Ok(_)) = ws.next().await {}
        })
        .await;
        Box::pin(teardown(ws)).await;
    }
    // Beast's `teardown` after the close handshake: this side's half of
    // the connection is shut down and the peer's end of stream is waited
    // for, briefly. A connection that is dropped at once instead makes
    // the peer's own teardown fail (a C++ node then logs "Socket is not
    // connected" at warning for a close that was orderly).
    async fn teardown(ws: &mut WebSocketStream<BoxStream>) {
        let stream = ws.get_mut();
        let _ = stream.shutdown().await;
        let mut scratch = [0u8; 4096];
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            while let Ok(n) = stream.read(&mut scratch).await {
                if n == 0 {
                    break;
                }
            }
        })
        .await;
    }
    // Whether the execution side is ready for the next message.
    let mut reading = true;
    // C++ `WebSocket::outbox`: what is to be written, in order. The
    // connection is read while a message is being written, as Beast reads
    // and writes one stream independently: two nodes that each write a
    // message larger than the connection's buffers to the other (two
    // producers forwarding the boot block to each other) would otherwise
    // both wait for the other to read, for good.
    // The number with each is the size of an event message (0: not one):
    // the hub's sink is told when it has been written.
    let mut outbox: std::collections::VecDeque<(Message, Option<websocket::Written>, usize)> =
        std::collections::VecDeque::new();
    // A message has been given to the stream and is not flushed yet
    // (`Some((None, 0))`: something without a completion, a pong).
    let mut writing: Option<(Option<websocket::Written>, usize)> = None;
    // The execution side closed the socket: the close frame goes out when
    // the outbox has (C++ `StateType::draining`).
    let mut draining = false;
    // What the close frame says, if the event hub closed the socket or a
    // service kept a code for its own close.
    let mut said: Option<(u16, std::borrow::Cow<'static, str>)> = None;
    // The event hub closed the socket: by when the connection ends
    // whatever the peer does.
    let mut deadline: Option<tokio::time::Instant> = None;
    // A reader of the log (`websocket::LogStream`): records wait for it.
    // They are taken while fewer than this many messages wait to be
    // written, so a reader that does not read holds that many and the
    // log keeps (and bounds) the rest.
    // (`LogStream::outbox`: 64 for the log.)
    let mut pump = false;
    enum Step {
        Command(Option<WsCommand>),
        Flushed(bool),
        Incoming(Option<Result<Message, tokio_tungstenite::tungstenite::Error>>),
    }
    loop {
        if let (Some((log, id)), true, false) = (&link.log, pump, draining) {
            // (The message being written counts: it is not written yet.
            // Without it a reader that does not read held one more than
            // `LogStream::outbox` says.)
            let in_write = usize::from(writing.is_some());
            if outbox.len() + in_write < log.outbox {
                let mut full = false;
                (log.deliver)(*id, &mut |record| {
                    if outbox.len() + in_write >= log.outbox {
                        full = true;
                        return false;
                    }
                    let message = if log.binary {
                        Message::Binary(record.to_vec().into())
                    } else {
                        Message::Text(String::from_utf8_lossy(record).into_owned().into())
                    };
                    outbox.push_back((message, None, 0));
                    true
                });
                // All taken: the log says when there is more.
                pump = full;
            }
        }
        if writing.is_none() {
            if let Some((message, written, event)) = outbox.pop_front() {
                // (The stream takes one message at a time: the last was
                // flushed, so it is ready.)
                if ws.start_send_unpin(message).is_err() {
                    drop(written);
                    break;
                }
                writing = Some((written, event));
            } else if draining {
                Box::pin(close(&mut ws, said.take())).await;
                break;
            }
        }
        let is_writing = writing.is_some();
        let step = tokio::select! {
            step = std::future::poll_fn(|cx| {
                use std::task::Poll;
                // Nothing is taken after a close: the first close decides
                // what the close frame says. A socket the event hub closed
                // keeps the hub's code and reason when the service closes
                // it afterwards with ones of its own.
                if !draining {
                    if let Poll::Ready(command) = link.commands.poll_recv(cx) {
                        return Poll::Ready(Step::Command(command));
                    }
                }
                if is_writing {
                    if let Poll::Ready(result) = ws.poll_flush_unpin(cx) {
                        return Poll::Ready(Step::Flushed(result.is_ok()));
                    }
                }
                if reading {
                    if let Poll::Ready(message) = ws.poll_next_unpin(cx) {
                        return Poll::Ready(Step::Incoming(message));
                    }
                }
                Poll::Pending
            }) => step,
            _ = stopped(&mut stop, CLOSING) => {
                Box::pin(close(&mut ws, None)).await;
                break;
            }
            // A socket the hub closed that does not take its last message
            // or its close frame in time is ended as it is.
            _ = async {
                match deadline {
                    Some(deadline) => tokio::time::sleep_until(deadline).await,
                    None => std::future::pending().await,
                }
            } => break,
        };
        match step {
            Step::Command(Some(WsCommand::Message {
                data,
                binary,
                written,
            })) => {
                let message = if binary {
                    Message::Binary(data.into())
                } else {
                    match String::from_utf8(data) {
                        Ok(text) => Message::Text(text.into()),
                        // A text message that is not UTF-8 cannot be
                        // sent as one.
                        Err(_) => continue,
                    }
                };
                outbox.push_back((message, written, 0));
            }
            Step::Command(Some(WsCommand::Event { data })) => {
                let bytes = data.len();
                outbox.push_back((Message::Binary(data.into()), None, bytes));
            }
            Step::Command(Some(WsCommand::ReadNext)) => reading = true,
            Step::Command(Some(WsCommand::Pump)) => pump = true,
            // The socket closed on the execution thread. What a service
            // kept for the close frame changes what the frame says and
            // nothing else: as for a close without a code, what was
            // accepted before it is written first, with no deadline.
            Step::Command(Some(WsCommand::Close(kept))) => {
                said = kept.map(|(code, reason)| (code, reason.into()));
                draining = true;
            }
            Step::Command(None) => draining = true,
            Step::Command(Some(WsCommand::CloseWith {
                code,
                reason,
                drop_pending,
            })) => {
                if drop_pending {
                    // All but the message being written, if one is
                    outbox.clear();
                }
                said = Some((code, reason.into()));
                draining = true;
                deadline = Some(tokio::time::Instant::now() + Duration::from_secs(1));
            }
            Step::Flushed(sent) => {
                if let Some((written, event)) = writing.take() {
                    // The peer manager's write handler.
                    if let Some(written) = written {
                        written.done(sent);
                    }
                    if event != 0 {
                        link.commands.ui_written(event);
                    }
                }
                if !sent {
                    break;
                }
            }
            Step::Incoming(message) => match message {
                // A reader of the log sends its configuration.
                Some(Ok(Message::Text(text))) if link.log.is_some() => {
                    let (log, id) = link.log.as_ref().expect("checked");
                    match (log.configure)(*id, text.as_str()) {
                        Ok(()) => pump = true,
                        Err(why) => {
                            // (A close frame's reason is at most 123 bytes.)
                            let mut end = why.len().min(120);
                            while !why.is_char_boundary(end) {
                                end -= 1;
                            }
                            said = Some((1008, why[..end].to_string().into()));
                            outbox.clear();
                            draining = true;
                            deadline = Some(tokio::time::Instant::now() + Duration::from_secs(1));
                        }
                    }
                }
                Some(Ok(Message::Binary(_))) if link.log.is_some() => {}
                Some(Ok(Message::Text(text))) => {
                    reading = false;
                    let data = text.as_bytes().to_vec();
                    post(Box::new(move |node| {
                        websocket::on_message(node, key, data, false)
                    }));
                }
                Some(Ok(Message::Binary(data))) => {
                    reading = false;
                    let data = data.to_vec();
                    post(Box::new(move |node| {
                        websocket::on_message(node, key, data, true)
                    }));
                }
                // Pings are answered by the library; pongs are dropped.
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {
                    // The pong is queued; it goes out now, not with the
                    // next message.
                    if writing.is_none() {
                        writing = Some((None, 0));
                    }
                }
                Some(Ok(Message::Close(_))) => {
                    // The reply to the peer's close frame is queued by the
                    // library: write it, then the stream ends.
                    let _ = tokio::time::timeout(Duration::from_secs(1), async {
                        let _ = ws.flush().await;
                        while let Some(Ok(_)) = ws.next().await {}
                    })
                    .await;
                    Box::pin(teardown(&mut ws)).await;
                    break;
                }
                // What the peer sent is not the protocol, or is over the
                // limits: Beast answers with a close frame that says so
                // (1002, 1009, 1007) and ends the connection.
                Some(Err(error)) => {
                    use tokio_tungstenite::tungstenite::Error;
                    let code = match &error {
                        Error::Protocol(_) => Some(CloseCode::Protocol),
                        Error::Capacity(_) => Some(CloseCode::Size),
                        Error::Utf8(_) => Some(CloseCode::Invalid),
                        _ => None,
                    };
                    if let Some(code) = code {
                        let frame = CloseFrame {
                            code,
                            reason: "".into(),
                        };
                        let _ = tokio::time::timeout(Duration::from_secs(1), ws.close(Some(frame)))
                            .await;
                    }
                    break;
                }
                None => break,
            },
        }
    }
    if let Some((log, id)) = &link.log {
        (log.close)(*id);
    }
    post(Box::new(move |node| websocket::on_closed(node, key)));
}
