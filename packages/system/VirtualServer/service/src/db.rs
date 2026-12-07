//! This service's own tables, opened straight from the node.
//!
//! A table is ordinarily opened through the `db` service, which is a call,
//! and a traced transaction records every call. This service is called
//! several times in every transaction, and opens a table or two each time.
//! It is a privileged service, so it may open its own tables with the node's
//! `kvOpen` directly; the handle is the same one, and nothing is recorded.

use psibase::{KvHandle, KvMode, Table, TableRecord};

fn open<T: Table<R>, R: TableRecord>(mode: KvMode) -> T {
    let prefix = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
    // Its own rows: read trusted, as through `Table::read`.
    T::from_handle_owned(KvHandle::open_direct(R::DB, &prefix, mode), true)
}

/// The table, to read.
pub fn read<T: Table<R>, R: TableRecord>() -> T {
    open(KvMode::Read)
}

/// The table, to read and write.
pub fn write<T: Table<R>, R: TableRecord>() -> T {
    open(KvMode::ReadWrite)
}

/// The two numbers of what a stored row is billed as, as the chain's
/// configuration row has them now (gofractally/psibase#2437).
pub fn storage_cost() -> psibase::services::virtual_server::StorageCost {
    use psibase::{kv_get, ConfigRow, DbId, KvHandle, KvMode};
    let native = KvHandle::open_direct(DbId::Native, &[], KvMode::Read);
    let config = kv_get::<ConfigRow, _>(&native, &ConfigRow::default().key())
        .ok()
        .flatten()
        .unwrap_or_default();
    psibase::services::virtual_server::StorageCost {
        row_overhead: config.row_overhead(),
        min_object: config.min_object(),
    }
}
