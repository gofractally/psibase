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

use common::{body_of, fresh, fresh_all, sample, Host, Prepared, APP, SHARED};
use psibase_client_plugin::{kind, method};
use serde_json::{json, Value};

const MEMBERS_CHANGED: &str = "roles_members_changed";

/// The one answer that came, as (followed, shared).
fn said(host: &mut Host, shared: &Prepared, page: u64) -> (bool, Value) {
    let item = host.item(page);
    let data = shared.read(&item.answer)["data"].clone();
    (item.followed, data["shared"].clone())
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
               "pending": false, "sends": [{"service": "tokens", "method": "credit"}],
               "ready": false, "sendable": false})
    );

    // Somebody else proposes: it is there whole, with the proposer's approval.
    let (laptop, events) = host.node.propose(
        "larimerllc",
        "carol",
        "new laptop",
        &[("tokens", "credit"), ("invite", "send")],
    );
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
    let (control, events) =
        host.node
            .propose("larimerllc", "bob", "", &[("auth-multi", "setRecord")]);
    let held = step(
        &mut host,
        &shared,
        page,
        "a change of control proposed",
        events,
    );
    assert_eq!(held[0]["waiting"][1]["needed"], 3);
    // The record changes: carol only views now, one approval is enough.
    // What she said is dropped, and Home is told who may act changed.
    host.told(MEMBERS_CHANGED);
    let events = host.node.set_record(
        "larimerllc",
        &[("alice", 3), ("bob", 3), ("carol", 1), ("dave", 1)],
        1,
        2,
    );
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
    let (old, events) =
        host.node
            .propose("larimerllc", "alice", "too late", &[("tokens", "credit")]);
    step(&mut host, &shared, page, "proposed by the person", events);
    let events = host.node.close(old, 5, "");
    let held = step(&mut host, &shared, page, "expired", events);
    assert_eq!(held[0]["waiting"], json!([]));
    // The person is no member any more: the account is gone from their list.
    let events = host
        .node
        .set_record("larimerllc", &[("bob", 3), ("carol", 3)], 2, 2);
    let held = step(&mut host, &shared, page, "removed", events);
    assert_eq!(held, json!([]));

    // All of it from the subscription's one answer and the events after it.
    assert_eq!(
        (
            host.subscriptions.len(),
            host.reads.len(),
            host.queries.len(),
            host.pauses
        ),
        (1, 0, 0, 0)
    );
}

/// The one answer that came, whole: `{ shared, invites, creating }` and whether it is pending.
fn all(host: &mut Host, shared: &Prepared, page: u64) -> (Value, bool) {
    let item = host.item(page);
    let data = shared.read(&item.answer)["data"].clone();
    (
        json!({ "shared": data["shared"], "invites": data["invites"], "creating": data["creating"] }),
        item.pending,
    )
}

/// As [`step`], over everything the page watches.
fn step_all(
    host: &mut Host,
    shared: &Prepared,
    page: u64,
    what: &str,
    events: Vec<Vec<u8>>,
) -> Value {
    host.block(events);
    let (held, pending) = all(host, shared, page);
    assert!(!pending, "{what}");
    assert_eq!(held, fresh_all(&host.node, &host.user), "{what}");
    held
}

/// erin is invited to larimerllc by alice.
fn invited_to_erin() -> common::Node {
    let mut node = sample();
    node.invite_members("larimerllc", &[("erin", 3)], "alice");
    node
}

