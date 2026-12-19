//! The plugin's live queries with a played host: what a query selects is
//! read once and then answered from memory; the service's events keep it
//! current with nothing read; who may open one; what is said while the
//! node sends no events; what the person holds at psi, from the wallet.

mod common;

use common::*;
use psi_core::ui::PsiUi;
use psibase_client_plugin::host::Update;
use serde_json::json;

fn totals(reserves: u64, sold: u64, redeemed: u64) -> PsiUi {
    PsiUi::Totals {
        reserves,
        sold,
        redeemed,
        paid_lines: 0,
        paid_btc: 0,
        minted_lines: 5,
        minted_redeem: 0,
        minted_btc: 7,
        btc: 0,
    }
}

/// A node with two pools and its totals.
fn two_pools() -> Host {
    let mut host = Host::start();
    host.node.totals.extend([
        ("reserves", 300 * UNIT),
        ("sold", 2 * FOR_SALE),
        ("redeemed", 100 * UNIT),
        ("mintedLines", 5),
        ("mintedBtc", 7),
    ]);
    host.node.pools.insert((0, 12), (300 * UNIT, FOR_SALE));
    host.node.pools.insert((1, 1), (50 * UNIT, FOR_SALE));
    host
}

#[test]
fn what_a_query_selects_is_read_once_and_then_answered_from_memory() {
    let mut host = two_pools();
    let all = Prepared::new("{ config { token btc precision terms forSale btcRate } totals { reserves owed minted } pools(from: 0, to: 1) { closing term paid bonds closesAt maturesAt } }");
    let page = host.open(&all);
    let item = host.shown(page);
    assert_eq!(
        all.data(&item),
        json!({
            "config": { "token": PSI, "btc": BTC, "precision": 4, "terms": [1, 3, 6, 12, 24, 60, 120], "forSale": FOR_SALE, "btcRate": BTC_RATE },
            // Derived: what is owed is what was sold less what was redeemed; what was issued, the three together.
            "totals": { "reserves": 300 * UNIT, "owed": 2 * FOR_SALE - 100 * UNIT, "minted": 12 },
            "pools": [
                { "closing": 0, "term": 12, "paid": 300 * UNIT, "bonds": FOR_SALE, "closesAt": ANCHOR, "maturesAt": ANCHOR + 12 * PERIOD },
                { "closing": 1, "term": 1, "paid": 50 * UNIT, "bonds": FOR_SALE, "closesAt": ANCHOR + PERIOD, "maturesAt": ANCHOR + 2 * PERIOD },
            ],
        })
    );
    assert!(item.followed && !item.pending);
    // One query to the node for all of it.
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);

    // Queries that select less of the same are answered from what is held: nothing is sent.
    let less = Prepared::new("{ totals { reserves } pools(from: 0, to: 0) { paid } }");
    let second = host.open(&less);
    assert_eq!(
        less.data(&host.shown(second)),
        json!({ "totals": { "reserves": 300 * UNIT }, "pools": [{ "paid": 300 * UNIT }] })
    );
    let least = Prepared::new("{ config { token } }");
    let third = host.open(&least);
    assert_eq!(
        least.data(&host.shown(third)),
        json!({ "config": { "token": PSI } })
    );
    assert_eq!(host.reads.len(), 1);
    // ONE subscription for all of them, and no pause was asked for.
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));

    // A query that selects more has the whole of what it lacks read: the closing it does not hold.
    let more = Prepared::new("{ pools(from: 1, to: 2) { closing } }");
    let fourth = host.open(&more);
    assert_eq!(
        more.data(&host.shown(fourth)),
        json!({ "pools": [{ "closing": 1 }] })
    );
    assert_eq!(host.reads.len(), 2);
    assert!(
        host.reads[1].contains("pools(from: 2, to: 2)") && !host.reads[1].contains("config"),
        "{}",
        host.reads[1]
    );
}

