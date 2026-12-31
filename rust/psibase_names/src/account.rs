//! An account's number: the 8 bytes every part of the system names an
//! account by. ONE TYPE for services, the node's tools, client plugins and
//! their hosts: a service dispatches on it, a plugin hands it to its host,
//! and no part declares one of its own.

use crate::{account_number_from_str, account_number_to_string};
use std::{num::ParseIntError, str::FromStr};

/// Text that is no account's.
#[derive(Debug)]
pub enum AccountNumberError {
    Invalid { s: String },
}

impl std::fmt::Display for AccountNumberError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AccountNumberError::Invalid { s } => write!(f, "Invalid AccountNumber {s}"),
        }
    }
}

impl std::error::Error for AccountNumberError {}

/// An account number.
///
/// The `AccountNumber` is used to reference accounts in psibase. This type
/// is a convenient handler to allow consumers to parse and convert their readable
/// names.
///
/// # Examples
///
/// You can create an `AccountNumber` from [a literal string][`&str`] with [`account!`]:
///
/// ```
/// use psibase_names::account;
/// let hello = account!("hello");
/// ```
// Ordered by value, as the C++ `operator<=>` orders it: the order of a
// producer set, on which the BFT leader of a term depends.
#[derive(
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Copy,
    Clone,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(definition_will_not_change, custom = "AccountNumber")]
pub struct AccountNumber {
    pub value: u64,
}

/// Text accepts a canonical account spelling or a tagged diagnostic ID.
/// Hashed IDs print as `#` and sixteen lowercase hex digits plus any numbered
/// suffix. Resolve their full spelling from Accounts for user-facing output.
/// [`FromStr`] maps malformed text to the null account. Use
/// [`AccountNumber::from_exact`] to reject malformed input.
impl psio::json::TextForm for AccountNumber {
    fn to_text(&self, out: &mut String) {
        out.push_str(&account_number_to_string(self.value));
    }
    fn from_text(text: &str) -> Option<Self> {
        AccountNumber::from_exact(text).ok()
    }
}
psio::json_text_form!(AccountNumber);
// One scalar for both doors: its name as text for a query sent as text, its
// PSSZ for a query sent as pql (`serve_pql`).
#[cfg(feature = "async-graphql")]
psio::async_graphql_scalar!(AccountNumber, "AccountNumber", pql);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subaccount(pub u8);

impl std::fmt::Display for Subaccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<u8> for Subaccount {
    fn from(value: u8) -> Self {
        Subaccount(value)
    }
}

impl AccountNumber {
    pub const MIN: Self = AccountNumber { value: 0 };
    pub const MAX: Self = AccountNumber { value: u64::MAX };

    pub const fn new(value: u64) -> Self {
        AccountNumber { value }
    }

    /// The number of a name as it is written in source. 0 for text that is
    /// no account's. FOR A CONSTANT: [`crate::account!`] does not compile
    /// for such text.
    pub const fn from_name(name: &str) -> Self {
        AccountNumber::new(account_number_from_str(name))
    }

    /// The number of a name that is itself a constant, FOR A CONSTANT:
    /// `const BRIDGE: AccountNumber = AccountNumber::constant(NAME);` does
    /// not compile for text that is no account's name. [`crate::account!`]
    /// is this for a literal. (Called while a program runs it stops the
    /// program for such text; [`from_text`](Self::from_text) is for text
    /// that arrives then.)
    pub const fn constant(name: &str) -> Self {
        let number = Self::from_name(name);
        assert!(number.value != 0, "this text is no account's name");
        number
    }

    /// The number of text that arrives at run time: a name, a name with
    /// `+N`, or the `#` text of a number. None: text that is no account's,
    /// and the empty text. Nothing is asked: the number of a name nobody
    /// registered is a number all the same.
    pub fn from_text(text: &str) -> Option<Self> {
        match account_number_from_str(text) {
            0 => None,
            value => Some(AccountNumber { value }),
        }
    }

    /// The text of the number ALONE, with nothing asked: the name where the
    /// number is readable, `#` and 13 characters where it is hashed, either
    /// with `+N` for a numbered account; empty for the null account (0).
    /// What a hashed account is CALLED is not this: that is asked of
    /// Accounts.
    pub fn text(&self) -> String {
        account_number_to_string(self.value)
    }

