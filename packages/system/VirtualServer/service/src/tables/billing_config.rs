use crate::tables::tables::*;

use async_graphql::ComplexObject;
use psibase::services::tokens::{Precision, TID};
use psibase::services::tokens2::{TokenRow, Wrapper as Tokens2};
use psibase::*;

impl BillingConfig {
    pub fn initialize(fee_receiver: AccountNumber, token: TID) {
        let table = BillingConfigTable::read_write();
        assert!(
            table.get_index_pk().get(&()).is_none(),
            "Billing already initialized",
        );

        table
            .put(&BillingConfig {
                token,
                fee_receiver,
                enabled: false,
            })
            .unwrap();
    }

    pub fn get() -> Option<Self> {
        BillingConfigTable::read().get_index_pk().get(&())
    }

    pub fn get_assert() -> Self {
        BillingConfigTable::read()
            .get_index_pk()
            .get(&())
            .expect("Billing not yet initialized")
    }

    pub fn is_initialized() -> bool {
        BillingConfigTable::read().get_index_pk().get(&()).is_some()
    }

    pub fn enable() {
        let table = BillingConfigTable::read_write();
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
