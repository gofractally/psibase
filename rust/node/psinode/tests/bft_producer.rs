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
    AccountNumber, BftConsensus, Block, BlockHeader, BlockInfo, Checksum256, Claim, Consensus,
    ConsensusData, Producer, SignedBlock, StatusRow,
};
use psinode::node::Node;
use psinode_native::db::Database;
use psinode_native::fork_db::ForkDb;
use psinode_net::{
    BlockMessage, CommitMessage, Message, PrepareMessage, ProducerConfirm, SignedMessage,
    ViewChangeMessage,
};
use psinode_storage::OpenMode;

const PEER: psinode_net::PeerId = 0;

/// A script's producer letter is a role in the order of the account
/// numbers, not the account of that name: see `common::script_account`.
fn account(name: &str) -> AccountNumber {
    common::script_account(name)
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

/// A block of `producer` on `previous`; `salt` tells siblings apart.
/// (Its time is `100 * num + salt` seconds: every salt is below 100, so a
/// block is later than every block of a lower number whatever the salts.)
fn block(previous: &Checksum256, num: u32, term: u32, producer: &str, salt: i64) -> SignedBlock {
    SignedBlock {
        block: Block {
            header: BlockHeader {
                previous: *previous,
                blockNum: num,
                time: psibase::block_time_from_seconds(100 * i64::from(num) + salt).unwrap(),
                producer: account(producer),
                term,
                commitNum: 1,
                // (no row of the deployment tree is in these states)
                deploymentRoot: Some(psibase::deployments::empty()),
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
        assert_eq!(
            self.node.stats.peers_disconnected_for_error, 0,
            "{:?}",
            self.node.stats.last_peer_error
        );
        self.node.actions.clear();
    }

    fn block(&mut self, block: &SignedBlock) -> Checksum256 {
        self.recv(Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(block)),
        }));
        id_of(block)
    }

    fn view_change(
        &mut self,
        producer: &str,
        term: u32,
        prepared: Option<(&Checksum256, u32, &[&str])>,
    ) {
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

    /// A view change with no prepares that names `best_prepared` as prepared
    /// in `best_prepared_term`, whatever the two are. (The producers of
    /// this chain have no key, so the empty proof is the producer's valid
    /// signature: the message is signed by `producer` as any other here.)
    fn bare_view_change(
        &mut self,
        producer: &str,
        term: u32,
        best_prepared: Checksum256,
        best_prepared_term: u32,
    ) {
        let msg = ViewChangeMessage {
            term,
            producer: account(producer),
            signer: Claim::default(),
            best_prepared,
            best_prepared_term,
            prepares: Vec::new(),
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
    script_with(false)
}

/// `block_log`: each block is written to the block log of its state, as
/// execution by the chain's services does. A block behind the last
/// irreversible one, whose state the node has dropped, is then still known
/// to it by number (`ForkDb::get_block_id`, `ForkDb::get`).
fn script_with(block_log: bool) -> (Script, Checksum256) {
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, shared) = open(dir.path(), OpenMode::CreateNew);
    let executor: psinode_native::fork_db::TestExecutor = if block_log {
        Box::new(move |prev, block| {
            let db = Database::new(
                shared.clone(),
                prev.revision
                    .clone()
                    .expect("the block before was executed"),
            );
            let session = db.start_write(shared.create_writer())?;
            db.put_block(&block.block)?;
            // (The store tells the states of dead forks from the others by
            // the block each builds on, which it reads here.)
            let before = db.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())?;
            let status = StatusRow {
                debug: None,
                // (the id of the chain's first block, as `ForkDb::chain_id`
                // has it for a chain that is not executed)
                chainId: before.map_or_else(|| id_of(block), |row| row.chainId),
                current: block.block.header.clone(),
                head: Some(BlockInfo::new(block.block.header.clone())),
                consensus: Default::default(),
            };
            db.kv_put(StatusRow::DB, &psibase::status_key(), &status)?;
            Ok(session.write_revision(&id_of(block))?)
        })
    } else {
        Box::new(|prev, _block| {
            Ok(prev
                .revision
                .clone()
                .expect("the block before was executed"))
        })
    };
    let chain = ForkDb::new_for_test(system_context, executor).unwrap();
    // (Started as producer `b` with the operator's word that it has signed
    // nothing: the directory and the chain are new. Without it a producer
    // that learns its chain from a peer and has no consensus record waits,
    // `consensus_record.rs`.)
    let mut node =
        Node::new_as(chain, account("b"), |node| node.cft.record.skip_wait = true).unwrap();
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
    assert_eq!(
        script.node.state,
        psinode::blocknet::ProducerState::Follower
    );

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

// ---- A leader's view change that names no block it proves ----
//
// (gofractally/psibase#2450.) The leader's view change sets the limit the
// view is ready under (`is_term_ready`): the producers whose view change
// names a block no better than the leader's are counted. When the leader
// names a block the node has, the term and the prepares are checked
// (`validate_view_change`). When it names no block (the zero id), or a
// committed block the node holds no state for, nothing is checked and the
// view starts from the node's last irreversible block; the term in such a
// message must then be 0, as an honest producer sends it. With any other
// term a faulty leader would raise the limit above every honest view change
// and start the view below a block a quorum has signed commits for.

/// What the node (`b`) signs for a block `B` of the leader of term 3 (`d`)
/// that is a sibling of a block `E` of term 2 the node has committed, after
/// `d`'s view change named `forged` with no prepares: (prepared, committed).
///
/// `E` is at height `3 + committed`: the first `committed` blocks above the
/// root are made irreversible first.
fn signs_for_a_sibling_of_its_committed_block(
    committed: u32,
    forged: impl Fn(&Script, &Checksum256) -> (Checksum256, u32),
) -> (bool, bool) {
    let (mut script, root) = script_with(committed != 0);
    // Blocks of term 2 that every producer commits: irreversible.
    let mut parent = root;
    for num in 3..3 + committed {
        parent = script.block(&block(&parent, num, 2, "c", 0));
        for producer in ["a", "c"] {
            script.prepare(producer, &parent);
        }
        for producer in ["a", "c"] {
            script.commit(producer, &parent);
        }
        assert_eq!(script.node.chain.commit_index(), num);
    }
    let last_irreversible = script.node.chain.commit_index();
    let height = 3 + committed;

    // View 2: E is prepared by a quorum (a, b, c). The node sees it and
    // signs its commit. The commits of the others do not arrive: E is not
    // irreversible for the node.
    let e = block(&parent, height, 2, "c", 0);
    let id_e = script.block(&e);
    assert!(script.prepared_by_me(&id_e));
    script.prepare("a", &id_e);
    script.prepare("c", &id_e);
    assert!(script.committed_by_me(&id_e));
    assert_eq!(script.node.chain.commit_index(), last_irreversible);

    // View 3, leader d. The honest producers name E with its prepares, and
    // so does the node itself.
    for producer in ["a", "c"] {
        script.view_change(producer, 3, Some((&id_e, 2, &["a", "b", "c"])));
    }
    assert_eq!(script.node.current_term, 3);
    // d names something it proves nothing about.
    let (best_prepared, best_prepared_term) = forged(&script, &root);
    script.bare_view_change("d", 3, best_prepared, best_prepared_term);

    // d's block B in term 3, beside E.
    let b = block(&parent, height, 3, "d", 0);
    let id_b = script.block(&b);
    assert_ne!(id_b, id_e);
    let prepared = script.prepared_by_me(&id_b);
    // The others prepare B (a and c as they would if they were treated as
    // this node was).
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id_b);
    }
    let result = (
        prepared || script.prepared_by_me(&id_b),
        script.committed_by_me(&id_b),
    );
    // What the node signed for E stands whatever it did for B.
    assert!(script.committed_by_me(&id_e));
    if result == (false, false) {
        // The view is not ready, and stays on the block the node saw
        // prepared.
        assert_eq!(*script.node.chain.get_head_state().block_id(), id_e);
    }
    result
}

