//! ACCOUNTS ARE NUMBERS (gofractally/psibase#2608).
//!
//! An account is a 64-bit number. A name whose code does not fit the
//! number is HASHED: the text of the number is `#` and 13 characters, which
//! is not the spelling the person is signed in under, and both are texts
//! of one account. About four in ten of the free names are hashed. So in
//! this plugin:
//!
//! - an account is HELD as its number ([`me`], [`number`]) and COMPARED as
//!   its number, never by its letters: the person the picture is of, the
//!   owner an event names, the parties of a transfer;
//! - a query's `user` argument is the TEXT OF THE NUMBER ([`text`]), which
//!   the service reads back to the same number whatever the spelling;
//! - this plugin words no account for a person (a market, an order, a
//!   balance and a line of the history name none), so it asks the host for
//!   no spelling (`host::account_names`). The one spelling it hands on is
//!   the person's own, as the host signed them in ([`host::user`]): the
//!   wallet's plugin takes the accounts of an address as spellings and
//!   refuses the `#` text of a number (`lib.rs`, `signed_in`).

use psibase_client_plugin::{rt, AccountNumber};

/// The signed-in person's number; 0: nobody (no account has that number).
pub fn me() -> u64 {
    rt::user_number().value
}

/// The number of an account as a host, a record or the node writes it: a
/// spelling, or the `#` text of a number, either with `+N`. 0: the text is
/// no account's (and the empty text: nobody).
pub fn number(text: &str) -> u64 {
    AccountNumber::from_text(text).map_or(0, |account| account.value)
}

/// The text of a number, with nothing asked: the name where the number
/// gives it back, `#` and 13 characters where it is hashed. For a query's
/// argument, which the service reads back to the number; never shown.
pub fn text(number: u64) -> String {
    AccountNumber::new(number).text()
}

/// The exchange's own account.
pub fn ex() -> u64 {
    number(crate::api::SERVICE)
}
