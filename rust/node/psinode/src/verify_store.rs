//! Checking the store of a stopped node (`psinode-rs-verify-store`): the
//! engine's full verification, then every row of every chain database of
//! every stored state is read once. Used after a node stopped because its
//! store was full, and after the block log was truncated (gap 12).
//!
//! Not in the C++ tools (the engine's `psitri-tool --verify` is the first
//! half).

use psibase::{DbId, StatusRow};
use psinode_native::db::{Database, SharedDatabase};
use std::path::Path;

/// What was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verified {
    /// The head block.
    pub head: u32,
    /// Stored states (the head's among them).
    pub states: usize,
    /// Rows read, over all states.
    pub rows: u64,
    pub bytes: u64,
}

impl Verified {
    pub fn summary(&self) -> String {
        format!(
            "The store is whole: head block {}, {} stored states, {} rows ({} bytes) read",
            self.head, self.states, self.rows, self.bytes
        )
    }
}

const CHAIN_DATABASES: [DbId; 9] = [
    DbId::Service,
    DbId::WriteOnly,
    // (the databases of index threads 1 to 3)
    DbId::Events1,
    DbId::Events2,
    DbId::Events3,
    DbId::Native,
    DbId::BlockLog,
    DbId::BlockProof,
    DbId::PrevAuthServices,
];

/// `database`: the node's directory.
pub fn verify_store(database: &Path) -> Result<Verified, String> {
    use psinode_storage::{DatabaseConfig, OpenMode};
    psinode_storage::verify_store(&database.join("state"))
        .map_err(|e| format!("{}: {e}", database.display()))?;
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open(database, &config, OpenMode::ReadOnly)
        .map_err(|e| format!("{}: {e}", database.display()))?;
    let writer = shared.create_writer();
    let mut result = Verified::default();
    let mut states = vec![(None, shared.get_head())];
    for id in shared
        .stored_revision_ids(&writer)
        .map_err(|e| e.to_string())?
    {
        if let Some(revision) = shared
            .get_revision(&writer, &id)
            .map_err(|e| e.to_string())?
        {
            states.push((Some(id), revision));
        }
    }
    for (id, revision) in states {
        let db = Database::new(shared.clone(), revision);
        let _session = db.start_read().map_err(|e| e.to_string())?;
        let status: Option<StatusRow> = db
            .kv_get(StatusRow::DB, &psibase::status_key())
            .map_err(|e| e.to_string())?;
        let head = status.and_then(|status| status.head);
        match (&id, &head) {
            (None, Some(head)) => result.head = head.header.blockNum,
            (None, None) => {}
            (Some(id), Some(head)) if head.blockId == *id => result.states += 1,
            (Some(id), _) => {
                return Err(format!(
                    "the state stored for block {} is not that block's",
                    psibase::get_block_num(id)
                ))
            }
        }
        for which in CHAIN_DATABASES {
            let mut key = Vec::new();
            while let Some(row) = db
                .kv_greater_equal_raw(which, &key, 0)
                .map_err(|e| e.to_string())?
            {
                result.rows += 1;
                result.bytes += (row.key.len() + row.value.len()) as u64;
                key = row.key;
                key.push(0);
            }
        }
    }
    for which in [DbId::Subjective, DbId::NativeSubjective] {
        shared
            .kv_scan_subjective(&writer, which, &[], |key, value| {
                result.rows += 1;
                result.bytes += (key.len() + value.len()) as u64;
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(result)
}
