//! Live queries opened by ANOTHER APP's plugin (gofractally/psibase#2583:
//! a field one app's plugin resolves from another's): what each field of
//! the wallet's live schema answers such a caller, and what it does not.
//! Each is an existing read made live, under that read's own rule.

mod live_host;

use live_host::*;
use psibase_client_plugin::envelope::OK;
use tokens_core::events::Event;
use tokens_core::ledger::Addr;
use tokens_core::terms;

const HELD_BY: &str = "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { tokenId kind tag amount terms frozen changed } more } }";
const ONE: &str = r#"{"tokens":[1]}"#;

fn row(trustee: &str, kind: u8, tag: u64, amount: u64, terms: u8) -> String {
    format!(
        r#"{{"node":{{"tokenId":1,"trustee":"{trustee}","beneficiary":"alice","kind":{kind},"tag":"{tag}","amount":"{amount}","terms":{terms},"orders":0,"token":{{"id":1,"precision":4,"flags":0,"issuer":"psi","issued":"10000000","retired":"0","maxIssued":"1000000000","icon":null,"name":"psi"}}}}}}"#
    )
}

/// What the node answers a read of alice's rows of token 1.
fn rows(rows: &[String]) -> Vec<u8> {
    token_answer(&format!(
        r#""mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":40"#,
        rows.join(",")
    ))
}

/// The one read the plugin asked of the node, which must be of the rows
/// `app` holds for alice: its request's number.
fn asked_for(app: &str) -> u64 {
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].1.contains(&format!(
            r#"mine(user: "alice", tokenId: 1, trustee: "{app}""#
        )),
        "{asked:?}"
    );
    asked[0].0
}

/// The fault this catches: an app told rows another app holds for the
/// person (the trustee taken from anything but the broker's word for who
/// asks, or the answer not held to it).
#[test]
fn an_app_is_told_the_rows_it_holds_itself_for_the_person_and_no_others() {
    let subscription = start();
    answer(subscription, 40);
    let held = Prepared::new(HELD_BY);
    // A node that answered more than it was asked: the bank's row too.
    let both = [
        row("shop", 16, 5, 125_000, 0x23),
        row("bank", 16, 5, 990_000, 0x23),
    ];
    for (n, app, amount) in [(7, "shop", "12.5000"), (8, "bank", "99.0000")] {
        // (Also on a chain of messages another app's page began: an app's
        // own rows are its own whatever page it reads them for.)
        let page = open_as(
            n,
            app,
            if app == "shop" { "shop" } else { "exchange" },
            held.request(ONE),
        );
        reply(asked_for(app), OK, rows(&both));
        assert_eq!(
            held.read(&item(page).answer)["data"]["heldBy"],
            serde_json::json!({
                "rows": [{ "tokenId": 1, "kind": 16, "tag": 5, "amount": amount, "terms": 0x23, "frozen": false, "changed": null }],
                "more": false,
            }),
            "{app}"
        );
    }
    assert_eq!(presented(), 0, "nobody is asked anything for a query");
}

/// The fault this catches: an app that shows what it holds for the person
/// keeping its old answer after the person moved funds in the wallet (it
/// would have to ask again to know); a row that was opened and holds
/// nothing left out; a row that was removed still listed.
#[test]
fn what_the_person_does_in_the_wallet_changes_the_apps_open_answer_with_nothing_asked_by_the_app() {
    let subscription = start();
    answer(subscription, 40);
    let held = Prepared::new(HELD_BY);
    let page = open_as(7, "shop", "shop", held.request(ONE));
    reply(asked_for("shop"), OK, rows(&[]));
    assert_eq!(
        held.read(&item(page).answer)["data"]["heldBy"]["rows"],
        serde_json::json!([])
    );

    let (alice, shop) = (account("alice"), account("shop"));
    let at = |tag: u64| Addr::tagged(shop, alice, 16, tag);
    // alice deposits 2.5 with the shop, on the wallet's own page.
    let deposit = next_seq();
    let moved = Event::Transferred {
        token: 1,
        seq: deposit,
        from: Addr::own(alice),
        from_terms: 0,
        to: at(5),
        to_terms: terms::DEFAULT,
        amount: 25000,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: alice,
    };
    block(subscription, 42, vec![moved]);
    reply(
        asked_for("shop"),
        OK,
        rows(&[row("shop", 16, 5, 25_000, terms::DEFAULT)]),
    );
    assert_eq!(
        held.read(&item(page).answer)["data"]["heldBy"]["rows"],
        serde_json::json!([{ "tokenId": 1, "kind": 16, "tag": 5, "amount": "2.5000", "terms": terms::DEFAULT, "frozen": false, "changed": deposit.to_string() }])
    );

    // A row is OPENED and holds nothing (it is kept at zero): it is listed.
    let kept = terms::DEFAULT | terms::KEEP_ZERO;
    let opened = Event::OrdersSet {
        token: 1,
        addr: at(6),
        terms: kept,
        orders: 0,
    };
    block(subscription, 43, vec![opened]);
    reply(
        asked_for("shop"),
        OK,
        rows(&[
            row("shop", 16, 5, 25_000, terms::DEFAULT),
            row("shop", 16, 6, 0, kept),
        ]),
    );
    let said = held.read(&item(page).answer);
    assert_eq!(
        said["data"]["heldBy"]["rows"][1],
        serde_json::json!({ "tokenId": 1, "kind": 16, "tag": 6, "amount": "0.0000", "terms": kept, "frozen": false, "changed": null })
    );

    // alice takes the 2.5 back: the row is not kept when empty, and goes.
    let back = Event::Transferred {
        token: 1,
        seq: next_seq(),
        from: at(5),
        from_terms: terms::DEFAULT,
        to: Addr::own(alice),
        to_terms: 0,
        amount: 25000,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: alice,
    };
    block(subscription, 44, vec![back]);
    reply(asked_for("shop"), OK, rows(&[row("shop", 16, 6, 0, kept)]));
    let said = held.read(&item(page).answer);
    assert_eq!(said["data"]["heldBy"]["rows"].as_array().unwrap().len(), 1);
    assert_eq!(said["data"]["heldBy"]["rows"][0]["tag"], 6);
}

