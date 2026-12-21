//! The arithmetic under the model, against typed figures and against
//! Rust's own u128 where the values fit: a fault in the wide integers
//! would otherwise be "agreed" between the model and its own vectors.

use ex_model::fault::{Fault, Faults};
use ex_model::math::*;
use ex_model::wide::{w, W};

const NONE: Faults = Faults::NONE;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A value of a random width, so small and large operands both occur.
    fn any(&mut self) -> u64 {
        let v = self.next();
        v >> (self.next() % 64)
    }
}

#[test]
fn wide_integers_agree_with_u128_where_it_fits() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..20_000 {
        let (a, b, c, d) = (rng.any(), rng.any(), rng.any(), rng.any().max(1));
        let (a8, b8, c8, d8) = (a as u128, b as u128, c as u128, d as u128);
        assert_eq!(w(a).mul(w(b)).to_u128(), Some(a8 * b8));
        assert_eq!(
            w(a).mul(w(b)).add(w(c)).to_u128(),
            a8.checked_mul(b8).and_then(|p| p.checked_add(c8))
        );
        let (q, r) = w(a).mul(w(b)).divrem(w(d));
        assert_eq!(
            (q.to_u128(), r.to_u128()),
            (Some(a8 * b8 / d8), Some(a8 * b8 % d8))
        );
        assert_eq!(
            w(a).mul(w(b)).div_ceil(w(d)).to_u128(),
            Some((a8 * b8).div_ceil(d8))
        );
        // Three factors need 192 bits: checked by dividing two of them back out.
        let p = w(a).mul(w(b)).mul(w(c));
        if b != 0 && c != 0 {
            let (q, r) = p.divrem(w(b).mul(w(c)));
            assert!(q == w(a) && r.is_zero());
            assert_eq!(p.add(w(c)).sub(w(c)), p);
        }
        let n = (rng.next() % 300) as u32;
        assert_eq!(p.shl(n).shr(n), p);
        assert_eq!(w(a).shl(n % 64).to_u128(), Some(a8 << (n % 64)));
        assert_eq!(
            w(a8 * b8).shr(n % 128).to_u128(),
            Some((a8 * b8) >> (n % 128))
        );
        assert_eq!(w(a).cmp(&w(b)), a.cmp(&b));
        assert_eq!(w(a).shl(200).cmp(&w(b).shl(200)), a.cmp(&b));
    }
    // Values no u128 holds.
    let big = w(1u64).shl(400).add(w(5u64));
    assert_eq!(big.bits(), 401);
    assert_eq!(big.to_u128(), None);
    let (q, r) = big.divrem(w(1u64).shl(100));
    assert!(q == w(1u64).shl(300) && r == w(5u64));
    assert!(big.div_ceil(w(1u64).shl(100)) == w(1u64).shl(300).add(w(1u64)));
    assert_eq!(
        w(u128::MAX).mul(w(u128::MAX)).divrem(w(u128::MAX)),
        (w(u128::MAX), W::ZERO)
    );
    assert_eq!(w(u64::MAX).to_u64(), Some(u64::MAX));
    assert_eq!(w(u64::MAX as u128 + 1).to_u64(), None);
}

/// N1: a price is m * 2^x with m of 10 bits (512..=1023); ranks follow the
/// prices' order.
#[test]
fn the_grid() {
    let p = |m, x| Price { m, x };
    assert!(p(512, 0).valid() && p(1023, 64).valid() && p(512, -64).valid());
    assert!(
        !p(511, 0).valid() && !p(1024, 0).valid() && !p(600, 65).valid() && !p(600, -65).valid()
    );
    assert_eq!(PRICES, 512 * 129);
    for i in [0, 1, 511, 512, 30_000, PRICES - 1] {
        assert_eq!(Price::at(i).index(), i);
        assert_eq!(Price::from_rank(Price::at(i).rank()), Price::at(i));
    }
    assert_eq!(
        (Price::at(0), Price::at(PRICES - 1)),
        (p(512, -64), p(1023, 64))
    );
    assert_eq!(Price::at(p(1023, -3).index() + 1), p(512, -2));
    assert!(p(1023, -3).rank() < p(512, -2).rank() && p(800, -3).rank() < p(801, -3).rank());
    // 100.125 = 801 / 8, as quote per base in atoms.
    assert_eq!(quote_floor(8, p(801, -3)), Some(801));
    assert_eq!(
        (quote_floor(1001, p(801, -3)), quote_ceil(1001, p(801, -3))),
        (Some(100_225), Some(100_226))
    );
    assert_eq!(
        (quote_floor(1000, p(801, -3)), quote_ceil(1000, p(801, -3))),
        (Some(100_125), Some(100_125))
    );
    assert_eq!(quote_ceil(u64::MAX, p(512, -9)), Some(u64::MAX));
    assert_eq!(quote_ceil(u64::MAX, p(513, -9)), None);
    assert_eq!(quote_floor(1, p(1023, 64)), None);
    assert_eq!(quote_floor(u64::MAX, p(512, -64)), Some(511));
}

