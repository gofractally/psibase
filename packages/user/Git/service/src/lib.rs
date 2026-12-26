//! Public Git signing keys. A registration is a statement by the sender about
//! its own account. It does not grant transaction authority, prove exclusive
//! possession of a key, or establish when a Git object was signed.

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    #[table(name = "KeyTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct KeyRow {
        pub account: AccountNumber,
        /// SHA-256 of the canonical key line, for the bounded database index.
        pub index: [u8; 32],
        /// OpenSSH public key without its optional comment.
        pub key: String,
        /// Block in which the sender endorsed this key.
        pub registered: u32,
        /// First block in which this key was revoked, or null if current.
        pub revoked: Option<u32>,
    }

    impl KeyRow {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, [u8; 32]) {
            (self.account, self.index)
        }
    }
    #[derive(
        Debug,
        Clone,
        psio::GraphqlObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct KeyRecord {
        pub account: AccountNumber,
        /// OpenSSH public key without its optional comment.
        pub key: String,
        /// Block in which the sender endorsed this key.
        pub registered: u32,
        /// First block in which this key was revoked, or null if current.
        pub revoked: Option<u32>,
    }
    impl From<KeyRow> for KeyRecord {
        fn from(row: KeyRow) -> Self {
            Self {
                account: row.account,
                key: row.key,
                registered: row.registered,
                revoked: row.revoked,
            }
        }
    }
}

const ALGORITHM: &str = "ecdsa-sha2-nistp256";

// RFC 5656 SSH strings: algorithm, curve identifier and a 65-byte SEC1 point.
const HEADER: &[u8] = b"\0\0\0\x13ecdsa-sha2-nistp256\0\0\0\x08nistp256\0\0\0\x41";

/// Keep exactly one identity per OpenSSH key, regardless of spaces or comment.
/// No authorized_keys options, alternate curves, compressed points or extra data.
fn canonical_key(input: &str) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};

    let line = input
        .strip_suffix("\r\n")
        .or_else(|| input.strip_suffix('\n'))
        .unwrap_or(input);
    if line.chars().any(|c| c.is_control() && c != '\t') {
        return None;
    }
    let mut fields = line.split_ascii_whitespace();
    if fields.next()? != ALGORITHM {
        return None;
    }
    let encoded = fields.next()?;
    if encoded.len() != 140 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    let point = bytes.strip_prefix(HEADER)?;
    if point.len() != 65 || point[0] != 4 {
        return None;
    }
    p256::PublicKey::from_sec1_bytes(point).ok()?;
    Some(format!("{ALGORITHM} {encoded}"))
}

#[psibase::service(name = "git", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::{KeyRecord, KeyRow, KeyTable};
    use psibase::*;

    fn public_key(input: &str) -> String {
        crate::canonical_key(input)
            .unwrap_or_else(|| abort_message("Expected one OpenSSH ecdsa-sha2-nistp256 public key"))
    }

    fn block() -> u32 {
        services::transact::Wrapper::call().currentBlock().blockNum
    }

    /// Endorse a public Git signing key for the sender. Rotation requires a fresh key.
    #[action]
    fn registerKey(key: String) {
        let account = get_sender();
        let key = public_key(&key);
        let index = sha256(key.as_bytes());
        let table = KeyTable::new();
        if table.get_index_pk().get(&(account, index)).is_some() {
            abort_message("This Git key was already registered or revoked");
        }
        table
            .put(&KeyRow {
                account,
                index,
                key,
                registered: block(),
                revoked: None,
            })
            .unwrap();
    }

    /// Permanently revoke a key for the sender while retaining its original record.
    #[action]
    fn revokeKey(key: String) {
        let uid = (get_sender(), sha256(public_key(&key).as_bytes()));
        let table = KeyTable::new();
        let mut record = table
            .get_index_pk()
            .get(&uid)
            .unwrap_or_else(|| abort_message("This Git key is not registered by the sender"));
        if record.revoked.is_some() {
            abort_message("This Git key is already revoked");
        }
        record.revoked = Some(block());
        table.put(&record).unwrap();
    }

    /// One public record, including any revocation, for an expected account and key.
    #[action]
    fn getKey(account: AccountNumber, key: String) -> Option<KeyRecord> {
        KeyTable::read()
            .get_index_pk()
            .get(&(account, sha256(public_key(&key).as_bytes())))
            .map(Into::into)
    }

    /// The account's current and revoked public keys.
    #[action]
    fn getKeys(account: AccountNumber) -> Vec<KeyRecord> {
        KeyTable::read()
            .get_index_pk()
            .range((account, [0; 32])..=(account, [255; 32]))
            .map(Into::into)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use p256::elliptic_curve::sec1::ToEncodedPoint;

    fn wire() -> Vec<u8> {
        let point = p256::AffinePoint::GENERATOR.to_encoded_point(false);
        [HEADER, point.as_bytes()].concat()
    }

    fn key(wire: &[u8]) -> String {
        format!("{ALGORITHM} {}", STANDARD.encode(wire))
    }

    #[test]
    fn comments_and_whitespace_do_not_create_distinct_keys() {
        let plain = key(&wire());
        assert_eq!(canonical_key(&plain).as_ref(), Some(&plain));
        let commented = format!("\t{}  Team laptop\r\n", plain.replace(' ', "\t"));
        assert_eq!(canonical_key(&commented), Some(plain));
    }

    #[test]
    fn reject_malformed_openssh_records_and_invalid_points() {
        let bytes = wire();
        let valid = key(&bytes);
        for invalid in [
            format!("no-pty {valid}"),
            format!("{valid}\n{valid}"),
            format!("{valid} comment\0"),
            valid.replace("ecdsa-sha2", "ECDSA-SHA2"),
            valid.trim_end_matches('=').to_owned(),
            key(&bytes[..bytes.len() - 1]),
            key(&[bytes.as_slice(), &[0]].concat()),
            key(&[HEADER, &[4][..], &[0; 64]].concat()),
        ] {
            assert!(canonical_key(&invalid).is_none());
        }
        for i in 0..=HEADER.len() {
            let mut malformed = bytes.clone();
            malformed[i] ^= 1;
            assert!(canonical_key(&key(&malformed)).is_none());
        }
    }
}
