//! C++ `libraries/net/include/psibase/shortest_path_routing.hpp`.
//!
//! Only producers are destinations; every other node is a router. A node
//! that does not produce still keeps the route tables, re-advertises the
//! routes it selects, answers `RequestRoutes`, forwards envelopes and seqno
//! requests, and never advertises itself.
//!
//! The one timer of the C++ class (`seqnoTimer`: a producer raises its own
//! sequence number at most once a second) is [`Node::poll_timers`], which
//! the event loop calls. It only ever runs for a node that has a producer
//! name.

use crate::node::{other, Node};
use psibase::{AccountNumber, Checksum256};
use psinode_native::fork_db::ForkResult;
use psinode_net::{
    Message, PeerId, RequestRoutesMessage, RouteMetric, RouteSeqnoRequest, RouteUpdateMessage,
    RoutingEnvelope, SequenceNumber,
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

pub type RouterId = u64;
pub type ProducerId = AccountNumber;

/// C++ `minSeqnoUpdateInterval`.
pub const MIN_SEQNO_UPDATE_INTERVAL: Duration = Duration::from_secs(1);
/// C++ `seqnoCacheMaxAge`.
pub const SEQNO_CACHE_MAX_AGE: Duration = Duration::from_secs(30);

/// C++ `Feasibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feasibility {
    pub seqno: SequenceNumber,
    pub metric: RouteMetric,
}

impl Feasibility {
    /// C++ `operator<`: a newer seqno, or the same seqno and a smaller
    /// metric.
    pub fn less(&self, rhs: &Feasibility) -> bool {
        rhs.seqno.less(&self.seqno) || (self.seqno == rhs.seqno && self.metric < rhs.metric)
    }
}

