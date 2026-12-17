//! What a page of shared accounts watches (`live`), against a played host
//! that counts what it is asked: no node and no broker.
//!
//! - The picture is filled by ONE answer of the node (the subscription's
//!   own) and then kept by the service's events: after each of them it is
//!   what a plugin that starts then reads, and nothing was read for it.
//! - A second query that is the same is answered the same, from what is
//!   held: the node is not asked.
//! - The person's own approval shows as pending at once, and no longer
//!   when the service's event of it arrives, when the chain applied it,
//!   or when the chain refused it.
//! - Not followed: every answer says so, nothing is read as time passes,
//!   and the plugin asks the host for no pause.

mod common;

use common::{body_of, fresh, sample, Host, Prepared, APP, SHARED};
use psibase_client_plugin::kind;
use serde_json::{json, Value};

const MEMBERS_CHANGED: &str = "roles_members_changed";

/// The one answer that came, as (followed, shared).
fn said(host: &mut Host, shared: &Prepared, page: u64) -> (bool, Value) {
    let item = host.item(page);
    let data = shared.read(&item.answer)["data"].clone();
    (data["followed"].as_bool().unwrap(), data["shared"].clone())
}

/// The events of the node's block are sent, the open query is answered
/// once more, and what it says is what a plugin that starts now reads.
fn step(host: &mut Host, shared: &Prepared, page: u64, what: &str, events: Vec<Vec<u8>>) -> Value {
    host.block(events);
    let (followed, held) = said(host, shared, page);
    assert!(followed, "{what}");
    assert_eq!(held, fresh(&host.node, &host.user), "{what}");
    held
}

#[test]
fn after_each_event_what_is_held_is_what_a_fresh_read_gives_and_nothing_was_read() {
    let mut host = Host::start(sample());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (followed, first) = said(&mut host, &shared, page);
    assert!(followed);
    assert_eq!(first, fresh(&host.node, "alice"));
    assert_eq!(
        first[0]["waiting"][0],
        json!({"id": 31, "proposer": "bob", "reason": "rent for May", "expires": 1_800_000_031u32,
               "control": false, "approved": ["bob"], "rejected": [], "needed": 2, "yours": true,
               "pending": false, "sends": [{"service": "tokens", "method": "credit"}]})
    );

    // Somebody else proposes: it is there whole, with the proposer's approval.
    let (laptop, events) = host.node.propose("larimerllc", "carol", "new laptop", &[("tokens", "credit"), ("invite", "send")]);
    let held = step(&mut host, &shared, page, "proposed", events);
    assert_eq!(held[0]["waiting"][1]["approved"], json!(["carol"]));
    // The person approves in their terminal: no longer theirs to approve.
    let events = host.node.approve(31, "alice");
    let held = step(&mut host, &shared, page, "approved elsewhere", events);
    assert_eq!(held[0]["waiting"][0]["approved"], json!(["bob", "alice"]));
    assert_eq!(held[0]["waiting"][0]["yours"], false);
    // A rejection that does not close it; then the same member approves after all.
    let events = host.node.reject(31, "carol");
    let held = step(&mut host, &shared, page, "rejected", events);
    assert_eq!(held[0]["waiting"][0]["rejected"], json!(["carol"]));
    let events = host.node.approve(31, "carol");
    let held = step(&mut host, &shared, page, "approved after rejecting", events);
    assert_eq!(held[0]["waiting"][0]["rejected"], json!([]));
    // An approval is taken back by rejecting.
    let events = host.node.reject(31, "bob");
    let held = step(&mut host, &shared, page, "rejected after approving", events);
    assert_eq!(held[0]["waiting"][0]["approved"], json!(["alice", "carol"]));
    // It is sent: gone.
    let events = host.node.close(31, 2, "");
    let held = step(&mut host, &shared, page, "sent", events);
    assert_eq!(held[0]["waiting"].as_array().unwrap().len(), 1);
    // A change of control needs the account's other number.
    let (control, events) = host.node.propose("larimerllc", "bob", "", &[("auth-multi", "setRecord")]);
    let held = step(&mut host, &shared, page, "a change of control proposed", events);
    assert_eq!(held[0]["waiting"][1]["needed"], 3);
    // The record changes: carol only views now, one approval is enough.
    // What she said is dropped, and Home is told who may act changed.
    host.told(MEMBERS_CHANGED);
    let events = host.node.set_record("larimerllc", &[("alice", 3), ("bob", 3), ("carol", 1), ("dave", 1)], 1, 2);
    let held = step(&mut host, &shared, page, "the record changed", events);
    assert_eq!(held[0]["needed"], 1);
    assert_eq!(held[0]["waiting"][0]["approved"], json!([]));
    assert_eq!(host.told(MEMBERS_CHANGED), 1);
    // Rejected until it can no longer pass: closed.
    let events = host.node.reject(laptop, "bob");
    step(&mut host, &shared, page, "rejected, still open", events);
    let events = host.node.reject(laptop, "alice");
    let held = step(&mut host, &shared, page, "rejected and closed", events);
    assert_eq!(held[0]["waiting"].as_array().unwrap().len(), 1);
    // Withdrawn; and another that expires.
    let events = host.node.close(control, 4, "bob");
    step(&mut host, &shared, page, "withdrawn", events);
    let (old, events) = host.node.propose("larimerllc", "alice", "too late", &[("tokens", "credit")]);
    step(&mut host, &shared, page, "proposed by the person", events);
    let events = host.node.close(old, 5, "");
    let held = step(&mut host, &shared, page, "expired", events);
    assert_eq!(held[0]["waiting"], json!([]));
    // The person is no member any more: the account is gone from their list.
    let events = host.node.set_record("larimerllc", &[("bob", 3), ("carol", 3)], 2, 2);
    let held = step(&mut host, &shared, page, "removed", events);
    assert_eq!(held, json!([]));

    // All of it from the subscription's one answer and the events after it.
    assert_eq!(
        (host.subscriptions.len(), host.reads.len(), host.queries.len(), host.pauses),
        (1, 0, 0, 0)
    );
}

