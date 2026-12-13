//! `verify-rly` (gofractally/psibase#2448; relay.md "A proof"): checks a
//! relay claim proof against its claim alone.
//!
//! A transaction's claim is 32 bytes: the SHA-256 of the pssz of a
//! `RelayClaim`. The claim proof holds that `RelayClaim` and its proof
//! (`ClaimProof`). This service requires that the claim in the proof
//! hashes to the transaction's claim, then checks the proof against it.
//!
//! The node runs `verifySys` for every claim of a transaction that names
//! this service, before the transaction runs, with the claim and the claim
//! proof beside it. A proof is right or wrong against its claim, anywhere
//! and at any time: this service reads no state (the node allows a verify
//! service no database at all). `relay` then needs only the claim.
//!
//! A signature of the sending chain is checked by calling the local verify
//! service its key names (`verify-k1` for a secp256k1 key).
#![allow(non_snake_case)]

#[psibase::service(name = "verify-rly")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::services::verify_k1;
    use psibase::*;
    use relay_core::{
        check_block, check_block_events, check_checkpoint, check_descent, check_events, ClaimProof,
        RelayClaim, RelayProof, VERIFY_RELAY,
    };

    /// Fails unless `proof` proves `claim`. `transactionHash` is not
    /// used: what a relay claim says does not depend on the transaction
    /// that carries it.
    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) {
        let _ = transactionHash;
        if claim.service != VERIFY_RELAY {
            abort_message("the claim is not one of relay's");
        }
        let Ok(ClaimProof {
            claim: relay_claim,
            proof,
        }) = psio::from_pssz::<ClaimProof>(&proof)
        else {
            abort_message("the claim proof is not one of relay's");
        };
        // The claim proven must be the claim made: the transaction's
        // claim is the digest of exactly these bytes.
        if claim.rawData[..] != relay_claim.digest()[..] {
            abort_message("the claim proof is for another claim than the transaction's");
        }
        match (relay_claim, proof) {
            (RelayClaim::Checkpoint(claim), RelayProof::Checkpoint(proof)) => {
                let checks =
                    check_checkpoint(&claim, &proof).unwrap_or_else(|why| abort_message(why));
                // Each fails the transaction if the signature is not the key's.
                for check in checks {
                    verify_k1::Wrapper::call_to(check.claim.service).verifySys(
                        check.hash,
                        check.claim,
                        check.signature,
                    );
                }
            }
            (RelayClaim::Block(claim), RelayProof::Block(proof)) => {
                let checks = check_block(&claim, &proof).unwrap_or_else(|why| abort_message(why));
                for check in checks {
                    verify_k1::Wrapper::call_to(check.claim.service).verifySys(
                        check.hash,
                        check.claim,
                        check.signature,
                    );
                }
            }
            (RelayClaim::BlockEvents(claim), RelayProof::Events(proof)) => {
                check_block_events(&claim, &proof).unwrap_or_else(|why| abort_message(why));
            }
            (RelayClaim::Events(claim), RelayProof::Events(proof)) => {
                check_events(&claim, &proof).unwrap_or_else(|why| abort_message(why));
            }
            (RelayClaim::Descent(claim), RelayProof::Descent(proof)) => {
                let checks = check_descent(&claim, &proof).unwrap_or_else(|why| abort_message(why));
                for check in checks {
                    verify_k1::Wrapper::call_to(check.claim.service).verifySys(
                        check.hash,
                        check.claim,
                        check.signature,
                    );
                }
            }
            _ => abort_message("the claim proof is not of the claim's kind"),
        }
    }
}
