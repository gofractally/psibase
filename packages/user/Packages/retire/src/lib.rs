//! Collecting the rows of retired tables.
//!
//! A service's package may leave a table out of its schema at any time:
//! `packages` accepts it and lists the table as retiring for as long as
//! rows remain under its prefix (`Packages::retiring`, see
//! `../TABLE-RETIREMENT.md`). The rows are in the service's own key space,
//! so only the service's own code can delete them. This crate is that
//! code. No row type is needed: a row is deleted by its key, and every key
//! under the table's prefix goes, the rows (index 0) and the keys of the
//! secondary indexes alike. Whatever the node credits for freed storage is
//! credited as for any other delete of the transaction.
//!
//! A service uses it in one of two ways, or both:
//!
//! 1. `cleanup`: an action anyone may call, which deletes up to `max` keys
//!    and does nothing when nothing is retiring:
//!
//!    ```ignore
//!    #[action]
//!    fn cleanup(max: u32) -> u32 {
//!        psibase_retire::sweep_retired(max)
//!    }
//!    ```
//!
//! 2. piggyback: the service's own actions each delete one key, so its
//!    users collect the table as they use the service:
//!
//!    ```ignore
//!    /// Table numbers this release dropped. Empty: nothing is compiled in.
//!    const RETIRED: &[u16] = &[3];
//!
//!    #[action]
//!    fn post(text: String) {
//!        psibase_retire::sweep_one(RETIRED);
//!        // ...
//!    }
//!    ```
//!
//! `sweep_one` belongs in actions that write, and only there: it opens the
//! retired table's prefix for writing, which a query may not do. It asks
//! `packages` nothing: the table numbers are compiled into the release
//! that drops the tables, so an action pays one seek under each listed
//! prefix and one delete. With an empty list it does nothing at all, not
//! one read: that is the state to return to, in the release after
//! `packages` shows nothing retiring. A number must never be listed while
//! the schema declares its table: the rows of a live table would be
//! deleted. `sweep_retired` cannot make that mistake (its list is what
//! `packages` recorded), at the price of a call to `packages`.
//!
//! This crate is beside the Packages service because the rule is there.
//! It should move into the SDK (`rust/psibase`) once the service macro can
//! generate both uses from the table declarations.

use psibase::{get_key_bytes, get_service, kv_greater_equal_value_size, kv_remove_bytes};
use psibase::{AccountNumber, DbId, KvHandle, KvMode, ServiceWrapper};

/// `UserService::RetiringTable` of the Packages service
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct RetiringTable {
    pub service: AccountNumber,
    /// Name of the database, as in a schema
    pub db: String,
    /// Table number
    pub table: u16,
    /// Table type name, as the schema had it
    pub name: Option<String>,
    /// Every key of the table starts with this
    pub prefix: Vec<u8>,
    /// The block whose schema dropped the table
    pub since: u32,
}

/// `UserService::RetiringStatus` of the Packages service
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
#[allow(non_snake_case)]
pub struct RetiringStatus {
    pub table: RetiringTable,
    /// Absent for a database that cannot be read in a transaction
    pub hasRows: Option<bool>,
}

/// The two actions of `packages` that are about retiring tables. (The
/// SDK's `psibase::services::packages` does not have them yet.)
#[psibase::service(name = "packages", dispatch = false)]
#[allow(non_snake_case, unused_variables)]
pub mod packages {
    use psibase::AccountNumber;

    /// The retiring tables of `service`
    #[action]
    fn retiring(service: AccountNumber) -> Vec<crate::RetiringStatus> {
        unimplemented!()
    }

    /// Forgets the retiring tables of `service` that have no rows left
    /// and returns how many are still retiring. Anyone may call it.
    #[action]
    fn retired(service: AccountNumber) -> u32 {
        unimplemented!()
    }
}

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

/// Deletes up to `max_rows` keys of the retiring tables of the running
/// service, as `packages` lists them, and returns how many it deleted.
/// When a table is seen to be empty, `packages` is told, so that it stops
/// listing the table and its number can be declared again.
///
/// It deletes nothing and writes nothing when nothing is retiring. Only
/// tables of the `service` database are collected: the others cannot be
/// read in a transaction.
pub fn sweep_retired(max_rows: u32) -> u32 {
    let service = get_service();
    let mut deleted = 0;
    let mut emptied = false;
    for entry in packages::Wrapper::call().retiring(service) {
        if entry.table.db != "service" {
            continue;
        }
        if entry.hasRows == Some(false) {
            emptied = true;
        } else if deleted < max_rows {
            let (count, empty) = sweep_prefix(&entry.table.prefix, max_rows - deleted);
            deleted += count;
            emptied |= empty;
        }
    }
    if emptied {
        packages::Wrapper::call().retired(service);
    }
    deleted
}

/// Deletes up to `max_rows` keys of the tables numbered `tables` of the
/// running service, without asking `packages`, and returns how many it
/// deleted. Every number must be one the service's schema no longer
/// declares.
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

/// The piggyback: deletes one key of the tables numbered `tables`. For
/// actions that write. With no table numbers it does nothing.
#[inline]
pub fn sweep_one(tables: &[u16]) {
    if !tables.is_empty() {
        sweep_tables(tables, 1);
    }
}
