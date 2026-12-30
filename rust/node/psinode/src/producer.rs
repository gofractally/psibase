//! Block production (plan T23): the producing half of C++
//! `libraries/net/include/psibase/blocknet.hpp` and what a producer needs
//! around it.
//!
//! | here | C++ |
//! |---|---|
//! | [`Node::start_leader`], [`Node::on_block_timer`] | `blocknet::start_leader` and the callback of `_block_timer` (`blocknet.hpp:739-804`) |
//! | [`Node::stop_leader`], [`Node::drop_deferred_transactions`], [`Node::retry_deferred_transactions`] | `:808-849` |
//! | [`Node::push_boot`] | `:851-929` |
//! | [`Node::process_transactions`], [`Node::schedule_process_transactions`] | `:933-988` |
//! | [`Node::async_shutdown`] | `:991-999` |
//! | [`Node::set_producer_id`], [`Node::for_each_key`], [`Node::for_each_key_of`] | `:648-702` |
//! | [`Node::sign_message`] | `message_serializer.hpp:27-34` (`sign_message`) |
//! | [`Node::multicast_producers`], [`Node::multicast_producers_after_block`], [`Node::sendto_after_block`] | `shortest_path_routing.hpp:232-262` |
//! | [`Node::publish_state_signatures`] | the commit callback of `blocknet::load_producers` (`:603-617`) |
//! | [`Node::recv_wasm_producer`], [`ProducerMulticastSocket`] | `:256-280`, `:1388-1399`, `ForkDb::recvMessage` |
//! | [`Node::next_deadline`], [`Node::on_deadline`] | the timers: `_block_timer`, `cft::_election_timer`, the BFT timers |
//! | [`NodeProver`] | the `std::shared_ptr<CompoundProver>` the C++ node gives its `ForkDb` |
//!
//! # Timers
//!
//! The C++ gives each timer to the io context. Here every timer is a
//! deadline in the node's state; the loop (`run.rs`) sleeps until
//! [`Node::next_deadline`] and calls [`Node::on_deadline`], which runs what
//! is due. The block timer is on the system clock (a block's time is wall
//! time); the others are on the monotonic clock.
//!
//! # The transaction loop
//!
//! C++ `process_transactions` posts itself to the io context after every
//! transaction, so that other work (a peer's message, an HTTP request, the
//! block timer) goes between two transactions. Here the loop calls
//! [`Node::process_transactions`] once per pass while
//! [`Node::transaction_loop_running`] says so, after everything else that is
//! ready.

use crate::blocknet::ProducerState;
use crate::node::{other, Node};
use psibase::{AccountNumber, Checksum256, Claim, SignedTransaction, TransactionTrace};
use psinode_native::fork_db::{BlockHeaderState, ForkError, ForkResult};
use psinode_net::{
    Message, NeedsSignature, PeerId, RoutingEnvelope, SignedMessage, StateChecksumMessage,
    WasmProducerMessage,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The node's keys as the execution layer's `Prover`
/// (`psinode_native::prover::Prover`): `psinode-prover`'s provers answer
/// with an empty proof when they do not hold the key, and the fork
/// database's `CheckedProver` turns that into "No key found for ...".
pub struct NodeProver(pub Arc<psinode_prover::CompoundProver>);

impl psinode_native::prover::Prover for NodeProver {
    fn prove(&self, data: &[u8], claim: &Claim) -> psinode_native::Result<Vec<u8>> {
        use psinode_prover::Prover;
        self.0
            .prove(data, claim)
            .map_err(|e| psinode_native::Error::msg(e.to_string()))
    }
}

/// What the services queued for the producers through socket 0
/// (`SocketRow::producer_multicast`), until the node sends it.
pub type ProducerOutbox = Rc<RefCell<VecDeque<Vec<u8>>>>;

/// C++ `blocknet::ProducerMulticastSocket`: a `socketSend` on it becomes a
/// signed `WasmProducerMessage` to every producer. The C++ posts the send to
/// the chain thread; here the data waits in the outbox for the loop's next
/// pass ([`Node::flush_production`]).
pub struct ProducerMulticastSocket {
    base: psinode_native::socket::SocketBase,
    outbox: ProducerOutbox,
}

impl psinode_native::socket::Socket for ProducerMulticastSocket {
    fn base(&self) -> &psinode_native::socket::SocketBase {
        &self.base
    }
    fn send(
        self: Rc<Self>,
        _writer: &psinode_native::db::Writer,
        data: &[u8],
        _flags: u32,
    ) -> psinode_native::Result<()> {
        self.outbox.borrow_mut().push_back(data.to_vec());
        Ok(())
    }
    fn info(&self) -> psibase::SocketInfo {
        psibase::SocketInfo::ProducerMulticastSocketInfo(psibase::ProducerMulticastSocketInfo {})
    }
}

/// The time between two blocks (C++ `_block_interval`'s value). The HTTP
/// side is told it: a query that waits for a block waits this long and a
/// margin (`psinode_http::parking`).
pub const BLOCK_INTERVAL: Duration = Duration::from_secs(1);

/// The producer's part of the node's state (C++ members of `blocknet`).
/// The leader could not start a block. It makes no block, stays up and
/// tries again at the next block time (`Node::start_leader`); this is
/// what it remembers of the failures, for its log and its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartFailure {
    /// The error of the last attempt.
    pub error: String,
    /// When the first attempt failed.
    pub since: SystemTime,
    /// Attempts that failed, one after another.
    pub attempts: u64,
    /// Lines logged for them.
    pub logged: u64,
    first: std::time::Instant,
    last_logged: std::time::Instant,
    /// The time from the last line to the next.
    wait: Duration,
}

impl StartFailure {
    /// The first line is logged at the first failure, the next no sooner
    /// than this after it; each wait is twice the one before, up to
    /// [`Self::LONGEST_WAIT`].
    pub const FIRST_WAIT: Duration = Duration::from_secs(1);
    pub const LONGEST_WAIT: Duration = Duration::from_secs(60);

    /// Counts a failed attempt. Whether it is to be logged.
    pub fn note(
        failure: &mut Option<StartFailure>,
        error: String,
        now: std::time::Instant,
        wall: SystemTime,
    ) -> bool {
        match failure {
            None => {
                *failure = Some(StartFailure {
                    error,
                    since: wall,
                    attempts: 1,
                    logged: 1,
                    first: now,
                    last_logged: now,
                    wait: Self::FIRST_WAIT,
                });
                true
            }
            Some(f) => {
                f.error = error;
                f.attempts += 1;
                if now.saturating_duration_since(f.last_logged) < f.wait {
                    return false;
                }
                f.logged += 1;
                f.last_logged = now;
                f.wait = (f.wait * 2).min(Self::LONGEST_WAIT);
                true
            }
        }
    }

    /// How long the failures have lasted.
    pub fn lasted(&self, now: std::time::Instant) -> Duration {
        now.saturating_duration_since(self.first)
    }
}

pub struct ProductionState {
    /// Set while this node is the leader and cannot start a block; `None`
    /// from where it stops leading ([`Node::drop_deferred_transactions`]).
    pub start_failure: Option<StartFailure>,
    /// C++ `_block_timer`: when the block being built is finished, or,
    /// with no block open, when the leader tries to start one. `None`:
    /// not waiting (C++ `_leader_cancel` tells a cancelled wait from a live
    /// one; here a cancelled wait is simply gone).
    pub block_timer: Option<SystemTime>,
    /// This node is the leader and has no block open because the block
    /// after its head would be dated ahead of its clock: it starts one
    /// when the block timer says that time has come
    /// ([`Node::start_leader`]). Not a failure.
    pub waits_for_head_time: bool,
    /// C++ `_block_interval`.
    pub block_interval: Duration,
    /// C++ `_trx_loop_running`.
    pub trx_loop_running: bool,
    /// A transaction taken from the queue that did not fit in the block
    /// that was open (ConfigRow::maxBlockSize). It goes first in the next
    /// block this node produces.
    pub held_transaction: Option<SignedTransaction>,
    /// C++ `_deferred_transactions`, `_retry_transactions`, `_deferred_ids`:
    /// transactions that needed service code this node had not compiled.
    /// This node compiles where it runs, so `ForkDb::push_transaction`
    /// never defers and these stay empty; the code that drains them is the
    /// C++ code.
    pub deferred_transactions: Vec<SignedTransaction>,
    pub retry_transactions: VecDeque<SignedTransaction>,
    pub deferred_ids: BTreeSet<Checksum256>,
    /// Set by the database's `nextTransaction` callback (C++
    /// `onChangeNextTransaction`, which posts `schedule_process_transactions`).
    /// Usage metering: who the peer message being handled is charged to,
    /// the owner of the connection it arrived on (C++
    /// `network().connectionUsage(origin)`). Set by the services' peer
    /// manager around `Node::recv`; `None` for the node's own link.
    pub recv_usage: Option<psinode_native::usage_meter::UsageHandle>,
    pub transactions_available: Rc<Cell<bool>>,
    /// The node's keys (`--key`, the key endpoints).
    pub prover: Option<Arc<psinode_prover::CompoundProver>>,
    /// Set by the key endpoints (C++ `node.on_key_update()`).
    pub key_update: Rc<Cell<bool>>,
    /// Socket 0 of the services.
    pub producer_outbox: ProducerOutbox,
    /// The producers a service's message did not go to, and what was
    /// said of it.
    pub unrouted: Unrouted,
    /// Rust only: what a node that is not a producer does with what its
    /// services send to the producers (a transaction `r-transact`
    /// forwards). `None`, as in the C++ and in `psinode-rs`: it is dropped,
    /// so a transaction pushed to such a node is never applied. A program
    /// that links the node may take them instead
    /// (`run::Embedding::forward_to_producers`).
    #[cfg(feature = "embedding")]
    pub forward_when_not_producing: Option<crate::run::Forwarder>,
    /// Counters for the status report.
    pub blocks_produced: u64,
    pub transactions_pushed: u64,
    pub state_signatures_made: u64,
}

