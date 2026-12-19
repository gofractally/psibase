//! Rule 4b, the read `inProportion(market, token, amount)`, in the service.
//!
//! The rule and why it is this one are in `model/tests/proportion.rs` and
//! `model/CONTRACT-NOTES.md` ("Rule 4b"): the answer is the least amount
//! of the market's other token with which `amount` is not in excess by
//! rule 4's own first test, `ceil(amount * O / G)` on the pool's rows; the
//! two enter with no conversion leg; one atom less makes no leg either.
//!
//! Here: what the rule asks its world for (two rows by key, nothing
//! written); the service's answer against the model's, to the atom, over
//! pools of any size; the real `enterPool` on a chain with the answers;
//! and another SERVICE ACCOUNT that asks and enters in one transaction.
//! The four `proportion-` vectors are played by the driver beside these.

use super::bench::*;
use crate::rules::{self, pool_row, Event, Leg, Look, TokenInfo, World};
use crate::tables::ConfigRow;
use crate::tables::*;
use crate::{EnterResult, Pair};
use ex_model::wide::w;
use psibase::services::tokens::{self, Address, Terms, TransferFlags};
use psibase::*;
use serde_json::Value;
use std::cell::RefCell;

const NOT_ITS_TOKEN: &str = "not this market's token";

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// A number of any LENGTH up to `bits`: the length is drawn first.
    fn sized(&mut self, bits: u32) -> u64 {
        let length = 1 + self.below(bits as u64) as u32;
        (self.next() >> (64 - length)) | 1 << (length - 1)
    }
}

/// `ceil(v * n / d)` of three u64: the product is exact in a u128.
fn part(v: u64, n: u64, d: u64) -> u64 {
    (v as u128 * n as u128).div_ceil(d as u128) as u64
}

// ------------------------------------------------ what the rule asks for

/// A world of two markets that writes down everything it is asked: a read
/// by its name and key, anything that writes, sends or says as such.
struct Asked {
    markets: Vec<MarketRow>,
    pools: Vec<PoolRow>,
    log: RefCell<Vec<String>>,
}

impl Asked {
    fn say(&self, what: &str) {
        self.log.borrow_mut().push(what.to_string());
    }
    /// What was asked since this was last called.
    fn asked(&self) -> Vec<String> {
        self.log.take()
    }
}

