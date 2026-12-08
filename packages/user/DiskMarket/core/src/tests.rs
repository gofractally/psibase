//! The market's arithmetic, in exact numbers, and its invariants over a
//! long random sequence.

use crate::cost::{self, kind, Cost, Move};
use crate::exec::{Action, Chain, Event, Outcome, FEWER_SHARES, NOT_FEE_RECEIVER, ROLL_FIRST};
use crate::model::{random_step, Rng, World, NOT_ENOUGH_FUNDS};
use crate::*;

const ALICE: u64 = 1;
const BOB: u64 = 2;
const CAROL: u64 = 3;
const DAVE: u64 = 4;
const FEES: u64 = 9;
/// One MB of claim.
const MB: u64 = UNIT;

/// A market whose index is 10,000 a MB, so its cap is 40,000, with
/// periods of 100 blocks, and four accounts with a million tokens each.
fn world() -> World {
    let mut w = World::new(Rules { period_blocks: 100, ..Rules::default() }, 10_000, 1000);
    for account in [ALICE, BOB, CAROL, DAVE, FEES] {
        w.funds.insert(account, 1_000_000);
    }
    w.fee_receiver = Some(FEES);
    w
}

fn amount(outcome: Result<Outcome>) -> u64 {
    match outcome {
        Ok(Outcome::Amount(n)) => n,
        other => panic!("{other:?}"),
    }
}

fn moved(w: &World) -> Vec<(u8, u64, u64)> {
    w.events.iter().filter_map(|e| if let Event::Moved { kind, units, tokens, .. } = e { Some((*kind, *units, *tokens)) } else { None }).collect()
}

/// To the first block after the period, with the index at `index`.
fn next_period(w: &mut World, index: u64) {
    w.block = w.period.end_block + 1;
    w.time = w.block;
    w.index = index;
}

#[test]
fn a_pair_is_made_for_the_cap_and_unmade_for_the_cap() {
    let mut w = world();
    // 2.5 MB of pairs at a cap of 40,000 a MB: 100,000 tokens.
    assert_eq!(amount(w.act(ALICE, Action::Make { units: 2_500_000 })), 100_000);
    assert_eq!(w.period, Period { number: 1, start_block: 1000, end_block: 1099, k: 40_000, index_start: 10_000 });
    assert_eq!(w.holdings[&ALICE], Holding { long: 2_500_000, short: 2_500_000, shares: 0, period: 1 });
    assert_eq!((w.book, w.funds_of(ALICE), w.market.pairs), (100_000, 900_000, 2_500_000));
    w.check();
    // A part of a token is rounded up when made, and the same comes back.
    assert_eq!(amount(w.act(BOB, Action::Make { units: 1 })), 1);
    assert_eq!(amount(w.act(BOB, Action::Make { units: 24 })), 0);
    assert_eq!(amount(w.act(BOB, Action::Make { units: 1 })), 1);
    assert_eq!(w.book, 100_002);
    assert_eq!(amount(w.act(BOB, Action::Unmake { units: 26 })), 2);
    w.check();
    // Unmaking takes both halves.
    assert_eq!(w.act(ALICE, Action::Unmake { units: 2_500_001 }), Err(NOT_HELD_PAIR));
    assert_eq!(amount(w.act(ALICE, Action::Unmake { units: 2_500_000 })), 100_000);
    assert_eq!((w.book, w.funds_of(ALICE), w.market.pairs), (0, 1_000_000, 0));
    assert!(w.holdings.is_empty());
    assert_eq!(w.act(CAROL, Action::Make { units: 26 * MB }), Err(NOT_ENOUGH_FUNDS));
    assert_eq!(w.act(CAROL, Action::Make { units: 0 }), Err(NOTHING));
    w.check();
}

/// Alice funds the pool with a million tokens at an index of 10,000.
fn funded() -> World {
    let mut w = world();
    assert_eq!(amount(w.act(ALICE, Action::Fund { amount: 1_000_000, min_shares: 0 })), 1_000_000);
    w
}

#[test]
fn funding_makes_pairs_and_offers_the_long_at_the_index() {
    let w = funded();
    // 1,000,000 = 20 MB of pairs at 40,000 (800,000) + 200,000 tokens:
    // 200,000 tokens against 20 MB is the index, 10,000 a MB.
    assert_eq!(w.market, Market { pairs: 20 * MB, pool_tokens: 200_000, pool_long: 20 * MB, pool_short: 20 * MB, shares: 1_000_000, subsidy_shares: 0, owed: 0, fees: 0 });
    assert_eq!(w.market.price(), Some(10_000));
    assert_eq!(w.market.value(40_000, 10_000), 1_000_000);
    assert_eq!(w.book, 1_000_000);
    w.check();
}