#[test]
fn what_does_not_concern_what_is_held_answers_nothing_again() {
    let mut host = Host::start(sample());
    host.node.set_record("famtrust", &[("bob", 3), ("carol", 3)], 2, 2);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    // An account the person is no member of; and another service's event
    // that looks like an approval of the proposal that is held.
    let (_, mut events) = host.node.propose("famtrust", "bob", "", &[("tokens", "credit")]);
    let approval = host.node.approve(31, "carol").remove(0);
    let (_, _, data) = event_wire::unpack_body(&approval).unwrap();
    events.push(body_of("tokens", 1, data));
    host.block(events);
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn becoming_a_member_of_an_account_that_is_not_held_reads_once() {
    let mut host = Host::start(sample());
    host.node.set_record("famtrust", &[("bob", 3), ("carol", 3)], 2, 2);
    host.node.propose("famtrust", "bob", "the boat", &[("tokens", "credit")]);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (_, first) = said(&mut host, &shared, page);
    assert_eq!(first.as_array().unwrap().len(), 1);
    // The open proposals of that account are in no event: read, once.
    let events = host.node.set_record("famtrust", &[("alice", 3), ("bob", 3), ("carol", 3)], 2, 2);
    let held = step(&mut host, &shared, page, "added", events);
    assert_eq!(held[0]["account"], "famtrust");
    assert_eq!(held[0]["waiting"][0]["reason"], "the boat");
    assert_eq!(host.reads.len(), 1);
    // From then on its events are put into what is held, as the others'.
    let events = host.node.approve(32, "carol");
    step(&mut host, &shared, page, "approved in the new account", events);
    assert_eq!((host.reads.len(), host.subscriptions.len()), (1, 1));
}

#[test]
fn the_same_query_asked_again_is_answered_the_same_and_the_node_is_not_asked() {
    let mut host = Host::start(sample());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let first = host.item(page);
    let asked = (host.subscriptions.len(), host.reads.len(), host.queries.len());
    assert_eq!(asked, (1, 0, 0));
    // (The node has more by now; it is not asked, so this is not in the answer.)
    host.node.propose("larimerllc", "carol", "not said yet", &[("tokens", "credit")]);
    let other = host.open(shared.request());
    assert_eq!(host.item(other), first);
    assert_eq!(
        (host.subscriptions.len(), host.reads.len(), host.queries.len()),
        asked
    );
    assert!(host.items(page).is_empty());
}

#[test]
fn the_persons_approval_is_pending_until_the_services_event_of_it_arrives() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    let request = host.approve(31);
    let item = host.item(page);
    assert!(item.pending);
    let waiting = shared.read(&item.answer)["data"]["shared"][0]["waiting"][0].clone();
    assert_eq!((&waiting["pending"], &waiting["yours"], &waiting["approved"]), (&json!(true), &json!(true), &json!(["bob"])));
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0][0].method, "approve");
    // The chain's word comes as the service's event, before the transaction's outcome.
    let events = host.node.approve(31, "alice");
    host.block(events);
    let item = host.item(page);
    assert!(!item.pending);
    let held = shared.read(&item.answer)["data"]["shared"].clone();
    assert_eq!(held[0]["waiting"][0]["pending"], false);
    assert_eq!(held[0]["waiting"][0]["approved"], json!(["bob", "alice"]));
    assert_eq!(held, fresh(&host.node, "alice"));
    // They take it back in their terminal: it is theirs to approve again,
    // and nothing of the approval given here shows any more.
    let events = host.node.reject(31, "alice");
    host.block(events);
    let item = host.item(page);
    assert!(!item.pending);
    let held = shared.read(&item.answer)["data"]["shared"].clone();
    assert_eq!(held[0]["waiting"][0]["pending"], false);
    assert_eq!(held[0]["waiting"][0]["yours"], true);
    assert_eq!(held, fresh(&host.node, "alice"));
    // The outcome of the transaction, when it comes, changes nothing more.
    host.applied();
    assert!(host.items(page).is_empty());
    assert!(host.reply(request).unwrap().is_ok());
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn the_persons_approval_is_no_longer_pending_when_the_chain_refuses_it() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let before = host.item(page);
    let request = host.approve(31);
    assert!(host.item(page).pending);
    host.refused("it has expired");
    let item = host.item(page);
    assert_eq!(item, before);
    assert!(!item.pending);
    assert!(host.reply(request).unwrap().unwrap_err().contains("it has expired"));
    assert_eq!((host.reads.len(), host.queries.len()), (0, 0));
}

