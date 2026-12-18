//! Snapshot transfer between peers (plan T26): the fast-forward and
//! snapshot states of `blocknet.hpp` (`:535-587` the sender, `:1193-1386`
//! the receiver and `adjust_peer_for_snapshot`), and `light_verify` of
//! `cft.hpp:602-624` and `bft.hpp:1636-1669`.
//!
//! The four states are variants of [`ConnectionState`]; what the C++ holds
//! inside them by `unique_ptr` (the `LightHeaderState`, the
//! `SnapshotLoader`, the `SnapshotSender`) is in [`SnapshotStates`], by
//! peer, so that `ConnectionState` stays a plain value.
//!
//! **Sender.** A peer whose committed hello is below this node's block log
//! start (a node that itself started from a snapshot), or a ready peer when
//! this node loads a snapshot, is sent: a `BlockHeaderMessage` for every
//! block that starts, commits or ends a consensus change up to the last
//! signed snapshot, then the snapshot's `service` and `native` rows in
//! `SnapshotPartMessage`s of about a mebibyte, then a
//! `SnapshotVerifyMessage`; then the connection is ready at the snapshot
//! block.
//!
//! **Receiver.** A `BlockHeaderMessage` above the commit index starts
//! *ReceiveFastForward*; a `SnapshotPartMessage` starts *ReceiveSnapshot*;
//! the `SnapshotVerifyMessage` verifies and applies. Any error disconnects
//! the peer (the general rule of `routing_base`), and what was received is
//! dropped with the connection: nothing of an unverified snapshot becomes
//! the node's state.

use crate::blocknet::ConnectionState;
use crate::node::{hex, other, Node};
use psibase::{Block, BlockInfo, BlockNum, BlockSignatureInfo, Checksum256, SignedBlock};
use psinode_native::fork_db::{
    get_block_num, BlockHeaderState, ConsensusAlgorithm, ForkDb, ForkResult, LightHeaderState,
    ProducerSet, SnapshotLoader, SnapshotSender, Xid,
};
use psinode_native::Error;
use psinode_net::{
    BlockConfirm, BlockHeaderMessage, Message, PeerId, SnapshotItem, SnapshotPartMessage,
    SnapshotVerifyMessage,
};
use std::collections::BTreeMap;

/// What the snapshot states of the connections own (C++: inside the
/// `ConnectionState` alternatives).
#[derive(Default)]
pub struct SnapshotStates {
    /// *ReceiveFastForward*: `ConnectionStateReceiveFastForward::state`.
    pub validators: BTreeMap<PeerId, Box<LightHeaderState>>,
    /// *ReceiveSnapshot*: `ConnectionStateReceiveSnapshot::loader`.
    pub loaders: BTreeMap<PeerId, SnapshotLoader>,
    /// *SendSnapshot*: `ConnectionStateSendSnapshot::sender`.
    pub senders: BTreeMap<PeerId, SnapshotSender>,
    /// *ReceiveFastForward*, *ReceiveSnapshot*: when the handler of the
    /// last header, part or verify message of the peer returned, moved on
    /// by the time the node spent in other handlers since
    /// ([`RECEIVE_IDLE`]).
    pub receiving_since: BTreeMap<PeerId, std::time::Instant>,
    pub stats: SnapshotStats,
}

/// How long a peer this node is receiving a snapshot from may send no
/// header and no part (gofractally/psibase#2503). The time is the
/// receiver's idle time: it runs from when the handler of the peer's last
/// header or part returned, and the time the node spends handling
/// messages (applying a snapshot is one handler) is not counted. The
/// node's own sender waits for nothing between headers and parts (each
/// is sent when the write of the one before completes), so a true
/// transfer pauses only as long as one turn of the sender's thread: the
/// one case that can exceed this is a sender that is at that moment
/// applying a snapshot or a delta-set join itself. The receiver then
/// drops the peer and joins again later.
pub const RECEIVE_IDLE: std::time::Duration = std::time::Duration::from_secs(30);
pub const TRANSFER_STOPPED: &str = "the snapshot transfer of this peer stopped";

/// Counters for the status report and the tests.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SnapshotStats {
    pub headers_received: u64,
    pub parts_received: u64,
    pub rows_received: u64,
    pub snapshots_applied: u64,
    pub snapshots_ignored: u64,
    /// The last snapshot applied.
    pub applied: Option<Xid>,
    pub headers_sent: u64,
    pub parts_sent: u64,
    pub rows_sent: u64,
    pub snapshots_sent: u64,
}

