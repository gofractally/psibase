//! `roles_members_changed`: what the plugin tells its views when the
//! service's member-change event arrives, held to event bodies packed as
//! the node sends a subscriber (event-wire) with the data `union-vote`
//! writes (`union_vote::events::MembersChanged`, packed pssz: the union's
//! account; the service's chain test holds what it emits to the same
//! literal bytes as here, and to the number 6), and to the plugin's own
//! schema as the host reads it. Each test names the fault it is there to
//! catch.

use event_wire::Audience;
use union_vote_client_plugin::api::events::MembersChanged;
use union_vote_client_plugin::*;

/// The event's name in the roles contract.
const NAME: &str = "roles_members_changed";
/// The service's number for its member-change event.
const MEMBERS_CHANGED: u8 = 6;
/// The data of tradeunion's member change as the service emits it (the
/// same literal is in the service's chain test).
const TRADEUNION_CHANGED: &str = "0800BD1E40FAB5AC0D";

fn n(text: &str) -> u64 {
    let number = psibase_names::account_number_from_str(text);
    assert_eq!(psibase_names::account_number_to_string(number), text);
    number
}

/// An event's body as a subscriber is sent it, from `service`, told to
/// `readers`.
fn body(service: &str, index: u8, data: &[u8], readers: &[&str]) -> Vec<u8> {
    let readers = readers.iter().map(|r| n(r)).collect();
    let packed = event_wire::pack(&Audience::Accounts(readers), index, data);
    let (_, body) = event_wire::unpack(&packed).unwrap();
    let mut body = body.to_vec();
    // (The node writes the emitting service into the body: its first field.)
    body[2..10].copy_from_slice(&n(service).to_le_bytes());
    assert_eq!(event_wire::unpack_body(&body).unwrap().0, n(service));
    body
}

/// The service's member-change data for `account`, as the service packs it.
fn changed(account: &str) -> Vec<u8> {
    let data = psio::to_pssz(&MembersChangedData {
        account: n(account),
    });
    data
}

fn told(events: &[Vec<u8>]) -> Vec<String> {
    to_tell(events, n("union-vote"))
        .into_iter()
        .map(|e| e.account)
        .collect()
}

// FAULT: the member change is not told; or it is told with another
// account than the union that changed (the emitting service, a reader).
#[test]
fn a_member_change_is_told_once_with_the_union_whose_members_changed() {
    let event = body(
        "union-vote",
        MEMBERS_CHANGED,
        &changed("tradeunion"),
        &["tradeunion", "larimerllc", "dave", "erin"],
    );
    assert_eq!(told(&[event]), ["tradeunion"]);
    assert_eq!(MEMBERS_CHANGED_EVENT, MEMBERS_CHANGED);
    // The very bytes the service's chain test holds its event to.
    assert_eq!(psio::to_hex(&changed("tradeunion")), TRADEUNION_CHANGED);
    let literal = body(
        "union-vote",
        6,
        &psio::from_hex(TRADEUNION_CHANGED).unwrap(),
        &["dave"],
    );
    assert_eq!(told(&[literal]), ["tradeunion"]);
}

// FAULT: only the changes that concern somebody are told (the person
// signed in, a member, the union itself): the plugin is to tell every
// change it is sent, whoever it went to.
#[test]
fn it_is_told_whoever_the_change_went_to() {
    for readers in [
        vec!["tradeunion", "dave"],
        vec!["erin"],
        vec!["mallory"],
        vec![],
        vec!["dockers", "tradeunion", "larimerllc", "alice", "bob"],
    ] {
        let event = body("union-vote", MEMBERS_CHANGED, &changed("dockers"), &readers);
        assert_eq!(told(&[event]), ["dockers"], "{readers:?}");
    }
}

// FAULT: one event of an update is told and the rest dropped, or they
// are told out of order, or the same union's second change is folded
// into its first; or any event of the service counts as a member change.
#[test]
fn every_change_of_an_update_is_told_in_order_and_nothing_else_is() {
    let all = ["tradeunion", "dave"];
    let events = vec![
        body("union-vote", 0, &changed("tradeunion"), &all),
        body("union-vote", MEMBERS_CHANGED, &changed("tradeunion"), &all),
        body("union-vote", 2, &changed("tradeunion"), &all),
        body("union-vote", MEMBERS_CHANGED, &changed("dockers"), &all),
        body("union-vote", MEMBERS_CHANGED, &changed("tradeunion"), &all),
    ];
    assert_eq!(told(&events), ["tradeunion", "dockers", "tradeunion"]);
    assert_eq!(told(&[]), Vec::<String>::new());
    // The service's other event numbers, each with a member change's
    // bytes: none is told.
    for index in (0u8..56).filter(|i| *i != MEMBERS_CHANGED) {
        let other = body("union-vote", index, &changed("tradeunion"), &all);
        assert_eq!(told(&[other]), Vec::<String>::new(), "event {index}");
    }
}

// FAULT: another service's event with the same number is told as this
// service's (auth-multi's member change is its own plugin's to tell); or
// bytes that are no event, or no account, are told.
#[test]
fn another_services_event_and_a_garbled_one_are_not_told() {
    let all = ["tradeunion", "dave"];
    for service in ["auth-multi", "union-vote+1", "roles", "chat"] {
        let theirs = body(service, MEMBERS_CHANGED, &changed("tradeunion"), &all);
        assert_eq!(told(&[theirs]), Vec::<String>::new(), "{service}");
    }
    for data in [
        vec![],
        vec![1, 2, 3],
        vec![0; 8],
        // (The record's shape, and no account.)
        psio::from_hex("08000000000000000000").unwrap(),
        [changed("tradeunion"), vec![7]].concat(),
    ] {
        let garbled = body("union-vote", MEMBERS_CHANGED, &data, &all);
        assert_eq!(told(&[garbled]), Vec::<String>::new(), "{data:?}");
    }
    assert_eq!(told(&[vec![], vec![0xff; 5]]), Vec::<String>::new());
}

// FAULT: the event reaches a page under another name (a hyphen, the
// service's own word for it), or with a body that is not {"account": ..}.
#[test]
fn the_host_hands_a_page_the_event_by_its_contract_name_with_the_account() {
    let host = psibase_broker::reflect::Reflect::new("union-vote", &__schema()).unwrap();
    // The event is one of the plugin's EVENTS under that exact name ...
    let (interface, _) = host.func(NAME, true).expect("the schema has the event");
    assert_eq!(interface, "union-vote.events");
    assert!(host.func(NAME, false).is_none());
    // ... and what the plugin sends for it reaches a page as this JSON.
    let sent = psio::to_pssz(&MembersChanged {
        account: "tradeunion".to_string(),
    });
    assert_eq!(
        host.event_json(NAME, &sent),
        r#"{"event":"roles_members_changed","args":{"account":"tradeunion"}}"#
    );
    // The plugin's calls are still there beside it.
    assert!(host.func("unions", false).is_some());
}
