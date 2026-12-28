#[psibase::service_tables]
pub mod tables {
    use psibase::services::token_types::TID;
    use psibase::*;

    #[table(name = "InitTable", index = 0)]
    #[derive(
        Debug,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct InitRow {
        /// Bytes already in db at boot (`Native` + `Service`),
        pub used_bytes: u64,
    }
    impl InitRow {
        #[primary_key]
        fn pk(&self) {}
    }

    impl InitRow {
        pub fn init(used_bytes: u64) {
            crate::db::write::<InitTable, _>()
                .put(&InitRow { used_bytes })
                .unwrap();
        }

        /// (Asked before every action; read once an execution: a
        /// service that is initialized stays so.)
        pub fn is_init() -> bool {
            thread_local! {
                static IS_INIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
            }
            if IS_INIT.with(|is| is.get()) {
                return true;
            }
            let is_init = crate::db::read::<InitTable, _>()
                .get_index_pk()
                .get(&())
                .is_some();
            IS_INIT.with(|is| is.set(is_init));
            is_init
        }

        pub fn used_bytes() -> u64 {
            crate::db::read::<InitTable, _>()
                .get_index_pk()
                .get(&())
                .map_or(0, |r| r.used_bytes)
        }

        pub fn check_init() {
            assert!(InitRow::is_init(), "service not initialized");
        }
    }

    #[table(name = "BillingConfigTable", index = 1)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[serde(rename_all = "camelCase")]
    #[graphql(complex)]
    pub struct BillingConfig {
        /// The `tokens` token resources are billed in
        pub token: TID,

        /// Account number that receives all resource billing fees
        pub fee_receiver: AccountNumber,

        /// Whether the resource billing system is enabled
        pub enabled: bool,

        /// What an account that has its billing kept in the history
        /// (`BILLING_HISTORY`) pays for each transaction's record, in the
        /// billing token's smallest unit. It is part of the charge the
        /// record reports, and goes to the fee receiver.
        pub history_price: u64,

        /// What is taken off the bandwidth and CPU charges of an account
        /// that asked to be sent no billing event at all (`BILLING_QUIET`),
        /// in parts per million. 0: nothing.
        pub quiet_discount_ppm: u32,

        /// THE COMMISSION RATE: the part of the fees a payer pays that is
        /// for the payer's inviter, in parts per million
        /// (`set_commission`). 100,000, a tenth, unless set.
        pub commission_ppm: u32,
    }
    impl BillingConfig {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The specs of the virtual server and the specs required by each node
    /// and are used to configure the network specs.
    #[table(name = "ServerSpecsTable", index = 2)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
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
    impl ServerSpecs {
        #[primary_key]
        fn pk(&self) {}
    }
    pub const MIN_SERVER_SPECS: ServerSpecs = ServerSpecs {
        net_bps: 1_000_000_000,           // 1 Gbps
        storage_bytes: 1_000_000_000_000, // 1 TB
    };
    impl Default for ServerSpecs {
        fn default() -> Self {
            MIN_SERVER_SPECS
        }
    }

    #[table(name = "NetworkVariablesTable", index = 3)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    /// Variables that are used to derive the specs of the network from the server specs.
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
    impl NetworkVariables {
        #[primary_key]
        fn pk(&self) {}
    }
    impl Default for NetworkVariables {
        fn default() -> Self {
            NetworkVariables {
                block_replay_factor: 5,
                per_block_sys_cpu_ns: 20_000_000,    // 20ms
                obj_storage_bytes: 500_000_000_000,  // 500 GB
                subj_storage_bytes: 500_000_000_000, // 500 GB
            }
        }
    }

