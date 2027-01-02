#![allow(non_snake_case)]

pub mod events;

mod rows;

#[psibase::service(
    name = "nft",
    interface = "nft_interface::service",
    tables = "::nft_tables::tables",
    recursive = true
)]
pub mod service {
    use crate::rows::{config, credits, holders, issuer_notify, nfts};
    use nft_interface::{notify, CreditRecord, Nft, NftHolder, Wrapper, NID};
    use nft_tables::holder_or_default;
    use psibase::{
        get_sender, services::events, AccountNumber, EventDb, Memo, MethodNumber, ServiceWrapper,
    };

    #[action]
    fn init() {
        if config::get().is_none() {
            config::add();

            let add_index = |column: u8| {
                events::Wrapper::call().addIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from("ownerChange"),
                    column,
                );
            };

            add_index(0); // nftId
            add_index(2); // account
            add_index(3); // counter_party
        }
    }

    #[pre_action(exclude(init))]
    fn check_init() {
        config::get().expect("service not initialized");
    }

    #[action]
    pub fn mint(nftId: Option<NID>) -> NID {
        nfts::add(nftId).id
    }

    #[action]
    pub fn burn(nftId: NID) {
        let nft = nfts::get_assert(nftId);
        nfts::check_is_owner(&nft, get_sender());
        nfts::burn(&nft);
    }

    #[action]
    pub fn credit(nft_id: NID, debitor: AccountNumber, memo: Memo) {
        let creditor = get_sender();
        nfts::check_is_owner(&nfts::get_assert(nft_id), creditor);
        credits::add(nft_id, creditor, debitor, memo);
    }

    #[action]
    pub fn transfer(nft_id: NID, debitor: AccountNumber, memo: Memo) {
        let creditor = get_sender();
        nfts::check_is_owner(&nfts::get_assert(nft_id), creditor);

        let credit_record = credits::add(nft_id, creditor, debitor, memo.clone());
        if holder_or_default(debitor).autodebit {
            credits::debit(&credit_record, memo);
        }
    }

    #[action]
    fn getNftHolder(account: AccountNumber) -> NftHolder {
        if get_sender() != account {
            psibase::abort_message(
                "not authorized: an account's NFT settings are told to the account",
            );
        }
        holder_or_default(account)
    }

    #[action]
    fn getCredRecord(nftId: NID) -> Option<CreditRecord> {
        let nft = nfts::get(nftId)?;
        let asker = get_sender();
        let offer = credits::get(nftId);
        let its_own = nft.owner == asker
            || nft.issuer == asker
            || offer.as_ref().is_some_and(|offer| offer.debitor == asker);
        if !its_own {
            psibase::abort_message("not authorized: an offer of an NFT is told to its two accounts and to the NFT's issuer");
        }
        offer
    }

    #[action]
    pub fn uncredit(nftId: NID, memo: Memo) {
        credits::uncredit(
            &credits::get(nftId).expect("Nothing to uncredit. Must first credit."),
            memo,
        );
    }

    #[action]
    pub fn debit(nftId: NID, memo: Memo) {
        let credit_record = credits::get(nftId).expect(&format!(
            "{} has no pending nft {} to debit.",
            get_sender().to_string(),
            nftId.to_string()
        ));
        assert_eq!(
            credit_record.debitor,
            get_sender(),
            "Missing required authority",
        );
        credits::debit(&credit_record, memo);
    }

    #[action]
    pub fn setAutoDebit(autodebit: Option<bool>) {
        let account = get_sender();
        match autodebit {
            Some(value) => holders::set(account, value),
            None => holders::remove(account),
        }
        crate::events::emit(&crate::events::Event::AutoAcceptSet {
            account: account.value,
            setting: autodebit,
        });
    }

    #[action]
    pub fn getNft(nftId: NID) -> Option<Nft> {
        nfts::get(nftId)
    }

    #[action]
    pub fn exists(nftId: NID) -> bool {
        nfts::get(nftId).is_some()
    }

    #[action]
    pub fn setNotify(mask: u8) {
        if mask & !notify::ALL != 0 {
            psibase::abort_message("no such kind of movement");
        }
        issuer_notify::set(get_sender(), mask);
    }

    #[action]
    pub fn getNotify(issuer: AccountNumber) -> u8 {
        if get_sender() != issuer {
            psibase::abort_message(
                "not authorized: what an issuer is told of is told to the issuer",
            );
        }
        issuer_notify::mask(issuer)
    }
}

#[cfg(test)]
mod tests;
