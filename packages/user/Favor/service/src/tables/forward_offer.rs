use psibase::{services::tokens::Quantity, AccountNumber, Table, TimePointSec};

use super::{
    apply_hop_fee, assert_account_exists, expires_live, live_specific_or_global, Connection, GLOBAL,
};
use crate::math::PPM_SCALE;
use crate::tables::tables::{Asset, ForwardOffer, ForwardOfferTab};

impl ForwardOffer {
    pub const GLOBAL: AccountNumber = GLOBAL;

    fn save(&self) {
        ForwardOfferTab::read_write().put(self).unwrap();
    }

    pub(crate) fn get(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
    ) -> Option<Self> {
        ForwardOfferTab::read()
            .get_index_pk()
            .get(&(poster, next_hop, asset_id))
    }

    pub fn get_assert(poster: AccountNumber, next_hop: AccountNumber, asset_id: u16) -> Self {
        Self::get(poster, next_hop, asset_id).unwrap_or_else(|| panic!("forward offer not found"))
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    fn assert_live(&self) {
        assert!(self.is_live(), "forward offer expired");
    }

    /// Closed: poster lined `next_creditor` in any asset (0-limit is enough)
    /// or already owes them in this one. Pure unwind (`new_draw == 0`) does
    /// not need that.
    fn assert_known(&self, next_creditor: AccountNumber, new_draw: u64) {
        if self.allow_unknown || new_draw == 0 {
            return;
        }
        assert!(
            Connection::knows(self.poster, next_creditor, self.asset_id),
            "unknown counterparty (no credit line to them in any asset, and no debt to them in this one; set allow_unknown or post a 0-limit line)"
        );
    }

    /// Live specific offer, else live global. Panics if neither is live.
    pub fn get_live(poster: AccountNumber, next_hop: AccountNumber, asset_id: u16) -> Self {
        let specific = Self::get(poster, next_hop, asset_id);
        let global = if next_hop == GLOBAL {
            None
        } else {
            Self::get(poster, GLOBAL, asset_id)
        };
        live_specific_or_global(
            specific,
            global,
            Self::is_live,
            "ForwardOffer not found (no specific or global forward for this asset)",
        )
    }

    /// [`Self::get_live`] without the panic, at an explicit time. Tests use it
    /// to price a path that may be broken. A test process cannot call another
    /// service for the block time, so the caller supplies `now`.
    #[cfg(test)]
    pub(crate) fn find_live(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
        now: i64,
    ) -> Option<Self> {
        let live = |o: &Self| o.expires_at.seconds == 0 || now <= o.expires_at.seconds;
        let specific = Self::get(poster, next_hop, asset_id).filter(live);
        if specific.is_some() || next_hop == GLOBAL {
            return specific;
        }
        Self::get(poster, GLOBAL, asset_id).filter(live)
    }

    pub fn is_global(&self) -> bool {
        self.next_hop == Self::GLOBAL
    }

    pub fn upsert(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
        fee_fixed: Quantity,
        fee_percent: u32,
        expires_at: TimePointSec,
        allow_unknown: bool,
    ) {
        assert!(fee_percent < PPM_SCALE, "fee must be under 100%");
        Asset::get_assert(asset_id);
        if next_hop != Self::GLOBAL {
            assert_account_exists(next_hop);
        }
        Self {
            poster,
            next_hop,
            asset_id,
            fee_fixed,
            fee_percent,
            expires_at,
            allow_unknown,
        }
        .save();
    }

    pub fn set_allow_unknown(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
        allow_unknown: bool,
    ) {
        let mut row = Self::get_assert(poster, next_hop, asset_id);
        row.allow_unknown = allow_unknown;
        row.save();
    }

    pub fn remove(&self) {
        ForwardOfferTab::read_write().erase(&(self.poster, self.next_hop, self.asset_id));
    }

    pub fn apply_fees(&self, amount_in: Quantity) -> Quantity {
        apply_hop_fee(amount_in, self.fee_fixed, self.fee_percent)
    }

    /// Fee then debit next hop's line to poster.
    pub fn path_draw(
        &self,
        next_creditor: AccountNumber,
        amount_in: Quantity,
        payer: AccountNumber,
    ) -> Quantity {
        self.assert_live();
        let creditor = if self.is_global() {
            next_creditor
        } else {
            assert!(
                next_creditor == self.next_hop,
                "forward offer next hop mismatch"
            );
            self.next_hop
        };
        let conn = Connection::get_live(creditor, self.poster, self.asset_id);
        let draw = self.apply_fees(amount_in);
        let new_draw = conn.new_draw(draw);
        self.assert_known(creditor, new_draw);
        conn.draw(draw, payer);
        draw
    }
}
