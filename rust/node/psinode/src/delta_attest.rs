//! Attesting delta sets, the node's part
//! (doc/consensus/delta-set-attestation.md, sections 2 and 3). The rules
//! a block is held to are `psinode_native::delta_attest`; the commits and
//! known sets a block this node makes is offered are held by the fork
//! database (`ForkDb::delta_commits_held`, `delta_sets_known`).
//!
//! * [`Node::delta_set_finished`]: this node finished a checkpoint (its
//!   merge thread's slot, `run.rs`). A producer signs its commit, holds
//!   it and sends it to the producers, and sends it again every
//!   [`OFFER_AGAIN`] until it is in an irreversible block or a reveal has
//!   closed its checkpoint. Nothing waits for anything.
//! * `DeltaCommitMessage`: a producer's commit, held for the blocks this
//!   node makes if it verifies at this node's head (C1); else dropped.
//!   The message is not signed and comes from any peer.
//! * `DeltaRevealMessage`: the id of a set. A producer that holds the id
//!   of a set which the commits in its head let a block reveal sends it
//!   to the producers once (C7), so a leader that did not merge has it.
//! * A set is attested when the block that reveals it is irreversible
//!   (C8): logged, and kept as [`Node::delta_set_attested`].

use crate::node::Node;
use psibase::{BlockNum, Checksum256, DeltaCommit, DeltaSetRef};
use psinode_net::{DeltaCommitMessage, DeltaRevealMessage, Message};

/// How long a producer waits before it offers a commit of its own again
/// that no irreversible block has yet. (A leader that did not have it,
/// was not reached, or whose head did not have this producer's key yet
/// dropped it or never saw it; a single send would leave the checkpoint
/// without this producer for good.)
pub const OFFER_AGAIN: std::time::Duration = std::time::Duration::from_secs(4);

/// What the node keeps of attesting delta sets besides what the fork
/// database holds.
#[derive(Default)]
pub struct DeltaAttestState {
    /// The newest set that became attested while this node ran, and the
    /// block that revealed it.
    pub attested: Option<(BlockNum, DeltaSetRef)>,
    /// The checkpoints whose id this node has sent to the producers.
    told: Vec<BlockNum>,
    /// What the merge thread's slot held when it was read last.
    slot_seen: Option<(BlockNum, Checksum256)>,
    /// The checkpoints this node has committed to.
    committed: Vec<BlockNum>,
    /// For tests (`PSINODE_RS_TEST_DELTA_COMMIT=old-key`): the key this
    /// process signed its first commit with.
    first_claim: Option<psibase::Claim>,
    /// This node's own commits that no irreversible block has yet, and
    /// when each was offered last.
    own: Vec<(DeltaCommit, std::time::Instant)>,
    pub commits_made: u64,
    /// Offers of an own commit after the first.
    pub commits_offered_again: u64,
    pub commits_received: u64,
    /// Commits that came and were not held: they did not verify at this
    /// node's head.
    pub commits_refused: u64,
    pub reveals_sent: u64,
    pub reveals_received: u64,
}

impl Node {
    /// This node has the set `id` at the checkpoint `through`.
    pub fn delta_set_finished(&mut self, through: BlockNum, id: Checksum256) {
        if !self.chain.know_delta_set(DeltaSetRef { through, id }) {
            return;
        }
        if self.embedded_follower || self.delta_attest.committed.contains(&through) {
            return;
        }
        // One commit for each key this node produces with at its head (a
        // producer has one; during a change of its key, the block takes
        // the one that verifies).
        let Some(mut claim) = self.chain.delta_commit_claim_at_head(self.self_) else {
            return;
        };
        // For tests, a producer that does not do as it should
        // (`PSINODE_RS_TEST_DELTA_COMMIT`). `old-key`: it goes on signing
        // with the key of its first commit after its key was changed.
        // `bad-signature`, `bad-signature-in-block`: a byte of each
        // signature is changed (and, for the second, the blocks it makes
        // include commits without checking them: `ForkDb`).
        let misbehave = psinode_native::delta_attest::test_misbehaviour();
        // `silent`: it never commits.
        if misbehave == "silent" {
            return;
        }
        if misbehave == "old-key" {
            claim = self.delta_attest.first_claim.get_or_insert(claim).clone();
        }
        match self.chain.make_delta_commit(self.self_, &claim, through, &id) {
            Ok(mut commit) => {
                if misbehave.starts_with("bad-signature") {
                    if let Some(byte) = commit.proof.last_mut() {
                        *byte ^= 1;
                    }
                }
                self.delta_attest.committed.push(through);
                self.delta_attest.commits_made += 1;
                log::info!(target: "consensus", "Delta commit: {} commits to its set at block {through}", self.self_);
                if let Err(e) = self.chain.hold_delta_commit(commit.clone()) {
                    log::debug!(target: "consensus", "This node's delta commit for block {through} is not held: {e}");
                }
                self.delta_attest.own.push((commit.clone(), crate::clock::now()));
                self.multicast_producers(&Message::DeltaCommit(DeltaCommitMessage { commit }));
            }
            Err(e) => log::debug!(target: "consensus", "No delta commit for block {through}: {e}"),
        }
    }

