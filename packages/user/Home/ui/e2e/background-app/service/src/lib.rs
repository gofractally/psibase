//! THE SERVICE OF THE APP OF HOME'S NODE WALK OF "BACKGROUND TRANSACTIONS"
//! (`../../background.mjs`): a card of stamps for each account.
//!
//! `stamp` is the one transaction the app's plugin sends of its own accord,
//! with nobody pressing: anybody may send it, it adds one to the sender's
//! own card and touches nothing else. `stamps` is how the walk reads from
//! the chain how many an account's card has.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// An account's card: how many stamps it has.
    #[table(name = "CardTable", index = 0)]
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
    pub struct Card {
        #[primary_key]
        pub account: AccountNumber,
        pub stamps: u32,
    }
}

#[psibase::service(name = "stampcard1", tables = "tables")]
pub mod service {
    use crate::tables::{Card, CardTable};
    use psibase::{get_sender, AccountNumber, Table};

    /// One more stamp on the sender's own card. How many it has now.
    #[action]
    fn stamp() -> u32 {
        let account = get_sender();
        let stamps = stamps(account) + 1;
        CardTable::read_write()
            .put(&Card { account, stamps })
            .unwrap();
        stamps
    }

    /// How many stamps the card of `account` has: none for an account
    /// that never stamped.
    #[action]
    fn stamps(account: AccountNumber) -> u32 {
        CardTable::read()
            .get_index_pk()
            .get(&account)
            .map_or(0, |card| card.stamps)
    }
}