#[test]
fn buying_and_selling_against_the_pool_is_constant_product_with_three_percent_kept() {
    let mut w = funded();
    // Bob buys 1 MB of LONG: ceil(200,000 x 1 / 19) = 10,527 to the
    // pool's product, and 3% of that, 316, on top.
    assert_eq!(amount(w.act(BOB, Action::BuyLong { units: MB, max_cost: 10_843 })), 10_843);
    assert_eq!((w.market.pool_tokens, w.market.pool_long, w.market.fees), (210_843, 19 * MB, 316));
    assert_eq!(w.market.price(), Some(11_097));
    // The product did not fall: 200,000 x 20 <= 210,527 x 19, before the fee.
    assert!(200_000u128 * 20 <= 210_527u128 * 19);
    assert_eq!(w.act(BOB, Action::BuyLong { units: MB, max_cost: 10_000 }), Err(COSTS_MORE));
    // Carol sells LONG she does not have: refused. She buys the other
    // side: 1 MB of pairs is made for 40,000, its LONG sold to the pool
    // for floor(210,843 x 1 / 20) = 10,542 less 3% (317): she pays
    // 40,000 - 10,225 = 29,775 and holds 1 MB of SHORT.
    assert_eq!(w.act(CAROL, Action::SellLong { units: MB, min_proceeds: 0 }), Err(NOT_HELD_LONG));
    assert_eq!(amount(w.act(CAROL, Action::BuyShort { units: MB, max_cost: 29_775 })), 29_775);
    assert_eq!(w.holdings[&CAROL], Holding { long: 0, short: MB, shares: 0, period: 1 });
    assert_eq!((w.market.pool_tokens, w.market.pool_long, w.market.pairs, w.market.fees), (200_618, 20 * MB, 21 * MB, 633));
    w.check();
    // Bob sells his MB: floor(200,618 x 1 / 21) = 9,553 less 3% (287).
    assert_eq!(w.act(BOB, Action::SellLong { units: MB, min_proceeds: 9_267 }), Err(PAYS_LESS));
    assert_eq!(amount(w.act(BOB, Action::SellLong { units: MB, min_proceeds: 9_266 })), 9_266);
    assert_eq!((w.market.pool_tokens, w.market.pool_long, w.market.fees), (191_352, 21 * MB, 920));
    // Carol sells her SHORT: 1 MB of LONG is bought from the pool for
    // ceil(191,352 x 1 / 20) = 9,568 plus 3% (288) and unmade with it:
    // she is paid 40,000 - 9,856 = 30,144.
    assert_eq!(amount(w.act(CAROL, Action::SellShort { units: MB, min_proceeds: 30_144 })), 30_144);
    assert_eq!(w.market, Market { pairs: 20 * MB, pool_tokens: 201_208, pool_long: 20 * MB, pool_short: 20 * MB, shares: 1_000_000, subsidy_shares: 0, owed: 0, fees: 1_208 });
    // Nobody holds anything; the pool kept its four fees: 316 + 317 +
    // 287 + 288 = 1,208 exactly, and the traders are out as much.
    assert_eq!(w.funds_of(BOB) + w.funds_of(CAROL), 2_000_000 - 1_208);
    assert_eq!(w.book, 1_001_208);
    assert_eq!(moved(&w)[1..], [(kind::BUY_LONG, MB, 10_843), (kind::BUY_SHORT, MB, 29_775), (kind::SELL_LONG, MB, 9_266), (kind::SELL_SHORT, MB, 30_144)]);
    // The pool cannot sell all its LONG, and nothing is traded for nothing.
    assert_eq!(w.act(BOB, Action::BuyLong { units: 20 * MB, max_cost: u64::MAX }), Err(POOL_TOO_SMALL));
    assert_eq!(w.act(BOB, Action::BuyLong { units: 0, max_cost: u64::MAX }), Err(NOTHING));
    w.check();
}

#[test]
fn no_pool_no_trade() {
    let mut w = world();
    assert_eq!(w.act(BOB, Action::BuyLong { units: MB, max_cost: u64::MAX }), Err(NO_POOL));
    assert_eq!(w.act(BOB, Action::BuyShort { units: MB, max_cost: u64::MAX }), Err(NO_POOL));
}

