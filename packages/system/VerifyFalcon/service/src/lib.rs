//! The `verify-fn5` service: verifies FN-DSA-512 (Falcon-512) signatures
//! (gofractally/psibase#2554). (`verify-fn512` is too long to be an account
//! name.)
//!
//! It follows a library's pre-standard reading of FN-DSA: keys and
//! signatures may stop verifying when the standard is published.
//!
//! A claim is the 897-byte verifying key and a proof is the 666-byte
//! signature over the transaction id as the message, with no pre-hashing
//! and the empty context. Every rule is in `verify_falcon_core`, which also
//! says what "FN-DSA" means while there is no standard; this is the
//! service's entry and nothing else.

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "verify-fn5")]
pub mod service {
    use psibase::*;

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        if let Err(why) = verify_falcon_core::verify(&claim.rawData, &transactionHash, &proof) {
            abort_message(why.text())
        }
        // What the node asks of a claim's code: exactly `true`
        true
    }
}

#[cfg(test)]
mod tests;
