//! The arithmetic under the model, against typed figures and against
//! Rust's own u128 where the values fit: a fault in the wide integers
//! would otherwise be "agreed" between the model and its own vectors.

use ex_model::fault::Faults;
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
        assert_eq!(w(a).mul(w(b)).add(w(c)).to_u128(), a8.checked_mul(b8).and_then(|p| p.checked_add(c8)));
        let (q, r) = w(a).mul(w(b)).divrem(w(d));
        assert_eq!((q.to_u128(), r.to_u128()), (Some(a8 * b8 / d8), Some(a8 * b8 % d8)));
        assert_eq!(w(a).mul(w(b)).div_ceil(w(d)).to_u128(), Some((a8 * b8).div_ceil(d8)));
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
        assert_eq!(w(a8 * b8).shr(n % 128).to_u128(), Some((a8 * b8) >> (n % 128)));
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
    assert_eq!(w(u128::MAX).mul(w(u128::MAX)).divrem(w(u128::MAX)), (w(u128::MAX), W::ZERO));
    assert_eq!(w(u64::MAX).to_u64(), Some(u64::MAX));
    assert_eq!(w(u64::MAX as u128 + 1).to_u64(), None);
}

/// N1: a price is m * 2^x with m of 10 bits (512..=1023); ranks follow the
/// prices' order.
#[test]
fn the_grid() {
    let p = |m, x| Price { m, x };
    assert!(p(512, 0).valid() && p(1023, 64).valid() && p(512, -64).valid());
    assert!(!p(511, 0).valid() && !p(1024, 0).valid() && !p(600, 65).valid() && !p(600, -65).valid());
    assert_eq!(PRICES, 512 * 129);
    for i in [0, 1, 511, 512, 30_000, PRICES - 1] {
        assert_eq!(Price::at(i).index(), i);
        assert_eq!(Price::from_rank(Price::at(i).rank()), Price::at(i));
    }
    assert_eq!((Price::at(0), Price::at(PRICES - 1)), (p(512, -64), p(1023, 64)));
    assert_eq!(Price::at(p(1023, -3).index() + 1), p(512, -2));
    assert!(p(1023, -3).rank() < p(512, -2).rank() && p(800, -3).rank() < p(801, -3).rank());
    // 100.125 = 801 / 8, as quote per base in atoms.
    assert_eq!(quote_floor(8, p(801, -3)), Some(801));
    assert_eq!((quote_floor(1001, p(801, -3)), quote_ceil(1001, p(801, -3))), (Some(100_225), Some(100_226)));
    assert_eq!((quote_floor(1000, p(801, -3)), quote_ceil(1000, p(801, -3))), (Some(100_125), Some(100_125)));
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
    assert_eq!((back(BUY, r(801, 8), NONE), back(SELL, r(801, 8), NONE)), (p(801, -3), p(801, -3)));
    // 100.35 lies between 802/8 = 100.25 and 803/8 = 100.375.
    assert_eq!((back(BUY, r(2007, 20), NONE), back(SELL, r(2007, 20), NONE)), (p(802, -3), p(803, -3)));
    // 100.3125 is the middle of the two: still down for a buy, up for a sell.
    assert_eq!((back(BUY, r(1605, 16), NONE), back(SELL, r(1605, 16), NONE)), (p(802, -3), p(803, -3)));
    // Across a power of two: between 1023/8 and 512/4.
    assert_eq!((back(BUY, r(127_999, 1000), NONE), back(SELL, r(127_999, 1000), NONE)), (p(1023, -3), p(512, -2)));
    // One third: 0.33333... between 682/2048 and 683/2048.
    assert_eq!((back(BUY, r(1, 3), NONE), back(SELL, r(1, 3), NONE)), (p(682, -11), p(683, -11)));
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
    assert_eq!(fee(62_480_414, 1000), 62_481);
    assert_eq!(fee(1_000_000, 1000), 1000);
    assert_eq!(fee(1_000_001, 1000), 1001);
    assert_eq!(fee(1, 1000), 1);
    assert_eq!(fee(1, 0), 0);
    assert_eq!(fee(0, 100_000), 0);
    assert_eq!(fee(u64::MAX, 100_000), 1_844_674_407_370_955_162);
}

/// The pool's two legs (TS 3): a buyer pays ceil(Y dx / (X - dx)), a seller
/// receives floor(Y dx / (X + dx)).
#[test]
fn the_pool_rounds_for_itself() {
    assert_eq!(buy_cost(1_000_000_000, 100_000_000_000, 624_414, NONE), 62_480_414);
    assert_eq!(sell_proceeds(1_000_000_000, 100_000_000_000, 624_414, NONE), 62_402_435);
    assert_eq!(buy_cost(3, 10, 1, NONE), 5);
    assert_eq!(sell_proceeds(3, 10, 1, NONE), 2);
    assert_eq!(buy_cost(1000, 1000, 999, NONE), 999_000);
    // Larger than any u64 quote: the cost is still exact.
    assert_eq!(buy_cost(u64::MAX, u64::MAX, u64::MAX - 1, NONE), u64::MAX as u128 * (u64::MAX as u128 - 1));
    assert_eq!(sell_proceeds(u64::MAX, u64::MAX, u64::MAX, NONE), u64::MAX / 2);
    assert_eq!((mul_div_ceil(7, 3, 2), mul_div_floor(7, 3, 2)), (11, 10));
    assert_eq!(mul_div_floor(u64::MAX, u64::MAX, 1), u64::MAX as u128 * u64::MAX as u128);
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
    assert_eq!((earned(1, third, 0), earned(2, third, 0), earned(3, third, 0)), (Some(33), Some(66), Some(99)));
    assert_eq!(earned(150_000, step, step), Some(0));
    assert_eq!(earned(u128::MAX, u128::MAX, 0), None);
}

/// N5: the least order is a grid position's worth, by the token's precision.
#[test]
fn the_minimum_order() {
    let p = Price { m: 801, x: -3 };
    assert!(too_small(12, p, 4, NONE) && !too_small(13, p, 4, NONE));
    assert_eq!(min_base(p, 4), 13);
    assert_eq!(MIN_Y, 2048);
    assert_eq!(min_x(4), 10_000);
    assert_eq!(min_x(0), 2048);
    assert_eq!(largest(1000, |v| v * v <= 5000), 70);
    assert_eq!(largest(1000, |_| false), 0);
    assert_eq!(largest(1000, |_| true), 1000);
    assert_eq!(largest(u64::MAX, |v| v <= u64::MAX - 3), u64::MAX - 3);
}
