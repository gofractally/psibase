#![allow(non_snake_case)]

pub use tables::{first_available_id, holder_or_default, status, NftStatus};

#[psibase::service_tables(service = "nft_interface::SERVICE")]
pub mod tables {
    use nft_interface::{CreditRecord, Nft, NftHolder, NID};
    use psibase::{abort_message, AccountNumber, Table};

    /// The movements of its NFTs an issuer asked to be told of. No row:
    /// none.
    #[table(name = "IssuerNotifyTable", index = 6)]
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
    pub struct IssuerNotify {
        #[primary_key]
        pub issuer: AccountNumber,
        /// `notify` bits.
        pub mask: u8,
    }

    #[table(name = "ConfigTable", index = 0)]
    #[derive(
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ConfigRow {
        pub next_id: NID,
    }

    impl ConfigRow {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(index = 1, record = "Nft")]
    pub struct NftTable;

    impl NftTable {
        #[primary_key]
        fn by_id(nft: &Nft) -> NID {
            nft.id
        }

        #[secondary_key(1)]
        fn by_owner(nft: &Nft) -> (AccountNumber, AccountNumber, NID) {
            (nft.owner, nft.issuer, nft.id)
        }

        #[secondary_key(2)]
        fn by_issuer(nft: &Nft) -> (AccountNumber, AccountNumber, NID) {
            (nft.issuer, nft.owner, nft.id)
        }
    }

    #[derive(PartialEq)]
    pub enum NftStatus {
        Available,
        Burned,
        Active(Nft),
    }

    pub fn status(id: NID) -> NftStatus {
        if let Some(nft) = NftTable::read().get_index_pk().get(&id) {
            NftStatus::Active(nft)
        } else if BurnedTable::read().get_index_pk().get(&id).is_some() {
            NftStatus::Burned
        } else {
            NftStatus::Available
        }
    }

    /// First id at or after `begin` that mint can create. Wraps, and never returns 0.
    pub fn first_available_id(begin: NID) -> NID {
        let mut id = if begin == 0 { 1 } else { begin };
        let start = id;
        loop {
            if status(id) == NftStatus::Available {
                return id;
            }
            id = id.wrapping_add(1);
            if id == 0 {
                id = 1;
            }
            if id == start {
                abort_message("no NFT id available");
            }
        }
    }

    #[table(index = 2, record = "NftHolder")]
    pub struct NftHolderTable;

    impl NftHolderTable {
        #[primary_key]
        fn by_account(holder: &NftHolder) -> AccountNumber {
            holder.account
        }
    }

    #[table(index = 3, record = "CreditRecord")]
    pub struct CreditTable;

    impl CreditTable {
        #[primary_key]
        fn by_nft(credit: &CreditRecord) -> NID {
            credit.nftId
        }

        #[secondary_key(1)]
        fn by_creditor(credit: &CreditRecord) -> (AccountNumber, NID) {
            (credit.creditor, credit.nftId)
        }

        #[secondary_key(2)]
        fn by_debitor(credit: &CreditRecord) -> (AccountNumber, NID) {
            (credit.debitor, credit.nftId)
        }
    }

    #[table(name = "UserPendingTable", index = 4)]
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
    #[graphql(complex)]
    pub struct UserPending {
        pub user: AccountNumber,
        pub nft_id: NID,
    }

    impl UserPending {
        #[primary_key]
        fn by_pk(&self) -> (AccountNumber, NID) {
            (self.user, self.nft_id)
        }
    }

    // What a query is told of a row beside its stored fields
    // (`psio::graphql`, answered as pql by `nft+1`).
    #[psio::graphql_object(complex)]
    impl UserPending {
        pub fn credit(&self) -> CreditRecord {
            CreditTable::with_service(nft_interface::SERVICE)
                .get_index_pk()
                .get(&self.nft_id)
                .unwrap()
        }
    }

    #[table(name = "BurnedTable", index = 5)]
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
    pub struct Burned {
        #[primary_key]
        pub id: NID,
    }

    fn account_has_service(account: AccountNumber) -> bool {
        let native = psibase::KvHandle::new(psibase::DbId::Native, &[], psibase::KvMode::Read);
        let key = (
            psibase::CODE_TABLE,
            psibase::NATIVE_TABLE_PRIMARY_INDEX,
            account,
        );
        psibase::kv_get::<psibase::CodeRow, _>(&native, &key)
            .unwrap()
            .is_some_and(|row| row.codeHash != psibase::Checksum256::default())
    }

    pub fn holder_or_default(account: AccountNumber) -> NftHolder {
        NftHolderTable::read()
            .get_index_pk()
            .get(&account)
            .unwrap_or_else(|| NftHolder {
                account,
                autodebit: !account_has_service(account),
            })
    }
}
