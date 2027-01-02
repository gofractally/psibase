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
        data[4..].copy_from_slice(&hash[..]);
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
            serviceRoot: [1; 32].into(),
            nativeRoot: [2; 32].into(),
            stateRoot: [0; 20],
            eventsRoots: None,
            headDelta: None,
        };
        assert_eq!(state.key(), [0, 0, 0]);
        let account = AccountNumber::from(0x1234_5678_9abc_def0u64);
        let mut expected = vec![0, 1, 0];
        expected.extend_from_slice(&account.value.to_be_bytes());
        assert_eq!(StateSignature::key_for(account), expected);
        let info = StateSignatureInfo::new(&state);
        assert_eq!(&info.data[..4], b"\x00\xce\xa8C");
        // An extensible record: a one-byte header (the size of the fixed
        // part, 84), then the three roots.
        let mut packed = vec![84u8];
        packed.extend_from_slice(&[1; 32]);
        packed.extend_from_slice(&[2; 32]);
        packed.extend_from_slice(&[0; 20]);
        assert_eq!(psio::to_pssz(&state), packed);
        assert_eq!(&info.data[4..], &sha256(&packed)[..]);
    }

    /// The checksum with the `events` databases (the owner, 2026-12-09:
    /// "Add the events databases to the signed state checksum, yes"): one
    /// more member at the end, three roots in the order of index threads
    /// 1 to 3; absent when the three databases are empty, and then the
    /// bytes are the ones a chain signed before.
    #[test]
    fn the_events_roots_are_there_only_when_there_is_a_row() {
        use crate::{EventsRoots, KvMerkle};
        let empty = KvMerkle::new().root();
        let mut old = vec![84u8];
        old.extend_from_slice(&[1; 32]);
        old.extend_from_slice(&[2; 32]);
        old.extend_from_slice(&[0; 20]);
        // No row: no member, the old bytes
        let none =
            StateChecksum::with_events([1; 32].into(), [2; 32].into(), [empty; 3], [0, 0, 0]);
        assert_eq!(
            none,
            StateChecksum::without_events([1; 32].into(), [2; 32].into())
        );
        assert_eq!(none.eventsRoots, None);
        assert_eq!(psio::to_pssz(&none), old);
        assert!(none.is_canonical());
        assert_eq!(psio::from_pssz::<StateChecksum>(&old).unwrap(), none);
        // A row in one database: all three roots, the empty ones too
        let some = StateChecksum::with_events(
            [1; 32].into(),
            [2; 32].into(),
            [empty, [7; 32].into(), empty],
            [0, 5, 0],
        );
        assert_eq!(
            some.eventsRoots,
            Some(EventsRoots {
                events1: empty,
                events2: [7; 32].into(),
                events3: empty
            })
        );
        assert!(some.is_canonical());
        // 182 bytes: the size of the fixed part (85: the three roots and an
        // offset of one byte), the three roots, the offset (85, from the
        // start of the fixed part), then the three roots of the events
        let mut packed = vec![85u8];
        packed.extend_from_slice(&[1; 32]);
        packed.extend_from_slice(&[2; 32]);
        packed.extend_from_slice(&[0; 20]);
        packed.push(85);
        packed.extend_from_slice(&empty[..]);
        packed.extend_from_slice(&[7; 32]);
        packed.extend_from_slice(&empty[..]);
        assert_eq!(packed.len(), 182);
        assert_eq!(psio::to_pssz(&some), packed);
        assert_eq!(psio::from_pssz::<StateChecksum>(&packed).unwrap(), some);
        assert_ne!(
            StateSignatureInfo::new(&some).data,
            StateSignatureInfo::new(&none).data
        );
        // Three empty roots written out: the same state said another
        // way, and not a checksum anyone takes
        let twice = StateChecksum {
            eventsRoots: Some(EventsRoots {
                events1: empty,
                events2: empty,
                events3: empty,
            }),
            headDelta: None,
            ..none.clone()
        };
        assert!(!twice.is_canonical());
        assert_ne!(psio::to_pssz(&twice), old);
    }

    /// `headDelta`: what names the state delta of the block the state is
    /// of. It is under the producers' signatures.
    #[test]
    fn the_head_delta_is_signed() {
        use crate::{KvMerkle, StateDeltaRef};
        let empty = KvMerkle::new().root();
        let named = StateDeltaRef {
            id: [3; 32].into(),
            size: 0x0102_0304,
        };
        let without = StateChecksum::without_events([1; 32].into(), [2; 32].into());
        let with = without.clone().with_head_delta(Some(named));
        assert!(with.is_canonical());
        // 127 bytes: the size of the fixed part (86: the three roots and
        // two offsets of one byte each), the three roots, the place of
        // eventsRoots (86: it is empty, it ends where headDelta begins),
        // the place of headDelta (86), then the id and the size
        let mut packed = vec![86u8];
        packed.extend_from_slice(&[1; 32]);
        packed.extend_from_slice(&[2; 32]);
        packed.extend_from_slice(&[0; 20]);
        packed.extend_from_slice(&[86, 86]);
        packed.extend_from_slice(&[3; 32]);
        packed.extend_from_slice(&0x0102_0304u64.to_le_bytes());
        assert_eq!(packed.len(), 127);
        assert_eq!(psio::to_pssz(&with), packed);
        assert_eq!(psio::from_pssz::<StateChecksum>(&packed).unwrap(), with);
        // With rows in an events database: 223 bytes, the three roots
        // before the id and the size
        let both = StateChecksum::with_events(
            [1; 32].into(),
            [2; 32].into(),
            [empty, [7; 32].into(), empty],
            [0, 5, 0],
        )
        .with_head_delta(Some(named));
        let mut packed = vec![86u8];
        packed.extend_from_slice(&[1; 32]);
        packed.extend_from_slice(&[2; 32]);
        packed.extend_from_slice(&[0; 20]);
        packed.extend_from_slice(&[86, 182]);
        packed.extend_from_slice(&empty[..]);
        packed.extend_from_slice(&[7; 32]);
        packed.extend_from_slice(&empty[..]);
        packed.extend_from_slice(&[3; 32]);
        packed.extend_from_slice(&0x0102_0304u64.to_le_bytes());
        assert_eq!(packed.len(), 223);
        assert_eq!(psio::to_pssz(&both), packed);
        assert_eq!(psio::from_pssz::<StateChecksum>(&packed).unwrap(), both);
        // Another delta, another size, or none: other bytes to sign
        let signed = |state: &StateChecksum| StateSignatureInfo::new(state).data;
        let mut other = named;
        other.size += 1;
        assert_ne!(signed(&with), signed(&without));
        assert_ne!(
            signed(&with),
            signed(&without.clone().with_head_delta(Some(other)))
        );
        other = named;
        other.id[31] ^= 1;
        assert_ne!(signed(&with), signed(&without.with_head_delta(Some(other))));
    }
}
