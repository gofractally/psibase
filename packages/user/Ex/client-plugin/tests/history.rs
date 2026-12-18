//! The person's history: read from the node newest first, kept on the
//! device once final, and never read again. A walk that is interrupted
//! goes on where it stood, and leaves no hole.
//!
//! ONE LINE A MATCH (actions.md list (16)): the transfers one action of
//! the exchange made for the person are one line, with the deal's average
//! price; a level's price is never the line's.

mod common;
use common::*;
use serde_json::{json, Value};

fn history(before: Option<u64>) -> String {
    let before = before.map(|seq| format!(", before: \"{seq}\"")).unwrap_or_default();
    format!("{{ history(last: 100{before}) {{ seq what token amount incoming final time }} }}")
}

/// `count` deposits of alice, a few a block.
fn deposits(host: &mut Host, count: usize) {
    for n in 0..count {
        host.chain.transfer("alice", BASE, &Address::wallet("alice"), &Address::spot("alice"), 1 + n as u64, "deposit").unwrap();
        if n % 7 == 6 {
            host.block();
        }
    }
    host.block();
}

/// Every transfer between alice and the exchange, newest first.
fn all_of(host: &Host) -> Vec<u64> {
    let party = |a: &Address| a.beneficiary == "alice" && a.trustee == "ex" || a.trustee == "alice";
    host.chain.tokens.log.iter().rev().filter(|r| party(&r.from) || party(&r.to)).map(|r| r.seq).collect()
}

fn seqs(answer: &Value) -> Vec<u64> {
    answer["history"].as_array().unwrap_or_else(|| panic!("the history: {answer}")).iter().map(|e| e["seq"].as_u64().or_else(|| e["seq"].as_str().and_then(|s| s.parse().ok())).expect("a seq")).collect()
}

/// The whole history as a view pages through it: `last: 100`, then
/// `before` the last seq shown, until a page comes short.
fn paged(host: &mut Host) -> Vec<u64> {
    let mut all: Vec<u64> = Vec::new();
    loop {
        let query = host.open(&history(all.last().copied()));
        let page = seqs(&host.latest(&query));
        host.close(query);
        let short = page.len() < 100;
        all.extend(page);
        if short {
            return all;
        }
    }
}

#[test]
fn a_page_of_history_is_read_once_and_never_again() {
    let mut host = Host::with_market();
    deposits(&mut host, 250);
    // (Old enough to be final by the clock: an hour and more.)
    host.block_after(2 * 3600);
    host.reads_taken();
    let whole = paged(&mut host);
    assert_eq!(whole, all_of(&host), "every record, newest first");
    let reads = host.reads_taken();
    let transfers: Vec<&String> = reads.iter().filter(|r| r.contains("transfers(")).collect();
    assert_eq!(transfers.len(), 3, "250 records: three pages of at most 100: {transfers:?}");
    assert_eq!(host.chain.tokens.calls, 3);
    assert_eq!(host.table_len("HistoryRow"), 250, "final records are kept on the device");

    // The view pages through it again; time passes; the chain moves on with somebody else's actions.
    host.act("bob", take(1, 0, 5_000, 1_000, 1)).unwrap();
    host.block_after(600);
    assert_eq!(paged(&mut host), whole);
    assert_eq!(host.reads_taken().iter().filter(|r| r.contains("transfers(")).count(), 0, "what is held is not read again");

    // THE APP IS OPENED AGAIN (the module is new; the device is the same):
    // ONE read, of the newest page, which meets what the device holds.
    host.sign_in("alice");
    host.reads_taken();
    assert_eq!(paged(&mut host), whole);
    let reads = host.reads_taken();
    let transfers: Vec<&String> = reads.iter().filter(|r| r.contains("transfers(")).collect();
    assert_eq!(transfers.len(), 1, "{transfers:?}");
    assert!(!transfers[0].contains("before"), "the newest page");
    assert_eq!(host.chain.tokens.calls, 4, "the 150 older records came from the device");

    // The person's own action brings what is new: one page, from the newest down to what is held.
    let query = host.open(&history(None));
    host.latest(&query);
    host.reads_taken();
    let receipt = host.intent("deposit", psio::to_pssz(&(BASE, 77u64, "SPOT".to_string(), None::<u32>, false)));
    assert_eq!(receipt.state, api::state::APPLIED);
    let newest = host.latest(&query);
    assert_eq!(newest["history"][0]["what"], json!("DEPOSIT"));
    assert_eq!(newest["history"][0]["amount"], json!(77));
    assert_eq!(newest["history"][0]["final"], json!(false), "seen once and new: not final yet");
    assert_eq!(host.reads_taken().iter().filter(|r| r.contains("transfers(")).count(), 1);
}

