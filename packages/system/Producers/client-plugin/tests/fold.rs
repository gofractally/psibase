//! THE PICTURE IS KEPT BY THE SERVICE'S EVENTS. After the one read of its
//! subscription the plugin answers what it holds with nothing asked of
//! the node, and each answer is the query service's as of the same block
//! (`Host::held` holds both: no read, and the same bytes as the node
//! answers from the state the test changed by hand).

mod common;

use common::*;
use producers_core::{Change, APPLIED, EXPIRED, NO, NONE, REFUSED, YES};
use serde_json::json;

/// P3. A decision is opened, voted on and ended; a producer's picture
/// follows each step.
///
/// THE FAULTS THIS CATCHES: an event that is not folded (the picture
/// stays at what was read), a vote put in both lists or in the wrong
/// order, an ended decision left open, a result missing or out of place.
#[test]
fn the_fold_follows_proposed_voted_decided() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let (decisions, results, settings) = (
        Prepared::new(DECISIONS),
        Prepared::new(RESULTS),
        Prepared::new(SETTINGS),
    );
    assert_eq!(host.held(&decisions)["data"]["decisions"], json!([]));
    assert_eq!(host.subscriptions.len(), 1);
    assert_eq!(host.subscriptions[0].1, whole_request());

    // carol opens 7 (a limit) and bob opens 8 (an admission), in one block.
    let limit = Change::MaxBlockSize(2 << 20);
    let admit = Change::Admit(account("dave"));
    let events = vec![
        said(host.opens(8, &admit, "bob")),
        said(host.opens(7, &limit, "carol")),
    ];
    host.next_block(events);
    let open = host.held(&decisions);
    let open = &open["data"]["decisions"];
    assert_eq!(open[0]["id"], 7, "in the order of their numbers");
    assert_eq!(open[0]["change"]["bytes"], 2 << 20);
    assert_eq!(open[0]["yes"], json!(["carol"]));
    assert_eq!(open[0]["needed"], 2);
    assert_eq!(open[1]["id"], 8);
    assert_eq!(open[1]["change"]["account"], "dave");
    assert_eq!(open[1]["proposer"], "bob");

    // alice says no to 8, then yes: one vote an account, each list in
    // the order of the accounts.
    let event = said(host.votes(8, "alice", NO));
    host.next_block(vec![event]);
    let open = host.held(&decisions);
    assert_eq!(open["data"]["decisions"][1]["no"], json!(["alice"]));
    assert_eq!(open["data"]["decisions"][1]["yes"], json!(["bob"]));
    let event = said(host.votes(8, "alice", YES));
    host.next_block(vec![event]);
    let open = host.held(&decisions);
    assert_eq!(
        open["data"]["decisions"][1]["yes"],
        json!(in_order(&["alice", "bob"]))
    );
    assert_eq!(open["data"]["decisions"][1]["no"], json!([]));
    // bob takes his vote back.
    let event = said(host.votes(8, "bob", NONE));
    host.next_block(vec![event]);
    let open = host.held(&decisions);
    assert_eq!(open["data"]["decisions"][1]["yes"], json!(["alice"]));

    // 7 is carried by alice's yes, in the block of the vote: the limit is
    // in force, the decision is no longer open and its result is the first.
    let voted = said(host.votes(7, "alice", YES));
    let ended = said(host.ends(7, &limit, APPLIED, 2, 0));
    let block = host.next_block(vec![voted, ended]);
    let open = host.held(&decisions);
    assert_eq!(open["data"]["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(open["data"]["decisions"][0]["id"], 8);
    let ended = host.held(&results);
    let ended = &ended["data"]["results"];
    assert_eq!(ended.as_array().unwrap().len(), 1);
    assert_eq!(ended[0]["id"], 7);
    assert_eq!(ended[0]["outcome"], 1);
    assert_eq!((&ended[0]["yes"], &ended[0]["no"]), (&json!(2), &json!(0)));
    assert_eq!(ended[0]["block"], block);
    assert_eq!(ended[0]["at"], time_of(block));
    let now = host.held(&settings);
    assert_eq!(now["data"]["settings"]["maxBlockSize"]["value"], 2 << 20);

    // 8 is refused; then 9 opens and expires with nobody's vote but its
    // proposer's. The results: the highest number first.
    let event = said(host.ends(8, &admit, REFUSED, 1, 2));
    host.next_block(vec![event]);
    let other = Change::MaxBlockSize(4 << 20);
    let event = said(host.opens(9, &other, "alice"));
    host.next_block(vec![event]);
    let event = said(host.ends(9, &other, EXPIRED, 1, 0));
    host.next_block(vec![event]);
    assert_eq!(host.held(&decisions)["data"]["decisions"], json!([]));
    let ended = host.held(&results);
    let ids: Vec<u64> = ended["data"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [9, 8, 7]);
    assert_eq!(ended["data"]["results"][0]["outcome"], 3);
    // (A change that expired changed nothing.)
    let now = host.held(&settings);
    assert_eq!(now["data"]["settings"]["maxBlockSize"]["value"], 2 << 20);

    // Every field a page asks is still answered from what is held.
    for query in page_queries() {
        host.held(&query);
    }
    assert_eq!(host.subscriptions.len(), 1, "one subscription all along");
}

/// The 33rd result pushes the one of the lowest number out, as the
/// service keeps them.
#[test]
fn the_results_are_the_last_thirty_two() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let results = Prepared::new(RESULTS);
    for id in 1..=34u32 {
        let change = Change::MaxBlockSize(65_536 + id);
        let event = said(host.ends(id, &change, REFUSED, 1, 2));
        host.next_block(vec![event]);
    }
    let ended = host.held(&results);
    let ended = ended["data"]["results"].as_array().unwrap();
    assert_eq!(ended.len(), 32);
    assert_eq!((&ended[0]["id"], &ended[31]["id"]), (&json!(34), &json!(3)));
}

