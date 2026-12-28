//! WHAT AN EVENT DOES NOT CARRY IS READ, ONCE, WHEN THE EVENT COMES.
//!
//! A candidate's key (`CandidateSet` carries the key's id) and a named
//! release (`ReleaseNamed` carries its id and its label) are asked of the
//! service by the one thing that changed, at the block of the event, by
//! the plugin's keeper; whoever then asks is answered from what is held.
//! Nothing else is read for an event.

mod common;

use common::*;
use serde_json::json;

/// (A query's text writes bytes as their hexadecimal digits.)
fn release_by_id(id: u8) -> Prepared {
    let digits = format!("{id:02X}").repeat(32);
    Prepared::new(&format!(
        "{{ release(id: \"{digits}\") {{ id label by named until }} }}"
    ))
}

/// THE FAULTS THIS CATCHES: a key that is never read (the candidate is
/// answered with the key of before, or with none); a read made for every
/// registration, the key being held or not; a read of all the candidates
/// in place of the one.
#[test]
fn a_key_the_plugin_does_not_hold_is_read_once() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let (candidates, network) = (Prepared::new(CANDIDATES), Prepared::new(NETWORK));

    // erin registers: a candidate the plugin has not heard of.
    let event = said(host.registers("erin", 9, "erin.example:8080"));
    let block = host.next_block(vec![event]);
    assert_eq!(host.read_since(), [at(&candidate_request("erin"), block)]);
    let page = host.held(&candidates);
    let erin = of(&page["data"]["candidates"]["candidates"], "erin");
    assert_eq!(erin["key"], json!(key(9)));
    assert_eq!(erin["endpoint"], "erin.example:8080");
    let one = Prepared::new("{ candidate(account: \"erin\") { account keyId key proven } }");
    assert_eq!(
        host.held(&one)["data"]["candidate"]["keyId"],
        json!(key_id(9))
    );

    // She moves her node, with the same key: the event says all of it.
    let event = said(host.registers("erin", 9, "erin.example:9090"));
    host.next_block(vec![event]);
    assert!(host.read_since().is_empty(), "the key is held");
    let page = host.held(&candidates);
    let erin = of(&page["data"]["candidates"]["candidates"], "erin");
    assert_eq!(erin["endpoint"], "erin.example:9090");
    assert_eq!(erin["key"], json!(key(9)));

    // bob, a producer, registers another key: read; his seat keeps the
    // key in force.
    let event = said(host.registers("bob", 8, "bob.example:8080"));
    let block = host.next_block(vec![event]);
    assert_eq!(host.read_since(), [at(&candidate_request("bob"), block)]);
    let page = host.held(&candidates);
    let bob = of(&page["data"]["candidates"]["candidates"], "bob");
    assert_eq!(bob["keyId"], json!(key_id(8)));
    assert_eq!(bob["producer"], true);
    let set = host.held(&network);
    let seat = of(&set["data"]["network"]["producers"], "bob");
    assert_eq!(seat["keyId"], json!(key_id(2)));

    // erin leaves and registers again in one block, with the key she had:
    // what is held of her went with the first event, so it is read.
    let gone = said(host.leaves("erin"));
    let back = said(host.registers("erin", 9, "erin.example:8080"));
    let block = host.next_block(vec![gone, back]);
    assert_eq!(host.read_since(), [at(&candidate_request("erin"), block)]);
    let page = host.held(&candidates);
    let erin = of(&page["data"]["candidates"]["candidates"], "erin");
    assert_eq!(erin["endpoint"], "erin.example:8080");
}

/// A release is read whole when the service says it was named, and is
/// answered from what is held from then on.
#[test]
fn a_named_release_is_read_once() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let releases = Prepared::new(RELEASES);
    assert_eq!(host.held(&releases)["data"]["releases"], json!([]));

    let event = said(host.names(release(5, "alice")));
    let block = host.next_block(vec![event]);
    assert_eq!(host.read_since(), [at(&release_request([5; 32]), block)]);
    let named = host.held(&releases);
    let named = &named["data"]["releases"];
    assert_eq!(named.as_array().unwrap().len(), 1);
    assert_eq!(named[0]["label"], "release 5");
    assert_eq!(named[0]["accounts"][0]["account"], "tokens");
    assert_eq!(
        named[0]["accounts"][0]["code"][0]["name"],
        "server/tokens.wasm"
    );
    assert_eq!(named[0]["until"], time_of(40) + 7 * 86_400);
    let one = host.held(&release_by_id(5));
    assert_eq!(one["data"]["release"]["by"], "alice");
    assert_eq!(host.held(&release_by_id(6))["data"]["release"], json!(null));

    // A second one, of a lower id: in the order of their ids.
    let event = said(host.names(release(3, "bob")));
    let block = host.next_block(vec![event]);
    assert_eq!(host.read_since(), [at(&release_request([3; 32]), block)]);
    let named = host.held(&releases);
    assert_eq!(named["data"]["releases"][0]["label"], "release 3");
    assert_eq!(named["data"]["releases"][1]["label"], "release 5");
}

