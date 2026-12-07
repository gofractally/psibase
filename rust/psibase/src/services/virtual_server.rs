
use async_graphql::SimpleObject;

/// The specs of the virtual server and the specs required by each node
/// and are used to configure the network specs.
#[derive(
    Debug,
    Clone,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ServerSpecs {
    /// Amount of bandwidth capacity per second per server
    pub net_bps: u64,
    /// Amount of storage space in bytes per server
    pub storage_bytes: u64,
}

/// Variables that are used to derive the specs of the network from the server specs.
#[derive(
    Debug,
    Clone,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NetworkVariables {
    /// How much faster a node replays blocks compared to the live network
    pub block_replay_factor: u8,
    /// Amount of compute nanoseconds per second consumed by system functionality
    /// that is executed on each block (`on_block` callbacks, native consensus, etc.)
    pub per_block_sys_cpu_ns: u64,
    /// Amount of storage space in bytes allocated to objective state
    pub obj_storage_bytes: u64,
    /// Amount of storage space in bytes allocated to subjective (node-local) state
    pub subj_storage_bytes: u64,
}

/// Parameters related to the automatic management of an account resource buffer.
#[derive(
    Debug,
    Clone,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct BufferConfig {
    /// A threshold (specified in integer percentage values) at or below which the client should
    /// attempt to automatically refill the account's resource buffer. A threshold of 0 means
    /// that the client should not attempt to automatically manage the account's buffer.
    pub threshold_percent: u8,
    /// The total capacity of the account's buffer used to reserve billing tokens.
    pub capacity: u64,
}