/// The counterexample of the issue: the leader names no block and the
/// highest term there is.
#[test]
fn a_leader_that_names_no_block_in_a_term_does_not_take_the_producer_off_its_committed_block() {
    let (prepared, committed) =
        signs_for_a_sibling_of_its_committed_block(0, |_, _| (Checksum256::default(), u32::MAX));
    assert!(
        !prepared && !committed,
        "the node committed E in term 2 and then, for E's sibling B in term 3: signed a prepare: {prepared}, signed a commit: {committed}"
    );
}

/// The other branch: the leader names an irreversible block the node holds
/// no state for, and a term.
#[test]
fn a_leader_that_names_a_pruned_block_in_a_term_does_not_take_the_producer_off_its_committed_block()
{
    let (prepared, committed) = signs_for_a_sibling_of_its_committed_block(1, |script, root| {
        // The root (block 2) is behind the irreversible block 3: the node
        // knows its id and has dropped its state.
        assert!(
            script.node.chain.get_state(root).is_none(),
            "the state of the root is still held"
        );
        assert_eq!(script.node.chain.get_block_id(2).unwrap(), *root);
        (*root, u32::MAX)
    });
    assert!(
        !prepared && !committed,
        "the node committed E in term 2 and then, for E's sibling B in term 3: signed a prepare: {prepared}, signed a commit: {committed}"
    );
}

