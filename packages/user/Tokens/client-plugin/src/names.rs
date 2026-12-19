//! ACCOUNTS AND THEIR NAMES (gofractally/psibase#2608).
//!
//! An account is a NUMBER. A name whose code does not fit the number is
//! hashed: the text of the number is `#...`, which does not read back, and
//! the spelling is kept only in the Accounts row. The rule of this plugin:
//!
//! - accounts are COMPARED by number (`api::same_account`, the user's
//!   number: [`me`]), never by their letters;
//! - a spelling is asked of the host only to WORD something
//!   (`host::account_names`), for all the accounts of one view together
//!   ([`worded`]), never an account at a time;
//! - a name a person TYPES is the account stored under exactly that
//!   spelling (`host::account_of`: [`typed`]), or it is refused.
//!
//! The two host calls wait for the Supervisor's branch: a host without
//! them fails the call, and with it the view that had a hashed account to
//! name or the command that had a typed name. There is no other way to a
//! spelling here.

use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, host, rt, Result};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

thread_local! {
    /// The spellings the host gave, by number. A spelling never changes.
    static KNOWN: RefCell<BTreeMap<u64, String>> = const { RefCell::new(BTreeMap::new()) };
    /// The hashed accounts a sentence had no spelling for.
    static WANTED: RefCell<BTreeSet<u64>> = const { RefCell::new(BTreeSet::new()) };
    /// How many times a sentence had no spelling for an account.
    static MISSES: Cell<u64> = const { Cell::new(0) };
}

/// The most spellings kept: past it they are forgotten and asked again.
const MOST_KNOWN: usize = 4096;

/// The signed-in user's number; 0 for nobody.
pub fn me() -> u64 {
    rt::user_number().value
}

/// The plugin as newly loaded (a test that starts it more than once).
#[doc(hidden)]
pub fn as_new() {
    KNOWN.with(|k| k.borrow_mut().clear());
    WANTED.with(|w| w.borrow_mut().clear());
    MISSES.with(|m| m.set(0));
}

/// THE NAME TO WRITE FOR AN ACCOUNT, from the text a record holds it as.
/// A spelling is itself. The `#` text of a hashed number is the spelling
/// the host gave for it; where the host has not been asked yet it is noted
/// as wanted and the text is given back as it is: whoever words a view
/// does so inside [`worded`], which asks for what was wanted and words the
/// view again.
pub fn written(account: &str) -> String {
    if !account.starts_with('#') {
        return account.to_string();
    }
    let Some(number) = pcp::AccountNumber::from_text(account).map(|n| n.value) else {
        return account.to_string();
    };
    if let Some(spelling) = KNOWN.with(|k| k.borrow().get(&number).cloned()) {
        return spelling;
    }
    WANTED.with(|w| w.borrow_mut().insert(number));
    MISSES.with(|m| m.set(m.get() + 1));
    account.to_string()
}

/// The same for an account held as its number.
pub fn written_number(number: u64) -> String {
    written(&crate::logic::account_name(number))
}

/// Asks the host for the spellings that were wanted: one call for every
/// 64 accounts. An account the host has no spelling for is answered as its
/// `#` text, and stays that.
async fn learn() -> Result<()> {
    let wanted: Vec<u64> =
        WANTED.with(|w| std::mem::take(&mut *w.borrow_mut()).into_iter().collect());
    for chunk in wanted.chunks(pcp::names::MAX_ACCOUNT_NAMES) {
        let numbers: Vec<pcp::AccountNumber> =
            chunk.iter().map(|n| pcp::AccountNumber::new(*n)).collect();
        let spellings = host::account_names(numbers.clone()).await?;
        if spellings.len() != numbers.len() {
            return Err(pcp::Error::new(
                "the host answered another number of account names than were asked",
            ));
        }
        KNOWN.with(|k| {
            let mut k = k.borrow_mut();
            if k.len() + numbers.len() > MOST_KNOWN {
                k.clear();
            }
            for (number, spelling) in numbers.iter().zip(spellings) {
                if spelling != number.text() {
                    k.insert(number.value, spelling);
                }
            }
        });
    }
    Ok(())
}

/// WORDS A VIEW: runs `read`, and where what it worded named a hashed
/// account the host had not been asked about, asks the host for all of
/// them together and runs `read` once more. `read` only reads: it is run
/// twice the first time a view names an account, and once after that.
pub async fn worded<T, F: Future<Output = Result<T>>>(read: impl Fn() -> F) -> Result<T> {
    let before = MISSES.with(|m| m.get());
    let out = read().await?;
    if MISSES.with(|m| m.get()) == before {
        return Ok(out);
    }
    learn().await?;
    read().await
}

/// The same for words that need nothing read: a function of what the
/// plugin holds.
pub async fn worded_now<T>(word: impl Fn() -> T) -> Result<T> {
    let before = MISSES.with(|m| m.get());
    let out = word();
    if MISSES.with(|m| m.get()) == before {
        return Ok(out);
    }
    learn().await?;
    Ok(word())
}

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
