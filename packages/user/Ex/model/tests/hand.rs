//! Figures worked out by hand (and again by an independent script outside
//! the crate) against what the MODEL answers now. Every number here is
//! typed, none is read from an `expect`: a fault planted in the model's
//! arithmetic turns these red whatever the vector files say.

mod common;
use common::{expect, file, num, refused, result, row, run, state, t, transfers};
use ex_model::check::{check_invariants, check_state, check_step};
use ex_model::fault::{Fault, Faults};
use ex_model::model::{Action, Answer, OrderInput};
use ex_model::{Address, Event, Model, Outcome, Pair, Ratio};
use serde_json::Value;

fn pool(v: &Value) -> [u128; 5] {
    let p = &v["final"]["queries"][0]["answer"]["public"]["market"]["pool"];
    ["base", "quote", "feeBase", "feeQuote", "shares"].map(|k| num(&p[k]))
}

/// actions.md section 4 (TS 3, A1): 1,000,000,000 / 100,000,000,000 at
/// 1,000 ppm, a buy up to 100.125.
#[test]
fn the_pinned_pool_leg() {
    let v = run("pool-leg-pinned");
    let r = result(&v, 1);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [624_414, 62_480_414, 62_543, 0]
    );
    assert_eq!(
        transfers(&v, 1),
        vec![
            t("ex.bob.16.0", "ex.ex.18.1", 2, "62542957"),
            t("ex.ex.18.1", "ex.bob.16.0", 1, "624414")
        ]
    );
    // `atLeast` above what the limit lets through: the whole take is refused.
    assert_eq!(refused(&v, 2), "filled too little");
    assert_eq!(
        pool(&v),
        [999_375_586, 100_062_480_414, 0, 62_543, 1_000_000_000]
    );
    assert_eq!(row(&v, "ex.ex.18.1", 2), "100062542957");
}

/// Design 1.10 recomputed WITH the fee pot: pool 1,000,000,000 /
/// 2,000,000,000, 1,000 ppm, 100,000,000 base entered alone.
/// d = 48,784,455 sold, fee 48,785 to the pot BEFORE the shares are
/// counted, 93,030,425 quote bought, 48,784,430 shares.
#[test]
fn the_single_token_entry_worked_example() {
    let v = run("enter-worked-example");
    let r = result(&v, 1);
    assert_eq!(num(&r["shares"]), 48_784_430);
    assert_eq!(
        [
            num(&r["sold"]["base"]),
            num(&r["bought"]["quote"]),
            num(&r["fee"])
        ],
        [48_784_431, 93_030_425, 48_834]
    );
    assert_eq!(
        [num(&r["paidIn"]["base"]), num(&r["paidIn"]["quote"])],
        [51_166_734, 93_030_424]
    );
    assert_eq!(
        [num(&r["returned"]["base"]), num(&r["returned"]["quote"])],
        [1, 1]
    );
    // 100,000,000 = 48,784,455 sold + 48,785 fee + 51,166,758 paid in + 2 returned.
    assert_eq!(48_784_455u64 + 48_785 + 51_166_758 + 2, 100_000_000);
    assert_eq!(
        pool(&v),
        [1_099_948_782, 1_999_999_999, 51_217, 0, 1_048_784_430]
    );
    assert_eq!(row(&v, "ex.ex.18.1", 1), "1099999999");
    assert_eq!(row(&v, "ex.ex.18.1", 2), "1999999999");
    assert_eq!(row(&v, "ex.bob.16.0", 3), "48784430");
    // One debit of his spot row (the net), the quote atom back, the shares.
    assert_eq!(
        transfers(&v, 1),
        vec![
            t("ex.bob.16.0", "ex.ex.18.1", 1, "99999999"),
            t("ex.ex.18.1", "ex.bob.16.0", 2, "1"),
            t("ex.ex.0.0", "ex.bob.16.0", 3, "48784430")
        ]
    );
}

/// A buy across asks of 1,001 at 100.125, 2,003 at 100.25 and 3,001 at
/// 100.375: L + 3 = 6 transfers, each level paid ceil(d * m / 8).
#[test]
fn a_take_crossing_three_levels() {
    let v = run("take-level-three");
    let r = result(&v, 4);
    let levels = 100_226 + 200_801 + 301_226; // ceil(100225.125), ceil(200800.75), ceil(301225.375)
    assert_eq!(levels, 602_253);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [1_869_742 + 6_005, 187_324_449 + levels, 188_118, 3]
    );
    assert_eq!(
        transfers(&v, 4),
        vec![
            t("ex.ex.19.4315743009", "ex.carol.16.0", 1, "1001"),
            t("ex.ex.19.4315743010", "ex.carol.16.0", 1, "2003"),
            t("ex.ex.19.4315743011", "ex.carol.16.0", 1, "3001"),
            t("ex.carol.16.0", "ex.ex.22.1", 2, "602253"),
            t("ex.carol.16.0", "ex.ex.18.1", 2, "187512567"), // 187,324,449 + all fees 188,118
            t("ex.ex.18.1", "ex.carol.16.0", 1, "1869742"),
        ]
    );
    // Each order is alone in its generation and is paid ALL the taker
    // paid for it (point 6, 3): nothing is left to go to the pot (E5).
    for (step, paid) in [(5, "100226"), (6, "200801"), (7, "301226")] {
        assert_eq!(
            transfers(&v, step),
            vec![t("ex.ex.22.1", "ex.bob.16.0", 2, paid)]
        );
    }
    assert_eq!(
        pool(&v),
        [998_130_258, 100_187_324_449, 0, 188_118, 1_000_000_000]
    );
    assert_eq!(row(&v, "ex.ex.22.1", 2), "0");
}

/// A remainder rests BACK from a typed price between two grid prices:
/// a buy at 100.35 rests at 100.25 (802/8), a sell at 99.65 at 99.75 (798/8).
#[test]
fn a_remainder_rests_back() {
    let v = run("rest-back");
    let r = result(&v, 1);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
        [1_745_419, 174_847_082, 175_023]
    );
    assert_eq!(
        (r["restsAt"]["m"].as_u64(), r["restsAt"]["x"].as_i64()),
        (Some(802), Some(-3))
    );
    assert_eq!(
        [num(&r["rested"]), num(&r["returned"]), num(&r["order"])],
        [254_581, 0, 1]
    );
    // 254,581 base at 100.25 = 25,521,745.25: the bid holds the quote rounded up.
    assert_eq!(
        transfers(&v, 1)[2],
        t("ex.bob.16.0", "ex.ex.19.4298965794", 2, "25521746")
    );
    let r = result(&v, 2);
    assert_eq!(
        (r["restsAt"]["m"].as_u64(), r["restsAt"]["x"].as_i64()),
        (Some(798), Some(-3))
    );
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["rested"])
        ],
        [3_754_608, 375_522_202, 3_760, 245_392]
    );
    // The bid is taken WHOLE (point 6, (a)): the seller receives all the
    // quote it locked and hands over the base that buys it, 25,521,746 /
    // 100.25 = 254,581.007 rounded UP. Nothing stays in the level's row.
    assert_eq!(
        transfers(&v, 2)[0],
        t("ex.ex.19.4298965794", "ex.carol.16.0", 2, "25521746")
    );
    assert_eq!(
        transfers(&v, 2)[1],
        t("ex.carol.16.0", "ex.ex.22.1", 1, "254582")
    );
    assert_eq!(
        transfers(&v, 2)[4],
        t("ex.carol.16.0", "ex.ex.19.4315743006", 1, "245392")
    );
}

