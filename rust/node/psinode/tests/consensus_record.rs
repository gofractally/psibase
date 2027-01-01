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
//!
//! So every start of the node here is a start on an empty database that
//! learns its chain from a peer, and a producer name without a record then
//! waits (`RecordState`). The first start of a script is given the
//! operator's override, as an operator who knew what the test knows would
//! give it: the directory and the chain are new, `b` has never signed
//! anything. The tests of the wait itself start without it and choose the
//! length of the wait and the clock.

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
    BlockConfirm, BlockMessage, CommitMessage, Message, PrepareMessage, ProducerConfirm,
    RequestVoteRequest, RequestVoteResponse, SignedMessage, ViewChangeMessage,
};
use psinode_storage::OpenMode;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

thread_local! {
    /// How far the clock of this test's node is ahead (each test runs on
    /// its own thread).
    static AHEAD: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// The wait that the node of this test draws, if the test chooses it.
    static WAIT: Cell<Option<Duration>> = const { Cell::new(None) };
    /// How long the first signature of a producer without a record waits
    /// for what its peers hold (`RecordState::recall_answer_time`; ten
    /// seconds in a node). None unless the test is about it: the tests of
    /// the wait count its seconds.
    static ANSWER: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// and how much longer it waits for a block that its own view change
    /// named (`RecordState::recall_sync_time`; five minutes in a node).
    static SYNC: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// What the node of this test wrote to standard error about its wait
    /// (`RecordState::notice`): kept here instead.
    static NOTICES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn notices() -> Vec<String> {
    NOTICES.with(|n| n.borrow().clone())
}

/// The steady clock of the node: one that a test can move.
fn test_now() -> Instant {
    static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *BASE.get_or_init(Instant::now) + AHEAD.with(Cell::get)
}

/// Time passes on the node's clock.
fn pass(d: Duration) {
    AHEAD.with(|ahead| ahead.set(ahead.get() + d));
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn peek(file: &Path) -> ConsensusRecordStore {
    ConsensusRecordStore::peek(file).unwrap()
}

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

fn producers(names: &[&str]) -> Vec<Producer> {
    names
        .iter()
        .map(|name| Producer {
            name: account(name),
            auth: Claim::default(),
            finality: None,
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
        aggregateFinality: None,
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

/// What `main` does with its options before the node is named, and the
/// test's clock and draw.
fn configure(node: &mut Node, skip_wait: bool) {
    node.cft.record.skip_wait = skip_wait;
    node.cft.record.now = test_now;
    node.cft.record.recall_answer_time = ANSWER.with(Cell::get);
    node.cft.record.recall_sync_time = SYNC.with(Cell::get);
    node.cft.record.notice = |text| NOTICES.with(|n| n.borrow_mut().push(text.to_string()));
    if WAIT.with(Cell::get).is_some() {
        node.cft.record.draw_wait = |_, _| WAIT.with(Cell::get).unwrap();
    }
}

fn new_chain(dir: &Path, mode: OpenMode) -> ForkDb {
    let (system_context, _shared) = open(dir, mode);
    ForkDb::new_for_test(
        system_context,
        Box::new(|prev, _block| {
            Ok(prev
                .revision
                .clone()
                .expect("the block before was executed"))
        }),
    )
    .unwrap()
}

impl Script {
    /// The node as producer `name` on an empty database directory, with
    /// the chain's first block.
    fn new(genesis: SignedBlock) -> Script {
        Script::new_in(genesis, tempfile::tempdir().unwrap(), true)
    }

    /// The same without the operator's word: `b` has no record on a chain
    /// it learns from a peer, and waits `wait`.
    fn new_waiting(genesis: SignedBlock, wait: Duration) -> Script {
        WAIT.with(|w| w.set(Some(wait)));
        Script::new_in(genesis, tempfile::tempdir().unwrap(), false)
    }

    /// A node whose record file cannot be made: every update fails. (The
    /// file is made under a temporary name, which is taken by a directory.)
    fn new_unwritable(genesis: SignedBlock) -> Script {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("consensus-record.tmp")).unwrap();
        Script::new_in(genesis, dir, true)
    }

    fn new_in(genesis: SignedBlock, dir: tempfile::TempDir, skip_wait: bool) -> Script {
        common::record_log();
        let mut script = Script {
            dir,
            node: None,
            genesis,
            skip_wait,
        };
        script.start(OpenMode::CreateNew, "b");
        // (the operator's word is about one start)
        script.skip_wait = false;
        script
    }

    /// The node is started as producer `name` (`Node::new_as`: the name it
    /// is started with, not one it is given while it runs).
    fn start(&mut self, mode: OpenMode, name: &str) {
        let chain = new_chain(self.dir.path(), mode);
        let skip_wait = self.skip_wait;
        let mut node =
            Node::new_as(chain, account(name), |node| configure(node, skip_wait)).unwrap();
        node.connect_peer(PEER, true).unwrap();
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

    fn waiting(&self) -> bool {
        self.node
            .as_ref()
            .unwrap()
            .cft
            .record
            .abstain_until
            .is_some()
    }

    /// The node's timers that are due run (the wait of a producer without
    /// a record is one of them).
    fn deadline(&mut self) {
        let node = self.node();
        node.on_deadline().unwrap();
        node.actions.clear();
    }

    /// Ends the wait of the node now.
    fn end_wait(&mut self) {
        self.node().cft.record.abstain_until = Some(test_now());
        self.deadline();
        assert!(!self.waiting());
    }

    fn signed(&self) -> usize {
        common::logged()
            .iter()
            .filter(|(_, _, text)| text.starts_with("Signed "))
            .count()
    }

    fn vote_response(&mut self, voter: &str, term: u32) {
        let msg = RequestVoteResponse {
            term,
            candidate_id: self.node.as_ref().unwrap().self_,
            voter_id: account(voter),
            vote_granted: true,
            signer: Claim::default(),
        };
        self.recv(Message::RequestVoteResponse(SignedMessage::new(
            &msg,
            Vec::new(),
        )));
    }

    fn recv(&mut self, message: Message) {
        let node = self.node();
        node.recv(PEER, message).unwrap();
        // A peer that was disconnected for an error would hide a mistake of
        // the script.
        assert_eq!(
            node.stats.peers_disconnected_for_error, 0,
            "{:?}",
            node.stats.last_peer_error
        );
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
        self.recv(Message::RequestVoteRequest(SignedMessage::new(
            &msg,
            Vec::new(),
        )));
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
        node.bft.producer_views[0][idx]
            .best_message
            .clone()
            .unwrap()
            .1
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
            format!("term=5 candidate={} granted=true", account("a")),
            format!("term=6 candidate={} granted=true", account("c")),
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
    assert!(script.waiting());
    script.request_vote("b", 5);
    assert!(peek(&script.record_file()).find(account("c")).is_none());
    // Later it does, and what it then votes as "c" is the record of "c"
    script.end_wait();
    script.request_vote("b", 6);
    assert_eq!(script.node().current_term, 6);
    assert_eq!(script.node().cft.voted_for, account("b"));

    // and the record of "b" is as "b" left it
    script.restart();
    assert_eq!(script.node().current_term, 5);
    assert_eq!(script.node().cft.voted_for, account("a"));

    let store = peek(&script.record_file());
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
    script.end_wait();
    script.request_vote("b", 6);
    assert_eq!(script.node().cft.voted_for, account("b"));
    script.restart_as("c");
    assert_eq!(script.node().current_term, 6);

    // Renamed to b while in term 6: b's record is of term 5, an earlier
    // term, so nothing of it applies now, and the record is not lost. A
    // name that brings its record does not wait
    script.node().set_producer_id(account("b")).unwrap();
    assert!(!script.waiting());
    assert_eq!(script.node().current_term, 6);
    let store = peek(&script.record_file());
    assert_eq!(store.find(account("b")).unwrap().term, 5);
    assert_eq!(store.find(account("b")).unwrap().voted_for, account("a"));
}

/// A producer that cannot record its vote does not vote.
#[test]
fn cft_no_vote_without_a_record_of_it() {
    let mut script = Script::new_unwritable(cft_genesis());
    script.request_vote("a", 5);
    assert!(common::logged()
        .iter()
        .all(|(_, _, text)| !text.starts_with("Signed vote")));
    // Nor does it ask for votes, or become leader on its own vote
    script.node().request_vote().unwrap();
    assert_ne!(script.node().state, ProducerState::Leader);
    assert_eq!(script.writes(), 0);
    assert!(!script.record_file().exists());
    // Leading is signing: it is no candidate, in no new term, and the
    // answers to a request it made in an earlier life do not make it
    // leader (the votes of `a` and `c` with its own would be all three)
    assert_eq!(script.node().state, ProducerState::Follower);
    assert_eq!(script.node().current_term, 5);
    assert!(script.node().cft.votes_for_me[0].is_empty());
    for term in [5, 6] {
        script.vote_response("a", term);
        script.vote_response("c", term);
    }
    assert_ne!(script.node().state, ProducerState::Leader);
    assert_eq!(script.signed(), 0);
}

/// A producer that may not sign is no candidate: it does not move to a new
/// term, does not vote for itself, and an answer to a request it made before
/// it was restarted does not make it leader.
#[test]
fn cft_a_producer_that_waits_for_its_record_is_not_elected() {
    let mut script = Script::new_waiting(cft_genesis(), secs(60));
    assert!(script.waiting());
    // Its election timer expires, more than once
    for _ in 0..3 {
        script.node().request_vote().unwrap();
    }
    assert_eq!(script.node().current_term, 0);
    assert_eq!(script.node().cft.voted_for, AccountNumber::default());
    assert_eq!(script.node().state, ProducerState::Follower);
    assert!(script.node().cft.votes_for_me[0].is_empty());
    // The answers to what it asked in its earlier life: for the term it is
    // in, and for the next
    let term = script.node().current_term;
    for term in [term, term + 1] {
        script.vote_response("a", term);
        script.vote_response("c", term);
    }
    assert_ne!(script.node().state, ProducerState::Leader);
    assert_eq!(script.signed(), 0);
    assert!(!script.record_file().exists());

    // After the wait it stands for election when its timer expires, as any
    // follower does, and with a vote it leads
    pass(secs(61));
    script.deadline();
    assert!(!script.waiting());
    assert_eq!(script.node().state, ProducerState::Follower);
    script.node().request_vote().unwrap();
    assert_eq!(script.node().state, ProducerState::Candidate);
    assert_eq!(script.node().cft.voted_for, account("b"));
    let term = script.node().current_term;
    // (Leading needs services to start a block, which this test chain does
    // not have; what is tested is the decision.)
    let _ = {
        let msg = RequestVoteResponse {
            term,
            candidate_id: account("b"),
            voter_id: account("a"),
            vote_granted: true,
            signer: Claim::default(),
        };
        script.node().recv(
            PEER,
            Message::RequestVoteResponse(SignedMessage::new(&msg, Vec::new())),
        )
    };
    assert_eq!(script.node().state, ProducerState::Leader);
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
        .filter_map(|(_, _, text)| {
            text.strip_prefix("Signed view change: ")
                .map(str::to_string)
        })
        .next_back()
        .unwrap();
    assert_eq!(
        last,
        format!(
            "term=2 prepared={} in term 2 with 3 prepares",
            psio::hex::to_hex(id1)
        )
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
        let store = peek(&script.record_file());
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
    for (lost, expect) in [
        (true, ProducerState::Follower),
        (false, ProducerState::Leader),
    ] {
        let mut script = Script::new(bft_genesis());
        let root = id_of(&script.genesis.clone());
        {
            // (the node of the script holds the file; this is the test
            // putting a record there behind its back)
            let mut store = peek(&script.record_file());
            let confirmed = if lost {
                (1, 3, [7u8; 32].into())
            } else {
                (0, 2, root)
            };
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
            let _ = script.node().recv(
                PEER,
                Message::ViewChange(SignedMessage::new(&msg, Vec::new())),
            );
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
    let store = peek(&script.record_file());
    let record = store.find(account("b")).unwrap();
    assert_eq!(record.term, 2);
    assert_eq!(record.best_confirm, (2, 4, id_of(&b2)));
    assert_eq!(record.best_prepared, (2, 3, id1));
    // (every prepare it held when it last wrote: d's came after the commit)
    let who: Vec<AccountNumber> = record
        .prepares
        .iter()
        .map(|c: &ProducerConfirm| c.producer)
        .collect();
    assert_eq!(
        who,
        [account("a"), account("b"), account("c"), account("d")]
    );
    assert_eq!(record.next_prepares, None);
}

/// A record that is missing on a chain that exists: the producer cannot
/// know what it signed. It signs nothing at first.
#[test]
fn a_producer_whose_record_is_lost_signs_nothing_at_first() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));
    let signed = script.signed();

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    assert_eq!(script.node().bft.best_confirm.2, Checksum256::default());
    // The block that conflicts with the one it prepared, which it no
    // longer knows about. The view is ready (the three others are in it)
    // and the block is the head: only the missing record keeps the node
    // from preparing it.
    script.enter_view(2);
    let id2 = script.block(&b2);
    assert_eq!(*script.node().chain.get_head_state().block_id(), id2);
    assert!(!script.prepared_by_me(&id2));
    // nor does it commit it when the others have prepared it
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.committed_by_me(&id2));
    assert_eq!(script.signed(), signed);
    assert!(!script.record_file().exists());

    // After the wait it takes part again: it announces its view, and signs
    pass(secs(59));
    script.deadline();
    assert!(script.waiting());
    pass(secs(2));
    script.deadline();
    assert!(!script.waiting());
    assert!(common::logged()
        .iter()
        .any(|(level, _, text)| *level == log::Level::Warn
            && *text == format!("The wait is over: starting a consensus record for {b}, which signs as {b} from now on", b = account("b"))));
    assert_eq!(script.my_view_change().term, 2);
    assert!(peek(&script.record_file()).find(account("b")).is_some());
    let b3 = block(&id2, 4, 2, "c", 0);
    let id3 = script.block(&b3);
    assert!(script.prepared_by_me(&id3));
}

/// Leading is signing. The peers of a restarted producer send it the view
/// changes they hold, its own from before the restart among them: it finds
/// the view ready and itself its leader. It must not lead.
#[test]
fn bft_a_producer_that_waits_for_its_record_does_not_lead() {
    // `b` is the leader of view 1 (1 % 4)
    let mut script = Script::new_waiting(bft_genesis(), secs(60));
    assert!(script.waiting());
    let others_and_own = |script: &mut Script| {
        for producer in ["a", "c", "d", "b"] {
            let msg = ViewChangeMessage {
                term: 1,
                producer: account(producer),
                signer: Claim::default(),
                best_prepared: Checksum256::default(),
                best_prepared_term: 0,
                prepares: Vec::new(),
                nextPrepares: None,
            };
            // (Leading needs services to start a block, which this test
            // chain does not have; what is tested is the decision.)
            let _ = script.node().recv(
                PEER,
                Message::ViewChange(SignedMessage::new(&msg, Vec::new())),
            );
        }
    };
    others_and_own(&mut script);
    assert_eq!(script.node().current_term, 1);
    assert_eq!(script.node().state, ProducerState::Follower);
    assert_eq!(script.signed(), 0);
    assert!(!script.record_file().exists());

    // When the wait is over it announces its view, and that makes it lead
    pass(secs(61));
    let _ = script.node().on_deadline();
    assert!(!script.waiting());
    assert_eq!(script.node().current_term, 1);
    assert_eq!(script.node().state, ProducerState::Leader);
    assert!(peek(&script.record_file()).find(account("b")).is_some());

    // A leader that may no longer sign (the node was given another name
    // while it led, and that name has no record) stands down when the
    // block is due
    script.node().cft.record.abstain_until = Some(test_now() + secs(60));
    let due = Instant::now() + secs(5);
    while script.node().state == ProducerState::Leader && Instant::now() < due {
        std::thread::sleep(Duration::from_millis(50));
        let _ = script.node().on_deadline();
    }
    assert_eq!(script.node().state, ProducerState::Follower);

    // The same when the record cannot be written: no view change, no leader
    let mut script = Script::new_unwritable(bft_genesis());
    others_and_own(&mut script);
    assert_eq!(script.node().current_term, 1);
    assert_eq!(script.node().state, ProducerState::Follower);
    assert_eq!(script.signed(), 0);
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
        let store = peek(&script.record_file());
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
    let aside = script.dir.path().join(format!(
        "consensus-record.chain-{}",
        psio::hex::to_hex(&first[..8]).to_uppercase()
    ));
    let old = peek(&aside);
    assert_eq!(*old.chain_id(), first);
    assert_eq!(old.find(account("b")).unwrap().term, 7);
    let warned = common::logged().into_iter().any(|(level, _, text)| {
        level == log::Level::Warn
            && text.starts_with("The consensus record is of another chain (")
            && text.ends_with(&format!(
                "It is not used, and was renamed to {}",
                aside.display()
            ))
    });
    assert!(warned);
    // On this chain the producer has no record: it signs nothing at first,
    // and then keeps a record of this chain
    assert!(script.waiting());
    script.request_vote("a", 9);
    assert!(!script.record_file().exists());
    script.end_wait();
    script.request_vote("a", 10);
    {
        let store = peek(&script.record_file());
        assert_eq!(*store.chain_id(), second);
        assert_eq!(store.find(account("b")).unwrap().term, 10);
        assert_eq!(store.find(account("b")).unwrap().voted_for, account("a"));
    }

    // The same chain again (a database that was removed to sync again):
    // the record holds
    script.restart();
    assert!(!script.waiting());
    assert_eq!(script.node().current_term, 10);
    assert_eq!(script.node().cft.voted_for, account("a"));
}

/// A chain that is learned from peers is not a chain the node booted, also
/// when the node started with an empty directory: that is what a lost disk
/// looks like, or a new machine under the name of an old producer. (The
/// one start without a record that does not wait is the process that boots
/// the chain, `push_boot`; this test chain cannot be booted, it has no
/// services: `sync_live.py` has that case, with real nodes.)
#[test]
fn a_producer_that_learns_its_chain_from_peers_waits() {
    common::record_log();
    WAIT.with(|w| w.set(Some(secs(30))));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE_NAME);
    let genesis = bft_genesis();
    let root = id_of(&genesis);
    let start = |mode| {
        let mut node = Node::new_as(new_chain(dir.path(), mode), account("b"), |node| {
            configure(node, false)
        })
        .unwrap();
        node.connect_peer(PEER, true).unwrap();
        node
    };
    let send = |node: &mut Node, block: &SignedBlock| {
        node.recv(
            PEER,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(block)),
            }),
        )
        .unwrap();
        node.actions.clear();
    };
    let signed = || {
        common::logged()
            .iter()
            .filter(|(_, _, text)| text.starts_with("Signed "))
            .count()
    };
    {
        let mut node = start(OpenMode::CreateNew);
        // Before there is a chain there is nothing to record, and nothing
        // is written (a record is of a chain)
        assert!(!node.cft.record.applied);
        assert!(node.cft.record.saved.is_none());
        assert!(!file.exists());
        // Time passes before it finds a peer; the wait counts from the
        // start
        pass(secs(4));
        send(&mut node, &genesis);
        assert!(node.cft.record.applied);
        assert!(node.is_producer(account("b")));
        assert_eq!(node.cft.record.abstain_until, Some(test_now() + secs(26)));
        assert!(node.cft.record.saved.is_none());
        assert!(!file.exists());
        // It signs nothing
        let (b1, _) = siblings(&root);
        for producer in ["a", "c", "d"] {
            let msg = ViewChangeMessage {
                term: 2,
                producer: account(producer),
                signer: Claim::default(),
                best_prepared: Checksum256::default(),
                best_prepared_term: 0,
                prepares: Vec::new(),
                nextPrepares: None,
            };
            node.recv(
                PEER,
                Message::ViewChange(SignedMessage::new(&msg, Vec::new())),
            )
            .unwrap();
        }
        send(&mut node, &b1);
        assert_eq!(*node.chain.get_head_state().block_id(), id_of(&b1));
        assert_eq!(signed(), 0);
        assert!(!file.exists());
        pass(secs(27));
        node.on_deadline().unwrap();
        assert!(node.cft.record.abstain_until.is_none());
        assert!(signed() > 0);
        let store = peek(&file);
        assert_eq!(*store.chain_id(), root);
        assert!(store.find(account("b")).is_some());
    }
    // Started again without a chain: the record is of a chain, and it is
    // not known yet whether this node gets that one. Nothing is signed
    // until it is
    {
        let mut node = start(OpenMode::ReadWrite);
        assert!(!node.cft.record.applied);
        let writes = node.cft.record.store.as_ref().unwrap().writes();
        let before = signed();
        node.sync_current_term().unwrap();
        assert_eq!(node.cft.record.store.as_ref().unwrap().writes(), writes);
        assert_eq!(signed(), before);
        send(&mut node, &genesis);
        assert!(node.cft.record.applied);
        assert!(node.cft.record.abstain_until.is_none());
        assert!(node.cft.record.saved.is_some());
    }
    // A record file from before any chain (an earlier build wrote one at
    // the first start on an empty database) changes nothing: what it says
    // of the chain to come is not known
    std::fs::remove_file(&file).unwrap();
    {
        let mut store = peek(&file);
        store
            .store(&ConsensusRecord {
                producer: account("b"),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(*store.chain_id(), [0u8; 32]);
    }
    let mut node = start(OpenMode::ReadWrite);
    assert!(node.cft.record.saved.is_none());
    send(&mut node, &genesis);
    assert!(node.cft.record.abstain_until.is_some());
    assert!(node.cft.record.saved.is_none());
    assert!(warnings()
        .iter()
        .any(|text| text.starts_with("The consensus record file names no chain: its 1 record(s)")));
}

/// The wait does not ask whether the name is a producer at this node's
/// head. (An earlier rule gave a name that was not one its record at once.
/// It got wrong a database from an old backup, or a sync from genesis: the
/// head there says that the name is not a producer, the chain has since
/// made it one, and the node syncs forward into signing.)
#[test]
fn a_name_that_is_not_a_producer_at_the_head_waits_like_any_other() {
    let mut script = Script::new(cft_genesis());
    WAIT.with(|w| w.set(Some(secs(20))));
    script.restart_as("x");
    assert!(!script.node().is_producer(account("x")));
    assert!(script.waiting());
    assert!(script.node().cft.record.saved.is_none());
    assert!(peek(&script.record_file()).find(account("x")).is_none());
    // When the wait is over this process has waited: if the chain makes
    // the name a producer now, it starts its record and signs. Nothing is
    // stored before that: a record that is found says that the producer
    // has signed under it, and this name has not
    // (`RecordState::recall_open`).
    pass(secs(19));
    script.deadline();
    assert!(script.waiting());
    pass(secs(2));
    script.deadline();
    assert!(!script.waiting());
    assert!(script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_none());
    assert!(peek(&script.record_file()).find(account("x")).is_none());
    // So a node that is restarted before the name is a producer waits again
    // (a name that never is one waits at every start, and signs nothing
    // either way)
    script.restart_as("x");
    assert!(script.waiting());
    assert!(script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_none());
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
        common::record_log();
        let dir = tempfile::tempdir().unwrap();
        let mut node = Node::new_as(
            new_chain(dir.path(), OpenMode::CreateNew),
            account("b"),
            |node| {
                node.cft.record.now = test_now;
                node.cft.record.recall_answer_time = Duration::ZERO;
                node.cft.record.recall_sync_time = Duration::ZERO;
            },
        )
        .unwrap();
        node.connect_peer(PEER, true).unwrap();
        node.recv(
            PEER,
            Message::Block(BlockMessage {
                block: psio::pssz::Nested::unchecked(psio::to_pssz(&bft_genesis())),
            }),
        )
        .unwrap();
        let wait = node.cft.record.abstain_until.unwrap() - test_now();
        assert!(wait >= secs(300), "{wait:?}");
        assert!(wait <= secs(600), "{wait:?}");
        assert_eq!(node.cft.record.wait, Some(wait));
        waits.push(wait);
    }
    assert!(waits.iter().any(|w| *w != waits[0]), "{waits:?}");

    // With the draw and the bounds chosen
    common::record_log();
    let dir = tempfile::tempdir().unwrap();
    let mut node = Node::new_as(
        new_chain(dir.path(), OpenMode::CreateNew),
        account("b"),
        |node| {
            node.cft.record.now = test_now;
            node.cft.record.recall_answer_time = Duration::ZERO;
            node.cft.record.recall_sync_time = Duration::ZERO;
            node.cft.record.wait_min = secs(5);
            node.cft.record.wait_max = secs(10);
            node.cft.record.draw_wait = |min, max| {
                assert_eq!((min.as_secs(), max.as_secs()), (5, 10));
                min + (max - min) / 4
            };
        },
    )
    .unwrap();
    node.connect_peer(PEER, true).unwrap();
    let mut script = Script {
        dir,
        node: Some(node),
        genesis: bft_genesis(),
        skip_wait: false,
    };
    let genesis = script.genesis.clone();
    let root = script.block(&genesis);
    assert_eq!(
        script.node().cft.record.abstain_until,
        Some(test_now() + Duration::from_millis(6250))
    );
    let warned = warnings();
    let text = warned
        .iter()
        .find(|text| {
            text.starts_with(&format!(
                "No consensus record for {} on this chain: ",
                account("b")
            ))
        })
        .unwrap();
    assert!(
        text.contains("It signs nothing for another 6 s, until about 20"),
        "{text}"
    );
    assert!(
        text.ends_with("Z (6 s after it took the name), and then starts a record. If this producer has signed nothing that is still undecided and the node was started with this name, restart it with --skip-consensus-record-wait to end the wait. (The wait is drawn between 5 and 10 s: consensus-record-wait-min, consensus-record-wait-max)"),
        "{text}"
    );

    // Nothing is signed before the wait is over
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(!script.prepared_by_me(&id1));
    assert_eq!(script.signed(), 0);
    assert_eq!(script.writes(), 0);
    assert!(!script.record_file().exists());
    pass(secs(6));
    script.deadline();
    assert!(script.waiting());
    script.prepare("a", &id1);
    assert_eq!(script.signed(), 0);
    // and then a record is started and the producer signs. (What wants to
    // sign finds the wait over, also before the timer does.)
    pass(secs(1));
    let b2 = block(&id1, 4, 2, "c", 0);
    let id2 = script.block(&b2);
    assert!(script.prepared_by_me(&id2));
    assert!(!script.waiting());
    assert!(common::logged()
        .iter()
        .any(|(level, _, text)| *level == log::Level::Warn
            && *text == format!("The wait is over: starting a consensus record for {b}, which signs as {b} from now on", b = account("b"))));
    // The timer then does what follows the wait: the view is announced
    assert!(script.node().cft.record.wait_over_pending);
    script.deadline();
    assert!(!script.node().cft.record.wait_over_pending);
    assert_eq!(script.my_view_change().term, 2);
}

/// The wait is measured on the node's steady clock (`RecordState::now`,
/// `Instant`), which does not follow the system time: nothing that the wall
/// clock does ends it, and only time on that clock does.
#[test]
fn the_wait_is_measured_on_the_steady_clock() {
    let mut script = Script::new_waiting(bft_genesis(), secs(300));
    let root = id_of(&script.genesis.clone());
    let until = script.node().cft.record.abstain_until.unwrap();
    assert_eq!(until, test_now() + secs(300));
    // The node asks for a deadline that far ahead, in the time of
    // `Instant::now`, by which the loop sleeps
    let deadline = script.node().next_deadline().unwrap();
    assert!(deadline <= Instant::now() + secs(300));
    // A second passes
    pass(secs(1));
    script.deadline();
    assert!(script.waiting());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(!script.prepared_by_me(&id1));
    assert_eq!(script.signed(), 0);
    // The time passes on the steady clock: the wait is over
    pass(secs(299));
    script.deadline();
    assert!(!script.waiting());
    assert!(script.node().cft.record.saved.is_some());
}

/// The operator's word that the producer has signed nothing that is still
/// undecided ends the wait; with a record there is nothing to skip.
#[test]
fn the_wait_of_a_producer_without_a_record_can_be_skipped() {
    // (`Script::new` is a start with the option)
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    assert!(!script.waiting());
    assert!(script.node().cft.record.saved.is_some());
    assert!(warnings().contains(
        &format!("No consensus record for {} on this chain. --skip-consensus-record-wait was given: it signs without waiting, on its operator's word that it has signed nothing that is still undecided", account("b"))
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
        &format!("--skip-consensus-record-wait was given, but {} has a consensus record: there is no wait to skip, and the record holds", account("b"))
    ));
    assert_eq!(script.node().bft.best_confirm.2, id1);
    script.enter_view(2);
    let id2 = script.block(&b2);
    assert!(!script.prepared_by_me(&id2));

    // Without it, and without a record, the same start waits
    std::fs::remove_file(script.record_file()).unwrap();
    script.skip_wait = false;
    script.restart();
    assert!(script.waiting());
}

/// A name the node is given while it runs. The wait counts from that
/// moment, however long the process has been up: a standby that takes over
/// the name of a producer whose machine has just died must wait out what
/// that producer signed seconds ago. And the operator's word at the start
/// was about the name the node was started with.
#[test]
fn a_name_taken_while_the_node_runs_waits_from_then() {
    // Started with the override, as "b"
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    script.skip_wait = true;
    script.restart();
    assert!(script.node().cft.record.skip_wait);
    assert!(!script.waiting());
    // The process has been up for longer than any wait
    pass(secs(601));
    script.deadline();
    script.node().cft.record.draw_wait = |min, max| {
        assert_eq!((min.as_secs(), max.as_secs()), (300, 600));
        min + secs(7)
    };
    let taken = test_now();
    script.node().set_producer_id(account("c")).unwrap();
    script.node().actions.clear();
    // A fresh wait, of the full length, from now
    assert_eq!(script.node().cft.record.wait, Some(secs(307)));
    assert_eq!(
        script.node().cft.record.abstain_until,
        Some(taken + secs(307))
    );
    assert!(script.node().cft.record.saved.is_none());
    assert!(warnings().contains(
        &format!("--skip-consensus-record-wait is about the producer this node was started as. It does not end the wait of {}, a name it was given later", account("c"))
    ));
    // It signs nothing as "c" (`a`, `b` and `d` are in view 3, whose
    // leader is `d`)
    let signed = script.signed();
    for producer in ["a", "b", "d"] {
        script.view_change(producer, 3);
    }
    assert_eq!(script.node().current_term, 3);
    let b1 = block(&root, 3, 3, "d", 0);
    let id1 = script.block(&b1);
    assert_eq!(*script.node().chain.get_head_state().block_id(), id1);
    assert!(!script.prepared_by_me(&id1));
    assert_eq!(script.signed(), signed);
    assert!(peek(&script.record_file()).find(account("c")).is_none());
    pass(secs(306));
    script.deadline();
    assert!(script.waiting());
    assert!(peek(&script.record_file()).find(account("c")).is_none());
    pass(secs(2));
    script.deadline();
    assert!(!script.waiting());
    assert!(peek(&script.record_file()).find(account("c")).is_some());
    assert!(script.signed() > signed);

    // Back to "b": its record is there, no wait
    script.node().set_producer_id(account("b")).unwrap();
    assert!(!script.waiting());
}

// ---- What a producer signed before, as its peers hold it (bft.rs, cft.rs) ----
//
// The script does not sign and the test chain does not verify (every claim
// is `Claim::default()` and every signature is empty), so what these tests
// can say about "whose message is it" is what the node itself decides: the
// name, the key the message claims against the key the name has now
// (`is_own_key`), and whether the block is one the node has. A signature
// that does not verify never reaches the node.

/// The node's own signed view change as it holds it (and as its peers do).
fn my_signed_view_change(script: &Script) -> SignedMessage<ViewChangeMessage> {
    let node = script.node.as_ref().unwrap();
    let idx = node.active_producers[0]
        .as_ref()
        .unwrap()
        .get_index(node.self_)
        .unwrap();
    node.bft.producer_views[0][idx]
        .best_message
        .clone()
        .unwrap()
        .0
}

/// A view change of `producer` for `term` that names `prepared` (a block
/// and its view) with the prepares of `preparers`.
fn view_change_of(
    producer: &str,
    term: u32,
    prepared: Option<(Checksum256, u32)>,
    preparers: &[&str],
) -> ViewChangeMessage {
    let (best_prepared, best_prepared_term) = prepared.unwrap_or_default();
    ViewChangeMessage {
        term,
        producer: account(producer),
        signer: Claim::default(),
        best_prepared,
        best_prepared_term,
        prepares: preparers
            .iter()
            .map(|p| ProducerConfirm {
                producer: account(p),
                signature: Vec::new(),
            })
            .collect(),
        nextPrepares: None,
    }
}

fn send_view_change(script: &mut Script, msg: &ViewChangeMessage) {
    script.recv(Message::ViewChange(SignedMessage::new(msg, Vec::new())));
}

fn other_key() -> Claim {
    Claim {
        verifier: [0x5c; 32].into(),
        rawData: vec![1, 2, 3],
    }
}

/// The producers of the chain with another key for `b`, or without `b`.
fn producer_set(
    names: &[&str],
    key_of_b: Claim,
) -> std::rc::Rc<psinode_native::fork_db::ProducerSet> {
    let producers = names
        .iter()
        .map(|name| Producer {
            name: account(name),
            auth: if *name == "b" {
                key_of_b.clone()
            } else {
                Claim::default()
            },
            finality: None,
        })
        .collect();
    std::rc::Rc::new(psinode_native::fork_db::ProducerSet::new(
        &ConsensusData::BftConsensus(BftConsensus { producers }),
    ))
}

/// Everything of the node that a message could have moved.
type Promises = (
    u32,
    psinode_native::fork_db::BlockOrder,
    psinode_native::fork_db::BlockOrder,
    Option<ConsensusRecord>,
    u64,
);

fn promises(script: &Script) -> Promises {
    let node = script.node.as_ref().unwrap();
    (
        node.current_term,
        node.bft.best_confirm,
        node.bft.best_prepared,
        node.cft.record.saved.clone(),
        script.writes(),
    )
}

/// The node's own prepare and commit of a block, as its peers hold them.
fn my_confirms(
    script: &Script,
    id: &Checksum256,
) -> (
    Option<SignedMessage<PrepareMessage>>,
    Option<SignedMessage<CommitMessage>>,
) {
    let node = script.node.as_ref().unwrap();
    let info = node.bft.confirmations.get(id).unwrap();
    (
        info.prepares
            .iter()
            .find(|m| m.unpack().is_ok_and(|p| p.producer == node.self_))
            .cloned(),
        info.commits
            .iter()
            .find(|m| m.unpack().is_ok_and(|p| p.producer == node.self_))
            .cloned(),
    )
}

/// S1. A view change is signed over its fields, and none of them names a
/// chain. The producer announced view 3 while the others stayed in view 2,
/// and then lost its disk. Its peers send its view change back. The view
/// in it is not taken: the same message could come from another chain
/// where the producer uses the same key. The block it names is taken when
/// the node has the block and the prepares are a quorum for it.
#[test]
fn bft_the_view_of_an_own_view_change_is_not_taken_its_prepared_block_is() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    script.enter_view(3);
    assert_eq!(script.node().current_term, 3);
    let announced = my_signed_view_change(&script);
    {
        let data = script.my_view_change();
        assert_eq!(
            (data.term, data.best_prepared, data.prepares.len()),
            (3, id1, 3)
        );
    }

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    assert!(script.node().cft.record.recall_open);
    script.enter_view(2);
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    let signed = script.signed();

    // What its peers send it when it connects. The view is not entered,
    // and the block is not one it has.
    script.recv(Message::ViewChange(announced));
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());

    // The same key on another chain: a view far away, a prepared block
    // that this chain does not have, "prepares" for it
    let foreign = id_of(&block(&root, 3, 1_000_002, "c", 77));
    send_view_change(
        &mut script,
        &view_change_of("b", 1_000_000, Some((foreign, 1_000_002)), &["a", "c", "d"]),
    );
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    // and one that names no block at all
    script.view_change("b", 2_000_000);
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.node().bft.best_prepared, Default::default());
    assert_eq!(script.node().bft.best_confirm, Default::default());
    // (still nothing signed, nothing written)
    assert_eq!(script.signed(), signed);
    assert!(!script.record_file().exists());

    // The block arrives. The view change that named it was kept (the ones
    // from elsewhere did not push it out), and its prepares are a quorum of
    // the block's producers: the block is prepared, as if the prepares had
    // arrived one by one.
    assert_eq!(script.node().bft.recall_pending.len(), 2);
    script.block(&b1);
    assert_eq!(script.node().bft.recall_pending.len(), 1);
    assert_eq!(script.node().bft.best_prepared.2, id1);
    assert_eq!(script.node().bft.best_prepared.0, 2);
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.signed(), signed);

    pass(secs(61));
    script.deadline();
    assert!(!script.waiting());
    assert!(!script.node().cft.record.recall_open);
    // The first record: the view the node is in, and the prepared block
    // with its proof
    {
        let term = script.node().current_term;
        let store = peek(&script.record_file());
        let record = store.find(account("b")).unwrap();
        assert_eq!(record.term, term);
        assert!(record.term < 1000);
        assert_eq!(record.best_prepared.2, id1);
        assert_eq!(record.prepares.len(), 3);
    }
    // and the view change it signs says no less than the one the others
    // hold. (Its own place in `producer_views` holds the view change from
    // "elsewhere" with the higher number, as at every node: what it signed
    // is in the log.)
    let signed = common::logged()
        .into_iter()
        .rfind(|(_, _, text)| text.starts_with("Signed view change:"))
        .unwrap()
        .2;
    assert!(signed.contains(" in term 2 with 3 prepares"), "{signed}");
    assert!(
        signed.starts_with("Signed view change: term=2 "),
        "{signed}"
    );
}