impl Default for ProductionState {
    fn default() -> ProductionState {
        ProductionState {
            start_failure: None,
            block_timer: None,
            waits_for_head_time: false,
            block_interval: BLOCK_INTERVAL,
            trx_loop_running: false,
            held_transaction: None,
            deferred_transactions: Vec::new(),
            retry_transactions: VecDeque::new(),
            deferred_ids: BTreeSet::new(),
            recv_usage: None,
            transactions_available: Rc::new(Cell::new(false)),
            prover: None,
            key_update: Rc::new(Cell::new(false)),
            producer_outbox: Rc::new(RefCell::new(VecDeque::new())),
            unrouted: Unrouted::default(),
            #[cfg(feature = "embedding")]
            forward_when_not_producing: None,
            blocks_produced: 0,
            transactions_pushed: 0,
            state_signatures_made: 0,
        }
    }
}

fn transaction_id(trx: &SignedTransaction) -> Checksum256 {
    psibase::sha256(trx.transaction.bytes())
}

fn micros_since_epoch(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_micros() as i64,
        Err(e) => -(e.duration().as_micros() as i64),
    }
}

/// C++ `floor2`: round toward negative infinity to a multiple of `d`.
/// The time of a block started at `micros` (a boundary of the block
/// interval, whole seconds). A start that 32 bits of seconds cannot hold
/// becomes the one time no block may have, so that the start is refused
/// with the words of that rule and nothing is cut to fit.
fn block_time_at(micros: i64) -> psibase::BlockTime {
    psibase::block_time_from_seconds(micros.div_euclid(1_000_000))
        .unwrap_or(psibase::BlockTime::from_ticks(u32::MAX))
}

fn floor2(micros: i64, d: i64) -> i64 {
    let mut rem = micros % d;
    if rem < 0 {
        rem += d;
    }
    micros - rem
}

fn empty_trace() -> TransactionTrace {
    TransactionTrace {
        action_traces: Vec::new(),
        error: None,
        cause: None,
    }
}

/// How often at most a node says that a service's message for the
/// producers did not go to all of them.
const UNROUTED_LOG_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// For how long a producer must have had no route, with messages for it
/// all the while, before that is a warning. A producer that is down, or
/// not connected yet right after a start, is the ordinary course of a
/// network: its messages are counted and said at debug level.
const UNROUTED_WARN_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// The producers a service's message could not be sent to for lack of a
/// route: since when, for each, and when that was last said.
#[derive(Default)]
pub struct Unrouted {
    /// The producer, with the first and the latest message that did not
    /// go to it in the present run of such messages.
    since: std::collections::BTreeMap<AccountNumber, (Instant, Instant)>,
    logged: Option<Instant>,
    since_log: u64,
}

impl Unrouted {
    /// One message of a service was sent: `routed` got it, `unrouted`
    /// did not. What to warn of, if anything: the producers that have
    /// had no route for [`UNROUTED_WARN_AFTER`] or longer, and how many
    /// messages did not go to every producer since the last warning.
    ///
    /// Nothing is a warning while this node has no peer at all (it is
    /// starting, or alone: there is nobody to have a route through), nor
    /// more often than [`UNROUTED_LOG_INTERVAL`]. A producer that got a
    /// message, or that no message was tried for in the last
    /// `UNROUTED_WARN_AFTER`, starts anew.
    pub fn note(
        &mut self,
        routed: &[AccountNumber],
        unrouted: &[AccountNumber],
        peers: usize,
        now: Instant,
    ) -> Option<(Vec<AccountNumber>, u64)> {
        for producer in routed {
            self.since.remove(producer);
        }
        // (a producer that left the schedule is in neither list)
        self.since.retain(|producer, _| unrouted.contains(producer));
        if unrouted.is_empty() {
            return None;
        }
        self.since_log += 1;
        let mut overdue = Vec::new();
        for producer in unrouted {
            let entry = self.since.entry(*producer).or_insert((now, now));
            if now.duration_since(entry.1) >= UNROUTED_WARN_AFTER {
                entry.0 = now;
            }
            entry.1 = now;
            if now.duration_since(entry.0) >= UNROUTED_WARN_AFTER {
                overdue.push(*producer);
            }
        }
        if peers == 0 || overdue.is_empty() {
            return None;
        }
        if self
            .logged
            .is_some_and(|last| now.duration_since(last) < UNROUTED_LOG_INTERVAL)
        {
            return None;
        }
        self.logged = Some(now);
        Some((overdue, std::mem::take(&mut self.since_log)))
    }
}

impl Node {
    /// C++ `node_type node(chainContext, system.get(), prover);
    /// node.chain().setProofWatchdogLimit(...); node.set_producer_id(producer);
    /// node.load_producers();` (`main.cpp:1949-1959`).
    pub fn new_producer(
        chain: psinode_native::fork_db::ForkDb,
        producer: AccountNumber,
        prover: Arc<psinode_prover::CompoundProver>,
        proof_timeout: Duration,
    ) -> ForkResult<Node> {
        let mut node = Node::unloaded(chain);
        node.set_prover(prover);
        node.chain
            .set_proof_watchdog_limit(proof_timeout)
            .map_err(production_error)?;
        node.install_producer_socket().map_err(production_error)?;
        node.set_producer_id(producer)?;
        node.load_producers()?;
        Ok(node)
    }

    // ---- keys ----

    /// The node's keys: the fork database signs blocks and state checksums
    /// with them, the node signs its consensus messages.
    pub fn set_prover(&mut self, prover: Arc<psinode_prover::CompoundProver>) {
        self.chain.set_prover(Rc::new(NodeProver(prover.clone())));
        self.production.prover = Some(prover);
    }

    /// Socket 0 (`SocketRow::producer_multicast`) of the node's socket set
    /// (C++ `load_producers`: `chain().setSocket(...)`), if the node has
    /// sockets (it has when it has local services).
    pub fn install_producer_socket(&mut self) -> Result<(), String> {
        use psinode_native::socket::Socket;
        let Some(sockets) = self.chain.system_context().sockets() else {
            return Ok(());
        };
        let socket: Rc<dyn Socket> = Rc::new(ProducerMulticastSocket {
            base: psinode_native::socket::SocketBase::new(),
            outbox: self.production.producer_outbox.clone(),
        });
        sockets
            .set(
                self.chain.writer(),
                psibase::SocketRow::PRODUCER_MULTICAST,
                &socket,
            )
            .map_err(|e| e.to_string())
    }

    /// C++ `blocknet::set_producer_id`.
    pub fn set_producer_id(&mut self, prod: AccountNumber) -> ForkResult<()> {
        if self.embedded_follower && prod != AccountNumber::default() {
            return Err(psinode_native::fork_db::ForkError::Other(
                psinode_native::Error::msg(EMBEDDED_FOLLOWER),
            ));
        }
        if self.self_ != prod {
            self.self_ = prod;
            self.chain.set_me(prod);
            // The wait of a name without a record counts from here
            // (consensus_record.rs, `RecordState`).
            self.take_producer_name();
            // If set_producer_id is called before load_producers,
            // active_producers may not be initialized yet.
            if let Some(p0) = self.active_producers[0].clone() {
                // Re-evaluates producer state
                // This may leave the leader running even if it changed names.
                // I believe that this is safe because the fact that it's
                // still the same node guarantees that the hand-off is atomic.
                let p1 = self.active_producers[1].clone();
                self.set_producers((p0, p1))?;
                self.on_producer_change();
                // set_producers may abort the current block,
                // if we are no longer an active producer
                self.switch_fork()?;
            }
        }
        Ok(())
    }