#[test]
fn an_interrupted_walk_goes_on_where_it_stood_and_leaves_no_hole() {
    let mut host = Host::with_market();
    deposits(&mut host, 30);
    host.block_after(2 * 3600);
    let held = paged(&mut host);
    assert_eq!(held.len(), 30);
    // While the app is closed, 350 more.
    deposits(&mut host, 350);
    host.block_after(2 * 3600);
    host.sign_in("alice");
    host.reads_taken();
    // The walk from the newest: its first page comes, its second does not.
    host.fail_after = Some(1);
    let query = host.open(&history(None));
    let shown = seqs(&host.latest(&query));
    assert_eq!(shown, all_of(&host)[..100], "what came is shown");
    let reads = host.reads_taken();
    assert_eq!(reads.iter().filter(|r| r.contains("transfers(")).count(), 2, "the newest page, and the one that failed");
    host.close(query);
    // The connection is back. The view asks again: the walk goes on FROM WHERE IT STOOD.
    host.fail_reads = false;
    let whole = paged(&mut host);
    assert_eq!(whole, all_of(&host), "no hole between what is new and what was held");
    let reads = host.reads_taken();
    let transfers: Vec<&String> = reads.iter().filter(|r| r.contains("transfers(")).collect();
    assert!(transfers.iter().all(|r| r.contains("before")), "nothing is walked from the newest again: {transfers:?}");
    let mut distinct = transfers.clone();
    distinct.dedup();
    assert_eq!(distinct.len(), transfers.len(), "no page is asked for twice");
    // 350 new: the first 100 came before the interruption; 250 more, down to the 30 held: three pages.
    assert_eq!(transfers.len(), 3, "{transfers:?}");
}

#[test]
fn a_short_page_with_more_is_walked_on_and_an_unopted_exchange_says_so() {
    let mut host = Host::with_market();
    deposits(&mut host, 60);
    host.block_after(2 * 3600);
    // Tokens walks at most 25 records a call: pages come short with `more`.
    host.chain.tokens.walk_cap = 25;
    // The view asked for a hundred: the reader walks on while `more` says so, page after page.
    let first = host.now(&history(None));
    assert_eq!(seqs(&first), all_of(&host), "all 60, in three short pages");
    assert_eq!(host.chain.tokens.calls, 3);
    assert_eq!(paged(&mut host), all_of(&host), "the walk loops on `more`, never on a page's length");
    // While the app is closed, 40 more: the walk down from the newest to what is held
    // is three short pages too, and a short page is not the end of it.
    host.chain.tokens.walk_cap = 512;
    deposits(&mut host, 40);
    host.block_after(2 * 3600);
    host.sign_in("alice");
    host.chain.tokens.walk_cap = 25;
    let first = host.now(&history(None));
    assert_eq!(seqs(&first), all_of(&host), "all 100: no hole between the new and the held");
    // An exchange that did not turn its counterparty index on: Tokens refuses, and the view is told.
    let mut host = Host::with_market();
    host.chain.tokens.counterparty_index.clear();
    let query = host.open(&history(None));
    let answer = host.answers(&query).pop().unwrap().2;
    assert!(answer["errors"].to_string().contains("has not turned on its counterparty index"), "{answer}");
}

// ---------------------------------------------------------------- one line a match

const LINES: &str = "{ history(last: 100) { seq time what market side order token amount incoming base quote fee avg { quote base } legs price { m x } final } }";

fn n(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or_else(|| panic!("a number: {v}"))
}