/// S1. What the node does not have is not taken, however it is signed: a
/// view change whose block is here but whose prepares are no quorum of
/// that block's producers.
#[test]
fn bft_an_own_view_change_without_a_quorum_of_prepares_gives_nothing() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    script.block(&b1);
    let before = promises(&script);
    // two prepares of four producers
    send_view_change(
        &mut script,
        &view_change_of("b", 7, Some((id1, 2)), &["a", "c"]),
    );
    assert_eq!(promises(&script), before);
    // three, one of them of a name that is no producer
    send_view_change(
        &mut script,
        &view_change_of("b", 7, Some((id1, 2)), &["a", "c", "x"]),
    );
    assert_eq!(promises(&script), before);
    // the block's view misnamed
    send_view_change(
        &mut script,
        &view_change_of("b", 7, Some((id1, 3)), &["a", "c", "d"]),
    );
    assert_eq!(promises(&script), before);
    // a quorum
    send_view_change(
        &mut script,
        &view_change_of("b", 7, Some((id1, 2)), &["a", "c", "d"]),
    );
    assert_eq!(script.node().bft.best_prepared.2, id1);
    // (a quorum of prepares for a block of view 2 is what puts any node in
    // view 2, `on_prepare`; the 7 of the message is not used)
    assert_eq!(script.node().current_term, 2);
}