    /// C++ `for_each_key(f)`: the claims this node signs with now, one per
    /// distinct key of the current and the pending producer set.
    pub(crate) fn for_each_key(&self) -> Vec<Claim> {
        let mut keys = Vec::new();
        let claim0 = self.active_producers[0]
            .as_ref()
            .and_then(|p| p.get_claim(self.self_));
        if let Some(claim0) = &claim0 {
            keys.push(claim0.clone());
        }
        if let Some(p1) = &self.active_producers[1] {
            let claim1 = p1.get_claim(self.self_);
            if let Some(claim1) = claim1 {
                if claim0.as_ref() != Some(&claim1) {
                    keys.push(claim1);
                }
            }
        }
        keys
    }

    /// C++ `for_each_key(state, f)`: the same for the producers of a block.
    pub(crate) fn for_each_key_of(&self, state: &BlockHeaderState) -> Vec<Claim> {
        let mut keys = Vec::new();
        let claim0 = state.producers.get_claim(self.self_);
        if let Some(claim0) = &claim0 {
            keys.push(claim0.clone());
        }
        if let Some(next) = &state.next_producers {
            if let Some(claim1) = next.get_claim(self.self_) {
                if claim0.as_ref() != Some(&claim1) {
                    keys.push(claim1);
                }
            }
        }
        keys
    }

    // ---- message_serializer.hpp, shortest_path_routing.hpp: what a producer sends ----

    /// C++ `sign_message`: the message with this node's signature over
    /// `[type] ‖ pssz(message)`, by the key of the message's `signer`.
    pub(crate) fn sign_message<T: NeedsSignature>(
        &self,
        msg: &T,
    ) -> Result<SignedMessage<T>, psinode_native::Error> {
        if self.embedded_follower {
            return Err(psinode_native::Error::msg(EMBEDDED_FOLLOWER));
        }
        let raw = psinode_net::signature_preimage(msg);
        let signature = self.chain.sign(&raw, msg.signer())?;
        Ok(SignedMessage::new(msg, signature))
    }

    /// C++ `multicast_producers(msg)`: one envelope per known producer route.
    pub(crate) fn multicast_producers(&mut self, msg: &Message) {
        let producers: Vec<AccountNumber> = self.routing.selected_routes.keys().copied().collect();
        for producer in producers {
            self.sendto(producer, msg);
        }
    }

