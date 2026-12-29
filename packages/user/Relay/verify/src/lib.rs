//! `verify-rly` (gofractally/psibase#2448; relay.md "A proof"): checks a
//! relay claim proof against its claim alone.
//!
//! A transaction's claim is 32 bytes: the SHA-256 of the pssz of a
//! `RelayClaim`. The claim proof holds that `RelayClaim` and its proof
//! (`ClaimProof`). This service requires that the claim in the proof
//! hashes to the transaction's claim, then checks the proof against it.
//!
//! The node runs `verifySys` for every claim of a transaction that names
//! this code by its hash, before the transaction runs, with the claim and
//! the claim proof beside it. A proof is right or wrong against its claim,
//! anywhere and at any time: this service reads no state (the node allows
//! verify code no database at all). `relay` then needs only the claim.
//! The code is told no name: the node enters it only for a claim that
//! names its hash, so it compares nothing of its own with the claim
//! (doc/consensus/claims-build.md, 5.6, place 3).
//!
//! A signature of the sending chain is checked by the code that chain's
//! own record names for the producer's key, by its hash: the call names
//! the 32 bytes, and what runs here is code of that hash or nothing
//! (place 4). Only that code's `true` is taken.
#![allow(non_snake_case)]

#[psibase::service(name = "verify-rly")]
#[allow(non_snake_case)]
pub mod service {
    use psibase::*;
    use relay_core::{
        check_block, check_block_events, check_checkpoint, check_descent, check_events, ClaimProof,
        RelayClaim, RelayProof, SignatureCheck,
    };

    /// What a producer's checker is refused with where it did not answer
    /// `true`: it returned something else, or nothing.
    const NOT_ACCEPTED: &str = "the claim's code did not accept the proof";

    /// EVERY SIGNATURE OF THE SENDING CHAIN'S PRODUCERS IS ASKED OF THE
    /// CODE ITS CLAIM NAMES, AND ONLY `true` IS TAKEN. The one place of
    /// this code that calls a checker: none of its three kinds of proof
    /// asks in a way of its own, and no answer is thrown away.
    fn ask_each(checks: Vec<SignatureCheck>) {
        for check in checks {
            if !verify_code_asks(
                &check.claim.verifier,
                &check.hash,
                &check.claim.rawData,
                &check.signature,
            ) {
                abort_message(NOT_ACCEPTED);
            }
        }
    }

    /// Fails unless `proof` proves `claim`. `transactionHash` is not
    /// used: what a relay claim says does not depend on the transaction
    /// that carries it.
    ///
    /// ACCEPTS BY RETURNING `true`, and in no other way: the node takes a
    /// claim's code as accepting only where it returns the one byte 01
    /// (doc/consensus/claims-build.md, H.3, V5). A run that ends without
    /// a value is refused with "the claim's code did not accept the
    /// proof", as this service was while it returned nothing
    /// (gofractally/psibase#3546). Every refusal above is an abort; the
    /// one `true` is the last line.
    #[action]
    fn verifySys(transactionHash: Checksum256, claim: Claim, proof: Vec<u8>) -> bool {
        let _ = transactionHash;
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
                ask_each(check_checkpoint(&claim, &proof).unwrap_or_else(|why| abort_message(why)));
            }
            (RelayClaim::Block(claim), RelayProof::Block(proof)) => {
                ask_each(check_block(&claim, &proof).unwrap_or_else(|why| abort_message(why)));
            }
            (RelayClaim::BlockEvents(claim), RelayProof::Events(proof)) => {
                check_block_events(&claim, &proof).unwrap_or_else(|why| abort_message(why));
            }
            (RelayClaim::Events(claim), RelayProof::Events(proof)) => {
                check_events(&claim, &proof).unwrap_or_else(|why| abort_message(why));
            }
            (RelayClaim::Descent(claim), RelayProof::Descent(proof)) => {
                ask_each(check_descent(&claim, &proof).unwrap_or_else(|why| abort_message(why)));
            }
            _ => abort_message("the claim proof is not of the claim's kind"),
        }
        true
    }
}
