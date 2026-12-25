//! Generic BIP32 secp256k1 key isolation and ECDSA signing of an exact 32-byte digest.
//! No transactions, Bitcoin networks, addresses, fees, proofs or application policy.
use bip32::{ChildNumber, Prefix, XPrv, XPub};
use k256::ecdsa::{
    signature::hazmat::{PrehashSigner, PrehashVerifier},
    Signature,
};
pub type Result<T> = std::result::Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
/// The most children a derivation path has.
pub const MAX_PATH: usize = 8;
fn path(path: &[u32]) -> Result<Vec<ChildNumber>> {
    if path.len() > MAX_PATH {
        return Err("Derivation path limit".into());
    }
    path.iter()
        .map(|i| ChildNumber::new(*i, false).map_err(error))
        .collect()
}
fn private(seed: &str, key_id: u32, children: &[u32]) -> Result<XPrv> {
    let mut key = XPrv::new(hex::decode(seed).map_err(error)?).map_err(error)?;
    // Every owner receives its own hardened branch; child-private leaks cannot cross owner branches.
    key = key
        .derive_child(ChildNumber::new(key_id, true).map_err(error)?)
        .map_err(error)?;
    for child in path(children)? {
        key = key.derive_child(child).map_err(error)?;
    }
    Ok(key)
}
pub fn public_key(seed: &str, key_id: u32) -> Result<String> {
    Ok(private(seed, key_id, &[])?
        .public_key()
        .to_string(Prefix::XPUB))
}
pub fn child_public(root: &str, children: &[u32]) -> Result<String> {
    let mut key: XPub = root.parse().map_err(error)?;
    for child in path(children)? {
        key = key.derive_child(child).map_err(error)?;
    }
    Ok(hex::encode(key.to_bytes()))
}
pub fn valid_hash(hash: &str) -> Result<[u8; 32]> {
    hex::decode(hash)
        .map_err(error)?
        .try_into()
        .map_err(|_| "Expected a 32-byte digest".into())
}
pub fn sign(seed: &str, key_id: u32, children: &[u32], hash: &str) -> Result<String> {
    let key = private(seed, key_id, children)?;
    let signature: Signature = key
        .private_key()
        .sign_prehash(&valid_hash(hash)?)
        .map_err(error)?;
    Ok(hex::encode(
        signature.normalize_s().unwrap_or(signature).to_bytes(),
    ))
}
pub fn verify(public: &str, hash: &str, signature: &str) -> Result<()> {
    let key = k256::ecdsa::VerifyingKey::from_sec1_bytes(&hex::decode(public).map_err(error)?)
        .map_err(error)?;
    let sig = Signature::from_slice(&hex::decode(signature).map_err(error)?).map_err(error)?;
    if sig.normalize_s().is_some() {
        return Err("High-S signature rejected".into());
    }
    key.verify_prehash(&valid_hash(hash)?, &sig).map_err(error)
}

// ---------------------------------------------------------------------------
// A REQUEST AS THE CHAIN SAYS IT, PROVABLY
// ---------------------------------------------------------------------------
//
// `signhash.requestHash` says each request as a merkle event
// (`merkle.emit`): a leaf of (the emitter `signhash`, the key below, the
// value below) under the event root of its block's header. A provider's
// daemon signs a request only with that leaf's path to a block the
// producers made final (gofractally/psibase#2732), so what a daemon signs
// is what the chain asked for, whatever the node it asks says.

/// The first byte of the merkle key of a request's event. (A key is the
/// emitter's own name for an event; this byte leaves room for other kinds.)
pub const REQUEST_EVENT: u8 = 1;
/// How long the proof of a request's event is kept, in days: the most the
/// merkle service keeps one. A request nobody proved by then is no longer
/// provable, and is not signed.
pub const REQUEST_DAYS: u16 = 30;

/// The merkle key of the event of request `id`: [`REQUEST_EVENT`], then
/// the id's eight bytes, the highest first.
pub fn request_key(id: u64) -> [u8; 9] {
    let mut key = [REQUEST_EVENT; 9];
    key[1..].copy_from_slice(&id.to_be_bytes());
    key
}

/// THE VALUE OF A REQUEST'S EVENT: everything a provider's daemon signs
/// by. Bytes, never text: the digest is its 32 bytes and the public key
/// its 33 (SEC1, compressed). `provider` is the account's number.
#[derive(Clone, Debug, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct Requested {
    pub id: u64,
    pub key: u32,
    pub provider: u64,
    pub path: psio::pssz::BoundedList<u32, MAX_PATH>,
    pub digest: [u8; 32],
    pub public_key: [u8; 33],
}