fn lines(host: &mut Host) -> Vec<Value> {
    host.now(LINES)["history"].as_array().expect("the history").clone()
}

/// What the MODEL answered a take with (not what the plugin read of it): base, quote, fee, levels.
fn took(outcome: &ex_model::Outcome) -> (u64, u64, u64, u32) {
    match &outcome.result {
        ex_model::Answer::Take(t) => (t.base, t.quote, t.fee, t.levels),
        other => panic!("{other:?}"),
    }
}

/// A trade's line as it must be: all of it from the model's own figures.
fn trade(side: &str, order: Value, (base, quote, fee, _): (u64, u64, u64, u32), legs: u64) -> Value {
    let (got, token) = if side == "BUY" { (base, BASE) } else { (quote, QUOTE) };
    json!({ "what": "FILL", "market": 1, "side": side, "order": order, "token": token, "amount": got, "incoming": true, "base": base, "quote": quote, "fee": fee, "avg": { "quote": quote, "base": base }, "legs": legs })
}

/// The fields of `line` that `want` names.
fn part(line: &Value, want: &Value) -> Value {
    let unsigned = |v: &Value| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).map_or(v.clone(), |x: u64| json!(x));
    Value::Object(want.as_object().unwrap().keys().map(|k| (k.clone(), if line[k].is_object() { json!({ "quote": n(&line[k]["quote"]), "base": n(&line[k]["base"]) }) } else { unsigned(&line[k]) })).collect())
}

/// Bob's sell orders above the pool's price (2.00): amount, price in hundredths.
fn levels(host: &mut Host, orders: &[(u64, u64)]) {
    for (amount, hundredths) in orders {
        host.act("bob", limit(1, 1, *amount, *hundredths, 100)).unwrap();
    }
    host.block();
}

#[test]
fn two_equal_takes_in_one_block_are_two_lines() {
    let mut host = Host::with_market();
    levels(&mut host, &[(500_000, 210)]);
    // (Carol buys the pool up to the level's price and into the level: what is bought next comes from the level.)
    assert_eq!(took(&host.act("carol", take(1, 0, 300_000, 1_000, 1)).unwrap()).3, 1);
    host.block();
    // Alice buys 1,000 twice, in ONE block: the same market, side, order (none), base and quote.
    let first = took(&host.act("alice", take(1, 0, 1_000, 1_000, 1)).unwrap());
    let second = took(&host.act("alice", take(1, 0, 1_000, 1_000, 1)).unwrap());
    assert_eq!(first, second, "two EQUAL takes: nothing in their legs' data tells them apart");
    assert_eq!((first.0, first.3), (1_000, 1), "each wholly from the one level");
    // And in the same block a buy order that rests: the same market and side, and an order of its own.
    host.act("alice", limit(1, 0, 2_000, 150, 100)).unwrap();
    host.block();
    let shown = lines(&mut host);
    // THREE lines. Each take is one: the level's fill, the payment for it, the fee. The order placed is one.
    let want = trade("BUY", Value::Null, first, 3);
    assert_eq!(shown.len(), 3, "{shown:#?}");
    assert_eq!(shown[1..].iter().map(|l| part(l, &want)).collect::<Vec<_>>(), vec![want.clone(), want.clone()], "{shown:#?}");
    assert_eq!((shown[0]["what"].as_str(), n(&shown[0]["legs"]), shown[0]["order"].is_number(), shown[0]["avg"].is_null()), (Some("PLACE"), 1, true, true), "{shown:#?}");
    assert!(n(&shown[1]["seq"]) > n(&shown[2]["seq"]), "newest first, each by its first transfer");
    assert_eq!(n(&shown[1]["seq"]) - n(&shown[2]["seq"]), 3, "the second take's first transfer follows the first take's three");
}

