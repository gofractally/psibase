//! The relay's plugin with the node played: what it reads, and when it
//! reads nothing. Each test names the fault it would catch.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::{ERROR, OK};
use psibase_client_plugin::live::Live;
use serde_json::Value;

const WHOLE: &str =
    "{ relay { ready network slot root time period kept capacity staleAt expiresAt paused reason } }";
const ALL: &str = "{ relay { ready network slot root time period kept capacity staleAt expiresAt paused reason } headers { number hash } }";

/// What an answer to [`ALL`] says: the relay (none: not set up) and the
/// headers it lists. It must say no error.
fn seen(asked: &Prepared, item: &Live) -> (Option<Rel>, Vec<(u64, String)>) {
    let read = asked.read(&item.answer);
    assert_eq!(read["errors"], Value::Null, "{read}");
    (
        relay_read(&read["data"]["relay"]),
        headers_read(&read["data"]["headers"]),
    )
}

/// THE FAULT THIS CATCHES: the relay's state read again each time finality
/// moves on (or for every query that shows it), where the service's own
/// event says it whole.
#[test]
fn the_state_is_read_once_and_then_follows_what_the_service_says_with_no_read() {
    start("alicesmith");
    let asked = Prepared::new(WHOLE);
    let (a, b) = (open(1, asked.request()), open(2, asked.request()));
    let subscription = subscription();
    // Two queries, one read: the query text the service's tests ask a real query service.
    let reads = queries();
    assert_eq!(reads.len(), 1, "{reads:?}");
    assert_eq!(reads[0].1, ethrelay_client_plugin::RELAY_QUERY);
    let first = rel(9000, 1);
    reply(reads[0].0, OK, data(&relay(Some(&first), &blocks(&[1]))));
    for request in [a, b] {
        let item = items(request).pop().expect("an answer");
        let read = asked.read(&item.answer);
        assert_eq!(read["errors"], Value::Null, "{read}");
        assert_eq!(relay_read(&read["data"]["relay"]), Some(first.clone()));
        assert_eq!(item.block, 30);
    }
    // The node says it follows; then a block in which finality moved on:
    // the header the relay took with it, then its state.
    block(subscription, 31, vec![]);
    let item = items(a).pop().expect("followed now");
    assert!(item.followed);
    let moved = rel(9020, 2);
    block(subscription, 32, vec![said_block(3), said(&moved)]);
    for request in [a, b] {
        let item = items(request).pop().expect("the next answer");
        assert_eq!(
            relay_read(&asked.read(&item.answer)["data"]["relay"]),
            Some(moved.clone())
        );
        assert_eq!((item.block, item.followed), (32, true));
    }
    // Stopped, and why.
    let stopped = moved.stopped("Conflicting signed Ethereum finality");
    block(subscription, 33, vec![said(&stopped)]);
    let read = asked.read(&items(a).pop().expect("stopped").answer);
    assert_eq!(read["data"]["relay"]["paused"], true);
    assert_eq!(relay_read(&read["data"]["relay"]), Some(stopped.clone()));
    assert_eq!(items(b).len(), 1);
    // Said again as it is: nothing new, nothing sent.
    block(subscription, 34, vec![said(&stopped)]);
    assert!(items(a).is_empty() && items(b).is_empty());
    // A third query, opened while followed: answered from what is kept.
    let c = open(3, asked.request());
    assert_eq!(
        relay_read(&asked.read(&items(c).pop().expect("at once").answer)["data"]["relay"]),
        Some(stopped)
    );
    assert!(
        queries().is_empty(),
        "nothing was read after the first read"
    );
}

/// THE FAULT THIS CATCHES: an event from before the read put over what the
/// read said (finality would go back, and a header would be listed
/// twice or out of its place), or a read that was on its way put over what
/// the service said meanwhile.
#[test]
fn an_older_event_does_not_undo_a_read_and_a_read_does_not_undo_a_newer_event() {
    start("alicesmith");
    let asked = Prepared::new(ALL);
    let a = open(1, asked.request());
    let subscription = subscription();
    head(40);
    let read_as = (Some(rel(9020, 2)), blocks(&[3, 1]));
    assert_eq!(node_answers(&relay(read_as.0.as_ref(), &read_as.1)), 1);
    assert_eq!(seen(&asked, &items(a).pop().unwrap()), read_as);
    // The node now sends the events of a block before the read's.
    block(subscription, 39, vec![said_block(2), said(&rel(9010, 2))]);
    assert!(items(a).iter().all(|item| seen(&asked, item) == read_as));

    // A read on its way while the service says something newer.
    start("alicesmith");
    let a = open(1, asked.request());
    let subscription = live_host::subscription();
    let reads = queries();
    assert_eq!(reads.len(), 1);
    block(subscription, 50, vec![said_block(5), said(&rel(9040, 3))]);
    // The read comes back with what was so before: it is never shown.
    // (What the service said was two events of the relay's, not the whole
    // of what is kept: the relay is read once more, as of after them.)
    head(49);
    reply(
        reads[0].0,
        OK,
        data(&relay(Some(&rel(9030, 2)), &blocks(&[4, 1]))),
    );
    assert!(items(a).is_empty(), "the older read was shown");
    head(50);
    let newer = (Some(rel(9040, 3)), blocks(&[5, 4, 1]));
    assert_eq!(
        node_answers(&relay(newer.0.as_ref(), &newer.1)),
        1,
        "read once more"
    );
    let given = items(a);
    assert!(!given.is_empty(), "answered once the newer read came back");
    assert!(given.iter().all(|item| seen(&asked, item) == newer));
    assert!(queries().is_empty(), "and nothing more is read for it");
}

