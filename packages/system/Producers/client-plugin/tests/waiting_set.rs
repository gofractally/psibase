//! WHILE A DECIDED SET OF PRODUCERS WAITS TO TAKE OVER.
//!
//! The service says that a change of the set was decided (`Decided`,
//! `KeyTaken`) and says nothing when the node puts it in force. From the
//! decision on, what depends on the producers in force (`network`,
//! `candidate`, `candidates`, `decision`, `decisions`, `settings`, `me`)
//! is asked of the service again each time somebody asks for it, once
//! for one asking, and never because a block passed; what does not
//! depend on it is answered from what is held all along. When the
//! plugin has read that no set waits any more, it holds everything again.

mod common;

use common::*;
use producers_core::{Change, APPLIED, YES};
use serde_json::json;

/// THE FAULTS THIS CATCHES: the set in force answered from memory after
/// a change of it was decided (stale from the block the node puts it in
/// force); a read made for every block while the set waits; a read made
/// for what does not depend on the set.
#[test]
fn a_decided_set_is_asked_when_asked_for_and_never_for_a_block() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let (network, candidates, results) = (
        Prepared::new(NETWORK),
        Prepared::new(CANDIDATES),
        Prepared::new(RESULTS),
    );
    // The producers admit dave: decided in one block by alice's yes.
    let admit = Change::Admit(account("dave"));
    let opened = said(host.opens(7, &admit, "bob"));
    host.next_block(vec![opened]);
    let voted = said(host.votes(7, "alice", YES));
    host.waits(false, &["alice", "bob", "carol", "dave"]);
    let ended = said(host.ends(7, &admit, APPLIED, 2, 0));
    let decided = host.next_block(vec![voted, ended]);
    assert!(host.read_since().is_empty(), "nothing is read for an event");

    // Asked for the producers: what depends on the set is read, once, as
    // of the block the picture is at, and the answer is made of it.
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), decided)]);
    assert_eq!(answer, host.service_says(&network.request));
    let set = network.read(&answer);
    assert_eq!(set["data"]["network"]["pending"]["sinceBlock"], decided);
    assert_eq!(
        set["data"]["network"]["producers"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // Asked again in the same block, and for the other fields: the read
    // is of this block, and nothing more is asked.
    for query in page_queries() {
        host.held(&query);
    }

    // Blocks pass and nobody asks: nothing is read. What does not depend
    // on the set is answered from what is held.
    host.next_block(vec![]);
    host.next_block(vec![]);
    assert!(
        host.read_since().is_empty(),
        "no read for a block that passed"
    );
    assert_eq!(host.held(&results)["data"]["results"][0]["id"], 7);
    host.held(&Prepared::new(RELEASES));
    host.held(&Prepared::new("{ card(account: \"alice\") { operator } }"));

    // Asked for the candidates: read again, once.
    let answer = host.ask(&candidates).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
    assert_eq!(answer, host.service_says(&candidates.request));
    let dave = candidates.read(&answer);
    let dave = of(&dave["data"]["candidates"]["candidates"], "dave");
    assert_eq!(dave["producer"], false, "the set with dave waits");

    // THE SET TAKES OVER: the node's act, and the service says nothing.
    host.takes_over(3);
    host.next_block(vec![]);
    assert!(host.read_since().is_empty());
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
    assert_eq!(answer, host.service_says(&network.request));
    let set = network.read(&answer);
    assert_eq!(set["data"]["network"]["pending"], json!(null));
    assert_eq!(set["data"]["network"]["needed"], 3);
    assert_eq!(
        set["data"]["network"]["producers"]
            .as_array()
            .unwrap()
            .len(),
        4
    );

    // Nothing waits any more: all of it is held again, block after block.
    host.next_block(vec![]);
    for query in page_queries() {
        host.held(&query);
    }
    let page = host.held(&candidates);
    let dave = of(&page["data"]["candidates"]["candidates"], "dave");
    assert_eq!(dave["producer"], true);
    assert_eq!(host.subscriptions.len(), 1);
}

/// P4. A producer the others remove is answered the open decisions for
/// as long as it is a producer in force; from the take-over on it holds
/// the service's refusal and is sent nothing of them.
///
/// THE FAULT THIS CATCHES: the decisions an account was once answered
/// kept and shown after it is no producer any more.
#[test]
fn a_removed_producer_holds_no_decisions() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let (decisions, me) = (Prepared::new(DECISIONS), Prepared::new(ME));
    let remove = Change::Remove(account("alice"));
    let limit = Change::MaxBlockSize(2 << 20);
    let events = vec![
        said(host.opens(7, &remove, "bob")),
        said(host.opens(8, &limit, "bob")),
    ];
    host.next_block(events);
    let open = host.held(&decisions);
    assert_eq!(open["data"]["decisions"].as_array().unwrap().len(), 2);

    // carol's yes carries the removal: the set without alice waits.
    let voted = said(host.votes(7, "carol", YES));
    host.waits(false, &["bob", "carol"]);
    let ended = said(host.ends(7, &remove, APPLIED, 2, 0));
    host.next_block(vec![voted, ended]);
    // Still a producer in force: answered the decision that is open,
    // by the service.
    let answer = host.ask(&decisions).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
    let open = decisions.read(&answer);
    assert_eq!(open["data"]["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(open["data"]["decisions"][0]["id"], 8);

    // The set takes over: alice is no producer, and carol's vote on 8 is
    // not hers to be sent.
    host.takes_over(2);
    host.votes(8, "carol", YES);
    host.next_block(vec![]);
    let answer = host.ask(&decisions).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
    assert_eq!(decisions.failure(&answer).as_deref(), Some(FOR_PRODUCERS));
    assert_eq!(decisions.read(&answer)["data"]["decisions"], json!(null));

    // From now on she holds the refusal, and that she is no producer.
    host.next_block(vec![]);
    let refused = host.held(&decisions);
    assert_eq!(refused["errors"][0]["message"], FOR_PRODUCERS);
    assert_eq!(host.held(&me)["data"]["me"]["producer"], false);
    assert_eq!(host.held(&me)["data"]["me"]["candidate"], true);
}

/// A producer takes the key it has registered: the set with that key in
/// its seat waits, as a set the producers decided does.
#[test]
fn a_key_taken_is_a_set_that_waits() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let network = Prepared::new(NETWORK);
    // bob registers another key (it is read: see `reads.rs`), then takes it.
    let event = said(host.registers("bob", 9, "bob.example:8080"));
    host.next_block(vec![event]);
    host.read_since();
    let seat = host.held(&network);
    let seat = of(&seat["data"]["network"]["producers"], "bob");
    assert_eq!(seat["keyId"], json!(key_id(2)), "the key in force");

    host.waits(false, &["alice", "bob", "carol"]);
    let taken = producers_core::ProducersUi::KeyTaken {
        account: account("bob"),
        keyService: account("verify-sig"),
        keyId: [9; 32],
        block: host.block + 1,
    };
    let block = host.next_block(vec![said(taken)]);
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), block)]);
    let set = network.read(&answer);
    let waiting = of(&set["data"]["network"]["pending"]["producers"], "bob");
    assert_eq!(waiting["keyId"], json!(key_id(9)));

    host.takes_over(2);
    host.next_block(vec![]);
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
    let set = network.read(&answer);
    let seat = of(&set["data"]["network"]["producers"], "bob");
    assert_eq!(seat["keyId"], json!(key_id(9)));
    host.next_block(vec![]);
    host.held(&network);
}

