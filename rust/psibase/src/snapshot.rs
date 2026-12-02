//! The records of a snapshot (C++ `psibase/SnapshotHeader.hpp`).
//!
//! `StateChecksum` and `StateSignature` are in `native_tables.rs`, where
//! they were before the node port; this module adds the rest.

use crate::{sha256, AccountNumber, Checksum256, StateChecksum, StateSignature};

/// The first eight bytes of a snapshot file: two `u32` in the byte order of
/// the host that wrote it (little-endian on every supported host).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotHeader {
    pub magic: u32,
    pub version: u32,
}

impl SnapshotHeader {
    pub const MAGIC: u32 = 0x7388_cf00;
    pub const VERSION: u32 = 0;
}

impl Default for SnapshotHeader {
    fn default() -> Self {
        SnapshotHeader {
            magic: Self::MAGIC,
            version: Self::VERSION,
        }
    }
}

pub const PRIMARY_INDEX: u8 = 0;

/// The "database" number of the rows of a snapshot file's footer.
pub const SNAPSHOT_FOOTER_ID: u32 = 0xffff_ffff;

impl StateChecksum {
    pub const TABLE: u16 = 0;
    /// The key of the checksum in a snapshot footer.
    pub fn key(&self) -> Vec<u8> {
        psio::to_key(&(Self::TABLE, PRIMARY_INDEX))
    }
}

impl StateSignature {
    pub const TABLE: u16 = 1;
    /// The key of the signature in a snapshot footer.
    pub fn key(&self) -> Vec<u8> {
        psio::to_key(&(Self::TABLE, PRIMARY_INDEX, self.account))
    }
    pub fn key_for(account: AccountNumber) -> Vec<u8> {
        psio::to_key(&(Self::TABLE, PRIMARY_INDEX, account))
    }
}

/// What a producer signs for a state checksum: `00 ce a8 'C'` then
/// `sha256(pssz(StateChecksum))` (C++ `StateSignatureInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateSignatureInfo {
    pub data: [u8; 36],
}

impl StateSignatureInfo {
    pub fn new(state: &StateChecksum) -> Self {
        let hash: Checksum256 = sha256(&psio::to_pssz(state));
        let mut data = [0u8; 36];
        data[..4].copy_from_slice(&[0x00, 0xce, 0xa8, b'C']);
        data[4..].copy_from_slice(&hash);
        StateSignatureInfo { data }
    }
}

impl AsRef<[u8]> for StateSignatureInfo {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

/// The footer of a snapshot file (C++ `SnapshotFooter`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotFooter {
    pub hash: Option<StateChecksum>,
    pub signatures: Vec<StateSignature>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_keys() {
        let state = StateChecksum {
            serviceRoot: [1; 32],
            nativeRoot: [2; 32],
        };
        assert_eq!(state.key(), [0, 0, 0]);
        let account = AccountNumber::from(0x1234_5678_9abc_def0u64);
        let mut expected = vec![0, 1, 0];
        expected.extend_from_slice(&account.value.to_be_bytes());
        assert_eq!(StateSignature::key_for(account), expected);
        let info = StateSignatureInfo::new(&state);
        assert_eq!(&info.data[..4], b"\x00\xce\xa8C");
        // An extensible record: a one-byte header (the size of the fixed
        // part, 64), then the two roots.
        let mut packed = vec![64u8];
        packed.extend_from_slice(&[1; 32]);
        packed.extend_from_slice(&[2; 32]);
        assert_eq!(psio::to_pssz(&state), packed);
        assert_eq!(&info.data[4..], &sha256(&packed));
    }
}
