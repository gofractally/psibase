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

/// The block being built and its time, from the node's status row: read
/// as this service may read it, with no call.
fn status() -> Option<psibase::StatusRow> {
    use psibase::{kv_get, DbId, KvHandle, KvMode};
    let native = KvHandle::open_direct(DbId::Native, &[], KvMode::Read);
    kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key())
        .ok()
        .flatten()
}

/// The block being built and its time in seconds since 1970: one read.
pub fn now() -> (u32, u32) {
    status().map_or((0, 0), |status| {
        (
            status.current.blockNum,
            status
                .current
                .time
                .floor::<psibase::psio::time::Seconds>()
                .ticks()
                .max(0) as u32,
        )
    })
}

pub fn current_block() -> u32 {
    status().map_or(0, |status| status.current.blockNum)
}

/// The time of the block being built, for the price adjusters
/// (`adjuster.rs`): one read of the node's status row, and no call.
///
/// IT IS THE TIME `transact` ANSWERS `currentBlock` WITH, which is what
/// the adjusters were moved by while another service kept them:
/// `transact` answers from this row, and the node writes the row, with
/// the header of the block being built in it, at the block's start,
/// before any service runs. As there, no row is no time: `missing status
/// record`. (`now` above gives a 0 instead: its callers only tell the
/// time. A price moved from a time of 0 would be a wrong price.)
pub fn block_time() -> psibase::TimePointSec {
    match status() {
        Some(status) => psibase::seconds_of(status.current.time),
        None => psibase::abort_message("missing status record"),
    }
}