/// The rows of alice's that the node answers a read of token 1, as their
/// members of the answer.
fn row_members(rows: &[String]) -> String {
    format!(
        r#""mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"headBlock":40"#,
        rows.join(",")
    )
}

/// The one read of the rows `app` holds for alice that the plugin asked
/// with the block it wants: its request's number and that block (`None`:
/// it named none).
#[track_caller]
fn read_for(app: &str) -> (u64, Option<u32>) {
    let asked = reads();
    assert_eq!(asked.len(), 1, "one read of the node: {asked:?}");
    assert!(
        asked[0].1.contains(&format!(
            r#"mine(user: "alice", tokenId: 1, trustee: "{app}""#
        )),
        "{asked:?}"
    );
    (asked[0].0, asked[0].2)
}

/// A NODE THAT ANSWERS ONE BLOCK BEHIND THE EVENT IT SENT. The plugin
/// hears of a change in block N and reads what the app holds again; the
/// node answers that read from before block N (the answer's stamp says
/// so). That answer is not what the app holds as of the event: it is not
/// taken, and the read is made again when the subscription next brings
/// something, with nothing waited for on a clock.
///
/// The faults this catches: the read after an event held as the answer
/// though it was stamped below the event's block (the watcher is then one
/// change behind for as long as nothing else changes: no read is made
/// with the next update); an older answer that differs from what is held
/// sent to the watcher (the figure goes back); the read not naming the
/// event's block; the block asked for rising with every block that goes
/// by, so that a node that stays one block behind is never believed.
#[test]
fn a_read_answered_from_before_the_events_block_is_not_taken_and_is_made_again_with_the_next_update(
) {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let held = Prepared::new(HELD_BY);
    let page = open_as(7, "shop", "shop", held.request(ONE));
    let (first, _) = read_for("shop");
    reply(first, OK, stamped(&row_members(&[]), 40));
    assert_eq!(
        held.read(&item(page).answer)["data"]["heldBy"]["rows"],
        serde_json::json!([])
    );

    let (alice, shop) = (account("alice"), account("shop"));
    let at = Addr::tagged(shop, alice, 16, 5);
    let deposit = |seq: u64| Event::Transferred {
        token: 1,
        seq,
        from: Addr::own(alice),
        from_terms: 0,
        to: at,
        to_terms: terms::DEFAULT,
        amount: 25000,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: alice,
    };
    let rows_of = |amount: u64| row_members(&[row("shop", 16, 5, amount, terms::DEFAULT)]);
    let shown = |said: &serde_json::Value| said["data"]["heldBy"]["rows"][0]["amount"].clone();

    // alice deposits 2.5 with the shop in block 42. The node answers the
    // read that follows from block 41: nothing held yet.
    let first_deposit = next_seq();
    block(subscription, 42, vec![deposit(first_deposit)]);
    let (behind, floor_42) = read_for("shop");
    reply(behind, OK, stamped(&row_members(&[]), 41));
    assert_eq!(
        items(page),
        vec![],
        "an answer of before the event says nothing new"
    );
    // (It is not asked again by itself: the next update is what is
    // waited for, and nothing else.)
    assert_eq!(reads(), vec![], "no read before the next update");
    // The subscription brings the next block (nothing of alice's in it):
    // the read is made again, for the EVENT's block. The node, still one
    // block behind the head, answers from block 42: that has the event,
    // and is the answer.
    block(subscription, 43, vec![]);
    let (again, again_42) = read_for("shop");
    reply(again, OK, stamped(&rows_of(25_000), 42));
    assert_eq!(shown(&held.read(&item(page).answer)), "2.5000");

    // A second deposit, in block 44; the node answers from block 41, when
    // nothing was held: what the app was told stays (the figure does not
    // go back), and no item is sent.
    block(subscription, 44, vec![deposit(next_seq())]);
    let (behind, floor_44) = read_for("shop");
    reply(behind, OK, stamped(&row_members(&[]), 41));
    assert_eq!(
        items(page),
        vec![],
        "an answer of before the event is not what is held now"
    );
    // Still behind at the next update (block 43 of 44): asked again with
    // the one after, and answered.
    block(subscription, 45, vec![]);
    let (behind, _) = read_for("shop");
    reply(behind, OK, stamped(&rows_of(25_000), 43));
    assert_eq!(items(page), vec![], "block 43 is before the event's");
    block(subscription, 46, vec![]);
    let (again, _) = read_for("shop");
    reply(again, OK, stamped(&rows_of(50_000), 46));
    assert_eq!(shown(&held.read(&item(page).answer)), "5.0000");

    // Each read named the block of the event it was made for as the
    // least its answer may be of, also when it was made again later.
    assert_eq!(
        (floor_42, again_42, floor_44),
        (Some(42), Some(42), Some(44))
    );
    // Once answered, nothing more is read while nothing changes.
    block(subscription, 47, vec![]);
    assert_eq!(reads(), vec![], "a read that was taken is not made again");
}

const BALANCES: &str = "query($tokens: [Int!]!) { userBalances(tokens: $tokens) { units text } acceptances(first: 100) { edges { node { tokenId state } } } }";

