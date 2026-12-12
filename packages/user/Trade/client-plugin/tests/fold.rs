//! The fold alone, with no host: a query's answer and then events give
//! what a fresh query would (rule 12), whatever the order of the events
//! inside a message (Amendment 1, A10), and an order's two figures follow
//! the PUBLIC `levelChanged` of its level.

use trade_client_plugin::fold::{price_key, BookRow, Gen, Held, Own, Side, State};
use trade_client_plugin::wire::{self, Event, LevelChanged, OrderChanged, PoolChanged};
use trade_client_plugin::{api, query};

const ME: u64 = 77;
const ACC: u128 = 1231320166920112570368;

fn state() -> State {
    let mut s = State { service: 1, user: ME, market: 1, market_as_of: 10, ..State::default() };
    s.markets.insert(1, trade_client_plugin::fold::market_row(1, 1, 2, [1_000_000_000, 100_000_000_000, 1_000_000_000, 0, 0]));
    s.markets_as_of = 10;
    s.book = [Side { loaded: true, as_of: 10, ..Side::default() }, Side { loaded: true, as_of: 10, rows: vec![BookRow { m: 801, x: -3, generation: 0, gen: Gen { r: 300_000, s: 300_000, acc: 0, open: true } }], ..Side::default() }];
    s.own = Own { loaded: true, as_of: 10, market: 1, ..Own::default() };
    s.hold(Held { id: 5, market: 1, side: 1, m: 801, x: -3, generation: 0, s: 300_000, acc0: 0, taken: 0, remaining: 300_000, earned: 0, said_closed: false });
    s
}

fn level(generation: u32, remaining: u64, shares: u128, acc: u128, open: bool) -> Event {
    Event::LevelChanged(LevelChanged { market: 1, side: 1, m: 801, x: -3, generation, remaining, shares, acc, open })
}

fn order(id: u64, generation: u32, shares: u128, acc0: u128, taken: u64, open: bool) -> Event {
    Event::OrderChanged(OrderChanged { account: ME, order: id, market: 1, side: 1, m: 801, x: -3, generation, shares, acc0, taken, open })
}

#[test]
fn the_events_are_the_records_of_w3_packed_as_pssz() {
    let traded = Event::Traded(wire::Traded { market: 1, side: 0, base: 5, quote: 6, fee: 1, pool_base: 2, legs: 3 });
    let (index, data) = wire::encode(&traded);
    assert_eq!(wire::decode(index, &data), Some(traded));
    assert_eq!((wire::index::TRADED, wire::index::ACTIVITY, wire::index::MARKET_CREATED, wire::index::POOL_CHANGED, wire::index::LEVEL_CHANGED, wire::index::BALANCE_CHANGED, wire::index::ORDER_CHANGED, wire::index::POOL_SHARE_CHANGED), (0, 1, 2, 3, 4, 5, 6, 7));
    for event in [
        level(3, 100_000, 300_000, ACC, true),
        order(5, 0, 150_000, ACC, 7, false),
        Event::PoolChanged(PoolChanged { market: 1, pool_base: 1, pool_quote: 2, shares: 3, fee_base: 4, fee_quote: 5 }),
        Event::Activity(wire::Activity { account: ME, market: 1, kind: wire::kind::TAKE, token: 0, amount: 0, base: 1, quote: 2, fee: 3, order: 4 }),
    ] {
        let (index, data) = wire::encode(&event);
        assert_eq!(wire::decode(index, &data), Some(event.clone()));
        let packed = event_wire::pack(&event_wire::Audience::Public, index, &data);
        let (_, body) = event_wire::unpack(&packed).unwrap();
        // (The node writes the emitting service into the body; here it is 0.)
        assert_eq!(wire::of_body(body, 0), Some(event));
        assert_eq!(wire::of_body(body, 9), None);
    }
    assert_eq!(wire::decode(8, &[]), None);
    // A record is packed as its members in order: the same bytes as the argument list (a tuple) a service packs.
    let l = LevelChanged { market: 1, side: 1, m: 801, x: -3, generation: 2, remaining: 5, shares: (1 << 127) - 1, acc: u128::MAX, open: true };
    assert_eq!(psio::to_pssz(&l), psio::to_pssz(&(1u32, 1u8, 801u16, -3i8, 2u32, 5u64, (1u128 << 127) - 1, u128::MAX, true)));
    let t = wire::Traded { market: 1, side: 0, base: 5, quote: 6, fee: 1, pool_base: 2, legs: 3 };
    assert_eq!(psio::to_pssz(&t), psio::to_pssz(&(1u32, 0u8, 5u64, 6u64, 1u64, 2u64, 3u32)));
}