/// N3: a typed price goes BACK to the grid: a buy down, a sell up.
#[test]
fn back_rounds_against_the_one_who_typed_it() {
    let r = |quote, base| Ratio { quote, base };
    let p = |m, x| Some(Price { m, x });
    assert_eq!(
        (back(BUY, r(801, 8), NONE), back(SELL, r(801, 8), NONE)),
        (p(801, -3), p(801, -3))
    );
    // 100.35 lies between 802/8 = 100.25 and 803/8 = 100.375.
    assert_eq!(
        (back(BUY, r(2007, 20), NONE), back(SELL, r(2007, 20), NONE)),
        (p(802, -3), p(803, -3))
    );
    // 100.3125 is the middle of the two: still down for a buy, up for a sell.
    assert_eq!(
        (back(BUY, r(1605, 16), NONE), back(SELL, r(1605, 16), NONE)),
        (p(802, -3), p(803, -3))
    );
    // Across a power of two: between 1023/8 and 512/4.
    assert_eq!(
        (
            back(BUY, r(127_999, 1000), NONE),
            back(SELL, r(127_999, 1000), NONE)
        ),
        (p(1023, -3), p(512, -2))
    );
    // One third: 0.33333... between 682/2048 and 683/2048.
    assert_eq!(
        (back(BUY, r(1, 3), NONE), back(SELL, r(1, 3), NONE)),
        (p(682, -11), p(683, -11))
    );
    // At the ends of what a Ratio can say.
    assert_eq!(back(BUY, r(u64::MAX, 1), NONE), p(1023, 54));
    assert_eq!(back(SELL, r(1, u64::MAX), NONE), p(512, -64));
    // 2^64 - 1 as a sell rests one step up, at 2^64; a buy under the
    // lowest price has no price to rest at.
    assert_eq!(back(SELL, r(u64::MAX, 1), NONE), p(512, 55));
    assert_eq!(back(BUY, r(1, u64::MAX), NONE), None);
    assert!(!r(0, 8).valid() && !r(8, 0).valid() && r(1, 1).valid());
    // `within`: a buy takes prices at or under its limit, a sell at or over.
    let at = Price { m: 802, x: -3 };
    assert!(within(BUY, at, r(2007, 20), NONE) && !within(SELL, at, r(2007, 20), NONE));
    assert!(within(BUY, at, r(802, 8), NONE) && within(SELL, at, r(802, 8), NONE));
    assert!(!within(BUY, at, r(801, 8), NONE) && within(SELL, at, r(801, 8), NONE));
    // The comparison is exact at any size (no division).
    let top = Price { m: 1023, x: 54 };
    assert!(within(BUY, top, r(u64::MAX, 1), NONE));
    assert!(!within(BUY, Price { m: 513, x: 55 }, r(u64::MAX, 1), NONE));
}

/// The fee is rounded up, and is at least one atom on anything.
#[test]
fn the_fee_rounds_up() {
    // The part of what is handed over, inside it: ceil(a * f / (10^6 - f)).
    let fee = |a, ppm| fee(a, ppm, Faults::NONE);
    assert_eq!(fee(62_480_414, 1000), 62_543);
    assert_eq!(fee(1_000_000, 1000), 1002);
    assert_eq!(fee(999_000, 1000), 1000);
    assert_eq!(fee(999_001, 1000), 1001);
    assert_eq!(fee(1, 1000), 1);
    assert_eq!(fee(1, 0), 0);
    assert_eq!(fee(0, 100_000), 0);
    assert_eq!(fee(9, 100_000), 1);
    assert_eq!(fee(10, 100_000), 2);
    assert_eq!(fee(u64::MAX, 100_000), 2_049_638_230_412_172_402);
    // The tested model's own two first takes (vectors/tested): a buy that
    // costs 150,150,151 and a sell of 1,000,000, at 0.1%.
    assert_eq!(fee(150_150_151, 1000), 150_301);
    // What is handed over, fee included, pays the fee's part of ITSELF.
    for (a, ppm) in [
        (1u64, 1u32),
        (999, 3000),
        (123_456_789, 2500),
        (1 << 62, 100_000),
    ] {
        let fe = fee(a, ppm) as u128;
        let handed = a as u128 + fe;
        assert!(fe * 1_000_000 >= handed * ppm as u128, "{a} {ppm}");
        assert!(
            (fe - 1) * 1_000_000 < (handed - 1) * ppm as u128,
            "{a} {ppm}"
        );
    }
}

