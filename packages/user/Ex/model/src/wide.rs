//! A 512-bit unsigned integer: every product and comparison of the
//! standard is exact (actions.md section 1, TS A3). The contract needs 256
//! bits in between; the invariant checks multiply further.

use core::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct W(pub [u64; 8]);

impl PartialOrd for W {
    fn partial_cmp(&self, o: &W) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for W {
    fn cmp(&self, o: &W) -> Ordering {
        for i in (0..8).rev() {
            match self.0[i].cmp(&o.0[i]) {
                Ordering::Equal => {}
                other => return other,
            }
        }
        Ordering::Equal
    }
}

impl From<u128> for W {
    fn from(v: u128) -> W {
        let mut w = [0u64; 8];
        w[0] = v as u64;
        w[1] = (v >> 64) as u64;
        W(w)
    }
}
impl From<u64> for W {
    fn from(v: u64) -> W {
        W::from(v as u128)
    }
}

pub fn w(v: impl Into<u128>) -> W {
    W::from(v.into())
}

/// In decimal, as every figure of a vector is written.
impl core::fmt::Display for W {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        const CHUNK: u64 = 10_000_000_000_000_000_000;
        let mut parts = [0u64; 9];
        let (mut v, mut n) = (*self, 0);
        loop {
            let (q, r) = v.divrem(W::from(CHUNK));
            parts[n] = r.0[0];
            n += 1;
            if q.is_zero() {
                break;
            }
            v = q;
        }
        write!(f, "{}", parts[n - 1])?;
        for i in (0..n - 1).rev() {
            write!(f, "{:019}", parts[i])?;
        }
        Ok(())
    }
}

impl W {
    pub const ZERO: W = W([0; 8]);

    pub fn is_zero(&self) -> bool {
        self.0.iter().all(|l| *l == 0)
    }
    pub fn bits(&self) -> u32 {
        for i in (0..8).rev() {
            if self.0[i] != 0 {
                return i as u32 * 64 + 64 - self.0[i].leading_zeros();
            }
        }
        0
    }
    /// Panics when the product does not fit: no figure of the model comes near.
    pub fn mul(self, o: W) -> W {
        let mut r = [0u64; 8];
        for i in 0..8 {
            if self.0[i] == 0 {
                continue;
            }
            let mut carry = 0u128;
            for j in 0..8 {
                if i + j >= 8 {
                    assert!(o.0[j] == 0 && carry == 0, "wide: product too large");
                    continue;
                }
                let t = self.0[i] as u128 * o.0[j] as u128 + r[i + j] as u128 + carry;
                r[i + j] = t as u64;
                carry = t >> 64;
            }
            assert!(carry == 0, "wide: product too large");
        }
        W(r)
    }
    pub fn add(self, o: W) -> W {
        let mut r = [0u64; 8];
        let mut carry = false;
        for i in 0..8 {
            let (a, c1) = self.0[i].overflowing_add(o.0[i]);
            let (b, c2) = a.overflowing_add(carry as u64);
            r[i] = b;
            carry = c1 || c2;
        }
        assert!(!carry, "wide: sum too large");
        W(r)
    }
    /// Panics when `o > self`.
    pub fn sub(self, o: W) -> W {
        let mut r = [0u64; 8];
        let mut borrow = false;
        for i in 0..8 {
            let (a, b1) = self.0[i].overflowing_sub(o.0[i]);
            let (b, b2) = a.overflowing_sub(borrow as u64);
            r[i] = b;
            borrow = b1 || b2;
        }
        assert!(!borrow, "wide: negative");
        W(r)
    }
    pub fn shl(self, n: u32) -> W {
        assert!(self.bits() + n <= 512, "wide: shift too large");
        let (limbs, bits) = ((n / 64) as usize, n % 64);
        let mut r = [0u64; 8];
        for i in (limbs..8).rev() {
            let mut v = self.0[i - limbs] << bits;
            if bits > 0 && i > limbs {
                v |= self.0[i - limbs - 1] >> (64 - bits);
            }
            r[i] = v;
        }
        W(r)
    }
    pub fn shr(self, n: u32) -> W {
        let (limbs, bits) = ((n / 64) as usize, n % 64);
        let mut r = [0u64; 8];
        for i in 0..8 - limbs.min(8) {
            let mut v = self.0[i + limbs] >> bits;
            if bits > 0 && i + limbs + 1 < 8 {
                v |= self.0[i + limbs + 1] << (64 - bits);
            }
            r[i] = v;
        }
        W(r)
    }
    fn bit(&self, i: u32) -> bool {
        (self.0[(i / 64) as usize] >> (i % 64)) & 1 == 1
    }
    /// `(floor(self / d), self mod d)`, `d > 0`.
    pub fn divrem(self, d: W) -> (W, W) {
        assert!(!d.is_zero(), "wide: division by zero");
        let mut q = [0u64; 8];
        let mut rem = W::ZERO;
        for i in (0..self.bits()).rev() {
            rem = rem.shl(1);
            if self.bit(i) {
                rem.0[0] |= 1;
            }
            if rem >= d {
                rem = rem.sub(d);
                q[(i / 64) as usize] |= 1 << (i % 64);
            }
        }
        (W(q), rem)
    }
    pub fn div_floor(self, d: W) -> W {
        self.divrem(d).0
    }
    pub fn div_ceil(self, d: W) -> W {
        let (q, r) = self.divrem(d);
        if r.is_zero() {
            q
        } else {
            q.add(w(1u64))
        }
    }
    pub fn to_u128(self) -> Option<u128> {
        if self.0[2..].iter().any(|l| *l != 0) {
            None
        } else {
            Some(self.0[0] as u128 | (self.0[1] as u128) << 64)
        }
    }
    pub fn to_u64(self) -> Option<u64> {
        if self.0[1..].iter().any(|l| *l != 0) {
            None
        } else {
            Some(self.0[0])
        }
    }
}
