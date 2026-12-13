//! A leader that stops cleanly tells the other producers
//! (`doc/consensus/leaving.md`; the owner's rule of 2026-12-07: a node
//! hands off rather than disappears). `run.rs` has the order of a stop.
//!
//! The message is native type 46, [`LeaveMessage`], signed and sent as the
//! prepares are: one routing envelope per producer, each held until the
//! next hop has the block it names.

use crate::blocknet::ProducerState;
use crate::node::Node;
use psibase::AccountNumber;
use psinode_native::fork_db::{ConsensusAlgorithm, ForkResult};
use psinode_net::{LeaveMessage, Message, PeerId};
use std::time::Duration;

/// The election of a term whose leader said it was leaving starts within
/// this time (CFT).
pub const LEAVE_ELECTION_LIMIT: Duration = Duration::from_millis(250);

impl Node {
    /// For a leave of `leaving` under BFT: whether the producers that
    /// stay and that this node is connected to are enough for the view
    /// change the leave asks for. For each BFT producer set (the next
    /// one too during a change): the producers of the set other than
    /// `leaving` that are this node or that this node has a route to must
    /// be a quorum of the set (two thirds and one). `Err` has the count
    /// and the quorum of the set that falls short.
    ///
    /// The measure is the routes (`RoutingState::selected_routes`): a
    /// leave goes out as one envelope for each producer there is a route
    /// to, so these are the producers the leave reaches, through relays
    /// too, and a route goes when the link it uses does.
    ///
    /// Without this a producer that is told of a leave when the others
    /// are gone moves to a term by itself and keeps it; a term is never
    /// lowered, so it signs nothing until the others' next view change
    /// (https://github.com/gofractally/psibase/issues/2479).
    pub(crate) fn leave_reaches_a_quorum(
        &self,
        leaving: AccountNumber,
    ) -> Result<(), (usize, usize)> {
        for set in self.active_producers.iter().flatten() {
            if set.algorithm != ConsensusAlgorithm::Bft {
                continue;
            }
            let connected = set
                .active_producers
                .keys()
                .filter(|name| {
                    **name != leaving && (**name == self.self_ || self.is_reachable(**name))
                })
                .count();
            let quorum = set.size() * 2 / 3 + 1;
            if connected < quorum {
                return Err((connected, quorum));
            }
        }
        Ok(())
    }

    /// The sender's side: this node is the leader and its head is a block
    /// it produced in its term. Returns whether a message was sent.
    pub fn send_leave(&mut self) -> ForkResult<bool> {
        if self.state != ProducerState::Leader {
            return Ok(false);
        }
        let head = self.chain.get_head();
        if head.producer != self.self_ || head.term != self.current_term {
            return Ok(false);
        }
        if !self.is_cft() {
            if let Err((connected, quorum)) = self.leave_reaches_a_quorum(self.self_) {
                self.bft.leaves_not_sent += 1;
                log::info!(target: "consensus",
                    "Stopping: the producers are not told that term {} has lost its leader: this node has a route to {connected} of the producers that stay, and a view change takes {quorum}. Their timers cover it",
                    self.current_term);
                return Ok(false);
            }
        }
        let id = *self.chain.get_head_state().block_id();
        let mut sent = false;
        for k in self.for_each_key() {
            let msg = LeaveMessage {
                term: self.current_term,
                producer: self.self_,
                head: id,
                signer: k,
            };
            match self.sign_message(&msg) {
                Ok(signed) => {
                    self.multicast_producers_after_block(&id, &Message::Leave(signed))?;
                    sent = true;
                }
                Err(e) => {
                    log::warn!(target: "consensus", "Failed to say that this producer is leaving: {e}")
                }
            }
        }
        if sent {
            log::info!(target: "consensus", "Stopping: told the producers that term {} has lost its leader", self.current_term);
        }
        Ok(sent)
    }

    /// The receiver's side. The signature was verified against the block
    /// `msg.head` with `msg.producer`, so the block is known here.
    pub(crate) fn recv_leave(&mut self, _peer: PeerId, msg: &LeaveMessage) -> ForkResult<()> {
        if msg.term != self.current_term || msg.producer == self.self_ {
            return Ok(());
        }
        let Some(state) = self.chain.get_state(&msg.head) else {
            return Ok(());
        };
        let header = &state.info.header;
        if header.producer != msg.producer || header.term != msg.term {
            return Ok(());
        }
        if self.state != ProducerState::Follower || !self.is_producer(self.self_) {
            return Ok(());
        }
        if self.is_cft() {
            if self.cft.election_timer.bring_forward(LEAVE_ELECTION_LIMIT) {
                log::info!(target: "consensus", "The leader of term {} ({}) is leaving: the election is brought forward", msg.term, msg.producer);
            }
        } else if self.active_producers[0]
            .as_ref()
            .is_some_and(|p| p.algorithm == ConsensusAlgorithm::Bft)
        {
            if let Err((connected, quorum)) = self.leave_reaches_a_quorum(msg.producer) {
                self.bft.leaves_ignored += 1;
                log::info!(target: "consensus",
                    "The leader of term {} ({}) is leaving: not acted on, since this node is connected to {connected} of the producers that stay (itself counted) and a view change takes {quorum}. The timer covers a leader that is gone",
                    msg.term, msg.producer);
                return Ok(());
            }
            log::info!(target: "consensus", "The leader of term {} ({}) is leaving", msg.term, msg.producer);
            let term = self.skip_advanced_leaders(self.current_term + 1);
            self.set_view(term)?;
        }
        Ok(())
    }
}