    pub fn from_exact(s: &str) -> Result<Self, AccountNumberError> {
        let result = Self::new(account_number_from_str(s));
        if result.value == 0 && !s.is_empty() {
            return Err(AccountNumberError::Invalid { s: s.into() });
        }
        Ok(result)
    }

    /// Whether resolving the name requires its full spelling in Accounts.
    pub const fn is_hashed(&self) -> bool {
        self.value & (1 << 63) != 0
    }

    pub const fn with_subaccount(&self, sub: Subaccount) -> AccountNumber {
        AccountNumber::new(self.base().value + sub.0 as u64)
    }

    pub const fn subaccount(&self) -> Subaccount {
        Subaccount((self.value & 0xff) as u8)
    }

    pub const fn is_subaccount(&self) -> bool {
        self.subaccount().0 != 0
    }

    pub const fn base(&self) -> AccountNumber {
        AccountNumber::new(self.value & !0xff)
    }

    pub const fn split(&self) -> (AccountNumber, Subaccount) {
        (self.base(), self.subaccount())
    }
}

impl From<u64> for AccountNumber {
    fn from(n: u64) -> Self {
        AccountNumber { value: n }
    }
}

impl From<AccountNumber> for u64 {
    fn from(account: AccountNumber) -> u64 {
        account.value
    }
}

impl FromStr for AccountNumber {
    type Err = ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(AccountNumber {
            value: account_number_from_str(s),
        })
    }
}

impl std::fmt::Display for AccountNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(account_number_to_string(self.value).as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_name_is_zero() {
        assert_eq!(AccountNumber::from_str("").unwrap(), AccountNumber::new(0));
    }

    #[test]
    fn name_longer_than_limit_of_24_is_zero() {
        assert_eq!(
            AccountNumber::from_str("abcdefghijklmnopqrstuvwxyz").unwrap(),
            AccountNumber::new(0)
        );
    }

    #[test]
    fn any_unknown_char_returns_zero() {
        assert_eq!(AccountNumber::from_str("?").unwrap(), AccountNumber::new(0));
        assert_eq!(
            AccountNumber::from_str("what?").unwrap(),
            AccountNumber::new(0)
        );
        assert_eq!(
            AccountNumber::from_str("?what").unwrap(),
            AccountNumber::new(0)
        );
        assert_eq!(
            AccountNumber::from_str("eaorintsl?").unwrap(),
            AccountNumber::new(0)
        );
        assert_eq!(
            AccountNumber::from_str("????").unwrap(),
            AccountNumber::new(0)
        );
    }

    #[test]
    fn primary_and_subaccount_round_trip() {
        for (base, number) in [
            ("a", 0x0300_0000_0000_0000),
            ("b", 0x59c0_0000_0000_0000),
            ("c", 0x4a40_0000_0000_0000),
            ("abc123", 0x0c13_9484_0000_0000),
            ("spiderman", 0x2c99_8346_a400_0000),
            ("brucewayne", 0x5cd9_ac23_6552_0000),
            ("#ozfpdizuzqoya", 0xec95_e346_6998_3b00),
        ] {
            let account = AccountNumber::from_exact(base).unwrap();
            assert_eq!(account.value, number);
            assert_eq!(account.to_string(), base);
            for i in 1..=u8::MAX {
                let name = format!("{base}+{i}");
                let sub = account.with_subaccount(Subaccount(i));
                assert_eq!(sub.value, number | u64::from(i));
                assert_eq!(sub.split(), (account, Subaccount(i)));
                assert_eq!(AccountNumber::from_exact(&name).unwrap(), sub);
                assert_eq!(sub.to_string(), name);
            }
        }
    }

    #[test]
    fn strict_parser_accepts_a_hashed_spelling_and_its_literal() {
        let name = "abcdefghijklmnopqrstuvwx+255";
        let id = AccountNumber::from_exact(name).unwrap();
        assert!(id.is_hashed());
        assert_eq!(id.to_string(), "#ozfpdizuzqoya+255");
        assert_eq!(AccountNumber::from_exact(&id.to_string()).unwrap(), id);
        assert_eq!(id.value, 0xec95_e346_6998_3bff);
        assert!(AccountNumber::from_exact("a+0").is_err());
        assert!(AccountNumber::from_exact("a+00").is_err());
        assert!(AccountNumber::from_exact("a+01").is_err());
        assert!(!AccountNumber::from_exact("a").unwrap().is_hashed());
    }
}