/// Rule 6 (TS A2, note 11): after its own take a remainder does not meet
/// the pool, at any price scale: it rests. Where a base atom is worth about
/// 100 quote atoms it is the sell whose last atom the hand-over's test alone
/// would still count as room; at 0.01 it is the buy, and the sell that the
/// pool would pay nothing for.
#[test]
fn a_remainder_rests_where_its_own_limit_ended_the_take() {
    let v = run("rest-pool-at-limit");
    let rests = |step: usize| {
        let r = result(&v, step);
        (
            [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
            (r["restsAt"]["m"].as_u64(), r["restsAt"]["x"].as_i64()),
            [num(&r["rested"]), num(&r["returned"]), num(&r["order"])],
        )
    };
    // 1,000,000,000 : 100,000,000,000 at 1,000 ppm, a sell of 6,000,001
    // down to 99.5. The pool takes 2,509,414: ceil(10^20 / 1,002,509,414) =
    // 99,749,686,740, so 250,313,260 are paid, and the pool is left at
    // 99.50000005. (One atom more: ceil(10^20 / 1,002,509,415) =
    // 99,749,686,641, which is 99.4999998.) The fee is on top, in base:
    // ceil(2,509,414 * 1,000 / 999,000) = 2,512. The other 6,000,001 -
    // 2,509,414 REST as an ask at 99.5 = 796 / 8.
    assert_eq!(
        rests(1),
        (
            [2_509_414, 250_313_260, 2_512],
            (Some(796), Some(-3)),
            [3_490_587, 0, 1]
        )
    );
    // The level's row: market 1, a sell (1), x + 64 = 61, m = 796:
    // 2^32 + 2^24 + 61 * 2^16 + 796.
    assert_eq!(
        transfers(&v, 1),
        vec![
            t("ex.bob.16.0", "ex.ex.18.1", 1, "2511926"),
            t("ex.ex.18.1", "ex.bob.16.0", 2, "250313260"),
            t("ex.bob.16.0", "ex.ex.19.4315743004", 1, "3490587"),
        ]
    );
    // The ask is under the pool's price and first in line: a buy of
    // 1,000,000 up to 100 is all from it, for 99,500,000 and a fee of
    // ceil(99,500,000 * 1,000 / 999,000) = 99,600; the pool is not touched.
    let r = result(&v, 2);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [1_000_000, 99_500_000, 99_600, 1]
    );
    assert_eq!(
        transfers(&v, 3),
        vec![t("ex.ex.22.1", "ex.bob.16.0", 2, "99500000")]
    );
    // A second sell at 99.5: the pool has no atom for it within 99.5 and no
    // bid is there. Nothing is sold and all of it rests, beside the first.
    assert_eq!(
        rests(4),
        ([0, 0, 0], (Some(796), Some(-3)), [1_000_000, 0, 2])
    );
    assert_eq!(
        transfers(&v, 4),
        vec![t("ex.dave.16.0", "ex.ex.19.4315743004", 1, "1000000")]
    );
    // POST ONLY is refused exactly where the plain order would trade
    // something: the same sell as post only rests too.
    assert_eq!(
        rests(5),
        ([0, 0, 0], (Some(796), Some(-3)), [1_000_000, 0, 3])
    );
    assert_eq!(
        transfers(&v, 5),
        vec![t("ex.dave.16.0", "ex.ex.19.4315743004", 1, "1000000")]
    );
    assert_eq!(
        pool(&v),
        [1_002_509_414, 99_749_686_740, 2_512, 99_600, 1_000_000_000]
    );
    // 3,490,587 - 1,000,000 + 1,000,000 + 1,000,000 base wait in the level's row.
    assert_eq!(row(&v, "ex.ex.19.4315743004", 1), "4490587");

    // 100,000,000,000 : 1,000,000,000 at 2,000 ppm, a buy of 600,000,001 up
    // to 660 / 65,536 = 0.01007080078125. The pool sells 352,135,126:
    // ceil(10^20 / 99,647,864,874) = 1,003,533,795, so 3,533,795 are paid
    // and the pool is left at 0.010070800777. (One atom more costs a quote
    // atom: 1,003,533,796 over 99,647,864,873 is 0.010070800787.) The fee
    // is on top, in quote: ceil(3,533,795 * 2,000 / 998,000) = 7,082.
    assert_eq!(
        rests(7),
        (
            [352_135_126, 3_533_795, 7_082],
            (Some(660), Some(-16)),
            [247_864_875, 0, 4]
        )
    );
    // The bid holds the quote for 247,864,875 at that price, rounded up:
    // 247,864,875 * 660 / 65,536 = 2,496,197.8. Its row: market 2, a buy
    // (0), x + 64 = 48, m = 660: 2 * 2^32 + 48 * 2^16 + 660.
    assert_eq!(
        transfers(&v, 7),
        vec![
            t("ex.carol.16.0", "ex.ex.18.2", 2, "3540877"),
            t("ex.ex.18.2", "ex.carol.16.0", 1, "352135126"),
            t("ex.carol.16.0", "ex.ex.19.8593080980", 2, "2496198"),
        ]
    );
    // A sell of 100,000,000 down to 655 / 65,536 is paid from the bid:
    // floor(100,000,000 * 660 / 65,536) = 1,007,080, and its fee on top is
    // ceil(100,000,000 * 2,000 / 998,000) = 200,401.
    let r = result(&v, 8);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [100_000_000, 1_007_080, 200_401, 1]
    );
    assert_eq!(
        transfers(&v, 9),
        vec![t("ex.ex.22.2", "ex.carol.16.0", 1, "100000000")]
    );
    // A second buy at that price buys nothing and rests whole, offering
    // 100,000,000 * 660 / 65,536 = 1,007,080.08 rounded up.
    assert_eq!(
        rests(10),
        ([0, 0, 0], (Some(660), Some(-16)), [100_000_000, 0, 5])
    );
    assert_eq!(
        transfers(&v, 10),
        vec![t("ex.bob.16.0", "ex.ex.19.8593080980", 2, "1007081")]
    );
    // And the same buy as post only.
    assert_eq!(
        rests(11),
        ([0, 0, 0], (Some(660), Some(-16)), [100_000_000, 0, 6])
    );
    assert_eq!(
        transfers(&v, 11),
        vec![t("ex.bob.16.0", "ex.ex.19.8593080980", 2, "1007081")]
    );
    // The pool's row is its reserves and the fees: the take's and no other.
    assert_eq!(row(&v, "ex.ex.18.2", 1), "99648065275");
    assert_eq!(row(&v, "ex.ex.18.2", 2), "1003540877");
    // 2,496,198 - 1,007,080 + 1,007,081 + 1,007,081 quote wait in the bid's row.
    assert_eq!(row(&v, "ex.ex.19.8593080980", 2), "3503280");

    // 65,536,000 : 660,002, a hair above 660 / 65,536. A sell down to that
    // price could hand in 99 base atoms within it and be paid nothing; the
    // 100 that are paid the first quote atom would leave 65,536,100 :
    // 660,001, under the price. Nothing is sold, and the order rests whole:
    // market 3, a sell, 3 * 2^32 + 2^24 + 48 * 2^16 + 660.
    assert_eq!(
        rests(13),
        ([0, 0, 0], (Some(660), Some(-16)), [1_000_000, 0, 7])
    );
    assert_eq!(
        transfers(&v, 13),
        vec![t("ex.dave.16.0", "ex.ex.19.12904825492", 1, "1000000")]
    );
    assert_eq!(row(&v, "ex.ex.18.3", 1), "65536000");
    assert_eq!(row(&v, "ex.ex.18.3", 2), "660002");
}

/// POST ONLY and the pool (TS A2): refused exactly where the same order
/// placed plain would trade something at once, and resting exactly where
/// that one would trade nothing. The two edges, by hand: where the
/// hand-over's room said "no" and the take buys an atom, and where it said
/// "yes" and the take trades nothing.
#[test]
fn post_only_is_refused_where_the_plain_order_would_trade() {
    let rests = |v: &Value, step: usize| {
        let r = result(v, step);
        (
            [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
            (r["restsAt"]["m"].as_u64(), r["restsAt"]["x"].as_i64()),
            [num(&r["rested"]), num(&r["returned"]), num(&r["order"])],
        )
    };
    let v = run("place-least-pool");
    // Market 2 holds 2 base : 1 quote and keeps 2. One atom costs
    // ceil(2 / 1) - 1 = 1 and leaves 1 : 2, exactly 2: a plain bid at 2
    // would buy it, so the post-only bid at 2 is refused.
    assert_eq!(refused(&v, 3), "would cross");
    // One grid position under 2, 1023 / 512: that atom would leave the pool
    // over the price. It rests, offering 100 * 1023 / 512 = 199.8 rounded
    // up. Its row: market 2, a buy, 2 * 2^32 + 55 * 2^16 + 1023.
    assert_eq!(
        rests(&v, 4),
        ([0, 0, 0], (Some(1023), Some(-9)), [100, 0, 2])
    );
    assert_eq!(
        transfers(&v, 4),
        vec![t("ex.bob.16.0", "ex.ex.19.8593540095", 2, "200")]
    );
    // The plain bid at 2 buys the atom for 1 and a fee of
    // ceil(1 * 2,000 / 998,000) = 1, and rests the other 99 at 2, offering
    // 198: 2 * 2^32 + 56 * 2^16 + 512.
    assert_eq!(rests(&v, 5), ([1, 1, 1], (Some(512), Some(-8)), [99, 0, 3]));
    assert_eq!(
        transfers(&v, 5),
        vec![
            t("ex.bob.16.0", "ex.ex.18.2", 2, "2"),
            t("ex.ex.18.2", "ex.bob.16.0", 1, "1"),
            t("ex.bob.16.0", "ex.ex.19.8593605120", 2, "198"),
        ]
    );
    // The pool is at its last base atom, which is not for sale: a
    // post-only bid at 2 rests now, beside the 99.
    assert_eq!(
        rests(&v, 6),
        ([0, 0, 0], (Some(512), Some(-8)), [100, 0, 4])
    );
    assert_eq!(row(&v, "ex.ex.19.8593605120", 2), "398");
    assert_eq!(row(&v, "ex.ex.18.2", 1), "1");
    assert_eq!(row(&v, "ex.ex.18.2", 2), "3");

    let v = run("place-pool-edge");
    // 65,536,000 : 660,002, an ask at 660 / 65,536: 99 atoms are within the
    // price and paid nothing, the 100 that are paid a quote atom leave
    // 65,536,100 : 660,001, under it. Nothing would trade: it rests.
    // 2^32 + 2^24 + 48 * 2^16 + 660.
    assert_eq!(
        rests(&v, 1),
        ([0, 0, 0], (Some(660), Some(-16)), [1_000_000, 0, 1])
    );
    assert_eq!(
        transfers(&v, 1),
        vec![t("ex.bob.16.0", "ex.ex.19.4314890900", 1, "1000000")]
    );
    // At 659 / 65,536 those 100 atoms are within: 660,001 * 65,536 =
    // 43,253,825,536 against 65,536,100 * 659 = 43,188,289,900.
    assert_eq!(refused(&v, 2), "would cross");
    // 1,002,509,414 : 99,749,686,740, an ask at 99.5: one atom is paid 99
    // and leaves 99.4999998. It rests: 2 * 2^32 + 2^24 + 61 * 2^16 + 796.
    assert_eq!(
        rests(&v, 4),
        ([0, 0, 0], (Some(796), Some(-3)), [1_000_000, 0, 2])
    );
    assert_eq!(
        transfers(&v, 4),
        vec![t("ex.carol.16.0", "ex.ex.19.8610710300", 1, "1000000")]
    );
    assert_eq!(refused(&v, 5), "would cross");
    // 99,647,864,874 : 1,003,533,795, a bid at 660 / 65,536: one atom costs
    // a quote atom and leaves the pool over the price. It rests, offering
    // 1,007,081: 3 * 2^32 + 48 * 2^16 + 660.
    assert_eq!(
        rests(&v, 7),
        ([0, 0, 0], (Some(660), Some(-16)), [100_000_000, 0, 3])
    );
    assert_eq!(
        transfers(&v, 7),
        vec![t("ex.dave.16.0", "ex.ex.19.12888048276", 2, "1007081")]
    );
    assert_eq!(refused(&v, 8), "would cross");
}

/// POINT 6, (a), by hand: a sell's leg at a bid. The seller who has the
/// base that buys ALL the bid's quote (its quote over the price, rounded
/// UP) hands that over and gets all of it; with one atom less he gets his
/// base's price rounded DOWN.
#[test]
fn a_bid_is_taken_whole_or_in_part() {
    use ex_model::math::{all_base, bid_leg, can_buy, Price};
    // The tested model's own case: a bid for 300,011 at 149.75 locked
    // 44,926,648 quote (44,926,647.25 rounded up), which 300,012 base buy
    // (300,011.005 rounded up).
    let p = Price { m: 599, x: -2 };
    let r = 44_926_648;
    assert_eq!(all_base(r, p), Some(300_012));
    assert_eq!(bid_leg(r, p, 1_150_000), (300_012, r));
    assert_eq!(bid_leg(r, p, 300_012), (300_012, r));
    // One atom under: 300,011 * 149.75 = 44,926,647.25, rounded down.
    assert_eq!(bid_leg(r, p, 300_011), (300_011, 44_926_647));
    assert_eq!(bid_leg(r, p, 1), (1, 149));
    // A quote that divides: 15,000 at 150 is 100 base either way.
    let even = Price { m: 600, x: -2 };
    assert_eq!(all_base(15_000, even), Some(100));
    assert_eq!(bid_leg(15_000, even, 100), (100, 15_000));
    assert_eq!(bid_leg(15_000, even, 99), (99, 14_850));
    // A price of whole quote atoms (600 * 2^3 = 4,800): 4,801 quote take 2 base.
    let high = Price { m: 600, x: 3 };
    assert_eq!(all_base(4_801, high), Some(2));
    assert_eq!(bid_leg(4_801, high, 2), (2, 4_801));
    assert_eq!(bid_leg(4_801, high, 1), (1, 4_800));
    // The size of it is under one base atom whatever the bid's size. The
    // smallest: a bid for ONE base atom at 99.75 locks 100 quote atoms
    // (99.75 rounded up); a seller with two atoms hands over both for them,
    // a seller with one gets 99. (On a token with no decimals the atom is a
    // whole token: said in the notes.)
    let small = Price { m: 798, x: -3 };
    assert_eq!(ex_model::math::quote_ceil(1, small), Some(100));
    assert_eq!(bid_leg(100, small, 2), (2, 100));
    assert_eq!(bid_leg(100, small, 1), (1, 99));
    // Not only where the bid's amount times its price is no whole number
    // of quote atoms: a bid for 4 at 99.75 locks exactly 399; one atom
    // sold into it is paid 99 and leaves 300, which 3.0075.. base buy: the
    // seller who takes the rest whole hands over 4 (with three he is paid
    // 299 and one quote atom is left).
    assert_eq!(ex_model::math::quote_ceil(4, small), Some(399));
    assert_eq!(bid_leg(399, small, 1), (1, 99));
    assert_eq!(bid_leg(300, small, 4), (4, 300));
    assert_eq!(bid_leg(300, small, 3), (3, 299));
    // At a price of whole quote atoms a base atom, what a bid holds is
    // always the price of a whole number of base atoms, after any fill:
    // nothing more is handed over (4,800 an atom: a bid for 3, one sold).
    assert_eq!(bid_leg(3 * 4_800, high, 1), (1, 4_800));
    assert_eq!(bid_leg(2 * 4_800, high, 5), (2, 9_600));
    // One quote atom at 149.75 would go for one base atom: such a level is
    // never offered (it cannot buy an atom: TS G1 closes it).
    assert_eq!(bid_leg(1, p, 1), (1, 1));
    assert!(!can_buy(1, p) && !can_buy(149, p) && can_buy(150, p));
    // The grid's bottom, 2^-55 quote a base atom: 511 quote atoms are
    // 511 * 2^55 base, 512 are 2^64, which nobody can hand over: such a
    // bid is only ever taken in part.
    let low = Price { m: 512, x: -64 };
    assert_eq!(all_base(511, low), Some(511 << 55));
    assert_eq!(all_base(512, low), None);
    assert_eq!(bid_leg(u64::MAX, low, u64::MAX), (u64::MAX, 511));
}

/// 13 atoms is the least order at 100.125 with precision 4 (N5); a
/// remainder of 12 is returned, not rested.
#[test]
fn a_remainder_under_one_grid_position_is_returned() {
    let v = run("rest-under-minimum");
    let r = result(&v, 1);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["rested"]),
            num(&r["returned"]),
            num(&r["order"])
        ],
        [624_414, 0, 12, 0]
    );
    assert!(r["restsAt"].is_null());
    assert_eq!(transfers(&v, 1).len(), 2);
    assert_eq!(refused(&v, 2), "order too small");
    assert_eq!(num(&result(&v, 3)["rested"]), 13);
}

