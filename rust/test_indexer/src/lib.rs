//! An ordinary service, written with the service library and nothing
//! else, that is used as an index service
//! (`rust/node/psinode-native/INDEX-THREADS.md`).
//!
//! It keeps a table in its standard database, as any service does. It
//! does not know that it runs on an index thread, or on which: there the
//! node gives it the thread's `events` database for its standard
//! database. The node calls `index` for every index request made to it.

#[psibase::service_tables]
mod tables {
    /// How many events the service was given.
    #[table(name = "CountTable", index = 0)]
    #[derive(psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct CountRow {
        #[primary_key]
        pub id: u32,
        pub count: u32,
    }

    /// Each event: its block, its number in the block, and its key.
    #[table(name = "SeenTable", index = 1)]
    #[derive(psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct SeenRow {
        #[primary_key]
        pub at: u64,
        pub key: Vec<u8>,
    }
}

#[psibase::service(name = "idxlib", tables = "tables")]
#[allow(non_snake_case)]
mod service {
    use psibase::*;

    use crate::tables::{CountRow, CountTable, SeenRow, SeenTable};

    /// An index request (`indexEvent`) made to this service.
    #[action]
    #[allow(clippy::too_many_arguments)]
    fn index(
        emitter: AccountNumber,
        key: Vec<u8>,
        value: Option<Vec<u8>>,
        eventNum: u32,
        gas: u64,
        blockNum: u32,
        blockTime: BlockTime,
    ) {
        let _ = (emitter, value, gas, blockTime);
        let counts = CountTable::new();
        let mut row = counts
            .get_index_pk()
            .get(&0)
            .unwrap_or(CountRow { id: 0, count: 0 });
        row.count += 1;
        counts.put(&row).unwrap();
        SeenTable::new()
            .put(&SeenRow {
                at: (u64::from(blockNum) << 32) | u64::from(eventNum),
                key,
            })
            .unwrap();
    }

    /// In a transaction: asks this service to index `key` and `value` on
    /// index thread `thread`, with this much gas. Returns the number of
    /// the request in its block. (The library's call for it:
    /// `psibase::index_event`.)
    #[action]
    fn ask(gas: u64, thread: u32, key: Vec<u8>, value: Vec<u8>) -> u32 {
        index_event(gas, thread, get_service(), &key, &value)
    }
}