/// An asker that is let go of while the node is slow with the read it
/// asked for (a live query withdrawn, a page that closed) keeps nobody
/// waiting: the next asker has the set read and is answered.
///
/// THE FAULT THIS CATCHES: the mark "the set is being read" left
/// standing by an asker that was dropped where it waited for the node,
/// so that everybody after it waits for a read nobody is making.
#[test]
fn an_asker_let_go_of_while_the_set_is_read_keeps_nobody_waiting() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let network = Prepared::new(NETWORK);
    // The producers admit dave: a set waits from now.
    let admit = Change::Admit(account("dave"));
    let opened = said(host.opens(7, &admit, "bob"));
    host.next_block(vec![opened]);
    let voted = said(host.votes(7, "alice", YES));
    host.waits(false, &["alice", "bob", "carol", "dave"]);
    let ended = said(host.ends(7, &admit, APPLIED, 2, 0));
    host.next_block(vec![voted, ended]);
    host.read_since();

    // A live query asks for the producers; the node is slow to answer.
    host.hold_reads = true;
    let watching = host.watch(&network);
    assert_eq!(host.reads_held(), 1, "the set is being read");
    assert!(host.items(watching).is_empty());
    // It is let go of where it waits. The node's answer then comes for
    // nobody.
    host.withdraw(watching);
    host.hold_reads = false;
    host.answer_held_reads();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);

    // The next asker: the set is read for it, and it is answered.
    let answer = host.ask(&network).unwrap();
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
    assert_eq!(answer, host.service_says(&network.request));
    // Somebody who comes while a read is made waits for that one read,
    // and both are answered of it.
    host.next_block(vec![]);
    host.hold_reads = true;
    let (first, second) = (host.watch(&network), host.watch(&network));
    assert_eq!(host.reads_held(), 1, "one read for the two");
    host.hold_reads = false;
    host.answer_held_reads();
    let (one, other) = (host.item(first), host.item(second));
    assert_eq!(one.answer, host.service_says(&network.request));
    assert_eq!(other.answer, one.answer);
    assert_eq!(host.read_since(), [at(&set_request(), host.block)]);
}
