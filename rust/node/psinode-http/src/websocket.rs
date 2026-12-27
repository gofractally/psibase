//! `websocket.hpp`, `websocket.cpp`: a WebSocket a service holds.
//!
//! A service answers a request with a `101` handshake reply; the request's
//! socket is replaced by a [`WebSocket`] with the same number
//! (`HttpSocket::acceptWebSocket`). From then on:
//!
//! * the service sends with `socketSend(fd, bytes, text | binary)`;
//! * the service says what the socket's close frame is to carry with
//!   `socketSend(fd, payload, close)`: the frame's payload, 2 bytes of code
//!   and then the reason (`psinode_native::socket::close_payload`). Nothing
//!   is sent for it: the two are kept, and written when the socket closes
//!   unless the node gave that close a code of its own
//!   (gofractally/psibase#2817);
//! * a message from the peer is given to `x-http::recv(fd, bytes, flags)`
//!   when the service has set the socket's `recv` flag, one message for
//!   each time it sets it: the connection is not read further until the
//!   message in hand has been taken (`Sockets::lockRecv`, `onLock`);
//! * when the peer closes or the connection fails, the socket is marked
//!   for closing (`Sockets::asyncClose`); when it closes, `x-http::close`
//!   runs if the service asked for it and the socket leaves the set.
//!
//! The object here lives on the execution thread. The connection lives on
//! the I/O thread; the two talk through [`WsLink`] and the executor.
//!
//! # A WebSocket that is a peer connection
//!
//! When `x-peers` rewrites the socket's row to `P2PSocketInfo` the socket
//! is handed to the peer manager ([`Socket::enable_p2p`]): it gives itself
//! to the node's `socketP2P` callback as a [`ConnectionBase`]. From then on
//! the one connection carries two kinds of message (C++
//! `WebSocket::handleP2P`):
//!
//! * a message whose first byte is below 64 is the peer manager's: it is
//!   given to the read the manager asked for ([`ConnectionBase::async_read`]),
//!   and the connection is not read further until the manager asks again;
//! * any other message is the service's, as before (`x-http::recv`, which
//!   is `XPeers::recvP2P` for these sockets).
//!
//! Both write to the same connection: the manager with
//! [`ConnectionBase::async_write`] (binary, with a completion), the service
//! with `socketSend`. When the socket closes the service is told
//! (`x-http::close`) and the manager's pending read ends with `None`.
//!
//! # UI events (T27)
//!
//! A WebSocket can be subscribed to the node's events (`socketSubscribe`,
//! `psinode_native::ui_events`). The hub's dispatch thread gives the
//! socket's sink ([`WsSink`]) finished messages; the sink puts them in the
//! same queue the service's messages take to the connection, so what a
//! service sent first (the answer to a query) is written first. The sink
//! counts the bytes it was given that are not written yet and refuses a
//! message when that would pass [`MAX_UI_PENDING_BYTES`] or when nothing
//! was written for the events' lifetime: the hub then closes the socket
//! (`1008 "too slow"`). Nothing here runs on the node thread but making
//! the sink and telling the hub that the socket has ended.
//!
//! Usage metering: a message is counted (bytes, one message, and for an
//! inbound one the time `x-http::recv` took) against the socket's record
//! where the node thread hands it over: when it arrives from the
//! connection's task and when it is queued for it. (The C++ counts where
//! the bytes are read and written; a message queued for a connection that
//! closes before it is written is counted here and not there.)

use crate::handle_request::{call_close, proxy_service};
use crate::node::{Level, Node};
use psibase::{
    AccountNumber, Action, MethodNumber, SocketEndpoint, SocketInfo, TLSInfo, WebSocketInfo,
};
use psinode_native::block_context::BlockContext;
use psinode_native::db::Writer;
use psinode_native::db_mode::DbMode;
use psinode_native::socket::{
    close_payload, CloseCode, CloseLock, ConnectionBase, ReadHandler, Socket, SocketBase,
    SocketP2P, WriteHandler,
};
use psinode_native::transaction_context::TransactionContext;
use psinode_native::usage::{UsageField, UsageIdentity};
use psinode_native::{Error, Result};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio_tungstenite::tungstenite::Bytes;

/// How many messages of the peer manager may wait to be written to one
/// peer. The C++ queue has no bound; a peer that falls this far behind is
/// disconnected instead (as the node's own link did).
pub const P2P_OUTBOX_CAPACITY: usize = 4096;

/// The completion of a write (C++ `QueueItem::callback`): told `true` when
/// the message has been written, `false` when it will not be, exactly once
/// (dropped unwritten is `false`).
pub struct Written {
    callback: Option<WriteHandler>,
    pending: Arc<AtomicUsize>,
}

impl Written {
    pub fn done(mut self, ok: bool) {
        if let Some(callback) = self.callback.take() {
            self.pending.fetch_sub(1, Ordering::Relaxed);
            callback(ok);
        }
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            self.pending.fetch_sub(1, Ordering::Relaxed);
            callback(false);
        }
    }
}

impl std::fmt::Debug for Written {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Written")
    }
}

/// C++ `WebSocketFlags`.
pub mod web_socket_flags {
    pub const TEXT: u32 = 1;
    pub const BINARY: u32 = 2;
    /// The bytes are the payload of the socket's close frame
    /// (`psinode_native::socket::close_payload`): kept for the close, not
    /// sent. Its form is checked where the send enters the socket set,
    /// before it reaches a socket.
    pub const CLOSE: u32 = psinode_native::socket::WEB_SOCKET_CLOSE;
}

/// The most bytes of events a WebSocket may have been given and not
/// written yet. A socket that already has something waiting and would pass
/// this with the next message is too slow and is closed (a message is
/// always taken by a socket with nothing waiting, however large: one
/// block's events alone never close a socket that keeps up). The C++ bound
/// is 16,384 queue entries (`maxUiPendingEntries`, "TODO: node
/// configuration"); here it is bytes, because bytes are what the node
/// holds for the socket.
pub const MAX_UI_PENDING_BYTES: usize = 256 * 1024;

/// What the execution thread tells a WebSocket's connection.
#[derive(Debug)]
pub enum WsCommand {
    Message {
        data: Vec<u8>,
        binary: bool,
        /// The peer manager's messages have a completion.
        written: Option<Written>,
    },
    /// A binary message of the node's event hub. When it has been written
    /// the connection says so ([`CommandReceiver::ui_written`]).
    // Share an encoded broadcast across subscribers, including any pending
    // writes, while charging each connection for the full length.
    Event { data: Bytes },
    /// The message in hand was taken: read the next one.
    ReadNext,
    /// Records wait for a reader of the log ([`LogStream`]): the
    /// connection takes them.
    Pump,
    /// The socket closed on the execution thread: the close frame goes out
    /// when everything accepted before it has been written, however long
    /// that takes. What the frame carries:
    /// [`CommandReceiver::close_frame`].
    Close,
    /// The node itself closes the socket (the event hub, the health
    /// stream), with a close code and a reason of its own that the client
    /// is told, and within a second whatever the peer does.
    /// `drop_pending`: what waits to be written is dropped (the socket is
    /// too slow); otherwise it is written first.
    CloseWith {
        code: u16,
        reason: &'static str,
        drop_pending: bool,
    },
}

/// What the execution thread has for a WebSocket's connection, in order.
///
/// Plan T32: this was a `tokio::sync::mpsc` channel, which allocates its
/// first block of 32 commands and the channel itself when it is made:
/// 2.3 kB of every idle WebSocket. A queue that is empty holds nothing
/// here. One mutex acquisition per command on each side (a command is a
/// message of the service for the socket: not the path of a query); the
/// connection's task is woken through an `AtomicWaker`.
struct Commands {
    state: std::sync::Mutex<CommandState>,
    waker: futures_util::task::AtomicWaker,
    /// Bytes of events given to the socket and not written yet, and since
    /// when (milliseconds of [`clock_ms`]) the oldest of them waits.
    ui_bytes: AtomicUsize,
    ui_since: std::sync::atomic::AtomicU64,
}

/// Milliseconds since the process first asked.
fn clock_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

#[derive(Default)]
struct CommandState {
    queue: std::collections::VecDeque<WsCommand>,
    /// The socket (the sender) is gone: the connection drains and closes.
    closed: bool,
    /// The connection (the receiver) is gone: commands are dropped.
    abandoned: bool,
    /// The code and the reason the socket's service said its close frame
    /// is to carry (`socketSend` with the `close` flag), until the frame
    /// is written. It is here and not in a command because a connection
    /// also closes when the node's thread tells it nothing: when the node
    /// stops, the server tells every connection to close.
    close_said: Option<(u16, String)>,
}

