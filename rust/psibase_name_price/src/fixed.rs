//! Numbers with a fraction, kept as whole numbers: a value times 2^32
//! ("Q32"). Logarithms and powers of two on them, by whole-number
//! arithmetic alone, so every build gives the same answer to the last bit.

/// One, in Q32.
pub const ONE: u64 = 1 << 32;

/// `log2(value)` in Q32, to within 2^-30. `value` is a whole number, 1 or
/// more (0 is answered as 1 is: 0).
pub const fn log2(value: u64) -> u64 {
    if value <= 1 {
        return 0;
    }
    let whole = 63 - value.leading_zeros() as u64;
    // value / 2^whole, a number from 1 to 2, times 2^63.
    let mut x = (value as u128) << (63 - whole);
    let mut fraction = 0u64;
    let mut i = 0;
    while i < 32 {
        // Squaring doubles the logarithm: its next bit is whether the square passed 2.
        x = (x * x) >> 63;
        fraction <<= 1;
        if x >= 1 << 64 {
            fraction |= 1;
            x >>= 1;
        }
        i += 1;
    }
    (whole << 32) | fraction
}

/// The square root of a whole number, rounded down.
const fn root(n: u128) -> u128 {
    let mut left = n;
    let mut out = 0u128;
    let mut bit = 1u128 << 126;
    while bit > left {
        bit >>= 2;
    }
    while bit != 0 {
        if left >= out + bit {
            left -= out + bit;
            out = (out >> 1) + bit;
        } else {
            out >>= 1;
        }
        bit >>= 2;
    }
    out
}

/// `ROOTS[i]` is 2 to the power 2^-(i+1), times 2^60: the square root of
/// 2, its square root, and so on.
const ROOTS: [u64; 32] = {
    let mut out = [0; 32];
    let mut value = 2u128 << 60;
    let mut i = 0;
    while i < 32 {
        value = root(value << 60);
        out[i] = value as u64;
        i += 1;
    }
    out
};

/// 2 to the power `fraction / 2^32` (a power from 0 up to 1), times 2^60.
const fn exp2_fraction(fraction: u32) -> u128 {
    let mut out = 1u128 << 60;
    let mut i = 0;
    while i < 32 {
        if fraction & (1 << (31 - i)) != 0 {
            out = (out * ROOTS[i] as u128) >> 60;
        }
        i += 1;
    }
    out
}

/// A number kept as `mantissa / 2^60 * 2^exponent`, the mantissa from
/// 2^60 up to 2^61: room for a price's rise or fall of any size.
#[derive(Clone, Copy)]
struct Float {
    mantissa: u128,
    exponent: i64,
}

/// `mantissa / 2^60 * 2^exponent` with the mantissa brought into its
/// range. The mantissa is not 0.
const fn float(mut mantissa: u128, mut exponent: i64) -> Float {
    while mantissa >= 2 << 60 {
        mantissa >>= 1;
        exponent = exponent.saturating_add(1);
    }
    while mantissa < 1 << 60 {
        mantissa <<= 1;
        exponent = exponent.saturating_sub(1);
    }
    Float { mantissa, exponent }
}

const fn product(a: Float, b: Float) -> Float {
    float(
        (a.mantissa * b.mantissa) >> 60,
        a.exponent.saturating_add(b.exponent),
    )
}

/// `(over / under)` to the whole power `times`. Neither is 0.
const fn ratio_power(over: u32, under: u32, mut times: u64) -> Float {
    // (Divided with 92 bits after the point: none of the 60 kept is lost, whichever is larger.)
    let mut base = float(((over as u128) << 92) / under as u128, -32);
    let mut out = float(1 << 60, 0);
    while times != 0 {
        if times & 1 != 0 {
            out = product(out, base);
        }
        times >>= 1;
        if times != 0 {
            base = product(base, base);
        }
    }
    out
}

/// `amount * (ratio.0 / ratio.1)^power`, to the nearest whole number,
/// where `power` is in Q32 and may be negative. No more than 64 bits
/// hold. A ratio with a 0 in it leaves the amount as it is.
///
/// The whole part of the power is worked by multiplying, so whole powers
/// are as exact as 60 bits make them (a price that rose by ten jumps is
/// the jump ten times over, to the unit); only the fraction goes through
/// a logarithm.
pub const fn times_power(amount: u64, ratio: (u32, u32), power: i64) -> u64 {
    if ratio.0 == 0 || ratio.1 == 0 || ratio.0 == ratio.1 {
        return amount;
    }
    // (A ratio under 1 is its reverse to the opposite power.)
    let (ratio, power) = if ratio.0 < ratio.1 {
        ((ratio.1, ratio.0), power.saturating_neg())
    } else {
        (ratio, power)
    };
    let whole = power >> 32; // (rounded down, so the fraction left is 0 or more)
    let steps = if whole < 0 {
        ratio_power(ratio.1, ratio.0, whole.unsigned_abs())
    } else {
        ratio_power(ratio.0, ratio.1, whole as u64)
    };
    // The fraction of a power: 2 to the power (fraction * log2 of the ratio).
    let log = (log2(ratio.0 as u64) - log2(ratio.1 as u64)) as u128;
    let part = ((power as u32) as u128 * log) >> 32;
    let all = product(
        steps,
        float(exp2_fraction(part as u32), (part >> 32) as i64),
    );
    let scaled = amount as u128 * all.mantissa; // (under 2^125)
    let down = 60i64.saturating_sub(all.exponent);
    let out = if scaled == 0 || down >= 128 {
        0
    } else if down > 0 {
        (scaled + (1 << (down - 1) as u32)) >> down as u32
    } else if down == 0 {
        scaled
    } else if down <= -128 || scaled > u128::MAX >> (-down) as u32 {
        u128::MAX
    } else {
        scaled << (-down) as u32
    };
    if out > u64::MAX as u128 {
        u64::MAX
    } else {
        out as u64
    }
}

