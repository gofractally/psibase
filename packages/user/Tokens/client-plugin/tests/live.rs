//! The wallet's live queries (`live`, gofractally/psibase#2583): a query the
//! wallet's own view opens is answered at once and again when its answer
//! changes, with nothing asked by the view in between.
//!
//! The broker's messages are delivered by hand (`rt::testing`), as in
//! `wallet.rs`; a query is prepared against the schema the plugin
//! publishes, as a view's build prepares it.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::{ERROR, OK};
use tokens_client_plugin::api;
use tokens_core::events::Event;
use tokens_core::ledger::Addr;

const WALLET: &str = "{ user liveness { state } balances(first: 100) { edges { node { token { id label } amount } } pageInfo { hasNextPage } } }";

fn paid(to_alice: u64) -> Event {
    let (alice, bob) = (account("alice"), account("bob"));
    Event::Transferred {
        token: 1,
        seq: next_seq(),
        from: Addr::own(bob),
        from_terms: 0,
        to: Addr::own(alice),
        amount: to_alice,
        to_terms: 0,
        flags: 0,
        memo: "hi".into(),
        data: vec![],
        by: bob,
    }
}

/// The fault this catches: a live query that waits for the wallet's first
/// answer says nothing while the wallet connects (a page would show
/// nothing, and could not say why); one that is not told of the change
/// (`live::announce` left out of what the views are told) would show the
/// old balance until the page asked again.
#[test]
fn a_query_is_answered_at_once_and_again_when_funds_arrive_with_nothing_asked() {
    let subscription = start();
    let wallet = Prepared::new(WALLET);
    let page = open(7, wallet.request("{}"));

    // Before the wallet's own first answer: answered, and it says so.
    let first = item(page);
    assert_eq!(
        wallet.read(&first.answer)["data"],
        serde_json::json!({ "user": "alice", "liveness": { "state": "starting" }, "balances": null })
    );
    assert!(!first.followed);

    // The node answers the wallet's subscription: the open query is
    // answered again, by itself.
    answer(subscription, 40);
    let second = item(page);
    let said = wallet.read(&second.answer);
    assert_eq!(said["data"]["liveness"]["state"], "live");
    assert_eq!(
        said["data"]["balances"]["edges"][0]["node"],
        serde_json::json!({ "token": { "id": 1, "label": "psi" }, "amount": "100.0000" })
    );
    assert_eq!(
        (second.block, second.followed, second.pending),
        (40, true, false)
    );

    // A block with nothing of alice's: the answer is the same, and is not
    // said again.
    block(subscription, 41, vec![]);
    assert!(
        items(page).is_empty(),
        "an answer that did not change is not sent"
    );

    // bob pays alice 2.5: the view asked nothing, and is answered.
    block(subscription, 42, vec![paid(25000)]);
    let third = item(page);
    assert_eq!(
        wallet.read(&third.answer)["data"]["balances"]["edges"][0]["node"]["amount"],
        "102.5000"
    );
    assert_eq!(third.block, 42);

    // Let go: nothing more is said.
    withdraw(page);
    block(subscription, 43, vec![paid(10000)]);
    assert!(
        items(page).is_empty(),
        "a withdrawn query is answered no more"
    );
}

/// The fault this catches: a second open query that is answered from the
/// first one's reads, or not at all (one signal waking one waiter).
#[test]
fn every_open_query_is_answered_again_each_with_what_it_selects() {
    let subscription = start();
    answer(subscription, 40);
    let amounts = Prepared::new("{ balances(first: 100) { edges { node { amount } } } }");
    let figures = Prepared::new(
        "{ figures(first: 100) { edges { node { token { id } figures { id figure } } } } }",
    );
    let (a, b) = (
        open(7, amounts.request("{}")),
        open(8, figures.request("{}")),
    );
    assert_eq!(
        amounts.read(&item(a).answer)["data"]["balances"]["edges"][0]["node"]["amount"],
        "100.0000"
    );
    let before = figures.read(&item(b).answer)["data"]["figures"]["edges"][0]["node"].clone();
    assert_eq!(before["token"]["id"], 1);

    block(subscription, 42, vec![paid(25000)]);
    assert_eq!(
        amounts.read(&item(a).answer)["data"]["balances"]["edges"][0]["node"]["amount"],
        "102.5000"
    );
    let after = figures.read(&item(b).answer)["data"]["figures"]["edges"][0]["node"].clone();
    assert_ne!(before["figures"], after["figures"], "{before} {after}");
}

