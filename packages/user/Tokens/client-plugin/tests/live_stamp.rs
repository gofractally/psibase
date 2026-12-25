//! THE BLOCK A LIVE ANSWER IS STAMPED WITH (gofractally/psibase#2985): no
//! row of an answer is older than the answer's `block`. An answer is made
//! of several reads, each of a block of its own (the wallet's tables; what
//! the node answered, and when); the stamp is the LOWEST of them.
//!
//! The played host stamps each read of the node with the block a test
//! gives it (`host_stamps`), as in `live.rs`'s tests of a node that is one
//! block behind.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::OK;
use psibase_client_plugin::live::Live;
use tokens_core::events::Event;
use tokens_core::ledger::Addr;
use tokens_core::terms;

/// bob pays alice.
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

/// What the node answers a read of one address: it holds `amount`.
fn holds(amount: u64) -> String {
    format!(r#""address":{{"amount":"{amount}","terms":3,"orders":0}},"token":{{"precision":4}}"#)
}

/// alice's balance of token 1 (the wallet's tables) and what one address
/// holds (a read of the node): two reads, each of a block of its own.
fn both(trustee: &str, beneficiary: &str) -> (Prepared, String) {
    (
        Prepared::new(&format!(
            "{{ balances(first: 100) {{ edges {{ node {{ amount }} }} }} addressAt(token: 1, trustee: \"{trustee}\", beneficiary: \"{beneficiary}\", kind: 16, tag: 5) {{ amount }} }}"
        )),
        format!(
            r#"address(tokenId: 1, trustee: "{trustee}", beneficiary: "{beneficiary}", kind: 16, tag: "5")"#
        ),
    )
}

/// What an answer of [`both`] says: the balance, what the address holds,
/// and the block it is stamped with.
fn said(query: &Prepared, item: &Live) -> (String, String, u32) {
    let data = &query.read(&item.answer)["data"];
    let text = |value: &serde_json::Value| value.as_str().unwrap_or("null").to_string();
    (
        text(&data["balances"]["edges"][0]["node"]["amount"]),
        text(&data["addressAt"]["amount"]),
        item.block,
    )
}

/// AN ANSWER IS OF THE LOWEST BLOCK OF ITS READS. alice's page shows her
/// balance (the wallet's tables, kept by the events) beside what the shop
/// holds for her (read of the node).
///
/// The faults this catches:
/// - a row the node answered from BEFORE an event's block (so what was
///   taken before stands) under the stamp of the event's block: the
///   balance is of block 42 and the address of before it, and the answer
///   said 42;
/// - that row counted as of block 41 because nothing was said of it in
///   block 41: an address's state says whether it is frozen, and the
///   wallet's rows do not keep that of every address, so the wallet is
///   not known to announce every change of one;
/// - a read made again for block 42 and answered AS OF 42, while the
///   tables had come to 43, stamped 43.
#[test]
fn an_answer_is_stamped_with_the_lowest_block_of_its_reads() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let (page_query, asked) = both("shop", "alice");
    let page = open(7, page_query.request("{}"));
    answered_as_of(&[(&asked, &holds(10_000), 40)], 40);
    assert_eq!(
        said(&page_query, &item(page)),
        ("100.0000".into(), "1.0000".into(), 40)
    );

    // Block 41, nothing of alice's: nothing is read and nothing is said.
    block(subscription, 41, vec![]);
    assert_eq!(reads(), vec![]);
    assert_eq!(items(page), vec![]);

    // bob pays alice in block 42. Her balance is of block 42. The address
    // is read again for block 42 and the node answers from block 41: what
    // was taken before stands, and THAT is of block 40, where it was read.
    block(subscription, 42, vec![paid(25_000)]);
    answered_as_of(&[(&asked, &holds(77_000), 41)], 42);
    assert_eq!(
        said(&page_query, &item(page)),
        ("102.5000".into(), "1.0000".into(), 40),
        "the address was read at block 40: the answer is not of block 42, nor of 41"
    );

    // Block 43 goes by. The address is read again, still for block 42,
    // and the node (one block behind the head) answers as of 42: taken.
    // The balance is of block 43, the address of block 42.
    block(subscription, 43, vec![]);
    answered_as_of(&[(&asked, &holds(35_000), 42)], 42);
    assert_eq!(
        said(&page_query, &item(page)),
        ("102.5000".into(), "3.5000".into(), 42),
        "the node answered as of block 42: the answer is not of block 43"
    );

    // Block 44 goes by: nothing is read, and the same answer is not said again.
    block(subscription, 44, vec![]);
    assert_eq!(reads(), vec![]);
    assert_eq!(items(page), vec![]);

    // bob pays again in block 45, and the node answers as of it: all of 45.
    block(subscription, 45, vec![paid(10_000)]);
    answered_as_of(&[(&asked, &holds(35_000), 45)], 45);
    assert_eq!(
        said(&page_query, &item(page)),
        ("103.5000".into(), "3.5000".into(), 45)
    );
}