#[test]
fn a_line_read_from_the_node_is_held_whole_and_follows_its_event() {
    let mut host = two_pools();
    host.node.lines = vec![
        json!({ "id": 1, "trustee": "psi", "beneficiary": "carol", "kind": 16, "tag": 0, "rate": 70 * UNIT, "since": 9_000, "carried": 3 * UNIT, "paidSince": UNIT, "paid": 5 * UNIT, "minted": 2 * UNIT }),
    ];
    let query = Prepared::new(
        "{ lines { id trustee beneficiary kind tag rate since carried paidSince paid minted } }",
    );
    let page = host.open(&query);
    assert_eq!(
        query.data(&host.shown(page))["lines"],
        json!(host.node.lines)
    );
    let reads = host.reads.len();
    // The line is paid what it was due: its event says the whole line.
    let to = psibase::services::tokens::Address::held(account("psi"), account("carol"), 16u8);
    host.next_block(vec![PsiUi::Line {
        id: 1,
        to,
        rate: 70 * UNIT,
        since: 9_000,
        carried: 3 * UNIT,
        paid_since: 4 * UNIT,
        paid: 8 * UNIT,
        minted: 2 * UNIT,
    }]);
    assert_eq!(
        query.data(&host.shown(page))["lines"],
        json!([{ "id": 1, "trustee": "psi", "beneficiary": "carol", "kind": 16, "tag": 0, "rate": 70 * UNIT, "since": 9_000, "carried": 3 * UNIT, "paidSince": 4 * UNIT, "paid": 8 * UNIT, "minted": 2 * UNIT }])
    );
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn the_services_events_keep_what_is_held_current_and_nothing_is_read() {
    let mut host = two_pools();
    let query = Prepared::new("{ totals { reserves owed } pools(from: 0, to: 1) { closing term paid } lines { id beneficiary rate paid } }");
    let page = host.open(&query);
    host.shown(page);
    let reads = host.reads.len();

    // Somebody paid 100 psi into a pool: the pool's event and the totals'.
    host.next_block(vec![
        PsiUi::Pool {
            closing: 0,
            term: 12,
            paid: 400 * UNIT,
            bonds: FOR_SALE,
        },
        totals(400 * UNIT, 2 * FOR_SALE, 100 * UNIT),
    ]);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item),
        json!({
            "totals": { "reserves": 400 * UNIT, "owed": 2 * FOR_SALE - 100 * UNIT },
            "pools": [{ "closing": 0, "term": 12, "paid": 400 * UNIT }, { "closing": 1, "term": 1, "paid": 50 * UNIT }],
            "lines": [],
        })
    );
    assert_eq!(item.block, host.node.block);

    // A pool that had none, of a closing that is held: a new row. A budget line set: a new line.
    let to = psibase::services::tokens::Address::held(account("psi"), account("carol"), 16u8);
    host.next_block(vec![
        PsiUi::Pool {
            closing: 1,
            term: 3,
            paid: UNIT,
            bonds: FOR_SALE,
        },
        PsiUi::Line {
            id: 2,
            to,
            rate: 70 * UNIT,
            since: 9_000,
            carried: 0,
            paid_since: 0,
            paid: 0,
            minted: 0,
        },
    ]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        data["pools"],
        json!([{ "closing": 0, "term": 12, "paid": 400 * UNIT }, { "closing": 1, "term": 1, "paid": 50 * UNIT }, { "closing": 1, "term": 3, "paid": UNIT }])
    );
    assert_eq!(
        data["lines"],
        json!([{ "id": 2, "beneficiary": "carol", "rate": 70 * UNIT, "paid": 0 }])
    );

    // An event of a closing nobody selected is dropped; so is the same event said twice (it says whole values).
    host.next_block(vec![
        PsiUi::Pool {
            closing: 7,
            term: 1,
            paid: 5,
            bonds: FOR_SALE,
        },
        PsiUi::Pool {
            closing: 1,
            term: 3,
            paid: UNIT,
            bonds: FOR_SALE,
        },
    ]);
    assert!(host.items(page).is_empty());
    // What is no event of psi changes nothing.
    let block = host.node.block + 1;
    host.update(Update {
        block,
        answer: None,
        events: vec![said_by("other", totals(1, 1, 1)), vec![1, 2, 3]],
    });
    assert!(host.items(page).is_empty());

    assert_eq!(
        host.reads.len(),
        reads,
        "an event caused a read: {:?}",
        &host.reads[reads..]
    );
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));
}