#[rustfmt::skip]
impl World for Asked {
    fn ex(&self) -> AccountNumber { self.say("ex"); EX }
    fn sender(&self) -> AccountNumber { self.say("sender"); acct("nobody") }
    fn now(&self) -> u32 { self.say("now"); 0 }
    fn config(&mut self) -> ConfigRow { self.say("config"); ConfigRow { next_market: 8, next_order: 1, max_levels: 32 } }
    fn put_config(&mut self, _: &ConfigRow) { self.say("WRITES config") }
    fn market(&mut self, id: u32) -> Option<MarketRow> { self.say(&format!("market {id}")); self.markets.iter().find(|m| m.id == id).cloned() }
    fn put_market(&mut self, _: &MarketRow) { self.say("WRITES market") }
    fn market_of_pair(&mut self, _: u32, _: u32, _: u32) -> bool { self.say("market_of_pair"); false }
    fn pool(&mut self, id: u32) -> Option<PoolRow> { self.say(&format!("pool {id}")); self.pools.iter().find(|p| p.id == id).cloned() }
    fn put_pool(&mut self, _: &PoolRow) { self.say("WRITES pool") }
    fn accepted(&mut self, _: u32) -> bool { self.say("accepted"); true }
    fn set_accepted(&mut self, _: u32, _: u32) { self.say("WRITES accepted") }
    fn share_of(&mut self, _: u32) -> u32 { self.say("share_of"); 0 }
    fn next_seq(&mut self) -> u64 { self.say("WRITES seq"); 0 }
    fn head(&mut self, _: u32, _: u8, _: u32) -> Option<LevelRow> { self.say("head"); None }
    fn put_head(&mut self, _: &LevelRow) { self.say("WRITES head") }
    fn del_head(&mut self, _: u32, _: u8, _: u32) { self.say("WRITES head") }
    fn gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<GenRow> { self.say("gen"); None }
    fn put_gen(&mut self, _: &GenRow) { self.say("WRITES gen") }
    fn del_gen(&mut self, _: &GenRow) { self.say("WRITES gen") }
    fn book_add(&mut self, _: u32, _: u8, _: u32) { self.say("WRITES book") }
    fn book_del(&mut self, _: u32, _: u8, _: u32) { self.say("WRITES book") }
    fn best(&mut self, _: u32, _: u8) -> Option<u32> { self.say("best"); None }
    fn best_beyond(&mut self, _: u32, _: u8, _: u32) -> Option<u32> { self.say("best_beyond"); None }
    fn order(&mut self, _: u64) -> Option<OrderRow> { self.say("order"); None }
    fn put_order(&mut self, _: &OrderRow) { self.say("WRITES order") }
    fn del_order(&mut self, _: &OrderRow) { self.say("WRITES order") }
    fn orders_of(&mut self, _: AccountNumber, _: u32, _: usize) -> Vec<OrderRow> { self.say("orders_of"); Vec::new() }
    // Stage 2's rows: the read asks for none of them (no clock step, no queue).
    fn config2(&mut self) -> Config2Row { self.say("config2"); Config2Row { open: crate::params::part::BUILT, borrow_since: 0, defaults: crate::MarginParams::DEFAULTS } }
    fn put_config2(&mut self, _: &Config2Row) { self.say("WRITES config2") }
    fn params(&mut self, market: u32) -> Option<crate::MarginParams> { self.say(&format!("params {market}")); Some(crate::MarginParams::DEFAULTS) }
    fn put_params(&mut self, _: u32, _: &crate::MarginParams) { self.say("WRITES params") }
    fn clock(&mut self, market: u32) -> Option<ClockRow> { self.say(&format!("clock {market}")); None }
    fn put_clock(&mut self, _: &ClockRow) { self.say("WRITES clock") }
    fn position(&mut self, _: AccountNumber, _: u32) -> Option<PositionRow> { self.say("position"); None }
    fn put_position(&mut self, _: &PositionRow) { self.say("WRITES position") }
    fn del_position(&mut self, _: AccountNumber, _: u32) { self.say("WRITES position") }
    fn weak(&mut self, _: u32, _: u8, _: u32) -> Option<PositionRow> { self.say("weak"); None }
    fn debt(&mut self, market: u32, _: u8) -> Option<DebtRow> { self.say(&format!("debt {market}")); None }
    fn put_debt(&mut self, _: &DebtRow) { self.say("WRITES debt") }
    fn lend_gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<LendGenRow> { self.say("lend_gen"); None }
    fn put_lend_gen(&mut self, _: &LendGenRow) { self.say("WRITES lend_gen") }
    fn del_lend_gen(&mut self, _: &LendGenRow) { self.say("WRITES lend_gen") }
    fn lend_levels(&mut self, _: u32, _: u8, _: u32, _: u32, _: bool, _: u32) -> Vec<LendGenRow> { self.say("lend_levels"); Vec::new() }
    fn lend_order(&mut self, _: u64) -> Option<LendOrderRow> { self.say("lend_order"); None }
    fn put_lend_order(&mut self, _: &LendOrderRow) { self.say("WRITES lend_order") }
    fn del_lend_order(&mut self, _: &LendOrderRow) { self.say("WRITES lend_order") }
    fn queue(&mut self, market: u32) -> Option<QueueRow> { self.say(&format!("queue {market}")); None }
    fn put_queue(&mut self, _: &QueueRow) { self.say("WRITES queue") }
    fn qgen(&mut self, _: u32, _: u32) -> Option<QGenRow> { self.say("qgen"); None }
    fn put_qgen(&mut self, _: &QGenRow) { self.say("WRITES qgen") }
    fn del_qgen(&mut self, _: &QGenRow) { self.say("WRITES qgen") }
    fn newest_qgen(&mut self, _: u32) -> Option<u32> { self.say("newest_qgen"); None }
    fn exit(&mut self, _: AccountNumber, _: u32) -> Option<ExitRow> { self.say("exit"); None }
    fn put_exit(&mut self, _: &ExitRow) { self.say("WRITES exit") }
    fn del_exit(&mut self, _: &ExitRow) { self.say("WRITES exit") }
    fn token(&mut self, _: u32) -> Option<TokenInfo> { self.say("token"); None }
    fn accept(&mut self, _: u32) { self.say("WRITES accept") }
    fn look(&mut self, _: u32, _: &Address) -> Look { self.say("look"); Look::default() }
    fn transfer(&mut self, _: u32, _: &Address, _: &Address, _: u64, _: u8, _: &Leg) { self.say("SENDS a transfer") }
    fn open_row(&mut self, _: u32, _: &Address, _: u8) { self.say("WRITES a row of the token service") }
    fn new_share_token(&mut self, _: u8) -> u32 { self.say("WRITES a token"); 0 }
    fn mint(&mut self, _: u32, _: u64) { self.say("WRITES mint") }
    fn burn(&mut self, _: u32, _: u64) { self.say("WRITES burn") }
    fn emit(&mut self, e: Event) { self.say(&format!("SAYS {e:?}")) }
    fn index(&mut self, _: crate::index::Record) { self.say("HANDS a record to the index") }
}

