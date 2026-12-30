//! The peer manager (C++ `libraries/net/include/psibase/peer_manager.hpp`).
//!
//! It owns the connections, numbers them (`peer_id`, an `int` counting from
//! 0 in the order connections are added), writes to them and closes them.
//! The C++ class calls into the network layer (`network().connect(id)`,
//! `network().recv(id, bytes)`, `network().disconnect(id)`) on the chain
//! thread, one call at a time. Here those three calls are the three
//! [`PeerEvent`]s, delivered in order through one queue ([`PeerEvents`]),
//! so whoever drives the network layer handles one at a time exactly as the
//! chain thread does:
//!
//! | C++ | Rust |
//! |---|---|
//! | `add_connection(conn)` | [`PeerManager::add_connection`] → `PeerEvent::Connected` |
//! | `async_recv` → `network().recv(id, buf)` | `PeerEvent::Message` |
//! | read error → `disconnect(id, normal)` → `network().disconnect(id)` | `PeerEvent::Disconnected` |
//! | `async_send(id, msg, f)` | [`PeerManager::async_send`] → [`SendTicket`] |
//! | `disconnect(id, code)` | [`PeerManager::disconnect`] (then `PeerEvent::Disconnected`) |
//! | `disconnect_all(restart)` | [`PeerManager::disconnect_all`], [`PeerManager::shutdown`] |
//! | `connections()` | [`PeerManager::connections`] |
//!
//! It also holds what `x-peers` does around the manager in the C++ node:
//! opening connections ([`PeerManager::connect`]) and reconnecting to
//! configured peers ([`PeerManager::add_url`], `reconnect.rs`).
//!
//! Like the C++ manager it deals in framed bytes; `RoutingBase` puts the
//! typed messages on top.

use crate::connection::{
    self, CloseCode, ConnShared, Connection, ConnectionInfo, DisconnectReason, LinkError, Outgoing,
    PeerIdentity,
};
use crate::connector::{ConnectError, Connector, ConnectorConfig, PeerUrl};
use crate::reconnect::{ReconnectConfig, Retry, UrlRow};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::task::{AbortHandle, JoinSet};

/// C++ `peer_id` (`net_base.hpp`): an `int`.
pub type PeerId = i32;

/// The first socket number a node hands out (C++
/// `SocketRow::unreservedStart` is 2 and the first sockets go to the
/// listeners; the first peer connection of a fresh C++ node is socket 3).
/// Only uniqueness within this node matters.
pub const FIRST_SOCKET: i32 = 3;

#[derive(Clone)]
pub struct PeerManagerConfig {
    pub connector: ConnectorConfig,
    pub reconnect: ReconnectConfig,
    /// How many events may wait for the consumer. When the queue is full
    /// the connections stop reading. The C++ reads one message ahead per
    /// connection; each waiting event can hold a message of up to
    /// `LinkConfig::max_message_size`.
    pub event_capacity: usize,
}

impl Default for PeerManagerConfig {
    fn default() -> Self {
        PeerManagerConfig {
            connector: ConnectorConfig::default(),
            reconnect: ReconnectConfig::default(),
            event_capacity: 8,
        }
    }
}

/// What the manager tells the network layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerEvent {
    /// A connection was added (C++ `network().connect(id)`).
    Connected { peer: PeerId, info: ConnectionInfo },
    /// A native frame arrived: type byte below 64, then the body (C++
    /// `network().recv(id, buf)`). Never delivered after the peer was
    /// disconnected.
    Message { peer: PeerId, data: Vec<u8> },
    /// The connection is gone (C++ `network().disconnect(id)`). Exactly one
    /// for every `Connected`, whoever ended it.
    Disconnected {
        peer: PeerId,
        reason: DisconnectReason,
    },
}

/// A connected peer as the manager knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    pub id: PeerId,
    pub connection: ConnectionInfo,
    /// What the peer's `x-peers` has said so far (node id, hosts).
    pub identity: PeerIdentity,
}

/// Why a message was not queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    /// C++: `throw std::runtime_error("unknown peer")`.
    UnknownPeer,
    /// The peer's outbox is full: it is not reading as fast as this node
    /// writes.
    Full,
    /// The connection is closing.
    Closed,
    /// The message was queued and the link failed before it was written.
    Link(LinkError),
}

impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SendError::UnknownPeer => f.write_str("unknown peer"),
            SendError::Full => f.write_str("the peer's outbox is full"),
            SendError::Closed => f.write_str("connection closed"),
            SendError::Link(e) => write!(f, "{}", e),
        }
    }
}
impl std::error::Error for SendError {}

/// The completion of one queued write (the C++ write handler).
pub struct SendTicket(oneshot::Receiver<Result<(), LinkError>>);

