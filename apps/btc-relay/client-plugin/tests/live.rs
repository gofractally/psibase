//! The relay's plugin with the node played: what it reads, and when it
//! reads nothing. Each test names the fault it would catch.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::ERROR;

const WHOLE: &str = "{ relay { ready network height time required paused reason } }";

/// THE FAULT THIS CATCHES: the relay's state read again for every block it
/// takes (or for every query that shows it), where the service's own
/// event says it whole.
#[test]
fn the_state_is_read_once_and_then_follows_what_the_service_says_with_no_read() {
    start("alice");
    let asked = Prepared::new(WHOLE);
    let (a, b) = (open(1, asked.request()), open(2, asked.request()));
    let subscription = subscription();
    // Two queries, one read: the query text the service's tests ask a real query service.
    let reads = queries();
    assert_eq!(reads.len(), 1, "{reads:?}");
    assert_eq!(reads[0].1, btcrelay_client_plugin::RELAY_QUERY);
    reply(reads[0].0, psibase_client_plugin::envelope::OK, data(&relay(14, 1_700_000_000, 2)));
    for request in [a, b] {
        let item = items(request).pop().expect("an answer");
        let read = asked.read(&item.answer);
        assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
        assert_eq!(
            read["data"]["relay"],
            serde_json::json!({"ready": true, "network": "regtest", "height": 14, "time": 1_700_000_000u32, "required": 2, "paused": false, "reason": ""}),
        );
        assert_eq!(item.block, 30);
    }
    // The node says it follows; then a block the relay took a header in.
    block(subscription, 31, vec![]);
    let item = items(a).pop().expect("followed now");
    assert!(item.followed);
    block(subscription, 32, vec![said(15, 1_700_000_600, 2, "")]);
    for request in [a, b] {
        let item = items(request).pop().expect("the next answer");
        let read = asked.read(&item.answer);
        assert_eq!([&read["data"]["relay"]["height"], &read["data"]["relay"]["time"]], [15, 1_700_000_600u32]);
        assert_eq!((item.block, item.followed), (32, true));
    }
    // Stopped, and why.
    block(subscription, 33, vec![said(15, 1_700_000_600, 2, "Higher-work fork removes accepted Bitcoin state at height 12")]);
    let read = asked.read(&items(a).pop().expect("stopped").answer);
    assert_eq!(read["data"]["relay"]["paused"], true);
    assert!(read["data"]["relay"]["reason"].as_str().unwrap().starts_with("Higher-work fork"));
    assert_eq!(items(b).len(), 1);
    // Said again as it is: nothing new, nothing sent.
    block(subscription, 34, vec![said(15, 1_700_000_600, 2, "Higher-work fork removes accepted Bitcoin state at height 12")]);
    assert!(items(a).is_empty() && items(b).is_empty());
    // A third query, opened while followed: answered from what is kept.
    let c = open(3, asked.request());
    assert_eq!(asked.read(&items(c).pop().expect("at once").answer)["data"]["relay"]["height"], 15);
    assert!(queries().is_empty(), "nothing was read after the first read");
}

/// THE FAULT THIS CATCHES: an event from before the read put over what the
/// read said (the newest block would go back), or a read that was on its
/// way put over what the service said meanwhile.
#[test]
fn an_older_event_does_not_undo_a_read_and_a_read_does_not_undo_a_newer_event() {
    start("alice");
    let asked = Prepared::new("{ relay { height } }");
    let a = open(1, asked.request());
    let subscription = subscription();
    head(40);
    assert_eq!(node_answers(&relay(20, 1_700_003_000, 2)), 1);
    assert_eq!(asked.read(&items(a).pop().unwrap().answer)["data"]["relay"]["height"], 20);
    // The node now sends the events of a block before the read's.
    block(subscription, 39, vec![said(19, 1_700_002_400, 2, "")]);
    assert!(items(a).iter().all(|item| asked.read(&item.answer)["data"]["relay"]["height"] == 20));

    // A read on its way while the service says something newer.
    start("alice");
    let a = open(1, asked.request());
    let subscription = live_host::subscription();
    let reads = queries();
    assert_eq!(reads.len(), 1);
    block(subscription, 50, vec![said(25, 1_700_006_000, 2, "")]);
    // The read comes back with what was so before: it is never shown,
    // and what the service said is.
    head(49);
    reply(reads[0].0, psibase_client_plugin::envelope::OK, data(&relay(24, 1_700_005_400, 2)));
    let given = items(a);
    assert!(!given.is_empty(), "answered once the read came back");
    assert!(given.iter().all(|item| asked.read(&item.answer)["data"]["relay"]["height"] == 25));
    assert!(queries().is_empty(), "and nothing is read for it");
}

