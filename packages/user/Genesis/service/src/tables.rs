#[psibase::service_tables]
pub mod tables {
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
}
