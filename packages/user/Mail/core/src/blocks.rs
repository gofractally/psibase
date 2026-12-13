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
/// The bytes of the file in a chunk (all but the last are full).
pub const CHUNK_PLAIN: usize = CHUNK_SEALED - 16;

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
/// nonce is used once.)
pub fn seal_chunk(key: &[u8; 32], index: u32, plain: &[u8]) -> Option<(Cid, Vec<u8>)> {
    if plain.is_empty() || plain.len() > CHUNK_PLAIN {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let sealed = cipher.encrypt(Nonce::from_slice(&nonce(index)), Payload { msg: plain, aad: AAD }).ok()?;
    Some((sha256(&[&sealed]), sealed))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkError {
    /// Not the bytes the message names.
    Hash,
    /// They do not open with the attachment's key at this place.
    Sealed,
}

/// A fetched chunk checked against its name in the message, and opened.
pub fn open_chunk(key: &[u8; 32], index: u32, named: &Cid, sealed: &[u8]) -> Result<Vec<u8>, ChunkError> {
    if sealed.len() > CHUNK_SEALED || sha256(&[sealed]) != *named {
        return Err(ChunkError::Hash);
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| ChunkError::Sealed)?;
    cipher.decrypt(Nonce::from_slice(&nonce(index)), Payload { msg: sealed, aad: AAD }).map_err(|_| ChunkError::Sealed)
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
        let (_, sealed) = seal_chunk(&[7; 32], 0, &vec![1u8; CHUNK_PLAIN]).unwrap();
        assert_eq!(sealed.len(), CHUNK_SEALED);
        assert!(seal_chunk(&[7; 32], 0, &vec![1u8; CHUNK_PLAIN + 1]).is_none());
    }

    #[test]
    fn a_chunk_opens_only_as_named_with_its_key_at_its_place() {
        let key = [7; 32];
        let (name, sealed) = seal_chunk(&key, 3, b"the minutes").unwrap();
        assert_eq!(open_chunk(&key, 3, &name, &sealed).unwrap(), b"the minutes");
        assert_eq!(open_chunk(&key, 4, &name, &sealed), Err(ChunkError::Sealed), "moved to another place in the file");
        assert_eq!(open_chunk(&[8; 32], 3, &name, &sealed), Err(ChunkError::Sealed));
        let mut other = sealed.clone();
        other[0] ^= 1;
        assert_eq!(open_chunk(&key, 3, &name, &other), Err(ChunkError::Hash), "the store handed out other bytes");
        assert_eq!(chunk_path(&name).len(), 2 + 64);
    }
}
