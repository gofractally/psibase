//! Rule 4b, the read `inProportion(market, token, amount)`, in the service;
//! and below it rule 4c, the entry `enterInProportion(market, token, amount,
//! atMost)`, which takes that figure itself and enters with it.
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
use crate::rules::{self, pool_row, Act, EnterOut, Event, Leg, Look, TokenInfo, World};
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
    /// Both tokens of every market are owed (so that K1 looks for the
    /// weakest position; there is none).
    owes: bool,
    /// What the pool owes whoever asks for a position, base and quote
    /// (rule 24); nothing: nobody has a position row. The market's two
    /// debt rows say the same (I19: nobody else is owed).
    due: [u64; 2],
    /// What a row holds of a token, whichever row is asked (token,
    /// atoms); a token that is not named: nothing.
    holds: Vec<(u32, u64)>,
    /// The transfers sent (token, atoms), beside the log.
    sent: RefCell<Vec<(u32, u64)>>,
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
    fn orders_of(&mut self, _: AccountNumber, market: u32, limit: usize) -> Vec<OrderRow> { self.say(&format!("orders_of {market}, at most {limit}")); Vec::new() }
    // Stage 2's rows: the read asks for none of them (no clock step, no queue).
    fn config2(&mut self) -> Config2Row { self.say("config2"); Config2Row { open: crate::params::part::BUILT, borrow_since: 0, defaults: crate::MarginParams::DEFAULTS } }
    fn put_config2(&mut self, _: &Config2Row) { self.say("WRITES config2") }
    fn params(&mut self, market: u32) -> Option<crate::MarginParams> { self.say(&format!("params {market}")); Some(crate::MarginParams::DEFAULTS) }
    fn put_params(&mut self, _: u32, _: &crate::MarginParams) { self.say("WRITES params") }
    fn clock(&mut self, market: u32) -> Option<ClockRow> { self.say(&format!("clock {market}")); None }
    fn put_clock(&mut self, _: &ClockRow) { self.say("WRITES clock") }
    fn position(&mut self, account: AccountNumber, market: u32) -> Option<PositionRow> { self.say("position"); (self.due != [0, 0]).then(|| PositionRow { account, market, held_base: 0, held_quote: 0, ds_base: 0, ds_quote: 0, lend_orders: 0, due_base: self.due[0], due_quote: self.due[1] }) }
    fn put_position(&mut self, _: &PositionRow) { self.say("WRITES position") }
    fn del_position(&mut self, _: AccountNumber, _: u32) { self.say("WRITES position") }
    fn weak(&mut self, _: u32, _: u8, _: u32) -> Option<PositionRow> { self.say("weak"); None }
    fn debt(&mut self, market: u32, t: u8) -> Option<DebtRow> { self.say(&format!("debt {market}")); let (owed, due) = (if self.owes { 1_000 } else { 0 }, self.due[t as usize]); (self.owes || due != 0).then(|| DebtRow { sd: owed, ds: owed as u128, due, ..rules::debt::no_debt(market, t) }) }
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
    fn look(&mut self, token: u32, _: &Address) -> Look { self.say("look"); Look { amount: self.holds.iter().find(|h| h.0 == token).map_or(0, |h| h.1), ..Look::default() } }
    fn transfer(&mut self, token: u32, _: &Address, _: &Address, amount: u64, _: u8, _: &Leg) { self.say("SENDS a transfer"); self.sent.borrow_mut().push((token, amount)) }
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
        owes: false,
        due: [0, 0],
        holds: Vec::new(),
        sent: RefCell::new(Vec::new()),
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

/// RULE 4c UNDER STAGE 2, WHAT THE ENTRY ASKS FOR AND WHEN (`actions-2.md`
/// at rule 4, the action's order (i) to (iii)). (i) The refusals that read
/// no figure ask for NOTHING OF STAGE 2: the market's row, its pool's row,
/// and what every action reads of stage 1; `no market` for the market's row
/// alone. (ii) and (iii): where the FIGURE refuses (`overflow`, `too much`)
/// the action has made its clock step and looked for its covers first: the
/// clock was asked for, and after it the weakest position of each token
/// (K1; both tokens are owed in this world and nobody is in the index).
#[test]
fn the_entry_asks_for_its_clock_and_covers_before_its_figure() {
    let mut world = two_markets();
    world.owes = true;
    let stage_1 = |market: u32| {
        vec![
            format!("market {market}"),
            format!("pool {market}"),
            "config".to_string(),
            "ex".to_string(),
            "sender".to_string(),
            "now".to_string(),
        ]
    };
    for (market, token, amount, said) in [
        (7, 23, 5, NOT_ITS_TOKEN),
        (7, 9, 0, NOT_ITS_TOKEN),
        (7, 21, 0, "zero amount"),
        (1, 22, 0, "zero amount"),
    ] {
        let done = rules::enter_in_proportion(&mut world, market, token, amount, u64::MAX);
        assert_eq!(
            done.map(|_| ()),
            Err(said),
            "enterInProportion({market}, {token}, {amount})"
        );
        assert_eq!(
            world.asked(),
            stage_1(market),
            "what enterInProportion({market}, {token}, {amount}) asked for before `{said}`"
        );
    }
    for (market, token, amount) in [(9, 21, 5), (0, 22, 0)] {
        let done = rules::enter_in_proportion(&mut world, market, token, amount, u64::MAX);
        assert_eq!(done.map(|_| ()), Err("no market"));
        assert_eq!(world.asked(), vec![format!("market {market}")]);
    }
    for (market, token, amount, at_most, said) in [
        // The figure is 100,125,063 (the read's test above): one atom under it.
        (7, 21, 1_000_000, 100_125_062, TOO_MUCH),
        (7, 21, 1_000_000, 0, TOO_MUCH),
        (7, 21, 184_237_029_512_635_897, u64::MAX, "overflow"),
        (7, 21, u64::MAX, u64::MAX, "overflow"),
    ] {
        let done = rules::enter_in_proportion(&mut world, market, token, amount, at_most);
        let at = format!("enterInProportion({market}, {token}, {amount}, {at_most})");
        assert_eq!(done.map(|_| ()), Err(said), "{at}");
        let asked = world.asked();
        assert_eq!(asked[..6], stage_1(market)[..], "{at}");
        let clock = asked
            .iter()
            .position(|a| *a == format!("clock {market}"))
            .unwrap_or_else(|| panic!("{at} is `{said}` before its clock step: {asked:?}"));
        // (The weakest of each token is read once before the clock step too:
        // event 7's figures as the action found them. K1's look is after it.)
        assert_eq!(
            asked[clock..].iter().filter(|a| *a == "weak").count(),
            2,
            "{at}: after its clock step K1 looks at the weakest of each token: {asked:?}"
        );
    }
}

