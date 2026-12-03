//! What a producer keeps across a restart (`src/consensus_record.rs`), and
//! that it honours it: the node votes, prepares, commits or announces a
//! view, is dropped and created again on the same database directory (where
//! its record file is), and is then offered the choice that conflicts with
//! what it signed. The same cases as the C++
//! `libraries/net/test/test_consensus_record.cpp`.
//!
//! The node is producer `b`; the other producers are this test, as in
//! `bft_producer.rs`. The chain is not executed by services
//! (`ForkDb::new_for_test`), so nothing of it is in the database: after a
//! restart the test sends the blocks again. What survives the restart is
//! exactly the record file, which is the point.

mod common;

use common::open;
use psibase::{
    AccountNumber, BftConsensus, Block, BlockHeader, CftConsensus, Checksum256, Claim, Consensus,
    ConsensusData, Producer, SignedBlock,
};
use psinode::blocknet::ProducerState;
use psinode::consensus_record::{ConsensusRecord, ConsensusRecordStore, FILE_NAME};
use psinode::node::Node;
use psinode_native::fork_db::ForkDb;
use psinode_net::{
    BlockMessage, CommitMessage, Message, PrepareMessage, ProducerConfirm, RequestVoteRequest,
    SignedMessage, ViewChangeMessage,
};
use psinode_storage::OpenMode;
use std::path::PathBuf;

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

fn producers(names: &[&str]) -> Vec<Producer> {
    names
        .iter()
        .map(|name| Producer {
            name: account(name),
            auth: Claim::default(),
        })
        .collect()
}

/// Block 2: the consensus change, irreversible with itself (as the boot
/// block of a chain is).
fn genesis(data: ConsensusData) -> SignedBlock {
    let mut genesis = block(&Checksum256::default(), 2, 0, "a", 0);
    genesis.block.header.commitNum = 2;
    genesis.block.header.newConsensus = Some(Consensus {
        data,
        services: Vec::new(),
        wasmConfig: Default::default(),
    });
    genesis
}

fn bft_genesis() -> SignedBlock {
    genesis(ConsensusData::BftConsensus(BftConsensus {
        producers: producers(&["a", "b", "c", "d"]),
    }))
}

fn cft_genesis() -> SignedBlock {
    genesis(ConsensusData::CftConsensus(CftConsensus {
        producers: producers(&["a", "b", "c"]),
    }))
}

struct Script {
    dir: tempfile::TempDir,
    node: Option<Node>,
    genesis: SignedBlock,
    /// `--skip-consensus-record-wait` for the next start
    skip_wait: bool,
}

impl Script {
    /// The node as producer `name` on an empty database directory, with
    /// the chain's first block.
    fn new(genesis: SignedBlock) -> Script {
        Script::new_in(genesis, tempfile::tempdir().unwrap())
    }