/// max_levels = 2: two levels cross, the pool leg up to the second, and the
/// rest comes back although more was wanted and funded.
#[test]
fn the_level_limit_returns_what_is_unfilled() {
    let v = run("rest-limit-by-count");
    let r = result(&v, 3);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
        [1_249_661, 125_122_336, 125_250]
    );
    assert_eq!(
        [num(&r["rested"]), num(&r["returned"]), num(&r["order"])],
        [0, 1_750_339, 0]
    );
    let v = run("take-limit-stops");
    assert_eq!(refused(&v, 6), "filled too little");
    assert_eq!(num(&result(&v, 7)["levels"]), 3);
    assert_eq!(num(&result(&v, 8)["levels"]), 2);
    assert_eq!(refused(&v, 9), "nothing done");
}

/// Point 6, (b), THE LEAST TAKE. By hand: at 0.1% the fee of `a` is
/// ceil(a / 999), and what a take hands over is the amount it trades of
/// the token it pays with and that fee. A pool of X : Y with X * Y = K
/// sells `d` base for ceil(K / (X - d)) - Y and pays Y - ceil(K / (X + d))
/// for `d` base.
#[test]
fn the_least_take() {
    use ex_model::math::{least_take, MIN_TAKE_DEFAULT};
    let none = Faults::NONE;
    assert_eq!(MIN_TAKE_DEFAULT, 10_000);
    // max(1, figure) atoms, and never more than one whole token.
    assert_eq!(least_take(10_000, 6, none), 10_000);
    assert_eq!(least_take(10_000, 4, none), 10_000);
    assert_eq!(least_take(10_000, 2, none), 100);
    assert_eq!(least_take(10_000, 0, none), 1);
    assert_eq!(least_take(0, 6, none), 1);
    assert_eq!(least_take(1, 6, none), 1);
    assert_eq!(least_take(250, 6, none), 250);
    assert_eq!(least_take(20_000_000, 6, none), 1_000_000);
    assert_eq!(least_take(u64::MAX, 18, none), 1_000_000_000_000_000_000);
    // (A whole token of 20 decimals is past a u64: the figure stands.)
    assert_eq!(least_take(u64::MAX, 20, none), u64::MAX);

    let take = |v: &Value, step: usize| {
        let r = result(v, step);
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])]
    };
    // 1,000,000,000 : 1,000,000,000. A buy of 9,988 costs 9,989 and a fee
    // of 10: 9,999. A buy of 9,989 costs 9,990 and 10: 10,000.
    let v = run("take-least-default");
    assert_eq!(refused(&v, 1), "order too small");
    assert_eq!(take(&v, 2), [9_989, 9_990, 10]);
    // A sell of 9,989 and its fee of 10 are 9,999; of 9,990, 10,000 (the
    // pool, now 999,990,011 : 1,000,009,990, pays 9,990 for them).
    assert_eq!(refused(&v, 3), "order too small");
    assert_eq!(take(&v, 4), [9_990, 9_990, 10]);
    // By the FILL: a worst price of 0.99999 lets about 5,000 atoms
    // through; `filled too little` comes first; 0.99997 lets 14,999
    // through (fee ceil(14,999 / 999) = 16).
    assert_eq!(refused(&v, 5), "order too small");
    assert_eq!(refused(&v, 6), "filled too little");
    assert_eq!(take(&v, 7), [14_999, 14_999, 16]);
    // A limit order of 5,000 filled at once (fee 6) is not held to it.
    let r = result(&v, 8);
    assert_eq!(
        [num(&r["base"]), num(&r["fee"]), num(&r["rested"])],
        [5_000, 6, 0]
    );

    // What is HANDED OVER: at a price of 100 a sell of 9,989 (9,999 with
    // its fee) is refused though it would be paid some 998,000; a buy of
    // 100 costs ceil(10^11 * 100 / 999,999,900) = 10,001 and 11 and is
    // taken though it gets 100 atoms; a buy of 99 costs 9,901 and 10.
    let v = run("take-least-side");
    assert_eq!(refused(&v, 1), "order too small");
    assert_eq!(take(&v, 2), [100, 10_001, 11]);
    assert_eq!(refused(&v, 3), "order too small");

    // ONE WHOLE TOKEN: base of 2 decimals, quote of none, the figure at
    // 10,000. A sell of 98 and its fee of 1 are 99; of 99, 100, one token
    // (paid 1,000,000 - ceil(10^12 / 1,000,099) = 98). A buy of one atom
    // pays one atom and one of fee, in a token whose least is one atom.
    let v = run("take-least-coarse");
    assert_eq!(refused(&v, 1), "order too small");
    assert_eq!(take(&v, 2), [99, 98, 1]);
    assert_eq!(take(&v, 3), [1, 1, 1]);

    // THE FIGURE SET: only by `ex`; 250; 0 and 1 (no least); more than a
    // whole token (held to 1,000,000: 998,999 and its fee of 1,000 are
    // 999,999; 999,000 and 1,000 are one token).
    let v = run("take-least-set");
    let said = |step: usize| expect(&v, step)["events"].clone();
    let config = |levels: u32, least: &str| serde_json::json!([{ "name": "configChanged", "fields": [levels, least] }]);
    assert_eq!(refused(&v, 1), "not owner");
    assert_eq!(said(2), config(32, "250"));
    assert_eq!(refused(&v, 3), "order too small");
    assert_eq!(take(&v, 4), [249, 248, 1]);
    assert_eq!(said(5), config(32, "0"));
    assert_eq!(take(&v, 6), [1, 1, 1]);
    assert_eq!(said(7), config(32, "1"));
    assert_eq!(take(&v, 8), [1, 1, 1]);
    assert_eq!(said(9), config(8, "1"));
    assert_eq!(said(10), config(8, "20000000"));
    assert_eq!(refused(&v, 11), "order too small");
    assert_eq!(take(&v, 12), [999_000, 998_003, 1_000]);
}

/// TS section 3: 300,000 at 100.125, 200,000 taken: the level is paid
/// 20,025,000 and acc is 20,025,000 * 2^64 / 300,000 rounded down; a
/// joiner of 50,000 gets 150,000 shares.
#[test]
fn the_pinned_level_figures() {
    let m = state("place-join-pinned", 4);
    let level = &m.levels[&(1, 1, ex_model::Price { m: 801, x: -3 }.rank())];
    let g = &level.gens[&0];
    assert_eq!((g.r, g.s, g.due), (150_000, 450_000, 20_025_000));
    assert_eq!(g.acc, 1_231_320_166_920_112_570_368);
    assert_eq!(m.orders[&2].s, 150_000);
    assert_eq!(m.orders[&2].acc0, g.acc);
    assert_eq!(m.order_figures(1), Some((100_000, Some(20_025_000))));
    assert_eq!(m.order_figures(2), Some((50_000, Some(0))));
    // The bid of 10,012 at 99.875: 999,949 quote held, 5,000 base bought for 499,375.
    let v = run("claim-bid-pinned");
    assert_eq!(
        transfers(&v, 1),
        vec![t("ex.bob.16.0", "ex.ex.19.4298965791", 2, "999949")]
    );
    assert_eq!(
        transfers(&v, 2)[0],
        t("ex.ex.19.4298965791", "ex.carol.16.0", 2, "499375")
    );
}

