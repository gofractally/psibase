//! The peer manager (C++ `libraries/net/include/psibase/peer_manager.hpp`)
//! over connections that services hand to the node.
//!
//! In the C++ node a peer connection is a WebSocket that `x-peers` owns:
//! one the HTTP server accepted on `/p2p`, or one `x-peers` opened with
//! `socketOpen`. When `x-peers` rewrites the socket's row to
//! `P2PSocketInfo` the socket gives itself to the node as a
//! `net::connection_base` (`main.cpp:2358`, `node.add_connection(conn)`),
//! and this manager numbers it (`peer_id`, counting from 0 in the order
//! connections are added), reads it one message at a time and writes to it.
//! Which peers there are, reconnecting, and duplicate connections are all
//! `x-peers`' business; the manager only sees connections come and go.
//!
//! | C++ | here |
//! |---|---|
//! | `socketP2P` callback → `post(chainContext, add_connection)` | [`Events::socket_p2p`] queues; [`PeerManager::turn`] adds |
//! | `add_connection`: "Connected", `network().connect(id)`, `async_recv` | [`PeerManager::turn`] |
//! | `routing_base::connect(id)`: `InitMessage` | the same place |
//! | `async_recv` → `network().recv(id, buf)`, then the next read | [`PeerManager::turn`] |
//! | read error → `disconnect(id, normal)` | [`PeerManager::turn`] |
//! | `async_send(id, msg, f)` | [`PeerManager::async_send`] |
//! | `disconnect(id, code)` | [`PeerManager::disconnect`], [`PeerManager::close`] |
//! | `disconnect_all(restart)` | [`PeerManager::disconnect_all`] |
//!
//! The sockets live on the node thread (`psinode-http`'s `WebSocket`), so
//! their callbacks run on it, but inside a job of the HTTP side, where the
//! node itself is not at hand: they queue [`Events`], and the loop calls
//! [`PeerManager::turn`] after every job. That is the C++ order too (every
//! handler is posted to the chain's context).
//!
//! The other link, `psinode-net`'s own connector, is what a node without
//! node-local services uses (`run.rs`); the two are never active together.

use crate::node::Node;
use psinode_native::fork_db::ForkResult;
use psinode_native::socket::{CloseCode, ConnectionBase, SocketP2P};
use psinode_net::{decode_native, InitMessage, Message, PeerId, PROTOCOL_VERSION};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use tokio::sync::mpsc;

enum Event {
    /// C++ `add_connection(conn)`.
    Add(Rc<dyn ConnectionBase>),
    /// The read of `async_recv` ended: a message, or `None` for the end of
    /// the connection.
    Read(PeerId, Option<Vec<u8>>),
}

/// What the sockets tell the manager, in order.
#[derive(Clone, Default)]
pub struct Events(Rc<RefCell<VecDeque<Event>>>);

impl Events {
    pub fn new() -> Events {
        Events::default()
    }

    /// The `socketP2P` callback (`HttpConfig::socket_p2p`).
    pub fn socket_p2p(&self) -> Box<SocketP2P> {
        let events = self.0.clone();
        Box::new(move |connection| events.borrow_mut().push_back(Event::Add(connection)))
    }

    /// C++ `add_connection(conn)`, for a connection that is announced to
    /// the loop itself (`crate::http::RemoteConnection`).
    pub fn add(&self, connection: Rc<dyn ConnectionBase>) {
        self.0.borrow_mut().push_back(Event::Add(connection));
    }

    pub fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }
}

/// Counters for the log line at shutdown and for tests.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PeerStats {
    pub connected: u64,
    pub disconnected: u64,
}

pub struct PeerManager {
    next_peer_id: PeerId,
    connections: BTreeMap<PeerId, Rc<dyn ConnectionBase>>,
    events: Events,
    /// Where write completions go (`Node::on_sent`); they come from the
    /// thread that writes.
    sent: mpsc::UnboundedSender<(PeerId, bool)>,
    pub stats: PeerStats,
}

impl PeerManager {
    pub fn new(events: Events, sent: mpsc::UnboundedSender<(PeerId, bool)>) -> PeerManager {
        PeerManager {
            next_peer_id: 0,
            connections: BTreeMap::new(),
            events,
            sent,
            stats: PeerStats::default(),
        }
    }

    /// C++ `connections()`.
    pub fn connections(&self) -> &BTreeMap<PeerId, Rc<dyn ConnectionBase>> {
        &self.connections
    }

    /// C++ `async_recv(id, conn)`: asks for the connection's next message.
    fn async_recv(&self, id: PeerId, connection: &Rc<dyn ConnectionBase>) {
        let events = self.events.0.clone();
        connection.async_read(Box::new(move |message| {
            events.borrow_mut().push_back(Event::Read(id, message));
        }));
    }