#[test]
fn in_a_market_without_a_fee_two_takes_one_after_the_other_are_told_apart_by_their_deals() {
    let mut host = Host::with_market();
    // The same pair again, with no fee: a take then has no payment of a fee to the pool.
    host.act("carol", Action::CreateMarket { base: BASE, quote: QUOTE, base_amount: 10_000_000, quote_amount: 20_000_000, fee_ppm: 0 }).unwrap();
    host.block();
    host.act("bob", limit(2, 1, 500_000, 210, 100)).unwrap();
    assert_eq!(took(&host.act("carol", take(2, 0, 300_000, 1_000, 1)).unwrap()).3, 1);
    host.block();
    // In ONE block: alice buys 1,000 from the level (its fill, its payment); bob sells into the pool, which is then
    // the better price; alice buys 2,000 from the pool (her payment, the pool's fill). Her four transfers follow
    // one another in the order ONE take's would.
    let first = took(&host.act("alice", take(2, 0, 1_000, 1_000, 1)).unwrap());
    host.act("bob", take(2, 1, 100_000, 1, 1_000)).unwrap();
    let second = took(&host.act("alice", take(2, 0, 2_000, 1_000, 1)).unwrap());
    assert_eq!((first.2, first.3, second.2, second.3), (0, 1, 0, 0), "no fee; the first from the level alone, the second from the pool alone");
    host.block();
    let shown = lines(&mut host);
    let brief: Vec<(u64, u64, u64)> = shown.iter().map(|l| (n(&l["base"]), n(&l["quote"]), n(&l["legs"]))).collect();
    assert_eq!(brief, [(second.0, second.1, 2), (first.0, first.1, 2)], "two deals, two lines: {shown:#?}");
}

#[test]
fn a_take_over_three_levels_and_the_pool_is_one_line_at_its_average_price() {
    let mut host = Host::with_market();
    levels(&mut host, &[(5_000, 205), (5_000, 210), (500_000, 215)]);
    let before = (host.chain.model.ledger.balance(&Address::spot("alice"), BASE), host.chain.model.ledger.balance(&Address::spot("alice"), QUOTE));
    let deal = took(&host.act("alice", take(1, 0, 400_000, 1_000, 1)).unwrap());
    host.block();
    let (base, quote, fee, levels) = deal;
    assert_eq!((base, levels), (400_000, 3), "through three levels");
    // (What her balances say of it: the base she got; the quote and the fee she paid.)
    let after = (host.chain.model.ledger.balance(&Address::spot("alice"), BASE), host.chain.model.ledger.balance(&Address::spot("alice"), QUOTE));
    assert_eq!((after.0 - before.0, before.1 - after.1), (base, quote + fee));
    let shown = lines(&mut host);
    // ONE line: three levels' fills, the payment to the levels, the payment to the pool, the pool's fill.
    assert_eq!(shown.len(), 1, "{shown:#?}");
    let want = trade("BUY", Value::Null, deal, 6);
    assert_eq!(part(&shown[0], &want), want);
    // ITS PRICE IS THE AVERAGE, exactly quote / base of the deal: above the first level's 2.05 and under the
    // last level's 2.15 (which is the price the take REACHED, the public tape's). No level's price is the line's.
    assert!(quote * 100 > base * 205 && quote * 100 < base * 215, "{quote} / {base}");
    assert_eq!(shown[0]["price"], Value::Null, "a take is of no one level");
    // The tape says the price reached, not hers.
    let reached = host.chain.model.markets[&1].last.expect("the price reached");
    let reached = reached.m as f64 * 2f64.powi(reached.x as i32);
    assert!((reached - 2.15).abs() < 0.01 && (quote as f64 / base as f64) < reached - 0.01, "reached {reached}");
}