impl Commands {
    fn state(&self) -> std::sync::MutexGuard<'_, CommandState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The execution thread's end.
pub struct CommandSender(Arc<Commands>);

impl CommandSender {
    /// `false`: the connection is gone and the command with it (a
    /// message's completion is told `false` as it is dropped).
    pub fn send(&self, command: WsCommand) -> bool {
        {
            let mut state = self.0.state();
            if !state.abandoned {
                state.queue.push_back(command);
                drop(state);
                self.0.waker.wake();
                return true;
            }
        }
        // Dropped outside the lock: a completion runs.
        drop(command);
        false
    }

    /// The socket's service said what the close frame is to carry
    /// (`socketSend` with the `close` flag). Nothing is sent and nothing
    /// closes: the two are kept for the frame
    /// ([`CommandReceiver::close_frame`]). A later pair replaces an
    /// earlier one.
    pub fn keep_close(&self, code: u16, reason: &str) {
        self.0.state().close_said = Some((code, reason.to_string()));
    }
}

impl Drop for CommandSender {
    fn drop(&mut self) {
        self.0.state().closed = true;
        self.0.waker.wake();
    }
}

/// The connection's end.
pub struct CommandReceiver(Arc<Commands>);

impl CommandReceiver {
    /// The next command; `None` when the socket is gone and nothing is
    /// left.
    pub fn poll_recv(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<WsCommand>> {
        use std::task::Poll;
        self.0.waker.register(cx.waker());
        let mut state = self.0.state();
        match state.queue.pop_front() {
            Some(command) => {
                if state.queue.is_empty() {
                    // An idle socket's queue holds no memory.
                    state.queue = Default::default();
                }
                Poll::Ready(Some(command))
            }
            None if state.closed => Poll::Ready(None),
            None => Poll::Pending,
        }
    }
}

impl CommandReceiver {
    /// What the socket's close frame carries. One order for every close
    /// of the connection, the same in the node program written in C++:
    ///
    /// 1. the node's own code and reason where the node has set them for
    ///    this close (`nodes`: the event hub's 1008 and 1013, a log
    ///    reader that is refused), and then nothing of the service's;
    /// 2. else what the socket's service kept
    ///    ([`CommandSender::keep_close`]), also when it is the node that
    ///    asks for the close and has no code of its own (the peer manager
    ///    closes the socket, its service takes no more messages, the node
    ///    stops);
    /// 3. else `None`: 1000 and no reason.
    pub fn close_frame(
        &self,
        nodes: Option<(u16, std::borrow::Cow<'static, str>)>,
    ) -> Option<(u16, std::borrow::Cow<'static, str>)> {
        let kept = self.0.state().close_said.take();
        nodes.or(kept.map(|(code, reason)| (code, reason.into())))
    }

    /// An event message of `bytes` bytes has been written.
    pub fn ui_written(&self, bytes: usize) {
        self.ui_written_at(bytes, clock_ms())
    }

    fn ui_written_at(&self, bytes: usize, now: u64) {
        let before = self.0.ui_bytes.fetch_sub(bytes, Ordering::SeqCst);
        if before > bytes {
            // What still waits has waited since now at the latest.
            self.0.ui_since.store(now, Ordering::Relaxed);
        }
    }
}

/// A WebSocket as the node's event hub sees it
/// (`psinode_native::ui_events::UiEventSink`; C++ the `UiEventSink` part
/// of `WebSocket`). Called on the hub's dispatch thread.
pub struct WsSink {
    key: u64,
    commands: Arc<Commands>,
    /// The hub closed the socket: nothing more is taken.
    closed: std::sync::atomic::AtomicBool,
    /// Whom the events sent to this subscriber are charged to: the
    /// socket's record when it first subscribed.
    usage: Option<psinode_native::usage_meter::UsageHandle>,
}

impl WsSink {
    /// `UiEventSink::ui_message` at the time `now` ([`clock_ms`]).
    fn message_at(&self, data: Vec<u8>, now: u64) -> bool {
        if self.closed.load(Ordering::Relaxed) {
            return true;
        }
        let bytes = data.len();
        let waiting = self.commands.ui_bytes.load(Ordering::SeqCst);
        if waiting != 0 {
            // More than its share of memory, or nothing written for as
            // long as an event may wait: too far behind.
            let lifetime = psinode_native::ui_events::LIFETIME.as_millis() as u64;
            if waiting + bytes > MAX_UI_PENDING_BYTES
                || now.saturating_sub(self.commands.ui_since.load(Ordering::Relaxed)) >= lifetime
            {
                return false;
            }
        } else {
            self.commands.ui_since.store(now, Ordering::Relaxed);
        }
        self.commands.ui_bytes.fetch_add(bytes, Ordering::SeqCst);
        let mut state = self.commands.state();
        if state.abandoned {
            // The connection is gone; the hub is told by the node thread.
            drop(state);
            self.commands.ui_bytes.fetch_sub(bytes, Ordering::SeqCst);
            return true;
        }
        state
            .queue
            .push_back(WsCommand::Event { data: data.into() });
        drop(state);
        if let Some(usage) = &self.usage {
            usage.add(UsageField::BytesOut, bytes as u64);
            usage.add(UsageField::MessagesOut, 1);
        }
        self.commands.waker.wake();
        true
    }
}

impl psinode_native::ui_events::UiEventSink for WsSink {
    fn ui_key(&self) -> u64 {
        self.key
    }

    fn ui_message(&self, data: Vec<u8>) -> bool {
        self.message_at(data, clock_ms())
    }

    fn ui_backlog(&self) -> usize {
        self.commands.ui_bytes.load(Ordering::Relaxed)
    }

    fn ui_close(&self, code: u16, reason: &'static str, drop_pending: bool) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut state = self.commands.state();
        if state.abandoned {
            return;
        }
        if drop_pending {
            // What the connection has not taken yet goes at once.
            state
                .queue
                .retain(|command| !matches!(command, WsCommand::Event { .. }));
        }
        state.queue.push_back(WsCommand::CloseWith {
            code,
            reason,
            drop_pending,
        });
        drop(state);
        self.commands.waker.wake();
    }

    fn ui_alive(&self) -> bool {
        let state = self.commands.state();
        !state.abandoned && !state.closed
    }
}

/// The most bytes of health frames a subscriber of the health stream may
/// have been given and not written yet (the backfill is 115 kB; the
/// segments of a store of a terabyte, 262 kB).
pub const MAX_HEALTH_PENDING_BYTES: usize = 4 * 1024 * 1024;
/// How long a subscriber of the health stream may go without anything
/// being written to it while frames wait: a few seconds of frames.
pub const MAX_HEALTH_PENDING_MS: u64 = 5000;

/// A subscriber of the health stream (`/native/admin/health/stream`,
/// gofractally/psibase#2396) as the sampler thread sees it. The rule of the
/// event stream's sink: nobody waits for the client. A frame is put in the
/// connection's queue at once, or refused because the client is too far
/// behind: frames already wait and either they and this one are more than
/// `max_bytes`, or nothing has been written for `max_ms`. The sampler then
/// closes the socket (`1008 "too slow"`).
pub struct HealthSink {
    /// The sender's end of the connection's queue: when the sampler
    /// forgets the subscriber the connection is told that its socket is
    /// gone, writes what waits and closes.
    sender: CommandSender,
    closed: std::sync::atomic::AtomicBool,
    max_bytes: usize,
    max_ms: u64,
}

impl HealthSink {
    pub(crate) fn broadcast(&self, data: Bytes) -> bool {
        self.frame_at(data, clock_ms())
    }

    fn frame_at(&self, data: Bytes, now: u64) -> bool {
        if self.closed.load(Ordering::Relaxed) {
            return false;
        }
        let bytes = data.len();
        let waiting = self.sender.0.ui_bytes.load(Ordering::SeqCst);
        if waiting != 0 {
            if waiting + bytes > self.max_bytes
                || now.saturating_sub(self.sender.0.ui_since.load(Ordering::Relaxed)) >= self.max_ms
            {
                return false;
            }
        } else {
            self.sender.0.ui_since.store(now, Ordering::Relaxed);
        }
        self.sender.0.ui_bytes.fetch_add(bytes, Ordering::SeqCst);
        let mut state = self.sender.0.state();
        if state.abandoned {
            drop(state);
            self.sender.0.ui_bytes.fetch_sub(bytes, Ordering::SeqCst);
            return false;
        }
        state.queue.push_back(WsCommand::Event { data });
        drop(state);
        self.sender.0.waker.wake();
        true
    }
}

impl psinode_native::health::Sink for HealthSink {
    fn frame(&self, data: Vec<u8>) -> bool {
        self.broadcast(data.into())
    }

