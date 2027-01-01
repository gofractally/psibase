//! The block feed with and without the proofs sections of blocks
//! (`doc/consensus/block-sections.md`, sections 4 and 5): what a node
//! sends each peer by what the peer's `InitMessage` said, what a node
//! that has no proofs sends, and what a node that verifies proofs does
//! with a block that has none.
//!
//! The chain is this test's: blocks with the bytes of a body and no
//! execution (`ForkDb::new_for_test`), as in `leaving.rs`. Nodes that
//! execute real signed transactions are in the live test
//! (`programs/psinode/tests/test_block_proofs.py`).

mod common;

use common::open;
use psibase::{
    block_id, body_matches_header, AccountNumber, Block, BlockHeader, CftConsensus, Checksum256,
    Claim, Consensus, ConsensusData, Producer, SignedBlock, SignedTransaction,
};
use psinode::blocknet::ProducerState;
use psinode::node::{Action, Node};
use psinode_native::fork_db::ForkDb;
use psinode_net::{BlockMessage, ExtendedBlockId, HelloRequest, Message, PeerId};
use psinode_storage::OpenMode;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

/// A block with `n` transactions of some size, each with one proof of 64
/// bytes and 8 bytes of subjective data, and the hashes of that body.
fn block(previous: &Checksum256, num: u32, n: u8) -> SignedBlock {
    let mut block = Block {
        header: BlockHeader {
            previous: *previous,
            blockNum: num,
            time: psibase::BlockTime::from_ticks(num),
            producer: account("a"),
            term: 0,
            commitNum: 2,
            // (no row of the deployment tree is in these states)
            deploymentRoot: Some(psibase::deployments::empty()),
            ..Default::default()
        },
        proofs: Some(Vec::new()),
        ..Default::default()
    };
    for i in 0..n {
        let trx = SignedTransaction {
            transaction: psio::pssz::Nested::new(&psibase::Transaction {
                tapos: Default::default(),
                actions: vec![psibase::Action {
                    sender: account("alice"),
                    service: account("tokens"),
                    method: psibase::MethodNumber::from("credit"),
                    rawData: vec![i ^ num as u8; 150],
                }],
                claims: vec![Claim {
                    verifier: [0x5c; 32].into(),
                    rawData: vec![3; 60],
                }],
            })
            .unwrap(),
            proofs: vec![vec![0xee; 64]],
            subjectiveData: Some(vec![vec![i; 8], vec![]]),
        };
        block.push(trx);
    }
    block.proofHash = psibase::proof_hash(block.proofs.as_ref().unwrap());
    block.header.trxHash = psibase::trx_hash(&block).unwrap();
    SignedBlock {
        block,
        signature: vec![7; 64],
        auxConsensusData: None,
    }
}

fn genesis() -> SignedBlock {
    let mut genesis = block(&Checksum256::default(), 2, 0);
    genesis.block.header.newConsensus = Some(Consensus {
        data: ConsensusData::CftConsensus(CftConsensus {
            producers: vec![Producer {
                name: account("a"),
                auth: Claim::default(),
                finality: None,
            }],
        }),
        services: Vec::new(),
        wasmConfig: Default::default(),
        aggregateFinality: None,
    });
    genesis
}

struct Script {
    _dir: tempfile::TempDir,
    node: Node,
    /// The blocks of the chain, from the genesis block on.
    blocks: Vec<SignedBlock>,
}

const SOURCE: PeerId = 0;

impl Script {
    /// A node that follows a chain of four blocks, the last three with
    /// transactions, which it was sent by `SOURCE` (in the form
    /// `source_form` makes of each block).
    fn new(without_proofs: bool, source_form: fn(&SignedBlock) -> SignedBlock) -> Script {
        common::record_log();
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let mut chain = ForkDb::new_for_test(
            system_context,
            Box::new(|prev, _block| {
                Ok(prev
                    .revision
                    .clone()
                    .expect("the block before was executed"))
            }),
        )
        .unwrap();
        // (These blocks are of 1970: a node that follows would wait for
        // more of the past before it executes them. `catch_up.rs` is the
        // test of that.)
        chain.catch_up = false;
        let mut node = Node::new(chain).unwrap();
        if without_proofs {
            node.without_proofs();
        }
        node.connect_peer(SOURCE, true).unwrap();
        let mut blocks = vec![genesis()];
        for (num, n) in [(3, 2u8), (4, 5), (5, 1)] {
            let previous = block_id(&blocks.last().unwrap().block.header);
            blocks.push(block(&previous, num, n));
        }
        let mut script = Script {
            _dir: dir,
            node,
            blocks,
        };
        for block in script.blocks.clone() {
            script.receive(SOURCE, &source_form(&block));
        }
        assert_eq!(script.node.chain.get_head().blockNum, 5);
        script.node.actions.clear();
        script
    }