/// Rule 8, D 1.4: a claim never draws on another generation's proceeds.
/// The state cannot be reached by actions, so the generation's `due` is
/// lowered by hand and another's raised (the PAID row and I3 still agree).
#[test]
fn a_claim_cannot_exceed_its_generations_due() {
    let mut m = state("take-level-three", 5);
    let rank = |r: u16| ex_model::Price { m: r, x: -3 }.rank();
    assert_eq!(m.levels[&(1, 1, rank(801))].gens[&0].due, 100_226);
    m.levels
        .get_mut(&(1, 1, rank(801)))
        .unwrap()
        .gens
        .get_mut(&0)
        .unwrap()
        .due = 100_000;
    // List 13: generation numbers are the market's (801 has 0, 802 has 1).
    m.levels
        .get_mut(&(1, 1, rank(802)))
        .unwrap()
        .gens
        .get_mut(&1)
        .unwrap()
        .due += 226;
    assert_eq!(
        m.step(2000, "bob", &Action::Claim { order: 1 })
            .unwrap_err(),
        "fault: due"
    );
    assert_eq!(
        m.step(2000, "bob", &Action::Cancel { order: 1 })
            .unwrap_err(),
        "fault: due"
    );
    assert_eq!(
        m.step(2000, "bob", &Action::CancelAll { market: 1 })
            .unwrap_err(),
        "fault: due"
    );
    // The other orders are not held up by it.
    assert!(m.step(2000, "bob", &Action::Claim { order: 3 }).is_ok());
    // An order ALONE in its generation is paid its `due` and no more
    // (point 6, 3), so without the test it still draws on nobody: the
    // test is what says the state is wrong.
    m.faults = Faults::one(Fault::DueCheckRemoved);
    let act = Action::Claim { order: 1 };
    let (next, out) = m
        .step(2000, "bob", &act)
        .expect("the fault lets it through");
    check_invariants(&m, "bob", &act, &next, &out).unwrap();
    assert_eq!(
        out.transfers
            .iter()
            .map(|t| (t.from.to_string(), t.amount))
            .collect::<Vec<_>>(),
        vec![("ex.ex.22.1".to_string(), 100_000)]
    );

    // An order that SHARES its generation is paid by its shares: there
    // the test is what keeps it from another level's proceeds. Dave's
    // ask of 1,001 joins bob's at 100.125 before the take: the two are
    // filled for ceil(2,002 * 801 / 8) = 200,451, 100,225 each by shares.
    let m = state("take-level-three", 4);
    let post = Action::PlaceLimit(OrderInput {
        market: 1,
        mode: 0,
        side: 1,
        amount: 1001,
        limit: Ratio {
            quote: 801,
            base: 8,
        },
        kind: 1,
    });
    let (m, _) = m.step(2000, "dave", &post).unwrap();
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 2_000_000,
        worst_price: Ratio {
            quote: 803,
            base: 8,
        },
        at_least: 0,
    };
    let (mut m, _) = m.step(2000, "carol", &take).unwrap();
    {
        let gen = &m.levels[&(1, 1, rank(801))].gens[&0];
        assert_eq!((gen.due, gen.n), (200_451, 2));
    }
    m.levels
        .get_mut(&(1, 1, rank(801)))
        .unwrap()
        .gens
        .get_mut(&0)
        .unwrap()
        .due = 100_000;
    m.levels
        .get_mut(&(1, 1, rank(802)))
        .unwrap()
        .gens
        .get_mut(&1)
        .unwrap()
        .due += 100_451;
    assert_eq!(
        m.step(2000, "bob", &Action::Claim { order: 1 })
            .unwrap_err(),
        "fault: due"
    );
    // PLANTED: without the test the claim is paid from the other level's
    // proceeds (100,225 out of a generation that is due 100,000), and the
    // invariants say so.
    m.faults = Faults::one(Fault::DueCheckRemoved);
    let (next, out) = m
        .step(2000, "bob", &act)
        .expect("the fault lets it through");
    assert_eq!(
        out.transfers
            .iter()
            .map(|t| (t.from.to_string(), t.amount))
            .collect::<Vec<_>>(),
        vec![("ex.ex.22.1".to_string(), 100_225)]
    );
    let trouble = check_invariants(&m, "bob", &act, &next, &out).unwrap_err();
    assert!(trouble.starts_with("I3"), "{trouble}");
}

/// E4: the PAID row is read after every action that touched it.
#[test]
fn the_paid_check_refuses_a_wrong_row() {
    let good = state("take-level-three", 4);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 2_000_000,
        worst_price: Ratio {
            quote: 803,
            base: 8,
        },
        at_least: 0,
    };
    assert!(good.step(2000, "carol", &take).is_ok());
    let mut m = good.clone();
    m.markets.get_mut(&1).unwrap().unclaimed[1] = 5;
    assert_eq!(m.step(2000, "carol", &take).unwrap_err(), "fault: paid");
    // An atom too many in the row itself: the same.
    let mut m = good.clone();
    m.ledger.fund(&Address::paid(1), 2, 1, 0x21);
    assert_eq!(m.step(2000, "carol", &take).unwrap_err(), "fault: paid");
    assert!(check_state(&m).unwrap_err().starts_with("I3"));
}

/// The state check itself: each invariant reports a state bent by hand.
#[test]
fn the_invariants_report_a_bent_state() {
    let good = state("take-level-three", 5);
    check_state(&good).unwrap();
    let bent = |f: &dyn Fn(&mut ex_model::Model)| {
        let mut m = good.clone();
        f(&mut m);
        check_state(&m).unwrap_err()
    };
    let rank = ex_model::Price { m: 802, x: -3 }.rank();
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().fy -= 1).starts_with("I1"));
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().x += 1).starts_with("I1"));
    assert!(bent(&|m| m.ledger.fund(&Address::level(1, 1, rank), 1, 1, 0x01)).starts_with("I2"));
    assert!(bent(&|m| m
        .levels
        .get_mut(&(1, 1, rank))
        .unwrap()
        .gens
        .get_mut(&1)
        .unwrap()
        .due += 1)
    .starts_with("I3"));
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().unclaimed[1] -= 1).starts_with("I3"));
    assert!(bent(&|m| {
        m.ledger
            .rows
            .get_mut(&(Address::spot("alice"), 3))
            .unwrap()
            .amount -= 1;
        m.ledger
            .rows
            .get_mut(&(Address::issuer(), 3))
            .unwrap()
            .amount += 1;
    })
    .starts_with("I4"));
    assert!(bent(&|m| m.markets.get_mut(&1).unwrap().t += 1).starts_with("I5"));
    assert!(bent(&|m| {
        let mk = m.markets.get_mut(&1).unwrap();
        m.ledger
            .rows
            .get_mut(&(Address::pool(1), 1))
            .unwrap()
            .amount -= mk.x;
        mk.x = 0;
    })
    .starts_with("I6"));
    assert!(bent(&|m| m
        .ledger
        .rows
        .get_mut(&(Address::spot("dave"), 1))
        .unwrap()
        .amount += 1)
    .starts_with("conservation"));
    assert!(bent(&|m| m.ledger.fund(
        &Address {
            trustee: "ex".into(),
            beneficiary: "ex".into(),
            kind: 21,
            tag: 1
        },
        1,
        0,
        0x21
    ))
    .starts_with("a row the model does not know"));
}

/// S1: the guard refuses a debit of another's spot row; without the guard
/// the step check reports it.
#[test]
fn the_spot_guard_and_its_check() {
    // The pool stands at 100.125 and bob's ask of 1,000 rests there.
    let mut m = state("timeless-long-rest", 4);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 400,
        worst_price: Ratio {
            quote: 801,
            base: 8,
        },
        at_least: 400,
    };
    assert!(m.step(2000, "carol", &take).is_ok());
    m.faults = Faults::one(Fault::MakerSpotDebit);
    assert_eq!(m.step(2000, "carol", &take).unwrap_err(), "fault: spot");
    m.faults = m.faults.with(Fault::GuardS1Removed);
    let (next, out) = m.step(2000, "carol", &take).expect("no guard");
    let trouble = check_invariants(&m, "carol", &take, &next, &out).unwrap_err();
    assert!(trouble.starts_with("S1: ex.bob.16.0"), "{trouble}");
}

/// I1: a fee that is in the pool's row but in no figure is reported.
#[test]
fn a_fee_outside_the_pot_is_reported() {
    let mut m = state("pool-leg-pinned", 1);
    m.faults = Faults::one(Fault::FeeNotInPot);
    let take = Action::Take {
        market: 1,
        mode: 0,
        side: 0,
        amount: 1_000_000,
        worst_price: Ratio {
            quote: 801,
            base: 8,
        },
        at_least: 0,
    };
    let (next, _) = m.step(2000, "bob", &take).unwrap();
    assert!(check_state(&next).unwrap_err().starts_with("I1"));
}

/// T0: the two `timeless-` vectors are the same steps a second and ten
/// years apart; with the times taken out, the files are equal.
#[test]
fn nothing_depends_on_the_time() {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.remove("time");
                if o.get("name").and_then(Value::as_str) == Some("traded") {
                    // (market, side, base, quote, fee, poolBase, levels, px, time, seq)
                    o["fields"].as_array_mut().unwrap().remove(8);
                }
                if o.get("name").and_then(Value::as_str) == Some("poolChanged") {
                    // (market, X, Y, T, FX, FY, time): the block's time, as `traded.time` (list (11)).
                    o["fields"].as_array_mut().unwrap().remove(6);
                }
                o.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let (mut a, mut b) = (
        run("timeless-a-second-apart"),
        run("timeless-ten-years-apart"),
    );
    let times = |v: &Value| {
        v["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["time"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(times(&a)[12] - times(&a)[0], 12);
    assert_eq!(times(&b)[12] - times(&b)[0], 12 * 315_360_000);
    let traded = |v: &Value| {
        v["steps"][1]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "traded")
            .unwrap()["fields"][8]
            .clone()
    };
    assert_eq!((num(&traded(&a)), num(&traded(&b))), (1001, 315_361_000));
    // The pool's event of the same block carries the same time.
    let pool = |v: &Value| {
        v["steps"][1]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "poolChanged")
            .unwrap()["fields"][6]
            .clone()
    };
    assert_eq!(
        (pool(&a), pool(&b)),
        (serde_json::json!(1001), serde_json::json!(315_361_000u32))
    );
    for v in [&mut a, &mut b] {
        strip(v);
        v.as_object_mut().unwrap().remove("name");
        v.as_object_mut().unwrap().remove("note");
    }
    assert_eq!(ex_model::vector::difference(&a, &b, ""), None);
    assert!(
        a["steps"][5]["expect"]["transfers"]
            .as_array()
            .unwrap()
            .len()
            >= 4,
        "the steps trade"
    );
}

