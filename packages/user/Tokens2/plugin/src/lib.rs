//! The token wallet's plugin.
//!
//! What needs no host is in `logic` and is tested natively; `plugin` is
//! the component's exports, which only ask the host, call `logic`, and
//! add actions to the transaction.

pub mod errors;
pub mod logic;
pub mod standing;

#[cfg(target_family = "wasm")]
#[allow(warnings)]
mod bindings;

#[cfg(target_family = "wasm")]
mod plugin;
