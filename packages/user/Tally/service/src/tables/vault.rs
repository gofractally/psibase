//! Tokens that Tally holds in Tokens sub-accounts.
//!
//! Two kinds of sub-account exist: an account's cash vault
//! (`{owner}/{token_id}`) and a pool's token reserve
//! (`{owner}/{asset_id}/{token_id}`). Both are filled and emptied the same
//! way, so the steps live here and not on one feature's table.

use psibase::{
    services::tokens::{Quantity, Wrapper as Tokens},
    AccountNumber, Memo, ServiceWrapper, Table,
};

use super::cash_sub;
use crate::tables::tables::{TokenRelay, VaultToken, VaultTokenTab};

/// Memo on every token move that funds or pays out a pool.
pub(crate) const RELAY_MEMO: &str = "relay";
/// Memo when a cash quote funds the poster's vault.
pub(crate) const CASH_QUOTE_MEMO: &str = "cash_quote";
/// Memo when a `cash_in` sends the taker's tokens into the cashier's vault.
pub(crate) const CASH_IN_MEMO: &str = "cash_in";

fn token_memo(kind: &str) -> Memo {
    kind.to_string().try_into().expect("token memo")
}

/// Pull `amount` tokens from shared(`from`, Tally) into Tally primary.
fn debit_credit(from: AccountNumber, token_id: u32, amount: Quantity, memo: &str) {
    Tokens::call().debit(token_id, from, amount, token_memo(memo));
}

/// Debit the full input once. The sub-account balance *is* the curve's
/// reserve, so a swap fee goes directly to the owner instead of into it.
pub(super) fn debit_into_pool(
    from: AccountNumber,
    pool: &TokenRelay,
    amount: Quantity,
    priced: Quantity,
) {
    let fee = amount - priced;
    debit_credit(from, pool.token_id, amount, RELAY_MEMO);
    Tokens::call().toSub(pool.token_id, pool.pair_sub(), priced);
    if fee.value > 0 {
        Tokens::call().credit(pool.token_id, pool.owner, fee, token_memo("relay_fee"));
    }
}

/// Move `sub` onto the Tally primary balance and credit `to`.
///
/// A later `tokens.reject` returns that credit to the Tally service
/// account. The tokens do not go back to `sub`, and the draw or curve
/// from the payout stays. Refusing the credit is the recipient's choice.
pub(crate) fn pay_from_sub(
    sub: String,
    to: AccountNumber,
    token_id: u32,
    amount: Quantity,
    memo: &str,
) {
    Tokens::call().fromSub(token_id, sub, amount);
    Tokens::call().credit(token_id, to, amount, token_memo(memo));
}

/// Put `amount` tokens into `owner`'s cash vault and record the token in the
/// vault index. Every credit to a vault comes through here, so the index stays
/// whole.
fn to_vault(owner: AccountNumber, token_id: u32, amount: Quantity) {
    Tokens::call().toSub(token_id, cash_sub(owner, token_id), amount);
    VaultTokenTab::read_write()
        .put(&VaultToken { owner, token_id })
        .unwrap();
}

/// Take `amount` tokens out of `owner`'s cash vault onto the Tally primary balance.
fn from_vault(owner: AccountNumber, token_id: u32, amount: Quantity) {
    Tokens::call().fromSub(token_id, cash_sub(owner, token_id), amount);
}

/// Shared(`from`, Tally) → `owner`'s cash vault. `from` and `owner` are the
/// same account when a quote funds its own poster's vault. There is no
/// standalone deposit: tokens only enter a vault inside an action that needs
/// them, from the credit the signer gave Tally first.
pub(crate) fn debit_into_vault(
    from: AccountNumber,
    owner: AccountNumber,
    token_id: u32,
    amount: Quantity,
    memo: &str,
) {
    debit_credit(from, token_id, amount, memo);
    to_vault(owner, token_id, amount);
}

/// `owner`'s cash vault → credit `to`. The recipient debits to take the
/// tokens. Refusing them leaves the tokens on the Tally service account; see
/// [`pay_from_sub`].
pub fn pay_from_vault(
    owner: AccountNumber,
    to: AccountNumber,
    token_id: u32,
    amount: Quantity,
    memo: &str,
) {
    from_vault(owner, token_id, amount);
    Tokens::call().credit(token_id, to, amount, token_memo(memo));
}

/// Tokens in `owner`'s cash vault. Zero when there is none.
pub fn vault_balance(owner: AccountNumber, token_id: u32) -> Quantity {
    Tokens::call()
        .getSubBal(token_id, cash_sub(owner, token_id))
        .unwrap_or_else(|| Quantity::new(0))
}
