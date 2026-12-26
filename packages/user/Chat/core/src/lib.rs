//! Chat's core: all of its cryptography, every wire and stored format
//! (pssz, by psio's derives), the group membership log, the
//! last-writer-wins state map, the receive rules, the direct-channel
//! handshake, what a device believes of a public room's lines and of
//! the notes on them, and what it keeps of the room.
//!
//! Nothing here touches a host, a chain, a clock or a source of
//! randomness: a caller passes the time and the random bytes. So the same
//! code is tested natively and linked by the client plugin
//! (`wasm32-unknown-unknown`).
//!
//! An account is its number (`u64`), the value of a psibase
//! `AccountNumber`. Suite 1 is P-256: ECDH + HKDF-SHA-256 + AES-256-GCM to
//! seal, ECDSA (SHA-256 digests, RFC 6979, low S, 64 bytes r||s) to sign.

pub mod clear;
pub mod conv;
pub mod group;
pub mod held;
pub mod hello;
pub mod keys;
pub mod label;
pub mod order;
pub mod parts;
pub mod receive;
pub mod recon;
pub mod room;
pub mod schema;
pub mod seal;
pub mod state;
pub mod store;
pub mod wire;

pub use keys::{Identity, PinnedKey, PublicKeys};
pub use wire::Account;

/// A message, conversation, group, call or device id.
pub type Id = [u8; 16];
