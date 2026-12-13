//! C++ `libraries/net/include/psibase/cft.hpp`: the CFT consensus (a
//! simplified RAFT: "the blockchain structure is sufficient to guarantee
//! log matching"), for a node that follows and for a producer (plan T24).
//!
//! | here | C++ (`cft.hpp`) |
//! |---|---|
//! | [`RandomTimer`] | `random_timer.hpp`: `basic_random_timer` |
//! | [`AutoTimeout`] | `auto_timeout.hpp` |
//! | [`Node::cft_set_producers`] | `set_producers`, `:122-221` |
//! | [`Node::cft_on_fork_switch`] | `on_fork_switch`, `:236-256` (the `ConfirmMessage` of a follower) |
//! | [`Node::cft_on_accept_block_header`] | `on_accept_block_header`, `:259-289` |
//! | [`Node::cft_on_produce_block`] | `on_produce_block`, `:290-297` |
//! | [`Node::update_match_index`] | `update_match_index`, `:307-342` |
//! | [`Node::update_term`] | `update_term`, `:344-368` |
//! | [`Node::check_votes`], [`Node::is_quorum_reachable`] | `:369-402` |
//! | [`Node::randomize_timer`], [`Node::on_election_timer`] | `randomize_timer`, `:404-451` |
//! | [`Node::request_vote`] | `request_vote`, `:452-484` |
//! | the three `recv_*` | `:486-586` |
//!
//! `on_accept_block` (`commit` of the header's `commitNum`) is in
//! `bft::on_accept_block`, which the fork database calls.
//!
//! What a CFT producer keeps on disk: the term and `voted_for`, the two
//! facts RAFT keeps on stable storage (`consensus_record.rs`). They are
//! recorded before anything that depends on them is sent
//! (`save_consensus_record` in `request_vote`, in the answer to a vote
//! request and before a `ConfirmMessage`) and read back when the node
//! starts: a producer that is killed after it has voted does not vote for
//! another candidate in the same term.

use crate::node::{other, Node};
use psibase::{AccountNumber, BlockNum, Checksum256, TermNum};
use psinode_native::fork_db::{ConsensusAlgorithm, ForkResult, ProducerSet};
use psinode_net::{ConfirmMessage, Message, PeerId, RequestVoteRequest, RequestVoteResponse};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::blocknet::ProducerState;
use crate::node::{producer_set_eq, same_ptr};

/// C++ `basic_random_timer`: fires when a duration chosen at random within
/// a range has passed without the timer having been restarted.
#[derive(Debug)]
pub struct RandomTimer {
    duration: Duration,
    expiration: Instant,
    /// Whether somebody waits (C++: an `async_wait` that was not cancelled
    /// and has not fired).
    waiting: bool,
    /// Whether the wait in progress was shortened by [`Self::bring_forward`].
    brought_forward: bool,
}

impl Default for RandomTimer {
    fn default() -> RandomTimer {
        RandomTimer {
            duration: Duration::ZERO,
            expiration: crate::clock::now(),
            waiting: false,
            brought_forward: false,
        }
    }
}

impl RandomTimer {
    /// Chooses a duration uniformly distributed in [lower_bound,
    /// upper_bound] and waits for it (C++ `expires_after` + `async_wait`).
    pub fn expires_after(&mut self, lower_bound: Duration, upper_bound: Duration) {
        let lo = lower_bound.as_nanos() as u64;
        let hi = (upper_bound.as_nanos() as u64).max(lo);
        self.duration = Duration::from_nanos(crate::clock::random_range(lo, hi));
        self.restart();
        self.waiting = true;
    }
    /// Updates existing waiters
    pub fn restart(&mut self) {
        self.expiration = crate::clock::now() + self.duration;
        self.brought_forward = false;
    }
    pub fn cancel(&mut self) {
        self.waiting = false;
        self.brought_forward = false;
    }
    /// The wait in progress, if there is one, ends at a time uniformly
    /// distributed in [now, now + upper_bound] unless it ends sooner. The
    /// duration is not changed: whatever restarts the timer afterwards
    /// restarts it with the time it had (`doc/consensus/leaving.md`).
    /// Returns whether somebody waits.
    pub fn bring_forward(&mut self, upper_bound: Duration) -> bool {
        if !self.waiting {
            return false;
        }
        let wait =
            Duration::from_nanos(crate::clock::random_range(0, upper_bound.as_nanos() as u64));
        let at = crate::clock::now() + wait;
        if at < self.expiration {
            self.expiration = at;
            self.brought_forward = true;
        }
        true
    }
    /// Whether the expiry just taken was one brought forward. True once.
    pub fn take_brought_forward(&mut self) -> bool {
        std::mem::take(&mut self.brought_forward)
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.waiting.then_some(self.expiration)
    }
    /// True once, when the wait is over.
    pub fn take_expired(&mut self, now: Instant) -> bool {
        if self.waiting && now >= self.expiration {
            self.waiting = false;
            true
        } else {
            false
        }
    }
}

