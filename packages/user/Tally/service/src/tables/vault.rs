//! The user's set-aside funds only actions signed by that user. Tally never
//! spends its general balance. Each vault and each pool has its own escrow.

use psibase::{
    get_sender,
    services::{
        token_types::Quantity,
        tokens::{Address, Kind, Seq, Terms, TransferFlags, Wrapper as Tokens},
    },
    AccountNumber, Memo, ServiceWrapper, Table,
};

use crate::tables::tables::{TokenRelay, VaultToken, VaultTokenTab};

pub(crate) const RELAY_MEMO: &str = "relay";
pub(crate) const CASH_QUOTE_MEMO: &str = "cash_quote";
pub(crate) const CASH_IN_MEMO: &str = "cash_in";

// The first two kinds are in the signer's namespace; the others are in
// Tally's. Both parties may deposit, so only Tally is named on reserves.
const FUNDING: Kind = Kind::FIRST_FREE;
pub(super) const INVITE_FUNDING: Kind = Kind::own(1);
const VAULT: Kind = Kind::own(2);
const POOL: Kind = Kind::own(3);

pub(super) fn assert_live_token(token_id: u32) {
    let token = Tokens::call().getToken(token_id).expect("token not found");
    assert_eq!(token.cancelled, 0, "token cancelled");
}

pub(super) fn funding(from: AccountNumber, kind: Kind) -> Address {
    assert_eq!(from, get_sender(), "only the sender can fund an action");
    Address::held(from, crate::SERVICE, kind)
}

fn vault(owner: AccountNumber) -> Address {
    Address::tagged(crate::SERVICE, crate::SERVICE, VAULT, owner.value)
}

pub(super) fn pool_address(pool: &TokenRelay) -> Address {
    Address::tagged(crate::SERVICE, crate::SERVICE, POOL, pool.reserve_tag)
}

pub(super) fn transfer(
    token_id: u32,
    from: Address,
    to: Address,
    amount: Quantity,
    memo: &str,
    terms: Terms,
) {
    let seq = Tokens::call().transfer(
        token_id,
        from,
        to,
        amount,
        Memo::new(memo.to_string()).expect("token memo"),
        vec![],
        TransferFlags::NONE,
        terms,
    );
    // An issuer handling a transfer itself need not move any native funds.
    assert_ne!(seq, Seq::NONE, "expected a native token transfer");
}

fn fund(token_id: u32, from: Address, to: Address, amount: Quantity, memo: &str) {
    Tokens::call().accept(token_id);
    transfer(token_id, from, to, amount, memo, Terms::TRUSTEE_WITHDRAWS);
}

/// Only the priced input goes into the curve. The fee comes from the same
/// signed set-aside, never from another pool or the owner's vault.
pub(super) fn debit_into_pool(
    from: AccountNumber,
    pool: &TokenRelay,
    amount: Quantity,
    priced: Quantity,
) {
    let fee = amount - priced;
    let source = funding(from, FUNDING);
    fund(
        pool.token_id,
        source,
        pool_address(pool),
        priced,
        RELAY_MEMO,
    );
    if fee.value > 0 {
        pay(source, pool.owner, pool.token_id, fee, "relay_fee");
    }
}

/// Tokens delivers to an accepting account or creates a native waiting
/// transfer. A rejected transfer rolls back the entire Tally action.
pub(super) fn pay(from: Address, to: AccountNumber, token_id: u32, amount: Quantity, memo: &str) {
    transfer(token_id, from, Address::own(to), amount, memo, Terms::NONE);
}

pub(crate) fn debit_into_vault(
    from: AccountNumber,
    owner: AccountNumber,
    token_id: u32,
    amount: Quantity,
    memo: &str,
) {
    fund(token_id, funding(from, FUNDING), vault(owner), amount, memo);
    VaultTokenTab::read_write()
        .put(&VaultToken { owner, token_id })
        .unwrap();
}

pub fn pay_from_vault(
    owner: AccountNumber,
    to: AccountNumber,
    token_id: u32,
    amount: Quantity,
    memo: &str,
) {
    pay(vault(owner), to, token_id, amount, memo);
}

pub fn vault_balance(owner: AccountNumber, token_id: u32) -> Quantity {
    Tokens::call().getEscrow(token_id, vault(owner)).amount
}
