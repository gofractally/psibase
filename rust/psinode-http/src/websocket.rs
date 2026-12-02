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
//! Not here: the hand-over of a WebSocket to the peer manager (`enableP2P`,
//! plan T20), UI event delivery (T27), usage metering (T28).

use crate::handle_request::{call_close, proxy_service};
use crate::node::{Level, Node};
use psibase::{AccountNumber, Action, HttpSocketInfo, MethodNumber, SocketInfo, WebSocketInfo};
use psinode_native::block_context::BlockContext;
use psinode_native::db::Writer;
use psinode_native::db_mode::DbMode;
use psinode_native::socket::{CloseLock, Socket, SocketBase};
use psinode_native::transaction_context::TransactionContext;
use psinode_native::{Error, Result};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use tokio::sync::mpsc;

/// C++ `WebSocketFlags`.
pub mod web_socket_flags {
    pub const TEXT: u32 = 1;
    pub const BINARY: u32 = 2;
}

/// What the execution thread tells a WebSocket's connection.
#[derive(Debug)]
pub enum WsCommand {
    Message { data: Vec<u8>, binary: bool },
    /// The message in hand was taken: read the next one.
    ReadNext,
    Close,
}

/// The connection's end of a WebSocket.
pub struct WsLink {
    /// Names the socket to the execution thread ([`on_ready`],
    /// [`on_message`], [`on_closed`]).
    pub key: u64,
    pub commands: mpsc::UnboundedReceiver<WsCommand>,
}

pub struct WebSocket {
    base: SocketBase,
    node: Weak<Node>,
    info: WebSocketInfo,
    key: u64,
    commands: mpsc::UnboundedSender<WsCommand>,
    /// The message that waits for the service to ask for one.
    input: RefCell<Option<(Vec<u8>, bool)>>,
    /// Held from the handshake reply until the connection is a WebSocket,
    /// so that the socket does not close in between.
    setup: RefCell<Option<CloseLock>>,
    /// C++ `state == StateType::normal`.
    normal: Cell<bool>,
}

impl WebSocket {
    pub(crate) fn new(node: &Rc<Node>, info: HttpSocketInfo, setup: CloseLock) -> (Rc<WebSocket>, WsLink) {
        let key = node.next_websocket.get();
        node.next_websocket.set(key + 1);
        let (tx, rx) = mpsc::unbounded_channel();
        let socket = Rc::new(WebSocket {
            base: SocketBase::new(),
            node: Rc::downgrade(node),
            // C++ `toWebSocketInfo(HttpSocketInfo&&)`
            info: WebSocketInfo {
                endpoint: info.endpoint,
                tls: info.tls,
            },
            key,
            commands: tx,
            input: RefCell::new(None),
            setup: RefCell::new(Some(setup)),
            normal: Cell::new(true),
        });
        node.websockets.borrow_mut().insert(key, socket.clone());
        (socket, WsLink { key, commands: rx })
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
            });
        }
        Ok(())
    }
    fn on_lock(self: Rc<Self>, lock: CloseLock) {
        let Some(node) = self.node.upgrade() else {
            return;
        };
        node.post_local(Box::new(move |node| self.handle_message(node, lock)));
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
        }));
    }
    fn abandon(&self) {
        self.normal.set(false);
        // The lock is of a socket set that has stopped.
        self.setup.borrow_mut().take();
        let _ = self.commands.send(WsCommand::Close);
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
    let lock = node.sockets.lock_recv(&*socket);
    if lock.is_held() {
        socket.handle_message(node, lock);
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
    if was_normal {
        let socket: Rc<dyn Socket> = socket;
        node.sockets.async_close(&socket);
    }
    node.drain_local();
}