#[test]
fn a_match_whose_legs_came_in_two_pages_or_around_an_interrupted_walk_is_one_line_and_never_a_part() {
    // ---- TWO PAGES. Nothing is held; Tokens gives four records a call; the second call fails.
    let mut host = Host::with_market();
    deposits(&mut host, 3);
    levels(&mut host, &[(5_000, 205), (5_000, 210), (500_000, 215)]);
    let deal = took(&host.act("alice", take(1, 0, 400_000, 1_000, 1)).unwrap());
    host.block();
    host.chain.tokens.walk_cap = 4;
    host.fail_after = Some(1);
    let query = host.open(LINES);
    let said = host.answers(&query);
    assert!(!said.is_empty());
    for (_, _, answer) in &said {
        // Four of the take's six transfers are held: no line is made of them.
        assert_eq!(answer["data"]["history"].as_array().map_or(0, Vec::len), 0, "a part of a match is not a line: {answer}");
    }
    assert_eq!(host.reads_taken().iter().filter(|r| r.contains("transfers(")).count(), 2, "the newest page, and the one that failed");
    host.close(query);
    // The connection is back: the older pages come, and the match is ONE line.
    host.fail_reads = false;
    let shown = lines(&mut host);
    let want = trade("BUY", Value::Null, deal, 6);
    assert_eq!(part(&shown[0], &want), want, "{shown:#?}");
    assert_eq!(shown.iter().map(|l| l["what"].as_str().unwrap()).collect::<Vec<_>>(), ["FILL", "DEPOSIT", "DEPOSIT", "DEPOSIT"]);
    let first = host.chain.tokens.log.iter().find(|r| r.data.contains("\"fill\"") && r.to == Address::spot("alice")).map(|r| r.seq);
    assert_eq!(Some(n(&shown[0]["seq"])), first, "by its FIRST transfer: `before` it, the next page has none of it");
    let older = host.now(&LINES.replace("last: 100", &format!("last: 100, before: \"{}\"", n(&shown[0]["seq"]))));
    assert_eq!(older["history"].as_array().map(Vec::len), Some(3), "{older}");

    // ---- AN INTERRUPTED WALK. The device holds three deposits; the app is closed; she trades elsewhere.
    let mut host = Host::with_market();
    deposits(&mut host, 3);
    host.block_after(2 * 3600);
    assert_eq!(lines(&mut host).len(), 3);
    levels(&mut host, &[(5_000, 205), (5_000, 210), (500_000, 215)]);
    host.closed_for(60);
    let deal = took(&host.act("alice", take(1, 0, 400_000, 1_000, 1)).unwrap());
    host.block();
    host.sign_in("alice");
    host.chain.tokens.walk_cap = 4;
    host.fail_after = Some(1);
    let query = host.open(LINES);
    for (_, _, answer) in host.answers(&query) {
        let whats: Vec<&str> = answer["data"]["history"].as_array().map(|rows| rows.iter().map(|l| l["what"].as_str().unwrap()).collect()).unwrap_or_default();
        assert!(!whats.contains(&"FILL"), "above the walk's gap four of the six transfers are held: no line: {answer}");
    }
    host.close(query);
    // The walk goes on where it stood and meets what was held: ONE line, over the three deposits.
    host.fail_reads = false;
    let shown = lines(&mut host);
    let want = trade("BUY", Value::Null, deal, 6);
    assert_eq!(part(&shown[0], &want), want, "{shown:#?}");
    assert_eq!(shown.len(), 4);
}

