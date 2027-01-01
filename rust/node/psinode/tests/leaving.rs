//! A leader that says it is leaving (`doc/consensus/leaving.md`,
//! `src/leaving.rs`): what a producer that receives the message does.
//!
//! The node is producer `b`; the other producers are this test, as in
//! `consensus_record.rs`. The sender's side needs a node that produces and
//! is in the live tests (`rust-node-clean-stop`, the `produce` phases).

mod common;

use common::open;
use psibase::{
    AccountNumber, BftConsensus, Block, BlockHeader, CftConsensus, Checksum256, Claim, Consensus,
    ConsensusData, Producer, SignedBlock,
};
use psinode::blocknet::ProducerState;
use psinode::leaving::LEAVE_ELECTION_LIMIT;
use psinode::node::Node;
use psinode_native::fork_db::ForkDb;
use psinode_net::{
    BlockMessage, LeaveMessage, Message, RouteMetric, RouteUpdateMessage, SequenceNumber,
    SignedMessage, ViewChangeMessage,
};
use psinode_storage::OpenMode;
use std::time::{Duration, Instant};

const PEER: psinode_net::PeerId = 0;

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn id_of(block: &SignedBlock) -> Checksum256 {
    psibase::block_id(&block.block.header)
}

fn block(previous: &Checksum256, num: u32, term: u32, producer: &str) -> SignedBlock {
    SignedBlock {
        block: Block {
            header: BlockHeader {
                previous: *previous,
                blockNum: num,
                time: psibase::BlockTime::from_ticks(num),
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

fn genesis(data: ConsensusData) -> SignedBlock {
    let mut genesis = block(&Checksum256::default(), 2, 0, "a");
    genesis.block.header.commitNum = 2;
    genesis.block.header.newConsensus = Some(Consensus {
        data,
        services: Vec::new(),
        wasmConfig: Default::default(),
        aggregateFinality: None,
    });
    genesis
}

struct Script {
    _dir: tempfile::TempDir,
    node: Node,
    root: Checksum256,
}

impl Script {
    fn new(data: ConsensusData) -> Script {
        common::record_log();
        let dir = tempfile::tempdir().unwrap();
        let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
        let chain = ForkDb::new_for_test(
            system_context,
            Box::new(|prev, _block| {
                Ok(prev
                    .revision
                    .clone()
                    .expect("the block before was executed"))
            }),
        )
        .unwrap();
        let mut node =
            Node::new_as(chain, account("b"), |node| node.cft.record.skip_wait = true).unwrap();
        node.connect_peer(PEER, true).unwrap();
        let first = genesis(data);
        let mut script = Script {
            _dir: dir,
            node,
            root: id_of(&first),
        };
        script.block(&first);
        script
    }

    fn cft() -> Script {
        Script::new(ConsensusData::CftConsensus(CftConsensus {
            producers: producers(&["a", "b", "c"]),
        }))
    }

    fn bft() -> Script {
        Script::new(ConsensusData::BftConsensus(BftConsensus {
            producers: producers(&["a", "b", "c", "d"]),
        }))
    }

    fn recv(&mut self, message: Message) {
        self.node.recv(PEER, message).unwrap();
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

    fn leave(&mut self, producer: &str, term: u32, head: &Checksum256) {
        let msg = LeaveMessage {
            term,
            producer: account(producer),
            head: *head,
            signer: Claim::default(),
        };
        self.recv(Message::Leave(SignedMessage::new(&msg, Vec::new())));
    }

    /// The peer says that it has a route to `producer`.
    fn route(&mut self, producer: &str) {
        self.recv(Message::RouteUpdate(RouteUpdateMessage {
            producer: account(producer),
            seqno: SequenceNumber { value: 1 },
            metric: RouteMetric { value: 1 },
            router: 77,
        }));
        assert!(self.node.is_reachable(account(producer)));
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

    /// How long until the election timer expires.
    fn election_in(&self) -> Duration {
        self.node
            .cft
            .election_timer
            .deadline()
            .expect("the election timer runs")
            .saturating_duration_since(Instant::now())
    }
}

/// The ordinary election timeout is 3 to 6 seconds: anything above this is
/// not a timer that was brought forward.
const ORDINARY: Duration = Duration::from_secs(2);

/// A follower of term 1 with the leader's block as its head.
fn cft_follower() -> (Script, Checksum256) {
    let mut script = Script::cft();
    let root = script.root;
    let head = script.block(&block(&root, 3, 1, "a"));
    assert_eq!(script.node.current_term, 1);
    assert_eq!(script.node.state, ProducerState::Follower);
    assert!(script.election_in() > ORDINARY);
    // The node has a route to `a`: with itself that is a quorum it can
    // reach, so an election timer that expires raises the timeout.
    script.recv(Message::RouteUpdate(RouteUpdateMessage {
        producer: account("a"),
        seqno: SequenceNumber { value: 1 },
        metric: RouteMetric { value: 1 },
        router: 77,
    }));
    assert!(script.node.is_reachable(account("a")));
    (script, head)
}

#[test]
fn cft_a_leave_brings_the_election_forward_and_leaves_the_timeout_alone() {
    let (mut script, head) = cft_follower();
    let timeout = script.node.cft.timeout.get();
    script.leave("a", 1, &head);
    assert!(script.election_in() <= LEAVE_ELECTION_LIMIT);
    // A second copy does not move it later, and changes nothing else.
    let at = script.node.cft.election_timer.deadline();
    script.leave("a", 1, &head);
    assert!(script.node.cft.election_timer.deadline() <= at);
    assert_eq!(script.node.current_term, 1);

    std::thread::sleep(LEAVE_ELECTION_LIMIT + Duration::from_millis(20));
    script.node.on_deadline().unwrap();
    assert_eq!(script.node.current_term, 2);
    assert_eq!(script.node.state, ProducerState::Candidate);
    // Nothing was slow: the adaptive timeout is what it was, and the timer
    // of the new term is an ordinary one.
    assert_eq!(script.node.cft.timeout.get(), timeout);
    assert!(script.election_in() > ORDINARY);
}

#[test]
fn cft_an_ordinary_expiry_still_increases_the_timeout() {
    let (mut script, _head) = cft_follower();
    let timeout = script.node.cft.timeout.get();
    script.node.on_election_timer().unwrap();
    assert_eq!(script.node.current_term, 2);
    assert!(script.node.cft.timeout.get() > timeout);
}

#[test]
fn cft_a_leave_that_is_not_the_leaders_does_nothing() {
    let (mut script, head) = cft_follower();
    let root = script.root;
    // another term
    script.leave("a", 2, &head);
    script.leave("a", 0, &head);
    // a producer that did not make the block
    script.leave("c", 1, &head);
    // a block of an earlier term (the first block is a's, of term 0)
    script.leave("a", 1, &root);
    // a block this node does not have
    script.leave("a", 1, &[7; 32].into());
    // its own name
    script.leave("b", 1, &head);
    assert!(script.election_in() > ORDINARY);
    assert_eq!(script.node.current_term, 1);
    assert_eq!(script.node.state, ProducerState::Follower);
}

#[test]
fn cft_what_restarts_the_timer_after_a_leave_restarts_it_whole() {
    let (mut script, head) = cft_follower();
    script.leave("a", 1, &head);
    assert!(script.election_in() <= LEAVE_ELECTION_LIMIT);
    // The leader is there after all: its next block.
    script.block(&block(&head, 4, 1, "a"));
    assert!(script.election_in() > ORDINARY);
    // and the expiry that follows is an ordinary one
    let timeout = script.node.cft.timeout.get();
    script.node.on_election_timer().unwrap();
    assert!(script.node.cft.timeout.get() > timeout);
}

#[test]
fn bft_a_leave_moves_the_view() {
    let mut script = Script::bft();
    let root = script.root;
    // a, c and d are in term 2; the node follows. Its leader is c
    // (`consensus_record.rs`, `siblings`).
    for producer in ["a", "c", "d"] {
        script.view_change(producer, 2);
    }
    assert_eq!(script.node.current_term, 2);
    let head = script.block(&block(&root, 3, 2, "c"));

    // not the leader's, not this term's
    script.leave("a", 2, &head);
    script.leave("c", 3, &head);
    script.leave("c", 2, &root);
    assert_eq!(script.node.current_term, 2);
    assert_eq!(script.node.bft.leaves_ignored, 0);

    // The leader's leave, while this node is connected to no other
    // producer that stays, and then to one: with itself that is 1 and 2
    // of the 3 a view change takes. It does not move (issue 2479).
    script.leave("c", 2, &head);
    assert_eq!(script.node.current_term, 2);
    assert_eq!(script.node.bft.leaves_ignored, 1);
    script.route("a");
    // (a route to the leader that leaves is not one to a producer that stays)
    script.route("c");
    script.leave("c", 2, &head);
    assert_eq!(script.node.current_term, 2);
    assert_eq!(script.node.bft.leaves_ignored, 2);
    // With a route to d as well it is connected to a quorum, and moves.
    script.route("d");

    script
        .node
        .recv(
            PEER,
            Message::Leave(SignedMessage::new(
                &LeaveMessage {
                    term: 2,
                    producer: account("c"),
                    head,
                    signer: Claim::default(),
                },
                Vec::new(),
            )),
        )
        .unwrap();
    assert_eq!(script.node.current_term, 3);
    // The node announced its new view.
    let announced = script.node.actions.iter().any(|action| match action {
        psinode::node::Action::Send { frame, .. } => frame.first() == Some(&40),
        _ => false,
    });
    assert!(announced);
    script.node.actions.clear();
    // A second copy is of a term that is over.
    script.leave("c", 2, &head);
    assert_eq!(script.node.current_term, 3);
}