/// THE FAULTS THIS CATCHES: a relay that is not set up shown as a failure
/// (or a failure shown as "not set up"); a failed read never made again.
#[test]
fn not_set_up_is_a_state_a_refused_read_is_the_fields_failure_and_opening_anew_reads_again() {
    start("alice");
    let asked = Prepared::new(WHOLE);
    let a = open(1, asked.request());
    let subscription = subscription();
    assert_eq!(node_answers(r#""relay":null"#), 1);
    let read = asked.read(&items(a).pop().unwrap().answer);
    assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
    assert_eq!(read["data"]["relay"]["ready"], false);
    // Set up: the service says so, and the answer follows with no read.
    block(subscription, 31, vec![said(11, 1_700_000_000, 2, "")]);
    let read = asked.read(&items(a).pop().expect("set up").answer);
    assert_eq!([&read["data"]["relay"]["ready"], &read["data"]["relay"]["height"]], [&serde_json::json!(true), &serde_json::json!(11)]);
    assert!(queries().is_empty());

    start("alice");
    let a = open(1, asked.request());
    let reads = queries();
    reply(reads[0].0, ERROR, psio::to_pssz(&"the node is not answering".to_string()));
    let read = asked.read(&items(a).pop().expect("the failure").answer);
    assert_eq!(read["data"]["relay"], serde_json::Value::Null);
    assert!(read["errors"].to_string().contains("the node is not answering"), "{read}");
    assert!(queries().is_empty(), "a failed read is not made again by itself");
    // Opened anew (a view's "Try again"): read again.
    let b = open(2, asked.request());
    assert_eq!(node_answers(&relay(14, 1_700_000_000, 2)), 1);
    for request in [a, b] {
        assert_eq!(asked.read(&items(request).pop().expect("read again").answer)["data"]["relay"]["height"], 14);
    }
}

/// THE FAULTS THIS CATCHES: a visitor's plugin subscribing (the node
/// refuses a visitor), or a visitor shown for ever what was so when the
/// first query was opened; and after a lost subscription, the state kept
/// as if no event could have been missed.
#[test]
fn a_visitor_follows_nothing_and_reads_when_a_query_is_opened_and_a_lost_subscription_reads_again() {
    start("");
    let asked = Prepared::new("{ relay { height } }");
    let a = open(1, asked.request());
    assert!(subscriptions().is_empty());
    assert_eq!(node_answers(&relay(14, 1_700_000_000, 2)), 1);
    let item = items(a).pop().unwrap();
    assert!(!item.followed);
    let b = open(2, asked.request());
    assert_eq!(node_answers(&relay(16, 1_700_001_200, 2)), 1, "opened anew while not followed: read again");
    for request in [a, b] {
        assert_eq!(asked.read(&items(request).pop().unwrap().answer)["data"]["relay"]["height"], 16);
    }

    start("alice");
    let a = open(1, asked.request());
    let first = subscription();
    assert_eq!(node_answers(&relay(14, 1_700_000_000, 2)), 1);
    block(first, 31, vec![]);
    items(a);
    // The stream ends; the plugin subscribes again, and what it kept is read again once the node follows anew.
    reply(first, ERROR, psio::to_pssz(&"the connection was lost".to_string()));
    let second = subscription();
    assert!(items(a).iter().all(|item| !item.followed));
    block(second, 60, vec![]);
    head(60);
    assert_eq!(node_answers(&relay(18, 1_700_002_400, 2)), 1);
    let item = items(a).pop().expect("read again");
    assert_eq!(asked.read(&item.answer)["data"]["relay"]["height"], 18);
    assert!(item.followed);
}
