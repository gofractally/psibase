//! The node object (C++ `node.hpp`: `Link`, `Routing`, `Consensus` and the
//! chain in one object) and the receive path of `routing_base.hpp`.
//!
//! The node is a synchronous state machine. It is told what happened
//! ([`Node::connect`], [`Node::recv`], [`Node::on_sent`],
//! [`Node::disconnect`]) and it queues what is to be done on the link in
//! [`Node::actions`]: frames to send and peers to close. Whoever drives it
//! (the event loop in `run.rs`, a test) drains the queue after every call.
//! That is the C++ model too: everything runs on the chain thread, sends
//! are queued per socket, and a handler runs to completion.
//!
//! **Single thread.** The node, the fork database and everything below are
//! `Rc` / `RefCell`: one thread executes blocks and handles every peer
//! message, and while a block executes nothing else is handled.

use crate::bft::BftState;
use crate::blocknet::{PeerConnection, ProducerState};
use crate::cft::CftState;
use crate::shortest_path_routing::RoutingState;
use psibase::{AccountNumber, Checksum256, Claim, TermNum};
use psinode_native::fork_db::{ForkDb, ForkError, ForkResult, ProducerSet};
use psinode_native::Error;
use psinode_net::{Message, NeedsSignature, PeerId, SignedMessage};
use std::collections::VecDeque;
use std::rc::Rc;

/// What the node wants done on the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Queue a framed message for a peer. `notify`: call
    /// [`Node::on_sent`] when it has been written (the C++ `send_handler`).
    Send {
        peer: PeerId,
        frame: Vec<u8>,
        notify: bool,
    },
    /// C++ `peers().disconnect(peer)`: close the connection (close code
    /// `error`).
    Disconnect { peer: PeerId },
}

/// Counters for the status report.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub messages_received: u64,
    pub messages_sent: u64,
    pub blocks_received: u64,
    pub blocks_sent: u64,
    pub envelopes_forwarded: u64,
    pub signed_verified: u64,
    pub signed_dropped: u64,
    pub state_checksums_received: u64,
    pub state_checksums_rebroadcast: u64,
    pub peers_disconnected_for_error: u64,
    pub last_peer_error: Option<String>,
    /// Messages of a service for the producers (`WasmProducerMessage`)
    /// that came for this node and had a signature that verified.
    pub producer_messages_received: u64,
    /// Such messages this node sent, one for each producer it went to.
    pub producer_messages_sent: u64,
    /// Producers such a message of this node did not go to: there was
    /// no route to them.
    pub producer_messages_unrouted: u64,
    /// Envelopes with such a message that were not forwarded because the
    /// next hop is the peer they came from.
    pub producer_messages_not_returned: u64,
}

pub struct Node {
    /// C++ `chain()`.
    pub chain: ForkDb,
    pub actions: VecDeque<Action>,
    pub(crate) peer_events: Option<crate::peer_manager::Events>,
    /// The peers the link has told us about and that we have not closed.
    pub(crate) connected: Vec<PeerId>,
    /// Catch-up (`blocknet::recv_block`): since when blocks of the past
    /// have been taken in without being executed, and how many. `None`:
    /// nothing waits.
    pub(crate) catch_up_waiting: Option<(std::time::Instant, u32)>,
    /// Catch-up: the fork database's `blocks_executed` and `execute_time`
    /// before the last run, from which the pace of that run is taken.
    pub(crate) catch_up_pace: (u64, std::time::Duration),
    /// Set when a write was refused because the store is full
    /// (`storage_full.rs`): from then on the node is stopping and takes no
    /// more messages. (Each block a peer sends would have the node try the
    /// block that had no room once more.)
    pub storage_full: Option<crate::storage_full::Watch>,
    /// Catch-up: blocks that were inserted on their hash links, in order;
    /// their signatures are settled before they are executed
    /// (`blocknet::execute_what_waits`).
    pub(crate) catch_up_unsettled: Vec<psibase::Checksum256>,
    /// Blocks dated ahead of this node's clock that wait for their time,
    /// and what came behind them, by connection
    /// (`blocknet::FUTURE_BLOCK_BOUND`). A connection that has nothing
    /// waiting has no entry.
    pub(crate) held: std::collections::BTreeMap<PeerId, crate::blocknet::HeldQueue>,
    /// The arrivals that were held, counted: their order over all
    /// connections.
    pub(crate) held_seq: u64,

