use psibase::{services::tokens::Quantity, AccountNumber, Table, TimePointSec};

use super::{
    apply_spread, assert_account_exists, emit_pair_activity, expires_live, live_specific_or_global,
    ActivityKind, Connection, GLOBAL,
};
use crate::math::PPM_SCALE;
use crate::tables::tables::{Asset, ClaimOffer, ClaimOfferTab};

impl ClaimOffer {
    pub const GLOBAL: AccountNumber = GLOBAL;
    pub const BUY: u8 = 1;
    pub const SELL: u8 = 2;

    fn save(&self) {
        ClaimOfferTab::read_write().put(self).unwrap();
    }

    fn get(poster: AccountNumber, debtor: AccountNumber, asset_id: u16, side: u8) -> Option<Self> {
        ClaimOfferTab::read()
            .get_index_pk()
            .get(&(poster, debtor, asset_id, side))
    }

    pub fn get_assert(
        poster: AccountNumber,
        debtor: AccountNumber,
        asset_id: u16,
        side: u8,
    ) -> Self {
        Self::assert_side(side);
        Self::get(poster, debtor, asset_id, side).unwrap_or_else(|| panic!("claim offer not found"))
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    pub fn is_sell(&self) -> bool {
        self.side == Self::SELL
    }

    /// Live specific offer, else live global, same `side`.
    pub fn get_live(poster: AccountNumber, debtor: AccountNumber, asset_id: u16, side: u8) -> Self {
        Self::assert_side(side);
        let specific = Self::get(poster, debtor, asset_id, side);
        let global = if debtor == GLOBAL {
            None
        } else {
            Self::get(poster, GLOBAL, asset_id, side)
        };
        live_specific_or_global(
            specific,
            global,
            Self::is_live,
            "ClaimOffer not found (no live specific or global offer on this side)",
        )
    }

    pub fn is_global(&self) -> bool {
        self.debtor == Self::GLOBAL
    }

    fn assert_side(side: u8) {
        assert!(
            side == Self::BUY || side == Self::SELL,
            "claim offer side must be buy (1) or sell (2)"
        );
    }

    pub fn upsert(
        poster: AccountNumber,
        debtor: AccountNumber,
        asset_id: u16,
        side: u8,
        fee_fixed: Quantity,
        fee_percent: i32,
        remaining: Quantity,
        expires_at: TimePointSec,
    ) {
        Self::assert_side(side);
        Asset::get_assert(asset_id);
        if debtor != Self::GLOBAL {
            assert_account_exists(debtor);
        }
        let scale = PPM_SCALE as i64;
        assert!(
            (fee_percent as i64) > -scale && (fee_percent as i64) < scale,
            "claim-offer spread must be between -100% and 100%"
        );
        assert!(
            remaining.value > 0,
            "claim-offer remaining must be positive"
        );
        Self {
            poster,
            debtor,
            asset_id,
            side,
            fee_fixed,
            fee_percent,
            remaining,
            expires_at,
        }
        .save();
    }

    pub fn remove(&self) {
        ClaimOfferTab::read_write().erase(&(self.poster, self.debtor, self.asset_id, self.side));
    }

    /// Seller proceeds. Buy posts use the raw spread (positive haircuts
    /// the seller). Sell posts flip the sign so **positive is the
    /// poster's profit** (`+10_000` = 1% over face).
    pub fn apply_fees(&self, amount_in: Quantity) -> Quantity {
        let spread = if self.is_sell() {
            self.fee_percent.checked_neg().expect("sell spread negate")
        } else {
            self.fee_percent
        };
        apply_spread(amount_in, self.fee_fixed, spread)
    }

    fn spend(&mut self, amount: Quantity) {
        self.remaining = super::helpers::spend_budget(
            self.remaining,
            amount,
            "claim amount exceeds offer remaining",
        );
        self.save();
    }

    /// Move `amount` of the seller's claim on `debtor` to `buyer`.
    ///
    /// A buy offer (`sell_claim`) pays the seller with a 0% deposit: the
    /// seller is signing and accepts the buyer's IOU. A sell offer
    /// (`buy_claim`) pays with a 0% draw on the seller's line to the buyer.
    /// Capacity is the reverse claim plus line headroom. The ask alone does
    /// not take an unbacked IOU, including when the claim transfer itself
    /// is only an unwind.
    pub fn execute(
        &mut self,
        actor: AccountNumber,
        seller: AccountNumber,
        buyer: AccountNumber,
        debtor: AccountNumber,
        amount: Quantity,
        bound: Quantity,
        kind: ActivityKind,
    ) {
        assert!(seller != buyer, "cannot transfer claim to self");
        assert!(seller != debtor, "cannot transfer claim on self as debtor");
        assert!(buyer != debtor, "buyer cannot be the debtor");
        assert!(amount.value > 0, "claim transfer amount must be positive");
        // Price before any book moves. A replaced offer is the only rate the
        // chain sees, so the taker's signed bound is what stops a worse one.
        // Zero is no bound: existing takes can pass it. A positive bound is a
        // floor on sell proceeds and a cap on buy cost.
        let proceeds = self.apply_fees(amount);
        if bound.value > 0 {
            if self.is_sell() {
                assert!(proceeds.value <= bound.value, "claim cost above max_cost");
            } else {
                assert!(
                    proceeds.value >= bound.value,
                    "claim proceeds below min_proceeds"
                );
            }
        }
        self.spend(amount);

        let take = Connection::get_live(buyer, debtor, self.asset_id);
        if take.new_draw(amount) > 0 {
            assert!(
                Connection::knows(debtor, buyer, self.asset_id),
                "debtor does not know buyer (no credit line to them in any asset, and no debt to them in this one)"
            );
        }
        take.accept_claim(seller, amount);
        let pay = Connection::get_live(seller, buyer, self.asset_id);
        if self.is_sell() {
            pay.book(proceeds);
        } else {
            pay.deposit(proceeds);
        }

        // Memo is the debtor so the buyer's feed can name whose debt moved.
        // Actor is the taker: seller on sell_claim, buyer on buy_claim.
        emit_pair_activity(
            actor,
            seller,
            buyer,
            self.asset_id,
            kind,
            amount,
            proceeds,
            self.asset_id,
            0,
            &debtor.to_string(),
        );
    }
}
