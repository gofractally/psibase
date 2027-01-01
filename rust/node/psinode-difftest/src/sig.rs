//! Checks signatures made by a node's software prover with a secp256k1
//! key: ECDSA over secp256k1 of the SHA-256 of the data, as 64 bytes
//! `r || s`. The claim's `rawData` is the key's SubjectPublicKeyInfo in
//! DER, which for a compressed secp256k1 key ends with the 33-byte point.
//! The key's type is asked of the key's own bytes: the code the claim
//! names is not looked at, and nothing of it is run.

use psibase::{sha256, Claim};

/// The DER prefix of a SubjectPublicKeyInfo holding a compressed secp256k1
/// point: SEQUENCE { SEQUENCE { id-ecPublicKey, secp256k1 }, BIT STRING }.
const K1_SPKI_PREFIX: [u8; 23] = [
    0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b,
    0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Valid,
    Invalid,
    /// Not a claim with a compressed secp256k1 key and a 64-byte signature.
    NotChecked,
}

/// Verifies `signature` over `data` (which is hashed here) for `claim`.
pub fn verify_k1(claim: &Claim, data: &[u8], signature: &[u8]) -> Verdict {
    if claim.rawData.len() != 56 || claim.rawData[..23] != K1_SPKI_PREFIX || signature.len() != 64 {
        return Verdict::NotChecked;
    }
    let Ok(key) = secp256k1::PublicKey::from_slice(&claim.rawData[23..]) else {
        return Verdict::Invalid;
    };
    let Ok(sig) = secp256k1::ecdsa::Signature::from_compact(signature) else {
        return Verdict::Invalid;
    };
    let digest = sha256(data);
    let message = secp256k1::Message::from_slice(&digest[..]).unwrap();
    match secp256k1::SECP256K1.verify_ecdsa(&message, &sig, &key) {
        Ok(()) => Verdict::Valid,
        Err(_) => Verdict::Invalid,
    }
}
