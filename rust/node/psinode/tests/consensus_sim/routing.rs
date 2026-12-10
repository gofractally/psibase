//! A service's message for the producers (`WasmProducerMessage`, what
//! `sendProds` of a service becomes) reaches every producer there is a
//! route to, not only the neighbours of the node that sends it.

use crate::harness::*;

/// Node `index` has a message of a service to send to the producers.
fn send(sim: &mut Sim, index: usize, data: &[u8]) {
    sim.with_node(index, |node| node.production.producer_outbox.borrow_mut().push_back(data.to_vec()));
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
    let before = (received(&sim, 1), received(&sim, 2), sim.node(1).stats.envelopes_forwarded);
    for n in 0..4u8 {
        send(&mut sim, 0, &[n; 20]);
    }
    sim.run_for(secs(3));
    assert_eq!(sim.node(0).stats.producer_messages_sent, 8, "four messages, each to b and to c");
    assert_eq!(sim.node(0).stats.producer_messages_unrouted, 0);
    assert_eq!(received(&sim, 1) - before.0, 4, "b got each once");
    assert_eq!(received(&sim, 2) - before.1, 4, "c, which a is not connected to, got each once, through b");
    assert!(sim.node(1).stats.envelopes_forwarded - before.2 >= 4, "b forwarded them");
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
    let forwarded: Vec<u64> = (0..4).map(|i| sim.node(i).stats.envelopes_forwarded).collect();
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
        assert_eq!(sim.node(index).stats.envelopes_forwarded, forwarded[index], "node {index} forwarded nothing");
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
    sim.run_until(secs(120), secs(1), |sim| !sim.node(0).is_reachable(account("c")));
    assert!(!sim.node(0).is_reachable(account("c")), "a still has a route to c");
    let before = received(&sim, 1);
    send(&mut sim, 0, b"to whoever is there");
    sim.run_for(secs(2));
    assert_eq!(sim.node(0).stats.producer_messages_sent, 1);
    assert_eq!(sim.node(0).stats.producer_messages_unrouted, 1);
    assert_eq!(received(&sim, 1) - before, 1);
    assert_eq!(received(&sim, 2), 0);
}
