//! THE NAMES A PLUGIN HAS LEARNED, kept for the wording of its answers
//! (gofractally/psibase#2880; the rules of #2608 and #2718).
//!
//! An account is a NUMBER ([`super`]). A plugin holds and compares
//! numbers, and needs a name only to word something for a person. This is
//! the one place a plugin gets that name from:
//!
//! - a number whose own text reads back is its own name
//!   ([`AccountNumber::is_hashed`] is false): nobody is asked;
//! - the signed-in user's own account is the name the user is signed in
//!   under ([`crate::rt::user`]): nobody is asked;
//! - every other account is asked of the host
//!   ([`crate::host::account_names`]), all the accounts of one answer
//!   together: at most [`MAX_ACCOUNT_NAMES`] a call, in the order of their
//!   numbers, and an account at most once in the wording of one answer;
//! - what the host says for a number is taken ONLY if it is a name of that
//!   number (`AccountNumber::of_account(name)` is the number asked) and is
//!   not the number's own text. Anything else is neither shown nor kept:
//!   the account is said by the text of its number (`#` and 13
//!   characters), and is asked again the next time (it may be registered
//!   by then);
//! - a name that was taken is kept: it never changes. At most about
//!   [`MOST_KEPT`] are kept ([`MOST_KEPT`] says how the bound is held);
//! - a host call that fails is the failure of the wording, in the host's
//!   words. There is no other way to a name.
//!
//! Nothing here asks as time passes, reads a clock, or asks the node
//! itself. What is kept is the module's own (a thread-local: one for each
//! instance of a plugin).
//!
//! HOW A PLUGIN WORDS AN ANSWER. It writes each account with [`written`]
//! (or [`written_held`] for an account a record holds as text) inside
//! [`worded`] or [`worded_now`], which ask the host for the accounts that
//! had no name and word the answer again. Where the accounts are known
//! before the wording, [`learn_of`] asks for them first and the wording
//! needs no second run.

use super::{AccountNumber, MAX_ACCOUNT_NAMES};
use crate::{host, rt, Error, Result};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::Future;

/// THE MOST NAMES KEPT, held where an asking BEGINS and nowhere else: room
/// is made for the accounts about to be asked by letting go of the names
/// learned longest ago, before the host is asked for the first of them.
/// Nothing is let go of while an asking is under way (this one's or
/// another's): a name learned in the wording of an answer is there when
/// the answer is worded again. Nor is a name [`learn_of`] was given the
/// account of let go of by it: what is written after it has its names.
/// So an answer that names more accounts than this is still worded whole,
/// and what is kept is past the bound only until the next asking begins.
pub const MOST_KEPT: usize = 4096;

/// The names taken, and the order they were learned in.
struct Kept {
    names: BTreeMap<u64, String>,
    order: VecDeque<u64>,
}

thread_local! {
    static KEPT: RefCell<Kept> = const {
        RefCell::new(Kept { names: BTreeMap::new(), order: VecDeque::new() })
    };
    /// The accounts something written had no name for, until the host has
    /// answered for them.
    static WANTED: RefCell<BTreeSet<u64>> = const { RefCell::new(BTreeSet::new()) };
    /// How many times something written had no name for an account.
    static MISSES: Cell<u64> = const { Cell::new(0) };
    /// How many names were taken.
    static LEARNED: Cell<u64> = const { Cell::new(0) };
    /// How many wordings have asked the host and are not finished.
    static ASKING: Cell<u32> = const { Cell::new(0) };
}

/// The signed-in user's number; 0 for nobody (no account has it).
pub fn me() -> u64 {
    rt::user_number().value
}

/// The module as newly loaded: nothing kept, nothing wanted.
#[doc(hidden)]
pub fn as_new() {
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        k.names.clear();
        k.order.clear();
    });
    WANTED.with(|w| w.borrow_mut().clear());
    MISSES.with(|m| m.set(0));
    LEARNED.with(|l| l.set(0));
    ASKING.with(|a| a.set(0));
}

/// How many names are kept.
pub fn kept() -> usize {
    KEPT.with(|k| k.borrow().names.len())
}

