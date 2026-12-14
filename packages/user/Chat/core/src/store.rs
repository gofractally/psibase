//! Rows of the local store: AES-256-GCM under a key derived from the store
//! key for the row's place, with the place (table, key) as AAD. A row
//! opens only where it was written.

use crate::keys::digest;
use crate::wire::{self, Row, RowAad, MAX_ROW};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

pub const INFO_ROW: &[u8] = b"psibase chat/1/row";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// The table name, the key or the value is over its bound.
    TooLarge,
    /// Not a row, or not the row of this table and key under this store key.
    Tampered,
}

/// The AAD (SHA-256 of pssz(RowAad)) and the row key
/// (HKDF(store key, info = "psibase chat/1/row" | that digest)).
fn place(
    store_key: &[u8; 32],
    table: &str,
    key: &[u8],
) -> Result<([u8; 32], Zeroizing<[u8; 32]>), StoreError> {
    let aad = wire::pack(&RowAad {
        table: table.to_string(),
        key: key.to_vec(),
    })
    .map_err(|_| StoreError::TooLarge)?;
    let aad = digest(b"", &aad);
    let mut row_key = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(None, store_key)
        .expand_multi_info(&[INFO_ROW, &aad], &mut *row_key)
        .expect("32 bytes is a valid HKDF length");
    Ok((aad, row_key))
}

/// Seals `plain` for the row `key` of `table`. `nonce` must be fresh
/// random bytes for every write. The result is a packed `wire::Row`.
pub fn seal_row(
    store_key: &[u8; 32],
    table: &str,
    key: &[u8],
    plain: &[u8],
    nonce: &[u8; 12],
) -> Result<Vec<u8>, StoreError> {
    if plain.len() + 16 > MAX_ROW {
        return Err(StoreError::TooLarge);
    }
    let (aad, row_key) = place(store_key, table, key)?;
    let cipher = Aes256Gcm::new_from_slice(&*row_key).expect("32-byte key");
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: plain,
                aad: &aad,
            },
        )
        .map_err(|_| StoreError::TooLarge)?;
    wire::pack(&Row {
        nonce: *nonce,
        sealed,
    })
    .map_err(|_| StoreError::TooLarge)
}

pub fn open_row(
    store_key: &[u8; 32],
    table: &str,
    key: &[u8],
    row: &[u8],
) -> Result<Vec<u8>, StoreError> {
    let row = wire::unpack::<Row>(row).map_err(|_| StoreError::Tampered)?;
    let (aad, row_key) = place(store_key, table, key)?;
    let cipher = Aes256Gcm::new_from_slice(&*row_key).expect("32-byte key");
    cipher
        .decrypt(
            Nonce::from_slice(&row.nonce),
            Payload {
                msg: &row.sealed,
                aad: &aad,
            },
        )
        .map_err(|_| StoreError::Tampered)
}
