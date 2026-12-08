//! A BFT producer driven by scripted peers (plan T25): what it signs.
//!
//! The node is producer `b` of the BFT set `{a, b, c, d}`; the three others
//! are this test, which sends their blocks, prepares and view changes over
//! one link. The chain is not executed by services (`ForkDb::new_for_test`)
//! and the producers have no key (a claim that names no service needs no
//! signature and has the empty proof, as in the C++), so only the consensus
//! rules decide.
//!
//! The rule tested is `is_forbidden_fork` (`bft.hpp:1198-1212`): a producer
//! that has prepared a block does not prepare or commit a block that
//! conflicts with it in the same term, whatever the other producers send;
//! in a later term it follows the leader's view change onto the other fork.
//!
//! What the same node does after a restart is in `consensus_record.rs`
//! (the producer keeps a record of what it signed) and is tested live
//! (`live/sync_live.py --phase produce-bft`, which kills a producer right
//! after a prepare and after a commit).

mod common;

use common::open;
use psibase::{
    AccountNumber, BftConsensus, Block, BlockHeader, Checksum256, Claim, Consensus, ConsensusData,
    Producer, SignedBlock,
};
use psinode::node::Node;
use psinode_native::fork_db::ForkDb;
use psinode_net::{
    BlockMessage, CommitMessage, Message, PrepareMessage, ProducerConfirm, SignedMessage,
    ViewChangeMessage,
};
use psinode_storage::OpenMode;

const PEER: psinode_net::PeerId = 0;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

/// A block of `producer` on `previous`; `salt` tells siblings apart.
fn block(previous: &Checksum256, num: u32, term: u32, producer: &str, salt: i64) -> SignedBlock {
    SignedBlock {
        block: Block {
            header: BlockHeader {
                previous: *previous,
                blockNum: num,
                time: psibase::BlockTime::from_ticks(1_000_000 * i64::from(num) + salt),
                producer: account(producer),
                term,
                commitNum: 1,
                ..Default::default()
            },
            ..Default::default()
        },
        signature: Vec::new(),
        auxConsensusData: None,
    }
}

struct Script {
    _dir: tempfile::TempDir,
    node: Node,
}

impl Script {
    fn recv(&mut self, message: Message) {
        self.node.recv(PEER, message).unwrap();
        // A peer that was disconnected for an error would hide a mistake of
        // the script.
        assert_eq!(self.node.stats.peers_disconnected_for_error, 0, "{:?}", self.node.stats.last_peer_error);
        self.node.actions.clear();
    }

    fn block(&mut self, block: &SignedBlock) -> Checksum256 {
        self.recv(Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(block)),
        }));
        id_of(block)
    }

    fn view_change(&mut self, producer: &str, term: u32, prepared: Option<(&Checksum256, u32, &[&str])>) {
        let (best_prepared, best_prepared_term, prepares) = match prepared {
            Some((id, term, who)) => {
                let mut prepares: Vec<ProducerConfirm> = who
                    .iter()
                    .map(|name| ProducerConfirm {
                        producer: account(name),
                        signature: Vec::new(),
                    })
                    .collect();
                prepares.sort_by_key(|c| c.producer);
                (*id, term, prepares)
            }
            None => (Checksum256::default(), 0, Vec::new()),
        };
        let msg = ViewChangeMessage {
            term,
            producer: account(producer),
            signer: Claim::default(),
            best_prepared,
            best_prepared_term,
            prepares,
            nextPrepares: None,
        };
        self.recv(Message::ViewChange(SignedMessage::new(&msg, Vec::new())));
    }

    fn prepare(&mut self, producer: &str, id: &Checksum256) {
        let msg = PrepareMessage {
            block_id: *id,
            producer: account(producer),
            signer: Claim::default(),
        };
        self.recv(Message::Prepare(SignedMessage::new(&msg, Vec::new())));
    }

    fn commit(&mut self, producer: &str, id: &Checksum256) {
        let msg = CommitMessage {
            block_id: *id,
            producer: account(producer),
            signer: Claim::default(),
        };
        self.recv(Message::Commit(SignedMessage::new(&msg, Vec::new())));
    }

    /// Whether the node itself (`b`) has prepared / committed the block.
    fn prepared_by_me(&self, id: &Checksum256) -> bool {
        self.node.bft.confirmations.get(id).is_some_and(|info| {
            info.prepares
                .iter()
                .any(|m| m.unpack().is_ok_and(|p| p.producer == account("b")))
        })
    }
    fn committed_by_me(&self, id: &Checksum256) -> bool {
        self.node.bft.confirmations.get(id).is_some_and(|info| {
            info.commits
                .iter()
                .any(|m| m.unpack().is_ok_and(|p| p.producer == account("b")))
        })
    }
}