/// Rule 7b's BOUND ON WHAT IT READS, which no vector can see (a build
/// that reads every order of the sender's and keeps 65 answers the same):
/// beside what every action reads of stage 1, `cancelAll` asks for ONE
/// range of the sender's orders of the market, at most 64 rows and one,
/// and with no order of kind LEND among them for nothing of stage 2.
#[test]
fn cancel_all_asks_for_sixty_four_orders_and_one() {
    let mut world = two_markets();
    for market in [7, 1] {
        assert_eq!(rules::cancel_all(&mut world, market), Err("nothing done"));
        assert_eq!(
            world.asked(),
            vec![
                format!("market {market}"),
                format!("pool {market}"),
                "config".to_string(),
                "ex".to_string(),
                "sender".to_string(),
                "now".to_string(),
                format!("orders_of {market}, at most 65"),
            ],
            "what cancelAll({market}) asked for"
        );
    }
}

/// RULE 24's READS (`actions-2.md` section 6, the row of `claimDue`: one
/// position, the market's two token rows), which no vector can see: after
/// its clock step `claimDue` asks for the sender's ONE position row, then
/// for the POOL row's balance of each token of which something IS DUE,
/// and for nothing else: no order, no lend figure, nothing that grows
/// with what the sender or anybody holds. Nothing due: the position
/// alone. (The row holds nothing in this world: `pool is lent out`.)
#[test]
fn claim_due_asks_for_one_position_and_the_rows_that_are_due() {
    let mut world = two_markets();
    for (due, said, rows) in [
        ([0, 0], "nothing to claim", 0),
        ([5, 0], "pool is lent out", 1),
        ([0, 7], "pool is lent out", 1),
        ([5, 7], "pool is lent out", 2),
    ] {
        world.due = due;
        for market in [7, 1] {
            let at = format!("claimDue({market}) with {due:?} due");
            assert_eq!(rules::two::claim_due(&mut world, market), Err(said), "{at}");
            let asked = world.asked();
            let clock = asked
                .iter()
                .position(|a| *a == format!("clock {market}"))
                .unwrap_or_else(|| panic!("{at} is `{said}` before its clock step: {asked:?}"));
            let position = asked
                .iter()
                .position(|a| a == "position")
                .unwrap_or_else(|| panic!("{at} asked for no position: {asked:?}"));
            assert!(clock < position, "{at}: {asked:?}");
            let mut want = vec!["position"];
            want.resize(1 + rows, "look");
            assert_eq!(asked[position..], want[..], "{at}: all it asked: {asked:?}");
        }
    }
    world.due = [5, 7];
    assert_eq!(rules::two::claim_due(&mut world, 9), Err("no market"));
    assert_eq!(world.asked(), vec!["market 9".to_string()]);
}

