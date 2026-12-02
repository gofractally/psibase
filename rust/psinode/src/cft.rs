//! C++ `libraries/net/include/psibase/cft.hpp`, as a node that does not
//! vote runs it.
//!
//! Ported: `set_producers` (the non-voting outcome), `update_term`,
//! `on_accept_block_header` (the term, and the subtree of a block that a
//! later block made irreversible), `on_accept_block` (`commit` of the
//! header's `commitNum`; it is in `bft::on_accept_block`, which the fork
//! database calls), and what the three message handlers do before they
//! look at this node's role.
//!
//! Not ported (plan T24): the election timer and the adaptive timeout,
//! `request_vote`, vote counting, `match_index`, confirming the head to its
//! producer. Each needs this node to be a producer. The places are marked.

use crate::node::{other, Node};
use psibase::{AccountNumber, Checksum256, TermNum};
use psinode_native::fork_db::{ConsensusAlgorithm, ForkResult, ProducerSet};
use psinode_net::{ConfirmMessage, PeerId, RequestVoteRequest, RequestVoteResponse};
use std::rc::Rc;

use crate::blocknet::ProducerState;
use crate::node::same_ptr;

#[derive(Debug, Default)]
pub struct CftState {
    /// C++ `voted_for`. Never set by a node that does not vote; cleared
    /// when the term advances, as in the C++.
    pub voted_for: AccountNumber,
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

    /// C++ `basic_cft_consensus::set_producers`.
    pub(crate) fn cft_set_producers(
        &mut self,
        prods: (Rc<ProducerSet>, Option<Rc<ProducerSet>>),
    ) -> ForkResult<()> {
        if prods.0.algorithm != ConsensusAlgorithm::Cft {
            // (C++: the election timer is cancelled, then
            // `blocknet::set_producers`, which knows no algorithm.)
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
            // Base::cancel(); start_cft = true. (Both matter to a producer.)
        }
        // (A leader resizes match_index here and leaves the boot state.)
        if !same_ptr(&self.active_producers[0], &Some(prods.0.clone()))
            || !same_ptr(&self.active_producers[1], &prods.1)
        {
            log::info!(target: "consensus", "Active producers: {}", producers_text(&prods.0, &prods.1));
        }
        self.active_producers = [Some(prods.0), prods.1];
        if self.is_producer(self.self_) {
            // "Node is active producer": follower, the election timer.
            return Err(other(
                "this node is named as a producer; voting is not implemented",
            ));
        } else if self.state != ProducerState::Shutdown {
            if self.state != ProducerState::Nonvoting {
                log::info!(target: "consensus", "Node is non-voting");
            }
            self.state = ProducerState::Nonvoting;
        }
        Ok(())
    }

    /// This should always run first when handling any message
    pub(crate) fn update_term(&mut self, term: TermNum) {
        if term > self.current_term {
            self.current_term = term;
            self.chain.set_term(term);
            self.cft.voted_for = AccountNumber::default();
            // (A leader stops producing and a candidate becomes a follower.)
        }
    }

    /// C++ `basic_cft_consensus::on_accept_block_header`.
    pub(crate) fn cft_on_accept_block_header(&mut self, id: &Checksum256) -> ForkResult<()> {
        let Some(state) = self.chain.get_state(id).cloned() else {
            return Ok(());
        };
        if state.producers.algorithm == ConsensusAlgorithm::Cft {
            let term = state.info.header.term;
            self.update_term(term);
            // (term >= current_term: the election timer restarts.)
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
                        .ok_or_else(|| other("a state between commitNum and the block is missing"))?;
                }
                // Ensure that the committed block is considered viable
                if !self.chain.in_best_chain(&committed.xid()) {
                    self.chain
                        .set_subtree(committed.block_id(), "made irreversible by a subsequent block")?;
                }
            }
        }
        Ok(())
    }

    // ----------- handling of incoming messages -------------
    // These reach a node only inside an envelope addressed to it, so a node
    // without a producer name does not normally see them.

    pub(crate) fn recv_confirm(&mut self, _peer: PeerId, response: &ConfirmMessage) -> ForkResult<()> {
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
        self.update_term(response.term);
        // (A leader updates the follower's match index.)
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

    pub(crate) fn recv_request_vote_request(&mut self, _peer: PeerId, request: &RequestVoteRequest) -> ForkResult<()> {
        if !self.is_cft() {
            return Ok(());
        }
        if !self.is_valid_producer(request.candidate_id, &request.signer) {
            return Ok(());
        }
        self.update_term(request.term);
        // (A follower decides its vote and answers the candidate.)
        Ok(())
    }

    pub(crate) fn recv_request_vote_response(&mut self, _peer: PeerId, response: &RequestVoteResponse) -> ForkResult<()> {
        if !self.is_cft() {
            return Ok(());
        }
        if !self.is_valid_producer(response.voter_id, &response.signer) {
            return Ok(());
        }
        self.update_term(response.term);
        // (A candidate counts the vote.)
        Ok(())
    }
}
