//! The connection object: one peer WebSocket in p2p mode.
//!
//! This is the Rust counterpart of the C++ `http::WebSocket` once
//! `enableP2P` has run (`libraries/psibase_http/websocket.hpp`,
//! `websocket.cpp`), seen through the `connection_base` contract of
//! `libraries/net/include/psibase/peer_manager.hpp:25-55`: ordered message
//! read, ordered message write with a completion per message, close with a
//! code.
//!
//! What it does, with the C++ source of each rule:
//!
//! * One protocol message is one WebSocket message; messages are written as
//!   **binary** (`websocket.hpp`, `QueueItem::binary = true`). The kind of a
//!   received message (text or binary) is not examined.
//! * A received message whose first byte is below 64 is native and goes to
//!   the peer manager; an empty message and one whose first byte is 64 or
//!   more belong to the `x-peers` service (`WebSocket::handleP2P`,
//!   `websocket.cpp:95-120`) and are handled by [`XPeersState`], never shown
//!   to the network layer.
//! * The largest message read is 16 MiB (Boost.Beast's default
//!   `read_message_max`; nothing in the C++ sets it). Beast fails the
//!   connection with close code 1009; so does this.
//! * Messages accepted for writing before a close are written before the
//!   close frame (`WebSocketImpl::close`, state `draining`).
//! * No pings are sent and no idle timeout runs (the C++ sets neither);
//!   both exist here as options that are off by default. Pings from the
//!   peer are answered (by tungstenite, as by Beast).
//!
//! Back-pressure: the connection reads the next message only once the
//! previous one has been taken by the consumer's queue, so a slow consumer
//! stops the reads and TCP flow control stops the peer. Writes go through a
//! bounded outbox; a peer that does not read fills it.

use crate::messages::{HostnamesMessage, IdMessage};
use crate::serializer::{decode_service, ServiceMessage, FIRST_SERVICE_TYPE, MAX_MESSAGE_SIZE};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode as WsCloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as WsError, Message as WsMessage};
use tokio_tungstenite::WebSocketStream;

/// Any byte stream a peer connection can run on: a unix socket, a TCP
/// socket, a TLS session.
pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> AsyncStream for T {}

pub type BoxStream = Box<dyn AsyncStream>;
type Ws = WebSocketStream<BoxStream>;

/// Why this node closes a connection (C++ `connection_base::close_code`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseCode {
    /// Closed as a result of this node's configuration (or on request).
    Normal,
    /// There was another connection to the same peer.
    Duplicate,
    /// The peer sent an invalid message.
    Error,
    /// This node is shutting down.
    Shutdown,
    /// This node is restarting.
    Restart,
}

impl CloseCode {
    /// The WebSocket close code (C++ `WebSocket::translate_close_code`).
    /// The C++ node computes this and then does not send it
    /// (`websocket.hpp`, "TODO: propagate code"): what it puts in its close
    /// frame is whatever the socket layer's `asyncClose` uses. This port
    /// sends the translated code.
    pub fn websocket_code(self) -> u16 {
        match self {
            CloseCode::Normal => 1000,
            CloseCode::Duplicate | CloseCode::Error => 1008,
            CloseCode::Shutdown => 1001,
            CloseCode::Restart => 1012,
        }
    }
}

/// A failure of the link itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// The transport failed.
    Io(std::io::ErrorKind, String),
    /// The peer went away without a close handshake.
    Abrupt,
    /// The peer sent a message (or a frame) above the limit. C++ log text:
    /// "The WebSocket message exceeded the locally configured limit".
    MessageTooBig,
    /// The peer broke the WebSocket protocol.
    Protocol(String),
    /// A write did not complete within `LinkConfig::write_timeout`.
    WriteTimeout,
    /// Nothing arrived within `LinkConfig::idle_timeout`.
    IdleTimeout,
    /// The connection is closed or closing; the message was not written.
    Closed,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::Io(_, text) => write!(f, "{}", text),
            LinkError::Abrupt => f.write_str("connection reset without a closing handshake"),
            LinkError::MessageTooBig => {
                f.write_str("The WebSocket message exceeded the locally configured limit")
            }
            LinkError::Protocol(text) => write!(f, "WebSocket protocol error: {}", text),
            LinkError::WriteTimeout => f.write_str("write timed out"),
            LinkError::IdleTimeout => f.write_str("nothing received within the idle timeout"),
            LinkError::Closed => f.write_str("connection closed"),
        }
    }
}
impl std::error::Error for LinkError {}

