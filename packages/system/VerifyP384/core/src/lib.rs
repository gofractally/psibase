//! What the `verify-384` service decides: ECDSA over secp384r1 (P-384)
//! with SHA-384, on the `p384` crate.
//!
//! - What is signed: the 32-byte transaction id as the message. The digest
//!   is SHA-384(id); the signature is verified against it.
//! - Key: exactly the DER SubjectPublicKeyInfo for the curve (id-ecPublicKey,
//!   secp384r1), holding an uncompressed (04 || X || Y, 97 bytes) or
//!   compressed (02/03 || X, 49 bytes) point: the convention of verify-r1's
//!   claims. Nothing else that a general DER parser would tolerate is
//!   accepted: no trailing bytes, no unused bits, no alternative identifier
//!   encodings, no hybrid points.
//! - Proof: r || s, 96 bytes, each in [1, n-1], and only the low-S form,
//!   s <= n/2 ((r, s) and (r, n - s) are both valid for the same message, so
//!   without this rule anyone could make a second encoding of a signature).
//!
//! Nothing here panics on any input: every refusal is an `Error`.
#![no_std]

use p384::ecdsa::signature::hazmat::PrehashVerifier;
use p384::ecdsa::{Signature, VerifyingKey};
use p384::elliptic_curve::scalar::IsHigh;
use sha2::{Digest, Sha384};

/// Why a claim and proof were refused. The texts are the ones verify-r1
/// gives for the same faults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The key is not the SubjectPublicKeyInfo of a secp384r1 key
    UnsupportedKey,
    /// The point is in a form that is not accepted, or is not on the curve
    InvalidKey,
    /// The proof is not 96 bytes, r or s is out of range, s is high, or
    /// the signature is not the key's over the message
    InvalidSignature,
}

impl Error {
    pub const fn text(self) -> &'static str {
        match self {
            Error::UnsupportedKey => "unsupported public key",
            Error::InvalidKey => "invalid public key",
            Error::InvalidSignature => "signature invalid",
        }
    }
}

/// The length of a proof: r || s
pub const PROOF_SIZE: usize = 96;

// AlgorithmIdentifier { id-ecPublicKey, namedCurve secp384r1 (1.3.132.0.34) }
const ALGORITHM: [u8; 18] = [
    0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04,
    0x00, 0x22,
];

/// If `spki` is exactly the DER SubjectPublicKeyInfo of a secp384r1 key,
/// the encoded point: 97 bytes (uncompressed, or the hybrid form that
/// `verify` goes on to refuse) or 49 bytes (compressed). Whether the point
/// is on the curve is not examined.
///
/// The same rules as `psibase::ec_point` has for the 256-bit curves:
/// SEQUENCE { algorithm, BIT STRING point }, lengths in one byte (the whole
/// is at most 120 bytes), no unused bits, nothing after it.
pub fn ec_point(spki: &[u8]) -> Option<&[u8]> {
    // outer SEQUENCE header, algorithm, BIT STRING header with zero unused bits
    let header = 2 + ALGORITHM.len() + 3;
    if spki.len() != header + 97 && spki.len() != header + 49 {
        return None;
    }
    let point_size = spki.len() - header;
    if spki[0] != 0x30 || spki[1] as usize != spki.len() - 2 {
        return None;
    }
    if spki[2..2 + ALGORITHM.len()] != ALGORITHM {
        return None;
    }
    let bits = &spki[2 + ALGORITHM.len()..];
    if bits[0] != 0x03 || bits[1] as usize != point_size + 1 || bits[2] != 0x00 {
        return None;
    }
    Some(&spki[header..])
}

/// Whether `proof` is `key`'s signature over the transaction id: what the
/// service answers.
pub fn verify(key: &[u8], id: &[u8; 32], proof: &[u8]) -> Result<(), Error> {
    verify_message(key, id, proof)
}

/// The same over a message of any length (the published test vectors sign
/// messages of every length; the service's message is always the 32-byte
/// transaction id).
pub fn verify_message(key: &[u8], message: &[u8], proof: &[u8]) -> Result<(), Error> {
    if proof.len() != PROOF_SIZE {
        return Err(Error::InvalidSignature);
    }
    let point = ec_point(key).ok_or(Error::UnsupportedKey)?;
    // No "hybrid" form (06/07 || X || Y), a third encoding of the same
    // point, and no other prefix.
    let prefix = if point.len() == 97 {
        0x04
    } else {
        0x02 | (point[0] & 1)
    };
    if point[0] != prefix {
        return Err(Error::InvalidKey);
    }
    // On the curve, coordinates below the field prime
    let key = VerifyingKey::from_sec1_bytes(point).map_err(|_| Error::InvalidKey)?;
    // r and s in [1, n-1]
    let signature = Signature::from_slice(proof).map_err(|_| Error::InvalidSignature)?;
    // The arithmetic accepts any s in [1, n-1].
    if bool::from(signature.s().is_high()) {
        return Err(Error::InvalidSignature);
    }
    let digest = Sha384::digest(message);
    key.verify_prehash(&digest, &signature)
        .map_err(|_| Error::InvalidSignature)
}
