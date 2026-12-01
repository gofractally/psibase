//! Where the funds this service bills are, in the `tokens2` service, and
//! the two calls that read and move them.
//!
//! * An account's fuel is the escrow `vserver.<account>.fuel`; a named
//!   reserve of it ("sub-account") is `vserver.<account>.fuel.<tag>`, the
//!   tag derived from the name. Both open on this service's one offer for
//!   the fuel type, with whatever anybody transfers into them: buying fuel
//!   is a `tokens2` transfer in which this service takes no part.
//! * The reserve backing a capacity-priced resource is this service's own
//!   escrow `vserver.vserver.<16 + resource>`.
//! * What is collected, until it is paid on, is this service's own balance.

use crate::resource_type::ResourceType;
use psibase::services::tokens::Quantity;
use psibase::services::tokens2::{
    Address, Wrapper as Tokens2, AUTO_DEPOSIT, KEEP_ZERO, KIND_FIRST_FREE, ONE_WAY, PARTIAL,
    THIRD_PARTY,
};
use psibase::services::virtual_server::fuel_address;
use psibase::{AccountNumber, ServiceWrapper};

/// Fuel: only this service takes it out, anybody may put it in for
/// anybody, it stays when empty (so settlement never frees or allocates a
/// row) and it is drawn on in part.
pub const FUEL_SETTINGS: u8 = ONE_WAY | AUTO_DEPOSIT | THIRD_PARTY | KEEP_ZERO | PARTIAL;

/// A relay's reserve: this service's alone to move, kept when empty and
/// drawn on in part.
pub const RELAY_SETTINGS: u8 = KEEP_ZERO | PARTIAL;

pub fn own() -> Address {
    Address::own(crate::Wrapper::SERVICE)
}

/// The fuel of `account`, or its reserve named `sub`.
pub fn fuel(account: AccountNumber, sub: &Option<String>) -> Address {
    fuel_address(account, sub.as_deref())
}

pub fn relay_kind(resource: ResourceType) -> u8 {
    KIND_FIRST_FREE + resource.as_id()
}

/// The reserve tokens backing `resource`.
pub fn relay(resource: ResourceType) -> Address {
    Address::held(crate::Wrapper::SERVICE, crate::Wrapper::SERVICE, relay_kind(resource))
}

/// What is at an escrow this service holds.
pub fn balance(token: u32, address: Address) -> u64 {
    Tokens2::call().getEscrow(token, address).value
}

pub fn transfer(token: u32, from: Address, to: Address, amount: u64) {
    Tokens2::call().transfer(token, from, to, Quantity::new(amount), "".into(), Vec::new(), false);
}