    // shortest_path_routing
    pub routing: RoutingState,

    // blocknet
    /// C++ `blocknet::self`: this node's producer name (`--producer`); the
    /// null account for a node that does not produce or vote.
    pub self_: AccountNumber,
    pub active_producers: [Option<Rc<ProducerSet>>; 2],
    pub current_term: TermNum,
    pub state: ProducerState,
    pub peers: Vec<PeerConnection>,

    pub cft: CftState,
    pub bft: BftState,

    pub stats: Stats,

    /// T26: what the snapshot states of the connections own (snapshot.rs).
    pub snapshot: crate::snapshot::SnapshotStates,

    /// T23: the producer's state (producer.rs).
    pub production: crate::producer::ProductionState,
    /// This node follows for a program that links it and asked for what
    /// only such a program may (`run::Embedding`): it never takes a
    /// producer's name, a key or a producer's state. Always false in
    /// `psinode` (it is set under the feature `embedding` only).
    pub(crate) embedded_follower: bool,
    /// Attesting delta sets (`delta_attest.rs`).
    pub delta_attest: crate::delta_attest::DeltaAttestState,
    /// What each peer's `InitMessage` said of the proofs sections of
    /// blocks (doc/consensus/block-sections.md, section 4).
    pub(crate) peer_proofs: std::collections::BTreeMap<PeerId, bool>,
    /// Whether this node has the proofs sections: false in a node that
    /// asked for blocks without them (`without_proofs`).
    pub(crate) proofs: bool,
    /// What each peer's `InitMessage` said of compressed blocks (section
    /// 12): true, it is sent `BlockPartsMessage`.
    pub(crate) peer_compressed: std::collections::BTreeMap<PeerId, bool>,
    /// What this node's `InitMessage` says of compressed blocks
    /// (`block-compression`).
    pub(crate) compressed: bool,
    /// Since when each peer that asked for compressed blocks has waited
    /// for the next block's compressed parts (`blocknet`, the send loop).
    pub(crate) awaiting_row: std::collections::BTreeMap<PeerId, std::time::Instant>,
    /// Blocks sent and received in compressed parts, how many sends waited
    /// for the worker, and for how long in all and at the longest.
    pub block_parts_sent: u64,
    pub block_parts_received: u64,
    pub row_waits: u64,
    pub row_wait_time: std::time::Duration,
    pub row_wait_longest: std::time::Duration,
    /// Bytes of block messages sent, as they went on the wire.
    pub block_bytes_sent: u64,
    /// Bytes of block messages received.
    pub block_bytes_received: u64,
    /// T23: a consensus failure where no result reaches the loop.
    pub(crate) production_failure: bool,
}

/// C++ `ProducerSet::operator==` (defaulted): the algorithm, the producers
/// and the *identity* of the auth state.
pub(crate) fn producer_set_eq(a: &ProducerSet, b: &ProducerSet) -> bool {
    a.algorithm == b.algorithm
        && a.active_producers == b.active_producers
        && match (&*a.auth_state.borrow(), &*b.auth_state.borrow()) {
            (None, None) => true,
            (Some(x), Some(y)) => Rc::ptr_eq(x, y),
            _ => false,
        }
}