    /// A node whose record file cannot be made: every update fails. (The
    /// file is made under a temporary name, which is taken by a directory.)
    fn new_unwritable(genesis: SignedBlock) -> Script {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("consensus-record.tmp")).unwrap();
        Script::new_in(genesis, dir)
    }

    fn new_in(genesis: SignedBlock, dir: tempfile::TempDir) -> Script {
        common::record_log();
        let mut script = Script {
            dir,
            node: None,
            genesis,
            skip_wait: false,
        };
        script.start(OpenMode::CreateNew, "b");
        script
    }

    fn start(&mut self, mode: OpenMode, name: &str) {
        let (system_context, _shared) = open(self.dir.path(), mode);
        let chain = ForkDb::new_for_test(
            system_context,
            Box::new(|prev, _block| Ok(prev.revision.clone().expect("the block before was executed"))),
        )
        .unwrap();
        let mut node = Node::new(chain).unwrap();
        node.cft.record.skip_wait = self.skip_wait;
        node.set_producer_id(account(name)).unwrap();
        node.connect(PEER).unwrap();
        self.node = Some(node);
        let genesis = self.genesis.clone();
        self.block(&genesis);
    }

    /// Drops the node as a kill does: everything it had in memory is gone,
    /// and what it had queued to send is never sent. The database directory
    /// with the record file remains. Then starts it again, under the same
    /// name or another.
    fn restart_as(&mut self, name: &str) {
        self.node = None;
        self.start(OpenMode::ReadWrite, name);
    }

    fn restart(&mut self) {
        self.restart_as("b");
    }

    fn record_file(&self) -> PathBuf {
        self.dir.path().join(FILE_NAME)
    }

    fn node(&mut self) -> &mut Node {
        self.node.as_mut().unwrap()
    }

    fn recv(&mut self, message: Message) {
        let node = self.node();
        node.recv(PEER, message).unwrap();
        // A peer that was disconnected for an error would hide a mistake of
        // the script.
        assert_eq!(node.stats.peers_disconnected_for_error, 0, "{:?}", node.stats.last_peer_error);
        node.actions.clear();
    }

    fn block(&mut self, block: &SignedBlock) -> Checksum256 {
        self.recv(Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(block)),
        }));
        id_of(block)
    }

    fn view_change(&mut self, producer: &str, term: u32) {
        let msg = ViewChangeMessage {
            term,
            producer: account(producer),
            signer: Claim::default(),
            best_prepared: Checksum256::default(),
            best_prepared_term: 0,
            prepares: Vec::new(),
            nextPrepares: None,
        };
        self.recv(Message::ViewChange(SignedMessage::new(&msg, Vec::new())));
    }

    /// a, c and d say they are in `term`; more than a third: the node
    /// follows, and with its own view change the view is ready.
    fn enter_view(&mut self, term: u32) {
        for producer in ["a", "c", "d"] {
            self.view_change(producer, term);
        }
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

    fn request_vote(&mut self, candidate: &str, term: u32) {
        let msg = RequestVoteRequest {
            term,
            candidate_id: account(candidate),
            last_log_index: 2,
            last_log_term: 0,
            signer: Claim::default(),
        };
        self.recv(Message::RequestVoteRequest(SignedMessage::new(&msg, Vec::new())));
    }

    /// Whether the node itself has prepared / committed the block.
    fn prepared_by_me(&self, id: &Checksum256) -> bool {
        let node = self.node.as_ref().unwrap();
        node.bft.confirmations.get(id).is_some_and(|info| {
            info.prepares
                .iter()
                .any(|m| m.unpack().is_ok_and(|p| p.producer == node.self_))
        })
    }
    fn committed_by_me(&self, id: &Checksum256) -> bool {
        let node = self.node.as_ref().unwrap();
        node.bft.confirmations.get(id).is_some_and(|info| {
            info.commits
                .iter()
                .any(|m| m.unpack().is_ok_and(|p| p.producer == node.self_))
        })
    }

    /// The view change the node itself holds as its own.
    fn my_view_change(&self) -> ViewChangeMessage {
        let node = self.node.as_ref().unwrap();
        let idx = node.active_producers[0]
            .as_ref()
            .unwrap()
            .get_index(node.self_)
            .unwrap();
        node.bft.producer_views[0][idx].best_message.clone().unwrap().1
    }

    fn writes(&self) -> u64 {
        self.node
            .as_ref()
            .unwrap()
            .cft
            .record
            .store
            .as_ref()
            .map_or(0, |store| store.writes())
    }
}

/// Two blocks of the leader of term 2 (`c`) at height 3, the second
/// greater by id (the fork choice prefers it).
fn siblings(root: &Checksum256) -> (SignedBlock, SignedBlock) {
    let first = block(root, 3, 2, "c", 0);
    let second = (1..)
        .map(|salt| block(root, 3, 2, "c", salt))
        .find(|b| id_of(b) > id_of(&first))
        .unwrap();
    (first, second)
}

// ---- CFT ----

