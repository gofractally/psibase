use crate::{
    math_utils::ppm_to_pct,
    resource_type::ResourceType,
    tables::tables::{
        BillingConfig, BillingConfigTable, CapacityPricing, InitRow, NetworkSpecs,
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
    },
};
use serde::Deserialize;
use serde_aux::field_attributes::deserialize_number_from_string;

#[derive(Deserialize, SimpleObject)]
#[graphql(complex)]
pub struct ConsumptionEvent {
    account: AccountNumber,
    #[graphql(skip)]
    #[serde(deserialize_with = "deserialize_number_from_string")]
    resource: u8,
    #[graphql(skip)]
    #[serde(deserialize_with = "deserialize_number_from_string")]
    amount: i64,
    #[graphql(skip)]
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cost: i64,
}

#[ComplexObject]
impl ConsumptionEvent {
    pub async fn resource(&self) -> &'static str {
        ResourceType::from_id(self.resource).name()
    }

    pub async fn amount(&self) -> i64 {
        match ResourceType::from_id(self.resource) {
            // Convert ns to ms
            ResourceType::Cpu => (self.amount as u64).div_ceil(1_000_000) as i64,
            ResourceType::Net | ResourceType::Disk => self.amount,
        }
    }

    pub async fn unit(&self) -> &'static str {
        ResourceType::from_id(self.resource).measurement_unit()
    }

    pub async fn cost(&self) -> String {
        if BillingConfig::get().is_none() {
            return "0".to_string();
        }
        let abs = Decimal::new(Quantity::new(self.cost.unsigned_abs()), BillingConfig::precision());
        if self.cost < 0 {
            format!("-{abs}")
        } else {
            abs.to_string()
        }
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
    /// Balance of the user's resource buffer
    balance: Decimal,

    /// The capacity of the user's resource buffer
    buffer_capacity: Decimal,

    /// `balance` as a whole number of the billing token's smallest unit, in
    /// decimal digits: for a reader that compares amounts and must not
    /// depend on how a decimal is written.
    balance_units: String,

    /// `buffer_capacity` in the same unit and form.
    buffer_capacity_units: String,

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

    /// Returns the current cost of consuming the specified number of bytes of disk
    async fn disk_cost(&self, bytes: u64) -> Decimal {
        let cost = CapacityPricing::get(ResourceType::Disk)
            .map(|p| p.get_cost(bytes))
            .unwrap_or(Quantity::new(0));
        Decimal::new(cost, BillingConfig::precision())
    }

    /// Returns the net refund (after fee) for freeing the specified number of bytes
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

        let balance = UserSettings::get_resource_balance(account, None);

        Ok(UserResources {
            balance: Decimal::new(balance, p),
            buffer_capacity: Decimal::new(Quantity::from(settings.buffer_capacity), p),
            balance_units: balance.value.to_string(),
            buffer_capacity_units: settings.buffer_capacity.to_string(),
            auto_fill_threshold_percent: settings.auto_fill_threshold_percent,
        })
    }

    /// Returns the history of resource-consumption events for the specified account.
    /// The specified account must have authorized the query.
    async fn consumed_history(
        &self,
        account: AccountNumber,
        resource: Option<ResourceType>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<EventConnection<ConsumptionEvent>> {
        self.check_user_auth(account)?;

        let mut conditions = vec!["account = ?".to_string()];
        let params = vec![account.to_string()];

        if let Some(r) = resource {
            conditions.push(format!("resource = {}", r.as_id()));
        }

        EventQuery::new("history.vserver.consumed")
            .condition_with_params(conditions.join(" AND "), params)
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