fn pool_of(id: u32, x: u64, y: u64, fx: u64, fy: u64, t: u64) -> PoolRow {
    PoolRow {
        id,
        x,
        y,
        fx,
        fy,
        t,
        unclaimed_base: 0,
        unclaimed_quote: 0,
        next_g: 0,
        handed: 1,
    }
}

/// Market 7 is the pinned pool after the pinned leg (tokens 21 and 22):
/// its rows hold 999,375,586 base and 100,062,480,414 + 62,481 (the pot)
/// = 100,062,542,895 quote. Market 1 is the same two tokens the other way
/// round, with a pool and pots of its own: 5,000,000,011 of token 22 and
/// 70,000,013 of token 21.
fn two_markets() -> Asked {
    Asked {
        markets: vec![
            MarketRow {
                id: 1,
                base: 22,
                quote: 21,
                bp: 4,
                fee_ppm: 3000,
                share_token: 23,
                lo: 21,
                hi: 22,
            },
            MarketRow {
                id: 7,
                base: 21,
                quote: 22,
                bp: 4,
                fee_ppm: 1000,
                share_token: 24,
                lo: 21,
                hi: 22,
            },
        ],
        pools: vec![
            pool_of(1, 5_000_000_000, 70_000_000, 11, 13, 5_000_000_000),
            pool_of(7, 999_375_586, 100_062_480_414, 0, 62_481, 1_000_000_000),
        ],
        log: RefCell::new(Vec::new()),
    }
}

/// The rule's figures by hand (those of `model/tests/hand.rs`), its
/// refusals in their order, and ALL it asks its world for: the market's
/// row and its pool's row, by their key. Nothing is written, sent, said
/// or handed on; the sender and the time are not asked.
#[test]
fn the_read_asks_for_the_market_and_its_pool_and_nothing_else() {
    let mut world = two_markets();
    let the_two = |market: u32| vec![format!("market {market}"), format!("pool {market}")];
    let cases: [(u32, u32, u64, rules::R<u64>); 18] = [
        // 1,000,000 * 100,062,542,895 / 999,375,586 = 100,125,062.39.
        (7, 21, 1_000_000, Ok(100_125_063)),
        // 100,000,000 * 999,375,586 / 100,062,542,895 = 998,750.94.
        (7, 22, 100_000_000, Ok(998_751)),
        // One atom: 100.125..., and 0.00998...: the least whole amount.
        (7, 21, 1, Ok(101)),
        (7, 22, 1, Ok(1)),
        // An exact ratio is not rounded: a whole row of one token asks for
        // the whole row of the other, and twice the one for twice the other.
        (7, 21, 999_375_586, Ok(100_062_542_895)),
        (7, 22, 100_062_542_895, Ok(999_375_586)),
        (7, 21, 1_998_751_172, Ok(200_125_085_790)),
        // The token before the amount.
        (7, 23, 5, Err(NOT_ITS_TOKEN)),
        (7, 24, 0, Err(NOT_ITS_TOKEN)),
        (7, 9, 0, Err(NOT_ITS_TOKEN)),
        (7, 21, 0, Err("zero amount")),
        (7, 22, 0, Err("zero amount")),
        // The end of the u64: floor((2^64 - 1) * 999,375,586 /
        // 100,062,542,895) base is the most whose answer fits.
        (
            7,
            21,
            184_237_029_512_635_896,
            Ok(18_446_744_073_709_551_564),
        ),
        (7, 21, 184_237_029_512_635_897, Err("overflow")),
        (7, 21, u64::MAX, Err("overflow")),
        (7, 22, u64::MAX, Ok(184_237_029_512_635_897)),
        // Market 1 is answered from ITS pool: 1,000,000 of its quote (21) is
        // 1,000,000 * 5,000,000,011 / 70,000,013 = 71,428,558.3 of its base;
        // 1,000,000 of its base (22) is 14,000.003 of its quote.
        (1, 21, 1_000_000, Ok(71_428_559)),
        (1, 22, 1_000_000, Ok(14_001)),
    ];
    for (market, token, amount, said) in cases {
        assert_eq!(
            rules::in_proportion(&mut world, market, token, amount),
            said,
            "inProportion({market}, {token}, {amount})"
        );
        assert_eq!(
            world.asked(),
            the_two(market),
            "what inProportion({market}, {token}, {amount}) asked its world for"
        );
    }
    // No such market, whatever the token and the amount: the market's row
    // is asked for, and nothing after it.
    for (market, token, amount) in [(9, 21, 5), (9, 9, 0), (0, 22, 0)] {
        assert_eq!(
            rules::in_proportion(&mut world, market, token, amount),
            Err("no market")
        );
        assert_eq!(world.asked(), vec![format!("market {market}")]);
    }
}