#[test]
fn cft_a_vote_is_kept_across_a_restart() {
    let mut script = Script::new(cft_genesis());
    assert_eq!(script.node().state, ProducerState::Follower);
    script.request_vote("a", 5);
    assert_eq!(script.node().current_term, 5);
    assert_eq!(script.node().cft.voted_for, account("a"));

    script.restart();
    assert_eq!(script.node().current_term, 5);
    assert_eq!(script.node().cft.voted_for, account("a"));
    // The other candidate of the same term does not get a second vote
    script.request_vote("c", 5);
    assert_eq!(script.node().current_term, 5);
    assert_eq!(script.node().cft.voted_for, account("a"));

    // A later term is a new vote, and is kept like the first
    script.request_vote("c", 6);
    assert_eq!(script.node().current_term, 6);
    assert_eq!(script.node().cft.voted_for, account("c"));
    script.restart();
    assert_eq!(script.node().current_term, 6);
    assert_eq!(script.node().cft.voted_for, account("c"));
    script.request_vote("a", 6);
    assert_eq!(script.node().cft.voted_for, account("c"));

    // One "Signed vote ... granted=true" for each term, in all three lives
    let granted: Vec<String> = common::logged()
        .into_iter()
        .filter_map(|(_, _, text)| text.strip_prefix("Signed vote: ").map(str::to_string))
        .filter(|text| text.ends_with("granted=true"))
        .collect();
    assert_eq!(
        granted,
        [
            "term=5 candidate=a granted=true",
            "term=6 candidate=c granted=true"
        ]
    );
}

#[test]
fn cft_a_candidates_vote_for_itself_is_kept_across_a_restart() {
    let mut script = Script::new(cft_genesis());
    // Nobody answers, so the node asks for votes when its timer expires
    script.node().request_vote().unwrap();
    let term = script.node().current_term;
    assert_eq!(term, 1);
    assert_eq!(script.node().state, ProducerState::Candidate);
    assert_eq!(script.node().cft.voted_for, account("b"));

    script.restart();
    assert_eq!(script.node().current_term, term);
    assert_eq!(script.node().cft.voted_for, account("b"));
    // It has voted for itself in this term: not for a as well
    script.request_vote("a", term);
    assert_eq!(script.node().cft.voted_for, account("b"));
}

/// The record is that of a producer name. A node that runs under another
/// name does not take it over, and finds it again under the first name.
#[test]
fn cft_the_record_belongs_to_the_producer_name() {
    let mut script = Script::new(cft_genesis());
    script.request_vote("a", 5);
    assert_eq!(script.node().cft.voted_for, account("a"));

    // Under another name it has made no promise, and no record: on a chain
    // that exists it signs nothing at first
    script.restart_as("c");
    assert_eq!(script.node().current_term, 0);
    assert_eq!(script.node().cft.voted_for, AccountNumber::default());
    assert!(script.node().cft.record.abstain_until.is_some());
    script.request_vote("b", 5);
    assert!(ConsensusRecordStore::open(&script.record_file()).unwrap().find(account("c")).is_none());
    // Later it does, and what it then votes as "c" is the record of "c"
    script.node().cft.record.abstain_until = Some(std::time::Instant::now());
    script.request_vote("b", 6);
    assert_eq!(script.node().current_term, 6);
    assert_eq!(script.node().cft.voted_for, account("b"));

    // and the record of "b" is as "b" left it
    script.restart();
    assert_eq!(script.node().current_term, 5);
    assert_eq!(script.node().cft.voted_for, account("a"));

    let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
    assert_eq!(store.records().len(), 2);
    assert_eq!(store.find(account("c")).unwrap().voted_for, account("b"));
}