#[test]
fn a_fill_by_somebody_else_changes_the_makers_order_by_the_public_event() {
    let mut s = state();
    // A buy of 200,000 from the level (the text's pinned numbers).
    let delta = s.apply_message(11, &[level(0, 100_000, 300_000, ACC, true)]);
    assert_eq!(delta.levels.len(), 1);
    assert_eq!(delta.levels[0].remaining, "100000");
    assert_eq!(delta.orders.len(), 1);
    assert_eq!((delta.orders[0].remaining.as_str(), delta.orders[0].claimable.as_str()), ("100000", "20025000"));
    // An order of somebody else joins: this order's figures stay.
    let delta = s.apply_message(12, &[level(0, 150_000, 450_000, ACC, true)]);
    assert_eq!((delta.orders[0].remaining.as_str(), delta.orders[0].claimable.as_str()), ("100000", "20025000"));
    // The user claims: `orderChanged` says what was taken.
    let delta = s.apply_message(13, &[order(5, 0, 300_000, 0, 20_025_000, true)]);
    assert_eq!((delta.orders[0].remaining.as_str(), delta.orders[0].claimable.as_str(), delta.orders[0].taken.as_str()), ("100000", "0", "20025000"));
    // A level the user has no order at: nothing of theirs is looked at.
    let other = Event::LevelChanged(LevelChanged { market: 1, side: 1, m: 802, x: -3, generation: 0, remaining: 5, shares: 5, acc: 0, open: true });
    let delta = s.apply_message(14, &[other]);
    assert!(delta.orders.is_empty());
    assert_eq!(delta.levels.len(), 1);
    assert_eq!(s.levels(1).len(), 2);
}

#[test]
fn the_order_of_events_inside_a_message_does_not_matter() {
    // A new order of the user's and its level, said in either order.
    let both = [order(9, 0, 150_000, ACC, 0, true), level(0, 150_000, 450_000, ACC, true)];
    let mut rows = Vec::new();
    for flip in [false, true] {
        let mut s = state();
        s.apply_message(11, &[level(0, 100_000, 300_000, ACC, true)]);
        let events: Vec<Event> = if flip { both.iter().rev().cloned().collect() } else { both.to_vec() };
        let mut delta = s.apply_message(12, &events);
        delta.orders.sort_by_key(|o| o.id);
        rows.push(delta.orders);
    }
    assert_eq!(rows[0], rows[1]);
    let new = rows[0].iter().find(|o| o.id == 9).unwrap();
    assert_eq!((new.remaining.as_str(), new.claimable.as_str()), ("50000", "0"));
}

#[test]
fn a_closed_generation_and_its_successor() {
    let mut s = state();
    // The level is taken whole: its generation closes and leaves the book; the order stays, closed.
    let acc = (30_037_500u128 << 64) / 300_000;
    let delta = s.apply_message(11, &[level(0, 0, 300_000, acc, false)]);
    assert!(delta.levels[0].gone);
    assert!(s.levels(1).is_empty());
    assert!(delta.orders[0].closed);
    assert_eq!((delta.orders[0].remaining.as_str(), delta.orders[0].claimable.as_str()), ("0", "30037500"));
    // A new generation opens (W6: the closed one may be said with it, in either order).
    let delta = s.apply_message(12, &[level(1, 70_000, 70_000, 0, true), level(0, 0, 300_000, acc, false)]);
    assert_eq!(s.levels(1).len(), 1);
    assert_eq!(s.levels(1)[0].generation, 1);
    assert!(delta.levels.iter().all(|l| !l.gone));
    // The claim that clears the order.
    let delta = s.apply_message(13, &[order(5, 0, 300_000, 0, 30_037_500, false)]);
    assert!(delta.orders[0].gone);
    assert!(s.own.orders.is_empty() && s.own.by_gen.is_empty());
}