// ----------------------------------------- the service against the model

/// THE SAME RULE: over pools of any size, with any pots, the service
/// answers and refuses exactly as the model does, for both tokens, a
/// token that is not the market's, no amount, one atom, any amount, and
/// the two amounts at the edge of the u64. (What the answer IS, the model's
/// own property holds for the model, and the chain's rows below for the
/// service.)
#[test]
fn the_service_answers_what_the_model_answers() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut refused, mut overflow, mut over, mut exact) = (0, 0, 0, 0);
    for _ in 0..1500 {
        let (x, y) = (rng.sized(63), rng.sized(63));
        let mut pot = |of: u64| match rng.below(4) {
            0 => 0,
            1 => 1,
            2 => rng.sized(10).min(of),
            _ => rng.sized(63).min(of),
        };
        let (fx, fy) = (pot(x), pot(y));
        let market = MarketRow {
            id: 3,
            base: 5,
            quote: 6,
            bp: 4,
            fee_ppm: 1000,
            share_token: 7,
            lo: 5,
            hi: 6,
        };
        let pool = pool_of(3, x, y, fx, fy, 1);
        let mut model = ex_model::Model::new(ex_model::Ledger::default());
        model.markets.insert(
            3,
            ex_model::model::Market {
                base: 5,
                quote: 6,
                bp: 4,
                fee_ppm: 1000,
                share_token: 7,
                x,
                y,
                fx,
                fy,
                t: 1,
                unclaimed: [0, 0],
                last: None,
                next_g: 0,
            },
        );
        for token in [5, 6, 7, 0] {
            let (g, o) = if token == 5 {
                (x as u128 + fx as u128, y as u128 + fy as u128)
            } else {
                (y as u128 + fy as u128, x as u128 + fx as u128)
            };
            let edge = u64::MAX as u128 * g / o;
            let mut amounts = vec![0, 1, 2, rng.sized(20), rng.sized(64), u64::MAX];
            amounts.extend(
                [edge, edge + 1, g / gcd(g, o)]
                    .into_iter()
                    .filter_map(|a| u64::try_from(a).ok()),
            );
            for amount in amounts {
                let service = rules::proportion(&market, &pool, token, amount);
                let at = format!("inProportion of {amount} of token {token} in {pool:?}");
                assert_eq!(
                    service.map_err(str::to_string),
                    model.in_proportion(3, token, amount),
                    "{at}"
                );
                // What was compared, for the count below.
                match service {
                    Ok(other) if amount as u128 * o == other as u128 * g => exact += 1,
                    Ok(_) => over += 1,
                    Err("overflow") => overflow += 1,
                    Err(_) => refused += 1,
                }
            }
        }
    }
    // Not a run of refusals, nor of exact ratios.
    assert!(
        over >= 5000 && exact >= 1000 && overflow >= 3000 && refused >= 3000,
        "over {over}, exact {exact}, overflow {overflow}, refused otherwise {refused}"
    );
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

// ---------------------------------------------------------- on the chain

const ANY_BUY: crate::Ratio = crate::Ratio {
    quote: u64::MAX,
    base: 1,
};
const ANY_SELL: crate::Ratio = crate::Ratio {
    quote: 1,
    base: u64::MAX,
};

fn entered(done: &Done) -> EnterResult {
    let pair = |v: &Value| Pair {
        base: v["base"].as_u64().unwrap(),
        quote: v["quote"].as_u64().unwrap(),
    };
    let r = &done.ok().result;
    EnterResult {
        shares: done.u64("shares"),
        sold: pair(&r["sold"]),
        bought: pair(&r["bought"]),
        fee: done.u64("fee"),
        paidIn: pair(&r["paidIn"]),
        returned: pair(&r["returned"]),
        levels: done.u64("levels") as u32,
    }
}

