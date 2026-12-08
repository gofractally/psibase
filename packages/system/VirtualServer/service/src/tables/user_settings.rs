use crate::resource_type::ResourceType;
use crate::tables::tables::*;
use async_graphql::ComplexObject;
use crate::fuel;
use psibase::services::token_types::Quantity;
use psibase::*;

pub const DEFAULT_AUTO_FILL_THRESHOLD_PERCENT: u8 = 20;

struct ResourceRequirement {
    disk: u64,
    net: u64,
    cpu: u64,
}

// Resources required for a simple token transfer. Network and CPU were
// measured by hand. Disk is in BILLED bytes (gofractally/psibase#2437): a
// transfer that makes one new row (the receiver's balance) stores the
// least a row is billed, 256. (It was 144, the row's key and value.)
const SIMPLE_ACTION_REQ: ResourceRequirement = ResourceRequirement {
    disk: 256,
    net: 113,
    cpu: 15,
};

const LARGE_TX_MULTIPLIER: u8 = 10;

fn simple_action_cost() -> u64 {
    let disk = CapacityPricing::get_assert(ResourceType::Disk)
        .curve_cost(SIMPLE_ACTION_REQ.disk)
        .value;
    let net = SIMPLE_ACTION_REQ.net * RateLimitPricing::get_assert(ResourceType::Net).price();
    let cpu = SIMPLE_ACTION_REQ.cpu * RateLimitPricing::get_assert(ResourceType::Cpu).price();
    disk + net + cpu
}

impl UserSettings {
    pub fn get(user: AccountNumber) -> Self {
        crate::db::read::<UserSettingsTable, _>()
            .get_index_pk()
            .get(&user)
            .unwrap_or_else(|| UserSettings {
                user,
                buffer_capacity: Self::get_default_buffer_capacity(),
                auto_fill_threshold_percent: DEFAULT_AUTO_FILL_THRESHOLD_PERCENT,
            })
    }

    pub fn configure_buffer(&mut self, config: Option<BufferConfig>) {
        if let Some(config) = config {
            assert!(
                config.threshold_percent <= 100,
                "Threshold must be between 0 and 100 inclusive",
            );
            if config.threshold_percent != 0 {
                // If the threshold is 0, capacity isn't used so it can be anything
                let min_buffer_size = Self::get_min_buffer_capacity();
                assert!(
                    config.capacity > min_buffer_size,
                    "Capacity must be greater than {} bytes",
                    min_buffer_size
                );
            }

            self.buffer_capacity = config.capacity;
            self.auto_fill_threshold_percent = config.threshold_percent;
            crate::db::write::<UserSettingsTable, _>().put(self).unwrap();
        } else {
            crate::db::write::<UserSettingsTable, _>().remove(self);
        }
    }

    pub fn to_sub_account_key(account: AccountNumber, sub_account: Option<String>) -> String {
        if let Some(sub_account) = sub_account {
            format!("{}.{}", account, sub_account)
        } else {
            account.to_string()
        }
    }

    /// The account's credit, or that of its reserve named `sub_account`:
    /// what it can spend without the token service being entered.
    pub fn get_credit(account: AccountNumber, sub_account: &Option<String>) -> u64 {
        Credit::get(account, sub_account).map_or(0, |row| row.credit)
    }

    /// What waits in the account's fuel escrow, or in that of its reserve
    /// named `sub_account`, to be taken into its credit. An escrow nobody
    /// has paid into holds nothing.
    pub fn get_escrow(account: AccountNumber, sub_account: &Option<String>) -> u64 {
        let token = BillingConfig::get_assert().token;
        fuel::balance(token, fuel::fuel(account, sub_account))
    }

    /// What the account has to spend on resources: its credit and what
    /// waits in its escrow (or those of its reserve named `sub_account`).
    pub fn get_resource_balance(account: AccountNumber, sub_account: Option<String>) -> Quantity {
        Quantity::new(
            Self::get_credit(account, &sub_account)
                .saturating_add(Self::get_escrow(account, &sub_account)),
        )
    }

    /// What a large transaction costs at the prices of now: the default
    /// of the floor under which a payer's escrow is looked at.
    pub fn get_large_tx_cost() -> u64 {
        simple_action_cost() * LARGE_TX_MULTIPLIER as u64
    }

    pub fn get_min_buffer_capacity() -> u64 {
        // Ensures that the large tx could still be submitted when at the refill threshold
        let large_tx_cost = Self::get_large_tx_cost();
        large_tx_cost * 100 / (DEFAULT_AUTO_FILL_THRESHOLD_PERCENT as u64)
    }

    pub fn get_default_buffer_capacity() -> u64 {
        // This factor is used to set the default buffer capacity to an arbitrary multiple
        // of the minimum buffer capacity
        const FACTOR: u64 = 5;
        Self::get_min_buffer_capacity() * FACTOR
    }
}

#[ComplexObject]
impl UserSettings {
    /// The minimum capacity of the resource buffer
    pub async fn min_buffer_capacity(&self) -> u64 {
        Self::get_min_buffer_capacity()
    }
}
