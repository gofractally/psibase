#![allow(non_snake_case)]

pub mod resource_type;
pub mod rpc;
pub mod tables;
pub use crate::tables::DEFAULT_AUTO_FILL_THRESHOLD_PERCENT;

mod billing;
mod db;
mod fuel;
mod math_utils;
mod tx_cache;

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
///     `tokens2` service) that resources are billed in. The specified `fee_receiver`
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
/// with the actual collateral, which is counted in the resource's pricing row (the tokens rest in
/// this service's own balance). The curve for a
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
///
#[psibase::service(name = "vserver", recursive = "true", tables = "tables::tables")]
mod service {
    use crate::billing;
    use crate::fuel;
    use crate::tables::tables::{UserSettings, *};
    use crate::tx_cache;
    use crate::tx_cache::accrual;
    use crate::tx_cache::balance_cache;
    use psibase::services::events;
    use psibase::services::{
        accounts::Wrapper as Accounts,
        cpu_limit::Wrapper as CpuLimit,
        nft::Wrapper as Nft,
        token_types::Quantity,
        tokens2::Wrapper as Tokens2,
        transact::Wrapper as Transact,
    };
    use psibase::{abort_message, *};
    use std::cmp::min;

    use crate::resource_type::ResourceType;
    use ResourceType::{Cpu, Disk, Net};

    /// Sum of every row's `key + value` bytes in a database.
    fn db_used_bytes(db: DbId) -> u64 {
        let handle = KvHandle::open_direct(db, &[], KvMode::Read);
        let mut total: u64 = 0;
        let mut key: Vec<u8> = Vec::new();
        while let Some(value_size) = kv_greater_equal_value_size(&handle, &key, 0) {
            key = get_key_bytes();
            total += key.len() as u64 + value_size as u64;
            key.push(0); // advance the cursor past the matched key
        }
        total
    }

    fn status_row_bytes() -> u64 {
        let native = KvHandle::open_direct(DbId::Native, &[], KvMode::Read);
        let key = psio::to_key(&status_key());
        kv_get_bytes(&native, &key)
            .map(|value| key.len() as u64 + value.len() as u64)
            .unwrap_or(0)
    }

    fn get_prealloc() -> u64 {
        let native = db_used_bytes(DbId::Native);
        let service = db_used_bytes(DbId::Service);
        let status = status_row_bytes();
        native + service - status
    }

    /// Exact on-disk footprint (`key + value`) of a single fixed-width table row.
    fn row_size<R: TableRecord, T: Table<R>>(table: &T, sample: &R) -> u64 {
        let prefix = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
        let key = table.serialize_key(0, &sample.get_primary_key());
        (prefix.len() + key.data.len() + psio::to_pssz(&sample).len()) as u64
    }

    #[action]
    fn init() {
        if InitRow::is_init() {
            return;
        }

        Nft::call().setAutoDebit(Some(false));

        // Initialize network resource consumption tracking
        RateLimitPricing::initialize(Net, 5, 600, 1800, 8);
        RateLimitPricing::initialize(Cpu, 5, 600, 1800, 1_000_000);

        Transact::call().resMonitoring(false);

        // `InitRow`, `NetworkSpecs`, and `CapacityPricing` are necessarily written
        // after the db scan, and before resMonitoring is enabled. Therefore we must
        // explicitly add their exact footprints into the prealloc.
        let prealloc = get_prealloc()
            + row_size(&crate::db::write::<InitTable, _>(), &InitRow::default())
            + row_size(&crate::db::write::<NetworkSpecsTable, _>(), &NetworkSpecs::default())
            + row_size(&crate::db::write::<CapacityPricingTable, _>(), &CapacityPricing::default());

        InitRow::init(prealloc);

        // Must run after `InitRow::init` because it transitively depends on `InitRow::used_bytes()`
        NetworkSpecs::update();
        let billable_obj_storage = NetworkSpecs::get_assert().obj_storage_bytes;

        // Disk capacity pricing parameters:
        //   `DISK_CURVE_D` controls the aggressiveness of the constant-product curve.
        //   Smaller values make pricing flatter near the endpoints; larger values
        //   make pricing steeper.
        const DISK_CURVE_D: u64 = 15;
        // Refund fee in ppm: 50% of any disk refund is paid to the fee receiver.
        const DISK_FEE_PPM: u32 = 500_000;
        CapacityPricing::initialize(Disk, billable_obj_storage, DISK_CURVE_D, DISK_FEE_PPM);

        Transact::call().resMonitoring(true);

        // Event indexes
        events::Wrapper::call().addIndex(EventDb::HistoryEvent, SERVICE, method!("consumed"), 0);

        CapacityPricing::get_assert(Disk).consume(prealloc);
        Wrapper::emit().history().consumed(
            AccountNumber::new(0),
            Disk.as_id(),
            to_i64(prealloc, "preallocated disk space"),
            0,
        );
    }