/// Which terms go unproven: those at or below the term of the node's last
/// irreversible block, where the view then starts. Whatever is let through
/// is below the view changes of the producers that committed E.
#[test]
fn only_a_term_at_or_below_the_irreversible_blocks_goes_unproven() {
    // No block. (The irreversible block is the root, of term 0: every term
    // but 0 is refused.)
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(0, |_, _| (Checksum256::default(), 3)),
        (false, false)
    );
    // An irreversible block without state, and a term above the last
    // irreversible block's. (The root is of term 0; blocks 3 and 4 are of
    // term 2.)
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(1, |_, root| (*root, 3)),
        (false, false)
    );
    let block_3 = |script: &Script, _: &Checksum256| {
        let id = script.node.chain.get_block_id(3).unwrap();
        assert!(
            script.node.chain.get_state(&id).is_none(),
            "the state of block 3 is still held"
        );
        id
    };
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(2, |s, r| (block_3(s, r), 3)),
        (false, false)
    );
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(2, |s, r| (block_3(s, r), u32::MAX)),
        (false, false)
    );

    // What is let through is what an honest producer sends, and it is
    // below the honest producers' view changes, which name E: they are not
    // counted, and the view is not ready.
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(0, |_, _| (Checksum256::default(), 0)),
        (false, false)
    );
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(1, |_, root| (*root, 0)),
        (false, false)
    );
    // (The irreversible block's term, 2, is E's term too: E is above the
    // pair by its id, which begins with the block number.)
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(2, |s, r| (block_3(s, r), 2)),
        (false, false)
    );
    // A term that is not the named block's, below the limit: let through,
    // and as harmless.
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(2, |s, r| (block_3(s, r), 1)),
        (false, false)
    );
    // No block and the irreversible block's term.
    assert_eq!(
        signs_for_a_sibling_of_its_committed_block(2, |_, _| (Checksum256::default(), 2)),
        (false, false)
    );
}

/// What honest producers send is as good as before: a leader that has seen
/// nothing prepared names no block and term 0, and its view is ready.
#[test]
fn an_honest_leader_that_names_no_block_has_its_view() {
    let (mut script, root) = script();
    for producer in ["a", "c", "d"] {
        script.view_change(producer, 3, None);
    }
    assert_eq!(script.node.current_term, 3);
    let id = script.block(&block(&root, 3, 3, "d", 0));
    assert_eq!(*script.node.chain.get_head_state().block_id(), id);
    assert!(script.prepared_by_me(&id));
    script.prepare("a", &id);
    script.prepare("d", &id);
    assert!(script.committed_by_me(&id));
}

/// Blocks 3..=`last` of term 2 on the root, each irreversible, and one more
/// on top that only the node prepares: the node has dropped the state of
/// every block below `last`. The ids, from the root.
fn irreversible_chain(script: &mut Script, root: Checksum256, last: u32) -> Vec<Checksum256> {
    let mut ids = vec![root];
    for num in 3..=last {
        let id = script.block(&block(ids.last().unwrap(), num, 2, "c", 0));
        for producer in ["a", "c"] {
            script.prepare(producer, &id);
        }
        for producer in ["a", "c"] {
            script.commit(producer, &id);
        }
        assert_eq!(script.node.chain.commit_index(), num);
        ids.push(id);
    }
    let top = script.block(&block(ids.last().unwrap(), last + 1, 2, "c", 0));
    ids.push(top);
    for (i, id) in ids.iter().enumerate() {
        let num = 2 + i as u32;
        assert_eq!(
            script.node.chain.get_state(id).is_none(),
            num < last,
            "block {num}"
        );
        assert_eq!(script.node.chain.get_block_id(num).unwrap(), *id);
    }
    ids
}

