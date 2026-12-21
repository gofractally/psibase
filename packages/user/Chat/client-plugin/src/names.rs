//! ACCOUNTS AND THEIR NAMES (gofractally/psibase#2608, #2718).
//!
//! An account is a NUMBER. A name whose code does not fit the number is
//! hashed: the text of the number is `#...`, which is no name, and the
//! spelling is kept only in the Accounts row. The rule of this plugin, as
//! of the wallet's and of the shared accounts' (their `names`):
//!
//! - accounts are HELD and COMPARED by number (every row of the store, the
//!   engine's memory, the user's own: `Core::me`), never by their letters;
//! - a spelling is asked of the host only to WORD what a person reads
//!   (`host::account_names`): for all the accounts of one answer together
//!   ([`wanted`] and [`learn`], which the evaluation of a live query runs
//!   between two passes of the query; [`learn_of`] where the accounts are
//!   known before they are worded), never an account at a time. A spelling
//!   the host gave is kept for as long as the plugin runs: it never
//!   changes, and none is let go of. (The accounts worded here are those
//!   of the user's own conversations, whose rows this memory holds anyway:
//!   a kept spelling is less than the row that had it worded. And a
//!   spelling let go of between two passes of one answer would leave that
//!   answer the text of a number.)
//! - A SPELLING IS TAKEN ONLY IF IT GIVES BACK THE NUMBER it was asked
//!   for (#2718): a host that answers another account's name, or text that
//!   is no name, is answered by the text of the number.
//!
//! Nothing here asks the node, and nothing asks as time passes. A host
//! without the call fails it, and with it the answer that had a hashed
//! account to name: there is no other way to a spelling. An account the
//! host has no spelling for is written as the text of its number.
//!
//! WHAT IS NOT WORDED HERE: the answers of the calls a view makes (the
//! host's own table of names spells those), and the events
//! (`engine::name`: the text of the number).

use crate::engine;
use chat_core::wire::Account;
use psibase_client_plugin::{self as pcp, host, rt, Result};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

thread_local! {
    /// The spellings the host gave, by number. A spelling never changes.
    static KNOWN: RefCell<BTreeMap<Account, String>> = const { RefCell::new(BTreeMap::new()) };
    /// The hashed accounts something worded had no spelling for.
    static WANTED: RefCell<BTreeSet<Account>> = const { RefCell::new(BTreeSet::new()) };
}

/// THE NAME TO WRITE FOR AN ACCOUNT held as its number. A number that
/// reads back is its own name. THE USER'S OWN is the spelling the user is
/// signed in under, by its number, and nobody is asked for it. Any other
/// hashed one is the spelling the host gave for it; where the host has not
/// been asked yet it is noted as wanted and the text of the number is
/// given: whoever words an answer asks for what was wanted ([`wanted`],
/// [`learn`]) and words it again.
pub fn written(account: Account) -> String {
    if !pcp::AccountNumber::new(account).is_hashed() {
        return engine::name(account);
    }
    if account == rt::user_number().value {
        return host::user();
    }
    if let Some(spelling) = KNOWN.with(|known| known.borrow().get(&account).cloned()) {
        return spelling;
    }
    WANTED.with(|wanted| wanted.borrow_mut().insert(account));
    engine::name(account)
}

/// A WORDING BEGINS: what something worded before it had no spelling for
/// is not its own to ask for.
pub fn begin() {
    WANTED.with(|wanted| wanted.borrow_mut().clear());
}

/// The hashed accounts that were written without a spelling since the
/// wording began, less those in `asked`, which they are added to: an
/// account is asked of the host once in one wording, and one the host has
/// no spelling for stays the text of its number.
pub fn wanted(asked: &mut BTreeSet<Account>) -> Vec<Account> {
    WANTED
        .take()
        .into_iter()
        .filter(|account| asked.insert(*account))
        .collect()
}

/// Asks the host for the spellings of `accounts`: one call for every 64.
/// What it says of an account is kept only where it is that account's name
/// (it gives back the number asked); anything else is not kept, and the
/// account is asked again by the next wording (it may be registered later).
pub async fn learn(accounts: Vec<Account>) -> Result<()> {
    for chunk in accounts.chunks(pcp::names::MAX_ACCOUNT_NAMES) {
        let numbers: Vec<pcp::AccountNumber> = chunk
            .iter()
            .map(|account| pcp::AccountNumber::new(*account))
            .collect();
        let spellings = host::account_names(numbers.clone()).await?;
        if spellings.len() != numbers.len() {
            return Err(pcp::Error::new(
                "the host answered another number of account names than were asked",
            ));
        }
        KNOWN.with(|known| {
            let mut known = known.borrow_mut();
            for (number, spelling) in numbers.iter().zip(spellings) {
                if spelling != number.text()
                    && pcp::AccountNumber::from_text(&spelling) == Some(*number)
                {
                    known.insert(number.value, spelling);
                }
            }
        });
    }
    Ok(())
}

/// THE SPELLINGS OF THESE ACCOUNTS ARE HAD BEFORE THEY ARE WORDED: asks
/// the host for those that are hashed and not known yet, together (none
/// where all read back or are known).
pub async fn learn_of(accounts: impl IntoIterator<Item = Account>) -> Result<()> {
    let unknown: BTreeSet<Account> = KNOWN.with(|known| {
        let known = known.borrow();
        accounts
            .into_iter()
            .filter(|account| {
                pcp::AccountNumber::new(*account).is_hashed() && !known.contains_key(account)
            })
            .collect()
    });
    learn(unknown.into_iter().collect()).await
}