/// THE FAULTS THIS CATCHES: a relay that is not set up shown as a failure
/// (or a failure shown as "not set up"); the relay read again when it is
/// set up, where the service says the one header it took and its state; a
/// failed read never made again.
#[test]
fn not_set_up_is_a_state_set_up_is_said_a_refused_read_is_the_fields_failure_and_opening_anew_reads_again(
) {
    start("alicesmith");
    let asked = Prepared::new(ALL);
    let a = open(1, asked.request());
    let subscription = subscription();
    assert_eq!(node_answers(&relay(None, &[])), 1);
    assert_eq!(seen(&asked, &items(a).pop().unwrap()), (None, vec![]));
    // Set up: the service says the header it took and then its state.
    // Nothing is read for it.
    let set_up = rel(9000, 1);
    block(subscription, 31, vec![said_block(1), said(&set_up)]);
    assert_eq!(
        seen(&asked, &items(a).pop().expect("set up")),
        (Some(set_up), blocks(&[1]))
    );
    assert!(
        queries().is_empty(),
        "being set up is said: nothing is read for it"
    );

    start("alicesmith");
    let a = open(1, asked.request());
    let reads = queries();
    reply(
        reads[0].0,
        ERROR,
        psio::to_pssz(&"the node is not answering".to_string()),
    );
    let read = asked.read(&items(a).pop().expect("the failure").answer);
    assert_eq!(read["data"]["relay"], Value::Null);
    assert!(
        read["errors"]
            .to_string()
            .contains("the node is not answering"),
        "{read}"
    );
    assert!(
        queries().is_empty(),
        "a failed read is not made again by itself"
    );
    // Opened anew (a view's "Try again"): read again.
    let b = open(2, asked.request());
    let now = (Some(rel(9020, 2)), blocks(&[3, 1]));
    assert_eq!(node_answers(&relay(now.0.as_ref(), &now.1)), 1);
    for request in [a, b] {
        assert_eq!(
            seen(&asked, &items(request).pop().expect("read again")),
            now
        );
    }
}

/// THE FAULTS THIS CATCHES: a visitor's plugin subscribing (the node
/// refuses a visitor), or a visitor shown for ever what was so when the
/// first query was opened; and after a lost subscription, the state kept
/// as if no event could have been missed.
#[test]
fn a_visitor_follows_nothing_and_reads_when_a_query_is_opened_and_a_lost_subscription_reads_again()
{
    let slot =
        |asked: &Prepared, item: &Live| number(&asked.read(&item.answer)["data"]["relay"]["slot"]);
    start("");
    let asked = Prepared::new("{ relay { slot } }");
    let a = open(1, asked.request());
    assert!(subscriptions().is_empty());
    assert_eq!(node_answers(&relay(Some(&rel(9000, 1)), &blocks(&[1]))), 1);
    let item = items(a).pop().unwrap();
    assert!(!item.followed);
    let b = open(2, asked.request());
    assert_eq!(
        node_answers(&relay(Some(&rel(9020, 2)), &blocks(&[3, 1]))),
        1,
        "opened anew while not followed: read again"
    );
    for request in [a, b] {
        assert_eq!(slot(&asked, &items(request).pop().unwrap()), 9020);
    }

    start("alicesmith");
    let a = open(1, asked.request());
    let first = subscription();
    assert_eq!(node_answers(&relay(Some(&rel(9000, 1)), &blocks(&[1]))), 1);
    block(first, 31, vec![]);
    items(a);
    // The stream ends; the plugin subscribes again, and what it kept is read again once the node follows anew.
    reply(
        first,
        ERROR,
        psio::to_pssz(&"the connection was lost".to_string()),
    );
    let second = subscription();
    assert!(items(a).iter().all(|item| !item.followed));
    block(second, 60, vec![]);
    head(60);
    assert_eq!(
        node_answers(&relay(Some(&rel(9040, 3)), &blocks(&[5, 3, 1]))),
        1
    );
    let item = items(a).pop().expect("read again");
    assert_eq!(slot(&asked, &item), 9040);
    assert!(item.followed);
}

