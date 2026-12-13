use crate::tables::tables::*;

use async_graphql::ComplexObject;
use psibase::services::token_types::{Precision, TID};
use psibase::services::tokens::{TokenRow, Wrapper as Tokens};
use psibase::*;

thread_local! {
    /// The configuration as this execution read it: every call of this
    /// service in a transaction asks for it, and it is read once.
    /// Whatever writes the row puts the new one here.
    static READ: std::cell::RefCell<Option<Option<BillingConfig>>> = const { std::cell::RefCell::new(None) };
}

/// The commission rate a network starts with: a tenth.
pub const DEFAULT_COMMISSION_PPM: u32 = 100_000;

fn remember(config: &BillingConfig) {
    READ.with_borrow_mut(|read| *read = Some(Some(config.clone())));
}

impl BillingConfig {
    pub fn initialize(fee_receiver: AccountNumber, token: TID) {
        let table = crate::db::write::<BillingConfigTable, _>();
        assert!(
            table.get_index_pk().get(&()).is_none(),
            "Billing already initialized",
        );

        let config = BillingConfig {
            token,
            fee_receiver,
            enabled: false,
            history_price: 0,
            quiet_discount_ppm: 0,
            commission_ppm: DEFAULT_COMMISSION_PPM,
        };
        table.put(&config).unwrap();
        remember(&config);
    }

    /// The settings of billing events.
    pub fn set_params(history_price: u64, quiet_discount_ppm: u32) {
        assert!(
            quiet_discount_ppm <= 1_000_000,
            "the discount is in parts per million: at most 1000000",
        );
        let table = crate::db::write::<BillingConfigTable, _>();
        let mut config = table
            .get_index_pk()
            .get(&())
            .expect("Billing not yet initialized");
        config.history_price = history_price;
        config.quiet_discount_ppm = quiet_discount_ppm;
        table.put(&config).unwrap();
        remember(&config);
    }

    /// The commission rate.
    pub fn set_commission(commission_ppm: u32) {
        assert!(
            commission_ppm <= 1_000_000,
            "the commission rate is in parts per million: at most 1000000",
        );
        let table = crate::db::write::<BillingConfigTable, _>();
        let mut config = table
            .get_index_pk()
            .get(&())
            .expect("Billing not yet initialized");
        config.commission_ppm = commission_ppm;
        table.put(&config).unwrap();
        remember(&config);
    }

    /// ONE READ an execution, however often it is asked.
    pub fn get() -> Option<Self> {
        if let Some(read) = READ.with_borrow(|read| read.clone()) {
            return read;
        }
        let config = crate::db::read::<BillingConfigTable, _>()
            .get_index_pk()
            .get(&());
        READ.with_borrow_mut(|read| *read = Some(config.clone()));
        config
    }

    /// The configuration if billing is enabled: one read answers both
    /// whether to bill and in which token.
    pub fn get_enabled() -> Option<Self> {
        Self::get().filter(|c| c.enabled)
    }

    pub fn get_assert() -> Self {
        Self::get().expect("Billing not yet initialized")
    }

    pub fn is_initialized() -> bool {
        Self::get().is_some()
    }

    pub fn enable() {
        let table = crate::db::write::<BillingConfigTable, _>();
        let mut config = table
            .get_index_pk()
            .get(&())
            .expect("Billing not yet initialized");
        if config.enabled {
            return;
        }
        config.enabled = true;
        table.put(&config).unwrap();
        remember(&config);
    }

    /// The token resources are billed in.
    pub fn get_token() -> TokenRow {
        let config = Self::get_assert();
        Tokens::call()
            .getToken(config.token)
            .expect("Billing token not found")
    }

    /// The decimal places of the billing token.
    pub fn precision() -> Precision {
        Precision::new(Self::get_token().precision).unwrap()
    }
}

#[ComplexObject]
impl BillingConfig {
    pub async fn initialized(&self) -> bool {
        Self::is_initialized()
    }
}