/// S1 (a). A producer that has its record is told nothing by its own old
/// messages: nothing moves and nothing is written, whatever they say.
#[test]
fn bft_a_producer_that_has_its_record_takes_nothing_from_its_own_old_messages() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));
    // A block of a later view (6: `c` leads it), and one beside b1
    let later = block(&root, 3, 6, "c", 0);
    let later_id = script.block(&later);
    let id2 = script.block(&b2);
    let replay = |script: &mut Script| {
        let before = promises(script);
        // a view change of its own, of "another chain"
        script.view_change("b", 1_000_000);
        // one that names a block with a quorum of prepares
        send_view_change(
            script,
            &view_change_of("b", 1_000_000, Some((id2, 2)), &["a", "c", "d"]),
        );
        // a prepare and a commit of its own for a block of a later view
        script.prepare("b", &later_id);
        script.commit("b", &later_id);
        assert_eq!(promises(script), before);
        assert!(!script.node().cft.record.recall_open);
    };
    // while it runs
    replay(&mut script);
    // and after a restart with its record
    script.restart();
    assert!(!script.waiting());
    assert!(script.node().cft.record.saved.is_some());
    script.block(&b1);
    script.block(&later);
    script.block(&b2);
    replay(&mut script);
}

/// The key. A message under this producer's name is its own only if it
/// claims the key the name has now.
#[test]
fn bft_only_messages_under_the_producers_current_key_are_its_own() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    let view_change = view_change_of("b", 7, Some((id1, 2)), &["a", "b", "c"]);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(600))));
    script.restart();
    assert!(script.waiting());
    assert!(script.node().cft.record.recall_open);
    script.block(&b1);
    let state = script.node().chain.get_state(&id1).cloned().unwrap();
    let chain_producers = script.node().chain.get_producers();
    let before = promises(&script);

    assert!(script.node().is_own_key(&Claim::default()));
    assert!(!script.node().is_own_key(&other_key()));

    // A message it never signed: another producer's
    script
        .node()
        .recall_own_confirm(&state, account("a"), &Claim::default())
        .unwrap();
    script.prepare("a", &id1);
    send_view_change(&mut script, &view_change_of("a", 7, Some((id1, 2)), &["a"]));
    // (the view is not compared here: a leader that is ahead moves every
    // node past its view, `skip_advanced_leaders`)
    assert_eq!(
        (promises(&script).1, promises(&script).2),
        (before.1, before.2)
    );
    // A wrong key under its name
    let before = promises(&script);
    script
        .node()
        .recall_own_confirm(&state, account("b"), &other_key())
        .unwrap();
    let mut wrong = view_change.clone();
    wrong.signer = other_key();
    send_view_change(&mut script, &wrong);
    assert_eq!(promises(&script), before);

    // The key was rotated, or the name was registered again under another
    // key: the chain has another key for `b` now. The prepare was signed
    // with the key the name had at the block (`validate_producer` accepts
    // it), which is not this producer's key.
    script
        .node()
        .set_producers((producer_set(&["a", "b", "c", "d"], other_key()), None))
        .unwrap();
    script.node().actions.clear();
    assert!(script.node().is_producer(account("b")));
    assert!(!script.node().is_own_key(&Claim::default()));
    assert!(script.node().is_own_key(&other_key()));
    let before = promises(&script);
    script.prepare("b", &id1);
    script.commit("b", &id1);
    send_view_change(&mut script, &view_change);
    assert_eq!(promises(&script), before);

    // The name is no producer (yet): the head is an old one
    script
        .node()
        .set_producers((producer_set(&["a", "c", "d", "e"], Claim::default()), None))
        .unwrap();
    script.node().actions.clear();
    assert!(!script.node().is_producer(account("b")));
    assert!(!script.node().is_own_key(&Claim::default()));
    let before = promises(&script);
    script.prepare("b", &id1);
    script.commit("b", &id1);
    send_view_change(&mut script, &view_change);
    assert_eq!(promises(&script), before);

    // With the key the name has, they are its own
    script.node().set_producers(chain_producers).unwrap();
    script.node().actions.clear();
    assert!(script.node().is_own_key(&Claim::default()));
    script.prepare("b", &id1);
    assert_eq!(script.node().bft.best_confirm.2, id1);
    assert!(script.node().cft.record.saved.is_none());
}

