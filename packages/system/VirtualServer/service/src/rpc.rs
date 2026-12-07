use crate::{
    math_utils::ppm_to_pct,
    resource_type::ResourceType,
    tables::tables::{
        BillingConfig, BillingConfigTable, CapacityPricing, Credit, InitRow, NetworkSpecs,
        NetworkSpecsTable, NetworkVariables, RateLimitPricing, ResourceProvider,
        ResourceProviderTable, ServerSpecs as InternalServerSpecs, UserSettings,
    },
};

use async_graphql::{connection::Connection, *};
use psibase::{
    AccountNumber, EventConnection, EventQuery, MethodNumber, RawKey, Table,
    TableQuery, is_auth,
    services::{
        token_types::{Decimal, Quantity},
        transact::ServiceMethod,
        virtual_server::{StorageCost, DEFAULT_STORAGE_REFUND_FEE_PPM},
    },
};
use serde::Deserialize;
use serde_aux::field_attributes::deserialize_number_from_string;

/// What one transaction cost an account that has its billing kept in the
/// history (`set_billing_events`).
#[derive(Deserialize)]
pub struct BilledEvent {
    account: AccountNumber,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    reserve: u8,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_bytes: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_ns: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_bytes: i64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_cost: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_cost: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_cost: i64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cost: i64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    credit: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_added: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_removed: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    write_only_bytes: u64,
}

fn signed_decimal(units: i64) -> String {
    let abs = Decimal::new(Quantity::new(units.unsigned_abs()), BillingConfig::precision());
    if units < 0 {
        format!("-{abs}")
    } else {
        abs.to_string()
    }
}

#[Object]
impl BilledEvent {
    pub async fn account(&self) -> AccountNumber {
        self.account
    }

    /// Whether it was charged to one of the account's named reserves.
    pub async fn reserve(&self) -> bool {
        self.reserve != 0
    }

    /// The transaction's size, in bytes.
    pub async fn net_bytes(&self) -> u64 {
        self.net_bytes
    }

    /// The time the transaction ran, in milliseconds, rounded up.
    pub async fn cpu_ms(&self) -> u64 {
        self.cpu_ns.div_ceil(1_000_000)
    }

    /// The net of the objective state it stored, in billed bytes: added
    /// less removed. What `diskCost` is the one charge or refund for.
    pub async fn disk_bytes(&self) -> i64 {
        self.disk_bytes
    }

    /// The billed bytes its writes added to objective state.
    pub async fn disk_added(&self) -> u64 {
        self.disk_added
    }

    /// The billed bytes its writes removed from objective state.
    pub async fn disk_removed(&self) -> u64 {
        self.disk_removed
    }

    /// The billed bytes it wrote to the write-only database (events).
    /// Recorded; not charged.
    pub async fn write_only_bytes(&self) -> u64 {
        self.write_only_bytes
    }

    /// What its bytes cost.
    pub async fn net_cost(&self) -> String {
        if BillingConfig::get().is_none() {
            return "0".to_string();
        }
        signed_decimal(self.net_cost as i64)
    }

    /// What its time cost.
    pub async fn cpu_cost(&self) -> String {
        if BillingConfig::get().is_none() {
            return "0".to_string();
        }
        signed_decimal(self.cpu_cost as i64)
    }

    /// The one charge for the net of the state it stored, or (negative)
    /// the one refund, after the fee, for a net decrease.
    pub async fn disk_cost(&self) -> String {
        if BillingConfig::get().is_none() {
            return "0".to_string();
        }
        signed_decimal(self.disk_cost)
    }

    /// What it cost in all (with the price of this record); negative when
    /// more was refunded than charged.
    pub async fn cost(&self) -> String {
        if BillingConfig::get().is_none() {
            return "0".to_string();
        }
        signed_decimal(self.cost)
    }

    /// `cost` as a whole number of the billing token's smallest unit.
    pub async fn cost_units(&self) -> String {
        self.cost.to_string()
    }

