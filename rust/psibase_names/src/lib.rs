//! Rust support for Psibase account names
//!
//! [Psibase](https://psibase.io) maps account names to 64-bit IDs.
//! A hashed ID needs the full spelling in Accounts for display.
//! The [psibase crate](https://docs.rs/psibase) provides typed wrappers.
//!
//! Method names are numbered by PSIO (`psio::compress_name`).

mod account_number;
mod name_encoder;

pub use account_number::*;
pub use name_encoder::model_weight;

#[cfg(test)]
mod tests;
