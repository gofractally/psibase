use psibase::{services::token_types::Quantity, AccountNumber, TimePointSec};

use super::{assert_account_exists, now, path_required_send, run_path, Connection, Row};
use crate::route::QuotedHop;
use crate::tables::tables::{Asset, InitRow, PayAuth};

impl PayAuth {
    pub fn get(id: u32) -> Option<Self> {
        Self::by_pk(&id)
    }

    pub fn get_assert(id: u32) -> Self {
        Self::get(id).unwrap_or_else(|| panic!("pay auth {id} not found"))
    }

    /// Payable when the period has started and its start is still before `ends_at`
    /// (`ends_at` 0 means no scheduled end).
    pub fn is_payable(&self, now: TimePointSec) -> bool {
        self.next_due.ticks() <= now.ticks()
            && (self.ends_at.ticks() == 0 || self.next_due.ticks() < self.ends_at.ticks())
    }

    pub fn create(
        payer: AccountNumber,
        payee: AccountNumber,
        asset_id: u16,
        amount: Quantity,
        max_spend: Quantity,
        period_seconds: u32,
        next_due: TimePointSec,
        ends_at: TimePointSec,
    ) -> u32 {
        assert!(payer != payee, "cannot pay auth to self");
        assert_account_exists(payee);
        assert!(amount.value > 0, "pay auth amount must be positive");
        assert!(
            max_spend.value >= amount.value,
            "pay auth max_spend below amount"
        );

        assert!(period_seconds > 0, "pay auth period must be positive");
        assert!(
            ends_at.ticks() == 0 || ends_at.ticks() > next_due.ticks(),
            "pay auth ends before it starts"
        );
        Asset::get_assert(asset_id);
        let id = InitRow::alloc_pay_auth_id();
        Self {
            id,
            payer,
            payee,
            asset_id,
            amount,
            max_spend,
            period_seconds,
            next_due,
            ends_at,
        }
        .save();
        id
    }

    /// Pay the oldest due period only. Several elapsed periods stay due.
    pub fn run(id: u32, hops: &[QuotedHop], sender: AccountNumber) {
        let mut row = Self::get_assert(id);
        assert!(
            sender == row.payer || sender == row.payee,
            "only the payer or payee can run a pay auth"
        );
        assert!(row.is_payable(now()), "pay auth has no due period");
        assert!(
            !hops.is_empty(),
            "pay auth path must include at least one hop"
        );
        let last = hops[hops.len() - 1];
        assert!(
            last.account == row.payee,
            "pay auth last hop must be the payee"
        );
        // The payer is drawn in the first hop's asset and the payee is paid in
        // the last hop's, which is where `max_spend` and `amount` apply. Hops
        // between may convert at other accounts' offers. Every hop is priced
        // at the quote, and a conversion does not change either end.
        assert!(
            hops[0].asset_id == row.asset_id && last.asset_id == row.asset_id,
            "pay auth route must start and end in the series asset"
        );
        // The payer's run is her own route: she sends what delivers `amount`,
        // fees included, up to `max_spend`. The payee's run is a route she did
        // not choose, so she sends exactly `amount` and the payee bears the
        // fees. Otherwise a payee could route through a high-fee account they
        // control and collect up to `max_spend`.
        let (send, min_return) = if sender == row.payer {
            let required = path_required_send(hops, row.amount);
            assert!(
                required.value <= row.max_spend.value,
                "pay auth send above max_spend"
            );
            (required, row.amount)
        } else {
            row.assert_first_hop_agreed(hops[0].account, row.amount);
            (row.amount, Quantity::new(1))
        };
        row.next_due = TimePointSec::from_ticks(row
            .next_due
            .ticks()
            .checked_add(i64::from(row.period_seconds))
            .expect("pay auth next_due overflow"));
        row.save();
        let memo = format!("pay-auth {}", row.id);
        run_path(row.payer, hops, send, min_return, 0, &memo);
    }

    /// Consent to the first hop of a payee-run series, which the payer did
    /// not pick. Anyone can extend a line to her unasked, so a line to her is
    /// not consent. This asks what a forwarder with `allow_unknown` off asks of
    /// its next hop: the first creditor is the payee she named, or she knows
    /// them (she lined them in any asset, even at 0), or the draw only
    /// unwinds a claim they owe her and creates no new debt.
    fn assert_first_hop_agreed(&self, first: AccountNumber, draw: Quantity) {
        if first == self.payee {
            return;
        }
        if Connection::get_live(first, self.payer, self.asset_id).new_draw(draw) == 0 {
            return;
        }
        assert!(
            Connection::knows(self.payer, first, self.asset_id),
            "payer does not know the first hop (she has no line to them in any asset)"
        );
    }

    /// Erase the row. Does not draw.
    ///
    /// `force_cancel` false throws when a period is payable, so a delete
    /// cannot drop a payment that is already due. A series past its
    /// scheduled end is not payable.
    pub fn cancel(id: u32, sender: AccountNumber, force_cancel: bool) {
        let row = Self::get_assert(id);
        assert!(
            sender == row.payer || sender == row.payee,
            "only the payer or payee can cancel a pay auth"
        );
        if !force_cancel && row.is_payable(now()) {
            panic!("pay auth has a due period");
        }
        row.erase();
    }
}