    /// A service's message for the producers: one envelope toward every
    /// producer of the head's schedule (and of the one that is coming)
    /// but this node. A producer there is no route to does not get it:
    /// that is counted, said at debug level, and a warning only when the
    /// producer has had no route for a while ([`Unrouted::note`]).
    pub(crate) fn multicast_producer_message(&mut self, msg: &Message) {
        let mut unrouted = Vec::new();
        let mut routed = Vec::new();
        for producer in self.chain.producers_at_head() {
            if producer == self.self_ {
                continue;
            }
            if self.sendto(producer, msg) {
                self.stats.producer_messages_sent += 1;
                routed.push(producer);
            } else {
                self.stats.producer_messages_unrouted += 1;
                unrouted.push(producer);
            }
        }
        let now = crate::clock::now();
        let peers = self.peers.len();
        let names = |producers: &[AccountNumber]| {
            producers
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self
            .production
            .unrouted
            .note(&routed, &unrouted, peers, now)
        {
            Some((overdue, messages)) => log::warn!(target: "consensus",
                "A service's message for the producers did not go to {} of them: this node has had no route to {} for {} s or longer ({} such messages since this was last said)",
                overdue.len(), names(&overdue), UNROUTED_WARN_AFTER.as_secs(), messages),
            None if !unrouted.is_empty() => log::debug!(target: "consensus",
                "A service's message for the producers did not go to {} of them: this node has no route to {}",
                unrouted.len(), names(&unrouted)),
            None => {}
        }
    }

    /// C++ `multicast_producers(id, msg)`: the same, each held until the
    /// next hop has the block.
    pub(crate) fn multicast_producers_after_block(
        &mut self,
        id: &Checksum256,
        msg: &Message,
    ) -> ForkResult<()> {
        let routes: Vec<(AccountNumber, PeerId)> = self
            .routing
            .selected_routes
            .iter()
            .map(|(producer, selected)| (*producer, selected.peer))
            .collect();
        let data = msg.encode();
        for (producer, peer) in routes {
            let envelope = Message::RoutingEnvelope(RoutingEnvelope {
                destination: producer,
                data: data.clone(),
            });
            self.send_after_block(peer, id, &envelope)?;
        }
        Ok(())
    }

    /// C++ `sendto(producer, id, msg)`. (Nothing in the C++ calls it either.)
    #[allow(dead_code)]
    pub(crate) fn sendto_after_block(
        &mut self,
        producer: AccountNumber,
        id: &Checksum256,
        msg: &Message,
    ) -> ForkResult<()> {
        match self.routing.selected_routes.get(&producer).map(|s| s.peer) {
            Some(peer) => {
                let envelope = Message::RoutingEnvelope(RoutingEnvelope {
                    destination: producer,
                    data: msg.encode(),
                });
                self.send_after_block(peer, id, &envelope)
            }
            None => {
                log::debug!(target: "p2p", "Message discarded for lack of a route to {producer}");
                Ok(())
            }
        }
    }

    // ---- blocknet.hpp: production ----

    /// C++ `start_leader`.
    /// \pre state == leader
    /// \pre no pending block
    /// \post pending block, or the block timer is set for when one can
    /// be started (the head is dated at or after this node's clock, or the
    /// start failed)
    pub(crate) fn start_leader(&mut self) -> ForkResult<()> {
        debug_assert!(self.state == ProducerState::Leader);
        let interval = self.production.block_interval.as_micros() as i64;
        // The next block production time is the later of:
        // - The last block interval boundary before the current time
        // - The head block time + the block interval
        let head_time = psinode_native::block_context::block_micros(self.chain.get_head().time);
        let now = micros_since_epoch(crate::clock::system_now());
        // A producer never dates its own block ahead of its own clock
        // (gofractally/psibase#2591). A head whose time this node's clock
        // has not passed (a producer whose clock is ahead made it; within
        // `blocknet::FUTURE_BLOCK_BOUND`, or it would not be the head)
        // leaves no time for a block yet: none is started, and the block
        // timer comes back here when the time after the head's has come.
        // This is a wait, not a failure to start.
        if head_time + interval > floor2(now, interval) {
            self.production.block_timer =
                Some(UNIX_EPOCH + Duration::from_micros((head_time + interval).max(0) as u64));
            if !self.production.waits_for_head_time {
                self.production.waits_for_head_time = true;
                log::debug!(target: "consensus",
                    "The block after the head (block {}) would be dated ahead of this node's clock: it is started when its time has come, in {} ms",
                    self.chain.get_head().blockNum, (head_time + interval - now) / 1000);
            }
            return Ok(());
        }
        self.production.waits_for_head_time = false;
        let block_start = (head_time + interval).max(floor2(now, interval));
        self.production.block_timer =
            Some(UNIX_EPOCH + Duration::from_micros((block_start + interval).max(0) as u64));
        let commit_index = self.chain.commit_index();
        if let Err(e) = self.chain.start_block(
            block_time_at(block_start),
            self.self_,
            self.current_term,
            commit_index,
        ) {
            // (C++: the exception leaves the handler that called
            // start_leader. Here the block timer stays armed and
            // `on_block_timer` tries again; see NOTES.md, "Production".)
            //
            // Whatever the error but one: no block, the node stays up,
            // and the next block time tries again (state-deltas.md,
            // section 1, rule 6). Logged at the first failure and then
            // at lengthening intervals, and in the status.
            self.chain.abort_block();
            // The one: the store failed, and not for lack of room. The
            // fork database has noted what it failed under and the run
            // loop stops the node at the end of this turn (`run.rs`,
            // `Exit::StoreFailed`): a bad disk is not tried again.
            if self.chain.store_failed().is_some() {
                log::error!(target: "consensus", "Failed to start a block: {e}. The store failed: the node stops");
                return Ok(());
            }
            let now = crate::clock::now();
            if StartFailure::note(
                &mut self.production.start_failure,
                e.to_string(),
                now,
                crate::clock::system_now(),
            ) {
                let failure = self.production.start_failure.as_ref().expect("noted");
                if failure.attempts == 1 {
                    log::error!(target: "consensus", "Failed to start a block: {e}. No block is made; the node tries again at each block time");
                } else {
                    log::error!(target: "consensus",
                        "Failed to start a block: {e} ({} attempts failed in {} s; the node tries again at each block time)",
                        failure.attempts, failure.lasted(now).as_secs());
                }
            }
            return Ok(());
        }
        if let Some(failure) = self.production.start_failure.take() {
            log::info!(target: "consensus",
                "A block starts again (block {}), after {} attempts failed in {} s. The last error was: {}",
                self.chain.get_head().blockNum + 1, failure.attempts, failure.lasted(crate::clock::now()).as_secs(), failure.error);
        }
        // A new block: what was deferred in the last one is offered again.
        self.retry_deferred_transactions();
        self.schedule_process_transactions();
        Ok(())
    }

    /// The callback of C++ `_block_timer` in `start_leader`: the block's
    /// second is over. (Public for the tests, which have no timer.)
    pub fn on_block_timer(&mut self) -> ForkResult<()> {
        self.production.block_timer = None;
        if self.state != ProducerState::Leader {
            return Ok(());
        }
        // A block is a signed consensus message like the others (in BFT a
        // second block of a view at one height is what a prepare must
        // never be given for). Nothing is produced by a producer that may
        // not sign.
        //
        // The gap that remains. This save, before finish_block, records
        // the state from before the block: usually there is nothing new in
        // it and it writes nothing. So a store that has begun to fail is
        // first discovered by the save after block B exists (below, and in
        // do_prepare): B goes out (consensus_on_fork_switch) without this
        // producer's prepare, and then the leader stands down. The record
        // does not say that B was produced. A second BLOCK of this view at
        // B's height (not a second prepare: none was signed for B) then
        // takes all of: that failed store, which only a sync that fails
        // (database-sync flush or full) or a record that no longer fits
        // its file can cause once the file exists; a restart with a
        // database that has lost B; and the view still being this
        // producer's. Recording "about to produce at this height" before
        // finish_block would close it, at the price of one more update of
        // the record for every block.
        if !self.save_consensus_record() {
            return self.stand_down();
        }
        if !self.chain.is_producing() {
            // The last start_leader failed, or waited for the time after
            // the head's.
            return self.start_leader();
        }
        match self.chain.finish_block() {
            Some(b) => {
                self.production.blocks_produced += 1;
                let data = self.make_block_data(&b)?;
                self.chain.set_produced_block_data(b.block_id(), data)?;
                // Calling start_leader first allows the other functions
                // to rely on the invariant that there is an active block
                // iff state == leader.
                self.start_leader()?;
                let mut updated_producers = false;
                // If a new consensus was set while building this block,
                // our current producers might be out-dated
                if b.info.header.newConsensus.is_some() {
                    self.set_producers((b.producers.clone(), b.next_producers.clone()))?;
                    updated_producers = true;
                }
                // on_produce_block and on_fork_switch should both run
                // before set_producers, because they should see the
                // producers of this of this block.
                self.on_produce_block(&b)?;
                self.consensus_on_fork_switch(&b.info.header)?;
                // Set tentative producers for the next block
                if b.ends_joint_consensus() {
                    let next = b.next_producers.clone().expect("ends joint consensus");
                    self.set_producers((next, None))?;
                    updated_producers = true;
                }
                if updated_producers {
                    self.on_producer_change();
                }
                // do_gc needs to run after on_fork_switch, because
                // on_fork_switch is responsible for cleaning up any
                // pointers that will become dangling.
                self.do_gc()?;
                // (What the block made this producer promise, its own
                // prepare in BFT, could not be recorded: no further block.)
                if !self.save_consensus_record() {
                    self.stand_down()?;
                }
            }
            None => self.start_leader()?,
        }
        Ok(())
    }

    /// C++ `stop_leader`.
    /// \post no pending block
    pub(crate) fn stop_leader(&mut self, log_message: &str) {
        if self.state == ProducerState::Leader {
            self.production.block_timer = None;
            self.production.waits_for_head_time = false;
            log::info!(target: "consensus", "{log_message}");
            self.chain.abort_block();
        }
    }

    /// Called where this node stops producing (not where it only abandons
    /// a block and opens the next one). What was deferred is forgotten: see
    /// the C++ (`blocknet.hpp:819-836`).
    ///
    /// And a failure to start a block is no longer this node's to report:
    /// `start_failure` says that this node is the leader and cannot start
    /// a block. Should it lead again and fail again, that is a new
    /// failure, counted and logged from its start.
    pub(crate) fn drop_deferred_transactions(&mut self) {
        self.production.start_failure = None;
        self.production.waits_for_head_time = false;
        self.production.deferred_transactions.clear();
        self.production.retry_transactions.clear();
        self.production.deferred_ids.clear();
    }

    /// Offers the deferred transactions again.
    pub(crate) fn retry_deferred_transactions(&mut self) {
        let deferred = std::mem::take(&mut self.production.deferred_transactions);
        self.production.retry_transactions.extend(deferred);
        if !self.production.retry_transactions.is_empty() {
            self.schedule_process_transactions();
        }
    }

    /// Why the boot in `bc` is refused for its producers' keys, if it is:
    /// see `push_boot`. It is asked of a node whose vault an admin
    /// unlocked. A test node (`--insecure-test-mode`) boots any chain. (A
    /// node whose vault is not unlocked has no producer's name and boots
    /// nothing; a test's node that never made a vault is not asked.)
    fn keyless_boot(&self, bc: &psinode_native::block_context::BlockContext) -> Option<String> {
        let vault = self.chain.system_context().vault.borrow().clone()?;
        let view = vault.lock().unwrap_or_else(|e| e.into_inner()).view();
        if view.development || view.state != "unlocked" {
            return None;
        }
        let status = match bc
            .db
            .kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &psibase::status_key())
        {
            Ok(Some(status)) => status,
            Ok(None) => return Some("the boot sets no chain status".to_string()),
            Err(e) => return Some(e.to_string()),
        };
        let consensus = match &status.consensus.next {
            Some(next) => &next.consensus,
            None => &status.consensus.current,
        };
        let producers = match &consensus.data {
            psibase::ConsensusData::CftConsensus(c) => &c.producers,
            psibase::ConsensusData::BftConsensus(c) => &c.producers,
        };
        if producers.is_empty() {
            return Some(
                "the boot names no producer: only a test node (--insecure-test-mode) boots such a chain"
                    .to_string(),
            );
        }
        producers
            .iter()
            .find(|producer| producer.auth == psibase::Claim::default())
            .map(|producer| {
                format!(
                    "the boot gives producer {} no block signing key: only a test node (--insecure-test-mode) boots such a chain",
                    producer.name
                )
            })
    }