#[test]
fn an_invite_made_to_the_person_is_no_shared_account_of_theirs_until_they_accept() {
    // erin is no member of anything; the node tells her only what she is a reader of.
    let mut node = sample();
    node.reader = "erin".into();
    let mut host = Host::start_with(node, "erin", false);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    assert_eq!(first, json!({"shared": [], "invites": [], "creating": []}));
    // Invited: it is among her invites, with who is in and what
    // it needs; her shared accounts are as they were.
    let events = host
        .node
        .invite_members("larimerllc", &[("erin", 3)], "alice");
    let held = step_all(&mut host, &shared, page, "invited", events);
    assert_eq!(held["shared"], json!([]));
    assert_eq!(
        held["invites"],
        json!([{"account": "larimerllc", "by": "alice", "level": 3, "needed": 2, "wanted": 2,
                "people": [{"account": "alice", "level": 3}, {"account": "bob", "level": 3},
                           {"account": "carol", "level": 3}, {"account": "dave", "level": 1}],
                "accepting": false, "declining": false}])
    );
    // The record changes meanwhile: she is told the members again, and nothing else of the account.
    let events = host
        .node
        .set_record("larimerllc", &[("alice", 3), ("bob", 3)], 1, 2);
    let held = step_all(
        &mut host,
        &shared,
        page,
        "the record changed while invited",
        events,
    );
    assert_eq!(held["invites"][0]["people"].as_array().unwrap().len(), 2);
    assert_eq!(held["invites"][0]["needed"], 1);
    assert_eq!(held["shared"], json!([]));
    // She accepts in her terminal: a member now, read once (its proposals are in no event).
    let events = host.node.accept_invite("larimerllc", "erin");
    let held = step_all(&mut host, &shared, page, "accepted", events);
    assert_eq!(held["invites"], json!([]));
    assert_eq!(held["shared"][0]["account"], "larimerllc");
    assert_eq!(held["shared"][0]["people"].as_array().unwrap().len(), 3);
    assert_eq!((host.reads.len(), host.subscriptions.len()), (1, 1));
}

#[test]
fn an_invite_that_is_withdrawn_or_declined_is_held_no_more() {
    let mut node = sample();
    node.reader = "erin".into();
    node.set_record("famtrust", &[("bob", 3), ("carol", 3)], 2, 2);
    node.invite_members("larimerllc", &[("erin", 3)], "alice");
    node.invite_members("famtrust", &[("erin", 1)], "bob");
    let mut host = Host::start_with(node, "erin", false);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    assert_eq!(first["invites"].as_array().unwrap().len(), 2);
    let events = host.node.end_invite("famtrust", "erin", 3);
    let held = step_all(&mut host, &shared, page, "withdrawn", events);
    assert_eq!(held["invites"].as_array().unwrap().len(), 1);
    let events = host.node.end_invite("larimerllc", "erin", 2);
    let held = step_all(&mut host, &shared, page, "declined elsewhere", events);
    assert_eq!(held, json!({"shared": [], "invites": [], "creating": []}));
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn a_member_sees_who_was_invited_until_the_invite_ends() {
    let mut host = Host::start(invited_to_erin());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (first, _) = all(&mut host, &shared, page);
    assert_eq!(
        first["shared"][0]["invited"],
        json!([{"account": "erin", "level": 3, "by": "alice"}])
    );
    // Erin is not among the people, and counts for nothing.
    assert_eq!(first["shared"][0]["people"].as_array().unwrap().len(), 4);
    let events = host
        .node
        .invite_members("larimerllc", &[("frank", 1)], "bob");
    let held = step_all(&mut host, &shared, page, "another invited", events);
    assert_eq!(held["shared"][0]["invited"].as_array().unwrap().len(), 2);
    let events = host.node.end_invite("larimerllc", "frank", 2);
    step_all(&mut host, &shared, page, "one declined", events);
    let events = host.node.accept_invite("larimerllc", "erin");
    let held = step_all(&mut host, &shared, page, "one accepted", events);
    assert_eq!(held["shared"][0]["invited"], json!([]));
    assert_eq!(held["shared"][0]["people"].as_array().unwrap().len(), 5);
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 1));
}

