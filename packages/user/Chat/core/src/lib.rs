//! Chat's core: all of its cryptography, every wire and stored format
//! (pssz, by psio's derives), the group membership log, the
//! last-writer-wins state map, the receive rules and the direct-channel
//! handshake.
//!
//! Nothing here touches a host, a chain, a clock or a source of
//! randomness: a caller passes the time and the random bytes. So the same
//! code is tested natively and linked by the client plugin
//! (`wasm32-unknown-unknown`).
//!
//! An account is its number (`u64`), the value of a psibase
//! `AccountNumber`. Suite 2: an account's keys in Chat are derived from
//! the key roots it published (secp256k1, `psibase_app_keys`); a message's
//! content key is sealed to each reader's key and the envelope is signed
//! by its sender's (ECDSA, low S, bound to the message's type). NO PRIVATE
//! KEY IS IN THIS CRATE: signing and opening are done by the account's
//! vault, and every function here that needs one is two steps
//! (`crate::keys`).

pub mod call;
pub mod clear;
pub mod conv;
pub mod group;
pub mod hello;
pub mod keys;
pub mod order;
pub mod pad;
pub mod parts;
pub mod receive;
pub mod recon;
pub mod schema;
pub mod seal;
pub mod state;
pub mod store;
pub mod wire;

pub use keys::{PinnedKey, StoreKey, ToSign};
pub use wire::Account;

/// A message, conversation, group, call or device id.
pub type Id = [u8; 16];
