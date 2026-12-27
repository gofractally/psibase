//! The `verify-k1` service: verifies ECDSA signatures over secp256k1 (K1).
//! The Rust form of `../../src/VerifyK1.cpp`, on the `k256` crate.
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
#[psibase::service(name = "verify-k1")]
pub mod service {
    use k256::ecdsa::signature::hazmat::PrehashVerifier;
    use k256::ecdsa::{Signature, VerifyingKey};
    use k256::elliptic_curve::scalar::IsHigh;
    use psibase::*;
    use psibase::{ec_point, KeyType};

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        check(proof.len() == 64, "signature invalid");
        let Some(point) = ec_point(&claim.rawData, KeyType::Secp256k1) else {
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
        // On the curve, coordinates below the field prime
        let Ok(key) = VerifyingKey::from_sec1_bytes(point) else {
            abort_message("invalid public key")
        };
        // r and s in [1, n-1]
        let Ok(signature) = Signature::from_slice(&proof) else {
            abort_message("signature invalid")
        };
        check(!bool::from(signature.s().is_high()), "signature invalid");
        check(
            key.verify_prehash(&transactionHash[..], &signature).is_ok(),
            "signature invalid",
        );
        // The node takes a claim only where its code returned `true`; a
        // refusal is an abort, above (doc/consensus/claims-build.md, 3.3).
        true
    }
}