    fn close(&self, reason: &'static str) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut state = self.sender.0.state();
        if state.abandoned {
            return;
        }
        // What the connection has not taken yet goes at once.
        state
            .queue
            .retain(|command| !matches!(command, WsCommand::Event { .. }));
        state.queue.push_back(WsCommand::CloseWith {
            code: 1008,
            reason,
            drop_pending: true,
        });
        drop(state);
        self.sender.0.waker.wake();
    }

    fn alive(&self) -> bool {
        !self.closed.load(Ordering::Relaxed) && !self.sender.0.state().abandoned
    }
}

/// The two ends of a native stream (health or deployments): the sink and
/// the connection's link. The link's key names no socket of the node's
/// socket set (the stream is the node's own, not a service's): what the
/// connection reports to the node thread under it is ignored, and a
/// message the client sends is read and dropped.
pub(crate) fn stream_link(node: &Node, max_bytes: usize, max_ms: u64) -> (Arc<HealthSink>, WsLink) {
    let key = node.next_websocket.get();
    node.next_websocket.set(key + 1);
    native_link(key, max_bytes, max_ms)
}

pub(crate) fn native_link(key: u64, max_bytes: usize, max_ms: u64) -> (Arc<HealthSink>, WsLink) {
    let (tx, rx) = commands();
    (
        Arc::new(HealthSink {
            sender: tx,
            closed: std::sync::atomic::AtomicBool::new(false),
            max_bytes,
            max_ms,
        }),
        WsLink {
            key,
            commands: rx,
            log: None,
        },
    )
}

impl Drop for CommandReceiver {
    fn drop(&mut self) {
        let left = {
            let mut state = self.0.state();
            state.abandoned = true;
            std::mem::take(&mut state.queue)
        };
        drop(left);
    }
}

fn commands() -> (CommandSender, CommandReceiver) {
    let shared = Arc::new(Commands {
        state: Default::default(),
        waker: futures_util::task::AtomicWaker::new(),
        ui_bytes: AtomicUsize::new(0),
        ui_since: std::sync::atomic::AtomicU64::new(0),
    });
    (CommandSender(shared.clone()), CommandReceiver(shared))
}

/// The connection's end of a WebSocket.
pub struct WsLink {
    /// Names the socket to the execution thread ([`on_ready`],
    /// [`on_message`], [`on_closed`]).
    pub key: u64,
    pub commands: CommandReceiver,
    /// The socket is a reader of the node's log, with this id
    /// ([`LogStream`]): the connection serves it itself.
    pub log: Option<(Arc<LogStream>, u64)>,
}

/// The node's log as a reader's socket sees it (`/native/admin/log`; C++
/// `LogQueue`, x-admin's log page). The node's binary owns the log and
/// gives these; every one may be called on any thread.
///
/// The reader is sent nothing until it has sent a configuration, a text
/// message `{"filter": <text>, "format": <text>}`; each record is then one
/// text message. A configuration that does not parse closes the socket
/// with code 1008 and the reason as text.
pub struct LogStream {
    /// A reader has connected. The second argument is called, on a thread
    /// that logs, when a record is put on the reader's empty queue.
    pub open: Box<dyn Fn(u64, Box<dyn Fn() + Send + Sync>) + Send + Sync>,
    /// A message from the reader. `Err`: the reason to close with.
    pub configure: Box<dyn Fn(u64, &str) -> std::result::Result<(), String> + Send + Sync>,
    /// Gives the reader's records to the function, oldest first, while it
    /// answers `true` (taken).
    pub deliver: Box<dyn Fn(u64, &mut dyn FnMut(&[u8]) -> bool) + Send + Sync>,
    /// The reader is gone.
    pub close: Box<dyn Fn(u64) + Send + Sync>,
    /// Each record is a binary message, not a text message (the stream of
    /// state deltas, `extra_streams`).
    pub binary: bool,
    /// Records are taken from the source while fewer than this many wait
    /// to be written to the reader: what a reader that does not read can
    /// make the connection hold.
    pub outbox: usize,
}

/// The link of a reader of the log. Like the health stream's, its key
/// names no socket of the node's socket set: the connection does all of
/// it (`server.rs`), on its own thread, and takes records only when it has
/// room for them, so nobody waits for a reader.
pub(crate) fn log_link(node: &Node, log: &Arc<LogStream>) -> WsLink {
    // (An id of the process: the log's readers are not one node thread's.)
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let key = node.next_websocket.get();
    node.next_websocket.set(key + 1);
    let (tx, rx) = commands();
    (log.open)(
        id,
        Box::new(move || {
            tx.send(WsCommand::Pump);
        }),
    );
    WsLink {
        key,
        commands: rx,
        log: Some((log.clone(), id)),
    }
}

/// C++ `WebSocket::P2PState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum P2PState {
    Off,
    /// Handed over while a read was in progress.
    Reading,
    /// A peer message arrived before the manager asked for one.
    MessageReady,
    Running,
}

pub struct WebSocket {
    base: SocketBase,
    node: Weak<Node>,
    info: WebSocketInfo,
    key: u64,
    commands: CommandSender,
    /// The message in hand: it waits for the service to ask for one, or
    /// for the peer manager's next read.
    input: RefCell<Option<(Vec<u8>, bool)>>,
    p2p_state: Cell<P2PState>,
    /// C++ `readCallback`: the peer manager's read.
    read_callback: RefCell<Option<ReadHandler>>,
    /// The peer manager's messages that are not written yet.
    p2p_pending: Arc<AtomicUsize>,
    /// `x-http::recv` failed on the last message the service was given.
    recv_failed: Cell<bool>,
    /// Held from the handshake reply until the connection is a WebSocket,
    /// so that the socket does not close in between.
    setup: RefCell<Option<CloseLock>>,
    /// C++ `state == StateType::normal`.
    normal: Cell<bool>,
    /// What the node's event hub sends this socket's events to: made when
    /// a service first subscribes the socket (C++ `uiSubscribedOnce`), so
    /// a WebSocket that never subscribes holds nothing for it.
    ui_sink: RefCell<Option<Arc<WsSink>>>,
}

impl WebSocket {
    /// C++ `WebSocket(server, info)`: `toWebSocketInfo` of the socket it
    /// replaces (an `HttpSocket` or an `HttpClientSocket`).
    pub(crate) fn new(
        node: &Rc<Node>,
        endpoint: Option<SocketEndpoint>,
        tls: Option<TLSInfo>,
        setup: CloseLock,
    ) -> (Rc<WebSocket>, WsLink) {
        let key = node.next_websocket.get();
        node.next_websocket.set(key + 1);
        let (tx, rx) = commands();
        let socket = Rc::new(WebSocket {
            base: SocketBase::new(),
            node: Rc::downgrade(node),
            info: WebSocketInfo { endpoint, tls },
            key,
            commands: tx,
            input: RefCell::new(None),
            p2p_state: Cell::new(P2PState::Off),
            read_callback: RefCell::new(None),
            p2p_pending: Arc::new(AtomicUsize::new(0)),
            recv_failed: Cell::new(false),
            setup: RefCell::new(Some(setup)),
            normal: Cell::new(true),
            ui_sink: RefCell::new(None),
        });
        node.websockets.borrow_mut().insert(key, socket.clone());
        (
            socket,
            WsLink {
                key,
                commands: rx,
                log: None,
            },
        )
    }

    /// C++ `WebSocket::handleP2P`: whether the message in hand is the peer
    /// manager's. If it is, it is given to the manager's read, or kept for
    /// the read the manager is about to ask for; the connection is not
    /// read further meanwhile.
    fn handle_p2p(&self) -> bool {
        let is_p2p = matches!(&*self.input.borrow(), Some((data, _)) if data.first().is_some_and(|b| *b < 64));
        if !is_p2p {
            return false;
        }
        let callback = self.read_callback.borrow_mut().take();
        if let Some(callback) = callback {
            self.p2p_state.set(P2PState::Running);
            let (data, _) = self.input.borrow_mut().take().expect("checked");
            callback(Some(data));
            true
        } else if self.p2p_state.get() == P2PState::Reading {
            self.p2p_state.set(P2PState::MessageReady);
            true
        } else {
            false
        }
    }