/// Its own prepares and commits come back with the blocks. A prepare of its
/// own for a block of a view above the one it is in puts it in that view,
/// and the block is one it confirmed: it prepares no other block at that
/// height in that view. (The block is this chain's: the node has it.)
#[test]
fn bft_a_producer_without_a_record_is_bound_by_its_own_prepare_and_commit() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    let (own_prepare, own_commit) = my_confirms(&script, &id1);
    let (own_prepare, own_commit) = (own_prepare.unwrap(), own_commit.unwrap());

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    assert!(script.node().current_term < 2);
    // A prepare for a block the node does not have is not looked at
    script.recv(Message::Prepare(own_prepare.clone()));
    assert!(script.node().current_term < 2);
    assert_eq!(script.node().bft.best_confirm.2, Checksum256::default());
    // The block, and with it what was signed for it (post_send_block). The
    // node is not in view 2: it does not come to prepare the block itself.
    script.block(&b1);
    assert_eq!(script.node().bft.best_confirm.2, Checksum256::default());
    script.recv(Message::Prepare(own_prepare));
    assert_eq!(script.node().current_term, 2);
    assert_eq!(script.node().bft.best_confirm.2, id1);
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    // L2. A commit of its own says that it had seen the block prepared, but
    // the node has no prepares to show for it: best_prepared is not raised
    // from the commit
    script.recv(Message::Commit(own_commit));
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    assert!(script.node().cft.record.saved.is_none());

    script.enter_view(2);
    pass(secs(61));
    script.deadline();
    assert!(!script.waiting());
    assert_eq!(script.node().current_term, 2);
    {
        let store = peek(&script.record_file());
        let record = store.find(account("b")).unwrap();
        assert_eq!(record.term, 2);
        assert_eq!(record.best_confirm.2, id1);
    }
    // The leader's other block at that height in view 2
    let id2 = script.block(&b2);
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.prepared_by_me(&id2));
    assert!(!script.committed_by_me(&id2));

    // After the wait it has signed and has its record: its old messages
    // tell it nothing more
    let later = block(&root, 3, 6, "c", 0);
    let later_id = script.block(&later);
    let before = promises(&script);
    script.prepare("b", &later_id);
    script.view_change("b", 1_000_000);
    assert_eq!(promises(&script), before);
}

/// L2. Only its commit came back, and then it leads a view. Its view
/// change must be one the others accept: it names a block only with a
/// quorum of prepares.
#[test]
fn bft_a_producer_told_of_its_commit_only_can_lead_the_next_view() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    let own_commit = my_confirms(&script, &id1).1.unwrap();

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    script.block(&b1);
    script.recv(Message::Commit(own_commit));
    assert_eq!(script.node().bft.best_confirm.2, id1);
    assert_eq!(script.node().current_term, 2);

    // View 5 is its own (5 % 4 == 1)
    script.enter_view(5);
    assert_eq!(script.node().current_term, 5);
    pass(secs(61));
    // (Leading needs services to start a block, which this test chain does
    // not have; what is tested is the decision.)
    let _ = script.node().on_deadline();
    assert!(!script.waiting());
    assert_eq!(script.node().current_term, 5);
    let mine = script.my_view_change();
    assert_eq!(mine.term, 5);
    // What it names, the others can check
    assert!(
        mine.best_prepared == Checksum256::default() || mine.prepares.len() >= 3,
        "{mine:?}"
    );
    assert_eq!(script.node().state, ProducerState::Leader);
}

/// A prepare of its own for a block of a fork that the chain left is
/// replayed. It binds the producer in that view, as its record would have;
/// the chain goes on in the next view, and so does the producer.
#[test]
fn bft_an_own_prepare_for_an_abandoned_fork_does_not_stop_the_producer() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));
    let own_prepare = my_confirms(&script, &id1).0.unwrap();
    // The chain left b1: view 3 (`d` leads it) starts from the block before
    let b3 = block(&root, 3, 3, "d", 0);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    script.block(&b1);
    script.recv(Message::Prepare(own_prepare));
    assert_eq!(script.node().bft.best_confirm.2, id1);
    assert_eq!(script.node().current_term, 2);
    script.enter_view(2);
    pass(secs(61));
    script.deadline();
    assert!(!script.waiting());
    // In view 2 it prepares nothing beside b1
    let id2 = script.block(&b2);
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.prepared_by_me(&id2));
    assert!(!script.committed_by_me(&id2));
    // In view 3 the chain goes on from the block before, and it takes part
    script.enter_view(3);
    assert_eq!(script.node().current_term, 3);
    let id3 = script.block(&b3);
    assert!(script.prepared_by_me(&id3));
    script.prepare("a", &id3);
    script.prepare("d", &id3);
    assert!(script.committed_by_me(&id3));
}

