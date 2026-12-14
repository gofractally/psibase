use crate::{
    math_utils::ppm_to_pct,
    resource_type::ResourceType,
    tables::disk::{self, Disk},
    tables::tables::{
        BillingConfig, BillingConfigTable, CapacityPricing, DiskAccountRow, DiskPool, DiskSurge,
        InitRow, Invited, InvitedTable, NetworkSpecs, NetworkSpecsTable, NetworkVariables,
        RateLimitPricing, ResourceProvider, ResourceProviderTable,
        ServerSpecs as InternalServerSpecs, UserSettings,
    },
};

use async_graphql::{
    connection::{Connection, Edge},
    *,
};
use psibase::{
    is_auth,
    services::{
        token_types::{Decimal, Quantity},
        transact::ServiceMethod,
        virtual_server::{DiskParams, StorageCost},
    },
    AccountNumber, EventConnection, EventQuery, MethodNumber, RawKey, Table, TableQuery,
};
use serde::Deserialize;
use serde_aux::field_attributes::deserialize_number_from_string;

/// What one transaction cost an account that has its billing kept in the
/// history (`set_billing_events`), and what it did to the account's disk.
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
    /// 1: the transaction did something to the account's disk.
    #[serde(deserialize_with = "deserialize_number_from_string")]
    disk_moved: u8,
    /// What it did, the account's disk after it, the block and its time
    /// (`DiskRecord`): as the history gives a record, an object or its
    /// JSON text.
    disk: serde_json::Value,
    /// The record's number in the history: the cursor of `diskHistory`.
    #[serde(default, deserialize_with = "deserialize_number_from_string")]
    id: u64,
}

fn signed_decimal(units: i64) -> String {
    let abs = Decimal::new(
        Quantity::new(units.unsigned_abs()),
        BillingConfig::precision(),
    );
    if units < 0 {
        format!("-{abs}")
    } else {
        abs.to_string()
    }
}

