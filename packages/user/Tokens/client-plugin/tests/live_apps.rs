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