    #[pre_action(exclude(init))]
    fn check_init() {
        InitRow::check_init();
    }

    /// Initializes the billing system
    ///
    /// Resources are billed in `token`, a token of the `tokens2` service: there is
    /// no token of the network's, so the one this service takes is named here.
    /// This publishes the service's offers for it: fuel (`vserver.<account>.fuel`)
    /// and named reserves of fuel, which anybody may then open and pay into for
    /// anybody, and the escrow fees are paid into.
    ///
    /// The fees collected for `fee_receiver` are counted as owed to it, and paid
    /// by `pay_fees` into an escrow this service holds for it
    /// (`psibase::services::virtual_server::fees_address`), from which it
    /// withdraws to its own balance when it likes, with a `tokens2` transfer of
    /// its own, of any part. A deposit into an escrow by its trustee lands
    /// whatever the beneficiary's state for the token is, so nothing is asked of
    /// the receiver.
    ///
    /// After calling this action, the billing system is NOT yet enabled. The
    /// `enable_billing` action must be called explicitly to enable user billing.
    #[action]
    fn init_billing(fee_receiver: AccountNumber, token: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        assert!(Accounts::call().exists(fee_receiver), "Fee_receiver DNE");
        let billing_token = Tokens2::call().getToken(token).expect("Billing token not found");
        // THE BILLING TOKEN'S ISSUER MUST HAVE GIVEN UP BOTH ITS RIGHTS, for
        // good: to freeze an address and to transfer from any address. An
        // issuer that kept either could halt the chain: with this
        // service's balance frozen every settlement fails, the
        // transaction that would unfreeze it among them. (Both settings
        // are irreversible in the token service, so this holds from here
        // on.)
        const UNRECALLABLE: u8 = 1;
        const UNFREEZABLE: u8 = 2;
        assert!(
            billing_token.flags & (UNRECALLABLE | UNFREEZABLE) == UNRECALLABLE | UNFREEZABLE,
            "the billing token's issuer must have given up freezing and transferring from any address (unrecallable and unfreezable)"
        );
        let max_supply = billing_token.max_issued;

        BillingConfig::initialize(fee_receiver, token);

        for (kind, terms) in fuel::offers() {
            Tokens2::call().setOffer(token, kind, Some(terms));
        }
        // This service accepts the billing token: its own act, which opens
        // its balance row and keeps it (a balance that says something
        // other than "ask" is stored at zero too). Settlement moves each
        // payer's charge into that balance and may allocate nothing: the
        // row has to be there before the first settlement, and stay.
        Tokens2::call().setState(token, psibase::services::tokens2::STATE_ACCEPT);
        // The row settlement adds this receiver's fees to
        FeesOwed::open(fee_receiver);

        // ONE MERKLE EVENT, NOW, so that no settlement is ever the first
        // to emit one. The events service keeps the number of the next
        // merkle event in a row that the first merkle event of the chain
        // makes. A payer may place its own standing order on its fuel
        // (it is that row's beneficiary), and every settlement of its
        // transactions then emits a merkle event: were that the chain's
        // first, the row would be allocated during settlement, where
        // nothing may be allocated, and the transaction would fail. Made
        // here, the row is there before billing is on.
        Wrapper::emit().merkle().billing_token(token);

        let mut pricing = CapacityPricing::get_assert(Disk);
        pricing.reduce_reserve_budget(pricing.max_reserve - max_supply);
    }

