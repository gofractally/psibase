//! The fuel of an account's named reserves. An account's own fuel is in
//! its account row (`tx_cache::account`); what a transaction does to
//! either is in `tx_cache::balance_cache`.

use crate::tables::tables::{Credit, CreditTable};
use psibase::services::virtual_server::res_sub_tag;
use psibase::{AccountNumber, Table};

pub use psibase::services::virtual_server::{BILLING_HISTORY, BILLING_QUIET};

impl Credit {
    pub fn get(account: AccountNumber, sub: &str) -> Option<Credit> {
        crate::db::read::<CreditTable, _>()
            .get_index_pk()
            .get(&(account, res_sub_tag(sub)))
    }

    /// [DB WRITE] Allocates when the row is new; keeps its size otherwise.
    pub fn put(&self) {
        crate::db::write::<CreditTable, _>().put(self).unwrap();
    }

    pub fn remove(&self) {
        crate::db::write::<CreditTable, _>().remove(self);
    }
}