impl SendTicket {
    /// Resolves when the message has been written to the transport, or
    /// with the error that prevented it.
    pub async fn written(self) -> Result<(), LinkError> {
        match self.0.await {
            Ok(result) => result,
            Err(_) => Err(LinkError::Closed),
        }
    }
}

struct Raw {
    shared: Arc<ConnShared>,
    event: PeerEvent,
}

pub struct LinkSender {
    shared: Arc<ConnShared>,
    outbox: mpsc::Sender<Outgoing>,
}

impl LinkSender {
    fn new(connection: &Connection) -> (Self, mpsc::Receiver<Outgoing>) {
        let shared = ConnShared::new(connection.info.clone());
        let (outbox, receiver) = mpsc::channel(connection.config.outbox_capacity.max(1));
        (Self { shared, outbox }, receiver)
    }

    pub fn info(&self) -> &ConnectionInfo {
        &self.shared.info
    }

    pub fn try_send(&self, message: Vec<u8>) -> Result<SendTicket, SendError> {
        if self.shared.is_closed() {
            return Err(SendError::Closed);
        }
        let (done, ticket) = oneshot::channel();
        self.outbox
            .try_send(Outgoing {
                data: message,
                done: Some(done),
            })
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => SendError::Full,
                mpsc::error::TrySendError::Closed(_) => SendError::Closed,
            })?;
        Ok(SendTicket(ticket))
    }

    pub fn close(&self, code: CloseCode) {
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.close(code);
    }
}

impl Connection {
    /// A single WebSocket link for an external peer manager. Drive the future
    /// on an I/O worker. The receiver yields native frames in wire order.
    pub fn into_link(
        self,
    ) -> (
        LinkSender,
        mpsc::Receiver<Vec<u8>>,
        impl std::future::Future<Output = DisconnectReason> + Send,
    ) {
        let (sender, outbox) = LinkSender::new(&self);
        let (inbound, frames) = mpsc::channel(1);
        let driver = connection::run(
            self,
            sender.shared.clone(),
            outbox,
            inbound,
            std::convert::identity,
        );
        (sender, frames, driver)
    }
}

struct State {
    next_peer_id: PeerId,
    next_socket: i32,
    connections: BTreeMap<PeerId, LinkSender>,
    tasks: JoinSet<()>,
    urls: HashMap<String, AbortHandle>,
    shutdown: bool,
}

struct Inner {
    connector: Connector,
    reconnect: ReconnectConfig,
    close_timeout: Duration,
    state: Mutex<State>,
    events: mpsc::Sender<Raw>,
}

/// The handle. Cheap to clone; every clone is the same manager. Dropping
/// the last one drops every connection without a close handshake; call
/// [`PeerManager::shutdown`] first.
#[derive(Clone)]
pub struct PeerManager {
    inner: Arc<Inner>,
}

/// The manager's events, in order. One consumer.
pub struct PeerEvents {
    rx: mpsc::Receiver<Raw>,
}

impl PeerEvents {
    /// The next event; `None` once the manager and every connection are
    /// gone. Cancel-safe.
    pub async fn recv(&mut self) -> Option<PeerEvent> {
        loop {
            let raw = self.rx.recv().await?;
            // C++ `async_recv`: `if (!c->closed) network().recv(...)`.
            if matches!(raw.event, PeerEvent::Message { .. }) && raw.shared.is_closed() {
                continue;
            }
            return Some(raw.event);
        }
    }
}

impl PeerManager {
    /// Must be called inside a tokio runtime.
    pub fn new(config: PeerManagerConfig) -> (PeerManager, PeerEvents) {
        let (tx, rx) = mpsc::channel(config.event_capacity.max(1));
        let inner = Arc::new(Inner {
            close_timeout: config.connector.link.close_timeout,
            connector: Connector::new(config.connector),
            reconnect: config.reconnect,
            state: Mutex::new(State {
                next_peer_id: 0,
                next_socket: FIRST_SOCKET,
                connections: BTreeMap::new(),
                tasks: JoinSet::new(),
                urls: HashMap::new(),
                shutdown: false,
            }),
            events: tx,
        });
        (PeerManager { inner }, PeerEvents { rx })
    }

    /// The connector, for its tokens and its configuration.
    pub fn connector(&self) -> &Connector {
        &self.inner.connector
    }

    /// A number for a new socket (the `connectionId` this node announces).
    pub fn next_socket(&self) -> i32 {
        let mut state = self.inner.state.lock().unwrap();
        let socket = state.next_socket;
        state.next_socket += 1;
        socket
    }

    /// C++ `peer_manager::add_connection`: numbers the connection, logs
    /// "Connected", tells the network layer and starts reading.
    pub fn add_connection(&self, connection: Connection) -> Result<PeerId, ConnectError> {
        self.inner.add_connection(connection).map(|(id, _)| id)
    }