    /// The credit that remained after it.
    pub async fn credit(&self) -> String {
        if BillingConfig::get().is_none() {
            return "0".to_string();
        }
        Decimal::new(Quantity::new(self.credit), BillingConfig::precision()).to_string()
    }

    /// `credit` as a whole number of the billing token's smallest unit.
    pub async fn credit_units(&self) -> String {
        self.credit.to_string()
    }
}

#[derive(Deserialize)]
pub struct BlockUsageEvent {
    // The amount of network usage in the block in ppm (parts per million) of total capacity
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_usage_ppm: u32,
    // The amount of CPU usage in the block in ppm (parts per million) of total capacity
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_usage_ppm: u32,
    // Disk utilization in ppm (cumulative, not per-block)
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_usage_ppm: u32,
}

#[Object]
impl BlockUsageEvent {
    /// The amount of network usage in the block as a percentage of total capacity
    pub async fn net_usage_pct(&self) -> Decimal {
        ppm_to_pct(self.net_usage_ppm as u64)
    }

    /// The amount of CPU usage in the block as a percentage of total capacity
    pub async fn cpu_usage_pct(&self) -> Decimal {
        ppm_to_pct(self.cpu_usage_ppm as u64)
    }

    /// Disk utilization as a percentage of total capacity
    pub async fn disk_usage_pct(&self) -> Decimal {
        ppm_to_pct(self.disk_usage_ppm as u64)
    }
}

/// The token resources are billed in.
#[derive(SimpleObject)]
pub struct BillingToken {
    pub id: u32,
    /// Its decimal places.
    pub precision: u8,
    /// Its symbol; empty: it has none.
    pub symbol: String,
}

#[derive(SimpleObject)]
pub struct ServerSpecs {
    /// Amount of bandwidth capacity per second per server
    pub net_bps: u64,
    /// Amount of storage space in bytes per server
    pub storage_bytes: u64,
    /// Suggested minimum amount of memory in bytes per server
    pub recommended_min_memory_bytes: u64,
}

#[derive(SimpleObject)]
pub struct UserResources {
    /// What the account has to spend on resources: `credit` and `escrow`
    /// together.
    balance: Decimal,

    /// The account's credit with the billing service: what its
    /// transactions are charged to. No token moves when it is spent.
    credit: Decimal,

    /// What waits in the account's fuel escrow in the token service, where
    /// what is bought for it arrives. It is taken whole into the credit
    /// when the credit runs low.
    escrow: Decimal,

    /// The capacity of the user's resource buffer
    buffer_capacity: Decimal,

    /// `balance` as a whole number of the billing token's smallest unit, in
    /// decimal digits: for a reader that compares amounts and must not
    /// depend on how a decimal is written.
    balance_units: String,

    /// `credit` in the same unit and form.
    credit_units: String,

    /// `escrow` in the same unit and form.
    escrow_units: String,

    /// `buffer_capacity` in the same unit and form.
    buffer_capacity_units: String,

    /// The account's choice of billing events: 0, a UI event for each
    /// transaction and nothing kept; 1, a history event as well, which it
    /// pays for; 2, none.
    billing_events: u8,

    /// The percentage at which client-side tooling should attempt to refill the user's
    /// resource buffer. A value of 0 means that the client should not auto refill.
    auto_fill_threshold_percent: u8,
}

//  Derived from expected 80% of reads/writes in 20% of the total storage, targeting
//    the 80% serviced entirely in memory
const MEMORY_RATIO: u8 = 5;

pub struct Query {
    pub user: Option<AccountNumber>,
}

fn auth_err(user: AccountNumber) -> async_graphql::Result<()> {
    Err(async_graphql::Error::new(format!(
        "permission denied: '{}' must authorize your app to make this query.",
        user
    )))
}

fn serve_sys() -> ServiceMethod {
    ServiceMethod {
        service: crate::Wrapper::SERVICE,
        method: MethodNumber::from(<crate::action_structs::serveSys as psio::interface::Method>::NAME),
    }
}