/// The pool's two legs, priced from the product it keeps (point 6, 2): a
/// buyer pays ceil(k / (X - dx)) - Y, a seller receives
/// Y - min(ceil(k / (X + dx)), Y).
#[test]
fn the_pool_rounds_for_itself() {
    // The tested model's own first takes (vectors/tested): 1,000,000 base
    // bought from and sold to a pool of 1,000,000,000 : 150,000,000,000.
    let (x, y) = (1_000_000_000u64, 150_000_000_000u64);
    let k = x as u128 * y as u128;
    assert_eq!(buy_cost(x, y, k, 1_000_000, NONE), 150_150_151);
    assert_eq!(sell_proceeds(x, y, k, 1_000_000, NONE), 149_850_149);
    // By hand: 3 : 10, k = 30. One bought: ceil(30 / 2) - 10 = 5; one
    // sold: 10 - ceil(30 / 4) = 2.
    assert_eq!(buy_cost(3, 10, 30, 1, NONE), 5);
    assert_eq!(buy_cost(3, 10, 30, 2, NONE), 20);
    assert_eq!(sell_proceeds(3, 10, 30, 1, NONE), 2);
    assert_eq!(buy_cost(1000, 1000, 1_000_000, 999, NONE), 999_000);
    // THE ATOM A LEG ROUNDS IS GIVEN BACK BY THE NEXT. 3 : 10 after one
    // was sold stands at 4 : 8 (8 = ceil(30 / 4): the pool kept half an
    // atom's worth). Priced from the reserves as they stand the next atom
    // sold would be paid floor(8 / 5) = 1 and one bought would cost
    // ceil(8 / 3) = 3; from the kept product they are 8 - ceil(30 / 5) = 2
    // and ceil(30 / 3) - 8 = 2.
    assert_eq!(sell_proceeds(4, 8, 30, 1, NONE), 2);
    assert_eq!(buy_cost(4, 8, 30, 1, NONE), 2);
    // After any number of legs the quote is ceil(k / the base): a walk
    // there and back ends where one leg would.
    let (mut wx, mut wy) = (x, y);
    for (buy, dx) in [
        (true, 777_777u64),
        (false, 123_456),
        (true, 5),
        (false, 999_999),
        (true, 345_673),
    ] {
        if buy {
            wy += buy_cost(wx, wy, k, dx, NONE) as u64;
            wx -= dx;
        } else {
            wy -= sell_proceeds(wx, wy, k, dx, NONE);
            wx += dx;
        }
        assert_eq!(wy as u128, k.div_ceil(wx as u128));
        assert!(wx as u128 * wy as u128 >= k);
    }
    assert_eq!((wx, wy), (x, y), "back where it started, to the atom");
    // A leg never costs less than nothing, and a sell is never paid more
    // than the pool holds over its last atom.
    // 1,000 : 1 after one atom was sold for nothing stands at 1,001 : 1,
    // and the pool holds more than k asks. By the formula the next atom
    // bought would cost ceil(1000 / 1000) - 1 = 0: a buy costs at least
    // one atom, whatever it buys.
    assert_eq!(sell_proceeds(1000, 1, 1000, 1, NONE), 0);
    assert_eq!(buy_cost(1001, 1, 1000, 1, NONE), 1);
    assert_eq!(buy_cost(1001, 1, 1000, 0, NONE), 0);
    assert_eq!(buy_cost(1001, 1, 1000, 501, NONE), 1);
    assert_eq!(buy_cost(1001, 1, 1000, 502, NONE), 2);
    // Larger than any u64 quote: the cost is still exact.
    let top = u64::MAX as u128 * u64::MAX as u128;
    assert_eq!(
        buy_cost(u64::MAX, u64::MAX, top, u64::MAX - 1, NONE),
        top - u64::MAX as u128
    );
    assert_eq!(
        sell_proceeds(u64::MAX, u64::MAX, top, u64::MAX, NONE),
        u64::MAX / 2
    );
    assert_eq!((mul_div_ceil(7, 3, 2), mul_div_floor(7, 3, 2)), (11, 10));
    assert_eq!(
        mul_div_floor(u64::MAX, u64::MAX, 1),
        u64::MAX as u128 * u64::MAX as u128
    );
}

