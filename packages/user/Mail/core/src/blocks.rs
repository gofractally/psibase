//! Attachments as sealed, content-addressed chunks.
//!
//! A file is cut into chunks of [`CHUNK_PLAIN`] bytes; each is sealed with
//! the attachment's own key (32 random bytes, carried in the message) and
//! a nonce that is the chunk's number, so a sealed chunk is at most 1 MiB:
//! what Files takes in one piece. A chunk is named by the SHA-256 of its
//! SEALED bytes: whoever holds it can check it without the key, and a
//! reader checks it against the message before opening it.

use crate::sha256;
use crate::wire::Cid;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};

/// The most bytes of a sealed chunk: one file of the app's folder in Files.
pub const CHUNK_SEALED: usize = 1 << 20;
/// The most bytes inside a sealed chunk: the largest bucket of the padding
/// (crate::pack) that fits with the seal's 16 bytes.
pub const CHUNK_INSIDE: usize = 31 * 32 * 1024;
/// The bytes of the file in a chunk (all but the last are full). (4 bytes
/// are the padding's count, and 1 KiB is left for a slice that compression
/// makes a little LARGER: Brotli adds at most 4 bytes for each 16 KiB it
/// cannot shrink.)
pub const CHUNK_PLAIN: usize = CHUNK_INSIDE - 4 - 1024;

const AAD: &[u8] = b"psibase mail/1/chunk";

/// How many chunks a file of `size` bytes has (an empty file has none).
pub fn chunk_count(size: u64) -> u64 {
    size.div_ceil(CHUNK_PLAIN as u64)
}

/// The bytes of chunk `index` in a file of `size` bytes: (offset, length).
pub fn chunk_range(size: u64, index: u64) -> Option<(u64, usize)> {
    let offset = index.checked_mul(CHUNK_PLAIN as u64)?;
    (offset < size).then(|| (offset, (size - offset).min(CHUNK_PLAIN as u64) as usize))
}

fn nonce(index: u32) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(&index.to_le_bytes());
    nonce
}

