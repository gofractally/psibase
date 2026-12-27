//! WHO MAY ASK THE PLUGIN WHAT.
//!
//! Every call that changes something is for the Producers app's own view:
//! another app's plugin (or its view) cannot have the signed-in account
//! register, propose, vote or name a release, however the call reached
//! this plugin. What any signed-in account may read of the service,
//! another app's plugin reads too; what is answered by who asks (the open
//! decisions, what the account itself is) it does not, and such a query
//! of another app is sent nowhere.

mod common;

use common::*;
use producers_client_plugin::api::{self, live::OWN_VIEW};
use producers_core::{AccountRelease, Change, CodeOf, Release};
use psibase::Claim;
use psio::pssz::{BoundedList, BoundedString};

fn a_claim() -> Claim {
    Claim {
        service: account("verify-sig"),
        rawData: vec![7; 91],
    }
}

fn a_release() -> Release {
    Release {
        folder: [3; 32],
        label: BoundedString("1.2.0".to_string()),
        node: Some([1, 2, 0]),
        accounts: BoundedList(vec![AccountRelease {
            account: account("tokens"),
            folder: [4; 32],
            code: BoundedList(vec![CodeOf {
                sub: 0,
                name: BoundedString("server/tokens.wasm".to_string()),
                hash: [5; 32],
            }]),
        }]),
    }
}

/// Every call that changes something, with arguments the plugin takes.
fn calls() -> Vec<(&'static str, Vec<u8>)> {
    let endpoint = "alice.example:8080".to_string();
    vec![
        (
            "register",
            psio::to_pssz(&(endpoint, psio::to_pssz(&a_claim()), vec![9u8; 64])),
        ),
        ("leave", psio::to_pssz(&())),
        ("take_key", psio::to_pssz(&())),
        (
            "set_card",
            psio::to_pssz(&(psio::to_pssz(&a_card("alice")),)),
        ),
        (
            "propose",
            psio::to_pssz(&(psio::to_pssz(&Change::Admit(account("dave"))),)),
        ),
        ("vote", psio::to_pssz(&(7u32, api::YES))),
        ("withdraw", psio::to_pssz(&(7u32,))),
        (
            "name_release",
            psio::to_pssz(&(psio::to_pssz(&a_release()),)),
        ),
    ]
}

/// P1. THE FAULT THIS CATCHES: a call that changes something answered to
/// whoever asks (the check of the caller left out of a method).
#[test]
fn another_app_cannot_register_propose_or_vote() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    for (method, body) in calls() {
        // Another app's plugin, on requests its own view started.
        assert_eq!(
            host.call_on(OTHER, OTHER, method, body.clone()),
            Err(OWN_VIEW.to_string()),
            "{method}, of another app's plugin"
        );
        // Another app's view.
        assert_eq!(
            host.call_on(OTHER, "tokens/view", method, body.clone()),
            Err(OWN_VIEW.to_string()),
            "{method}, of another app's view"
        );
        // Another app's plugin that the Producers app's own view asked:
        // the request began in this app and is not sent by its view.
        assert_eq!(
            host.call_on(SERVICE, OTHER, method, body.clone()),
            Err(OWN_VIEW.to_string()),
            "{method}, of another app's plugin the own view asked"
        );
        // This plugin's own view, on requests another app started.
        assert_eq!(
            host.call_on(OTHER, VIEW, method, body),
            Err(OWN_VIEW.to_string()),
            "{method}, on requests another app started"
        );
    }
    assert!(host.submitted.is_empty(), "nothing was handed to the host");
    assert!(host.other.is_empty(), "{:?}", host.other);

    // The same calls of the app's own view: each is a transaction.
    for (method, body) in calls() {
        host.view(method, body)
            .unwrap_or_else(|why| panic!("{method}: {why}"));
    }
    assert_eq!(host.submitted.len(), calls().len());
}

/// What each call hands the host: one action of `producers`, by the name
/// the service has for it, with the arguments as the service takes them.
#[test]
fn each_call_is_one_action_with_the_services_arguments() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    for (method, body) in calls() {
        host.view(method, body)
            .unwrap_or_else(|why| panic!("{method}: {why}"));
    }
    let handed: Vec<(String, Vec<u8>)> = host
        .submitted
        .iter()
        .map(|actions| {
            assert_eq!(actions.len(), 1, "one action a transaction");
            (actions[0].method.clone(), actions[0].data.clone())
        })
        .collect();
    let endpoint = "alice.example:8080".to_string();
    let expected: Vec<(&str, Vec<u8>)> = vec![
        (
            "regCandidate",
            psio::to_pssz(&(endpoint, a_claim(), vec![9u8; 64])),
        ),
        ("unregCand", psio::to_pssz(&())),
        ("takeKey", psio::to_pssz(&())),
        ("setCard", psio::to_pssz(&(a_card("alice"),))),
        ("propose", psio::to_pssz(&(Change::Admit(account("dave")),))),
        ("vote", psio::to_pssz(&(7u32, 1u8))),
        ("withdraw", psio::to_pssz(&(7u32,))),
        ("nameRelease", psio::to_pssz(&(a_release(),))),
    ];
    for (handed, (method, data)) in handed.iter().zip(&expected) {
        assert_eq!((handed.0.as_str(), &handed.1), (*method, data));
    }
    assert_eq!(handed.len(), expected.len());
}

