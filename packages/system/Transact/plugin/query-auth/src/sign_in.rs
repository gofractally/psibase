//! THE SIGN-IN'S TRANSACTION, and what its proof is over
//! (gofractally/psibase#3275, `doc/consensus/claims.md`).
//!
//! A sign-in is never in a block and names none: its header carries the
//! flag "do not broadcast" and the index 0, and what the key signs has 32
//! zero bytes where a block's id would stand. Its budget is counted as any
//! transaction's: one check of a signature for each claim, under the pair
//! of the node's signing head.
//!
//! Nothing here calls the host: `lib.rs` asks for the root host, the claim,
//! the head and the proof.

use crate::bindings::host::types::types::Claim as HandedClaim;
use crate::packed_claim;
use psibase::{AccountNumber, Claim, SigningHead, Tapos, TimePointSec, Transaction, NO_BLOCK_ID};

/// The sign-in's claims: the one the user's auth plugin handed in, packed
/// with the hash of the code that checks it as it came
/// (`packed_claim::of`); none where the plugin gave none. A claim whose
/// checker is no whole hash gives no claims at all, and the reason: the
/// sign-in is not made without it.
pub fn claims(handed: Option<HandedClaim>) -> Result<Vec<Claim>, String> {
    Ok(handed
        .map(packed_claim::of)
        .transpose()?
        .into_iter()
        .collect())
}

/// The header's budget for a sign-in with `claims` claims: the pattern for
/// that many checks of a signature under the pair of the node's signing
/// head, which is asked for (`head`) only where there is a claim; without
/// one the budget is 0 and no head is needed. `None`: the chain's limit
/// does not cover them, and the sign-in is not made.
pub fn budget<E>(
    claims: usize,
    head: impl FnOnce() -> Result<SigningHead, E>,
) -> Result<Option<u16>, E> {
    if claims == 0 {
        return Ok(Some(0));
    }
    Ok(head()?.signature_budget(claims))
}

/// The sign-in of `user` to `app` on the network of `root_host`.
///
/// `nonce` goes into the action's data, beside the host: a sign-in is good
/// once, and its expiration is a whole second, so two of one account to one
/// app made within the same second would be the same bytes without it.
pub fn transaction(
    user: AccountNumber,
    app: AccountNumber,
    root_host: &str,
    nonce: u32,
    expiration: TimePointSec,
    claims: Vec<Claim>,
    budget: u16,
) -> Transaction {
    Transaction {
        tapos: Tapos {
            expiration,
            flags: Tapos::DO_NOT_BROADCAST_FLAG,
            refBlockIndex: 0,
            claimBudget: budget,
        },
        actions: vec![psibase::login_action(user, app, root_host, nonce)],
        claims,
    }
}