/// What everybody is sent: a registration changed with the same key, a
/// candidate gone, what a candidate says of its node (on its seat too).
#[test]
fn candidates_and_cards_follow_their_events() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let (candidates, network, me) = (
        Prepared::new(CANDIDATES),
        Prepared::new(NETWORK),
        Prepared::new(ME),
    );
    let page = host.held(&candidates);
    let listed: Vec<&str> = page["data"]["candidates"]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["account"].as_str().unwrap())
        .collect();
    assert_eq!(listed, in_order(&["alice", "bob", "carol", "dave"]));

    // bob moves his node: the same key at a new address. Nothing is read.
    let event = said(host.registers("bob", 2, "bob.example:9999"));
    host.next_block(vec![event]);
    let page = host.held(&candidates);
    let bob = of(&page["data"]["candidates"]["candidates"], "bob");
    assert_eq!(bob["endpoint"], "bob.example:9999");
    assert_eq!(bob["producer"], true);
    assert_eq!(bob["key"], json!(key(2)));

    // alice, a producer, says something of her node: on her candidate's
    // row and on her seat.
    let event = said(host.says_card("alice", a_card("alice-ops")));
    host.next_block(vec![event]);
    let page = host.held(&candidates);
    let alice = of(&page["data"]["candidates"]["candidates"], "alice");
    assert_eq!(alice["card"]["operator"], "alice-ops");
    assert_eq!(alice["card"]["software"], json!([1, 2, 3]));
    let set = host.held(&network);
    assert_eq!(
        of(&set["data"]["network"]["producers"], "alice")["card"]["operator"],
        "alice-ops"
    );
    let one = Prepared::new("{ card(account: \"alice\") { operator country } }");
    assert_eq!(host.held(&one)["data"]["card"]["country"], "DE");
    // And takes it back.
    let event = said(host.takes_card_back("alice"));
    host.next_block(vec![event]);
    let set = host.held(&network);
    assert_eq!(
        of(&set["data"]["network"]["producers"], "alice")["card"],
        json!(null)
    );
    assert_eq!(host.held(&one)["data"]["card"], json!(null));

    // dave withdraws his offer: he is no candidate, and is told so.
    assert_eq!(host.held(&me)["data"]["me"]["candidate"], true);
    let event = said(host.leaves("dave"));
    host.next_block(vec![event]);
    let page = host.held(&candidates);
    assert_eq!(
        page["data"]["candidates"]["candidates"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(host.held(&me)["data"]["me"]["candidate"], false);
    let one = Prepared::new("{ candidate(account: \"dave\") { account } }");
    assert_eq!(host.held(&one)["data"]["candidate"], json!(null));
    let one = Prepared::new("{ candidate(account: \"carol\") { account producer keyId } }");
    assert_eq!(
        host.held(&one)["data"]["candidate"]["keyId"],
        json!(key_id(3))
    );
}

/// P10. THE DAY AN ACCOUNT WAITS FOR ITS NEXT KEY GOES WITH ITS
/// REGISTRATION. dave was a producer, took a key of his own and was
/// removed: a candidate still, and told the time before which he takes
/// no other key. He withdraws his offer: the service erases that time
/// with the registration, and his picture says none, as the query
/// service does, with nothing asked of the node.
///
/// THE FAULT THIS CATCHES: the time kept in the picture when its
/// registration is gone (the page tells an account that is no candidate
/// to wait a day for a key; registered again, it reads a wait the
/// service does not hold it to).
#[test]
fn the_day_to_wait_goes_with_the_registration() {
    let mut chain = chain_as("dave");
    chain.me.ownKeyNotBefore = Some(90_400);
    let mut host = Host::start_as("dave", chain);
    let me = Prepared::new(ME);
    let told = host.held(&me);
    assert_eq!(told["data"]["me"]["candidate"], true);
    assert_eq!(told["data"]["me"]["ownKeyNotBefore"], 90_400);

    let event = said(host.leaves("dave"));
    host.next_block(vec![event]);
    let told = host.held(&me);
    assert_eq!(told["data"]["me"]["candidate"], false);
    assert_eq!(told["data"]["me"]["ownKeyNotBefore"], json!(null));
}

/// The candidates are answered a page at a time from what is held, with
/// the cursor the service gives.
#[test]
fn a_page_of_candidates_is_cut_from_what_is_held() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let names = in_order(&["alice", "bob", "carol", "dave"]);
    let first = Prepared::new("{ candidates(first: 3) { candidates { account } next } }");
    let page = host.held(&first);
    assert_eq!(page["data"]["candidates"]["next"], names[2].as_str());
    assert_eq!(
        page["data"]["candidates"]["candidates"],
        json!([{"account": names[0]}, {"account": names[1]}, {"account": names[2]}])
    );
    let rest = Prepared::new(&format!(
        "{{ candidates(first: 3, after: \"{}\") {{ candidates {{ account }} next }} }}",
        names[2]
    ));
    let page = host.held(&rest);
    assert_eq!(
        page["data"]["candidates"]["candidates"],
        json!([{"account": names[3]}])
    );
    assert_eq!(page["data"]["candidates"]["next"], json!(null));
}

/// An account that is no producer is not answered the open decisions: it
/// holds the service's refusal, in the service's words, and answers with
/// it; what everybody reads it holds as a producer does.
#[test]
fn an_account_that_is_no_producer_holds_the_refusal() {
    let mut host = Host::start_as("dave", chain_as("dave"));
    let decisions = Prepared::new(DECISIONS);
    let refused = host.held(&decisions);
    assert_eq!(refused["errors"][0]["message"], FOR_PRODUCERS);
    assert_eq!(refused["data"]["decisions"], json!(null));
    // A decision ends: dave is sent its result and nothing of its votes.
    let change = Change::MaxBlockSize(2 << 20);
    host.opens(7, &change, "alice");
    host.next_block(vec![]);
    let event = said(host.ends(7, &change, APPLIED, 2, 0));
    host.next_block(vec![event]);
    assert_eq!(
        host.held(&Prepared::new(RESULTS))["data"]["results"][0]["id"],
        7
    );
    assert_eq!(
        host.held(&Prepared::new(SETTINGS))["data"]["settings"]["maxBlockSize"]["value"],
        2 << 20
    );
    assert_eq!(host.held(&decisions)["errors"][0]["message"], FOR_PRODUCERS);
}
