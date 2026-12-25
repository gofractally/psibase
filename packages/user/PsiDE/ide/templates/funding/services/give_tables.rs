#[psibase::service_tables]
pub mod tables {
    use give_core::{Campaign, Receipt};
    use psibase::Checksum256;

    #[table(name = "CampaignTable", index = 0)]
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
    pub struct CampaignRow {
        pub id: u32,
        pub data: Campaign,
    }
    impl CampaignRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    #[table(name = "ReceiptTable", index = 1)]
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
    pub struct ReceiptRow {
        pub id: u32,
        pub data: Receipt,
        pub transaction: Checksum256,
    }
    impl ReceiptRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_transaction(&self) -> Checksum256 {
            self.transaction
        }
    }
}