    fn receive(&mut self, peer: PeerId, block: &SignedBlock) {
        self.node
            .recv(
                peer,
                Message::Block(BlockMessage {
                    block: psio::pssz::Nested::new(block).unwrap(),
                }),
            )
            .unwrap();
    }

    /// A peer connects, says what it says of the proofs sections, and has
    /// the genesis block: the blocks the node then sends it, in order,
    /// every write completing at once.
    fn serve(&mut self, peer: PeerId, proofs: bool) -> Vec<Vec<u8>> {
        self.node.connect_peer(peer, proofs).unwrap();
        let genesis = &self.blocks[0].block.header;
        self.node
            .recv(
                peer,
                Message::Hello(HelloRequest {
                    xid: ExtendedBlockId {
                        _id: block_id(genesis),
                        _num: 2,
                    },
                    committed: true,
                }),
            )
            .unwrap();
        let mut sent = Vec::new();
        while let Some(action) = self.node.actions.pop_front() {
            if let Action::Send {
                peer: to,
                frame,
                notify,
            } = action
            {
                if to == peer {
                    if let Ok(Some(Message::Block(message))) = psinode_net::decode_native(&frame) {
                        sent.push(message.block.into_bytes());
                    }
                }
                if notify {
                    self.node.on_sent(to, true).unwrap();
                }
            }
        }
        sent
    }
}

fn as_it_is(block: &SignedBlock) -> SignedBlock {
    block.clone()
}

fn stripped(block: &SignedBlock) -> SignedBlock {
    SignedBlock {
        block: block.block.clone().without_proofs(),
        ..block.clone()
    }
}

/// One node, one stored chain, two peers: each is sent the same blocks in
/// the form it asked for.
#[test]
fn a_node_sends_each_peer_blocks_in_the_form_the_peer_asked_for() {
    let mut script = Script::new(false, as_it_is);
    let full = script.serve(1, true);
    let light = script.serve(2, false);
    assert_eq!(full.len(), 3, "blocks 3 to 5");
    assert_eq!(light.len(), 3);
    for ((full, light), original) in full.iter().zip(&light).zip(&script.blocks[1..]) {
        // With proofs: the block's bytes as the node was given them.
        assert_eq!(full, &psio::to_pssz(original));
        // Without: the same block, the same id, the same signature, the
        // other sections and what stands for the proofs; only the section
        // is gone, and the block still is the one its header names.
        let got: SignedBlock = psio::from_pssz(light).unwrap();
        assert_eq!(got.block.proofs, None);
        assert_eq!(got, stripped(original));
        assert_eq!(
            block_id(&got.block.header),
            block_id(&original.block.header)
        );
        assert!(body_matches_header(&got.block));
        // What is saved is the proofs and their lengths.
        let n = original.block.transactions.len();
        // (64 bytes a transaction here, and a few for each length.)
        let saved = full.len() - light.len();
        assert!(
            saved > n * 64 && saved <= 16 + n * (64 + 8),
            "{saved} bytes for {n} transactions"
        );
    }
    let bytes = |blocks: &[Vec<u8>]| blocks.iter().map(Vec::len).sum::<usize>() as u64;
    assert_eq!(script.node.block_bytes_sent, bytes(&full) + bytes(&light));
    assert!(bytes(&light) < bytes(&full));
}