    /// C++ `uiClosed`: the socket has ended, however it ended: the hub is
    /// told, if the socket was ever subscribed.
    fn ui_closed(&self) {
        let Some(sink) = self.ui_sink.borrow_mut().take() else {
            return;
        };
        sink.closed.store(true, Ordering::SeqCst);
        if let Some(node) = self.node.upgrade() {
            if let Some(hub) = node.system.ui_events.borrow().as_ref() {
                hub.unsubscribe(sink.key);
            }
        }
    }

    /// The peer manager's read ends: the socket has closed.
    fn end_read(&self) {
        let callback = self.read_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(None);
        }
    }

    fn count_out(&self, bytes: usize) {
        if let Some(usage) = self.base.usage() {
            usage.add(UsageField::BytesOut, bytes as u64);
            usage.add(UsageField::MessagesOut, 1);
        }
    }

    /// C++ `WebSocket::handleMessage`: `x-http::recv` with the message.
    fn handle_message(self: &Rc<Self>, node: &Rc<Node>, lock: CloseLock) {
        let Some((data, binary)) = self.input.borrow_mut().take() else {
            return;
        };
        // Usage metering: the wall clock of handling this message
        let usage = self.base.usage();
        let usage_start = std::time::Instant::now();
        let flags = if binary {
            web_socket_flags::BINARY
        } else {
            web_socket_flags::TEXT
        };
        let result = (|| -> Result<()> {
            let bc = BlockContext::new(
                &node.system,
                node.system.shared_database.get_head(),
                node.writer.clone(),
                true,
            )?;
            bc.start(None, AccountNumber::default(), 0, 0)?;
            *bc.usage.borrow_mut() = usage.clone();
            // No trace is kept of a message's handling: nobody is given it.
            let tc = TransactionContext::untraced(
                &bc,
                Rc::new(psibase::SignedTransaction::default()),
                DbMode::rpc(),
            );
            node.sockets.set_owner(lock, &tc.owned_sockets);
            let action = Action {
                sender: AccountNumber::default(),
                service: proxy_service(),
                method: MethodNumber::default(),
                rawData: psio::to_pssz(&(self.base.id.get(), data, flags)),
            };
            let result = tc.exec_export(psizam::engine::EntryPoint::Recv, action);
            if result.is_err() {
                tc.set_failed();
            }
            result
        })();
        self.recv_failed.set(result.is_err());
        if let Some(usage) = &usage {
            usage.add_time(UsageField::RequestNs, usage_start.elapsed());
        }
        match result {
            Ok(()) => node.log(Level::Debug, "x-http::recv succeeded"),
            Err(e) => node.log(Level::Warning, &format!("x-http::recv failed: {e}")),
        }
        let _ = self.commands.send(WsCommand::ReadNext);
        node.drain_local();
    }
}

impl Socket for WebSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }
    fn can_auto_close(&self) -> bool {
        true
    }
    fn info(&self) -> SocketInfo {
        SocketInfo::WebSocketInfo(self.info.clone())
    }
    fn send(self: Rc<Self>, _writer: &Writer, data: &[u8], flags: u32) -> Result<()> {
        if flags == web_socket_flags::CLOSE {
            // Nothing is sent and nothing closes: the code and the reason
            // are kept for the close frame. A later payload replaces an
            // earlier one. (The socket set has checked the payload's form
            // already, where the send entered it; the same check reads
            // the two out here.)
            let (code, reason) = close_payload(data)?;
            // A payload given after the socket's close was asked (`closed`:
            // `on_close` has been called, as C++ `closeAsked`) is checked
            // and not kept: what the frame carries does not depend on how
            // far the close has come when a late payload arrives. `normal`
            // alone does not say it: it holds until the job that
            // `on_close` posts has run.
            if self.normal.get() && !self.base.closed.get() {
                self.commands.keep_close(code, reason);
            }
            return Ok(());
        }
        if flags != web_socket_flags::BINARY && flags != web_socket_flags::TEXT {
            return Err(Error::msg(format!("Invalid websocket flags: {flags}")));
        }
        if self.normal.get() {
            self.count_out(data.len());
            let _ = self.commands.send(WsCommand::Message {
                data: data.to_vec(),
                binary: flags == web_socket_flags::BINARY,
                written: None,
            });
        }
        Ok(())
    }
    fn ui_event_sink(&self) -> Option<Arc<dyn psinode_native::ui_events::UiEventSink>> {
        if !self.normal.get() {
            return None;
        }
        static NEXT_SINK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let sink = self
            .ui_sink
            .borrow_mut()
            .get_or_insert_with(|| {
                Arc::new(WsSink {
                    key: NEXT_SINK.fetch_add(1, Ordering::Relaxed),
                    commands: self.commands.0.clone(),
                    closed: std::sync::atomic::AtomicBool::new(false),
                    usage: self.base.usage(),
                })
            })
            .clone();
        Some(sink)
    }
    fn on_lock(self: Rc<Self>, lock: CloseLock) {
        let Some(node) = self.node.upgrade() else {
            return;
        };
        node.post_local(Box::new(move |node| {
            // The message waited for the service; meanwhile the socket may
            // have become a peer connection and the message be the peer
            // manager's (C++ `onLock`). The lock is released unused then.
            if self.handle_p2p() {
                return;
            }
            self.handle_message(node, lock)
        }));
    }
    fn supports_p2p(&self) -> bool {
        true
    }
    fn enable_p2p(self: Rc<Self>, connect: &SocketP2P) {
        if self.p2p_state.get() != P2PState::Off {
            return;
        }
        // Usage metering: from here on the connection is a peer's.
        // Everything it carries, in both directions, belongs to the owner
        // of the connection, also if the peer logged in with an account.
        // What the connection cost before this point (the HTTP request
        // that asked for the upgrade) stays where it was charged.
        // Connections this node opened get their record here too.
        if let Some(meter) = self
            .node
            .upgrade()
            .and_then(|node| node.system.usage_meter())
        {
            self.base
                .set_usage(meter.find(&UsageIdentity::peer(self.info.endpoint.as_ref())));
        }
        // A read is in progress: the connection reads from the handshake
        // on, and after every message a service has taken.
        self.p2p_state.set(P2PState::Reading);
        connect(self);
    }
    fn on_close(self: Rc<Self>, _message: Option<String>) {
        let Some(node) = self.node.upgrade() else {
            return;
        };
        node.post_local(Box::new(move |node| {
            self.normal.set(false);
            self.setup.borrow_mut().take();
            self.ui_closed();
            call_close(node, &*self);
            let _ = self.commands.send(WsCommand::Close);
            node.websockets.borrow_mut().remove(&self.key);
            // C++: the close ends in `error(closed)`, which ends the peer
            // manager's read; the service was told first.
            self.end_read();
        }));
    }
    fn abandon(&self) {
        self.normal.set(false);
        self.ui_closed();
        // The lock is of a socket set that has stopped.
        self.setup.borrow_mut().take();
        self.read_callback.borrow_mut().take();
        let _ = self.commands.send(WsCommand::Close);
    }
}

impl ConnectionBase for WebSocket {
    /// C++ `WebSocket::async_write`.
    fn async_write(&self, data: Vec<u8>, callback: Option<WriteHandler>) {
        let waiting = self.p2p_pending.fetch_add(1, Ordering::Relaxed);
        let written = Written {
            callback: Some(callback.unwrap_or_else(|| Box::new(|_| {}))),
            pending: self.p2p_pending.clone(),
        };
        if !self.normal.get() {
            // (C++: the write loop of a socket that is closing clears the
            // outbox with an error.)
            written.done(false);
            return;
        }
        if waiting >= P2P_OUTBOX_CAPACITY {
            if let Some(node) = self.node.upgrade() {
                node.log(
                    Level::Warning,
                    &format!(
                        "socket {}: the peer does not read: {P2P_OUTBOX_CAPACITY} messages are waiting; disconnecting",
                        self.base.id.get()
                    ),
                );
            }
            written.done(false);
            self.close(CloseCode::Error);
            return;
        }
        self.count_out(data.len());
        // A failed send drops the command, which reports the write as
        // not done.
        let _ = self.commands.send(WsCommand::Message {
            data,
            binary: true,
            written: Some(written),
        });
    }

