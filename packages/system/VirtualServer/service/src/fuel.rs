//! Where the funds this service bills are, in the `tokens` service, and
//! the two calls that read and move them.
//!
//! * An account's fuel is the escrow `vserver.<account>.<KIND_FUEL>`; a named
//!   reserve of it ("sub-account") is `vserver.<account>.<reserve>.<tag>`,
//!   the tag derived from the name. Each opens on this service's offer for
//!   its type, with whatever anybody transfers into it: buying fuel is a
//!   `tokens` transfer in which this service takes no part.
//! * The reserve backing a capacity-priced resource rests in this service's
//!   own balance; how much of that balance it is, is a number in the
//!   resource's pricing row.
//! * The fees collected are held for the fee receiver in
//!   `vserver.<fee_receiver>.<fees>`, which it withdraws from.
//! * Fees not yet paid into that escrow (`pay_fees`) rest in this service's
//!   own balance too, counted per receiver.

use psibase::services::token_types::Quantity;
use psibase::services::tokens::{self, Address, Kind, Terms, TransferFlags, Wrapper as Tokens};
use psibase::services::virtual_server::{
    commission_address, fees_address, fuel_address, KIND_COMMISSION, KIND_FEES, KIND_FUEL,
    KIND_RESERVE,
};
use psibase::{AccountNumber, ServiceWrapper};

/// Fuel: only this service takes it out (the trustee withdraws, the
/// beneficiary does not), anybody may put it in for anybody, it stays when
/// empty (so settlement never frees or allocates a row) and it is drawn
/// on in part. The token service knows nothing of fuel: these are ordinary
/// terms of an escrow kind of this service's own (`KIND_FUEL`).
pub const FUEL_TERMS: Terms = Terms::TRUSTEE_WITHDRAWS
    .with(Terms::ANYONE_DEPOSITS)
    .with(Terms::KEEP_ZERO);

/// A named reserve of fuel: as fuel, but gone when it is empty. There is
/// one per credential, and a used-up one leaves no row behind.
pub const RESERVE_TERMS: Terms = Terms::TRUSTEE_WITHDRAWS.with(Terms::ANYONE_DEPOSITS);

/// The fee receiver's fees: this service pays in; the receiver withdraws,
/// in part if it likes; kept when empty, so that once it is open paying
/// into it allocates nothing.
pub const FEES_TERMS: Terms = Terms::TRUSTEE_WITHDRAWS
    .with(Terms::BENEFICIARY_WITHDRAWS)
    .with(Terms::KEEP_ZERO);

/// An inviter's commission, the half paid in tokens it can spend, where
/// its balance would not take the payment at once: this service pays in;
/// the inviter withdraws, in part if it likes; kept when empty.
pub const COMMISSION_TERMS: Terms = Terms::BENEFICIARY_WITHDRAWS.with(Terms::KEEP_ZERO);

/// Every kind of escrow this service offers, with its terms.
pub fn offers() -> Vec<(Kind, Terms)> {
    vec![
        (Kind(KIND_FUEL), FUEL_TERMS),
        (Kind(KIND_RESERVE), RESERVE_TERMS),
        (Kind(KIND_FEES), FEES_TERMS),
        (Kind(KIND_COMMISSION), COMMISSION_TERMS),
    ]
}

/// PAYS A COMMISSION TO `inviter`, from this service's own balance (the
/// design book's "A commission to the inviter"; the guide to paying,
/// PAY-5 and PAY-12). It never fails and never waits:
///
/// * the fuel half, `amount - amount / 2`, into the inviter's fuel
///   escrow, where this service's deposit always lands: fuel paid for the
///   inviter like any other, taken in at the inviter's next refill;
/// * the other half into the inviter's balance where the token service
///   says a transfer from this service lands there (`canReceive`: ONE
///   READ), and otherwise into the escrow this service holds for the
///   inviter's commission, which the inviter withdraws from when it likes.
///
/// [DB WRITE] The inviter's two escrows are made the first time each is
/// paid into: the caller brackets this as the system's own.
pub fn pay_commission(token: u32, inviter: AccountNumber, amount: u64) {
    // (A share of nothing is not paid.)
    if amount == 0 {
        return;
    }
    let liquid = amount / 2;
    transfer(token, own(), fuel_address(inviter, None), amount - liquid);
    if liquid == 0 {
        return;
    }
    let balance = Address::own(inviter);
    let lands = Tokens::call().canReceive(token, own(), balance.clone()) == tokens::RECEIVE_LANDS;
    transfer(
        token,
        own(),
        if lands {
            balance
        } else {
            commission_address(inviter)
        },
        liquid,
    );
}

/// What this service holds for the fee receiver.
pub fn fees(fee_receiver: AccountNumber) -> Address {
    fees_address(fee_receiver)
}

pub fn own() -> Address {
    Address::own(crate::Wrapper::SERVICE)
}

/// The fuel of `account`, or its reserve named `sub`.
pub fn fuel(account: AccountNumber, sub: &Option<String>) -> Address {
    fuel_address(account, sub.as_deref())
}

/// What is at an escrow this service holds: ONE GET of the token
/// service's row, by its key. The token service is not entered
/// (gofractally/psibase#2404: billing enters it once a transaction, to
/// settle).
///
/// THIS USES THIS SERVICE'S PRIVILEGE. An ordinary service may not open
/// another service's tables (the `db` service refuses it); this one opens
/// the table natively, as a privileged service can. It reads only rows of
/// addresses it is the trustee of: what it holds, which `getEscrow` would
/// tell it too, at the price of entering the token service.
///
/// The row's freeze bit is not looked at, here or anywhere in billing:
/// `init_billing` takes only a token that is unfreezable, so no row of
/// the billing token can be frozen and this check and settlement agree
/// (a chain test holds that a freeze of a payer's fuel is refused).
pub fn balance(token: u32, address: Address) -> u64 {
    // Only what this service is the trustee of: its privilege is not a
    // way to read anybody else's rows.
    if address.trustee != crate::Wrapper::SERVICE {
        psibase::abort_message("billing reads only what it holds");
    }
    let key = tokens::address_key(token, &address);
    let table = psibase::KvHandle::open_direct(
        psibase::DbId::Service,
        &psio::to_key(&(tokens::SERVICE, tokens::ADDRESS_TABLE)),
        psibase::KvMode::Read,
    );
    psibase::kv_get_bytes(&table, &key)
        .and_then(|bytes| psio::from_pssz::<tokens::AddressRow>(&bytes).ok())
        .map_or(0, |row| row.amount)
}

/// One movement by the token service's one rule: this service's only
/// entry into it.
pub fn transfer(token: u32, from: Address, to: Address, amount: u64) {
    Tokens::call().transfer(
        token,
        from,
        to,
        Quantity::new(amount),
        "".into(),
        Vec::new(),
        TransferFlags::NONE,
        Terms::NONE,
    );
}
