#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// The default token, and whether the network has been started.
    #[table(name = "ConfigTable", index = 0)]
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
    pub struct ConfigRow {
        pub token: u32,
        pub started: bool,
    }
    impl ConfigRow {
        #[primary_key]
        fn pk(&self) {}
    }

    /// An account that may fund the accounts it creates.
    #[table(name = "SponsorTable", index = 1)]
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
    pub struct SponsorRow {
        #[primary_key]
        pub account: AccountNumber,
    }
}
