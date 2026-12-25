//! The `verify-384` service: verifies ECDSA signatures over secp384r1
//! (P-384) with SHA-384 (gofractally/psibase#2554). (The crate and the
//! package say `p384`; `verify-p384` is too long to be an account name.)
//!
//! A claim is the DER SubjectPublicKeyInfo of the key and a proof is the
//! 96-byte signature r || s, low S, over the transaction id as the message
//! (the digest that is signed is SHA-384 of the 32-byte id). Every rule is
//! in `verify_p384_core`, which is what the published vectors are run
//! against; this is the service's entry and nothing else.

#[allow(non_snake_case, unused_variables)]
#[psibase::service(name = "verify-384")]
pub mod service {
    use psibase::*;

    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        if let Err(why) = verify_p384_core::verify(&claim.rawData, &transactionHash, &proof) {
            abort_message(why.text())
        }
        // What the node asks of a claim's code: exactly `true`
        true
    }
}

#[cfg(test)]
mod tests;
