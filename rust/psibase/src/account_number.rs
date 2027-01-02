//! The account number itself is `psibase_names::AccountNumber`: one type
//! for services, tools, client plugins and their hosts. Here: its
//! re-export under this crate's name, and the name of an account that is
//! being registered.

pub use psibase_names::{
    is_account_name, pack_account_name, unpack_account_name, AccountNumber, AccountNumberError,
    AccountNumberPsszAccessors, Subaccount, MAX_ACCOUNT_NAME_LENGTH, MIN_ACCOUNT_NAME_LENGTH,
};
use std::str::FromStr;

/// An account being registered. Keep the exact base spelling until Accounts
/// stores it. A numbered account has no spelling of its own on chain: the
/// spelling is in its primary's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountName {
    number: AccountNumber,
    full_name: u128,
}

impl FromStr for AccountName {
    type Err = AccountNumberError;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let number = AccountNumber::from_exact(text)?;
        if text.is_empty() || text.starts_with('#') {
            return Err(AccountNumberError::Invalid { s: text.into() });
        }
        let base = text.split_once('+').map_or(text, |(base, _)| base);
        Ok(Self {
            number,
            full_name: if number.is_hashed() {
                pack_account_name(base)
            } else {
                0
            },
        })
    }
}

impl AccountName {
    pub fn primary_name(&self) -> String {
        if self.full_name == 0 {
            self.number.base().to_string()
        } else {
            unpack_account_name(self.full_name)
        }
    }

    pub fn number(&self) -> AccountNumber {
        self.number
    }

    /// Only a hashed primary needs a string argument to create it.
    pub(crate) fn registration_spelling(&self) -> Option<String> {
        (self.full_name != 0 && !self.number.is_subaccount()).then(|| self.primary_name())
    }
}

impl From<AccountNumber> for AccountName {
    fn from(number: AccountNumber) -> Self {
        Self {
            number,
            full_name: 0,
        }
    }
}

impl From<AccountName> for AccountNumber {
    fn from(name: AccountName) -> Self {
        name.number
    }
}

impl std::fmt::Display for AccountName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.primary_name())?;
        if self.number.is_subaccount() {
            write!(f, "+{}", self.number.subaccount())?;
        }
        Ok(())
    }
}

/// The account a code file is for.
pub fn code_account(account: AccountNumber, sub: u8) -> AccountNumber {
    if sub == 0 {
        account
    } else {
        account.with_subaccount(Subaccount(sub))
    }
}

/// Who sends for the code of `account`: its primary account; a primary
/// account is its own. THIS IS THE RULE `setcode` HOLDS for who may set an
/// account's code or consent to it: the service asks this function, so a
/// change here changes what a chain accepts.
pub fn code_sender(account: AccountNumber) -> AccountNumber {
    account.base()
}