impl SnapshotStats {
    /// For the status report.
    pub fn json(&self) -> String {
        format!(
            concat!(
                "{{\"headersReceived\":{},\"partsReceived\":{},\"rowsReceived\":{},",
                "\"applied\":{},\"ignored\":{},\"appliedBlock\":{},",
                "\"headersSent\":{},\"partsSent\":{},\"rowsSent\":{},\"sent\":{}}}"
            ),
            self.headers_received,
            self.parts_received,
            self.rows_received,
            self.snapshots_applied,
            self.snapshots_ignored,
            match &self.applied {
                Some(xid) => format!("{{\"blockNum\":{},\"id\":\"{}\"}}", xid.num, hex(&xid.id)),
                None => "null".to_string(),
            },
            self.headers_sent,
            self.parts_sent,
            self.rows_sent,
            self.snapshots_sent,
        )
    }
}

/// Verifies a `BlockConfirm` of the block of `state` as the consensus does
/// the one a block carries (`verify_irreversible_signature`): `commits` by
/// a quorum of the block's producers and, if a change of the producers is
/// pending at the block, `nextCommits` by a quorum of the set that takes
/// over. For the `finality` part of a producer change record
/// (`LIGHT-RECORDS.md`).
pub fn verify_block_confirm(
    chain: &ForkDb,
    state: &BlockHeaderState,
    aux: &[u8],
) -> Result<(), Error> {
    let commits: BlockConfirm =
        psibase::exact_pssz(aux).map_err(|e| Error::msg(format!("BlockConfirm: {e}")))?;
    if commits.blockNum != state.block_num() {
        return Err(Error::msg("the BlockConfirm is of another block"));
    }
    if state.producers.algorithm != ConsensusAlgorithm::Bft {
        return Err(Error::msg(
            "a BlockConfirm of a block that is not under BFT",
        ));
    }
    crate::bft::verify_msig(
        chain,
        false,
        state.get_prods_auth_revision()?,
        state.block_id(),
        &commits.commits,
        &state.producers,
    )?;
    match (&state.next_producers, &commits.nextCommits) {
        (Some(next), Some(next_commits)) => {
            let revision = next
                .auth_state
                .borrow()
                .as_ref()
                .map(|auth| auth.revision.clone())
                .ok_or_else(|| Error::msg("Auth services not loaded"))?;
            crate::bft::verify_msig(chain, false, revision, state.block_id(), next_commits, next)
        }
        (Some(_), None) => Err(Error::msg("nextCommits required during joint consensus")),
        (None, Some(_)) => Err(Error::msg("Unexpected nextCommits outside joint consensus")),
        (None, None) => Ok(()),
    }
}

/// What a `BlockConfirm` names and how many signatures it lists, read
/// from its bytes without unpacking them: the block's number, the number
/// of `commits`, and of `nextCommits` if they are there.
pub fn confirm_counts(aux: &[u8]) -> Result<(BlockNum, usize, Option<usize>), Error> {
    let text = |e: psio::pssz::PsszError| Error::msg(format!("BlockConfirm: {e}"));
    let view = psio::PsszView::<BlockConfirm>::trusted(aux);
    let num = view.try_field::<0>().map_err(text)?;
    let num = <[u8; 4]>::try_from(num.bytes())
        .map_err(|_| Error::msg("BlockConfirm: no block number"))?;
    let commits = view
        .try_field::<1>()
        .map_err(text)?
        .try_len()
        .map_err(text)?;
    let next = view.try_field::<2>().map_err(text)?;
    let next_commits = if next.try_has_value().map_err(text)? {
        Some(next.unwrap().try_len().map_err(text)?)
    } else {
        None
    };
    Ok((BlockNum::from_le_bytes(num), commits, next_commits))
}

pub fn too_many_signatures(block_num: BlockNum) -> String {
    format!("the consensus data of block {block_num} has more signatures than the producers it is checked against")
}

