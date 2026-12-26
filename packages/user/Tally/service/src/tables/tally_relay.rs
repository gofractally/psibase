use psibase::{services::token_types::Quantity, AccountNumber};

use super::{helpers::checked_pool_fee, Row};
use crate::tables::tables::{Asset, FxOffer, TallyRelay};

fn ordered(a: u16, b: u16) -> (u16, u16) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

impl TallyRelay {
    pub fn get(owner: AccountNumber, asset_a: u16, asset_b: u16) -> Option<Self> {
        let (lo, hi) = ordered(asset_a, asset_b);
        Self::by_pk(&(owner, lo, hi))
    }

    pub fn set_fee(mut self, fee_ppm: u32) {
        self.fee_ppm = checked_pool_fee(fee_ppm);
        self.save();
    }

    pub fn upsert(
        owner: AccountNumber,
        asset_a: u16,
        reserve_a: Quantity,
        asset_b: u16,
        reserve_b: Quantity,
        fee_ppm: u32,
    ) {
        assert!(asset_a != asset_b, "relay assets must differ");
        assert!(reserve_a.value > 0, "relay reserve must be positive");
        assert!(reserve_b.value > 0, "relay reserve must be positive");
        Asset::get_assert(asset_a);
        Asset::get_assert(asset_b);
        // A payment is priced by a pool or an order, never both.
        assert!(
            FxOffer::get_path(owner, asset_a, asset_b).is_none()
                && FxOffer::get_path(owner, asset_b, asset_a).is_none(),
            "you have an FX order for this pair; remove it before posting a pool"
        );
        let (asset_lo, asset_hi, reserve_lo, reserve_hi) = if asset_a < asset_b {
            (asset_a, asset_b, reserve_a, reserve_b)
        } else {
            (asset_b, asset_a, reserve_b, reserve_a)
        };
        Self {
            owner,
            asset_lo,
            asset_hi,
            reserve_lo,
            reserve_hi,
            fee_ppm: checked_pool_fee(fee_ppm),
        }
        .save();
    }

    /// Store the virtual reserves a path moved this pool to. The path's
    /// pricing ([`crate::pricing`]) computed them.
    pub(crate) fn save_reserves(mut self, reserve_lo: u64, reserve_hi: u64) {
        self.reserve_lo = Quantity::new(reserve_lo);
        self.reserve_hi = Quantity::new(reserve_hi);
        self.save();
    }
}