/// C++ `RouteKey`, ordered `(producer, router, peer)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteKey {
    pub producer: ProducerId,
    pub router: RouterId,
    pub peer: PeerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedRoute {
    pub router: RouterId,
    pub peer: PeerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteData {
    pub seqno: SequenceNumber,
    pub metric: RouteMetric,
}

struct CachedSeqnoRequest {
    seqno: SequenceNumber,
    time: Instant,
}

pub struct RoutingState {
    /// Chosen at every start (C++: `routerId` is linked to `seqno`, and
    /// neither is kept across restarts).
    pub router_id: RouterId,
    pub seqno: SequenceNumber,
    /// The peers, each with its transmission cost (always 1).
    pub neighbor_table: BTreeMap<PeerId, RouteMetric>,
    pub route_table: BTreeMap<RouteKey, RouteData>,
    pub source_table: BTreeMap<(ProducerId, RouterId), Feasibility>,
    pub selected_routes: BTreeMap<ProducerId, SelectedRoute>,
    recent_seqno_requests: BTreeMap<ProducerId, CachedSeqnoRequest>,
    /// C++ `lastSeqnoUpdate` (`None`: never) and the pending `seqnoTimer`.
    last_seqno_update: Option<Instant>,
    seqno_timer: Option<Instant>,
    /// Messages held until the peer has a block: `(peer, block, frame)`.
    pub deferred_messages: BTreeSet<(PeerId, Checksum256, Vec<u8>)>,
}

impl RoutingState {
    pub fn new() -> RoutingState {
        RoutingState {
            router_id: crate::clock::random_u64(),
            seqno: SequenceNumber { value: 0 },
            neighbor_table: BTreeMap::new(),
            route_table: BTreeMap::new(),
            source_table: BTreeMap::new(),
            selected_routes: BTreeMap::new(),
            recent_seqno_requests: BTreeMap::new(),
            last_seqno_update: None,
            seqno_timer: None,
            deferred_messages: BTreeSet::new(),
        }
    }
}

impl Default for RoutingState {
    fn default() -> Self {
        RoutingState::new()
    }
}

fn first_route_of(producer: ProducerId) -> RouteKey {
    RouteKey {
        producer,
        router: 0,
        peer: PeerId::MIN,
    }
}

impl Node {
    /// `multicast(msg)`: to every neighbour.
    pub(crate) fn multicast(&mut self, msg: &Message) {
        let peers: Vec<PeerId> = self.routing.neighbor_table.keys().copied().collect();
        for peer in peers {
            self.async_send(peer, msg);
        }
    }

    /// `multicast(id, msg)`: to every neighbour, after the block.
    pub(crate) fn multicast_after_block(
        &mut self,
        id: &Checksum256,
        msg: &Message,
    ) -> ForkResult<()> {
        let peers: Vec<PeerId> = self.routing.neighbor_table.keys().copied().collect();
        for peer in peers {
            self.send_after_block(peer, id, msg)?;
        }
        Ok(())
    }

    /// A message about block `blockid` is held until the peer has the
    /// block, and flushed by `on_peer_block`.
    pub(crate) fn send_after_block(
        &mut self,
        peer: PeerId,
        blockid: &Checksum256,
        msg: &Message,
    ) -> ForkResult<()> {
        if self.peer_has_block(peer, blockid)? {
            self.async_send(peer, msg);
        } else {
            self.routing
                .deferred_messages
                .insert((peer, *blockid, msg.encode()));
        }
        Ok(())
    }

    pub(crate) fn on_peer_block(&mut self, peer: PeerId, blockid: &Checksum256) {
        let from = (peer, *blockid, Vec::new());
        let messages: Vec<(PeerId, Checksum256, Vec<u8>)> = self
            .routing
            .deferred_messages
            .range(from..)
            .take_while(|(p, id, _)| *p == peer && id == blockid)
            .cloned()
            .collect();
        for key in messages {
            self.routing.deferred_messages.remove(&key);
            self.async_send_frame(peer, key.2);
        }
    }

    /// C++ `shortest_path_routing::connect`. (`routing_base::connect`, the
    /// `InitMessage`, is the link's.)
    pub(crate) fn routing_connect(&mut self, peer: PeerId) -> ForkResult<()> {
        self.routing
            .neighbor_table
            .entry(peer)
            .or_insert(RouteMetric { value: 1 });
        self.send_routes(peer);
        self.consensus_connect(peer)
    }

    /// C++ `shortest_path_routing::disconnect`.
    pub(crate) fn routing_disconnect(&mut self, peer: PeerId) {
        self.consensus_disconnect(peer);
        self.routing.route_table.retain(|key, _| key.peer != peer);
        self.routing.neighbor_table.remove(&peer);
        let affected: Vec<ProducerId> = self
            .routing
            .selected_routes
            .iter()
            .filter(|(_, selected)| selected.peer == peer)
            .map(|(producer, _)| *producer)
            .collect();
        for producer in affected {
            self.select_route(producer, peer);
        }
        // (The C++ leaves the peer's deferred messages in the set; peer ids
        // are never reused, so they are only memory.)
        self.routing
            .deferred_messages
            .retain(|(p, _, _)| *p != peer);
    }

    pub(crate) fn send_routes(&mut self, peer: PeerId) {
        let selected: Vec<(ProducerId, SelectedRoute)> = self
            .routing
            .selected_routes
            .iter()
            .map(|(producer, route)| (*producer, *route))
            .collect();
        for (producer, next_peer) in selected {
            let key = RouteKey {
                producer,
                router: next_peer.router,
                peer: next_peer.peer,
            };
            if let Some(route) = self.routing.route_table.get(&key).copied() {
                let metric = self.get_metric(&key, &route);
                self.async_send(
                    peer,
                    &Message::RouteUpdate(RouteUpdateMessage {
                        producer,
                        seqno: route.seqno,
                        metric,
                        router: next_peer.router,
                    }),
                );
            }
        }
        let self_ = self.self_;
        if self.is_producer(self_) {
            let update = RouteUpdateMessage {
                producer: self_,
                seqno: self.routing.seqno,
                metric: RouteMetric { value: 0 },
                router: self.routing.router_id,
            };
            self.async_send(peer, &Message::RouteUpdate(update));
        }
    }

    pub fn on_producer_change(&mut self) {
        // purge out-dated routes
        let self_ = self.self_;
        let keep =
            |node: &Node, producer: ProducerId| node.is_producer(producer) && producer != self_;
        let removed: Vec<ProducerId> = self
            .routing
            .selected_routes
            .keys()
            .copied()
            .filter(|producer| !keep(self, *producer))
            .collect();
        for producer in removed {
            log::info!(target: "p2p", "Removed route to {producer}");
            self.routing.selected_routes.remove(&producer);
        }
        let stale: Vec<RouteKey> = self
            .routing
            .route_table
            .keys()
            .copied()
            .filter(|key| !keep(self, key.producer))
            .collect();
        for key in stale {
            self.routing.route_table.remove(&key);
        }
        let stale: Vec<(ProducerId, RouterId)> = self
            .routing
            .source_table
            .keys()
            .copied()
            .filter(|key| !keep(self, key.0))
            .collect();
        for key in stale {
            self.routing.source_table.remove(&key);
        }
        // If we became a producer, we need to establish a new route
        if self.is_producer(self_) {
            let update = RouteUpdateMessage {
                producer: self_,
                seqno: self.routing.seqno,
                metric: RouteMetric { value: 0 },
                router: self.routing.router_id,
            };
            self.multicast(&Message::RouteUpdate(update));
        }
        // Sync our routing table with all peers
        self.multicast(&Message::RequestRoutes(RequestRoutesMessage {}));
    }

    fn is_feasible(&self, key: &RouteKey, route: &RouteData) -> bool {
        if route.metric == RouteMetric::INFINITE {
            return true;
        }
        match self.routing.source_table.get(&(key.producer, key.router)) {
            None => true,
            Some(source) => Feasibility {
                seqno: route.seqno,
                metric: route.metric,
            }
            .less(source),
        }
    }

    fn get_metric(&self, key: &RouteKey, route: &RouteData) -> RouteMetric {
        match self.routing.neighbor_table.get(&key.peer) {
            None => RouteMetric::INFINITE,
            Some(cost) => route.metric.add(cost),
        }
    }

    /// C++ `selectRoute(route, updatedRoute)`.
    fn select_this_route(&mut self, key: RouteKey, route: RouteData, updated_route: PeerId) {
        let wanted = SelectedRoute {
            router: key.router,
            peer: key.peer,
        };
        let updated = match self.routing.selected_routes.get_mut(&key.producer) {
            None => {
                self.routing.selected_routes.insert(key.producer, wanted);
                true
            }
            Some(existing) => {
                if *existing != wanted {
                    *existing = wanted;
                    true
                } else {
                    false
                }
            }
        };
        if updated || key.peer == updated_route {
            let metric = self.get_metric(&key, &route);
            log::info!(target: "p2p", "[peer {}] {} route for {} seqno={} metric={}",
                key.peer, if updated { "New" } else { "Updated" }, key.producer, route.seqno.value, metric.value);
            let feasibility = Feasibility {
                seqno: route.seqno,
                metric,
            };
            let source = self
                .routing
                .source_table
                .entry((key.producer, key.router))
                .or_insert(feasibility);
            if feasibility.less(source) {
                *source = feasibility;
            }
            self.multicast(&Message::RouteUpdate(RouteUpdateMessage {
                producer: key.producer,
                seqno: route.seqno,
                metric,
                router: key.router,
            }));
        }
    }

    /// C++ `selectRoute(producer, updated)`.
    pub(crate) fn select_route(&mut self, producer: ProducerId, updated: PeerId) {
        let mut best_metric = RouteMetric::INFINITE;
        let mut best: Option<(RouteKey, RouteData)> = None;
        for (key, route) in self.routing.route_table.range(first_route_of(producer)..) {
            if key.producer != producer {
                break;
            }
            if self.is_feasible(key, route) {
                let metric = self.get_metric(key, route);
                if metric < best_metric {
                    best_metric = metric;
                    best = Some((*key, *route));
                }
            }
        }
        if let Some((key, route)) = best {
            self.select_this_route(key, route, updated);
        } else if let Some(removed) = self.routing.selected_routes.remove(&producer) {
            log::info!(target: "p2p", "No feasible route to {producer}");
            self.multicast(&Message::RouteUpdate(RouteUpdateMessage {
                producer,
                seqno: SequenceNumber { value: 0 },
                metric: RouteMetric::INFINITE,
                router: removed.router,
            }));
            self.send_seqno_request(producer, removed.router);
        }
    }

    fn send_seqno_request(&mut self, producer: ProducerId, router: RouterId) {
        if let Some(source) = self.routing.source_table.get(&(producer, router)) {
            let request = RouteSeqnoRequest {
                producer,
                seqno: source.seqno.add(1),
                ttl: 64,
            };
            self.multicast(&Message::RouteSeqnoRequest(request));
        }
    }

    pub(crate) fn recv_route_update(
        &mut self,
        peer: PeerId,
        msg: &RouteUpdateMessage,
    ) -> ForkResult<()> {
        if msg.producer == self.self_ {
            return Ok(());
        }
        if !self.is_producer(msg.producer) {
            log::debug!(target: "p2p", "[peer {peer}] Ignoring route because {} is not an active producer", msg.producer);
            return Ok(());
        }
        let key = RouteKey {
            producer: msg.producer,
            router: msg.router,
            peer,
        };
        match self.routing.route_table.get_mut(&key) {
            None => {
                if msg.metric != RouteMetric::INFINITE {
                    self.routing.route_table.insert(
                        key,
                        RouteData {
                            seqno: msg.seqno,
                            metric: msg.metric,
                        },
                    );
                    self.select_route(msg.producer, peer);
                    self.ask_for_a_newer_route(peer, &key);
                }
            }
            Some(route) => {
                // updateRoute
                if route.metric != msg.metric || route.seqno != msg.seqno {
                    route.metric = msg.metric;
                    route.seqno = msg.seqno;
                    self.select_route(key.producer, key.peer);
                    if msg.metric != RouteMetric::INFINITE {
                        self.ask_for_a_newer_route(peer, &key);
                    }
                }
            }
        }
        Ok(())
    }

    /// A route that was just advertised could not be taken (it is not
    /// feasible against what this node remembers of its source) and this
    /// node has no route to the producer at all: the peer that advertised
    /// it is asked for a newer sequence number, which makes the route
    /// feasible when it comes. (`select_route` asks when a route is lost,
    /// of the peers there are at that moment; a route that is offered
    /// later, by a peer that was not there then, is asked for here.)
    fn ask_for_a_newer_route(&mut self, peer: PeerId, key: &RouteKey) {
        if self.routing.selected_routes.contains_key(&key.producer) {
            return;
        }
        if let Some(source) = self.routing.source_table.get(&(key.producer, key.router)) {
            let request = RouteSeqnoRequest {
                producer: key.producer,
                seqno: source.seqno.add(1),
                ttl: 64,
            };
            self.async_send(peer, &Message::RouteSeqnoRequest(request));
        }
    }

    fn make_update(&self, producer: ProducerId) -> RouteUpdateMessage {
        if let Some(selected) = self.routing.selected_routes.get(&producer) {
            let key = RouteKey {
                producer,
                router: selected.router,
                peer: selected.peer,
            };
            if let Some(route) = self.routing.route_table.get(&key) {
                return RouteUpdateMessage {
                    producer,
                    seqno: route.seqno,
                    metric: self.get_metric(&key, route),
                    router: selected.router,
                };
            }
        }
        RouteUpdateMessage {
            producer,
            seqno: SequenceNumber { value: 0 },
            metric: RouteMetric::INFINITE,
            router: 0,
        }
    }

    /// Sends to the next hop toward a producer, if there is a route.
    pub(crate) fn try_send(&mut self, prod: ProducerId, msg: &Message) -> bool {
        match self.routing.selected_routes.get(&prod).copied() {
            Some(selected) => {
                self.async_send(selected.peer, msg);
                true
            }
            None => false,
        }
    }

    /// C++ `sendto(producer, msg)`: one envelope toward a producer. False
    /// if there is no route (the C++ drops the message silently).
    pub fn sendto(&mut self, producer: ProducerId, msg: &Message) -> bool {
        let envelope = Message::RoutingEnvelope(RoutingEnvelope {
            destination: producer,
            data: msg.encode(),
        });
        self.try_send(producer, &envelope)
    }

    pub fn is_reachable(&self, prod: ProducerId) -> bool {
        self.routing.selected_routes.contains_key(&prod)
    }

    pub(crate) fn recv_route_seqno_request(
        &mut self,
        peer: PeerId,
        msg: &RouteSeqnoRequest,
    ) -> ForkResult<()> {
        let response = self.make_update(msg.producer);
        // C++ `response.seqno >= msg.seqno` is `!(response.seqno < msg.seqno)`
        if response.metric != RouteMetric::INFINITE && !response.seqno.less(&msg.seqno) {
            self.async_send(peer, &Message::RouteUpdate(response));
        } else if msg.producer == self.self_ {
            self.increment_seqno();
        } else if msg.ttl >= 2 {
            self.forward_seqno_request(msg.clone());
        }
        Ok(())
    }

    /// C++ `incrementSeqno`: at most once per
    /// [`MIN_SEQNO_UPDATE_INTERVAL`]; otherwise when the interval is over.
    fn increment_seqno(&mut self) {
        let now = crate::clock::now();
        let due = self
            .routing
            .last_seqno_update
            .is_none_or(|last| now.duration_since(last) > MIN_SEQNO_UPDATE_INTERVAL);
        if due {
            self.routing.seqno = self.routing.seqno.add(1);
            let update = RouteUpdateMessage {
                producer: self.self_,
                seqno: self.routing.seqno,
                metric: RouteMetric { value: 0 },
                router: self.routing.router_id,
            };
            self.multicast(&Message::RouteUpdate(update));
            self.routing.last_seqno_update = Some(now);
        } else {
            self.routing.seqno_timer = self
                .routing
                .last_seqno_update
                .map(|last| last + MIN_SEQNO_UPDATE_INTERVAL);
        }
    }

    /// The timers of the node, to be called now and then (the event loop
    /// does, several times a second). When the next one is due is
    /// [`Node::next_timer`].
    pub fn poll_timers(&mut self) {
        if self
            .routing
            .seqno_timer
            .is_some_and(|at| at <= crate::clock::now())
        {
            self.routing.seqno_timer = None;
            self.increment_seqno();
        }
    }

    pub fn next_timer(&self) -> Option<Instant> {
        self.routing.seqno_timer
    }

    fn cache_seqno_request(&mut self, msg: &RouteSeqnoRequest) -> bool {
        let now = crate::clock::now();
        match self.routing.recent_seqno_requests.get_mut(&msg.producer) {
            None => {
                self.routing.recent_seqno_requests.insert(
                    msg.producer,
                    CachedSeqnoRequest {
                        seqno: msg.seqno,
                        time: now,
                    },
                );
                true
            }
            Some(cached) => {
                if now.duration_since(cached.time) <= SEQNO_CACHE_MAX_AGE
                    && cached.seqno == msg.seqno
                {
                    false
                } else {
                    cached.seqno = msg.seqno;
                    cached.time = now;
                    true
                }
            }
        }
    }

    fn forward_seqno_request(&mut self, mut msg: RouteSeqnoRequest) {
        msg.ttl -= 1;
        if !self.cache_seqno_request(&msg) {
            return;
        }
        let producer = msg.producer;
        let message = Message::RouteSeqnoRequest(msg);
        if !self.try_send(producer, &message) {
            let mut best_metric = RouteMetric::INFINITE;
            let mut best_route = None;
            for (key, route) in self.routing.route_table.range(first_route_of(producer)..) {
                if key.producer != producer {
                    break;
                }
                let metric = self.get_metric(key, route);
                if metric < best_metric {
                    best_metric = metric;
                    best_route = Some(key.peer);
                }
            }
            if let Some(peer) = best_route {
                self.async_send(peer, &message);
            }
        }
    }

    /// C++ `recv(peer, RoutingEnvelope&&)`.
    pub(crate) fn recv_routing_envelope(
        &mut self,
        peer: PeerId,
        msg: RoutingEnvelope,
    ) -> ForkResult<()> {
        if msg.destination == self.self_ {
            return self.recv_frame(peer, &msg.data);
        }
        // handle_message: an empty frame and a type with no handler are
        // nothing; a body that does not decode is an error (the peer is
        // disconnected).
        if msg.data.is_empty() {
            return Ok(());
        }
        let Some(inner) =
            psinode_net::decode_native(&msg.data).map_err(|e| other(e.to_string()))?
        else {
            return Ok(());
        };
        // validate_message: `Some(None)`: forward now; `Some(Some(id))`:
        // forward after the block; `None`: do not forward. A signed message
        // whose signature does not verify is not forwarded.
        enum Verdict {
            Drop,
            Now,
            After(Checksum256),
            WrongType,
        }
        let verdict = match &inner {
            Message::Confirm(m) => {
                if self.check_signature_at_head(m).is_ok() {
                    Verdict::Now
                } else {
                    Verdict::Drop
                }
            }
            Message::RequestVoteRequest(m) => {
                if self.check_signature_at_head(m).is_ok() {
                    Verdict::Now
                } else {
                    Verdict::Drop
                }
            }
            Message::RequestVoteResponse(m) => {
                if self.check_signature_at_head(m).is_ok() {
                    Verdict::Now
                } else {
                    Verdict::Drop
                }
            }
            Message::Prepare(m) => {
                let data = m.unpack().map_err(|e| other(e.to_string()))?;
                if self
                    .check_signature(m, (data.block_id, data.producer))
                    .is_ok()
                {
                    Verdict::After(data.block_id)
                } else {
                    Verdict::Drop
                }
            }
            Message::Commit(m) => {
                let data = m.unpack().map_err(|e| other(e.to_string()))?;
                if self
                    .check_signature(m, (data.block_id, data.producer))
                    .is_ok()
                {
                    Verdict::After(data.block_id)
                } else {
                    Verdict::Drop
                }
            }
            Message::StateChecksum(m) => Verdict::After(m.blockId),
            // (what they say is held to the chain by whoever uses it)
            Message::DeltaCommit(_) | Message::DeltaReveal(_) => Verdict::Now,
            Message::Leave(m) => {
                let data = m.unpack().map_err(|e| other(e.to_string()))?;
                if self.check_signature(m, (data.head, data.producer)).is_ok() {
                    Verdict::After(data.head)
                } else {
                    Verdict::Drop
                }
            }
            // A service's message for the producers is forwarded toward
            // its destination as a consensus message is, so that it
            // reaches a producer this node's peer is not connected to.
            // It is held here to what it is held to where it arrives
            // (`check_producer_message`): a relay does not carry what
            // names no producer of the schedule, or a claim that is not
            // that producer's. (The C++ node's twin does the same:
            // `check_claim` and `validate_message` for it in
            // `blocknet.hpp`.)
            Message::WasmProducer(m) => match self.check_producer_message(m) {
                Ok(()) => Verdict::Now,
                Err(e) => {
                    log::debug!(target: "p2p", "[peer {peer}] A service's message for the producers is not carried on: {e}");
                    Verdict::Drop
                }
            },
            // (C++: no `validate_message` for these, so an envelope with a
            // view change or anything else is not forwarded. See NOTES.md,
            // "In the C++".)
            _ => Verdict::WrongType,
        };
        match verdict {
            Verdict::Drop => {
                self.stats.signed_dropped += 1;
            }
            Verdict::WrongType => {
                log::warn!(target: "p2p", "[peer {peer}] Wrong message type");
            }
            Verdict::Now | Verdict::After(_) => {
                self.stats.signed_verified += u64::from(inner.is_signed());
                match self.routing.selected_routes.get(&msg.destination).copied() {
                    // An envelope has no hop limit: what bounds its way
                    // is that the selected routes have no loop (the
                    // feasibility condition of the routing). A service's
                    // message comes once for every transaction, so for
                    // it one more thing is held: it never goes back to
                    // the peer it came from.
                    Some(selected)
                        if selected.peer == peer && matches!(inner, Message::WasmProducer(_)) =>
                    {
                        self.stats.producer_messages_not_returned += 1;
                        log::debug!(target: "p2p", "[peer {peer}] A producer message for {} is not sent back where it came from", msg.destination);
                    }
                    Some(selected) => {
                        self.stats.envelopes_forwarded += 1;
                        let envelope = Message::RoutingEnvelope(msg);
                        match verdict {
                            Verdict::After(id) => {
                                self.send_after_block(selected.peer, &id, &envelope)?
                            }
                            _ => self.async_send(selected.peer, &envelope),
                        }
                    }
                    None => {
                        log::debug!(target: "p2p", "Message discarded for lack of a route to {}", msg.destination);
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // libraries/net/test/test_shortest_path_routing.cpp, "seqno"
    #[test]
    fn seqno() {
        let s = |value| SequenceNumber { value };
        assert!(s(0).less(&s(1)));
        assert!(s(0).less(&s(32767)));
        assert!(!s(0).less(&s(32768)));
        assert!(!s(32768).less(&s(0)));
        assert!(!s(5).less(&s(5)));
        // cyclic
        assert!(s(65535).less(&s(0)));
        assert_eq!(s(65535).add(1), s(0));
    }

    // "feasibility"
    #[test]
    fn feasibility() {
        let f = |seqno, metric| Feasibility {
            seqno: SequenceNumber { value: seqno },
            metric: RouteMetric { value: metric },
        };
        assert!(f(0, 2).less(&f(0, 3)));
        assert!(f(1, 2).less(&f(0, 1)));
        assert!(!f(0, 3).less(&f(0, 3)));
        assert!(!f(0, 1).less(&f(1, 2)));
    }

    #[test]
    fn metric_saturates() {
        let one = RouteMetric { value: 1 };
        assert_eq!(
            RouteMetric { value: 0xfffe }.add(&one),
            RouteMetric::INFINITE
        );
        assert_eq!(RouteMetric::INFINITE.add(&one), RouteMetric::INFINITE);
        assert_eq!(RouteMetric { value: 3 }.add(&one), RouteMetric { value: 4 });
    }

    // "deferred messages select every payload for exactly one peer and
    // block": the order of the set is (peer, block, payload), and a range
    // over one (peer, block) takes exactly its payloads.
    #[test]
    fn deferred_messages_select_every_payload_for_exactly_one_peer_and_block() {
        let first = Checksum256([0u8; 32]);
        let mut second = Checksum256([0u8; 32]);
        second[31] = 1;
        let mut messages: BTreeSet<(PeerId, Checksum256, Vec<u8>)> = BTreeSet::new();
        messages.insert((1, first, vec![b'a']));
        messages.insert((1, first, vec![b'b']));
        messages.insert((1, second, vec![b'c']));
        messages.insert((2, first, vec![b'd']));
        messages.insert((2, second, vec![b'e']));
        let select = |messages: &BTreeSet<(PeerId, Checksum256, Vec<u8>)>,
                      peer: PeerId,
                      block: Checksum256| {
            messages
                .range((peer, block, Vec::new())..)
                .take_while(|(p, id, _)| *p == peer && *id == block)
                .cloned()
                .collect::<Vec<_>>()
        };
        let selected = select(&messages, 1, first);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].2, vec![b'a']);
        assert_eq!(selected[1].2, vec![b'b']);
        for key in &selected {
            messages.remove(key);
        }
        assert!(select(&messages, 1, first).is_empty());
        assert_eq!(messages.len(), 3);
        let of_peer: Vec<_> = messages.iter().filter(|(p, _, _)| *p == 1).collect();
        assert_eq!(of_peer.len(), 1);
        assert_eq!(of_peer[0].1, second);
        assert_eq!(of_peer[0].2, vec![b'c']);
    }
}
