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
pub use name_encoder::model_weight;
pub use method_number::*;

/// An account's number from its name, MADE AT COMPILE TIME:
/// `account!("setcode")` is a constant [`AccountNumber`]. Text that is no
/// account's name does not compile.
///
/// ```
/// assert_ne!(psibase_names::account!("setcode").value, 0);
/// ```
///
/// ```compile_fail
/// let no_account = psibase_names::account!("ends-in-a-dash-");
/// ```
#[macro_export]
macro_rules! account {
    ($name:literal) => {{
        const ACCOUNT: $crate::AccountNumber = $crate::AccountNumber::constant($name);
        ACCOUNT
    }};
}

/// A method's number from its name, MADE AT COMPILE TIME:
/// `method!("setCode")` is a constant [`MethodNumber`]. Text that is no
/// method's name does not compile. A name too long for the compressed code
/// is a method's name all the same: its number is its hash, and it compiles.
///
/// ```
/// assert_ne!(psibase_names::method!("setCode").value, 0);
/// assert!(psibase_names::method!("someVeryLongMethodNameThatHashes").is_hashed());
/// ```
///
/// ```compile_fail
/// let no_method = psibase_names::method!("set code");
/// ```
#[macro_export]
macro_rules! method {
    ($name:literal) => {{
        const METHOD: $crate::MethodNumber = $crate::MethodNumber::constant($name);
        METHOD
    }};
}

#[cfg(test)]
mod tests;