#[test]
fn the_persons_own_payments_follow_their_events() {
    let mut host = Host::start();
    host.node.pools.insert((0, 12), (400 * UNIT, FOR_SALE));
    host.node
        .bids
        .entry("alice".into())
        .or_default()
        .insert((0, 12), 100 * UNIT);
    host.node
        .bids
        .entry("bob".into())
        .or_default()
        .insert((0, 12), 300 * UNIT);
    host.node.days.insert(95, (4_000, BTC_RATE));
    host.node
        .btc_bids
        .entry("alice".into())
        .or_default()
        .insert(95, 1_000);
    let query = Prepared::new("{ me { account bids { closing term paid bonds closesAt maturesAt maturity } moreBids btcBids { day paid psi endsAt } moreBtcBids } }");
    let page = host.open(&query);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item),
        json!({ "me": {
            "account": "alice",
            // Derived: a quarter of the pool's psi is hers, so a quarter of its bonds; a quarter of the day's btc, so of its psi.
            "bids": [{ "closing": 0, "term": 12, "paid": 100 * UNIT, "bonds": FOR_SALE / 4, "closesAt": ANCHOR, "maturesAt": ANCHOR + 12 * PERIOD, "maturity": 12 }],
            "moreBids": false,
            "btcBids": [{ "day": 95, "paid": 1_000, "psi": BTC_RATE / 4, "endsAt": 96 * DAY }],
            "moreBtcBids": false,
        } })
    );
    // (What anybody may read, and her own in a query of its own.)
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[1].contains(r#"bids(account: "alice")"#) && !host.reads[0].contains("bids(")
    );
    let reads = host.reads.len();

    // Another's payment into her pool: everybody is told the pool's totals, and her bonds are fewer.
    host.next_block(vec![
        PsiUi::Pool {
            closing: 0,
            term: 12,
            paid: 800 * UNIT,
            bonds: FOR_SALE,
        },
        PsiUi::Day {
            day: 95,
            btc: 8_000,
            psi: BTC_RATE,
        },
    ]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        (
            &data["me"]["bids"][0]["bonds"],
            &data["me"]["btcBids"][0]["psi"]
        ),
        (&json!(FOR_SALE / 8), &json!(BTC_RATE / 8))
    );

    // Her own payment from another device into a pool she had nothing in: the pool's event, then hers.
    let alice = account("alice");
    host.next_block(vec![
        PsiUi::Pool {
            closing: 0,
            term: 1,
            paid: 40 * UNIT,
            bonds: FOR_SALE,
        },
        PsiUi::Bid {
            account: alice,
            closing: 0,
            term: 1,
            paid: 10 * UNIT,
        },
    ]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        data["me"]["bids"][0],
        json!({ "closing": 0, "term": 1, "paid": 10 * UNIT, "bonds": FOR_SALE / 4, "closesAt": ANCHOR, "maturesAt": ANCHOR + PERIOD, "maturity": 1 })
    );
    assert_eq!(data["me"]["bids"].as_array().unwrap().len(), 2);

    // Taken: the row is gone.
    host.next_block(vec![
        PsiUi::Bid {
            account: alice,
            closing: 0,
            term: 12,
            paid: 0,
        },
        PsiUi::BtcBid {
            account: alice,
            day: 95,
            paid: 0,
        },
    ]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        (
            data["me"]["bids"].as_array().unwrap().len(),
            &data["me"]["btcBids"]
        ),
        (1, &json!([]))
    );

    assert_eq!(
        host.reads.len(),
        reads,
        "an event caused a read: {:?}",
        &host.reads[reads..]
    );
}

