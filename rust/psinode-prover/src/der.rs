//! The little of DER that key files need: definite lengths, one-byte tags.
//!
//! Written out instead of taken from a crate because the bytes this crate
//! writes are compared with what OpenSSL writes (`i2d_PrivateKey`,
//! `i2d_PUBKEY`), and what it reads is a decision recorded in NOTES.md.

use crate::Error;

pub(crate) const INTEGER: u8 = 0x02;
pub(crate) const BIT_STRING: u8 = 0x03;
pub(crate) const OCTET_STRING: u8 = 0x04;
pub(crate) const OID: u8 = 0x06;
pub(crate) const SEQUENCE: u8 = 0x30;
/// `[n] EXPLICIT`, constructed, context specific
pub(crate) const fn context(n: u8) -> u8 {
    0xa0 | n
}

pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Reader { data }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub(crate) fn peek_tag(&self) -> Option<u8> {
        self.data.first().copied()
    }

    /// The next element: its tag and its contents.
    pub(crate) fn any(&mut self) -> Result<(u8, &'a [u8]), Error> {
        let bad = || Error::InvalidKey("malformed DER".into());
        let (&tag, rest) = self.data.split_first().ok_or_else(bad)?;
        // Multi-byte tags do not occur in key files.
        if tag & 0x1f == 0x1f {
            return Err(bad());
        }
        let (&first, rest) = rest.split_first().ok_or_else(bad)?;
        let (len, rest) = if first < 0x80 {
            (first as usize, rest)
        } else {
            let n = (first & 0x7f) as usize;
            // 0x80 is the indefinite form (BER); more than 4 length bytes
            // cannot be a key.
            if n == 0 || n > 4 || rest.len() < n {
                return Err(bad());
            }
            let mut len = 0usize;
            for &b in &rest[..n] {
                len = (len << 8) | b as usize;
            }
            // DER: the shortest form.
            if len < 0x80 || rest[0] == 0 {
                return Err(bad());
            }
            (len, &rest[n..])
        };
        if rest.len() < len {
            return Err(bad());
        }
        let (contents, rest) = rest.split_at(len);
        self.data = rest;
        Ok((tag, contents))
    }

    pub(crate) fn expect(&mut self, tag: u8) -> Result<&'a [u8], Error> {
        match self.any()? {
            (t, contents) if t == tag => Ok(contents),
            _ => Err(Error::InvalidKey("unexpected DER element".into())),
        }
    }

    pub(crate) fn finish(self) -> Result<(), Error> {
        if self.data.is_empty() {
            Ok(())
        } else {
            Err(Error::InvalidKey("trailing bytes in DER".into()))
        }
    }
}

/// tag, length, contents
pub(crate) fn tlv(tag: u8, contents: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(contents.len() + 4);
    out.push(tag);
    let len = contents.len();
    if len < 0x80 {
        out.push(len as u8);
    } else if len < 0x100 {
        out.extend_from_slice(&[0x81, len as u8]);
    } else {
        assert!(len < 0x10000);
        out.extend_from_slice(&[0x82, (len >> 8) as u8, len as u8]);
    }
    out.extend_from_slice(contents);
    out
}

pub(crate) fn concat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}