/// A market on a share token is a market like any other: the share token
/// of market 1 (token 3) is the base of market 2, and market 2's own share
/// token (4) the base of market 3.
#[test]
fn a_market_on_a_share_token() {
    let v = run("shares-market-on-share-token");
    assert_eq!(result(&v, 1), 2);
    // 5,000,000 shares wanted up to 205: 1,000,000 from the ask at 205 and
    // the pool's leg; the fee of 3,000 ppm.
    let r = result(&v, 3);
    assert_eq!(
        [
            num(&r["base"]),
            num(&r["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [2_227_040, 453_456_663, 1_364_464, 1]
    );
    assert_eq!(205_000_000 + 248_456_663u64, 453_456_663);
    // Bob leaves market 1 with shares he bought on market 2.
    assert!(v["steps"][4]["expect"]["refused"].is_null());
    assert_eq!(
        transfers(&v, 4)[0],
        t("ex.bob.16.0", "ex.ex.0.0", 3, "1000000")
    );
    assert_eq!(result(&v, 6), 3);
    assert_eq!(row(&v, "ex.ex.18.3", 3), "1000000");
    assert_eq!(row(&v, "ex.alice.16.0", 5), "1000000");
    // The model has no special case to remove: with the planted one the vector differs.
    let m = state("shares-market-on-share-token", 8);
    assert_eq!(m.share_of(3), Some(1));
    assert_eq!(m.share_of(4), Some(2));
    assert_eq!(m.share_of(2), None);
}

/// Refusals change nothing, whatever the action: every refused step of
/// every vector leaves the state equal (the runner states it; here it is
/// held for the model's `step` directly).
#[test]
fn a_refused_action_changes_nothing() {
    let m = state("take-level-three", 5);
    let before = m.clone();
    let bad = [
        ("carol", Action::Claim { order: 1 }),
        ("bob", Action::Cancel { order: 99 }),
        (
            "erin",
            Action::Take {
                market: 1,
                mode: 0,
                side: 0,
                amount: 10,
                worst_price: Ratio {
                    quote: 900,
                    base: 8,
                },
                at_least: 0,
            },
        ),
        (
            "bob",
            Action::PlaceLimit(OrderInput {
                market: 1,
                mode: 0,
                side: 1,
                amount: 5,
                limit: Ratio {
                    quote: 900,
                    base: 8,
                },
                kind: 1,
            }),
        ),
        (
            "bob",
            Action::ExitPool {
                market: 1,
                shares: 1,
                at_least: Default::default(),
            },
        ),
        (
            "alice",
            Action::ExitPool {
                market: 1,
                shares: 1_000_000_000,
                at_least: Default::default(),
            },
        ),
    ];
    for (who, act) in bad {
        assert!(m.step(2000, who, &act).is_err(), "{act:?}");
        assert!(m == before);
    }
    // And an accepted one answers as typed.
    let (_, out) = m.step(2000, "bob", &Action::Claim { order: 2 }).unwrap();
    assert!(matches!(out.result, Answer::None));
}

/// Rule 4b on the pinned pool. After the pinned leg the pool's rows hold
/// 999,375,586 base and 100,062,480,414 + 62,543 (the pot) = 100,062,542,957
/// quote.
/// 1,000,000 base: 1,000,000 * 100,062,542,957 / 999,375,586 = 100,125,062.45,
/// so 100,125,063 (rounded down it is ...062; on the reserves alone, without
/// the pot, it is 100,125,000 exactly, the pinned price).
/// 100,000,000 quote: 100,000,000 * 999,375,586 / 100,062,542,957 =
/// 998,750.94, so 998,751 (without the pot: 998,752).
#[test]
fn the_read_in_proportion_on_the_pinned_pool() {
    let m = state("pool-leg-pinned", 2);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [999_375_586, 100_062_542_957]
    );
    assert_eq!(m.in_proportion(1, 1, 1_000_000), Ok(100_125_063));
    assert_eq!(m.in_proportion(1, 2, 100_000_000), Ok(998_751));
    // One atom of the cheaper token asks for one atom of the dearer: the
    // least whole amount. One atom of the dearer: 100.125..., so 101.
    assert_eq!(m.in_proportion(1, 2, 1), Ok(1));
    assert_eq!(m.in_proportion(1, 1, 1), Ok(101));
    // The refusals, in their order.
    for (market, token, amount, text) in [
        (2, 1, 5, "no market"),
        (2, 9, 0, "no market"),
        (1, 3, 0, "not this market's token"),
        (1, 9, 5, "not this market's token"),
        (1, 1, 0, "zero amount"),
        (1, 2, 0, "zero amount"),
        (1, 1, u64::MAX, "overflow"),
    ] {
        assert_eq!(
            m.in_proportion(market, token, amount),
            Err(text.to_string()),
            "inProportion({market}, {token}, {amount})"
        );
    }
    // The end of the u64: 184,237,029,398,480,334 base is the most whose
    // answer fits (floor((2^64 - 1) * 999,375,586 / 100,062,542,957)); one
    // atom more is `overflow`. 2^64 - 1 quote is answered, rounded up.
    assert_eq!(
        m.in_proportion(1, 1, 184_237_029_398_480_334),
        Ok(18_446_744_073_709_551_568)
    );
    assert_eq!(
        m.in_proportion(1, 1, 184_237_029_398_480_335),
        Err("overflow".to_string())
    );
    assert_eq!(m.in_proportion(1, 2, u64::MAX), Ok(184_237_029_398_480_335));
    // As an action it is a read: the state is the same, nothing is sent or said.
    let (next, out) = m
        .step(
            2000,
            "erin",
            &Action::InProportion {
                market: 1,
                token: 1,
                amount: 1_000_000,
            },
        )
        .unwrap();
    assert!(next == m && out.transfers.is_empty() && out.events.is_empty());
    assert!(matches!(out.result, Answer::Amount(100_125_063)));
}

/// Rule 4b between atoms of very different worth (`proportion-far-apart`):
/// 4,000,000,000 base atoms and 90,000 quote atoms. One quote atom is
/// 44,444.4 base atoms: 44,445. One base atom is 0.0000225 quote atoms: 1.
/// With pots of 150,000 base and 7 quote after a buy of 100,000,000 (2,308
/// quote paid, fee 7) and a sale of 50,000,000 (1,168 quote received, fee
/// 150,000 base): rows 3,950,150,452 and 91,147; one quote atom is
/// 43,338.2: 43,339.
#[test]
fn the_read_in_proportion_far_apart() {
    let v = run("proportion-far-apart");
    assert_eq!([result(&v, 1), result(&v, 2)], ["1", "44445"]);
    let m = state("proportion-far-apart", 5);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [3_950_150_452, 91_147]
    );
    assert_eq!([m.markets[&1].fx, m.markets[&1].fy], [150_452, 7]);
    assert_eq!([result(&v, 5), result(&v, 6)], ["1", "43339"]);
    // One atom of each is in proportion and buys no whole share: each row
    // is paid in two parts, each rounded up, and the pots hold something.
    assert_eq!(refused(&v, 7), "too few shares");
    // 7 quote atoms: 7 * 3,950,150,452 / 91,147 = 303,367.6: 303,368.
    assert_eq!(result(&v, 8), "303368");
    let r = result(&v, 9);
    assert_eq!(
        [
            num(&r["sold"]["base"]),
            num(&r["sold"]["quote"]),
            num(&r["bought"]["base"]),
            num(&r["bought"]["quote"]),
            num(&r["fee"]),
            num(&r["levels"])
        ],
        [0; 6]
    );
    // 263,331 shares of 4,000,000,000: 6 quote atoms of the reserve and 1
    // of the pot (7 * 263,331 / 4,000,000,000 rounded up); 260,040 + 10
    // base. What comes back, 43,318 base atoms, is under one quote atom's
    // worth (43,339).
    assert_eq!(
        [
            num(&r["shares"]),
            num(&r["paidIn"]["base"]),
            num(&r["paidIn"]["quote"]),
            num(&r["returned"]["base"]),
            num(&r["returned"]["quote"])
        ],
        [263_331, 260_050, 7, 43_318, 0]
    );
}

/// WHICH SIDE rule 4 finds in excess, seen on the real entry
/// (`proportion-at-a-level`, before its last four steps): the pool's rows
/// hold 1,002,628,091 base and 100,137,505,875 quote, and the best bid, 51
/// quote at 99.875, cannot buy an atom. Rule 4 closes such a bid exactly
/// when it finds BASE in excess, so the bid tells.
///
/// From the base side, 1,000,000: the answer is 99,875,026
/// (1,000,000 * 100,137,505,875 = 100,137,505,726,000,000 lies between
/// 99,875,025 and 99,875,026 times 1,002,628,091, that is
/// 100,137,505,554,452,250 and 100,137,506,557,080,340). With it base is
/// not in excess: the bid stays. With one atom less it is: the bid goes.
/// From the quote side, 100,000,000: the answer is 1,001,252
/// (100,262,809,000,000,000 between 1,001,251 and 1,001,252 times
/// 100,137,505,875). With it QUOTE is not in excess and base is over by
/// under an atom: the bid goes. With one atom less quote is in excess: the
/// bid stays. None of the four makes a leg.
#[test]
fn which_side_rule_4_finds_in_excess() {
    let m = state("proportion-at-a-level", 13);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [1_002_628_091, 100_137_505_875]
    );
    assert_eq!(
        m.ledger.balance(
            &Address::level(1, 0, ex_model::Price { m: 799, x: -3 }.rank()),
            2
        ),
        51
    );
    assert_eq!(m.in_proportion(1, 1, 1_000_000), Ok(99_875_026));
    assert_eq!(m.in_proportion(1, 2, 100_000_000), Ok(1_001_252));
    for (base, quote, bid_closed) in [
        (1_000_000, 99_875_026, false),
        (1_000_000, 99_875_025, true),
        (1_001_252, 100_000_000, true),
        (1_001_251, 100_000_000, false),
    ] {
        let act = Action::EnterPool {
            market: 1,
            base,
            quote,
            at_least: 0,
        };
        let (next, out) = m.step(2000, "dave", &act).unwrap();
        check_invariants(&m, "dave", &act, &next, &out).unwrap();
        let Answer::Enter(r) = &out.result else {
            panic!("{:?}", out.result)
        };
        assert_eq!(
            (r.sold, r.bought, r.fee, r.levels),
            (Pair::default(), Pair::default(), 0, 0),
            "({base}, {quote})"
        );
        assert!(
            !out.events.iter().any(|e| matches!(e, Event::Traded { .. })),
            "({base}, {quote})"
        );
        let closed: Vec<_> = out
            .events
            .iter()
            .filter(|e| matches!(e, Event::LevelChanged { .. }))
            .collect();
        if bid_closed {
            assert!(
                matches!(
                    closed[..],
                    [Event::LevelChanged {
                        market: 1,
                        side: 0,
                        m: 799,
                        x: -3,
                        r: 51,
                        open: false,
                        ..
                    }]
                ),
                "({base}, {quote}): {closed:?}"
            );
        } else {
            assert!(closed.is_empty(), "({base}, {quote}): {closed:?}");
        }
    }
}