impl LinkError {
    fn from_ws(e: WsError) -> LinkError {
        match e {
            WsError::Io(e) => match e.kind() {
                std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::ConnectionAborted
                | std::io::ErrorKind::BrokenPipe => LinkError::Abrupt,
                kind => LinkError::Io(kind, e.to_string()),
            },
            WsError::Capacity(_) => LinkError::MessageTooBig,
            WsError::Protocol(
                tokio_tungstenite::tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
            ) => LinkError::Abrupt,
            WsError::Protocol(e) => LinkError::Protocol(e.to_string()),
            WsError::ConnectionClosed | WsError::AlreadyClosed => LinkError::Closed,
            other => LinkError::Protocol(other.to_string()),
        }
    }

    /// The close code Beast fails a connection with for this error, if the
    /// connection can still carry a close frame.
    fn failure_code(&self) -> Option<u16> {
        match self {
            LinkError::MessageTooBig => Some(1009),
            LinkError::Protocol(_) => Some(1002),
            _ => None,
        }
    }
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisconnectReason {
    /// This node closed it. `clean` is whether the peer answered the close
    /// frame before `LinkConfig::close_timeout`.
    LocalClose { code: CloseCode, clean: bool },
    /// The peer closed it with a close frame.
    RemoteClose { code: Option<u16>, reason: String },
    /// The link failed.
    Error(LinkError),
}

impl fmt::Display for DisconnectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DisconnectReason::LocalClose { code, clean: true } => {
                write!(f, "closed by this node ({:?})", code)
            }
            DisconnectReason::LocalClose { code, clean: false } => {
                write!(
                    f,
                    "closed by this node ({:?}); the peer did not take the close",
                    code
                )
            }
            DisconnectReason::RemoteClose {
                code: Some(code),
                reason,
            } => {
                write!(
                    f,
                    "closed by the peer (code {}{}{})",
                    code,
                    if reason.is_empty() { "" } else { ": " },
                    reason
                )
            }
            DisconnectReason::RemoteClose { code: None, .. } => f.write_str("closed by the peer"),
            DisconnectReason::Error(e) => write!(f, "{}", e),
        }
    }
}

/// Limits and timers of one connection.
#[derive(Debug, Clone)]
pub struct LinkConfig {
    /// Largest message read. C++: Beast's default `read_message_max`.
    pub max_message_size: usize,
    /// Messages that may wait to be written. The C++ outbox is an unbounded
    /// deque; a bound is what makes a peer that does not read visible.
    pub outbox_capacity: usize,
    /// Fail the link if one message cannot be written in this time. The C++
    /// has no such timer (`None`).
    pub write_timeout: Option<Duration>,
    /// Send a ping this often. The C++ sends none (`None`).
    pub ping_interval: Option<Duration>,
    /// Fail the link if nothing at all (messages, pings, pongs) arrives for
    /// this long. The C++ has no such timer (`None`).
    pub idle_timeout: Option<Duration>,
    /// How long a close may take (writing what was queued, the close frame,
    /// the peer's answer) before the transport is dropped. The C++ has a
    /// deadline of this kind only for UI sockets (`uiCloseDeadline`, 1 s); a
    /// p2p socket there waits for as long as the peer likes.
    pub close_timeout: Duration,
}

impl Default for LinkConfig {
    fn default() -> Self {
        LinkConfig {
            max_message_size: MAX_MESSAGE_SIZE,
            outbox_capacity: 256,
            write_timeout: None,
            ping_interval: None,
            idle_timeout: None,
            close_timeout: Duration::from_secs(5),
        }
    }
}

impl LinkConfig {
    pub(crate) fn websocket_config(&self) -> WebSocketConfig {
        WebSocketConfig::default()
            .max_message_size(Some(self.max_message_size))
            .max_frame_size(Some(self.max_message_size))
    }
}

