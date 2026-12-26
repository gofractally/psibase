use crate::fuel;
use crate::math_utils::{add_or_fail, mul_or_fail, narrow_or_fail};
use crate::resource_type::ResourceType;
use crate::tables::tables::*;
use async_graphql::ComplexObject;
use psibase::*;

pub const DEFAULT_AUTO_FILL_THRESHOLD_PERCENT: u8 = 20;

struct ResourceRequirement {
    disk: u64,
    net: u64,
    cpu: u64,
}

// Resources required for a simple token transfer, MEASURED on a live
// chain (psinode-rs, a transfer signed with one secp256k1 key;
// gofractally/psibase#2445): 228 bytes of network; 1 billable unit of CPU
// (it runs well under the unit, a millisecond, and a transaction is billed
// a whole unit at least); and, in BILLED bytes (gofractally/psibase#2437),
// the one new row it makes: the receiver's row in the token service, a
// key of 40 bytes and a value of 40, which the node counts as
// `storage_cost(40, 40)` = 80 + 12 + 25 = 117 (gofractally/psibase#2509).
// (The row was 48 + 48 and so 144 while an address's tag was two words;
// before the curve it was 256, the least a row was billed. Before that
// the three were 113, 15 and 144: the network figure was of an unsigned
// transfer, the CPU figure of a smaller unit, the disk figure the row's
// key and value.)

/// The length of the key of an address row of the token service, as the
/// node stores it: the service's account and the table's number, the
/// index, then beneficiary, token, trustee, kind and the 64-bit tag.
/// (Held to the rows the token service stores by
/// `tests::storage::a_simple_action_is_priced_by_the_token_services_address_row_as_it_is_stored`.)
pub(crate) const TOKEN_ADDRESS_ROW_KEY: u64 = 40;
/// The length of that row's value.
pub(crate) const TOKEN_ADDRESS_ROW_VALUE: u64 = 40;
/// What the node bills that row as: the disk part of a simple action.
#[cfg(test)]
pub(crate) const SIMPLE_ACTION_DISK: u64 = SIMPLE_ACTION_REQ.disk;

const SIMPLE_ACTION_REQ: ResourceRequirement = ResourceRequirement {
    disk: psibase::storage_cost(TOKEN_ADDRESS_ROW_KEY, TOKEN_ADDRESS_ROW_VALUE),
    net: 228,
    cpu: 1,
};

const LARGE_TX_MULTIPLIER: u8 = 10;

/// What the figures below are refused as when a price is so high that
/// they do not fit 64 bits (`buffer capacity overflow`): none of them
/// wraps.
const WHAT: &str = "buffer capacity";

fn simple_action_cost() -> u64 {
    let disk = CapacityPricing::get_assert(ResourceType::Disk)
        .curve_cost(SIMPLE_ACTION_REQ.disk)
        .value;
    let net = mul_or_fail(
        SIMPLE_ACTION_REQ.net,
        RateLimitPricing::get_assert(ResourceType::Net).price(),
        WHAT,
    );
    let cpu = mul_or_fail(
        SIMPLE_ACTION_REQ.cpu,
        RateLimitPricing::get_assert(ResourceType::Cpu).price(),
        WHAT,
    );
    add_or_fail(add_or_fail(disk, net, WHAT), cpu, WHAT)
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
            crate::db::write::<UserSettingsTable, _>()
                .put(self)
                .unwrap();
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

    /// The account's fuel, or that of its reserve named `sub_account`:
    /// the number billing lowers.
    pub fn get_credit(account: AccountNumber, sub_account: &Option<String>) -> u64 {
        match sub_account {
            None => crate::tx_cache::account::get(account).fuel,
            Some(sub) => Credit::get(account, sub).map_or(0, |row| row.credit),
        }
    }

    /// What waits in the account's fuel escrow, or in that of its reserve
    /// named `sub_account`, to be taken into its credit. An escrow nobody
    /// has paid into holds nothing.
    pub fn get_escrow(account: AccountNumber, sub_account: &Option<String>) -> u64 {
        let token = BillingConfig::get_assert().token;
        fuel::balance(token, fuel::fuel(account, sub_account))
    }

    /// What a large transaction costs at the prices of now.
    pub fn get_large_tx_cost() -> u64 {
        mul_or_fail(simple_action_cost(), LARGE_TX_MULTIPLIER as u64, WHAT)
    }

    pub fn get_min_buffer_capacity() -> u64 {
        // Ensures that the large tx could still be submitted when at the refill threshold
        let large_tx_cost = Self::get_large_tx_cost();
        // (The product in 128 bits; the threshold is a constant, not 0.)
        narrow_or_fail(
            large_tx_cost as u128 * 100 / (DEFAULT_AUTO_FILL_THRESHOLD_PERCENT as u128),
            WHAT,
        )
    }

    pub fn get_default_buffer_capacity() -> u64 {
        // This factor is used to set the default buffer capacity to an arbitrary multiple
        // of the minimum buffer capacity
        const FACTOR: u64 = 5;
        mul_or_fail(Self::get_min_buffer_capacity(), FACTOR, WHAT)
    }
}

#[ComplexObject]
impl UserSettings {
    /// The minimum capacity of the resource buffer
    pub async fn min_buffer_capacity(&self) -> u64 {
        Self::get_min_buffer_capacity()
    }
}
