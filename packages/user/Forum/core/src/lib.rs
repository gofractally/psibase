//! Forum's rules, with no dependency on the chain.
//!
//! [`chain`] is what the chain thread does: it decides whether an account
//! may act, from the community's row and one 10-byte row for each account
//! it must check, and keeps communities and memberships. [`index`] is what
//! the index service does with each request the chain thread stamps:
//! everything a reader sees. The index never reads the chain thread's
//! tables and the chain thread never reads the index's, so that the index
//! can move to a thread of its own without a row changing.

pub mod chain;
pub mod events;
pub mod index;
pub mod keys;
pub mod rows;
pub mod store;

#[cfg(test)]
mod tests;

/// Why an action was refused: short fixed text.
pub type Refused = &'static str;
