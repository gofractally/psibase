//! Where the funds this service bills are, in the `tokens2` service, and
//! the two calls that read and move them.
//!
//! * An account's fuel is the escrow `vserver.<account>.fuel`; a named
//!   reserve of it ("sub-account") is `vserver.<account>.<reserve>.<tag>`,
//!   the tag derived from the name. Each opens on this service's offer for
//!   its type, with whatever anybody transfers into it: buying fuel is a
//!   `tokens2` transfer in which this service takes no part.
//! * The reserve backing a capacity-priced resource rests in this service's
//!   own balance; how much of that balance it is, is a number in the
//!   resource's pricing row.
//! * The fees collected are held for the fee receiver in
//!   `vserver.<fee_receiver>.<fees>`, which it withdraws from.
//! * Fees not yet paid into that escrow (`pay_fees`) rest in this service's
//!   own balance too, counted per receiver.

use psibase::services::token_types::Quantity;
use psibase::services::tokens2::{
    Address, Wrapper as Tokens2, AUTO_DEPOSIT, KEEP_ZERO, ONE_WAY, PARTIAL,
    THIRD_PARTY,
};
use psibase::services::virtual_server::{fees_address, fuel_address, KIND_FEES, KIND_RESERVE};
use psibase::{AccountNumber, ServiceWrapper};

/// Fuel: only this service takes it out, anybody may put it in for
/// anybody, it stays when empty (so settlement never frees or allocates a
/// row) and it is drawn on in part.
pub const FUEL_SETTINGS: u8 = ONE_WAY | AUTO_DEPOSIT | THIRD_PARTY | KEEP_ZERO | PARTIAL;

/// A named reserve of fuel: as fuel, but gone when it is empty. There is
/// one per credential, and a used-up one leaves no row behind.
pub const RESERVE_SETTINGS: u8 = ONE_WAY | AUTO_DEPOSIT | THIRD_PARTY | PARTIAL;

/// The fee receiver's fees: only this service pays in; the receiver
/// withdraws, in part if it likes; kept when empty, so that once it is open
/// paying into it allocates nothing.
pub const FEES_SETTINGS: u8 = KEEP_ZERO | PARTIAL;

/// Every type of escrow this service offers, with its settings.
pub fn offers() -> Vec<(u8, u8)> {
    vec![
        (psibase::services::tokens2::KIND_FUEL, FUEL_SETTINGS),
        (KIND_RESERVE, RESERVE_SETTINGS),
        (KIND_FEES, FEES_SETTINGS),
    ]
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

/// What is at an escrow this service holds.
pub fn balance(token: u32, address: Address) -> u64 {
    Tokens2::call().getEscrow(token, address).value
}

pub fn transfer(token: u32, from: Address, to: Address, amount: u64) {
    Tokens2::call().transfer(token, from, to, Quantity::new(amount), "".into(), Vec::new(), false);
}
