//! ACCOUNTS AND THEIR NAMES (gofractally/psibase#2608, #2718 item 8).
//!
//! An account is a NUMBER. A name whose code does not fit the number is
//! hashed: the text of the number is `#...`, which is no name, and the
//! spelling is kept only in the Accounts row. The rule of this plugin, as
//! of the wallet's (packages/user/Tokens/client-plugin, `names`):
//!
//! - accounts are HELD and COMPARED by number (the picture's members,
//!   approvals and invites; the user's own number: [`me`]), never by their
//!   letters: the service says an account as the text of its number, and
//!   the host says who is signed in by name, which for a hashed account are
//!   two texts of one account;
//! - a spelling is asked of the host only to WORD something
//!   (`host::account_names`), for all the accounts of one answer together
//!   ([`worded_now`], [`learn_of`]), never an account at a time, and a
//!   spelling the host gave is kept: it never changes.
//!
//! Nothing here asks the node, and nothing asks as time passes. A host
//! without the call fails it, and with it the answer that had a hashed
//! account to name: there is no other way to a spelling. An account the
//! host has no spelling for is written as the text of its number.

use psibase_client_plugin::{self as pcp, host, rt, Result};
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

/// The signed-in user's number; 0 for nobody (no account has it).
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

/// The number of an account as a text holds it: a name, or the text of a
/// number (`#...`), either with `+N`. None: the text is no account's.
/// Nothing is asked.
pub fn number_of(account: &str) -> Option<u64> {
    pcp::AccountNumber::from_text(account).map(|n| n.value)
}

/// THE NAME TO WRITE FOR AN ACCOUNT held as its number. A number that
/// reads back is its own name. A hashed one is the spelling the host gave
/// for it; where the host has not been asked yet it is noted as wanted and
/// the text of the number is given: whoever words an answer does so inside
/// [`worded_now`], which asks for what was wanted and words it again.
/// Nobody (0) is the empty text.
pub fn written(number: u64) -> String {
    let account = pcp::AccountNumber::new(number);
    if !account.is_hashed() {
        return account.text();
    }
    if let Some(spelling) = KNOWN.with(|k| k.borrow().get(&number).cloned()) {
        return spelling;
    }
    WANTED.with(|w| w.borrow_mut().insert(number));
    MISSES.with(|m| m.set(m.get() + 1));
    account.text()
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

/// THE SPELLINGS OF THESE ACCOUNTS ARE HAD BEFORE THEY ARE WORDED: asks
/// the host for those that are hashed and not known yet, together (one
/// call for every 64; none where all read back or are known).
pub async fn learn_of(accounts: impl IntoIterator<Item = u64>) -> Result<()> {
    let unknown: BTreeSet<u64> = KNOWN.with(|k| {
        let k = k.borrow();
        accounts
            .into_iter()
            .filter(|n| pcp::AccountNumber::new(*n).is_hashed() && !k.contains_key(n))
            .collect()
    });
    ask(unknown.into_iter().collect()).await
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