    /// C++ `WebSocket::async_read`.
    fn async_read(&self, callback: ReadHandler) {
        debug_assert!(self.p2p_state.get() != P2PState::Off);
        match self.p2p_state.get() {
            P2PState::MessageReady => {
                self.p2p_state.set(P2PState::Running);
                let message = self.input.borrow_mut().take();
                match message {
                    Some((data, _)) => callback(Some(data)),
                    None => callback(None),
                }
            }
            // The read that was in progress at the hand-over.
            P2PState::Reading if self.normal.get() => {
                *self.read_callback.borrow_mut() = Some(callback);
            }
            _ if self.normal.get() => {
                *self.read_callback.borrow_mut() = Some(callback);
                let _ = self.commands.send(WsCommand::ReadNext);
            }
            // (C++: the read of a closed stream fails.)
            _ => callback(None),
        }
    }

    /// C++ `WebSocket::close(close_code)`. (The code is not sent: "TODO:
    /// propagate code" there.)
    fn close(&self, _code: CloseCode) {
        if !self.normal.get() {
            return;
        }
        let Some(node) = self.node.upgrade() else {
            return;
        };
        if let Some(socket) = find(&node, self.key) {
            let socket: Rc<dyn Socket> = socket;
            node.sockets.async_close(&socket);
        }
    }

    fn endpoint(&self) -> String {
        self.info
            .endpoint
            .as_ref()
            .map(|e| e.to_string())
            .unwrap_or_default()
    }

    fn socket(&self) -> i32 {
        self.base.id.get()
    }

    fn usage_record(&self) -> Option<psinode_native::usage_meter::UsageHandle> {
        self.base.usage()
    }
}

fn find(node: &Node, key: u64) -> Option<Rc<WebSocket>> {
    node.websockets.borrow().get(&key).cloned()
}

/// The connection has become a WebSocket (C++ `WebSocket::setImpl`).
pub fn on_ready(node: &Rc<Node>, key: u64) {
    if let Some(socket) = find(node, key) {
        let lock = socket.setup.borrow_mut().take();
        drop(lock);
        node.drain_local();
    }
}

/// A message arrived. The connection reads no further until it is told to
/// ([`WsCommand::ReadNext`]).
pub fn on_message(node: &Rc<Node>, key: u64, data: Vec<u8>, binary: bool) {
    let Some(socket) = find(node, key) else {
        return;
    };
    node.work.count(crate::node::Work::SocketMessages);
    if let Some(usage) = socket.base.usage() {
        usage.add(UsageField::BytesIn, data.len() as u64);
        usage.add(UsageField::MessagesIn, 1);
    }
    *socket.input.borrow_mut() = Some((data, binary));
    if socket.handle_p2p() {
        node.drain_local();
        return;
    }
    let lock = node.sockets.lock_recv(&*socket);
    if lock.is_held() {
        socket.handle_message(node, lock);
    } else if socket.recv_failed.get() && socket.normal.get() {
        // The service failed on this socket's last message and has not
        // asked for another (a service asks for the next message at the
        // end of the call that handles one): nobody will take this one, or
        // anything after it, and the connection would not even be seen to
        // end, because it is not read while a message waits. The C++ node
        // keeps such a socket until it stops (`NOTES.md`, "In the C++");
        // this node closes it.
        node.log(
            Level::Warning,
            &format!(
                "socket {}: the service failed on the last message and takes no more: closing",
                socket.base.id.get()
            ),
        );
        let socket: Rc<dyn Socket> = socket;
        node.sockets.async_close(&socket);
        node.drain_local();
    }
    // Otherwise the service has not asked for a message: `on_lock` when it
    // does.
}

/// The peer closed, or the connection failed (C++ `WebSocket::error`).
pub fn on_closed(node: &Rc<Node>, key: u64) {
    node.work.count(crate::node::Work::SocketCloses);
    let Some(socket) = find(node, key) else {
        node.deployment_feed.borrow_mut().disconnected(key);
        return;
    };
    let was_normal = socket.normal.replace(false);
    socket.setup.borrow_mut().take();
    socket.ui_closed();
    // C++ `WebSocket::error`: the peer manager's read ends first.
    socket.end_read();
    if was_normal {
        let socket: Rc<dyn Socket> = socket;
        node.sockets.async_close(&socket);
    }
    node.drain_local();
}

#[cfg(test)]
mod ui_sink_tests {
    //! The sink of a WebSocket: what it takes, and when it says it is too
    //! far behind (the owner's rule: a subscriber is closed the moment it
    //! would need more than a fixed share of memory; nobody waits for it).
    use super::*;
    use psinode_native::ui_events::UiEventSink;

    fn pair() -> (WsSink, CommandSender, CommandReceiver) {
        let (tx, rx) = commands();
        let sink = WsSink {
            key: 7,
            commands: tx.0.clone(),
            closed: std::sync::atomic::AtomicBool::new(false),
            usage: None,
        };
        (sink, tx, rx)
    }

    fn next(rx: &mut CommandReceiver) -> Option<WsCommand> {
        let waker = futures_util::task::noop_waker();
        let mut cx = std::task::Context::from_waker(&waker);
        match rx.poll_recv(&mut cx) {
            std::task::Poll::Ready(command) => command,
            std::task::Poll::Pending => None,
        }
    }

    #[test]
    fn a_socket_that_keeps_up_takes_anything_and_one_that_is_behind_has_a_fixed_share() {
        let (sink, _tx, mut rx) = pair();
        assert!(sink.ui_alive());
        assert_eq!(sink.ui_backlog(), 0);
        // With nothing waiting, a message of any size is taken: one
        // block's events alone never end a socket
        assert!(sink.ui_message(vec![0; 2 * MAX_UI_PENDING_BYTES]));
        assert_eq!(sink.ui_backlog(), 2 * MAX_UI_PENDING_BYTES);
        // With that waiting, nothing more is: it has more than its share
        assert!(!sink.ui_message(vec![0; 1]));
        assert_eq!(sink.ui_backlog(), 2 * MAX_UI_PENDING_BYTES);
        // The connection writes it: there is room again
        assert!(
            matches!(next(&mut rx), Some(WsCommand::Event { data }) if data.len() == 2 * MAX_UI_PENDING_BYTES)
        );
        rx.ui_written(2 * MAX_UI_PENDING_BYTES);
        assert_eq!(sink.ui_backlog(), 0);
        // Up to its share while something waits, and not a byte more
        assert!(sink.ui_message(vec![0; 1000]));
        assert!(sink.ui_message(vec![0; MAX_UI_PENDING_BYTES - 1000]));
        assert!(!sink.ui_message(vec![0; 1]));
        assert_eq!(sink.ui_backlog(), MAX_UI_PENDING_BYTES);
        // What it was not given is not in its queue
        assert!(matches!(next(&mut rx), Some(WsCommand::Event { data }) if data.len() == 1000));
        assert!(matches!(next(&mut rx), Some(WsCommand::Event { .. })));
        assert!(next(&mut rx).is_none());
    }

    #[test]
    fn nothing_written_for_the_lifetime_is_too_slow() {
        let lifetime = psinode_native::ui_events::LIFETIME.as_millis() as u64;
        let (sink, _tx, rx) = pair();
        // Given at 1,000 and at 3,000; nothing is written
        assert!(sink.message_at(vec![0; 10], 1000));
        assert!(sink.message_at(vec![0; 10], 3000));
        // Just before the first has waited for as long as an event may:
        // still taken. At that moment: refused, and nothing is queued
        assert!(sink.message_at(vec![0; 10], 1000 + lifetime - 1));
        assert!(!sink.message_at(vec![0; 10], 1000 + lifetime));
        assert_eq!(sink.ui_backlog(), 30);
        // A socket that made progress is measured from then
        rx.ui_written_at(10, 1000 + lifetime);
        assert!(sink.message_at(vec![0; 10], 1000 + lifetime + 1));
        assert!(sink.message_at(vec![0; 10], 1000 + 2 * lifetime - 1));
        assert!(!sink.message_at(vec![0; 10], 1000 + 2 * lifetime));
        // One that wrote everything starts again with the next message,
        // however long it was idle
        rx.ui_written_at(40, 1000 + 2 * lifetime);
        assert_eq!(sink.ui_backlog(), 0);
        assert!(sink.message_at(vec![0; 10], 100 * lifetime));
        assert!(sink.message_at(vec![0; 10], 101 * lifetime - 1));
        assert!(!sink.message_at(vec![0; 10], 101 * lifetime));
    }