/// C++ `auto_timeout`: automatically adjusts a timeout based on the observed
/// network latency. The timeout increases by a factor of 1.5 every time it
/// expires, but is periodically reduced if the maximum latency observed
/// recently is significantly lower.
#[derive(Debug)]
pub struct AutoTimeout {
    current: Duration,
    last_reset: Instant,
    longest: Duration,
    window: Duration,
    max: Duration,
    next_check: Instant,
}

impl AutoTimeout {
    pub fn new(initial_value: Duration) -> AutoTimeout {
        let now = crate::clock::now();
        let window = Duration::from_secs(30 * 60);
        AutoTimeout {
            current: initial_value,
            last_reset: now,
            longest: Duration::ZERO,
            window,
            max: Duration::from_secs(5 * 60),
            next_check: now + window,
        }
    }
    pub fn stop(&mut self) {}
    pub fn start(&mut self) {
        let now = crate::clock::now();
        self.last_reset = now;
        self.longest = Duration::ZERO;
        self.next_check = now + self.window;
    }
    pub fn reset(&mut self) {
        let now = crate::clock::now();
        self.longest = self.longest.max(now - self.last_reset);
        self.last_reset = now;
        if now >= self.next_check {
            self.current = self.current.min(self.longest * 2);
            self.longest = Duration::ZERO;
            self.next_check = now + self.window;
        }
    }
    pub fn increase(&mut self) {
        self.current = (self.current * 3 / 2).min(self.max);
    }
    pub fn get(&self) -> Duration {
        self.current
    }
}

#[derive(Debug)]
pub struct CftState {
    /// C++ `voted_for`.
    pub voted_for: AccountNumber,
    /// C++ `votes_for_me[2]`.
    pub votes_for_me: [Vec<AccountNumber>; 2],
    /// C++ `_election_timer`.
    pub election_timer: RandomTimer,
    /// C++ `_timeout{std::chrono::seconds{3}}`.
    pub timeout: AutoTimeout,
    /// C++ `match_index[2]`.
    pub match_index: [Vec<BlockNum>; 2],
    /// What this producer has promised and must not forget when the
    /// process is restarted (C++ `blocknet::_consensus_record`,
    /// `_saved_record`; `consensus_record.rs`).
    pub record: crate::consensus_record::RecordState,
}

impl Default for CftState {
    fn default() -> CftState {
        CftState {
            voted_for: AccountNumber::default(),
            votes_for_me: [Vec::new(), Vec::new()],
            election_timer: RandomTimer::default(),
            timeout: AutoTimeout::new(Duration::from_secs(3)),
            match_index: [Vec::new(), Vec::new()],
            record: Default::default(),
        }
    }
}

pub(crate) fn producers_text(first: &ProducerSet, second: &Option<Rc<ProducerSet>>) -> String {
    match second {
        Some(second) => format!("{first}, {second}"),
        None => format!("{first}"),
    }
}