    /// Get the account that receives all resource billing fees
    #[action]
    fn get_fee_receiver() -> Option<AccountNumber> {
        BillingConfig::get().map(|c| c.fee_receiver)
    }

    /// The `tokens2` token resources are billed in; nothing before `init_billing`.
    #[action]
    fn get_billing_token() -> Option<u32> {
        BillingConfig::get().map(|c| c.token)
    }

    /// Pays the fees collected since the last payment into the escrow held for
    /// the account they were collected for: one `tokens2` transfer per account
    /// owed. Anybody may call it, whenever they like; the fee receiver calls it
    /// before withdrawing. Settling a transaction only adds to what is owed,
    /// so that a transaction moves tokens once, for its payer, and not again
    /// for the fees.
    #[action]
    fn pay_fees() {
        FeesOwed::pay_all();
    }

    /// The fees collected for `receiver` and not yet paid into its escrow.
    /// Told to `receiver` alone: what an account is owed is its own.
    #[action]
    fn get_fees_owed(receiver: AccountNumber) -> Quantity {
        assert_eq!(get_sender(), receiver, "Unauthorized: an account's fees owed are told to that account");
        Quantity::new(FeesOwed::owed(receiver))
    }

    /// Set the virtual server specs
    ///
    /// These are effectively the minimum specs that any node that participates
    /// in the network must have available.
    #[action]
    fn set_specs(specs: ServerSpecs) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");

        ServerSpecs::set(&specs);
        NetworkSpecs::update();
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
        assert_eq!(get_sender(), get_service(), "Unauthorized");

        NetworkVariables::set(&variables);
        NetworkSpecs::update();