/// S2. The wait counts from when the name was taken. A node that syncs from
/// an old state can be past it before it knows that it is a producer with
/// the key it holds, and what its peers sent it when it connected was not
/// its own to it then. Its first signature waits for the answers to the
/// question it puts when it becomes a producer; without that it would sign
/// a view change that names a worse block than the one its peers hold, and
/// theirs would be replaced by it.
#[test]
fn bft_the_first_signature_of_a_producer_without_a_record_waits_for_its_peers_answers() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    script.enter_view(3);
    let announced = my_signed_view_change(&script);
    assert_eq!(script.my_view_change().best_prepared, id1);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(8))));
    ANSWER.with(|a| a.set(secs(6)));
    script.restart();
    assert!(script.waiting());
    // It is on a state in which its name is no producer
    let chain_producers = script.node().chain.get_producers();
    script
        .node()
        .set_producers((producer_set(&["a", "c", "d", "e"], Claim::default()), None))
        .unwrap();
    script.node().actions.clear();
    assert!(!script.node().is_producer(account("b")));
    // and its peer sends what it holds, its own view change among it
    script.recv(Message::ViewChange(announced.clone()));
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    // The wait ends while it is still no producer: nothing is stored for a
    // name that is none, and what it signed before stays a question
    pass(secs(9));
    script.deadline();
    assert!(!script.waiting());
    assert!(script.node().cft.record.saved.is_none());
    assert!(!script.record_file().exists());
    assert!(script.node().cft.record.recall_open);
    let written = script.writes();
    pass(secs(30));
    script.deadline();
    let signed = script.signed();

    // It reaches the state in which it is a producer, with its key. It
    // asks, and does not sign before the answers have had their time.
    script.node().set_producers(chain_producers).unwrap();
    // (the question is sent, and the time counts from now)
    assert!(!script.node().actions.is_empty());
    assert_eq!(script.node().cft.record.recall_asked, Some(test_now()));
    script.node().actions.clear();
    assert!(script.node().is_producer(account("b")));
    assert!(script.node().cft.record.recall_open);
    assert!(script.node().record_held());
    assert!(!script.node().may_sign_now());
    assert_eq!(script.node().chain.me(), AccountNumber::default());
    // The chain as it is now, and the answer: its own view change, with the
    // block it had named
    script.block(&b1);
    script.recv(Message::ViewChange(announced));
    assert_eq!(script.node().bft.best_prepared.2, id1);
    assert_eq!(script.writes(), written);
    script.enter_view(3);
    assert_eq!(script.node().current_term, 3);
    pass(secs(4));
    script.deadline();
    assert!(script.node().record_held());
    assert_eq!(script.writes(), written);
    assert_eq!(script.signed(), signed);

    // The time is a bound, whoever answered
    pass(secs(3));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(!script.node().cft.record.recall_open);
    assert!(script.node().may_sign_now());
    assert_eq!(script.node().chain.me(), account("b"));
    assert_eq!(script.node().current_term, 3);
    // What it signed names the block
    let mine = script.my_view_change();
    assert_eq!(
        (mine.term, mine.best_prepared, mine.best_prepared_term),
        (3, id1, 2)
    );
    assert!(script.signed() > signed);
    assert_eq!(
        script
            .node()
            .cft
            .record
            .saved
            .as_ref()
            .unwrap()
            .best_prepared
            .2,
        id1
    );
}

/// S2. The answer names a block that the node does not have yet: it is
/// still syncing. Its first signature waits for the block, so that what it
/// signs names it; and for a block that never comes, a bounded time.
#[test]
fn bft_the_first_signature_waits_for_the_block_the_producers_view_change_named() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    script.enter_view(3);
    let announced = my_signed_view_change(&script);
    assert_eq!(script.my_view_change().best_prepared, id1);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(2))));
    ANSWER.with(|a| a.set(secs(1)));
    SYNC.with(|s| s.set(secs(5)));
    // The database is lost too. Its peer has the chain without b1, and the
    // producer's view change
    script.restart();
    assert!(script.waiting());
    script.recv(Message::ViewChange(announced));
    assert!(script.node().bft.recall_pending.contains_key(&id1));
    // The wait and the answers' time are over; the block is not here
    pass(secs(3));
    script.deadline();
    assert!(script.node().record_held());
    assert!(script.node().cft.record.saved.is_none());
    assert!(!script.node().may_sign_now());
    assert!(script.node().next_deadline().is_some());
    // It arrives
    script.block(&b1);
    assert_eq!(script.node().bft.best_prepared.2, id1);
    assert!(!script.node().record_held());
    script.deadline();
    assert_eq!(
        script
            .node()
            .cft
            .record
            .saved
            .as_ref()
            .unwrap()
            .best_prepared
            .2,
        id1
    );

    // A block that never comes (the view change is of another chain): the
    // time is bounded
    std::fs::remove_file(script.record_file()).unwrap();
    script.restart();
    assert!(script.waiting());
    let foreign = id_of(&block(&root, 3, 1_000_002, "c", 77));
    send_view_change(
        &mut script,
        &view_change_of("b", 1_000_000, Some((foreign, 1_000_002)), &["a", "c", "d"]),
    );
    assert_eq!(script.node().bft.recall_pending.len(), 1);
    pass(secs(3));
    script.deadline();
    assert!(script.node().record_held());
    pass(secs(2));
    script.deadline();
    assert!(script.node().record_held());
    assert!(script.node().cft.record.saved.is_none());
    pass(secs(2));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(script.node().cft.record.saved.is_some());
    assert!(script.node().current_term < 1000);

    // And when the chain has reached the height without it, nothing waits
    std::fs::remove_file(script.record_file()).unwrap();
    SYNC.with(|s| s.set(secs(600)));
    script.restart();
    assert!(script.waiting());
    send_view_change(
        &mut script,
        &view_change_of("b", 1_000_000, Some((id_of(&b2), 2)), &["a", "c", "d"]),
    );
    assert_eq!(script.node().bft.recall_pending.len(), 1);
    pass(secs(3));
    script.deadline();
    assert!(script.node().record_held());
    // (the others are in view 2, and its head follows their block)
    script.enter_view(2);
    script.block(&b1);
    assert_eq!(script.node().chain.get_head().blockNum, 3);
    script.deadline();
    assert!(!script.node().record_held());
    assert!(script.node().cft.record.saved.is_some());
}

/// S2, the bound. Nobody answers: the producer signs when the time is over,
/// and not before.
#[test]
fn bft_peers_that_do_not_answer_do_not_silence_a_producer_without_a_record() {
    ANSWER.with(|a| a.set(secs(10)));
    let mut script = Script::new_waiting(bft_genesis(), secs(2));
    assert!(script.waiting());
    pass(secs(3));
    script.deadline();
    // the wait is over, the answers are not
    assert!(script.node().record_held());
    assert!(script.node().cft.record.saved.is_none());
    assert!(!script.node().may_sign_now());
    assert!(script.node().next_deadline().is_some());
    pass(secs(6));
    script.deadline();
    assert!(script.node().record_held());
    assert!(script.node().cft.record.saved.is_none());
    pass(secs(2));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(!script.waiting());
    assert!(script.node().cft.record.saved.is_some());
    assert!(!script.node().cft.record.recall_open);
    assert!(script.node().may_sign_now());
    // The operator's word ends both
    std::fs::remove_file(script.record_file()).unwrap();
    script.skip_wait = true;
    script.restart();
    assert!(!script.waiting());
    assert!(!script.node().cft.record.recall_open);
    assert!(!script.node().record_held());
    assert!(script.node().cft.record.saved.is_some());
}

/// L1. An answer to a request for votes carries the voter's term, not the
/// term of the request. The producer asked in one term and is answered
/// from the next, where the voter has voted for another candidate. It has
/// not voted in that term: the other candidate gets its vote.
#[test]
fn cft_an_answer_from_another_term_is_no_vote_of_the_producers_own() {
    let mut script = Script::new(cft_genesis());
    // Nobody answers, so the node asks for votes when its timer expires
    script.node().request_vote().unwrap();
    let asked = script.node().current_term;
    assert_eq!(script.node().state, ProducerState::Candidate);
    assert_eq!(script.node().cft.voted_for, account("b"));

    // a is in the next term, has voted for c there, and refuses
    let refusal = RequestVoteResponse {
        term: asked + 1,
        candidate_id: account("b"),
        voter_id: account("a"),
        vote_granted: false,
        signer: Claim::default(),
    };
    script.recv(Message::RequestVoteResponse(SignedMessage::new(
        &refusal,
        Vec::new(),
    )));
    assert_eq!(script.node().current_term, asked + 1);
    assert_eq!(script.node().cft.voted_for, AccountNumber::default());
    assert_eq!(script.node().state, ProducerState::Follower);
    // c asks in that term
    script.request_vote("c", asked + 1);
    assert_eq!(script.node().current_term, asked + 1);
    assert_eq!(script.node().cft.voted_for, account("c"));
    {
        let store = peek(&script.record_file());
        let record = store.find(account("b")).unwrap();
        assert_eq!((record.term, record.voted_for), (asked + 1, account("c")));
    }

    // A producer without a record learns nothing from such an answer
    // either: it is in the term, and has not voted in it
    let mut script = Script::new_waiting(cft_genesis(), secs(600));
    assert!(script.waiting());
    let term = script.node().current_term + 3;
    script.vote_response("a", term);
    assert_eq!(script.node().current_term, term);
    assert_eq!(script.node().cft.voted_for, AccountNumber::default());
    assert_eq!(script.node().state, ProducerState::Follower);
    script.end_wait();
    script.request_vote("c", term);
    assert_eq!(script.node().cft.voted_for, account("c"));
}

/// "b" has prepared `tip` (view 3), a child of `parent` (view 2), has lost
/// its database and kept its record, and has both `parent` and a block
/// beside it again from its peer.
struct PreparedBlockLost {
    script: Script,
    parent: SignedBlock,
    beside: SignedBlock,
    tip: Checksum256,
}

impl PreparedBlockLost {
    /// `parent_preferred`: fork choice prefers `parent` of the two blocks
    /// at its height, so that the one outside the best chain is the block
    /// that conflicts with `tip`.
    fn new(parent_preferred: bool) -> PreparedBlockLost {
        let mut script = Script::new(bft_genesis());
        let root = id_of(&script.genesis.clone());
        let (first, second) = siblings(&root);
        let (parent, beside) = if parent_preferred {
            (second, first)
        } else {
            (first, second)
        };
        script.enter_view(2);
        let parent_id = script.block(&parent);
        script.prepare("a", &parent_id);
        script.prepare("c", &parent_id);
        assert!(script.committed_by_me(&parent_id));
        // view 3 (`d` leads it) extends it: what the record names
        let next = block(&parent_id, 4, 3, "d", 0);
        script.enter_view(3);
        let tip = script.block(&next);
        script.prepare("a", &tip);
        script.prepare("d", &tip);
        assert_eq!(script.node().bft.best_prepared.2, tip);
        let mut lost = PreparedBlockLost {
            script,
            parent,
            beside,
            tip,
        };
        lost.lose();
        lost
    }

    /// The database is lost, the record is not: it knows `tip` by name.
    fn lose(&mut self) {
        self.script.restart();
        assert_eq!(self.script.node().bft.best_prepared.2, self.tip);
        assert!(self.script.node().chain.get_state(&self.tip).is_none());
        let (beside, parent) = (self.beside.clone(), self.parent.clone());
        self.script.block(&beside);
        self.script.block(&parent);
    }

    fn state(&mut self, block: &SignedBlock) -> psinode_native::fork_db::BlockHeaderState {
        self.script
            .node()
            .chain
            .get_state(&id_of(block))
            .cloned()
            .unwrap()
    }
}

fn consensus_failure(result: psinode_native::fork_db::ForkResult<()>) -> bool {
    matches!(
        result,
        Err(psinode_native::fork_db::ForkError::ConsensusFailure)
    )
}

