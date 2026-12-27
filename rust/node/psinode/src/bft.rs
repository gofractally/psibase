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
    get_block_num, order_to_xid, BlockHeaderState, BlockOrder, ConsensusAlgorithm, ForkDb,
    ForkError, ForkResult, ProducerSet,
};
use psinode_native::verify_prover::ListedState;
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
    fn confirm(
        &mut self,
        idx: Option<usize>,
        type_: ConfirmType,
        threshold: usize,
    ) -> ConfirmResult {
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

/// What became of the consensus data a block came with
/// (`validate_aux_consensus_data`; gofractally/psibase#2504).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockData {
    /// Verified, and used: stored, and what it proves irreversible is.
    Used,
    /// The node does not hold the state of the block it names: not
    /// looked at further, not used, not stored.
    NotChecked,
    /// It is not data that holds, and why.
    Failed(String),
    /// The data of a block that ends a change of the producers, and this
    /// node could not check it (a failure of its own): the block is not
    /// taken yet.
    CheckNotRun(psinode_native::Error),
}

/// How many times a connection may send consensus data that does not
/// verify (with a block that is taken without it) before it is dropped.
pub const MAX_DATA_FAILURES: u32 = 16;
/// The largest consensus data an ordinary block (one that does not end a
/// change of the producers) is taken with.
pub const MAX_RELAYED_DATA_BYTES: usize = 1 << 20;
pub const TOO_MANY_DATA_FAILURES: &str =
    "this peer sent consensus data that does not verify too many times";

pub struct BftState {
    /// Checks of a block's consensus data that failed and have not been
    /// counted against a connection yet (`Node::count_data_failures`).
    pub data_failures: u32,
    /// Set by `on_accept_block_header` for a block that ends a change of
    /// the producers when the check of its data could not run: the block
    /// is not taken yet (`blocknet::accept_block_header`).
    pub end_block_not_taken: Option<psinode_native::Error>,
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
    /// C++ `_recall_pending`: the view changes of this producer that named
    /// a block the node did not have, by that block (`recall_own_view_change`).
    pub recall_pending: BTreeMap<Checksum256, ViewChangeMessage>,
    /// C++ `_recall_probe`: a test makes the look at an own view change
    /// fail.
    pub recall_probe: Option<fn() -> ForkResult<()>>,
    /// Set while this producer's term is above the term of the blocks
    /// the network commits ([`Node::note_term_ahead`]).
    pub term_ahead: Option<TermAhead>,
    /// The term [`Node::note_term_ahead`] saw last, and the head this
    /// node had when it first saw it.
    pub term_ahead_mark: Option<(TermNum, psibase::BlockNum)>,
    /// Leaves of a leader this node did not act on because it was not
    /// connected to a quorum of the producers (`doc/consensus/leaving.md`).
    pub leaves_ignored: u64,
    /// Leaves this node did not send, as a leader that stops, for the
    /// same reason.
    pub leaves_not_sent: u64,
}

/// A BFT producer signs only blocks of its own term, and a term is never
/// lowered. A producer whose term is above the one the network commits
/// in signs nothing until the others come to its term or past it (the
/// next view change): https://github.com/gofractally/psibase/issues/2479
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermAhead {
    /// This producer's term.
    pub term: TermNum,
    /// The term of the newest irreversible block.
    pub committed_term: TermNum,
    /// The first block the network built in the lower term after this
    /// producer was seen in its term.
    pub since: psibase::BlockNum,
}

/// C++ `recall_pending_limit`.
pub const RECALL_PENDING_LIMIT: usize = 16;

