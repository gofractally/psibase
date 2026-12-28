//! A service's message for the producers (`WasmProducerMessage`, what
//! `sendProds` of a service becomes) reaches every producer there is a
//! route to, not only the neighbours of the node that sends it.

use crate::harness::*;

/// Node `index` has a message of a service to send to the producers.
fn send(sim: &mut Sim, index: usize, data: &[u8]) {
    sim.with_node(index, |node| {
        node.production
            .producer_outbox
            .borrow_mut()
            .push_back(data.to_vec())
    });
}

fn received(sim: &Sim, index: usize) -> u64 {
    sim.node(index).stats.producer_messages_received
}

/// A line a - b - c: a message of a reaches c through b, which is not
/// its destination, and b gets its own once.
#[test]
fn a_producer_message_reaches_a_producer_that_is_not_a_neighbour() {
    let mut sim = Sim::new(seed_or(401));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(5));
    sim.disconnect(0, 2);
    sim.run_for(secs(10));
    sim.assert_progress(secs(10), 3);
    let before = (
        received(&sim, 1),
        received(&sim, 2),
        sim.node(1).stats.envelopes_forwarded,
    );
    for n in 0..4u8 {
        send(&mut sim, 0, &[n; 20]);
    }
    sim.run_for(secs(3));
    assert_eq!(
        sim.node(0).stats.producer_messages_sent,
        8,
        "four messages, each to b and to c"
    );
    assert_eq!(sim.node(0).stats.producer_messages_unrouted, 0);
    assert_eq!(received(&sim, 1) - before.0, 4, "b got each once");
    assert_eq!(
        received(&sim, 2) - before.1,
        4,
        "c, which a is not connected to, got each once, through b"
    );
    assert!(
        sim.node(1).stats.envelopes_forwarded - before.2 >= 4,
        "b forwarded them"
    );
    assert_eq!(received(&sim, 0), 0);
    // and back: c to a
    send(&mut sim, 2, b"from c");
    sim.run_for(secs(3));
    assert_eq!(received(&sim, 0), 1);
    assert_eq!(received(&sim, 1) - before.0, 5);
}

/// Every producer connected to every other: each gets a message once,
/// and nobody forwards it.
#[test]
fn on_a_full_mesh_a_producer_message_is_delivered_once() {
    let mut sim = Sim::new(seed_or(402));
    sim.setup(&cft(&["a", "b", "c", "d"]));
    sim.run_for(secs(8));
    let forwarded: Vec<u64> = (0..4)
        .map(|i| sim.node(i).stats.envelopes_forwarded)
        .collect();
    for n in 0..5u8 {
        send(&mut sim, 0, &[n; 20]);
    }
    sim.run_for(secs(3));
    assert_eq!(sim.node(0).stats.producer_messages_sent, 15);
    assert_eq!(received(&sim, 0), 0);
    for index in 1..4 {
        assert_eq!(received(&sim, index), 5, "node {index}");
    }
    // (consensus messages go by envelopes too, each to its destination
    // directly: on a full mesh nothing is forwarded at all)
    for index in 0..4 {
        assert_eq!(
            sim.node(index).stats.envelopes_forwarded,
            forwarded[index],
            "node {index} forwarded nothing"
        );
        assert_eq!(sim.node(index).stats.producer_messages_not_returned, 0);
    }
}

/// A producer there is no route to does not get the message: that is
/// counted on the node that sent it.
#[test]
fn a_producer_with_no_route_is_counted() {
    let mut sim = Sim::new(seed_or(403));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(5));
    sim.partition_names(&["a", "b"]);
    // (the route to c is given up when its updates stop)
    sim.run_until(secs(120), secs(1), |sim| {
        !sim.node(0).is_reachable(account("c"))
    });
    assert!(
        !sim.node(0).is_reachable(account("c")),
        "a still has a route to c"
    );
    let before = received(&sim, 1);
    send(&mut sim, 0, b"to whoever is there");
    sim.run_for(secs(2));
    assert_eq!(sim.node(0).stats.producer_messages_sent, 1);
    assert_eq!(sim.node(0).stats.producer_messages_unrouted, 1);
    assert_eq!(received(&sim, 1) - before, 1);
    assert_eq!(received(&sim, 2), 0);
}

// ---- who a producer message is taken from ----

use psibase::Claim;
use psinode_net::{Message, RoutingEnvelope, SignedMessage, WasmProducerMessage};