/// `[shares, paidIn.base, paidIn.quote]` of an entry, after holding that it
/// made no leg and returned nothing: `sold`, `bought`, `fee`, `levels` and
/// `returned` are all 0.
fn entered(v: &Value, step: usize) -> [u128; 3] {
    let r = result(v, step);
    assert_eq!(
        [
            num(&r["sold"]["base"]),
            num(&r["sold"]["quote"]),
            num(&r["bought"]["base"]),
            num(&r["bought"]["quote"]),
            num(&r["fee"]),
            num(&r["levels"]),
            num(&r["returned"]["base"]),
            num(&r["returned"]["quote"])
        ],
        [0; 8],
        "step {step}: {r}"
    );
    [
        num(&r["shares"]),
        num(&r["paidIn"]["base"]),
        num(&r["paidIn"]["quote"]),
    ]
}

fn said(v: &Value, step: usize) -> Vec<&str> {
    v["steps"][step]["expect"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect()
}

/// Rule 4c on `proportion-enter-both-tokens`. After the buy and the sale
/// the pool is 1,000,625,586 / 99,937,480,512 with pots of 1,250 and
/// 62,543: its rows hold 1,000,626,838 and 99,937,543,055, on 1,000,000,000
/// shares.
/// 1,000,000 base asks for 1,000,000 * 99,937,543,055 / 1,000,626,838 =
/// 99,874,937.79: 99,874,938 quote. 999,372 shares cost 999,998 + 2 base
/// and 99,874,720 + 63 quote (each of the four parts rounded up); one share
/// more costs 1,000,001 base. So 1,000,000 base and 99,874,783 quote are
/// paid in: 155 quote atoms of the figure never leave carol's row.
/// Then 250,000,000 quote, on rows of 1,001,626,838 and 100,037,417,838:
/// 2,503,130.47, so 2,503,131 base; 2,501,562 shares cost 2,503,127 + 4
/// base and 249,999,804 + 157 quote: 39 quote atoms of the GIVEN amount
/// stay in dave's row.
/// Market 2 (base token 2, quote token 1; 5,000,000,000 / 70,000,000, no
/// pot): 1,000,000 of its quote asks for 71,428,571.43, so 71,428,572 of
/// its base; a share costs one base atom and 0.014 quote, so 71,428,571
/// shares: one atom of the figure stays. Then 1,000,000 of its base, on
/// 5,071,428,571 / 71,000,000: 14,000.000001, so 14,001 of its quote.
#[test]
fn the_entry_in_proportion_from_either_token() {
    let v = run("proportion-enter-both-tokens");
    let m = state("proportion-enter-both-tokens", 3);
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [1_000_626_838, 99_937_543_055]
    );
    assert_eq!(entered(&v, 3), [999_372, 1_000_000, 99_874_783]);
    // The two payments into the pool and the shares; the pool's figures said, and no trade.
    assert_eq!(
        transfers(&v, 3),
        vec![
            t("ex.carol.16.0", "ex.ex.18.1", 1, "1000000"),
            t("ex.carol.16.0", "ex.ex.18.1", 2, "99874783"),
            t("ex.ex.0.0", "ex.carol.16.0", 3, "999372")
        ]
    );
    assert_eq!(said(&v, 3), ["poolChanged"]);
    assert!(v["steps"][3]["expect"]["transfers"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["data"].get("t").is_none()));
    // What carol held above the two amounts is where it was: of
    // 10,000,000,000,000 of each, 1,000,000 and 99,874,783 are gone, though
    // the bound was 200,000,000.
    let m = state("proportion-enter-both-tokens", 4);
    assert_eq!(
        [
            m.ledger.balance(&Address::spot("carol"), 1),
            m.ledger.balance(&Address::spot("carol"), 2),
            m.ledger.balance(&Address::spot("carol"), 3)
        ],
        [9_999_999_000_000, 9_999_900_125_217, 999_372]
    );
    assert_eq!(
        [
            m.ledger.balance(&Address::pool(1), 1),
            m.ledger.balance(&Address::pool(1), 2)
        ],
        [1_001_626_838, 100_037_417_838]
    );
    assert_eq!(entered(&v, 4), [2_501_562, 2_503_131, 249_999_961]);
    assert_eq!(
        transfers(&v, 4),
        vec![
            t("ex.dave.16.0", "ex.ex.18.1", 1, "2503131"),
            t("ex.dave.16.0", "ex.ex.18.1", 2, "249999961"),
            t("ex.ex.0.0", "ex.dave.16.0", 3, "2501562")
        ]
    );
    // The second market, from its own pool: its quote given, then its base.
    assert_eq!(entered(&v, 6), [71_428_571, 71_428_571, 1_000_000]);
    assert_eq!(entered(&v, 7), [1_000_000, 1_000_000, 14_001]);
    assert_eq!(
        transfers(&v, 7),
        vec![
            t("ex.carol.16.0", "ex.ex.18.2", 2, "1000000"),
            t("ex.carol.16.0", "ex.ex.18.2", 1, "14001"),
            t("ex.ex.0.0", "ex.carol.16.0", 4, "1000000")
        ]
    );
}

/// Rule 4c's bound and its refusals, typed (`proportion-enter-at-most`,
/// `proportion-enter-refusals`). The usual market as created is 100 quote a
/// base exactly: 1,000,000 base asks for 100,000,000 quote, and 1,000,000
/// shares cost exactly the two. With the pots of the test above the figure
/// is 99,874,938 for 1,000,000 base and then 2,503,131 for 250,000,000
/// quote. 184,467,440,737,095,516 base is the most whose figure fits a u64
/// (18,446,744,073,709,551,600).
#[test]
fn the_bound_and_the_refusals_of_the_entry_in_proportion() {
    let v = run("proportion-enter-at-most");
    assert_eq!(refused(&v, 1), "too much");
    assert_eq!(entered(&v, 2), [1_000_000, 1_000_000, 100_000_000]);
    assert_eq!(result(&v, 5), "99874938");
    assert_eq!(refused(&v, 6), "too much");
    assert_eq!(entered(&v, 7), [999_372, 1_000_000, 99_874_783]);
    assert_eq!(result(&v, 8), "2503131");
    assert_eq!(refused(&v, 9), "too much");
    assert_eq!(entered(&v, 10), [2_501_562, 2_503_131, 249_999_961]);
    assert_eq!(refused(&v, 11), "too much");

    let v = run("proportion-enter-refusals");
    let texts: Vec<&str> = (1..=15).map(|step| refused(&v, step)).collect();
    assert_eq!(
        texts,
        [
            // Whatever the rest; the token before the amount; the amount
            // before the bound.
            "no market",
            "no market",
            "not this market's token",
            "not this market's token",
            "not this market's token",
            "zero amount",
            "zero amount",
            // Before the bound, which is nothing in the first.
            "overflow",
            "overflow",
            // By erin, who holds nothing: the bound before the funds.
            "too much",
            "insufficient funds",
            "too much",
            "insufficient funds",
            // frank holds 5,000,000 base and 99,999,999 quote.
            "insufficient funds",
            "insufficient funds",
        ]
    );
    assert_eq!(entered(&v, 16), [999_999, 999_999, 99_999_900]);
    assert_eq!(row(&v, "ex.frank.16.0", 1), "4000001");
    assert_eq!(row(&v, "ex.frank.16.0", 2), "99");
    assert_eq!(refused(&v, 17), "too few shares");
}

