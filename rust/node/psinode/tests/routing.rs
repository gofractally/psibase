//! `libraries/net/test/test_shortest_path_routing.cpp`, ported: several
//! nodes joined by links that are queues.
//!
//! The C++ test has a mock consensus with a message type of its own. Here
//! the nodes are whole nodes on empty chains; the message routed is a
//! `ConfirmMessage` with a null signer (which needs no signature), and "it
//! arrived" is the destination's count of verified signed messages.

mod common;

use common::open;
use psibase::AccountNumber;
use psinode::node::{Action, Node};
use psinode_native::fork_db::{ConsensusAlgorithm, ForkDb, ProducerSet};
use psinode_net::{ConfirmMessage, Message, PeerId, SignedMessage};
use psinode_storage::OpenMode;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

struct Net {
    _dirs: Vec<tempfile::TempDir>,
    nodes: Vec<Node>,
    /// `(node, its peer id)` → `(the node at the other end, its peer id)`.
    links: BTreeMap<(usize, PeerId), (usize, PeerId)>,
    next_peer: Vec<PeerId>,
}

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

impl Net {
    fn new(n: usize) -> Net {
        let mut net = Net {
            _dirs: Vec::new(),
            nodes: Vec::new(),
            links: BTreeMap::new(),
            next_peer: vec![0; n],
        };
        for _ in 0..n {
            let dir = tempfile::tempdir().unwrap();
            let (system_context, _shared) = open(dir.path(), OpenMode::CreateNew);
            net.nodes.push(Node::new(ForkDb::new(system_context).unwrap()).unwrap());
            net._dirs.push(dir);
        }
        net
    }

    /// The mock consensus of the C++ test: `set_producers` then
    /// `on_producer_change`.
    fn set_producers(&mut self, node: usize, names: &[&str]) {
        let mut set = ProducerSet {
            algorithm: ConsensusAlgorithm::Cft,
            active_producers: BTreeMap::new(),
            auth_state: RefCell::new(None),
        };
        for name in names {
            set.active_producers.insert(account(name), Default::default());
        }
        self.nodes[node].active_producers = [Some(Rc::new(set)), None];
        self.nodes[node].on_producer_change();
    }

    fn set_producer_id(&mut self, node: usize, name: &str) {
        self.nodes[node].self_ = account(name);
        self.nodes[node].on_producer_change();
    }

    fn connect(&mut self, a: usize, b: usize) {
        let (pa, pb) = (self.next_peer[a], self.next_peer[b]);
        self.next_peer[a] += 1;
        self.next_peer[b] += 1;
        self.links.insert((a, pa), (b, pb));
        self.links.insert((b, pb), (a, pa));
        self.nodes[a].connect_peer(pa, true).unwrap();
        self.nodes[b].connect_peer(pb, true).unwrap();
    }

    fn disconnect(&mut self, a: usize, b: usize) {
        let link = self
            .links
            .iter()
            .find(|((from, _), (to, _))| *from == a && *to == b)
            .map(|(from, to)| (*from, *to))
            .expect("a link");
        self.links.remove(&link.0);
        self.links.remove(&link.1);
        self.nodes[a].disconnect(link.0 .1);
        self.nodes[b].disconnect(link.1 .1);
    }

    /// C++ `ctx.run()`: until nothing is queued anywhere.
    fn run(&mut self) {
        loop {
            let mut progress = false;
            for i in 0..self.nodes.len() {
                while let Some(action) = self.nodes[i].actions.pop_front() {
                    progress = true;
                    match action {
                        Action::Send { peer, frame, notify } => {
                            if let Some(&(to, their)) = self.links.get(&(i, peer)) {
                                if let Ok(Some(message)) = psinode_net::decode_native(&frame) {
                                    self.nodes[to].recv(their, message).unwrap();
                                }
                            }
                            if notify {
                                self.nodes[i].on_sent(peer, true).unwrap();
                            }
                        }
                        Action::Disconnect { peer } => {
                            if let Some((to, their)) = self.links.remove(&(i, peer)) {
                                self.links.remove(&(to, their));
                                self.nodes[to].disconnect(their);
                            }
                        }
                    }
                }
            }
            if !progress {
                break;
            }
        }
    }