/// And a leader whose best prepared block is behind the irreversible block
/// and that has dropped it too names it with term 0 (`make_view_change`: no
/// state, no prepares).
#[test]
fn an_honest_leader_that_names_a_pruned_block_has_its_view() {
    let (mut script, root) = script_with(true);
    let ids = irreversible_chain(&mut script, root, 3);

    // (The node's own view change names block 3, above the leader's: the
    // three others make the quorum.)
    script.view_change("a", 3, None);
    script.view_change("c", 3, None);
    assert_eq!(script.node.current_term, 3);
    script.bare_view_change("d", 3, root, 0);
    let id = script.block(&block(ids.last().unwrap(), 5, 3, "d", 0));
    assert_eq!(*script.node.chain.get_head_state().block_id(), id);
    assert!(script.prepared_by_me(&id));
}

/// A leader that still holds a block names it with the block's term and
/// its prepares. A node for which the block is behind its last
/// irreversible block has dropped the state and cannot check the prepares;
/// the term is the block's (the node reads it from the block it keeps),
/// and the view is ready.
#[test]
fn an_honest_leader_that_names_a_block_this_node_pruned_has_its_view() {
    let (mut script, root) = script_with(true);
    let ids = irreversible_chain(&mut script, root, 4);
    let id3 = ids[1];

    // a, c and d have seen block 3 prepared and no block above it. (The
    // node's own view change names block 4: the three others make the
    // quorum.)
    for producer in ["a", "c", "d"] {
        script.view_change(producer, 3, Some((&id3, 2, &["a", "b", "c"])));
    }
    assert_eq!(script.node.current_term, 3);
    let id = script.block(&block(ids.last().unwrap(), 6, 3, "d", 0));
    assert_eq!(*script.node.chain.get_head_state().block_id(), id);
    assert!(script.prepared_by_me(&id));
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
    // A block whose proof does not hold is taken without it
    // (gofractally/psibase#2504): the copy the node holds has no data.
    // (Until that rule the block was refused and its peer dropped.)
    let held = script
        .node
        .chain
        .get(&id2)
        .unwrap()
        .map(|stored| stored.block.auxConsensusData.is_some());
    assert_eq!(
        held,
        Some(script.node.chain.commit_index() == 3),
        "the data the node holds with the block"
    );
    (taken, script.node.chain.commit_index())
}

/// A relayed block can carry any `auxConsensusData`: it is not covered by
/// the block's signature. One producer's commit, repeated, is not a proof.
#[test]
fn a_proof_of_one_commit_repeated_is_refused() {
    assert_eq!(offer_proof(&["a", "a", "a"]), (true, 1));
    assert_eq!(offer_proof(&["a", "a", "a", "a"]), (true, 1));
    // two producers are not three
    assert_eq!(offer_proof(&["a", "a", "c"]), (true, 1));
    // a producer twice next to a threshold of others: never in a proof
    assert_eq!(offer_proof(&["a", "a", "c", "d"]), (true, 1));
    // out of order: no honest node sends this
    assert_eq!(offer_proof(&["c", "a", "d"]), (true, 1));
    assert_eq!(offer_proof(&["a", "c", "a", "d"]), (true, 1));
}

#[test]
fn a_proof_of_distinct_producers_is_accepted() {
    assert_eq!(offer_proof(&["a", "c", "d"]), (true, 3));
    assert_eq!(offer_proof(&["a", "b", "c", "d"]), (true, 3));
}

/// A block the node still has in memory goes to a peer in compressed parts
/// with the consensus data the block came with (or, for a block the node
/// produced, was given: the commits of the block it commits). The block
/// log's row has none, and the data stored under the block's own id is of
/// its own commits, which do not exist yet. Without it the next BFT block
/// that ends a joint consensus is refused by every peer ("Missing
/// irreversibility proof"): found with four Rust producers going from BFT
/// to CFT, 2026-12-09.
#[test]
fn a_block_in_memory_is_sent_with_the_consensus_data_it_has() {
    let (mut script, root) = script_with(true);
    let (b1, _) = siblings(&root);
    let id1 = script.block(&b1);
    let b2 = block_with_proof(&id1, 4, 3, &["a", "c", "d"]);
    let id2 = script.block(&b2);
    assert_eq!(script.node.chain.commit_index(), 3);
    assert_eq!(*script.node.chain.get_head_state().block_id(), id2);
    let (_row, _signature, aux) = script
        .node
        .chain
        .get_stored(&id2)
        .unwrap()
        .expect("block 4 is in the block log");
    assert!(aux.is_some());
    assert_eq!(aux, b2.auxConsensusData);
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
        eventsRoots: None,
        headDelta: None,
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