/// A producer whose database is older than its record has a best prepared
/// block that it does not have, and a commit of a block outside its best
/// chain cannot be compared with it by walking back. That is still the
/// failure of consensus: the block that conflicts with the prepared one
/// looks exactly like this. (A commit of an ancestor of the prepared block
/// looks like it too, and is a false alarm: telling the two apart takes a
/// deferred check, `verify_commit`.)
#[test]
fn bft_a_commit_beside_a_prepared_block_that_the_node_does_not_have_is_a_consensus_failure() {
    let mut lost = PreparedBlockLost::new(true);
    let beside = lost.beside.clone();
    let beside_id = id_of(&beside);
    // `beside` is outside the best chain, and it conflicts with the
    // prepared block: a quorum that commits it has committed against a
    // quorum of prepares
    let outside = lost.state(&beside);
    assert!(!lost.script.node().chain.in_best_chain(&outside.xid()));
    assert!(outside.order() < lost.script.node().bft.best_prepared);
    assert!(consensus_failure(
        lost.script.node().verify_commit(&outside)
    ));

    // The same through the messages: the commits of a quorum (`on_commit`)
    lost.script.commit("a", &beside_id);
    lost.script.commit("c", &beside_id);
    let last = CommitMessage {
        block_id: beside_id,
        producer: account("d"),
        signer: Claim::default(),
    };
    let result = lost
        .script
        .node()
        .recv(PEER, Message::Commit(SignedMessage::new(&last, Vec::new())));
    assert!(consensus_failure(result));

    // and through a later block that carries the proof of the commit
    // (`validate_aux_consensus_data`)
    lost.lose();
    let mut carrier = block(&beside_id, 4, 2, "c", 0);
    carrier.auxConsensusData = Some(psio::to_pssz(&BlockConfirm {
        blockNum: 3,
        commits: ["a", "c", "d"]
            .iter()
            .map(|p| ProducerConfirm {
                producer: account(p),
                signature: Vec::new(),
            })
            .collect(),
        nextCommits: None,
        aggregate: None,
        nextAggregate: None,
    }));
    let result = lost.script.node().recv(
        PEER,
        Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&carrier)),
        }),
    );
    assert!(consensus_failure(result));
    // (the block that brought it is not kept)
    assert!(lost
        .script
        .node()
        .chain
        .get_state(&id_of(&carrier))
        .is_none());
}

/// The other way round: the block outside the best chain is the parent of
/// the prepared block. Nothing is wrong on this chain, and the node cannot
/// tell: it raises the failure all the same. This is the false alarm that a
/// deferred check would remove (`verify_commit`); it is kept because the
/// alternative, saying nothing, also says nothing in the case above.
#[test]
fn bft_a_commit_of_a_block_the_node_cannot_place_under_its_prepared_block_is_a_failure_too() {
    let mut lost = PreparedBlockLost::new(false);
    let (parent, beside) = (lost.parent.clone(), lost.beside.clone());
    let outside = lost.state(&parent);
    let inside = lost.state(&beside);
    assert!(!lost.script.node().chain.in_best_chain(&outside.xid()));
    assert!(outside.order() < lost.script.node().bft.best_prepared);
    assert!(consensus_failure(
        lost.script.node().verify_commit(&outside)
    ));
    // With the prepared block at hand the check is what it always was
    lost.script.node().bft.best_prepared = inside.order();
    assert!(outside.order() < lost.script.node().bft.best_prepared);
    assert!(consensus_failure(
        lost.script.node().verify_commit(&outside)
    ));
    assert!(lost.script.node().verify_commit(&inside).is_ok());
}

fn set_producers(
    script: &mut Script,
    first: &std::rc::Rc<psinode_native::fork_db::ProducerSet>,
    second: Option<&std::rc::Rc<psinode_native::fork_db::ProducerSet>>,
) {
    script
        .node()
        .set_producers((first.clone(), second.cloned()))
        .unwrap();
    script.node().actions.clear();
}

/// F1. The wait of a name that is no producer ends, and the process is
/// restarted before the chain makes it one. The record on disk cannot say
/// "written while the question was open", so there is none yet: the next
/// life waits again, asks again, and gives its peers their time.
#[test]
fn bft_a_restart_before_the_name_is_a_producer_leaves_the_question_open() {
    let mut script = Script::new(bft_genesis());
    let stored = |script: &Script| {
        script.record_file().exists() && peek(&script.record_file()).find(account("b")).is_some()
    };
    let not_yet = producer_set(&["a", "c", "d", "e"], Claim::default());
    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(8))));
    ANSWER.with(|a| a.set(secs(6)));
    // It syncs from a state in which its name is no producer
    script.restart();
    let chain_producers = script.node().chain.get_producers();
    set_producers(&mut script, &not_yet, None);
    assert!(!script.node().is_producer(account("b")));
    assert!(script.waiting());
    pass(secs(9));
    script.deadline();
    assert!(!script.waiting());
    assert!(script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_none());
    assert!(!stored(&script));

    // The process is restarted here. No record: it waits, and what it
    // signed before is a question again
    script.restart();
    set_producers(&mut script, &not_yet, None);
    assert!(script.waiting());
    assert!(script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_none());
    pass(secs(9));
    script.deadline();
    assert!(!script.waiting());
    assert!(!stored(&script));

    // The chain makes it a producer: it asks, and does not sign before the
    // answers have had their time
    script.node().set_producers(chain_producers).unwrap();
    script.node().actions.clear();
    assert!(script.node().is_producer(account("b")));
    assert!(script.node().cft.record.recall_open);
    assert!(script.node().record_held());
    assert!(!script.node().may_sign_now());
    pass(secs(4));
    script.deadline();
    assert!(script.node().record_held());
    assert!(!stored(&script));
    pass(secs(3));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(!script.node().cft.record.recall_open);
    assert!(script.node().may_sign_now());
    assert!(stored(&script));

    // It has signed as a producer: this record says so, and the next start
    // neither waits nor asks
    script.restart();
    assert!(!script.waiting());
    assert!(!script.node().cft.record.recall_open);
    assert!(!script.node().record_held());
    assert!(script.node().cft.record.saved.is_some());
}

/// F4. The question is closed by the record that was stored, not by the
/// attempt: after a write that failed nothing is signed, and what the peers
/// send is still taken.
#[test]
fn bft_a_record_that_cannot_be_written_does_not_close_the_question() {
    let mut script = Script::new_waiting(bft_genesis(), secs(2));
    assert!(script.waiting());
    assert!(script.node().cft.record.recall_open);
    // (the directory of this file does not exist: every write fails)
    let missing = script.dir.path().join("missing");
    script.node().cft.record.store =
        Some(ConsensusRecordStore::peek(&missing.join(FILE_NAME)).unwrap());
    pass(secs(3));
    script.deadline();
    // The wait is over, and the save failed
    assert!(script.node().cft.record.failed);
    assert!(script.node().cft.record.recall_open);
    assert!(!script.node().may_sign_now());
    // The file can be written again
    std::fs::create_dir(&missing).unwrap();
    script.node().on_record_wait_over().unwrap();
    script.node().actions.clear();
    assert!(!script.node().cft.record.failed);
    assert!(!script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_some());
    assert!(script.node().may_sign_now());
}

/// F3. The time for the answers starts again only when the node becomes a
/// producer of a set it was not a producer of. `set_producers` is also
/// called when nothing of the kind happened (a fork switch to a head with
/// the same producers, and every call during joint consensus asks for the
/// views again): the question is put again, the time that runs is not
/// touched.
#[test]
fn bft_asking_again_does_not_start_the_time_for_the_answers_again() {
    ANSWER.with(|a| a.set(secs(6)));
    SYNC.with(|s| s.set(secs(4)));
    let mut script = Script::new_waiting(bft_genesis(), secs(2));
    assert!(script.node().cft.record.recall_open);
    let asked = script.node().cft.record.recall_asked.unwrap();
    pass(secs(3));
    script.deadline();
    assert!(script.node().record_held());

    // Another head with the same producers (another object, the same names
    // and keys)
    let same = producer_set(&["a", "b", "c", "d"], Claim::default());
    set_producers(&mut script, &same, None);
    assert!(script.node().is_producer(account("b")));
    assert_eq!(script.node().cft.record.recall_asked, Some(asked));
    assert_eq!(script.node().cft.record.recall_spent, secs(0));

    // Joint consensus begins, and the node is a producer of the next set:
    // that is a set it was not in, and its peers get their time
    let next = producer_set(&["a", "b", "c", "e"], Claim::default());
    set_producers(&mut script, &same, Some(&next));
    let asked_again = script.node().cft.record.recall_asked.unwrap();
    assert_eq!(asked_again, asked + secs(3));
    assert_eq!(script.node().cft.record.recall_spent, secs(3));
    // While it lasts, every call asks again (`set_producers`, the condition
    // on the second set), and none of them moves the time
    for _ in 0..5 {
        pass(secs(1));
        script.deadline();
        script
            .node()
            .set_producers((same.clone(), Some(next.clone())))
            .unwrap();
        // (the question is put again)
        assert!(!script.node().actions.is_empty());
        script.node().actions.clear();
        assert_eq!(script.node().cft.record.recall_asked, Some(asked_again));
        assert!(script.node().record_held());
    }
    // (8 s after the start; the answers' time ends at 9 s)
    assert!(script.node().cft.record.saved.is_none());
    // The end of joint consensus leaves it in a set it was in already
    set_producers(&mut script, &next, None);
    assert_eq!(script.node().cft.record.recall_asked, Some(asked_again));
    pass(secs(2));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(!script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_some());
    assert!(script.node().may_sign_now());
}

/// F3, the bound. Each change of the set starts the time again, and a
/// change is a block: forks with different sets can alternate for as long
/// as somebody signs them. All the holds together last no longer than
/// `recall_hold_limit`; then the producer signs.
#[test]
fn bft_the_first_signature_is_held_for_a_bounded_time_in_all() {
    ANSWER.with(|a| a.set(secs(6)));
    SYNC.with(|s| s.set(secs(4)));
    let mut script = Script::new_waiting(bft_genesis(), secs(2));
    assert!(script.node().cft.record.recall_open);
    assert_eq!(script.node().cft.record.recall_hold_limit(), secs(10));
    let one = producer_set(&["a", "b", "c", "d"], Claim::default());
    let other = producer_set(&["a", "b", "c", "e"], Claim::default());
    // Every two seconds the head is on a fork with the other set: each time
    // within the time for the answers, which would start again
    for i in 1..=4u64 {
        pass(secs(2));
        script.deadline();
        set_producers(&mut script, if i % 2 == 1 { &other } else { &one }, None);
        assert!(script.node().is_producer(account("b")));
        assert_eq!(script.node().cft.record.recall_spent, secs(2 * i));
        assert!(script.node().record_held());
        assert!(script.node().cft.record.saved.is_none());
    }
    pass(secs(1));
    script.deadline();
    assert!(script.node().record_held());
    // Ten seconds after it first asked, it signs
    pass(secs(2));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(!script.node().cft.record.recall_open);
    assert!(script.node().cft.record.saved.is_some());
    assert!(script.node().may_sign_now());
    // and nothing holds it after that
    set_producers(&mut script, &other, None);
    assert!(!script.node().record_held());
    assert!(script.node().may_sign_now());
}

/// The bound covers the wait for a block that never comes as well: the
/// time for the answers and the time for the block are one budget.
#[test]
fn bft_the_wait_for_a_named_block_counts_toward_the_same_bound() {
    ANSWER.with(|a| a.set(secs(2)));
    SYNC.with(|s| s.set(secs(6)));
    let mut script = Script::new_waiting(bft_genesis(), secs(1));
    let root = id_of(&script.genesis.clone());
    assert!(script.node().cft.record.recall_open);
    let foreign = id_of(&block(&root, 3, 1_000_002, "c", 77));
    send_view_change(
        &mut script,
        &view_change_of("b", 1_000_000, Some((foreign, 1_000_002)), &["a", "c", "d"]),
    );
    assert!(script.node().bft.recall_pending.contains_key(&foreign));
    // 5 s held (the answers' time, and three seconds for the block), then
    // the set changes: the time for the answers starts again, and what is
    // left for all of it is 3 s, not 8
    pass(secs(5));
    script.deadline();
    assert!(script.node().record_held());
    set_producers(
        &mut script,
        &producer_set(&["a", "b", "c", "e"], Claim::default()),
        None,
    );
    assert_eq!(script.node().cft.record.recall_spent, secs(5));
    pass(secs(2));
    script.deadline();
    assert!(script.node().record_held());
    pass(secs(2));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(script.node().cft.record.saved.is_some());
}

