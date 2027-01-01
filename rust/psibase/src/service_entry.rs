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

/// What an action that names code by its hash is refused with where its
/// `service` is not 0 (doc/consensus/claims-build.md, H.5): at the root of
/// a verify run, in a call by verify code, in a service's question.
pub const BY_HASH_HAS_SERVICE_0: &str = "an action that names code by its hash has service 0";

/// What a verify run's root action is refused with where its `sender` is
/// not 0: code named by its hash is told nothing of who called it.
pub const VERIFY_RUN_HAS_SENDER_0: &str = "a verify run has sender 0";

/// What an action that names code is refused with where its data is
/// shorter than a hash: the same three places.
pub const BY_HASH_HAS_THE_HASH: &str =
    "an action that names code has the code's 32-byte hash before its arguments";

/// AN ACTION THAT NAMES CODE BY ITS HASH, and no account
/// (doc/consensus/claims-build.md, H.5), AS IT IS ENTERED: `sender` 0,
/// `service` 0, the method, and as data the 32 bytes of the code's hash
/// followed by the arguments. A trace records this action; the code is
/// handed the same action without the 32 bytes ([`code_named`] gives
/// both parts).
///
/// THE ONE PLACE THAT FORMS SUCH AN ACTION, for everything written in
/// Rust: the entry of a claim's code ([`make_verify`]), a call by verify
/// code, a service's question (which then writes its own account as the
/// sender, as the rule of every call asks of it), a test's own method. No
/// other line writes `service` 0 beside a hash.
pub fn action_by_hash(code_hash: &Checksum256, method: MethodNumber, arguments: &[u8]) -> Action {
    let mut data = Vec::with_capacity(code_hash.len() + arguments.len());
    data.extend_from_slice(&code_hash[..]);
    data.extend_from_slice(arguments);
    Action {
        sender: AccountNumber::default(),
        service: AccountNumber::default(),
        method,
        rawData: data,
    }
}

/// THE CODE AN ACTION BY HASH NAMES, and the arguments the code is handed:
/// the first 32 bytes of the action's data, and what follows them. Refused
/// where the action's `service` is not 0 ([`BY_HASH_HAS_SERVICE_0`]) or its
/// data is shorter than 32 bytes ([`BY_HASH_HAS_THE_HASH`]), in that
/// order. The sender is not asked here: a service's question carries the
/// asker's account ([`verify_run_names`] asks it of a run's root).
///
/// THE ONE PLACE THAT TAKES THE HASH OUT, for everything written in Rust:
/// no other line reads 32 bytes off the front of an action's data.
pub fn code_named(action: &Action) -> Result<(Checksum256, &[u8]), &'static str> {
    if action.service != AccountNumber::default() {
        return Err(BY_HASH_HAS_SERVICE_0);
    }
    match action.rawData.split_first_chunk::<32>() {
        Some((code_hash, arguments)) => Ok(((*code_hash).into(), arguments)),
        None => Err(BY_HASH_HAS_THE_HASH),
    }
}

/// [`code_named`] for THE ROOT OF A VERIFY RUN, which is entered by nobody:
/// the action's `service` is 0, its `sender` is 0
/// ([`VERIFY_RUN_HAS_SENDER_0`]) and its data begins with the hash, asked
/// in that order.
pub fn verify_run_names(action: &Action) -> Result<(Checksum256, &[u8]), &'static str> {
    if action.service != AccountNumber::default() {
        return Err(BY_HASH_HAS_SERVICE_0);
    }
    if action.sender != AccountNumber::default() {
        return Err(VERIFY_RUN_HAS_SENDER_0);
    }
    code_named(action)
}

/// The action native code runs to check one proof (C++ `makeVerify`): an
/// action by hash ([`action_by_hash`]) that names the claim's code, method
/// `verifySys`, the three arguments packed as a tuple after the hash. The
/// hash is there twice, before the arguments and in the claim inside them.
pub fn make_verify(transactionHash: &Checksum256, claim: &Claim, proof: &[u8]) -> Action {
    action_by_hash(
        &claim.verifier,
        MethodNumber::from("verifySys"),
        &psio::to_pssz(&(*transactionHash, claim.clone(), proof.to_vec())),
    )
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
            verifier: [7; 32].into(),
            rawData: vec![1, 2, 3],
        };
        let action = make_verify(&[9; 32].into(), &claim, &[4, 5]);
        assert_eq!(action.service, AccountNumber::default());
        assert_eq!(action.sender, AccountNumber::default());
        // The code is named before the arguments, and what follows the 32
        // bytes is the tuple the C++ packs and the struct a service
        // unpacks: the same bytes.
        let args = VerifyArgs {
            transactionHash: [9; 32].into(),
            claim,
            proof: vec![4, 5],
        };
        let (named, arguments) = code_named(&action).unwrap();
        assert_eq!(named, [7; 32]);
        assert_eq!(arguments, psio::to_pssz(&args));
        assert_eq!(psio::from_pssz::<VerifyArgs>(arguments).unwrap(), args);
    }

    /// An action by hash is read back to the hash and the arguments it was
    /// formed from; what is no action by hash is refused in the words of
    /// its fault, the service's before the sender's before the data's.
    #[test]
    fn an_action_by_hash_gives_its_hash_and_its_arguments_back() {
        let method = MethodNumber::from("verifyPop");
        for arguments in [&b""[..], &b"\x01"[..], &[0xab; 40][..]] {
            let action = action_by_hash(&[3; 32].into(), method, arguments);
            assert_eq!(action.sender, AccountNumber::default());
            assert_eq!(action.service, AccountNumber::default());
            assert_eq!(action.method, method);
            assert_eq!(action.rawData.len(), 32 + arguments.len());
            assert_eq!(code_named(&action), Ok(([3; 32].into(), arguments)));
            assert_eq!(verify_run_names(&action), Ok(([3; 32].into(), arguments)));
        }
        let good = action_by_hash(&[3; 32].into(), method, b"abc");
        // 31 bytes of data hold no hash; 32 hold one and no argument
        let mut short = good.clone();
        short.rawData.truncate(31);
        assert_eq!(code_named(&short), Err(BY_HASH_HAS_THE_HASH));
        assert_eq!(verify_run_names(&short), Err(BY_HASH_HAS_THE_HASH));
        short.rawData.push(0);
        assert!(code_named(&short).is_ok());
        // A service that is not 0
        let mut account = good.clone();
        account.service = AccountNumber::from(7u64);
        assert_eq!(code_named(&account), Err(BY_HASH_HAS_SERVICE_0));
        assert_eq!(verify_run_names(&account), Err(BY_HASH_HAS_SERVICE_0));
        // A sender that is not 0: the root's rule alone asks it
        let mut sent = good.clone();
        sent.sender = AccountNumber::from(7u64);
        assert_eq!(code_named(&sent), Ok(([3; 32].into(), &b"abc"[..])));
        assert_eq!(verify_run_names(&sent), Err(VERIFY_RUN_HAS_SENDER_0));
        // Each fault is named before the next: the service's, the
        // sender's, the data's
        let mut all = sent.clone();
        all.service = AccountNumber::from(7u64);
        all.rawData.truncate(31);
        assert_eq!(verify_run_names(&all), Err(BY_HASH_HAS_SERVICE_0));
        all.service = AccountNumber::default();
        assert_eq!(verify_run_names(&all), Err(VERIFY_RUN_HAS_SENDER_0));
    }
}