impl Query {
    fn check_user_auth(&self, user: AccountNumber) -> async_graphql::Result<()> {
        let authorizers = self.user.map(|u| vec![u]).unwrap_or_default();
        if self.user == Some(user) || is_auth(user, Some(serve_sys()), authorizers) {
            Ok(())
        } else {
            auth_err(user)
        }
    }
}

#[Object]
impl Query {
    /// Returns the current billing configuration
    async fn get_billing_config(&self) -> Option<BillingConfig> {
        crate::db::read::<BillingConfigTable, _>().get_index_pk().get(&())
    }

    /// Returns the current server specs.
    ///
    /// These specifications are effectively the minimum specs that any full
    /// node must have available.
    ///
    /// `recommended_min_memory_bytes` is the minimum *suggested* amount of memory in bytes
    /// per server. Any less than this amount of memory may result in degraded
    /// node performance.
    async fn get_server_specs(&self) -> ServerSpecs {
        let server_specs = InternalServerSpecs::get().unwrap_or_default();

        let vars = NetworkVariables::get();
        let recommended_min_memory_bytes = vars.obj_storage_bytes / MEMORY_RATIO as u64;

        ServerSpecs {
            net_bps: server_specs.net_bps,
            storage_bytes: server_specs.storage_bytes,
            recommended_min_memory_bytes,
        }
    }

    /// Returns the current network variables that are used to derive the network
    /// specs from the server specs.
    async fn get_network_variables(&self) -> NetworkVariables {
        NetworkVariables::get()
    }

    /// Returns the current network specs.
    ///
    /// These are the specifications of the server as perceived by users of the network.
    /// These are therefore the specs that are relevant for metering/billing.
    async fn get_network_specs(&self) -> NetworkSpecs {
        crate::db::read::<NetworkSpecsTable, _>().get_index_pk().get(&()).unwrap()
    }

    /// Returns the data related to pricing of network bandwidth
    async fn network_pricing(&self) -> Option<RateLimitPricing> {
        RateLimitPricing::get(ResourceType::Net)
    }

    /// Returns the data related to pricing of CPU time
    async fn cpu_pricing(&self) -> Option<RateLimitPricing> {
        RateLimitPricing::get(ResourceType::Cpu)
    }

    /// Returns the data related to pricing of disk storage
    async fn disk_pricing(&self) -> Option<CapacityPricing> {
        CapacityPricing::get(ResourceType::Disk)
    }

    /// Returns the objective disk bytes already written when the service was initialized
    async fn db_prealloc(&self) -> u64 {
        InitRow::used_bytes()
    }

    /// What storage costs, in force now. A row is billed
    /// `rowOverhead + max(key + value, minObject)`, the key with the prefix
    /// of the service's table. A transaction is charged once for the net
    /// of the billed bytes its rows add and remove (`diskCost`), or
    /// refunded once for a net decrease (`diskRefund`): the price of the
    /// freed bytes now less the network's refund fee, `refundFeePpm` parts
    /// per million of it.
    async fn storage_cost(&self) -> StorageCost {
        let refund_fee_ppm = CapacityPricing::get(ResourceType::Disk)
            .map_or(DEFAULT_STORAGE_REFUND_FEE_PPM, |p| p.fee_ppm);
        StorageCost::of(&crate::db::chain_config(), refund_fee_ppm)
    }

    /// What one row with a stored key of `keyLen` bytes and a value of
    /// `valueLen` bytes is billed as, in bytes, under `storageCost`.
    async fn row_cost(&self, key_len: u64, value_len: u64) -> u64 {
        crate::db::chain_config().storage_cost(key_len as usize, value_len as usize)
    }

    /// The token resources are billed in: its id, its decimals and its
    /// symbol (empty: it has none). Nothing before billing is initialized.
    async fn billing_token(&self) -> Option<BillingToken> {
        BillingConfig::get()?;
        let token = BillingConfig::get_token();
        Some(BillingToken {
            id: token.id,
            precision: token.precision,
            symbol: if token.symbol == AccountNumber::new(0) {
                String::new()
            } else {
                token.symbol.to_string()
            },
        })
    }