/// A READ ON ITS WAY WHILE THE NEXT BLOCK IS FOLDED does not take that
/// block's number. The query is opened at block 40 and its read of the
/// node is outstanding when block 42 arrives with a payment; the node
/// then answers the read as of block 40.
///
/// The fault this catches: the answer stamped with the block the tables
/// are at when the evaluation ENDS (42), while it says the balance and
/// the address of block 40.
#[test]
fn a_read_on_its_way_while_a_block_is_folded_does_not_take_that_blocks_number() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let (page_query, asked) = both("shop", "alice");
    let page = open(7, page_query.request("{}"));
    // (The read is asked and not answered yet.)
    block(subscription, 42, vec![paid(25_000)]);
    assert_eq!(
        items(page),
        vec![],
        "nothing is said before the read is answered"
    );
    answered_as_of(&[(&asked, &holds(10_000), 40)], 40);
    assert_eq!(
        said(&page_query, &item(page)),
        ("100.0000".into(), "1.0000".into(), 40),
        "what was read at block 40 is of block 40, whatever came meanwhile"
    );
    // The change that came meanwhile is answered next, as of its block.
    answered_as_of(&[(&asked, &holds(10_000), 42)], 42);
    assert_eq!(
        said(&page_query, &item(page)),
        ("102.5000".into(), "1.0000".into(), 42)
    );
}

/// WHAT NO EVENT KEEPS IS OF THE BLOCK IT WAS READ AT, and of no later
/// one, however many blocks go by. A token's running totals move with
/// every transfer of anybody's, and a transfer is said to its parties
/// alone: they are not known to stand at a later block just because
/// nothing was said to alice.
///
/// The fault this catches: such a row counted as of the block the tables
/// came to (the totals read at block 40 under the stamp 41).
#[test]
fn a_tokens_totals_are_of_the_block_they_were_read_at() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let totals = Prepared::new(
        "{ balances(first: 100) { edges { node { amount } } } tokenStats(id: 1) { transfers } }",
    );
    let page = open(7, totals.request("{}"));
    answered_as_of(&[("tokenStats(tokenId: 1)", STATS_3, 40)], 40);
    assert_eq!(item(page).block, 40);
    block(subscription, 41, vec![]);
    assert_eq!(items(page), vec![]);
    block(subscription, 42, vec![paid(25_000)]);
    // (Answered from block 41: what was taken at block 40 stands.)
    answered_as_of(&[("tokenStats(tokenId: 1)", STATS_4, 41)], 42);
    let third = item(page);
    assert_eq!(
        totals.read(&third.answer)["data"]["tokenStats"]["transfers"],
        "3"
    );
    assert_eq!(
        third.block, 40,
        "the totals were read at block 40, and nothing says they stood at 41"
    );
}

/// The same, of a token the wallet's tables do not hold (the user has
/// nothing of it): its details are read of the node, its events are
/// public, and the wallet announces a token's change only for the tokens
/// it mentions. (Token 1 beside it is the tables' own, and asks the node
/// nothing.)
///
/// The fault this catches: a token's details read of the node counted as
/// kept by the wallet's announcements, as the tables' own tokens are.
#[test]
fn a_token_the_tables_do_not_hold_is_of_the_block_it_was_read_at() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let tokens = Prepared::new(
        "{ balances(first: 100) { edges { node { amount } } } tokens(ids: [9, 1]) { id } }",
    );
    let page = open(7, tokens.request("{}"));
    let gold = format!(r#""token":{}"#, token_json(9, "carol", "gold", 2));
    answered_as_of(&[("token(tokenId: 9)", &gold, 40)], 40);
    let first = item(page);
    assert_eq!(
        tokens.read(&first.answer)["data"]["tokens"],
        serde_json::json!([{ "id": 9 }, { "id": 1 }])
    );
    assert_eq!(first.block, 40);
    block(subscription, 41, vec![]);
    assert_eq!(items(page), vec![]);
    block(subscription, 42, vec![paid(25_000)]);
    // (Answered from block 41: what was taken at block 40 stands.)
    answered_as_of(&[("token(tokenId: 9)", &gold, 41)], 42);
    assert_eq!(
        item(page).block,
        40,
        "token 9 was read at block 40, and the wallet is told nothing of it"
    );
}

