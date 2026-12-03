//! The types every token ledger and everything that counts tokens share:
//! an amount ([`Quantity`]), a token's decimal places ([`Precision`]), an
//! amount written with them ([`Decimal`]), a token's number ([`TID`]).
//!
//! They belong to no one service. They were declared with the old `tokens`
//! service's wrapper; they are here so that what uses them does not have
//! to name that service, which is leaving the build
//! (gofractally/psibase#2375, step 1).

pub mod decimal;
pub mod precision;
pub mod quantity;

pub use decimal::Decimal;
pub use precision::Precision;
pub use quantity::Quantity;

use custom_error::custom_error;

custom_error! { pub TokensError
    InvalidNumber = "Invalid Number",
    PrecisionOverflow = "Precision overflow",
    Overflow = "Overflow",
}

/// A token's number.
pub type TID = u32;