/// The fault this catches: the person's own balances told to an app the
/// person never let read them; a query that makes the wallet ask the
/// person; a grant that the open query does not follow.
#[test]
fn the_persons_balances_are_an_apps_only_under_the_read_grant_and_a_query_asks_nobody() {
    let subscription = start();
    answer(subscription, 40);
    let balances = Prepared::new(BALANCES);
    let page = open_as(7, "shop", "shop", balances.request(r#"{"tokens":[1]}"#));
    let said = balances.read(&item(page).answer);
    assert_eq!(
        said["data"],
        serde_json::json!({ "userBalances": null, "acceptances": null })
    );
    for error in said["errors"].as_array().unwrap() {
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .starts_with("not-granted: you have not let shop read"),
            "{said}"
        );
    }
    assert!(!said.to_string().contains("100.0000"), "{said}");
    assert_eq!(presented(), 0, "a query asks the person nothing");
    assert!(queries().is_empty());

    // alice lets the shop read (the shop asks; she decides in the wallet):
    // the open query is answered, by itself.
    grant_reads("shop");
    let said = balances.read(&last(page).answer);
    assert_eq!(
        said["data"],
        serde_json::json!({
            "userBalances": [{ "units": 1000000, "text": "100.0000" }],
            "acceptances": { "edges": [{ "node": { "tokenId": 1, "state": "accepted" } }] },
        })
    );

    // Another app has no grant by that; and for a page that is not its
    // own an app is told nothing either.
    for (n, from, origin) in [(8, "bank", "bank"), (9, "shop", "exchange")] {
        let page = open_as(n, from, origin, balances.request(r#"{"tokens":[1]}"#));
        let said = balances.read(&last(page).answer);
        assert_eq!(
            said["data"]["userBalances"],
            serde_json::Value::Null,
            "{from} on {origin}: {said}"
        );
    }
}

const WAITS: &str =
    "query($tokens: [Int!]!) { userBalances(tokens: $tokens) { units text waiting waitingText } }";

/// `from` sent `to` this much psi and it waits for `to` to accept it: the
/// event, and the waiting transfer's tag.
fn sent_and_waits(from: &str, to: &str, amount: u64) -> (Event, u64) {
    let (from, to) = (account(from), account(to));
    let seq = next_seq();
    let event = Event::Transferred {
        token: 1,
        seq,
        from: Addr::own(from),
        from_terms: 0,
        to: Addr::tagged(from, to, tokens_core::kind::WAITING, seq),
        to_terms: terms::WAITING,
        amount,
        flags: 0,
        memo: "rent".into(),
        data: vec![],
        by: from,
    };
    (event, seq)
}

/// The waiting transfer `tag` that `from` sent alice went into her own
/// balance: she accepted it.
fn taken(from: &str, tag: u64, amount: u64) -> Event {
    let (from, alice) = (account(from), account("alice"));
    Event::Transferred {
        token: 1,
        seq: next_seq(),
        from: Addr::tagged(from, alice, tokens_core::kind::WAITING, tag),
        from_terms: terms::WAITING,
        to: Addr::own(alice),
        to_terms: 0,
        amount,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: alice,
    }
}

/// psi's issuer froze the waiting transfer `tag` that `from` sent alice,
/// or let it go again.
fn frozen_is(from: &str, tag: u64, frozen: bool) -> Event {
    Event::OrdersSet {
        token: 1,
        addr: Addr::tagged(
            account(from),
            account("alice"),
            tokens_core::kind::WAITING,
            tag,
        ),
        terms: terms::WAITING,
        orders: if frozen {
            tokens_core::orders::FROZEN
        } else {
            0
        },
    }
}

/// WHAT WAITS FOR THE PERSON TO ACCEPT (gofractally/psibase#3034) is told
/// an app the person lets read, beside the balance: one sum for a token.
///
/// The faults this catches: the sum not answered again when a transfer
/// arrives or is taken; what the person SENT counted as waiting for them;
/// a transfer the issuer froze counted (it is not theirs to take); a
/// transfer the person has already decided still said to wait; the sum
/// added to the balance; who sent it, or its words, in the answer; the
/// node asked to learn it.
#[test]
fn what_waits_for_the_person_to_accept_is_one_sum_beside_the_balance_and_follows_the_events() {
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let waits = Prepared::new(WAITS);
    let page = open_as(7, "shop", "shop", waits.request(ONE));
    let shown = |answer: &[u8]| waits.read(answer)["data"]["userBalances"][0].clone();
    let says = |units: u64, text: &str, waiting: u64, waiting_text: &str| serde_json::json!({ "units": units, "text": text, "waiting": waiting, "waitingText": waiting_text });
    // Nothing waits: 0, not null.
    assert_eq!(
        shown(&last(page).answer),
        says(1_000_000, "100.0000", 0, "0.0000")
    );

    // bob sends alice 2.5 psi, which waits: the open query is answered
    // again, by itself. Her balance is what it was.
    let (from_bob, bobs) = sent_and_waits("bob", "alice", 25_000);
    block(subscription, 41, vec![from_bob]);
    assert_eq!(
        shown(&item(page).answer),
        says(1_000_000, "100.0000", 25_000, "2.5000")
    );
    // carol sends her 1 more: ONE sum, and nothing of whose it is.
    let (from_carol, carols) = sent_and_waits("carol", "alice", 10_000);
    block(subscription, 42, vec![from_carol]);
    let answered = item(page).answer;
    assert_eq!(
        shown(&answered),
        says(1_000_000, "100.0000", 35_000, "3.5000")
    );
    let whole = waits.read(&answered).to_string();
    for word in ["bob", "carol", "rent"] {
        assert!(!whole.contains(word), "{word}: {whole}");
    }
    // The wallet's own view is answered the same type: the same sum.
    let own = Prepared::new(
        "query($tokens: [Int!]!) { balancesOf(tokens: $tokens) { waiting waitingText } }",
    );
    let mine = open(8, own.request(ONE));
    assert_eq!(
        own.read(&last(mine).answer)["data"]["balancesOf"],
        serde_json::json!([{ "waiting": 35_000, "waitingText": "3.5000" }])
    );
    withdraw(mine);
    // The call says the same as the query.
    let one: tokens_client_plugin::api::OneBalance = psio::from_pssz(
        &call_as(
            810,
            "shop",
            "shop",
            "balance_of_user",
            psio::to_pssz(&(1u32,)),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (one.units, one.waiting, one.waiting_text.as_deref()),
        (1_000_000, Some(35_000), Some("3.5000"))
    );

    // What alice SENT that waits on bob has left her balance and is not
    // among what waits for her.
    let (to_bob, _) = sent_and_waits("alice", "bob", 7);
    block(subscription, 43, vec![to_bob]);
    assert_eq!(
        shown(&item(page).answer),
        says(999_993, "99.9993", 35_000, "3.5000")
    );

    // psi's issuer freezes what bob sent: not hers to take now; and lets
    // it go again.
    block(subscription, 44, vec![frozen_is("bob", bobs, true)]);
    assert_eq!(
        shown(&item(page).answer),
        says(999_993, "99.9993", 10_000, "1.0000")
    );
    block(subscription, 45, vec![frozen_is("bob", bobs, false)]);
    assert_eq!(
        shown(&item(page).answer),
        says(999_993, "99.9993", 35_000, "3.5000")
    );

    // alice accepts both in the wallet. From the moment her transaction is
    // sent they are decided: the app is told so at once, before the chain
    // has said anything (her balance has not grown yet).
    request(900, "accept_all", psio::to_pssz(&(0u32,)));
    assert_eq!(
        shown(&item(page).answer),
        says(999_993, "99.9993", 0, "0.0000")
    );
    // The transaction is not applied: they wait as before.
    reply(
        submitted(),
        psibase_client_plugin::envelope::ERROR,
        psio::to_pssz(&"refused".to_string()),
    );
    assert_eq!(
        shown(&item(page).answer),
        says(999_993, "99.9993", 35_000, "3.5000")
    );
    // Again, and applied: its events move the sum into her balance.
    request(901, "accept_all", psio::to_pssz(&(0u32,)));
    assert_eq!(
        shown(&item(page).answer),
        says(999_993, "99.9993", 0, "0.0000")
    );
    reply(submitted(), OK, applied_in(46));
    block(
        subscription,
        46,
        vec![taken("bob", bobs, 25_000), taken("carol", carols, 10_000)],
    );
    assert_eq!(
        shown(&last(page).answer),
        says(1_034_993, "103.4993", 0, "0.0000")
    );
    assert!(queries().is_empty(), "the node was asked nothing for it");
}

/// A waiting transfer as the node's snapshot has it: `amount` of `token`
/// sent by `from` to `to`, numbered `tag`, with the terms the service
/// gives one.
fn waiting_edge(token: &str, id: u32, from: &str, to: &str, tag: u64, amount: u64) -> String {
    waiting_edge_with(token, id, from, to, tag, amount, terms::WAITING)
}

/// The same, with the terms the node says its row has.
fn waiting_edge_with(
    token: &str,
    id: u32,
    from: &str,
    to: &str,
    tag: u64,
    amount: u64,
    terms: u8,
) -> String {
    format!(
        r#"{{"node":{{"tokenId":{id},"trustee":"{from}","beneficiary":"{to}","kind":1,"tag":"{tag}","amount":"{amount}","terms":{terms},"orders":0,"token":{token}}}}}"#
    )
}

/// alice's wallet as the node answers it: her 100.0000 psi and these
/// further rows held for her (`more`: the node has more of them than it
/// answered), and these rows she holds for others. The memos of the
/// transfers that wait are asked for, and answered: none is in the log.
fn answer_holding(subscription: u64, mine: &[String], more: bool, held_by_me: &[String]) {
    let psi = token_json(1, "psi", "psi", 4);
    let own = format!(
        r#"{{"node":{{"tokenId":1,"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0","amount":"1000000","terms":3,"orders":0,"token":{psi}}}}}"#
    );
    let mine: Vec<&str> = std::iter::once(own.as_str())
        .chain(mine.iter().map(String::as_str))
        .collect();
    answer_with(
        subscription,
        40,
        &format!(
            r#"{{"data":{{"mine":{{"edges":[{}],"pageInfo":{{"hasNextPage":{more}}}}},"heldByMe":{{"edges":[{}],"pageInfo":{{"hasNextPage":false}}}},"tokens":[]}}}}"#,
            mine.join(","),
            held_by_me.join(",")
        ),
    );
    for (asked, text) in queries() {
        assert!(
            text.contains("transfers(user: \"alice\", seqs: ["),
            "{text}"
        );
        let nulls = vec!["null"; text.matches("\", \"").count() + 1];
        reply(
            asked,
            OK,
            token_answer(&format!(r#""transfers":[{}]"#, nulls.join(","))),
        );
    }
    settle();
}

/// What an app with the read grant is told of alice's psi where 2.5 psi
/// bob sent wait for her in the node's answer, and the node says it has
/// `more` rows held for her than it answered, or not: her balance, what
/// waits, and that as text.
fn told_where_the_node_has(more: bool) -> serde_json::Value {
    let psi = token_json(1, "psi", "psi", 4);
    let subscription = start();
    answer_holding(
        subscription,
        &[waiting_edge(&psi, 1, "bob", "alice", 77, 25_000)],
        more,
        &[],
    );
    grant_reads("shop");
    let waits = Prepared::new(WAITS);
    let page = open_as(7, "shop", "shop", waits.request(ONE));
    let told = waits.read(&last(page).answer)["data"]["userBalances"][0].clone();
    serde_json::json!([told["units"], told["waiting"], told["waitingText"]])
}

/// What waits in the wallet's first answer from the node (before any
/// event) is said; and the other test's control.
#[test]
fn what_waited_before_the_wallet_was_opened_is_said() {
    assert_eq!(
        told_where_the_node_has(false),
        serde_json::json!([1_000_000, 25_000, "2.5000"])
    );
}

/// The fault this catches: a sum of the rows the wallet happens to hold
/// said as what waits, where the person has more rows than those (it
/// would say too little, and an app would tell the person nothing more
/// waits). Her balance is her own row, which the wallet holds: said.
#[test]
fn what_waits_is_not_said_where_the_wallet_does_not_hold_all_that_is_held_for_the_person() {
    assert_eq!(
        told_where_the_node_has(true),
        serde_json::json!([1_000_000, null, null])
    );
}

/// The wallet's table of waiting transfers holds what the person sent
/// beside what was sent to them, of every token. What waits of ONE token
/// is read by that token's key: its own rows, a page of sixteen at a
/// time, and no other token's.
///
/// WHAT IS COUNTED: the pages of that table the plugin reads to answer
/// (`plugin::waiting_reads`: the table is in the plugin's own memory, so
/// no host sees those reads).
///
/// The faults this catches: the sum made of a token's first page only;
/// the table walked from its start, or on to its end, for each token
/// asked (an app with the grant may ask for many tokens as often as it
/// likes).
#[test]
fn what_waits_of_a_token_is_read_by_the_tokens_key_and_no_other_tokens_rows_are_walked() {
    let (psi, gold) = (
        token_json(1, "psi", "psi", 4),
        token_json(9, "carol", "gold", 2),
    );
    let subscription = start();
    // Twenty transfers of psi alice sent wait on bob: the table's first
    // rows (a row's key begins with its token's number). Forty of gold, a
    // coin she never accepted, wait for her: 0.05 each.
    let sent: Vec<String> = (1..=20)
        .map(|tag| waiting_edge(&psi, 1, "alice", "bob", tag, 1))
        .collect();
    let came: Vec<String> = (1..=40)
        .map(|tag| waiting_edge(&gold, 9, "bob", "alice", 500 + tag, 5))
        .collect();
    answer_holding(subscription, &came, false, &sent);
    grant_reads("shop");
    let waits = Prepared::new(WAITS);
    let reads = tokens_client_plugin::plugin::waiting_reads;
    let told = |page: u64| waits.read(&last(page).answer)["data"]["userBalances"].clone();
    let of_gold =
        serde_json::json!({ "units": 0, "text": "0.00", "waiting": 200, "waitingText": "2.00" });
    let of_psi = serde_json::json!({ "units": 1_000_000, "text": "100.0000", "waiting": 0, "waitingText": "0.0000" });

    // gold: its forty rows are three pages (16, 16, 8), read from its
    // own first row; psi's twenty before them are not walked.
    let before = reads();
    let page = open_as(7, "shop", "shop", waits.request(r#"{"tokens":[9]}"#));
    // (She has not accepted gold and holds none: a token of which
    // something only waits is in the wallet's tables all the same, so
    // the node is asked nothing.)
    assert!(queries().is_empty());
    assert_eq!(told(page), serde_json::json!([of_gold]));
    assert_eq!(reads() - before, 3, "gold's rows, and no others");

    // psi: sixteen of her twenty rows, then the other four and gold's
    // first row, where the read ends; gold's other rows are not walked.
    let before = reads();
    let page = open_as(8, "shop", "shop", waits.request(ONE));
    assert_eq!(told(page), serde_json::json!([of_psi]));
    assert_eq!(reads() - before, 2, "psi's rows, and no others");

    // Both in one query: what each costs alone, and nothing more.
    let before = reads();
    let page = open_as(9, "shop", "shop", waits.request(r#"{"tokens":[9, 1]}"#));
    assert_eq!(told(page), serde_json::json!([of_gold, of_psi]));
    assert_eq!(reads() - before, 5);
}

/// The rows are what the node said. Two transfers whose amounts together
/// pass what a number holds are not a small sum, and not nothing.
///
/// (The two rows have terms under which their beneficiary may not take
/// them, which the service gives no waiting transfer: with a waiting
/// transfer's own terms the wallet's total of what is held for the
/// person, `tokens_core::view::View::holding`, adds the same two amounts
/// first and does not check: gofractally/psibase#3059.)
///
/// The fault this catches: a sum that wraps.
#[test]
fn a_sum_of_what_waits_that_no_number_holds_fails_in_words_and_never_wraps() {
    let psi = token_json(1, "psi", "psi", 4);
    let subscription = start();
    let (half, not_hers_to_take) = (1u64 << 63, terms::TRUSTEE_WITHDRAWS | terms::ALL_OR_NOTHING);
    answer_holding(
        subscription,
        &[
            waiting_edge_with(&psi, 1, "bob", "alice", 77, half, not_hers_to_take),
            waiting_edge_with(&psi, 1, "carol", "alice", 78, half, not_hers_to_take),
        ],
        false,
        &[],
    );
    grant_reads("shop");
    let waits = Prepared::new(WAITS);
    let page = open_as(7, "shop", "shop", waits.request(ONE));
    let said = waits.read(&last(page).answer);
    assert_eq!(
        said["data"]["userBalances"],
        serde_json::Value::Null,
        "{said}"
    );
    assert_eq!(
        said["errors"][0]["message"], "more of token 1 waits for you than can be counted",
        "{said}"
    );
}

/// alice pays 2.5 psi into what the shop holds for her.
fn deposited() -> Event {
    let (alice, shop) = (account("alice"), account("shop"));
    Event::Transferred {
        token: 1,
        seq: next_seq(),
        from: Addr::own(alice),
        from_terms: 0,
        to: Addr::tagged(shop, alice, 16, 5),
        to_terms: terms::DEFAULT,
        amount: 25000,
        flags: 0,
        memo: String::new(),
        data: vec![],
        by: alice,
    }
}

/// The person's balance of a token the wallet's tables do not hold is
/// read of the node: the token's details, then her one record of it.
///
/// The fault this catches: see `live_host::one_block_behind`, of the
/// second of those reads (the first is answered as of the event's block,
/// the balance from the block before).
#[test]
fn a_users_balance_answered_from_before_the_events_block_is_not_taken_and_is_read_again_with_the_next_update(
) {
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
    one_block_behind(
        subscription,
        page,
        |answer| balances.read(answer)["data"]["userBalances"].clone(),
        &[(details, &token), (record, &holds(500))],
        serde_json::json!([{ "units": 500, "text": "5.00" }]),
        deposited(),
        &[(details, &token, 42), (record, &holds(600), 41)],
        &[(details, &token), (record, &holds(750))],
        serde_json::json!([{ "units": 750, "text": "7.50" }]),
    );
}

/// WHICH TOKENS THE PERSON ACCEPTED OR REJECTED is of the wallet's own
/// tables, which the service's events keep: it is of the event's block
/// when the event is taken, and the node is asked nothing for it, so a
/// node that answers reads a block behind cannot make it older.
///
/// The fault this catches: the list made of a read of the node (which a
/// node a block behind answers from before the change), or the app told
/// the change only after something was read.
#[test]
fn the_accepted_tokens_change_with_the_event_itself_and_nothing_is_read_of_the_node() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let accepted =
        Prepared::new("{ acceptances(first: 100) { edges { node { tokenId state } } } }");
    let page = open_as(7, "shop", "shop", accepted.request("{}"));
    let shown =
        |answer: &[u8]| accepted.read(answer)["data"]["acceptances"]["edges"][0]["node"].clone();
    assert_eq!(
        shown(&last(page).answer),
        serde_json::json!({ "tokenId": 1, "state": "accepted" })
    );
    // alice sets psi to be refused, in block 42.
    let refused = Event::StateSet {
        account: account("alice"),
        token: 1,
        state: tokens_core::State::Reject,
    };
    block(subscription, 42, vec![refused]);
    assert_eq!(
        shown(&item(page).answer),
        serde_json::json!({ "tokenId": 1, "state": "rejected" })
    );
    assert_eq!(reads(), vec![], "nothing is read of the node for it");
    assert!(queries().is_empty(), "nor asked plainly");
}

/// The fault this catches: a field of the wallet's own view (the person's
/// lists, history, settings) answered to another app's plugin because it
/// may now open a live query.
#[test]
fn the_wallets_own_views_fields_are_not_another_apps_and_public_tokens_are() {
    let subscription = start();
    answer(subscription, 40);
    grant_reads("shop");
    let own = Prepared::new(
        "{ user liveness { state } balances(first: 100) { edges { node { amount } } } waiting(first: 100) { edges { node { amount } } } \
         heldForMe(first: 100) { edges { node { amount } } } mentioned { id } figures(first: 100) { edges { node { tokenName } } } \
         groups(token: 1, rows: 0) { title } token(id: 1) { label } findToken(name: \"psi\") { label } tokenStats(id: 1) { transfers } \
         issuedTokens(first: 100) { edges { node { id } } } acceptance(token: 1) { accepted } \
         addressAt(token: 1, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: 0) { amount } custody(token: 1, custodian: \"shop\", kind: 16) { held } \
         permissions(first: 100) { edges { node { app } } } readers(first: 100) { edges { node { app } } } \
         history(token: 0, first: 25) { edges { cursor } } \
         addressHistory(token: 1, trustee: \"alice\", beneficiary: \"alice\", kind: 0, tag: 0, first: 25) { edges { cursor } } }",
    );
    let page = open_as(7, "shop", "shop", own.request("{}"));
    let said = own.read(&item(page).answer);
    let fields = said["data"].as_object().expect("data");
    assert_eq!(fields.len(), 19);
    for (name, value) in fields {
        assert_eq!(
            *value,
            serde_json::Value::Null,
            "{name} was answered to another app: {said}"
        );
    }
    let errors = said["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 19, "{said}");
    for error in errors {
        assert_eq!(error["message"], "this is for the wallet's own view");
    }
    assert!(queries().is_empty(), "nothing is read for it");

    // What is public is told: several tokens, a miss null at its place.
    let tokens = Prepared::new("query($ids: [Int!]!) { tokens(ids: $ids) { id label precision } }");
    let page = open_as(8, "shop", "shop", tokens.request(r#"{"ids":[9,1]}"#));
    reply(queries()[0].0, OK, token_answer(r#""token":null"#));
    assert_eq!(
        tokens.read(&item(page).answer)["data"]["tokens"],
        serde_json::json!([null, { "id": 1, "label": "psi", "precision": 4 }])
    );

    // And the wallet's own view is not an app: it reads its own lists.
    let held = Prepared::new(HELD_BY);
    let page = open(9, held.request(ONE));
    let said = held.read(&item(page).answer);
    assert_eq!(said["data"]["heldBy"], serde_json::Value::Null);
    assert!(queries().is_empty());

    // No view of another app, and not the broker, opens one at all.
    for (n, from, origin) in [(10, "shop/view", "shop"), (11, "host", "shop")] {
        let request = open_as(n, from, origin, held.request(ONE));
        assert!(items(request).is_empty(), "{from}");
        if from != "host" {
            assert!(
                ended(request).unwrap().starts_with("not-the-caller"),
                "{from}"
            );
        }
    }
}

const TRANSFERS_WITH: &str = "query($after: UInt64) { transfersWith(token: 0, first: 3, after: $after) { edges { cursor node { seq time tokenId from { trustee beneficiary kind tag name } to { trustee beneficiary kind tag name } units amount flags by memo data sentMemo } } pageInfo { hasNextPage endCursor } } }";

/// An address as these tests write it: trustee, beneficiary, kind, tag.
type Place = (&'static str, &'static str, u8, u64);
const ALICE: Place = ("alice", "alice", 0, 0);
const BOB: Place = ("bob", "bob", 0, 0);
const AT_THE_SHOP: Place = ("shop", "alice", 16, 5);
const AT_THE_BANK: Place = ("bank", "alice", 16, 5);

/// One entry of alice's history as the node answers it: `amount` of token
/// 1 moved from one address to another, by alice.
fn entry(seq: u64, from: Place, to: Place, amount: u64, memo: &str, data: &[u8]) -> String {
    let place = |(trustee, beneficiary, kind, tag): Place| {
        format!(
            r#"{{"trustee":"{trustee}","beneficiary":"{beneficiary}","kind":{kind},"tag":"{tag}"}}"#
        )
    };
    // (The data as the node's text door writes it: the list of the
    // bytes' numbers.)
    let data = serde_json::json!(data);
    format!(
        r#"{{"cursor":"{seq}","node":{{"seq":"{seq}","transfer":{{"time":"2026-12-18T00:00:00Z","tokenId":1,"from":{},"to":{},"amount":"{amount}","flags":0,"memo":"{memo}","by":"alice","data":{data},"waited":null}}}}}}"#,
        place(from),
        place(to)
    )
}

/// A page of alice's history as the members of the node's answer: these
/// entries (newest first), whether older ones follow, and the number of
/// the last entry the service read.
fn history_page(entries: &[String], more: bool, end: u64) -> String {
    format!(
        r#""history":{{"edges":[{}],"pageInfo":{{"hasPreviousPage":{more},"endCursor":"{end}"}}}},"headBlock":40"#,
        entries.join(",")
    )
}

/// The same entry as an app's open list has it.
fn told(
    seq: u64,
    from: Place,
    to: Place,
    units: u64,
    amount: &str,
    memo: &str,
    data: &[u8],
) -> serde_json::Value {
    let place = |(trustee, beneficiary, kind, tag): Place| serde_json::json!({ "trustee": trustee, "beneficiary": beneficiary, "kind": kind, "tag": tag, "name": "" });
    serde_json::json!({
        "cursor": seq.to_string(),
        "node": {
            "seq": seq.to_string(),
            "time": (seq >> 32) as u32,
            "tokenId": 1,
            "from": place(from),
            "to": place(to),
            "units": units,
            "amount": amount,
            "flags": 0,
            "by": "alice",
            "memo": memo,
            "data": data,
            "sentMemo": "",
        },
    })
}

/// The fault this catches: an app's open list of its transfers holding a
/// transfer of the person's with another app or with nobody's app (the
/// app taken from anything but the broker's word for who asks, or two
/// apps' lists answered from one read); the list keeping its old answer
/// after the person moved funds (the app would have to ask again); an
/// older page read again; the page after an entry not asked by that
/// entry's number; the list read again for what is no movement.
#[test]
fn an_apps_open_list_of_its_transfers_is_its_own_alone_and_its_newest_page_follows_the_person() {
    let subscription = start();
    answer(subscription, 40);
    let transfers = Prepared::new(TRANSFERS_WITH);
    let (first, deposit, lunch, take_out) = (next_seq(), next_seq(), next_seq(), next_seq());
    let its_newest = |app: &str| {
        if app == "shop" {
            told(
                deposit,
                ALICE,
                AT_THE_SHOP,
                25_000,
                "2.5000",
                "deposit",
                &[0x0a, 0x1f],
            )
        } else {
            told(
                take_out,
                AT_THE_BANK,
                ALICE,
                990_000,
                "99.0000",
                "take-out",
                &[],
            )
        }
    };
    let newest = [
        entry(take_out, AT_THE_BANK, ALICE, 990_000, "take-out", &[]),
        entry(lunch, ALICE, BOB, 30_000, "lunch", &[]),
        entry(
            deposit,
            ALICE,
            AT_THE_SHOP,
            25_000,
            "deposit",
            &[0x0a, 0x1f],
        ),
    ];
    // Each app opens its list (the bank's on a chain of messages another
    // app's page began): one page of alice's history is read for each,
    // and each is told its own transfers of it.
    for (n, app, origin) in [(7, "shop", "shop"), (8, "bank", "exchange")] {
        let page = open_as(n, app, origin, transfers.request("{}"));
        let asked = queries();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(
            asked[0].1.contains(r#"history(user: "alice", last: 3)"#)
                && asked[0].1.contains(" data ")
                && !asked[0].1.contains("before:")
                && !asked[0].1.contains(app),
            "{asked:?}"
        );
        reply(
            asked[0].0,
            OK,
            token_answer(&history_page(&newest, true, deposit)),
        );
        assert_eq!(
            transfers.read(&item(page).answer)["data"]["transfersWith"],
            serde_json::json!({
                "edges": [its_newest(app)],
                // (The last entry READ: for the bank, not one of its own.)
                "pageInfo": { "hasNextPage": true, "endCursor": deposit.to_string() },
            }),
            "{app}"
        );
    }
    assert_eq!(presented(), 0, "nobody is asked anything for a query");

    // The page after the last entry read: asked with that entry's number.
    let older = open_as(
        9,
        "shop",
        "shop",
        transfers.request(&format!(r#"{{"after":"{deposit}"}}"#)),
    );
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].1.contains(&format!("before: \"{deposit}\"")),
        "{asked:?}"
    );
    reply(
        asked[0].0,
        OK,
        token_answer(&history_page(
            &[entry(first, AT_THE_SHOP, ALICE, 5_000, "", &[])],
            false,
            first,
        )),
    );
    assert_eq!(
        transfers.read(&item(older).answer)["data"]["transfersWith"],
        serde_json::json!({
            "edges": [told(first, AT_THE_SHOP, ALICE, 5_000, "0.5000", "", &[])],
            "pageInfo": { "hasNextPage": false, "endCursor": first.to_string() },
        })
    );

    // Something that is no movement changed: no list is read again.
    tokens_client_plugin::live::announce(true);
    settle();
    assert!(
        queries().is_empty(),
        "an app's transfers are not read again for a setting"
    );

    // alice deposits with the shop again, on the wallet's own page: the
    // newest page of each open list is read again, the older page never.
    let again = deposited();
    let Event::Transferred { seq: second, .. } = &again else {
        unreachable!()
    };
    let second = *second;
    block(subscription, 42, vec![again]);
    let asked = queries();
    assert_eq!(asked.len(), 2, "one read for each open list: {asked:?}");
    for (request, text) in &asked {
        assert!(!text.contains("before:"), "{asked:?}");
        reply(
            *request,
            OK,
            token_answer(&history_page(
                &[
                    entry(second, ALICE, AT_THE_SHOP, 25_000, "", &[]),
                    newest[0].clone(),
                    newest[1].clone(),
                ],
                true,
                lunch,
            )),
        );
    }
    assert_eq!(
        transfers.read(&item(7).answer)["data"]["transfersWith"],
        serde_json::json!({
            "edges": [told(second, ALICE, AT_THE_SHOP, 25_000, "2.5000", "", &[])],
            "pageInfo": { "hasNextPage": true, "endCursor": lunch.to_string() },
        })
    );
    assert_eq!(
        transfers.read(&item(8).answer)["data"]["transfersWith"]["edges"],
        serde_json::json!([its_newest("bank")]),
        "the shop's new deposit is not the bank's"
    );
    assert!(
        items(older).is_empty(),
        "a page after an entry is read once"
    );
}

/// The fault this catches: an app's open list of ONE token read as its
/// list of every token (the token the query names lost on the way to the
/// node): the app would be told its transfers of other tokens in a list
/// it asked of one.
#[test]
fn an_apps_open_list_of_one_token_is_read_of_that_token() {
    let subscription = start();
    answer(subscription, 40);
    let of_one = Prepared::new("{ transfersWith(token: 1, first: 3) { edges { cursor } } }");
    let page = open_as(7, "shop", "shop", of_one.request("{}"));
    let asked = queries();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0]
            .1
            .contains(r#"history(user: "alice", last: 3, tokenId: 1)"#),
        "{asked:?}"
    );
    let deposit = next_seq();
    reply(
        asked[0].0,
        OK,
        token_answer(&history_page(
            &[entry(deposit, ALICE, AT_THE_SHOP, 25_000, "", &[])],
            false,
            deposit,
        )),
    );
    assert_eq!(
        of_one.read(&item(page).answer)["data"]["transfersWith"]["edges"],
        serde_json::json!([{ "cursor": deposit.to_string() }])
    );
}

/// The fault this catches: see `live_host::one_block_behind`, of the read
/// of an app's transfers (a page of the person's history).
#[test]
fn an_apps_transfers_answered_from_before_the_events_block_are_not_taken_and_are_read_again() {
    host_stamps();
    let subscription = start();
    answer(subscription, 40);
    let transfers = Prepared::new(TRANSFERS_WITH);
    let page = open_as(7, "shop", "shop", transfers.request("{}"));
    let (first, stale) = (next_seq(), next_seq());
    let change = deposited();
    let Event::Transferred { seq: second, .. } = &change else {
        unreachable!()
    };
    let second = *second;
    let one = entry(first, ALICE, AT_THE_SHOP, 5_000, "one", &[]);
    let list = "history(user: \"alice\", last: 3)";
    one_block_behind(
        subscription,
        page,
        |answer| transfers.read(answer)["data"]["transfersWith"]["edges"].clone(),
        &[(list, &history_page(&[one.clone()], false, first))],
        serde_json::json!([told(first, ALICE, AT_THE_SHOP, 5_000, "0.5000", "one", &[])]),
        change,
        &[(
            list,
            &history_page(
                &[
                    entry(stale, ALICE, AT_THE_SHOP, 7_000, "of block 41", &[]),
                    one.clone(),
                ],
                false,
                first,
            ),
            41,
        )],
        &[(
            list,
            &history_page(
                &[
                    entry(second, ALICE, AT_THE_SHOP, 25_000, "two", &[]),
                    one.clone(),
                ],
                false,
                first,
            ),
        )],
        serde_json::json!([
            told(second, ALICE, AT_THE_SHOP, 25_000, "2.5000", "two", &[]),
            told(first, ALICE, AT_THE_SHOP, 5_000, "0.5000", "one", &[]),
        ]),
    );
}

/// The fault this catches: the wallet's own view answered an app's list
/// (it has no app's account: it reads the person's whole history as
/// `history`); a visitor's wallet reading somebody's history, or failing
/// in words that are not the ones an app looks for.
#[test]
fn an_apps_transfers_are_not_the_wallets_own_views_and_not_a_visitors() {
    let subscription = start();
    answer(subscription, 40);
    let transfers = Prepared::new(TRANSFERS_WITH);
    let page = open(7, transfers.request("{}"));
    let said = transfers.read(&item(page).answer);
    assert_eq!(said["data"]["transfersWith"], serde_json::Value::Null);
    assert_eq!(
        said["errors"][0]["message"],
        tokens_client_plugin::live::FOR_AN_APP
    );
    assert!(queries().is_empty(), "nothing is read for it");

    start_signed_out();
    let page = open_as(8, "shop", "shop", transfers.request("{}"));
    let said = transfers.read(&item(page).answer);
    assert_eq!(said["data"]["transfersWith"], serde_json::Value::Null);
    assert_eq!(said["errors"][0]["message"], "not-signed-in");
    assert!(queries().is_empty(), "nothing is read for a visitor");
    let refused = call_as(
        9,
        "shop",
        "shop",
        "transfers_with_app",
        psio::to_pssz(&(0u32, psibase_client_plugin::Page::first(10))),
    )
    .expect_err("nobody is signed in");
    // (The kind, which an app's plugin can tell apart, then the wallet's
    // own sentence.)
    assert_eq!(refused, "not-signed-in: Sign in first");
    assert!(queries().is_empty(), "nothing is read for a visitor's call");
}
