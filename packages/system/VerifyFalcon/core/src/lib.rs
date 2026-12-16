//! What the `verify-fn5` service decides: FN-DSA-512 (Falcon-512)
//! signatures, on the `fn-dsa-vrfy` crate.
//!
//! - What is signed: the 32-byte transaction id as the message, as it is
//!   (no pre-hashing: the library's `HASH_ID_RAW`), with the empty domain
//!   separation context.
//! - Key: the scheme's own encoding of a verifying key of degree 512, 897
//!   bytes: the byte 0x09, then the 512 coefficients in 14 bits each. No
//!   SubjectPublicKeyInfo is put around it: no algorithm identifier has
//!   been assigned to FN-DSA.
//! - Proof: the scheme's own encoding of a signature of degree 512, 666
//!   bytes: the byte 0x39, the 40-byte nonce, the compressed polynomial,
//!   zeros to the end. The library accepts one encoding of a key and one of
//!   a signature.
//!
//! Keys and signatures of any other degree (FN-DSA-1024, the test degrees)
//! are refused.
//!
//! NOT YET A STANDARD. No FN-DSA standard, final or draft, was published
//! when `fn-dsa-vrfy` 0.4.0 was (July 2026); the crate implements what its
//! author expects the draft to say and warns that keys and signatures may
//! stop being accepted by a later version. This is therefore not Falcon as
//! submitted to NIST (round 3) either: the message is hashed with a hash of
//! the key and with the context, and the published round-3 answers do not
//! verify here. When the standard is published, what this service accepts
//! has to be decided again.
//!
//! Nothing here panics on any input: every refusal is an `Error`.
#![no_std]

use fn_dsa_vrfy::{DomainContext, VerifyingKey, VerifyingKey512, HASH_ID_RAW};

/// Why a claim and proof were refused
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The key is not 897 bytes that begin as a key of degree 512 does
    UnsupportedKey,
    /// The key is not the encoding of 512 coefficients below the modulus
    InvalidKey,
    /// The proof is not 666 bytes, is not the encoding of a signature, or
    /// is not the key's signature over the message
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

/// The length of a verifying key of degree 512
pub const KEY_SIZE: usize = 897;
/// The length of a signature of degree 512
pub const PROOF_SIZE: usize = 666;
// The first byte of a verifying key of degree 512: log2 of the degree
const KEY_HEADER: u8 = 9;

/// Whether `proof` is `key`'s signature over the transaction id: what the
/// service answers.
pub fn verify(key: &[u8], id: &[u8; 32], proof: &[u8]) -> Result<(), Error> {
    verify_message(key, b"", id, proof)
}

/// The same over a message of any length and with a domain separation
/// context (the library's known answers have both; the service's message is
/// always the 32-byte transaction id and its context is always empty).
pub fn verify_message(
    key: &[u8],
    context: &[u8],
    message: &[u8],
    proof: &[u8],
) -> Result<(), Error> {
    if proof.len() != PROOF_SIZE {
        return Err(Error::InvalidSignature);
    }
    if key.len() != KEY_SIZE || key[0] != KEY_HEADER {
        return Err(Error::UnsupportedKey);
    }
    // (a context is at most 255 bytes; the library asserts it)
    if context.len() > 255 {
        return Err(Error::InvalidSignature);
    }
    // Degree 512 only, and every coefficient below the modulus
    let key = VerifyingKey512::decode(key).ok_or(Error::InvalidKey)?;
    if key.verify(proof, &DomainContext(context), &HASH_ID_RAW, message) {
        Ok(())
    } else {
        Err(Error::InvalidSignature)
    }
}