/// The number of an account as a text holds it: a name, or the text of a
/// number (`#...`), either with `+N`. None: the text is no account's.
/// Nothing is asked ([`AccountNumber::of_account`]).
pub fn number_of(account: &str) -> Option<u64> {
    AccountNumber::of_account(account).map(|n| n.value)
}

/// THE NAME TO WRITE FOR AN ACCOUNT held as its number. A number that
/// reads back is its own name, and the user's own account is the name the
/// user is signed in under. Any other is the name the host gave for it;
/// where the host has not been asked yet it is noted as wanted and the
/// text of the number is given: whoever words an answer does so inside
/// [`worded`] or [`worded_now`], which ask for what was wanted and word it
/// again. Nobody (0) is the empty text.
pub fn written(number: u64) -> String {
    let account = AccountNumber::new(number);
    if !account.is_hashed() {
        return account.text();
    }
    if number == me() {
        return rt::user();
    }
    if let Some(name) = KEPT.with(|k| k.borrow().names.get(&number).cloned()) {
        return name;
    }
    WANTED.with(|w| w.borrow_mut().insert(number));
    MISSES.with(|m| m.set(m.get() + 1));
    account.text()
}

/// The same for an account a record holds as TEXT. A name is itself. The
/// `#` text of a number is that number's name ([`written`]). Text that is
/// no account's is given back as it is.
pub fn written_held(account: &str) -> String {
    if !account.starts_with('#') {
        return account.to_string();
    }
    match number_of(account) {
        Some(number) => written(number),
        None => account.to_string(),
    }
}

/// Whether `number` needs asking: it does not read back, is not the
/// user's own, and no name is kept for it.
fn unknown(number: u64) -> bool {
    AccountNumber::new(number).is_hashed()
        && number != me()
        && !KEPT.with(|k| k.borrow().names.contains_key(&number))
}

/// The wording of one answer: what it has asked the host already.
#[derive(Default)]
struct Wording {
    asked: BTreeSet<u64>,
}

impl Drop for Wording {
    fn drop(&mut self) {
        if !self.asked.is_empty() {
            ASKING.with(|a| a.set(a.get().saturating_sub(1)));
        }
    }
}

impl Wording {
    /// Asks the host for those of `accounts` this wording has not asked
    /// yet: one call for every [`MAX_ACCOUNT_NAMES`], in the order of the
    /// numbers.
    ///
    /// `held`: the accounts the answer is known to name, whose names are
    /// not let go of where room is made ([`MOST_KEPT`]).
    async fn ask(&mut self, wanted: BTreeSet<u64>, held: &BTreeSet<u64>) -> Result<()> {
        let first = self.asked.is_empty();
        let wanted: Vec<u64> = wanted
            .into_iter()
            .filter(|number| self.asked.insert(*number))
            .collect();
        if wanted.is_empty() {
            return Ok(());
        }
        if first {
            // The bound, held here and nowhere else ([`MOST_KEPT`]).
            if ASKING.with(|a| a.get()) == 0 {
                make_room(wanted.len(), held);
            }
            ASKING.with(|a| a.set(a.get() + 1));
        }
        let asked = ask_host(&wanted).await;
        // (Answered, or failed: either way they are not waiting any more.)
        WANTED.with(|w| {
            let mut w = w.borrow_mut();
            for number in &wanted {
                w.remove(number);
            }
        });
        asked
    }
}

/// Lets go of the names learned longest ago until `coming` more fit in
/// [`MOST_KEPT`], but of none of `held`: the accounts the answer about to
/// be worded is known to name.
fn make_room(coming: usize, held: &BTreeSet<u64>) {
    let room = MOST_KEPT.saturating_sub(coming);
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        let Kept { names, order } = &mut *k;
        order.retain(|number| {
            if names.len() <= room || held.contains(number) {
                return true;
            }
            names.remove(number);
            false
        });
    });
}