/// A node that has no proofs sections sends blocks to a peer that takes
/// them that way, and none to a peer that has the proofs. It takes blocks
/// in either form.
#[test]
fn a_node_without_proofs_is_no_source_of_blocks_for_a_node_that_has_them() {
    for source_form in [stripped as fn(&SignedBlock) -> SignedBlock, as_it_is] {
        let mut script = Script::new(true, source_form);
        assert!(!script.node.keeps_proofs());
        // To a node with the proofs: nothing, and the connection stays.
        assert!(script.serve(1, true).is_empty());
        assert!(script.node.peers.iter().any(|p| p.id == 1));
        assert_eq!(
            script.node.peers_owed_the_head(),
            0,
            "it owes that peer no block"
        );
        // To another node without: the blocks, without the section.
        let light = script.serve(2, false);
        assert_eq!(light.len(), 3);
        for (light, original) in light.iter().zip(&script.blocks[1..]) {
            assert_eq!(light, &psio::to_pssz(&stripped(original)));
        }
        // A block that comes later goes the same ways.
        let next = block(&block_id(&script.blocks[3].block.header), 6, 3);
        script.receive(SOURCE, &source_form(&next));
        assert_eq!(script.node.chain.get_head().blockNum, 6);
        let mut to: Vec<PeerId> = Vec::new();
        while let Some(action) = script.node.actions.pop_front() {
            if let Action::Send {
                peer,
                frame,
                notify,
            } = action
            {
                if matches!(
                    psinode_net::decode_native(&frame),
                    Ok(Some(Message::Block(_)))
                ) {
                    to.push(peer);
                }
                if notify {
                    script.node.on_sent(peer, true).unwrap();
                }
            }
        }
        assert_eq!(to, [2]);
    }
}

/// Such a node never is a producer and signs nothing.
#[test]
fn a_node_without_proofs_takes_no_producers_name_and_signs_nothing() {
    let mut script = Script::new(true, stripped);
    let refused = script.node.set_producer_id(account("a"));
    assert!(refused.is_err(), "a producer's name is refused");
    assert_eq!(script.node.self_, AccountNumber::default());
    assert!(!matches!(
        script.node.state,
        ProducerState::Leader | ProducerState::Follower | ProducerState::Candidate
    ));
    // If anything ever put it in a producer's state, the run loop's check
    // sees it and stops the node.
    assert!(!script.node.embedded_follower_became_producer());
    script.node.state = ProducerState::Follower;
    assert!(script.node.embedded_follower_became_producer());
}

/// A node that verifies proofs (every node that was not started without
/// them) refuses a block that has no proofs section when it is given it,
/// keeps nothing of it, and drops the peer.
#[test]
fn a_node_that_verifies_proofs_refuses_a_block_without_them() {
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    assert!(system_context.verifies_transaction_proofs());
    // The node's own fork database: blocks are verified and executed.
    let mut node = Node::new(ForkDb::new(system_context).unwrap()).unwrap();
    node.connect_peer(SOURCE, false).unwrap();
    let head = node.chain.get_head_state().info.blockId;
    let first = stripped(&block(&head, node.chain.get_head().blockNum + 1, 1));
    let id = block_id(&first.block.header);
    node.recv(
        SOURCE,
        Message::Block(BlockMessage {
            block: psio::pssz::Nested::new(&first).unwrap(),
        }),
    )
    .unwrap();
    assert!(
        node.chain.get(&id).unwrap().is_none(),
        "nothing of the block is kept"
    );
    assert!(
        node.stats
            .last_peer_error
            .as_deref()
            .is_some_and(|e| e.contains("block has no proofs section")),
        "{:?}",
        node.stats.last_peer_error
    );
    assert!(node
        .actions
        .iter()
        .any(|a| matches!(a, Action::Disconnect { peer } if *peer == SOURCE)));
}