/// A node that is given another name while it runs (the producer name is
/// part of the configuration that can be changed over HTTP).
#[test]
fn cft_a_name_given_at_run_time_finds_its_record() {
    let mut script = Script::new(cft_genesis());
    script.request_vote("a", 5);
    script.restart_as("c");
    script.node().cft.record.abstain_until = Some(std::time::Instant::now());
    script.request_vote("b", 6);
    assert_eq!(script.node().cft.voted_for, account("b"));
    script.restart_as("c");
    assert_eq!(script.node().current_term, 6);

    // Renamed to b while in term 6: b's record is of term 5, an earlier
    // term, so nothing of it applies now, and the record is not lost
    script.node().set_producer_id(account("b")).unwrap();
    assert_eq!(script.node().current_term, 6);
    let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
    assert_eq!(store.find(account("b")).unwrap().term, 5);
    assert_eq!(store.find(account("b")).unwrap().voted_for, account("a"));
}

/// A producer that cannot record its vote does not vote.
#[test]
fn cft_no_vote_without_a_record_of_it() {
    let mut script = Script::new_unwritable(cft_genesis());
    script.request_vote("a", 5);
    assert!(common::logged().iter().all(|(_, _, text)| !text.starts_with("Signed vote")));
    // Nor does it ask for votes, or become leader on its own vote
    script.node().request_vote().unwrap();
    assert_ne!(script.node().state, ProducerState::Leader);
    assert_eq!(script.writes(), 0);
    assert!(!script.record_file().exists());
}

// ---- BFT ----

#[test]
fn bft_a_prepared_block_is_kept_across_a_restart() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));

    script.restart();
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.node().bft.best_confirm.2, id1);
    script.enter_view(2);
    // The leader's other block at the same height in the same view (the
    // block the node prepared is not in its database: the test chain is
    // not stored)
    let id2 = script.block(&b2);
    assert_eq!(*script.node().chain.get_head_state().block_id(), id2);
    assert!(!script.prepared_by_me(&id2));
    // Not even when the three others have prepared it
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.prepared_by_me(&id2));
    assert!(!script.committed_by_me(&id2));

    // With the block it prepared in its chain again it prepares that one,
    // as before, and still not the other
    script.restart();
    script.enter_view(2);
    let again = script.block(&b1);
    assert!(script.prepared_by_me(&again));
    script.block(&b2);
    assert!(!script.prepared_by_me(&id2));
}

#[test]
fn bft_a_committed_block_is_kept_across_a_restart() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));

    script.restart();
    assert_eq!(script.node().bft.best_confirm.2, id1);
    assert_eq!(script.node().bft.best_prepared.2, id1);
    // A producer that committed a block has seen it prepared by a quorum.
    // Its view changes say so. Without the block (it is not in the
    // database of this test) the view change names it with its view
    let view_change = script.my_view_change();
    assert_eq!(view_change.term, 2);
    assert_eq!(view_change.best_prepared, id1);
    assert_eq!(view_change.best_prepared_term, 2);
    // and with the block, with the prepares it recorded
    script.enter_view(2);
    script.block(&b1);
    script.node().sync_current_term().unwrap();
    let last = common::logged()
        .into_iter()
        .filter_map(|(_, _, text)| text.strip_prefix("Signed view change: ").map(str::to_string))
        .next_back()
        .unwrap();
    assert_eq!(
        last,
        format!("term=2 prepared={} in term 2 with 3 prepares", psio::hex::to_hex(id1))
    );
    let who: Vec<AccountNumber> = script
        .node()
        .cft
        .record
        .proof_prepares
        .iter()
        .map(|c| c.producer)
        .collect();
    assert_eq!(who, [account("a"), account("b"), account("c")]);

    // And it commits no block that conflicts with it in the same view
    let id2 = script.block(&b2);
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.prepared_by_me(&id2));
    assert!(!script.committed_by_me(&id2));
}

#[test]
fn bft_an_announced_view_is_kept_across_a_restart() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(7);
    assert_eq!(script.node().current_term, 7);
    {
        let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
        assert_eq!(store.find(account("b")).unwrap().term, 7);
    }

    script.restart();
    assert_eq!(script.node().current_term, 7);
    // A block of a view that it left, with view changes for that view
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert_eq!(script.node().current_term, 7);
    assert!(!script.prepared_by_me(&id1));
}

