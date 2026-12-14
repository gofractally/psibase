//! `roles_members_changed`: what the plugin tells its views when the
//! service's member-change event arrives, held to event bodies packed as the
//! node sends a subscriber (event-wire) with the data `auth-multi` writes
//! (`Event::MembersChanged`: the account, then added, removed, changed, each
//! a count in one byte and that many accounts), and to the plugin's own
//! schema as the host reads it.

use auth_multi_client_plugin::api::events::MembersChanged;

/// The event's name in the roles contract.
const MEMBERS_CHANGED: &str = "roles_members_changed";
use auth_multi_client_plugin::*;
use event_wire::bytes::Writer;
use event_wire::Audience;
use psibase::AccountNumber;

fn n(text: &str) -> u64 {
    AccountNumber::from_exact(text).unwrap().value
}

/// An event's body as a subscriber is sent it, from `service`.
fn body(service: &str, index: u8, data: &[u8]) -> Vec<u8> {
    let packed = event_wire::pack(&Audience::Accounts(vec![n("alice")]), index, data);
    let (_, body) = event_wire::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    // (The node writes the emitting service into the body: its first field.)
    body[2..10].copy_from_slice(&n(service).to_le_bytes());
    assert_eq!(event_wire::unpack_body(&body).unwrap().0, n(service));
    body
}

fn changed(account: &str, added: &[&str], removed: &[&str], level: &[&str]) -> Vec<u8> {
    let mut w = Writer::new();
    w.u64(n(account));
    for list in [added, removed, level] {
        w.u8(list.len() as u8);
        for a in list {
            w.u64(n(a));
        }
    }
    w.0
}

fn told(events: &[Vec<u8>]) -> Vec<String> {
    to_tell(events, n("auth-multi"))
        .into_iter()
        .map(|e| e.account)
        .collect()
}

#[test]
fn a_member_change_is_told_once_with_the_account_whose_members_changed() {
    // alice is removed from larimerllc, dave is added: the account told is
    // larimerllc, not one of the people in the lists.
    let event = body(
        "auth-multi",
        6,
        &changed("larimerllc", &["dave"], &["alice"], &[]),
    );
    assert_eq!(told(&[event]), ["larimerllc"]);
}

#[test]
fn it_is_told_whoever_the_change_concerns() {
    // Nobody removed; only a level changed; only somebody added; a change
    // that names nobody at all: each is a change, and each is told.
    for (added, removed, level) in [
        (vec!["erin"], vec![], vec![]),
        (vec![], vec!["bob"], vec![]),
        (vec![], vec![], vec!["carol"]),
        (vec![], vec![], vec![]),
        (vec!["dave", "erin"], vec!["alice", "bob"], vec!["carol"]),
    ] {
        let event = body(
            "auth-multi",
            6,
            &changed("lholdings", &added, &removed, &level),
        );
        assert_eq!(
            told(&[event]),
            ["lholdings"],
            "{added:?} {removed:?} {level:?}"
        );
    }
}

#[test]
fn every_change_of_an_update_is_told_in_order_and_nothing_else_is() {
    let proposal = {
        let mut w = Writer::new();
        w.u64(7).u64(n("larimerllc")).u64(n("alice"));
        w.0
    };
    let events = vec![
        body("auth-multi", 0, &proposal),
        body(
            "auth-multi",
            6,
            &changed("larimerllc", &[], &["alice"], &[]),
        ),
        body("auth-multi", 2, &proposal),
        body("auth-multi", 6, &changed("lholdings", &["dave"], &[], &[])),
        body(
            "auth-multi",
            6,
            &changed("larimerllc", &["alice"], &[], &[]),
        ),
    ];
    assert_eq!(told(&events), ["larimerllc", "lholdings", "larimerllc"]);
    // The service's other events, each with a member change's bytes: none.
    for index in [0u8, 1, 2, 3, 4, 5, 7] {
        let other = body(
            "auth-multi",
            index,
            &changed("larimerllc", &[], &["alice"], &[]),
        );
        assert_eq!(told(&[other]), Vec::<String>::new(), "event {index}");
    }
}

#[test]
fn another_services_event_and_a_garbled_one_are_not_told() {
    let theirs = body(
        "union-vote",
        6,
        &changed("larimerllc", &[], &["alice"], &[]),
    );
    assert_eq!(told(&[theirs]), Vec::<String>::new());
    assert_eq!(
        told(&[body("auth-multi", 6, &[1, 2, 3])]),
        Vec::<String>::new()
    );
    assert_eq!(told(&[vec![], vec![0xff; 5]]), Vec::<String>::new());
    assert_eq!(MEMBERS_CHANGED_EVENT, 6);
}

#[test]
fn the_host_hands_a_page_the_event_by_its_contract_name_with_the_account() {
    let host = psibase_broker::reflect::Reflect::new("auth-multi", &__schema()).unwrap();
    // The event is one of the plugin's EVENTS under that exact name ...
    let (interface, _) = host
        .func(MEMBERS_CHANGED, true)
        .expect("the schema has the event");
    assert_eq!(interface, "auth-multi.events");
    assert!(host.func(MEMBERS_CHANGED, false).is_none());
    // ... and what the plugin sends for it reaches a page as this JSON.
    let sent = psio::to_pssz(&MembersChanged {
        account: "larimerllc".to_string(),
    });
    assert_eq!(
        host.event_json(MEMBERS_CHANGED, &sent),
        r#"{"event":"roles_members_changed","args":{"account":"larimerllc"}}"#
    );
    // The plugin's calls are still there beside it.
    assert!(host.func("proposals_of", false).is_some());
}