/// NO LEG, as the chain shows it: nothing sold, nothing bought, no fee, no
/// level; the only event is the pool's; `ex` sent the two payments into
/// the pool and the shares, and none of them is part of a trade.
fn no_leg(who: AccountNumber, m: &MarketRow, done: &Done, at: &str) -> EnterResult {
    let e = entered(done);
    assert_eq!(
        (e.sold, e.bought, e.fee, e.levels),
        (Pair { base: 0, quote: 0 }, Pair { base: 0, quote: 0 }, 0, 0),
        "{at}: a conversion leg"
    );
    let said: Vec<&str> = done
        .events
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["poolChanged"], "{at}: the entry's events");
    let (mine, pool) = (rules::spot(EX, who), pool_row(EX, m.id));
    let sent: Vec<(u32, Address, Address, u64)> = done
        .sent
        .iter()
        .map(|s| (s.token, s.from, s.to, s.amount))
        .collect();
    assert_eq!(
        sent,
        [
            (m.base, mine, pool, e.paidIn.base),
            (m.quote, mine, pool, e.paidIn.quote),
            (m.share_token, Address::own(EX), mine, e.shares)
        ],
        "{at}: the entry's transfers"
    );
    assert!(
        done.sent.iter().all(|s| s.data.get("t").is_none()),
        "{at}: a transfer of the entry names a trade"
    );
    e
}

/// THE PRICE DOES NOT MOVE, to the atom: each of the pool's four figures
/// is its old value times `(T + shares) / T`, rounded up to the next atom;
/// that is what was paid in, and the rest came back.
fn scaled(before: &PoolRow, after: &PoolRow, given: (u64, u64), e: &EnterResult, at: &str) {
    let grown = |v: u64| v + part(v, e.shares, before.t);
    assert_eq!(
        (after.x, after.y, after.fx, after.fy, after.t),
        (
            grown(before.x),
            grown(before.y),
            grown(before.fx),
            grown(before.fy),
            before.t + e.shares
        ),
        "{at}: the pool after the entry, from {before:?}"
    );
    let paid = Pair {
        base: part(before.x, e.shares, before.t) + part(before.fx, e.shares, before.t),
        quote: part(before.y, e.shares, before.t) + part(before.fy, e.shares, before.t),
    };
    assert_eq!(
        (e.paidIn, e.returned),
        (
            paid,
            Pair {
                base: given.0 - paid.base,
                quote: given.1 - paid.quote
            }
        ),
        "{at}: paid in and returned"
    );
}

/// WHAT COMES BACK is bounded: of the given token less than
/// `G / T + max(2, 2 G / O)`, of the other less than
/// `O / T + max(2, 1 + 2 O / G)` (`G`, `O`: the pool's rows of the given
/// and of the other token before the entry, `T` its shares).
fn bounded(g: u64, o: u64, t: u64, back_given: u64, back_other: u64, at: &str) {
    let (g, o, t, two) = (w(g), w(o), w(t), w(2u64));
    // back_given < g / t + max(2, 2 g / o), times t * o.
    let given = w(back_given).mul(t).mul(o);
    let given_ok =
        given < g.mul(o).add(two.mul(t).mul(o)) || given < g.mul(o).add(two.mul(g).mul(t));
    // back_other < o / t + max(2, 1 + 2 o / g), times t * g.
    let other = w(back_other).mul(t).mul(g);
    let other_ok = other < o.mul(g).add(two.mul(t).mul(g))
        || other < o.mul(g).add(t.mul(g)).add(two.mul(o).mul(t));
    assert!(
        given_ok && other_ok,
        "{at}: {back_given} of the given token and {back_other} of the other came back"
    );
}

#[derive(Default, Debug)]
struct Seen {
    exact: u32,
    over: u32,
    too_few: u32,
    one_less: u32,
    unfunded: u32,
}