/// # Virtual Server Service
///
/// This service defines a "virtual server" that represents the subset of a real server that
/// a node operator dedicates to running their network node. A user then interacts with one
/// or more virtual servers that are peered together to form a network. The network has
/// effective specifications that are derived from (and necessarily lower than) the virtual
/// server specs. The difference in specs comes from various overhead costs incurred by the
/// management of the network.
///
/// Example diagram:
///
/// .------------------------.  .------------------------.  .------------------------.
/// |     Actual Server 1    |  |     Actual Server 2    |  |     Actual Server 3    |
/// |                        |  |                        |  |                        |
/// |    100 Gbps network    |  |    50 Gbps network     |  |    100 Gbps network    |
/// |       2 TB disk        |  |       1 TB disk        |  |      300 GB disk       |
/// |                        |  |                        |  |                        |
/// | .--------------------. |  | .--------------------. |  | .--------------------. |
/// | |  Virtual Server 1  | |  | |  Virtual Server 2  | |  | |  Virtual Server 3  | |
/// | |  10 Gbps network   | |  | |  10 Gbps network   | |  | |  10 Gbps network   | |
/// | |    100 GB disk     | |  | |    100 GB disk     | |  | |    100 GB disk     | |
/// | '---------+----------' |  | '---------+----------' |  | '---------+----------' |
/// '-----------|------------'  '-----------|------------'  '-----------|------------'
///             |                           |                           |
///             |                           V                           |
///             |        .--------------------------------------.       |
///             |        |               Network                |       |
///             +------->|  .--------------------------------.  |<------+
///                      |  |            1 Gbps              |  |
///                      |  |    50 GB replicated storage    |  |
///                      |  |    50 GB node-local storage    |  |
///                      |  '-------------------------------'   |
///                      '-------------------^------------------'
///                                          |
///                                          v
///                                    .-----------.
///                                    |   User    |
///                                    '-----------'
///
/// This service also manages monitoring all of the network's resource consumption, and exposes
/// an interface that can be used to tune a billing system for rate-limiting per-account resource
/// consumption. Users can send billing tokens into a "reserve" that can be subsequently redeemed for
/// resource consumption.
///
/// As physical resources (CPU, disk space, network bandwidth, etc.) are consumed, the
/// real-time price of the resource is billed to the user's reserved balance. Reserved system
/// tokens do not equate to any specific resource amounts, since it's dependent upon the spot
/// price of the consumed resource at the time of consumption.
///
/// Note that this service is unopinionated about how the user gets the billing tokens with
/// which to pay for the resources. This allows for networks wherein users' billing token
/// balances are distributed manually by a custodian, as well as networks wherein the
/// token is distributed by other means (e.g. proof of work, proof of stake, etc.).
///
/// To use:
/// 1 - Call `init`: Initialize the service. This will derive the network specs using the
///     default server specs.
/// 2 - Call `init_billing`: Initializes the billing system, naming the token (of the
///     `tokens` service) that resources are billed in. The specified `fee_receiver`
///     will receive all of the fees paid in it for resources by users.
/// 3 - Call `enable_billing`: When ready, calling this action enables the
///     billing system. The caller must have already filled their resource buffer because
///     this action is itself billed.
///
/// > Note: typically, step 1 should be called at system boot, and therefore the network should
/// >       always at least have some server specs and derived network specs.
///
/// After each of the above steps, the billing service will be enabled, and users will be
/// required to buy resources to transact with the network. Use the other actions in this
/// service to manage server specs, network variables, and billing parameters, as needed.
///
/// ## Curve under-collateralization
///
/// Capacity limited resources are managed via a constant-product curve that reports the quantity
/// of reserve tokens required to be held as collateral for the current utilization levels of the
/// resource.
///
/// This service attempts to balance the required collateral as reported by the state of the curve
/// with the actual collateral as measured by the token balance of the relay's escrow. The curve for a
/// capacity-limited resource can be undercollateralized in certain well-defined scenarios (e.g.
/// consumption before billing is enabled).
///
/// An undercollateralized curve recollateralizes as users free bytes: a free sells bytes
/// back to the relay, reducing the required reserve. The user's refund is still paid (if
/// collateral allows), but the fee portion is retained in the curve rather than paid out.
/// The fee receiver is paid only once the curve is fully collateralized.
///
/// Example disk recollateralization flow diagram (simplified for clarity) for a transaction that
/// frees bytes:
///
/// ```text
///                                                                 Example values:
///                                                                 Total collateral: $15
///                                                                 Required reserve: $100
///
///            .---------------.
///           (   free bytes    )                                   Total free: $20
///            '-------+-------'                                    Required reserve: $80
///                    |
///                    v
///      +--------------------------+
///      |  Split gross-refund into |                               Refund: $10
///      |  refund + fee            |                               Fee: $10
///      +----+----------------+----+
///           |                |
///           |                v
///           |     +-------------------------------+
///           |     | Calculate final refund:       |               Final refund:
///           |     | min(refund, collateral)       |               min(10, 15) = $10
///           |     +-----+-------------+-----------+
///           |           |             |
///           |           |             v
///           |           |      +---------------------------+
///           |           |      | Send final refund to user |
///           |           |      +---------------------------+
///           v           v
///      +----------------------------------------------------+
///      | Calculate final fee:                               |     Final fee:
///      | Final fee can only come from collateral left over  |     min(fee, max(collateral - final refund - required reserve, 0))
///      | after the refund and the curve's required reserve. |     min(10, max(15 - 10 - 80, 0)) = $0
///      +-----------------+----------------------------------+
///                        |
///                        v
///        +--------------------------------+
///        | Send final fee to fee receiver |
///        +--------------------------------+
/// ```
#[crate::service(name = "vserver", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::{BufferConfig, NetworkVariables, ServerSpecs, StorageCost};
    use crate::services::token_types::Quantity;
    use crate::*;

    #[action]
    fn init() {
        unimplemented!()
    }

    #[pre_action(exclude(init))]
    fn check_init() {
        unimplemented!()
    }

    /// Initializes the billing system
    ///
    /// Resources are billed in `token`, a token of the `tokens` service:
    /// there is no token of the network's, so the one this service takes is
    /// named here. The fees are collected for `fee_receiver` in an escrow
    /// this service holds for it ([`super::fees_address`]), from which it
    /// withdraws to its own balance when it likes; nothing is asked of it.
    ///
    /// After calling this action, the billing system is NOT yet enabled. The
    /// `enable_billing` action must be called explicitly to enable user billing.
    #[action]
    fn init_billing(fee_receiver: AccountNumber, token: u32) {
        unimplemented!()
    }

    /// Get the account that receives all resource billing fees
    #[action]
    fn get_fee_receiver() -> Option<AccountNumber> {
        unimplemented!()
    }

    /// The `tokens` token resources are billed in; nothing before
    /// `init_billing`.
    #[action]
    fn get_billing_token() -> Option<u32> {
        unimplemented!()
    }

    /// Pays the fees collected since the last payment into the escrow held for
    /// the account they were collected for ([`super::fees_address`]): one
    /// `tokens` transfer per account owed. Anybody may call it; the fee
    /// receiver calls it before withdrawing. Settling a transaction only adds
    /// to what is owed.
    #[action]
    fn pay_fees() {
        unimplemented!()
    }

    /// The fees collected for `receiver` and not yet paid into its escrow.
    #[action]
    fn get_fees_owed(receiver: AccountNumber) -> Quantity {
        unimplemented!()
    }

    /// Set the virtual server specs
    ///
    /// These are effectively the minimum specs that any node that participates
    /// in the network must have available.
    #[action]
    fn set_specs(specs: ServerSpecs) {
        unimplemented!()
    }

    /// These variables change how the network specs are derived from the server
    /// specs.
    ///
    /// The "network specs" are the specifications of the server as perceived by
    /// a user of the network, which is not the same as the specs needed by each
    /// of the actual nodes. Only a subset of the nodes resources are available for
    /// use by users of the network to account for other overhead and system
    /// functionality.
    #[action]
    fn set_network_variables(variables: NetworkVariables) {
        unimplemented!()
    }

    /// Enable the billing system
    #[action]
    fn enable_billing() {
        unimplemented!()
    }

    /// Returns whether the billing system has been enabled
    #[action]
    fn is_billing_enabled() -> bool {
        unimplemented!()
    }

    /// Takes what waits in the fuel escrow the running transaction is
    /// billed to into its credit now (a `tokens` transfer into the escrow
    /// earlier in the same transaction), so that the transaction's CPU
    /// limit is raised to what that fuel affords.
    ///
    /// Never needed for the purchase to count: when a transaction costs
    /// more than its payer's credit, the escrow is taken before anything is
    /// refused.
    #[action]
    fn refresh_res() {
        unimplemented!()
    }

    /// Empties the sender's named reserve `sub_account`
    /// (see [`super::fuel_address`]) into the
    /// sender's main credit: what waits in the reserve's escrow and what
    /// is left of the reserve's credit.
    #[action]
    fn del_res_sub(sub_account: String) {
        unimplemented!()
    }

    /// Register or update the sender as a resource provider.
    ///
    /// The sender must be an active producer with a non-empty candidate endpoint.
    /// `app` must be a valid app subdomain local to this node (begins with `x-`).
    /// `accepted` must be non-empty. Each currency code is free-form, at most 6
    /// characters, and stored lowercase.
    #[action]
    fn reg_res_provider(app: AccountNumber, accepted: Vec<String>) {
        unimplemented!()
    }

    /// Remove the sender's resource provider registration, if any.
    #[action]
    fn unreg_res_provider() {
        unimplemented!()
    }

    /// Allows the sender to specify one of their sub-accounts as the billable account for
    /// the current transaction.
    ///
    /// This will only succeed if the sender has already been set by `Transact` to be the
    /// billable account.
    #[action]
    fn bill_to_sub(sub_account: String) {
        unimplemented!()
    }

    /// Allows the sender to manage the behavior of client-side tooling with respect to the
    /// automatic management of the sender's resource buffer.
    ///
    /// If `config` is None, the account will use a default configuration
    #[action]
    fn conf_buffer(config: Option<BufferConfig>) {
        unimplemented!()
    }

    /// Returns the current cost of a typically sized resource buffer
    #[action]
    fn std_buffer_cost() -> Quantity {
        unimplemented!()
    }

    /// Set the network bandwidth pricing thresholds
    ///
    /// Configures the idle and congested thresholds used by the pricing algorithm
    /// for network bandwidth billing. These thresholds are ppm values representing
    /// the fraction of total available bandwidth (e.g. 45_0000 = 45%, 55_0000 = 55%).
    ///
    /// Below the idle threshold, the price of network bandwidth will decrease.
    /// Above the congested threshold, the price of network bandwidth will increase.
    ///
    /// # Arguments
    /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
    /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
    #[action]
    fn net_thresholds(idle_ppm: u32, congested_ppm: u32) {
        unimplemented!()
    }

    /// Set the network bandwidth price change rates
    ///
    /// Configures the rate at which the network bandwidth price increases when
    /// congested and decreases when idle.
    ///
    /// # Arguments
    /// * `doubling_time_sec` - Time it takes to double the price when congested
    /// * `halving_time_sec` - Time it takes to halve the price when idle
    #[action]
    fn net_rates(doubling_time_sec: u32, halving_time_sec: u32) {
        unimplemented!()
    }

    /// Sets the number of blocks over which to compute the average network usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of network bandwidth.
    #[action]
    fn net_blocks_avg(num_blocks: u8) {
        unimplemented!()
    }

    /// Sets the size of the billable unit of network bandwidth.
    ///
    /// This unit is also the minimum amount billed for bandwidth in a single transaction.
    #[action]
    fn net_min_unit(bits: u64) {
        unimplemented!()
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of network
    /// bandwidth
    #[action]
    fn get_net_cost(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// Set the CPU pricing thresholds
    ///
    /// Configures the idle and congested thresholds used by the pricing algorithm
    /// for CPU billing. These thresholds are ppm values representing
    /// the fraction of total available CPU (e.g. 45_0000 = 45%, 55_0000 = 55%).
    ///
    /// Below the idle threshold, the price of CPU will decrease.
    /// Above the congested threshold, the price of CPU will increase.
    ///
    /// # Arguments
    /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
    /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
    #[action]
    fn cpu_thresholds(idle_ppm: u32, congested_ppm: u32) {
        unimplemented!()
    }

    /// Set the CPU price change rates
    ///
    /// Configures the rate at which the CPU price increases when
    /// congested and decreases when idle.
    ///
    /// # Arguments
    /// * `doubling_time_sec` - Time it takes to double the price when congested
    /// * `halving_time_sec` - Time it takes to halve the price when idle
    #[action]
    fn cpu_rates(doubling_time_sec: u32, halving_time_sec: u32) {
        unimplemented!()
    }

    /// Sets the number of blocks over which to compute the average CPU usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of CPU.
    #[action]
    fn cpu_blocks_avg(num_blocks: u8) {
        unimplemented!()
    }

    /// Sets the size of the billable unit of CPU time.
    ///
    /// This unit is also the minimum amount billed for CPU in a single transaction.
    #[action]
    fn cpu_min_unit(ns: u64) {
        unimplemented!()
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of
    /// CPU time
    #[action]
    fn get_cpu_cost(ns: u64) -> Quantity {
        unimplemented!()
    }

    /// Reduce the disk-pricing reserve budget by `delta_supply`.
    ///
    /// The reserve budget caps the billing tokens that may be sold into the disk-pricing
    /// relay. Reducing it lowers the spot price of disk.
    #[action]
    fn reduce_disk_budget(delta_supply: Quantity) {
        unimplemented!()
    }

    /// Returns the current cost of a transaction's net increase of
    /// `bytes` billed bytes of objective storage. A row's billed bytes are
    /// [`super::StorageCost::row_cost`], not its key and value.
    #[action]
    fn get_disk_cost(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// The refund, after the fee, for a transaction's net decrease of
    /// `bytes` billed bytes of objective storage.
    #[action]
    fn disk_ref_quote(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// What storage costs, in force now: the two numbers of what a stored
    /// row is billed as (the chain's `ConfigRow`) and the network's refund
    /// fee (`set_storage_refund_fee`).
    #[action]
    fn get_storage_cost() -> StorageCost {
        unimplemented!()
    }

    /// Sets the network's refund fee: the share, in parts per million, of
    /// the price of freed storage that the network keeps when a
    /// transaction's net storage is a decrease. From 0 (the whole price is
    /// refunded) to 1000000 (nothing is). 500000 until set. The service
    /// itself sends this.
    #[action]
    fn set_storage_refund_fee(ppm: u32) {
        unimplemented!()
    }

    /// Called by the system to indicate that the specified user has consumed a
    /// given amount of network bandwidth.
    ///
    /// If billing is enabled, the user will be billed for the consumption of
    /// this resource.
    #[action]
    fn useNetSys(user: AccountNumber, amount_bytes: u64) {
        unimplemented!()
    }

    /// Called by the system to indicate that the specified user has consumed a
    /// given amount of CPU.
    ///
    /// If billing is enabled, the user will be billed for the consumption of
    /// this resource.
    #[action]
    fn useCpuSys(user: AccountNumber, amount_ns: u64) {
        unimplemented!()
    }

    /// The settlement of a transaction, called by `transact` once, at its
    /// end (gofractally/psibase#2437).
    ///
    /// `storage` is what the transaction's own actions stored, as the node
    /// counted it: the payer is charged once for the net of objective
    /// bytes added less removed, on the capacity curve, or refunded once
    /// for a net decrease, less the refund fee. The write-only bytes are
    /// recorded and not charged. `system` is what the system's own
    /// bookkeeping stored in the transaction: accounted on the capacity
    /// curve, charged to nobody. A transaction without a payer (the
    /// boot's) has both accounted on the curve alone.
    #[action]
    fn finishTx(storage: StorageUsage, system: StorageUsage) {
        unimplemented!()
    }

    /// What the system stored after a transaction was settled (a credit
    /// row settlement made, the block's event merkle tree), told by
    /// `transact` when there is a net: accounted on the capacity curve,
    /// charged to nobody.
    #[action]
    fn sysStored(storage: StorageUsage) {
        unimplemented!()
    }

    /// The fuel `user` has: its credit and what waits in its fuel escrow.
    /// Told to `user` alone.
    #[action]
    fn get_resources(user: AccountNumber) -> Quantity {
        unimplemented!()
    }

    /// Whether the current block can hold another transaction
    #[action]
    fn can_push_tx() -> bool {
        unimplemented!()
    }

    #[action]
    fn notifyBlock(block_num: BlockNum) {
        unimplemented!()
    }

    /// A notification called before the start of a transaction that specifies the primary
    /// actor responsible for the transaction. Used for any pre-tx initialization.
    #[action]
    fn prestartTx(actor: AccountNumber) {
        unimplemented!()
    }

    /// This action specifies which account is primarily responsible for
    /// paying the bill for any consumed resources.
    ///
    /// A time limit for the execution of the current tx/query will be set based
    /// on the resources available for the specified account.
    #[action]
    fn setBillableAcc(account: AccountNumber) {
        unimplemented!()
    }

    /// The settings of prepaid credit (gofractally/psibase#2408), in the
    /// billing token's smallest unit: the credit below which a payer's
    /// fuel escrow is looked at before its transaction runs (`floor`);
    /// what an account pays for each record of its billing in the history
    /// (`history_price`); and what is taken off the bandwidth and CPU
    /// charges of an account that is sent no billing event, in parts per
    /// million (`quiet_discount_ppm`). The service itself sends this.
    #[action]
    fn set_billing_params(floor: Quantity, history_price: Quantity, quiet_discount_ppm: u32) {
        unimplemented!()
    }

    /// The sender's choice of billing events: 0, a UI event for each
    /// transaction and nothing kept (the default); [`super::BILLING_HISTORY`],
    /// a history event as well, which the sender pays for; or
    /// [`super::BILLING_QUIET`], no event at all.
    #[action]
    fn set_billing_events(events: u8) {
        unimplemented!()
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        unimplemented!()
    }

    /// What one transaction cost `account`, kept for an account that asked
    /// for it ([`super::BILLING_HISTORY`]): the same figures as the UI
    /// event ([`super::Billed`]). Of one size.
    #[event(history)]
    fn billed(
        account: AccountNumber,
        reserve: u8,
        net_bytes: u64,
        cpu_ns: u64,
        disk_bytes: i64,
        net_cost: u64,
        cpu_cost: u64,
        disk_cost: i64,
        cost: i64,
        credit: u64,
        disk_added: u64,
        disk_removed: u64,
        write_only_bytes: u64,
    ) {
    }

    #[event(history)]
    fn block_summary(net_usage_ppm: u32, cpu_usage_ppm: u32, disk_usage_ppm: u32) {}

}

/// What storage costs (gofractally/psibase#2437): the two numbers of what
/// a stored row is billed as, which are the chain's
/// (`ConfigRow::storageRowOverhead`, `ConfigRow::storageMinObject`; the
/// producers set them through `transact`), and the network's refund fee,
/// which is the resource service's own setting
/// (`set_storage_refund_fee`). Read with the service's `get_storage_cost`
/// or its query `storageCost`.
///
/// A transaction is charged for the NET of the billed bytes its rows add
/// and remove (`diskCost(bytes)`), or refunded for a net decrease the
/// price of those bytes now less the refund fee (`diskRefund(bytes)`,
/// which answers the amount after the fee): add up [`StorageCost::row_cost`] of every row it
/// makes, take off that of every row it removes, and for a row it replaces
/// the difference of the two.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct StorageCost {
    /// The fixed bytes billed for each row.
    pub row_overhead: u32,
    /// The least a row's key and value are billed as.
    pub min_object: u32,
    /// The network's refund fee, in parts per million: the share of the
    /// price of freed storage that the network keeps when a transaction's
    /// net is a decrease. A setting of the resource service
    /// (`set_storage_refund_fee`), not of the chain's configuration row.
    pub refund_fee_ppm: u32,
}

/// The network's refund fee on a chain that has not set one: half.
pub const DEFAULT_STORAGE_REFUND_FEE_PPM: u32 = 500_000;

/// The most the refund fee can be: all of it (nothing is refunded).
pub const MAX_STORAGE_REFUND_FEE_PPM: u32 = 1_000_000;

impl Default for StorageCost {
    /// What a chain that set none of them reads.
    fn default() -> Self {
        StorageCost { row_overhead: 128, min_object: 128, refund_fee_ppm: DEFAULT_STORAGE_REFUND_FEE_PPM }
    }
}

impl StorageCost {
    /// The two numbers a chain's configuration row says, and the refund
    /// fee the resource service holds.
    pub fn of(config: &crate::ConfigRow, refund_fee_ppm: u32) -> StorageCost {
        StorageCost {
            row_overhead: config.storage_row_overhead(),
            min_object: config.storage_min_object(),
            refund_fee_ppm,
        }
    }

    /// What is refunded of `price`, the price of freed storage now: the
    /// price less the network's refund fee. (The fee is rounded down, as
    /// the service does.)
    pub fn refund_of(&self, price: u64) -> u64 {
        price - (price as u128 * self.refund_fee_ppm as u128 / 1_000_000) as u64
    }

    /// What a row is billed as: `row_overhead + max(key_len + value_len,
    /// min_object)`. The rule is the node's
    /// ([`crate::ConfigRow::storage_cost`], doc/consensus/storage-billing.md),
    /// called here and not written again.
    ///
    /// `key_len` is the length of the WHOLE stored key: what a service
    /// passes with the prefix of the handle it writes through, which for a
    /// table of a service is the service's account and the table's number.
    pub fn row_cost(&self, key_len: usize, value_len: usize) -> u64 {
        crate::ConfigRow {
            storageRowOverhead: Some(self.row_overhead),
            storageMinObject: Some(self.min_object),
            ..crate::ConfigRow::default()
        }
        .storage_cost(key_len, value_len)
    }

    /// What a transaction's net of rows is billed: the bytes to ask
    /// `diskCost` (positive) or `diskRefund` (negative) about. Each row is
    /// `(key_len, value_len)`.
    pub fn net(&self, added: &[(usize, usize)], removed: &[(usize, usize)]) -> i128 {
        let sum = |rows: &[(usize, usize)]| -> i128 {
            rows.iter().map(|(key, value)| self.row_cost(*key, *value) as i128).sum()
        };
        sum(added) - sum(removed)
    }
}

/// What a row is billed as on a chain that has not changed the two numbers
/// (128 each): `128 + max(key_len + value_len, 128)`. See
/// [`StorageCost::row_cost`].
pub fn row_cost(key_len: usize, value_len: usize) -> u64 {
    crate::ConfigRow::default().storage_cost(key_len, value_len)
}

#[test]
fn a_row_is_billed_its_overhead_and_at_least_the_minimum() {
    // Any small row is two cache lines.
    assert_eq!(row_cost(1, 3), 256);
    assert_eq!(row_cost(28, 100), 256);
    assert_eq!(row_cost(29, 100), 257);
    assert_eq!(row_cost(128, 5000), 128 + 5128);
    let bare = StorageCost { row_overhead: 0, min_object: 0, refund_fee_ppm: 0 };
    assert_eq!(bare.refund_of(1001), 1001);
    assert_eq!(StorageCost::default().refund_of(1001), 501);
    assert_eq!(StorageCost { refund_fee_ppm: MAX_STORAGE_REFUND_FEE_PPM, ..bare }.refund_of(1001), 0);
    assert_eq!(bare.row_cost(10, 20), 30);
    // Removing one row and adding another of equal cost is no net.
    let cost = StorageCost::default();
    assert_eq!(cost.net(&[(20, 40)], &[(30, 90)]), 0);
    assert_eq!(cost.net(&[(20, 400)], &[(30, 90)]), 420 - 128);
}

/// An account's choice of billing events (`set_billing_events`): a record
/// of each transaction's billing is kept in the history, and paid for. Off
/// unless the account turns it on.
pub const BILLING_HISTORY: u8 = 1;

/// An account's choice of billing events: none at all.
pub const BILLING_QUIET: u8 = 2;

/// The event bit of the billing UI event: the low 56 bits of the `type` of
/// the body a subscriber is sent (the kind, UI, is in the top 8).
pub const UI_EVENT_BILLED: u64 = 1;

/// What one transaction cost its payer: the data of the billing UI event,
/// which this service emits to the payer alone at the end of every
/// transaction it is billed for (gofractally/psibase#2408). It is stored
/// nowhere; a client that is listening keeps it.
///
/// On the wire: 97 bytes, the fields in this order, little-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Billed {
    pub account: crate::AccountNumber,
    /// Charged to one of the account's named reserves, and `credit` is
    /// that reserve's.
    pub reserve: bool,
    /// The transaction's size.
    pub net_bytes: u64,
    /// The time it ran.
    pub cpu_ns: u64,
    /// The net of the objective state it stored, in billed bytes
    /// (gofractally/psibase#2437): `disk_added - disk_removed`. What
    /// `disk_cost` is the one charge or refund for.
    pub disk_bytes: i64,
    /// What each of the three cost, in the billing token's smallest unit;
    /// for disk, the one charge for a net increase (positive) or the one
    /// refund, after the fee, for a net decrease (negative).
    pub net_cost: u64,
    pub cpu_cost: u64,
    pub disk_cost: i64,
    /// What it cost in all: the three, the price of a record in the
    /// history where the account has one kept, less any discount.
    /// Negative when more was refunded for freed state than was charged.
    pub cost: i64,
    /// The credit that remains. What waits in the fuel escrow is not in
    /// it.
    pub credit: u64,
    /// The billed bytes its writes added to objective state, and those
    /// they removed, as the node counted them.
    pub disk_added: u64,
    pub disk_removed: u64,
    /// The billed bytes it wrote to the write-only database (events).
    /// Recorded; not charged.
    pub write_only_bytes: u64,
}

impl Billed {
    pub const SIZE: usize = 97;

    pub fn pack(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        out[0..8].copy_from_slice(&self.account.value.to_le_bytes());
        out[8] = self.reserve as u8;
        out[9..17].copy_from_slice(&self.net_bytes.to_le_bytes());
        out[17..25].copy_from_slice(&self.cpu_ns.to_le_bytes());
        out[25..33].copy_from_slice(&self.disk_bytes.to_le_bytes());
        out[33..41].copy_from_slice(&self.net_cost.to_le_bytes());
        out[41..49].copy_from_slice(&self.cpu_cost.to_le_bytes());
        out[49..57].copy_from_slice(&self.disk_cost.to_le_bytes());
        out[57..65].copy_from_slice(&self.cost.to_le_bytes());
        out[65..73].copy_from_slice(&self.credit.to_le_bytes());
        out[73..81].copy_from_slice(&self.disk_added.to_le_bytes());
        out[81..89].copy_from_slice(&self.disk_removed.to_le_bytes());
        out[89..97].copy_from_slice(&self.write_only_bytes.to_le_bytes());
        out
    }

    pub fn unpack(data: &[u8]) -> Option<Self> {
        if data.len() != Self::SIZE || data[8] > 1 {
            return None;
        }
        let u = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap());
        Some(Billed {
            account: crate::AccountNumber::new(u(0)),
            reserve: data[8] == 1,
            net_bytes: u(9),
            cpu_ns: u(17),
            disk_bytes: u(25) as i64,
            net_cost: u(33),
            cpu_cost: u(41),
            disk_cost: u(49) as i64,
            cost: u(57) as i64,
            credit: u(65),
            disk_added: u(73),
            disk_removed: u(81),
            write_only_bytes: u(89),
        })
    }
}

// The client plugin reads these bytes with code of its own
// (packages/system/VirtualServer/client-plugin, `billed`), whose test has
// the same ones: the two change together.
#[test]
fn a_billing_event_is_these_bytes() {
    let event = Billed {
        account: crate::AccountNumber::new(0x04dfae831b2ab800),
        reserve: true,
        net_bytes: 113,
        cpu_ns: 1_500_000,
        disk_bytes: -92,
        net_cost: 226,
        cpu_cost: 15,
        disk_cost: -248,
        cost: -7,
        credit: 1,
        disk_added: 256,
        disk_removed: 348,
        write_only_bytes: 300,
    };
    let data = event.pack();
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
"00b82a1b83aedf0401710000000000000060e3160000000000a4ffffffffffffffe2000000000000000f0000000000000008fffffffffffffff9ffffffffffffff010000000000000000010000000000005c010000000000002c01000000000000"
    );
    assert_eq!(Billed::unpack(&data), Some(event));
    for cut in 0..data.len() {
        assert_eq!(Billed::unpack(&data[..cut]), None);
    }
}