/// The node as producer `b` on a chain whose block 2 makes `{a, b, c, d}`
/// the BFT producers, with every producer in term 2 (leader `c`).
fn script() -> (Script, Checksum256) {
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let chain = ForkDb::new_for_test(
        system_context,
        Box::new(|prev, _block| Ok(prev.revision.clone().expect("the block before was executed"))),
    )
    .unwrap();
    // (Started as producer `b` with the operator's word that it has signed
    // nothing: the directory and the chain are new. Without it a producer
    // that learns its chain from a peer and has no consensus record waits,
    // `consensus_record.rs`.)
    let mut node = Node::new_as(chain, account("b"), |node| node.cft.record.skip_wait = true).unwrap();
    node.connect_peer(PEER, true).unwrap();
    let mut script = Script { _dir: dir, node };

    // Block 2: the consensus change, irreversible with itself (as the boot
    // block of a chain is).
    let mut genesis = block(&Checksum256::default(), 2, 0, "a", 0);
    genesis.block.header.commitNum = 2;
    genesis.block.header.newConsensus = Some(Consensus {
        data: ConsensusData::BftConsensus(BftConsensus {
            producers: ["a", "b", "c", "d"]
                .iter()
                .map(|name| Producer {
                    name: account(name),
                    auth: Claim::default(),
                    finality: None,
                })
                .collect(),
        }),
        services: Vec::new(),
        wasmConfig: Default::default(),
        aggregateFinality: None,
    });
    let root = script.block(&genesis);
    assert_eq!(*script.node.chain.get_head_state().block_id(), root);
    assert_eq!(script.node.state, psinode::blocknet::ProducerState::Follower);

    // a, c and d say they are in term 2; more than a third: the node follows.
    for producer in ["a", "c", "d"] {
        script.view_change(producer, 2, None);
    }
    assert_eq!(script.node.current_term, 2);
    (script, root)
}

/// Two blocks of the leader of term 2 at height 3, the second greater by id
/// (the fork choice prefers it).
fn siblings(root: &Checksum256) -> (SignedBlock, SignedBlock) {
    let first = block(root, 3, 2, "c", 0);
    let second = (1..)
        .map(|salt| block(root, 3, 2, "c", salt))
        .find(|b| id_of(b) > id_of(&first))
        .unwrap();
    (first, second)
}

#[test]
fn a_producer_prepares_the_leaders_block() {
    let (mut script, root) = script();
    let (b1, _) = siblings(&root);
    let id = script.block(&b1);
    assert!(script.prepared_by_me(&id));
    assert!(!script.committed_by_me(&id));
    // With the prepares of two more producers the block is prepared by a
    // quorum, and the node commits it.
    script.prepare("a", &id);
    assert!(!script.committed_by_me(&id));
    script.prepare("c", &id);
    assert!(script.committed_by_me(&id));
    // Two more commits make it irreversible.
    script.commit("a", &id);
    assert_eq!(script.node.chain.commit_index(), 1);
    script.commit("c", &id);
    assert_eq!(script.node.chain.commit_index(), 3);
}

