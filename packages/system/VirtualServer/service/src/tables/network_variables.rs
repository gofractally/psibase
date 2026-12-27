use crate::tables::tables::*;
use psibase::*;

impl NetworkVariables {
    pub fn get() -> Self {
        crate::db::read::<NetworkVariablesTable, _>()
            .get_index_pk()
            .get(&())
            .unwrap_or_default()
    }
    pub fn set(new_vars: &Self) {
        let current = Self::get();

        // THE REPLAY FACTOR IS NEVER 0: both of a block's capacities are
        // divided by it (`NetworkSpecs::derive_net`, `derive_cpu`).
        assert!(
            new_vars.block_replay_factor > 0,
            "Block replay factor must be greater than 0",
        );

        assert!(
            new_vars.obj_storage_bytes >= current.obj_storage_bytes,
            "Objective storage allocation cannot decrease",
        );
        assert!(
            new_vars.subj_storage_bytes >= current.subj_storage_bytes,
            "Subjective storage allocation cannot decrease",
        );

        assert!(
            new_vars.obj_storage_bytes >= NetworkSpecs::obj_storage_offset(),
            "obj_storage_bytes must be >= reserved offset",
        );

        // (The sum is checked, never a plain one: the packages' release
        // build would wrap it. Two allotments whose sum passes 64 bits
        // are above any storage a server states in 64 bits, and are
        // refused as that, not taken as the small figure left.)
        assert!(
            new_vars
                .obj_storage_bytes
                .checked_add(new_vars.subj_storage_bytes)
                .is_some_and(
                    |allotted| allotted <= ServerSpecs::get().unwrap_or_default().storage_bytes
                ),
            "Total storage allocation must not exceed available server storage",
        );

        // THE SYSTEM'S SHARE OF THE SECOND LEAVES A BLOCK AT LEAST 1 NS OF
        // CPU. A block's CPU capacity is what is left of the second after
        // the share, divided by the replay factor
        // (`NetworkSpecs::derive_cpu`), and the first call of the service
        // in every block divides by it: at 0 no billed transaction after
        // this block would run, and none could set the share back. The quotient is at least
        // 1 exactly when what is left is at least the divisor; a share
        // above the second leaves nothing.
        assert!(
            NetworkSpecs::SECOND_NS
                .checked_sub(new_vars.per_block_sys_cpu_ns)
                .is_some_and(|left| left >= new_vars.block_replay_factor as u64),
            "per_block_sys_cpu_ns leaves the network no CPU time",
        );

        // AND WHAT IS LEFT, DIVIDED BY THE FACTOR, IS AT LEAST THE LEAST
        // CAPACITY (`NetworkSpecs::MIN_BLOCK_CPU_NS`, which says why): a
        // chain that bills runs no transaction in less, the one that
        // would set these variables again among them. The same figure,
        // by the same division, is held where the capacity is derived.
        // (Neither the difference nor the division can fail: the check
        // above left a difference that is not below zero, and the first
        // check a factor that is not 0.)
        let cpu_ns = (NetworkSpecs::SECOND_NS - new_vars.per_block_sys_cpu_ns)
            / new_vars.block_replay_factor as u64;
        NetworkSpecs::check_cpu_capacity(cpu_ns);

        // AND AT LEAST THE CPU BILLABLE UNIT AS IT IS STORED
        // (`NetworkSpecs::check_cpu_unit`, which says why): a share or a
        // replay factor that leaves a block less than one unit would
        // leave every payer a time limit of the leeway alone. Held
        // again, in the same words, where the capacity is derived.
        NetworkSpecs::check_cpu_unit_fits(cpu_ns);

        crate::db::write::<NetworkVariablesTable, _>()
            .put(new_vars)
            .unwrap();
    }
}
