#[psibase::service_tables]
pub mod tables {
    use give_core::{Campaign, Receipt};
    use psibase::{AccountNumber, Checksum256};

    #[table(name = "LegacyCampaignTable", index = 0)]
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
    pub struct LegacyCampaignRow {
        pub id: u32,
        pub data: give_core::LegacyCampaign,
    }
    impl LegacyCampaignRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    #[table(name = "LegacyReceiptTable", index = 1)]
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
    pub struct LegacyReceiptRow {
        pub id: u32,
        pub data: Receipt,
        pub transaction: Checksum256,
    }
    impl LegacyReceiptRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_transaction(&self) -> Checksum256 {
            self.transaction
        }
    }
    #[table(name = "ReceiptTable", index = 4)]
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
        pub donor: AccountNumber,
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
        #[secondary_key(2)]
        fn by_donor(&self) -> (AccountNumber, u32) {
            (self.donor, self.id)
        }
    }
    #[table(name = "CampaignTable", index = 2)]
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
        pub owner: AccountNumber,
    }
    impl CampaignRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u32) {
            (self.owner, self.id)
        }
    }

    #[table(name = "StoryTable", index = 3)]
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
    pub struct StoryRow {
        pub id: u32,
        pub text: String,
    }
    impl StoryRow {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }
}
