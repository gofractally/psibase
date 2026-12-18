//! C++ `libraries/net/include/psibase/blocknet.hpp`: the distribution of
//! blocks, independent of the consensus algorithm.
//!
//! Ported: the connection states *start* and *ready* (the hello exchange,
//! receiving blocks, sending blocks), `update_last_received`,
//! `switch_fork`, `reset_producers`, `on_fork_switch`, `do_gc`,
//! `peer_has_block`, the state checksum messages.
//!
//! Block production (plan T23: `start_leader`, `push_boot`, the transaction
//! loop) is in `producer.rs`. Snapshot transfer (plan T26: the fast-forward and
//! snapshot connection states) is in `snapshot.rs`.

use crate::node::{hex, other, same_ptr, Node};
use psibase::{AccountNumber, BlockHeader, BlockInfo, Checksum256};
use psinode_native::fork_db::{ForkResult, ProducerSet, Xid};
use psinode_net::{
    BlockMessage, BlockPartsMessage, ExtendedBlockId, HelloRequest, Message, PeerId,
    StateChecksumMessage,
};
use std::rc::Rc;

/// C++ `blocknet::producer_state`. Invariant: there is a pending block
/// exactly when the state is `Leader`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProducerState {
    Unknown,
    Follower,
    Candidate,
    Leader,
    Nonvoting,
    Shutdown,
}

/// C++ `ConnectionState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Start {
        /// The most recent hello message sent or the next queued hello
        /// message
        hello: HelloRequest,
        hello_sent: bool,
        common: Option<Xid>,
    },
    Ready {
        last_sent: Xid,
        last_received: Xid,
    },
    // T26 (snapshot.rs). What the C++ alternatives own is in
    // `Node::snapshot`, by peer.
    /// C++ `ConnectionStateSendFastForward`.
    SendFastForward {
        block_num: psibase::BlockNum,
    },
    /// C++ `ConnectionStateReceiveFastForward`.
    ReceiveFastForward,
    /// C++ `ConnectionStateSendSnapshot`.
    SendSnapshot {
        block_id: Checksum256,
    },
    /// C++ `ConnectionStateReceiveSnapshot`.
    ReceiveSnapshot {
        block_id: Checksum256,
    },
}

/// C++ `blocknet::peer_connection`.
#[derive(Debug, Clone)]
pub struct PeerConnection {
    pub id: PeerId,
    pub sending: bool,
    pub state: ConnectionState,
    /// How many times this connection sent consensus data that did not
    /// verify (`bft::MAX_DATA_FAILURES`).
    pub data_failures: u32,
}

fn to_wire(xid: &Xid) -> ExtendedBlockId {
    ExtendedBlockId {
        _id: xid.id,
        _num: xid.num,
    }
}

fn from_wire(xid: &ExtendedBlockId) -> Xid {
    Xid {
        id: xid._id,
        num: xid._num,
    }
}

/// A block this much older than the clock is of the chain's past
/// ([`Node::wait_for_more_of_the_past`]).
pub const CATCH_UP_AGE: std::time::Duration = std::time::Duration::from_secs(10);
/// How many blocks of the past are executed as one run, at most.
pub const CATCH_UP_RUN: u32 = 256;
/// How much work a run is sized for.
pub const CATCH_UP_RUN_TIME: std::time::Duration = std::time::Duration::from_secs(1);
/// How long blocks of the past wait for more of them, at most.
pub const CATCH_UP_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

/// How far ahead of this node's clock a block's time may be for the node
/// to act on it (gofractally/psibase#2591): a node does not build on,
/// confirm or vote for a block dated further ahead than this; it waits
/// until that time comes ([`Node::recv_packed_block`]). A constant of the
/// node: not chain state, not configured. A block is never invalid for
/// its date, and a block dated in the past is not looked at here.
pub const FUTURE_BLOCK_BOUND: std::time::Duration = std::time::Duration::from_secs(30);
/// How much waits at most on one connection behind a block dated ahead:
/// this many blocks and messages, and this many bytes of them.
pub const HELD_MAX: usize = 256;
pub const HELD_BYTES_MAX: usize = 32 * 1024 * 1024;
/// What a connection is refused with when more than that would wait on it.
pub const FUTURE_BLOCK_NOT_HELD: &str =
    "a block dated too far ahead of this node's clock is not held: too much waits on this connection already";
/// What a snapshot, or a header on the way to one, is refused with while
/// the block it lands on is dated ahead: nothing of them is held.
pub const FUTURE_BLOCK_REFUSED: &str =
    "the block is dated too far ahead of this node's clock: it is not taken until its time comes";

/// What waits on a connection ([`FUTURE_BLOCK_BOUND`]).
pub(crate) enum HeldItem {
    /// What `recv_packed_block` was called with.
    Block {
        /// The block's time, whole seconds.
        time: u32,
        id: Checksum256,
        packed: Rc<Vec<u8>>,
        bytes: usize,
        row: Option<Vec<u8>>,
    },
    /// A message of the connection that names a block held on it (a
    /// prepare, a commit, a state checksum): it is handled when the block
    /// has been taken.
    Message {
        block: Checksum256,
        message: Message,
    },
}

pub(crate) struct Held {
    /// The order of arrival over all connections.
    seq: u64,
    /// What it counts toward [`HELD_BYTES_MAX`].
    size: usize,
    item: HeldItem,
}

/// What waits on one connection, in the order it came. It goes with the
/// connection.
#[derive(Default)]
pub(crate) struct HeldQueue {
    entries: std::collections::VecDeque<Held>,
    bytes: usize,
}

impl HeldQueue {
    fn has_block(&self, id: &Checksum256) -> bool {
        self.entries
            .iter()
            .any(|held| matches!(&held.item, HeldItem::Block { id: held, .. } if held == id))
    }

    fn has_copy(&self, id: &Checksum256, bytes: &[u8]) -> bool {
        self.entries.iter().any(|held| {
            matches!(&held.item, HeldItem::Block { id: held, packed, .. }
                if held == id && packed.as_slice() == bytes)
        })
    }

    /// The first entry that can be taken now: the first block if it is
    /// no longer ahead (blocks keep their order), or a message whose
    /// block is not held any more.
    fn due(&self, now: u64) -> Option<(u64, usize)> {
        let mut block_before = false;
        for (index, held) in self.entries.iter().enumerate() {
            match &held.item {
                HeldItem::Block { time, .. } => {
                    if !block_before && !is_ahead(*time, now) {
                        return Some((held.seq, index));
                    }
                    block_before = true;
                }
                HeldItem::Message { block, .. } => {
                    if !self.has_block(block) {
                        return Some((held.seq, index));
                    }
                }
            }
        }
        None
    }

    /// The time of the first block: the one the others wait behind.
    fn first_time(&self) -> Option<u32> {
        self.entries.iter().find_map(|held| match &held.item {
            HeldItem::Block { time, .. } => Some(*time),
            HeldItem::Message { .. } => None,
        })
    }
}