/// Rule 4c beside a level at the pool's own price (`proportion-enter-at-a-level`)
/// and between atoms far apart (`proportion-enter-far-apart`): the figures
/// are those of rule 4b's hand tests above (100,125,151 and 998,751 beside
/// the ask; 99,875,026 and 1,001,252 beside the bid that cannot buy; one
/// quote atom 43,339 base atoms, 7 of them 303,368).
/// Far apart, on rows of 3,950,150,452 and 91,147 with pots of 150,000 and
/// 7 on 4,000,000,000 shares: 263,331 shares cost 260,040 + 10 base and
/// 6 + 1 quote; one more costs 8 quote. So 43,318 base atoms of the figure
/// stay. Then 123,456,789,012 base on rows of 3,950,410,502 and 91,154:
/// 2,848,711.9, so 2,848,712 quote; 125,014,746,539 shares cost
/// 123,452,062,228 + 4,688,057 base and 2,848,461 + 251 quote, and one more
/// costs 2,848,713 quote: 38,727 base atoms of the GIVEN amount stay.
/// 200,000,000 quote on rows of 127,407,160,335 and 2,939,866 asks for
/// 8,667,548,815,830.4, so 8,667,548,815,831 base.
#[test]
fn the_entry_in_proportion_at_a_level_and_far_apart() {
    let v = run("proportion-enter-at-a-level");
    assert_eq!(entered(&v, 3), [1_000_624, 1_000_000, 100_125_071]);
    assert_eq!(entered(&v, 4), [999_374, 998_750, 99_999_993]);
    assert_eq!(said(&v, 3), ["poolChanged"]);
    assert_eq!(said(&v, 4), ["poolChanged"]);
    assert_eq!(entered(&v, 11), [999_372, 1_000_000, 99_874_871]);
    assert_eq!(said(&v, 11), ["poolChanged"]);
    // From the quote side base is over by under an atom: rule 4 closes the
    // bid that cannot buy (51 quote at 99.875) and makes no leg.
    assert_eq!(entered(&v, 12), [1_000_624, 1_001_252, 99_999_993]);
    assert_eq!(said(&v, 12), ["poolChanged", "levelChanged"]);
    assert_eq!(
        v["steps"][12]["expect"]["events"][1]["fields"],
        serde_json::json!([
            1,
            0,
            799,
            -3,
            1,
            "51",
            "1299",
            "177509084619991836",
            false,
            "13",
            1
        ])
    );
    // The four entries are those `proportion-at-a-level` makes by
    // `enterPool` with the read's answers: the two pools end the same.
    assert_eq!(
        pool(&v),
        [
            1_004_628_084,
            100_337_229_836,
            1_259,
            150_903,
            1_003_999_994
        ]
    );
    assert_eq!(pool(&v), pool(&run("proportion-at-a-level")));

    let v = run("proportion-enter-far-apart");
    assert_eq!(refused(&v, 3), "too much");
    assert_eq!(refused(&v, 4), "too few shares");
    assert_eq!(entered(&v, 5), [263_331, 260_050, 7]);
    // 303,368 was the bound and the figure: 260,050 left bob's row.
    let (before, after) = (
        state("proportion-enter-far-apart", 5),
        state("proportion-enter-far-apart", 6),
    );
    let bob = Address::spot("bob");
    assert_eq!(
        [
            before.ledger.balance(&bob, 1) - after.ledger.balance(&bob, 1),
            before.ledger.balance(&bob, 2) - after.ledger.balance(&bob, 2)
        ],
        [260_050, 7]
    );
    assert_eq!(
        [
            after.ledger.balance(&Address::pool(1), 1),
            after.ledger.balance(&Address::pool(1), 2)
        ],
        [3_950_410_502, 91_154]
    );
    assert_eq!(
        entered(&v, 6),
        [125_014_746_539, 123_456_764_411, 2_848_712]
    );
    assert_eq!(
        entered(&v, 7),
        [8_776_931_314_126, 8_667_549_801_106, 200_000_000]
    );
    assert_eq!(refused(&v, 8), "insufficient funds");
    assert_eq!(refused(&v, 9), "overflow");
}

/// THE STEP CHECK of rule 4c, line by line: an accepted entry
/// (`proportion-enter-at-most`: 1,000,000 base, the figure 99,874,938 as the
/// bound) passes; the same outcome under another question, a bent outcome
/// and a bent state are each reported in the check's words.
#[test]
fn the_step_check_holds_an_entry_in_proportion_to_rule_4() {
    let m = state("proportion-enter-at-most", 5);
    let ask = |market: u32, token: u32, amount: u64, at_most: u64| Action::EnterInProportion {
        market,
        token,
        amount,
        at_most,
    };
    let good = ask(1, 1, 1_000_000, 99_874_938);
    let (next, out) = m.step(2000, "carol", &good).unwrap();
    check_invariants(&m, "carol", &good, &next, &out).unwrap();
    let reported = |action: &Action, after: &Model, out: &Outcome, text: &str| {
        let trouble = check_step(&m, "carol", action, after, out)
            .expect_err(&format!("nothing reported; expected `{text}`"));
        assert!(trouble.starts_with(text), "{trouble}; expected `{text}`");
    };
    // The same outcome, another question.
    for (action, text) in [
        (ask(9, 1, 1_000_000, 99_874_938), "4c: accepted for market 9"),
        (ask(1, 3, 1_000_000, 99_874_938), "4c: accepted for token 3"),
        (ask(1, 1, 0, 99_874_938), "4c: accepted for 0 of token 1"),
        (
            ask(1, 1, u64::MAX, u64::MAX),
            "4c: accepted where the other token's amount does not fit",
        ),
        (
            ask(1, 1, 1_000_000, 99_874_937),
            "4c: accepted with 99874938 of the other token, over atMost 99874937",
        ),
        // More than carol holds.
        (
            ask(1, 1, 20_000_000_000_000, u64::MAX),
            "4c: accepted where enterPool(20000000000000, 1997498751833847) is refused `insufficient funds`",
        ),
        // Twice the amount: another entry.
        (
            ask(1, 1, 2_000_000, u64::MAX),
            "4c: the state is not the one enterPool(2000000, 199749876) leaves",
        ),
    ] {
        reported(&action, &next, &out, text);
    }
    // A bent outcome.
    let bent = |f: &dyn Fn(&mut Outcome)| {
        let mut o = out.clone();
        f(&mut o);
        o
    };
    let result = |f: &dyn Fn(&mut ex_model::model::EnterResult)| {
        bent(&|o| {
            let Answer::Enter(r) = &mut o.result else {
                panic!("no result")
            };
            f(r)
        })
    };
    let traded = Event::Traded {
        market: 1,
        side: 0,
        base: 1,
        quote: 1,
        fee: 0,
        pool_base: 1,
        levels: 0,
        px: ex_model::math::Px::of_pool(1, 1),
        time: 2000,
        seq: 0,
    };
    for (o, text) in [
        (bent(&|o| o.result = Answer::None), "4c: answered None"),
        (result(&|r| r.sold.base = 1), "4c: a trade"),
        (result(&|r| r.bought.quote = 1), "4c: a trade"),
        (result(&|r| r.fee = 1), "4c: a trade"),
        (result(&|r| r.levels = 1), "4c: a trade"),
        (bent(&|o| o.events.push(traded.clone())), "4c: a trade"),
        (bent(&|o| o.transfers[2].data.t = Some(7)), "4c: a trade"),
        (
            bent(&|o| o.events.clear()),
            "4c: an entry that did not say the pool's figures",
        ),
        (
            bent(&|o| o.transfers[0].memo = "Order filled".into()),
            "4c: the transfers or the events are not those of enterPool(1000000, 99874938)",
        ),
        (
            bent(&|o| {
                o.events.push(Event::ConfigChanged {
                    max_levels: 32,
                    min_take: 10_000,
                })
            }),
            "4c: the transfers or the events are not those of enterPool(1000000, 99874938)",
        ),
        (
            result(&|r| r.shares += 1),
            "4c: answered 999373 shares",
        ),
        (
            result(&|r| r.paid_in.quote += 1),
            "4c: answered 999372 shares, paid in Pair { base: 1000000, quote: 99874784 }",
        ),
        (
            result(&|r| r.returned.quote = 155),
            "4c: answered 999372 shares, paid in Pair { base: 1000000, quote: 99874783 }, returned Pair { base: 0, quote: 155 }",
        ),
    ] {
        reported(&good, &next, &o, text);
    }
    // A bent state.
    let state_of = |f: &dyn Fn(&mut Model)| {
        let mut after = next.clone();
        f(&mut after);
        after
    };
    reported(
        &good,
        &state_of(&|a| a.trades_in_block += 1),
        &out,
        "4c: a trade",
    );
    reported(
        &good,
        &state_of(&|a| a.markets.get_mut(&1).unwrap().last = None),
        &out,
        "4c: a trade",
    );
    reported(
        &good,
        &state_of(&|a| a.next_order += 1),
        &out,
        "4c: the state is not the one enterPool(1000000, 99874938) leaves",
    );
}

/// Rule 7b's answer (19 Dec): `cancelled`, and `more`: an order of the
/// sender's in the market lies beyond the last one the action judged. In
/// stage 1 every order may leave, so it judges 32 and `more` says a 33rd
/// was there: with exactly 32 it is false, with 33 true, and the call
/// after the last order is gone is refused. (No vector has exactly 32: the
/// figures are typed here.)
#[test]
fn cancel_all_says_how_many_and_whether_more_remain() {
    use ex_model::scenarios::{cancel_all, p, post, vec, BUY};
    for (orders, answers) in [
        (32, &[(32, false)][..]),
        (33, &[(32, true), (1, false)][..]),
        (65, &[(32, true), (32, true), (1, false)][..]),
    ] {
        let mut v = vec("typed", &["7b"], "typed").usual();
        for i in 0..orders {
            v = v.step("bob", post(1, BUY, 100, p(700 + i)));
        }
        for _ in 0..=answers.len() {
            v = v.step("bob", cancel_all(1));
        }
        let (_, v) = v.done();
        let v = ex_model::vector::write(&v, Faults::NONE).unwrap();
        let first = 1 + orders as usize;
        for (i, (cancelled, more)) in answers.iter().enumerate() {
            assert_eq!(
                result(&v, first + i),
                &serde_json::json!({ "cancelled": cancelled, "more": more }),
                "{orders} orders, call {}",
                i + 1
            );
        }
        assert_eq!(refused(&v, first + answers.len()), "nothing done");
    }
}

/// Plays steps `steps` of a vector file on `m` as they come, with whatever
/// fault `m` has, each one's state CHECKED: what the checker said after
/// each accepted step (nothing: it holds), or the refusal.
fn played(
    m: &mut Model,
    name: &str,
    steps: std::ops::RangeInclusive<usize>,
) -> Vec<Result<Result<(), String>, String>> {
    let v = file(name);
    steps
        .map(|i| {
            let step = &v["steps"][i];
            let act =
                ex_model::vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
            let time = step["time"].as_u64().unwrap() as u32;
            let (next, _) = m.step(time, step["sender"].as_str().unwrap(), &act)?;
            *m = next;
            Ok(check_state(m))
        })
        .collect()
}

/// RULE 8's LAST LINE (2026-12-19): each payment of an order is what it
/// earned since it was last paid, rounded down THEN. `claim-partial`: 13
/// and 14 atoms in one ask generation (27 shares). 10 atoms at 100.125 pay
/// ceil(1001.25) = 1,002; 17 more pay ceil(1702.125) = 1,703.
#[test]
fn an_order_is_paid_what_it_earned_since_it_was_last_paid() {
    let v = run("claim-partial");
    // bob, 13 of 27 shares of 1,002: 482.44.
    assert_eq!(
        transfers(&v, 5),
        vec![t("ex.ex.22.1", "ex.bob.16.0", 2, "482")]
    );
    // Again at once: he stands at the level's figure, and nothing was paid in since.
    assert_eq!(refused(&v, 6), "nothing done");
    // dave, never paid before, 14 of 27 shares of 1,002 + 1,703 = 2,705: 1,402.59.
    assert_eq!(
        transfers(&v, 8),
        vec![t("ex.ex.22.1", "ex.dave.16.0", 2, "1402")]
    );
    // bob, 13 of 27 shares of the 1,703 paid in since he was paid: 819.96. (Of all 2,705 it is 1,302.40:
    // the figure since he joined, less the 482, would be 820.) He is ALONE in the generation now, so he is
    // paid all that is left of its `due` (point 6, 3): 2,705 - 482 - 1,402 = 821, his 819 and the two atoms
    // the rounding left. Nothing goes to the pot.
    assert_eq!(
        transfers(&v, 9),
        vec![t("ex.ex.22.1", "ex.bob.16.0", 2, "821")]
    );
    assert_eq!(482 + 1402 + 821, 1002 + 1703);
    assert_eq!(row(&v, "ex.ex.22.1", 2), "0");

    // PLANTED: the order stays where it stood. Its next figure holds the fills it was paid for.
    let mut m = state("claim-partial", 5);
    m.faults = Faults::one(Fault::ClaimKeepsAcc0);
    let said = played(&mut m, "claim-partial", 5..=6);
    // bob's 482 and dave's 519.55 of a due of 520: more than is there.
    assert!(
        matches!(&said[0], Ok(Err(why)) if why.starts_with("I3")),
        "{said:?}"
    );
    // And the second claim, `nothing done` by the rule, is paid the 482 again.
    assert!(said[1].is_ok(), "{said:?}");
    assert_eq!(
        m.ledger.balance(&Address::spot("bob"), 2),
        state("claim-partial", 5)
            .ledger
            .balance(&Address::spot("bob"), 2)
            + 2 * 482
    );
}