    #[test]
    fn closing_drops_what_waits_or_writes_it_first() {
        // Too slow: the events that wait go, the service's messages stay,
        // and the close says why
        let (sink, tx, mut rx) = pair();
        assert!(tx.send(WsCommand::Message {
            data: b"answer".to_vec(),
            binary: true,
            written: None
        }));
        assert!(sink.ui_message(vec![1; 10]));
        assert!(sink.ui_message(vec![2; 10]));
        sink.ui_close(1008, "too slow", true);
        // Nothing more is taken, and it is not an error to offer it
        assert!(sink.ui_message(vec![3; 10]));
        assert!(matches!(next(&mut rx), Some(WsCommand::Message { .. })));
        assert!(matches!(
            next(&mut rx),
            Some(WsCommand::CloseWith {
                code: 1008,
                reason: "too slow",
                drop_pending: true
            })
        ));
        assert!(next(&mut rx).is_none());
        // Closed twice is closed once
        sink.ui_close(1008, "too slow", true);
        assert!(next(&mut rx).is_none());

        // One too many: what waits is written first
        let (sink, _tx, mut rx) = pair();
        assert!(sink.ui_message(vec![1; 10]));
        sink.ui_close(1013, "too many subscribers", false);
        assert!(matches!(next(&mut rx), Some(WsCommand::Event { .. })));
        assert!(matches!(
            next(&mut rx),
            Some(WsCommand::CloseWith {
                code: 1013,
                reason: "too many subscribers",
                drop_pending: false
            })
        ));

        // The connection is gone: the sink is not alive, takes nothing
        // and holds nothing
        let (sink, _tx, rx) = pair();
        drop(rx);
        assert!(!sink.ui_alive());
        assert!(sink.ui_message(vec![0; 10]));
        assert_eq!(sink.ui_backlog(), 0);
        // The socket is gone
        let (sink, tx, _rx) = pair();
        drop(tx);
        assert!(!sink.ui_alive());
    }
}

#[cfg(test)]
mod close_frame_tests {
    //! What a service says in its socket's close frame
    //! (gofractally/psibase#2817). `socketSend` with the `close` flag
    //! gives the payload of the frame: 2 bytes of code, big-endian, then
    //! the reason. The node keeps the two and writes them when the socket
    //! closes, in place of 1000 and no reason, unless the node gave that
    //! close a code of its own. A payload that is not of this form fails
    //! the send where the service made it, whatever socket it names.
    //!
    //! Each test has a node with an empty database and one WebSocket in
    //! its socket set. It does what a service's `socketSend` and
    //! `socketSetFlags` do below the host functions ([`Sockets::send`],
    //! [`Sockets::set_flags`]), then runs the socket's connection
    //! (`server::websocket_session`) against a client and compares the
    //! bytes that client read with the frames it is to get.
    //!
    //! [`Sockets::send`]: psinode_native::socket::Sockets::send
    //! [`Sockets::set_flags`]: psinode_native::socket::Sockets::set_flags
    use super::*;
    use psinode_native::error::Cause;
    use psinode_native::socket::{
        socket_flags, SocketAutoCloseSet, SocketRouter, Sockets, WASI_ERRNO_BADF,
    };
    use tokio_tungstenite::tungstenite::protocol::Role;

    /// `WebSocketFlags` (`WebSocket.hpp`), as a service passes them.
    const TEXT: u32 = 1;
    const BINARY: u32 = 2;
    const CLOSE: u32 = 8;

    const NO_CODE: &str = "a close frame's payload starts with its 2-byte code";
    const NOT_A_SERVICES_CODE: &str = "a service's close code is 4000 to 4999";
    const REASON: &str = "a close frame's reason is at most 123 bytes of UTF-8";

    /// The socket of the request that asked for the upgrade: the WebSocket
    /// takes its place and its number (`accept_web_socket`).
    struct Request(SocketBase);

    impl Socket for Request {
        fn base(&self) -> &SocketBase {
            &self.0
        }
        fn can_auto_close(&self) -> bool {
            true
        }
        fn send(self: Rc<Self>, _writer: &Writer, _data: &[u8], _flags: u32) -> Result<()> {
            Ok(())
        }
        fn info(&self) -> SocketInfo {
            SocketInfo::WebSocketInfo(WebSocketInfo {
                endpoint: None,
                tls: None,
            })
        }
    }

    /// What the connection tells the node thread (that it is a WebSocket,
    /// that it has ended) goes nowhere: the test says the first itself
    /// ([`on_ready`]), and the socket has left the set before the second.
    struct NotTold;

    impl crate::node::Executor for NotTold {
        fn post(&self, _job: crate::node::Job) -> bool {
            true
        }
    }

    /// Jobs for the node's thread, kept until the test runs them.
    #[derive(Default)]
    struct Kept(std::sync::Mutex<Vec<crate::node::Job>>);

    impl crate::node::Executor for Kept {
        fn post(&self, job: crate::node::Job) -> bool {
            self.0.lock().unwrap().push(job);
            true
        }
    }

    /// A second socket set, as the thread that executes blocks has one: it
    /// holds no connection's socket, so the WebSocket's number names a
    /// socket of another thread there, and a send to it becomes plain data
    /// for the node's thread (`SocketRouter`). Both sets are the test's own
    /// thread's here; the way from one to the other is the one between
    /// threads.
    struct Elsewhere {
        sockets: Rc<Sockets>,
        /// What was given to the node's thread and is not done yet.
        given: Arc<Kept>,
    }

    impl Elsewhere {
        /// `socketSend(fd, data, flags)` of a service that runs there.
        fn send(&self, held: &Held, data: &[u8], flags: u32) -> Result<i32> {
            self.sockets
                .send(&held.node.writer, held.fd, data, flags, None)
        }

        /// How many sends the node's thread was given and has not done.
        fn given(&self) -> usize {
            self.given.0.lock().unwrap().len()
        }

        /// The node's thread does what it was given.
        fn arrive(&self, held: &Held) {
            let jobs = std::mem::take(&mut *self.given.0.lock().unwrap());
            for job in jobs {
                job(&held.node);
            }
        }
    }

    /// A node and one WebSocket that a service holds.
    struct Held {
        node: Rc<Node>,
        socket: Rc<WebSocket>,
        fd: i32,
        /// The connection's end, until the connection runs.
        link: Option<WsLink>,
        /// The database is in it (last, so that it goes last).
        _dir: tempfile::TempDir,
    }

    impl Held {
        fn new() -> Held {
            Held::make(false).0
        }

        /// The same, and a second socket set that does not hold the
        /// WebSocket ([`Elsewhere`]).
        fn and_elsewhere() -> (Held, Elsewhere) {
            let (held, elsewhere) = Held::make(true);
            (held, elsewhere.expect("asked for"))
        }

        fn make(elsewhere: bool) -> (Held, Option<Elsewhere>) {
            let dir = tempfile::tempdir().unwrap();
            let shared = psinode_native::db::SharedDatabase::open(
                &dir.path().join("db"),
                &psinode_storage::DatabaseConfig::with_sizes(1 << 27),
                psinode_storage::OpenMode::CreateNew,
            )
            .unwrap();
            // (Before the node is made: each set looks for a socket table
            // that starts empty.)
            let other = elsewhere.then(|| Sockets::new(shared.clone()).unwrap());
            let system = Rc::new(psinode_native::system_context::SystemContext::new(
                shared.clone(),
                psinode_native::vm_engine::WasmCache::new(16, None).unwrap(),
            ));
            let node = Node::new(
                system,
                shared.create_writer(),
                crate::handle_request::HttpConfig::new(-1, None),
                &psibase::HostConfigRow {
                    hostVersion: String::new(),
                    config: String::new(),
                },
                Box::new(|_, _| {}),
            )
            .unwrap();
            // As `attach_block_thread` and the node binary do it, before
            // the node has a socket another thread could name.
            let other = other.map(|sockets| {
                let router = SocketRouter::new();
                let given = Arc::new(Kept::default());
                sockets.attach_router(router.clone());
                sockets.set_reserved_only();
                node.attach_router(&router, given.clone()).unwrap();
                Elsewhere { sockets, given }
            });
            // As `accept_web_socket` does it: the WebSocket replaces the
            // request's socket, under a lock that is held until the
            // connection says it is a WebSocket.
            let request: Rc<dyn Socket> = Rc::new(Request(SocketBase::new()));
            node.sockets
                .add(&node.writer, &request, None, None)
                .unwrap();
            let lock = node.sockets.lock_close(&*request);
            assert!(lock.is_held());
            let (socket, link) = WebSocket::new(&node, None, None, lock);
            node.sockets
                .replace(&node.writer, &*request, socket.clone() as Rc<dyn Socket>)
                .unwrap();
            on_ready(&node, link.key);
            let fd = socket.base.id.get();
            assert!(node.sockets.get(fd).is_some());
            let held = Held {
                node,
                socket,
                fd,
                link: Some(link),
                _dir: dir,
            };
            (held, other)
        }