#[test]
fn a_producer_does_not_prepare_or_commit_a_conflicting_block_of_the_same_term() {
    let (mut script, root) = script();
    let (b1, b2) = siblings(&root);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));

    // The leader's second block at the same height becomes the head (it is
    // the greater block), and is not prepared.
    let id2 = script.block(&b2);
    assert_eq!(*script.node.chain.get_head_state().block_id(), id2);
    assert!(!script.prepared_by_me(&id2));

    // Not even when the three others have prepared it: the node records
    // that the block is prepared by a quorum, and still signs nothing for
    // it in this term.
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.prepared_by_me(&id2));
    assert!(!script.committed_by_me(&id2));
    for producer in ["a", "c", "d"] {
        script.commit(producer, &id2);
    }
    assert!(!script.committed_by_me(&id2));
    // (Three commits are a quorum: the block is irreversible for the node
    // all the same.)
    assert_eq!(script.node.chain.commit_index(), 3);
    assert!(script.prepared_by_me(&id1));
    assert!(!script.prepared_by_me(&id2));
}

#[test]
fn a_later_term_takes_the_producer_to_the_other_fork() {
    let (mut script, root) = script();
    let (b1, b2) = siblings(&root);
    let id1 = script.block(&b1);
    let id2 = script.block(&b2);
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(script.prepared_by_me(&id1) && !script.prepared_by_me(&id2));

    // Term 3 (leader d): every other producer's view change names the
    // block they prepared, with the prepares.
    for producer in ["a", "c", "d"] {
        script.view_change(producer, 3, Some((&id2, 2, &["a", "c", "d"])));
    }
    assert_eq!(script.node.current_term, 3);

    // The new leader's block on that fork is prepared: "Forks are allowed
    // on a new term".
    let b3 = block(&id2, 4, 3, "d", 0);
    let id3 = script.block(&b3);
    assert_eq!(*script.node.chain.get_head_state().block_id(), id3);
    assert!(script.prepared_by_me(&id3));

    // A block of the same leader and term on the fork the node left is
    // outside the view's subtree: never the head, never prepared.
    let b4 = block(&id1, 4, 3, "d", 0);
    let id4 = script.block(&b4);
    assert_eq!(*script.node.chain.get_head_state().block_id(), id3);
    assert!(!script.prepared_by_me(&id4));

    // In all of it the node signed one prepare per height and term.
    let signed: Vec<String> = common::logged()
        .into_iter()
        .filter_map(|(_, _, text)| text.strip_prefix("Signed prepare: ").map(str::to_string))
        .collect();
    assert_eq!(signed.len(), 2, "{signed:?}");
}

// ---- A threshold of confirmations is a threshold of distinct producers ----

fn confirms(who: &[&str]) -> Vec<ProducerConfirm> {
    who.iter()
        .map(|name| ProducerConfirm {
            producer: account(name),
            signature: Vec::new(),
        })
        .collect()
}

/// A block on `previous` whose `auxConsensusData` says that `who` committed
/// block `committed`.
fn block_with_proof(previous: &Checksum256, num: u32, committed: u32, who: &[&str]) -> SignedBlock {
    let mut b = block(previous, num, 2, "c", 0);
    b.auxConsensusData = Some(psio::to_pssz(&psinode_net::BlockConfirm {
        blockNum: committed,
        commits: confirms(who),
        nextCommits: None,
        aggregate: None,
        nextAggregate: None,
    }));
    b
}

/// What the node makes of a block with the given proof for block 3: whether
/// it took the block, and its irreversible block afterwards.
fn offer_proof(who: &[&str]) -> (bool, u32) {
    let (mut script, root) = script();
    let (b1, _) = siblings(&root);
    let id1 = script.block(&b1);
    assert_eq!(script.node.chain.commit_index(), 1);
    let b2 = block_with_proof(&id1, 4, 3, who);
    let id2 = id_of(&b2);
    // (Not `Script::recv`: a refused block disconnects the peer.)
    script
        .node
        .recv(
            PEER,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(&b2)),
            }),
        )
        .unwrap();
    let taken = script.node.chain.get_state(&id2).is_some();
    assert_eq!(taken, script.node.stats.peers_disconnected_for_error == 0);
    (taken, script.node.chain.commit_index())
}