/// The whole property for one question, on the chain: the read sends and
/// changes nothing; its answer is the least amount with which the given
/// token is not in excess, by the TOKEN SERVICE's rows and the test's own
/// arithmetic; the real `enterPool` with it makes no leg, moves no price
/// and returns no more than the bound; with one atom less it makes no leg
/// either.
fn holds(b: &mut Bench, who: AccountNumber, market: u32, token: u32, amount: u64, seen: &mut Seen) {
    let m = b.market(market);
    let from_base = token == m.base;
    let other_token = if from_base { m.quote } else { m.base };
    let (g, o) = (
        b.at(token, pool_row(EX, market)),
        b.at(other_token, pool_row(EX, market)),
    );
    let at = format!("inProportion({market}, {token}, {amount}) on rows {g} / {o}");
    let before = b.picture();
    let read = b.in_proportion(who, market, token, amount);
    assert!(
        read.sent.is_empty() && read.events.is_empty(),
        "{at}: the read sent {:?} and said {:?}",
        read.sent,
        read.events
    );
    assert_eq!(b.picture(), before, "{at}: the read changed something");
    let product = amount as u128 * o as u128;
    assert!(
        product <= u64::MAX as u128 * g as u128,
        "{at}: an amount for the vectors, not for this test"
    );
    let other = read.ok().result.as_u64().unwrap();
    assert!(
        product <= other as u128 * g as u128,
        "{at}: with the answer {other} the given token is in excess"
    );
    assert!(
        other > 0 && product > (other as u128 - 1) * g as u128,
        "{at}: one atom less than {other} is not in excess either"
    );
    let exact = product == other as u128 * g as u128;
    let (base, quote) = if from_base {
        (amount, other)
    } else {
        (other, amount)
    };
    if b.spot(who, m.base) < base || b.spot(who, m.quote) < quote {
        seen.unfunded += 1;
        return;
    }
    let pool = b.pool(market);
    let done = b.enter_pool(who, market, base, quote, 0);
    match done.refused.as_deref() {
        None => {
            let e = no_leg(who, &m, &done, &at);
            scaled(&pool, &b.pool(market), (base, quote), &e, &at);
            let (back_given, back_other) = if from_base {
                (e.returned.base, e.returned.quote)
            } else {
                (e.returned.quote, e.returned.base)
            };
            bounded(g, o, pool.t, back_given, back_other, &at);
            *(if exact {
                &mut seen.exact
            } else {
                &mut seen.over
            }) += 1;
        }
        Some("too few shares") => {
            // Rule 4's own refusal: the two amounts do not pay for one share.
            let one = |v: u64| part(v, 1, pool.t);
            assert!(
                one(pool.x) + one(pool.fx) > base || one(pool.y) + one(pool.fy) > quote,
                "{at}: `too few shares` and ({base}, {quote}) pays for a share of {pool:?}"
            );
            seen.too_few += 1;
        }
        Some(text) => panic!("{at}: enterPool({base}, {quote}) refused `{text}`"),
    }
    // One atom less: "no leg" is not what names the answer.
    let (base, quote) = if from_base {
        (amount, other - 1)
    } else {
        (other - 1, amount)
    };
    let done = b.enter_pool(who, market, base, quote, 0);
    match done.refused.as_deref() {
        None => {
            no_leg(who, &m, &done, &format!("{at}, one atom less"));
            seen.one_less += 1;
        }
        Some("too few shares") => {}
        Some(text) => panic!("{at}: enterPool({base}, {quote}) refused `{text}`"),
    }
}

/// The property on a chain with the real token service, over three
/// markets of very different atoms: 4 places against 4 at a price of 100,
/// with an ask at the pool's own price that a buy has partly filled; 8
/// places against 0, where one quote atom is worth some 44,000 base atoms;
/// 0 places against 8 with no fee (its pots stay empty). Between the
/// rounds trades move every pool and fill the pots of the two that charge.
/// Amounts from one atom to several times the pool.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn on_the_chain_the_answer_enters_with_no_leg(chain: Chain) -> Result<(), Error> {
    let mut b = Bench::new(chain);
    let (alice, bob, carol) = (b.account("alice"), b.account("bob"), b.account("carol"));
    let (a4, b4, c8, d0) = (
        b.token(4, true),
        b.token(4, true),
        b.token(8, true),
        b.token(0, true),
    );
    for token in [a4, b4, c8, d0] {
        b.fund(alice, token, 1 << 50);
        b.fund(bob, token, 1 << 50);
        b.fund(carol, token, 1 << 56);
    }
    let markets = [
        b.create_market(alice, a4, b4, 1_000_000_000, 100_000_000_000, 1000)
            .id() as u32,
        b.create_market(alice, c8, d0, 4_000_000_000, 90_000, 3000)
            .id() as u32,
        b.create_market(alice, d0, c8, 50_000, 7_000_000_000, 0)
            .id() as u32,
    ];
    // An ask at 100.125 that a buy walks the pool up to and partly fills.
    b.post(bob, markets[0], 1, 2_000_000, ratio(801, 8)).ok();
    assert_eq!(
        b.take(alice, markets[0], 0, 0, 1_500_000, ratio(801, 8), 0)
            .u64("levels"),
        1
    );
    b.sound();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut seen = Seen::default();
    for round in 0..4 {
        for market in markets {
            let m = b.market(market);
            for token in [m.base, m.quote] {
                let row = b.at(token, pool_row(EX, market));
                let amount = match (round, rng.below(4)) {
                    (0, _) => 1,
                    (_, 0) => 1 + rng.below(50),
                    (_, 1) => 1 + rng.below(row / 1000 + 1),
                    (_, 2) => 1 + rng.below(row),
                    _ => row + rng.below(row * 3),
                };
                holds(&mut b, carol, market, token, amount, &mut seen);
            }
            // A buy and a sale: the pool moves, and a fee goes to each pot.
            let x = b.pool(market).x;
            let _ = b.take(bob, market, 0, 0, 1 + rng.below(x / 20), ANY_BUY, 0);
            let _ = b.take(bob, market, 0, 1, 1 + rng.below(x / 20), ANY_SELL, 0);
        }
        b.sound();
    }
    let pots = markets
        .map(|market| b.pool(market))
        .map(|p| (p.fx > 0, p.fy > 0));
    assert_eq!(
        pots,
        [(true, true), (true, true), (false, false)],
        "the pots of the three markets"
    );
    println!("{seen:?}");
    assert!(
        seen.over >= 12 && seen.one_less >= 12 && seen.too_few >= 1 && seen.unfunded == 0,
        "{seen:?}"
    );
    Ok(())
}