/// RULE 24, EACH TOKEN ON ITS OWN (the model's note 3 of 19 Dec: "one
/// token paid while the other waits", which no play of the model
/// reaches): an account owed 5 base and 7 quote of market 7 (tokens 21
/// and 22; a lender on both sides whose interest neither row held). What
/// the POOL row holds whole of a token is paid, that token and nothing
/// of the other; a row an atom short pays nothing of its token; neither:
/// `pool is lent out`, nothing sent. A STATE WRITTEN BY HAND, not played:
/// a person reaches it by lending both tokens out, and no vector does.
#[test]
fn claim_due_pays_the_token_the_row_holds_and_lets_the_other_wait() {
    let mut world = two_markets();
    world.due = [5, 7];
    for (base, quote, want) in [
        (5, 6, Ok(vec![(21, 5)])),
        (4, 7, Ok(vec![(22, 7)])),
        (5, 7, Ok(vec![(21, 5), (22, 7)])),
        (1 << 40, 1 << 40, Ok(vec![(21, 5), (22, 7)])),
        (4, 6, Err("pool is lent out")),
        (0, 0, Err("pool is lent out")),
    ] {
        world.holds = vec![(21, base), (22, quote)];
        let got = rules::two::claim_due(&mut world, 7).map(|()| world.sent.take());
        assert_eq!(got, want, "the row holds {base} base and {quote} quote");
        assert!(
            world.sent.take().is_empty(),
            "a refused claim sent a transfer"
        );
        let asked = world.asked();
        let writes = |what: &str| asked.iter().filter(|a| *a == what).count();
        let paid = want.as_ref().map_or(0, |sent| sent.len());
        assert_eq!(writes("SENDS a transfer"), paid, "{asked:?}");
        assert_eq!(writes("WRITES position"), paid.min(1), "{asked:?}");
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

/// A chain with the real token service and three markets of very
/// different atoms: 4 places against 4 at a price of 100, with an ask at
/// the pool's own price that a buy has partly filled; 8 places against 0,
/// where one quote atom is worth some 44,000 base atoms; 0 places against
/// 8 with no fee (its pots stay empty). `bob` trades, `carol` enters.
fn three_markets(chain: Chain) -> (Bench, AccountNumber, AccountNumber, [u32; 3]) {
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
    (b, bob, carol, markets)
}

/// The property on a chain with the real token service, over the three
/// markets of very different atoms. Between the rounds trades move every
/// pool and fill the pots of the two that charge. Amounts from one atom to
/// several times the pool.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn on_the_chain_the_answer_enters_with_no_leg(chain: Chain) -> Result<(), Error> {
    let (mut b, bob, carol, markets) = three_markets(chain);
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

/// A market of the day's token with 4 places against one with 8, both
/// pots holding something and its ratio no round number; and `psi`, AN
/// ACCOUNT WITH A SERVICE'S CODE on it, with both tokens in its OWN
/// balance and no row at the exchange. The bench, `bob` (who trades),
/// `psi` and the market.
fn a_service_account(chain: Chain) -> Result<(Bench, AccountNumber, AccountNumber, u32), Error> {
    let mut b = Bench::new(chain);
    let (alice, bob, psi) = (b.account("alice"), b.account("bob"), b.account("psi"));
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
    Ok((b, bob, psi, market))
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
    let (mut b, _, psi, market) = a_service_account(chain)?;
    let m = b.market(market);
    let (base, quote) = (m.base, m.quote);
    let pool = b.pool(market);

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

// =====================================================================
// Rule 4c, the entry `enterInProportion(market, token, amount, atMost)`
// =====================================================================
//
// `model/CONTRACT-NOTES.md`, "Rule 4c". The action takes rule 4b's figure
// itself, on the rows as they stand; refuses `too much` where the figure
// is over `atMost`; and makes rule 4's entry of exactly the two amounts.
// It never trades: an entry that would is refused `fault: leg`.
//
// Here: the service's rule against the model's over pools of any size, in
// a world kept in memory; the promise that a leg is refused, never made;
// the real action on a chain over the three markets, from either token;
// and another SERVICE ACCOUNT that pays in at most, enters and finds the
// rest in its row, in one transaction. The five `proportion-enter-`
// vectors are played by the driver beside these.

const TOO_MUCH: &str = "too much";
const LEG: &str = "fault: leg";
/// The entrant, in the model and in the world kept in memory.
const WHO: &str = "psi";

/// A world of ONE market with nothing in its book, kept in memory: the
/// market's and the pool's rows, the token service's rows that an entry
/// touches, and what the action sent and said. A transfer out of a row
/// that does not hold it stops the test.
#[derive(Clone)]
struct Mem {
    who: AccountNumber,
    market: MarketRow,
    pool: PoolRow,
    /// The token service's rows: a token, a row, what it holds.
    rows: Vec<(u32, Address, u64)>,
    sent: Vec<(u32, Address, Address, u64, Leg)>,
    said: Vec<Event>,
}

impl Mem {
    /// The world of a market and its pool, with what the entrant holds of
    /// the base and of the quote in his spot rows.
    fn of(market: &MarketRow, pool: &PoolRow, holding: (u64, u64)) -> Mem {
        let (at_pool, mine) = (pool_row(EX, market.id), rules::spot(EX, acct(WHO)));
        Mem {
            who: acct(WHO),
            market: market.clone(),
            pool: pool.clone(),
            rows: vec![
                (market.base, at_pool, pool.x + pool.fx),
                (market.quote, at_pool, pool.y + pool.fy),
                (market.base, mine, holding.0),
                (market.quote, mine, holding.1),
            ],
            sent: Vec::new(),
            said: Vec::new(),
        }
    }
    fn row(&mut self, token: u32, at: &Address) -> &mut u64 {
        let found = self.rows.iter().position(|r| r.0 == token && r.1 == *at);
        let i = found.unwrap_or_else(|| {
            self.rows.push((token, *at, 0));
            self.rows.len() - 1
        });
        &mut self.rows[i].2
    }
    /// What an entry into a market with an empty book has no use for.
    fn not(&self, what: &str) -> ! {
        panic!("the entry asked its world for {what}")
    }
}

#[rustfmt::skip]
impl World for Mem {
    fn ex(&self) -> AccountNumber { EX }
    fn sender(&self) -> AccountNumber { self.who }
    fn now(&self) -> u32 { 1000 }
    fn config(&mut self) -> ConfigRow { ConfigRow { next_market: 8, next_order: 1, max_levels: 32 } }
    fn put_config(&mut self, _: &ConfigRow) { self.not("put_config") }
    fn market(&mut self, id: u32) -> Option<MarketRow> { (id == self.market.id).then(|| self.market.clone()) }
    fn put_market(&mut self, _: &MarketRow) { self.not("put_market") }
    fn market_of_pair(&mut self, _: u32, _: u32, _: u32) -> bool { self.not("market_of_pair") }
    fn pool(&mut self, id: u32) -> Option<PoolRow> { (id == self.pool.id).then(|| self.pool.clone()) }
    fn put_pool(&mut self, p: &PoolRow) { self.pool = p.clone() }
    fn accepted(&mut self, _: u32) -> bool { self.not("accepted") }
    fn set_accepted(&mut self, _: u32, _: u32) { self.not("set_accepted") }
    fn share_of(&mut self, _: u32) -> u32 { self.not("share_of") }
    fn next_seq(&mut self) -> u64 { 1 << 32 }
    fn head(&mut self, _: u32, _: u8, _: u32) -> Option<LevelRow> { self.not("head") }
    fn put_head(&mut self, _: &LevelRow) { self.not("put_head") }
    fn del_head(&mut self, _: u32, _: u8, _: u32) { self.not("del_head") }
    fn gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<GenRow> { self.not("gen") }
    fn put_gen(&mut self, _: &GenRow) { self.not("put_gen") }
    fn del_gen(&mut self, _: &GenRow) { self.not("del_gen") }
    fn book_add(&mut self, _: u32, _: u8, _: u32) { self.not("book_add") }
    fn book_del(&mut self, _: u32, _: u8, _: u32) { self.not("book_del") }
    fn best(&mut self, _: u32, _: u8) -> Option<u32> { None }
    fn best_beyond(&mut self, _: u32, _: u8, _: u32) -> Option<u32> { None }
    fn order(&mut self, _: u64) -> Option<OrderRow> { self.not("order") }
    fn put_order(&mut self, _: &OrderRow) { self.not("put_order") }
    fn del_order(&mut self, _: &OrderRow) { self.not("del_order") }
    fn orders_of(&mut self, _: AccountNumber, _: u32, _: usize) -> Vec<OrderRow> { self.not("orders_of") }
    // Stage 2's rows, AS THE MODEL'S TWIN HAS THEM (a market with nothing of stage 2): no part is open, the
    // market has its parameters and its two debt rows, nobody owes, lends or waits, and its clock stepped in
    // this block already, so the entry's clock step finds nothing to do. Nothing of stage 2 is written.
    fn config2(&mut self) -> Config2Row { Config2Row { open: 0, borrow_since: 0, defaults: crate::MarginParams::DEFAULTS } }
    fn put_config2(&mut self, _: &Config2Row) { self.not("put_config2") }
    fn params(&mut self, _: u32) -> Option<crate::MarginParams> { Some(crate::MarginParams::DEFAULTS) }
    fn put_params(&mut self, _: u32, _: &crate::MarginParams) { self.not("put_params") }
    fn clock(&mut self, market: u32) -> Option<ClockRow> { Some(ClockRow { market, time: 1000, slow: 0, cover_turn: rules::debt::FIRST_TURN }) }
    fn put_clock(&mut self, _: &ClockRow) { self.not("put_clock") }
    fn position(&mut self, _: AccountNumber, _: u32) -> Option<PositionRow> { None }
    fn put_position(&mut self, _: &PositionRow) { self.not("put_position") }
    fn del_position(&mut self, _: AccountNumber, _: u32) { self.not("del_position") }
    fn weak(&mut self, _: u32, _: u8, _: u32) -> Option<PositionRow> { None }
    fn debt(&mut self, market: u32, t: u8) -> Option<DebtRow> { Some(DebtRow { rate: crate::MarginParams::DEFAULTS.rateInitialPpm, stepped: 1000, ..rules::debt::no_debt(market, t) }) }
    fn put_debt(&mut self, _: &DebtRow) { self.not("put_debt") }
    fn lend_gen(&mut self, _: u32, _: u8, _: u32, _: u32) -> Option<LendGenRow> { None }
    fn put_lend_gen(&mut self, _: &LendGenRow) { self.not("put_lend_gen") }
    fn del_lend_gen(&mut self, _: &LendGenRow) { self.not("del_lend_gen") }
    fn lend_levels(&mut self, _: u32, _: u8, _: u32, _: u32, _: bool, _: u32) -> Vec<LendGenRow> { Vec::new() }
    fn lend_order(&mut self, _: u64) -> Option<LendOrderRow> { None }
    fn put_lend_order(&mut self, _: &LendOrderRow) { self.not("put_lend_order") }
    fn del_lend_order(&mut self, _: &LendOrderRow) { self.not("del_lend_order") }
    fn queue(&mut self, _: u32) -> Option<QueueRow> { None }
    fn put_queue(&mut self, _: &QueueRow) { self.not("put_queue") }
    fn qgen(&mut self, _: u32, _: u32) -> Option<QGenRow> { None }
    fn put_qgen(&mut self, _: &QGenRow) { self.not("put_qgen") }
    fn del_qgen(&mut self, _: &QGenRow) { self.not("del_qgen") }
    fn newest_qgen(&mut self, _: u32) -> Option<u32> { None }
    fn exit(&mut self, _: AccountNumber, _: u32) -> Option<ExitRow> { None }
    fn put_exit(&mut self, _: &ExitRow) { self.not("put_exit") }
    fn del_exit(&mut self, _: &ExitRow) { self.not("del_exit") }
    fn token(&mut self, _: u32) -> Option<TokenInfo> { self.not("token") }
    fn accept(&mut self, _: u32) { self.not("accept") }
    fn look(&mut self, token: u32, at: &Address) -> Look { Look { amount: *self.row(token, at), exists: true, frozen: false } }
    fn transfer(&mut self, token: u32, from: &Address, to: &Address, amount: u64, _: u8, leg: &Leg) {
        let has = self.row(token, from);
        assert!(*has >= amount, "a row of token {token} holds {has} and {amount} is taken from it");
        *has -= amount;
        *self.row(token, to) += amount;
        self.sent.push((token, *from, *to, amount, *leg));
    }
    fn open_row(&mut self, _: u32, _: &Address, _: u8) { self.not("open_row") }
    fn new_share_token(&mut self, _: u8) -> u32 { self.not("new_share_token") }
    fn mint(&mut self, token: u32, amount: u64) { *self.row(token, &Address::own(EX)) += amount }
    fn burn(&mut self, _: u32, _: u64) { self.not("burn") }
    fn emit(&mut self, e: Event) { self.said.push(e) }
    fn index(&mut self, _: crate::index::Record) {}
}

/// The model in the state of a [`Mem`]: the same market and pool, the same
/// holding, the pool's shares with somebody else.
fn twin(
    market: &MarketRow,
    quote_precision: u8,
    pool: &PoolRow,
    holding: (u64, u64),
) -> ex_model::Model {
    use ex_model::ledger::terms;
    let token = |precision: u8, issuer: &str| ex_model::Token {
        precision,
        flags: ex_model::ledger::flags::LISTABLE,
        may_proxy: 0,
        issuer: issuer.into(),
        supply: 0,
        denies_ex: false,
    };
    let mut ledger = ex_model::Ledger::default();
    ledger
        .tokens
        .insert(market.base, token(market.bp, "issuer"));
    ledger
        .tokens
        .insert(market.quote, token(quote_precision, "issuer"));
    ledger
        .tokens
        .insert(market.share_token, token(market.bp, "ex"));
    ledger
        .accepted
        .extend([market.base, market.quote, market.share_token]);
    let (at_pool, mine) = (
        ex_model::Address::pool(market.id),
        ex_model::Address::spot(WHO),
    );
    ledger.fund(&at_pool, market.base, pool.x + pool.fx, terms::POOL);
    ledger.fund(&at_pool, market.quote, pool.y + pool.fy, terms::POOL);
    ledger.fund(
        &ex_model::Address::spot("alice"),
        market.share_token,
        pool.t,
        terms::SPOT,
    );
    ledger.fund(&mine, market.base, holding.0, terms::SPOT);
    ledger.fund(&mine, market.quote, holding.1, terms::SPOT);
    let mut model = ex_model::Model::new(ledger);
    model.markets.insert(
        market.id,
        ex_model::model::Market {
            base: market.base,
            quote: market.quote,
            bp: market.bp,
            fee_ppm: market.fee_ppm,
            share_token: market.share_token,
            x: pool.x,
            y: pool.y,
            fx: pool.fx,
            fy: pool.fy,
            t: pool.t,
            unclaimed: [0, 0],
            last: None,
            next_g: 0,
        },
    );
    // Stage 2's figures of the market, as [`Mem`] answers them: no part is open, the market has the
    // defaults, nothing is owed, nobody waits, and its clock is at the time the entry is asked at
    // (1000): the entry's clock step finds nothing to do.
    let params = model.s2.defaults;
    let debt = || ex_model::stage2::Debt {
        rate: params.rate_initial_ppm,
        stepped: 1000,
        ..Default::default()
    };
    model.s2.markets.insert(
        market.id,
        ex_model::stage2::Market2 {
            params,
            time: 1000,
            slow: ex_model::clock::slow_at(pool.x, pool.y),
            cover_turn: 1,
            debt: [debt(), debt()],
            queue: Default::default(),
        },
    );
    model.next_market = market.id + 1;
    model.max_levels = 32;
    model.at_block(1);
    ex_model::check::check_state(&model).unwrap_or_else(|t| panic!("the twin is no state: {t}"));
    model
}

/// ONE QUESTION, put to the service's rule in a world and to the model in
/// the same state. Both refuse it, in the same words; or both do it, and
/// then the result, the pool's row, every transfer (its token, its two
/// rows, its amount and what its `data` says) and the events are the same.
/// The refusal's text, or what the service's rule answered.
fn same_entry(
    world: &Mem,
    model: &ex_model::Model,
    token: u32,
    amount: u64,
    at_most: u64,
) -> Result<EnterOut, String> {
    let id = world.market.id;
    let at = format!(
        "enterInProportion({id}, {token}, {amount}, {at_most}) in {:?}",
        world.pool
    );
    let mut w = world.clone();
    let service = rules::enter_in_proportion(&mut w, id, token, amount, at_most);
    let said = model.step(
        1000,
        WHO,
        &ex_model::Action::EnterInProportion {
            market: id,
            token,
            amount,
            at_most,
        },
    );
    let (out, (after, outcome)) = match (service, said) {
        (Err(service), Err(model)) => {
            assert_eq!(service, model.as_str(), "{at}: the refusal");
            return Err(model);
        }
        (Ok(out), Ok(done)) => (out, done),
        (service, model) => panic!(
            "{at}: the service {service:?}, the model {:?}",
            model.map(|(_, outcome)| outcome.result)
        ),
    };
    let ex_model::Answer::Enter(e) = &outcome.result else {
        panic!("{at}: the model answers {:?}", outcome.result)
    };
    let pair = |p: &ex_model::Pair| (p.base, p.quote);
    assert_eq!(
        out,
        EnterOut {
            shares: e.shares,
            sold: pair(&e.sold),
            bought: pair(&e.bought),
            fee: e.fee,
            paid_in: pair(&e.paid_in),
            returned: pair(&e.returned),
            levels: e.levels,
            whole: true,
        },
        "{at}: the result"
    );
    let mk = &after.markets[&id];
    assert_eq!(
        (w.pool.x, w.pool.y, w.pool.fx, w.pool.fy, w.pool.t),
        (mk.x, mk.y, mk.fx, mk.fy, mk.t),
        "{at}: the pool's row"
    );
    // The model's three rows of an entry, as the service names them.
    let row = |a: &ex_model::Address| {
        if *a == ex_model::Address::spot(WHO) {
            rules::spot(EX, world.who)
        } else if *a == ex_model::Address::pool(id) {
            pool_row(EX, id)
        } else if *a == ex_model::Address::issuer() {
            Address::own(EX)
        } else {
            panic!("{at}: the model's entry sends to or from {a:?}")
        }
    };
    let sent: Vec<_> = w
        .sent
        .iter()
        .map(|(token, from, to, amount, leg)| {
            (*token, *from, *to, *amount, leg.w, leg.bq, leg.f, leg.t)
        })
        .collect();
    let modelled: Vec<_> = outcome
        .transfers
        .iter()
        .map(|t| {
            let d = &t.data;
            (
                t.token,
                row(&t.from),
                row(&t.to),
                t.amount,
                d.w,
                d.b.zip(d.q),
                d.f,
                d.t,
            )
        })
        .collect();
    assert_eq!(sent, modelled, "{at}: the transfers");
    // What the service said, as the model writes an event (None: an event
    // the model's entry into an empty book never sends).
    let said: Vec<Option<ex_model::Event>> = w
        .said
        .iter()
        .map(|e| match e {
            Event::PoolChanged(p, time) => Some(ex_model::Event::PoolChanged {
                market: p.id,
                x: p.x,
                y: p.y,
                t: p.t,
                fx: p.fx,
                fy: p.fy,
                time: *time,
            }),
            _ => None,
        })
        .collect();
    let modelled: Vec<Option<ex_model::Event>> = outcome.events.iter().cloned().map(Some).collect();
    assert_eq!(said, modelled, "{at}: the events");
    Ok(out)
}

/// What the comparison with the model looked at.
#[derive(Default, Debug)]
struct Compared {
    /// Entries made: with the base given, with the quote given; those that
    /// left some of the given amount in the sender's row.
    by_base: u32,
    by_quote: u32,
    part: u32,
    too_much: u32,
    unfunded: u32,
    too_few: u32,
    overflow: u32,
    /// Refused by rule 4b's other three texts.
    otherwise: u32,
}

/// THE SAME RULE: over pools of any size, with any pots, shares, fee and
/// precision, by an entrant who holds everything or only a part, the
/// service's `enterInProportion` does and refuses exactly what the
/// model's does. For both tokens and tokens that are not the market's; no
/// amount, one atom, any amount, an exact ratio, the two amounts at the
/// edge of the u64; under a bound one atom short of the figure, the figure
/// itself, a little over it, and no bound at all. (What the entry IS, the
/// model's own property holds for the model, and the chain's rows below
/// for the service.)
#[test]
fn the_service_enters_in_proportion_what_the_model_enters() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let mut seen = Compared::default();
    for _ in 0..500 {
        let bp = rng.below(9) as u8;
        let x = rng.sized(62).max(ex_model::math::min_x(bp) as u64);
        let y = rng.sized(62).max(ex_model::math::MIN_Y);
        let mut pot = |of: u64| match rng.below(4) {
            0 => 0,
            1 => 1,
            2 => rng.sized(10).min(of),
            _ => rng.sized(62).min(of),
        };
        let (fx, fy) = (pot(x), pot(y));
        let market = MarketRow {
            id: 3,
            base: 5,
            quote: 6,
            bp,
            fee_ppm: [0, 1, 1000, 3000, 100_000][rng.below(5) as usize],
            share_token: 7,
            lo: 5,
            hi: 6,
        };
        let pool = pool_of(3, x, y, fx, fy, rng.sized(62));
        // The entrant holds all the rest of a token's u64, or any part of it.
        let mut held = |row: u64| match rng.below(4) {
            0 => rng.sized(62).min(u64::MAX - row),
            _ => u64::MAX - row,
        };
        let holding = (held(x + fx), held(y + fy));
        let world = Mem::of(&market, &pool, holding);
        let model = twin(&market, rng.below(9) as u8, &pool, holding);
        for token in [5, 6, 7, 0] {
            let (g, o) = if token == 6 {
                (y as u128 + fy as u128, x as u128 + fx as u128)
            } else {
                (x as u128 + fx as u128, y as u128 + fy as u128)
            };
            let edge = u64::MAX as u128 * g / o;
            let mut amounts = vec![0, 1, 2, rng.sized(20), rng.sized(62)];
            amounts.extend(
                [edge, edge + 1, g / gcd(g, o)]
                    .into_iter()
                    .filter_map(|a| u64::try_from(a).ok()),
            );
            for amount in amounts {
                // The other token's amount where there is one, by the
                // test's own arithmetic: the bounds are set around it.
                let product = amount as u128 * o;
                let figure =
                    (token == 5 || token == 6) && amount > 0 && product <= u64::MAX as u128 * g;
                let bounds = if figure {
                    let other = product.div_ceil(g) as u64;
                    vec![
                        other - 1,
                        other,
                        other.saturating_add(1 + rng.below(1000)),
                        u64::MAX,
                    ]
                } else {
                    vec![0, u64::MAX]
                };
                for at_most in bounds {
                    match same_entry(&world, &model, token, amount, at_most) {
                        Ok(out) => {
                            let paid = if token == 5 {
                                seen.by_base += 1;
                                out.paid_in.0
                            } else {
                                seen.by_quote += 1;
                                out.paid_in.1
                            };
                            seen.part += (paid < amount) as u32;
                        }
                        Err(text) => {
                            *(match text.as_str() {
                                TOO_MUCH => &mut seen.too_much,
                                "insufficient funds" => &mut seen.unfunded,
                                "too few shares" => &mut seen.too_few,
                                "overflow" => &mut seen.overflow,
                                _ => &mut seen.otherwise,
                            }) += 1
                        }
                    }
                }
            }
        }
    }
    println!("{seen:?}");
    // Not a run of refusals, nor of one refusal.
    assert!(
        seen.by_base >= 300
            && seen.by_quote >= 300
            && seen.part >= 300
            && seen.too_much >= 1000
            && seen.unfunded >= 300
            && seen.too_few >= 300
            && seen.overflow >= 300
            && seen.otherwise >= 1000,
        "{seen:?}"
    );
}

/// RULE 4c NEVER SELLS, and the promise is its own. Rule 4b's figure makes
/// rule 4 convert nothing, so no action reaches this: here rule 4c's entry
/// (`Act::enter_with_no_leg`) is given two amounts that are NOT in
/// proportion. Rule 4 itself converts the excess of either token, as it
/// should; rule 4c's entry of the same two amounts is refused `fault:
/// leg`. (Market 7's rows of the read's test above: 1,000,000 base go with
/// 100,125,063 quote.)
#[test]
fn an_entry_in_proportion_that_would_trade_is_refused() {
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
    let pool = pool_of(3, 999_375_586, 100_062_480_414, 0, 62_481, 1_000_000_000);
    let world = Mem::of(&market, &pool, (1 << 40, 1 << 50));
    // Twice the quote: quote is sold for base. Twice the base: base is sold.
    for (base, quote, sells_base) in [
        (1_000_000, 200_250_126, false),
        (2_000_000, 100_125_063, true),
    ] {
        let mut w = world.clone();
        let out = Act::new(&mut w, 3).unwrap().enter(base, quote, 0).unwrap();
        let (sold, bought) = if sells_base {
            (out.sold.0, out.bought.1)
        } else {
            (out.sold.1, out.bought.0)
        };
        assert!(
            sold > 0 && bought > 0,
            "rule 4's entry of ({base}, {quote}) converts nothing: {out:?}"
        );
        let mut w = world.clone();
        assert_eq!(
            Act::new(&mut w, 3).unwrap().enter_with_no_leg(base, quote),
            Err(LEG),
            "rule 4c's entry of ({base}, {quote})"
        );
    }
}

/// What the run on the chain looked at.
#[derive(Default, Debug)]
struct Entries {
    /// Entries made: with the base given, with the quote given; those that
    /// left some of the given amount in the sender's row.
    by_base: u32,
    by_quote: u32,
    part: u32,
    too_few: u32,
    /// Entries made under each bound: the figure itself, a little over
    /// it, all the sender holds, none.
    bounds: [u32; 4],
}

/// The whole of rule 4c for one question, on the chain. `other` is the
/// other token's amount by the TOKEN SERVICE's rows and the test's own
/// arithmetic. One atom under it as the bound is `too much`. With the
/// bound it is given (`bound`: 0 the figure itself, 1 a little over it, 2
/// all the sender holds, 3 none) the entry is made, and then: the sender's
/// rows fell by `paidIn` and by nothing else and hold the shares; there is
/// no leg and nothing is returned; `paidIn` is within the two amounts and
/// is what the shares cost, each of the pool's four figures having grown
/// by the same factor rounded up to the atom; and the shares are the most
/// the two amounts pay for. Or it is rule 4's own `too few shares`.
fn enters(
    b: &mut Bench,
    who: AccountNumber,
    (market, token, amount): (u32, u32, u64),
    bound: usize,
    seen: &mut Entries,
) {
    let m = b.market(market);
    let from_base = token == m.base;
    let other_token = if from_base { m.quote } else { m.base };
    let (g, o) = (
        b.at(token, pool_row(EX, market)),
        b.at(other_token, pool_row(EX, market)),
    );
    // (The amounts of this test are at most four times a row: the figure
    // fits a u64. The end of the u64 is the vectors' and the model's.)
    let other = (amount as u128 * o as u128).div_ceil(g as u128) as u64;
    let at = format!(
        "enterInProportion({market}, {token}, {amount}) on rows {g} / {o}, the figure {other}"
    );
    let short = b.enter_in_proportion(who, market, token, amount, other - 1);
    assert_eq!(
        short.refused.as_deref(),
        Some(TOO_MUCH),
        "{at}: with the bound one atom under the figure"
    );
    let held = (
        b.spot(who, m.base),
        b.spot(who, m.quote),
        b.spot(who, m.share_token),
    );
    let at_most = [
        other,
        other + 1 + other / 7,
        if from_base { held.1 } else { held.0 },
        u64::MAX,
    ][bound];
    let (base, quote) = if from_base {
        (amount, other)
    } else {
        (other, amount)
    };
    let pool = b.pool(market);
    // What `sh` shares cost of the base and of the quote: each of the
    // pool's two figures of a token, rounded up.
    let cost = |sh: u64| {
        let up = |v: u64| (v as u128 * sh as u128).div_ceil(pool.t as u128);
        (up(pool.x) + up(pool.fx), up(pool.y) + up(pool.fy))
    };
    let done = b.enter_in_proportion(who, market, token, amount, at_most);
    match done.refused.as_deref() {
        None => {
            let e = entered(&done);
            assert_eq!(
                (
                    b.spot(who, m.base),
                    b.spot(who, m.quote),
                    b.spot(who, m.share_token)
                ),
                (
                    held.0 - e.paidIn.base,
                    held.1 - e.paidIn.quote,
                    held.2 + e.shares
                ),
                "{at}, at most {at_most}: the sender's rows after {e:?}"
            );
            no_leg(who, &m, &done, &at);
            assert!(
                e.paidIn.base <= base && e.paidIn.quote <= quote,
                "{at}: paid in {:?}, more than ({base}, {quote})",
                e.paidIn
            );
            // Nothing is returned: what was taken is what was paid in.
            scaled(
                &pool,
                &b.pool(market),
                (e.paidIn.base, e.paidIn.quote),
                &e,
                &at,
            );
            let more = cost(e.shares + 1);
            assert!(
                more.0 > base as u128 || more.1 > quote as u128,
                "{at}: ({base}, {quote}) pays for more than the {} shares minted",
                e.shares
            );
            let paid = if from_base {
                seen.by_base += 1;
                e.paidIn.base
            } else {
                seen.by_quote += 1;
                e.paidIn.quote
            };
            seen.part += (paid < amount) as u32;
            seen.bounds[bound] += 1;
        }
        Some("too few shares") => {
            // Rule 4's own refusal: the two amounts do not pay for one share.
            let one = cost(1);
            assert!(
                one.0 > base as u128 || one.1 > quote as u128,
                "{at}: `too few shares` and ({base}, {quote}) pays for a share of {pool:?}"
            );
            seen.too_few += 1;
        }
        Some(text) => panic!("{at}, at most {at_most}: refused `{text}`"),
    }
}

/// Rule 4c on a chain with the real token service, over the three markets
/// of very different atoms, FROM EITHER TOKEN, under every kind of bound.
/// In the first round the ask of the first market still rests at its
/// pool's own price. Between the rounds trades move every pool and fill
/// the pots of the two that charge. Amounts from one atom to several
/// times the pool.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn on_the_chain_the_entry_takes_the_proportion_itself(chain: Chain) -> Result<(), Error> {
    let (mut b, bob, carol, markets) = three_markets(chain);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut seen = Entries::default();
    let mut bound = 0;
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
                enters(&mut b, carol, (market, token, amount), bound % 4, &mut seen);
                bound += 1;
            }
            // A buy and a sale: the pool moves, and a fee goes to each pot.
            let x = b.pool(market).x;
            let _ = b.take(bob, market, 0, 0, 1 + rng.below(x / 20), ANY_BUY, 0);
            let _ = b.take(bob, market, 0, 1, 1 + rng.below(x / 20), ANY_SELL, 0);
        }
        // Six questions a round: one step more, and a token of a market
        // meets another bound in every round.
        bound += 1;
        b.sound();
    }
    println!("{seen:?}");
    assert!(
        seen.by_base >= 6
            && seen.by_quote >= 6
            && seen.part >= 4
            && seen.too_few >= 1
            && seen.bounds.iter().all(|n| *n >= 3),
        "{seen:?}"
    );
    Ok(())
}

