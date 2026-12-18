//! The registry's UI events, as this plugin reads them.
//!
//! THE DECLARATION is `roles_core::RolesUi` (packages/system/Roles/core),
//! which the service emits by (`roles::RolesUi`). It is made by the chain
//! crate's macro, and a module with the chain crate in it is not one the
//! tree builds this plugin as (wasm32-unknown-unknown: no chain crate). So
//! the plugin reads an event's data by the two records below: the same
//! members, in the same order, by the same coder, with an account as the
//! number it is. `tests/shape.rs` holds them to the declaration: what the
//! service's type packs, these read to the same fields, and it fails when
//! a member of either is moved, added, removed or retyped, or an event's
//! number changes.

use psio::{PsszPack, PsszUnpack, ToPsszSchema};

/// The number of `RolesUi::Set` (its `#[bit(0)]`).
pub const SET: u8 = 0;
/// The number of `RolesUi::Removed` (its `#[bit(1)]`).
pub const REMOVED: u8 = 1;

/// The data of `RolesUi::Set`: the row is there now.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Set {
    pub user: u64,
    pub account: u64,
    pub auth_service: u64,
    pub slot: u8,
    pub level: u8,
    pub owned: bool,
}

/// The data of `RolesUi::Removed`: the row is gone.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Removed {
    pub user: u64,
    pub account: u64,
    pub auth_service: u64,
}

/// One of the registry's events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Set(Set),
    Removed(Removed),
}

impl Event {
    /// The user whose row it is: the one the registry tells.
    pub fn user(&self) -> u64 {
        match self {
            Event::Set(set) => set.user,
            Event::Removed(removed) => removed.user,
        }
    }
}

/// The number of the account `name`, if it is an account's name as the
/// chain writes one (a service's sub-account, `roles+1`, is one).
pub fn account(name: &str) -> Option<u64> {
    let number = psibase_names::account_number_from_str(name);
    (number != 0 && psibase_names::account_number_to_string(number) == name).then_some(number)
}

/// The registry's event in what a subscriber is sent (a packed body: the
/// emitting service, which of its events, the data), if it is one of
/// `service`'s that this plugin knows.
pub fn event(body: &[u8], service: u64) -> Option<Event> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    match index {
        SET => psio::from_pssz::<Set>(data).ok().map(Event::Set),
        REMOVED => psio::from_pssz::<Removed>(data).ok().map(Event::Removed),
        _ => None,
    }
}