    /// Returns the current cost of a transaction's net increase of `bytes`
    /// billed bytes of objective storage (see `storageCost`)
    async fn disk_cost(&self, bytes: u64) -> Decimal {
        let cost = CapacityPricing::get(ResourceType::Disk)
            .map(|p| p.get_cost(bytes))
            .unwrap_or(Quantity::new(0));
        Decimal::new(cost, BillingConfig::precision())
    }

    /// Returns the refund for a transaction's net decrease of `bytes`
    /// billed bytes of objective storage: their price now, less the
    /// network's refund fee (`storageCost { refundFeePpm }`)
    async fn disk_refund(&self, bytes: u64) -> Decimal {
        let refund = CapacityPricing::get(ResourceType::Disk)
            .map(|p| p.refund_quote(bytes))
            .unwrap_or(Quantity::new(0));
        Decimal::new(refund, BillingConfig::precision())
    }

    /// What an account pays to give an account it creates enough fuel to act:
    /// the smallest resource buffer, a fifth of a standard one, which is also
    /// the level under which a buffer is refilled. None while billing is off:
    /// then a new account needs no fuel.
    async fn new_account_fuel(&self) -> Option<Decimal> {
        let config = BillingConfig::get().filter(|c| c.enabled)?;
        let _ = config;
        Some(Decimal::new(
            Quantity::from(UserSettings::get_min_buffer_capacity()),
            BillingConfig::precision(),
        ))
    }

    /// Returns information related to the account's resource buffer.
    /// The specified account must have authorized the query.
    async fn user_resources(&self, account: AccountNumber) -> async_graphql::Result<UserResources> {
        self.check_user_auth(account)?;

        if BillingConfig::get().is_none() {
            return Err(async_graphql::Error::new("billing not initialized"));
        }
        let p = BillingConfig::precision();

        let settings = UserSettings::get(account);

        let row = Credit::get(account, &None);
        let credit = row.as_ref().map_or(0, |r| r.credit);
        let escrow = UserSettings::get_escrow(account, &None);
        let balance = Quantity::new(credit.saturating_add(escrow));

        Ok(UserResources {
            balance: Decimal::new(balance, p),
            credit: Decimal::new(Quantity::new(credit), p),
            escrow: Decimal::new(Quantity::new(escrow), p),
            buffer_capacity: Decimal::new(Quantity::from(settings.buffer_capacity), p),
            balance_units: balance.value.to_string(),
            credit_units: credit.to_string(),
            escrow_units: escrow.to_string(),
            billing_events: row.map_or(0, |r| r.events),
            buffer_capacity_units: settings.buffer_capacity.to_string(),
            auto_fill_threshold_percent: settings.auto_fill_threshold_percent,
        })
    }

    /// What each transaction cost the specified account, newest last: the
    /// records kept for an account that has its billing kept in the history
    /// (`set_billing_events`), from when it turned that on. Empty for an
    /// account that has not: its record is the one its own client keeps.
    /// The specified account must have authorized the query.
    async fn billed_history(
        &self,
        account: AccountNumber,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<EventConnection<BilledEvent>> {
        self.check_user_auth(account)?;

        EventQuery::new("history.vserver.billed")
            .condition_with_params("account = ?".to_string(), vec![account.to_string()])
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
    }

    /// Returns the history of block usage events
    ///
    /// This event is emitted at some interval (e.g. every 10 blocks). It contains a summary of the
    /// average resource consumption of the network in the latest block.
    async fn block_usage_history(
        &self,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<EventConnection<BlockUsageEvent>> {
        EventQuery::new("history.vserver.block_summary")
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
    }

    /// Registered resource providers and their payment portals.
    async fn resource_providers(
        &self,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<RawKey, ResourceProvider>> {
        TableQuery::new(crate::db::read::<ResourceProviderTable, _>().get_index_pk())
            .first(first)
            .last(last)
            .before(before)
            .after(after)
            .query()
            .await
    }
}