/// A relayed block can carry any `auxConsensusData`: it is not covered by
/// the block's signature. One producer's commit, repeated, is not a proof.
#[test]
fn a_proof_of_one_commit_repeated_is_refused() {
    assert_eq!(offer_proof(&["a", "a", "a"]), (false, 1));
    assert_eq!(offer_proof(&["a", "a", "a", "a"]), (false, 1));
    // two producers are not three
    assert_eq!(offer_proof(&["a", "a", "c"]), (false, 1));
    // a producer twice next to a threshold of others: never in a proof
    assert_eq!(offer_proof(&["a", "a", "c", "d"]), (false, 1));
    // out of order: no honest node sends this
    assert_eq!(offer_proof(&["c", "a", "d"]), (false, 1));
    assert_eq!(offer_proof(&["a", "c", "a", "d"]), (false, 1));
}

#[test]
fn a_proof_of_distinct_producers_is_accepted() {
    assert_eq!(offer_proof(&["a", "c", "d"]), (true, 3));
    assert_eq!(offer_proof(&["a", "b", "c", "d"]), (true, 3));
}

/// The node after every other producer's view change to term 3 named the
/// second sibling as prepared by `who`: whether it then prepares the new
/// leader's block on that fork (it does when the leader's view change is
/// valid).
fn follows_view_change_with_prepares(who: &[&str]) -> bool {
    let (mut script, root) = script();
    let (b1, b2) = siblings(&root);
    script.block(&b1);
    let id2 = script.block(&b2);
    for producer in ["a", "c", "d"] {
        let msg = ViewChangeMessage {
            term: 3,
            producer: account(producer),
            signer: Claim::default(),
            best_prepared: id2,
            best_prepared_term: 2,
            prepares: confirms(who),
            nextPrepares: None,
        };
        script.recv(Message::ViewChange(SignedMessage::new(&msg, Vec::new())));
    }
    assert_eq!(script.node.current_term, 3);
    let b3 = block(&id2, 4, 3, "d", 0);
    let id3 = script.block(&b3);
    script.prepared_by_me(&id3)
}

/// The prepares of a view change: one producer's prepare repeated does not
/// make a block prepared.
#[test]
fn a_view_change_of_one_prepare_repeated_is_not_valid() {
    assert!(follows_view_change_with_prepares(&["a", "c", "d"]));
    assert!(!follows_view_change_with_prepares(&["a", "a", "a"]));
    assert!(!follows_view_change_with_prepares(&["a", "a", "c"]));
    assert!(!follows_view_change_with_prepares(&["c", "a", "d"]));
    // A producer listed twice is counted once: an older node can send this
    // during a BFT -> CFT joint consensus.
    assert!(follows_view_change_with_prepares(&["a", "a", "c", "d"]));
}

/// The signatures of a snapshot: the weak threshold is of distinct
/// producers, in any order.
#[test]
fn snapshot_signatures_count_distinct_producers() {
    let (mut script, root) = script();
    let (b1, _) = siblings(&root);
    let id1 = script.block(&b1);
    let state = script.node.chain.get_state(&id1).cloned().unwrap();
    assert_eq!(state.producers.weak_threshold(), 2);
    let checksum = psibase::StateChecksum {
        serviceRoot: Checksum256::default(),
        nativeRoot: Checksum256::default(),
    };
    let sigs = |who: &[&str]| -> Vec<psibase::StateSignature> {
        who.iter()
            .map(|name| psibase::StateSignature {
                account: account(name),
                claim: Claim::default(),
                rawData: Vec::new(),
            })
            .collect()
    };
    let verify = |who: &[&str]| {
        script
            .node
            .chain
            .verify_snapshot_signatures(&state.producers, &checksum, &sigs(who))
            .is_ok()
    };
    assert!(!verify(&["a", "a"]));
    assert!(!verify(&["a", "a", "a"]));
    assert!(!verify(&["a"]));
    assert!(!verify(&["a", "x"]));
    assert!(verify(&["a", "c"]));
    // The order a node stores and sends them in is the order they arrived
    assert!(verify(&["c", "a"]));
    assert!(verify(&["c", "a", "c"]));
}