        /// A service's `socketSend(fd, data, flags)`.
        fn send(&self, data: &[u8], flags: u32) -> Result<i32> {
            self.node
                .sockets
                .send(&self.node.writer, self.fd, data, flags, None)
        }

        /// A service says what its close frame is to carry:
        /// `socketSend(fd, code and reason, close)`.
        fn say(&self, code: u16, reason: &[u8]) -> Result<i32> {
            self.send(&[&code.to_be_bytes()[..], reason].concat(), CLOSE)
        }

        /// A service's ordinary close, as far as the service's own run
        /// takes it: `x-http::asyncClose` sets the socket's `autoClose`
        /// flag, and the socket's close begins because nothing holds it
        /// open. (It also asks to be told of the close, `notifyClose`;
        /// there is no x-http here to tell.) The socket is in the set
        /// until the node's thread has done the rest ([`Held::close`]).
        fn ask_close(&self) {
            let owner = SocketAutoCloseSet::new();
            let flag = socket_flags::AUTO_CLOSE;
            assert_eq!(
                self.node
                    .sockets
                    .set_flags(self.fd, flag, flag, &owner, None),
                0
            );
            assert!(self.node.sockets.get(self.fd).is_some());
        }

        /// A service's ordinary close, all of it.
        fn close(&self) {
            self.ask_close();
            self.node.drain_local();
            assert!(
                self.node.sockets.get(self.fd).is_none(),
                "a closed socket leaves the set"
            );
        }

        /// Whether nothing waits for the connection.
        fn nothing_waits(&mut self) -> bool {
            let waker = futures_util::task::noop_waker();
            let mut cx = std::task::Context::from_waker(&waker);
            let commands = &mut self.link.as_mut().expect("not run yet").commands;
            commands.poll_recv(&mut cx).is_pending()
        }

        /// Runs the socket's connection, as the server does after a
        /// `101`, against a client that reads to the end of the close
        /// frame and then goes. The bytes that client read.
        fn written(&mut self) -> Vec<u8> {
            self.connection(false)
        }

        /// The same, when the node stops: its server tells the connection
        /// so, and the node's thread tells it nothing.
        fn written_at_stop(&mut self) -> Vec<u8> {
            self.connection(true)
        }

        fn connection(&mut self, node_stops: bool) -> Vec<u8> {
            let link = self.link.take().expect("the connection runs once");
            let (ours, theirs) = tokio::io::duplex(64 * 1024);
            let (shared, stop) = crate::server::Shared::for_test(Arc::new(NotTold));
            if node_stops {
                crate::server::Shared::close_listeners_for_test(&stop);
            }
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap();
            runtime.block_on(async {
                let connection = crate::server::websocket_session(
                    Box::new(ours),
                    Vec::new(),
                    link,
                    shared,
                    Role::Server,
                );
                let both = async { tokio::join!(connection, to_the_close_frame(theirs)).1 };
                // (So that a connection that never closes fails the test
                // instead of holding it.)
                tokio::time::timeout(std::time::Duration::from_secs(30), both)
                    .await
                    .expect("the connection wrote no close frame and did not end")
            })
        }
    }

    /// The client: every byte the node writes, up to the end of the first
    /// close frame or of the stream.
    async fn to_the_close_frame(mut stream: tokio::io::DuplexStream) -> Vec<u8> {
        use tokio::io::AsyncReadExt;
        let mut all = Vec::new();
        loop {
            let mut head = [0u8; 2];
            if stream.read_exact(&mut head).await.is_err() {
                return all;
            }
            all.extend_from_slice(&head);
            // A server's frame is not masked, and none of these tests'
            // frames needs the longer forms of the length.
            assert!(head[1] < 126, "{head:?}");
            let mut payload = vec![0u8; usize::from(head[1])];
            if stream.read_exact(&mut payload).await.is_err() {
                return all;
            }
            all.extend_from_slice(&payload);
            if head[0] & 0x0f == 8 {
                return all;
            }
        }
    }