    /// Opens a connection to a peer URL (`host:port`, `http://...`,
    /// `https://...` or the path of a unix socket) and adds it. One
    /// attempt, as `POST /connect` of the C++ `x-peers`.
    pub async fn connect(&self, url: &str) -> Result<PeerId, ConnectError> {
        self.inner.connect(url).await.map(|(id, _)| id)
    }

    /// Keeps a connection to `url`: connects now and again whenever the
    /// connection ends, with the C++ node's timing (`reconnect.rs`). This
    /// is a URL in the node's `peers` option. Failures are logged; watch
    /// [`PeerEvent::Connected`] for success.
    pub fn add_url(&self, url: &str) -> Result<(), ConnectError> {
        let key = PeerUrl::parse(url)?.url;
        let weak = Arc::downgrade(&self.inner);
        let config = self.inner.reconnect;
        let mut state = self.inner.state.lock().unwrap();
        if state.shutdown {
            return Err(ConnectError::Shutdown);
        }
        if state.urls.contains_key(&key) {
            return Ok(());
        }
        let handle = state.tasks.spawn(keep_connected(weak, key.clone(), config));
        state.urls.insert(key, handle);
        Ok(())
    }

    /// Stops reconnecting to `url`. A connection that is open stays.
    pub fn remove_url(&self, url: &str) -> bool {
        let Ok(parsed) = PeerUrl::parse(url) else {
            return false;
        };
        match self.inner.state.lock().unwrap().urls.remove(&parsed.url) {
            Some(handle) => {
                handle.abort();
                true
            }
            None => false,
        }
    }

    /// C++ `peer_manager::async_send`: queues a framed message. Does not
    /// wait: a full outbox is an error ([`SendError::Full`]). The ticket
    /// resolves when the message has been written (the C++ handler `f`);
    /// it may be dropped.
    pub fn async_send(&self, id: PeerId, message: Vec<u8>) -> Result<SendTicket, SendError> {
        let state = self.inner.state.lock().unwrap();
        let entry = state.connections.get(&id).ok_or(SendError::UnknownPeer)?;
        entry.try_send(message)
    }

    /// Queues a message, waiting for room in the outbox, and then waits
    /// until it has been written. This is the back-pressured form: what
    /// the block sender uses (C++ `send_handler`: the next block is sent
    /// when the write of the previous one completes). Put a timeout around
    /// it if the caller must not wait on a peer that does not read.
    pub async fn send(&self, id: PeerId, message: Vec<u8>) -> Result<(), SendError> {
        let outbox = {
            let state = self.inner.state.lock().unwrap();
            state
                .connections
                .get(&id)
                .ok_or(SendError::UnknownPeer)?
                .outbox
                .clone()
        };
        let (done, ticket) = oneshot::channel();
        outbox
            .send(Outgoing {
                data: message,
                done: Some(done),
            })
            .await
            .map_err(|_| SendError::Closed)?;
        SendTicket(ticket).written().await.map_err(|e| match e {
            LinkError::Closed => SendError::Closed,
            e => SendError::Link(e),
        })
    }

    /// C++ `peer_manager::disconnect(id, code)` (the C++ default code is
    /// `error`). The peer is forgotten at once: no further message of it
    /// is delivered and nothing can be sent to it. What was already queued
    /// for it is written, then the close frame; `PeerEvent::Disconnected`
    /// follows when the close has finished. `false` if there is no such
    /// peer.
    pub fn disconnect(&self, id: PeerId, code: CloseCode) -> bool {
        let entry = self.inner.state.lock().unwrap().connections.remove(&id);
        match entry {
            Some(entry) => {
                entry.close(code);
                true
            }
            None => false,
        }
    }

    /// C++ `peer_manager::disconnect_all(restart)`: closes every
    /// connection with `shutdown` or `restart`.
    pub fn disconnect_all(&self, restart: bool) {
        let code = if restart {
            CloseCode::Restart
        } else {
            CloseCode::Shutdown
        };
        let entries = std::mem::take(&mut self.inner.state.lock().unwrap().connections);
        for entry in entries.into_values() {
            entry.close(code);
        }
    }

    /// Stops reconnecting, closes every connection and waits until every
    /// task of the manager has ended: at most the close timeout, after
    /// which what is left is dropped. Nothing can be added afterwards.
    pub async fn shutdown(&self, restart: bool) {
        let mut tasks = {
            let mut state = self.inner.state.lock().unwrap();
            state.shutdown = true;
            for (_, handle) in state.urls.drain() {
                handle.abort();
            }
            std::mem::take(&mut state.tasks)
        };
        self.disconnect_all(restart);
        let limit = self.inner.close_timeout + Duration::from_secs(1);
        let _ =
            tokio::time::timeout(limit, async { while tasks.join_next().await.is_some() {} }).await;
        tasks.shutdown().await;
    }