#[test]
fn an_approval_the_chain_applied_is_held_before_the_services_event_comes() {
    let mut host = Host::start(sample());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    let request = host.approve(31);
    assert!(host.reply(request).unwrap().is_ok());
    let last = host.items(page).pop().unwrap();
    assert!(!last.pending);
    let held = shared.read(&last.answer)["data"]["shared"].clone();
    assert_eq!(held[0]["waiting"][0]["approved"], json!(["bob", "alice"]));
    assert_eq!(held[0]["waiting"][0]["yours"], false);
    // The node has it in the same block; its event changes nothing more.
    host.node.block -= 1;
    let events = host.node.approve(31, "alice");
    assert_eq!(held, fresh(&host.node, "alice"));
    host.block(events);
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn not_followed_every_answer_says_so_and_nothing_is_read_as_time_passes() {
    let mut host = Host::start_with(sample(), "alice", true);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    // The subscription's answer is the read: nothing else is asked meanwhile.
    assert!(host.items(page).is_empty());
    assert_eq!((host.subscriptions.len(), host.reads.len()), (1, 0));
    // The node is full: it answers the query and ends the subscription.
    host.answer_subscription();
    let (followed, held) = said(&mut host, &shared, page);
    assert!(followed);
    assert_eq!(held, fresh(&host.node, "alice"));
    host.end_subscription(kind::NO_PLACE);
    let (followed, same) = said(&mut host, &shared, page);
    assert!(!followed);
    assert_eq!(same, held);
    // Subscribed again at once, with no pause of the plugin's own.
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    // What changes meanwhile is not read: the answer stays as it was.
    host.node.propose("larimerllc", "carol", "meanwhile", &[("tokens", "credit")]);
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 0);
    // The next subscription is answered and its events come: followed, as the node has it.
    host.answer_subscription();
    host.node.block += 1;
    host.block(vec![]);
    let (followed, held) = host
        .items(page)
        .last()
        .map(|item| {
            let data = shared.read(&item.answer)["data"].clone();
            (data["followed"].as_bool().unwrap(), data["shared"].clone())
        })
        .unwrap();
    assert!(followed);
    assert_eq!(held, fresh(&host.node, "alice"));
    assert_eq!(held[0]["waiting"][1]["reason"], "meanwhile");
    assert_eq!((host.subscriptions.len(), host.reads.len(), host.pauses), (2, 0, 0));
}

#[test]
fn a_subscription_that_ends_having_said_nothing_is_not_asked_for_in_a_loop() {
    let mut host = Host::start_with(sample(), "alice", true);
    host.end_subscription(kind::LOST);
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));
    // A query that is opened reads for itself, says it is not followed
    // yet, and has the events asked for again.
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    assert_eq!(host.subscriptions.len(), 2);
    host.answer_subscription();
    let (_, held) = said(&mut host, &shared, page);
    assert_eq!(held, fresh(&host.node, "alice"));
    assert_eq!((host.reads.len(), host.pauses), (0, 0));
}

#[test]
fn a_live_query_is_for_the_apps_own_view() {
    let mut host = Host::start(sample());
    let shared = Prepared::new(SHARED);
    for (origin, from) in [("tokens", "tokens/view"), (APP, "tokens"), ("tokens", "tokens")] {
        let request = host.send(origin, from, "live", psio::to_pssz(&(shared.request(),)));
        let refusal = host.reply(request).expect("a refusal").unwrap_err();
        assert!(refusal.contains("own page"), "{origin} {from}: {refusal}");
        assert!(host.items(request).is_empty());
    }
    assert_eq!((host.subscriptions.len(), host.reads.len()), (1, 0));
}
