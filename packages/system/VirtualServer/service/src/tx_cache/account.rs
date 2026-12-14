//! The account rows of the running transaction (`DiskAccountRow`: an
//! account's fuel and its disk, in one row).
//!
//! A ROW IS READ ONCE AND WRITTEN ONCE. The first that asks for an
//! account's row reads it; billing and the disk movements then work on
//! the copy kept here; settlement writes it, if it changed. Where
//! something has to be in the database before the transaction ends (a
//! refill, which moves tokens; `buy_disk` and `sell_disk`, inside an
//! action) the row is written there, and again at settlement only if it
//! changed since.
//!
//! WHAT A TRANSACTION DID TO AN ACCOUNT'S DISK is added up here as well
//! (`Moved`), for the one record its payer is told (`events::billed`):
//! no event is emitted for a movement.

use crate::tables::tables::{DiskAccountRow, DiskAccountTable};
use psibase::services::transact::Wrapper as Transact;
use psibase::{AccountNumber, ServiceWrapper, Table};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// What one transaction did to an account's disk, in billed bytes, and
/// what the bytes it took from the market cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moved {
    pub from_reserve: u64,
    pub from_market: u64,
    pub bought: u64,
    pub sold: u64,
    pub freed: u64,
    pub pooled: u64,
    pub redeemed: u64,
    pub curve: u64,
    pub surge: u64,
}

struct Cached {
    row: DiskAccountRow,
    /// The row as the database has it; nothing: it has none.
    stored: Option<DiskAccountRow>,
}

thread_local! {
    // Ordered: settlement writes the rows, in the same order on every node.
    static ROWS: RefCell<BTreeMap<AccountNumber, Cached>> = const { RefCell::new(BTreeMap::new()) };
    static MOVED: RefCell<BTreeMap<AccountNumber, Moved>> = const { RefCell::new(BTreeMap::new()) };
}

fn blank(account: AccountNumber) -> DiskAccountRow {
    DiskAccountRow {
        account,
        ..Default::default()
    }
}

fn with<R>(account: AccountNumber, f: impl FnOnce(&mut Cached) -> R) -> R {
    ROWS.with_borrow_mut(|rows| {
        let cached = rows.entry(account).or_insert_with(|| {
            // ONE GET of this service's own table.
            let stored = crate::db::read::<DiskAccountTable, _>()
                .get_index_pk()
                .get(&account);
            Cached {
                row: stored.clone().unwrap_or_else(|| blank(account)),
                stored,
            }
        });
        f(cached)
    })
}

/// The account's row as the transaction has it (all nothing: it has none).
pub fn get(account: AccountNumber) -> DiskAccountRow {
    with(account, |cached| cached.row.clone())
}

/// Whether the row is in the database.
pub fn stored(account: AccountNumber) -> bool {
    with(account, |cached| cached.stored.is_some())
}

/// Changes the row as the transaction has it. Nothing is written.
pub fn update(account: AccountNumber, f: impl FnOnce(&mut DiskAccountRow)) {
    with(account, |cached| f(&mut cached.row))
}

/// Writes the account's row if it differs from what the database has.
///
/// [DB WRITE] A new row is 239 billed bytes (a key of 19 bytes and a value
/// of 126: 145 + 12 + 145 * 145 / 256), once per account. With
/// `system`, a new row is bracketed as the system's own
/// (`Transact::systemWrite`): for a write inside a user's action. At
/// settlement everything is the system's already.
pub fn write(account: AccountNumber, system: bool) {
    let Some((row, new)) = with(account, |cached| {
        let changed = match &cached.stored {
            Some(stored) => *stored != cached.row,
            None => cached.row != blank(account),
        };
        changed.then(|| (cached.row.clone(), cached.stored.is_none()))
    }) else {
        return;
    };
    let bracket = new && system;
    if bracket {
        Transact::call().systemWrite(true);
    }
    crate::db::write::<DiskAccountTable, _>().put(&row).unwrap();
    if bracket {
        Transact::call().systemWrite(false);
    }
    with(account, |cached| cached.stored = Some(row));
}

/// Writes every row that changed: at settlement.
pub fn write_all() {
    let accounts: Vec<AccountNumber> = ROWS.with_borrow(|rows| rows.keys().copied().collect());
    for account in accounts {
        write(account, false);
    }
}

/// Adds to what the transaction did to the account's disk.
pub fn moved(account: AccountNumber, f: impl FnOnce(&mut Moved)) {
    MOVED.with_borrow_mut(|moved| f(moved.entry(account).or_default()))
}

/// What the transaction did to the account's disk; told once.
pub fn take_moved(account: AccountNumber) -> Moved {
    MOVED.with_borrow_mut(|moved| moved.remove(&account).unwrap_or_default())
}