/// What is known about a connection from the moment it exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionInfo {
    /// The URL it was opened for, normalized as `x-peers` normalizes it
    /// (the key of its URL table). Empty for an accepted connection.
    pub url: String,
    /// The remote endpoint, for display (C++ `connection_base::endpoint`).
    pub endpoint: String,
    /// The `Host` header of the upgrade request.
    pub host: String,
    /// This node opened it.
    pub outgoing: bool,
    /// It runs over TLS.
    pub secure: bool,
    /// It runs over a unix socket.
    pub local: bool,
    /// This node's number for the socket: the `connectionId` of the
    /// [`IdMessage`] this node sends on it.
    pub socket: i32,
}

/// What the peer's `x-peers` service has said about itself on this
/// connection (C++ `PeerConnection` row: `nodeId`, `peerSocket`, `hosts`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeerIdentity {
    /// The peer's node id (random, chosen once per node database).
    pub node_id: Option<u64>,
    /// The peer's own number for this connection.
    pub connection_id: Option<i32>,
    /// The host names the peer serves.
    pub hosts: Option<Vec<String>>,
    /// The peer asked this node to look for duplicate connections
    /// (`CheckDuplicatesMessage`): it has this node's host names.
    pub check_duplicates_received: bool,
    /// The peer named another connection as a duplicate of this one
    /// (`DuplicateConnectionMessage{connectionId, secure}`).
    pub duplicate_of: Option<(i32, bool)>,
}

/// The part of `x-peers` a connection needs once it is open: it takes the
/// service messages (types 64 and above) off the connection.
///
/// The C++ service also closes one of two connections to the same node
/// (`recvMessage(DuplicateConnectionMessage)`). That needs an incoming
/// connection from the same peer to exist, which a node without a listener
/// never has, so here the message is only recorded.
#[derive(Debug, Default)]
pub struct XPeersState {
    identity: Mutex<PeerIdentity>,
}

impl XPeersState {
    pub fn identity(&self) -> PeerIdentity {
        self.identity.lock().unwrap().clone()
    }

    /// C++ `XPeers::recvP2P`. An error is logged and the connection stays,
    /// as in the C++ (the service call fails, nothing else happens).
    pub fn recv(&self, data: &[u8]) -> Result<ServiceMessage, crate::serializer::DecodeError> {
        let message = decode_service(data)?;
        let mut identity = self.identity.lock().unwrap();
        match &message {
            ServiceMessage::Id(IdMessage {
                nodeId,
                connectionId,
            }) => {
                identity.node_id = Some(*nodeId);
                identity.connection_id = Some(*connectionId);
            }
            ServiceMessage::Hostnames(HostnamesMessage { hosts }) => {
                identity.hosts = Some(
                    hosts
                        .iter()
                        .map(|h| String::from_utf8_lossy(h.as_bytes()).into_owned())
                        .collect(),
                );
            }
            ServiceMessage::CheckDuplicates(_) => identity.check_duplicates_received = true,
            ServiceMessage::DuplicateConnection(m) => {
                identity.duplicate_of = Some((m.connectionId, m.secure));
            }
        }
        Ok(message)
    }
}

/// An open peer WebSocket that is not yet being read: what a connector
/// returns and `PeerManager::add_connection` takes.
pub struct Connection {
    pub(crate) ws: Ws,
    pub(crate) info: ConnectionInfo,
    pub(crate) config: LinkConfig,
}

impl Connection {
    /// Wraps a stream on which the WebSocket upgrade has already happened.
    /// `leftover` is whatever was read past the end of the HTTP reply.
    pub async fn from_upgraded(
        stream: BoxStream,
        leftover: Vec<u8>,
        role: Role,
        info: ConnectionInfo,
        config: LinkConfig,
    ) -> Connection {
        let ws = WebSocketStream::from_partially_read(
            stream,
            leftover,
            role,
            Some(config.websocket_config()),
        )
        .await;
        Connection { ws, info, config }
    }

    pub fn info(&self) -> &ConnectionInfo {
        &self.info
    }

    /// Writes one message before the connection is handed to a peer
    /// manager (the service handshake).
    pub(crate) async fn write_now(&mut self, data: Vec<u8>) -> Result<(), LinkError> {
        self.ws
            .send(WsMessage::Binary(data.into()))
            .await
            .map_err(LinkError::from_ws)
    }
}