/// The id of block `num` on the chain that the block of `state` is on:
/// taken from that block's own ancestry, not from the best chain by
/// number (a block on a fork names blocks of its fork). The states the
/// node holds are walked back; below the irreversible block, where it
/// holds none, the chain is one and the id is the chain's at that number.
/// An error if the ancestry cannot be had (a state above the irreversible
/// block is missing on the way; no block the node holds is like that: a
/// block is taken only onto a state it holds).
pub fn ancestor_id(
    chain: &ForkDb,
    state: &BlockHeaderState,
    num: BlockNum,
) -> Result<Checksum256, Error> {
    if num > state.block_num() {
        return Err(Error::msg("blockNum out of range"));
    }
    let mut at = state.clone();
    while at.block_num() > num {
        match chain.get_state(&at.info.header.previous) {
            Some(prev) => at = prev.clone(),
            None if at.block_num() - 1 <= chain.commit_index() => return chain.get_block_id(num),
            None => {
                return Err(Error::msg(format!(
                    "the ancestry of block {} is not held",
                    state.block_num()
                )))
            }
        }
    }
    Ok(*at.block_id())
}

/// THE check of consensus data that is stored under a block's id or that
/// a block carries: exactly a `BlockConfirm`; of a block from `commit_num`
/// to `block_num` (the carrying block's `commitNum` and its own number,
/// both inclusive); with no more signatures than `producers`, and `next`,
/// have producers (looked at before anything is unpacked); signed by
/// `producers`, and by `next` if a change is pending, over `id_of(the
/// number the confirm names)`. Returns that number. Under CFT no data
/// passes.
pub fn verify_block_data(
    chain: &ForkDb,
    commit_num: BlockNum,
    block_num: BlockNum,
    producers: &ProducerSet,
    next: Option<&ProducerSet>,
    id_of: &dyn Fn(BlockNum) -> Result<Checksum256, Error>,
    aux: &[u8],
) -> Result<BlockNum, Error> {
    let (named, commits, next_commits) = confirm_counts(aux)?;
    if !(named >= commit_num && named <= block_num) {
        return Err(Error::msg("blockNum out of range"));
    }
    if producers.algorithm != ConsensusAlgorithm::Bft {
        return Err(Error::msg(
            "a BlockConfirm of a block that is not under BFT",
        ));
    }
    if commits > producers.size() || next_commits.unwrap_or(0) > next.map_or(0, |next| next.size())
    {
        return Err(Error::msg(too_many_signatures(block_num)));
    }
    let commits: BlockConfirm =
        psibase::exact_pssz(aux).map_err(|e| Error::msg(format!("BlockConfirm: {e}")))?;
    let revision = |set: &ProducerSet| {
        set.auth_state
            .borrow()
            .as_ref()
            .map(|auth| auth.revision.clone())
            .ok_or_else(|| Error::msg("Auth services not loaded"))
    };
    let id = id_of(commits.blockNum)?;
    crate::bft::verify_msig(
        chain,
        false,
        revision(producers)?,
        &id,
        &commits.commits,
        producers,
    )?;
    match (next, &commits.nextCommits) {
        (Some(next), Some(next_commits)) => {
            crate::bft::verify_msig(chain, false, revision(next)?, &id, next_commits, next)
        }
        (Some(_), None) => Err(Error::msg("nextCommits required during joint consensus")),
        (None, Some(_)) => Err(Error::msg("Unexpected nextCommits outside joint consensus")),
        (None, None) => Ok(()),
    }?;
    Ok(commits.blockNum)
}

/// [`verify_block_data`] for the data of the block of `state` (what it
/// came with, or the row under its id): the sets are those of that
/// block's own state, and the id of the block named is taken from that
/// block's own ancestry ([`ancestor_id`]).
pub fn verify_block_data_of(
    chain: &ForkDb,
    state: &BlockHeaderState,
    aux: &[u8],
) -> Result<BlockNum, Error> {
    verify_block_data(
        chain,
        state.info.header.commitNum,
        state.block_num(),
        &state.producers,
        state.next_producers.as_deref(),
        &|num| ancestor_id(chain, state, num),
        aux,
    )
}

impl SnapshotStates {
    /// The peer is gone: what it was sending or being sent is dropped.
    pub(crate) fn forget(&mut self, peer: PeerId) {
        self.receiving_since.remove(&peer);
        self.validators.remove(&peer);
        self.loaders.remove(&peer);
        self.senders.remove(&peer);
    }
}