/// EACH READ'S BLOCK IS ITS OWN, though the reads of two open queries are
/// on their way at once and are answered by turns. One page shows what
/// the shop holds for alice, another a token's totals; both are read
/// again for block 42 while the tables are at 43, and the node answers
/// the totals as of block 42 and then the address as of block 43.
///
/// The fault this catches: the block the node answered ONE query's read
/// at counted for whichever read is finished next (the address's answer
/// of block 43 stamped 42, the block of the totals).
#[test]
fn the_block_of_one_querys_read_is_not_anothers() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let address = Prepared::new(
        "{ addressAt(token: 1, trustee: \"shop\", beneficiary: \"alice\", kind: 16, tag: 5) { amount } }",
    );
    let totals = Prepared::new("{ tokenStats(id: 1) { transfers } }");
    let asked = r#"address(tokenId: 1, trustee: "shop", beneficiary: "alice", kind: 16, tag: "5")"#;
    let a = open(7, address.request("{}"));
    answered_as_of(&[(asked, &holds(10_000), 40)], 40);
    let b = open(8, totals.request("{}"));
    answered_as_of(&[("tokenStats(tokenId: 1)", STATS_3, 40)], 40);
    assert_eq!((item(a).block, item(b).block), (40, 40));

    // The two reads that are on their way: the address's, the totals'.
    let on_their_way = || {
        let asked_now = reads();
        assert_eq!(asked_now.len(), 2, "two reads of the node: {asked_now:?}");
        let of = |text: &str| {
            asked_now
                .iter()
                .find(|read| read.1.contains(text))
                .unwrap_or_else(|| panic!("a read of {text}: {asked_now:?}"))
                .0
        };
        (of("address("), of("tokenStats("))
    };

    // An event of block 42: both are read again, and both are answered
    // from block 41. Nothing new is said.
    block(subscription, 42, vec![paid(25_000)]);
    let (address_read, totals_read) = on_their_way();
    reply(address_read, OK, stamped(&holds(10_000), 41));
    reply(totals_read, OK, stamped(STATS_3, 41));
    assert_eq!((items(a), items(b)), (vec![], vec![]));

    // Block 43: both are read again for block 42. The totals are
    // answered first, as of block 42; then the address, as of block 43.
    block(subscription, 43, vec![]);
    let (address_read, totals_read) = on_their_way();
    reply(totals_read, OK, stamped(STATS_4, 42));
    assert_eq!(item(b).block, 42, "the totals are of block 42");
    reply(address_read, OK, stamped(&holds(35_000), 43));
    assert_eq!(
        item(a).block,
        43,
        "the address is of block 43: the totals' block is not its own"
    );
}

const HELD_BY: &str =
    "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { amount } more } }";

/// The rows of alice's that the node answers a read of token 1 the shop
/// holds: one of `amount`, or none.
fn shop_rows(amount: Option<u64>) -> String {
    let edges = amount.map_or(String::new(), |amount| {
        format!(
            r#"{{"node":{{"tokenId":1,"trustee":"shop","beneficiary":"alice","kind":16,"tag":"5","amount":"{amount}","terms":{},"orders":0,"token":{{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}}}}"#,
            terms::DEFAULT
        )
    });
    format!(r#""mine":{{"edges":[{edges}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":40"#)
}

/// The one read of what the shop holds for alice: its request's number.
#[track_caller]
fn shop_read() -> u64 {
    let asked = reads();
    assert_eq!(asked.len(), 1, "one read of the node: {asked:?}");
    assert!(
        asked[0]
            .1
            .contains(r#"mine(user: "alice", tokenId: 1, trustee: "shop""#),
        "{asked:?}"
    );
    asked[0].0
}

/// WHAT AN APP HOLDS FOR THE PERSON, as that app's plugin reads it
/// (`heldBy`: the first reader that waits for a block, #2985). alice
/// deposits with the shop in block 42; the shop's plugin must say what it
/// holds only from an answer of block 42 or later.
///
/// The faults this catches: an answer the node gave AS OF block 42,
/// taken when the tables had come to 44, stamped 44 (a reader waiting for
/// block 43 would take it for an answer that has block 43); and an
/// answer the node gave as of block 47 stamped with the block the read
/// was first made FOR (45) (a reader waiting for block 46 would wait
/// longer than it has to).
#[test]
fn what_an_app_holds_is_stamped_with_the_block_the_node_answered_at() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let held = Prepared::new(HELD_BY);
    let page = open_as(7, "shop", "shop", held.request(r#"{"tokens":[1]}"#));
    reply(shop_read(), OK, stamped(&shop_rows(None), 40));
    assert_eq!(item(page).block, 40);

    let (alice, shop) = (account("alice"), account("shop"));
    let deposit = || Event::Transferred {
        token: 1,
        seq: next_seq(),
        from: Addr::own(alice),
        from_terms: 0,
        to: Addr::tagged(shop, alice, 16, 5),
        to_terms: terms::DEFAULT,
        amount: 25_000,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: alice,
    };
    let amount =
        |item: &Live| held.read(&item.answer)["data"]["heldBy"]["rows"][0]["amount"].clone();

    // The deposit, in block 42; the node answers from block 41 (nothing
    // new to say), and blocks 43 and 44 go by before it answers as of 42.
    block(subscription, 42, vec![deposit()]);
    reply(shop_read(), OK, stamped(&shop_rows(None), 41));
    assert_eq!(items(page), vec![]);
    block(subscription, 43, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(None), 41));
    assert_eq!(items(page), vec![]);
    block(subscription, 44, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 42));
    let told = item(page);
    assert_eq!(
        (amount(&told), told.block),
        ("2.5000".into(), 42),
        "the node answered as of block 42"
    );

    // A second deposit, in block 45; the node answers from behind once,
    // and then as of block 47 when the tables are at 47.
    block(subscription, 45, vec![deposit()]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 44));
    assert_eq!(items(page), vec![]);
    block(subscription, 46, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 44));
    assert_eq!(items(page), vec![]);
    block(subscription, 47, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(50_000)), 47));
    let told = item(page);
    assert_eq!(
        (amount(&told), told.block),
        ("5.0000".into(), 47),
        "the node answered as of block 47, though the read was for block 45"
    );
}