    /// One whole frame as a server writes it. Opcodes: 1 text, 2 binary,
    /// 8 close.
    fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
        assert!(payload.len() < 126);
        let mut frame = vec![0x80 | opcode, payload.len() as u8];
        frame.extend_from_slice(payload);
        frame
    }

    fn close_frame(code: u16, reason: &str) -> Vec<u8> {
        frame(8, &[&code.to_be_bytes()[..], reason.as_bytes()].concat())
    }

    /// The send failed, with exactly these words, and the failure is of
    /// what the caller gave (the cause `argument`), not the node's own.
    fn refused(result: Result<i32>, words: &str) {
        match result {
            Err(e) => {
                assert_eq!(e.to_string(), words);
                assert_eq!(e.cause(), Some(Cause::Argument), "the cause of: {words}");
            }
            Ok(answer) => panic!("accepted (answer {answer}); it is to be refused: {words}"),
        }
    }

    #[test]
    fn a_services_close_carries_the_code_and_the_reason_it_kept() {
        let mut held = Held::new();
        assert_eq!(held.say(4001, b"try again").unwrap(), 0);
        // The node keeps the two and does nothing else: nothing is given
        // to the connection, and the socket is as open as it was
        assert!(held.nothing_waits());
        assert!(held.node.sockets.get(held.fd).is_some());
        held.close();
        // One frame: close (0x88), 11 bytes, 4001 (0x0fa1), the reason
        assert_eq!(held.written(), b"\x88\x0b\x0f\xa1try again");
    }

    #[test]
    fn a_close_payload_shorter_than_its_code_is_refused() {
        let mut held = Held::new();
        refused(held.send(&[], CLOSE), NO_CODE);
        refused(held.send(&[0x0f], CLOSE), NO_CODE);
        // Nothing of a refused payload is kept
        assert!(held.nothing_waits());
        // The code alone is a whole payload: 4000 and no reason
        assert_eq!(held.send(&[0x0f, 0xa0], CLOSE).unwrap(), 0);
        held.close();
        assert_eq!(held.written(), [0x88u8, 0x02, 0x0f, 0xa0]);
    }

    #[test]
    fn a_close_code_that_is_not_a_services_is_refused() {
        let mut held = Held::new();
        // Below 4000 are the protocol's own and the registered ones (1000
        // normal, 1008 and 1013 as the node itself uses them); from 5000
        // on a code means nothing
        for code in [0, 999, 1000, 1008, 1013, 3000, 3999, 5000, 65535] {
            refused(held.say(code, b"mine"), NOT_A_SERVICES_CODE);
        }
        assert_eq!(held.say(4999, b"mine").unwrap(), 0);
        held.close();
        assert_eq!(held.written(), close_frame(4999, "mine"));
    }

    #[test]
    fn a_close_reason_over_123_bytes_or_not_utf8_is_refused() {
        let mut held = Held::new();
        // One byte too many (a control frame's payload is at most 125
        // bytes, 2 of them the code)
        refused(held.say(4004, &[b'a'; 124]), REASON);
        // Not UTF-8: a byte that begins nothing, and a character cut short
        refused(held.say(4004, &[0xff]), REASON);
        refused(held.say(4004, &"caf\u{e9}".as_bytes()[..4]), REASON);
        // 123 bytes of UTF-8 are taken: 61 characters of 2 bytes and one of 1
        let longest = format!("{}.", "\u{e9}".repeat(61));
        assert_eq!(longest.len(), 123);
        assert_eq!(held.say(4004, longest.as_bytes()).unwrap(), 0);
        held.close();
        let written = held.written();
        assert_eq!(written.len(), 2 + 125);
        assert_eq!(written, close_frame(4004, &longest));
    }

    #[test]
    fn the_event_hubs_close_is_written_not_what_the_service_kept() {
        // The hub closes a socket that is one subscriber too many (what
        // waits for it is written first) or too slow (the events that
        // wait are dropped). The service's own close comes after the
        // hub's each time, and changes nothing: the frame is the hub's
        for (code, reason, drop_pending) in [
            (1013, "too many subscribers", false),
            (1008, "too slow", true),
        ] {
            let mut held = Held::new();
            assert_eq!(held.send(b"answer", TEXT).unwrap(), 0);
            assert_eq!(held.say(4002, b"mine").unwrap(), 0);
            let sink = held.socket.ui_event_sink().expect("a WebSocket's sink");
            sink.ui_close(code, reason, drop_pending);
            held.close();
            assert_eq!(
                held.written(),
                [frame(1, b"answer"), close_frame(code, reason)].concat()
            );
        }
    }

    #[test]
    fn a_close_the_node_asks_for_itself_carries_what_the_service_kept() {
        // The node marks the socket for closing (`Sockets::async_close`;
        // here as the peer manager does it) and gives the close no code
        // of its own: the frame carries what the service kept
        let mut held = Held::new();
        assert_eq!(held.say(4003, b"mine").unwrap(), 0);
        ConnectionBase::close(&*held.socket, CloseCode::Error);
        held.node.drain_local();
        assert!(held.node.sockets.get(held.fd).is_none());
        assert_eq!(held.written(), close_frame(4003, "mine"));
    }

    #[test]
    fn the_nodes_stop_closes_with_what_the_service_kept() {
        // The node stops: the connection closes by itself, with no code
        // of the node's. (Nothing waits to be written, so the stop is all
        // the connection has to act on.)
        let mut held = Held::new();
        assert_eq!(held.say(4007, b"kept").unwrap(), 0);
        assert_eq!(held.written_at_stop(), close_frame(4007, "kept"));
        // With nothing kept: 1000 and no reason
        let mut held = Held::new();
        assert_eq!(held.written_at_stop(), close_frame(1000, ""));
    }

    #[test]
    fn a_payload_given_after_the_close_was_asked_is_checked_and_not_kept() {
        // With something kept before the close was asked, and with
        // nothing: the frame carries that, or 1000 and no reason
        for before in [Some((4001, "before")), None] {
            let mut held = Held::new();
            assert_eq!(held.send(b"still to be written", TEXT).unwrap(), 0);
            if let Some((code, reason)) = before {
                assert_eq!(held.say(code, reason.as_bytes()).unwrap(), 0);
            }
            // The service closes the socket. Its close has begun; the
            // socket is in the set until the node's thread has done the
            // rest, and the message waits for the connection
            held.ask_close();
            // A payload given now is checked like any other
            refused(held.say(1000, b"late"), NOT_A_SERVICES_CODE);
            // and one of the right form is taken, and not kept
            assert_eq!(held.say(4002, b"late").unwrap(), 0);
            held.node.drain_local();
            // The socket has left the set: there is none to give one to
            assert!(held.node.sockets.get(held.fd).is_none());
            assert_eq!(held.say(4003, b"later").unwrap(), WASI_ERRNO_BADF);
            let (code, reason) = before.unwrap_or((1000, ""));
            assert_eq!(
                held.written(),
                [frame(1, b"still to be written"), close_frame(code, reason)].concat()
            );
        }
    }

    #[test]
    fn a_payload_that_breaks_two_rules_is_refused_for_the_first() {
        // The checks are made in the order length, code, reason.
        let held = Held::new();
        // A code that is not a service's, and a reason that is too long
        // or is not UTF-8: the code's sentence
        refused(held.say(999, &[b'a'; 124]), NOT_A_SERVICES_CODE);
        refused(held.say(999, &[0xff]), NOT_A_SERVICES_CODE);
        // One byte, which begins no code of a service: the length's
        refused(held.send(&[0x03], CLOSE), NO_CODE);
    }

    #[test]
    fn a_close_payload_for_a_socket_of_another_thread_is_refused_at_the_call() {
        let (mut held, elsewhere) = Held::and_elsewhere();
        // A payload that is refused fails the send where it is made, in
        // the payload's sentence, and nothing is given to the socket's
        // thread
        refused(elsewhere.send(&held, &[0x0f], CLOSE), NO_CODE);
        refused(
            elsewhere.send(&held, &[0x03, 0xe8], CLOSE),
            NOT_A_SERVICES_CODE,
        );
        let too_long = [&[0x0f, 0xa5][..], &[b'a'; 124]].concat();
        refused(elsewhere.send(&held, &too_long, CLOSE), REASON);
        assert_eq!(elsewhere.given(), 0);
        // One that is taken goes to the socket's thread as any send does,
        // and is kept there
        assert_eq!(
            elsewhere
                .send(&held, b"\x0f\xa5from elsewhere", CLOSE)
                .unwrap(),
            0
        );
        assert_eq!(elsewhere.given(), 1);
        elsewhere.arrive(&held);
        held.close();
        assert_eq!(held.written(), close_frame(4005, "from elsewhere"));
    }

    #[test]
    fn a_close_payload_sent_in_a_blocks_callback_is_refused_at_the_call() {
        let (mut held, elsewhere) = Held::and_elsewhere();
        // As while a block's `onBlock` runs: what its services send to
        // sockets of other threads is held until the block is the head
        let block = || psibase::Checksum256::from([7; 32]);
        elsewhere.sockets.hold_for_block(7, block());
        // A payload that is refused fails the send where it is made, and
        // nothing is held
        refused(elsewhere.send(&held, &[0x0f], CLOSE), NO_CODE);
        refused(
            elsewhere.send(&held, &[0x03, 0xe8], CLOSE),
            NOT_A_SERVICES_CODE,
        );
        let not_utf8 = [0x0f, 0xa6, 0xff];
        refused(elsewhere.send(&held, &not_utf8, CLOSE), REASON);
        assert_eq!(elsewhere.sockets.block_hold_len(), 0);
        // One that is taken is held like any send
        assert_eq!(
            elsewhere.send(&held, b"\x0f\xa6in a block", CLOSE).unwrap(),
            0
        );
        assert_eq!(elsewhere.sockets.block_hold_len(), 1);
        assert_eq!(elsewhere.given(), 0);
        elsewhere.sockets.end_block_hold();
        // The block is the head: the socket's thread is given it
        elsewhere
            .sockets
            .release_block_hold(7, &|_| Some(block()), &Vec::new);
        assert_eq!(elsewhere.given(), 1);
        elsewhere.arrive(&held);
        held.close();
        assert_eq!(held.written(), close_frame(4006, "in a block"));
    }

    #[test]
    fn a_bad_close_payload_for_a_number_that_is_no_socket_fails_in_the_payloads_sentence() {
        let held = Held::new();
        let no_socket = held.fd + 1000;
        let send = |data: &[u8], flags| {
            held.node
                .sockets
                .send(&held.node.writer, no_socket, data, flags, None)
        };
        // The payload's form is checked before the socket is looked up
        refused(send(&[0x0f], CLOSE), NO_CODE);
        refused(send(b"\x03\xe8bye", CLOSE), NOT_A_SERVICES_CODE);
        // A payload of the right form, like any other send: no such socket
        assert_eq!(send(b"\x0f\xa1bye", CLOSE).unwrap(), WASI_ERRNO_BADF);
        assert_eq!(send(b"bye", TEXT).unwrap(), WASI_ERRNO_BADF);
    }

    #[test]
    fn the_sockets_own_check_of_a_close_payload_refuses_in_the_same_words() {
        // What the socket set refuses never reaches a socket. The socket
        // reads the payload with the same check all the same: here it is
        // given one directly
        let held = Held::new();
        let given = |data: &[u8]| {
            held.socket
                .clone()
                .send(&held.node.writer, data, CLOSE)
                .map(|()| 0)
        };
        refused(given(&[0x0f]), NO_CODE);
        refused(given(&[0x03, 0xe8]), NOT_A_SERVICES_CODE);
        refused(given(&[0x0f, 0xa0, 0xff]), REASON);
    }

    #[test]
    fn a_second_close_payload_replaces_the_first() {
        let mut held = Held::new();
        assert_eq!(held.say(4001, b"first").unwrap(), 0);
        assert_eq!(held.say(4002, b"second").unwrap(), 0);
        held.close();
        assert_eq!(held.written(), close_frame(4002, "second"));
    }

    #[test]
    fn what_was_sent_before_the_close_is_written_before_the_close_frame() {
        let mut held = Held::new();
        assert_eq!(held.send(b"one", TEXT).unwrap(), 0);
        assert_eq!(held.say(4003, b"done").unwrap(), 0);
        // Saying what the close frame carries closes nothing: what is
        // sent after it and before the close is a message like the others
        assert_eq!(held.send(&[1, 2, 3], BINARY).unwrap(), 0);
        held.close();
        assert_eq!(
            held.written(),
            [
                frame(1, b"one"),
                frame(2, &[1, 2, 3]),
                close_frame(4003, "done")
            ]
            .concat()
        );
    }

    #[test]
    fn a_close_with_nothing_kept_is_1000_and_no_reason() {
        let mut held = Held::new();
        assert_eq!(held.send(b"last", TEXT).unwrap(), 0);
        held.close();
        // The message, then close (0x88), 2 bytes, 1000 (0x03e8)
        assert_eq!(held.written(), b"\x81\x04last\x88\x02\x03\xe8");
    }
}