/// A decision for a named release opens. An account that is no producer
/// is sent nothing of the decision, and is told that the release is held
/// by one: it has no time at which it is past, in what the plugin holds
/// as in what the service answers. When the decision ends, it is gone.
///
/// THE FAULT THIS CATCHES: the word that a release is held not taken in
/// (the plugin goes on answering the time the release had when it was
/// named, which the service no longer answers).
#[test]
fn a_release_a_decision_holds_has_no_time() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let releases = Prepared::new(RELEASES);
    let event = said(host.names(release(5, "alice")));
    host.next_block(vec![event]);
    let event = said(host.names(release(6, "alice")));
    host.next_block(vec![event]);
    host.read_since();
    let named = host.held(&releases);
    assert_eq!(
        named["data"]["releases"][0]["until"],
        time_of(40) + 7 * 86_400
    );

    // alice proposes the upgrade to release 5: dave is no producer and is
    // not sent `Proposed`.
    let change = producers_core::Change::Upgrade { release: [5; 32] };
    host.opens(11, &change, "alice");
    let event = said(host.holds([5; 32]));
    host.next_block(vec![event]);
    assert!(host.read_since().is_empty(), "the event says all of it");
    let named = host.held(&releases);
    assert_eq!(named["data"]["releases"][0]["until"], json!(null));
    assert_eq!(
        named["data"]["releases"][1]["until"],
        time_of(40) + 7 * 86_400,
        "the other release keeps its time"
    );
    assert_eq!(
        host.held(&release_by_id(5))["data"]["release"]["until"],
        json!(null)
    );

    // The decision ends: the release is erased.
    let event = said(host.forgets([5; 32]));
    host.next_block(vec![event]);
    assert!(host.read_since().is_empty());
    let named = host.held(&releases);
    assert_eq!(named["data"]["releases"].as_array().unwrap().len(), 1);
    assert_eq!(named["data"]["releases"][0]["label"], "release 6");
}

/// The node answers a read as of a later block than the one whose events
/// it has sent. What was read already has the events up to that block in
/// it: they are not taken a second time, nothing is read again for them,
/// and until they have come nothing is answered from memory (its parts
/// would be of different blocks).
///
/// THE FAULT THIS CATCHES: an answer made of a candidate as of one block
/// and the rest as of an earlier one.
#[test]
fn a_read_that_is_ahead_of_the_events_waits_for_them() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let candidates = Prepared::new(CANDIDATES);
    // erin registers with one key, and two blocks later with another.
    // The node has both when it is asked because of the first.
    let first = said(host.registers("erin", 9, "erin.example:8080"));
    let second = said(host.registers("erin", 10, "erin.example:8080"));
    let block = host.block + 1;
    host.stamps.push_back(block + 2);
    host.block_of(block, vec![first]);
    assert_eq!(host.read_since(), [at(&candidate_request("erin"), block)]);

    // Asked now: the events have not come as far as what was read, so
    // the whole query is the service's.
    let answer = host.ask(&candidates).unwrap();
    assert_eq!(host.read_since(), [now(&candidates.request)]);
    assert_eq!(answer, host.service_says(&candidates.request));

    // The two blocks come. The second registration is in what was read.
    host.block_of(block + 1, vec![]);
    host.block_of(block + 2, vec![second]);
    host.block = block + 2;
    assert!(
        host.read_since().is_empty(),
        "what was read is not read again"
    );
    let page = host.held(&candidates);
    let erin = of(&page["data"]["candidates"]["candidates"], "erin");
    assert_eq!(erin["keyId"], json!(key_id(10)));
    assert_eq!(host.subscriptions.len(), 1, "the picture was kept");
}
