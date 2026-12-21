//! A ROW, SEALED FOR ITS PLACE. No host here: bytes in, bytes out.
//!
//! THE FORMAT (version 1; `tests/vectors.rs` holds it to bytes worked out
//! with another library):
//!
//! - a row's PLACE is its table's name and the key it is kept under;
//!   `digest = SHA-256("psibase device-store/1/place" | u32 LE of the
//!   name's length | the name | the key)`;
//! - the row's key is `HKDF-SHA-256(no salt, the store secret, info =
//!   "psibase device-store/1/row" | digest)`, 32 bytes;
//! - a sealed row is `nonce (12 bytes) | AES-256-GCM(row key, nonce,
//!   the plain bytes, AAD = digest)`, the tag (16 bytes) last.
//!
//! So a row opens only under the secret it was sealed with and only at the
//! place it was written for: moved to another table or another key, or
//! changed in one bit, it does not open.
//!
//! WHAT THE PLAIN BYTES ARE is not this module's: [`crate::rows`] seals a
//! row's own key with what the row holds, and the bound here has room for
//! both ([`MAX_SEALED`]).
//!
//! WHAT A ROW IS KEPT UNDER ([`kept_under`]): the first 16 bytes of
//! `SHA-256("psibase device-store/1/rowkey" | the store secret | u32 LE of
//! the table name's length | the name | the row's own key)`. Without the
//! secret it says nothing of the row's own key (an account, an id).

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const DOMAIN_PLACE: &[u8] = b"psibase device-store/1/place";
const DOMAIN_ROW: &[u8] = b"psibase device-store/1/row";
const DOMAIN_KEPT: &[u8] = b"psibase device-store/1/rowkey";

/// The most one row holds.
pub const MAX_PLAIN: usize = 1024 * 1024;
/// The most a row's own key is.
pub const MAX_OWN: usize = 1024;
/// The most that is sealed as one row: what the row holds and, before it,
/// its own key and the two bytes of that key's length ([`crate::rows`]).
pub const MAX_SEALED: usize = 2 + MAX_OWN + MAX_PLAIN;
/// What sealing adds: the nonce and the tag.
pub const OVERHEAD: usize = 12 + 16;
/// The bytes a row is kept under.
pub const KEPT_UNDER: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealError {
    /// More than [`MAX_SEALED`] bytes, or a table name too long to say.
    TooLarge,
    /// Not a sealed row, or not the row of this table and key under this secret.
    Tampered,
}

fn place(
    secret: &[u8; 32],
    table: &str,
    key: &[u8],
) -> Result<([u8; 32], Zeroizing<[u8; 32]>), SealError> {
    let length = u32::try_from(table.len()).map_err(|_| SealError::TooLarge)?;
    let digest: [u8; 32] = Sha256::new()
        .chain_update(DOMAIN_PLACE)
        .chain_update(length.to_le_bytes())
        .chain_update(table.as_bytes())
        .chain_update(key)
        .finalize()
        .into();
    let mut row_key = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(None, secret)
        .expand_multi_info(&[DOMAIN_ROW, &digest], &mut *row_key)
        .expect("32 bytes is a valid HKDF length");
    Ok((digest, row_key))
}

/// Seals `plain` for the row kept under `key` in `table`. `nonce` must be
/// fresh random bytes for every write.
pub fn seal_row(
    secret: &[u8; 32],
    table: &str,
    key: &[u8],
    plain: &[u8],
    nonce: &[u8; 12],
) -> Result<Vec<u8>, SealError> {
    if plain.len() > MAX_SEALED {
        return Err(SealError::TooLarge);
    }
    let (digest, row_key) = place(secret, table, key)?;
    let cipher = Aes256Gcm::new_from_slice(&*row_key).expect("32-byte key");
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: plain,
                aad: &digest,
            },
        )
        .map_err(|_| SealError::TooLarge)?;
    let mut row = Vec::with_capacity(12 + sealed.len());
    row.extend_from_slice(nonce);
    row.extend_from_slice(&sealed);
    Ok(row)
}

/// What [`seal_row`] sealed for this table and key under this secret.
pub fn open_row(
    secret: &[u8; 32],
    table: &str,
    key: &[u8],
    row: &[u8],
) -> Result<Vec<u8>, SealError> {
    if row.len() < OVERHEAD || row.len() > MAX_SEALED + OVERHEAD {
        return Err(SealError::Tampered);
    }
    let (nonce, sealed) = row.split_at(12);
    let (digest, row_key) = place(secret, table, key).map_err(|_| SealError::Tampered)?;
    let cipher = Aes256Gcm::new_from_slice(&*row_key).expect("32-byte key");
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: sealed,
                aad: &digest,
            },
        )
        .map_err(|_| SealError::Tampered)
}

/// The 16 bytes the row with the key `own` (its own: an account, an id) is
/// kept under in `table`.
pub fn kept_under(secret: &[u8; 32], table: &str, own: &[u8]) -> [u8; KEPT_UNDER] {
    let digest = Sha256::new()
        .chain_update(DOMAIN_KEPT)
        .chain_update(secret)
        .chain_update((table.len() as u32).to_le_bytes())
        .chain_update(table.as_bytes())
        .chain_update(own)
        .finalize();
    let mut out = [0u8; KEPT_UNDER];
    out.copy_from_slice(&digest[..KEPT_UNDER]);
    out
}
