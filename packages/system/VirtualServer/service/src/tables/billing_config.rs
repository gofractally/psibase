use crate::tables::tables::*;

use async_graphql::ComplexObject;
use psibase::services::token_types::{Precision, TID};
use psibase::services::tokens2::{TokenRow, Wrapper as Tokens2};
use psibase::*;

impl BillingConfig {
    pub fn initialize(fee_receiver: AccountNumber, token: TID) {
        let table = crate::db::write::<BillingConfigTable, _>();
        assert!(
            table.get_index_pk().get(&()).is_none(),
            "Billing already initialized",
        );

        table
            .put(&BillingConfig {
                token,
                fee_receiver,
                enabled: false,
                floor: 0,
                history_price: 0,
                quiet_discount_ppm: 0,
            })
            .unwrap();
    }

    /// The settings of prepaid credit (gofractally/psibase#2408).
    pub fn set_params(floor: u64, history_price: u64, quiet_discount_ppm: u32) {
        assert!(
            quiet_discount_ppm <= 1_000_000,
            "the discount is in parts per million: at most 1000000",
        );
        let table = crate::db::write::<BillingConfigTable, _>();
        let mut config = table
            .get_index_pk()
            .get(&())
            .expect("Billing not yet initialized");
        config.floor = floor;
        config.history_price = history_price;
        config.quiet_discount_ppm = quiet_discount_ppm;
        table.put(&config).unwrap();
    }

    pub fn get() -> Option<Self> {
        crate::db::read::<BillingConfigTable, _>().get_index_pk().get(&())
    }

    /// The configuration if billing is enabled: one read answers both
    /// whether to bill and in which token.
    pub fn get_enabled() -> Option<Self> {
        Self::get().filter(|c| c.enabled)
    }

    pub fn get_assert() -> Self {
        crate::db::read::<BillingConfigTable, _>()
            .get_index_pk()
            .get(&())
            .expect("Billing not yet initialized")
    }

    pub fn is_initialized() -> bool {
        crate::db::read::<BillingConfigTable, _>().get_index_pk().get(&()).is_some()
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
    }

    /// The token resources are billed in.
    pub fn get_token() -> TokenRow {
        let config = Self::get_assert();
        Tokens2::call()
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