#[test]
fn an_answer_read_while_events_came_is_brought_up_to_date() {
    let mut s = state();
    s.apply_message(11, &[level(0, 100_000, 300_000, ACC, true)]);
    s.apply_message(12, &[level(0, 150_000, 450_000, ACC, true)]);
    // The user's own rows are read again, as of block 11 (the answer was on its way while block 12 came).
    s.own = Own { loaded: true, as_of: 11, market: 1, ..Own::default() };
    s.gens.clear();
    let answer: serde_json::Value = serde_json::from_str(r#"{"id":"5","market":1,"side":1,"m":801,"x":-3,"generation":0,"shares":"300000","acc0":"0","taken":0,"remaining":"100000","claimable":"20025000"}"#).unwrap();
    s.hold(query::order_of(&answer, 1));
    s.catch_up();
    let row: api::Order = s.order_row(s.own.orders.get(&5).unwrap());
    assert!(!row.closed);
    // Amendment 7, G3: an order the query says is of a closed generation can be claimed away.
    let closed: serde_json::Value = serde_json::from_str(r#"{"id":6,"market":1,"side":1,"m":900,"x":-3,"generation":0,"shares":"5","acc0":"0","taken":0,"remaining":0,"claimable":0,"open":false}"#).unwrap();
    s.hold(query::order_of(&closed, 1));
    assert!(s.order_row(s.own.orders.get(&6).unwrap()).closed);
    assert_eq!((row.remaining.as_str(), row.claimable.as_str()), ("100000", "20025000"));
    assert_eq!(s.levels(1)[0].remaining, "150000");
    assert_eq!(price_key(801, -3), (61 << 10) | 801);
}

#[test]
fn an_answers_integers_are_numbers_or_strings() {
    let v: serde_json::Value = serde_json::from_str(r#"{"a":5,"b":"18446744073709551615","c":"340282366920938463463374607431768211455","s":"ASK","k":"take"}"#).unwrap();
    assert_eq!(query::n64(&v["a"]), 5);
    assert_eq!(query::n64(&v["b"]), u64::MAX);
    assert_eq!(query::n128(&v["c"]), u128::MAX);
    assert_eq!(query::side(&v["s"]), 1);
    assert_eq!(query::side(&v["a"]), 1);
    assert_eq!(query::kind(&v["k"]), 8);
}

#[test]
fn a_u128_is_kept_whether_it_comes_as_a_bare_number_or_as_a_string() {
    // Near 2^127 and 2^128: a bare number (the Rust query service) and a string (the C++ one).
    let shares = (1u128 << 127) - 1;
    let acc = u128::MAX - 5;
    for text in [
        format!(r#"{{"data":{{"n":{{"id":7,"market":1,"side":1,"m":801,"x":-3,"generation":0,"shares":{shares},"acc0":{acc},"taken":12345678901234567890,"remaining":"9","claimable":3,"note":"a 1234567890123456789012345 in text, and a \"quote\""}}}}}}"#),
        format!(r#"{{"data":{{"n":{{"id":"7","market":1,"side":1,"m":801,"x":-3,"generation":0,"shares":"{shares}","acc0":"{acc}","taken":"12345678901234567890","remaining":9,"claimable":"3","note":"a 1234567890123456789012345 in text, and a \"quote\""}}}}}}"#),
    ] {
        let data = query::data(text.as_bytes()).unwrap();
        let held = query::order_of(&data["n"], 1);
        assert_eq!((held.s, held.acc0, held.taken, held.remaining, held.earned), (shares, acc, 12345678901234567890, 9, 12345678901234567893));
        assert_eq!(data["n"]["note"], "a 1234567890123456789012345 in text, and a \"quote\"");
        assert_eq!(held.x, -3);
    }
    let level: serde_json::Value = query::data(format!(r#"{{"data":{{"m":512,"x":64,"generation":1,"remaining":18446744073709551615,"shares":{shares},"acc":{acc}}}}}"#).as_bytes()).unwrap();
    let row = query::level_of(&level);
    assert_eq!((row.gen.r, row.gen.s, row.gen.acc), (u64::MAX, shares, acc));
    assert_eq!(query::keep_big(b"[1.5e300, 123456789012345, -1234567890123456]"), b"[1.5e300, 123456789012345, \"-1234567890123456\"]".to_vec());
}

#[test]
fn a_list_read_one_block_late_neither_loses_nor_doubles_a_row() {
    use trade_client_plugin::fold::joined;
    // Events d, c, b (newest first) came in the last blocks; the answer has all, some or none of them.
    let recent = || vec!["d", "c", "b"];
    assert_eq!(joined(vec!["d", "c", "b", "a"], recent(), |x, y| x == y), vec!["d", "c", "b", "a"]);
    assert_eq!(joined(vec!["c", "b", "a"], recent(), |x, y| x == y), vec!["d", "c", "b", "a"]);
    assert_eq!(joined(vec!["b", "a"], recent(), |x, y| x == y), vec!["d", "c", "b", "a"]);
    assert_eq!(joined(vec!["a"], recent(), |x, y| x == y), vec!["d", "c", "b", "a"]);
    assert_eq!(joined(Vec::<&str>::new(), recent(), |x, y| x == y), vec!["d", "c", "b"]);
    assert_eq!(joined(vec!["a"], vec![], |x, y| x == y), vec!["a"]);
    // Two trades alike in every field: the longest run that fits is taken as already there.
    assert_eq!(joined(vec!["b", "a"], vec!["b", "b"], |x, y| x == y), vec!["b", "b", "a"]);
    assert_eq!(joined(vec!["b", "b", "a"], vec!["b", "b"], |x, y| x == y), vec!["b", "b", "a"]);

    let mut s = state();
    let trade = |base| Event::Traded(wire::Traded { market: 1, side: 0, base, quote: 6, fee: 1, pool_base: 2, legs: 3 });
    s.apply_message(11, &[trade(1)]);
    s.apply_message(12, &[trade(2), trade(3)]);
    s.apply_message(13, &[trade(4)]);
    let recent = s.recent_trades(1, 12);
    assert_eq!(recent.iter().map(|t| t.base.as_str()).collect::<Vec<_>>(), ["4", "3", "2"]);
}

#[test]
fn the_trades_the_index_has_not_taken_are_counted_for_the_candles() {
    use trade_client_plugin::fold::within;
    // Events of the last blocks, newest first; the index's list, newest first.
    let recent = ["d", "c", "b"];
    assert_eq!(recent.len() - within(&["d", "c", "b", "a"], &recent, |x, y| x == y), 0);
    assert_eq!(recent.len() - within(&["c", "b", "a"], &recent, |x, y| x == y), 1);
    assert_eq!(recent.len() - within(&["a"], &recent, |x, y| x == y), 3);
    assert_eq!(within(&["a"], &[] as &[&str], |x, y| x == y), 0);
}

#[test]
fn the_candles_question_and_its_answer() {
    use trade_client_plugin::query;
    let text = query::candles(3, 300, 100, "", true);
    assert_eq!(
        text,
        "query { public { candles(market: 3, interval: 300, first: 100) { edges { node { start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase volumeBase volumeQuote trades } } pageInfo { hasNextPage endCursor } } trades(market: 3, first: 30) { edges { node { market side base quote fee poolBase legs time } } pageInfo { hasNextPage endCursor } } } }"
    );
    assert_eq!(query::candles(3, 60, 2, "c9", false), "query { public { candles(market: 3, interval: 60, first: 2, after: \"c9\") { edges { node { start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase volumeBase volumeQuote trades } } pageInfo { hasNextPage endCursor } } } }");
    // A number or a decimal string for any integer (W4); a u64 above 2^53 keeps its digits.
    let data = query::data(br#"{"data":{"public":{"candles":{"edges":[{"node":{"start":1797091500,"openQuote":"1000","openBase":10,"highQuote":18446744073709551615,"highBase":"3","lowQuote":693,"lowBase":7,"closeQuote":2010,"closeBase":20,"volumeBase":"18446744073709551615","volumeQuote":4006,"trades":4294967295}}],"pageInfo":{"hasNextPage":true,"endCursor":"x"}}}}}"#).unwrap();
    let (nodes, more, cursor) = query::connection(&data["public"]["candles"]);
    let c = query::candle_of(nodes[0]);
    assert!(more && cursor == "x");
    assert_eq!((c.start, c.trades), (1797091500, u32::MAX));
    assert_eq!((c.open_quote.as_str(), c.open_base.as_str(), c.high_quote.as_str(), c.high_base.as_str()), ("1000", "10", "18446744073709551615", "3"));
    assert_eq!((c.low_quote.as_str(), c.close_base.as_str(), c.volume_base.as_str(), c.volume_quote.as_str()), ("693", "20", "18446744073709551615", "4006"));
}

#[test]
fn a_trade_and_a_history_entry_carry_their_blocks_time_where_the_build_gives_it() {
    // Amendment 12, D1: asked with `time`...
    assert!(query::market(1).contains("poolBase legs time }"));
    assert!(query::candles(1, 60, 100, "", true).contains("poolBase legs time }"));
    assert!(query::history("alice", 1, "").contains("fee order time }"));
    // ...and read, as a number or as digits; an entry without it has none.
    let with: serde_json::Value = serde_json::from_str(r#"{"market":1,"side":0,"base":5,"quote":"7","fee":1,"poolBase":5,"legs":1,"time":1797093540}"#).unwrap();
    assert_eq!(query::trade_of(&with).time, 1797093540);
    let digits: serde_json::Value = serde_json::from_str(r#"{"market":1,"kind":8,"token":0,"amount":0,"base":5,"quote":7,"fee":1,"order":0,"time":"1797093541"}"#).unwrap();
    assert_eq!(query::activity_of(&digits).time, 1797093541);
    let without: serde_json::Value = serde_json::from_str(r#"{"market":1,"side":0,"base":5,"quote":"7","fee":1,"poolBase":5,"legs":1}"#).unwrap();
    assert_eq!(query::trade_of(&without).time, 0);

    // A row of the list (with its time) and the same record by its event (no time, a block) are one record.
    let listed = query::trade_of(&with);
    let by_event = api::Trade { block: 12, time: 0, ..listed.clone() };
    assert!(trade_client_plugin::fold::same_trade(&listed, &by_event));
    let joined = trade_client_plugin::fold::joined(vec![listed.clone()], vec![by_event], trade_client_plugin::fold::same_trade);
    assert_eq!(joined, vec![listed], "the list's row, with the service's time, stands");

    // A build from before the amendment refuses the field: asked ONCE more without it, then never with it.
    // (Two calls were on their way with the field; each is refused, and EACH is asked once more: the second,
    // though the first had already turned the asking off. This was a fault on the demo: the market did not
    // open for an account, whose page makes two reads at once.)
    let (first, second) = (query::asks_time(), query::asks_time());
    assert!(first && second);
    assert!(query::without_time(first));
    assert!(query::without_time(second));
    assert!(!query::asks_time());
    assert!(!query::without_time(query::asks_time()), "a text that did not ask it is not sent again");
    assert!(query::market(1).contains("poolBase legs }"));
    assert!(query::history("alice", 1, "").contains("fee order }"));
}

#[test]
fn nothing_that_needs_an_account_is_asked_for_a_visitor() {
    use trade_client_plugin::fold::{asks_the_wallet, follows, unknown_token};
    // The fault: for a visitor the wallet's plugin was asked a token's name; its read of the token
    // service's host was answered "sign-in required" and the host ended the visitor's session.
    assert!(!asks_the_wallet(""));
    assert!(asks_the_wallet("alice"));
    assert!(!follows(""));
    assert!(follows("alice"));
    let token = unknown_token(2);
    assert_eq!((token.label.as_str(), token.precision, token.known), ("Token 2", 0, false));
    // Every text a visitor's page sends is of the public root and names no account.
    for text in [query::markets(), query::market(1), query::levels(1, 1, ""), query::candles(1, 60, 100, "", true), query::probe(1)] {
        assert!(text.starts_with("query { public {") && !text.contains("me("), "{text}");
    }
}

/// An ask of `id` at another price that has earned `earned` quote (token 2), `taken` of it paid, with `remaining` base (token 1) left.
fn earning(id: u64, m: u16, earned: u64, taken: u64, remaining: u64, closed: bool) -> Held {
    Held { id, market: 1, side: 1, m, x: -3, generation: 0, s: 1_000, acc0: 0, taken, remaining, earned, said_closed: closed }
}

#[test]
fn the_claims_put_in_front_of_an_action_that_spends() {
    use trade_client_plugin::fold::{stale_refusal, MOST_CLAIMS};
    let mut s = state();
    s.own.balances.insert(2, 100);
    s.hold(earning(10, 810, 500, 0, 7, false));
    s.hold(earning(11, 811, 900, 100, 7, false)); // pays 800
    s.hold(earning(12, 812, 50, 50, 7, false)); // pays nothing
    s.hold(earning(13, 813, 300, 0, 40, true)); // its level ended: pays 300 of token 2 and gives 40 of token 1 back
    let by_id = |id: u64| *s.own.orders.get(&id).unwrap();
    assert_eq!(s.pays(&by_id(11)), [(2, 800), (1, 0)]);
    assert_eq!(s.pays(&by_id(13)), [(2, 300), (1, 40)]);

    // Covered by the stored balance: nothing in front.
    assert_eq!(s.claims_for(&[(2, Some(100))]), Vec::<u64>::new());
    // Short by 1: the order that pays most, alone.
    assert_eq!(s.claims_for(&[(2, Some(101))]), vec![11]);
    // Short by 801: the largest, then the next.
    assert_eq!(s.claims_for(&[(2, Some(901))]), vec![11, 10]);
    // More than all of them pay: all that pay anything, largest first; the one with nothing to pay is never claimed
    // (a claim that pays nothing is refused, and with it the transaction).
    assert_eq!(s.claims_for(&[(2, Some(1_000_000))]), vec![11, 10, 13]);
    // An amount the plugin cannot know (a buy with no limit): everything the orders pay of the token.
    assert_eq!(s.claims_for(&[(2, None)]), vec![11, 10, 13]);
    // Token 1 comes back only from the order whose level ended.
    assert_eq!(s.claims_for(&[(1, Some(30))]), vec![13]);
    // Two tokens (a join): an order chosen for the first counts for the second with what it pays of it.
    assert_eq!(s.claims_for(&[(1, Some(30)), (2, Some(350))]), vec![13]);
    assert_eq!(s.claims_for(&[(1, Some(30)), (2, Some(450))]), vec![13, 11]);

    // The bound: never more than sixteen claims, whatever is needed.
    for id in 100..140 {
        s.hold(earning(id, 820 + (id as u16 - 100), 10 + id, 0, 1, false));
    }
    let many = s.claims_for(&[(2, None)]);
    assert_eq!(many.len(), MOST_CLAIMS);
    assert_eq!(&many[..3], &[11, 10, 13], "largest first");
    assert_eq!(MOST_CLAIMS, 16);

    // "Cancel all": oldest first, sixteen in a transaction, and how many are left.
    let (first, left) = s.cancels();
    assert_eq!(first.len(), 16);
    assert_eq!(first[0], 5);
    assert_eq!(left as usize, s.own.orders.len() - 16);

    // What a join takes of both tokens, rounded up (the pool: 1_000_000_000 base, 100_000_000_000 quote, 1_000_000_000 shares).
    assert_eq!(s.join_needs(1, 3), Some([(1, Some(3)), (2, Some(300))]));
    assert_eq!(s.join_needs(9, 3), None);

    // A build that settles by itself (Amendment 15): nothing in front, whatever is needed.
    s.collects = true;
    assert_eq!(s.claims_for(&[(2, None)]), Vec::<u64>::new());
    s.collects = false;

    // The refusals after which the orders are read again and the transaction sent once more.
    assert!(stale_refusal("nothing done"));
    assert!(stale_refusal("chain: no order"));
    assert!(!stale_refusal("insufficient balance"));
}
