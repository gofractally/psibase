use crate::tables::tables::{NetworkVariables, ServerSpecs, ServerSpecsTable, MIN_SERVER_SPECS};
use psibase::*;

const MAX_SERVER_SPECS: ServerSpecs = ServerSpecs {
    net_bps: u64::MAX,       // Unlimited
    storage_bytes: u64::MAX, // Unlimited
};

impl ServerSpecs {
    pub fn set(new_specs: &Self) {
        new_specs.validate();
        crate::db::write::<ServerSpecsTable, _>()
            .put(new_specs)
            .unwrap();
    }

    pub fn get() -> Option<Self> {
        crate::db::read::<ServerSpecsTable, _>()
            .get_index_pk()
            .get(&())
    }

    fn validate(&self) {
        Self::check_range(
            self.net_bps,
            MIN_SERVER_SPECS.net_bps,
            MAX_SERVER_SPECS.net_bps,
            "Network bandwidth",
        );
        Self::check_range(
            self.storage_bytes,
            MIN_SERVER_SPECS.storage_bytes,
            MAX_SERVER_SPECS.storage_bytes,
            "Storage space",
        );

        // (The sum is checked, never a plain one: the packages' release
        // build would wrap it. The setter of the variables takes no two
        // allotments whose sum passes 64 bits; for a stored row no setter
        // wrote, such a sum is above any storage and is refused as that,
        // not read as the small figure left.)
        let network_vars = NetworkVariables::get();
        assert!(
            network_vars
                .obj_storage_bytes
                .checked_add(network_vars.subj_storage_bytes)
                .is_some_and(|allotted| self.storage_bytes >= allotted),
            "Storage space cannot be decreased below what has already been allocated to the network",
        );
    }

    fn check_range(value: u64, min: u64, max: u64, field_name: &str) {
        assert!(
            value >= min,
            "{} below minimum required server specs",
            field_name
        );

        assert!(
            value <= max,
            "{} above maximum allowed server specs",
            field_name
        );
    }
}