/// Shares of a level (TS 6, A4, A5) and what an order may claim.
#[test]
fn level_shares() {
    // 50,000 joining R = 150,000, S = 450,000.
    assert_eq!(shares_for(50_000, 150_000, 450_000, NONE), Some(150_000));
    assert_eq!(shares_for(1, 3, 2, NONE), Some(0));
    // 2^62 * 2^77 / 2^48 = 2^91: the product needs 139 bits.
    assert_eq!(shares_for(1 << 62, 1 << 48, 1 << 77, NONE), Some(1 << 91));
    assert_eq!(remaining(150_000, 200_000, 600_000), 50_000);
    assert_eq!(remaining(1, 2, 3), 0);
    // 20,025,000 paid to 300,000 shares, in 2^-64 a share, rounded down.
    let step = acc_step(20_025_000, 300_000);
    assert_eq!(step, 1_231_320_166_920_112_570_368);
    assert_eq!(step, (20_025_000u128 << 64) / 300_000);
    // 66.75 a share exactly: nothing is lost here.
    assert_eq!(earned(300_000, step, 0), Some(20_025_000));
    assert_eq!(earned(100_000, step, 0), Some(6_675_000));
    // 100 paid to 3 shares: each share's claim is rounded down.
    let third = acc_step(100, 3);
    assert_eq!(
        (
            earned(1, third, 0),
            earned(2, third, 0),
            earned(3, third, 0)
        ),
        (Some(33), Some(66), Some(99))
    );
    assert_eq!(earned(150_000, step, step), Some(0));
    assert_eq!(earned(u128::MAX, u128::MAX, 0), None);
}

/// N5: the least order is a grid position's worth, by the token's precision.
#[test]
fn the_minimum_order() {
    let p = Price { m: 801, x: -3 };
    assert!(too_small(12, p, 4, NONE) && !too_small(13, p, 4, NONE));
    assert_eq!(min_base(p, 4), 13);
    assert_eq!(largest(1000, |v| v * v <= 5000), 70);
    assert_eq!(largest(1000, |_| false), 0);
    assert_eq!(largest(1000, |_| true), 1000);
    assert_eq!(largest(u64::MAX, |v| v <= u64::MAX - 3), u64::MAX - 3);
}

/// Is `m * 2^x <= quote / base`? Exact, in u128 (the operands fit for
/// every `Px` the floor can give: see the bounds in `Px::floor`).
fn px_not_above(m: u128, x: i8, quote: u64, base: u64) -> bool {
    if x >= 0 {
        (m << x) * base as u128 <= quote as u128
    } else {
        let k = -(x as i32) as u32;
        // quote * 2^k may pass 128 bits only when the price is far above m * 2^x.
        match (quote as u128).checked_shl(k) {
            Some(q) if q >> k == quote as u128 => m * base as u128 <= q,
            _ => true,
        }
    }
}

/// List 14, typed by hand: the printed price `m * 2^x`, `2^31 <= m < 2^32`.
#[test]
fn the_printed_price_by_hand() {
    let px = |q: u64, b: u64| Px::floor(q, b).unwrap();
    // 1 = 2^31 * 2^-31; 1.5 = 3 * 2^30 * 2^-31; 2 = 2^31 * 2^-30.
    assert_eq!(
        px(1, 1),
        Px {
            m: 2_147_483_648,
            x: -31
        }
    );
    assert_eq!(
        px(3, 2),
        Px {
            m: 3_221_225_472,
            x: -31
        }
    );
    assert_eq!(
        px(2, 1),
        Px {
            m: 2_147_483_648,
            x: -30
        }
    );
    // The same price from any reserves is the same bytes.
    assert_eq!(px(713_000_000, 713_000_000), px(1, 1));
    assert_eq!(
        px(3_000_000_000_000_000_000, 2_000_000_000_000_000_000),
        px(3, 2)
    );
    // 1/3 = 0.0101..b: floor(2^33 / 3) = 2,863,311,530 (.67 cut off).
    assert_eq!(
        px(1, 3),
        Px {
            m: 2_863_311_530,
            x: -33
        }
    );
    // 1.05 is no binary fraction: 1.05 * 2^31 = 2,254,857,830.4, taken down.
    assert_eq!(
        px(105, 100),
        Px {
            m: 2_254_857_830,
            x: -31
        }
    );
    // One atom over or under 1 on a pool of 713,000,000: under 2^-31 is not
    // seen, 3 parts in 713,000,000 (9 steps of 2^-31) are.
    assert_eq!(
        px(713_000_002, 712_999_999),
        Px {
            m: 2_147_483_657,
            x: -31
        }
    );
    assert_eq!(px(u64::MAX, u64::MAX - 1), px(1, 1));
    // The extremes of u64 reserves: just under 2^64, and just over 2^-64.
    assert_eq!(
        px(u64::MAX, 1),
        Px {
            m: 4_294_967_295,
            x: 32
        }
    );
    assert_eq!(
        px(1, u64::MAX),
        Px {
            m: 2_147_483_648,
            x: -95
        }
    );
    assert_eq!(
        px(1, 1 << 63),
        Px {
            m: 2_147_483_648,
            x: -94
        }
    );
    // Those are pools there may be (N6: one atom is the least of a reserve).
    // Anywhere between, the price printed is the largest not above the ratio.
    let got = px(2048, 100_000_000);
    assert!(
        px_not_above(got.m as u128, got.x, 2048, 100_000_000)
            && !px_not_above(got.m as u128 + 1, got.x, 2048, 100_000_000)
    );
    assert_eq!(Px::floor(0, 5), None);
    assert_eq!(Px::floor(5, 0), None);
}