/// The escrow kind, of this service's own, of an account's fuel
/// (`vserver.<account>.<KIND_FUEL>`): what the account has prepaid for
/// resources. The token service knows nothing of fuel: this is a kind in
/// this service's own range like any other trustee's.
pub const KIND_FUEL: u8 = crate::services::tokens::KIND_FIRST_FREE + 15;

/// The escrow kind, of this service's own, of a named reserve of fuel
/// (`vserver.<owner>.<KIND_RESERVE>.<tag>`). Unlike an account's main fuel
/// ([`KIND_FUEL`]), a reserve is not kept when it is empty: there is one
/// per credential, and an emptied one leaves no row behind.
pub const KIND_RESERVE: u8 = crate::services::tokens::KIND_FIRST_FREE + 16;

/// The escrow type, of this service's own, in which it holds the fees it has
/// collected for the fee receiver (`vserver.<fee_receiver>.<KIND_FEES>`). The
/// receiver withdraws from it to its own balance when it likes.
pub const KIND_FEES: u8 = crate::services::tokens::KIND_FIRST_FREE + 17;

/// The tag of the named reserve `sub_account`: the 32 hex digits of the
/// first 16 bytes of the sha-256 of the name.
pub fn res_sub_tag(sub_account: &str) -> String {
    let hash = crate::sha256(sub_account.as_bytes());
    let mut tag = [0u8; 16];
    tag.copy_from_slice(&hash[..16]);
    // The token service reads an all-zero tag as "no tag".
    if tag == [0u8; 16] {
        tag[15] = 1;
    }
    tag.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where an account's fuel is: `vserver.<account>.fuel`, or its named
/// reserve `vserver.<account>.<KIND_RESERVE>.<tag>`. Buying fuel, for oneself
/// or for anyone else, is a `tokens` transfer to this address in the token
/// `get_billing_token` names.
pub fn fuel_address(
    account: crate::AccountNumber,
    sub_account: Option<&str>,
) -> crate::services::tokens::Address {
    match sub_account {
        None => crate::services::tokens::Address::held(
            SERVICE,
            account,
            KIND_FUEL,
        ),
        Some(name) => crate::services::tokens::Address {
            trustee: SERVICE,
            beneficiary: account,
            kind: KIND_RESERVE,
            tag: res_sub_tag(name),
        },
    }
}

/// Where the fees collected for `fee_receiver` are held until it withdraws
/// them: a `tokens` transfer by the receiver from this address to its own
/// balance, of any part.
pub fn fees_address(fee_receiver: crate::AccountNumber) -> crate::services::tokens::Address {
    crate::services::tokens::Address::held(SERVICE, fee_receiver, KIND_FEES)
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