impl Default for BftState {
    fn default() -> BftState {
        BftState {
            data_failures: 0,
            end_block_not_taken: None,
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
            recall_pending: BTreeMap::new(),
            recall_probe: None,
            term_ahead: None,
            term_ahead_mark: None,
            leaves_ignored: 0,
            leaves_not_sent: 0,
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
pub(crate) fn on_accept_block(
    chain: &mut ForkDb,
    bft: &mut BftState,
    state: &BlockHeaderState,
) -> ForkResult<()> {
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
    /// not BFT to `cft`. (Public for the tests.)
    pub fn set_producers(
        &mut self,
        prods: (Rc<ProducerSet>, Option<Rc<ProducerSet>>),
    ) -> ForkResult<()> {
        // What this producer promised before the process was restarted, or
        // under the name it has just been given (C++: `load_producers` and
        // `set_producer_id`, both right before `set_producers`, which can
        // already send a view change).
        self.load_consensus_record()?;
        if prods.0.algorithm != ConsensusAlgorithm::Bft {
            self.bft.new_term_timer = None;
            self.bft.producer_views[0].clear();
            self.bft.producer_views[1].clear();
            // (no BFT set: nothing is held for its peers' answers)
            self.cft.record.recall_hold_over();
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
        // Whether this call makes the node a producer of a set that it was
        // not a producer of before the call. The sets are compared by what
        // they say (the algorithm, the names and their keys), not as
        // objects: two heads with the same producers have two objects.
        // Only that starts the time for its peers' answers again: see
        // `recall_holds`.
        let recall_new_set = self.cft.record.recall_open && {
            let me = self.self_;
            let was_member_of = |set: &ProducerSet| {
                (0..2).any(|group| {
                    !self.bft.producer_views[group].is_empty()
                        && self.active_producers[group].as_ref().is_some_and(|p| {
                            p.is_producer(me)
                                && p.algorithm == set.algorithm
                                && p.active_producers == set.active_producers
                        })
                })
            };
            [Some(&prods.0), prods.1.as_ref()]
                .into_iter()
                .flatten()
                .any(|set| set.is_producer(me) && !was_member_of(set))
        };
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
        // (A producer without a record that has not asked under this name
        // yet, or that is a producer of a set it was not in before, asks
        // now: see `recall_holds`.)
        let recall_starts = self.cft.record.recall_open
            && self.is_producer(self.self_)
            && (self.cft.record.recall_asked.is_none() || recall_new_set);
        if recall_starts {
            need_view_sync = true;
        } else if !(self.cft.record.recall_open && self.is_producer(self.self_)) {
            // (no producer: nothing is held, and the time of a hold that
            // was running is counted)
            self.cft.record.recall_hold_over();
        }
        if need_view_sync {
            // A producer without a record asks first: its first signature
            // waits for the answers ("What this producer signed before",
            // WHEN), so `sync_current_term` below signs nothing yet. For
            // every other node the order is what it was. The time for the
            // answers counts from here only if the node has become a
            // producer of a set it was not in (`recall_new_set`), or has
            // not asked yet. This is also reached when nothing of that
            // kind happened: a fork switch between heads with equal sets,
            // and every call during joint consensus (the condition on the
            // second set above). Then the question is put again and the
            // time that runs is left as it is.
            let asks_first = self.cft.record.recall_open;
            if asks_first {
                self.multicast(&Message::RequestView(RequestViewMessage {}));
                if recall_starts {
                    self.recall_was_asked();
                }
            }
            self.sync_current_term()?;
            if !asks_first {
                self.multicast(&Message::RequestView(RequestViewMessage {}));
            }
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
    /// of the message `M{id, producer, claim}` rebuilt here. `revision`:
    /// the auth state of the producers who signed, with its list.
    fn verify_msig(
        &self,
        prepare: bool,
        revision: ListedState,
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
    revision: ListedState,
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
    fn next_auth_revision(state: &BlockHeaderState) -> Result<ListedState, Error> {
        state
            .next_producers
            .as_ref()
            .and_then(|next| next.auth_state.borrow().clone())
            .map(|auth| auth.listed())
            .ok_or_else(|| Error::msg("Auth services not loaded"))
    }

    fn verify_irreversible_signature(
        &self,
        commits: &BlockConfirm,
        state: &BlockHeaderState,
    ) -> Result<(), Error> {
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
            self.verify_msig(
                false,
                Self::next_auth_revision(state)?,
                state.block_id(),
                next_commits,
                next,
            )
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
        let idx1 = p1
            .as_ref()
            .and_then(|p| p.get_index_with_claim(producer, signer));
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
            self.confirm(
                state,
                confirm.producer,
                &claim,
                ConfirmType::Commit,
                None,
                Some(&msg),
            )?;
        }
        Ok(())
    }

    fn add_block_confirm(
        &mut self,
        commits: &BlockConfirm,
        state: &BlockHeaderState,
    ) -> ForkResult<()> {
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
        // The leader's view change sets the limit the view is ready under
        // (`is_term_ready` compares `(best_prepared_term, best_prepared)`),
        // so its term must be one this node has checked. Below, with a
        // state, the term is the block's and the prepares are a quorum
        // (`validate_view_change`). In the two cases that start the view
        // from this node's last irreversible block nothing is proven.
        // What makes starting there safe is that the irreversible block is
        // at least as good as the block the leader says it has prepared:
        // so the term it names must not be above the irreversible block's.
        // (The block it names, if any, is at or below that block.) A
        // producer that has signed a commit for a later block holds a pair
        // above that limit, and is not counted. With a higher term a
        // leader could raise the limit above every honest view change and
        // start the view below a block that a quorum has signed commits
        // for. (gofractally/psibase#2450; C++ `get_subtree_from_leader`,
        // the same rule.)
        let unproven = |node: &Node, what: &str| -> ForkResult<Option<BlockHeaderState>> {
            let root = committed(node)?;
            let limit = root.as_ref().map_or(0, |state| state.info.header.term);
            if leader_msg.best_prepared_term > limit {
                log::debug!(target: "consensus", "invalid view change of the leader of term {}: {what} in term {}, above the irreversible block's term {limit}", node.current_term, leader_msg.best_prepared_term);
                return Ok(None);
            }
            Ok(root)
        };
        if id == Checksum256::default() {
            state = unproven(self, "no block")?;
            if state.is_none() {
                return Ok(None);
            }
        } else if let Some(s) = &state {
            // check prepares
            if !self.validate_view_change(s, leader_msg) {
                log::debug!(target: "consensus", "View change validation failed");
                return Ok(None);
            }
        }
        if state.is_none() {
            if self.chain.get_block_id(psibase::get_block_num(&id))? == id {
                // The block is irreversible here and its state is gone.
                // (An honest leader that still has the state sends the
                // block's term and the prepares; one that has dropped it
                // too sends term 0, `make_view_change`. Both are at or
                // below the irreversible block's term.)
                state = unproven(self, "an irreversible block")?;
                if state.is_none() {
                    return Ok(None);
                }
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
    fn get_subtree_from_view_change(
        &mut self,
        msg: &ViewChangeMessage,
    ) -> ForkResult<Option<BlockHeaderState>> {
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
                Some(next) if next.algorithm == ConsensusAlgorithm::Bft => {
                    match &msg.nextPrepares {
                        Some(next_prepares) => {
                            self.verify_msig(
                                true,
                                Self::next_auth_revision(state)?,
                                state.block_id(),
                                next_prepares,
                                next,
                            )?;
                        }
                        None => {
                            log::warn!(target: "consensus", "invalid view change: missing nextPrepares");
                            return Ok(false);
                        }
                    }
                }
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
                        if best_view_change.as_ref().is_none_or(|(best, _)| {
                            best.by_best_prepared() < msg.by_best_prepared()
                        }) {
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
    pub(crate) fn skip_advanced_leaders(&self, mut new_term: TermNum) -> TermNum {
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
            let leader = self.active_producers[0].as_ref().and_then(|p| {
                p.active_producers
                    .keys()
                    .nth(self.get_leader_index(term))
                    .copied()
            });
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
    fn compare_view_change(
        producers: &ProducerSet,
        lhs: &ViewChangeMessage,
        rhs: &ViewChangeMessage,
    ) -> bool {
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
                    if self.is_term_ready_now()?
                        && !self.leading_forks_confirmed()?
                        && self.save_consensus_record()
                    {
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
    // (C++ `bft.hpp`, the same words.)
    //
    // A producer normally knows what it has signed from its record. One
    // that lost the record (and waited, `consensus_record.rs` `RecordState`) starts
    // from its head and from what a threshold of the others say. Its
    // peers still hold messages it signed: its view change
    // (send_all_view_changes, at connect and when asked), and its
    // prepares and commits of the blocks they send it
    // (post_send_block). Some of what those say can be taken back, and
    // some cannot. The line between the two is whether the message is
    // tied to THIS chain.
    //
    // WHO. Only a producer that was found without a record and has not
    // signed since (`RecordState::recall_open`). A producer that has its record
    // takes nothing from any of this: the record holds everything it
    // signed, and a replay of its own old messages changes nothing in
    // it and writes nothing. Every function below starts with that
    // test.
    //
    // WHAT IS TIED TO THIS CHAIN, and is taken:
    //
    // - Its own prepare or commit of a block that this node has
    //   (recall_own_confirm). The message names the block by id, the id
    //   covers the block's whole history, and the block is in this
    //   node's fork database: it was signed for this chain. The key
    //   must be this producer's key at the block (validate_producer)
    //   and its key now (is_own_key: a name that was registered again
    //   under another key is another signer). Then the block is one
    //   this producer confirmed (best_confirm: it prepares nothing that
    //   conflicts with it in that view, is_forbidden_fork), and it was
    //   in the block's view when it signed: it is in that view if it
    //   was in an earlier one. Both are exactly what its record would
    //   have said.
    //   A commit also says that it had seen the block prepared. That
    //   is NOT taken from the commit: best_prepared is what view
    //   changes name, and a view change that names a block must carry
    //   a quorum of prepares (validate_view_change at the peers); a
    //   leader that named a block it cannot prove would lose its view.
    //   The prepares come the ordinary way (the peers send them with
    //   the block, or in the view change below).
    //
    // - From its own view change, the block it named as prepared with
    //   the prepares, if this node has the block and the prepares are a
    //   quorum of the block's producers (recall_own_view_change; the
    //   same test a leader's view change must pass,
    //   validate_view_change). They are then counted as prepares that
    //   arrive are (load_prepares, on_prepare). Nothing in that rests
    //   on who sent the view change or what else it says: a quorum of
    //   prepares for a block of this chain is a fact about this chain,
    //   and any peer could have sent the prepares one by one. What it
    //   buys: the view change this producer signs next names no worse
    //   block than the one its peers hold. (Of two view changes of one
    //   producer for one view the others keep the one that is easier to
    //   satisfy, compare_view_change: one that named a worse block
    //   would replace the old one, and the block could then be left
    //   out of the next view although this producer had committed it.)
    //   If the node does not have the block yet (it is still
    //   syncing), the view change is kept and looked at again when the
    //   block arrives (`BftState::recall_pending`, `on_accept_block_header`). Not in
    //   producer_views: that holds one view change for a producer, the
    //   one with the highest view, and a view change from elsewhere
    //   with a higher number would push this one out. A few are kept,
    //   by the block they name, first come; a peer that holds more than
    //   that many view changes of this producer from other chains can
    //   fill the places before the right one comes, and then nothing
    //   is taken, which is where a node is without any of this.
    //
    // WHAT IS NOT TIED TO THIS CHAIN, and is not taken: the VIEW of its
    // own view change. A ViewChangeMessage is signed over its type and
    // its fields (`psinode-net`, as the C++ `routing_base.hpp`
    // `verify_signature`): no chain id, no producer set. The term in it
    // is a bare number. A producer that uses its key on a second chain
    // (a test network, a chain booted again, a chain forked from this
    // one) has signed view changes there, and anybody who has one can
    // send it here; it verifies, and is_own_key says the key is this
    // producer's. An earlier version of this code entered the view such
    // a message named. One replay with a huge term then moved the node
    // to a view the chain will not reach, its next save recorded it,
    // and nothing brings a single producer back: its liveness was in
    // the hands of anyone holding one old message from elsewhere, and
    // that included producers that had their record. The block named
    // in the message does not help: a chain forked from this one shares
    // blocks with it, so a known block with good prepares can stand
    // beside a foreign term. So the view is entered only on evidence
    // that is tied to the chain: this producer's own prepare or commit
    // of a block here (above), or what moves every node (a quorum of
    // prepares or commits for a block, more than a third of the
    // producers ahead).
    //
    // WHAT THAT LEAVES OPEN, plainly. This producer announced a view
    // that the others never entered, and lost its record. They keep its
    // view change (a view can last for days), and it counts toward that
    // view's quorum when they get there (is_term_ready), with the best
    // prepared block it named then. Back in the view below, the
    // producer can prepare and commit a block there; its old view
    // change does not name that block, and with f Byzantine producers
    // the next view can start from a root that excludes a block that
    // was committed with this producer's signature. The wait is what
    // stands against that (the view below has to stay undecided for
    // the whole wait, and the others have to stay out of the announced
    // view for it), and nothing else does. Closing it takes a signed
    // message that names its chain: the chain id (and the producer
    // set's epoch) in the bytes that are signed. That is a change of
    // the consensus format, for all nodes at once, and is left to the
    // team.
    //
    // WHAT A PEER CAN AND CANNOT DO with this producer's signed messages
    // from another chain (it may be Byzantine):
    // - To a producer that has its record: nothing through this code.
    //   (As before this code existed, any view change that verifies
    //   under a producer's current key is noted in producer_views, at
    //   every node, whatever chain it was signed for: the same missing
    //   chain id. One producer's entry moves nobody; more than a third
    //   of the producers' entries move everybody,
    //   check_view_change_threshold. Not new, and not cured here.)
    // - To a producer without a record: it cannot move its view (the
    //   term of a view change is not used). It cannot make it name a
    //   prepared block that is not prepared on this chain (the block
    //   must be here and the prepares must be a quorum of its
    //   producers). It cannot give it a confirmed block: prepares and
    //   commits of the other chain name blocks this node does not
    //   have, and are dropped before they get here (recv). A chain that
    //   shares blocks with this one shares them up to the fork; what
    //   was signed for a shared block was signed for this chain too.
    //   (A block is no more tied to a chain by its signature than a
    //   view change is. But a block of another chain that this node
    //   accepts descends from this node's last irreversible block and
    //   is signed by this chain's producer of its view: to every node
    //   it is a block of this chain, and a set of producers that signs
    //   two chains from one such block has signed two forks of one
    //   chain. That is the fault the protocol counts, not a hole in
    //   this code.)
    // - With this producer's own messages of THIS chain, to a producer
    //   without a record: it can replay them. The worst that does is
    //   put it in the highest view in which it ever prepared or
    //   committed a block that this node has, bound to the best such
    //   block: where it promised to be.
    //
    // WHEN. The messages have to arrive before this producer signs
    // again, and the wait does not see to that by itself: it counts
    // from when the name was taken, and a node that syncs from an old
    // state can be past its wait before it knows that it is a producer
    // with the key it holds (before that is_own_key says no, and what
    // the peers sent at connect was not looked at). So the first
    // signature of a producer without a record also waits until
    // `RecordState::recall_answer_time` has passed since this node last asked
    // its peers for their view changes as a producer of the set
    // (set_producers asks, RequestViewMessage, whenever the node
    // becomes a producer or the set changes, and the peers answer with
    // all they hold; recall_holds). That is a fixed time after an
    // event of this chain, ten seconds: peers that do not answer do
    // not make it longer, and nothing a peer sends starts it again. It
    // counts again only when the node becomes a producer of a set it
    // was not a producer of (set_producers, recall_new_set: the
    // producers or the keys differ), not each time the sets are set:
    // that happens at a fork switch between heads with equal sets,
    // and every time they are set during joint consensus. A change of the set
    // is in a block, which the leader of a view signs: no bare
    // message of a peer does it, but a leader can, and forks with
    // different sets can alternate. So all of it is bounded together:
    // the time held since this producer was found without a record,
    // over all the times it was asked, is no more than
    // `RecordState::recall_hold_limit` (`recall_answer_time` +
    // `recall_sync_time`); after that it signs.
    // The time is not an option: it is not a judgement about the
    // operator's network like the wait, only the time for a round
    // trip, and a producer that is slower than that is told by its
    // peers' later messages no more than it would be in any case.
    // The answer can name a block that the node does not have yet: it
    // is still syncing (the state in which it became a producer can be
    // far behind the head). Then the first signature waits for that
    // block too, while the node's head is below the block's height,
    // and for no more than `RecordState::recall_sync_time` (five minutes)
    // after the answers' time: a view change from another chain names
    // a block that never comes, and may cost that time once, not
    // more. When the head has reached the height without the block,
    // the block is not on the chain this node follows, and nothing
    // waits for it.
    // What all of this does not cover: a peer that connects later, a
    // sync that takes longer than that, or a view change that arrives
    // after the first signature. Then the producer has signed, its
    // record is the truth from there on, and what a peer holds from
    // before is not taken.
    pub fn is_own_key(&self, claim: &Claim) -> bool {
        (0..2).any(|group| {
            !self.bft.producer_views[group].is_empty()
                && self.active_producers[group]
                    .as_ref()
                    .is_some_and(|p| p.get_index_with_claim(self.self_, claim).is_some())
        })
    }

    fn recall_own_view_change(&mut self, data: &ViewChangeMessage) -> ForkResult<()> {
        if !self.cft.record.recall_open
            || data.producer != self.self_
            || !self.is_own_key(&data.signer)
        {
            return Ok(());
        }
        // (The term is not looked at: see above.)
        let id = data.best_prepared;
        // A view change that names no block has nothing in it that is tied
        // to a chain, and nothing is taken from it.
        if id == Checksum256::default() {
            return Ok(());
        }
        // Not a block of this chain as far as this node has it. If it
        // arrives, `on_accept_block_header` comes back here.
        let Some(state) = self.chain.get_state(&id).cloned() else {
            if get_block_num(&id) > self.chain.commit_index()
                && (self.bft.recall_pending.len() < RECALL_PENDING_LIMIT
                    || self.bft.recall_pending.contains_key(&id))
            {
                self.bft.recall_pending.insert(id, data.clone());
            }
            return Ok(());
        };
        if state.producers.algorithm != ConsensusAlgorithm::Bft {
            return Ok(());
        }
        if state.order() <= self.bft.best_prepared {
            return Ok(());
        }
        // (a test makes the validation fail in a way that
        // `validate_view_change` does not turn into "no")
        if let Some(probe) = self.bft.recall_probe {
            probe()?;
        }
        if !self.validate_view_change(&state, data) {
            return Ok(());
        }
        log::warn!(
            target: "consensus",
            "{} has named {} as prepared before (a peer holds its view change), and the prepares are a quorum for that block of this chain: its view changes name no worse block",
            self.self_,
            crate::node::hex(&id)
        );
        self.load_prepares(&state, data)
    }

    /// A block has arrived: the view change that named it is looked at
    /// again.
    fn recall_own_view_changes(&mut self, arrived: &Checksum256) -> ForkResult<()> {
        if !self.cft.record.recall_open {
            self.bft.recall_pending.clear();
            return Ok(());
        }
        // The caller is accepting a block (`on_accept_block_header`), and
        // what is tried here must never cost that block. The look at the
        // view change verifies signatures (which runs a service) and counts
        // the prepares; whatever error comes out of it is the attempt's
        // own: the entry is gone (`remove`), and nothing was taken from it.
        match self.bft.recall_pending.remove(arrived) {
            Some(data) => {
                let attempt = self.recall_own_view_change(&data);
                self.recall_guarded(attempt)
            }
            None => Ok(()),
        }
    }

    /// C++ `recall_guarded`: an attempt to take something back fails for
    /// itself only, not for the block or the message that it was made for.
    /// One thing passes: a consensus failure, which is the node's halt and
    /// no failure of the attempt (the prepares that are taken are counted
    /// like prepares that arrive, and what follows from a quorum is the
    /// same).
    fn recall_guarded(&self, attempt: ForkResult<()>) -> ForkResult<()> {
        match attempt {
            Ok(()) => Ok(()),
            Err(ForkError::ConsensusFailure) => Err(ForkError::ConsensusFailure),
            Err(e) => {
                log::warn!(
                    target: "consensus",
                    "A view change of {} that a peer holds could not be looked at, and nothing is taken from it: {e}",
                    self.self_
                );
                Ok(())
            }
        }
    }

    /// \pre the block is one this node has, and the signer is a key of the
    /// producer at that block (`validate_producer`)
    pub fn recall_own_confirm(
        &mut self,
        state: &BlockHeaderState,
        producer: AccountNumber,
        claim: &Claim,
    ) -> ForkResult<()> {
        if !self.cft.record.recall_open || producer != self.self_ || !self.is_own_key(claim) {
            return Ok(());
        }
        if state.order() > self.bft.best_confirm {
            log::warn!(
                target: "consensus",
                "{} has signed for block {} of view {} before (a peer holds the message): it signs for nothing that conflicts with it in that view",
                self.self_,
                crate::node::hex(state.block_id()),
                state.info.header.term
            );
            self.bft.best_confirm = state.order();
        }
        if state.info.header.term > self.current_term {
            log::warn!(
                target: "consensus",
                "{} was in view {} when it signed for that block, and this node had it in view {}: it is in view {} and signs nothing for an earlier one",
                self.self_,
                state.info.header.term,
                self.current_term,
                state.info.header.term
            );
            self.set_view(state.info.header.term)?;
        }
        Ok(())
    }

    fn do_view_change(
        &mut self,
        producer: AccountNumber,
        claim: &Claim,
        term: TermNum,
    ) -> ForkResult<()> {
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
        if self.confirm(
            state,
            producer,
            signer,
            ConfirmType::Prepare,
            Some(msg),
            None,
        )? {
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
            aggregate: None,
            nextAggregate: None,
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
            if let (Some(next), Some(next_commits)) =
                (&state.next_producers, &mut result.nextCommits)
            {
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
            .set_verified_block_data(state.block_id(), psio::to_pssz(&result))?;
        Ok(())
    }

    /// (Public for the tests.)
    pub fn verify_commit(&self, state: &BlockHeaderState) -> ForkResult<()> {
        // The test is "the committed block is not an ancestor of the best
        // prepared block", and `is_ancestor` answers no when it cannot walk
        // back from the prepared block because this node does not have it
        // (a producer that read `best_prepared` back from its record, with
        // a database older than the record: `restored_prepared`). That
        // case raises the failure too. It can be a false alarm (the
        // committed block may be behind the prepared one), but the other
        // possibility is the real one: a quorum committed B while this
        // producer holds a quorum of prepares, possibly its own commit, for
        // a block that does not descend from B, which is the evidence that
        // the fault threshold was exceeded, and a node that went on would
        // follow B without a word.
        // A check that tells the two apart would be deferred: remember the
        // commit that cannot be verified, and raise the failure when it can
        // be decided (the commit index reaches the prepared block's height
        // with another id there, or the prepared block arrives and does
        // not link to the committed one). That is a change of its own and
        // is not made here.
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
        if self.confirm(
            state,
            producer,
            signer,
            ConfirmType::Commit,
            None,
            Some(msg),
        )? {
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
    ///
    /// What became of the data: used, not checked (the block it names is
    /// irreversible here and its state is gone), or failed. An error is
    /// the node's own (the store), not the data's.
    pub(crate) fn validate_aux_consensus_data(
        &mut self,
        state: &BlockHeaderState,
        aux: &[u8],
    ) -> ForkResult<BlockData> {
        use crate::snapshot::{confirm_counts, too_many_signatures, verify_block_data_of};
        let header = &state.info.header;
        // Data fails only where a check ANSWERS no. A failure of the
        // node's own under a check (the engine, a timeout, work put off)
        // says nothing of the data or of the peer: the data is not
        // checked, so not used and not kept, the block is taken as it
        // came, and nothing is counted against the connection. A failure
        // of the store stops the node, as anywhere.
        fn answer(
            chain: &mut ForkDb,
            state: &BlockHeaderState,
            e: psinode_native::Error,
        ) -> ForkResult<BlockData> {
            match e {
                psinode_native::Error::Other(_) => Ok(BlockData::Failed(e.to_string())),
                e => {
                    chain.block_data_not_checked(
                        state,
                        "the consensus data it came with was not checked",
                        e.clone(),
                    )?;
                    // The one block that needs its data is never held
                    // without a checked proof: it is not taken yet.
                    if state.needs_irreversible_signature() && !state.single_producer() {
                        Ok(BlockData::CheckNotRun(e))
                    } else {
                        Ok(BlockData::NotChecked)
                    }
                }
            }
        }
        // L1: the block that ends a change (and is not a one-producer
        // block) is the one block that needs its data, and the data is
        // held to the whole check as the block arrives, against the
        // block's OWN two sets (it holds the set before as current and
        // the set after as next, and the block its data names is under
        // the same two): whether or not the node still holds the state
        // of the block named.
        let end = state.needs_irreversible_signature() && !state.single_producer();
        if end {
            let checked = psinode_native::fork_db::block_data_fault::take()
                .and_then(|()| verify_block_data_of(&self.chain, state, aux));
            if let Err(e) = checked {
                return answer(&mut self.chain, state, e);
            }
        }
        // L2, the part that needs no state. First of all, before anything
        // is unpacked: the data of a block that does not need it is no
        // larger than a node sends on (data that cannot be checked here
        // goes on with its block as it came). Not for the end of a
        // change: its data is bounded by the sets it was checked against.
        if !end && aux.len() > MAX_RELAYED_DATA_BYTES {
            return Ok(BlockData::Failed(format!(
                "the consensus data of block {} is larger than a node sends on",
                header.blockNum
            )));
        }
        // Then: exactly a `BlockConfirm`, of a block from the carrier's
        // `commitNum` to the carrier.
        let (named, commits, next_commits) = match confirm_counts(aux) {
            Ok(counts) => counts,
            Err(e) => return answer(&mut self.chain, state, e),
        };
        if !(named >= header.commitNum && named <= header.blockNum) {
            return Ok(BlockData::Failed("blockNum out of range".to_string()));
        }
        let mut committed = state.clone();
        while committed.block_num() > named {
            match self.chain.get_state(&committed.info.header.previous) {
                Some(prev) => committed = prev.clone(),
                // The node does not hold the state of the block named (it
                // is irreversible here and let go). The data of an end
                // block has been checked above and is kept under the end
                // block; any other data is not checked, not used and not
                // kept, and the block goes on with it as it came (no
                // larger than `MAX_RELAYED_DATA_BYTES`, above).
                None if end => return Ok(BlockData::Used),
                None => return Ok(BlockData::NotChecked),
            }
        }
        // The sets are known: more signatures than they have producers
        // cannot hold, and nothing is unpacked for them.
        let sets_next = committed
            .next_producers
            .as_ref()
            .map_or(0, |next| next.size());
        if commits > committed.producers.size() || next_commits.unwrap_or(0) > sets_next {
            return Ok(BlockData::Failed(too_many_signatures(header.blockNum)));
        }
        let data: BlockConfirm = match psibase::exact_pssz(aux) {
            Ok(data) => data,
            Err(e) => return Ok(BlockData::Failed(e.to_string())),
        };
        if !end {
            let checked = psinode_native::fork_db::block_data_fault::take()
                .and_then(|()| self.verify_irreversible_signature(&data, &committed));
            if let Err(e) = checked {
                return answer(&mut self.chain, state, e);
            }
        }
        self.add_block_confirm(&data, &committed)?;
        if committed.producers.algorithm == ConsensusAlgorithm::Bft {
            self.chain
                .set_verified_block_data(committed.block_id(), aux.to_vec())?;
        }
        // Ensure that the committed block is a candidate for the best block
        self.set_view(committed.info.header.term)?;
        if !self.chain.in_best_chain(&committed.xid()) {
            self.verify_commit(&committed)?;
            // gofractally/psibase#2468.
            // The commits of a quorum have the effect they have when they
            // arrive as messages (`on_commit`): fork choice is confined to
            // the descendants of the block they commit. Without this the
            // block is irreversible in the node's books and never its
            // head, where the last `set_subtree` named a block that it
            // does not descend from (a block the node holds as prepared on
            // a fork that the producers left): the blocks on it are stored
            // "outside current tree", none is a candidate, none is
            // executed, and `on_accept_block` below never commits. A node
            // that is sent no commit messages (they go to the producers)
            // stayed on its fork for good. The proof was verified above
            // against the producers in force at the committed block, both
            // sets of a joint consensus.
            // (The C++ has this line commented out since 5f828dc71,
            // "Rework consensus to ensure convergence", with no reason
            // given: `validate_aux_consensus_data`, bft.hpp.)
            self.chain.set_subtree(
                committed.block_id(),
                "made irreversible by a subsequent block",
            )?;
            // fork switch will be handled by the caller
            let entry = self
                .bft
                .confirmations
                .entry(*committed.block_id())
                .or_insert_with(|| {
                    BlockConfirmations::new(
                        Some(state.producers.clone()),
                        state.next_producers.clone(),
                    )
                });
            // Signal to on_accept_block that it should commit this block
            // as soon as it is applied.
            entry.committed_by_block = true;
        } else if self.chain.commit(data.blockNum)? {
            self.start_timer();
        }
        if committed.order() > self.bft.best_prepared {
            self.bft.best_prepared = committed.order();
        }
        Ok(BlockData::Used)
    }

    /// C++ `consensus().on_accept_block_header`: `bft`, then `cft`.
    pub(crate) fn on_accept_block_header(&mut self, id: &Checksum256) -> ForkResult<()> {
        let Some(state) = self.chain.get_state(id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm == ConsensusAlgorithm::Bft {
            if !is_leader_of(
                &state.producers,
                state.info.header.term,
                state.info.header.producer,
            ) {
                return Err(other("Wrong producer"));
            }
            let block = self
                .chain
                .get(id)?
                .ok_or_else(|| other("the block of a state is missing"))?;
            let end = state.needs_irreversible_signature() && !state.single_producer();
            if let Some(aux) = &block.block.auxConsensusData {
                match self.validate_aux_consensus_data(&state, aux)? {
                    // A proof that this node has verified stays with the
                    // block from here on, across a restart too: what it
                    // has sent with a proof it never sends without.
                    BlockData::Used => self.chain.keep_block_proof(id)?,
                    // (L3: nothing is stored from data that was not
                    // checked)
                    BlockData::NotChecked => {}
                    // The end of a change whose data this node could not
                    // check: nothing its header asks for is done, here or
                    // below; the caller leaves the block untaken and has
                    // this run again (gofractally/psibase#2500).
                    BlockData::CheckNotRun(e) => {
                        self.bft.end_block_not_taken = Some(e);
                        return Ok(());
                    }
                    // The end of a change whose data does not hold is not
                    // taken from this peer: the block is not kept and not
                    // marked invalid, so the same block with true data,
                    // from another peer, is taken.
                    BlockData::Failed(e) if end => return Err(other(e)),
                    // Any other block is taken without the data: the copy
                    // the node holds and sends on has none.
                    BlockData::Failed(e) => {
                        log::debug!(target: "consensus", "the consensus data of block {} does not verify and is not used: {e}", state.block_num());
                        self.chain.drop_block_data(id)?;
                        self.bft.data_failures += 1;
                    }
                }
            } else if !(state.single_producer() || !state.needs_irreversible_signature()) {
                // Allow most signatures to be pruned, but don't advance
                // irreversibility until we receive a valid set of signatures
                return Err(other("Missing irreversibility proof"));
            }
            if self.bft.pending_blocks.binary_search(id).is_ok() {
                self.set_root()?;
            }
            self.recall_own_view_changes(id)?;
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
        self.validate_producer(
            &state.producers,
            state.next_producers.as_ref(),
            data.producer,
            &data.signer,
        )?;
        self.recall_own_confirm(&state, data.producer, &data.signer)?;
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
        self.validate_producer(
            &state.producers,
            state.next_producers.as_ref(),
            data.producer,
            &data.signer,
        )?;
        self.recall_own_confirm(&state, data.producer, &data.signer)?;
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
        // (if this fails, the message is still a view change like any
        // other)
        let attempt = self.recall_own_view_change(data);
        self.recall_guarded(attempt)?;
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
                Some((crate::clock::now() + self.bft.timeout, self.current_term));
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

    /// Notes whether this producer's term is above the term of the blocks
    /// the network commits, after anything that moved the head or the
    /// irreversible block. Such a producer can prepare and commit nothing
    /// (`can_prepare`, `can_commit`: the block's term must be its own).
    /// That is so when blocks that came after this producer took its term
    /// are irreversible with a lower term: two of them, since a block the
    /// old leader made as the view changed can still become irreversible.
    /// Said once when it begins and once when it ends, and in the status.
    pub(crate) fn note_term_ahead(&mut self) {
        let signs = (self.state == ProducerState::Leader || self.state == ProducerState::Follower)
            && self.active_producers[0].as_ref().is_some_and(|p| {
                p.algorithm == ConsensusAlgorithm::Bft && p.is_producer(self.self_)
            });
        let head = self.chain.get_head().blockNum;
        if !signs
            || self
                .bft
                .term_ahead_mark
                .is_none_or(|(term, _)| term != self.current_term)
        {
            if let Some(was) = self.bft.term_ahead.take() {
                log::info!(target: "consensus",
                    "This producer was in term {} while the network committed in term {} (from block {}): that is over, its term is {} now",
                    was.term, was.committed_term, was.since, self.current_term);
            }
            self.bft.term_ahead_mark = signs.then_some((self.current_term, head));
            return;
        }
        let (_, seen_at) = self.bft.term_ahead_mark.expect("checked");
        let committed = self.chain.commit_index();
        let Some(committed_term) = self.chain.get_block_id(committed).ok().and_then(|id| {
            self.chain
                .get_state(&id)
                .map(|state| state.info.header.term)
        }) else {
            return;
        };
        if committed_term >= self.current_term {
            if let Some(was) = self.bft.term_ahead.take() {
                log::info!(target: "consensus",
                    "This producer was in term {} while the network committed in term {} (from block {}): the network commits in term {committed_term} now, and this producer signs again",
                    was.term, was.committed_term, was.since);
            }
            // (blocks of a lower term that become irreversible after
            // this are not what the network builds now)
            self.bft.term_ahead_mark = Some((self.current_term, head));
            return;
        }
        if committed < seen_at + 2 {
            return;
        }
        match &mut self.bft.term_ahead {
            Some(ahead) => ahead.committed_term = committed_term,
            None => {
                let ahead = TermAhead {
                    term: self.current_term,
                    committed_term,
                    since: seen_at + 1,
                };
                log::warn!(target: "consensus",
                    "This producer is in term {} and the network commits blocks of term {} (from block {} on): it can prepare and commit nothing until the other producers come to its term, at their next view change. A term is never lowered",
                    ahead.term, ahead.committed_term, ahead.since);
                self.bft.term_ahead = Some(ahead);
            }
        }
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
        // possibly a few that arrived since. (There is no entry in
        // `confirmations` after a restart, until a prepare arrives.) The
        // recorded lists are taken whenever they prove the block and the
        // ones in memory do not, both lists: a quorum of the first set
        // that arrived since can hold less than a quorum of the next set,
        // and the record, which is written from this, must never have a
        // proof replaced by less. (`proves_prepared` also says no to
        // recorded lists of the wrong shape: the empty ones written while
        // the block's state was not there, `fill_prepared_proof`.)
        let record = &self.cft.record;
        if record.proof_id == *state.block_id() && !Self::proves_prepared(state, &result) {
            let recorded = ViewChangeMessage {
                prepares: record.proof_prepares.clone(),
                nextPrepares: record.proof_next_prepares.clone(),
                ..result.clone()
            };
            if Self::proves_prepared(state, &recorded) {
                result = recorded;
            }
        }
        result
    }

    /// C++ `bft::fill_consensus_record`: the prepares of `best_prepared`
    /// for the record, and remembered as the proof last recorded.
    pub(crate) fn fill_prepared_proof(
        &mut self,
        record: &mut crate::consensus_record::ConsensusRecord,
    ) {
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

    /// C++ `proves_prepared`: whether the prepares of a view change are
    /// those of a quorum of the block's producers, and of the next set's
    /// too where the block has a BFT next set; what `validate_view_change`
    /// asks of it at the peers, without the signatures (they were verified
    /// when the prepares arrived).
    fn proves_prepared(state: &BlockHeaderState, view_change: &ViewChangeMessage) -> bool {
        // (sorted by producer: `make_view_change_for`)
        fn distinct(confirms: &[ProducerConfirm]) -> usize {
            let mut n = 0;
            for (i, confirm) in confirms.iter().enumerate() {
                if i == 0 || confirms[i - 1].producer != confirm.producer {
                    n += 1;
                }
            }
            n
        }
        if distinct(&view_change.prepares) < state.producers.threshold() {
            return false;
        }
        let next_bft = state
            .next_producers
            .as_ref()
            .filter(|next| next.algorithm == ConsensusAlgorithm::Bft);
        match (next_bft, &view_change.nextPrepares) {
            (Some(next), Some(next_prepares)) => distinct(next_prepares) >= next.threshold(),
            (None, None) => true,
            _ => false,
        }
    }

    /// C++ `make_view_change()`.
    fn make_view_change(&self) -> ViewChangeMessage {
        let id = order_to_xid(&self.bft.best_prepared).id;
        match self.chain.get_state(&id) {
            Some(state) if *state.block_id() != Checksum256::default() => {
                let view_change = self.make_view_change_for(state);
                // The block is irreversible as far as this node knows: a
                // quorum of commits for it is here, or it is at or below
                // the commit point of this node's chain.
                let irreversible = is_committed(&self.bft, state)
                    || (state.block_num() <= self.chain.commit_index()
                        && self
                            .chain
                            .get_block_id(state.block_num())
                            .is_ok_and(|known| known == *state.block_id()));
                if Self::proves_prepared(state, &view_change) || !irreversible {
                    // (Not proven and not known irreversible: named as it
                    // is, with what there is. That is no block this node
                    // learned of from commits, so it may be one it has
                    // signed a commit for, with its proof lost; its claim
                    // must stand in the count of a ready view whether the
                    // peers can verify it or not.)
                    view_change
                } else {
                    // best_prepared is also raised by a quorum of commits
                    // (`on_commit`, and the proof a later block carries,
                    // `validate_aux_consensus_data`), and a node that is
                    // sent the commits is not always sent the prepares: a
                    // node that was no producer holds those the peer that
                    // sent it the block had by then. A view change that
                    // names a block must carry the prepares of a quorum
                    // (`validate_view_change` at the peers), so this one
                    // names no block: a producer signs only what it can
                    // prove. Nothing is lost by that. The block is
                    // irreversible, so a quorum has seen it prepared and
                    // no view becomes ready below it without one of them;
                    // and every node starts a view from its own
                    // irreversible block at least. If this producer leads
                    // the view it takes the prepares from the first view
                    // change that proves them and announces again
                    // (`set_root`). (gofractally/psibase#2679)
                    //
                    // This is never a block this producer has itself seen
                    // prepared (and may have signed a commit for) without
                    // the commits of a quorum being here too. It holds
                    // those prepares as long as it holds the block, in
                    // `confirmations` (dropped with the block, `do_gc`)
                    // or, after a restart, in its record
                    // (`make_view_change_for` takes them from there); and
                    // where they are lost all the same, the block is
                    // named as before unless it is known irreversible.
                    // The test is made on that list, both halves of it,
                    // as the peers make it. And only the message is
                    // changed: best_prepared and the record stay as they
                    // are.
                    ViewChangeMessage {
                        term: self.current_term,
                        producer: self.self_,
                        signer: Claim::default(),
                        best_prepared: Checksum256::default(),
                        best_prepared_term: 0,
                        prepares: Vec::new(),
                        nextPrepares: None,
                    }
                }
            }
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
                self.bft.sync_term_timer =
                    Some(crate::clock::now() + std::time::Duration::from_secs(30));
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
                        Err(ForkError::ConsensusFailure) => {
                            return Err(ForkError::ConsensusFailure)
                        }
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
                Some(crate::clock::now() + std::time::Duration::from_secs(30));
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
    fn load_prepares(
        &mut self,
        state: &BlockHeaderState,
        msg: &ViewChangeMessage,
    ) -> ForkResult<()> {
        let load = |node: &mut Node,
                    prods: &ProducerSet,
                    prepares: &[ProducerConfirm]|
         -> ForkResult<()> {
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
                Err(ForkError::Other(e)) => {
                    log::warn!(target: "consensus", "Failed to prepare: {e}")
                }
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
                Err(ForkError::Other(e)) => {
                    log::warn!(target: "consensus", "Failed to commit: {e}")
                }
            }
        }
        Ok(())
    }

    /// C++ `makeBlockData`: the `auxConsensusData` of a block this node
    /// produced.
    pub(crate) fn make_block_data(
        &mut self,
        state: &BlockHeaderState,
    ) -> ForkResult<Option<Vec<u8>>> {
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
        match (
            self.bft.new_term_timer.map(|t| t.0),
            self.bft.sync_term_timer,
        ) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub(crate) fn bft_on_deadline(&mut self) -> ForkResult<()> {
        let now = crate::clock::now();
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
                finality: None,
            })
            .collect()
    }

    /// A prepare that arrives twice is one prepare, also when the second
    /// producer set is CFT and its prepares are not counted. (`Node::confirm`
    /// stores a message when `is_new` says so.)
    #[test]
    fn a_repeated_prepare_is_not_new() {
        let p0 = Rc::new(ProducerSet::new(&ConsensusData::BftConsensus(
            BftConsensus {
                producers: producers(&["a", "b", "c", "d"]),
            },
        )));
        let seconds = [
            Some(Rc::new(ProducerSet::new(&ConsensusData::CftConsensus(
                CftConsensus {
                    producers: producers(&["a", "b", "c"]),
                },
            )))),
            Some(Rc::new(ProducerSet::new(&ConsensusData::BftConsensus(
                BftConsensus {
                    producers: producers(&["a", "b", "c"]),
                },
            )))),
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