#[test]
fn several_invited_at_once_are_each_held_by_a_member() {
    // A member watches: one action of the account invites two.
    let mut host = Host::start(sample());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    all(&mut host, &shared, page);
    let events = host
        .node
        .invite_members("larimerllc", &[("erin", 3), ("frank", 1)], "bob");
    assert_eq!(events.len(), 2);
    let held = step_all(&mut host, &shared, page, "two invited", events);
    assert_eq!(
        held["shared"][0]["invited"],
        json!([{"account": "erin", "level": 3, "by": "bob"}, {"account": "frank", "level": 1, "by": "bob"}])
    );
    assert_eq!(held["shared"][0]["people"].as_array().unwrap().len(), 4);
    assert_eq!(held["invites"], json!([]));
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn one_of_several_invited_at_once_is_told_only_their_own_invite() {
    let shared = Prepared::new(SHARED);
    let mut node = sample();
    node.reader = "erin".into();
    let mut host = Host::start_with(node, "erin", false);
    let page = host.open(shared.request());
    all(&mut host, &shared, page);
    let events = host
        .node
        .invite_members("larimerllc", &[("erin", 3), ("frank", 1)], "bob");
    assert_eq!(events.len(), 1);
    let held = step_all(&mut host, &shared, page, "invited with another", events);
    assert_eq!(held["shared"], json!([]));
    assert_eq!(held["invites"].as_array().unwrap().len(), 1);
    assert_eq!(
        (
            &held["invites"][0]["account"],
            &held["invites"][0]["by"],
            &held["invites"][0]["level"]
        ),
        (&json!("larimerllc"), &json!("bob"), &json!(3))
    );
}

#[test]
fn the_persons_answer_to_an_invite_is_pending_until_the_chain_says() {
    let mut node = sample();
    node.reader = "erin".into();
    node.invite_members("larimerllc", &[("erin", 3)], "alice");
    let mut host = Host::start_with(node, "erin", false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (before, _) = all(&mut host, &shared, page);
    // Accepting: shown at once, and still no shared account of hers.
    let request = host.answer_invite("larimerllc", true);
    let (held, pending) = all(&mut host, &shared, page);
    assert!(pending);
    assert_eq!(
        (
            &held["invites"][0]["accepting"],
            &held["invites"][0]["declining"]
        ),
        (&json!(true), &json!(false))
    );
    assert_eq!(held["shared"], json!([]));
    assert_eq!(host.submitted[0][0].method, method!("acceptInvite"));
    // Refused: as it was.
    host.refused("no such invite");
    assert_eq!(all(&mut host, &shared, page), (before.clone(), false));
    assert!(host
        .reply(request)
        .unwrap()
        .unwrap_err()
        .contains("no such invite"));
    // Declining, and the chain applies it before its event comes: held no more, nothing read.
    let request = host.answer_invite("larimerllc", false);
    let (held, pending) = all(&mut host, &shared, page);
    assert!(pending && held["invites"][0]["declining"] == true);
    host.node.end_invite("larimerllc", "erin", 2);
    host.node.block -= 1;
    host.applied();
    assert!(host.reply(request).unwrap().is_ok());
    let (held, pending) = all(&mut host, &shared, page);
    assert!(!pending);
    assert_eq!(held, fresh_all(&host.node, "erin"));
    assert_eq!(held["invites"], json!([]));
    assert_eq!(host.reads.len(), 0);
}

#[test]
fn accepting_here_makes_the_account_the_persons_once_the_chain_applied_it() {
    let mut node = sample();
    node.reader = "erin".into();
    node.invite_members("larimerllc", &[("erin", 3)], "alice");
    let mut host = Host::start_with(node, "erin", false);
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    all(&mut host, &shared, page);
    let request = host.answer_invite("larimerllc", true);
    assert!(all(&mut host, &shared, page).1);
    // The chain has it; the transaction's outcome comes before the events.
    host.node.accept_invite("larimerllc", "erin");
    host.node.block -= 1;
    host.applied();
    assert!(host.reply(request).unwrap().is_ok());
    let last = host.items(page).pop().unwrap();
    assert!(!last.pending);
    let data = shared.read(&last.answer)["data"].clone();
    assert_eq!(data["invites"], json!([]));
    assert_eq!(data["shared"], fresh(&host.node, "erin"));
    assert_eq!(data["shared"][0]["waiting"][0]["reason"], "rent for May");
    assert_eq!(host.reads.len(), 1);
}

#[test]
fn an_account_being_made_shows_as_that_until_the_chain_says() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (before, _) = all(&mut host, &shared, page);
    let request = host.create("teamone1", 2, 2, &[("bob", "approve"), ("dave", "view")]);
    let (held, pending) = all(&mut host, &shared, page);
    assert!(pending);
    assert_eq!(held["creating"], json!(["teamone1"]));
    assert_eq!(held["shared"], before["shared"]);
    assert_eq!(host.submitted[0][0].method, method!("newAccount"));
    assert_eq!(
        psio::from_pssz::<(
            psibase::AccountNumber,
            u8,
            u8,
            Vec<auth_multi_client_plugin::PackedInvited>
        )>(&host.submitted[0][0].data)
        .map(|(name, needed, control, invited)| (name.to_string(), needed, control, invited.len())),
        Ok(("teamone1".to_string(), 2, 2, 2))
    );
    // Refused (the name is taken): as it was.
    host.refused("account already exists");
    assert_eq!(all(&mut host, &shared, page), (before, false));
    assert!(host.reply(request).unwrap().is_err());
    // Made: hers alone, 1 of 1, with the two invited; read once.
    let request = host.create("teamone1", 2, 2, &[("bob", "approve"), ("dave", "view")]);
    host.item(page);
    host.node
        .new_account("teamone1", "alice", 2, 2, &[("bob", 3), ("dave", 1)]);
    host.node.block -= 1;
    host.applied();
    assert!(host.reply(request).unwrap().is_ok());
    let last = host.items(page).pop().unwrap();
    assert!(!last.pending);
    let data = shared.read(&last.answer)["data"].clone();
    assert_eq!(data["creating"], json!([]));
    let team = &data["shared"][1];
    assert_eq!(
        (&team["account"], &team["needed"]),
        (&json!("teamone1"), &json!(1))
    );
    assert_eq!(team["people"], json!([{"account": "alice", "level": 3}]));
    assert_eq!(team["invited"].as_array().unwrap().len(), 2);
    assert_eq!(host.reads.len(), 1);
    // Bob accepts: two approvers, so it needs the 2 that were asked.
    let events = host.node.accept_invite("teamone1", "bob");
    let held = step_all(&mut host, &shared, page, "the invited accepted", events);
    assert_eq!(held["shared"][1]["needed"], 2);
    assert_eq!(host.reads.len(), 1);
}

/// A SHARED ACCOUNT OF THE MAKER ALONE, 1 OF 1 ("why can't it be 1 of 1?"). It can. With nobody invited the
/// maker is the one who may approve: the service's `newAccount` is handed the name, 1 for a send, 1 for a change
/// of control and NOBODY invited, in one transaction of one action; made, the account is hers alone at 1 of 1.
#[test]
fn a_shared_account_of_the_maker_alone_is_sent_as_one_of_one() {
    let mut host = Host::start(sample());
    host.hold_transactions = true;
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    let request = host.create("teamone1", 1, 1, &[]);
    let (held, pending) = all(&mut host, &shared, page);
    assert!(pending);
    assert_eq!(held["creating"], json!(["teamone1"]));
    assert_eq!(host.submitted.len(), 1, "one transaction");
    assert_eq!(host.submitted[0].len(), 1, "of one action");
    assert_eq!(host.submitted[0][0].method, method!("newAccount"));
    assert_eq!(
        psio::from_pssz::<(
            psibase::AccountNumber,
            u8,
            u8,
            Vec<auth_multi_client_plugin::PackedInvited>
        )>(&host.submitted[0][0].data),
        Ok((
            psibase::AccountNumber::from_exact("teamone1").unwrap(),
            1,
            1,
            vec![]
        ))
    );
    // Made: hers alone, 1 of 1, nobody invited.
    host.node.new_account("teamone1", "alice", 1, 1, &[]);
    host.node.block -= 1;
    host.applied();
    assert!(host.reply(request).unwrap().is_ok());
    let last = host.items(page).pop().unwrap();
    assert!(!last.pending);
    let data = shared.read(&last.answer)["data"].clone();
    assert_eq!(data["creating"], json!([]));
    let team = &data["shared"][1];
    assert_eq!(
        (&team["account"], &team["needed"], &team["control"]),
        (&json!("teamone1"), &json!(1), &json!(1))
    );
    assert_eq!(team["people"], json!([{"account": "alice", "level": 3}]));
    assert_eq!(team["invited"], json!([]));
    // And only that: alone, the maker cannot be asked for two.
    let request = host.create("teamtwo2", 2, 2, &[]);
    assert!(host.reply(request).unwrap().is_err());
    assert_eq!(host.submitted.len(), 1);
}

#[test]
fn an_account_that_cannot_be_made_is_not_sent() {
    let mut host = Host::start(sample());
    for (needed, control, invited) in [
        (2u8, 2u8, vec![("dave", "view")]),
        (1, 1, vec![("alice", "approve")]),
        (1, 1, vec![("bob", "approve"), ("bob", "view")]),
        (0, 1, vec![("bob", "approve")]),
    ] {
        let request = host.create("teamone1", needed, control, &invited);
        assert!(
            host.reply(request).unwrap().is_err(),
            "{needed} {control} {invited:?}"
        );
    }
    // A name the rule does not allow: too short, reserved, ending in a hyphen.
    for name in ["team", "x-teamone", "teamone-"] {
        let request = host.create(name, 1, 1, &[("bob", "approve")]);
        assert!(host.reply(request).unwrap().is_err(), "{name}");
    }
    assert!(host.submitted.is_empty());
}

#[test]
fn what_does_not_concern_what_is_held_answers_nothing_again() {
    let mut host = Host::start(sample());
    host.node
        .set_record("famtrust", &[("bob", 3), ("carol", 3)], 2, 2);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    host.item(page);
    // An account the person is no member of; and another service's event
    // that looks like an approval of the proposal that is held.
    let (_, mut events) = host
        .node
        .propose("famtrust", "bob", "", &[("tokens", "credit")]);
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
    host.node
        .set_record("famtrust", &[("bob", 3), ("carol", 3)], 2, 2);
    host.node
        .propose("famtrust", "bob", "the boat", &[("tokens", "credit")]);
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let (_, first) = said(&mut host, &shared, page);
    assert_eq!(first.as_array().unwrap().len(), 1);
    // Invited: no member yet, and nothing of the account is read.
    let events = host.node.invite_members("famtrust", &[("alice", 3)], "bob");
    let held = step(&mut host, &shared, page, "invited", events);
    assert_eq!(held.as_array().unwrap().len(), 1);
    assert_eq!(host.reads.len(), 0);
    // They accept (in their terminal). The open proposals of that account
    // are in no event: read, once.
    let events = host.node.accept_invite("famtrust", "alice");
    let held = step(&mut host, &shared, page, "added", events);
    assert_eq!(held[0]["account"], "famtrust");
    assert_eq!(held[0]["waiting"][0]["reason"], "the boat");
    assert_eq!(host.reads.len(), 1);
    // From then on its events are put into what is held, as the others'.
    let events = host.node.approve(32, "carol");
    step(
        &mut host,
        &shared,
        page,
        "approved in the new account",
        events,
    );
    assert_eq!((host.reads.len(), host.subscriptions.len()), (1, 1));
}

#[test]
fn the_same_query_asked_again_is_answered_the_same_and_the_node_is_not_asked() {
    let mut host = Host::start(sample());
    let shared = Prepared::new(SHARED);
    let page = host.open(shared.request());
    let first = host.item(page);
    let asked = (
        host.subscriptions.len(),
        host.reads.len(),
        host.queries.len(),
    );
    assert_eq!(asked, (1, 0, 0));
    // (The node has more by now; it is not asked, so this is not in the answer.)
    host.node.propose(
        "larimerllc",
        "carol",
        "not said yet",
        &[("tokens", "credit")],
    );
    let other = host.open(shared.request());
    assert_eq!(host.item(other), first);
    assert_eq!(
        (
            host.subscriptions.len(),
            host.reads.len(),
            host.queries.len()
        ),
        asked
    );
    assert!(host.items(page).is_empty());
}

/// Of the first account `user` shares, its open proposal number `at`:
/// (ready, sendable, yours), as a plugin that starts now says them.
fn stands(node: &common::Node, user: &str, at: usize) -> (Value, Value, Value) {
    let waiting = fresh(node, user)[0]["waiting"][at].clone();
    (
        waiting["ready"].clone(),
        waiting["sendable"].clone(),
        waiting["yours"].clone(),
    )
}

#[test]
fn what_has_its_approvals_is_ready_and_is_to_send_for_who_may_propose_or_approve() {
    let mut node = sample();
    // alice, bob and carol approve and dave may only view (the sample);
    // erin is invited to propose, and accepts. Two approvals to send,
    // three to change who controls it.
    node.invite_members("larimerllc", &[("erin", 2)], "bob");
    node.accept_invite("larimerllc", "erin");
    // Proposal 31 is bob's, with his approval: one of the two it needs.
    // Ready for nobody; alice's to approve.
    assert_eq!(
        stands(&node, "alice", 0),
        (json!(false), json!(false), json!(true))
    );
    assert_eq!(
        stands(&node, "erin", 0),
        (json!(false), json!(false), json!(false))
    );
    // Carol approves: it has the two. READY, as everybody in the account
    // is told; to SEND for who may approve (alice, who has not approved it
    // and still may; bob, who has) and for who may propose (erin) ...
    node.approve(31, "carol");
    assert_eq!(
        stands(&node, "alice", 0),
        (json!(true), json!(true), json!(true))
    );
    assert_eq!(
        stands(&node, "bob", 0),
        (json!(true), json!(true), json!(false))
    );
    assert_eq!(
        stands(&node, "erin", 0),
        (json!(true), json!(true), json!(false))
    );
    // ... and not for who may only view.
    assert_eq!(
        stands(&node, "dave", 0),
        (json!(true), json!(false), json!(false))
    );
    // A change of who controls the account needs its other number, three:
    // with two it is not ready, with the third it is.
    let (control, _) = node.propose("larimerllc", "bob", "", &[("auth-multi", "setRecord")]);
    node.approve(control, "alice");
    assert_eq!(
        stands(&node, "carol", 1),
        (json!(false), json!(false), json!(true))
    );
    node.approve(control, "carol");
    assert_eq!(
        stands(&node, "carol", 1),
        (json!(true), json!(true), json!(false))
    );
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
    assert_eq!(
        (&waiting["pending"], &waiting["yours"], &waiting["approved"]),
        (&json!(true), &json!(true), &json!(["bob"]))
    );
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0][0].method, method!("approve"));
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
    assert!(host
        .reply(request)
        .unwrap()
        .unwrap_err()
        .contains("it has expired"));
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
    host.node
        .propose("larimerllc", "carol", "meanwhile", &[("tokens", "credit")]);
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
            (item.followed, data["shared"].clone())
        })
        .unwrap();
    assert!(followed);
    assert_eq!(held, fresh(&host.node, "alice"));
    assert_eq!(held[0]["waiting"][1]["reason"], "meanwhile");
    assert_eq!(
        (host.subscriptions.len(), host.reads.len(), host.pauses),
        (2, 0, 0)
    );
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
    for (origin, from) in [
        ("tokens", "tokens/view"),
        (APP, "tokens"),
        ("tokens", "tokens"),
    ] {
        let request = host.send(origin, from, "live", psio::to_pssz(&(shared.request(),)));
        let refusal = host.reply(request).expect("a refusal").unwrap_err();
        assert!(refusal.contains("own page"), "{origin} {from}: {refusal}");
        assert!(host.items(request).is_empty());
    }
    assert_eq!((host.subscriptions.len(), host.reads.len()), (1, 0));
}
