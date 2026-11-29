use psibase::{
    services::tokens::{Quantity, Wrapper as Tokens},
    AccountNumber, ServiceWrapper, Table, TimePointSec,
};

use super::vault::{debit_into_vault, pay_from_vault, CASH_IN_MEMO, CASH_QUOTE_MEMO};
use super::{apply_rate, emit_pair_activity, expires_live, ActivityKind, Connection};
use crate::tables::tables::{Asset, CashQuote, CashQuoteTab};

impl CashQuote {
    fn save(&self) {
        CashQuoteTab::read_write().put(self).unwrap();
    }

    fn get(poster: AccountNumber, asset_id: u16, token_id: u32, is_out: bool) -> Option<Self> {
        CashQuoteTab::read()
            .get_index_pk()
            .get(&(poster, asset_id, token_id, is_out))
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    fn assert_live(&self) {
        assert!(self.is_live(), "cash quote expired");
    }

    pub fn get_assert(poster: AccountNumber, asset_id: u16, token_id: u32, is_out: bool) -> Self {
        Self::get(poster, asset_id, token_id, is_out).expect("cash quote not found")
    }

    /// Exact row, and it must still be live. For takes (`cash_in` / `cash_out`).
    pub fn get_live(poster: AccountNumber, asset_id: u16, token_id: u32, is_out: bool) -> Self {
        let q = Self::get_assert(poster, asset_id, token_id, is_out);
        q.assert_live();
        q
    }

    /// Post or replace a quote. `fund_tokens` is added to the poster's vault
    /// from the credit they gave Favor, and only an out quote (one that pays
    /// tokens) has a use for it. Zero adds none.
    pub fn upsert(
        poster: AccountNumber,
        asset_id: u16,
        token_id: u32,
        is_out: bool,
        fee_fixed: Quantity,
        fx_rate: u64,
        remaining: Quantity,
        expires_at: TimePointSec,
        fund_tokens: Quantity,
    ) {
        Asset::get_assert(asset_id);
        Tokens::call().getToken(token_id);
        assert!(fx_rate > 0, "fx_rate must be positive");
        assert!(remaining.value > 0, "cash-quote remaining must be positive");
        if fund_tokens.value > 0 {
            assert!(
                is_out,
                "only a quote that pays out tokens takes a vault deposit"
            );
            debit_into_vault(poster, poster, token_id, fund_tokens, CASH_QUOTE_MEMO);
        }
        Self {
            poster,
            asset_id,
            token_id,
            is_out,
            fee_fixed,
            fx_rate,
            remaining,
            expires_at,
        }
        .save();
    }

    pub fn remove(&self) {
        CashQuoteTab::read_write().erase(&(self.poster, self.asset_id, self.token_id, self.is_out));
    }

    pub fn apply(&self, amount_from: Quantity) -> Quantity {
        self.assert_live();
        apply_rate(amount_from, self.fee_fixed, self.fx_rate)
    }

    fn spend(&mut self, amount: Quantity) {
        self.remaining = super::helpers::spend_budget(
            self.remaining,
            amount,
            "cash amount exceeds quote remaining",
        );
        self.save();
    }

    /// Taker draws `amount_favor` on poster; receives tokens. `min_tokens` is
    /// the cash-out floor. Tokens come from `{poster}/{token_id}` on Favor.
    pub fn cash_out(&mut self, taker: AccountNumber, amount_favor: Quantity, min_tokens: Quantity) {
        assert!(self.is_out, "cash quote is not out");
        assert!(taker != self.poster, "cannot cash_out with self");
        assert!(amount_favor.value > 0, "cash_out amount must be positive");
        self.spend(amount_favor);
        let tokens = self.apply(amount_favor);
        assert!(
            tokens.value >= min_tokens.value,
            "cash_out tokens below min_tokens"
        );
        let creditor = self.poster;
        let debtor = taker;
        let asset_id = self.asset_id;
        let netted = Connection::get_live(creditor, debtor, asset_id).apply_draw(amount_favor);
        pay_from_vault(creditor, taker, self.token_id, tokens, "cash_out");
        emit_pair_activity(
            taker,
            creditor,
            debtor,
            asset_id,
            ActivityKind::CashOut,
            amount_favor,
            netted,
            asset_id,
            0,
            "",
        );
    }

    /// Taker sends `amount_tokens` into the poster's vault, straight from the
    /// credit they gave Favor (`tokens.credit` first), and books a deposit
    /// onto the poster. The taker needs no vault of their own.
    pub fn cash_in(&mut self, taker: AccountNumber, amount_tokens: Quantity, min_favor: Quantity) {
        assert!(!self.is_out, "cash quote is not in");
        assert!(taker != self.poster, "cannot cash_in with self");
        assert!(amount_tokens.value > 0, "cash_in amount must be positive");
        self.spend(amount_tokens);
        let favor_amt = self.apply(amount_tokens);
        assert!(
            favor_amt.value >= min_favor.value,
            "{}",
            &format!(
                "cash_in Favor {} below min_favor of {}",
                favor_amt.value, min_favor.value
            )
        );
        debit_into_vault(
            taker,
            self.poster,
            self.token_id,
            amount_tokens,
            CASH_IN_MEMO,
        );
        let netted = Connection::get_live(taker, self.poster, self.asset_id).deposit(favor_amt);
        emit_pair_activity(
            taker,
            taker,
            self.poster,
            self.asset_id,
            ActivityKind::CashIn,
            favor_amt,
            netted,
            self.asset_id,
            0,
            "",
        );
    }
}
