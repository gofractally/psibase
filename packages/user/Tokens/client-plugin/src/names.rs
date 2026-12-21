//! ACCOUNTS AND THEIR NAMES IN THE WALLET (gofractally/psibase#2608).
//!
//! An account is a NUMBER. A name whose code does not fit the number is
//! hashed: the text of the number is `#...`, which does not read back, and
//! the spelling is kept only in the Accounts row. The rule of this plugin:
//!
//! - accounts are COMPARED by number (`api::same_account`, the user's
//!   number: `kept::me`), never by their letters;
//! - a spelling is asked of the host only to WORD something, for all the
//!   accounts of one view together, never an account at a time. That is
//!   the runtime's (`psibase_client_plugin::names::kept`, shared by every
//!   plugin: what is asked, what is believed of the host's answer, what is
//!   kept): `kept::written_held`, `kept::worded`, `kept::learn_of`;
//! - a name a person TYPES is the account stored under exactly that
//!   spelling (`host::account_of`: [`typed`]), or it is refused;
//! - a TOKEN IS CALLED by its issuer's spelling ([`called`]): the label a
//!   person is shown is worded here from the issuer's number, never taken
//!   from a query's text, and the label a row of the tables holds stays
//!   the one made of the number's text.
//!
//! What is here is the wallet's own: the words for a typed name and how a
//! token is called. A host without the two calls fails them, and with it
//! the view that had a hashed account to name or the command that had a
//! typed name. There is no other way to a spelling here.

use crate::api;
use psibase::AccountNumber;
use psibase_client_plugin::names::kept;
use psibase_client_plugin::{self as pcp, host, Result};

/// AN ACCOUNT A PERSON TYPED: the account the host has stored under
/// exactly that spelling. `Err`: it is no name, or no account is stored
/// under it, in the wallet's words.
pub async fn typed(name: &str) -> Result<AccountNumber> {
    let name = name.trim();
    // (What cannot be a name at all is refused as it always was.)
    crate::logic::account(name)?;
    match host::account_of(name).await? {
        Some(account) if account.value != 0 => Ok(AccountNumber::new(account.value)),
        _ => Err(pcp::Error::new(no_account(name))),
    }
}

/// THE ISSUER A TOKEN'S LABEL WAS WRITTEN WITH (`logic::token_name`, which
/// has held it to an account's text): the account stored under that
/// spelling, or the number itself where it is written as the `#` text of
/// one (a label worded without a spelling). `None`: no account is stored
/// under the spelling.
pub async fn issuer(written: &str) -> Result<Option<AccountNumber>> {
    if written.starts_with('#') {
        return Ok(Some(crate::logic::account(written)?));
    }
    Ok(host::account_of(written)
        .await?
        .filter(|account| account.value != 0)
        .map(|account| AccountNumber::new(account.value)))
}

/// HOW A TOKEN IS CALLED WHERE A PERSON READS IT: `info` with its label
/// made of its issuer's SPELLING (`tokens_core::name::label`: the name
/// alone where it is the issuer's spelling, `spelling.name`,
/// `spelling.#number`). The label `info` comes with is made of the text of
/// the issuer's number, which for a hashed issuer is `#...`; that one is
/// what the tables keep. The issuer itself stays what it is: the text of
/// its number.
///
/// The spelling is the one the host gave (`kept::learn_of`, or
/// `kept::worded` around the view); where it was not asked yet the issuer
/// is noted as wanted, as `kept::written` does.
pub fn called(mut info: api::TokenInfo) -> api::TokenInfo {
    if info.issuer.starts_with('#') {
        let name = tokens_core::name::TokenName::parse(&info.name);
        info.label =
            tokens_core::name::label(&kept::written_held(&info.issuer), name.as_ref(), info.id);
    }
    info
}

/// The same, the host asked first for the issuer's spelling if it is not
/// known: for one token. (Many are learned together: `kept::learn_of`, then
/// [`called`] for each.)
pub async fn calling(info: api::TokenInfo) -> Result<api::TokenInfo> {
    kept::learn_of(kept::number_of(&info.issuer)).await?;
    Ok(called(info))
}

/// AN ACCOUNT A COMMAND IS GIVEN, typed by a person or taken from a row
/// the wallet showed: a row's account is the `#` text of its number (the
/// number itself, with nothing to check a spelling against); anything
/// else is a spelling a person may have typed ([`typed`]).
pub async fn named(name: &str) -> Result<AccountNumber> {
    let name = name.trim();
    if name.starts_with('#') {
        return Ok(crate::logic::account(name)?);
    }
    typed(name).await
}

/// What is said of a typed name no account is stored under.
pub fn no_account(name: &str) -> String {
    format!("No account is registered as @{name}.")
}