/// `shared_ptr` identity of two optional producer sets.
pub(crate) fn same_ptr(a: &Option<Rc<ProducerSet>>, b: &Option<Rc<ProducerSet>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

pub(crate) fn other(text: impl Into<String>) -> ForkError {
    ForkError::Other(Error::msg(text))
}

pub(crate) fn hex(id: &Checksum256) -> String {
    psio::hex::to_hex(id)
}

impl Node {
    /// C++ `node(ctx, system, prover)` then `set_producer_id` and
    /// `load_producers` (`main.cpp:1948-1959`).
    pub fn new(chain: ForkDb) -> ForkResult<Node> {
        let mut node = Node::unloaded(chain);
        node.load_producers()?;
        Ok(node)
    }

    /// A node that is started as producer `producer`, as `new_producer`
    /// starts it, without keys or the producer socket (the tests of the
    /// consensus record: the name a node is started with is not a name it
    /// is given while it runs). `configure` runs before the name is given,
    /// as `main` handles its options first.
    pub fn new_as(
        chain: ForkDb,
        producer: psibase::AccountNumber,
        configure: impl FnOnce(&mut Node),
    ) -> ForkResult<Node> {
        let mut node = Node::unloaded(chain);
        configure(&mut node);
        node.set_producer_id(producer)?;
        node.load_producers()?;
        Ok(node)
    }

    /// The node before `load_producers` (T23: a producer is given its keys
    /// and its name first, `main.cpp:1949-1959`; see
    /// `producer.rs`, `Node::new_producer`).
    pub(crate) fn unloaded(mut chain: ForkDb) -> Node {
        // A producer change record is passed through the light check
        // before the fork database writes it (`LIGHT-RECORDS.md`).
        chain.set_light_verify(crate::snapshot::light_verify);
        chain.set_confirm_verify(crate::snapshot::verify_block_confirm);
        chain.set_block_data_verify(crate::snapshot::verify_block_data_of);
        // (the blocks after the irreversible one were read with their
        // rows before the check was installed)
        if let Err(e) = chain.check_block_data_at_start() {
            log::error!(target: "chain", "the stored consensus data of the blocks read at start was not checked: {e}");
        }
        Node {
            chain,
            actions: VecDeque::new(),
            peer_events: None,
            connected: Vec::new(),
            catch_up_waiting: None,
            catch_up_pace: (0, std::time::Duration::ZERO),
            storage_full: None,
            catch_up_unsettled: Vec::new(),
            held: Default::default(),
            held_seq: 0,
            routing: RoutingState::new(),
            self_: AccountNumber::default(),
            active_producers: [None, None],
            current_term: 0,
            state: ProducerState::Unknown,
            peers: Vec::new(),
            cft: CftState::default(),
            bft: BftState::default(),
            stats: Stats::default(),
            snapshot: Default::default(),
            production: Default::default(),
            embedded_follower: false,
            delta_attest: Default::default(),
            peer_proofs: Default::default(),
            proofs: true,
            peer_compressed: Default::default(),
            compressed: true,
            awaiting_row: Default::default(),
            block_parts_sent: 0,
            block_parts_received: 0,
            row_waits: 0,
            row_wait_time: Default::default(),
            row_wait_longest: Default::default(),
            block_bytes_sent: 0,
            block_bytes_received: 0,
            production_failure: false,
        }
    }

    // ---- routing_base.hpp: sending ----

    /// C++ `routing_base::async_send(id, msg)`.
    pub(crate) fn async_send(&mut self, peer: PeerId, message: &Message) {
        self.send_message(peer, message, false);
    }

    /// C++ `async_send(id, msg, send_handler(connection))`.
    pub(crate) fn async_send_notify(&mut self, peer: PeerId, message: &Message) {
        self.send_message(peer, message, true);
    }

    fn send_message(&mut self, peer: PeerId, message: &Message, notify: bool) {
        if log::log_enabled!(target: "p2p", log::Level::Debug) {
            log::debug!(target: "p2p", "[peer {peer}] Sending message: {}", message.to_log_string());
        }
        self.stats.messages_sent += 1;
        self.actions.push_back(Action::Send {
            peer,
            frame: message.encode(),
            notify,
        });
    }

    /// A message that was serialized earlier (a deferred message).
    pub(crate) fn async_send_frame(&mut self, peer: PeerId, frame: Vec<u8>) {
        if log::log_enabled!(target: "p2p", log::Level::Debug) {
            log::debug!(target: "p2p", "[peer {peer}] Sending message: {}", psinode_net::message_to_string(&frame));
        }
        self.stats.messages_sent += 1;
        self.actions.push_back(Action::Send {
            peer,
            frame,
            notify: false,
        });
    }

    /// C++ `peers().disconnect(peer)`: the routing and consensus layers
    /// forget the peer at once, then the connection is closed.
    pub(crate) fn disconnect_peer(&mut self, peer: PeerId) {
        if let Some(pos) = self.connected.iter().position(|p| *p == peer) {
            self.connected.remove(pos);
            self.routing_disconnect(peer);
            self.actions.push_back(Action::Disconnect { peer });
        }
    }

    // ---- what the link tells the node ----

    /// Queues an established, admitted native peer. Construct the connection
    /// on the node thread inside [`crate::run::NodeHandle::call`]. Read
    /// completions may use `tokio::task::spawn_local`.
    /// Returns false and closes the connection if the vault is locked or
    /// the loop is stopped.
    pub fn add_peer(&self, connection: Rc<dyn psinode_native::socket::ConnectionBase>) -> bool {
        use crate::transport::{CloseCode, Handoff};
        match self.queue_peer(|| connection.clone()) {
            Handoff::Queued => return true,
            Handoff::Paused => connection.close(CloseCode::Normal),
            Handoff::Stopping => connection.close(CloseCode::Shutdown),
        }
        false
    }

    pub(crate) fn queue_peer(
        &self,
        make: impl FnOnce() -> Rc<dyn crate::transport::ConnectionBase>,
    ) -> crate::transport::Handoff {
        use crate::transport::Handoff;
        let Some(events) = &self.peer_events else {
            return Handoff::Stopping;
        };
        if self.chain.system_context().vault_gate.closed() {
            return Handoff::Paused;
        }
        events.add(make());
        Handoff::Queued
    }

    /// C++ `peer_manager::add_connection` → `network().connect(id)`. The
    /// `InitMessage` has been queued by the peer manager already.
    pub fn connect(&mut self, peer: PeerId) -> ForkResult<()> {
        self.connected.push(peer);
        match self.routing_connect(peer) {
            Err(ForkError::Other(e)) => {
                log::warn!(target: "p2p", "[peer {peer}] {e}");
                self.disconnect_peer(peer);
                Ok(())
            }
            other => other,
        }
    }

    /// [`Node::connect`] for a link that has the peer's `InitMessage`
    /// already (it is the first frame of a connection), and for tests
    /// that stand for a link: `proofs` is what that message said.
    /// A peer that asked for blocks as they are (`compressed = false`).
    pub fn connect_peer(&mut self, peer: PeerId, proofs: bool) -> ForkResult<()> {
        self.connect_peer_as(peer, proofs, false)
    }

    /// `proofs`, `compressed`: what the peer's `InitMessage` said.
    pub fn connect_peer_as(
        &mut self,
        peer: PeerId,
        proofs: bool,
        compressed: bool,
    ) -> ForkResult<()> {
        self.peer_proofs.insert(peer, proofs);
        self.peer_compressed.insert(peer, compressed);
        self.connect(peer)
    }

    /// The link lost or closed the connection (C++ `async_recv` with an
    /// error → `disconnect(id)`).
    pub fn disconnect(&mut self, peer: PeerId) {
        self.peer_proofs.remove(&peer);
        self.peer_compressed.remove(&peer);
        self.awaiting_row.remove(&peer);
        if let Some(pos) = self.connected.iter().position(|p| *p == peer) {
            self.connected.remove(pos);
            self.routing_disconnect(peer);
        }
    }

    /// C++ `routing_base::recv` for a decoded message: `try_recv_impl`. An
    /// error is logged and the peer disconnected; only a consensus failure
    /// comes back.
    pub fn recv(&mut self, peer: PeerId, message: Message) -> ForkResult<()> {
        if !self.connected.contains(&peer) {
            // C++: `if (!c->closed) network().recv(...)`
            return Ok(());
        }
        if self.storage_full.as_ref().is_some_and(|watch| watch.seen()) {
            return Ok(());
        }
        // What waited for its time and waits no longer goes first
        // (`blocknet::take_held`): it came first.
        self.take_held()?;
        if !self.connected.contains(&peer) {
            return Ok(());
        }
        self.stats.messages_received += 1;
        let began = crate::clock::now();
        let result = self.dispatch(peer, message);
        // (a peer whose snapshot the node is receiving is not idle while
        // the node is busy: `snapshot::RECEIVE_IDLE`)
        self.receiving_not_idle_for(crate::clock::now().saturating_duration_since(began));
        match result {
            Err(ForkError::Other(e)) => {
                log::warn!(target: "p2p", "[peer {peer}] {e}");
                self.stats.peers_disconnected_for_error += 1;
                self.stats.last_peer_error = Some(e.to_string());
                self.disconnect_peer(peer);
                Ok(())
            }
            other => other,
        }
    }

    /// A raw frame, as it is inside a routing envelope (C++
    /// `routing_base::recv(peer, std::vector<char>&&)`).
    pub(crate) fn recv_frame(&mut self, peer: PeerId, frame: &[u8]) -> ForkResult<()> {
        if frame.is_empty() {
            log::warn!(target: "p2p", "[peer {peer}] Invalid message");
            self.disconnect_peer(peer);
            return Ok(());
        }
        match psinode_net::decode_native(frame) {
            Ok(Some(message)) => {
                if log::log_enabled!(target: "p2p", log::Level::Debug) {
                    log::debug!(target: "p2p", "[peer {peer}] Received message: {}", message.to_log_string());
                }
                self.dispatch(peer, message)
            }
            Ok(None) => Ok(()),
            Err(e) => Err(other(e.to_string())),
        }
    }

    pub(crate) fn dispatch(&mut self, peer: PeerId, message: Message) -> ForkResult<()> {
        // A message about a block that waits on this connection for its
        // time waits behind it (`blocknet::hold_message`).
        let message = match self.hold_message(peer, message) {
            Ok(held) => return held,
            Err(message) => message,
        };
        // Catch-up (`blocknet::recv_block`): blocks wait only for more
        // blocks. Whatever else comes is handled after them, as it would
        // have been had each been executed when it came (a signature of a
        // block's state needs that state; a routing envelope is unwrapped
        // into this function, so what it carries is covered too).
        // (All of them: a run is executed a slice at a time, and what
        // this message is about may be in its last slice.)
        // Executed, not committed: the commits of a run can be owed for a
        // while yet (`ForkDb::commit_what_the_run_asked_for`), and the
        // commit point this message then sees is an older one, which is a
        // true one.
        if !matches!(message, Message::Block(_) | Message::BlockParts(_))
            && (self.catch_up_waiting.is_some() || !self.catch_up_unsettled.is_empty())
        {
            loop {
                self.execute_what_waits()?;
                if !self.chain.more_to_execute {
                    break;
                }
            }
        }
        match message {
            // routing_base (the link consumes it; a mock link may pass it on)
            Message::Init(init) => {
                if init.version != psinode_net::PROTOCOL_VERSION {
                    self.disconnect_peer(peer);
                } else {
                    self.peer_proofs.insert(peer, init.proofs);
                    self.peer_compressed.insert(peer, init.compressed);
                }
                Ok(())
            }
            // shortest_path_routing
            Message::RouteUpdate(msg) => self.recv_route_update(peer, &msg),
            Message::RouteSeqnoRequest(msg) => self.recv_route_seqno_request(peer, &msg),
            Message::RequestRoutes(_) => {
                self.send_routes(peer);
                Ok(())
            }
            Message::RoutingEnvelope(msg) => self.recv_routing_envelope(peer, msg),
            // blocknet
            Message::Hello(msg) => self.recv_hello(peer, &msg),
            Message::Block(msg) => self.recv_block(peer, &msg),
            Message::BlockParts(msg) => self.recv_block_parts(peer, msg),
            Message::StateChecksum(msg) => self.recv_state_checksum(peer, &msg),
            Message::BlockHeader(msg) => self.recv_block_header(peer, &msg),
            Message::SnapshotPart(msg) => self.recv_snapshot_part(peer, &msg),
            Message::SnapshotVerify(msg) => self.recv_snapshot_verify(peer, &msg),
            // cft
            Message::Confirm(msg) => {
                if self.verify_signature_at_head(peer, &msg) {
                    let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                    self.recv_confirm(peer, &data)?;
                }
                Ok(())
            }
            Message::RequestVoteRequest(msg) => {
                if self.verify_signature_at_head(peer, &msg) {
                    let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                    self.recv_request_vote_request(peer, &data)?;
                }
                Ok(())
            }
            Message::RequestVoteResponse(msg) => {
                if self.verify_signature_at_head(peer, &msg) {
                    let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                    self.recv_request_vote_response(peer, &data)?;
                }
                Ok(())
            }
            // bft
            Message::Prepare(msg) => {
                let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                if self.verify_signature(peer, &msg, (data.block_id, data.producer)) {
                    self.recv_prepare(peer, &msg, &data)?;
                }
                Ok(())
            }
            Message::Commit(msg) => {
                let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                if self.verify_signature(peer, &msg, (data.block_id, data.producer)) {
                    self.recv_commit(peer, &msg, &data)?;
                }
                Ok(())
            }
            Message::ViewChange(msg) => {
                if self.verify_signature_at_head(peer, &msg) {
                    let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                    self.recv_view_change(peer, &msg, &data)?;
                }
                Ok(())
            }
            Message::RequestView(_) => {
                self.send_all_view_changes(peer);
                Ok(())
            }
            // attesting delta sets
            Message::DeltaCommit(msg) => {
                self.recv_delta_commit(msg.commit);
                Ok(())
            }
            Message::DeltaReveal(msg) => {
                self.recv_delta_reveal(psibase::DeltaSetRef {
                    through: msg.through,
                    id: msg.id,
                });
                Ok(())
            }
            // leaving
            Message::Leave(msg) => {
                let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                if self.verify_signature(peer, &msg, (data.head, data.producer)) {
                    self.recv_leave(peer, &data)?;
                }
                Ok(())
            }
            Message::WasmProducer(msg) => {
                // (bare from a neighbour, or out of an envelope for this
                // node: both come here)
                let checked = self.check_producer_message(&msg);
                match &checked {
                    Ok(()) => self.stats.signed_verified += 1,
                    Err(e) => {
                        self.stats.signed_dropped += 1;
                        log::debug!(target: "p2p", "[peer {peer}] A service's message for the producers dropped: {e}");
                    }
                }
                if checked.is_ok() {
                    // T23. C++ `blocknet::recv(WasmProducerMessage)` hands
                    // the data to the `x-http` service on the producer
                    // socket. A node without local services has nobody to
                    // give it to.
                    let data = msg.unpack().map_err(|e| other(e.to_string()))?;
                    let usage = self.production.recv_usage.clone();
                    self.stats.producer_messages_received += 1;
                    self.recv_wasm_producer(&data, usage);
                }
                Ok(())
            }
        }
    }

    /// C++ `routing_base::verify_signature` as `recv(SignedMessage<T>)`
    /// uses it: a message whose signature does not verify is dropped
    /// without disconnecting, because this node may be ahead of or behind
    /// its origin. `block`: the block the message is about, for messages
    /// that have a `block_id` (they are verified against that block's auth
    /// state); the others are verified against the head's.
    pub(crate) fn verify_signature<T: NeedsSignature>(
        &mut self,
        peer: PeerId,
        msg: &SignedMessage<T>,
        block: (Checksum256, AccountNumber),
    ) -> bool {
        let checked = self.check_signature(msg, block);
        self.count_signature(peer, checked)
    }

    /// The same for a message that names no block ([`Self::check_signature_at_head`]).
    pub(crate) fn verify_signature_at_head<T: NeedsSignature + NamesProducer>(
        &mut self,
        peer: PeerId,
        msg: &SignedMessage<T>,
    ) -> bool {
        let checked = self.check_signature_at_head(msg);
        self.count_signature(peer, checked)
    }

    fn count_signature(&mut self, peer: PeerId, checked: Result<(), Error>) -> bool {
        match checked {
            Ok(()) => {
                self.stats.signed_verified += 1;
                true
            }
            Err(e) => {
                self.stats.signed_dropped += 1;
                log::debug!(target: "p2p", "[peer {peer}] Message dropped: {e}");
                false
            }
        }
    }

    pub(crate) fn check_signature<T: NeedsSignature>(
        &self,
        msg: &SignedMessage<T>,
        (block_id, producer): (Checksum256, AccountNumber),
    ) -> Result<(), Error> {
        let raw = msg.signed_bytes();
        let claim: Claim = signer_of(msg)?;
        self.chain
            .verify_block(&block_id, &raw, producer, &claim, &msg.signature)
    }

    /// The signature of a message that names no block: verified at the
    /// head, in the auth state of the producer set in which the message's
    /// producer has the message's claim, the current one or the one that
    /// is coming (as a message with a block is at its block). While a
    /// change is pending, a claim of the next set can need a verify
    /// service that only the next set's auth state has: verified in the
    /// current set's alone, every such message was dropped, and a chain
    /// whose change installed the service of its own new claims stopped.
    pub(crate) fn check_signature_at_head<T: NeedsSignature + NamesProducer>(
        &self,
        msg: &SignedMessage<T>,
    ) -> Result<(), Error> {
        let raw = msg.signed_bytes();
        let data = msg.unpack().map_err(|e| Error::msg(e.to_string()))?;
        self.chain
            .verify_at_head(&raw, data.named_producer(), data.signer(), &msg.signature)
    }
}

impl Node {
    /// A service's message for the producers is taken, and carried on, only
    /// from a producer of the head's schedule or of the one that is coming,
    /// under the claim that schedule has for it. The signature alone says
    /// nothing: the claim is the message's own, and a claim that names no
    /// service needs no signature at all. The cheap check is first.
    pub(crate) fn check_producer_message(
        &self,
        msg: &SignedMessage<psinode_net::WasmProducerMessage>,
    ) -> Result<(), Error> {
        let data = msg.unpack().map_err(|e| Error::msg(e.to_string()))?;
        producer_claim_check(
            self.active_producers[0].as_deref(),
            self.active_producers[1].as_deref(),
            data.producer,
            &data.signer,
        )
        .map_err(Error::msg)?;
        self.check_signature_at_head(msg)
    }
}

/// Whether `claim` is the claim `producer` has in the current schedule or
/// in the next one. The error says which of the two things failed.
pub(crate) fn producer_claim_check(
    current: Option<&ProducerSet>,
    next: Option<&ProducerSet>,
    producer: AccountNumber,
    claim: &Claim,
) -> Result<(), String> {
    let theirs: Vec<Claim> = [current, next]
        .into_iter()
        .flatten()
        .filter_map(|set| set.get_claim(producer))
        .collect();
    if theirs.is_empty() {
        return Err(format!(
            "{producer} is not a producer of the head's schedule nor of the next"
        ));
    }
    if !theirs.contains(claim) {
        return Err(format!(
            "the claim it names is not the one the schedule has for {producer}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod producer_claim_tests {
    use super::*;
    use psibase::{CftConsensus, ConsensusData, Producer};

    fn key(tag: u8) -> Claim {
        Claim {
            verifier: psibase::sha256(b"a checker's code"),
            rawData: vec![tag; 33],
        }
    }

    fn set(producers: &[(&str, Claim)]) -> ProducerSet {
        ProducerSet::new(&ConsensusData::CftConsensus(CftConsensus {
            producers: producers
                .iter()
                .map(|(name, auth)| Producer {
                    name: name.parse().unwrap(),
                    auth: auth.clone(),
                    finality: None,
                })
                .collect(),
        }))
    }

    #[test]
    fn a_producer_message_is_taken_under_the_schedules_claim_alone() {
        let name = |text: &str| -> AccountNumber { text.parse().unwrap() };
        let current = set(&[("a", key(1)), ("b", key(2))]);
        // The change that is coming: b has a new key, c is new.
        let next = set(&[("a", key(1)), ("b", key(7)), ("c", key(3))]);
        let check = |next: Option<&ProducerSet>, producer: &str, claim: &Claim| {
            producer_claim_check(Some(&current), next, name(producer), claim)
        };
        // The producer's own claim, in the current set or the next.
        assert_eq!(check(None, "a", &key(1)), Ok(()));
        assert_eq!(check(Some(&next), "b", &key(2)), Ok(()));
        assert_eq!(check(Some(&next), "b", &key(7)), Ok(()));
        assert_eq!(check(Some(&next), "c", &key(3)), Ok(()));
        // Not a producer: whatever the claim, its own valid key too.
        let not_one =
            "mallory is not a producer of the head's schedule nor of the next".to_string();
        assert_eq!(check(Some(&next), "mallory", &key(9)), Err(not_one.clone()));
        assert_eq!(
            check(Some(&next), "mallory", &Claim::default()),
            Err(not_one)
        );
        assert_eq!(
            check(None, "c", &key(3)),
            Err("c is not a producer of the head's schedule nor of the next".to_string())
        );
        // A producer's name with another key, or with the key b has only after the change.
        let wrong = |who: &str| {
            Err(format!(
                "the claim it names is not the one the schedule has for {who}"
            ))
        };
        assert_eq!(check(Some(&next), "a", &key(9)), wrong("a"));
        assert_eq!(check(None, "b", &key(7)), wrong("b"));
        // A producer's name with the claim that names no service (which
        // needs no signature): not the schedule's claim.
        assert_eq!(check(Some(&next), "a", &Claim::default()), wrong("a"));
        // Nothing is known of the schedule yet: nothing is taken.
        assert!(producer_claim_check(None, None, name("a"), &key(1)).is_err());
    }
}

/// The producer a signed message that names no block says it is from.
pub(crate) trait NamesProducer {
    fn named_producer(&self) -> AccountNumber;
}

impl NamesProducer for psinode_net::ConfirmMessage {
    fn named_producer(&self) -> AccountNumber {
        self.follower_id
    }
}

impl NamesProducer for psinode_net::RequestVoteRequest {
    fn named_producer(&self) -> AccountNumber {
        self.candidate_id
    }
}

impl NamesProducer for psinode_net::RequestVoteResponse {
    fn named_producer(&self) -> AccountNumber {
        self.voter_id
    }
}

impl NamesProducer for psinode_net::ViewChangeMessage {
    fn named_producer(&self) -> AccountNumber {
        self.producer
    }
}

impl NamesProducer for psinode_net::WasmProducerMessage {
    fn named_producer(&self) -> AccountNumber {
        self.producer
    }
}

/// The `signer` of a signed message.
pub(crate) fn signer_of<T: NeedsSignature>(msg: &SignedMessage<T>) -> Result<Claim, Error> {
    let data = msg.unpack().map_err(|e| Error::msg(e.to_string()))?;
    Ok(data.signer().clone())
}