#[test]
fn anyone_starts_the_market_and_starting_twice_changes_nothing() {
    let mut w = world();
    assert_eq!(w.period.number, 0);
    w.act(DAVE, Action::Start).unwrap();
    let period = w.period;
    assert_eq!(period, Period { number: 1, start_block: 1000, end_block: 1099, k: 40_000, index_start: 10_000 });
    w.block += 5;
    w.index = 77;
    w.act(BOB, Action::Start).unwrap();
    assert_eq!(w.period, period);
    assert!(w.events.is_empty());
}

#[test]
fn the_pools_position_is_the_opposite_of_what_traders_hold() {
    let mut w = funded();
    let position = |w: &World| {
        let traders: i128 = w.holdings.values().map(|h| h.long as i128 - h.short as i128).sum();
        let pool = w.market.pool_long as i128 - w.market.pool_short as i128;
        (traders, pool)
    };
    assert_eq!(position(&w), (0, 0));
    w.act(BOB, Action::BuyLong { units: 3 * MB, max_cost: u64::MAX }).unwrap();
    assert_eq!(position(&w), (3_000_000, -3_000_000));
    w.act(CAROL, Action::BuyShort { units: 5 * MB, max_cost: u64::MAX }).unwrap();
    assert_eq!(position(&w), (-2_000_000, 2_000_000));
    w.act(DAVE, Action::Make { units: 7 * MB }).unwrap();
    assert_eq!(position(&w), (-2_000_000, 2_000_000));
    w.act(DAVE, Action::SellLong { units: 4 * MB, min_proceeds: 0 }).unwrap();
    assert_eq!(position(&w), (-6_000_000, 6_000_000));
    w.act(CAROL, Action::SellShort { units: 5 * MB, min_proceeds: 0 }).unwrap();
    w.act(BOB, Action::SellLong { units: 3 * MB, min_proceeds: 0 }).unwrap();
    assert_eq!(position(&w), (-4_000_000, 4_000_000));
    w.check();
}

#[test]
fn the_terms_of_a_settlement() {
    let terms = |index, k, k_next| Terms::of(&Settlement { period: 1, block: 0, time: 0, index, k, k_next });
    // The index fell from 10,000 to 8,000: all is kept; SHORT is paid
    // the fall of the cap, 40,000 - 32,000.
    let t = terms(8_000, 40_000, 32_000);
    assert_eq!((t.long_worth, t.short_worth, t.kept_num, t.kept_den), (8_000, 32_000, 1, 1));
    assert_eq!((t.long_paid(MB), t.short_paid(MB), t.kept(MB)), (0, 8_000, MB));
    // It rose to 16,000: a pair of the next period is held against
    // 64,000, so (40,000 - 16,000) / (64,000 - 16,000) = half is kept.
    // LONG, worth 16,000, keeps half a MB (8,000) and is paid 8,000.
    let t = terms(16_000, 40_000, 64_000);
    assert_eq!((t.long_worth, t.short_worth, t.kept_num, t.kept_den), (16_000, 24_000, 24_000, 48_000));
    assert_eq!((t.long_paid(MB), t.short_paid(MB), t.kept(MB), t.kept_ppm()), (8_000, 0, 500_000, 500_000));
    // Unchanged: nothing moves.
    let t = terms(10_000, 40_000, 40_000);
    assert_eq!((t.long_paid(MB), t.short_paid(MB), t.kept(MB)), (0, 0, MB));
    // At the cap and over it: LONG is paid the cap and no more, SHORT
    // nothing, and nothing is held on.
    for index in [40_000, 55_000] {
        let t = terms(index, 40_000, 4 * index);
        assert_eq!((t.long_worth, t.short_worth), (40_000, 0));
        assert_eq!((t.long_paid(MB), t.short_paid(MB), t.kept(MB)), (40_000, 0, 0));
    }
    // Whatever the index, a LONG and a SHORT together were worth the
    // cap, and what they are paid and keep is worth the cap again.
    for index in [0u64, 1, 3, 9_999, 10_000, 10_001, 17_777, 39_999, 40_000, 40_001, 1 << 40] {
        let rules = Rules::default();
        let t = terms(index, 40_000, rules.cap(index));
        assert_eq!(t.long_worth + t.short_worth, 40_000);
        let n = 1_000 * MB;
        let kept = t.kept(n);
        let after = t.long_paid(n) as u128 + t.short_paid(n) as u128 + kept as u128 * (t.long_mark + t.short_mark) as u128 / UNIT as u128;
        assert!(after <= 40_000_000 && after + 2 >= 40_000_000, "{index}: {after}");
    }
}