/// C++ `light_verify` of `bft<cft<blocknet>>`: verifies the header that
/// ends joint consensus against the producers the light validator has
/// established, and returns the number of the block it commits.
pub fn light_verify(
    chain: &ForkDb,
    state: &LightHeaderState,
    info: &BlockInfo,
    block: &SignedBlock,
) -> Result<BlockNum, Error> {
    let auth_revision = || {
        state
            .producers
            .auth_state
            .borrow()
            .as_ref()
            .map(|auth| auth.revision.clone())
            .ok_or_else(|| Error::msg("Auth services not loaded"))
    };
    match state.producers.algorithm {
        // bft.hpp:1636-1669
        ConsensusAlgorithm::Bft => {
            let Some(aux) = &block.auxConsensusData else {
                return Err(Error::msg("Consensus data missing for producer change"));
            };
            let commits: BlockConfirm =
                psibase::exact_pssz(aux).map_err(|e| Error::msg(format!("BlockConfirm: {e}")))?;
            // (the range a block's data is held to as it arrives:
            // `validate_aux_consensus_data`)
            if !(commits.blockNum >= info.header.commitNum
                && commits.blockNum <= info.header.blockNum)
            {
                return Err(Error::msg("blockNum out of range"));
            }
            // (C++: the last pending block with that number.)
            let Some(committed) = state
                .pending_blocks
                .iter()
                .rev()
                .find(|xid| xid.num == commits.blockNum)
            else {
                return Err(Error::msg("Missing committed block"));
            };
            crate::bft::verify_msig(
                chain,
                false,
                auth_revision()?,
                &committed.id,
                &commits.commits,
                &state.producers,
            )?;
            let Some(next_producers) = &state.next_producers else {
                return Err(Error::msg("nextProducers required during joing consensus"));
            };
            let Some(next_commits) = &commits.nextCommits else {
                return Err(Error::msg("nextCommits required during joint consensus"));
            };
            let next_revision = next_producers
                .auth_state
                .borrow()
                .as_ref()
                .map(|auth| auth.revision.clone())
                .ok_or_else(|| Error::msg("Auth services not loaded"))?;
            crate::bft::verify_msig(
                chain,
                false,
                next_revision,
                &committed.id,
                next_commits,
                next_producers,
            )?;
            Ok(commits.blockNum)
        }
        // cft.hpp:602-624
        ConsensusAlgorithm::Cft => {
            if state.producers.size() != 0 {
                let Some(claim) = state.producers.get_claim(info.header.producer) else {
                    return Err(Error::msg(format!(
                        "{} is not a producer at block {}",
                        info.header.producer,
                        hex(&info.blockId)
                    )));
                };
                chain.verify_revision(
                    auth_revision()?,
                    &BlockSignatureInfo::new(&info.blockId).data,
                    &claim,
                    &block.signature,
                )?;
            }
            Ok(info.header.commitNum)
        }
    }
}

impl Node {
    fn set_state(&mut self, peer: PeerId, state: ConnectionState) {
        if let Some(index) = self.peer_index(peer) {
            self.peers[index].state = state;
        }
    }

    fn peer_state(&self, peer: PeerId) -> Option<ConnectionState> {
        self.peer_index(peer)
            .map(|index| self.peers[index].state.clone())
    }

    fn peer_sending(&self, peer: PeerId) -> bool {
        self.peer_index(peer)
            .is_some_and(|index| self.peers[index].sending)
    }

    fn set_sending(&mut self, peer: PeerId) {
        if let Some(index) = self.peer_index(peer) {
            self.peers[index].sending = true;
        }
    }

    // ---- the sender (blocknet.hpp:535-587) ----

    /// C++ `recv(HelloRequest)`, the branch "Sending snapshot because the
    /// block log is truncated and the peer is too far behind".
    pub(crate) fn start_send_fast_forward(
        &mut self,
        peer: PeerId,
        block_num: BlockNum,
    ) -> ForkResult<()> {
        log::info!(target: "consensus", "Sending snapshot because the block log is truncated and the peer is too far behind");
        self.set_state(peer, ConnectionState::SendFastForward { block_num });
        if !self.peer_sending(peer) {
            self.async_send_next(peer)?;
        }
        Ok(())
    }