/// The database can be behind the record: a loss of power with a database
/// that does not sync, a restored backup. A leader that has a record of a
/// block of its view which it does not have does not lead the view again.
#[test]
fn bft_a_leader_whose_database_lost_its_block_does_not_lead_the_view_again() {
    // `b` is the leader of view 1 (1 % 4). The record says that it
    // confirmed a block of view 1 at height 3.
    let record = |best_confirm| ConsensusRecord {
        producer: account("b"),
        term: 1,
        best_confirm,
        ..Default::default()
    };
    for (lost, expect) in [(true, ProducerState::Follower), (false, ProducerState::Leader)] {
        let mut script = Script::new(bft_genesis());
        let root = id_of(&script.genesis.clone());
        {
            let mut store = ConsensusRecordStore::open(&script.record_file()).unwrap();
            let confirmed = if lost { (1, 3, [7u8; 32]) } else { (0, 2, root) };
            store.store(&record(confirmed)).unwrap();
        }
        script.restart();
        assert_eq!(script.node().current_term, 1);
        // (Leading needs services to start a block, which this test chain
        // does not have; what is tested is the decision.)
        for producer in ["a", "c", "d"] {
            let msg = ViewChangeMessage {
                term: 1,
                producer: account(producer),
                signer: Claim::default(),
                best_prepared: Checksum256::default(),
                best_prepared_term: 0,
                prepares: Vec::new(),
                nextPrepares: None,
            };
            let _ = script
                .node()
                .recv(PEER, Message::ViewChange(SignedMessage::new(&msg, Vec::new())));
        }
        assert_eq!(script.node().state, expect, "lost={lost}");
    }
}

/// A producer that cannot record what it signs does not sign.
#[test]
fn bft_no_prepare_without_a_record_of_it() {
    let mut script = Script::new_unwritable(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert_eq!(*script.node().chain.get_head_state().block_id(), id1);
    assert!(!script.prepared_by_me(&id1));
    // no view change either
    let signed = common::logged()
        .into_iter()
        .filter(|(_, _, text)| text.starts_with("Signed "))
        .count();
    assert_eq!(signed, 0);
    assert_eq!(script.writes(), 0);
    assert!(!script.record_file().exists());
}

/// Writes happen when a promise is made, not otherwise.
#[test]
fn bft_the_record_is_written_once_for_each_decision() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    let writes = script.writes();
    script.enter_view(2);
    // two view changes: when `a` (the leader of view 0) is seen in view 2,
    // the node skips to view 1, and with `c` it follows to view 2
    assert_eq!(script.writes(), writes + 2);
    let id1 = script.block(&b1);
    // the prepare
    assert_eq!(script.writes(), writes + 3);
    script.prepare("a", &id1);
    assert_eq!(script.writes(), writes + 3);
    script.prepare("c", &id1);
    // the commit (the block is prepared by a quorum)
    assert_eq!(script.writes(), writes + 4);
    script.prepare("d", &id1);
    for producer in ["a", "c", "d"] {
        script.commit(producer, &id1);
    }
    // what the others sign changes nothing that this producer promised
    assert_eq!(script.writes(), writes + 4);
    let b2 = block(&id1, 4, 2, "c", 0);
    script.block(&b2);
    assert_eq!(script.writes(), writes + 5);

    // The record is what the C++ node would have written
    let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
    let record = store.find(account("b")).unwrap();
    assert_eq!(record.term, 2);
    assert_eq!(record.best_confirm, (2, 4, id_of(&b2)));
    assert_eq!(record.best_prepared, (2, 3, id1));
    // (every prepare it held when it last wrote: d's came after the commit)
    let who: Vec<AccountNumber> = record.prepares.iter().map(|c: &ProducerConfirm| c.producer).collect();
    assert_eq!(who, [account("a"), account("b"), account("c"), account("d")]);
    assert_eq!(record.next_prepares, None);
}

