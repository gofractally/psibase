//! An order's two figures, exactly (the text's section 2, Amendment 1
//! A4): `remaining = floor(s * R / S)` and `earned = floor(s * (acc -
//! acc0) / 2^64)`, with `s`, `S` below 2^127, `acc` below 2^128 and `R`
//! below 2^64, so the products need 256 bits.

/// `a * b` as (high, low) halves of 256 bits.
pub fn mul(a: u128, b: u128) -> (u128, u128) {
    const MASK: u128 = (1 << 64) - 1;
    let (a1, a0) = (a >> 64, a & MASK);
    let (b1, b0) = (b >> 64, b & MASK);
    let ll = a0 * b0;
    let lh = a0 * b1;
    let hl = a1 * b0;
    let hh = a1 * b1;
    let mid = (ll >> 64) + (lh & MASK) + (hl & MASK);
    let low = (ll & MASK) | ((mid & MASK) << 64);
    let high = hh + (lh >> 64) + (hl >> 64) + (mid >> 64);
    (high, low)
}

/// `floor(s * r / shares)`, 0 where there are no shares. An order never
/// has more than its level (`s <= shares`), so the answer fits; a value
/// that would not is given as the most there is.
pub fn remaining(s: u128, r: u64, shares: u128) -> u64 {
    if shares == 0 || s == 0 || r == 0 {
        return 0;
    }
    if s >= shares {
        return r;
    }
    let (high, low) = mul(s, r as u128);
    if high == 0 {
        return (low / shares).min(u64::MAX as u128) as u64;
    }
    // Long division of 256 bits by `shares`. The quotient is below `r`
    // (s < shares), so only its low 128 bits are kept, and the running
    // remainder stays below `shares` < 2^128.
    let (mut rem, mut quotient) = (0u128, 0u128);
    for bit in (0..256).rev() {
        let next = if bit >= 128 { (high >> (bit - 128)) & 1 } else { (low >> bit) & 1 };
        let carry = rem >> 127;
        rem = (rem << 1) | next;
        if carry == 1 || rem >= shares {
            rem = rem.wrapping_sub(shares);
            if bit < 128 {
                quotient |= 1 << bit;
            }
        }
    }
    quotient.min(u64::MAX as u128) as u64
}

/// `floor(s * (acc - acc0) / 2^64)`: what the order has earned in all.
pub fn earned(s: u128, acc: u128, acc0: u128) -> u64 {
    let (high, low) = mul(s, acc.saturating_sub(acc0));
    if high >> 64 != 0 {
        return u64::MAX;
    }
    let value = (high << 64) | (low >> 64);
    value.min(u64::MAX as u128) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_level() {
        // Ask level at (801, -3), R = S = 300,000; a buy of 200,000:
        // acc += floor(20,025,000 * 2^64 / 300,000).
        let acc = (20_025_000u128 << 64) / 300_000;
        assert_eq!(acc, 1231320166920112570368);
        // The first maker (all 300,000 shares) has earned the whole quote.
        assert_eq!(earned(300_000, acc, 0), 20_025_000);
        assert_eq!(remaining(300_000, 100_000, 300_000), 100_000);
        // An order of 50,000 joining afterwards has 150,000 shares of 450,000 and 150,000 left of the level's.
        assert_eq!(remaining(150_000, 150_000, 450_000), 50_000);
    }

    #[test]
    fn wide_values_are_exact() {
        let s = (1u128 << 126) + 12345;
        let shares = (1u128 << 127) - 1;
        // floor(s * r / shares) against a value worked out by hand: s / shares is a little over 1/2.
        let r = u64::MAX;
        let got = remaining(s, r, shares) as u128;
        // got * shares <= s * r < (got + 1) * shares
        let (ph, pl) = mul(s, r as u128);
        let (lh, ll) = mul(got, shares);
        assert!((lh, ll) <= (ph, pl));
        let (uh, ul) = mul(got + 1, shares);
        assert!((uh, ul) > (ph, pl));
        assert_eq!(mul(u128::MAX, u128::MAX), (u128::MAX - 1, 1));
        assert_eq!(earned(1 << 100, 1 << 20, 0), 1 << 56);
        assert_eq!(earned(1 << 126, u128::MAX, 0), u64::MAX);
        assert_eq!(remaining(5, 10, 0), 0);
    }
}
