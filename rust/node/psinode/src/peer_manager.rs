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
//! [`Node::add_peer`] accepts connections from services and subsystems.
//! The manager and read callbacks run on the node thread. A read completion
//! wakes the loop even when the connection has its own event source.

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
pub struct Events {
    queue: Rc<RefCell<VecDeque<Event>>>,
    ready: Rc<tokio::sync::Notify>,
}

impl Events {
    pub fn new() -> Events {
        Events::default()
    }

    /// The `socketP2P` callback (`HttpConfig::socket_p2p`).
    pub fn socket_p2p(&self) -> Box<SocketP2P> {
        let events = self.clone();
        Box::new(move |connection| events.add(connection))
    }

    /// C++ `add_connection(conn)`, for a connection that is announced to
    /// the loop itself (`crate::http::RemoteConnection`).
    pub fn add(&self, connection: Rc<dyn ConnectionBase>) {
        self.push(Event::Add(connection));
    }

    fn push(&self, event: Event) {
        self.queue.borrow_mut().push_back(event);
        self.ready.notify_one();
    }

    pub(crate) async fn wait(&self) {
        while self.is_empty() {
            self.ready.notified().await;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.queue.borrow().is_empty()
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
        let events = self.events.clone();
        connection.async_read(Box::new(move |message| {
            events.push(Event::Read(id, message));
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
        let pending = std::mem::take(&mut *self.events.queue.borrow_mut());
        for event in pending {
            if let Event::Add(connection) = event {
                connection.close(code);
            }
        }
        for (id, connection) in std::mem::take(&mut self.connections) {
            crate::logging::forget_peer(id);
            self.stats.disconnected += 1;
            node.disconnect(id);
            connection.close(code);
        }
    }

    /// C++ `routing_base::recv(peer, bytes)`.
    fn recv(&mut self, node: &mut Node, id: PeerId, data: Vec<u8>) -> ForkResult<()> {
        if data.is_empty() || data.len() > psinode_net::MAX_MESSAGE_SIZE {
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
        let queued = self.events.queue.borrow().len();
        for _ in 0..queued {
            let event = self.events.queue.borrow_mut().pop_front().unwrap();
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
                    node.connect(id)?;
                    if node.connected.contains(&id) {
                        self.async_recv(id, &connection);
                    }
                }
                Event::Read(id, Some(data)) => {
                    // C++: `if (!c->closed) network().recv(id, buf)`, then
                    // the next read.
                    if let Some(connection) = self.connections.get(&id).cloned() {
                        let received = self.recv(node, id, data);
                        if node.connected.contains(&id) {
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
        Ok(queued != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psinode_native::db::SharedDatabase;
    use psinode_native::fork_db::ForkDb;
    use psinode_native::socket::{ReadHandler, WriteHandler};
    use psinode_native::vm_engine::WasmCache;
    use psinode_storage::{DatabaseConfig, OpenMode};
    use std::cell::Cell;
    use tokio::sync::oneshot;

    #[derive(Default)]
    struct MemoryPeer {
        writes: RefCell<Vec<Vec<u8>>>,
        read: RefCell<Option<oneshot::Sender<Vec<u8>>>>,
        closed: Cell<Option<CloseCode>>,
    }

    impl ConnectionBase for MemoryPeer {
        fn async_write(&self, data: Vec<u8>, callback: Option<WriteHandler>) {
            self.writes.borrow_mut().push(data);
            if let Some(done) = callback {
                done(true);
            }
        }

        fn async_read(&self, callback: ReadHandler) {
            let (tx, rx) = oneshot::channel();
            assert!(self.read.replace(Some(tx)).is_none());
            tokio::task::spawn_local(async move { callback(rx.await.ok()) });
        }

        fn close(&self, code: CloseCode) {
            self.closed.set(Some(code));
            self.read.take();
        }
    }

    #[tokio::test]
    async fn handed_peer_wakes_the_node_for_messages_and_eof() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let dir = tempfile::tempdir().unwrap();
                let shared = SharedDatabase::open(
                    &dir.path().join("db"),
                    &DatabaseConfig::with_sizes(1 << 30),
                    OpenMode::CreateNew,
                )
                .unwrap();
                let context =
                    crate::run::node_system_context(&shared, WasmCache::new(128, None).unwrap())
                        .unwrap();
                let mut node = Node::new(ForkDb::new(context.clone()).unwrap()).unwrap();
                let events = Events::new();
                let (sent, mut completions) = mpsc::unbounded_channel();
                let mut manager = PeerManager::new(events.clone(), sent);
                assert_eq!(
                    node.queue_peer(|| panic!("factory invoked before startup")),
                    crate::transport::Handoff::Stopping
                );
                let refused = Rc::new(MemoryPeer::default());
                assert!(!node.add_peer(refused.clone()));
                assert_eq!(refused.closed.get(), Some(CloseCode::Shutdown));

                node.peer_events = Some(events.clone());
                let peer = Rc::new(MemoryPeer::default());
                assert!(node.add_peer(peer.clone()));
                assert!(manager.turn(&mut node).unwrap());
                let init = peer.writes.borrow()[0].clone();
                assert!(matches!(decode_native(&init), Ok(Some(Message::Init(_)))));
                manager.async_send(0, init.clone(), true);
                assert_eq!(completions.try_recv().unwrap(), (0, true));
                peer.read.take().unwrap().send(init).unwrap();
                let limit = std::time::Duration::from_secs(2);
                tokio::time::timeout(limit, events.wait()).await.unwrap();
                assert!(manager.turn(&mut node).unwrap());
                drop(peer.read.take().unwrap());
                tokio::time::timeout(limit, events.wait()).await.unwrap();
                assert!(manager.turn(&mut node).unwrap());
                assert!(manager.connections().is_empty());
                assert_eq!(peer.closed.get(), Some(CloseCode::Normal));

                let oversized = Rc::new(MemoryPeer::default());
                assert!(node.add_peer(oversized.clone()));
                assert!(manager.turn(&mut node).unwrap());
                let frame = vec![0; psinode_net::MAX_MESSAGE_SIZE + 1];
                oversized.read.take().unwrap().send(frame).unwrap();
                tokio::time::timeout(limit, events.wait()).await.unwrap();
                assert!(manager.turn(&mut node).unwrap());
                assert!(oversized.read.borrow().is_none());
                assert!(!node.connected.contains(&1));
                assert!(manager.close(1, CloseCode::Error));

                let pending = Rc::new(MemoryPeer::default());
                assert!(node.add_peer(pending.clone()));
                context.vault_gate.enforce();
                manager.disconnect_all(&mut node, false);
                assert_eq!(pending.closed.get(), Some(CloseCode::Shutdown));
                assert_eq!(
                    node.queue_peer(|| panic!("factory invoked with locked vault")),
                    crate::transport::Handoff::Paused
                );
                let locked = Rc::new(MemoryPeer::default());
                assert!(!node.add_peer(locked.clone()));
                assert_eq!(locked.closed.get(), Some(CloseCode::Normal));
                assert!(events.is_empty());
            })
            .await;
    }
}
