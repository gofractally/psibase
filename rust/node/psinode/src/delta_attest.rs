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
//!   to the producers (C7), so a leader that did not merge has it, and
//!   again every [`OFFER_AGAIN`] until a block reveals it. The message
//!   is not signed: the id is kept only if a commit this node has (in
//!   its head, or held and so verified) is to it.
//! * After each block every node forgets what a reveal has closed
//!   (`ForkDb::forget_closed_delta_attest`): what a node holds is
//!   bounded whether it makes blocks or not.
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

/// A commit of this node's own that no irreversible block has yet.
struct OwnCommit {
    commit: DeltaCommit,
    /// The id of the set it is to (the commit is a hash of it).
    id: Checksum256,
    /// The claim it is signed under.
    claim: psibase::Claim,
    /// When it was offered last.
    offered: std::time::Instant,
}

/// What the node keeps of attesting delta sets besides what the fork
/// database holds.
#[derive(Default)]
pub struct DeltaAttestState {
    /// The newest set that became attested while this node ran, and the
    /// block that revealed it.
    pub attested: Option<(BlockNum, DeltaSetRef)>,
    /// The sets whose id this node has sent to the producers, and when
    /// last.
    told: Vec<(DeltaSetRef, std::time::Instant)>,
    /// For tests (`flood`): how many made-up messages this node sent,
    /// and when last.
    pub flooded: u64,
    flooded_at: Option<std::time::Instant>,
    /// What the merge thread's slot held when it was read last.
    slot_seen: Option<(BlockNum, Checksum256)>,
    /// The checkpoints this node has committed to.
    committed: Vec<BlockNum>,
    /// The id this node was first told of its own set at each of the
    /// newest checkpoints ([`Node::delta_set_finished`]).
    own_sets: Vec<(BlockNum, Checksum256)>,
    /// How many times this node was told of its own set at a checkpoint
    /// again with another id.
    pub own_sets_changed: u64,
    /// For tests (`PSINODE_RS_TEST_DELTA_COMMIT=old-key`): the key this
    /// process signed its first commit with.
    first_claim: Option<psibase::Claim>,
    /// This node's own commits that no irreversible block has yet.
    own: Vec<OwnCommit>,
    pub commits_made: u64,
    /// Commits of its own this node signed again because its key
    /// changed before the commit was in the chain.
    pub commits_signed_again: u64,
    /// Offers of an own commit after the first.
    pub commits_offered_again: u64,
    pub commits_received: u64,
    /// Commits that came and were not held: they did not verify at this
    /// node's head.
    pub commits_refused: u64,
    pub reveals_sent: u64,
    pub reveals_received: u64,
    /// Ids that came and were not kept: no commit this node has is to
    /// them, or their checkpoint is closed.
    pub reveals_refused: u64,
}

/// How many of its own sets' ids a node keeps to tell a changed one by.
const OWN_SETS_KEPT: usize = 64;

