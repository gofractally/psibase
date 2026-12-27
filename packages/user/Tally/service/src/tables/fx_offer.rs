use psibase::{services::token_types::Quantity, AccountNumber, TimePointSec};

use super::{
    apply_rate, emit_pair_activity, expires_live, ActivityKind, Connection, FxBound, FxExecution,
    FxSide, Row,
};
use crate::tables::tables::{Asset, FxOffer, Pair, TallyRelay};

impl FxOffer {
    pub fn get(
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        poster_is_creditor: bool,
    ) -> Option<Self> {
        Self::by_pk(&(poster, from_asset, to_asset, poster_is_creditor))
    }

    pub fn get_assert(
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        poster_is_creditor: bool,
    ) -> Self {
        Self::get(poster, from_asset, to_asset, poster_is_creditor).expect("FxOffer not found")
    }

    /// The creditor-side row that prices a path payment. A rebook-only row
    /// is not a rate for strangers, so it does not count.
    pub fn get_path(poster: AccountNumber, from_asset: u16, to_asset: u16) -> Option<Self> {
        Self::get(poster, from_asset, to_asset, true).filter(|row| !row.rebook_only)
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    pub(crate) fn assert_live(&self) {
        assert!(self.is_live(), "fx offer expired");
    }

    /// Poster posts one side of a from→to offer.
    pub fn upsert(
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        poster_is_creditor: bool,
        fee_fixed: Quantity,
        fx_rate: u64,
        remaining: Quantity,
        expires_at: TimePointSec,
        rebook_only: bool,
    ) {
        assert!(
            from_asset != to_asset,
            "currency convert requires different assets"
        );
        Asset::get_assert(from_asset);
        Asset::get_assert(to_asset);
        assert!(fx_rate > 0, "fx_rate must be positive");
        assert!(remaining.value > 0, "fx offer remaining must be positive");
        // The creditor side prices payments, unless it is rebook-only. A pool
        // does too, and covers both directions, so the two cannot be posted
        // together.
        assert!(
            !poster_is_creditor
                || rebook_only
                || TallyRelay::get(poster, from_asset, to_asset).is_none(),
            "you have a pool for this pair; remove it before posting an FX order"
        );
        Self {
            poster,
            from_asset,
            to_asset,
            poster_is_creditor,
            fee_fixed,
            fx_rate,
            remaining,
            expires_at,
            rebook_only,
        }
        .save();
    }

    /// Spend from-asset budget. A later post replaces whatever is left.
    /// The last unit deletes the row: an empty order is not a trade.
    pub(crate) fn spend(&mut self, amount: Quantity) {
        self.assert_live();
        self.remaining = super::helpers::spend_budget(
            self.remaining,
            amount,
            "fx offer amount exceeds remaining",
        );
        if self.remaining.value == 0 {
            self.erase();
        } else {
            self.save();
        }
    }

    /// Price and bound the whole fill before moving either claim. A split buy
    /// pays the fixed fee on each slice, just as two separate fills would.
    pub fn take(
        taker: AccountNumber,
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        execution: FxExecution,
        amount_from: Quantity,
        bound: FxBound,
    ) {
        assert!(taker != poster, "cannot take an order with self");
        assert!(amount_from.value > 0, "trade amount must be positive");
        let (_, taker_owes, poster_owes) = Pair::snapshot(poster, taker, from_asset);
        let buy = match execution {
            FxExecution::RebookOnly(()) => {
                assert!(
                    taker_owes.value > 0 || poster_owes.value > 0,
                    "nothing to convert in from_asset"
                );
                taker_owes.value > 0
            }
            FxExecution::TakeOrder(side) => side == FxSide::Buy(()),
        };
        let mut offer = Self::get_assert(poster, from_asset, to_asset, buy);
        let owed = if buy { taker_owes } else { poster_owes };
        let rebook = amount_from.min(owed);
        let open = if execution == FxExecution::TakeOrder(FxSide::Buy(())) {
            if offer.rebook_only {
                assert!(owed.value > 0, "nothing to convert in from_asset");
                assert!(
                    amount_from <= owed,
                    "this offer only settles what you owe: amount exceeds your debt"
                );
            }
            amount_from - rebook
        } else {
            assert!(rebook.value > 0, "nothing to convert in from_asset");
            Quantity::new(0)
        };

        let rebook_to = if rebook.value == 0 {
            Quantity::new(0)
        } else if buy {
            // The taker owes this slice: add the fee and round debt up.
            rebook
                .value
                .checked_add(offer.fee_fixed.value)
                .and_then(|gross| crate::math::try_apply_rate_up(gross, offer.fx_rate))
                .map(Quantity::new)
                .expect("rate conversion failed")
        } else {
            apply_rate(rebook, offer.fee_fixed, offer.fx_rate)
        };
        let open_to = if open.value > 0 {
            apply_rate(open, offer.fee_fixed, offer.fx_rate)
        } else {
            Quantity::new(0)
        };
        if buy {
            bound.check(open_to, rebook_to);
        } else {
            bound.check(rebook_to, Quantity::new(0));
        }
        offer.spend(rebook + open);

        if rebook.value > 0 {
            let (creditor, debtor) = if buy {
                (poster, taker)
            } else {
                (taker, poster)
            };
            Pair::reduce(creditor, debtor, from_asset, rebook);
            Pair::credit(creditor, debtor, to_asset, rebook_to);
            emit_pair_activity(
                debtor,
                creditor,
                debtor,
                from_asset,
                ActivityKind::Convert,
                rebook,
                rebook_to,
                to_asset,
                0,
                "",
            );
        }
        if open.value > 0 {
            // The rebook may have changed both lines' unwind capacity.
            Connection::get_live(poster, taker, from_asset).book(open);
            Connection::get_live(taker, poster, to_asset).book(open_to);
            emit_pair_activity(
                taker,
                taker,
                poster,
                from_asset,
                ActivityKind::Take,
                open,
                open_to,
                to_asset,
                0,
                "",
            );
        }
    }
}

impl FxBound {
    fn check(self, receipt: Quantity, debt: Quantity) {
        let met = match self {
            Self::MinReceive(min) => receipt
                .value
                .checked_sub(debt.value)
                .is_some_and(|net| net >= min.value),
            // A cap cannot authorize a receipt-only fill if the old debt disappeared.
            Self::MaxDebt(max) => {
                debt.value > 0 && debt.value.saturating_sub(receipt.value) <= max.value
            }
        };
        assert!(met, "FX bound not met");
    }
}