/// A record that is missing on a chain that exists: the producer cannot
/// know what it signed. It signs nothing at first.
#[test]
fn a_producer_without_a_record_on_an_existing_chain_signs_nothing_at_first() {
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let chain = ForkDb::new_for_test(
        system_context,
        Box::new(|prev, _block| Ok(prev.revision.clone().expect("the block before was executed"))),
    )
    .unwrap();
    // The node has the chain before it has its producer name (the test
    // chain is not stored, so this is how it comes to have one at the
    // moment the record is looked for)
    let mut node = Node::new(chain).unwrap();
    node.connect(PEER).unwrap();
    let mut script = Script {
        dir,
        node: Some(node),
        genesis: bft_genesis(),
        skip_wait: false,
    };
    let genesis = script.genesis.clone();
    let root = script.block(&genesis);
    script.node().set_producer_id(account("b")).unwrap();
    assert!(script.node().cft.record.abstain_until.is_some());
    // (the file is there, for this chain, without a record of "b")
    let no_record = |script: &Script| {
        let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
        assert_eq!(*store.chain_id(), root);
        store.find(account("b")).is_none()
    };
    assert!(no_record(&script));

    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert_eq!(*script.node().chain.get_head_state().block_id(), id1);
    assert!(!script.prepared_by_me(&id1));
    assert_eq!(common::logged().iter().filter(|(_, _, text)| text.starts_with("Signed ")).count(), 0);
    assert!(no_record(&script));

    // After the wait it takes part again
    script.node().cft.record.abstain_until = Some(std::time::Instant::now());
    let b2 = block(&id1, 4, 2, "c", 0);
    let id2 = script.block(&b2);
    assert!(script.prepared_by_me(&id2));
    assert!(!no_record(&script));
}

/// The record is that of one chain. A node directory that is used for
/// another chain does not take it over: the file is renamed, with a
/// warning, and the producer starts on the new chain as one without a
/// record.
#[test]
fn the_record_of_another_chain_is_set_aside() {
    let mut script = Script::new(bft_genesis());
    let first = id_of(&script.genesis.clone());
    script.enter_view(7);
    assert_eq!(script.node().current_term, 7);
    {
        let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
        assert_eq!(*store.chain_id(), first);
        assert_eq!(store.find(account("b")).unwrap().term, 7);
    }

    // The same directory, another chain (the chain of the test is not
    // stored, so the database is empty at every start)
    script.genesis = cft_genesis();
    let second = id_of(&script.genesis.clone());
    assert_ne!(first, second);
    script.restart();
    // Nothing of the other chain's record applies
    assert!(script.node().current_term < 7);
    // It was renamed, not removed, and the log says so
    let aside = script
        .dir
        .path()
        .join(format!("consensus-record.chain-{}", psio::hex::to_hex(&first[..8]).to_uppercase()));
    let old = ConsensusRecordStore::open(&aside).unwrap();
    assert_eq!(*old.chain_id(), first);
    assert_eq!(old.find(account("b")).unwrap().term, 7);
    let warned = common::logged().into_iter().any(|(level, _, text)| {
        level == log::Level::Warn
            && text.starts_with("The consensus record is of another chain (")
            && text.ends_with(&format!("It is not used, and was renamed to {}", aside.display()))
    });
    assert!(warned);
    // On this chain the producer has no record: it signs nothing at first,
    // and then keeps a record of this chain
    assert!(script.node().cft.record.abstain_until.is_some());
    script.request_vote("a", 9);
    script.node().cft.record.abstain_until = Some(std::time::Instant::now());
    script.request_vote("a", 10);
    let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
    assert_eq!(*store.chain_id(), second);
    assert_eq!(store.find(account("b")).unwrap().term, 10);
    assert_eq!(store.find(account("b")).unwrap().voted_for, account("a"));

    // The same chain again (a database that was removed to sync again):
    // the record holds
    script.restart();
    assert_eq!(script.node().current_term, 10);
    assert_eq!(script.node().cft.voted_for, account("a"));
}