/// A module that answers `true` (the one byte 01) to whatever it is
/// asked: as a verify service it takes every signature (what a key the
/// chain's verify service accepts looks like to a node: `joint.rs` has
/// the same module).
fn verify_anything() -> Vec<u8> {
    wat::parse_str(
        r#"(module
  (import "env" "setRetval" (func $setRetval (param i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\01")
  (func (export "psibase_alloc") (param i32) (result i32) (i32.const 1024))
  (func (export "called") (param i64 i64 i64 i32 i32)
    (call $setRetval (i32.const 0) (i32.const 1)))
  (func (export "tag") (result i32) (i32.const 1)))"#,
    )
    .unwrap()
}

fn producer_message(producer: &str, signer: Claim, signature: &[u8]) -> Message {
    let msg = WasmProducerMessage {
        data: b"run this on the producer socket".to_vec(),
        producer: account(producer),
        signer,
    };
    Message::WasmProducer(SignedMessage::new(&msg, signature.to_vec()))
}

fn enveloped(destination: &str, message: &Message) -> Message {
    Message::RoutingEnvelope(RoutingEnvelope {
        destination: account(destination),
        data: message.encode(),
    })
}

/// A peer that is no producer sends a service's message for the
/// producers, with a key of its own that the chain's verify service takes,
/// or with no key at all. It is taken by nobody: not by the producer an
/// envelope names, and the neighbour does not carry the envelope on; nor
/// by a node it is handed to bare. (Off a peer's socket a bare frame of
/// this type never reaches the node, here as in `psinode-rs`: types from
/// 64 on are the link's own, `psinode_net::decode_frame`. The bare forms
/// are therefore handed to the node's `recv` directly.)
#[test]
fn a_producer_message_of_someone_who_is_not_the_producer_is_dropped() {
    let mut sim = Sim::new(seed_or(404));
    sim.setup(&cft(&["a", "b", "c"]));
    sim.run_for(secs(5));
    // The chain has a verify service, and the peer has a key of it.
    sim.set_verify(0, "verify-x", verify_anything());
    sim.run_for(secs(8));
    sim.assert_progress(secs(5), 2);
    let own = Claim {
        verifier: verify_hash(&verify_anything()),
        rawData: b"a key of the peer's own".to_vec().into(),
    };
    let puppet = sim.add_puppet("mallory");
    let link = sim.connect_puppet(puppet, 1);
    sim.run_for(secs(2));
    let forms = [
        ("an envelope naming someone who is no producer, with the sender's own claim and signature",
         enveloped("c", &producer_message("mallory", own.clone(), b"its signature"))),
        ("an envelope naming a producer, with the sender's own claim and signature",
         enveloped("c", &producer_message("a", own.clone(), b"its signature"))),
        ("an envelope naming someone who is no producer, with no claim and no signature",
         enveloped("c", &producer_message("mallory", Claim::default(), b""))),
    ];
    for (what, message) in &forms {
        let before: Vec<(u64, u64)> = (0..3)
            .map(|i| (received(&sim, i), sim.node(i).stats.signed_dropped))
            .collect();
        sim.puppet_send_on(link, message);
        sim.run_for(secs(2));
        for index in 0..3 {
            assert_eq!(
                received(&sim, index),
                before[index].0,
                "{what}: node {index} took it"
            );
        }
        assert_eq!(
            sim.node(1).stats.signed_dropped,
            before[1].1 + 1,
            "{what}: b, which it was sent to, dropped it"
        );
        // (c neither took it nor dropped it: b did not carry it on)
        assert_eq!(
            sim.node(2).stats.signed_dropped,
            before[2].1,
            "{what}: it reached c"
        );
    }
    let bare = [
        (
            "bare, naming someone who is no producer, with the sender's own claim and signature",
            producer_message("mallory", own.clone(), b"its signature"),
        ),
        (
            "bare, naming a producer, with the sender's own claim and signature",
            producer_message("a", own.clone(), b"its signature"),
        ),
        (
            "bare, naming someone who is no producer, with no claim and no signature",
            producer_message("mallory", Claim::default(), b""),
        ),
    ];
    for (what, message) in bare {
        let before = (received(&sim, 1), sim.node(1).stats.signed_dropped);
        sim.with_node(1, |node| {
            let peer = node.peers.first().expect("a peer").id;
            node.recv(peer, message).unwrap();
        });
        assert_eq!(received(&sim, 1), before.0, "{what}: b took it");
        assert_eq!(
            sim.node(1).stats.signed_dropped,
            before.1 + 1,
            "{what}: b dropped it"
        );
    }
    // The producers' own still go, bare and by envelope, through b too.
    let before = (received(&sim, 1), received(&sim, 2));
    sim.puppet_send_on(
        link,
        &enveloped("c", &producer_message("a", Claim::default(), b"")),
    );
    sim.with_node(1, |node| {
        let peer = node.peers.first().expect("a peer").id;
        node.recv(peer, producer_message("a", Claim::default(), b""))
            .unwrap();
    });
    send(&mut sim, 0, b"from a");
    sim.run_for(secs(2));
    // (this chain's producers have the claim that names no service: on
    // such a chain a message under that claim is the producer's)
    assert_eq!(received(&sim, 1) - before.0, 2);
    assert_eq!(received(&sim, 2) - before.1, 2);
}
