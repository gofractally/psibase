//! C++ `libraries/net/include/psibase/bft.hpp`: everything that decides
//! which block is the head and which is irreversible, and (plan T25) what a
//! producer does: prepare, commit, view changes and their timers,
//! leadership.
//!
//! Ported: `set_producers`; the leader rule and the irreversibility proof
//! of a block (`on_accept_block_header`, `validate_aux_consensus_data`,
//! `verifyIrreversibleSignature`, `verifyMsig`); the prepare and commit
//! bookkeeping (`confirm`, `on_prepare`, `on_commit`, `save_commit_data`,
//! `verify_commit`); views (`set_producer_view`, `compare_view_change`,
//! `check_view_change_threshold`, `set_view`, `set_root`,
//! `get_subtree_from_leader`, `validate_view_change`); `on_accept_block`;
//! `post_send_block`; `send_all_view_changes`; the four message handlers.
//!
//! The producer's side (plan T25): `do_prepare`, `do_commit`,
//! `can_prepare`, `can_commit`, `is_forbidden_fork`, `sync_current_term`,
//! `make_view_change`, `is_view_outdated`, `on_key_update`, the view-change
//! timer (`start_timer`, `increase_view`) and the 30 s retry of a view
//! change that could not be signed, becoming and ceasing to be leader
//! (`set_producer_view`), `load_prepares`, `makeBlockData`,
//! `on_produce_block`.
//!
//! One difference in order from the C++: `on_accept_block` is called by the
//! fork database while it executes a fork, and the C++ prepares each block
//! there, before the next one is executed. Here the fork database is
//! borrowed at that point, so the blocks are noted
//! (`BftState::accepted`) and prepared when the fork switch returns
//! ([`Node::bft_after_accept_blocks`]): the same prepares, after the last
//! block of the fork instead of between its blocks.
//!
//! **What a BFT producer keeps on disk to prevent equivocation**
//! (`consensus_record.rs`, as the C++ `ConsensusRecord.hpp`): the view it
//! has announced (`current_term`), `best_confirm` (the best block this
//! node prepared or committed, which `is_forbidden_fork` consults) and
//! `best_prepared` with its prepares (what its view changes name). Each is
//! recorded before the message that makes the promise is signed
//! (`save_consensus_record` in `sync_current_term`, `do_prepare`,
//! `do_commit`) and read back when the node starts.