#[test]
fn settlement_over_periods_with_the_index_rising_falling_and_over_the_cap() {
    let mut w = world();
    // Alice makes 10 MB of pairs and sells... nothing: she gives the
    // LONG's risk to nobody. Bob and Carol split a pair by hand: Bob
    // makes 10 MB and they are kept apart here as his LONG and his SHORT.
    w.act(ALICE, Action::Make { units: 10 * MB }).unwrap();
    assert_eq!((w.book, w.funds_of(ALICE)), (400_000, 600_000));

    // Period 1 ends with the index at 12,000 (it began at 10,000).
    next_period(&mut w, 12_000);
    w.act(DAVE, Action::Settle).unwrap();
    assert_eq!(w.settlements[&1], Settlement { period: 1, block: 1100, time: 1100, index: 12_000, k: 40_000, k_next: 48_000 });
    assert_eq!(w.period, Period { number: 2, start_block: 1100, end_block: 1199, k: 48_000, index_start: 12_000 });
    // Kept: (40,000 - 12,000) / (48,000 - 12,000) = 7/9 of 10 MB.
    assert_eq!(w.market.pairs, 7_777_777);
    // Held: ceil(7,777,777 x 48,000 / 1,000,000) = 373,334; the rest of
    // the 400,000 is owed to the holders.
    assert_eq!((w.market.owed, w.book), (26_666, 400_000));
    w.check();
    // Settling twice is refused.
    assert_eq!(w.act(DAVE, Action::Settle), Err(NOT_OVER));
    // Alice has done nothing; her holding is still of period 1 until
    // somebody sends `roll` for her. LONG: worth 120,000, keeps 7.777777
    // MB (93,333.3) and is paid 26,666. SHORT: worth 280,000, all kept.
    assert_eq!(w.holdings[&ALICE].period, 1);
    w.act(DAVE, Action::Roll { account: ALICE }).unwrap();
    assert_eq!(w.holdings[&ALICE], Holding { long: 7_777_777, short: 7_777_777, shares: 0, period: 2 });
    assert_eq!((w.funds_of(ALICE), w.market.owed), (626_666, 0));
    w.check();

    // Period 2 ends with the index down at 9,000: all is kept, and the
    // cap falls from 48,000 to 36,000, paid to SHORT.
    next_period(&mut w, 9_000);
    w.act(ALICE, Action::Make { units: 1 }).unwrap();
    w.act(ALICE, Action::Unmake { units: 1 }).unwrap();
    assert_eq!(w.period.k, 36_000);
    // SHORT's 7,777,777 units x 12,000 / 1,000,000 = 93,333.3.
    assert_eq!((w.holdings[&ALICE].long, w.holdings[&ALICE].short, w.funds_of(ALICE)), (7_777_777, 7_777_777, 626_666 + 93_333));
    w.check();

    // Period 3 ends with the index at 50,000, over the cap of 36,000:
    // LONG is paid the cap, 7,777,777 x 36,000 / 1,000,000 = 279,999.9,
    // SHORT nothing, and nothing is held on.
    next_period(&mut w, 50_000);
    w.act(DAVE, Action::Roll { account: ALICE }).unwrap();
    assert_eq!(w.period.k, 200_000);
    assert!(w.holdings.is_empty());
    assert_eq!(w.funds_of(ALICE), 626_666 + 93_333 + 279_999);
    // Her 400,000 came back but for two tokens of rounding, which stay
    // in what the market holds and are nobody's.
    assert_eq!((w.funds_of(ALICE), w.book, w.market.owed, w.market.pairs), (999_998, 2, 2, 0));
    w.check();
    let settled: Vec<(u8, u64, u64)> = moved(&w).into_iter().filter(|m| m.0 >= kind::SETTLED_LONG).collect();
    assert_eq!(
        settled,
        [
            (kind::SETTLED_LONG, 10 * MB, 26_666),
            (kind::SETTLED_SHORT, 10 * MB, 0),
            (kind::SETTLED_LONG, 7_777_777, 0),
            (kind::SETTLED_SHORT, 7_777_777, 93_333),
            (kind::SETTLED_LONG, 7_777_777, 279_999),
            (kind::SETTLED_SHORT, 7_777_777, 0),
        ]
    );
}

