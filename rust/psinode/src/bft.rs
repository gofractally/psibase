//! C++ `libraries/net/include/psibase/bft.hpp`, as a node that does not
//! vote runs it: everything that decides which block is the head and which
//! is irreversible.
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
//! Not ported (plan T25), because each needs this node to be a producer:
//! signing anything (`do_prepare`, `do_commit`, `sync_current_term`,
//! `make_view_change`), the view-change timer (`start_timer`,
//! `increase_view`; `maybe_start_timer` still records the term it would
//! have started the timer for), becoming leader, `makeBlockData`.

use crate::blocknet::ProducerState;
use crate::cft::producers_text;
use crate::node::{other, producer_set_eq, same_ptr, Node};
use psibase::{AccountNumber, Checksum256, Claim, TermNum};
use psinode_native::fork_db::{
    order_to_xid, BlockHeaderState, BlockOrder, ConsensusAlgorithm, ForkDb, ForkError, ForkResult,
    ProducerSet,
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
    /// What this node itself confirmed: nothing, ever.
    pub best_confirm: BlockOrder,
    /// C++ `_ready_term`, initially `-1`.
    pub ready_term: TermNum,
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
        }
    }
}

fn is_committed(bft: &BftState, state: &BlockHeaderState) -> bool {
    bft.confirmations
        .get(state.block_id())
        .is_some_and(|c| c.confirmed(ConfirmType::Commit) || c.committed_by_block)
}

/// C++ `bft::on_accept_block` over `cft::on_accept_block`: what the fork
/// database calls for each block it has executed. (A producer would also
/// prepare the block here.)
pub(crate) fn on_accept_block(chain: &mut ForkDb, bft: &mut BftState, state: &BlockHeaderState) -> ForkResult<()> {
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
        if prods.0.algorithm != ConsensusAlgorithm::Bft {
            // _new_term_timer.cancel()
            self.bft.producer_views[0].clear();
            self.bft.producer_views[1].clear();
            return self.cft_set_producers(prods);
        }
        let start_bft = self.active_producers[0]
            .as_ref()
            .is_none_or(|p| p.algorithm != ConsensusAlgorithm::Bft);
        if start_bft {
            log::info!(target: "consensus", "Switching consensus: BFT");
            // Base::cancel(): the CFT timers. (A candidate becomes a follower.)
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
            return Err(other(
                "this node is named as a producer; voting is not implemented",
            ));
        } else if self.state != ProducerState::Shutdown {
            if self.state != ProducerState::Nonvoting {
                log::info!(target: "consensus", "Node is non-voting");
            }
            self.state = ProducerState::Nonvoting;
        }
        if need_view_sync {
            // sync_current_term(): this node has no key to sign a view
            // change with, and its own view is never outdated.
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
        // (As the C++: `prevAccount` is never advanced, so this checks only
        // that no producer is the null account. See NOTES.md, "In the C++".)
        let prev_account = AccountNumber::default();
        if confirms.len() < prods.threshold() {
            return Err(Error::msg(format!(
                "Not enough confirmations: {}/{} ({prods})",
                confirms.len(),
                prods.threshold()
            )));
        }
        for confirm in confirms {
            // mostly to guarantee that the producers are unique
            if prev_account >= confirm.producer {
                return Err(Error::msg("Confirmations must be ordered by producer"));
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
        for i in 0..2 {
            let messages: Vec<Option<ViewChangeMessage>> = self.bft.producer_views[i]
                .iter()
                .filter(|view| view.term == self.current_term)
                .map(|view| view.best_message.as_ref().map(|(_, m)| m.clone()))
                .collect();
            for msg in messages {
                // (A leader keeps the best of these, loads its prepares and
                // announces its own view; a node that does not vote only
                // learns which blocks it is waiting for.)
                let check_state = match &msg {
                    Some(msg) => self.get_subtree_from_view_change(msg)?,
                    None => None,
                };
                if check_state.is_none() {
                    log::debug!(target: "consensus", "Cannot find subtree associated with view change");
                }
            }
        }
        self.bft.pending_blocks.sort();
        self.bft.pending_blocks.dedup();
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

    pub(crate) fn set_view(&mut self, term: TermNum) {
        if term > self.current_term {
            let leader = self.active_producers[0]
                .as_ref()
                .and_then(|p| p.active_producers.keys().nth(self.get_leader_index(term)).copied());
            log::info!(target: "consensus", "view change: term={term} leader={}", leader.map(|l| l.to_string()).unwrap_or_default());
            self.current_term = term;
            self.chain.set_term(term);
            // (A producer announces its view: sync_current_term.)
        }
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
    ) -> bool {
        if self.bft.producer_views[group].is_empty() {
            return false;
        }
        let Some(producers) = self.active_producers[group].clone() else {
            return false;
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
            // (A follower that is the leader of a ready term starts
            // producing here, and a leader that no longer is stops.)
            self.maybe_start_timer();
        }
        result
    }

    fn set_producer_view(
        &mut self,
        term: TermNum,
        prod: AccountNumber,
        claim: &Claim,
        msg: Option<(&SignedMessage<ViewChangeMessage>, &ViewChangeMessage)>,
    ) -> bool {
        let r0 = self.set_producer_view_group(0, term, prod, claim, msg);
        let r1 = self.set_producer_view_group(1, term, prod, claim, msg);
        r0 || r1
    }

    fn do_view_change(&mut self, producer: AccountNumber, claim: &Claim, term: TermNum) {
        if self.set_producer_view(term, producer, claim, None) {
            self.check_view_change_threshold();
        }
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
                // start_timer(): only a leader or follower runs it.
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

    fn check_view_change_threshold(&mut self) {
        let new_term = self.skip_advanced_leaders(self.minimum_viable_view());
        if new_term > self.current_term {
            self.set_view(new_term);
            self.maybe_start_timer();
        }
    }

    fn on_prepare(
        &mut self,
        state: &BlockHeaderState,
        producer: AccountNumber,
        signer: &Claim,
        msg: &SignedMessage<PrepareMessage>,
    ) -> ForkResult<()> {
        if self.confirm(state, producer, signer, ConfirmType::Prepare, Some(msg), None)? && state.order() > self.bft.best_prepared {
            self.bft.best_prepared = state.order();
            self.set_view(state.info.header.term);
            // Fork switch handled by caller. It cannot be handled
            // here because we might already by in the process of
            // switching forks
        }
        // (A producer that can commit the block does so here.)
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
                self.set_view(state.info.header.term);
                self.chain
                    .set_subtree(state.block_id(), "committed by a quorum of producers")?;
            } else {
                // (true: the view-change timer restarts.)
                self.chain.commit(state.block_num())?;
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
        self.set_view(committed.info.header.term);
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
        } else {
            // (true: the view-change timer restarts.)
            self.chain.commit(data.blockNum)?;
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
        self.do_view_change(data.producer, &data.signer, state.info.header.term);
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
        self.do_view_change(data.producer, &data.signer, state.info.header.term);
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
        if self.set_producer_view(data.term, data.producer, &data.signer, Some((msg, data))) {
            self.check_view_change_threshold();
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
