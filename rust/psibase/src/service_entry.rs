//! What native code passes to the entry points of services
//! (C++ `psibase/serviceEntry.hpp`, `common/src/serviceEntry.cpp`).
#![allow(non_snake_case)]

// (`account!` names the crate)
use crate as psibase;
use crate::{
    AccountNumber, Action, Checksum256, Claim, MethodNumber, SignedTransaction, Transaction,
};

/// C++ `transactionServiceNum`.
pub const TRANSACTION_SERVICE: AccountNumber = crate::services::transact::SERVICE;

/// C++ `proxyServiceNum`: the local service that takes the node's HTTP
/// requests; native takes a `SocketIdentityRow` from its code only.
pub const PROXY_SERVICE: AccountNumber = psibase::account!("x-http");

/// C++ `runServiceNum`: the local service that posts runs; native takes a
/// `RunOriginRow` from its code only.
pub const RUN_SERVICE: AccountNumber = psibase::account!("x-run");

/// The argument of `transact`'s `processTransaction` export: the packed
/// transaction, as it is carried in the block.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
)]
pub struct ProcessTransactionArgs {
    pub transaction: psio::pssz::Nested<Transaction>,
}

/// The arguments of a verify service's `verifySys`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
)]
pub struct VerifyArgs {
    pub transactionHash: Checksum256,
    pub claim: Claim,
    pub proof: Vec<u8>,
}

/// The action native code runs to check one proof (C++ `makeVerify`): the
/// claim's service, method `verifySys`, the three arguments packed as a
/// tuple. The sender is the zero account.
pub fn make_verify(transactionHash: &Checksum256, claim: &Claim, proof: &[u8]) -> Action {
    Action {
        sender: AccountNumber::default(),
        service: claim.service,
        method: MethodNumber::from("verifySys"),
        rawData: psio::to_pssz(&(*transactionHash, claim.clone(), proof.to_vec())),
    }
}

/// The verify action for proof `i` of a transaction. `None` if the
/// transaction does not decode or has no such claim and proof (the C++
/// asserts).
pub fn make_verify_for(
    trx: &SignedTransaction,
    transactionHash: &Checksum256,
    i: usize,
) -> Option<Action> {
    make_verify_of(trx.transaction.bytes(), &trx.proofs, transactionHash, i)
}

/// [`make_verify_for`] for a transaction in a block's sections: the packed
/// transaction and its entry of the proofs section.
pub fn make_verify_of(
    transaction: &[u8],
    proofs: &[Vec<u8>],
    transactionHash: &Checksum256,
    i: usize,
) -> Option<Action> {
    let transaction: crate::Transaction = psio::from_pssz(transaction).ok()?;
    if proofs.len() != transaction.claims.len() {
        return None;
    }
    Some(make_verify(
        transactionHash,
        transaction.claims.get(i)?,
        proofs.get(i)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_arguments_are_the_record() {
        let claim = Claim {
            service: AccountNumber::from(7u64),
            rawData: vec![1, 2, 3],
        };
        let action = make_verify(&[9; 32], &claim, &[4, 5]);
        assert_eq!(action.service, claim.service);
        assert_eq!(action.sender, AccountNumber::default());
        // The tuple the C++ packs and the struct a service unpacks are the
        // same bytes.
        let args = VerifyArgs {
            transactionHash: [9; 32],
            claim,
            proof: vec![4, 5],
        };
        assert_eq!(action.rawData, psio::to_pssz(&args));
        assert_eq!(
            psio::from_pssz::<VerifyArgs>(&action.rawData).unwrap(),
            args
        );
    }
}