/// `a * b` of two Q32 numbers, in Q32, rounded down; no more than 64 bits hold.
pub const fn times(a: u64, b: u64) -> u64 {
    let out = (a as u128 * b as u128) >> 32;
    if out > u64::MAX as u128 {
        u64::MAX
    } else {
        out as u64
    }
}

/// `a / b` in Q32, rounded down, of two numbers of the same kind. `b` is
/// not 0; no more than 64 bits hold.
pub const fn ratio(a: u64, b: u64) -> u64 {
    let out = ((a as u128) << 32) / b as u128;
    if out > u64::MAX as u128 {
        u64::MAX
    } else {
        out as u64
    }
}

/// A Q32 number to a whole power (to the power 0: one).
pub const fn power(base: u64, exponent: u8) -> u64 {
    let mut out = ONE;
    let mut i = 0;
    while i < exponent {
        out = times(out, base);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(value: u64) -> f64 {
        value as f64 / ONE as f64
    }

    #[test]
    fn log2_is_the_logarithm() {
        assert_eq!(log2(0), 0);
        assert_eq!(log2(1), 0);
        assert_eq!(log2(2), ONE);
        assert_eq!(log2(1 << 40), 40 * ONE);
        for value in (1..=40_000u64).chain([1 << 33, 10_000_000_000, u64::MAX / 3, u64::MAX]) {
            let want = (value as f64).log2();
            assert!(
                (q(log2(value)) - want).abs() < 2e-9,
                "{value}: {} {want}",
                q(log2(value))
            );
        }
    }

    #[test]
    fn times_power_is_the_power() {
        let one = ONE as i64;
        // Whole powers are the ratio multiplied out.
        assert_eq!(times_power(10_000, (6, 5), 0), 10_000);
        assert_eq!(times_power(10_000, (6, 5), one), 12_000);
        assert_eq!(times_power(10_000, (6, 5), 2 * one), 14_400);
        assert_eq!(times_power(12_000, (6, 5), -one), 10_000);
        assert_eq!(times_power(10_000, (2, 1), 3 * one), 80_000);
        assert_eq!(times_power(10_000, (2, 1), -one), 5_000);
        assert_eq!(times_power(10_000, (1, 2), one), 5_000);
        assert_eq!(
            times_power(10_000_000_000, (6, 5), 10 * one),
            61_917_364_224
        );
        // Past either end.
        assert_eq!(times_power(7, (6, 5), -2_000 * one), 0);
        assert_eq!(times_power(7, (6, 5), 2_000 * one), u64::MAX);
        assert_eq!(times_power(7, (6, 5), i64::MAX), u64::MAX);
        assert_eq!(times_power(7, (6, 5), i64::MIN), 0);
        assert_eq!(times_power(7, (5, 6), i64::MIN), u64::MAX);
        assert_eq!(times_power(0, (6, 5), 2_000 * one), 0);
        assert_eq!(times_power(u64::MAX, (6, 5), 0), u64::MAX);
        // A ratio that is no ratio changes nothing.
        assert_eq!(times_power(7, (0, 5), one), 7);
        assert_eq!(times_power(7, (5, 0), one), 7);
        assert_eq!(times_power(7, (5, 5), one), 7);
        // Any power, against floating point.
        for ratio in [
            (6u32, 5u32),
            (2, 1),
            (3, 2),
            (11, 10),
            (1_000_001, 1_000_000),
            (u32::MAX, 1),
            (5, 6),
        ] {
            for step in -4_000..4_000i64 {
                let power = step * (one / 97);
                let exact =
                    1e12 * (ratio.0 as f64 / ratio.1 as f64).powf(power as f64 / ONE as f64);
                // (Past what 64 bits hold, the most they hold.)
                let want = exact.min(u64::MAX as f64);
                let got = times_power(1_000_000_000_000, ratio, power) as f64;
                assert!(
                    (got - want).abs() <= want * 1e-9 + 1.0,
                    "{ratio:?} {power}: {got} {want}"
                );
            }
        }
    }

    #[test]
    fn products_and_powers() {
        assert_eq!(times(ONE / 2, ONE / 2), ONE / 4);
        assert_eq!(ratio(1, 4), ONE / 4);
        assert_eq!(ratio(3, 3), ONE);
        assert_eq!(power(ONE / 2, 3), ONE / 8);
        assert_eq!(power(12_345, 0), ONE);
        assert_eq!(times(u64::MAX, u64::MAX), u64::MAX);
    }
}
