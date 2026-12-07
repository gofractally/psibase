//! The rows of prepaid credit (gofractally/psibase#2408). What a
//! transaction does to them is in `tx_cache::balance_cache`.

use crate::tables::tables::{Credit, CreditTable};
use psibase::services::virtual_server::res_sub_tag;
use psibase::{AccountNumber, Table};

pub use psibase::services::virtual_server::{BILLING_HISTORY, BILLING_QUIET};

/// The `reserve` of the row of an account's main fuel, or of its reserve
/// named `sub`.
pub fn reserve_key(sub: &Option<String>) -> String {
    sub.as_deref().map(res_sub_tag).unwrap_or_default()
}

impl Credit {
    pub fn get(account: AccountNumber, sub: &Option<String>) -> Option<Credit> {
        crate::db::read::<CreditTable, _>()
            .get_index_pk()
            .get(&(account, reserve_key(sub)))
    }

    /// [DB WRITE] Allocates when the row is new; keeps its size otherwise.
    pub fn put(&self) {
        crate::db::write::<CreditTable, _>().put(self).unwrap();
    }

    pub fn remove(&self) {
        crate::db::write::<CreditTable, _>().remove(self);
    }
}