use crate::blocknet::ProducerState;
use crate::cft::producers_text;
use crate::node::{other, producer_set_eq, same_ptr, Node};
use psibase::{AccountNumber, Checksum256, Claim, TermNum};
use psinode_native::fork_db::{
    get_block_num, order_to_xid, BlockHeaderState, BlockOrder, ConsensusAlgorithm, ForkDb, ForkError,
    ForkResult, ProducerSet,
};
use psinode_native::db::ConstRevisionPtr;
use psinode_native::Error;
use psinode_net::{
    BlockConfirm, CommitMessage, Message, PeerId, PrepareMessage, ProducerConfirm,
    RequestViewMessage, SignedMessage, ViewChangeMessage,
};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ConfirmResult {
    Unconfirmed,
    Confirmed,
    Duplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmType {
    Prepare = 0,
    Commit = 1,
}

/// C++ `block_confirm_data`: who of one producer set has prepared and who
/// has committed a block.
#[derive(Debug, Clone)]
struct BlockConfirmData {
    confirms: [Vec<bool>; 2],
}

impl BlockConfirmData {
    fn new(prods: &Option<Rc<ProducerSet>>) -> BlockConfirmData {
        let n = prods.as_ref().map_or(0, |p| p.size());
        BlockConfirmData {
            confirms: [vec![false; n], vec![false; n]],
        }
    }
    fn count(&self, type_: ConfirmType) -> usize {
        self.confirms[type_ as usize].iter().filter(|b| **b).count()
    }
    fn confirm(&mut self, idx: Option<usize>, type_: ConfirmType, threshold: usize) -> ConfirmResult {
        if let Some(idx) = idx {
            if !self.confirms[type_ as usize][idx] {
                self.confirms[type_ as usize][idx] = true;
                let count = self.count(type_);
                return match count.cmp(&threshold) {
                    std::cmp::Ordering::Equal => ConfirmResult::Confirmed,
                    std::cmp::Ordering::Greater => ConfirmResult::Duplicate,
                    std::cmp::Ordering::Less => ConfirmResult::Unconfirmed,
                };
            }
        }
        self.confirmed(type_, threshold)
    }
    fn confirmed(&self, type_: ConfirmType, threshold: usize) -> ConfirmResult {
        if self.count(type_) >= threshold {
            ConfirmResult::Duplicate
        } else {
            ConfirmResult::Unconfirmed
        }
    }
}

/// C++ `basic_bft_consensus::block_info`.
#[derive(Clone)]
pub struct BlockConfirmations {
    confirmations: [BlockConfirmData; 2],
    producers: [Option<Rc<ProducerSet>>; 2],
    pub prepares: Vec<SignedMessage<PrepareMessage>>,
    pub commits: Vec<SignedMessage<CommitMessage>>,
    pub committed_by_block: bool,
}

impl BlockConfirmations {
    fn new(p0: Option<Rc<ProducerSet>>, p1: Option<Rc<ProducerSet>>) -> BlockConfirmations {
        BlockConfirmations {
            confirmations: [BlockConfirmData::new(&p0), BlockConfirmData::new(&p1)],
            producers: [p0, p1],
            prepares: Vec::new(),
            commits: Vec::new(),
            committed_by_block: false,
        }
    }

    /// Whether a producer's confirmation is new to either group.
    fn is_new(&self, idx0: Option<usize>, idx1: Option<usize>, type_: ConfirmType) -> bool {
        idx0.is_some_and(|i| !self.confirmations[0].confirms[type_ as usize][i])
            || idx1.is_some_and(|i| !self.confirmations[1].confirms[type_ as usize][i])
    }

    /// Returns true when this confirmation is the one that reaches the
    /// threshold. In joint consensus group 0 always counts; group 1 counts
    /// for commits always, for prepares only if it is BFT.
    fn confirm(&mut self, idx0: Option<usize>, idx1: Option<usize>, type_: ConfirmType) -> bool {
        let threshold0 = self.producers[0].as_ref().map_or(0, |p| p.threshold());
        let mut result = self.confirmations[0].confirm(idx0, type_, threshold0);
        if let Some(p1) = &self.producers[1] {
            if p1.algorithm == ConsensusAlgorithm::Bft || type_ == ConfirmType::Commit {
                result = result.min(self.confirmations[1].confirm(idx1, type_, p1.threshold()));
            } else if let Some(idx1) = idx1 {
                // The prepares of a CFT group are not counted, but the
                // message is now known. Without this `is_new` finds it new
                // every time it arrives, it is stored again, and
                // `make_view_change` lists the producer once per copy.
                self.confirmations[1].confirms[type_ as usize][idx1] = true;
            }
        }
        result == ConfirmResult::Confirmed
    }

    fn confirmed(&self, type_: ConfirmType) -> bool {
        let threshold0 = self.producers[0].as_ref().map_or(0, |p| p.threshold());
        let mut result = self.confirmations[0].confirmed(type_, threshold0);
        if let Some(p1) = &self.producers[1] {
            if p1.algorithm == ConsensusAlgorithm::Bft || type_ == ConfirmType::Commit {
                result = result.min(self.confirmations[1].confirmed(type_, p1.threshold()));
            }
        }
        result != ConfirmResult::Unconfirmed
    }
}

/// C++ `view_info`: the highest term a producer is known to be in and its
/// best view change.
#[derive(Debug, Clone, Default)]
pub struct ViewInfo {
    pub term: TermNum,
    pub best_message: Option<(SignedMessage<ViewChangeMessage>, ViewChangeMessage)>,
}

pub struct BftState {
    pub confirmations: BTreeMap<Checksum256, BlockConfirmations>,
    pub producer_views: [Vec<ViewInfo>; 2],
    /// Blocks that are referenced by view change messages. When such a
    /// block is received, it requires the subtree to be re-evaluated
    pub pending_blocks: Vec<Checksum256>,
    pub best_prepared: BlockOrder,
    /// The best block this node itself prepared or committed.
    pub best_confirm: BlockOrder,
    /// C++ `_ready_term`, initially `-1`.
    pub ready_term: TermNum,
    // ---- T25 ----
    /// C++ `_new_term_timer`: when it expires, and the term it was started
    /// in.
    pub new_term_timer: Option<(std::time::Instant, TermNum)>,
    /// C++ `_timeout`, 10 s; times 1.5 each time the timer expires without
    /// a block committed in the term.
    pub timeout: std::time::Duration,
    /// C++ `_sync_term_timer`.
    pub sync_term_timer: Option<std::time::Instant>,
    /// Blocks the fork database executed, for `bft_after_accept_blocks`.
    pub accepted: Vec<Checksum256>,
}

impl Default for BftState {
    fn default() -> BftState {
        BftState {
            confirmations: BTreeMap::new(),
            producer_views: [Vec::new(), Vec::new()],
            pending_blocks: Vec::new(),
            best_prepared: (0, 0, Checksum256::default()),
            best_confirm: (0, 0, Checksum256::default()),
            ready_term: TermNum::MAX,
            new_term_timer: None,
            timeout: std::time::Duration::from_secs(10),
            sync_term_timer: None,
            accepted: Vec::new(),
        }
    }
}

fn is_committed(bft: &BftState, state: &BlockHeaderState) -> bool {
    bft.confirmations
        .get(state.block_id())
        .is_some_and(|c| c.confirmed(ConfirmType::Commit) || c.committed_by_block)
}

/// C++ `bft::on_accept_block` over `cft::on_accept_block`: what the fork
/// database calls for each block it has executed. A producer also prepares
/// the block: [`Node::bft_after_accept_blocks`].
pub(crate) fn on_accept_block(chain: &mut ForkDb, bft: &mut BftState, state: &BlockHeaderState) -> ForkResult<()> {
    bft.accepted.push(*state.block_id());
    // cft
    if state.producers.algorithm == ConsensusAlgorithm::Cft {
        chain.commit(state.info.header.commitNum)?;
    }
    // bft
    if state.producers.algorithm == ConsensusAlgorithm::Bft {
        if state.single_producer() {
            chain.commit(state.info.header.commitNum)?;
            if state.order() > bft.best_prepared {
                bft.best_prepared = state.order();
            }
        }
        // When a block outside the current best chain is committed, we
        // can't commit it immediately, because the best committed block
        // is tracked by blockNum rather than blockId. Commit it here instead.
        if is_committed(bft, state) {
            chain.commit(state.block_num())?;
        }
    }
    Ok(())
}

/// C++ `is_leader(producers, term, prod)`: the leader of a term is the
/// producer at index `term % n` in account order.
pub fn is_leader_of(producers: &ProducerSet, term: TermNum, prod: AccountNumber) -> bool {
    let num_producers = producers.size();
    match producers.get_index(prod) {
        Some(idx) => idx == term as usize % num_producers,
        None => num_producers == 0,
    }
}

impl Node {
    /// C++ `consensus().set_producers`: `bft`, which hands a set that is
    /// not BFT to `cft`.
    pub(crate) fn set_producers(&mut self, prods: (Rc<ProducerSet>, Option<Rc<ProducerSet>>)) -> ForkResult<()> {
        // What this producer promised before the process was restarted, or
        // under the name it has just been given (C++: `load_producers` and
        // `set_producer_id`, both right before `set_producers`, which can
        // already send a view change).
        self.load_consensus_record()?;
        if prods.0.algorithm != ConsensusAlgorithm::Bft {
            self.bft.new_term_timer = None;
            self.bft.producer_views[0].clear();
            self.bft.producer_views[1].clear();
            return self.cft_set_producers(prods);
        }
        let start_bft = self.active_producers[0]
            .as_ref()
            .is_none_or(|p| p.algorithm != ConsensusAlgorithm::Bft);
        if start_bft {
            log::info!(target: "consensus", "Switching consensus: BFT");
            // Base::cancel()
            self.cft_cancel();
            if self.state == ProducerState::Candidate {
                self.state = ProducerState::Follower;
            }
        }
        let new_producers = self.active_producers[0]
            .as_ref()
            .is_none_or(|p| !producer_set_eq(p, &prods.0));
        let mut need_view_sync = false;
        if start_bft || new_producers {
            self.bft.producer_views[0] = vec![ViewInfo::default(); prods.0.size()];
            need_view_sync = true;
        }
        // (As the C++: the second view vector is reset when the pending set
        // is new, and when it *equals* the old one. See NOTES.md, "In the
        // C++".)
        let reset_second = match (&self.active_producers[1], &prods.1) {
            (None, Some(_)) => true,
            (Some(old), Some(new)) => producer_set_eq(old, new),
            _ => false,
        };
        if let (true, Some(second)) = (reset_second, &prods.1) {
            self.bft.producer_views[1] = vec![ViewInfo::default(); second.size()];
            need_view_sync = true;
        } else if prods.1.is_none() {
            self.bft.producer_views[1].clear();
        }
        if new_producers || !same_ptr(&self.active_producers[1], &prods.1) {
            log::info!(target: "consensus", "Active producers: {}", producers_text(&prods.0, &prods.1));
        }
        self.active_producers = [Some(prods.0), prods.1];
        if self.is_producer(self.self_) {
            if self.state == ProducerState::Nonvoting || self.state == ProducerState::Unknown {
                log::info!(target: "consensus", "Node is active producer");
                self.state = ProducerState::Follower;
                self.maybe_start_timer();
                // If we became a producer due to renaming ourselves, instead
                // of because the producer set changed, this might not have
                // been set previously.
                need_view_sync = true;
            } else if start_bft {
                self.maybe_start_timer();
            }
        } else if self.state != ProducerState::Shutdown {
            if self.state != ProducerState::Nonvoting {
                log::info!(target: "consensus", "Node is non-voting");
                self.bft.new_term_timer = None;
                self.stop_leader("Stopping block production");
                self.drop_deferred_transactions();
            }
            self.state = ProducerState::Nonvoting;
        }
        if need_view_sync {
            self.sync_current_term()?;
            self.multicast(&Message::RequestView(RequestViewMessage {}));
        }
        Ok(())
    }

    fn get_leader_index(&self, term: TermNum) -> usize {
        match self.active_producers[0].as_ref().map_or(0, |p| p.size()) {
            0 => 0,
            n => term as usize % n,
        }
    }

    /// C++ `verifyMsig<M>`: a threshold of `confirms`, each the signature
    /// of the message `M{id, producer, claim}` rebuilt here.
    fn verify_msig(
        &self,
        prepare: bool,
        revision: ConstRevisionPtr,
        id: &Checksum256,
        confirms: &[ProducerConfirm],
        prods: &ProducerSet,
    ) -> Result<(), Error> {
        verify_msig(&self.chain, prepare, revision, id, confirms, prods)
    }
}

/// `verifyMsig` on a chain alone: `light_verify` (snapshot.rs, T26) runs
/// while the fork database is borrowed.
pub(crate) fn verify_msig(
    chain: &ForkDb,
    prepare: bool,
    revision: ConstRevisionPtr,
    id: &Checksum256,
    confirms: &[ProducerConfirm],
    prods: &ProducerSet,
) -> Result<(), Error> {
    {
        // The list must be ordered by producer, and hold a threshold of
        // *distinct* producers. Commits: a producer may appear once.
        // Prepares: a repeated producer is verified like any other entry
        // and counted once, not refused (a node that predates the fix to
        // `BlockConfirmations::confirm` can list one producer's prepare
        // twice in a view change during a BFT -> CFT joint consensus).
        // What must never happen is that one producer's signature,
        // repeated, reaches the threshold. The same rule as the C++
        // `verifyMsig`.
        let repeats_allowed = prepare;
        let mut prev_account = AccountNumber::default();
        let mut distinct = 0usize;
        // A list this short cannot hold a threshold of producers; don't
        // verify any signature for it.
        if confirms.len() < prods.threshold() {
            return Err(Error::msg(format!(
                "Not enough confirmations: {}/{} ({prods})",
                confirms.len(),
                prods.threshold()
            )));
        }
        for confirm in confirms {
            if !repeats_allowed || distinct == 0 || confirm.producer != prev_account {
                if prev_account >= confirm.producer {
                    return Err(Error::msg("Confirmations must be ordered by producer"));
                }
                prev_account = confirm.producer;
                distinct += 1;
            }
            let Some(claim) = prods.get_claim(confirm.producer) else {
                return Err(Error::msg(format!(
                    "Not a valid producer: {} ({prods})",
                    confirm.producer
                )));
            };
            let msg = if prepare {
                psinode_net::prepare_signed_bytes(id, confirm.producer, &claim)
            } else {
                psinode_net::commit_signed_bytes(id, confirm.producer, &claim)
            };
            chain.verify_revision(revision.clone(), &msg, &claim, &confirm.signature)?;
        }
        if distinct < prods.threshold() {
            return Err(Error::msg(format!(
                "Not enough confirmations: {distinct} distinct producers/{} ({prods})",
                prods.threshold()
            )));
        }
        Ok(())
    }
}

impl Node {
    fn next_auth_revision(state: &BlockHeaderState) -> Result<ConstRevisionPtr, Error> {
        state
            .next_producers
            .as_ref()
            .and_then(|next| next.auth_state.borrow().clone())
            .map(|auth| auth.revision.clone())
            .ok_or_else(|| Error::msg("Auth services not loaded"))
    }

    fn verify_irreversible_signature(&self, commits: &BlockConfirm, state: &BlockHeaderState) -> Result<(), Error> {
        self.verify_msig(
            false,
            state.get_prods_auth_revision()?,
            state.block_id(),
            &commits.commits,
            &state.producers,
        )?;
        if let Some(next) = &state.next_producers {
            let Some(next_commits) = &commits.nextCommits else {
                return Err(Error::msg("nextCommits required during joint consensus"));
            };
            self.verify_msig(false, Self::next_auth_revision(state)?, state.block_id(), next_commits, next)
        } else if commits.nextCommits.is_some() {
            Err(Error::msg("Unexpected nextCommits outside joint consensus"))
        } else {
            Ok(())
        }
    }

    /// C++ `confirm(state, producer, type, msg)`: records a prepare or a
    /// commit; true when it is the one that reaches the threshold.
    fn confirm(
        &mut self,
        state: &BlockHeaderState,
        producer: AccountNumber,
        signer: &Claim,
        type_: ConfirmType,
        prepare: Option<&SignedMessage<PrepareMessage>>,
        commit: Option<&SignedMessage<CommitMessage>>,
    ) -> ForkResult<bool> {
        let p0 = &state.producers;
        let p1 = &state.next_producers;
        if p0.size() == 0 {
            return Ok(true);
        }
        let idx0 = p0.get_index_with_claim(producer, signer);
        let idx1 = p1.as_ref().and_then(|p| p.get_index_with_claim(producer, signer));
        if idx0.is_none() && idx1.is_none() {
            // TODO (C++): This shouldn't be possible, because we've already
            // validated the producer.
            return Err(other("Wrong signer for block"));
        }
        let entry = self
            .bft
            .confirmations
            .entry(*state.block_id())
            .or_insert_with(|| BlockConfirmations::new(Some(p0.clone()), p1.clone()));
        if entry.is_new(idx0, idx1, type_) {
            if let Some(msg) = prepare {
                entry.prepares.push(msg.clone());
            }
            if let Some(msg) = commit {
                entry.commits.push(msg.clone());
            }
        }
        Ok(entry.confirm(idx0, idx1, type_))
    }

    fn add_irreversible_commits(
        &mut self,
        state: &BlockHeaderState,
        confirms: &[ProducerConfirm],
        prods: &ProducerSet,
    ) -> ForkResult<()> {
        for confirm in confirms {
            let Some(claim) = prods.get_claim(confirm.producer) else {
                return Err(other(format!(
                    "Not a valid producer: {} ({prods})",
                    confirm.producer
                )));
            };
            let original = CommitMessage {
                block_id: *state.block_id(),
                producer: confirm.producer,
                signer: claim.clone(),
            };
            let msg = SignedMessage::new(&original, confirm.signature.clone());
            self.confirm(state, confirm.producer, &claim, ConfirmType::Commit, None, Some(&msg))?;
        }
        Ok(())
    }

    fn add_block_confirm(&mut self, commits: &BlockConfirm, state: &BlockHeaderState) -> ForkResult<()> {
        self.add_irreversible_commits(state, &commits.commits, &state.producers)?;
        if let Some(next) = &state.next_producers {
            let Some(next_commits) = &commits.nextCommits else {
                return Err(other("nextCommits required during joint consensus"));
            };
            self.add_irreversible_commits(state, next_commits, next)
        } else if commits.nextCommits.is_some() {
            Err(other("Unexpected nextCommits outside joint consensus"))
        } else {
            Ok(())
        }
    }

    /// returns the state the current leader's view change makes the root of
    /// the current view, if a quorum of producers are believed to be in the
    /// current term. Otherwise `None`.
    fn get_subtree_from_leader(&self) -> ForkResult<Option<BlockHeaderState>> {
        let views = &self.bft.producer_views[0];
        let Some(leader_view) = views.get(self.get_leader_index(self.current_term)) else {
            return Ok(None);
        };
        if leader_view.term != self.current_term {
            log::debug!(target: "consensus", "Leader not in current term {}: {}", self.current_term, self.views_text(0));
            return Ok(None);
        }
        let Some((_, leader_msg)) = &leader_view.best_message else {
            log::debug!(target: "consensus", "View change missing message");
            return Ok(None);
        };
        let committed = |node: &Node| -> ForkResult<Option<BlockHeaderState>> {
            let id = node.chain.get_block_id(node.chain.commit_index())?;
            Ok(node.chain.get_state(&id).cloned())
        };
        let id = leader_msg.best_prepared;
        let mut state = self.chain.get_state(&id).cloned();
        if id == Checksum256::default() {
            state = committed(self)?;
        } else if let Some(s) = &state {
            // check prepares
            if !self.validate_view_change(s, leader_msg) {
                log::debug!(target: "consensus", "View change validation failed");
                return Ok(None);
            }
        }
        if state.is_none() {
            if self.chain.get_block_id(psibase::get_block_num(&id))? == id {
                state = committed(self)?;
            } else {
                log::debug!(target: "consensus", "leader view change refers to unknown state");
                return Ok(None);
            }
        }
        if !self.is_term_ready(0, leader_msg) {
            log::debug!(target: "consensus", "Not enough producers in the current term {}: {}", self.current_term, self.views_text(0));
            return Ok(None);
        }
        if self.active_producers[1].is_some() && !self.is_term_ready(1, leader_msg) {
            log::debug!(target: "consensus", "Not enough joint producers in the current term {}: {}", self.current_term, self.views_text(1));
            return Ok(None);
        }
        log::debug!(target: "consensus", "Term {} ready", self.current_term);
        Ok(state)
    }

    fn views_text(&self, group: usize) -> String {
        let names: Vec<AccountNumber> = self.active_producers[group]
            .as_ref()
            .map(|p| p.active_producers.keys().copied().collect())
            .unwrap_or_default();
        let parts: Vec<String> = self.bft.producer_views[group]
            .iter()
            .zip(names)
            .map(|(view, name)| format!("{name}={}", view.term))
            .collect();
        format!("[{}]", parts.join(" "))
    }

    fn is_term_ready(&self, group: usize, leader_msg: &ViewChangeMessage) -> bool {
        let limit = leader_msg.by_best_prepared();
        let n = self.bft.producer_views[group]
            .iter()
            .filter(|v| {
                v.term == self.current_term
                    && v.best_message
                        .as_ref()
                        .is_some_and(|(_, m)| m.by_best_prepared() <= limit)
            })
            .count();
        self.active_producers[group]
            .as_ref()
            .is_some_and(|p| n >= p.threshold())
    }

    /// The block a producer's view change names, if this node has it and
    /// its prepares verify. An unknown block above the commit index is
    /// remembered in `pending_blocks`.
    fn get_subtree_from_view_change(&mut self, msg: &ViewChangeMessage) -> ForkResult<Option<BlockHeaderState>> {
        if msg.best_prepared == Checksum256::default() {
            let id = self.chain.get_block_id(self.chain.commit_index())?;
            return Ok(self.chain.get_state(&id).cloned());
        }
        let Some(state) = self.chain.get_state(&msg.best_prepared).cloned() else {
            if psibase::get_block_num(&msg.best_prepared) > self.chain.commit_index() {
                self.bft.pending_blocks.push(msg.best_prepared);
            }
            return Ok(None);
        };
        if !self.validate_view_change(&state, msg) {
            return Ok(None);
        }
        Ok(Some(state))
    }

    fn validate_view_change(&self, state: &BlockHeaderState, msg: &ViewChangeMessage) -> bool {
        if msg.best_prepared_term != state.info.header.term {
            log::warn!(target: "consensus", "invalid view change: wrong term");
            return false;
        }
        let result = (|| -> Result<bool, Error> {
            self.verify_msig(
                true,
                state.get_prods_auth_revision()?,
                state.block_id(),
                &msg.prepares,
                &state.producers,
            )?;
            match &state.next_producers {
                Some(next) if next.algorithm == ConsensusAlgorithm::Bft => match &msg.nextPrepares {
                    Some(next_prepares) => {
                        self.verify_msig(true, Self::next_auth_revision(state)?, state.block_id(), next_prepares, next)?;
                    }
                    None => {
                        log::warn!(target: "consensus", "invalid view change: missing nextPrepares");
                        return Ok(false);
                    }
                },
                _ => {
                    if msg.nextPrepares.is_some() {
                        log::warn!(target: "consensus", "invalid view change: unexpected nextPrepares");
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        })();
        match result {
            Ok(valid) => valid,
            Err(e) => {
                log::warn!(target: "consensus", "invalid view change term={} producer={}: {e}", msg.term, msg.producer);
                false
            }
        }
    }

    /// C++ `set_root`: the subtree fork choice is confined to.
    fn set_root(&mut self) -> ForkResult<()> {
        // If the current producer's ViewChange for the current term is
        // viable, use it. Otherwise, use the best ViewChange for the
        // current term
        if let Some(state) = self.get_subtree_from_leader()? {
            return self
                .chain
                .set_subtree(state.block_id(), "view change from current leader");
        }
        self.bft.pending_blocks.clear();
        let mut best_view_change: Option<(ViewChangeMessage, BlockHeaderState)> = None;
        for i in 0..2 {
            let messages: Vec<Option<ViewChangeMessage>> = self.bft.producer_views[i]
                .iter()
                .filter(|view| view.term == self.current_term)
                .map(|view| view.best_message.as_ref().map(|(_, m)| m.clone()))
                .collect();
            for msg in messages {
                let check_state = match &msg {
                    Some(msg) => self.get_subtree_from_view_change(msg)?,
                    None => None,
                };
                match (check_state, msg) {
                    (Some(check_state), Some(msg)) => {
                        if best_view_change
                            .as_ref()
                            .is_none_or(|(best, _)| best.by_best_prepared() < msg.by_best_prepared())
                        {
                            best_view_change = Some((msg, check_state));
                        }
                    }
                    _ => {
                        log::debug!(target: "consensus", "Cannot find subtree associated with view change");
                    }
                }
            }
        }
        self.bft.pending_blocks.sort();
        self.bft.pending_blocks.dedup();
        if let Some((msg, state)) = best_view_change {
            if self.bft_is_leader() {
                // TODO (C++): We should not assume that state corresponds to
                // best_message
                self.load_prepares(&state, &msg)?;
                self.sync_current_term()?;
            }
        }
        let commit_index = self.chain.commit_index();
        let mut root = self
            .chain
            .get_state(&order_to_xid(&self.bft.best_prepared).id)
            .filter(|state| state.block_num() >= commit_index)
            .map(|state| *state.block_id());
        if root.is_none() {
            root = Some(self.chain.get_block_id(commit_index)?);
        }
        self.chain.set_subtree(&root.expect("set"), "best prepared")
    }

    // Skip terms whose leaders have already advanced to a later view
    fn skip_advanced_leaders(&self, mut new_term: TermNum) -> TermNum {
        let views = &self.bft.producer_views[0];
        if views.is_empty() {
            return new_term;
        }
        while views[self.get_leader_index(new_term)].term > new_term {
            new_term += 1;
        }
        new_term
    }

    pub(crate) fn set_view(&mut self, term: TermNum) -> ForkResult<()> {
        if term > self.current_term {
            let leader = self.active_producers[0]
                .as_ref()
                .and_then(|p| p.active_producers.keys().nth(self.get_leader_index(term)).copied());
            log::info!(target: "consensus", "view change: term={term} leader={}", leader.map(|l| l.to_string()).unwrap_or_default());
            self.current_term = term;
            self.chain.set_term(term);
            if self.state == ProducerState::Leader || self.state == ProducerState::Follower {
                self.sync_current_term()?;
            }
        }
        Ok(())
    }

    /// Whether `lhs` is an older view change of its producer than `rhs`:
    /// a lower term; in the same term, for the leader of that term a worse
    /// best prepared block, for anyone else a better one.
    fn compare_view_change(producers: &ProducerSet, lhs: &ViewChangeMessage, rhs: &ViewChangeMessage) -> bool {
        debug_assert!(lhs.producer == rhs.producer);
        if lhs.term < rhs.term {
            return true;
        }
        if lhs.term > rhs.term {
            return false;
        }
        if is_leader_of(producers, lhs.term, lhs.producer) {
            lhs.by_best_prepared() < rhs.by_best_prepared()
        } else {
            lhs.by_best_prepared() > rhs.by_best_prepared()
        }
    }

    /// C++ `set_producer_view(group, term, prod, claim, msg)`.
    fn set_producer_view_group(
        &mut self,
        group: usize,
        term: TermNum,
        prod: AccountNumber,
        claim: &Claim,
        msg: Option<(&SignedMessage<ViewChangeMessage>, &ViewChangeMessage)>,
    ) -> ForkResult<bool> {
        if self.bft.producer_views[group].is_empty() {
            return Ok(false);
        }
        let Some(producers) = self.active_producers[group].clone() else {
            return Ok(false);
        };
        let mut result = false;
        if let Some(idx) = producers.get_index_with_claim(prod, claim) {
            let view = &mut self.bft.producer_views[group][idx];
            if view.term < term {
                view.term = term;
                result = true;
            }
            if let Some((signed, data)) = msg {
                let newer = match &view.best_message {
                    None => true,
                    Some((_, best)) => Self::compare_view_change(&producers, best, data),
                };
                if newer {
                    view.best_message = Some((signed.clone(), data.clone()));
                    result = true;
                }
            }
            if self.state == ProducerState::Follower {
                if self.bft_is_leader() {
                    // (Leading is signing: not while this producer waits
                    // to start its record, and not if the record cannot be
                    // written. Peers send it the view changes they hold,
                    // its own from before a restart among them, so the view
                    // can be ready and its own without it having signed
                    // anything in this life.)
                    if self.is_term_ready_now()? && !self.leading_forks_confirmed()? && self.save_consensus_record() {
                        self.state = ProducerState::Leader;
                        log::info!(target: "consensus", "Starting block production for term {} as {}", self.current_term, self.self_);
                        self.start_leader()?;
                    } else {
                        log::debug!(target: "consensus", "Cannot start block production");
                    }
                }
            } else if self.state == ProducerState::Leader
                && (!self.bft_is_leader() || !self.is_term_ready_now()?)
            {
                self.stop_leader("Stopping block production");
                self.drop_deferred_transactions();
                self.state = ProducerState::Follower;
                self.switch_fork()?;
            }
            self.maybe_start_timer();
        }
        Ok(result)
    }

    fn set_producer_view(
        &mut self,
        term: TermNum,
        prod: AccountNumber,
        claim: &Claim,
        msg: Option<(&SignedMessage<ViewChangeMessage>, &ViewChangeMessage)>,
    ) -> ForkResult<bool> {
        let r0 = self.set_producer_view_group(0, term, prod, claim, msg)?;
        let r1 = self.set_producer_view_group(1, term, prod, claim, msg)?;
        Ok(r0 || r1)
    }

    // ---- What this producer signed before, as its peers hold it ----
    //
    // (C++ `bft.hpp`, the same words.) A producer normally knows what it
    // has signed from its record. One that lost the record (and waited,
    // `consensus_record.rs` `RecordState`) starts from its head and from
    // what a threshold of the others say, and that is not all it promised:
    // it may have announced a view that the others never entered. They
    // keep its view change (a view can last for days) and send it back
    // when it connects (`send_all_view_changes`), and it still counts
    // toward the next view's quorum (`is_term_ready`), with the best
    // prepared block it named then. If the producer now prepared and
    // committed in the view below, a block could be committed there with
    // its signature while its old view change helps to start the next
    // view from a root that excludes that block: with f Byzantine
    // producers, two conflicting commits.
    //
    // So a signed message of this producer for a view above its own puts
    // it in that view. It did announce it, and "it prepares and commits
    // blocks of this view only" holds again (`can_prepare`, `can_commit`:
    // the block's view must be `current_term`). It is told when the
    // message arrives, also while it waits to start its record, so the
    // first record already names the view.
    //
    // What it had seen prepared when it announced the view is in the view
    // change itself, with the prepares: taken back like a record read from
    // the file (`restore_record_of_self`), so the view change it signs
    // next for that view does not say less than the one the others hold.
    // (Of two view changes of one producer for one view the others keep
    // the one that is easier to satisfy, `compare_view_change`; one that
    // named a worse block would replace the old one.) What it prepared or
    // committed after that view change it does not learn here: in the
    // view it announced it reports what it has, and below that view it
    // signs nothing.
    //
    // Its own prepares and commits come back too (`post_send_block`): the
    // block is one it confirmed (`best_confirm`), and a commit says that
    // it had seen the block prepared (`best_prepared`).
    //
    // A peer cannot make any of this up: the signature is checked against
    // the claim before the message gets here (routing), and the claim
    // must be this producer's key. A peer can replay an old message of
    // this producer. The worst that does is put it in the highest view it
    // ever announced, with the best block it ever reported: where it
    // promised to be. A producer that has its record is there already,
    // and nothing changes.
    fn is_own_key(&self, claim: &Claim) -> bool {
        (0..2).any(|group| {
            !self.bft.producer_views[group].is_empty()
                && self.active_producers[group]
                    .as_ref()
                    .is_some_and(|p| p.get_index_with_claim(self.self_, claim).is_some())
        })
    }

    fn rejoin_own_view(&mut self, term: TermNum, claim: &Claim) -> ForkResult<()> {
        if term > self.current_term && self.is_own_key(claim) {
            log::warn!(
                target: "consensus",
                "{} has signed for view {term} before (a peer holds the message), and this node had it in view {}: it is in view {term} and signs nothing for an earlier one",
                self.self_,
                self.current_term
            );
            self.set_view(term)?;
        }
        Ok(())
    }

    fn recall_own_view_change(&mut self, data: &ViewChangeMessage) -> ForkResult<()> {
        if data.producer != self.self_ || !self.is_own_key(&data.signer) {
            return Ok(());
        }
        let id = data.best_prepared;
        if id != Checksum256::default() {
            let prepared: BlockOrder = (data.best_prepared_term, get_block_num(&id), id);
            if prepared > self.bft.best_prepared {
                log::warn!(
                    target: "consensus",
                    "{} has named {} as prepared before (a peer holds its view change for view {}): its view changes name no worse block",
                    self.self_,
                    crate::node::hex(&id),
                    data.term
                );
                self.bft.best_prepared = prepared;
                self.cft.record.restored_prepared = id;
                self.cft.record.proof_id = id;
                self.cft.record.proof_prepares = data.prepares.clone();
                self.cft.record.proof_next_prepares = data.nextPrepares.clone();
            }
        }
        // (after best_prepared: entering the view signs a view change)
        self.rejoin_own_view(data.term, &data.signer)
    }

    /// \pre the signer is a key of the producer at `state`
    /// (`validate_producer`)
    fn recall_own_confirm(&mut self, state: &BlockHeaderState, producer: AccountNumber, commit: bool) {
        if producer != self.self_ {
            return;
        }
        if state.order() > self.bft.best_confirm {
            self.bft.best_confirm = state.order();
        }
        if commit && state.order() > self.bft.best_prepared {
            self.bft.best_prepared = state.order();
        }
    }

    fn do_view_change(&mut self, producer: AccountNumber, claim: &Claim, term: TermNum) -> ForkResult<()> {
        if producer == self.self_ {
            self.rejoin_own_view(term, claim)?;
        }
        if self.set_producer_view(term, producer, claim, None)? {
            self.check_view_change_threshold()?;
        }
        Ok(())
    }

    fn maybe_start_timer(&mut self) {
        if self.bft.ready_term != self.current_term {
            let n = self.bft.producer_views[0]
                .iter()
                .filter(|v| v.term >= self.current_term)
                .count();
            if self.active_producers[0]
                .as_ref()
                .is_some_and(|p| n >= p.threshold())
            {
                self.bft.ready_term = self.current_term;
                log::debug!(target: "consensus", "Starting consensus timer for term {}", self.current_term);
                self.start_timer();
            }
        }
    }

    fn minimum_viable_view_group(&self, group: usize) -> TermNum {
        let views = &self.bft.producer_views[group];
        if views.is_empty() {
            return 0;
        }
        let mut view_copy: Vec<TermNum> = views.iter().map(|v| v.term).collect();
        let offset = self.active_producers[group]
            .as_ref()
            .map_or(0, |p| p.size() * 2 / 3);
        // if > 1/3 are ahead of current view trigger view change
        view_copy.sort();
        view_copy.get(offset).copied().unwrap_or(0)
    }

    fn minimum_viable_view(&self) -> TermNum {
        self.minimum_viable_view_group(0)
            .max(self.minimum_viable_view_group(1))
            .max(self.current_term)
    }

    fn check_view_change_threshold(&mut self) -> ForkResult<()> {
        let new_term = self.skip_advanced_leaders(self.minimum_viable_view());
        if new_term > self.current_term {
            self.set_view(new_term)?;
            self.maybe_start_timer();
        }
        Ok(())
    }

    fn on_prepare(
        &mut self,
        state: &BlockHeaderState,
        producer: AccountNumber,
        signer: &Claim,
        msg: &SignedMessage<PrepareMessage>,
    ) -> ForkResult<()> {
        if self.confirm(state, producer, signer, ConfirmType::Prepare, Some(msg), None)? {
            if state.order() > self.bft.best_prepared {
                self.bft.best_prepared = state.order();
                self.set_view(state.info.header.term)?;
                // Fork switch handled by caller. It cannot be handled
                // here because we might already by in the process of
                // switching forks
            }
            if self.can_commit(state)? {
                self.do_commit(state, producer)?;
            }
        }
        Ok(())
    }

    fn save_commit_data(&mut self, state: &BlockHeaderState) -> ForkResult<()> {
        let Some(info) = self.bft.confirmations.get(state.block_id()) else {
            return Err(other("commit data of an unknown block"));
        };
        let mut result = BlockConfirm {
            blockNum: state.block_num(),
            commits: Vec::new(),
            nextCommits: state.next_producers.as_ref().map(|_| Vec::new()),
        };
        for msg in &info.commits {
            let Ok(data) = msg.unpack() else {
                continue;
            };
            if state.producers.get_claim(data.producer).as_ref() == Some(&data.signer) {
                result.commits.push(ProducerConfirm {
                    producer: data.producer,
                    signature: msg.signature.clone(),
                });
            }
            if let (Some(next), Some(next_commits)) = (&state.next_producers, &mut result.nextCommits) {
                if next.get_claim(data.producer).as_ref() == Some(&data.signer) {
                    next_commits.push(ProducerConfirm {
                        producer: data.producer,
                        signature: msg.signature.clone(),
                    });
                }
            }
        }
        result.commits.sort_by_key(|c| c.producer);
        if let Some(next_commits) = &mut result.nextCommits {
            next_commits.sort_by_key(|c| c.producer);
        }
        self.chain
            .set_block_data(state.block_id(), psio::to_pssz(&result))?;
        Ok(())
    }

    fn verify_commit(&self, state: &BlockHeaderState) -> ForkResult<()> {
        if state.order() < self.bft.best_prepared
            && !self
                .chain
                .is_ancestor(&state.xid(), &order_to_xid(&self.bft.best_prepared))?
        {
            log::error!(target: "consensus", "Consensus failure: committing a block that that is not in the best chain. This means that either there is a severe bug in the software, or the maximum number of byzantine faults was exceeded.");
            return Err(ForkError::ConsensusFailure);
        }
        Ok(())
    }

    fn on_commit(
        &mut self,
        state: &BlockHeaderState,
        producer: AccountNumber,
        signer: &Claim,
        msg: &SignedMessage<CommitMessage>,
    ) -> ForkResult<()> {
        if self.confirm(state, producer, signer, ConfirmType::Commit, None, Some(msg))? {
            self.save_commit_data(state)?;
            if !self.chain.in_best_chain(&state.xid()) {
                self.verify_commit(state)?;
                // This is possible if we receive the commits before the
                // corresponding prepares
                self.set_view(state.info.header.term)?;
                self.chain
                    .set_subtree(state.block_id(), "committed by a quorum of producers")?;
            } else if self.chain.commit(state.block_num())? {
                self.start_timer();
            }
            if state.order() > self.bft.best_prepared {
                self.bft.best_prepared = state.order();
            }
        }
        Ok(())
    }

    /// C++ `bft::post_send_block`: a peer that now has a block is given the
    /// prepares and commits this node holds for it, then whatever was
    /// waiting for the block.
    pub(crate) fn post_send_block(&mut self, peer: PeerId, id: &Checksum256) {
        if let Some(info) = self.bft.confirmations.get(id) {
            let prepares = info.prepares.clone();
            let commits = info.commits.clone();
            for msg in prepares {
                self.async_send(peer, &Message::Prepare(msg));
            }
            for msg in commits {
                self.async_send(peer, &Message::Commit(msg));
            }
        }
        self.on_peer_block(peer, id);
    }

    /// C++ `validate_aux_consensus_data`: the irreversibility proof a block
    /// carries for the block named by its `commitNum`.
    fn validate_aux_consensus_data(&mut self, state: &BlockHeaderState, aux: &[u8]) -> ForkResult<()> {
        let data: BlockConfirm = psio::from_pssz(aux).map_err(|e| other(e.to_string()))?;
        let header = &state.info.header;
        if !(data.blockNum >= header.commitNum && data.blockNum <= header.blockNum) {
            return Err(other("blockNum out of range"));
        }
        let mut committed = state.clone();
        while committed.block_num() > data.blockNum {
            match self.chain.get_state(&committed.info.header.previous) {
                Some(prev) => committed = prev.clone(),
                // TODO (C++): We can't verify the signatures, but that's
                // okay because they're proving something that we already
                // know. We just need to remove or replace them for outgoing
                // blocks.
                None => return Ok(()),
            }
        }
        self.verify_irreversible_signature(&data, &committed)?;
        self.add_block_confirm(&data, &committed)?;
        if committed.producers.algorithm == ConsensusAlgorithm::Bft {
            self.chain.set_block_data(committed.block_id(), aux.to_vec())?;
        }
        // Ensure that the committed block is a candidate for the best block
        self.set_view(committed.info.header.term)?;
        if !self.chain.in_best_chain(&committed.xid()) {
            self.verify_commit(&committed)?;
            // fork switch will be handled by the caller
            let entry = self
                .bft
                .confirmations
                .entry(*committed.block_id())
                .or_insert_with(|| BlockConfirmations::new(Some(state.producers.clone()), state.next_producers.clone()));
            // Signal to on_accept_block that it should commit this block
            // as soon as it is applied.
            entry.committed_by_block = true;
        } else if self.chain.commit(data.blockNum)? {
            self.start_timer();
        }
        if committed.order() > self.bft.best_prepared {
            self.bft.best_prepared = committed.order();
        }
        Ok(())
    }

    /// C++ `consensus().on_accept_block_header`: `bft`, then `cft`.
    pub(crate) fn on_accept_block_header(&mut self, id: &Checksum256) -> ForkResult<()> {
        let Some(state) = self.chain.get_state(id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm == ConsensusAlgorithm::Bft {
            if !is_leader_of(&state.producers, state.info.header.term, state.info.header.producer) {
                return Err(other("Wrong producer"));
            }
            let block = self
                .chain
                .get(id)?
                .ok_or_else(|| other("the block of a state is missing"))?;
            if let Some(aux) = &block.block.auxConsensusData {
                self.validate_aux_consensus_data(&state, aux)?;
            } else if !(state.single_producer() || !state.needs_irreversible_signature()) {
                // Allow most signatures to be pruned, but don't advance
                // irreversibility until we receive a valid set of signatures
                return Err(other("Missing irreversibility proof"));
            }
            if self.bft.pending_blocks.binary_search(id).is_ok() {
                self.set_root()?;
            }
        }
        self.cft_on_accept_block_header(id)
    }

    pub(crate) fn recv_prepare(
        &mut self,
        _peer: PeerId,
        msg: &SignedMessage<PrepareMessage>,
        data: &PrepareMessage,
    ) -> ForkResult<()> {
        let Some(state) = self.chain.get_state(&data.block_id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm != ConsensusAlgorithm::Bft {
            return Ok(());
        }
        self.validate_producer(&state.producers, state.next_producers.as_ref(), data.producer, &data.signer)?;
        self.recall_own_confirm(&state, data.producer, false);
        self.do_view_change(data.producer, &data.signer, state.info.header.term)?;
        self.on_prepare(&state, data.producer, &data.signer, msg)
    }

    pub(crate) fn recv_commit(
        &mut self,
        _peer: PeerId,
        msg: &SignedMessage<CommitMessage>,
        data: &CommitMessage,
    ) -> ForkResult<()> {
        let Some(state) = self.chain.get_state(&data.block_id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm != ConsensusAlgorithm::Bft {
            return Ok(());
        }
        self.validate_producer(&state.producers, state.next_producers.as_ref(), data.producer, &data.signer)?;
        self.recall_own_confirm(&state, data.producer, true);
        self.do_view_change(data.producer, &data.signer, state.info.header.term)?;
        self.on_commit(&state, data.producer, &data.signer, msg)?;
        self.switch_fork()
    }

    pub(crate) fn recv_view_change(
        &mut self,
        _peer: PeerId,
        msg: &SignedMessage<ViewChangeMessage>,
        data: &ViewChangeMessage,
    ) -> ForkResult<()> {
        let saved_term = self.current_term;
        self.recall_own_view_change(data)?;
        if self.set_producer_view(data.term, data.producer, &data.signer, Some((msg, data)))? {
            self.check_view_change_threshold()?;
            self.set_root()?;
            self.switch_fork()?;
            // If this is a new view, notify our peers
            self.multicast(&Message::ViewChange(msg.clone()));
        }
        if self.current_term != saved_term {
            self.switch_fork()?;
        }
        Ok(())
    }

    pub(crate) fn send_all_view_changes(&mut self, peer: PeerId) {
        if self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.algorithm == ConsensusAlgorithm::Bft)
        {
            let mut messages = Vec::new();
            for view in &self.bft.producer_views[0] {
                if let Some((msg, _)) = &view.best_message {
                    messages.push(msg.clone());
                }
            }
            if self.active_producers[1].is_some() {
                for view in &self.bft.producer_views[1] {
                    if let Some((msg, _)) = &view.best_message {
                        messages.push(msg.clone());
                    }
                }
            }
            for msg in messages {
                self.async_send(peer, &Message::ViewChange(msg));
            }
        }
    }
}

// ---- T25: the producer's side ----
impl Node {
    /// C++ `is_leader()`: whether this node leads the current term.
    pub(crate) fn bft_is_leader(&self) -> bool {
        if let Some(p0) = &self.active_producers[0] {
            if let Some(idx) = p0.get_index(self.self_) {
                return idx == self.current_term as usize % p0.size();
            }
        }
        self.is_sole_producer()
    }

    /// C++ `is_term_ready()`: a quorum of producers are believed to be in
    /// the current term.
    fn is_term_ready_now(&self) -> ForkResult<bool> {
        Ok(self.get_subtree_from_leader()?.is_some())
    }

    /// C++ `start_timer`.
    fn start_timer(&mut self) {
        if self.state == ProducerState::Follower || self.state == ProducerState::Leader {
            self.bft.new_term_timer =
                Some((std::time::Instant::now() + self.bft.timeout, self.current_term));
        }
    }

    /// The callback of `_new_term_timer`.
    fn on_new_term_timer(&mut self, old_term: TermNum) -> ForkResult<()> {
        if old_term == self.current_term {
            let committed = self.chain.get_block_by_num(self.chain.commit_index())?;
            if committed.is_none_or(|b| b.block.block.header.term < self.current_term) {
                // If we have not committed a block in the current term,
                // increase the block timer
                self.bft.timeout = self.bft.timeout * 3 / 2;
                log::info!(target: "consensus", "Increased consensus timeout to {} ms", self.bft.timeout.as_millis());
            }
            self.increase_view()?;
        }
        Ok(())
    }

    /// C++ `increase_view`.
    fn increase_view(&mut self) -> ForkResult<()> {
        let threshold = self.bft.producer_views[0].len() * 2 / 3 + 1;
        let n = self.bft.producer_views[0]
            .iter()
            .filter(|v| v.term >= self.current_term)
            .count();
        if n >= threshold {
            let term = self.skip_advanced_leaders(self.current_term + 1);
            self.set_view(term)?;
        }
        Ok(())
    }

    /// C++ `make_view_change(state)`.
    fn make_view_change_for(&self, state: &BlockHeaderState) -> ViewChangeMessage {
        let mut result = ViewChangeMessage {
            term: self.current_term,
            producer: self.self_,
            signer: Claim::default(),
            best_prepared: *state.block_id(),
            best_prepared_term: state.info.header.term,
            prepares: Vec::new(),
            nextPrepares: None,
        };
        let next_bft = state
            .next_producers
            .as_ref()
            .filter(|next| next.algorithm == ConsensusAlgorithm::Bft);
        if next_bft.is_some() {
            result.nextPrepares = Some(Vec::new());
        }
        if let Some(info) = self.bft.confirmations.get(state.block_id()) {
            for msg in &info.prepares {
                let Ok(data) = msg.unpack() else {
                    continue;
                };
                if state.producers.get_claim(data.producer).as_ref() == Some(&data.signer) {
                    result.prepares.push(ProducerConfirm {
                        producer: data.producer,
                        signature: msg.signature.clone(),
                    });
                }
                if let (Some(next), Some(next_prepares)) = (next_bft, &mut result.nextPrepares) {
                    if next.get_claim(data.producer).as_ref() == Some(&data.signer) {
                        next_prepares.push(ProducerConfirm {
                            producer: data.producer,
                            signature: msg.signature.clone(),
                        });
                    }
                }
            }
        }
        result.prepares.sort_by_key(|c| c.producer);
        if let Some(next_prepares) = &mut result.nextPrepares {
            next_prepares.sort_by_key(|c| c.producer);
        }
        // A producer that was restarted has the prepares it recorded, and
        // possibly a few that arrived since: the recorded ones were a
        // quorum. (There is no entry in `confirmations` after a restart,
        // until a prepare arrives.)
        let record = &self.cft.record;
        if record.proof_id == *state.block_id()
            && result.prepares.len() < record.proof_prepares.len()
            && result.nextPrepares.is_some() == record.proof_next_prepares.is_some()
        {
            result.prepares = record.proof_prepares.clone();
            result.nextPrepares = record.proof_next_prepares.clone();
        }
        result
    }

    /// C++ `bft::fill_consensus_record`: the prepares of `best_prepared`
    /// for the record, and remembered as the proof last recorded.
    pub(crate) fn fill_prepared_proof(&mut self, record: &mut crate::consensus_record::ConsensusRecord) {
        let id = order_to_xid(&self.bft.best_prepared).id;
        if id == Checksum256::default() {
            return;
        }
        if let Some(state) = self.chain.get_state(&id).cloned() {
            let view_change = self.make_view_change_for(&state);
            self.cft.record.proof_id = id;
            self.cft.record.proof_prepares = view_change.prepares;
            self.cft.record.proof_next_prepares = view_change.nextPrepares;
        } else if self.cft.record.proof_id != id {
            self.cft.record.proof_id = id;
            self.cft.record.proof_prepares = Vec::new();
            self.cft.record.proof_next_prepares = None;
        }
        record.prepares = self.cft.record.proof_prepares.clone();
        record.next_prepares = self.cft.record.proof_next_prepares.clone();
    }

    /// C++ `make_view_change()`.
    fn make_view_change(&self) -> ViewChangeMessage {
        let id = order_to_xid(&self.bft.best_prepared).id;
        match self.chain.get_state(&id) {
            Some(state) if *state.block_id() != Checksum256::default() => self.make_view_change_for(state),
            // The absence of a state implies that a better block has been
            // committed (The fact that this block has been prepared
            // prevents it from being forked out by a worse block)
            // Therefore at least 2f+1 producers have seen a better prepared
            // block
            // Therefore this view change will not be chosen
            // Therefore the list of prepares is not needed
            _ => {
                // That reasoning is about a block this node had and
                // pruned. A producer that read best_prepared back from its
                // record can also be without the block because its
                // database is older than its record (a restored backup, a
                // loss of power). Then nothing here says that a better
                // block was committed, and the view change still has to
                // say in which view the block was prepared: with term 0 it
                // would rank below every other block, as if this producer
                // had seen nothing prepared.
                let lost = id != Checksum256::default()
                    && id == self.cft.record.restored_prepared
                    && !self
                        .chain
                        .get_block_id(self.bft.best_prepared.1)
                        .is_ok_and(|known| known == id);
                ViewChangeMessage {
                    term: self.current_term,
                    producer: self.self_,
                    signer: Claim::default(),
                    best_prepared: id,
                    best_prepared_term: if lost { self.bft.best_prepared.0 } else { 0 },
                    prepares: Vec::new(),
                    nextPrepares: None,
                }
            }
        }
    }

    /// C++ `sync_current_term`: sign and multicast this node's view change;
    /// retry in 30 s if it could not be signed.
    /// (Public for the tests.)
    pub fn sync_current_term(&mut self) -> ForkResult<()> {
        // A view change announces current_term (this producer signs
        // nothing for an earlier view afterwards) and best_prepared:
        // recorded first. If that fails nothing is sent, and the timer
        // tries again.
        if self.is_producer(self.self_) && !self.save_consensus_record() {
            // (A producer that is waiting because it has no record
            // announces its view when the wait is over:
            // `on_record_wait_over`.)
            if self.is_view_outdated() && self.cft.record.abstain_until.is_none() {
                self.bft.sync_term_timer = Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
            }
            return Ok(());
        }
        let mut view_change = self.make_view_change();
        for k in self.for_each_key() {
            view_change.signer = k;
            match self.sign_message(&view_change) {
                Ok(msg) => {
                    match self.set_producer_view(
                        view_change.term,
                        view_change.producer,
                        &view_change.signer,
                        Some((&msg, &view_change)),
                    ) {
                        Ok(_) => {}
                        Err(ForkError::ConsensusFailure) => return Err(ForkError::ConsensusFailure),
                        Err(ForkError::Other(e)) => {
                            log::warn!(target: "consensus", "Failed to send update view: {e}");
                            continue;
                        }
                    }
                    // (Rust only: the record the live test reads.)
                    log::debug!(target: "consensus", "Signed view change: term={} prepared={} in term {} with {} prepares", view_change.term, crate::node::hex(&view_change.best_prepared), view_change.best_prepared_term, view_change.prepares.len());
                    self.multicast(&Message::ViewChange(msg));
                    crate::consensus_record::crash_point("view-change");
                }
                Err(e) => log::warn!(target: "consensus", "Failed to send update view: {e}"),
            }
        }
        if self.is_view_outdated() {
            self.bft.sync_term_timer =
                Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
        }
        Ok(())
    }

    // If we were unable to sign for a view change, producer_views
    // might not match current_term.
    fn is_view_outdated(&self) -> bool {
        for group in 0..2 {
            if let Some(producers) = &self.active_producers[group] {
                if !self.bft.producer_views[group].is_empty() {
                    if let Some(idx) = producers.get_index(self.self_) {
                        if self.bft.producer_views[group]
                            .get(idx)
                            .is_some_and(|v| v.term != self.current_term)
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// C++ `on_key_update`.
    pub(crate) fn on_key_update(&mut self) -> ForkResult<()> {
        if self.is_view_outdated() {
            self.sync_current_term()?;
        }
        Ok(())
    }

    /// C++ `load_prepares(state, msg)`.
    /// \pre the msg has been validated, including all prepare signatures
    fn load_prepares(&mut self, state: &BlockHeaderState, msg: &ViewChangeMessage) -> ForkResult<()> {
        let load = |node: &mut Node, prods: &ProducerSet, prepares: &[ProducerConfirm]| -> ForkResult<()> {
            for confirm in prepares {
                let Some(claim) = prods.get_claim(confirm.producer) else {
                    return Err(other("Not a valid producer"));
                };
                let original = PrepareMessage {
                    block_id: *state.block_id(),
                    producer: confirm.producer,
                    signer: claim.clone(),
                };
                let signed = SignedMessage::new(&original, confirm.signature.clone());
                node.on_prepare(state, confirm.producer, &claim, &signed)?;
            }
            Ok(())
        };
        load(self, &state.producers, &msg.prepares)?;
        if let (Some(next_prepares), Some(next)) = (&msg.nextPrepares, &state.next_producers) {
            load(self, next, next_prepares)?;
        }
        Ok(())
    }

    /// C++ `is_confirmed_in_chain`: whether the block this producer last
    /// confirmed (C) cannot be in conflict with a block of its best chain:
    /// C is in the best chain (among the blocks from the last irreversible
    /// one, L, to the head), or C is not above L.
    ///
    /// The rule (`is_forbidden_fork`) forbids signing for a block S that is
    /// not on one chain with C, unless S is of a later view than C: C may
    /// have been committed with this producer's signature, and S must not
    /// be committed beside it. It lets S pass without looking at the view
    /// only if S is in the best chain and this function says yes.
    ///
    /// The first case: S and C are both in the best chain, one chain.
    ///
    /// The second case, C at or below the height of L. S is in the best
    /// chain, so S descends from L (or is L). Either C is the block at its
    /// height on L's chain; then S descends from C and they are on one
    /// chain, as in the first case. Or C is not on L's chain; then C
    /// conflicts with L, which is irreversible: a threshold of producers
    /// has committed L, so no threshold has committed C or ever will,
    /// unless more than a third of them signed both, and then safety was
    /// lost before this producer signs anything here. Either way signing
    /// for S puts nothing beside C that was not there: the promise about C
    /// is void once the chain is irreversible at C's height.
    ///
    /// Which of the two holds is deliberately not looked up. It cannot
    /// always be: a producer that loaded a snapshot beyond C has no block
    /// log behind the snapshot, and one that was restored has none of
    /// another fork. An earlier version looked C up in the log of L's state
    /// and answered no when it could not; such a producer then signed
    /// nothing for any block of C's view, and in a network where nothing
    /// forces a view change that is for good.
    ///
    /// (A producer whose database is behind its record, with C above its
    /// L, is still held: that is what keeps a leader that lost its own
    /// block from producing a second one in the view.)
    fn is_confirmed_in_chain(&self) -> ForkResult<bool> {
        let confirmed = order_to_xid(&self.bft.best_confirm);
        Ok(self.chain.in_best_chain(&confirmed) || confirmed.num <= self.chain.commit_index())
    }

    /// C++ `is_forbidden_fork`.
    fn is_forbidden_fork(&self, state: &BlockHeaderState) -> ForkResult<bool> {
        // If we have not confirmed anything, there are no restrictions
        let best = order_to_xid(&self.bft.best_confirm);
        if best.id == Checksum256::default() {
            return Ok(false);
        }
        // If the block does not fork, then we can confirm it
        if self.chain.in_best_chain(&state.xid()) && self.is_confirmed_in_chain()? {
            return Ok(false);
        }
        // Forks are allowed on a new term
        Ok(self.bft.best_confirm.0 >= state.info.header.term)
    }

    /// C++ `leading_forks_confirmed`: whether a block produced now, in
    /// current_term on the head, would be a block this producer may not
    /// prepare: it has confirmed a block of this view or a later one that
    /// is not in its chain. Only a producer whose database is behind its
    /// record gets here: the leader of a view confirms its own blocks, and
    /// they are in its chain. It must not lead the view a second time from
    /// an older head; the view times out and the next leader takes over.
    fn leading_forks_confirmed(&self) -> ForkResult<bool> {
        if order_to_xid(&self.bft.best_confirm).id == Checksum256::default() {
            return Ok(false);
        }
        Ok(self.bft.best_confirm.0 >= self.current_term && !self.is_confirmed_in_chain()?)
    }

    // track best committed, best prepared, best prepared on different fork
    fn can_prepare(&self, state: &BlockHeaderState) -> ForkResult<bool> {
        if self.state != ProducerState::Leader && self.state != ProducerState::Follower {
            return Ok(false);
        }
        if state.producers.algorithm != ConsensusAlgorithm::Bft {
            return Ok(false);
        }
        if state.info.header.term != self.current_term
            || self.active_producers[0]
                .as_ref()
                .is_none_or(|p| p.algorithm != ConsensusAlgorithm::Bft)
            || !self.is_term_ready_now()?
        {
            return Ok(false);
        }
        // CFT joint producers should not prepare
        if state
            .next_producers
            .as_ref()
            .is_some_and(|next| next.algorithm != ConsensusAlgorithm::Bft)
            && !state.producers.is_producer(self.self_)
        {
            return Ok(false);
        }
        Ok(!self.is_forbidden_fork(state)?)
    }

    fn can_commit(&self, state: &BlockHeaderState) -> ForkResult<bool> {
        if self.state != ProducerState::Leader && self.state != ProducerState::Follower {
            return Ok(false);
        }
        if state.producers.algorithm != ConsensusAlgorithm::Bft {
            return Ok(false);
        }
        if state.info.header.term != self.current_term
            || self.active_producers[0]
                .as_ref()
                .is_none_or(|p| p.algorithm != ConsensusAlgorithm::Bft)
            || !self.is_term_ready_now()?
        {
            return Ok(false);
        }
        Ok(!self.is_forbidden_fork(state)?)
    }

    /// C++ `do_prepare`.
    fn do_prepare(&mut self, state: &BlockHeaderState) -> ForkResult<()> {
        let id = *state.block_id();
        debug_assert!(self.chain.in_best_chain(&state.xid()));
        if state.order() > self.bft.best_confirm {
            self.bft.best_confirm = state.order();
        }
        // The block is recorded as confirmed before the prepare is signed.
        // A producer that is killed after it has sent the prepare finds the
        // block when it starts again, and prepares no block that conflicts
        // with it in this view.
        if !self.save_consensus_record() {
            return Ok(());
        }
        for key in self.for_each_key_of(state) {
            let prepare = PrepareMessage {
                block_id: id,
                producer: self.self_,
                signer: key.clone(),
            };
            let result = (|| -> ForkResult<()> {
                let message = self.sign_message(&prepare).map_err(ForkError::Other)?;
                // (Rust only: the record the live test reads.)
                log::debug!(target: "consensus", "Signed prepare: term={} id={}", state.info.header.term, crate::node::hex(&id));
                self.on_prepare(state, self.self_, &key, &message)?;
                self.multicast_producers_after_block(&id, &Message::Prepare(message))?;
                crate::consensus_record::crash_point("prepare");
                Ok(())
            })();
            match result {
                Ok(()) => {}
                Err(ForkError::ConsensusFailure) => return Err(ForkError::ConsensusFailure),
                Err(ForkError::Other(e)) => log::warn!(target: "consensus", "Failed to prepare: {e}"),
            }
        }
        Ok(())
    }

    /// C++ `do_commit`.
    fn do_commit(&mut self, state: &BlockHeaderState, _producer: AccountNumber) -> ForkResult<()> {
        let id = *state.block_id();
        if state.order() > self.bft.best_confirm {
            self.bft.best_confirm = state.order();
        }
        // A commit says that this producer has seen the block prepared by
        // a quorum, and its later view changes must say so too:
        // best_prepared and the prepares are recorded before the commit is
        // signed.
        if !self.save_consensus_record() {
            return Ok(());
        }
        for key in self.for_each_key_of(state) {
            let commit = CommitMessage {
                block_id: id,
                producer: self.self_,
                signer: key.clone(),
            };
            let result = (|| -> ForkResult<()> {
                let message = self.sign_message(&commit).map_err(ForkError::Other)?;
                log::debug!(target: "consensus", "Signed commit: term={} id={}", state.info.header.term, crate::node::hex(&id));
                self.on_commit(state, self.self_, &key, &message)?;
                self.multicast_producers_after_block(&id, &Message::Commit(message))?;
                crate::consensus_record::crash_point("commit");
                Ok(())
            })();
            match result {
                Ok(()) => {}
                Err(ForkError::ConsensusFailure) => return Err(ForkError::ConsensusFailure),
                Err(ForkError::Other(e)) => log::warn!(target: "consensus", "Failed to commit: {e}"),
            }
        }
        Ok(())
    }

    /// C++ `makeBlockData`: the `auxConsensusData` of a block this node
    /// produced.
    pub(crate) fn make_block_data(&mut self, state: &BlockHeaderState) -> ForkResult<Option<Vec<u8>>> {
        if state.producers.algorithm == ConsensusAlgorithm::Bft {
            // This may be empty if the last committed block is not BFT.
            // In that case, the block data is never required, because
            // a block that changes consensus cannot come before the
            // current consensus goes live.
            let id = self.chain.get_block_id(state.info.header.commitNum)?;
            Ok(self.chain.get_block_data(&id)?)
        } else {
            Ok(None)
        }
    }

    /// C++ `bft::on_produce_block`, after `Base::on_produce_block`.
    pub(crate) fn bft_on_produce_block(&mut self, state: &BlockHeaderState) -> ForkResult<()> {
        if self.can_prepare(state)? {
            self.do_prepare(state)?;
        }
        Ok(())
    }

    /// The end of C++ `bft::on_accept_block` ("if we can confirm the block,
    /// send confirmation") for the blocks the fork database executed since
    /// the last call. See the module text for the difference in order.
    pub(crate) fn bft_after_accept_blocks(&mut self) -> ForkResult<()> {
        let accepted = std::mem::take(&mut self.bft.accepted);
        if self.state != ProducerState::Leader && self.state != ProducerState::Follower {
            return Ok(());
        }
        for id in accepted {
            let Some(state) = self.chain.get_state(&id).cloned() else {
                continue;
            };
            if self.chain.in_best_chain(&state.xid()) && self.can_prepare(&state)? {
                self.do_prepare(&state)?;
            }
        }
        Ok(())
    }

    pub(crate) fn bft_cancel_timers(&mut self) {
        self.bft.new_term_timer = None;
        self.bft.sync_term_timer = None;
    }

    pub(crate) fn bft_next_deadline(&self) -> Option<std::time::Instant> {
        match (self.bft.new_term_timer.map(|t| t.0), self.bft.sync_term_timer) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub(crate) fn bft_on_deadline(&mut self) -> ForkResult<()> {
        let now = std::time::Instant::now();
        if let Some((at, old_term)) = self.bft.new_term_timer {
            if at <= now {
                self.bft.new_term_timer = None;
                self.on_new_term_timer(old_term)?;
            }
        }
        if self.bft.sync_term_timer.is_some_and(|at| at <= now) {
            self.bft.sync_term_timer = None;
            log::info!(target: "consensus", "Trying to sync current term");
            if self.is_view_outdated() {
                self.sync_current_term()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use psibase::{BftConsensus, CftConsensus, ConsensusData, Producer};

    fn producers(names: &[&str]) -> Vec<Producer> {
        names
            .iter()
            .map(|name| Producer {
                name: name.parse().unwrap(),
                auth: Claim::default(),
            })
            .collect()
    }

    /// A prepare that arrives twice is one prepare, also when the second
    /// producer set is CFT and its prepares are not counted. (`Node::confirm`
    /// stores a message when `is_new` says so.)
    #[test]
    fn a_repeated_prepare_is_not_new() {
        let p0 = Rc::new(ProducerSet::new(&ConsensusData::BftConsensus(BftConsensus {
            producers: producers(&["a", "b", "c", "d"]),
        })));
        let seconds = [
            Some(Rc::new(ProducerSet::new(&ConsensusData::CftConsensus(CftConsensus {
                producers: producers(&["a", "b", "c"]),
            })))),
            Some(Rc::new(ProducerSet::new(&ConsensusData::BftConsensus(BftConsensus {
                producers: producers(&["a", "b", "c"]),
            })))),
            None,
        ];
        for p1 in seconds {
            let b: AccountNumber = "b".parse().unwrap();
            let idx0 = p0.get_index(b);
            let idx1 = p1.as_ref().and_then(|p| p.get_index(b));
            let mut info = BlockConfirmations::new(Some(p0.clone()), p1);
            assert!(info.is_new(idx0, idx1, ConfirmType::Prepare));
            info.confirm(idx0, idx1, ConfirmType::Prepare);
            assert!(!info.is_new(idx0, idx1, ConfirmType::Prepare));
        }
    }
}