    /// C++ `async_send_next(connection, ConnectionStateSendFastForward&)`.
    pub(crate) fn async_send_next_fast_forward(
        &mut self,
        peer: PeerId,
        block_num: BlockNum,
    ) -> ForkResult<()> {
        let snapshot_id = self.chain.get_last_snapshot_id()?;
        log::debug!(target: "consensus", "Last snapshot: {}", hex(&snapshot_id));
        let header_num = self
            .chain
            .get_next_light_header_num(block_num, &snapshot_id)?;
        match header_num {
            Some(header_num) if header_num <= get_block_num(&snapshot_id) => {
                // Lookup block and discard transactions
                let Some(stored) = self.chain.get_block_by_num(header_num)? else {
                    return Err(other(format!("Missing block header {header_num}")));
                };
                let header = SignedBlock {
                    block: Block::header_only(stored.block.block.header.clone()),
                    signature: stored.block.signature.clone(),
                    auxConsensusData: stored.block.auxConsensusData.clone(),
                };
                self.set_state(
                    peer,
                    ConnectionState::SendFastForward {
                        block_num: header_num,
                    },
                );
                let message = Message::BlockHeader(BlockHeaderMessage {
                    block: psio::pssz::Nested::unchecked(psio::to_pssz(&header)),
                });
                self.async_send_notify(peer, &message);
                self.snapshot.stats.headers_sent += 1;
                self.set_sending(peer);
                Ok(())
            }
            _ => {
                let sender = self.chain.send_snapshot(&snapshot_id)?;
                self.snapshot.senders.insert(peer, sender);
                self.set_state(
                    peer,
                    ConnectionState::SendSnapshot {
                        block_id: snapshot_id,
                    },
                );
                self.async_send_next(peer)
            }
        }
    }

    /// C++ `async_send_next(connection, ConnectionStateSendSnapshot&)`.
    pub(crate) fn async_send_next_snapshot(
        &mut self,
        peer: PeerId,
        block_id: Checksum256,
    ) -> ForkResult<()> {
        let Some(sender) = self.snapshot.senders.get_mut(&peer) else {
            return Err(other("the snapshot sender of the peer is missing"));
        };
        if let Some(part) = sender.next()? {
            self.snapshot.stats.parts_sent += 1;
            self.snapshot.stats.rows_sent += part.rows.len() as u64;
            let message = Message::SnapshotPart(SnapshotPartMessage {
                blockId: block_id,
                db: part.db as u32,
                lowKey: part.low,
                highKey: part.high,
                rows: part
                    .rows
                    .into_iter()
                    .map(|(key, value)| SnapshotItem { key, value })
                    .collect(),
            });
            self.async_send_notify(peer, &message);
            self.set_sending(peer);
        } else {
            self.snapshot.senders.remove(&peer);
            let row = self.chain.get_snapshot_info(&block_id)?;
            let id = Xid::of(block_id);
            // (C++ dereferences `row.state`.)
            let Some(state) = row.state else {
                return Err(other("the snapshot has no state checksum"));
            };
            self.set_state(
                peer,
                ConnectionState::Ready {
                    last_sent: id,
                    last_received: id,
                },
            );
            let message = Message::SnapshotVerify(SnapshotVerifyMessage {
                blockId: row.id,
                hash: state.state,
                signatures: state.signatures,
            });
            self.async_send_notify(peer, &message);
            self.snapshot.stats.snapshots_sent += 1;
            // (Rust only.)
            log::info!(target: "consensus", "block {} {}: Sent snapshot to peer {peer}", id.num, hex(&id.id));
            self.set_sending(peer);
        }
        Ok(())
    }

    // ---- the receiver (blocknet.hpp:1193-1386) ----

    fn start_receive_fast_forward(&mut self, peer: PeerId, num: BlockNum) -> ForkResult<()> {
        match self.peer_state(peer) {
            None => {}
            Some(ConnectionState::ReceiveSnapshot { block_id }) => {
                if num > get_block_num(&block_id) {
                    log::info!(target: "consensus", "Receiving snapshot from peer");
                    let validator = self
                        .snapshot
                        .loaders
                        .remove(&peer)
                        .and_then(|loader| loader.validator)
                        .ok_or_else(|| other("the snapshot loader of the peer is missing"))?;
                    self.snapshot.validators.insert(peer, validator);
                    self.set_state(peer, ConnectionState::ReceiveFastForward);
                }
            }
            Some(ConnectionState::ReceiveFastForward) => {}
            Some(_) if num > self.chain.commit_index() => {
                log::info!(target: "consensus", "Receiving snapshot from peer");
                let validator = Box::new(self.chain.light_validate()?);
                // (A send in progress on this connection ends with its
                // write, as in the C++: `async_send_next` has nothing to do
                // in this state.)
                self.snapshot.senders.remove(&peer);
                self.snapshot.validators.insert(peer, validator);
                self.set_state(peer, ConnectionState::ReceiveFastForward);
            }
            Some(_) => {}
        }
        Ok(())
    }

