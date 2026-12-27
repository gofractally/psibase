use psibase::{services::token_types::Quantity, AccountNumber};

use super::emit_path_draw;
use crate::tables::tables::{Line, Pair};

/// Directed pair in one asset: the creditor's line to the debtor (if any)
/// plus both claims. A snapshot of one [`Pair`] row, not a table.
///
/// A path hop is this object: `debtor` draws on `creditor`. The reverse
/// claim (creditor already owes debtor) is unwind capacity and does not
/// need a line. Sending 1000 against a 400 reverse claim is unwind 400 +
/// new_draw 600; after the write the debtor owes 600.
#[derive(Clone, Debug)]
pub struct Connection {
    pub creditor: AccountNumber,
    pub debtor: AccountNumber,
    pub asset_id: u16,
    line: Option<Line>,
    /// Debtor already owes creditor.
    forward: Quantity,
    /// Creditor already owes debtor (unwind).
    reverse: Quantity,
}

impl Connection {
    /// Snapshot line + live exposures.
    pub fn get_live(creditor: AccountNumber, debtor: AccountNumber, asset_id: u16) -> Self {
        let (line, forward, reverse) = Pair::snapshot(creditor, debtor, asset_id);
        Self {
            creditor,
            debtor,
            asset_id,
            line,
            forward,
            reverse,
        }
    }

    /// Read the draw from `debtor` to the other side without fetching the row again.
    pub fn from_pair(row: &Pair, debtor: AccountNumber) -> Self {
        let creditor = if debtor == row.low {
            row.high
        } else {
            assert_eq!(debtor, row.high, "debtor must be a party to the pair");
            row.low
        };
        let (line, forward, reverse) = row.snapshot_for(creditor);
        Self {
            creditor,
            debtor,
            asset_id: row.asset_id,
            line,
            forward,
            reverse,
        }
    }

    pub fn line(&self) -> Option<&Line> {
        self.line.as_ref()
    }

    pub fn forward(&self) -> Quantity {
        self.forward
    }

    pub fn reverse(&self) -> Quantity {
        self.reverse
    }

    pub fn line_headroom(&self) -> u64 {
        let Some(line) = &self.line else {
            return 0;
        };
        let vs_limit = line.limit.value.saturating_sub(self.forward.value);
        if line.deplete_on_debit {
            vs_limit.min(line.remaining.value)
        } else {
            vs_limit
        }
    }

    /// Reverse claim plus unused line headroom.
    pub fn capacity(&self) -> u64 {
        self.reverse.value.saturating_add(self.line_headroom())
    }

    /// Slice of `amount` that is new line capacity (not unwind).
    pub fn new_draw(&self, amount: Quantity) -> u64 {
        amount.value.saturating_sub(self.reverse.value)
    }

    /// Consent for `them` to become a new creditor of `who`.
    ///
    /// True if `who` lined `them` in any asset (0-limit is enough). Only `who`
    /// can post a line, so it is `who`'s own word. The hop still needs
    /// `them`'s own line to `who` in the hop's asset for capacity.
    ///
    /// A debt is not consent, in either direction. `them` can make themselves
    /// owe `who` with `deposit`. `them` can also make `who` owe them, by
    /// taking one of `who`'s standing offers: selling into a token pool, a
    /// cash-in quote, or a buy-claim offer. A hop that only unwinds what
    /// `them` already owes `who` is allowed separately (`new_draw == 0`).
    /// `asset_id` is kept so callers name the hop they are checking.
    pub fn knows(who: AccountNumber, them: AccountNumber, _asset_id: u16) -> bool {
        Pair::has_line_in_any_asset(who, them)
    }

    /// Book a deposit: this creditor is owed `amount` by this debtor. No
    /// line required. Returns what the reverse claim absorbed.
    pub fn deposit(self, amount: Quantity) -> Quantity {
        assert!(amount.value > 0, "deposit amount must be positive");
        Pair::credit(self.creditor, self.debtor, self.asset_id, amount)
    }

    /// Book `amount` on this directed pair for a trade.
    ///
    /// Same capacity rules as a path draw. Does not emit a path hop: the
    /// caller records the trade.
    pub fn book(self, amount: Quantity) {
        assert!(amount.value > 0, "trade amount must be positive");
        assert!(
            amount.value <= self.capacity(),
            "insufficient path capacity (line + reverse claim)"
        );
        let new_draw = self.new_draw(amount);
        Pair::apply(self.creditor, self.debtor, self.asset_id, amount, new_draw);
    }

    /// Buyer (this creditor) taking `amount` of `seller`'s claim on this
    /// debtor. New exposure needs a buyer line and is capped like
    /// [`Self::draw`] (`capacity` = reverse + headroom). Remaining is consumed
    /// only on [`Self::new_draw`]. A take that only unwinds a reverse claim
    /// needs no line.
    pub fn accept_claim(self, seller: AccountNumber, amount: Quantity) {
        assert!(amount.value > 0, "claim transfer amount must be positive");
        assert!(seller != self.creditor, "cannot transfer claims to self");
        let new_draw = self.new_draw(amount);
        if new_draw > 0 {
            assert!(self.line.is_some(), "buyer has no credit line to debtor");
            assert!(
                amount.value <= self.capacity(),
                "buyer credit line capacity insufficient for claim"
            );
        }
        assert!(
            Pair::exposure(seller, self.debtor, self.asset_id).value >= amount.value,
            "insufficient claim exposure to transfer"
        );
        Pair::reduce(seller, self.debtor, self.asset_id, amount);
        Pair::apply(self.creditor, self.debtor, self.asset_id, amount, new_draw);
    }

    /// Unwind reverse claim, then new line capacity. Remaining is
    /// consumed only for [`Self::new_draw`]. Returns amount netted.
    pub(crate) fn apply_draw(self, amount: Quantity) -> Quantity {
        assert!(amount.value > 0, "path debit amount must be positive");
        assert!(
            amount.value <= self.capacity(),
            "insufficient path capacity (line + reverse claim)"
        );
        let new_draw = self.new_draw(amount);
        Pair::apply(self.creditor, self.debtor, self.asset_id, amount, new_draw)
    }

    /// Draw for `path_pay`. `payer` started the path. Return only credit
    /// created after offsetting the reverse claim.
    pub fn draw(self, amount: Quantity, payer: AccountNumber) -> u64 {
        let creditor = self.creditor;
        let debtor = self.debtor;
        let asset_id = self.asset_id;
        let netted = self.apply_draw(amount);
        emit_path_draw(payer, creditor, debtor, asset_id, amount, netted);
        amount.value - netted.value
    }
}