#[test]
fn a_holder_who_does_nothing_follows_the_index() {
    // Bob holds 100 MB of LONG and Carol the 100 MB of SHORT of the same
    // pairs, and neither does anything for six periods. What each has
    // (what was paid, and what is still held at the index) moves by the
    // change in the index on what it held, the two always sum to what
    // the pairs were made for, and nothing is held back.
    let mut w = world();
    w.funds.insert(BOB, 10_000_000);
    w.act(BOB, Action::Make { units: 100 * MB }).unwrap();
    // (Bob hands Carol the SHORT: the model moves it.)
    let h = w.holdings.remove(&BOB).unwrap();
    w.holdings.insert(BOB, Holding { short: 0, ..h });
    w.holdings.insert(CAROL, Holding { long: 0, ..h });
    w.funds.insert(BOB, 0);
    w.funds.insert(CAROL, 0);

    let mut index = 10_000u64;
    let mut cap = 40_000u64;
    let (mut long_before, mut short_before) = (1_000_000i128, 3_000_000i128);
    println!("period  index     cap  LONG held  LONG paid  LONG has  SHORT held  SHORT paid  SHORT has    sum");
    for next in [11_000u64, 9_000, 9_000, 13_500, 6_000, 30_000] {
        let (bob_units, carol_units) = (w.holding(BOB).long, w.holding(CAROL).short);
        next_period(&mut w, next);
        w.act(DAVE, Action::Roll { account: BOB }).unwrap();
        w.act(DAVE, Action::Roll { account: CAROL }).unwrap();
        w.check();
        let (bob, carol) = (w.holding(BOB), w.holding(CAROL));
        let next_cap = w.period.k;
        let long_has = w.funds_of(BOB) as i128 + worth(bob.long, next) as i128;
        let short_has = w.funds_of(CAROL) as i128 + worth(carol.short, next_cap - next) as i128;
        println!(
            "{:>6} {:>6} {:>7} {:>10} {:>10} {:>9} {:>11} {:>11} {:>10} {:>6}",
            w.period.number - 1,
            next,
            next_cap,
            bob.long,
            w.funds_of(BOB),
            long_has,
            carol.short,
            w.funds_of(CAROL),
            short_has,
            long_has + short_has
        );
        // LONG moved by the change in the index on what Bob held; SHORT
        // by the opposite on what Carol held (a token of rounding each).
        // (Over the cap, LONG is worth the cap and no more.)
        let change = next.min(cap) as i128 - index as i128;
        let long_moved = bob_units as i128 * change / UNIT as i128;
        let short_moved = -(carol_units as i128) * change / UNIT as i128;
        assert!((long_has - long_before - long_moved).abs() <= 2, "LONG: {long_has} - {long_before} != {long_moved}");
        assert!((short_has - short_before - short_moved).abs() <= 2, "SHORT: {short_has} - {short_before} != {short_moved}");
        // The two always sum to the cap on what was made: 4,000,000.
        assert!((4_000_000 - (long_has + short_has)).abs() <= 6);
        // While the index is at or under where it stood when he bought,
        // Bob still has all 100 MB.
        if next <= index && bob_units == 100 * MB {
            assert_eq!(bob.long, 100 * MB);
        }
        (index, cap, long_before, short_before) = (next, next_cap, long_has, short_has);
    }
}

#[test]
fn a_holder_who_buys_back_keeps_the_count_through_a_rise() {
    // The index rises 10,000 -> 12,000. Bob's 9 MB of LONG keep 7 MB and
    // are paid 24,000: at the index, exactly the 2 MB he no longer has.
    let mut w = funded();
    w.act(BOB, Action::Make { units: 9 * MB }).unwrap();
    next_period(&mut w, 12_000);
    w.act(DAVE, Action::Roll { account: BOB }).unwrap();
    assert_eq!(w.holding(BOB).long, 7 * MB);
    assert_eq!(w.funds_of(BOB), 1_000_000 - 360_000 + 24_000);
    assert_eq!(worth(2 * MB, 12_000), 24_000);
    // The pool's price restarted at the index.
    assert_eq!(w.market.price(), Some(12_000));
    w.check();
}

#[test]
fn the_pool_is_settled_with_everybody_and_its_price_restarts_at_the_index() {
    let mut w = funded();
    w.act(BOB, Action::BuyLong { units: 5 * MB, max_cost: u64::MAX }).unwrap();
    let value_before = w.market.value(40_000, 10_000);
    // The pool: 15 MB LONG, 20 MB SHORT. The index ends at 14,000.
    next_period(&mut w, 14_000);
    w.act(DAVE, Action::Settle).unwrap();
    let m = w.market;
    // Its price is the index (to the rounding of a unit).
    let price = m.price().unwrap();
    assert!((13_999..=14_001).contains(&price), "{price}");
    // It is still short by what Bob holds: 13/21 of his 5 MB.
    w.act(DAVE, Action::Roll { account: BOB }).unwrap();
    assert_eq!(w.holding(BOB).long, 5 * MB * 26 / 42);
    assert_eq!(w.market.pool_short - w.market.pool_long, 5 * MB * 26 / 42);
    // Bob paid 68,668 for 5 MB (66,667 to the pool's product and 3%,
    // 2,001), which the index made worth 70,000. The pool, a million
    // before he came, is worth what he paid less what it owes him:
    // 1,000,000 + 68,668 - 70,000, to a token of rounding. (While its
    // price stood at 17,911, above the index, it valued itself lower.)
    let value_after = w.market.value(56_000, 14_000);
    assert_eq!((value_before, value_after), (979_112, 998_667));
    assert_eq!(w.funds_of(BOB) as i128 + worth(w.holding(BOB).long, 14_000) as i128 - 1_000_000, 70_000 - 68_668 - 1);
    w.check();
}