impl BilledEvent {
    /// A figure of the record's `disk`.
    fn disk(&self, name: &str) -> u64 {
        let parsed;
        let disk = match self.disk.as_str() {
            Some(text) => {
                parsed = serde_json::from_str::<serde_json::Value>(text).unwrap_or_default();
                &parsed
            }
            None => &self.disk,
        };
        let figure = &disk[name];
        figure
            .as_u64()
            .or_else(|| figure.as_str()?.parse().ok())
            .unwrap_or(0)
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

    /// `diskCost` as a whole number of the billing token's smallest unit.
    pub async fn disk_cost_units(&self) -> String {
        self.disk_cost.to_string()
    }

    /// Whether it wrote or removed any billed byte (also when it removed
    /// as many as it wrote), or reserved, gave back or redeemed.
    pub async fn disk_moved(&self) -> bool {
        self.disk_moved != 0
    }

    /// The block it was in.
    pub async fn block(&self) -> u32 {
        self.disk("block_num") as u32
    }

    /// That block's time, in seconds since 1970.
    pub async fn time(&self) -> u32 {
        self.disk("time_sec") as u32
    }

    /// WHAT IT DID TO THE ACCOUNT'S DISK, in billed bytes. Used from its
    /// reserved disk, at no cost.
    pub async fn disk_from_reserve(&self) -> u64 {
        self.disk("from_reserve")
    }

    /// Used beyond its reserved disk: bought from the market.
    pub async fn disk_from_market(&self) -> u64 {
        self.disk("from_market")
    }

    /// Reserved (`buy_disk`): bought from the market.
    pub async fn disk_bought(&self) -> u64 {
        self.disk("bought")
    }

    /// Given back to the market (`sell_disk`).
    pub async fn disk_sold(&self) -> u64 {
        self.disk("sold")
    }

    /// Freed into its reserved disk.
    pub async fn disk_freed(&self) -> u64 {
        self.disk("freed")
    }

    /// Removed beyond what the account had paid for: gone to the pool of
    /// freed bytes.
    pub async fn disk_pooled(&self) -> u64 {
        self.disk("pooled")
    }

    /// Made its reserved disk from the pool, at the transaction's start.
    pub async fn disk_redeemed(&self) -> u64 {
        self.disk("redeemed")
    }

    /// What the bytes from the market cost on the curve.
    pub async fn disk_curve(&self) -> String {
        signed_decimal(self.disk("curve") as i64)
    }

    pub async fn disk_curve_units(&self) -> String {
        self.disk("curve").to_string()
    }

    /// The surge fee on them.
    pub async fn disk_surge(&self) -> String {
        signed_decimal(self.disk("surge") as i64)
    }

    pub async fn disk_surge_units(&self) -> String {
        self.disk("surge").to_string()
    }

    /// THE ACCOUNT'S DISK AFTER IT: bytes reserved.
    pub async fn reserved(&self) -> u64 {
        self.disk("reserved")
    }

    /// Bytes paid for.
    pub async fn paid(&self) -> u64 {
        self.disk("paid")
    }

    /// The cost basis of the reservation.
    pub async fn cost_basis(&self) -> String {
        signed_decimal(self.disk("cost_basis") as i64)
    }

    pub async fn cost_basis_units(&self) -> String {
        self.disk("cost_basis").to_string()
    }

    /// The cost in use.
    pub async fn cost_in_use(&self) -> String {
        signed_decimal(self.disk("cost_in_use") as i64)
    }

    pub async fn cost_in_use_units(&self) -> String {
        self.disk("cost_in_use").to_string()
    }
}

fn units(value: u64) -> String {
    value.to_string()
}

fn amount(value: u64) -> Decimal {
    crate::tables::capacity_limit_pricing::sys_decimal(value)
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

/// An account that was created through an invite, as its inviter or the
/// account itself is told of it.
#[derive(SimpleObject)]
pub struct InvitedView {
    /// The account that was invited.
    account: AccountNumber,
    /// The account that made the invite.
    inviter: AccountNumber,
    /// The invite the account was created through.
    invite: u32,
    /// All the commission ever paid to the inviter on this account's
    /// fees, in the billing token.
    commission: Decimal,
    /// The same, in the billing token's smallest unit.
    commission_units: String,
}

impl InvitedView {
    fn of(row: &DiskAccountRow) -> Self {
        Self {
            account: row.account,
            inviter: row.inviter,
            invite: row.invite,
            commission: amount(row.commission_paid),
            commission_units: units(row.commission_paid),
        }
    }
}

/// The most rows a page of an inviter's accounts holds.
const INVITED_MOST: i32 = 100;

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

/// One bar of the network's resources: prices at the bucket's open, high,
/// low and close, taken once a block, and how disk was allocated at its
/// close (for the open bar: now). Prices of disk are per MB (1,000,000
/// bytes); `cpu*` and `net*` are the price of one billable unit
/// (`cpuPricing { billableUnit }`, `networkPricing { billableUnit }`).
#[derive(SimpleObject)]
pub struct CandleView {
    /// The second the bucket starts at, since 1970: a multiple of `interval`.
    time: u32,
    /// The bucket's length, in seconds.
    interval: u32,
    /// Whether the bucket has closed. The first bar of the newest page
    /// is the one still open.
    complete: bool,
    spot_open: Decimal,
    spot_high: Decimal,
    spot_low: Decimal,
    spot_close: Decimal,
    surge_open: Decimal,
    surge_high: Decimal,
    surge_low: Decimal,
    surge_close: Decimal,
    cpu_open: Decimal,
    cpu_high: Decimal,
    cpu_low: Decimal,
    cpu_close: Decimal,
    net_open: Decimal,
    net_high: Decimal,
    net_low: Decimal,
    net_close: Decimal,
    /// Bytes stored, the unpaid ones among them.
    used: u64,
    /// Bytes accounts hold reserved and unused.
    reserved: u64,
    /// Bytes in the pool of freed bytes.
    pool: u64,
    /// Bytes stored that nobody paid for.
    unpaid: u64,
    capacity: u64,
    /// The disk price index.
    index: Decimal,
}

impl CandleView {
    fn of(c: &psibase::services::virtual_server::Candle, complete: bool) -> Self {
        CandleView {
            time: c.bucket,
            interval: c.interval,
            complete,
            spot_open: amount(c.spot_open),
            spot_high: amount(c.spot_high),
            spot_low: amount(c.spot_low),
            spot_close: amount(c.spot_close),
            surge_open: amount(c.surge_open),
            surge_high: amount(c.surge_high),
            surge_low: amount(c.surge_low),
            surge_close: amount(c.surge_close),
            cpu_open: amount(c.cpu_open),
            cpu_high: amount(c.cpu_high),
            cpu_low: amount(c.cpu_low),
            cpu_close: amount(c.cpu_close),
            net_open: amount(c.net_open),
            net_high: amount(c.net_high),
            net_low: amount(c.net_low),
            net_close: amount(c.net_close),
            used: c.disk_used,
            reserved: c.disk_reserved,
            pool: c.disk_pool,
            unpaid: c.disk_unpaid,
            capacity: c.disk_capacity,
            index: amount(c.disk_index),
        }
    }
}

const RECORDS: &str = "\"history.vserver.billed\"";

fn sql<T: serde::de::DeserializeOwned>(
    query: String,
    params: Vec<String>,
) -> async_graphql::Result<Vec<T>> {
    use psibase::ServiceWrapper;
    let json = psibase::services::r_events::Wrapper::call()
        .sqlQuery(query, params.into_iter().map(Into::into).collect());
    serde_json::from_slice(&json)
        .map_err(|e| async_graphql::Error::new(format!("the event query did not answer rows: {e}")))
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

    /// The account's fuel: the number its transactions are charged to. No
    /// token moves when it is spent.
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
        method: MethodNumber::from(
            <crate::action_structs::serveSys as psio::interface::Method>::NAME,
        ),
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
    fn quote(
        &self,
        bytes: u64,
        account: Option<AccountNumber>,
    ) -> async_graphql::Result<DiskQuote> {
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
        crate::db::read::<BillingConfigTable, _>()
            .get_index_pk()
            .get(&())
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
        crate::db::read::<NetworkSpecsTable, _>()
            .get_index_pk()
            .get(&())
            .unwrap()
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

    /// The three numbers of the curve a stored row is counted by, to
    /// show: a row of `n = key + value` bytes is about
    /// `n + min(cap, base + n*n/divisor)`. They are informative and do not
    /// define the figure: ask `rowCost` for what a row costs. Each root
    /// action of a transaction is settled for the billed bytes its rows
    /// add and remove: `diskQuote`.
    async fn storage_cost(&self) -> StorageCost {
        StorageCost::default()
    }

    /// What one row with a stored key of `keyLen` bytes and a value of
    /// `valueLen` bytes is billed as, in bytes (`psibase::storage_cost`).
    async fn row_cost(&self, key_len: u64, value_len: u64) -> u64 {
        psibase::storage_cost(key_len, value_len)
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
    async fn disk_cost(
        &self,
        bytes: u64,
        account: Option<AccountNumber>,
    ) -> async_graphql::Result<Decimal> {
        Ok(self.quote(bytes, account)?.reserve.total)
    }

    /// A quote for `bytes` billed bytes of disk now: what reserving them
    /// costs, in its three parts; what storing them costs (the account's
    /// reservation first, the rest from the market); and what giving them
    /// back pays. For `account` when one is named (it must have
    /// authorized the query); without one, no reservation and no surge
    /// of an account's own.
    async fn disk_quote(
        &self,
        bytes: u64,
        account: Option<AccountNumber>,
    ) -> async_graphql::Result<DiskQuote> {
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

    /// THE ACCOUNTS `inviter` INVITED, a page at a time: each with the
    /// invite it was created through and all the commission its fees have
    /// ever paid the inviter. In the order of invite, then account, so
    /// the accounts of one invite come together. `first` rows, at most
    /// 100 (100 unless said); `after` the cursor of the last row of an
    /// earlier page. FOR THE INVITER ALONE: the specified inviter must
    /// have authorized the query.
    ///
    /// A page reads its own rows and no others: `first` rows of the
    /// inviter's list from the cursor on, and the account row of each.
    /// It does not look past its last row, so `hasNextPage` says only
    /// that the page is full; the page after a last full page is empty.
    async fn invited(
        &self,
        inviter: AccountNumber,
        first: Option<i32>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, InvitedView>> {
        use std::ops::Bound::{Excluded, Included};
        self.check_user_auth(inviter)?;
        let limit = first.unwrap_or(INVITED_MOST).clamp(0, INVITED_MOST) as usize;
        // (Before every invite of the inviter: no account is numbered 0.)
        let mut from = (inviter, 0u32, AccountNumber::new(0));
        if let Some(cursor) = &after {
            let parsed = cursor.split_once('/').and_then(|(invite, account)| {
                Some((invite.parse::<u32>().ok()?, account.parse::<u64>().ok()?))
            });
            let Some((invite, account)) = parsed else {
                return Err("'after' is not a cursor".into());
            };
            from = (inviter, invite, AccountNumber::new(account));
        }
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        // The inviter's rows only: the key's range ends with the inviter.
        let last = (inviter, u32::MAX, AccountNumber::new(u64::MAX));
        let list = crate::db::read::<InvitedTable, Invited>();
        for listed in list
            .get_index_pk()
            .range((Excluded(from), Included(last)))
            .take(limit)
        {
            let row = DiskAccountRow::get(listed.account).unwrap_or_default();
            connection.edges.push(Edge::new(
                format!("{}/{}", listed.invite, listed.account.value),
                InvitedView {
                    account: listed.account,
                    inviter: listed.inviter,
                    invite: listed.invite,
                    commission: amount(row.commission_paid),
                    commission_units: units(row.commission_paid),
                },
            ));
        }
        connection.has_next_page = connection.edges.len() == limit;
        Ok(connection)
    }

    /// WHO INVITED `account`, through which invite, and all the
    /// commission its fees have ever paid that inviter: the account's own
    /// row. Nothing: it was not created through an invite. FOR THE
    /// ACCOUNT ITSELF ALONE: the specified account must have authorized
    /// the query.
    async fn invited_by(
        &self,
        account: AccountNumber,
    ) -> async_graphql::Result<Option<InvitedView>> {
        self.check_user_auth(account)?;
        Ok(DiskAccountRow::get(account)
            .filter(|row| row.inviter.value != 0)
            .map(|row| InvitedView::of(&row)))
    }

    /// The bars of the network's resources at one resolution, the newest
    /// first: the bar that is still open (cursor `open`), then closed ones
    /// from the node's history. `interval` is 7200, 28800, 86400 or
    /// 345600 seconds (2 hours, 8 hours, a day, 4 days: a week, a month,
    /// a quarter and a year are each under 100 bars). `first` bars, at
    /// most 100 (100 unless said); `after` a cursor of an earlier page,
    /// for older ones. No bar is made up for a time without blocks.
    async fn candles(
        &self,
        interval: u32,
        first: Option<i32>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, CandleView>> {
        use crate::tables::candles;
        use psibase::services::virtual_server::CANDLE_MOST;
        if candles::event(interval).is_none() {
            return Err("a bar is 7200, 28800, 86400 or 345600 seconds".into());
        }
        let limit = first
            .unwrap_or(CANDLE_MOST as i32)
            .clamp(0, CANDLE_MOST as i32) as usize;
        let after_open = after.as_deref() == Some("open");
        let older_than = match &after {
            Some(cursor) if !after_open => Some(
                cursor
                    .parse::<u64>()
                    .map_err(|_| async_graphql::Error::new("'after' is not a cursor"))?,
            ),
            _ => None,
        };
        let mut connection = Connection::new(after.is_some(), false);
        if limit == 0 {
            return Ok(connection);
        }
        if after.is_none() {
            if let Some(open) = candles::current(interval) {
                connection
                    .edges
                    .push(Edge::new("open".to_string(), CandleView::of(&open, false)));
            }
        }
        let wanted = (limit - connection.edges.len()) as u32;
        let (closed, more) = candles::closed(interval, wanted.max(1), older_than)
            .map_err(async_graphql::Error::new)?;
        connection.has_next_page = more || closed.len() > wanted as usize;
        for (id, candle) in closed.iter().take(wanted as usize) {
            connection
                .edges
                .push(Edge::new(id.to_string(), CandleView::of(candle, true)));
        }
        Ok(connection)
    }

    /// What each transaction did to the account's disk, oldest first, as a
    /// connection (at most 1000 a page): the records kept for an account
    /// that has its billing kept in the history (`set_billing_events`),
    /// those of transactions that stored, removed, reserved, gave back or
    /// redeemed anything. Each says what moved and the account's disk
    /// after it. EMPTY FOR AN ACCOUNT THAT HAS NOT TURNED THAT ON: nothing
    /// is kept for it; what its disk is now is `diskAccount`. The
    /// specified account must have authorized the query.
    async fn disk_history(
        &self,
        account: AccountNumber,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<u64, BilledEvent>> {
        self.check_user_auth(account)?;

        let cursor = |text: Option<String>, name: &str| -> async_graphql::Result<Option<u64>> {
            text.map(|t| {
                t.parse::<u64>()
                    .map_err(|_| async_graphql::Error::new(format!("'{name}' is not a cursor")))
            })
            .transpose()
        };
        let (before, after) = (cursor(before, "before")?, cursor(after, "after")?);
        if first.is_some() && last.is_some() {
            return Err(async_graphql::Error::new(
                "Cannot specify both 'first' and 'last'",
            ));
        }
        const MOST: i32 = 1000;
        let backwards = last.is_some();
        let count = last.or(first).unwrap_or(MOST).clamp(0, MOST) as usize;
        let mut condition = "account = ? AND disk_moved > 0".to_string();
        if let Some(before) = before {
            condition += &format!(" AND ROWID < {before}");
        }
        if let Some(after) = after {
            condition += &format!(" AND ROWID > {after}");
        }
        let mut rows: Vec<BilledEvent> = sql(
            format!(
                "SELECT ROWID AS id, * FROM {RECORDS} WHERE {condition} ORDER BY ROWID {} LIMIT {}",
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
        connection
            .edges
            .extend(rows.into_iter().map(|row| Edge::new(row.id, row)));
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

        let row = DiskAccountRow::get(account);
        let credit = row.as_ref().map_or(0, |r| r.fuel);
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
