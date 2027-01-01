//! The token wallet's plugin.
//!
//! What needs no host is in `logic`; `plugin` is the component's exports,
//! which only ask the host, call `logic`, and add actions to the
//! transaction.
//!
//! `errors`, `logic` and `standing` are the client plugin's files
//! (`../client-plugin/src`), included by path so that there is one copy
//! of each. Their tests are that crate's: this one has none.

#[path = "../../client-plugin/src/errors.rs"]
pub mod errors;
#[path = "../../client-plugin/src/logic.rs"]
pub mod logic;
#[path = "../../client-plugin/src/standing.rs"]
pub mod standing;

#[cfg(target_family = "wasm")]
#[allow(warnings)]
mod bindings;

#[cfg(target_family = "wasm")]
mod plugin;