#[test]
fn what_is_the_persons_own_is_for_a_person() {
    // Nobody is signed in: `me` fails, and what anybody may read is answered.
    let mut host = Host::start_as("");
    host.node.totals.insert("reserves", 9);
    let query = Prepared::new("{ totals { reserves } me { account } }");
    let page = host.open(&query);
    let answer = query.read(&host.shown(page).answer);
    assert_eq!(
        answer["data"],
        json!({ "totals": { "reserves": 9 }, "me": null })
    );
    assert_eq!(answer["errors"][0]["message"], json!("not-signed-in"));
    assert!(host.reads.iter().all(|read| !read.contains("bids(")));

    // The node does not take the session for hers: `me` fails in the service's words, and the rest is answered.
    let mut host = Host::start();
    host.node.no_session = true;
    host.node.totals.insert("reserves", 9);
    let page = host.open(&query);
    let answer = query.read(&host.shown(page).answer);
    assert_eq!(
        answer["data"],
        json!({ "totals": { "reserves": 9 }, "me": null })
    );
    assert!(
        answer["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("the account itself"),
        "{answer}"
    );
    assert_eq!(host.ended(page), None);
}

#[test]
fn a_live_query_is_opened_by_psis_own_view_and_nobody_else() {
    let mut host = Host::start();
    let query = Prepared::new("{ totals { reserves } }");
    let body = || psio::to_pssz(&(query.request("{}"),));
    for (origin, from) in [
        ("other", "other/view"),
        ("other", "other"),
        ("psi", "other"),
        ("other", VIEW),
    ] {
        assert_eq!(
            host.call_on(origin, from, "live", body()),
            Err(psi_client_plugin::api::NOT_YOURS.to_string()),
            "{origin} {from}"
        );
    }
    assert!(host.reads.is_empty() && host.subscriptions.is_empty());
}

#[test]
fn while_the_node_sends_no_events_nothing_is_read_as_time_passes() {
    let mut host = two_pools();
    host.hold_subscriptions = true;
    let query = Prepared::new("{ pools(from: 0, to: 0) { paid } }");
    let page = host.open(&query);
    // Asked for and not yet heard of: what is held was read just now.
    assert!(host.shown(page).followed);
    assert_eq!(host.reads.len(), 1);

    // The node answers and has no place for another subscriber.
    host.answer_subscription();
    host.end_subscription("no-place");
    let item = host.shown(page);
    assert!(!item.followed);
    assert_eq!(
        query.data(&item),
        json!({ "pools": [{ "paid": 300 * UNIT }] })
    );
    // The plugin subscribed again at once, asked for no pause, and read nothing.
    assert_eq!(
        (host.subscriptions.len(), host.pauses, host.reads.len()),
        (2, 0, 1)
    );

    // The pool changes on the node: nothing says so, and nothing is read.
    host.node.pools.insert((0, 12), (900 * UNIT, FOR_SALE));
    host.node.block += 5;
    host.end_subscription("no-place");
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), 1);

    // A query opened now reads what it selects, though it is held: the open ones are answered anew with it.
    let again = host.open(&query);
    assert_eq!(
        query.data(&host.shown(again)),
        json!({ "pools": [{ "paid": 900 * UNIT }] })
    );
    assert_eq!(
        query.data(&host.shown(page)),
        json!({ "pools": [{ "paid": 900 * UNIT }] })
    );
    assert_eq!(host.reads.len(), 2);

    // The node has a place again: its answer, then the next block. What is held as of a block before the
    // answer may have missed a change and is read once; from then on the events say.
    host.node.pools.insert((0, 12), (950 * UNIT, FOR_SALE));
    host.node.block += 1;
    host.answer_subscription();
    assert!(host.items(page).is_empty());
    host.next_block(vec![]);
    let item = host.shown(page);
    assert!(item.followed);
    assert_eq!(
        query.data(&item),
        json!({ "pools": [{ "paid": 950 * UNIT }] })
    );
    assert_eq!(host.reads.len(), 3);
    host.next_block(vec![PsiUi::Pool {
        closing: 0,
        term: 12,
        paid: 960 * UNIT,
        bonds: FOR_SALE,
    }]);
    assert_eq!(
        query.data(&host.shown(page)),
        json!({ "pools": [{ "paid": 960 * UNIT }] })
    );
    assert_eq!((host.reads.len(), host.pauses), (3, 0));
}

#[test]
fn the_subscription_is_let_go_of_when_no_query_is_open() {
    let mut host = two_pools();
    let query = Prepared::new("{ totals { reserves } }");
    let page = host.open(&query);
    host.shown(page);
    host.withdraw(page);
    // The next block finds no reader: the events are no longer folded, and a query opened later subscribes anew.
    host.next_block(vec![totals(1, 1, 1)]);
    let page = host.open(&query);
    assert_eq!(host.subscriptions.len(), 2);
    // (It reads again what it holds: the events were not followed in between.)
    host.shown(page);
    assert_eq!(host.reads.len(), 2);
}

