use psibase::{
    services::tokens::{Quantity, Wrapper as Tokens},
    AccountNumber, Memo, ServiceWrapper, Table, TimePointSec,
};

use super::{apply_rate, cash_sub, emit_pair_activity, expires_live, Connection};
use crate::tables::tables::{Asset, CashQuote, CashQuoteTab, VaultToken, VaultTokenTab};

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

    pub fn upsert(
        poster: AccountNumber,
        asset_id: u16,
        token_id: u32,
        is_out: bool,
        fee_fixed: Quantity,
        fx_rate: u64,
        remaining: Quantity,
        expires_at: TimePointSec,
    ) {
        Asset::get_assert(asset_id);
        Tokens::call().getToken(token_id);
        assert!(fx_rate > 0, "fx_rate must be positive");
        assert!(remaining.value > 0, "cash-quote remaining must be positive");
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

    fn token_memo(kind: &str) -> Memo {
        kind.to_string().try_into().expect("cash memo")
    }

    /// Pull `amount` tokens from shared(`from`, Favor) into Favor primary.
    fn tokens_debit(from: AccountNumber, token_id: u32, amount: Quantity, memo: &str) {
        Tokens::call().debit(token_id, from, amount, Self::token_memo(memo));
    }

    fn to_sub(poster: AccountNumber, token_id: u32, amount: Quantity) {
        Tokens::call().toSub(token_id, cash_sub(poster, token_id), amount);
        // Every credit to a vault comes through here, so the index stays whole.
        VaultTokenTab::read_write()
            .put(&VaultToken { poster, token_id })
            .unwrap();
    }

    /// Tokens in `poster`'s cash vault. Zero when there is none.
    pub fn vault_balance(poster: AccountNumber, token_id: u32) -> Quantity {
        Tokens::call()
            .getSubBal(token_id, cash_sub(poster, token_id))
            .unwrap_or_else(|| Quantity::new(0))
    }

    fn from_sub(poster: AccountNumber, token_id: u32, amount: Quantity) {
        Tokens::call().fromSub(token_id, cash_sub(poster, token_id), amount);
    }

    /// Shared(`from`, Favor) → `sub` on Favor.
    pub(crate) fn debit_into_named(
        from: AccountNumber,
        token_id: u32,
        sub: String,
        amount: Quantity,
        memo: &str,
    ) {
        Self::tokens_debit(from, token_id, amount, memo);
        Tokens::call().toSub(token_id, sub, amount);
    }

    /// Shared(`from`, Favor) → poster's Tokens sub-account on Favor.
    pub fn take_tokens(from: AccountNumber, token_id: u32, amount: Quantity, memo: &str) {
        Self::tokens_debit(from, token_id, amount, memo);
        Self::to_sub(from, token_id, amount);
    }

    /// Move `sub` onto the Favor primary balance and credit `to`.
    ///
    /// A later `tokens.reject` returns that credit to the Favor service
    /// account. The tokens do not go back to `sub`, and the draw or curve
    /// from the payout stays. Refusing the credit is the recipient's choice.
    pub(crate) fn pay_named(
        sub: String,
        to: AccountNumber,
        token_id: u32,
        amount: Quantity,
        memo: &str,
    ) {
        Tokens::call().fromSub(token_id, sub, amount);
        Tokens::call().credit(token_id, to, amount, Self::token_memo(memo));
    }

    /// Poster's vault sub-account → credit `to`. The recipient debits to take
    /// the tokens. Refusing them leaves the tokens on the Favor service
    /// account; see [`Self::pay_named`].
    pub fn pay_tokens(
        poster: AccountNumber,
        to: AccountNumber,
        token_id: u32,
        amount: Quantity,
        memo: &str,
    ) {
        Self::from_sub(poster, token_id, amount);
        Tokens::call().credit(token_id, to, amount, Self::token_memo(memo));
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
        Self::pay_tokens(creditor, taker, self.token_id, tokens, "cash_out");
        emit_pair_activity(
            taker,
            creditor,
            debtor,
            asset_id,
            "cash_out",
            amount_favor,
            netted,
            asset_id,
            0,
            "",
        );
    }

    /// Taker sends `amount_tokens` from `{taker}/{token_id}` (filled by
    /// `csh_fund`) into the poster's vault; books a deposit onto the poster.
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
        Self::from_sub(taker, self.token_id, amount_tokens);
        Self::to_sub(self.poster, self.token_id, amount_tokens);
        let netted = Connection::get_live(taker, self.poster, self.asset_id).deposit(favor_amt);
        emit_pair_activity(
            taker,
            taker,
            self.poster,
            self.asset_id,
            "cash_in",
            favor_amt,
            netted,
            self.asset_id,
            0,
            "",
        );
    }
}