        CapacityPricing::get_assert(Disk)
            .set_capacity(NetworkSpecs::get_assert().obj_storage_bytes);
    }

    /// Enable the billing system
    #[action]
    fn enable_billing() {
        assert_eq!(get_sender(), get_service(), "Unauthorized");

        BillingConfig::enable();
    }

    /// Returns whether the billing system has been enabled
    #[action]
    fn is_billing_enabled() -> bool {
        BillingConfig::get().map(|c| c.enabled).unwrap_or(false)
    }

    // Fuel is bought with a `tokens2` transfer, by anybody for anybody, to
    // `vserver.<account>.fuel` (or to a named reserve of it;
    // `psibase::services::virtual_server::fuel_address`). This service
    // takes no part in it and is not told: it reads the escrow when a balance is
    // needed, and settles against it at the end of each transaction.

    /// Tells the service that the fuel the running transaction is billed to may
    /// have grown since the transaction started (a `tokens2` transfer into it
    /// earlier in the same transaction), so that the transaction's CPU limit is
    /// raised to what that fuel now affords.
    ///
    /// Never needed for the purchase to count: fuel is read from its escrow when
    /// the transaction is settled. The CPU limit is the one thing that is set
    /// ahead of the work, from what the fuel held when the transaction started,
    /// and nothing calls this service when a transfer lands.
    #[action]
    fn refresh_res() {
        let Some((account, sub)) = tx_cache::billable::billed() else {
            return;
        };
        let Some(config) = BillingConfig::get_enabled() else {
            return;
        };
        balance_cache::refresh(config.token, account, sub.clone());
        CpuLimit::rpc().setCpuLimit(Some(cpu_limit(&config, account, sub)));
    }

    /// Empties the sender's named reserve `sub_account` into the sender's main
    /// fuel. An empty reserve is not kept: its row goes with its last unit.
    #[action]
    fn del_res_sub(sub_account: String) {
        let Some(config) = BillingConfig::get() else {
            return;
        };
        let sender = get_sender();
        assert!(!sub_account.is_empty(), "Sub-account cannot be empty");

        // Cannot delete a sub-account that has pending billing
        assert_eq!(
            false,
            balance_cache::has_pending(sender, Some(sub_account.clone())),
            "cannot delete a sub-account that has pending billing this transaction",
        );

        // `config` was read at the top and is used again after the transfer
        // below (for the CPU limit), where it used to be read anew. That is
        // sound while a `tokens2` transfer calls nobody who could change the
        // billing configuration: `tokens2` has no receiver hooks, and
        // `init_billing` / `enable_billing` take this service itself as the
        // sender. A hook on transfers would make that worth checking again.
        let sub = Some(sub_account);
        let balance = fuel::balance(config.token, fuel::fuel(sender, &sub));
        if balance != 0 {
            fuel::transfer(
                config.token,
                fuel::fuel(sender, &sub),
                fuel::fuel(sender, &None),
                balance,
            );
            balance_cache::moved(sender, None, balance as i128);
            refresh_cpu_limit(&config, sender, None);
        }
    }

    /// Register or update the sender as a resource provider.
    ///
    /// The sender must be an active producer with a non-empty candidate endpoint.
    /// `app` must be a valid app subdomain local to this node (begins with `x-`).
    /// `accepted` must be non-empty. Each currency code is free-form, at most 6
    /// characters, and stored lowercase.
    #[action]
    fn reg_res_provider(app: AccountNumber, accepted: Vec<String>) {
        ResourceProvider::register(app, accepted);
    }

    /// Remove the sender's resource provider registration, if any.
    #[action]
    fn unreg_res_provider() {
        ResourceProvider::unregister();
    }

    /// Allows the sender to specify one of their sub-accounts as the billable account for
    /// the current transaction.
    ///
    /// This will only succeed if the sender has already been set by `Transact` to be the
    /// billable account.
    #[action]
    fn bill_to_sub(sub_account: String) {
        let billable_account =
            tx_cache::billable::get_billable_account().expect("Billable account not set");

        assert!(
            !sub_account.is_empty(),
            "Billable sub-account cannot be empty"
        );

        let sender = get_sender();

        // A reserve is an escrow of the token service, which opens with the first
        // transfer into it: one nobody has paid into holds nothing, and is billed
        // like any other that holds too little.
        tx_cache::billable::set_sub(sender, sub_account.clone());

        // Warning: reading the reserve for the CPU limit calls into the tokens2
        // service, which is not re-entrant. Therefore tokens2 may not use
        // `bill_to_sub`.
        if sender == billable_account {
            CpuLimit::rpc().setCpuLimit(get_cpu_limit(sender, Some(sub_account.clone())));
        }

        let cpu_time = CpuLimit::rpc().getCpuTime();
        psibase::write_console(&format!("CPU time at limit change: {} ns\n", cpu_time.ticks()));
    }

    /// Allows the sender to manage the behavior of client-side tooling with respect to the
    /// automatic management of the sender's resource buffer.
    ///
    /// If `config` is None, the account will use a default configuration
    #[action]
    fn conf_buffer(config: Option<BufferConfig>) {
        UserSettings::get(get_sender()).configure_buffer(config);
    }

    /// Returns the current cost of a typically sized resource buffer
    #[action]
    fn std_buffer_cost() -> Quantity {
        Quantity::new(UserSettings::get_default_buffer_capacity())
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
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Net).set_thresholds(idle_ppm, congested_ppm);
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
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Net).set_change_rates(doubling_time_sec, halving_time_sec);
    }

    /// Sets the number of blocks over which to compute the average network usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of network bandwidth.
    #[action]
    fn net_blocks_avg(num_blocks: u8) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        assert!(num_blocks > 0, "Number of blocks must be greater than 0");
        RateLimitPricing::get_assert(Net).set_num_blocks_to_average(num_blocks);
    }

    /// Sets the size of the billable unit of network bandwidth.
    ///
    /// This unit is also the minimum amount billed for bandwidth in a single transaction.
    #[action]
    fn net_min_unit(bits: u64) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Net).set_billable_unit(bits);
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of network
    /// bandwidth
    #[action]
    fn get_net_cost(bytes: u64) -> Quantity {
        let bits = bytes
            .checked_mul(8)
            .unwrap_or_else(|| abort_message("get_net_cost: overflow"));
        let Some(pricing) = RateLimitPricing::get(Net) else {
            return Quantity::new(0);
        };

        let billable_unit = pricing.get_billable_unit();
        let amount_units = bits.div_ceil(billable_unit);

        let cost = pricing
            .price()
            .checked_mul(amount_units)
            .unwrap_or_else(|| abort_message("get_net_cost: overflow"));
        Quantity::new(cost)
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
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Cpu).set_thresholds(idle_ppm, congested_ppm);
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
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Cpu).set_change_rates(doubling_time_sec, halving_time_sec);
    }

    /// Sets the number of blocks over which to compute the average CPU usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of CPU.
    #[action]
    fn cpu_blocks_avg(num_blocks: u8) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        assert!(num_blocks > 0, "Number of blocks must be greater than 0");
        RateLimitPricing::get_assert(Cpu).set_num_blocks_to_average(num_blocks);
    }

    /// Sets the size of the billable unit of CPU time.
    ///
    /// This unit is also the minimum amount billed for CPU in a single transaction.
    #[action]
    fn cpu_min_unit(ns: u64) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Cpu).set_billable_unit(ns);
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of
    /// CPU time
    #[action]
    fn get_cpu_cost(ns: u64) -> Quantity {
        let Some(pricing) = RateLimitPricing::get(Cpu) else {
            return Quantity::new(0);
        };

        let billable_unit = pricing.get_billable_unit();
        let amount_units = ns.div_ceil(billable_unit);

        let cost = pricing
            .price()
            .checked_mul(amount_units)
            .unwrap_or_else(|| abort_message("get_cpu_cost: overflow"));
        Quantity::new(cost)
    }

    fn to_i64(amount: u64, context: &str) -> i64 {
        i64::try_from(amount).unwrap_or_else(|_| abort_message(&format!("{} overflow", context)))
    }

    /// Reduce the disk-pricing reserve budget by `delta_supply`.
    ///
    /// The reserve budget caps the billing tokens that may be sold into the disk-pricing
    /// relay. Reducing it lowers the spot price of disk.
    #[action]
    fn reduce_disk_budget(delta_supply: Quantity) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        CapacityPricing::get_assert(Disk).reduce_reserve_budget(delta_supply.value);
    }

    /// Returns the current cost of consuming the specified number of bytes
    #[action]
    fn get_disk_cost(bytes: u64) -> Quantity {
        CapacityPricing::get(Disk)
            .map(|p| p.get_cost(bytes))
            .unwrap_or(Quantity::new(0))
    }

    /// Gets the estimated refund amount for freeing the specified number of bytes
    #[action]
    fn disk_ref_quote(bytes: u64) -> Quantity {
        CapacityPricing::get(Disk)
            .map(|p| p.refund_quote(bytes))
            .unwrap_or(Quantity::new(0))
    }

    /// Called by the system to indicate that the specified user has consumed a
    /// given amount of network bandwidth.
    ///
    /// If billing is enabled, the user will be billed for the consumption of
    /// this resource.
    #[action]
    fn useNetSys(user: AccountNumber, amount_bytes: u64) {
        assert_eq!(get_sender(), Transact::SERVICE, "[useNetSys] Unauthorized");

        let amount_bits = amount_bytes.checked_mul(8).expect("network usage overflow");
        let sub = tx_cache::billable::get_sub(user);
        let raw_cost = RateLimitPricing::get_assert(Net).consume(amount_bits);
        let cost = bill_rate_limited(Net, user, sub, raw_cost);

        let amount = to_i64(amount_bytes, "Consumed network bandwidth");
        let cost = to_i64(cost, "Consumed network bandwidth cost");
        Wrapper::emit()
            .history()
            .consumed(user, Net.as_id(), amount, cost);
    }

    /// Called by the system to indicate that the specified user has consumed a
    /// given amount of CPU.
    ///
    /// If billing is enabled, the user will be billed for the consumption of
    /// this resource.
    #[action]
    fn useCpuSys(user: AccountNumber, amount_ns: u64) {
        assert_eq!(get_sender(), Transact::SERVICE, "[useCpuSys] Unauthorized");

        let sub = tx_cache::billable::get_sub(user);
        let raw_cost = RateLimitPricing::get_assert(Cpu).consume(amount_ns);
        let cost = bill_rate_limited(Cpu, user, sub, raw_cost);

        let amount = to_i64(amount_ns, "Consumed CPU");
        let cost = to_i64(cost, "Consumed CPU cost");

        Wrapper::emit()
            .history()
            .consumed(user, Cpu.as_id(), amount, cost);
    }

    /// A notification called at the end of a transaction in which to do any final
    /// per-tx accounting or cleanup.
    #[action]
    fn finishTx() {
        assert_eq!(get_sender(), Transact::SERVICE, "[finishTx] Unauthorized");

        for (disk_user, disk_amount, disk_cost) in tx_cache::disk::drain_disk_usage() {
            if disk_amount == 0 && disk_cost == 0 {
                continue;
            }
            Wrapper::emit()
                .history()
                .consumed(disk_user, Disk.as_id(), disk_amount, disk_cost);
        }

        billing::reconcile();
    }

    /// Called by the system when `user` causes a write to any database.
    ///
    /// `amount_bytes` is positive for consumption and negative for a free
    ///
    /// If billing is enabled, the user may be billed from (or refunded to)
    ///   their resource buffer, depending on the specified database and the
    ///  amount of bytes consumed/freed.
    #[action]
    fn useDiskSys(user: AccountNumber, db_id: psibase::DbId, amount_bytes: i64) {
        // [WARNING]
        //
        // Unlike `useCpuSys` and `useNetSys`, `useDiskSys` is called in real time during the
        // execution of the user's transaction. For that reason, any inline action calls that
        // are made in this action may cause recursion into that foreign service whenever that
        // service itself updates database records.
        //
        // Therefore, we must be very careful if we are introducing inline action calls to other
        // services in this action.
        //
        // The service that is writing may be `tokens2` itself, which cannot be called from
        // inside its own action. So nothing here reads a payer's fuel: a charge is added up,
        // and whether the payer can pay it is checked where reading is safe (`useNetSys`,
        // `useCpuSys`, settlement). A relay's collateral, which a free needs, is a
        // number in this service's own pricing row.

        assert_eq!(get_sender(), Transact::SERVICE, "[useDiskSys] Unauthorized");

        if amount_bytes == 0 {
            return;
        }

        // A write is billed to an account only inside a transaction that has a
        // billable account: one `Transact` runs with authorization, and settles
        // (`finishTx`). The transactions of a boot have none and are never
        // settled, whether or not billing has been enabled by then: what they
        // write is accounted like everything written before billing, on the
        // curve alone.
        // (Read from the table, not through the `is_billing_enabled` action,
        // which would check `init` a second time on every write.)
        let billing = BillingConfig::get_enabled().is_some()
            && tx_cache::billable::get_billable_account().is_some();
        let sub = tx_cache::billable::get_sub(user);

        let cost = match db_id {
            DbId::Service | DbId::Native => {
                if amount_bytes > 0 {
                    let c = CapacityPricing::get_assert(Disk).consume(amount_bytes as u64);
                    if billing {
                        accrual::capacity_limited::consume(Disk, user, sub, c);
                        to_i64(c, "Disk consume cost")
                    } else {
                        0
                    }
                } else {
                    // amount_bytes < 0
                    let mut pricing = CapacityPricing::get_assert(Disk);
                    let (user_refund, fee) = pricing.free((-amount_bytes) as u64);
                    if billing {
                        // `pricing` is the row as `free` wrote it.
                        let refund =
                            accrual::capacity_limited::free(&pricing, user, sub, user_refund, fee);
                        -(to_i64(refund, "Disk refund"))
                    } else {
                        0
                    }
                }
            }
            DbId::WriteOnly => return, // TODO: Event billing (rate-limit-style)
            DbId::BlockLog | DbId::BlockProof => return, // TODO: Billing (obj storage offset, correlated with NET consumption)

            // Subjectively billed databases:
            DbId::Subjective | DbId::NativeSubjective => return,

            // Unbilled databases:
            DbId::PrevAuthServices | DbId::Session | DbId::NativeSession | DbId::Temporary => {
                return
            }

        };

        // Avoiding a flood of events for writing individual records. Accumulate in the tx_cache and emit
        // one event at the end of the tx (`finishTx`).
        tx_cache::disk::add_disk_usage(user, amount_bytes, cost);
    }

    /// The fuel `user` has. Told to `user` alone, as the query's
    /// `userResources` is: an account's balance is its own
    /// (gofractally/psibase#2113). Nothing on chain needs another
    /// account's: billing reads the table inside this service.
    #[action]
    fn get_resources(user: AccountNumber) -> Quantity {
        assert_eq!(get_sender(), user, "Unauthorized: an account's fuel is told to that account");
        UserSettings::get_resource_balance(user, None)
    }

    /// Whether the current block can hold another transaction
    #[action]
    fn can_push_tx() -> bool {
        RateLimitPricing::get(Net).map_or(true, |n| !n.is_full())
    }

    #[action]
    fn notifyBlock(block_num: BlockNum) {
        assert_eq!(get_sender(), Transact::SERVICE, "Unauthorized");

        let net_usage = RateLimitPricing::get_assert(Net).new_block();
        let cpu_usage = RateLimitPricing::get_assert(Cpu).new_block();
        let disk_usage = CapacityPricing::get(Disk)
            .map(|p| p.utilization_ppm())
            .unwrap_or(0);

        // Emit the block usage stats every 10 blocks
        if block_num % 10 == 0 {
            Wrapper::emit()
                .history()
                .block_summary(net_usage, cpu_usage, disk_usage);
        }
    }

    // Gets the CPU limit (in ns) for the specified account
    //
    // Returns None if there is no limit for the specified account
    /// A transaction's CPU limit is what the balance it is billed to can
    /// afford. The limit is set when the transaction starts; when that balance
    /// changes while the transaction runs, the limit has to follow, or a
    /// transaction that funds itself part-way is still stopped at what it
    /// could afford before. Does nothing unless `account`/`sub_account` is the
    /// balance the running transaction is billed to.
    ///
    /// `config` is the billing configuration, already read by the caller.
    fn refresh_cpu_limit(config: &BillingConfig, account: AccountNumber, sub_account: Option<String>) {
        if !tx_cache::billable::is_billed(account, &sub_account) {
            return;
        }
        let limit = config
            .enabled
            .then(|| cpu_limit(config, account, sub_account));
        CpuLimit::rpc().setCpuLimit(limit);
    }

    fn get_cpu_limit(account: AccountNumber, sub_account: Option<String>) -> Option<u64> {
        BillingConfig::get_enabled().map(|config| cpu_limit(&config, account, sub_account))
    }

    /// Charges `raw_cost` of a rate-limited resource to `user` if billing is
    /// enabled, and returns what was charged. The billing configuration is
    /// read once, for both whether to bill and the token to bill in.
    fn bill_rate_limited(
        resource: ResourceType,
        user: AccountNumber,
        sub: Option<String>,
        raw_cost: u64,
    ) -> u64 {
        let Some(config) = BillingConfig::get_enabled() else {
            return 0;
        };
        accrual::rate_limited::consume(config.token, resource, user, sub, raw_cost);
        raw_cost
    }

    /// The CPU limit while billing is enabled; `config` is the billing
    /// configuration, already read by the caller.
    fn cpu_limit(config: &BillingConfig, account: AccountNumber, sub_account: Option<String>) -> u64 {
        let cpu_pricing = RateLimitPricing::get_assert(Cpu);
        let res_balance = balance_cache::get_available(config.token, account, sub_account).value;

        let price_per_unit = cpu_pricing.price();
        let ns_per_unit = cpu_pricing.billable_unit;

        let block_cpu_ns = NetworkSpecs::get_assert().cpu_ns;
        let full_block_units = block_cpu_ns / ns_per_unit; // rounded down
        let affordable_units = res_balance / price_per_unit;
        let limit_units = min(full_block_units, affordable_units);
        let mut limit_ns = limit_units * ns_per_unit;

        // The purpose of adding "leeway" is to allow for some additional cpu time in which the
        //   user may increase their available CPU. As long as the cpu_time is updated before the leeway
        //   time expires, the transaction can proceed. The user is still billed for the full CPU time of
        //   the transaction at the end.
        const CPU_LEEWAY: u64 = 5_000_000u64; // 5 ms
        limit_ns = limit_ns.saturating_add(CPU_LEEWAY);
        limit_ns = min(limit_ns, block_cpu_ns);

        limit_ns
    }

    // This function is used to warm the balance_cache for any accounts whose resource token
    // balances may be queried. This is called outside of the transaction context, allowing
    // any such queries during the tx to hit the cache instead of triggering an inline action
    // call.
    fn warm_billable_account_caches(user_account: AccountNumber) {
        let Some(config) = BillingConfig::get() else {
            return;
        };

        let _ = balance_cache::get_available(config.token, user_account, None);
    }

    /// A notification called before the start of a transaction that specifies the primary
    /// actor responsible for the transaction. Used for any pre-tx initialization.
    #[action]
    fn prestartTx(actor: AccountNumber) {
        assert_eq!(get_sender(), Transact::SERVICE, "Unauthorized");

        warm_billable_account_caches(actor);
    }

    /// This action specifies which `account` is primarily responsible for paying the
    /// bill for any resources consumed by the current tx.
    ///
    /// A time limit for the execution of the current tx/query will be set based
    /// on the resources available for the specified account.
    #[action]
    fn setBillableAcc(account: AccountNumber) {
        assert_eq!(get_sender(), Transact::SERVICE, "Unauthorized");

        tx_cache::billable::set_billable_account(account);

        CpuLimit::rpc().setCpuLimit(get_cpu_limit(account, None));
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "permission denied: serveSys only callable by http-server service",
        );

        None.or_else(|| serve_graphql(&request, crate::rpc::Query { user }))
            .or_else(|| serve_graphiql(&request))
    }

    // Negative values indicate free/refund
    #[event(history)]
    fn consumed(account: AccountNumber, resource: u8, amount: i64, cost: i64) {}

    #[event(history)]
    fn block_summary(net_usage_ppm: u32, cpu_usage_ppm: u32, disk_usage_ppm: u32) {}

    /// Billing was set up in `token`. See `init_billing` for why this is
    /// a merkle event.
    #[event(merkle)]
    fn billing_token(token: u32) {}
}

#[cfg(test)]
mod tests;