/// ANOTHER SERVICE puts a whole amount of one token into a pool with
/// exactly enough of the other, in ONE transaction of which it is the
/// sender of every action, and without asking first: it pays the amount
/// and AT MOST what it is ready to give of the other token into its two
/// spot rows and calls `enterInProportion` with that bound. First with the
/// base given, then, after a trade has moved the pool, with the quote
/// given.
///
/// The typed result, read back from the transaction, says what happened:
/// nothing sold, nothing bought, no fee, no level, nothing returned;
/// `paidIn` is what the shares cost. THE REST IS STILL IN ITS ROW: the
/// room between the figure and the bound, and the atoms of the two amounts
/// that whole shares did not cost. The shares are the most the amount and
/// the figure pay for, and the figure is the test's own, from the token
/// service's rows before the transaction.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn another_service_pays_in_at_most_and_enters_in_one_transaction(
    chain: Chain,
) -> Result<(), Error> {
    let (mut b, bob, psi, market) = a_service_account(chain)?;
    let m = b.market(market);
    let (mine, to_pool) = (rules::spot(EX, psi), pool_row(EX, market));
    // What its three spot rows hold: the base, the quote, the shares.
    let mut rows = (0u64, 0u64, 0u64);
    for (token, amount) in [(m.base, 1_234_567_891u64), (m.quote, 30_000_001u64)] {
        let from_base = token == m.base;
        let other_token = if from_base { m.quote } else { m.base };
        let pool = b.pool(market);
        let (g, o) = (b.at(token, to_pool), b.at(other_token, to_pool));
        let other = (amount as u128 * o as u128).div_ceil(g as u128) as u64;
        // Its bound: a twentieth over what it reckons with.
        let at_most = other + other / 20;
        let at = format!(
            "enterInProportion({market}, {token}, {amount}, {at_most}) on rows {g} / {o}, the figure {other}"
        );

        // ONE transaction, every action sent by the service account.
        let (ex, own) = (
            crate::Wrapper::pack_from(psi),
            tokens::Wrapper::pack_from(psi),
        );
        let pay = |token: u32, amount: u64| {
            own.transfer(
                token,
                Address::own(psi),
                mine,
                amount.into(),
                memo("to the exchange"),
                vec![],
                TransferFlags(0),
                Terms(0),
            )
        };
        let mut actions = if from_base {
            vec![ex.open(m.base), ex.open(m.quote)]
        } else {
            Vec::new()
        };
        actions.extend([
            pay(token, amount),
            pay(other_token, at_most),
            ex.enterInProportion(market, token, amount, at_most),
        ]);
        let entry = actions.len() - 1;
        let (done, returned) = b.push_all(actions);
        assert_eq!(done.refused, None, "{at}");
        // THE TYPED RESULT, as the transaction returned it.
        let e: EnterResult = psio::from_pssz(&returned[entry]).unwrap();
        let nothing = Pair { base: 0, quote: 0 };
        assert_eq!(
            (e.sold, e.bought, e.fee, e.levels, e.returned),
            (nothing, nothing, 0, 0, nothing),
            "{at}: {e:?}"
        );
        // `paidIn` is what the shares cost, and the price has not moved:
        // each of the pool's four figures grew by the same factor.
        scaled(
            &pool,
            &b.pool(market),
            (e.paidIn.base, e.paidIn.quote),
            &e,
            &at,
        );
        // THE REST IS STILL IN ITS ROW.
        let (paid_given, paid_other) = if from_base {
            (e.paidIn.base, e.paidIn.quote)
        } else {
            (e.paidIn.quote, e.paidIn.base)
        };
        let (rest_given, rest_other) = (amount - paid_given, at_most - paid_other);
        rows = if from_base {
            (rows.0 + rest_given, rows.1 + rest_other, rows.2 + e.shares)
        } else {
            (rows.0 + rest_other, rows.1 + rest_given, rows.2 + e.shares)
        };
        assert_eq!(
            (
                b.spot(psi, m.base),
                b.spot(psi, m.quote),
                b.spot(psi, m.share_token)
            ),
            rows,
            "{at}: the service's rows after {e:?}"
        );
        // The shares are the most that `amount` and the figure pay for:
        // one more costs more than one of the two.
        let up = |v: u64| (v as u128 * (e.shares as u128 + 1)).div_ceil(pool.t as u128);
        let (more_base, more_quote) = (up(pool.x) + up(pool.fx), up(pool.y) + up(pool.fy));
        let (base, quote) = if from_base {
            (amount, other)
        } else {
            (other, amount)
        };
        assert!(
            more_base > base as u128 || more_quote > quote as u128,
            "{at}: ({base}, {quote}) pays for more than the {} shares minted",
            e.shares
        );
        // Over the whole transaction `ex` said one thing, the pool's
        // figures, and sent three transfers, none of them part of a trade.
        let said: Vec<&str> = done
            .events
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(said, ["poolChanged"], "{at}");
        let sent: Vec<(u32, Address, Address, u64, bool)> = done
            .sent
            .iter()
            .map(|s| (s.token, s.from, s.to, s.amount, s.data.get("t").is_some()))
            .collect();
        assert_eq!(
            sent,
            [
                (m.base, mine, to_pool, e.paidIn.base, false),
                (m.quote, mine, to_pool, e.paidIn.quote, false),
                (m.share_token, Address::own(EX), mine, e.shares, false)
            ],
            "{at}"
        );
        b.sound();
        // A buy: the pool is elsewhere for the second entry.
        b.take(bob, market, 0, 0, 200_000_000, ANY_BUY, 0).ok();
    }
    Ok(())
}
