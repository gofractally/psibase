//! THE MERKLE SERVICE AS AN INDEX SERVICE: the handler of `merkle-core`
//! (`merkle_core::handler`) on the service's own database and the node's
//! root call (gofractally/psibase#2447, `../../INDEX.md`).
//!
//! THE ROWS are the handler's, under this service's own prefix in its
//! standard database: on an index thread the node gives the thread's
//! database for it, and the service does not know. `merkle+1` reads the
//! same rows through the same functions of `merkle-core`.
//!
//! THE TREE of the block being indexed is in this instance's memory; an
//! instance lives for a block, and a new one builds it again from rows.

use merkle_core::handler::{Host, Index};
use merkle_core::index::Store;
use psibase::{get_key_bytes, get_service, kv_get_bytes, kv_greater_equal_bytes, kv_max_bytes, kv_put_bytes, kv_remove_bytes, AccountNumber, Checksum256, DbId, KvHandle, KvMode};
use std::cell::RefCell;

/// The service's own rows: its standard database, under its account.
pub struct Rows(KvHandle);

impl Rows {
    pub fn open(mode: KvMode) -> Rows {
        Rows(KvHandle::new(DbId::Service, &psio::to_key(&get_service()), mode))
    }
}

impl Store for Rows {
    fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        kv_get_bytes(&self.0, key)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) {
        kv_put_bytes(&self.0, key, value)
    }
    fn remove(&mut self, key: &[u8]) {
        kv_remove_bytes(&self.0, key)
    }
    fn first_from(&self, key: &[u8], prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let value = kv_greater_equal_bytes(&self.0, key, prefix.len() as u32)?;
        Some((get_key_bytes(), value))
    }
    fn last_under(&self, prefix: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let value = kv_max_bytes(&self.0, prefix)?;
        Some((get_key_bytes(), value))
    }
}

impl Host for Rows {
    fn set_root(&mut self, root: Checksum256) {
        psibase::index_set_root(&root)
    }
    /// The node's own SHA-256 (the CPU's instructions): several times
    /// faster than the same hash compiled into this service.
    fn sha256(data: &[u8]) -> Checksum256 {
        psibase::host_sha256(data)
    }
}

thread_local! {
    static INDEX: RefCell<Index> = RefCell::new(Index::new());
}

/// One index request. `time`: the block's, in seconds.
pub fn index(emitter: AccountNumber, key: &[u8], value: Option<&[u8]>, block: u32, time: i64) {
    let mut rows = Rows::open(KvMode::ReadWrite);
    INDEX.with(|index| index.borrow_mut().index(&mut rows, emitter, key, value, block, time));
}

/// The end of a block.
pub fn end_block(block: u32, time: i64) {
    let mut rows = Rows::open(KvMode::ReadWrite);
    INDEX.with(|index| index.borrow_mut().end_block(&mut rows, block, time));
}
