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
//! What the same node does after a restart is tested live
//! (`live/sync_live.py --phase produce-bft`, which kills a producer mid-round):
//! nothing of this is persisted, in the C++ or here (NOTES.md,
//! "Production").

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
    let mut node = Node::new(chain).unwrap();
    node.set_producer_id(account("b")).unwrap();
    node.connect(PEER).unwrap();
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
                })
                .collect(),
        }),
        services: Vec::new(),
        wasmConfig: Default::default(),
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