/// A message waiting to be written, and who wants to know when it was.
pub(crate) struct Outgoing {
    pub data: Vec<u8>,
    pub done: Option<oneshot::Sender<Result<(), LinkError>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CloseOrigin {
    Local(CloseCode),
    Remote,
    Failure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CloseRequest {
    pub origin: CloseOrigin,
    /// The code of the close frame to send, if one is to be sent.
    pub wire_code: Option<u16>,
    /// Write what is queued first.
    pub drain: bool,
}

/// What the connection's task and its handles share.
pub(crate) struct ConnShared {
    pub info: ConnectionInfo,
    pub xpeers: XPeersState,
    /// The first close request wins.
    pub close: watch::Sender<Option<CloseRequest>>,
    /// The peer's close frame, if one arrived.
    pub peer_close: Mutex<Option<(Option<u16>, String)>>,
    /// C++ `connection_base::closed`: set when the peer manager has dropped
    /// the connection; messages read after that are not delivered.
    pub closed: AtomicBool,
    /// Why the connection ended, once it has.
    pub ended: watch::Sender<Option<DisconnectReason>>,
}

impl ConnShared {
    pub fn new(info: ConnectionInfo) -> Arc<ConnShared> {
        Arc::new(ConnShared {
            info,
            xpeers: XPeersState::default(),
            close: watch::channel(None).0,
            peer_close: Mutex::new(None),
            closed: AtomicBool::new(false),
            ended: watch::channel(None).0,
        })
    }

    pub fn request_close(&self, request: CloseRequest) -> bool {
        self.close.send_if_modified(|current| {
            if current.is_none() {
                *current = Some(request);
                true
            } else {
                false
            }
        })
    }

    /// C++ `connection_base::close(code)`.
    pub fn close(&self, code: CloseCode) -> bool {
        self.request_close(CloseRequest {
            origin: CloseOrigin::Local(code),
            wire_code: Some(code.websocket_code()),
            drain: true,
        })
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

enum ReadEnd {
    /// The stream ended after a close handshake.
    Closed,
    Error(LinkError),
    /// Nobody is listening for messages any more.
    ConsumerGone,
}

enum WriteEnd {
    /// Everything to be written was written, the close frame last.
    CloseSent,
    Error(LinkError),
}

async fn wait_close(rx: &mut watch::Receiver<Option<CloseRequest>>) -> CloseRequest {
    let request = match rx.wait_for(|c| c.is_some()).await {
        Ok(guard) => guard.clone(),
        Err(_) => None,
    };
    match request {
        Some(request) => request,
        // The sender lives in `ConnShared`, which the task holds.
        None => std::future::pending().await,
    }
}

async fn read_loop<E>(
    stream: &mut SplitStream<Ws>,
    shared: &ConnShared,
    sink: &mpsc::Sender<E>,
    wrap: &(impl Fn(Vec<u8>) -> E + Sync),
    idle_timeout: Option<Duration>,
) -> ReadEnd {
    let mut close_rx = shared.close.subscribe();
    loop {
        let next = match idle_timeout {
            Some(limit) => match tokio::time::timeout(limit, stream.next()).await {
                Ok(next) => next,
                Err(_) => return ReadEnd::Error(LinkError::IdleTimeout),
            },
            None => stream.next().await,
        };
        let data: Vec<u8> = match next {
            None => return ReadEnd::Closed,
            Some(Err(e)) => {
                return match LinkError::from_ws(e) {
                    LinkError::Closed => ReadEnd::Closed,
                    e => ReadEnd::Error(e),
                }
            }
            Some(Ok(WsMessage::Binary(data))) => data.to_vec(),
            Some(Ok(WsMessage::Text(text))) => text.as_bytes().to_vec(),
            Some(Ok(WsMessage::Close(frame))) => {
                let frame = frame.map(|f| (Some(u16::from(f.code)), f.reason.to_string()));
                *shared.peer_close.lock().unwrap() = Some(frame.unwrap_or((None, String::new())));
                // The answer is tungstenite's; this only stops the writer.
                shared.request_close(CloseRequest {
                    origin: CloseOrigin::Remote,
                    wire_code: None,
                    drain: false,
                });
                continue;
            }
            // Pings are answered by tungstenite on the next read.
            Some(Ok(_)) => continue,
        };
        if matches!(data.first(), Some(&t) if t < FIRST_SERVICE_TYPE) {
            // C++ `peer_manager::async_recv`: `if (!c->closed) recv(...)`.
            if shared.is_closed() || shared.close.borrow().is_some() {
                continue;
            }
            log::trace!(target: "p2p-link", "[{}] read {} bytes, type {}", shared.info.endpoint, data.len(), data[0]);
            tokio::select! {
                sent = sink.send(wrap(data)) => {
                    if sent.is_err() {
                        return ReadEnd::ConsumerGone;
                    }
                }
                // Closing while the consumer is busy: the message is dropped.
                _ = wait_close(&mut close_rx) => {}
            }
        } else {
            match shared.xpeers.recv(&data) {
                Ok(message) => log::debug!(
                    target: "p2p",
                    "[{}] x-peers: received {} ({} bytes)",
                    shared.info.endpoint, message.name(), data.len()
                ),
                // C++: "x-http::recv failed: ..." at warning; the connection stays.
                Err(e) => {
                    log::warn!(target: "p2p", "[{}] x-peers: recv failed: {}", shared.info.endpoint, e)
                }
            }
        }
    }
}

async fn write_one(
    sink: &mut SplitSink<Ws, WsMessage>,
    message: WsMessage,
    limit: Option<Duration>,
) -> Result<(), LinkError> {
    let write = sink.send(message);
    match limit {
        Some(limit) => match tokio::time::timeout(limit, write).await {
            Ok(result) => result.map_err(LinkError::from_ws),
            Err(_) => Err(LinkError::WriteTimeout),
        },
        None => write.await.map_err(LinkError::from_ws),
    }
}

async fn write_item(
    sink: &mut SplitSink<Ws, WsMessage>,
    item: Outgoing,
    limit: Option<Duration>,
) -> Result<(), LinkError> {
    let size = item.data.len();
    log::trace!(target: "p2p-link", "write of {size} bytes starts");
    let result = write_one(sink, WsMessage::Binary(item.data.into()), limit).await;
    log::trace!(target: "p2p-link", "write of {size} bytes ended: {:?}", result.as_ref().err());
    if let Some(done) = item.done {
        let _ = done.send(result.clone());
    }
    result
}

async fn write_loop(
    sink: &mut SplitSink<Ws, WsMessage>,
    outbox: &mut mpsc::Receiver<Outgoing>,
    shared: &ConnShared,
    config: &LinkConfig,
) -> WriteEnd {
    let mut close_rx = shared.close.subscribe();
    let mut ping = config.ping_interval.map(|every| {
        let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticks
    });
    let request = loop {
        tokio::select! {
            biased;
            request = wait_close(&mut close_rx) => break request,
            item = outbox.recv() => match item {
                Some(item) => {
                    if let Err(e) = write_item(sink, item, config.write_timeout).await {
                        return WriteEnd::Error(e);
                    }
                }
                // Every handle is gone: nothing more can be asked of the
                // connection, so it closes as a node going away does.
                None => {
                    shared.close(CloseCode::Shutdown);
                }
            },
            _ = async { ping.as_mut().unwrap().tick().await }, if ping.is_some() => {
                if let Err(e) = write_one(sink, WsMessage::Ping(Vec::new().into()), config.write_timeout).await {
                    return WriteEnd::Error(e);
                }
            }
        }
    };
    outbox.close();
    while let Ok(item) = outbox.try_recv() {
        if request.drain {
            if let Err(e) = write_item(sink, item, config.write_timeout).await {
                return WriteEnd::Error(e);
            }
        } else if let Some(done) = item.done {
            let _ = done.send(Err(LinkError::Closed));
        }
    }
    let frame = request.wire_code.map(|code| CloseFrame {
        code: WsCloseCode::from(code),
        reason: "".into(),
    });
    match request.origin {
        // The peer closed: tungstenite has queued the answer; flush it.
        CloseOrigin::Remote => match sink.flush().await {
            Ok(()) => WriteEnd::CloseSent,
            Err(e) => WriteEnd::Error(LinkError::from_ws(e)),
        },
        _ => match sink.send(WsMessage::Close(frame)).await {
            Ok(()) => WriteEnd::CloseSent,
            Err(e) => match LinkError::from_ws(e) {
                LinkError::Closed => WriteEnd::CloseSent,
                e => WriteEnd::Error(e),
            },
        },
    }
}

/// Runs a connection to its end: reads and writes concurrently, performs
/// the close handshake, and reports why it ended. Dropping the returned
/// future drops the transport.
pub(crate) async fn run<E>(
    connection: Connection,
    shared: Arc<ConnShared>,
    mut outbox: mpsc::Receiver<Outgoing>,
    inbound: mpsc::Sender<E>,
    wrap: impl Fn(Vec<u8>) -> E + Sync,
) -> DisconnectReason {
    let config = connection.config;
    let (mut sink, mut stream) = connection.ws.split();
    let reader = read_loop(&mut stream, &shared, &inbound, &wrap, config.idle_timeout);
    let writer = write_loop(&mut sink, &mut outbox, &shared, &config);
    tokio::pin!(reader, writer);
    let mut close_rx = shared.close.subscribe();
    let mut reader_done = false;
    let mut writer_done = false;
    let mut failure: Option<LinkError> = None;
    let mut clean = false;
    let deadline = tokio::time::sleep(Duration::from_secs(0));
    tokio::pin!(deadline);
    let mut armed = false;

    loop {
        tokio::select! {
            end = &mut reader, if !reader_done => {
                reader_done = true;
                match end {
                    ReadEnd::Closed => {
                        clean = true;
                        break;
                    }
                    ReadEnd::ConsumerGone => {
                        shared.close(CloseCode::Shutdown);
                        break;
                    }
                    ReadEnd::Error(e) => {
                        // Beast fails the connection with a close frame for
                        // these; give the writer a moment to send one.
                        let code = e.failure_code();
                        let first = shared.request_close(CloseRequest {
                            origin: CloseOrigin::Failure,
                            wire_code: code,
                            drain: false,
                        });
                        failure.get_or_insert(e);
                        if code.is_none() || !first || writer_done {
                            break;
                        }
                        deadline.as_mut().reset(
                            tokio::time::Instant::now() + config.close_timeout.min(Duration::from_secs(1)),
                        );
                        armed = true;
                    }
                }
            }
            end = &mut writer, if !writer_done => {
                writer_done = true;
                match end {
                    WriteEnd::CloseSent => {
                        if reader_done {
                            break;
                        }
                    }
                    WriteEnd::Error(e) => {
                        // A write that fails because the peer has already
                        // sent its close frame is not the reason it ended.
                        if shared.peer_close.lock().unwrap().is_none() {
                            if failure.is_none() {
                                shared.request_close(CloseRequest {
                                    origin: CloseOrigin::Failure,
                                    wire_code: None,
                                    drain: false,
                                });
                                failure = Some(e);
                            }
                            // A peer that closes while this side is still
                            // writing shows up as a failed write first. Its
                            // close frame, if it sent one, is still to be
                            // read: give the reader a moment to find it.
                            if reader_done || failure != Some(LinkError::Abrupt) {
                                break;
                            }
                            deadline.as_mut().reset(
                                tokio::time::Instant::now()
                                    + config.close_timeout.min(Duration::from_secs(1)),
                            );
                            armed = true;
                        }
                    }
                }
            }
            _ = wait_close(&mut close_rx), if !armed => {
                deadline.as_mut().reset(tokio::time::Instant::now() + config.close_timeout);
                armed = true;
            }
            _ = &mut deadline, if armed => break,
        }
    }

    let request = shared.close.borrow().clone();
    let peer_close = shared.peer_close.lock().unwrap().clone();
    match (request.map(|r| r.origin), peer_close) {
        (Some(CloseOrigin::Local(code)), _) => DisconnectReason::LocalClose { code, clean },
        // The peer's close frame says more than the failed write or the
        // end of the stream that came with it.
        (_, Some((code, reason))) => DisconnectReason::RemoteClose { code, reason },
        (_, None) => DisconnectReason::Error(failure.unwrap_or(LinkError::Abrupt)),
    }
}
