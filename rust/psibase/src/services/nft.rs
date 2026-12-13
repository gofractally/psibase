use async_graphql::{InputObject, SimpleObject};

use crate::AccountNumber;

pub type NID = u32;

#[derive(
    Debug,
    Copy,
    Clone,
    SimpleObject,
    InputObject,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "NftRecordInput")]
pub struct Nft {
    pub id: NID,
    pub issuer: AccountNumber,
    pub owner: AccountNumber,
}

#[derive(
    Debug,
    Copy,
    Clone,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "NftHolderRecordInput")]
pub struct NftHolderRecord {
    account: AccountNumber,
    autodebit: bool,
}

#[derive(
    Debug,
    Copy,
    Clone,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[graphql(input_name = "CreditRecordInput")]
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
    #[crate::service(name = "nft-issuer", dispatch = false, psibase_mod = "crate")]
    #[allow(non_snake_case, unused_variables)]
    mod service {
        use crate::AccountNumber;

        /// NFT `nft_id`, which the receiver issued, moved: `what` is the
        /// one bit of `notify` that says how, `from` and `to` the two
        /// accounts as that bit describes them.
        #[action]
        fn nftMoved(nft_id: u32, what: u8, from: AccountNumber, to: AccountNumber) {
            unimplemented!()
        }
    }
}

#[crate::service(name = "nft", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::NID;
    use crate::{AccountNumber, Memo};

    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn mint(nftId: Option<crate::services::nft::NID>) -> crate::services::nft::NID {
        unimplemented!()
    }

    #[action]
    fn burn(nftId: crate::services::nft::NID) {
        unimplemented!()
    }

    #[action]
    fn credit(nft_id: crate::services::nft::NID, debitor: AccountNumber, memo: Memo) {
        unimplemented!()
    }

    #[action]
    fn transfer(nft_id: crate::services::nft::NID, debitor: AccountNumber, memo: Memo) {
        unimplemented!()
    }

    #[action]
    fn uncredit(nftId: crate::services::nft::NID, memo: Memo) {
        unimplemented!()
    }

    #[action]
    fn debit(nftId: crate::services::nft::NID, memo: Memo) {
        unimplemented!()
    }

    #[action]
    fn setAutoDebit(autodebit: Option<bool>) {
        unimplemented!()
    }

    #[action]
    fn getNft(nftId: crate::services::nft::NID) -> Option<crate::services::nft::Nft> {
        unimplemented!()
    }

    #[action]
    fn getNftHolder(account: AccountNumber) -> crate::services::nft::NftHolderRecord {
        unimplemented!()
    }

    #[action]
    fn getCredRecord(
        nftId: crate::services::nft::NID,
    ) -> Option<crate::services::nft::CreditRecord> {
        unimplemented!()
    }

    #[action]
    fn exists(nftId: crate::services::nft::NID) -> bool {
        unimplemented!()
    }

    #[action]
    fn setNotify(mask: u8) {
        unimplemented!()
    }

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
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
