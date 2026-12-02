//! What the exchange's service and its client plugin must agree on, written
//! once: the arithmetic of what a position is worth, the records its events
//! carry, and how an owner's picture is kept from those events.
//!
//! The service on chain uses `claims` when it pays; the client plugin uses
//! the same functions to show what would be paid. The plugin learns a
//! position from the event the service emits when the position's row is
//! written (`position`), and a level's state from the event emitted when
//! the level changes (`Level`): a FILL writes no row of any maker, so the
//! level's event carries the pool's `shares` and `index`, from which every
//! maker at that price computes its own remainder and proceeds.
//!
//! No dependency on the chain: integers in, integers out.

pub mod claims;
pub mod events;
pub mod owner;

/// The scale of a level's proceeds index: 2^40.
pub const Q: u128 = 1 << 40;