/// The node's answer `{"data":{<members>}}` as a host gives a read it
/// with NO block: with none at all, or (`zero`) stamped with block 0.
fn undated(members: &str, zero: bool) -> Vec<u8> {
    psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
        body: format!(r#"{{"data":{{{members}}}}}"#).into_bytes(),
        block: zero.then(|| psibase_client_plugin::stamp::Stamp {
            number: 0,
            id: String::new(),
        }),
    })
}

/// AN ANSWER THE HOST GIVES WITH NO BLOCK, to a read made for a block, IS
/// NOT TAKEN: the node stamps every answer, so one that comes with none
/// is a fault, and the field FAILS IN WORDS.
///
/// The shop's plugin reads alice's balance of token 1 (the wallet's
/// tables) beside what the shop holds for her (of the node, for block
/// 40), and the host says no block with the node's answer.
///
/// The faults this catches: that answer taken and shown, and the whole
/// answer then stamped 0 ("no block known") or with the block the read
/// was made for; and the failure of one field taking the block of the
/// rest with it (her balance is of block 40, and the answer says so).
fn an_answer_given_with_no_block_is_not_taken(zero: bool) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let of_alice = Prepared::new(OF_ALICE);
    let page = open_as(7, "shop", "shop", of_alice.request(r#"{"tokens":[1]}"#));
    reply(shop_read(), OK, undated(&shop_rows(Some(25_000)), zero));
    let first = item(page);
    let said = of_alice.read(&first.answer);
    assert_eq!(
        (
            said["data"]["userBalances"][0]["text"].clone(),
            said["data"]["heldBy"].clone(),
            said["errors"][0]["message"].clone(),
            first.block
        ),
        (
            "100.0000".into(),
            serde_json::Value::Null,
            "the host did not say which block the node's answer is of: it is not taken".into(),
            40
        ),
        "{said}"
    );
    // A read that failed is made again with the next update; the host
    // says the block of this answer, and it is taken.
    block(subscription, 41, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 41));
    let then = item(page);
    let said = of_alice.read(&then.answer);
    assert_eq!(
        (
            said["data"]["heldBy"]["rows"][0]["amount"].clone(),
            said["errors"].clone(),
            then.block
        ),
        ("2.5000".into(), serde_json::Value::Null, 41),
        "{said}"
    );
}

/// A REFUSAL'S OWN WORDS WIN OVER A MISSING BLOCK: what the service
/// refused carries no rows, so there is nothing for a block to be true
/// of, and its words are the cause the person needs. The shop's plugin
/// reads what the shop holds for alice, and the node refuses; the host
/// gives the refusal with no block.
///
/// The fault this catches: "the host did not say which block" said of an
/// answer that carries nothing to take, in place of why it was refused.
#[test]
fn a_refusal_the_host_gives_with_no_block_fails_the_field_in_its_own_words() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let held = Prepared::new(HELD_BY);
    let page = open_as(7, "shop", "shop", held.request(r#"{"tokens":[1]}"#));
    let refusal = psibase_client_plugin::stamp::Stamped {
        body: br#"{"errors":[{"message":"permission denied: not now"}]}"#.to_vec(),
        block: None,
    };
    reply(shop_read(), OK, psio::to_pssz(&refusal));
    let said = held.read(&item(page).answer);
    assert_eq!(said["data"]["heldBy"], serde_json::Value::Null, "{said}");
    let words = said["errors"][0]["message"].as_str().unwrap_or_default();
    assert!(words.contains("permission denied: not now"), "{said}");
}

#[test]
fn an_answer_the_host_gives_with_no_block_fails_the_field_in_words() {
    an_answer_given_with_no_block_is_not_taken(false);
}

#[test]
fn an_answer_the_host_stamps_with_block_0_fails_the_field_in_words() {
    an_answer_given_with_no_block_is_not_taken(true);
}

/// A token's two lists as the node answers the wallet's page of token 1:
/// alice's own balance, and nothing she keeps for anybody.
const LISTS_OF_1: &str = r#""mine":{"edges":[{"node":{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,
    "token":{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}],
    "pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},"headBlock":40"#;