impl Node {
    /// This node has the set `id` at the checkpoint `through`.
    pub fn delta_set_finished(&mut self, through: BlockNum, id: Checksum256) {
        self.chain.know_delta_set(DeltaSetRef { through, id });
        // The node's own set at a checkpoint has one id. Told another
        // (its merge made other bytes from the same blocks: a fault of
        // the node, or its files were changed), it stays committed to
        // the first: a producer commits once to a checkpoint.
        match self
            .delta_attest
            .own_sets
            .iter()
            .find(|(known, _)| *known == through)
        {
            Some((_, first)) if *first != id => {
                self.delta_attest.own_sets_changed += 1;
                log::error!(target: "consensus",
                    "Delta set: this node made its set at block {through} twice with different ids: {} first, {} now. It stays committed to the first",
                    psio::hex::to_hex(first).to_lowercase(),
                    psio::hex::to_hex(&id).to_lowercase());
            }
            Some(_) => {}
            None => {
                self.delta_attest.own_sets.push((through, id));
                let known = self.delta_attest.own_sets.len();
                if known > OWN_SETS_KEPT {
                    self.delta_attest.own_sets.drain(..known - OWN_SETS_KEPT);
                }
            }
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
        match self
            .chain
            .make_delta_commit(self.self_, &claim, through, &id)
        {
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
                self.delta_attest.own.push(OwnCommit {
                    commit: commit.clone(),
                    id,
                    claim: claim.clone(),
                    offered: crate::clock::now(),
                });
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
        // The claim a commit of this node is verified with in a block
        // that follows the head. (For tests, `old-key`: the node goes on
        // with the key of its first commit.)
        let claim_now = if psinode_native::delta_attest::test_misbehaviour() == "old-key" {
            None
        } else {
            self.chain.delta_commit_claim_at_head(self.self_)
        };
        for mut own in own {
            if self
                .chain
                .delta_commit_is_settled(own.commit.producer, own.commit.through)
                .unwrap_or(false)
            {
                continue;
            }
            // Its key changed before the commit was in the chain: what
            // it signed verifies in no block any more. It signs again
            // under the claim it has, and offers that at once.
            if let Some(claim) = claim_now.as_ref().filter(|claim| **claim != own.claim) {
                match self
                    .chain
                    .make_delta_commit(self.self_, claim, own.commit.through, &own.id)
                {
                    Ok(mut commit) => {
                        if psinode_native::delta_attest::test_misbehaviour()
                            .starts_with("bad-signature")
                        {
                            if let Some(byte) = commit.proof.last_mut() {
                                *byte ^= 1;
                            }
                        }
                        self.delta_attest.commits_signed_again += 1;
                        log::info!(target: "consensus",
                            "Delta commit: {} signs its commit to its set at block {} again, with the key it has now",
                            self.self_, commit.through);
                        if let Err(e) = self.chain.hold_delta_commit(commit.clone()) {
                            log::debug!(target: "consensus", "This node's delta commit for block {} is not held: {e}", commit.through);
                        }
                        self.multicast_producers(&Message::DeltaCommit(DeltaCommitMessage {
                            commit: commit.clone(),
                        }));
                        kept.push(OwnCommit {
                            commit,
                            id: own.id,
                            claim: claim.clone(),
                            offered: now,
                        });
                        continue;
                    }
                    Err(e) => {
                        log::debug!(target: "consensus", "No delta commit for block {} under the key this node has now: {e}", own.commit.through)
                    }
                }
            }
            if now.duration_since(own.offered) < OFFER_AGAIN {
                kept.push(own);
                continue;
            }
            // (held again too: a block of this node's own takes it, and
            // one refused before, when its key was not at the head yet,
            // verifies now)
            let _ = self.chain.hold_delta_commit(own.commit.clone());
            self.delta_attest.commits_offered_again += 1;
            self.multicast_producers(&Message::DeltaCommit(DeltaCommitMessage {
                commit: own.commit.clone(),
            }));
            own.offered = now;
            kept.push(own);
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
        if let Err(e) = self.chain.learn_delta_set(set) {
            self.delta_attest.reveals_refused += 1;
            log::debug!(target: "consensus", "{e}");
        }
    }

    /// For tests (`PSINODE_RS_TEST_DELTA_COMMIT=flood`): after each block
    /// this node sends every peer it has, as messages 48 and 49 of its
    /// own (not signed, not in an envelope), at most once a second, made-up commits in each
    /// producer's name for every block number around the head (the next
    /// checkpoints are among them), made-up commits of accounts that are
    /// no producers, and made-up ids of sets.
    fn flood_delta_attest(&mut self) {
        // (once a second: a node that catches up takes hundreds of blocks
        // a second, and its own queue of messages to send is bounded)
        let now = crate::clock::now();
        if self
            .delta_attest
            .flooded_at
            .is_some_and(|at| now.duration_since(at) < std::time::Duration::from_millis(900))
        {
            return;
        }
        self.delta_attest.flooded_at = Some(now);
        let head = self.chain.get_head().blockNum;
        let producers = self.chain.producers_at_head();
        let peers: Vec<_> = self.peers.iter().map(|peer| peer.id).collect();
        let junk = |n: u32| Checksum256::from(psibase::sha256(&n.to_le_bytes()));
        let mut messages = Vec::new();
        for through in head.saturating_sub(40)..=head + 8 {
            for producer in &producers {
                let commit = DeltaCommit {
                    producer: *producer,
                    through,
                    commit: junk(through),
                    proof: vec![1, 2, 3],
                };
                messages.push(Message::DeltaCommit(DeltaCommitMessage { commit }));
            }
            messages.push(Message::DeltaReveal(DeltaRevealMessage {
                through,
                id: junk(through),
            }));
        }
        for n in 0..64u32 {
            let turn = (self.delta_attest.flooded % 100_000) as u32;
            let made_up = psibase::AccountNumber::from(0x1000_0000u64 + (turn + n) as u64);
            let commit = DeltaCommit {
                producer: made_up,
                through: head.saturating_sub(n),
                commit: junk(n),
                proof: vec![1, 2, 3],
            };
            messages.push(Message::DeltaCommit(DeltaCommitMessage { commit }));
            messages.push(Message::DeltaReveal(DeltaRevealMessage {
                through: head + 1000 + turn + n,
                id: junk(n),
            }));
        }
        for peer in &peers {
            for message in &messages {
                self.async_send(*peer, message);
            }
        }
        let sent = (messages.len() * peers.len()) as u64;
        if sent != 0 && self.delta_attest.flooded == 0 {
            log::warn!(
                target: "consensus",
                "TEST: this node floods its {} peers with made-up delta commits and set ids ({} each after each block, in the names of {} producers)",
                peers.len(),
                messages.len(),
                producers.len()
            );
        }
        self.delta_attest.flooded += sent;
    }

    /// After a block was made or taken: what became attested, and the ids
    /// the producers can now be told.
    pub(crate) fn delta_attest_tick(&mut self) {
        // The merge thread removes what an attested set has replaced
        // once this node says the revealing block is irreversible.
        {
            let deltas = psinode_native::state_deltas::directory_of(
                &self.chain.system_context().shared_database.directory(),
            );
            psinode_native::state_delta_prune::note_irreversible(
                &deltas,
                self.chain.commit_index(),
            );
        }
        // The merge thread's slot: read, never waited for.
        let finished = self
            .chain
            .system_context()
            .delta_set_slot
            .borrow()
            .as_ref()
            .and_then(|slot| {
                let slot = slot.lock().unwrap_or_else(|e| e.into_inner());
                slot.as_ref()
                    .map(|finished| (finished.set.checkpoint, finished.set.id))
            });
        if finished.is_some() && finished != self.delta_attest.slot_seen {
            self.delta_attest.slot_seen = finished;
            let (through, id) = finished.expect("checked");
            self.delta_set_finished(through, id);
        }
        self.offer_own_delta_commits_again();
        if psinode_native::delta_attest::test_misbehaviour() == "flood" {
            self.flood_delta_attest();
        }
        // Every node, whether it makes blocks or not: what a reveal has
        // closed is forgotten, and what is held is said.
        if let Err(e) = self.chain.forget_closed_delta_attest() {
            log::debug!(target: "consensus", "delta attest: {e}");
        }
        {
            use std::sync::atomic::Ordering::Relaxed;
            psinode_native::delta_attest::HELD_COMMITS
                .store(self.chain.delta_commits_held.len(), Relaxed);
            psinode_native::delta_attest::KNOWN_SETS
                .store(self.chain.delta_sets_known.len(), Relaxed);
        }
        for (block, set) in std::mem::take(&mut self.chain.delta_sets_attested) {
            log::info!(
                target: "consensus",
                "Delta set attested: the set at block {} is {} (revealed by block {block}, which is irreversible)",
                set.through,
                psio::hex::to_hex(&set.id)
            );
            if self
                .delta_attest
                .attested
                .is_none_or(|(_, last)| last.through < set.through)
            {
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
        self.delta_attest
            .told
            .retain(|(set, _)| set.through > revealed);
        self.delta_attest
            .committed
            .retain(|through| *through > revealed);
        // (told again every OFFER_AGAIN until a block reveals it: the one
        // told may not have had the commits that vouch for the id yet)
        let now = crate::clock::now();
        let candidates: Vec<DeltaSetRef> = self
            .chain
            .delta_sets_known
            .iter()
            .filter(|set| {
                set.through > revealed
                    && !self
                        .delta_attest
                        .told
                        .iter()
                        .any(|(told, at)| told == *set && now.duration_since(*at) < OFFER_AGAIN)
            })
            .copied()
            .collect();
        for set in candidates {
            if self.chain.delta_set_revealable(&set).unwrap_or(false) {
                self.delta_attest.told.retain(|(told, _)| *told != set);
                self.delta_attest.told.push((set, now));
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