/// What the proof of a sign-in is over: the hash a key signs for a
/// transaction that names no block. Not the transaction's id.
pub fn proof_input(transaction: &Transaction) -> [u8; 32] {
    psibase::signed_hash(&NO_BLOCK_ID, &psibase::sha256(&psio::to_pssz(transaction))).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    // (The head of the vectors, under a pair that gives the budgets the
    // vectors' transactions state: 0x2000 for one claim, 0x4000 for two.)
    use crate::signing_head::tests::{case, head_of_the_vectors_budgets as head, unhex, vectors};

    const SIGN_IN: &str = "a sign-in: it names no block";

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    fn handed(checker: &[u8], raw_data: &[u8]) -> HandedClaim {
        HandedClaim {
            checker: checker.to_vec(),
            raw_data: raw_data.to_vec(),
        }
    }

    /// THE FAULT: the auth plugin's claim left out of the sign-in (nothing
    /// would sign it, and the node refuses it), or a claim made where the
    /// plugin gave none.
    ///
    /// (A packed claim is 36 as a u32, the 32 bytes, 36 as a u32, and the
    /// data: `claim` in the vectors' generator.)
    #[test]
    fn the_sign_ins_claims_are_the_auth_plugins_one_as_handed_in_or_none() {
        let hash: [u8; 32] = core::array::from_fn(|at| 0xc5 ^ at as u8);
        let key = [9, 8, 7];
        assert_eq!(
            [None, Some(handed(&hash, &key))].map(|given| claims(given).map(|claims| claims
                .iter()
                .map(|claim| psio::to_pssz(claim))
                .collect::<Vec<_>>())),
            [
                Ok(vec![]),
                Ok(vec![
                    [&[36, 0, 0, 0][..], &hash, &[36, 0, 0, 0], &key].concat()
                ])
            ]
        );
    }

    /// THE FAULT: the refusal passed over, and the sign-in made without
    /// the claim whose checker is no whole hash: signed by nothing, where
    /// the person should be told why no sign-in was made.
    #[test]
    fn a_claim_whose_checker_is_no_whole_hash_ends_the_sign_in() {
        assert_eq!(
            [8, 33].map(|length| claims(Some(handed(&vec![0xc5; length], &[9, 8, 7])))),
            [8, 33].map(|length| Err(packed_claim::not_a_hash(length)))
        );
    }

    /// THE FAULT: a sign-in made in the form before gofractally/psibase#3275
    /// (the number of the sign-in in the header, where the budget now is;
    /// the host alone in the action's data), or with a header that says it
    /// may be broadcast or names a block: no node takes it.
    #[test]
    fn the_sign_in_is_the_transaction_of_the_vectors() {
        let written = case(&vectors(), "transactions", SIGN_IN);
        let bytes = unhex(&written["transaction"]);
        // (The claim is the vector's own: the key is not this crate's.)
        let claims = psio::from_pssz::<Transaction>(&bytes).unwrap().claims;
        let budget = budget(claims.len(), || Ok::<_, ()>(head()))
            .unwrap()
            .unwrap();
        let made = transaction(
            account("alice"),
            account("transact"),
            "psibase.io",
            0x0102_0304,
            TimePointSec::from_ticks(1_800_000_008),
            claims,
            budget,
        );
        assert_eq!(psio::to_pssz(&made), bytes);
    }

    /// THE FAULT: the transaction's id handed to the key (as before
    /// gofractally/psibase#3275), or a block's id put where a sign-in has
    /// none: the node checks the proof against another hash and refuses.
    #[test]
    fn the_proof_is_over_the_signed_hash_for_no_block() {
        let written = case(&vectors(), "transactions", SIGN_IN);
        let it = psio::from_pssz::<Transaction>(&unhex(&written["transaction"])).unwrap();
        assert_eq!(proof_input(&it).to_vec(), unhex(&written["signedHash"]));
    }

    /// THE FAULT: the head asked for where no claim needs a budget (a
    /// request for nothing, and a sign-in that fails where the node gives
    /// no head), or a budget stated that is not the head's for the claims.
    #[test]
    fn the_budget_is_the_heads_for_the_claims_and_no_head_is_asked_without_one() {
        let mut asked = 0;
        let mut ask = |claims: usize| {
            budget(claims, || {
                asked += 1;
                Ok::<_, ()>(head())
            })
        };
        assert_eq!(
            ([ask(0), ask(1), ask(2)], asked),
            ([Ok(Some(0)), Ok(Some(0x2000)), Ok(Some(0x4000))], 2)
        );
    }

    /// THE FAULT: a sign-in made with a budget of 0, or of what the limit
    /// happens to allow, where the chain's limit does not cover its
    /// signature; or made with a budget of its own where the head could
    /// not be read.
    #[test]
    fn no_budget_where_the_limit_does_not_cover_the_claim_or_no_head_is_read() {
        let poor = SigningHead {
            claimGasLimit: 1,
            ..head()
        };
        assert_eq!(
            [
                budget(1, || Ok(poor)),
                budget(1, || Err("the node did not answer")),
            ],
            [Ok(None), Err("the node did not answer")]
        );
    }
}