#[test]
fn a_late_settlement_keeps_the_dates() {
    let mut w = funded();
    // Period 1 is blocks 1000..=1099. Nobody acts until block 1350.
    w.block = 1350;
    w.index = 10_000;
    w.act(DAVE, Action::Settle).unwrap();
    assert_eq!((w.period.number, w.period.start_block, w.period.end_block), (2, 1300, 1399));
    assert_eq!(w.settlements[&1].block, 1350);
    w.check();
}

#[test]
fn funders_share_the_pool_with_its_fees_and_take_out_in_kind() {
    let mut w = funded();
    // Trades leave fees in the pool and the pool short 4 MB.
    w.act(BOB, Action::BuyLong { units: 6 * MB, max_cost: u64::MAX }).unwrap();
    w.act(BOB, Action::SellLong { units: 2 * MB, min_proceeds: 0 }).unwrap();
    let m = w.market;
    assert_eq!((m.pool_tokens, m.pool_long, m.pool_short, m.fees), (253_334, 16 * MB, 20 * MB, 3_654));
    // Its value at its own price (15,833 a MB): 2 x 253,334 + 20 MB of
    // SHORT at 40,000 less ceil(20 x 253,334 / 16).
    assert_eq!(m.value(40_000, 0), 506_668 + 800_000 - 316_668);
    assert_eq!(m.value(40_000, 0), 990_000);

    // Carol funds 100,000: shares by value, floor(100,000 x 1,000,000 /
    // 990,000). The pool makes floor(100,000 x 16 / (40,000 x 16 +
    // 253,334)) MB of pairs from it and the price does not move.
    assert_eq!(w.act(CAROL, Action::Fund { amount: 100_000, min_shares: 101_011 }), Err(FEWER_SHARES));
    assert_eq!(amount(w.act(CAROL, Action::Fund { amount: 100_000, min_shares: 101_010 })), 101_010);
    let m2 = w.market;
    assert_eq!(m2.pairs - m.pairs, 1_791_043);
    assert_eq!((m2.pool_long, m2.pool_short, m2.pool_tokens), (17_791_043, 21_791_043, 253_334 + 100_000 - 71_642));
    assert_eq!((m.price(), m2.price()), (Some(15_833), Some(15_833)));
    assert_eq!(w.holdings[&CAROL].shares, 101_010);
    w.check();

    // More fees arrive; each share is worth more.
    let before = w.market.share_value(101_010, 40_000, 0);
    w.act(DAVE, Action::BuyLong { units: MB, max_cost: u64::MAX }).unwrap();
    w.act(DAVE, Action::SellLong { units: MB, min_proceeds: 0 }).unwrap();
    assert!(w.market.share_value(101_010, 40_000, 0) > before);

    // Carol takes all of hers out: her part of the tokens, of the LONG
    // and of the SHORT. The pool holds more SHORT than LONG, so the
    // pairs her LONG makes are unmade for tokens and the rest of her
    // SHORT is hers in kind.
    let m3 = w.market;
    let part = |of: u64| (of as u128 * 101_010 / m3.shares as u128) as u64;
    let (t, l, s) = (part(m3.pool_tokens), part(m3.pool_long), part(m3.pool_short));
    assert!(s > l);
    let funds = w.funds_of(CAROL);
    let got = match w.act(CAROL, Action::Withdraw { shares: 101_010 }) {
        Ok(Outcome::Withdrawn(got)) => got,
        other => panic!("{other:?}"),
    };
    assert_eq!(got, Withdrawn { tokens: t + collateral(m3.pairs, 40_000).unwrap() - collateral(m3.pairs - l, 40_000).unwrap(), long: 0, short: s - l });
    assert_eq!(got, Withdrawn { tokens: 91_221, long: 0, short: 366_972 });
    assert_eq!(w.funds_of(CAROL), funds + 91_221);
    assert_eq!(w.holdings[&CAROL], Holding { long: 0, short: 366_972, shares: 0, period: 1 });
    // What she took is worth what her share was, at the pool's price:
    // 91,221 + 0.366972 MB of SHORT at 40,000 - 15,888.
    let price = w.market.price().unwrap();
    assert_eq!(price, 15_888);
    assert_eq!(91_221 + worth(366_972, 40_000 - price), 100_069);
    assert_eq!(m3.share_value(101_010, 40_000, 0), 100_069);
    let last: Vec<(u8, u64, u64)> = moved(&w).into_iter().rev().take(2).collect();
    assert_eq!(last, [(kind::SHORT_IN_KIND, 366_972, 8_848), (kind::WITHDRAW, 101_010, 91_221)]);
    w.check();
    // She cannot take what she does not have.
    assert_eq!(w.act(CAROL, Action::Withdraw { shares: 1 }), Err(NOT_HELD_SHARES));

    // Bob sells out, and Alice, the last funder, takes everything: her
    // million and every fee, less what Carol took above her 100,000.
    w.act(BOB, Action::SellLong { units: 4 * MB, min_proceeds: 0 }).unwrap();
    w.act(CAROL, Action::SellShort { units: 366_972, min_proceeds: 0 }).unwrap();
    w.act(ALICE, Action::Withdraw { shares: 1_000_000 }).unwrap();
    assert_eq!(w.market, Market { fees: w.market.fees, ..Market::default() });
    assert!(w.holdings.is_empty());
    assert_eq!(w.book, 0);
    let all: u64 = [ALICE, BOB, CAROL, DAVE].iter().map(|a| w.funds_of(*a)).sum();
    assert_eq!(all, 4_000_000);
    assert!(w.funds_of(ALICE) > 1_000_000, "{}", w.funds_of(ALICE));
    w.check();
}