/// R7: a node holds the body of a block to the header's `trxHash` when
/// the block arrives. A block that was altered in any section is refused
/// with one message before its signature is looked at, nothing of it is
/// kept, and the peer is dropped; a node without proofs does the same
/// with what it has.
#[test]
fn a_block_whose_body_is_not_the_headers_is_refused_when_it_arrives() {
    use psinode_native::fork_db::BODY_IS_NOT_THE_HEADERS;
    common::record_log();
    type Change = fn(&mut Block);
    let with_proofs: [(&str, Change); 6] = [
        ("a byte of a transaction", |b| {
            let last = b.transactions.pop().unwrap();
            let mut raw = last.into_bytes();
            *raw.last_mut().unwrap() ^= 1;
            b.transactions.push(psio::pssz::Nested::unchecked(raw));
        }),
        ("a byte of the subjective data", |b| {
            b.subjectiveData[0][0][0] ^= 1
        }),
        ("one more item of subjective data", |b| {
            b.subjectiveData[1].push(Vec::new())
        }),
        ("a byte of a proof", |b| {
            b.proofs.as_mut().unwrap()[0][0][0] ^= 1
        }),
        ("proofHash", |b| b.proofHash[0] ^= 1),
        ("a section one entry short", |b| {
            b.subjectiveData.pop();
        }),
    ];
    let without_proofs: [(&str, Change); 3] = [with_proofs[0], with_proofs[1], with_proofs[4]];
    for trusting in [false, true] {
        let changes: &[(&str, Change)] = if trusting {
            &without_proofs
        } else {
            &with_proofs
        };
        for (what, change) in changes {
            let dir = tempfile::tempdir().unwrap();
            let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
            if trusting {
                system_context.trust_producers_for_transaction_proofs();
            }
            let mut node = Node::new(ForkDb::new(system_context).unwrap()).unwrap();
            if trusting {
                node.without_proofs();
            }
            node.connect_peer(SOURCE, true).unwrap();
            let head = node.chain.get_head_state().info.blockId;
            let good = block(&head, node.chain.get_head().blockNum + 1, 2);
            let good = if trusting { stripped(&good) } else { good };
            let mut bad = good.clone();
            change(&mut bad.block);
            assert!(
                body_matches_header(&good.block) && !body_matches_header(&bad.block),
                "{what}"
            );
            // The header is the same: so are the id and the signature.
            let id = block_id(&bad.block.header);
            assert_eq!(id, block_id(&good.block.header));
            node.recv(
                SOURCE,
                Message::Block(BlockMessage {
                    block: psio::pssz::Nested::unchecked(psio::to_pssz(&bad)),
                }),
            )
            .unwrap();
            assert!(
                node.chain.get(&id).unwrap().is_none(),
                "{what}: nothing of the block is kept"
            );
            assert_eq!(node.chain.bodies_checked, 0, "{what}");
            assert!(
                node.stats
                    .last_peer_error
                    .as_deref()
                    .is_some_and(|e| e.ends_with(BODY_IS_NOT_THE_HEADERS)),
                "{what}: {:?}",
                node.stats.last_peer_error
            );
            assert!(
                node.actions
                    .iter()
                    .any(|a| matches!(a, Action::Disconnect { peer } if *peer == SOURCE)),
                "{what}"
            );
            // The block as it was made gets past this check.
            node.connect_peer(1, true).unwrap();
            let _ = node.recv(
                1,
                Message::Block(BlockMessage {
                    block: psio::pssz::Nested::new(&good).unwrap(),
                }),
            );
            assert_eq!(node.chain.bodies_checked, 1, "{what}");
        }
    }
}