    fn start_receive_snapshot(&mut self, peer: PeerId, block_id: &Checksum256) -> ForkResult<()> {
        // Note: there might not be any block headers if the block producers
        // haven't changed, so we might receive a SnapshotPartMessage
        // immediately.
        self.start_receive_fast_forward(peer, get_block_num(block_id))?;
        if let Some(ConnectionState::ReceiveFastForward) = self.peer_state(peer) {
            let validator = self
                .snapshot
                .validators
                .remove(&peer)
                .ok_or_else(|| other("the light header state of the peer is missing"))?;
            let loader = self.chain.start_snapshot(validator, block_id);
            self.snapshot.loaders.insert(peer, loader);
            self.set_state(
                peer,
                ConnectionState::ReceiveSnapshot {
                    block_id: *block_id,
                },
            );
        }
        Ok(())
    }

    /// The handler of a header, a part or the verify message of `peer`
    /// returns: the peer's idle time starts again if the node is still
    /// receiving from it.
    fn note_receiving(&mut self, peer: PeerId) {
        match self.peer_state(peer) {
            Some(ConnectionState::ReceiveFastForward | ConnectionState::ReceiveSnapshot { .. }) => {
                self.snapshot
                    .receiving_since
                    .insert(peer, crate::clock::now());
            }
            _ => {
                self.snapshot.receiving_since.remove(&peer);
            }
        }
    }

    /// The time a handler of the node took is not idle time of a peer
    /// (`Node::recv`).
    pub(crate) fn receiving_not_idle_for(&mut self, took: std::time::Duration) {
        for since in self.snapshot.receiving_since.values_mut() {
            *since += took;
        }
    }

    pub fn receive_idle_deadline(&self) -> Option<std::time::Instant> {
        self.snapshot
            .receiving_since
            .values()
            .min()
            .map(|since| *since + RECEIVE_IDLE)
    }

    /// [`Node::on_deadline`] for this timer alone (tests).
    pub fn receive_idle_on_deadline_for_test(&mut self) {
        self.receive_idle_on_deadline()
    }

    /// Drops every peer whose transfer has stopped ([`RECEIVE_IDLE`]).
    pub(crate) fn receive_idle_on_deadline(&mut self) {
        let now = crate::clock::now();
        let stopped: Vec<PeerId> = self
            .snapshot
            .receiving_since
            .iter()
            .filter(|(_, since)| **since + RECEIVE_IDLE <= now)
            .map(|(peer, _)| *peer)
            .collect();
        for peer in stopped {
            log::warn!(target: "p2p", "[peer {peer}] {TRANSFER_STOPPED}");
            self.stats.peers_disconnected_for_error += 1;
            self.stats.last_peer_error = Some(TRANSFER_STOPPED.to_string());
            self.snapshot.receiving_since.remove(&peer);
            self.disconnect_peer(peer);
        }
    }

    pub(crate) fn recv_block_header(
        &mut self,
        origin: PeerId,
        msg: &BlockHeaderMessage,
    ) -> ForkResult<()> {
        let result = self.recv_block_header_now(origin, msg);
        self.note_receiving(origin);
        result
    }

    fn recv_block_header_now(
        &mut self,
        origin: PeerId,
        msg: &BlockHeaderMessage,
    ) -> ForkResult<()> {
        let block: SignedBlock = psibase::exact_pssz(msg.block.bytes())
            .map_err(|e| other(format!("block header: {e}")))?;
        self.start_receive_fast_forward(origin, block.block.header.blockNum)?;
        if let Some(ConnectionState::ReceiveFastForward) = self.peer_state(origin) {
            // A header on the way to a snapshot is not held: while it is
            // dated ahead of this node's clock the transfer is refused
            // (the block the snapshot lands on is no earlier), and
            // offered again when the peer connects again
            // (gofractally/psibase#2591).
            if Node::dated_ahead(block.block.header.time) {
                return Err(other(format!(
                    "block header {}: {}",
                    block.block.header.blockNum,
                    crate::blocknet::FUTURE_BLOCK_REFUSED
                )));
            }
            let Node {
                chain, snapshot, ..
            } = self;
            let state = snapshot
                .validators
                .get_mut(&origin)
                .ok_or_else(|| other("the light header state of the peer is missing"))?;
            chain.push_light_header(state, &block, msg.block.bytes(), &mut light_verify)?;
            snapshot.stats.headers_received += 1;
        }
        Ok(())
    }

