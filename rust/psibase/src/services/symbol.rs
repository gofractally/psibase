#![allow(non_snake_case)]
use async_graphql::{InputObject, SimpleObject};


use crate::services::nft;
use crate::services::token_types::TID;
use crate::AccountNumber;
use nft::NID;

pub type SID = AccountNumber;

#[derive(
    Debug,
    Copy,
    Clone,
    SimpleObject,
    InputObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct SymbolLength {
    symbolLength: u8,
    nftId: u32,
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
pub struct SymbolRecord {
    pub symbolId: SID,
    pub ownerNft: NID,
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
pub struct Mapping {
    pub tokenId: TID,
    pub symbolId: AccountNumber,
}

#[crate::service(name = "symbol", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables)]
pub mod Service {
    use crate::services::symbol::{Mapping, SymbolLength, SymbolRecord, SID};
    use crate::services::token_types::TID;
    use crate::services::token_types::{Precision, Quantity};
    use crate::AccountNumber;

    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn create(symbol: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn admin_create(symbol: AccountNumber, recipient: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn exists(symbol: AccountNumber) -> bool {
        unimplemented!()
    }

    #[action]
    fn sellLength(length: u8, initial_price: Quantity, target: u32, floor_price: Quantity) {
        unimplemented!()
    }

    #[action]
    fn delLength(length: u8) {
        unimplemented!()
    }

    #[action]
    fn getSymbol(symbol: AccountNumber) -> SymbolRecord {
        unimplemented!()
    }

    #[action]
    fn getByToken(token_id: TID) -> Option<Mapping> {
        unimplemented!()
    }

    #[action]
    fn getMapBySym(symbol: AccountNumber) -> Option<Mapping> {
        unimplemented!()
    }

    #[action]
    fn getTokenSym(token_id: TID) -> SID {
        unimplemented!()
    }

    #[action]
    fn getPrice(length: u8) -> Quantity {
        unimplemented!()
    }

    #[action]
    fn mapSymbol(token_id: TID, symbol: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn getSymbolType(length: u8) -> SymbolLength {
        unimplemented!()
    }

    #[action]
    fn setSaleToken(token_id: u32) {
        unimplemented!()
    }

    #[action]
    fn getSaleToken() -> u32 {
        unimplemented!()
    }

    #[action]
    fn buyFor(token_id: u32, symbol: AccountNumber, max_price: Quantity) {
        unimplemented!()
    }

    #[action]
    fn assign(token_id: u32, symbol: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn unassign(token_id: u32) {
        unimplemented!()
    }

    #[action]
    fn newToken(symbol: AccountNumber, precision: Precision, max_issued: Quantity) -> u32 {
        unimplemented!()
    }

    #[action]
    fn getAssigned(token_id: u32) -> Option<AccountNumber> {
        unimplemented!()
    }

    #[action]
    fn getTokenOf(symbol: AccountNumber) -> Option<u32> {
        unimplemented!()
    }

    /// The account a symbol's NFT is on offer to, if it is on offer.
    /// Answered to the service's own query service and to nobody else.
    #[action]
    fn offeredTo(symbol: AccountNumber) -> Option<AccountNumber> {
        unimplemented!()
    }

    #[event(history)]
    fn symEvent(symbol: SID, actor: AccountNumber, action: u8) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
