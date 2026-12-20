//! ACCOUNTS AND THEIR NAMES (gofractally/psibase#2608, #2718).
//!
//! An account is a NUMBER. A name whose code does not fit the number is
//! hashed: the text of the number is `#...`, which is no name, and the
//! spelling is kept only in the Accounts row
//! (`psibase_client_plugin::names`). The rule of this plugin, as of the
//! wallet's and of auth-multi's (`packages/user/Tokens/client-plugin`,
//! `packages/system/MultiAuth/client-plugin`, `names`):
//!
//! - accounts are HELD and COMPARED by number (the picture's owners,
//!   issuers and offers; the user's own number: [`me`]), never by their
//!   letters: the service says an account as the text of its number, and
//!   the host says who is signed in, and which app calls, by name, which
//!   for a hashed account are two texts of one account;
//! - a spelling is asked of the host only to WORD something for a person
//!   (`host::account_names`), for all the accounts of one answer together
//!   ([`worded_now`]), never an account at a time, and a spelling the host
//!   gave is kept: it never changes;
//! - a name a person TYPES is the account registered under exactly that
//!   spelling (`host::account_of`: [`typed`]), or it is refused;
//! - a text a view sends BACK of what this plugin listed is the account
//!   that was listed so ([`listed`]): nobody is asked, and it need not be a
//!   name (an account the host has no spelling for is listed as the text
//!   of its number).
//!
//! Nothing here asks the node, and nothing asks as time passes. A host
//! without the two calls fails them, and with them the answer that had a
//! hashed account to name or the intent that had a typed name: there is no
//! other way to a spelling. An account the host has no spelling for is
//! written as the text of its number.

use psibase::AccountNumber;
use psibase_client_plugin::{self as pcp, host, rt, Error, Result};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

thread_local! {
    /// The spellings the host gave, by number. A spelling never changes.
    static KNOWN: RefCell<BTreeMap<u64, String>> = const { RefCell::new(BTreeMap::new()) };
    /// The hashed accounts something worded had no spelling for.
    static WANTED: RefCell<BTreeSet<u64>> = const { RefCell::new(BTreeSet::new()) };
    /// How many times something worded had no spelling for an account.
    static MISSES: Cell<u64> = const { Cell::new(0) };
}

/// The most spellings kept: past it they are forgotten and asked again.
const MOST_KNOWN: usize = 4096;

/// The signed-in user's number; the null account (0) for nobody, which no
/// account has: nothing compares equal to it.
pub fn me() -> AccountNumber {
    AccountNumber::new(rt::user_number().value)
}

/// The account a text says: a name, or the text of a number (`#...`),
/// either with `+N`; as the service's queries say an account, and as the
/// broker says the app that calls. None: the text is no account's.
/// Nothing is asked.
pub fn number_of(text: &str) -> Option<AccountNumber> {
    pcp::AccountNumber::from_text(text).map(|number| AccountNumber::new(number.value))
}

fn keep(known: &mut BTreeMap<u64, String>, number: u64, spelling: String) {
    if known.len() >= MOST_KNOWN {
        known.clear();
    }
    known.insert(number, spelling);
}

/// The name of an account as far as it is had without asking anybody: a
/// number that reads back is its own name; the user's own account is the
/// name the user is signed in under; any other hashed account is the
/// spelling the host gave for it. None: a hashed account the host has
/// given no spelling for.
fn spelling(account: AccountNumber) -> Option<String> {
    let number = pcp::AccountNumber::new(account.value);
    if !number.is_hashed() {
        return Some(number.text());
    }
    if account == me() {
        return Some(host::user());
    }
    KNOWN.with(|k| k.borrow().get(&account.value).cloned())
}

