//! What the `verify-mld` service decides: ML-DSA-44 and ML-DSA-65
//! signatures (FIPS 204), on the `ml-dsa` crate.
//!
//! - What is signed: the 32-byte transaction id as the message, with the
//!   empty context: `ML-DSA.Verify` (FIPS 204, Algorithm 3), the "pure"
//!   form. A signature over a pre-hashed message (HashML-DSA) is another
//!   scheme's and is refused.
//! - Key: exactly the DER SubjectPublicKeyInfo of an ML-DSA-44 or ML-DSA-65
//!   public key (RFC 9881: the algorithm identifier id-ml-dsa-44 or
//!   id-ml-dsa-65 without parameters, then the 1312 or 1952 bytes of the
//!   key of FIPS 204): the convention of verify-r1's claims. Each is one
//!   fixed prefix and the key; nothing else that a general DER parser would
//!   tolerate is accepted. The key says which parameter set the signature
//!   is verified with. (Every string of the right length is the encoding of
//!   a public key in FIPS 204: there is no "invalid" key.)
//! - Proof: the signature of FIPS 204, 2420 bytes (ML-DSA-44) or 3309 bytes
//!   (ML-DSA-65), of the key's parameter set.
//!
//! ML-DSA-87 is not accepted.
//!
//! Nothing here panics on any input: every refusal is an `Error`.
#![no_std]

use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, MlDsa44, MlDsa65, MlDsaParams, Signature, VerifyingKey,
};

/// Why a claim and proof were refused
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The key is not the SubjectPublicKeyInfo of an ML-DSA-44 or ML-DSA-65
    /// key
    UnsupportedKey,
    /// The proof is not the length of a signature of the key's parameter
    /// set, is not the encoding of a signature, or is not the key's
    /// signature over the message
    InvalidSignature,
}

impl Error {
    pub const fn text(self) -> &'static str {
        match self {
            Error::UnsupportedKey => "unsupported public key",
            Error::InvalidSignature => "signature invalid",
        }
    }
}

/// SEQUENCE { SEQUENCE { OID id-ml-dsa-44 (2.16.840.1.101.3.4.3.17) },
/// BIT STRING (no unused bits) of 1312 bytes }: what precedes the key
pub const SPKI_44: [u8; 22] = [
    0x30, 0x82, 0x05, 0x32, 0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03,
    0x11, 0x03, 0x82, 0x05, 0x21, 0x00,
];
/// The same for id-ml-dsa-65 (2.16.840.1.101.3.4.3.18) and 1952 bytes
pub const SPKI_65: [u8; 22] = [
    0x30, 0x82, 0x07, 0xb2, 0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03,
    0x12, 0x03, 0x82, 0x07, 0xa1, 0x00,
];

/// Whether `proof` is `key`'s signature over the transaction id: what the
/// service answers.
pub fn verify(key: &[u8], id: &[u8; 32], proof: &[u8]) -> Result<(), Error> {
    verify_message(key, b"", id, proof)
}

/// The same over a message of any length and with a context (the published
/// test vectors have both; the service's message is always the 32-byte
/// transaction id and its context is always empty).
pub fn verify_message(
    key: &[u8],
    context: &[u8],
    message: &[u8],
    proof: &[u8],
) -> Result<(), Error> {
    if let Some(key) = key.strip_prefix(&SPKI_44) {
        verify_with::<MlDsa44>(key, context, message, proof)
    } else if let Some(key) = key.strip_prefix(&SPKI_65) {
        verify_with::<MlDsa65>(key, context, message, proof)
    } else {
        Err(Error::UnsupportedKey)
    }
}

fn verify_with<P: MlDsaParams>(
    key: &[u8],
    context: &[u8],
    message: &[u8],
    proof: &[u8],
) -> Result<(), Error> {
    // Each is refused unless it is exactly as long as the parameter set says.
    let key = EncodedVerifyingKey::<P>::try_from(key).map_err(|_| Error::UnsupportedKey)?;
    let proof = EncodedSignature::<P>::try_from(proof).map_err(|_| Error::InvalidSignature)?;
    // (a context is at most 255 bytes)
    if context.len() > 255 {
        return Err(Error::InvalidSignature);
    }
    // The hints in their one encoding, the response within its bound
    let signature = Signature::<P>::decode(&proof).ok_or(Error::InvalidSignature)?;
    let key = VerifyingKey::<P>::decode(&key);
    if key.verify_with_context(message, context, &signature) {
        Ok(())
    } else {
        Err(Error::InvalidSignature)
    }
}