    pub(crate) fn recv_snapshot_part(
        &mut self,
        origin: PeerId,
        msg: &SnapshotPartMessage,
    ) -> ForkResult<()> {
        let result = self.recv_snapshot_part_now(origin, msg);
        self.note_receiving(origin);
        result
    }

    fn recv_snapshot_part_now(
        &mut self,
        origin: PeerId,
        msg: &SnapshotPartMessage,
    ) -> ForkResult<()> {
        self.start_receive_snapshot(origin, &msg.blockId)?;
        if let Some(ConnectionState::ReceiveSnapshot { block_id }) = self.peer_state(origin) {
            if msg.blockId != block_id {
                return Err(other("Unexpected snapshot blockId"));
            }
            let Node {
                chain, snapshot, ..
            } = self;
            let loader = snapshot
                .loaders
                .get_mut(&origin)
                .ok_or_else(|| other("the snapshot loader of the peer is missing"))?;
            chain.add_to_snapshot(
                loader,
                msg.db,
                msg.lowKey.clone(),
                msg.highKey.clone(),
                msg.rows
                    .iter()
                    .map(|row| (row.key.as_slice(), row.value.as_slice())),
            )?;
            snapshot.stats.parts_received += 1;
            snapshot.stats.rows_received += msg.rows.len() as u64;
        }
        Ok(())
    }