    /// C++ `blocknet::push_boot`: the boot transactions become the genesis
    /// block. `Ok`: the trace the HTTP endpoint answers with (its `error`
    /// says why the chain was not booted); `Err`: an exception of the C++
    /// (the endpoint answers 500 with the text).
    pub fn push_boot(
        &mut self,
        transactions: Vec<SignedTransaction>,
    ) -> Result<TransactionTrace, String> {
        let mut trace = empty_trace();
        if self.self_ == AccountNumber::default() {
            trace.error = Some("no producer name set".to_string().into());
            trace.cause = Some(12);
            return Ok(trace);
        }
        if self.chain.get_block_context().is_some() {
            trace.error = Some("chain is already booted".to_string().into());
            trace.cause = Some(12);
            return Ok(trace);
        }
        let interval = self.production.block_interval.as_micros() as i64;
        let block_start = floor2(micros_since_epoch(crate::clock::system_now()), interval);
        let commit_index = self.chain.commit_index();
        self.chain
            .start_block(
                block_time_at(block_start),
                self.self_,
                self.current_term,
                commit_index,
            )
            .map_err(|e| {
                self.chain.abort_block();
                e.to_string()
            })?;
        let bc = self.chain.get_block_context().expect("started").clone();
        if !bc.need_genesis_action.get() {
            self.chain.abort_block();
            trace.error = Some("chain is already booted".to_string().into());
            trace.cause = Some(12);
            return Ok(trace);
        }
        // The state the block starts from, on which every node that
        // executes the block checks the proofs of its transactions
        let proof_bc = psinode_native::block_context::BlockContext::new_read_only(
            self.chain.system_context(),
            self.chain.get_head_revision(),
        )
        .and_then(|proof_bc| {
            proof_bc.start(
                Some(block_time_at(block_start)),
                AccountNumber::default(),
                0,
                0,
            )?;
            Ok(proof_bc)
        })
        .map_err(|e| {
            self.chain.abort_block();
            e.to_string()
        })?;
        for trx in transactions {
            if !trx.proofs.is_empty() {
                // Proofs execute as of the state at the beginning of a block.
                // That state is empty, so there are no proof services installed.
                self.chain.abort_block();
                trace.error = Some(
                    "Transactions in boot block may not have proofs"
                        .to_string()
                        .into(),
                );
                trace.cause = Some(12);
                return Ok(trace);
            }
            // THE CHECK EVERY NODE THAT EXECUTES THE BLOCK MAKES OF EACH OF
            // ITS TRANSACTIONS (doc/consensus/claims-build.md, 4.3), made at
            // this door as at every other, so that the first block is one
            // the nodes take. With no proof it runs no code: a transaction
            // with no claim states the budget 0 (B1), and one with a claim
            // is refused, for it has no proof and names no block that is
            // held. What the check left is the transaction's when it runs.
            let (mut checks, checked) = proof_bc.verify_proofs(
                trx.transaction.bytes(),
                &trx.proofs,
                None,
                None,
                &[],
                psinode_native::block_context::StatedGas::Held,
            );
            let checked = match checked {
                Ok(checked) => checked,
                Err(e) => {
                    self.chain.abort_block();
                    // (the refusal is the last trace of the check)
                    return checks.pop().ok_or_else(|| e.to_string());
                }
            };
            let (t, result) = bc.push_transaction_checked(trx, checked, true, true);
            trace = t;
            if let Err(e) = result {
                self.chain.abort_block();
                // "Don't give a false positive": an error that is not in
                // the trace is an exception of the C++.
                if trace.error.is_none() {
                    return Err(e.to_string());
                }
                return Ok(trace);
            }
        }
        // The producers the boot named each sign with a key, on every node
        // but a test node: a chain whose producers have no key is a test
        // chain.
        if let Some(why) = self.keyless_boot(&bc) {
            self.chain.abort_block();
            trace.error = Some(why.into());
            trace.cause = Some(12);
            return Ok(trace);
        }
        drop(bc);
        match self.chain.finish_block() {
            Some(b) => {
                self.production.blocks_produced += 1;
                let result = (|| -> ForkResult<()> {
                    let data = self.make_block_data(&b)?;
                    self.chain.set_produced_block_data(b.block_id(), data)?;
                    // This process has made the chain: its first block was
                    // produced here, on an empty database, a moment ago.
                    // Nothing was signed on this chain before, by this name
                    // or any other, so the record of the producer starts
                    // now, with no wait. This is the only place that says
                    // so.
                    //
                    // Matching the record to the new chain can fail here,
                    // in one way: the directory holds a record file of
                    // another chain and it cannot be renamed
                    // (resolve_record_chain; a file that names no chain,
                    // or no file, cannot fail). Then nothing is signed
                    // until that is put right, and it is said loudly: the
                    // node has a chain that only it can extend.
                    // booting_chain stays set for that later attempt, so
                    // the node does not then wait on its own new chain as
                    // if it had learned it. (apply_consensus_record clears
                    // it. A file that cannot be opened at all is an error
                    // of the boot.)
                    self.cft.record.booting_chain = true;
                    if let Err(e) = self.load_consensus_record() {
                        self.cft.record.booting_chain = false;
                        return Err(e);
                    }
                    if self.cft.record.store.is_none() {
                        self.cft.record.booting_chain = false;
                    } else if !self.cft.record.applied {
                        log::error!(
                            target: "consensus",
                            "This node has booted the chain, but its consensus record file {} could not be made this chain's (see the error above): {} signs nothing and produces no block until the file can be renamed or is moved away",
                            self.chain.database_directory().join(crate::consensus_record::FILE_NAME).display(),
                            self.self_
                        );
                    }
                    self.set_producers((b.producers.clone(), b.next_producers.clone()))?;
                    self.consensus_on_accept_block(&b)?;
                    self.consensus_on_fork_switch(&b.info.header)?;
                    if let Some(next) = b.next_producers.clone() {
                        self.set_producers((next, None))?;
                    }
                    self.on_producer_change();
                    // do_gc needs to run after on_fork_switch, because
                    // on_fork_switch is responsible for cleaning up any
                    // pointers that will become dangling.
                    self.do_gc()
                })();
                match result {
                    Ok(()) => Ok(trace),
                    Err(ForkError::ConsensusFailure) => {
                        self.production_failure = true;
                        Err("consensus failure".to_string())
                    }
                    Err(ForkError::Other(e)) => Err(e.to_string()),
                }
            }
            None => {
                trace.error = Some("Failed to produce boot block".to_string().into());
                trace.cause = Some(12);
                Ok(trace)
            }
        }
    }

    /// This async loop is active when running as the leader and there is at
    /// least one pending transaction. One pass of C++ `process_transactions`.
    pub fn process_transactions(&mut self) -> ForkResult<()> {
        if self.state != ProducerState::Leader || !self.chain.is_producing() {
            self.production.trx_loop_running = false;
            return Ok(());
        }
        let mut trx = self.production.held_transaction.take();
        if trx.is_none() {
            if let Some(retry) = self.production.retry_transactions.pop_front() {
                self.production.deferred_ids.remove(&transaction_id(&retry));
                trx = Some(retry);
            }
        }
        if trx.is_none() {
            trx = match self.chain.next_transaction() {
                Ok(trx) => trx,
                Err(e) => {
                    // (C++: the exception leaves the posted handler and the
                    // loop is not posted again.)
                    self.production.trx_loop_running = false;
                    return Err(production_error(e));
                }
            };
            if let Some(t) = &trx {
                if self.production.deferred_ids.contains(&transaction_id(t)) {
                    // Already waiting here; see _deferred_ids.
                    return Ok(());
                }
            }
        }
        match trx {
            None => self.production.trx_loop_running = false,
            Some(trx) if !self.chain.fits_in_block(&trx) => {
                // The block is full. start_leader resumes this loop when
                // the next block opens.
                self.production.held_transaction = Some(trx);
                self.production.trx_loop_running = false;
            }
            Some(trx) => {
                self.production.transactions_pushed += 1;
                // When this block is closed: a transaction whose index
                // requests an index thread cannot finish by then (less
                // the reserve) is put off, by this node's own judgement.
                if let Some(end) = self.production.block_timer {
                    let left = end.duration_since(SystemTime::now()).unwrap_or_default();
                    self.chain.set_index_deadline(Instant::now() + left);
                }
                match self.chain.push_transaction(trx) {
                    Ok(Some(deferred)) => {
                        self.production
                            .deferred_ids
                            .insert(transaction_id(&deferred));
                        self.production.deferred_transactions.push(deferred);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        self.production.trx_loop_running = false;
                        return Err(production_error(e));
                    }
                }
            }
        }
        Ok(())
    }

    /// C++ `schedule_process_transactions`.
    pub fn schedule_process_transactions(&mut self) {
        if !self.production.trx_loop_running && self.state == ProducerState::Leader {
            self.production.trx_loop_running = true;
        }
    }

    /// Whether the loop should call [`Node::process_transactions`].
    pub fn transaction_loop_running(&self) -> bool {
        self.production.trx_loop_running
    }

    /// The first part of a clean stop (the owner, 2026-12-07: "we finish
    /// the open block and broadcast it and only exit between blocks"): a
    /// leader whose open block has transactions finishes it now, on the
    /// ordinary path of a block whose time is over, so that it is stored
    /// and queued for the peers. A push is answered "applied" when its
    /// transaction is executed in the open block; without this a clean
    /// stop abandoned that block and the transaction was in none.
    ///
    /// True when a block was finished: the caller sends what is queued
    /// before it closes the links. An open block with no transactions is
    /// left for [`Node::async_shutdown`] to abandon. (The block that the
    /// ordinary path opens after the one it finished is abandoned there
    /// too: nothing is put into it, the transaction loop does not run
    /// again.)
    pub fn finish_open_block_for_stop(&mut self) -> ForkResult<bool> {
        if self.state != ProducerState::Leader {
            return Ok(false);
        }
        let has_transactions = self
            .chain
            .get_block_context()
            .is_some_and(|bc| !bc.current.borrow().transactions.is_empty());
        if !has_transactions {
            return Ok(false);
        }
        let before = self.production.blocks_produced;
        self.on_block_timer()?;
        let finished = self.production.blocks_produced != before;
        if finished {
            log::info!(target: "consensus", "Stopping: the open block was finished (block {})", self.chain.get_head().blockNum);
        }
        Ok(finished)
    }

