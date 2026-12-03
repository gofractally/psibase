//! `websocket.hpp`, `websocket.cpp`: a WebSocket a service holds.
//!
//! A service answers a request with a `101` handshake reply; the request's
//! socket is replaced by a [`WebSocket`] with the same number
//! (`HttpSocket::acceptWebSocket`). From then on:
//!
//! * the service sends with `socketSend(fd, bytes, text | binary)`;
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
//! Not here: UI event delivery (T27), usage metering (T28).

use crate::handle_request::{call_close, proxy_service};
use crate::node::{Level, Node};
use psibase::{AccountNumber, Action, MethodNumber, SocketEndpoint, SocketInfo, TLSInfo, WebSocketInfo};
use psinode_native::block_context::BlockContext;
use psinode_native::db::Writer;
use psinode_native::db_mode::DbMode;
use psinode_native::socket::{
    CloseCode, CloseLock, ConnectionBase, ReadHandler, Socket, SocketBase, SocketP2P, WriteHandler,
};
use psinode_native::transaction_context::TransactionContext;
use psinode_native::{Error, Result};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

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
}

/// What the execution thread tells a WebSocket's connection.
#[derive(Debug)]
pub enum WsCommand {
    Message {
        data: Vec<u8>,
        binary: bool,
        /// The peer manager's messages have a completion.
        written: Option<Written>,
    },
    /// The message in hand was taken: read the next one.
    ReadNext,
    Close,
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
}

#[derive(Default)]
struct CommandState {
    queue: std::collections::VecDeque<WsCommand>,
    /// The socket (the sender) is gone: the connection drains and closes.
    closed: bool,
    /// The connection (the receiver) is gone: commands are dropped.
    abandoned: bool,
}

impl Commands {
    fn state(&self) -> std::sync::MutexGuard<'_, CommandState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The execution thread's end.
pub struct CommandSender(Arc<Commands>);

impl CommandSender {
    /// `Err`: the connection is gone and the command with it (a message's
    /// completion is told `false` as it is dropped).
    pub fn send(&self, command: WsCommand) -> std::result::Result<(), ()> {
        {
            let mut state = self.0.state();
            if !state.abandoned {
                state.queue.push_back(command);
                drop(state);
                self.0.waker.wake();
                return Ok(());
            }
        }
        // Dropped outside the lock: a completion runs.
        drop(command);
        Err(())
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
    pub fn poll_recv(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<WsCommand>> {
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
    });
    (CommandSender(shared.clone()), CommandReceiver(shared))
}

/// The connection's end of a WebSocket.
pub struct WsLink {
    /// Names the socket to the execution thread ([`on_ready`],
    /// [`on_message`], [`on_closed`]).
    pub key: u64,
    pub commands: CommandReceiver,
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
        });
        node.websockets.borrow_mut().insert(key, socket.clone());
        (socket, WsLink { key, commands: rx })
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

    /// The peer manager's read ends: the socket has closed.
    fn end_read(&self) {
        let callback = self.read_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(None);
        }
    }

    /// C++ `WebSocket::handleMessage`: `x-http::recv` with the message.
    fn handle_message(self: &Rc<Self>, node: &Rc<Node>, lock: CloseLock) {
        let Some((data, binary)) = self.input.borrow_mut().take() else {
            return;
        };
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
            let tc = TransactionContext::new(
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
            let result = tc.exec_export("recv", action);
            if result.is_err() {
                tc.set_failed();
            }
            result
        })();
        self.recv_failed.set(result.is_err());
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
        if flags != web_socket_flags::BINARY && flags != web_socket_flags::TEXT {
            return Err(Error::msg(format!("Invalid websocket flags: {flags}")));
        }
        if self.normal.get() {
            let _ = self.commands.send(WsCommand::Message {
                data: data.to_vec(),
                binary: flags == web_socket_flags::BINARY,
                written: None,
            });
        }
        Ok(())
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
        self.info.endpoint.as_ref().map(|e| e.to_string()).unwrap_or_default()
    }

    fn socket(&self) -> i32 {
        self.base.id.get()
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
    let Some(socket) = find(node, key) else {
        return;
    };
    let was_normal = socket.normal.replace(false);
    socket.setup.borrow_mut().take();
    // C++ `WebSocket::error`: the peer manager's read ends first.
    socket.end_read();
    if was_normal {
        let socket: Rc<dyn Socket> = socket;
        node.sockets.async_close(&socket);
    }
    node.drain_local();
}