#[test]
fn only_the_fee_receiver_subsidizes_and_the_share_is_not_an_accounts() {
    let mut w = funded();
    assert_eq!(w.act(BOB, Action::Subsidize { amount: 50_000 }), Err(NOT_FEE_RECEIVER));
    assert_eq!(amount(w.act(FEES, Action::Subsidize { amount: 50_000 })), 50_000);
    assert_eq!((w.market.shares, w.market.subsidy_shares), (1_050_000, 50_000));
    assert_eq!(w.funds_of(FEES), 950_000);
    // The fee receiver holds nothing it could withdraw.
    assert!(!w.holdings.contains_key(&FEES));
    assert_eq!(w.act(FEES, Action::Withdraw { shares: 1 }), Err(NOT_HELD_SHARES));
    assert_eq!(moved(&w).last(), Some(&(kind::SUBSIDY, 50_000, 50_000)));
    w.check();
}

#[test]
fn an_account_far_behind_is_rolled_a_bounded_number_of_settlements_at_a_time() {
    let mut w = funded();
    w.act(BOB, Action::Make { units: MB }).unwrap();
    for _ in 0..40 {
        let end = w.period.end_block;
        w.block = end + 1;
        w.act(DAVE, Action::Settle).unwrap();
    }
    assert_eq!(w.period.number, 41);
    assert_eq!(w.act(BOB, Action::Make { units: 1 }), Err(ROLL_FIRST));
    w.act(DAVE, Action::Roll { account: BOB }).unwrap();
    assert_eq!(w.holding(BOB).period, 33);
    w.act(BOB, Action::Make { units: 1 }).unwrap();
    assert_eq!(w.holding(BOB), Holding { long: MB + 1, short: MB + 1, shares: 0, period: 41 });
    w.check();
}