    /// C++ `async_shutdown`. A clean stop calls
    /// [`Node::finish_open_block_for_stop`] first.
    pub fn async_shutdown(&mut self) {
        // TODO (C++): try to hand off leadership before shutting down.
        // Rust only (catch-up): what a node that stops in the middle of a
        // run leaves undone (`ForkDb::checkpoints_owed`).
        let owed = self.chain.checkpoints_owed();
        if owed != 0 {
            log::warn!(target: "chain", "Stopping with the commits of {owed} block(s) that have a scheduled snapshot not made: their state checksums are not computed or compared by this node");
        }
        self.stop_leader("Stopping block production");
        self.drop_deferred_transactions();
        self.state = ProducerState::Shutdown;
        self.cft.election_timer.cancel();
        self.bft_cancel_timers();
    }

    /// The commit callback of C++ `load_producers`: every state signature
    /// this node made since the last call goes to every neighbour, after the
    /// block.
    pub(crate) fn publish_state_signatures(&mut self) -> ForkResult<()> {
        let made = std::mem::take(&mut self.chain.state_signatures_made);
        for (block_id, state, signature) in made {
            self.production.state_signatures_made += 1;
            self.multicast_after_block(
                &block_id,
                &Message::StateChecksum(StateChecksumMessage {
                    blockId: block_id,
                    state,
                    signature,
                }),
            )?;
        }
        Ok(())
    }

    /// C++ `ProducerMulticastSocket::send`, the part that was posted to the
    /// chain thread.
    fn send_producer_messages(&mut self) {
        loop {
            let Some(data) = self.production.producer_outbox.borrow_mut().pop_front() else {
                break;
            };
            // Not held back while this producer may not sign
            // (`may_sign_now`): what goes out here is a service's data for
            // the other producers (a transaction that is forwarded to
            // them), signed so that they know which producer's node sent
            // it. It is no statement about the chain: nothing a producer
            // signed before can contradict it, no threshold counts it, and
            // the record holds nothing about it. Holding it back would
            // only lose the transactions this node was given during the
            // wait.
            if !matches!(
                self.state,
                ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
            ) {
                #[cfg(feature = "embedding")]
                if let Some(forward) = &self.production.forward_when_not_producing {
                    (forward.0)(data);
                }
                continue;
            }
            for key in self.for_each_key() {
                let msg = WasmProducerMessage {
                    data: data.clone(),
                    producer: self.self_,
                    signer: key,
                };
                match self.sign_message(&msg) {
                    Ok(signed) => self.multicast_producer_message(&Message::WasmProducer(signed)),
                    Err(e) => {
                        log::warn!(target: "consensus", "Failed to send to the producers: {e}")
                    }
                }
            }
        }
    }

    /// C++ `blocknet::recv(WasmProducerMessage)` and `ForkDb::recvMessage`:
    /// the data goes to `x-http::recv` on the producer socket.
    ///
    /// `usage`: who the message is charged to (the owner of the connection
    /// it arrived on); `None` if nobody is. The wall clock of handling it
    /// is charged, and the runs it posts are that record's.
    pub(crate) fn recv_wasm_producer(
        &mut self,
        msg: &WasmProducerMessage,
        usage: Option<psinode_native::usage_meter::UsageHandle>,
    ) {
        let system = self.chain.system_context().clone();
        if system.sockets().is_none() {
            return;
        }
        let action = psibase::Action {
            sender: AccountNumber::default(),
            service: psibase::services::x_http::SERVICE,
            method: psibase::MethodNumber::default(),
            rawData: psio::to_pssz(&(
                psibase::SocketRow::PRODUCER_MULTICAST,
                msg.data.clone(),
                0u32,
            )),
        };
        // TODO (C++): This can run concurrently
        let usage_start = std::time::Instant::now();
        let mut trace = None;
        let result = (|| -> psinode_native::Result<()> {
            let bc = psinode_native::block_context::BlockContext::new(
                &system,
                system.shared_database.get_head(),
                system.shared_database.create_writer(),
                true,
            )?;
            *bc.usage.borrow_mut() = usage.clone();
            let (made, result) = psinode_native::run_queue::exec_async_export(
                &bc,
                psizam::engine::EntryPoint::Recv,
                action,
            );
            trace = Some(made);
            result
        })();
        if let Some(usage) = &usage {
            usage.add_time(
                psinode_native::usage::UsageField::RequestNs,
                usage_start.elapsed(),
            );
        }
        // The record carries the trace, if anything will read the record
        // (C++ `BOOST_LOG_SCOPED_LOGGER_TAG(bc.trxLogger, "Trace", ...)`).
        let severity = match result.is_ok() {
            true => psinode_config::log::Level::Debug,
            false => psinode_config::log::Level::Warning,
        };
        let _trace = trace
            .filter(|_| crate::logging::wants("transaction", severity))
            .map(|trace| {
                psinode_config::log::scope::scoped(
                    "Trace",
                    psinode_config::log::Value::Trace(std::sync::Arc::new(trace)),
                )
            });
        match result {
            Ok(()) => log::debug!(target: "transaction", "x-http::recv succeeded"),
            Err(e) => log::warn!(target: "transaction", "x-http::recv failed: {e}"),
        }
    }

    // ---- the loop's side ----

    /// What the loop does after every event (C++: handlers posted to the
    /// chain thread by callbacks that may run anywhere).
    pub fn flush_production(&mut self) -> ForkResult<()> {
        if self.production.transactions_available.replace(false) {
            log::debug!(target: "consensus", "transactions available");
            self.schedule_process_transactions();
        }
        if self.production.key_update.replace(false) {
            self.on_key_update()?;
        }
        self.send_producer_messages();
        self.publish_state_signatures()
    }

    /// When the node wants [`Node::on_deadline`] called.
    pub fn next_deadline(&self) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut take = |at: Option<Instant>| {
            if let Some(at) = at {
                next = Some(next.map_or(at, |n: Instant| n.min(at)));
            }
        };
        take(self.production.block_timer.map(|at| {
            let wait = at
                .duration_since(crate::clock::system_now())
                .unwrap_or(Duration::ZERO);
            crate::clock::now() + wait
        }));
        take(self.cft.election_timer.deadline());
        take(self.bft_next_deadline());
        take(self.record_next_deadline());
        // Catch-up (`blocknet::recv_block`): blocks of the past that wait
        // for more of them, or for the rest of their run.
        take(self.catch_up_deadline());
        // A block dated ahead of this node's clock waits for its time
        // (`blocknet::FUTURE_BLOCK_BOUND`).
        take(self.held_deadline());
        // A block this node could not execute for a cause of its own is
        // tried again (`ForkDb::untaken`).
        take(self.chain.untaken_retry_at());
        // A peer this node is receiving a snapshot from has sent nothing
        // for too long (`snapshot::RECEIVE_IDLE`).
        take(self.receive_idle_deadline());
        next
    }

    /// Runs every timer that is due.
    pub fn on_deadline(&mut self) -> ForkResult<()> {
        self.receive_idle_on_deadline();
        if self
            .chain
            .untaken_retry_at()
            .is_some_and(|at| at <= crate::clock::now())
        {
            // (Whatever the call did, the time that has passed is not
            // asked for again: the next attempt is a wait away.)
            // (with blocks whose signatures are not settled: those first,
            // and what their headers ask for)
            let result = if self.catch_up_unsettled.is_empty() {
                self.switch_fork()
            } else {
                self.execute_what_waits()
            };
            self.chain.untaken_retry_done();
            result?;
        }
        if self
            .catch_up_deadline()
            .is_some_and(|at| at <= crate::clock::now())
        {
            self.execute_what_waits()?;
        }
        // (each only if its time has come)
        self.take_held()?;
        if self
            .production
            .block_timer
            .is_some_and(|at| at <= crate::clock::system_now())
        {
            self.on_block_timer()?;
        }
        if self.cft.election_timer.take_expired(crate::clock::now()) {
            self.on_election_timer()?;
        }
        self.record_on_deadline()?;
        self.bft_on_deadline()
    }

    /// A consensus failure that happened where no `ForkResult` reaches the
    /// loop (inside an HTTP job).
    pub fn take_production_failure(&mut self) -> bool {
        std::mem::take(&mut self.production_failure)
    }
}

/// The error of a production path that has no peer to blame.
pub(crate) fn production_error(e: impl std::fmt::Display) -> ForkError {
    other(e.to_string())
}

// ---------------------------------------------------------------------------
// The native endpoints of a producer (`main.cpp:2101-2123`, `:2145-2254`)
// ---------------------------------------------------------------------------

