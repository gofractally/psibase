//! The `verify-r1` service: verifies ECDSA signatures over secp256r1 (R1,
//! P-256). The Rust form of `../../src/VerifyR1.cpp`, on the `p256` crate.
//!
//! A claim is a DER SubjectPublicKeyInfo and a proof is the 64-byte
//! signature r || s over the transaction hash.
//!
//! Accepted encodings (the same as the C++ service's):
//! - Keys: exactly the DER SubjectPublicKeyInfo for the curve, holding an
//!   uncompressed (04 || X || Y) or compressed (02/03 || X) point. Nothing
//!   else that a general DER parser would tolerate is accepted: no trailing
//!   bytes, no unused bits, no alternative identifier encodings, no hybrid
//!   points.
//! - Signatures: only the low-S form, s <= n/2.
//!
//! The checks are made in the C++ service's order, so that a claim and
//! proof with more than one fault are refused with the same text.

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "verify-r1")]
pub mod service {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    use p256::ecdsa::{Signature, VerifyingKey};
    use p256::elliptic_curve::scalar::IsHigh;
    use p256::elliptic_curve::PrimeField;
    use psibase::*;
    use psibase::{ec_point, KeyType};

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    // Whether s <= n/2 (an s that is not below n is not)
    fn is_low_s(s: &[u8]) -> bool {
        let mut bytes = p256::FieldBytes::default();
        bytes.copy_from_slice(s);
        match Option::<p256::Scalar>::from(p256::Scalar::from_repr(bytes)) {
            Some(s) => !bool::from(s.is_high()),
            None => false,
        }
    }

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        check(proof.len() == 64, "signature invalid");
        let Some(point) = ec_point(&claim.rawData, KeyType::Secp256r1) else {
            abort_message("unsupported public key")
        };
        // No "hybrid" form (06/07 || X || Y), a third encoding of the same
        // point, and no other prefix.
        let prefix = if point.len() == 65 {
            0x04
        } else {
            0x02 | (point[0] & 1)
        };
        check(point[0] == prefix, "invalid public key");
        // The arithmetic accepts any s in [1, n-1].
        check(is_low_s(&proof[32..]), "signature invalid");
        // On the curve, coordinates below the field prime
        let Ok(key) = VerifyingKey::from_sec1_bytes(point) else {
            abort_message("invalid public key")
        };
        // r and s in [1, n-1]
        let Ok(signature) = Signature::from_slice(&proof) else {
            abort_message("signature invalid")
        };
        check(
            key.verify_prehash(&transactionHash[..], &signature).is_ok(),
            "signature invalid",
        );
        // The node takes a claim only where its code returned `true`; a
        // refusal is an abort, above (doc/consensus/claims-build.md, 3.3).
        true
    }
}