#[test]
fn nobody_is_unpaid_over_a_long_random_sequence() {
    let accounts = [ALICE, BOB, CAROL, DAVE, FEES];
    let mut total_done = 0;
    for seed in [0x9E37_79B9_7F4A_7C15u64, 0xD1B5_4A32_D192_ED03, 42] {
        let mut w = world();
        let mut rng = Rng(seed);
        for account in accounts {
            w.funds.insert(account, 5_000_000);
        }
        let all_tokens: u64 = 25_000_000;
        let (mut done, mut refused) = (0u32, 0u32);
        let mut kinds = std::collections::BTreeMap::new();
        for _ in 0..6_000 {
            let step = random_step(&w, &mut rng, &accounts);
            w.block += step.blocks;
            w.time = w.block;
            w.index = step.index;
            let (who, action) = (step.who, step.action);
            match w.act(who, action) {
                Ok(_) => {
                    done += 1;
                    *kinds.entry(action.name()).or_insert(0u32) += 1;
                }
                Err(_) => refused += 1,
            }
            // After every step: tokens held = collateral of the pairs +
            // the pool's tokens + settlement payments not collected; the
            // pool holds the other side; no token was made or lost.
            w.check();
            assert_eq!(w.book + accounts.iter().map(|a| w.funds_of(*a)).sum::<u64>(), all_tokens);
        }
        // Every kind of action happened, and the market went through
        // many periods.
        assert_eq!(kinds.len(), 12, "{kinds:?}");
        assert!(w.period.number > 100, "{}", w.period.number);
        // Everybody leaves: every claim is sold or unmade, every share
        // withdrawn. What is left in the market is the subsidy's share
        // and the rounding of settlements.
        w.index = 10_000;
        for _ in 0..4 {
            for account in accounts {
                let _ = w.act(account, Action::Roll { account });
                let h = w.holding(account);
                let _ = w.act(account, Action::Unmake { units: h.long.min(h.short) });
                let h = w.holding(account);
                let _ = w.act(account, Action::SellLong { units: h.long, min_proceeds: 0 });
                let _ = w.act(account, Action::SellShort { units: h.short, min_proceeds: 0 });
                let h = w.holding(account);
                let _ = w.act(account, Action::Withdraw { shares: h.shares });
                w.check();
            }
        }
        let (dust_long, dust_short) = w.dust();
        println!(
            "seed {seed:#x}: {done} actions done, {refused} refused, {} periods; left in the market {} tokens (the subsidy's share {} of {} shares, owed and never collected {}), pairs no holding has: {dust_long} LONG, {dust_short} SHORT units",
            w.period.number, w.book, w.market.subsidy_shares, w.market.shares, w.market.owed
        );
        total_done += done;
    }
    assert!(total_done > 6_000);
}

#[test]
fn what_holdings_cost_is_folded_from_the_accounts_events() {
    let mut w = funded();
    w.act(BOB, Action::BuyLong { units: 2 * MB, max_cost: u64::MAX }).unwrap();
    w.act(BOB, Action::BuyLong { units: MB, max_cost: u64::MAX }).unwrap();
    w.act(BOB, Action::SellLong { units: MB, min_proceeds: 0 }).unwrap();
    w.act(BOB, Action::BuyShort { units: 4 * MB, max_cost: u64::MAX }).unwrap();
    w.act(BOB, Action::Fund { amount: 50_000, min_shares: 0 }).unwrap();
    let moves: Vec<Move> = w
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Moved { account: BOB, kind, units, tokens, price, long, short, shares, .. } => {
                Some(Move { kind: *kind, units: *units, tokens: *tokens, price: *price, long: *long, short: *short, shares: *shares })
            }
            _ => None,
        })
        .collect();
    let paid: Vec<u64> = moves.iter().map(|m| m.tokens).collect();
    let c = Cost::of(&moves);
    // 3 MB of LONG bought for paid[0] + paid[1]; a third sold: two
    // thirds of the cost are left.
    assert_eq!(c.long, ((paid[0] + paid[1]) as u128 * 2 / 3) as u64);
    assert_eq!(c.short, paid[3]);
    assert_eq!(c.shares, 50_000);
    assert_eq!(cost::average(c.long, 2 * MB), c.long / 2);
    // A settlement that keeps half leaves half the cost.
    let mut c2 = c;
    c2.apply(&Move { kind: kind::SETTLED_LONG, units: 2 * MB, tokens: 5, price: 0, long: MB, short: 0, shares: 0 });
    assert_eq!(c2.long, c.long / 2);
    // A pair's cost is split at the pool's price.
    let mut c3 = Cost::default();
    c3.apply(&Move { kind: kind::MAKE, units: MB, tokens: 40_000, price: 10_000, long: MB, short: MB, shares: 0 });
    assert_eq!((c3.long, c3.short), (10_000, 30_000));
    c3.apply(&Move { kind: kind::UNMAKE, units: MB / 2, tokens: 20_000, price: 10_000, long: MB / 2, short: MB / 2, shares: 0 });
    assert_eq!((c3.long, c3.short), (5_000, 15_000));
}

#[test]
fn the_parameters_are_checked() {
    assert!(Rules::default().check().is_ok());
    assert!(Rules { period_blocks: 0, ..Rules::default() }.check().is_err());
    assert!(Rules { k_factor_ppm: 999_999, ..Rules::default() }.check().is_err());
    assert!(Rules { k_min: 0, ..Rules::default() }.check().is_err());
    assert!(Rules { fee_ppm: 1_000_000, ..Rules::default() }.check().is_err());
    assert_eq!(Rules::default().cap(10_000), 40_000);
    assert_eq!(Rules::default().cap(0), 4);
}