/// The block a message is about, if it is one that waits for a block
/// that is held: a prepare, a commit, a state checksum, bare or in a
/// routing envelope. (A view change, a CFT message and the rest name no
/// block by its id and never wait.)
fn block_named(message: &Message) -> Option<Checksum256> {
    match message {
        Message::Prepare(msg) => msg.unpack().ok().map(|data| data.block_id),
        Message::Commit(msg) => msg.unpack().ok().map(|data| data.block_id),
        Message::StateChecksum(msg) => Some(msg.blockId),
        // What an envelope carries, for this node or for another
        // producer: this node verifies the signature of both in the
        // block's state, which it does not have while the block is held,
        // and dropped both for good.
        Message::RoutingEnvelope(envelope) => {
            match psinode_net::decode_native(&envelope.data).ok()?? {
                Message::RoutingEnvelope(_) => None,
                inner => block_named(&inner),
            }
        }
        _ => None,
    }
}

/// This node's clock in whole seconds, as a block's time is.
fn clock_seconds() -> u64 {
    crate::clock::system_now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether a block of `time` is dated more than [`FUTURE_BLOCK_BOUND`]
/// ahead of a clock that says `now`. Exactly the bound ahead is not.
fn is_ahead(time: u32, now: u64) -> bool {
    u64::from(time) > now + FUTURE_BLOCK_BOUND.as_secs()
}

/// The time of a packed header in whole seconds: its third member, after
/// `previous` and `blockNum` (`psibase::packed_header_block_num` reads the
/// second). Nothing is decoded.
fn packed_header_time(header: &[u8]) -> Option<u32> {
    let bytes = header.get(4 + 36..4 + 40)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// What a block in compressed parts is refused with when its parts are not
/// a block (doc/consensus/block-sections.md, W5); the reason follows.
pub const BLOCK_PARTS_REFUSED: &str = "block parts are not a block";
/// What a block in compressed parts is refused with by a node that did
/// not ask for them (W2).
pub const BLOCK_PARTS_NOT_ASKED_FOR: &str = "block parts were not asked for";

/// The packed block without its proofs section.
pub fn without_proofs(block: &psibase::SignedBlock) -> Vec<u8> {
    psio::to_pssz(&psibase::SignedBlock {
        block: psibase::Block {
            header: block.block.header.clone(),
            transactions: block.block.transactions.clone(),
            subjectiveData: block.block.subjectiveData.clone(),
            proofHash: block.block.proofHash,
            proofs: None,
            // (needed to execute the block: it stays)
            failedEvents: block.block.failedEvents.clone(),
            deltaCommits: block.block.deltaCommits.clone(),
        },
        signature: block.signature.clone(),
        auxConsensusData: block.auxConsensusData.clone(),
    })
}

impl Node {
    /// Whether this node has the proofs sections of blocks
    /// (`InitMessage::proofs`).
    pub fn keeps_proofs(&self) -> bool {
        self.proofs
    }

    /// Whether this node asks its peers for blocks in compressed parts
    /// (`InitMessage::compressed`).
    pub fn asks_compressed(&self) -> bool {
        self.compressed
    }

    /// Makes this node one that asks for blocks as they are
    /// (`block-compression = off`). Before the first connection. What it
    /// sends is still what each peer asked for.
    pub fn uncompressed(&mut self) {
        self.compressed = false;
    }

    /// Makes this node one that takes blocks without their proofs
    /// sections, for good: it says so to every peer, takes the producers'
    /// word for the proofs, and never is a producer (`follow_only`).
    pub fn without_proofs(&mut self) {
        self.proofs = false;
        self.follow_only();
    }

    /// Whether blocks go to this peer. Not from a node that has no proofs
    /// sections to a peer that takes blocks with them; and to nobody that
    /// has not said which it takes.
    pub(crate) fn sends_blocks_to(&self, peer: PeerId) -> bool {
        match self.peer_proofs.get(&peer) {
            Some(wants) => self.proofs || !*wants,
            None => false,
        }
    }

    pub(crate) fn peer_index(&self, id: PeerId) -> Option<usize> {
        self.peers.iter().position(|p| p.id == id)
    }

    /// C++ `blocknet::connect` and, around it, `bft::connect`.
    pub(crate) fn consensus_connect(&mut self, id: PeerId) -> ForkResult<()> {
        let head = self.chain.get_head_state().xid();
        self.peers.push(PeerConnection {
            id,
            sending: false,
            data_failures: 0,
            state: ConnectionState::Start {
                hello: HelloRequest {
                    xid: to_wire(&head),
                    committed: false,
                },
                hello_sent: false,
                common: None,
            },
        });
        self.async_send_next(id)?;
        // bft::connect
        self.send_all_view_changes(id);
        Ok(())
    }

    /// C++ `blocknet::disconnect`. (The C++ keeps a connection that is in a
    /// send until its handler runs; here the handler of a peer that is gone
    /// does nothing.)
    pub(crate) fn consensus_disconnect(&mut self, id: PeerId) {
        self.peers.retain(|p| p.id != id);
        // What waited on the connection behind a block dated ahead goes
        // with it.
        self.held.remove(&id);
        self.snapshot.forget(id); // T26
    }

    /// How many ready peers have not been sent this node's head yet, have
    /// a block still being written to them, or have a message that waits
    /// for them to have the head. A clean stop keeps its links until it is
    /// zero (`run.rs`, the owner's rule of 2026-12-07: the last block is
    /// broadcast before the node goes).
    pub fn peers_owed_the_head(&self) -> usize {
        let head = self.chain.get_head().blockNum;
        let head_id = *self.chain.get_head_state().block_id();
        self.peers
            .iter()
            .filter(|peer| match &peer.state {
                // (A node without the proofs sections owes a peer that has
                // them nothing: it sends it no block.)
                ConnectionState::Ready { .. } if !self.sends_blocks_to(peer.id) => false,
                ConnectionState::Ready { last_sent, .. } => {
                    peer.sending
                        || last_sent.num < head
                        || self
                            .routing
                            .deferred_messages
                            .range((peer.id, head_id, Vec::new())..)
                            .next()
                            .is_some_and(|(p, id, _)| *p == peer.id && *id == head_id)
                }
                _ => false,
            })
            .count()
    }

    /// The C++ `send_handler`: a write that was part of a send loop
    /// completed.
    pub fn on_sent(&mut self, id: PeerId, ok: bool) -> ForkResult<()> {
        let Some(index) = self.peer_index(id) else {
            return Ok(());
        };
        self.peers[index].sending = false;
        if !ok {
            return Ok(());
        }
        match self.async_send_next(id) {
            Err(psinode_native::fork_db::ForkError::Other(e)) => {
                // (C++: an exception in a completion handler would leave the
                // chain thread; the peer is dropped instead.)
                log::warn!(target: "p2p", "[peer {id}] {e}");
                self.disconnect_peer(id);
                Ok(())
            }
            other => other,
        }
    }

    pub(crate) fn async_send_next(&mut self, id: PeerId) -> ForkResult<()> {
        let Some(index) = self.peer_index(id) else {
            return Ok(());
        };
        debug_assert!(!self.peers[index].sending);
        match self.peers[index].state.clone() {
            ConnectionState::Start {
                mut hello,
                mut hello_sent,
                mut common,
            } => {
                if hello.committed {
                    if let Some(c) = common {
                        if let Some(b) = self.chain.get_state(&c.id) {
                            common = Some(self.chain.get_common_ancestor(&b.xid())?);
                        } else if c.num > self.chain.commit_index() {
                            // The peer gave us a future block. It is
                            // impossible for both peers to reach this state.
                            self.peers[index].state = ConnectionState::Start {
                                hello,
                                hello_sent,
                                common,
                            };
                            return Ok(());
                        }
                        let c = common.expect("set");
                        self.peers[index].state = ConnectionState::Ready {
                            last_sent: c,
                            last_received: c,
                        };
                        return self.async_send_next(id);
                    }
                    return Ok(());
                }
                if hello_sent {
                    let mut b = self
                        .chain
                        .get_state(&hello.xid._id)
                        .and_then(|b| self.chain.get_state(&b.info.header.previous));
                    if b.is_none() {
                        // If the state is missing, it means that
                        // irreversibility advanced. Just reset to the
                        // committed block.
                        let id = self.chain.get_block_id(self.chain.commit_index())?;
                        b = self.chain.get_state(&id);
                    }
                    let b = b.ok_or_else(|| other("the committed block has no state"))?;
                    hello = HelloRequest {
                        xid: to_wire(&b.xid()),
                        committed: false,
                    };
                }
                hello_sent = true;
                hello.committed = hello.xid._num <= self.chain.commit_index();
                self.peers[index].state = ConnectionState::Start {
                    hello: hello.clone(),
                    hello_sent,
                    common,
                };
                self.async_send_notify(id, &Message::Hello(hello));
                self.peers[index].sending = true;
                Ok(())
            }
            // invariants: if the head block is not the last sent block, then
            //             exactly one instance of async_send_fork is active
            ConnectionState::Ready {
                last_sent,
                last_received,
            } => {
                if !self.sends_blocks_to(id) {
                    // This node has blocks without their proofs sections
                    // and the peer takes blocks with them: it is not a
                    // source of blocks for that peer.
                    return Ok(());
                }
                if last_sent.num != self.chain.get_head().blockNum {
                    let next_block_id = self.chain.get_block_id(last_sent.num + 1)?;
                    if next_block_id == Checksum256::default() {
                        return Err(other("the next block to send is not known"));
                    }
                    if self.peer_compressed.get(&id) == Some(&true) {
                        // Compressed parts, the same bytes for every such
                        // peer: nothing is sent to this one until they
                        // are there (`rows_ready`).
                        let Some(message) =
                            self.block_parts_for(id, last_sent.num + 1, &next_block_id)?
                        else {
                            return Ok(());
                        };
                        let last_sent = Xid {
                            id: next_block_id,
                            num: last_sent.num + 1,
                        };
                        self.peers[index].state = ConnectionState::Ready {
                            last_sent,
                            last_received,
                        };
                        self.block_bytes_sent += message.block.len() as u64
                            + message.signature.len() as u64
                            + message
                                .auxConsensusData
                                .as_ref()
                                .map_or(0, |d| d.len() as u64);
                        self.block_parts_sent += 1;
                        self.async_send_notify(id, &Message::BlockParts(message));
                        self.stats.blocks_sent += 1;
                        self.peers[index].sending = true;
                        self.post_send_block(id, &last_sent.id);
                        return Ok(());
                    }
                    let last_sent = Xid {
                        id: next_block_id,
                        num: last_sent.num + 1,
                    };
                    self.peers[index].state = ConnectionState::Ready {
                        last_sent,
                        last_received,
                    };
                    let next_block = self
                        .chain
                        .get(&next_block_id)?
                        .ok_or_else(|| other("the next block to send is missing"))?;
                    // The block as it is kept, or, for a peer that asked
                    // for blocks without proofs, the same block without
                    // that section: the header, the id, the signature and
                    // the other sections are the same bytes.
                    let packed = if self.peer_proofs.get(&id) == Some(&false)
                        && next_block.block.block.proofs.is_some()
                    {
                        without_proofs(&next_block.block)
                    } else {
                        (*next_block.packed).clone()
                    };
                    self.block_bytes_sent += packed.len() as u64;
                    let message = Message::Block(BlockMessage {
                        block: psio::pssz::Nested::unchecked(packed),
                    });
                    self.async_send_notify(id, &message);
                    self.stats.blocks_sent += 1;
                    self.peers[index].sending = true;
                    self.post_send_block(id, &last_sent.id);
                }
                Ok(())
            }
            // T26 (snapshot.rs)
            ConnectionState::SendFastForward { block_num } => {
                self.async_send_next_fast_forward(id, block_num)
            }
            ConnectionState::SendSnapshot { block_id } => {
                self.async_send_next_snapshot(id, block_id)
            }
            ConnectionState::ReceiveFastForward | ConnectionState::ReceiveSnapshot { .. } => Ok(()),
        }
    }

    pub(crate) fn recv_hello(&mut self, origin: PeerId, request: &HelloRequest) -> ForkResult<()> {
        let Some(index) = self.peer_index(origin) else {
            return Ok(());
        };
        let ConnectionState::Start {
            mut hello,
            mut hello_sent,
            common,
        } = self.peers[index].state.clone()
        else {
            return Ok(());
        };
        if common.is_some() {
            // If we've already found a common block, we can ignore the
            // rest of the peer's hello messages.
            return Ok(());
        }
        if request.committed && request.xid._num < self.chain.get_log_start() {
            // T26 (snapshot.rs): C++ `ConnectionStateSendFastForward`.
            return self.start_send_fast_forward(origin, request.xid._num);
        }
        // Skip blocks that we know the peer doesn't have.
        if !hello.committed && hello.xid._num > request.xid._num + u32::from(hello_sent) {
            hello.xid = ExtendedBlockId {
                _id: self.chain.get_block_id(request.xid._num)?,
                _num: request.xid._num,
            };
            hello_sent = false;
        }
        let save =
            |node: &mut Node, hello: &HelloRequest, hello_sent: bool, common: Option<Xid>| {
                node.peers[index].state = ConnectionState::Start {
                    hello: hello.clone(),
                    hello_sent,
                    common,
                };
            };
        let common;
        if request.xid._id == Checksum256::default() {
            // sync from genesis
            common = Xid {
                id: Checksum256::default(),
                num: 1,
            };
        } else if let Some(b) = self.chain.get_state(&request.xid._id) {
            let xid = b.xid();
            save(self, &hello, hello_sent, None);
            common = self.chain.get_common_ancestor(&xid)?;
        } else if self.chain.get_block_id(request.xid._num)? == request.xid._id {
            common = from_wire(&request.xid);
        } else if request.committed && request.xid._num <= self.chain.commit_index() {
            // The peer sent a block id that it claims is committed, but it
            // doesn't match the block id that we have for that block number
            save(self, &hello, hello_sent, None);
            return Err(other("No common block found"));
        } else if request.committed {
            // Do NOT ready the connection. If we've already sent
            // our committed block ID, then we know that the peer is
            // definitely ahead of us, and we need to wait.
            // If we have not yet sent our committed block ID, then
            // we'll re-evaluate when we do.
            save(self, &hello, hello_sent, Some(from_wire(&request.xid)));
            return Ok(());
        } else {
            // We don't know the block. Wait for one that we do know.
            save(self, &hello, hello_sent, None);
            return Ok(());
        }
        if hello.committed {
            self.peers[index].state = ConnectionState::Ready {
                last_sent: common,
                last_received: common,
            };
            if !self.peers[index].sending {
                self.async_send_next(origin)?;
            }
        } else {
            save(self, &hello, hello_sent, Some(common));
        }
        Ok(())
    }

    /// C++ `load_producers`. (The commit callback it installs is
    /// `ForkDb::on_commit` and `Node::publish_state_signatures`; the
    /// producer socket is `Node::install_producer_socket`; the
    /// `nextTransaction` callback is installed by the loop, `run.rs`.)
    pub(crate) fn load_producers(&mut self) -> ForkResult<()> {
        self.chain.set_me(self.self_);
        self.current_term = self.chain.get_head().term;
        let producers = self.chain.get_producers();
        self.set_producers(producers)
    }

    pub fn is_producer(&self, account: AccountNumber) -> bool {
        // The null account is the name of a node that has none: it is not
        // a producer whatever a producer set says (Rust only: the C++
        // looks the name up as any other; no chain's set names it).
        if account == AccountNumber::default() {
            return false;
        }
        self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.is_producer(account))
            || self.active_producers[1]
                .as_ref()
                .is_some_and(|p| p.is_producer(account))
    }

    pub fn is_sole_producer(&self) -> bool {
        if self.self_ == AccountNumber::default() {
            return false;
        }
        let p0 = self.active_producers[0].as_ref();
        if let Some(p1) = &self.active_producers[1] {
            if p1.size() != 1 || !p1.is_producer(self.self_) {
                return false;
            }
            if p0.is_some_and(|p| p.size() == 0) {
                return true;
            }
        }
        p0.is_some_and(|p| p.size() == 1 && p.is_producer(self.self_))
    }

    /// C++ `validate_producer`: the signer of a message about a block must
    /// be a producer of that block, with that key.
    pub(crate) fn validate_producer(
        &self,
        producers: &ProducerSet,
        next_producers: Option<&Rc<ProducerSet>>,
        producer: AccountNumber,
        claim: &psibase::Claim,
    ) -> ForkResult<()> {
        let mut found = false;
        if let Some(claim0) = producers.get_claim(producer) {
            found = true;
            if *claim == claim0 {
                return Ok(());
            }
        }
        if let Some(next) = next_producers {
            if let Some(claim1) = next.get_claim(producer) {
                found = true;
                if *claim == claim1 {
                    return Ok(());
                }
            }
        }
        if !found {
            Err(other(format!("{producer} is not an active producer")))
        } else {
            Err(other(format!("Wrong key for {producer}")))
        }
    }

    // The block broadcast algorithm is mostly independent of consensus.
    // The primary potential variation is whether a block is forwarded
    // before or after validation.

    /// This should be run whenever there is a new head block on the local
    /// chain. Note: this needs to run before orphaned blocks in the old
    /// fork are pruned. It must remove references to blocks that are not
    /// part of the new best fork.
    fn blocknet_on_fork_switch(&mut self, _new_head: &BlockHeader) -> ForkResult<()> {
        // TODO (C++): how do we handle a fork switch during connection startup?
        let ids: Vec<PeerId> = self.peers.iter().map(|p| p.id).collect();
        for id in ids {
            let Some(index) = self.peer_index(id) else {
                continue;
            };
            match self.peers[index].state.clone() {
                ConnectionState::Start {
                    mut hello,
                    mut hello_sent,
                    mut common,
                } => {
                    let new_id = self.chain.get_common_ancestor(&from_wire(&hello.xid))?;
                    if from_wire(&hello.xid) != new_id {
                        hello.xid = to_wire(&new_id);
                        hello_sent = false;
                    }
                    if let Some(c) = common {
                        if let Some(common_state) = self.chain.get_state(&c.id) {
                            common = Some(self.chain.get_common_ancestor(&common_state.xid())?);
                        }
                    }
                    self.peers[index].state = ConnectionState::Start {
                        hello,
                        hello_sent,
                        common,
                    };
                    log::debug!(target: "consensus", "Peer {id} not ready");
                }
                // if last sent block is after committed, back it up to the
                // nearest block in the chain
                ConnectionState::Ready {
                    mut last_sent,
                    last_received,
                } => {
                    // Note: Checking best_received primarily prevents
                    // received blocks from being echoed back to their origin.
                    last_sent = self.chain.get_common_ancestor(&last_sent)?;
                    if self.chain.get_state(&last_received.id).is_some() {
                        let best_received = self.chain.get_common_ancestor(&last_received)?;
                        if best_received.num > last_sent.num {
                            last_sent = best_received;
                        }
                    }
                    self.peers[index].state = ConnectionState::Ready {
                        last_sent,
                        last_received,
                    };
                    // if the peer is synced, start async_send_next
                    if !self.peers[index].sending {
                        self.async_send_next(id)?;
                    }
                }
                // T26: the snapshot states are not re-based
                _ => log::debug!(target: "consensus", "Peer {id} not ready"),
            }
        }
        Ok(())
    }

    fn update_last_received(&mut self, peer: PeerId, xid: &Xid) -> ForkResult<()> {
        let Some(index) = self.peer_index(peer) else {
            return Ok(());
        };
        match self.peers[index].state.clone() {
            ConnectionState::Start { .. } => {
                self.peers[index].state = ConnectionState::Ready {
                    last_sent: self.chain.get_common_ancestor(xid)?,
                    last_received: *xid,
                };
            }
            ConnectionState::Ready { mut last_sent, .. } => {
                if self.chain.in_best_chain(xid) && xid.num > last_sent.num {
                    last_sent = *xid;
                }
                self.peers[index].state = ConnectionState::Ready {
                    last_sent,
                    last_received: *xid,
                };
            }
            // T26: a block received during a snapshot transfer changes
            // nothing about the connection
            _ => {}
        }
        self.post_send_block(peer, &xid.id);
        Ok(())
    }

    /// The next block for a peer that asked for compressed blocks
    /// (section 12), or nothing yet: the block's parts are with the worker,
    /// and the peer is sent it when they are done (`rows_ready`). Nothing
    /// is compressed here and nothing waits here.
    ///
    /// The row is, in this order: the one kept for the block (it came in
    /// compressed parts from a peer, or the worker made it); the block
    /// log's, if it is compressed or has nothing to compress; else what
    /// the worker makes of the block, once.
    fn block_parts_for(
        &mut self,
        peer: PeerId,
        num: psibase::BlockNum,
        id: &Checksum256,
    ) -> ForkResult<Option<BlockPartsMessage>> {
        use psinode_native::block_compressor::Wanted;
        let system_context = self.chain.system_context().clone();
        let compressor = system_context.block_compressor.borrow();
        let (row, signature, aux) = match self.chain.get_stored(id)? {
            Some((row, signature, aux)) => {
                let row = match &*compressor {
                    Some(compressor) => compressor.want(num, *id, || std::sync::Arc::new(row)),
                    None => Wanted::Ready(std::sync::Arc::new(row)),
                };
                (row, signature, aux)
            }
            None => {
                let block = self
                    .chain
                    .get(id)?
                    .ok_or_else(|| other("the next block to send is missing"))?;
                // (P: of the bytes the block came as, not of the block
                // packed again)
                let plain = || {
                    std::sync::Arc::new(
                        psibase::packed_signed_block_block_bytes(&block.packed)
                            .and_then(psibase::stored_from_packed)
                            .unwrap_or_else(|_| psibase::to_stored_with(&block.block.block, None)),
                    )
                };
                let row = match &*compressor {
                    Some(compressor) => compressor.want(num, *id, plain),
                    None => Wanted::Ready(plain()),
                };
                (
                    row,
                    block.block.signature.clone(),
                    block.block.auxConsensusData.clone(),
                )
            }
        };
        let Wanted::Ready(row) = row else {
            self.awaiting_row
                .entry(peer)
                .or_insert_with(std::time::Instant::now);
            return Ok(None);
        };
        if let Some(since) = self.awaiting_row.remove(&peer) {
            let waited = since.elapsed();
            self.row_waits += 1;
            self.row_wait_time += waited;
            self.row_wait_longest = self.row_wait_longest.max(waited);
        }
        // For a peer without the proofs sections the proofs part is left
        // off; the other parts are the same bytes.
        let has_proofs = psibase::stored_parts(&row).map_err(|e| other(&e.to_string()))?[2].0
            != psibase::PART_ABSENT;
        let block = if self.peer_proofs.get(&peer) == Some(&false) && has_proofs {
            psibase::stored_without_proofs(&row).map_err(|e| other(&e.to_string()))?
        } else {
            (*row).clone()
        };
        Ok(Some(BlockPartsMessage {
            block,
            signature,
            auxConsensusData: aux,
        }))
    }

    /// The worker has finished a row: every peer that waits for one is
    /// looked at again.
    pub fn rows_ready(&mut self) -> ForkResult<()> {
        let waiting: Vec<PeerId> = self.awaiting_row.keys().copied().collect();
        for peer in waiting {
            let Some(index) = self.peer_index(peer) else {
                self.awaiting_row.remove(&peer);
                continue;
            };
            if !self.peers[index].sending {
                self.async_send_next(peer)?;
            }
        }
        Ok(())
    }

    /// A block in compressed parts (section 12, W4 to W6). Its parts are
    /// bounded before anything is inflated, inflated, and the block they
    /// make is held to its header as any block is (R7, in `insert`). Only
    /// then are the parts kept, to be stored and sent on as they came.
    pub(crate) fn recv_block_parts(
        &mut self,
        origin: PeerId,
        request: BlockPartsMessage,
    ) -> ForkResult<()> {
        if !self.compressed {
            return Err(other(BLOCK_PARTS_NOT_ASKED_FOR));
        }
        self.block_parts_received += 1;
        let bytes = request.block.len()
            + request.signature.len()
            + request.auxConsensusData.as_ref().map_or(0, |d| d.len());
        let block = psibase::from_stored_within(&request.block, psinode_net::MAX_MESSAGE_SIZE)
            .map_err(|e| other(&format!("{BLOCK_PARTS_REFUSED}: {}", e.0)))?;
        let row = request.block;
        let packed = psio::to_pssz(&psibase::SignedBlock {
            block,
            signature: request.signature,
            auxConsensusData: request.auxConsensusData,
        });
        self.recv_packed_block(origin, &packed, bytes, Some(row))
    }

    pub(crate) fn recv_block(&mut self, origin: PeerId, request: &BlockMessage) -> ForkResult<()> {
        self.recv_packed_block(origin, request.block.bytes(), request.block.len(), None)
    }

    /// `row`: the parts the block came in, if it came in parts.
    ///
    /// A block dated more than [`FUTURE_BLOCK_BOUND`] ahead of this
    /// node's clock is held at the door: it is not inserted, so it is not
    /// the head, nothing is built on it, nothing is signed for it, and
    /// what it says is irreversible (its header, a proof that came with
    /// it) is not acted on. It is taken when its time is within the bound
    /// ([`Self::take_held`]), as if it had come then. Its peer is not at
    /// fault.
    ///
    /// The hold is the connection's: what a peer sends after a block that
    /// is held waits behind it (a block built on it must not overtake
    /// it), and a block of a peer that has nothing held, and that is not
    /// ahead, is taken at once whatever waits on other connections.
    fn recv_packed_block(
        &mut self,
        origin: PeerId,
        packed: &[u8],
        bytes: usize,
        row: Option<Vec<u8>>,
    ) -> ForkResult<()> {
        let behind = self.held.contains_key(&origin);
        // (Bytes that are not a block's are refused by `insert`.)
        let header = psibase::packed_signed_block_header_bytes(packed).ok();
        let now = clock_seconds();
        let (Some(header), Some(time)) = (header, header.and_then(packed_header_time)) else {
            return self.take_packed_block(origin, packed, bytes, row);
        };
        let ahead = is_ahead(time, now);
        if !ahead && !behind {
            return self.take_packed_block(origin, packed, bytes, row);
        }
        let Ok(id) = psibase::packed_header_block_id(header) else {
            return self.take_packed_block(origin, packed, bytes, row);
        };
        if self
            .held
            .get(&origin)
            .is_some_and(|queue| queue.has_copy(&id, packed))
        {
            // The same bytes again on this connection: they wait once.
            // (Other bytes under the same header wait as well, behind
            // the first: a later copy of a block can carry what shows it
            // irreversible, which the first did not.)
            return Ok(());
        }
        // The same block from another peer waits on each connection; the
        // bytes are kept once.
        let shared = self.held.values().find_map(|queue| {
            queue.entries.iter().find_map(|held| match &held.item {
                HeldItem::Block {
                    id: held, packed, ..
                } if *held == id => Some(packed.clone()),
                _ => None,
            })
        });
        let packed = match shared {
            Some(shared) if shared.as_slice() == packed => shared,
            _ => Rc::new(packed.to_vec()),
        };
        let size = packed.len() + row.as_ref().map_or(0, |row| row.len());
        self.hold(
            origin,
            size,
            HeldItem::Block {
                time,
                id,
                packed,
                bytes,
                row,
            },
        )?;
        if ahead {
            log::info!(target: "consensus",
                "block {} {}: dated {} s ahead of this node's clock (its time is {} s since 1970). It waits until its time is no more than {} s ahead",
                psibase::get_block_num(&id), hex(&id), u64::from(time) - now, time, FUTURE_BLOCK_BOUND.as_secs());
        } else {
            log::debug!(target: "consensus", "block {} {}: waits behind a block of peer {origin} that is dated ahead", psibase::get_block_num(&id), hex(&id));
        }
        Ok(())
    }

    /// Puts `item` at the end of what waits on the connection. More than
    /// a connection may have waiting is refused: the peer is dropped, as
    /// for any refusal, and what waited on it goes with it.
    fn hold(&mut self, origin: PeerId, size: usize, item: HeldItem) -> ForkResult<()> {
        let queue = self.held.entry(origin).or_default();
        if queue.entries.len() >= HELD_MAX || queue.bytes + size > HELD_BYTES_MAX {
            return Err(other(FUTURE_BLOCK_NOT_HELD));
        }
        self.held_seq += 1;
        queue.bytes += size;
        queue.entries.push_back(Held {
            seq: self.held_seq,
            size,
            item,
        });
        Ok(())
    }

    /// A message of `origin` that names a block held on that connection
    /// waits behind it: handled now it would be dropped, as a message
    /// about a block the node does not have is, and it is not sent again.
    /// `Err`: the message, which does not wait.
    pub(crate) fn hold_message(
        &mut self,
        origin: PeerId,
        message: Message,
    ) -> Result<ForkResult<()>, Message> {
        let Some(queue) = self.held.get(&origin) else {
            return Err(message);
        };
        let Some(block) = block_named(&message).filter(|id| queue.has_block(id)) else {
            return Err(message);
        };
        // A block the node has (it came another way, and its copy here
        // waits behind another block): the message is handled now. Held,
        // such messages would fill the connection behind a block whose
        // time does not come.
        if self.chain.get_state(&block).is_some() {
            return Err(message);
        }
        let size = message.encode().len();
        Ok(self.hold(origin, size, HeldItem::Message { block, message }))
    }

    /// Takes what waited and waits no longer: the held blocks whose time
    /// is not ahead any more ([`FUTURE_BLOCK_BOUND`]) and the messages
    /// that waited for them, in the order they came, each as if it were
    /// received now. What is refused now is refused as it would be on
    /// arrival: the connection it came on is dropped, and no other.
    pub(crate) fn take_held(&mut self) -> ForkResult<()> {
        use psinode_native::fork_db::ForkError;
        while !self.held.is_empty() {
            let now = clock_seconds();
            let next = self
                .held
                .iter()
                .filter_map(|(peer, queue)| queue.due(now).map(|(seq, index)| (seq, *peer, index)))
                .min();
            let Some((_, peer, index)) = next else {
                break;
            };
            let queue = self.held.get_mut(&peer).expect("found");
            let held = queue.entries.remove(index).expect("found");
            queue.bytes -= held.size;
            if queue.entries.is_empty() {
                self.held.remove(&peer);
            }
            let result = match held.item {
                HeldItem::Block {
                    id,
                    packed,
                    bytes,
                    row,
                    ..
                } => {
                    log::debug!(target: "consensus", "block {} {}: it waited for its time and is taken", psibase::get_block_num(&id), hex(&id));
                    self.take_packed_block(peer, &packed, bytes, row)
                }
                HeldItem::Message { message, .. } => self.dispatch(peer, message),
            };
            match result {
                Ok(()) => {}
                // (The node stops on this.)
                Err(e @ ForkError::ConsensusFailure) => return Err(e),
                Err(ForkError::Other(e)) => {
                    log::warn!(target: "p2p", "[peer {peer}] {e}");
                    self.stats.peers_disconnected_for_error += 1;
                    self.stats.last_peer_error = Some(e.to_string());
                    self.disconnect_peer(peer);
                }
            }
        }
        Ok(())
    }

    /// How many blocks wait for their time, or behind one that does.
    pub fn blocks_held(&self) -> usize {
        self.held
            .values()
            .flat_map(|queue| queue.entries.iter())
            .filter(|held| matches!(held.item, HeldItem::Block { .. }))
            .count()
    }

    /// How many blocks and messages wait on a connection.
    pub fn held_on(&self, peer: PeerId) -> usize {
        self.held.get(&peer).map_or(0, |queue| queue.entries.len())
    }

    /// Whether a block of `time` is dated ahead of this node's clock by
    /// more than the node acts on ([`FUTURE_BLOCK_BOUND`]).
    pub(crate) fn dated_ahead(time: psibase::BlockTime) -> bool {
        is_ahead(time.ticks(), clock_seconds())
    }

    /// When the first block that is waited for is no longer ahead.
    pub fn held_deadline(&self) -> Option<std::time::Instant> {
        let first = self
            .held
            .values()
            .filter_map(|queue| queue.first_time())
            .min()?;
        let due = std::time::UNIX_EPOCH
            + std::time::Duration::from_secs(
                u64::from(first).saturating_sub(FUTURE_BLOCK_BOUND.as_secs()),
            );
        let wait = due
            .duration_since(crate::clock::system_now())
            .unwrap_or(std::time::Duration::ZERO);
        Some(crate::clock::now() + wait)
    }

    /// A block that is received and not held: it is inserted and what
    /// follows from it is done.
    fn take_packed_block(
        &mut self,
        origin: PeerId,
        packed: &[u8],
        bytes: usize,
        row: Option<Vec<u8>>,
    ) -> ForkResult<()> {
        let result = self.recv_packed_block_now(origin, packed, bytes, row);
        // Data that did not verify, with blocks that were taken without
        // it, is counted against the connection that brought this block
        // (a block that waited for its turn is looked at in the turn of
        // the block that ended the wait).
        let failures = std::mem::take(&mut self.bft.data_failures);
        result?;
        if failures > 0 {
            if let Some(index) = self.peer_index(origin) {
                self.peers[index].data_failures += failures;
                if self.peers[index].data_failures > crate::bft::MAX_DATA_FAILURES {
                    return Err(other(crate::bft::TOO_MANY_DATA_FAILURES));
                }
            }
        }
        Ok(())
    }

    fn recv_packed_block_now(
        &mut self,
        origin: PeerId,
        packed: &[u8],
        bytes: usize,
        row: Option<Vec<u8>>,
    ) -> ForkResult<()> {
        self.stats.blocks_received += 1;
        self.block_bytes_received += bytes as u64;
        // (Catch-up: a node that only follows takes blocks of the past on
        // their hash links, `ForkDb::verify_path`.)
        self.chain.follows = !matches!(
            self.state,
            ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
        );
        let (state, inserted) = self.chain.insert(packed)?;
        if inserted {
            let id = state.expect("inserted");
            // The block was taken (its body is its header's, R7): its
            // parts are kept as they came, before it is executed, which
            // is when its row is written.
            if let Some(row) = row {
                if let Some(compressor) = &*self.chain.system_context().block_compressor.borrow() {
                    compressor.keep(id, std::sync::Arc::new(row));
                }
            }
            if self.chain.signature_settled(&id) && self.catch_up_unsettled.is_empty() {
                if !self.accept_block_header(&id, &id)? {
                    // Not taken yet (the end of a change whose data this
                    // node could not check): it waits as below, and what
                    // comes after it behind it.
                    self.catch_up_unsettled.push(id);
                }
            } else {
                // Taken on its hash link: nothing its header asks for is
                // done before its signature is settled
                // (`execute_what_waits`). And a block that was verified
                // when it came waits its turn behind such blocks: it may
                // build on one of them, and what its header asks for (the
                // fork to follow, a commit) must not be done for a block
                // whose parent is then refused.
                self.catch_up_unsettled.push(id);
            }
            self.update_last_received(origin, &Xid::of(id))?;
            if self.wait_for_more_of_the_past(&id) {
                return Ok(());
            }
            self.execute_what_waits()?;
        } else if let Some(id) = state {
            self.update_last_received(origin, &Xid::of(id))?;
            self.take_late_proof(&id, packed)?;
        }
        Ok(())
    }

    /// A copy of a block that the node holds, with a proof of
    /// irreversibility where the node's copy has none (a block's id does
    /// not cover its `auxConsensusData`: the same block is sent with and
    /// without). The proof is verified and acted on as when it comes with
    /// the block (`validate_aux_consensus_data`), and the node's copy has
    /// it from then on. A copy without a proof changes nothing about a
    /// block that the node holds with one: `ForkDb::insert` leaves the
    /// block it has.
    fn take_late_proof(&mut self, id: &Checksum256, packed: &[u8]) -> ForkResult<()> {
        if self.chain.held_block_has_proof(id) != Some(false)
            || self.catch_up_unsettled.contains(id)
        {
            return Ok(());
        }
        let Some(state) = self.chain.get_state(id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm != psinode_native::fork_db::ConsensusAlgorithm::Bft
            || state.invalid
        {
            return Ok(());
        }
        let Ok(block) = psio::from_pssz::<psibase::SignedBlock>(packed) else {
            return Ok(());
        };
        let Some(aux) = block.auxConsensusData else {
            return Ok(());
        };
        match self.validate_aux_consensus_data(&state, &aux)? {
            crate::bft::BlockData::Used => {
                self.chain.set_produced_block_data(id, Some(aux))?;
                self.switch_fork()?;
            }
            // (A block that ends a change is never held without its
            // proof, so the last is not met here.)
            crate::bft::BlockData::NotChecked | crate::bft::BlockData::CheckNotRun(_) => {}
            // The held copy stays as it is, and the peer too (but for
            // the count).
            crate::bft::BlockData::Failed(e) => {
                log::debug!(target: "consensus", "the consensus data of block {} does not verify and is not used: {e}", state.block_num());
                self.bft.data_failures += 1;
            }
        }
        Ok(())
    }

    /// What the header of a block that was inserted asks of the consensus
    /// (C++ `on_accept_block_header`); the block is erased if that fails.
    ///
    /// False: the block is not taken yet. It ends a change of the
    /// producers and this node could not check the data it came with (a
    /// failure of the node's own, not of the data or of the peer). The
    /// block is kept, nothing its header asks for was done, it is not
    /// executed, and it is the block the node could not take
    /// (`ForkDb::note_data_untaken`): the caller keeps it in
    /// `catch_up_unsettled`, from where this is called again when a block
    /// arrives (`target`: the last block that waits) and on the schedule
    /// of a block that could not be executed.
    fn accept_block_header(&mut self, id: &Checksum256, target: &Checksum256) -> ForkResult<bool> {
        // (Catch-up: `ForkDb::commit` keeps what the header asks to
        // commit, for when the block has been executed.)
        self.chain.inserting = Some(*id);
        let accepted = self.on_accept_block_header(id);
        self.chain.inserting = None;
        if accepted.is_err() {
            // With whatever was inserted behind it meanwhile (a block that
            // waited in the queue; a block refused when it comes has
            // nothing behind it yet).
            self.chain.erase_with_descendants(id);
        }
        let not_taken = self.bft.end_block_not_taken.take();
        accepted?;
        match not_taken {
            Some(e) => {
                self.chain.note_data_untaken(id, target, e);
                Ok(false)
            }
            None => {
                self.chain.data_taken(id);
                Ok(true)
            }
        }
    }

    /// Catch-up (Rust only; `psinode_native::fork_db`, "Catch-up"): whether
    /// the block just inserted is left unexecuted for a moment, so that the
    /// blocks behind it are executed as one run.
    ///
    /// A node that is sent a chain's past gets its blocks one after the
    /// other and would execute each as it comes, a run of one. A block
    /// whose time is well in the past and that commits this node's head is
    /// not the head of anything: the node takes in up to [`CATCH_UP_RUN`] of them, for at most
    /// [`CATCH_UP_WAIT`], and executes them together. What is skipped for
    /// the blocks of such a run is decided there, by their own validated
    /// headers; this only decides when they are executed. A node in a
    /// producer's state never waits.
    fn wait_for_more_of_the_past(&mut self, id: &Checksum256) -> bool {
        if !self.chain.catch_up
            || matches!(
                self.state,
                ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
            )
        {
            return false;
        }
        let Some(state) = self.chain.get_state(id) else {
            return false;
        };
        // A chain's first block is its boot: there is no past before it to
        // wait for, and nothing is served until it has run.
        if state.info.header.previous == Checksum256::default() {
            return false;
        }
        let now = crate::clock::system_now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() as i64);
        if now - psinode_native::block_context::block_micros(state.info.header.time)
            < CATCH_UP_AGE.as_micros() as i64
        {
            return false;
        }
        // And only below the irreversible point: the block says that what
        // this node has as its head was irreversible when it was made. A
        // node inside the reversible range (blocks that commit nothing
        // new, a chain whose finality has stopped) executes each block as
        // it comes, as it always has.
        if state.info.header.commitNum < self.chain.get_head().blockNum {
            return false;
        }
        let (since, waiting) = self.catch_up_waiting.unwrap_or((crate::clock::now(), 0));
        if waiting + 1 >= self.catch_up_run()
            || crate::clock::now().saturating_duration_since(since) >= CATCH_UP_WAIT
        {
            return false;
        }
        self.catch_up_waiting = Some((since, waiting + 1));
        true
    }

    /// How many blocks a run may have: about [`CATCH_UP_RUN_TIME`] of work
    /// at the pace the last blocks were executed, and at most
    /// [`CATCH_UP_RUN`]. Whatever comes for this thread while a run is
    /// executed waits for it (a signal to stop, a query; a message of a
    /// peer has all of the run executed first, `Node::dispatch`), so a run
    /// of heavy blocks is a short one.
    fn catch_up_run(&self) -> u32 {
        let (blocks, time) = (self.chain.blocks_executed, self.chain.execute_time);
        let (blocks, time) = (
            blocks.saturating_sub(self.catch_up_pace.0),
            time.saturating_sub(self.catch_up_pace.1),
        );
        if blocks == 0 || time.is_zero() {
            // Nothing to go by yet: a short run, which gives the pace.
            return 16;
        }
        let per_block = time.as_secs_f64() / blocks as f64;
        ((CATCH_UP_RUN_TIME.as_secs_f64() / per_block) as u32).clamp(
            psinode_native::fork_db::CATCH_UP_MIN as u32 + 1,
            CATCH_UP_RUN,
        )
    }

    /// Executes the blocks that were taken in ([`Self::wait_for_more_of_the_past`])
    /// and whatever came with them.
    pub(crate) fn execute_what_waits(&mut self) -> ForkResult<()> {
        self.catch_up_waiting = None;
        // The signatures of the blocks that were taken on their hash
        // links, and then what their headers ask for, in the order the
        // blocks came. A block that is refused here is refused as it
        // would have been when it came, except that nobody is
        // disconnected for it: who sent it is not known any more.
        let unsettled = std::mem::take(&mut self.catch_up_unsettled);
        if !unsettled.is_empty() {
            let (settled, again) = self.chain.settle_signatures(&unsettled);
            // (a block this node could not check, and what came after
            // it: again at the next call, before whatever comes then)
            self.catch_up_unsettled = again;
            let target = unsettled.last().copied().unwrap_or_default();
            let mut settled = settled.into_iter();
            // A block that is not taken yet (`accept_block_header`), and
            // what came after it: again at the next call, in order.
            let mut held: Vec<Checksum256> = Vec::new();
            while let Some(id) = settled.next() {
                if self.chain.get_state(&id).is_none() {
                    // went with a block before it whose header was refused
                    continue;
                }
                if self.chain.data_untaken_waits(&id, &target) {
                    // (too soon after the last attempt)
                    held.push(id);
                    held.extend(settled);
                    break;
                }
                match self.accept_block_header(&id, &target) {
                    Ok(true) => {}
                    Ok(false) => {
                        held.push(id);
                        held.extend(settled);
                        break;
                    }
                    // (The node stops on this: what is left of the
                    // queue does not matter any more.)
                    Err(e @ psinode_native::fork_db::ForkError::ConsensusFailure) => return Err(e),
                    Err(psinode_native::fork_db::ForkError::Other(e)) => {
                        log::warn!(target: "p2p", "{e}")
                    }
                }
            }
            if !held.is_empty() {
                held.append(&mut self.catch_up_unsettled);
                self.catch_up_unsettled = held;
            }
        }
        // The pace is that of the run before this one.
        let before = (self.chain.blocks_executed, self.chain.execute_time);
        // This caller comes back for the rest of a run (the deadline
        // below), so a node that does not produce lets the fork database
        // cut the run and the commits of it (`ForkDb::may_slice`). Every
        // block a node receives comes through here, not only blocks of the
        // past: a node that follows live has one block and one commit in
        // hand at a time, and nothing is cut unless two commits or more are
        // owed and half a second has gone. A producer never cuts: it
        // commits what it executes in the call, as before. No other caller
        // of `switch_fork` cuts either.
        self.chain.may_slice = !matches!(
            self.state,
            ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
        );
        self.chain.more_to_execute = false;
        let result = self.switch_fork();
        self.chain.may_slice = false;
        if self.chain.blocks_executed != before.0 {
            self.catch_up_pace = before;
        }
        // A slice of a run was executed and more of it waits: due at once,
        // after whatever else waits for this thread (a signal to stop
        // first of all).
        if std::mem::take(&mut self.chain.more_waits) && result.is_ok() {
            let now = crate::clock::now();
            self.catch_up_waiting = Some((now.checked_sub(CATCH_UP_WAIT).unwrap_or(now), 0));
        }
        result
    }

    /// When blocks that wait are executed whether or not more come.
    pub fn catch_up_deadline(&self) -> Option<std::time::Instant> {
        self.catch_up_waiting
            .map(|(since, _)| since + CATCH_UP_WAIT)
    }

    /// This should be called after the head block is updated
    pub(crate) fn reset_producers(&mut self, head: &BlockInfo) -> ForkResult<()> {
        let producers = self.chain.get_producers();
        if !same_ptr(&Some(producers.0.clone()), &self.active_producers[0])
            || !same_ptr(&producers.1, &self.active_producers[1])
        {
            self.set_producers(producers)?;
            self.on_producer_change();
        }
        // T23
        if self.state == ProducerState::Leader
            && self
                .chain
                .get_block_context()
                .is_none_or(|bc| bc.current.borrow().header.previous != head.blockId)
        {
            if self.production.waits_for_head_time {
                // No block is open: the leader waits for the time of the
                // head that was (`start_leader`), and now for this one's.
                self.production.block_timer = None;
            } else {
                self.stop_leader("Pending block aborted because the head block changed");
            }
            self.start_leader()?;
        }
        Ok(())
    }

    // ---- T23: the consensus() calls of blocknet, in the order the C++
    // mixins run them (bft, then cft, then blocknet) ----

    /// C++ `consensus().on_fork_switch(new_head)`.
    pub(crate) fn consensus_on_fork_switch(&mut self, new_head: &BlockHeader) -> ForkResult<()> {
        self.cft_on_fork_switch(new_head);
        self.blocknet_on_fork_switch(new_head)
    }

    /// C++ `consensus().on_produce_block(state)`.
    pub(crate) fn on_produce_block(
        &mut self,
        state: &psinode_native::fork_db::BlockHeaderState,
    ) -> ForkResult<()> {
        // cft (Base of bft) runs first: `Base::on_produce_block(state)`
        self.cft_on_produce_block(state.block_num())?;
        self.bft_on_produce_block(state)
    }

    /// C++ `consensus().on_accept_block(state)` where the node calls it
    /// itself (`push_boot`). The fork database calls
    /// `bft::on_accept_block` for the blocks it executes.
    pub(crate) fn consensus_on_accept_block(
        &mut self,
        state: &psinode_native::fork_db::BlockHeaderState,
    ) -> ForkResult<()> {
        let Node { chain, bft, .. } = self;
        crate::bft::on_accept_block(chain, bft, state)?;
        self.bft_after_accept_blocks()
    }

    /// This should be called after any operation that might change the head
    /// block.
    pub(crate) fn switch_fork(&mut self) -> ForkResult<()> {
        let committed = self.chain.commit_index();
        let head = {
            let Node { chain, bft, .. } = self;
            chain.async_switch_fork(&mut |chain, state| {
                crate::bft::on_accept_block(chain, bft, state)
            })?
        };
        // T25: what a BFT producer does for each block that was executed
        // (prepare it), now that the fork database is not borrowed.
        self.bft_after_accept_blocks()?;
        if let Some(head) = head {
            log::debug!(target: "consensus", "block {} {}: New head block", head.header.blockNum, hex(&head.blockId));
            self.reset_producers(&head)?;
            // consensus().on_fork_switch: `cft::on_fork_switch` confirms the
            // head to its producer if this node is a CFT follower, then the
            // block distribution.
            self.consensus_on_fork_switch(&head.header)?;
            self.do_gc()?;
        } else if self.chain.commit_index() != committed {
            // Rust only (catch-up): commits of a run that were owed, paid
            // with the head where it was (`ForkDb::try_set_head`). What
            // follows a new head follows them too: the state signatures
            // this node made go out, what is behind the commit point is
            // let go.
            self.do_gc()?;
        }
        Ok(())
    }

    pub(crate) fn do_gc(&mut self) -> ForkResult<()> {
        // T23: the state signatures this node made in `commit` go out
        // before the blocks they are about leave the fork database (the
        // C++ sends them from inside `commit`: `peer_has_block` must still
        // see the block as part of the best chain).
        self.publish_state_signatures()?;
        self.note_term_ahead();
        self.delta_attest_tick();
        for id in self.chain.gc()? {
            // consensus().on_erase_block
            self.bft.confirmations.remove(&id);
        }
        Ok(())
    }

    /// If peer_has_block returns true, then the peer's receipt of the block
    /// happens before its receipt of any message sent after peer_has_block
    /// returns.
    ///
    /// If peer_has_block returns false, then one of the following will
    /// eventually happen:
    /// - The block is not in the best chain
    /// - post_send_block(peer, id)
    pub(crate) fn peer_has_block(&self, peer: PeerId, id: &Checksum256) -> ForkResult<bool> {
        let Some(index) = self.peer_index(peer) else {
            return Ok(false);
        };
        if let ConnectionState::Ready {
            last_sent,
            last_received,
        } = &self.peers[index].state
        {
            let xid = Xid::of(*id);
            if self.chain.in_best_chain(&xid) && xid.num <= last_sent.num {
                return Ok(true);
            }
            return Ok(self.chain.is_ancestor(&xid, last_received)?);
        }
        Ok(false)
    }

    pub(crate) fn recv_state_checksum(
        &mut self,
        _origin: PeerId,
        msg: &StateChecksumMessage,
    ) -> ForkResult<()> {
        self.stats.state_checksums_received += 1;
        if self
            .chain
            .on_state_signature(&msg.blockId, &msg.state, &msg.signature)?
        {
            self.stats.state_checksums_rebroadcast += 1;
            self.multicast_after_block(&msg.blockId, &Message::StateChecksum(msg.clone()))?;
        }
        Ok(())
    }

    // T26: `recv_block_header`, `recv_snapshot_part` and `recv_snapshot_verify`
    // are in snapshot.rs.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_a_packed_header_is_read_where_it_lies() {
        let block = psibase::SignedBlock {
            block: psibase::Block {
                header: BlockHeader {
                    blockNum: 7,
                    time: psibase::BlockTime::from_ticks(0x0102_0304),
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let packed = psio::to_pssz(&block);
        let header = psibase::packed_signed_block_header_bytes(&packed).unwrap();
        assert_eq!(packed_header_time(header), Some(0x0102_0304));
        assert_eq!(packed_header_time(&header[..4 + 39]), None);
    }

    #[test]
    fn exactly_the_bound_ahead_is_not_ahead() {
        assert!(!is_ahead(130, 100));
        assert!(is_ahead(131, 100));
        assert!(!is_ahead(5, 100));
        assert!(!is_ahead(u32::MAX, u64::from(u32::MAX)));
    }
}