impl Node {
    pub fn is_cft(&self) -> bool {
        self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.algorithm == ConsensusAlgorithm::Cft)
    }

    /// C++ `basic_cft_consensus::cancel`.
    pub(crate) fn cft_cancel(&mut self) {
        self.cft.election_timer.cancel();
        self.cft.timeout.stop();
        self.cft.match_index[0].clear();
        self.cft.match_index[1].clear();
    }

    /// C++ `basic_cft_consensus::set_producers`.
    pub(crate) fn cft_set_producers(
        &mut self,
        prods: (Rc<ProducerSet>, Option<Rc<ProducerSet>>),
    ) -> ForkResult<()> {
        let mut start_cft = false;
        if prods.0.algorithm != ConsensusAlgorithm::Cft {
            self.cft.election_timer.cancel();
            self.cft.timeout.stop();
            // C++ `blocknet::set_producers`, which knows no algorithm.
            if prods.0.size() != 0 {
                return Err(other("Consensus algorithm not available"));
            }
            self.active_producers = [Some(prods.0), prods.1];
            return Ok(());
        }
        if self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.algorithm != ConsensusAlgorithm::Cft)
        {
            log::info!(target: "consensus", "Switching consensus: CFT");
            // Base::cancel() is blocknet's: nothing.
            start_cft = true;
        }
        if self.state == ProducerState::Leader {
            // match_index
            let old0 = self.active_producers[0]
                .clone()
                .expect("a leader has producers");
            if start_cft {
                self.cft.match_index[0] = vec![0; prods.0.size()];
            } else if !producer_set_eq(&old0, &prods.0) {
                if self.active_producers[1]
                    .as_ref()
                    .is_some_and(|p1| producer_set_eq(p1, &prods.0))
                {
                    // Leaving joint consensus
                    self.cft.match_index[0] = self.cft.match_index[1].clone();
                } else {
                    self.cft.match_index[0] = vec![0; prods.0.size()];
                }
            }
            // Second match_index is only active during joint consensus
            match &prods.1 {
                None => self.cft.match_index[1].clear(),
                Some(second) => {
                    if start_cft
                        || self.active_producers[1]
                            .as_ref()
                            .is_none_or(|p1| !producer_set_eq(p1, second))
                    {
                        self.cft.match_index[1] = vec![0; second.size()];
                    }
                }
            }
            // Before boot, every node can be be a leader. This is the only
            // time when it is possble to have multiple leaders. Exit leader
            // mode and start a new election.
            if old0.size() == 0 && self.active_producers[1].is_none() {
                self.cft.election_timer.cancel();
                self.cft.timeout.stop();
                self.stop_leader("Stopping boot block production");
                self.drop_deferred_transactions();
                self.state = ProducerState::Unknown;
            }
        }
        if !same_ptr(&self.active_producers[0], &Some(prods.0.clone()))
            || !same_ptr(&self.active_producers[1], &prods.1)
        {
            log::info!(target: "consensus", "Active producers: {}", producers_text(&prods.0, &prods.1));
        }
        self.active_producers = [Some(prods.0), prods.1];
        if self.is_producer(self.self_) {
            if self.state == ProducerState::Nonvoting || self.state == ProducerState::Unknown {
                log::info!(target: "consensus", "Node is active producer");
                self.state = ProducerState::Follower;
                self.cft.timeout.start();
                self.randomize_timer()?;
            } else if start_cft {
                self.cft.timeout.start();
                self.randomize_timer()?;
            }
        } else if self.state != ProducerState::Shutdown {
            if self.state != ProducerState::Nonvoting {
                log::info!(target: "consensus", "Node is non-voting");
                self.cft.election_timer.cancel();
                self.cft.timeout.stop();
                self.stop_leader("Stopping block production");
                self.drop_deferred_transactions();
            }
            self.state = ProducerState::Nonvoting;
        }
        Ok(())
    }

    // Since this check is not associated with a block, we have to be
    // permissive and ignore wrong producers, to avoid closing connections
    // due to network delays.
    fn is_valid_producer(&self, producer: AccountNumber, claim: &psibase::Claim) -> bool {
        let expected0 = self.active_producers[0]
            .as_ref()
            .and_then(|p| p.get_claim(producer));
        let expected1 = self.active_producers[1]
            .as_ref()
            .and_then(|p| p.get_claim(producer));
        expected0.as_ref() == Some(claim) || expected1.as_ref() == Some(claim)
    }

    /// C++ `basic_cft_consensus::on_fork_switch`, before
    /// `Base::on_fork_switch`: a follower confirms its new head to the
    /// block's producer.
    pub(crate) fn cft_on_fork_switch(&mut self, new_head: &psibase::BlockHeader) {
        if self.is_cft()
            && self.state == ProducerState::Follower
            && new_head.term == self.current_term
            && new_head.blockNum > self.chain.commit_index()
            // (The confirmation names current_term: recorded first.)
            && self.save_consensus_record()
        {
            for k in self.for_each_key() {
                let msg = ConfirmMessage {
                    term: self.current_term,
                    follower_id: self.self_,
                    head_num: new_head.blockNum,
                    signer: k,
                };
                match self.sign_message(&msg) {
                    Ok(signed) => {
                        self.sendto(new_head.producer, &Message::Confirm(signed));
                    }
                    Err(e) => log::warn!(target: "consensus", "Failed to confirm: {e}"),
                }
            }
        }
    }

    // ---------------- block production loop --------------------------

    /// C++ `basic_cft_consensus::on_accept_block_header`.
    pub(crate) fn cft_on_accept_block_header(&mut self, id: &Checksum256) -> ForkResult<()> {
        let Some(state) = self.chain.get_state(id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm == ConsensusAlgorithm::Cft {
            let term = state.info.header.term;
            self.update_term(term)?;
            if term >= self.current_term {
                self.cft.election_timer.restart();
                self.cft.timeout.reset();
            }
            if state.info.header.commitNum > self.chain.commit_index() {
                // Find the committed block
                let mut committed = state.clone();
                while committed.block_num() > state.info.header.commitNum {
                    // Since state is valid and is ahead of commitIndex, all
                    // the states [commitNum, blockNum] definitely exist.
                    committed = self
                        .chain
                        .get_state(&committed.info.header.previous)
                        .cloned()
                        .ok_or_else(|| {
                            other("a state between commitNum and the block is missing")
                        })?;
                }
                // Ensure that the committed block is considered viable
                if !self.chain.in_best_chain(&committed.xid()) {
                    self.chain.set_subtree(
                        committed.block_id(),
                        "made irreversible by a subsequent block",
                    )?;
                }
            }
        }
        Ok(())
    }

    /// C++ `basic_cft_consensus::on_produce_block`.
    pub(crate) fn cft_on_produce_block(&mut self, block_num: BlockNum) -> ForkResult<()> {
        if self.is_cft() {
            // The leader's own block counts for a set as a follower's
            // confirmation does: when it signs for it under the claim
            // that set has for it. (The confirmation is not sent.)
            let keys = self.for_each_key();
            if keys.is_empty() {
                // (a chain with no producers yet: its first blocks)
                return self.update_match_index(self.self_, &psibase::Claim::default(), block_num);
            }
            for k in keys {
                let msg = ConfirmMessage {
                    term: self.current_term,
                    follower_id: self.self_,
                    head_num: block_num,
                    signer: k.clone(),
                };
                if self.sign_message(&msg).is_ok() {
                    self.update_match_index(self.self_, &k, block_num)?;
                }
            }
        }
        Ok(())
    }

    // ------------------- Implementation utilities ----- -----------

    /// C++ `update_match_index(producer, match)`. `claim`: the claim the
    /// confirmation is signed under. It counts for a set whose claim for
    /// the producer that is (as `bft.rs` counts a prepare or a commit):
    /// a producer whose claim differs between the two sets confirms
    /// under each.
    pub(crate) fn update_match_index(
        &mut self,
        producer: AccountNumber,
        claim: &psibase::Claim,
        matched: BlockNum,
    ) -> ForkResult<()> {
        let mut joint_commit_index = self
            .update_match_index_group(producer, claim, matched, 0)
            .min(self.update_match_index_group(producer, claim, matched, 1));
        if joint_commit_index == BlockNum::MAX {
            debug_assert!(self.active_producers[0]
                .as_ref()
                .is_some_and(|p| p.size() == 0));
            debug_assert!(self.active_producers[1].is_none());
            debug_assert!(producer == self.self_);
            joint_commit_index = matched;
        }
        if self.chain.commit(joint_commit_index)? {
            self.cft.election_timer.restart();
            self.cft.timeout.reset();
            let producers = self.chain.get_producers();
            self.set_producers(producers)?;
        }
        Ok(())
    }

    fn update_match_index_group(
        &mut self,
        producer: AccountNumber,
        claim: &psibase::Claim,
        confirmed: BlockNum,
        group: usize,
    ) -> BlockNum {
        if let Some(producers) = self.active_producers[group].clone() {
            if let Some(idx) = producers.get_index_with_claim(producer, claim) {
                if let Some(slot) = self.cft.match_index[group].get_mut(idx) {
                    *slot = (*slot).max(confirmed);
                }
            }
            if !self.cft.match_index[group].is_empty() {
                let mut matched = self.cft.match_index[group].clone();
                let mid = producers.size() - producers.threshold();
                // C++ `std::nth_element(begin, begin + mid, end)`
                matched.sort_unstable();
                if let Some(value) = matched.get(mid) {
                    return *value;
                }
            }
        }
        BlockNum::MAX
    }

    /// This should always run first when handling any message
    pub(crate) fn update_term(&mut self, term: TermNum) -> ForkResult<()> {
        if term > self.current_term {
            self.cft.votes_for_me[0].clear();
            self.cft.votes_for_me[1].clear();
            self.current_term = term;
            self.chain.set_term(term);
            self.cft.voted_for = AccountNumber::default();
            if self.state == ProducerState::Leader {
                self.cft.match_index[0].clear();
                self.cft.match_index[1].clear();
                self.stop_leader("Stopping block production");
                self.drop_deferred_transactions();
                self.state = ProducerState::Follower;
                self.randomize_timer()?;
                self.switch_fork()?;
            } else if self.state == ProducerState::Candidate {
                self.state = ProducerState::Follower;
            }
        }
        Ok(())
    }

    fn check_votes(&mut self) -> ForkResult<()> {
        let p0 = self.active_producers[0].as_ref().map_or(0, |p| p.size());
        let p1_ok = self.active_producers[1]
            .as_ref()
            .is_none_or(|p| self.cft.votes_for_me[1].len() >= p.threshold());
        // (The leader signs blocks: not without the record, see
        // request_vote.)
        if self.cft.votes_for_me[0].len() > p0 / 2 && p1_ok && self.save_consensus_record() {
            self.state = ProducerState::Leader;
            self.cft.match_index[0] = vec![0; p0];
            if let Some(p1) = &self.active_producers[1] {
                self.cft.match_index[1] = vec![0; p1.size()];
            }
            log::info!(target: "consensus", "Starting block production for term {} as {}", self.current_term, self.self_);
            self.start_leader()?;
        }
        Ok(())
    }

    fn is_quorum_reachable_in(&self, prods: &ProducerSet) -> bool {
        let mut remaining = prods.threshold();
        for account in prods.active_producers.keys() {
            if self.is_reachable(*account) || *account == self.self_ {
                remaining -= 1;
                if remaining == 0 {
                    return true;
                }
            }
        }
        false
    }

    fn is_quorum_reachable(&self) -> bool {
        self.active_producers[0]
            .as_ref()
            .is_some_and(|p| self.is_quorum_reachable_in(p))
            && self.active_producers[1]
                .as_ref()
                .is_none_or(|p| self.is_quorum_reachable_in(p))
    }

    // -------------- The timer loop --------------------

    /// C++ `randomize_timer`.
    pub(crate) fn randomize_timer(&mut self) -> ForkResult<()> {
        // Don't bother waiting if we're the only producer
        // (one that may sign: otherwise the timer, which looks again)
        if self.is_sole_producer()
            && self.state == ProducerState::Follower
            && self.save_consensus_record()
        {
            self.request_vote()?;
        } else if self.active_producers[1]
            .as_ref()
            .is_none_or(|p| p.algorithm == ConsensusAlgorithm::Cft)
            || self.active_producers[0]
                .as_ref()
                .is_some_and(|p| p.is_producer(self.self_))
        {
            let timeout = self.cft.timeout.get();
            self.cft.election_timer.expires_after(timeout, timeout * 2);
        }
        Ok(())
    }

    /// The callback of the election timer (`randomize_timer`'s lambda).
    /// (Public for the tests.)
    pub fn on_election_timer(&mut self) -> ForkResult<()> {
        if !self.is_cft() {
            return Ok(());
        }
        // The timer is re-armed when a block commits, and for a sole
        // producer that happens on this thread. So when it expires here,
        // this thread was busy for that long (a slow transaction, a loaded
        // machine) and no other node was waiting for it: there is none that
        // could be elected. Standing down would only throw away the block in
        // progress and start a term that this node wins at once.
        if self.state == ProducerState::Leader && self.is_sole_producer() {
            return self.randomize_timer();
        }
        // An expiry that a leader's leave brought forward says nothing
        // about how slow the network is.
        let leader_left = self.cft.election_timer.take_brought_forward();
        // A producer that may not sign now starts no election
        // (request_vote), and its timeout is not that of a network that
        // failed to elect: it is left as it is.
        if (self.state == ProducerState::Follower || self.state == ProducerState::Candidate)
            && !self.save_consensus_record()
        {
            return self.request_vote();
        }
        if self.is_quorum_reachable() && !leader_left {
            self.cft.timeout.increase();
        }
        if self.state == ProducerState::Leader {
            self.stop_leader("Stopping block production");
            self.drop_deferred_transactions();
            self.state = ProducerState::Candidate;
        }
        if self.state == ProducerState::Follower || self.state == ProducerState::Candidate {
            log::info!(target: "consensus", "Timeout: Starting leader election for term {}", self.current_term + 1);
            self.request_vote()?;
        }
        Ok(())
    }

    /// C++ `request_vote`. (Public for the tests, which have no timer.)
    pub fn request_vote(&mut self) -> ForkResult<()> {
        // A candidate signs (its request, and its blocks if it wins), so a
        // producer that may not sign now is not one: it has no record yet
        // and waits, or its record cannot be written. It stays a follower
        // in the term it is in and does not count a vote for itself; an
        // answer to a request it made in an earlier life of this process's
        // producer finds no candidate. The timer comes back here, and when
        // it may sign again it starts an election like any follower whose
        // timer expires.
        if !self.save_consensus_record() {
            if self.state == ProducerState::Candidate {
                self.state = ProducerState::Follower;
            }
            self.cft.votes_for_me[0].clear();
            self.cft.votes_for_me[1].clear();
            return self.randomize_timer();
        }
        self.current_term += 1;
        self.chain.set_term(self.current_term);
        self.cft.voted_for = self.self_;
        self.cft.votes_for_me[0].clear();
        self.cft.votes_for_me[1].clear();
        // Its own vote counts for a set as any vote does: when it signs
        // its request under the claim that set has for it.
        let signs_under = |node: &Self, claim: Option<psibase::Claim>| {
            claim.is_some_and(|signer| {
                let head = node.chain.get_head();
                let msg = RequestVoteRequest {
                    term: node.current_term,
                    candidate_id: node.self_,
                    last_log_index: head.blockNum,
                    last_log_term: head.term,
                    signer,
                };
                node.sign_message(&msg).is_ok()
            })
        };
        if self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.size() == 0 || signs_under(self, p.get_claim(self.self_)))
        {
            self.cft.votes_for_me[0].push(self.self_);
        }
        if self.active_producers[1]
            .as_ref()
            .is_some_and(|p| signs_under(self, p.get_claim(self.self_)))
        {
            self.cft.votes_for_me[1].push(self.self_);
        }
        self.state = ProducerState::Candidate;
        self.randomize_timer()?;
        // The new term and this producer's vote for itself are recorded
        // before anybody is asked for a vote, and before it can become
        // leader on its own vote. If that fails it has asked nobody and is
        // no candidate: no vote counts for it, and no answer makes it
        // leader. (In memory it has voted for itself in this term, and
        // votes for nobody else in it.) The timer tries again.
        if !self.save_consensus_record() {
            self.state = ProducerState::Follower;
            self.cft.votes_for_me[0].clear();
            self.cft.votes_for_me[1].clear();
            return Ok(());
        }
        for k in self.for_each_key() {
            let head = self.chain.get_head();
            let msg = RequestVoteRequest {
                term: self.current_term,
                candidate_id: self.self_,
                last_log_index: head.blockNum,
                last_log_term: head.term,
                signer: k,
            };
            match self.sign_message(&msg) {
                Ok(signed) => {
                    // (Rust only: the record the live test reads. Asking
                    // for votes is this producer's vote for itself.)
                    log::debug!(target: "consensus", "Signed vote: term={} candidate={} granted=true", self.current_term, self.self_);
                    self.multicast_producers(&Message::RequestVoteRequest(signed));
                    crate::consensus_record::crash_point("vote");
                }
                Err(e) => log::warn!(target: "consensus", "Failed to request vote: {e}"),
            }
        }
        self.check_votes()
    }

    // ----------- handling of incoming messages -------------

    pub(crate) fn recv_confirm(
        &mut self,
        _peer: PeerId,
        response: &ConfirmMessage,
    ) -> ForkResult<()> {
        if !self.is_cft() {
            return Ok(());
        }
        if response.head_num < self.chain.commit_index() {
            return Ok(());
        }
        let id = self.chain.get_block_id(response.head_num)?;
        let Some(state) = self.chain.get_state(&id).cloned() else {
            return Ok(());
        };
        if state.info.header.term != response.term {
            return Ok(());
        }
        self.validate_producer(
            &state.producers,
            state.next_producers.as_ref(),
            response.follower_id,
            &response.signer,
        )?;
        self.update_term(response.term)?;
        if response.term == self.current_term && self.state == ProducerState::Leader {
            self.update_match_index(response.follower_id, &response.signer, response.head_num)?;
        }
        // otherwise ignore out-dated response
        Ok(())
    }

    pub(crate) fn recv_request_vote_request(
        &mut self,
        _peer: PeerId,
        request: &RequestVoteRequest,
    ) -> ForkResult<()> {
        if !self.is_cft() {
            return Ok(());
        }
        if !self.is_valid_producer(request.candidate_id, &request.signer) {
            return Ok(());
        }
        self.update_term(request.term)?;
        let mut vote_granted = false;
        // Can we vote for this candidate?
        if self.state == ProducerState::Follower {
            if request.term >= self.current_term
                && (self.cft.voted_for == AccountNumber::default()
                    || self.cft.voted_for == request.candidate_id)
            {
                // Is the candidate up-to-date?
                let head = self.chain.get_head();
                if request.last_log_term > head.term
                    || (request.last_log_term == head.term
                        && request.last_log_index >= head.blockNum)
                {
                    self.cft.election_timer.restart();
                    self.cft.timeout.reset();
                    vote_granted = true;
                    self.cft.voted_for = request.candidate_id;
                }
            }
            // The vote (and the term, also when the vote is refused) is on
            // disk before the answer leaves. A producer that is killed
            // after it has answered finds the vote when it starts again
            // and gives no other candidate its vote in this term.
            if !self.save_consensus_record() {
                return Ok(());
            }
            for k in self.for_each_key() {
                let msg = RequestVoteResponse {
                    term: self.current_term,
                    candidate_id: request.candidate_id,
                    voter_id: self.self_,
                    vote_granted,
                    signer: k,
                };
                match self.sign_message(&msg) {
                    Ok(signed) => {
                        // (Rust only: the record the live test reads.)
                        log::debug!(target: "consensus", "Signed vote: term={} candidate={} granted={vote_granted}", self.current_term, request.candidate_id);
                        self.sendto(request.candidate_id, &Message::RequestVoteResponse(signed));
                        if vote_granted {
                            crate::consensus_record::crash_point("vote");
                        }
                    }
                    Err(e) => log::warn!(target: "consensus", "Failed to vote: {e}"),
                }
            }
        }
        Ok(())
    }

    pub(crate) fn recv_request_vote_response(
        &mut self,
        _peer: PeerId,
        response: &RequestVoteResponse,
    ) -> ForkResult<()> {
        if !self.is_cft() {
            return Ok(());
        }
        if !self.is_valid_producer(response.voter_id, &response.signer) {
            return Ok(());
        }
        self.update_term(response.term)?;
        // Nothing is taken from an answer about what this producer signed
        // before (`bft.rs` has the BFT case, "What this producer signed
        // before"). An answer carries the VOTER's term, not the term of
        // the request it answers (`recv_request_vote_request` sends
        // `current_term`, also when it refuses): an answer with a term
        // above this node's says that the voter is in that term, not that
        // this producer ever asked for votes in it. A version of this code
        // set `voted_for` to itself there; a producer that had asked in
        // term 5 and was answered from term 6 then held a vote for itself
        // in term 6 that it never cast, refused the candidate of term 6,
        // and recorded it. In the term it did ask in during this life,
        // `voted_for` is itself already (`request_vote`), and
        // `update_term` to the same term does not clear it. What it asked
        // in an earlier life it cannot learn from this message (nobody
        // keeps a request or a vote and sends it again): for that there is
        // the wait, and nothing else.
        if response.candidate_id == self.self_
            && response.term == self.current_term
            && response.vote_granted
            && self.state == ProducerState::Candidate
        {
            for i in 0..2 {
                // (a vote counts for a set when it is signed under the
                // claim that set has for the voter)
                if self.active_producers[i].as_ref().is_some_and(|p| {
                    p.get_index_with_claim(response.voter_id, &response.signer)
                        .is_some()
                }) && !self.cft.votes_for_me[i].contains(&response.voter_id)
                {
                    self.cft.votes_for_me[i].push(response.voter_id);
                }
            }
            self.check_votes()?;
        }
        Ok(())
    }
}
