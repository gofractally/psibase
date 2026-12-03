//! `http.cpp`, `http_session_base.{hpp,cpp}`, `http_session.hpp`, the
//! `tcp_` / `unix_` / `tls_http_session`s: listeners and connections.
//!
//! One I/O thread with a current-thread tokio runtime (the C++ has four
//! HTTP threads; thread counts may differ, plan 2.12). A connection is one
//! task. It never executes anything itself: a request is plain data given
//! to the [`Executor`], and the reply comes back the same way.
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
//!   from the end of every reply, the client has `idle_timeout` to get its
//!   next request in, whole. The timer does not run while a request is
//!   being served, and it runs again for the writing of the reply. When it
//!   fires the connection is closed without a reply. A negative timeout is
//!   no timer.
//! * `Connection: close` (or HTTP/1.0 without keep-alive, or a node that
//!   is shutting down) closes after the reply: shutdown of both
//!   directions, then close.
//! * A `101` hands the connection to [`websocket_session`].
//!
//! # Listeners (`listener`, `make_listener`)
//!
//! TCP with `SO_REUSEADDR`; a unix socket whose path is probed first: in
//! use, it is left alone and the listener fails; stale, it is removed.
//! TLS is a trait the caller fills ([`TlsAcceptor`]); this crate links no
//! TLS library.

use crate::handle_request::{handle_request, Limits, Outcome};
use crate::message::{Peer, Response};
use crate::node::Executor;
use crate::parser;
use crate::websocket::{self, WsCommand, WsLink};
use futures_util::{SinkExt, StreamExt};
use psibase::{IPV4Address, IPV4Endpoint, IPV6Address, IPV6Endpoint, LocalEndpoint, SocketEndpoint};
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Message, Role, WebSocketConfig};
use tokio_tungstenite::WebSocketStream;

pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> AsyncStream for T {}
pub type BoxStream = Box<dyn AsyncStream>;

/// The server side of TLS, filled by the caller (as `psinode-net` leaves
/// the client side to its caller).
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

/// Counters for tests and metrics.
#[derive(Default)]
pub struct ServerStats {
    pub accepted: AtomicU64,
    pub open: AtomicU64,
    pub requests: AtomicU64,
    pub refused: AtomicU64,
    pub idle_closed: AtomicU64,
}

