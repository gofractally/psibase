//! A STAND-IN FOR THE BITCOIN RELAY, for mining's tests only: on the
//! account `btcrelay`, it answers the two reads `mining.hashShare` makes
//! (`findState`, `findAt`) with the header a test gave it. The rows are
//! the relay's own (`mining_core::btcrelay`'s mirror of them).
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    #[table(name = "TipTable", index = 0)]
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
    pub struct Tip {
        pub height: u32,
        /// The header at that height: 80 bytes as hex. Empty: the relay
        /// is set up and holds no header there.
        pub raw: String,
    }
    impl Tip {
        #[primary_key]
        fn pk(&self) {}
    }
}

#[psibase::service(name = "btcrelay", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use mining_core::btcrelay::{HeaderRow, Relay};
    use psibase::*;

    /// The test's: the relay's newest header from now on.
    #[action]
    fn set(height: u32, raw: String) {
        TipTable::new().put(&Tip { height, raw }).unwrap();
    }

    #[action]
    fn findState() -> Option<Relay> {
        let tip = TipTable::read().get_index_pk().get(&())?;
        Some(Relay {
            network: "bitcoin".into(),
            checkpoint: String::new(),
            checkpoint_height: 0,
            tip: String::new(),
            height: tip.height,
            required: 6,
            protected_height: 0,
            paused: false,
            reason: String::new(),
        })
    }

    #[action]
    fn findAt(height: u32) -> Option<HeaderRow> {
        let tip = TipTable::read().get_index_pk().get(&())?;
        (tip.height == height && !tip.raw.is_empty()).then(|| HeaderRow {
            id: String::new(),
            parent: String::new(),
            height,
            raw: tip.raw,
            chainwork: String::new(),
            times: Vec::new(),
            epoch_start: 0,
        })
    }
}
