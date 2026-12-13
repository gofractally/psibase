//! Deleting the rows of tables a service no longer declares.
//!
//! A service's package may leave a table out of its schema at any time:
//! `packages` accepts it and the rows stay (`../TABLE-RETIREMENT.md`).
//! They are in the service's own key space, so only the service's own
//! code can read or delete them, and until they are gone the table's
//! number takes no other table (the table itself can come back over
//! them). This crate is the code that deletes them. No row type is needed: a row is deleted by its key, and every
//! key under the table's prefix goes, the rows (index 0) and the keys of
//! the secondary indexes alike. Whatever the node credits for freed
//! storage is credited as for any other delete of the transaction.
//!
//! It is a library and nothing more: it asks nobody which tables to
//! delete and tells nobody what it did. The service names the table
//! numbers, and exposes and guards the action that calls it as it sees
//! fit:
//!
//! ```ignore
//! /// The table numbers this service declared once and left. (The
//! /// service macro reads the same list: it lets these numbers be gaps
//! /// and refuses a table declared with one of them.)
//! const RETIRED_TABLES: &[u16] = &[3];
//!
//! #[action]
//! fn cleanup(max: u32) -> u32 {
//!     // whatever check this service wants: anyone, its own account, ...
//!     psibase_retire::sweep_tables(RETIRED_TABLES, max)
//! }
//! ```
//!
//! A NUMBER MUST NEVER BE LISTED WHILE THE SCHEMA DECLARES ITS TABLE: the
//! rows of a live table would be deleted.
//!
//! `sweep_one` is the same thing for one key, for a service that would
//! rather have its own writing actions delete a key each on their way. It
//! opens the table's prefix for writing, which a query may not do.

use psibase::{get_key_bytes, get_service, kv_greater_equal_value_size, kv_remove_bytes};
use psibase::{DbId, KvHandle, KvMode};

/// The key prefix of table `table` of the running service
pub fn table_prefix(table: u16) -> Vec<u8> {
    psio::to_key(&(get_service(), table))
}

/// Deletes up to `max` keys under `prefix`, a prefix of the running
/// service's own keys in the `service` database. Returns how many were
/// deleted and whether the prefix was seen to be empty.
pub fn sweep_prefix(prefix: &[u8], max: u32) -> (u32, bool) {
    let handle = KvHandle::new(DbId::Service, prefix, KvMode::ReadWrite);
    let mut deleted = 0;
    while deleted < max {
        // Only the key is taken: the row's bytes stay with the node
        if kv_greater_equal_value_size(&handle, &[], 0).is_none() {
            return (deleted, true);
        }
        kv_remove_bytes(&handle, &get_key_bytes());
        deleted += 1;
    }
    (deleted, false)
}

/// Deletes up to `max_rows` keys of the tables numbered `tables` of the
/// running service (rows and keys of secondary indexes: each key counts)
/// and returns how many it deleted. Every number must be one the
/// service's schema does not declare.
pub fn sweep_tables(tables: &[u16], max_rows: u32) -> u32 {
    let mut deleted = 0;
    for table in tables {
        if deleted >= max_rows {
            break;
        }
        deleted += sweep_prefix(&table_prefix(*table), max_rows - deleted).0;
    }
    deleted
}

/// Deletes one key of the tables numbered `tables`, for an action that
/// writes anyway. With no table numbers it does nothing, not one read.
#[inline]
pub fn sweep_one(tables: &[u16]) {
    if !tables.is_empty() {
        sweep_tables(tables, 1);
    }
}