    /// C++ `peer_manager::connections()`.
    pub fn connections(&self) -> Vec<PeerInfo> {
        let state = self.inner.state.lock().unwrap();
        state
            .connections
            .iter()
            .map(|(&id, entry)| PeerInfo {
                id,
                connection: entry.shared.info.clone(),
                identity: entry.shared.xpeers.identity(),
            })
            .collect()
    }

    pub fn peer(&self, id: PeerId) -> Option<PeerInfo> {
        let state = self.inner.state.lock().unwrap();
        state.connections.get(&id).map(|entry| PeerInfo {
            id,
            connection: entry.shared.info.clone(),
            identity: entry.shared.xpeers.identity(),
        })
    }
}

impl Inner {
    fn add_connection(
        self: &Arc<Self>,
        connection: Connection,
    ) -> Result<(PeerId, Arc<ConnShared>), ConnectError> {
        let (sender, outbox_rx) = LinkSender::new(&connection);
        let shared = sender.shared.clone();
        let weak = Arc::downgrade(self);
        let events = self.events.clone();
        let mut state = self.state.lock().unwrap();
        if state.shutdown {
            return Err(ConnectError::Shutdown);
        }
        while state.tasks.try_join_next().is_some() {}
        let id = state.next_peer_id;
        state.next_peer_id += 1;
        log::info!(target: "p2p", "[peer {} {}] Connected", id, shared.info.endpoint);
        state.connections.insert(id, sender);
        let task_shared = shared.clone();
        state.tasks.spawn(async move {
            let shared = task_shared;
            let connected = Raw {
                shared: shared.clone(),
                event: PeerEvent::Connected {
                    peer: id,
                    info: shared.info.clone(),
                },
            };
            if events.send(connected).await.is_err() {
                return;
            }
            let wrap_shared = shared.clone();
            let reason = connection::run(
                connection,
                shared.clone(),
                outbox_rx,
                events.clone(),
                move |data| Raw {
                    shared: wrap_shared.clone(),
                    event: PeerEvent::Message { peer: id, data },
                },
            )
            .await;
            // C++ `async_recv` on a read error: `disconnect(id, normal)`.
            if let Some(inner) = weak.upgrade() {
                inner.state.lock().unwrap().connections.remove(&id);
            }
            // `closed` is not set here: it is the mark of a local
            // disconnect. Messages of this peer that are still in the queue
            // were received before the connection ended and are delivered,
            // in order, before `Disconnected` (in the C++ too the read
            // error is dispatched after the messages read before it).
            match &reason {
                DisconnectReason::Error(e) => {
                    log::warn!(target: "p2p", "[peer {} {}] {}", id, shared.info.endpoint, e)
                }
                reason => {
                    log::info!(target: "p2p", "[peer {} {}] {}", id, shared.info.endpoint, reason)
                }
            }
            shared.ended.send_replace(Some(reason.clone()));
            let _ = events
                .send(Raw {
                    shared: shared.clone(),
                    event: PeerEvent::Disconnected { peer: id, reason },
                })
                .await;
        });
        Ok((id, shared))
    }

    async fn connect(
        self: &Arc<Self>,
        url: &str,
    ) -> Result<(PeerId, Arc<ConnShared>), ConnectError> {
        let socket = {
            let mut state = self.state.lock().unwrap();
            if state.shutdown {
                return Err(ConnectError::Shutdown);
            }
            let socket = state.next_socket;
            state.next_socket += 1;
            socket
        };
        let connection = self.connector.connect(url, socket).await?;
        self.add_connection(connection)
    }
}

/// The life of an `autoconnect` URL (C++ `x-peers`: `connect`, `removeUrl`,
/// `onTimer`).
async fn keep_connected(manager: Weak<Inner>, url: String, config: ReconnectConfig) {
    let mut row = UrlRow::new(&config, tokio::time::Instant::now());
    loop {
        let Some(inner) = manager.upgrade() else {
            return;
        };
        let result = inner.connect(&url).await;
        drop(inner);
        match result {
            Ok((_, shared)) => {
                let mut ended = shared.ended.subscribe();
                let _ = ended.wait_for(|reason| reason.is_some()).await;
            }
            Err(ConnectError::Shutdown) => return,
            Err(e) => log::warn!(target: "p2p", "Could not open p2p connection to {}: {}", url, e),
        }
        match row.on_disconnect(&config, tokio::time::Instant::now()) {
            Retry::Now => {}
            Retry::At(when) => {
                tokio::time::sleep_until(when).await;
                row.on_timer(&config);
            }
        }
    }
}