    fn sendto(&mut self, from: usize, to: &str, value: u32) -> bool {
        let msg = Message::Confirm(SignedMessage::new(
            &ConfirmMessage {
                // Not the term of any block: the receiver verifies the
                // signature and then has nothing to do with it. (With the
                // term of the block at `head_num` it would go on to check
                // that the sender is a producer of that block, and
                // disconnect the neighbour it came from, as the C++ does.)
                term: 7,
                follower_id: account("x"),
                head_num: value,
                signer: Default::default(),
            },
            Vec::new(),
        ));
        self.nodes[from].sendto(account(to), &msg)
    }

    /// How many routed messages reached a node since the last call.
    fn consume(&mut self, node: usize) -> u64 {
        std::mem::take(&mut self.nodes[node].stats.signed_verified)
    }
}

/// The C++ mock treats every account as a producer until `set_producers`
/// is called; here every node is told that `c` is one.
fn three_nodes() -> Net {
    let mut net = Net::new(3);
    for i in 0..3 {
        net.set_producers(i, &["c"]);
    }
    net.set_producer_id(2, "c");
    net
}

#[test]
fn basic_routing() {
    let mut net = three_nodes();
    net.connect(0, 1);
    net.connect(1, 2);
    net.run();
    // a message sent by node1 to node3 will reach node3
    assert!(net.sendto(0, "c", 42));
    net.run();
    assert_eq!(net.consume(2), 1);
    // The route: node1 reaches c through node2 at metric 2.
    assert!(net.nodes[0].is_reachable(account("c")));
    assert!(net.nodes[1].is_reachable(account("c")));
    // c does not route to itself, and nobody advertises a non-producer.
    assert!(!net.nodes[2].is_reachable(account("c")));
    assert_eq!(net.nodes[0].routing.selected_routes.len(), 1);
}

#[test]
fn cycle() {
    let mut net = three_nodes();
    net.connect(0, 1);
    net.connect(1, 2);
    net.connect(0, 2);
    net.run();
    assert!(net.sendto(0, "c", 42));
    net.run();
    assert_eq!(net.consume(2), 1);
    // node2 forwarded nothing: the direct link is the shorter route.
    assert_eq!(net.nodes[1].stats.envelopes_forwarded, 0);

    net.disconnect(0, 2);
    net.run();
    // The route through node2 is not feasible at the old sequence number
    // (its metric is not smaller than the one node1 advertised), so node1
    // asked for a new one, and c raised its sequence number.
    assert_eq!(net.nodes[2].routing.seqno.value, 1);

    assert!(net.sendto(0, "c", 7), "a route through node2 was selected");
    net.run();
    assert_eq!(net.consume(2), 1);
    assert_eq!(net.nodes[1].stats.envelopes_forwarded, 1);
}

#[test]
fn producers_only() {
    let mut net = three_nodes();
    net.connect(0, 1);
    net.connect(1, 2);
    net.set_producers(1, &[]);
    net.run();

    // node2 should not route message to c
    assert!(!net.sendto(0, "c", 42), "node1 has no route: node2 never advertised one");
    net.run();
    assert_eq!(net.consume(2), 0);

    // making node2 recognize c as a producer allows routing
    net.set_producers(1, &["c"]);
    net.run();
    assert!(net.sendto(0, "c", 42));
    net.run();
    assert_eq!(net.consume(2), 1);
}

#[test]
fn losing_the_only_route_is_announced() {
    let mut net = three_nodes();
    net.connect(0, 1);
    net.connect(1, 2);
    net.run();
    assert!(net.nodes[0].is_reachable(account("c")));
    net.disconnect(1, 2);
    net.run();
    // node2 retracts the route (infinite metric); node1 drops it.
    assert!(!net.nodes[1].is_reachable(account("c")));
    assert!(!net.nodes[0].is_reachable(account("c")));
    assert!(!net.sendto(0, "c", 1));
    // Reconnected, the route comes back (a seqno request went out and c,
    // which is a producer in the C++, would answer; here the hello and the
    // route update on connect are enough).
    net.connect(1, 2);
    net.run();
    assert!(net.nodes[0].is_reachable(account("c")));
}