/// THE FAULTS THIS CATCHES: the list of headers read again for each header
/// the relay takes; a header said but not listed, listed twice, or not
/// first; the second thing an action says dropped (it says its header and
/// then the state: both are of one block); and, once the relay holds all
/// it can, the header it put out still listed.
#[test]
fn the_headers_follow_what_the_service_says_of_each_with_no_read() {
    start("alicesmith");
    let asked = Prepared::new(ALL);
    let a = open(1, asked.request());
    let subscription = subscription();
    head(30);
    // As read, in the order taken: block 1 when the relay was set up, 3
    // proven final, then 2, its parent, brought after it.
    assert_eq!(
        node_answers(&relay(Some(&rel(9020, 3)), &blocks(&[2, 3, 1]))),
        1
    );
    assert_eq!(
        seen(&asked, &items(a).pop().expect("the first answer")),
        (Some(rel(9020, 3)), blocks(&[2, 3, 1]))
    );
    // Finality moved on: the header taken with it is said, then the
    // state. Both are of one block of this chain, and one answer.
    block(subscription, 31, vec![said_block(5), said(&rel(9030, 4))]);
    let given = items(a);
    assert_eq!(given.len(), 1, "one answer for one block's events");
    assert_eq!(
        seen(&asked, &given[0]),
        (Some(rel(9030, 4)), blocks(&[5, 2, 3, 1]))
    );
    // Twelve parents brought, two actions a block: the relay then holds
    // the sixteen it can.
    let mut listed = vec![5, 2, 3, 1];
    for pair in 0..6u32 {
        let (first, second) = (100 + 2 * u64::from(pair), 101 + 2 * u64::from(pair));
        block(
            subscription,
            32 + pair,
            vec![
                said_block(first),
                said(&rel(9030, 5 + 2 * pair)),
                said_block(second),
                said(&rel(9030, 6 + 2 * pair)),
            ],
        );
        listed.splice(0..0, [second, first]);
        assert_eq!(
            seen(&asked, &items(a).pop().expect("the parents")),
            (Some(rel(9030, 6 + 2 * pair)), blocks(&listed))
        );
    }
    assert_eq!(listed.len(), 16);
    // One more: the relay holds as many as before, so it says the header
    // and no state. The oldest taken (block 1) is no longer held.
    block(subscription, 40, vec![said_block(200)]);
    listed.insert(0, 200);
    assert_eq!(listed.pop(), Some(1));
    assert_eq!(
        seen(&asked, &items(a).pop().expect("the relay is full")),
        (Some(rel(9030, 16)), blocks(&listed))
    );
    // A header said again as it is: nothing new, nothing sent.
    block(subscription, 41, vec![said_block(200)]);
    assert!(items(a).is_empty());
    assert!(
        queries().is_empty(),
        "nothing was read after the first read"
    );
}

/// THE FAULT THIS CATCHES: an event put in place otherwise than the query
/// service answers after it, so that a page that was open shows another
/// relay than a page opened now.
///
/// The events and the answer are those of the service's own test on a
/// simulated chain (../../service/src/tests.rs,
/// `the_relay_says_what_it_takes_and_a_read_says_the_same`), which holds
/// the real service to these events and the real query service to this
/// answer after them: set up at slot 9000 with block 1, finality moved to
/// slot 9020 with block 3, block 2 brought as its parent, then stopped.
#[test]
fn what_the_events_made_is_what_a_new_client_reads_after_them() {
    let f: Value =
        serde_json::from_str(include_str!("../../core/fixtures/relay-fixture.json")).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_string();
    let hash = |name: &str| text(&f["evm"][name]["block"]["hash"]);
    let at = |slot: u64, root: &Value, kept: u32| Rel {
        network: text(&f["network"]["genesis_root"]),
        slot,
        root: text(root),
        kept,
        capacity: 32,
        reason: String::new(),
    };
    assert_eq!(f["network"]["genesis_time"], GENESIS);
    let bootstrap = &f["proofs"]["bootstrap"]["fact"]["fact"];
    let update = &f["proofs"]["completed_update"]["fact"]["fact"];
    let set_up = at(9000, &bootstrap["beacon"], 1);
    let moved = at(9020, &update["finalized_root"], 2);
    let brought = at(9020, &update["finalized_root"], 3);
    let stopped = brought
        .clone()
        .stopped("Conflicting signed Ethereum finality");

    // One client is there from before the relay is set up, and is told.
    start("alicesmith");
    let asked = Prepared::new(ALL);
    let a = open(1, asked.request());
    let subscription = subscription();
    assert_eq!(node_answers(&relay(None, &[])), 1);
    block(
        subscription,
        31,
        vec![said_header(1, &hash("config")), said(&set_up)],
    );
    block(
        subscription,
        32,
        vec![said_header(3, &hash("completed")), said(&moved)],
    );
    block(
        subscription,
        33,
        vec![said_header(2, &hash("deposit")), said(&brought)],
    );
    block(subscription, 34, vec![said(&stopped)]);
    let told = items(a).pop().expect("the last answer");
    assert!(queries().is_empty(), "nothing was read for any of it");

    // Another starts now, and reads.
    start("alicesmith");
    let b = open(1, asked.request());
    head(34);
    let after = vec![
        (2, hash("deposit")),
        (3, hash("completed")),
        (1, hash("config")),
    ];
    assert_eq!(node_answers(&relay(Some(&stopped), &after)), 1);
    let read = items(b).pop().expect("the first answer");

    assert_eq!(seen(&asked, &read), (Some(stopped), after));
    assert_eq!(told.answer, read.answer, "the same bytes");
}