/// N6: one atom of each token is the least a pool holds, and no rule keeps
/// more. The last atom of the base is not for sale; a sell is paid under
/// all the quote there is, whatever is sold; nothing else bounds a leg.
#[test]
fn the_least_pool() {
    let any_buy = [Bound::Ratio(Ratio {
        quote: u64::MAX,
        base: 1,
    })];
    let any_sell = [Bound::Ratio(Ratio {
        quote: 1,
        base: u64::MAX,
    })];
    // A buy of all there is takes all but one atom, down from any size.
    for (x, y) in [
        (2u64, 1u64),
        (5, 7),
        (2048, 2048),
        (10_000, 3),
        (1 << 40, 5),
    ] {
        let k = x as u128 * y as u128;
        assert_eq!(
            buy_pool_leg(x, y, k, u64::MAX, &any_buy, NONE, |_, _| true),
            x - 1,
            "a buy of all of {x} : {y}"
        );
        // That leg leaves the whole product in the quote: k : 1.
        assert_eq!(y as u128 + buy_cost(x, y, k, x - 1, NONE), k, "{x} : {y}");
    }
    // The last atom has no price: nothing is bought from a pool of one.
    assert_eq!(
        buy_pool_leg(1, 1 << 40, 1 << 40, u64::MAX, &any_buy, NONE, |_, _| true),
        0
    );
    let top = Price { m: M_MAX, x: X_MAX };
    assert!(!bid_crosses_pool(1, 1, top, NONE));
    // Two atoms at 2 : 1, k = 2: the limit of a bid at 2 is
    // isqrt(floor(2 / 2)) + 1 = 2, the reserve is not above it: it rests.
    // A bid at 4 has the limit isqrt(0) + 1 = 1: one atom is bought first.
    assert!(!bid_crosses_pool(2, 2, Price { m: 512, x: -8 }, NONE));
    assert!(bid_crosses_pool(2, 2, Price { m: 512, x: -7 }, NONE));
    // A sell's pool leg ends where the pool is down to its last quote atom
    // (the tested model's limit of 1 where no order rests): the base reserve
    // goes up to k and no further, for all the quote but one atom. One base
    // atom less leaves a second quote atom; one more would buy nothing more.
    for (x, y) in [(1u64, 2u64), (5, 7), (3, 2048), (2048, 1 << 40)] {
        let k = x as u128 * y as u128;
        let dx = sell_pool_leg(x, y, k, u64::MAX, &any_sell, NONE, |_, _| true);
        assert_eq!(dx as u128, k - x as u128, "all {x} : {y} pays for");
        assert_eq!(sell_proceeds(x, y, k, dx, NONE), y - 1, "{x} : {y}");
        assert_eq!(sell_proceeds(x, y, k, dx - 1, NONE), y - 2, "{x} : {y}");
        assert_eq!(sell_proceeds(x, y, k, dx + 1, NONE), y - 1, "{x} : {y}");
    }
    // A pool at its last quote atom buys nothing: there is no leg.
    assert_eq!(
        sell_pool_leg(1, 1, 1, u64::MAX, &any_sell, NONE, |_, _| true),
        0
    );
    assert_eq!(sell_last_room(4096, 1, 4096, NONE), 0);
    // 500 : 3 that keeps 1,000 holds more than its product asks: the room
    // is still up to the reserve k, and 3 - ceil(1000 / 1000) = 2 is paid.
    assert_eq!(sell_last_room(500, 3, 1000, NONE), 500);
    assert_eq!(sell_proceeds(500, 3, 1000, 500, NONE), 2);
    // A product past any amount there is: the amount is the bound.
    assert_eq!(
        sell_last_room(1, u64::MAX, u64::MAX as u128, NONE),
        u64::MAX - 1
    );
    assert_eq!(
        sell_last_room(7, u64::MAX, 7 * u64::MAX as u128, NONE),
        u64::MAX
    );
}

