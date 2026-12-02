//! The psibase peer protocol (C++ `libraries/net`).
//!
//! * `messages`, `serializer`: the message types and their framing (task
//!   T05 of `doc/rust-node-port-plan.md`).
//! * `connector`, `connection`, `peer_manager`, `routing_base`,
//!   `reconnect`: the peer link (task T15): opening the `/p2p` WebSocket
//!   as a C++ node does, the connection object, the peer manager, the typed
//!   layer. `NOTES.md` beside this crate describes it.
//!
//! Routing (`shortest_path_routing`) and the consensus state machines are
//! task T16 and are not here yet.

pub mod connection;
pub mod connector;
pub mod messages;
pub mod peer_manager;
pub mod reconnect;
pub mod routing_base;
pub mod serializer;

pub use connection::{
    AsyncStream, BoxStream, CloseCode, Connection, ConnectionInfo, DisconnectReason, LinkConfig,
    LinkError, PeerIdentity,
};
pub use connector::{ConnectError, Connector, ConnectorConfig, PeerAddress, PeerUrl, TlsConnector};
pub use messages::*;
pub use peer_manager::{
    PeerEvent, PeerEvents, PeerId, PeerInfo, PeerManager, PeerManagerConfig, SendError, SendTicket,
};
pub use reconnect::ReconnectConfig;
pub use routing_base::{NetEvent, RoutingBase};
pub use serializer::*;
