//! THE FRAME, AND PADDING: what is sealed is never the packed message
//! itself but this frame around it.
//!
//! ```text
//! inside = u32 LE (length of the bytes) | bytes | zeros
//! ```
//!
//! `bytes` is the pssz-packed [`crate::wire::Message`]. (ChainMail's frame
//! and ladder are the same, byte for byte and bucket for bucket: its
//! `core/src/pack.rs`. The one difference: ChainMail compresses a message
//! before it frames it; CHAT DOES NOT COMPRESS. A chat message is a
//! sentence, which a compressor makes no smaller.)
//!
//! THE ZEROS ARE THE SENDER'S CHOICE for what is KEPT ON THE CHAIN (storage
//! there costs, so hiding the length is a setting of the sender's, on by
//! default). The length of sealed bytes is public: whoever reads the chain
//! sees it, and a "yes" is not as long as a paragraph.
//!
//!   - HIDDEN (`frame(.., true)`): zeros up to the next bucket: a multiple
//!     of 256 bytes up to 4 KiB, and above that a multiple of 1/16 of the
//!     power of two at or below the length (4..8 KiB: 256; 8..16 KiB: 512;
//!     ...). At most 255 bytes more for a short message and at most 1/16
//!     (6.25%) more for a long one. Who sees the sealed bytes learns the
//!     bucket and nothing finer, and a text, a reaction, a receipt and a
//!     missed call's line are not told apart by their length.
//!   - SHOWN (`frame(.., false)`): no zeros. The length is seen by whoever
//!     reads the chain; never the content.
//!
//! ONE FORMAT: a reader takes both and nothing else. The frame is exactly
//! the count and the bytes, or exactly that padded with zeros to ITS
//! bucket; another length, a larger bucket, padding that is not zeros or a
//! count that lies is refused (a sender cannot signal in the padding).
//! What goes device to device costs nothing to pad and is always hidden.

/// Up to this many bytes a bucket is a multiple of [`PAD_STEP`].
pub const PAD_FINE: usize = 4096;
pub const PAD_STEP: usize = 256;
/// Above [`PAD_FINE`]: this many buckets for each doubling of the length.
pub const PAD_PER_DOUBLING: u32 = 16;

/// Not what [`frame`] makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

/// The length that `n` bytes (the count and the bytes) are padded to.
pub fn bucket(n: usize) -> usize {
    let step = if n <= PAD_FINE {
        PAD_STEP
    } else {
        1usize << (n.ilog2() - PAD_PER_DOUBLING.ilog2())
    };
    n.max(1).div_ceil(step) * step
}

/// The bytes as they are sealed: counted, and with `hidden` padded to
/// their bucket.
pub fn frame(packed: &[u8], hidden: bool) -> Vec<u8> {
    let whole = if hidden {
        bucket(4 + packed.len())
    } else {
        4 + packed.len()
    };
    let mut out = Vec::with_capacity(whole);
    out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    out.extend_from_slice(packed);
    out.resize(whole, 0);
    out
}

/// The bytes of what [`frame`] made, either way, and of nothing else.
pub fn unframe(inside: &[u8]) -> Result<&[u8], Malformed> {
    let count = inside.get(..4).ok_or(Malformed)?;
    let length = u32::from_le_bytes(count.try_into().expect("four bytes")) as usize;
    let end = length
        .checked_add(4)
        .filter(|end| *end <= inside.len())
        .ok_or(Malformed)?;
    if inside.len() != end
        && (inside.len() != bucket(end) || inside[end..].iter().any(|byte| *byte != 0))
    {
        return Err(Malformed);
    }
    Ok(&inside[4..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// THE SAME NUMBERS AS CHAINMAIL'S, to be compared by eye with its
    /// `core/src/pack.rs`: n (the count and the bytes) -> its bucket.
    #[test]
    fn the_ladder_by_fixed_numbers_the_same_as_chainmails() {
        assert_eq!(
            [1, 252, 253, 4092, 4093, 5000, 70000].map(bucket),
            [256, 256, 256, 4096, 4096, 5120, 73728]
        );
        // (As a frame of that many bytes: the count's four are added first.)
        assert_eq!(
            [1, 252, 253, 4092, 4093, 5000, 70000].map(|n| frame(&vec![7; n], true).len()),
            [256, 256, 512, 4096, 4352, 5120, 73728]
        );
    }

    #[test]
    fn what_is_sealed_has_a_buckets_length_and_only_exact_padding_is_taken() {
        // The ladder: 256 up to 4 KiB, then sixteen buckets for each doubling.
        assert_eq!([1, 256, 257, 4096].map(bucket), [256, 256, 512, 4096]);
        assert_eq!(
            [4097, 8191, 8192, 8193, 16385, 65537].map(bucket),
            [4352, 8192, 8192, 8704, 17408, 69632]
        );
        assert_eq!(bucket(1_015_808), 1_015_808);
        let mut last = 0;
        for n in 1..300_000usize {
            let b = bucket(n);
            assert!(
                b >= n && b >= last,
                "a bucket holds its length and the ladder never goes down ({n})"
            );
            assert!(
                b - n < 256 || (b - n) * 16 <= n,
                "at most 255 bytes or 1/16 more ({n} -> {b})"
            );
            assert_eq!(bucket(b), b, "a bucket is its own");
            last = b;
        }
        // Every length in a bucket comes out as the same length, and comes back.
        for n in [0usize, 1, 100, 251, 252, 253, 4000, 5000, 70_000] {
            let bytes: Vec<u8> = (0..n).map(|i| (i * 7 + 1) as u8).collect();
            let padded = frame(&bytes, true);
            assert_eq!(padded.len(), bucket(n + 4));
            assert_eq!(unframe(&padded).unwrap(), &bytes[..]);
            // SHOWN: exactly the count and the bytes, and it comes back too.
            let shown = frame(&bytes, false);
            assert_eq!(shown.len(), n + 4);
            assert_eq!(&shown[4..], &bytes[..]);
            assert_eq!(unframe(&shown).unwrap(), &bytes[..]);
        }
        assert_eq!(frame(&[1; 1], true).len(), frame(&[2; 252], true).len());
        assert_ne!(frame(&[2; 252], true).len(), frame(&[2; 253], true).len());
        // Neither exactly the bytes nor exactly their bucket: refused.
        let good = frame(&[9; 100], true);
        let mut dirty = good.clone();
        *dirty.last_mut().unwrap() = 1;
        assert_eq!(unframe(&dirty), Err(Malformed), "padding that is not zeros");
        assert_eq!(
            unframe(&good[..good.len() - 1]),
            Err(Malformed),
            "neither the bytes nor a bucket"
        );
        let mut longer = good.clone();
        longer.resize(512, 0);
        assert_eq!(
            unframe(&longer),
            Err(Malformed),
            "a larger bucket than the bytes need"
        );
        let mut one_more = frame(&[9; 100], false);
        one_more.push(0);
        assert_eq!(
            unframe(&one_more),
            Err(Malformed),
            "one zero after the bytes is no padding"
        );
        let mut lying = good.clone();
        lying[..4].copy_from_slice(&1000u32.to_le_bytes());
        assert_eq!(unframe(&lying), Err(Malformed), "a count beyond the bytes");
        let mut short = frame(&[9; 100], false);
        short[..4].copy_from_slice(&50u32.to_le_bytes());
        assert_eq!(
            unframe(&short),
            Err(Malformed),
            "a count short of the bytes, with what follows not zeros"
        );
        assert_eq!(unframe(&[1, 0]), Err(Malformed));
    }
}