/// What the loop's side of the HTTP server needs from the node that
/// produces: the database's `nextTransaction` callback of the thread that
/// executes blocks, and what the native endpoints of the HTTP thread are
/// made of. `run.rs` makes it before the HTTP server is prepared; the node
/// is given the same flags.
#[derive(Clone)]
pub struct HttpHooks {
    pub prover: Arc<psinode_prover::CompoundProver>,
    /// Set when the keys changed (C++ `node.on_key_update()`).
    pub key_update: Rc<Cell<bool>>,
    /// Set when a service writes the `nextTransaction` notification row
    /// (C++ `chain().onChangeNextTransaction(...)`, which posts
    /// `schedule_process_transactions`).
    pub transactions_available: Rc<Cell<bool>>,
    /// `<database>/config`: rewritten when a key is added.
    pub config_path: std::path::PathBuf,
    /// The node is an embedded follower (`run::Embedding`): it takes no key
    /// and boots no chain, so neither endpoint is installed. False in
    /// `psinode`.
    pub follower_only: bool,
}

/// [`HttpHooks`] as the HTTP thread has it: what its native endpoints
/// (`push_boot`, the keys) need. The chain itself is the loop's:
/// `push_boot` is an event for it ([`crate::http::HubEvent::PushBoot`]) and
/// the endpoint waits for the answer.
pub struct HubHooks {
    pub prover: Arc<psinode_prover::CompoundProver>,
    pub config_path: std::path::PathBuf,
    pub follower_only: bool,
    pub events: tokio::sync::mpsc::UnboundedSender<crate::http::HubEvent>,
    /// The node's vault: where a key that is made is kept.
    pub vault: Option<Arc<std::sync::Mutex<psinode_vault::NodeVault>>>,
}

/// What an embedded follower says to whatever would make a producer of it.
pub const EMBEDDED_FOLLOWER: &str =
    "this node only follows its chain (for a program that links it, or without the proofs sections of its blocks): it takes no producer's name, key or state";

impl crate::node::Node {
    /// Whether this node is an embedded follower that has come to be in a
    /// producer's state all the same: nothing leads there (it has no name,
    /// no key and no way to get either), so this is a fault, and the run
    /// loop stops the node on it.
    /// Makes a follower of this node, for good: it never takes a
    /// producer's name, a key or a producer's state, and signs nothing.
    /// For `run::run_embedded`, for a node that takes blocks without
    /// their proofs sections (`Node::without_proofs`), and the tests of
    /// what such a node refuses.
    pub fn follow_only(&mut self) {
        self.embedded_follower = true;
    }

    pub fn embedded_follower_became_producer(&self) -> bool {
        self.embedded_follower
            && matches!(
                self.state,
                ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
            )
    }
}

/// Whether the node can make and hold a key of the type `service` names
/// (`POST /native/admin/keys`; the word names a key's TYPE, as a key at
/// rest does, and no code): a type of a 256-bit curve. P-384
/// is an account key type, but the node's prover does not sign with it yet,
/// so a producer's key stays secp256k1 or P-256 and is refused here by
/// name, before a key that could sign nothing is made
/// (gofractally/psibase#2554).
fn new_key_service_supported(service: psibase::AccountNumber) -> Result<(), String> {
    match psibase::verified_key_type(service) {
        Some(psibase::KeyType::Secp256k1 | psibase::KeyType::Secp256r1) => Ok(()),
        Some(psibase::KeyType::Secp384r1) => Err(format!(
            "The node does not sign with P-384 keys yet: {service} cannot verify for a producer's key"
        )),
        None => Err(format!("Not implemented for native signing: {service}")),
    }
}

/// C++ `NewKeyRequest`.
#[derive(Debug, Clone, Default, psio::JsonText)]
#[allow(non_snake_case)]
struct NewKeyRequest {
    service: AccountNumber,
    rawData: Option<Vec<u8>>,
    // The PKCS #11 token that holds the key; absent or empty: a key file
    device: Option<String>,
}

/// The body of `POST /native/admin/keys/prove`.
#[derive(Debug, Clone, Default, psio::JsonText)]
struct ProveKeyRequest {
    account: AccountNumber,
    claim: Claim,
}

/// The member `name` of `object`, which `is` says is of its type.
fn member_of<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    name: &str,
    kind: &str,
    is: impl Fn(&serde_json::Value) -> bool,
) -> Result<&'a serde_json::Value, (u16, String)> {
    match object.get(name) {
        None => Err((400, format!("missing required member \"{name}\""))),
        Some(value) if !is(value) => Err((400, format!("member \"{name}\" is not {kind}"))),
        Some(value) => Ok(value),
    }
}

/// The answer to `POST /native/admin/keys/prove`: the reply, or the
/// status and the text. 400 for a body that is not the request (the text
/// names the member that is missing or is not of its type; a member the
/// request does not have is passed over); 404 for a request whose key
/// this node does not hold.
pub fn prove_key_answer(
    prover: &dyn psinode_prover::Prover,
    body: &[u8],
) -> Result<Vec<u8>, (u16, String)> {
    let bad = |e: String| (400u16, e);
    let text = std::str::from_utf8(body).map_err(|e| bad(format!("the body is not JSON: {e}")))?;
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| bad(format!("the body is not JSON: {e}")))?;
    let Some(request) = value.as_object() else {
        return Err(bad("the body is not a JSON object".to_string()));
    };
    let account = member_of(request, "account", "a string", |v| v.is_string())?;
    let name = account.as_str().expect("checked");
    if name.is_empty() || AccountNumber::from_exact(name).is_err() {
        return Err(bad("member \"account\" is not an account name".to_string()));
    }
    let claim = member_of(request, "claim", "an object", |v| v.is_object())?;
    let claim = claim.as_object().expect("checked");
    member_of(claim, "verifier", "a string", |v| v.is_string())?;
    member_of(claim, "rawData", "a string", |v| v.is_string())?;
    // (Of the members the request has: one it does not have is passed
    // over whatever it holds.)
    let asked = serde_json::json!({ "account": account, "claim": claim }).to_string();
    let asked: ProveKeyRequest = psio::from_ijson(&asked).map_err(|e| bad(e.to_string()))?;
    match prove_candidate_key(prover, asked.account, &asked.claim) {
        Ok(Some((digest, proof))) => Ok(psio::to_ijson(&ProveKeyReply {
            account: asked.account,
            claim: asked.claim,
            digest,
            proof,
        })
        .into_bytes()),
        Ok(None) => Err((404, NO_KEY_FOR_CLAIM.to_string())),
        Err(e) => Err((500, e)),
    }
}

/// Its reply.
#[derive(Debug, Clone, Default, psio::JsonText)]
struct ProveKeyReply {
    account: AccountNumber,
    claim: Claim,
    digest: psibase::Checksum256,
    proof: Vec<u8>,
}

/// What a node answers that is asked to prove a key it does not hold.
pub const NO_KEY_FOR_CLAIM: &str = "this node holds no key for that claim";

/// The proof that `prover` holds the key of `claim`, for `account` (a
/// candidate that registers the key): the signature, by that key, of
/// `psibase::candidate_key_digest(account, claim)`, made as the node
/// signs anything for the claim's code, so that the code takes the
/// digest, the claim and the proof. THE CLAIM IS THE CHAIN'S: whoever
/// asks formed it with the hash of the checker's code read on the chain,
/// and the node signs for its key under whatever code that is; a claim
/// that names no code has no proof. The digest is made here
/// from the account and the claim; nothing the caller hashed is signed.
/// `None`: the prover does not hold the key (a prover that does not
/// gives no proof).
pub fn prove_candidate_key(
    prover: &dyn psinode_prover::Prover,
    account: AccountNumber,
    claim: &Claim,
) -> Result<Option<(psibase::Checksum256, Vec<u8>)>, String> {
    if claim.verifier == psibase::Checksum256::default() {
        return Ok(None);
    }
    // (a prover signs the SHA-256 of what it is given)
    let preimage = psibase::candidate_key_preimage(account, claim);
    let proof = prover.prove(&preimage, claim).map_err(|e| e.to_string())?;
    if proof.is_empty() {
        return Ok(None);
    }
    Ok(Some((psibase::sha256(&preimage), proof)))
}