/// F5. Taking something back must never cost the block that brought it. A
/// view change of the producer's own that waits for a block is looked at
/// when the block arrives, inside the acceptance of the block; whatever
/// error that look ends in is its own.
#[test]
fn bft_a_view_change_that_cannot_be_validated_does_not_cost_the_block_it_names() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    script.enter_view(3);
    let announced = my_signed_view_change(&script);
    assert_eq!(script.my_view_change().best_prepared, id1);
    let b2 = block(&id1, 4, 2, "c", 0);
    let id2 = id_of(&b2);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.node().cft.record.recall_open);
    script.recv(Message::ViewChange(announced));
    send_view_change(
        &mut script,
        &view_change_of("b", 9, Some((id2, 2)), &["a", "c", "d"]),
    );
    assert!(script.node().bft.recall_pending.contains_key(&id1));
    assert!(script.node().bft.recall_pending.contains_key(&id2));

    // An error that `validate_view_change` does not turn into "no". (A
    // block that is refused disconnects the peer that sent it, and
    // `Script::recv` fails the test.)
    script.node().bft.recall_probe = Some(|| {
        Err(psinode_native::fork_db::ForkError::Other(
            psinode_native::Error::msg("the verify service failed"),
        ))
    });
    script.block(&b1);
    assert!(script.node().chain.get_state(&id1).is_some());
    // The entry is gone, and nothing was taken from it
    assert!(!script.node().bft.recall_pending.contains_key(&id1));
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    script.block(&b2);
    assert!(script.node().chain.get_state(&id2).is_some());
    assert!(!script.node().bft.recall_pending.contains_key(&id2));
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());

    // The same when the view change arrives after the block: the message is
    // still noted as a view change of that producer
    send_view_change(
        &mut script,
        &view_change_of("b", 11, Some((id1, 2)), &["a", "c", "d"]),
    );
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    {
        let node = script.node();
        let idx = node.active_producers[0]
            .as_ref()
            .unwrap()
            .get_index(node.self_)
            .unwrap();
        assert_eq!(node.bft.producer_views[0][idx].term, 11);
    }
    // Without the fault it is taken
    script.node().bft.recall_probe = None;
    send_view_change(
        &mut script,
        &view_change_of("b", 12, Some((id1, 2)), &["a", "c", "d"]),
    );
    assert_eq!(script.node().bft.best_prepared.2, id1);
}

/// The view changes that wait for their block are few (16), kept by the
/// block they name, first come. A peer that holds that many of this
/// producer's view changes from elsewhere can fill the places before the
/// right one comes: then nothing is taken, which is where the node would be
/// without any of this.
#[test]
fn bft_the_view_changes_kept_for_a_block_that_is_not_here_are_few() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, _) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    script.prepare("a", &id1);
    script.prepare("c", &id1);
    assert!(script.committed_by_me(&id1));
    script.enter_view(3);
    let announced = my_signed_view_change(&script);
    assert_eq!(script.my_view_change().best_prepared, id1);

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(4))));
    ANSWER.with(|a| a.set(secs(1)));
    SYNC.with(|s| s.set(secs(5)));
    script.restart();
    assert!(script.node().cft.record.recall_open);
    let limit = psinode::bft::RECALL_PENDING_LIMIT;
    assert_eq!(limit, 16);
    // A view change that names a block at or below the irreversible one is
    // not kept: that block will not arrive
    {
        let irreversible = script.node().chain.commit_index();
        let old = id_of(&block(&Checksum256::default(), irreversible, 9, "a", 5));
        assert_eq!(psibase::get_block_num(&old), irreversible);
        assert!(script.node().chain.get_state(&old).is_none());
        send_view_change(
            &mut script,
            &view_change_of("b", 3, Some((old, 9)), &["a", "c", "d"]),
        );
        assert!(script.node().bft.recall_pending.is_empty());
    }
    let foreign: Vec<Checksum256> = (0..limit as u32)
        .map(|i| id_of(&block(&root, 3, 1_000_002 + 4 * i, "c", 77)))
        .collect();
    for (i, id) in foreign.iter().enumerate() {
        let i = i as u32;
        send_view_change(
            &mut script,
            &view_change_of(
                "b",
                1_000_000 + i,
                Some((*id, 1_000_002 + 4 * i)),
                &["a", "c", "d"],
            ),
        );
    }
    assert_eq!(script.node().bft.recall_pending.len(), limit);
    // The places are taken: the one that names a block of this chain is
    // not kept
    script.recv(Message::ViewChange(announced));
    assert_eq!(script.node().bft.recall_pending.len(), limit);
    assert!(!script.node().bft.recall_pending.contains_key(&id1));
    // One that names a block that has a place replaces the one there
    send_view_change(
        &mut script,
        &view_change_of(
            "b",
            2_000_000,
            Some((foreign[3], 1_000_014)),
            &["a", "c", "d"],
        ),
    );
    assert_eq!(script.node().bft.recall_pending.len(), limit);
    assert_eq!(
        script.node().bft.recall_pending[&foreign[3]].term,
        2_000_000
    );
    // None of them moved the node
    assert!(script.node().current_term < 1000);
    assert_eq!(script.node().bft.best_prepared, Default::default());

    // The block arrives: nothing is taken (its view change had no place)
    script.enter_view(2);
    script.block(&b1);
    assert_eq!(script.node().chain.get_head().blockNum, 3);
    assert_eq!(script.node().bft.best_prepared.2, Checksum256::default());
    assert_eq!(script.node().bft.recall_pending.len(), limit);
    assert!(script.node().cft.record.recall_open);
    // The head is at the height of the blocks that were named: none of
    // them holds the first signature beyond the wait
    pass(secs(5));
    script.deadline();
    assert!(!script.node().record_held());
    assert!(script.node().cft.record.saved.is_some());
    assert!(!script.node().cft.record.recall_open);
    // and the table is dropped once the producer has signed
    script.block(&block(&id1, 4, 2, "c", 0));
    assert!(script.node().bft.recall_pending.is_empty());
}

/// A block that begins a change of the producers is prepared by a quorum
/// of the producers it has and a quorum of those it will have
/// (`nextPrepares`). A view change of the producer's own that names such a
/// block is taken only with both.
#[test]
fn bft_an_own_view_change_for_a_block_of_joint_consensus_needs_both_quorums() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let mut joint = block(&root, 3, 2, "c", 0);
    joint.block.header.newConsensus = Some(Consensus {
        data: ConsensusData::BftConsensus(BftConsensus {
            producers: producers(&["a", "b", "c", "e"]),
        }),
        services: Vec::new(),
        wasmConfig: Default::default(),
        aggregateFinality: None,
    });
    script.enter_view(2);
    let id = script.block(&joint);
    assert!(script.node().chain.get_state(&id).is_some());

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(60))));
    script.restart();
    assert!(script.waiting());
    assert!(script.node().cft.record.recall_open);
    script.block(&joint);
    assert!(script
        .node()
        .chain
        .get_state(&id)
        .unwrap()
        .next_producers
        .is_some());
    let before = promises(&script);
    let named = |next_preparers: Option<&[&str]>| {
        let mut msg = view_change_of("b", 7, Some((id, 2)), &["a", "c", "d"]);
        msg.nextPrepares = next_preparers.map(|names| {
            names
                .iter()
                .map(|p| ProducerConfirm {
                    producer: account(p),
                    signature: Vec::new(),
                })
                .collect()
        });
        msg
    };
    // the quorum of the present producers only
    send_view_change(&mut script, &named(None));
    assert_eq!(promises(&script), before);
    // two of the four producers to come
    send_view_change(&mut script, &named(Some(&["a", "c"])));
    assert_eq!(promises(&script), before);
    // three names, one of them not among the producers to come
    send_view_change(&mut script, &named(Some(&["a", "c", "d"])));
    assert_eq!(promises(&script), before);
    // both quorums
    send_view_change(&mut script, &named(Some(&["a", "c", "e"])));
    assert_eq!(script.node().bft.best_prepared.2, id);
    assert_eq!(script.node().current_term, 2);
    assert!(script.node().cft.record.saved.is_none());
    // Its first record names the block with both proofs
    pass(secs(61));
    script.deadline();
    assert!(!script.waiting());
    let store = peek(&script.record_file());
    let record = store.find(account("b")).unwrap();
    assert_eq!(record.best_prepared.2, id);
    assert!(record.prepares.len() >= 3);
    assert!(record
        .next_prepares
        .as_ref()
        .is_some_and(|next| next.len() >= 3));
}

/// CFT has nothing to take back, and the case that shows it: the producer
/// asked for votes in a term, was killed, and lost its record. The answers
/// to that request arrive in its next life. They are votes for a candidate
/// that this process never was: nobody is elected by them, and the node
/// holds no vote in that term. (That it did vote in that term, for itself,
/// it cannot learn from anything: the wait is what stands against a second
/// vote.)
#[test]
fn cft_the_answers_to_a_request_of_a_lost_life_elect_nobody() {
    let mut script = Script::new(cft_genesis());
    // Nobody answers, so the node asks for votes when its timer expires
    script.node().request_vote().unwrap();
    let asked = script.node().current_term;
    assert_eq!(script.node().state, ProducerState::Candidate);
    assert_eq!(script.node().cft.voted_for, account("b"));
    {
        let store = peek(&script.record_file());
        let record = store.find(account("b")).unwrap();
        assert_eq!((record.term, record.voted_for), (asked, account("b")));
    }

    std::fs::remove_file(script.record_file()).unwrap();
    WAIT.with(|w| w.set(Some(secs(600))));
    script.restart();
    assert!(script.waiting());
    assert_eq!(script.node().cft.voted_for, AccountNumber::default());
    script.vote_response("a", asked);
    script.vote_response("c", asked);
    assert_eq!(script.node().current_term, asked);
    assert_eq!(script.node().cft.voted_for, AccountNumber::default());
    assert_eq!(script.node().state, ProducerState::Follower);
    assert!(script.node().cft.votes_for_me[0].is_empty());
    assert!(script.node().cft.record.saved.is_none());
    assert!(!script.record_file().exists());
    // While it waits no vote of its own leaves it, and nothing is written
    script.request_vote("c", asked);
    assert_eq!(script.node().state, ProducerState::Follower);
    assert!(script.node().cft.record.saved.is_none());
    assert!(!script.record_file().exists());
    // After the wait the answers still elect nobody
    script.end_wait();
    script.vote_response("a", asked);
    script.vote_response("c", asked);
    assert_ne!(script.node().state, ProducerState::Leader);
}

/// The text on standard error is written by the node's thread. Standard
/// error can be a pipe that nobody reads: the write must not wait for it.
#[test]
fn the_notice_of_the_wait_does_not_block_on_a_full_pipe() {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    let (mut reader, writer) = std::io::pipe().unwrap();
    // Fill the pipe to the last byte: a thread writes, through another
    // descriptor of the same pipe, until it blocks
    let mut filler = writer.try_clone().unwrap();
    let filled = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = filled.clone();
    std::thread::spawn(move || {
        while let Ok(n) = filler.write(b"x") {
            count.fetch_add(n, std::sync::atomic::Ordering::SeqCst);
        }
    });
    let mut last = usize::MAX;
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let now = filled.load(std::sync::atomic::Ordering::SeqCst);
        if now == last && now > 0 {
            break;
        }
        last = now;
    }
    // A blocking write would never return: nobody reads.
    let text = "n".repeat(700);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let fd = writer.as_raw_fd();
    let line = text.clone();
    std::thread::spawn(move || {
        psinode::consensus_record::write_notice(fd, &line);
        let _ = done_tx.send(());
    });
    done_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the notice waited for a pipe that nobody reads");
    // Nothing was added: what was in the pipe is the filling
    let mut drained = vec![0u8; last];
    reader.read_exact(&mut drained).unwrap();
    assert!(
        drained.iter().all(|c| *c == b'x'),
        "the notice was written to a full pipe"
    );

    // With room, the whole line arrives (it is longer than PIPE_BUF here)
    let (mut reader, writer) = std::io::pipe().unwrap();
    psinode::consensus_record::write_notice(writer.as_raw_fd(), &text);
    drop(writer);
    let mut got = String::new();
    reader.read_to_string(&mut got).unwrap();
    assert_eq!(got, format!("psinode: {text}\n"));
}

// ---- A leader that may not sign stands down ----

fn stood_down() -> bool {
    common::logged().iter().any(|(_, _, text)| {
        text.starts_with("Stopping block production: this producer may not sign now")
    })
}