    /// The specs of the network are derived from (and necessarily lower than
    /// or equal to) the server specs due to overhead in distributing server load
    /// across network peers.
    #[table(name = "NetworkSpecsTable", index = 4)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct NetworkSpecs {
        /// Amount of network bandwidth capacity per second in bits per second
        pub net_bps: u64,
        /// Amount of network compute nanoseconds per second
        pub cpu_ns: u64,
        /// Amount of storage space in bytes allocated to chain data
        pub obj_storage_bytes: u64,
        /// Amount of storage space in bytes allocated to subjective (node-local)
        /// storage (e.g. event history)
        pub subj_storage_bytes: u64,
    }
    impl NetworkSpecs {
        #[primary_key]
        fn pk(&self) {}
    }

    /// Settings related to the automatic management of an account resource buffer.
    /// If an account has not configured these settings, a default configuration will be used.
    #[table(name = "UserSettingsTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct UserSettings {
        #[primary_key]
        pub user: AccountNumber,

        /// The percentage at which client-side tooling should attempt to refill the user's
        /// resource buffer. A value of 0 means that the client should not auto refill.
        pub auto_fill_threshold_percent: u8,

        /// The capacity of the resource buffer that gets filled when the user
        /// acquires resources.
        pub buffer_capacity: u64,
    }

    /// Parameters related to the automatic management of an account resource buffer.
    #[derive(
        Debug,
        Clone,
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

    /// Pricing configuration for a rate-limited resource.
    ///
    /// A rate-limited resource is one that has a max capacity per unit time and uses
    /// a "difficulty adjustment" algorithm to adjust price based on congestion.
    #[table(name = "RateLimitPricingTable", index = 6)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[graphql(complex)]
    pub struct RateLimitPricing {
        #[primary_key]
        pub resource_id: u8,

        /// The number of blocks over which to compute the average usage
        pub num_blocks_to_average: u8,

        #[graphql(skip)]
        /// The average usage over the last `num_blocks_to_average` blocks
        pub avg_usage: u64,

        #[graphql(skip)]
        /// The usage consumed during the current block
        pub current_usage: u64,

        #[graphql(skip)]
        /// The adjuster the price is the value of (`adjuster.rs`): kept in
        /// this row, read with it and written with it
        pub adjuster: crate::adjuster::Adjuster,

        /// The approximate amount of time it takes to double the price when congested
        pub doubling_time_sec: u32,

        /// The approximate amount of time it takes to halve the price when idle
        pub halving_time_sec: u32,

        /// The smallest unit of billable resource consumption. Consumed amount
        /// is rounded up to the nearest billable unit.
        pub billable_unit: u64,

        /// The processor time one unit of a transaction's stated proof gas
        /// is billed as, in picoseconds (`cpu_proof_rate`,
        /// `endTransaction`). Read on the CPU row only; 0 on the network
        /// row.
        pub proof_ps_per_unit: u64,
    }

    /// Capacity-limited pricing state: the curve disk is bought from and
    /// given back to (gofractally/psibase#2445).
    ///
    /// THE CURVE'S STATE IS TWO FIGURES: `collateral`, the billing tokens
    /// it holds (what was paid in for bytes less what was paid out for
    /// bytes returned), and `remaining_capacity`, the bytes left. A paid
    /// byte moves both along the curve; a byte nobody paid for moves the
    /// bytes left alone, and the curve is taken to pass through the new
    /// point. Nothing is ever owed that is not held.
    #[table(name = "CapacityPricingTable", index = 7)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[graphql(complex)]
    pub struct CapacityPricing {
        #[primary_key]
        pub resource_id: u8,

        /// Bytes left: neither stored nor reserved
        pub remaining_capacity: u64,
        /// The budget: the most tokens that can ever be paid in (e.g. max issued supply)
        #[graphql(skip)]
        pub max_reserve: u64,
        /// Total resource capacity
        pub max_capacity: u64,
        /// Curve / virtual-offset parameter
        pub curve_d: u64,
        /// The billing tokens the curve holds. The tokens themselves rest
        /// in this service's own balance; this is how many of them are
        /// the curve's.
        #[graphql(skip)]
        pub collateral: u64,
        /// Bytes allocated and not stored: what accounts hold reserved
        /// and unused, all accounts together, and what the pool of freed
        /// bytes holds
        pub reserved: u64,
        /// Bytes stored that nobody paid for: the first block's rows, the
        /// system's own writes, anything stored while billing is off
        pub unpaid: u64,
        /// The fee on giving reserved bytes back, in parts per million of
        /// their share of the cost basis
        pub give_back_fee_ppm: u32,
        /// THE POOL OF FREED BYTES and THE SURGE FIGURES are kept in this
        /// same row: a transaction that moves disk writes one row for the
        /// curve, the pool and the surge together, the row every
        /// transaction writes anyway (for the system's own bytes).
        #[graphql(skip)]
        pub pool: DiskPool,
        #[graphql(skip)]
        pub surge: DiskSurge,
    }

    /// A producer that accepts payment for resources through a node-local app.
    #[table(name = "ResourceProviderTable", index = 8)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    #[serde(rename_all = "camelCase")]
    #[graphql(complex)]
    pub struct ResourceProvider {
        /// Producer account that provides resources
        #[primary_key]
        pub provider: AccountNumber,

        /// Node-local app account (must start with `x-`) that accepts payments
        pub app: AccountNumber,

        /// Currencies the provider accepts. Stored lowercase.
        pub accepted: Vec<String>,
    }

    /// Fees collected for an account and not yet paid into the escrow held for
    /// it (`pay_fees`). One row per account that is, or has been, the fee
    /// receiver: what was collected for one is never another's.
    #[table(name = "FeesOwedTable", index = 9)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct FeesOwed {
        #[primary_key]
        pub receiver: AccountNumber,
        pub amount: u64,
    }

    /// THE FUEL OF A NAMED RESERVE of an account ("sub-account"): a number
    /// of its own beside the account's fuel, which is in the account's
    /// row (`DiskAccountRow::fuel`). One row for each reserve in use,
    /// keyed by the reserve's tag
    /// (`psibase::services::virtual_server::res_sub_tag`); it goes when
    /// the figure reaches zero.
    #[table(name = "CreditTable", index = 10)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Credit {
        pub account: AccountNumber,
        /// The reserve's tag: 64 bits made from its name
        /// (`res_sub_tag`), the tag of its escrow in the token service.
        pub reserve: psibase::services::tokens::Tag,
        /// In the billing token's smallest unit.
        pub credit: u64,
    }
    impl Credit {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, psibase::services::tokens::Tag) {
            (self.account, self.reserve)
        }
    }

    /// AN ACCOUNT'S ROW: its fuel and its disk, in one
    /// (gofractally/psibase#2408, gofractally/psibase#2445). One row per
    /// account that has ever been given fuel or has used, freed, reserved
    /// or given back disk. A transaction reads it once, at its start, and
    /// writes it once, at its settlement. 101 bytes of figures beside the
    /// account.
    ///
    /// FUEL is a number here, not a balance of tokens: a transaction
    /// lowers it by what it cost and no token moves. The tokens are in
    /// this service's own balance, where they arrived when the account's
    /// fuel escrow was last taken whole (a refill). What is paid for the
    /// account since waits in the escrow until the next refill.
    #[table(name = "DiskAccountTable", index = 11)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct DiskAccountRow {
        #[primary_key]
        pub account: AccountNumber,
        /// The account's fuel, in the billing token's smallest unit
        pub fuel: u64,
        /// Which billing events the account is sent (`BILLING_HISTORY`,
        /// `BILLING_QUIET`): the account's choice
        pub events: u8,
        /// Bytes paid for and not used
        pub reserved: u64,
        /// The net bytes of stored rows the account itself paid for
        pub paid: u64,
        /// The billing tokens the reservation stands for
        pub cost_basis: u64,
        /// COST IN USE: the billing tokens the bytes paid for stand for.
        /// Cost follows the bytes: from the reservation into use and
        /// back, at the average each time
        pub cost_in_use: u64,
        /// The pool's running figure (`DiskPool::figure`) as it was when
        /// `accrued` was last brought up to date
        pub reading: u128,
        /// Bytes of the pool of freed bytes accrued to the account and not
        /// yet redeemed, as of `reading`
        pub accrued: u64,
        /// The account's own average of bytes taken from the market, as
        /// of `last_block`
        pub taken: u64,
        pub last_block: u32,
        /// THE ACCOUNT'S INVITER: the account that made the invite this
        /// one was created through (`set_inviter`, by `invite`, once).
        /// The account numbered 0: it has none.
        pub inviter: AccountNumber,
        /// COMMISSION DUE TO THE INVITER, in the billing token's smallest
        /// unit: the commission rate of the fees this account has paid
        /// since its fuel was last refilled. Settlement adds to it and
        /// moves no token; a refill of the account's fuel pays all of it
        /// and sets it to zero. The tokens are in this service's balance
        /// until then.
        pub commission: u64,
        /// THE INVITER'S OWN INVITER, copied from the inviter's row when
        /// `inviter` is set and never changed after: the commission rate
        /// of what is paid at a refill is for it, and the rest for the
        /// inviter. The account numbered 0: the inviter has none.
        pub inviter2: AccountNumber,
    }

    /// THE POOL OF FREED BYTES (gofractally/psibase#2445): bytes removed
    /// in a transaction whose payer had not paid for them. They are the
    /// credits of the accounts whose rows another's transaction removed;
    /// which accounts cannot be known, so each deposit is divided, when it
    /// is made, among all accounts in proportion to their bytes paid for.
    /// The bytes stay allocated: the curve is not touched. Kept in the
    /// capacity pricing row (`CapacityPricing::pool`).
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct DiskPool {
        /// Bytes held (B): accrued to accounts and not yet redeemed, or
        /// not yet divided. Bytes only: an account that redeems is
        /// credited at its own average cost in use
        pub bytes: u64,
        /// The sum of every account's bytes paid for
        pub sum_paid: u64,
        /// The running figure: pool bytes per byte paid for, summed over
        /// the deposits, times 2^64. Rounded down at each deposit, and an
        /// account's part of it rounded down again: what the rounding
        /// leaves stays in `bytes`, no account's
        pub figure: u128,
    }

    /// The network's rate of taking disk and the fee that follows it, the
    /// running sum of the index, and the parameters of both
    /// (gofractally/psibase#2445). Kept in the capacity pricing row
    /// (`CapacityPricing::surge`), which is written when bytes are taken
    /// from or returned to the market, and by the first call `transact`
    /// makes of this service in a block (`figures::bring_up`).
    ///
    /// THE FIGURES OF A BLOCK THIS SERVICE KEEPS ARE OF THE BLOCK NAMED
    /// HERE (`block`, at `time_us`): these, the two rows of bandwidth and
    /// CPU, the index's points and the open bars. Whoever reads one in a
    /// later block has it brought up to that block (`figures.rs`).
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct DiskSurge {
        /// The block the figures are of: the last one they were brought
        /// up to and stored in
        pub block: u32,
        /// The time of that block, in microseconds since 1970. With the
        /// time of a later block it gives the time passed, which the
        /// roll spreads over the blocks passed (`roll::Span`): the
        /// adjusters move by time, and the times of the blocks in
        /// between are in no row
        pub time_us: i64,
        /// Net bytes taken from the market in this block: reserved and
        /// used beyond reservations, less given back and returned
        pub taken: i64,
        /// The average of that over the last `blocks_avg` blocks
        pub avg_taken: u64,
        /// The surge multiplier as the controller had it at the start of
        /// this block; `SURGE_FLOOR`: no fee
        pub multiplier: u64,
        /// The controller: the adjuster the multiplier is the value of
        /// (`adjuster.rs`), kept in this row
        pub adjuster: crate::adjuster::Adjuster,
        /// The sum, over the blocks so far, of the spot price per MB at
        /// each block's start, modulo 2^64
        pub cumulative: u64,

        // Parameters (`DiskParams`)
        pub target_rate: u64,
        pub blocks_avg: u32,
        pub idle_ppm: u32,
        pub congested_ppm: u32,
        pub doubling_sec: u32,
        pub halving_sec: u32,
        pub acct_window_blocks: u32,
        pub acct_allowance: u64,
        pub acct_factor_ppm: u32,
        pub index_window_blocks: u32,
    }

    /// A point of the index's running sum.
    #[derive(
        Debug,
        Clone,
        Copy,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct IndexPoint {
        pub block: u32,
        pub cumulative: u64,
    }

    /// The running sum of the index at points across its window, oldest
    /// first: one is added every sixteenth of the window, and those older
    /// than the window go. Written only then: by the first call
    /// `transact` makes of this service in a block at or after the one a
    /// point is due in (`figures::bring_up`), with the points of every
    /// block passed that the window still holds.
    #[table(name = "IndexPointsTable", index = 12)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct IndexPoints {
        pub points: Vec<IndexPoint>,
    }
    impl IndexPoints {
        #[primary_key]
        fn pk(&self) {}
    }

    /// THE BARS THAT ARE OPEN, one for each resolution
    /// (`psibase::services::virtual_server::CANDLE_INTERVALS`), in one
    /// row: prices at each bucket's open, high, low and close and the
    /// allocation of disk now. Brought up to date in one write, by the
    /// first call `transact` makes of this service in a block
    /// (`figures::bring_up`); when a bucket has closed its bar is emitted
    /// as a history event and the next one starts. Nothing older is kept
    /// in objective state.
    #[table(name = "CurrentCandleTable", index = 13)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct CurrentCandles {
        pub candles: Vec<psibase::services::virtual_server::Candle>,
    }
    impl CurrentCandles {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A REDEMPTION THAT WAS HELD BACK: the first there was. At the start
    /// of a billed transaction what the pool of freed bytes has accrued
    /// to its payer becomes the payer's reserved disk, and a claim beyond
    /// an account's bytes paid for returns to the curve. No transaction
    /// asks for either, so neither may fail one: where the books of disk
    /// cannot carry the movement exactly it is not made, the claim stays,
    /// and the transaction goes on (`tables/disk.rs`: `redeem_at_start`,
    /// `Disk::deposit_again`).
    ///
    /// THAT IT HAPPENED IS KEPT HERE, so that it is not silent: the
    /// account and the block where it was first seen. Written when a
    /// movement is held back and there is no such row; never written
    /// again, and no action removes it. On books that agree there is
    /// none: nothing reads or writes this table in a transaction whose
    /// redemption is made.
    #[table(name = "HeldRedemptionTable", index = 14)]
    #[derive(
        Debug,
        psio::GraphqlObject,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct HeldRedemption {
        /// The account whose redemption was held back
        pub account: AccountNumber,
        /// The block it was held back in
        pub block: u32,
    }
    impl HeldRedemption {
        #[primary_key]
        fn pk(&self) {}
    }
}

mod billing_config;
pub(crate) mod candles;
pub(crate) mod capacity_limit_pricing;
pub(crate) mod credit;
pub(crate) mod disk;
mod network_specs;
mod network_variables;
mod rate_limit_pricing;
mod resource_provider;
mod server_specs;
mod user_settings;

pub use rate_limit_pricing::*;
pub use user_settings::DEFAULT_AUTO_FILL_THRESHOLD_PERCENT;
#[cfg(test)]
pub(crate) use user_settings::{
    SIMPLE_ACTION_DISK, TOKEN_ADDRESS_ROW_KEY, TOKEN_ADDRESS_ROW_VALUE,
};