#[test]
fn what_the_wallet_said_is_not_kept_past_its_query() {
    let mut host = Host::start();
    host.wallet.held = Some([(PSI, 5 * UNIT)].into());
    let query = Prepared::new("{ me { held { token amount } heldFailed } }");
    let page = host.open(&query);
    assert_eq!(
        query.data(&host.shown(page))["me"]["held"],
        json!([{ "token": PSI, "amount": 5 * UNIT }])
    );
    // The view closes its query: the wallet's is withdrawn with it. What is held at psi changes meanwhile.
    host.withdraw(page);
    assert_eq!(host.wallet_lives(), 0);
    host.wallet.held = Some([(PSI, 2 * UNIT)].into());
    // A view that opens later is not told what the wallet said before: nothing, until the wallet answers anew.
    let page = host.open(&query);
    let items = host.items(page);
    assert_eq!(query.data(&items[0])["me"]["held"], json!(null));
    assert_eq!(
        query.data(items.last().unwrap())["me"]["held"],
        json!([{ "token": PSI, "amount": 2 * UNIT }])
    );
}

#[test]
fn what_the_person_holds_at_psi_is_the_wallets_to_say() {
    let mut host = Host::start();
    host.wallet.held = Some([(PSI, 5 * UNIT), (9, 20 * UNIT)].into());
    let query = Prepared::new("{ bonds(maturities: [3, 4]) { maturity token name maturesAt } me { held { token amount } heldFailed } }");
    let page = host.open(&query);
    let items = host.items(page);
    // Before the wallet has answered, nothing is said of it: null, not an empty list.
    assert_eq!(query.data(&items[0])["me"]["held"], json!(null));
    let item = items.last().unwrap();
    assert_eq!(
        query.data(item),
        json!({ "bonds": [null, null], "me": { "held": [{ "token": PSI, "amount": 5 * UNIT }], "heldFailed": "" } })
    );
    // The wallet's plugin was asked, live, for the tokens known: psi and btc.
    assert_eq!(host.wallet.opened, vec![vec![PSI, BTC]]);

    // A bond's token is made: the wallet is asked anew with it, and the query before is withdrawn.
    host.next_block(vec![PsiUi::Bond {
        maturity: 3,
        token: 9,
    }]);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item),
        json!({
            // Derived: the name psi gives the token (a test calendar's closings are minutes apart: the time follows the date).
            "bonds": [{ "maturity": 3, "token": 9, "name": "b7001010336", "maturesAt": ANCHOR + 3 * PERIOD }, null],
            "me": { "held": [{ "token": PSI, "amount": 5 * UNIT }, { "token": 9, "amount": 20 * UNIT }], "heldFailed": "" },
        })
    );
    assert_eq!(
        (
            host.wallet.opened.len(),
            &host.wallet.opened[1],
            host.wallet_lives()
        ),
        (2, &vec![PSI, BTC, 9], 1)
    );

    // The wallet says a change by itself: the open query is answered again, and psi's node is asked nothing.
    let reads = host.reads.len();
    host.wallet.held = Some([(PSI, 0), (9, 21 * UNIT), (BTC, 1_000)].into());
    host.wallet_says();
    assert_eq!(
        query.data(&host.shown(page))["me"]["held"],
        json!([{ "token": PSI, "amount": 0 }, { "token": BTC, "amount": 1_000 }, { "token": 9, "amount": 21 * UNIT }])
    );
    assert_eq!(host.reads.len(), reads);

    // The wallet cannot say: what was held stands, with its words.
    host.wallet.fails = Some("not-signed-in".into());
    host.wallet_says();
    let data = query.data(&host.shown(page));
    assert_eq!(
        (
            &data["me"]["heldFailed"],
            data["me"]["held"].as_array().unwrap().len()
        ),
        (&json!("not-signed-in"), 3)
    );

    // Nobody shows it any more: the wallet's query is withdrawn.
    host.withdraw(page);
    assert_eq!(host.wallet_lives(), 0);
}
