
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
/// ## Disk: reservations, the surge fee and the index (gofractally/psibase#2445)
///
/// Disk is bought from a constant-product curve whose state is two
/// figures: the collateral it holds (what was paid in less what was paid
/// out) and the bytes left. An account holds RESERVED disk: bytes it paid
/// for and does not use, with a cost basis.
///
/// * `buy_disk` reserves: bytes from the curve, at the curve's price and
///   the surge fee.
/// * A root action that stores more than it removes USES disk: from the
///   payer's reservation first, at no cost, then from the curve. What it
///   uses joins the payer's BYTES PAID FOR.
/// * A root action that removes more than it stores FREES disk: up to the
///   payer's bytes paid for, the bytes return to the payer's reservation,
///   at the payer's own average cost of its bytes in use. No tokens are
///   paid.
/// * Bytes a root action removes beyond its payer's bytes paid for go to
///   the POOL OF FREED BYTES: they are the credits of the accounts whose
///   rows another's transaction removed. Each deposit is divided among
///   all accounts in proportion to their bytes paid for, and an account's
///   share becomes its reserved disk at the start of its next
///   transaction, coming off its bytes paid for.
/// * `sell_disk` gives reserved bytes back: the account is paid the lesser
///   of their share of the cost basis less a tenth and what the curve
///   releases, never the market price. So no account takes more tokens
///   out of disk than it put in.
///
/// A byte nobody paid for (the first block's rows, the system's own
/// writes, anything while billing is off) moves the bytes left alone: the
/// price rises, and nothing is owed that is not held.
///
/// The surge fee is paid on bytes taken from the curve, on top of its
/// price: a network part, which rises while the network takes disk faster
/// than a target rate, and an account part, which an account pays while
/// its own average is over the allowance. It goes to the fee receiver, is
/// in no cost basis and is never returned.
///
/// The index is the spot price averaged over a trailing window
/// (`get_disk_index`).
#[crate::service(name = "vserver", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::{BufferConfig, DiskAccount, DiskIndex, DiskParams, NetworkVariables, ServerSpecs, StorageCost};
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

    /// What taking `bytes` billed bytes of disk from the market costs the
    /// SENDER now, in all: the curve's price, the network surge fee and
    /// the sender's own surge fee (gofractally/psibase#2445). It is what
    /// `buy_disk(bytes)` charges, and what a transaction of the sender's
    /// whose root action stores `bytes` more than it removes is charged
    /// when the sender has no reserved disk, at an unchanged curve. A
    /// row's billed bytes are [`super::StorageCost::row_cost`], not its
    /// key and value. The split is in the query `diskQuote`.
    #[action]
    fn get_disk_cost(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// What giving back `bytes` of the SENDER's reserved disk
    /// (`sell_disk(bytes)`) pays now: the lesser of their share of the
    /// reservation's cost basis less the give-back fee, and what the curve
    /// releases for them. Nothing for bytes the sender has not reserved.
    #[action]
    fn disk_ref_quote(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// What a stored row is billed as, in force now: the two numbers of
    /// the chain's `ConfigRow`.
    #[action]
    fn get_storage_cost() -> StorageCost {
        unimplemented!()
    }

    /// RESERVE: the sender buys `bytes` of disk from the market and holds
    /// them unused. Its reservation grows by `bytes` and its cost basis by
    /// the curve's price; the sender's fuel pays that and the surge fee,
    /// which is in no cost basis and is never returned. Fails if the
    /// sender's fuel does not cover it.
    #[action]
    fn buy_disk(bytes: u64) {
        unimplemented!()
    }

    /// GIVE BACK: the sender returns `bytes` of its reserved disk to the
    /// market. Its fuel is credited the lesser of their share of the cost
    /// basis less the give-back fee and what the curve releases; the rest
    /// of what the curve releases is the fee receiver's.
    #[action]
    fn sell_disk(bytes: u64) {
        unimplemented!()
    }

    /// The disk `user` has reserved, what it stands for, and the account's
    /// own average of bytes taken from the market, decayed to now. Told to
    /// `user` alone.
    #[action]
    fn get_disk_account(user: AccountNumber) -> DiskAccount {
        unimplemented!()
    }

    /// The disk price index: the spot price of disk averaged over a
    /// trailing window, with the running sum it is taken from. For any
    /// service.
    #[action]
    fn get_disk_index() -> DiskIndex {
        unimplemented!()
    }

    /// The parameters of disk reservations, the surge fee and the index.
    #[action]
    fn get_disk_params() -> DiskParams {
        unimplemented!()
    }

    /// Sets the parameters of disk reservations, the surge fee and the
    /// index, all at once. The service itself sends this.
    #[action]
    fn set_disk_params(params: DiskParams) {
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
    /// end (gofractally/psibase#2437, gofractally/psibase#2445).
    ///
    /// `storage` has one entry per ROOT ACTION of the transaction, in
    /// order: what that action and everything it called stored, as the
    /// node counted it between two readings `transact` took. Each entry's
    /// bytes are applied in order. Of the bytes removed, those up to the
    /// payer's bytes paid for are the payer's own and the rest go to the
    /// pool of freed bytes. The bytes added less the payer's own removed are then
    /// a USE of disk if above zero, first from the payer's reservation
    /// and then from the market (the curve's price and the surge fee), or
    /// a FREE into the payer's reservation if below, which pays no
    /// tokens. The payer's credit moves once, for the sum. The write-only
    /// bytes are recorded and not charged. `system` is what the system's
    /// own bookkeeping stored in the transaction: taken from the bytes
    /// left, charged to nobody. A transaction without a payer (the boot's)
    /// has all of it counted as bytes nobody paid for.
    #[action]
    fn finishTx(storage: Vec<StorageUsage>, system: StorageUsage) {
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

    /// The state of the network's resources, every 10 blocks. Disk
    /// figures are billed bytes; prices are in the billing token's
    /// smallest unit per MB (1,000,000 bytes).
    ///
    /// * `cpu_price`, `net_price`: the price of one billable unit of CPU
    ///   time and of network, in the billing token's smallest unit;
    /// * `disk_used`: bytes stored, the unpaid ones among them;
    /// * `disk_reserved`: bytes accounts hold reserved and unused;
    /// * `disk_pool`: bytes in the pool of freed bytes;
    /// * `disk_unpaid`: bytes stored that nobody paid for;
    /// * `disk_capacity`: all there is. What is left is the capacity less
    ///   the used, the reserved and the pool's;
    /// * `spot_price`: the curve's price of the next byte;
    /// * `surge_fee`: the network surge fee on a byte taken from the
    ///   market, `spot_price * surge_ppm / 1000000`;
    /// * `disk_index`: the spot price averaged over the index window.
    #[event(history)]
    fn block_summary(
        block_num: u32,
        time_sec: u32,
        net_usage_ppm: u32,
        cpu_usage_ppm: u32,
        disk_usage_ppm: u32,
        cpu_price: u64,
        net_price: u64,
        disk_used: u64,
        disk_reserved: u64,
        disk_pool: u64,
        disk_unpaid: u64,
        disk_capacity: u64,
        spot_price: u64,
        surge_fee: u64,
        surge_ppm: u64,
        disk_index: u64,
    ) {
    }

    /// One movement of an account's disk (gofractally/psibase#2445).
    /// `kind` is one of [`super::DISK_RESERVE`], [`super::DISK_USE_RESERVED`],
    /// [`super::DISK_USE_MARKET`], [`super::DISK_FREE`], [`super::DISK_GIVE_BACK`],
    /// [`super::DISK_POOLED`], [`super::DISK_REDEEMED`], [`super::DISK_RETURNED`].
    ///
    /// * `bytes`: the billed bytes moved;
    /// * `tokens`: what the account paid (positive) or was paid
    ///   (negative), in the billing token's smallest unit: the curve's
    ///   part and the two surge fees for bytes from the market, what a
    ///   give-back paid; 0 for a use from the reservation and for a free;
    /// * `curve`: the curve's part: its price for bytes taken, what it
    ///   released for bytes given back (of which the account got
    ///   `-tokens` and the fee receiver the rest) or returned to the
    ///   market (all of it the fee receiver's);
    /// * `net_surge`, `acct_surge`: the network's and the account's own
    ///   surge fee. Never returned, in no cost basis;
    /// * `basis_delta`: the change of the reservation's cost basis: for a
    ///   free and for a redemption, the bytes' share of the account's
    ///   cost in use, which comes off that; for a use from the
    ///   reservation, negative: what goes to the cost in use. 0 for bytes
    ///   pooled;
    /// * `reserved`, `paid`, `cost_basis`: the account's reservation, its
    ///   bytes paid for and its cost basis after;
    /// * `spot_price`: the curve's price after, per MB;
    /// * `block_num`, `time_sec`: the block it happened in and that
    ///   block's time, in seconds since 1970.
    #[event(history)]
    fn disk_moved(
        account: AccountNumber,
        kind: u8,
        bytes: u64,
        tokens: i64,
        curve: u64,
        net_surge: u64,
        acct_surge: u64,
        basis_delta: i64,
        reserved: u64,
        paid: u64,
        cost_basis: u64,
        spot_price: u64,
        block_num: u32,
        time_sec: u32,
    ) {
    }

}

/// What a stored row is billed as (gofractally/psibase#2437): the two
/// numbers of the chain's configuration row
/// (`ConfigRow::storageRowOverhead`, `ConfigRow::storageMinObject`; the
/// producers set them through `transact`). Read with the service's
/// `get_storage_cost` or its query `storageCost`.
///
/// Each root action of a transaction is settled for the NET of the billed
/// bytes its rows add and remove: add up [`StorageCost::row_cost`] of
/// every row it makes, take off that of every row it removes, and for a
/// row it replaces the difference of the two. A net increase uses disk
/// (the payer's reserved disk first, then the market: `diskQuote`); a net
/// decrease returns the bytes to the payer's reserved disk and pays no
/// tokens (gofractally/psibase#2445).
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
}

impl Default for StorageCost {
    /// What a chain that set neither reads.
    fn default() -> Self {
        StorageCost { row_overhead: 128, min_object: 128 }
    }
}

impl StorageCost {
    /// The two numbers a chain's configuration row says.
    pub fn of(config: &crate::ConfigRow) -> StorageCost {
        StorageCost {
            row_overhead: config.storage_row_overhead(),
            min_object: config.storage_min_object(),
        }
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

    /// What a root action's net of rows is billed: the bytes it uses
    /// (positive) or frees (negative). Each row is `(key_len, value_len)`.
    pub fn net(&self, added: &[(usize, usize)], removed: &[(usize, usize)]) -> i128 {
        let sum = |rows: &[(usize, usize)]| -> i128 {
            rows.iter().map(|(key, value)| self.row_cost(*key, *value) as i128).sum()
        };
        sum(added) - sum(removed)
    }
}

/// A movement of an account's disk (the `kind` of the history event
/// `disk_moved`): RESERVE, bytes bought from the market and held
/// (`buy_disk`).
pub const DISK_RESERVE: u8 = 1;
/// A root action's net increase, taken from the account's reservation.
pub const DISK_USE_RESERVED: u8 = 2;
/// A root action's net increase beyond the reservation, bought from the
/// market.
pub const DISK_USE_MARKET: u8 = 3;
/// A root action's net decrease, of bytes the payer had paid for: they
/// return to the payer's reservation, at the payer's own average cost of
/// its bytes in use.
pub const DISK_FREE: u8 = 4;
/// Reserved bytes given back to the market (`sell_disk`).
pub const DISK_GIVE_BACK: u8 = 5;
/// Bytes a root action removed beyond what its payer had paid for: they
/// go to the pool of freed bytes and are divided among all accounts in proportion to their bytes paid
/// for. The payer is credited nothing but its own share.
pub const DISK_POOLED: u8 = 6;
/// Bytes of the pool accrued to the account, made its reserved bytes at
/// the start of a transaction it pays for, as a free of as many of its
/// own bytes is: at its own average cost in use; as many come off its
/// bytes paid for.
pub const DISK_REDEEMED: u8 = 7;
/// Bytes that were no account's while no account had paid for any byte:
/// returned to the market, and what the curve released for them is the
/// fee receiver's.
pub const DISK_RETURNED: u8 = 8;

/// The bytes a disk price is quoted for: every price of disk this service
/// tells (spot price, surge fee, index) is the billing token's smallest
/// unit per MB.
pub const DISK_PRICE_BYTES: u64 = 1_000_000;

/// The floor of the network surge multiplier: at it the surge fee is
/// nothing. The fee on bytes from the market is the curve's price times
/// `(multiplier - SURGE_FLOOR) / SURGE_FLOOR`.
pub const SURGE_FLOOR: u64 = 1_000_000;

/// An account's disk (gofractally/psibase#2445): what `get_disk_account`
/// answers.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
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
pub struct DiskAccount {
    /// Billed bytes the account has paid for and not used.
    pub reserved: u64,
    /// BYTES PAID FOR: the net bytes of rows the account has itself paid
    /// for and that are still stored. A free credits the account's
    /// reservation up to this figure and no further.
    pub paid: u64,
    /// Bytes of the pool of freed bytes accrued to the account and not
    /// yet redeemed. They become reserved bytes, up to `paid`, at the
    /// start of the next transaction the account pays for.
    pub accrued: u64,
    /// The billing tokens the reservation stands for, in the token's
    /// smallest unit. A give-back pays a share of it, less the fee.
    pub cost_basis: u64,
    /// COST IN USE: the billing tokens the account's bytes paid for stand
    /// for: what its disk in use cost it (the curve's price, never a
    /// surge fee). A byte freed, or redeemed from the pool, returns to
    /// the reservation with its share of this: the account's own average
    /// cost, whatever the price has become.
    pub cost_in_use: u64,
    /// The account's own average of bytes it took from the market: the
    /// sum of what it took, each amount decayed by `1 - 1/window` a block
    /// since. Decayed to the block `last_block`.
    pub taken: u64,
    /// The block `taken` was last brought up to.
    pub last_block: u32,
}

/// The disk price index (gofractally/psibase#2445): what `get_disk_index`
/// answers. Prices are the billing token's smallest unit per MB.
///
/// `cumulative` is the sum, over every block since the service began, of
/// the spot price at the block's start, modulo 2^64. A service that wants
/// the average over a span of its own keeps the figure and the block at
/// the span's start and divides the (wrapping) difference by the blocks.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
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
pub struct DiskIndex {
    /// The spot price averaged over the trailing window: over the last
    /// `window_blocks` blocks, or the last 15/16 of them and up (the sum
    /// is kept at 16 points of the window), or over the life of the chain
    /// while that is shorter.
    pub index: u64,
    /// The spot price now.
    pub spot: u64,
    /// The running sum, to the block `block`.
    pub cumulative: u64,
    /// The last block whose price is in `cumulative`.
    pub block: u32,
    /// The window, in blocks.
    pub window_blocks: u32,
}

/// The parameters of disk reservations, the surge fee and the index
/// (gofractally/psibase#2445). `set_disk_params` sets them, all at once;
/// the defaults are what `init` sets.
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
pub struct DiskParams {
    /// The fee on giving reserved disk back, in parts per million of its
    /// share of the cost basis.
    pub give_back_fee_ppm: u32,
    /// The target rate: the bytes a block the network means to let be
    /// taken from the market, net of what is given back.
    pub surge_target_rate: u64,
    /// The blocks the network's rate is averaged over.
    pub surge_blocks_avg: u32,
    /// The network surge falls while the average rate is under this, in
    /// parts per million of the target rate.
    pub surge_idle_ppm: u32,
    /// The network surge rises while the average rate is over this, in
    /// parts per million of the target rate.
    pub surge_congested_ppm: u32,
    /// The time in which the surge multiplier doubles at one target rate
    /// over the threshold, in seconds.
    pub surge_doubling_sec: u32,
    /// The time in which the surge multiplier halves while the rate is
    /// under the idle threshold, in seconds.
    pub surge_halving_sec: u32,
    /// The window of an account's own average: what it took decays by
    /// `1 - 1/window` a block.
    pub acct_window_blocks: u32,
    /// The account allowance: the level of an account's own average, in
    /// bytes, up to which it pays no account surge.
    pub acct_allowance: u64,
    /// The account surge factor, in parts per million: at twice the
    /// allowance, a byte costs the account this share of the curve's
    /// price more. (Half by default: 500000.)
    pub acct_factor_ppm: u32,
    /// The window of the disk price index, in blocks.
    pub index_window_blocks: u32,
}

impl Default for DiskParams {
    fn default() -> Self {
        DiskParams {
            give_back_fee_ppm: 100_000,
            surge_target_rate: 32_768,
            surge_blocks_avg: 60,
            surge_idle_ppm: 500_000,
            surge_congested_ppm: 1_000_000,
            surge_doubling_sec: 14_400,
            surge_halving_sec: 3_600,
            acct_window_blocks: 3_600,
            acct_allowance: 1024 * 1024 * 1024,
            acct_factor_ppm: 500_000,
            index_window_blocks: 86_400,
        }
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
    let bare = StorageCost { row_overhead: 0, min_object: 0 };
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
    /// (gofractally/psibase#2437): `disk_added - disk_removed`.
    pub disk_bytes: i64,
    /// What each of the three cost, in the billing token's smallest unit;
    /// for disk, what bytes taken from the market cost (the curve's price
    /// and the surge fee) less what giving reserved bytes back paid:
    /// negative when the transaction was paid more than it was charged.
    pub net_cost: u64,
    pub cpu_cost: u64,
    pub disk_cost: i64,
    /// What it cost in all: the three, the price of a record in the
    /// history where the account has one kept, less any discount.
    /// Negative when more was paid for disk given back than was charged.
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
