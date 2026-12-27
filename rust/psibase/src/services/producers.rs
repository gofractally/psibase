use crate as psibase;
/// This service manages the active producers.
use crate::{account, AccountNumber};
use psio::pssz::BoundedList;

pub const ROOT: AccountNumber = account!("root");
pub const PRODUCER_ACCOUNT_WEAK: AccountNumber = account!("producers+2");
pub const PRODUCER_ACCOUNT_STRONG: AccountNumber = account!("producers+3");

/// The most producers a set names, and the most `MaxProducers` allows.
pub const MAX_SET: usize = 128;

/// A vote: none (a vote taken back).
pub const NONE: u8 = 0;
/// A vote: yes.
pub const YES: u8 = 1;
/// A vote: no.
pub const NO: u8 = 2;

/// One kind of change the producers decide (`propose`). A PSSZ variant:
/// the number of an alternative is part of the interface. Declared here,
/// once: the service and its readers use this declaration
/// (`producers_core::Change` is this type).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum Change {
    /// 0: a registered candidate joins the producers, with the key it
    /// has registered.
    Admit(AccountNumber),
    /// 1: a producer leaves.
    Remove(AccountNumber),
    /// 2: the whole set, in this order, and the form of consensus (BFT,
    /// or else CFT). A producer in force keeps the key in force; a
    /// candidate takes the key it has registered.
    Set {
        bft: bool,
        producers: BoundedList<AccountNumber, MAX_SET>,
    },
    /// 3: the most producers a set may name.
    MaxProducers(u8),
    /// 4: the time between snapshots, in seconds (0: none).
    SnapshotInterval(u32),
}

impl Change {
    /// Which kind it is: the alternative's number.
    pub fn kind(&self) -> u8 {
        match self {
            Change::Admit(_) => 0,
            Change::Remove(_) => 1,
            Change::Set { .. } => 2,
            Change::MaxProducers(_) => 3,
            Change::SnapshotInterval(_) => 4,
        }
    }

    /// What makes two changes the same decision: the kind and its
    /// subject. `Admit`, `Remove`: the account. `MaxProducers`,
    /// `SnapshotInterval`: the value. `Set`: the first 8 bytes of the
    /// SHA-256 of its packing, least significant first.
    pub fn key(&self) -> (u8, u64) {
        let subject = match self {
            Change::Admit(account) | Change::Remove(account) => account.value,
            Change::Set { .. } => {
                let hash = crate::sha256(&psio::to_pssz(self));
                u64::from_le_bytes(hash[..8].try_into().unwrap())
            }
            Change::MaxProducers(most) => u64::from(*most),
            Change::SnapshotInterval(seconds) => u64::from(*seconds),
        };
        (self.kind(), subject)
    }
}

#[crate::service(name = "producers", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::Change;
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
        /// Whether the account has shown that it holds the key of `claim`
        /// (`regCandidate`, gofractally/psibase#2484). False only for a
        /// candidate with no key (the empty claim).
        pub proven: bool,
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

    /// Adds the candidate `name` to the producers, with the key it has
    /// proven and the finality key it has registered, as they are when the
    /// action runs. Sent by this service's own account: proposed and voted
    /// like any action of the producers. It changes the set that is
    /// current when it runs, so two open proposals do not undo each other.
    /// For an account that is a producer already it replaces the
    /// producer's keys by the ones registered since.
    #[action]
    fn addProducer(name: AccountNumber) {
        unimplemented!();
    }

    /// Removes `name` from the producers; the others stay as they are when
    /// the action runs. Sent by this service's own account. The last
    /// producer cannot be removed.
    #[action]
    fn removeProducer(name: AccountNumber) {
        unimplemented!();
    }

    /// Registers the sender as a candidate, or replaces its registration.
    /// `proof` is the signature, by the key of `claim`, of
    /// sha256("psibase:candidate-key:v1" ‖ the sender's number as 8 bytes,
    /// least significant first ‖ PSSZ(claim)), in the form the claim's
    /// verify service takes; that service checks it here. A node that
    /// holds the key makes it (`psibase prove-key`). Registering the same
    /// claim again needs no proof; a candidate with no key (the empty
    /// claim) gives none.
    #[action]
    fn regCandidate(endpoint: String, claim: Claim, proof: Vec<u8>) {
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

    /// Opens a decision for `change`, with the sender's yes, and returns
    /// its number. Where a decision for the same change is open, this is
    /// the sender's yes there, and that decision's number is returned.
    /// The votes are counted at once: a producer that is enough alone has
    /// made the change when this returns.
    ///
    /// The sender is a producer in force. Refused, with the reason, where
    /// the change cannot be decided as things stand, where 32 decisions
    /// are open, and where the sender's yes decides it and it cannot be
    /// made now.
    #[action]
    fn propose(change: Change) -> u32 {
        unimplemented!();
    }

    /// The sender's vote on decision `id`: [`YES`](super::YES),
    /// [`NO`](super::NO), or [`NONE`](super::NONE) to take its vote back.
    /// The vote it already has there is not cast again. The votes are
    /// then counted, of the producers in force now, whether or not a
    /// vote changed: the yes that reaches the number needed makes the
    /// change in this transaction, and is refused whole, with the
    /// reason, where the change cannot be made now.
    ///
    /// The sender is a producer in force. A decision past its time is
    /// retired as expired by this, and the vote counts for nothing.
    #[action]
    fn vote(id: u32, vote: u8) {
        unimplemented!();
    }

    /// Takes decision `id` back: it ends as withdrawn. By its proposer,
    /// whether or not it is still a producer.
    #[action]
    fn withdraw(id: u32) {
        unimplemented!();
    }

    /// The sender, a producer in force, takes the block key it has
    /// registered (`regCandidate`, with the proof that it holds it) in
    /// place of its key in force: alone, with nobody's vote. The set
    /// with that key in the sender's seat is pending from this block.
    ///
    /// Refused: where the sender's registration has no proven key, or
    /// its key is the key in force; while a change of consensus is
    /// pending; and within a day of the last key the sender took.
    #[action]
    fn takeKey() {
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
