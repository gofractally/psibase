use crate::{
    math_utils::ppm_to_pct,
    resource_type::ResourceType,
    tables::disk::{self, Disk},
    tables::tables::{
        BillingConfig, BillingConfigTable, CapacityPricing, Credit, DiskAccountRow, DiskPool, DiskSurge,
        InitRow, NetworkSpecs, NetworkSpecsTable, NetworkVariables, RateLimitPricing,
        ResourceProvider, ResourceProviderTable, ServerSpecs as InternalServerSpecs, UserSettings,
    },
};

use async_graphql::{connection::{Connection, Edge}, *};
use psibase::{
    AccountNumber, EventConnection, EventQuery, MethodNumber, RawKey, Table,
    TableQuery, is_auth,
    services::{
        token_types::{Decimal, Quantity},
        transact::ServiceMethod,
        virtual_server::{DiskParams, StorageCost},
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
    /// less removed.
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

    /// What disk taken from the market cost it (the curve's price and
    /// the surge fee) less what giving reserved disk back paid it.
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

fn units(value: u64) -> String {
    value.to_string()
}

fn amount(value: u64) -> Decimal {
    crate::tables::capacity_limit_pricing::sys_decimal(value)
}

fn signed_amount(value: i64) -> String {
    let abs = amount(value.unsigned_abs());
    if value < 0 {
        format!("-{abs}")
    } else {
        abs.to_string()
    }
}

/// The state of the network's resources, every 10 blocks. Disk figures
/// are billed bytes; prices of disk are per MB (1,000,000 bytes).
#[derive(Deserialize)]
pub struct BlockUsageEvent {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    block_num: u32,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    time_sec: u32,
    // The amount of network usage in the block in ppm (parts per million) of total capacity
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_usage_ppm: u32,
    // The amount of CPU usage in the block in ppm (parts per million) of total capacity
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_usage_ppm: u32,
    // Disk utilization in ppm (cumulative, not per-block)
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_usage_ppm: u32,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_used: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_reserved: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_pool: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_unpaid: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_capacity: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    spot_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    surge_fee: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    surge_ppm: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_index: u64,
}

#[Object]
impl BlockUsageEvent {
    pub async fn block_num(&self) -> u32 {
        self.block_num
    }

    /// The block's time, in seconds since 1970.
    pub async fn time_sec(&self) -> u32 {
        self.time_sec
    }

    /// The amount of network usage in the block as a percentage of total capacity
    pub async fn net_usage_pct(&self) -> Decimal {
        ppm_to_pct(self.net_usage_ppm as u64)
    }

    /// The amount of CPU usage in the block as a percentage of total capacity
    pub async fn cpu_usage_pct(&self) -> Decimal {
        ppm_to_pct(self.cpu_usage_ppm as u64)
    }

    /// Disk taken (stored or reserved) as a percentage of total capacity
    pub async fn disk_usage_pct(&self) -> Decimal {
        ppm_to_pct(self.disk_usage_ppm as u64)
    }

    /// The price of one billable unit of CPU time.
    pub async fn cpu_price(&self) -> Decimal {
        amount(self.cpu_price)
    }

    /// The price of one billable unit of network.
    pub async fn net_price(&self) -> Decimal {
        amount(self.net_price)
    }

    /// Bytes stored, the unpaid ones among them.
    pub async fn disk_used(&self) -> u64 {
        self.disk_used
    }

    /// Bytes accounts hold reserved and unused.
    pub async fn disk_reserved(&self) -> u64 {
        self.disk_reserved
    }

    /// Bytes in the pool of freed bytes.
    pub async fn disk_pool(&self) -> u64 {
        self.disk_pool
    }

    /// Bytes stored that nobody paid for.
    pub async fn disk_unpaid(&self) -> u64 {
        self.disk_unpaid
    }

    pub async fn disk_capacity(&self) -> u64 {
        self.disk_capacity
    }

    /// The curve's price of disk, per MB.
    pub async fn spot_price(&self) -> Decimal {
        amount(self.spot_price)
    }

    /// The network surge fee, per MB.
    pub async fn surge_fee(&self) -> Decimal {
        amount(self.surge_fee)
    }

    /// The network surge, in parts per million of the curve's price.
    pub async fn surge_ppm(&self) -> u64 {
        self.surge_ppm
    }

    /// The disk price index, per MB.
    pub async fn disk_index(&self) -> Decimal {
        amount(self.disk_index)
    }
}

/// One movement of an account's disk (`disk_moved`).
#[derive(Deserialize)]
pub struct DiskMovedEvent {
    account: AccountNumber,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    kind: u8,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    bytes: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    tokens: i64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    curve: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_surge: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    acct_surge: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    basis_delta: i64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    reserved: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    paid: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cost_basis: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    spot_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    block_num: u32,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    time_sec: u32,
    /// The event's number: the cursor of the history.
    #[serde(deserialize_with = "deserialize_number_from_string")]
    id: u64,
}

#[Object]
impl DiskMovedEvent {
    /// The block it happened in.
    pub async fn block(&self) -> u32 {
        self.block_num
    }

    /// That block's time, in seconds since 1970.
    pub async fn time(&self) -> u32 {
        self.time_sec
    }

    pub async fn account(&self) -> AccountNumber {
        self.account
    }

    /// `reserve`, `useReserved`, `useMarket`, `free`, `giveBack`;
    /// `pooled` (bytes the account's transaction removed beyond what the
    /// account had paid for: they went to the pool of freed bytes);
    /// `redeemed` (bytes of the pool accrued to the account, made its
    /// reserved bytes at the start of a transaction); or `returned`
    /// (bytes that went back to the market while no account had paid for
    /// any).
    pub async fn kind(&self) -> &'static str {
        use psibase::services::virtual_server::*;
        match self.kind {
            DISK_RESERVE => "reserve",
            DISK_USE_RESERVED => "useReserved",
            DISK_USE_MARKET => "useMarket",
            DISK_FREE => "free",
            DISK_GIVE_BACK => "giveBack",
            DISK_POOLED => "pooled",
            DISK_REDEEMED => "redeemed",
            DISK_RETURNED => "returned",
            _ => "unknown",
        }
    }

    /// The billed bytes moved.
    pub async fn bytes(&self) -> u64 {
        self.bytes
    }

    /// What the account paid; negative: what it was paid.
    pub async fn tokens(&self) -> String {
        signed_amount(self.tokens)
    }

    pub async fn tokens_units(&self) -> String {
        self.tokens.to_string()
    }

    /// The curve's part: its price for bytes taken, what it released for
    /// bytes given back or returned.
    pub async fn curve(&self) -> Decimal {
        amount(self.curve)
    }

    /// The network surge fee paid.
    pub async fn net_surge(&self) -> Decimal {
        amount(self.net_surge)
    }

    /// The account's own surge fee paid.
    pub async fn acct_surge(&self) -> Decimal {
        amount(self.acct_surge)
    }

    /// The change of the reservation's cost basis: for a free and a
    /// redemption, the bytes' share of the account's cost in use.
    pub async fn basis_delta(&self) -> String {
        signed_amount(self.basis_delta)
    }

    /// The account's reserved bytes after.
    pub async fn reserved(&self) -> u64 {
        self.reserved
    }

    /// The account's bytes paid for after.
    pub async fn paid(&self) -> u64 {
        self.paid
    }

    /// The reservation's cost basis after.
    pub async fn cost_basis(&self) -> Decimal {
        amount(self.cost_basis)
    }

    /// The curve's price after, per MB.
    pub async fn spot_price(&self) -> Decimal {
        amount(self.spot_price)
    }
}

/// The state of disk now. Bytes are billed bytes; prices are per MB
/// (1,000,000 bytes) in the billing token; each has a twin ending `Units`
/// with the whole number of the token's smallest unit.
#[derive(SimpleObject)]
pub struct DiskState {
    /// All there is.
    capacity: u64,
    /// Bytes stored, the unpaid ones among them.
    used: u64,
    /// Bytes accounts hold reserved and unused.
    reserved: u64,
    /// Bytes in the pool of freed bytes: removed in transactions whose
    /// payers had not paid for them, accrued to the accounts that have
    /// paid for disk and not yet redeemed.
    pool_bytes: u64,
    /// Of the pool's bytes, those not yet divided among accounts.
    pool_undivided: u64,
    /// The sum of every account's bytes paid for.
    paid: u64,
    /// Bytes stored that nobody paid for.
    unpaid: u64,
    /// Bytes left: neither stored, reserved nor in the pool.
    left: u64,
    /// The billing tokens the curve holds.
    collateral: Decimal,
    collateral_units: String,
    /// The curve's price of the next byte.
    spot_price: Decimal,
    spot_price_units: String,
    /// The network surge fee on a byte from the market.
    surge_fee: Decimal,
    surge_fee_units: String,
    /// The network surge, in parts per million of the curve's price.
    surge_ppm: u64,
    /// The spot price averaged over the index window.
    index: Decimal,
    index_units: String,
    index_window_blocks: u32,
    /// The index's running sum: the spot price at each block's start,
    /// summed, modulo 2^64.
    cumulative: String,
    /// Net bytes taken from the market in the block being built.
    taken_this_block: i64,
    /// The average of that over the last blocks, in bytes a block.
    avg_taken: u64,
    /// The target rate, in bytes a block.
    target_rate: u64,
    block: u32,
}

/// An account's disk.
#[derive(SimpleObject)]
pub struct DiskAccountView {
    /// Bytes paid for and not used.
    reserved: u64,
    /// The net bytes of stored rows the account itself paid for: a free
    /// is credited to the reservation up to this.
    paid: u64,
    /// Bytes of the pool of freed bytes accrued to the account and not
    /// yet redeemed.
    accrued: u64,
    /// Of those, what the start of the account's next transaction makes
    /// its reserved bytes (no more than `paid`).
    redeemable: u64,
    /// The billing tokens the reservation stands for.
    cost_basis: Decimal,
    cost_basis_units: String,
    /// What the account's disk in use cost: the billing tokens its bytes
    /// paid for stand for. A byte freed returns to the reservation with
    /// its share of this.
    cost_in_use: Decimal,
    cost_in_use_units: String,
    /// The cost basis per MB reserved.
    avg_cost: Decimal,
    avg_cost_units: String,
    /// The account's own average of bytes taken from the market, now.
    taken: u64,
    /// The level of it up to which the account pays no surge of its own.
    allowance: u64,
    /// The account's own surge on its next byte from the market, in
    /// parts per million of the curve's price.
    surge_ppm: u64,
    /// What giving the whole reservation back would pay now.
    give_back_value: Decimal,
    give_back_value_units: String,
}

/// The price of bytes from the market, in its parts.
#[derive(SimpleObject)]
pub struct DiskPrice {
    /// The bytes priced.
    bytes: u64,
    /// The curve's price: what becomes cost basis when reserving.
    curve: Decimal,
    curve_units: String,
    /// The network surge fee. Never returned.
    network_surge: Decimal,
    network_surge_units: String,
    /// The account's own surge fee. Never returned.
    account_surge: Decimal,
    account_surge_units: String,
    total: Decimal,
    total_units: String,
}

impl DiskPrice {
    fn of(bytes: u64, price: crate::tables::disk::Price) -> Self {
        DiskPrice {
            bytes,
            curve: amount(price.curve),
            curve_units: units(price.curve),
            network_surge: amount(price.network_surge),
            network_surge_units: units(price.network_surge),
            account_surge: amount(price.account_surge),
            account_surge_units: units(price.account_surge),
            total: amount(price.total()),
            total_units: units(price.total()),
        }
    }
}

/// A quote for `bytes` of disk, for an account or for nobody in particular.
#[derive(SimpleObject)]
pub struct DiskQuote {
    bytes: u64,
    /// Reserving `bytes` (`buy_disk`): all from the market.
    reserve: DiskPrice,
    /// Storing `bytes`: this many come from the account's reservation, at
    /// no cost...
    use_from_reservation: u64,
    /// ...and the rest from the market, at this price.
    r#use: DiskPrice,
    /// Giving back: how many of `bytes` the account has reserved,
    give_back_bytes: u64,
    /// what giving them back pays the account,
    give_back: Decimal,
    give_back_units: String,
    /// and what the curve releases beyond that, which the fee receiver gets.
    give_back_fee: Decimal,
    give_back_fee_units: String,
}

/// One UTC day of disk: prices per MB at the day's open, high, low and
/// close (from the summaries of every 10 blocks), and the allocation at
/// its close.
#[derive(SimpleObject)]
pub struct DiskDay {
    /// Days since 1970-01-01.
    day: u32,
    spot_open: Decimal,
    spot_high: Decimal,
    spot_low: Decimal,
    spot_close: Decimal,
    surge_open: Decimal,
    surge_high: Decimal,
    surge_low: Decimal,
    surge_close: Decimal,
    /// Bytes stored, the unpaid ones among them.
    used: u64,
    /// Bytes accounts hold reserved and unused.
    reserved: u64,
    /// Bytes in the pool of freed bytes.
    pool: u64,
    /// Bytes stored that nobody paid for.
    unpaid: u64,
    capacity: u64,
    index: Decimal,
}

/// One UTC day of CPU and network prices: the price of one billable unit
/// at the day's open, high, low and close.
#[derive(SimpleObject)]
pub struct ResourceDay {
    /// Days since 1970-01-01.
    day: u32,
    cpu_open: Decimal,
    cpu_high: Decimal,
    cpu_low: Decimal,
    cpu_close: Decimal,
    net_open: Decimal,
    net_high: Decimal,
    net_low: Decimal,
    net_close: Decimal,
}

/// CPU and network prices by day, with the units they are prices of.
#[derive(SimpleObject)]
pub struct ResourceDays {
    /// The billable unit of CPU time, in nanoseconds, now.
    cpu_unit_ns: u64,
    /// The billable unit of network, in bits, now.
    net_unit_bits: u64,
    days: Vec<ResourceDay>,
}

/// An account's disk at the close of one UTC day.
#[derive(SimpleObject)]
pub struct DiskAccountDay {
    /// Days since 1970-01-01.
    day: u32,
    reserved: u64,
    paid: u64,
    cost_basis: Decimal,
}

/// The summaries of one day, as SQL gives them.
#[derive(Deserialize)]
struct DayRow {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    day: u32,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    first: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    last: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    spot_low: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    spot_high: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    surge_low: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    surge_high: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_low: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_high: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_low: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_high: u64,
}

/// A summary at a day's edge.
#[derive(Deserialize)]
struct EdgeRow {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    id: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    spot_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    surge_fee: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    cpu_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    net_price: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_used: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_reserved: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_pool: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_unpaid: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_capacity: u64,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_index: u64,
}

const SUMMARIES: &str = "\"history.vserver.block_summary\"";
const MOVEMENTS: &str = "\"history.vserver.disk_moved\"";
const MOST_DAYS: u32 = 366;

fn sql<T: serde::de::DeserializeOwned>(query: String, params: Vec<String>) -> async_graphql::Result<Vec<T>> {
    use psibase::ServiceWrapper;
    let json = psibase::services::r_events::Wrapper::call().sqlQuery(query, params.into_iter().map(Into::into).collect());
    serde_json::from_slice(&json)
        .map_err(|e| async_graphql::Error::new(format!("the event query did not answer rows: {e}")))
}

/// The second from which the last `days` UTC days run, today among them.
fn since(days: Option<u32>) -> u32 {
    let days = days.unwrap_or(30).clamp(1, MOST_DAYS);
    let today = crate::db::current_time_sec() / 86_400;
    today.saturating_sub(days - 1) * 86_400
}

/// THE PER-DAY FIGURES COME FROM THE EVENTS, not from rows kept per day:
/// one grouped read of the 10-block summaries since `since` (by their
/// index on the time), then the summaries at each day's two edges.
fn day_rows(since: u32) -> async_graphql::Result<Vec<(DayRow, EdgeRow, EdgeRow)>> {
    let days: Vec<DayRow> = sql(
        format!(
            "SELECT time_sec / 86400 AS day, MIN(ROWID) AS first, MAX(ROWID) AS last, \
             MIN(spot_price) AS spot_low, MAX(spot_price) AS spot_high, \
             MIN(surge_fee) AS surge_low, MAX(surge_fee) AS surge_high, \
             MIN(cpu_price) AS cpu_low, MAX(cpu_price) AS cpu_high, \
             MIN(net_price) AS net_low, MAX(net_price) AS net_high \
             FROM {SUMMARIES} WHERE time_sec >= {since} GROUP BY day ORDER BY day"
        ),
        vec![],
    )?;
    if days.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<String> = days.iter().flat_map(|d| [d.first.to_string(), d.last.to_string()]).collect();
    let edges: Vec<EdgeRow> = sql(
        format!(
            "SELECT ROWID AS id, spot_price, surge_fee, cpu_price, net_price, disk_used, disk_reserved, \
             disk_pool, disk_unpaid, disk_capacity, disk_index FROM {SUMMARIES} WHERE ROWID IN ({})",
            ids.join(", ")
        ),
        vec![],
    )?;
    let mut by_id: std::collections::HashMap<u64, EdgeRow> = edges.into_iter().map(|e| (e.id, e)).collect();
    let mut rows = Vec::with_capacity(days.len());
    for day in days {
        let missing = || async_graphql::Error::new("a day's summary was not found");
        let open = by_id.get(&day.first).map(EdgeRow::copy).ok_or_else(missing)?;
        let close = by_id.remove(&day.last).ok_or_else(missing)?;
        rows.push((day, open, close));
    }
    Ok(rows)
}

impl EdgeRow {
    fn copy(&self) -> EdgeRow {
        EdgeRow {
            id: self.id,
            spot_price: self.spot_price,
            surge_fee: self.surge_fee,
            cpu_price: self.cpu_price,
            net_price: self.net_price,
            disk_used: self.disk_used,
            disk_reserved: self.disk_reserved,
            disk_pool: self.disk_pool,
            disk_unpaid: self.disk_unpaid,
            disk_capacity: self.disk_capacity,
            disk_index: self.disk_index,
        }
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

impl Query {
    fn quote(&self, bytes: u64, account: Option<AccountNumber>) -> async_graphql::Result<DiskQuote> {

        if let Some(account) = account {
            self.check_user_auth(account)?;
        }
        let who = account.unwrap_or(AccountNumber::new(0));
        let Some(pricing) = CapacityPricing::get(ResourceType::Disk) else {
            return Err(async_graphql::Error::new("disk pricing is not initialized"));
        };
        if bytes > pricing.remaining_capacity {
            return Err(async_graphql::Error::new("that many bytes are not left"));
        }
        let reserved = DiskAccountRow::get(who).map_or(0, |row| row.reserved);
        let mut disk = Disk::open(pricing, false);
        let reserve = disk.price(who, bytes);
        // (With what the start of its next transaction redeems.)
        let from_reservation = bytes.min(reserved.saturating_add(disk.redeemable(who)));
        let used = disk.price(who, bytes - from_reservation);
        let (give_back_bytes, give_back, give_back_fee) = disk.give_back_quote(who, bytes);
        Ok(DiskQuote {
            bytes,
            reserve: DiskPrice::of(bytes, reserve),
            use_from_reservation: from_reservation,
            r#use: DiskPrice::of(bytes - from_reservation, used),
            give_back_bytes,
            give_back: amount(give_back),
            give_back_units: units(give_back),
            give_back_fee: amount(give_back_fee),
            give_back_fee_units: units(give_back_fee),
        })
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

    /// What a stored row is billed as, in force now:
    /// `rowOverhead + max(key + value, minObject)`, the key with the prefix
    /// of the service's table. Each root action of a transaction is
    /// settled for the billed bytes its rows add and remove: `diskQuote`.
    async fn storage_cost(&self) -> StorageCost {
        StorageCost::of(&crate::db::chain_config())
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

    /// What taking `bytes` billed bytes of disk from the market costs now,
    /// in all: `diskQuote { reserve { total } }`. For `account` when one
    /// is named (it must have authorized the query): with its own surge.
    async fn disk_cost(&self, bytes: u64, account: Option<AccountNumber>) -> async_graphql::Result<Decimal> {
        Ok(self.quote(bytes, account)?.reserve.total)
    }

    /// A quote for `bytes` billed bytes of disk now: what reserving them
    /// costs, in its three parts; what storing them costs (the account's
    /// reservation first, the rest from the market); and what giving them
    /// back pays. For `account` when one is named (it must have
    /// authorized the query); without one, no reservation and no surge
    /// of an account's own.
    async fn disk_quote(&self, bytes: u64, account: Option<AccountNumber>) -> async_graphql::Result<DiskQuote> {
        self.quote(bytes, account)
    }

    /// The state of disk now: how it is allocated, the spot price, the
    /// network surge fee, the index.
    async fn disk_state(&self) -> Option<DiskState> {
        let pricing = CapacityPricing::get(ResourceType::Disk)?;
        let surge = DiskSurge::get()?;
        let pool = DiskPool::get();
        let spot = pricing.spot();
        let index = surge.index(spot);
        let fee = disk::network_surge(spot, surge.multiplier);
        Some(DiskState {
            capacity: pricing.max_capacity,
            used: pricing.used(),
            reserved: pricing.reserved.saturating_sub(pool.bytes),
            pool_bytes: pool.bytes,
            pool_undivided: pool.undivided,
            paid: pool.sum_paid,
            unpaid: pricing.unpaid.min(pricing.used()),
            left: pricing.remaining_capacity,
            collateral: amount(pricing.collateral),
            collateral_units: units(pricing.collateral),
            spot_price: amount(spot),
            spot_price_units: units(spot),
            surge_fee: amount(fee),
            surge_fee_units: units(fee),
            surge_ppm: disk::network_surge_ppm(surge.multiplier),
            index: amount(index.index),
            index_units: units(index.index),
            index_window_blocks: index.window_blocks,
            cumulative: index.cumulative.to_string(),
            taken_this_block: surge.taken,
            avg_taken: surge.avg_taken,
            target_rate: surge.target_rate,
            block: surge.block,
        })
    }

    /// The parameters of disk reservations, the surge fee and the index.
    async fn disk_params(&self) -> Option<DiskParams> {
        CapacityPricing::get(ResourceType::Disk)?;
        DiskSurge::get()?;
        Some(disk::params())
    }

    /// The account's disk: its reservation, its bytes paid for, its cost
    /// basis, its own surge. The specified account must have authorized
    /// the query.
    async fn disk_account(&self, account: AccountNumber) -> async_graphql::Result<DiskAccountView> {
        self.check_user_auth(account)?;
        let Some(pricing) = CapacityPricing::get(ResourceType::Disk) else {
            return Err(async_graphql::Error::new("disk pricing is not initialized"));
        };
        let surge = DiskSurge::get_assert();
        let row = DiskAccountRow::get(account).unwrap_or_default();
        let accrued = row.accrued_at(&DiskPool::get());
        let taken = row.taken_at(surge.block, surge.acct_window_blocks);
        let avg_cost = if row.reserved == 0 {
            0
        } else {
            (row.cost_basis as u128 * psibase::services::virtual_server::DISK_PRICE_BYTES as u128
                / row.reserved as u128)
                .min(u64::MAX as u128) as u64
        };
        let (_, give_back, _) = Disk::open(pricing, false).give_back_quote(account, row.reserved);
        Ok(DiskAccountView {
            reserved: row.reserved,
            paid: row.paid,
            accrued,
            redeemable: accrued.min(row.paid),
            cost_basis: amount(row.cost_basis),
            cost_basis_units: units(row.cost_basis),
            cost_in_use: amount(row.cost_in_use),
            cost_in_use_units: units(row.cost_in_use),
            avg_cost: amount(avg_cost),
            avg_cost_units: units(avg_cost),
            taken,
            allowance: surge.acct_allowance,
            surge_ppm: disk::account_surge_ppm(taken, surge.acct_allowance, surge.acct_factor_ppm),
            give_back_value: amount(give_back),
            give_back_value_units: units(give_back),
        })
    }

    /// Disk by UTC day, oldest first, for the last `days` days (30 unless
    /// said; at most 366): the spot price and the network surge fee per
    /// MB at the day's open, high, low and close, and how disk was
    /// allocated at its close. Taken from the summaries of every 10
    /// blocks that this node still has.
    async fn disk_days(&self, days: Option<u32>) -> async_graphql::Result<Vec<DiskDay>> {
        Ok(day_rows(since(days))?
            .into_iter()
            .map(|(day, open, close)| DiskDay {
                day: day.day,
                spot_open: amount(open.spot_price),
                spot_high: amount(day.spot_high),
                spot_low: amount(day.spot_low),
                spot_close: amount(close.spot_price),
                surge_open: amount(open.surge_fee),
                surge_high: amount(day.surge_high),
                surge_low: amount(day.surge_low),
                surge_close: amount(close.surge_fee),
                used: close.disk_used,
                reserved: close.disk_reserved,
                pool: close.disk_pool,
                unpaid: close.disk_unpaid,
                capacity: close.disk_capacity,
                index: amount(close.disk_index),
            })
            .collect())
    }

    /// The prices of CPU time and of network by UTC day, oldest first,
    /// for the last `days` days (30 unless said; at most 366): the price
    /// of one billable unit at the day's open, high, low and close.
    async fn resource_days(&self, days: Option<u32>) -> async_graphql::Result<ResourceDays> {
        let unit = |resource| RateLimitPricing::get(resource).map_or(0, |p| p.billable_unit);
        Ok(ResourceDays {
            cpu_unit_ns: unit(ResourceType::Cpu),
            net_unit_bits: unit(ResourceType::Net),
            days: day_rows(since(days))?
                .into_iter()
                .map(|(day, open, close)| ResourceDay {
                    day: day.day,
                    cpu_open: amount(open.cpu_price),
                    cpu_high: amount(day.cpu_high),
                    cpu_low: amount(day.cpu_low),
                    cpu_close: amount(close.cpu_price),
                    net_open: amount(open.net_price),
                    net_high: amount(day.net_high),
                    net_low: amount(day.net_low),
                    net_close: amount(close.net_price),
                })
                .collect(),
        })
    }

    /// The account's disk at the close of each UTC day, oldest first,
    /// for the last `days` days (30 unless said; at most 366): its
    /// reserved bytes, its bytes paid for and its cost basis, as its last
    /// movement up to that close left them. The specified account must
    /// have authorized the query.
    async fn disk_account_days(
        &self,
        account: AccountNumber,
        days: Option<u32>,
    ) -> async_graphql::Result<Vec<DiskAccountDay>> {
        self.check_user_auth(account)?;

        #[derive(Deserialize)]
        struct Close {
            #[serde(deserialize_with = "deserialize_number_from_string")]
            day: u32,
            /// The account's last movement up to the day's close, if any.
            movement: Option<serde_json::Value>,
        }
        #[derive(Deserialize)]
        struct After {
            #[serde(deserialize_with = "deserialize_number_from_string")]
            id: u64,
            #[serde(deserialize_with = "deserialize_number_from_string")]
            reserved: u64,
            #[serde(deserialize_with = "deserialize_number_from_string")]
            paid: u64,
            #[serde(deserialize_with = "deserialize_number_from_string")]
            cost_basis: u64,
        }
        let closes: Vec<Close> = sql(
            format!(
                "SELECT d.day AS day, (SELECT MAX(m.ROWID) FROM {MOVEMENTS} m \
                 WHERE m.account = ? AND m.ROWID <= d.last) AS movement \
                 FROM (SELECT time_sec / 86400 AS day, MAX(ROWID) AS last FROM {SUMMARIES} \
                 WHERE time_sec >= {} GROUP BY day) d ORDER BY d.day",
                since(days)
            ),
            vec![account.to_string()],
        )?;
        let id_of = |close: &Close| match &close.movement {
            Some(serde_json::Value::Number(n)) => n.as_u64(),
            Some(serde_json::Value::String(s)) => s.parse::<u64>().ok(),
            _ => None,
        };
        let ids: Vec<String> = closes.iter().filter_map(id_of).map(|id| id.to_string()).collect();
        let mut after: std::collections::HashMap<u64, After> = if ids.is_empty() {
            Default::default()
        } else {
            sql::<After>(
                format!(
                    "SELECT ROWID AS id, reserved, paid, cost_basis FROM {MOVEMENTS} WHERE ROWID IN ({})",
                    ids.join(", ")
                ),
                vec![],
            )?
            .into_iter()
            .map(|row| (row.id, row))
            .collect()
        };
        Ok(closes
            .iter()
            .map(|close| {
                let at = id_of(close).and_then(|id| after.get_mut(&id));
                DiskAccountDay {
                    day: close.day,
                    reserved: at.as_ref().map_or(0, |a| a.reserved),
                    paid: at.as_ref().map_or(0, |a| a.paid),
                    cost_basis: amount(at.as_ref().map_or(0, |a| a.cost_basis)),
                }
            })
            .collect())
    }

    /// The account's disk movements, newest last: every reserve, use,
    /// free and give-back, with its reservation and cost basis after
    /// each. The specified account must have authorized the query.
    async fn disk_history(
        &self,
        account: AccountNumber,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<u64, DiskMovedEvent>> {
        self.check_user_auth(account)?;

        // (Each node says its own block and time, so this is read as
        // rows and not through `EventQuery`, whose nodes have a `block`
        // object of their own.)
        let cursor = |text: Option<String>, name: &str| -> async_graphql::Result<Option<u64>> {
            text.map(|t| t.parse::<u64>().map_err(|_| async_graphql::Error::new(format!("'{name}' is not a cursor"))))
                .transpose()
        };
        let (before, after) = (cursor(before, "before")?, cursor(after, "after")?);
        if first.is_some() && last.is_some() {
            return Err(async_graphql::Error::new("Cannot specify both 'first' and 'last'"));
        }
        const MOST: i32 = 1000;
        let backwards = last.is_some();
        let count = last.or(first).unwrap_or(MOST).clamp(0, MOST) as usize;
        let mut condition = "account = ?".to_string();
        if let Some(before) = before {
            condition += &format!(" AND ROWID < {before}");
        }
        if let Some(after) = after {
            condition += &format!(" AND ROWID > {after}");
        }
        let mut rows: Vec<DiskMovedEvent> = sql(
            format!(
                "SELECT ROWID AS id, * FROM {MOVEMENTS} WHERE {condition} ORDER BY ROWID {} LIMIT {}",
                if backwards { "DESC" } else { "ASC" },
                count + 1
            ),
            vec![account.to_string()],
        )?;
        let more = rows.len() > count;
        rows.truncate(count);
        if backwards {
            rows.reverse();
        }
        let mut connection = Connection::new(
            if backwards { more } else { after.is_some() },
            if backwards { before.is_some() } else { more },
        );
        connection.edges.extend(rows.into_iter().map(|row| Edge::new(row.id, row)));
        Ok(connection)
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
