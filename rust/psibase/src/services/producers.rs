use crate as psibase;
/// This service manages the active producers.
use crate::{account, AccountNumber};

pub const ROOT: AccountNumber = account!("root");
pub const PRODUCER_ACCOUNT_WEAK: AccountNumber = account!("producers+2");
pub const PRODUCER_ACCOUNT_STRONG: AccountNumber = account!("producers+3");

#[crate::service(name = "producers", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{services::transact::ServiceMethod, AccountNumber, Claim, ConsensusData, Producer};


    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct CandidateInfo {
        pub account: AccountNumber,
        pub endpoint: String,
        pub claim: Claim,
        /// The key the account signs for a block's finality with, where
        /// the consensus proves finality by one aggregated signature
        /// (`regFinality`). Its proof of possession was checked when it
        /// was registered.
        pub finality: Option<Claim>,
    }

    #[action]
    fn init() {
        unimplemented!();
    }

    #[action]
    fn setConsensus(consensus: ConsensusData) {
        unimplemented!();
    }

    #[action]
    fn setProducers(producers: Vec<Producer>) {
        unimplemented!();
    }

    #[action]
    fn regCandidate(endpoint: String, claim: Claim) {
        unimplemented!();
    }

    #[action]
    fn unregCand() {
        unimplemented!();
    }

    /// Registers the key the sender signs for a block's finality with
    /// (gofractally/psibase#2399), or, with no key, removes it. The sender
    /// is a registered candidate; `proof` is the key's proof of possession,
    /// checked here by the verify service the claim names.
    /// A key has one holder: a key another account has registered is
    /// refused. Replacing or removing a key frees the old one.
    #[action]
    fn regFinality(finality: Option<Claim>, proof: Vec<u8>) {
        unimplemented!();
    }

    /// Chooses how a block's finality is proved: with `service`, by one
    /// signature that is the sum of the producers'; with none, by one
    /// signature of each producer. A change of consensus.
    /// A service is refused for now: no node proves or checks finality in
    /// that form yet.
    #[action]
    fn setFinality(service: Option<AccountNumber>) {
        unimplemented!();
    }

    #[action]
    fn getCandidate(account: AccountNumber) -> Option<CandidateInfo> {
        unimplemented!();
    }

    #[action]
    fn getProducers() -> Vec<AccountNumber> {
        unimplemented!();
    }

    #[action]
    fn setMaxProds(maxProds: u8) {
        unimplemented!()
    }

    #[action]
    fn getMaxProds() -> u8 {
        unimplemented!()
    }

    #[action]
    fn getThreshold(account: AccountNumber) -> u32 {
        unimplemented!();
    }

    #[action]
    fn antiThreshold(account: AccountNumber) -> u32 {
        unimplemented!();
    }

    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        unimplemented!()
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