/// Gives the HTTP server the endpoints of a node that holds keys and
/// produces: `push_boot`, `GET` and `POST /native/admin/keys`, and
/// `POST /native/admin/keys/prove`. (The PKCS #11
/// endpoints stay those of a node without a module.)
///
/// WHAT `/native/admin/keys` ANSWERS IS KEYS AND NO CLAIMS
/// (doc/consensus/claims-build.md, 5.5): each is `{service, rawData}`
/// with the name of the key's type and the public half
/// (`psinode_prover::HeldKey`). The call keeps its bytes. Nothing may hand
/// an answer on as a claim: a claim names code by its hash, which is read
/// on the chain the claim is for.
pub fn install_native_endpoints(
    http: &mut psinode_http::handle_request::HttpConfig,
    hooks: &HubHooks,
) {
    if hooks.follower_only {
        // An embedded follower: reading the (empty) key list is all there is.
        let prover = hooks.prover.clone();
        http.get_keys = Some(Box::new(move |_| {
            use psinode_prover::Prover;
            let mut keys = Vec::new();
            prover.get_keys(&mut keys);
            psio::to_ijson(&keys).into_bytes()
        }));
        // Not there at all (the server answers 404): no key is added to
        // this node and it boots no chain.
        http.push_boot = None;
        http.new_key = None;
        return;
    }
    // main.cpp:2101-2123
    let events = hooks.events.clone();
    http.push_boot = Some(Box::new(move |_, packed| {
        let transactions = psio::from_pssz::<Vec<SignedTransaction>>(&packed)
            .map_err(|e| format!("exception: {e}"))?;
        // The chain boots on the thread that executes blocks; this thread
        // waits for it (nothing else boots a chain, and the request has to
        // be answered with the trace).
        let (reply, answer) = std::sync::mpsc::channel();
        let unavailable = || Err("the node is not available".to_string());
        if events
            .send(crate::http::HubEvent::PushBoot {
                transactions,
                reply,
            })
            .is_err()
        {
            return unavailable();
        }
        answer.recv().unwrap_or_else(|_| unavailable())
    }));
    // main.cpp:2145-2155
    let prover = hooks.prover.clone();
    http.get_keys = Some(Box::new(move |_| {
        use psinode_prover::Prover;
        let mut keys = Vec::new();
        prover.get_keys(&mut keys);
        psio::to_ijson(&keys).into_bytes()
    }));
    // `POST /native/admin/keys/prove` (the C++ node's twin has it too).
    let prover = hooks.prover.clone();
    http.prove_key = Some(Box::new(move |_, json| prove_key_answer(&*prover, &json)));
    // main.cpp:2157-2254
    let hooks2 = HubHooks {
        prover: hooks.prover.clone(),
        config_path: hooks.config_path.clone(),
        follower_only: hooks.follower_only,
        events: hooks.events.clone(),
        vault: hooks.vault.clone(),
    };
    http.new_key = Some(Box::new(move |_, json| {
        use psinode_prover::Prover;
        let text = std::str::from_utf8(&json).map_err(|e| e.to_string())?;
        let key: NewKeyRequest = psio::from_ijson(text).map_err(|e| e.to_string())?;
        new_key_service_supported(key.service)?;
        if key.device.as_ref().is_some_and(|d| !d.is_empty()) {
            // (C++: `getPKCS11Slot(*key.device)`; this node loads no module.)
            return Err("Device locked".to_string());
        }
        // A key the node is asked to make is the vault's block-signing key
        // (`VAULT.md`: the node's keys are in its vault and nowhere else):
        // made at the first ask, the same one after, never in the config
        // file. The answer is the key, as for any key. (While the vault
        // is not unlocked, and for a kind of key it does not make yet,
        // which is every kind but P-256, the key is made as before.)
        if let (None, Some(vault)) = (&key.rawData, &hooks2.vault) {
            let prover = psinode_prover::VaultProver::new(
                vault.clone(),
                psinode_prover::vault::BLOCK_SIGNING,
            );
            let mut made = Vec::new();
            prover.get_keys(&mut made);
            if made.first().is_some_and(|k| k.service == key.service) {
                let _ = hooks2.events.send(crate::http::HubEvent::KeyUpdate);
                return Ok(psio::to_ijson(&made).into_bytes());
            }
        }
        let result = match &key.rawData {
            Some(raw) => psinode_prover::SoftwareProver::from_der(key.service, raw),
            None => psinode_prover::SoftwareProver::generate(key.service),
        }
        .map_err(|e| e.to_string())?;
        let mut made = Vec::new();
        result.get_keys(&mut made);
        // Check for duplicates
        let mut existing = Vec::new();
        hooks2.prover.get_keys(&mut existing);
        let store_config = !made.is_empty() && !existing.contains(&made[0]);
        if store_config {
            hooks2.prover.add(Arc::new(result));
            let existing_file = std::fs::read(&hooks2.config_path).unwrap_or_default();
            let text = psinode_options::config::rewrite_keys(&existing_file, &*hooks2.prover)?;
            std::fs::write(&hooks2.config_path, text).map_err(|e| e.to_string())?;
            let _ = hooks2.events.send(crate::http::HubEvent::KeyUpdate);
        }
        Ok(psio::to_ijson(&made).into_bytes())
    }));
}

#[cfg(test)]
mod unrouted_tests {
    use super::*;

    fn name(text: &str) -> AccountNumber {
        text.parse().unwrap()
    }

    /// A producer with no route is a warning only when it has had none
    /// for the period, with messages for it all the while, and this node
    /// has a peer.
    #[test]
    fn a_producer_without_a_route_is_a_warning_only_after_a_while() {
        let (b, c) = (name("b"), name("c"));
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut unrouted = Unrouted::default();
        // Right after a start: b is not connected yet. Not a warning.
        assert_eq!(unrouted.note(&[c], &[b], 1, at(0)), None);
        assert_eq!(unrouted.note(&[c], &[b], 1, at(5_000)), None);
        assert_eq!(unrouted.note(&[c], &[b], 1, at(9_999)), None);
        // Still none after the period: a warning, with the messages so far.
        assert_eq!(unrouted.note(&[c], &[b], 1, at(10_000)), Some((vec![b], 4)));
        // Not said again at once.
        assert_eq!(unrouted.note(&[c], &[b], 1, at(12_000)), None);
        assert_eq!(unrouted.note(&[c], &[b], 1, at(20_000)), Some((vec![b], 2)));
        // The route is there: the producer starts anew when it is lost again.
        assert_eq!(unrouted.note(&[b, c], &[], 1, at(21_000)), None);
        assert_eq!(unrouted.note(&[c], &[b], 1, at(31_000)), None);
        assert_eq!(unrouted.note(&[c], &[b], 1, at(40_999)), None);
        assert_eq!(unrouted.note(&[c], &[b], 1, at(41_000)), Some((vec![b], 3)));
    }

    #[test]
    fn a_node_without_a_peer_does_not_warn() {
        let (b, c) = (name("b"), name("c"));
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut unrouted = Unrouted::default();
        assert_eq!(unrouted.note(&[], &[b, c], 0, at(0)), None);
        assert_eq!(unrouted.note(&[], &[b, c], 0, at(8_000)), None);
        assert_eq!(unrouted.note(&[], &[b, c], 0, at(16_000)), None);
        // With a peer, and both without a route for that long: a warning.
        assert_eq!(
            unrouted.note(&[], &[b, c], 1, at(17_000)),
            Some((vec![b, c], 4))
        );
    }

    /// Only the producers that have had no route for the period are named,
    /// and a producer nothing was tried for in the period starts anew.
    #[test]
    fn each_producer_has_its_own_time() {
        let (b, c) = (name("b"), name("c"));
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut unrouted = Unrouted::default();
        assert_eq!(unrouted.note(&[c], &[b], 2, at(0)), None);
        assert_eq!(unrouted.note(&[], &[b, c], 2, at(6_000)), None);
        assert_eq!(
            unrouted.note(&[], &[b, c], 2, at(11_000)),
            Some((vec![b], 3))
        );
        // No message for a long time: what is known of b and c is old.
        assert_eq!(unrouted.note(&[], &[b, c], 2, at(60_000)), None);
        assert_eq!(unrouted.note(&[], &[b, c], 2, at(69_000)), None);
        assert_eq!(
            unrouted.note(&[], &[b, c], 2, at(70_000)),
            Some((vec![b, c], 3))
        );
    }
}

#[cfg(test)]
mod new_key_tests {
    use super::new_key_service_supported;

    /// A producer's key is made for a verifier of a 256-bit curve only:
    /// P-384 is refused by name, anything else as before.
    #[test]
    fn the_node_makes_keys_for_256_bit_verifiers_only() {
        for service in [psibase::VERIFY_K1, psibase::VERIFY_R1, psibase::VERIFY_BR1] {
            assert_eq!(new_key_service_supported(service), Ok(()));
        }
        assert_eq!(
            new_key_service_supported(psibase::VERIFY_384),
            Err("The node does not sign with P-384 keys yet: verify-384 cannot verify for a producer's key".to_string())
        );
        assert_eq!(
            new_key_service_supported(psibase::VERIFY_BLS),
            Err("Not implemented for native signing: verify-bls".to_string())
        );
    }
}