/// Asks the host, [`MAX_ACCOUNT_NAMES`] a call, and keeps what it names.
/// NOTHING IS LET GO OF HERE: see [`MOST_KEPT`].
async fn ask_host(wanted: &[u64]) -> Result<()> {
    for chunk in wanted.chunks(MAX_ACCOUNT_NAMES) {
        let numbers: Vec<AccountNumber> = chunk.iter().map(|n| AccountNumber::new(*n)).collect();
        let names = host::account_names(numbers.clone()).await?;
        if names.len() != numbers.len() {
            return Err(Error::new(
                "the host answered another number of account names than were asked",
            ));
        }
        KEPT.with(|k| {
            let mut k = k.borrow_mut();
            for (number, name) in numbers.iter().zip(names) {
                // Only a name of the number asked, and not the number's own text.
                if AccountNumber::of_account(&name) == Some(*number) && name != number.text() {
                    if k.names.insert(number.value, name).is_none() {
                        k.order.push_back(number.value);
                    }
                    LEARNED.with(|l| l.set(l.get() + 1));
                }
            }
        });
    }
    Ok(())
}

/// THE NAMES OF THESE ACCOUNTS ARE HAD BEFORE THEY ARE WORDED: asks the
/// host for those that need asking, together (one call for every
/// [`MAX_ACCOUNT_NAMES`]; none where all read back, are the user's own or
/// are kept). What is then written with [`written`] needs no second run.
pub async fn learn_of(accounts: impl IntoIterator<Item = u64>) -> Result<()> {
    let held: BTreeSet<u64> = accounts.into_iter().collect();
    let wanted: BTreeSet<u64> = held.iter().copied().filter(|n| unknown(*n)).collect();
    Wording::default().ask(wanted, &held).await
}

/// The same for accounts held as the texts records hold them by; text
/// that is no account's is passed over.
pub async fn learn_of_held<'a>(accounts: impl IntoIterator<Item = &'a str>) -> Result<()> {
    learn_of(accounts.into_iter().filter_map(number_of)).await
}

/// What a run of the wording left to do.
enum Next {
    Done,
    Again,
    Ask(BTreeSet<u64>),
}

/// (`misses`, `learned`: the counts before the run.)
fn after_a_run(wording: &Wording, misses: u64, learned: u64) -> Next {
    if MISSES.with(|m| m.get()) == misses {
        return Next::Done;
    }
    let wanted: BTreeSet<u64> = WANTED.with(|w| {
        w.borrow()
            .iter()
            .copied()
            .filter(|number| !wording.asked.contains(number) && unknown(*number))
            .collect()
    });
    if !wanted.is_empty() {
        return Next::Ask(wanted);
    }
    // Nothing is left to ask. What had no name was asked already (the
    // host has none: the text of the number is the word for it), unless a
    // name was learned while this ran: then another wording asked for it,
    // and this one is worded again with it.
    if LEARNED.with(|l| l.get()) == learned {
        Next::Done
    } else {
        Next::Again
    }
}

fn counts() -> (u64, u64) {
    (MISSES.with(|m| m.get()), LEARNED.with(|l| l.get()))
}

/// WORDS AN ANSWER THAT IS READ: runs `read`, and where what it wrote
/// named accounts that had no name, asks the host for all of them together
/// and runs `read` again. `read` only reads: it runs once where every name
/// is had, and twice the first time an answer names an account (again
/// after that only if the second run named an account the first did not).
/// An account is asked of the host once in one wording: one the host has
/// no name for stays the text of its number.
pub async fn worded<T, F: Future<Output = Result<T>>>(read: impl Fn() -> F) -> Result<T> {
    let mut wording = Wording::default();
    loop {
        let (misses, learned) = counts();
        let out = read().await?;
        match after_a_run(&wording, misses, learned) {
            Next::Done => return Ok(out),
            Next::Again => {}
            Next::Ask(wanted) => wording.ask(wanted, &BTreeSet::new()).await?,
        }
    }
}

/// The same for words that need nothing read: `word` is a function of what
/// the plugin holds.
pub async fn worded_now<T>(word: impl Fn() -> T) -> Result<T> {
    let mut wording = Wording::default();
    loop {
        let (misses, learned) = counts();
        let out = word();
        match after_a_run(&wording, misses, learned) {
            Next::Done => return Ok(out),
            Next::Again => {}
            Next::Ask(wanted) => wording.ask(wanted, &BTreeSet::new()).await?,
        }
    }
}