/// A producer that starts on an empty database has a record from before it
/// had a chain; it becomes the record of the chain it gets. Until a node
/// that has a record of some chain has its chain, it signs nothing.
#[test]
fn a_record_is_matched_to_the_chain_when_there_is_one() {
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let start = |mode| {
        let (system_context, _shared) = open(dir.path(), mode);
        let chain = ForkDb::new_for_test(
            system_context,
            Box::new(|prev, _block| Ok(prev.revision.clone().expect("the block before was executed"))),
        )
        .unwrap();
        let mut node = Node::new(chain).unwrap();
        node.set_producer_id(account("b")).unwrap();
        node.connect(PEER).unwrap();
        node
    };
    let file = dir.path().join(FILE_NAME);
    let genesis = cft_genesis();
    let send_genesis = |node: &mut Node| {
        node.recv(
            PEER,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(&genesis)),
            }),
        )
        .unwrap();
    };
    {
        let mut node = start(OpenMode::CreateNew);
        // Written at once, for no chain
        let store = ConsensusRecordStore::open(&file).unwrap();
        assert_eq!(*store.chain_id(), [0u8; 32]);
        assert!(store.find(account("b")).is_some());
        send_genesis(&mut node);
        assert_eq!(*ConsensusRecordStore::open(&file).unwrap().chain_id(), id_of(&genesis));
        assert!(node.cft.record.applied);
        assert!(node.cft.record.abstain_until.is_none());
    }
    // Started again without a chain: the record is of a chain, and it is
    // not known yet whether this node gets that one
    let mut node = start(OpenMode::ReadWrite);
    assert!(!node.cft.record.applied);
    let writes = node.cft.record.store.as_ref().unwrap().writes();
    node.request_vote().unwrap();
    assert_eq!(node.cft.record.store.as_ref().unwrap().writes(), writes);
    assert!(common::logged().iter().all(|(_, _, text)| !text.starts_with("Signed ")));
    send_genesis(&mut node);
    assert!(node.cft.record.applied);
}

/// A name that is not a producer of the chain has nothing to wait out: a
/// node that synced or loaded a snapshot and is made a producer afterwards
/// takes part at once.
#[test]
fn a_name_that_is_not_a_producer_gets_its_record_at_once() {
    let mut script = Script::new(cft_genesis());
    script.restart_as("x");
    assert!(script.node().cft.record.abstain_until.is_none());
    assert!(script.node().cft.record.saved.is_some());
    let store = ConsensusRecordStore::open(&script.record_file()).unwrap();
    assert!(store.find(account("x")).is_some());
    // while a name that is one waits
    script.restart_as("c");
    assert!(script.node().cft.record.abstain_until.is_some());
}

/// A node that has the chain before it has its producer name `b`, which is
/// a producer of the chain and has no record: what `prepare` does with the
/// node's record state before the name is given (the test chain is not
/// stored, so this is how a producer comes to look for its record on a
/// chain that exists).
fn producer_without_a_record(prepare: impl FnOnce(&mut Node)) -> (Script, Checksum256) {
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
    let chain = ForkDb::new_for_test(
        system_context,
        Box::new(|prev, _block| Ok(prev.revision.clone().expect("the block before was executed"))),
    )
    .unwrap();
    let mut node = Node::new(chain).unwrap();
    node.connect(PEER).unwrap();
    let mut script = Script {
        dir,
        node: Some(node),
        genesis: bft_genesis(),
        skip_wait: false,
    };
    let genesis = script.genesis.clone();
    let root = script.block(&genesis);
    prepare(script.node());
    script.node().set_producer_id(account("b")).unwrap();
    (script, root)
}

fn warnings() -> Vec<String> {
    common::logged()
        .into_iter()
        .filter(|(level, _, _)| *level == log::Level::Warn)
        .map(|(_, _, text)| text)
        .collect()
}