/// THE PLAY OF 2026-12-19 (found by the stage 2 model; stage 1 actions
/// only), `claim-past-u64-ask`: an ask at the grid's top earns more than a
/// u64 holds, honestly, and is paid all the same. P = (1023, 54) =
/// 18,428,729,675,200,069,632 quote atoms a base atom; precisions 0 and 8.
#[test]
fn an_ask_that_earned_more_than_a_u64_since_it_joined_is_paid() {
    const P: u128 = 1023 << 54;
    assert_eq!(P, 18_428_729_675_200_069_632);
    let level = "ex.ex.19.4319478783";
    let v = run("claim-past-u64-ask");
    // 1: mallory's ask of 3 atoms rests: R 3, S 3.
    assert_eq!(transfers(&v, 1), vec![t("ex.mallory.16.0", level, 1, "3")]);
    // 2: bob buys 1,000,000: 999,999 from the pool, all but its last atom (N6), for 1,000,000 * 999,999,
    // and ONE atom at the level for P. The fee: 100 ppm of what is handed over for each leg, inside it:
    // ceil(q * 100 / 999,900), rounded up for each leg.
    let r = result(&v, 2);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
        [
            1_000_000,
            P + 999_999_000_000,
            1_843_057_273_247_332 + 100_009_901
        ]
    );
    // 3: all three shares are hers: P.
    assert_eq!(
        transfers(&v, 3),
        vec![t("ex.ex.22.1", "ex.mallory.16.0", 2, &P.to_string())]
    );
    // 4 to 6: her spot row to her wallet, her wallet to bob's, bob's wallet to his spot row: 2^40 + P each.
    assert_eq!((1u128 << 40) + P, 18_428_730_774_711_697_408);
    for i in 4..=6 {
        assert!(expect(&v, i)["refused"].is_null(), "step {i}");
        assert_eq!(
            v["steps"][i]["args"]["amount"], "18428730774711697408",
            "step {i}"
        );
    }
    // 7: a second ask of 1 atom joins the generation (R 2, S 3) with floor(1 * 3 / 2) = 1 share: R 3, S 4.
    let joined = &expect(&v, 7)["events"][0]["fields"];
    assert_eq!((num(&joined[5]), num(&joined[6])), (3, 4));
    // 8: the take is ACCEPTED: one atom more for P.
    let r = result(&v, 8);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"]), num(&r["fee"])],
        [1, P, 1_843_057_273_247_332]
    );
    // Since it joined, order 1 has earned P and 3 of 4 shares of P: no u64 holds it.
    assert!(P + 3 * (P / 4) > u64::MAX as u128);
    // The checker holds, and what each can claim is what it earned since it was paid (order 2: never).
    let m = state("claim-past-u64-ask", 9);
    check_state(&m).unwrap();
    assert_eq!(
        (m.order_figures(1), m.order_figures(2)),
        (
            Some((1, Some(13_821_547_256_400_052_224))),
            Some((0, Some(4_607_182_418_800_017_408)))
        )
    );
    assert_eq!(
        (3 * (P / 4), P / 4),
        (13_821_547_256_400_052_224, 4_607_182_418_800_017_408)
    );
    // 9, 10: both claims are paid.
    assert_eq!(
        transfers(&v, 9),
        vec![t(
            "ex.ex.22.1",
            "ex.mallory.16.0",
            2,
            "13821547256400052224"
        )]
    );
    assert_eq!(
        transfers(&v, 10),
        vec![t("ex.ex.22.1", "ex.mallory.16.0", 2, "4607182418800017408")]
    );
    // 11, 12: both cancels: of R = 2 with S = 4 order 1 has floor(3 * 2 / 4) = 1 resting; then order 2 is
    // alone with the atom that is left.
    assert_eq!(transfers(&v, 11), vec![t(level, "ex.mallory.16.0", 1, "1")]);
    assert_eq!(transfers(&v, 12), vec![t(level, "ex.mallory.16.0", 1, "1")]);
    // Nothing is left unclaimed, and she holds the second P.
    assert_eq!(row(&v, "ex.ex.22.1", 2), "0");
    assert_eq!(row(&v, "ex.mallory.16.0", 2), P.to_string());

    // PLANTED: the order stays where it stood when it is paid (the rule before 2026-12-19 in effect: the
    // figure since it joined). The take of step 8 is accepted all the same; after it the checker's line
    // is red and `claim` and `cancel` of order 1 are `overflow` for good.
    let mut m = state("claim-past-u64-ask", 3);
    m.faults = Faults::one(Fault::ClaimKeepsAcc0);
    let said = played(&mut m, "claim-past-u64-ask", 3..=8);
    assert!(said.iter().all(|s| s.is_ok()), "{said:?}");
    assert_eq!(said[5], Ok(Err("claimable does not fit".to_string())));
    for act in [Action::Claim { order: 1 }, Action::Cancel { order: 1 }] {
        assert_eq!(m.step(2000, "mallory", &act).unwrap_err(), "overflow");
    }
}

/// The same for a BID, whose proceeds are BASE (`claim-past-u64-bid`): a
/// bid for 2^64 - 1 base atoms at the grid's bottom, (512, -64), one quote
/// atom for 2^55 base atoms. No second order is needed.
#[test]
fn a_bid_that_earned_more_than_a_u64_since_it_joined_is_paid() {
    const D1: u128 = (1 << 63) + (1 << 55) - 1;
    const D2: u128 = (1 << 63) - 1;
    assert_eq!(
        (D1, D2),
        (9_259_400_833_873_739_775, 9_223_372_036_854_775_807)
    );
    let level = "ex.ex.19.4294967808";
    let v = run("claim-past-u64-bid");
    // 1: the bid rests ceil((2^64 - 1) / 2^55) = 512 quote atoms.
    assert_eq!(
        transfers(&v, 1),
        vec![t("ex.mallory.16.0", level, 2, "512")]
    );
    // 2: bob sells 10^12 - 1,000,000 through the pool (999,999 quote: on its kept product, 10^12, the
    // pool then holds 10^12 base atoms to its last quote atom, and no base more is handed to it) and D1
    // into the level for floor(D1 / 2^55) = 256 quote atoms.
    let r = result(&v, 2);
    assert_eq!(
        [num(&r["base"]), num(&r["quote"])],
        [1_000_000_000_000 - 1_000_000 + D1, 999_999 + 256]
    );
    assert_eq!(D1 >> 55, 256);
    let legs = transfers(&v, 2);
    assert!(
        legs.contains(&t(level, "ex.bob.16.0", 2, "256")),
        "{legs:?}"
    );
    assert!(
        legs.contains(&t("ex.bob.16.0", "ex.ex.22.1", 1, &D1.to_string())),
        "{legs:?}"
    );
    // 3: all of it is hers.
    assert_eq!(
        transfers(&v, 3),
        vec![t("ex.ex.22.1", "ex.mallory.16.0", 1, &D1.to_string())]
    );
    // 4 to 6: the base goes back to the seller by three transfers of Tokens.
    for i in 4..=6 {
        assert!(expect(&v, i)["refused"].is_null(), "step {i}");
        assert_eq!(v["steps"][i]["args"]["amount"], D1.to_string(), "step {i}");
    }
    // 7: the take is ACCEPTED: D2 more for floor(D2 / 2^55) = 255 quote atoms. One quote atom rests.
    let r = result(&v, 7);
    assert_eq!([num(&r["base"]), num(&r["quote"])], [D2, 255]);
    // Since it joined the order has earned D1 + D2 = 2^64 + 2^55 - 2 base: no u64 holds it.
    assert!(D1 + D2 > u64::MAX as u128);
    let m = state("claim-past-u64-bid", 8);
    check_state(&m).unwrap();
    assert_eq!(m.order_figures(1), Some((1, Some(D2 as u64))));
    // 8: it is paid what it earned since it was paid; 9: the cancel gives back the quote atom.
    assert_eq!(
        transfers(&v, 8),
        vec![t("ex.ex.22.1", "ex.mallory.16.0", 1, &D2.to_string())]
    );
    assert_eq!(transfers(&v, 9), vec![t(level, "ex.mallory.16.0", 2, "1")]);
    assert_eq!(row(&v, "ex.ex.22.1", 1), "0");
    // (She came with 2^40 of the base: a person must hold a token to take it to her wallet.)
    assert_eq!(
        row(&v, "ex.mallory.16.0", 1),
        ((1u128 << 40) + D2).to_string()
    );
    assert_eq!(
        row(&v, "ex.mallory.16.0", 2),
        ((1u128 << 40) - 512 + 1).to_string()
    );

    // PLANTED, as for the ask: the take of step 7 is accepted, the checker's line is red, and `claim` and
    // `cancel` of the order are `overflow` for good.
    let mut m = state("claim-past-u64-bid", 3);
    m.faults = Faults::one(Fault::ClaimKeepsAcc0);
    let said = played(&mut m, "claim-past-u64-bid", 3..=7);
    assert!(said.iter().all(|s| s.is_ok()), "{said:?}");
    assert_eq!(said[4], Ok(Err("claimable does not fit".to_string())));
    for act in [Action::Claim { order: 1 }, Action::Cancel { order: 1 }] {
        assert_eq!(m.step(2000, "mallory", &act).unwrap_err(), "overflow");
    }
}