#[test]
fn a_claim_is_one_line_two_claims_are_two_and_every_other_action_is_one_line_too() {
    let mut host = Host::with_market();
    // (As a page has it: the person's orders are shown, so the person's own events come.)
    let orders = host.open("{ orders { id } }");
    host.latest(&orders);
    // Alice's two sell orders above the pool, and a third; bob buys through the first two and into the third.
    for (amount, hundredths) in [(5_000u64, 205u64), (5_000, 210), (500_000, 215)] {
        host.act("alice", limit(1, 1, amount, hundredths, 100)).unwrap();
    }
    host.block();
    host.act("bob", take(1, 0, 400_000, 1_000, 1)).unwrap();
    host.block();
    let figures = |host: &Host, order: u64| host.chain.model.order_figures(order).expect("the order");
    let (earned1, earned2) = (figures(&host, 1).1.expect("proceeds"), figures(&host, 2).1.expect("proceeds"));
    let (left3, earned3) = figures(&host, 3);
    let earned3 = earned3.expect("proceeds");
    assert!(earned1 > 0 && earned2 > earned1 && left3 > 0 && earned3 > 0, "{earned1} {earned2} {left3} {earned3}");
    // She claims both in ONE block, and cancels the third, which pays what it earned and gives back the rest.
    host.act("alice", Action::Claim { order: 1 }).unwrap();
    host.act("alice", Action::Claim { order: 2 }).unwrap();
    host.act("alice", Action::Cancel { order: 3 }).unwrap();
    host.block();
    let shown = lines(&mut host);
    let brief = |l: &Value| (l["what"].as_str().unwrap().to_string(), l["order"].as_u64().unwrap_or(0), n(&l["token"]) as u32, n(&l["amount"]), l["incoming"].as_bool().unwrap(), n(&l["legs"]), l["avg"].clone());
    assert_eq!(
        shown.iter().map(brief).collect::<Vec<_>>(),
        vec![
            // The cancel: what comes back and what it earned are ONE line.
            ("CANCEL".to_string(), 3, BASE, left3, true, 2, Value::Null),
            // TWO claims: a line each, each its own order's proceeds.
            ("CLAIM".to_string(), 2, QUOTE, earned2, true, 1, Value::Null),
            ("CLAIM".to_string(), 1, QUOTE, earned1, true, 1, Value::Null),
            ("PLACE".to_string(), 3, BASE, 500_000, false, 1, Value::Null),
            ("PLACE".to_string(), 2, BASE, 5_000, false, 1, Value::Null),
            ("PLACE".to_string(), 1, BASE, 5_000, false, 1, Value::Null),
        ],
        "{shown:#?}"
    );
    // One level's price is on a line of one level, as a detail; such a line has no average.
    assert!(shown.iter().all(|l| l["price"]["m"].is_number()), "{shown:#?}");

    // A PLACING THAT TRADED: a buy above the pool's price trades and the rest rests: ONE line, at the average.
    let placed = match host.act("alice", limit(1, 0, 600_000, 230, 100)).unwrap().result {
        ex_model::Answer::Place(p) => p,
        other => panic!("{other:?}"),
    };
    assert!(placed.base > 0 && placed.rested > 0, "{placed:?}");
    // The pool: in, and out again.
    host.act("alice", Action::EnterPool { market: 1, base: 10_000, quote: 30_000, at_least: 0 }).unwrap();
    host.act("alice", Action::ExitPool { market: 1, shares: 1_000, at_least: Pair { base: 0, quote: 0 } }).unwrap();
    host.block();
    let shown = lines(&mut host);
    let want = trade("BUY", json!(placed.order), (placed.base, placed.quote, placed.fee, 0), n(&shown[2]["legs"]));
    assert_eq!(part(&shown[2], &want), want, "{shown:#?}");
    assert!(n(&shown[2]["legs"]) >= 3 && shown[2]["price"]["m"].is_number(), "its fills, its payments and the rest placed; where the rest rests is a detail");
    assert_eq!(shown.iter().take(3).map(|l| (l["what"].as_str().unwrap(), n(&l["legs"]) > 1, l["avg"].is_null())).collect::<Vec<_>>(), [("EXIT", true, true), ("ENTER", true, true), ("FILL", true, false)]);
    assert_eq!(shown.len(), 9, "an action a line: {shown:#?}");
}

#[test]
fn a_line_is_final_when_all_its_transfers_are() {
    use ex_client_plugin::api::live::Entry;
    use ex_client_plugin::history::{continues, matched, Leg};
    let leg = |seq: u64, what: &str, step: u8, is_final: bool| Leg { entry: Entry { seq, time: 50, what: what.into(), market: Some(1), side: Some("BUY".into()), base: Some(10), quote: Some(21), token: 1, amount: 10, incoming: what == "FILL", legs: 1, is_final, ..Entry::default() }, step };
    let (fill, pay) = (leg(7, "FILL", 0, true), leg(8, "PAY", 1, false));
    assert!(continues(&fill, &pay) && !continues(&pay, &fill));
    let line = matched(&[&fill, &pay]);
    assert_eq!((line.seq, line.legs, line.is_final), (7, 2, false), "one transfer of it may still change: the line is not final");
    let line = matched(&[&fill, &Leg { entry: Entry { is_final: true, ..pay.entry.clone() }, ..pay.clone() }]);
    assert!(line.is_final);
}