/// The wasm installed on a service's account.
fn code_of(chain: &Chain, service: AccountNumber) -> Vec<u8> {
    let row: CodeRow = chain
        .kv_get(
            DbId::Native,
            &(CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, service),
        )
        .unwrap()
        .expect("the service has code");
    let code: CodeByHashRow = chain
        .kv_get(
            DbId::Native,
            &(
                CODE_BY_HASH_TABLE,
                NATIVE_TABLE_PRIMARY_INDEX,
                row.codeHash,
                row.vmType,
                row.vmVersion,
            ),
        )
        .unwrap()
        .expect("the code is stored");
    code.code
}

/// ANOTHER SERVICE adds to a pool at the market's own ratio, in ONE
/// transaction of which it is the sender of every action: it opens its two
/// spot rows, pays both amounts into them from its own balance, asks
/// `inProportion` and enters. The entry converts nothing (`sold` and
/// `bought` are 0, no fee, no trade on the tape), the shares are in its
/// spot row, and the pool's four figures have each grown by the same
/// factor, rounded up to the atom: the price has not moved.
///
/// `psi` is an account with a service's code on it. It is the SENDER of a
/// pushed transaction, not code calling `ex` from an action of its own: so
/// the second amount is in the transaction's bytes before it runs, taken
/// from the read made just before, and the read INSIDE the transaction
/// must answer that same amount (nothing moved in between). To `ex` the
/// two are the same: it sees the sender.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn another_service_enters_at_the_pools_own_ratio_in_one_transaction(
    chain: Chain,
) -> Result<(), Error> {
    let mut b = Bench::new(chain);
    let (alice, bob, psi) = (b.account("alice"), b.account("bob"), b.account("psi"));
    // The day's token with 4 places against one with 8.
    let (base, quote) = (b.token(4, true), b.token(8, true));
    b.fund(alice, base, 30_000_000_000);
    b.fund(alice, quote, 2_000_000_000);
    b.fund(bob, base, 5_000_000_000);
    b.fund(bob, quote, 1_000_000_000);
    let market = b
        .create_market(alice, base, quote, 25_000_000_000, 1_234_567_890, 3000)
        .id() as u32;
    // A buy and a sale: both pots hold something, and the ratio is no round number.
    b.take(bob, market, 0, 0, 300_000_000, ANY_BUY, 0).ok();
    b.take(bob, market, 0, 1, 123_456_789, ANY_SELL, 0).ok();
    let m = b.market(market);
    let pool = b.pool(market);
    assert!(pool.fx > 0 && pool.fy > 0, "{pool:?}");

    // The other service: an account with code, and both tokens in its OWN balance.
    b.chain
        .deploy_service(psi, &code_of(&b.chain, crate::index::SERVICE))?;
    let code: Option<CodeRow> = b
        .chain
        .kv_get(DbId::Native, &(CODE_TABLE, NATIVE_TABLE_PRIMARY_INDEX, psi))
        .unwrap();
    assert!(
        code.is_some_and(|row| row.codeHash != Checksum256::default()),
        "psi is no service account"
    );
    b.give(psi, base, 2_000_000_000).unwrap();
    b.give(psi, quote, 100_000_000).unwrap();
    assert_eq!(
        (
            b.spot(psi, base),
            b.spot(psi, quote),
            b.spot(psi, m.share_token)
        ),
        (0, 0, 0)
    );

    // What it adds of the base, and what goes with it: by the token
    // service's rows and the test's own arithmetic, and by the read.
    let amount = 1_234_567_891u64;
    let (g, o) = (
        b.at(base, pool_row(EX, market)),
        b.at(quote, pool_row(EX, market)),
    );
    assert_eq!((g, o), (pool.x + pool.fx, pool.y + pool.fy));
    let other = (amount as u128 * o as u128).div_ceil(g as u128) as u64;
    assert!(
        (amount as u128 * o as u128) % g as u128 != 0,
        "an exact ratio shows no rounding"
    );
    let before = b.picture();
    let read = b.in_proportion(psi, market, base, amount);
    assert_eq!(read.ok().result.as_u64(), Some(other));
    assert!(
        read.sent.is_empty() && read.events.is_empty(),
        "the read sent {:?} and said {:?}",
        read.sent,
        read.events
    );
    assert_eq!(b.picture(), before, "the read changed something");

    // ONE transaction, every action sent by the service account.
    let (ex, own) = (
        crate::Wrapper::pack_from(psi),
        tokens::Wrapper::pack_from(psi),
    );
    let pay = |token: u32, amount: u64| {
        own.transfer(
            token,
            Address::own(psi),
            rules::spot(EX, psi),
            amount.into(),
            memo("to the exchange"),
            vec![],
            TransferFlags(0),
            Terms(0),
        )
    };
    let actions = vec![
        ex.open(base),
        ex.open(quote),
        pay(base, amount),
        pay(quote, other),
        ex.inProportion(market, base, amount),
        ex.enterPool(market, amount, other, 0),
    ];
    let (done, returned) = b.push_all(actions);
    assert_eq!(done.refused, None);
    // The read inside the transaction answers the amount it was built with.
    assert_eq!(psio::from_pssz::<u64>(&returned[4]).unwrap(), other);
    let e: EnterResult = psio::from_pssz(&returned[5]).unwrap();
    assert_eq!(
        (e.sold, e.bought, e.fee, e.levels),
        (Pair { base: 0, quote: 0 }, Pair { base: 0, quote: 0 }, 0, 0)
    );
    // Over the whole transaction `ex` said one thing, the pool's figures,
    // and sent three transfers: the two payments into the pool and the
    // shares. No trade: nothing on the tape, no transfer names one.
    let said: Vec<&str> = done
        .events
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(said, ["poolChanged"]);
    let (mine, to_pool) = (rules::spot(EX, psi), pool_row(EX, market));
    let sent: Vec<(u32, Address, Address, u64)> = done
        .sent
        .iter()
        .map(|s| (s.token, s.from, s.to, s.amount))
        .collect();
    assert_eq!(
        sent,
        [
            (base, mine, to_pool, e.paidIn.base),
            (quote, mine, to_pool, e.paidIn.quote),
            (m.share_token, Address::own(EX), mine, e.shares)
        ]
    );
    assert!(done.sent.iter().all(|s| s.data.get("t").is_none()));
    // The shares are in the service's spot row, with what came back.
    assert_eq!(
        (
            b.spot(psi, m.share_token),
            b.spot(psi, base),
            b.spot(psi, quote)
        ),
        (e.shares, e.returned.base, e.returned.quote)
    );
    // THE PRICE HAS NOT MOVED. By the token service's rows: the pool's
    // ratio before, `o / g`, against the one after: the cross products
    // differ by less than two rows, each of the pool's four figures having
    // been rounded up by under an atom. And to the atom by `ex`'s own
    // figures: each is its old value times (T + shares) / T, rounded up.
    let (g2, o2) = (b.at(base, to_pool), b.at(quote, to_pool));
    let (was, is) = (g as u128 * o2 as u128, g2 as u128 * o as u128);
    assert!(
        was < is + 2 * g as u128 && is < was + 2 * o as u128,
        "the pool's rows were {g} / {o} and are {g2} / {o2}"
    );
    scaled(
        &pool,
        &b.pool(market),
        (amount, other),
        &e,
        "the service's entry",
    );
    // What came back is within the bound.
    bounded(
        g,
        o,
        pool.t,
        e.returned.base,
        e.returned.quote,
        "the service's entry",
    );
    b.sound();
    Ok(())
}
