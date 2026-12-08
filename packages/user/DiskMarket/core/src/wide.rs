//! `a x b / d` where the product does not fit 128 bits.

/// The 256-bit product of two 128-bit numbers: (high, low).
fn mul(a: u128, b: u128) -> (u128, u128) {
    const MASK: u128 = (1 << 64) - 1;
    let (a1, a0) = (a >> 64, a & MASK);
    let (b1, b0) = (b >> 64, b & MASK);
    let low = a0 * b0;
    let mid1 = a1 * b0;
    let mid2 = a0 * b1;
    let high = a1 * b1;
    let (mid, mid_carry) = mid1.overflowing_add(mid2);
    let (low, low_carry) = low.overflowing_add(mid << 64);
    let high = high + (mid >> 64) + ((mid_carry as u128) << 64) + low_carry as u128;
    (high, low)
}

/// (quotient, remainder) of a 256-bit number by a 128-bit one; nothing
/// if the divisor is zero or the quotient does not fit 128 bits.
fn div(high: u128, low: u128, d: u128) -> Option<(u128, u128)> {
    if d == 0 || high >= d {
        return None;
    }
    if high == 0 {
        return Some((low / d, low % d));
    }
    let (mut rem, mut quotient) = (high, 0u128);
    for bit in (0..128).rev() {
        let carry = rem >> 127;
        rem = (rem << 1) | ((low >> bit) & 1);
        if carry == 1 || rem >= d {
            rem = rem.wrapping_sub(d);
            quotient |= 1 << bit;
        }
    }
    Some((quotient, rem))
}

/// `floor(a x b / d)`.
pub fn mul_div(a: u128, b: u128, d: u128) -> Option<u128> {
    let (high, low) = mul(a, b);
    div(high, low, d).map(|(q, _)| q)
}

/// `ceil(a x b / d)`.
pub fn mul_div_ceil(a: u128, b: u128, d: u128) -> Option<u128> {
    let (high, low) = mul(a, b);
    let (q, r) = div(high, low, d)?;
    if r == 0 {
        Some(q)
    } else {
        q.checked_add(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_product_divides_exactly() {
        assert_eq!(mul_div(7, 9, 4), Some(15));
        assert_eq!(mul_div_ceil(7, 9, 4), Some(16));
        assert_eq!(mul_div_ceil(8, 9, 4), Some(18));
        assert_eq!(mul_div(u128::MAX, u128::MAX, u128::MAX), Some(u128::MAX));
        assert_eq!(mul_div(u128::MAX, 6, 3), None);
        assert_eq!(mul_div(u128::MAX, 6, 12), Some(u128::MAX / 2));
        assert_eq!(mul_div(1, 1, 0), None);
        // (2^127 + 5) x (2^64 + 3) / (2^65 + 1), against the same sum in parts.
        let (a, b, d) = ((1u128 << 127) + 5, (1u128 << 64) + 3, (1u128 << 65) + 1);
        let q = mul_div(a, b, d).unwrap();
        let (high, low) = mul(q, d);
        let (ph, pl) = mul(a, b);
        // q x d <= a x b < (q + 1) x d
        assert!((high, low) <= (ph, pl));
        let (rest, borrow) = pl.overflowing_sub(low);
        assert_eq!(ph - high - borrow as u128, 0);
        assert!(rest < d);
    }
}