/// A READ OF THE NODE THAT NAMES NO BLOCK IS OF NONE THAT IS KNOWN, and so
/// is the answer made of it: 0, which satisfies no floor. The wallet's
/// own page of one token (`groups`) reads the token's two lists of the
/// node by the plain query.
///
/// The fault this catches: rows the node answered at a block nobody
/// knows under the stamp of the block the wallet's tables are at (40),
/// as if they were the tables' own.
#[test]
fn the_wallets_page_of_one_token_reads_with_no_block_and_is_of_none() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let groups = Prepared::new("{ groups(token: 1, rows: 0) { title } }");
    let page = open(7, groups.request("{}"));
    let asked = queries();
    assert_eq!(
        asked.len(),
        1,
        "the token's two lists, in one query: {asked:?}"
    );
    assert!(asked[0].1.contains("mine(user:"), "{asked:?}");
    reply(asked[0].0, OK, token_answer(LISTS_OF_1));
    let told = item(page);
    let said = groups.read(&told.answer);
    assert!(said["data"]["groups"]["title"].is_string(), "{said}");
    assert_eq!(told.block, 0, "no block is known of the lists: {said}");
}

/// What the node answers the wallet query where alice holds nothing, and
/// the wallet knows token 1 all the same (the wallet's query says the
/// details of the tokens it is asked about).
const HELD_ONLY: &str = r#"{"data":{
  "mine":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "heldByMe":{"edges":[],"pageInfo":{"hasNextPage":false}},
  "tokens":[{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}]}}"#;

/// alice's own record of token 1, as the node is asked for it.
const OWN_RECORD: &str =
    r#"address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#;

