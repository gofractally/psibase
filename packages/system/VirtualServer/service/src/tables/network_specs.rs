use crate::math_utils::sub_or_fail;
use crate::resource_type::ResourceType;
use crate::tables::tables::*;
use psibase::services::producers::Wrapper as Producers;
use psibase::*;

impl NetworkSpecs {
    /// Bytes of objective server storage that are not available to the network
    ///
    /// Reductions here reduce the max billable storage.
    pub(crate) fn obj_storage_offset() -> u64 {
        // One misc gigabyte
        1_000_000_000
    }

    fn derive_net(vars: &NetworkVariables, specs: &ServerSpecs) -> u64 {
        let net_bps = specs.net_bps;
        let max_bp_peers = Producers::call().getMaxProds();
        assert!(
            net_bps > vars.block_replay_factor as u64 * max_bp_peers as u64,
            "Insufficient network bandwidth",
        );

        // Reduce bps to account for:
        // - increased replay speed
        let mut net_bps = net_bps / vars.block_replay_factor as u64;
        // - constant cost multiplier incurred by each network peer
        // We use max_network_peers instead of actual so that the billing doesn't change as
        // the actual peer set changes.
        net_bps = net_bps / max_bp_peers as u64;

        net_bps
    }

    /// A second, in nanoseconds: what a block's CPU capacity is taken out of.
    pub(crate) const SECOND_NS: u64 = 1_000_000_000;

    /// THE LEAST CPU CAPACITY A BLOCK MAY HAVE, in nanoseconds: 50 ms.
    ///
    /// With billing on, a transaction's time limit is what its payer's
    /// fuel affords and NEVER MORE THAN THE BLOCK'S CPU CAPACITY
    /// (`cpu_limit`), and a node that makes blocks stops a transaction
    /// at its limit. Under a capacity that is less than a transaction
    /// takes, no billed transaction runs on such a node, the one that
    /// would raise the capacity among them, while blocks go on being
    /// made; and that does not pass, whatever the price of CPU does.
    ///
    /// WHAT IS HELD TO THE LEAST: every capacity this code stores. The
    /// one writer of the capacity checks it (`update`, by `derive_cpu`;
    /// `startBilling`, `set_specs` and `set_network_variables` call it), and so
    /// does the setter of the variables, before it keeps the share and
    /// the factor it is handed (`NetworkVariables::set`).
    /// WHAT IS NOT: a capacity already stored. Where it is read
    /// (`cpu_limit`, the figures of a block's start) it is taken as it
    /// is: no chain exists whose capacity was stored before the least.
    ///
    /// THE FIGURE is to be many times what the transaction that sets the
    /// variables takes (one of the service's own account, staged), on a
    /// slow producer too. The tree's notes record a billed transaction
    /// stopped by the clock at a limit a few milliseconds over 5 ms, on
    /// a busy machine (`tests/chain.rs`, at the test of a named
    /// reserve); 50 ms is some six times that. It refuses nothing set
    /// today (the default settings derive 196 ms) and leaves the replay
    /// factor room up to 19 at the default share of the second.
    /// THAT A TRANSACTION FITS IT ON EVERY PRODUCER IS NOT SHOWN. The
    /// service's test that runs billed transactions at exactly this
    /// capacity (`tests/network_settings.rs`) prints the times the
    /// service was told and asserts no ratio of them; what was printed,
    /// where, and what it does not cover is in
    /// `doc/consensus/claims-build.md`, 4.7.
    pub(crate) const MIN_BLOCK_CPU_NS: u64 = 50_000_000;

    /// Fails the transaction, in words, for a CPU capacity under the
    /// least: `Block CPU capacity must be at least 50000000 ns`.
    pub(crate) fn check_cpu_capacity(cpu_ns: u64) {
        if cpu_ns < Self::MIN_BLOCK_CPU_NS {
            abort_message(&format!(
                "Block CPU capacity must be at least {} ns",
                Self::MIN_BLOCK_CPU_NS
            ));
        }
    }