/// The fault this catches: a list form that leaves a miss out (every
/// later entry is then read as another token's), or answers in another
/// order than asked.
#[test]
fn tokens_by_number_are_answered_in_the_order_asked_with_null_where_there_is_none() {
    let subscription = start();
    answer(subscription, 40);
    let tokens = Prepared::new("query($ids: [Int!]!) { tokens(ids: $ids) { id label } }");
    let page = open(7, tokens.request(r#"{"ids":[9,1,8]}"#));
    // Token 1 is the wallet's own; 9 and 8 are asked of the node, each once.
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].1.contains("token(tokenId: 9)"), "{asked:?}");
    reply(asked[0].0, OK, token_answer(r#""token":null"#));
    let asked = queries();
    assert!(asked[0].1.contains("token(tokenId: 8)"), "{asked:?}");
    reply(
        asked[0].0,
        OK,
        token_answer(
            r#""token":{"id":8,"precision":2,"flags":0,"issuer":"carol","issued":"0","retired":"0","maxIssued":"100","icon":null,"name":"gold"}"#,
        ),
    );
    assert_eq!(
        tokens.read(&item(page).answer)["data"]["tokens"],
        serde_json::json!([null, { "id": 1, "label": "psi" }, { "id": 8, "label": "carol.gold" }])
    );

    // More than a page of them is that field's failure, in words.
    let many: Vec<u32> = (1..=101).collect();
    let page = open(8, tokens.request(&format!(r#"{{"ids":{many:?}}}"#)));
    let said = tokens.read(&item(page).answer);
    assert_eq!(said["data"]["tokens"], serde_json::Value::Null);
    assert_eq!(
        said["errors"][0]["message"],
        "at most 100 tokens are read in one query"
    );
}

/// The fault this catches: a read of the node made again because the
/// wallet's LIVENESS changed (it does, every few seconds of a quiet
/// chain): an open page would then ask the node on a clock.
#[test]
fn a_read_of_the_node_is_made_again_when_something_changed_and_not_when_only_the_liveness_did() {
    let subscription = start();
    answer(subscription, 40);
    let stats = Prepared::new("{ tokenStats(id: 1) { transfers holders } }");
    let page = open(7, stats.request("{}"));
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].1.contains("tokenId: 1"), "{asked:?}");
    reply(asked[0].0, OK, token_answer(STATS_3));
    assert_eq!(
        stats.read(&item(page).answer)["data"]["tokenStats"],
        serde_json::json!({ "transfers": "3", "holders": 2 })
    );

    // Only how current the wallet is changed: evaluated again from what
    // is held; the node is asked nothing and the view is told nothing.
    tokens_client_plugin::live::announce(false);
    settle();
    assert!(queries().is_empty(), "no read because the liveness changed");
    assert!(items(page).is_empty());
    // Nor because a block went by with nothing of the user's in it.
    block(subscription, 41, vec![]);
    assert!(queries().is_empty(), "no read because a block went by");
    assert!(items(page).is_empty());

    // A transfer: the totals may be others now, so they are read again.
    block(subscription, 42, vec![paid(25000)]);
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    reply(asked[0].0, OK, token_answer(STATS_4));
    assert_eq!(
        stats.read(&item(page).answer)["data"]["tokenStats"]["transfers"],
        "4"
    );
}

/// The fault this catches: a page that shows something no event tells
/// this account of (a balance its user froze as the token's issuer, a
/// holder it recorded) keeping the old answer after the user's own command
/// was applied; and the node asked when the command is only GIVEN, before
/// anything can have changed.
#[test]
fn what_was_read_of_the_node_is_read_again_once_the_users_own_command_is_applied() {
    let subscription = start();
    answer(subscription, 40);
    let stats = Prepared::new("{ tokenStats(id: 1) { transfers } }");
    let page = open(7, stats.request("{}"));
    reply(queries()[0].0, OK, token_answer(STATS_3));
    assert_eq!(
        stats.read(&item(page).answer)["data"]["tokenStats"]["transfers"],
        "3"
    );

    // alice sends 5 psi to bob: given, not applied yet.
    let send = (
        1u32,
        "bob".to_string(),
        "5".to_string(),
        "lunch".to_string(),
        false,
    );
    request(11, "send", psio::to_pssz(&send));
    let submit = submitted();
    assert!(
        queries().is_empty(),
        "nothing is read for a command that is only given"
    );

    // Applied, and no event has come: read again, and answered.
    reply(submit, OK, applied_in(41));
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    reply(asked[0].0, OK, token_answer(STATS_4));
    assert_eq!(
        stats.read(&item(page).answer)["data"]["tokenStats"]["transfers"],
        "4"
    );
}

// ---------------------------------------------------------------------
// A node that answers one block behind the event it sent
// (`live_host::one_block_behind`): one test for each read of the node a
// field of the wallet's own view is made of.

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of a token's totals.
#[test]
fn token_stats_answered_from_before_the_events_block_are_not_taken_and_are_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let stats = Prepared::new("{ tokenStats(id: 1) { transfers } }");
    let page = open(7, stats.request("{}"));
    let stats_2 = STATS_3.replace(r#""transfers":"3""#, r#""transfers":"2""#);
    one_block_behind(
        subscription,
        page,
        |answer| stats.read(answer)["data"]["tokenStats"]["transfers"].clone(),
        &[("tokenStats(tokenId: 1)", STATS_3)],
        "3".into(),
        paid(25000),
        &[("tokenStats(tokenId: 1)", &stats_2, 41)],
        &[("tokenStats(tokenId: 1)", STATS_4)],
        "4".into(),
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of what one address holds.
#[test]
fn an_address_answered_from_before_the_events_block_is_not_taken_and_is_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let address = Prepared::new(
        "{ addressAt(token: 1, trustee: \"shop\", beneficiary: \"alice\", kind: 16, tag: 5) { amount exists } }",
    );
    let page = open(7, address.request("{}"));
    let asked = r#"address(tokenId: 1, trustee: "shop", beneficiary: "alice", kind: 16, tag: "5")"#;
    let holds = |amount: u64| {
        format!(
            r#""address":{{"amount":"{amount}","terms":3,"orders":0}},"token":{{"precision":4}}"#
        )
    };
    one_block_behind(
        subscription,
        page,
        |answer| address.read(answer)["data"]["addressAt"].clone(),
        &[(asked, r#""address":null,"token":{"precision":4}"#)],
        serde_json::json!({ "amount": "0.0000", "exists": false }),
        paid(25000),
        &[(asked, &holds(10_000), 41)],
        &[(asked, &holds(25_000))],
        serde_json::json!({ "amount": "2.5000", "exists": true }),
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of what a custodian holds for the user.
#[test]
fn a_custody_answered_from_before_the_events_block_is_not_taken_and_is_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let custody =
        Prepared::new("{ custody(token: 1, custodian: \"shop\", kind: 16) { held opened } }");
    let page = open(7, custody.request("{}"));
    let asked = r#"offer(tokenId: 1, account: "shop", kind: 16)"#;
    let holds = |amount: u64| {
        format!(
            r#""offer":67,"address":{{"amount":"{amount}","terms":67,"orders":0}},"token":{{"precision":4}}"#
        )
    };
    one_block_behind(
        subscription,
        page,
        |answer| custody.read(answer)["data"]["custody"].clone(),
        &[(
            asked,
            r#""offer":67,"address":null,"token":{"precision":4}"#,
        )],
        serde_json::json!({ "held": "0.0000", "opened": false }),
        paid(25000),
        &[(asked, &holds(10_000), 41)],
        &[(asked, &holds(25_000))],
        serde_json::json!({ "held": "2.5000", "opened": true }),
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of where the user stands with a token.
#[test]
fn an_acceptance_answered_from_before_the_events_block_is_not_taken_and_is_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let acceptance = Prepared::new("{ acceptance(token: 9) { accepted standing } }");
    let page = open(7, acceptance.request("{}"));
    let asked = r#"holder(tokenId: 9, account: "alice")"#;
    let gold = token_json(9, "carol", "gold", 2);
    let stands =
        |row: &str, holder: &str| format!(r#""address":{row},"holder":"{holder}","token":{gold}"#);
    one_block_behind(
        subscription,
        page,
        |answer| acceptance.read(answer)["data"]["acceptance"].clone(),
        &[(asked, &stands("null", "none"))],
        serde_json::json!({ "accepted": false, "standing": "none" }),
        paid(25000),
        &[(asked, &stands("null", "rejected"), 41)],
        &[(asked, &stands(r#"{"amount":"0","terms":3}"#, "approved"))],
        serde_json::json!({ "accepted": true, "standing": "approved" }),
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of the token a name names.
#[test]
fn a_token_found_by_name_from_before_the_events_block_is_not_taken_and_is_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let found = Prepared::new("{ findToken(name: \"carol.gold\") { id } }");
    let page = open(7, found.request("{}"));
    let asked = r#"tokenByName(issuer: "carol", name: "gold")"#;
    let named = |id: u32| format!(r#""tokenByName":{}"#, token_json(id, "carol", "gold", 2));
    one_block_behind(
        subscription,
        page,
        |answer| found.read(answer)["data"]["findToken"].clone(),
        &[(asked, r#""tokenByName":null"#)],
        serde_json::Value::Null,
        paid(25000),
        &[(asked, &named(7), 41)],
        &[(asked, &named(8))],
        serde_json::json!({ "id": 8 }),
    );
}

/// A HOST THAT HAS NO READ FOR A BLOCK (`read_at`: it refuses the call as
/// a method it does not have). Every host a plugin runs under has it, so
/// this is a fault of the host, and it is said: the field fails with the
/// host's words.
///
/// The fault this catches: the read asked a second time as a plain query,
/// whose answer says no block and would be taken whatever block it is of
/// (the rule of the event's block silently not kept).
#[test]
fn a_host_without_the_read_for_a_block_is_the_fields_failure_and_nothing_is_asked_plainly() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let stats = Prepared::new("{ tokenStats(id: 1) { transfers } }");
    let page = open(7, stats.request("{}"));
    let asked = reads();
    assert_eq!(asked.len(), 1, "{asked:?}");
    reply(
        asked[0].0,
        ERROR,
        psio::to_pssz(&psibase_client_plugin::Error::unknown_method("read_at").to_string()),
    );
    assert!(queries().is_empty(), "nothing is asked plainly instead");
    let said = stats.read(&item(page).answer);
    assert_eq!(said["data"]["tokenStats"], serde_json::Value::Null);
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("no such method: read_at"),
        "{said}"
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of the details of a token the wallet's tables do not hold.
#[test]
fn a_tokens_details_answered_from_before_the_events_block_are_not_taken_and_are_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let token = Prepared::new("{ token(id: 9) { label } }");
    let page = open(7, token.request("{}"));
    let named = |name: &str| format!(r#""token":{}"#, token_json(9, "carol", name, 2));
    one_block_behind(
        subscription,
        page,
        |answer| token.read(answer)["data"]["token"]["label"].clone(),
        &[("token(tokenId: 9)", &named("gold"))],
        "carol.gold".into(),
        paid(25000),
        &[("token(tokenId: 9)", &named("lead"), 41)],
        &[("token(tokenId: 9)", &named("silver"))],
        "carol.silver".into(),
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of the newest page of the user's history (a page of before the event
/// shown beside a balance that has moved).
#[test]
fn a_page_of_history_answered_from_before_the_events_block_is_not_taken_and_is_read_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let history = Prepared::new("{ history(token: 0, first: 2) { edges { node { memo } } } }");
    let page = open(7, history.request("{}"));
    let (first, second) = (next_seq(), next_seq());
    one_block_behind(
        subscription,
        page,
        |answer| history.read(answer)["data"]["history"]["edges"][0]["node"]["memo"].clone(),
        &[("history(", &history_members(&[(first, "first")], false))],
        "first".into(),
        paid(25000),
        &[("history(", &history_members(&[(first, "older")], false), 41)],
        &[(
            "history(",
            &history_members(&[(second, "second"), (first, "first")], false),
        )],
        "second".into(),
    );
}

/// THE LIST OF THE TOKENS THE USER ISSUES IS OPENED WHILE ITS FIRST READ
/// IS BEHIND: the node answered that read from before the block the
/// tables are at, and a view opens the list before the next update.
///
/// The faults this catches: the watcher told a list as final from the
/// read that was behind (an empty list, where the user issues a token);
/// the list not told once the node answers as of the block.
#[test]
fn the_issued_tokens_opened_while_their_first_read_is_behind_are_told_once_the_node_answers_as_of_the_block(
) {
    host_stamps();
    host_leaves_issued();
    let subscription = start();
    answer(subscription, 40);
    let list = |tokens: &[String]| {
        format!(
            r#""issuedTokens":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}}"#,
            tokens
                .iter()
                .map(|token| format!(r#"{{"node":{token}}}"#))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let gold = token_json(8, "alice", "gold", 2);
    // The plugin's own read of the list, answered from block 39: not taken.
    answered_as_of(&[("issuedTokens(", &list(&[]), 39)], 40);
    // A view opens the list now: its read is for block 40 too, and is
    // answered from block 39 as well.
    let issued = Prepared::new("{ issuedTokens(first: 100) { edges { node { id } } } }");
    let page = open(7, issued.request("{}"));
    answered_as_of(&[("issuedTokens(", &list(&[]), 39)], 40);
    // What the view is told meanwhile is that there is no list yet (null):
    // not an empty list.
    for told in items(page) {
        assert_eq!(
            issued.read(&told.answer)["data"]["issuedTokens"],
            serde_json::Value::Null,
            "no list is told from a read of before the block"
        );
    }
    assert_eq!(reads(), vec![], "no read before the next update");
    // The next block: the list is read again, for block 40, and answered
    // as of it. (Once: the view's read and the plugin's own are one.)
    block(subscription, 41, vec![]);
    let mut asked = reads();
    assert!(!asked.is_empty(), "the list is read again");
    for (request, text, floor) in asked.drain(..) {
        assert!(text.contains("issuedTokens("), "{text}");
        assert_eq!(floor, Some(40));
        reply(request, OK, stamped(&list(&[gold.clone()]), 40));
    }
    let said = issued.read(&last(page).answer);
    assert_eq!(
        said["data"]["issuedTokens"]["edges"],
        serde_json::json!([{ "node": { "id": 8 } }])
    );
    block(subscription, 42, vec![]);
    assert_eq!(reads(), vec![], "a read that was taken is not made again");
}

/// THE TOKENS THE USER ISSUES are the plugin's own list: read of the node
/// once the wallet's subscription is answered, and added to when the
/// service says the user created a token, whose details are then read of
/// the node. Both reads are of a block: the one the subscription was
/// answered at, and the one of the event.
///
/// The faults this catches: the list read without the block the tables
/// are at; a list answered from before that block kept as the list (a
/// token the user created just before is then missing from it until the
/// plugin starts again); that read made again by itself, or for a block
/// that rose meanwhile; a created token asked for without its event's
/// block; a node that does not know the token yet (it answers from before
/// the event's block) believed, so that the token never enters the list;
/// the watcher told anything before the node answered as of the block.
#[test]
fn the_issued_tokens_answered_from_before_their_block_are_not_taken_and_are_read_again_with_the_next_update(
) {
    host_stamps();
    host_leaves_issued();
    let subscription = start();
    answer(subscription, 40);
    let list = |tokens: &[String]| {
        format!(
            r#""issuedTokens":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}}"#,
            tokens
                .iter()
                .map(|token| format!(r#"{{"node":{token}}}"#))
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let gold = token_json(8, "alice", "gold", 2);
    let silver = token_json(9, "alice", "silver", 2);
    // The list, read for block 40 and answered from block 39, when alice
    // had created nothing: not the list. Nothing more is asked until the
    // subscription brings a block; then it is read again, for block 40.
    answered_as_of(&[("issuedTokens(", &list(&[]), 39)], 40);
    assert_eq!(reads(), vec![], "no read before the next update");
    block(subscription, 41, vec![]);
    answered_as_of(&[("issuedTokens(", &list(&[gold.clone()]), 40)], 40);
    let issued = Prepared::new("{ issuedTokens(first: 100) { edges { node { id } } } }");
    let page = open(7, issued.request("{}"));
    let ids = |answer: &[u8]| -> Vec<u64> {
        issued.read(answer)["data"]["issuedTokens"]["edges"]
            .as_array()
            .expect("the list")
            .iter()
            .map(|edge| edge["node"]["id"].as_u64().unwrap())
            .collect()
    };
    assert_eq!(ids(&item(page).answer), vec![8]);
    assert_eq!(reads(), vec![], "the list is held");

    // alice creates token 9 in block 42. The node answers the read of its
    // details from block 41: it knows no such token.
    let created = Event::TokenCreated {
        token: 9,
        precision: 2,
        max_issued: 100_000,
        issuer: account("alice"),
        flags: 0,
    };
    block(subscription, 42, vec![created]);
    answered_as_of(&[("token(tokenId: 9)", r#""token":null"#, 41)], 42);
    assert_eq!(
        items(page),
        vec![],
        "nothing is told of an answer of before"
    );
    assert_eq!(reads(), vec![], "no read before the next update");
    block(subscription, 43, vec![]);
    answered_as_of(
        &[("token(tokenId: 9)", &format!(r#""token":{silver}"#), 42)],
        42,
    );
    assert_eq!(ids(&last(page).answer), vec![8, 9]);
    block(subscription, 44, vec![]);
    assert_eq!(reads(), vec![], "a read that was taken is not made again");
}

/// The wallet's query is answered ANEW (the subscription was lost and
/// asked again) while the list of the tokens the user issues is still
/// owed for the block of the answer before. What makes the list stale is
/// now the new answer: the read is for ITS block.
///
/// The fault this catches: the read still made for the block of the
/// answer before, so that a list of before the new answer (which may lack
/// a token created while the plugin was not listening) is taken.
#[test]
fn the_issued_tokens_owed_for_one_answer_are_read_for_the_block_of_the_next_answer() {
    host_stamps();
    host_leaves_issued();
    let subscription = start();
    answer(subscription, 40);
    let none = r#""issuedTokens":{"edges":[],"pageInfo":{"hasNextPage":false}}"#;
    answered_as_of(&[("issuedTokens(", none, 39)], 40);
    answer(subscription, 50);
    // (Block 45 has block 40, and not block 50.)
    answered_as_of(&[("issuedTokens(", none, 45)], 50);
    block(subscription, 51, vec![]);
    answered_as_of(&[("issuedTokens(", none, 50)], 50);
    block(subscription, 52, vec![]);
    assert_eq!(reads(), vec![], "a read that was taken is not made again");
}

const HISTORY: &str = "query($after: UInt64) { history(token: 0, first: 2, after: $after) { edges { cursor node { memo amount } } pageInfo { hasNextPage endCursor } } }";

/// The fault this catches: the newest page of history read again for a
/// change that is no movement (a setting), or not read when one came (the
/// list would lack the newest entry until the page asked); an older page
/// read again at all (what is older than an entry does not change); a
/// cursor that is text and not the entry's number.
#[test]
fn the_newest_page_of_history_is_read_again_when_funds_moved_and_an_older_page_never() {
    let subscription = start();
    answer(subscription, 40);
    let history = Prepared::new(HISTORY);
    let (third, second, first) = (
        9_000_000_000_000_000_003u64,
        9_000_000_000_000_000_002u64,
        9_000_000_000_000_000_001u64,
    );

    // The newest page: asked of the node from the newest back.
    let head = open(7, history.request("{}"));
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].1.contains("history(") && !asked[0].1.contains("before:"),
        "{asked:?}"
    );
    reply(
        asked[0].0,
        OK,
        history_answer(&[(third, "three"), (second, "two")], true),
    );
    let said = history.read(&item(head).answer);
    // (An entry's cursor is its number: a number, exact, not text.)
    assert_eq!(
        said["data"]["history"],
        serde_json::json!({
            "edges": [
                { "cursor": third.to_string(), "node": { "memo": "three", "amount": "2.5000" } },
                { "cursor": second.to_string(), "node": { "memo": "two", "amount": "2.5000" } },
            ],
            "pageInfo": { "hasNextPage": true, "endCursor": second.to_string() },
        })
    );

    // The page after the last entry shown: asked with that entry's number.
    let older = open(8, history.request(&format!(r#"{{"after":"{second}"}}"#)));
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].1.contains(&format!("before: \"{second}\"")),
        "{asked:?}"
    );
    reply(asked[0].0, OK, history_answer(&[(first, "one")], false));
    assert_eq!(
        history.read(&item(older).answer)["data"]["history"]["pageInfo"]["hasNextPage"],
        false
    );

    // Something that is no movement changed: neither page is read again.
    tokens_client_plugin::live::announce(true);
    settle();
    assert!(
        queries().is_empty(),
        "history is not read again for a setting"
    );

    // bob pays alice: the newest page is read again, the older one is not.
    block(subscription, 42, vec![paid(25000)]);
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(!asked[0].1.contains("before:"), "{asked:?}");
    let fourth = 9_000_000_000_000_000_004u64;
    reply(
        asked[0].0,
        OK,
        history_answer(&[(fourth, "hi"), (third, "three")], true),
    );
    assert_eq!(
        history.read(&item(head).answer)["data"]["history"]["edges"][0]["cursor"],
        fourth.to_string()
    );
    assert!(items(older).is_empty(), "an older page is answered once");
}

/// The fault this catches: a query evaluated WHILE the wallet's tables are
/// being brought up to a block (its rows written, the view not yet in
/// place) keeping what it read then for good: a token just minted missing
/// from the wallet until something else happens (seen once in the walk).
/// (That `state` says when its tables are whole is held by the walk
/// alone: this test says it in `state`'s place.)
#[test]
fn a_query_answered_while_the_tables_were_being_written_is_answered_once_more_when_they_are_whole()
{
    let subscription = start();
    answer(subscription, 40);
    let stats = Prepared::new("{ tokenStats(id: 1) { transfers } }");
    let page = open(7, stats.request("{}"));
    reply(queries()[0].0, OK, token_answer(STATS_3));
    item(page);

    // A change is said, and the query is evaluated before the update is whole.
    tokens_client_plugin::live::announce(true);
    settle();
    reply(queries()[0].0, OK, token_answer(STATS_3));
    assert!(items(page).is_empty());
    // The update is whole: read once more, and answered with what is there now.
    tokens_client_plugin::live::settled();
    settle();
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    reply(asked[0].0, OK, token_answer(STATS_4));
    assert_eq!(
        stats.read(&item(page).answer)["data"]["tokenStats"]["transfers"],
        "4"
    );

    // Said and whole with no query evaluated in between: one read, not two.
    tokens_client_plugin::live::announce(true);
    tokens_client_plugin::live::settled();
    settle();
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    reply(asked[0].0, OK, token_answer(STATS_4));
    tokens_client_plugin::live::settled();
    settle();
    assert!(
        queries().is_empty(),
        "nothing is read again for an update that was whole"
    );
}

/// The fault this catches: a field that fails ending the whole query (the
/// page would lose every other field and have nothing to retry), or a
/// failure that is kept (the page would show it for good).
#[test]
fn a_read_that_fails_is_that_fields_failure_in_words_and_is_tried_again() {
    let subscription = start();
    answer(subscription, 40);
    let both = Prepared::new("{ user tokenStats(id: 1) { transfers } }");
    let page = open(7, both.request("{}"));
    let asked = queries();
    reply(
        asked[0].0,
        ERROR,
        psio::to_pssz(&"the node did not answer".to_string()),
    );
    let said = both.read(&item(page).answer);
    assert_eq!(said["data"]["user"], "alice");
    assert_eq!(said["data"]["tokenStats"], serde_json::Value::Null);
    assert_eq!(said["errors"][0]["message"], "the node did not answer");
    assert!(
        queries().is_empty(),
        "a read that failed is not asked a second time in another form"
    );
    assert_eq!(ended(page), None, "the query stays open");

    // The next time anything is announced, the read is made again.
    tokens_client_plugin::live::announce(false);
    settle();
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    reply(asked[0].0, OK, token_answer(STATS_3));
    let said = both.read(&item(page).answer);
    assert_eq!(said["data"]["tokenStats"]["transfers"], "3");
    assert_eq!(said["errors"], serde_json::Value::Null);
}

/// The fault this catches: the node's refusal of the wallet's own query
/// shown as an empty wallet, or as a wallet that connects for ever.
#[test]
fn a_wallet_the_node_refused_fails_its_lists_with_the_nodes_word_and_is_answered_when_it_comes() {
    let subscription = start();
    let wallet = Prepared::new(WALLET);
    let page = open(7, wallet.request("{}"));
    item(page);
    reply(
        subscription,
        ERROR,
        psio::to_pssz(&"refused: the node refused the query (400): no field wallet".to_string()),
    );
    let said = wallet.read(&item(page).answer);
    assert_eq!(said["data"]["balances"], serde_json::Value::Null);
    assert_eq!(said["data"]["liveness"]["state"], "failed");
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("the node refused the query (400): no field wallet"),
        "{said}"
    );
    assert_eq!(ended(page), None, "the query stays open");

    // The plugin asks the node again (the client's schedule); answered,
    // the same open query has the wallet.
    let again = resubscribed();
    answer(again, 44);
    let said = wallet.read(&last(page).answer);
    assert_eq!(
        said["data"]["balances"]["edges"][0]["node"]["amount"],
        "100.0000"
    );
    assert_eq!(said["errors"], serde_json::Value::Null);
}

/// The fault this catches: a live query opened by a view of another app,
/// or by the wallet's own plugin (what another app's PLUGIN is answered,
/// field by field, is `tests/live_apps.rs`'s to hold).
#[test]
fn no_view_of_another_app_opens_a_live_query() {
    let subscription = start();
    answer(subscription, 40);
    let wallet = Prepared::new(WALLET);
    for (from, origin) in [
        ("shop/view", "shop"),
        ("shop/view", "tokens"),
        ("tokens", "tokens"),
    ] {
        let request = open_as(9, from, origin, wallet.request("{}"));
        assert!(
            items(request).is_empty(),
            "{from} on {origin} is answered nothing"
        );
        let why = ended(request).unwrap_or_else(|| panic!("{from} on {origin} is refused"));
        assert!(
            why.starts_with(api::NOT_THE_CALLER),
            "{from} on {origin}: {why}"
        );
    }
}

/// The fault this catches: a page of history that leaves out what the
/// billing service did with the user's fuel (`without_fuel_use` applied
/// to the page read: it would draw fewer rows than the service answered,
/// and a refill or the taking of the fuel would be a movement nobody is
/// shown).
#[test]
fn a_movement_of_the_users_fuel_is_a_row_of_history_as_any_other() {
    let subscription = start();
    answer(subscription, 40);
    let history =
        Prepared::new("{ history(token: 0, first: 10) { edges { cursor node { kind amount } } } }");
    let page = open(7, history.request("{}"));
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let place = |trustee: &str, beneficiary: &str, kind: u8| {
        format!(
            r#"{{"trustee":"{trustee}","beneficiary":"{beneficiary}","kind":{kind},"tag":"0"}}"#
        )
    };
    // THE ACCOUNT THIS PAGE'S OWN ANSWER NAMES AS BILLING (`billingService`,
    // beside the page): not the base's `vserver`, which the wallet does
    // not name. What `vserver` holds under the same kind on this network
    // is an escrow as any other (the first entry).
    let fuel = "fuel";
    let entry = |seq: u64, from: String, to: String, by: &str| {
        format!(
            r#"{{"cursor":"{seq}","node":{{"seq":"{seq}","transfer":{{"time":"2026-12-18T00:00:00Z","tokenId":1,"from":{from},"to":{to},"amount":"25000","flags":0,"memo":"","by":"{by}","waited":null}}}}}}"#
        )
    };
    let kind = tokens_client_plugin::logic::FUEL_KIND;
    let edges = [
        // alice paid into what the base's billing service holds for her:
        // it bills nobody here, so this is no fuel.
        entry(
            9_000_000_000_000_000_004,
            place("alice", "alice", 0),
            place("vserver", "alice", kind),
            "alice",
        ),
        // The billing service took the fuel into the credit it charges.
        entry(
            9_000_000_000_000_000_003,
            place(fuel, "alice", kind),
            place(fuel, fuel, 0),
            fuel,
        ),
        // alice refilled her fuel from her balance.
        entry(
            9_000_000_000_000_000_002,
            place("alice", "alice", 0),
            place(fuel, "alice", kind),
            "alice",
        ),
        // bob paid alice.
        entry(
            9_000_000_000_000_000_001,
            place("bob", "bob", 0),
            place("alice", "alice", 0),
            "bob",
        ),
    ];
    reply(
        asked[0].0,
        OK,
        token_answer(&format!(
            r#""history":{{"edges":[{}],"pageInfo":{{"hasPreviousPage":false,"endCursor":"9000000000000000001"}}}},"billingService":"{fuel}","headBlock":40"#,
            edges.join(",")
        )),
    );
    let said = history.read(&item(page).answer);
    let rows: Vec<(String, String)> = said["data"]["history"]["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|edge| {
            (
                edge["cursor"].as_str().unwrap().to_string(),
                edge["node"]["kind"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        rows.iter()
            .map(|(c, k)| (c.as_str(), k.as_str()))
            .collect::<Vec<_>>(),
        [
            ("9000000000000000004", "held"),
            ("9000000000000000003", "fuel-used"),
            ("9000000000000000002", "fueled"),
            ("9000000000000000001", "transferred")
        ],
        "every entry the service answered is a row"
    );
}

/// The fault this catches: the keyed list answered in another order than
/// asked, or a number that is no token's dropped from it (the rows of a
/// view would then be told another token's balance); a balance that is
/// not answered again when funds arrive (`Need::OwnBalance` not counted
/// as the wallet's data).
#[test]
fn the_own_views_balances_of_given_tokens_are_a_list_in_the_order_asked() {
    let subscription = start();
    let keyed = Prepared::new(
        "query($tokens: [Int!]!) { user balancesOf(tokens: $tokens) { units text } tokens(ids: $tokens) { id label precision } }",
    );
    let page = open(7, keyed.request(r#"{"tokens":[99,1]}"#));
    // (Token 99 is not the wallet's own: asked of the node, which has none.)
    let mut said = serde_json::Value::Null;
    for round in 0..6 {
        for (request, query) in queries() {
            if query.contains("token(tokenId: 99)") {
                reply(request, OK, token_answer(r#""token":null"#));
            } else {
                // (Before the wallet's first answer its own token is asked of the node too.)
                assert!(query.contains("token(tokenId: 1)"), "{query}");
                reply(
                    request,
                    OK,
                    token_answer(
                        r#""token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}"#,
                    ),
                );
            }
        }
        if let Some(live) = items(page).pop() {
            said = keyed.read(&live.answer);
            // Before the wallet's first answer: null, not a list of zeroes.
            if round == 0 || said["data"]["balancesOf"].is_null() {
                assert_eq!(
                    said["data"]["balancesOf"],
                    serde_json::Value::Null,
                    "{said}"
                );
            }
        }
        if round == 1 {
            answer(subscription, 40);
        }
    }
    assert_eq!(
        said["data"],
        serde_json::json!({
            "user": "alice",
            "balancesOf": [null, { "units": 1000000, "text": "100.0000" }],
            "tokens": [null, { "id": 1, "label": "psi", "precision": 4 }],
        }),
        "{said}"
    );
    // bob pays alice 2.5: answered again, nothing asked.
    block(subscription, 42, vec![paid(25000)]);
    // (What is not the wallet's own is asked of the node again: a token
    // may have come to be.)
    let mut answers = Vec::new();
    for _ in 0..4 {
        for (request, query) in queries() {
            assert!(query.contains("token(tokenId: 99)"), "{query}");
            reply(request, OK, token_answer(r#""token":null"#));
        }
        answers.extend(items(page));
    }
    let said = keyed.read(&answers.last().expect("answered again").answer);
    assert_eq!(
        said["data"]["balancesOf"],
        serde_json::json!([null, { "units": 1025000, "text": "102.5000" }])
    );
}

const REQUEST: &str =
    "query($id: String!) { user request(id: $id) { id asker sender user what state expires } }";

/// shop asks to read alice's balances: the id of the request the wallet
/// kept for her to decide.
fn asked_to_read(request: u64) -> String {
    let asked = call_as(request, "shop", "shop", "request_read", psio::to_pssz(&()))
        .expect_err("the user has to decide");
    asked
        .split(':')
        .nth(1)
        .unwrap()
        .trim()
        .strip_prefix("tokens ")
        .unwrap()
        .to_string()
}

/// The approval page's read of the request it shows. The fault this
/// catches: a change of the decisions not announced to the live queries
/// (`state::decisions_changed` telling the views without `live::announce`:
/// planted as `tell()` for `emit()` there, seen red, restored): the page
/// would show a request as waiting after it was decided or withdrawn,
/// until it asked again. And an id nothing is kept under answered as
/// anything but the call's own `no-request`.
#[test]
fn the_request_being_decided_is_answered_and_again_by_itself_when_it_is_decided() {
    let subscription = start();
    answer(subscription, 40);
    let request = Prepared::new(REQUEST);

    // An id nothing is kept under: the field's failure, in the call's words.
    let none = open(
        6,
        request.request(r#"{"id":"0123456789abcdef0123456789abcdef"}"#),
    );
    let said = request.read(&item(none).answer);
    assert_eq!(said["data"]["request"], serde_json::Value::Null);
    assert!(
        said["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("no-request: "),
        "{said}"
    );
    withdraw(none);

    let id = asked_to_read(801);
    let page = open(7, request.request(&format!(r#"{{"id":"{id}"}}"#)));
    let said = request.read(&item(page).answer);
    assert_eq!(said["data"]["user"], "alice");
    let shown = &said["data"]["request"];
    assert_eq!(
        (
            &shown["id"],
            &shown["asker"],
            &shown["sender"],
            &shown["user"]
        ),
        (
            &serde_json::json!(id),
            &serde_json::json!("shop"),
            &serde_json::json!("shop"),
            &serde_json::json!("alice")
        ),
        "{said}"
    );
    assert_eq!(
        (&shown["what"], &shown["state"]),
        (
            &serde_json::json!("balances"),
            &serde_json::json!("pending")
        ),
        "{said}"
    );

    // Blocks go by: nothing is read again, nothing is said.
    block(subscription, 41, vec![]);
    assert!(
        items(page).is_empty(),
        "a request does not change with time"
    );

    // alice decides, in the wallet's own view: the open query is answered
    // again by itself (a read grant's request is done with: `no-request`).
    call_as(802, VIEW, "tokens", "decide", psio::to_pssz(&(id, true))).expect("decided");
    let after = request.read(&last(page).answer);
    assert_eq!(after["data"]["request"], serde_json::Value::Null, "{after}");
    assert!(
        after["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with("no-request: "),
        "{after}"
    );
}

/// The fault this catches: the request field answered to another app's
/// plugin (the own-view check, `self.own()?`, left out of `request` in
/// live.rs: planted, seen red, restored): an app could read what another
/// asked of the person.
#[test]
fn the_request_being_decided_is_the_wallets_own_views_to_read_and_no_other_apps() {
    let subscription = start();
    answer(subscription, 40);
    let request = Prepared::new(REQUEST);
    let id = asked_to_read(801);
    // (`user` is the own view's as well: only the request's failure is looked at.)
    let page = open_as(
        7,
        "shop",
        "shop",
        request.request(&format!(r#"{{"id":"{id}"}}"#)),
    );
    let said = request.read(&item(page).answer);
    assert_eq!(said["data"]["request"], serde_json::Value::Null, "{said}");
    let errors = said["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 2, "{said}");
    for error in errors {
        assert_eq!(
            error["message"], "this is for the wallet's own view",
            "{said}"
        );
    }
}
