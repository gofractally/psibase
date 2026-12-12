//! Wide exact integers: a 256-bit product of two u128, compared and divided.
//! Nothing here rounds unless the function says which way.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct U256 {
    pub hi: u128,
    pub lo: u128,
}

pub fn mul(a: u128, b: u128) -> U256 {
    if let Some(lo) = a.checked_mul(b) {
        return U256 { hi: 0, lo };
    }
    const M: u128 = (1 << 64) - 1;
    let (a1, a0) = (a >> 64, a & M);
    let (b1, b0) = (b >> 64, b & M);
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 64) + (p01 & M) + (p10 & M);
    let lo = (p00 & M) | ((mid & M) << 64);
    let hi = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    U256 { hi, lo }
}

impl U256 {
    /// Quotient and remainder by a u128. Panics if the quotient needs more
    /// than 128 bits.
    pub fn div(self, d: u128) -> (u128, u128) {
        assert!(d > 0, "division by zero");
        if self.hi == 0 {
            return (self.lo / d, self.lo % d);
        }
        assert!(self.hi < d, "quotient exceeds 128 bits");
        let mut rem = self.hi;
        let mut q: u128 = 0;
        for i in (0..128).rev() {
            let carry = rem >> 127;
            rem = (rem << 1) | ((self.lo >> i) & 1);
            if carry == 1 || rem >= d {
                rem = rem.wrapping_sub(d);
                q |= 1 << i;
            }
        }
        (q, rem)
    }
}

/// floor(a * b / c)
pub fn muldiv(a: u128, b: u128, c: u128) -> u128 {
    mul(a, b).div(c).0
}
/// ceil(a * b / c)
pub fn muldiv_ceil(a: u128, b: u128, c: u128) -> u128 {
    let (q, r) = mul(a, b).div(c);
    q + u128::from(r != 0)
}
pub fn ceil_div(a: u128, b: u128) -> u128 {
    a / b + u128::from(a % b != 0)
}
/// floor(sqrt(n))
pub fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = 1u128 << ((128 - n.leading_zeros() + 1) / 2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_products() {
        let m = u128::MAX;
        assert_eq!(mul(m, m), U256 { hi: m - 1, lo: 1 });
        assert_eq!(mul(1 << 100, 1 << 100), U256 { hi: 1 << 72, lo: 0 });
        assert_eq!(muldiv(1 << 100, 1 << 100, 1 << 90), 1 << 110);
        assert_eq!(muldiv(m, m - 1, m), m - 1);
        assert_eq!(muldiv_ceil(m, 2, 4), m / 2 + 1);
        assert_eq!(muldiv_ceil(10, 3, 5), 6);
        assert_eq!(muldiv_ceil(10, 3, 4), 8);
        let mut s = 0x9e3779b97f4a7c15u128;
        for _ in 0..2000 {
            s = s.wrapping_mul(0x2545F4914F6CDD1D0123456789ABCDEF).wrapping_add(1442695040888963407);
            let a = s >> (s % 90);
            let b = s.rotate_left(51) >> (s % 70);
            let c = (s.rotate_left(17) >> 40) + 1;
            let p = mul(a, b);
            if p.hi < c {
                let (q, r) = p.div(c);
                // q*c + r == p
                let back = mul(q, c);
                let (lo, carry) = back.lo.overflowing_add(r);
                assert_eq!(U256 { hi: back.hi + carry as u128, lo }, p);
                assert!(r < c);
            }
        }
    }
    #[test]
    fn roots() {
        for n in 0..5000u128 {
            let s = isqrt(n);
            assert!(s * s <= n && (s + 1) * (s + 1) > n);
        }
        assert_eq!(isqrt(u128::MAX), (1 << 64) - 1);
        assert_eq!(isqrt(1 << 80), 1 << 40);
    }
}
