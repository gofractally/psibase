use psibase::{services::tokens::Quantity, AccountNumber, Table, TimePointSec};

use super::{apply_rate, emit_pair_activity, expires_live, ActivityKind, Connection};
use crate::tables::tables::{Asset, FavorRelay, FxOffer, FxOfferTab, Pair};

impl FxOffer {
    fn save(&self) {
        FxOfferTab::read_write().put(self).unwrap();
    }

    pub fn get(
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        poster_is_creditor: bool,
    ) -> Option<Self> {
        FxOfferTab::read()
            .get_index_pk()
            .get(&(poster, from_asset, to_asset, poster_is_creditor))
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

    pub fn get_path_assert(poster: AccountNumber, from_asset: u16, to_asset: u16) -> Self {
        Self::get_path(poster, from_asset, to_asset).expect("FxOffer not found")
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    pub(crate) fn assert_live(&self) {
        assert!(self.is_live(), "fx offer expired");
    }

    /// Path sizing. Fee is subtracted: the middle man owes less onward than
    /// they are owed on the incoming hop. Creditor-side rows only.
    pub fn apply(&self, amount_from: Quantity) -> Quantity {
        self.assert_live();
        assert!(
            self.poster_is_creditor && !self.rebook_only,
            "path fx requires the creditor-side offer"
        );
        apply_rate(amount_from, self.fee_fixed, self.fx_rate)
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
                || FavorRelay::get(poster, from_asset, to_asset).is_none(),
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
            self.remove();
        } else {
            self.save();
        }
    }

    pub fn remove(&self) {
        FxOfferTab::read_write().erase(&(
            self.poster,
            self.from_asset,
            self.to_asset,
            self.poster_is_creditor,
        ));
    }

    /// Take `poster`'s quote for the leftover from-asset debt with `taker`.
    /// Loads only the side that matches that debt. A quote for the other
    /// side does not apply. Missing quote does not net a one-way book.
    pub fn take(
        taker: AccountNumber,
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        amount_from: Quantity,
        min_to: Quantity,
    ) -> Quantity {
        assert!(taker != poster, "cannot convert with self");
        assert!(amount_from.value > 0, "convert amount must be positive");
        // Only one direction is ever owed between two accounts.
        let conn = Connection::leftover(taker, poster, from_asset)
            .expect("nothing to convert in from_asset");
        let mut offer = Self::get_assert(poster, from_asset, to_asset, conn.creditor == poster);
        // The taker owes the from-asset, so the to-asset is new debt booked
        // with no line check. Zero is no cap there, so refuse it.
        assert!(
            conn.creditor != poster || min_to.value > 0,
            "min_to must cap the new debt (zero would leave it uncapped)"
        );
        offer.convert(taker, poster, amount_from, min_to)
    }

    /// Rebook leftover `from_asset` between the two parties into
    /// `to_asset`. The row's side must match the leftover debt. The new
    /// claim nets against any `to_asset` claim the other way.
    pub fn convert(
        &mut self,
        party_a: AccountNumber,
        party_b: AccountNumber,
        amount_from: Quantity,
        min_to: Quantity,
    ) -> Quantity {
        self.assert_live();
        assert!(amount_from.value > 0, "convert amount must be positive");
        assert!(
            self.poster == party_a || self.poster == party_b,
            "FX offer poster must be a party to the pair"
        );
        assert!(party_a != party_b, "creditor must differ from debtor");

        let conn = Connection::leftover(party_a, party_b, self.from_asset)
            .expect("nothing to convert in from_asset");
        assert!(
            (conn.creditor == self.poster) == self.poster_is_creditor,
            "fx offer is for the other debt direction"
        );
        let take = amount_from.value.min(conn.forward().value);
        assert!(take > 0, "nothing to convert in from_asset");
        self.spend(Quantity::new(take));
        let creditor = conn.creditor;
        let debtor = conn.debtor;
        let to_qty = conn.rebook(
            Quantity::new(take),
            min_to,
            self.to_asset,
            self.fee_fixed,
            self.fx_rate,
            self.poster_is_creditor,
        );
        // Actor is the debtor of the new claim, same as a take's actor is
        // the one who owes the from-asset. The feed uses that to say which
        // way the rebooked debt faces.
        emit_pair_activity(
            debtor,
            creditor,
            debtor,
            self.from_asset,
            ActivityKind::Convert,
            Quantity::new(take),
            to_qty,
            self.to_asset,
            0,
            "",
        );
        to_qty
    }

    /// Take the clicked from→to order. `poster_is_creditor` is that row.
    ///
    /// A buy rebooks from-asset the taker still owes the poster, then opens
    /// both legs for the rest of the click. A rebook-only buy refuses any click
    /// larger than that debt, so it never opens a book. A reverse claim (the poster
    /// already owes the taker) is not that order: the two legs open, and
    /// [`Connection::book`] nets it as unwind. A sell only rebooks
    /// from-asset the poster owes the taker. It does not open a book.
    /// Lines are capacity only.
    ///
    /// `to_bound` is the taker's to-asset net for this call: receipt minus
    /// debt. It is checked and dropped. Positive floors a receipt, negative
    /// caps a debt, and zero rejects finishing in debt. A fresh buy only
    /// receives, so a debt cap fails. A sell receives, so zero and a debt
    /// cap both pass.
    pub fn take_order(
        taker: AccountNumber,
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        poster_is_creditor: bool,
        amount_from: Quantity,
        to_bound: i64,
    ) {
        assert!(taker != poster, "cannot take an order with self");
        assert!(amount_from.value > 0, "trade amount must be positive");
        let order = Self::get_assert(poster, from_asset, to_asset, poster_is_creditor);
        let taker_owes = Pair::exposure(poster, taker, from_asset);
        let poster_owes = Pair::exposure(taker, poster, from_asset);
        if order.rebook_only && poster_is_creditor {
            assert!(taker_owes.value > 0, "nothing to convert in from_asset");
            assert!(
                amount_from <= taker_owes,
                "this offer only settles what you owe: amount exceeds your debt"
            );
        }
        if poster_is_creditor && taker_owes.value > 0 && taker_owes < amount_from {
            Self::take_buy_split(
                taker,
                poster,
                from_asset,
                to_asset,
                amount_from,
                taker_owes,
                to_bound,
            );
            return;
        }
        if poster_is_creditor && taker_owes.value > 0 {
            let mut offer = Self::get_assert(poster, from_asset, to_asset, true);
            let debt = Connection::get_live(poster, taker, from_asset).priced(
                amount_from,
                offer.fee_fixed,
                offer.fx_rate,
                true,
            );
            // The whole click is new debt, so the net is negative.
            Self::assert_to_bound(-(debt.value as i128), to_bound);
            offer.convert(taker, poster, amount_from, Quantity::new(0));
            return;
        }
        if !poster_is_creditor {
            assert!(poster_owes.value > 0, "nothing to convert in from_asset");
            let mut offer = Self::get_assert(poster, from_asset, to_asset, false);
            let take = amount_from.value.min(poster_owes.value);
            let receipt = Connection::get_live(taker, poster, from_asset).priced(
                Quantity::new(take),
                offer.fee_fixed,
                offer.fx_rate,
                false,
            );
            Self::assert_to_bound(receipt.value as i128, to_bound);
            offer.convert(taker, poster, amount_from, Quantity::new(0));
            return;
        }

        Self::open_buy(taker, poster, from_asset, to_asset, amount_from, to_bound);
    }

    /// The taker's to-asset net must be at least the number on this call.
    fn assert_to_bound(net: i128, to_bound: i64) {
        assert!(net >= i128::from(to_bound), "trade output below min_to");
    }

    /// Rebook the from-asset already owed, then open both legs for the rest.
    ///
    /// Both slices are priced before either book moves, so a bound failure
    /// does not leave half a trade. The fee is charged on each slice, the
    /// same as two clicks. The inner calls pass a zero bound: the signed
    /// number is the net, and a cap written for the whole click must not
    /// reject the old bill once the new receipt covers it.
    fn take_buy_split(
        taker: AccountNumber,
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        amount_from: Quantity,
        owed: Quantity,
        to_bound: i64,
    ) {
        let open = amount_from - owed;
        let pol = Self::get_assert(poster, from_asset, to_asset, true);
        assert!(
            amount_from.value <= pol.remaining.value,
            "fx offer amount exceeds remaining"
        );
        let rebook_to = Connection::get_live(poster, taker, from_asset).priced(
            owed,
            pol.fee_fixed,
            pol.fx_rate,
            true,
        );
        let open_to = pol.apply(open);
        let net = open_to.value as i128 - rebook_to.value as i128;
        Self::assert_to_bound(net, to_bound);
        Self::get_assert(poster, from_asset, to_asset, true).convert(
            taker,
            poster,
            owed,
            Quantity::new(0),
        );
        Self::open_buy(taker, poster, from_asset, to_asset, open, 0);
    }

    /// Open both legs of a buy. The taker receives the to-asset. A debt cap
    /// was signed for the other side, so it fails here. Zero passes.
    fn open_buy(
        taker: AccountNumber,
        poster: AccountNumber,
        from_asset: u16,
        to_asset: u16,
        amount_from: Quantity,
        to_bound: i64,
    ) {
        assert!(to_bound >= 0, "trade output below min_to");
        let mut pol = Self::get_assert(poster, from_asset, to_asset, true);
        let to_qty = pol.apply(amount_from);
        Self::assert_to_bound(i128::from(to_qty.value), to_bound);
        pol.spend(amount_from);
        Connection::get_live(poster, taker, from_asset).book(amount_from);
        Connection::get_live(taker, poster, to_asset).book(to_qty);
        emit_pair_activity(
            taker,
            taker,
            poster,
            from_asset,
            ActivityKind::Take,
            amount_from,
            to_qty,
            to_asset,
            0,
            "",
        );
    }
}