/// R7 holds the body to the tree under `trxHash`
/// (`doc/consensus/block-sections.md`, section 2). The hash is worked out
/// here by the rule, for a block of two transactions: two leaves under
/// one node, which is mixed with the id of the block before. A block
/// whose header has that hash gets past the check. One whose header has
/// the hash of the same body in a row, as it was before the tree, or the
/// tree's hash for another block before, is refused.
#[test]
fn the_body_is_held_to_the_tree_of_its_transactions() {
    use psibase::sha256;
    use psinode_native::fork_db::BODY_IS_NOT_THE_HEADERS;
    common::record_log();
    let le32 = |n: usize| (n as u32).to_le_bytes();
    let list = |items: &[Vec<u8>]| {
        let mut out = le32(items.len()).to_vec();
        for item in items {
            out.extend_from_slice(&le32(item.len()));
            out.extend_from_slice(item);
        }
        out
    };
    let tree = |block: &Block, previous: &Checksum256| -> Checksum256 {
        let leaf = |i: usize| {
            let id = sha256(block.transactions[i].bytes());
            let subjective = sha256(&list(&block.subjectiveData[i]));
            sha256(&[&[0x00][..], &id[..], &subjective[..]].concat())
        };
        let node = sha256(
            &[
                &[0x01][..],
                &previous[..],
                &le32(1),
                &le32(0),
                &leaf(0)[..],
                &leaf(1)[..],
            ]
            .concat(),
        );
        sha256(&[&node[..16], &block.proofHash[..]].concat())
    };
    let row = |block: &Block| -> Checksum256 {
        let mut rows = Vec::new();
        for (transaction, subjective) in block.transactions.iter().zip(&block.subjectiveData) {
            rows.extend_from_slice(&le32(transaction.bytes().len()));
            rows.extend_from_slice(transaction.bytes());
            rows.extend_from_slice(&list(subjective));
        }
        sha256(&[&sha256(&rows)[..], &block.proofHash[..]].concat())
    };
    for (what, taken) in [
        ("the tree", true),
        ("the body in a row", false),
        ("the tree for another block before", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let mut node = Node::new(ForkDb::new(system_context).unwrap()).unwrap();
        node.connect_peer(SOURCE, true).unwrap();
        let head = node.chain.get_head_state().info.blockId;
        let mut sent = block(&head, node.chain.get_head().blockNum + 1, 2);
        assert_eq!(sent.block.header.previous, head);
        sent.block.header.trxHash = match what {
            "the tree" => tree(&sent.block, &head),
            "the body in a row" => row(&sent.block),
            _ => tree(&sent.block, &sha256(b"another block before")),
        };
        let id = block_id(&sent.block.header);
        let _ = node.recv(
            SOURCE,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::new(&sent).unwrap(),
            }),
        );
        assert_eq!(node.chain.bodies_checked, u64::from(taken), "{what}");
        if !taken {
            assert!(
                node.chain.get(&id).unwrap().is_none(),
                "{what}: nothing of the block is kept"
            );
            assert!(
                node.stats
                    .last_peer_error
                    .as_deref()
                    .is_some_and(|e| e.ends_with(BODY_IS_NOT_THE_HEADERS)),
                "{what}: {:?}",
                node.stats.last_peer_error
            );
        }
    }
}

