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
    let all = Prepared::new("{ config { token btc precision btcPrecision terms forSale btcRate } totals { reserves owed minted } pools(from: 0, to: 1) { closing term paid bonds closesAt maturesAt } }");
    let page = host.open(&all);
    let item = host.shown(page);
    assert_eq!(
        all.data(&item),
        json!({
            "config": { "token": PSI, "btc": BTC, "precision": 4, "btcPrecision": 8, "terms": [1, 3, 6, 12, 24, 60, 120], "forSale": FOR_SALE, "btcRate": BTC_RATE },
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

const OPEN: &str = "query($now: UInt64!) { open(at: $now) { closing closesAt pools { closing term paid bonds closesAt maturesAt } day today { day btc psi endsAt } } }";
const PRICES: &str =
    "query($now: UInt64!) { open(at: $now) { pools { term price yearly } today { price } } }";

/// The seven pools of `closing`, with what was paid into the terms named.
fn seven(closing: u32, paid: &[(u8, u64)]) -> serde_json::Value {
    json!(psi_core::TERMS
        .iter()
        .map(|&term| json!({
            "closing": closing,
            "term": term,
            "paid": paid.iter().find(|p| p.0 == term).map_or(0, |p| p.1),
            "bonds": FOR_SALE,
            "closesAt": ANCHOR + closing * PERIOD,
            "maturesAt": ANCHOR + (closing + u32::from(term)) * PERIOD,
        }))
        .collect::<Vec<_>>())
}

#[test]
fn what_is_open_is_of_the_time_the_asker_says_and_time_passing_reads_nothing() {
    let mut host = two_pools();
    host.node.days.insert(105, (3 * UNIT, BTC_RATE));
    let query = Prepared::new(OPEN);

    // Half way to closing 1, in day 105: closing 1 with its seven pools (one was paid into, the others
    // sell the same for nothing yet), and that day's btc pool.
    let page = host.open_with(&query, r#"{"now": 10500}"#);
    assert_eq!(
        query.data(&host.shown(page)),
        json!({ "open": {
            "closing": 1, "closesAt": ANCHOR + PERIOD,
            "pools": seven(1, &[(1, 50 * UNIT)]),
            "day": 105, "today": { "day": 105, "btc": 3 * UNIT, "psi": BTC_RATE, "endsAt": 10_600 },
        } })
    );
    // What it took of the node: what psi runs by, then that closing and that day.
    let reads = host.reads.len();
    assert_eq!(reads, 2, "{:?}", host.reads);
    assert!(
        host.reads[1].contains("pools(from: 1, to: 1)")
            && host.reads[1].contains("days(from: 105, to: 105)"),
        "{}",
        host.reads[1]
    );

    // A later time in the same closing and the same day is answered from what is held.
    let later = host.open_with(&query, r#"{"now": 10599}"#);
    assert_eq!(
        query.data(&host.shown(later))["open"]["today"]["btc"],
        json!(3 * UNIT)
    );
    assert_eq!(host.reads.len(), reads);
    // The very second of a closing is still that closing's; the next second is the next closing's.
    let last = host.open_with(&query, r#"{"now": 11000}"#);
    assert_eq!(query.data(&host.shown(last))["open"]["closing"], json!(1));
    // (Day 110 is one it does not hold: that is read, and nothing else.)
    assert_eq!(host.reads.len(), reads + 1);
    assert!(
        host.reads[reads].contains("days(from: 110, to: 110)")
            && !host.reads[reads].contains("pools("),
        "{}",
        host.reads[reads]
    );
    let next = host.open_with(&query, r#"{"now": 11001}"#);
    let open = query.data(&host.shown(next))["open"].clone();
    // Nobody has paid into closing 2 or day 110: seven pools and a day that took nothing.
    assert_eq!(
        (&open["closing"], &open["pools"], &open["today"]),
        (
            &json!(2),
            &seven(2, &[]),
            &json!({ "day": 110, "btc": 0, "psi": BTC_RATE, "endsAt": 11_100 })
        )
    );
    assert_eq!(host.reads.len(), reads + 2);

    // The answers given are of their times still: blocks pass, the clock passes the closing, and
    // nothing is read and nothing is said again.
    host.next_block(vec![]);
    host.clock(ANCHOR + 5 * PERIOD);
    host.next_block(vec![]);
    assert!(host.items(page).is_empty() && host.items(next).is_empty());
    assert_eq!((host.reads.len(), host.pauses), (reads + 2, 0));

    // A payment into the open closing shows in the query that has it, from the event alone.
    host.next_block(vec![PsiUi::Pool {
        closing: 2,
        term: 6,
        paid: 9 * UNIT,
        bonds: FOR_SALE,
    }]);
    assert_eq!(
        query.data(&host.shown(next))["open"]["pools"],
        seven(2, &[(6, 9 * UNIT)])
    );
    assert!(host.items(page).is_empty());
    assert_eq!(host.reads.len(), reads + 2);
}

// WHAT NOBODY BOUGHT ROLLS OVER. THE FAULTS THIS CATCHES: an open pool said with its own bonds alone
// where earlier closings sold none of that term (or with another term's carry, or one closing short or
// over); the room for a payment counted from one closing's bonds; the event that ends a carry not folded,
// or folded by a read; a day's psi not carried.
#[test]
fn what_nobody_bought_is_for_sale_in_the_pool_that_is_open() {
    let mut host = two_pools();
    // The pool of 1 moon sold at closing 0 (so closing 1 has its own alone); 3 moons never sold; 6 moons
    // has no row (a chain started before psi kept them: nothing is carried). Nobody paid btc in on the
    // days 103 and 104.
    host.node.carry = [(0, 103), (1, 1), (3, 0)].into();
    let query = Prepared::new("query($now: UInt64!) { open(at: $now) { closing pools { term paid bonds carried } today { day psi carried } } }");
    let sells = |open: &serde_json::Value, term: u8| {
        let pool = open["pools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|pool| pool["term"] == json!(term))
            .unwrap()
            .clone();
        (pool["bonds"].clone(), pool["carried"].clone())
    };
    let page = host.open_with(&query, r#"{"now": 10500}"#);
    let open = query.data(&host.shown(page))["open"].clone();
    assert_eq!(open["closing"], json!(1));
    assert_eq!(sells(&open, 1), (json!(FOR_SALE), json!(0)));
    assert_eq!(sells(&open, 3), (json!(2 * FOR_SALE), json!(FOR_SALE)));
    assert_eq!(sells(&open, 6), (json!(FOR_SALE), json!(0)));
    assert_eq!(
        open["today"],
        json!({ "day": 105, "psi": 3 * BTC_RATE, "carried": 2 * BTC_RATE })
    );
    // The room for a payment is of all the pool sells: one closing's bonds and one more unit fit.
    assert_eq!(
        quoted(&mut host, 3, FOR_SALE + 1)["room"],
        json!(2 * FOR_SALE)
    );
    assert_eq!(quoted(&mut host, 3, FOR_SALE + 1)["fits"], json!(true));
    assert_eq!(quoted(&mut host, 3, 2 * FOR_SALE + 1)["fits"], json!(false));

    // Closing 2, asked before anything is paid in: 1 moon's has closing 1's too, 3 moons' all three.
    let next = host.open_with(&query, r#"{"now": 11001}"#);
    let open = query.data(&host.shown(next))["open"].clone();
    assert_eq!(sells(&open, 1), (json!(2 * FOR_SALE), json!(FOR_SALE)));
    assert_eq!(sells(&open, 3), (json!(3 * FOR_SALE), json!(2 * FOR_SALE)));
    let reads = host.reads.len();

    // Somebody pays into 3 moons at closing 1, and btc on day 105: the events say what each sold and
    // that nothing is carried past it. The open answers follow, and nothing is read.
    host.next_block(vec![
        PsiUi::Pool {
            closing: 1,
            term: 3,
            paid: 5 * UNIT,
            bonds: 2 * FOR_SALE,
        },
        PsiUi::Carry { term: 3, since: 2 },
        PsiUi::Day {
            day: 105,
            btc: 7,
            psi: 3 * BTC_RATE,
        },
        PsiUi::Carry {
            term: 0,
            since: 106,
        },
    ]);
    let open = query.data(&host.shown(page))["open"].clone();
    assert_eq!(sells(&open, 3), (json!(2 * FOR_SALE), json!(FOR_SALE)));
    assert_eq!(open["today"]["psi"], json!(3 * BTC_RATE));
    // Closing 2's pool of 3 moons has its own alone now; 1 moon's is as it was.
    let open = query.data(&host.shown(next))["open"].clone();
    assert_eq!(sells(&open, 3), (json!(FOR_SALE), json!(0)));
    assert_eq!(sells(&open, 1), (json!(2 * FOR_SALE), json!(FOR_SALE)));
    // Day 110 has what the days 106 to 110 sell: nobody paid in since 105.
    assert_eq!(
        open["today"],
        json!({ "day": 110, "psi": 5 * BTC_RATE, "carried": 4 * BTC_RATE })
    );
    assert_eq!(host.reads.len(), reads);
    // The same event again changes nothing.
    host.next_block(vec![PsiUi::Carry { term: 3, since: 2 }]);
    assert!(host.items(next).is_empty());
    // A term's row heard BY ITSELF is said too (the pool it sold in is of a closing that no open
    // answer may hold): closing 2's pool of 1 moon has its own alone from then on.
    host.next_block(vec![PsiUi::Carry { term: 1, since: 2 }]);
    let open = query.data(&host.shown(next))["open"].clone();
    assert_eq!(sells(&open, 1), (json!(FOR_SALE), json!(0)));
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn a_pool_and_a_day_say_their_price_as_they_stand() {
    let mut host = two_pools();
    // 50 psi for 1,000 bonds: a twentieth of a psi a bond. 0.07 btc (8 places) for 700 psi: 10,000 of
    // btc's smallest unit a psi.
    host.node.days.insert(105, (7_000_000, BTC_RATE));
    let query = Prepared::new(PRICES);
    let page = host.open_with(&query, r#"{"now": 10500}"#);
    let open = query.data(&host.shown(page))["open"].clone();
    assert_eq!(
        (&open["pools"][0], &open["pools"][1], &open["today"]),
        (
            // (A twentieth of a psi for a psi 1,000 seconds later: more a year than is said.)
            &json!({ "term": 1, "price": UNIT / 20, "yearly": 100_000_000 }),
            // Nothing paid in: no price yet, and no yield.
            &json!({ "term": 3, "price": 0, "yearly": null }),
            &json!({ "price": 10_000 })
        )
    );
}

const SMALL: &str = "query($now: UInt64!) { open(at: $now) { pools { term price priceTiny yearly yearlyAtLeast } today { price priceTiny } } }";
const SMALL_QUOTE: &str = "query($now: UInt64!, $term: Int!, $amount: UInt64!) { quote(at: $now, term: $term, amount: $amount) { fits price priceTiny yearly yearlyAtLeast bonds } }";
const SMALL_BTC_QUOTE: &str = "query($now: UInt64!, $amount: UInt64!) { quoteBtc(at: $now, amount: $amount) { price priceTiny psi } }";
const SMALL_PAST: &str = "query($from: Int!, $to: Int!) { pools(from: $from, to: $to) { closing term price priceTiny yearly yearlyAtLeast } }";
const SMALL_DAYS: &str =
    "query($from: Int!, $to: Int!) { days(from: $from, to: $to) { day price priceTiny } }";

// THE FAULT THIS CATCHES (the owner's pool, 2026-12-19: 10 psi alone in a pool of 260,000 bonds read "Price 0.0000,
// Yield a year -"): a price that is something and less than the token's smallest unit said as nothing, and the yield
// worked out from that rounded price, so that the cheapest pool, which earns the most, had none. The plugin says
// which case a 0 is (`priceTiny`), works the yield out from what was paid and what is sold, and says where the
// figure is the most it says (`yearlyAtLeast`): open pools, a payment asked about, past pools, the day's btc.
#[test]
fn a_price_under_the_smallest_unit_is_said_as_that_and_its_yield_is_at_least_the_most() {
    let mut host = Host::start();
    host.node.pools.extend([
        // A past pool that sold this cheaply.
        ((0, 1), (10 * UNIT, 260_000 * UNIT)),
        // 10 psi for 260,000 bonds: 0.38 of the smallest unit a bond.
        ((1, 1), (10 * UNIT, 260_000 * UNIT)),
        // 9.9995 psi for 10 bonds: 0.99995 a bond, which rounds down to 0.9999. For a psi 3,000 seconds later
        // that is 69.20% a year (from the rounded price it read 186.32%).
        ((1, 3), (99_995, 10 * UNIT)),
    ]);
    // 3 of btc's smallest unit for 70,000 psi, today and yesterday.
    host.node
        .days
        .extend([(104, (3, 70_000 * UNIT)), (105, (3, 70_000 * UNIT))]);
    let query = Prepared::new(SMALL);
    let page = host.open_with(&query, r#"{"now": 10500}"#);
    let open = query.data(&host.shown(page))["open"].clone();
    assert_eq!(
        (
            &open["pools"][0],
            &open["pools"][1],
            &open["pools"][2],
            &open["today"]
        ),
        (
            &json!({ "term": 1, "price": 0, "priceTiny": true, "yearly": 100_000_000, "yearlyAtLeast": true }),
            &json!({ "term": 3, "price": 9_999, "priceTiny": false, "yearly": 6_920, "yearlyAtLeast": false }),
            // Nothing paid in: no price, which is not a small one, and no yield.
            &json!({ "term": 6, "price": 0, "priceTiny": false, "yearly": null, "yearlyAtLeast": false }),
            &json!({ "price": 0, "priceTiny": true })
        )
    );
    // 5 psi more into the first: 15 for 260,000 bonds is still under the unit; the payment's third of the bonds.
    let query = Prepared::new(SMALL_QUOTE);
    let page = host.open_with(
        &query,
        &format!(r#"{{"now": 10500, "term": 1, "amount": {}}}"#, 5 * UNIT),
    );
    assert_eq!(
        query.data(&host.shown(page))["quote"],
        json!({ "fits": true, "price": 0, "priceTiny": true, "yearly": 100_000_000, "yearlyAtLeast": true, "bonds": 260_000 * UNIT / 3 })
    );
    // A payment the pool has no room for: no price, and not a small one.
    let page = host.open_with(
        &query,
        &format!(r#"{{"now": 10500, "term": 3, "amount": {}}}"#, UNIT),
    );
    assert_eq!(
        query.data(&host.shown(page))["quote"],
        json!({ "fits": false, "price": 0, "priceTiny": false, "yearly": null, "yearlyAtLeast": false, "bonds": 0 })
    );
    // 2 more of btc's smallest unit into today's pool: 5 for 70,000 psi. And none: no price.
    let query = Prepared::new(SMALL_BTC_QUOTE);
    let page = host.open_with(&query, r#"{"now": 10500, "amount": 2}"#);
    assert_eq!(
        query.data(&host.shown(page))["quoteBtc"],
        json!({ "price": 0, "priceTiny": true, "psi": 28_000 * UNIT })
    );
    let page = host.open_with(&query, r#"{"now": 10500, "amount": 0}"#);
    assert_eq!(
        query.data(&host.shown(page))["quoteBtc"],
        json!({ "price": 0, "priceTiny": false, "psi": 0 })
    );
    // The past pool, and yesterday.
    let query = Prepared::new(SMALL_PAST);
    let page = host.open_with(&query, r#"{"from": 0, "to": 0}"#);
    assert_eq!(
        query.data(&host.shown(page))["pools"],
        json!([{ "closing": 0, "term": 1, "price": 0, "priceTiny": true, "yearly": 100_000_000, "yearlyAtLeast": true }])
    );
    let query = Prepared::new(SMALL_DAYS);
    let page = host.open_with(&query, r#"{"from": 104, "to": 104}"#);
    assert_eq!(
        query.data(&host.shown(page))["days"],
        json!([{ "day": 104, "price": 0, "priceTiny": true }])
    );
}

const QUOTE: &str = "query($now: UInt64!, $term: Int!, $amount: UInt64!) { quote(at: $now, term: $term, amount: $amount) { closing term amount room fits price yearly bonds } }";

/// What the plugin says a payment of `amount` into the pool of `term` at 10,500 would come to.
fn quoted(host: &mut Host, term: u8, amount: u64) -> serde_json::Value {
    let query = Prepared::new(QUOTE);
    let page = host.open_with(
        &query,
        &format!(r#"{{"now": 10500, "term": {term}, "amount": {amount}}}"#),
    );
    let said = query.data(&host.shown(page))["quote"].clone();
    host.withdraw(page);
    said
}

#[test]
fn what_a_payment_would_buy_is_said_as_the_pool_stands_and_nothing_is_sent() {
    let mut host = two_pools();
    // The pool of one moon at the open closing holds 50 psi for its 1,000 bonds. 50 more: a tenth of a
    // psi a bond, and the payment's half of the pool's bonds.
    assert_eq!(
        quoted(&mut host, 1, 50 * UNIT),
        json!({ "closing": 1, "term": 1, "amount": 50 * UNIT, "room": 950 * UNIT, "fits": true, "price": UNIT / 10, "yearly": 100_000_000, "bonds": 500 * UNIT })
    );
    // All the pool has room for: one psi a bond, which earns nothing, and a bond for each psi.
    assert_eq!(
        quoted(&mut host, 1, 950 * UNIT),
        json!({ "closing": 1, "term": 1, "amount": 950 * UNIT, "room": 950 * UNIT, "fits": true, "price": UNIT, "yearly": 0, "bonds": 950 * UNIT })
    );
    // The least more than that, and nothing: the pool takes neither, and no price is said.
    for amount in [950 * UNIT + 1, 0] {
        assert_eq!(
            quoted(&mut host, 1, amount),
            json!({ "closing": 1, "term": 1, "amount": amount, "room": 950 * UNIT, "fits": false, "price": 0, "yearly": null, "bonds": 0 })
        );
    }
    // A pool nobody paid into: the payment buys all its bonds. 999.9 psi for 1,000 psi 60,000 seconds
    // later is 5.40% a year.
    assert_eq!(
        quoted(&mut host, 60, 9_999 * UNIT / 10),
        json!({ "closing": 1, "term": 60, "amount": 9_999 * UNIT / 10, "room": 1_000 * UNIT, "fits": true, "price": 9_999 * UNIT / 10_000, "yearly": 540, "bonds": 1_000 * UNIT })
    );
    // No such term.
    assert_eq!(quoted(&mut host, 2, UNIT), json!(null));
    // Nothing was sent, and the open closing was read of the node once for all of it.
    assert!(host.submitted.is_empty() && host.wallet.payments.is_empty());
    assert_eq!(
        host.reads
            .iter()
            .filter(|read| read.contains("pools("))
            .count(),
        1,
        "{:?}",
        host.reads
    );

    // It is live: somebody pays 100 psi into the pool, and the open question is answered again.
    let query = Prepared::new(QUOTE);
    let page = host.open_with(&query, r#"{"now": 10500, "term": 1, "amount": 500000}"#);
    assert_eq!(
        query.data(&host.shown(page))["quote"]["price"],
        json!(UNIT / 10)
    );
    let reads = host.reads.len();
    host.next_block(vec![PsiUi::Pool {
        closing: 1,
        term: 1,
        paid: 150 * UNIT,
        bonds: FOR_SALE,
    }]);
    assert_eq!(
        query.data(&host.shown(page))["quote"],
        json!({ "closing": 1, "term": 1, "amount": 50 * UNIT, "room": 850 * UNIT, "fits": true, "price": UNIT / 5, "yearly": 100_000_000, "bonds": 250 * UNIT })
    );
    assert_eq!(host.reads.len(), reads);

    // Psi not started: no pool to say anything of.
    let mut host = Host::start();
    host.node.started = false;
    assert_eq!(quoted(&mut host, 1, UNIT), json!(null));
}

const BTC_QUOTE: &str = "query($now: UInt64!, $amount: UInt64!) { quoteBtc(at: $now, amount: $amount) { day amount price psi } }";

#[test]
fn what_btc_would_buy_is_said_as_the_day_stands() {
    let mut host = Host::start();
    // 0.07 btc in day 105's pool for its 700 psi: 10,000 of btc's smallest unit a psi.
    host.node.days.insert(105, (7_000_000, BTC_RATE));
    let query = Prepared::new(BTC_QUOTE);
    let quoted = |host: &mut Host, amount: u64| {
        let page = host.open_with(&query, &format!(r#"{{"now": 10500, "amount": {amount}}}"#));
        let said = query.data(&host.shown(page))["quoteBtc"].clone();
        host.withdraw(page);
        said
    };
    // As much again: twice the price, and half the day's psi.
    assert_eq!(
        quoted(&mut host, 7_000_000),
        json!({ "day": 105, "amount": 7_000_000, "price": 20_000, "psi": 350 * UNIT })
    );
    // The least there is: the price as it stood, rounded down, and less than the least psi there is.
    assert_eq!(
        quoted(&mut host, 1),
        json!({ "day": 105, "amount": 1, "price": 10_000, "psi": 0 })
    );
    // Nothing buys nothing, and no price is said.
    assert_eq!(
        quoted(&mut host, 0),
        json!({ "day": 105, "amount": 0, "price": 0, "psi": 0 })
    );
    assert!(host.submitted.is_empty() && host.wallet.payments.is_empty());
    // The day was read of the node once for all of it.
    assert_eq!(
        host.reads
            .iter()
            .filter(|read| read.contains("days("))
            .count(),
        1,
        "{:?}",
        host.reads
    );

    // It is live: somebody pays 0.07 btc more into the day, and the open question is answered again.
    let page = host.open_with(&query, r#"{"now": 10500, "amount": 7000000}"#);
    host.shown(page);
    let reads = host.reads.len();
    host.next_block(vec![PsiUi::Day {
        day: 105,
        btc: 14_000_000,
        psi: BTC_RATE,
    }]);
    // 0.21 btc for 700 psi: 30,000 a psi, and a third of the day's psi, rounded down.
    assert_eq!(
        query.data(&host.shown(page))["quoteBtc"],
        json!({ "day": 105, "amount": 7_000_000, "price": 30_000, "psi": BTC_RATE / 3 })
    );
    assert_eq!(host.reads.len(), reads);

    // A day nobody paid into: the payment buys all the day sells.
    let mut host = Host::start();
    assert_eq!(
        quoted(&mut host, 7_000_000),
        json!({ "day": 105, "amount": 7_000_000, "price": 10_000, "psi": BTC_RATE })
    );
    // Psi sells nothing for btc: no day to say anything of.
    let mut host = Host::start();
    host.node.btc = 0;
    assert_eq!(quoted(&mut host, 7_000_000), json!(null));
}

#[test]
fn nothing_is_open_before_psi_is_started_and_no_btc_pool_before_there_is_btc() {
    let mut host = Host::start();
    host.node.started = false;
    let query = Prepared::new(OPEN);
    let page = host.open_with(&query, r#"{"now": 10500}"#);
    assert_eq!(query.data(&host.shown(page)), json!({ "open": null }));

    let mut host = Host::start();
    host.node.btc = 0;
    let page = host.open_with(&query, r#"{"now": 10500}"#);
    let open = query.data(&host.shown(page))["open"].clone();
    assert_eq!(
        (&open["closing"], &open["today"]),
        (&json!(1), &json!(null))
    );
    // No day was asked of the node.
    assert!(
        host.reads.iter().all(|read| !read.contains("days(")),
        "{:?}",
        host.reads
    );
}

#[test]
fn what_a_line_is_due_is_of_the_time_the_asker_says() {
    let mut host = two_pools();
    // 70 psi a day (a day is 100 seconds here) from 9,000; it carried 3 psi and was paid 1 of them.
    host.node.lines = vec![
        json!({ "id": 1, "trustee": "psi", "beneficiary": "carol", "kind": 16, "tag": 0, "rate": 70 * UNIT, "since": 9_000, "carried": 3 * UNIT, "paidSince": UNIT, "paid": 5 * UNIT, "minted": 2 * UNIT }),
        // An ended line that was paid all it carried.
        json!({ "id": 2, "trustee": "psi", "beneficiary": "dave", "kind": 16, "tag": 0, "rate": 0, "since": 9_000, "carried": 4 * UNIT, "paidSince": 4 * UNIT, "paid": 4 * UNIT, "minted": 0 }),
    ];
    let query = Prepared::new(
        "query($now: UInt64!) { lines { id rate due(at: $now) before: due(at: 8000) } }",
    );
    // 150 seconds on: a day and a half of its rate, with what it carried, less what it was paid.
    let page = host.open_with(&query, r#"{"now": 9150}"#);
    assert_eq!(
        query.data(&host.shown(page))["lines"],
        json!([
            { "id": 1, "rate": 70 * UNIT, "due": 105 * UNIT + 2 * UNIT, "before": 2 * UNIT },
            { "id": 2, "rate": 0, "due": 0, "before": 0 },
        ])
    );
    let reads = host.reads.len();
    // A later time is answered from what is held.
    let later = host.open_with(&query, r#"{"now": 9151}"#);
    assert_eq!(
        query.data(&host.shown(later))["lines"][0]["due"],
        json!(107 * UNIT + 7 * UNIT / 10)
    );
    assert_eq!(host.reads.len(), reads);

    // The line is paid what it was due at 9,151: its event says so, and it is due nothing at that time.
    let to = psibase::services::tokens::Address::held(account("psi"), account("carol"), 16u8);
    host.next_block(vec![PsiUi::Line {
        id: 1,
        to,
        rate: 70 * UNIT,
        since: 9_000,
        carried: 3 * UNIT,
        paid_since: 108 * UNIT + 7 * UNIT / 10,
        paid: 112 * UNIT + 7 * UNIT / 10,
        minted: 2 * UNIT,
    }]);
    assert_eq!(query.data(&host.shown(later))["lines"][0]["due"], json!(0));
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
        time: None,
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
fn the_bonds_a_person_holds_are_listed_without_a_view_naming_one() {
    let mut host = Host::start();
    // Psi has made tokens for two bonds. The person holds some of one, and a row kept at nothing of the other.
    host.node.bonds.extend([(3, 9), (5, 11)]);
    host.wallet.held = Some([(PSI, 5 * UNIT), (9, 20 * UNIT), (11, 0)].into());
    let query =
        Prepared::new("{ me { bonds { maturity token name maturesAt amount } moreBonds } }");
    let page = host.open(&query);
    let items = host.items(page);
    // Before the wallet has answered, nothing is said: null, not "none".
    assert_eq!(query.data(&items[0])["me"]["bonds"], json!(null));
    let third = json!({ "maturity": 3, "token": 9, "name": "b7001010336", "maturesAt": ANCHOR + 3 * PERIOD, "amount": 20 * UNIT });
    assert_eq!(
        query.data(items.last().unwrap())["me"],
        json!({ "bonds": [third], "moreBonds": false })
    );
    // The list of bonds came from psi with what it runs by, in one query (the person's own payments
    // are a query of their own); the wallet was asked for psi, btc and each listed bond's token.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[0].contains("allBonds { rows { maturity token } more }")
            && host.reads[1].contains("bids(account"),
        "{:?}",
        host.reads
    );
    assert_eq!(host.wallet.opened.last().unwrap(), &vec![PSI, BTC, 9, 11]);
    let reads = host.reads.len();

    // Somebody takes bonds of another maturity as tokens: the token is made, and its event lists it.
    // The wallet is asked anew with it; the person is paid some, and it shows.
    host.next_block(vec![PsiUi::Bond {
        maturity: 4,
        token: 12,
    }]);
    assert_eq!(
        host.wallet.opened.last().unwrap(),
        &vec![PSI, BTC, 9, 11, 12]
    );
    host.wallet.held = Some([(PSI, 5 * UNIT), (9, 20 * UNIT), (11, 0), (12, 7 * UNIT)].into());
    host.wallet_says();
    let fourth = json!({ "maturity": 4, "token": 12, "name": "b7001010353", "maturesAt": ANCHOR + 4 * PERIOD, "amount": 7 * UNIT });
    assert_eq!(
        query.data(&host.shown(page))["me"]["bonds"],
        json!([third, fourth])
    );
    // All of a bond redeemed: it is not among them any more.
    host.wallet.held = Some([(9, 0), (12, 7 * UNIT)].into());
    host.wallet_says();
    assert_eq!(
        query.data(&host.shown(page))["me"]["bonds"],
        json!([fourth])
    );
    // Psi's node was asked nothing more.
    assert_eq!(host.reads.len(), reads);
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

const SUPPLY: &str = "{ supply { issued retired existing reserves liquid bonds whole } }";

// THE FAULTS THIS CATCHES: a part counted twice or left out of the whole; the reserves counted as
// liquid; a figure of psi's own that does not follow its event, or one of the wallet's that does not
// follow the wallet; the node read for it again; the wallet asked for more than the one token, or
// asked again; what the wallet said kept past its query.
#[test]
fn where_every_psi_is_is_said_of_the_wallets_totals_and_psis_own() {
    // Reserves of 300 psi; 2,000 bonds sold and 100 redeemed. The wallet: 1,000,000 issued, 13,000 retired.
    let mut host = two_pools();
    let query = Prepared::new(SUPPLY);
    let page = host.open(&query);
    let items = host.items(page);
    // Before the wallet has answered, nothing is said: null, not noughts.
    assert_eq!(query.data(&items[0])["supply"], json!(null));
    let item = items.last().unwrap();
    assert_eq!(
        query.data(item)["supply"],
        json!({
            "issued": ISSUED,
            "retired": RETIRED,
            "existing": 987_000 * UNIT,
            "reserves": 300 * UNIT,
            // What exists and is not psi's own.
            "liquid": 986_700 * UNIT,
            "bonds": 1_900 * UNIT,
            // The three parts: 986,700 and 1,900 and 13,000.
            "whole": 1_001_600 * UNIT,
        })
    );
    assert!(item.followed);
    // The wallet's plugin was asked, live, for psi's token and nothing else; psi's node once.
    assert_eq!(
        (&host.wallet.asked_of, host.wallet.opened.len()),
        (&vec![vec![PSI]], 0)
    );
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);

    // A pool takes its first payment (its bonds are owed from then on) and 50 psi are paid out of the reserves.
    host.next_block(vec![totals(250 * UNIT, 3 * FOR_SALE, 100 * UNIT)]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        (
            &data["supply"]["reserves"],
            &data["supply"]["liquid"],
            &data["supply"]["bonds"],
            &data["supply"]["whole"]
        ),
        (
            &json!(250 * UNIT),
            &json!(986_750 * UNIT),
            &json!(2_900 * UNIT),
            &json!(1_002_650 * UNIT)
        )
    );

    // The wallet says a change by itself (500 psi newly issued, 100 retired): the query is answered again.
    host.wallet
        .issued
        .insert(PSI, (ISSUED + 500 * UNIT, RETIRED + 100 * UNIT));
    host.wallet_says();
    assert_eq!(
        query.data(&host.shown(page))["supply"],
        json!({
            "issued": 1_000_500 * UNIT,
            "retired": 13_100 * UNIT,
            "existing": 987_400 * UNIT,
            "reserves": 250 * UNIT,
            "liquid": 987_150 * UNIT,
            "bonds": 2_900 * UNIT,
            "whole": 1_003_150 * UNIT,
        })
    );
    // Neither psi's node nor the wallet was asked anything more.
    assert_eq!(
        (host.reads.len(), host.wallet.asked_of.len()),
        (1, 1),
        "{:?}",
        host.reads
    );

    // The wallet cannot say any more: what it said stands, and the answer says it is not followed.
    host.wallet.tokens_fail = Some("the node could not be asked".into());
    host.wallet_says();
    let item = host.shown(page);
    assert_eq!(
        (&query.data(&item)["supply"]["issued"], item.followed),
        (&json!(1_000_500 * UNIT), false)
    );

    // Nobody shows it any more: the wallet's query is withdrawn, and what it said is not kept.
    host.withdraw(page);
    assert_eq!(host.wallet_lives(), 0);
    host.wallet.tokens_fail = None;
    host.wallet.issued.insert(PSI, (2 * ISSUED, RETIRED));
    let page = host.open(&query);
    let items = host.items(page);
    assert_eq!(query.data(&items[0])["supply"], json!(null));
    assert_eq!(
        query.data(items.last().unwrap())["supply"]["issued"],
        json!(2 * ISSUED)
    );
}

// THE FAULTS THIS CATCHES: a figure made up where the wallet said none (nobody signed in, a wallet
// that failed, a token it does not know); reserves said to be more than exists, or a part below nought;
// a wallet that says its answer is not followed passed on as followed.
#[test]
fn where_the_wallet_cannot_say_how_much_psi_there_is_nothing_is_made_up() {
    // Nobody is signed in: the wallet says a token's details to a person. The field fails in its
    // words, and what anybody may read of psi is answered.
    let query = Prepared::new("{ totals { reserves } supply { issued whole } }");
    let mut host = Host::start_as("");
    host.node.totals.insert("reserves", 9);
    let page = host.open(&query);
    let answer = query.read(&host.shown(page).answer);
    assert_eq!(
        answer["data"],
        json!({ "totals": { "reserves": 9 }, "supply": null })
    );
    assert_eq!(answer["errors"][0]["message"], json!("not-signed-in"));

    // The wallet fails, then knows no such token: its words, and the words for that.
    for (fails, words) in [
        (
            Some("the node could not be asked"),
            "the node could not be asked",
        ),
        (None, "the wallet knows no token 1"),
    ] {
        let mut host = Host::start();
        host.wallet.tokens_fail = fails.map(str::to_string);
        host.wallet.issued.clear();
        let page = host.open(&query);
        let answer = query.read(&host.shown(page).answer);
        assert_eq!(answer["data"]["supply"], json!(null), "{answer}");
        assert_eq!(answer["errors"][0]["message"], json!(words));
        assert_eq!(host.ended(page), None);
    }

    // Psi not started: there is no token to ask about, and the wallet is not asked.
    let mut host = Host::start();
    host.node.started = false;
    let page = host.open(&query);
    let answer = query.read(&host.shown(page).answer);
    assert_eq!(
        (&answer["data"]["supply"], &answer["errors"]),
        (&json!(null), &json!(null))
    );
    assert!(host.wallet.asked_of.is_empty());

    // Reserves the wallet's totals do not account for (it is a block behind psi's own): no more is
    // said to be in the reserves than exists, and nothing is liquid.
    let mut host = Host::start();
    host.node.totals.insert("reserves", 300 * UNIT);
    host.wallet.issued.insert(PSI, (250 * UNIT, 50 * UNIT));
    host.wallet.silent = true;
    let query = Prepared::new(SUPPLY);
    let page = host.open(&query);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item)["supply"],
        json!({ "issued": 250 * UNIT, "retired": 50 * UNIT, "existing": 200 * UNIT, "reserves": 200 * UNIT, "liquid": 0, "bonds": 0, "whole": 50 * UNIT })
    );
    // The wallet says its answer is not followed: so does this one.
    assert!(!item.followed);
}

const MATURING: &str = "query($now: UInt64!) { maturing(at: $now) { from matured coming closings { maturity maturesAt name bonds } } }";

/// A node whose bonds mature at closings 1 (300 of them redeemed), 3, 4 and 123.
fn four_maturities() -> Host {
    let mut host = Host::start();
    host.node
        .totals
        .extend([("sold", 4 * FOR_SALE), ("redeemed", 300 * UNIT)]);
    host.node.maturing.extend([
        (1, (FOR_SALE, 300 * UNIT)),
        (3, (FOR_SALE, 0)),
        (4, (FOR_SALE, 0)),
        (123, (FOR_SALE, 0)),
    ]);
    host
}

fn falls_due(maturity: u32, bonds: u64) -> serde_json::Value {
    let matures_at = u64::from(ANCHOR) + u64::from(maturity) * u64::from(PERIOD);
    json!({ "maturity": maturity, "maturesAt": matures_at, "name": psi_core::bond_name(matures_at, PERIOD), "bonds": bonds })
}

// THE FAULTS THIS CATCHES: bonds that have matured listed among those to come, or the other way; a
// closing at the very second asked about counted as still to come; what was redeemed not taken off;
// a figure that does not follow its event, or the node read again for it; an event of closings that
// are not held put in, or read for; time passing causing a read.
#[test]
fn what_falls_due_is_said_closing_by_closing_and_follows_its_event() {
    let mut host = four_maturities();
    let query = Prepared::new(MATURING);
    // The third closing is open (it closes at 13,000): the bonds of closing 1 have matured.
    let page = host.open_with(&query, r#"{"now": 12350}"#);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item)["maturing"],
        json!({
            "from": 3,
            // 1,000 matured at closing 1 and 300 of them were redeemed.
            "matured": 700 * UNIT,
            "coming": 3 * FOR_SALE,
            "closings": [falls_due(3, FOR_SALE), falls_due(4, FOR_SALE), falls_due(123, FOR_SALE)],
        })
    );
    assert!(item.followed && !item.pending);
    // What psi runs by, and then the one span of closings those times are in.
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[1].contains("m0: maturing(from: 0, to: 127) { maturity sold redeemed }")
            && !host.reads[1].contains("config"),
        "{}",
        host.reads[1]
    );

    // A pool of the open closing takes its first payment: its 1,000 bonds mature at closing 4 too.
    host.next_block(vec![
        PsiUi::Maturing {
            maturity: 4,
            sold: 2 * FOR_SALE,
            redeemed: 0,
        },
        totals(0, 5 * FOR_SALE, 300 * UNIT),
    ]);
    let item = host.shown(page);
    let data = query.data(&item);
    assert_eq!(
        (
            &data["maturing"]["matured"],
            &data["maturing"]["coming"],
            &data["maturing"]["closings"][1]
        ),
        (
            &json!(700 * UNIT),
            &json!(4 * FOR_SALE),
            &falls_due(4, 2 * FOR_SALE)
        )
    );
    assert_eq!(item.block, host.node.block);

    // 200 more of the matured bonds are redeemed: less has matured and waits, and what comes is as it was.
    host.next_block(vec![
        PsiUi::Maturing {
            maturity: 1,
            sold: FOR_SALE,
            redeemed: 500 * UNIT,
        },
        totals(0, 5 * FOR_SALE, 500 * UNIT),
    ]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        (&data["maturing"]["matured"], &data["maturing"]["coming"]),
        (&json!(500 * UNIT), &json!(4 * FOR_SALE))
    );

    // An event of closings that are not held is dropped, and so is one said twice.
    host.next_block(vec![
        PsiUi::Maturing {
            maturity: 300,
            sold: FOR_SALE,
            redeemed: 0,
        },
        PsiUi::Maturing {
            maturity: 4,
            sold: 2 * FOR_SALE,
            redeemed: 0,
        },
    ]);
    assert!(host.items(page).is_empty());

    // Asked of the very second of the third closing: its bonds have matured, and the next closing is the first to come.
    let then = host.open_with(&query, r#"{"now": 13000}"#);
    let at_the_second = query.data(&host.shown(then))["maturing"].clone();
    assert_eq!(
        at_the_second,
        json!({
            "from": 4,
            "matured": 1_500 * UNIT,
            "coming": 3 * FOR_SALE,
            "closings": [falls_due(4, 2 * FOR_SALE), falls_due(123, FOR_SALE)],
        })
    );
    // A second later it is the same answer; and a time before the first closing has them all to come.
    let later = host.open_with(&query, r#"{"now": 13001}"#);
    assert_eq!(query.data(&host.shown(later))["maturing"], at_the_second);
    let before = host.open_with(&query, r#"{"now": 9000}"#);
    let data = query.data(&host.shown(before));
    assert_eq!(
        (
            &data["maturing"]["from"],
            &data["maturing"]["matured"],
            data["maturing"]["closings"].as_array().unwrap().len()
        ),
        (&json!(0), &json!(0), 4)
    );
    // All of it from what is held: nothing was read for an event or for another time.
    assert_eq!(host.reads.len(), 2, "{:?}", &host.reads[2..]);
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));
}

// THE FAULTS THIS CATCHES: an event of a block the read already covers put in over what was read;
// an answer that follows its event said as of an older block than the event's; a closing whose
// bonds are all redeemed still listed; what was sold said where part of it was redeemed.
#[test]
fn what_falls_due_takes_an_event_once_and_says_what_is_still_owed() {
    let mut host = four_maturities();
    let query = Prepared::new(MATURING);
    // Asked of a time before the first closing, every closing is still to come: the first with
    // the 700 bonds of its 1,000 that are not redeemed.
    let page = host.open_with(&query, r#"{"now": 9000}"#);
    let first = host.shown(page);
    assert_eq!(
        query.data(&first)["maturing"],
        json!({
            "from": 0,
            "matured": 0,
            "coming": 3_700 * UNIT,
            "closings": [falls_due(1, 700 * UNIT), falls_due(3, FOR_SALE), falls_due(4, FOR_SALE), falls_due(123, FOR_SALE)],
        })
    );
    assert!(first.block != 0 && first.block == host.node.block);
    // What was read is as of the node's block: an event of that block is in it already, and is not
    // put in over it.
    host.block(
        first.block,
        vec![PsiUi::Maturing {
            maturity: 3,
            sold: 9 * FOR_SALE,
            redeemed: 0,
        }],
    );
    assert!(host.items(page).is_empty());
    // An event of the next block is put in, and the answer is as of that block: no other event
    // of the block says so for it.
    let block = host.next_block(vec![PsiUi::Maturing {
        maturity: 3,
        sold: 2 * FOR_SALE,
        redeemed: 0,
    }]);
    let item = host.shown(page);
    assert_eq!(
        query.data(&item)["maturing"]["closings"][1],
        falls_due(3, 2 * FOR_SALE)
    );
    assert_eq!((item.block, block), (first.block + 1, first.block + 1));
    // The last of the first closing's bonds are redeemed: nothing falls due at it any more.
    host.next_block(vec![
        PsiUi::Maturing {
            maturity: 1,
            sold: FOR_SALE,
            redeemed: FOR_SALE,
        },
        totals(0, 5 * FOR_SALE, FOR_SALE),
    ]);
    let data = query.data(&host.shown(page));
    assert_eq!(
        (
            &data["maturing"]["coming"],
            &data["maturing"]["closings"][0],
            data["maturing"]["closings"].as_array().unwrap().len()
        ),
        (&json!(4 * FOR_SALE), &falls_due(3, 2 * FOR_SALE), 3)
    );
    assert_eq!(host.reads.len(), 2, "{:?}", &host.reads[2..]);
}

// THE FAULTS THIS CATCHES: a bond of the longest term sold at the closing that is open left out
// (it matures 120 closings on, past the span the open closing is in); a span read twice; nothing
// said before psi is started made up.
#[test]
fn what_falls_due_reaches_as_far_as_the_longest_term() {
    let mut host = four_maturities();
    host.node.totals.insert("sold", 5 * FOR_SALE);
    host.node.maturing.insert(128, (FOR_SALE, 0));
    let query = Prepared::new(MATURING);
    // The eighth closing is open (it closes at 18,000): its pool of 120 moons matures at closing 128.
    let page = host.open_with(&query, r#"{"now": 17500}"#);
    let data = query.data(&host.shown(page));
    assert_eq!(
        data["maturing"],
        json!({
            "from": 8,
            // Closings 1, 3 and 4: 3,000 sold and 300 redeemed.
            "matured": 2_700 * UNIT,
            "coming": 2 * FOR_SALE,
            "closings": [falls_due(123, FOR_SALE), falls_due(128, FOR_SALE)],
        })
    );
    assert_eq!(host.reads.len(), 2, "{:?}", host.reads);
    assert!(
        host.reads[1].contains("m0: maturing(from: 0, to: 127)")
            && host.reads[1].contains("m1: maturing(from: 128, to: 255)"),
        "{}",
        host.reads[1]
    );
    // An earlier time needs the first span alone, which is held: nothing is read.
    let earlier = host.open_with(&query, r#"{"now": 12350}"#);
    assert_eq!(
        query.data(&host.shown(earlier))["maturing"]["closings"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(host.reads.len(), 2);
    // The event of the far span is put in now that it is held.
    host.next_block(vec![
        PsiUi::Maturing {
            maturity: 128,
            sold: 2 * FOR_SALE,
            redeemed: 0,
        },
        totals(0, 6 * FOR_SALE, 300 * UNIT),
    ]);
    assert_eq!(
        query.data(&host.shown(page))["maturing"]["closings"][1],
        falls_due(128, 2 * FOR_SALE)
    );

    // Psi not started: nothing is said, and nothing more is read than that.
    let mut host = Host::start();
    host.node.started = false;
    let page = host.open_with(&query, r#"{"now": 12350}"#);
    assert_eq!(query.data(&host.shown(page))["maturing"], json!(null));
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
}

// ---- the page's own queries

fn kept(name: &str, bytes: &[u8]) {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("PSIO_WRITE_FIXTURES").is_some() {
        std::fs::write(&file, bytes).unwrap();
    }
    assert_eq!(
        std::fs::read(&file).unwrap_or_else(|_| panic!("{file} (PSIO_WRITE_FIXTURES=1 writes it)")),
        bytes,
        "{name}: what the plugin says changed; write the file again and run the page's tests"
    );
}

/// The queries the app's page ships (`ui/src/queries/*.graphql`, prepared
/// when the page is built) and what the plugin answers them: the requests'
/// bytes and the answers of a played session are kept as files beside the
/// page's tests (`ui/src/fixtures/`), which make the same request bytes
/// with the page's own tools and read these very answers. A change of the
/// plugin's answers fails here until the files are written again
/// (`PSIO_WRITE_FIXTURES=1`). Bytes stay bytes from the plugin to the view.
#[test]
fn the_pages_queries_and_what_the_plugin_answers_them() {
    let (public, due, mine, days, pools) = (
        Prepared::new(include_str!("../../ui/src/queries/public.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/due.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/mine.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/days.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/pools.graphql")),
    );
    let (quote, btc_quote) = (
        Prepared::new(include_str!("../../ui/src/queries/quote.graphql")),
        Prepared::new(include_str!("../../ui/src/queries/btcQuote.graphql")),
    );
    let supply = Prepared::new(include_str!("../../ui/src/queries/supply.graphql"));
    let maturing = Prepared::new(include_str!("../../ui/src/queries/maturing.graphql"));
    // Psi not started: what the page is told then.
    let mut host = Host::start();
    host.node.started = false;
    let page = host.open_with(&public, r#"{"now": 12350}"#);
    let item = host.shown(page);
    assert_eq!(public.data(&item)["config"], json!(null));
    kept("public.unstarted.answer", &item.answer);

    // Nobody is signed in, and a wallet that cannot say: what the page is told of where psi is.
    for (user, fails, name) in [
        ("", None, "supply.nobody.answer"),
        (
            "alice",
            Some("the node could not be asked"),
            "supply.failed.answer",
        ),
    ] {
        let mut host = Host::start_as(user);
        host.wallet.tokens_fail = fails.map(str::to_string);
        let page = host.open(&supply);
        let item = host.shown(page);
        assert_eq!(
            supply.read(&item.answer)["errors"][0]["message"],
            json!(fails.unwrap_or("not-signed-in"))
        );
        kept(name, &item.answer);
    }

    // Psi started and no bond sold yet: nothing falls due.
    let mut host = Host::start();
    let page = host.open_with(&maturing, r#"{"now": 12350}"#);
    let item = host.shown(page);
    assert_eq!(
        maturing.data(&item)["maturing"],
        json!({ "from": 3, "matured": 0, "coming": 0, "closings": [] })
    );
    kept("maturing.none.answer", &item.answer);
    // Bonds that mature at each of fourteen closings to come, 10 more at each: more than the page lists at first.
    let mut host = Host::start();
    host.node.totals.insert("sold", 1_050 * UNIT);
    host.node
        .maturing
        .extend((0..14).map(|k| (3 + k, (u64::from(10 * (k + 1)) * UNIT, 0))));
    let page = host.open_with(&maturing, r#"{"now": 12350}"#);
    let item = host.shown(page);
    let data = maturing.data(&item);
    assert_eq!(
        (
            &data["maturing"]["matured"],
            &data["maturing"]["coming"],
            data["maturing"]["closings"].as_array().unwrap().len()
        ),
        (&json!(0), &json!(1_050 * UNIT), 14)
    );
    kept("maturing.many.answer", &item.answer);

    // The third closing is open (it closes at 13,000) and day 123 (it ends at 12,400).
    let mut host = Host::start();
    host.clock(12_350);
    host.node.totals.extend([
        ("reserves", 900 * UNIT),
        ("sold", 5 * FOR_SALE),
        ("redeemed", 100 * UNIT),
        ("paidLines", 40 * UNIT),
        ("mintedLines", 5 * UNIT),
        ("paidBtc", 1_400 * UNIT),
        ("btc", 5_000),
    ]);
    host.node.pools.extend([
        ((1, 1), (200 * UNIT, FOR_SALE)),
        ((1, 12), (300 * UNIT, FOR_SALE)),
        ((2, 1), (500 * UNIT, FOR_SALE)),
        // 0.999 psi a bond for a psi 60,000 seconds later.
        ((2, 60), (999 * UNIT, FOR_SALE)),
        ((2, 120), (1_000 * UNIT, FOR_SALE)),
        ((3, 1), (250 * UNIT, FOR_SALE)),
        ((3, 12), (400 * UNIT, FOR_SALE)),
        // 0.9999 psi a bond: a yield a year that can be said.
        ((3, 60), (9_999 * UNIT / 10, FOR_SALE)),
        // Full: one psi a bond.
        ((3, 120), (1_000 * UNIT, FOR_SALE)),
    ]);
    host.node.lines = vec![
        json!({ "id": 0, "trustee": "producers", "beneficiary": "producers", "kind": 0, "tag": 0, "rate": 70 * UNIT, "since": 12_000, "carried": 3 * UNIT, "paidSince": UNIT, "paid": 40 * UNIT, "minted": 5 * UNIT }),
        json!({ "id": 1, "trustee": "psi", "beneficiary": "carol", "kind": 16, "tag": 0, "rate": 0, "since": 9_000, "carried": 0, "paidSince": 0, "paid": 0, "minted": 0 }),
    ];
    host.node.days.extend([
        (121, (2_000, BTC_RATE)),
        (122, (3_000, BTC_RATE)),
        (123, (4_000, BTC_RATE)),
    ]);
    // Alice: a payment into an open pool, one into a pool that closed and has not matured, one whose
    // bonds have matured; btc into today's pool and into yesterday's.
    host.node.bids.entry("alice".into()).or_default().extend([
        ((1, 1), 20 * UNIT),
        ((2, 1), 50 * UNIT),
        ((3, 12), 100 * UNIT),
    ]);
    host.node
        .btc_bids
        .entry("alice".into())
        .or_default()
        .extend([(122, 1_500), (123, 1_000)]);
    // Bonds as tokens: one matured (closing 2), one not yet (closing 3).
    host.node.bonds.extend([(2, 9), (3, 11)]);
    // What falls due: the bonds of closing 2 have matured (100 of them redeemed); those of closings
    // 3, 4, 15 and 123 have not.
    host.node.maturing.extend([
        (2, (FOR_SALE, 100 * UNIT)),
        (3, (FOR_SALE, 0)),
        (4, (FOR_SALE, 0)),
        (15, (FOR_SALE, 0)),
        (123, (FOR_SALE, 0)),
    ]);
    host.wallet.held = Some(
        [
            (PSI, 5 * UNIT),
            (BTC, 2_000_000),
            (9, 20 * UNIT),
            (11, 30 * UNIT),
        ]
        .into(),
    );

    let now = r#"{"now": 12350}"#;
    let (thirty, twelve) = (r#"{"from": 94, "to": 123}"#, r#"{"from": 0, "to": 2}"#);
    kept("public.request", &public.request(now));
    kept("due.request", &due.request(now));
    kept("mine.request", &mine.request("{}"));
    kept("days.request", &days.request(thirty));
    kept("pools.request", &pools.request(twelve));
    let (p, d, m, t, c) = (
        host.open_with(&public, now),
        host.open_with(&due, now),
        host.open(&mine),
        host.open_with(&days, thirty),
        host.open_with(&pools, twelve),
    );
    let said = |host: &mut Host, query: &Prepared, request: u64, name: &str| {
        let item = host.shown(request);
        let read = query.read(&item.answer);
        assert_eq!(read["errors"], serde_json::Value::Null, "{read}");
        kept(name, &item.answer);
        (read["data"].clone(), item.pending)
    };
    let (data, _) = said(&mut host, &public, p, "public.answer");
    assert_eq!(
        (&data["open"]["closing"], &data["open"]["day"]),
        (&json!(3), &json!(123))
    );
    assert_eq!(data["open"]["pools"][0]["price"], json!(UNIT / 4));
    // The pool of 60 moons: 0.9999 psi for a psi 60,000 seconds later is 5.40% a year. The full pool earns none.
    assert_eq!(
        (
            &data["open"]["pools"][5]["yearly"],
            &data["open"]["pools"][6]["yearly"]
        ),
        (&json!(540), &json!(0))
    );
    // 350 seconds of 70 psi a day (a day is 100 seconds here), with the 3 it carried, less the 1 paid.
    let (data, _) = said(&mut host, &due, d, "due.answer");
    assert_eq!(
        data["lines"],
        json!([{ "id": 0, "due": 247 * UNIT }, { "id": 1, "due": 0 }])
    );
    let (data, _) = said(&mut host, &mine, m, "mine.answer");
    assert_eq!(data["me"]["bids"].as_array().unwrap().len(), 3, "{data}");
    assert_eq!(data["me"]["bonds"].as_array().unwrap().len(), 2, "{data}");
    let (data, _) = said(&mut host, &days, t, "days.answer");
    assert_eq!(data["days"].as_array().unwrap().len(), 3, "{data}");
    let (data, _) = said(&mut host, &pools, c, "pools.answer");
    assert_eq!(data["pools"].as_array().unwrap().len(), 5, "{data}");
    // (Closing 2's pool of 60 moons closed at 0.999 psi a bond.)
    assert_eq!(data["pools"][3]["yearly"], json!(6_925), "{data}");

    // Where every psi is: 1,000,000 issued and 13,000 retired by the wallet's word; 900 in psi's
    // reserves; 5,000 bonds sold and 100 redeemed.
    kept("supply.request", &supply.request("{}"));
    let s = host.open(&supply);
    let (data, _) = said(&mut host, &supply, s, "supply.answer");
    assert_eq!(
        data["supply"],
        json!({ "issued": ISSUED, "retired": RETIRED, "existing": 987_000 * UNIT, "reserves": 900 * UNIT, "liquid": 986_100 * UNIT, "bonds": 4_900 * UNIT, "whole": 1_004_000 * UNIT })
    );
    // The wallet says 500 psi more were issued and 100 more retired: the page is told again.
    host.wallet
        .issued
        .insert(PSI, (ISSUED + 500 * UNIT, RETIRED + 100 * UNIT));
    host.wallet_says();
    let (data, _) = said(&mut host, &supply, s, "supply.more.answer");
    assert_eq!(
        (&data["supply"]["liquid"], &data["supply"]["whole"]),
        (&json!(986_500 * UNIT), &json!(1_004_500 * UNIT))
    );
    host.withdraw(s);

    // What she types into the panel of the pool of 1 moon (250 psi are in it): 25 psi, and then more
    // than the pool has room for; and 0.004 btc into the day's pool (0.00004 btc are in it).
    let typed = r#"{"now": 12350, "term": 1, "amount": 250000}"#;
    let much = r#"{"now": 12350, "term": 1, "amount": 7500001}"#;
    let sats = r#"{"now": 12350, "amount": 400000}"#;
    // (And 33.3333 psi into the pool of 12 moons, 400 psi in it: an amount whose bonds are not the
    // amount over the price as it is said.)
    let odd = r#"{"now": 12350, "term": 12, "amount": 333333}"#;
    kept("quote.odd.request", &quote.request(odd));
    kept("quote.request", &quote.request(typed));
    kept("quote.much.request", &quote.request(much));
    kept("btcQuote.request", &btc_quote.request(sats));
    let (q, w, b) = (
        host.open_with(&quote, typed),
        host.open_with(&quote, much),
        host.open_with(&btc_quote, sats),
    );
    let reads = host.reads.len();
    let (data, _) = said(&mut host, &quote, q, "quote.answer");
    // 275 psi for 1,000 bonds: 0.275 psi a bond, and 25 of 275 parts of them.
    assert_eq!(
        data["quote"],
        json!({ "closing": 3, "room": 750 * UNIT, "fits": true, "price": 2_750, "priceTiny": false, "yearly": 100_000_000, "yearlyAtLeast": true, "bonds": 909_090 })
    );
    let (data, _) = said(&mut host, &quote, w, "quote.much.answer");
    assert_eq!(
        data["quote"],
        json!({ "closing": 3, "room": 750 * UNIT, "fits": false, "price": 0, "priceTiny": false, "yearly": null, "yearlyAtLeast": false, "bonds": 0 })
    );
    // 433.3333 psi for 1,000 bonds: 0.4333 psi a bond said, and 333,333 of 4,333,333 parts of the bonds
    // (the amount over the price said would be 76.9289).
    let o = host.open_with(&quote, odd);
    let (data, _) = said(&mut host, &quote, o, "quote.odd.answer");
    assert_eq!(
        data["quote"],
        json!({ "closing": 3, "room": 600 * UNIT, "fits": true, "price": 4_333, "priceTiny": false, "yearly": 100_000_000, "yearlyAtLeast": true, "bonds": 769_230 })
    );
    host.withdraw(o);
    // 0.00404 btc for 700 psi: 577 of btc's smallest a psi, and 400,000 of 404,000 parts of the psi.
    let (data, _) = said(&mut host, &btc_quote, b, "btcQuote.answer");
    assert_eq!(
        data["quoteBtc"],
        json!({ "day": 123, "price": 577, "priceTiny": false, "psi": 6_930_693 })
    );
    // (All of it from what the page's other queries had the plugin hold.)
    assert_eq!(host.reads.len(), reads);
    host.withdraw(w);
    host.withdraw(b);

    // She pays 25 psi into the pool of 1 moon, and the chain has not said so yet: both answers
    // carry it, marked.
    host.hold_transactions = true;
    host.intent("bid", &(1u8, 25 * UNIT));
    // (What 25 more would buy is said of the pool as it then stands: 300 psi, 0.3 psi a bond.)
    let (data, pending) = said(&mut host, &quote, q, "quote.paid.answer");
    assert_eq!(
        (&data["quote"], pending),
        (
            &json!({ "closing": 3, "room": 725 * UNIT, "fits": true, "price": 3_000, "priceTiny": false, "yearly": 100_000_000, "yearlyAtLeast": true, "bonds": 833_333 }),
            true
        )
    );
    host.withdraw(q);
    let (data, pending) = said(&mut host, &public, p, "public.paid.answer");
    assert_eq!(
        (&data["open"]["pools"][0]["paid"], pending),
        (&json!(275 * UNIT), true)
    );
    let (data, pending) = said(&mut host, &mine, m, "mine.paid.answer");
    assert!(pending);
    assert_eq!(data["me"]["bids"].as_array().unwrap().len(), 4, "{data}");

    // The page's clock passes the closing: it asks about the time it is.
    let later = r#"{"now": 13001}"#;
    kept("public.later.request", &public.request(later));
    let l = host.open_with(&public, later);
    let (data, _) = said(&mut host, &public, l, "public.later.answer");
    assert_eq!(
        (&data["open"]["closing"], &data["open"]["day"]),
        (&json!(4), &json!(130))
    );
    // And what the amount in an open panel would buy is asked of that time: of the fourth closing's
    // pool, which nobody paid into, so the 25 psi buy all its bonds.
    let typed = r#"{"now": 13001, "term": 1, "amount": 250000}"#;
    kept("quote.later.request", &quote.request(typed));
    let q = host.open_with(&quote, typed);
    let (data, _) = said(&mut host, &quote, q, "quote.later.answer");
    assert_eq!(
        data["quote"],
        json!({ "closing": 4, "room": 1_000 * UNIT, "fits": true, "price": 250, "priceTiny": false, "yearly": 100_000_000, "yearlyAtLeast": true, "bonds": 1_000 * UNIT })
    );

    // What falls due, asked of the time the page first meant: 900 bonds have matured and wait; 4,000
    // mature at four closings to come.
    kept("maturing.request", &maturing.request(now));
    let f = host.open_with(&maturing, now);
    let (data, pending) = said(&mut host, &maturing, f, "maturing.answer");
    assert_eq!(
        (
            &data["maturing"]["from"],
            &data["maturing"]["matured"],
            &data["maturing"]["coming"],
            pending
        ),
        (&json!(3), &json!(900 * UNIT), &json!(4 * FOR_SALE), false)
    );
    assert_eq!(
        data["maturing"]["closings"],
        json!([
            { "maturity": 3, "maturesAt": 13_000, "name": psi_core::bond_name(13_000, PERIOD), "bonds": FOR_SALE },
            { "maturity": 4, "maturesAt": 14_000, "name": psi_core::bond_name(14_000, PERIOD), "bonds": FOR_SALE },
            { "maturity": 15, "maturesAt": 25_000, "name": psi_core::bond_name(25_000, PERIOD), "bonds": FOR_SALE },
            { "maturity": 123, "maturesAt": 133_000, "name": psi_core::bond_name(133_000, PERIOD), "bonds": FOR_SALE },
        ])
    );
    // Somebody is the first to pay into the open closing's pool of 24 moons: its bonds mature at closing 27.
    host.next_block(vec![
        PsiUi::Maturing {
            maturity: 27,
            sold: FOR_SALE,
            redeemed: 0,
        },
        PsiUi::Totals {
            reserves: 901 * UNIT,
            sold: 6 * FOR_SALE,
            redeemed: 100 * UNIT,
            paid_lines: 40 * UNIT,
            paid_btc: 1_400 * UNIT,
            minted_lines: 5 * UNIT,
            minted_redeem: 0,
            minted_btc: 0,
            btc: 5_000,
        },
    ]);
    let (data, _) = said(&mut host, &maturing, f, "maturing.sold.answer");
    assert_eq!(
        (
            &data["maturing"]["matured"],
            &data["maturing"]["coming"],
            &data["maturing"]["closings"][3]["maturity"]
        ),
        (&json!(900 * UNIT), &json!(5 * FOR_SALE), &json!(27))
    );
    // The page's clock has passed the closing: asked of that time, the bonds of closing 3 have matured.
    kept("maturing.later.request", &maturing.request(later));
    let g = host.open_with(&maturing, later);
    let (data, _) = said(&mut host, &maturing, g, "maturing.later.answer");
    assert_eq!(
        (
            &data["maturing"]["from"],
            &data["maturing"]["matured"],
            &data["maturing"]["coming"]
        ),
        (&json!(4), &json!(1_900 * UNIT), &json!(4 * FOR_SALE))
    );

    // WHAT NOBODY BOUGHT ROLLED OVER: at the same time on another chain, the pool of 3 moons has not
    // sold since closing 1 and the pool of 6 moons never; nobody paid btc in on the days 121 and 122.
    // And alice accepted psi before: the wallet says so when she presses Accept.
    let mut host = Host::start();
    host.clock(12_350);
    host.node.carry = [(0, 121), (1, 3), (3, 1), (6, 0)].into();
    host.node.pools.insert((3, 1), (250 * UNIT, FOR_SALE));
    host.wallet.accepted_before = true;
    let (p, m) = (host.open_with(&public, now), host.open(&mine));
    let (data, _) = said(&mut host, &public, p, "public.rolled.answer");
    let pools = &data["open"]["pools"];
    assert_eq!(
        (
            &pools[0]["bonds"],
            &pools[0]["carried"],
            &pools[1]["bonds"],
            &pools[1]["carried"],
            &pools[2]["bonds"],
            &pools[2]["carried"]
        ),
        (
            &json!(FOR_SALE),
            &json!(0),
            &json!(3 * FOR_SALE),
            &json!(2 * FOR_SALE),
            &json!(4 * FOR_SALE),
            &json!(3 * FOR_SALE)
        )
    );
    assert_eq!(
        (
            &data["open"]["today"]["psi"],
            &data["open"]["today"]["carried"]
        ),
        (&json!(3 * BTC_RATE), &json!(2 * BTC_RATE))
    );
    let (data, _) = said(&mut host, &mine, m, "mine.new.answer");
    assert_eq!(data["me"]["accepted"], json!(false));
    assert_eq!(host.does("accept", &()), Ok(String::new()));
    let (data, _) = said(&mut host, &mine, m, "mine.accepted.answer");
    assert_eq!(data["me"]["accepted"], json!(true));

    // A SMALL PAYMENT INTO A LARGE POOL (the owner's, 2026-12-19): at the same time on a third chain the pool
    // of 1 moon sells 260,000 bonds, 250,000 of them rolled over, and holds 10 psi; the same pool sold as cheaply
    // at closing 2; and today's btc pool and yesterday's hold 3 of btc's smallest unit for 70,000 psi. A price
    // under the smallest unit, and a yield that is at least the most said.
    let mut host = Host::start();
    host.clock(12_350);
    host.node.pools.extend([
        ((2, 1), (10 * UNIT, 260_000 * UNIT)),
        ((3, 1), (10 * UNIT, 260_000 * UNIT)),
    ]);
    host.node
        .days
        .extend([(122, (3, 70_000 * UNIT)), (123, (3, 70_000 * UNIT))]);
    // (`pools` is the rolled-over pools above by now: the query of past pools, prepared again.)
    let past = Prepared::new(include_str!("../../ui/src/queries/pools.graphql"));
    let five = r#"{"now": 12350, "term": 1, "amount": 50000}"#;
    let two = r#"{"now": 12350, "amount": 2}"#;
    kept("quote.small.request", &quote.request(five));
    kept("btcQuote.small.request", &btc_quote.request(two));
    let (p, c, t, q, b) = (
        host.open_with(&public, now),
        host.open_with(&past, twelve),
        host.open_with(&days, thirty),
        host.open_with(&quote, five),
        host.open_with(&btc_quote, two),
    );
    let (data, _) = said(&mut host, &public, p, "public.small.answer");
    let pool = &data["open"]["pools"][0];
    assert_eq!(
        (
            &pool["paid"],
            &pool["bonds"],
            &pool["price"],
            &pool["priceTiny"],
            &pool["yearly"],
            &pool["yearlyAtLeast"]
        ),
        (
            &json!(10 * UNIT),
            &json!(260_000 * UNIT),
            &json!(0),
            &json!(true),
            &json!(100_000_000),
            &json!(true)
        )
    );
    assert_eq!(
        (
            &data["open"]["today"]["price"],
            &data["open"]["today"]["priceTiny"]
        ),
        (&json!(0), &json!(true))
    );
    let (data, _) = said(&mut host, &past, c, "pools.small.answer");
    assert_eq!(
        (
            &data["pools"][0]["closing"],
            &data["pools"][0]["price"],
            &data["pools"][0]["priceTiny"],
            &data["pools"][0]["yearlyAtLeast"]
        ),
        (&json!(2), &json!(0), &json!(true), &json!(true))
    );
    let (data, _) = said(&mut host, &days, t, "days.small.answer");
    assert_eq!(data["days"][0]["priceTiny"], json!(true));
    let (data, _) = said(&mut host, &quote, q, "quote.small.answer");
    assert_eq!(
        (
            &data["quote"]["price"],
            &data["quote"]["priceTiny"],
            &data["quote"]["yearlyAtLeast"],
            &data["quote"]["bonds"]
        ),
        (
            &json!(0),
            &json!(true),
            &json!(true),
            &json!(260_000 * UNIT / 3)
        )
    );
    let (data, _) = said(&mut host, &btc_quote, b, "btcQuote.small.answer");
    assert_eq!(
        (
            &data["quoteBtc"]["price"],
            &data["quoteBtc"]["priceTiny"],
            &data["quoteBtc"]["psi"]
        ),
        (&json!(0), &json!(true), &json!(28_000 * UNIT))
    );
}