impl Requested {
    /// The event's value: the record, packed.
    pub fn packed(&self) -> Vec<u8> {
        psio::to_pssz(self)
    }

    /// The record a value is, IF IT IS EXACTLY ONE: bytes that read as a
    /// record and are not the packing of what was read (bytes after it,
    /// another way of writing the same) are refused. A daemon signs by
    /// what this answers and by nothing else.
    pub fn read(value: &[u8]) -> Result<Self> {
        let read: Self =
            psio::from_pssz(value).map_err(|_| "Not a signing request's event".to_string())?;
        if read.packed() != value {
            return Err("Not a signing request's event".into());
        }
        Ok(read)
    }
}

/// A public key as an event carries it: the 33 bytes its hex text writes.
pub fn public_bytes(public: &str) -> Result<[u8; 33]> {
    hex::decode(public)
        .map_err(error)?
        .try_into()
        .map_err(|_| "Expected a 33-byte public key".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generic_prehash_signature_and_owner_branch_isolation() {
        let seed = "07".repeat(32);
        let root = public_key(&seed, 1).unwrap();
        let hash = "ab".repeat(32);
        let public = child_public(&root, &[0, 9]).unwrap();
        let sig = sign(&seed, 1, &[0, 9], &hash).unwrap();
        verify(&public, &hash, &sig).unwrap();
        assert!(verify(&public, &"ac".repeat(32), &sig).is_err());
        let other = child_public(&public_key(&seed, 2).unwrap(), &[0, 9]).unwrap();
        assert!(verify(&other, &hash, &sig).is_err());
        assert!(child_public(&root, &[1 << 31]).is_err());
        assert!(valid_hash("ab").is_err());
    }

    /// A REQUEST'S EVENT IS THESE BYTES, on the chain and in a daemon: the
    /// key a daemon finds it by, and the value it signs by. The value is
    /// read back only where it is exactly a record.
    ///
    /// The faults this catches: the key or the record written another way
    /// by one side than the other reads it (no request could be proven,
    /// or another one could); a value with bytes after the record, or one
    /// cut short, taken for a request.
    #[test]
    fn a_requests_event_is_these_bytes_and_is_read_only_exactly() {
        assert_eq!(request_key(1), [1, 0, 0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(
            request_key(0x0102_0304_0506_0708),
            [1, 1, 2, 3, 4, 5, 6, 7, 8]
        );
        let seed = "07".repeat(32);
        let public =
            public_bytes(&child_public(&public_key(&seed, 3).unwrap(), &[0, 9]).unwrap()).unwrap();
        let request = Requested {
            id: 0x0102_0304_0506_0708,
            key: 3,
            provider: 0x1112_1314_1516_1718,
            path: psio::pssz::BoundedList(vec![0, 9]),
            digest: [0xab; 32],
            public_key: public,
        };
        let packed = request.packed();
        assert_eq!(hex::encode(&packed), EXPECTED_PACKED, "the record's bytes");
        assert_eq!(packed.len(), 87 + 4 * 2);
        assert_eq!(Requested::read(&packed), Ok(request.clone()));
        // Not exactly a record: a byte more, a byte fewer, nothing.
        let mut longer = packed.clone();
        longer.push(0);
        assert!(Requested::read(&longer).is_err());
        assert!(Requested::read(&packed[..packed.len() - 1]).is_err());
        assert!(Requested::read(&[]).is_err());
        // A path of the most children packs; the record is bounded by it.
        let longest = Requested {
            path: psio::pssz::BoundedList((0..MAX_PATH as u32).collect()),
            ..request
        };
        assert_eq!(Requested::read(&longest.packed()), Ok(longest.clone()));
        assert_eq!(longest.packed().len(), 87 + 4 * MAX_PATH);
        assert!(public_bytes("ab").is_err());
    }
    /// The record above, packed: 87 bytes and four for each child of the
    /// path (119 at most).
    const EXPECTED_PACKED: &str = concat!(
        "56",               // the size of the fixed part: 86 bytes
        "0807060504030201", // id, the lowest byte first
        "03000000",         // key
        "1817161514131211", // provider
        "56",               // where the path begins, counted from the id
        "abababababababababababababababababababababababababababababababab", // digest
        "02b0301993099cdacadbb2fa0add4ff040a563cf50ed9fd0ba68fe68cd9f2e521d", // public key
        "00000000",         // the path: child 0,
        "09000000",         // and child 9
    );
}
