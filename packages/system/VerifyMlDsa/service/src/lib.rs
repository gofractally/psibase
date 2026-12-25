//! The `verify-mld` service: verifies ML-DSA-44 and ML-DSA-65 signatures
//! (FIPS 204; gofractally/psibase#2554). (`verify-mldsa` is too long to be
//! an account name.)
//!
//! A claim is the DER SubjectPublicKeyInfo of the key and a proof is the
//! signature of the key's parameter set over the transaction id as the
//! message, with the empty context. Every rule is in `verify_mldsa_core`,
//! which is what the published vectors are run against; this is the
//! service's entry and nothing else.

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "verify-mld")]
pub mod service {
    use psibase::*;

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        if let Err(why) = verify_mldsa_core::verify(&claim.rawData, &transactionHash, &proof) {
            abort_message(why.text())
        }
        // What the node asks of a claim's code: exactly `true`
        true
    }
}

#[cfg(test)]
mod tests;
