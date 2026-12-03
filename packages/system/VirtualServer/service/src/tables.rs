#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::services::token_types::TID;
    use psibase::*;

    #[table(name = "InitTable", index = 0)]
    #[derive(Debug, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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

        pub fn is_init() -> bool {
            crate::db::read::<InitTable, _>().get_index_pk().get(&()).is_some()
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
    #[derive(Debug, SimpleObject, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    #[serde(rename_all = "camelCase")]
    #[graphql(complex)]
    pub struct BillingConfig {
        /// The `tokens2` token resources are billed in
        pub token: TID,

        /// Account number that receives all resource billing fees
        pub fee_receiver: AccountNumber,

        /// Whether the resource billing system is enabled
        pub enabled: bool,
    }
    impl BillingConfig {
        #[primary_key]
        fn pk(&self) {}
    }

    /// The specs of the virtual server and the specs required by each node
    /// and are used to configure the network specs.
    #[table(name = "ServerSpecsTable", index = 2)]
    #[derive(Debug, SimpleObject, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
        net_bps: 1_000_000_000,        // 1 Gbps
        storage_bytes: 40_000_000_000, // 40 GB
    };
    impl Default for ServerSpecs {
        fn default() -> Self {
            MIN_SERVER_SPECS
        }
    }

    #[table(name = "NetworkVariablesTable", index = 3)]
    #[derive(Debug, SimpleObject, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
                per_block_sys_cpu_ns: 20_000_000,   // 20ms
                obj_storage_bytes: 20_000_000_000,  // 20 GB
                subj_storage_bytes: 20_000_000_000, // 20 GB
            }
        }
    }

    /// The specs of the network are derived from (and necessarily lower than
    /// or equal to) the server specs due to overhead in distributing server load
    /// across network peers.
    #[table(name = "NetworkSpecsTable", index = 4)]
    #[derive(
        Debug,
        SimpleObject,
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
    #[derive(Debug, SimpleObject, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
    #[derive(Debug, SimpleObject, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
        /// The ID of the diff adjust object used to calculate price
        pub diff_adjust_id: u32,

        /// The approximate amount of time it takes to double the price when congested
        pub doubling_time_sec: u32,

        /// The approximate amount of time it takes to halve the price when idle
        pub halving_time_sec: u32,

        /// The smallest unit of billable resource consumption. Consumed amount
        /// is rounded up to the nearest billable unit.
        pub billable_unit: u64,
    }

    /// Capacity-limited pricing state
    #[table(name = "CapacityPricingTable", index = 7)]
    #[derive(
        Debug,
        SimpleObject,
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

        /// Remaining billable resource capacity
        pub remaining_capacity: u64,
        /// Max reserve tokens that may be sold into the relay (e.g. max issued supply)
        #[graphql(skip)]
        pub max_reserve: u64,
        /// Total resource capacity
        pub max_capacity: u64,
        /// Curve / virtual-offset parameter
        pub curve_d: u64,
        /// Fee on refunds, parts per million
        pub fee_ppm: u32,
        /// The reserve tokens actually held against the curve: what payers have
        /// been charged for this resource, less what was refunded and what was
        /// released as fees. The tokens themselves rest in this service's own
        /// balance; this is how many of them are the relay's.
        #[graphql(skip)]
        pub collateral: u64,
    }

    /// A producer that accepts payment for resources through a node-local app.
    #[table(name = "ResourceProviderTable", index = 8)]
    #[derive(Debug, SimpleObject, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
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
    #[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct FeesOwed {
        #[primary_key]
        pub receiver: AccountNumber,
        pub amount: u64,
    }
}

mod billing_config;
pub(crate) mod capacity_limit_pricing;
mod network_specs;
mod network_variables;
mod rate_limit_pricing;
mod resource_provider;
mod server_specs;
mod user_settings;

pub use rate_limit_pricing::*;
pub use user_settings::DEFAULT_AUTO_FILL_THRESHOLD_PERCENT;