    /// C++ the six `adjust_peer_for_snapshot` overloads: this node's chain
    /// jumped from `from` to the snapshot block `to`.
    fn adjust_peer_for_snapshot(&mut self, peer: PeerId, from: &Xid, to: &Xid) -> ForkResult<()> {
        let Some(index) = self.peer_index(peer) else {
            return Ok(());
        };
        let fast_forward = |node: &mut Node, block_num: BlockNum| -> ForkResult<()> {
            node.snapshot.forget(peer);
            node.set_state(peer, ConnectionState::SendFastForward { block_num });
            if !node.peer_sending(peer) {
                node.async_send_next(peer)?;
            }
            Ok(())
        };
        match self.peers[index].state.clone() {
            ConnectionState::Start {
                mut hello,
                hello_sent,
                common,
            } => {
                if !hello.committed {
                    hello.xid = psinode_net::ExtendedBlockId {
                        _id: to.id,
                        _num: to.num,
                    };
                    self.peers[index].state = ConnectionState::Start {
                        hello,
                        hello_sent,
                        common,
                    };
                }
                Ok(())
            }
            // Nothing to do. We'll just keep sending headers until we reach
            // the new snapshot.
            ConnectionState::SendFastForward { .. } => Ok(()),
            ConnectionState::SendSnapshot { block_id } => {
                // If we're sending a snapshot that is behind the one we
                // loaded, switch back to sending block headers.
                if to.num > get_block_num(&block_id) {
                    self.snapshot.forget(peer);
                    self.set_state(
                        peer,
                        ConnectionState::SendFastForward {
                            block_num: get_block_num(&block_id),
                        },
                    );
                }
                Ok(())
            }
            ConnectionState::ReceiveFastForward => {
                let prev_block_num = self
                    .snapshot
                    .validators
                    .get(&peer)
                    .map(|state| state.prev_block_num)
                    .ok_or_else(|| other("the light header state of the peer is missing"))?;
                if prev_block_num < to.num {
                    fast_forward(self, prev_block_num)?;
                }
                Ok(())
            }
            ConnectionState::ReceiveSnapshot { block_id } => {
                if to.num > get_block_num(&block_id) {
                    fast_forward(self, get_block_num(&block_id))?;
                }
                Ok(())
            }
            ConnectionState::Ready { last_sent, .. } => {
                if last_sent != *to {
                    fast_forward(self, from.num)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn recv_snapshot_verify(
        &mut self,
        origin: PeerId,
        msg: &SnapshotVerifyMessage,
    ) -> ForkResult<()> {
        // (the time is stopped here, before the snapshot is applied)
        self.snapshot.receiving_since.remove(&origin);
        let result = self.recv_snapshot_verify_now(origin, msg);
        if result.is_ok() {
            self.note_receiving(origin);
        }
        result
    }

    fn recv_snapshot_verify_now(
        &mut self,
        origin: PeerId,
        msg: &SnapshotVerifyMessage,
    ) -> ForkResult<()> {
        let Some(ConnectionState::ReceiveSnapshot { block_id }) = self.peer_state(origin) else {
            if get_block_num(&msg.blockId) > self.chain.commit_index() {
                log::warn!(target: "consensus", "Unexpected snapshot ignored");
            } else {
                log::info!(target: "consensus", "Ignoring snapshot because it is in the past");
            }
            return Ok(());
        };
        if msg.blockId != block_id {
            return Err(other("Unexpected snapshot blockId"));
        }
        // Check whether the snapshot should be loaded
        if get_block_num(&msg.blockId) <= self.chain.commit_index() {
            log::info!(target: "consensus", "Ignoring snapshot because it is in the past");
            let id = Xid::of(msg.blockId);
            self.snapshot.forget(origin);
            self.snapshot.stats.snapshots_ignored += 1;
            self.set_state(
                origin,
                ConnectionState::Ready {
                    last_sent: id,
                    last_received: id,
                },
            );
            if !self.peer_sending(origin) {
                self.async_send_next(origin)?;
            }
            return Ok(());
        } else if let Some(existing) = self.chain.get_state(&msg.blockId).map(|state| state.xid()) {
            // We already have an existing state for the snapshot
            log::info!(target: "consensus", "Ignoring snapshot because its state is already known");
            let last_sent = self.chain.get_common_ancestor(&existing)?;
            self.snapshot.forget(origin);
            self.snapshot.stats.snapshots_ignored += 1;
            self.set_state(
                origin,
                ConnectionState::Ready {
                    last_sent,
                    last_received: existing,
                },
            );
            if !self.peer_sending(origin) {
                self.async_send_next(origin)?;
            }
            return Ok(());
        }

        let old_commit = {
            let id = self.chain.get_block_id(self.chain.commit_index())?;
            self.chain
                .get_state(&id)
                .map(|state| state.xid())
                .ok_or_else(|| other("the committed block has no state"))?
        };

        // The snapshot moves the head and the irreversible mark to its
        // block without that block coming through the door of a block
        // (`blocknet::recv_packed_block`): while that block is dated ahead
        // of this node's clock the snapshot is refused, not held
        // (gofractally/psibase#2591). The time is read from the rows as
        // they came, before they are verified: rows that say another
        // time than the signed state has do not pass the checksum below.
        if let Some(time) = self
            .snapshot
            .loaders
            .get(&origin)
            .and_then(|loader| self.chain.snapshot_head_time(loader))
        {
            if Node::dated_ahead(time) {
                return Err(other(format!(
                    "snapshot of block {}: {}",
                    get_block_num(&msg.blockId),
                    crate::blocknet::FUTURE_BLOCK_REFUSED
                )));
            }
        }
        // (C++: the loader is moved out of the state; if applying throws,
        // the peer is disconnected and the state goes with it.)
        let loader = self
            .snapshot
            .loaders
            .remove(&origin)
            .ok_or_else(|| other("the snapshot loader of the peer is missing"))?;
        if let Some(head) = self
            .chain
            .apply_snapshot(loader, &msg.hash, &msg.signatures)?
        {
            let head_info = self
                .chain
                .get_state(&head)
                .map(|state| state.info.clone())
                .ok_or_else(|| other("the snapshot block has no state"))?;
            let id = Xid::of(head);
            self.set_state(
                origin,
                ConnectionState::Ready {
                    last_sent: id,
                    last_received: id,
                },
            );
            self.snapshot.stats.snapshots_applied += 1;
            self.snapshot.stats.applied = Some(id);
            // (Rust only: one line that says what was loaded.)
            log::info!(target: "consensus", "block {} {}: Loaded snapshot from peer {origin}: {} headers, {} parts, {} rows so far",
                head_info.header.blockNum, hex(&head_info.blockId),
                self.snapshot.stats.headers_received, self.snapshot.stats.parts_received, self.snapshot.stats.rows_received);
            log::debug!(target: "consensus", "block {} {}: New head block", head_info.header.blockNum, hex(&head_info.blockId));
            self.reset_producers(&head_info)?;

            // Propagate the snapshot to all peers
            let ids: Vec<PeerId> = self.peers.iter().map(|p| p.id).collect();
            for peer in ids {
                self.adjust_peer_for_snapshot(peer, &old_commit, &id)?;
            }
            //
            self.do_gc()?;
            self.switch_fork()?;
        } else {
            self.snapshot.stats.snapshots_ignored += 1;
            log::info!(target: "consensus", "Snapshot ignored");
        }
        Ok(())
    }
}
