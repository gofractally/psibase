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
    s.hold(Held { id: 5, market: 1, side: 1, m: 801, x: -3, generation: 0, s: 300_000, acc0: 0, taken: 0, remaining: 300_000, earned: 0 });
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
    let traded = Event::Traded(wire::Traded { audience: wire::Audience { readers: vec![], everyone: true }, market: 1, side: 0, base: 5, quote: 6, fee: 1, pool_base: 2, legs: 3 });
    let (index, data) = wire::encode(&traded);
    assert_eq!(wire::decode(index, &data), Some(traded));
    assert_eq!((wire::index::TRADED, wire::index::ACTIVITY, wire::index::MARKET_CREATED, wire::index::POOL_CHANGED, wire::index::LEVEL_CHANGED, wire::index::BALANCE_CHANGED, wire::index::ORDER_CHANGED, wire::index::POOL_SHARE_CHANGED), (0, 1, 2, 3, 4, 5, 6, 7));
    for event in [
        level(3, 100_000, 300_000, ACC, true),
        order(5, 0, 150_000, ACC, 7, false),
        Event::PoolChanged(PoolChanged { market: 1, pool_base: 1, pool_quote: 2, shares: 3, fee_base: 4, fee_quote: 5 }),
        Event::Activity(wire::Activity { audience: wire::Audience { readers: vec![ME], everyone: false }, account: ME, market: 1, kind: wire::kind::TAKE, token: 0, amount: 0, base: 1, quote: 2, fee: 3, order: 4 }),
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
    assert_eq!(wire::decode(4, &[1, 2, 3]), None);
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
