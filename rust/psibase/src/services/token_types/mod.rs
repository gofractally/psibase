//! The types every token ledger and everything that counts tokens share:
//! an amount ([`Quantity`]), a token's decimal places ([`Precision`]), an
//! amount written with them ([`Decimal`]), a token's number ([`TID`]),
//! the name its issuer gave it ([`TokenName`]), the handle of a file in
//! the content store, which a token's icon is ([`ContentId`]).
//!
//! They belong to no one service: what uses them does not have to name the
//! token ledger.

pub mod content_id;
pub mod decimal;
pub mod name;
pub mod precision;
pub mod quantity;

pub use content_id::ContentId;
pub use decimal::Decimal;
pub use name::{label, TokenName};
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
