//! The plugin's live queries (`live(query)`): a prepared query answered
//! from the account's picture, which is started from ONE subscription's
//! answer (the service's `accountView`). The first answer is what the
//! service said; every query after it is answered from what is held; and
//! nobody but the nft app's own view is answered. No node and no broker: a
//! host is played here, and it counts what it is asked.

mod common;

use common::{mine, some_nfts, Host, Prepared, MINE, VIEW};
use serde_json::{json, Value};

#[test]
fn the_first_answer_is_what_the_services_account_view_said() {
    let mut host = Host::start();
    some_nfts(&mut host);
    let said = host.node.view("alice");
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    let items = host.items(page);
    // ONE subscription, whose query is the service's `accountView` of the
    // signed-in account: its answer is the start.
    assert_eq!(host.subscribed.len(), 1);
    assert!(
        host.subscribed[0].contains(r#"accountView(user: "alice")"#),
        "{}",
        host.subscribed[0]
    );
    // The first answer: what the service said, as of the block it said it
    // at. Who made each NFT is not in `accountView`: empty until it is known.
    let first = &items[0];
    assert_eq!(
        (first.block, first.pending, first.followed),
        (40, false, true)
    );
    assert_eq!(
        query.read(&first.answer),
        json!({"data": {"mine": mine("alice", &said, &Default::default(), false)}})
    );
    // Then with who made each: the same otherwise.
    assert_eq!(items.len(), 2, "{items:?}");
    let answer = query.read(&items[1].answer);
    assert_eq!(
        answer,
        json!({"data": {"mine": mine("alice", &said, &host.node.nfts, false)}})
    );
    // (What that is, spelled out once.)
    assert_eq!(
        answer["data"]["mine"],
        json!({
            "account": "alice",
            "owned": [
                {"id": 3, "issuer": "alice", "offeredTo": ""},
                {"id": 5, "issuer": "alice", "offeredTo": "bob"},
                {"id": 8, "issuer": "carol", "offeredTo": ""},
            ],
            "incoming": [{"id": 9, "issuer": "bob", "from": "bob", "to": "alice"}],
            "outgoing": [{"id": 5, "issuer": "alice", "from": "alice", "to": "bob"}],
            "autoAccept": false,
            "more": false,
        })
    );
    // THE ISSUERS: the NFTs the account owns from ONE page of its own list
    // (no read for each), the one on offer to it by its id. Read once.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[0].contains(r#"nfts(user: "alice", first: 100)"#),
        "{}",
        host.reads[0]
    );
    assert!(
        host.reads[1].contains("nftDetails(nftId: 9)") && !host.reads[1].contains("nftId: 3"),
        "{}",
        host.reads[1]
    );
    // Nothing changed: nothing more is said, and nothing more is asked.
    for _ in 0..3 {
        host.chain(|_| vec![]);
    }
    assert!(host.items(page).is_empty());
    assert_eq!(
        (host.reads.len(), host.subscriptions.len(), host.pauses),
        (2, 1, 0)
    );
    // No view was sent an event to read by: the plugin has none.
    assert_eq!(host.events, Vec::<String>::new());
}

#[test]
fn queries_after_the_first_are_answered_from_what_is_held_and_the_node_is_not_asked() {
    let mut host = Host::start();
    some_nfts(&mut host);
    let all = Prepared::new(MINE);
    let page = host.open("nft", VIEW, all.request());
    let whole = all.read(&host.last(page).answer)["data"]["mine"].clone();
    let (reads, subscriptions) = (host.reads.len(), host.subscriptions.len());
    assert_eq!(subscriptions, 1);

    // The same query from a second view: the same answer.
    let again = host.open("nft", VIEW, all.request());
    assert_eq!(all.read(&host.item(again).answer)["data"]["mine"], whole);
    // Subsets of it: each is answered at once, with that part of the whole.
    let pick = |from: &Value, fields: &[&str]| -> Value {
        let mut rows = vec![];
        for row in from.as_array().unwrap() {
            let mut part = serde_json::Map::new();
            for field in fields {
                part.insert(field.to_string(), row[*field].clone());
            }
            rows.push(Value::Object(part));
        }
        Value::Array(rows)
    };
    let subsets = [
        (
            "{ mine { autoAccept } }",
            json!({"autoAccept": whole["autoAccept"]}),
        ),
        (
            "{ mine { owned { id } } }",
            json!({"owned": pick(&whole["owned"], &["id"])}),
        ),
        (
            "{ mine { owned { offeredTo issuer } more } }",
            json!({"owned": pick(&whole["owned"], &["offeredTo", "issuer"]), "more": whole["more"]}),
        ),
        (
            "{ mine { incoming { id from } outgoing { to } account } }",
            json!({
                "incoming": pick(&whole["incoming"], &["id", "from"]),
                "outgoing": pick(&whole["outgoing"], &["to"]),
                "account": "alice",
            }),
        ),
    ];
    for (text, part) in subsets {
        let subset = Prepared::new(text);
        let opened = host.open("nft", VIEW, subset.request());
        let item = host.item(opened);
        assert_eq!(
            subset.read(&item.answer),
            json!({"data": {"mine": part}}),
            "{text}"
        );
        assert_eq!((item.block, item.pending, item.followed), (40, false, true));
    }
    // NOTHING WAS ASKED OF THE NODE for any of them: no read, and no
    // second subscription.
    assert_eq!(
        (host.reads.len(), host.subscriptions.len()),
        (reads, subscriptions),
        "{:?}",
        host.reads
    );
    assert!(host.items(page).is_empty());
}

