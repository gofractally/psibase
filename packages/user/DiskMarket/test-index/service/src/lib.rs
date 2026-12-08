//! A stand-in for `vserver` in the tests of DiskMarket: it answers the
//! three things the market asks of `vserver` (`get_disk_index`,
//! `get_billing_token`, `get_fee_receiver`) with what a test set. The
//! market is pointed at it by its parameter `vserver`.

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    #[table(name = "SetTable", index = 0)]
    #[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Set {
        pub index: u64,
        pub spot: u64,
        pub token: u32,
        pub fee_receiver: AccountNumber,
    }
    impl Set {
        #[primary_key]
        fn pk(&self) {}
    }
}

#[psibase::service(name = "t-diskidx", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::services::virtual_server::DiskIndex;
    use psibase::*;

    fn row() -> Set {
        // (Read only: the market's queries ask this too.)
        SetTable::read().get_index_pk().get(&()).unwrap_or_default()
    }

    /// The billing token and the fee receiver.
    #[action]
    fn setup(token: u32, fee_receiver: AccountNumber) {
        SetTable::new().put(&Set { token, fee_receiver, ..row() }).unwrap();
    }

    /// The index and the spot price, per MB.
    #[action]
    fn set(index: u64, spot: u64) {
        SetTable::new().put(&Set { index, spot, ..row() }).unwrap();
    }

    #[action]
    fn get_disk_index() -> DiskIndex {
        let set = row();
        DiskIndex { index: set.index, spot: set.spot, cumulative: 0, block: 0, window_blocks: 86_400 }
    }

    #[action]
    fn get_billing_token() -> Option<u32> {
        let token = row().token;
        (token != 0).then_some(token)
    }

    #[action]
    fn get_fee_receiver() -> Option<AccountNumber> {
        let receiver = row().fee_receiver;
        (receiver.value != 0).then_some(receiver)
    }
}