/// Section 12, W5: a block in compressed parts is bounded before anything
/// of it is inflated, must inflate to what it says, and is then held to
/// its header as any block is. A node that did not ask for parts refuses
/// them.
#[test]
fn a_block_in_parts_is_checked_before_it_is_taken() {
    use psinode::blocknet::{BLOCK_PARTS_NOT_ASKED_FOR, BLOCK_PARTS_REFUSED};
    use psinode_native::fork_db::BODY_IS_NOT_THE_HEADERS;
    use psinode_net::BlockPartsMessage;
    common::record_log();
    type Spoil = fn(&SignedBlock) -> Vec<u8>;
    let cases: [(&str, bool, Spoil, String); 6] = [
        (
            "a part that says it is 4 GiB",
            true,
            |b| {
                let mut row = psibase::to_stored(&b.block);
                let at = 1 + 4 + psibase::stored_header_bytes(&row).unwrap().len() + 32;
                assert_eq!(row[at], psibase::PART_DEFLATE);
                row[at + 1..at + 5].copy_from_slice(&u32::MAX.to_le_bytes());
                row
            },
            format!("{BLOCK_PARTS_REFUSED}: its parts say they are longer than a block may be"),
        ),
        (
            "a part that says one byte more than it holds",
            true,
            |b| {
                let mut row = psibase::to_stored(&b.block);
                let at = 1 + 4 + psibase::stored_header_bytes(&row).unwrap().len() + 32;
                let n = u32::from_le_bytes(row[at + 1..at + 5].try_into().unwrap());
                row[at + 1..at + 5].copy_from_slice(&(n + 1).to_le_bytes());
                row
            },
            format!("{BLOCK_PARTS_REFUSED}: a part does not decompress to the length it says"),
        ),
        (
            "cut short",
            true,
            |b| {
                let mut row = psibase::to_stored(&b.block);
                row.pop();
                row
            },
            format!("{BLOCK_PARTS_REFUSED}: it ends in a part"),
        ),
        (
            "the block as it is, not in parts",
            true,
            |b| psio::to_pssz(&b.block),
            format!("{BLOCK_PARTS_REFUSED}: its first byte is not 01"),
        ),
        (
            "another body in well made parts",
            true,
            |b| {
                let mut bad = b.block.clone();
                bad.subjectiveData[0][0][0] ^= 1;
                psibase::to_stored(&bad)
            },
            BODY_IS_NOT_THE_HEADERS.to_string(),
        ),
        (
            "parts that were not asked for",
            false,
            |b| psibase::to_stored(&b.block),
            BLOCK_PARTS_NOT_ASKED_FOR.to_string(),
        ),
    ];
    for (what, asks, spoil, error) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let mut node = Node::new(ForkDb::new(system_context).unwrap()).unwrap();
        if !asks {
            node.uncompressed();
        }
        node.connect_peer_as(SOURCE, true, true).unwrap();
        let head = node.chain.get_head_state().info.blockId;
        // (Enough of the same to deflate.)
        let good = block(&head, node.chain.get_head().blockNum + 1, 40);
        let id = block_id(&good.block.header);
        let parts = |row: Vec<u8>| {
            Message::BlockParts(BlockPartsMessage {
                block: row,
                signature: good.signature.clone(),
                auxConsensusData: good.auxConsensusData.clone(),
            })
        };
        node.recv(SOURCE, parts(spoil(&good))).unwrap();
        assert!(
            node.chain.get(&id).unwrap().is_none(),
            "{what}: nothing of the block is kept"
        );
        assert_eq!(node.chain.bodies_checked, 0, "{what}");
        assert!(
            node.stats
                .last_peer_error
                .as_deref()
                .is_some_and(|e| e.ends_with(&error)),
            "{what}: {:?}",
            node.stats.last_peer_error
        );
        assert!(
            node.actions
                .iter()
                .any(|a| matches!(a, Action::Disconnect { peer } if *peer == SOURCE)),
            "{what}"
        );
        if asks {
            // The block in the parts it was made in gets past these
            // checks, deflated or as it is.
            node.connect_peer_as(1, true, true).unwrap();
            let _ = node.recv(1, parts(psibase::to_stored(&good.block)));
            assert_eq!(node.chain.bodies_checked, 1, "{what}");
        }
    }
}

/// Section 12, W2: each peer is sent the form it asked for, with or
/// without the proofs as it asked; the block is the same block.
#[test]
fn a_peer_is_sent_blocks_in_the_form_it_asked_for() {
    let mut script = Script::new(false, |block| block.clone());
    let as_they_are = script.serve(10, true);
    assert_eq!(as_they_are.len(), 3);
    for (peer, proofs) in [(11, true), (12, false)] {
        script.node.connect_peer_as(peer, proofs, true).unwrap();
        let genesis = block_id(&script.blocks[0].block.header);
        script
            .node
            .recv(
                peer,
                Message::Hello(HelloRequest {
                    xid: ExtendedBlockId {
                        _id: genesis,
                        _num: 2,
                    },
                    committed: true,
                }),
            )
            .unwrap();
        let mut got = Vec::new();
        while let Some(action) = script.node.actions.pop_front() {
            if let Action::Send {
                peer: to,
                frame,
                notify,
            } = action
            {
                if to == peer {
                    match psinode_net::decode_native(&frame) {
                        Ok(Some(Message::BlockParts(message))) => got.push(message),
                        Ok(Some(Message::Block(_))) => {
                            panic!("a block as it is, to a peer that asked for parts")
                        }
                        _ => {}
                    }
                }
                if notify {
                    script.node.on_sent(to, true).unwrap();
                }
            }
        }
        assert_eq!(got.len(), 3);
        for (message, packed) in got.iter().zip(&as_they_are) {
            let whole: SignedBlock = psio::from_pssz(packed).unwrap();
            let block = psibase::from_stored_within(&message.block, 16 << 20).unwrap();
            assert_eq!(
                block,
                if proofs {
                    whole.block.clone()
                } else {
                    whole.block.clone().without_proofs()
                }
            );
            assert_eq!(message.signature, whole.signature);
            assert_eq!(message.auxConsensusData, whole.auxConsensusData);
        }
    }
}