#[test]
fn an_account_with_nothing_is_answered_empty_lists_and_no_issuer_is_asked_for() {
    let mut host = Host::start();
    host.node.mint(2, "carol");
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    assert_eq!(
        query.read(&host.item(page).answer)["data"]["mine"],
        json!({"account": "alice", "owned": [], "incoming": [], "outgoing": [], "autoAccept": null, "more": false})
    );
    assert!(host.reads.is_empty(), "{:?}", host.reads);
}

#[test]
fn a_start_that_came_back_full_says_there_is_more() {
    let mut host = Host::start();
    // (The service gives at most 1000 of each list, and so does the one
    // played here: the account has one more.)
    for nft in 1..=1001 {
        host.node.mint(nft, "alice");
    }
    let query = Prepared::new("{ mine { owned { id issuer } more } }");
    let page = host.open("nft", VIEW, query.request());
    let answer = query.read(&host.last(page).answer);
    let owned = answer["data"]["mine"]["owned"].as_array().unwrap();
    assert_eq!(owned.len(), 1000);
    assert_eq!(answer["data"]["mine"]["more"], true);
    // Who made each of the thousand: from the account's own list, a page
    // at a time (ten pages of a hundred), not one read for each.
    assert!(owned.iter().all(|row| row["issuer"] == "alice"), "{answer}");
    assert_eq!(host.reads.len(), 10, "{:?}", host.reads.len());
    assert!(host.reads.iter().all(|read| read.contains("nfts(user:")));
    // One fewer: all of them are held, and the answer says so.
    // (Another instance of the plugin: a thread of its own.)
    let fewer = std::thread::spawn(|| {
        let mut host = Host::start();
        for nft in 1..=999 {
            host.node.mint(nft, "alice");
        }
        let query = Prepared::new("{ mine { owned { id } more } }");
        let page = host.open("nft", VIEW, query.request());
        query.read(&host.last(page).answer)
    });
    let answer = fewer.join().unwrap();
    assert_eq!(
        answer["data"]["mine"]["owned"].as_array().unwrap().len(),
        999
    );
    assert_eq!(answer["data"]["mine"]["more"], false);
}

#[test]
fn only_the_nft_apps_own_view_is_answered_and_for_nobody_else_is_the_node_asked() {
    let mut host = Host::start();
    some_nfts(&mut host);
    let query = Prepared::new(MINE);
    // Not opened for: another app's view, the host, this app's own plugin,
    // another app's plugin (on its own page, or on a request a third app's
    // view started), the nft view's name on a request another app's view
    // started.
    for (origin, from) in [
        ("shop", "shop/view"),
        ("nft", "host"),
        ("nft", "nft"),
        ("shop", "shop"),
        ("forum", "shop"),
        ("nft", "shop"),
        ("shop", VIEW),
        ("shop/view", "shop/view"),
        ("host", "host"),
        ("", "host"),
    ] {
        let refused = host.open(origin, from, query.request());
        assert!(host.items(refused).is_empty(), "{from} on {origin}");
        assert!(
            host.ended(refused)
                .is_some_and(|why| why.contains("a live query is opened by the nft app's own view")),
            "{from} on {origin}"
        );
    }
    // Nothing was asked of the node for any of them.
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 0));
    // The nft app's own view: answered.
    let own = host.open("nft", VIEW, query.request());
    assert_eq!(
        query.read(&host.last(own).answer)["data"]["mine"]["account"],
        "alice"
    );
    assert!(host.ended(own).is_none());
}

#[test]
fn with_nobody_signed_in_the_field_fails_and_the_node_is_not_asked() {
    let mut host = Host::start_as("");
    let query = Prepared::new(MINE);
    let page = host.open("nft", VIEW, query.request());
    let item = host.item(page);
    let answer = query.read(&item.answer);
    assert_eq!(answer["data"], json!({ "mine": null }), "{answer}");
    assert_eq!(answer["errors"][0]["message"], "not-signed-in");
    assert_eq!((item.block, item.pending, item.followed), (0, false, false));
    assert_eq!((host.reads.len(), host.subscriptions.len()), (0, 0));
}

#[test]
fn when_no_query_is_open_any_more_the_subscription_is_let_go_of_and_the_next_starts_anew() {
    let mut host = Host::start();
    some_nfts(&mut host);
    let query = Prepared::new("{ mine { owned { id } } }");
    let page = host.open("nft", VIEW, query.request());
    host.items(page);
    let reads = host.reads.len();
    host.withdraw(page);
    // The chain moves on while nobody looks: alice mints 11.
    host.chain(|node| vec![node.mint(11, "alice")]);
    assert_eq!(host.subscriptions.len(), 1);
    // Opened again: a new subscription, whose answer has it. Who made the
    // NFTs seen before is held and not read again; who made 11 is asked.
    let page = host.open("nft", VIEW, query.request());
    assert_eq!(
        query.read(&host.last(page).answer)["data"]["mine"]["owned"],
        json!([{"id": 3}, {"id": 5}, {"id": 8}, {"id": 11}])
    );
    assert_eq!(host.subscriptions.len(), 2);
    assert_eq!(host.reads.len(), reads + 1, "{:?}", host.reads);
}