/// How long a producer without a record waits: a time drawn for each start,
/// between five and ten minutes; the warning says how long, until when, and
/// how to end it.
#[test]
fn the_wait_of_a_producer_without_a_record() {
    // As the node draws it: in the range, and not the same at every start
    let mut waits = Vec::new();
    for _ in 0..6 {
        let before = std::time::Instant::now();
        let (mut script, _) = producer_without_a_record(|_| {});
        let wait = script.node().cft.record.abstain_until.unwrap() - before;
        assert!(wait >= std::time::Duration::from_secs(300), "{wait:?}");
        assert!(wait <= std::time::Duration::from_secs(601), "{wait:?}");
        waits.push(wait.as_secs());
    }
    assert!(waits.iter().any(|w| *w != waits[0]), "{waits:?}");

    // With the draw and the bounds chosen
    let before = std::time::Instant::now();
    let (mut script, root) = producer_without_a_record(|node| {
        node.cft.record.wait_min = std::time::Duration::from_millis(400);
        node.cft.record.wait_max = std::time::Duration::from_millis(800);
        node.cft.record.draw_wait = |min, max| {
            assert_eq!((min.as_millis(), max.as_millis()), (400, 800));
            min + (max - min) / 4
        };
    });
    let until = script.node().cft.record.abstain_until.unwrap();
    assert!(until >= before + std::time::Duration::from_millis(500));
    assert!(until <= std::time::Instant::now() + std::time::Duration::from_millis(500));
    let warned = warnings();
    let text = warned
        .iter()
        .find(|text| text.starts_with("No consensus record for b on an existing chain: "))
        .unwrap();
    assert!(text.contains("It signs nothing for 0 s, until 20"), "{text}");
    assert!(
        text.ends_with("Z, and then starts a record. If this producer has signed nothing that is still undecided, restart the node with --skip-consensus-record-wait to end the wait now"),
        "{text}"
    );

    // Nothing is signed before the wait is over
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(!script.prepared_by_me(&id1));
    assert_eq!(common::logged().iter().filter(|(_, _, text)| text.starts_with("Signed ")).count(), 0);
    assert_eq!(script.writes(), 1, "the file was given its chain, and nothing else");
    // and then a record is started and the producer signs
    std::thread::sleep(until.saturating_duration_since(std::time::Instant::now()) + std::time::Duration::from_millis(20));
    let b2 = block(&id1, 4, 2, "c", 0);
    let id2 = script.block(&b2);
    assert!(script.prepared_by_me(&id2));
    assert!(script.node().cft.record.abstain_until.is_none());
    assert!(common::logged()
        .iter()
        .any(|(level, _, text)| *level == log::Level::Info && text == "The wait is over: starting a consensus record for b"));
}

/// The operator's word that the producer has signed nothing that is still
/// undecided ends the wait; with a record there is nothing to skip.
#[test]
fn the_wait_of_a_producer_without_a_record_can_be_skipped() {
    let (mut script, root) = producer_without_a_record(|node| node.cft.record.skip_wait = true);
    assert!(script.node().cft.record.abstain_until.is_none());
    assert!(script.node().cft.record.saved.is_some());
    assert!(warnings().contains(
        &"No consensus record for b on an existing chain. --skip-consensus-record-wait was given: it signs without waiting, on its operator's word that it has signed nothing that is still undecided"
            .to_string()
    ));
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));

    // With a record: the option does nothing, and the log says so
    script.skip_wait = true;
    script.restart();
    assert!(script.node().cft.record.skip_wait);
    assert!(warnings().contains(
        &"--skip-consensus-record-wait was given, but b has a consensus record: there is no wait to skip, and the record holds"
            .to_string()
    ));
    assert_eq!(script.node().bft.best_confirm.2, id1);
    script.enter_view(2);
    let id2 = script.block(&b2);
    assert!(!script.prepared_by_me(&id2));
}
