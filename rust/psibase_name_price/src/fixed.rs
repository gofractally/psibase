//! Numbers with a fraction, kept as whole numbers: a value times 2^32
//! ("Q32"). A logarithm and a square root on them, by whole-number
//! arithmetic alone, so every build gives the same answer to the last bit.

/// One, in Q32.
pub const ONE: u64 = 1 << 32;

/// `log2(value)` in Q32, to within 2^-30. `value` is a whole number, 1 or
/// more (0 is answered as 1 is: 0).
pub(crate) const fn log2(value: u64) -> u64 {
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
pub(crate) const fn root(n: u128) -> u128 {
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

/// `a * b` of two Q32 numbers, in Q32, rounded down; no more than 64 bits hold.
pub(crate) const fn times(a: u64, b: u64) -> u64 {
    let out = (a as u128 * b as u128) >> 32;
    if out > u64::MAX as u128 {
        u64::MAX
    } else {
        out as u64
    }
}

/// `a / b` in Q32, rounded down, of two numbers of the same kind. `b` is
/// not 0; no more than 64 bits hold.
pub(crate) const fn ratio(a: u64, b: u64) -> u64 {
    let out = ((a as u128) << 32) / b as u128;
    if out > u64::MAX as u128 {
        u64::MAX
    } else {
        out as u64
    }
}

/// A Q32 number to a whole power (to the power 0: one).
pub(crate) const fn power(base: u64, exponent: u8) -> u64 {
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

    /// THE FAULT it keeps out: a root that is one off (rounded up, or to
    /// the nearest), which would move every corrected price by a unit.
    #[test]
    fn the_root_is_rounded_down() {
        assert_eq!(root(0), 0);
        assert_eq!(root(1), 1);
        assert_eq!(root(3), 1);
        assert_eq!(root(4), 2);
        assert_eq!(root(1 << 64), 1 << 32);
        assert_eq!(root(1 << 62), 1 << 31);
        assert_eq!(root(1 << 66), 1 << 33);
        assert_eq!(root(u128::MAX), u64::MAX as u128);
        // (A fixed sequence, so a failure can be found again.)
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for i in 0..20_000u32 {
            let wide = ((next() as u128) << 64 | next() as u128) >> (i % 128);
            for n in [wide, (wide >> 64) * (wide >> 64), i as u128] {
                let r = root(n);
                assert!(r * r <= n, "{n}");
                // ((r + 1)^2 does not fit where r is 2^64 - 1.)
                assert!(r == u64::MAX as u128 || (r + 1) * (r + 1) > n, "{n}: {r}");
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
