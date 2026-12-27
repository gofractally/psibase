//! P5. WHAT THE PLUGIN DOES NOT HOLD IS THE SERVICE'S TO ANSWER, WHOLE.
//!
//! A query that selects anything the plugin does not hold (an upgrade
//! that was made, what an account runs, a frozen account; a page of more
//! than a hundred candidates; an id that is not one) goes to the query
//! service as it was asked, once, and the service's answer is the
//! caller's: no part of it is made from memory, and nothing the service
//! would say is made up in its place.

mod common;

use common::*;

/// THE FAULT THIS CATCHES: a field that is not held answered from memory
/// as if there were nothing ("no such upgrade", "not frozen"), where the
/// service has something.
#[test]
fn a_miss_forwards_the_whole_query() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    for text in [
        "{ upgrade(result: 3) { result label before { account } } }",
        "{ running(account: \"tokens\") { account folder before } }",
        "{ frozen(account: \"dave\") { account was } }",
        // With fields that are held beside it: the whole query goes.
        "{ network { needed } results { id } upgrade(result: 3) { result } }",
        // What the service refuses in its own words.
        "{ candidates(first: 101) { next } }",
        "{ release(id: \"010203\") { label } }",
    ] {
        let query = Prepared::new(text);
        let says = format!("the service's answer to {text}").into_bytes();
        host.says(&query.request, Says::Answer(says.clone()));
        assert_eq!(host.ask(&query), Ok(says.clone()), "{text}");
        assert_eq!(host.read_since(), [now(&query.request)], "{text}");
        // Asked live: the same, and the answer says the block the
        // service answered at.
        let watching = host.watch(&query);
        let item = host.item(watching);
        assert_eq!((item.answer, item.block), (says, host.block), "{text}");
        assert_eq!(host.read_since(), [now(&query.request)], "{text}");
        host.withdraw(watching);
    }

    // The node cannot be asked: the failure is the caller's.
    let query = Prepared::new("{ frozen(account: \"carol\") { account was } }");
    host.says(
        &query.request,
        Says::Fails("host: the node cannot be reached".to_string()),
    );
    assert_eq!(
        host.ask(&query),
        Err("host: the node cannot be reached".to_string())
    );
    // What is held is still answered with nothing asked.
    host.read_since();
    host.held(&Prepared::new(NETWORK));
}

/// One open decision by its number: a producer in force holds it; for
/// anybody else it is the service's to answer (the account may be the
/// candidate the decision would admit, which the plugin does not judge).
#[test]
fn one_decision_is_held_for_a_producer_and_asked_for_anybody_else() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let change = producers_core::Change::Admit(account("dave"));
    let event = said(host.opens(7, &change, "bob"));
    host.next_block(vec![event]);
    let one = Prepared::new("{ decision(id: 7) { id proposer yes needed } }");
    assert_eq!(host.held(&one)["data"]["decision"]["proposer"], "bob");
    let none = Prepared::new("{ decision(id: 8) { id } }");
    assert_eq!(
        host.held(&none)["data"]["decision"],
        serde_json::Value::Null
    );
}

#[test]
fn one_decision_is_the_services_to_answer_to_who_is_no_producer() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let one = Prepared::new("{ decision(id: 7) { id proposer yes needed } }");
    let says = b"what the service answers dave".to_vec();
    host.says(&one.request, Says::Answer(says.clone()));
    assert_eq!(host.ask(&one), Ok(says));
    assert_eq!(host.read_since(), [now(&one.request)]);
}
