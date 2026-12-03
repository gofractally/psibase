//! psizam's bounds-checked pointer into the module and its LEB128 readers,
//! with their exact acceptance and their exact messages.
//!
//! Source: `psizam/detail/guarded_ptr.hpp`, `psizam/detail/leb128.hpp`.

/// Why admission stopped. `Psizam` is a `psizam::exception` (the node reports
/// it as `"<prefix><message>: <message>"`, see `PsizamPolicy.cpp` `admit` and
/// `limitOf`); `Other` is any other `std::exception`, reported as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fail {
    Psizam(&'static str),
    Other(String),
}

pub(crate) type R<T> = Result<T, Fail>;

#[inline]
pub(crate) fn check(condition: bool, message: &'static str) -> R<()> {
    if condition {
        Ok(())
    } else {
        Err(Fail::Psizam(message))
    }
}

/// `guarded_ptr<uint8_t>`: a position, the position it started at, and an end
/// that sections, names and function bodies narrow for a while.
#[derive(Clone, Copy)]
pub(crate) struct Ptr<'a> {
    data: &'a [u8],
    pos: usize,
    orig: usize,
    bnds: usize,
}

impl<'a> Ptr<'a> {
    /// `guarded_ptr(rp, bnds)` with `rp = data + start`. `start + len` must
    /// be inside `data`.
    pub(crate) fn new(data: &'a [u8], start: usize, len: usize) -> Self {
        debug_assert!(start <= data.len() && len <= data.len() - start);
        Ptr {
            data,
            pos: start,
            orig: start,
            bnds: start + len,
        }
    }

    /// The position in the module (not relative to where the pointer began).
    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    /// `offset()`
    pub(crate) fn offset(&self) -> usize {
        self.pos - self.orig
    }

    /// `bounds() - offset()`
    pub(crate) fn remaining(&self) -> usize {
        self.bnds - self.pos
    }

    /// `*code`
    #[inline]
    pub(crate) fn peek(&self) -> R<u8> {
        if self.pos < self.bnds {
            Ok(self.data[self.pos])
        } else {
            Err(Fail::Psizam("accessing out of bounds"))
        }
    }

    /// `*code++`: the increment is checked first, so its message is the one.
    #[inline]
    pub(crate) fn next(&mut self) -> R<u8> {
        if self.pos < self.bnds {
            let byte = self.data[self.pos];
            self.pos += 1;
            Ok(byte)
        } else {
            Err(Fail::Psizam("overbounding pointer"))
        }
    }

    /// `++code` and `code++` as statements.
    #[inline]
    pub(crate) fn bump(&mut self) -> R<()> {
        self.next().map(|_| ())
    }

    /// `code += n`
    pub(crate) fn advance(&mut self, n: usize) -> R<()> {
        check(n <= self.remaining(), "overbounding pointer")?;
        self.pos += n;
        Ok(())
    }

    /// `scoped_shrink_bounds(n)`: returns the end to give back to
    /// [`Ptr::restore`]. (When the C++ unwinds through the guard the parse is
    /// over, so an early return here need not restore.)
    pub(crate) fn shrink(&mut self, n: usize) -> R<usize> {
        check(n <= self.remaining(), "guarded ptr out of bounds")?;
        let old = self.bnds;
        self.bnds = self.pos + n;
        Ok(old)
    }

    pub(crate) fn restore(&mut self, old: usize) {
        self.bnds = old;
    }

    /// The end of `scoped_consume_items(n)`: the pointer must have reached
    /// the narrowed end.
    pub(crate) fn finish_consume(&mut self, old: usize) -> R<()> {
        check(self.pos == self.bnds, "guarded_ptr not advanced")?;
        self.bnds = old;
        Ok(())
    }

