//! The interface of the nft service: what a caller of `nft` is given.
//!
//! The actions ([`Wrapper`], [`action_structs`]), the records they answer
//! with ([`Nft`], [`NftHolder`], [`CreditRecord`]), the history event the
//! service writes (`ownerChange`) and what an issuer implements to be told
//! of its NFTs ([`issuer`]). The service itself is the crate `nft`, which
//! is held to what is declared here.

#![allow(non_snake_case)]

use psibase::AccountNumber;

pub type NID = u32;

/// `action` of the history event `ownerChange`: the NFT was minted.
pub const MINTED: u8 = 0;
/// `action` of `ownerChange`: the NFT was burned.
pub const BURNED: u8 = 1;
/// `action` of `ownerChange`: its owner offered the NFT.
pub const CREDITED: u8 = 2;
/// `action` of `ownerChange`: the NFT was taken by whom it was offered to.
pub const DEBITED: u8 = 3;
/// `action` of `ownerChange`: its owner took the offer back.
pub const UNCREDITED: u8 = 4;

#[derive(
    Debug,
    Clone,
    PartialEq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Nft {
    pub id: NID,
    pub issuer: AccountNumber,
    pub owner: AccountNumber,
}

#[derive(
    psio::GraphqlObject,
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NftHolder {
    pub account: AccountNumber,
    pub autodebit: bool,
}

#[derive(
    Debug,
    Clone,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[allow(non_snake_case)]
pub struct CreditRecord {
    pub nftId: NID,
    pub creditor: AccountNumber,
    pub debitor: AccountNumber,
}

/// Which movements of the NFTs it issued an issuer is told of: one bit
/// each, in the mask it sets with `setNotify` and in `what` of the call
/// it then gets (`issuer::Wrapper`, `nftMoved`).
pub mod notify {
    /// Offered by its holder (`from`) to `to`, who has not taken it.
    pub const OFFERED: u8 = 1 << 0;
    /// The offer to `to` was taken back by the holder (`from`).
    pub const TAKEN_BACK: u8 = 1 << 1;
    /// `to` took it: it was `from`'s and is `to`'s.
    pub const TAKEN: u8 = 1 << 2;
    /// Its holder (`from`) destroyed it; `to` is no account.
    pub const BURNED: u8 = 1 << 3;
    pub const ALL: u8 = OFFERED | TAKEN_BACK | TAKEN | BURNED;
}

/// What an issuer that asked to be told implements: `nft` calls this
/// action ON THE ISSUER's account, inline, after the movement is made.
/// If the call fails the movement fails with it: the issuer may refuse.
/// `issuer::Wrapper::call_to(account)` is how it is called.
pub mod issuer {
    #[psibase::service(name = "nft-issuer", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    pub mod service {
        use psibase::AccountNumber;

        /// NFT `nft_id`, which the receiver issued, moved: `what` is the
        /// one bit of `notify` that says how, `from` and `to` the two
        /// accounts as that bit describes them.
        #[action]
        fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
            unimplemented!()
        }
    }
}

#[psibase::service(name = "nft", dispatch = false, gql = false)]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use super::{CreditRecord, Nft, NftHolder, NID};
    use psibase::{AccountNumber, Memo};

    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn mint(nftId: Option<NID>) -> NID {
        unimplemented!()
    }

    #[action]
    fn burn(nftId: NID) {
        unimplemented!()
    }

    #[action]
    fn credit(nft_id: NID, debitor: AccountNumber, memo: Memo) {
        unimplemented!()
    }

    #[action]
    fn transfer(nft_id: NID, debitor: AccountNumber, memo: Memo) {
        unimplemented!()
    }

    /// What `account` has said about NFTs offered to it (whether it takes
    /// them at once). For the account itself; nobody else is told: whoever
    /// offers it an NFT learns from the offer whether it was taken.
    #[action]
    fn getNftHolder(account: AccountNumber) -> NftHolder {
        unimplemented!()
    }

    /// Who has offered an NFT to whom, while the offer stands. For the
    /// NFT's owner (who made the offer), the account it is offered to and
    /// the NFT's issuer. Anybody else is refused, and in the same words
    /// whether or not an offer stands: a refusal says nothing about it.
    ///
    /// An NFT that does not exist is on offer to nobody, and anybody is
    /// told so: that it does not exist is public (`exists`).
    #[action]
    fn getCredRecord(nftId: NID) -> Option<CreditRecord> {
        unimplemented!()
    }

    #[action]
    fn uncredit(nftId: NID, memo: Memo) {
        unimplemented!()
    }

    #[action]
    fn debit(nftId: NID, memo: Memo) {
        unimplemented!()
    }

    /// Set the sender's auto-debit flag, or clear it.
    ///
    /// `Some` stores the choice. `None` deletes the row so the account
    /// falls back to the default: on for a user, off for a service.
    #[action]
    fn setAutoDebit(autodebit: Option<bool>) {
        unimplemented!()
    }

    #[action]
    fn getNft(nftId: NID) -> Option<Nft> {
        unimplemented!()
    }

    #[action]
    fn exists(nftId: NID) -> bool {
        unimplemented!()
    }

    /// The sender, as an issuer, says which movements of the NFTs it
    /// issued it is told of: a mask of `notify` bits (offered, an offer
    /// taken back, taken, burned); 0 for none, which is also what an
    /// issuer that never called this has. It can be changed at any time.
    ///
    /// For each kind whose bit is set, `nft` calls `nftMoved(nft, what,
    /// from, to)` on the issuer's account inside the action that made the
    /// movement, and that action fails if the call does: an issuer may
    /// refuse a movement. So only an account with a service that has that
    /// action should set a bit; one without would stop its NFTs moving.
    /// A kind whose bit is not set costs its movements nothing. Minting
    /// has no bit: only the issuer mints, as itself, and an issuer is not
    /// told of what it does itself.
    #[action]
    fn setNotify(mask: u8) {
        unimplemented!()
    }

    /// The mask `issuer` set with `setNotify`; 0 for none. For the issuer
    /// itself: nobody else has a use for it.
    #[action]
    fn getNotify(issuer: AccountNumber) -> u8 {
        unimplemented!()
    }

    #[event(history)]
    pub fn ownerChange(
        nftId: NID,
        action: u8,
        account: AccountNumber,
        counter_party: AccountNumber,
        memo: Memo,
    ) {
    }
}