/// A chunk sealed, and its name. (A key is used for one file only, so a
/// nonce is used once.) `packed`: the slice is compressed first.
pub fn seal_chunk(key: &[u8; 32], index: u32, plain: &[u8], packed: bool, hidden: bool) -> Option<(Cid, Vec<u8>)> {
    if plain.is_empty() || plain.len() > CHUNK_PLAIN {
        return None;
    }
    let squeezed = packed.then(|| crate::pack::squeeze_chunk(plain));
    // (Framed whether compressed or not: one form. `hidden`: padded to a bucket's length.)
    let inside = crate::pack::frame(squeezed.as_deref().unwrap_or(plain), hidden);
    if inside.len() > CHUNK_INSIDE {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let sealed = cipher.encrypt(Nonce::from_slice(&nonce(index)), Payload { msg: &inside, aad: AAD }).ok()?;
    Some((sha256(&[&sealed]), sealed))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkError {
    /// Not the bytes the message names.
    Hash,
    /// Not sealed with the message's key for this place in the file.
    Sealed,
    /// Not the slice of the file it should be (its length, once opened).
    Length,
}

/// A fetched chunk checked against its name in the message, and opened:
/// `length` bytes exactly (what [`chunk_range`] says of this place in the
/// file), which also bounds what a compressed chunk may grow to.
pub fn open_chunk(key: &[u8; 32], index: u32, named: &Cid, sealed: &[u8], packed: bool, length: usize) -> Result<Vec<u8>, ChunkError> {
    if sealed.len() > CHUNK_SEALED || sha256(&[sealed]) != *named {
        return Err(ChunkError::Hash);
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| ChunkError::Sealed)?;
    let inside = cipher.decrypt(Nonce::from_slice(&nonce(index)), Payload { msg: sealed, aad: AAD }).map_err(|_| ChunkError::Sealed)?;
    let inside = crate::pack::unframe(&inside).map_err(|_| ChunkError::Length)?;
    let plain = if packed { crate::pack::unsqueeze_chunk(inside, length).map_err(|_| ChunkError::Length)? } else { inside.to_vec() };
    if plain.len() != length || length > CHUNK_PLAIN {
        return Err(ChunkError::Length);
    }
    Ok(plain)
}

/// Where a chunk is kept in its sender's Files folder for the app.
pub fn chunk_path(name: &Cid) -> String {
    format!("a/{}", crate::hex(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_cut_into_chunks_that_seal_to_at_most_a_mebibyte() {
        assert_eq!(chunk_count(0), 0);
        assert_eq!(chunk_count(1), 1);
        assert_eq!(chunk_count(CHUNK_PLAIN as u64), 1);
        assert_eq!(chunk_count(CHUNK_PLAIN as u64 + 1), 2);
        assert_eq!(chunk_range(CHUNK_PLAIN as u64 + 5, 1), Some((CHUNK_PLAIN as u64, 5)));
        assert_eq!(chunk_range(10, 1), None);
        let (_, sealed) = seal_chunk(&[7; 32], 0, &vec![1u8; CHUNK_PLAIN], false, true).unwrap();
        assert_eq!(sealed.len(), CHUNK_INSIDE + 16, "a full chunk is the largest bucket and the seal");
        assert!(CHUNK_INSIDE + 16 <= CHUNK_SEALED && crate::pack::bucket(CHUNK_INSIDE) == CHUNK_INSIDE);
        assert!(seal_chunk(&[7; 32], 0, &vec![1u8; CHUNK_PLAIN + 1], false, true).is_none());
        // Compressed first: bytes that cannot shrink still fit a file of the folder; bytes that can are small.
        let noise: Vec<u8> = (0..CHUNK_PLAIN as u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 11) as u8 ^ (n >> 3) as u8).collect();
        let (name, sealed) = seal_chunk(&[7; 32], 0, &noise, true, true).unwrap();
        assert!(sealed.len() <= CHUNK_INSIDE + 16, "{}", sealed.len());
        assert!(open_chunk(&[7; 32], 0, &name, &sealed, true, noise.len()).unwrap() == noise);
        let (_, small) = seal_chunk(&[7; 32], 0, &vec![1u8; CHUNK_PLAIN], true, true).unwrap();
        assert!(small.len() < 1024);
        // The length shown: exactly the count, the bytes and the seal; and it opens the same.
        let (name, shown) = seal_chunk(&[7; 32], 0, b"the minutes", false, false).unwrap();
        assert_eq!(shown.len(), 4 + 11 + 16);
        assert_eq!(open_chunk(&[7; 32], 0, &name, &shown, false, 11).unwrap(), b"the minutes");
    }

    #[test]
    fn a_chunk_opens_only_as_named_with_its_key_at_its_place() {
        let key = [7; 32];
        for packed in [false, true] {
            let (name, sealed) = seal_chunk(&key, 3, b"the minutes", packed, true).unwrap();
            assert_eq!(open_chunk(&key, 3, &name, &sealed, packed, 11).unwrap(), b"the minutes");
            assert_eq!(open_chunk(&key, 4, &name, &sealed, packed, 11), Err(ChunkError::Sealed), "moved to another place in the file");
            assert_eq!(open_chunk(&[8; 32], 3, &name, &sealed, packed, 11), Err(ChunkError::Sealed));
            assert_eq!(open_chunk(&key, 3, &name, &sealed, packed, 10), Err(ChunkError::Length), "not the slice the file has there");
            assert_eq!(open_chunk(&key, 3, &name, &sealed, !packed, 11).is_err(), true, "said to be compressed and is not, or the other way");
            let mut other = sealed.clone();
            other[0] ^= 1;
            assert_eq!(open_chunk(&key, 3, &name, &other, packed, 11), Err(ChunkError::Hash), "the store handed out other bytes");
            assert_eq!(chunk_path(&name).len(), 2 + 64);
        }
        // A chunk made to blow up: a mebibyte of zeros named as an 11-byte slice is refused at 12 bytes.
        let (name, sealed) = seal_chunk(&key, 0, &vec![0u8; CHUNK_PLAIN], true, true).unwrap();
        assert_eq!(open_chunk(&key, 0, &name, &sealed, true, 11), Err(ChunkError::Length));
    }
}