    /// The bytes from here to the (current) end.
    pub(crate) fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..self.bnds]
    }

    /// `varuint<N>::from(guarded_ptr&)` for N = 1, 32, 64: at most
    /// `max_bytes` bytes, any padding (0x80 0x00 is 0), and the bits of the
    /// last possible byte that do not fit must be 0.
    #[inline]
    fn varuint(&mut self, max_bytes: usize, last_mask: u8) -> R<u64> {
        let mut value: u64 = 0;
        let mut cnt = 0usize;
        loop {
            check(cnt < max_bytes, "incorrect leb128 encoding")?;
            check(self.pos + cnt < self.bnds, "pointer out of bounds")?;
            let byte = self.data[self.pos + cnt];
            if cnt < 10 {
                value |= u64::from(byte & 0x7f).wrapping_shl(7 * cnt as u32);
            }
            if byte & 0x80 == 0 {
                if cnt + 1 == max_bytes {
                    check(
                        byte & last_mask == 0,
                        "unused bits of unsigned leb128 must be 0",
                    )?;
                }
                break;
            }
            cnt += 1;
        }
        self.pos += cnt + 1;
        Ok(value)
    }

    /// `parse_varuint1`: one byte, 0 or 1.
    pub(crate) fn varuint1(&mut self) -> R<bool> {
        Ok(self.varuint(1, 0x7e)? != 0)
    }

    /// `parse_varuint32`
    #[inline]
    pub(crate) fn varuint32(&mut self) -> R<u32> {
        Ok(self.varuint(5, 0x70)? as u32)
    }

    /// `varint<N>::from(guarded_ptr&)`: at most `max_bytes` bytes; in the
    /// last possible byte the bits that do not fit must repeat the sign bit.
    #[inline]
    fn varint(&mut self, max_bytes: usize, last_mask: u8, last_sign: u8) -> R<i64> {
        let mut value: u64 = 0;
        let mut cnt = 0usize;
        let last;
        loop {
            check(cnt < max_bytes, "incorrect leb128 encoding")?;
            check(self.pos + cnt < self.bnds, "pointer out of bounds")?;
            let byte = self.data[self.pos + cnt];
            value |= u64::from(byte & 0x7f).wrapping_shl(7 * cnt as u32);
            if byte & 0x80 == 0 {
                if cnt + 1 == max_bytes {
                    let expected = if byte & last_sign != 0 { last_mask } else { 0 };
                    check(
                        byte & last_mask == expected,
                        "unused bits of signed leb128 must be the same as the sign bit",
                    )?;
                }
                last = byte;
                break;
            }
            cnt += 1;
        }
        let used = cnt + 1;
        self.pos += used;
        // `_to<T>()`: sign-extend when fewer than the most bytes were used.
        if used < max_bytes && last & 0x40 != 0 {
            value |= u64::MAX.wrapping_shl(7 * used as u32);
        }
        Ok(value as i64)
    }

    /// `parse_varint32`
    #[inline]
    pub(crate) fn varint32(&mut self) -> R<i32> {
        Ok(self.varint(5, 0x70, 0x08)? as i32)
    }

    /// `parse_varint64`
    #[inline]
    pub(crate) fn varint64(&mut self) -> R<i64> {
        self.varint(10, 0x7e, 0x01)
    }

    /// `parse_raw<T>` and `parse_v128`: `n` bytes, not interpreted.
    pub(crate) fn raw(&mut self, n: usize) -> R<&'a [u8]> {
        check(n <= self.remaining(), "guarded ptr out of bounds")?;
        let bytes = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_of(bytes: &[u8]) -> R<u32> {
        Ptr::new(bytes, 0, bytes.len()).varuint32()
    }
    fn i32_of(bytes: &[u8]) -> R<i32> {
        Ptr::new(bytes, 0, bytes.len()).varint32()
    }
    fn i64_of(bytes: &[u8]) -> R<i64> {
        Ptr::new(bytes, 0, bytes.len()).varint64()
    }

    #[test]
    fn unsigned() {
        assert_eq!(u32_of(&[0]), Ok(0));
        assert_eq!(u32_of(&[0x80, 0x00]), Ok(0)); // padded: accepted
        assert_eq!(u32_of(&[0xff, 0xff, 0xff, 0xff, 0x0f]), Ok(u32::MAX));
        assert_eq!(u32_of(&[0x80, 0x80, 0x80, 0x80, 0x00]), Ok(0));
        assert_eq!(
            u32_of(&[0xff, 0xff, 0xff, 0xff, 0x1f]),
            Err(Fail::Psizam("unused bits of unsigned leb128 must be 0"))
        );
        assert_eq!(
            u32_of(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00]),
            Err(Fail::Psizam("incorrect leb128 encoding"))
        );
        assert_eq!(u32_of(&[0x80]), Err(Fail::Psizam("pointer out of bounds")));
        assert_eq!(u32_of(&[]), Err(Fail::Psizam("pointer out of bounds")));
    }

    #[test]
    fn one_bit() {
        let one = |b: u8| Ptr::new(&[b], 0, 1).varuint1();
        assert_eq!(one(0), Ok(false));
        assert_eq!(one(1), Ok(true));
        assert_eq!(
            one(2),
            Err(Fail::Psizam("unused bits of unsigned leb128 must be 0"))
        );
        assert_eq!(one(0x80), Err(Fail::Psizam("incorrect leb128 encoding")));
    }

    #[test]
    fn signed() {
        assert_eq!(i32_of(&[0x7f]), Ok(-1));
        assert_eq!(i32_of(&[0x40]), Ok(-64));
        assert_eq!(i32_of(&[0xff, 0x00]), Ok(127));
        assert_eq!(i32_of(&[0x80, 0x80, 0x80, 0x80, 0x78]), Ok(i32::MIN));
        assert_eq!(i32_of(&[0xff, 0xff, 0xff, 0xff, 0x07]), Ok(i32::MAX));
        assert_eq!(i32_of(&[0xff, 0xff, 0xff, 0xff, 0x7f]), Ok(-1));
        assert!(i32_of(&[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());
        assert!(i32_of(&[0xff, 0xff, 0xff, 0xff, 0x70]).is_err());
        assert_eq!(i64_of(&[0x7f]), Ok(-1));
        assert_eq!(
            i64_of(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x7f]),
            Ok(i64::MIN)
        );
        assert_eq!(
            i64_of(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00]),
            Ok(i64::MAX)
        );
        assert!(i64_of(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02]).is_err());
    }

    #[test]
    fn narrowing() {
        let data = [1u8, 2, 3, 4];
        let mut p = Ptr::new(&data, 0, 4);
        let old = p.shrink(2).unwrap();
        assert_eq!(p.next(), Ok(1));
        assert_eq!(p.next(), Ok(2));
        assert_eq!(p.next(), Err(Fail::Psizam("overbounding pointer")));
        assert_eq!(p.peek(), Err(Fail::Psizam("accessing out of bounds")));
        assert!(p.finish_consume(old).is_ok());
        assert_eq!(p.shrink(3), Err(Fail::Psizam("guarded ptr out of bounds")));
        assert_eq!(p.advance(3), Err(Fail::Psizam("overbounding pointer")));
        assert_eq!(p.raw(2).unwrap(), &[3, 4]);
    }
}