/// THE SAME OF THE USER'S OWN BALANCE OF A TOKEN THE TABLES HAVE NO ROW
/// OF (`balancesOf`, the wallet's own keyed list): the token is known to
/// the wallet, alice has no row of it, and her one record is asked of
/// the node by the plain query.
///
/// The fault this catches: as above, "0" (what the node said at a block
/// nobody knows) stamped with the tables' block.
#[test]
fn the_users_own_balance_asked_of_the_node_with_no_block_is_of_none() {
    host_stamps();
    let subscription = start();
    answer_with(subscription, 40, HELD_ONLY);
    let keyed = Prepared::new("query($tokens: [Int!]!) { balancesOf(tokens: $tokens) { text } }");
    let page = open(7, keyed.request(r#"{"tokens":[1]}"#));
    let asked = queries();
    assert_eq!(asked.len(), 1, "her one record: {asked:?}");
    assert!(asked[0].1.contains(OWN_RECORD), "{asked:?}");
    reply(asked[0].0, OK, token_answer(r#""address":null"#));
    let told = item(page);
    assert_eq!(
        (
            keyed.read(&told.answer)["data"]["balancesOf"][0]["text"].clone(),
            told.block
        ),
        ("0".into(), 0)
    );
}

/// AND OF THE DETAILS OF A TOKEN THE TABLES DO NOT HOLD, where a field of
/// the wallet's own asks for them with no block: alice's own balance of
/// token 9 (`balancesOf`), a token the wallet has no row of. The tables
/// are at block 40; the node says there is no such token.
///
/// The fault this catches: "there is no such token" (what the node said
/// at a block nobody knows) stamped with the tables' block (40).
#[test]
fn a_tokens_details_asked_of_the_node_with_no_block_are_of_none() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let keyed = Prepared::new("query($tokens: [Int!]!) { balancesOf(tokens: $tokens) { text } }");
    let page = open(7, keyed.request(r#"{"tokens":[9]}"#));
    let asked = queries();
    assert_eq!(asked.len(), 1, "the token's details: {asked:?}");
    assert!(asked[0].1.contains("token(tokenId: 9)"), "{asked:?}");
    reply(asked[0].0, OK, token_answer(r#""token":null"#));
    let told = item(page);
    assert_eq!(
        (
            keyed.read(&told.answer)["data"]["balancesOf"][0].clone(),
            told.block
        ),
        (serde_json::Value::Null, 0)
    );
}

/// AN ANSWER MADE OF NO READ IS OF THE BLOCK THE TABLES ARE AT: who is
/// signed in is the host's word, and no read of the chain is in the
/// answer to lower its stamp.
///
/// The faults this catches: such an answer stamped with no block at all
/// (0, which satisfies no floor: a reader would wait for ever on an
/// answer that has nothing to wait for), or with the number that stands
/// for "no read" (the highest there is).
#[test]
fn an_answer_made_of_no_read_is_of_the_block_the_tables_are_at() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let who = Prepared::new("{ user }");
    let page = open(7, who.request("{}"));
    let told = item(page);
    assert_eq!(
        (who.read(&told.answer)["data"]["user"].clone(), told.block),
        ("alice".into(), 40)
    );
}

/// WHAT A READ TOOK OF THE TABLES BEFORE IT ASKED THE NODE IS OF THE BLOCK
/// THE TABLES WERE AT THEN. alice's balance of token 1 as the shop's
/// plugin reads it: the token's details are the tables' (block 40), and
/// she has no row of it, so her record is asked of the node.
/// While the node is asked, bob pays her in block 43; the node then
/// answers as of block 43.
///
/// The faults this catches: the answer stamped with the block of the
/// node's answer alone (43), or with the block the tables are at when
/// the node answers (43), though the token's details in it were taken
/// when the tables were at block 40.
#[test]
fn what_a_read_took_of_the_tables_before_it_asked_the_node_is_of_their_block_then() {
    host_stamps();
    let subscription = start();
    answer_with(subscription, 40, HELD_ONLY);
    grant_reads("shop");
    let balances =
        Prepared::new("query($tokens: [Int!]!) { userBalances(tokens: $tokens) { text } }");
    let page = open_as(7, "shop", "shop", balances.request(r#"{"tokens":[1]}"#));
    let asked = reads();
    assert_eq!(asked.len(), 1, "her one record: {asked:?}");
    assert!(asked[0].1.contains(OWN_RECORD), "{asked:?}");
    assert_eq!(asked[0].2, Some(40), "the block the read names: {asked:?}");
    block(subscription, 43, vec![paid(25_000)]);
    let psi = token_json(1, "psi", "psi", 4);
    reply(
        asked[0].0,
        OK,
        stamped(
            &format!(r#""address":{{"amount":"25000","token":{psi}}}"#),
            43,
        ),
    );
    let told = items(page).remove(0);
    assert_eq!(
        (
            balances.read(&told.answer)["data"]["userBalances"][0]["text"].clone(),
            told.block
        ),
        ("2.5000".into(), 40),
        "the token's details were taken of the tables at block 40"
    );
}

/// WHAT IS KEPT ON THE DEVICE HOLDS NO ANSWER AT NO BLOCK. The wallet's
/// page opens its queries at once, before the wallet's subscription is
/// answered: the names alice gave her tokens (kept on this device, and
/// read again only when she names one) are read while the tables are at
/// no block. Once the tables are at block 40 and nothing was said of the
/// names, they stand at it as everything of the tables does.
///
/// The fault this catches: a read made while the tables were at no
/// block kept as "of no block" for as long as it is held, so that every
/// answer of the page is stamped 0 until she names a token.
#[test]
fn what_was_read_before_the_tables_were_at_a_block_stands_at_the_block_they_come_to() {
    host_stamps();
    let subscription = start();
    let names = Prepared::new(
        "query($tokens: [Int!]!) { ownNames(tokens: $tokens) balances(first: 100) { edges { node { amount } } } }",
    );
    let page = open(7, names.request(r#"{"tokens":[1]}"#));
    let first = item(page);
    assert_eq!(
        (
            names.read(&first.answer)["data"]["balances"].clone(),
            first.block
        ),
        (serde_json::Value::Null, 0),
        "before the wallet's first answer no block is known"
    );
    answer(subscription, 40);
    let then = last(page);
    assert_eq!(
        (
            names.read(&then.answer)["data"]["balances"]["edges"][0]["node"]["amount"].clone(),
            then.block
        ),
        ("100.0000".into(), 40)
    );
}

/// WHILE A BLOCK IS BEING TAKEN, WHAT THE TABLES SAY IS OF THE BLOCK
/// BEFORE. carol pays alice in gold (token 9), which the tables do not
/// hold, in block 42: the plugin asks the node for the token's details
/// before it writes the block's rows. A page opened meanwhile is
/// answered from the rows there are: those of block 40.
///
/// The fault this catches: that answer stamped with the block the
/// plugin has TAKEN IN (42), whose changes are in no row yet.
#[test]
fn an_answer_given_while_a_block_is_being_taken_is_of_the_block_before() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let (alice, carol) = (account("alice"), account("carol"));
    block(
        subscription,
        42,
        vec![Event::Transferred {
            token: 9,
            seq: next_seq(),
            from: Addr::own(carol),
            from_terms: 0,
            to: Addr::own(alice),
            amount: 500,
            to_terms: 0,
            flags: 0,
            memo: String::new(),
            data: vec![],
            by: carol,
        }],
    );
    let details = queries();
    assert_eq!(
        details.len(),
        1,
        "the token's details are asked: {details:?}"
    );
    assert!(details[0].1.contains("tokens(ids: [9])"), "{details:?}");

    let balances =
        Prepared::new("{ balances(first: 100) { edges { node { token { id } amount } } } }");
    let rows = |item: &Live| balances.read(&item.answer)["data"]["balances"]["edges"].clone();
    let page = open(7, balances.request("{}"));
    let first = item(page);
    assert_eq!(
        (rows(&first), first.block),
        (
            serde_json::json!([{ "node": { "token": { "id": 1 }, "amount": "100.0000" } }]),
            40
        ),
        "the rows are those of block 40: block 42 is in none of them yet"
    );

    // The details come: the block's rows are written, and said.
    reply(
        details[0].0,
        OK,
        token_answer(&format!(
            r#""tokens":[{}]"#,
            token_json(9, "carol", "gold", 2)
        )),
    );
    let second = item(page);
    assert_eq!(
        (rows(&second), second.block),
        (
            serde_json::json!([
                { "node": { "token": { "id": 1 }, "amount": "100.0000" } },
                { "node": { "token": { "id": 9 }, "amount": "5.00" } },
            ]),
            42
        )
    );
}

/// AN ANSWER THAT LACKS WHAT THE NODE DOES NOT HAVE YET IS NOT OF THE
/// BLOCK THAT IS LACKING. alice deposits with the shop in block 42, and
/// the shop's plugin asks what the shop holds for her only then: the
/// read is made for block 42, the node answers from block 41, and there
/// is nothing taken before to stand in. The shop's plugin is told
/// nothing is known (null), as of block 41: it waits on. The next read
/// is answered as of block 42.
///
/// The fault this catches: the answer that says nothing stamped with the
/// block the tables are at (42): a reader that waits for the deposit's
/// block would take "nothing is known" for what the chain has at it.
#[test]
fn an_answer_that_lacks_a_read_the_node_was_behind_with_is_of_before_the_block() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let (alice, shop) = (account("alice"), account("shop"));
    block(
        subscription,
        42,
        vec![Event::Transferred {
            token: 1,
            seq: next_seq(),
            from: Addr::own(alice),
            from_terms: 0,
            to: Addr::tagged(shop, alice, 16, 5),
            to_terms: terms::DEFAULT,
            amount: 25_000,
            flags: 0,
            memo: String::new(),
            data: vec![],
            by: alice,
        }],
    );
    let held = Prepared::new(HELD_BY);
    let page = open_as(7, "shop", "shop", held.request(r#"{"tokens":[1]}"#));
    let asked = reads();
    assert_eq!(asked.len(), 1, "one read of the node: {asked:?}");
    assert_eq!(asked[0].2, Some(42), "the block the read names: {asked:?}");
    reply(asked[0].0, OK, stamped(&shop_rows(None), 41));
    let first = item(page);
    assert_eq!(
        (
            held.read(&first.answer)["data"]["heldBy"].clone(),
            first.block
        ),
        (serde_json::Value::Null, 41),
        "nothing is known of block 42 yet: the answer is of before it"
    );
    block(subscription, 43, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 42));
    let second = item(page);
    assert_eq!(
        (
            held.read(&second.answer)["data"]["heldBy"]["rows"][0]["amount"].clone(),
            second.block
        ),
        ("2.5000".into(), 42)
    );
}

/// A READ THAT ASKS THE NODE MORE THAN ONCE IS OF THE LOWEST OF ITS
/// ANSWERS' BLOCKS. alice's balance of a token the wallet's tables do not
/// hold, as the shop's plugin reads it: the token's details, then her
/// one record of it. The read is made for block 42 and is answered at
/// last when the tables are at block 44: the details as of block 42, the
/// record as of block 44.
///
/// The faults this catches: the read counted as of the block of its LAST
/// answer, or of the highest (44), when part of it is of block 42.
#[test]
fn a_read_that_asks_the_node_twice_is_of_the_lower_of_the_two_blocks() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let balances =
        Prepared::new("query($tokens: [Int!]!) { userBalances(tokens: $tokens) { units text } }");
    let page = open_as(7, "shop", "shop", balances.request(r#"{"tokens":[9]}"#));
    let gold = token_json(9, "carol", "gold", 2);
    let token = format!(r#""token":{gold}"#);
    let holds = |amount: u64| format!(r#""address":{{"amount":"{amount}","token":{gold}}}"#);
    let (details, record) = (
        "token(tokenId: 9)",
        r#"address(tokenId: 9, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#,
    );
    let said = |item: &Live| {
        (
            balances.read(&item.answer)["data"]["userBalances"][0]["text"].clone(),
            item.block,
        )
    };
    answered_as_of(&[(details, &token, 40), (record, &holds(500), 40)], 40);
    assert_eq!(said(&item(page)), ("5.00".into(), 40));

    // Something of alice's changes in block 42: both are read again for
    // it. Her record is answered from block 41: nothing is taken.
    block(subscription, 42, vec![paid(25_000)]);
    answered_as_of(&[(details, &token, 42), (record, &holds(550), 41)], 42);
    assert_eq!(items(page), vec![]);
    block(subscription, 43, vec![]);
    answered_as_of(&[(details, &token, 42), (record, &holds(550), 41)], 42);
    assert_eq!(items(page), vec![]);
    // Block 44 goes by: the details are answered as of block 42, her
    // record as of block 44.
    block(subscription, 44, vec![]);
    answered_as_of(&[(details, &token, 42), (record, &holds(600), 44)], 42);
    assert_eq!(
        said(&item(page)),
        ("6.00".into(), 42),
        "the token's details are of block 42: the answer is not of block 44"
    );
}

/// What the shop's plugin reads of alice: her balance of each token, and
/// what the shop holds for her.
const OF_ALICE: &str = "query($tokens: [Int!]!) { userBalances(tokens: $tokens) { text } heldBy(tokens: $tokens) { rows { amount } more } }";

/// WHAT AN APP HOLDS FOR THE PERSON STANDS WHILE NOTHING IS SAID OF IT:
/// every change of it is a movement that names her, or a freeze of a row
/// the wallet keeps, and the plugin announces both. So what the node
/// answered as of block 40 is what the chain has at block 41 when block
/// 41 said nothing. (This is what lets an unchanged answer be said for a
/// later block: the floor of #2985.)
///
/// What the shop holds is read as of block 41, and block 42 says nothing.
/// bob pays alice in block 43 (her balance, of the wallet's tables,
/// changes); what the shop holds is read again and the node answers from
/// block 42, so what was taken before stands: of block 42.
///
/// The fault this catches: what an app holds kept at the block it was
/// read at (41) through a block that said nothing: a reader that waits
/// for block 42 after an action that moved nothing would wait for ever.
#[test]
fn what_an_app_holds_for_the_person_stands_while_nothing_is_said_of_it() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let of_alice = Prepared::new(OF_ALICE);
    let page = open_as(7, "shop", "shop", of_alice.request(r#"{"tokens":[1]}"#));
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 40));
    let said = |item: &Live| {
        let data = &of_alice.read(&item.answer)["data"];
        (
            data["userBalances"][0]["text"].clone(),
            data["heldBy"]["rows"][0]["amount"].clone(),
            item.block,
        )
    };
    assert_eq!(said(&item(page)), ("100.0000".into(), "2.5000".into(), 40));
    // (The grant of the read was itself a change: with the first update
    // after it everything is read once more. The same answer is not said
    // again.)
    block(subscription, 41, vec![]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(25_000)), 41));
    assert_eq!(items(page), vec![]);
    // Block 42 says nothing: nothing is read.
    block(subscription, 42, vec![]);
    assert_eq!(reads(), vec![]);
    assert_eq!(items(page), vec![]);
    block(subscription, 43, vec![paid(25_000)]);
    reply(shop_read(), OK, stamped(&shop_rows(Some(99_000)), 42));
    assert_eq!(
        said(&item(page)),
        ("102.5000".into(), "2.5000".into(), 42),
        "what the shop holds stood at block 42: nothing was said of it"
    );
}

/// The same, of THE PERSON'S BALANCE OF A TOKEN THE WALLET'S TABLES DO
/// NOT HOLD (read of the node: the token's details, then her one record
/// of it): it changes only by a movement that names her, and every such
/// movement is announced.
///
/// The fault this catches: that balance kept at the block it was read at
/// (41) through a block that said nothing (42).
#[test]
fn the_persons_balance_read_of_the_node_stands_while_nothing_is_said_of_it() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let balances =
        Prepared::new("query($tokens: [Int!]!) { userBalances(tokens: $tokens) { text } }");
    let page = open_as(7, "shop", "shop", balances.request(r#"{"tokens":[1,9]}"#));
    let gold = token_json(9, "carol", "gold", 2);
    let token = format!(r#""token":{gold}"#);
    let holds = |amount: u64| format!(r#""address":{{"amount":"{amount}","token":{gold}}}"#);
    let (details, record) = (
        "token(tokenId: 9)",
        r#"address(tokenId: 9, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0")"#,
    );
    let said = |item: &Live| {
        let texts = &balances.read(&item.answer)["data"]["userBalances"];
        (
            texts[0]["text"].clone(),
            texts[1]["text"].clone(),
            item.block,
        )
    };
    answered_as_of(&[(details, &token, 40), (record, &holds(500), 40)], 40);
    assert_eq!(said(&item(page)), ("100.0000".into(), "5.00".into(), 40));
    // (The grant of the read was itself a change: with the first update
    // after it everything is read once more.)
    block(subscription, 41, vec![]);
    answered_as_of(&[(details, &token, 41), (record, &holds(500), 41)], 41);
    assert_eq!(items(page), vec![]);
    // Block 42 says nothing: nothing is read.
    block(subscription, 42, vec![]);
    assert_eq!(reads(), vec![]);
    assert_eq!(items(page), vec![]);
    block(subscription, 43, vec![paid(25_000)]);
    answered_as_of(&[(details, &token, 43), (record, &holds(990), 42)], 43);
    assert_eq!(
        said(&item(page)),
        ("102.5000".into(), "5.00".into(), 42),
        "her gold stood at block 42: nothing was said of it"
    );
}
