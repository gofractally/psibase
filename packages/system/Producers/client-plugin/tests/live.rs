//! A LIVE QUERY is answered when it is opened and again when what the
//! plugin holds changed, with nothing asked of the node; it says the
//! block it is as of and that the node sends the plugin its events. And
//! WHAT ENDS THE PICTURE: from then on every query is the service's,
//! whole, until the subscription is answered again.

mod common;

use common::*;
use producers_core::{Change, YES};
use psibase_client_plugin::kind;

/// THE FAULTS THIS CATCHES: a live query that is answered once and never
/// again (nothing says that the picture changed); one that is answered
/// by asking the node.
#[test]
fn a_live_query_is_answered_again_when_the_picture_changed() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let decisions = Prepared::new(DECISIONS);
    let watching = host.watch(&decisions);
    let first = host.item(watching);
    assert_eq!(first.answer, host.service_says(&decisions.request));
    assert_eq!(first.block, host.block);
    assert!(first.followed, "the node sends the plugin its events");
    assert!(!first.pending, "nothing is shown ahead of the chain");

    // A block with nothing of the service in it: nothing is said.
    host.next_block(vec![]);
    assert!(host.items(watching).is_empty());

    // bob opens a decision: the answer, again, as of that block.
    let change = Change::MaxBlockSize(2 << 20);
    let event = said(host.opens(7, &change, "bob"));
    let block = host.next_block(vec![event]);
    let next = host.item(watching);
    assert_eq!(next.answer, host.service_says(&decisions.request));
    assert_eq!(
        decisions.read(&next.answer)["data"]["decisions"][0]["id"],
        7
    );
    assert_eq!(next.block, block);
    assert_ne!(next.answer, first.answer);

    // carol votes.
    let event = said(host.votes(7, "carol", YES));
    host.next_block(vec![event]);
    let next = host.item(watching);
    assert_eq!(next.answer, host.service_says(&decisions.request));

    // The asker lets go: nothing more is said to it.
    host.withdraw(watching);
    let event = said(host.votes(7, "alice", YES));
    host.next_block(vec![event]);
    assert!(host.items(watching).is_empty());
    assert_eq!(host.ended(watching), None);
    assert!(host.read_since().is_empty(), "the node was asked nothing");
}

/// An event this build has no name for: the picture cannot be kept by
/// it. Nothing is answered from memory from then on (every query goes to
/// the service whole), a live query says that it is not followed, and
/// the subscription is left as it is.
///
/// THE FAULT THIS CATCHES: an event that is not understood passed over,
/// and what is held answered as if nothing had changed.
#[test]
fn an_event_the_plugin_does_not_know_ends_the_picture() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let network = Prepared::new(NETWORK);
    host.held(&network);
    let watching = host.watch(&network);
    assert!(host.item(watching).followed);

    // The 41st event of the service, which this build does not declare.
    let unknown = body(SERVICE, UI | (1 << 40), &[1, 2, 3]);
    host.next_block(vec![unknown]);
    let answer = host.ask(&network).unwrap();
    assert_eq!(answer, host.service_says(&network.request));
    // (Once for the live query, answered again; once for the one read.)
    let asked = host.read_since();
    assert!(
        !asked.is_empty() && asked.iter().all(|read| *read == now(&network.request)),
        "{asked:?}"
    );
    let item = host.item(watching);
    assert!(!item.followed);
    assert_eq!(item.answer, host.service_says(&network.request));
    assert_eq!(host.subscriptions.len(), 1, "the subscription is left");
}

/// The subscription ends (the connection was lost): it is made again at
/// once, with no pause; until it is answered every query is the
/// service's; then the picture is the service's state as it is now,
/// whatever happened in between.
///
/// THE FAULT THIS CATCHES: what was held before the break answered after
/// it, with the events of the break missing.
#[test]
fn a_subscription_that_ends_is_made_again_and_the_picture_read_anew() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let (network, decisions) = (Prepared::new(NETWORK), Prepared::new(DECISIONS));
    host.held(&decisions);

    host.hold_subscriptions = true;
    host.end_subscription(kind::LOST);
    assert_eq!(host.subscriptions.len(), 2, "made again at once");
    assert_eq!(host.subscriptions[1].1, whole_request());
    assert!(host.other.is_empty(), "no timer: {:?}", host.other);

    // Not answered yet: the query is the service's.
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [now(&network.request)]);
    assert_eq!(answer, host.service_says(&network.request));

    // Meanwhile bob opened a decision, of which the plugin was sent nothing.
    let change = Change::MaxBlockSize(2 << 20);
    host.opens(7, &change, "bob");
    host.block += 5;
    host.answer_subscription();
    let open = host.held(&decisions);
    assert_eq!(open["data"]["decisions"][0]["id"], 7);
    host.held(&network);
}

/// A read the keeper needs fails: the picture cannot be kept. The
/// subscription is given up and made again at once, and nothing of what
/// was held is answered until it is read anew.
#[test]
fn a_read_that_fails_ends_the_subscription() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let candidates = Prepared::new(CANDIDATES);
    host.says(
        &candidate_request("erin"),
        Says::Fails("host: the node cannot be reached".to_string()),
    );
    host.hold_subscriptions = true;
    let event = said(host.registers("erin", 9, "erin.example:8080"));
    host.next_block(vec![event]);
    assert_eq!(host.subscriptions.len(), 2, "made again at once");
    host.read_since();
    let answer = host.ask(&candidates).unwrap();
    assert_eq!(host.read_since(), [now(&candidates.request)]);
    assert_eq!(answer, host.service_says(&candidates.request));

    host.answer_subscription();
    let page = host.held(&candidates);
    of(&page["data"]["candidates"]["candidates"], "erin");
}

/// More candidates than one page of the service: they are not held by
/// halves. Nothing is held, and every query is the service's.
#[test]
fn more_candidates_than_a_page_are_not_held() {
    // A hundred: held.
    let mut state = chain_as("alice");
    for n in 0..96 {
        let name = format!("c{n}");
        state
            .candidates
            .candidates
            .push(candidate(&name, 50, false));
    }
    let mut host = Host::start_as("alice", state);
    let (candidates, network) = (Prepared::new(CANDIDATES), Prepared::new(NETWORK));
    let page = host.held(&candidates);
    assert_eq!(
        page["data"]["candidates"]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        100
    );

    // One more registers: the service now answers a first page of a
    // hundred and the place the next begins. Nothing is held.
    let event = said(host.registers("erin", 9, "erin.example:8080"));
    host.next_block(vec![event]);
    host.read_since();
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [now(&network.request)]);
    assert_eq!(answer, host.service_says(&network.request));
    let answer = host.ask(&candidates).unwrap();
    assert_eq!(host.read_since(), [now(&candidates.request)]);
    let page = candidates.read(&answer);
    assert!(page["data"]["candidates"]["next"].is_string());

    // Read anew with a hundred and one: not held either.
    host.hold_subscriptions = true;
    host.end_subscription(kind::LOST);
    host.answer_subscription();
    host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [now(&network.request)]);
}