/// `propose` answers the decision's number where the host says what the
/// action answered, and none where it does not; `name_release` answers
/// the release's id, which is of what the release says.
#[test]
fn propose_answers_the_number_and_name_release_the_id() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let change = psio::to_pssz(&(psio::to_pssz(&Change::MaxBlockSize(2 << 20)),));
    host.answers = Some(vec![psio::to_pssz(&17u32)]);
    let answered = host.view("propose", change.clone()).unwrap();
    assert_eq!(psio::from_pssz::<Option<u32>>(&answered).unwrap(), Some(17));
    // (The host does not say.)
    let answered = host.view("propose", change).unwrap();
    assert_eq!(psio::from_pssz::<Option<u32>>(&answered).unwrap(), None);

    let release = a_release();
    let answered = host
        .view("name_release", psio::to_pssz(&(psio::to_pssz(&release),)))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<Vec<u8>>(&answered).unwrap(),
        release.id().to_vec()
    );
}

/// What is not of the type the service declares, or not of the form the
/// service's own function holds it to, goes nowhere; a refusal of the
/// chain is the caller's, in the chain's words.
#[test]
fn what_the_service_would_not_take_is_not_sent() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    // Not a change.
    let refused = host.view("propose", psio::to_pssz(&(vec![0xffu8; 3],)));
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.starts_with("the change: ")),
        "{refused:?}"
    );
    // A card whose country is not two capital letters.
    let mut card = a_card("alice");
    card.country = *b"de";
    assert_eq!(
        host.view("set_card", psio::to_pssz(&(psio::to_pssz(&card),))),
        Err("a country is two capital letters".to_string())
    );
    // A release that names no account.
    let mut release = a_release();
    release.accounts = BoundedList(Vec::new());
    assert_eq!(
        host.view("name_release", psio::to_pssz(&(psio::to_pssz(&release),))),
        Err("a release names at least one account".to_string())
    );
    assert!(host.submitted.is_empty(), "nothing was handed to the host");

    // The chain refuses a vote: its sentence is the answer.
    host.refusals
        .push_back("chain: no decision of that number is open".to_string());
    assert_eq!(
        host.view("vote", psio::to_pssz(&(7u32, api::NO))),
        Err("chain: no decision of that number is open".to_string())
    );
}

/// P2. Another app's plugin reads the producers, the candidates, the
/// results, the releases and the settings as the own view does, from
/// what is held; a query of its that selects the open decisions, one
/// decision or what the account is, alone or among other fields, is
/// refused whole and is not sent to the service.
///
/// THE FAULT THIS CATCHES: a field answered by who asks handed to
/// another app (from memory, or by sending its query on as the user).
#[test]
fn another_app_reads_the_set_but_no_decision() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let change = Change::Admit(account("dave"));
    let opened = host.opens(7, &change, "bob");
    host.next_block(vec![said(opened)]);
    host.read_since();

    for text in [NETWORK, CANDIDATES, RESULTS, RELEASES, SETTINGS] {
        let query = Prepared::new(text);
        let answer = host.other_asks(&query).expect("an answer");
        assert_eq!(answer, host.service_says(&query.request), "{text}");
    }
    assert!(host.read_since().is_empty(), "all of it is held");

    for text in [
        DECISIONS,
        ME,
        "{ decision(id: 7) { id proposer yes } }",
        "{ network { needed } decisions { id } }",
        "{ results { id } me { producer } }",
    ] {
        let query = Prepared::new(text);
        assert_eq!(host.other_asks(&query), Err(OWN_VIEW.to_string()), "{text}");
        // Asked live, the query ends with the same words.
        let live = host.send(
            OTHER,
            OTHER,
            "live",
            psio::to_pssz(&(query.request.clone(),)),
        );
        assert_eq!(host.ended(live), Some(OWN_VIEW.to_string()), "{text}");
        assert!(host.items(live).is_empty(), "{text}");
    }
    assert!(host.read_since().is_empty(), "nothing of it was sent on");

    // The own view is answered each of them, from what is held.
    let open = host.held(&Prepared::new(DECISIONS));
    assert_eq!(open["data"]["decisions"][0]["id"], 7);
    assert_eq!(open["data"]["decisions"][0]["proposer"], "bob");
    let me = host.held(&Prepared::new(ME));
    assert_eq!(me["data"]["me"]["producer"], true);
}

/// Nobody is signed in: nothing is sent for nobody, and a query is the
/// service's to answer (it refuses nobody in its own words).
#[test]
fn nobody_signed_in_changes_nothing() {
    let mut host = Host::unanswered("", chain_as("eve"));
    for (method, body) in calls() {
        assert_eq!(
            host.view(method, body),
            Err("not-signed-in: sign in first".to_string()),
            "{method}"
        );
    }
    assert!(host.submitted.is_empty());
    assert!(
        host.subscriptions.is_empty(),
        "nobody's events are followed"
    );
}