    /// C++ `async_send(id, msg, f)`. `notify`: `Node::on_sent` is told when
    /// the message has been written, or that it was not.
    pub fn async_send(&self, id: PeerId, frame: Vec<u8>, notify: bool) {
        match self.connections.get(&id) {
            Some(connection) => {
                let callback = notify.then(|| {
                    let sent = self.sent.clone();
                    Box::new(move |ok: bool| {
                        let _ = sent.send((id, ok));
                    }) as Box<dyn FnOnce(bool) + Send>
                });
                connection.async_write(frame, callback);
            }
            // (C++ throws "unknown peer". Here the node may have queued the
            // message before it heard that the peer was gone.)
            None => {
                if notify {
                    let _ = self.sent.send((id, false));
                }
            }
        }
    }

    /// The connection side of C++ `disconnect(id, code)`, for a peer the
    /// node has forgotten already (`Node::disconnect_peer`).
    pub fn close(&mut self, id: PeerId, code: CloseCode) -> bool {
        match self.connections.remove(&id) {
            Some(connection) => {
                self.stats.disconnected += 1;
                log::info!(target: "p2p", "[peer {id}] Disconnected: closed by this node ({code:?})");
                crate::logging::forget_peer(id);
                connection.close(code);
                true
            }
            None => false,
        }
    }

    /// C++ `disconnect(id, code)`.
    pub fn disconnect(&mut self, node: &mut Node, id: PeerId, code: CloseCode, why: &str) -> bool {
        match self.connections.remove(&id) {
            Some(connection) => {
                self.stats.disconnected += 1;
                log::info!(target: "p2p", "[peer {id}] Disconnected: {why}");
                crate::logging::forget_peer(id);
                node.disconnect(id);
                connection.close(code);
                true
            }
            None => false,
        }
    }

    /// C++ `disconnect_all(restart)`.
    pub fn disconnect_all(&mut self, node: &mut Node, restart: bool) {
        let code = if restart {
            CloseCode::Restart
        } else {
            CloseCode::Shutdown
        };
        for (id, connection) in std::mem::take(&mut self.connections) {
            self.stats.disconnected += 1;
            node.disconnect(id);
            connection.close(code);
        }
    }

    /// C++ `routing_base::recv(peer, bytes)`.
    fn recv(&mut self, node: &mut Node, id: PeerId, data: Vec<u8>) -> ForkResult<()> {
        if data.is_empty() {
            log::warn!(target: "p2p", "[peer {id}] Invalid message");
            node.disconnect_peer(id);
            return Ok(());
        }
        match decode_native(&data) {
            Ok(Some(message)) => {
                if log::log_enabled!(target: "p2p", log::Level::Debug) {
                    log::debug!(target: "p2p", "[peer {id}] Received message: {}", message.to_log_string());
                }
                // (`InitMessage` is checked by the node's dispatch.)
                node.production.recv_usage =
                    self.connections.get(&id).and_then(|c| c.usage_record());
                let result = node.recv(id, message);
                node.production.recv_usage = None;
                result
            }
            // A type with no handler
            Ok(None) => Ok(()),
            Err(e) => {
                log::warn!(target: "p2p", "[peer {id}] {e}");
                node.disconnect_peer(id);
                Ok(())
            }
        }
    }

    /// Handles what the sockets queued. `Ok(true)`: something was handled
    /// (the node may have queued actions, and more may have been queued
    /// here meanwhile).
    pub fn turn(&mut self, node: &mut Node) -> ForkResult<bool> {
        let mut any = false;
        loop {
            let event = self.events.0.borrow_mut().pop_front();
            let Some(event) = event else {
                return Ok(any);
            };
            any = true;
            match event {
                Event::Add(connection) => {
                    let id = self.next_peer_id;
                    self.next_peer_id += 1;
                    self.stats.connected += 1;
                    // The peer's records carry `RemoteEndpoint` (the C++
                    // connection's logger has the attribute).
                    crate::logging::set_peer_endpoint(id, &connection.endpoint());
                    log::info!(target: "p2p", "[peer {id}] Connected: socket {} {}", connection.socket(), connection.endpoint());
                    self.connections.insert(id, connection.clone());
                    // C++ `routing_base::connect(id)`: the first message on
                    // a connection.
                    let init = Message::Init(InitMessage {
                        version: PROTOCOL_VERSION,
                        proofs: node.keeps_proofs(),
                        compressed: node.asks_compressed(),
                    });
                    if log::log_enabled!(target: "p2p", log::Level::Debug) {
                        log::debug!(target: "p2p", "[peer {id}] Sending message: {}", init.to_log_string());
                    }
                    connection.async_write(init.encode(), None);
                    let connected = node.connect(id);
                    self.async_recv(id, &connection);
                    connected?;
                }
                Event::Read(id, Some(data)) => {
                    // C++: `if (!c->closed) network().recv(id, buf)`, then
                    // the next read.
                    if self.connections.contains_key(&id) {
                        let received = self.recv(node, id, data);
                        if let Some(connection) = self.connections.get(&id).cloned() {
                            self.async_recv(id, &connection);
                        }
                        received?;
                    }
                }
                Event::Read(id, None) => {
                    self.disconnect(node, id, CloseCode::Normal, "the connection ended");
                }
            }
        }
    }
}