/// The hand-over (point 6, 4): where a pool leg ends before an order, on
/// the kept product. The figures are the tested model's own (its `v_lim`;
/// vectors/tested): the first pool, an ask at 150.25 and a bid at 149.75.
#[test]
fn the_hand_over() {
    assert_eq!(
        [
            0u128,
            1,
            2,
            3,
            4,
            15,
            16,
            17,
            (1 << 64) - 1,
            1 << 64,
            u128::MAX
        ]
        .map(isqrt),
        [0, 1, 1, 1, 2, 3, 4, 4, u32::MAX as u64, 1 << 32, u64::MAX]
    );
    for v in [
        99u128,
        100,
        101,
        (1 << 100) - 1,
        1 << 100,
        3 << 101,
        149_999_999_999_999_999_999,
    ] {
        let r = isqrt(v) as u128;
        assert!(r * r <= v && (r + 1) * (r + 1) > v, "isqrt({v})");
    }
    let (x, y) = (1_000_000_000u64, 150_000_000_000u64);
    let k = x as u128 * y as u128;
    let ask = Price { m: 601, x: -2 };
    let bid = Price { m: 599, x: -2 };
    // An ask at 150.25: the base reserve's limit is isqrt(floor(k / 150.25)) + 1.
    assert_eq!(base_limit(k, ask), Some(999_167_707));
    assert_eq!(buy_room(x, k, ask, NONE), 832_293);
    // A bid at 149.75: the quote reserve's limit is isqrt(floor(k * 149.75)) + 1,
    // and the leg hands in base up to the reserve ceil(k / limit).
    assert_eq!(quote_limit(k, bid), Some(149_874_947_874));
    assert_eq!(sell_room(x, y, k, bid, NONE), 834_377);
    let none: [Bound; 0] = [];
    let before_ask = [Bound::Price(ask)];
    let before_bid = [Bound::Price(bid)];
    assert_eq!(
        buy_pool_leg(x, y, k, u64::MAX, &before_ask, NONE, |_, _| true),
        832_293
    );
    assert_eq!(buy_cost(x, y, k, 832_293, NONE), 124_947_944);
    assert_eq!(
        sell_pool_leg(x, y, k, u64::MAX, &before_bid, NONE, |_, _| true),
        834_377
    );
    assert_eq!(sell_proceeds(x, y, k, 834_377, NONE), 125_052_209);
    // At the hand-over the level comes first: no further leg, either way,
    // and an order at that price no longer crosses the pool.
    let bx = x - 832_293;
    assert_eq!(buy_room(bx, k, ask, NONE), 0);
    assert!(!bid_crosses_pool(bx, k, ask, NONE));
    assert!(bid_crosses_pool(bx + 1, k, ask, NONE));
    let (sx, sy) = (x + 834_377, y - 125_052_209);
    assert_eq!(sell_room(sx, sy, k, bid, NONE), 0);
    assert!(!ask_crosses_pool(sx, sy, k, bid, NONE));
    assert!(ask_crosses_pool(x, y, k, bid, NONE));
    // A leg the order's own size ends is not the hand-over's business.
    assert_eq!(buy_pool_leg(x, y, k, 5, &before_ask, NONE, |_, _| true), 5);
    assert_eq!(sell_pool_leg(x, y, k, 7, &none, NONE, |_, _| true), 7);
    // A price so far off that its limit is over every reserve: no leg.
    let far = Price { m: M_MIN, x: X_MIN };
    assert_eq!(buy_room(u64::MAX, u128::MAX, far, NONE), 0);
    let top = Price { m: M_MAX, x: X_MAX };
    assert_eq!(sell_room(1, u64::MAX, u128::MAX, top, NONE), 0);
}