    pub fn recv_delta_commit(&mut self, commit: DeltaCommit) {
        self.delta_attest.commits_received += 1;
        let (producer, through) = (commit.producer, commit.through);
        if let Err(e) = self.chain.hold_delta_commit(commit) {
            self.delta_attest.commits_refused += 1;
            log::debug!(target: "consensus", "A delta commit of {producer} for block {through} is not held: {e}");
        }
    }

    /// A producer offers each commit of its own again until the chain's
    /// irreversible block has it or a reveal has closed its checkpoint.
    fn offer_own_delta_commits_again(&mut self) {
        if self.delta_attest.own.is_empty() {
            return;
        }
        let now = crate::clock::now();
        let own = std::mem::take(&mut self.delta_attest.own);
        let mut kept = Vec::with_capacity(own.len());
        for (commit, offered) in own {
            if self.chain.delta_commit_is_settled(commit.producer, commit.through).unwrap_or(false) {
                continue;
            }
            if now.duration_since(offered) < OFFER_AGAIN {
                kept.push((commit, offered));
                continue;
            }
            // (held again too: a block of this node's own takes it, and
            // one refused before, when its key was not at the head yet,
            // verifies now)
            let _ = self.chain.hold_delta_commit(commit.clone());
            self.delta_attest.commits_offered_again += 1;
            self.multicast_producers(&Message::DeltaCommit(DeltaCommitMessage { commit: commit.clone() }));
            kept.push((commit, now));
        }
        // (bounded as the rows are)
        if kept.len() > psinode_native::delta_attest::MAX_OPEN_COMMITS {
            let excess = kept.len() - psinode_native::delta_attest::MAX_OPEN_COMMITS;
            kept.drain(..excess);
        }
        self.delta_attest.own = kept;
    }

    pub fn recv_delta_reveal(&mut self, set: DeltaSetRef) {
        self.delta_attest.reveals_received += 1;
        self.chain.know_delta_set(set);
    }

    /// After a block was made or taken: what became attested, and the ids
    /// the producers can now be told.
    pub(crate) fn delta_attest_tick(&mut self) {
        // The merge thread removes what an attested set has replaced
        // once this node says the revealing block is irreversible.
        {
            let deltas = psinode_native::state_deltas::directory_of(&self.chain.system_context().shared_database.directory());
            psinode_native::state_delta_prune::note_irreversible(&deltas, self.chain.commit_index());
        }
        // The merge thread's slot: read, never waited for.
        let finished = self.chain.system_context().delta_set_slot.borrow().as_ref().and_then(|slot| {
            let slot = slot.lock().unwrap_or_else(|e| e.into_inner());
            slot.as_ref().map(|finished| (finished.set.checkpoint, finished.set.id))
        });
        if finished.is_some() && finished != self.delta_attest.slot_seen {
            self.delta_attest.slot_seen = finished;
            let (through, id) = finished.expect("checked");
            self.delta_set_finished(through, id);
        }
        self.offer_own_delta_commits_again();
        for (block, set) in std::mem::take(&mut self.chain.delta_sets_attested) {
            log::info!(
                target: "consensus",
                "Delta set attested: the set at block {} is {} (revealed by block {block}, which is irreversible)",
                set.through,
                psio::hex::to_hex(&set.id)
            );
            if self.delta_attest.attested.is_none_or(|(_, last)| last.through < set.through) {
                self.delta_attest.attested = Some((block, set));
            }
        }
        if self.chain.delta_sets_known.is_empty() {
            return;
        }
        let revealed = match self.chain.delta_attest_at_head() {
            Ok((revealed, _)) => revealed.map_or(0, |set| set.through),
            Err(_) => return,
        };
        self.delta_attest.told.retain(|through| *through > revealed);
        self.delta_attest.committed.retain(|through| *through > revealed);
        let candidates: Vec<DeltaSetRef> = self
            .chain
            .delta_sets_known
            .iter()
            .filter(|set| set.through > revealed && !self.delta_attest.told.contains(&set.through))
            .copied()
            .collect();
        for set in candidates {
            if self.chain.delta_set_revealable(&set).unwrap_or(false) {
                self.delta_attest.told.push(set.through);
                self.delta_attest.reveals_sent += 1;
                self.multicast_producers(&Message::DeltaReveal(DeltaRevealMessage {
                    through: set.through,
                    id: set.id,
                }));
            }
        }
    }

    /// The newest set that became attested while this node ran.
    pub fn delta_set_attested(&self) -> Option<(BlockNum, DeltaSetRef)> {
        self.delta_attest.attested
    }
}