pub struct ServerConfig {
    pub listen: Vec<ListenSpec>,
    pub limits: Arc<Limits>,
    pub tls: Option<Arc<dyn TlsAcceptor>>,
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

pub struct Server {
    thread: Option<std::thread::JoinHandle<()>>,
    /// The I/O thread's runtime and what its connections share: outgoing
    /// connections (`send_request`) run there too.
    client: Client,
    stop: watch::Sender<u8>,
    pub bound: Vec<Bound>,
    pub stats: Arc<ServerStats>,
    local_paths: Vec<PathBuf>,
}

const RUNNING: u8 = 0;
/// Listeners closed; connections finish what they have (C++
/// `async_close`).
const CLOSING: u8 = 1;
const STOPPED: u8 = 2;

fn bind_tcp(addr: SocketAddr) -> std::io::Result<std::net::TcpListener> {
    // tokio's TcpSocket sets SO_REUSEADDR the way Asio's
    // `reuse_address(true)` does; std's bind does on unix too.
    let listener = std::net::TcpListener::bind(addr)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn bind_local(path: &PathBuf) -> std::io::Result<std::os::unix::net::UnixListener> {
    use std::io::{Error, ErrorKind};
    // take a sniff and see if anything is already listening at the given
    // socket path, or if the socket path exists but nothing is listening
    match std::os::unix::net::UnixStream::connect(path) {
        // looks like a service is already running on that socket, don't
        // touch it... fail out
        Ok(_) => return Err(Error::new(ErrorKind::AddrInUse, "http unix socket is in use")),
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

impl Server {
    /// Binds every listener and starts serving. Fails if none could be
    /// bound (`server_impl::start`); `Err` carries the reasons.
    pub fn start(config: ServerConfig, executor: Arc<dyn Executor>) -> Result<Server, String> {
        let mut listeners = Vec::new();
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
        if listeners.is_empty() {
            return Err(if errors.is_empty() {
                "no listener".to_string()
            } else {
                errors.join("; ")
            });
        }
        let (stop, stop_rx) = watch::channel(RUNNING);
        let stats = Arc::new(ServerStats::default());
        let shared = Arc::new(Shared {
            limits: config.limits.clone(),
            tls: config.tls.clone(),
            executor,
            stats: stats.clone(),
            stop: stop_rx,
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let client = Client {
            runtime: runtime.handle().clone(),
            shared: shared.clone(),
        };
        let thread = std::thread::Builder::new()
            .name("http-0".into())
            .spawn(move || {
                runtime.block_on(serve(listeners, shared));
            })
            .map_err(|e| e.to_string())?;
        Ok(Server {
            thread: Some(thread),
            client,
            stop,
            bound,
            stats,
            local_paths,
        })
    }

    /// The way onto the I/O thread for outgoing connections (C++
    /// `server_service::get_connector`).
    pub fn client(&self) -> Client {
        self.client.clone()
    }

    /// C++ `server_service::async_close`: no new connections; a connection
    /// ends when it has written what it owes.
    pub fn close_listeners(&self) {
        self.stop.send_if_modified(|state| {
            let changed = *state == RUNNING;
            if changed {
                *state = CLOSING;
            }
            changed
        });
    }

    /// C++ `server_impl::stop`: every connection is dropped and the I/O
    /// thread ends.
    pub fn stop(&mut self) {
        let _ = self.stop.send(STOPPED);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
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

/// Starts outgoing connections on the server's I/O thread.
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
        self.shared.stats.open.fetch_add(1, Ordering::Relaxed);
        let open = OpenGuard(self.shared.stats.clone());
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
    stats: Arc<ServerStats>,
    stop: watch::Receiver<u8>,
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
            address: IPV4Address { bytes: a.ip().octets() },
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

async fn serve(listeners: Vec<Listener>, shared: Arc<Shared>) {
    let mut tasks = Vec::new();
    for listener in listeners {
        let shared = shared.clone();
        tasks.push(tokio::spawn(async move {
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
                                let peer = Peer { endpoint: Some(tcp_endpoint(addr)), secure };
                                let shared = shared.clone();
                                tokio::spawn(async move {
                                    let stream: BoxStream = if secure {
                                        let Some(tls) = shared.tls.clone() else { return };
                                        match tls.accept(stream).await {
                                            Ok(s) => s,
                                            Err(_) => return,
                                        }
                                    } else {
                                        Box::new(stream)
                                    };
                                    session(stream, peer, shared).await;
                                });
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
                                let peer = Peer {
                                    endpoint: Some(SocketEndpoint::LocalEndpoint(LocalEndpoint {
                                        path: name.into(),
                                    })),
                                    secure: false,
                                };
                                tokio::spawn(session(Box::new(stream), peer, shared.clone()));
                            }
                        }
                    }
                    drop(l);
                    let _ = std::fs::remove_file(path);
                }
            }
        }));
    }
    let mut stop = shared.stop.clone();
    stopped(&mut stop, STOPPED).await;
    // Dropping the runtime drops every connection.
}

struct OpenGuard(Arc<ServerStats>);
impl Drop for OpenGuard {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The deadline `start_socket_timer` would set now.
fn idle_deadline(limits: &Limits) -> Option<Instant> {
    let usec = limits.idle_timeout_us.load(Ordering::Relaxed);
    (usec >= 0).then(|| Instant::now() + Duration::from_micros(usec as u64))
}

async fn until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// C++ `do_close`: shutdown of both directions, then close.
async fn graceful_close(mut stream: BoxStream) {
    let _ = stream.shutdown().await;
}

/// One connection.
async fn session(mut stream: BoxStream, peer: Peer, shared: Arc<Shared>) {
    shared.stats.accepted.fetch_add(1, Ordering::Relaxed);
    shared.stats.open.fetch_add(1, Ordering::Relaxed);
    let _open = OpenGuard(shared.stats.clone());
    let mut reader = parser::Reader::new(shared.limits.max_request_size);
    let mut stop = shared.stop.clone();
    let mut deadline = idle_deadline(&shared.limits);

    loop {
        // Read one request.
        let request = loop {
            match reader.next_request() {
                Ok(Some(request)) => break Box::new(request),
                Ok(None) => {}
                Err(_) => {
                    // "read: <reason>", close_on_error: no reply.
                    shared.stats.refused.fetch_add(1, Ordering::Relaxed);
                    return;
                }
            }
            if *stop.borrow() == CLOSING && reader.is_idle() {
                // Nothing is owed on this connection.
                return graceful_close(stream).await;
            }
            let buf = reader.buffer();
            buf.reserve(16384);
            tokio::select! {
                read = stream.read_buf(buf) => match read {
                    // The peer closed (end_of_stream: do_close) or the
                    // read failed (close_on_error).
                    Ok(0) => return graceful_close(stream).await,
                    Err(_) => return,
                    Ok(_) => {}
                },
                _ = until(deadline) => {
                    // "Idle connection closed"
                    shared.stats.idle_closed.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                changed = stop.changed() => {
                    // Closing: finish what is owed (looked at above).
                    if changed.is_err() || *stop.borrow() == STOPPED {
                        return;
                    }
                }
            }
        };
        shared.stats.requests.fetch_add(1, Ordering::Relaxed);

        // Serve it. The idle timer does not run meanwhile.
        let (tx, rx) = oneshot::channel::<Outcome>();
        let job_peer = peer.clone();
        let posted = shared.executor.post(Box::new(move |node| {
            handle_request(
                node,
                *request,
                job_peer,
                Box::new(move |outcome| {
                    let _ = tx.send(outcome);
                }),
            )
        }));
        if !posted {
            return;
        }
        let outcome = tokio::select! {
            outcome = rx => match outcome {
                Ok(outcome) => outcome,
                // The node dropped the request (it is stopping).
                Err(_) => return,
            },
            _ = stopped(&mut stop, STOPPED) => return,
        };

        match outcome {
            Outcome::Response(response) => {
                deadline = idle_deadline(&shared.limits);
                if !write_response(&mut stream, &response, deadline).await {
                    return;
                }
                if !response.keep_alive {
                    return graceful_close(stream).await;
                }
                deadline = idle_deadline(&shared.limits);
            }
            Outcome::Upgrade { response, link } => {
                let mut bytes = response.serialize_head_only();
                // A handshake reply has no body and no Content-Length.
                bytes.extend_from_slice(b"\r\n");
                if stream.write_all(&bytes).await.is_err() || stream.flush().await.is_err() {
                    let key = link.key;
                    shared.executor.post(Box::new(move |node| websocket::on_closed(node, key)));
                    return;
                }
                return websocket_session(stream, reader.into_rest(), link, shared, Role::Server).await;
            }
        }
    }
}

/// Writes a reply within the idle timeout. `false`: the connection is to
/// be dropped.
async fn write_response(stream: &mut BoxStream, response: &Response, deadline: Option<Instant>) -> bool {
    let bytes = response.serialize();
    tokio::select! {
        written = async {
            stream.write_all(&bytes).await?;
            stream.flush().await
        } => written.is_ok(),
        _ = until(deadline) => false,
    }
}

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
    let mut ws =
        WebSocketStream::from_partially_read(stream, leftover, role, Some(config)).await;
    post(Box::new(move |node| websocket::on_ready(node, key)));
    let mut stop = shared.stop.clone();
    // C++ `WebSocketImpl::close`: code `normal` whatever the reason ("TODO:
    // propagate code" there), then the peer's close frame is waited for,
    // so that what the peer was writing meanwhile is taken and its writes
    // do not fail. A peer that does not answer is dropped after a second.
    async fn close(ws: &mut WebSocketStream<BoxStream>) {
        let _ = ws
            .close(Some(CloseFrame {
                code: CloseCode::Normal,
                reason: "".into(),
            }))
            .await;
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            while let Some(Ok(_)) = ws.next().await {}
        })
        .await;
        teardown(ws).await;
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
    let mut outbox: std::collections::VecDeque<(Message, Option<websocket::Written>)> =
        std::collections::VecDeque::new();
    // A message has been given to the stream and is not flushed yet
    // (`Some(None)`: something without a completion, a pong).
    let mut writing: Option<Option<websocket::Written>> = None;
    // The execution side closed the socket: the close frame goes out when
    // the outbox has (C++ `StateType::draining`).
    let mut draining = false;
    enum Step {
        Command(Option<WsCommand>),
        Flushed(bool),
        Incoming(Option<Result<Message, tokio_tungstenite::tungstenite::Error>>),
    }
    loop {
        if writing.is_none() {
            if let Some((message, written)) = outbox.pop_front() {
                // (The stream takes one message at a time: the last was
                // flushed, so it is ready.)
                if ws.start_send_unpin(message).is_err() {
                    drop(written);
                    break;
                }
                writing = Some(written);
            } else if draining {
                close(&mut ws).await;
                return;
            }
        }
        let is_writing = writing.is_some();
        let step = tokio::select! {
            step = std::future::poll_fn(|cx| {
                use std::task::Poll;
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
                close(&mut ws).await;
                break;
            }
        };
        match step {
            Step::Command(Some(WsCommand::Message { data, binary, written })) => {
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
                outbox.push_back((message, written));
            }
            Step::Command(Some(WsCommand::ReadNext)) => reading = true,
            Step::Command(Some(WsCommand::Close) | None) => draining = true,
            Step::Flushed(sent) => {
                // The peer manager's write handler.
                if let Some(Some(written)) = writing.take() {
                    written.done(sent);
                }
                if !sent {
                    break;
                }
            }
            Step::Incoming(message) => match message {
                Some(Ok(Message::Text(text))) => {
                    reading = false;
                    let data = text.as_bytes().to_vec();
                    post(Box::new(move |node| websocket::on_message(node, key, data, false)));
                }
                Some(Ok(Message::Binary(data))) => {
                    reading = false;
                    let data = data.to_vec();
                    post(Box::new(move |node| websocket::on_message(node, key, data, true)));
                }
                // Pings are answered by the library; pongs are dropped.
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {
                    // The pong is queued; it goes out now, not with the
                    // next message.
                    if writing.is_none() {
                        writing = Some(None);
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
                    teardown(&mut ws).await;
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
                        let frame = CloseFrame { code, reason: "".into() };
                        let _ = tokio::time::timeout(Duration::from_secs(1), ws.close(Some(frame))).await;
                    }
                    break;
                }
                None => break,
            },
        }
    }
    post(Box::new(move |node| websocket::on_closed(node, key)));
}