/// THE NAME TO WRITE FOR AN ACCOUNT held as its number. A number that
/// reads back is its own name. THE USER'S OWN ACCOUNT is the name the user
/// is signed in under (`host::user()`), told by its NUMBER: nobody is
/// asked for it. Any other hashed account is the spelling the host gave
/// for it; where the host has not been asked yet it is noted as wanted and
/// the text of the number is given: whoever words an answer does so inside
/// [`worded_now`], which asks for what was wanted and words it again.
/// Nobody (0) is the empty text.
pub fn written(account: AccountNumber) -> String {
    if let Some(spelling) = spelling(account) {
        return spelling;
    }
    WANTED.with(|w| w.borrow_mut().insert(account.value));
    MISSES.with(|m| m.set(m.get() + 1));
    pcp::AccountNumber::new(account.value).text()
}

/// WHICH OF `accounts` A TEXT THIS PLUGIN WROTE SAYS: the one [`written`]
/// writes as `text` now (a hashed account the host has no spelling for is
/// written as the text of its number). For a text a view sends back of
/// what it was shown: it is told by what was shown, so nobody is asked,
/// and nothing is noted as wanted. None: none of them is written so.
pub fn listed(
    text: &str,
    accounts: impl IntoIterator<Item = AccountNumber>,
) -> Option<AccountNumber> {
    accounts.into_iter().find(|account| {
        let unspelled = || pcp::AccountNumber::new(account.value).text();
        spelling(*account).unwrap_or_else(unspelled) == text
    })
}

/// Asks the host for the spellings of `wanted`: one call for every 64. An
/// account the host has no spelling for is answered as the text of its
/// number, and is not kept (it may be registered later).
async fn ask(wanted: Vec<u64>) -> Result<()> {
    for chunk in wanted.chunks(pcp::names::MAX_ACCOUNT_NAMES) {
        let numbers: Vec<pcp::AccountNumber> =
            chunk.iter().map(|n| pcp::AccountNumber::new(*n)).collect();
        let spellings = host::account_names(numbers.clone()).await?;
        if spellings.len() != numbers.len() {
            return Err(Error::new(
                "the host answered another number of account names than were asked",
            ));
        }
        KNOWN.with(|k| {
            let mut k = k.borrow_mut();
            for (number, spelling) in numbers.iter().zip(spellings) {
                if spelling != number.text() {
                    keep(&mut k, number.value, spelling);
                }
            }
        });
    }
    Ok(())
}

/// WORDS AN ANSWER: runs `word`, a function of what the plugin holds, and
/// where what it worded named hashed accounts the host had not been asked
/// about, asks the host for all of them together and runs `word` again.
/// (Again after that only if what is held came to name another account
/// while the host was asked. An account is asked of the host once in one
/// wording: one the host has no spelling for stays the text of its number.)
pub async fn worded_now<T>(word: impl Fn() -> T) -> Result<T> {
    let mut asked: BTreeSet<u64> = BTreeSet::new();
    loop {
        let before = MISSES.with(|m| m.get());
        let out = word();
        if MISSES.with(|m| m.get()) == before {
            return Ok(out);
        }
        let wanted: Vec<u64> = WANTED
            .with(|w| std::mem::take(&mut *w.borrow_mut()))
            .into_iter()
            .filter(|number| asked.insert(*number))
            .collect();
        if wanted.is_empty() {
            return Ok(out);
        }
        ask(wanted).await?;
    }
}

/// AN ACCOUNT A PERSON TYPED: the account the host has registered under
/// exactly that spelling. `Err`, in these words: it is no name at all (for
/// which nobody is asked), or no account is registered under it.
pub async fn typed(name: &str) -> Result<AccountNumber> {
    let no_account = || Error::new(format!("{name} is not an account"));
    if pcp::names::typed_number(name).is_none() {
        return Err(no_account());
    }
    match host::account_of(name).await? {
        Some(account) if account.value != 0 => {
            // (The spelling the host just vouched for is this account's.)
            if account.is_hashed() {
                KNOWN.with(|k| keep(&mut k.borrow_mut(), account.value, name.to_string()));
            }
            Ok(AccountNumber::new(account.value))
        }
        _ => Err(no_account()),
    }
}
