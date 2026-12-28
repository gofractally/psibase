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

/// The node's status row: the header of the block this run is in. Read as
/// this service may read it, with no call.
///
/// WHICH BLOCK THAT IS. In a transaction, and in the report of a block's
/// start, it is the block being built: the node writes the row, with
/// that block's header in it, when it begins the block, before any
/// service runs in it. In any other run (a query, a trial run) it is THE
/// BLOCK THAT WOULD COME NEXT, the number after the head's and the
/// second after the head's time: the node leaves the row so when a
/// block ends, and writes the same again where it begins a block of the
/// run's own (which it throws away).
///
/// NO ROW, AND A ROW THAT CANNOT BE READ, ARE NO BLOCK AND NO TIME, and
/// the two are told apart: the run fails with `missing status record`,
/// or with `the status record cannot be read` and why. Nothing here
/// answers with a 0 in their place: a price moved from a time of 0 would
/// be a wrong price, and a record of block 0 a wrong record.
/// (`tests/status_row.rs` holds both, through a quote of a price.)
fn status() -> psibase::StatusRow {
    use psibase::{kv_get, DbId, KvHandle, KvMode};
    let native = KvHandle::open_direct(DbId::Native, &[], KvMode::Read);
    match kv_get::<psibase::StatusRow, _>(&native, &psibase::status_key()) {
        Ok(Some(status)) => status,
        Ok(None) => psibase::abort_message("missing status record"),
        Err(why) => psibase::abort_message(&format!("the status record cannot be read: {why}")),
    }
}

/// The block this run is in (see `status` for which that is) and its
/// time in seconds since 1970: one read.
pub fn now() -> (u32, u32) {
    let status = status();
    (
        status.current.blockNum,
        status
            .current
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks()
            .max(0) as u32,
    )
}

/// The number of the block this run is in: one read.
pub fn current_block() -> u32 {
    status().current.blockNum
}

/// The block this run is in (see `status` for which that is) and its
/// time in microseconds since 1970: one read. What the figures of a
/// block are kept with, and brought up to (`figures.rs`).
///
/// (A block's time is whole seconds, so the figure is a multiple of
/// 1,000,000 today. Microseconds are the unit the time passed is spread
/// over the blocks passed in, `roll::Span`.)
pub fn block_and_time_us() -> (u32, i64) {
    let status = status();
    (
        status.current.blockNum,
        psibase::micros_of(status.current.time).ticks(),
    )
}

/// The time of the block this run is in (see `status` for which that
/// is), for the price adjusters (`adjuster.rs`): one read of the node's
/// status row, and no call.
///
/// IT IS THE TIME `transact` ANSWERS `currentBlock` WITH, which is what
/// the adjusters were moved by while another service kept them:
/// `transact` answers from this row. Where there is no row this fails
/// in the words the `transact` written in Rust fails with, `missing
/// status record`. (The one written in C++ looks whether the row is
/// there only in a build for tests.)
pub fn block_time() -> psibase::TimePointSec {
    psibase::seconds_of(status().current.time)
}