/// Rule 6's question of a REMAINDER (TS A2's words): on the reserves as they
/// stand, would the take make a pool leg within the price. The figures are
/// the three pools of vectors/rest-pool-at-limit where each take ended,
/// typed. Each answer is shown with the planted fault that turns it round.
#[test]
fn a_pool_leg_within_a_price() {
    let by_now = Faults::one(Fault::LegWithinByPriceNow);
    let never = Faults::one(Fault::LegWithinNever);
    let off = Faults::one(Fault::HandOverOff);
    let k = 100_000_000_000_000_000_000u128;

    // 1,000,000,000 : 100,000,000,000 after a sell of 2,509,414 down to 99.5.
    let ask = Price { m: 796, x: -3 };
    let (x, y) = (1_002_509_414u64, 99_749_686_740u64);
    // The pool stands at 99.50000005. One atom more is paid 99 and leaves
    // 1,002,509,415 : 99,749,686,641 = 99.4999998: under 99.5. No leg.
    assert_eq!(sell_proceeds(x, y, k, 1, NONE), 99);
    let up = Faults::one(Fault::PoolSellRoundsUp);
    assert_eq!(sell_proceeds(x, y, k, 1, up), 100);
    assert!(!sell_leg_within(x, y, k, ask, NONE));
    assert!(sell_leg_within(x, y, k, ask, by_now));
    // One atom earlier that atom was within (it was paid 100 and sold).
    assert!(sell_leg_within(x - 1, y + 100, k, ask, NONE));
    assert!(!sell_leg_within(x - 1, y + 100, k, ask, never));
    // The hand-over's test still has room for it: its limit of the quote
    // reserve is isqrt(floor(k * 99.5)) + 1 = 99,749,686,717, the reserve is
    // 23 over it, and the base reserve it hands in up to is
    // ceil(k / 99,749,686,717) = 1,002,509,415: one atom.
    assert_eq!(sell_room(x, y, k, ask, NONE), 1);
    assert_eq!(sell_room(x, y, k, ask, off), 2);

    // 100,000,000,000 : 1,000,000,000 after a buy of 352,135,126 up to
    // 660 / 65,536 = 0.01007080078125.
    let bid = Price { m: 660, x: -16 };
    let (x, y) = (99_647_864_874u64, 1_003_533_795u64);
    // The pool stands at 0.010070800777. One atom more costs one quote atom
    // and leaves 99,647,864,873 : 1,003,533,796 = 0.010070800787: over the
    // limit. No leg.
    assert!(!buy_leg_within(x, y, k, bid, NONE));
    assert!(buy_leg_within(x, y, k, bid, by_now));
    // One quote atom earlier, at 99,647,864,975 : 1,003,533,794, there was.
    assert!(buy_leg_within(99_647_864_975, 1_003_533_794, k, bid, NONE));
    assert!(!buy_leg_within(
        99_647_864_975,
        1_003_533_794,
        k,
        bid,
        never
    ));
    // The hand-over's limit of the base reserve is isqrt(floor(k / price)) + 1
    // = 99,647,864,853: the reserve is 21 over it, room by that test.
    assert_eq!(buy_room(x, k, bid, NONE), 21);
    assert_eq!(buy_room(x, k, bid, off), 22);

    // 65,536,000 : 660,002 as it was made, a hair above 660 / 65,536: the
    // limit would let 99 base atoms in (660,002 * 65,536 = 43,253,891,072
    // against 65,536,099 * 660 = 43,253,825,340), and the pool pays nothing
    // for them: its first quote atom is paid where the base reserve reaches
    // ceil(k / 660,001) = 65,536,100, for 100 atoms, and that leaves
    // 660,001 * 65,536 = 43,253,825,536 under 65,536,100 * 660 =
    // 43,253,826,000. The take makes no leg; one atom alone says it would.
    let (x, y) = (65_536_000u64, 660_002u64);
    let k = x as u128 * y as u128;
    assert_eq!(sell_proceeds(x, y, k, 99, NONE), 0);
    assert_eq!(sell_proceeds(x, y, k, 99, up), 1);
    let one_atom = Faults::one(Fault::SellLegWithinOneAtom);
    assert_eq!(least_paid_sale(x, y, k, NONE), Some(100));
    assert_eq!(least_paid_sale(x, y, k, one_atom), Some(1));
    assert!(!sell_leg_within(x, y, k, bid, NONE));
    assert!(sell_leg_within(x, y, k, bid, one_atom));
    // The hand-over's room is those 100 atoms.
    assert_eq!(sell_room(x, y, k, bid, NONE), 100);
    assert_eq!(sell_room(x, y, k, bid, off), 101);
    // One quote atom more in the pool and the 100 atoms are within: a leg.
    assert!(sell_leg_within(x, y + 1, k + x as u128, bid, NONE));
    assert!(!sell_leg_within(x, y + 1, k + x as u128, bid, never));
    // A pool that holds more than its product asks pays for the first atom:
    // 500 : 3 that keeps 1,000 gives 3 - ceil(1000 / 501) = 1 and stands at
    // 2 / 501 = 0.003992 after it, under 524 / 131,072 = 0.003998. (With no
    // atom sold it would be judged at 2 / 500 = 0.004, over it.)
    let low = Price { m: 524, x: -17 };
    assert!(!sell_leg_within(500, 3, 1000, low, NONE));
    assert!(sell_leg_within(500, 3, 1000, low, by_now));
    // Nothing is paid from the last quote atom, and no reserve passes a u64.
    assert_eq!(least_paid_sale(4096, 1, 4096, NONE), None);
    assert_eq!(least_paid_sale(4096, 1, 4096, one_atom), Some(1));
    let most = u64::MAX as u128 * 2;
    assert_eq!(least_paid_sale(u64::MAX, 2, most, NONE), None);
    assert_eq!(least_paid_sale(u64::MAX, 2, most, one_atom), Some(1));

    // The two tests the other way round: 2 : 1 that keeps 2, a bid at 2. One
    // atom costs ceil(2 / 1) - 1 = 1 and leaves 1 : 2, exactly 2: within.
    // The hand-over has no room there (`the_least_pool`). Post only asks
    // this alone and is refused (`place-least-pool`, step 3); rule 6 rests
    // a remainder unless BOTH say the pool is met.
    let two = Price { m: 512, x: -8 };
    assert!(buy_leg_within(2, 1, 2, two, NONE));
    assert!(!buy_leg_within(2, 1, 2, two, never));
    // The pool's last base atom is not for sale (N6) at any price.
    let top = Price { m: M_MAX, x: X_MAX };
    assert!(!buy_leg_within(1, 1, 1, top, NONE));
    assert!(buy_leg_within(
        1,
        1,
        1,
        top,
        Faults::one(Fault::LegWithinLastAtom)
    ));
}