    /// THE CPU BILLABLE UNIT IS NEVER MORE THAN A BLOCK'S CPU CAPACITY.
    /// Fails the transaction, in words, for a unit that is: `CPU
    /// billable unit must not be more than the block CPU capacity`.
    ///
    /// A transaction's time limit counts the WHOLE units that fit a
    /// block (`cpu_limit`). With a unit over the capacity none fits, and
    /// every payer's limit is the 5 ms of leeway, whatever fuel it has:
    /// the other road to a limit no transaction fits (the first is a
    /// capacity under the least, `MIN_BLOCK_CPU_NS`). So it is refused
    /// wherever either figure moves: by the unit's setter
    /// (`cpu_min_unit`), by the setter of the variables
    /// (`NetworkVariables::set`) and where the capacity is derived
    /// (`derive_cpu`). A unit of exactly the capacity is taken: one unit
    /// fits. NOTHING IS CORRECTED QUIETLY, here or where the limit is
    /// counted. (A unit already stored over the capacity is not looked
    /// for where the limit is counted: no chain exists that has one.)
    pub(crate) fn check_cpu_unit(unit_ns: u64, cpu_ns: u64) {
        if unit_ns > cpu_ns {
            abort_message("CPU billable unit must not be more than the block CPU capacity");
        }
    }

    /// The same, for the unit as it is stored and a capacity about to
    /// be. (With no CPU pricing row the first settings are not made and
    /// there is no unit yet; `startBilling` makes them before it derives
    /// the capacity.)
    ///
    /// [DB READ] One, of the CPU pricing row, and only where a setting
    /// changes: no ordinary transaction comes here.
    pub(crate) fn check_cpu_unit_fits(cpu_ns: u64) {
        if let Some(pricing) = RateLimitPricing::get(ResourceType::Cpu) {
            Self::check_cpu_unit(pricing.billable_unit, cpu_ns);
        }
    }

    /// A block's CPU capacity. NEVER WRAPPED, NEVER 0, NEVER UNDER THE
    /// LEAST (`MIN_BLOCK_CPU_NS`) AND NEVER UNDER THE CPU BILLABLE UNIT
    /// (`check_cpu_unit`): the first call of this service in every
    /// block divides the use of the block before by it
    /// (`roll::Rate::step`), so at 0 no billed transaction after this
    /// block would run, and none could mend it; and under the least, or
    /// under the unit, no billed transaction could. The setter of the variables refuses a share
    /// or a replay factor that leaves less (`NetworkVariables::set`);
    /// the four checks here hold for a stored row no setter wrote.
    fn derive_cpu(vars: &NetworkVariables) -> u64 {
        // Reduce cpu ns to account for:
        // - per-block system functionality
        // (Checked, never a plain difference: the packages' release build
        // would wrap a share above the second to a huge capacity.)
        let mut cpu_ns = sub_or_fail(Self::SECOND_NS, vars.per_block_sys_cpu_ns, "CPU capacity");
        // - increased replay speed
        cpu_ns = cpu_ns / vars.block_replay_factor as u64;

        assert!(cpu_ns > 0, "CPU capacity must be greater than 0");
        Self::check_cpu_capacity(cpu_ns);
        Self::check_cpu_unit_fits(cpu_ns);

        cpu_ns
    }

    fn derive_obj_storage(vars: &NetworkVariables) -> u64 {
        let offset = Self::obj_storage_offset();
        vars.obj_storage_bytes
            .checked_sub(offset)
            .unwrap_or_else(|| {
                abort_message(&format!(
                    "obj_storage_bytes cannot be less than {offset} bytes)"
                ))
            })
    }

    fn derive_subj_storage(vars: &NetworkVariables) -> u64 {
        // Todo: Consider a reserve? E.g. mempool
        vars.subj_storage_bytes
    }

    pub fn update() {
        let server_specs = ServerSpecs::get().unwrap_or_default();
        let vars = NetworkVariables::get();

        let table = crate::db::write::<NetworkSpecsTable, _>();
        let old_specs = table.get_index_pk().get(&()).unwrap_or_default();

        let new_specs = NetworkSpecs {
            net_bps: Self::derive_net(&vars, &server_specs),
            cpu_ns: Self::derive_cpu(&vars),
            obj_storage_bytes: Self::derive_obj_storage(&vars),
            subj_storage_bytes: Self::derive_subj_storage(&vars),
        };

        assert!(
            old_specs.obj_storage_bytes <= new_specs.obj_storage_bytes,
            "Objective storage allocation cannot decrease",
        );
        assert!(
            old_specs.subj_storage_bytes <= new_specs.subj_storage_bytes,
            "Subjective storage allocation cannot decrease",
        );

        table.put(&new_specs).unwrap();
    }

    pub fn get_assert() -> Self {
        crate::db::read::<NetworkSpecsTable, _>()
            .get_index_pk()
            .get(&())
            .expect("Network specs not yet initialized")
    }
}