/// The store begins to fail while the node leads, and there is something
/// new to record (the others have prepared a block): the leader stands
/// down when its block is due. (This test chain has no services and
/// produces no block; that the same happens after a block was produced,
/// with the block out, is tested where blocks can be produced: the C++
/// `bft: a leader whose record cannot be written after a block stands
/// down`.)
#[test]
fn bft_a_leader_whose_record_cannot_be_written_stands_down() {
    // `b` is the leader of view 1 (1 % 4)
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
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
        let _ = script.node().recv(
            PEER,
            Message::ViewChange(SignedMessage::new(&msg, Vec::new())),
        );
    }
    assert_eq!(script.node().state, ProducerState::Leader);
    assert!(script.node().may_sign_now());
    assert_eq!(script.node().state_checksum_signer(), account("b"));
    assert_eq!(script.node().chain.me(), account("b"));
    // Nothing new to record: its block timer finds nothing wrong
    for _ in 0..3 {
        let _ = script.node().on_block_timer();
    }
    assert_eq!(script.node().state, ProducerState::Leader);
    assert!(!stood_down());

    // From here on every write fails (the directory of this file does not
    // exist)
    let missing = script.dir.path().join("missing").join(FILE_NAME);
    script.node().cft.record.store = Some(ConsensusRecordStore::peek(&missing).unwrap());
    let _ = script.node().on_block_timer();
    assert_eq!(script.node().state, ProducerState::Leader);
    // Something to record: a block of the view before, which the others
    // have prepared
    let before = script.node().bft.best_prepared;
    let earlier = block(&root, 3, 0, "a", 0);
    let id = id_of(&earlier);
    let _ = script.node().recv(
        PEER,
        Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&earlier)),
        }),
    );
    assert_eq!(script.node().state, ProducerState::Leader);
    for producer in ["a", "c", "d"] {
        let msg = PrepareMessage {
            block_id: id,
            producer: account(producer),
            signer: Claim::default(),
        };
        let _ = script
            .node()
            .recv(PEER, Message::Prepare(SignedMessage::new(&msg, Vec::new())));
    }
    assert_eq!(script.node().state, ProducerState::Leader);
    assert_ne!(
        script.node().bft.best_prepared,
        before,
        "the test has nothing new to record"
    );
    let _ = script.node().on_block_timer();
    assert_eq!(script.node().state, ProducerState::Follower);
    assert!(stood_down());
    assert!(!script.node().may_sign_now());
    assert_eq!(
        script.node().state_checksum_signer(),
        AccountNumber::default()
    );
    assert_eq!(script.node().chain.me(), AccountNumber::default());
}

/// A CFT leader that is given the name of another producer of the set stays
/// the leader (the hand-over is the node's own). That name has no record:
/// it waits, and the node produces nothing as it.
#[test]
fn cft_a_leader_that_may_not_sign_stands_down() {
    let mut script = Script::new(cft_genesis());
    script.node().request_vote().unwrap();
    assert_eq!(script.node().state, ProducerState::Candidate);
    let term = script.node().current_term;
    let msg = RequestVoteResponse {
        term,
        candidate_id: account("b"),
        voter_id: account("a"),
        vote_granted: true,
        signer: Claim::default(),
    };
    // (Leading needs services to start a block, which this test chain does
    // not have; what is tested is the decision.)
    let _ = script.node().recv(
        PEER,
        Message::RequestVoteResponse(SignedMessage::new(&msg, Vec::new())),
    );
    assert_eq!(script.node().state, ProducerState::Leader);
    let _ = script.node().on_block_timer();
    assert_eq!(script.node().state, ProducerState::Leader);
    assert!(!stood_down());

    let _ = script.node().set_producer_id(account("a"));
    assert!(script.waiting());
    assert_eq!(script.node().state, ProducerState::Leader);
    assert_eq!(script.node().chain.me(), AccountNumber::default());
    let _ = script.node().on_block_timer();
    assert_eq!(script.node().state, ProducerState::Follower);
    assert!(stood_down());
    assert!(peek(&script.record_file()).find(account("a")).is_none());
}

/// The state checksum of a snapshot is signed as the producer only while
/// it may sign: the chain is told who signs whenever that can have changed.
#[test]
fn the_state_checksum_is_not_signed_while_the_producer_may_not_sign() {
    let mut script = Script::new_waiting(bft_genesis(), secs(60));
    assert!(script.waiting());
    assert!(!script.node().may_sign_now());
    assert_eq!(
        script.node().state_checksum_signer(),
        AccountNumber::default()
    );
    assert_eq!(script.node().chain.me(), AccountNumber::default());
    pass(secs(61));
    script.deadline();
    assert!(!script.waiting());
    assert_eq!(script.node().chain.me(), account("b"));
    // With its record it signs from the start
    script.restart();
    assert_eq!(script.node().chain.me(), account("b"));
    // and not when the record cannot be written
    let mut script = Script::new_unwritable(bft_genesis());
    assert!(!script.node().may_sign_now());
    assert_eq!(script.node().chain.me(), AccountNumber::default());
}

// ---- The wait is visible ----

fn reminders() -> Vec<String> {
    common::logged()
        .into_iter()
        .filter(|(level, _, text)| {
            *level == log::Level::Warn
                && text.starts_with("Still waiting to start the consensus record of ")
        })
        .map(|(_, _, text)| text)
        .collect()
}

/// A producer that waits looks hung. Its operator is told when the wait
/// starts (also on standard error, whatever the loggers are), about once a
/// minute while it lasts, and when it ends; and no longer when the node
/// does not wait any more.
#[test]
fn the_wait_of_a_producer_without_a_record_is_told_to_its_operator() {
    let mut script = Script::new_waiting(bft_genesis(), secs(200));
    assert!(script.waiting());
    assert!(script.node().record_waiting());
    // Once, on standard error: the delay, the reason, and the option
    let told = notices();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with(&format!("No consensus record for {} on this chain: what it signed before, if anything, is not known. It signs nothing for another 200 s, until about ", account("b"))),
        "{}",
        told[0]
    );
    assert!(
        told[0].ends_with("restart it with --skip-consensus-record-wait to end the wait. (The wait is drawn between 300 and 600 s: consensus-record-wait-min, consensus-record-wait-max)"),
        "{}",
        told[0]
    );
    // (the log has the same line)
    assert!(common::logged()
        .iter()
        .any(|(level, _, text)| *level == log::Level::Warn && *text == told[0]));

    // About once a minute, with the time that is left
    pass(secs(59));
    script.deadline();
    assert!(reminders().is_empty());
    pass(secs(2));
    script.deadline();
    assert_eq!(
        reminders(),
        [format!("Still waiting to start the consensus record of {}: it signs nothing for another 139 s. Restarting the node with --skip-consensus-record-wait ends the wait (only if this producer has signed nothing that is still undecided)", account("b"))]
    );
    // (a timer that runs more often says it no more often)
    script.deadline();
    pass(secs(30));
    script.deadline();
    assert_eq!(reminders().len(), 1);
    pass(secs(30));
    script.deadline();
    pass(secs(60));
    script.deadline();
    assert_eq!(reminders().len(), 3);
    assert!(
        reminders()[2].contains("for another 19 s"),
        "{}",
        reminders()[2]
    );
    assert_eq!(notices().len(), 1);
    assert!(script.node().record_waiting());

    // The wait ends: said once, and nothing after that
    pass(secs(20));
    script.deadline();
    assert!(!script.waiting());
    assert!(!script.node().record_waiting());
    let over = |logged: &[(log::Level, String, String)]| {
        logged
            .iter()
            .filter(|(level, _, text)| {
                *level == log::Level::Warn && *text == format!("The wait is over: starting a consensus record for {b}, which signs as {b} from now on", b = account("b"))
            })
            .count()
    };
    assert_eq!(over(&common::logged()), 1);
    pass(secs(180));
    script.deadline();
    assert_eq!(reminders().len(), 3);
    assert_eq!(notices().len(), 1);

    // A node that is given a name with a record while it waits is told no
    // more; nor one that is shutting down
    script.node().set_producer_id(account("c")).unwrap();
    assert!(script.waiting());
    assert_eq!(notices().len(), 2);
    assert!(notices()[1].starts_with(&format!(
        "No consensus record for {} on this chain",
        account("c")
    )));
    pass(secs(61));
    script.deadline();
    assert_eq!(reminders().len(), 4);
    script.node().set_producer_id(account("b")).unwrap();
    assert!(!script.waiting());
    assert!(!script.node().record_waiting());
    pass(secs(180));
    script.deadline();
    assert_eq!(reminders().len(), 4);
    script.node().set_producer_id(account("d")).unwrap();
    assert!(script.waiting());
    pass(secs(61));
    script.deadline();
    assert_eq!(reminders().len(), 5);
    script.node().async_shutdown();
    assert!(!script.node().record_waiting());
    // (within the wait of d, 200 s)
    pass(secs(100));
    script.deadline();
    assert!(script.waiting());
    assert_eq!(reminders().len(), 5);
    assert_eq!(notices().len(), 3);
    assert_eq!(over(&common::logged()), 1);
}

/// Every message that asks for a signature tries the store again. The
/// failure is reported once, and then once a minute.
#[test]
fn a_record_that_cannot_be_written_is_reported_once_a_minute() {
    let mut script = Script::new_unwritable(bft_genesis());
    let reports = || {
        common::logged()
            .into_iter()
            .filter(|(level, _, text)| {
                *level == log::Level::Error
                    && text.starts_with("Cannot record consensus state, nothing is signed: ")
            })
            .map(|(_, _, text)| text)
            .collect::<Vec<_>>()
    };
    // (the start has tried, and reported)
    assert_eq!(reports().len(), 1);
    assert!(!reports()[0].contains("more time(s)"));
    let held = script.node().cft.record.errors_held;
    for _ in 0..5 {
        script.node().sync_current_term().unwrap();
    }
    assert_eq!(reports().len(), 1);
    assert_eq!(script.node().cft.record.errors_held, held + 5);
    pass(secs(61));
    script.node().sync_current_term().unwrap();
    assert_eq!(reports().len(), 2);
    assert!(
        reports()[1].ends_with(&format!(
            " (failed {} more time(s) since this was last reported)",
            held + 5
        )),
        "{}",
        reports()[1]
    );
    for _ in 0..3 {
        script.node().sync_current_term().unwrap();
    }
    assert_eq!(reports().len(), 2);
    // When it works again that is said, and the node signs
    std::fs::remove_dir(script.dir.path().join("consensus-record.tmp")).unwrap();
    script.node().sync_current_term().unwrap();
    assert!(common::logged().iter().any(|(_, _, text)| text
        == "The consensus record can be written again (3 failure(s) were not reported)"));
    assert!(script.node().may_sign_now());
    assert!(script.node().cft.record.error_at.is_none());
}

/// A block this producer confirmed that is at or below the last
/// irreversible block binds it to nothing (`is_confirmed_in_chain`),
/// whether or not the node can find the block. Here it cannot be on the
/// irreversible chain at all: the leader of the view made two blocks at one
/// height, the node prepared one, and the three others committed the other.
/// (The case this was found in is a producer that loads a snapshot beyond
/// the block it confirmed and has no block log behind it; the test chain
/// cannot start from a snapshot. Both take the same path: the confirmed
/// block is not above the irreversible one and is not found.) The node must
/// go on signing in the same view: nothing forces a view change in a
/// network that makes progress.
#[test]
fn bft_a_confirmed_block_behind_the_irreversible_block_binds_nothing() {
    let mut script = Script::new(bft_genesis());
    let root = id_of(&script.genesis.clone());
    let (b1, b2) = siblings(&root);
    script.enter_view(2);
    let id1 = script.block(&b1);
    assert!(script.prepared_by_me(&id1));
    assert_eq!(script.node().bft.best_confirm, (2, 3, id1));

    // The other three prepare the sibling. The node signs nothing for it:
    // the block it confirmed is not behind an irreversible block, and the
    // view is the same
    let id2 = script.block(&b2);
    for producer in ["a", "c", "d"] {
        script.prepare(producer, &id2);
    }
    assert!(!script.prepared_by_me(&id2));
    assert!(!script.committed_by_me(&id2));
    // and they commit it
    for producer in ["a", "c", "d"] {
        script.commit(producer, &id2);
    }
    assert_eq!(*script.node().chain.get_head_state().block_id(), id2);
    assert_eq!(script.node().chain.commit_index(), 3);

    // The next block of the same view, on the irreversible one
    let b3 = block(&id2, 4, 2, "c", 0);
    let id3 = script.block(&b3);
    assert_eq!(*script.node().chain.get_head_state().block_id(), id3);
    assert!(script.prepared_by_me(&id3));
    script.prepare("a", &id3);
    script.prepare("c", &id3);
    assert!(script.committed_by_me(&id3));
}