/// A grid price is exact in the printed form, and a pool that stands
/// exactly on a grid price prints the very bytes of that grid price: the
/// floor never puts `last` a step under a level it has reached.
#[test]
fn a_grid_price_prints_exactly() {
    // 100.125 = 801 / 8: 801 * 2^22 = 3,359,637,504, exponent -3 - 22.
    let g = Px::of_grid(Price { m: 801, x: -3 });
    assert_eq!(
        g,
        Px {
            m: 3_359_637_504,
            x: -25
        }
    );
    assert_eq!(Px::of_pool(8, 801), g);
    assert_eq!(Px::of_pool(800_000_000, 80_100_000_000), g);
    // One quote atom short of it is under it, one over is not under it.
    assert!(Px::of_pool(800_000_000, 80_099_999_999) < g);
    assert!(Px::of_pool(800_000_000, 80_100_000_001) >= g);
    // The ends of the grid, and with them the exponents a grid price needs.
    assert_eq!(
        Px::of_grid(Price { m: M_MIN, x: X_MIN }),
        Px {
            m: 2_147_483_648,
            x: -86
        }
    );
    assert_eq!(
        Px::of_grid(Price { m: M_MAX, x: X_MAX }),
        Px {
            m: 4_290_772_992,
            x: 42
        }
    );
    // Every grid price whose value a u64 pool can stand on: the pool on it
    // prints it.
    for x in -40i8..=40 {
        for m in [M_MIN, 513, 801, 1000, M_MAX] {
            let (q, b) = if x >= 0 {
                ((m as u64) << x, 1u64)
            } else {
                (m as u64, 1u64 << -x)
            };
            assert_eq!(Px::of_pool(b, q), Px::of_grid(Price { m, x }), "{m} {x}");
        }
    }
}

/// The floor against u128 over random reserves of every width: normalised,
/// not above the price, and one step more is above it. The order of two
/// printed prices is the order of the prices.
#[test]
fn the_printed_price_is_the_floor() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let mut seen = (i8::MAX, i8::MIN);
    for _ in 0..200_000 {
        let (q, b) = (r.any().max(1), r.any().max(1));
        let p = Px::floor(q, b).unwrap();
        assert!(p.m >= 1 << 31, "{q} {b}");
        assert!(px_not_above(p.m as u128, p.x, q, b), "{q} {b} {p:?}");
        assert!(!px_not_above(p.m as u128 + 1, p.x, q, b), "{q} {b} {p:?}");
        seen = (seen.0.min(p.x), seen.1.max(p.x));
        let (q2, b2) = (r.any().max(1), r.any().max(1));
        let p2 = Px::floor(q2, b2).unwrap();
        // q/b < q2/b2 implies p <= p2; p < p2 implies q/b < q2/b2.
        let less = (q as u128) * (b2 as u128) < (q2 as u128) * (b as u128);
        if less {
            assert!(p <= p2, "{q} {b} {q2} {b2}");
        }
        if p < p2 {
            assert!(less, "{q} {b} {q2} {b2}");
        }
    }
    assert!(seen.0 >= -95 && seen.1 <= 32, "{seen:?}");
}
