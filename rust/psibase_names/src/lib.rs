//! Rust support for Psibase account names
//!
//! [Psibase](https://psibase.io) maps account names to 64-bit IDs.
//! A hashed ID needs the full spelling in Accounts for display.
//! The [psibase crate](https://docs.rs/psibase) provides typed wrappers.
//!
//! Method names are numbered by PSIO (`psio::compress_name`).

//!
//! THE TYPES ARE HERE TOO: [`AccountNumber`] and [`MethodNumber`], the 8
//! bytes a service dispatches on and a client plugin hands its host. The
//! `psibase` crate re-exports them; no crate declares its own.
mod account;
mod account_number;
mod method_number;
mod name_encoder;

pub use account::*;
pub use account_number::*;
pub use method_number::*;

/// An account's number from its name, MADE AT COMPILE TIME:
/// `account!("setcode")` is a constant [`AccountNumber`]. Text that is no
/// account's name does not compile.
#[macro_export]
macro_rules! account {
    ($name:literal) => {{
        const ACCOUNT: $crate::AccountNumber = $crate::AccountNumber::from_name($name);
        const _: () = assert!(ACCOUNT.value != 0, "this text is no account's name");
        ACCOUNT
    }};
}

/// A method's number from its name, MADE AT COMPILE TIME:
/// `method!("setCode")` is a constant [`MethodNumber`]. Text that is no
/// method's name does not compile.
#[macro_export]
macro_rules! method {
    ($name:literal) => {{
        const METHOD: $crate::MethodNumber = $crate::MethodNumber::from_name($name);
        const _: () = assert!(METHOD.value != 0, "this text is no method's name");
        METHOD
    }};
}

#[cfg(test)]
mod tests;
