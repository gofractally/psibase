//! Typed messages over the peer manager (C++
//! `libraries/net/include/psibase/routing_base.hpp`).
//!
//! `routing_base` is the bottom of the C++ network layer: it frames and
//! logs what is sent, decodes and dispatches what arrives, and owns the one
//! message every connection starts with, `InitMessage`. The routing proper
//! (`shortest_path_routing`, which `psinode` uses; `direct_routing`, which
//! it does not) and the consensus layer sit on top; they are task T16 and
//! take [`NetEvent`]s from here.
//!
//! What `recv` does with a frame (`routing_base.hpp:102-133`, `:161-169`):
//!
//! | frame | action |
//! |---|---|
//! | empty | warning "Invalid message"; the peer is disconnected (`error`) |
//! | a type with no handler | ignored |
//! | body does not decode | warning with the decoder's text; disconnected (`error`) |
//! | `InitMessage` with a version other than 2 | disconnected (`error`) |
//! | `InitMessage{2, proofs, compressed}` | handed up (what the peer says of the proofs sections and of compressed blocks) |
//! | anything else | handed up |
//!
//! Not here: signature verification of signed messages
//! (`routing_base::recv(SignedMessage<T>)` calls `chain().verify`, which
//! needs the fork database: T16). A signed message is handed up as it
//! arrived, with its signature.

use crate::connection::{CloseCode, ConnectionInfo, DisconnectReason};
use crate::messages::{InitMessage, PROTOCOL_VERSION};
use crate::peer_manager::{PeerEvent, PeerEvents, PeerId, PeerManager, SendError, SendTicket};
use crate::serializer::{decode_native, Message};

/// What the routing and consensus layers are told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetEvent {
    /// A peer was added and `InitMessage` has been queued for it (C++
    /// `routing_base::connect(id)`; the derived routing's `connect` and
    /// `consensus().connect(id)` come next).
    Connect { peer: PeerId, info: ConnectionInfo },
    /// A message arrived and decoded (C++ `recv(peer, msg)` of the derived
    /// classes).
    Message { peer: PeerId, message: Message },
    /// The peer is gone (C++ `disconnect(id)`).
    Disconnect {
        peer: PeerId,
        reason: DisconnectReason,
    },
}

pub struct RoutingBase {
    peers: PeerManager,
    events: PeerEvents,
    /// What this node's `InitMessage` says of the proofs sections.
    proofs: bool,
    /// What this node's `InitMessage` says of compressed blocks.
    compressed: bool,
}

impl RoutingBase {
    pub fn new(peers: PeerManager, events: PeerEvents) -> RoutingBase {
        RoutingBase {
            peers,
            events,
            proofs: true,
            compressed: true,
        }
    }

    /// This node takes and has blocks without their proofs sections
    /// (`InitMessage::proofs = false`). Before the first connection.
    /// Makes this node one that asks for blocks as they are
    /// (`InitMessage::compressed = false`). Before the first connection.
    pub fn uncompressed(mut self) -> RoutingBase {
        self.compressed = false;
        self
    }

    pub fn without_proofs(mut self) -> RoutingBase {
        self.proofs = false;
        self
    }

    pub fn peers(&self) -> &PeerManager {
        &self.peers
    }

    /// C++ `routing_base::async_send(id, msg)`: logs "Sending message: ..."
    /// and queues the frame.
    pub fn async_send(&self, id: PeerId, message: &Message) -> Result<SendTicket, SendError> {
        if log::log_enabled!(target: "p2p", log::Level::Debug) {
            log::debug!(target: "p2p", "[peer {}] Sending message: {}", id, message.to_log_string());
        }
        self.peers.async_send(id, message.encode())
    }

    /// The same, waiting for room in the peer's outbox and for the write
    /// (C++ `async_send(id, msg, f)` with the caller continuing in `f`).
    pub async fn send(&self, id: PeerId, message: &Message) -> Result<(), SendError> {
        if log::log_enabled!(target: "p2p", log::Level::Debug) {
            log::debug!(target: "p2p", "[peer {}] Sending message: {}", id, message.to_log_string());
        }
        self.peers.send(id, message.encode()).await
    }

    /// C++ `routing_base::connect(id)`: the first message on a connection.
    pub fn connect(&self, id: PeerId) {
        let _ = self.async_send(
            id,
            &Message::Init(InitMessage {
                version: PROTOCOL_VERSION,
                proofs: self.proofs,
                compressed: self.compressed,
            }),
        );
    }

    /// C++ `routing_base::recv(peer, bytes)`. `None`: the frame was
    /// consumed, ignored, or got the peer disconnected.
    pub fn recv(&self, peer: PeerId, data: &[u8]) -> Option<Message> {
        if data.is_empty() {
            log::warn!(target: "p2p", "[peer {}] Invalid message", peer);
            self.peers.disconnect(peer, CloseCode::Error);
            return None;
        }
        let message = match decode_native(data) {
            Ok(Some(message)) => message,
            Ok(None) => return None,
            Err(e) => {
                log::warn!(target: "p2p", "[peer {}] {}", peer, e);
                self.peers.disconnect(peer, CloseCode::Error);
                return None;
            }
        };
        if log::log_enabled!(target: "p2p", log::Level::Debug) {
            log::debug!(target: "p2p", "[peer {}] Received message: {}", peer, message.to_log_string());
        }
        if let Message::Init(init) = &message {
            if init.version != PROTOCOL_VERSION {
                self.peers.disconnect(peer, CloseCode::Error);
                return None;
            }
            // Handed up: the consensus layer keeps what the peer said of
            // the proofs sections.
        }
        Some(message)
    }

    /// The next thing for the layers above; `None` when the manager is
    /// gone. Cancel-safe.
    pub async fn next_event(&mut self) -> Option<NetEvent> {
        loop {
            match self.events.recv().await? {
                PeerEvent::Connected { peer, info } => {
                    self.connect(peer);
                    return Some(NetEvent::Connect { peer, info });
                }
                PeerEvent::Message { peer, data } => {
                    if let Some(message) = self.recv(peer, &data) {
                        return Some(NetEvent::Message { peer, message });
                    }
                }
                PeerEvent::Disconnected { peer, reason } => {
                    return Some(NetEvent::Disconnect { peer, reason });
                }
            }
        }
    }
}
